//! native/vectors/spare.json (tests/vectors/spare.ps1): [spare::hold]
//! against Get-ChatqSpareHold - whether a job for spare quota waits, until
//! when and of what kind.

mod common;

use chatq_core::reserve::Reserve;
use chatq_core::spare::{self, Kind};
use chatq_core::time::{Flavour, Zone, parse_stamp_in, stamp_utc};
use serde_json::{Value, json};

fn answer(case: &common::Case, fl: Flavour) -> Value {
    let input = &case.input;
    let now =
        parse_stamp_in(input["now"].as_str().expect("a now"), fl, Zone::Local).expect("a stamp");
    let n = |k: &str| input["reserve"][k].as_i64();
    let r = Reserve {
        five_hour: n("5h"),
        week: n("week"),
    };
    let usage: Vec<Value> = input["usage"].as_array().cloned().unwrap_or_default();
    let h = spare::hold(&usage, Some(&r), &input["job"], now);
    json!({ "hold": h.map(|h| json!({
        "until": stamp_utc(h.until),
        "kind": match h.kind {
            Kind::NoFigure => "no-figure",
            Kind::NoWindow => "no-window",
            Kind::Full => "full",
            Kind::Starts => "starts",
        },
        "soft": h.soft(),
    })) })
}

#[test]
fn spare() {
    let mut r = common::Report::new("spare");
    for case in common::load("spare") {
        for fl in case.flavours() {
            r.check(&case, fl, &answer(&case, fl));
        }
    }
    r.finish();
}
