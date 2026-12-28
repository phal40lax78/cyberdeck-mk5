//! native/vectors/overlay-registry.json against [chatq_overlay_collect::registry]:
//! the registry read pass by pass over one cache, one entry's liveness over
//! a fake process, and the cycle's what-runs block pass by pass. Every case
//! under both flavours, on real files in a folder of the target's tmp.

mod common;

use chatq_core::json;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::registry::{self, LiveState, RegistryCache};
use chatq_overlay_collect::sys;
use chatq_overlay_collect::types::{Entry, Proc, Seams};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// .NET ticks at 1970-01-01.
const UNIX_TICKS: i64 = 621_355_968_000_000_000;

fn folder(case: usize, fl: Flavour) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("overlay-registry")
        .join(format!("{case}-{}", common::edition(fl)))
        .join("sessions");
    if d.exists() {
        clear_tree(&d);
        std::fs::remove_dir_all(&d).expect("clear the folder");
    }
    std::fs::create_dir_all(&d).expect("make the folder");
    d
}

fn clear_tree(d: &Path) {
    for f in std::fs::read_dir(d).expect("list").flatten() {
        set_attributes(&f.path(), 0);
    }
}

#[cfg(windows)]
fn set_attributes(p: &Path, attr: u32) {
    use windows::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES, SetFileAttributesW,
    };
    use windows::core::PCWSTR;
    let w: Vec<u16> = p
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let a = if attr == 0 {
        FILE_ATTRIBUTE_NORMAL
    } else {
        FILE_FLAGS_AND_ATTRIBUTES(attr)
    };
    // SAFETY: w is a NUL-terminated UTF-16 path that outlives the call.
    unsafe { SetFileAttributesW(PCWSTR(w.as_ptr()), a) }.expect("set attributes");
}

#[cfg(not(windows))]
fn set_attributes(_p: &Path, _attr: u32) {}

/// Set-NvOverlayRegistryFiles: each op writes, rewrites or deletes one file.
fn apply(dir: &Path, files: &Value) {
    for f in files.as_array().into_iter().flatten() {
        if f.is_null() {
            continue;
        }
        let p = dir.join(f["name"].as_str().expect("a name"));
        if f["delete"].as_bool() == Some(true) {
            set_attributes(&p, 0);
            std::fs::remove_file(&p).expect("delete");
            continue;
        }
        if p.exists() {
            set_attributes(&p, 0);
        }
        let bytes = match f.get("hex").and_then(Value::as_str) {
            Some(h) => common::hex(h),
            None => f["text"].as_str().unwrap_or_default().as_bytes().to_vec(),
        };
        std::fs::write(&p, bytes).expect("write");
        let ticks = f["ticks"].as_i64().expect("ticks");
        let t = UNIX_EPOCH + Duration::from_nanos(((ticks - UNIX_TICKS) * 100) as u64);
        set_mtime(&p, t);
        let mut attr = 0;
        if f["hidden"].as_bool() == Some(true) {
            attr |= 0x2;
        }
        if f["system"].as_bool() == Some(true) {
            attr |= 0x4;
        }
        if attr != 0 {
            set_attributes(&p, attr);
        }
    }
}

fn set_mtime(p: &Path, t: SystemTime) {
    let f = std::fs::OpenOptions::new()
        .write(true)
        .open(p)
        .expect("open");
    f.set_modified(t).expect("set the write time");
}

fn zone_of(input: &Value) -> Zone {
    let off =
        |m: &Value| FixedOffset::east_opt(m.as_i64().unwrap_or(0) as i32 * 60).expect("an offset");
    let o = &input["offsets"];
    match o["at"].as_str() {
        None => Zone::Fixed(off(&o["before"])),
        Some(at) => Zone::Change {
            at: instant(at),
            before: off(&o["before"]),
            after: off(&o["after"]),
        },
    }
}

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .expect("an instant")
        .with_timezone(&Utc)
}

fn proc_of(spec: &Value) -> Proc {
    Proc {
        pid: spec["pid"].as_u64().expect("a pid") as u32,
        parent: spec["parent"].as_u64().unwrap_or(0) as u32,
        name: spec["name"].as_str().unwrap_or_default().to_string(),
        created: spec["start"].as_u64(),
    }
}

/// A raw field as the generator writes it: pwsh 7's `[datetime]` as {date},
/// in Korea's zone, which the generator holds its read cases to.
fn raw(v: &Option<Value>, fl: Flavour) -> Value {
    let v = v.clone().unwrap_or(Value::Null);
    if fl == Flavour::Core
        && let Value::String(s) = &v
    {
        let doc = serde_json::to_vec(&json!({ "v": s })).expect("json");
        let local = FixedOffset::east_opt(9 * 3600).expect("offset");
        if let Some((_, o)) = json::ps_dates_in(&doc, Flavour::Core, local).first() {
            return json!({ "date": o });
        }
    }
    v
}

fn entry_json(e: &Entry, fl: Flavour) -> Value {
    let mut m = Map::new();
    m.insert("pid".into(), json!(e.pid));
    m.insert("sessionId".into(), json!(e.session_id));
    m.insert("cwd".into(), json!(e.cwd));
    m.insert("status".into(), json!(e.status));
    m.insert("waitingFor".into(), raw(&e.waiting_for, fl));
    m.insert("name".into(), json!(e.name));
    m.insert("kind".into(), json!(e.kind));
    m.insert("procStart".into(), raw(&e.proc_start, fl));
    m.insert("startedAt".into(), raw(&e.started_at, fl));
    m.insert("updatedAt".into(), raw(&e.updated_at, fl));
    m.insert("statusUpdatedAt".into(), raw(&e.status_updated_at, fl));
    m.insert("pidDomain".into(), json!(e.pid_domain));
    m.insert("entrypoint".into(), json!(e.entrypoint));
    m.insert("version".into(), json!(e.version));
    if !e.status_word.is_empty() {
        m.insert("statusWord".into(), json!(e.status_word));
    }
    Value::Object(m)
}

