//! usage.rs's unit tests: the alerts'
//! texts and log lines (what a person reads, spec D11), and the claim's
//! branches. The keys the file holds after are the vector's
//! (native/vectors/usage-keys.json).

use super::*;
use chatq_core::fsx;
use chatq_core::time::stamp_utc;
use chrono::{DateTime, TimeDelta};
use serde_json::{Map, json};
use std::cell::RefCell;
use std::path::Path;
use std::time::Duration;

fn utc(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap()
        .with_timezone(&chrono::Utc)
}

fn kst() -> Zone {
    Zone::Fixed(chrono::FixedOffset::east_opt(9 * 3600).unwrap())
}

struct Fix {
    paths: Paths,
    culture: Culture,
    now: Instant,
    logged: RefCell<Vec<String>>,
}

impl Drop for Fix {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.paths.root);
    }
}

impl Fix {
    fn new(name: &str) -> Fix {
        let root =
            std::env::temp_dir().join(format!("chatq-send-usage-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data")).unwrap();
        Fix {
            paths: Paths::new(root.to_str().unwrap()),
            culture: Culture::invariant(),
            // 21:00 in Seoul
            now: utc("2026-10-15T12:00:00Z"),
            logged: RefCell::default(),
        }
    }

    fn cx<'a>(&'a self, log: &'a dyn Fn(&str)) -> Ctx<'a> {
        Ctx {
            paths: &self.paths,
            now: self.now,
            fl: Flavour::Core,
            zone: kst(),
            culture: &self.culture,
            log,
        }
    }

    /// The file as the keys it holds.
    fn keys(&self) -> Vec<String> {
        let t = fs::read_to_string(file(&self.paths)).unwrap();
        serde_json::from_str::<Map<String, Value>>(&t)
            .unwrap()
            .keys()
            .cloned()
            .collect()
    }

    fn write(&self, body: &str) {
        fs::write(file(&self.paths), body).unwrap();
    }
}

#[test]
fn a_key_is_claimed_once() {
    let f = Fix::new("once");
    let log = |_: &str| {};
    let cx = f.cx(&log);
    // a key far enough ahead not to be pruned as passed
    let soon = f.now.timestamp() / 60 + 10;
    let (a, b) = (format!("s|claude|{soon}"), format!("s|claude|{}", soon + 1));
    assert_eq!(claim(&cx, &a), Ok(true));
    assert_eq!(
        claim(&cx, &a.to_uppercase()),
        Ok(false),
        "keys are case-blind"
    );
    assert_eq!(claim(&cx, &b), Ok(true));
    let t = fs::read_to_string(file(&f.paths)).unwrap();
    let v: Value = serde_json::from_str(&t).unwrap();
    assert_eq!(v[&a], "2026-10-15T12:00:00.0000000Z");
    assert!(
        t.contains('\n'),
        "written as ConvertTo-Json writes it: indented"
    );
}

#[test]
fn a_file_that_cannot_be_read_holds_nothing() {
    let f = Fix::new("unreadable");
    let log = |_: &str| {};
    let key = format!("s|claude|{}", f.now.timestamp() / 60 + 10);
    f.write("{not json");
    assert_eq!(claim(&f.cx(&log), &key), Ok(true));
    f.write("[1, 2]");
    assert_eq!(claim(&f.cx(&log), &key), Ok(true));
    assert_eq!(f.keys(), [key]);
}

