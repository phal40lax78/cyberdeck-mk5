//! The setup window's `ask` op and permit chats tick against the PowerShell
//! that wrote the answers: native/vectors/ask-change.json.
//! `claude` is a script that notes each
//! command and what config.json said as it ran, so the order of CLI calls
//! and writes is compared, not the lines alone.
#![cfg(windows)]

mod common;

use chatq_core::askchange::{self, Line};
use chatq_core::askhook::config::ask_config;
use chatq_core::askplugin::{Setup, Site, Want};
use chatq_core::config::read_config;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant};
use common::Report;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn scratch(name: &str, fl: Flavour) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/ask_change_vectors")
        .join(format!("{safe}_{}", common::edition(fl)));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("data")).expect("a scratch data/");
    root
}

/// `ask.on`, `ask.manual` and `permit.chats` as config.json has them.
fn state(config: &Path) -> String {
    let c: Value = fs::read_to_string(config)
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    let say = |block: &str, key: &str| match c.get(block).and_then(|b| b.get(key)) {
        None => "unset".to_string(),
        Some(Value::Null) => String::new(),
        Some(v) => v.to_string().trim_matches('"').to_lowercase(),
    };
    format!(
        "on={} manual={} chats={}",
        say("ask", "on"),
        say("ask", "manual"),
        say("permit", "chats")
    )
}

fn change(dir: &Path, i: &Value, fl: Flavour) -> Value {
    let p = Paths::new(dir.to_str().expect("a UTF-8 path"));
    let claude_home = dir.join("claude");
    fs::create_dir_all(&claude_home).expect("a claude home");
    fs::create_dir_all(p.ask_dir()).expect("data/ask");
    fs::write(p.config(), i["config"].to_string()).expect("config.json");
    if i["saver"] == true {
        fs::create_dir_all(p.setup_dir()).expect("data/setup");
        let choices = r#"{"format":1,"tokenSaver":"warn"}"#;
        fs::write(p.setup_dir().join("choices.json"), choices).expect("choices");
    }
    if i["managed"] == true {
        let settings = r#"{"allowManagedHooksOnly": true}"#;
        fs::write(claude_home.join("settings.json"), settings).expect("settings");
    }
    let mark = p.ask_dir().join("hook.json");
    if i["mark"] == true {
        fs::write(&mark, r#"{"version":"x"}"#).expect("hook.json");
    }
    let setup = Setup {
        paths: &p,
        version: "9.9.9",
        want: Want::default(),
        site: Site {
            root: &p.root,
            data: &p.data,
            exe: (i["native"] == true).then_some("C:\\Users\\me\\Chat\\bin\\chatqd.exe"),
        },
        claude_home: &claude_home,
        now: Instant::from_timestamp(1_800_000_000, 0).expect("a time"),
        fl,
    };
    let mut trace = Vec::new();
    let mut cli = |args: &[&str]| {
        let mut words = args.to_vec();
        if words.len() > 3 && words[2] == "add" {
            words[3] = "<plugin>";
        }
        let line = words.join(" ");
        trace.push(format!("{line} | {}", state(&p.config())));
        if let Some(cmd) = i["fail"]["cmd"].as_str()
            && line.starts_with(cmd)
        {
            let code = i["fail"]["code"].as_i64().expect("a code");
            let out = i["fail"]["out"].as_str().expect("words");
            return (i32::try_from(code).expect("a code"), out.to_string());
        }
        let out = match line.as_str() {
            "plugin list --json" => i["plugins"].as_str(),
            "plugin marketplace list --json" => i["markets"].as_str(),
            _ => None,
        };
        (0, out.unwrap_or_default().to_string())
    };
    let on = i["on"] == true;
    let ask_op = i["op"] == "ask";
    let lines: Vec<Line> = if ask_op {
        askchange::set_ask(&setup, &mut cli, on)
    } else {
        askchange::set_permit_chats(&setup, &mut cli, on)
    }
    .expect("done");
    let lines: Vec<Value> = lines
        .iter()
        .map(|l| json!({"text": l.text, "tone": l.tone, "code": l.code}))
        .collect();
    let after: Value = serde_json::from_str(
        fs::read_to_string(p.config())
            .expect("config.json")
            .trim_start_matches('\u{feff}'),
    )
    .expect("JSON");
    let plugin = dir.join("data").join("claude-plugin");
    let mut hooks = Vec::new();
    if let Ok(t) = fs::read_to_string(plugin.join("chatq-ask/hooks/hooks.json")) {
        let block: Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).expect("JSON");
        for event in ["PermissionRequest", "PostToolUse", "PreToolUse"] {
            for e in block["hooks"][event].as_array().into_iter().flatten() {
                let command = e["hooks"][0]["command"].as_str().expect("a command");
                let native = [
                    "ask-hook --root",
                    "permit-hook --root",
                    "checkpoint-hook --root",
                ]
                .iter()
                .any(|w| command.contains(w));
                let matcher = e["matcher"].as_str().expect("a matcher");
                let engine = if native { "native" } else { "other" };
                hooks.push(format!("{event} {matcher} {engine}"));
            }
        }
    }
    let mut got = json!({
        "lines": lines, "trace": trace, "ask": after["ask"], "permit": after["permit"],
        "hooks": hooks, "plugin": plugin.exists(), "mark": mark.exists(),
    });
    if ask_op {
        got["ok"] = json!(true);
        got["on"] = json!(ask_config(&read_config(&p.config(), fl), fl).on);
    }
    got
}

