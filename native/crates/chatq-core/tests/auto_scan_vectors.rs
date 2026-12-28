//! native/vectors/auto-scan.json (tests/vectors/auto-scan.ps1): the watcher's
//! own auto-continue scan ([chatq_core::autoscan::watch_scan]) against
//! Invoke-ChatqWatchAutoScan, under both flavours: over a data folder the
//! case's input makes (config, state, transcripts, queue, markers, registry),
//! the clock pinned at the case's `now`, one or more passes with the same
//! cut-off cache and said-set.
//!
//! A racer, a marker another scan makes between this one's read of data/auto
//! and its exclusive create, is made where the generator makes it, just before
//! that create ([chatq_core::autoscan::AutoEnv::racer]). A registry entry the
//! case says is `alive: false` is the generator's alive seam saying no
//! ([chatq_core::autoscan::AutoEnv::alive]).

mod common;

use chatq_core::autoscan::{AutoEnv, CutEntry, Said, watch_scan};
use chatq_core::live::transcript::slug_in;
use chatq_core::live::types::CiMap;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Zone};
use chrono::{DateTime, FixedOffset};
use common::{Report, SEP, load, swap_seps, vector_paths};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn zone(z: &Value) -> Zone {
    let m = z["utcOffsetMinutes"].as_i64().expect("minutes") as i32;
    Zone::Fixed(FixedOffset::east_opt(m * 60).expect("an offset"))
}

fn instant(at: &str) -> DateTime<chrono::Utc> {
    DateTime::parse_from_rfc3339(at)
        .unwrap_or_else(|e| panic!("{at}: {e}"))
        .to_utc()
}

fn system_time(at: &str) -> SystemTime {
    let ms = instant(at).timestamp_millis();
    if ms >= 0 {
        UNIX_EPOCH + Duration::from_millis(ms as u64)
    } else {
        UNIX_EPOCH - Duration::from_millis((-ms) as u64)
    }
}

/// A case's data folder and what stands for its parts in the vector: {D} (the
/// drive letter upper case), {d} (lower) and {G}, the slug of {D}\proj.
struct Names {
    up: String,
    low: String,
    slug: String,
}

impl Names {
    fn new(data: &Path, fl: Flavour) -> Names {
        let raw = data.to_string_lossy().replace(['\\', '/'], SEP);
        // the first letter: a drive's on Windows; elsewhere {D} is the root
        // as it is and {d} has that letter's case turned
        let at = raw.find(|c: char| c.is_ascii_alphabetic()).expect("a path");
        let (head, tail) = raw.split_at(at);
        let first = tail.chars().next().expect("a letter");
        let with = |c: char| format!("{head}{c}{}", &tail[1..]);
        let up = if cfg!(windows) {
            with(first.to_ascii_uppercase())
        } else {
            raw.clone()
        };
        let low = if cfg!(windows) || first.is_ascii_uppercase() {
            with(first.to_ascii_lowercase())
        } else {
            with(first.to_ascii_uppercase())
        };
        let slug = slug_in(&format!("{up}{SEP}proj"), fl);
        Names { up, low, slug }
    }

    /// Expand-NvScnText; `json` doubles the backslashes, as a line of a
    /// transcript, a queue file or a marker holds them.
    fn expand(&self, t: &str, json: bool) -> String {
        let (up, low) = if json {
            (
                self.up.replace('\\', "\\\\"),
                self.low.replace('\\', "\\\\"),
            )
        } else {
            (self.up.clone(), self.low.clone())
        };
        let mut t = t.to_string();
        if !cfg!(windows) {
            t = swap_seps(&t, if json { r"\\" } else { r"\" }, "/");
        }
        t.replace("{D}", &up)
            .replace("{d}", &low)
            .replace("{G}", &self.slug)
    }

    /// Convert-NvScnBack
    fn back(&self, t: &str) -> String {
        vector_paths(
            t.replace(&self.up, "{D}")
                .replace(&self.low, "{d}")
                .replace(&self.slug, "{G}"),
        )
    }

    /// ConvertTo-NvScnNorm: a value read back, its paths made {D}.
    fn norm(&self, v: &Value) -> Value {
        match v {
            Value::String(t) => json!(self.back(t)),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.norm(x)).collect()),
            Value::Object(m) => {
                Value::Object(m.iter().map(|(k, x)| (k.clone(), self.norm(x))).collect())
            }
            x => x.clone(),
        }
    }
}

