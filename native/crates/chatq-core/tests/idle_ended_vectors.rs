//! native/vectors/idle-ended.json (tests/vectors/idle-ended.ps1):
//! [add_idle_ended] against Add-ChatIdleEnded, the text of
//! data/idle-ended.json after a call, compared exactly.
//!
//! The port writes Windows PowerShell 5.1's text: pwsh 7 reads a
//! kept note's dates as dates and writes them back in another shape, which
//! the file keeps as its `Core` answer. Every case is checked against the
//! `Desktop` text, and must hold a `Core` answer.

mod common;

use chatq_core::fsx;
use chatq_core::live::idleended::add_idle_ended;
use chatq_core::time::{Flavour, Instant, Zone, parse_stamp_in};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

fn stamp(s: &str) -> Instant {
    parse_stamp_in(s, Flavour::Desktop, Zone::Local).unwrap_or_else(|| panic!("a stamp, not {s}"))
}

/// The generator's Get-NvIdleEndedFill.
fn fill(f: &Value) -> String {
    let notes: Vec<String> = (0..f["count"].as_u64().expect("a count"))
        .map(|i| {
            format!(
                "{{\"sessionId\":\"s{i:03}\",\"hostPid\":{},\"hostStart\":null,\"at\":\"{}\"}}",
                f["host"].as_i64().expect("a host"),
                f["at"].as_str().expect("an at")
            )
        })
        .collect();
    format!("{{\"notes\":[{}]}}", notes.join(","))
}

fn answer(case: &common::Case) -> Value {
    let input = &case.input;
    let safe: String = case
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("idle_ended_vectors")
        .join(&safe[..safe.len().min(60)]);
    let _ = fs::remove_dir_all(&dir);
    let data = dir.join("data");
    let no_data = input.get("noData").is_some();
    if !no_data {
        fs::create_dir_all(&data).expect("a scratch data/");
    }
    let file = data.join("idle-ended.json");
    if let Some(f) = input.get("fill") {
        fs::write(&file, fill(f)).expect("idle-ended.json");
    } else if let Some(f) = input.get("file").and_then(Value::as_str) {
        fs::write(&file, f).expect("idle-ended.json");
    }
    let _held = input
        .get("lock")
        .map(|_| fsx::try_lock(&data.join("idle-ended.lock")).expect("the lock held by the case"));

    let table: HashMap<i32, Option<Instant>> = input["table"]
        .as_array()
        .expect("a table")
        .iter()
        .map(|p| {
            (
                p["pid"].as_i64().expect("a pid") as i32,
                p["start"].as_str().map(stamp),
            )
        })
        .collect();
    let host_start = match &input["hostStart"] {
        Value::Null => None,
        v if v.as_str() == Some("min") => None,
        v => Some(stamp(v.as_str().expect("a host start"))),
    };
    add_idle_ended(
        &data,
        input["sid"].as_str().expect("a sid"),
        input["hostPid"].as_i64().expect("a host pid") as i32,
        host_start,
        stamp(input["now"].as_str().expect("a now")),
        &mut |pids| {
            table
                .iter()
                .filter(|(p, _)| pids.contains(p))
                .map(|(p, s)| (*p, *s))
                .collect()
        },
    );
    json!({ "file": fs::read(&file).ok().map(|b| String::from_utf8(b).expect("UTF-8")) })
}

#[test]
fn idle_ended() {
    let mut r = common::Report::new("idle-ended");
    for case in common::load("idle-ended") {
        r.check(&case, Flavour::Desktop, &answer(&case));
        // pwsh 7's own text is in the file, and is not the port's to write
        let _ = case.expect(Flavour::Core);
        r.pass();
    }
    r.finish();
}
