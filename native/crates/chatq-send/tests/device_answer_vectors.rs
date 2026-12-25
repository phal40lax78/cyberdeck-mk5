//! native/vectors/device-answer.json: what the desk device seals
//! (desk-device-spec 8.5), opened by [chatq_send::answer::permit] and
//! [chatq_send::answer::ask]. The firmware is held to the same bytes by
//! device/test.

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_core::askhook::questions::of_raw;
use chatq_core::time::Flavour;
use chatq_core::wire::label_keys;
use chatq_send::answer::{AskReq, PermitReq, Used, Verdict, ask, permit};
use chatq_send::seal::seal;
use common::{hex, load};
use serde_json::{Value, json};

fn text(v: &Value) -> &str {
    v.as_str().expect("a string")
}

#[test]
fn device_answer_vectors() {
    let cases = load("device-answer");
    let mut permits = 0;
    for case in &cases {
        let (i, name) = (&case.input, &case.name);
        let all: Value = case.expect(Flavour::Desktop).clone();
        let akey = hex(text(&i["akey"]));
        let is_permit = text(&i["op"]) == "permit";
        let (prefix, label) = if is_permit {
            ("chatq1", "chatq-alert:")
        } else {
            ("chatq3c", "chatq-phone:")
        };
        let iv: [u8; 16] = hex(text(&i["iv"])).try_into().expect("an iv");
        let mid = text(&all["mid"]);
        let raw = text(&all["raw"]);
        let keys = label_keys(&akey, label, mid);
        assert_eq!(
            seal(&keys, prefix, mid, text(&all["payload"]).as_bytes(), &iv),
            raw,
            "{name}"
        );
        let body: Value = serde_json::from_str(text(&all["ans"])).expect("the ans body");
        assert_eq!(text(&body["raw"]), raw, "{name}");

        let at_ms = i["atMs"].as_i64().expect("atMs");
        let mut used = Used {
            nonces: Vec::new(),
            aids: Vec::new(),
        };
        if is_permit {
            let card = &i["cards"]["permit"][0];
            permits += 1;
            let v = permit(
                &PermitReq {
                    aid: Some(text(&card["aid"])),
                    digest: text(&card["h"]),
                    at_ms,
                    until_ms: card["until"].as_i64().expect("until"),
                },
                &json!({"act": body["act"], "raw": raw}),
                Some(&akey),
                &mut used,
                Flavour::Desktop,
            );
            let want = if i["allow"] == true {
                Verdict::Allow
            } else {
                Verdict::Refuse
            };
            assert_eq!(v.verdict, want, "{name}: {:?}", v.why);
        } else {
            let card = &i["cards"]["ask"][0];
            let questions = of_raw(text(&i["questions"]));
            let v = ask(
                &AskReq {
                    rid: text(&card["rid"]),
                    digest: text(&card["qh"]),
                    at_ms,
                    until_ms: card["until"].as_i64().expect("until"),
                    questions: &questions,
                },
                &json!({"raw": raw}),
                Some(&akey),
                &mut used,
                Flavour::Desktop,
            );
            assert!(v.ok, "{name}: {:?}", v.why);
            let answers: Vec<&str> = v.answers.iter().map(|(_, a)| a.as_str()).collect();
            assert_eq!(answers, ["release", "Tests, Format"], "{name}");
        }
    }
    assert_eq!((permits, cases.len()), (2, 3));
}
