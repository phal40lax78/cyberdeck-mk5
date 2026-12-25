//! native/vectors/ask-pending.json: [chatq_core::askpending] against
//! src/ask.ps1's Get-ChatqPendingAsk, under both PowerShells. The PowerShell
//! side writes each case's transcript under a data folder of its own
//! (`claude/projects/<folder>/<id>.jsonl`), as tests/vectors/run-live.ps1
//! does, and so does this one. The zone is Korea Standard Time.
//!
//! The PowerShell paths are Windows ones, so this runs only there.

#![cfg(windows)]

mod common;

use chatq_core::askpending;
use chatq_core::json::truthy;
use chatq_core::time::{Flavour, Zone};
use chrono::FixedOffset;
use common::{Case, Report, load};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn flag(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool) == Some(true)
}

fn line(l: &Value) -> String {
    match l {
        Value::String(t) => t.clone(),
        _ => {
            let n = l["count"].as_u64().unwrap_or(0) as usize;
            format!(
                "{}{}{}",
                s(&l["head"]),
                s(&l["repeat"]).repeat(n),
                s(&l["tail"])
            )
        }
    }
}

/// `<data>/claude/projects/D--work-proj/<id>.jsonl`
fn file_path(data: &Path, id: &str) -> PathBuf {
    data.join("claude")
        .join("projects")
        .join("D--work-proj")
        .join(format!("{id}.jsonl"))
}

/// Write-NvRlFile.
fn write_file(data: &Path, f: &Value) -> PathBuf {
    let p = file_path(data, s(&f["id"]));
    fs::create_dir_all(p.parent().unwrap()).expect("a project folder");
    let eol = f.get("eol").and_then(Value::as_str).unwrap_or("\n");
    let lines: Vec<String> = f["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(line)
        .collect();
    let mut text = String::new();
    if !lines.is_empty() {
        text = lines.join(eol) + eol;
    }
    if flag(f, "noFinalEol") && text.ends_with(eol) {
        text.truncate(text.len() - eol.len());
    }
    let mut bytes = text.into_bytes();
    if flag(f, "bom") {
        bytes.splice(0..0, [0xEF, 0xBB, 0xBF]);
    }
    fs::write(&p, bytes).expect("a transcript");
    p
}

/// How many questions the call's input holds, as the vector counts them.
fn raw_questions(raw: &Value) -> usize {
    match chatq_core::json::get(Some(raw), "questions") {
        None | Some(Value::Null) => 0,
        Some(Value::Array(a)) => a.iter().filter(|q| truthy(Some(q))).count(),
        Some(one) => usize::from(truthy(Some(one))),
    }
}

fn run(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    let _ = fs::remove_dir_all(dir);
    let data = dir.join("data");
    fs::create_dir_all(&data).unwrap();
    let path = match case.input.get("file").filter(|f| !f.is_null()) {
        Some(f) => write_file(&data, f),
        None => file_path(&data, "gone"),
    };
    let got = match askpending::pending_ask(&path, fl, zone()) {
        None => json!({
            "found": false, "toolUseId": null, "at": null, "mode": null,
            "questions": [], "rawQuestions": 0,
        }),
        Some(p) => json!({
            "found": true,
            "toolUseId": p.tool_use_id,
            "at": p.at.map(|t| t.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()),
            "mode": p.mode,
            "questions": p.questions.iter().map(|q| json!({
                "t": q.t, "h": q.h, "m": q.m,
                "o": q.o.iter().map(|(l, d)| json!({"l": l, "d": d})).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "rawQuestions": raw_questions(&p.raw),
        }),
    };
    report.check(case, fl, &got);
}

#[test]
fn every_pending_call_as_powershell_finds_it() {
    let cases = load("ask-pending");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/ask_pending_vectors");
    let mut report = Report::new("ask-pending.json");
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
