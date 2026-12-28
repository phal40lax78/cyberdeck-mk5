//! native/vectors/overlay-usage-parse.json, -files.json and -select.json
//! (tests/vectors/overlay-usage-*.ps1): usage's file side (src/usage.rs)
//! against PowerShell's answers, under both flavours. Each case's files are
//! written as the generators write them, into a data/ of its own under
//! CARGO_TARGET_TMPDIR.
//!
//! The select runner takes what asks the network from each pass's answer -
//! its live entries, usageWhy and statuses - as the shadow takes them from
//! PowerShell's snapshot ([Adopted::from_header]); the rest is its own.

mod common;

use chatq_core::board::Block;
use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::types::{Env, Pass};
use chatq_overlay_collect::usage::{self, Adopted, Figure, UsageCache, UsageWindow};
use chrono::{DateTime, Duration, FixedOffset, Timelike, Utc};
use common::{Case, Report};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

/// 2026-10-20T03:00:00Z, 12:00 in Korea: the parse and files cases' now.
const NOW: &str = "2026-10-20T03:00:00Z";

/// The `$HOME` the path cases stand `~` for, and off Windows its POSIX form.
const HOME: &str = if cfg!(windows) {
    "C:\\Users\\nv"
} else {
    "/Users/nv"
};

/// A path case's Windows path as this platform writes it.
fn here(p: &str) -> String {
    if cfg!(windows) {
        p.to_string()
    } else {
        p.strip_prefix("C:").unwrap_or(p).replace('\\', "/")
    }
}

/// An answer's path as the vector writes it.
fn as_vector(p: String) -> String {
    if cfg!(windows) {
        p
    } else if p.starts_with('~') {
        p.replace('/', "\\")
    } else {
        format!("C:{}", p.replace('/', "\\"))
    }
}

fn stamp(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

/// `ToUniversalTime().ToString('o')`
fn o(t: &Instant) -> String {
    format!(
        "{}.{:07}Z",
        t.format("%Y-%m-%dT%H:%M:%S"),
        t.nanosecond() / 100
    )
}

fn kst() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).expect("an offset"))
}

fn minutes(v: &Value) -> FixedOffset {
    let m = v.as_i64().expect("minutes") as i32;
    FixedOffset::east_opt(m * 60).expect("an offset")
}

/// The case's zone: `off` minutes, or `change` {at, before, after}.
fn zone_of(input: &Value) -> Zone {
    match input.get("change") {
        Some(z) => Zone::Change {
            at: stamp(z["at"].as_str().expect("at")),
            before: minutes(&z["before"]),
            after: minutes(&z["after"]),
        },
        None => match input.get("off") {
            Some(m) => Zone::Fixed(minutes(m)),
            None => kst(),
        },
    }
}

/// A case's data/, where `@/x` points.
struct Data {
    dir: String,
}

impl Data {
    fn new(vector: &str, case: &Case, fl: Flavour) -> Data {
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
            .collect();
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join(vector)
            .join(common::edition(fl))
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).expect("an old case folder goes");
        }
        let dir = root.join("data");
        fs::create_dir_all(&dir).expect("the case folder makes");
        Data {
            dir: common::native(&dir.to_string_lossy()),
        }
    }

    fn path(&self, s: &str) -> PathBuf {
        match s.strip_prefix("@/") {
            Some(rest) => PathBuf::from(format!(
                "{}{}{}",
                self.dir,
                common::SEP,
                common::native(rest)
            )),
            None => PathBuf::from(s),
        }
    }

    fn env(&self, fl: Flavour, zone: Zone) -> Env {
        Env {
            fl,
            zone,
            culture: Culture::invariant(),
            claude_home: self.path("@/claude"),
            codex_home: self.path("@/codex"),
            copilot_home: self.path("@/copilot"),
            user_home: self.path("@/home"),
        }
    }
}

/// Write-NvOverlayUsageFiles
fn write_files(files: Option<&Value>, data: &Data) {
    for f in files.and_then(Value::as_array).into_iter().flatten() {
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
        if let Some(t) = f
            .get("mtime")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            let file = fs::File::options()
                .write(true)
                .open(&p)
                .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            file.set_modified(SystemTime::from(stamp(t)))
                .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        }
    }
}

fn windows(ws: &[UsageWindow]) -> Value {
    ws.iter()
        .map(|w| {
            json!({ "label": w.label, "percent": w.percent,
                    "resetsAt": w.resets_at.as_ref().map(o), "severity": w.severity })
        })
        .collect()
}

/// ConvertTo-NvOverlayUsageFigure
fn figure(r: Result<Option<Figure>, String>) -> Value {
    match r {
        Err(_) => json!({ "error": true }),
        Ok(None) => Value::Null,
        Ok(Some(f)) => json!({ "windows": windows(&f.windows), "at": o(&f.at) }),
    }
}

