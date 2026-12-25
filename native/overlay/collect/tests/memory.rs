//! native/vectors/overlay-memory.json (tests/vectors/overlay-memory.ps1)
//! against memory.rs, leaks.rs and restart.rs: memory running short and a
//! program growing fast over scripted looks, the walk and the commit
//! figures given as the generator's seams gave them, the restart fuse over
//! calls, and the reduce of one listing.

mod common;

use chatq_core::time::{Instant, Zone};
use chatq_overlay_collect::leaks::{LeakState, update_leaks};
use chatq_overlay_collect::memory::{
    GB, MemLow, MemState, ProcBytes, SumsState, process_sums, reduce, update_memory,
};
use chatq_overlay_collect::restart::{RestartState, restart_due};
use chatq_overlay_collect::words::ps_int;
use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeDelta};
use common::Report;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .to_utc()
}

fn minutes(v: &Value) -> FixedOffset {
    FixedOffset::east_opt(v.as_i64().expect("minutes") as i32 * 60).expect("an offset")
}

/// The case's zone: Korea Standard Time, or the DST change it names.
fn zone(input: &Value) -> Zone {
    match input.get("zone") {
        Some(z) => Zone::Change {
            at: instant(z["change"].as_str().unwrap()),
            before: minutes(&z["before"]),
            after: minutes(&z["after"]),
        },
        None => Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
    }
}

/// The local time `ms` after the case's base, as the generator's
/// Get-NvOverlayMemoryAt.
fn wall(input: &Value, ms: f64) -> NaiveDateTime {
    let base = instant(input["base"].as_str().unwrap_or("2026-03-01T00:00:00Z"));
    zone(input).wall(base + TimeDelta::milliseconds(ms.round() as i64))
}

fn num(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(0.0)
}

fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn strings(v: &[String], set: bool) -> Value {
    let mut v = v.to_vec();
    if set {
        v.sort();
    }
    json!(v)
}

/// A listing as the procs seam gives it: a list, 'throw' or 'none'.
fn walk_of(v: &Value) -> Result<Option<Vec<ProcBytes>>, String> {
    match v.as_str() {
        Some("throw") => Err("the walk broke".into()),
        Some(_) => Ok(None),
        None => Ok(Some(
            arr(v)
                .iter()
                .map(|p| ProcBytes {
                    pid: p["pid"].as_i64().unwrap() as i32,
                    name: p["name"].as_str().unwrap().to_string(),
                    bytes: num(p.get("gb")) * GB,
                })
                .collect(),
        )),
    }
}

fn low(m: Option<&MemLow>) -> Value {
    m.map_or(Value::Null, MemLow::to_json)
}

fn run_memory(input: &Value) -> Value {
    let (mut st, mut sums) = (MemState::default(), SumsState::default());
    let (mut warn, mut commit) = (Value::Null, Value::Null);
    let procs = RefCell::new(json!([]));
    let walks = Cell::new(0);
    let walk = || {
        walks.set(walks.get() + 1);
        walk_of(&procs.borrow())
    };
    let mut out = Vec::new();
    for lk in arr(&input["looks"]) {
        let now = wall(input, num(lk.get("atSec")) * 1000.0);
        if let Some(v) = lk.get("warn") {
            warn = v.clone();
        }
        if let Some(v) = lk.get("commit") {
            commit = v.clone();
        }
        if let Some(v) = lk.get("procs") {
            *procs.borrow_mut() = v.clone();
        }
        let act = lk.get("act").and_then(Value::as_bool).unwrap_or(true);
        let c = commit.clone();
        let figures = move || {
            c.as_object()
                .map(|c| (num(c.get("limit")) * GB, num(c.get("free")) * GB))
        };
        walks.set(0);
        let mut said = Vec::new();
        let r = update_memory(
            &mut st,
            &mut sums,
            now,
            ps_int(Some(&warn)),
            act,
            &figures,
            &walk,
            &mut said,
        );
        let (r, error) = match r {
            Ok(r) => (r, None),
            Err(e) => (st.low.clone(), Some(e)),
        };
        out.push(json!({
            "result": low(r.as_ref()),
            "said": said,
            "news": low(st.news.take().as_ref()),
            "memSaid": st.said,
            "walks": walks.get(),
            "error": error,
        }));
    }
    Value::Array(out)
}

