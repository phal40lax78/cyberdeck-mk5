//! native/vectors/run-state.json: [runstate] against src/chatrm.ps1's
//! Write-ChatRunState (the file's text, byte for byte) and src/watcher.ps1's
//! Get-ChatqAwayAtEnd, Set-ChatqJobDeferred, Undo-ChatqJobStart and
//! Stop-ChatqCancelledStart, under both PowerShells. The write also saves
//! the job's file in data/run-states and prunes it (`files`), and
//! Read-ChatRunState reads it back by job or all (`read`).
//!
//! The PowerShell side stands in for what each function calls (the job's
//! completion, state move and save, the alert, the log lines), and the
//! answer is those calls in order, the job after and what the function
//! returned. [runstate]'s functions answer what the caller then does, so
//! this runner turns each answer into the same calls. The data folder (`%D%`)
//! and every GUID (`%ID%`) are masked out of the state file's text on both
//! sides.
//!
//! The PowerShell paths are Windows ones, so this runs only there.

#![cfg(windows)]

mod common;

use chatq_core::json::{get, to_ps_string};
use chatq_core::paths::{Paths, join};
use chatq_core::permitrun::json_text;
use chatq_core::runstate::{
    self, CancelledStart, Deferral, Phase, Run, Stamp, Wait, Was, away_at_end, cancelled_start,
    defer, undo_start,
};
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report, load};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

/// `[guid]::NewGuid()`, as this side makes one.
const GUID: &str = "0c7b4a52-9e1d-4f3a-8b6c-2d5e7f901a34";

/// The generator's zone, Korea Standard Time.
fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

