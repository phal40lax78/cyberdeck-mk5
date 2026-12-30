//! native/vectors/overlay-consolejob-requeue.json:
//! the Requeue button of the
//! Slint console's details pane answered by the console itself
//! ([chatq_overlay_collect::consolejob::answer], act requeue) against
//! Invoke-ChatOverlayConsoleJob, under both flavours: the words, tone, done
//! and request of the answer, and the files and jobs.log lines it leaves,
//! over a data folder the case's input makes, the clock pinned at its `now`
//! and the zone at +9 (the generator's Korea Standard Time).
//!
//! `{D}` in the text of a .json file is the case's data/ path, JSON escaped,
//! and is put back for it in the files read back. A case with `viaStep` is
//! one the console leaves unanswered: the runner asserts the answer is none
//! and nothing was written, and compares nothing else. One of them differs on
//! purpose: a job with no history is given an empty one and requeued here,
//! where PowerShell had a step do it.

mod common;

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

/// The data/ path as the text of a JSON string holds it.
fn escaped(data: &Path) -> String {
    data.to_string_lossy().replace('\\', "\\\\")
}

/// The case's starting data/.
fn make_state(data: &Path, input: &Value) {
    fs::create_dir_all(data).unwrap();
    for f in input["files"].as_array().into_iter().flatten() {
        let rel = f["path"].as_str().unwrap();
        let path = under(data, rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let bytes = match f["hex"].as_str() {
            Some(h) => common::hex(h),
            None => {
                let t = f["text"].as_str().unwrap();
                if rel.ends_with(".json") {
                    t.replace("{D}", &escaped(data)).into_bytes()
                } else {
                    t.as_bytes().to_vec()
                }
            }
        };
        fs::write(&path, bytes).unwrap();
    }
}

/// Every file under data/ but logs/jobs.log and the locks, by path: a .json
/// read back as JSON with data/'s path put back as `{D}` (its text where it
/// does not read, or in a `viaStep` case), any other as text.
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
                serde_json::from_str(&text.replace(&escaped(data), "{D}"))
                    .unwrap_or_else(|_| json!(text))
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

/// A `viaStep` case's answer, whose .json files the vector holds as text.
fn parsed(want: &Value) -> Value {
    let mut want = want.clone();
    for (name, v) in want["files"].as_object_mut().unwrap() {
        if name.ends_with(".json")
            && let Some(j) = v.as_str().and_then(|t| serde_json::from_str(t).ok())
        {
            *v = j;
        }
    }
    want
}

fn run(case: &Case, root: &Path, fl: Flavour, report: &mut Report) {
    let input = &case.input;
    let _ = fs::remove_dir_all(root);
    let p = Paths::new(root.to_str().unwrap());
    let data = Path::new(&p.data);
    make_state(data, input);
    // once left to PowerShell, and answered here now
    let list = case.name == "step: a Codex chat whose payload is a list";
    let via_step = input["viaStep"] == true && !list;
    let before = files(data, via_step);

    let now = instant(input["now"].as_str().unwrap());
    let mut act = ActEnv::new(
        p.clone(),
        fl,
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
    );
    act.now = Arc::new(move || now);
    let got = answer(&act, &input["args"]);

    let after = files(data, via_step);
    if case.name == "step: a job with no history" {
        let answered = got.is_some_and(|a| a.done && a.text == "#4 queued again");
        // a viaStep case reads its files as text
        let text = after["queue/20261019-203015-0c0c.json"].as_str().unwrap();
        let job: Value = serde_json::from_str(text).unwrap();
        let want = json!({"id": "20261019-203015-0c0c", "seq": 4, "state": "queued", "title": "T",
            "history": [{"at": "2026-10-19T20:30:15.2500001Z", "state": "queued", "why": "requeued"}],
            "retryAs": "full", "autoContinue": false, "deferUntil": null, "deferredSince": null,
            "retryAt": null, "noProgress": 0, "netRetries": 0});
        let log = log_lines(&p);
        if answered
            && after.len() == before.len()
            && job == want
            && log == ["#4 queued - requeued \u{b7} T"]
        {
            report.pass();
        } else {
            report.fail(case, fl, format!("requeued as {job}, log {log:?}"));
        }
        return;
    }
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
    if list {
        let want = parsed(case.expect(fl));
        if common::same(&want, &got) {
            report.pass();
        } else {
            report.fail(case, fl, format!("want {want}, got {got}"));
        }
        return;
    }
    report.check(case, fl, &got);
}

#[test]
fn a_requeue_button_is_answered_as_powershell_answers_it() {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join("consolejob-requeue");
    let mut report = Report::new("overlay-consolejob-requeue.json");
    for (n, case) in common::load("overlay-consolejob-requeue")
        .iter()
        .enumerate()
    {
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
