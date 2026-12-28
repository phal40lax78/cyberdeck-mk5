//! native/vectors/ask-view.json: [chatq_core::askview] against src/ask.ps1's
//! Get-ChatqAskView, under both PowerShells. Each case writes its transcript
//! and its `data/ask/` under a folder of its own. The zone is UTC.
//!
//! The PowerShell paths are Windows ones, so this runs only there.

#![cfg(windows)]

mod common;

use chatq_core::askhook::leftovers::read_requests;
use chatq_core::askview::{Inputs, view};
use chatq_core::json::to_ps_string;
use chatq_core::replyconfig;
use chatq_core::time::{Flavour, Zone, parse_stamp};
use chrono::FixedOffset;
use common::{Case, Report, load};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

/// `%<letter><n>%` is that letter n times, as Expand-NvAv does it.
fn expand(text: &str) -> String {
    let mut parts = text.split('%');
    let mut out = parts.next().unwrap_or("").to_string();
    let mut rest: Vec<&str> = parts.collect();
    rest.reverse();
    while let Some(p) = rest.pop() {
        let mut chars = p.chars();
        let letter = chars.next().filter(char::is_ascii_lowercase);
        match (letter, chars.as_str().parse::<usize>()) {
            (Some(c), Ok(n)) if !rest.is_empty() => {
                out.extend(std::iter::repeat_n(c, n));
                out.push_str(rest.pop().unwrap_or(""));
            }
            _ => {
                out.push('%');
                out.push_str(p);
            }
        }
    }
    out
}

fn run(report: &mut Report, case: &Case, fl: Flavour, data: &Path) {
    let i = &case.input;
    let _ = fs::remove_dir_all(data);
    let ask_dir = data.join("ask");
    fs::create_dir_all(&ask_dir).expect("an ask folder");
    let session = i["session"].as_str().unwrap_or("");
    let path = data.join(format!("{session}.jsonl"));
    if let Some(lines) = i["lines"].as_array() {
        let lines: Vec<&str> = lines.iter().filter_map(Value::as_str).collect();
        fs::write(&path, expand(&(lines.join("\n") + "\n"))).expect("a transcript");
    }
    for r in i["requests"].as_array().into_iter().flatten() {
        let rid = r["rid"].as_str().unwrap_or("");
        fs::write(
            ask_dir.join(format!("{rid}.req.json")),
            expand(&r.to_string()),
        )
        .expect("a request");
    }
    let cfg: Value = serde_json::from_str(i["config"].as_str().unwrap_or("{}")).expect("config");
    let now = parse_stamp("2026-10-15T05:00:00.000Z", fl).expect("a clock");
    let zone = Zone::Fixed(FixedOffset::east_opt(0).unwrap());
    let requests: Vec<Value> = read_requests(&ask_dir, fl)
        .into_iter()
        .map(|(_, r)| r)
        .collect();
    let alive: Vec<String> = i["alive"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| to_ps_string(Some(v)))
        .collect();
    let inputs = Inputs {
        session_id: session,
        path: &path,
        links: replyconfig::read_in(&cfg, now, fl, zone).links,
        cfg: &cfg,
        requests: &requests,
        now,
        fl,
        zone,
    };
    let got = view(&inputs, &|r: &Value| {
        alive.contains(&to_ps_string(r.get("rid")))
    });
    report.check(case, fl, &json!({"view": got}));
}

#[test]
fn every_view_as_powershell_makes_it() {
    let cases = load("ask-view");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/ask_view_vectors");
    let mut report = Report::new("ask-view.json");
    for (i, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            run(
                &mut report,
                case,
                fl,
                &root.join(format!("{i:03}-{}", common::edition(fl))),
            );
        }
    }
    report.finish();
}
