//! native/vectors/phone-read.json: the phone
//! setup window's read op through [chatq_core::phonesetup::read], from a
//! config.json and a replies.json in a data/ of the case's own, at the
//! case's clock, in a zone of a fixed offset and a time separator. And what
//! it declines, which the vector cannot say.
//!
//! Windows only: the read declines off Windows.
#![cfg(windows)]

mod common;

use chatq_core::culture::Culture;
use chatq_core::paths::Paths;
use chatq_core::phonesetup;
use chatq_core::time::{Flavour, Instant, Zone, parse_stamp_in};
use chrono::FixedOffset;
use common::{Case, Report};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

/// The secrets the cases write: none may be in an answer.
const SECRETS: [&str; 7] = [
    "apikey-invented",
    "ntfy-topic-invented",
    "ntfy-token-invented",
    "topic-invented",
    "pair-key-invented",
    "device-key-invented",
    "AAECAwQFBgcICQoL",
];

/// The case's own data/, empty.
fn data_of(name: &str) -> Paths {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/phone_read_vectors")
        .join(safe);
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("data")).expect("a scratch data/");
    Paths::new(root.to_str().expect("a UTF-8 path"))
}

fn answer(case: &Case, fl: Flavour) -> Value {
    let input = &case.input;
    let off = input["utcOffsetMinutes"].as_i64().expect("an offset");
    let zone = Zone::Fixed(FixedOffset::east_opt(off as i32 * 60).expect("an offset"));
    let now = parse_stamp_in(input["now"].as_str().expect("now"), fl, zone).expect("a stamp");
    let culture = Culture {
        name: input["culture"].as_str().expect("a culture").into(),
        time_sep: input["timeSep"].as_str().expect("a separator").into(),
        ..Culture::invariant()
    };
    let p = data_of(&case.name);
    if let Some(c) = input.get("config") {
        fs::write(p.config(), c.to_string()).expect("config.json");
    }
    match (input.get("replies"), input.get("repliesText")) {
        (Some(r), _) => fs::write(p.replies(), r.to_string()).expect("replies.json"),
        (None, Some(t)) => {
            fs::write(p.replies(), t.as_str().expect("a text")).expect("replies.json");
        }
        (None, None) => {}
    }
    phonesetup::read(&p, fl, zone, now, &culture)
        .unwrap_or_else(|why| panic!("{}: declined - {why}", case.name))
}

#[test]
fn phone_read() {
    let mut r = Report::new("phone-read");
    for case in common::load("phone-read") {
        for fl in case.flavours() {
            let got = answer(&case, fl);
            let text = got.to_string();
            for s in SECRETS {
                assert!(!text.contains(s), "{}: a secret in the answer", case.name);
            }
            r.check(&case, fl, &got);
        }
    }
    r.finish();
}

fn now() -> Instant {
    parse_stamp_in("2026-10-15T09:00:00Z", Flavour::Desktop, Zone::Local).expect("a stamp")
}

/// Whether a read of these files is given (`None`) or declined.
fn declined(name: &str, fl: Flavour, config: &str, replies: Option<&str>) -> Option<&'static str> {
    let p = data_of(name);
    fs::write(p.config(), config).expect("config.json");
    if let Some(r) = replies {
        fs::write(p.replies(), r).expect("replies.json");
    }
    phonesetup::read(&p, fl, Zone::Local, now(), &Culture::invariant()).err()
}

#[test]
fn a_file_or_a_setting_that_does_not_read_is_declined() {
    use Flavour::{Core, Desktop};
    let cfg = |v: Value| v.to_string();
    let date = "2026-10-15T09:00:00Z";
    let pairing = |expires: &str| {
        cfg(json!({"reply": {"on": true, "pairing": {"id": "pairidabcd", "expires": expires}}}))
    };

    // the same files are read where the reason is not there
    for (name, fl, text) in [
        ("given-empty", Desktop, String::new()),
        ("given-bom", Desktop, "\u{feff}\r\n".into()),
        ("given-empty-object", Core, "{}".into()),
        ("given-date-desktop", Desktop, cfg(json!({"command": date}))),
        ("given-zoned", Core, pairing("2999-10-15T09:00:00Z")),
        (
            "given-zoneless-desktop",
            Desktop,
            pairing("2999-10-15T09:00:00"),
        ),
        (
            "given-hours",
            Desktop,
            cfg(json!({"reply": {"hours": "6"}})),
        ),
        // text that looks like a date is that text to either PowerShell
        ("date-command", Core, cfg(json!({"command": date}))),
        ("date-device", Core, cfg(json!({"join": {"device": date}}))),
        ("date-event", Core, cfg(json!({"phoneEvents": [date]}))),
        ("date-server", Core, cfg(json!({"ntfy": {"server": date}}))),
        ("date-phone", Core, cfg(json!({"reply": {"phone": date}}))),
        ("zoneless", Core, pairing("2999-10-15T09:00:00")),
        ("float-text", Desktop, cfg(json!({"command": 1.5}))),
        (
            "number-time",
            Desktop,
            cfg(json!({"reply": {"pairedAt": 5}})),
        ),
        ("digits", Desktop, cfg(json!({"usage": {"at": "\u{667}5"}}))),
    ] {
        assert_eq!(declined(name, fl, &text, None), None, "{name}");
    }

    for (name, fl, text) in [
        ("cut", Desktop, "{".to_string()),
        ("a-word", Desktop, "nonsense".into()),
        ("a-number", Desktop, "5".into()),
        ("repaired", Desktop, "{\"command\": \"a\\qb\"}".into()),
        (
            "join-list",
            Desktop,
            cfg(json!({"join": [{"device": "d"}]})),
        ),
        ("ntfy-list", Desktop, cfg(json!({"ntfy": [{"topic": "t"}]}))),
        (
            "object-device",
            Desktop,
            cfg(json!({"join": {"device": {"a": 1}}})),
        ),
        ("quiet-suffix", Desktop, cfg(json!({"quietMinutes": "1kb"}))),
        (
            "hours-hex",
            Desktop,
            cfg(json!({"reply": {"hours": "0x10"}})),
        ),
    ] {
        assert!(declined(name, fl, &text, None).is_some(), "{name}");
    }
}
