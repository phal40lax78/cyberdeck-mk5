//! native/vectors/overlay-restartrows.json (tests/vectors/overlay-restartrows.ps1):
//! the restart rows against Get-ChatRestartCutOffs pass by pass,
//! Get-ChatHostEndCause over VS Code's logs, Test-ChatRestartMid,
//! Test-ChatStoppedByHand and Read-ChatqAskState, under both flavours. Each
//! case's transcripts, host-work notes and logs are written again here, as
//! the generator wrote them, and their write times set.

mod common;

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::background::BackgroundCache;
use chatq_overlay_collect::cutoff::Last;
use chatq_overlay_collect::restarts::{
    Inputs, RestartState, ask_marks, cutoffs, end_cause, restart_mid, stopped_by_hand,
};
use chatq_overlay_collect::types::{CiSet, CutOff, Entry, Env, JobView, Pass, Seams};
use chrono::{DateTime, FixedOffset, NaiveDateTime};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .to_utc()
}

fn minutes(v: &Value) -> FixedOffset {
    FixedOffset::east_opt(v.as_i64().expect("minutes") as i32 * 60).expect("an offset")
}

fn zone(z: &Value) -> Zone {
    match z.get("change").and_then(Value::as_str) {
        Some(at) => Zone::Change {
            at: instant(at),
            before: minutes(&z["before"]),
            after: minutes(&z["after"]),
        },
        None => Zone::Fixed(minutes(&z["utcOffsetMinutes"])),
    }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn flag(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool) == Some(true)
}

fn system_time(at: &str) -> SystemTime {
    let ms = instant(at).timestamp_millis();
    if ms >= 0 {
        UNIX_EPOCH + Duration::from_millis(ms as u64)
    } else {
        UNIX_EPOCH - Duration::from_millis((-ms) as u64)
    }
}

