//! native/vectors/overlay-jobrow.json:
//! what New-ChatqJob is given for a chat it continues, against Get-ChatIndex,
//! Get-ChatqRowById (the index, else the claude Describe), Get-ChatqJobInfo
//! and Get-ChatqRestartPrompt, under both flavours. Each case's index and
//! transcripts are written again here, as the generator wrote them, and their
//! write times set.
//!
//! A `codexinfo` case is a Codex chat's Get-ChatqJobInfo over the rollout it
//! writes: the same words as a Claude one's, and a `viaStep` case is one the
//! console leaves to the step - the runner asserts [codex_info] answers none
//! and compares nothing else.
//!
//! A continue (Invoke-ChatqContinueChats) and a request
//! (Request-ChatqWatcher) run over the case's data folder with the clock at
//! the case's `now`. The env's [Respawn] seam records the engine of each
//! launch and starts nothing, as the generator's `$script:ChatqSpawn` does;
//! a request's `alive` holds data/watcher.lock as a watcher would.

mod common;

use chatq_core::culture::Culture;
use chatq_core::fsx;
use chatq_core::jobstore::NewRow;
use chatq_core::paths::{LOADER, Paths};
use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::actions::ActEnv;
use chatq_overlay_collect::jobrow::{
    codex_info, continue_chats, index_rows, job_info, request_watcher, restart_prompt, row_by_id,
};
use chatq_overlay_collect::respawn::Respawn;
use chatq_overlay_collect::text::slug_in;
use chatq_overlay_collect::types::{CutOff, Env, RestartTask};
use chrono::{DateTime, FixedOffset};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn flag(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool) == Some(true)
}

fn minutes(v: &Value) -> FixedOffset {
    FixedOffset::east_opt(v.as_i64().expect("minutes") as i32 * 60).expect("an offset")
}

fn zone(z: &Value) -> Zone {
    match z.get("change").and_then(Value::as_str) {
        Some(at) => Zone::Change {
            at: DateTime::parse_from_rfc3339(at)
                .unwrap_or_else(|e| panic!("{at}: {e}"))
                .to_utc(),
            before: minutes(&z["before"]),
            after: minutes(&z["after"]),
        },
        None => Zone::Fixed(minutes(&z["utcOffsetMinutes"])),
    }
}

fn system_time(at: &str) -> SystemTime {
    let ms = DateTime::parse_from_rfc3339(at)
        .unwrap_or_else(|e| panic!("{at}: {e}"))
        .timestamp_millis();
    if ms >= 0 {
        UNIX_EPOCH + Duration::from_millis(ms as u64)
    } else {
        UNIX_EPOCH - Duration::from_millis((-ms) as u64)
    }
}

/// A case's data folder and what stands for its parts in the vector:
/// {D} (the drive letter upper case), {d} (lower) and {G}, the slug of
/// {D}\proj.
struct Names {
    up: String,
    low: String,
    slug: String,
}

impl Names {
    fn new(data: &Path, fl: Flavour) -> Names {
        let (up, low) = common::two_cases(&common::native(&data.to_string_lossy()));
        let slug = slug_in(&format!("{up}{}proj", common::SEP), fl);
        Names { up, low, slug }
    }

    /// Expand-NvJobrowText; `json` doubles the backslashes, as a line of a
    /// transcript holds them.
    fn expand(&self, t: &str, json: bool) -> String {
        let (up, low) = if json {
            (
                self.up.replace('\\', "\\\\"),
                self.low.replace('\\', "\\\\"),
            )
        } else {
            (self.up.clone(), self.low.clone())
        };
        common::native_template(t, json)
            .replace("{D}", &up)
            .replace("{d}", &low)
            .replace("{G}", &self.slug)
    }

    /// Convert-NvJobrowBack
    fn back(&self, t: &str) -> String {
        common::vector_paths(
            t.replace(&self.up, "{D}")
                .replace(&self.low, "{d}")
                .replace(&self.slug, "{G}"),
        )
    }
}

fn line(l: &Value, n: &Names) -> String {
    match l {
        Value::String(t) => n.expand(t, true),
        _ => {
            let c = l["count"].as_u64().unwrap_or(0) as usize;
            format!(
                "{}{}{}",
                s(&l["head"]),
                s(&l["repeat"]).repeat(c),
                s(&l["tail"])
            )
        }
    }
}

