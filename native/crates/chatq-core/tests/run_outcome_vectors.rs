//! native/vectors/run-outcome.json: what a run's outcome is once it has
//! ended, as PowerShell answers it: the stream
//! state of the run, its process, the phone's answers and the files it left,
//! read by [outcome::run], [runread::hook_denials] and [runread::cut_off].
//! Each case is built under a folder of its own, its files written whole with
//! their write times set, in Korea Standard Time (+9) as the generator reads
//! them, and answered under both flavours. kind `run`: the outcome's fields,
//! or the throw; kind `hook`: the ids found, sorted; kind `cutoff`: what it
//! says, in order. A kind this runner does not know fails.

mod common;

use chatq_core::outcome::{self, Ended, LimitClock, Outcome, PermitEnd};
use chatq_core::probe::{Proc, Stopped};
use chatq_core::replystate::PermitClosed;
use chatq_core::runenv::Cli;
use chatq_core::runread;
use chatq_core::stream::St;
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use chrono::{DateTime, FixedOffset, Utc};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

/// A fresh folder for a case, in the workspace's test-data like every other
/// test's.
fn case_dir(tag: &str, n: usize) -> PathBuf {
    let d = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data")
        .join(format!("core-run-outcome-{tag}-{n}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// A case's relative path under a folder, in the platform's separators as
/// `Join-Path` writes them.
fn under(root: &Path, rel: &str) -> PathBuf {
    root.join(if cfg!(windows) {
        rel.replace('/', "\\")
    } else {
        rel.to_string()
    })
}

/// `Get-NvStreamStateFixture`: tests/fixtures/stream/<name>.jsonl as lines,
/// its placeholders filled with the values the generator fills.
fn fixture(name: &str) -> Vec<String> {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tests/fixtures/stream")
        .join(format!("{name}.jsonl"));
    let text = fs::read_to_string(&p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()))
        .replace("{{SESSION}}", "11111111-2222-4333-8444-555555555555")
        .replace("{{RESETS}}", "1790000000")
        .replace("{{LONG}}", &"z".repeat(400));
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();
    if lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// The world a run's end is read in: the clock, the zone and the log.
struct World {
    now: Instant,
    zone: Zone,
    fl: Flavour,
    log: Vec<String>,
}

impl LimitClock for World {
    fn now(&mut self) -> Instant {
        self.now
    }
    fn zone(&self) -> Zone {
        self.zone
    }
    fn flavour(&self) -> Flavour {
        self.fl
    }
    fn log(&mut self, line: &str) {
        self.log.push(line.to_string());
    }
}

/// The case's files, written whole with their write times set.
fn write_world(root: &Path, input: &Value) {
    for f in input["files"].as_array().expect("files") {
        let p = under(root, f["rel"].as_str().unwrap());
        if f.get("dir").is_some() {
            fs::create_dir_all(&p).unwrap();
            continue;
        }
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, f["text"].as_str().unwrap()).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(SystemTime::from(instant(f["at"].as_str().unwrap())))
            .unwrap();
    }
}

fn state(input: &Value, fl: Flavour) -> St {
    let stream = &input["stream"];
    let lines: Vec<String> = match stream.get("fixture").and_then(Value::as_str) {
        Some(f) => fixture(f),
        None => stream["lines"]
            .as_array()
            .expect("lines")
            .iter()
            .map(|l| l.as_str().unwrap().to_string())
            .collect(),
    };
    let cli = Cli::of(input["provider"].as_str().unwrap_or("claude"));
    let mut st = St::new();
    for l in &lines {
        match cli {
            Cli::Codex => st.update_codex(l, fl),
            Cli::Antigravity => st.update_agy(l, fl),
            Cli::CopilotCli => st.update_copilot(l, fl),
            Cli::Claude => st.update_claude(l, fl),
        }
    }
    st
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .expect("a list")
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

/// An outcome as the answer writes it: the thirteen fields, and the four
/// PowerShell adds only where it has them.
fn outcome_json(o: &Outcome) -> Value {
    let mut m = Map::new();
    m.insert("kind".into(), json!(o.kind));
    m.insert("reason".into(), json!(o.reason));
    m.insert("excerpt".into(), json!(o.excerpt));
    m.insert("asks".into(), json!(o.asks));
    m.insert("denied".into(), json!(o.denied));
    m.insert("turns".into(), o.turns.clone());
    m.insert("durationMs".into(), o.duration_ms.clone());
    m.insert("costUsd".into(), o.cost_usd.clone());
    m.insert("model".into(), o.model.clone());
    m.insert("resetsAt".into(), json!(o.resets_at.map(stamp_utc)));
    m.insert("limitType".into(), json!(o.limit_type));
    m.insert("assistant".into(), json!(o.assistant));
    m.insert("detail".into(), json!(o.detail));
    if let Some(n) = &o.note {
        m.insert("note".into(), json!(n));
    }
    if let Some(d) = &o.you_denied {
        m.insert("youDenied".into(), json!(d));
    }
    if let Some(d) = &o.hook_denied {
        m.insert("hookDenied".into(), json!(d));
    }
    if o.permit_failed {
        m.insert("permitFailed".into(), json!(true));
    }
    Value::Object(m)
}

/// The case's answer under `fl`: `{threw, result}`.
fn answer(input: &Value, root: &Path, fl: Flavour) -> Value {
    let zone = Zone::Fixed(
        FixedOffset::east_opt(
            i32::try_from(input["utcOffsetMinutes"].as_i64().unwrap() * 60).unwrap(),
        )
        .unwrap(),
    );
    let now = instant(input["now"].as_str().unwrap());
    let since = input["runAt"].as_str().map(instant);
    let log = input["log"].as_str().map(|r| under(root, r));
    let path = input["path"].as_str().map(|r| under(root, r));
    let st = state(input, fl);
    let none = Path::new("");
    let result: Result<Value, String> = match input["kind"].as_str().unwrap() {
        "run" => {
            let proc = Proc {
                exit_code: i32::try_from(input["proc"]["exitCode"].as_i64().unwrap()).unwrap(),
                std_err: input["proc"]["stderr"].as_str().unwrap().to_string(),
                stopped: input["proc"].get("stopped").map(|s| match s.as_str() {
                    Some("timeout") => Stopped::Timeout,
                    Some("cancelled") => Stopped::Cancelled,
                    other => panic!("a stop of {other:?}"),
                }),
                pid: 4242,
            };
            let permit = input.get("permit").filter(|p| !p.is_null());
            let closed = permit.map(|p| PermitClosed {
                moved: Vec::new(),
                refused: strings(&p["refused"]),
                no_answer: strings(&p["noAnswer"]),
            });
            let ended = Ended {
                cli: Cli::of(input["provider"].as_str().unwrap_or("claude")),
                mode: input["mode"].as_str().unwrap_or(""),
                st: &st,
                proc: &proc,
                permit: closed.as_ref().zip(permit).map(|(closed, p)| PermitEnd {
                    closed,
                    seen: usize::try_from(p["seen"].as_u64().unwrap()).unwrap(),
                }),
                log: log.as_deref().unwrap_or(none),
                path: path.as_deref(),
                run_at: since,
            };
            let mut world = World {
                now,
                zone,
                fl,
                log: Vec::new(),
            };
            outcome::run(&ended, &mut world).map(|o| outcome_json(&o))
        }
        "hook" => {
            let mut ids = runread::hook_denials(
                &st,
                log.as_deref().unwrap_or(none),
                path.as_deref(),
                since,
                fl,
                zone,
            );
            ids.sort();
            Ok(json!(ids))
        }
        "cutoff" => Ok(json!(runread::cut_off(
            path.as_deref().unwrap_or(none),
            since,
            fl,
            zone
        ))),
        other => panic!("no run-outcome kind '{other}'"),
    };
    match result {
        Ok(v) => json!({ "threw": false, "result": v }),
        Err(_) => json!({ "threw": true, "result": null }),
    }
}

#[test]
fn a_runs_end_is_read_as_powershell_reads_it() {
    let mut rep = common::Report::new("run-outcome");
    let mut kinds = [0usize; 3];
    for (n, c) in common::load("run-outcome").iter().enumerate() {
        let k = match c.input["kind"].as_str().unwrap() {
            "run" => 0,
            "hook" => 1,
            "cutoff" => 2,
            other => panic!("{}: no run-outcome kind '{other}'", c.name),
        };
        kinds[k] += 1;
        for fl in c.flavours() {
            let root = case_dir(&format!("{fl:?}"), n);
            write_world(&root, &c.input);
            let got = answer(&c.input, &root, fl);
            rep.check(c, fl, &got);
            let _ = fs::remove_dir_all(&root);
        }
    }
    assert!(
        kinds.iter().all(|&k| k > 20),
        "rows of each kind: {kinds:?}"
    );
    rep.finish();
}

/// Hand-made, a deliberate difference from PowerShell (native/SPEC.md M5):
/// a hook's JSON deny is told by the record's `permissionDecision.source`.
#[test]
fn hook_json_denials_are_read_by_their_source() {
    let mut rep = common::Report::new("hook-source");
    for (n, c) in common::load("hook-source").iter().enumerate() {
        for fl in c.flavours() {
            let root = case_dir(&format!("src{fl:?}"), n);
            write_world(&root, &c.input);
            let got = answer(&c.input, &root, fl);
            rep.check(c, fl, &got);
            let _ = fs::remove_dir_all(&root);
        }
    }
    rep.finish();
}
