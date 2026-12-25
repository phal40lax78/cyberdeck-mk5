//! native/vectors/overlay-lookqueue.json (tests/vectors/overlay-lookqueue.ps1):
//! the `.shown` markers the ask's announce leaves, `Add-ChatqAskShown`,
//! under both flavours.

mod common;

use chatq_core::time::Flavour;
use chatq_overlay_collect::marks::add_shown;
use chrono::DateTime;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn fresh_dir(name: &str, fl: Flavour) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lookqueue")
        .join(format!("{}-{safe}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).expect("clear the case's folder");
    }
    fs::create_dir_all(&d).expect("the case's folder");
    d
}

fn at(stamp: &str) -> DateTime<chrono::Utc> {
    DateTime::parse_from_rfc3339(stamp)
        .expect("a stamp")
        .with_timezone(&chrono::Utc)
}

/// The generator's `Initialize-NvLookqueueAuto`.
fn make_auto(d: &std::path::Path, files: &Value) -> PathBuf {
    let auto = d.join("auto");
    let list = files.as_array().cloned().unwrap_or_default();
    if !list.is_empty() {
        fs::create_dir_all(&auto).expect("data/auto");
    }
    for f in &list {
        let p = auto.join(s(&f["name"]));
        if f.get("isDir").and_then(Value::as_bool) == Some(true) {
            fs::create_dir_all(&p).expect("a folder");
            continue;
        }
        fs::write(&p, s(&f["text"])).expect("a marker");
        if let Some(m) = f.get("mtime").and_then(Value::as_str) {
            let ms = at(m).timestamp_millis() as u64;
            fs::OpenOptions::new()
                .write(true)
                .open(&p)
                .and_then(|fh| fh.set_modified(UNIX_EPOCH + Duration::from_millis(ms)))
                .expect("the write time");
        }
    }
    auto
}

fn shown_case(case: &common::Case, fl: Flavour) -> Value {
    let d = fresh_dir(&case.name, fl);
    let auto = make_auto(&d, &case.input["files"]);
    let keys: Vec<String> = case.input["keys"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|k| s(k).to_string())
        .collect();
    add_shown(&auto, &keys);
    let mut left: Vec<(String, u64)> = fs::read_dir(&auto)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| {
            (
                f.file_name().to_string_lossy().into_owned(),
                f.metadata().map_or(0, |m| m.len()),
            )
        })
        .collect();
    left.sort();
    json!({"left": left.iter().map(|(n, b)| json!({"name": n, "bytes": b})).collect::<Vec<_>>()})
}

#[test]
fn the_look_queue_checks_read_as_powershell_does() {
    let _ = SystemTime::now();
    let mut report = common::Report::new("overlay-lookqueue.json");
    for case in common::load("overlay-lookqueue") {
        for fl in case.flavours() {
            let got = match s(&case.input["kind"]) {
                "addshown" => shown_case(&case, fl),
                k => panic!("'{}': no kind {k}", case.name),
            };
            report.check(&case, fl, &got);
        }
    }
    report.finish();
}