fn file_path(projects: &Path, f: &Value, n: &Names) -> PathBuf {
    projects
        .join(n.expand(s(&f["dir"]), false))
        .join(format!("{}.jsonl", s(&f["id"])))
}

/// Write-NvJobrowFiles
fn write_files(projects: &Path, files: &Value, n: &Names) {
    for f in files.as_array().into_iter().flatten() {
        let p = file_path(projects, f, n);
        let dir = p.parent().expect("a folder").to_path_buf();
        fs::create_dir_all(&dir).expect("a project folder");
        let eol = f.get("eol").and_then(Value::as_str).unwrap_or("\n");
        let lines: Vec<String> = f["lines"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| line(l, n))
            .collect();
        let text = lines.join(eol) + eol;
        let mut bytes = Vec::new();
        if flag(f, "bom") {
            bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        bytes.extend_from_slice(text.as_bytes());
        fs::write(&p, bytes).expect("a transcript");
        fs::OpenOptions::new()
            .write(true)
            .open(&p)
            .expect("the transcript")
            .set_modified(system_time(s(&f["mtime"])))
            .expect("set the write time");
        if let Some(side) = f.get("sidecar").and_then(Value::as_str) {
            let sd = dir.join(s(&f["id"]));
            fs::create_dir_all(&sd).expect("a sidecar folder");
            fs::write(sd.join("custom-title.json"), side).expect("a sidecar");
        }
    }
}

fn fresh_dir(n: usize, fl: Flavour) -> PathBuf {
    // by number: the transcripts' folder is named by the whole of this path
    // the drive letter upper case, as the generator's folder has it, whatever
    // case cargo was started by
    let base = env!("CARGO_TARGET_TMPDIR");
    let mut at = base.chars();
    let first = at.next().expect("a path").to_ascii_uppercase();
    let d = PathBuf::from(format!("{first}{}", at.as_str()))
        .join("jobrow")
        .join(format!("{}-{n}", common::edition(fl)));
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

fn opt(t: &Option<String>, n: &Names) -> Value {
    match t {
        Some(t) => json!(n.back(t)),
        None => Value::Null,
    }
}

fn row_case(
    input: &Value,
    paths: &Paths,
    projects: &Path,
    e: &Env,
    n: &Names,
    files: Option<&Value>,
) -> Value {
    if let Some(f) = files {
        write_files(projects, f, n);
    }
    let c = &input["call"];
    let got = row_by_id(
        paths,
        e,
        &n.expand(s(&c["id"]), false),
        s(&c["provider"]),
        &n.expand(s(&c["path"]), false),
        &n.expand(s(&c["cwd"]), false),
    );
    match got {
        None => json!({"row": null}),
        Some(r) => json!({"row": {
            "provider": r.provider, "id": r.id, "title": r.title, "titled": r.titled,
            "group": n.back(&r.group), "path": n.back(&r.path),
            "whenMs": r.when.map(|t| t.timestamp_millis()),
        }}),
    }
}

fn info_case(input: &Value, projects: &Path, data: &Path, e: &Env, n: &Names) -> Value {
    write_files(projects, &json!([input["file"]]), n);
    let path = match s(&input["rowPath"]) {
        "file" => file_path(projects, &input["file"], n)
            .to_string_lossy()
            .into_owned(),
        "missing" => data.join("gone.jsonl").to_string_lossy().into_owned(),
        _ => String::new(),
    };
    let row = NewRow {
        provider: "claude".into(),
        path,
        group: n.expand(s(&input["group"]), false),
        ..NewRow::default()
    };
    match job_info(&row, e) {
        Err(m) => json!({"error": m}),
        Ok(i) => json!({
            "error": null, "cwd": n.back(&i.cwd), "mode": i.mode, "model": i.model,
        }),
    }
}

/// Get-ChatqJobInfo of a Codex chat, as the generator's `codexinfo` kind
/// answers it; a case the console leaves to the step is asserted none and
/// answers what the vector holds.
fn codex_case(
    case: &common::Case,
    fl: Flavour,
    projects: &Path,
    data: &Path,
    e: &Env,
    n: &Names,
) -> Value {
    let input = &case.input;
    write_files(projects, &json!([input["file"]]), n);
    let path = match s(&input["rowPath"]) {
        "file" => file_path(projects, &input["file"], n)
            .to_string_lossy()
            .into_owned(),
        "missing" => data.join("gone.jsonl").to_string_lossy().into_owned(),
        "dir" => data.to_string_lossy().into_owned(),
        _ => String::new(),
    };
    let row = NewRow {
        provider: "codex".into(),
        path,
        ..NewRow::default()
    };
    let got = codex_info(&row, e);
    if flag(input, "viaStep") {
        assert!(
            got.is_none(),
            "'{}' is the step's, and was answered: {got:?}",
            case.name
        );
        return case.expect(fl).clone();
    }
    match got {
        None => panic!("'{}' was left to the step", case.name),
        Some(Err(m)) => json!({"error": m}),
        Some(Ok(i)) => json!({
            "error": null, "cwd": n.back(&i.cwd), "mode": i.mode, "sandbox": i.sandbox,
            "sandboxUnknown": i.sandbox_unknown, "network": i.network, "model": i.model,
            "effort": i.effort,
        }),
    }
}

fn index_case(paths: &Paths, e: &Env, n: &Names) -> Value {
    let rows: Vec<Value> = index_rows(paths, e.fl)
        .iter()
        .map(|r| {
            json!({
                "provider": r.provider, "path": n.back(&r.path), "size": r.size, "mtime": r.mtime,
                "id": r.id, "title": r.title, "titled": r.titled, "group": n.back(&r.group),
                "cwd": opt(&r.cwd, n), "noCwd": r.no_cwd, "hidden": r.hidden,
                "when": r.when, "first": r.first, "last": r.last,
            })
        })
        .collect();
    json!({"rows": rows})
}

fn restart_case(input: &Value) -> Value {
    let r = &input["row"];
    let row = CutOff {
        mid: flag(r, "mid"),
        cause: s(&r["cause"]).to_string(),
        tasks: r["tasks"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| RestartTask {
                kind: s(&t["kind"]).to_string(),
                id: s(&t["id"]).to_string(),
                note: s(&t["note"]).to_string(),
            })
            .collect(),
        ..CutOff::default()
    };
    json!({"prompt": restart_prompt(&row)})
}

/// `[Array]::Sort(.., [StringComparer]::Ordinal)`: by UTF-16 code unit.
fn ordinal(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// `^\d{4}-\d\d-\d\dT[0-9:.]+(?:Z|[+-]\d\d:\d\d)  `: a line's leading stamp.
fn unstamp(line: &str) -> &str {
    let b = line.as_bytes();
    let digits = |from: usize, n: usize| {
        b.get(from..from + n)
            .is_some_and(|d| d.iter().all(u8::is_ascii_digit))
    };
    let shape = digits(0, 4)
        && b.get(4) == Some(&b'-')
        && digits(5, 2)
        && b.get(7) == Some(&b'-')
        && digits(8, 2)
        && b.get(10) == Some(&b'T');
    if !shape {
        return line;
    }
    let mut at = 11;
    while b
        .get(at)
        .is_some_and(|c| c.is_ascii_digit() || *c == b':' || *c == b'.')
    {
        at += 1;
    }
    if at == 11 {
        return line;
    }
    match b.get(at) {
        Some(b'Z') => at += 1,
        Some(b'+' | b'-')
            if digits(at + 1, 2) && b.get(at + 3) == Some(&b':') && digits(at + 4, 2) =>
        {
            at += 6;
        }
        _ => return line,
    }
    if b.get(at..at + 2) == Some(b"  ") {
        &line[at + 2..]
    } else {
        line
    }
}

/// An item of the call as the watcher's `Items` hold it.
fn cut_off(i: &Value, n: &Names) -> CutOff {
    CutOff {
        id: s(&i["id"]).to_string(),
        title: s(&i["title"]).to_string(),
        path: n.expand(s(&i["path"]), false),
        cwd: n.expand(s(&i["cwd"]), false),
        why: s(&i["why"]).to_string(),
        limit_uuid: s(&i["limitUuid"]).to_string(),
        mid: flag(i, "mid"),
        cause: s(&i["cause"]).to_string(),
        tasks: i["tasks"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| RestartTask {
                kind: s(&t["kind"]).to_string(),
                id: s(&t["id"]).to_string(),
                note: s(&t["note"]).to_string(),
            })
            .collect(),
        ..CutOff::default()
    }
}

/// A job's text member, null where it has none or none is set.
fn text_or_null(j: &Value, k: &str) -> Value {
    match j.get(k) {
        Some(Value::String(t)) => json!(t),
        _ => Value::Null,
    }
}

/// What the seam saw: the engine of each launch asked for.
type Spawns = Arc<Mutex<Vec<String>>>;

/// Invoke-NvJobrowWatched's setup: the clock at `now`, `CLAUDE_CONFIG_DIR`
/// as the case says, and a seam that records each launch and answers by
/// `spawn` (`false` does not start).
fn watched(input: &Value, paths: &Paths, fl: Flavour, n: &Names) -> (ActEnv, Spawns) {
    let mut act = ActEnv::new(paths.clone(), fl, zone(&input["zone"]));
    if let Some(at) = input.get("now").and_then(Value::as_str) {
        let at = DateTime::parse_from_rfc3339(at)
            .unwrap_or_else(|e| panic!("{at}: {e}"))
            .to_utc();
        act.now = Arc::new(move || at);
    }
    let config = input
        .get("configDir")
        .and_then(Value::as_str)
        .map(|c| n.expand(c, false));
    let starts = s(&input["spawn"]) != "false";
    let spawns = Spawns::default();
    let seen = spawns.clone();
    act.respawn = Respawn {
        ps: String::new(),
        env: Arc::new(move |name| config.clone().filter(|_| name == "CLAUDE_CONFIG_DIR")),
        culture: Arc::new(Culture::invariant),
        spawn: Arc::new(move |l, _before| {
            seen.lock().unwrap().push(l.exe.clone());
            if starts { Ok(()) } else { Err(String::new()) }
        }),
    };
    (act, spawns)
}

/// The queue folder's names, sorted ordinally, a folder with a "/" after.
fn queue_names(q: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(q)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                n + "/"
            } else {
                n
            }
        })
        .collect();
    names.sort_by(|a, b| ordinal(a, b));
    names
}

