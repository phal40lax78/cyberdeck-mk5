//! native/vectors/lane.json: the lane's gate as PowerShell answers it,
//! by [lane::gate] over a scripted [LaneIo].
//!
//! kind `confirm`: a list of passes that carry W, each under UTC, India and
//! SA Pacific with en-US and fi-FI, under both flavours. A pass's answer is
//! `{result, threw, calls, w}`. The runner maps what native decided onto the
//! stand-in calls PowerShell makes: the two auto-outage calls first (chatqd
//! makes them before the gate), then the probe, block, status and log calls in
//! order, then `usage-reset` or `complete`; the alerts are
//! the verdict's, compared as a list of their own, since native sends them
//! with the pass's one step rather than where the gate meets them. W is
//! compared as maps of pairs by key spelling and value. kind `status`:
//! [lane::parse_status] on the file's bytes. kind `autogate`:
//! [autooutage::clear], then [autooutage::enter], over a data/ of the case's
//! own: what each says, the watcher log's lines and W after.

mod common;

use chatq_core::autooutage;
use chatq_core::culture::Culture;
use chatq_core::lane::{self, Alert, Gate, LaneIo, Page};
use chatq_core::paths::Paths;
use chatq_core::probe::Probe;
use chatq_core::state::WatchState;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{DateTime, Duration, FixedOffset, Utc};
use serde_json::{Map, Value, json};
use std::collections::VecDeque;
use std::fs;
use std::path::Path;

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

/// The world a pass runs in: the clock moves on where the stand-ins move it.
struct Fake {
    now: Instant,
    culture: Culture,
    zone: Zone,
    fl: Flavour,
    probes: VecDeque<Value>,
    blocks: VecDeque<Value>,
    pages: VecDeque<Value>,
    probe_seconds: f64,
    calls: Vec<String>,
}

fn seconds(s: f64) -> Duration {
    Duration::nanoseconds((s * 1e9).round() as i64)
}

impl LaneIo for Fake {
    fn now(&mut self) -> Instant {
        self.now
    }
    fn culture(&self) -> &Culture {
        &self.culture
    }
    fn zone(&self) -> Zone {
        self.zone
    }
    fn flavour(&self) -> Flavour {
        self.fl
    }
    fn probe(&mut self, job: &Value) -> Result<Probe, String> {
        let provider = chatq_core::json::to_ps_string(chatq_core::json::get(Some(job), "provider"));
        self.calls.push(format!("probe {provider}"));
        let a = self
            .probes
            .pop_front()
            .expect("the code probed once more than the case says");
        self.now += seconds(self.probe_seconds);
        if let Some(t) = a.get("throw") {
            return Err(t.as_str().unwrap().to_string());
        }
        let flag = |k: &str| a.get(k).and_then(Value::as_bool).unwrap_or(false);
        let text = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_string);
        Ok(Probe {
            allowed: flag("Allowed"),
            limited: flag("Limited"),
            overloaded: flag("Overloaded"),
            auth: flag("Auth"),
            refused: flag("Refused"),
            no_turn: flag("NoTurn"),
            until: a.get("Until").and_then(Value::as_str).map(instant),
            kind: text("Type"),
            error: text("Error"),
            detail: text("Detail"),
        })
    }
    fn block(&mut self, job: &Value) -> Result<Option<Instant>, String> {
        let codex = chatq_core::json::eq_str(chatq_core::json::get(Some(job), "provider"), "codex");
        let home = chatq_core::json::to_ps_string(chatq_core::json::get(Some(job), "home"));
        self.calls.push(format!(
            "block {} {home}",
            if codex { "codex" } else { "claude" }
        ));
        let a = self
            .blocks
            .pop_front()
            .expect("the code read a block once more than the case says");
        if let Some(t) = a.get("throw") {
            return Err(t.as_str().unwrap().to_string());
        }
        if a.get("none").is_some() {
            return Ok(None);
        }
        Ok(Some(instant(a["until"].as_str().unwrap())))
    }
    fn status(&mut self) -> Page {
        self.calls.push("status".into());
        let a = self
            .pages
            .pop_front()
            .expect("the code read the page once more than the case says");
        assert!(a.get("throw").is_none(), "a page read never throws");
        self.now += seconds(a["seconds"].as_f64().unwrap_or(0.0));
        match a["status"].as_str() {
            Some(s) => Page::Status(s.to_string()),
            None => Page::NoAnswer,
        }
    }
    fn log(&mut self, line: &str) {
        self.calls.push(format!("log {line}"));
    }
}

