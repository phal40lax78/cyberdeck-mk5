//! `chatqd pair`: each verb on a scratch root, every send to the capture seam
//! and every watcher start recorded, not made. No server is reached.
#![cfg(any(windows, target_os = "macos"))]

use chatq_core::paths::Paths;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// 32 bytes of 7 as base64url: an answer's key, of no phone.
const D: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc";

/// A pairing code of no one: the six digits of no key in particular.
const CODE: &str = "123456";

struct Root {
    dir: PathBuf,
    paths: Paths,
}

impl Root {
    fn new(name: &str, config: Value) -> Root {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("chatqd-pair-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("capture")).unwrap();
        fs::create_dir_all(dir.join("home")).unwrap();
        let paths = Paths::new(&dir.to_string_lossy());
        fs::create_dir_all(paths.config().parent().unwrap()).unwrap();
        fs::write(paths.config(), config.to_string()).unwrap();
        fs::write(
            dir.join("seams.json"),
            json!({"spawn": true, "capture": dir.join("capture"), "alive": true,
                "idleSeconds": 99999})
            .to_string(),
        )
        .unwrap();
        Root { dir, paths }
    }

    /// Exit code, stdout, stderr.
    fn call(&self, args: &[&str], stdin: &str) -> (i32, String, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_chatqd"))
            .arg("pair")
            .args(args)
            .arg("--root")
            .arg(&self.dir)
            .env("CHATQ_NATIVE_SEAMS", self.dir.join("seams.json"))
            .env("CLAUDE_CONFIG_DIR", self.dir.join("home"))
            .env("CODEX_HOME", self.dir.join("home"))
            .env("HOME", self.dir.join("home"))
            .env_remove("CHATQ_WATCHER")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // a usage exit can be gone before the request is read
        let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
        let out = child.wait_with_output().unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    /// A verb as the shell asks it: the exit code and the answer's line.
    fn verb(&self, verb: &str, request: Value) -> (i32, Value) {
        let (code, out, err) = self.call(&[verb, "--format", "1"], &request.to_string());
        assert_eq!(err, "", "{verb}");
        assert_eq!(out.lines().count(), 1, "{verb}: {code} {out}");
        (code, serde_json::from_str(&out).unwrap())
    }

    fn config(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(self.paths.config()).unwrap()).unwrap()
    }

    fn replies(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(self.paths.replies()).unwrap()).unwrap()
    }

    fn files(&self) -> (Vec<u8>, Vec<u8>) {
        (
            fs::read(self.paths.config()).unwrap_or_default(),
            fs::read(self.paths.replies()).unwrap_or_default(),
        )
    }

    fn logs(&self) -> String {
        let mut all = String::new();
        for e in fs::read_dir(self.paths.log_dir()).into_iter().flatten() {
            all.push_str(&fs::read_to_string(e.unwrap().path()).unwrap_or_default());
        }
        all
    }

    fn captured(&self, kind: &str) -> usize {
        fs::read_dir(self.dir.join("capture"))
            .unwrap()
            .filter(|e| {
                let name = e.as_ref().unwrap().file_name();
                name.to_string_lossy().starts_with(kind)
            })
            .count()
    }

    fn secret(&self, value: &Value) -> String {
        chatq_core::secret::unprotect(Some(value))
            .unwrap()
            .to_string()
    }

    /// Neither the topic nor any part of the pairing's key in `said` or a log.
    fn no_secret(&self, said: &str) {
        let cfg = self.config();
        let mut secrets = vec![self.secret(&cfg["reply"]["topic"])];
        if let Some(key) = cfg["reply"]["pairing"].get("key") {
            let key: Value = serde_json::from_str(&self.secret(key)).unwrap();
            for part in ["D", "P", "Modulus"] {
                let b64 = key[part].as_str().unwrap();
                // as written, and as a link would carry it
                let url = b64.replace('+', "-").replace('/', "_");
                secrets.push(b64[..40].to_string());
                secrets.push(url[..40].to_string());
            }
        }
        let logs = self.logs();
        for s in secrets {
            // never printed: it would put what is looked for in the output
            assert!(!said.contains(&s), "a secret in an answer");
            assert!(!logs.contains(&s), "a secret in a log");
        }
        assert!(
            !said.contains("apikey=") && !logs.contains("apikey="),
            "a key"
        );
    }

    /// A phone's answer waiting on the open pairing.
    fn answered(&self) {
        let pid = self.config()["reply"]["pairing"]["id"].clone();
        let mut st = self.replies();
        st["pairCandidates"] = json!([{"id": "zzzzzz", "pid": pid, "label": "Test phone",
            "code": "123 456", "d": {"value": D, "protected": false},
            "at": "2999-01-01T00:00:00Z", "expires": "2999-01-01T00:00:00Z"}]);
        fs::write(self.paths.replies(), st.to_string()).unwrap();
    }
}

