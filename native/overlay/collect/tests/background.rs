//! native/vectors/overlay-background.json:
//! the background work an idle chat still has out, every case under both
//! PowerShells' rules. Files go in a folder of the target dir per case.

mod common;

use chatq_core::culture::Culture;
use chatq_core::live::background::background_tasks;
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use chatq_overlay_collect::background::{
    BackgroundCache, ScanState, Start, TaskKind, agent_done, last_word, scan, select_open,
    shell_child_count, step_line, update_background,
};
use chatq_overlay_collect::types::{CiMap, Entry, Env, Pass, Proc, Seams, TextEntry, TextState};
use chrono::{DateTime, Duration, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn zone_of(id: &str) -> Zone {
    let h = |n: i32| FixedOffset::east_opt(n * 3600).expect("offset");
    match id {
        "Korea Standard Time" => Zone::Fixed(h(9)),
        // the one change these cases are near: 2026-11-01 02:00 PDT
        "Pacific Standard Time" => Zone::Change {
            at: stamp("2026-11-01T09:00:00Z"),
            before: h(-7),
            after: h(-8),
        },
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

fn seams_of(now: Instant, windows: bool, seam: &Value) -> Seams {
    let shell_child: Option<Box<dyn Fn(i32) -> Option<i32>>> = seam.as_object().map(|m| {
        let answers: HashMap<i32, Option<i32>> = m
            .iter()
            .map(|(k, v)| (k.parse().expect("a pid"), v.as_i64().map(|n| n as i32)))
            .collect();
        Box::new(move |p: i32| answers.get(&p).copied().flatten())
            as Box<dyn Fn(i32) -> Option<i32>>
    });
    Seams {
        sender: std::sync::Arc::new(|_, _| Ok(())),
        clock: Box::new(move || now),
        // no process the cases name is running
        procs: Box::new(|| Some(Vec::<Proc>::new())),
        foreground: Box::new(|| 0),
        alive: None,
        shell_child,
        folder: None,
        net_drive: None,
        machine: "HOST".into(),
        is_windows: windows,
        commit: Box::new(|| None),
        sys: Box::new(|_| None),
        sums: Box::new(|| Ok(None)),
        code_logs: None,
    }
}

/// A text recipe: strings, and `{fill, count}` repeated.
fn expand(parts: &Value) -> String {
    let mut s = String::new();
    for p in parts.as_array().map(Vec::as_slice).unwrap_or(&[]) {
        match p {
            Value::String(t) => s.push_str(t),
            Value::Object(o) => {
                let fill = o["fill"].as_str().expect("fill");
                s.push_str(&fill.repeat(o["count"].as_u64().expect("count") as usize));
            }
            Value::Null => {}
            x => panic!("a recipe part: {x}"),
        }
    }
    s
}

fn write_file(dir: &Path, rel: &str, spec: &Value, now: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().expect("a parent")).expect("mkdir");
    if spec.get("delete").and_then(Value::as_bool) == Some(true) {
        let _ = fs::remove_file(&p);
        return;
    }
    let text = expand(&spec["text"]);
    if spec.get("append").and_then(Value::as_bool) == Some(true) {
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&p)
            .expect("append");
        f.write_all(text.as_bytes()).expect("append");
    } else {
        fs::write(&p, text.as_bytes()).expect("write");
    }
    let m = spec.get("mtime").and_then(Value::as_str).unwrap_or(now);
    fs::OpenOptions::new()
        .write(true)
        .open(&p)
        .expect("open for mtime")
        .set_modified(SystemTime::from(stamp(m)))
        .expect("set mtime");
}

fn write_files(dir: &Path, files: &Value, now: &str) {
    if let Some(m) = files.as_object() {
        for (rel, spec) in m {
            write_file(dir, rel, spec, now);
        }
    }
}

fn case_dir(case: &Case, fl: Flavour) -> PathBuf {
    let leaf: String = case
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-background")
        .join(format!("{leaf}-{}", common::edition(fl)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).expect("case dir");
    d
}

fn kind_word(k: TaskKind) -> &'static str {
    match k {
        TaskKind::Workflow => "workflow",
        TaskKind::Agent => "agent",
        TaskKind::Shell => "shell",
        TaskKind::Task => "task",
    }
}

fn open_value(open: &CiMap<Start>) -> Value {
    Value::Array(
        open.values()
            .map(|t| {
                json!({
                    "id": t.id, "at": t.at.map(stamp_utc), "print": t.print,
                    "kind": kind_word(t.kind), "run": t.run, "note": t.note,
                })
            })
            .collect(),
    )
}

fn open_of(lines: &Value, env: &Env) -> CiMap<Start> {
    let mut o = CiMap::new();
    for l in lines.as_array().expect("lines") {
        step_line(&mut o, l.as_str().expect("a line"), env);
    }
    o
}

fn run(case: &Case, fl: Flavour) -> Value {
    let i = &case.input;
    let zone = zone_of(i["zone"].as_str().expect("zone"));
    let now_s = i["now"].as_str().expect("now");
    let now = stamp(now_s);
    let env = env_of(fl, zone);
    match i["fn"].as_str().expect("fn") {
        "step" => open_value(&open_of(&i["lines"], &env)),
        "scan" => {
            let dir = case_dir(case, fl);
            let mut p = dir.join("t.jsonl");
            write_file(&dir, "t.jsonl", &json!({ "text": i["text"] }), now_s);
            let mut st = ScanState::default();
            let mut out = Vec::new();
            for c in i["calls"].as_array().expect("calls") {
                if let Some(rel) = c.get("path").and_then(Value::as_str) {
                    p = dir.join(rel);
                }
                let leaf = p.file_name().expect("leaf").to_string_lossy().into_owned();
                if let Some(w) = c.get("write").filter(|w| !w.is_null()) {
                    write_file(&dir, &leaf, &json!({ "text": w }), now_s);
                }
                if let Some(a) = c.get("append").filter(|a| !a.is_null()) {
                    write_file(&dir, &leaf, &json!({ "text": a, "append": true }), now_s);
                }
                let until = c.get("untilDone").and_then(Value::as_bool) == Some(true);
                let max = c["max"].as_u64().expect("max");
                let mut n = 0;
                loop {
                    scan(&mut st, &p, max, &env);
                    n += 1;
                    if !(until && !st.done && n < 400) {
                        break;
                    }
                }
                out.push(json!({
                    "offset": st.offset, "done": st.done, "calls": n,
                    "open": st.open.keys().collect::<Vec<_>>(),
                }));
            }
            Value::Array(out)
        }
        "select" => {
            let dir = case_dir(case, fl);
            let sd = dir.join("s1");
            write_files(&sd, &i["files"], now_s);
            let since = zone.wall(stamp(i["since"].as_str().expect("since")));
            let open = open_of(&i["lines"], &env);
            let mut cache = BackgroundCache::default();
            let got = select_open(
                &open,
                since,
                i["skipPrint"].as_bool().expect("skipPrint"),
                i["shells"].as_bool().expect("shells"),
                i["dir"].as_bool().expect("dir").then_some(sd.as_path()),
                &mut cache,
                zone,
            );
            Value::Array(got.into_iter().map(|t| Value::from(t.id)).collect())
        }
        "tasks" => {
            let dir = case_dir(case, fl);
            let t = dir.join("t.jsonl");
            if i["missing"].as_bool() != Some(true) {
                write_file(&dir, "t.jsonl", &json!({ "text": i["text"] }), now_s);
            }
            write_files(&dir, &i["files"], now_s);
            let since = zone.wall(stamp(i["since"].as_str().expect("since")));
            let got = background_tasks(
                &t,
                since,
                i["skipPrint"].as_bool().expect("skipPrint"),
                fl,
                zone,
            );
            Value::Array(got.into_iter().map(|t| Value::from(t.id)).collect())
        }
        "lastWord" => {
            let dir = case_dir(case, fl);
            write_file(&dir, "a.jsonl", &json!({ "text": i["text"] }), now_s);
            json!(last_word(&dir.join("a.jsonl")))
        }
        "agentDone" => {
            let dir = case_dir(case, fl);
            let mut cache = BackgroundCache::default();
            let mut out = Vec::new();
            for c in i["calls"].as_array().expect("calls") {
                write_file(&dir, "agent-a1.jsonl", c, now_s);
                let after = c.get("after").and_then(Value::as_str).map(stamp);
                out.push(json!(agent_done(
                    &mut cache,
                    &dir.join("agent-a1.jsonl"),
                    after,
                    zone
                )));
            }
            Value::Array(out)
        }
        "shellCount" => {
            let seams = seams_of(now, i["windows"].as_bool().expect("windows"), &i["seam"]);
            let wall = zone.wall(now);
            let age = i["age"].as_f64().expect("age");
            let mut cache = BackgroundCache {
                shells_at: Some(wall - Duration::milliseconds((age * 1000.0).round() as i64)),
                shell_rows: i["rows"].as_array().map(|a| {
                    a.iter()
                        .map(|r| r.as_str().expect("a row").to_string())
                        .collect()
                }),
                ..BackgroundCache::default()
            };
            let pids: Vec<i32> = i["pids"]
                .as_array()
                .expect("pids")
                .iter()
                .map(|p| p.as_i64().expect("a pid") as i32)
                .collect();
            json!(shell_child_count(&mut cache, &pids, wall, &seams))
        }
        "update" => {
            let dir = case_dir(case, fl);
            let mut seams = seams_of(now, i["windows"].as_bool().expect("windows"), &i["seam"]);
            // Get-ChatqEntryStart's Get-Process, over the case's table
            if let Some(ps) = i.get("procs").and_then(Value::as_array) {
                let table: Vec<Proc> = ps
                    .iter()
                    .map(|q| Proc {
                        pid: q["pid"].as_u64().expect("a pid") as u32,
                        parent: q["parent"].as_u64().unwrap_or(0) as u32,
                        name: q["name"].as_str().unwrap_or_default().into(),
                        created: q["start"].as_u64(),
                    })
                    .collect();
                seams.procs = Box::new(move || Some(table.clone()));
            }
            let entries: Vec<Entry> = i["entries"]
                .as_array()
                .expect("entries")
                .iter()
                .map(|e| Entry {
                    pid: e["pid"].as_i64().expect("pid") as i32,
                    session_id: e["sid"].as_str().expect("sid").into(),
                    status: e["status"].as_str().expect("status").into(),
                    kind: e["kind"].as_str().expect("kind").into(),
                    entrypoint: e["entrypoint"].as_str().expect("entrypoint").into(),
                    started_at: Some(e["startedAt"].clone()).filter(|v| !v.is_null()),
                    ..Entry::default()
                })
                .collect();
            let mut texts = TextState::default();
            for (sid, f) in i["texts"].as_object().expect("texts") {
                texts.text.insert(
                    sid.clone(),
                    TextEntry {
                        path: Some(dir.join(f.as_str().expect("a file"))),
                        ..TextEntry::default()
                    },
                );
            }
            let whole = i["whole"].as_bool().expect("whole");
            let mut pass = Pass::start(now, zone);
            if i["slice"] == "late" {
                pass.slice_ms = -1;
                pass.fixed_elapsed = Some(0);
            } else {
                pass.slice_ms = i64::MAX;
            }
            let pick = |ix: &Value| -> Vec<Entry> {
                ix.as_array()
                    .expect("indices")
                    .iter()
                    .map(|n| entries[n.as_u64().expect("an index") as usize].clone())
                    .collect()
            };
            let mut cache = BackgroundCache::default();
            let mut out = Vec::new();
            for ps in i["passes"].as_array().expect("passes") {
                write_files(&dir, &ps["files"], now_s);
                let live = pick(&ps["live"]);
                let alive = pick(&ps["alive"]);
                let bg = update_background(
                    &mut cache, &live, &alive, &texts, &pass, whole, &seams, &env,
                );
                let mut sids: Vec<&str> = bg.keys().collect();
                sids.sort();
                let mut files: Vec<String> = cache
                    .scans
                    .keys()
                    .map(|k| {
                        Path::new(k)
                            .strip_prefix(&dir)
                            .expect("under the case dir")
                            .to_string_lossy()
                            .replace('\\', "/")
                    })
                    .collect();
                files.sort();
                let rows: Vec<Value> = sids
                    .iter()
                    .map(|s| {
                        let b = bg.get(s).expect("a sid");
                        json!({ "sid": s, "count": b.count, "workflows": b.workflows, "agents": b.agents,
                                "shells": b.shells, "since": b.since })
                    })
                    .collect();
                out.push(json!({ "bg": rows, "cache": files }));
            }
            Value::Array(out)
        }
        f => panic!("a case of fn '{f}'"),
    }
}

#[test]
fn overlay_background_vectors() {
    let mut report = Report::new("overlay-background.json");
    for case in common::load("overlay-background") {
        for fl in case.flavours() {
            let got = run(&case, fl);
            report.check_ordered(&case, fl, &got);
        }
    }
    report.finish();
}

/// The real Toolhelp32 list: a count, not unknown, and quickly (the best of
/// five, each past the cache: a busy PC spoils a look or two).
#[cfg(windows)]
#[test]
fn the_real_process_list_counts_shells_quickly() {
    let seams = Seams::real();
    let mut cache = Default::default();
    let pids = [std::process::id() as i32];
    let now = chrono::Local::now().naive_local();
    let mut best = std::time::Duration::MAX;
    for n in 1..=5 {
        let t = std::time::Instant::now();
        let got = shell_child_count(&mut cache, &pids, now + Duration::minutes(n), &seams);
        best = best.min(t.elapsed());
        assert!(got.is_some());
    }
    assert!(best.as_millis() < 150, "{best:?}");
}