fn pids(list: &[Entry]) -> Value {
    json!(list.iter().map(|e| e.pid).collect::<Vec<_>>())
}

fn run_read(case: &Case, n: usize, fl: Flavour) -> Value {
    let dir = folder(n, fl);
    let mut cache = RegistryCache::default();
    let mut out = Vec::new();
    for p in case.input["passes"].as_array().expect("passes") {
        apply(&dir, &p["files"]);
        let got = registry::read_registry(&dir, &mut cache, fl);
        let mut kept: Vec<String> = cache
            .files
            .keys()
            .map(|k| {
                Path::new(k)
                    .file_name()
                    .expect("a leaf")
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        kept.sort();
        out.push(json!({
            "error": got.is_err(),
            "entries": got.unwrap_or_default().iter().map(|e| entry_json(e, fl)).collect::<Vec<_>>(),
            "cached": kept,
        }));
    }
    Value::Array(out)
}

fn run_alive(case: &Case, n: usize, fl: Flavour) -> Result<Value, String> {
    let input = &case.input;
    let dir = folder(n, fl);
    let me = sys::machine_name();
    let text = input["file"]
        .as_str()
        .expect("a file")
        .replace("{SELF}", &me)
        .replace("{self}", &me.to_lowercase());
    std::fs::write(dir.join("1.json"), text).expect("write");
    let e = registry::read_registry(&dir, &mut RegistryCache::default(), fl)
        .map_err(|m| format!("the read threw: {m}"))?
        .into_iter()
        .next()
        .ok_or("the file makes no entry")?;
    let mut procs = HashMap::new();
    if !input["proc"].is_null() {
        let p = proc_of(&input["proc"]);
        procs.insert(p.pid, p);
    }
    let seams = Seams {
        alive: (input["seam"].as_bool() == Some(true)).then(|| Box::new(|_: &Entry| true) as _),
        machine: me,
        ..Seams::real()
    };
    Ok(json!(registry::is_session_alive(
        &e,
        &procs,
        zone_of(input),
        &seams,
        fl
    )))
}

fn run_what_runs(case: &Case, n: usize, fl: Flavour) -> Value {
    let input = &case.input;
    let dir = folder(n, fl);
    let zone = zone_of(input);
    let fakes: Vec<Proc> = input["procs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| !p.is_null())
        .map(proc_of)
        .collect();
    let mut cache = RegistryCache::default();
    let mut st = LiveState::default();
    let mut out = Vec::new();
    for p in input["passes"].as_array().expect("passes") {
        apply(&dir, &p["files"]);
        let alive = p.get("alive").map(|a| {
            a.as_array()
                .expect("pids")
                .iter()
                .map(|x| x.as_i64().expect("a pid") as i32)
                .collect::<Vec<_>>()
        });
        let table = fakes.clone();
        let seams = Seams {
            procs: Box::new(move || Some(table.clone())),
            alive: alive.map(|set| Box::new(move |e: &Entry| set.contains(&e.pid)) as _),
            machine: sys::machine_name(),
            ..Seams::real()
        };
        let wall = zone.wall(instant(p["now"].as_str().expect("now")));
        let (at, sig) = (st.alive_at, st.pid_sig.clone());
        let read = registry::read_registry(&dir, &mut cache, fl);
        let w = registry::what_runs(&mut st, read, wall, zone, &seams, fl);
        let mut held: Vec<String> = w.held.keys().map(str::to_string).collect();
        held.sort();
        out.push(json!({
            "error": w.error.as_deref().is_some_and(|m| m.starts_with("sessions: ")),
            "refreshed": st.alive_at != at || st.pid_sig != sig,
            "entries": pids(&w.entries),
            "alive": pids(&w.alive),
            "live": pids(&w.live),
            "order": pids(&w.order),
            "held": held,
        }));
    }
    Value::Array(out)
}

/// Whether a case writes a file it then marks Hidden or System.
fn sets_attributes(input: &Value) -> bool {
    input["passes"].as_array().is_some_and(|passes| {
        passes
            .iter()
            .flat_map(|p| p["files"].as_array().into_iter().flatten())
            .any(|f| f["hidden"].as_bool() == Some(true) || f["system"].as_bool() == Some(true))
    })
}

#[test]
fn only_the_attribute_case_is_left_out_off_windows() {
    let left = common::load("overlay-registry")
        .into_iter()
        .filter(|c| sets_attributes(&c.input))
        .count();
    assert_eq!(left, 1);
}

#[test]
fn every_registry_case_answers_as_powershell_does() {
    let cases = common::load("overlay-registry");
    let mut r = Report::new("overlay-registry");
    for (n, case) in cases.iter().enumerate() {
        // Hidden and System are Windows' attributes: the harness sets none
        // elsewhere
        if cfg!(not(windows)) && sets_attributes(&case.input) {
            continue;
        }
        for fl in case.flavours() {
            match case.input["kind"].as_str() {
                Some("read") => r.check(case, fl, &run_read(case, n, fl)),
                Some("alive") => match run_alive(case, n, fl) {
                    Ok(v) => r.check(case, fl, &v),
                    Err(m) => r.fail(case, fl, m),
                },
                Some("whatruns") => r.check(case, fl, &run_what_runs(case, n, fl)),
                k => r.fail(case, fl, format!("no such kind: {k:?}")),
            }
        }
    }
    r.finish();
}
