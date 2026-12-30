//! `chatqd outbox`: the outbox's alerts sent to the capture seam, the toast
//! only, so no service is reached; and what it leaves in the outbox, with no
//! other sender started.

use chatq_core::fsx;
use chatq_core::paths::Paths;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime};

struct Rig {
    paths: Paths,
    capture: PathBuf,
    seams: PathBuf,
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/chatqd-outbox-cli")
}

fn rig(name: &str, config: &str) -> Rig {
    let dir = data_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    let capture = dir.join("capture");
    fs::create_dir_all(&capture).unwrap();
    let paths = Paths::new(&dir.to_string_lossy());
    fs::create_dir_all(paths.outbox_dir()).unwrap();
    fs::write(paths.config(), config).unwrap();
    let ver = env!("CARGO_PKG_VERSION");
    fs::write(paths.loader(), format!("$script:ChatVersion = '{ver}'\r\n")).unwrap();
    let seams = dir.join("seams.json");
    // idle for long: whoever sits at this PC holds no phone alert back
    let body = json!({"capture": capture, "spawn": true, "idleSeconds": 99999});
    fs::write(&seams, body.to_string()).unwrap();
    Rig {
        paths,
        capture,
        seams,
    }
}

impl Rig {
    /// An alert's file, written `ago` seconds before now.
    fn put(&self, name: &str, body: &str, ago: u64) {
        let path = self.paths.outbox_dir().join(name);
        fs::write(&path, body).unwrap();
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(ago))
            .unwrap();
    }

    fn run(&self) {
        let st = Command::new(env!("CARGO_BIN_EXE_chatqd"))
            .args(["outbox", "--root", &self.paths.root])
            .env("CHATQ_NATIVE_SEAMS", &self.seams)
            // the chatqd a watcher would be started from
            .env("CHATQ_CHATQD", env!("CARGO_BIN_EXE_chatqd"))
            .status()
            .unwrap();
        assert!(st.success(), "{st}");
    }

    fn records(&self, kind: &str) -> Vec<Value> {
        (1..)
            .map_while(|n| fs::read_to_string(self.capture.join(format!("{kind}-{n}.json"))).ok())
            .map(|t| serde_json::from_str(&t).unwrap())
            .collect()
    }

    fn left(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(self.paths.outbox_dir())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    fn log(&self, name: &str) -> String {
        fs::read_to_string(self.paths.log_dir().join(name)).unwrap_or_default()
    }
}

const ALERT: &str = r#"{"event":"done","text":"it is done","priority":1}"#;

#[test]
fn an_alert_is_sent_deleted_and_logged() {
    let r = rig("sent", "{}");
    r.put("a.json", ALERT, 0);
    r.run();
    assert_eq!(r.left(), Vec::<String>::new());
    assert_eq!(r.records("toast").len(), 1, "{}", r.log("outbox.log"));
    assert!(
        r.log("outbox.log").contains("a.json: done "),
        "{}",
        r.log("outbox.log")
    );
    assert!(r.records("spawn").is_empty());
}

#[test]
fn a_second_sender_leaves_at_once() {
    let r = rig("second", "{}");
    r.put("a.json", ALERT, 0);
    let _held = fsx::try_lock(&r.paths.outbox_lock()).unwrap();
    r.run();
    assert_eq!(r.left(), ["a.json"]);
    assert!(r.records("toast").is_empty());
}

