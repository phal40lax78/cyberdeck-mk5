//! `chatqd ask-hook` as a process, the way Claude Code starts it: piped
//! stdio, one question on stdin (native/SPEC.md 5.5.1, 5.5.8). Throwaway roots
//! under native/target/test-data (never %TEMP%). The chat is a copy of
//! `cmd.exe` named `claude.exe`, which the hook's session check takes for
//! one, with a registry file, a transcript holding the call and a config
//! that pairs a phone. Nothing asserts on elapsed time: each case waits, with
//! a generous bound, for a state.
#![cfg(windows)]

use chatq_core::fsx::lock_held;
use chatq_core::live::procs;
use chatq_core::live::transcript::slug_in;
use chatq_core::paths::Paths;
use chatq_core::time::Flavour;
use chatq_core::wire::{Sealed, b64url_encode, label_keys};
use chatq_send::seal::seal;
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

/// CHATQD_TEST_BIN, when set at build time, runs these tests against another
/// build of the watcher: the one Windows exe under the name chatqd.exe.
const BIN: &str = match option_env!("CHATQD_TEST_BIN") {
    Some(b) => b,
    None => env!("CARGO_BIN_EXE_chatqd"),
};
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SID: &str = "sessionaaaa";

struct World {
    dir: PathBuf,
    paths: Paths,
    claude: Child,
    transcript: PathBuf,
    stdin: String,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = self.claude.kill();
        let _ = self.claude.wait();
    }
}

fn questions() -> Value {
    json!([{"question": "Q?", "options": [{"label": "A"}, {"label": "B"}]}])
}

/// A root with a live "claude", its registry entry, a transcript with the
/// call pending, and a config the gates let through.
fn world(name: &str) -> World {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("target")
        .join("test-data")
        .join(format!("chatqd-askhook-it-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let paths = Paths::new(&dir.to_string_lossy());
    fs::create_dir_all(paths.config().parent().unwrap()).unwrap();
    fs::write(
        paths.config(),
        json!({
            "reply": {"on": true, "topic": {"value": "tt"}, "key": {"value": "A".repeat(43)}},
            "ntfy": {"topic": "x"},
            "ask": {"on": true}
        })
        .to_string(),
    )
    .unwrap();

    let exe = dir.join("claude.exe");
    let sys = Path::new(&std::env::var("SystemRoot").unwrap()).join("System32/cmd.exe");
    fs::copy(sys, &exe).unwrap();
    let claude = Command::new(&exe)
        .raw_arg("/c ping -n 120 127.0.0.1 >nul")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .unwrap();
    let pid = claude.id();
    let start = procs::start_of(pid).unwrap();

    let cwd = dir.join("proj");
    fs::create_dir_all(&cwd).unwrap();
    let cwd = cwd.to_string_lossy().into_owned();
    let sessions = dir.join("claude").join("sessions");
    fs::create_dir_all(&sessions).unwrap();
    fs::write(
        sessions.join(format!("{pid}.json")),
        json!({
            "pid": pid, "sessionId": SID, "cwd": cwd, "procStart": start.to_string(),
            "version": "2.1.283", "kind": "interactive", "entrypoint": "claude-vscode",
            "status": "waiting", "waitingFor": "input needed"
        })
        .to_string(),
    )
    .unwrap();
    let transcript = dir
        .join("claude")
        .join("projects")
        .join(slug_in(&cwd, Flavour::Desktop))
        .join(format!("{SID}.jsonl"));
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    let call = json!({"type": "assistant", "timestamp": "2026-10-15T03:00:10.000Z",
        "message": {"content": [{"type": "tool_use", "id": "toolu_it", "name": "AskUserQuestion",
            "input": {"questions": questions()}}]}});
    fs::write(&transcript, format!("{call}\n")).unwrap();

    let stdin = json!({
        "session_id": SID, "transcript_path": transcript, "cwd": cwd,
        "permission_mode": "default", "hook_event_name": "PermissionRequest",
        "tool_name": "AskUserQuestion", "tool_input": {"questions": questions()}
    })
    .to_string();
    World {
        dir,
        paths,
        claude,
        transcript,
        stdin,
    }
}

/// `chatqd ask-hook [--root <root>]` with `stdin`, its stdout and stderr piped.
fn start(w: Option<&World>, root: Option<&Path>, stdin: &str, wait_secs: u32) -> Child {
    let mut c = Command::new(BIN);
    c.arg("ask-hook");
    if let Some(r) = root {
        c.arg("--root").arg(r);
    }
    if let Some(w) = w {
        c.env("CLAUDE_CONFIG_DIR", w.dir.join("claude"));
        // the phone is told into a folder, never over the network
        let capture = w.dir.join("capture");
        fs::create_dir_all(&capture).unwrap();
        let seams = w.dir.join("seams.json");
        let v = json!({"capture": capture, "ntfyBase": "http://127.0.0.1:9"});
        fs::write(&seams, v.to_string()).unwrap();
        c.env("CHATQ_NATIVE_SEAMS", &seams);
    }
    let mut child = c
        .env("CHATQ_ASK_WAIT_SECONDS", wait_secs.to_string())
        .env("CHATQ_ASK_STEP_MS", "50")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child
}

/// The hook's exit code, stdout and stderr once it has ended (killed after
/// 60 s, which fails the case).
fn finish(mut child: Child) -> (i32, String, String) {
    let until = Instant::now() + Duration::from_secs(60);
    let code = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break s.code().unwrap_or(-1);
        }
        if Instant::now() > until {
            let _ = child.kill();
            panic!("the hook did not end");
        }
        sleep(Duration::from_millis(50));
    };
    let mut out = String::new();
    let mut err = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut out)
        .unwrap();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    (code, out, err)
}

