//! `chatdoctor` through the built exe, on a scratch root: every home scratch,
//! no CLI on PATH, the overlay only a lock this test holds and its
//! overlay.json written by hand.
#![cfg(any(windows, target_os = "macos"))]

use chrono::{Local, TimeZone as _, Utc};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const ROOT_HOMES: [&str; 8] = [
    "HOME",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "XDG_CONFIG_HOME",
    "CODEX_HOME",
    "COPILOT_HOME",
    "GEMINI_CLI_HOME",
];

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// A finding: its tag, text and hint.
type Line = (String, String, String);

impl Root {
    fn new(name: &str) -> Root {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("doctor-{name}"));
        let _ = fs::remove_dir_all(&base);
        for d in ["root/data/logs", "home", "claude/sessions", "nopath"] {
            fs::create_dir_all(base.join(d)).unwrap();
        }
        Root(base)
    }

    fn put(&self, rel: &str, text: &str) {
        let p = self.0.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    /// All that `chatdoctor` says; `claude` is CHATQ_CLAUDE.
    fn say(&self, claude: Option<&str>) -> String {
        let text = |p: &str| self.0.join(p).to_string_lossy().into_owned();
        self.put(
            "root/data/native/req/r.json",
            &json!({"v": 1, "cmd": "chatdoctor",
                "args": {"ProfileLine": ["ok", "the profile loads chatq"],
                    "CliLine": ["ok", "chatq-cli starts"]},
                "cwd": text("root"), "root": text("root"), "claude": text("claude"),
                "loader": env!("CARGO_PKG_VERSION"), "ps": "core"})
            .to_string(),
        );
        let mut exe = Command::new(env!("CARGO_BIN_EXE_chatq-cli"));
        exe.arg("--req-file")
            .arg(self.0.join("root/data/native/req/r.json"))
            .env("CHATQ_CLI_TEST_ROOT", &self.0)
            .env("CLAUDE_CONFIG_DIR", self.0.join("claude"))
            .env("PATH", self.0.join("nopath"));
        for v in [
            "CHATQ_CLAUDE",
            "CHATQ_CODEX",
            "CHATQ_ANTIGRAVITY",
            "CHATQ_COPILOTCLI",
            "CHATQ_CHATQD",
        ] {
            exe.env_remove(v);
        }
        if let Some(c) = claude {
            exe.env("CHATQ_CLAUDE", c);
        }
        for home in ROOT_HOMES {
            exe.env(home, self.0.join("home"));
        }
        let out = exe.output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}{err}");
        said
    }

    /// overlay.lock held as a running overlay holds it.
    fn running(&self) -> fs::File {
        let mut open = fs::OpenOptions::new();
        open.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut open, 0);
        let lock = open.open(self.0.join("root/data/overlay.lock")).unwrap();
        #[cfg(not(windows))]
        lock.try_lock().unwrap();
        lock
    }

    /// The service status lines, with `svc` as overlay.json's header.service.
    fn service(&self, svc: Option<Value>) -> Vec<Line> {
        let header = svc.map_or(json!({}), |s| json!({ "service": s }));
        self.put(
            "root/data/overlay.json",
            &json!({ "header": header }).to_string(),
        );
        lines(&self.say(None))
            .into_iter()
            .filter(|l| l.1.starts_with("service status"))
            .collect()
    }
}

fn lines(said: &str) -> Vec<Line> {
    let mut all: Vec<Line> = Vec::new();
    for l in said.lines() {
        if let Some(hint) = l.strip_prefix("    -> ") {
            all.last_mut().unwrap().2 = hint.to_string();
            continue;
        }
        for tag in ["ok", "warn", "fail"] {
            if let Some(text) = l.strip_prefix(&format!("  {tag:<4} ")) {
                all.push((tag.to_string(), text.to_string(), String::new()));
            }
        }
    }
    all
}

fn count(all: &[Line], tag: &str) -> usize {
    all.iter().filter(|l| l.0 == tag).count()
}

