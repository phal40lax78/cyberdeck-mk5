//! native/vectors/overlay-consolejob.json (tests/vectors/overlay-consolejob.ps1):
//! a job button of the Slint console's details pane answered by the console
//! itself ([chatq_overlay_collect::consolejob::answer]) against
//! Invoke-ChatOverlayConsoleJob, under both flavours: the words, tone, done
//! and request of the answer, and the files and jobs.log lines it leaves,
//! over a data folder the case's input makes, the clock pinned at its `now`.
//!
//! A file in `hold` is open in this process with no sharing for the whole
//! call: data/watcher.lock held is a watcher alive. A case with `viaStep` is
//! one the console leaves to the step: the runner asserts the answer is none
//! and nothing was written, and compares nothing else.

mod common;

use chatq_core::fsx;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::actions::ActEnv;
use chatq_overlay_collect::consolejob::answer;
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn instant(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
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

/// A path of the case, under data/.
fn under(data: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(data.to_path_buf(), |p, n| p.join(n))
}

/// The case's starting data/.
fn make_state(data: &Path, input: &Value) {
    fs::create_dir_all(data).unwrap();
    for f in input["files"].as_array().into_iter().flatten() {
        let path = under(data, f["path"].as_str().unwrap());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let bytes = match f["hex"].as_str() {
            Some(h) => common::hex(h),
            None => f["text"].as_str().unwrap().as_bytes().to_vec(),
        };
        fs::write(&path, bytes).unwrap();
    }
}

/// Every file under data/ but logs/jobs.log and the locks, by path: a .json
/// read back as JSON (its text where it does not read, or in a `viaStep`
/// case), any other as text.
fn files(data: &Path, as_text: bool) -> BTreeMap<String, Value> {
    fn walk(data: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if path.is_dir() {
                walk(data, &path, out);
                continue;
            }
            let rel = path
                .strip_prefix(data)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel != "logs/jobs.log" && !rel.ends_with(".lock") {
                out.push(rel);
            }
        }
    }
    let mut rels = Vec::new();
    walk(data, data, &mut rels);
    rels.into_iter()
        .map(|rel| {
            let bytes = fs::read(under(data, &rel)).unwrap();
            // GetString, as the generator reads it back
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let v = if !as_text && rel.ends_with(".json") {
                serde_json::from_str(&text).unwrap_or_else(|_| json!(text))
            } else {
                json!(text)
            };
            (rel, v)
        })
        .collect()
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

fn run(case: &Case, root: &Path, fl: Flavour, report: &mut Report) {
    let input = &case.input;
    let _ = fs::remove_dir_all(root);
    let p = Paths::new(root.to_str().unwrap());
    let data = Path::new(&p.data);
    make_state(data, input);
    let via_step = input["viaStep"] == true;
    let before = files(data, via_step);

    let now = instant(input["now"].as_str().unwrap());
    let mut act = ActEnv::new(
        p.clone(),
        fl,
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
    );
    act.now = Arc::new(move || now);
    let held: Vec<_> = input["hold"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|h| fsx::try_lock(&under(data, h.as_str().unwrap())).unwrap())
        .collect();
    let got = answer(&act, &input["args"]);
    drop(held);

    let after = files(data, via_step);
    if via_step {
        if got.is_some() {
            report.fail(case, fl, format!("left to the step, but answered {got:?}"));
        } else if before != after {
            report.fail(case, fl, "left to the step, but wrote");
        } else {
            report.pass();
        }
        return;
    }
    let Some(a) = got else {
        report.fail(
            case,
            fl,
            "left to the step, which the vector does not expect",
        );
        return;
    };
    let files: Map<String, Value> = {
        let mut keys: Vec<_> = after.into_iter().collect();
        keys.sort_by(|a, b| ordinal(&a.0, &b.0));
        keys.into_iter().collect()
    };
    let got = json!({
        "answer": {
            "text": a.text,
            "tone": a.tone,
            "done": a.done,
            "request": a.request(),
        },
        "files": files,
        "log": log_lines(&p),
    });
    report.check(case, fl, &got);
}

#[test]
fn a_job_button_is_answered_as_powershell_answers_it() {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join("consolejob");
    let mut report = Report::new("overlay-consolejob.json");
    for (n, case) in common::load("overlay-consolejob").iter().enumerate() {
        for fl in case.flavours() {
            run(
                case,
                &base.join(format!("c{n}-{}", common::edition(fl))),
                fl,
                &mut report,
            );
        }
    }
    report.finish();
}

/// What the vector leaves out: a repeating job cancelled with no watcher is
/// marked failed as any job is, with no next copy (Add-ChatqRepeat makes
/// none of a cancelled one); with a watcher alive it is the watcher's to
/// stop.
#[test]
fn a_repeating_job_cancelled_has_no_next_copy() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("consolejob-every");
    let _ = fs::remove_dir_all(&root);
    let p = Paths::new(root.to_str().unwrap());
    let data = Path::new(&p.data);
    let id = "20261019-203015-0c0c";
    let job = json!({
        "v": 1, "id": id, "seq": 4, "state": "running", "title": "Nightly", "every": "1d",
        "promptFile": "#4 Nightly.md", "attempts": 1, "runnerPid": 4242,
        "history": [{ "at": "2026-10-19T11:00:00.1234567Z", "state": "queued", "why": "added" }],
    });
    fs::create_dir_all(data.join("queue")).unwrap();
    let file = data.join("queue").join(format!("{id}.json"));
    fs::write(&file, job.to_string()).unwrap();
    let args = json!({ "id": id, "act": "cancel", "value": "", "text": "" });
    let act = ActEnv::new(
        p.clone(),
        Flavour::Core,
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
    );

    let lock = fsx::try_lock(&p.lock()).unwrap();
    let a = answer(&act, &args).expect("the watcher is alive: it stops it");
    assert_eq!(a.text, "#4 cancelling - stopped within a few seconds");
    let cancel = data.join("queue").join(format!("{id}.cancel"));
    assert!(cancel.exists());
    fs::remove_file(&cancel).unwrap();
    drop(lock);

    assert!(answer(&act, &args).expect("no watcher: marked here").done);
    let kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(kept["state"], "failed");
    assert_eq!(kept.get("repeatNext"), None);
    let jobs = fs::read_dir(data.join("queue")).unwrap().flatten();
    let jobs = jobs.filter(|e| e.path().extension().is_some_and(|x| x == "json"));
    assert_eq!(jobs.count(), 1, "no copy queued");
}