#[test]
fn a_save_drops_what_is_over() {
    let f = Fix::new("prune");
    let now_min = f.now.timestamp() / 60;
    let day = 24 * 60;
    let stamp = |m: i64| stamp_utc(f.now - TimeDelta::minutes(m));
    let mut body = Map::new();
    let mut put = |k: String, at: String| body.insert(k, at.into());
    // the reset passed more than a day ago: gone; a day less a minute: kept
    put(format!("r|claude|{}", now_min - day - 1), stamp(1));
    put(format!("r|claude|{}", now_min - day + 1), stamp(1));
    // an x key of the 5-hour window lives 5 h, any other 7 days
    put("t|Claude||5h|90|x".into(), stamp(5 * 60 + 1));
    put("t|Claude||5h|75|x".into(), stamp(5 * 60 - 1));
    put("t|Claude||week|90|x".into(), stamp(5 * 60 + 1));
    put("t|Claude||week|75|x".into(), stamp(7 * day + 1));
    // a value that is no time is dropped
    put("s|claude|1".into(), "never".into());
    f.write(&Value::Object(body).to_string());
    let log = |_: &str| {};
    assert_eq!(claim(&f.cx(&log), "s|claude|9999999999"), Ok(true));
    assert_eq!(
        f.keys(),
        [
            "t|Claude||week|90|x",
            "t|Claude||5h|75|x",
            format!("r|claude|{}", now_min - day + 1).as_str(),
            "s|claude|9999999999",
        ]
    );
}

#[test]
fn at_most_200_keys_are_kept_the_oldest_going() {
    let f = Fix::new("cap");
    let o: Map<String, Value> = (0..200)
        .map(|n| {
            (
                format!("s|a|{}", 99_000_000 + n),
                stamp_utc(f.now - TimeDelta::minutes(500 - n)).into(),
            )
        })
        .collect();
    f.write(&Value::Object(o).to_string());
    let log = |_: &str| {};
    assert_eq!(claim(&f.cx(&log), "s|b|99000000"), Ok(true));
    let keys = f.keys();
    assert_eq!(keys.len(), 200);
    assert!(!keys.contains(&"s|a|99000000".to_string()));
    assert_eq!(keys[199], "s|b|99000000");
}

#[test]
fn a_lock_that_is_held_is_an_error_and_nothing_is_written() {
    let f = Fix::new("locked");
    let lock = Path::new(&f.paths.data).join("usage-alerts.lock");
    let _held = fsx::try_lock(&lock).unwrap();
    let log = |_: &str| {};
    let t = std::time::Instant::now();
    assert_eq!(
        claim(&f.cx(&log), "s|claude|100"),
        Err("data/usage-alerts.lock is held by another process".into())
    );
    assert!(t.elapsed() >= Duration::from_secs(3));
    assert!(!file(&f.paths).exists());
}

fn lane(until: &str, at: &str) -> (Instant, Instant) {
    (utc(until), utc(at))
}

fn job(state: &str, extra: Value) -> Value {
    let mut j = serde_json::json!({ "state": state, "provider": "claude" });
    for (k, v) in extra.as_object().unwrap() {
        j[k] = v.clone();
    }
    j
}

/// What `send` was asked: text, priority, kind.
type Asked = RefCell<Vec<(String, i32, String)>>;

fn soon(
    f: &Fix,
    sent: &mut Vec<String>,
    tried: &mut Option<Instant>,
    queued: &[Value],
    asked: &Asked,
) -> Result<bool, String> {
    soon_at(f, sent, tried, queued, 1, asked)
}

fn soon_at(
    f: &Fix,
    sent: &mut Vec<String>,
    tried: &mut Option<Instant>,
    queued: &[Value],
    slots: u32,
    asked: &Asked,
) -> Result<bool, String> {
    let (until, at) = lane("2026-10-15T12:07:00Z", "2026-10-15T08:00:00Z");
    let b = BlockedLane {
        lane: "claude",
        until,
        kind: "limit",
        at: Some(at),
    };
    let log = |s: &str| f.logged.borrow_mut().push(s.to_string());
    usage_soon(
        &f.cx(&log),
        &b,
        queued,
        slots,
        sent,
        tried,
        &mut |t, p, k| {
            asked.borrow_mut().push((t.to_string(), p, k.to_string()));
        },
    )
}

