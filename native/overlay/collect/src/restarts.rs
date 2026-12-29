//! The chats a VS Code window's restart cut off, read from the host-work
//! notes the host writes (`data/host-work/<host pid>.json`, never
//! `host-work-shadow`): the cut-offs, why the host ended, a turn left
//! owing, a stop by your hand and the ask marks. The pass runs it on the
//! cut-off look's cadence ([crate::cycle]). Vector:
//! native/vectors/overlay-restartrows.json.
//!
//! A pruning look (a host's own pass) keeps four things in the note it
//! reads: the host's `goneAt`, its `cause`, a chat's `heldAt`, and which
//! chats are still in it (one it has decided on is taken out for good). A
//! look that only reads takes each from the note where it is written there
//! and holds it in [RestartState] where not, for as long as the note is the
//! same (its `at`). A host whose pass does not prune (no ask) sets `goneAt`
//! afresh every look and drops nothing, which this does not: its rows'
//! `since` then drift apart.
//!
//! Not ported: a note's `-Once`.
//!
//! Every time compared is a local wall-clock time.

use crate::background::{
    BackgroundCache, ScanState, TaskKind, entry_start, min_wall, select_open, session_dir,
};
use crate::cutoff::{Last, cut_key, describe_title, last_turn, sort_newest, to_int};
use crate::recent::ticks_of;
use crate::tail::wide_bom_text;
use crate::types::{CiMap, CiSet, CutOff, Entry, Env, JobView, RestartTask, Seams, ms_of_wall};
use chatq_core::fsx::read_json;
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::time::{Instant, Zone, date_of_in};
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, Utc};
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// A note older than this, in hours, is not looked at
const NOTE_HOURS: i64 = 12;
/// A process that outlived the host is
/// dropped when a look this much later still finds one
const HELD_S: i64 = 60;
/// The chats of a note wait this long
/// for VS Code's log to say why the host went
const CAUSE_WAIT_S: i64 = 30;
/// A late exit line, written this long after
const LOG_LAG_S: i64 = 5;
/// No cause found two minutes after the host went: none ever comes
const CAUSE_GIVE_UP_S: i64 = 120;
static NOTE_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+$").expect("note name"));
static SID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9A-Za-z-]+$").expect("sid"));
static LOG_DIR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^\d{8}T\d{6}$").expect("log folder"));
static LOG_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d\.\d{3}) \[\w+\] (.*?)\r?$").expect("log line")
});
static HOST_EXIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^Extension host with pid (\d+) exited with code: (\S+?),").expect("host exit")
});
static RENDERER_GONE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)renderer process gone \(reason: ([\w-]+)").expect("renderer gone")
});
static COMMAND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^<(command-name|command-message|local-command-stdout|local-command-stderr)>")
        .expect("command record")
});

// ---------------------------------------------------------------- state

/// What a transcript said, at its length and time (`$Cache[$ck].Look`).
#[derive(Clone, Debug)]
struct Look {
    sig: String,
    /// `Last`: None where the tail could not be read
    last: Option<Last>,
    /// `Tasks`: None until read
    tasks: Option<Vec<RestartTask>>,
    /// `Title`
    title: Option<String>,
    /// `Exit` and `ExitRead`: the host's exit line's time, read once, and only
    /// for a chat whose last message is a stop (`Some(None)`: read, none logged)
    exit: Option<Option<NaiveDateTime>>,
}

/// What PowerShell would have written into one note.
#[derive(Clone, Debug, Default)]
struct Mem {
    /// the note's `at` this is for
    at: Option<Instant>,
    /// `goneAt`
    gone: Option<NaiveDateTime>,
    /// `cause`
    cause: Option<String>,
    /// a chat's `heldAt`, by session id
    held: CiMap<NaiveDateTime>,
    /// the chats a pruning look took out of the note, by session id: what
    /// the vectors' `-Prune` look does, and a host's own pass (`WantAsk`)
    /// too. A look that does not prune (no ask) re-decides such a chat in
    /// PowerShell, which this does not
    dropped: CiMap<()>,
}

/// `$Ctx.RestartScan`, `RestartCache`, and the note fields kept in memory.
#[derive(Default)]
pub struct RestartState {
    /// `RestartScan`: the last look's rows
    pub scan: Vec<CutOff>,
    /// `RestartCache`, by `"<host pid>|<session id>"`
    cache: CiMap<Look>,
    /// by note name
    mem: BTreeMap<String, Mem>,
}

/// What one look is given.
pub struct Inputs<'a> {
    /// the folder of the notes
    pub dir: &'a Path,
    /// the live registry entries
    pub live: &'a [Entry],
    /// `-Asked`
    pub asked: &'a CiSet,
    /// `-Jobs`
    pub jobs: &'a [JobView],
    /// `-Now`, the pass's wall time
    pub now: NaiveDateTime,
    /// whether the host is alive
    pub host_alive: &'a dyn Fn(i32, Option<Instant>) -> bool,
    /// `-Prune`, the host's own look: the note is written back with what the
    /// look decided (`goneAt`, `cause`, a chat's `heldAt`, the chats still
    /// undecided) and deleted once none is left or it is over 12 h old. A
    /// look that must not touch the notes leaves it off
    pub prune: bool,
}

/// What a look found.
#[derive(Debug, Default)]
pub struct Found {
    /// the rows, newest first
    pub rows: Vec<CutOff>,
    /// a note waits for VS Code's log (`$pending.Count`): looked at again
    /// in two seconds
    pub pending: bool,
}

// ---------------------------------------------------------------- the last turn

/// The last message is you stopping the chat.
pub fn stopped_by_hand(l: &Last) -> bool {
    ieq(&l.kind, "user")
        && l.text
            .trim_start()
            .to_lowercase()
            .starts_with("[request interrupted")
}

/// Whether the last message is
/// the restart's own interrupt - Claude Code's "[Request interrupted by
/// user for tool use]" record, written when the host was killed under a question or a tool
/// permission - not you stopping the chat: within 5 s before the host's
/// exit line in VS Code's log, or up to 1 s after. `exit` is [exit_time];
/// None, no exit line known: not one. `zone` turns the record's UTC
/// time into the log's local wall time.
/// Deferred: DEFERRED.md "Continue the chats a reload stopped"
pub fn restart_own_interrupt(l: &Last, exit: Option<NaiveDateTime>, zone: Zone) -> bool {
    let (Some(exit), Some(at)) = (exit, l.at) else {
        return false;
    };
    // Only the "for tool use" form: Esc on a plain streaming reply writes
    // "[Request interrupted by user]", which is you stopping it.
    if !stopped_by_hand(l)
        || !l
            .text
            .trim_start()
            .to_lowercase()
            .starts_with("[request interrupted by user for tool use")
    {
        return false;
    }
    let d = (zone.wall(at) - exit).num_milliseconds();
    (-5000..=1000).contains(&d)
}

/// The last message owes an answer.
pub fn restart_mid(l: &Last) -> bool {
    if ieq(&l.kind, "assistant") {
        return ieq(&l.stop_reason, "tool_use");
    }
    if !ieq(&l.kind, "user") {
        return false;
    }
    !(stopped_by_hand(l) || COMMAND.is_match(l.text.trim_start()))
}

// ---------------------------------------------------------------- the host's end

/// `[datetime]::ParseExact(.., 'yyyy-MM-dd HH:mm:ss.fff', Invariant)`: None
/// where it throws.
fn log_time(s: &str) -> Option<NaiveDateTime> {
    if !s.is_ascii() || s.len() != 23 {
        return None;
    }
    let n = |a: usize, b: usize| s[a..b].parse::<u32>().ok();
    let year = i32::try_from(n(0, 4)?).ok().filter(|y| *y >= 1)?;
    NaiveDate::from_ymd_opt(year, n(5, 7)?, n(8, 10)?)?.and_hms_milli_opt(
        n(11, 13)?,
        n(14, 16)?,
        n(17, 19)?,
        n(20, 23)?,
    )
}

