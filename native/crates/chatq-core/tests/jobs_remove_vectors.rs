//! native/vectors/jobs-remove.json: what [jobstore::remove_job] does to a
//! data/ folder, as Remove-ChatqJob does under each PowerShell - the job
//! file in its tries, the prompt, log, run settings and the job's folder
//! after it, and the line in jobs.log. A file in `hold` is open in this
//! process with no sharing for the whole call.

mod common;

use chatq_core::fsx;
use chatq_core::jobstore::{self, Removed};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Value, json};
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

/// The case's starting data/: folders, then files (read-only where asked).
fn make_state(data: &Path, input: &Value) {
    fs::create_dir_all(data).unwrap();
    for d in input["dirs"].as_array().into_iter().flatten() {
        fs::create_dir_all(under(data, d.as_str().unwrap())).unwrap();
    }
    for f in input["files"].as_array().into_iter().flatten() {
        let path = under(data, f["path"].as_str().unwrap());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let here = data.to_string_lossy().replace('\\', "/");
        let text = f["text"].as_str().unwrap().replace("<data>", &here);
        fs::write(&path, text).unwrap();
        if f["readOnly"] == true {
            let mut perm = fs::metadata(&path).unwrap().permissions();
            perm.set_readonly(true);
            fs::set_permissions(&path, perm).unwrap();
        }
    }
}

/// Everything under `dir` but logs/jobs.log: paths from data/, a folder
/// with a "/" after it.
fn walk(data: &Path, dir: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        let mut rel = path
            .strip_prefix(data)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if rel == "logs/jobs.log" {
            continue;
        }
        if path.is_dir() {
            rel.push('/');
            out.push(rel);
            walk(data, &path, out);
        } else {
            out.push(rel);
        }
    }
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

/// A case's folder from an earlier run, read-only files and all, gone.
fn clear(root: &Path) {
    fn open_up(dir: &Path) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if path.is_dir() {
                open_up(&path);
            } else if let Ok(m) = fs::metadata(&path) {
                let mut perm = m.permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                perm.set_readonly(false);
                let _ = fs::set_permissions(&path, perm);
            }
        }
    }
    open_up(root);
    let _ = fs::remove_dir_all(root);
}

fn run(case: &Case, root: &Path, fl: Flavour) -> Value {
    let input = &case.input;
    clear(root);
    let p = Paths::new(root.to_str().unwrap());
    make_state(Path::new(&p.data), input);

    let zone = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
    let now = instant(input["now"].as_str().unwrap());
    let by = input["by"].as_str().unwrap_or("chatqrm");
    let held: Vec<_> = input["hold"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|h| fsx::try_lock(&under(Path::new(&p.data), h.as_str().unwrap())).unwrap())
        .collect();
    let r = jobstore::remove_job(&p, &input["job"], by, fl, zone, now);
    drop(held);

    let mut left = Vec::new();
    walk(Path::new(&p.data), Path::new(&p.data), &mut left);
    left.sort_by(|a, b| ordinal(a, b));
    let marks: serde_json::Map<String, Value> = left
        .iter()
        .filter(|n| n.starts_with("auto/") && n.ends_with(".json"))
        .map(|n| {
            let t = fs::read_to_string(under(Path::new(&p.data), n)).unwrap();
            (n.clone(), serde_json::from_str(&t).unwrap())
        })
        .collect();
    let mut out = json!({ "removed": r == Removed::Ok, "left": left, "log": log_lines(&p) });
    if !marks.is_empty() {
        out["marks"] = marks.into();
    }
    out
}

#[test]
fn jobs_are_removed_as_powershell_removes_them() {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/jobs_remove_vectors");
    let mut report = Report::new("jobs-remove.json");
    for (n, case) in common::load("jobs-remove").iter().enumerate() {
        // a file open elsewhere is still deleted and read off Windows
        let holds = case.input["hold"].as_array().is_some_and(|h| !h.is_empty());
        if !cfg!(windows) && holds {
            continue;
        }
        for fl in case.flavours() {
            let answer = run(
                case,
                &base.join(format!("c{n}-{}", common::edition(fl))),
                fl,
            );
            report.check(case, fl, &answer);
        }
    }
    report.finish();
}
