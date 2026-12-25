//! native/vectors/overlay-cutoff.json (tests/vectors/overlay-cutoff.ps1):
//! the cut-off look against Get-ChatqLastTurn, the claude Describe's title,
//! Get-ChatqCutOffChats pass by pass, Get-ChatqCutKey and the 12-hour keep,
//! under both flavours. Each case's transcripts are written again here, as
//! the generator wrote them, and their write times set.

mod common;

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::cutoff::{
    CutState, Last, cut_key, describe_title, keep, last_turn, look, scan,
};
use chatq_overlay_collect::types::{CiSet, CutOff, Env, Pass};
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

fn flag(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool) == Some(true)
}

fn system_time(at: &str) -> SystemTime {
    let ms = instant(at).timestamp_millis();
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

/// Write-NvCutoffFiles
fn write_files(projects: &Path, files: &Value) {
    for f in files.as_array().into_iter().flatten() {
        let dir = file_dir(projects, f);
        fs::create_dir_all(&dir).expect("a project folder");
        if flag(f, "isDir") {
            continue;
        }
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
        if flag(f, "noFinalEol") && text.ends_with(eol) {
            text.truncate(text.len() - eol.len());
        }
        let mut bytes = Vec::new();
        if flag(f, "bom") {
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

/// Find-NvCutoffFile: the transcript of an id, in whichever folder
fn find(projects: &Path, id: &str) -> PathBuf {
    let want = format!("{id}.jsonl");
    for d in fs::read_dir(projects).expect("projects").flatten() {
        if let Ok(files) = fs::read_dir(d.path()) {
            for f in files.flatten() {
                if f.file_name().to_string_lossy().eq_ignore_ascii_case(&want) {
                    return f.path();
                }
            }
        }
    }
    panic!("no transcript {id}");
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
        .join("cutoff")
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

/// The error a cast or a time gives, as the vectors name it.
fn category(e: &str) -> String {
    if e.starts_with("Cannot convert") {
        "cast".into()
    } else if e.contains("Valid values are between") {
        "range".into()
    } else {
        e.to_string()
    }
}

/// Get-NvCutoffTitle: a title as the answer holds it
fn title_value(t: Option<&str>) -> Value {
    match t {
        Some(t) => json!({"title": t}),
        None => json!({"title": null}),
    }
}

fn turn_value(l: &Last, fields: bool) -> Value {
    let mut v = json!({
        "uuid": l.uuid, "limit": l.limit, "overloaded": l.overloaded,
        "resetsMs": l.resets_at.map(|t| t.timestamp_millis()),
        "atMs": l.at.map(|t| t.timestamp_millis()), "cwd": l.cwd,
    });
    if fields {
        v["kind"] = json!(l.kind);
        v["text"] = json!(l.text);
        v["stopReason"] = json!(l.stop_reason);
    }
    v
}

fn rel(projects: &Path, p: &str) -> String {
    Path::new(p)
        .strip_prefix(projects)
        .unwrap_or(Path::new(p))
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn row_value(c: &CutOff, projects: &Path) -> Value {
    json!({
        "id": c.id, "group": c.group, "atMs": c.at, "resetsMs": c.resets_at, "why": c.why,
        "atTicks": c.at_ticks.map(|t| t.to_string()),
        "path": rel(projects, &c.path), "cwd": c.cwd, "limitUuid": c.limit_uuid, "title": c.title,
    })
}

fn turn_case(case: &common::Case, fl: Flavour) -> Value {
    let input = &case.input;
    let d = fresh_dir(&case.name, fl);
    let home = d.join("claude");
    let projects = home.join("projects");
    if flag(input, "absent") {
        fs::create_dir_all(&projects).expect("projects");
    } else {
        write_files(&projects, &json!([input["file"]]));
    }
    let e = env(fl, zone(&input["zone"]), &home);
    match last_turn(&file_path(&projects, &input["file"]), &e) {
        Err(m) => json!({"error": category(&m)}),
        Ok(None) => Value::Null,
        Ok(Some(l)) => turn_value(&l, input.get("fields").is_some()),
    }
}

fn title_case(case: &common::Case, fl: Flavour) -> Value {
    let input = &case.input;
    let d = fresh_dir(&case.name, fl);
    let home = d.join("claude");
    let projects = home.join("projects");
    write_files(&projects, &json!([input["file"]]));
    let e = env(fl, zone(&input["zone"]), &home);
    let p = file_path(&projects, &input["file"]);
    let base = s(&input["file"]["id"]);
    title_value(describe_title(&p, base, &e).as_deref())
}

fn scan_case(case: &common::Case, fl: Flavour) -> Value {
    let input = &case.input;
    let z = zone(&input["zone"]);
    let d = fresh_dir(&case.name, fl);
    let home = d.join("claude");
    let projects = home.join("projects");
    if !flag(input, "noRoot") {
        fs::create_dir_all(&projects).expect("projects");
        write_files(&projects, &input["files"]);
    }
    let e = env(fl, z, &home);
    let hours = input["hours"].as_i64().unwrap_or(168);
    let mut st = CutState::default();
    let mut out = Vec::new();
    for p in input["passes"].as_array().into_iter().flatten() {
        for t in p
            .get("touch")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let tp = find(&projects, s(&t["id"]));
            let add: Vec<String> = t["add"]
                .as_array()
                .into_iter()
                .flatten()
                .map(line)
                .collect();
            if !add.is_empty() {
                let mut old = fs::read(&tp).expect("the transcript");
                old.extend_from_slice((add.join("\n") + "\n").as_bytes());
                fs::write(&tp, old).expect("append");
            }
            set_mtime(&tp, s(&t["mtime"]));
        }
        for x in p
            .get("remove")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            fs::remove_file(find(&projects, s(x))).expect("remove");
        }
        if let Some(add) = p.get("add") {
            write_files(&projects, add);
        }
        let skip: CiSet = strings(&p["skip"]).into_iter().map(|k| (k, ())).collect();
        let pass = Pass::start(instant(s(&p["now"])), z);
        let reads = st.reads;
        let got = scan(&e, pass.wall, hours, &skip, &mut st.cache, &mut st.reads);
        let (rows, error) = match got {
            Ok(r) => (r, Value::Null),
            Err(m) => (Vec::new(), json!(category(&m))),
        };
        let mut keys: Vec<String> = st.cache.keys().map(|k| rel(&projects, k)).collect();
        keys.sort();
        out.push(json!({
            "rows": rows.iter().map(|r| row_value(r, &projects)).collect::<Vec<_>>(),
            "reads": st.reads - reads, "cache": keys, "error": error,
        }));
    }
    json!({"passes": out})
}

fn key_case(case: &common::Case) -> Value {
    let r = &case.input["row"];
    let c = CutOff {
        id: s(&r["id"]).to_string(),
        limit_uuid: s(&r["limitUuid"]).to_string(),
        at: r["atMs"].as_i64(),
        at_ticks: r["atTicks"].as_str().and_then(|t| t.parse().ok()),
        ..CutOff::default()
    };
    json!({"key": cut_key(&c)})
}

fn keep_case(case: &common::Case, fl: Flavour) -> Value {
    let input = &case.input;
    let z = zone(&input["zone"]);
    let rows: Vec<CutOff> = input["rows"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, r)| CutOff {
            id: i.to_string(),
            at: r["atMs"].as_i64(),
            resets_at: r["resetsMs"].as_i64(),
            ..CutOff::default()
        })
        .collect();
    let e = env(fl, z, Path::new("."));
    let pass = Pass::start(instant(s(&input["now"])), z);
    let kept: Vec<i64> = keep(&rows, pass.wall, &e)
        .iter()
        .map(|c| c.id.parse().expect("an index"))
        .collect();
    json!({"kept": kept})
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

/// Rows as their ids' last four characters, so a pass's mismatch reads at a
/// glance.
fn short(v: &Value) -> String {
    match v {
        Value::Array(a) => format!("[{}]", a.iter().map(short).collect::<Vec<_>>().join(",")),
        Value::Object(o) if o.contains_key("limitUuid") && o.contains_key("id") => {
            let id = s(&o["id"]);
            format!("{}@{}", &id[id.len().saturating_sub(4)..], o["atMs"])
        }
        Value::Object(o) => {
            let parts: Vec<String> = o.iter().map(|(k, v)| format!("{k}:{}", short(v))).collect();
            format!("{{{}}}", parts.join(","))
        }
        v => v.to_string(),
    }
}

#[test]
fn the_cut_off_look_reads_as_powershell_does() {
    let mut report = common::Report::new("overlay-cutoff.json");
    for case in common::load("overlay-cutoff") {
        for fl in case.flavours() {
            let got = match s(&case.input["kind"]) {
                "turn" => turn_case(&case, fl),
                "title" => title_case(&case, fl),
                "scan" => scan_case(&case, fl),
                "key" => key_case(&case),
                "keep" => keep_case(&case, fl),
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

// ---------------------------------------------------------------- the look

/// The look over a Claude home written here: [look] pass by pass, as the
/// cycle's step 12 calls it.
struct Rig {
    st: CutState,
    z: Zone,
    e: Env,
    projects: PathBuf,
}

impl Rig {
    fn new(name: &str, fl: Flavour, z: Zone) -> Rig {
        let home = fresh_dir(name, fl).join("claude");
        let projects = home.join("projects");
        fs::create_dir_all(&projects).expect("projects");
        Rig {
            st: CutState::default(),
            z,
            e: env(fl, z, &home),
            projects,
        }
    }

    /// A transcript whose last record the limit stopped, at `at`
    fn put(&self, n: u32, at: &str, mtime: &str, extra: &str) {
        let line = format!(
            "{{\"type\":\"assistant\",\"uuid\":\"lim-{n}\",\"timestamp\":\"{at}\",             \"isApiErrorMessage\":true,\"error\":\"rate_limit\"{extra},\"message\":             {{\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":\"hit your limit\"}}]}}}}"
        );
        let id = format!("0c0c0c0c-0c0c-40c0-80c0-0c0c0c0c{n:04x}");
        write_files(
            &self.projects,
            &json!([{"id": id, "lines": [line], "mtime": mtime}]),
        );
    }

    fn step(&mut self, sig: &str, on: bool, at: &str) -> Option<String> {
        let t = instant(at);
        let pass = Pass::start(t, self.z);
        look(
            &mut self.st,
            sig,
            on,
            &CiSet::new(),
            &pass.wall,
            self.z.wall(t),
            &self.e,
        )
    }

    fn ids(&self) -> Vec<String> {
        self.st
            .scan
            .iter()
            .map(|c| c.id[32..].to_string())
            .collect()
    }
}

fn kst() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).expect("an offset"))
}

fn both() -> [Flavour; 2] {
    [Flavour::Desktop, Flavour::Core]
}

#[test]
fn the_first_pass_looks_and_the_minute_after_waits() {
    for fl in both() {
        let mut r = Rig::new("look-first", fl, kst());
        r.put(1, "2026-10-20T02:00:00.000Z", "2026-10-20T02:30:00Z", "");
        assert_eq!(r.step("s", true, "2026-10-20T03:00:00Z"), None);
        assert_eq!((r.ids(), r.st.reads), (vec!["0001".to_string()], 1));
        // a chat cut off now, unseen until the minute is out
        r.put(2, "2026-10-20T02:50:00.000Z", "2026-10-20T02:55:00Z", "");
        assert_eq!(r.step("s", true, "2026-10-20T03:00:59Z"), None);
        assert_eq!((r.ids().len(), r.st.reads), (1, 1));
        assert_eq!(r.step("s", true, "2026-10-20T03:01:00Z"), None);
        // the first is cached: one read more, not two
        assert_eq!((r.ids().len(), r.st.reads), (2, 2));
    }
}

#[test]
fn a_change_of_sig_looks_at_once() {
    for fl in both() {
        let mut r = Rig::new("look-sig", fl, kst());
        r.put(1, "2026-10-20T02:00:00.000Z", "2026-10-20T02:30:00Z", "");
        r.step("s", true, "2026-10-20T03:00:00Z");
        r.put(2, "2026-10-20T02:50:00.000Z", "2026-10-20T02:55:00Z", "");
        r.step("s2", true, "2026-10-20T03:00:05Z");
        assert_eq!(r.ids().len(), 2);
    }
}

#[test]
fn off_empties_the_scan_and_keeps_the_cache() {
    for fl in both() {
        let mut r = Rig::new("look-off", fl, kst());
        r.put(1, "2026-10-20T02:00:00.000Z", "2026-10-20T02:30:00Z", "");
        r.step("s", true, "2026-10-20T03:00:00Z");
        assert_eq!(r.step("s", false, "2026-10-20T03:00:10Z"), None);
        assert!(r.st.scan.is_empty());
        assert_eq!(r.st.cache.len(), 1);
        // on again once the minute is out: the scan comes back from the
        // cache, nothing read
        r.step("s", true, "2026-10-20T03:01:10Z");
        assert_eq!((r.ids().len(), r.st.reads), (1, 1));
    }
}

#[test]
fn a_throw_keeps_the_old_scan_and_says_so() {
    for fl in both() {
        let mut r = Rig::new("look-throw", fl, kst());
        r.put(1, "2026-10-20T02:00:00.000Z", "2026-10-20T02:30:00Z", "");
        r.step("s", true, "2026-10-20T03:00:00Z");
        r.put(
            2,
            "2026-10-20T02:50:00.000Z",
            "2026-10-20T02:55:00Z",
            ",\"quotaLimits\":{\"resetsAt\":\"abc\"}",
        );
        let e = r.step("s2", true, "2026-10-20T03:00:05Z");
        assert!(
            e.as_deref()
                .is_some_and(|m| m.starts_with("cut off: Cannot convert")),
            "{e:?}"
        );
        assert_eq!(r.ids(), vec!["0001".to_string()]);
    }
}

#[test]
fn rows_age_out_between_looks() {
    for fl in both() {
        let mut r = Rig::new("look-keep", fl, kst());
        r.put(1, "2026-10-20T02:00:00.000Z", "2026-10-20T02:30:00Z", "");
        r.step("s", true, "2026-10-20T03:00:00Z");
        let kept = |at: &str| {
            let p = Pass::start(instant(at), kst());
            keep(&r.st.scan, p.wall, &r.e).len()
        };
        // the cut-off was at 02:00Z: 12 wall hours on is 14:00Z
        assert_eq!(kept("2026-10-20T13:59:00Z"), 1);
        assert_eq!(kept("2026-10-20T14:01:00Z"), 0);
    }
}

#[test]
fn the_fall_back_holds_the_next_look_by_the_wall_clock() {
    let pac = Zone::Change {
        at: instant("2026-11-01T09:00:00Z"),
        before: FixedOffset::east_opt(-7 * 3600).expect("an offset"),
        after: FixedOffset::east_opt(-8 * 3600).expect("an offset"),
    };
    for fl in both() {
        let mut r = Rig::new("look-fall-back", fl, pac);
        r.put(1, "2026-10-31T00:00:00.000Z", "2026-10-31T00:00:00Z", "");
        // 01:59 PDT
        r.step("s", true, "2026-11-01T08:59:00Z");
        assert_eq!(r.ids().len(), 1);
        r.put(2, "2026-10-31T00:10:00.000Z", "2026-10-31T00:10:00Z", "");
        // 01:30 PST, then 01:59 PST: 31 and 60 real minutes on, but the
        // wall is behind or at the look's own
        r.step("s", true, "2026-11-01T09:30:00Z");
        r.step("s", true, "2026-11-01T09:59:00Z");
        assert_eq!(r.ids().len(), 1);
        // 02:00 PST: a wall minute on
        r.step("s", true, "2026-11-01T10:00:00Z");
        assert_eq!(r.ids().len(), 2);
    }
}
