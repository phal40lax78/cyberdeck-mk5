//! native/vectors/jobs-update.json: what [jobs::update_job] and
//! [jobedit]'s First, Cancel and prompt Save do to a data/ folder, as
//! Save-ChatqJob -Existing, Set-ChatqJobFirst, Stop-ChatqJobRun and
//! Invoke-ChatOverlayConsoleJob's `save` do under each PowerShell. A file in
//! `hold` is open in this process with no sharing for the whole call:
//! data/watcher.lock held is a watcher alive, asked as
//! Test-ChatqWatcherAlive asks ([fsx::lock_held]).

mod common;

use chatq_core::fsx;
use chatq_core::jobedit::{self, Prompted, Stopped};
use chatq_core::jobs::{self, Updated};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn instant(s: &str) -> Instant {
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

/// Every file under `dir` but logs/jobs.log and the locks, by path from
/// data/: a .json read back as JSON, its text where it does not read, any
/// other as text.
fn files(data: &Path) -> BTreeMap<String, Value> {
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
            let v = if rel.ends_with(".json") {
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

/// What the case's op came to: its result word.
fn op(p: &Paths, input: &Value, fl: Flavour, now: Instant) -> &'static str {
    let id = input["id"].as_str().unwrap();
    let data = Path::new(&p.data);
    let zone = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
    // Find-ChatqJob -Exact
    let all = jobs::get_jobs(&p.queue_dir(), fl, zone);
    let found = jobs::find_exact(&all, id);
    match input["op"].as_str().unwrap() {
        "save" => {
            let only = input["onlyIfState"].as_str();
            let gone = input["removeMeanwhile"].as_str().map(|r| under(data, r));
            let edit = |job: &mut Value| {
                if let Some(s) = only
                    && !jobs::state_in(job, &[s])
                {
                    return false;
                }
                for s in input["set"].as_array().into_iter().flatten() {
                    jobs::set_prop(job, s["name"].as_str().unwrap(), s["value"].clone());
                }
                if let Some(f) = &gone {
                    fs::remove_file(f).unwrap();
                }
                true
            };
            match jobs::update_job(p, id, fl, edit).unwrap() {
                Updated::Saved(_) => "saved",
                Updated::Gone => "gone",
                Updated::Twin(_) => "twin",
                Updated::Declined(_) => "declined",
            }
        }
        "first" => {
            if found.is_none() {
                return "gone";
            }
            match jobedit::set_first(p, id, fl, now).unwrap() {
                Updated::Saved(_) => "saved",
                Updated::Gone | Updated::Twin(_) => "gone",
                Updated::Declined(_) => unreachable!("first declines nothing"),
            }
        }
        "cancel" => {
            let Some(job) = found else {
                return "gone";
            };
            let alive = fsx::lock_held(&p.lock());
            match jobedit::stop_run(p, job, (fl, zone, now), alive).unwrap() {
                Stopped::NotRunning => "not running",
                Stopped::Cancelling => "cancelling",
                Stopped::Failed => "failed",
                Stopped::Step => unreachable!("a running job with a history"),
            }
        }
        "prompt" => {
            let Some(job) = found else {
                return "gone";
            };
            let text = input["text"].as_str().unwrap();
            match jobedit::save_prompt(p, job, text, fl).unwrap() {
                Prompted::Saved => "saved",
                Prompted::NotQueued => "refused",
                Prompted::Step => unreachable!("a job that names its prompt file"),
            }
        }
        other => panic!("no op {other}"),
    }
}

/// A case's folder from an earlier run, gone.
fn clear(root: &Path) {
    let _ = fs::remove_dir_all(root);
}

fn run(case: &Case, root: &Path, fl: Flavour, report: &mut Report) {
    let input = &case.input;
    clear(root);
    let p = Paths::new(root.to_str().unwrap());
    make_state(Path::new(&p.data), input);

    let now = instant(input["now"].as_str().unwrap());
    let held: Vec<_> = input["hold"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|h| fsx::try_lock(&under(Path::new(&p.data), h.as_str().unwrap())).unwrap())
        .collect();
    let result = op(&p, input, fl, now);
    drop(held);

    let after = files(Path::new(&p.data));
    let files: Map<String, Value> = {
        let mut keys: Vec<_> = after.into_iter().collect();
        keys.sort_by(|a, b| ordinal(&a.0, &b.0));
        keys.into_iter().collect()
    };
    let got = json!({ "result": result, "files": files, "log": log_lines(&p) });
    report.check(case, fl, &got);
}

#[test]
fn jobs_are_updated_as_powershell_updates_them() {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/jobs_update_vectors");
    let mut report = Report::new("jobs-update.json");
    for (n, case) in common::load("jobs-update").iter().enumerate() {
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
