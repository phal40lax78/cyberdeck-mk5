//! `chatq-cli shell-start` through the built exe: what it starts, and the
//! blown fuse's one alert, caught in a folder by chatqd's alert capture. A
//! scratch root under the test guard: nothing is started and nothing is sent.

use std::path::{Path, PathBuf};
use std::process::Command;

fn write(base: &Path, rel: &str, text: &str) {
    let p = base.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn base(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("chatq-shell-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    // a server nothing listens on: the capture below is what takes the alert,
    // and were it ever missed no message would leave this PC
    write(
        &base,
        "root/data/config.json",
        r#"{"overlay":{"autoStart":false},"ntfy":{"server":"http://127.0.0.1:9","topic":{"value":"test-topic","protected":false}}}"#,
    );
    base
}

/// One shell's start; what data/spawned.txt then holds.
fn start(base: &Path) -> String {
    let seams = base.join("seams.json");
    std::fs::write(
        &seams,
        serde_json::json!({ "capture": base.join("alerts"), "ntfyBase": "http://127.0.0.1:9" })
            .to_string(),
    )
    .unwrap();
    let got = Command::new(env!("CARGO_BIN_EXE_chatq-cli"))
        .args(["shell-start", "--root"])
        .arg(base.join("root"))
        .env("CHATQ_CLI_TEST_ROOT", base)
        .env("CHATQ_NATIVE_SEAMS", &seams)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&got.stderr);
    assert!(got.status.success() && got.stdout.is_empty(), "{err}");
    std::fs::read_to_string(base.join("root/data/spawned.txt")).unwrap_or_default()
}

fn count(dir: &Path) -> usize {
    std::fs::read_dir(dir).map(|d| d.count()).unwrap_or(0)
}

const QUEUED: &str = r#"{"id":"j1","seq":1,"state":"queued","title":"t","createdAt":"2026-10-14T08:00:00.0000000Z"}"#;

#[test]
fn a_watcher_is_started_for_queued_and_owed_work_alone() {
    let base = base("work");
    assert_eq!(start(&base), "", "nothing to do");
    write(&base, "root/data/queue/j1.json", QUEUED);
    assert_eq!(start(&base), "watcher \n");
    let done = QUEUED.replace("\"queued\"", "\"done\"");
    write(&base, "root/data/queue/j1.json", &done);
    write(
        &base,
        "root/data/native/repeat-j1.json",
        r#"{"id":"j1","why":"finished","next":""}"#,
    );
    assert_eq!(start(&base), "watcher \nwatcher \n");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_blown_fuse_starts_nothing_and_alerts_once() {
    let base = base("fuse");
    // the capture folder is the harness's to make
    std::fs::create_dir_all(base.join("alerts")).unwrap();
    write(&base, "root/data/queue/j1.json", QUEUED);
    let version = env!("CARGO_PKG_VERSION");
    let now = chrono::Utc::now().to_rfc3339();
    let strike = serde_json::json!({"at": now, "why": "crash", "pid": 1});
    write(
        &base,
        "root/data/native/fuse.json",
        &serde_json::json!({"version": version, "strikes": [strike, strike, strike], "alerted": false})
            .to_string(),
    );
    assert_eq!(start(&base), "", "no watcher");
    let sent = count(&base.join("alerts"));
    assert!(sent > 0, "the alert went");
    let fuse = std::fs::read_to_string(base.join("root/data/native/fuse.json")).unwrap();
    assert!(fuse.replace(' ', "").contains("\"alerted\":true"), "{fuse}");
    assert_eq!(start(&base), "");
    assert_eq!(count(&base.join("alerts")), sent, "said once");
    let _ = std::fs::remove_dir_all(&base);
}
