//! Background work an idle chat still has out, the part chatqd shares:
//! [Step-ChatBackgroundLine](src/chatrm.ps1), [Select-ChatBackgroundOpen](src/chatrm.ps1),
//! [Test-ChatAgentDone](src/chatrm.ps1), [Read-ChatLastWord](src/chatrm.ps1),
//! [Test-ChatPrintLive](src/chatrm.ps1), [Get-ChatSessionDir](src/chatrm.ps1),
//! [Get-ChatBackgroundTasks](src/chatrm.ps1) and [Get-ChatqEntryStart](src/live-chats.ps1).
//! Moved from the overlay collector's `background`, which re-exports each
//! at its old path and keeps the scan, the shell count and the overlay's
//! pass (`update_background`).
//! Vector: native/vectors/overlay-background.json.
//!
//! Every time compared here is a local wall-clock time, as PowerShell's
//! DateTimes are: a start's At, a process start, a file's LastWriteTime.
//! Starts are held as instants and compared through [Zone::wall].

use super::types::{CiMap, CiSet, Entry, Proc};
use crate::json::{get, ieq, parse_tolerant_in, to_ps_string, truthy};
use crate::time::{Flavour, Instant, Zone, date_of_in};
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, Utc};
use regex::Regex;
use serde_json::Value;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// What a start line says is out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskKind {
    Workflow,
    Agent,
    Shell,
    Task,
}

impl TaskKind {
    /// As the item's `Kind` says it.
    pub fn as_str(self) -> &'static str {
        match self {
            TaskKind::Workflow => "workflow",
            TaskKind::Agent => "agent",
            TaskKind::Shell => "shell",
            TaskKind::Task => "task",
        }
    }
}

/// One item of a scan's `Open`: `@{Id; At; Print; Kind; Run; Note}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub id: String,
    /// local per ConvertTo-ChatqDate, held as the instant
    pub at: Option<Instant>,
    pub print: bool,
    pub kind: TaskKind,
    pub run: Option<String>,
    pub note: Option<String>,
}

/// One transcript's scan state: `@{Path; Offset; Open; Done}`.
#[derive(Clone, Debug, Default)]
pub struct ScanState {
    pub path: PathBuf,
    pub offset: u64,
    /// `[ordered]@{}` by task id: a re-start moves to the end
    pub open: CiMap<Start>,
    pub done: bool,
    /// the notice Claude Code writes into a chat opened again, that its work
    /// died with the last session, ends nothing: the cut-off look's
    pub cut: bool,
    // The rest is the overlay's alone: a background agent's own command,
    // whose start only the agent's transcript holds.
    /// the ids the `<task-id>` notices name: such an end may be read before
    /// the start it ends
    pub ended: CiSet,
    /// how far each `subagents/agent-<id>.jsonl` is read, by file name
    pub logs: CiMap<u64>,
    /// the background commands those agents started, by command id
    pub ran: CiMap<Start>,
}

/// `$Ctx.Background` by transcript path, plus the process-wide
/// `$script:ChatAgentDoneCache` and `$script:ChatShellChildList`.
#[derive(Clone, Debug, Default)]
pub struct BackgroundCache {
    pub scans: CiMap<ScanState>,
    /// `path|len|utcTicks` -> done; cleared past 256, None never stored
    pub agents: CiMap<bool>,
    /// `@{At; Rows}`: `"<ppid>|<exe>"` rows, kept 3 s
    pub shells_at: Option<NaiveDateTime>,
    pub shell_rows: Option<Vec<String>>,
}

/// `$script:ChatSdkEntrypoints`
pub const SDK_ENTRYPOINTS: [&str; 3] = ["sdk-cli", "sdk-ts", "sdk-py"];

static ROLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""role":"(assistant|user)""#).expect("role regex"));
static STOP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""stop_reason":(?:null|"([a-z_]+)")"#).expect("stop_reason regex")
});

/// `[datetime]::MinValue`
pub fn min_wall() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(1, 1, 1)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .expect("0001-01-01")
}

/// `$r.PSObject.Properties[$name]`: the property is there, whatever it holds.
fn has(v: &Value, name: &str) -> bool {
    get(Some(v), name).is_some()
}

/// `$x -eq 'word'`: a string case-blind, a list by any item, a bool against
/// the word as a bool (true: it is not empty).
fn eq_word(v: Option<&Value>, word: &str) -> bool {
    match v {
        Some(Value::String(s)) => ieq(s, word),
        Some(Value::Array(a)) => a.iter().any(|x| eq_word(Some(x), word)),
        Some(Value::Bool(b)) => *b,
        _ => false,
    }
}

