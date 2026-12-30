//! The built chatqd against throwaway roots under native/target/test-data
//! (never a real data folder, never %TEMP%). Every launch it makes is
//! recorded through the `spawn` seam, so nothing is started by it. The lane's
//! probe runs the case's own fake CLIs ([write_fakes]), never a real one.

use chatq_core::fsx::{lock_held, try_lock};
use chatq_core::launch::Identity;
use chatq_core::paths::{NEWLINE, Paths};
use chatq_core::time::stamp_utc;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime};

/// CHATQD_TEST_BIN, when set at build time, runs these tests against another
/// build of the watcher: the one Windows exe under the name chatqd.exe.
const BIN: &str = match option_env!("CHATQD_TEST_BIN") {
    Some(b) => b,
    None => env!("CARGO_BIN_EXE_chatqd"),
};
const VER: &str = env!("CARGO_PKG_VERSION");
const PS: &str = r"C:\fake\WindowsPowerShell\v1.0\powershell.exe";
const TARGET: &str = chatq_core::launch::TARGET;
const ID: &str = "20261015-101500-ab12";

/// What a fake CLI prints unless a case says otherwise: one good `result`.
const GOOD: &str = concat!(
    r#"{"type":"result","subtype":"success","is_error":false,"result":"ok","#,
    r#""num_turns":1,"session_id":"s1","permission_denials":[]}"#,
    "\n"
);

