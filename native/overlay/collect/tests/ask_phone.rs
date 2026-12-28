//! native/vectors/overlay-ask-phone.json (tests/vectors/overlay-ask-phone.ps1):
//! the reset ask's phone alert, as the PowerShell step sends it and the host
//! does itself ([chatq_overlay_collect::phonesteps::ask_phone]).
//!
//! A case's files are made under a folder of its own in CARGO_TARGET_TMPDIR;
//! the clock is pinned and the zone UTC. The senders are recorded by the env's
//! seam.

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
        .join("ask-phone")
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

fn run(case: &Case, fl: Flavour) -> Value {
    let inp = &case.input;
    let root = fresh(&format!("{}-{}", case.name, common::edition(fl)));
    let data = root.join("data");
    put(&data.join("config.json"), s(&inp["config"]).as_bytes());
    if inp["block"] == json!(true) {
        put(&data.join("outbox"), b"");
    }
    let starts = Arc::new(Mutex::new(0));
    let env = env_of(&root, fl, &starts);
    let lines = Mutex::new(Vec::new());
    let line = |text: String, always: bool| {
        let text = if text.starts_with("phone: reset alert: ") {
            "phone: reset alert: <why>".to_string()
        } else {
            text
        };
        lines
            .lock()
            .unwrap()
            .push(json!({ "text": text, "always": always }));
    };
    let mut always = |l| line(l, true);
    let mut quiet = |l| line(l, false);
    let args = json!({ "keys": inp["keys"], "phone": true, "ask": inp["ask"],
        "claudeHome": "", "idleSeconds": inp["idle"] });
    let a = phonesteps::ask_phone(
        &env,
        &args,
        &mut Out {
            always: &mut always,
            quiet: &mut quiet,
        },
    )
    .unwrap();
    let outbox: Vec<Value> = fs::read_dir(data.join("outbox"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| serde_json::from_slice(&fs::read(e.path()).unwrap()).unwrap())
        .collect();
    let mut o = Map::new();
    o.insert("done".into(), json!(a.done));
    o.insert("said".into(), a.request["said"].clone());
    o.insert("outbox".into(), json!(outbox));
    o.insert("starts".into(), json!(*starts.lock().unwrap()));
    o.insert("log".into(), json!(lines.into_inner().unwrap()));
    Value::Object(o)
}

#[test]
fn the_reset_alert_answers_as_the_step_does() {
    let mut r = Report::new("overlay-ask-phone.json");
    for case in load("overlay-ask-phone") {
        for fl in case.flavours() {
            let got = run(&case, fl);
            r.check(&case, fl, &got);
        }
    }
    r.finish();
}

#[test]
fn a_config_only_powershell_reads_is_the_steps() {
    let root = fresh("config");
    let starts = Arc::new(Mutex::new(0));
    let env = env_of(&root, Flavour::Desktop, &starts);
    let job = Job {
        op: "ask-phone".into(),
        args: json!({}),
        run: Run::Native(NativeOp::AskPhone),
        follow: Follow::AskPhone(Vec::new()),
    };
    let asks = || needs_step(NativeOp::AskPhone, &job, &env);
    assert!(!asks());
    put(&root.join("data").join("config.json"), b"[1, 2]");
    assert!(asks());
    // nothing was written by asking
    assert!(!root.join("data").join("outbox").exists());
}
