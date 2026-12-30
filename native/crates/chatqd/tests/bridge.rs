//! `chatqd hub-run` and `chatqd sidebar-run` through the built exe: a hub on
//! loopback and a codex that is a script, both this test's own.
#![cfg(windows)]

use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

const BIN: &str = env!("CARGO_BIN_EXE_chatqd");

fn root(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data")
        .join(format!("chatqd-bridge-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("data")).unwrap();
    fs::create_dir_all(dir.join("home")).unwrap();
    dir
}

/// chatqd with `args`, `input` on its stdin, every home the case's own.
fn chatqd(dir: &Path, args: &[&str], input: &str) -> Output {
    let seams = dir.join("seams.json");
    fs::write(&seams, r#"{"agyHubPollSec":0.05,"agyHubStartSec":10}"#).unwrap();
    let mut child = Command::new(BIN)
        .args(args)
        .env("CHATQ_NATIVE_SEAMS", &seams)
        .env("USERPROFILE", dir.join("home"))
        .env("HOME", dir.join("home"))
        .env("CODEX_HOME", dir.join("codex"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

/// Each call's method, token and body.
type Calls = Arc<Mutex<Vec<(String, String, Value)>>>;

/// A hub that gives `answers` in turn: its port, and the calls it takes.
fn hub(answers: Vec<Value>) -> (u16, Calls) {
    let at = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = at.local_addr().unwrap().port();
    let calls = Calls::default();
    let seen = calls.clone();
    std::thread::spawn(move || {
        for answer in answers {
            let Ok((mut s, _)) = at.accept() else { return };
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut first = String::new();
            r.read_line(&mut first).unwrap();
            let (mut token, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                let Some((name, value)) = line.trim().split_once(':') else {
                    break;
                };
                if name.eq_ignore_ascii_case("x-codeium-csrf-token") {
                    token = value.trim().to_string();
                }
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; length];
            r.read_exact(&mut body).unwrap();
            let method = first.split(['/', ' ']).rev().nth(2).unwrap_or_default();
            seen.lock().unwrap().push((
                method.to_string(),
                token,
                serde_json::from_slice(&body).unwrap(),
            ));
            let text = answer.to_string();
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                text.len()
            );
        }
    });
    (port, calls)
}

/// Every file under `dir`, read as text.
fn all_text(dir: &Path) -> String {
    let mut all = String::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            all += &all_text(&p);
        } else {
            all += &String::from_utf8_lossy(&fs::read(p).unwrap());
        }
    }
    all
}

#[test]
fn a_hub_run_and_its_cancel_carry_the_token_and_keep_it_to_the_header() {
    const TOKEN: &str = "tok-5ec4e7-never-written";
    let dir = root("hub");
    let idle = json!({"trajectory": {"steps": []}, "status": "CASCADE_RUN_STATUS_IDLE"});
    let done = json!({"trajectory": {"steps": [
        {"type": "CORTEX_STEP_TYPE_USER_INPUT"},
        {"type": "CORTEX_STEP_TYPE_PLANNER_RESPONSE", "plannerResponse": {"response": "done it"}}
    ]}, "status": "CASCADE_RUN_STATUS_IDLE"});
    let (port, calls) = hub(vec![idle, json!({}), done, json!({})]);
    let agy = dir.join("agy");
    fs::create_dir_all(agy.join("daemon")).unwrap();
    let file = json!({"subclientType": "hub", "pid": std::process::id(),
        "httpPort": port, "csrfToken": TOKEN});
    fs::write(agy.join("daemon").join("hub_1.json"), file.to_string()).unwrap();
    let (root, home, port) = (
        dir.to_str().unwrap(),
        agy.to_str().unwrap(),
        port.to_string(),
    );
    let mut args = vec![
        "hub-run", "--root", root, "--home", home, "--port", &port, "--id", "c1",
    ];

    let run = chatqd(&dir, &args, "Fix the build.");
    assert_eq!(run.status.code(), Some(0), "{run:?}");
    let out = String::from_utf8_lossy(&run.stdout).into_owned();
    assert!(
        out.contains("\"SUCCESS\"") && out.contains("done it"),
        "{out}"
    );

    // the note of the send is there: the cancel ends the turn
    let note = dir.join("data").join("agy-hub-sent");
    fs::create_dir_all(&note).unwrap();
    fs::write(note.join("c1"), "").unwrap();
    args.push("--cancel");
    let cancel = chatqd(&dir, &args, "");
    assert_eq!(cancel.status.code(), Some(0), "{cancel:?}");

    let calls = calls.lock().unwrap();
    let methods: Vec<&str> = calls.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(
        methods,
        [
            "GetCascadeTrajectory",
            "SendUserCascadeMessage",
            "GetCascadeTrajectory",
            "CancelCascadeInvocation"
        ]
    );
    assert!(calls.iter().all(|c| c.1 == TOKEN), "{methods:?}");
    for said in [&run, &cancel] {
        let text = [&said.stdout[..], &said.stderr[..]].concat();
        assert!(!String::from_utf8_lossy(&text).contains(TOKEN));
    }
    assert!(!all_text(&dir.join("data")).contains(TOKEN));
}

/// An agy in a terminal: found by who holds the chat's lock, and named so in
/// what goes wrong. Before the prompt is handed over that is 80, after it 1.
#[test]
fn a_terminal_chats_run_is_its_own_agys_and_says_whether_the_prompt_went() {
    let dir = root("terminal");
    let agy = dir.join("antigravity-cli");
    fs::create_dir_all(agy.join("daemon")).unwrap();
    fs::create_dir_all(agy.join("presence")).unwrap();
    let idle = json!({"trajectory": {"steps": []}, "status": "CASCADE_RUN_STATUS_IDLE"});
    let done = json!({"trajectory": {"steps": [
        {"type": "CORTEX_STEP_TYPE_USER_INPUT"},
        {"type": "CORTEX_STEP_TYPE_PLANNER_RESPONSE", "plannerResponse": {"response": "done it"}}
    ]}, "status": "CASCADE_RUN_STATUS_IDLE"});
    // the last one hangs up on the send
    let (port, calls) = hub(vec![idle.clone(), json!({}), done, idle]);
    let mut session = Command::new("ping")
        .args(["-n", "60", "127.0.0.1"])
        .stdin(fs::File::create(agy.join("presence").join("c1.lock")).unwrap())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let file = json!({"subclientType": "cli", "pid": session.id(),
        "httpPort": port, "csrfToken": "tok"});
    let named = agy.join("daemon").join("cli_1.json");
    fs::write(&named, file.to_string()).unwrap();
    // agy writes it once its server listens; written this soon after the
    // start, a file's coarser clock can put it before its process
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(1);
    let named = fs::OpenOptions::new().write(true).open(named).unwrap();
    named.set_modified(later).unwrap();
    drop(named);
    let (root, home, port) = (
        dir.to_str().unwrap(),
        agy.to_str().unwrap(),
        port.to_string(),
    );
    let run = || {
        let args = [
            "hub-run", "--root", root, "--home", home, "--port", &port, "--id", "c1",
        ];
        let o = chatqd(&dir, &args, "Fix the build.");
        (
            o.status.code(),
            String::from_utf8(o.stdout).unwrap(),
            String::from_utf8(o.stderr).unwrap(),
        )
    };
    let went = run();
    let lost = run();
    let _ = session.kill();
    let _ = session.wait();
    let closed = run();

    assert_eq!(went.0, Some(0), "{went:?}");
    assert!(went.1.contains("done it"), "{went:?}");
    assert_eq!(lost.0, Some(1), "it may have gone in: {lost:?}");
    assert!(lost.1.contains("the Antigravity session"), "{lost:?}");
    assert_eq!(
        (closed.0, closed.2.trim()),
        (
            Some(80),
            "the Antigravity session closed before the prompt was sent"
        )
    );
    let calls = calls.lock().unwrap();
    assert_eq!(calls.len(), 4, "{calls:?}");
}

#[test]
fn a_sidebar_run_the_sidebar_let_go_gives_codex_the_prompt_on_stdin() {
    let dir = root("sidebar");
    let sessions = dir.join("codex").join("sessions");
    fs::create_dir_all(&sessions).unwrap();
    // a turn at work, in a rollout nothing holds open: not waited for
    let rollout = sessions.join("rollout.jsonl");
    let started = json!({"timestamp": chrono::Utc::now().to_rfc3339(), "type": "event_msg",
        "payload": {"type": "task_started", "turn_id": "t0"}});
    fs::write(&rollout, format!("{started}\n")).unwrap();
    let codex = dir.join("codex.cmd");
    fs::write(
        &codex,
        "@echo off\r\nfindstr \"^\" > \"%~dp0got.txt\"\r\ntype \"%~dp0got.txt\"\r\nexit /b 3\r\n",
    )
    .unwrap();
    let prompt = "{\"a line\": \"with 'quotes' and  two spaces\"}\nand a second\n";
    let run = chatqd(
        &dir,
        &[
            "sidebar-run",
            "--root",
            dir.to_str().unwrap(),
            "--thread",
            "t",
            "--rollout",
            rollout.to_str().unwrap(),
            "--msg-id",
            "m1",
            "--exe",
            codex.to_str().unwrap(),
            // "exec resume t -"
            "--arg-line",
            "ZXhlYyByZXN1bWUgdCAt",
        ],
        prompt,
    );
    assert_eq!(run.status.code(), Some(3), "{run:?}");
    let got = fs::read_to_string(dir.join("got.txt")).unwrap();
    assert_eq!(got.replace('\r', ""), prompt);
    let out = String::from_utf8_lossy(&run.stdout).replace('\r', "");
    assert!(out.contains("\"headless\""), "{out}");
    assert!(out.ends_with(prompt), "{out}");
}
