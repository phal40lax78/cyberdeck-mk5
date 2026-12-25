//! native/vectors/auto-streak.json: [autostreak] against src/auto-continue.ps1's
//! Step-ChatqAutoStreak and Get-ChatqAutoStopText, under both PowerShells.
//!
//! The PowerShell side stands in for Get-ChatqLastTurn (a turn the case
//! scripts, or none, or a throw) and records it and the watcher.log line;
//! this side answers the same calls, in order. The file is compared as the
//! values it holds, never as text (5.1 and pwsh 7 space ConvertTo-Json
//! differently), with the names of its chats and streak in the order they
//! were written.
//!
//! The PowerShell paths are Windows ones, so this runs only there.

#![cfg(windows)]

mod common;

use chatq_core::autostreak::{self, Last};
use chatq_core::fsx;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Zone, date_of_in};
use chrono::FixedOffset;
use common::{Case, Report, load};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

/// The generator's zone, Korea Standard Time.
fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

/// A case's folder, made empty: the data folder's parent, as Paths::new
/// takes it.
fn fresh(dir: &Path) -> Paths {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let root = dir.to_str().unwrap().replace('/', "\\");
    let p = Paths::new(&root);
    fs::create_dir_all(&p.data).unwrap();
    p
}

/// The turn a case scripts, or None for `none` and `throws` (which the
/// step's `try` makes no turn).
fn scripted(last: &Value, fl: Flavour) -> Option<Last> {
    if last["kind"] != "turn" {
        return None;
    }
    let at = last["at"].as_str().map(|s| json!(s));
    Some(Last {
        limit: last["limit"] == true,
        overloaded: last["overloaded"] == true,
        uuid: last["uuid"].as_str().unwrap_or_default().to_string(),
        at: date_of_in(at.as_ref(), fl, zone()),
    })
}

fn names(v: &Value, key: &str) -> Value {
    match v.get(key) {
        Some(Value::Object(m)) => json!(m.keys().collect::<Vec<_>>()),
        _ => json!([]),
    }
}

fn run_streak(p: &Paths, fl: Flavour, input: &Value) -> Value {
    if let Some(t) = input["config"].as_str() {
        fs::write(p.config(), t).unwrap();
    }
    if let Some(t) = input["auto"].as_str() {
        fs::write(p.auto_state(), t).unwrap();
    }
    let before = fs::read_to_string(p.auto_state()).ok();
    // held until the step is over, so it waits its 3 s out
    let _held = (input["hold"] == true).then(|| fsx::try_lock(&p.auto_lock()).unwrap());
    let mut calls: Vec<Value> = Vec::new();
    let got = {
        let mut last = |path: &str| {
            calls.push(json!({"call": "Get-ChatqLastTurn", "path": path}));
            scripted(&input["last"], fl)
        };
        autostreak::step(p, fl, zone(), &input["job"], &mut last)
    };
    if let Some(line) = &got.line {
        calls.push(json!({"call": "Write-ChatqWatchLog", "text": line}));
    }
    let after = fs::read_to_string(p.auto_state()).ok();
    let file = after.as_deref().map(|t| {
        serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}'))
            .unwrap_or_else(|e| panic!("the file does not read back: {e}\n{t}"))
    });
    json!({
        "returned": got.stopped,
        "calls": calls,
        "written": after != before,
        "file": file.clone().unwrap_or(Value::Null),
        "chatNames": file.as_ref().map_or(json!([]), |f| names(f, "chats")),
        "streakNames": file.as_ref().map_or(json!([]), |f| names(f, "streak")),
    })
}

fn run(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    let input = &case.input;
    let p = fresh(dir);
    let got = match input["kind"].as_str().unwrap() {
        "streak" => run_streak(&p, fl, input),
        "text" => json!({ "value": autostreak::stop_text(&input["job"]) }),
        k => return report.fail(case, fl, format!("no kind '{k}'")),
    };
    report.check_ordered(case, fl, &got);
}

#[test]
fn every_auto_streak_as_powershell_steps_it() {
    let cases = load("auto-streak");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/auto_streak_vectors");
    let mut report = Report::new("auto-streak.json");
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
