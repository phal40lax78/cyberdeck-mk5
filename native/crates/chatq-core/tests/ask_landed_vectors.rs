//! native/vectors/ask-landed.json (tests/vectors/ask-landed.ps1): what each
//! answer the phone sent came to ([chatq_core::asklanded::look]) against
//! Test-ChatqAskLanded, under both flavours: over a data folder the case's
//! input makes (the transcript, the hook's request files), the clock pinned
//! at the case's `now`, the zone UTC+9.

mod common;

use chatq_core::asklanded::look;
use chatq_core::fsx::read_json;
use chatq_core::paths::Paths;
use chatq_core::state::WatchState;
use chatq_core::time::Zone;
use chrono::{DateTime, FixedOffset, Utc};
use common::{Report, SEP, load, swap_seps, vector_paths};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn list<'a>(v: &'a Value, name: &str) -> &'a [Value] {
    v.get(name)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// W with the answers sent, in the encoding a step's `w` carries.
fn sent(input: &Value, dir: &str) -> WatchState {
    let pairs: Vec<Value> = list(input, "sent")
        .iter()
        .map(|e| {
            let answers: Vec<Value> = list(e, "answers")
                .iter()
                .map(|p| json!({"k": p[0], "v": p[1]}))
                .collect();
            let path = e["transcript"].as_str().map(|t| {
                let t = if cfg!(windows) {
                    t.to_string()
                } else {
                    swap_seps(t, r"\", "/")
                };
                t.replace("{D}", dir)
            });
            json!({"k": e["rid"], "v": {"_type": "hashtable", "Rid": e["rid"], "At": e["at"],
                "ToolUseId": e["toolUseId"], "Answers": answers, "Transcript": path,
                "SessionId": e["sessionId"], "Title": e["title"]}})
        })
        .collect();
    let mut w = WatchState::default();
    w.caches.insert("ChatqAskSent".into(), Value::Array(pairs));
    w
}

/// replies.log's lines with the stamp off, sorted.
fn log_lines(p: &Path) -> Vec<String> {
    let text = fs::read_to_string(p).unwrap_or_default();
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| l.split_once("  ").expect("a stamp").1.to_string())
        .collect();
    lines.sort();
    lines
}

#[test]
fn an_answer_landed_as_powershell_says() {
    let mut rep = Report::new("ask-landed");
    for (i, c) in load("ask-landed").iter().enumerate() {
        for fl in c.flavours() {
            let root =
                Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("ask-landed-{i}-{fl:?}"));
            let _ = fs::remove_dir_all(&root);
            let p = Paths::new(&root.to_string_lossy());
            fs::create_dir_all(p.ask_dir()).unwrap();
            let dir = root.to_string_lossy().replace(['\\', '/'], SEP);
            if c.input.get("chat").is_some() {
                let lines: Vec<&str> = list(&c.input, "chat")
                    .iter()
                    .map(|l| l.as_str().unwrap())
                    .collect();
                let end = if c.input.get("cut").is_some() {
                    ""
                } else {
                    "\n"
                };
                fs::write(root.join("chat.jsonl"), lines.join("\n") + end).unwrap();
            }
            for r in list(&c.input, "reqs") {
                let file = format!("{}.req.json", r["rid"].as_str().unwrap());
                fs::write(p.ask_dir().join(file), r["text"].as_str().unwrap()).unwrap();
            }
            let now = DateTime::parse_from_rfc3339(c.input["now"].as_str().unwrap())
                .unwrap()
                .with_timezone(&Utc);
            let zone = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
            let mut w = sent(&c.input, &dir);
            let looked = look(&p, &mut w, now, fl, zone);

            let mut left: Vec<String> = w.ask_sent().into_iter().map(|(rid, _)| rid).collect();
            left.sort();
            let mut outcomes: Vec<(&str, &str)> = looked
                .iter()
                .map(|l| (l.rid.as_str(), l.outcome.as_str()))
                .collect();
            outcomes.sort_unstable();
            let mut alerts: Vec<Value> = looked
                .iter()
                .filter_map(|l| l.say.as_ref())
                .map(|(text, chat)| {
                    let mut chat = chat.clone();
                    if let Some(path) = chat["path"].as_str() {
                        chat["path"] = json!(vector_paths(path.replace(&dir, "{D}")));
                    }
                    // chatqd's own part of the alert: Live::ask_landed
                    json!({"event": "reply", "text": text, "priority": 1, "loud": true,
                        "quick": false, "job": chat})
                })
                .collect();
            alerts.sort_by_key(|a| a["text"].as_str().map(str::to_string));
            let got = json!({
                "left": left,
                "outcomes": outcomes,
                "alerts": alerts,
                "log": log_lines(&p.log_dir().join("replies.log")),
                "missed": read_json(&p.ask_dir().join("missed.json"), fl),
            });
            rep.check(c, fl, &got);
            let _ = fs::remove_dir_all(&root);
        }
    }
    rep.finish();
}