#[test]
fn each_check_is_a_tagged_line_the_summary_counts_and_no_secret_is_printed() {
    let t = Root::new("lines");
    let secrets = [
        "TOPIC-SECRET-7731",
        "KEY-SECRET-5520",
        "JOIN-SECRET-9914",
        "DEVICE-SECRET-1",
    ];
    let config = |replies: bool| {
        json!({"ntfy": {"topic": secrets[0], "server": "http://127.0.0.1:9"},
            "join": {"apiKey": secrets[2], "device": secrets[3]},
            "reply": {"on": replies, "topic": secrets[0], "key": secrets[1]}})
        .to_string()
    };
    t.put("root/data/config.json", &config(true));
    let gone =
        t.0.join("no-such-claude.exe")
            .to_string_lossy()
            .into_owned();
    let said = t.say(Some(&gone));
    let all = lines(&said);
    for word in [
        "profile",
        "watcher",
        "overlay",
        "service status",
        "claude",
        "codex",
        "Claude login",
        "phone:",
        "data/ is writable",
        "chat index",
        "queue:",
    ] {
        assert!(all.iter().any(|l| l.1.contains(word)), "{word}: {said}");
    }
    let summary = format!(
        "  {} ok, {} warn, {} fail",
        count(&all, "ok"),
        count(&all, "warn"),
        count(&all, "fail")
    );
    assert!(said.contains(&summary), "{summary}: {said}");
    assert!(count(&all, "fail") >= 1, "{said}");
    let claude = all
        .iter()
        .find(|l| {
            l.1.starts_with("CHATQ_CLAUDE points at a claude that is not there")
        })
        .expect(&said);
    assert_eq!(claude.0, "fail", "{said}");
    assert!(claude.2.starts_with("fix CHATQ_CLAUDE"), "{said}");
    for l in all.iter().filter(|l| l.0 != "ok") {
        assert!(!l.2.is_empty(), "no hint: {l:?}");
    }
    for s in secrets {
        assert!(!said.contains(s), "{s}: {said}");
    }
    let phone = all.iter().find(|l| l.1.starts_with("phone:")).unwrap();
    assert!(
        phone.1.contains("a channel is set yes, paired no"),
        "{said}"
    );
    assert_eq!(
        (phone.0.as_str(), phone.2.as_str()),
        ("warn", "chatnotify -Pair")
    );

    // replies off is alerts only, a choice
    t.put("root/data/config.json", &config(false));
    let all = lines(&t.say(Some(&gone)));
    let phone: Vec<&Line> = all.iter().filter(|l| l.1.starts_with("phone:")).collect();
    assert_eq!(phone.len(), 1);
    assert_eq!(phone[0].0, "ok", "{phone:?}");
    assert!(phone[0].1.ends_with("paired no (replies off)"), "{phone:?}");
}

#[test]
fn a_live_chats_unknown_status_word_is_warned_of_and_only_while_it_has_it() {
    let t = Root::new("word");
    t.put(
        "claude/sessions/889.json",
        r#"{"pid":889,"sessionId":"s","status":"compacting","version":"2.1.400"}"#,
    );
    t.put("procs.json", r#"[{"pid":889,"name":"claude"}]"#);
    let found = |said: String| -> Vec<Line> {
        lines(&said)
            .into_iter()
            .filter(|l| l.1.starts_with("Claude Code says a chat is"))
            .collect()
    };
    let warned = found(t.say(None));
    assert_eq!(warned.len(), 1);
    assert_eq!(warned[0].0, "warn");
    assert!(warned[0].1.contains("\"compacting\""), "{warned:?}");
    assert!(warned[0].2.contains("Update Cyberdeck"), "{warned:?}");
    fs::remove_file(t.0.join("claude/sessions/889.json")).unwrap();
    assert!(found(t.say(None)).is_empty());
}

/// `ms` as the doctor's clock says it under the tests' root.
fn hh_mm(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .unwrap()
        .format("%H:%M")
        .to_string()
}

fn provider(name: &str, label: &str, at: i64, status: &str, incidents: Value) -> Value {
    json!({"provider": name, "page": format!("https://status.{}.com", name.to_lowercase()),
        "label": label, "at": at, "status": status, "worst": label, "incidents": incidents})
}

fn state(at: i64, why: Option<&str>, providers: Vec<Value>) -> Option<Value> {
    Some(json!({"on": true, "checkedAt": at, "why": why, "providers": providers}))
}

#[track_caller]
fn one(got: Vec<Line>, tag: &str, text: &str) -> String {
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, tag, "{got:?}");
    assert!(got[0].1.starts_with(text), "{text}: {got:?}");
    got[0].2.clone()
}