/// VS Code's log folders: the seam's, else `%APPDATA%\Code\logs` and
/// `Code - Insiders` on Windows.
fn log_roots(seams: &Seams) -> Vec<PathBuf> {
    if let Some(r) = &seams.code_logs {
        return r.clone();
    }
    match std::env::var("APPDATA") {
        Ok(a) if seams.is_windows && !a.is_empty() => ["Code", "Code - Insiders"]
            .iter()
            .map(|n| Path::new(&a).join(n).join("logs"))
            .collect(),
        _ => Vec::new(),
    }
}

/// Why the extension host `hp`
/// ended between `from` and `to`, as VS Code's own log tells it: `oom`,
/// `crash`, `pending` while the log has yet to say, else an empty string.
/// Never fails.
pub fn end_cause(
    hp: i32,
    from: NaiveDateTime,
    to: NaiveDateTime,
    seams: &Seams,
    env: &Env,
) -> String {
    host_end(hp, from, to, seams, env, &mut None).unwrap_or_default()
}

/// The time of host
/// `hp`'s own exit line in VS Code's log, between `from` and `to`, as a
/// local wall time; None where none is logged (yet). What
/// [restart_own_interrupt] measures an interrupt against.
pub fn exit_time(
    hp: i32,
    from: NaiveDateTime,
    to: NaiveDateTime,
    seams: &Seams,
    env: &Env,
) -> Option<NaiveDateTime> {
    let mut at = None;
    let _ = host_end(hp, from, to, seams, env, &mut at);
    at
}

/// [end_cause], None where the read fails. `exit_at` takes the
/// host's exit line's time as soon as the log is read, whatever the answer;
/// left as it was where the read throws.
fn host_end(
    hp: i32,
    from: NaiveDateTime,
    to: NaiveDateTime,
    seams: &Seams,
    env: &Env,
    exit_at: &mut Option<NaiveDateTime>,
) -> Option<String> {
    if hp <= 0 {
        return Some(String::new());
    }
    let crash_rx = Regex::new(&format!(
        r"(?i)type: extensionHost, pid: {hp}\]: crashed with code"
    ))
    .ok()?;
    let mut exit: Option<NaiveDateTime> = None;
    let mut code = String::new();
    let mut crashed = false;
    let mut gone: Vec<(NaiveDateTime, String)> = Vec::new();
    let mut ends: Vec<NaiveDateTime> = Vec::new();
    let mut logs = false;
    for root in log_roots(seams) {
        let mut dirs: Vec<(String, PathBuf)> = fs::read_dir(&root)
            .map(|d| {
                d.flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                    .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
                    .collect()
            })
            .unwrap_or_default();
        // Get-ChildItem lists a folder in the file system's order
        dirs.sort_by_key(|(n, _)| n.to_uppercase());
        for (name, dir) in dirs {
            if !LOG_DIR.is_match(&name) {
                continue;
            }
            let f = dir.join("main.log");
            let Ok(md) = fs::metadata(&f) else { continue };
            if !md.is_file() {
                continue;
            }
            logs = true;
            let wrote = md
                .modified()
                .ok()
                .map(|t| env.zone.wall(DateTime::<Utc>::from(t)))?;
            if wrote < from - Duration::minutes(1) {
                continue;
            }
            let bytes = fs::read(&f).ok()?;
            // a UTF-16 or UTF-32 mark is read as the StreamReader reads it
            let text = wide_bom_text(&bytes, env.fl).unwrap_or_else(|| {
                let b = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
                String::from_utf8_lossy(b).into_owned()
            });
            for m in LOG_LINE.captures_iter(&text) {
                let at = log_time(&m[1])?;
                // from 10 s before `from`: a renderer's line counts up to
                // 10 s before its host's exit
                if at < from - Duration::seconds(10) || at > to {
                    continue;
                }
                let msg = &m[2];
                if crash_rx.is_match(msg) {
                    if at >= from {
                        crashed = true;
                    }
                } else if let Some(x) = HOST_EXIT.captures(msg) {
                    if &x[2] == "0" {
                        ends.push(at);
                    }
                    if x[1] == hp.to_string() && at >= from {
                        exit = Some(at);
                        code = x[2].to_string();
                    }
                } else if let Some(r) = RENDERER_GONE.captures(msg) {
                    gone.push((at, r[1].to_string()));
                }
            }
        }
    }
    *exit_at = exit;
    if crashed || (exit.is_some() && !ieq(&code, "0")) {
        return Some("crash".into());
    }
    // the host is gone and its exit not logged yet: the line comes a moment
    // on, seconds late from a VS Code short of memory
    let Some(exit) = exit else {
        return Some(if logs { "pending" } else { "" }.into());
    };
    let mut near: Option<&(NaiveDateTime, String)> = None;
    let mut first: Option<NaiveDateTime> = None;
    let mut count = 0usize;
    for g in &gone {
        if g.0 > exit || (exit - g.0).num_milliseconds() > 10_000 {
            continue;
        }
        count += 1;
        if near.is_none_or(|n| g.0 > n.0) {
            near = Some(g);
        }
        if first.is_none_or(|f| g.0 < f) {
            first = Some(g.0);
        }
    }
    let Some(near) = near else {
        return Some(String::new());
    };
    // any host that exits within 10 s after a renderer's line may be its
    // window's: more of those exits than lines, and none is known; nor until
    // those 10 s are all in the log, and 5 s on for an exit written late
    let last = near.0 + Duration::seconds(10);
    if to < last + Duration::seconds(LOG_LAG_S) {
        return Some("pending".into());
    }
    let first = first?;
    if ends.iter().filter(|e| **e >= first && **e <= last).count() > count {
        return Some(String::new());
    }
    if ieq(&near.1, "oom") {
        return Some("oom".into());
    }
    if [
        "crashed",
        "abnormal-exit",
        "killed",
        "launch-failed",
        "integrity-failure",
    ]
    .iter()
    .any(|r| ieq(&near.1, r))
    {
        return Some("crash".into());
    }
    Some(String::new())
}

// ---------------------------------------------------------------- the ask's marks

/// The session ids of the jobs queued or running, which a chat is not
/// cut off or asked about while one is (the reset ask's
/// `$busy`): a job with no session is no one's.
pub(crate) fn busy_sessions(jobs: &[JobView]) -> CiSet {
    let mut busy = CiSet::new();
    for j in jobs {
        let sid = to_ps_string(get(Some(&j.job), "sessionId"));
        let state = to_ps_string(get(Some(&j.job), "state"));
        if (ieq(&state, "queued") || ieq(&state, "running"))
            && truthy(get(Some(&j.job), "sessionId"))
        {
            busy.insert(sid, ());
        }
    }
    busy
}

/// The ask marks, none pruned: the key of every
/// `<dir>/<key><ext>` not over 8 days old, as a set.
pub fn ask_marks(dir: &Path, ext: &str, now: Instant) -> CiSet {
    crate::marks::keys(dir, ext, now)
}

// ---------------------------------------------------------------- the look

/// `[int]` of a note's value: none is 0, one that will not cast throws.
fn int_of(v: Option<&Value>, ty: &str, lo: i64, hi: i64, env: &Env) -> Result<i64, String> {
    match v {
        None | Some(Value::Null) => Ok(0),
        // a list of one casts as its item does
        Some(Value::Array(a)) if a.len() == 1 => int_of(a.first(), ty, lo, hi, env),
        Some(v) => to_int(v, ty, lo, hi, env.fl),
    }
}

/// A note's `*.json` files, in the file system's order.
fn note_files(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
                .filter(|(n, _)| n.len() >= 5 && ieq(&n[n.len() - 5..], ".json"))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|(n, _)| n.to_uppercase());
    v
}

/// On a note or a chat of it: the property
/// set, added where it is none.
fn set_prop(o: &mut Value, k: &str, v: Value) {
    if let Some(m) = o.as_object_mut() {
        m.insert(k.to_string(), v);
    }
}

