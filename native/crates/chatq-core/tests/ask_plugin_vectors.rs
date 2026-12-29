//! native/vectors/ask-plugin.json: [chatq_core::askplugin] against the frozen
//! answers of both PowerShells: the hooks' command lines, what the plugin
//! should hold, its version and the files written for it (native/SPEC.md
//! 5.5.3).
//! The hooks' decision is the case's: native names input.exe, else
//! PowerShell. The version is compared after its `<chatq version>-`.
//!
//! The vectors' paths are Windows ones, so they run only there; a Mac has a
//! case of its own.

#![cfg(any(windows, target_os = "macos"))]

#[cfg(windows)]
mod common;

use chatq_core::askplugin::{self, Site};
#[cfg(windows)]
use common::{Report, load, same};
use serde_json::{Value, json};

#[cfg(windows)]
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// PowerShell's text with the PowerShell line that stood behind chatqd's
/// turned into the nothing that stands there now.
#[cfg(windows)]
fn no_ps(v: &Value, ps: &str) -> Value {
    match v {
        Value::String(t) => t
            .replace(
                &format!("; exec {ps} -Checkpoint -Session $s -Sub $a"),
                "; exit 0",
            )
            .replace(&format!("; exec {ps}"), "; exit 0")
            .into(),
        Value::Array(a) => a.iter().map(|x| no_ps(x, ps)).collect(),
        Value::Object(m) => m
            .iter()
            .map(|(k, x)| (k.clone(), no_ps(x, ps)))
            .collect::<serde_json::Map<_, _>>()
            .into(),
        other => other.clone(),
    }
}

/// With chatqd in use, every text is PowerShell's but for what ran
/// PowerShell. With none, only the token saver's hook is there to write, and
/// PowerShell's other hooks are not.
#[cfg(windows)]
#[test]
fn every_plugin_text_as_powershell_writes_it_but_the_powershell_line() {
    let cases = load("ask-plugin");
    let mut report = Report::new("ask-plugin.json");
    for case in &cases {
        for fl in case.flavours() {
            let i = &case.input;
            let root = s(&i["root"]);
            let exe = (i["native"] == json!(true)).then(|| s(&i["exe"]));
            let site = Site {
                root,
                data: s(&i["data"]),
                exe,
            };
            let want = askplugin::wanted(&i["config"], i["saver"] == json!(true), fl).at(&site);
            let files = askplugin::plugin_files("9.9.9", want, &site);
            let expect = case.expect(fl);
            let ps = s(&expect["psLine"]);
            let wants = json!({"ask": want.ask, "checkpoint": want.checkpoint,
                "saver": want.saver, "permits": want.permits});
            let saver = json!(askplugin::saver_command(root));
            let Some(exe) = exe else {
                let mut old = expect["want"].clone();
                old["ask"] = json!(false);
                old["checkpoint"] = json!(false);
                old["permits"] = json!(false);
                // of PowerShell's hooks the token saver's alone is written,
                // as PowerShell writes it
                let hooks = &files[2].1["hooks"];
                let theirs = &expect["files"][2]["hooks"]["PreToolUse"];
                let only = if want.saver {
                    hooks.as_object().is_some_and(|h| h.len() == 1)
                        && same(&hooks["PreToolUse"], theirs)
                } else {
                    same(hooks, &json!({}))
                };
                if only && same(&wants, &old) && same(&saver, &expect["saverCommand"]) {
                    report.pass();
                } else {
                    report.fail(case, fl, format!("{wants} {saver} {hooks}"));
                }
                continue;
            };
            let got = json!({
                "want": wants,
                "askCommand": askplugin::ask_command(exe, root),
                "checkpointCommand": askplugin::checkpoint_command(exe, &site),
                "saverCommand": saver,
                "files": files.iter().map(|(_, f)| f).collect::<Vec<_>>(),
            });
            let mut old = serde_json::Map::new();
            for k in [
                "want",
                "askCommand",
                "checkpointCommand",
                "saverCommand",
                "files",
            ] {
                old.insert(k.into(), no_ps(&expect[k], ps));
            }
            let old = Value::Object(old);
            if same(&got, &old) {
                report.pass();
            } else {
                report.fail(case, fl, format!("\n    want {old}\n    got  {got}"));
            }
        }
    }
    report.finish();
}

/// A paired Mac with the checkpoint and the token saver asked for: the plugin
/// written there holds the question's hook and nothing that approves a tool.
#[cfg(target_os = "macos")]
#[test]
fn a_mac_plugin_is_the_questions_hook_alone() {
    let cfg = json!({"reply": {"on": true, "topic": {"value": "tt"},
        "key": {"value": "A".repeat(43)}}, "usage": {"checkpoint": 90}});
    let exe = "/Users/a/My Apps/chatq/bin/9.9.9/chatqd";
    let root = "/Users/a/My Apps/chatq";
    let site = Site {
        root,
        data: "/Users/a/My Apps/chatq/data",
        exe: Some(exe),
    };
    let fl = chatq_core::time::Flavour::Core;
    let want = askplugin::wanted(&cfg, true, fl).at(&site);
    assert!(want.ask && !want.checkpoint && !want.saver && !want.permits);
    let files = askplugin::plugin_files("9.9.9", want, &site);
    let hooks: &Value = &files[2].1["hooks"];
    let events: Vec<&String> = hooks.as_object().expect("hooks").keys().collect();
    assert_eq!(events, ["PermissionRequest"], "{hooks}");
    let asked = hooks["PermissionRequest"].as_array().expect("a list");
    assert_eq!(asked.len(), 1, "{hooks}");
    assert_eq!(asked[0]["matcher"], "AskUserQuestion");
    assert_eq!(
        asked[0]["hooks"][0]["command"],
        askplugin::ask_command(exe, root)
    );
}