#[test]
fn ask_change_vectors() {
    let mut report = Report::new("ask-change.json");
    for case in common::load("ask-change") {
        let i = &case.input;
        for fl in case.flavours() {
            let dir = scratch(&case.name, fl);
            let got = change(&dir, i, fl);
            // PowerShell hooks in place of chatqd's are no more, so with no
            // chatqd the plugin's own side differs: `on` is refused with
            // nothing run or written, and `off` leaves config.json as
            // PowerShell does, with no hook of another engine
            if i["native"] != true && i["op"] == "ask" {
                let want = case.expect(fl);
                let right = if i["on"] == true {
                    got["lines"][0]["code"] == "ask-no-chatqd" && got["trace"] == json!([])
                } else {
                    ["ask", "permit", "on", "ok"]
                        .iter()
                        .all(|k| common::same(&got[*k], &want[*k]))
                        && !got["hooks"].to_string().contains("other")
                };
                if right {
                    report.pass();
                } else {
                    report.fail(&case, fl, &got);
                }
                continue;
            }
            report.check(&case, fl, &got);
        }
    }
    report.finish();
}

/// With chatqd not there, turning the question off leaves a plugin that
/// approvals still use: nothing of it is run, rewritten or removed.
#[test]
fn off_with_no_chatqd_leaves_the_approvals_plugin() {
    let dir = scratch("off keeps approvals", Flavour::Core);
    let p = Paths::new(dir.to_str().expect("a UTF-8 path"));
    let kept = dir.join("data/claude-plugin/chatq-ask/hooks/hooks.json");
    fs::create_dir_all(kept.parent().expect("a folder")).expect("the plugin");
    fs::write(&kept, "kept").expect("hooks.json");
    fs::write(p.config(), r#"{"ask":{"on":true},"permit":{"chats":true}}"#).expect("config.json");
    let setup = Setup {
        paths: &p,
        version: "9.9.9",
        want: Want::default(),
        site: Site {
            root: &p.root,
            data: &p.data,
            exe: None,
        },
        claude_home: &dir,
        now: Instant::from_timestamp(1_800_000_000, 0).expect("a time"),
        fl: Flavour::Core,
    };
    let mut ran = 0;
    let mut cli = |_: &[&str]| {
        ran += 1;
        (0, String::new())
    };
    askchange::set_ask(&setup, &mut cli, false).expect("done");
    assert_eq!(ran, 0);
    assert_eq!(fs::read_to_string(&kept).expect("kept"), "kept");
    assert!(!ask_config(&read_config(&p.config(), Flavour::Core), Flavour::Core).on);
}