/// The stand-in CLI, `CHATQ_CLAUDE`, `CHATQ_CODEX`, `CHATQ_ANTIGRAVITY` or `CHATQ_COPILOTCLI`: a `.cmd` on Windows, a
/// shell script elsewhere. It notes that it ran in `<name>.ran`, prints
/// `<name>.out` and exits with the code in `<name>.exit`, 0 without one.
/// Asked its `--version` it says 2.1.300 and notes that in `<name>.asked`
/// instead: that is no run and no probe. Nor is a `plugin` command, which
/// it notes in `<name>.plugin` and answers with nothing.
fn write_fakes(dir: &Path) {
    for name in ["claude", "codex", "agy", "copilot"] {
        let out = dir.join(format!("{name}.out"));
        if !out.exists() {
            fs::write(&out, GOOD).unwrap();
        }
        let path = fake_path(dir, name);
        let lines: Vec<String> = if cfg!(windows) {
            vec![
                "@echo off".into(),
                format!(
                    r#"if "%~1"=="--version" (echo asked>>"%~dp0{name}.asked"& echo 2.1.300& exit /b 0)"#
                ),
                format!(r#"if "%~1"=="plugin" (echo %*>>"%~dp0{name}.plugin"& exit /b 0)"#),
                format!(r#"echo ran>>"%~dp0{name}.ran""#),
                format!(r#"if exist "%~dp0{name}.out" type "%~dp0{name}.out""#),
                "set C=0".into(),
                format!(r#"if exist "%~dp0{name}.exit" set /p C=<"%~dp0{name}.exit""#),
                "exit /b %C%".into(),
            ]
        } else {
            vec![
                "#!/bin/sh".into(),
                r#"d=$(dirname "$0")"#.into(),
                format!(
                    r#"[ "$1" = "--version" ] && echo asked >> "$d/{name}.asked" && echo 2.1.300 && exit 0"#
                ),
                format!(r#"[ "$1" = "plugin" ] && echo "$*" >> "$d/{name}.plugin" && exit 0"#),
                format!(r#"echo ran >> "$d/{name}.ran""#),
                format!(r#"[ -f "$d/{name}.out" ] && cat "$d/{name}.out""#),
                "c=0".into(),
                format!(r#"[ -f "$d/{name}.exit" ] && c=$(cat "$d/{name}.exit")"#),
                "exit $c".into(),
            ]
        };
        let eol = if cfg!(windows) { "\r\n" } else { "\n" };
        fs::write(&path, lines.join(eol) + eol).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

fn fake_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!(
        "fake-{name}.{}",
        if cfg!(windows) { "cmd" } else { "sh" }
    ))
}

struct Root {
    dir: PathBuf,
    p: Paths,
}

/// Kills a watcher a failed assertion left waiting.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Running {
    fn exit_within(&mut self, secs: u64) -> i32 {
        let t0 = Instant::now();
        loop {
            if let Some(s) = self.0.try_wait().unwrap() {
                return s.code().unwrap_or(-1);
            }
            assert!(
                t0.elapsed() < Duration::from_secs(secs),
                "chatqd still running after {secs} s"
            );
            sleep(Duration::from_millis(50));
        }
    }
}

fn root(name: &str) -> Root {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("target")
        .join("test-data")
        .join(format!("chatqd-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("data")).unwrap();
    // the capture folder is the harness's: chatqd's own alerts record into it
    // and never make it (send.rs Capture::save)
    fs::create_dir_all(dir.join("capture")).unwrap();
    // the case's own user home: chatqd starts its steps in it
    fs::create_dir_all(dir.join("home")).unwrap();
    write_fakes(&dir);
    let r = Root {
        p: Paths::new(dir.to_str().unwrap()),
        dir,
    };
    r.loader(VER);
    r
}

impl Root {
    fn loader(&self, version: &str) {
        let text = format!("# a fake loader\r\n$script:ChatVersion = '{version}'\r\n");
        fs::write(self.p.loader(), text).unwrap();
    }

    /// The `claude plugin` commands the fake was given.
    fn plugin_calls(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("claude.plugin"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.trim_end().to_string())
            .collect()
    }

    fn capture(&self) -> PathBuf {
        self.dir.join("capture")
    }

    fn cmd(&self) -> Command {
        self.cmd_with(&json!({"spawn": true, "capture": self.capture()}))
    }

    fn cmd_with(&self, s: &Value) -> Command {
        let seams = self.dir.join("seams.json");
        // absent, N has no limit: a case is one
        // run at a time unless it names its N
        let mut s = s.clone();
        match s.get("parallel") {
            None => s["parallel"] = json!(1),
            // null: no seam, so config.json's key (or its default) decides
            Some(Value::Null) => {
                s.as_object_mut().unwrap().remove("parallel");
            }
            Some(_) => {}
        }
        fs::write(&seams, s.to_string()).unwrap();
        let mut c = Command::new(BIN);
        c.args(["watch", "--root", &self.p.root, "--script"])
            .arg(self.p.loader())
            .args(["--ps", PS])
            .env("CHATQ_NATIVE_SEAMS", &seams)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for n in ["CHATQ_ENGINE", "CHATQ_CHATQD", "CODEX_HOME", "COPILOT_HOME"] {
            c.env_remove(n);
        }
        // no case probes a real CLI or reads the real Claude Code's settings
        // and chats. The block scan reads `.claude` and `.codex` under the
        // user's home whatever CLAUDE_CONFIG_DIR says (blockscan::home_dir),
        // so the home is stood in too: this PC's own spent limit held every
        // case's job
        // `.claude` and `.codex` under the user's home whatever
        // CLAUDE_CONFIG_DIR says (blockscan::home_dir), so the home is
        // stood in too: this PC's own spent limit held every case's job
        let home = self.dir.join("home");
        c.env("CLAUDE_CONFIG_DIR", self.dir.join("claude-home"))
            .env("USERPROFILE", &home)
            .env("HOME", &home);
        c.env("CHATQ_CLAUDE", fake_path(&self.dir, "claude"))
            .env("CHATQ_CODEX", fake_path(&self.dir, "codex"))
            .env("CHATQ_ANTIGRAVITY", fake_path(&self.dir, "agy"))
            .env("CHATQ_COPILOTCLI", fake_path(&self.dir, "copilot"));
        c
    }

    /// Starts chatqd, which no case does without all the fake CLIs named.
    fn start(&self, c: &mut Command) -> Running {
        for n in [
            "CHATQ_CLAUDE",
            "CHATQ_CODEX",
            "CHATQ_ANTIGRAVITY",
            "CHATQ_COPILOTCLI",
        ] {
            let named = c.get_envs().any(|(k, v)| k == n && v.is_some());
            assert!(named, "{n} is not a fake: a probe would run a real CLI");
        }
        Running(c.spawn().unwrap())
    }

    /// One whole run that ends by itself.
    fn run(&self, c: &mut Command) -> i32 {
        self.start(c).exit_within(15)
    }

    fn log(&self, name: &str) -> String {
        fs::read_to_string(self.p.log_dir().join(name)).unwrap_or_default()
    }

    /// The text of each watcher.log line, its stamp dropped.
    fn lines(&self) -> Vec<String> {
        self.log("watcher.log")
            .lines()
            .map(|l| l.split_once("  ").unwrap().1.to_string())
            .collect()
    }

    /// A file chatqd is putting anew can be missing for a moment.
    fn json(&self, path: &Path) -> Value {
        let t0 = Instant::now();
        let text = loop {
            match fs::read_to_string(path) {
                Ok(t) => break t,
                Err(e) if t0.elapsed() > Duration::from_secs(2) => panic!("{path:?}: {e}"),
                Err(_) => sleep(Duration::from_millis(20)),
            }
        };
        serde_json::from_str(&text).unwrap()
    }

    fn spawns(&self) -> Vec<Value> {
        (1..)
            .map(|n| self.capture().join(format!("spawn-{n}.json")))
            .take_while(|f| f.exists())
            .map(|f| self.json(&f))
            .collect()
    }

    /// Each toast chatqd took into the capture folder instead of showing it,
    /// in order: `{title, text}`.
    fn toasts(&self) -> Vec<Value> {
        (1..)
            .map(|n| self.capture().join(format!("toast-{n}.json")))
            .take_while(|f| f.exists())
            .map(|f| self.json(&f))
            .collect()
    }

    fn until(&self, secs: u64, what: impl Fn() -> bool) {
        let t0 = Instant::now();
        while !what() {
            assert!(
                t0.elapsed() < Duration::from_secs(secs),
                "not within {secs} s"
            );
            sleep(Duration::from_millis(100));
        }
    }

    fn job_file(&self) -> PathBuf {
        self.p.queue_dir().join(format!("{ID}.json"))
    }

    /// Job ID, queued, with `more` over its fields.
    fn queue_job(&self, more: Value) {
        // a job names its provider: a probe asked of none finds no CLI
        // (the probe, as an unknown provider is no longer Claude)
        let mut job = json!({"id": ID, "seq": 1, "title": "fix it", "state": "queued",
            "provider": "claude", "history": []});
        for (k, v) in more.as_object().unwrap() {
            job[k] = v.clone();
        }
        fs::create_dir_all(self.p.queue_dir()).unwrap();
        fs::write(self.job_file(), job.to_string()).unwrap();
    }

    /// The next copy of job ID, which its `repeatNext` names.
    fn next_copy(&self) -> Value {
        let id = self.json(&self.job_file())["repeatNext"].clone();
        let id = id.as_str().expect("a next copy");
        self.json(&self.p.queue_dir().join(format!("{id}.json")))
    }
}

/// A wait for real: a job queued not before an hour from now.
fn waiting(name: &str) -> (Root, Command) {
    let r = root(name);
    let c = r.cmd();
    let later = stamp_utc(chrono::Utc::now() + chrono::Duration::hours(1));
    r.queue_job(json!({"notBefore": later}));
    (r, c)
}

/// A job a run can start: a new chat with a prompt, `more` over its fields.
fn native_job(r: &Root, more: Value) {
    let mut job = json!({"provider": "claude", "kind": "new", "cwd": r.p.root,
        "promptFile": format!("{ID}.md"), "created": stamp_utc(chrono::Utc::now())});
    for (k, v) in more.as_object().unwrap() {
        job[k] = v.clone();
    }
    r.queue_job(job);
    fs::write(r.p.queue_dir().join(format!("{ID}.md")), "say hi").unwrap();
}

#[test]
fn version_matches_mismatches_and_unreadable() {
    let r = root("version");
    let out = Command::new(BIN)
        .args(["version", "--root", &r.p.root])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim_end(),
        format!("chatqd {VER} {TARGET}")
    );
    r.loader("9.9.9");
    let out = Command::new(BIN)
        .args(["version", "--root", &r.p.root])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim_end(),
        format!("chatqd {VER} {TARGET}: the scripts are 9.9.9")
    );
    fs::remove_file(r.p.loader()).unwrap();
    let out = Command::new(BIN)
        .args(["version", "--root", &r.p.root])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    let out = Command::new(BIN)
        .args(["watch", "--root"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(64));
}

#[test]
fn empty_queue_exits_and_lets_go() {
    let r = root("empty");
    // a stale stop is from an earlier watcher, not for this one
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(r.run(&mut r.cmd()), 0);
    let lines = r.lines();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].starts_with("watcher ") && lines[0].ends_with(&format!(" started ({VER})")));
    assert_eq!(lines[1], "queue empty");
    assert!(lines[2].ends_with(" stopped"));
    assert!(!r.p.stop().exists());
    assert!(!r.p.pid().exists());
    assert!(!lock_held(&r.p.lock()));
    let last = r.json(&r.p.last());
    assert_eq!(last["state"], "empty");
    assert_eq!(last["engine"], "native");
    assert_eq!(last["version"], VER);
    let st = r.json(&r.p.state());
    assert_eq!(st["handoff"], false);
    assert_eq!(st["version"], VER);
    assert_eq!(st["pid"], last["pid"]);
    let board = fs::read_to_string(r.p.board()).unwrap();
    // the board's lines end as the OS's do (board.rs, paths::NEWLINE)
    let n = NEWLINE;
    assert!(board.starts_with(&format!(
        "# chatq{n}{n}chatq \u{b7} 0 queued \u{b7} watcher running \u{b7} updated "
    )));
    assert!(board.ends_with(&format!("{n}{n}_nothing queued_{n}")));
    assert!(r.spawns().is_empty());
    assert!(
        r.log("chatqd.log")
            .contains("seam spawn: launches recorded in")
    );
}

#[test]
fn a_launch_by_id_acks_leaves_and_is_no_strike() {
    let r = root("launch-id");
    fs::create_dir_all(r.p.native_dir()).unwrap();
    // no pid: only the id can ack it
    let at = chrono::Utc::now();
    chatq_core::launch::write_pending_id(&r.p, "the-id", None, VER, at).unwrap();
    assert_eq!(r.run(r.cmd().args(["--launch-id", "the-id"])), 0);
    assert!(!r.p.pending().exists(), "the ack");
    assert!(!r.p.fuse().exists(), "no strike");
}

#[test]
fn a_busy_lock_acks_and_leaves_last_alone() {
    let r = root("busy");
    let _held = try_lock(&r.p.lock()).unwrap();
    let last = r#"{"pid":1,"version":"x","engine":"native","state":"holding","at":"y"}"#;
    fs::create_dir_all(r.p.native_dir()).unwrap();
    fs::write(r.p.last(), last).unwrap();
    let mut w = r.start(&mut r.cmd());
    // the launcher's pending record, written before the 5 tries are over
    let pending = json!({"pid": w.0.id(), "version": VER, "at": stamp_utc(chrono::Utc::now())});
    fs::write(r.p.pending(), pending.to_string()).unwrap();
    assert_eq!(w.exit_within(10), 0);
    assert!(!r.p.pending().exists(), "the ack");
    assert_eq!(fs::read_to_string(r.p.last()).unwrap(), last);
    assert!(r.log("watcher.log").is_empty());
    assert!(
        r.log("chatqd.log")
            .contains("another watcher holds the lock")
    );
}

/// Starts `c`, waits until the loop holds for the job [waiting] queued, and
/// stops it.
fn to_the_wait(r: &Root, c: &mut Command) {
    let mut w = r.start(c);
    r.until(60, || {
        r.p.state().exists() && r.json(&r.p.state())["next"].is_string()
    });
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(w.exit_within(10), 0);
}

/// The hooks the start wrote for the plugin.
fn plugin_hooks(r: &Root) -> Value {
    let dir = Path::new(&r.p.data).join("claude-plugin").join("chatq-ask");
    r.json(&dir.join("hooks").join("hooks.json"))["hooks"].clone()
}

/// No data/ask/hook.json for this version: with a chatqd for its hooks, the
/// start puts the question hook in place, with no step.
#[test]
fn a_start_with_no_hook_mark_installs_the_plugin() {
    if !cfg!(windows) {
        return;
    }
    let (r, mut c) = waiting("hook-mark");
    c.env("CHATQ_CHATQD", BIN);
    to_the_wait(&r, &mut c);
    let calls = r.plugin_calls();
    assert_eq!(calls.len(), 5, "{calls:?}");
    assert_eq!(
        calls[4],
        "plugin install chatq-ask@chatq-local --scope user"
    );
    assert!(
        r.lines()
            .iter()
            .any(|l| l.starts_with("question hook installed - reload")),
        "{:?}",
        r.lines()
    );
    let command = &plugin_hooks(&r)["PermissionRequest"][0]["hooks"][0]["command"];
    let command = command.as_str().unwrap();
    assert!(command.contains(" ask-hook --root "), "{command}");
    assert!(!command.contains(".ps1"), "{command}");
    // marked: the next start runs no claude
    to_the_wait(&r, &mut c);
    assert_eq!(r.plugin_calls().len(), 5);
}

/// The token saver turned on makes the plugin due as well, on Windows.
#[test]
fn the_token_saver_makes_the_plugin_due() {
    let (r, mut c) = waiting("hook-saver");
    fs::create_dir_all(r.p.setup_dir()).unwrap();
    fs::write(
        r.p.setup_dir().join("choices.json"),
        r#"{"format":1,"tokenSaver":"warn"}"#,
    )
    .unwrap();
    to_the_wait(&r, &mut c);
    if !cfg!(windows) {
        assert!(r.plugin_calls().is_empty());
        return;
    }
    let hook = &plugin_hooks(&r)["PreToolUse"][0];
    assert_eq!(hook["matcher"], "Bash|Monitor");
    let command = hook["hooks"][0]["command"].as_str().unwrap();
    assert!(command.contains("chatq-overlay.exe\" hook wait --root "));
}

/// A chat whose one prompt is a [native_job]'s: the fields of a job that names
/// it.
fn chat_of(r: &Root) -> Value {
    let chat = r.dir.join("chat.jsonl");
    let at = stamp_utc(chrono::Utc::now());
    let said = json!({"type": "user", "timestamp": at, "sessionId": "chat", "cwd": r.p.root,
        "message": {"role": "user", "content": "say hi"}});
    fs::write(&chat, format!("{said}\n")).unwrap();
    json!({"path": chat.to_string_lossy(), "sessionId": "chat"})
}

/// A job a dead watcher left running, with the run-state, the permission
/// folder and the question it left.
fn left_running(r: &Root, more: Value) {
    let mut job = chat_of(r);
    job["state"] = json!("running");
    job["runnerPid"] = json!(1);
    job["startedAt"] = json!(ago(5));
    job["runId"] = json!("r1");
    for (k, v) in more.as_object().unwrap() {
        job[k] = v.clone();
    }
    native_job(r, job);
    let state = json!({"id": "x", "jobId": ID, "phase": "running", "hostPids": [7],
        "handoverId": "h1", "at": ago(5)});
    fs::create_dir_all(r.p.run_states_dir()).unwrap();
    fs::write(
        r.p.run_states_dir().join(format!("{ID}.json")),
        state.to_string(),
    )
    .unwrap();
    fs::create_dir_all(r.p.permit_dir().join(ID)).unwrap();
    let ask = json!({"rid": "q1", "state": "open", "at": ago(5),
        "until": stamp_utc(chrono::Utc::now() + chrono::Duration::hours(1)), "lock": true});
    fs::create_dir_all(r.p.ask_dir()).unwrap();
    fs::write(r.p.ask_dir().join("q1.req.json"), ask.to_string()).unwrap();
}

/// What the start made of [left_running], whoever wrote the job.
fn put_right(r: &Root) {
    assert_eq!(r.toasts().len(), 1, "{:?}", r.toasts());
    let text = r.toasts()[0].to_string();
    assert!(text.contains("interrupted mid-run"), "{text}");
    let state = r.json(&r.p.run_states_dir().join(format!("{ID}.json")));
    assert_eq!(state["phase"], "ended");
    assert_eq!(state["handoverId"], "h1");
    assert!(!r.p.permit_dir().join(ID).exists());
    assert_eq!(r.json(&r.p.ask_dir().join("q1.req.json"))["state"], "gone");
    assert!(!ran(r, "claude"), "never sent again on its own");
}

#[test]
fn a_job_left_running_is_failed_at_the_start() {
    let r = root("left-running");
    let mut c = r.cmd();
    left_running(&r, json!({}));
    assert_eq!(r.run(&mut c), 0);
    let job = r.json(&r.job_file());
    assert_eq!(job["state"], "failed");
    assert_eq!(job["history"][0]["why"], "interrupted");
    assert_eq!(
        job["result"]["reason"],
        "interrupted - the watcher stopped mid-run; chatqrun 1 sends it again"
    );
    assert_eq!(job["retryAs"], "continue", "its prompt had gone in");
    assert!(job["runnerPid"].is_null());
    assert!(job["endedAt"].is_string());
    assert!(job.get("endLen").is_none());
    assert!(r.log("jobs.log").contains("#1 failed - interrupted"));
    put_right(&r);
}

/// A repeating job's next copy is queued, unless a stop had been asked for.
#[test]
fn a_repeating_job_left_running_goes_on() {
    let r = root("left-repeating");
    let mut c = r.cmd();
    left_running(&r, json!({"every": "2h"}));
    to_the_wait(&r, &mut c);
    let job = r.json(&r.job_file());
    assert_eq!(job["state"], "failed");
    assert_eq!(job["retryAs"], "continue");
    let copy = r.next_copy();
    assert_eq!(copy["state"], "queued", "{copy}");
    assert_eq!(copy["every"], "2h");
    assert_eq!(copy["sessionId"], "chat");
    assert!(r.log("jobs.log").contains("#1 repeats: queued #2 for "));
    put_right(&r);

    let r = root("left-repeating-stopped");
    let mut c = r.cmd();
    left_running(&r, json!({"every": "2h"}));
    let cancel = r.p.queue_dir().join(format!("{ID}.cancel"));
    fs::write(&cancel, "").unwrap();
    assert_eq!(r.run(&mut c), 0);
    assert!(!cancel.exists());
    let job = r.json(&r.job_file());
    assert_eq!(job["state"], "failed");
    assert!(job.get("repeatNext").is_none(), "{job}");
    put_right(&r);
}

/// A chatqd that dies once a repeating job's end is written and before its
/// next copy is made (the `dieAt` seam's `repeat`): the next start makes the
/// copy, once, whichever way the job ended.
#[test]
fn a_copy_a_dead_chatqd_owed_is_made_at_the_start() {
    let die = |r: &Root| json!({"spawn": true, "capture": r.capture(), "dieAt": "repeat"});
    for left in [true, false] {
        let r = root(if left { "owed-left" } else { "owed-gate" });
        let mut c = r.cmd_with(&die(&r));
        let missing = r.dir.join("no-such-claude");
        if left {
            // failed as the start found it running
            left_running(&r, json!({"every": "2h"}));
        } else {
            // failed by its gate, as no CLI starts
            c.env("CHATQ_CLAUDE", &missing);
            let mut job = chat_of(&r);
            job["every"] = json!("2h");
            native_job(&r, job);
        }
        let died = r.start(&mut c).exit_within(60);
        assert_eq!(died, chatq_core::journal::DIE_EXIT, "{left}");
        let job = r.json(&r.job_file());
        assert_eq!(job["state"], "failed");
        assert!(job.get("repeatNext").is_none(), "{job}");
        let note = r.p.native_file(&format!("repeat-{ID}.json"));
        assert!(note.exists(), "owed: {left}");

        let mut c = r.cmd();
        to_the_wait(&r, &mut c);
        assert_eq!(r.next_copy()["state"], "queued");
        assert!(!note.exists());
        to_the_wait(&r, &mut c);
        let log = r.log("jobs.log");
        assert_eq!(log.matches("repeats: queued ").count(), 1, "{log}");
    }
}

/// A note left beside a copy made after all: the copy was removed since to
/// end the series, and the start makes no other.
#[test]
fn a_stale_note_does_not_start_a_series_again() {
    let r = root("owed-stale");
    let mut c = r.cmd();
    let mut job = chat_of(&r);
    for (k, v) in [("every", "2h"), ("state", "done"), ("repeatNext", "gone")] {
        job[k] = json!(v);
    }
    job["endedAt"] = json!(ago(5));
    native_job(&r, job);
    let note = r.p.native_file(&format!("repeat-{ID}.json"));
    fs::create_dir_all(note.parent().unwrap()).unwrap();
    let was = json!({"id": ID, "why": "finished", "next": ""});
    fs::write(&note, was.to_string()).unwrap();
    assert_eq!(r.run(&mut c), 0);
    assert_eq!(r.json(&r.job_file())["repeatNext"], "gone");
    assert!(!note.exists());
}

/// A job whose end cannot be written (its file has no `history`) is not taken
/// again at once: it is held a minute, or until a `-Now` or its file changes.
#[test]
fn a_job_that_cannot_be_failed_is_held_for_a_minute() {
    let r = root("unwritten");
    let (mut c, _) = no_cli(&r);
    r.queue_job(json!({}));
    let mut job = r.json(&r.job_file());
    let history = job.as_object_mut().unwrap().remove("history").unwrap();
    fs::write(r.job_file(), job.to_string()).unwrap();
    let mut w = r.start(&mut c);
    r.until(60, || {
        r.p.state().exists() && r.json(&r.p.state())["next"].is_string()
    });
    std::thread::sleep(Duration::from_secs(3));
    let tries = || {
        let lines = r.lines();
        lines.iter().filter(|l| l.starts_with("#1 error: ")).count()
    };
    assert_eq!(tries(), 1, "{:?}", r.lines());
    let d = r.log("chatqd.log");
    let said = "its job file could not be written";
    assert_eq!(d.matches(said).count(), 1, "{d}");
    assert_eq!(r.json(&r.job_file())["state"], "queued");
    // chatqrun -Now waits for nothing, and says nothing again
    fs::write(r.p.wake(), "now").unwrap();
    r.until(30, || tries() == 2);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(tries(), 2, "{:?}", r.lines());
    assert_eq!(r.log("chatqd.log").matches(said).count(), 1);
    // put right by hand, and the watcher poked
    job["history"] = history;
    fs::write(r.job_file(), job.to_string()).unwrap();
    fs::write(r.p.wake(), "").unwrap();
    assert_eq!(w.exit_within(30), 0);
    assert_eq!(r.json(&r.job_file())["state"], "failed");
    assert_eq!(tries(), 3);
}

// started as PowerShell's nohup starts it: in its parent's session
#[cfg(unix)]
#[test]
fn a_watcher_takes_a_session_of_its_own() {
    let (r, mut c) = waiting("wait-session");
    let mut w = r.start(&mut c);
    r.until(60, || {
        r.p.state().exists() && r.json(&r.p.state())["next"].is_string()
    });
    let pid = w.0.id() as libc::pid_t;
    // SAFETY: getsid only reads.
    assert_eq!(unsafe { libc::getsid(pid) }, pid);
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(w.exit_within(10), 0);
}

#[test]
fn stop_while_waiting() {
    let (r, mut c) = waiting("wait-stop");
    let mut w = r.start(&mut c);
    r.until(60, || {
        r.p.state().exists() && r.json(&r.p.state())["next"].is_string()
    });
    assert!(lock_held(&r.p.lock()));
    assert!(r.p.pid().exists());
    assert_eq!(r.json(&r.p.last())["state"], "holding");
    // a launcher that wrote its pending record after the first ack
    let pending = json!({"pid": w.0.id(), "version": VER, "at": stamp_utc(chrono::Utc::now())});
    fs::write(r.p.pending(), pending.to_string()).unwrap();
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(w.exit_within(10), 0);
    assert!(!r.p.pending().exists(), "acked again at exit");
    let lines = r.lines();
    let why = "#1 waits: for the time it was set for";
    assert_eq!(lines[1..3], [why, "stop requested"], "{lines:?}");
    assert!(!r.p.stop().exists());
    assert_eq!(r.json(&r.p.last())["state"], "stopped");
    assert!(r.json(&r.p.state())["next"].is_null());
    assert!(r.spawns().is_empty());
    // the lane was scanned by chatqd itself, which starts no step, and then
    // the wait
    let d = r.log("chatqd.log");
    assert!(!d.contains("block scan"), "no failed scan: {d}");
    assert!(!d.contains("helper step"), "a good answer: {d}");
}

/// The usage reserve: a 5 h window at 95% with a 20% reserve,
/// resetting in 2 hours, in the files the watcher reads.
fn reserve_root(name: &str, more: Value) -> (Root, Command) {
    let r = root(name);
    let c = r.cmd();
    let now = chrono::Utc::now();
    let figure = json!({"header": {"usage": [{
        "provider": "Claude", "source": "live", "stale": false,
        "at": now.timestamp_millis(),
        "windows": [{"label": "5h", "percent": 95, "limited": false,
            "resetsAt": (now + chrono::Duration::hours(2)).timestamp_millis()}],
    }]}});
    fs::write(r.p.overlay(), figure.to_string()).unwrap();
    fs::write(
        r.p.config(),
        json!({"usage": {"reserve": {"5h": 20}}}).to_string(),
    )
    .unwrap();
    native_job(&r, more);
    (r, c)
}

#[test]
fn a_usage_reserve_holds_a_queued_job() {
    let (r, mut c) = reserve_root("reserve-holds", json!({}));
    let mut w = r.start(&mut c);
    r.until(60, || {
        r.p.state().exists() && r.json(&r.p.state())["next"].is_string()
    });
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(w.exit_within(10), 0);
    // scanned, never picked
    assert_eq!(r.json(&r.job_file())["state"], "queued");
    assert!(
        r.log("watcher.log").contains("stop requested"),
        "{:?}",
        r.lines()
    );
}

#[test]
fn a_usage_reserve_does_not_hold_a_job_sent_now() {
    let (r, mut c) = reserve_root("reserve-send-now", json!({"sendNow": true}));
    assert_eq!(r.start(&mut c).exit_within(240), 0);
    assert_eq!(r.json(&r.job_file())["state"], "done");
}

#[test]
fn wake_now_fresh_and_stale() {
    let (r, mut c) = waiting("wait-wake");
    let mut w = r.start(&mut c);
    r.until(60, || {
        r.p.state().exists() && r.json(&r.p.state())["next"].is_string()
    });
    fs::write(r.p.wake(), "NOW\r\n").unwrap();
    // state.json is saved just before the wait reads wake's mtime, so a
    // write in between is seen only by the next pass, a wait (30 s) later
    r.until(35, || r.lines().iter().any(|l| l == "woken: -Now"));
    r.until(2, || {
        fs::read_to_string(r.p.wake()).unwrap() == format!("seen{NEWLINE}")
    });
    // a -Now left lying around: the mtime changes, the word is ignored
    fs::write(r.p.wake(), "now\r\n").unwrap();
    let f = fs::File::options().write(true).open(r.p.wake()).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(600))
        .unwrap();
    drop(f);
    sleep(Duration::from_secs(5));
    assert_eq!(r.lines().iter().filter(|l| *l == "woken: -Now").count(), 1);
    assert_eq!(fs::read_to_string(r.p.wake()).unwrap(), "now\r\n");
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(w.exit_within(10), 0);
    // no step ran: the scan is chatqd's own
}

#[test]
fn a_queued_job_is_run_the_now_taken() {
    let r = root("now-run");
    let mut c = r.cmd();
    let later = stamp_utc(chrono::Utc::now() + chrono::Duration::hours(1));
    native_job(&r, json!({"deferUntil": later}));
    fs::write(r.p.wake(), "now\r\n").unwrap();
    assert_eq!(r.start(&mut c).exit_within(240), 0);
    let lines = r.lines();
    assert_eq!(lines[1..3], ["woken: -Now", "claude allowed"], "{lines:?}");
    assert_eq!(
        fs::read_to_string(r.p.wake()).unwrap(),
        format!("seen{NEWLINE}")
    );
    let job = r.json(&r.job_file());
    assert!(job["deferUntil"].is_null(), "the -Now's write");
    assert_eq!(job["state"], "done", "{job} {}", r.log("chatqd.log"));
    assert_eq!(r.json(&r.p.state())["handoff"], false);
    assert_eq!(r.json(&r.p.last())["state"], "empty");
    assert!(r.spawns().is_empty(), "no handoff");
}

/// A queued job is run by chatqd itself: it finds the CLI, asks its version
/// once and runs it, and not one step starts, from the pre-run to the end.
/// It ends `done` by the post-run's own write.
#[test]
fn a_job_runs_natively() {
    let r = root("native-run");
    let mut c = r.cmd();
    native_job(&r, json!({}));
    assert_eq!(r.start(&mut c).exit_within(240), 0);
    assert!(r.dir.join("claude.ran").exists(), "the fake CLI ran");
    let asked = fs::read_to_string(r.dir.join("claude.asked")).unwrap_or_default();
    assert_eq!(asked.lines().count(), 1, "one version read a run: {asked}");
    let job = r.json(&r.job_file());
    assert_eq!(job["state"], "done", "{job} {}", r.log("chatqd.log"));
    assert_eq!(r.json(&r.p.last())["state"], "empty");
    let d = r.log("chatqd.log");
    assert!(d.contains("run #1: started"), "{d}");
    assert!(!d.contains("step 1 "), "no step: {d}");
    assert!(!cli_note(&r).exists(), "its CLI ended: no note of it");
}

/// What names a run's CLI to the next chatqd.
fn cli_note(r: &Root) -> PathBuf {
    r.p.native_file(&format!("run-{ID}.cli.json"))
}

/// chatqd killed while the CLI runs: the CLI and what it started end with it,
/// and the next chatqd has only the job to fail as interrupted.
#[test]
fn a_killed_chatqds_cli_ends_with_it() {
    use chatq_core::live::procs::alive;
    let (r, mut c) = native_case("orphan-cli", json!({}));
    fs::write(r.p.queue_dir().join(format!("{ID}.md")), "HANG").unwrap();
    slow_or_hung(&r);
    let mut watcher = r.start(&mut c);
    // the run itself, past the lane's probe
    r.until(120, || r.log("chatqd.log").contains("run #1: started"));
    watcher.0.kill().unwrap();
    watcher.0.wait().unwrap();
    let left = u32::try_from(r.json(&cli_note(&r))["pid"].as_u64().unwrap()).unwrap();
    r.until(20, || !alive(left));
    // SAFETY: signal 0 to the group the CLI led delivers nothing.
    #[cfg(unix)]
    r.until(20, || unsafe { libc::kill(-(left as i32), 0) } != 0);
    assert_eq!(job_of(&r, ID)["state"], "running");

    assert_eq!(r.run(&mut c), 0);
    assert!(!cli_note(&r).exists());
    assert!(!r.log("watcher.log").contains("its CLI"), "{:?}", r.lines());
    let job = job_of(&r, ID);
    assert_eq!(job["state"], "failed", "{job}");
    assert_eq!(
        job["history"].as_array().unwrap().last().unwrap()["why"],
        "interrupted"
    );
}

/// A process of this test's own that stays, in a group of its own.
fn sleeper() -> Running {
    let mut c = if cfg!(windows) {
        let mut c = Command::new("ping");
        c.args(["-n", "120", "127.0.0.1"]);
        c
    } else {
        let mut c = Command::new("sleep");
        c.arg("120");
        c
    };
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let c = c.stdin(Stdio::null()).stdout(Stdio::null());
    Running(c.spawn().unwrap())
}

/// A CLI that nothing ended with its chatqd is ended by the next one, before
/// the job is failed.
#[test]
fn a_cli_a_dead_chatqd_left_is_ended_by_the_next() {
    let r = root("orphan-left");
    let mut c = r.cmd();
    left_running(&r, json!({}));
    let mut left = sleeper();
    let pid = left.0.id();
    let start = chatq_core::live::procs::start_of(pid).unwrap();
    fs::create_dir_all(r.p.native_dir()).unwrap();
    fs::write(
        cli_note(&r),
        json!({"pid": pid, "start": start}).to_string(),
    )
    .unwrap();
    assert_eq!(r.run(&mut c), 0);
    left.exit_within(5);
    assert!(!cli_note(&r).exists());
    let said = format!("#1: its CLI (pid {pid}) still ran from a watcher that died - ended");
    assert!(r.lines().contains(&said), "{:?}", r.lines());
    assert_eq!(job_of(&r, ID)["state"], "failed");
}

/// What a CLI left at work when its run ended by itself stays, past chatqd's
/// own end too.
#[cfg(unix)]
#[test]
fn what_a_cli_left_at_work_outlives_its_run() {
    let r = root("left-at-work");
    let mut c = r.cmd();
    native_job(&r, json!({}));
    let fake = fake_path(&r.dir, "claude");
    let text = fs::read_to_string(&fake).unwrap();
    let left = "sleep 120 </dev/null >/dev/null 2>&1 &\necho $! > \"$d/left.pid\"\nexit $c";
    assert!(text.contains("exit $c"));
    fs::write(&fake, text.replace("exit $c", left)).unwrap();
    assert_eq!(r.start(&mut c).exit_within(240), 0);
    assert_eq!(job_of(&r, ID)["state"], "done", "{}", r.log("chatqd.log"));
    let pid = fs::read_to_string(r.dir.join("left.pid")).unwrap();
    let pid: i32 = pid.trim().parse().unwrap();
    sleep(Duration::from_secs(1));
    // SAFETY: the sleep this test's own fake started; 0 when it was there.
    let killed = unsafe { libc::kill(pid, libc::SIGKILL) };
    assert_eq!(killed, 0, "it ended with its run");
}

/// `chatqd tie` ends the process its stdin's end leaves it, and none whose
/// pid is another's by now.
#[cfg(target_os = "macos")]
#[test]
fn a_tie_ends_the_process_of_that_start_alone() {
    let tie = |pid: &str, start: &str| {
        let mut c = Command::new(BIN);
        c.args(["tie", "--pid", pid, "--start", start]);
        Running(c.stdin(Stdio::piped()).spawn().unwrap())
    };
    for pid in ["0", "1", "-1", "x"] {
        assert_eq!(tie(pid, "1").exit_within(10), 64, "{pid}");
    }
    let mut left = sleeper();
    let pid = left.0.id();
    let start = chatq_core::live::procs::start_of(pid).unwrap();

    let mut other = tie(&pid.to_string(), &(start + 1).to_string());
    drop(other.0.stdin.take());
    assert_eq!(other.exit_within(10), 0);
    assert!(left.0.try_wait().unwrap().is_none(), "another's was ended");

    let mut held = tie(&pid.to_string(), &start.to_string());
    sleep(Duration::from_millis(500));
    assert!(held.0.try_wait().unwrap().is_none(), "it did not stay");
    assert!(left.0.try_wait().unwrap().is_none(), "ended while held");
    drop(held.0.stdin.take());
    assert_eq!(held.exit_within(10), 0);
    left.exit_within(10);
}

/// A note whose pid is another process's by now ends nothing: this test's own
/// pid with another start.
#[test]
fn a_note_of_a_pid_given_to_another_process_ends_nothing() {
    let r = root("orphan-reused");
    let mut c = r.cmd();
    left_running(&r, json!({}));
    let me = std::process::id();
    let start = chatq_core::live::procs::start_of(me).unwrap() - 1;
    fs::create_dir_all(r.p.native_dir()).unwrap();
    fs::write(cli_note(&r), json!({"pid": me, "start": start}).to_string()).unwrap();
    assert_eq!(r.run(&mut c), 0);
    assert!(!cli_note(&r).exists());
    assert!(!r.log("watcher.log").contains("its CLI"), "{:?}", r.lines());
    assert_eq!(job_of(&r, ID)["state"], "failed");
}

/// A native run's case: the fake CLI found by its override, a job
/// queued with a prompt, and `more` over the seams.
fn native_case(name: &str, more: Value) -> (Root, Command) {
    let r = root(name);
    let mut seams = json!({"spawn": true, "capture": r.capture()});
    for (k, v) in more.as_object().unwrap() {
        seams[k] = v.clone();
    }
    let c = r.cmd_with(&seams);
    native_job(&r, json!({}));
    (r, c)
}

/// The `spawnFail` seam: the run's spawn returns an
/// error without trying, so the CLI never runs and the job is failed by the
/// catch path with the seam's text.
#[test]
fn the_spawnfail_seam_fails_the_run_without_starting_the_cli() {
    let (r, mut c) = native_case("seam-spawnfail", json!({"spawnFail": true}));
    assert_eq!(r.start(&mut c).exit_within(240), 0);
    let why = "seam spawnFail: the process was not started";
    let job = r.json(&r.job_file());
    assert_eq!(job["state"], "failed", "{job} {}", r.log("chatqd.log"));
    assert_eq!(job["result"]["reason"], format!("chatq error: {why}"));
    // the lane's probe ran the fake CLI once; the run did not
    let ran = fs::read_to_string(r.dir.join("claude.ran")).unwrap_or_default();
    assert_eq!(ran.lines().count(), 1, "the CLI was started: {ran}");
    assert!(
        r.lines().contains(&format!("#1 error: {why}")),
        "{:?}",
        r.lines()
    );
    let d = r.log("chatqd.log");
    assert!(
        d.contains("seam spawnFail: no run's process is started"),
        "{d}"
    );
    assert!(d.contains("run #1: did not start"), "{d}");
}

/// The `stDump` seam: the run's stream state and where its `.jsonl` stood,
/// in `data/native/st-<id>.json`, for the twin harness.
#[test]
fn the_stdump_seam_writes_the_stream_state_of_the_run() {
    let (r, mut c) = native_case("seam-stdump", json!({"stDump": true}));
    assert_eq!(r.start(&mut c).exit_within(240), 0);
    assert_eq!(
        r.json(&r.job_file())["state"],
        "done",
        "{}",
        r.log("chatqd.log")
    );
    let dump = r.json(&r.p.native_file(&format!("st-{ID}.json")));
    assert_eq!(dump["v"], 1);
    assert_eq!(dump["provider"], "claude");
    assert_eq!(dump["jsonlFrom"], 0);
    let to = dump["jsonlTo"].as_u64().unwrap();
    let log = PathBuf::from(dump["log"].as_str().unwrap());
    assert_eq!(fs::metadata(&log).unwrap().len(), to, "{dump}");
    assert!(
        dump["st"]["Result"]
            .as_str()
            .unwrap()
            .contains("\"result\""),
        "{dump}"
    );
}

/// The `runTimeout` seam: a CLI that would run for a minute is stopped at the
/// deadline the seam sets, which the first tick past it takes.
#[test]
fn the_runtimeout_seam_sets_the_deadline_of_a_run() {
    let (r, mut c) = native_case("seam-runtimeout", json!({"runTimeout": 1}));
    // the lane's probe is the fake's first call and answers; the run is its second
    let hang = if cfg!(windows) {
        concat!(
            "@echo off\r\n",
            "if \"%~1\"==\"--version\" (echo 2.1.300& exit /b 0)\r\n",
            "echo ran>>\"%~dp0claude.ran\"\r\n",
            "if exist \"%~dp0claude.hang\" ping -n 60 127.0.0.1 >nul\r\n",
            "if exist \"%~dp0claude.hang\" exit /b 0\r\n",
            "echo hang>\"%~dp0claude.hang\"\r\n",
            "type \"%~dp0claude.out\"\r\n"
        )
    } else {
        concat!(
            "#!/bin/sh\n",
            "d=$(dirname \"$0\")\n",
            "[ \"$1\" = \"--version\" ] && echo 2.1.300 && exit 0\n",
            "echo ran >> \"$d/claude.ran\"\n",
            "[ -f \"$d/claude.hang\" ] && sleep 60 && exit 0\n",
            "echo hang > \"$d/claude.hang\"\n",
            "cat \"$d/claude.out\"\n"
        )
    };
    fs::write(fake_path(&r.dir, "claude"), hang).unwrap();
    let t0 = Instant::now();
    assert_eq!(r.start(&mut c).exit_within(240), 0);
    assert!(
        t0.elapsed() < Duration::from_secs(55),
        "the CLI ran to its end"
    );
    let d = r.log("chatqd.log");
    assert!(
        d.contains("seam runTimeout: a run's deadline is 1 s"),
        "{d}"
    );
    assert!(d.contains("stopped timeout"), "{d}");
}

/// A second queued job on its own chat, and a fake CLI that lasts about nine
/// seconds a call, then chatqd run to its end: the log, and the second id.
fn run_two_slow_jobs(r: &Root, c: &mut Command) -> (String, &'static str) {
    let id2 = "20261015-101600-cd34";
    let job = json!({"id": id2, "seq": 2, "title": "fix it", "state": "queued",
        "provider": "claude", "kind": "new", "cwd": r.p.root, "history": [],
        "promptFile": format!("{id2}.md"), "created": stamp_utc(chrono::Utc::now())});
    let q = r.p.queue_dir();
    fs::write(q.join(format!("{id2}.json")), job.to_string()).unwrap();
    fs::write(q.join(format!("{id2}.md")), "say more").unwrap();
    // every call of the fake CLI but a version read lasts about nine seconds
    let slow = if cfg!(windows) {
        concat!(
            "@echo off\r\n",
            "if \"%~1\"==\"--version\" (echo 2.1.300& exit /b 0)\r\n",
            "echo ran>>\"%~dp0claude.ran\"\r\n",
            "ping -n 10 127.0.0.1 >nul\r\n",
            "type \"%~dp0claude.out\"\r\n"
        )
    } else {
        concat!(
            "#!/bin/sh\n",
            "d=$(dirname \"$0\")\n",
            "[ \"$1\" = \"--version\" ] && echo 2.1.300 && exit 0\n",
            "echo ran >> \"$d/claude.ran\"\n",
            "sleep 9\n",
            "cat \"$d/claude.out\"\n"
        )
    };
    fs::write(fake_path(&r.dir, "claude"), slow).unwrap();
    assert_eq!(r.start(c).exit_within(240), 0);
    let d = r.log("chatqd.log");
    for id in [ID, id2] {
        let job = r.json(&q.join(format!("{id}.json")));
        assert_eq!(job["state"], "done", "{job} {d}");
    }
    assert_eq!(r.json(&r.p.last())["state"], "empty");
    (d, id2)
}

/// The `parallel` seam: at 2 the real loop
/// starts a second job while the first still runs, the fake CLI taking long
/// enough to make sure, and both end `done`.
#[test]
fn two_jobs_run_side_by_side_at_parallel_2() {
    let (r, mut c) = native_case("parallel-2", json!({"parallel": 2}));
    let (d, _) = run_two_slow_jobs(&r, &mut c);
    let at = |s: &str| d.find(s).unwrap_or_else(|| panic!("no {s:?} in {d}"));
    assert!(at("run #2: started") < at("run #1: ended"), "{d}");
    assert!(d.contains("seam parallel: 2 runs at once"), "{d}");
}

/// No seam and no `parallel` in config.json: no limit, the switch is on, and
/// the second job starts beside the first.
#[test]
fn by_default_every_chats_job_runs_at_once() {
    let (r, mut c) = native_case("parallel-default", json!({"parallel": null}));
    let (d, _) = run_two_slow_jobs(&r, &mut c);
    let at = |s: &str| d.find(s).unwrap_or_else(|| panic!("no {s:?} in {d}"));
    assert!(at("run #2: started") < at("run #1: ended"), "{d}");
    assert!(!d.contains("seam parallel"), "{d}");
}

/// config.json's `parallel` 1 is today's serial watcher: the second job starts
/// once the first has ended, and a `parallel` of 2 is read from the file too.
#[test]
fn config_parallel_one_runs_one_at_a_time_and_two_two() {
    for (name, n) in [("parallel-config-1", 1), ("parallel-config-2", 2)] {
        let (r, mut c) = native_case(name, json!({"parallel": null}));
        fs::write(r.p.config(), json!({"parallel": n}).to_string()).unwrap();
        let (d, _) = run_two_slow_jobs(&r, &mut c);
        let at = |s: &str| d.find(s).unwrap_or_else(|| panic!("no {s:?} in {d}"));
        assert_eq!(
            at("run #2: started") < at("run #1: ended"),
            n == 2,
            "parallel {n}: {d}"
        );
    }
}

/// The `dieAt` seam: chatqd exits at the named call of the post-run, the job
/// write, which leaves the job `running` and its journal on disk; started
/// again without the seam it finishes the post-run from the journal.
#[test]
fn the_dieat_seam_exits_at_a_post_run_call_and_the_restart_finishes_it() {
    let (r, mut c) = native_case("seam-dieat", json!({"dieAt": "write_job"}));
    assert_eq!(
        r.start(&mut c).exit_within(240),
        chatq_core::journal::DIE_EXIT
    );
    let journal = chatq_core::journal::file(&r.p, ID);
    assert!(journal.exists(), "{}", r.log("chatqd.log"));
    assert_eq!(r.json(&r.job_file())["state"], "running");
    let seams = json!({"spawn": true, "capture": r.capture()});
    fs::write(r.dir.join("seams.json"), seams.to_string()).unwrap();
    assert_eq!(r.start(&mut c).exit_within(240), 0);
    assert_eq!(
        r.json(&r.job_file())["state"],
        "done",
        "{}",
        r.log("chatqd.log")
    );
    assert!(!journal.exists(), "the journal is deleted");
}

/// [Root::stepping] with a CLI that will not start, which fails the lane's
/// gate and so the job, and what the job's reason then begins with.
fn no_cli(r: &Root) -> (Command, String) {
    let mut c = r.cmd();
    let missing = r.dir.join("no-such-claude");
    c.env("CHATQ_CLAUDE", &missing);
    let why = format!("chatq error: {} did not start: ", missing.display());
    (c, why)
}

/// A gate that fails, for a job with `every`: the job failed, its next copy
/// queued, and its alert sent.
#[test]
fn a_repeating_job_failed_by_its_gate_has_its_next_copy_made() {
    let r = root("gate-fails-every");
    let (mut c, why) = no_cli(&r);
    let mut job = chat_of(&r);
    job["seq"] = json!(3);
    job["every"] = json!("2h");
    native_job(&r, job);
    // the copy waits, so its lane is never asked for
    until_waiting(&r, &mut c);
    let job = r.json(&r.job_file());
    assert_eq!(job["state"], "failed");
    let reason = job["result"]["reason"].as_str().unwrap();
    assert!(reason.starts_with(&why), "{reason}");
    assert_eq!(job["history"][0]["why"], "chatq error");
    assert_eq!(r.next_copy()["state"], "queued", "the next copy");
    let note = r.p.native_file(&format!("repeat-{ID}.json"));
    assert!(!note.exists(), "seen to");
    let toasts = r.toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert_eq!(toasts[0]["text"], format!("failed \u{b7} {reason}"));
    let said = format!("#3 error: {}", &reason["chatq error: ".len()..]);
    assert!(r.lines().contains(&said), "{:?}", r.lines());
    let log = r.log("jobs.log");
    assert!(
        log.contains("  #3 failed - chatq error \u{b7} fix it"),
        "{log}"
    );
    assert!(log.contains("  #3 repeats: queued #4 for "), "{log}");
}

fn until_waiting(r: &Root, c: &mut Command) {
    let mut w = r.start(c);
    r.until(60, || {
        r.p.state().exists() && r.json(&r.p.state())["next"].is_string()
    });
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(w.exit_within(10), 0);
}

/// A state.json a PS watcher left at a handoff, with `more` over it.
fn handoff_state(r: &Root, more: Value) {
    let mut st = json!({"handoff": true});
    for (k, v) in more.as_object().unwrap() {
        st[k] = v.clone();
    }
    fs::write(r.p.state(), st.to_string()).unwrap();
}

fn ago(minutes: i64) -> String {
    stamp_utc(chrono::Utc::now() - chrono::Duration::minutes(minutes))
}

/// Whether the case's fake CLI was run at all.
fn ran(r: &Root, name: &str) -> bool {
    r.dir.join(format!("{name}.ran")).exists()
}

/// The probe says the lane is at its limit. The
/// lane is blocked natively, from the probe's own reset, and nothing runs.
#[test]
fn a_limited_probe_blocks_the_lane_and_runs_no_pick() {
    let r = root("lane-limited");
    let mut c = r.cmd();
    let reset = chrono::Utc::now().timestamp() + 3600;
    let out = format!(
        concat!(
            r#"{{"type":"rate_limit_event","rate_limit_info":{{"status":"rejected","#,
            r#""resetsAt":{},"rateLimitType":"five_hour"}}}}"#,
            "\n",
            r#"{{"type":"result","subtype":"success","is_error":true,"#,
            r#""result":"You've hit your limit","num_turns":1,"session_id":"s1"}}"#,
            "\n"
        ),
        reset
    );
    fs::write(r.dir.join("claude.out"), out).unwrap();
    r.queue_job(json!({}));
    until_waiting(&r, &mut c);
    assert_eq!(r.json(&r.job_file())["state"], "queued");
    let b = &r.json(&r.p.state())["blocked"]["claude"];
    assert_eq!(b["source"], "probe", "{b}");
    assert_eq!(b["type"], "five_hour");
    assert!(b["until"].is_string() && b["at"].is_string());
    let lines = r.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("claude still limited until ")),
        "{lines:?}"
    );
}

/// A CLI that will not start: where PowerShell's probe throws and the loop's
/// catch fails the job, chatqd fails it with its own text (where PowerShell's
/// is .NET's message) and sends the alert itself.
#[test]
fn a_cli_that_does_not_start_fails_the_job() {
    let r = root("lane-no-cli");
    let (mut c, want) = no_cli(&r);
    r.queue_job(json!({}));
    assert_eq!(r.start(&mut c).exit_within(60), 0);
    let job = r.json(&r.job_file());
    assert_eq!(job["state"], "failed");
    let reason = job["result"]["reason"].as_str().unwrap();
    assert!(reason.starts_with(&want), "{reason}");
    assert!(!reason.contains("helper step"), "{reason}");
    assert_eq!(job["result"]["kind"], "failed");
    assert_eq!(job["history"][0]["state"], "failed");
    assert_eq!(job["history"][0]["why"], "chatq error");
    assert!(job["runnerPid"].is_null() && job["endedAt"].is_string());
    assert!(
        r.log("jobs.log")
            .contains("  #1 failed - chatq error \u{b7} fix it")
    );
    let toasts = r.toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    // the title is the job's, the text the event and the reason
    assert!(toasts[0]["title"].as_str().unwrap().ends_with("fix it"));
    assert_eq!(toasts[0]["text"], format!("failed \u{b7} {reason}"));
    let lines = r.lines();
    let said = format!("#1 error: {}", &reason["chatq error: ".len()..]);
    assert!(lines.contains(&said), "{lines:?}");
}

/// A value PowerShell's cast refuses, in the CLI's own result: the probe
/// throws there, and the job fails the same way.
#[test]
fn a_value_that_does_not_convert_fails_the_job() {
    let r = root("lane-no-cast");
    let mut c = r.cmd();
    let out = concat!(
        r#"{"type":"result","subtype":"error","is_error":true,"api_error_status":"x","#,
        r#""result":"boom","num_turns":1,"session_id":"s1"}"#,
        "\n"
    );
    fs::write(r.dir.join("claude.out"), out).unwrap();
    r.queue_job(json!({}));
    assert_eq!(r.start(&mut c).exit_within(60), 0);
    let job = r.json(&r.job_file());
    assert_eq!(job["state"], "failed");
    let reason = job["result"]["reason"].as_str().unwrap();
    assert!(reason.starts_with("chatq error: "), "{reason}");
    assert!(!reason.contains("helper step"), "{reason}");
    assert_eq!(r.toasts().len(), 1);
}

/// A job the probe refuses (a `"` in the model, for a `.cmd`): the CLI is
/// never run, and the job is failed and alerted about.
#[test]
fn a_refused_job_is_failed_and_alerted() {
    if !cfg!(windows) {
        return;
    }
    let r = root("lane-refused");
    let mut c = r.cmd();
    r.queue_job(json!({"runModel": "a\"b"}));
    assert_eq!(r.start(&mut c).exit_within(60), 0);
    assert!(!ran(&r, "claude"), "the CLI was run");
    let job = r.json(&r.job_file());
    assert_eq!(job["state"], "failed");
    assert_eq!(job["history"][0]["why"], "refused");
    assert_eq!(job["result"]["kind"], "failed");
    let reason = job["result"]["reason"].as_str().unwrap();
    assert!(!reason.is_empty());
    let toasts = r.toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert_eq!(toasts[0]["text"], format!("failed \u{b7} {reason}"));
    let lines = r.lines();
    assert!(
        lines.contains(&format!("#1 refused: {reason}")),
        "{lines:?}"
    );
}

/// A probe that finds nothing, three words of nothing: the lane is backed
/// off five minutes, the job stays queued and no step runs for it.
#[test]
fn a_probe_that_fails_backs_the_lane_off() {
    let r = root("lane-probe-failed");
    let mut c = r.cmd();
    fs::write(r.dir.join("claude.out"), "").unwrap();
    fs::write(r.dir.join("claude.exit"), "1").unwrap();
    r.queue_job(json!({}));
    until_waiting(&r, &mut c);
    assert_eq!(r.json(&r.job_file())["state"], "queued");
    let lines = r.lines();
    assert!(
        lines.contains(&"claude probe failed (1): no result (exit 1)".to_string()),
        "{lines:?}"
    );
    let b = &r.json(&r.p.state())["blocked"]["claude"];
    assert_eq!(b["type"], "probe failed");
    assert_eq!(b["source"], "no result (exit 1)");
}

/// The usage-reset alert is the run's first send: the lane's old block is the
/// `was` chatqd hands to chatq-send's usage_reset, which sends it with a
/// second prompt queued in the lane.
#[test]
fn the_reset_alert_is_the_runs_first_send() {
    let r = root("lane-was");
    let mut c = r.cmd();
    // The block must outlive the start, which restores only a block still
    // ahead, yet be over by the pass after the first: pass 1 holds the job,
    // then the loop waits at most 30 s (wait_slice), so pass 2 is 30 s or more
    // after the start whatever the load. 20 s ahead holds for a start up to 20
    // s late; 3 s lost the block to a start 3 s late, and `was` came out null.
    let until = stamp_utc(chrono::Utc::now() + chrono::Duration::seconds(20));
    let at = ago(90);
    // a lane named: PowerShell reads no state with a "" key
    handoff_state(
        &r,
        json!({"blocked": {"claude": {"until": until, "type": "five_hour",
            "source": "probe", "at": at}}}),
    );
    native_job(&r, json!({}));
    // a second prompt waiting in the lane, which the alert counts (two or
    // more queued) and which keeps the watcher waiting once the first is done
    let later = stamp_utc(chrono::Utc::now() + chrono::Duration::hours(1));
    let other = json!({"id": format!("{ID}-b"), "seq": 2, "title": "other", "state": "queued",
        "history": [], "provider": "claude", "kind": "new", "cwd": r.p.root,
        "promptFile": format!("{ID}-b.md"), "created": stamp_utc(chrono::Utc::now()),
        "notBefore": later});
    fs::write(
        r.p.queue_dir().join(format!("{ID}-b.json")),
        other.to_string(),
    )
    .unwrap();
    let mut w = r.start(&mut c);
    // the job file is written over while the run ends: a read that lands
    // in between finds no file, or not yet all of it, so it only waits on
    r.until(240, || {
        fs::read_to_string(r.job_file())
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .is_some_and(|j| j["state"] == "done")
    });
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(w.exit_within(30), 0);
    // the block's `soon` heads-up is a timer of its own, not the pass's
    let toasts = r.toasts();
    let reset = toasts
        .iter()
        .filter(|t| t["text"].as_str().unwrap().contains("limit reset"))
        .count();
    assert_eq!(reset, 1, "{toasts:?}");
    assert!(ran(&r, "claude"));
}

/// The 6 h reminder is the run's first alert: a lane in an outage since 7 h
/// ago, due a recheck. The status page, a file here, says the lane is up, and
/// the probe confirms it.
#[test]
fn the_reminder_is_the_runs_first_alert() {
    let r = root("lane-reminder");
    let page = r.dir.join("status.json");
    fs::write(
        &page,
        json!({"components": [{"name": "Claude Code", "status": "operational"}]}).to_string(),
    )
    .unwrap();
    let seams = json!({"spawn": true, "capture": r.capture(),
        "statusUrl": page.to_string_lossy()});
    let mut c = r.cmd_with(&seams);
    handoff_state(
        &r,
        json!({"outage": {"claude": {"since": ago(7 * 60), "next": ago(1),
            "lastProbe": ago(16), "status": null, "attempts": 3,
            "alerted": true, "reminded": false, "autoJob": null}}}),
    );
    native_job(&r, json!({}));
    assert_eq!(r.start(&mut c).exit_within(240), 0);
    // the reminder first, then the run's own `done`
    let toasts = r.toasts();
    assert_eq!(toasts.len(), 2, "{toasts:?}");
    let text = toasts[0]["text"].as_str().unwrap();
    assert!(
        text.starts_with("Claude still overloaded after 6 h"),
        "{text}"
    );
    assert!(
        text.ends_with("fix it waits, checked every minute"),
        "{text}"
    );
    let lines = r.lines();
    assert!(
        lines.iter().any(|l| l.starts_with("claude back after 4")),
        "{lines:?}"
    );
    assert!(lines.contains(&"claude allowed".to_string()), "{lines:?}");
    assert_eq!(r.json(&r.p.state())["outage"], json!({}));
}

/// An auto-continue job after a 529, its chat still where the 529 left it:
/// its lane is taken as overloaded from the 529 on, which the status page, a
/// file here, says it still is. So the job waits, with no probe and no step.
#[test]
fn an_auto_job_after_a_529_waits_for_claude_to_be_back() {
    let r = root("lane-auto-529");
    let page = r.dir.join("status.json");
    fs::write(
        &page,
        json!({"components": [{"name": "Claude Code", "status": "major_outage"}]}).to_string(),
    )
    .unwrap();
    let seams = json!({"spawn": true, "capture": r.capture(),
        "statusUrl": page.to_string_lossy()});
    let mut c = r.cmd_with(&seams);
    let cut_at = ago(5);
    let chat = r.dir.join("sess-1.jsonl");
    let said = json!({"type": "assistant", "uuid": "cut-1", "timestamp": cut_at,
        "isApiErrorMessage": true, "apiErrorStatus": 529, "message": {"role": "assistant",
        "content": [{"type": "text", "text": "API Error: 529 overloaded"}]}});
    fs::write(&chat, format!("{said}\n")).unwrap();
    let auto = Path::new(&r.p.data).join("auto");
    fs::create_dir_all(&auto).unwrap();
    fs::write(
        auto.join("sess-1_cut-1.json"),
        json!({"why": "overloaded", "cutAt": cut_at}).to_string(),
    )
    .unwrap();
    r.queue_job(
        json!({"auto": true, "provider": "claude", "sessionId": "sess-1",
        "cutUuid": "cut-1", "path": chat.to_string_lossy()}),
    );
    until_waiting(&r, &mut c);
    assert_eq!(r.json(&r.job_file())["state"], "queued");
    assert!(!ran(&r, "claude"), "probed before the 15 minutes were up");
    let o = &r.json(&r.p.state())["outage"]["claude"];
    assert_eq!(o["autoJob"], ID, "{o}");
    assert_eq!(o["status"], "major_outage", "{o}");
    let lines = r.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("#1 auto-continue after a 529 at ")
                && l.ends_with(": waits for Claude to be back")),
        "{lines:?}"
    );
}

/// A firewall that refuses chatqd the status page: an outage recheck reads it
/// as no answer, so the probe, due 15 minutes after the last, decides. No
/// step reads the page in its place.
#[test]
fn a_refused_status_page_is_no_answer() {
    let r = root("lane-firewall");
    let seams = json!({"spawn": true, "capture": r.capture(), "connectForbidden": true,
        "statusUrl": "http://127.0.0.1:9/components.json"});
    let mut c = r.cmd_with(&seams);
    handoff_state(
        &r,
        json!({"outage": {"claude": {"since": ago(30), "next": ago(1),
            "lastProbe": ago(16), "status": null, "attempts": 2,
            "alerted": true, "reminded": false, "autoJob": null}}}),
    );
    native_job(&r, json!({}));
    assert_eq!(r.start(&mut c).exit_within(240), 0);
    let d = r.log("chatqd.log");
    assert!(ran(&r, "claude"));
    assert!(d.contains("status page: no answer ("), "{d}");
    assert_eq!(r.json(&r.job_file())["state"], "done", "{d}");
}

/// A fake ntfy on loopback, answering every poll with `body`; the request
/// lines it saw.
fn fake_ntfy(body: String) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for mut c in l.incoming().flatten() {
            let (mut head, mut b) = (Vec::new(), [0u8; 1]);
            while !head.ends_with(b"\r\n\r\n") && c.read(&mut b).is_ok_and(|n| n == 1) {
                head.push(b[0]);
            }
            let head = String::from_utf8_lossy(&head).into_owned();
            log.lock()
                .unwrap()
                .push(head.lines().next().unwrap_or("").to_string());
            let r = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = c.write_all(r.as_bytes());
        }
    });
    (base, seen)
}

