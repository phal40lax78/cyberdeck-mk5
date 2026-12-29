//! What a delete, an archive or a run writes to data/ for the extension to
//! read: the reload request ([write_request]) and the signal file's requests
//! ([save_request], [read_requests]), moved out of the overlay collector so
//! chatqd can write a run's request too.
//!
//! The JSON text differs by engine (Windows PowerShell 5.1 escapes `'`,
//! `<`, `>` and `&`; this and pwsh 7 do not), so two writers give the same
//! request by its parsed value and key order, not by its bytes.

use crate::fsx;
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_in};
use serde_json::{Map, Value, json};
use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::BuildHasher;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How many earlier requests a request carries, and how old at most
/// (`ChatSignalCarryMax`, `ChatSignalCarrySeconds`).
/// N has no limit, so this is only a bound on the file: 100 runs ending
/// within a minute each keep their request and its 30 s show-hold. Fewer than
/// extension.js's `SEEN_KEEP`, or a request still carried would be forgotten
/// there and asked again.
pub const CARRY_MAX: usize = 99;
pub const CARRY_SECONDS: i64 = 60;
/// The data lock: tries for this long.
pub const LOCK_FOR: Duration = Duration::from_secs(3);

/// What [write_reload] is given: a delete's or an archive's request, where
/// `away` stays null (not judged) and no chat is named.
#[derive(Clone, Debug)]
pub struct Reload<'a> {
    pub kind: &'a str,
    pub cwd: &'a str,
    pub title: &'a str,
    pub busy: bool,
    /// the tabs to close, as entries
    pub close_tabs: Vec<Value>,
}

/// What [write_request] is given: `busy` and `away` are `None`
/// for "not judged". A string left empty is a
/// parameter not given. `Default` is all of them not given, so a caller
/// names only what it passes.
#[derive(Clone, Debug, Default)]
pub struct Request<'a> {
    pub kind: &'a str,
    pub cwd: &'a str,
    pub title: &'a str,
    pub busy: Option<bool>,
    pub away: Option<bool>,
    /// `-SessionId`: names the chat, and with it the fields below
    pub session_id: &'a str,
    /// `-ConfigHome`: the Claude home the chat lives under
    pub config_home: &'a str,
    /// `-OldProcess`: what became of the chat's old process
    pub old_process: &'a str,
    /// `-HostPids`: the VS Code windows that held the chat
    pub host_pids: &'a [i32],
    /// `-HandoverPids`: the windows a handover asked to close the chat's
    /// tab, named when `host_pids` has no pid
    pub handover_pids: &'a [i32],
    /// `-Transcript`
    pub transcript: &'a str,
    /// `-Auto`: the run was auto-continue's
    pub auto: bool,
    /// `-JobId`: the run's job
    pub job_id: &'a str,
    /// `-CloseTabs`
    pub close_tabs: Vec<Value>,
}

/// A random word: std's hasher keys are the OS's, so the same input gives
/// another word each time.
pub fn noise() -> u64 {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    RandomState::new().hash_one(t)
}

