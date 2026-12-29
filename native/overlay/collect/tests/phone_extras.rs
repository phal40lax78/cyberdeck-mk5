//! native/vectors/overlay-phone-extras.json:
//! the usage heads-ups, the VS
//! Code tasks' alerts and the held summary's kick, as the PowerShell step does
//! them and the host does them itself ([chatq_overlay_collect::phonesteps]).
//!
//! A case's files are made under a folder of its own in CARGO_TARGET_TMPDIR;
//! the clock is pinned and the zone UTC. The senders are recorded by the env's
//! seam. After the vectors, what differs on purpose: a task's file that reads
//! only repaired is read repaired, and a config that will not read sends
//! nothing ([chatq_overlay_collect::host::act::refusal]).

#![cfg(windows)]

mod common;

use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::actions::{ActEnv, Out};
use chatq_overlay_collect::host::act::{NativeOp, refusal};
use chatq_overlay_collect::phonesteps;
use chrono::{FixedOffset, TimeZone, Utc};
use common::{Case, Report, load};
use serde_json::{Map, Value, json};
use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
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
        .join("phone-extras")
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
    common::chatqd(root, pinned());
    e.respawn.env = Arc::new(|n| (n == "USERPROFILE").then(|| HOME.to_string()));
    let n = starts.clone();
    e.outbox.spawn = Arc::new(move |_, _| {
        *n.lock().unwrap() += 1;
        Ok(())
    });
    e
}

/// Set up what a case's input names, under the data folder.
fn make(inp: &Value, root: &Path) -> Vec<File> {
    let d = root.join("data");
    put(&d.join("config.json"), s(&inp["config"]).as_bytes());
    for j in inp["jobs"].as_array().into_iter().flatten() {
        put(
            &d.join("queue").join(format!("{}.json", s(&j["id"]))),
            j.to_string().as_bytes(),
        );
    }
    for f in inp["files"].as_array().into_iter().flatten() {
        put(
            &d.join(s(&f["path"]).replace('/', "\\")),
            s(&f["text"]).as_bytes(),
        );
    }
    let mut open = Vec::new();
    for l in inp["locks"].as_array().into_iter().flatten() {
        let mut o = OpenOptions::new();
        o.write(true).create(true).share_mode(0);
        open.push(o.open(d.join(s(l))).unwrap());
    }
    // FILE_SHARE_READ alone: it reads, and no delete goes through
    for h in inp["hold"].as_array().into_iter().flatten() {
        let mut o = OpenOptions::new();
        o.read(true).share_mode(1);
        open.push(o.open(d.join(s(h).replace('/', "\\"))).unwrap());
    }
    open
}

fn read_value(p: &Path) -> Value {
    match fs::read(p) {
        Ok(b) => serde_json::from_slice(&b)
            .unwrap_or_else(|_| json!(String::from_utf8_lossy(&b).into_owned())),
        Err(_) => Value::Null,
    }
}

