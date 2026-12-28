//! native/vectors/overlay-live-alert.json
//! (tests/vectors/overlay-live-alert.ps1): one alert about a chat you run
//! yourself, as the PowerShell step sends it and the host does itself
//! ([chatq_overlay_collect::phonesteps::live_alert]).
//!
//! A case's files are made under a folder of its own in CARGO_TARGET_TMPDIR,
//! `<d>` in its input and answer; the clock is pinned and the zone UTC. The
//! senders are recorded by the env's seam.

#![cfg(windows)]

mod common;

use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::actions::{ActEnv, Out};
use chatq_overlay_collect::host::act::{Follow, Job, NativeOp, Run, needs_step};
use chatq_overlay_collect::phonesteps;
use chrono::{FixedOffset, TimeZone, Utc};
use common::{Case, Report, load};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const HOME: &str = "C:\\nv\\home";

/// The generator's pinned clock.
fn pinned() -> Instant {
    Utc.with_ymd_and_hms(2026, 10, 15, 5, 0, 0).unwrap()
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("a string, not {v}"))
}

/// A case's folder, empty.
fn fresh(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("live-alert")
        .join(name);
    if d.exists() {
        fs::remove_dir_all(&d).unwrap();
    }
    fs::create_dir_all(d.join("data")).unwrap();
    d
}

fn put(p: &Path, bytes: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

fn env_of(root: &Path, fl: Flavour, starts: &Arc<Mutex<usize>>) -> ActEnv {
    let mut e = ActEnv::new(
        Paths::new(&root.to_string_lossy()),
        fl,
        Zone::Fixed(FixedOffset::east_opt(0).unwrap()),
    );
    e.now = Arc::new(pinned);
    e.respawn.env = Arc::new(|n| (n == "USERPROFILE").then(|| HOME.to_string()));
    let n = starts.clone();
    e.outbox.spawn = Arc::new(move |_, _| {
        *n.lock().unwrap() += 1;
        Ok(())
    });
    e
}

/// `<d>` in an input, the case's data folder.
fn at(v: &Value, dir: &str) -> Value {
    match v {
        Value::String(s) => json!(s.replace("<d>", dir)),
        Value::Array(a) => a.iter().map(|x| at(x, dir)).collect(),
        Value::Object(o) => o.iter().map(|(k, x)| (k.clone(), at(x, dir))).collect(),
        v => v.clone(),
    }
}

/// The data folder in an answer's field, back to `<d>`.
fn back(o: &mut Value, key: &str, dir: &str) {
    if let Some(s) = o.get(key).and_then(Value::as_str) {
        o[key] = json!(s.replace(dir, "<d>"));
    }
}

fn run(case: &Case, fl: Flavour) -> Value {
    let inp = &case.input;
    let root = fresh(&format!("{}-{}", case.name, common::edition(fl)));
    let data = root.join("data");
    let dir = data.to_string_lossy().into_owned();
    put(&data.join("config.json"), s(&inp["config"]).as_bytes());
    for f in inp["files"].as_array().into_iter().flatten() {
        put(
            &data.join(s(&f["path"]).replace('/', "\\")),
            s(&f["text"]).as_bytes(),
        );
    }
    let starts = Arc::new(Mutex::new(0));
    let env = env_of(&root, fl, &starts);
    let mut who = s(&inp["claudeHome"]).replace("<d>", &dir);
    if let Some(rest) = who.strip_prefix("<default>") {
        who = format!("{HOME}\\.claude{rest}");
    }
    let lines = Mutex::new(Vec::new());
    let line = |text: String, always: bool| {
        lines
            .lock()
            .unwrap()
            .push(json!({ "text": text, "always": always }));
    };
    let mut always = |l| line(l, true);
    let mut quiet = |l| line(l, false);
    let args = json!({ "sessionId": inp["sid"], "event": inp["event"], "jobId": inp["jobId"],
        "entries": inp["entries"], "text": at(&inp["text"], &dir), "auto": inp["auto"],
        "claudeHome": who });
    let answer = phonesteps::live_alert(
        &env,
        &args,
        &mut Out {
            always: &mut always,
            quiet: &mut quiet,
        },
    );
    let Ok(a) = answer else {
        return json!({ "threw": true });
    };
    let outbox: Vec<Value> = fs::read_dir(data.join("outbox"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            let mut o: Value = serde_json::from_slice(&fs::read(e.path()).unwrap()).unwrap();
            back(&mut o, "path", &dir);
            back(&mut o, "home", &dir);
            o
        })
        .collect();
    let mut o = Map::new();
    o.insert("done".into(), json!(a.done));
    o.insert("outcome".into(), a.request["outcome"].clone());
    o.insert("outbox".into(), json!(outbox));
    o.insert("starts".into(), json!(*starts.lock().unwrap()));
    o.insert("log".into(), json!(lines.into_inner().unwrap()));
    Value::Object(o)
}

#[test]
fn a_live_alert_answers_as_the_step_does() {
    let mut r = Report::new("overlay-live-alert.json");
    for case in load("overlay-live-alert") {
        for fl in case.flavours() {
            let got = run(&case, fl);
            r.check(&case, fl, &got);
        }
    }
    r.finish();
}

/// A config only PowerShell reads, or a jobs folder that will not list - a
/// held title must never be passed over for the first prompt - has the step.
#[test]
fn what_only_powershell_reads_is_the_steps() {
    let root = fresh("needs");
    let starts = Arc::new(Mutex::new(0));
    let env = env_of(&root, Flavour::Desktop, &starts);
    let job = Job {
        op: "live-alert".into(),
        args: json!({}),
        run: Run::Native(NativeOp::LiveAlert),
        follow: Follow::Alert("s1".into(), "done".into()),
    };
    let asks = || needs_step(NativeOp::LiveAlert, &job, &env);
    assert!(!asks());
    let data = root.join("data");
    put(&data.join("config.json"), b"[1, 2]");
    assert!(asks());
    put(&data.join("config.json"), b"{}");
    assert!(!asks());
    // a file where the queue folder would be
    put(&data.join("queue"), b"");
    assert!(asks());
    assert!(!data.join("outbox").exists());
}