fn parse(case: &Case, fl: Flavour) -> Value {
    let input = &case.input;
    let data = Data::new("overlay-usage-parse", case, fl);
    let env = data.env(fl, kst());
    match input["do"].as_str().expect("do") {
        "util" => {
            let now = stamp(NOW);
            let entry = usage::from_utilization(Some(&input["u"]), &env).and_then(|w| {
                let f = Figure {
                    windows: w.clone(),
                    at: now - Duration::minutes(1),
                };
                let e = usage::to_entry(
                    "Claude",
                    "cache",
                    &f,
                    env.zone.wall(now),
                    None,
                    &[],
                    15.0,
                    env.zone,
                )?;
                Ok(json!({ "windows": windows(&w), "entry": e["windows"] }))
            });
            entry.unwrap_or_else(|_| json!({ "error": true }))
        }
        "codex" => match usage::codex_limits(&input["r"]) {
            Err(_) => json!({ "error": true }),
            Ok(ws) => ws
                .iter()
                .map(|(w, kind)| {
                    json!({ "label": w.label, "type": kind, "percent": w.percent,
                            "resetsAt": w.resets_at.as_ref().map(o) })
                })
                .collect(),
        },
        "reset" => json!(usage::reset_date(Some(&input["v"]), &env).as_ref().map(o)),
        d => panic!("no such do: {d}"),
    }
}

fn files(case: &Case, fl: Flavour) -> Value {
    let input = &case.input;
    let data = Data::new("overlay-usage-files", case, fl);
    let mut env = data.env(fl, kst());
    match input["do"].as_str().expect("do") {
        "path" => {
            let h = input["claudeHome"].as_str().expect("a home");
            let h = match h.strip_prefix('~') {
                Some(rest) => format!("{HOME}{rest}"),
                None => h.to_string(),
            };
            env.claude_home = PathBuf::from(here(&h));
            env.user_home = PathBuf::from(HOME);
            let got = usage::claude_json_path(&env);
            json!(as_vector(match got.strip_prefix(HOME) {
                Some(rest) => format!("~{rest}"),
                None => got,
            }))
        }
        "cache" => {
            if input["text"].is_string() {
                let mut f = json!({ "path": "@/c/.claude.json", "text": input["text"] });
                if let Some(b) = input.get("bom") {
                    f["bom"] = b.clone();
                }
                write_files(Some(&json!([f])), &data);
            }
            figure(usage::read_cache(&data.path("@/c/.claude.json"), &env))
        }
        "rollout" => {
            write_files(input.get("files"), &data);
            let list: Vec<(PathBuf, Instant)> = input["order"]
                .as_array()
                .expect("order")
                .iter()
                .map(|p| {
                    let p = data.path(p.as_str().expect("a path"));
                    let t = fs::metadata(&p)
                        .and_then(|m| m.modified())
                        .expect("an mtime");
                    (p, DateTime::<Utc>::from(t))
                })
                .collect();
            figure(usage::read_codex(&list, &env))
        }
        d => panic!("no such do: {d}"),
    }
}

/// The case's blocks: {lane: {until, type}}.
fn blocks_of(input: &Value) -> Vec<(String, Block)> {
    let Some(m) = input.get("blocks").and_then(Value::as_object) else {
        return Vec::new();
    };
    m.iter()
        .map(|(lane, b)| {
            let block = Block {
                until: b["until"].as_str().map(stamp),
                kind: b["type"].clone(),
                source: "x".into(),
                status: Value::Null,
                since: None,
            };
            (lane.clone(), block)
        })
        .collect()
}

fn select(case: &Case, fl: Flavour) -> Value {
    let input = &case.input;
    let data = Data::new("overlay-usage-select", case, fl);
    let zone = zone_of(input);
    let env = data.env(fl, zone);
    let blocks = blocks_of(input);
    let want = case.expect(fl).as_array().cloned().unwrap_or_default();
    let mut c = UsageCache::default();
    let mut out = Vec::new();
    for (i, p) in input["passes"]
        .as_array()
        .expect("passes")
        .iter()
        .enumerate()
    {
        let now = stamp(p["now"].as_str().expect("a pass has now"));
        write_files(p.get("files"), &data);
        let w = want.get(i).cloned().unwrap_or(Value::Null);
        let ps = Adopted::from_header(w.get("usage"), w.get("usageWhy"));
        let u = usage::pass(
            &mut c,
            &input["config"],
            &ps,
            &blocks,
            &Pass::start(now, zone),
            &env,
        );
        out.push(json!({
            "usage": u.usage, "usageText": u.text, "usageWhy": ps.why, "error": u.error.is_some(),
        }));
    }
    Value::Array(out)
}

fn run(name: &str, f: fn(&Case, Flavour) -> Value) {
    let mut r = Report::new(&format!("{name}.json"));
    for case in common::load(name) {
        // `~/.claude` reads as another home on Windows alone: elsewhere it is
        // the default one
        if cfg!(not(windows)) && case.input["claudeHome"].as_str() == Some("~/.claude") {
            continue;
        }
        for fl in case.flavours() {
            r.check(&case, fl, &f(&case, fl));
        }
    }
    r.finish();
}

#[test]
fn overlay_usage_parse_vectors() {
    run("overlay-usage-parse", parse);
}

#[test]
fn overlay_usage_files_vectors() {
    run("overlay-usage-files", files);
}

#[test]
fn a_path_cases_form_off_windows_goes_back_to_the_vectors() {
    // on Windows both are the text itself
    for p in [r"C:\cfg\.claude.json", r"~\.claude.json"] {
        assert_eq!(as_vector(here(p)), p);
    }
}

#[test]
fn overlay_usage_select_vectors() {
    run("overlay-usage-select", select);
}
