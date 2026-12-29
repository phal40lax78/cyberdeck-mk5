//! `chatqd permit-hook` as a process, the way Claude Code starts it (native/
//! SPEC.md 5.5.9): a chat's prompt on stdin, held until the phone, the PC or
//! the switch ends it. Throwaway roots under native/target/test-data (never
//! %TEMP%). The chat is a copy of `cmd.exe` named `claude.exe` with a registry
//! file, a transcript holding the call and a config that pairs a phone. The
//! seams keep every alert, the watcher's start and the idle time inside the
//! root. Nothing asserts on elapsed time: each case waits, with a generous
//! bound, for a state.
#![cfg(windows)]

use chatq_core::live::procs;
use chatq_core::live::transcript::slug_in;
use chatq_core::paths::Paths;
use chatq_core::time::Flavour;
use chatq_core::wire::{Sealed, label_keys};
use chatq_send::seal::seal;
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

const BIN: &str = match option_env!("CHATQD_TEST_BIN") {
    Some(b) => b,
    None => env!("CARGO_BIN_EXE_chatqd"),
};
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SID: &str = "sessionbbbb";
const AT_THE_PC: u32 = 0;
const AWAY: u32 = 100_000;

struct World {
    dir: PathBuf,
    paths: Paths,
    claude: Child,
    transcript: PathBuf,
    registry: PathBuf,
    entry: Value,
    stdin: Value,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = self.claude.kill();
        let _ = self.claude.wait();
    }
}

fn config() -> Value {
    json!({
        "reply": {"on": true, "topic": {"value": "tt"}, "key": {"value": "A".repeat(43)}},
        "ntfy": {"topic": {"value": "x", "protected": false}},
        "permit": {"chats": true}
    })
}

