//! The open and watch requests the chip's native open writes. PowerShell
//! twins in [src/chatrm.ps1]: Write-ChatOpenRequest, Write-ChatWatchRequest
//! and Read-ChatRunState; [run_hosts] is one of the two conditions
//! Show-ChatFresh ([src/live-chats.ps1]) holds inline, [running_job] (now
//! chatq_core::fresh's, re-exported here) the other.
//!
//! Both requests go to data/open-request through [save_request], which
//! carries the few written just before them. The keys run in the order
//! PowerShell writes them (`serde_json` keeps it, `preserve_order`).

use std::fs;
use std::path::{Path, PathBuf};

use chatq_core::json::{eq_str, get, ieq, parse_tolerant_in, ps_return, to_ps_string, truthy};
use chatq_core::time::{Flavour, Instant, Zone, stamp_in};
use serde_json::{Map, Value, json};

use crate::judge::Old;
use crate::remove::store::{guid, save_request};

/// [Show-ChatFresh](src/live-chats.ps1)'s running-job condition, ported in
/// chatq_core::fresh with the rest of it.
pub use chatq_core::fresh::running_job;

/// What [write_open] is given: Write-ChatOpenRequest's parameters. `busy`
/// is not one: the chip leaves it null, it judges nothing.
pub struct Open<'a> {
    pub sid: &'a str,
    pub cwd: &'a str,
    pub title: &'a str,
    pub home: &'a str,
    pub old: Old,
    pub host_pids: &'a [i32],
    pub file: Option<&'a Path>,
}

/// `[int[]]@($HostPids | Where-Object { $_ })`: the zeros dropped, and
/// always a list, one pid too.
fn pids(p: &[i32]) -> Value {
    Value::Array(p.iter().filter(|x| **x != 0).map(|x| json!(x)).collect())
}

/// `$(if ($ConfigHome) { $ConfigHome } else { $null })`
fn home_of(h: &str) -> Value {
    if h.is_empty() { Value::Null } else { json!(h) }
}

/// [Write-ChatOpenRequest](src/chatrm.ps1): show this chat in the window
/// that has it. `file` only with a transcript. The request's id, which the
/// chip waits for a window to answer ([crate::resume]).
pub fn write_open(
    path: &Path,
    lock: &Path,
    r: &Open,
    now: Instant,
    zone: Zone,
    fl: Flavour,
) -> String {
    let mut req = Map::new();
    let id = guid();
    req.insert("id".into(), json!(id));
    req.insert("kind".into(), json!("open"));
    req.insert("sessionId".into(), json!(r.sid));
    req.insert("cwd".into(), json!(r.cwd));
    req.insert("title".into(), json!(r.title));
    req.insert("home".into(), home_of(r.home));
    req.insert("busy".into(), Value::Null);
    req.insert("oldProcess".into(), json!(r.old.word()));
    req.insert("hostPids".into(), pids(r.host_pids));
    if let Some(f) = r.file.filter(|f| !f.as_os_str().is_empty()) {
        req.insert("file".into(), json!(f.to_string_lossy()));
    }
    req.insert("at".into(), json!(stamp_in(now, zone)));
    save_request(path, lock, req, now, zone, fl);
    id
}

/// What [write_new] is given: only the folder. A new chat is an empty tab, so
/// there is no session, title or prompt to carry.
pub struct NewChat<'a> {
    pub cwd: &'a str,
}

/// A new, empty chat tab in the window on `cwd` (extension.js `checkNewChat`).
/// `kind` is `newchat`, not `new`: `checkOne` of reload-request already uses
/// `new` for a run's new chat. No PowerShell twin, so no overlay-request
/// vector. The request's id, which the chip waits for a window to answer.
pub fn write_new(
    path: &Path,
    lock: &Path,
    r: &NewChat,
    now: Instant,
    zone: Zone,
    fl: Flavour,
) -> String {
    let mut req = Map::new();
    let id = guid();
    req.insert("id".into(), json!(id));
    req.insert("kind".into(), json!("newchat"));
    req.insert("cwd".into(), json!(r.cwd));
    req.insert("at".into(), json!(stamp_in(now, zone)));
    save_request(path, lock, req, now, zone, fl);
    id
}