fn channels() -> Value {
    json!({"toast": false,
        "ntfy": {"topic": {"value": "test-pair-cli-topic", "protected": false}}})
}

fn ask() -> Value {
    json!({"ps": "desktop", "from": "shell"})
}

fn window() -> Value {
    json!({"ps": "core", "from": "window"})
}

#[test]
fn what_is_not_a_request_is_usage_and_another_format_says_nothing() {
    let root = Root::new("usage", channels());
    let before = root.files();
    let ok = ask().to_string();
    for (args, stdin) in [
        (vec!["start"], ok.as_str()),
        (vec!["pause", "--format", "1"], &ok),
        (vec!["start", "--format", "1"], "no json"),
        (vec!["start", "--format", "1"], r#"{"ps":"desktop"}"#),
        (
            vec!["start", "--format", "1"],
            r#"{"ps":"old","from":"shell"}"#,
        ),
        (
            vec!["start", "--format", "1"],
            r#"{"ps":"core","from":"shell","qr":1}"#,
        ),
        (
            vec!["start", "--format", "1"],
            r#"{"ps":"core","from":"shell","id":"x"}"#,
        ),
        (vec!["confirm", "--format", "1"], &ok),
        (
            vec!["confirm", "--format", "1"],
            r#"{"ps":"core","from":"shell","id":"x","code":"1"}"#,
        ),
    ] {
        let (code, out, _) = root.call(&args, stdin);
        assert_eq!((code, out.as_str()), (64, ""), "{args:?} {stdin}");
    }
    let (code, out, _) = root.call(&["start", "--format", "2"], &ok);
    assert_eq!((code, out.as_str()), (3, ""));
    assert!(root.files() == before);
    assert_eq!(root.captured(""), 0);
}

#[test]
fn what_only_powershell_reads_is_left_to_it_untouched() {
    // replies off, so the outbox's check would not have looked
    let hours = Root::new(
        "psonly-hours",
        json!({"toast": false, "ntfy": {"topic": "t"}, "reply": {"hours": "0x10"}}),
    );
    let lossy = Root::new("psonly-config", channels());
    fs::write(lossy.paths.config(), b"{\"toast\": false, \"x\": \"\xff\"}").unwrap();
    for r in [&hours, &lossy] {
        let before = r.files();
        for verb in ["start", "qr", "cancel", "forget", "test", "trusted"] {
            let (code, out, _) = r.call(&[verb, "--format", "1"], &ask().to_string());
            assert_eq!((code, out.as_str()), (2, ""), "{verb}");
        }
        assert!(r.files() == before);
        assert_eq!(r.captured(""), 0);
        assert_eq!(r.logs(), "");
    }
}

/// A replies.json that is a list reads as one that does not parse: a new
/// pairing puts it aside, and nothing in it is lost.
#[test]
fn a_replies_file_that_is_a_list_is_put_aside() {
    let root = Root::new("replies-list", channels());
    let list = r#"[{"since": 1}]"#;
    fs::write(root.paths.replies(), list).unwrap();
    let (code, out, _) = root.call(&["start", "--format", "1"], &ask().to_string());
    assert_eq!(code, 0, "{out}");
    let bad = root.paths.replies().with_file_name("replies.json.bad");
    assert_eq!(fs::read_to_string(bad).unwrap(), list);
}

#[test]
fn a_start_sends_one_push_and_answers_with_no_secret() {
    let root = Root::new("start", channels());
    let (code, a) = root.verb("start", ask());
    assert_eq!(code, 0, "{a}");
    assert_eq!(
        (&a["ok"], &a["sent"], &a["paired"], &a["trusted"]),
        (&json!(true), &json!(true), &json!(false), &json!(false))
    );
    assert_eq!(
        (&a["code"], &a["watcher"], &a["qr"], &a["was"]),
        (&Value::Null, &Value::Null, &Value::Null, &Value::Null)
    );
    chrono::DateTime::parse_from_rfc3339(a["until"].as_str().unwrap()).unwrap();
    assert!(!a["lines"].as_array().unwrap().is_empty(), "{a}");
    assert_eq!(root.captured("ntfy-"), 1);
    assert!(root.config()["reply"]["pairing"]["id"].is_string());
    root.no_secret(&a.to_string());
}

#[test]
fn a_start_with_no_watcher_after_it_says_so_in_one_text() {
    let root = Root::new("nowatcher", channels());
    // the start recorded, not made, and no watcher seen
    fs::write(
        root.dir.join("seams.json"),
        json!({"spawn": true, "capture": root.dir.join("capture"), "alive": false,
            "idleSeconds": 99999})
        .to_string(),
    )
    .unwrap();
    let (code, a) = root.verb("qr", window());
    assert_eq!(
        (code, &a["ok"], &a["watcher"]),
        (0, &json!(true), &json!("data/logs/watcher.log may say why")),
        "{}",
        a["code"]
    );
}

#[test]
fn a_qr_is_modules_with_no_send_and_a_link_too_long_changes_nothing() {
    let root = Root::new("qr", channels());
    let (code, a) = root.verb("qr", window());
    assert_eq!(code, 0, "{}", a["code"]);
    let size = a["qr"]["size"].as_u64().unwrap() as usize;
    let rows = a["qr"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), size);
    assert!(rows.iter().all(|r| r.as_str().unwrap().len() == size));
    assert_eq!(a["watcher"], Value::Null);
    assert_eq!(root.captured(""), 0);
    root.no_secret(&a.to_string());

    let long = format!("https://example.invalid/{}", "a".repeat(2000));
    let root = Root::new(
        "qr-long",
        json!({"toast": false, "ntfy": {"topic": "t"}, "reply": {"page": long}}),
    );
    let before = root.files();
    let (code, a) = root.verb("qr", window());
    assert_eq!(
        (code, &a["code"], &a["error"]),
        (
            1,
            &json!("qr-too-long"),
            &json!("the pairing link is too long for a QR code")
        )
    );
    assert!(root.files() == before);
    assert!(
        root.logs()
            .contains("pairqr: qr-too-long - the pairing link")
    );
}