/// A lone surrogate is used with U+FFFD in its place, in config.json or in an
/// alert's file; a file that will not send holds back none after it, and its
/// line in a log holds none of it.
#[test]
fn a_damaged_file_holds_back_no_other() {
    for (name, config, body, sent, left) in [
        ("config", r#"{"x":"\ud800"}"#, ALERT, 2, &[][..]),
        ("file", "{}", r#"{"event":"done","text":"\ud800"}"#, 2, &[]),
        (
            "priority",
            "{}",
            r#"{"event":"done","text":"a","priority":"hush"}"#,
            1,
            &["a.json"],
        ),
        ("garbled", "{}", "{ hush", 1, &[]),
    ] {
        let r = rig(name, config);
        r.put("a.json", body, 60);
        r.put("b.json", ALERT, 0);
        r.run();
        assert_eq!(r.left(), left, "{name}");
        assert_eq!(r.records("toast").len(), sent, "{name}");
        let logs = r.log("outbox.log") + &r.log("chatqd.log");
        assert!(!logs.contains("hush"), "{name}: {logs}");
    }
}

/// A config.json of no use keeps every alert, and watcher.log says so.
#[test]
fn an_unusable_config_keeps_the_alerts_and_says_so() {
    let r = rig("broken", "{ broken");
    r.put("a.json", ALERT, 0);
    r.run();
    assert_eq!(r.left(), ["a.json"]);
    assert!(r.records("toast").is_empty());
    assert!(r.records("spawn").is_empty());
    let said = r.log("watcher.log");
    assert!(said.contains("config.json cannot be read"), "{said}");
    assert!(fsx::try_lock(&r.paths.outbox_lock()).is_ok());
}

/// Replies on over a reply state, or a reply.hours, of no use still sends:
/// an alert kept would age out unsent.
#[test]
fn an_unusable_reply_state_keeps_no_alert_back() {
    let paired = |hours: Value| {
        json!({"ntfy": {"topic": {"value": "t", "protected": false}}, "reply": {"on": true, "hours": hours,
            "topic": {"value": "r", "protected": false}, "key": {"value": "A".repeat(43), "protected": false}}})
        .to_string()
    };
    for (name, config, replies) in [
        ("replies", paired(json!(12)), Some("[1]")),
        ("hours", paired(json!("0x10")), None),
    ] {
        let r = rig(name, &config);
        if let Some(t) = replies {
            fs::write(r.paths.replies(), t).unwrap();
        }
        r.put("a.json", ALERT, 0);
        r.run();
        assert!(r.left().is_empty(), "{name}: {}", r.log("chatqd.log"));
        assert!(!r.records("ntfy").is_empty(), "{name}");
    }
}

/// The held summary is asked about before it is claimed: under a config of no
/// use its file is left as it was.
#[test]
fn a_held_summary_under_an_unreadable_config_is_left_as_it_was() {
    let r = rig("held", "{ broken");
    let held = r#"{"at":"2026-10-15T04:00:00.0000000Z","event":"done","text":"it"}"#;
    fs::write(r.paths.held(), held).unwrap();
    r.run();
    assert_eq!(fs::read_to_string(r.paths.held()).unwrap(), held);
    assert!(r.records("toast").is_empty());
    assert!(r.records("spawn").is_empty());
    assert!(
        r.log("chatqd.log")
            .contains("the held summary: not sent, and left in the outbox"),
        "{}",
        r.log("chatqd.log")
    );
}

/// A needs input alert of a chat you run yourself takes its question along
/// ([chatq_core::askview]): with whole answers off it is all the down topic
/// gets, so there is a message there only while the question is open.
#[cfg(windows)]
#[test]
fn a_waiting_question_goes_with_its_alert() {
    let sid = "11111111-2222-3333-4444-555555555555";
    let asked =
        json!({"type": "assistant", "sessionId": sid, "timestamp": "2026-10-15T04:00:00.000Z",
        "message": {"role": "assistant", "content": [{"type": "tool_use", "id": "toolu_1",
            "name": "AskUserQuestion", "input": {"questions": [{"question": "q?", "header": "h",
                "multiSelect": false, "options": [{"label": "a", "description": "b"}]}]}}]}})
        .to_string();
    let answered = json!({"type": "user", "message": {"role": "user", "content": [
        {"type": "tool_result", "tool_use_id": "toolu_1", "content": "a"}]}})
    .to_string();
    let paired = json!({"ntfy": {"topic": {"value": "t", "protected": false}}, "reply": {"on": true, "full": false,
        "topic": {"value": "r", "protected": false}, "key": {"value": "A".repeat(43), "protected": false}}})
    .to_string();
    for (name, lines, sent) in [
        ("asks", format!("{asked}\n"), 1),
        ("answered", format!("{asked}\n{answered}\n"), 0),
    ] {
        let r = rig(name, &paired);
        let transcript = PathBuf::from(&r.paths.root).join("asked.jsonl");
        fs::write(&transcript, lines).unwrap();
        let alert = json!({"event": "needs input", "text": "waits", "priority": 2,
            "sessionId": sid, "path": transcript});
        r.put("a.json", &alert.to_string(), 0);
        r.run();
        assert_eq!(r.left(), Vec::<String>::new(), "{name}");
        assert_eq!(r.records("ntfy").len(), 1, "{name}");
        assert_eq!(
            r.records("down").len(),
            sent,
            "{name}: {}",
            r.log("outbox.log")
        );
        assert!(
            !r.log("chatqd.log").contains("left in the outbox"),
            "{name}: {}",
            r.log("chatqd.log")
        );
    }
}

/// An alert that opened a reply window wants a watcher to hear the answer:
/// none runs here, so one is started.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_reply_window_starts_a_watcher() {
    let paired = json!({"ntfy": {"topic": {"value": "t", "protected": false}}, "reply": {"on": true, "topic": {"value": "r", "protected": false},
        "key": {"value": "A".repeat(43), "protected": false}}})
    .to_string();
    let r = rig("watcher", &paired);
    r.put("a.json", ALERT, 0);
    r.run();
    assert_eq!(r.left(), Vec::<String>::new());
    assert_eq!(r.records("ntfy").len(), 1, "{}", r.log("outbox.log"));
    assert_eq!(r.records("spawn").len(), 1, "{}", r.log("chatqd.log"));
}

/// PowerShell's sender opens the lock with no sharing: each keeps the other
/// out.
#[cfg(windows)]
#[test]
fn the_lock_excludes_an_open_with_no_sharing_both_ways() {
    use std::os::windows::fs::OpenOptionsExt;
    let r = rig("lock", "{}");
    let lock = r.paths.outbox_lock();
    let unshared = || {
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(&lock)
    };
    let held = fsx::try_lock(&lock).unwrap();
    assert!(unshared().is_err());
    drop(held);
    let held = unshared().unwrap();
    assert!(fsx::try_lock(&lock).is_err());
    drop(held);
    assert!(fsx::try_lock(&lock).is_ok());
}
