//! native/vectors/overlay-recent.json (tests/vectors/overlay-recent.ps1):
//! the Recent list against Read-ChatOverlayRecentItem,
//! Update-ChatOverlayRecent pass by pass, Get-ChatAge, the project leaf and
//! Test-ChatOverlayNetworkPath / Test-ChatOverlayFolder, under both
//! flavours. Each case's transcripts are written again here, as the
//! generator wrote them, and their write times set.

mod common;

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::recent::{
    Listed, RecentCfg, RecentState, chat_age, folder_there, is_network_path, project_leaf,
    read_item, row_value, update_recent,
};
use chatq_overlay_collect::types::{CiSet, Env, Pass, Seams};
use chrono::{DateTime, FixedOffset};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .to_utc()
}

fn minutes(v: &Value) -> FixedOffset {
    FixedOffset::east_opt(v.as_i64().expect("minutes") as i32 * 60).expect("an offset")
}

fn zone(z: &Value) -> Zone {
    match z.get("change").and_then(Value::as_str) {
        Some(at) => Zone::Change {
            at: instant(at),
            before: minutes(&z["before"]),
            after: minutes(&z["after"]),
        },
        None => Zone::Fixed(minutes(&z["utcOffsetMinutes"])),
    }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| a.iter().map(|x| s(x).to_string()).collect())
        .unwrap_or_default()
}

fn system_time(at: &str) -> SystemTime {
    let t = instant(at);
    let ms = t.timestamp_millis();
    if ms >= 0 {
        UNIX_EPOCH + Duration::from_millis(ms as u64)
    } else {
        UNIX_EPOCH - Duration::from_millis((-ms) as u64)
    }
}

fn line(l: &Value) -> String {
    match l {
        Value::String(t) => t.clone(),
        _ => {
            let n = l["count"].as_u64().unwrap_or(0) as usize;
            format!(
                "{}{}{}",
                s(&l["head"]),
                s(&l["repeat"]).repeat(n),
                s(&l["tail"])
            )
        }
    }
}

fn file_dir(projects: &Path, f: &Value) -> PathBuf {
    let d = f
        .get("dir")
        .and_then(Value::as_str)
        .unwrap_or("D--work-proj");
    let mut p = projects.to_path_buf();
    for part in d.split('\\') {
        p.push(part);
    }
    p
}

fn file_path(projects: &Path, f: &Value) -> PathBuf {
    let name = match f.get("name").and_then(Value::as_str) {
        Some(n) => n.to_string(),
        None => format!("{}.jsonl", s(&f["id"])),
    };
    file_dir(projects, f).join(name)
}

fn set_mtime(p: &Path, at: &str) {
    let fh = fs::OpenOptions::new()
        .write(true)
        .open(p)
        .unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    fh.set_modified(system_time(at))
        .expect("set the write time");
}

/// Write-NvOverlayRecentFiles
fn write_files(projects: &Path, files: &Value) {
    for f in files.as_array().into_iter().flatten() {
        let dir = file_dir(projects, f);
        fs::create_dir_all(&dir).expect("a project folder");
        let p = file_path(projects, f);
        let eol = f.get("eol").and_then(Value::as_str).unwrap_or("\n");
        let lines: Vec<String> = f["lines"]
            .as_array()
            .into_iter()
            .flatten()
            .map(line)
            .collect();
        let mut text = String::new();
        if !lines.is_empty() {
            text = lines.join(eol) + eol;
        }
        let mut bytes = Vec::new();
        if f.get("bom").and_then(Value::as_bool) == Some(true) {
            bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        }
        bytes.extend_from_slice(text.as_bytes());
        fs::write(&p, bytes).expect("a transcript");
        set_mtime(&p, s(&f["mtime"]));
        if let Some(side) = f.get("sidecar").and_then(Value::as_str) {
            let sd = dir.join(s(&f["id"]));
            fs::create_dir_all(&sd).expect("a sidecar folder");
            fs::write(sd.join("custom-title.json"), side).expect("a sidecar");
        }
    }
}

fn fresh_dir(name: &str, fl: Flavour) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("recent")
        .join(format!("{}-{safe}", common::edition(fl)));
    if d.exists() {
        fs::remove_dir_all(&d).expect("clear the case's folder");
    }
    fs::create_dir_all(&d).expect("the case's folder");
    d
}

