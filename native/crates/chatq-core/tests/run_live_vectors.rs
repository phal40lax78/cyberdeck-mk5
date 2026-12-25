//! native/vectors/run-live.json: [transcript] and [runlive] against
//! src/queue.ps1's Get-ChatqLastTurn, Test-ChatqPromptLanded,
//! Update-ChatqNewChatPath and Update-ChatqHeldTitle, src/live-chats.ps1's
//! Repair-ChatListed, src/alerts.ps1's Get-ChatqQuietMinutes and
//! Test-ChatqUserAway and the late window and the show-or-offer choice of
//! src/watcher.ps1's Complete-ChatqJobRun, and [prelive] against
//! src/chatrm.ps1's Get-ChatShowHold, src/auto-continue.ps1's
//! Get-ChatqAutoHold and Test-ChatqAutoTerminal and src/live-chats.ps1's
//! Resolve-ChatqLiveAction, under both PowerShells.
//!
//! The PowerShell side writes each case's transcripts under a data folder of
//! its own (`claude/projects/<folder>/<id>.jsonl`), and so does this one.
//! The zone is Korea Standard Time. native/vectors/overlay-cutoff.json's
//! `turn` cases (the overlay collector's calls of the same reader) are read through
//! [transcript::last_turn] too.
//!
//! The PowerShell paths are Windows ones, so this runs only there.

#![cfg(windows)]

mod common;

use chatq_core::fsx::read_json;
use chatq_core::json::{get, ps_return, to_ps_string};
use chatq_core::live::background::{file_time, wall_of};
use chatq_core::live::signals::read_requests;
use chatq_core::live::types::Entry;
use chatq_core::paths::Paths;
use chatq_core::prelive;
use chatq_core::runlive::{self, Show};
use chatq_core::runstate;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::transcript;
use chrono::{DateTime, FixedOffset, NaiveDateTime, Utc};
use common::{Case, Report, load};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The generator's zone, Korea Standard Time.
fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

fn system_time(at: &str) -> SystemTime {
    let ms = instant(at).timestamp_millis();
    if ms >= 0 {
        UNIX_EPOCH + Duration::from_millis(ms as u64)
    } else {
        UNIX_EPOCH - Duration::from_millis((-ms) as u64)
    }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn flag(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool) == Some(true)
}

/// A case's folder, made empty: the data folder's parent, as Paths::new
/// takes it.
fn fresh(dir: &Path) -> Paths {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let root = dir.to_str().unwrap().replace('/', "\\");
    let p = Paths::new(&root);
    fs::create_dir_all(Path::new(&p.data).join("claude").join("projects")).unwrap();
    p
}

fn claude_home(p: &Paths) -> PathBuf {
    Path::new(&p.data).join("claude")
}

fn line(l: &Value) -> String {
    match l {
        Value::String(t) => t.clone(),
        _ => {
            let n = l["count"].as_u64().unwrap_or(0) as usize;
            format!(
                "{}{}{}",
                s(&l["head"]),
                s(&l["repeat"]).repeat(n),
                s(&l["tail"])
            )
        }
    }
}

/// Where a case's transcript goes: `<data>/<under>/projects/<dir>/<id>.jsonl`.
fn file_path(data: &Path, f: &Value) -> PathBuf {
    let under = f.get("under").and_then(Value::as_str).unwrap_or("claude");
    let dir = f
        .get("dir")
        .and_then(Value::as_str)
        .unwrap_or("D--work-proj");
    data.join(under)
        .join("projects")
        .join(dir)
        .join(format!("{}.jsonl", s(&f["id"])))
}

