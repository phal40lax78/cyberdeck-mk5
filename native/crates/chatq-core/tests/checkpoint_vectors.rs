//! native/vectors/checkpoint.json: [chatq_core::checkpoint] against
//! src/queue.ps1's Get-ChatqContinuePrompt and Get-ChatqCheckpointNote,
//! under both PowerShells. The PowerShell side writes each case's
//! transcript under a data folder of its own
//! (`claude/projects/<folder>/<id>.jsonl`), as tests/vectors/run-live.ps1
//! does, and so does this one. The zone is Korea Standard Time.
//!
//! The PowerShell paths are Windows ones, so this runs only there.

#![cfg(windows)]

mod common;

use chatq_core::checkpoint;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report, load};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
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
    fs::write(&p, text).expect("a transcript");
    p
}

fn run(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    let _ = fs::remove_dir_all(dir);
    let data = dir.join("data");
    fs::create_dir_all(&data).unwrap();
    let input = &case.input;
    let mut job = json!({ "provider": input["job"]["provider"].clone() });
    match input["job"]["path"].as_str() {
        None => {}
        Some("missing") => {
            job["path"] = json!(file_path(&data, "gone").to_string_lossy());
        }
        Some(_) => {
            job["path"] = json!(write_file(&data, &input["file"]).to_string_lossy());
        }
    }
    let now = instant(s(&input["now"]));
    let got = checkpoint::continue_prompt(&job, fl, zone(), now);
    report.check(
        case,
        fl,
        &json!({ "text": got.text, "noteAt": got.note_at }),
    );
}

#[test]
fn every_checkpoint_as_powershell_reads_it() {
    let cases = load("checkpoint");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/checkpoint_vectors");
    let mut report = Report::new("checkpoint.json");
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