/// chatqd's own lines, in order, with its steps a stub. The same window
/// against the PS watcher, line for line, is the harness's twin run
/// (tests/sections/native.ps1, "the twin run, listening").
#[test]
fn an_open_reply_window_is_listened_to_natively() {
    const TOPIC: &str = "chatqtest-sekrit-topic";
    let r = root("listening");
    let message = json!({"id": "aaa1", "event": "message", "topic": TOPIC, "message": "hello"});
    let (base, seen) = fake_ntfy(message.to_string());
    let s = json!({"spawn": true, "capture": r.capture(), "ntfyBase": base});
    let mut c = r.cmd_with(&s);
    // no server named: the ntfyBase seam stands in for ntfy.sh
    let cfg = json!({"reply": {"on": true,
        "topic": {"value": TOPIC, "protected": false},
        "key": {"value": "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8", "protected": false}}});
    fs::write(r.p.config(), cfg.to_string()).unwrap();
    let soon = stamp_utc(chrono::Utc::now() + chrono::Duration::minutes(30));
    fs::write(r.p.replies(), json!({"openUntil": soon}).to_string()).unwrap();
    // a Codex limit in a home of the case's own: the board's lanes are
    // scanned while chatqd only listens
    let home = r.dir.join("home");
    let rollouts = home.join(".codex").join("sessions");
    fs::create_dir_all(&rollouts).unwrap();
    let resets = (chrono::Utc::now() + chrono::Duration::hours(3)).timestamp();
    let limits =
        json!({"primary": {"used_percent": 100, "window_minutes": 300, "resets_at": resets}});
    let record = json!({"timestamp": stamp_utc(chrono::Utc::now()), "type": "event_msg",
        "payload": {"type": "token_count", "rate_limits": limits}});
    fs::write(rollouts.join("r.jsonl"), format!("{record}\n")).unwrap();
    let mut w = r.start(&mut c);
    r.until(60, || {
        r.lines()
            .iter()
            .any(|l| l.starts_with("listening for phone replies until "))
    });
    let board = fs::read_to_string(r.p.board()).unwrap();
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(w.exit_within(30), 0);
    let status = board.lines().nth(2).unwrap_or_default();
    assert!(status.contains("Codex limited until "), "{board}");
    assert!(!status.contains("Claude"), "{board}");
    let lines = r.lines();
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert!(
        lines[1].starts_with("phone: reply aaa1 refused - format: "),
        "{lines:?}"
    );
    assert!(lines[2].starts_with("listening for phone replies until "));
    assert_eq!(lines[3], "stop requested");
    assert!(lines[4].ends_with(" stopped"));
    assert_eq!(r.json(&r.p.replies())["lastId"], "aaa1");
    let polls = seen.lock().unwrap().clone();
    assert_eq!(polls.len(), 1, "one poll, then the wait");
    assert!(polls[0].starts_with(&format!("GET /{TOPIC}/json?poll=1&since=")));
    assert_eq!(r.json(&r.p.state())["handoff"], false);
    assert_eq!(r.json(&r.p.last())["state"], "stopped");
    assert!(!r.p.handoff().exists());
    assert!(r.spawns().is_empty(), "no handoff");
    let d = r.log("chatqd.log");
    assert!(
        d.contains("seam ntfyBase: the default reply server is "),
        "{d}"
    );
    for e in fs::read_dir(r.p.log_dir()).unwrap().flatten() {
        let text = fs::read_to_string(e.path()).unwrap();
        assert!(!text.contains(TOPIC), "the topic in {:?}", e.file_name());
    }
}

