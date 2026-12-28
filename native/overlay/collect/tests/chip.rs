//! native/vectors/overlay-chip.json (tests/vectors/overlay-chip.ps1): the
//! chip's open as Show-ChatFresh `-Via chip` does it and
//! [chatq_overlay_collect::chip::show] runs it.
//!
//! A case's files are made under a folder of its own in CARGO_TARGET_TMPDIR,
//! which stands for the data folder, the Claude home at home/. Every registry
//! entry is alive, the clock is pinned, and the window and `code -n` answers
//! are the case's `exact` and `code`. An answer names a path as <D>/x, its
//! slashes forward, as the generator masks it.
//!
//! Every case must end in `Done(exit)` with the same masked request and log
//! line (cut at ` in `), and a `Judged` before it exactly when `code -n` was
//! run. An exit of 30 (no transcript) is answered here, with its log line.
//! Off Windows a case's folder has this system's separators.

mod common;

use chatq_core::time::Flavour;
use chatq_overlay_collect::chip::{ChipIn, ChipSeams, Step, show};
use chatq_overlay_collect::code::{CodeOutcome, CodeRun};
use chatq_overlay_collect::judge::{Lookup, Parent};
use chatq_overlay_collect::types::Entry;
use chrono::{DateTime, TimeZone, Utc};
use common::{Case, Report, load};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// The generator's pinned clock.
fn pinned() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 10, 15, 5, 0, 0).unwrap()
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("a string, not {v}"))
}