/// jobs.log cut at each line break, each stamp taken off.
fn log_lines(p: &Paths) -> Vec<String> {
    let Ok(t) = fs::read_to_string(p.log_dir().join("jobs.log")) else {
        return Vec::new();
    };
    let mut parts: Vec<&str> = t.split('\n').collect();
    if parts.last() == Some(&"") {
        parts.pop();
    }
    parts.into_iter().map(|l| unstamp(l).to_string()).collect()
}

/// Invoke-NvJobrowWatched: what a continue or a request answered, and what
/// the watcher seam saw.
fn watched_case(input: &Value, paths: &Paths, fl: Flavour, n: &Names) -> Value {
    let q = paths.queue_dir();
    if let Some(jobs) = input.get("jobs") {
        fs::create_dir_all(&q).expect("the queue");
        for f in jobs.as_array().into_iter().flatten() {
            fs::write(q.join(s(&f["name"])), s(&f["text"]).as_bytes()).expect("a job");
        }
    }
    if let Some(h) = input.get("heldTitles").and_then(Value::as_str) {
        fs::write(paths.held_titles(), h.as_bytes()).expect("held-titles.json");
    }
    if let Some(w) = input.get("wakeBefore").and_then(Value::as_str) {
        fs::write(paths.wake(), w.as_bytes()).expect("an older wake");
    }
    let (act, spawns) = watched(input, paths, fl, n);
    let mut res = json!({});
    // a watcher holds the lock, and a loader is there to start one from
    let mut held = None;
    if s(&input["kind"]) == "request" {
        fs::write(Path::new(&paths.root).join(LOADER), "# the loader\n").expect("the loader");
        if flag(input, "alive") {
            held = Some(fsx::try_lock(&paths.lock()).expect("the lock"));
        }
        let r = request_watcher(&act, s(&input["wake"])).expect("the wake is written");
        res["alive"] = json!(r.alive);
        res["spawned"] = json!(r.spawned);
    } else {
        let items: Vec<CutOff> = input["items"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|i| cut_off(i, n))
            .collect();
        let e = env(
            fl,
            act.zone,
            Path::new(&paths.data).join("claude").as_path(),
        );
        let r = continue_chats(&act, &e, &items);
        res["queued"] = Value::Array(
            r.queued
                .iter()
                .map(|j| {
                    json!({
                        "seq": j["seq"].as_i64().unwrap_or(0), "kind": s(&j["kind"]),
                        "rule": text_or_null(j, "rule"), "title": s(&j["title"]),
                        "sessionId": s(&j["sessionId"]),
                        "cwd": text_or_null(j, "cwd").as_str().map_or(Value::Null, |t| json!(n.back(t))),
                        "home": text_or_null(j, "home").as_str().map_or(Value::Null, |t| json!(n.back(t))),
                        "modeAtQueue": text_or_null(j, "modeAtQueue"),
                        "model": text_or_null(j, "model"),
                        "restartUuid": text_or_null(j, "restartUuid"),
                        "promptFile": s(&j["promptFile"]),
                        "prompt": fs::read_to_string(q.join(s(&j["promptFile"]))).expect("the prompt file"),
                    })
                })
                .collect(),
        );
        res["had"] = json!(r.had);
        res["fails"] = json!(r.fails);
        res["queue"] = json!(queue_names(&q));
        res["log"] = json!(log_lines(paths));
    }
    drop(held);
    let wake = fs::read_to_string(paths.wake())
        .ok()
        .map(|t| t.trim_end_matches(['\r', '\n']).to_string());
    res["watcher"] = json!({"spawns": *spawns.lock().unwrap(), "wake": wake});
    res
}

