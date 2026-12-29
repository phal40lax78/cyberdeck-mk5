//! native/vectors/permit-gate.json: [permitgate] and [permittick] against the
//! frozen answers of both PowerShells.
//!
//! A case is a run's permission requests over a series of ticks. The runner
//! plays each tick's ops on a folder of its own and asks the gate ([list],
//! [due]) with the state it holds. At no tick may PowerShell have acted where
//! the gate said no, and a tick marked `quiet` is one where it must say no.
//! Where the gate says yes the native [tick] runs, and its answer, its calls,
//! each sent.json, and Seen and Open after it are PowerShell's. Where it says
//! no the runner keeps what it holds, which PowerShell's differs from only by
//! requests it has decided without a word.

mod common;

use chatq_core::culture::Culture;
use chatq_core::permitgate::{asking_idle, due, list};
use chatq_core::permitrun::{Ready, ready};
use chatq_core::permittick::{Held, TickEnv, TickIo, TickRun, tick};
use chatq_core::run::{Open, Seen};
use chatq_core::runlaunch::ExeFound;
use chatq_core::time::{Flavour, Instant, Zone, parse_stamp, stamp_utc};
use chrono::{FixedOffset, TimeDelta};
use common::{Report, load, same};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

fn file_time(n: u64) -> std::time::SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_000_000 + 10 * n)
}

fn set_mtime(p: &Path, n: u64) {
    let f = fs::OpenOptions::new().write(true).open(p).unwrap();
    f.set_modified(file_time(n)).unwrap();
}

fn keys(m: &Value) -> BTreeSet<String> {
    m.as_object()
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default()
}

/// The maker's stubs: each call as its line, the config and the CLI as it
/// writes and finds them.
struct Stubs {
    fl: Flavour,
    now: Instant,
    on: bool,
    push_fails: bool,
    waiting: bool,
    lines: Vec<String>,
}

impl TickIo for Stubs {
    fn ready(&mut self) -> Result<Ready, String> {
        let cfg = json!({
            "permit": {"on": self.on},
            "reply": {
                "on": true,
                "topic": {"value": "topic-one", "protected": false},
                "key": {"value": "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8", "protected": false},
            },
            "join": {"apiKey": "k1", "device": "d1"},
        });
        let job =
            json!({"id": "j1", "seq": 7, "title": "T", "provider": "claude", "mode": "default"});
        ready(&cfg, &job, self.now, self.fl, || {
            Ok(ExeFound {
                exe: Some(r"C:\tools\claude.exe".into()),
                version: Some("2.1.283".into()),
            })
        })
    }
    fn push(&mut self, req: &Value, _: &str, _: Instant) -> Result<String, String> {
        let rid = req["rid"].as_str().unwrap();
        self.lines.push(format!("push {rid}"));
        if self.push_fails {
            return Err("no phone".into());
        }
        Ok(format!("aid-{rid}"))
    }
    fn entry(&mut self, rid: &str, state: &str) -> bool {
        self.lines.push(format!("entry {rid} {state}"));
        true
    }
    fn line(&mut self, rid: &str, _: &str, what: &str) {
        self.lines.push(format!("line {rid} {what}"));
    }
    // chatqd's own, which PowerShell has no line for
    fn settled(&mut self, _: &str, _: &str) {}
    fn waiting(&mut self, on: Option<(&str, Instant)>) -> Result<(), String> {
        if on.is_some() || self.waiting {
            self.lines.push("save".into());
        }
        self.waiting = on.is_some();
        Ok(())
    }
    fn log(&mut self, text: &str) {
        self.lines.push(format!("log {text}"));
    }
}

/// Each sent.json's text by its name.
fn sent(dir: &Path) -> Value {
    let mut o = Map::new();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.ends_with(".sent.json") {
            let text = fs::read_to_string(e.path()).unwrap();
            o.insert(name, text.replace("\r\n", "\n").into());
        }
    }
    Value::Object(o)
}

