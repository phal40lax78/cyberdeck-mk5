//! native/vectors/overlay-livealerts.json (tests/vectors/overlay-livealerts.ps1)
//! against alerts.rs: the live alerts' candidates over scripted passes,
//! config.json and state.json in a data folder of the case's own, the
//! config's 10 s on a monotonic clock moved as the passes' wall clock is.

mod common;

use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::alerts::{self, State};
use chatq_overlay_collect::paths::OverlayPaths;
use chatq_overlay_collect::types::{AutoState, BgInfo, CiMap, Entry, Env, JobView, TextEntry};
use chrono::{DateTime, FixedOffset, TimeDelta, Utc};
use common::Case;
use serde_json::{Value, json};
use std::time::Duration;

fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

fn base() -> Instant {
    DateTime::parse_from_rfc3339("2026-03-01T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn run(case: &Case, i: usize, fl: Flavour) -> Value {
    let input = &case.input;
    let root = std::env::temp_dir().join(format!(
        "chatq-livealerts-{}-{i}-{fl:?}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let paths = OverlayPaths::from_data(&data.to_string_lossy());
    // its write time the pass's, a second before the first: two writes in
    // one tick of the file system's clock would leave it as it was
    let put = |c: &Value, sec: f64| {
        let p = paths.core.config();
        std::fs::write(&p, c.to_string()).unwrap();
        let t = base() + TimeDelta::milliseconds((sec * 1000.0).round() as i64);
        let f = std::fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(t.into()).unwrap();
    };
    put(&input["config"], -1.0);
    if let Some(s) = input["state"].as_str() {
        std::fs::write(paths.core.state(), json!({ "current": s }).to_string()).unwrap();
    } else if input["state"].is_object() {
        // a file with a set of runs
        let s = &input["state"];
        let f = json!({ "current": s["current"], "runs": s["runs"] });
        std::fs::write(paths.core.state(), f.to_string()).unwrap();
    }
    // each chat's last reply, as its transcript
    let mut texts: CiMap<TextEntry> = CiMap::new();
    if let Some(o) = input["replies"].as_object() {
        for (sid, t) in o {
            let p = data.join(format!("{sid}.jsonl"));
            let stop = t
                .as_str()
                .is_some_and(|t| t.starts_with("[Request interrupted"));
            let by = if stop { "user" } else { "assistant" };
            let line = json!({
                "type": by, "uuid": "u1", "timestamp": "2026-03-01T00:00:00Z",
                "message": { "role": by, "stop_reason": "end_turn",
                    "content": [{ "type": "text", "text": t }] },
            });
            std::fs::write(&p, format!("{line}\n")).unwrap();
            let e = TextEntry {
                path: Some(p),
                ..TextEntry::default()
            };
            texts.insert(sid.clone(), e);
        }
    }
    let mut env = Env::real(fl);
    env.zone = zone();
    let mut st = State::default();
    let mono = std::time::Instant::now();
    let mut out = Vec::new();
    for p in arr(&input["passes"]) {
        let sec = p["atSec"].as_f64().unwrap();
        if let Some(c) = p.get("config") {
            put(c, sec);
        }
        let now = zone().wall(base() + TimeDelta::milliseconds((sec * 1000.0).round() as i64));
        let idle = p["idle"].as_f64();
        let live: Vec<Entry> = arr(&p["live"])
            .into_iter()
            .map(|e| serde_json::from_value(e).unwrap())
            .collect();
        let mut auto = CiMap::new();
        if let Some(o) = p["auto"].as_object() {
            for (sid, a) in o {
                let s: AutoState =
                    serde_json::from_value(json!({ "state": a["state"], "jobId": a["jobId"] }))
                        .unwrap();
                auto.insert(sid.clone(), s);
            }
        }
        let mut bg: CiMap<BgInfo> = CiMap::new();
        if let Some(o) = p["background"].as_object() {
            for (sid, b) in o {
                let n = |k: &str| b[k].as_i64().unwrap() as i32;
                let b = BgInfo {
                    count: n("count"),
                    shells: n("shells"),
                    since: b["sinceSec"]
                        .as_f64()
                        .map(|s| base().timestamp_millis() + (s * 1000.0) as i64),
                    ..BgInfo::default()
                };
                bg.insert(sid.clone(), b);
            }
        }
        let jobs: Vec<JobView> = arr(&p["jobs"])
            .into_iter()
            .map(|j| JobView {
                job: j,
                ..JobView::default()
            })
            .collect();
        let mut logs = Vec::new();
        let mut got = alerts::update(
            &mut st,
            &live,
            &auto,
            &bg,
            &texts,
            &jobs,
            &paths,
            now,
            mono + Duration::from_secs_f64(sec),
            &move || idle,
            &env,
            &mut logs,
        );
        got.sort_by_key(|c| c.sid.to_lowercase());
        logs.sort();
        let alerts: Vec<Value> = got
            .iter()
            .map(|c| json!({ "event": c.event, "sessionId": c.sid, "jobId": c.job_id }))
            .collect();
        out.push(json!({ "alerts": alerts, "logs": logs }));
    }
    let _ = std::fs::remove_dir_all(&root);
    Value::Array(out)
}

#[test]
fn overlay_livealerts_vectors() {
    let mut rep = common::Report::new("overlay-livealerts");
    for (i, case) in common::load("overlay-livealerts").iter().enumerate() {
        for fl in case.flavours() {
            let got = run(case, i, fl);
            rep.check_ordered(case, fl, &got);
        }
    }
    rep.finish();
}
