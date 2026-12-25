//! native/vectors/handover.json: [handover] against src/watcher.ps1's
//! Test-ChatqHandoverOn and Invoke-ChatqHandover (with src/chatrm.ps1's
//! Read-ChatRunAck run for real over the case's data/run-ack), under both
//! PowerShells.
//!
//! The PowerShell side stands in for everything the handover calls and the
//! answer is those calls in order, each with the clock's milliseconds since
//! the start. [Scripted] stands in for the same functions: a clock that only
//! a sleep moves, the windows' answers as files it writes when the clock
//! reaches them, the process table and the registry as the case lists them.
//! So what is compared is the whole of what the handover does, not only what
//! it returns.

mod common;

use chatq_core::handover::{self, Handed, HandoverIo, Waits};
use chatq_core::json::to_ps_string;
use chatq_core::live::stop::Parent;
use chatq_core::live::types::Entry;
use chatq_core::paths::Paths;
use chatq_core::prelive::{Act, LiveAction};
use chatq_core::runstate::Run;
use chatq_core::time::{Flavour, Instant, stamp_utc};
use chrono::{DateTime, TimeDelta, Utc};
use common::{Report, hex, load};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

fn utc(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

/// `StartTime.ToFileTimeUtc()`: what [Parent::start] holds.
fn filetime(t: Instant) -> u64 {
    let ticks = t.timestamp() * 10_000_000 + i64::from(t.timestamp_subsec_nanos()) / 100;
    u64::try_from(ticks + 116_444_736_000_000_000).unwrap()
}

fn entry(v: &Value) -> Entry {
    serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("an entry {v}: {e}"))
}

fn pids(v: &[Entry]) -> Vec<i32> {
    v.iter().map(|e| e.pid).collect()
}

/// The generator's `Write-NvHoDue` text for one window's answer: its JSON
/// with the id the handover wrote (`@id`), unless the case gives the file's
/// own text or bytes.
fn ack_bytes(a: &Value) -> Vec<u8> {
    if let Some(h) = a["rawHex"].as_str() {
        return hex(h);
    }
    let text = match a["raw"].as_str() {
        Some(raw) => raw.to_string(),
        None => {
            let mut parts = Vec::new();
            if !a["id"].is_null() {
                let id = match a["id"].as_str() {
                    Some("@id") => "hid-1".to_string(),
                    _ => to_ps_string(Some(&a["id"])),
                };
                parts.push(format!("\"id\":{}", json!(id)));
            }
            if !a["answer"].is_null() {
                parts.push(format!("\"answer\":{}", a["answer"]));
            }
            if !a["why"].is_null() {
                parts.push(format!("\"why\":{}", a["why"]));
            }
            parts.push("\"at\":\"2026-10-15T03:00:00.0000000Z\"".to_string());
            format!("{{{}}}", parts.join(","))
        }
    };
    let mut bytes = if a["bom"] == true {
        vec![0xEF, 0xBB, 0xBF]
    } else {
        Vec::new()
    };
    bytes.extend_from_slice(text.as_bytes());
    bytes
}

struct Scripted<'a> {
    input: &'a Value,
    t0: Instant,
    ms: i64,
    ack_dir: PathBuf,
    written: HashSet<usize>,
    calls: Vec<Value>,
}

impl Scripted<'_> {
    fn call(&mut self, mut c: Value) {
        c["at"] = json!(self.ms);
        self.calls.push(c);
    }

    /// The answers the clock has reached and not yet written.
    fn write_due(&mut self) {
        fs::create_dir_all(&self.ack_dir).unwrap();
        let acks = self.input["acks"].as_array().cloned().unwrap_or_default();
        for (i, a) in acks.iter().enumerate() {
            if self.written.contains(&i) || a["atMs"].as_f64().unwrap() > self.ms as f64 {
                continue;
            }
            self.written.insert(i);
            let host = a["host"].as_i64().unwrap();
            fs::write(self.ack_dir.join(format!("{host}.json")), ack_bytes(a)).unwrap();
        }
    }

    fn throws(&self, what: &str) -> bool {
        self.input["throws"] == what
    }
}