fn env(fl: Flavour, zone: Zone, home: &Path) -> Env {
    Env {
        fl,
        zone,
        culture: Culture::invariant(),
        claude_home: home.to_path_buf(),
        codex_home: home.join("codex"),
        copilot_home: home.join("copilot"),
        user_home: home.to_path_buf(),
    }
}

/// `-contains`: case-blind
fn contains(list: &[String], x: &str) -> bool {
    list.iter().any(|l| chatq_core::json::ieq(l, x))
}

fn seams(folders: Vec<String>, net: Option<Vec<String>>, windows: bool) -> Seams {
    let folder: Box<dyn Fn(&str) -> bool> = Box::new(move |p: &str| contains(&folders, p));
    Seams {
        sender: std::sync::Arc::new(|_, _| Ok(())),
        clock: Box::new(|| instant("2026-10-20T03:00:00Z")),
        procs: Box::new(|| Some(Vec::new())),
        foreground: Box::new(|| 0),
        alive: None,
        shell_child: None,
        folder: Some(folder),
        net_drive: net.map(|n| -> Box<dyn Fn(char) -> bool> {
            Box::new(move |l: char| contains(&n, &l.to_string()))
        }),
        machine: "TEST".into(),
        is_windows: windows,
        commit: Box::new(|| None),
        sys: Box::new(|_| None),
        sums: Box::new(|| Ok(None)),
        code_logs: None,
    }
}

fn listed(p: &Path) -> Listed {
    let md = fs::metadata(p).expect("the transcript");
    let ms = md
        .modified()
        .expect("a write time")
        .duration_since(UNIX_EPOCH)
        .expect("after 1970")
        .as_nanos();
    let name = p.file_name().unwrap().to_string_lossy().into_owned();
    Listed {
        path: p.to_path_buf(),
        sid: name[..name.len().min(36)].to_string(),
        len: md.len(),
        ticks: 621_355_968_000_000_000 + (ms / 100) as i64,
    }
}

fn item_case(case: &common::Case, fl: Flavour) -> Value {
    let z = zone(&case.input["zone"]);
    let d = fresh_dir(&case.name, fl);
    let home = d.join("claude");
    let projects = home.join("projects");
    write_files(&projects, &case.input["files"]);
    let f = &case.input["files"][0];
    match read_item(&listed(&file_path(&projects, f)), &env(fl, z, &home)) {
        None => Value::Null,
        Some(i) => json!({
            "id": i.id, "cwd": i.cwd, "title": i.title, "mtimeMs": i.mtime_ms, "activeAt": i.active_at,
        }),
    }
}

fn rows(r: &[chatq_overlay_collect::types::RecentRow]) -> Value {
    Value::Array(r.iter().map(row_value).collect())
}

fn build_case(case: &common::Case, fl: Flavour) -> Value {
    let input = &case.input;
    let z = zone(&input["zone"]);
    let d = fresh_dir(&case.name, fl);
    let home = d.join("claude");
    let projects = home.join("projects");
    write_files(&projects, &input["files"]);
    let e = env(fl, z, &home);
    let mut cfg = RecentCfg {
        count: input["recent"].as_i64().unwrap_or(0) as i32,
        pool: input["pool"].as_bool().unwrap_or(false),
        whole: input["whole"].as_bool().unwrap_or(false),
    };
    let slice = input["slice"].as_i64().unwrap_or(250);
    let net = strings(&input["net"]);
    let mut folders = strings(&input["folders"]);
    let mut st = RecentState::default();
    let mut out = Vec::new();
    for p in input["passes"].as_array().into_iter().flatten() {
        if let Some(n) = p.get("recent").and_then(Value::as_i64) {
            cfg.count = n as i32;
        }
        if p.get("folders").is_some() {
            folders = strings(&p["folders"]);
        }
        for t in p
            .get("touch")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let tp = file_path(&projects, &json!({"id": t["id"]}));
            let add: Vec<String> = t["add"]
                .as_array()
                .into_iter()
                .flatten()
                .map(line)
                .collect();
            let mut old = fs::read(&tp).expect("the transcript");
            old.extend_from_slice((add.join("\n") + "\n").as_bytes());
            fs::write(&tp, old).expect("append");
            set_mtime(&tp, s(&t["mtime"]));
        }
        for x in p
            .get("remove")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            fs::remove_file(file_path(&projects, &json!({"id": x}))).expect("remove");
        }
        let skip: CiSet = strings(&p["skip"]).into_iter().map(|k| (k, ())).collect();
        let mut pass = Pass::start(instant(s(&p["now"])), z);
        pass.slice_ms = slice;
        pass.fixed_elapsed = Some(0);
        let (reads, lists) = (st.reads, st.lists);
        let sm = seams(folders.clone(), Some(net.clone()), true);
        let err = update_recent(&mut st, cfg, &home, &skip, &pass, &sm, &e);
        let mut fk: Vec<String> = st.folders.keys().map(str::to_string).collect();
        fk.sort();
        out.push(json!({
            "recent": rows(&st.recent), "more": rows(&st.more),
            "reads": st.reads - reads, "lists": st.lists - lists,
            "cut": st.at.is_none(), "folders": fk, "error": err,
        }));
    }
    Value::Array(out)
}

