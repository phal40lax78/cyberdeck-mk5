//! native/vectors/jobs-log.json: [Get-ChatqLogEntries](src/commands.ps1)
//! over a log file, answered by chatq_core::joblog. A case gives the file's
//! bytes as parts (`text` or `hex`, each `repeat`ed) and `-MaxBytes`; the
//! answer is the entries, as the PowerShell of each edition gave them.

mod common;

use chatq_core::joblog::entries_at;
use common::{Case, Report, hex};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

/// A folder of this run's own, where each case writes its log.
fn scratch() -> PathBuf {
    let d = std::env::temp_dir().join(format!("chatq-jobs-log-vectors-{}", std::process::id()));
    fs::create_dir_all(&d).expect("a scratch folder");
    d
}

/// The log file of a case, as the generator's Expect block writes it.
fn write_log(dir: &std::path::Path, case: &Case, n: usize) -> PathBuf {
    let path = dir.join(format!("case{n}.jsonl"));
    match case.input["file"].as_str() {
        Some("log") => {
            let mut bytes = Vec::new();
            for part in case.input["parts"].as_array().expect("parts") {
                let one = match part["hex"].as_str() {
                    Some(h) => hex(h),
                    None => part["text"]
                        .as_str()
                        .unwrap_or_default()
                        .as_bytes()
                        .to_vec(),
                };
                for _ in 0..part["repeat"].as_u64().unwrap_or(1) {
                    bytes.extend_from_slice(&one);
                }
            }
            fs::write(&path, bytes).expect("a log");
        }
        Some("folder") => fs::create_dir_all(&path).expect("a folder"),
        _ => {}
    }
    path
}

#[test]
fn every_case_says_what_powershell_said() {
    let cases = common::load("jobs-log");
    assert!(cases.len() >= 250, "cases: {}", cases.len());
    let dir = scratch();
    let mut report = Report::new("jobs-log.json");
    for (n, case) in cases.iter().enumerate() {
        let path = write_log(&dir, case, n);
        let max = case.input["max"].as_u64().unwrap_or(0);
        for fl in case.flavours() {
            let got: Vec<Value> = entries_at(&path, max, fl)
                .iter()
                .map(|e| json!({"type": e.kind.as_str(), "text": e.text}))
                .collect();
            report.check(case, fl, &json!({ "entries": got }));
        }
    }
    let _ = fs::remove_dir_all(&dir);
    report.finish();
}
