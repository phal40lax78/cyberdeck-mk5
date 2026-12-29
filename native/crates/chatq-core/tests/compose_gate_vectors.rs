//! native/vectors/compose-gate.json: what [ReplyState::receive_compose] takes
//! of each of the board's acts, and what it spends of the day's down messages,
//! against both PowerShells' frozen answers.

mod common;

use chatq_core::replystate::{self, ComposeMsg};
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use chrono::{DateTime, FixedOffset, TimeDelta, Utc};
use common::{Case, Report};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

fn now() -> Instant {
    DateTime::parse_from_rfc3339("2026-10-15T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

fn run(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    let input = &case.input;
    fs::create_dir_all(dir).unwrap();
    let path = dir.join("replies.json");
    let now = now();
    let hour: Vec<Value> = input["hour"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|h| h.is_array())
        .flat_map(|h| {
            let at = stamp_utc(now - TimeDelta::minutes(h[0].as_i64().unwrap()));
            let one = json!({"at": at, "act": h[1]});
            std::iter::repeat_n(one, h[2].as_u64().unwrap() as usize)
        })
        .collect();
    let mut state = json!({"lastId": "MsG0", "alerts": {}, "seen": {}, "picks": {}});
    state["compose"] = hour.into();
    if !input["pick"].is_null() {
        state["picks"]["abcdef"] = input["pick"].clone();
    }
    if !input["alert"].is_null() {
        state["alerts"]["abcdefghij"] = input["alert"].clone();
    }
    fs::write(&path, state.to_string()).unwrap();
    let mut st = replystate::read(&path, fl, zone()).unwrap();

    let text = |k: &str| input[k].as_str().unwrap_or("").to_string();
    let (act, handle, short_id) = (text("act"), text("handle"), text("shortId"));
    let age = input["tsAge"].as_i64().unwrap();
    let m = ComposeMsg {
        id: "MsG1",
        nonce: "n-1",
        act: &act,
        handle: &handle,
        short_id: &short_id,
        n: input["n"].as_i64(),
        sent: Some((now.timestamp_millis() - age * 1000) as f64),
        on: input["on"] == true,
        kept: false,
        down_per_day: 150,
        zone: zone(),
        unread: None,
    };
    let got = st.receive_compose(&m, now);
    let taken = got.fail.is_none().then_some(got.budget);
    let count = taken.map(|_| {
        let (full, other) = st.down_count("2026-10-15");
        json!({"full": full, "other": other})
    });
    report.check(case, fl, &json!({"taken": taken.is_some(), "count": count}));
}

#[test]
fn every_act_is_gated_as_powershell_does() {
    let cases = common::load("compose-gate");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/compose_gate_vectors");
    let mut report = Report::new("compose-gate.json");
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
