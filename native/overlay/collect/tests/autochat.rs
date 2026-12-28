//! native/vectors/overlay-autochat.json (tests/vectors/overlay-autochat.ps1):
//! the console-auto step as the console runs it itself
//! ([chatq_overlay_collect::autochat::console_auto]) against
//! Invoke-ChatOverlayConsoleAuto, under both flavours: a chat's always, never
//! or default over a data folder the case's input makes (config.json, the
//! state file, the queue), the clock pinned at the case's `now`.
//!
//! `lock` is data/auto-continue.lock held by the host with no sharing, `hold`
//! a file of data/ it holds open, read-shared and not delete-shared, as the
//! generator opens them. A case with `step` is the step's, by
//! [chatq_overlay_collect::autochat::needs_step]: it is checked to be sent
//! there, not run; every other is checked not to be.

mod common;

use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::actions::ActEnv;
use chatq_overlay_collect::autochat::{console_auto, needs_step};
use chrono::{DateTime, FixedOffset};
use common::{Report, load};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn zone(z: &Value) -> Zone {
    let m = z["utcOffsetMinutes"].as_i64().expect("minutes") as i32;
    Zone::Fixed(FixedOffset::east_opt(m * 60).expect("an offset"))
}

fn fresh_dir(n: usize, fl: Flavour) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("autochat")
        .join(format!("{}-{n}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).expect("clear the case's folder");
    }
    fs::create_dir_all(&d).expect("the case's folder");
    d
}

fn put(p: &Path, bytes: &[u8]) {
    fs::create_dir_all(p.parent().expect("a folder")).expect("a folder");
    fs::write(p, bytes).expect("a file");
}

/// Set-NvAcFiles
fn make(inp: &Value, data: &Path) {
    if let Some(t) = inp.get("config") {
        put(&data.join("config.json"), s(t).as_bytes());
    }
    if let Some(t) = inp.get("state") {
        put(&data.join("auto-continue.json"), s(t).as_bytes());
    }
    if let Some(t) = inp.get("queueFile") {
        put(&data.join("queue"), s(t).as_bytes());
    }
    for f in inp["queue"].as_array().into_iter().flatten() {
        put(
            &data.join("queue").join(s(&f["name"])),
            s(&f["text"]).as_bytes(),
        );
    }
}

/// A file of data/ the host holds: `share` the sharing it allows (1 reads,
/// 0 nothing), opened for reading, or for both where it is the lock.
fn hold(p: &Path, share: u32, write: bool) -> fs::File {
    let mut o = fs::OpenOptions::new();
    o.read(true).write(write).create(write);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(share);
    }
    let f = o.open(p).expect("the held file");
    // no sharing at all is the lock, and the product's off Windows is flock:
    // take it, or nothing holds the product off
    #[cfg(unix)]
    if share == 0 {
        f.try_lock().expect("the lock");
    }
    f
}

/// Names of a folder's entries, sorted ordinally (UTF-16): its files only,
/// or with its folders too; none where it is no folder.
fn names(d: &Path, files_only: bool) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(d)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !files_only || e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    v
}

fn text_of(p: &Path) -> String {
    String::from_utf8_lossy(&fs::read(p).expect("a file")).into_owned()
}

/// Read-NvAcJsonOrText: a file's JSON; its text where it is none (one that is
/// empty is kept as it is).
fn json_or_text(p: &Path) -> Value {
    let t = text_of(p);
    if t.trim().is_empty() {
        return json!(t);
    }
    serde_json::from_str::<Value>(t.trim_start_matches('\u{FEFF}')).unwrap_or(json!(t))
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
    make(inp, &data);

    let now = DateTime::parse_from_rfc3339(s(&inp["now"]))
        .expect("a stamp")
        .to_utc();
    let mut act = ActEnv::new(paths.clone(), fl, zone(&inp["zone"]));
    act.now = Arc::new(move || now);
    let args = inp["args"].clone();

    // the host's choice, for the case that is the step's and for the rest
    let wants_step = needs_step(&act, s(&args["value"]));
    if inp["step"].as_bool().unwrap_or(false) != wants_step {
        rep.fail(
            case,
            fl,
            format!(
                "needs_step says {wants_step}, the case is {}",
                if wants_step { "native" } else { "the step's" }
            ),
        );
        return;
    }
    if wants_step {
        rep.pass();
        return;
    }

    let lock = inp
        .get("lock")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        .then(|| hold(&data.join("auto-continue.lock"), 0, true));
    let held = inp["hold"].as_str().map(|f| hold(&data.join(f), 1, false));
    let a = console_auto(&act, &args);
    drop((lock, held));

    let queue = paths.queue_dir();
    let mut jobs = Map::new();
    let mut prompts = Map::new();
    for name in names(&queue, true) {
        let p = queue.join(&name);
        if name.ends_with(".json") {
            jobs.insert(name, json_or_text(&p));
        } else {
            prompts.insert(name, json!(text_of(&p)));
        }
    }
    let jobs_log: Vec<Value> = fs::read(paths.log_dir().join("jobs.log"))
        .ok()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .into_iter()
        .flat_map(|t| t.split('\n').map(str::to_string).collect::<Vec<_>>())
        .filter(|l| !l.is_empty())
        .map(|l| json!(unstamp(&l)))
        .collect();
    let state = data.join("auto-continue.json");

    // a file that stays in use through the write's tries is said in the
    // operating system's words (see the generator)
    let say: Vec<Value> = a
        .say
        .iter()
        .map(|e| {
            let mut e = e.clone();
            let t = e.get("text").and_then(Value::as_str).unwrap_or("");
            if t.starts_with("auto-continue: ") && t.contains("being used by another process") {
                e.insert("text".into(), json!("auto-continue: <in use>"));
            }
            Value::Object(e)
        })
        .collect();
    let got = json!({
        "answer": { "done": a.done, "say": say, "request": a.request },
        "state": if state.is_file() { json_or_text(&state) } else { Value::Null },
        "data": names(&data, false),
        "queue": names(&queue, false),
        "jobs": jobs,
        "prompts": prompts,
        "jobsLog": jobs_log,
    });
    rep.check(case, fl, &got);
}

#[test]
fn overlay_autochat_matches_powershell() {
    let mut rep = Report::new("overlay-autochat");
    for (i, case) in load("overlay-autochat").iter().enumerate() {
        // a file held open stops a write or a delete on Windows alone
        if cfg!(not(windows)) && case.input["hold"].is_string() {
            continue;
        }
        for fl in case.flavours() {
            run(case, i, fl, &mut rep);
        }
    }
    rep.finish();
}
