//! native/vectors/overlay-lookqueue-step.json (tests/vectors/
//! overlay-lookqueue-step.ps1): the look-queue step as the host runs it
//! itself ([chatq_overlay_collect::lookstep::look_queue]) against
//! Invoke-ChatOverlayLookQueue, under both flavours: the crash continue, the
//! auto scan and the balloon for the first continue it queued, over a data
//! folder the case's input makes (config, state, transcripts, queue, markers,
//! registry), the clock pinned at the case's `now`.
//!
//! A racer, a marker another scan makes between this one's read of data/auto
//! and its exclusive create, is made where the generator makes it, in the
//! call, just before that create ([chatq_overlay_collect::actions::ActEnv::racer]):
//! the exclusive create is the one that finds the name taken.
//!
//! What the generator keeps that the step does not hand back is read from the
//! folder: `autoQueued` is the jobs the call made for auto-continue, in
//! queue order; `saved` the markers the crash continue made (where the step
//! marks a cut-off answered in its ask state).

mod common;

use chatq_core::culture::Culture;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::actions::{ActEnv, Out};
use chatq_overlay_collect::lookstep::look_queue;
use chatq_overlay_collect::text::slug_in;
use chatq_overlay_collect::types::Env;
use chrono::{DateTime, FixedOffset};
use common::{Report, load};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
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
        let raw = data.to_string_lossy().replace('/', "\\");
        let mut it = raw.chars();
        let first = it.next().expect("a path");
        let rest: String = it.collect();
        let up = format!("{}{rest}", first.to_ascii_uppercase());
        let low = format!("{}{rest}", first.to_ascii_lowercase());
        let slug = slug_in(&format!("{up}\\proj"), fl);
        Names { up, low, slug }
    }

    /// Expand-NvLookText; `json` doubles the backslashes, as a line of a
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
        t.replace("{D}", &up)
            .replace("{d}", &low)
            .replace("{G}", &self.slug)
    }

    /// Convert-NvLookBack
    fn back(&self, t: &str) -> String {
        t.replace(&self.up, "{D}")
            .replace(&self.low, "{d}")
            .replace(&self.slug, "{G}")
    }

    /// ConvertTo-NvLookNorm: a value read back, its paths made {D}.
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
        .join("lookqueue-step")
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

/// Set-NvLookFiles
fn make(inp: &Value, data: &Path, n: &Names) {
    let home = data.join("claude");
    fs::create_dir_all(home.join("projects")).expect("projects");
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
            "status": "idle", "kind": s(&f["kind"]), "entrypoint": s(&f["entrypoint"]), "startedAt": started,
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

/// Read-NvLookJsonOrText: a file's JSON, its paths made {D}; its text where
/// it is none (a marker caught mid-write; one that is empty is kept as it is).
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
    let mut act = ActEnv::new(paths.clone(), fl, zone(&inp["zone"]));
    act.now = Arc::new(move || now);
    // the generator's New-ChatqAutoMarker: a racer's marker is made when its name is the key's,
    // and not before another has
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
    // the stub host has no CLAUDE_CONFIG_DIR of its own beyond the claude home
    let home = data.join("claude");
    act.respawn.env = Arc::new({
        let h = home.to_string_lossy().into_owned();
        move |name| (name == "CLAUDE_CONFIG_DIR").then(|| h.clone())
    });
    let env = Env {
        fl,
        zone: act.zone,
        culture: Culture::invariant(),
        claude_home: home.clone(),
        codex_home: home.join("codex"),
        copilot_home: home.join("copilot"),
        user_home: home.clone(),
    };

    let args: Value =
        serde_json::from_str(&n.expand(&inp["args"].to_string(), true)).expect("the args");
    let queue = paths.queue_dir();
    let auto = data.join("auto");
    let before_queue = names(&queue);
    let before_auto: Vec<String> = names(&auto);

    let wake: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let throws = s(&inp["watcher"]) == "throw";
    let watcher = |w: &str| -> Result<(), String> {
        wake.borrow_mut().push(w.to_string());
        if throws { Err("boom".into()) } else { Ok(()) }
    };
    let log: RefCell<Vec<(String, bool)>> = RefCell::new(Vec::new());
    let mut always = |t: String| log.borrow_mut().push((t, true));
    let mut quiet = |t: String| log.borrow_mut().push((t, false));
    let a = match look_queue(
        &act,
        &env,
        &args,
        &watcher,
        &mut Out {
            always: &mut always,
            quiet: &mut quiet,
        },
    ) {
        Ok(a) => a,
        Err(e) => {
            rep.fail(case, fl, format!("an error: {e}"));
            return;
        }
    };

    let mut jobs = Map::new();
    let mut prompts = Map::new();
    let mut queued: Vec<(i64, Value)> = Vec::new();
    for name in names(&queue) {
        let p = queue.join(&name);
        if name.ends_with(".json") {
            let v = json_or_text(&p, &n);
            if !before_queue.contains(&name) && v["auto"] == json!(true) {
                queued.push((
                    v["seq"].as_i64().unwrap_or(0),
                    json!({"seq": v["seq"], "id": v["id"], "title": v["title"]}),
                ));
            }
            jobs.insert(name, v);
        } else {
            prompts.insert(name, json!(text_of(&p)));
        }
    }
    queued.sort_by_key(|(q, _)| *q);

    let mut markers = Map::new();
    let mut saved: Vec<String> = Vec::new();
    for name in names(&auto) {
        let v = json_or_text(&auto.join(&name), &n);
        if let Some(key) = name.strip_suffix(".json")
            && !before_auto.contains(&name)
            && v["source"] == json!("crash")
        {
            saved.push(key.to_string());
        }
        markers.insert(name, v);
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

    let say: Vec<Value> = a
        .say
        .iter()
        .filter(|m| s(&m["kind"]) == "balloon")
        .map(|m| json!({"text": s(&m["text"]), "ms": m["ms"]}))
        .collect();
    let got = json!({
        "result": {
            "queued": a.request["queued"] == json!(true),
            "crash": a.request["crash"],
            "auto": a.request["auto"],
        },
        "log": log.borrow().iter().map(|(t, a)| json!({"text": t, "always": a})).collect::<Vec<_>>(),
        "watcher": wake.borrow().clone(),
        "balloons": say,
        "autoQueued": queued.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
        "saved": saved,
        "autoState": state,
        "jobs": jobs,
        "prompts": prompts,
        "jobsLog": jobs_log,
        "markers": markers,
    });
    rep.check(case, fl, &got);
}

#[test]
fn overlay_lookqueue_step_matches_powershell() {
    let mut rep = Report::new("overlay-lookqueue-step");
    for (i, case) in load("overlay-lookqueue-step").iter().enumerate() {
        for fl in case.flavours() {
            run(case, i, fl, &mut rep);
        }
    }
    rep.finish();
}