/// A run's permission requests, from claude's side of its folder: the case
/// writes what the bridge would, chatqd asks the phone, closes the request the
/// phone answered, and declines one that is not a tool call's, with no step.
#[test]
fn a_permission_is_asked_and_settled_natively() {
    const TOPIC: &str = "chatqtest-sekrit-topic";
    let r = root("permit");
    let (base, _) = fake_ntfy(String::new());
    let s = json!({"spawn": true, "capture": r.capture(), "ntfyBase": base});
    let mut c = r.cmd_with(&s);
    // no `ask`: its plugin's sync would be the fake's first call, not the probe
    let cfg = json!({
        "permit": {"on": true},
        "ask": {"on": false},
        "join": {"apiKey": {"value": "k1", "protected": false}, "device": "d1"},
        "reply": {"on": true,
            "topic": {"value": TOPIC, "protected": false},
            "key": {"value": "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8", "protected": false}}});
    fs::write(r.p.config(), cfg.to_string()).unwrap();
    native_job(&r, json!({}));
    // the lane's probe is the fake's first call and answers; the run is its
    // second, which shows one tool call and then waits for the case. The
    // calls that keep chatqd's plugin in are neither
    let call = json!({"type": "assistant", "message": {"role": "assistant", "content": [
        {"type": "tool_use", "id": "toolu_1", "name": "Bash", "input": {"command": "npm test"}}]}});
    fs::write(r.dir.join("claude.call"), format!("{call}\n")).unwrap();
    let fake = if cfg!(windows) {
        concat!(
            "@echo off\r\n",
            "if \"%~1\"==\"--version\" (echo 2.1.300& exit /b 0)\r\n",
            "if \"%~1\"==\"plugin\" exit /b 0\r\n",
            "if not exist \"%~dp0claude.probed\" goto probe\r\n",
            "type \"%~dp0claude.call\"\r\n",
            ":wait\r\n",
            "if exist \"%~dp0claude.go\" goto end\r\n",
            "ping -n 2 127.0.0.1 >nul\r\n",
            "goto wait\r\n",
            ":probe\r\n",
            "echo probed>\"%~dp0claude.probed\"\r\n",
            ":end\r\n",
            "type \"%~dp0claude.out\"\r\n"
        )
    } else {
        concat!(
            "#!/bin/sh\n",
            "d=$(dirname \"$0\")\n",
            "[ \"$1\" = \"--version\" ] && echo 2.1.300 && exit 0\n",
            "[ \"$1\" = \"plugin\" ] && exit 0\n",
            "if [ -f \"$d/claude.probed\" ]; then\n",
            "  cat \"$d/claude.call\"\n",
            "  while [ ! -f \"$d/claude.go\" ]; do sleep 1; done\n",
            "fi\n",
            "echo probed > \"$d/claude.probed\"\n",
            "cat \"$d/claude.out\"\n"
        )
    };
    fs::write(fake_path(&r.dir, "claude"), fake).unwrap();
    // the run's permission bridge is this chatqd's
    c.env("CHATQ_CHATQD", BIN);
    let mut w = r.start(&mut c);

    let dir = r.p.permit_dir().join(ID);
    r.until(120, || dir.join("mcp.json").exists());
    let run = r.json(&r.job_file())["runId"].clone();
    let write = |rid: &str, tool_use: &str, answer: Option<&str>| {
        let input = r#"{"command":"npm test"}"#;
        let soon = stamp_utc(chrono::Utc::now() + chrono::Duration::minutes(5));
        let mut v = json!({"v": 1, "rid": rid, "run": run, "tool": "Bash",
            "toolUseId": tool_use, "inputRaw": input, "until": soon,
            "digest": chatq_core::permitbridge::digest(rid, "Bash", input)});
        if let Some(a) = answer {
            v["answer"] = json!(a);
        }
        let tmp = dir.join(format!("{rid}.tmp"));
        fs::write(&tmp, v.to_string()).unwrap();
        fs::rename(&tmp, dir.join(format!("{rid}.req.json"))).unwrap();
    };
    let log = || r.log("chatqd.log") + &r.log("watcher.log");
    // its file may be read while chatqd replaces it
    let waiting = || {
        let text = fs::read_to_string(r.job_file()).unwrap_or_default();
        let job: Value = serde_json::from_str(&text).unwrap_or_default();
        job["permitWaiting"]["tool"].as_str().map(String::from)
    };

    write("aaaa1111", "toolu_1", None);
    r.until(60, || waiting().is_some());
    assert_eq!(waiting().unwrap(), "Bash");
    let sent = r.json(&dir.join("aaaa1111.sent.json"));
    let aid = sent["aid"]
        .as_str()
        .unwrap_or_else(|| panic!("{sent} {}", log()));
    let entry = |aid: &str| r.json(&r.p.replies())["alerts"][aid].clone();
    assert_eq!(entry(aid)["permit"]["state"], "open");
    assert_eq!(entry(aid)["permit"]["run"], run);
    let push = r.json(&r.capture().join("join-1.json"));
    let url = push["url"].as_str().unwrap();
    assert!(url.contains("chatq-p-aaaa1111"), "its own tag: {url}");
    // priority 2, and the link says it is a permission
    assert!(url.contains("&priority=2&"), "{url}");
    assert!(url.contains("%26e%3Dpermission%26"), "{url}");
    for cmd in ["npm test", "npm%20test", "npm+test"] {
        assert!(!url.contains(cmd), "the command goes sealed only: {url}");
    }

    // the bridge took an answer the watcher did not carry, the desk device's:
    // the registry learns of it, and the phone is told under the alert's id
    let told = || {
        fs::read_dir(r.capture())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("down-"))
            .filter(|e| {
                fs::read_to_string(e.path())
                    .unwrap_or_default()
                    .contains(&format!("\"{aid}\""))
            })
            .count()
    };
    assert_eq!(told(), 0);
    write("aaaa1111", "toolu_1", Some("allowed"));
    r.until(60, || waiting().is_none());
    assert_eq!(entry(aid)["permit"]["state"], "allowed");
    r.until(60, || told() == 1);

    // a call the stream never showed
    write("bbbb2222", "toolu_9", None);
    r.until(60, || dir.join("bbbb2222.sent.json").exists());
    let sent = r.json(&dir.join("bbbb2222.sent.json"));
    assert_eq!(sent["declined"], "not a tool call of this run's", "{sent}");
    assert!(!r.capture().join("join-2.json").exists(), "never pushed");

    fs::write(r.dir.join("claude.go"), "").unwrap();
    r.until(60, || {
        let text = fs::read_to_string(r.job_file()).unwrap_or_default();
        text.contains("\"done\"")
    });
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(w.exit_within(60), 0);
    let replies = r.log("replies.log");
    for what in [
        "asked, alert ",
        "allowed",
        "declined not a tool call of this run's",
    ] {
        assert!(replies.contains(what), "{what}: {replies}");
    }
}

