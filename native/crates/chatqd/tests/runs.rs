//! `chatqd run` against throwaway roots under native/target/test-data (never
//! a real data folder, never %TEMP%), built as tests/watch.rs is: the built
//! chatqd, run as a process. The command a run starts is `fake-run.cmd`
//! ([write_fake]), never PowerShell: it prints one `ok` and one `FAIL` line
//! in the format of tests/run-tests.ps1's `Check`, waits with `ping` (a child
//! of the recorded pid, so it stands for the tree a stop must end) and exits
//! with the code it was given. Nothing asserts on elapsed time: each case
//! waits, with a generous bound, for a state.
//!
//! Every run a case leaves is ended by [Root]'s drop, and every process this
//! file starts is hidden (`CREATE_NO_WINDOW`; chatqd itself has no console).
#![cfg(windows)]

use chatq_core::fsx::{lock_held, try_lock};
use chatq_core::live::procs;
use chatq_core::paths::Paths;
use chatq_core::runs::{self as core, By, NewRun, Procs, Record, State};
use chatq_core::time::{Zone, stamp_utc};
use serde_json::Value;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// CHATQD_TEST_BIN, when set at build time, runs these tests against another
/// build of the watcher: the one Windows exe under the name chatqd.exe.
const BIN: &str = match option_env!("CHATQD_TEST_BIN") {
    Some(b) => b,
    None => env!("CARGO_BIN_EXE_chatqd"),
};
const VER: &str = env!("CARGO_PKG_VERSION");
const TARGET: &str = chatq_core::launch::TARGET;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `fake-run.cmd <seconds> <exit>`. `ping -n`, not `timeout`, which refuses
/// redirected stdin.
const FAKE: &str = "@echo off\r\n\
echo   ok    a\r\n\
echo   FAIL  b\r\n\
set /a N=%1+1\r\n\
ping -n %N% 127.0.0.1 >nul\r\n\
exit /b %2\r\n";

/// Embedded quotes, a trailing backslash and Korean text: what Windows
/// PowerShell 5.1 mangles in a native argument. `cmd /u` is the command's
/// own, so what `echo` writes to the log is UTF-16 and no code page changes
/// it ([Root::log_utf16]).
const HARD: &str = r#"cmd /u /c echo say "two words" 한글 C:\back\"#;
const HARD_LOG: &str = r#"say "two words" 한글 C:\back\"#;

struct Root {
    dir: PathBuf,
    p: Paths,
}

