//! native/vectors/checkpoint-hook.json: [chatq_core::checkpointhook] against
//! src/ask.ps1's Start-ChatqCheckpointHook, under both PowerShells. Each
//! case's gate, config, overlay.json and told markers are written under a
//! root of its own, as tests/vectors/checkpoint-hook.ps1 writes them; "{home}"
//! is a made-up profile here. The zone is Korea Standard Time.
//!
//! The hook is Windows only, so this runs only there.

#![cfg(windows)]

mod common;

use chatq_core::checkpointhook::{Call, run};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Zone};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report, load};
use serde_json::{Value, json};
use std::fs;
use std::io;
use std::path::Path;

const HOME: &str = r"C:\Users\nobody";

fn one(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    let _ = fs::remove_dir_all(dir);
    let paths = Paths::new(&dir.to_string_lossy());
    let data = Path::new(&paths.data);
    let checkpoint = data.join("checkpoint");
    let told = checkpoint.join("told");
    fs::create_dir_all(data).unwrap();
    let input = &case.input;
    if let Some(t) = input["gate"].as_str() {
        fs::create_dir_all(&checkpoint).unwrap();
        fs::write(checkpoint.join("gate"), t).unwrap();
    }
    if let Some(t) = input["config"].as_str() {
        fs::write(paths.config(), t).unwrap();
    }
    if let Some(t) = input["overlay"].as_str() {
        fs::write(
            paths.overlay(),
            t.replace("{home}", &HOME.replace('\\', "\\\\")),
        )
        .unwrap();
    }
    for m in input["told"].as_array().into_iter().flatten() {
        let (k, s) = m.as_str().unwrap().split_once('/').unwrap();
        fs::create_dir_all(told.join(k)).unwrap();
        if !s.is_empty() {
            fs::write(told.join(k).join(s), "").unwrap();
        }
    }
    let config_dir = input["configDir"]
        .as_str()
        .unwrap_or("")
        .replace("{home}", HOME);
    let fails = input["tellFails"] == json!(true);
    let mut out: Option<String> = None;
    let end = run(
        &Call {
            paths: &paths,
            fl,
            zone: Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
            now: DateTime::parse_from_rfc3339(input["now"].as_str().unwrap())
                .unwrap()
                .with_timezone(&Utc),
            config_dir: &config_dir,
            user_home: Path::new(HOME),
            session: input["session"].as_str().unwrap(),
            sub: input["sub"] != json!(0),
        },
        &mut |line| {
            if fails {
                return Err(io::Error::other("print failed"));
            }
            out = Some(line.to_string());
            Ok(())
        },
    );
    assert!(!end.fall_back, "{}: no case fails a gate write", case.name);
    let mut left: Vec<String> = Vec::new();
    for d in fs::read_dir(&told).into_iter().flatten().flatten() {
        let key = d.file_name().to_string_lossy().into_owned();
        let files: Vec<String> = fs::read_dir(d.path())
            .unwrap()
            .flatten()
            .map(|f| format!("{key}/{}", f.file_name().to_string_lossy()))
            .collect();
        if files.is_empty() {
            left.push(format!("{key}/"));
        }
        left.extend(files);
    }
    left.sort();
    let got: Value = json!({
        "end": end.word,
        "gate": fs::read_to_string(checkpoint.join("gate")).ok(),
        "out": out,
        "log": end.log,
        "told": left,
    });
    report.check(case, fl, &got);
}

#[test]
fn every_checkpoint_call_as_powershell_answers_it() {
    let cases = load("checkpoint-hook");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/checkpoint_hook_vectors");
    let mut report = Report::new("checkpoint-hook.json");
    for (i, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            one(
                &mut report,
                case,
                fl,
                &root.join(format!("{i:03}-{}", common::edition(fl))),
            );
        }
    }
    report.finish();
}