fn ask_log(paths: &Paths) -> String {
    fs::read_to_string(paths.log_dir().join("ask.log")).unwrap_or_default()
}

/// The hook's own request once it is held: a request that says `lock`.
fn wait_open(paths: &Paths) -> (String, PathBuf) {
    let until = Instant::now() + Duration::from_secs(30);
    while Instant::now() < until {
        if let Ok(rd) = fs::read_dir(paths.ask_dir()) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let Some(rid) = name.strip_suffix(".req.json") else {
                    continue;
                };
                let req: Option<Value> = fs::read_to_string(e.path())
                    .ok()
                    .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok());
                if req.is_some_and(|r| r["state"] == "open" && r["lock"] == true) {
                    return (rid.to_string(), paths.ask_dir().join(format!("{rid}.lock")));
                }
            }
        }
        sleep(Duration::from_millis(50));
    }
    panic!("no held request");
}

/// The registry with alert `aid` out about the chat's question, `mins` from
/// now, and with one of another chat.
fn alerted(w: &World, aid: &str, mins: i64) {
    let at = chrono::Utc::now() + chrono::Duration::minutes(mins);
    let end = at + chrono::Duration::hours(12);
    let one = |sid: &str| {
        json!({"at": at.to_rfc3339(), "expires": end.to_rfc3339(),
            "event": "needs input", "sessionId": sid, "provider": "claude", "title": "T",
            "uses": 0, "live": true})
    };
    let v = json!({"alerts": {aid: one(SID), "otherchata": one("sessionbbbb")}});
    fs::write(w.paths.replies(), v.to_string()).unwrap();
}

