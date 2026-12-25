// The process's own log: a sample every so often from a thread of its own,
// and at exit the loaded modules and the mapped files. The spike's modes
// write <exe dir>/data/spike.log, a sample every 10 s; the panel writes
// <data folder>/logs/overlay-panel.log, a sample a minute, so its host's
// data folder holds all it writes (main.rs). Past 1 MB a log is moved to
// <name>.1, over the one before, and begun again, as the tool's own logs
// are (Add-ChatqLogLine, src/queue.ps1): two of them at most.
// The figures a sample gives are the system's own: selflog/win.rs on Windows,
// mac/selflog.rs on a Mac.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock, TryLockError};
use std::time::{Duration, Instant};

use crate::win32;

#[cfg_attr(windows, path = "selflog/win.rs")]
#[cfg_attr(not(windows), path = "mac/selflog.rs")]
mod sys;
pub use sys::counts;
#[cfg(windows)]
pub(crate) use sys::thread_count;

const MB: f64 = 1024.0 * 1024.0;
/// Past this a log is moved aside (Add-ChatqLogLine's 1 MB).
const ROLL: u64 = 1024 * 1024;

#[derive(Debug)]
struct Log {
    /// None only while it is moved aside
    file: Option<File>,
    path: PathBuf,
    size: u64,
}

static LOG: OnceLock<Mutex<Log>> = OnceLock::new();
static START: OnceLock<Instant> = OnceLock::new();
static MAX_PRIVATE: AtomicUsize = AtomicUsize::new(0);

pub fn data_dir() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("data")
}

fn try_open(path: &Path) -> std::io::Result<File> {
    File::options().create(true).append(true).open(path)
}

/// Opens the log at `path`, starts the sampler, every `every`, arms a
/// watchdog that ends the process 20 s past its run time should the event
/// loop ever hang, and logs any panic. A log that cannot be made or opened
/// (the disk full) loses its lines and nothing else: the next line tries
/// again.
pub fn start(path: PathBuf, args: &str, seconds: u64, every: Duration) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let file = try_open(&path).ok();
    let size = file
        .as_ref()
        .and_then(|f| f.metadata().ok())
        .map_or(0, |m| m.len());
    let _ = LOG.set(Mutex::new(Log { file, path, size }));
    let _ = START.set(Instant::now());
    line(&format!("start pid={} {args}", std::process::id()));
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(every);
            line(&sys::sample());
        }
    });
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(seconds + 20));
        // never waits for the lock: a thread that hung holding it must not
        // keep the process from exiting
        line_nowait("watchdog: the event loop did not end, exiting");
        std::process::exit(3);
    });
    hook_panics();
}

/// A panic goes into the log as well as to the console, which may be closed
/// by the time anyone looks (the renderer's size panic of 2026-10-20 reached
/// only the console). No backtrace: the release build is stripped of
/// symbols.
fn hook_panics() {
    let console = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        // never waits for the lock: this thread may be the one holding it
        // (a panic inside a log line), and the hook would wait for itself
        line_nowait(&format!(
            "PANIC on thread {}: {}",
            thread.name().unwrap_or("?"),
            info.to_string().replace('\n', " ")
        ));
        console(info);
    }));
}

/// The log at `path` made and opened, its folder with it; an error where
/// `start` would carry on without a file.
fn open_log(path: PathBuf) -> std::io::Result<Log> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = try_open(&path)?;
    let size = file.metadata().map_or(0, |m| m.len());
    Ok(Log {
        file: Some(file),
        path,
        size,
    })
}

/// The link's start (--device): the log at `path`, no sampler (its window
/// figures mean nothing there), no watchdog (the link has no run time), and an
/// error where `start` would carry on without a file: a link that cannot log
/// cannot say why it is not working, so it does not start. Once only: a
/// second call is `AlreadyExists`.
pub fn begin(path: PathBuf, args: &str) -> std::io::Result<()> {
    let log = open_log(path)?;
    LOG.set(Mutex::new(log)).map_err(|_| {
        std::io::Error::new(std::io::ErrorKind::AlreadyExists, "the log is already open")
    })?;
    let _ = START.set(Instant::now());
    line(&format!("start pid={} {args}", std::process::id()));
    hook_panics();
    Ok(())
}

pub fn line(text: &str) {
    // before start there is no log: a unit test's run of the panel's parts
    let (Some(start), Some(log)) = (START.get(), LOG.get()) else {
        return;
    };
    line_into(log, *start, text, true);
}

/// A line that is dropped rather than waited for when the log is in use:
/// for the panic hook and the watchdog, which must return whoever holds it.
fn line_nowait(text: &str) {
    let (Some(start), Some(log)) = (START.get(), LOG.get()) else {
        return;
    };
    line_into(log, *start, text, false);
}

