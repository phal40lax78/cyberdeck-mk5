// The device's `act` to a line of data/overlay-cmd (docs/desk-device-spec.md
// 8.4).
//
// The link builds the line from its own last-sent `snap`, never from the
// device's words: a verb is taken only when that snap offered it (a row's
// `acts`, the ask, a reload's key), and the line then goes through the host's
// own grammar (host::verbs::verb_arg), so a key with a line feed or a snooze
// of "2h" never reaches the file. `ack` with ok:true says the line was
// written, not that the host took it (the host may still refuse: `unread` on
// a chat that is not live); the next `snap` shows what happened.
//
// Pinned by native/vectors/device-acts.json (tests/vectors/device-acts.ps1).

use std::collections::{BTreeMap, VecDeque};
use std::io;

use chatq_overlay_collect::host::verbs::verb_arg;
use chatq_overlay_collect::paths::OverlayPaths;
use serde_json::{Value, json};

pub const OUT_OF_DATE: &str = "That list is out of date.";
pub const TOO_MANY: &str = "Too many taps. Wait a moment.";
pub const STILL_OPENING: &str = "Another chat is still opening.";
/// Demo mode's: a row of the scene's, not the host's
pub const MADE_UP: &str = "That chat is made up.";
/// At most this many acts in any RATE_SPAN_MS.
pub const RATE: usize = 30;
pub const RATE_SPAN_MS: i64 = 60_000;

/// What the last `snap` sent offered: each row's acts by its key, the ask's
/// keys (None where the snap had no ask), the reload keys, and whether it was
/// a live one: false before the first, and for a stale one.
#[derive(Default)]
pub struct Offer {
    live: bool,
    rows: BTreeMap<String, Vec<String>>,
    ask: Option<Vec<String>>,
    reload: Vec<String>,
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

impl Offer {
    /// Read off a `snap` as `snap::build` made it.
    pub fn of(sent_snap: &Value) -> Offer {
        let rows = sent_snap["rows"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|r| Some((r["k"].as_str()?.to_string(), strings(&r["acts"]))))
                    .collect()
            })
            .unwrap_or_default();
        let ask = sent_snap["ask"]
            .is_object()
            .then(|| strings(&sent_snap["ask"]["keys"]));
        let reload = sent_snap["reload"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|r| r["k"].as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        Offer {
            live: sent_snap["stale"] != true,
            rows,
            ask,
            reload,
        }
    }

    /// Whether the snap has a row of this key.
    pub fn lists(&self, key: &str) -> bool {
        self.rows.contains_key(key)
    }
}

/// The acts of the last minute. A refused act counts too (a device that
/// taps a stale list is still tapping), but one the rate limit itself turns
/// away does not extend the window: a flood then gets its 30 a minute back
/// rather than being shut out for as long as it floods.
#[derive(Default)]
pub struct Rate {
    at: VecDeque<i64>,
}

