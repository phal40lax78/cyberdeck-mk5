//! native/vectors/overlay-ask-answer.json: the reset ask's continue as the host runs it
//! itself ([chatq_overlay_collect::lookstep::ask_go]) against the
//! `ask-answer` step of Invoke-ChatOverlayActStep, under both flavours: the
//! words and their balloon, the log, the watcher asked and watched, and the
//! jobs, prompts, jobs.log lines and data/auto markers left, over a data
//! folder the case's input makes (config, state, transcripts, queue,
//! markers). The clock starts at the case's `now` and only the watcher wait's
//! naps move it.
//!
//! `watcher` is the machine's watcher, as the generator plays it: `up` holds
//! data/watcher.lock from the start; `started` takes it when asked;
//! `restarted` was alive when asked and is gone, the one started again takes
//! it; `failed` never takes it; `lost` was alive, gone, and the one started
//! again never comes.

mod common;

use chatq_core::culture::Culture;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::actions::{ActEnv, Out};
use chatq_overlay_collect::jobrow::Requested;
use chatq_overlay_collect::lookstep::ask_go;
use chatq_overlay_collect::respawn::Respawn;
use chatq_overlay_collect::text::slug_in;
use chatq_overlay_collect::types::Env;
use chrono::{DateTime, FixedOffset};
use common::{Report, load};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::fs::{self, File};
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
        let (up, low) = common::two_cases(&common::native(&data.to_string_lossy()));
        let slug = slug_in(&format!("{up}{}proj", common::SEP), fl);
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
        common::native_template(t, json)
            .replace("{D}", &up)
            .replace("{d}", &low)
            .replace("{G}", &self.slug)
    }

    /// Convert-NvLookBack
    fn back(&self, t: &str) -> String {
        common::vector_paths(
            t.replace(&self.up, "{D}")
                .replace(&self.low, "{d}")
                .replace(&self.slug, "{G}"),
        )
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
        .join("ask-answer-step")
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
    for (k, name) in [("config", "config.json"), ("state", "state.json")] {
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

/// `@($A.keys)`: a list, one key, or none.
fn keys(v: &Value) -> Vec<String> {
    match v {
        Value::Null => Vec::new(),
        Value::Array(a) => a.iter().map(|k| s(k).to_string()).collect(),
        k => vec![s(k).to_string()],
    }
}

fn run(case: &common::Case, i: usize, fl: Flavour, rep: &mut Report) {
    let inp = &case.input;
    let root = fresh_dir(i, fl);
    // the loader and the chatqd a watcher started again is launched from
    common::chatqd(&root, instant(s(&inp["now"])));
    let paths = Paths::new(&root.to_string_lossy());
    let data = PathBuf::from(&paths.data);
    let n = Names::new(&data, fl);
    make(inp, &data, &n);

    let mode = inp["watcher"].as_str().unwrap_or("up").to_string();
    let lock = paths.lock();
    let held: Arc<Mutex<Option<File>>> = Arc::default();
    let take = {
        let (lock, held) = (lock.clone(), held.clone());
        move || {
            *held.lock().expect("the lock") =
                Some(chatq_core::fsx::try_lock(&lock).expect("the watcher's lock"));
        }
    };
    if mode == "up" {
        take();
    }

    let clock = Arc::new(Mutex::new(instant(s(&inp["now"]))));
    let mut act = ActEnv::new(paths.clone(), fl, zone(&inp["zone"]));
    let at = clock.clone();
    act.now = Arc::new(move || *at.lock().expect("the clock"));
    act.nap = Arc::new(move |d| {
        *clock.lock().expect("the clock") += chrono::Duration::from_std(d).expect("a wait");
    });
    // the stub host has no CLAUDE_CONFIG_DIR of its own beyond the claude home
    let home = data.join("claude");
    let restarts: Arc<Mutex<i64>> = Arc::default();
    act.respawn = Respawn {
        ps: "pwsh".into(),
        env: Arc::new({
            let h = home.to_string_lossy().into_owned();
            move |name| (name == "CLAUDE_CONFIG_DIR").then(|| h.clone())
        }),
        culture: Arc::new(Culture::invariant),
        spawn: Arc::new({
            let (restarts, mode, take) = (restarts.clone(), mode.clone(), take.clone());
            move |_, _| {
                *restarts.lock().expect("the count") += 1;
                if mode == "restarted" {
                    take();
                }
                Ok(())
            }
        }),
    };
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
    let wake: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let watcher = |w: &str| -> Result<Requested, String> {
        wake.borrow_mut().push(w.to_string());
        if mode == "started" {
            take();
        }
        let alive = ["up", "restarted", "lost"].contains(&mode.as_str());
        Ok(Requested {
            alive,
            spawned: !alive,
        })
    };
    let log: RefCell<Vec<(String, bool)>> = RefCell::new(Vec::new());
    let mut always = |t: String| log.borrow_mut().push((t, true));
    let mut quiet = |t: String| log.borrow_mut().push((t, false));
    let a = ask_go(
        &act,
        &env,
        &keys(&args["keys"]),
        s(&args["source"]),
        &args["ask"],
        &watcher,
        &mut Out {
            always: &mut always,
            quiet: &mut quiet,
        },
    );
    *held.lock().expect("the lock") = None;

    let queue = paths.queue_dir();
    let mut jobs = Map::new();
    let mut prompts = Map::new();
    for name in names(&queue) {
        let p = queue.join(&name);
        if name.ends_with(".json") {
            jobs.insert(name, json_or_text(&p, &n));
        } else {
            prompts.insert(name, json!(text_of(&p)));
        }
    }
    let auto = data.join("auto");
    let mut markers = Map::new();
    for name in names(&auto) {
        let v = json_or_text(&auto.join(&name), &n);
        markers.insert(name, v);
    }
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
        .map(|m| n.norm(&Value::Object(m.clone())))
        .collect();
    let got = json!({
        "result": { "done": a.done, "say": say, "request": a.request },
        "log": log.borrow().iter().map(|(t, a)| json!({"text": n.back(t), "always": a})).collect::<Vec<_>>(),
        "watcher": wake.borrow().clone(),
        "restarts": *restarts.lock().expect("the count"),
        "jobs": jobs,
        "prompts": prompts,
        "jobsLog": jobs_log,
        "markers": markers,
    });
    // the balloon of a watcher that did not start names chatqd.log, where
    // the step's points at the PowerShell watcher
    rep.check(&case.edited(&reworded), fl, &got);
}

fn reworded(v: &mut Value) {
    match v {
        Value::String(t) if t == "the watcher did not start - chatqrun -Foreground shows why" => {
            *t = "the watcher did not start - data/logs/chatqd.log may say why".into();
        }
        Value::Array(a) => a.iter_mut().for_each(reworded),
        Value::Object(m) => m.values_mut().for_each(reworded),
        _ => {}
    }
}

#[test]
fn overlay_ask_answer_step_matches_powershell() {
    let mut rep = Report::new("overlay-ask-answer");
    for (i, case) in load("overlay-ask-answer").iter().enumerate() {
        for fl in case.flavours() {
            run(case, i, fl, &mut rep);
        }
    }
    rep.finish();
}