fn list(v: Option<&Value>) -> VecDeque<Value> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().cloned().collect())
        .unwrap_or_default()
}

/// W as a case seeds it: the lists of pairs, in the encoding a step's `w`
/// carries, so null and false pairs reach the state as they reach chatqd's.
fn seeded(seed: Option<&Value>) -> WatchState {
    let mut w = WatchState::default().to_w();
    if let Some(s) = seed {
        for (name, tag) in [
            ("blocked", Some("psobject")),
            ("outage", Some("hashtable")),
            ("lastAllowed", None),
            ("probeFails", None),
            ("authAlerted", None),
        ] {
            let pairs: Vec<Value> = s[name]
                .as_array()
                .unwrap_or_else(|| panic!("W {name}"))
                .iter()
                .map(|p| {
                    let mut v = p["v"].clone();
                    if let (Some(tag), Value::Object(m)) = (tag, &mut v) {
                        let mut tagged = Map::new();
                        tagged.insert("_type".into(), tag.into());
                        tagged.extend(std::mem::take(m));
                        v = Value::Object(tagged);
                    }
                    json!({"k": p["k"], "v": v})
                })
                .collect();
            w[name] = Value::Array(pairs);
        }
    }
    WatchState::from_w(&w).expect("a seed that reads back")
}

/// W as the answer gives it: each map's pairs, sorted by key, an entry as
/// PowerShell's own fields.
fn view(w: &WatchState) -> Value {
    let out = w.to_w();
    let mut v = Map::new();
    for name in [
        "blocked",
        "outage",
        "lastAllowed",
        "probeFails",
        "authAlerted",
    ] {
        let mut pairs: Vec<Value> = out[name]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let mut e = p["v"].clone();
                if let Value::Object(m) = &mut e {
                    m.remove("_type");
                }
                json!({"k": p["k"], "v": e})
            })
            .collect();
        pairs.sort_by(|a, b| a["k"].as_str().cmp(&b["k"].as_str()));
        v.insert(name.into(), Value::Array(pairs));
    }
    Value::Object(v)
}

/// The stamp as `usage-reset` writes a `Was`.
fn was_line(b: &chatq_core::state::Blocked) -> String {
    let s = |v: &Value| chatq_core::json::to_ps_string(Some(v));
    format!(
        "usage-reset {}|{}|{}|{}",
        chatq_core::time::stamp_utc(b.until),
        s(&b.kind),
        s(&b.source),
        b.at.map_or("-".to_string(), chatq_core::time::stamp_utc)
    )
}

fn alert_line(a: &Alert) -> String {
    format!("alert {} {} {}", a.event, a.priority, a.text)
}