/// A firewall that blocks programs by default refuses chatqd its connect
/// (WSAEACCES, the `connectForbidden` seam here): chatqd stays, says so
/// once, and starts no other watcher.
#[test]
fn a_connect_the_system_refuses_is_said_and_starts_nothing() {
    const TOPIC: &str = "chatqtest-sekrit-topic";
    let r = root("forbidden");
    let cfg = json!({"reply": {"on": true,
        "topic": {"value": TOPIC, "protected": false},
        "key": {"value": "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8", "protected": false}}});
    fs::write(r.p.config(), cfg.to_string()).unwrap();
    let soon = stamp_utc(chrono::Utc::now() + chrono::Duration::minutes(30));
    fs::write(r.p.replies(), json!({"openUntil": soon}).to_string()).unwrap();
    let s = json!({"spawn": true, "capture": r.capture(), "connectForbidden": true});
    let mut w = r.start(&mut r.cmd_with(&s));
    r.until(60, || {
        fs::read_to_string(r.p.log_dir().join("watcher.log"))
            .is_ok_and(|t| t.contains("a firewall blocks chatqd"))
    });
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(w.exit_within(30), 0);
    assert!(r.spawns().is_empty(), "no other watcher");
    for e in fs::read_dir(r.p.log_dir()).unwrap().flatten() {
        let text = fs::read_to_string(e.path()).unwrap();
        assert!(!text.contains(TOPIC), "the topic in {:?}", e.file_name());
    }
}

