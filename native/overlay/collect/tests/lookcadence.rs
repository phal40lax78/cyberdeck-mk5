//! native/vectors/overlay-lookcadence.json (tests/vectors/overlay-lookcadence.ps1):
//! the cut-off look's cadence as the Rust host keeps it ([look::Cadence]),
//! against Test-ChatOverlayLookDue's answers under both flavours.

mod common;

use chatq_overlay_collect::host::look::{self, Due};
use serde_json::{Value, json};

#[test]
fn overlay_lookcadence_vectors() {
    let mut r = common::Report::new("overlay-lookcadence");
    for case in common::load("overlay-lookcadence").iter() {
        for fl in case.flavours() {
            let mut c = look::Cadence::default();
            let got: Vec<Value> = case.input["passes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| {
                    let t = (p["t"].as_f64().unwrap() * 1000.0).round() as i64;
                    let due = c.step(
                        p["sig"].as_str().unwrap(),
                        p["on"].as_bool().unwrap(),
                        p["hold"].as_bool().unwrap(),
                        t,
                    );
                    // as the cycle sets CutAgain after a look that found one pending
                    if due == Due::Look && p["pending"].as_bool().unwrap() {
                        c.again(t + look::AGAIN_MS);
                    }
                    json!(match due {
                        Due::Off => "off",
                        Due::Wait => "wait",
                        Due::Look => "look",
                    })
                })
                .collect();
            r.check(case, fl, &Value::Array(got));
        }
    }
    r.finish();
}
