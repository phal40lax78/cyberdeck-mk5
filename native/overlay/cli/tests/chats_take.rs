//! chatrm, chatarchive, chatrestore and chatclean as they are run: the built
//! program over scratch homes. Its bin under the test root is a folder
//! there, its processes are those procs.json lists, and its agy is the
//! test's own or none.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime};

const A: &str = "aaaaaaaa-1111-4222-8333-000000000001";
const B: &str = "bbbbbbbb-1111-4222-8333-000000000002";
const C: &str = "cccccccc-1111-4222-8333-000000000003";

struct Home {
    root: PathBuf,
    agy: Option<PathBuf>,
}

struct Ran {
    code: i32,
    out: String,
    err: String,
}

fn scratch(name: &str) -> Home {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("chats-take-{name}"));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("tool/data")).expect("data");
    Home { root, agy: None }
}

impl Home {
    fn file(&self, rel: &str, text: &str) -> PathBuf {
        let p = self.root.join(rel);
        fs::create_dir_all(p.parent().expect("dir")).expect("dir");
        fs::write(&p, text).expect("write");
        p
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.root.join(rel)).unwrap_or_default()
    }

    fn there(&self, rel: &str) -> bool {
        self.root.join(rel).exists()
    }

    fn run(&self, cmd: &str, args: Value) -> Ran {
        let text = |rel: &str| self.root.join(rel).to_string_lossy().into_owned();
        let request = json!({
            "v": 1, "cmd": cmd, "args": args, "root": text("tool"),
            "cwd": text("proj"), "claude": text("claude"), "ps": "core",
        });
        let mut c = Command::new(env!("CARGO_BIN_EXE_chatq-cli"));
        c.args(["--req", &URL_SAFE_NO_PAD.encode(request.to_string())])
            .env("CHATQ_CLI_TEST_ROOT", &self.root)
            .env("USERPROFILE", &self.root)
            .env("HOME", &self.root)
            .env("APPDATA", self.root.join("appdata"))
            .env("LOCALAPPDATA", self.root.join("local"))
            .env("CLAUDE_CONFIG_DIR", self.root.join("claude"))
            .env("CODEX_HOME", self.root.join("codex"))
            .env("COPILOT_HOME", self.root.join("copilot"))
            .env("GEMINI_CLI_HOME", &self.root)
            .env("CHAT_CODE_USER", self.root.join("code"))
            .env_remove("CHATQ_ANTIGRAVITY");
        if let Some(agy) = &self.agy {
            c.env("CHATQ_ANTIGRAVITY", agy);
        }
        let out = c.output().expect("chatq-cli");
        Ran {
            code: out.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&out.stdout).into_owned(),
            err: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    /// A Claude chat with a message.
    fn chat(&self, id: &str, title: &str) -> PathBuf {
        self.file(
            &claude(id),
            &format!(
                "{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"hi\"}}}}\n{}",
                title_line(id, title)
            ),
        )
    }

    /// The processes: VS Code itself, and `more`.
    fn procs(&self, more: &[(u32, &str)]) {
        let code = if cfg!(target_os = "macos") {
            "Electron"
        } else {
            "Code"
        };
        let mut all = vec![json!({"pid": 1000, "parent": 1, "name": code})];
        for (pid, name) in more {
            let name = if *name == "Code" { code } else { *name };
            all.push(json!({"pid": pid, "parent": 1, "name": name}));
        }
        self.file("procs.json", &Value::from(all).to_string());
    }

    /// A window's open-tabs file: its labels, and the chats it names as tabs.
    fn window(&self, pid: u32, name: &str, label: &str, tabs: &[&str]) {
        let tabs: Vec<Value> = tabs
            .iter()
            .map(|id| json!({"sessionId": id, "label": label, "cwd": "c"}))
            .collect();
        self.file(
            &format!("tool/data/open-tabs/{pid}.json"),
            &json!({"window": name, "labels": [label], "tabs": tabs}).to_string(),
        );
    }

    fn live(&self, id: &str, status: &str) {
        self.file(
            "claude/sessions/7.json",
            &json!({"pid": 7, "sessionId": id, "status": status,
                    "kind": "interactive", "entrypoint": "claude-vscode"})
            .to_string(),
        );
    }

    fn reload(&self) -> Value {
        serde_json::from_str(&self.read("tool/data/reload-request")).expect("a reload request")
    }
}

fn claude(id: &str) -> String {
    format!("claude/projects/p/{id}.jsonl")
}