/// The dying page of a panic (native/SPEC.md, the full-disk incident): the
/// hook pages through the channel opened at the start, over the capture
/// seam's folder and not the network, and writes none of the alert path's
/// files - not alerts.log, replies.json or held.jsonl - whatever the gates
/// say.
#[test]
fn a_panic_pages_through_the_preloaded_channel_and_writes_no_alert_file() {
    let r = root("panic-page");
    let cfg = json!({
        "ntfy": {"topic": {"value": "dying-topic", "protected": false}},
        "quietMinutes": 0, "liveAlerts": false, "phoneEvents": [], "away": true,
    });
    fs::write(r.p.config(), cfg.to_string()).unwrap();
    let s = json!({"spawn": true, "capture": r.capture(), "panic": true});
    assert_eq!(r.run(&mut r.cmd_with(&s)), 0);

    let page = r.json(&r.capture().join("ntfy-1.json"));
    let body: Value = serde_json::from_str(page["body"].as_str().unwrap()).unwrap();
    assert_eq!(body["topic"], "dying-topic");
    assert_eq!(body["priority"], 5);
    assert!(
        body["message"]
            .as_str()
            .unwrap()
            .starts_with("chatqd panicked: the panic seam"),
        "{body}"
    );
    // no chatqd here to start after it: the second page says so, and there
    // is no third
    let next = r.json(&r.capture().join("ntfy-2.json"));
    assert!(
        next["body"]
            .as_str()
            .unwrap()
            .contains("could not be started again"),
        "{next}"
    );
    assert!(!r.capture().join("ntfy-3.json").exists(), "two pages");
    let d = r.log("chatqd.log");
    assert!(d.contains("pager: ready (ntfy)"), "{d}");
    assert!(d.contains("pager: chatqd-panic sent (ntfy)"), "{d}");
    assert!(!r.p.replies().exists() && !r.p.held().exists());
    assert!(!r.p.log_dir().join("alerts.log").exists());
}

#[test]
fn a_panic_with_no_channel_says_so_in_the_log_and_pages_nothing() {
    let r = root("panic-nopage");
    let s = json!({"spawn": true, "capture": r.capture(), "panic": true});
    assert_eq!(r.run(&mut r.cmd_with(&s)), 0);
    let d = r.log("chatqd.log");
    assert!(d.contains("pager: no ntfy topic or Join key set"), "{d}");
    assert!(!r.capture().join("ntfy-1.json").exists());
    assert!(!r.capture().join("join-1.json").exists());
}

#[test]
fn a_panic_strikes_runs_the_finally_and_starts_chatqd_again() {
    let r = root("panic");
    let s = json!({"spawn": true, "capture": r.capture(), "panic": true});
    assert_eq!(r.run(r.cmd_with(&s).env("CHATQ_CHATQD", BIN)), 0);
    let d = r.log("chatqd.log");
    assert!(d.contains("chatqd panicked: the panic seam"), "{d}");
    let last = r.json(&r.p.last());
    assert_eq!(last["state"], "handed-over");
    let fuse = r.json(&r.p.fuse());
    assert_eq!(fuse["version"], VER);
    assert_eq!(fuse["strikes"][0]["why"], "panic");
    assert_eq!(fuse["strikes"][0]["pid"], last["pid"]);
    assert!(!lock_held(&r.p.lock()));
    assert!(!r.p.pid().exists());
    assert_eq!(r.json(&r.p.state())["handoff"], true);
    assert!(!r.p.handoff().exists());
    assert!(r.lines().last().unwrap().ends_with(" stopped"));
    let s = r.spawns();
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0]["engine"], "native");
}

/// With no chatqd to start after a panic, nothing else is: down.json says
/// why, and the next chatqd to hold the lock takes it away.
#[test]
fn with_nothing_to_start_the_why_is_kept_until_a_chatqd_runs() {
    let r = root("down");
    let s = json!({"spawn": true, "capture": r.capture(), "panic": true});
    assert_eq!(r.run(&mut r.cmd_with(&s)), 0);
    assert!(r.spawns().is_empty(), "no other engine");
    let down = r.json(&r.p.down());
    assert_eq!(down["version"], VER);
    let why = down["why"].as_str().unwrap();
    assert!(why.starts_with("no runnable chatqd at "), "{why}");
    let line = r.log("watcher.log");
    assert!(line.contains("no watcher started: no runnable"), "{line}");
    assert_eq!(r.run(&mut r.cmd()), 0);
    assert!(!r.p.down().exists(), "a watcher runs again");
}

#[test]
fn restart_respawns_native_after_preflight() {
    let r = root("restart-native");
    fs::write(r.p.restart(), "").unwrap();
    assert_eq!(r.run(r.cmd().env("CHATQ_CHATQD", BIN)), 0);
    assert!(
        r.lines()
            .iter()
            .any(|l| l == "a newer copy was installed - handing over")
    );
    assert!(!r.p.restart().exists());
    assert_eq!(r.json(&r.p.last())["state"], "handed-over");
    assert_eq!(r.json(&r.p.state())["handoff"], true);
    assert!(
        !r.p.handoff().exists(),
        "a restart carries state.json alone (SPEC 4.4)"
    );
    let s = r.spawns();
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0]["engine"], "native");
    // chatqd names the binary as Identity::of resolves it, whatever separators
    // a --target-dir gave CARGO_BIN_EXE
    let bin = Identity::of(Path::new(BIN)).unwrap().path;
    assert_eq!(s[0]["exe"], bin);
    let script = r.p.loader().to_string_lossy().into_owned();
    // the line native_args makes, then the launch id the respawn wrote into
    // pending.json before the start (docs/m7-spec.md §6.1)
    let args = s[0]["args"].as_array().unwrap();
    assert_eq!(args.len(), 9, "{args:?}");
    assert_eq!(
        json!(args[..7]),
        json!(["watch", "--root", r.p.root, "--script", script, "--ps", PS])
    );
    assert_eq!(args[7], "--launch-id");
    assert!(
        args[8].as_str().is_some_and(|id| !id.is_empty()),
        "{args:?}"
    );
    assert!(s[0]["command"].is_null());
    let v = r.json(&r.p.verified());
    assert_eq!(v["passed"][0]["path"], bin);
}