/// A case's folder, empty, and its name without a `\\?\` prefix.
fn fresh(i: usize) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-chip")
        .join(i.to_string());
    if d.exists() {
        fs::remove_dir_all(&d).unwrap();
    }
    fs::create_dir_all(&d).unwrap();
    let c = fs::canonicalize(&d).unwrap();
    PathBuf::from(c.to_string_lossy().trim_start_matches(r"\\?\"))
}

fn put(p: &Path, bytes: &[u8]) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

/// Set-NvChipFiles: what a case's input names, under `dir`.
fn make(inp: &Value, dir: &Path, cwd: &str) {
    let home = dir.join("home");
    fs::create_dir_all(home.join("projects")).unwrap();
    if inp["make"].as_bool() == Some(true) {
        fs::create_dir_all(cwd).unwrap();
    }
    if let Some(t) = inp.get("transcript").filter(|t| !t.is_null()) {
        let p = home
            .join("projects")
            .join("p")
            .join(format!("{}.jsonl", s(&t["file"])));
        put(&p, s(&t["text"]).as_bytes());
        let at = DateTime::parse_from_rfc3339(s(&t["mtime"])).unwrap();
        fs::File::options()
            .write(true)
            .open(&p)
            .unwrap()
            .set_modified(SystemTime::from(at))
            .unwrap();
    }
    for e in inp["registry"].as_array().into_iter().flatten() {
        let o = json!({
            "pid": e["pid"], "sessionId": e["sid"], "cwd": cwd, "status": e["status"],
            "kind": e["kind"], "entrypoint": e["entrypoint"], "startedAt": e["startedAt"],
        });
        put(
            &home.join("sessions").join(format!("{}.json", e["pid"])),
            o.to_string().as_bytes(),
        );
    }
    for j in inp["jobs"].as_array().into_iter().flatten() {
        let mut o = json!({
            "id": j["id"], "seq": j["seq"], "kind": "prompt", "state": j["state"],
            "sessionId": j["sessionId"], "createdAt": "2026-10-15T04:00:00.000Z",
        });
        for k in ["title", "home"] {
            if let Some(v) = j.get(k) {
                o[k] = v.clone();
            }
        }
        put(
            &dir.join("queue").join(format!("{}.json", s(&j["id"]))),
            o.to_string().as_bytes(),
        );
    }
    if let Some(t) = inp["runState"].as_str() {
        put(&dir.join("run-state"), t.as_bytes());
    }
    for (name, t) in inp["runStates"].as_object().into_iter().flatten() {
        put(&dir.join("run-states").join(name), s(t).as_bytes());
    }
}

/// `YYYY-MM-DDTHH:mm:ss.fffffff` and `Z` or an offset: an 'o' stamp.
fn is_stamp(t: &str) -> bool {
    let b = t.as_bytes();
    if b.len() != 28 && b.len() != 33 {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    digits(0..4)
        && b[4] == b'-'
        && digits(5..7)
        && b[7] == b'-'
        && digits(8..10)
        && b[10] == b'T'
        && digits(11..13)
        && b[13] == b':'
        && digits(14..16)
        && b[16] == b':'
        && digits(17..19)
        && b[19] == b'.'
        && digits(20..27)
        && (b.len() == 28 && b[27] == b'Z'
            || b.len() == 33
                && matches!(b[27], b'+' | b'-')
                && digits(28..30)
                && b[30] == b':'
                && digits(31..33))
}

fn is_guid(t: &str) -> bool {
    let p: Vec<&str> = t.split('-').collect();
    p.len() == 5
        && [8, 4, 4, 4, 12].iter().zip(&p).all(|(n, x)| {
            x.len() == *n
                && x.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

/// ConvertTo-NvChipNorm: every path made <D>/x, slashes forward (every string's).
fn norm(v: &Value, dir: &str) -> Value {
    match v {
        Value::String(t) => {
            let t = match t.get(..dir.len()) {
                Some(head) if head.eq_ignore_ascii_case(dir) => format!("<D>{}", &t[dir.len()..]),
                _ => t.clone(),
            };
            json!(t.replace('\\', "/"))
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| norm(x, dir)).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().map(|(k, x)| (k.clone(), norm(x, dir))).collect())
        }
        v => v.clone(),
    }
}

/// Get-NvChipRequest: data/open-request parsed and masked, or null.
fn request_of(dir: &Path, case: &Case) -> Value {
    let Ok(text) = fs::read_to_string(dir.join("open-request")) else {
        return Value::Null;
    };
    assert!(
        !text.starts_with('\u{FEFF}'),
        "{}: no BOM, JSON.parse takes none",
        case.name
    );
    let o: Map<String, Value> = serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("{}: open-request: {e}: {text}", case.name));
    let mut keys = Map::new();
    for (k, v) in &o {
        let v = match k.as_str() {
            "id" if is_guid(s(v)) => json!("<id>"),
            "at" if is_stamp(s(v)) => json!("<at>"),
            _ => v.clone(),
        };
        keys.insert(k.clone(), v);
    }
    keys.insert("<order>".into(), json!(o.keys().collect::<Vec<_>>()));
    norm(&Value::Object(keys), &dir.to_string_lossy())
}

/// Get-NvChipLog: watcher.log's lines without their stamp, a `show (chip)`
/// line cut at ` in `. The whole line is checked here to be ASCII and native.
fn log_of(dir: &Path, case: &Case) -> Value {
    let Ok(text) = fs::read_to_string(dir.join("logs").join("watcher.log")) else {
        return json!([]);
    };
    let lines: Vec<String> = text
        .split('\n')
        .filter(|l| !l.is_empty())
        .map(|l| {
            assert!(
                l.is_ascii(),
                "{}: a log line with non-ASCII: {l}",
                case.name
            );
            let t = l.split_once("  ").map_or(l, |(_, t)| t);
            if t.starts_with("show (chip) ") {
                assert!(t.contains(" ms (native"), "{}: not native: {t}", case.name);
                t.split_once(" in ").map_or(t, |(a, _)| a).to_string()
            } else {
                t.to_string()
            }
        })
        .collect();
    json!(lines)
}

fn seams(inp: &Value, calls: &Arc<Mutex<Vec<String>>>) -> ChipSeams {
    let parents = inp["parents"].clone();
    let lookup = move |e: &Entry| {
        let p = parents
            .get(e.pid.to_string())
            .filter(|p| !p.is_null())
            .map(|p| Parent {
                pid: p["pid"].as_u64().unwrap() as u32,
                name: s(&p["name"]).to_string(),
                start: p["start"].as_u64(),
            });
        Lookup {
            gone: false,
            child_start: None,
            parent: p,
        }
    };
    let (exact, mode) = (inp["exact"].as_bool().unwrap(), s(&inp["code"]).to_string());
    let calls = calls.clone();
    let code = move |folder: &str| {
        calls.lock().unwrap().push(folder.to_string());
        CodeRun {
            outcome: match mode.as_str() {
                "ok" => CodeOutcome::Ok,
                "no-code" => CodeOutcome::NoCode,
                "code-failed" => CodeOutcome::CodeFailed,
                m => panic!("a code answer '{m}'"),
            },
            slow: false,
        }
    };
    ChipSeams {
        procs: Arc::new(|| Some(Vec::new())),
        alive: Some(Arc::new(|_| true)),
        lookup: Some(Arc::new(lookup)),
        window_exact: Arc::new(move |_| exact),
        code: Arc::new(code),
        now: Arc::new(pinned),
        // the vectors are PowerShell's: it has no console to start
        console: None,
        terminal: None,
        answer_wait: Duration::ZERO,
        new_wait: Duration::ZERO,
        new_open_wait: Duration::ZERO,
    }
}

fn run(case: &Case, i: usize, rep: &mut Report) {
    let inp = &case.input;
    let dir = fresh(i);
    let dir_s = dir.to_string_lossy().into_owned();
    let cwd = common::native_template(s(&inp["cwd"]), false).replace("{D}", &dir_s);
    make(inp, &dir, &cwd);
    let calls = Arc::new(Mutex::new(Vec::new()));
    let i_n = ChipIn {
        sid: s(&inp["sid"]).to_string(),
        cwd,
        title: s(&inp["title"]).to_string(),
        config_dir: dir.join("home").to_string_lossy().into_owned(),
        data: dir.clone(),
        watch_job: String::new(),
        pids: Vec::new(),
    };
    let wrote = AtomicBool::new(false);
    let steps = Mutex::new(Vec::new());
    show(&i_n, &seams(inp, &calls), &wrote, &|st| {
        steps.lock().unwrap().push(st)
    });
    let steps = steps.into_inner().unwrap();
    let calls = calls.lock().unwrap().clone();
    let want = case.expect(Flavour::Desktop);
    let exit = want["exit"].as_i64().unwrap();

    let ran = !calls.is_empty();
    // Judged right before code -n, and only then, then the one Done
    let shape_ok = match steps.as_slice() {
        [Step::Done(c)] => !ran && *c == exit,
        [Step::Judged(_), Step::Done(c)] => ran && *c == exit && calls.len() == 1,
        _ => false,
    };
    if !shape_ok {
        rep.fail(
            case,
            Flavour::Desktop,
            format!(
                "steps {steps:?}, code -n run {} times, want exit {exit}",
                calls.len()
            ),
        );
        return;
    }
    let got = json!({
        "exit": exit,
        "request": request_of(&dir, case),
        "log": log_of(&dir, case),
        "code": calls.first().map_or(Value::Null, |c| norm(&json!(c), &dir_s)),
    });
    rep.check(case, Flavour::Desktop, &got);
    if case.same_for_both() {
        rep.check(case, Flavour::Core, &got);
    }
}

#[test]
fn overlay_chip_matches_powershell() {
    let mut rep = Report::new("overlay-chip");
    for (i, case) in load("overlay-chip").iter().enumerate() {
        run(case, i, &mut rep);
    }
    rep.finish();
}