/// A When write that fails is left to the step, which does it in PowerShell,
/// and overlay.log says why the console's own did not go.
#[cfg(windows)]
#[test]
fn a_failed_when_write_is_left_to_the_step_and_logged() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("consolejob-write");
    let _ = fs::remove_dir_all(&root);
    let p = Paths::new(root.to_str().unwrap());
    let data = Path::new(&p.data);
    let job = json!({"id": "j1", "seq": 1, "state": "queued", "history": [],
        "provider": "claude", "title": "chat 1"});
    let text = job.to_string();
    let input = json!({"files": [{"path": "queue/j1.json", "text": text}]});
    make_state(data, &input);
    let file = under(data, "queue/j1.json");
    let set_readonly = |on| {
        let mut perms = fs::metadata(&file).unwrap().permissions();
        perms.set_readonly(on);
        fs::set_permissions(&file, perms).unwrap();
    };
    set_readonly(true);
    let act = ActEnv::new(p.clone(), Flavour::Desktop, Zone::Local);
    let got = answer(&act, &json!({"id": "j1", "act": "now"}));
    set_readonly(false);
    assert_eq!(got, None, "the step answers");
    let log = fs::read_to_string(p.log_dir().join("overlay.log")).unwrap();
    assert!(log.contains("  console-job when #1: "), "{log}");
    assert!(log.ends_with(" - left to the step\n"), "{log}");
}