/// [Root::cmd], run from a copy of this build at the stable path
/// R/bin/current/<target>/ (SPEC 4.2), as a staged watcher runs.
#[cfg(any(windows, target_os = "macos"))]
fn from_stable(r: &Root) -> (Command, String) {
    let at = chatq_core::launch::stable_path(&r.p);
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::copy(BIN, &at).unwrap();
    let c = r.cmd();
    let mut s = Command::new(&at);
    s.args(c.get_args())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for (k, v) in c.get_envs() {
        match v {
            Some(v) => s.env(k, v),
            None => s.env_remove(k),
        };
    }
    (s, Identity::of(&at).unwrap().path)
}

#[test]
#[cfg(any(windows, target_os = "macos"))]
fn respawn_from_the_stable_copy_checks_its_version() {
    // the stable copy says this version: it respawns itself, its pass
    // cached for this version
    let r = root("restart-stable");
    fs::write(r.p.restart(), "").unwrap();
    let (mut c, at) = from_stable(&r);
    assert_eq!(r.run(&mut c), 0);
    let s = r.spawns();
    assert_eq!(s.len(), 1, "{s:?}");
    assert_eq!(s[0]["engine"], "native");
    assert_eq!(s[0]["exe"], at);
    let v = r.json(&r.p.verified());
    assert_eq!(v["passed"][0]["path"], at);
    assert_eq!(v["passed"][0]["version"], VER);

    // the scripts since bumped, the copy not yet staged again: a plain
    // look, so nothing is started, with no strike, and not this copy again
    let r = root("restart-stable-bump");
    fs::write(r.p.restart(), "").unwrap();
    r.loader("9.9.9");
    let (mut c, _) = from_stable(&r);
    assert_eq!(r.run(&mut c), 0);
    assert!(r.spawns().is_empty(), "{:?}", r.spawns());
    went_on(&r);
    assert!(!r.p.fuse().exists());
    assert!(!r.p.verified().exists());
    let log = r.log("watcher.log");
    assert!(log.contains("no runnable chatqd at"), "{log}");
    assert!(log.contains("is not 9.9.9"), "{log}");
}

/// The watcher asked to hand over with no successor that can start keeps the
/// lock and ends as it would have, saying why in watcher.log.
fn went_on(r: &Root) {
    let log = r.log("watcher.log");
    assert!(log.contains("cannot be started yet"), "{log}");
    assert!(!log.contains("handing over"), "{log}");
    assert_eq!(r.json(&r.p.last())["state"], "empty");
    assert!(!r.p.down().exists());
}

#[test]
fn respawn_starts_nothing_else_when_native_may_not_run() {
    // no binary at R/bin/<version>/<target>/
    let r = root("restart-nobin");
    fs::write(r.p.restart(), "").unwrap();
    assert_eq!(r.run(&mut r.cmd()), 0);
    assert!(r.spawns().is_empty(), "{:?}", r.spawns());
    assert!(r.log("watcher.log").contains("no runnable chatqd at"));
    went_on(&r);

    let r = root("restart-engine");
    fs::write(r.p.restart(), "").unwrap();
    assert_eq!(
        r.run(r.cmd().env("CHATQ_CHATQD", BIN).env("CHATQ_ENGINE", "ps")),
        0
    );
    assert_eq!(r.spawns()[0]["engine"], "native");

    // a launch before this one that was never acked: a strike, and with the
    // fuse not blown the next is started all the same
    let r = root("restart-noack");
    fs::write(r.p.restart(), "").unwrap();
    fs::create_dir_all(r.p.native_dir()).unwrap();
    let old = stamp_utc(chrono::Utc::now() - chrono::Duration::minutes(1));
    fs::write(
        r.p.pending(),
        json!({"pid": 4_000_000_000u32, "version": VER, "at": old}).to_string(),
    )
    .unwrap();
    assert_eq!(r.run(r.cmd().env("CHATQ_CHATQD", BIN)), 0);
    assert_eq!(r.spawns()[0]["engine"], "native");
    assert_eq!(r.json(&r.p.fuse())["strikes"][0]["why"], "no ack");
    assert!(!r.p.pending().exists());

    // a blown fuse
    let r = root("restart-fuse");
    fs::write(r.p.restart(), "").unwrap();
    fs::create_dir_all(r.p.native_dir()).unwrap();
    let now = stamp_utc(chrono::Utc::now());
    let strike = json!({"at": now, "why": "crash", "pid": 1});
    let fuse = json!({"version": VER, "strikes": [strike, strike, strike], "alerted": false});
    fs::write(r.p.fuse(), fuse.to_string()).unwrap();
    assert_eq!(r.run(r.cmd().env("CHATQ_CHATQD", BIN)), 0);
    assert!(r.spawns().is_empty(), "{:?}", r.spawns());
    assert!(r.log("watcher.log").contains("failed 3 times"));
    went_on(&r);

    // the scripts were updated to a version this binary is not
    let r = root("restart-newver");
    fs::write(r.p.restart(), "").unwrap();
    r.loader("99.0.0");
    assert_eq!(r.run(r.cmd().env("CHATQ_CHATQD", BIN)), 0);
    assert!(r.spawns().is_empty(), "{:?}", r.spawns());
    assert!(r.log("watcher.log").contains("preflight failed"));
    assert!(!r.p.fuse().exists(), "a look is no strike");
    went_on(&r);
}

#[test]
fn restart_starts_a_real_native_successor() {
    // no spawn seam: the successor is this same binary, in this same
    // throwaway root, and it leaves at once on the empty queue
    let r = root("restart-live");
    fs::write(r.p.restart(), "").unwrap();
    assert_eq!(r.run(r.cmd_with(&json!({})).env("CHATQ_CHATQD", BIN)), 0);
    r.until(15, || {
        r.lines().iter().filter(|l| l.ends_with(" stopped")).count() == 2
    });
    let lines = r.lines();
    assert_eq!(
        lines.iter().filter(|l| l.contains(" started (")).count(),
        2,
        "{lines:?}"
    );
    assert_eq!(
        lines
            .last()
            .map(String::as_str)
            .map(|l| l.ends_with(" stopped")),
        Some(true)
    );
    assert!(
        lines
            .iter()
            .any(|l| l == "carrying on from the watcher before it")
    );
    assert!(lines.iter().any(|l| l == "queue empty"));
    assert_eq!(r.json(&r.p.last())["state"], "empty");
    assert!(!r.p.pending().exists(), "the successor acked");
    assert!(!r.p.fuse().exists(), "no strike");
    assert!(r.log("chatqd.log").contains("starting chatqd "));
}

const ID2: &str = "20261015-101600-cd34";
const ID3: &str = "20261015-101700-ef56";
const ID4: &str = "20261015-101800-0a78";

/// One more new-chat job beside [native_job]'s: `seq` of its own, its
/// prompt, and the folder it is in.
fn more_job(r: &Root, id: &str, seq: u32, provider: &str, cwd: &str, prompt: &str) {
    let job = json!({"id": id, "seq": seq, "title": format!("fix {seq}"), "state": "queued",
        "provider": provider, "kind": "new", "cwd": cwd, "history": [],
        "promptFile": format!("{id}.md"), "created": stamp_utc(chrono::Utc::now())});
    let q = r.p.queue_dir();
    fs::write(q.join(format!("{id}.json")), job.to_string()).unwrap();
    fs::write(q.join(format!("{id}.md")), prompt).unwrap();
}

/// A claude whose run lasts about nine seconds, and about two minutes where
/// its prompt says HANG.
fn slow_or_hung(r: &Root) {
    let text = if cfg!(windows) {
        concat!(
            "@echo off\r\n",
            "if \"%~1\"==\"--version\" (echo 2.1.300& exit /b 0)\r\n",
            "echo ran>>\"%~dp0claude.ran\"\r\n",
            "findstr /c:\"HANG\" >nul\r\n",
            "if errorlevel 1 goto quick\r\n",
            "ping -n 120 127.0.0.1 >nul\r\n",
            "exit /b 0\r\n",
            ":quick\r\n",
            "ping -n 10 127.0.0.1 >nul\r\n",
            "type \"%~dp0claude.out\"\r\n"
        )
    } else {
        concat!(
            "#!/bin/sh\n",
            "d=$(dirname \"$0\")\n",
            "[ \"$1\" = \"--version\" ] && echo 2.1.300 && exit 0\n",
            "echo ran >> \"$d/claude.ran\"\n",
            "grep -q HANG && sleep 120 && exit 0\n",
            "sleep 9\n",
            "cat \"$d/claude.out\"\n"
        )
    };
    fs::write(fake_path(&r.dir, "claude"), text).unwrap();
}

fn job_of(r: &Root, id: &str) -> Value {
    r.json(&r.p.queue_dir().join(format!("{id}.json")))
}

/// What one end of a job leaves: its state, its stream's lines and its
/// run-state's phase.
fn left_by(r: &Root, id: &str) -> (Value, String, Value) {
    let stream = r.log(&format!("{id}.jsonl"));
    let phase = r.json(&chatq_core::runstate::job_file(&r.p, id))["phase"].clone();
    (job_of(r, id)["state"].clone(), stream, phase)
}

/// The alert lines with their stamps dropped, sorted.
fn alert_lines(r: &Root) -> Vec<String> {
    let mut lines: Vec<String> = r
        .log("alerts.log")
        .lines()
        .map(|l| l.split_once('\t').map_or(l, |(_, rest)| rest).to_string())
        .collect();
    lines.sort();
    lines
}

/// state.json as it is now, null while it is not there or half there.
fn state_now(r: &Root) -> Value {
    let text = fs::read_to_string(r.p.state()).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or(Value::Null)
}

/// Four jobs, three of them in one folder, end the same whether they go one
/// at a time or all at once: stream, alerts and run-state.
#[test]
fn four_jobs_leave_the_same_at_parallel_1_and_with_no_limit() {
    let ids = [ID, ID2, ID3, ID4];
    let mut both = Vec::new();
    for (name, n) in [("four-serial", json!(1)), ("four-at-once", Value::Null)] {
        let (r, mut c) = native_case(name, json!({"parallel": n}));
        let other = r.dir.join("home");
        for (i, id) in ids.iter().enumerate().skip(1) {
            let cwd = if i == 3 {
                other.to_str().unwrap()
            } else {
                &r.p.root
            };
            more_job(&r, id, i as u32 + 1, "claude", cwd, "say more");
        }
        slow_or_hung(&r);
        assert_eq!(r.start(&mut c).exit_within(240), 0);
        let d = r.log("chatqd.log");
        let at = |s: &str| d.find(s).unwrap_or_else(|| panic!("no {s:?} in {d}"));
        if n.is_null() {
            assert!(at("run #4: started") < at("run #1: ended"), "{d}");
        }
        let left: Vec<_> = ids.iter().map(|id| left_by(&r, id)).collect();
        for (state, stream, phase) in &left {
            assert_eq!(state, "done", "{d}");
            assert!(stream.contains("\"result\""), "{stream}");
            assert_eq!(phase, "ended");
        }
        both.push((left, alert_lines(&r)));
    }
    assert_eq!(both[0], both[1]);
}

/// A Claude job and a Codex job go at once, and both end done.
#[test]
fn a_claude_job_and_a_codex_job_run_at_once() {
    let (r, mut c) = native_case("claude-and-codex", json!({"parallel": null}));
    more_job(&r, ID2, 2, "codex", &r.p.root, "say more");
    slow_or_hung(&r);
    fs::write(
        r.dir.join("codex.out"),
        concat!(
            "{\"type\":\"thread.started\",\"thread_id\":\"t1\"}\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"ok\"}}\n",
            "{\"type\":\"turn.completed\",\"usage\":{}}\n"
        ),
    )
    .unwrap();
    assert_eq!(r.start(&mut c).exit_within(240), 0);
    let d = r.log("chatqd.log");
    for id in [ID, ID2] {
        assert_eq!(job_of(&r, id)["state"], "done", "{} {d}", job_of(&r, id));
    }
    let at = |s: &str| d.find(s).unwrap_or_else(|| panic!("no {s:?} in {d}"));
    assert!(at("run #2: started") < at("run #1: ended"), "{d}");
}

/// Of three runs going, a cancel of one ends that one alone.
#[test]
fn a_cancel_of_one_run_of_three_leaves_the_others_to_end() {
    let (r, mut c) = native_case("cancel-one-of-three", json!({"parallel": null}));
    more_job(&r, ID2, 2, "claude", &r.p.root, "HANG");
    more_job(&r, ID3, 3, "claude", &r.p.root, "say more");
    slow_or_hung(&r);
    let mut watcher = r.start(&mut c);
    r.until(60, || r.log("chatqd.log").contains("run #2: started"));
    fs::write(r.p.queue_dir().join(format!("{ID2}.cancel")), "").unwrap();
    assert_eq!(watcher.exit_within(240), 0);
    let d = r.log("chatqd.log");
    let gone = job_of(&r, ID2);
    assert_eq!(gone["state"], "failed", "{gone} {d}");
    assert_eq!(gone["result"]["reason"], "cancelled", "{gone}");
    for id in [ID, ID3] {
        assert_eq!(job_of(&r, id)["state"], "done", "{} {d}", job_of(&r, id));
    }
}

/// Of three runs going, the one past the deadline fails as timed out and the
/// others end done.
#[test]
fn a_deadline_on_one_run_of_three_fails_that_one_alone() {
    let (r, mut c) = native_case(
        "deadline-one-of-three",
        json!({"parallel": null, "runTimeout": 45}),
    );
    more_job(&r, ID2, 2, "claude", &r.p.root, "HANG");
    more_job(&r, ID3, 3, "claude", &r.p.root, "say more");
    slow_or_hung(&r);
    assert_eq!(r.start(&mut c).exit_within(240), 0);
    let d = r.log("chatqd.log");
    let late = job_of(&r, ID2);
    assert_eq!(late["state"], "failed", "{late} {d}");
    assert_eq!(late["result"]["reason"], "timeout", "{late}");
    for id in [ID, ID3] {
        assert_eq!(job_of(&r, id)["state"], "done", "{} {d}", job_of(&r, id));
    }
}