fn root(name: &str) -> Root {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("target")
        .join("test-data")
        .join(format!("chatqd-runs-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("data")).unwrap();
    let r = Root {
        p: Paths::new(dir.to_str().unwrap()),
        dir,
    };
    r.loader(VER);
    fs::write(r.dir.join("fake-run.cmd"), FAKE).unwrap();
    r
}

/// Ends what a case left: every run's command tree whose recorded start
/// still matches (a reused pid is not touched), and so its supervisor, which
/// ends by itself once its command has.
impl Drop for Root {
    fn drop(&mut self) {
        let procs = Procs::new();
        for rec in core::read_all(&self.p) {
            if let Some(pid) = rec.pid
                && procs.alive(pid, rec.pid_start)
            {
                procs::kill_tree(pid);
            }
        }
    }
}

fn kill_only(pid: u32) {
    let sys = std::env::var("SystemRoot").unwrap();
    let ok = Command::new(format!(r"{sys}\System32\taskkill.exe"))
        .args(["/PID", &pid.to_string(), "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .unwrap()
        .success();
    assert!(ok, "taskkill {pid}");
}

fn until(secs: u64, what: impl Fn() -> bool) {
    let t0 = Instant::now();
    while !what() {
        assert!(
            t0.elapsed() < Duration::from_secs(secs),
            "not within {secs} s"
        );
        sleep(Duration::from_millis(100));
    }
}

fn alive(pid: u32) -> bool {
    procs::alive(pid)
}

/// The processes whose parent is `pid`.
fn children(pid: u32) -> Vec<u32> {
    procs::snapshot()
        .unwrap()
        .iter()
        .filter(|p| p.parent == pid)
        .map(|p| p.pid)
        .collect()
}

fn parent(pid: u32) -> u32 {
    procs::snapshot()
        .unwrap()
        .iter()
        .find(|p| p.pid == pid)
        .map(|p| p.parent)
        .unwrap()
}

impl Root {
    fn loader(&self, version: &str) {
        let text = format!("# a fake loader\r\n$script:ChatVersion = '{version}'\r\n");
        fs::write(self.p.loader(), text).unwrap();
    }

    fn root_arg(&self) -> &str {
        &self.p.root
    }

    /// `chatqd <args> --root R`: no `CHATQ_RUN_*` of the test's own, stdin
    /// closed, both outputs piped.
    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
        c.args(args)
            .args(["--root", self.root_arg()])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW);
        for n in [
            "CHATQ_RUN_START",
            "CHATQ_RUN_STOP",
            "CHATQ_RUN_WAIT",
            "CHATQ_RUN_GO",
            "CHATQ_RUN_REFUSE",
            "CHATQ_RUN_NAME",
            "CHATQ_RUN_CWD",
            "CHATQ_RUN_ALL",
            "CHATQ_RUN_JSON",
            "CHATQ_RUN_START_WAIT_MS",
        ] {
            c.env_remove(n);
        }
        c
    }

    /// Runs `c` to its end: the exit code and stdout. Stderr is always empty:
    /// nothing goes there (it goes nowhere in a GUI-subsystem exe).
    fn finish(mut c: Command) -> (i32, String) {
        let o = c.output().unwrap();
        assert!(o.stderr.is_empty(), "stderr: {:?}", o.stderr);
        (
            o.status.code().unwrap(),
            String::from_utf8(o.stdout).unwrap(),
        )
    }

    fn out(&self, args: &[&str]) -> (i32, String) {
        Root::finish(self.cmd(args))
    }

    /// `run start <command>`, which must be answered at once, and the id.
    fn start(&self, command: &str) -> String {
        self.start_with(command, &[])
    }

    fn start_with(&self, command: &str, more: &[&str]) -> String {
        let mut args = vec!["run", "start", command];
        args.extend(more);
        let (code, text) = self.out(&args);
        assert_eq!(code, 0, "{text}");
        id_of(&text)
    }

    fn fake(&self, secs: u32, exit: i32) -> String {
        format!(
            r#""{}" {secs} {exit}"#,
            self.dir.join("fake-run.cmd").display()
        )
    }

    /// The record; a read that lands in the middle of a swap is tried again.
    fn rec(&self, id: &str) -> Record {
        for _ in 0..40 {
            if let Some(rec) = core::read(&self.p, id) {
                return rec;
            }
            sleep(Duration::from_millis(50));
        }
        panic!("the record of {id} does not read")
    }

    fn state(&self, id: &str) -> State {
        self.rec(id).state
    }

    fn log(&self, id: &str) -> String {
        String::from_utf8_lossy(&fs::read(core::log_path(&self.p, id)).unwrap_or_default())
            .into_owned()
    }

    /// The log of a command that ran `cmd /u`: UTF-16, as written.
    fn log_utf16(&self, id: &str) -> String {
        let bytes = fs::read(core::log_path(&self.p, id)).unwrap_or_default();
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        String::from_utf16(&units).unwrap()
    }

    /// The command's process, once `held` has recorded it.
    fn pid(&self, id: &str) -> u32 {
        until(30, || self.rec(id).pid.is_some());
        self.rec(id).pid.unwrap()
    }

    /// `run list --all --json`, the shown state and whether it is unwatched.
    fn shown(&self, id: &str) -> (String, bool) {
        let (code, text) = self.out(&["run", "list", "--all", "--json"]);
        assert_eq!(code, 0, "{text}");
        let v: Value = serde_json::from_str(text.trim()).unwrap();
        let row = v
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == id)
            .unwrap_or_else(|| panic!("{id} is not listed: {text}"));
        (
            row["state"].as_str().unwrap().to_string(),
            row["unwatched"].as_bool().unwrap(),
        )
    }

    fn wait_state(&self, id: &str, state: State) {
        until(30, || self.state(id) == state);
    }

    fn lock_held(&self, id: &str) -> bool {
        lock_held(&core::lock_path(&self.p, id))
    }

    /// A run that is `asked`, made as MCP makes one.
    fn ask(&self, command: &str, cwd: &str) -> Record {
        let n = NewRun {
            command,
            name: None,
            cwd,
            by: By::Mcp,
            ask: true,
        };
        core::create(&self.p, &n, chrono::Utc::now(), Zone::Local, &Procs::new()).unwrap()
    }
}

/// The id in `run start`'s first line: `  run #1 <id>  name  (cwd)`.
fn id_of(text: &str) -> String {
    let id = text
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(2))
        .unwrap_or_else(|| panic!("no run line in {text:?}"));
    assert!(core::is_id(id), "{id} in {text:?}");
    id.to_string()
}