fn pass(who: &str, w: &mut WatchState, job: &Value, p: &Value, saved: bool, mut io: Fake) -> Value {
    io.now = instant(p["at"].as_str().unwrap());
    io.probes = list(p.get("probe"));
    io.blocks = list(p.get("block"));
    io.pages = list(p.get("status"));
    io.probe_seconds = p.get("probeSeconds").and_then(Value::as_f64).unwrap_or(0.0);
    let v = lane::gate(&mut io, w, job);
    assert!(io.probes.is_empty(), "{who}: a probe answer was left over");
    assert!(io.blocks.is_empty(), "{who}: a block answer was left over");
    assert!(io.pages.is_empty(), "{who}: a page answer was left over");
    let mut calls = vec!["clear-auto".to_string(), "enter-auto".to_string()];
    calls.append(&mut io.calls);
    let mut alerts: Vec<String> = v.alerts.iter().map(alert_line).collect();
    let (result, threw) = match &v.gate {
        Gate::Allowed { was } => {
            // a probe's allowed always makes the call, `-` for a lane with no
            // block; a reused one makes none
            if calls.iter().any(|c| c.starts_with("probe ")) {
                calls.push(was.as_ref().map_or("usage-reset -".to_string(), was_line));
            }
            (json!(true), false)
        }
        Gate::Held => (json!(false), false),
        Gate::Refused(reason) => {
            calls.push(format!("complete failed refused failed: {reason}"));
            if saved {
                alerts.push(format!(
                    "alert failed 2 {} \u{b7} {reason}",
                    chatq_core::json::to_ps_string(chatq_core::json::get(Some(job), "title"))
                ));
            }
            (json!(false), false)
        }
        Gate::Failed(_) => (Value::Null, true),
    };
    json!({"result": result, "threw": threw, "calls": calls, "alerts": alerts, "w": view(w)})
}

fn split_alerts(calls: &Value) -> (Vec<String>, Vec<String>) {
    let (mut rest, mut alerts) = (Vec::new(), Vec::new());
    for c in calls.as_array().unwrap() {
        let c = c.as_str().unwrap().to_string();
        if c.starts_with("alert ") {
            alerts.push(c);
        } else {
            rest.push(c);
        }
    }
    (rest, alerts)
}

