//! `chatqrun -Foreground` through the built exe, on a scratch root with
//! nothing queued and every home scratch: held off by another watcher's lock,
//! else the loop run in the exe's own process, its log lines said.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// The exe, stopped by this test where it is still there after a minute.
fn run(base: &Path) -> Output {
    let text = |p: &str| base.join(p).to_string_lossy().into_owned();
    let request = serde_json::json!({
        "v": 1, "cmd": "chatqrun", "args": {"Foreground": true},
        "cwd": text("root"), "root": text("root"), "claude": text("claude"),
        "loader": env!("CARGO_PKG_VERSION"), "ps": "core",
    });
    let mut exe = Command::new(env!("CARGO_BIN_EXE_chatq-cli"));
    exe.args(["--req", &URL_SAFE_NO_PAD.encode(request.to_string())])
        .env("CHATQ_CLI_TEST_ROOT", base)
        .env("CLAUDE_CONFIG_DIR", base.join("claude"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for home in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "CODEX_HOME",
        "COPILOT_HOME",
        "GEMINI_CLI_HOME",
    ] {
        exe.env(home, base.join("home"));
    }
    let mut child = exe.spawn().unwrap();
    let until = Instant::now() + Duration::from_secs(60);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > until {
            child.kill().unwrap();
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn foreground_takes_the_watchers_lock() {
    let base = std::env::temp_dir().join(format!("chatq-watch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let data = base.join("root").join("data");
    std::fs::create_dir_all(&data).unwrap();

    let held = chatq_core::fsx::try_lock(&data.join("watcher.lock")).unwrap();
    let got = run(&base);
    let said = String::from_utf8_lossy(&got.stdout);
    assert_eq!(got.status.code(), Some(1), "{said}");
    assert!(said.contains("a watcher is already running"), "{said}");
    // nothing of the holder's touched
    for name in ["native/last.json", "stop", "restart", "state.json"] {
        assert!(!data.join(name).exists(), "{name} written");
    }
    drop(held);

    let got = run(&base);
    let said = String::from_utf8_lossy(&got.stdout);
    let err = String::from_utf8_lossy(&got.stderr);
    assert_eq!(got.status.code(), Some(0), "{said}{err}");
    assert!(said.contains("stopped"), "{said}{err}");
    assert!(!data.join("watcher.pid").exists());
    // the lock is let go
    drop(chatq_core::fsx::try_lock(&data.join("watcher.lock")).unwrap());
    let _ = std::fs::remove_dir_all(&base);
}

/// The words the loop starts its own program with, which here is this exe.
#[test]
fn a_live_runs_words_are_the_watchers() {
    let dir = std::env::temp_dir().join(format!("chatq-live-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let msg = dir.join("j1.json");
    std::fs::write(&msg, r#"{"the":"answer"}"#).unwrap();
    let exe = |word: &str| {
        Command::new(env!("CARGO_BIN_EXE_chatq-cli"))
            .arg(word)
            .env("CHATQ_LIVE_MSG", &msg)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    let got = exe("live-hook");
    assert_eq!(got.status.code(), Some(0));
    let said = String::from_utf8_lossy(&got.stdout);
    assert_eq!(said.trim(), r#"{"the":"answer"}"#);
    // no arguments: the watcher's own usage code, with nothing of a request said
    let got = exe("live-run");
    assert_eq!(got.status.code(), Some(64));
    assert!(got.stdout.is_empty());
    assert_eq!(exe("offer-run").status.code(), Some(64));
    let _ = std::fs::remove_dir_all(&dir);
}