/// A root with a live "claude", its registry entry, a transcript with a Bash
/// call pending, and a config the gates let through.
fn world(name: &str) -> World {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("target")
        .join("test-data")
        .join(format!("chatqd-permitlive-it-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("capture")).unwrap();
    let paths = Paths::new(&dir.to_string_lossy());
    fs::create_dir_all(paths.config().parent().unwrap()).unwrap();
    fs::write(paths.config(), config().to_string()).unwrap();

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
    let entry = json!({
        "pid": pid, "sessionId": SID, "cwd": cwd, "procStart": start.to_string(),
        "version": "2.1.341", "kind": "interactive", "entrypoint": "claude-vscode",
        "name": "the build", "status": "waiting", "waitingFor": "permission"
    });
    let registry = sessions.join(format!("{pid}.json"));
    fs::write(&registry, entry.to_string()).unwrap();
    let transcript = dir
        .join("claude")
        .join("projects")
        .join(slug_in(&cwd, Flavour::Desktop))
        .join(format!("{SID}.jsonl"));
    fs::create_dir_all(transcript.parent().unwrap()).unwrap();
    let call = json!({"type": "assistant", "timestamp": "2026-12-25T03:00:10.000Z",
        "message": {"content": [{"type": "tool_use", "id": "toolu_it", "name": "Bash",
            "input": {"command": "cargo build"}}]}});
    fs::write(&transcript, format!("{call}\n")).unwrap();
    let ver = env!("CARGO_PKG_VERSION");
    let loader = format!("$script:ChatVersion = '{ver}'\r\n");
    fs::write(paths.loader(), loader).unwrap();

    let stdin = json!({
        "session_id": SID, "transcript_path": transcript, "cwd": cwd,
        "permission_mode": "default", "hook_event_name": "PermissionRequest",
        "tool_name": "Bash", "tool_input": {"command": "cargo build"}
    });
    World {
        dir,
        paths,
        claude,
        transcript,
        registry,
        entry,
        stdin,
    }
}

impl World {
    fn dir_live(&self) -> PathBuf {
        self.paths.permit_live_dir()
    }

    fn capture(&self) -> PathBuf {
        self.dir.join("capture")
    }

    /// `chatqd permit-hook --root <root>` with the stdin, the user idle for
    /// `idle` seconds.
    fn start(&self, idle: u32, wait_secs: u32) -> Child {
        let seams = json!({"spawn": true, "capture": self.capture(), "idleSeconds": idle,
            "ntfyBase": "http://127.0.0.1:9"});
        // a file's path, not its text
        let seams_file = self.dir.join("seams.json");
        fs::write(&seams_file, seams.to_string()).unwrap();
        let mut child = Command::new(BIN)
            .arg("permit-hook")
            .arg("--root")
            .arg(&self.dir)
            .env("CLAUDE_CONFIG_DIR", self.dir.join("claude"))
            .env("CHATQ_ASK_WAIT_SECONDS", wait_secs.to_string())
            .env("CHATQ_ASK_STEP_MS", "50")
            .env("CHATQ_NATIVE_SEAMS", &seams_file)
            // the chatqd a watcher would be started from
            .env("CHATQ_CHATQD", BIN)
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
            .write_all(self.stdin.to_string().as_bytes())
            .unwrap();
        child
    }

    fn log(&self) -> String {
        fs::read_to_string(self.paths.log_dir().join("permit.log")).unwrap_or_default()
    }

    fn json(&self, name: &str) -> Option<Value> {
        let t = fs::read_to_string(self.dir_live().join(name)).ok()?;
        serde_json::from_str(&t).ok()
    }

    /// The request once `ready` says so of it, and its `sent.json`.
    fn wait_request(&self, ready: impl Fn(&Value) -> bool) -> (String, Value, Value) {
        let until = Instant::now() + Duration::from_secs(30);
        while Instant::now() < until {
            for e in fs::read_dir(self.dir_live())
                .into_iter()
                .flatten()
                .flatten()
            {
                let name = e.file_name().to_string_lossy().into_owned();
                let Some(rid) = name.strip_suffix(".req.json") else {
                    continue;
                };
                if let Some(req) = self.json(&name).filter(|r| ready(r))
                    && let Some(sent) = self.json(&format!("{rid}.sent.json"))
                {
                    return (rid.to_string(), req, sent);
                }
            }
            sleep(Duration::from_millis(50));
        }
        panic!("no such request\n{}", self.log());
    }

    fn open(&self) -> (String, Value, Value) {
        self.wait_request(|r| r["state"] == "open" && r["toolUseId"] == "toolu_it")
    }

    /// An answer file sealed as the page seals one, for `aid`.
    fn answer(&self, rid: &str, aid: &str, payload: Value) {
        let act = payload["act"].clone();
        let keys = label_keys(&[0u8; 32], Sealed::Reply.label(), aid);
        let raw = seal(
            &keys,
            "chatq1",
            aid,
            payload.to_string().as_bytes(),
            &[9; 16],
        );
        let ans = json!({"v": 1, "rid": rid, "aid": aid, "act": act, "raw": raw});
        fs::write(
            self.dir_live().join(format!("{rid}.ans.json")),
            ans.to_string(),
        )
        .unwrap();
    }

    fn result_at_the_pc(&self) {
        let mut t = fs::OpenOptions::new()
            .append(true)
            .open(&self.transcript)
            .unwrap();
        let r = json!({"type": "user", "message": {"content":
            [{"type": "tool_result", "tool_use_id": "toolu_it", "content": "ok"}]}});
        writeln!(t, "{r}").unwrap();
    }

    /// The captured records whose name starts with `kind`, as text.
    fn captured(&self, kind: &str) -> Vec<String> {
        fs::read_dir(self.capture())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(kind))
            .map(|e| fs::read_to_string(e.path()).unwrap())
            .collect()
    }

    /// What every end leaves: the state, no call, and no other file.
    fn ended(&self, rid: &str, state: &str) {
        let req = self.json(&format!("{rid}.req.json")).unwrap();
        assert_eq!(req["state"], state, "{}", self.log());
        assert_eq!(req["inputRaw"], "");
        for end in ["sent.json", "ans.json", "lock"] {
            assert!(
                !self.dir_live().join(format!("{rid}.{end}")).exists(),
                "{end}"
            );
        }
    }
}

fn payload(act: &str, req: &Value, nonce: &str) -> Value {
    json!({"v": 1, "act": act, "h": req["digest"], "nonce": nonce,
        "ts": chrono::Utc::now().timestamp_millis()})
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

fn silent(child: Child) {
    let (code, out, err) = finish(child);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
}

#[test]
fn a_sealed_allow_is_the_one_line_it_prints() {
    let w = world("allow");
    let hook = w.start(AT_THE_PC, 20);
    let (rid, req, sent) = w.open();
    assert_eq!(req["title"], "the build");
    assert_eq!(req["inputRaw"], "{\"command\":\"cargo build\"}");
    w.answer(
        &rid,
        sent["aid"].as_str().unwrap(),
        payload("permit", &req, "n1"),
    );
    let (code, out, err) = finish(hook);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(
        out,
        r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#,
        "{}",
        w.log()
    );
    w.ended(&rid, "allowed");
    assert!(w.captured("ntfy").is_empty(), "at the PC: no push");
}

#[test]
fn a_sealed_deny_carries_the_note() {
    let w = world("deny");
    let hook = w.start(AT_THE_PC, 60);
    let (rid, req, sent) = w.open();
    let mut p = payload("refuse", &req, "n1");
    p["text"] = json!("use check");
    w.answer(&rid, sent["aid"].as_str().unwrap(), p);
    let (code, out, _) = finish(hook);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    let d = &v["hookSpecificOutput"]["decision"];
    assert_eq!(d["behavior"], "deny");
    assert_eq!(
        d["message"],
        "The user denied this. Do not retry it. Their note: \"use check\""
    );
    w.ended(&rid, "refused");
}

#[test]
fn a_refusal_that_does_not_verify_changes_nothing() {
    let w = world("forged");
    let hook = w.start(AT_THE_PC, 4);
    let (rid, req, _) = w.open();
    // sealed for an aid the hook never wrote
    w.answer(&rid, "zzzzzzzzzz", payload("refuse", &req, "n1"));
    silent(hook);
    w.ended(&rid, "timeout");
    assert!(w.log().contains("an answer not taken"), "{}", w.log());
}

#[test]
fn a_result_in_the_transcript_ends_it() {
    let w = world("pc-result");
    let hook = w.start(AT_THE_PC, 60);
    let (rid, _, _) = w.open();
    w.result_at_the_pc();
    silent(hook);
    w.ended(&rid, "pc");
}

#[test]
fn a_chat_that_waits_no_more_ends_it() {
    let w = world("pc-registry");
    let hook = w.start(AT_THE_PC, 60);
    let (rid, _, _) = w.open();
    let mut e = w.entry.clone();
    e["status"] = json!("busy");
    fs::write(&w.registry, e.to_string()).unwrap();
    silent(hook);
    w.ended(&rid, "pc");
}

#[test]
fn the_switch_turned_off_ends_it() {
    let w = world("off");
    let hook = w.start(AT_THE_PC, 60);
    let (rid, _, _) = w.open();
    let mut c = config();
    c["permit"]["chats"] = json!(false);
    fs::write(w.paths.config(), c.to_string()).unwrap();
    silent(hook);
    w.ended(&rid, "off");
}

/// A hook entry left in a file the window could not change: with the switch
/// off the hook prints nothing and ends well.
#[test]
fn an_entry_left_with_the_switch_off_stands_aside() {
    let w = cli_world("off-left", "codex");
    let mut c = config();
    c["permit"]["chats"] = json!(false);
    c["permit"]["chatsIn"] = json!(["codex"]);
    fs::write(w.paths.config(), c.to_string()).unwrap();
    silent(w.start_cli("codex", AWAY, 20));
}

/// The key is read again before an answer is taken, not only every 10 s.
#[test]
fn an_allow_that_comes_after_the_switch_went_off_is_not_taken() {
    let w = world("off-then-allow");
    let hook = w.start(AT_THE_PC, 60);
    let (rid, req, sent) = w.open();
    let mut c = config();
    c["permit"]["chats"] = json!(false);
    fs::write(w.paths.config(), c.to_string()).unwrap();
    w.answer(
        &rid,
        sent["aid"].as_str().unwrap(),
        payload("permit", &req, "n1"),
    );
    silent(hook);
    w.ended(&rid, "off");
}

#[test]
fn a_question_is_not_its_to_hold() {
    let mut w = world("question");
    w.stdin["tool_name"] = json!("AskUserQuestion");
    silent(w.start(AWAY, 60));
    assert!(!w.dir_live().exists());
}

#[test]
fn an_agents_prompt_is_left_alone_while_you_are_at_the_pc() {
    let mut w = world("hiding-present");
    w.stdin["agent_id"] = json!("a1");
    silent(w.start(AT_THE_PC, 60));
    assert!(!w.dir_live().exists());
}

/// An agent's prompt with nobody there is pushed at once, which is what lets
/// these two see a push without its 20 s.
fn pushed(name: &str) -> (World, Child, String, Value, Value) {
    let mut w = world(name);
    w.stdin["agent_id"] = json!("a1");
    let hook = w.start(AWAY, 60);
    let (rid, req, sent) = w.wait_request(|r| r["pushedAt"].is_string());
    (w, hook, rid, req, sent)
}

fn alert_of(w: &World, rid: &str) -> Value {
    let v: Value = serde_json::from_str(&fs::read_to_string(w.paths.replies()).unwrap()).unwrap();
    v["alerts"]
        .as_object()
        .unwrap()
        .values()
        .find(|a| a["permit"]["rid"] == rid)
        .cloned()
        .unwrap()
}

/// The config's `push` block with one phone: RFC 8291 Appendix A's keys, so
/// nothing secret of anyone's.
fn push_block() -> Value {
    json!({"on": true,
        "key": {"value": "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw", "protected": false},
        "subs": [{"endpoint": "https://fcm.googleapis.com/fcm/send/it",
            "p256dh": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
            "auth": {"value": "BTBZMqHH6r4Tts7J_aSIgg", "protected": false},
            "name": "test phone"}]})
}

#[test]
fn a_push_that_the_pc_overtakes_replaces_the_browsers_notification() {
    let mut w = world("webpush");
    let mut cfg = config();
    cfg["push"] = push_block();
    fs::write(w.paths.config(), cfg.to_string()).unwrap();
    w.stdin["agent_id"] = json!("a1");
    let hook = w.start(AWAY, 60);
    let (rid, _, _) = w.wait_request(|r| r["pushedAt"].is_string());
    let alerted = w.captured("push").len();
    assert_eq!(alerted, 1, "{}", w.log());
    w.result_at_the_pc();
    silent(hook);
    w.ended(&rid, "pc");
    let push = w.captured("push");
    assert_eq!(push.len(), 2, "{}", w.log());
    assert!(!w.log().contains("fcm/send"), "no endpoint in a log");
}

#[test]
fn a_push_that_the_pc_overtakes_is_said_to_be_settled() {
    let (w, hook, rid, _, sent) = pushed("settled");
    let aid = sent["aid"].as_str().unwrap().to_string();
    assert!(!w.captured("ntfy").is_empty());
    assert!(
        !w.captured("spawn").is_empty(),
        "a watcher to read the answer"
    );
    assert_eq!(alert_of(&w, &rid)["permit"]["run"], "live");
    let before = w.captured("down").len();
    w.result_at_the_pc();
    silent(hook);
    w.ended(&rid, "pc");
    let down = w.captured("down");
    assert!(down.len() > before, "{}", w.log());
    assert!(down.iter().any(|d| d.contains(&aid)), "{down:?}");
    assert_eq!(alert_of(&w, &rid)["permit"]["state"], "pc");
}

#[test]
fn an_answer_after_the_push_is_told_to_the_page_whoever_gave_it() {
    let (w, hook, rid, req, sent) = pushed("phone");
    let aid = sent["aid"].as_str().unwrap().to_string();
    let before = w.captured("down").len();
    w.answer(&rid, &aid, payload("permit", &req, "n1"));
    let (code, out, _) = finish(hook);
    assert_eq!(code, 0);
    assert!(out.contains("\"allow\""), "{out}");
    w.ended(&rid, "allowed");
    // the Queue window seals for the same aid: the phone cannot know
    let down = w.captured("down");
    assert!(down.len() > before, "{}", w.log());
    assert!(down.iter().any(|d| d.contains(&aid)), "{down:?}");
}

// --- Codex and Copilot CLI (`--provider`), whose hook runs before their prompt ---

const CHAT: &str = "0199aaaa-1111-2222-3333-444455556666";

/// A [world] whose chat is `provider`'s: its transcript where that CLI keeps
/// it, the fake CLI's lock file for Copilot, and the stdin of its hook.
fn cli_world(name: &str, provider: &str) -> World {
    let mut w = world(name);
    let mut c = config();
    c["permit"]["chatsIn"] = json!([provider]);
    fs::write(w.paths.config(), c.to_string()).unwrap();
    let cwd = w.stdin["cwd"].clone();
    let input = json!({"command": "cargo build"});
    if provider == "codex" {
        let day = w.dir.join("codex").join("sessions").join("2026").join("12");
        fs::create_dir_all(&day).unwrap();
        let rollout = day.join(format!("rollout-2026-12-25T03-00-00-{CHAT}.jsonl"));
        fs::write(&rollout, "{}\n").unwrap();
        fs::write(
            w.dir.join("codex").join("session_index.jsonl"),
            format!("{{\"id\":\"{CHAT}\",\"thread_name\":\"the codex build\"}}\n"),
        )
        .unwrap();
        w.stdin = json!({"session_id": CHAT, "transcript_path": rollout, "cwd": cwd,
            "hook_event_name": "PermissionRequest", "permission_mode": "default",
            "turn_id": "t1", "tool_name": "Bash", "tool_input": input});
    } else {
        // the fake CLI again, under Copilot's name
        let exe = w.dir.join("copilot.exe");
        fs::copy(w.dir.join("claude.exe"), &exe).unwrap();
        let _ = w.claude.kill();
        let _ = w.claude.wait();
        w.claude = Command::new(&exe)
            .raw_arg("/c ping -n 120 127.0.0.1 >nul")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        let chat = w.dir.join("copilot").join("session-state").join(CHAT);
        fs::create_dir_all(&chat).unwrap();
        fs::write(chat.join(format!("inuse.{}.lock", w.claude.id())), "").unwrap();
        fs::write(chat.join("workspace.yaml"), "name: the copilot build\n").unwrap();
        w.stdin = json!({"hookName": "permissionRequest", "sessionId": CHAT,
            "timestamp": 1, "cwd": cwd, "toolName": "bash", "toolInput": input,
            "permissionSuggestions": []});
    }
    w
}

impl World {
    /// [World::start] with `--provider` and the CLIs' homes in the root.
    fn start_cli(&self, provider: &str, idle: u32, wait_secs: u32) -> Child {
        let seams = json!({"spawn": true, "capture": self.capture(), "idleSeconds": idle,
            "ntfyBase": "http://127.0.0.1:9"});
        let seams_file = self.dir.join("seams.json");
        fs::write(&seams_file, seams.to_string()).unwrap();
        let mut child = Command::new(BIN)
            .args(["permit-hook", "--root"])
            .arg(&self.dir)
            .args(["--provider", provider])
            .env("CLAUDE_CONFIG_DIR", self.dir.join("claude"))
            .env("CODEX_HOME", self.dir.join("codex"))
            .env("COPILOT_HOME", self.dir.join("copilot"))
            .env("CHATQ_ASK_WAIT_SECONDS", wait_secs.to_string())
            .env("CHATQ_ASK_STEP_MS", "50")
            .env("CHATQ_NATIVE_SEAMS", &seams_file)
            // the chatqd a watcher would be started from
            .env("CHATQ_CHATQD", BIN)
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
            .write_all(self.stdin.to_string().as_bytes())
            .unwrap();
        child
    }

    /// The pushed request of a CLI's chat: nobody at the PC, so it goes at once.
    fn pushed_cli(&self) -> (String, Value, Value) {
        self.wait_request(|r| r["state"] == "open" && r["pushedAt"].is_string())
    }
}

#[test]
fn a_codex_prompt_held_while_away_is_allowed_by_a_sealed_answer() {
    let w = cli_world("codex-allow", "codex");
    let hook = w.start_cli("codex", AWAY, 60);
    let (rid, req, sent) = w.pushed_cli();
    assert_eq!(req["provider"], "codex");
    assert_eq!(req["title"], "the codex build");
    assert_eq!(req["inputRaw"], "{\"command\":\"cargo build\"}");
    w.answer(
        &rid,
        sent["aid"].as_str().unwrap(),
        payload("permit", &req, "n1"),
    );
    let (code, out, err) = finish(hook);
    assert_eq!((code, err.as_str()), (0, ""));
    assert_eq!(
        out,
        r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#,
        "{}",
        w.log()
    );
    w.ended(&rid, "allowed");
}

#[test]
fn a_copilot_prompt_gets_copilots_own_line() {
    let w = cli_world("copilot-deny", "copilotcli");
    let hook = w.start_cli("copilotcli", AWAY, 60);
    let (rid, req, sent) = w.pushed_cli();
    assert_eq!(
        (req["provider"].as_str(), req["tool"].as_str()),
        (Some("copilotcli"), Some("Bash"))
    );
    assert_eq!(req["title"], "the copilot build");
    assert_eq!(req["cliPid"], w.claude.id());
    w.answer(
        &rid,
        sent["aid"].as_str().unwrap(),
        payload("refuse", &req, "n1"),
    );
    let (code, out, _) = finish(hook);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["behavior"], "deny", "{out}");
    assert!(v["message"].is_string() && v.get("hookSpecificOutput").is_none());
    w.ended(&rid, "refused");
}

#[test]
fn a_cli_prompt_is_left_alone_at_the_pc_and_when_not_switched_on() {
    let w = cli_world("codex-present", "codex");
    silent(w.start_cli("codex", AT_THE_PC, 60));
    assert!(!w.dir_live().exists(), "{}", w.log());
    // the switch names the other CLI, and a word chatq does not know
    silent(w.start_cli("copilotcli", AWAY, 60));
    silent(w.start_cli("gemini", AWAY, 60));
    let mut c = config();
    c["permit"]["chatsIn"] = json!(["copilotcli"]);
    fs::write(w.paths.config(), c.to_string()).unwrap();
    silent(w.start_cli("codex", AWAY, 60));
    assert!(!w.dir_live().exists(), "{}", w.log());
}

/// Codex runs its hook before its own reviewer: held, the reviewer waits too.
#[test]
fn a_codex_chat_with_its_own_reviewer_is_left_to_it() {
    let w = cli_world("codex-reviewer", "codex");
    let rollout = PathBuf::from(w.stdin["transcript_path"].as_str().unwrap());
    let turn = |who: &str| {
        json!({"timestamp": "2026-12-26T03:00:00.000Z", "type": "turn_context",
            "payload": {"turn_id": "t1", "approval_policy": "on-request", "approvals_reviewer": who}})
        .to_string()
    };
    // what a command printed is no turn of the chat's
    let printed = json!({"type": "response_item", "payload": {"output": turn("auto_review")}});
    fs::write(
        &rollout,
        format!("{}\n{}\n", turn("user"), turn("auto_review")),
    )
    .unwrap();
    silent(w.start_cli("codex", AWAY, 60));
    assert!(!w.dir_live().exists(), "{}", w.log());
    assert!(w.log().contains("own reviewer"), "{}", w.log());
    // back to the user, the last turn's word: held again
    fs::write(
        &rollout,
        format!("{}\n{}\n{printed}\n", turn("auto_review"), turn("user")),
    )
    .unwrap();
    let hook = w.start_cli("codex", AWAY, 2);
    let (rid, _, _) = w.pushed_cli();
    silent(hook);
    w.ended(&rid, "timeout");
}

#[test]
fn a_patch_whose_files_do_not_fit_the_card_is_not_offered() {
    let mut w = cli_world("codex-patch", "codex");
    let patch = |n: usize| {
        let files: String = (0..n)
            .map(|i| format!("*** Delete File: src/some/longer/folder/file-{i}.rs\n"))
            .collect();
        json!({"command": format!("*** Begin Patch\n{files}*** End Patch")})
    };
    w.stdin["tool_name"] = json!("apply_patch");
    w.stdin["tool_input"] = patch(20);
    silent(w.start_cli("codex", AWAY, 60));
    assert!(!w.dir_live().exists(), "{}", w.log());
    assert!(w.log().contains("too long for the card"), "{}", w.log());
    w.stdin["tool_input"] = patch(2);
    let hook = w.start_cli("codex", AWAY, 2);
    let (rid, _, _) = w.pushed_cli();
    silent(hook);
    w.ended(&rid, "timeout");
}

/// The first input lets it go, and before an answer that waits is looked at.
#[test]
fn input_at_the_pc_lets_a_cli_prompt_go() {
    let w = cli_world("codex-back", "codex");
    let mut c = config();
    c["quietMinutes"] = json!(0.01);
    c["permit"]["chatsIn"] = json!(["codex"]);
    fs::write(w.paths.config(), c.to_string()).unwrap();
    // idle 1 s: away for 0.6 s, and input once a second has passed
    let hook = w.start_cli("codex", 1, 60);
    silent(hook);
    let req = fs::read_dir(w.dir_live())
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().ends_with(".req.json"))
        .unwrap();
    let req: Value = serde_json::from_str(&fs::read_to_string(req.path()).unwrap()).unwrap();
    assert_eq!(req["state"], "back", "{}", w.log());
    assert_eq!(req["inputRaw"], "");
}

