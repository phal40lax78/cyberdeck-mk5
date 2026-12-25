//! native/vectors/overlay-hostevents.json (kept answers, no generator):
//! the host's balloons and said markers as [events::Events] makes them and
//! writes them to overlay-events.json, the pass's memory and leak news in
//! one balloon ([events::show_memory]), the file read back at a start
//! ([events::Events::read_back]) and the seen and old dropped
//! ([events::Events::prune]), against the PowerShell host's answers under
//! both flavours.

mod common;

use chatq_overlay_collect::host::events::{self, Balloon, Events, Say};
use chatq_overlay_collect::leaks::Leak;
use chatq_overlay_collect::memory::MemLow;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

/// The vector's now, 2026-10-29T03:00:00Z.
const NOW: i64 = 1_793_242_800_000;
/// The host's start.
const BASE: i64 = 1000;

fn s(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn none(_: String) {}

/// A said marker's kind or tone, one of those the host says.
fn word(v: &Value) -> &'static str {
    ["done", "late", "nostart", "dim", "warn"]
        .into_iter()
        .find(|w| v == w)
        .unwrap_or_else(|| panic!("no word {v}"))
}

fn add(input: &Value, path: PathBuf) -> Value {
    let mut ev = Events::new(path.clone(), BASE);
    for c in input["calls"].as_array().unwrap() {
        if c["call"] == "said" {
            let say = Say {
                kind: word(&c["kind"]),
                text: s(&c["text"]),
                tone: word(&c["tone"]),
                keep: c["keep"].as_i64().unwrap() as i32,
            };
            ev.said(&say, &s(&c["about"]), NOW, &mut none);
            continue;
        }
        let mut b = Balloon::new(s(&c["text"]));
        if let Some(t) = c.get("title") {
            b.title = s(t);
        }
        if let Some(m) = c.get("ms") {
            b.ms = m.as_i64().unwrap() as i32;
        }
        if let Some(i) = c.get("icon") {
            b.icon = s(i);
        }
        if let Some(k) = c.get("kind") {
            b.kind = s(k);
        }
        if let Some(k) = c.get("keys") {
            b.keys = k.as_array().unwrap().iter().map(s).collect();
        }
        ev.balloon(&b, NOW, &mut none);
    }
    let file = fs::read_to_string(&path)
        .ok()
        .map(|t| serde_json::from_str::<Value>(&t).unwrap());
    json!({ "events": ev.value(), "file": file })
}

fn memory(input: &Value, path: PathBuf) -> Value {
    let mem = input["mem"].as_object().map(|m| MemLow {
        percent: m["percent"].as_i64().unwrap() as i32,
        free_gb: m["freeGB"].as_f64().unwrap(),
        top: m["top"].as_array().unwrap().iter().map(s).collect(),
    });
    let leaks = input["leaks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| Leak {
            name: s(&l["name"]),
            grew_gb: l["grewGB"].as_f64().unwrap(),
            now_gb: l["nowGB"].as_f64().unwrap(),
            pid: l["pid"].as_i64().unwrap() as i32,
            minutes: l["minutes"].as_i64().unwrap() as i32,
        })
        .collect();
    let mut ev = Events::new(path, BASE);
    events::show_memory(&mut ev, mem, leaks, NOW, &mut none);
    ev.value()
}

fn back(input: &Value, path: PathBuf, fl: chatq_core::time::Flavour) -> Value {
    if let Some(t) = input["text"].as_str() {
        fs::write(&path, t).unwrap();
    }
    let mut ev = Events::new(path, BASE);
    ev.read_back(NOW, fl);
    ev.value()
}

fn prune(input: &Value, path: PathBuf, fl: chatq_core::time::Flavour) -> Value {
    // the events held: read back with nothing too old, the file then gone
    fs::write(&path, input["events"].to_string()).unwrap();
    let mut ev = Events::new(path.clone(), BASE);
    ev.read_back(0, fl);
    fs::remove_file(&path).unwrap();
    let ui = &input["ui"];
    ev.prune((!ui.is_null()).then_some(ui), NOW, &mut none);
    json!({ "events": ev.value(), "written": path.exists() })
}

#[test]
fn overlay_hostevents_vectors() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("overlay-hostevents");
    let mut r = common::Report::new("overlay-hostevents");
    for (i, case) in common::load("overlay-hostevents").iter().enumerate() {
        let input = &case.input;
        for fl in case.flavours() {
            let dir = root.join(format!("{i}-{}", common::edition(fl)));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            let path = dir.join("overlay-events.json");
            let got = match input["kind"].as_str().unwrap() {
                "add" => add(input, path),
                "memory" => memory(input, path),
                "back" => back(input, path, fl),
                "prune" => prune(input, path, fl),
                k => panic!("no kind '{k}'"),
            };
            r.check_ordered(case, fl, &got);
        }
    }
    r.finish();
}