/// What [write_watch] is given.
pub struct Watch<'a> {
    pub sid: &'a str,
    pub cwd: &'a str,
    pub title: &'a str,
    pub home: &'a str,
    pub job_id: &'a str,
    /// the job's own `seq`, as it has it
    pub seq: &'a Value,
    pub host_pids: &'a [i32],
}

/// [Write-ChatWatchRequest](src/chatrm.ps1): the open request's file and
/// targeting, for the live view of the run a queued prompt is going into.
pub fn write_watch(path: &Path, lock: &Path, r: &Watch, now: Instant, zone: Zone, fl: Flavour) {
    let mut req = Map::new();
    req.insert("id".into(), json!(guid()));
    req.insert("kind".into(), json!("watch"));
    req.insert("sessionId".into(), json!(r.sid));
    req.insert("jobId".into(), json!(r.job_id));
    req.insert("seq".into(), r.seq.clone());
    req.insert("cwd".into(), json!(r.cwd));
    req.insert("title".into(), json!(r.title));
    req.insert("home".into(), home_of(r.home));
    req.insert("hostPids".into(), pids(r.host_pids));
    req.insert("at".into(), json!(stamp_in(now, zone)));
    save_request(path, lock, req, now, zone, fl);
}

/// [Read-ChatRunState](src/chatrm.ps1): data/run-state as the watcher last
/// wrote it, or None. One read, no retry: a file mid-write is None, as it
/// is there. The BOMs are trimmed as `TrimStart([char]0xFEFF)` trims them,
/// all of them.
pub fn read_run_state(path: &Path, fl: Flavour) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    let mut body = bytes.as_slice();
    while let Some(rest) = body.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        body = rest;
    }
    ps_return(parse_tolerant_in(body, fl).value, fl)
}

/// [Read-ChatRunState](src/chatrm.ps1) `-JobId`: the job's own file,
/// `data/run-states/<jobId>.json`, else the slot `data/run-state` if it names
/// that job (case-blind). A text that is no object is no run-state.
/// Deferred: DEFERRED.md "The legacy run-state slot".
pub fn read_run_state_for(data: &Path, job_id: &str, fl: Flavour) -> Option<Value> {
    let one = |p: PathBuf| read_run_state(&p, fl).filter(Value::is_object);
    one(data.join("run-states").join(format!("{job_id}.json"))).or_else(|| {
        one(data.join("run-state")).filter(|s| ieq(&to_ps_string(get(Some(s), "jobId")), job_id))
    })
}

/// `[int]` of one `hostPids` item the way `[int[]]` takes it: a number
/// (rounded), or text that is one. None for what the cast refuses.
fn as_int(v: &Value) -> Option<i32> {
    match v {
        Value::Number(n) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f.round_ties_even() as i64))
            .and_then(|i| i32::try_from(i).ok()),
        Value::String(s) => s.trim().parse::<i32>().ok(),
        _ => None,
    }
}

/// The windows a run's handover asked, from Show-ChatFresh's chip branch:
/// `hostPids` of the run state, zeros dropped, only while it is `job_id`'s
/// and in phase `handover` or `running` (both case-blind). Otherwise none.
pub fn run_hosts(rs: Option<&Value>, job_id: &str) -> Vec<i32> {
    let Some(rs) = rs else { return Vec::new() };
    let phase = get(Some(rs), "phase");
    if !ieq(&to_ps_string(get(Some(rs), "jobId")), job_id)
        || !(eq_str(phase, "handover") || eq_str(phase, "running"))
    {
        return Vec::new();
    }
    let items: Vec<&Value> = match get(Some(rs), "hostPids") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(one) => vec![one],
        None => Vec::new(),
    };
    items
        .into_iter()
        .filter(|x| truthy(Some(x)))
        .filter_map(as_int)
        .collect()
}