fn set_mtime(p: &Path, at: &str) {
    let fh = fs::OpenOptions::new()
        .write(true)
        .open(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    fh.set_modified(system_time(at))
        .expect("set the write time");
}

/// A path under `base` from a '/'-separated one.
fn under(base: &Path, rel: &str) -> PathBuf {
    let mut p = base.to_path_buf();
    for part in rel.split('/') {
        p.push(part);
    }
    p
}

fn fresh_dir(name: &str, fl: Flavour) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("restartrows")
        .join(format!("{}-{safe}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).expect("clear the case's folder");
    }
    fs::create_dir_all(&d).expect("the case's folder");
    d
}

fn env(fl: Flavour, zone: Zone, home: &Path) -> Env {
    Env {
        fl,
        zone,
        culture: Culture::invariant(),
        claude_home: home.to_path_buf(),
        codex_home: home.join("codex"),
        copilot_home: home.join("copilot"),
        user_home: home.to_path_buf(),
    }
}

/// The error a cast or a time gives, as the vectors name it.
fn category(e: &str) -> String {
    if e.starts_with("Cannot convert") {
        "cast".into()
    } else if e.contains("Valid values are between") {
        "range".into()
    } else {
        e.to_string()
    }
}

/// Write-NvRestartrowsFiles
fn write_files(projects: &Path, files: &Value) {
    for f in files.as_array().into_iter().flatten() {
        if f.is_null() {
            continue;
        }
        let dir_name = f
            .get("dir")
            .and_then(Value::as_str)
            .unwrap_or("D--work-proj");
        let name = match f.get("name").and_then(Value::as_str) {
            Some(n) => n.to_string(),
            None => format!("{}.jsonl", s(&f["id"])),
        };
        let dir = projects.join(dir_name);
        let p = under(&dir, &name);
        fs::create_dir_all(p.parent().expect("a parent")).expect("a project folder");
        let lines: Vec<&str> = f["lines"].as_array().into_iter().flatten().map(s).collect();
        let text = if lines.is_empty() {
            String::new()
        } else {
            lines.join("\n") + "\n"
        };
        fs::write(&p, text).expect("a transcript");
        set_mtime(&p, s(&f["mtime"]));
        if let Some(side) = f.get("sidecar").and_then(Value::as_str) {
            let sd = dir.join(s(&f["id"]));
            fs::create_dir_all(&sd).expect("a sidecar folder");
            fs::write(sd.join("custom-title.json"), side).expect("a sidecar");
        }
    }
}

/// Write-NvRestartrowsNotes
fn write_notes(dir: &Path, projects: &Path, notes: &Value) {
    fs::create_dir_all(dir).expect("host-work");
    for w in notes.as_array().into_iter().flatten() {
        if w.is_null() {
            continue;
        }
        let p = dir.join(s(&w["name"]));
        let text = match w.get("note") {
            Some(n) => {
                let mut n = n.clone();
                if let Some(chats) = n.get_mut("chats") {
                    let fix = |c: &mut Value| {
                        if let Some(f) = c.get("file").and_then(Value::as_str)
                            && let Some(rest) = f.strip_prefix('@')
                        {
                            let full = under(projects, rest);
                            c["file"] = json!(full.to_string_lossy());
                        }
                    };
                    match chats {
                        Value::Array(a) => a.iter_mut().for_each(fix),
                        Value::Object(_) => fix(chats),
                        _ => {}
                    }
                }
                n.to_string()
            }
            None => s(&w["text"]).to_string(),
        };
        fs::write(&p, text).expect("a note");
        if let Some(m) = w.get("mtime").and_then(Value::as_str) {
            set_mtime(&p, m);
        }
    }
}

/// Write-NvRestartrowsLogs
fn write_logs(root: &Path, logs: &Value) {
    for l in logs.as_array().into_iter().flatten() {
        if l.is_null() {
            continue;
        }
        let d = root.join(s(&l["root"])).join(s(&l["dir"]));
        fs::create_dir_all(&d).expect("a log folder");
        let p = d.join("main.log");
        let eol = l.get("eol").and_then(Value::as_str).unwrap_or("\n");
        let text = match l.get("text").and_then(Value::as_str) {
            Some(t) => t.to_string(),
            None => {
                let lines: Vec<&str> = l["lines"].as_array().into_iter().flatten().map(s).collect();
                lines.join(eol) + eol
            }
        };
        let mut bytes = Vec::new();
        if flag(l, "bom") {
            bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        bytes.extend_from_slice(text.as_bytes());
        if flag(l, "append") {
            let mut fh = fs::OpenOptions::new()
                .append(true)
                .open(&p)
                .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            fh.write_all(&bytes).expect("append");
        } else {
            fs::write(&p, bytes).expect("a log");
        }
        set_mtime(&p, s(&l["mtime"]));
    }
}

fn rel(projects: &Path, p: &str) -> String {
    Path::new(p)
        .strip_prefix(projects)
        .unwrap_or(Path::new(p))
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

/// ConvertTo-NvRestartrowsRow
fn row_value(c: &CutOff, projects: &Path) -> Value {
    json!({
        "id": c.id, "title": c.title, "group": c.group, "atMs": c.at, "why": c.why,
        "path": rel(projects, &c.path), "cwd": c.cwd, "limitUuid": c.limit_uuid,
        "mid": c.mid, "hostPid": c.host_pid, "cause": c.cause,
        "tasks": c.tasks.iter().map(|t| json!({"kind": t.kind, "id": t.id, "note": t.note})).collect::<Vec<_>>(),
    })
}

fn live_entry(e: &Value) -> Entry {
    Entry {
        session_id: s(&e["sessionId"]).to_string(),
        pid: e["pid"].as_i64().unwrap_or(0) as i32,
        proc_start: Some(e["procStart"].clone()),
        started_at: Some(e["startedAt"].clone()),
        status: s(&e["status"]).to_string(),
        cwd: s(&e["cwd"]).to_string(),
        entrypoint: s(&e["entrypoint"]).to_string(),
        kind: s(&e["kind"]).to_string(),
        ..Entry::default()
    }
}

fn look_case(case: &common::Case, fl: Flavour) -> Value {
    let input = &case.input;
    let z = zone(&input["zone"]);
    let d = fresh_dir(&case.name, fl);
    let home = d.join("claude");
    let projects = home.join("projects");
    fs::create_dir_all(&projects).expect("projects");
    let log_root = d.join("code-logs");
    let notes_dir = d.join("host-work");
    let e = env(fl, z, &home);
    let mut seams = Seams::real();
    seams.code_logs = Some(vec![log_root.join("a"), log_root.join("b")]);
    write_files(&projects, &input["files"]);
    write_notes(&notes_dir, &projects, &input["notes"]);
    write_logs(&log_root, &input["logs"]);
    let mut st = RestartState::default();
    let mut bg = BackgroundCache::default();
    let mut alive: Vec<i32> = Vec::new();
    let mut out = Vec::new();
    for p in input["passes"].as_array().into_iter().flatten() {
        if let Some(a) = p.get("alive") {
            alive = a
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_i64().map(|n| n as i32))
                .collect();
        }
        if let Some(t) = p.get("touch") {
            write_files(&projects, t);
        }
        if let Some(n) = p.get("notes") {
            write_notes(&notes_dir, &projects, n);
        }
        if let Some(l) = p.get("logs") {
            write_logs(&log_root, l);
        }
        let live: Vec<Entry> = p
            .get("live")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|x| !x.is_null())
            .map(live_entry)
            .collect();
        let jobs: Vec<JobView> = p
            .get("jobs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|x| !x.is_null())
            .map(|j| JobView {
                job: json!({"state": j["state"], "sessionId": j["sessionId"]}),
                first: String::new(),
            })
            .collect();
        let mut asked = CiSet::new();
        for k in p
            .get("asked")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(k) = k.as_str().filter(|k| !k.is_empty()) {
                asked.insert(k, ());
            }
        }
        let pass = Pass::start(instant(s(&p["now"])), z);
        let host_alive = |pid: i32, _start: Option<Instant>| alive.contains(&pid);
        let i = Inputs {
            dir: &notes_dir,
            live: &live,
            asked: &asked,
            jobs: &jobs,
            now: pass.wall,
            host_alive: &host_alive,
            prune: true,
        };
        let (rows, pending, error) = match cutoffs(&mut st, &mut bg, &i, &seams, &e) {
            Ok(f) => (f.rows, f.pending, Value::Null),
            Err(m) => (Vec::new(), false, json!(category(&m))),
        };
        out.push(json!({
            "rows": rows.iter().map(|r| row_value(r, &projects)).collect::<Vec<_>>(),
            "pending": pending, "error": error,
        }));
    }
    let mut res = json!({"passes": out});
    // after: the notes the passes left, by name, as JSON
    if flag(input, "after") {
        let mut names: Vec<String> = fs::read_dir(&notes_dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| f.file_type().is_ok_and(|t| t.is_file()))
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        res["notes"] = names
            .iter()
            .map(|n| {
                let t = fs::read_to_string(notes_dir.join(n)).unwrap_or_default();
                let mut note = serde_json::from_str::<Value>(&t).unwrap_or(json!(t));
                // the transcripts under the projects folder as @/...
                if let Some(chats) = note.get_mut("chats").and_then(Value::as_array_mut) {
                    for c in chats {
                        if let Some(f) = c.get("file").and_then(Value::as_str)
                            && let Ok(r) = Path::new(f).strip_prefix(&projects)
                        {
                            let r = r.to_string_lossy().replace('\\', "/");
                            c["file"] = json!(format!("@{r}"));
                        }
                    }
                }
                json!({"name": n, "note": note})
            })
            .collect();
    }
    res
}

fn cause_case(case: &common::Case, fl: Flavour) -> Value {
    let input = &case.input;
    let z = zone(&input["zone"]);
    let d = fresh_dir(&case.name, fl);
    let log_root = d.join("code-logs");
    write_logs(&log_root, &input["logs"]);
    let mut seams = Seams::real();
    seams.code_logs = Some(vec![log_root.join("a"), log_root.join("b")]);
    let e = env(fl, z, &d);
    let wall = |k: &str| -> NaiveDateTime { Pass::start(instant(s(&input[k])), z).wall };
    let hp = input["hp"].as_i64().unwrap_or(0) as i32;
    json!({"cause": end_cause(hp, wall("from"), wall("to"), &seams, &e)})
}

fn mid_case(case: &common::Case) -> Value {
    let l = &case.input["last"];
    if l.is_null() {
        return json!({"mid": false, "hand": false});
    }
    let last = Last {
        uuid: String::new(),
        limit: false,
        overloaded: false,
        resets_at: None,
        at: None,
        cwd: None,
        kind: s(&l["type"]).to_string(),
        text: s(&l["text"]).to_string(),
        stop_reason: s(&l["stop"]).to_string(),
    };
    json!({"mid": restart_mid(&last), "hand": stopped_by_hand(&last)})
}

fn marks_case(case: &common::Case, fl: Flavour) -> Value {
    let input = &case.input;
    let d = fresh_dir(&case.name, fl);
    let auto = d.join("auto");
    if !input["files"].as_array().is_some_and(|a| a.is_empty()) {
        fs::create_dir_all(&auto).expect("data/auto");
    }
    for f in input["files"].as_array().into_iter().flatten() {
        let p = auto.join(s(&f["name"]));
        if flag(f, "isDir") {
            fs::create_dir_all(&p).expect("a folder");
            continue;
        }
        fs::write(&p, "{}").expect("a mark");
        set_mtime(&p, s(&f["mtime"]));
    }
    let mut keys: Vec<String> = ask_marks(&auto, ".json", instant(s(&input["now"])))
        .keys()
        .map(str::to_string)
        .collect();
    keys.sort();
    json!({"keys": keys})
}

fn marksprune_case(case: &common::Case, fl: Flavour) -> Value {
    let input = &case.input;
    let d = fresh_dir(&case.name, fl);
    let auto = d.join("auto");
    if !input["files"].as_array().is_some_and(|a| a.is_empty()) {
        fs::create_dir_all(&auto).expect("data/auto");
    }
    for f in input["files"].as_array().into_iter().flatten() {
        let p = auto.join(s(&f["name"]));
        if flag(f, "isDir") {
            fs::create_dir_all(&p).expect("a folder");
            continue;
        }
        fs::write(&p, "{}").expect("a mark");
        set_mtime(&p, s(&f["mtime"]));
    }
    chatq_overlay_collect::marks::prune(&auto, instant(s(&input["now"])));
    let mut left: Vec<String> = fs::read_dir(&auto)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    json!({"left": left})
}

#[test]
fn the_restart_rows_read_as_powershell_does() {
    let mut report = common::Report::new("overlay-restartrows.json");
    for case in common::load("overlay-restartrows") {
        for fl in case.flavours() {
            let got = match s(&case.input["kind"]) {
                "look" => look_case(&case, fl),
                "cause" => cause_case(&case, fl),
                "mid" => mid_case(&case),
                "marks" => marks_case(&case, fl),
                "marksprune" => marksprune_case(&case, fl),
                k => panic!("'{}': no kind {k}", case.name),
            };
            report.check(&case, fl, &got);
        }
    }
    report.finish();
}