/// A v4 GUID, `[guid]::NewGuid().ToString()`.
pub fn guid() -> String {
    let x = (u128::from(noise()) << 64) | u128::from(noise());
    // version 4 in the 13th digit, variant 10xx in the 17th
    let x = (x & !(0xFu128 << 76)) | (4u128 << 76);
    let x = (x & !(0x3u128 << 62)) | (0x2u128 << 62);
    let h = format!("{x:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// The reload request for a delete or an archive (`away` stays null: not
/// judged) to `path`, with [save_request]'s carry of the few before it. The
/// fields run in order: id, kind, cwd, title, busy, away, closeTabs when
/// there are any, at.
/// at.
pub fn write_reload(path: &Path, lock: &Path, r: &Reload, now: Instant, zone: Zone, fl: Flavour) {
    let q = Request {
        kind: r.kind,
        cwd: r.cwd,
        title: r.title,
        busy: Some(r.busy),
        close_tabs: r.close_tabs.clone(),
        ..Request::default()
    };
    write_request(path, lock, &q, now, zone, fl);
}

/// The whole of a reload request: id, kind,
/// cwd, title (always a string), busy, away; with a session id, then
/// sessionId, home (null when empty), oldProcess (`none` when empty),
/// hostPids (`host_pids` without its zeros, else `handover_pids` without
/// its), file (only when `transcript` is not empty), auto (only when true)
/// and jobId (only when not empty); then closeTabs when there are any, then
/// at. The request is saved by [save_request].
pub fn write_request(path: &Path, lock: &Path, q: &Request, now: Instant, zone: Zone, fl: Flavour) {
    let flag = |b: Option<bool>| b.map_or(Value::Null, Value::Bool);
    let mut req = Map::new();
    req.insert("id".into(), json!(guid()));
    req.insert("kind".into(), json!(q.kind));
    req.insert("cwd".into(), json!(q.cwd));
    req.insert("title".into(), json!(q.title));
    req.insert("busy".into(), flag(q.busy));
    req.insert("away".into(), flag(q.away));
    if !q.session_id.is_empty() {
        req.insert("sessionId".into(), json!(q.session_id));
        req.insert(
            "home".into(),
            if q.config_home.is_empty() {
                Value::Null
            } else {
                json!(q.config_home)
            },
        );
        req.insert(
            "oldProcess".into(),
            json!(if q.old_process.is_empty() {
                "none"
            } else {
                q.old_process
            }),
        );
        // `[int[]]@($HostPids | Where-Object { $_ })`: the zeros dropped,
        // and always a list, one pid too
        let nonzero = |p: &[i32]| p.iter().copied().filter(|x| *x != 0).collect::<Vec<_>>();
        let mut hp = nonzero(q.host_pids);
        if hp.is_empty() {
            hp = nonzero(q.handover_pids);
        }
        req.insert("hostPids".into(), json!(hp));
        if !q.transcript.is_empty() {
            req.insert("file".into(), json!(q.transcript));
        }
        if q.auto {
            req.insert("auto".into(), json!(true));
        }
        if !q.job_id.is_empty() {
            req.insert("jobId".into(), json!(q.job_id));
        }
    }
    if !q.close_tabs.is_empty() {
        req.insert("closeTabs".into(), Value::Array(q.close_tabs.clone()));
    }
    req.insert("at".into(), json!(stamp_in(now, zone)));
    save_request(path, lock, req, now, zone, fl);
}

/// The request whole, and under
/// `earlier` the few written just before it, oldest first - at most [CARRY_MAX], none
/// older than a minute at `now`, none with its id. data/signal.lock is held
/// from the read to the write, so two writers never drop each other's;
/// not had within 3 s, the request is written alone.
pub fn save_request(
    path: &Path,
    lock: &Path,
    req: Map<String, Value>,
    now: Instant,
    zone: Zone,
    fl: Flavour,
) {
    let held = fsx::lock_for(lock, LOCK_FOR);
    let mut o = req.clone();
    if held.is_some() {
        let cut = now - chrono::Duration::seconds(CARRY_SECONDS);
        let id = to_ps_string(req.get("id"));
        let mut keep: Vec<Value> = read_requests(path)
            .into_iter()
            .filter(|e| {
                date_of_in(get(Some(e), "at"), fl, zone).is_some_and(|at| at >= cut)
                    && !ieq(&to_ps_string(get(Some(e), "id")), &id)
            })
            .collect();
        if keep.len() > CARRY_MAX {
            keep.drain(..keep.len() - CARRY_MAX);
        }
        if !keep.is_empty() {
            o.insert("earlier".into(), Value::Array(keep));
        }
    }
    // the extension reads it whole, and JSON.parse takes
    // no BOM; a failure is no error
    let _ = fsx::save_text(path, &Value::Object(o).to_string());
    drop(held);
}

/// A signal file's requests, oldest
/// first - those under `earlier` that are objects with an id, then the
/// file's own without it. A file that is not one JSON object is none.
pub fn read_requests(path: &Path) -> Vec<Value> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let raw = text.trim_start_matches('\u{FEFF}').trim();
    if !raw.starts_with('{') {
        return Vec::new();
    }
    let Ok(Value::Object(top)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    match top.get("earlier") {
        Some(Value::Array(a)) => out.extend(a.iter().cloned()),
        Some(one) => out.push(one.clone()),
        None => {}
    }
    out.retain(|e| e.is_object() && truthy(get(Some(e), "id")));
    // each one's own carry is not carried again
    for e in &mut out {
        if let Value::Object(m) = e {
            m.retain(|k, _| !k.eq_ignore_ascii_case("earlier"));
        }
    }
    let mut own = top;
    own.retain(|k, _| !k.eq_ignore_ascii_case("earlier"));
    out.push(Value::Object(own));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, Utc};
    use std::path::PathBuf;

    fn dir(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-signals")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn zone() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(0).unwrap())
    }

    /// The request `q` written to a new folder, as the file holds it.
    fn written(name: &str, q: &Request) -> Map<String, Value> {
        let d = dir(name);
        let (path, lock) = (d.join("reload.json"), d.join("signal.lock"));
        write_request(&path, &lock, q, Utc::now(), zone(), Flavour::Core);
        match serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap() {
            Value::Object(m) => m,
            other => panic!("not an object: {other}"),
        }
    }

    fn keys(m: &Map<String, Value>) -> Vec<&str> {
        m.keys().map(String::as_str).collect()
    }

    #[test]
    fn a_request_with_no_chat_runs_id_kind_cwd_title_busy_away_at() {
        let m = written(
            "plain",
            &Request {
                kind: "deleted",
                cwd: "C:/p",
                busy: Some(false),
                ..Request::default()
            },
        );
        assert_eq!(
            keys(&m),
            ["id", "kind", "cwd", "title", "busy", "away", "at"]
        );
        // `[string]$Title` makes a null an empty string
        assert_eq!(m["title"], "");
        assert_eq!(m["busy"], false);
        assert_eq!(m["away"], Value::Null);
        assert_eq!(m["id"].as_str().unwrap().len(), 36);
    }

    #[test]
    fn a_chat_adds_its_fields_after_away_and_before_at() {
        let m = written(
            "chat",
            &Request {
                kind: "ran",
                cwd: "C:/p",
                title: "t",
                busy: Some(true),
                away: Some(true),
                session_id: "S1",
                config_home: "C:/h",
                old_process: "ended",
                host_pids: &[0, 11, 12],
                transcript: "C:/p/s.jsonl",
                auto: true,
                job_id: "j1",
                close_tabs: vec![json!({ "sessionId": "S1" })],
                ..Request::default()
            },
        );
        assert_eq!(
            keys(&m),
            [
                "id",
                "kind",
                "cwd",
                "title",
                "busy",
                "away",
                "sessionId",
                "home",
                "oldProcess",
                "hostPids",
                "file",
                "auto",
                "jobId",
                "closeTabs",
                "at"
            ]
        );
        assert_eq!(m["home"], "C:/h");
        assert_eq!(m["oldProcess"], "ended");
        assert_eq!(m["hostPids"], json!([11, 12]));
        assert_eq!(m["file"], "C:/p/s.jsonl");
        assert_eq!(m["auto"], true);
        assert_eq!(m["jobId"], "j1");
        assert_eq!(m["away"], true);
    }

    #[test]
    fn a_chat_with_nothing_given_has_its_defaults_and_none_of_the_optional_keys() {
        let m = written(
            "bare",
            &Request {
                kind: "ran",
                session_id: "S1",
                ..Request::default()
            },
        );
        assert_eq!(
            keys(&m),
            [
                "id",
                "kind",
                "cwd",
                "title",
                "busy",
                "away",
                "sessionId",
                "home",
                "oldProcess",
                "hostPids",
                "at"
            ]
        );
        assert_eq!(m["busy"], Value::Null);
        assert_eq!(m["home"], Value::Null);
        assert_eq!(m["oldProcess"], "none");
        assert_eq!(m["hostPids"], json!([]));
    }

    #[test]
    fn host_pids_fall_back_to_the_handover_pids_when_it_has_none_but_zeros() {
        let m = written(
            "handover",
            &Request {
                kind: "ran",
                session_id: "S1",
                host_pids: &[0, 0],
                handover_pids: &[0, 7],
                ..Request::default()
            },
        );
        assert_eq!(m["hostPids"], json!([7]));
        let m = written(
            "hosts-win",
            &Request {
                kind: "ran",
                session_id: "S1",
                host_pids: &[5],
                handover_pids: &[7],
                ..Request::default()
            },
        );
        assert_eq!(m["hostPids"], json!([5]));
    }

    #[test]
    fn no_chat_leaves_the_chat_fields_out_whatever_is_passed() {
        let m = written(
            "nosid",
            &Request {
                kind: "ran",
                config_home: "C:/h",
                host_pids: &[9],
                transcript: "x",
                auto: true,
                job_id: "j",
                ..Request::default()
            },
        );
        assert_eq!(
            keys(&m),
            ["id", "kind", "cwd", "title", "busy", "away", "at"]
        );
    }

    #[test]
    fn close_tabs_come_only_when_there_are_any() {
        let m = written(
            "tabs",
            &Request {
                kind: "deleted",
                close_tabs: vec![json!({ "hostPid": 1 })],
                ..Request::default()
            },
        );
        assert_eq!(
            keys(&m),
            [
                "id",
                "kind",
                "cwd",
                "title",
                "busy",
                "away",
                "closeTabs",
                "at"
            ]
        );
    }

    #[test]
    fn write_reload_is_a_request_with_busy_and_no_chat() {
        let d = dir("reload");
        let (path, lock) = (d.join("reload.json"), d.join("signal.lock"));
        let r = Reload {
            kind: "archived",
            cwd: "C:/p",
            title: "t",
            busy: true,
            close_tabs: Vec::new(),
        };
        write_reload(&path, &lock, &r, Utc::now(), zone(), Flavour::Core);
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["kind"], "archived");
        assert_eq!(v["busy"], true);
        assert_eq!(v["away"], Value::Null);
        assert!(v.get("sessionId").is_none());
    }

    #[test]
    fn the_next_request_carries_the_one_before_it() {
        let d = dir("carry");
        let (path, lock) = (d.join("reload.json"), d.join("signal.lock"));
        let q = Request {
            kind: "ran",
            ..Request::default()
        };
        for _ in 0..CARRY_MAX + 2 {
            write_request(&path, &lock, &q, Utc::now(), zone(), Flavour::Core);
        }
        let all = read_requests(&path);
        // the carry holds at most CARRY_MAX, and the request is one more
        assert_eq!(all.len(), CARRY_MAX + 1);
        let ids: Vec<_> = all.iter().map(|e| e["id"].as_str().unwrap()).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len());
    }

    #[test]
    fn a_lock_not_had_writes_the_request_alone() {
        let d = dir("alone");
        let (path, lock) = (d.join("reload.json"), d.join("signal.lock"));
        let q = Request {
            kind: "ran",
            ..Request::default()
        };
        write_request(&path, &lock, &q, Utc::now(), zone(), Flavour::Core);
        let held = fsx::try_lock(&lock).unwrap();
        write_request(&path, &lock, &q, Utc::now(), zone(), Flavour::Core);
        drop(held);
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(v.get("earlier").is_none());
    }

    #[test]
    fn past_the_carry_the_oldest_go_first_and_the_files_own_is_read_last() {
        let d = dir("order");
        let (path, lock) = (d.join("reload.json"), d.join("signal.lock"));
        let q = Request {
            kind: "ran",
            ..Request::default()
        };
        let mut written = Vec::new();
        for _ in 0..CARRY_MAX + 4 {
            write_request(&path, &lock, &q, Utc::now(), zone(), Flavour::Core);
            let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            written.push(v["id"].clone());
        }
        let read: Vec<Value> = read_requests(&path)
            .iter()
            .map(|e| e["id"].clone())
            .collect();
        assert_eq!(read, written[3..]);
    }

    fn asked(id: &str, kind: &str) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("id".into(), id.into());
        m.insert("kind".into(), kind.into());
        m.insert("sessionId".into(), "s-1".into());
        m.insert("at".into(), crate::time::stamp_utc(Utc::now()).into());
        m
    }

    #[test]
    fn a_writer_that_finds_the_lock_held_waits_and_keeps_the_holders_request() {
        let d = dir("waits");
        let (path, lock) = (d.join("open-request"), d.join("signal.lock"));
        let held = fsx::try_lock(&lock).unwrap();
        let first = asked("first", "open");
        let text = Value::Object(first.clone()).to_string();
        let theirs = path.clone();
        let holder = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            fs::write(theirs, text).unwrap();
            drop(held);
        });
        let second = asked("second", "watch");
        save_request(&path, &lock, second, Utc::now(), zone(), Flavour::Core);
        holder.join().unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        // the watch is the file, the open carried whole under earlier
        assert_eq!((&v["id"], &v["kind"]), (&"second".into(), &"watch".into()));
        assert_eq!(v["earlier"], Value::Array(vec![Value::Object(first)]));
    }
}
