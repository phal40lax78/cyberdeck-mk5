//! native/vectors/overlay-hostwork.json (tests/vectors/overlay-hostwork.ps1)
//! against hostwork.rs: the overlay's own host-work notes over scripted
//! passes, written to a real folder, the process table and the host alive
//! test answered by the case.

mod common;

use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::hostwork::{self, State};
use chatq_overlay_collect::types::{
    BgInfo, CiMap, Entry, Env, JobView, Pass, Proc, Seams, TextEntry, TextState,
};
use chrono::{DateTime, FixedOffset, TimeDelta, Utc};
use common::Case;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const EPOCH_TICKS: i64 = 116_444_736_000_000_000;

fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

fn base() -> Instant {
    DateTime::parse_from_rfc3339("2026-03-01T00:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

fn at(sec: &Value) -> Instant {
    base() + TimeDelta::milliseconds((sec.as_f64().unwrap() * 1000.0).round() as i64)
}

fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// `[string]$p.Name -replace '\.exe$', ''`
fn strip_exe(n: &str) -> String {
    match n.len().checked_sub(4) {
        Some(i) if n.get(i..).is_some_and(|e| e.eq_ignore_ascii_case(".exe")) => n[..i].to_string(),
        _ => n.to_string(),
    }
}

/// The case's table; a string is a listing that failed.
fn procs(v: &Value) -> Option<Vec<Proc>> {
    v.as_array().map(|l| {
        l.iter()
            .map(|x| Proc {
                pid: x["pid"].as_u64().unwrap() as u32,
                parent: x["parent"].as_u64().unwrap() as u32,
                name: strip_exe(x["name"].as_str().unwrap()),
                created: x["start"].as_str().map(|s| {
                    let t = DateTime::parse_from_rfc3339(s).unwrap();
                    (t.timestamp_millis() * 10_000 + EPOCH_TICKS) as u64
                }),
            })
            .collect()
    })
}

fn write(dir: &Path, w: &Value) {
    let p = dir.join(w["name"].as_str().unwrap());
    let t = match w.get("note") {
        Some(n) => n.to_string(),
        None => w["text"].as_str().unwrap().to_string(),
    };
    let before = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
    std::fs::write(&p, t).unwrap();
    if let Some(s) = w.get("mtimeSec") {
        let f = std::fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(at(s).into()).unwrap();
    } else if let Some(b) = before {
        // a rewrite inside one file-time tick (~16 ms on Windows) keeps the
        // old write time, which the overlay's stamp check cannot tell from
        // no rewrite (PowerShell's has the same limit): make the tick differ
        let f = std::fs::File::options().write(true).open(&p).unwrap();
        if f.metadata().unwrap().modified().unwrap() <= b {
            f.set_modified(b + std::time::Duration::from_secs(1))
                .unwrap();
        }
    }
}

fn entries(v: &Value) -> Vec<Entry> {
    arr(v)
        .into_iter()
        .map(|e| serde_json::from_value(e).unwrap())
        .collect()
}

/// The folder's files by name, each `.json` parsed, a chat's file its name.
fn look(dir: &Path) -> Value {
    let mut names: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_type().unwrap().is_file())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    names.sort();
    let files: Vec<Value> = names
        .into_iter()
        .map(|(n, p)| {
            let json = Path::new(&n)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"));
            let mut note = Value::Null;
            if json {
                let b = std::fs::read(&p).unwrap();
                let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b);
                note = serde_json::from_slice(b).unwrap_or(Value::Null);
                if let Some(cs) = note.get_mut("chats").and_then(Value::as_array_mut) {
                    for c in cs {
                        if let Some(f) = c
                            .get("file")
                            .and_then(Value::as_str)
                            .filter(|f| !f.is_empty())
                        {
                            let leaf = f.rsplit(['\\', '/']).next().unwrap().to_string();
                            c["file"] = json!(leaf);
                        }
                    }
                }
            }
            json!({ "name": n, "note": note })
        })
        .collect();
    json!({ "files": files })
}

fn run(case: &Case, i: usize, fl: Flavour) -> Value {
    let input = &case.input;
    let root =
        std::env::temp_dir().join(format!("chatq-hostwork-{}-{i}-{fl:?}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("host-work");
    std::fs::create_dir_all(&dir).unwrap();
    for w in arr(&input["pre"]) {
        write(&dir, &w);
    }
    let mut texts = TextState::default();
    for (sid, n) in input["texts"].as_object().unwrap() {
        let p = root.join(format!("{sid}.jsonl"));
        std::fs::write(&p, "x".repeat(n.as_u64().unwrap() as usize)).unwrap();
        texts.text.insert(
            sid.clone(),
            TextEntry {
                path: Some(p),
                ..TextEntry::default()
            },
        );
    }
    let table: Rc<RefCell<Option<Vec<Proc>>>> = Rc::new(RefCell::new(procs(&input["procs"])));
    let alive: std::sync::Arc<std::sync::Mutex<Vec<i32>>> = Default::default();
    let mut seams = Seams::real();
    {
        let t = table.clone();
        seams.procs = Box::new(move || t.borrow().clone());
    }
    let mut st = State::default();
    st.dir = Some(dir.clone());
    {
        let a = alive.clone();
        st.alive = Some(Box::new(move |pid, _| a.lock().unwrap().contains(&pid)));
    }
    let mut env = Env::real(fl);
    env.zone = zone();
    let mut chains = HashMap::new();
    let mut out = Vec::new();
    for p in arr(&input["passes"]) {
        if let Some(v) = p.get("procs") {
            *table.borrow_mut() = procs(v);
        }
        if let Some(v) = p.get("alive") {
            *alive.lock().unwrap() = arr(v).iter().map(|x| x.as_i64().unwrap() as i32).collect();
        }
        for w in arr(&p["touch"]) {
            write(&dir, &w);
        }
        let live = entries(&p["live"]);
        let print = entries(&p["print"]);
        let mut bg = CiMap::new();
        if let Some(o) = p["bg"].as_object() {
            for (sid, b) in o {
                bg.insert(
                    sid.clone(),
                    BgInfo {
                        workflows: b["workflows"].as_i64().unwrap() as i32,
                        agents: b["agents"].as_i64().unwrap() as i32,
                        shells: b["shells"].as_i64().unwrap_or(0) as i32,
                        ..BgInfo::default()
                    },
                );
            }
        }
        let jobs: Vec<JobView> = arr(&p["jobs"])
            .into_iter()
            .map(|j| JobView {
                job: j,
                ..JobView::default()
            })
            .collect();
        let pass = Pass::start(at(&p["atSec"]), zone());
        hostwork::update(
            &mut st,
            &mut chains,
            &live,
            &print,
            &bg,
            &jobs,
            &texts,
            &pass,
            &seams,
            &env,
        );
        out.push(look(&dir));
    }
    let _ = std::fs::remove_dir_all(&root);
    Value::Array(out)
}

#[test]
fn overlay_hostwork_vectors() {
    let mut rep = common::Report::new("overlay-hostwork");
    for (i, case) in common::load("overlay-hostwork").iter().enumerate() {
        for fl in case.flavours() {
            let got = run(case, i, fl);
            rep.check_ordered(case, fl, &got);
        }
    }
    rep.finish();
}