/// A pruning look's write of a note: swapped in whole, so a reader never sees
/// half of one. The layout is not load-bearing: its readers parse it as JSON,
/// [cutoffs] among them. A failed write is let go - the look's own memory
/// ([Mem]) stands meanwhile.
fn save_note(path: &Path, n: &Value) {
    if let Ok(text) = serde_json::to_string_pretty(n) {
        let _ = chatq_core::fsx::save_text(path, &text);
    }
}

/// The date `v` holds as a local wall time.
fn wall_in(v: Option<&Value>, env: &Env) -> Option<NaiveDateTime> {
    date_of_in(v, env.fl, env.zone).map(|t| env.zone.wall(t))
}

/// The cut-off rows for a host's own pass (not pruned, `-Once` off), newest
/// first. `Err` where one
/// throws out of it - a `hostPid` that will not cast - and the scan stands.
pub fn cutoffs(
    st: &mut RestartState,
    bg: &mut BackgroundCache,
    i: &Inputs,
    seams: &Seams,
    env: &Env,
) -> Result<Found, String> {
    let zone = env.zone;
    let files = note_files(i.dir);
    if files.is_empty() {
        st.cache.clear();
        st.mem.clear();
        return Ok(Found::default());
    }
    let mut by_sid: CiMap<Vec<&Entry>> = CiMap::new();
    for e in i.live {
        if e.session_id.is_empty() {
            continue;
        }
        match by_sid.get_mut(&e.session_id) {
            Some(v) => v.push(e),
            None => {
                by_sid.insert(e.session_id.clone(), vec![e]);
            }
        }
    }
    let taken = busy_sessions(i.jobs);
    let mut seen = CiSet::new();
    let mut names = CiSet::new();
    let mut out: Vec<CutOff> = Vec::new();
    let mut pending = false;
    let mut starts = None;
    let floor = i.now - Duration::hours(NOTE_HOURS);
    for (name, path) in &files {
        names.insert(name.clone(), ());
        let stem = &name[..name.len() - 5];
        if !NOTE_NAME.is_match(stem) {
            continue;
        }
        // past its time, or not a note: deleted by a pruning look
        let drop_note = || {
            if i.prune {
                let _ = fs::remove_file(path);
            }
        };
        let Some(mut n) = read_json(path, env.fl).filter(|n| !n.is_null()) else {
            drop_note();
            continue;
        };
        let Some(at) = date_of_in(get(Some(&n), "at"), env.fl, zone) else {
            drop_note();
            continue;
        };
        let at_wall = zone.wall(at);
        if at_wall < floor {
            drop_note();
            continue;
        }
        let utc = |w: NaiveDateTime| chatq_core::time::stamp_utc(zone.instant_of(&w));
        let mut dirty = false;
        let hp = int_of(
            get(Some(&n), "hostPid"),
            "System.Int32",
            i32::MIN as i64,
            i32::MAX as i64,
            env,
        )? as i32;
        let host_start = date_of_in(get(Some(&n), "hostStart"), env.fl, zone);
        if (i.host_alive)(hp, host_start) {
            continue;
        }
        let mem = st.mem.entry(name.clone()).or_default();
        if mem.at != Some(at) {
            *mem = Mem {
                at: Some(at),
                ..Mem::default()
            };
        }
        // one ahead of now - the clock put back since - counts from now
        let mut gone = wall_in(get(Some(&n), "goneAt"), env).or(mem.gone);
        if gone.is_none_or(|g| g > i.now) {
            gone = Some(i.now);
            mem.gone = gone;
            set_prop(&mut n, "goneAt", utc(i.now).into());
            dirty = true;
        }
        let gone = gone.unwrap_or(i.now);
        let waited = |ms: i64| (i.now - gone).num_milliseconds() >= ms;
        // why the host went, from VS Code's log: kept once found, and once
        // two minutes have gone by with nothing found
        let mut cause = to_ps_string(get(Some(&n), "cause"));
        if get(Some(&n), "cause").is_none() {
            match &mem.cause {
                Some(c) => cause = c.clone(),
                None => {
                    cause = end_cause(hp, at_wall - Duration::seconds(5), i.now, seams, env);
                    if cause == "pending" {
                        if !waited(CAUSE_WAIT_S * 1000) {
                            pending = true;
                            if i.prune && dirty {
                                save_note(path, &n);
                            }
                            continue;
                        }
                        cause = String::new();
                    }
                    if !cause.is_empty() || waited(CAUSE_GIVE_UP_S * 1000) {
                        mem.cause = Some(cause.clone());
                        set_prop(&mut n, "cause", cause.clone().into());
                        dirty = true;
                    }
                }
            }
        }
        let chats: Vec<Value> = match get(Some(&n), "chats") {
            Some(Value::Array(a)) => a.iter().filter(|c| truthy(Some(c))).cloned().collect(),
            Some(v) if truthy(Some(v)) => vec![v.clone()],
            _ => Vec::new(),
        };
        // the chats a pruning look leaves in the note
        let mut keep: Vec<Value> = Vec::new();
        for c0 in &chats {
            let c = c0;
            let mut cm = c0.clone();
            let sid0 = to_ps_string(get(Some(c), "sessionId"));
            if mem.dropped.contains_key(&sid0) {
                continue;
            }
            // the prune keeps a chat only where it is undecided
            let mut kept = false;
            let row: Option<CutOff> = 'chat: {
                let sid = to_ps_string(get(Some(c), "sessionId"));
                let file = to_ps_string(get(Some(c), "file"));
                // `$` also stands before a final line feed
                let sid_ok = SID.is_match(sid.strip_suffix('\n').unwrap_or(&sid));
                if !sid_ok || file.is_empty() {
                    break 'chat None;
                }
                let ents: &[&Entry] = by_sid.get(&sid).map_or(&[], Vec::as_slice);
                let busy = taken.contains_key(&sid)
                    || ents.iter().any(|e| {
                        ieq(&e.status, "busy")
                            || ieq(&e.status, "waiting")
                            || (!e.kind.is_empty() && !ieq(&e.kind, "interactive"))
                    });
                if busy {
                    kept = true;
                    break 'chat None;
                }
                let mut bound = gone;
                let mut outlived = false;
                for e in ents {
                    let s = entry_start(e, &mut starts, seams, zone);
                    if s <= min_wall() {
                        continue;
                    }
                    if s < at_wall {
                        outlived = true;
                    } else if s < bound {
                        bound = s;
                    }
                }
                if outlived {
                    // another window held it - or the old host's own process,
                    // killed, still reads as alive: a first sighting only
                    // marks it, and it is dropped once a look a minute on
                    // still finds such a process
                    let held = wall_in(get(Some(c), "heldAt"), env)
                        .or_else(|| mem.held.get(&sid).copied());
                    match held {
                        Some(h) if (i.now - h).num_milliseconds() >= HELD_S * 1000 => {}
                        Some(_) => kept = true,
                        None => {
                            mem.held.insert(sid, i.now);
                            set_prop(&mut cm, "heldAt", utc(i.now).into());
                            dirty = true;
                            kept = true;
                        }
                    }
                    break 'chat None;
                }
                mem.held.remove(&sid);
                if let Some(m) = cm.as_object_mut()
                    && m.remove("heldAt").is_some()
                {
                    dirty = true;
                }
                let fi = PathBuf::from(&file);
                let Some(md) = fs::metadata(&fi).ok().filter(|m| m.is_file()) else {
                    break 'chat None;
                };
                let Ok(size) = int_of(
                    get(Some(c), "size"),
                    "System.Int64",
                    i64::MIN,
                    i64::MAX,
                    env,
                ) else {
                    // the cast throws inside the chat's try: kept
                    kept = true;
                    break 'chat None;
                };
                if (md.len() as i128) < size as i128 {
                    break 'chat None;
                }
                let ck = format!("{hp}|{sid}");
                seen.insert(ck.clone(), ());
                let ticks = md.modified().map(ticks_of).unwrap_or(0);
                let sig = format!("{}|{ticks}", md.len());
                let mut look = match st.cache.get(&ck).filter(|l| l.sig == sig) {
                    Some(l) => l.clone(),
                    None => {
                        // the tail only, which is cheap
                        let Ok(last) = last_turn(&fi, env) else {
                            kept = true;
                            break 'chat None;
                        };
                        let l = Look {
                            sig,
                            last,
                            tasks: None,
                            title: None,
                            exit: None,
                        };
                        st.cache.insert(ck.clone(), l.clone());
                        l
                    }
                };
                // no last message to read - a read that failed, most likely:
                // not decided, so kept for a later look
                let Some(last) = look.last.clone() else {
                    kept = true;
                    break 'chat None;
                };
                if last.limit || last.overloaded {
                    break 'chat None;
                }
                if last.at.is_some_and(|t| zone.wall(t) > bound) {
                    break 'chat None;
                }
                // you stopped it last: whatever that turn left running you
                // stopped too, as far as anything here can tell - unless it
                // was the restart's own interrupt ([restart_own_interrupt]):
                // killed under a question or a tool permission, Claude Code
                // writes the same record a Stop does, a moment before the
                // host's exit line in VS Code's log. Such a chat was waiting
                // on you: cut off mid-turn
                let mut own = false;
                if stopped_by_hand(&last) {
                    let exit = match look.exit {
                        Some(x) => x,
                        None => {
                            let from = at_wall - Duration::seconds(5);
                            let x = exit_time(hp, from, i.now, seams, env);
                            look.exit = Some(x);
                            st.cache.insert(ck.clone(), look.clone());
                            x
                        }
                    };
                    if !restart_own_interrupt(&last, exit, zone) {
                        break 'chat None;
                    }
                    own = true;
                }
                let mid = own || restart_mid(&last);
                // the whole transcript is read for the background work the
                // chat's processes started and never reported - a finished
                // answer last included, whatever the note's why: Claude Code
                // keeps a chat's process busy while a workflow it launched
                // runs, so the note says turn, not background (DEFERRED.md
                // "Continue the chats a reload stopped", for the cost)
                if look.tasks.is_none() {
                    let since = wall_in(get(Some(c), "since"), env).unwrap_or_else(min_wall);
                    // cut: the notice a chat opened again gets, that its work
                    // died with the window, ends nothing here
                    let mut scan = ScanState {
                        cut: true,
                        ..ScanState::default()
                    };
                    crate::background::scan(&mut scan, &fi, i32::MAX as u64, env);
                    let tasks = if scan.done {
                        // of the background commands out, the newest as many
                        // as the note counted running: one stopped from the
                        // task list leaves no mark in the transcript
                        let ran = crate::hostwork::shells_of(c);
                        let open = select_open(
                            &scan.open,
                            since,
                            true,
                            ran > 0,
                            Some(&session_dir(&fi)),
                            bg,
                            zone,
                        );
                        let shells = open.iter().filter(|t| t.kind == TaskKind::Shell).count();
                        let mut over = shells as i64 - i64::from(ran);
                        open.into_iter()
                            .filter(|t| {
                                let drop = t.kind == TaskKind::Shell && over > 0;
                                over -= i64::from(drop);
                                !drop
                            })
                            .map(|t| RestartTask {
                                kind: t.kind.as_str().into(),
                                id: t.id,
                                note: t.note.unwrap_or_default(),
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    look.tasks = Some(tasks);
                    st.cache.insert(ck.clone(), look.clone());
                }
                let tasks = look.tasks.clone().unwrap_or_default();
                if !mid && tasks.is_empty() {
                    break 'chat None;
                }
                if look.title.is_none() {
                    let base = fi
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    look.title = Some(
                        describe_title(&fi, &base, env)
                            .filter(|t| !ieq(t, "(empty)") && !t.is_empty())
                            .unwrap_or_else(|| sid.clone()),
                    );
                    st.cache.insert(ck.clone(), look.clone());
                }
                let mut cwd = to_ps_string(get(Some(c), "cwd"));
                if cwd.is_empty() {
                    cwd = last.cwd.clone().unwrap_or_default();
                }
                let row = CutOff {
                    id: sid.clone(),
                    title: look.title.clone().unwrap_or_default(),
                    why: "restart".into(),
                    resets_at: None,
                    at: Some(ms_of_wall(&bound, zone)),
                    cwd,
                    // `$fi.FullName`: separators made the system's
                    path: std::path::absolute(&fi)
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|_| file.clone()),
                    cause: cause.clone(),
                    group: fi
                        .parent()
                        .and_then(Path::file_name)
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    limit_uuid: if last.uuid.is_empty() {
                        format!("h{hp}")
                    } else {
                        last.uuid.clone()
                    },
                    at_ticks: None,
                    mid,
                    host_pid: hp,
                    tasks,
                };
                match cut_key(&row) {
                    Some(k) if !i.asked.contains_key(&k) => Some(row),
                    _ => None,
                }
            };
            if row.is_none() && !kept {
                mem.dropped.insert(sid0, ());
            } else {
                keep.push(cm);
            }
            out.extend(row);
        }
        if i.prune {
            if keep.is_empty() {
                let _ = fs::remove_file(path);
            } else if dirty || keep.len() != chats.len() {
                set_prop(&mut n, "chats", Value::Array(keep));
                save_note(path, &n);
            }
        }
    }
    st.cache.retain(|k, _| seen.contains_key(k));
    st.mem.retain(|k, _| names.contains_key(k));
    sort_newest(&mut out, env);
    Ok(Found { rows: out, pending })
}

/// The rows the cycle keeps: one a restart cut off stays while its note
/// does - until it is answered, moves on, or is 12 hours old.
pub fn keep(scan: &[CutOff], now: NaiveDateTime, env: &Env) -> Vec<CutOff> {
    let floor = now - Duration::hours(NOTE_HOURS);
    scan.iter()
        .filter(|c| {
            c.at.and_then(|ms| crate::types::wall_of_ms(ms, env.zone))
                .is_some_and(|w| w > floor)
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn last(kind: &str, text: &str, stop: &str) -> Last {
        Last {
            uuid: String::new(),
            limit: false,
            overloaded: false,
            resets_at: None,
            at: None,
            cwd: None,
            kind: kind.into(),
            text: text.into(),
            stop_reason: stop.into(),
        }
    }

    #[test]
    fn a_message_owes_an_answer_when_a_tool_runs_or_a_user_spoke_last() {
        assert!(restart_mid(&last("assistant", "", "tool_use")));
        assert!(restart_mid(&last("ASSISTANT", "", "Tool_Use")));
        assert!(!restart_mid(&last("assistant", "", "end_turn")));
        assert!(!restart_mid(&last("assistant", "", "")));
        assert!(restart_mid(&last("user", "do it", "")));
        assert!(!restart_mid(&last("system", "x", "")));
        assert!(!restart_mid(&last(
            "user",
            " <command-name>/x</command-name>",
            ""
        )));
        assert!(!restart_mid(&last("user", "<LOCAL-COMMAND-STDOUT>x", "")));
        assert!(restart_mid(&last("user", "<command-nameX>", "")));
        assert!(!restart_mid(&last(
            "user",
            "[Request interrupted by user]",
            ""
        )));
    }

    #[test]
    fn a_stop_by_hand_is_a_user_record_of_the_interrupt() {
        assert!(stopped_by_hand(&last(
            "user",
            "  [request interrupted by user]",
            ""
        )));
        assert!(stopped_by_hand(&last(
            "user",
            "[Request interrupted by user for tool use]",
            ""
        )));
        assert!(!stopped_by_hand(&last(
            "assistant",
            "[Request interrupted",
            ""
        )));
        assert!(!stopped_by_hand(&last("user", "Request interrupted", "")));
    }

    #[test]
    fn the_restarts_own_interrupt_is_a_stop_within_5_s_before_the_exit_or_1_s_after() {
        let zone = Zone::Fixed(chrono::FixedOffset::east_opt(9 * 3600).expect("an offset"));
        let day = NaiveDate::from_ymd_opt(2026, 12, 3).expect("a day");
        // the log's wall time: 21:15:34.239 local, the record's own UTC
        let exit = day.and_hms_milli_opt(21, 15, 34, 239);
        let stop = |ms_from_exit: i64, text: &str| {
            let mut l = last("user", text, "");
            let w = exit.expect("an exit") + Duration::milliseconds(ms_from_exit);
            l.at = Some(zone.instant_of(&w));
            l
        };
        let tool = "[Request interrupted by user for tool use]";
        assert!(restart_own_interrupt(&stop(-484, tool), exit, zone));
        assert!(restart_own_interrupt(&stop(-5000, tool), exit, zone));
        assert!(restart_own_interrupt(&stop(1000, tool), exit, zone));
        assert!(!restart_own_interrupt(&stop(-5001, tool), exit, zone));
        assert!(!restart_own_interrupt(&stop(1001, tool), exit, zone));
        assert!(!restart_own_interrupt(&stop(-30_000, tool), exit, zone));
        // no exit line known: a stop by hand
        assert!(!restart_own_interrupt(&stop(-484, tool), None, zone));
        // your Esc on a plain reply, beside a reload: still your stop
        let plain = "[Request interrupted by user]";
        assert!(!restart_own_interrupt(&stop(-484, plain), exit, zone));
        assert!(stopped_by_hand(&stop(-484, plain)));
        // not a stop at all, or one with no time
        assert!(!restart_own_interrupt(&stop(-484, "go on"), exit, zone));
        assert!(!restart_own_interrupt(&last("user", tool, ""), exit, zone));
    }

    #[test]
    fn a_log_time_parses_as_parse_exact_does() {
        assert!(log_time("2026-10-14 09:05:01.123").is_some());
        assert!(log_time("2026-13-14 09:05:01.123").is_none());
        assert!(log_time("2026-10-14 24:05:01.123").is_none());
        assert!(log_time("2026-10-14 09:05:60.123").is_none());
        assert!(log_time("0000-10-14 09:05:01.123").is_none());
        assert!(log_time("2026-02-30 09:05:01.123").is_none());
        assert!(log_time("2026-10-14 09:05:01.12").is_none());
    }

    // ------------------------------------------------------------ the look

    use chatq_core::culture::Culture;
    use chatq_core::time::{Flavour, Zone};
    use chrono::FixedOffset;
    use serde_json::json;
    use std::io::Write;
    use std::time::SystemTime;

    const HOST: &str = "101.json";
    const AT: &str = "2026-10-20T02:50:00.0000000Z";

    fn utc() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(0).expect("an offset"))
    }

    fn wall(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").expect("a time")
    }

    fn at_ms(s: &str) -> Option<i64> {
        Some(ms_of_wall(&wall(s), utc()))
    }

    fn now() -> NaiveDateTime {
        wall("2026-10-20 03:00:00")
    }

    fn env_in(root: &Path) -> Env {
        Env {
            fl: Flavour::Core,
            zone: utc(),
            culture: Culture::invariant(),
            claude_home: root.join("claude"),
            codex_home: root.join("codex"),
            copilot_home: root.join("copilot"),
            user_home: root.to_path_buf(),
        }
    }

    fn sandbox(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-restarts")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).expect("a sandbox");
        d
    }

    fn set_mtime(p: &Path, at: &str) {
        let t: SystemTime = DateTime::<Utc>::from_naive_utc_and_offset(wall(at), Utc).into();
        fs::OpenOptions::new()
            .write(true)
            .open(p)
            .expect("a file to touch")
            .set_modified(t)
            .expect("a write time");
    }

    /// One folder of host-work notes and chats, and the state a host's
    /// looks keep.
    struct Rig {
        root: PathBuf,
        st: RestartState,
        bg: BackgroundCache,
        seams: Seams,
        env: Env,
    }

    impl Rig {
        fn new(name: &str) -> Rig {
            let root = sandbox(name);
            fs::create_dir_all(root.join("host-work")).expect("host-work");
            let mut seams = Seams::real();
            seams.code_logs = Some(vec![root.join("code-logs")]);
            Rig {
                env: env_in(&root),
                root,
                st: RestartState::default(),
                bg: BackgroundCache::default(),
                seams,
            }
        }

        fn notes(&self) -> PathBuf {
            self.root.join("host-work")
        }

        /// A chat whose last message is the user's: it owes an answer.
        fn chat(&self, id: &str) -> PathBuf {
            let p = self
                .root
                .join("claude")
                .join("projects")
                .join("D--work")
                .join(format!("{id}.jsonl"));
            fs::create_dir_all(p.parent().expect("a parent")).expect("a project folder");
            fs::write(&p, Self::user_line(id)).expect("a transcript");
            p
        }

        fn user_line(id: &str) -> String {
            json!({
                "type": "user", "cwd": "D:\\work", "sessionId": id,
                "timestamp": "2026-10-20T01:00:00Z",
                "message": { "role": "user", "content": "go on" },
            })
            .to_string()
                + "\n"
        }

        fn chat_ref(id: &str, file: &Path) -> Value {
            json!({
                "sessionId": id, "cwd": "D:\\work", "file": file.to_string_lossy(),
                "why": "turn", "size": 1,
            })
        }

        /// `name`, the note of host `pid`, written at `at`; `extra` are more
        /// fields of it.
        fn note(&self, name: &str, pid: i64, at: &str, chats: Vec<Value>, extra: Value) {
            let mut n = json!({
                "v": 1, "hostPid": pid, "hostStart": "2026-10-20T00:00:00.0000000Z",
                "at": at, "chats": chats,
            });
            for (k, v) in extra.as_object().into_iter().flatten() {
                n[k] = v.clone();
            }
            fs::write(self.notes().join(name), n.to_string()).expect("a note");
        }

        /// A look at `now` with the hosts `alive` or not.
        fn look(&mut self, now: NaiveDateTime, live: &[Entry], alive: bool) -> Found {
            let notes = self.notes();
            let asked = CiSet::new();
            let host_alive = move |_: i32, _: Option<Instant>| alive;
            let i = Inputs {
                dir: &notes,
                live,
                asked: &asked,
                jobs: &[],
                now,
                host_alive: &host_alive,
                prune: false,
            };
            cutoffs(&mut self.st, &mut self.bg, &i, &self.seams, &self.env).expect("a look")
        }

        /// A look at `now`, the host gone and no chat live.
        fn gone(&mut self, now: NaiveDateTime) -> Found {
            self.look(now, &[], false)
        }
    }

    /// An idle interactive chat of `sid` whose process started at `start`.
    fn live_since(sid: &str, start: &str) -> Entry {
        Entry {
            session_id: sid.into(),
            pid: 7,
            started_at: Some(json!(
                DateTime::<Utc>::from_naive_utc_and_offset(wall(start), Utc).timestamp_millis()
            )),
            status: "idle".into(),
            kind: "interactive".into(),
            ..Entry::default()
        }
    }

    #[test]
    fn the_hosts_gone_at_is_kept_from_the_first_look_and_follows_a_clock_put_back() {
        let mut r = Rig::new("gone-at");
        let f = r.chat("c1");
        r.note(HOST, 101, AT, vec![Rig::chat_ref("c1", &f)], json!({}));

        let found = r.gone(now());
        assert_eq!(found.rows.len(), 1);
        assert_eq!(found.rows[0].at, at_ms("2026-10-20 03:00:00"));
        assert_eq!(r.st.mem[HOST].gone, Some(now()));

        // ten seconds on, the chat is cut off from when the host was first
        // found gone
        let found = r.gone(wall("2026-10-20 03:00:10"));
        assert_eq!(found.rows[0].at, at_ms("2026-10-20 03:00:00"));

        // the clock put back: one ahead of now counts from now
        let found = r.gone(wall("2026-10-20 02:58:00"));
        assert_eq!(found.rows[0].at, at_ms("2026-10-20 02:58:00"));
        assert_eq!(r.st.mem[HOST].gone, Some(wall("2026-10-20 02:58:00")));

        // a `goneAt` PowerShell wrote is the host's own
        r.note(
            HOST,
            101,
            AT,
            vec![Rig::chat_ref("c1", &f)],
            json!({ "goneAt": "2026-10-20T02:55:00.0000000Z" }),
        );
        let found = r.gone(now());
        assert_eq!(found.rows[0].at, at_ms("2026-10-20 02:55:00"));
    }

    #[test]
    fn a_chat_another_process_outlived_is_dropped_a_minute_after_it_was_marked() {
        let mut r = Rig::new("held-at");
        let f = r.chat("c1");
        r.note(HOST, 101, AT, vec![Rig::chat_ref("c1", &f)], json!({}));
        // a process that started before the note: another window's, or the
        // old host's own, killed
        let live = [live_since("c1", "2026-10-20 02:00:00")];

        // a first sighting only marks it
        assert!(r.look(now(), &live, false).rows.is_empty());
        assert_eq!(r.st.mem[HOST].held.get("c1"), Some(&now()));
        assert!(!r.st.mem[HOST].dropped.contains_key("c1"));
        assert!(
            r.look(wall("2026-10-20 03:00:59"), &live, false)
                .rows
                .is_empty()
        );
        assert!(!r.st.mem[HOST].dropped.contains_key("c1"));

        // a look a minute on still finds one: dropped, and for good
        assert!(
            r.look(wall("2026-10-20 03:01:00"), &live, false)
                .rows
                .is_empty()
        );
        assert!(r.st.mem[HOST].dropped.contains_key("c1"));
        assert!(r.gone(wall("2026-10-20 03:05:00")).rows.is_empty());
    }

    #[test]
    fn a_mark_is_cleared_when_the_process_is_gone_and_a_held_at_in_the_note_wins() {
        let mut r = Rig::new("held-at-note");
        let f = r.chat("c1");
        r.note(HOST, 101, AT, vec![Rig::chat_ref("c1", &f)], json!({}));
        let live = [live_since("c1", "2026-10-20 02:00:00")];
        assert!(r.look(now(), &live, false).rows.is_empty());
        assert!(r.st.mem[HOST].held.contains_key("c1"));
        // the process is gone: the chat is decided on, and the mark taken off
        assert_eq!(r.gone(wall("2026-10-20 03:00:10")).rows.len(), 1);
        assert!(r.st.mem[HOST].held.is_empty());

        // the note's own `heldAt` is read before any held here
        let mut r = Rig::new("held-at-note-ps");
        let f = r.chat("c1");
        let mut c = Rig::chat_ref("c1", &f);
        c["heldAt"] = json!("2026-10-20T02:59:30.0000000Z");
        r.note(HOST, 101, AT, vec![c], json!({}));
        assert!(r.look(now(), &live, false).rows.is_empty());
        assert!(r.st.mem[HOST].held.is_empty());
        assert!(!r.st.mem[HOST].dropped.contains_key("c1"));
        // 60 s after its `heldAt`
        assert!(
            r.look(wall("2026-10-20 03:00:30"), &live, false)
                .rows
                .is_empty()
        );
        assert!(r.st.mem[HOST].dropped.contains_key("c1"));
    }

    #[test]
    fn a_note_waits_for_the_log_and_gives_no_cause_after_two_minutes() {
        let mut r = Rig::new("cause-wait");
        let f = r.chat("c1");
        r.note(HOST, 101, AT, vec![Rig::chat_ref("c1", &f)], json!({}));
        // a log with nothing of this host in it: its exit is yet to come
        let dir = r.root.join("code-logs").join("20261020T024900");
        fs::create_dir_all(&dir).expect("a log folder");
        let log = dir.join("main.log");
        fs::write(&log, "2026-10-20 02:49:30.000 [info] hello\n").expect("a log");
        set_mtime(&log, "2026-10-20 02:59:00");

        let found = r.gone(now());
        assert!(found.pending && found.rows.is_empty());
        assert_eq!(r.st.mem[HOST].cause, None);
        let found = r.gone(wall("2026-10-20 03:00:29"));
        assert!(found.pending && found.rows.is_empty());

        // 30 s on, no cause is the cause; not kept yet
        let found = r.gone(wall("2026-10-20 03:00:30"));
        assert!(!found.pending);
        assert_eq!(found.rows[0].cause, "");
        assert_eq!(r.st.mem[HOST].cause, None);

        // 120 s on, kept: none ever comes
        r.gone(wall("2026-10-20 03:02:00"));
        assert_eq!(r.st.mem[HOST].cause, Some(String::new()));
    }

    #[test]
    fn a_cause_found_in_the_log_is_kept_after_the_log_is_gone() {
        let mut r = Rig::new("cause-kept");
        let f = r.chat("c1");
        r.note(HOST, 101, AT, vec![Rig::chat_ref("c1", &f)], json!({}));
        let dir = r.root.join("code-logs").join("20261020T024900");
        fs::create_dir_all(&dir).expect("a log folder");
        let log = dir.join("main.log");
        fs::write(
            &log,
            "2026-10-20 02:55:00.000 [info] Extension host with pid 101 exited with code: 1, signal: unknown\n",
        )
        .expect("a log");
        set_mtime(&log, "2026-10-20 02:59:00");

        let found = r.gone(now());
        assert!(!found.pending);
        assert_eq!(found.rows[0].cause, "crash");
        assert_eq!(r.st.mem[HOST].cause.as_deref(), Some("crash"));

        fs::remove_dir_all(r.root.join("code-logs")).expect("the log goes");
        assert_eq!(r.gone(wall("2026-10-20 03:00:10")).rows[0].cause, "crash");

        // a `cause` in the note is the note's
        r.note(
            HOST,
            101,
            AT,
            vec![Rig::chat_ref("c1", &f)],
            json!({ "cause": "oom" }),
        );
        assert_eq!(r.gone(wall("2026-10-20 03:00:20")).rows[0].cause, "oom");
    }

    #[test]
    fn a_utf16_log_is_read_by_its_mark() {
        let line = "2026-10-20 02:55:00.000 [info] Extension host with pid 101 exited with code: 1, signal: unknown\n";
        let le: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(line.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        let be: Vec<u8> = [0xFE, 0xFF]
            .into_iter()
            .chain(line.encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        let utf8: Vec<u8> = [&b"\xEF\xBB\xBF"[..], line.as_bytes()].concat();
        for (name, bytes) in [("le", le), ("be", be), ("utf8", utf8)] {
            let mut r = Rig::new(&format!("cause-utf16-{name}"));
            let f = r.chat("c1");
            r.note(HOST, 101, AT, vec![Rig::chat_ref("c1", &f)], json!({}));
            let dir = r.root.join("code-logs").join("20261020T024900");
            fs::create_dir_all(&dir).expect("a log folder");
            let log = dir.join("main.log");
            fs::write(&log, bytes).expect("a log");
            set_mtime(&log, "2026-10-20 02:59:00");
            assert_eq!(r.gone(now()).rows[0].cause, "crash", "{name}");
        }
    }

    /// `f` rewritten as these records, one a line.
    fn write_lines(f: &Path, lines: &[Value]) {
        let text: String = lines.iter().map(|l| l.to_string() + "\n").collect();
        fs::write(f, text).expect("a transcript");
    }

    fn user_at(text: &str, at: &str) -> Value {
        json!({
            "type": "user", "uuid": "u-1", "cwd": "D:\\work", "timestamp": at,
            "message": { "role": "user", "content": text },
        })
    }

    fn assistant_at(stop: &str, at: &str) -> Value {
        json!({
            "type": "assistant", "uuid": "a-1", "timestamp": at,
            "message": { "role": "assistant", "stop_reason": stop,
                         "content": [{ "type": "text", "text": "ok" }] },
        })
    }

    #[test]
    fn a_workflow_still_out_under_a_finished_answer_is_offered_whatever_the_notes_why() {
        let mut r = Rig::new("workflow-under-answer");
        let f = r.chat("c1");
        let launch = json!({
            "type": "user", "parentUuid": "p1", "timestamp": "2026-10-20T01:10:00.000Z",
            "sessionId": "s1", "entrypoint": "claude-vscode",
            "message": { "role": "user", "content": [
                { "tool_use_id": "toolu_bg", "type": "tool_result", "content": "launched" }] },
            "toolUseResult": { "status": "async_launched", "taskId": "w1",
                "taskType": "local_workflow", "workflowName": "review", "runId": "wf_run-1" },
        });
        write_lines(
            &f,
            &[
                user_at("go", "2026-10-20T01:00:00.000Z"),
                launch,
                assistant_at("end_turn", "2026-10-20T01:20:00.000Z"),
            ],
        );
        // the note says a turn: the chat's process stayed busy while the
        // workflow ran, so it never said background
        r.note(HOST, 101, AT, vec![Rig::chat_ref("c1", &f)], json!({}));
        let found = r.gone(now());
        assert_eq!(found.rows.len(), 1);
        assert!(!found.rows[0].mid);
        assert_eq!(found.rows[0].tasks.len(), 1);
        assert_eq!(found.rows[0].tasks[0].kind, "workflow");

        // a finished answer with no work out is still no row
        let mut r = Rig::new("answer-alone");
        let f = r.chat("c1");
        write_lines(
            &f,
            &[
                user_at("go", "2026-10-20T01:00:00.000Z"),
                assistant_at("end_turn", "2026-10-20T01:20:00.000Z"),
            ],
        );
        r.note(HOST, 101, AT, vec![Rig::chat_ref("c1", &f)], json!({}));
        assert!(r.gone(now()).rows.is_empty());
    }

    #[test]
    fn a_chat_waiting_on_its_next_reply_is_offered() {
        let mut r = Rig::new("request-in-flight");
        let f = r.chat("c1");
        // Claude Code writes the request it sends, its messages again, after
        // the tool's result: longer than the reader's first window
        let blob = json!({
            "type": "api-request-blob", "sessionId": "s1", "hash": "h",
            "message": { "role": "user", "content": [
                { "type": "text", "text": "y".repeat(100_000) }] },
        });
        write_lines(
            &f,
            &[
                assistant_at("tool_use", "2026-10-20T01:00:00.000Z"),
                user_at("a result", "2026-10-20T01:01:00.000Z"),
                blob,
            ],
        );
        r.note(HOST, 101, AT, vec![Rig::chat_ref("c1", &f)], json!({}));
        let found = r.gone(now());
        assert_eq!(found.rows.len(), 1);
        assert!(found.rows[0].mid);
        assert_eq!(found.rows[0].limit_uuid, "u-1");
    }

    #[test]
    fn a_stop_beside_the_hosts_exit_is_the_restarts_own_interrupt() {
        let exit_log = "2026-10-20 02:55:02.100 [info] Extension host with pid 101 exited with code: 0, signal: unknown.\n";
        let tool = "[Request interrupted by user for tool use]";
        // (name, the stop's time, the log written)
        for (name, stop_at, log, rows) in [
            ("half-a-second-before", "2026-10-20T02:55:01.600Z", true, 1),
            ("thirty-seconds-before", "2026-10-20T02:54:32.100Z", true, 0),
            ("no-exit-line", "2026-10-20T02:55:01.600Z", false, 0),
        ] {
            let mut r = Rig::new(&format!("own-interrupt-{name}"));
            let f = r.chat("c1");
            write_lines(
                &f,
                &[
                    user_at("go", "2026-10-20T01:00:00.000Z"),
                    assistant_at("tool_use", "2026-10-20T02:54:00.000Z"),
                    user_at(tool, stop_at),
                ],
            );
            r.note(HOST, 101, AT, vec![Rig::chat_ref("c1", &f)], json!({}));
            if log {
                let dir = r.root.join("code-logs").join("20261020T024900");
                fs::create_dir_all(&dir).expect("a log folder");
                let path = dir.join("main.log");
                fs::write(&path, exit_log).expect("a log");
                set_mtime(&path, "2026-10-20 02:59:00");
            }
            let found = r.gone(now());
            assert_eq!(found.rows.len(), rows, "{name}");
            if rows == 1 {
                assert!(found.rows[0].mid, "{name}");
            }
        }
    }

    #[test]
    fn a_chats_look_is_cached_while_its_file_stands_still() {
        let mut r = Rig::new("cache");
        let f = r.chat("c1");
        r.note(HOST, 101, AT, vec![Rig::chat_ref("c1", &f)], json!({}));
        assert_eq!(r.gone(now()).rows.len(), 1);
        assert_eq!(r.st.cache.len(), 1);
        assert!(r.st.cache.contains_key("101|c1"));

        // the same length and write time: the cached look is served
        r.st.cache.get_mut("101|c1").expect("a look").title = Some("held".into());
        assert_eq!(r.gone(wall("2026-10-20 03:00:10")).rows[0].title, "held");

        // the file grew: read again
        fs::OpenOptions::new()
            .append(true)
            .open(&f)
            .expect("the chat")
            .write_all(Rig::user_line("c1").as_bytes())
            .expect("a line");
        assert_ne!(r.gone(wall("2026-10-20 03:00:20")).rows[0].title, "held");

        // a host still running has no look to keep
        assert!(
            r.look(wall("2026-10-20 03:00:30"), &[], true)
                .rows
                .is_empty()
        );
        assert!(r.st.cache.is_empty());
    }

    #[test]
    fn state_forgets_what_its_note_no_longer_holds() {
        let mut r = Rig::new("forgets");
        let (f1, f2) = (r.chat("c1"), r.chat("c2"));
        r.note(HOST, 101, AT, vec![Rig::chat_ref("c1", &f1)], json!({}));
        r.note(
            "102.json",
            102,
            AT,
            vec![Rig::chat_ref("c2", &f2)],
            json!({}),
        );
        assert_eq!(r.gone(now()).rows.len(), 2);
        assert_eq!(r.st.mem.len(), 2);
        assert_eq!(r.st.cache.len(), 2);

        // a note gone takes its fields and its chats' looks with it
        fs::remove_file(r.notes().join("102.json")).expect("a note goes");
        assert_eq!(r.gone(wall("2026-10-20 03:00:10")).rows.len(), 1);
        assert_eq!(r.st.mem.keys().collect::<Vec<_>>(), [HOST]);
        assert_eq!(r.st.cache.keys().collect::<Vec<_>>(), ["101|c1"]);

        // a chat decided on is not looked at again while the note stands...
        let late = Rig::chat_ref("c3", &r.root.join("claude").join("c3.jsonl"));
        r.note(HOST, 101, AT, vec![late.clone()], json!({}));
        assert!(r.gone(wall("2026-10-20 03:00:20")).rows.is_empty());
        assert!(r.st.mem[HOST].dropped.contains_key("c3"));
        let f3 = r.chat("c3");
        fs::copy(&f3, r.root.join("claude").join("c3.jsonl")).expect("the file arrives");
        assert!(r.gone(wall("2026-10-20 03:00:30")).rows.is_empty());

        // ...but a note written again (its `at` moved) starts afresh
        r.note(
            HOST,
            101,
            "2026-10-20T02:51:00.0000000Z",
            vec![late],
            json!({}),
        );
        let found = r.gone(wall("2026-10-20 03:00:40"));
        assert_eq!(found.rows.len(), 1);
        assert!(r.st.mem[HOST].dropped.is_empty());
        assert_eq!(r.st.mem[HOST].gone, Some(wall("2026-10-20 03:00:40")));

        // and with no note left, nothing is held
        fs::remove_file(r.notes().join(HOST)).expect("the last note goes");
        let found = r.gone(wall("2026-10-20 03:00:50"));
        assert!(found.rows.is_empty() && !found.pending);
        assert!(r.st.mem.is_empty() && r.st.cache.is_empty());
    }

    #[test]
    fn the_cycle_keeps_the_rows_of_the_last_twelve_hours() {
        let env = env_in(&sandbox("keep"));
        let row = |w: Option<&str>| CutOff {
            at: w.and_then(at_ms),
            ..CutOff::default()
        };
        let scan = [
            row(Some("2026-10-19 15:00:01")),
            row(Some("2026-10-19 15:00:00")),
            row(Some("2026-10-19 10:00:00")),
            row(None),
        ];
        let kept = keep(&scan, now(), &env);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].at, at_ms("2026-10-19 15:00:01"));
    }

    #[test]
    fn ask_marks_are_the_keys_of_the_files_not_over_eight_days_old() {
        let d = sandbox("marks");
        let mark = |name: &str, at: &str| {
            let p = d.join(name);
            fs::write(&p, "{}").expect("a mark");
            set_mtime(&p, at);
        };
        let now = DateTime::<Utc>::from_naive_utc_and_offset(now(), Utc);
        mark("aa_bb.json", "2026-10-20 02:00:00");
        mark("CC_dd.JSON", "2026-10-12 03:00:00");
        mark("old_one.json", "2026-10-12 02:59:59");
        mark("ee_ff.shown", "2026-10-20 02:00:00");
        mark("plain.json", "2026-10-20 02:00:00");
        mark("gg_hh.txt", "2026-10-20 02:00:00");
        fs::create_dir_all(d.join("ii_jj.json")).expect("a folder");

        let mut keys: Vec<String> = ask_marks(&d, ".json", now)
            .keys()
            .map(str::to_string)
            .collect();
        keys.sort();
        assert_eq!(keys, ["CC_dd", "aa_bb"]);
        // the extension asked for is the one read, in any case
        let shown = ask_marks(&d, ".SHOWN", now);
        assert_eq!(shown.keys().collect::<Vec<_>>(), ["ee_ff"]);
        assert!(ask_marks(&d.join("none"), ".json", now).is_empty());
    }

    #[test]
    fn busy_sessions_are_the_queued_and_running_with_a_session() {
        let job = |sid: Value, state: &str| JobView {
            job: serde_json::json!({ "sessionId": sid, "state": state }),
            ..JobView::default()
        };
        let busy = busy_sessions(&[
            job("Aa".into(), "queued"),
            job("bb".into(), "Running"),
            job("cc".into(), "needs-input"),
            job("dd".into(), "done"),
            job("".into(), "queued"),
            job(Value::Null, "running"),
        ]);
        assert_eq!(busy.keys().collect::<Vec<_>>(), ["Aa", "bb"]);
        assert!(busy.contains_key("AA"));
        assert!(!busy.contains_key("cc"));
        assert!(busy_sessions(&[]).is_empty());
    }

    /// A workflow launched, then a stop by hand: it is still out.
    fn stopped_with_a_workflow(f: &Path, stop: bool) {
        let launch = json!({
            "type": "user", "parentUuid": "p1", "timestamp": "2026-10-20T01:10:00.000Z",
            "sessionId": "s1", "entrypoint": "claude-vscode",
            "message": { "role": "user", "content": [
                { "tool_use_id": "toolu_wf", "type": "tool_result", "content": "launched" }] },
            "toolUseResult": { "status": "async_launched", "taskId": "w6",
                "taskType": "local_workflow", "workflowName": "review", "runId": "wf_run-6" },
        });
        let mut lines = vec![user_at("go", "2026-10-20T01:00:00.000Z"), launch];
        lines.push(if stop {
            user_at("[Request interrupted by user]", "2026-10-20T01:20:00.000Z")
        } else {
            assistant_at("end_turn", "2026-10-20T01:20:00.000Z")
        });
        write_lines(f, &lines);
    }

    #[test]
    fn a_chat_you_stopped_is_not_offered_for_the_workflow_it_left_out() {
        for (name, stop, rows) in [("stopped", true, 0), ("answered", false, 1)] {
            let mut r = Rig::new(&format!("stopped-workflow-{name}"));
            let f = r.chat("c1");
            stopped_with_a_workflow(&f, stop);
            let mut c = Rig::chat_ref("c1", &f);
            c["why"] = "background".into();
            r.note(HOST, 101, AT, vec![c], json!({}));
            assert_eq!(r.gone(now()).rows.len(), rows, "{name}");
        }
    }

    #[test]
    fn a_chat_with_no_last_message_is_never_offered_and_stays_in_the_note() {
        let mut r = Rig::new("unreadable-last");
        let answered = r.chat("c1");
        let bare = r.chat("c4");
        write_lines(
            &bare,
            &[json!({ "type": "cost-state", "sessionId": "c4", "costUSD": 0 })],
        );
        r.note(
            HOST,
            101,
            AT,
            vec![Rig::chat_ref("c1", &answered), Rig::chat_ref("c4", &bare)],
            json!({}),
        );
        let notes = r.notes();
        let asked = CiSet::new();
        let host_alive = |_: i32, _: Option<Instant>| false;
        for at in ["2026-10-20 03:00:00", "2026-10-20 03:02:00"] {
            let i = Inputs {
                dir: &notes,
                live: &[],
                asked: &asked,
                jobs: &[],
                now: wall(at),
                host_alive: &host_alive,
                prune: true,
            };
            let found = cutoffs(&mut r.st, &mut r.bg, &i, &r.seams, &r.env).expect("a look");
            let ids: Vec<&str> = found.rows.iter().map(|c| c.id.as_str()).collect();
            assert_eq!(ids, ["c1"], "{at}");
        }
        let note = fs::read_to_string(notes.join(HOST)).expect("the note");
        assert!(note.contains("\"c4\""), "{note}");
    }

    /// `lines` as VS Code's main.log, written at `mtime`.
    fn code_log(r: &Rig, lines: &str, mtime: &str) {
        let dir = r.root.join("code-logs").join("20261020T024900");
        fs::create_dir_all(&dir).expect("a log folder");
        let log = dir.join("main.log");
        fs::write(&log, lines).expect("a log");
        set_mtime(&log, mtime);
    }

    #[test]
    fn a_file_watchers_crash_under_the_hosts_pid_is_not_the_hosts_cause() {
        let r = Rig::new("cause-file-watcher");
        code_log(
            &r,
            "2026-10-20 02:55:00.000 [error] [UtilityProcess id: 3, type: fileWatcher, pid: 101]: crashed with code -36861 and reason 'crashed'\n\
             2026-10-20 02:55:01.000 [info] Extension host with pid 101 exited with code: 0, signal: unknown.\n",
            "2026-10-20 02:59:00",
        );
        let from = wall("2026-10-20 02:50:00");
        assert_eq!(end_cause(101, from, now(), &r.seams, &r.env), "");
    }

    #[test]
    fn a_log_not_written_since_a_minute_before_the_time_asked_is_not_read() {
        let r = Rig::new("cause-old-log");
        let line = "2026-10-20 02:55:00.000 [info] Extension host with pid 101 exited with code: 1, signal: unknown.\n";
        let from = wall("2026-10-20 02:50:00");
        code_log(&r, line, "2026-10-20 02:48:00");
        assert_eq!(end_cause(101, from, now(), &r.seams, &r.env), "pending");
        code_log(&r, line, "2026-10-20 02:59:00");
        assert_eq!(end_cause(101, from, now(), &r.seams, &r.env), "crash");
    }
}
