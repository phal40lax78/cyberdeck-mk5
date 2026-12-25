//! native/vectors/permit-answer.json: [chatq_send::answer::permit] against
//! src/permit.ps1's Test-ChatqPermitAnswer, under both PowerShells. A payload
//! that does not read says so with .NET's exception text in PowerShell, which
//! the vector cuts at "could not be read"; so does this runner.

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_send::answer::{PermitReq, Used, key_for, permit};
use common::{Report, hex, load};
use serde_json::json;

/// `-replace 'could not be read: .*\)$', 'could not be read)'`
fn cut(why: &str) -> String {
    match why.find("could not be read: ") {
        Some(i) if why.ends_with(')') => format!("{}could not be read)", &why[..i]),
        _ => why.to_string(),
    }
}

fn texts(v: &serde_json::Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|n| n.as_str().expect("a text").to_string())
        .collect()
}

#[test]
fn permit_answer_vectors() {
    let mut r = Report::new("permit-answer.json");
    for case in load("permit-answer") {
        let i = &case.input;
        let req = &i["req"];
        let master = i["master"].as_str().map(hex);
        let device = i["device"].as_str().map(hex);
        let before = Used {
            nonces: texts(&i["used"]["nonces"]),
            aids: texts(&i["used"]["aids"]),
        };
        for fl in case.flavours() {
            let mut used = before.clone();
            let v = permit(
                &PermitReq {
                    aid: req["aid"].as_str(),
                    digest: req["digest"].as_str().unwrap_or(""),
                    at_ms: req["atMs"].as_i64().expect("atMs"),
                    until_ms: req["untilMs"].as_i64().expect("untilMs"),
                },
                &i["ans"],
                key_for(&i["ans"], master.as_deref(), device.as_deref(), fl),
                &mut used,
                fl,
            );
            let took = |now: &[String], was: &[String]| now.get(was.len()).cloned();
            r.check(
                &case,
                fl,
                &json!({
                    "verdict": v.verdict.text(),
                    "note": v.note,
                    "why": v.why.as_deref().map(cut),
                    "nonce": took(&used.nonces, &before.nonces),
                    "aid": took(&used.aids, &before.aids),
                }),
            );
        }
    }
    r.finish();
}