fn home_value(home: &str) -> Value {
    if home.is_empty() {
        Value::Null
    } else {
        json!(home)
    }
}

impl HandoverIo for Scripted<'_> {
    fn now(&mut self) -> Instant {
        self.t0 + TimeDelta::milliseconds(self.ms)
    }

    fn sleep(&mut self, ms: u64) {
        self.call(json!({"call": "Start-Sleep", "ms": ms}));
        self.ms += ms as i64;
        self.write_due();
    }

    fn write_run_state(&mut self, job: &Value, run: &Run) -> String {
        let host_pids: Vec<i32> = run.host_pids.iter().copied().filter(|h| *h != 0).collect();
        self.call(json!({
            "call": "Write-ChatRunState",
            "phase": "handover",
            "jobId": to_ps_string(job.get("id")),
            "hostPids": host_pids,
            "oldProcess": run.old_process,
            "away": run.away,
            "beside": run.beside,
        }));
        self.write_due();
        "hid-1".to_string()
    }

    fn parent_of(&mut self, e: &Entry) -> Result<Option<Parent>, String> {
        self.call(json!({"call": "Get-ChatParentProcess", "pid": e.pid}));
        if self.throws("parent") {
            return Err("the process table cannot be read".into());
        }
        let p = &self.input["parents"][e.pid.to_string()];
        if p.is_null() {
            return Ok(None);
        }
        Ok(Some(Parent {
            pid: p["pid"].as_u64().unwrap() as u32,
            name: p["name"].as_str().unwrap().to_string(),
            start: p["start"].as_str().map(|s| filetime(utc(s))),
        }))
    }

    fn still_there(&mut self, home: &str, sid: &str, asked: &[i32]) -> Result<Vec<i32>, String> {
        self.call(json!({
            "call": "Get-ChatqStillThere",
            "home": home_value(home),
            "sid": sid,
            "pids": asked,
        }));
        if self.throws("stillThere") {
            return Err("the process table cannot be read".into());
        }
        let stays: Vec<i64> = self.input["stays"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_i64().unwrap())
            .collect();
        Ok(asked
            .iter()
            .copied()
            .filter(|p| {
                stays.contains(&i64::from(*p))
                    || self.input["leaves"][p.to_string()]
                        .as_f64()
                        .is_some_and(|at| at > self.ms as f64)
            })
            .collect())
    }

    fn idle_ended(&mut self, sid: &str, host_pid: i32, host_start: Option<Instant>) {
        self.call(json!({
            "call": "Add-ChatIdleEnded",
            "sid": sid,
            "hostPid": host_pid,
            "hostStart": host_start.map(stamp_utc),
        }));
    }

    fn live_sessions(&mut self, home: &str) -> Result<Vec<Entry>, String> {
        self.call(json!({
            "call": "Get-ChatqLiveSessions",
            "home": home_value(home),
            "registryOnly": true,
        }));
        if self.throws("liveSessions") {
            return Err("the registry cannot be read".into());
        }
        Ok(self.input["live2"]
            .as_array()
            .unwrap()
            .iter()
            .map(entry)
            .collect())
    }

    fn live_action(&mut self, job: &Value, live: &[Entry]) -> LiveAction {
        self.call(json!({
            "call": "Resolve-ChatqLiveAction",
            "jobId": to_ps_string(job.get("id")),
            "live": pids(live),
        }));
        let a = &self.input["action2"];
        let action = match a["action"].as_str().unwrap() {
            "run" => Act::Run,
            "defer" => Act::Defer,
            "stop" => Act::Stop,
            "warn" => Act::Warn,
            other => panic!("action2 {other}"),
        };
        LiveAction {
            action,
            live: live.to_vec(),
            background: None,
            beside: !a["beside"].is_null(),
        }
    }

    fn wlog(&mut self, text: &str) {
        self.call(json!({"call": "Write-ChatqWatchLog", "text": text}));
    }
}

