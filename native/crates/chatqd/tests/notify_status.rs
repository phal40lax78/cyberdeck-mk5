//! The lines of chatnotify's status about the phone's hooks, on a scratch
//! root with a `claude` stand-in. The status reads the environment, so each
//! root is asked in a process of its own: this test binary run again as
//! `child`, its home and config folders all under the root.
#![cfg(windows)]

use chatq_core::paths::Paths;
use chatq_core::time::Flavour;
use chatqd::notify::Notify;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const ROOT: &str = "CHATQ_TEST_STATUS_ROOT";
const MARK: &str = "line: ";

#[test]
#[ignore = "the process status() runs in, started by the tests below"]
fn child() {
    let Ok(root) = std::env::var(ROOT) else {
        return;
    };
    for l in Notify::new(&root, Flavour::Core, None).status() {
        println!("{MARK}{}", l.text);
    }
}

struct Root {
    dir: PathBuf,
    paths: Paths,
}

impl Root {
    fn new(name: &str) -> Root {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("chatqd-status-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("home")).unwrap();
        let paths = Paths::new(&dir.to_string_lossy());
        fs::create_dir_all(paths.config().parent().unwrap()).unwrap();
        let version = format!("$script:ChatVersion = '{}'\r\n", env!("CARGO_PKG_VERSION"));
        fs::write(paths.loader(), version).unwrap();
        let claude = "@echo off\r\nif \"%1 %2\"==\"plugin list\" type \"%~dp0plugins.json\"\r\nexit /b 0\r\n";
        fs::write(dir.join("claude.cmd"), claude).unwrap();
        let root = Root { dir, paths };
        root.plugins(json!([]));
        root
    }

    /// What `claude plugin list --json` answers.
    fn plugins(&self, list: Value) {
        fs::write(self.dir.join("plugins.json"), list.to_string()).unwrap();
    }

    /// The status under `config`.
    fn status(&self, config: &Value) -> Vec<String> {
        fs::write(self.paths.config(), config.to_string()).unwrap();
        let home = self.dir.join("home");
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "child", "--ignored", "--nocapture"])
            .env(ROOT, &self.dir)
            .env("USERPROFILE", &home)
            .env("CLAUDE_CONFIG_DIR", &home)
            .env("CODEX_HOME", &home)
            .env("COPILOT_HOME", &home)
            .env("CHATQ_CLAUDE", self.dir.join("claude.cmd"))
            .env("CHATQ_CHATQD", env!("CARGO_BIN_EXE_chatqd"))
            .env_remove("CHATQ_NATIVE_SEAMS")
            .output()
            .unwrap();
        assert!(out.status.success(), "the status process failed");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.split_once(MARK).map(|(_, t)| t.to_string()))
            .collect()
    }
}

/// The line that starts with `start`, without it.
fn after(lines: &[String], start: &str) -> String {
    lines
        .iter()
        .find_map(|l| l.trim_start().strip_prefix(start))
        .unwrap_or_else(|| panic!("no line {start}: {lines:?}"))
        .to_string()
}

/// A phone paired, replies on.
fn paired() -> Value {
    let plain = |v: &str| json!({"value": v, "protected": false});
    json!({"reply": {"on": true, "topic": plain("test-reply-topic"),
        "key": plain(&"A".repeat(43)), "phone": "Test phone",
        "pairedAt": "2026-01-01T00:00:00Z"}})
}

fn with(mut base: Value, key: &str, v: Value) -> Value {
    base[key] = v;
    base
}

const PERMIT: &str = "permissions from the phone: ";
const CHATS: &str = "approvals in your own chats: ";
const QUESTIONS: &str = "questions from the phone: ";

#[test]
fn the_permission_line_says_on_off_unpaired_and_a_bridge_that_failed() {
    let r = Root::new("permit");
    let on = json!({"on": true, "waitMinutes": 15, "tools": ["Bash", "Write"]});
    let said = |cfg: &Value| after(&r.status(cfg), PERMIT);
    assert_eq!(
        said(&json!({"permit": on})),
        "on, but no phone is paired - runs deny as before"
    );
    let cfg = with(paired(), "permit", on);
    assert_eq!(
        said(&cfg),
        "on - Bash, Write asked on the phone, 15 min to answer"
    );
    fs::create_dir_all(r.paths.permit_dir()).unwrap();
    fs::write(r.paths.permit_dir().join("bridge-failed.json"), "{}").unwrap();
    assert!(
        said(&cfg)
            .ends_with(" - the last run could not start the bridge, see data/logs/permit.log"),
        "{}",
        said(&cfg)
    );
    assert_eq!(
        said(&with(paired(), "permit", json!({"on": false}))),
        "off - a run that needs one stops as needs input"
    );
}

#[test]
fn approvals_in_your_own_chats_are_wanted_once_a_phone_is_paired_and_never_after_an_off() {
    let r = Root::new("chats");
    let said = |cfg: &Value| after(&r.status(cfg), CHATS);
    assert_eq!(
        said(&json!({})),
        "on, but no phone is paired - you answer at the PC"
    );
    assert!(
        said(&paired()).starts_with("on - the phone can allow or deny for "),
        "{}",
        said(&paired())
    );
    let off = with(paired(), "permit", json!({"chats": false}));
    assert_eq!(said(&off), "off - you answer at the PC");
    for (cfg, want) in [(json!({}), false), (paired(), true), (off, false)] {
        let w = chatq_core::askplugin::wanted(&cfg, false, Flavour::Core);
        assert_eq!(w.permits, want, "{cfg}");
    }
}

#[test]
fn a_plugin_is_said_left_over_only_while_nothing_wants_it() {
    let r = Root::new("leftover");
    fs::create_dir_all(PathBuf::from(&r.paths.data).join("claude-plugin")).unwrap();
    let off = json!({"ask": {"on": false}, "permit": {"chats": false}});
    let said = |cfg: &Value| after(&r.status(cfg), QUESTIONS);
    let left = "off, but the plugin chatq-ask may still be installed - chatnotify -Ask off again";
    let plain = "off - the phone shows them, you answer at the PC";
    assert_eq!(said(&off), left);
    let ck = with(off.clone(), "usage", json!({"checkpoint": 90}));
    assert_eq!(said(&ck), plain, "the checkpoint");
    let approvals = with(paired(), "ask", json!({"on": false}));
    assert_eq!(said(&approvals), plain, "approvals");
    fs::create_dir_all(r.paths.setup_dir()).unwrap();
    fs::write(
        r.paths.setup_dir().join("choices.json"),
        json!({"tokenSaver": "warn"}).to_string(),
    )
    .unwrap();
    assert_eq!(said(&off), plain, "the token saver");
}

#[test]
fn a_plugin_of_an_older_version_is_said_to_be_an_old_copy() {
    let r = Root::new("stale");
    r.plugins(
        json!([{"id": "chatq-ask@chatq-local", "version": "0.0.1-00000000",
        "scope": "user"}]),
    );
    assert_eq!(
        after(&r.status(&paired()), QUESTIONS),
        "on, but the hook points at an old copy - chatnotify -Ask on"
    );
}