/// Write-NvRlFile (and the overlay vector's Write-NvCutoffFiles).
fn write_file(data: &Path, f: &Value) -> PathBuf {
    let p = file_path(data, f);
    let dir = p.parent().unwrap().to_path_buf();
    fs::create_dir_all(&dir).expect("a project folder");
    let eol = f.get("eol").and_then(Value::as_str).unwrap_or("\n");
    let lines: Vec<String> = f["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(line)
        .collect();
    let mut text = String::new();
    if !lines.is_empty() {
        text = lines.join(eol) + eol;
    }
    if flag(f, "noFinalEol") && text.ends_with(eol) {
        text.truncate(text.len() - eol.len());
    }
    let mut bytes = Vec::new();
    if flag(f, "bom") {
        bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    bytes.extend_from_slice(text.as_bytes());
    fs::write(&p, bytes).expect("a transcript");
    set_mtime(&p, s(&f["mtime"]));
    if let Some(side) = f.get("sidecar").and_then(Value::as_str) {
        let sd = dir.join(s(&f["id"]));
        fs::create_dir_all(&sd).expect("a sidecar folder");
        fs::write(sd.join("custom-title.json"), side).expect("a sidecar");
    }
    p
}

fn set_mtime(p: &Path, at: &str) {
    let fh = fs::OpenOptions::new()
        .write(true)
        .open(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    fh.set_modified(system_time(at))
        .expect("set the write time");
}

fn modified(p: &Path) -> Option<SystemTime> {
    fs::metadata(p).ok().and_then(|m| m.modified().ok())
}

/// Resolve-NvRlJobPath: none, a file that is not there, or one the case wrote.
fn job_path(data: &Path, spec: &Value) -> Value {
    match spec.as_str() {
        None => Value::Null,
        Some("missing") => json!(
            data.join("claude")
                .join("projects")
                .join("D--work-proj")
                .join("gone.jsonl")
                .to_string_lossy()
        ),
        Some(t) => {
            let id = &t["file:".len()..];
            json!(file_path(data, &json!({ "id": id })).to_string_lossy())
        }
    }
}

/// The path from the data folder, with `/`.
fn rel(data: &Path, p: &str) -> String {
    let d = data.to_string_lossy().to_lowercase();
    let low = p.to_lowercase();
    let cut = if low.starts_with(&d) {
        &p[d.len()..]
    } else {
        p
    };
    cut.trim_start_matches(['\\', '/']).replace('\\', "/")
}

/// The error a cast or a time gives, as the vectors name it.
fn category(e: &str) -> String {
    if e.contains("Valid values are between") {
        "range".into()
    } else {
        "cast".into()
    }
}

fn entry(e: &Value) -> Entry {
    let mut o = json!({
        "sessionId": e["sessionId"], "status": e["status"], "kind": e["kind"],
        "entrypoint": e["entrypoint"], "pid": e["pid"],
    });
    if let Some(ms) = e.get("startedAtMs") {
        o["startedAt"] = ms.clone();
    }
    serde_json::from_value(o).expect("an entry")
}

fn turn_value(l: &transcript::Last) -> Value {
    json!({
        "uuid": l.uuid, "limit": l.limit, "overloaded": l.overloaded,
        "resetsMs": l.resets_at.map(|t| t.timestamp_millis()),
        "atMs": l.at.map(|t| t.timestamp_millis()), "cwd": l.cwd, "kind": l.kind,
        "text": l.text, "stopReason": l.stop_reason,
    })
}

fn run_turn(p: &Paths, fl: Flavour, input: &Value) -> Value {
    let data = Path::new(&p.data);
    let path = if flag(input, "absent") {
        file_path(data, &input["file"])
    } else {
        write_file(data, &input["file"])
    };
    match transcript::last_turn(&path, fl, zone()) {
        Err(m) => json!({ "error": category(&m) }),
        Ok(None) => Value::Null,
        Ok(Some(l)) => turn_value(&l),
    }
}

/// The zone of a `landed` case: Korea, or the offsets either side of a DST
/// change where the case names one.
fn landed_zone(input: &Value) -> Zone {
    let Some(at) = input["change"].as_str() else {
        return zone();
    };
    let east = |k: &str| {
        FixedOffset::east_opt(input[k].as_i64().expect("minutes") as i32 * 60).expect("an offset")
    };
    Zone::Change {
        at: instant(at),
        before: east("before"),
        after: east("after"),
    }
}

fn run_landed(p: &Paths, fl: Flavour, input: &Value) -> Value {
    let data = Path::new(&p.data);
    let path = match s(&input["mode"]) {
        "file" => write_file(data, &input["file"]),
        "empty" => PathBuf::new(),
        _ => file_path(data, &input["file"]),
    };
    let since = input["since"]
        .as_str()
        .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
        .map(|t| t.with_timezone(&Utc));
    let got = transcript::prompt_landed(
        &path,
        s(&input["prompt"]),
        since,
        s(&input["provider"]),
        fl,
        landed_zone(input),
    );
    json!({ "landed": got })
}

fn run_listed(p: &Paths, fl: Flavour, input: &Value) -> Value {
    let data = Path::new(&p.data);
    let path = file_path(data, &input["file"]);
    if !flag(input, "absent") {
        write_file(data, &input["file"]);
    }
    let was = modified(&path);
    let before = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let live: Vec<Entry> = input["live"]
        .as_array()
        .into_iter()
        .flatten()
        .map(entry)
        .collect();
    let got = runlive::relist(&path, s(&input["sid"]), &live, fl);
    let text = fs::read(&path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let after = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let chars: Vec<char> = text.chars().collect();
    let tail: String = chars[chars.len().saturating_sub(140)..].iter().collect();
    json!({
        "result": got.as_str(), "grew": after as i64 - before as i64, "tail": tail,
        "mtimeKept": path.exists() && modified(&path) == was,
    })
}

fn run_path(p: &Paths, fl: Flavour, input: &Value) -> Value {
    let data = Path::new(&p.data);
    for f in input["files"].as_array().into_iter().flatten() {
        write_file(data, f);
    }
    let j = &input["job"];
    let home = if j["home"].is_null() {
        Value::Null
    } else {
        json!(data.join(s(&j["home"])).to_string_lossy())
    };
    let mut job = json!({
        "provider": j["provider"], "sessionId": j["sessionId"], "cwd": j["cwd"],
        "kind": j["kind"], "home": home, "path": job_path(data, &j["path"]),
    });
    let was = to_ps_string(get(Some(&job), "path"));
    let moved = runlive::new_chat_path(&mut job, &claude_home(p), fl);
    let now = to_ps_string(get(Some(&job), "path"));
    assert_eq!(
        moved,
        now != was,
        "new_chat_path's answer is its path changing"
    );
    let path = match job.get("path") {
        Some(v) if !v.is_null() && !s(v).is_empty() => json!(rel(data, s(v))),
        _ => Value::Null,
    };
    let group = match job.get("group") {
        Some(g) if !g.is_null() => json!(to_ps_string(Some(g))),
        _ => Value::Null,
    };
    json!({ "changed": moved, "path": path, "group": group })
}

fn run_adopt(p: &Paths, input: &Value) -> Value {
    let data = Path::new(&p.data);
    let j = &input["job"];
    let path = match j["path"].as_str() {
        Some(n) => json!(data.join(n).to_string_lossy()),
        None => Value::Null,
    };
    let mut job = json!({
        "provider": j["provider"], "sessionId": j["sessionId"], "kind": j["kind"], "path": path,
    });
    let home = data.join("agy").to_string_lossy().into_owned();
    let changed = runlive::adopt_agy_chat(&mut job, &to_ps_string(Some(&input["session"])), &home);
    let text = |name: &str| match job.get(name) {
        Some(v) if !v.is_null() && !s(v).is_empty() => Some(s(v).to_string()),
        _ => None,
    };
    json!({
        "changed": changed,
        "sessionId": text("sessionId"),
        "path": text("path").map(|v| rel(data, &v)),
    })
}

fn run_title(p: &Paths, fl: Flavour, input: &Value) -> Value {
    let data = Path::new(&p.data);
    write_file(data, &input["file"]);
    if !input["marks"].is_null() {
        fs::write(p.held_titles(), input["marks"].to_string()).unwrap();
    }
    let j = &input["job"];
    let mut job = json!({
        "titleHeld": j["titleHeld"], "provider": j["provider"], "sessionId": j["sessionId"],
        "title": j["title"], "path": job_path(data, &j["path"]),
    });
    let got = runlive::held_title(&mut job, p, fl);
    let marks = match fs::read_to_string(p.held_titles()) {
        Ok(t) => {
            let v: Value = serde_json::from_str(&t).expect("held-titles.json is JSON");
            let o: serde_json::Map<String, Value> = v
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, m)| (k.clone(), json!(to_ps_string(m.get("title")))))
                .collect();
            Value::Object(o)
        }
        Err(_) => Value::Null,
    };
    json!({
        "returned": got, "title": to_ps_string(job.get("title")),
        "titleHeld": job.get("titleHeld").cloned().unwrap_or(Value::Null), "marks": marks,
    })
}

/// A local (Korea Standard Time) wall clock of an instant.
fn local(t: Instant) -> NaiveDateTime {
    t.with_timezone(&FixedOffset::east_opt(9 * 3600).unwrap())
        .naive_local()
}

fn run_window(input: &Value) -> Value {
    let live: Vec<Entry> = input["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .map(entry)
        .collect();
    let start = local(instant(s(&input["runStart"])));
    let mut of = |e: &Entry| match e.started_at.as_ref().and_then(Value::as_i64) {
        Some(ms) => local(DateTime::<Utc>::from_timestamp_millis(ms).unwrap()),
        None => NaiveDateTime::MIN,
    };
    json!({ "late": runlive::late_window(&live, s(&input["sid"]), start, &mut of) })
}

fn run_quiet(input: &Value) -> Value {
    let cfg = if input["cfg"].is_null() {
        json!({})
    } else {
        input["cfg"].clone()
    };
    let idle = input["idle"].as_f64();
    let pids: Vec<i32> = input["hostPids"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|n| n.as_i64().unwrap() as i32)
        .collect();
    let args = runlive::show_args(&input["job"], &cfg, idle, flag(input, "handover"), &pids);
    match args {
        Err(m) => json!({ "error": category(&m) }),
        Ok(a) => json!({
            "quiet": runlive::quiet_minutes(&cfg).unwrap(), "seconds": a.seconds,
            "away": a.away, "auto": a.auto, "pids": a.handover_pids, "jobId": a.job_id,
        }),
    }
}

fn run_show(p: &Paths, input: &Value) -> Value {
    let data = Path::new(&p.data);
    write_file(
        data,
        &json!({ "id": "0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c0001", "lines": ["{}"], "mtime": "2026-10-15T01:00:00Z" }),
    );
    let j = &input["job"];
    let mut job = json!({ "kind": j["kind"], "path": job_path(data, &j["path"]) });
    if !j["newOffered"].is_null() {
        job["newOffered"] = j["newOffered"].clone();
    }
    if !j["provider"].is_null() {
        job["provider"] = j["provider"].clone();
    }
    let word = match runlive::show_kind(
        flag(input, "wasLive"),
        flag(input, "byStop"),
        flag(input, "wasCancelled"),
        s(&input["outKind"]),
        &job,
    ) {
        Show::Fresh => "fresh",
        Show::Offer => "offer",
        Show::Neither => "neither",
    };
    json!({ "show": word })
}

/// A case's text for a file of the data folder, as the generator writes it.
fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).expect("a folder");
    fs::write(path, text).expect("a signal file");
}

fn entries(input: &Value) -> Vec<Entry> {
    input["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .map(entry)
        .collect()
}

fn ms(t: Option<Instant>) -> Value {
    t.map_or(Value::Null, |t| json!(t.timestamp_millis()))
}

fn run_hold(p: &Paths, fl: Flavour, input: &Value) -> Value {
    let data = Path::new(&p.data);
    for (name, key) in [("reload-request", "reload"), ("open-request", "open")] {
        if let Some(t) = input[key].as_str() {
            put(&data.join(name), t);
        }
    }
    if let Some(t) = input["runState"].as_str() {
        put(&p.run_state(), t);
    }
    // the per-job files, by name
    for (name, text) in input["runStates"].as_object().into_iter().flatten() {
        put(&p.run_states_dir().join(name), s(text));
    }
    let mut requests = read_requests(&data.join("reload-request"));
    requests.extend(read_requests(&data.join("open-request")));
    let got = prelive::show_hold(
        s(&input["sid"]),
        instant(s(&input["now"])),
        input["holdSeconds"].as_i64().unwrap(),
        &requests,
        &runstate::read_all(p, fl, zone()),
        fl,
        zone(),
    );
    json!({ "untilMs": ms(got) })
}

fn run_autohold(p: &Paths, fl: Flavour, input: &Value) -> Value {
    if let Some(t) = input["marker"].as_str() {
        put(
            &p.auto_dir()
                .join(format!("{}.json", s(&input["markerFile"]))),
            t,
        );
    }
    let job = &input["job"];
    let marker = prelive::auto_marker_path(&p.auto_dir(), job)
        .and_then(|m| ps_return(read_json(&m, fl), fl));
    let got = prelive::auto_hold(
        job,
        marker.as_ref(),
        &entries(input),
        instant(s(&input["now"])),
        fl,
        zone(),
    );
    json!({ "untilMs": ms(got) })
}

fn run_action(p: &Paths, fl: Flavour, input: &Value) -> Value {
    let data = Path::new(&p.data);
    let j = &input["job"];
    if s(&j["path"]).starts_with("file:") {
        let path = write_file(data, &input["file"]);
        for x in input["extra"].as_array().into_iter().flatten() {
            let xp = path
                .parent()
                .unwrap()
                .join(path.file_stem().unwrap())
                .join(s(&x["rel"]));
            let lines: Vec<&str> = x["lines"].as_array().into_iter().flatten().map(s).collect();
            put(
                &xp,
                &(lines.join(
                    "
",
                ) + "
"),
            );
            set_mtime(&xp, s(&x["mtime"]));
        }
    }
    let cfg = if input["config"].is_null() {
        json!({})
    } else {
        input["config"].clone()
    };
    let job = json!({
        "provider": j["provider"], "sessionId": j["sessionId"], "path": job_path(data, &j["path"]),
        "rule": j["rule"],
    });
    let counts = input["shells"].clone();
    let seam = |pid: i32| {
        counts
            .get(pid.to_string())
            .and_then(Value::as_i64)
            .map(|n| n as i32)
    };
    let table = || None;
    let world = prelive::World {
        fl,
        zone: zone(),
        table: &table,
        shell_child: Some(&seam),
        is_windows: true,
    };
    let r = prelive::live_action(
        &job,
        &entries(input),
        instant(s(&input["now"])),
        &cfg,
        &world,
        |p| file_time(p).map(|(_, t)| wall_of(t, zone())),
    );
    let w = r.background.as_ref();
    json!({
        "action": r.action.as_str(),
        "livePids": r.live.iter().map(|e| e.pid).collect::<Vec<_>>(),
        "why": w.map(|_| "background"),
        "sinceMs": ms(w.map(|w| w.since)),
        "note": w.and_then(|w| w.note.clone()),
        "shellOnly": w.is_some_and(|w| w.shell_only),
        "beside": r.beside,
    })
}

fn run(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    let input = &case.input;
    let p = fresh(dir);
    let got = match input["kind"].as_str().unwrap() {
        "turn" => run_turn(&p, fl, input),
        "landed" => run_landed(&p, fl, input),
        "listed" => run_listed(&p, fl, input),
        "path" => run_path(&p, fl, input),
        "adopt" => run_adopt(&p, input),
        "title" => run_title(&p, fl, input),
        "window" => run_window(input),
        "quiet" => run_quiet(input),
        "show" => run_show(&p, input),
        "hold" => run_hold(&p, fl, input),
        "autohold" => run_autohold(&p, fl, input),
        "terminal" => {
            json!({ "terminal": prelive::auto_terminal(&input["job"], &entries(input)) })
        }
        "action" => run_action(&p, fl, input),
        k => return report.fail(case, fl, format!("no kind '{k}'")),
    };
    report.check(case, fl, &got);
}

#[test]
fn every_run_live_as_powershell_reads_it() {
    let cases = load("run-live");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/run_live_vectors");
    let mut report = Report::new("run-live.json");
    for (i, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            run(
                &mut report,
                case,
                fl,
                &root.join(format!("{i:03}-{}", common::edition(fl))),
            );
        }
    }
    report.finish();
}

/// The overlay collector's calls of the reader have their own vector, with
/// more cases of the last turn than this one: [transcript::last_turn] answers each of them
/// the same, in the fields that vector holds.
#[test]
fn the_overlays_last_turn_cases_read_alike() {
    let cases = load("overlay-cutoff");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/run_live_overlay_turns");
    let mut report = Report::new("overlay-cutoff.json (turn)");
    for (i, case) in cases.iter().enumerate() {
        let input = &case.input;
        if input["kind"] != "turn" {
            continue;
        }
        let off = input["zone"]["utcOffsetMinutes"].as_i64().unwrap_or(540);
        if input["zone"].get("change").is_some() {
            continue;
        }
        let z = Zone::Fixed(FixedOffset::east_opt(off as i32 * 60).unwrap());
        for fl in case.flavours() {
            let p = fresh(&root.join(format!("{i:03}-{}", common::edition(fl))));
            let data = Path::new(&p.data);
            let path = if flag(input, "absent") {
                file_path(data, &input["file"])
            } else {
                write_file(data, &input["file"])
            };
            let got = match transcript::last_turn(&path, fl, z) {
                Err(m) => json!({ "error": category(&m) }),
                Ok(None) => Value::Null,
                Ok(Some(l)) => {
                    let mut v = turn_value(&l);
                    if input.get("fields").is_none() {
                        let o = v.as_object_mut().unwrap();
                        for k in ["kind", "text", "stopReason"] {
                            o.remove(k);
                        }
                    }
                    v
                }
            };
            report.check(case, fl, &got);
        }
    }
    report.finish();
}
