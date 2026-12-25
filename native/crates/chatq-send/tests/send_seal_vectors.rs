//! native/vectors/send-seal.json through chatq_send::seal and
//! chatq_send::join::uri_part_units: the seal on the whole answer and the
//! permit card byte for byte where the bytes are given, what opens where
//! the function deflated them, the down topic, the pick tag, the random
//! name, .NET's deflate opened here, and the URI part by edition.

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_send::join::uri_part_units;
use chatq_send::seal::{
    EXPAND_MAX, down_topic, expand, open_down, pick_tag, random_name, seal_card, seal_down,
    seal_down_deflated,
};
use common::{Report, hex, load, units};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str()
        .unwrap_or_else(|| panic!("{k} is no string in {v}"))
}

/// A key as the vector holds it: hex, or null for none.
fn key(v: &Value) -> Vec<u8> {
    v["d"].as_str().map(hex).unwrap_or_default()
}

fn iv(v: &Value) -> [u8; 16] {
    hex(text(v, "iv")).try_into().expect("an iv of 16 bytes")
}

fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn send_seal_vectors() {
    let mut r = Report::new("send-seal.json");
    for case in load("send-seal") {
        let i = &case.input;
        for fl in case.flavours() {
            match text(i, "op") {
                "topic" => r.check(&case, fl, &json!(down_topic(&key(i)))),
                "pick" => r.check(&case, fl, &json!(pick_tag(&key(i), text(i, "aid")))),
                "name" => {
                    let random = hex(text(i, "random"));
                    let len = i["len"].as_u64().expect("a length") as usize;
                    r.check(&case, fl, &json!(random_name(&random[..len])));
                }
                "seal-down-deflated" => {
                    let got = seal_down_deflated(
                        &key(i),
                        text(i, "did"),
                        &hex(text(i, "deflated")),
                        &iv(i),
                    );
                    r.check(&case, fl, &json!(got.expect("a message")));
                }
                "seal-down-error" => {
                    let got = seal_down_deflated(
                        &key(i),
                        text(i, "did"),
                        &hex(text(i, "deflated")),
                        &iv(i),
                    );
                    let v = match got {
                        Ok(message) => json!({"message": message}),
                        Err(error) => json!({"error": error}),
                    };
                    r.check(&case, fl, &v);
                }
                "seal-down-json" => {
                    // the function deflates, so no bytes to compare: the
                    // message has its shape and opens to what was sealed
                    let (d, did, payload) = (key(i), text(i, "did"), text(i, "payload"));
                    let iv = iv(i);
                    let message = seal_down(&d, did, payload, &iv).expect("a message");
                    let p: Vec<&str> = message.split('.').collect();
                    let shape = p.len() == 5
                        && p[0] == "chatq3d"
                        && p[1] == did
                        && p[2] == chatq_core::wire::b64url_encode(&iv);
                    let opened = open_down(&message, &d, Some(did), EXPAND_MAX);
                    let v = json!({
                        "ok": opened.is_ok(),
                        "opened": opened.unwrap_or_default(),
                        "shape": shape,
                    });
                    r.check(&case, fl, &v);
                }
                "net-inflate" => {
                    let max = i["max"].as_u64().expect("a limit") as usize;
                    let got = expand(&hex(text(i, "deflated")), max).map(|b| {
                        if b.len() <= 128 {
                            to_hex(&b)
                        } else {
                            format!("{}:{}", b.len(), to_hex(&Sha256::digest(&b)))
                        }
                    });
                    r.check(&case, fl, &json!(got));
                }
                "card" => {
                    let got = seal_card(&key(i), text(i, "aid"), text(i, "card"), &iv(i));
                    r.check(&case, fl, &json!(got));
                }
                "uri" => r.check(&case, fl, &json!(uri_part_units(&units(&i["units"]), fl))),
                op => panic!("no such op: {op}"),
            }
        }
    }
    r.finish();
}
