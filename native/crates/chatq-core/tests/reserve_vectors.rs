//! native/vectors/reserve.json (tests/vectors/reserve.ps1):
//! [reserve::hold] against Get-ChatqReserveHold and [reserve::reserve_of]
//! (read back from a config.json) against Get-ChatqReserve, and
//! [blockscan::agy_block] against Get-ChatqAgyBlock.

mod common;

use chatq_core::blockscan;
use chatq_core::config::read_config;
use chatq_core::reserve::{self, Reserve};
use chatq_core::time::{Flavour, Zone, parse_stamp_in, stamp_utc};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::Path;

/// The case's own config.json, absent when the case gives none.
fn config_of(case: &common::Case, fl: Flavour) -> Value {
    let safe: String = case
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/reserve_vectors")
        .join(safe);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a scratch dir");
    let file = dir.join("config.json");
    if let Some(cfg) = case.input.get("config") {
        fs::write(&file, cfg.to_string()).expect("config.json");
    }
    read_config(&file, fl)
}

fn answer(case: &common::Case, fl: Flavour) -> Value {
    let input = &case.input;
    match input["fn"].as_str() {
        Some("config") => {
            let r = reserve::reserve_of(&config_of(case, fl));
            let mut out = Map::new();
            if let Some(r) = r {
                for (k, v) in [("5h", r.five_hour), ("week", r.week)] {
                    if let Some(v) = v {
                        out.insert(k.into(), json!(v));
                    }
                }
            }
            json!({ "reserve": if r.is_some() { Value::Object(out) } else { Value::Null } })
        }
        Some("hold") => {
            let now = parse_stamp_in(input["now"].as_str().expect("a now"), fl, Zone::Local)
                .expect("a stamp");
            let n = |k: &str| input["reserve"][k].as_i64();
            let r = Reserve {
                five_hour: n("5h"),
                week: n("week"),
            };
            let usage: Vec<Value> = input["usage"].as_array().cloned().unwrap_or_default();
            let provider = input["provider"].as_str().expect("a provider");
            let home = input["home"].as_str().unwrap_or_default();
            let h = reserve::hold(&usage, &r, provider, home, now);
            json!({ "hold": h.map(|h| json!({ "until": stamp_utc(h.until), "why": h.why })) })
        }
        Some("agy-block") => {
            let now = parse_stamp_in(input["now"].as_str().expect("a now"), fl, Zone::Local)
                .expect("a stamp");
            let usage: Vec<Value> = input["usage"].as_array().cloned().unwrap_or_default();
            let b = blockscan::agy_block(&usage, now);
            json!({ "block": b.map(|b| json!({
                "until": stamp_utc(b.until),
                "type": b.kind,
                "source": b.source,
                "at": b.at.map(stamp_utc),
            })) })
        }
        other => panic!("no fn {other:?}"),
    }
}

#[test]
fn reserve() {
    let mut r = common::Report::new("reserve");
    for case in common::load("reserve") {
        for fl in case.flavours() {
            r.check(&case, fl, &answer(&case, fl));
        }
    }
    r.finish();
}
