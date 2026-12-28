//! native/vectors/overlay-judge.json (tests/vectors/overlay-judge.ps1): who
//! holds a chat when the chip opens it, every case under both PowerShells'
//! rules. A case's files are made under a folder of its own in
//! CARGO_TARGET_TMPDIR; its entries' parents are what the case's `parents`
//! say, as the vector's `$script:ChatParentSeam` does.

mod common;

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::judge::{Lookup, Parent, judge, vscode_owned};
use chatq_overlay_collect::types::{Entry, Env, Proc, Seams};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn zone_of(id: &str) -> Zone {
    match id {
        "Korea Standard Time" => Zone::Fixed(FixedOffset::east_opt(9 * 3600).expect("offset")),
        z => panic!("a zone the runner does not know: {z}"),
    }
}

fn stamp(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

fn env_of(fl: Flavour, zone: Zone) -> Env {
    Env {
        fl,
        zone,
        culture: Culture::invariant(),
        claude_home: PathBuf::new(),
        codex_home: PathBuf::new(),
        copilot_home: PathBuf::new(),
        user_home: PathBuf::new(),
    }
}

fn seams() -> Seams {
    Seams {
        sender: std::sync::Arc::new(|_, _| Ok(())),
        clock: Box::new(Utc::now),
        // every entry of the cases says when it started
        procs: Box::new(|| Some(Vec::<Proc>::new())),
        foreground: Box::new(|| 0),
        alive: None,
        shell_child: None,
        folder: None,
        net_drive: None,
        machine: "HOST".into(),
        is_windows: true,
        commit: Box::new(|| None),
        sys: Box::new(|_| None),
        sums: Box::new(|| Ok(None)),
        code_logs: None,
    }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("a string, not {v}"))
}

/// A list of strings, joined: a file's text.
fn text_of(v: &Value) -> String {
    v.as_array()
        .unwrap_or_else(|| panic!("a list of strings, not {v}"))
        .iter()
        .map(s)
        .collect()
}

fn write_file(p: &Path, text: &str, mtime: &str) {
    fs::create_dir_all(p.parent().expect("a parent")).expect("mkdir");
    fs::write(p, text.as_bytes()).expect("write");
    fs::OpenOptions::new()
        .write(true)
        .open(p)
        .expect("open for mtime")
        .set_modified(SystemTime::from(stamp(mtime)))
        .expect("set mtime");
}

fn case_dir(i: usize, fl: Flavour) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-judge")
        .join(format!("{i}-{}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).expect("clear the case's folder");
    }
    fs::create_dir_all(&d).expect("mkdir");
    d
}

fn opt_u64(v: &Value) -> Option<u64> {
    (!v.is_null()).then(|| v.as_u64().unwrap_or_else(|| panic!("a FILETIME, not {v}")))
}

fn entry_of(e: &Value) -> Entry {
    Entry {
        pid: e["pid"].as_i64().expect("a pid") as i32,
        session_id: s(&e["sid"]).into(),
        status: s(&e["status"]).into(),
        kind: s(&e["kind"]).into(),
        entrypoint: s(&e["entrypoint"]).into(),
        started_at: Some(e["startedAt"].clone()),
        ..Entry::default()
    }
}

/// `$script:ChatParentSeam`: the case's parent by the entry's pid. No
/// process is gone, and no child's start is known.
fn lookup_of(parents: &Value) -> impl Fn(&Entry) -> Lookup + '_ {
    move |e: &Entry| {
        let parent = parents
            .get(e.pid.to_string())
            .filter(|p| !p.is_null())
            .map(|p| Parent {
                pid: p["pid"].as_u64().expect("a pid") as u32,
                name: s(&p["name"]).into(),
                start: opt_u64(&p["start"]),
            });
        Lookup {
            gone: false,
            child_start: None,
            parent,
        }
    }
}

fn run(case: &Case, i: usize, fl: Flavour, rep: &mut Report) {
    let inp = &case.input;
    let got = match s(&inp["kind"]) {
        "owned" => json!(vscode_owned(
            s(&inp["entrypoint"]),
            s(&inp["parent"]),
            opt_u64(&inp["parentStart"]),
            opt_u64(&inp["childStart"]),
        )),
        "judge" => {
            let dir = case_dir(i, fl);
            // a case that names none has none
            let path = match inp["transcript"].as_str().unwrap_or("none") {
                "file" => {
                    let p = dir.join("t.jsonl");
                    write_file(&p, &text_of(&inp["text"]), s(&inp["mtime"]));
                    Some(p)
                }
                "missing" => Some(dir.join("gone.jsonl")),
                _ => None,
            };
            if let Some(files) = inp.get("files").and_then(Value::as_object) {
                for (rel, f) in files {
                    write_file(&dir.join(rel), &text_of(&f["text"]), s(&f["mtime"]));
                }
            }
            let live: Vec<Entry> = inp["entries"]
                .as_array()
                .expect("entries")
                .iter()
                .map(entry_of)
                .collect();
            let env = env_of(fl, zone_of(s(&inp["zone"])));
            let lookup = lookup_of(&inp["parents"]);
            let j = judge(
                &live,
                s(&inp["sid"]),
                path.as_deref(),
                &lookup,
                &seams(),
                &env,
            );
            json!({ "old": j.old.word(), "hosts": j.host_pids })
        }
        k => panic!("{}: a kind '{k}'", case.name),
    };
    rep.check(case, fl, &got);
}

#[test]
fn overlay_judge_matches_powershell() {
    let mut rep = Report::new("overlay-judge");
    for (i, case) in common::load("overlay-judge").iter().enumerate() {
        for fl in case.flavours() {
            run(case, i, fl, &mut rep);
        }
    }
    rep.finish();
}
