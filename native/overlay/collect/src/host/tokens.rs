//! The token sums' thread: `header.tokens` of the Rust host's snapshot, kept
//! up to date a minute at a time off the loop ([crate::tokens::sum] reads
//! transcripts, which the loop never waits on). No PowerShell original and
//! no step: new, the host alone has it.
//!
//! The thread sums at once and then every [EVERY], each answer sent to the
//! loop, which takes it at its next pass ([Tokens::poll]). A sum that fails
//! leaves the last good one held; the key is absent until the first is in.
//! The thread is stopped with the host ([Tokens::stop]), at its next step
//! of waiting; a sum in the middle of its reading ends first.

use super::HostLog;
use chatq_core::time::{Flavour, Zone};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// The wait between one sum's end and the next.
pub const EVERY: Duration = Duration::from_secs(60);
/// The wait is made of steps this long, each looking at the stop flag.
const STEP: Duration = Duration::from_millis(250);

/// The token sums' lane: the thread's answers and the last good one.
pub struct Tokens {
    out: mpsc::Receiver<Result<Value, String>>,
    stop: Arc<AtomicBool>,
    held: Option<Value>,
    /// the error text last said, until a sum succeeds
    said: Option<String>,
}

impl Tokens {
    /// The thread started, summing the transcripts under `root` (Claude's
    /// projects folder), priced by `data`'s prices.json, then again every
    /// `every`. One that does not start is said as a failed sum.
    pub fn start(root: PathBuf, data: PathBuf, fl: Flavour, zone: Zone, every: Duration) -> Tokens {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (them, flag) = (tx.clone(), stop.clone());
        let spawned = std::thread::Builder::new()
            .name("tokens".into())
            .spawn(move || {
                let mut cache = crate::tokens::Cache::default();
                while !flag.load(Ordering::Relaxed) {
                    let got =
                        crate::tokens::sum(&mut cache, &root, &data, chrono::Utc::now(), fl, zone);
                    if them.send(got).is_err() {
                        return;
                    }
                    let mut waited = Duration::ZERO;
                    while waited < every && !flag.load(Ordering::Relaxed) {
                        let step = STEP.min(every - waited);
                        std::thread::sleep(step);
                        waited += step;
                    }
                }
            });
        if let Err(e) = spawned {
            let _ = tx.send(Err(format!("the token sums did not start: {e}")));
        }
        Tokens {
            out: rx,
            stop,
            held: None,
            said: None,
        }
    }

    /// What the sums that ended since the last look came to, taken in: the
    /// last good one held, a failure said to the log once for its text.
    /// At each pass.
    pub(super) fn poll(&mut self, log: &mut HostLog) {
        loop {
            let (got, gone) = match self.out.try_recv() {
                Ok(got) => (got, false),
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => (
                    Err("the token sums ended without an answer".to_string()),
                    true,
                ),
            };
            if let Some(line) = self.take(got) {
                log.quiet(&line);
            }
            // a thread that is gone has no more to say
            if gone {
                return;
            }
        }
    }

    /// One answer taken in: the line to log for a failure whose text was
    /// not the last one said.
    fn take(&mut self, got: Result<Value, String>) -> Option<String> {
        match got {
            Ok(v) => {
                self.held = Some(v);
                self.said = None;
                None
            }
            Err(e) => {
                let line = format!("tokens: {e}");
                (self.said.as_deref() != Some(line.as_str())).then(|| {
                    self.said = Some(line.clone());
                    line
                })
            }
        }
    }

    /// The last good sum, None before the first.
    pub fn value(&self) -> Option<&Value> {
        self.held.as_ref()
    }

    /// The host's end: the thread told to stop and its answers dropped.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::Path;
    use std::time::Instant;

    fn folders(case: &str) -> (PathBuf, PathBuf) {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-host-tokens")
            .join(case);
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("projects")).unwrap();
        std::fs::create_dir_all(base.join("data")).unwrap();
        (base.join("projects"), base.join("data"))
    }

    fn lane() -> Tokens {
        let (_, rx) = mpsc::channel();
        Tokens {
            out: rx,
            stop: Arc::new(AtomicBool::new(false)),
            held: None,
            said: None,
        }
    }

    #[test]
    fn a_failure_is_said_once_for_its_text_and_the_last_good_sum_kept() {
        let mut t = lane();
        assert!(t.value().is_none());
        assert_eq!(t.take(Ok(json!({ "at": 1 }))), None);
        let bad = || Err("the window cannot be listed".to_string());
        assert_eq!(
            t.take(bad()).as_deref(),
            Some("tokens: the window cannot be listed")
        );
        assert_eq!(t.take(bad()), None, "the same text is not said again");
        assert_eq!(t.value(), Some(&json!({ "at": 1 })), "the good one is kept");
        assert_eq!(
            t.take(Err("another".into())).as_deref(),
            Some("tokens: another")
        );
        // a sum that succeeds ends the trouble: the same text is news again
        assert_eq!(t.take(Ok(json!({ "at": 2 }))), None);
        assert_eq!(t.value(), Some(&json!({ "at": 2 })));
        assert!(t.take(Err("another".into())).is_some());
    }

    #[test]
    fn the_thread_sums_at_once_again_each_wait_and_ends_when_told() {
        let (root, data) = folders("thread");
        let mut log = HostLog::new(data.join("thread.log"));
        let mut t = Tokens::start(
            root,
            data,
            Flavour::Desktop,
            Zone::Local,
            Duration::from_millis(30),
        );
        let start = Instant::now();
        let mut first = None;
        while start.elapsed() < Duration::from_secs(10) {
            t.poll(&mut log);
            if let Some(v) = t.value() {
                if first.is_none() {
                    first = Some(v["at"].as_i64().unwrap());
                } else if v["at"].as_i64() != first {
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(first.is_some(), "a sum came");
        assert_ne!(
            t.value().map(|v| v["at"].as_i64()),
            Some(first),
            "and another after it"
        );
        assert_eq!(t.value().unwrap()["week"]["turns"], 0);
        t.stop();
        // told to stop: the thread ends, its end of the channel dropped
        let gone = Instant::now();
        let ended = loop {
            match t.out.try_recv() {
                Err(mpsc::TryRecvError::Disconnected) => break true,
                // an answer still in flight is taken as it comes
                Ok(_) | Err(mpsc::TryRecvError::Empty) => {}
            }
            if gone.elapsed() > Duration::from_secs(10) {
                break false;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(ended, "the thread ended");
    }
}