/// A line into `log`; false when `wait` is off and the log is held (by this
/// thread or another), so the line is lost. A lock a panic poisoned is
/// used all the same.
fn line_into(log: &Mutex<Log>, start: Instant, text: &str, wait: bool) -> bool {
    let secs = start.elapsed().as_secs_f64();
    let text = format!("{secs:7.1}s {} {text}\n", win32::local_hms());
    let mut log = if wait {
        log.lock().unwrap_or_else(|e| e.into_inner())
    } else {
        match log.try_lock() {
            Ok(g) => g,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return false,
        }
    };
    append(&mut log, &text, ROLL);
    true
}

static SAID: OnceLock<Mutex<Log>> = OnceLock::new();

/// A line the character said, into `lines.log` beside the process's log:
/// one row a line, the day and time, the event's id (`talk` for small
/// talk), the skin and its version, and the words as shown. Past 1 MB it
/// is erased and begun again: one file, no old copy. The words can name a chat by its title; the
/// file stays in the data folder.
pub fn said(skin: &str, version: &str, id: &str, text: &str) {
    // before start there is no log: a unit test's run of the panel's parts
    let Some(log) = LOG.get() else {
        return;
    };
    // a file that cannot be opened or written - locked, read-only, the
    // disk full - loses its rows and nothing else: this runs as a line is
    // shown, and the log is not worth the panel
    let said = SAID.get_or_init(|| {
        let path = log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .path
            .with_file_name("lines.log");
        let file = try_open(&path).ok();
        let size = file
            .as_ref()
            .and_then(|f| f.metadata().ok())
            .map_or(0, |m| m.len());
        Mutex::new(Log { file, path, size })
    });
    let row = said_row(&win32::local_stamp(), skin, version, id, text);
    said_into(
        &mut said.lock().unwrap_or_else(|e| e.into_inner()),
        &row,
        ROLL,
    );
}

/// A row into the lines' log, never a panic: a file not open is opened
/// again, a row that cannot be written is lost. Past `cap` the file is
/// erased; one that cannot be is tried again at the next row.
fn said_into(log: &mut Log, row: &str, cap: u64) {
    if log.file.is_none() {
        log.file = try_open(&log.path).ok();
    }
    let wrote = log
        .file
        .as_mut()
        .is_some_and(|f| f.write_all(row.as_bytes()).is_ok());
    if wrote {
        log.size += row.len() as u64;
    }
    if log.size > cap {
        log.file = None;
        if std::fs::write(&log.path, b"").is_ok() {
            log.size = 0;
        }
    }
}

/// A row of `lines.log`: a line of several rows is one row here.
fn said_row(stamp: &str, skin: &str, version: &str, id: &str, text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{stamp} {skin} {version} {id:<8} {text}\n")
}

/// A line into the log, never a panic: a file not open is opened again, a
/// line that cannot be written (the disk full) is lost and not counted.
fn append(log: &mut Log, text: &str, roll_at: u64) {
    if log.file.is_none() {
        log.file = try_open(&log.path).ok();
    }
    let wrote = log
        .file
        .as_mut()
        .is_some_and(|f| f.write_all(text.as_bytes()).is_ok());
    if wrote {
        log.size += text.len() as u64;
    }
    if log.size > roll_at {
        roll(log);
    }
}

/// The log moved to <name>.1, over the one before, and begun again. One
/// that cannot be moved - open elsewhere - is written on, and tried again
/// at the next line; a new one that cannot be opened is tried again at the
/// next line too.
fn roll(log: &mut Log) {
    let mut old = log.path.clone().into_os_string();
    old.push(".1");
    // closed first, so nothing of it is left to write as it moves
    log.file = None;
    let _ = std::fs::remove_file(&old);
    let moved = std::fs::rename(&log.path, &old).is_ok();
    log.file = try_open(&log.path).ok();
    if moved {
        log.size = 0;
    }
}

