//! `chatqd phone`: read, save and devices on a scratch root, every send to
//! the capture seam, every watcher start recorded and Join a server of this
//! test's own. Nothing leaves this PC.
#![cfg(windows)]

use chatq_core::paths::Paths;
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::windows::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Invented values, looked for in every answer and log.
const KEY: &str = "test-phone-cli-key";
const TOPIC: &str = "test-phone-cli-topic";
const TOKEN: &str = "test-phone-cli-token";

struct Root {
    dir: PathBuf,
    paths: Paths,
}

fn plain(v: &str) -> Value {
    json!({"value": v, "protected": false})
}

fn base() -> Value {
    // replies chosen off and the device named, so a form as read changes nothing
    json!({"toast": false, "reply": {"on": false},
        "join": {"apiKey": plain(KEY), "device": "group.phone", "deviceName": "all phones"},
        "ntfy": {"topic": plain(TOPIC), "token": plain(TOKEN)}})
}

/// A phone paired, replies on.
fn paired() -> Value {
    let mut c = base();
    c["reply"] = json!({"on": true, "topic": plain("test-reply-topic"),
        "key": plain("test-reply-key"), "phone": "Test phone",
        "pairedAt": "2999-01-01T00:00:00Z"});
    c
}

impl Root {
    fn new(name: &str, config: &Value) -> Root {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("chatqd-phone-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("capture")).unwrap();
        fs::create_dir_all(dir.join("home")).unwrap();
        let paths = Paths::new(&dir.to_string_lossy());
        fs::create_dir_all(paths.config().parent().unwrap()).unwrap();
        fs::write(paths.config(), config.to_string()).unwrap();
        let root = Root { dir, paths };
        root.seams(json!({"alive": true}));
        root
    }

    fn seams(&self, more: Value) {
        let mut s = json!({"spawn": true, "capture": self.dir.join("capture"),
            "idleSeconds": 99999});
        for (k, v) in more.as_object().unwrap() {
            s[k] = v.clone();
        }
        fs::write(self.dir.join("seams.json"), s.to_string()).unwrap();
    }

    /// Exit code, stdout, stderr.
    fn call(&self, args: &[&str], stdin: &str) -> (i32, String, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_chatqd"))
            .arg("phone")
            .args(args)
            .arg("--root")
            .arg(&self.dir)
            .env("CHATQ_NATIVE_SEAMS", self.dir.join("seams.json"))
            .env("CLAUDE_CONFIG_DIR", self.dir.join("home"))
            .env("CODEX_HOME", self.dir.join("home"))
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

    /// A verb as the window asks it: the exit code and the answer's line,
    /// which holds no secret, nor does a log.
    fn verb(&self, verb: &str, request: Value) -> (i32, Value) {
        let (code, out, err) = self.call(&[verb, "--format", "1"], &request.to_string());
        assert_eq!(err, "", "{verb}");
        let said = format!("{out}{}", self.logs());
        for s in [KEY, TOPIC, TOKEN, "test-reply-", "apikey="] {
            // never printed: it would put what is looked for in the output
            assert!(!said.contains(s), "{verb}: a secret in an answer or a log");
        }
        if code == 2 {
            assert_eq!(out, "", "{verb}");
            return (code, Value::Null);
        }
        assert_eq!(out.lines().count(), 1, "{verb}: {code} {out}");
        (code, serde_json::from_str(&out).unwrap())
    }

    /// The form and `was` the window would hold after a read.
    fn window(&self) -> (Value, Value) {
        let (code, a) = self.verb("read", json!({"ps": "desktop"}));
        assert_eq!(code, 0, "{a}");
        let was = a["form"].clone();
        let mut form = was.clone();
        let device = was["device"].as_str().unwrap().to_string();
        for row in form["devices"].as_array_mut().unwrap() {
            let ticked = device.split(',').any(|d| row["id"] == d);
            row["ticked"] = json!(ticked);
        }
        for (k, v) in [("key", ""), ("topic", ""), ("token", "")] {
            form[k] = json!(v);
        }
        form["urgentUsable"] = was["urgent"].clone();
        form["sayUsable"] = was["say"].clone();
        form["sayEnabled"] = was["hasKey"].clone();
        (form, was)
    }

    fn save(&self, edit: impl FnOnce(&mut Value)) -> (i32, Value) {
        let (mut form, was) = self.window();
        edit(&mut form);
        self.verb(
            "save",
            json!({"ps": "desktop", "form": form, "was": was, "pair": false}),
        )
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

    /// Captured records: watcher starts, and everything else sent.
    fn captured(&self) -> (usize, usize) {
        let names: Vec<String> = fs::read_dir(self.dir.join("capture"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        let spawns = names.iter().filter(|n| n.starts_with("spawn-")).count();
        (spawns, names.len() - spawns)
    }
}

#[test]
fn what_is_not_a_request_is_usage_and_another_format_says_nothing() {
    let root = Root::new("usage", &base());
    let before = root.files();
    for (args, stdin) in [
        (vec!["read"], r#"{"ps":"desktop"}"#),
        (vec!["ask", "--format", "1"], r#"{"ps":"desktop"}"#),
        (vec!["read", "--format", "1"], "no json"),
        (vec!["read", "--format", "1"], r#"{"ps":"old"}"#),
        (
            vec!["read", "--format", "1"],
            r#"{"ps":"core","op":"read"}"#,
        ),
        (vec!["save", "--format", "1"], r#"{"ps":"core","was":{}}"#),
        (
            vec!["save", "--format", "1"],
            r#"{"ps":"core","form":{},"was":{},"pair":"no"}"#,
        ),
        (vec!["devices", "--format", "1"], r#"{"ps":"core","key":1}"#),
    ] {
        let (code, out, _) = root.call(&args, stdin);
        assert_eq!((code, out.as_str()), (64, ""), "{args:?} {stdin}");
    }
    let (code, out, _) = root.call(&["read", "--format", "2"], r#"{"ps":"desktop"}"#);
    assert_eq!((code, out.as_str()), (3, ""));
    assert_eq!(root.files(), before);
}

#[test]
fn a_save_writes_answers_with_a_fresh_read_and_an_unchanged_form_is_nothing() {
    let root = Root::new("save", &base());
    let before = root.files();
    let (code, a) = root.save(|_| {});
    assert_eq!((code, &a["nothing"]), (0, &json!(true)), "{a}");
    assert!(a.get("read").is_none());
    assert_eq!(root.files(), before);

    let (code, a) = root.save(|f| f["quiet"] = json!("9"));
    assert_eq!(code, 0, "{a}");
    assert_eq!(a["read"]["form"]["quiet"], "9");
    assert_eq!(
        a["next"],
        json!({"pair": false, "ask": null, "askHeld": false})
    );
    assert_eq!(root.config()["quietMinutes"], 9);
    assert_eq!(root.captured(), (0, 0));

    let (code, a) = root.save(|f| f["quiet"] = json!("x"));
    assert_eq!((code, &a["code"]), (1, &json!("bad-quiet")), "{a}");
    assert!(root.logs().contains("save: bad-quiet - "));
}

#[test]
fn what_is_powershell_s_leaves_the_files_and_sends_nothing() {
    let root = Root::new("decline", &paired());
    let (form, was) = root.window();
    let before = root.files();
    let ask = |form: &Value, was: &Value| {
        root.verb(
            "save",
            json!({"ps": "desktop", "form": form, "was": was, "pair": false}),
        )
        .0
    };
    // permitChats runs claude plugin commands, whatever else is changed
    let mut f = form.clone();
    f["permitChats"] = json!(!was["permitChats"].as_bool().unwrap());
    f["quiet"] = json!("9");
    assert_eq!(ask(&f, &was), 2);
    // a field the window never sends so
    let mut f = form.clone();
    f["present"] = json!("yes");
    assert_eq!(ask(&f, &was), 2);
    assert_eq!(root.files(), before);

    // a config that reads only repaired or lossy
    fs::write(root.paths.config(), b"{\"a\":\"\xff\"}").unwrap();
    let lossy = root.files();
    let mut f = form.clone();
    f["quiet"] = json!("9");
    assert_eq!(ask(&f, &was), 2);
    assert_eq!(root.verb("read", json!({"ps": "desktop"})).0, 2);
    assert_eq!(root.files(), lossy);
    assert_eq!(root.captured(), (0, 0));
}

#[test]
fn a_config_that_does_not_parse_is_refused_and_kept() {
    let root = Root::new("unparseable", &base());
    let (mut form, was) = root.window();
    fs::write(root.paths.config(), "{ no").unwrap();
    let before = root.files();
    assert_eq!(root.verb("read", json!({"ps": "desktop"})).0, 2);
    let refused = |form: &Value| {
        let (code, a) = root.verb(
            "save",
            json!({"ps": "desktop", "form": form, "was": was, "pair": false}),
        );
        assert_eq!((code, &a["code"]), (1, &json!("refused")), "{a}");
        assert_eq!(a["error"], "config.json cannot be read - left as it is");
        assert_eq!(root.files(), before);
    };
    // what is otherwise PowerShell's too, whose save would replace the file
    let mut permit = form.clone();
    permit["permitChats"] = json!(!was["permitChats"].as_bool().unwrap());
    refused(&permit);
    let mut odd = form.clone();
    odd["present"] = json!("yes");
    refused(&odd);
    form["quiet"] = json!("9");
    refused(&form);
}

#[test]
fn a_held_lock_is_config_busy() {
    let root = Root::new("busy", &base());
    let (mut form, was) = root.window();
    let before = root.files();
    form["quiet"] = json!("9");
    let lock = root.paths.config().with_file_name("config.lock");
    let _held = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(lock)
        .unwrap();
    let (code, a) = root.verb(
        "save",
        json!({"ps": "desktop", "form": form, "was": was, "pair": false}),
    );
    assert_eq!((code, &a["code"]), (1, &json!("config-busy")), "{a}");
    assert_eq!(a["error"], "config.json is busy");
    assert_eq!(a["messages"][0]["tone"], "warn");
    assert_eq!(root.files(), before);
}

#[test]
fn with_no_way_to_the_phone_the_rest_is_saved_and_read() {
    let root = Root::new("noway", &json!({"toast": false}));
    let (mut form, was) = root.window();
    form["quiet"] = json!("9");
    let (code, a) = root.verb(
        "save",
        json!({"ps": "desktop", "form": form, "was": was, "pair": true}),
    );
    assert_eq!((code, &a["code"]), (1, &json!("no-way")), "{a}");
    assert_eq!(a["next"]["pair"], false);
    assert_eq!(a["read"]["form"]["quiet"], "9");
    assert_eq!(root.config()["quietMinutes"], 9);
    assert_eq!(root.config()["reply"]["on"], Value::Null);
}

#[test]
fn listening_always_starts_one_watcher_where_none_is_alive() {
    // no phone paired: nothing to stand for
    let root = Root::new("listen-unpaired", &base());
    root.seams(json!({"alive": false}));
    let (code, a) = root.save(|f| f["listen"] = json!(true));
    assert_eq!(code, 0, "{a}");
    assert_eq!(root.captured().0, 0);
    assert!(!root.paths.replies().exists());

    let root = Root::new("listen-alive", &paired());
    let (code, a) = root.save(|f| f["listen"] = json!(true));
    assert_eq!(code, 0, "{a}");
    assert_eq!(root.replies()["standing"], true);
    assert_eq!(root.captured().0, 0);

    let root = Root::new("listen", &paired());
    root.seams(json!({"alive": false}));
    let (code, a) = root.save(|f| f["listen"] = json!(true));
    assert_eq!(code, 0, "{a}");
    assert_eq!(root.replies()["standing"], true);
    assert_eq!(root.captured().0, 1);
    // standing already, with no watcher: one is started again
    let (code, a) = root.save(|f| f["listen"] = json!(false));
    assert_eq!(code, 0, "{a}");
    assert_eq!(root.replies()["standing"], false);
    assert_eq!(root.captured().0, 1);
    let (code, a) = root.save(|f| f["listen"] = json!(true));
    assert_eq!(code, 0, "{a}");
    assert_eq!(root.captured().0, 2);
}

#[test]
fn replies_off_shut_the_window_and_on_again_only_move_the_cursor() {
    let root = Root::new("replies", &paired());
    let open = json!({"lastId": "abc", "since": 1, "openUntil": "2999-01-01T00:00:00Z",
        "standing": true});
    fs::write(root.paths.replies(), open.to_string()).unwrap();
    let (code, a) = root.save(|f| f["replyOn"] = json!(false));
    assert_eq!(code, 0, "{a}");
    let st = root.replies();
    assert_eq!(
        (&st["openUntil"], &st["standing"], &st["lastId"]),
        (&Value::Null, &json!(false), &Value::Null),
        "{st}"
    );
    assert!(st["since"].as_i64().unwrap() > 1);

    fs::write(root.paths.replies(), open.to_string()).unwrap();
    let (code, a) = root.save(|f| f["replyOn"] = json!(true));
    assert_eq!(code, 0, "{a}");
    let st = root.replies();
    assert_eq!(
        (&st["standing"], &st["lastId"]),
        (&json!(true), &Value::Null)
    );
    assert!(st["openUntil"].is_string(), "{st}");
}

#[test]
fn quiet_hours_off_sends_what_was_held_as_one_summary() {
    // one channel, so one record a send
    let mut cfg = base();
    cfg.as_object_mut().unwrap().remove("join");
    cfg["quietHours"] = json!({"from": "00:00", "to": "07:00"});
    let root = Root::new("held", &cfg);
    let line = json!({"event": "done", "text": "one", "at": "2026-10-15T01:00:00Z"});
    let two = json!({"event": "failed", "text": "two", "at": "2026-10-15T02:00:00Z"});
    fs::write(root.paths.held(), format!("{line}\n{two}\n")).unwrap();
    let (code, a) = root.save(|f| f["quietHours"] = json!(false));
    assert_eq!(code, 0, "{a}");
    assert_eq!(a["warn"], Value::Null, "{a}");
    assert!(!root.paths.held().exists());
    assert_eq!(root.captured(), (0, 1));
}

/// A server that answers one request with `body` and gives back its first
/// line.
fn join(status: &str, body: &str) -> (String, std::thread::JoinHandle<String>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let t = std::thread::spawn(move || {
        let (mut c, _) = l.accept().unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 1024];
        while !got.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = c.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
        }
        c.write_all(reply.as_bytes()).unwrap();
        String::from_utf8_lossy(&got)
            .lines()
            .next()
            .unwrap_or_default()
            .to_string()
    });
    (at, t)
}

#[test]
fn devices_asks_join_once_with_the_saved_key_or_the_typed_one() {
    let root = Root::new("devices", &base());
    let before = root.files();
    let body =
        r#"{"success":true,"records":[{"deviceId":"aaaa","deviceName":"Test","deviceType":1}]}"#;
    for (typed, sent) in [
        ("", KEY),
        (" https://x.example/?apikey=other-key&a=1 ", "other-key"),
    ] {
        let (at, asked) = join("200 OK", body);
        root.seams(json!({"joinBase": at}));
        let (code, a) = root.verb("devices", json!({"ps": "desktop", "key": typed}));
        assert_eq!(code, 0, "{a}");
        assert_eq!(a["devices"][0]["id"], "aaaa");
        assert_eq!(a["devices"].as_array().unwrap().len(), 4);
        let first = asked.join().unwrap();
        assert!(
            first.ends_with(&format!("?apikey={sent} HTTP/1.1")),
            "asked"
        );
    }

    let (at, asked) = join("500 Error", "");
    root.seams(json!({"joinBase": at}));
    let (code, a) = root.verb("devices", json!({"ps": "desktop", "key": ""}));
    asked.join().unwrap();
    assert_eq!((code, &a["code"]), (1, &json!("join-unreachable")), "{a}");
    assert_eq!(a["error"], "could not reach Join: the server answered 500");
    assert_eq!(a["devices"], json!([]));

    let (at, asked) = join("200 OK", r#"{"userAuthError":true}"#);
    root.seams(json!({"joinBase": at}));
    let (code, a) = root.verb("devices", json!({"ps": "desktop", "key": ""}));
    asked.join().unwrap();
    assert_eq!((code, &a["code"]), (1, &json!("join-refused")), "{a}");

    // a firewall's refusal is PowerShell's to try
    root.seams(json!({"connectForbidden": true}));
    assert_eq!(
        root.verb("devices", json!({"ps": "desktop", "key": ""})).0,
        2
    );
    assert_eq!(root.files(), before);

    let root = Root::new("devices-nokey", &json!({}));
    let (code, a) = root.verb("devices", json!({"ps": "desktop", "key": ""}));
    assert_eq!((code, &a["code"]), (1, &json!("no-key")), "{a}");
}