fn fresh_dir(n: usize, fl: Flavour) -> PathBuf {
    // by number: the transcripts' folder is named by the whole of this path;
    // the drive letter upper case, as the generator's folder has it, whatever
    // case cargo was started by
    let base = env!("CARGO_TARGET_TMPDIR");
    let mut at = base.chars();
    let first = at.next().expect("a path").to_ascii_uppercase();
    let d = PathBuf::from(format!("{first}{}", at.as_str()))
        .join("auto-scan")
        .join(format!("{}-{n}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).expect("clear the case's folder");
    }
    fs::create_dir_all(&d).expect("the case's folder");
    d
}

fn put(p: &Path, bytes: &[u8], mtime: Option<&str>) {
    fs::create_dir_all(p.parent().expect("a folder")).expect("a folder");
    fs::write(p, bytes).expect("a file");
    if let Some(m) = mtime {
        fs::OpenOptions::new()
            .write(true)
            .open(p)
            .expect("the file")
            .set_modified(system_time(m))
            .expect("set the write time");
    }
}

/// Set-NvScnFiles
fn make(inp: &Value, data: &Path, n: &Names) {
    let home = data.join("claude");
    fs::create_dir_all(home.join("projects")).expect("projects");
    // one folder is a string, as PowerShell's ConvertTo-Json writes a list of one
    match &inp["mkdirs"] {
        Value::String(d) => fs::create_dir_all(data.join(d)).expect("a folder"),
        Value::Array(a) => {
            for d in a {
                fs::create_dir_all(data.join(s(d))).expect("a folder");
            }
        }
        _ => {}
    }
    for (k, name) in [
        ("config", "config.json"),
        ("autoState", "auto-continue.json"),
    ] {
        if let Some(t) = inp.get(k).and_then(Value::as_str) {
            put(&data.join(name), t.as_bytes(), None);
        }
    }
    for f in inp["files"].as_array().into_iter().flatten() {
        let p = home
            .join("projects")
            .join(n.expand(s(&f["dir"]), false))
            .join(format!("{}.jsonl", s(&f["id"])));
        let lines: Vec<String> = f["lines"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| n.expand(s(l), true))
            .collect();
        put(
            &p,
            (lines.join("\n") + "\n").as_bytes(),
            Some(s(&f["mtime"])),
        );
    }
    for f in inp["queue"].as_array().into_iter().flatten() {
        put(
            &data.join("queue").join(s(&f["name"])),
            n.expand(s(&f["text"]), true).as_bytes(),
            None,
        );
    }
    for f in inp["markers"].as_array().into_iter().flatten() {
        put(
            &data.join("auto").join(s(&f["name"])),
            n.expand(s(&f["text"]), true).as_bytes(),
            Some(s(&f["mtime"])),
        );
    }
    let started = instant("2026-10-19T01:00:00Z").timestamp_millis();
    for f in inp["sessions"].as_array().into_iter().flatten() {
        let pid = f["pid"].as_i64().expect("a pid");
        let o = json!({
            "pid": pid, "sessionId": s(&f["sessionId"]), "cwd": data.join("proj").to_string_lossy(),
            "status": s(&f["status"]), "kind": s(&f["kind"]), "entrypoint": s(&f["entrypoint"]),
            "startedAt": started,
        });
        put(
            &home.join("sessions").join(format!("{pid}.json")),
            o.to_string().as_bytes(),
            None,
        );
    }
}

/// Names of a folder's files, sorted ordinally (UTF-16).
fn names(d: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    v
}

fn text_of(p: &Path) -> String {
    String::from_utf8_lossy(&fs::read(p).expect("a file")).into_owned()
}

/// Read-NvScnJsonOrText: a file's JSON, its paths made {D}; its text where it
/// is none (a marker caught mid-write; one that is empty is kept as it is).
fn json_or_text(p: &Path, n: &Names) -> Value {
    let t = text_of(p);
    if t.trim().is_empty() {
        return json!(t);
    }
    match serde_json::from_str::<Value>(t.trim_start_matches('\u{FEFF}')) {
        Ok(v) => n.norm(&v),
        Err(_) => json!(n.back(&t)),
    }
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

fn run(case: &common::Case, i: usize, fl: Flavour, rep: &mut Report) {
    let inp = &case.input;
    let root = fresh_dir(i, fl);
    let paths = Paths::new(&root.to_string_lossy());
    let data = PathBuf::from(&paths.data);
    let n = Names::new(&data, fl);
    make(inp, &data, &n);

    let now = instant(s(&inp["now"]));
    let home = data.join("claude");
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = lines.clone();
    let mut act = AutoEnv::new(
        paths.clone(),
        fl,
        zone(&inp["zone"]),
        home.clone(),
        home.clone(),
        Arc::new(move |t: &str| sink.lock().expect("a lock").push(t.to_string())),
    );
    act.now = Arc::new(move || now);
    // the generator sets CLAUDE_CONFIG_DIR to the claude home
    act.config_dir = Some(home.to_string_lossy().into_owned());
    act.procs = Arc::new(|| Some(Vec::new()));
    let dead: Vec<i64> = inp["sessions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["alive"] == json!(false))
        .filter_map(|f| f["pid"].as_i64())
        .collect();
    act.alive = Some(Arc::new(move |e| !dead.contains(&i64::from(e.pid))));
    // the generator's New-ChatqAutoMarker: a racer's marker is made when its
    // name is the key's, and not before another has
    let racers: Vec<(String, Vec<u8>)> = inp["racers"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            (
                s(&f["name"]).to_string(),
                n.expand(s(&f["text"]), true).into_bytes(),
            )
        })
        .collect();
    act.racer = Arc::new(move |dir, key| {
        for (name, text) in &racers {
            if *name == format!("{key}.json") && !dir.join(name).exists() {
                put(&dir.join(name), text, None);
            }
        }
    });

    let mut cache: CiMap<CutEntry> = CiMap::new();
    let said = Said::default();
    let passes = inp["passes"].as_u64().unwrap_or(1);
    let counts: Vec<usize> = (0..passes)
        .map(|_| watch_scan(&act, &mut cache, &said))
        .collect();

    let queue = paths.queue_dir();
    let mut jobs = Map::new();
    for name in names(&queue) {
        if name.ends_with(".json") {
            jobs.insert(name.clone(), json_or_text(&queue.join(&name), &n));
        }
    }
    let auto = data.join("auto");
    let mut markers = Map::new();
    for name in names(&auto) {
        markers.insert(name.clone(), json_or_text(&auto.join(&name), &n));
    }
    let state = fs::read(paths.auto_state()).ok().map(|b| {
        let v: Value = serde_json::from_slice(&b).expect("auto-continue.json");
        json!({
            "since": v.get("since").filter(|x| !x.is_null()).map(|x| x.to_string().trim_matches('"').to_string()),
            "told": v["told"] == json!(true),
        })
    });
    let jobs_log: Vec<Value> = fs::read(paths.log_dir().join("jobs.log"))
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .into_iter()
        .flat_map(|t| t.split('\n').map(str::to_string).collect::<Vec<_>>())
        .filter(|l| !l.is_empty())
        .map(|l| json!(n.back(unstamp(&l))))
        .collect();
    let log: Vec<Value> = lines
        .lock()
        .expect("a lock")
        .iter()
        .map(|t| json!(n.back(t)))
        .collect();
    let got = json!({
        "counts": counts,
        "log": log,
        "autoState": state,
        "jobs": jobs,
        "jobsLog": jobs_log,
        "markers": markers,
    });
    rep.check(case, fl, &got);
}

#[test]
fn auto_scan_matches_powershell() {
    let mut rep = Report::new("auto-scan");
    for (i, case) in load("auto-scan").iter().enumerate() {
        for fl in case.flavours() {
            run(case, i, fl, &mut rep);
        }
    }
    rep.finish();
}
