//! native/vectors/pair-crypto.json and pair-qr.json against chatq-core, and
//! the QR code's forced masks against a known encoder's symbols
//! (tests/fixtures/qr-vector.json).

mod common;

use chatq_core::time::Instant;
use chatq_core::{pairing, qr};
use common::{Report, load};
use serde_json::{Value, json};
use std::path::PathBuf;

/// tests/fixtures/<name>
fn fixture(name: &str) -> Value {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/fixtures")
        .join(name);
    let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// CNG opens it on Windows, Security.framework on a Mac.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn an_answer_opens_as_powershell_opens_it() {
    use chatq_core::json::{get, to_ps_string};
    use chatq_core::wire;
    let key = fixture("pair-vector.json")["private"].to_string();
    let mut report = Report::new("pair-crypto");
    for case in load("pair-crypto") {
        let text = |name: &str| case.input[name].as_str().expect("a text");
        let got = match pairing::open_answer(text("message"), &key, text("pid")) {
            Ok(p) => {
                let field = |name: &str| to_ps_string(get(Some(&p), name));
                let d = wire::b64url_decode(&field("d")).expect("d is base64url");
                json!({"ok": true, "d": field("d"), "label": field("label"), "ts": field("ts"),
                    "code": wire::pair_code(&d)})
            }
            Err(e) => {
                let e = if e.starts_with("could not be read: ") {
                    "could not be read: *".to_string()
                } else {
                    e
                };
                json!({"ok": false, "error": e})
            }
        };
        for fl in case.flavours() {
            report.check(&case, fl, &got);
        }
    }
    report.finish();
}

#[test]
fn a_qr_code_is_powershells() {
    let abc = "abcdefghijklmnopqrstuvwxyz0123456789-_.&=#?/:";
    let mut report = Report::new("pair-qr");
    for case in load("pair-qr") {
        if case.input["kind"] == "plan" {
            // the defaults and these cases' config hold no time
            for fl in case.flavours() {
                let p = pairing::qr_plan(
                    &case.input["config"],
                    "PC",
                    Instant::from(std::time::SystemTime::now()),
                    fl,
                );
                let got = json!({"length": p.length, "version": p.version,
                    "cols": p.cols, "rows": p.rows});
                report.check(&case, fl, &got);
            }
            continue;
        }
        let got = if case.input["kind"] == "versions" {
            let lengths = case.input["lengths"].as_array().expect("lengths");
            let versions: Vec<u8> = lengths
                .iter()
                .map(|n| qr::version(n.as_u64().expect("a length") as usize))
                .collect();
            json!({"versions": versions})
        } else {
            let text = match case.input["text"].as_str() {
                Some(t) => t.to_string(),
                None => {
                    let n = case.input["length"].as_u64().expect("a length") as usize;
                    abc.chars().cycle().take(n).collect()
                }
            };
            match qr::encode(&text, None) {
                Ok(c) => json!({"version": c.version, "mask": c.mask, "rows": c.rows()}),
                Err(e) => json!({"error": e}),
            }
        };
        for fl in case.flavours() {
            report.check(&case, fl, &got);
        }
    }
    report.finish();
}

#[test]
fn each_forced_mask_is_the_known_encoders() {
    let v = fixture("qr-vector.json");
    let cases = v["cases"].as_array().expect("cases");
    assert!(cases.len() >= 6);
    for c in cases {
        let name = c["name"].as_str().expect("a name");
        let mask = c["mask"].as_u64().expect("a mask") as u8;
        let code = qr::encode(c["text"].as_str().expect("a text"), Some(mask))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(code.version as u64, c["version"], "{name}");
        assert_eq!(json!(code.rows()), c["rows"], "{name}");
    }
}