fn answer(case: &common::Case, fl: Flavour, number: usize) -> Value {
    let input = &case.input;
    if s(&input["kind"]) == "restart" {
        return restart_case(input);
    }
    let root = fresh_dir(number, fl);
    let data = root.join("data");
    let home = data.join("claude");
    let projects = home.join("projects");
    fs::create_dir_all(&projects).expect("projects");
    let n = Names::new(&data, fl);
    for d in input["mkdirs"].as_array().into_iter().flatten() {
        fs::create_dir_all(n.expand(&format!("{{D}}\\{}", s(d)), false)).expect("a folder");
    }
    if let Some(ix) = input.get("index") {
        let mut bytes = Vec::new();
        if flag(ix, "bom") {
            bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        bytes.extend_from_slice(n.expand(s(&ix["text"]), false).as_bytes());
        fs::write(data.join("chat-index.csv"), bytes).expect("the index");
    }
    let paths = Paths::new(&root.to_string_lossy());
    let e = env(fl, zone(&input["zone"]), &home);
    match s(&input["kind"]) {
        "index" => index_case(&paths, &e, &n),
        "row" => row_case(input, &paths, &projects, &e, &n, input.get("files")),
        "info" => info_case(input, &projects, &data, &e, &n),
        "codexinfo" => codex_case(case, fl, &projects, &data, &e, &n),
        "continue" | "request" => {
            if let Some(f) = input.get("files") {
                write_files(&projects, f, &n);
            }
            watched_case(input, &paths, fl, &n)
        }
        k => panic!("'{}': no kind {k}", case.name),
    }
}

#[test]
fn the_row_a_job_is_made_from_reads_as_powershell_does() {
    let mut report = common::Report::new("overlay-jobrow.json");
    for (number, case) in common::load("overlay-jobrow").iter().enumerate() {
        for fl in case.flavours() {
            // Rust starts no PowerShell watcher: where the step did, nothing
            // is started here, the loader of these cases naming no version
            let case = case.edited(&|v| {
                if v["watcher"]["spawns"] == json!(["ps"]) {
                    v["watcher"]["spawns"] = json!([]);
                    v["spawned"] = json!(false);
                }
            });
            report.check(&case, fl, &answer(&case, fl, number));
        }
    }
    report.finish();
}