#[test]
fn the_service_status_line_says_what_the_overlay_last_read() {
    let t = Root::new("service");
    let now = Utc::now().timestamp_millis();
    let claude = |status: &str, incidents: Value| {
        provider("Claude", "Claude Code", now - 5000, status, incidents)
    };
    let fine = || claude("operational", json!([]));
    let since = now - 3_600_000;
    let link = "https://stspg.io/fx0example";
    let incident = json!([{"name": "Elevated errors on Claude Code", "status": "investigating",
        "impact": "major", "link": link, "since": since}]);
    let broken = || claude("partial_outage", incident.clone());
    let trouble = format!(
        "service status: Claude Code: partial outage - Elevated errors on Claude Code (since {})",
        hh_mm(since)
    );
    let not_watched = "service status: not watched";

    // no overlay runs, whatever it left
    one(
        t.service(state(now - 5000, None, vec![fine()])),
        "ok",
        not_watched,
    );
    let _overlay = t.running();
    one(t.service(None), "ok", not_watched);
    one(t.service(Some(json!({}))), "ok", not_watched);
    let off = "service status: off (cyberdeck -ServiceStatus on turns it on)";
    one(t.service(Some(json!({"on": false}))), "ok", off);
    one(
        t.service(state(now - 180_000, None, vec![])),
        "ok",
        "service status: not read yet",
    );
    let hint = one(
        t.service(state(
            now - 5000,
            Some("status.claude.com: HTTP 503"),
            vec![],
        )),
        "warn",
        "service status: could not be read - status.claude.com: HTTP 503",
    );
    assert!(hint.contains("overlay.log"), "{hint}");
    let old = now - 700_000;
    let hint = one(
        t.service(state(
            old,
            None,
            vec![provider(
                "Claude",
                "Claude Code",
                old,
                "operational",
                json!([]),
            )],
        )),
        "warn",
        "service status: could not be read - the last reading is over 10 minutes old",
    );
    assert!(hint.contains("overlay.log"), "{hint}");
    let ok = format!(
        "service status: all operational, checked {}",
        hh_mm(now - 5000)
    );
    one(t.service(state(now - 5000, None, vec![fine()])), "ok", &ok);
    let hint = one(
        t.service(state(now, None, vec![broken()])),
        "warn",
        &trouble,
    );
    assert_eq!(hint, link);
    let maintenance = claude("under_maintenance", json!([]));
    one(
        t.service(state(now, None, vec![maintenance])),
        "ok",
        "service status: Claude Code: under maintenance",
    );

    // a failed page beside a fresh reading clears nothing
    let why = Some("status.openai.com: HTTP 503");
    let hint = one(t.service(state(now, why, vec![broken()])), "warn", &trouble);
    assert_eq!(hint, link);
    let hint = one(
        t.service(state(now, why, vec![fine()])),
        "warn",
        "service status: all operational for what was read, but status.openai.com: HTTP 503",
    );
    assert!(hint.contains("overlay.log"), "{hint}");

    // two providers in trouble, a line each
    let codex = provider(
        "OpenAI",
        "Codex CLI",
        now - 5000,
        "partial_outage",
        json!([]),
    );
    let two = t.service(state(now, None, vec![broken(), codex]));
    assert_eq!(two.len(), 2, "{two:?}");
    assert!(two[0].1.starts_with(&trouble), "{two:?}");
    assert_eq!(
        two[1],
        (
            "warn".to_string(),
            "service status: Codex CLI: partial outage".to_string(),
            "https://status.openai.com".to_string()
        )
    );
}