/// The last sample and the peak; on Windows the modules and fonts after them.
pub fn finish() {
    line(&sys::sample());
    line(&format!(
        "max {}={:.1}MB (of the samples)",
        sys::MEMORY,
        MAX_PRIVATE.load(SeqCst) as f64 / MB
    ));
    #[cfg(windows)]
    sys::loaded();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Past its size a log goes to <name>.1, over the one before, and a
    /// new one begins: two files at most, the newest lines in the first.
    #[test]
    fn a_log_rolls_to_one_old_copy() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("selflog-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.log");
        let mut log = Log {
            file: try_open(&path).ok(),
            path: path.clone(),
            size: 0,
        };
        for n in 0..5 {
            append(&mut log, &format!("line {n}\n"), 12);
        }
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        drop(log);
        assert_eq!(read(&path), "line 4\n");
        assert_eq!(read(&dir.join("x.log.1")), "line 2\nline 3\n");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The link's log is an error, not a lost line, where it cannot be
    /// opened (--device's `begin`; `begin` itself is not called in a unit
    /// test, which would capture the whole test process's lines: the
    /// process test in device/ltests.rs covers it).
    #[test]
    fn a_log_that_cannot_be_opened_is_an_error_for_the_link() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("selflog-open-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a-file");
        std::fs::write(&file, b"x").unwrap();
        // a folder cannot be made under a file
        assert!(open_log(file.join("device.log")).is_err());
        let ok = open_log(dir.join("sub").join("device.log")).unwrap();
        assert_eq!(ok.size, 0);
        drop(ok);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The process's log never panics: a line that cannot be written is
    /// lost and not counted, and a log that could not be begun again (the
    /// folder gone) is opened at the next line once it can be.
    #[test]
    fn a_log_that_cannot_write_loses_lines_not_the_panel() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("selflog-fail-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.log");
        std::fs::write(&path, b"").unwrap();
        // a handle that cannot be written to: what a full disk gives
        let mut log = Log {
            file: Some(File::open(&path).unwrap()),
            path: path.clone(),
            size: 0,
        };
        append(&mut log, "lost\n", 100);
        assert_eq!(log.size, 0, "a lost line is not counted");

        // past its size, the folder gone: no move, no new file, no panic
        log.file = try_open(&path).ok();
        append(&mut log, "kept\n", 3);
        drop(log);
        std::fs::remove_dir_all(&dir).unwrap();
        let mut log = Log {
            file: None,
            path: path.clone(),
            size: 99,
        };
        append(&mut log, "lost\n", 3);
        assert!(log.file.is_none());
        std::fs::create_dir_all(&dir).unwrap();
        append(&mut log, "back\n", 1000);
        drop(log);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "back\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The panic hook's line, made while this thread holds the log (a panic
    /// inside a line), returns and loses the line rather than waiting for
    /// the lock it holds itself; with the log free, or poisoned, it is
    /// written.
    #[test]
    fn a_line_without_waiting_returns_while_the_log_is_held() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("selflog-held-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.log");
        let log = Mutex::new(Log {
            file: try_open(&path).ok(),
            path: path.clone(),
            size: 0,
        });
        let start = Instant::now();
        {
            let _held = log.lock().unwrap();
            assert!(!line_into(&log, start, "never written", false));
        }
        assert!(line_into(&log, start, "free", false));

        // a panic while the lock was held poisons it; the line is written
        std::thread::scope(|s| {
            let _ = s
                .spawn(|| {
                    let _held = log.lock().unwrap();
                    panic!("poisoned on purpose");
                })
                .join();
        });
        assert!(log.is_poisoned());
        assert!(line_into(&log, start, "poisoned", false));
        assert!(line_into(&log, start, "poisoned, waiting", true));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("never written"));
        assert!(text.contains(" free\n"));
        assert!(text.contains(" poisoned\n"));
        assert!(text.contains(" poisoned, waiting\n"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A row of lines.log: the stamp, the id padded to a column, the words
    /// on one row whatever breaks they had.
    #[test]
    fn a_said_line_is_one_row() {
        assert_eq!(
            said_row(
                "2026-12-17 21:50:03",
                "skippy",
                "4.19.0",
                "talk",
                "Tokens today: 45k.\nThank you."
            ),
            "2026-12-17 21:50:03 skippy 4.19.0 talk     Tokens today: 45k. Thank you.\n"
        );
        assert_eq!(
            said_row(
                "2026-12-17 21:50:03",
                "default",
                "1.0.0",
                "tokfirst",
                "Hello."
            ),
            "2026-12-17 21:50:03 default 1.0.0 tokfirst Hello.\n"
        );
    }

    /// The lines' log never panics: a file that cannot be opened loses
    /// its rows, is opened at the next row once it can be, and past its
    /// cap is erased, with no old copy.
    #[test]
    fn a_lines_log_that_cannot_open_loses_rows_not_the_panel() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("selflog-said-test");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("lines.log");
        let mut log = Log {
            file: try_open(&path).ok(),
            path: path.clone(),
            size: 0,
        };
        assert!(log.file.is_none(), "no folder, no file");
        said_into(&mut log, "lost\n", 12);
        assert_eq!(log.size, 0);
        std::fs::create_dir_all(&dir).unwrap();
        for n in 0..3 {
            said_into(&mut log, &format!("row {n}\n"), 10);
        }
        drop(log);
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        assert!(!dir.join("lines.log.1").exists());
        assert_eq!(read(&path), "row 2\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