#[test]
fn a_copilot_that_is_gone_ends_it() {
    let mut w = cli_world("copilot-gone", "copilotcli");
    let hook = w.start_cli("copilotcli", AWAY, 60);
    let (rid, _, _) = w.pushed_cli();
    w.claude.kill().unwrap();
    w.claude.wait().unwrap();
    silent(hook);
    w.ended(&rid, "gone");
}

/// The line chatq writes into Codex's hooks.json (its Codex entry) reaches the
/// hook through cmd and through Windows PowerShell, stdin and stdout with it.
#[test]
fn the_codex_command_runs_under_cmd_and_powershell() {
    let w = cli_world("codex shell", "codex");
    let line = format!(
        "cmd.exe /d /c call \"{}\" permit-hook --root \"{}\" --provider codex",
        BIN.replace('/', "\\"),
        w.dir.to_string_lossy().replace('/', "\\")
    );
    let shells: [(&str, &[&str]); 2] = [
        ("cmd.exe", &["/C"]),
        (
            "powershell.exe",
            &["-NoProfile", "-NonInteractive", "-Command"],
        ),
    ];
    for (shell, args) in shells {
        let mut c = Command::new(shell);
        c.args(args);
        if shell == "cmd.exe" {
            c.raw_arg(&line);
        } else {
            c.arg(&line);
        }
        let mut child = c
            .env("CLAUDE_CONFIG_DIR", w.dir.join("claude"))
            .env("CODEX_HOME", w.dir.join("codex"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .unwrap();
        // a tool chatq does not know: it ends at once and says why in the log
        let mut stdin = w.stdin.clone();
        stdin["tool_name"] = json!(format!("from_{}", &shell[..3]));
        stdin["tool_input"] = json!({});
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.to_string().as_bytes())
            .unwrap();
        silent(child);
    }
    let log = w.log();
    assert_eq!(
        log.matches("a tool chatq does not know: the prompt alone")
            .count(),
        2,
        "{log}"
    );
}