impl Rate {
    /// Whether an act at `now_ms` is within the rate; it is counted if so.
    pub fn take(&mut self, now_ms: i64) -> bool {
        while self.at.front().is_some_and(|t| now_ms - t >= RATE_SPAN_MS) {
            self.at.pop_front();
        }
        if self.at.len() >= RATE {
            return false;
        }
        self.at.push_back(now_ms);
        true
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// `<verb> <words>`, no stamp
    Line(String),
    /// done by the link itself
    Here(Here),
    Refused(&'static str),
}

/// The verbs no line is written for (the session does them), each with its
/// row's key.
#[derive(Debug, PartialEq, Eq)]
pub enum Here {
    Open(String),
    /// and the pages of earlier talk wanted, its `arg`
    Card(String, usize),
    CardEnd,
}

/// The overlay-cmd line an `act` is, or why not. `skins` are the ids the last
/// `cfg` listed.
pub fn decide(offer: &Offer, skins: &[&str], act: &Value) -> Outcome {
    let text = |k: &str| act.get(k).and_then(Value::as_str).unwrap_or("");
    let (verb, key, arg) = (text("verb"), text("key"), text("arg"));
    let offered = |v: &str| {
        offer
            .rows
            .get(key)
            .is_some_and(|acts| acts.iter().any(|a| a == v))
    };
    let (host_verb, words) = match verb {
        "read" | "unread" | "archive" | "delete" if offered(verb) => (verb, key.to_string()),
        "skin" if offer.live && skins.contains(&arg) => (verb, arg.to_string()),
        // the host's bare word, which has no words for verb_arg to look at
        "usage-ask" if offer.live => return Outcome::Line("refresh".into()),
        // `read` is a row key and no more, which is what these take too
        "open" if offered(verb) && verb_arg("read", key) => {
            return Outcome::Here(Here::Open(key.to_string()));
        }
        "card" if offer.lists(key) && verb_arg("read", key) => {
            let more = arg.parse().unwrap_or(0).min(super::card::PAGES);
            return Outcome::Here(Here::Card(key.to_string(), more));
        }
        "snooze" if offered(verb) => ("snooze", format!("{key} {arg}")),
        "continue" | "dont" if offered(verb) => ("auto-chip", format!("{key} {verb}")),
        "ask-go" | "ask-leave" if offer.ask.is_some() => {
            (verb, offer.ask.as_deref().unwrap_or_default().join(","))
        }
        "reload" if offer.reload.iter().any(|k| k == key) => {
            ("reload-answer", format!("{key} {arg}"))
        }
        _ => return Outcome::Refused(OUT_OF_DATE),
    };
    let line = format!("{host_verb} {words}");
    if !verb_arg(host_verb, &words) || line.chars().any(char::is_control) {
        return Outcome::Refused(OUT_OF_DATE);
    }
    Outcome::Line(line)
}

/// What the link does with an `act`: the line to append (unstamped) or the
/// thing to do itself, and the `ack` body to send, or None for a message with no integer `n`, which
/// there is nothing to answer to.
pub struct Reply {
    pub n: i64,
    pub line: Option<String>,
    pub here: Option<Here>,
    pub ack: String,
}

/// The rate check, then the offer and the grammar. A write that then fails
/// turns the ack into `ack(n, false, "")` (the caller's: it is the one that
/// writes). `card-end` goes by neither: the device has shut the card already,
/// and a refusal would leave the link reading it.
pub fn handle(
    offer: &Offer,
    skins: &[&str],
    rate: &mut Rate,
    act: &Value,
    now_ms: i64,
) -> Option<Reply> {
    let n = act.get("n").and_then(Value::as_i64)?;
    let got = if act["verb"] == "card-end" {
        Outcome::Here(Here::CardEnd)
    } else if rate.take(now_ms) {
        decide(offer, skins, act)
    } else {
        Outcome::Refused(TOO_MANY)
    };
    let (line, here, ack) = match got {
        Outcome::Line(l) => (Some(l), None, ack(n, true, "")),
        Outcome::Here(h) => (None, Some(h), ack(n, true, "")),
        Outcome::Refused(say) => (None, None, ack(n, false, say)),
    };
    Some(Reply { n, line, here, ack })
}

/// The panel's line (app::cmd_to): the UTC stamp, a space, the verb line, a
/// line feed.
pub fn stamped(now_ms: i64, line: &str) -> String {
    let at = chrono::DateTime::from_timestamp_millis(now_ms).unwrap_or_default();
    format!("{} {line}\n", at.format("%Y-%m-%dT%H:%M:%S%.6fZ"))
}

/// Opens overlay-cmd for append, writes the whole line, closes it. Never held
/// open: the host takes the file by renaming it (collect's life::Commands),
/// and a handle kept across that would write into a doomed file.
pub fn write(paths: &OverlayPaths, text: &str) -> io::Result<()> {
    chatq_core::fsx::append(&paths.cmd(), text)
}

/// The `ack` body. `ok` means written, not taken (see the file's head).
pub fn ack(n: i64, ok: bool, say: &str) -> String {
    json!({ "t": "ack", "n": n, "ok": ok, "say": say }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit;

    #[test]
    fn the_device_acts_vectors_hold() {
        let cases = testkit::load("device-acts");
        for c in &cases {
            let offer = Offer::of(&c.input["snap"]);
            let skins = strings(&c.input["snap"]["skins"]);
            let skins: Vec<&str> = skins.iter().map(String::as_str).collect();
            let mut rate = Rate::default();
            let mut got = Vec::new();
            for spec in c.input["acts"].as_array().unwrap() {
                let times = spec["repeat"].as_i64().unwrap_or(1);
                let step = spec["step"].as_i64().unwrap_or(0);
                for i in 0..times {
                    let ms = spec["ms"].as_i64().unwrap() + i * step;
                    let mut act = spec["act"].clone();
                    if spec["repeat"].is_i64() {
                        act["n"] = json!(act["n"].as_i64().unwrap() + i);
                    }
                    got.push(match handle(&offer, &skins, &mut rate, &act, ms) {
                        None => json!({ "line": null, "ack": null }),
                        Some(r) => {
                            let ack: Value = serde_json::from_str(&r.ack).unwrap();
                            assert_eq!(ack["n"], r.n, "{}: the ack answers its act", c.name);
                            let mut v =
                                json!({ "line": r.line.map(|l| stamped(ms, &l)), "ack": ack });
                            if let Some(h) = r.here {
                                v["here"] = json!(match h {
                                    Here::Open(k) => {
                                        assert_eq!(act["key"], k, "{}", c.name);
                                        "open"
                                    }
                                    Here::Card(k, _) => {
                                        assert_eq!(act["key"], k, "{}", c.name);
                                        "card"
                                    }
                                    Here::CardEnd => "card-end",
                                });
                            }
                            v
                        }
                    });
                }
            }
            assert_eq!(Value::Array(got), c.expect, "{}", c.name);
        }
    }

    #[test]
    fn the_rate_window_slides_and_a_refusal_does_not_extend_it() {
        let mut r = Rate::default();
        for i in 0..RATE as i64 {
            assert!(r.take(i), "act {i}");
        }
        assert!(!r.take(100), "the 31st");
        assert!(!r.take(59_999), "still the first minute");
        // the first, at 0, leaves the window at 60,000 and frees one place;
        // the refusals above took none
        assert!(r.take(RATE_SPAN_MS), "the first has left");
        assert!(!r.take(RATE_SPAN_MS), "that place is taken again");
        assert!(r.take(RATE_SPAN_MS + 1), "the second has left");
    }

    #[test]
    fn the_stamp_is_the_panels_with_microseconds() {
        assert_eq!(
            stamped(1_765_843_200_123, "read s:1"),
            "2025-12-16T00:00:00.123000Z read s:1\n"
        );
    }

    #[test]
    fn lines_append_one_after_another() {
        let data = testkit::data_dir("act");
        let paths = OverlayPaths::from_data(data.to_str().unwrap());
        write(&paths, "a\n").unwrap();
        write(&paths, "b\n").unwrap();
        assert_eq!(std::fs::read_to_string(paths.cmd()).unwrap(), "a\nb\n");
    }

    #[test]
    fn before_the_first_snap_only_card_end_is_taken() {
        for verb in ["usage-ask", "skin", "card", "open"] {
            let act = json!({"verb": verb, "arg": "mine", "key": "s:1"});
            let got = decide(&Offer::default(), &["mine"], &act);
            assert_eq!(got, Outcome::Refused(OUT_OF_DATE), "{verb}");
        }
    }

    #[test]
    fn a_card_takes_its_pages_from_arg() {
        let offer = Offer::of(&json!({"rows": [{"k": "s:1", "acts": []}]}));
        for (arg, want) in [("", 0), ("2", 2), ("99", 5), ("-1", 0), ("x", 0)] {
            let act = json!({"verb": "card", "key": "s:1", "arg": arg});
            let got = decide(&offer, &[], &act);
            assert_eq!(got, Outcome::Here(Here::Card("s:1".into(), want)), "{arg}");
        }
    }

    #[test]
    fn a_message_with_no_integer_n_is_ignored() {
        let mut rate = Rate::default();
        let offer = Offer::default();
        for act in [json!({"verb":"read"}), json!({"n":"1"}), json!({"n":1.5})] {
            assert!(handle(&offer, &[], &mut rate, &act, 0).is_none(), "{act}");
        }
        assert!(handle(&offer, &[], &mut rate, &json!({"n":1}), 0).is_some());
    }
}
