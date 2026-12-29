//! `chatqrun -Foreground`: chatqd's watch loop in this process, on the same
//! lock, each line it writes to watcher.log said here too. Ctrl+C stops it as
//! `chatqrun -Stop` does; a second one ends the process at once.

use crate::out::{self, Colour};
use crate::req::Request;
use chatq_core::paths::Paths;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// data/stop, once this process holds the lock.
static STOP: OnceLock<PathBuf> = OnceLock::new();

pub fn run(r: &Request) -> i32 {
    if r.root.is_empty() {
        out::error("  the request names no root");
        return 64;
    }
    let text = |k| r.args.get(k).and_then(Value::as_str);
    let culture = text("Culture").map(str::to_string);
    let stop = Paths::new(&r.root).stop();
    chatq_core::log::echo_watcher_log(said);
    let mut held = || stop_on_ctrl_c(stop.clone());
    if chatqd::foreground(&r.root, text("Ps").unwrap_or_default(), culture, &mut held) {
        0
    } else {
        out::say(
            "  a watcher is already running - chatqrun -Stop first",
            Colour::Yellow,
        );
        1
    }
}

/// The console form of a watcher.log line.
fn said(line: &str) {
    let now = chrono::Local::now().format("%H:%M:%S");
    out::say(&format!("  {now}  {line}"), Colour::DarkGray);
}

/// Only from here: before the lock is held, data/stop would stop the watcher
/// that has it.
#[cfg(windows)]
fn stop_on_ctrl_c(stop: PathBuf) {
    use windows::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};
    use windows::core::BOOL;
    static ASKED: AtomicBool = AtomicBool::new(false);
    unsafe extern "system" fn handler(event: u32) -> BOOL {
        let ours = event == CTRL_C_EVENT || event == CTRL_BREAK_EVENT;
        let asked = ours
            && !ASKED.swap(true, Ordering::SeqCst)
            && STOP
                .get()
                .is_some_and(|s| std::fs::write(s, "stop").is_ok());
        // false: the default, which ends the process
        BOOL::from(asked)
    }
    let _ = STOP.set(stop);
    // SAFETY: a handler that lives as long as the process
    let _ = unsafe { SetConsoleCtrlHandler(Some(handler), true) };
}

#[cfg(unix)]
fn stop_on_ctrl_c(stop: PathBuf) {
    static ASKED: AtomicBool = AtomicBool::new(false);
    extern "C" fn handler(_: libc::c_int) {
        ASKED.store(true, Ordering::SeqCst);
    }
    let _ = STOP.set(stop);
    // SAFETY: the handler only sets a flag; SA_RESETHAND gives a second
    // SIGINT its default, which ends the process
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = handler as extern "C" fn(libc::c_int) as usize;
        action.sa_flags = libc::SA_RESETHAND | libc::SA_RESTART;
        libc::sigemptyset(&mut action.sa_mask);
        libc::sigaction(libc::SIGINT, &action, std::ptr::null_mut());
    }
    std::thread::spawn(|| {
        while !ASKED.load(Ordering::SeqCst) {
            std::thread::park_timeout(std::time::Duration::from_millis(200));
        }
        if let Some(stop) = STOP.get() {
            let _ = std::fs::write(stop, "stop");
        }
    });
}