fn run(case: &Case, fl: Flavour) -> Value {
    let inp = &case.input;
    let root = fresh(&format!("{}-{}", case.name, common::edition(fl)));
    let open = make(inp, &root);
    let starts = Arc::new(Mutex::new(0));
    let env = env_of(&root, fl, &starts);
    let mut who = s(&inp["claudeHome"]).to_string();
    if let Some(rest) = who.strip_prefix("<default>") {
        who = format!("{HOME}\\.claude{rest}");
    }
    let lines = Mutex::new(Vec::new());
    let line = |text: String, always: bool| {
        let cut = ["phone: usage heads-up: ", "phone: VS Code task alerts: "]
            .iter()
            .find(|p| text.starts_with(**p))
            .map(|p| format!("{p}<why>"));
        lines
            .lock()
            .unwrap()
            .push(json!({ "text": cut.unwrap_or(text), "always": always }));
    };
    let mut always = |l| line(l, true);
    let mut quiet = |l| line(l, false);
    let args = json!({ "usage": inp["usage"], "claudeHome": who });
    let done = phonesteps::extras(
        &env,
        &args,
        &mut Out {
            always: &mut always,
            quiet: &mut quiet,
        },
    )
    .unwrap()
    .done;
    drop(open);

    let data = root.join("data");
    let mut out: Vec<Value> = fs::read_dir(data.join("outbox"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let stem = name.strip_suffix(".json").unwrap_or_default();
            assert!(
                stem.len() == 16
                    && stem
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || (b'2'..=b'7').contains(&c)),
                "{name}"
            );
            read_value(&e.path())
        })
        .collect();
    out.sort_by_key(|v| v["text"].as_str().unwrap_or_default().to_string());
    let mut left: Vec<String> = fs::read_dir(data.join("task-alerts"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    let mut o = Map::new();
    o.insert("done".into(), json!(done));
    o.insert("outbox".into(), json!(out));
    o.insert("state".into(), read_value(&data.join("usage-alerts.json")));
    o.insert("left".into(), json!(left));
    o.insert("starts".into(), json!(*starts.lock().unwrap()));
    o.insert("log".into(), json!(lines.into_inner().unwrap()));
    Value::Object(o)
}

#[test]
fn the_phone_extras_answer_as_the_step_does() {
    let mut r = Report::new("overlay-phone-extras.json");
    for case in load("overlay-phone-extras") {
        for fl in case.flavours() {
            let got = run(&case, fl);
            r.check(&case, fl, &got);
        }
    }
    r.finish();
}

#[test]
fn a_heads_up_whose_state_lock_is_held_is_not_sent() {
    let root = fresh("state-lock");
    let starts = Arc::new(Mutex::new(0));
    let env = env_of(&root, Flavour::Desktop, &starts);
    let lock = root.join("data").join("usage-alerts.lock");
    let held = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(&lock)
        .unwrap();
    let at = pinned().timestamp_millis();
    let args = json!({ "claudeHome": "", "usage": [{ "provider": "Claude", "stale": false, "at": at,
        "windows": [{ "label": "5h", "percent": 95, "resetsAt": at + 3_600_000, "limited": false }] }] });
    let mut said = Vec::new();
    let mut always = |l: String| panic!("{l}");
    let mut quiet = |l| said.push(l);
    phonesteps::extras(
        &env,
        &args,
        &mut Out {
            always: &mut always,
            quiet: &mut quiet,
        },
    )
    .unwrap();
    drop(held);
    assert_eq!(
        said,
        ["phone: usage heads-up: data/usage-alerts.lock is held by another process"]
    );
    assert!(!root.join("data").join("outbox").exists());
    assert_eq!(*starts.lock().unwrap(), 0);
}

#[test]
fn a_repaired_task_file_is_read_and_only_a_bad_config_refuses() {
    let root = fresh("repaired");
    let starts = Arc::new(Mutex::new(0));
    let env = env_of(&root, Flavour::Desktop, &starts);
    let asks = || refusal(NativeOp::Extras, &env).is_some();
    assert!(!asks());
    let file = root.join("data").join("task-alerts").join("a.json");
    put(&file, b"{\"kind\":\"task\",\"name\":\"a\xff\"}");
    assert!(!asks());
    put(&file, b"{\"kind\":\"task\",\"name\":\"a\"}");
    assert!(!asks());
    put(&root.join("data").join("config.json"), b"[1, 2]");
    assert!(asks());
    // nothing was written by asking
    assert!(!root.join("data").join("outbox").exists() && file.exists());
}

#[test]
fn a_new_window_at_90_percent_alerts_once_more_and_no_task_folder_is_nothing() {
    let root = fresh("new-window");
    let starts = Arc::new(Mutex::new(0));
    let env = env_of(&root, Flavour::Desktop, &starts);
    put(
        &root.join("data").join("config.json"),
        br#"{"ntfy":"made-up-topic"}"#,
    );
    let at = pinned().timestamp_millis();
    let step = |resets: i64| {
        let args = json!({ "claudeHome": "", "usage": [{ "provider": "Claude",
            "stale": false, "at": at,
            "windows": [{ "label": "5h", "percent": 90, "resetsAt": resets, "limited": false }] }] });
        let mut said = Vec::new();
        let mut always = |l: String| said.push(l);
        let mut quiet = |l: String| panic!("{l}");
        phonesteps::extras(
            &env,
            &args,
            &mut Out {
                always: &mut always,
                quiet: &mut quiet,
            },
        )
        .unwrap();
        said.iter()
            .filter(|l| l.starts_with("phone: usage heads-up handed to the outbox"))
            .count()
    };
    // no data/task-alerts at all: each step above and below says nothing of it
    assert!(!root.join("data").join("task-alerts").exists());
    assert_eq!(step(at + 3_600_000), 1);
    assert_eq!(step(at + 3_600_000), 0, "the same window");
    assert_eq!(step(at + 7_200_000), 1, "a new window");
}