#[test]
fn a_refused_start_says_why_and_the_window_s_is_logged() {
    let root = Root::new("nochannel", json!({"toast": false}));
    let (code, a) = root.verb("start", ask());
    assert_eq!((code, &a["code"]), (1, &json!("no-link-channel")), "{a}");
    assert!(!root.logs().contains("pair: "));
    let (code, _) = root.verb("start", window());
    assert_eq!(code, 1);
    assert!(
        root.logs()
            .contains("  pair: no-link-channel - no phone channel")
    );
}

#[test]
fn a_code_confirms_the_waiting_answer_and_a_wrong_one_does_not() {
    let root = Root::new("confirm", channels());
    assert_eq!(root.verb("start", ask()).0, 0);
    root.answered();
    let (code, a) = root.verb("trusted", ask());
    assert_eq!((code, &a["label"]), (0, &Value::Null), "{a}");

    let (code, a) = root.verb(
        "confirm",
        json!({"ps": "core", "from": "window", "code": "000000"}),
    );
    assert_eq!((code, &a["ok"]), (1, &json!(false)), "{a}");
    assert!(
        root.logs()
            .contains(&format!("confirm: {} - ", a["code"].as_str().unwrap()))
    );

    let (code, a) = root.verb(
        "confirm",
        json!({"ps": "core", "from": "shell", "code": CODE}),
    );
    assert_eq!(
        (code, &a["label"], &a["sent"]),
        (0, &json!("Test phone"), &json!(true)),
        "{a}"
    );
    let cfg = root.config();
    assert_eq!(cfg["reply"]["phone"], "Test phone");
    assert!(cfg["reply"]["pairing"].is_null());
    root.no_secret(&a.to_string());
}

#[test]
fn a_phone_paired_with_listen_always_is_listened_for_at_once() {
    let mut cfg = channels();
    cfg["reply"] = json!({"listen": "always"});
    let root = Root::new("standing", cfg);
    assert_eq!(root.verb("start", ask()).0, 0);
    root.answered();
    assert_ne!(root.replies()["standing"], json!(true));
    let (code, a) = root.verb(
        "confirm",
        json!({"ps": "core", "from": "shell", "code": CODE}),
    );
    assert_eq!(code, 0, "{a}");
    let st = root.replies();
    assert_eq!(st["standing"], json!(true), "{st}");
    assert!(st["since"].is_i64(), "{st}");
}

#[test]
fn cancel_and_forget_say_what_was_there_and_finish_a_run_cut_off() {
    let root = Root::new("cancel", channels());
    assert_eq!(root.verb("start", ask()).0, 0);
    let (code, a) = root.verb("cancel", ask());
    assert_eq!((code, &a["was"]), (0, &json!(true)), "{a}");
    assert!(root.config()["reply"]["pairing"].is_null());
    let (code, a) = root.verb("cancel", ask());
    assert_eq!((code, &a["was"]), (0, &json!(false)), "{a}");

    // ended between the two saves: config.json done, replies.json not
    for verb in ["cancel", "forget"] {
        let mut st = root.replies();
        st["pairCandidates"] = json!([{"id": "zzzzzz", "pid": "abcdefghij", "label": "x",
            "code": "123 456", "d": {"value": "eA", "protected": false},
            "at": "2999-01-01T00:00:00Z", "expires": "2999-01-01T00:00:00Z"}]);
        st["openUntil"] = json!("2999-01-01T00:00:00Z");
        fs::write(root.paths.replies(), st.to_string()).unwrap();
        let (code, a) = root.verb(verb, ask());
        assert_eq!((code, &a["was"]), (0, &json!(false)), "{verb} {a}");
        let st = root.replies();
        assert!(
            st["pairCandidates"].as_array().is_none_or(Vec::is_empty),
            "{verb}"
        );
        assert!(st["openUntil"].is_null(), "{verb}: {st}");
    }
}