#[test]
fn start_returns_while_the_command_still_runs() {
    let r = root("start");
    let (code, text) = r.out(&["run", "start", &r.fake(3, 0), "--name", "quick"]);
    assert_eq!(code, 0, "{text}");
    let id = id_of(&text);
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines[0].starts_with(&format!("  run #1 {id}  quick  (")),
        "{text}"
    );
    assert_eq!(lines[1], format!(r"  log   data\runs\{id}.log"));
    assert_eq!(
        lines[2],
        format!("  wait  chatrun -Wait {id}     stop  chatrun -Stop {id}")
    );
    assert!(
        lines[3].starts_with("  task  \"") && lines[3].ends_with(&format!("\" run wait {id}")),
        "{text}"
    );
    // returned, so `held` did not keep the pipe open: the run goes on
    assert_eq!(r.state(&id), State::Running, "{text}");
    let rec = r.rec(&id);
    let pid = rec.pid.unwrap();
    assert!(alive(pid) && rec.pid_start.is_some());
    assert!(rec.breakaway.is_some());
    assert!(r.lock_held(&id));
    // a second supervisor of the same run is turned away
    assert_eq!(r.out(&["run", "held", "--id", &id]), (1, String::new()));
    assert_eq!(r.state(&id), State::Running);
    r.wait_state(&id, State::Done);
    until(10, || !r.lock_held(&id));
    assert_eq!(r.rec(&id).exit, Some(0));
    assert!(!alive(pid));
}

#[test]
fn a_run_goes_starting_running_failed_and_its_totals_are_recorded() {
    let r = root("states");
    let (code, text) = r.out(&["run", "start", &r.fake(2, 3), "--name", "build"]);
    assert_eq!(code, 0, "{text}");
    let id = id_of(&text);
    let mut seen = Vec::new();
    let t0 = Instant::now();
    loop {
        let s = r.state(&id);
        if seen.last() != Some(&s) {
            seen.push(s);
        }
        if s == State::Failed {
            break;
        }
        assert!(t0.elapsed() < Duration::from_secs(30), "{seen:?}");
        sleep(Duration::from_millis(20));
    }
    assert_eq!(
        seen.first(),
        Some(&State::Running),
        "start waits for running"
    );
    assert!(
        seen.iter()
            .all(|s| matches!(s, State::Running | State::Failed))
    );
    until(10, || !r.lock_held(&id));
    let rec = r.rec(&id);
    assert_eq!(
        (rec.exit, rec.ok, rec.fail, rec.last_line.as_deref()),
        (Some(3), Some(1), Some(1), Some("  FAIL  b"))
    );
    assert!(rec.ended_at.is_some());
    let log = r.log(&id);
    assert!(
        log.contains("  ok    a") && log.contains("  FAIL  b"),
        "{log:?}"
    );
    let (code, list) = r.out(&["run", "list"]);
    assert_eq!(code, 0);
    assert!(
        list.contains("failed") && list.contains("exit 3") && list.contains("1 ok  1 FAIL"),
        "{list}"
    );
    assert!(list.contains("\"  FAIL  b\""), "{list}");
    assert!(list.contains("#-"), "an ended run holds no seq: {list}");
}

