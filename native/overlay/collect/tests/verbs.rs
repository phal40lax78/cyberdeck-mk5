//! native/vectors/overlay-verbs.json (kept answers, no generator):
//! overlay-cmd's lines read by [verbs::read], words by [verbs::verb_arg],
//! and passes of verbs sorted by [verbs::group] into a [verbs::CommandList]
//! by the host loop's own [verbs::CommandList::hand_on] and
//! [verbs::CommandList::after_pass], overlay-ui.json's `done` read as the
//! host reads it, against the PowerShell host's answers under both
//! flavours. The row menu's `archive`, `read`, `unread`, `snooze` and
//! `unsnooze`, and the Slint console's `continue`, are the Rust host's own,
//! with no PowerShell twin: their cases
//! are answers Test-ChatOverlayVerbArg would refuse.

mod common;

use chatq_core::fsx;
use chatq_overlay_collect::host::verbs;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

fn ms(stamp: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(stamp)
        .unwrap_or_else(|e| panic!("{stamp}: {e}"))
        .timestamp_millis()
}

fn arg(a: &Value) -> String {
    match a {
        Value::String(s) => s.clone(),
        o => format!(
            "{}{}",
            o["pre"].as_str().unwrap_or_default(),
            o["fill"]
                .as_str()
                .unwrap()
                .repeat(o["count"].as_u64().unwrap() as usize)
        ),
    }
}

fn passes(input: &Value, dir: &std::path::Path, fl: chatq_core::time::Flavour) -> Value {
    let ui = dir.join("overlay-ui.json");
    let mut list = verbs::CommandList::default();
    let mut out = Vec::new();
    for p in input["passes"].as_array().unwrap() {
        let at = p["now"].as_str().unwrap();
        let now = ms(at);
        let text: String = p["verbs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| format!("{at} {}\n", v.as_str().unwrap()))
            .collect();
        match p.get("ui").and_then(Value::as_str) {
            Some(t) => fs::write(&ui, t).unwrap(),
            None => {
                let _ = fs::remove_file(&ui);
            }
        }
        let read = verbs::read(&text, now, fl);
        let mut b = verbs::group(read.clone());
        // the generator's Set-ChatqAutoContinue does not throw
        if b.auto.is_some() {
            b.switch_set();
        }
        list.hand_on(&b, now);
        let commands = list.value();
        let pass_now = list.after_pass(&b, fsx::read_json(&ui, fl).as_ref(), now);
        let ask = b.ask.as_ref().map(|a| {
            json!({
                "answer": if a.go { "continue" } else { "leave" },
                "keys": a.keys.clone().unwrap_or_else(|| vec!["saved".into()]),
            })
        });
        out.push(json!({
            "read": read,
            "stop": b.stop,
            "restart": b.restart,
            "auto": b.auto,
            "set": b.auto,
            "reload": b.reload,
            "refresh": b.refresh,
            "ask": ask,
            "commands": commands,
            "after": list.value(),
            "passNow": pass_now,
        }));
    }
    Value::Array(out)
}

#[test]
fn overlay_verbs_vectors() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("overlay-verbs");
    let mut r = common::Report::new("overlay-verbs");
    for (i, case) in common::load("overlay-verbs").iter().enumerate() {
        let input = &case.input;
        for fl in case.flavours() {
            let got = match input["kind"].as_str().unwrap() {
                "lines" => json!(verbs::read(
                    input["text"].as_str().unwrap(),
                    ms(input["now"].as_str().unwrap()),
                    fl
                )),
                "arg" => {
                    let verb = input["verb"].as_str().unwrap();
                    input["args"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|a| Value::Bool(verbs::verb_arg(verb, &arg(a))))
                        .collect()
                }
                "passes" => {
                    let dir = root.join(format!("{i}-{}", common::edition(fl)));
                    let _ = fs::remove_dir_all(&dir);
                    fs::create_dir_all(&dir).unwrap();
                    passes(input, &dir, fl)
                }
                k => panic!("no kind '{k}'"),
            };
            r.check_ordered(case, fl, &got);
        }
    }
    r.finish();
}
