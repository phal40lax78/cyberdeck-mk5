//! `chatqd offer-run` and `chatqd offer-hook` as processes: a prompt left by the
//! one, taken by the other, and the turn that comes back. The chat is this
//! test. Throwaway roots under native/target/test-data (never %TEMP%).
#![cfg(windows)]

use chatq_core::paths::Paths;
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = match option_env!("CHATQD_TEST_BIN") {
    Some(b) => b,
    None => env!("CARGO_BIN_EXE_chatqd"),
};
const ID: &str = "6f708192-6666-4f66-8f66-ffffffffff06";

struct Chat {
    root: PathBuf,
    transcript: PathBuf,
    lock: PathBuf,
}

impl Chat {
    /// A chat at work.
    fn new(name: &str) -> Chat {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("chatqd-hook-it-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let root = std::path::absolute(dir).unwrap();
        let chat = Chat {
            transcript: root.join("transcript.jsonl"),
            lock: root.join("chat.lock"),
            root,
        };
        chat.step(&json!({"type": "GENERIC", "status": "RUNNING"}));
        chat
    }

    fn step(&self, step: &Value) {
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.transcript)
            .unwrap();
        f.write_all(format!("{step}\n").as_bytes()).unwrap();
    }

    fn held(&self) -> File {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(0)
            .open(&self.lock)
            .unwrap()
    }

    fn offer(&self) -> PathBuf {
        Paths::new(&self.root.to_string_lossy()).live_offer("antigravity", ID)
    }

    /// `offer-run` of the prompt "do it", back once its offer is there.
    fn run(&self) -> Child {
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let args = [
            "offer-run",
            "--tool",
            "antigravity",
            "--offer",
            &s(&self.offer()),
            "--id",
            ID,
            "--transcript",
            &s(&self.transcript),
            "--open",
            &s(&self.lock),
        ];
        let child = start(&args, b"do it");
        let until = Instant::now() + Duration::from_secs(60);
        while !self.offer().exists() {
            assert!(Instant::now() < until, "no offer was made");
            std::thread::sleep(Duration::from_millis(50));
        }
        child
    }

    fn hook(&self, id: &str) -> Value {
        let root = self.root.to_string_lossy();
        let input = json!({"conversationId": id, "hookEventName": "PreInvocation"}).to_string();
        hook("antigravity", &root, &input)
    }
}

fn hook(tool: &str, root: &str, input: &str) -> Value {
    let args = ["offer-hook", "--tool", tool, "--root", root];
    let out = start(&args, input.as_bytes()).wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn start(args: &[&str], stdin: &[u8]) -> Child {
    let mut child = Command::new(BIN)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000)
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin).unwrap();
    child
}

fn end(child: Child) -> (Option<i32>, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = child.wait_with_output().unwrap();
    (
        status.code(),
        String::from_utf8(stdout).unwrap(),
        String::from_utf8(stderr).unwrap().trim().to_string(),
    )
}

#[test]
fn the_hook_gives_the_prompt_once_and_the_turn_comes_back() {
    let chat = Chat::new("ok");
    let _lock = chat.held();
    let run = chat.run();
    assert_eq!(chat.hook("another-chat"), json!({}), "not its chat's");
    assert_eq!(
        chat.hook(ID),
        json!({"injectSteps": [{"userMessage": "do it"}]})
    );
    assert_eq!(chat.hook(ID), json!({}), "once");
    chat.step(&json!({"type": "USER_INPUT", "status": "DONE",
        "content": "<USER_REQUEST>\ndo it\n</USER_REQUEST>"}));
    chat.step(&json!({"type": "PLANNER_RESPONSE", "status": "DONE", "content": "did it"}));
    let (code, out, why) = end(run);
    assert_eq!(code, Some(0), "{why}");
    let last: Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
    assert_eq!(last["result"]["response"], "did it");
}

#[test]
fn a_chat_closed_first_gets_nothing_and_a_dead_runs_offer_is_not_taken() {
    let chat = Chat::new("closed");
    let lock = chat.held();
    let run = chat.run();
    drop(lock);
    let (code, _, why) = end(run);
    assert_eq!(
        (code, why.as_str()),
        (Some(80), "the chat was closed first")
    );
    assert!(!chat.offer().exists());

    let _lock = chat.held();
    let mut run = chat.run();
    run.kill().unwrap();
    run.wait().unwrap();
    assert!(chat.offer().exists());
    assert_eq!(chat.hook(ID), json!({}));
    assert!(!chat.offer().exists());
}

#[test]
fn a_wrong_command_line_is_64() {
    for args in [
        &["offer-run"][..],
        &["offer-hook"],
        &["offer-hook", "--tool", "claude", "--root", "y"],
    ] {
        assert_eq!(end(start(args, b"")).0, Some(64), "{args:?}");
    }
}

/// Codex holds its rollout open for writing, and its hook is given the chat's
/// id in its subagents' calls too.
#[test]
fn a_codex_chat_takes_the_prompt_in_its_own_words_and_its_subagents_do_not() {
    let chat = Chat::new("codex");
    let now = || chrono::Utc::now().to_rfc3339();
    let event = |p: Value| json!({"timestamp": now(), "type": "event_msg", "payload": p});
    let said = |p: Value| json!({"timestamp": now(), "type": "response_item", "payload": p});
    let mut rollout = OpenOptions::new()
        .append(true)
        .share_mode(1)
        .open(&chat.transcript)
        .unwrap();
    let mut step = |s: Value| rollout.write_all(format!("{s}\n").as_bytes()).unwrap();
    step(event(json!({"type": "task_started", "turn_id": "t"})));
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let root = s(&chat.root);
    let offer = Paths::new(&root).live_offer("codex", ID);
    let t = s(&chat.transcript);
    let args = [
        "offer-run",
        "--tool",
        "codex",
        "--offer",
        &s(&offer),
        "--id",
        ID,
        "--transcript",
        &t,
        "--open",
        &t,
    ];
    let run = start(&args, b"do it");
    let until = Instant::now() + Duration::from_secs(60);
    while !offer.exists() {
        assert!(Instant::now() < until, "no offer was made");
        std::thread::sleep(Duration::from_millis(50));
    }
    let sub = json!({"session_id": ID, "agent_id": "a"}).to_string();
    assert_eq!(hook("codex", &root, &sub), json!({}));
    let own = json!({"session_id": ID, "hook_event_name": "PostToolUse"}).to_string();
    let given = hook("codex", &root, &own);
    let given = given["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(given.ends_with("do it"), "{given}");
    step(said(json!({"type": "message", "role": "developer",
        "content": [{"type": "input_text", "text": given}]})));
    step(said(json!({"type": "message", "role": "assistant",
        "content": [{"type": "output_text", "text": "did it"}]})));
    step(event(
        json!({"type": "task_complete", "turn_id": "t", "last_agent_message": "did it"}),
    ));
    let (code, out, why) = end(run);
    assert_eq!(code, Some(0), "{why}");
    assert!(out.contains("did it"), "{out}");
    assert!(
        out.trim_end().ends_with(r#"{"type":"turn.completed"}"#),
        "{out}"
    );
}