/// `$Line | ConvertFrom-Json`, assigned: pwsh 7 hands a one-item list's
/// item back as it enumerates; 5.1 the list.
fn parse_line(text: &str, fl: Flavour) -> Option<Value> {
    match parse_tolerant_in(text.as_bytes(), fl).value? {
        Value::Array(mut a) if fl == Flavour::Core && a.len() == 1 => a.pop(),
        v => Some(v),
    }
}

/// Step-ChatBackgroundLine: one line applied to `open`.
pub fn step_line(open: &mut CiMap<Start>, line: &str, fl: Flavour, zone: Zone) {
    step_line_cut(open, line, false, fl, zone);
}

/// Step-ChatBackgroundLine, with `cut` its `-Cut`: the notice that a task
/// "didn't finish before the previous session ended" is no end of it. A start
/// or a TaskStop that quotes those words is still read.
pub fn step_line_cut(open: &mut CiMap<Start>, line: &str, cut: bool, fl: Flavour, zone: Zone) {
    // a cheap look first: most lines are none of these
    let start = line.contains("\"async_launched\"")
        || line.contains("\"resumedAgentId\"")
        || line.contains("\"backgroundTaskId\"")
        || line.contains("\"timeoutMs\"");
    let stop = !open.is_empty() && line.contains("\"task_type\"");
    if start || stop {
        let o = parse_line(line.trim_start_matches('\u{feff}'), fl);
        // a toolUseResult that is a string or a list is none
        let r = get(o.as_ref(), "toolUseResult").filter(|r| r.is_object());
        let mut id: Option<&Value> = None;
        let mut kind = TaskKind::Task;
        let mut run = None;
        if let Some(r) = r {
            let f = |n: &str| get(Some(r), n);
            if has(r, "status") && eq_word(f("status"), "async_launched") {
                if has(r, "taskId") && truthy(f("taskId")) {
                    id = f("taskId");
                    if (has(r, "taskType") && ieq(&to_ps_string(f("taskType")), "local_workflow"))
                        || has(r, "workflowName")
                    {
                        kind = TaskKind::Workflow;
                    }
                    if has(r, "runId") && truthy(f("runId")) {
                        run = Some(to_ps_string(f("runId")));
                    }
                } else if has(r, "agentId") {
                    id = f("agentId");
                    kind = TaskKind::Agent;
                }
            } else if has(r, "resumedAgentId") {
                id = f("resumedAgentId");
                kind = TaskKind::Agent;
            } else if has(r, "backgroundTaskId") && truthy(f("backgroundTaskId")) {
                id = f("backgroundTaskId");
                kind = TaskKind::Shell;
            } else if has(r, "taskId") && truthy(f("taskId")) && has(r, "timeoutMs") {
                // A Monitor's start (`{taskId, timeoutMs, persistent}`, no
                // status): a shell the chat has out. Rust only: the
                // PowerShell twin does not see it (FUTURE_WORK.md "A
                // Monitor's row: Tier 1 not run").
                id = f("taskId");
                kind = TaskKind::Shell;
            } else if has(r, "task_id") && has(r, "task_type") {
                // TaskStop's result: that task is over
                open.remove(&to_ps_string(f("task_id")));
                return;
            }
        }
        if let (Some(o), Some(r), true) = (o.as_ref(), r, truthy(id)) {
            let id = to_ps_string(id);
            let print =
                has(o, "entrypoint") && ieq(&to_ps_string(get(Some(o), "entrypoint")), "sdk-cli");
            let at = if has(o, "timestamp") {
                date_of_in(get(Some(o), "timestamp"), fl, zone)
            } else {
                None
            };
            let note = ["description", "workflowName", "command"]
                .iter()
                .map(|n| get(Some(r), n))
                .find(|v| truthy(*v))
                .map(to_ps_string);
            open.remove(&id);
            open.insert(
                id.clone(),
                Start {
                    id,
                    at,
                    print,
                    kind,
                    run,
                    note,
                },
            );
            return;
        }
    }
    // a Monitor's event names its task but ends nothing; its end is the
    // `stream ended` notice, a TaskStop, or the shell going (Rust only)
    if !open.is_empty()
        && line.contains("<task-id>")
        && !line.contains("<summary>Monitor event:")
        && !(cut && line.contains("finish before the previous session ended</summary>"))
    {
        let keys: Vec<String> = open.keys().map(str::to_string).collect();
        for t in keys {
            if line.contains(&format!("<task-id>{t}</task-id>")) {
                open.remove(&t);
            }
        }
    }
}

