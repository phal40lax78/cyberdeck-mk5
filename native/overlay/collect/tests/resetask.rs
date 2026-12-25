//! native/vectors/overlay-resetask.json (tests/vectors/overlay-resetask.ps1):
//! the reset ask against Get-ChatqResetAsk and the header.ask the overlay
//! cycle makes of it, and the deadline the shadow shows against its rule,
//! under both flavours.

mod common;

use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::ask::{Ask, deadline, reset_ask};
use chatq_overlay_collect::types::{CiSet, CutOff, Env, JobView, wall_of_ms};
use chrono::{DateTime, FixedOffset};
use serde_json::{Value, json};

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .to_utc()
}

fn minutes(v: &Value) -> FixedOffset {
    FixedOffset::east_opt(v.as_i64().expect("minutes") as i32 * 60).expect("an offset")
}

fn zone(z: &Value) -> Zone {
    match z.get("change").and_then(Value::as_str) {
        Some(at) => Zone::Change {
            at: instant(at),
            before: minutes(&z["before"]),
            after: minutes(&z["after"]),
        },
        None => Zone::Fixed(minutes(&z["utcOffsetMinutes"])),
    }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn ms_of(v: &Value) -> Option<i64> {
    v.as_str()
        .filter(|t| !t.is_empty())
        .map(|t| instant(t).timestamp_millis())
}

fn cut_of(c: &Value) -> CutOff {
    CutOff {
        id: s(&c["id"]).to_string(),
        title: s(&c["title"]).to_string(),
        why: s(&c["why"]).to_string(),
        at: ms_of(&c["at"]),
        resets_at: ms_of(&c["resetsAt"]),
        limit_uuid: s(&c["limitUuid"]).to_string(),
        cause: s(&c["cause"]).to_string(),
        ..CutOff::default()
    }
}

fn set(v: &Value) -> CiSet {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|k| (s(k).to_string(), ()))
        .collect()
}

fn ask_case(case: &common::Case, fl: Flavour) -> Value {
    let i = &case.input;
    let z = zone(&i["zone"]);
    let env = Env {
        fl,
        zone: z,
        ..Env::real(fl)
    };
    let cuts: Vec<CutOff> = i["cuts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| !c.is_null())
        .map(cut_of)
        .collect();
    let jobs: Vec<JobView> = i["jobs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|job| JobView {
            job: job.clone(),
            first: String::new(),
        })
        .collect();
    let now = wall_of_ms(instant(s(&i["now"])).timestamp_millis(), z).expect("a wall time");
    let got = reset_ask(
        &cuts,
        &set(&i["held"]),
        &set(&i["asked"]),
        &jobs,
        i["limited"].as_bool() == Some(true),
        now,
        i["restartOnly"].as_bool() == Some(true),
        &env,
    );
    let Some(a) = got else {
        return Value::Null;
    };
    // header.ask but for its deadline, with the keys the answer holds
    let mut v = a.to_json(z);
    v.as_object_mut().expect("an object").remove("deadline");
    v
}

fn deadline_case(case: &common::Case) -> Value {
    let i = &case.input;
    let ps = (!i["ps"].is_null()).then(|| i["ps"].clone());
    let ask = (!i["ask"].is_null()).then(|| Ask {
        resets_at: None,
        items: Vec::new(),
        keys: i["ask"]["keys"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|k| s(k).to_string())
            .collect(),
        restart: i["ask"]["restart"].as_i64().unwrap_or(0),
        cause: String::new(),
        left: Vec::new(),
    });
    // the shadow's own deadline, told from PowerShell's by its value
    let got = deadline(ps.as_ref(), ask.as_ref(), Some(-1));
    json!({ "deadline": if got == Some(-1) { "own" } else { "ps" } })
}

#[test]
fn the_reset_ask_is_made_as_powershell_does() {
    let mut report = common::Report::new("overlay-resetask.json");
    for case in common::load("overlay-resetask") {
        for fl in case.flavours() {
            let got = match s(&case.input["kind"]) {
                "ask" => ask_case(&case, fl),
                "deadline" => deadline_case(&case),
                k => panic!("'{}': no kind {k}", case.name),
            };
            report.check_ordered(&case, fl, &got);
        }
    }
    report.finish();
}