#[test]
fn a_locked_config_is_an_ordinary_error() {
    let root = Root::new("locked", channels());
    assert_eq!(root.verb("start", ask()).0, 0);
    let lock = root.paths.config().with_file_name("config.lock");
    let held = chatq_core::fsx::try_lock(&lock).unwrap();
    for verb in ["cancel", "forget"] {
        let (code, a) = root.verb(verb, ask());
        assert_eq!((code, &a["code"]), (1, &json!("config-save")), "{verb} {a}");
    }
    drop(held);
}

#[test]
fn a_replies_file_of_nuls_is_put_aside() {
    let root = Root::new("nuls", channels());
    fs::write(root.paths.replies(), [0u8; 64]).unwrap();
    let (code, a) = root.verb("start", ask());
    assert_eq!(code, 0, "{a}");
    let bad = root.paths.replies().with_file_name("replies.json.bad");
    assert_eq!(fs::read(bad).unwrap(), [0u8; 64]);
    assert!(root.logs().contains("put aside as replies.json.bad"));
}

/// A cut that `reply.hours` makes impossible is no fault of the file.
#[test]
fn a_good_replies_file_is_not_put_aside_for_an_odd_reply_hours() {
    let mut cfg = channels();
    cfg["reply"]["hours"] = json!(1.00000001);
    let root = Root::new("odd-hours", cfg);
    let good = r#"{"alerts":{},"nonces":{}}"#;
    fs::write(root.paths.replies(), good).unwrap();
    let (code, a) = root.verb("start", ask());
    assert_eq!(code, 1, "{a}");
    let file = root.paths.replies();
    assert_eq!(fs::read_to_string(&file).unwrap(), good);
    assert!(!file.with_file_name("replies.json.bad").exists());
}

#[test]
fn a_test_push_is_sent_or_says_there_is_no_channel() {
    let root = Root::new("test", channels());
    let (code, a) = root.verb("test", window());
    assert_eq!((code, &a["sent"]), (0, &json!(true)), "{a}");
    assert_eq!(root.captured("ntfy-"), 1);

    let root = Root::new("test-none", json!({"toast": false}));
    let (code, a) = root.verb("test", window());
    assert_eq!(
        (code, &a["code"], &a["error"], &a["sent"]),
        (
            1,
            &json!("no-channel"),
            &json!("no phone channel set up"),
            &json!(false)
        ),
        "{a}"
    );
    assert!(
        root.logs()
            .contains("test: no-channel - no phone channel set up")
    );
}

/// A channel that takes a link and whose server is not there: nothing leaves
/// the PC and every send fails.
fn nobody_home() -> Value {
    json!({"toast": false, "ntfy": {"server": "https://127.0.0.1:9",
        "topic": {"value": "test-pair-cli-topic", "protected": false}}})
}

/// Sends made for real, to the loopback server above.
fn no_capture(root: &Root) {
    let seams = json!({"spawn": true, "alive": true, "idleSeconds": 99999});
    fs::write(root.dir.join("seams.json"), seams.to_string()).unwrap();
}

#[test]
fn a_push_that_does_not_go_is_not_sent_with_the_backends_text_and_a_log_line() {
    let root = Root::new("not-sent", nobody_home());
    no_capture(&root);
    for (verb, op) in [("test", "test"), ("start", "pair")] {
        let (code, a) = root.verb(verb, window());
        assert_eq!((code, &a["code"]), (1, &json!("not-sent")), "{verb} {a}");
        assert_eq!(a["sent"], false, "{verb}");
        let error = a["error"].as_str().expect("the error is a string");
        assert!(!error.is_empty(), "{verb}");
        let log = fs::read_to_string(root.paths.log_dir().join("phone-setup.log")).unwrap();
        let line = log.lines().last().unwrap();
        let want = format!("{op}: not-sent - {error}");
        assert!(line.ends_with(&want), "{verb}: {log}");
    }
    let log = fs::read_to_string(root.paths.log_dir().join("phone-setup.log")).unwrap();
    assert_eq!(log.lines().count(), 2, "one line a refusal: {log}");
    assert!(
        root.config()["reply"]["pairing"].is_null(),
        "nothing claimed"
    );
}
