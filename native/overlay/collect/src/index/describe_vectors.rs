//! native/vectors/index-describe.json (tests/vectors/index-describe.ps1):
//! [super::gemini] and [super::copilotcli] against their providers'
//! Discover, Describe and Test-ChatIndexRowCurrent, and
//! [chatq_core::copilot::workspace] against Read-CopilotCliWorkspace, under
//! both flavours. A unit test and no tests/*_vectors.rs: the two modules are
//! private, and what [super::sync_in] makes of them is index-sync's to pin.
//!
//! A `chats` case's files are written under a home of its own; what Discover
//! lists, the CSV its rows make ([super::row_of], [super::csv]: the whole of
//! what Describe said) and, once `after`'s files are written and `remove`'s
//! taken away, whether each row is still current are compared whole. pwsh 7
//! writes the CSV without a byte-order mark, so under Core it is left off.

#[path = "../../tests/common/mod.rs"]
mod common;

use super::{copilotcli, csv, gemini};
use crate::types::Env;
use chatq_core::copilot::workspace;
use chatq_core::live::index::read_index;
use chatq_core::time::{Flavour, Zone};
use chrono::{DateTime, FixedOffset};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

/// `root` and the names of a `/` path under it.
fn under(root: &Path, at: &str) -> PathBuf {
    at.split('/').fold(root.to_path_buf(), |p, seg| p.join(seg))
}

fn set_mtime(p: &Path, at: &str) {
    let t = DateTime::parse_from_rfc3339(at).unwrap_or_else(|e| panic!("{at}: {e}"));
    let secs = u64::try_from(t.timestamp()).expect("after 1970");
    fs::OpenOptions::new()
        .write(true)
        .open(p)
        .expect("the file")
        .set_modified(UNIX_EPOCH + Duration::new(secs, t.timestamp_subsec_nanos()))
        .expect("set the write time");
}

/// Write-NvIddFile
fn write_file(root: &Path, f: &Value) {
    let p = under(root, s(&f["at"]));
    fs::create_dir_all(p.parent().expect("a folder")).expect("a folder");
    let bytes = if let Some(hex) = f.get("hex").and_then(Value::as_str) {
        common::hex(hex)
    } else {
        let eol = f.get("eol").and_then(Value::as_str).unwrap_or("\n");
        let lines: Vec<String> = list(&f["lines"])
            .map(|l| match l {
                Value::String(t) => t.clone(),
                _ => {
                    let count = l["count"].as_u64().unwrap_or(0) as usize;
                    let body = s(&l["repeat"]).repeat(count);
                    format!("{}{body}{}", s(&l["head"]), s(&l["tail"]))
                }
            })
            .collect();
        let mut b = Vec::new();
        if f["bom"] == true {
            b.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        b.extend_from_slice((lines.join(eol) + eol).as_bytes());
        b
    };
    fs::write(&p, bytes).expect("a file");
    set_mtime(&p, s(&f["mtime"]));
    if let Some(more) = f.get("via").and_then(Value::as_str) {
        // appended through a second name, so the first one's folder entry
        // keeps the old size and time
        let link = root.join("link-via");
        fs::hard_link(&p, &link).expect("a hard link");
        let mut through = fs::OpenOptions::new()
            .append(true)
            .open(&link)
            .expect("the link");
        std::io::Write::write_all(&mut through, format!("{more}\n").as_bytes()).expect("append");
        drop(through);
        set_mtime(&link, s(&f["viaMtime"]));
    }
}

/// A case's folder, the drive letter upper case as the generator's has it.
fn fresh_dir(n: usize, fl: Flavour) -> PathBuf {
    let base = common::native(&crate::host::test_data().to_string_lossy());
    let mut at = base.chars();
    let first = at.next().expect("a path").to_ascii_uppercase();
    let d = PathBuf::from(format!("{first}{}", at.as_str()))
        .join(format!("index-describe-{n}-{}", common::edition(fl)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).expect("the case's folder");
    d
}

fn chats(input: &Value, data: &Path, fl: Flavour) -> Value {
    let provider = s(&input["provider"]);
    let is_gemini = provider == "gemini";
    let home = data.join(if is_gemini { ".gemini" } else { ".copilot" });
    fs::create_dir_all(&home).expect("a home");
    for f in list(&input["files"]) {
        write_file(&home, f);
    }
    let minutes = input["zone"]["utcOffsetMinutes"].as_i64().expect("minutes") as i32;
    let zone = Zone::Fixed(FixedOffset::east_opt(minutes * 60).expect("an offset"));
    let env = Env {
        zone,
        ..Env::real(fl)
    };
    let found = if is_gemini {
        gemini::discover(&home)
    } else {
        copilotcli::discover(&home)
    };
    let listed: Vec<String> = found
        .iter()
        .map(|f| {
            let rest = f.path.strip_prefix(&home).expect("under the home");
            rest.to_string_lossy().replace('\\', "/")
        })
        .collect();
    let roots = gemini::project_roots(&home, fl);
    let rows: Vec<_> = found
        .iter()
        .filter_map(|f| {
            let rec = if is_gemini {
                gemini::describe(f, &env, &roots)
            } else {
                copilotcli::describe(f, &env)
            };
            rec.map(|r| super::row_of(provider, f, r, zone))
        })
        .collect();
    let text = (!rows.is_empty()).then(|| csv::to_csv(&rows));
    let kept = text
        .as_deref()
        .map(|t| read_index(t.as_bytes(), fl).expect("the file reads back"))
        .unwrap_or_default();
    for f in list(&input["after"]) {
        write_file(&home, f);
    }
    for r in list(&input["remove"]) {
        fs::remove_file(under(&home, s(r))).expect("remove");
    }
    let current: Vec<bool> = kept
        .iter()
        .map(|row| {
            if is_gemini {
                gemini::row_current(row, &home)
            } else {
                copilotcli::row_current(row, fl)
            }
        })
        .collect();
    let csv = text.map(|t| {
        let t = match fl {
            Flavour::Core => t.trim_start_matches('\u{FEFF}'),
            Flavour::Desktop => t.as_str(),
        };
        common::vector_paths(t.replace(&*data.to_string_lossy(), "{D}"))
    });
    json!({ "found": listed, "csv": csv, "current": current })
}

fn read_workspace(input: &Value, data: &Path, fl: Flavour) -> Value {
    if let Some(f) = input.get("file") {
        write_file(data, f);
    }
    let mut map: Vec<(String, String)> = workspace(&data.join("events.jsonl"), fl)
        .into_iter()
        .collect();
    map.sort();
    json!({ "map": map })
}

#[test]
fn index_describe_matches_powershell() {
    let cases = common::load("index-describe");
    let mut rep = common::Report::new("index-describe");
    for (n, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            let data = fresh_dir(n, fl);
            let got = match s(&case.input["kind"]) {
                "chats" => chats(&case.input, &data, fl),
                "workspace" => read_workspace(&case.input, &data, fl),
                k => panic!("case '{}': kind {k}", case.name),
            };
            rep.check(case, fl, &got);
            let _ = fs::remove_dir_all(&data);
        }
    }
    rep.finish();
}