/// A title PowerShell cut inside a surrogate pair is written as its units;
/// a Rust string holds U+FFFD there.
fn lossy(want: &Value) -> Value {
    match want {
        Value::Array(a) => Value::Array(a.iter().map(lossy).collect()),
        Value::Object(o) => {
            let mut m = serde_json::Map::new();
            for (k, v) in o {
                if k == "titleUnits" {
                    m.insert(
                        "title".into(),
                        json!(String::from_utf16_lossy(&common::units(v))),
                    );
                } else {
                    m.insert(k.clone(), lossy(v));
                }
            }
            Value::Object(m)
        }
        v => v.clone(),
    }
}

/// A row as the last two characters of its id, so a pass's mismatch reads
/// at a glance; the rest as it is.
fn short(v: &Value) -> String {
    match v {
        Value::Array(a) => format!("[{}]", a.iter().map(short).collect::<Vec<_>>().join(",")),
        Value::Object(o) if o.contains_key("sessionId") => {
            let id = s(&o["sessionId"]);
            let rest = serde_json::Map::from_iter(
                o.iter()
                    .filter(|(k, _)| {
                        !matches!(
                            k.as_str(),
                            "key"
                                | "kind"
                                | "provider"
                                | "status"
                                | "sessionId"
                                | "stateText"
                                | "cwd"
                        )
                    })
                    .map(|(k, v)| (k.clone(), v.clone())),
            );
            format!(
                "{}{}",
                &id[id.len().saturating_sub(2)..],
                Value::Object(rest)
            )
        }
        Value::Object(o) => {
            let parts: Vec<String> = o.iter().map(|(k, v)| format!("{k}:{}", short(v))).collect();
            format!("{{{}}}", parts.join(","))
        }
        v => v.to_string(),
    }
}

#[test]
fn the_recent_list_reads_as_powershell_does() {
    let mut report = common::Report::new("overlay-recent.json");
    for case in common::load("overlay-recent") {
        for fl in case.flavours() {
            let input = &case.input;
            let got = match s(&input["kind"]) {
                "item" => item_case(&case, fl),
                "build" => build_case(&case, fl),
                "age" => json!(chat_age(input["ageSeconds"].as_f64().expect("ageSeconds"))),
                "project" => match project_leaf(s(&input["cwd"]), fl) {
                    Ok(l) => json!({"leaf": l}),
                    Err(_) => json!({"throws": true}),
                },
                "network" => {
                    let net = input["net"].as_array().map(|_| strings(&input["net"]));
                    let sm = seams(
                        strings(&input["folders"]),
                        net,
                        input["windows"].as_bool().unwrap_or(true),
                    );
                    let p = s(&input["path"]);
                    json!({"network": is_network_path(p, &sm), "folder": folder_there(p, &sm)})
                }
                k => panic!("'{}': no kind {k}", case.name),
            };
            let want = lossy(case.expect(fl));
            if common::same(&want, &got) {
                report.pass();
            } else {
                report.fail(
                    &case,
                    fl,
                    format!("\n    want {}\n    got  {}", short(&want), short(&got)),
                );
            }
        }
    }
    report.finish();
}