#[test]
fn the_soon_alert_says_when_and_how_many() {
    let f = Fix::new("soon");
    let asked = Asked::default();
    let (mut sent, mut tried) = (Vec::new(), None);
    // 12:07Z is 21:07 in Seoul, today
    assert_eq!(
        soon(
            &f,
            &mut sent,
            &mut tried,
            &[job("queued", json!({}))],
            &asked
        ),
        Ok(true)
    );
    assert_eq!(
        asked.borrow()[0],
        (
            "Claude resets 21:07 \u{B7} 1 queued \u{B7} it goes then".to_string(),
            0,
            "soon".to_string()
        )
    );
    assert_eq!(
        f.logged.borrow()[0],
        "claude resets at 21:07 with 1 queued - soon alert sent"
    );
    assert_eq!(
        sent,
        [format!(
            "s|claude|{}",
            utc("2026-10-15T12:07:00Z").timestamp() / 60
        )]
    );
    assert_eq!(f.keys(), sent);
    assert_eq!(tried, None);
}

#[test]
fn the_soon_alert_counts_only_the_jobs_the_reset_does_not_pass() {
    let f = Fix::new("soon-n");
    let asked = Asked::default();
    let queued = [
        job("queued", json!({})),
        job(
            "Queued",
            json!({ "notBefore": "2026-10-15T12:07:00.0000000Z" }),
        ),
        job(
            "queued",
            json!({ "notBefore": "2026-10-15T12:08:00.0000000Z" }),
        ),
        job("running", json!({})),
        job("queued", json!({ "provider": "codex" })),
    ];
    assert_eq!(
        soon(&f, &mut Vec::new(), &mut None, &queued, &asked),
        Ok(true)
    );
    assert_eq!(
        asked.borrow()[0].0,
        "Claude resets 21:07 \u{B7} 2 queued \u{B7} they go then, one at a time"
    );
}

#[test]
fn the_soon_alert_says_how_they_go_at_n_slots() {
    let chat = |s: &str| job("queued", json!({ "sessionId": s }));
    let words = |name: &str, slots: u32, queued: &[Value]| {
        let f = Fix::new(name);
        let asked = Asked::default();
        assert_eq!(
            soon_at(&f, &mut Vec::new(), &mut None, queued, slots, &asked),
            Ok(true)
        );
        asked.borrow()[0].0.clone()
    };
    let four = [chat("a"), chat("b"), chat("c"), chat("d")];
    let tail = |t: String| t.split(" \u{B7} ").last().unwrap().to_string();
    // more chats than slots: k at a time; as many: k at once
    assert_eq!(
        tail(words("soon-4-3", 3, &four)),
        "they go then, 3 at a time"
    );
    assert_eq!(tail(words("soon-4-4", 4, &four)), "they go then, 4 at once");
    assert_eq!(
        tail(words("soon-4-1", 1, &four)),
        "they go then, one at a time"
    );
    // two jobs of one chat and one of another: two chats, a job after a job
    let same = [chat("a"), chat("A"), chat("b")];
    assert_eq!(
        tail(words("soon-same", 4, &same)),
        "they go then, 2 at a time"
    );
    // a job with no session is a chat of its own
    let none = [job("queued", json!({})), job("queued", json!({}))];
    assert_eq!(
        tail(words("soon-none", 4, &none)),
        "they go then, 2 at once"
    );
    // one job, any N
    assert_eq!(tail(words("soon-one", 4, &four[..1])), "it goes then");
}

#[test]
fn a_key_claimed_already_is_remembered_and_sends_nothing() {
    let f = Fix::new("soon-again");
    let asked = Asked::default();
    let q = [job("queued", json!({}))];
    assert_eq!(soon(&f, &mut Vec::new(), &mut None, &q, &asked), Ok(true));
    let mut sent = Vec::new();
    assert_eq!(soon(&f, &mut sent, &mut None, &q, &asked), Ok(false));
    assert_eq!(sent.len(), 1);
    assert_eq!(asked.borrow().len(), 1);
    // a key already in the process's list is not added twice
    assert_eq!(soon(&f, &mut sent, &mut None, &q, &asked), Ok(false));
    assert_eq!(sent.len(), 1);
}

