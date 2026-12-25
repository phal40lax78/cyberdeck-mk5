//! `chatqd run start` in a job object that forbids breakaway: the supervisor
//! cannot leave it, so the first launch (with `CREATE_BREAKAWAY_FROM_JOB`) is
//! refused with access denied, and the second (without) succeeds. The run
//! then says `breakaway: false` and `run start` says it dies with its
//! session. A file of its own, since this test puts the whole test process
//! into the job for good, and with it every child it starts afterwards.
//!
//! The other way (a job that allows breakaway, so the supervisor really
//! leaves it) is the Tier 1 check of a real Claude Code session end.
#![cfg(windows)]

use chatq_core::paths::Paths;
use chatq_core::runs::{self as core, State};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};
use windows::Win32::System::Threading::GetCurrentProcess;

/// CHATQD_TEST_BIN, when set at build time, runs these tests against another
/// build of the watcher: the one Windows exe under the name chatqd.exe.
const BIN: &str = match option_env!("CHATQD_TEST_BIN") {
    Some(b) => b,
    None => env!("CARGO_BIN_EXE_chatqd"),
};
const VER: &str = env!("CARGO_PKG_VERSION");
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[test]
fn a_job_that_forbids_breakaway_gets_a_run_that_says_it_dies_with_its_session() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("target")
        .join("test-data")
        .join("chatqd-runs-job");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("data")).unwrap();
    let p = Paths::new(dir.to_str().unwrap());
    fs::write(
        p.loader(),
        format!("# a fake loader\r\n$script:ChatVersion = '{VER}'\r\n"),
    )
    .unwrap();
    // SAFETY: a job with no limits and no name; the handle stays open for
    // the life of the process, as the job's hold on it does.
    let job = unsafe { CreateJobObjectW(None, None) }.unwrap();
    // SAFETY: the pseudo handle of this process needs no closing.
    if unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) }.is_err() {
        eprintln!("this process cannot join a job here: the case checks nothing");
        return;
    }
    let out = Command::new(BIN)
        .args(["run", "start", "cmd /c exit 0", "--root", &p.root])
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .unwrap();
    assert!(out.stderr.is_empty());
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert_eq!(
        text.lines().last(),
        Some("  this run dies with its session"),
        "{text}"
    );
    let id = core::read_all(&p).remove(0).id;
    let t0 = Instant::now();
    while core::read(&p, &id).unwrap().state != State::Done {
        assert!(t0.elapsed() < Duration::from_secs(30));
        sleep(Duration::from_millis(100));
    }
    assert_eq!(core::read(&p, &id).unwrap().breakaway, Some(false));
}
