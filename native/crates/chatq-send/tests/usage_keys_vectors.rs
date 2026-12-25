//! native/vectors/usage-keys.json (tests/vectors/usage-keys.ps1) through
//! chatq_send::usage: the claim in data/usage-alerts.json and the keys it
//! leaves, the soon alert for the lanes chatq_core::gates::usage_soon finds
//! due (as chatqd's loop calls it) and the reset alert, with the push a stub
//! that records the event, the priority and the usage kind it was asked for.
//! Each case runs in a data/ of its own, in KST at the case's clock. The
//! alerts' text and the log lines are unit tests of usage.rs.

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_core::config::read_config;
use chatq_core::culture::Culture;
use chatq_core::fsx;
use chatq_core::gates::{self, BlockedLane};
use chatq_core::json::{get, to_ps_string};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone, parse_stamp_in};
use chatq_send::usage::{Ctx, claim, usage_reset, usage_soon};
use chrono::{FixedOffset, TimeDelta};
use common::{Case, Report};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::fs;
use std::path::Path;

fn at(v: &Value, fl: Flavour, zone: Zone) -> Instant {
    let s = v.as_str().unwrap_or_else(|| panic!("a stamp, not {v}"));
    parse_stamp_in(s, fl, zone).unwrap_or_else(|| panic!("a stamp, not {s}"))
}

/// usage-alerts.json as the generator reads it back: parsed, or its text
/// where it does not parse; null where there is none.
fn file_answer(path: &Path) -> Value {
    let Ok(t) = fs::read_to_string(path) else {
        return Value::Null;
    };
    serde_json::from_str::<Value>(&t).unwrap_or_else(|_| json!({ "raw": t }))
}

fn answer(case: &Case, fl: Flavour, dir: &Path) -> Value {
    let i = &case.input;
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let p = Paths::new(dir.to_str().unwrap());
    fs::create_dir_all(&p.data).unwrap();
    fs::write(p.config(), i["config"].to_string()).unwrap();
    let file = Path::new(&p.data).join("usage-alerts.json");
    if let Some(f) = i.get("file").filter(|f| !f.is_null()) {
        let body = match f.get("text") {
            Some(t) => t.as_str().unwrap().to_string(),
            None => f["json"].to_string(),
        };
        fs::write(&file, body).unwrap();
    }
    let _lock = (i["lockHeld"] == true)
        .then(|| fsx::try_lock(&Path::new(&p.data).join("usage-alerts.lock")).unwrap());

    let zone = Zone::Fixed(
        FixedOffset::east_opt(i["utcOffsetMinutes"].as_i64().unwrap() as i32 * 60).unwrap(),
    );
    let now = at(&i["now"], fl, zone);
    let cfg = read_config(&p.config(), fl);
    let culture = Culture::invariant();
    let log = |_: &str| {};
    let cx = Ctx {
        paths: &p,
        now,
        fl,
        zone,
        culture: &culture,
        log: &log,
    };
    // Send-ChatqAlert as the generator stubs it
    let asked = RefCell::new(Vec::<Value>::new());
    // a case with `slots` pins the words too: the text is in what was sent
    let slots = i.get("slots").and_then(Value::as_u64);
    let mut send = |text: &str, priority: i32, kind: &str| {
        let mut sent = json!({
            "event": "usage", "priority": priority, "usageKind": kind,
        });
        if slots.is_some() {
            sent["text"] = text.into();
        }
        asked.borrow_mut().push(sent);
    };
    let mut ans = serde_json::Map::new();

    match i["op"].as_str().unwrap() {
        "claim" => {
            let (go, error) = match claim(&cx, i["key"].as_str().unwrap()) {
                Ok(go) => (json!(go), Value::Null),
                Err(e) if e.starts_with("data/") => (Value::Null, json!(e)),
                Err(_) => (Value::Null, json!("failed")),
            };
            ans.insert("go".into(), go);
            ans.insert("error".into(), error);
        }
        "soon" => {
            let queued: Vec<Value> = i["queued"].as_array().unwrap().clone();
            let mut usage_sent: Vec<String> = i["usageSent"]
                .as_array()
                .unwrap()
                .iter()
                .map(|k| k.as_str().unwrap().to_string())
                .collect();
            let tried_start = i
                .get("soonTriedAgoMinutes")
                .and_then(Value::as_i64)
                .map(|m| now - TimeDelta::minutes(m));
            let mut tried_at = tried_start;
            let types: Vec<String> = i["blocked"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| to_ps_string(b.get("type")))
                .collect();
            let blocked: Vec<BlockedLane> = i["blocked"]
                .as_array()
                .unwrap()
                .iter()
                .zip(&types)
                .map(|(b, kind)| BlockedLane {
                    lane: b["lane"].as_str().unwrap(),
                    until: at(&b["until"], fl, zone),
                    kind,
                    at: b
                        .get("at")
                        .filter(|a| !a.is_null())
                        .map(|a| at(a, fl, zone)),
                })
                .collect();
            // as soon() in chatqd's loop: the gate, the keys the file has
            // already marked, the send half for the rest, stopping at an Err
            let gate = gates::usage_soon(
                &cfg,
                &blocked,
                &queued,
                &usage_sent,
                tried_at,
                now,
                fl,
                zone,
            );
            let have = fsx::read_json(&file, fl);
            let mut left = Vec::new();
            for key in &gate.due {
                if gates::soon_already_sent(have.as_ref(), key, fl) {
                    usage_sent.push(key.clone());
                } else {
                    left.push(key);
                }
            }
            for key in left {
                let b = blocked
                    .iter()
                    .find(|b| gates::soon_key(b.lane, b.until) == *key)
                    .unwrap();
                let n = slots.unwrap_or(1) as u32;
                if usage_soon(
                    &cx,
                    b,
                    &queued,
                    n,
                    &mut usage_sent,
                    &mut tried_at,
                    &mut send,
                )
                .is_err()
                {
                    break;
                }
            }
            usage_sent.sort_by_key(|k| k.to_lowercase());
            let tried = match tried_at {
                None => "none",
                Some(t) if t == now => "now",
                Some(t) if Some(t) == tried_start => "unchanged",
                _ => "other",
            };
            ans.insert("sent".into(), Value::Array(asked.borrow().clone()));
            ans.insert("usageSent".into(), json!(usage_sent));
            ans.insert("triedAt".into(), tried.into());
        }
        "reset" => {
            let was = i.get("was").filter(|w| !w.is_null());
            let was = was.map_or(Value::Null, |w| {
                json!({ "Until": get(Some(w), "until").cloned(), "Type": get(Some(w), "type").cloned() })
            });
            let jobs: Vec<Value> = i["jobs"].as_array().unwrap().clone();
            let went = usage_reset(&cx, &cfg, &i["job"], &was, &jobs, &mut send);
            ans.insert("returned".into(), went.into());
            ans.insert("sent".into(), Value::Array(asked.borrow().clone()));
        }
        op => panic!("no such op: {op}"),
    }
    ans.insert("file".into(), file_answer(&file));
    Value::Object(ans)
}

#[test]
fn every_case_leaves_the_keys_powershell_leaves() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("usage_keys_vectors");
    let mut r = Report::new("usage-keys.json");
    for (n, case) in common::load("usage-keys").iter().enumerate() {
        for fl in case.flavours() {
            let dir = root.join(format!("{n:03}-{}", common::edition(fl)));
            r.check_ordered(case, fl, &answer(case, fl, &dir));
        }
    }
    r.finish();
}