fn utc(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

/// A case's folder, made empty: the data folder's parent, as Paths::new
/// takes it.
fn fresh(dir: &Path) -> Paths {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let root = dir.to_str().unwrap().replace('/', "\\");
    assert!(
        !root.contains(['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}']),
        "the test folder holds a single quote: {root}"
    );
    let p = Paths::new(&root);
    fs::create_dir_all(&p.data).unwrap();
    p
}

/// The generator's `Hide-NvRsText`: the data folder as the JSON text holds
/// it, then every GUID.
fn hide(text: &str, data: &str, fl: Flavour) -> String {
    let j = json_text(&json!(data), fl);
    let t = text.replace(&j[1..j.len() - 1], "%D%");
    let mut out = String::new();
    let mut rest = t.as_str();
    while let Some(at) = find_guid(rest) {
        out.push_str(&rest[..at]);
        out.push_str("%ID%");
        rest = &rest[at + GUID.len()..];
    }
    out.push_str(rest);
    out
}

/// Where the next `8-4-4-4-12` lowercase hex group starts.
fn find_guid(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let shape = [8, 4, 4, 4, 12];
    (0..b.len()).find(|&i| {
        let mut at = i;
        for (k, n) in shape.iter().enumerate() {
            if k > 0 {
                if b.get(at) != Some(&b'-') {
                    return false;
                }
                at += 1;
            }
            for _ in 0..*n {
                match b.get(at) {
                    Some(c) if c.is_ascii_digit() || (b'a'..=b'f').contains(c) => at += 1,
                    _ => return false,
                }
            }
        }
        true
    })
}

fn opt_str(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

/// The case's own `write`: the job, phase and run as the generator gives
/// them, the id it returned.
fn write_case(p: &Paths, fl: Flavour, input: &Value) -> String {
    let job = &input["job"];
    let read = input["read"] == true;
    let id = to_ps_string(get(Some(job), "id"));
    // the file the job was read from: the job's own name, or the one the
    // generator wrote it to; a job held since the start has no file yet
    let file = match (read, input["jobFile"].as_str()) {
        (true, Some(f)) => f.to_string(),
        _ => format!("{id}.json"),
    };
    let r = &input["run"];
    let run = Run {
        host_pids: r["hostPids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_i64().unwrap() as i32)
            .collect(),
        old_process: opt_str(&r["oldProcess"]).unwrap_or_default(),
        away: r["away"].as_bool(),
        beside: opt_str(&r["beside"]),
        handover_id: opt_str(&r["handoverId"]),
        tab_closed: false,
    };
    let phase = match input["phase"].as_str().unwrap() {
        "handover" => Phase::Handover,
        "running" => Phase::Running,
        _ => Phase::Ended,
    };
    let at = Stamp {
        id: GUID.to_string(),
        runner_pid: u32::try_from(input["runnerPid"].as_i64().unwrap()).unwrap(),
        now: utc(input["now"].as_str().unwrap()),
        zone: zone(),
        job_path: join(&p.queue, &file),
        read,
    };
    runstate::write(p, fl, job, phase, &run, &at)
}

fn run_state(p: &Paths, fl: Flavour, input: &Value) -> Value {
    let got = write_case(p, fl, input);
    let bytes = fs::read(p.run_state()).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    let in_file = text
        .split("\"id\":\"")
        .nth(1)
        .and_then(|t| t.split('"').next())
        .map(str::to_string);
    json!({
        "text": hide(&text, &p.data, fl),
        "bom": bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
        "idIsGuid": find_guid(&got) == Some(0) && got.len() == GUID.len(),
        "idReturned": in_file.as_deref() == Some(got.as_str()),
    })
}

/// What a case starts with: `files` (name and text) in data/run-states, and
/// `slot` (text, or null for none) as data/run-state.
fn seed(p: &Paths, input: &Value) {
    for (name, text) in input["files"].as_object().into_iter().flatten() {
        let f = p.run_states_dir().join(name);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(f, text.as_str().unwrap()).unwrap();
    }
    if let Some(t) = input["slot"].as_str() {
        fs::write(p.run_state(), t).unwrap();
    }
}

/// A write over a seeded folder: every file it leaves, and the slot.
fn run_files(p: &Paths, fl: Flavour, input: &Value) -> Value {
    seed(p, input);
    write_case(p, fl, input);
    let mut names: Vec<String> = fs::read_dir(p.run_states_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort_by_key(|n| n.to_ascii_uppercase());
    let text = |f: &Path| hide(&fs::read_to_string(f).unwrap(), &p.data, fl);
    let files: serde_json::Map<String, Value> = names
        .iter()
        .map(|n| (n.clone(), json!(text(&p.run_states_dir().join(n)))))
        .collect();
    json!({ "files": files, "slot": text(&p.run_state()) })
}

/// `Read-ChatRunState` over a seeded folder, `-JobId` or none: the `id`s of
/// what it gives, in its order.
fn run_read(p: &Paths, fl: Flavour, input: &Value) -> Value {
    seed(p, input);
    let got: Vec<Value> = match input["jobId"].as_str() {
        Some(j) => runstate::read(p, fl, j).into_iter().collect(),
        None => runstate::read_all(p, fl, zone()),
    };
    json!({ "ids": got.iter().map(|v| v["id"].clone()).collect::<Vec<_>>() })
}

fn run_away(input: &Value) -> Value {
    let away = match input["away"].as_str().unwrap() {
        "true" => Ok(true),
        "false" => Ok(false),
        _ => Err("the idle clock cannot be read".to_string()),
    };
    json!({ "value": away_at_end(input["atStart"].as_bool(), away) })
}

fn complete(result: &Value, why: &str, existing: bool) -> Value {
    json!({
        "call": "Complete-ChatqJob", "state": "failed",
        "result": {"kind": result["kind"], "reason": result["reason"]},
        "why": why, "existing": existing,
    })
}

fn alert(a: &chatq_core::lane::Alert) -> Value {
    json!({"call": "Send-ChatqAlert", "event": a.event, "text": a.text, "priority": a.priority})
}

fn log_line(text: &str) -> Value {
    json!({"call": "Write-ChatqWatchLog", "text": text})
}

fn run_defer(fl: Flavour, input: &Value) -> Value {
    let mut job = input["job"].clone();
    let a = &input["act"];
    let act = Wait {
        why: opt_str(&a["why"]),
        since: a["since"].as_str().map(utc),
        note: opt_str(&a["note"]),
        shell_only: a["shellOnly"] == true,
    };
    let completed = input["completed"] == true;
    let kept = input["kept"] == true;
    let now = utc(input["now"].as_str().unwrap());
    let mut calls: Vec<Value> = Vec::new();
    let (returned, threw) = match defer(&mut job, &act, now, fl, zone()) {
        Err(_) => (Value::Null, true),
        Ok(Deferral::GaveUp {
            result,
            why,
            alert: al,
        }) => {
            calls.push(complete(&result, why, true));
            if completed {
                calls.push(alert(&al));
            }
            (json!(true), false)
        }
        Ok(Deferral::Waits {
            alert: al,
            moved,
            text,
            line,
        }) => {
            if let Some(al) = al {
                calls.push(alert(&al));
            }
            calls.push(if moved {
                json!({"call": "Set-ChatqJobState", "state": "queued", "why": text, "existing": true})
            } else {
                json!({"call": "Save-ChatqJob", "existing": true})
            });
            if kept {
                calls.push(log_line(&line));
            }
            (json!(false), false)
        }
    };
    json!({"returned": returned, "threw": threw, "calls": calls, "job": job})
}

fn run_undo(fl: Flavour, input: &Value) -> Value {
    let mut job = input["running"].clone();
    undo_start(&mut job, &Was::of(&input["before"], fl));
    json!({ "job": job })
}

fn run_cancel(p: &Paths, fl: Flavour, input: &Value) -> Value {
    let cancel = Path::new(&p.data).join("j1.cancel");
    if input["cancelFile"] == true {
        fs::write(&cancel, "").unwrap();
    }
    let mut job = input["running"].clone();
    let was = (!input["before"].is_null()).then(|| Was::of(&input["before"], fl));
    let mut calls: Vec<Value> = Vec::new();
    let got = cancelled_start(&cancel, &mut job, was.as_ref());
    let cancelled = got.is_some();
    if let Some(CancelledStart { result, why, line }) = got {
        calls.push(complete(&result, why, false));
        calls.push(log_line(&line));
        calls.push(json!({"call": "Save-ChatqWatchState"}));
        calls.push(json!({"call": "Write-ChatqBoard"}));
    }
    json!({
        "cancelled": cancelled, "cancelFileGone": !cancel.exists(),
        "wCurrent": if cancelled { Value::Null } else { json!("j1") },
        "calls": calls, "job": job,
    })
}

fn run(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    let input = &case.input;
    let p = fresh(dir);
    let got = match input["kind"].as_str().unwrap() {
        "state" => run_state(&p, fl, input),
        "files" => run_files(&p, fl, input),
        "read" => run_read(&p, fl, input),
        "away" => run_away(input),
        "defer" => run_defer(fl, input),
        "undo" => run_undo(fl, input),
        "cancel" => run_cancel(&p, fl, input),
        k => return report.fail(case, fl, format!("no kind '{k}'")),
    };
    report.check(case, fl, &got);
}

#[test]
fn every_run_state_as_powershell_writes_it() {
    let cases = load("run-state");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/run_state_vectors");
    let mut report = Report::new("run-state.json");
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