#[test]
fn stop_ends_the_run_and_its_whole_tree() {
    let r = root("stop");
    let id = r.start(&r.fake(60, 0));
    let cmd = r.pid(&id);
    until(30, || !children(cmd).is_empty());
    let ping = children(cmd)[0];
    let (code, text) = r.out(&["run", "stop", "1"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("stopping"), "{text}");
    r.wait_state(&id, State::Stopped);
    until(10, || !alive(cmd) && !alive(ping));
    until(10, || !r.lock_held(&id));
    let rec = r.rec(&id);
    assert_eq!((rec.exit, rec.ok, rec.fail), (None, Some(1), Some(1)));
    // a second stop finds it over, and `wait` says it was stopped
    let (code, text) = r.out(&["run", "stop", &id]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("already ended"), "{text}");
    let (code, text) = r.out(&["run", "wait", &id]);
    assert_eq!(code, 130, "{text}");
    assert!(text.lines().next().unwrap().contains("stopped"), "{text}");
}

#[test]
fn a_dead_supervisor_leaves_the_run_unwatched_and_then_lost() {
    let r = root("unwatched");
    let id = r.start(&r.fake(60, 0));
    let cmd = r.pid(&id);
    let held = parent(cmd);
    kill_only(held);
    until(10, || !alive(held));
    // the command goes on, with no one to record its exit code
    assert!(alive(cmd));
    assert_eq!(r.shown(&id), ("running".into(), true));
    let (code, text) = r.out(&["run", "wait", &id]);
    assert_eq!(code, 255, "{text}");
    assert!(
        text.lines().next().unwrap().contains("unwatched")
            && text.lines().next().unwrap().contains("exit code unknown"),
        "{text}"
    );
    // the command ends too: no exit code was ever recorded
    // (taskkill's own exit code is not the proof: [alive] is)
    let _ = procs::kill_tree(cmd);
    until(10, || !alive(cmd));
    assert_eq!(r.shown(&id), ("lost".into(), false));
    let (code, text) = r.out(&["run", "wait", &id]);
    assert_eq!(code, 255, "{text}");
    assert!(text.contains("exit code unknown"), "{text}");
    // nothing was ever written for it
    assert_eq!(r.state(&id), State::Running);
}

#[test]
fn two_stops_at_once_leave_one_consistent_record() {
    let r = root("two-stops");
    let id = r.start(&r.fake(60, 0));
    let cmd = r.pid(&id);
    kill_only(parent(cmd));
    until(10, || r.shown(&id) == ("running".into(), true));
    // no supervisor: each stop ends the tree itself, one at a time
    let a = r.cmd(&["run", "stop", &id]).spawn().unwrap();
    let b = r.cmd(&["run", "stop", &id]).spawn().unwrap();
    let mut said = Vec::new();
    for c in [a, b] {
        let o = c.wait_with_output().unwrap();
        assert!(o.stderr.is_empty());
        assert_eq!(o.status.code(), Some(0));
        said.push(String::from_utf8(o.stdout).unwrap());
    }
    assert!(
        said.iter().any(|s| s.contains("  stopped")),
        "one of them ended it: {said:?}"
    );
    // the other either found it over, or looked while the first held the
    // run's lock and left its request (which no supervisor reads) for it
    assert!(
        said.iter().all(|s| s.contains("  stopped")
            || s.contains("already ended")
            || s.contains("stopping")),
        "{said:?}"
    );
    let rec = r.rec(&id);
    assert_eq!((rec.state, rec.exit), (State::Stopped, None));
    assert!(rec.ended_at.is_some() && !alive(cmd));
    assert_eq!(r.shown(&id), ("stopped".into(), false));
}

#[test]
fn a_stop_against_a_finishing_supervisor_leaves_one_consistent_record() {
    let r = root("stop-race");
    // each run lasts about a second; the stops land before, at and after
    // its end
    std::thread::scope(|s| {
        for delay in [0u64, 400, 800, 1100, 1400, 1800] {
            let r = &r;
            s.spawn(move || {
                let id = r.start(&r.fake(1, 0));
                sleep(Duration::from_millis(delay));
                let (code, text) = r.out(&["run", "stop", &id]);
                assert_eq!(code, 0, "{text}");
                until(30, || {
                    !matches!(r.state(&id), State::Starting | State::Running)
                });
                until(10, || !r.lock_held(&id));
                let rec = r.rec(&id);
                match rec.state {
                    State::Done => assert_eq!(rec.exit, Some(0), "{delay}"),
                    State::Stopped => assert_eq!(rec.exit, None, "{delay}"),
                    s => panic!("{s:?} after {delay} ms"),
                }
                assert!(rec.ended_at.is_some(), "{delay}");
                assert!(!alive(rec.pid.unwrap()), "{delay}");
            });
        }
    });
}

#[test]
fn the_hard_text_reaches_the_command_unchanged_by_argument_and_by_variable() {
    let r = root("quoting");
    let by_arg = r.start(HARD);
    let by_var = {
        let mut c = r.cmd(&["run"]);
        c.env("CHATQ_RUN_START", HARD);
        let (code, text) = Root::finish(c);
        assert_eq!(code, 0, "{text}");
        id_of(&text)
    };
    for id in [&by_arg, &by_var] {
        r.wait_state(id, State::Done);
        assert_eq!(r.rec(id).command, HARD);
        let log = r.log_utf16(id);
        assert_eq!(log.trim_end(), HARD_LOG, "{id}: {log:?}");
    }
}

#[test]
fn the_name_and_the_folder_come_by_variable_and_the_command_never_sees_them() {
    let r = root("variables");
    let cwd = r.dir.join("한글 folder");
    fs::create_dir_all(&cwd).unwrap();
    let mut c = r.cmd(&["run"]);
    c.env(
        "CHATQ_RUN_START",
        r#"cmd /u /c "cd & echo [%CHATQ_RUN_START%][%CHATQ_RUN_NAME%][%CHATQ_RUN_CWD%]""#,
    )
    .env("CHATQ_RUN_NAME", "a name")
    .env("CHATQ_RUN_CWD", &cwd);
    let (code, text) = Root::finish(c);
    assert_eq!(code, 0, "{text}");
    let id = id_of(&text);
    r.wait_state(&id, State::Done);
    let rec = r.rec(&id);
    assert_eq!(rec.name, "a name");
    assert_eq!(Path::new(&rec.cwd), cwd);
    let log = r.log_utf16(&id);
    let lines: Vec<&str> = log.lines().collect();
    // `cd` printed the folder it ran in, and the three names stayed unset
    assert_eq!(
        lines,
        [
            cwd.to_str().unwrap(),
            "[%CHATQ_RUN_START%][%CHATQ_RUN_NAME%][%CHATQ_RUN_CWD%]"
        ],
        "{log:?}"
    );
}

#[test]
fn a_cli_run_keeps_its_secrets_and_an_mcp_run_loses_them() {
    let r = root("env");
    let echo = "echo [%GH_TOKEN%][%MY_VAR%]";
    let mut c = r.cmd(&["run", "start", echo]);
    c.env("GH_TOKEN", "secret").env("MY_VAR", "mine");
    let (code, text) = Root::finish(c);
    assert_eq!(code, 0, "{text}");
    let cli = id_of(&text);
    let ask = r.ask(echo, r.dir.to_str().unwrap());
    let mut c = r.cmd(&["run", "go", &ask.id]);
    c.env("GH_TOKEN", "secret").env("MY_VAR", "mine");
    let (code, text) = Root::finish(c);
    assert_eq!(code, 0, "{text}");
    r.wait_state(&cli, State::Done);
    r.wait_state(&ask.id, State::Done);
    assert_eq!(r.log(&cli).trim_end(), "[secret][mine]");
    assert_eq!(r.log(&ask.id).trim_end(), "[%GH_TOKEN%][mine]");
}

#[test]
fn wait_gives_the_runs_own_exit_code_by_seq_and_by_id() {
    let r = root("wait");
    let id = r.start(&r.fake(3, 3));
    // a seq stops naming the run when it ends: `wait` took the id at its start
    let (code, text) = r.out(&["run", "wait", "1"]);
    assert_eq!(code, 3, "{text}");
    let lines: Vec<&str> = text.lines().collect();
    assert!(
        lines[0].starts_with("  #1 fake-run  failed  exit 3  ")
            && lines[0].ends_with("1 ok  1 FAIL"),
        "{text}"
    );
    assert_eq!(&lines[1..], ["  ok    a", "  FAIL  b"]);
    let (code, _) = r.out(&["run", "wait", &id]);
    assert_eq!(code, 3);
    let ok = r.start(&r.fake(1, 0));
    assert_eq!(r.out(&["run", "wait", &ok]).0, 0);
    assert_eq!(
        r.out(&["run", "wait", "nope"]),
        (1, "no run nope\n".to_string())
    );
}

#[test]
fn a_command_that_cannot_start_is_a_failed_run_with_no_exit_code() {
    let r = root("no-start");
    let (code, text) = r.out(&[
        "run",
        "start",
        "echo hi",
        "--cwd",
        r"C:\no\such\folder\here",
    ]);
    assert_eq!(code, 1, "{text}");
    assert!(text.starts_with("run #1 did not start: "), "{text}");
    let id = r.shown_ids().remove(0);
    let rec = r.rec(&id);
    assert_eq!((rec.state, rec.exit), (State::Failed, None));
    assert!(rec.pid.is_none() && rec.ended_at.is_some());
    until(10, || !r.lock_held(&id));
    let (_, list) = r.out(&["run", "list"]);
    assert!(list.contains("did not start"), "{list}");
    // the failed run holds no seq
    let again = r.start("echo hi");
    assert_eq!(r.rec(&again).seq, 1);
}

impl Root {
    fn shown_ids(&self) -> Vec<String> {
        core::read_all(&self.p).into_iter().map(|r| r.id).collect()
    }
}

#[test]
fn start_that_does_not_see_running_in_time_exits_2_and_leaves_the_run_going() {
    let r = root("still-starting");
    let mut c = r.cmd(&["run", "start", &r.fake(3, 0)]);
    // one look, straight after the supervisor was launched
    c.env("CHATQ_RUN_START_WAIT_MS", "0");
    let (code, text) = Root::finish(c);
    assert_eq!(code, 2, "{text}");
    assert_eq!(text, "run #1 is still starting: chatruns\n");
    let id = r.shown_ids().remove(0);
    r.wait_state(&id, State::Running);
    r.wait_state(&id, State::Done);
}

#[test]
fn refusals_are_one_line_and_exit_1_and_usage_exits_64() {
    let r = root("refusals");
    let data = r.dir.join("data");
    for (args, line) in [
        (vec!["run", "start", "a\nb"], "a command is one line"),
        (
            vec!["run", "start", "echo", "--cwd", data.to_str().unwrap()],
            "cwd is inside chatq's data folder",
        ),
        (vec!["run", "stop", "9"], "no run 9"),
        (vec!["run", "go", "9"], "no run 9"),
        (vec!["run", "refuse", "9"], "no run 9"),
    ] {
        assert_eq!(r.out(&args), (1, format!("{line}\n")), "{args:?}");
    }
    let (code, text) = r.out(&["run", "bogus"]);
    assert_eq!(code, 64);
    assert!(text.starts_with("usage: chatqd run "), "{text}");
    // none of it made a run
    assert_eq!(r.out(&["run", "list"]), (0, "  no runs\n".to_string()));
    // no variable and no word is a usage error too; two variables as well
    assert_eq!(r.out(&["run"]).0, 64);
    let mut c = r.cmd(&["run"]);
    c.env("CHATQ_RUN_STOP", "1").env("CHATQ_RUN_WAIT", "1");
    assert_eq!(Root::finish(c).0, 64);
}

#[test]
fn a_loader_of_another_version_refuses_a_run_command_but_not_a_live_run() {
    let r = root("version");
    let id = r.start(&r.fake(3, 0));
    r.loader("0.0.1");
    let want = format!("runs need chatqd 0.0.1: this one is {VER}; run native\\stage.ps1\n");
    assert_eq!(r.out(&["run", "list"]), (1, want.clone()));
    assert_eq!(r.out(&["run", "start", "echo hi"]), (1, want));
    // the supervisor started before the update, and finishes the run
    r.wait_state(&id, State::Done);
}

#[test]
fn ask_go_refuse_and_a_swapped_ask() {
    let r = root("asks");
    let cwd = r.dir.to_str().unwrap().to_string();
    let a = r.ask(&r.fake(1, 0), &cwd);
    let b = r.ask("echo b", &cwd);
    let c = r.ask("echo c", &cwd);
    let d = r.ask("echo d", &cwd);
    assert_eq!(r.shown(&a.id), ("asked".into(), false));
    // an ask is not stopped, only refused
    let (code, text) = r.out(&["run", "stop", "1"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("was only asked for"), "{text}");
    // go
    let (code, text) = r.out(&["run", "go", "1"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(id_of(&text), a.id);
    r.wait_state(&a.id, State::Done);
    // refuse
    assert_eq!(
        r.out(&["run", "refuse", &b.id]),
        (0, format!("  #{} echo  refused\n", b.seq))
    );
    assert_eq!(r.state(&b.id), State::Refused);
    // a swapped record: the hash no longer fits
    let mut swapped = r.rec(&c.id);
    swapped.command = "echo something else".into();
    core::write(&r.p, &swapped).unwrap();
    let (code, text) = r.out(&["run", "go", &c.id]);
    assert_eq!(code, 1, "{text}");
    assert_eq!(text, "the ask was changed since it was made; refused\n");
    assert_eq!(r.state(&c.id), State::Refused);
    assert!(r.rec(&c.id).pid.is_none());
    // an ask nobody answered in 10 minutes reads as refused
    let mut old = r.rec(&d.id);
    old.started_at = stamp_utc(chrono::Utc::now() - chrono::Duration::minutes(11));
    core::write(&r.p, &old).unwrap();
    assert_eq!(r.shown(&d.id), ("refused".into(), false));
    let (code, text) = r.out(&["run", "go", &d.id]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("is not waiting for an answer"), "{text}");
}

#[test]
fn only_the_newest_twenty_ended_runs_are_kept_and_never_one_that_is_locked() {
    let r = root("prune");
    let now = chrono::Utc::now();
    let ended = |n: i64| {
        let at = now - chrono::Duration::hours(n);
        let rec = Record {
            schema: core::SCHEMA,
            id: core::new_id(at, Zone::Local, n as u16),
            seq: 1,
            name: format!("old{n}"),
            command: "x".into(),
            cwd: r.dir.to_str().unwrap().into(),
            state: State::Done,
            started_at: stamp_utc(at),
            ended_at: Some(stamp_utc(at)),
            exit: Some(0),
            ..Record::default()
        };
        core::write(&r.p, &rec).unwrap();
        fs::write(core::log_path(&r.p, &rec.id), "x").unwrap();
        rec
    };
    let seeded: Vec<Record> = (1..=25).map(ended).collect();
    // the oldest is held by a (stand-in) supervisor
    let oldest = seeded.last().unwrap();
    let _held = try_lock(&core::lock_path(&r.p, &oldest.id)).unwrap();
    let id = r.start("echo hi");
    r.wait_state(&id, State::Done);
    let left = |rec: &Record| core::record_path(&r.p, &rec.id).exists();
    // the newest 20 ended ones stay; of the other 5 only the locked one
    assert!(seeded[..20].iter().all(left));
    assert!(seeded[20..24].iter().all(|rec| !left(rec)));
    assert!(left(oldest), "a locked run is never pruned");
    assert!(core::log_path(&r.p, &seeded[0].id).exists());
    assert!(!core::log_path(&r.p, &seeded[20].id).exists());
    assert!(left(&r.rec(&id)));
}

#[test]
fn a_copy_in_bin_finds_its_root_and_prints_a_line_that_waits() {
    let r = root("bin");
    let exe = r
        .dir
        .join("bin")
        .join("current")
        .join(TARGET)
        .join("chatqd.exe");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::copy(BIN, &exe).unwrap();
    let run = |args: &[&str]| {
        let mut c = Command::new(&exe);
        c.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW);
        Root::finish(c)
    };
    assert_eq!(run(&["run", "list"]), (0, "  no runs\n".to_string()));
    let (code, text) = run(&["run", "start", &r.fake(1, 3)]);
    assert_eq!(code, 0, "{text}");
    let id = id_of(&text);
    // the `task` line, as a background task would run it: no --root, no shell
    let task = text
        .lines()
        .nth(3)
        .unwrap()
        .strip_prefix("  task  ")
        .unwrap();
    let (path, rest) = task[1..].split_once('"').unwrap();
    assert_eq!(rest, format!(" run wait {id}"));
    assert!(
        path.eq_ignore_ascii_case(&exe.to_str().unwrap().replace('\\', "/")),
        "{path}"
    );
    let (code, text) = Root::finish({
        let mut c = Command::new(path);
        c.args(["run", "wait", &id])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW);
        c
    });
    assert_eq!(code, 3, "{text}");
    // no root to find from a build folder: usage
    assert_eq!(
        Root::finish({
            let mut c = Command::new(BIN);
            c.args(["run", "list"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .creation_flags(CREATE_NO_WINDOW);
            c
        })
        .0,
        64
    );
    until(10, || !r.lock_held(&id));
}
