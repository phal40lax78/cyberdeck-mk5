// A one-shot job off the window's thread, whose end is always told. A
// thread spawned by hand could die of a panic, or never start, and leave the
// flag that waits for it set for ever. Every such job in the console goes
// through [run] or [then] (the test below holds the console to it; a thread
// that must be raw says why in a `raw-thread:` comment).

use super::{Shell, selflog};
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

thread_local! {
    static CAUGHT: Cell<bool> = const { Cell::new(false) };
}

/// Why a job has no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Failed {
    /// its thread did not start: nothing was done
    NotStarted,
    /// it panicked (the log has the words): some of it may be done
    Panicked,
}

impl Failed {
    pub fn why(self) -> &'static str {
        match self {
            Failed::NotStarted => "its thread did not start",
            Failed::Panicked => "it failed (the log says why)",
        }
    }

    /// The words of a job that writes: `nothing` starts them only where
    /// that much is known.
    pub fn said(self, nothing: &str) -> String {
        match self {
            Failed::NotStarted => format!("{nothing} - {}", self.why()),
            Failed::Panicked => {
                "it failed partway - look before trying again (the log says why)".into()
            }
        }
    }
}

/// Whether this thread runs a job of [run]'s, whose panic is caught there:
/// the console's panic hook must not end the process for it.
pub(super) fn caught() -> bool {
    CAUGHT.get()
}

/// `work` on a thread of its own named `name`, and `done` given what it
/// made: on that thread, or, where it did not start, on the caller's at once.
pub(super) fn run<T: 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(Result<T, Failed>) + Send + 'static,
) {
    let done = Arc::new(Mutex::new(Some(done)));
    let theirs = done.clone();
    let spawned = std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            CAUGHT.set(true);
            let r = catch_unwind(AssertUnwindSafe(work)).map_err(|_| Failed::Panicked);
            CAUGHT.set(false);
            give(&theirs, r);
        });
    if let Err(e) = spawned {
        selflog::line(&format!("console: {name}: the thread did not start: {e}"));
        give(&done, Err(Failed::NotStarted));
    }
}

fn give<R>(done: &Mutex<Option<impl FnOnce(R)>>, r: R) {
    let done = done.lock().ok().and_then(|mut g| g.take());
    if let Some(done) = done {
        done(r);
    }
}

/// [run], with `done` on the window's thread.
pub(super) fn then<T: Send + 'static>(
    name: &str,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(&Shell, Result<T, Failed>) + Send + 'static,
) {
    let post = poster();
    run(name, work, move |r| post(Box::new(move |s| done(s, r))));
}

type Posted = Box<dyn FnOnce(&Shell) + Send>;

/// What puts a call on the window's thread.
#[cfg(not(test))]
pub(super) fn poster() -> impl FnOnce(Posted) + Send + 'static {
    |f: Posted| {
        // fails only once the event loop is gone, with the window
        if let Err(e) = slint::invoke_from_event_loop(move || super::with_shell(|s| f(s))) {
            selflog::line(&format!("console: a job's end not delivered: {e}"));
        }
    }
}

/// A test has no event loop: the calls go to its [inbox], if it made one.
#[cfg(test)]
pub(super) fn poster() -> impl FnOnce(Posted) + Send + 'static {
    let to = INBOX.with(|i| i.borrow().clone());
    move |f: Posted| {
        if let Some(to) = to {
            to.send(f).ok();
        }
    }
}

#[cfg(test)]
thread_local! {
    static INBOX: std::cell::RefCell<Option<std::sync::mpsc::Sender<Posted>>> =
        const { std::cell::RefCell::new(None) };
}

/// Where the ends of the jobs this thread starts from now on arrive.
#[cfg(test)]
pub(super) fn inbox() -> std::sync::mpsc::Receiver<Posted> {
    let (tx, rx) = std::sync::mpsc::channel();
    INBOX.with(|i| *i.borrow_mut() = Some(tx));
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    fn ran<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, Failed> {
        let (tx, rx) = channel();
        run("console-test", work, move |r| {
            tx.send(r).unwrap();
        });
        rx.recv_timeout(Duration::from_secs(30)).unwrap()
    }

    #[test]
    fn a_job_is_always_answered() {
        assert_eq!(ran(|| 7), Ok(7));
        assert_eq!(
            ran(|| -> u8 { panic!("on purpose") }),
            Err(Failed::Panicked)
        );
        // and the thread that asked is none of its jobs'
        assert!(!caught());
    }

    /// The console's real hook, in a child run of this test alone: a job's
    /// panic is answered and the child lives on to exit 7. That the hook still
    /// ends the console on any other thread is open_native's test.
    #[test]
    fn the_consoles_hook_lets_a_jobs_panic_be_answered() {
        const CHILD: &str = "CHATQ_TEST_WORKER_CHILD";
        if std::env::var_os(CHILD).is_some() {
            crate::console::set_panic_hook();
            assert_eq!(
                ran(|| -> u8 { panic!("on purpose") }),
                Err(Failed::Panicked)
            );
            std::process::exit(7);
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "console::worker::tests::the_consoles_hook_lets_a_jobs_panic_be_answered",
                "--test-threads=1",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(7), "{out:?}");
    }

    /// The console's sources spawn no thread of their own but here, or with
    /// a `raw-thread: <why>` comment just above.
    #[test]
    fn no_thread_is_spawned_past_the_helper() {
        const SPAWNS: [&str; 5] = [
            "thread::spawn",
            "thread::Builder",
            "thread::scope",
            "thread::{",
            "spawn_scoped",
        ];
        fn scan(dir: &Path, bad: &mut Vec<String>, seen: &mut usize) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    scan(&p, bad, seen);
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rs") || p.ends_with("console/worker.rs") {
                    continue;
                }
                *seen += 1;
                let text = std::fs::read_to_string(&p).unwrap();
                let lines: Vec<&str> = text.lines().collect();
                for (i, l) in lines.iter().enumerate() {
                    if !SPAWNS.iter().any(|w| l.contains(w)) {
                        continue;
                    }
                    let marked = lines[i.saturating_sub(3)..i].iter().any(|m| {
                        m.split_once("// raw-thread:")
                            .is_some_and(|(_, why)| !why.trim().is_empty())
                    });
                    if !marked {
                        bad.push(format!("{}: {}", p.display(), l.trim()));
                    }
                }
            }
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src")
            .join("console");
        let (mut bad, mut seen) = (Vec::new(), 0);
        scan(&root, &mut bad, &mut seen);
        assert!(seen > 20, "{seen} files looked at");
        assert!(
            bad.is_empty(),
            "use console::worker, or say why not:\n{}",
            bad.join("\n")
        );
    }
}