#[test]
fn each_tick_is_powershells_and_the_gate_never_shut_where_it_acts() {
    let mut r = Report::new("permit-gate");
    let root = std::env::temp_dir().join(format!("chatq-permit-gate-{}", std::process::id()));
    let culture = Culture::invariant();
    let zone = Zone::Fixed(FixedOffset::east_opt(0).unwrap());
    for (ci, case) in load("permit-gate").iter().enumerate() {
        for fl in case.flavours() {
            let dir = root.join(format!("{ci}-{fl:?}"));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            let start: Instant = parse_stamp(case.input["start"].as_str().unwrap(), fl).unwrap();
            let ticks = case.input["ticks"].as_array().unwrap();
            let want_ticks = case.expect(fl)["ticks"].as_array().unwrap();
            if ticks.len() != want_ticks.len() {
                r.fail(case, fl, "a tick with no answer");
                continue;
            }
            let run = TickRun {
                run_id: case.input["runId"].as_str().unwrap(),
                dir: &dir,
                wait_minutes: case.input["waitMinutes"].as_i64().unwrap(),
                seq: "7",
            };
            let env = TickEnv {
                fl,
                zone,
                culture: &culture,
            };
            let mut io = Stubs {
                fl,
                now: start,
                on: case.input["config"] != "off",
                push_fails: case.input["pushFails"].as_bool().unwrap(),
                waiting: false,
                lines: Vec::new(),
            };
            let before = case.input["askedBefore"].as_u64().unwrap() as usize;
            let mut asked = vec![start - TimeDelta::minutes(10); before];
            let mut seen: BTreeMap<String, Seen> = BTreeMap::new();
            let mut open: BTreeMap<String, Open> = BTreeMap::new();
            let mut tools: BTreeMap<String, String> = BTreeMap::new();
            let mut at_last = 0usize;
            let mut writes = 0u64;
            for (i, (step, want)) in ticks.iter().zip(want_ticks).enumerate() {
                let now = start + TimeDelta::seconds(step["at"].as_i64().unwrap());
                for op in step["ops"].as_array().unwrap() {
                    let text = |k: &str| op[k].as_str().unwrap().to_string();
                    match op["op"].as_str().unwrap() {
                        "write" => {
                            let p = dir.join(text("file"));
                            let body = match op["text"].as_str() {
                                Some(t) => t.to_string(),
                                None => op["body"].to_string(),
                            };
                            fs::write(&p, body).unwrap();
                            writes += 1;
                            set_mtime(&p, writes);
                        }
                        "delete" => fs::remove_file(dir.join(text("file"))).unwrap(),
                        "tool" => {
                            tools.insert(text("id"), text("name"));
                        }
                        "gone" => fs::remove_dir_all(&dir).unwrap(),
                        other => panic!("permit-gate: no op {other}"),
                    }
                }
                let at = format!("tick {i} at {}", step["at"]);
                let listing = list(&dir, fl, &seen, &open);
                let fires = listing
                    .as_ref()
                    .filter(|l| due(l, &seen, &open, tools.len(), at_last, now));
                if step["quiet"].as_bool().unwrap() && fires.is_some() {
                    r.fail(
                        case,
                        fl,
                        format!("{at}: the gate fired where nothing was due"),
                    );
                    break;
                }
                let Some(listing) = fires else {
                    if want["acted"].as_bool().unwrap() {
                        r.fail(
                            case,
                            fl,
                            format!("{at}: PowerShell acted, the gate said no"),
                        );
                        break;
                    }
                    // nothing was done: what is open is what PowerShell has open,
                    // and what it answers is whether anything is
                    let ok = open.keys().cloned().collect::<BTreeSet<_>>() == keys(&want["open"])
                        && asking_idle(dir.exists(), &open) == want["asking"].as_bool().unwrap();
                    if ok {
                        r.pass();
                        continue;
                    }
                    r.fail(
                        case,
                        fl,
                        format!("{at}: no tick ran, and what the look answers is not PowerShell's"),
                    );
                    break;
                };
                io.now = now;
                io.lines.clear();
                let mut held = Held {
                    seen: &mut seen,
                    open: &mut open,
                    asked: &mut asked,
                };
                let tool_of = |id: &str| tools.get(id).cloned();
                let asking = tick(&mut io, &run, &env, listing, &tool_of, &mut held, now);
                at_last = tools.len();
                for (rid, o) in &mut open {
                    let file = fs::metadata(dir.join(format!("{rid}.req.json")));
                    o.mtime = file.and_then(|m| m.modified()).ok();
                }
                let seen_now: Map<String, Value> = seen
                    .iter()
                    .map(|(k, s)| {
                        (
                            k.clone(),
                            json!({"first": stamp_utc(s.first), "done": s.done}),
                        )
                    })
                    .collect();
                let open_now: Map<String, Value> = open
                    .iter()
                    .map(|(k, o)| {
                        (
                            k.clone(),
                            json!({"until": stamp_utc(o.until), "tool": o.tool}),
                        )
                    })
                    .collect();
                let got = json!({
                    "acted": want["acted"], "asking": asking, "seen": seen_now, "open": open_now,
                    "lines": io.lines, "sent": sent(&dir),
                });
                if !same(want, &got) {
                    r.fail(case, fl, format!("{at}: want {want}\n     got {got}"));
                    break;
                }
                r.pass();
            }
            let _ = fs::remove_dir_all(&dir);
        }
    }
    let _ = fs::remove_dir_all(&root);
    r.finish();
}

/// The 20-an-hour cap forgets the pushes older than an hour: 25 of those
/// hold nothing back, 20 within the hour do.
#[test]
fn a_push_older_than_an_hour_counts_for_nothing_against_the_cap() {
    let dir = std::env::temp_dir().join(format!("chatq-permit-hourly-{}", std::process::id()));
    let culture = Culture::invariant();
    let env = TickEnv {
        fl: Flavour::Core,
        zone: Zone::Fixed(FixedOffset::east_opt(0).unwrap()),
        culture: &culture,
    };
    let now = parse_stamp("2026-10-15T12:00:00Z", Flavour::Core).unwrap();
    let req = json!({
        "rid": "r1", "run": "run1", "toolUseId": "t1", "tool": "Bash",
        "inputRaw": "{}", "digest": chatq_core::permitbridge::digest("r1", "Bash", "{}"),
        "until": stamp_utc(now + TimeDelta::minutes(5)),
    });
    for (minutes, count, want) in [(61, 25, true), (59, 19, true), (59, 20, false)] {
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("r1.req.json"), req.to_string()).unwrap();
        let run = TickRun {
            run_id: "run1",
            dir: &dir,
            wait_minutes: 10,
            seq: "7",
        };
        let mut io = Stubs {
            fl: Flavour::Core,
            now,
            on: true,
            push_fails: false,
            waiting: false,
            lines: Vec::new(),
        };
        let mut asked = vec![now - TimeDelta::minutes(minutes); count];
        let (mut seen, mut open) = (BTreeMap::new(), BTreeMap::new());
        let listing = list(&dir, Flavour::Core, &seen, &open).unwrap();
        let mut held = Held {
            seen: &mut seen,
            open: &mut open,
            asked: &mut asked,
        };
        let tool_of = |_: &str| Some("Bash".to_string());
        tick(&mut io, &run, &env, &listing, &tool_of, &mut held, now);
        assert_eq!(
            io.lines.iter().any(|l| l == "push r1"),
            want,
            "{count} of {minutes} min: {:?}",
            io.lines
        );
    }
    let _ = fs::remove_dir_all(&dir);
}
