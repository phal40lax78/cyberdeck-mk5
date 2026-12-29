//! native/vectors/overlay-says.json: an
//! open's end in words ([says::open_balloon], [says::raise_words],
//! [says::open_say]), the row a key names ([says::find_row]), and the
//! panel's `opened` verbs carried out as the host loop carries them out
//! ([says::opened], then its events, unread dot and log line), against the
//! PowerShell host's answers under both flavours. One text differs on
//! purpose: PowerShell's `nostart` says its helper did not start, and there
//! is no helper here.

mod common;

use chatq_overlay_collect::host::events::Events;
use chatq_overlay_collect::host::says;
use chatq_overlay_collect::types::CiSet;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

/// The vector's now, 2026-10-29T03:00:00Z.
const NOW: i64 = 1_793_242_800_000;

fn code(c: &Value) -> i32 {
    c.as_i64().unwrap() as i32
}

fn opt(v: &Value) -> Option<&Value> {
    (!v.is_null()).then_some(v)
}

fn none(_: String) {}

/// The `nostart` text with PowerShell's words about its helper put back.
fn as_powershell(v: &mut Value) {
    match v {
        Value::String(s) if s.starts_with("new chat - could not open it;") => {
            *s = "new chat - its helper did not start; see data/logs/overlay.log".into();
        }
        Value::String(s) if s.starts_with("could not open ") => {
            *s = s.replace(" - see data/", " - its helper did not start; see data/");
        }
        Value::Array(a) => a.iter_mut().for_each(as_powershell),
        Value::Object(m) => m.values_mut().for_each(as_powershell),
        _ => {}
    }
}

/// As the host loop's -OnCycle share takes each verb.
fn opened(input: &Value, path: PathBuf) -> Value {
    let mut ev = Events::new(path, 1000);
    let mut unread = CiSet::new();
    for u in input["unread"].as_array().unwrap() {
        unread.insert(u.as_str().unwrap(), ());
    }
    let mut log = Vec::new();
    let mut said = Vec::new();
    for v in input["verbs"].as_array().unwrap() {
        let w: Vec<&str> = v.as_str().unwrap().split(' ').collect();
        let o = (w[0] == "opened")
            .then(|| says::opened(&w[1..], opt(&input["snap"]), opt(&input["before"])))
            .flatten();
        said.push(o.is_some());
        let Some(o) = o else { continue };
        if let Some(l) = o.log {
            log.push(l);
        }
        if let Some(sid) = &o.read {
            unread.remove(sid);
        }
        if let Some(b) = &o.balloon {
            ev.balloon(b, NOW, &mut none);
        }
        ev.said(&o.said, &o.about, NOW, &mut none);
    }
    let mut left: Vec<&str> = unread.keys().collect();
    left.sort_unstable();
    json!({ "said": said, "events": ev.value(), "unread": left, "log": log })
}

#[test]
fn overlay_says_vectors() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("overlay-says");
    let mut r = common::Report::new("overlay-says");
    for (i, case) in common::load("overlay-says").iter().enumerate() {
        let input = &case.input;
        for fl in case.flavours() {
            let codes = || input["codes"].as_array().into_iter().flatten().map(code);
            let got = match input["kind"].as_str().unwrap() {
                "codes" => codes()
                    .map(|c| json!({ "code": c, "balloon": says::open_balloon(c), "words": says::raise_words(c) }))
                    .collect(),
                "say" => codes()
                    .map(|c| {
                        let s = says::open_say(
                            input["title"].as_str().unwrap(),
                            input["state"].as_str().unwrap(),
                            c,
                        );
                        json!({ "kind": s.kind, "text": s.text, "tone": s.tone, "keep": s.keep })
                    })
                    .collect(),
                "find" => input["keys"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|k| {
                        says::find_row(opt(&input["snap"]), k.as_str().unwrap()).map(|r| {
                            chatq_core::json::to_ps_string(chatq_core::json::get(Some(r), "title"))
                        })
                    })
                    .map(|t| json!(t))
                    .collect(),
                "opened" => {
                    let dir = root.join(format!("{i}-{}", common::edition(fl)));
                    let _ = fs::remove_dir_all(&dir);
                    fs::create_dir_all(&dir).unwrap();
                    opened(input, dir.join("overlay-events.json"))
                }
                k => panic!("no kind '{k}'"),
            };
            let mut got = got;
            as_powershell(&mut got);
            r.check_ordered(case, fl, &got);
        }
    }
    r.finish();
}
