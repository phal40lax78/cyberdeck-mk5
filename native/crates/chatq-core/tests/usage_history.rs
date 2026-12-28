//! native/vectors/usage-history.json (tests/vectors/usage-history.ps1):
//! [usagehist] against PowerShell's answers, under both flavours.
//! Get-ChatUsageHistory is run over a fake projects folder each case writes
//! from its recipe, as the generator writes it, into a folder of its own under
//! CARGO_TARGET_TMPDIR; Format-ChatUsageCount over its numbers. Korea Standard
//! Time, now 2026-10-20T03:00:00Z. The model and the 1-hour figure of a turn
//! are not in the vector: usagehist.rs tests them.

mod common;

use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::usagehist::{Query, format_count, usage_history_in};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report, SEP};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

fn stamp(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

/// A case's data/, where `@/x` points.
struct Data {
    dir: String,
}

impl Data {
    fn new(index: usize, case: &Case, fl: Flavour) -> Data {
        let name: String = case
            .name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .take(30)
            .collect();
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("usage-history")
            .join(common::edition(fl))
            .join(format!("{index}-{name}"));
        if root.exists() {
            fs::remove_dir_all(&root).expect("an old case folder goes");
        }
        let dir = root.join("data");
        fs::create_dir_all(&dir).expect("the case folder makes");
        Data {
            dir: dir.to_string_lossy().replace(['\\', '/'], SEP),
        }
    }

    fn path(&self, s: &str) -> PathBuf {
        match s.strip_prefix("@/") {
            Some(rest) => PathBuf::from(format!("{}{SEP}{}", self.dir, rest.replace('/', SEP))),
            None => PathBuf::from(s),
        }
    }
}

/// Write-NvOverlayUsageFiles
fn write_files(files: &Value, data: &Data) {
    for f in files.as_array().into_iter().flatten() {
        let p = data.path(f["path"].as_str().expect("a path"));
        let text = match f.get("lines").and_then(Value::as_array) {
            Some(lines) => lines
                .iter()
                .map(|l| {
                    let s = l.as_str().expect("a line");
                    match s.strip_prefix("@pad:") {
                        Some(n) => format!(
                            "{{\"type\":\"pad\",\"p\":\"{}\"}}\n",
                            "x".repeat(n.parse().expect("a pad length"))
                        ),
                        None => format!("{s}\n"),
                    }
                })
                .collect(),
            None => f["text"].as_str().unwrap_or_default().to_string(),
        };
        let mut bytes = Vec::new();
        if f.get("bom").and_then(Value::as_bool) == Some(true) {
            bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        bytes.extend_from_slice(text.as_bytes());
        fs::create_dir_all(p.parent().expect("a file has a folder")).expect("its folder makes");
        fs::write(&p, bytes).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        // every file of this vector has one: the real write time would make a case vary
        let t = f["mtime"].as_str().expect("an mtime");
        fs::File::options()
            .write(true)
            .open(&p)
            .and_then(|file| file.set_modified(SystemTime::from(stamp(t))))
            .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    }
}

fn answer(index: usize, case: &Case, fl: Flavour) -> Value {
    let input = &case.input;
    match input["do"].as_str().expect("a do") {
        "count" => match input.get("from") {
            Some(from) => {
                let (from, to, step) = (
                    from.as_i64().expect("from"),
                    input["to"].as_i64().expect("to"),
                    input["step"].as_i64().expect("step"),
                );
                (from..=to)
                    .step_by(step as usize)
                    .map(|n| Value::String(format_count(n)))
                    .collect()
            }
            None => Value::String(format_count(input["n"].as_i64().expect("n"))),
        },
        "history" => {
            let data = Data::new(index, case, fl);
            for d in input["dirs"].as_array().into_iter().flatten() {
                let p = data.path(d.as_str().expect("a dir"));
                fs::create_dir_all(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            }
            write_files(&input["files"], &data);
            let root = data.path(input["root"].as_str().expect("a root"));
            let q = Query {
                days: input["days"].as_i64().expect("days") as i32,
                by_project: input["byProject"].as_bool().unwrap_or(false),
                all_projects: input["allProjects"].as_bool().unwrap_or(false),
                cwd: input["cwd"].as_str().expect("a cwd"),
                root: &root,
                now: stamp("2026-10-20T03:00:00Z"),
            };
            let kst = Zone::Fixed(FixedOffset::east_opt(9 * 3600).expect("an offset"));
            match usage_history_in(&q, fl, kst) {
                Ok(rows) => rows
                    .iter()
                    .map(|r| {
                        json!({ "Key": r.key, "Input": r.input, "Output": r.output,
                                "CacheWrite": r.cache_write, "CacheRead": r.cache_read,
                                "Turns": r.turns })
                    })
                    .collect(),
                Err(_) => json!({ "error": true }),
            }
        }
        other => panic!("no such do: {other}"),
    }
}

#[test]
fn usage_history_matches_powershell() {
    let mut r = Report::new("usage-history.json");
    for (i, case) in common::load("usage-history").iter().enumerate() {
        for fl in case.flavours() {
            r.check(case, fl, &answer(i, case, fl));
        }
    }
    r.finish();
}