fn run_leaks(input: &Value) -> Value {
    let (mut st, mut sums) = (LeakState::default(), SumsState::default());
    let set = input["unordered"].as_bool().unwrap_or(false);
    let mut gb = 0.0;
    let procs = RefCell::new(json!([]));
    let walks = Cell::new(0);
    let walk = || {
        walks.set(walks.get() + 1);
        walk_of(&procs.borrow())
    };
    let mut out = Vec::new();
    for lk in arr(&input["looks"]) {
        let now = wall(input, num(lk.get("atSec")) * 1000.0);
        if let Some(v) = lk.get("gb") {
            gb = num(Some(v));
        }
        if let Some(v) = lk.get("procs") {
            *procs.borrow_mut() = v.clone();
        }
        for t in lk.get("told").map(arr).unwrap_or_default() {
            let ago = TimeDelta::milliseconds((num(t.get("agoSec")) * 1000.0).round() as i64);
            st.told_at
                .insert(t["name"].as_str().unwrap().to_string(), now - ago);
        }
        let act = lk.get("act").and_then(Value::as_bool).unwrap_or(true);
        walks.set(0);
        if lk["do"] == "sums" {
            let error = process_sums(&mut sums, now, &walk).err();
            out.push(json!({ "walks": walks.get(), "error": error }));
            continue;
        }
        let mut said = Vec::new();
        let error = update_leaks(&mut st, &mut sums, now, gb, act, &walk, &mut said).err();
        let mut leaks = st.leaks.clone();
        if set {
            leaks.sort_by(|a, b| a.name.cmp(&b.name));
        }
        let news: Vec<String> = st.news.drain(..).map(|l| l.name).collect();
        out.push(json!({
            "leaks": leaks.iter().map(|l| l.to_json()).collect::<Vec<_>>(),
            "samples": st.sample_times().map(|t| (now - t).num_milliseconds()).collect::<Vec<_>>(),
            "news": strings(&news, set),
            "said": strings(&said, set),
            "walks": walks.get(),
            "error": error,
        }));
    }
    Value::Array(out)
}

fn run_restart(input: &Value) -> Value {
    let mut st = RestartState {
        started_at: (!input["started"].is_string()).then(|| wall(input, 0.0)),
        mem_restart: input["already"].as_str().map(str::to_string),
        ..RestartState::default()
    };
    let mut out = Vec::new();
    for c in arr(&input["calls"]) {
        let now = wall(input, num(c.get("min")) * 60_000.0);
        restart_due(&mut st, c["mb"].as_f64(), now, ps_int(c.get("limit")));
        out.push(json!({ "settled": st.settled, "restart": st.mem_restart }));
    }
    Value::Array(out)
}

fn run_reduce(input: &Value) -> Value {
    let sums = reduce(&walk_of(&input["procs"]).unwrap().unwrap());
    let mut names: Vec<&str> = sums.keys().collect();
    names.sort();
    Value::Array(
        names
            .into_iter()
            .map(|n| {
                let s = sums.get(n).unwrap();
                let mut procs = s.procs.clone();
                procs.sort_by_key(|p| p.0);
                json!({
                    "name": n,
                    "bytes": s.bytes,
                    "procs": procs.iter().map(|(pid, b)| json!({ "pid": pid, "bytes": b })).collect::<Vec<_>>(),
                })
            })
            .collect(),
    )
}

#[test]
fn overlay_memory_vectors() {
    let mut rep = Report::new("overlay-memory");
    for case in common::load("overlay-memory") {
        for fl in case.flavours() {
            let got = match case.input["kind"].as_str().unwrap() {
                "memory" => run_memory(&case.input),
                "leaks" => run_leaks(&case.input),
                "restart" => run_restart(&case.input),
                "reduce" => run_reduce(&case.input),
                k => panic!("no kind {k}"),
            };
            rep.check_ordered(&case, fl, &got);
        }
    }
    rep.finish();
}
