//! The card read's thread. A transcript's end is up to 4 MB, which must not
//! hold the host's loop, so each `card <key>` is handed here and the loop
//! goes on. One thread, one ask at a time: an ask in flight finishes and
//! writes, as the step it replaced did, and only the ask still waiting is
//! replaced by a newer one, so the last card asked for is the one shown.
//! A read has no deadline of its own (a share that hangs, a file held by a
//! scanner), so each runs on a thread of its own that this one waits on for
//! [crate::ostep::STEP_MAX], as the step was killed past it: a read past that
//! is said and left behind, and the next ask is served.
//! The thread is never joined: a read of 4 MB does not hold the host's
//! exit, and the rename in [chatq_core::fsx::save_text] keeps card.json
//! whole whatever the exit cuts.

use super::tail::TailCache;
use super::{Ask, CardEnv, answer_cached, card_text};
use chatq_core::fsx;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

#[derive(Default)]
struct State {
    next: Option<Ask>,
    quit: bool,
}

pub struct Worker {
    slot: Arc<(Mutex<State>, Condvar)>,
    logs: mpsc::Receiver<String>,
    _t: Option<JoinHandle<()>>,
}

impl Worker {
    /// The production run: the answer, as card.json's text, saved.
    pub fn start(card_path: PathBuf, env: CardEnv) -> Worker {
        let tails = TailCache::default();
        Worker::with(move |a| {
            let model = answer_cached(a, &env, &tails)?;
            // taken after the read, as the arm's Save-ChatqText stamps it
            let text = card_text(&a.key, chrono::Utc::now().timestamp_millis(), model);
            fsx::save_text(&card_path, &text).map_err(|e| e.to_string())
        })
    }

    /// A worker over any run: the tests' seam.
    pub fn with(run: impl Fn(&Ask) -> Result<(), String> + Send + Sync + 'static) -> Worker {
        Worker::with_limit(crate::ostep::STEP_MAX, run)
    }

    /// [Worker::with] with the time a read is given.
    pub fn with_limit(
        limit: Duration,
        run: impl Fn(&Ask) -> Result<(), String> + Send + Sync + 'static,
    ) -> Worker {
        let run = Arc::new(run);
        let slot = Arc::new((Mutex::new(State::default()), Condvar::new()));
        let (tx, logs) = mpsc::channel();
        let mine = slot.clone();
        let spawn_tx = tx.clone();
        let t = std::thread::Builder::new()
            .name("card".into())
            .spawn(move || {
                let (lock, cv) = &*mine;
                loop {
                    let ask = {
                        let mut s = lock.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if s.quit {
                                return;
                            }
                            if let Some(a) = s.next.take() {
                                break a;
                            }
                            s = cv.wait(s).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    let (done_tx, done) = mpsc::channel();
                    let job = run.clone();
                    let began =
                        std::thread::Builder::new()
                            .name("card-read".into())
                            .spawn(move || {
                                let r = catch_unwind(AssertUnwindSafe(|| job(&ask)));
                                let _ = done_tx.send(r);
                            });
                    let said = match began {
                        Err(e) => format!("the card read did not start: {e}"),
                        Ok(_) => match done.recv_timeout(limit) {
                            Ok(Ok(Ok(()))) => continue,
                            Ok(Ok(Err(m))) => m,
                            Ok(Err(_)) => "the card read panicked".to_string(),
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                format!("the card read ran past {} s", limit.as_secs())
                            }
                            Err(_) => "the card read ended without an answer".to_string(),
                        },
                    };
                    let _ = tx.send(format!("panel card: {said}"));
                }
            })
            .map_err(|e| {
                let _ = spawn_tx.send(format!("panel card: the card thread did not start: {e}"));
            })
            .ok();
        Worker { slot, logs, _t: t }
    }

    /// An ask in the place of any that has not started; never blocks.
    pub fn ask(&self, a: Ask) {
        let (lock, cv) = &*self.slot;
        lock.lock().unwrap_or_else(|e| e.into_inner()).next = Some(a);
        cv.notify_one();
    }

    /// The `panel card: ...` lines the thread left since the last call.
    pub fn logs(&self) -> Vec<String> {
        self.logs.try_iter().collect()
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let (lock, cv) = &*self.slot;
        lock.lock().unwrap_or_else(|e| e.into_inner()).quit = true;
        cv.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::card::source::SourceIn;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    fn ask(k: &str) -> Ask {
        Ask {
            key: k.into(),
            row: None,
            inp: SourceIn::default(),
            more: 0,
        }
    }

    #[test]
    fn last_asked_card_wins() {
        let runs = Arc::new(Mutex::new(Vec::<String>::new()));
        let (hold_tx, hold_rx) = channel::<()>();
        let (in_tx, in_rx) = channel::<()>();
        let seen = runs.clone();
        let hold_rx = Mutex::new(hold_rx);
        let w = Worker::with(move |a| {
            if a.key == "a" {
                in_tx.send(()).unwrap();
                hold_rx.lock().unwrap().recv().unwrap();
            }
            seen.lock().unwrap().push(a.key.clone());
            Ok(())
        });
        w.ask(ask("a"));
        in_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        w.ask(ask("b"));
        w.ask(ask("c"));
        hold_tx.send(()).unwrap();
        let t = Instant::now();
        while runs.lock().unwrap().len() < 2 && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(*runs.lock().unwrap(), ["a", "c"]);
    }

    #[test]
    fn a_read_that_hangs_is_said_and_the_next_ask_is_served() {
        let (hold_tx, hold_rx) = channel::<()>();
        let hold_rx = Mutex::new(hold_rx);
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let mine = seen.clone();
        let w = Worker::with_limit(Duration::from_millis(100), move |a| {
            if a.key == "stuck" {
                let _ = hold_rx.lock().unwrap().recv();
            }
            mine.lock().unwrap().push(a.key.clone());
            Ok(())
        });
        w.ask(ask("stuck"));
        let t = Instant::now();
        let mut got = Vec::new();
        while got.is_empty() && t.elapsed() < Duration::from_secs(5) {
            got.extend(w.logs());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(got[0].contains("ran past"), "{got:?}");
        w.ask(ask("next"));
        let t = Instant::now();
        while seen.lock().unwrap().is_empty() && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(*seen.lock().unwrap(), ["next"]);
        drop(hold_tx);
    }

    #[test]
    fn a_failing_or_panicking_run_is_logged_and_the_thread_goes_on() {
        let w = Worker::with(|a| match a.key.as_str() {
            "p" => panic!("boom"),
            "e" => Err("bad".into()),
            _ => Ok(()),
        });
        let mut got = Vec::new();
        for k in ["e", "p"] {
            w.ask(ask(k));
            let t = Instant::now();
            while got.len() < if k == "e" { 1 } else { 2 } && t.elapsed() < Duration::from_secs(5) {
                got.extend(w.logs());
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        assert_eq!(got[0], "panel card: bad");
        assert!(got[1].starts_with("panel card: "), "{got:?}");
    }
}
