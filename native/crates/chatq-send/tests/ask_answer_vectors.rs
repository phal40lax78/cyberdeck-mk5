//! native/vectors/ask-answer.json: [chatq_send::answer::ask] against
//! src/ask.ps1's Test-ChatqAskAnswer, under both PowerShells. A payload that
//! does not read says so with .NET's exception text in PowerShell, which the
//! vector cuts at "could not be read"; so does this runner.

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_core::askhook::questions::of_raw;
use chatq_send::answer::{AskReq, Used, ask, key_for};
use common::{Report, hex, load};
use serde_json::{Value, json};

/// `-replace 'could not be read: .*\)$', 'could not be read)'`
fn cut(why: &str) -> String {
    match why.find("could not be read: ") {
        Some(i) if why.ends_with(')') => format!("{}could not be read)", &why[..i]),
        _ => why.to_string(),
    }
}

/// The master of a case, as the generator holds it: hex, or null.
pub fn master(i: &Value) -> Option<Vec<u8>> {
    i["master"].as_str().map(hex)
}

#[test]
fn ask_answer_vectors() {
    let mut r = Report::new("ask-answer.json");
    for case in load("ask-answer") {
        let i = &case.input;
        let req = &i["req"];
        let qs = of_raw(req["questions"].as_str().unwrap_or(""));
        let used: Vec<String> = i["used"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|n| n.as_str().expect("a nonce").to_string())
            .collect();
        let (phone, device) = (master(i), i["device"].as_str().map(hex));
        for fl in case.flavours() {
            let mut state = Used {
                nonces: used.clone(),
                aids: Vec::new(),
            };
            let v = ask(
                &AskReq {
                    rid: req["rid"].as_str().unwrap_or(""),
                    digest: req["digest"].as_str().unwrap_or(""),
                    at_ms: req["atMs"].as_i64().expect("atMs"),
                    until_ms: req["untilMs"].as_i64().expect("untilMs"),
                    questions: &qs,
                },
                &i["ans"],
                key_for(&i["ans"], phone.as_deref(), device.as_deref(), fl),
                &mut state,
                fl,
            );
            let answers: Vec<Value> = v
                .answers
                .iter()
                .map(|(k, v)| json!({"k": k, "v": v}))
                .collect();
            let taken = (state.nonces.len() > used.len()).then(|| state.nonces[used.len()].clone());
            r.check(
                &case,
                fl,
                &json!({
                    "ok": v.ok,
                    "why": v.why.as_deref().map(cut),
                    "answers": answers,
                    "taken": taken,
                }),
            );
        }
    }
    r.finish();
}
