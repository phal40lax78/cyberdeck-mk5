//! The destructive guards of `live::stop::stop` against real processes.
//! Windows only. Rust-only, no vector: PowerShell's `ChatStopSeam` replaces the kill and the claude-process
//! check these pin, and a process cannot be put in a vector.
//!
//! Ownership needs a VS Code parent, so each case copies `cmd.exe` to
//! `Code.exe`, starts it first, and has it start the child, itself a copy of
//! `cmd.exe` under the name the case wants. The registry entry says
//! `claude-vscode`, idle, with `procStart` from the child's real start. `stop`
//! runs with real seams but `sleep`, `log` and `note`, which record.
#![cfg(windows)]

use chatq_core::live::background::instant_of_filetime;
use chatq_core::live::procs::{self, alive, kill_tree, snapshot, start_of};
use chatq_core::live::registry::{RegistryCache, read_registry};
use chatq_core::live::stop::{Judged, Old, StopAsk, StopSeams, stop};
use chatq_core::live::types::Entry;
use chatq_core::time::{Flavour, Instant, Zone};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

const SID: &str = "s1234567890";
const SHORT: &str = "s1234567";

/// What `note` was told: each window, with its start.
type Notes = Vec<(i32, Option<Instant>)>;

/// Polls `want` for up to `secs`.
fn within(secs: u64, mut want: impl FnMut() -> bool) -> bool {
    let end = std::time::Instant::now() + Duration::from_secs(secs);
    loop {
        if want() {
            return true;
        }
        if std::time::Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The pid of the process named `name` (case-blind, `.exe` cut) under `parent`.
fn child_named(parent: u32, name: &str) -> Option<u32> {
    snapshot()?
        .iter()
        .find(|p| p.parent == parent && p.name.eq_ignore_ascii_case(name))
        .map(|p| p.pid)
}

/// `Code.exe` and its child, started and listed; both are taken down with
/// the case.
struct Tree {
    dir: PathBuf,
    code: Child,
    child: u32,
    started: u64,
}

impl Tree {
    /// `child_exe` is the image name the child runs under, e.g. `claude-x.exe`.
    fn start(case: &str, child_exe: &str) -> Tree {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("live-stop-guards")
            .join(case);
        std::fs::create_dir_all(&dir).expect("a case folder");
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let cmd = Path::new(&root).join("System32").join("cmd.exe");
        let code_exe = dir.join("Code.exe");
        let child_path = dir.join(child_exe);
        std::fs::copy(&cmd, &code_exe).expect("a Code.exe copy");
        std::fs::copy(&cmd, &child_path).expect("a child copy");
        let code = Command::new(&code_exe)
            .arg("/c")
            .arg(&child_path)
            .args(["/c", "ping", "-n", "60", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("Code.exe");
        let stem = child_exe.trim_end_matches(".exe");
        let mut found = None;
        assert!(
            within(10, || {
                found = child_named(code.id(), stem);
                found.is_some()
            }),
            "{child_exe} never appeared under Code.exe {}",
            code.id()
        );
        let child = found.unwrap();
        let started = start_of(child).expect("the child's start");
        Tree {
            dir,
            code,
            child,
            started,
        }
    }

    fn code_pid(&self) -> i32 {
        self.code.id() as i32
    }

    /// The registry entry: idle, a window's, with `proc_start` as given.
    fn entry(&self, proc_start: Value) -> Entry {
        Entry {
            pid: self.child as i32,
            session_id: SID.into(),
            status: "idle".into(),
            kind: "interactive".into(),
            entrypoint: "claude-vscode".into(),
            proc_start: Some(proc_start),
            ..Entry::default()
        }
    }

    /// `procStart` as the child's real start plus `ticks`.
    fn start_plus(&self, ticks: u64) -> Value {
        Value::String((self.started + ticks).to_string())
    }

    /// stop() over this tree, real seams but sleep, log and note.
    fn run(
        &self,
        proc_start: Value,
        host_pid: i32,
        started_before: Option<Instant>,
    ) -> (Judged, Vec<String>, Notes) {
        let e = self.entry(proc_start);
        let sessions = self.dir.join("sessions");
        std::fs::create_dir_all(&sessions).expect("a registry folder");
        let file = json!({
            "pid": e.pid,
            "sessionId": e.session_id,
            "status": e.status,
            "kind": e.kind,
            "entrypoint": e.entrypoint,
            "procStart": e.proc_start,
        });
        std::fs::write(sessions.join(format!("{}.json", e.pid)), file.to_string())
            .expect("a registry file");
        let live = [e];
        let ask = StopAsk {
            sid: SID,
            transcript: None,
            registry_dir: &sessions,
            judge_only: false,
            grace_seconds: 0,
            host_pid,
            started_before,
        };
        let mut log = Vec::new();
        let mut notes = Vec::new();
        let machine = std::env::var("COMPUTERNAME").unwrap_or_default();
        let mut get_procs = procs::table;
        let is_alive = |p: i32| u32::try_from(p).is_ok_and(alive);
        let mut registry = |d: &Path| {
            read_registry(d, &mut RegistryCache::default(), Flavour::Desktop).unwrap_or_default()
        };
        let mut sleep = |_: u32| {};
        let mut kill = |p: i32| u32::try_from(p).is_ok_and(kill_tree);
        let mut before = || {};
        let mut logger = |l: &str| log.push(l.to_string());
        let mut note = |h: i32, st: Option<Instant>| notes.push((h, st));
        let mut seams = StopSeams {
            procs: &mut get_procs,
            lookup: None,
            alive_seam: None,
            alive: &is_alive,
            machine: &machine,
            registry: &mut registry,
            sleep: &mut sleep,
            stop: None,
            kill: &mut kill,
            before_end: &mut before,
            log: &mut logger,
            note: &mut note,
            is_windows: true,
        };
        let got = stop(&live, &ask, &mut seams, Flavour::Desktop, Zone::Local).expect("judged");
        (got, log, notes)
    }

    /// The child is still listed after the run: nothing ended it.
    fn survives(&self) -> bool {
        alive(self.child)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        kill_tree(self.code.id());
        let _ = self.code.wait();
    }
}

fn killed_says(log: &[String], pid: u32) {
    assert_eq!(
        log,
        [format!("show: ended idle chat process {pid} ({SHORT})")]
    );
}

/// Case 1: A decoy name: `xclaude` is not `^(claude|node)`.
#[test]
fn a_decoy_name_is_not_ended() {
    let t = Tree::start("decoy", "xclaude.exe");
    let (j, log, notes) = t.run(t.start_plus(0), 0, None);
    assert_eq!(j.old, Old::None);
    assert!(j.stopped.is_empty());
    assert!(log.is_empty());
    assert!(notes.is_empty());
    assert!(t.survives());
}

/// Case 2: The name match: `claude-x` is ended, its whole tree with it, and the
/// window is noted.
#[test]
fn a_claude_name_is_ended_with_its_tree() {
    let t = Tree::start("named", "claude-x.exe");
    let ping = {
        let mut p = None;
        assert!(within(10, || {
            p = child_named(t.child, "ping");
            p.is_some()
        }));
        p.unwrap()
    };
    let (j, log, notes) = t.run(t.start_plus(0), 0, None);
    assert_eq!(j.old, Old::Ended);
    assert_eq!(j.stopped, [t.child as i32]);
    assert_eq!(j.host_pids, [t.code_pid()]);
    killed_says(&log, t.child);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].0, t.code_pid());
    assert!(notes[0].1.is_some());
    assert!(
        within(5, || !alive(t.child) && !alive(ping)),
        "the tree of {} still listed",
        t.child
    );
}

/// Case 3: `procStart`: exactly 3 s off passes (`-gt`), one tick more does not,
/// and one that is not 17+ digits is unreadable and fails open.
#[test]
fn proc_start_is_held_to_three_seconds() {
    let t = Tree::start("slack-exact", "claude-x.exe");
    let (j, log, _) = t.run(t.start_plus(30_000_000), 0, None);
    assert_eq!(j.old, Old::Ended);
    killed_says(&log, t.child);

    let t = Tree::start("slack-over", "claude-x.exe");
    let (j, log, _) = t.run(t.start_plus(30_000_001), 0, None);
    assert_eq!(j.old, Old::None);
    assert!(log.is_empty());
    assert!(t.survives());

    let t = Tree::start("slack-text", "claude-x.exe");
    let (j, log, _) = t.run(Value::from("abc"), 0, None);
    assert_eq!(j.old, Old::Ended);
    killed_says(&log, t.child);
}

/// Case 4: `host_pid`: the window's own is ended, another's is none.
#[test]
fn only_the_named_window_is_ended() {
    let t = Tree::start("host-other", "claude-x.exe");
    let (j, log, _) = t.run(t.start_plus(0), t.code_pid() + 4, None);
    assert_eq!(j.old, Old::None);
    assert!(log.is_empty());
    assert!(t.survives());

    let t = Tree::start("host-own", "claude-x.exe");
    let (j, log, _) = t.run(t.start_plus(0), t.code_pid(), None);
    assert_eq!(j.old, Old::Ended);
    killed_says(&log, t.child);
}

/// Case 5: `started_before`: a cutoff before the child's start leaves it alone, one
/// after it does not.
#[test]
fn a_process_started_after_the_cutoff_is_not_ended() {
    let t = Tree::start("cutoff-before", "claude-x.exe");
    let before = instant_of_filetime(t.started - 10_000_000).expect("an instant");
    let (j, log, _) = t.run(t.start_plus(0), 0, Some(before));
    assert_eq!(j.old, Old::None);
    assert!(log.is_empty());
    assert!(t.survives());

    let t = Tree::start("cutoff-after", "claude-x.exe");
    let after = instant_of_filetime(t.started + 10_000_000).expect("an instant");
    let (j, log, _) = t.run(t.start_plus(0), 0, Some(after));
    assert_eq!(j.old, Old::Ended);
    killed_says(&log, t.child);
}
