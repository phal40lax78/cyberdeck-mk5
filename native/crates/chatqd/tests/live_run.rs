//! `chatqd live-run` and `chatqd live-hook` as processes: the streams, the
//! exit codes and the message's file. fake-cli stands in for the relay's
//! `claude`; the chat is this test's own process. Throwaway roots under
//! native/target/test-data (never %TEMP%).

use chatq_core::livesend::body;
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// CHATQD_TEST_BIN, when set at build time, runs these tests against another
/// build of the watcher: the one Windows exe under the name chatqd.exe.
const BIN: &str = match option_env!("CHATQD_TEST_BIN") {
    Some(b) => b,
    None => env!("CARGO_BIN_EXE_chatqd"),
};
const SID: &str = "11111111-2222-4333-8444-555555555555";

fn root(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data")
        .join(format!("chatqd-live-it-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    std::path::absolute(dir).unwrap()
}

fn chatqd(args: &[String], msg: &Path) -> Command {
    let mut c = Command::new(BIN);
    c.args(args)
        .env("CHATQ_LIVE_MSG", msg)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// `cargo test --workspace` has built it beside chatqd.
fn fake_cli() -> PathBuf {
    Path::new(env!("CARGO_BIN_EXE_chatqd"))
        .with_file_name(format!("fake-cli{}", std::env::consts::EXE_SUFFIX))
}

/// `live-run` of the prompt "do it", its relay playing `script`; `landed` is
/// added to the transcript once the relay has read its stdin.
fn live_run(dir: &Path, script: &str, landed: &str) -> Output {
    let pid = std::process::id();
    let entry = json!({"pid": pid, "sessionId": SID, "status": "busy", "name": "the chat",
        "messagingSocketPath": "p"});
    fs::write(dir.join(format!("{pid}.json")), entry.to_string()).unwrap();
    let chat = dir.join("chat.jsonl");
    fs::write(&chat, "").unwrap();
    fs::write(dir.join("script.txt"), script).unwrap();
    let s = |p: &Path| p.to_string_lossy().into_owned();
    let args: Vec<String> = [
        "live-run",
        "--sessions",
        &s(dir),
        "--session",
        SID,
        "--pid",
        &pid.to_string(),
        "--transcript",
        &s(&chat),
        "--settings",
        "set.json",
        "--claude",
        &s(&fake_cli()),
    ]
    .map(String::from)
    .into();
    let rec = dir.join("rec");
    let mut child = chatqd(&args, &dir.join("j1.json"))
        .env("FAKE_SCRIPT", dir.join("script.txt"))
        .env("FAKE_RECORD", &rec)
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"do it").unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while fs::read(rec.join("stdin.bin")).map_or(0, |b| b.len()) == 0 {
        assert!(std::time::Instant::now() < until, "the relay never started");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // the hook would have this to give
    let msg: Value = serde_json::from_slice(&fs::read(dir.join("j1.json")).unwrap()).unwrap();
    let input = &msg["hookSpecificOutput"]["updatedInput"];
    assert_eq!(
        (&input["to"], &input["message"]),
        (&json!("the chat"), &json!(body("do it")))
    );
    let mut f = OpenOptions::new().append(true).open(&chat).unwrap();
    f.write_all(landed.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

const USED: &str = r#"{"type":"assistant","message":{"content":[{"type":"tool_use"}]}}"#;

fn answered(result: &str) -> String {
    let said = format!(
        r#"{{"type":"user","message":{{"content":[{{"type":"tool_result"}}]}},"tool_use_result":{result}}}"#
    );
    format!("wait-stdin\nout-text {USED}\\n\nsleep 1000\nout-text {said}\\n\n")
}

#[test]
fn the_turn_comes_back_as_claudes_stream() {
    let dir = root("ok");
    let peer = json!({"type": "user", "origin": {"kind": "peer", "body": body("do it")}});
    let reply = json!({"type": "assistant", "message": {"stop_reason": "end_turn",
        "content": [{"type": "text", "text": "done so"}]}});
    let landed = format!("{peer}\n{reply}\n");
    let out = live_run(&dir, &answered(r#"{"success":true}"#), &landed);
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "{text}");
    let last: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    assert_eq!(
        (&last["type"], &last["result"]),
        (&json!("result"), &json!("done so"))
    );
    assert!(!dir.join("j1.json").exists(), "the prompt's file is gone");
}

#[test]
fn a_send_refused_is_80_and_says_why() {
    let dir = root("refused");
    let out = live_run(
        &dir,
        &answered(r#"{"success":false,"message":"No agent named x"}"#),
        "",
    );
    assert_eq!(out.status.code(), Some(80));
    assert_eq!(
        String::from_utf8(out.stderr).unwrap().trim(),
        "No agent named x"
    );
    assert!(out.stdout.is_empty());
}

#[test]
fn the_hook_gives_the_prompt_once() {
    let dir = root("hook");
    let msg = dir.join("j1.json");
    fs::write(&msg, r#"{"the":"answer"}"#).unwrap();
    let hook = || {
        let out = chatqd(&["live-hook".into()], &msg).output().unwrap();
        assert_eq!(out.status.code(), Some(0));
        String::from_utf8(out.stdout).unwrap()
    };
    assert_eq!(hook().trim(), r#"{"the":"answer"}"#);
    assert!(hook().contains(r#""permissionDecision":"deny""#));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "nothing is left");
}
