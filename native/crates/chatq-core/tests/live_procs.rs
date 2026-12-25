//! `live::procs::alive` and `kill_tree` against real processes.
//! Windows only: `kill_tree` ends nothing elsewhere. Rust-only, no vector: PowerShell's Get-Process and
//! `taskkill.exe` are what these two answer, and a process cannot be put in a
//! vector.
#![cfg(windows)]

use chatq_core::live::procs::{alive, kill_tree, snapshot, start_of};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Polls `want` for up to `secs`.
fn within(secs: u64, mut want: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if want() {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn quiet(c: &mut Command) -> Child {
    c.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("a child")
}

/// The pid of `cmd`'s ping, once it is in the table.
fn ping_under(cmd: u32) -> Option<u32> {
    snapshot()?
        .iter()
        .find(|p| p.parent == cmd && p.name.eq_ignore_ascii_case("ping"))
        .map(|p| p.pid)
}

#[test]
fn a_tree_is_alive_until_kill_tree_and_gone_after() {
    let mut child = quiet(Command::new("cmd").args(["/c", "ping", "-n", "30", "127.0.0.1"]));
    let cmd = child.id();
    let mut ping = None;
    assert!(
        within(5, || {
            ping = ping_under(cmd);
            ping.is_some()
        }),
        "ping never appeared under cmd {cmd}"
    );
    let ping = ping.unwrap();
    assert!(alive(cmd), "cmd {cmd}");
    assert!(alive(ping), "ping {ping}");

    assert!(kill_tree(cmd), "taskkill of the tree");
    assert!(
        within(5, || !alive(cmd) && !alive(ping)),
        "cmd {cmd} or ping {ping} still listed"
    );
    assert!(!alive(cmd));
    assert!(!alive(ping));
    // the tree is gone: taskkill finds no such pid and exits non-zero
    assert!(!kill_tree(cmd));
    let _ = child.wait();
}

/// An exited process whose handle another process still holds answers
/// `start_of` (OpenProcess and GetProcessTimes work on it), while the
/// snapshot, as Get-Process, no longer lists it. Here `child` is the handle.
#[test]
fn a_dead_pid_with_a_held_handle_is_not_alive() {
    let mut child = quiet(Command::new("cmd").args(["/c", "exit", "0"]));
    let pid = child.id();
    child.wait().expect("the child to exit");
    // the handle in `child` is still open
    assert!(
        within(5, || !alive(pid)),
        "pid {pid} still in the snapshot after it exited"
    );
    assert!(
        start_of(pid).is_some(),
        "start_of should still answer for a handle-held exited pid"
    );
    assert!(!alive(pid));
    drop(child);
}