fn pid_list(v: &[Entry]) -> Value {
    json!(pids(v))
}

fn handed(h: &Handed) -> (Value, Value, bool, Value, Value) {
    // result, beside, closed, act, live
    match h {
        Handed::InUse { closed, turn } => (
            json!("in-use"),
            Value::Null,
            *closed,
            json!({"action": "defer", "beside": null, "why": if *turn { "turn" } else { "in-use" }}),
            Value::Null,
        ),
        Handed::Left { live, closed } => (
            json!("left"),
            Value::Null,
            *closed,
            Value::Null,
            live.as_ref().map_or(Value::Null, |l| pid_list(l)),
        ),
        Handed::Defer { act, live, closed } => (
            json!("defer"),
            Value::Null,
            *closed,
            json!({
                "action": act.action.as_str(),
                "beside": if act.beside { json!("background") } else { Value::Null },
                "why": null,
            }),
            pid_list(live),
        ),
        Handed::Beside {
            beside,
            live,
            closed,
        } => (
            json!("beside"),
            json!(beside),
            *closed,
            Value::Null,
            pid_list(live),
        ),
    }
}

fn run_handover(dir: &Path, fl: Flavour, input: &Value) -> Value {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let p = Paths::new(dir.to_str().unwrap());
    fs::create_dir_all(&p.data).unwrap();
    fs::create_dir_all(p.run_ack_dir()).unwrap();
    let mut io = Scripted {
        input,
        t0: utc("2026-10-15T03:00:00.0000000Z"),
        ms: -1,
        ack_dir: p.run_ack_dir(),
        written: HashSet::new(),
        calls: Vec::new(),
    };
    // an answer already there, from an earlier handover: the ones before
    // the clock starts
    io.write_due();
    io.ms = 0;
    let r = &input["run"];
    let mut run = Run {
        host_pids: r["hostPids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h.as_i64().unwrap() as i32)
            .collect(),
        old_process: r["oldProcess"].as_str().unwrap().to_string(),
        away: r["away"].as_bool(),
        beside: None,
        handover_id: None,
        tab_closed: false,
    };
    let live: Vec<Entry> = input["live"]
        .as_array()
        .unwrap()
        .iter()
        .map(entry)
        .collect();
    let w = &input["waits"];
    let waits = Waits {
        ack: w["ack"].as_f64().unwrap(),
        leave: w["leave"].as_f64().unwrap(),
        poll_ms: w["pollMs"].as_u64().unwrap(),
    };
    let got = handover::handover(&mut io, &p, fl, &input["job"], &live, &mut run, &waits);
    let (result, beside, closed, act, live_out) = match &got {
        Ok(h) => handed(h),
        Err(_) => (Value::Null, Value::Null, false, Value::Null, Value::Null),
    };
    json!({
        "threw": got.is_err(),
        "result": result,
        "beside": beside,
        "closed": closed,
        "act": act,
        "live": live_out,
        "run": {"handoverId": run.handover_id, "tabClosed": run.tab_closed},
        "calls": io.calls,
        "clockMs": io.ms,
    })
}

fn run_on(input: &Value) -> Value {
    let mut cfg = json!({"other": 1});
    if input["has"] == true {
        cfg["handover"] = input["value"].clone();
    }
    json!({"on": handover::on(&cfg, input["off"] == true)})
}

#[test]
fn every_handover_as_powershell_makes_it() {
    let cases = load("handover");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/handover_vectors");
    let mut report = Report::new("handover.json");
    for (i, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            let got = match case.input["kind"].as_str() {
                Some("on") => run_on(&case.input),
                Some("handover") => run_handover(
                    &root.join(format!("{i:03}-{}", common::edition(fl))),
                    fl,
                    &case.input,
                ),
                other => panic!("case '{}': no kind {other:?}", case.name),
            };
            report.check(case, fl, &got);
        }
    }
    report.finish();
}