fn title_line(id: &str, title: &str) -> String {
    format!("{{\"type\":\"ai-title\",\"aiTitle\":\"{title}\",\"sessionId\":\"{id}\"}}\n")
}

/// The session ids a request's closeTabs names, sorted.
fn closed(req: &Value) -> Vec<String> {
    let mut ids: Vec<String> = req["closeTabs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["sessionId"].as_str().map(str::to_string))
        .collect();
    ids.sort();
    ids
}

fn aged(path: &std::path::Path, days: u64) {
    fs::File::options()
        .write(true)
        .open(path)
        .expect("open")
        .set_modified(SystemTime::now() - Duration::from_secs(days * 86400))
        .expect("age");
}

fn by_id(id: &str) -> Value {
    json!({"Target": [id], "Force": true, "NoWait": true})
}

// ---------------------------------------------------------- the other AIs

#[test]
fn a_gemini_chat_is_not_archived_nor_taken_for_a_near_id() {
    let b = scratch("gemini");
    let rel = ".gemini/tmp/app/chats/session-2026-12-01T10-00-aaaaaaaa.jsonl";
    b.file(
        rel,
        &format!(
            "{{\"sessionId\":\"{A}\"}}\n{{\"type\":\"user\",\"content\":\"plain gemini question\"}}\n"
        ),
    );
    let got = b.run("chatarchive", by_id(A));
    assert!(
        got.out.contains("not archived yet"),
        "{} {}",
        got.out,
        got.err
    );
    assert!(got.code == 1 && b.there(rel));
    let got = b.run("chatrm", by_id("aaaaaaaa-1111-4222-8333-000000000009"));
    assert!(
        got.err.contains("no transcript for"),
        "{} {}",
        got.out,
        got.err
    );
    assert!(b.there(rel) && !b.there("bin"));
}

#[test]
fn a_copilot_cli_chat_is_not_archived() {
    let b = scratch("copilot-cli");
    let rel = format!("copilot/session-state/{A}/events.jsonl");
    b.file(
        &rel,
        "{\"type\":\"user.message\",\"data\":{\"content\":\"hi\"}}\n",
    );
    let got = b.run("chatarchive", by_id(A));
    assert!(
        got.out.contains("/session delete"),
        "{} {}",
        got.out,
        got.err
    );
    assert!(got.code == 1 && b.there(&rel));
}

/// An antigravity CLI chat, its database beside it when `db`.
fn agy_chat(b: &Home, db: bool) -> String {
    let rel = format!(".gemini/antigravity-cli/brain/{A}/.system_generated/logs/transcript.jsonl");
    b.file(&rel, "{\"type\":\"USER_INPUT\",\"content\":\"ask agy\"}\n");
    let conversations = ".gemini/antigravity-cli/conversations";
    b.file(&format!("{conversations}/{B}.db"), "x");
    if db {
        b.file(&format!("{conversations}/{A}.db"), "x");
    }
    rel
}

/// An agy of the test's own that leaves a mark, then does `then`.
fn fake_agy(b: &mut Home, then: &str) {
    let exe = b.file(
        "agy/agy.cmd",
        &format!("@echo off\r\n>\"%~dp0ran.txt\" echo %*\r\n{then}\r\n"),
    );
    b.agy = Some(exe);
}

#[test]
fn an_antigravity_chat_is_not_archived() {
    let mut b = scratch("agy-archive");
    let rel = agy_chat(&b, true);
    fake_agy(&mut b, "exit /b 0");
    let got = b.run("chatarchive", by_id(A));
    assert!(
        got.out.contains("chatrm deletes one, through agy"),
        "{} {}",
        got.out,
        got.err
    );
    assert!(got.code == 1 && b.there(&rel) && !b.there("agy/ran.txt"));
}

#[cfg(windows)]
#[test]
fn a_delete_of_only_an_agy_chat_asks_no_reload() {
    let mut b = scratch("agy-advice");
    let rel = agy_chat(&b, true);
    fake_agy(&mut b, "exit /b 0");
    b.procs(&[]);
    let got = b.run("chatrm", by_id(A));
    assert!(got.code == 0 && !b.there(&rel), "{} {}", got.out, got.err);
    assert!(b.there("agy/ran.txt"));
    assert!(!got.out.contains("reload to see it go"), "{}", got.out);
    assert!(!b.there("tool/data/reload-request"));
}

#[cfg(windows)]
#[test]
fn an_agy_chat_found_by_title_with_nothing_left_in_agy_goes_quietly() {
    let mut b = scratch("agy-gone");
    let rel = agy_chat(&b, false);
    fake_agy(&mut b, "echo conversation not found 1>&2\r\nexit /b 1");
    let got = b.run(
        "chatrm",
        json!({"Target": ["ask agy"], "Force": true, "NoWait": true, "AllProjects": true}),
    );
    assert!(got.code == 0 && !b.there(&rel), "{} {}", got.out, got.err);
    assert!(b.there("agy/ran.txt"));
    assert!(!got.out.contains("may still list it"), "{}", got.out);
}

// ------------------------------------------------------------- the windows

#[test]
fn two_chats_go_in_one_request_naming_every_window_that_had_them() {
    let b = scratch("two");
    b.chat(A, "alpha one");
    b.chat(B, "beta two");
    b.procs(&[(4242, "Code"), (4343, "Code")]);
    b.window(4242, "w1", "alpha one", &[A, B]);
    b.window(4343, "w2", "alpha one", &[A]);
    // its host is gone
    b.window(999, "old", "alpha one", &[A]);
    let got = b.run(
        "chatrm",
        json!({"Target": [A, B], "Force": true, "NoWait": true}),
    );
    assert!(got.code == 0, "{} {}", got.out, got.err);
    assert!(!b.there(&claude(A)) && !b.there(&claude(B)));
    let req = b.reload();
    assert_eq!(closed(&req), [A, A, B]);
    assert!(req.get("sessionId").is_none() && req.get("hostPids").is_none());
    assert!(!b.there("tool/data/open-tabs/999.json"));
    assert!(!got.out.contains("may still be open"), "{}", got.out);
}

#[test]
fn a_shared_label_no_window_answers_for_is_said() {
    let b = scratch("shared");
    b.chat(A, "alpha one");
    b.procs(&[(4242, "Code")]);
    b.window(4242, "w1", "alpha one", &[]);
    let got = b.run("chatrm", by_id(A));
    assert!(
        got.code == 0 && !b.there(&claude(A)),
        "{} {}",
        got.out,
        got.err
    );
    assert!(
        got.out.contains("its tab in w1 may still be open"),
        "{}",
        got.out
    );
    assert!(!b.there("tool/data/close-request"));
}

#[test]
fn chatclean_names_a_ghosts_tab_and_says_a_shared_one() {
    let b = scratch("ghosts");
    b.file(&claude(A), &title_line(A, "ghost tabbed"));
    b.file(&claude(B), &title_line(B, "ghost shared"));
    b.procs(&[(4242, "Code"), (4343, "Code")]);
    b.window(4242, "w1", "ghost tabbed", &[A]);
    b.window(4343, "w2", "ghost shared", &[]);
    let got = b.run("chatclean", json!({"Force": true}));
    assert!(got.code == 0, "{} {}", got.out, got.err);
    assert!(!b.there(&claude(A)) && !b.there(&claude(B)));
    assert!(
        got.out.contains("its tab in w2 may still be open"),
        "{}",
        got.out
    );
    assert!(!got.out.contains("its tab in w1"), "{}", got.out);
    assert_eq!(closed(&b.reload()), [A]);
}

#[test]
fn chatclean_lists_a_hidden_chat_again_once_it_is_idle() {
    let b = scratch("relist");
    let long = "A".repeat(70000);
    let hidden = |id: &str, title: &str, first: &str| {
        format!(
            "{{{first}\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"{long}\"}}}}\n{}{{\"type\":\"user\",\"entrypoint\":\"sdk-cli\",\"message\":{{\"role\":\"user\",\"content\":\"x\"}}}}\n",
            title_line(id, title)
        )
    };
    b.file(&claude(A), &hidden(A, "far one", ""));
    let side = hidden(B, "side one", "\"isSidechain\":true,");
    b.file(&claude(B), &side);
    b.chat(C, "plain one");
    let plain = b.read(&claude(C));
    b.live(A, "busy");
    b.procs(&[(7, "claude")]);
    let got = b.run("chatclean", json!({}));
    assert!(got.out.contains("in use now"), "{} {}", got.out, got.err);
    assert!(got.out.contains("far one"), "{}", got.out);
    assert!(!got.out.contains("side one"), "{}", got.out);
    assert!(!b.read(&claude(A)).contains("chatq-listed"));

    fs::remove_file(b.root.join("claude/sessions/7.json")).expect("gone");
    b.procs(&[]);
    let got = b.run("chatclean", json!({}));
    assert!(
        got.out.contains("listed again in Claude Code: far one"),
        "{} {}",
        got.out,
        got.err
    );
    let got = b.run("chatclean", json!({}));
    assert!(!got.out.contains("listed again"), "{}", got.out);
    assert_eq!(b.read(&claude(A)).matches("chatq-listed").count(), 1);
    assert_eq!(b.read(&claude(B)), side);
    assert_eq!(b.read(&claude(C)), plain);
}

// ------------------------------------------------------------- the archive

#[test]
fn an_idle_chat_in_a_window_is_archived_and_restored() {
    let b = scratch("archive-restore");
    b.chat(A, "alpha one");
    b.live(A, "idle");
    b.procs(&[(7, "claude"), (4242, "Code")]);
    b.window(4242, "w1", "alpha one", &[A]);
    let got = b.run("chatarchive", by_id(A));
    assert!(
        got.code == 0 && !b.there(&claude(A)),
        "{} {}",
        got.out,
        got.err
    );
    let req = b.reload();
    assert_eq!(req["kind"], "archived");
    assert_eq!(closed(&req), [A]);

    let got = b.run("chatrestore", json!({}));
    assert!(got.out.contains("alpha one"), "{} {}", got.out, got.err);
    let got = b.run("chatrestore", json!({"Target": ["alpha one"]}));
    assert!(
        got.out.contains("restored alpha one"),
        "{} {}",
        got.out,
        got.err
    );
    assert!(b.there(&claude(A)));
    assert!(!b.read("tool/data/rewritten.txt").contains(A));
    assert!(b.read("tool/data/chat-index.csv").contains(A));
}

/// `A` written 40 days ago, `B` now.
fn old_and_fresh(name: &str) -> Home {
    let b = scratch(name);
    aged(&b.chat(A, "old one"), 40);
    b.chat(B, "fresh one");
    b
}

#[test]
fn older_than_with_what_if_lists_the_idle_chat_alone() {
    let b = old_and_fresh("older-whatif");
    let got = b.run("chatarchive", json!({"OlderThan": 30, "WhatIf": true}));
    assert!(got.code == 0, "{} {}", got.out, got.err);
    assert!(got.out.contains("over 30 days"), "{}", got.out);
    assert!(
        got.out.contains("old one") && !got.out.contains("fresh one"),
        "{}",
        got.out
    );
    assert!(b.there(&claude(A)) && b.there(&claude(B)));

    let got = b.run("chatarchive", json!({"OlderThan": 90, "Force": true}));
    assert!(
        got.out.contains("no chats idle over 90 days"),
        "{} {}",
        got.out,
        got.err
    );
    assert!(got.code == 0 && b.there(&claude(A)));

    let got = b.run(
        "chatarchive",
        json!({"OlderThan": 30, "Provider": ["codex"], "Force": true}),
    );
    assert!(
        got.err.contains("-OlderThan archives Claude chats only"),
        "{}",
        got.err
    );
    assert_eq!(got.err.trim().lines().count(), 1, "{}", got.err);
    assert!(got.code == 1 && b.there(&claude(A)));
}

#[test]
fn claudes_cleanup_days_are_a_positive_whole_number_or_thirty() {
    let b = old_and_fresh("older-days");
    for (value, days) in [
        ("7", 7),
        ("0", 30),
        ("-3", 30),
        ("2.5", 30),
        ("\"9\"", 30),
        ("true", 30),
        ("null", 30),
        ("no json", 30),
    ] {
        b.file(
            "claude/settings.json",
            &format!("{{\"cleanupPeriodDays\":{value}}}"),
        );
        let got = b.run("chatarchive", json!({"OlderThan": 30, "WhatIf": true}));
        let want = format!("idle over {days} days (cleanupPeriodDays");
        assert!(got.out.contains(&want), "{value}: {} {}", got.out, got.err);
    }
}

#[test]
fn older_than_under_force_archives_the_idle_chat_and_it_comes_back() {
    let b = old_and_fresh("older-force");
    let got = b.run(
        "chatarchive",
        json!({"OlderThan": 30, "Force": true, "NoWait": true}),
    );
    assert!(got.code == 0, "{} {}", got.out, got.err);
    assert!(!b.there(&claude(A)) && b.there(&claude(B)));
    let got = b.run("chatrestore", json!({"Target": ["old one"]}));
    assert!(
        got.code == 0 && b.there(&claude(A)),
        "{} {}",
        got.out,
        got.err
    );
}