/// Read-ChatTextAt: `count` bytes from `at` as UTF-8, fewer where the file
/// ends first.
pub fn read_text_at(f: &mut File, at: u64, count: u64) -> std::io::Result<String> {
    f.seek(SeekFrom::Start(at))?;
    let mut buf = Vec::with_capacity(count as usize);
    f.by_ref().take(count).read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Read-ChatLastWord: whether the last message record ended its turn;
/// None after 16 MB with none, or on an error.
pub fn last_word(path: &Path) -> Option<bool> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    for size in [64 * 1024u64, 1024 * 1024, 16 * 1024 * 1024] {
        let take = size.min(len);
        let text = read_text_at(&mut f, len - take, take).ok()?;
        let lines: Vec<&str> = text.split('\n').collect();
        // the first line is a piece of one, unless this reached the start
        let low = usize::from(take < len);
        for l in lines[low..].iter().rev() {
            if !l.contains("\"message\":{") {
                continue;
            }
            let Some(role) = ROLE.captures(l) else {
                continue;
            };
            if &role[1] == "user" {
                return Some(false);
            }
            let sr = STOP.captures_iter(l).last();
            return Some(sr.is_some_and(|c| {
                c.get(1).is_some_and(|g| {
                    ieq(g.as_str(), "end_turn") || ieq(g.as_str(), "stop_sequence")
                })
            }));
        }
        if take >= len {
            return Some(false); // the whole file, and not a message in it
        }
    }
    None
}

/// FileInfo's `Exists` (a file, not a folder) and `LastWriteTimeUtc`.
pub fn file_time(path: &Path) -> Option<(u64, SystemTime)> {
    let md = fs::metadata(path).ok().filter(|m| m.is_file())?;
    Some((md.len(), md.modified().ok()?))
}

pub fn wall_of(t: SystemTime, zone: Zone) -> NaiveDateTime {
    zone.wall(DateTime::<Utc>::from(t))
}

/// `LastWriteTimeUtc.Ticks`
fn ticks_of(t: SystemTime) -> i64 {
    const EPOCH_TICKS: i64 = 621_355_968_000_000_000;
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => EPOCH_TICKS + (d.as_nanos() / 100) as i64,
        Err(e) => EPOCH_TICKS - (e.duration().as_nanos() / 100) as i64,
    }
}

/// Test-ChatAgentDone over `<sessionDir>/subagents/agent-<id>.jsonl`.
pub fn agent_done(
    cache: &mut BackgroundCache,
    path: &Path,
    after: Option<Instant>,
    zone: Zone,
) -> Option<bool> {
    let (len, mtime) = file_time(path)?;
    // a file untouched since the start judged says nothing of it
    if after.is_some_and(|a| wall_of(mtime, zone) < zone.wall(a)) {
        return Some(false);
    }
    let key = format!("{}|{}|{}", path.display(), len, ticks_of(mtime));
    if let Some(&d) = cache.agents.get(&key) {
        return Some(d);
    }
    let done = last_word(path)?; // nothing kept: it is asked again
    if cache.agents.len() > 256 {
        cache.agents.clear();
    }
    cache.agents.insert(key, done);
    Some(done)
}

/// Get-ChatSessionDir: the folder beside a transcript, named by its id.
pub fn session_dir(path: &Path) -> PathBuf {
    let stem = path.file_stem().map(PathBuf::from).unwrap_or_default();
    path.parent().unwrap_or(Path::new("")).join(stem)
}

/// Select-ChatBackgroundOpen: the items still out, in order. `since` is
/// the chat's process start as local wall-clock time.
pub fn select_open(
    open: &CiMap<Start>,
    since: NaiveDateTime,
    skip_print: bool,
    shells: bool,
    session_dir: Option<&Path>,
    cache: &mut BackgroundCache,
    zone: Zone,
) -> Vec<Start> {
    let mut out = Vec::new();
    for t in open.values() {
        if skip_print && t.print {
            continue;
        }
        if t.at.is_some_and(|a| zone.wall(a) < since) {
            continue;
        }
        if t.kind == TaskKind::Shell && !shells {
            continue;
        }
        if let Some(dir) = session_dir.filter(|d| !d.as_os_str().is_empty()) {
            if let (TaskKind::Workflow, Some(run)) =
                (t.kind, t.run.as_deref().filter(|r| !r.is_empty()))
            {
                // a run record written since this start: a second's slack
                let rf = dir.join("workflows").join(format!("{run}.json"));
                if let Some((_, m)) = file_time(&rf) {
                    let ended = match t.at {
                        None => true,
                        Some(a) => wall_of(m, zone) >= zone.wall(a) - Duration::seconds(1),
                    };
                    if ended {
                        continue;
                    }
                }
            }
            if t.kind == TaskKind::Agent {
                let af = dir.join("subagents").join(format!("agent-{}.jsonl", t.id));
                if agent_done(cache, &af, t.at, zone) == Some(true) {
                    continue;
                }
            }
        }
        out.push(t.clone());
    }
    out
}