/// What went to the phone's down topic, as text.
fn told(w: &World) -> Vec<String> {
    fs::read_dir(w.dir.join("capture"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("down-"))
        .map(|e| fs::read_to_string(e.path()).unwrap())
        .collect()
}

fn request(paths: &Paths, rid: &str) -> Value {
    let t = fs::read_to_string(paths.ask_dir().join(format!("{rid}.req.json"))).unwrap();
    serde_json::from_str(t.trim_start_matches('\u{feff}')).unwrap()
}

#[test]
fn a_bad_argv_exits_0_and_says_nothing() {
    let (code, out, err) = finish(start(None, None, "{}", 1));
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
}

#[test]
fn stdin_that_is_no_json_exits_0_and_logs_it() {
    let w = world("unread");
    let (code, out, err) = finish(start(Some(&w), Some(&w.dir), "not json", 1));
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    assert!(ask_log(&w.paths).contains("] hook: stdin did not read"));
}

#[test]
fn an_error_exits_0_says_nothing_and_logs_hook_failed() {
    let w = world("failed");
    // data/ask is a file: the request cannot be written
    fs::write(w.paths.ask_dir(), "").unwrap();
    let (code, out, err) = finish(start(Some(&w), Some(&w.dir), &w.stdin, 3));
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    assert!(ask_log(&w.paths).contains("] hook failed: "));
}

#[test]
fn the_lock_is_held_while_it_waits_and_the_mode_is_read_once() {
    let w = world("mode");
    let hook = start(Some(&w), Some(&w.dir), &w.stdin, 5);
    let (rid, lock) = wait_open(&w.paths);
    assert!(lock_held(&lock), "held for the wait");
    // the chat's mode changes at the PC while the question waits
    let mut t = fs::OpenOptions::new()
        .append(true)
        .open(&w.transcript)
        .unwrap();
    writeln!(t, r#"{{"type":"permission-mode","permissionMode":"plan"}}"#).unwrap();
    drop(t);
    let (code, out, err) = finish(hook);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    let req = request(&w.paths, &rid);
    assert_eq!(req["state"], "timeout");
    assert_eq!(req["mode"], "default", "the mode stdin gave, kept");
    assert!(!lock_held(&lock) && !lock.exists(), "gone after exit");
}

#[test]
fn a_device_answer_is_taken_and_the_request_says_it_could_be() {
    let w = world("device");
    let key = [5u8; 32];
    let mut cfg: Value =
        serde_json::from_str(&fs::read_to_string(w.paths.config()).unwrap()).unwrap();
    cfg["device"] = json!({"on": true, "answerKey": {"value": b64url_encode(&key)}});
    fs::write(w.paths.config(), cfg.to_string()).unwrap();
    let hook = start(Some(&w), Some(&w.dir), &w.stdin, 30);
    let (rid, _) = wait_open(&w.paths);
    let req = request(&w.paths, &rid);
    assert_eq!(req["deviceKey"], true);
    let payload = json!({"v": 3, "act": "answer", "h": "", "id": "1a2b3c4d", "rid": rid,
        "qh": req["qh"], "a": [[1]], "o": [""], "nonce": "n1",
        "ts": chrono::Utc::now().timestamp_millis()});
    let mid = "klmnopqrst";
    let keys = label_keys(&key, Sealed::Compose.label(), mid);
    let raw = seal(
        &keys,
        "chatq3c",
        mid,
        payload.to_string().as_bytes(),
        &[9; 16],
    );
    alerted(&w, "askalertaa", 1);
    let ans = json!({"v": 1, "rid": rid, "via": "device", "raw": raw});
    fs::write(
        w.paths.ask_dir().join(format!("{rid}.ans.json")),
        ans.to_string(),
    )
    .unwrap();
    let (code, out, err) = finish(hook);
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("\"Q?\":\"B\""), "{out}");
    assert_eq!(request(&w.paths, &rid)["state"], "answered");
    let down = told(&w);
    assert_eq!(down.len(), 1, "{down:?} {}", ask_log(&w.paths));
    assert!(down[0].contains("askalertaa"), "its own alert: {down:?}");
}

#[test]
fn an_answer_at_the_pc_is_told_to_the_page_of_this_questions_alert() {
    for (name, mins, want) in [("told", 1, 1), ("told-older", -10, 0)] {
        let w = world(name);
        let hook = start(Some(&w), Some(&w.dir), &w.stdin, 60);
        let (rid, _) = wait_open(&w.paths);
        // an alert from before the question is about another
        alerted(&w, "askalertbb", mins);
        let mut t = fs::OpenOptions::new()
            .append(true)
            .open(&w.transcript)
            .unwrap();
        let result = json!({"type": "user", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "toolu_it", "content": "A"}]}});
        writeln!(t, "{result}").unwrap();
        drop(t);
        let (code, out, _) = finish(hook);
        assert_eq!((code, out.as_str()), (0, ""));
        assert_eq!(request(&w.paths, &rid)["state"], "pc");
        assert_eq!(told(&w).len(), want, "{name}: {}", ask_log(&w.paths));
    }
}

#[test]
fn the_lock_is_gone_after_a_kill() {
    let w = world("kill");
    let mut hook = start(Some(&w), Some(&w.dir), &w.stdin, 120);
    let (_, lock) = wait_open(&w.paths);
    assert!(lock_held(&lock));
    hook.kill().unwrap();
    let _ = hook.wait();
    let until = Instant::now() + Duration::from_secs(10);
    while lock.exists() && Instant::now() < until {
        sleep(Duration::from_millis(50));
    }
    assert!(!lock_held(&lock) && !lock.exists());
}
