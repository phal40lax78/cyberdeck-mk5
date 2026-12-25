//! native/vectors/overlay-asktimer.json (tests/vectors/overlay-asktimer.ps1):
//! the reset ask's timer as the Rust host keeps it ([look::AskTimer]),
//! against Update-ChatOverlayAskTimer's answers under both flavours.

mod common;

use chatq_overlay_collect::host::look;
use serde_json::{Value, json};

#[test]
fn overlay_asktimer_vectors() {
    let mut r = common::Report::new("overlay-asktimer");
    for case in common::load("overlay-asktimer").iter() {
        for fl in case.flavours() {
            let mut timer = look::AskTimer::default();
            let got: Vec<Value> = case.input["passes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    let t = (p["t"].as_f64().unwrap() * 1000.0).round() as i64;
                    let keys: Option<(Vec<String>, i64)> = p["ask"].as_object().map(|a| {
                        let k = a["keys"].as_array().unwrap();
                        let k = k.iter().map(|x| x.as_str().unwrap().to_string()).collect();
                        (k, a["restart"].as_i64().unwrap())
                    });
                    let ask = keys.as_ref().map(|(k, n)| (k.as_slice(), *n));
                    let due = timer.step(ask, p["secs"].as_i64().unwrap(), t);
                    // seconds from the start, as the generator gives them
                    due.map_or(Value::Null, |d| json!(d / 1000))
                })
                .collect();
            r.check(case, fl, &Value::Array(got));
        }
    }
    r.finish();
}
