//! native/vectors/jobs-runas.json: what [jobedit::set_run_as] does to a
//! data/ folder, as Set-ChatqJobRunAs does under each PowerShell: the
//! console's run-as chips of a waiting job, the words it refuses with, the
//! job file it writes and the jobs.log line it makes.
//!
//! The caller's copy of the job is found as Find-ChatqJob -Exact finds it,
//! before the case's `later` files are written and its `removeLater` files
//! removed.

mod common;

use chatq_core::jobedit::{self, Chip, RanAs};
use chatq_core::jobs;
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

/// Files {path, text | hex} written under data/.
fn write_files(data: &Path, files: &Value) {
    fs::create_dir_all(data).unwrap();
    for f in files.as_array().into_iter().flatten() {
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

/// What the call came to: Set-ChatqJobRunAs's answer (null where it set the
/// chip).
fn call(p: &Paths, input: &Value, fl: Flavour, now: Instant) -> Value {
    let data = Path::new(&p.data);
    let zone = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
    // Find-ChatqJob -Exact, before the case changes the files
    let all = jobs::get_jobs(&p.queue_dir(), fl, zone);
    let job = jobs::find_exact(&all, input["id"].as_str().unwrap())
        .expect("the case's job is found")
        .clone();
    write_files(data, &input["later"]);
    for r in input["removeLater"].as_array().into_iter().flatten() {
        fs::remove_file(under(data, r.as_str().unwrap())).unwrap();
    }
    let chip = match input["what"].as_str().unwrap() {
        "mode" => Chip::Mode,
        "model" => Chip::Model,
        other => panic!("no chip {other}"),
    };
    let value = input["value"].as_str().unwrap();
    match jobedit::set_run_as(p, &job, chip, value, (fl, zone, now)).unwrap() {
        RanAs::Set => Value::Null,
        RanAs::Refused(why) => json!(why),
    }
}

fn run(case: &Case, root: &Path, fl: Flavour, report: &mut Report) {
    let input = &case.input;
    let _ = fs::remove_dir_all(root);
    let p = Paths::new(root.to_str().unwrap());
    write_files(Path::new(&p.data), &input["files"]);

    let result = call(&p, input, fl, instant(input["now"].as_str().unwrap()));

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
fn a_run_as_chip_is_set_as_powershell_sets_it() {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/jobs_runas_vectors");
    let mut report = Report::new("jobs-runas.json");
    for (n, case) in common::load("jobs-runas").iter().enumerate() {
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

/// What the vector leaves out: a job file removed between the read by id and
/// the save, which no case can time - the edit made, the write finding no
/// file. It is gone, in the words of a job no file holds.
#[test]
fn a_job_removed_while_the_chip_is_set_is_gone() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("runas-removed");
    let _ = fs::remove_dir_all(&root);
    let p = Paths::new(root.to_str().unwrap());
    let id = "20261019-203015-0c0c";
    let job = json!({
        "v": 1, "id": id, "seq": 4, "provider": "claude", "state": "queued", "title": "T",
        "mode": null, "history": [{ "at": "2026-10-19T11:00:00.1234567Z", "state": "queued", "why": "added" }],
    });
    fs::create_dir_all(p.queue_dir()).unwrap();
    let file = p.queue_dir().join(format!("{id}.json"));
    fs::write(&file, job.to_string()).unwrap();
    let zone = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
    let now = instant("2026-10-19T20:30:15.2500001Z");

    // update_job's own seam: the edit runs, then the file is taken away
    let updated = jobs::update_job(&p, id, Flavour::Core, |j| {
        jobs::set_prop(j, "mode", json!("plan"));
        fs::remove_file(&file).unwrap();
        true
    })
    .unwrap();
    assert_eq!(updated, jobs::Updated::Gone);

    // and with no file at all, the chip says so after its own checks
    let got =
        jobedit::set_run_as(&p, &job, Chip::Mode, "plan", (Flavour::Core, zone, now)).unwrap();
    assert_eq!(got, RanAs::Refused("#4 is gone".to_string()));
    assert!(
        !p.log_dir().join("jobs.log").exists(),
        "no line for a job that is gone"
    );
}