/// config.json's `parallel` 2 over three jobs: two run, the third waits, and
/// state.json says two slots.
#[test]
fn parallel_2_over_three_jobs_keeps_the_third_waiting() {
    let (r, mut c) = native_case("parallel-2-of-3", json!({"parallel": null}));
    fs::write(r.p.config(), json!({"parallel": 2}).to_string()).unwrap();
    more_job(&r, ID2, 2, "claude", &r.p.root, "say more");
    more_job(&r, ID3, 3, "claude", &r.p.root, "say more");
    slow_or_hung(&r);
    let mut watcher = r.start(&mut c);
    r.until(60, || {
        state_now(&r)["runs"]
            .as_array()
            .is_some_and(|a| a.len() == 2)
    });
    assert_eq!(state_now(&r)["slots"], 2);
    assert_eq!(job_of(&r, ID3)["state"], "queued");
    assert_eq!(watcher.exit_within(240), 0);
    assert_eq!(job_of(&r, ID3)["state"], "done", "{}", r.log("chatqd.log"));
}

/// While a job runs, its runner is the watcher that state.json and
/// watcher.pid name, and state.json's runs hold it alone.
#[test]
fn a_running_job_names_the_watcher_as_its_runner() {
    let (r, mut c) = native_case("runner-pid", json!({}));
    slow_or_hung(&r);
    let mut watcher = r.start(&mut c);
    r.until(60, || {
        state_now(&r)["runs"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
            && job_of(&r, ID)["runnerPid"].is_number()
    });
    let s = state_now(&r);
    assert_eq!(s["runs"], json!([ID]));
    assert_eq!(s["slots"], 1);
    assert_eq!(job_of(&r, ID)["runnerPid"], s["pid"]);
    let pid = fs::read_to_string(r.p.pid()).unwrap();
    let watcher_pid = s["pid"].to_string();
    assert!(
        pid.split(|c: char| !c.is_ascii_digit())
            .any(|w| w == watcher_pid),
        "watcher.pid does not name the watcher"
    );
    assert_eq!(watcher.exit_within(240), 0);
}

/// Queued behind the question `call`, then taken by a chatqd until it has
/// parked the job, which is what comes back. The watcher is stopped after.
fn park(r: &Root, c: &mut Command, call: &str) -> Value {
    let mut job = r.json(&r.job_file());
    job["behindAsk"] = json!(call);
    fs::write(r.job_file(), job.to_string()).unwrap();
    let _ = fs::remove_file(r.p.stop());
    let mut w = r.start(c);
    r.until(120, || {
        let text = fs::read_to_string(r.job_file()).unwrap_or_default();
        text.contains("needs-input")
    });
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(w.exit_within(120), 0);
    r.json(&r.job_file())
}

/// The job of [native_job] queued behind a question, once chatqd has taken
/// it.
fn parked_behind_a_question(name: &str) -> (Root, Command, Value) {
    let (r, mut c) = native_case(name, json!({}));
    let job = park(&r, &mut c, "toolu_behind1");
    (r, c, job)
}

/// Continue, as the CLI and the phone requeue a job.
fn continue_it(r: &Root) {
    let env = chatq_core::requeue::Env {
        p: &r.p,
        fl: chatq_core::time::Flavour::Core,
        zone: chatq_core::time::Zone::Local,
        now: chrono::Utc::now(),
    };
    let got = chatq_core::requeue::reset_job(&env, ID, "", None).unwrap();
    assert_eq!(got, chatq_core::requeue::Reset::Queued(false));
}

/// How often the fake CLI has run: a lane's probe, or a job's run.
fn claude_runs(r: &Root) -> usize {
    let ran = fs::read_to_string(r.dir.join("claude.ran")).unwrap_or_default();
    ran.lines().count()
}

/// A prompt queued behind a question is not sent once its chat is free: its
/// job waits on the user, asking.
#[test]
fn a_prompt_behind_a_question_is_parked_asking_and_never_sent() {
    let (_, _, job) = parked_behind_a_question("behind-ask");
    assert_eq!(job["state"], "needs-input", "{job}");
    assert_eq!(job["result"]["behindAsk"], true, "{job}");
    assert_eq!(
        job["result"]["reason"],
        "the question it was sent behind was answered at the PC - send it still?"
    );
    assert!(job["startedAt"].is_null(), "{job}");
}

/// The park uses the mark up. finish_job writes over the job as read
/// again, so the clear the pre-run made in memory has to be made there too.
#[test]
fn a_job_parked_behind_a_question_keeps_no_behind_ask() {
    let (_, _, job) = parked_behind_a_question("behind-ask-cleared");
    assert!(job["behindAsk"].is_null(), "{job}");
    assert_eq!(job["result"]["behindAsk"], true, "{job}");
}

/// Parked, then Continue: the prompt goes in once and is not parked again.
#[test]
fn a_parked_job_continued_is_sent_once() {
    let (r, mut c, _) = parked_behind_a_question("behind-ask-continued");
    let before = claude_runs(&r);
    continue_it(&r);
    let _ = fs::remove_file(r.p.stop());
    let mut w = r.start(&mut c);
    r.until(120, || {
        let text = fs::read_to_string(r.job_file()).unwrap_or_default();
        serde_json::from_str::<Value>(&text).is_ok_and(|j| j["state"] == "done")
    });
    fs::write(r.p.stop(), "").unwrap();
    assert_eq!(w.exit_within(120), 0);
    let job = r.json(&r.job_file());
    assert_eq!(job["state"], "done", "{job} {}", r.log("chatqd.log"));
    assert_eq!(job["attempts"], 1, "{job}");
    // the new watcher's probe, and the one run
    assert_eq!(claude_runs(&r) - before, 2, "{}", r.log("chatqd.log"));
}

/// Continue, and a new question in the way: it parks again, unsent.
#[test]
fn a_continued_job_behind_a_new_question_is_parked_again() {
    let (r, mut c, _) = parked_behind_a_question("behind-ask-twice");
    let before = claude_runs(&r);
    continue_it(&r);
    let job = park(&r, &mut c, "toolu_behind2");
    assert_eq!(job["state"], "needs-input", "{job}");
    assert_eq!(job["result"]["behindAsk"], true, "{job}");
    assert!(job["behindAsk"].is_null(), "{job}");
    assert!(job["startedAt"].is_null(), "{job}");
    // the new watcher's probe only
    assert_eq!(claude_runs(&r) - before, 1, "{}", r.log("chatqd.log"));
}

/// A hub on loopback that is idle until a prompt is sent and at work from
/// then on: its port, and each call's method.
#[cfg(windows)]
fn busy_hub() -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let at = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = at.local_addr().unwrap().port();
    let calls = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let seen = calls.clone();
    std::thread::spawn(move || {
        for s in at.incoming() {
            let Ok(mut s) = s else { return };
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut first = String::new();
            r.read_line(&mut first).unwrap_or_default();
            let mut length = 0;
            loop {
                let mut line = String::new();
                r.read_line(&mut line).unwrap_or_default();
                let Some((name, value)) = line.trim().split_once(':') else {
                    break;
                };
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            let mut body = vec![0; length];
            let _ = r.read_exact(&mut body);
            let method = first.split(['/', ' ']).rev().nth(2).unwrap_or_default();
            let mut calls = seen.lock().unwrap();
            calls.push(method.to_string());
            let sent = calls.iter().any(|m| m == "SendUserCascadeMessage");
            let status = if sent {
                "CASCADE_RUN_STATUS_RUNNING"
            } else {
                "CASCADE_RUN_STATUS_IDLE"
            };
            let text = json!({"trajectory": {"steps": []}, "status": status}).to_string();
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
        }
    });
    (port, calls)
}

/// A job of an `agy` chat the hub at `port` runs, queued.
#[cfg(windows)]
fn hub_job(r: &Root, port: u16) -> Command {
    let home = r.dir.join("agy-home").join("antigravity");
    let logs = home.join(r"brain\c1\.system_generated\logs");
    fs::create_dir_all(&logs).unwrap();
    fs::write(logs.join("transcript.jsonl"), "").unwrap();
    fs::create_dir_all(home.join("daemon")).unwrap();
    // the hub's process: this test's own, started before the file is written
    let file = json!({"subclientType": "hub", "pid": std::process::id(),
        "httpPort": port, "csrfToken": "t"});
    fs::write(home.join("daemon").join("hub_1.json"), file.to_string()).unwrap();
    native_job(
        r,
        json!({"provider": "antigravity", "kind": "resume", "sessionId": "c1",
            "path": logs.join("transcript.jsonl")}),
    );
    r.cmd_with(&json!({"spawn": true, "capture": r.capture(),
        "agyHubPollSec": 0.1, "agyHubStartSec": 60}))
}

/// A chatqd killed while a hub runs its prompt: the next one ends the
/// `hub-run` it left and the turn in the hub too.
#[cfg(windows)]
#[test]
fn a_hub_turn_a_killed_chatqd_left_is_cancelled_at_the_next_start() {
    let r = root("orphan-hub");
    let (port, calls) = busy_hub();
    let mut c = hub_job(&r, port);
    let mut watcher = r.start(&mut c);
    let has = |m: &str| calls.lock().unwrap().iter().any(|c| c == m);
    r.until(120, || has("SendUserCascadeMessage"));
    watcher.0.kill().unwrap();
    watcher.0.wait().unwrap();
    assert!(!has("CancelCascadeInvocation"));
    assert_eq!(r.start(&mut c).exit_within(60), 0);
    assert!(has("CancelCascadeInvocation"), "{:?}", r.lines());
    let ended = |l: &String| l.ends_with("still ran from a watcher that died - ended");
    assert!(r.lines().iter().any(ended), "{:?}", r.lines());
    assert_eq!(job_of(&r, ID)["state"], "failed");
}

/// The whole cancel of an `agy` job the sidebar runs: the watcher's run is a
/// `hub-run`, and a cancel ends its tree and then has a `hub-run --cancel`
/// end the turn in the hub.
#[cfg(windows)]
#[test]
fn a_cancelled_agy_hub_job_ends_the_turn_in_the_hub() {
    let r = root("cancel-hub");
    let (port, calls) = busy_hub();
    let mut c = hub_job(&r, port);
    let mut running = r.start(&mut c);
    let has = |m: &str| calls.lock().unwrap().iter().any(|c| c == m);
    r.until(120, || has("SendUserCascadeMessage"));
    fs::write(r.p.queue_dir().join(format!("{ID}.cancel")), "").unwrap();
    r.until(60, || has("CancelCascadeInvocation"));
    assert_eq!(running.exit_within(120), 0);
    let job = r.json(&r.job_file());
    assert_eq!(job["state"], "failed", "{job} {}", r.log("chatqd.log"));
    assert_eq!(job["result"]["reason"], "cancelled", "{job}");
}

/// The whole cancel of a Codex job the sidebar holds: the prompt waits in the
/// thread's queue, and a cancel ends the run and takes the item back with a
/// `sidebar-run --cancel`. The app-server is tests/fake-agent.ps1's.
#[cfg(windows)]
#[test]
fn a_cancelled_codex_sidebar_job_takes_its_prompt_back() {
    let r = root("cancel-sidebar");
    // the home stood in for: a run is given no CODEX_HOME of the watcher's
    let codex_home = r.dir.join("home").join(".codex");
    let day = codex_home.join(r"sessions\2026\10\15");
    fs::create_dir_all(&day).unwrap();
    let thread = "01999999-aaaa-7bbb-8ccc-0123456789ab";
    let rollout = day.join(format!("rollout-2026-10-15T10-15-00-{thread}.jsonl"));
    let meta = json!({"timestamp": "2026-10-15T10:15:00.000Z", "type": "session_meta",
        "payload": {"id": thread, "cwd": r.p.root}});
    fs::write(&rollout, format!("{meta}\n")).unwrap();
    // held open for writing, as the sidebar's app-server holds it
    let _held = fs::OpenOptions::new().append(true).open(&rollout).unwrap();
    native_job(
        &r,
        json!({"provider": "codex", "kind": "resume", "sessionId": thread, "path": rollout}),
    );
    let queue = r.dir.join("codex-queue.json");
    let fake = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/fake-claude.cmd")
        .canonicalize()
        .unwrap();
    let fake = fake
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string();
    // the app-server and the version are the fake agent's, a probe the usual
    // stand-in's
    let both = r.dir.join("codex-both.cmd");
    let script = format!(
        "@echo off\r\necho %* | findstr /C:app-server /C:--version >nul\r\n\
         if errorlevel 1 (call \"%~dp0fake-codex.cmd\" %*) else (call \"{fake}\" %*)\r\n"
    );
    fs::write(&both, script).unwrap();
    fs::write(
        r.dir.join("codex.out"),
        "{\"type\":\"turn.completed\",\"usage\":{}}\n",
    )
    .unwrap();
    let mut c = r.cmd_with(&json!({"spawn": true, "capture": r.capture(),
        "codexSidebarProcs": true, "codexTakeSec": 120, "codexPollSec": 0.1}));
    c.env("CHATQ_CODEX", &both)
        .env("FAKE_CODEX_QUEUE", &queue)
        .env("FAKE_VERSION", "codex-cli 0.200.0");
    let mut running = r.start(&mut c);
    let queued = || fs::read_to_string(&queue).unwrap_or_default();
    r.until(120, || queued().contains(&format!("chatq-{ID}-")));
    fs::write(r.p.queue_dir().join(format!("{ID}.cancel")), "").unwrap();
    r.until(90, || !queued().contains(&format!("chatq-{ID}-")));
    assert_eq!(running.exit_within(120), 0);
    let job = r.json(&r.job_file());
    assert_eq!(job["state"], "failed", "{job} {}", r.log("chatqd.log"));
    assert_eq!(job["result"]["reason"], "cancelled", "{job}");
}
