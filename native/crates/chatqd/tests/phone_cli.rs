//! `chatqd phone`: read, save, devices and ask on a scratch root, every send
//! to the capture seam, every watcher start recorded, Join a server of this
//! test's own and `claude` a stand-in that notes what it was asked. Nothing
//! leaves this PC and no user's file is touched.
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

struct Seen {
    args: String,
    config: Value,
    replies: Value,
    held: bool,
    spawned: bool,
}

/// The `claude` stand-in: it notes its arguments, and what config.json and
/// replies.json say, whether alerts are still held and whether a watcher was
/// started.
fn stand_in(paths: &Paths) -> String {
    let root = PathBuf::from(&paths.root);
    let here = |p: PathBuf| {
        let rest = p.strip_prefix(&root).unwrap().to_string_lossy();
        format!("\"%~dp0{}\"", rest.replace('/', "\\"))
    };
    let (config, replies) = (here(paths.config()), here(paths.replies()));
    let held = here(paths.held());
    let seen = ">>\"%~dp0claude.seen\"";
    [
        "@echo off".to_string(),
        ">>\"%~dp0claude.log\" echo %*".to_string(),
        format!("{seen} echo #CALL %*"),
        format!("{seen} type {config}"),
        format!("{seen} echo."),
        format!("{seen} echo #REPLIES"),
        format!("if exist {replies} {seen} type {replies}"),
        format!("{seen} echo."),
        format!("if exist {held} {seen} echo #HELD"),
        format!("if exist \"%~dp0capture\\spawn-*\" {seen} echo #SPAWN"),
        "exit /b 0".to_string(),
        String::new(),
    ]
    .join("\r\n")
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
        fs::write(dir.join("claude.cmd"), stand_in(&paths)).unwrap();
        // what the approval hook's binary is asked to be: of the scripts' version
        let version = format!("$script:ChatVersion = '{}'\r\n", env!("CARGO_PKG_VERSION"));
        fs::write(paths.loader(), version).unwrap();
        let root = Root { dir, paths };
        root.seams(json!({"alive": true}));
        root
    }

    /// What the stand-in `claude` was asked, a line a command.
    fn claude(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("claude.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.trim().to_string())
            .collect()
    }

    /// What was on disk as each of those commands ran.
    fn seen(&self) -> Vec<Seen> {
        let all = fs::read_to_string(self.dir.join("claude.seen")).unwrap_or_default();
        all.split("#CALL ")
            .skip(1)
            .map(|call| {
                let (args, rest) = call.split_once('\n').unwrap();
                let (config, rest) = rest.split_once("#REPLIES").unwrap();
                let replies = rest.split("\n#").next().unwrap();
                Seen {
                    args: args.trim().to_string(),
                    config: serde_json::from_str(config.trim()).unwrap(),
                    replies: serde_json::from_str(replies.trim()).unwrap_or(Value::Null),
                    held: rest.contains("#HELD"),
                    spawned: rest.contains("#SPAWN"),
                }
            })
            .collect()
    }

    fn lock(&self) -> fs::File {
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(self.paths.config().with_file_name("config.lock"))
            .unwrap()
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
            .env("COPILOT_HOME", self.dir.join("home"))
            .env("USERPROFILE", self.dir.join("home"))
            .env("CHATQ_CLAUDE", self.dir.join("claude.cmd"))
            .env("CHATQ_CHATQD", env!("CARGO_BIN_EXE_chatqd"))
            .env_remove("CHATQ_ENGINE_HOOKS")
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
        (vec!["ask", "--format", "1"], r#"{"ps":"core","on":"yes"}"#),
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
    // the tick where a CLI's hook file is in doubt: two keys that differ by
    // case alone, which 5.1 and pwsh 7 read each their own way
    let mut f = form.clone();
    f["permitChats"] = json!(!was["permitChats"].as_bool().unwrap());
    f["quiet"] = json!("9");
    let hooks = root.dir.join("home").join("hooks.json");
    let doubt = "{\"a\": \"chatqd permit-hook\", \"A\": 1}";
    fs::write(&hooks, doubt).unwrap();
    assert_eq!(ask(&f, &was), 2);
    assert_eq!(root.files(), before);
    assert_eq!(fs::read_to_string(&hooks).unwrap(), doubt);
    assert!(!root.dir.join("home").join("hooks.json.bak").exists());
    assert_eq!(root.claude(), Vec::<String>::new());
    fs::remove_file(&hooks).unwrap();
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
fn a_plain_permit_tick_is_done_here() {
    let root = Root::new("permit", &paired());
    let (code, a) = root.save(|f| f["permitChats"] = json!(false));
    assert_eq!(code, 0, "{a}");
    assert_eq!(root.config()["permit"]["chats"], false);
    // the question hook is on by default, so the plugin stays without the
    // approval's
    let ran = root.claude();
    assert!(
        ran.last().unwrap().starts_with("plugin install "),
        "{ran:?}"
    );
    assert_eq!(a["warn"], Value::Null, "{a}");
    let off = root.seen();
    assert!(off.iter().all(|s| s.config["permit"]["chats"] == false));

    let (code, a) = root.save(|f| f["permitChats"] = json!(true));
    assert_eq!(code, 0, "{a}");
    assert_eq!(root.config()["permit"]["chats"], true, "{a}");
    // installed first, then switched on
    let on = &root.seen()[off.len()..];
    assert!(!on.is_empty());
    for s in on {
        assert_eq!(s.config["permit"]["chats"], false, "{}", s.args);
    }
}

#[test]
fn the_permit_tick_writes_and_removes_the_cli_hooks() {
    let mut cfg = paired();
    cfg["permit"] = json!({"chats": false, "chatsIn": ["codex", "copilotcli"]});
    let root = Root::new("permit-hooks", &cfg);
    let home = root.dir.join("home");
    let (codex, copilot) = (
        home.join("hooks.json"),
        home.join("hooks").join("chatq-permit.json"),
    );
    let mine = "{\n  \"mine\": 1\n}\n";
    fs::write(&codex, mine).unwrap();

    let (code, a) = root.save(|f| f["permitChats"] = json!(true));
    assert_eq!(code, 0, "{a}");
    assert_eq!(root.config()["permit"]["chats"], true);
    let on = fs::read_to_string(&codex).unwrap();
    assert!(on.starts_with("{\n  \"mine\": 1,\n"), "{on}");
    assert!(on.contains("permit-hook"), "{on}");
    assert!(
        fs::read_to_string(&copilot)
            .unwrap()
            .contains("permit-hook")
    );
    assert_eq!(
        fs::read_to_string(home.join("hooks.json.bak")).unwrap(),
        mine
    );
    let warn = a["warn"].to_string();
    assert!(warn.contains("permit-in-copilot"), "{a}");

    let (code, a) = root.save(|f| f["permitChats"] = json!(false));
    assert_eq!(code, 0, "{a}");
    assert_eq!(fs::read_to_string(&codex).unwrap(), mine);
    assert!(!copilot.exists(), "the file chatq made goes");
}

#[test]
fn a_hook_file_that_will_not_write_puts_the_tick_back() {
    let mut cfg = paired();
    cfg["permit"] = json!({"chats": false, "chatsIn": ["codex", "copilotcli"]});
    let root = Root::new("permit-back", &cfg);
    let home = root.dir.join("home");
    // the swap's own file cannot be made: a folder holds its name
    fs::create_dir_all(home.join("hooks.json.tmp")).unwrap();
    let (code, a) = root.save(|f| {
        f["permitChats"] = json!(true);
        f["quiet"] = json!("9");
    });
    assert_eq!(code, 0, "{a}");
    assert_eq!(root.config()["permit"]["chats"], false, "{a}");
    assert_eq!(root.config()["quietMinutes"], 9, "the rest stays saved");
    let warn = a["warn"].to_string();
    assert!(warn.contains("permit-in-kept"), "{a}");
    assert!(warn.contains("the approvals setting was put back"), "{a}");
    assert!(!home.join("hooks.json").exists());
    // and the other CLI's entry, written before the put back, is gone
    assert!(
        !home.join("hooks").join("chatq-permit.json").exists(),
        "{a}"
    );
}

/// Off stays off where a hook file will not be changed: the other entries
/// go, and the file that keeps its own is named. A left entry stands aside
/// by itself, the config saying off.
#[test]
fn turning_off_stays_off_where_a_hook_file_will_not_write() {
    let mut cfg = paired();
    cfg["permit"] = json!({"chats": false, "chatsIn": ["codex", "copilotcli"]});
    let root = Root::new("permit-off-kept", &cfg);
    let home = root.dir.join("home");
    let codex = home.join("hooks.json");
    let copilot = home.join("hooks").join("chatq-permit.json");
    let (code, a) = root.save(|f| f["permitChats"] = json!(true));
    assert_eq!(code, 0, "{a}");
    let entry = fs::read_to_string(&codex).unwrap();
    assert!(copilot.exists(), "{a}");
    // no .bak can be made now, so the file is not changed
    let _ = fs::remove_file(home.join("hooks.json.bak"));
    fs::create_dir_all(home.join("hooks.json.bak")).unwrap();
    let (code, a) = root.save(|f| f["permitChats"] = json!(false));
    assert_eq!(code, 0, "{a}");
    assert_eq!(root.config()["permit"]["chats"], false, "{a}");
    assert!(!copilot.exists(), "{a}");
    assert_eq!(fs::read_to_string(&codex).unwrap(), entry);
    let warn = a["warn"].to_string();
    assert!(warn.contains("permit-in-kept"), "{a}");
    assert!(warn.contains("hooks.json was left alone"), "{a}");
    assert!(!warn.contains("put back"), "{a}");
}

#[test]
fn a_put_back_keeps_the_first_backup() {
    let mut cfg = paired();
    cfg["permit"] = json!({"chats": false, "chatsIn": ["codex", "copilotcli"]});
    let root = Root::new("permit-first-bak", &cfg);
    let home = root.dir.join("home");
    let copilot = home.join("hooks").join("chatq-permit.json");
    let mine = "{\n  \"version\": 1,\n  \"mine\": 1\n}\n";
    fs::create_dir_all(copilot.parent().unwrap()).unwrap();
    fs::write(&copilot, mine).unwrap();
    fs::create_dir_all(home.join("hooks.json.tmp")).unwrap();
    let (code, a) = root.save(|f| f["permitChats"] = json!(true));
    assert_eq!(code, 0, "{a}");
    assert!(a["warn"].to_string().contains("put back"), "{a}");
    let bak = home.join("hooks").join("chatq-permit.json.bak");
    assert_eq!(fs::read_to_string(bak).unwrap(), mine, "{a}");
}

#[test]
fn ask_installs_before_on_and_turns_off_before_uninstalling() {
    let mut off = paired();
    off["ask"] = json!({"on": false});
    off["permit"] = json!({"chats": false});
    let root = Root::new("ask", &off);
    let (code, a) = root.verb("ask", json!({"ps": "desktop", "on": true}));
    assert_eq!((code, &a["ok"]), (0, &json!(true)), "{a}");
    assert_eq!(a["on"], true, "{a}");
    assert_eq!(a["messages"][0]["tone"], "ok", "{a}");
    assert_eq!(root.config()["ask"], json!({"on": true, "manual": false}));
    let ran = root.claude();
    assert!(
        ran.last().unwrap().starts_with("plugin install "),
        "{ran:?}"
    );
    let on = root.seen();
    for s in &on {
        assert_eq!(s.config["ask"]["on"], false, "on before: {}", s.args);
    }

    let (code, a) = root.verb("ask", json!({"ps": "desktop", "on": false}));
    assert_eq!((code, &a["on"]), (0, &json!(false)), "{a}");
    assert_eq!(root.config()["ask"]["on"], false);
    let ran = root.claude();
    assert_eq!(
        ran[ran.len() - 2..],
        [
            "plugin uninstall chatq-ask@chatq-local".to_string(),
            "plugin marketplace remove chatq-local".to_string()
        ],
        "{ran:?}"
    );
    let off = &root.seen()[on.len()..];
    assert!(!off.is_empty());
    for s in off {
        assert_eq!(s.config["ask"]["on"], false, "off after: {}", s.args);
    }
}

#[test]
fn a_save_sends_the_held_then_ticks_permits_then_moves_the_cursor_and_listens() {
    let mut cfg = paired();
    cfg.as_object_mut().unwrap().remove("join");
    cfg["reply"]["on"] = json!(false);
    cfg["permit"] = json!({"chats": false});
    cfg["quietHours"] = json!({"from": "00:00", "to": "07:00"});
    let root = Root::new("after-order", &cfg);
    root.seams(json!({"alive": false}));
    let line = json!({"event": "done", "text": "one", "at": "2026-10-15T01:00:00Z"});
    fs::write(root.paths.held(), format!("{line}\n")).unwrap();
    let before = json!({"lastId": "abc", "since": 1, "standing": false});
    fs::write(root.paths.replies(), before.to_string()).unwrap();

    let (code, a) = root.save(|f| {
        f["quietHours"] = json!(false);
        f["permitChats"] = json!(true);
        f["replyOn"] = json!(true);
        f["listen"] = json!(true);
    });
    assert_eq!(code, 0, "{a}");
    let seen = root.seen();
    assert!(!seen.is_empty());
    for s in &seen {
        assert!(!s.held, "the held summary goes before: {}", s.args);
        assert_eq!(s.replies["lastId"], "abc", "the cursor moves after");
        assert_eq!(s.replies["standing"], false, "the listen starts after");
        assert!(!s.spawned, "the watcher starts after");
    }
    let st = root.replies();
    assert_eq!(
        (&st["lastId"], &st["standing"]),
        (&Value::Null, &json!(true))
    );
    assert_eq!(root.captured().0, 1);
}

#[test]
fn a_block_that_is_no_object_is_powershell_s() {
    let root = Root::new("block-permit", &paired());
    let (mut form, was) = root.window();
    form["permitChats"] = json!(!was["permitChats"].as_bool().unwrap());
    let mut cfg = paired();
    cfg["permit"] = json!("x");
    fs::write(root.paths.config(), cfg.to_string()).unwrap();
    let before = root.files();
    let request = json!({"ps": "desktop", "form": form, "was": was, "pair": false});
    assert_eq!(root.verb("save", request).0, 2);
    assert_eq!(root.files(), before);
    assert_eq!(root.claude(), Vec::<String>::new());

    let mut cfg = paired();
    cfg["ask"] = json!("x");
    let root = Root::new("block-ask", &cfg);
    let before = root.files();
    for on in [true, false] {
        let request = json!({"ps": "desktop", "on": on});
        assert_eq!(root.verb("ask", request).0, 2, "on {on}");
    }
    assert_eq!(root.files(), before);
    assert_eq!(root.claude(), Vec::<String>::new());
}

#[test]
fn ask_with_the_lock_held_is_config_busy_and_runs_nothing() {
    let mut cfg = paired();
    cfg["ask"] = json!({"on": false});
    let root = Root::new("ask-busy", &cfg);
    let before = root.files();
    let _held = root.lock();
    let (code, a) = root.verb("ask", json!({"ps": "desktop", "on": true}));
    assert_eq!((code, &a["code"]), (1, &json!("config-busy")), "{a}");
    assert_eq!(a["messages"][0]["tone"], "warn", "{a}");
    assert_eq!(a["on"], false, "{a}");
    assert_eq!(root.files(), before);
    assert_eq!(root.claude(), Vec::<String>::new());
}

#[test]
fn a_permit_step_that_fails_after_the_write_is_refused_not_handed_back() {
    let mut cfg = paired();
    cfg["permit"] = json!({"chats": false});
    let root = Root::new("permit-fails", &cfg);
    // a file where the plugin's folder goes: its files cannot be written
    let plugin = PathBuf::from(&root.paths.data).join("claude-plugin");
    fs::create_dir_all(plugin.parent().unwrap()).unwrap();
    fs::write(&plugin, "in the way").unwrap();
    let (code, a) = root.save(|f| {
        f["permitChats"] = json!(true);
        f["quiet"] = json!("9");
    });
    assert_eq!((code, &a["code"]), (1, &json!("refused")), "{a}");
    assert_eq!(a["messages"], json!([]), "{a}");
    assert_eq!(root.config()["quietMinutes"], 9);
    assert_eq!(root.config()["permit"]["chats"], false);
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

#[test]
fn devices_that_times_out_has_a_code_of_its_own() {
    let root = Root::new("devices-late", &base());
    // accepted by the system and never answered
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    root.seams(json!({"joinBase": at}));
    let (code, a) = root.verb("devices", json!({"ps": "desktop", "key": ""}));
    assert_eq!((code, &a["code"]), (1, &json!("join-timeout")), "{a}");
    assert_eq!(a["devices"], json!([]));
    drop(l);
}

#[test]
fn a_hangul_device_name_sent_as_utf8_is_saved_byte_for_byte() {
    let root = Root::new("hangul", &base());
    let name = "\u{AC24}\u{B7ED}\u{C2DC} \u{D3F0}";
    let (code, a) = root.save(|f| {
        f["devices"] = json!([{"id": "aaaa1111", "name": name, "ticked": true}]);
    });
    assert_eq!(code, 0, "{a}");
    assert_eq!(root.config()["join"]["deviceName"], name);
    let bytes = fs::read(root.paths.config()).unwrap();
    assert!(
        bytes.windows(name.len()).any(|w| w == name.as_bytes()),
        "config.json holds the name as UTF-8"
    );
}

#[test]
fn a_refused_save_is_one_line_in_the_setup_log() {
    let root = Root::new("setuplog", &base());
    let (mut form, was) = root.window();
    for row in form["devices"].as_array_mut().unwrap() {
        row["ticked"] = json!(false);
    }
    let (code, a) = root.verb(
        "save",
        json!({"ps": "desktop", "form": form, "was": was, "pair": false}),
    );
    assert_eq!((code, &a["code"]), (1, &json!("need-device")), "{a}");
    let log = fs::read_to_string(root.paths.log_dir().join("phone-setup.log")).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 1, "{log}");
    let want = format!("save: need-device - {}", a["error"].as_str().unwrap());
    assert!(lines[0].ends_with(&want), "{log}");
}