#[test]
fn a_claim_that_threw_is_tried_again_in_5_minutes() {
    let f = Fix::new("soon-err");
    let _held = fsx::try_lock(&Path::new(&f.paths.data).join("usage-alerts.lock")).unwrap();
    let asked = Asked::default();
    let (mut sent, mut tried) = (Vec::new(), None);
    let r = soon(
        &f,
        &mut sent,
        &mut tried,
        &[job("queued", json!({}))],
        &asked,
    );
    assert_eq!(
        r,
        Err("data/usage-alerts.lock is held by another process".into())
    );
    assert!(sent.is_empty() && asked.borrow().is_empty());
    assert_eq!(tried, Some(f.now));
    assert_eq!(
        f.logged.borrow()[0],
        "usage soon alert: data/usage-alerts.lock is held by another process"
    );
}

fn reset(f: &Fix, cfg: &Value, was: &Value, jobs: &[Value], asked: &Asked) -> bool {
    let log = |s: &str| f.logged.borrow_mut().push(s.to_string());
    let j = job("queued", json!({ "seq": 12 }));
    usage_reset(&f.cx(&log), cfg, &j, was, jobs, &mut |t, p, k| {
        asked.borrow_mut().push((t.to_string(), p, k.to_string()));
    })
}

fn was(kind: &str) -> Value {
    json!({ "Until": "2026-10-15T09:00:00.0000000Z", "Type": kind, "Source": "usage" })
}

#[test]
fn the_reset_alert_goes_once_per_lane_and_reset() {
    let f = Fix::new("reset");
    let asked = Asked::default();
    let jobs = [
        job("queued", json!({})),
        job("queued", json!({})),
        job("done", json!({})),
    ];
    assert!(reset(&f, &json!({}), &was("limit"), &jobs, &asked));
    assert_eq!(
        asked.borrow()[0],
        (
            "Claude limit reset \u{B7} 2 queued \u{B7} sending #12 now".to_string(),
            1,
            "reset".to_string()
        )
    );
    assert_eq!(
        f.logged.borrow()[0],
        "claude limit reset with 2 queued - reset alert sent"
    );
    assert_eq!(
        f.keys(),
        [format!(
            "r|claude|{}",
            utc("2026-10-15T09:00:00Z").timestamp() / 60
        )]
    );
    assert!(!reset(&f, &json!({}), &was("limit"), &jobs, &asked), "once");
    assert_eq!(asked.borrow().len(), 1);
}

#[test]
fn the_reset_alert_needs_a_limit_two_queued_and_the_setting() {
    let f = Fix::new("reset-not");
    let asked = Asked::default();
    let two = [job("queued", json!({})), job("queued", json!({}))];
    for kind in ["probe failed", "Login Needed", "overloaded"] {
        assert!(!reset(&f, &json!({}), &was(kind), &two, &asked), "{kind}");
    }
    assert!(
        !reset(&f, &json!({}), &json!({ "Type": "limit" }), &two, &asked),
        "no Until"
    );
    assert!(
        !reset(&f, &json!({}), &was("limit"), &two[..1], &asked),
        "one queued"
    );
    let other = [
        job("queued", json!({})),
        job("queued", json!({ "provider": "codex" })),
    ];
    assert!(
        !reset(&f, &json!({}), &was("limit"), &other, &asked),
        "another lane"
    );
    let off = json!({ "usage": { "reset": false } });
    assert!(!reset(&f, &off, &was("limit"), &two, &asked));
    // only the boolean false is off
    assert!(reset(
        &f,
        &json!({ "usage": { "reset": "off" } }),
        &was("limit"),
        &two,
        &asked
    ));
    assert_eq!(f.keys().len(), 1);
}

#[test]
fn a_reset_claim_that_threw_is_logged_and_sends_nothing() {
    let f = Fix::new("reset-err");
    let _held = fsx::try_lock(&Path::new(&f.paths.data).join("usage-alerts.lock")).unwrap();
    let asked = Asked::default();
    let two = [job("queued", json!({})), job("queued", json!({}))];
    assert!(!reset(&f, &json!({}), &was("limit"), &two, &asked));
    assert!(asked.borrow().is_empty());
    assert_eq!(
        f.logged.borrow()[0],
        "usage reset alert: data/usage-alerts.lock is held by another process"
    );
}