/// Test-ChatPrintLive over `$alive`.
pub fn print_live(alive: &[Entry], sid: &str) -> bool {
    alive.iter().filter(|e| ieq(&e.session_id, sid)).any(|e| {
        (!e.kind.is_empty() && !ieq(&e.kind, "interactive"))
            || SDK_ENTRYPOINTS.contains(&e.entrypoint.as_str())
    })
}

/// `[int64]$x` of a JSON value, None where PowerShell throws: a double or a
/// numeric string rounds half to even.
fn ps_int64(v: &Value) -> Option<i64> {
    let round = |f: f64| {
        let r = f.round_ties_even();
        (r.is_finite() && r >= i64::MIN as f64 && r < i64::MAX as f64).then_some(r as i64)
    };
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().and_then(round)),
        Value::String(s) => {
            let s = s.trim();
            s.parse::<i64>()
                .ok()
                .or_else(|| s.parse::<f64>().ok().and_then(round))
        }
        Value::Bool(b) => Some(i64::from(*b)),
        _ => None,
    }
}

/// A FILETIME (100 ns since 1601, UTC) as the instant.
pub fn instant_of_filetime(ft: u64) -> Option<Instant> {
    let unix = ft as i64 - 116_444_736_000_000_000;
    DateTime::<Utc>::from_timestamp(
        unix.div_euclid(10_000_000),
        (unix.rem_euclid(10_000_000) * 100) as u32,
    )
}

/// Get-ChatqEntryStart: StartedAt as local time, else the process's own
/// start from the table (`Get-Process -Id`), else MinValue. `procs` is
/// the table, taken once a pass when first wanted.
pub fn entry_start(
    e: &Entry,
    procs: &mut Option<Option<Vec<Proc>>>,
    get_procs: &mut dyn FnMut() -> Option<Vec<Proc>>,
    zone: Zone,
) -> NaiveDateTime {
    // FromUnixTimeMilliseconds' range
    const MS_MIN: i64 = -62_135_596_800_000;
    const MS_MAX: i64 = 253_402_300_799_999;
    if let Some(t) = e
        .started_at
        .as_ref()
        .filter(|v| truthy(Some(v)))
        .and_then(ps_int64)
        .filter(|ms| (MS_MIN..=MS_MAX).contains(ms))
        .and_then(DateTime::<Utc>::from_timestamp_millis)
    {
        return zone.wall(t);
    }
    let table = procs.get_or_insert_with(get_procs);
    u32::try_from(e.pid)
        .ok()
        .and_then(|pid| table.as_ref()?.iter().find(|p| p.pid == pid))
        .and_then(|p| p.created)
        .and_then(instant_of_filetime)
        .map_or_else(min_wall, |t| zone.wall(t))
}

/// Read-ChatBackgroundOpen: a transcript read whole as
/// `StreamReader.ReadLine` does (a BOM dropped, CRLF, LF or CR ending a
/// line, the last line kept unterminated), each line through [step_line]:
/// every start nothing in it ended. None where it cannot be read.
pub fn read_open(transcript: &Path, fl: Flavour, zone: Zone) -> Option<CiMap<Start>> {
    let bytes = fs::read(transcript).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut open = CiMap::new();
    for line in read_lines(&text) {
        step_line(&mut open, line, fl, zone);
    }
    Some(open)
}

/// The lines of a text as `StreamReader.ReadLine` (so `File.ReadLines`)
/// gives them: a BOM dropped, CRLF, LF or CR ending a line, the last line
/// kept unterminated, and no empty one after the last terminator.
pub fn read_lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
        let line = &rest[..end];
        let cut = if rest[end..].starts_with("\r\n") {
            2
        } else if end < rest.len() {
            1
        } else {
            0
        };
        rest = &rest[end + cut..];
        Some(line)
    })
}

/// Get-ChatBackgroundTasks: the starts a transcript has out ([read_open]),
/// then [select_open] with no shells. Empty where it cannot be read.
/// `skip_print` is `-SkipPrint`: the starts a print-mode run wrote are left
/// out, which only a caller that knows no print-mode process of the chat
/// still lives (see [print_live]) may ask for. `since` is the chat's
/// process start as local wall-clock time.
// Deferred: DEFERRED.md "A cheaper look at a window's chats"
// Deferred: DEFERRED.md "A `claude -p` that is not chatq's"
pub fn background_tasks(
    transcript: &Path,
    since: NaiveDateTime,
    skip_print: bool,
    fl: Flavour,
    zone: Zone,
) -> Vec<Start> {
    let Some(open) = read_open(transcript, fl, zone) else {
        return Vec::new();
    };
    let dir = session_dir(transcript);
    select_open(
        &open,
        since,
        skip_print,
        false,
        Some(&dir),
        &mut BackgroundCache::default(),
        zone,
    )
}