fn confirm_case(c: &common::Case) {
    for fl in c.flavours() {
        let variants = c
            .expect(fl)
            .as_array()
            .expect("a list over the zones and cultures");
        assert_eq!(variants.len(), 6, "{}: the variants", c.name);
        for var in variants {
            let who = format!(
                "{} under {fl:?} in {} {}",
                c.name, var["zone"], var["culture"]
            );
            let off = FixedOffset::east_opt(
                i32::try_from(var["utcOffsetMinutes"].as_i64().unwrap() * 60).unwrap(),
            )
            .unwrap();
            let sep = var["timeSep"].as_str().unwrap();
            let culture = Culture {
                name: var["culture"].as_str().unwrap().to_string(),
                time_sep: sep.to_string(),
                group_sep: ",".into(),
                group_sizes: vec![3],
            };
            let mut w = seeded(c.input.get("w"));
            let saved = c
                .input
                .get("saved")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let passes = c.input["passes"].as_array().unwrap();
            let want = var["passes"].as_array().unwrap();
            assert_eq!(passes.len(), want.len(), "{who}: the passes");
            for (i, (p, e)) in passes.iter().zip(want).enumerate() {
                let who = format!("{who}, pass {}", i + 1);
                let io = Fake {
                    now: instant("2026-10-15T09:00:00Z"),
                    culture: culture.clone(),
                    zone: Zone::Fixed(off),
                    fl,
                    probes: VecDeque::new(),
                    blocks: VecDeque::new(),
                    pages: VecDeque::new(),
                    probe_seconds: 0.0,
                    calls: Vec::new(),
                };
                let job = p.get("job").unwrap_or(&c.input["job"]);
                let got = pass(&who, &mut w, job, p, saved, io);
                let (want_calls, want_alerts) = split_alerts(&e["calls"]);
                let got_calls: Vec<String> = got["calls"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_str().unwrap().to_string())
                    .collect();
                let got_alerts: Vec<String> = got["alerts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_str().unwrap().to_string())
                    .collect();
                assert_eq!(got["result"], e["result"], "{who}: the result");
                assert_eq!(got["threw"], e["threw"], "{who}: threw");
                assert_eq!(got_calls, want_calls, "{who}: the calls");
                assert_eq!(got_alerts, want_alerts, "{who}: the alerts");
                assert!(
                    common::same(&got["w"], &e["w"]),
                    "{who}: W\n  want {}\n  got  {}",
                    e["w"],
                    got["w"]
                );
            }
        }
    }
}

#[test]
fn the_gate_decides_as_powershell_does() {
    let mut n = 0;
    for c in common::load("lane") {
        if c.input["kind"] == "confirm" {
            confirm_case(&c);
            n += 1;
        }
    }
    assert!(n > 100, "{n} confirm rows");
}

#[test]
fn the_status_page_is_read_as_powershell_reads_it() {
    let mut rep = common::Report::new("lane status");
    let mut n = 0;
    for c in common::load("lane") {
        if c.input["kind"] != "status" {
            continue;
        }
        n += 1;
        for fl in c.flavours() {
            let got = match c.input.get("file").and_then(Value::as_str) {
                None => Page::NoAnswer,
                Some(f) => {
                    let mut bytes = Vec::new();
                    if c.input["bom"] == true {
                        bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
                    }
                    bytes.extend_from_slice(f.as_bytes());
                    lane::parse_status(&bytes, fl)
                }
            };
            let status = match got {
                Page::Status(s) => json!(s),
                _ => Value::Null,
            };
            rep.check(&c, fl, &json!({"status": status}));
        }
    }
    assert!(n > 20, "{n} status rows");
    rep.finish();
}

/// Get-NvLaneAutogate's data/, made anew at `root`, and the job with its
/// transcript's path.
fn auto_world(root: &Path, input: &Value) -> (Paths, Value) {
    let _ = fs::remove_dir_all(root);
    let p = Paths::new(&root.to_string_lossy());
    fs::create_dir_all(p.auto_dir()).unwrap();
    fs::create_dir_all(p.queue_dir()).unwrap();
    let text =
        |j: &Value, k: &str| chatq_core::json::to_ps_string(chatq_core::json::get(Some(j), k));
    let mut job = input["job"].clone();
    let chat = root.join("chat.jsonl");
    if let Some(lines) = input.get("chat").and_then(Value::as_array) {
        let lines: Vec<&str> = lines.iter().map(|l| l.as_str().unwrap()).collect();
        fs::write(&chat, lines.join("\n") + "\n").unwrap();
    }
    job["path"] = json!(chat.to_string_lossy());
    if let Some(m) = input.get("marker") {
        let key = format!("{}_{}.json", text(&job, "sessionId"), text(&job, "cutUuid"));
        fs::write(p.auto_dir().join(key), m.to_string()).unwrap();
    }
    if input["queued"] == true {
        let mut q = job.clone();
        q["state"] = json!("queued");
        q["createdAt"] = json!("2026-10-15T08:00:00.0000000Z");
        let file = format!("{}.json", text(&job, "id"));
        fs::write(p.queue_dir().join(file), q.to_string()).unwrap();
    }
    (p, job)
}

#[test]
fn an_auto_outage_is_cleared_and_entered_as_powershell_does() {
    let mut rep = common::Report::new("lane autogate");
    let mut n = 0;
    for (i, c) in common::load("lane").iter().enumerate() {
        if c.input["kind"] != "autogate" {
            continue;
        }
        n += 1;
        for fl in c.flavours() {
            let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("autogate-{i}-{fl:?}"));
            let (p, job) = auto_world(&root, &c.input);
            let env = autooutage::Env {
                p: &p,
                now: instant("2026-10-15T09:00:00Z"),
                fl,
                zone: Zone::Fixed(FixedOffset::east_opt(0).unwrap()),
            };
            let mut w = seeded(c.input.get("w"));
            let mut log: Vec<String> = Vec::new();
            let clear = autooutage::clear(&env, &mut w, &job, &mut |l| log.push(l.into()));
            let enter = autooutage::enter(&env, &mut w, &job, &mut |l| log.push(l.into()));
            let got = json!({"clear": clear, "enter": enter, "log": log, "w": view(&w)});
            rep.check(c, fl, &got);
            let _ = fs::remove_dir_all(&root);
        }
    }
    assert!(n >= 40, "{n} autogate rows");
    rep.finish();
}
