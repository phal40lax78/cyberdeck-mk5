//! A run's state file and the writes a start makes to its job:
//! [write] is [Write-ChatRunState](src/chatrm.ps1) (the job's own file in
//! `data/run-states/` and `data/run-state`, the one slot older windows read
//! to hand a chat's tab over to the run's live view), [read] and [read_all]
//! are [Read-ChatRunState](src/chatrm.ps1),
//! [away_at_end] is [Get-ChatqAwayAtEnd](src/watcher.ps1), and [defer],
//! [undo_start] and [cancelled_start] are
//! [Set-ChatqJobDeferred](src/watcher.ps1),
//! [Undo-ChatqJobStart](src/watcher.ps1) and
//! [Stop-ChatqCancelledStart](src/watcher.ps1).
//!
//! The three job functions change the job they are given in memory, as
//! PowerShell changes `$Job`, and answer what the caller then does with it:
//! the state move or save, the alert, the line, the completion. Where each
//! goes to disk is the pre-run's (it writes Update-only), so none of them makes
//! a write itself but for the cancel file it takes away.
//!
//! The state file is written as PowerShell's `ConvertTo-Json -Compress` writes
//! it under the edition `fl` ([crate::permitrun::json_compact]). One
//! difference is left open: a job read from its file under pwsh 7 holds its
//! `startedAt` as a `[datetime]`, which that edition writes in its own
//! spelling ([started_at] does that for the `o` stamp chatq writes); a
//! `/Date(` form, or a `title` that is exactly such a stamp, is not
//! followed. Vector: native/vectors/run-state.json.
//! Deferred: DEFERRED.md "Dates past the shapes the vectors pin"

use crate::board::defer_why;
use crate::fsx;
use crate::jobs::{is_continue, ps_int, set_prop};
use crate::json::{self, get, ieq, parse_tolerant_in, ps_return, to_ps_string, truthy};
use crate::lane::Alert;
use crate::paths::{Paths, join};
use crate::permitrun::json_compact;
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_in, stamp_utc};
use chrono::{Duration, FixedOffset};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// `$script:ChatqDot`
const DOT: char = '\u{00B7}';

/// `$script:ChatqShellWaitMinutes` ([src/live-chats.ps1](src/live-chats.ps1)):
/// how long a wait on a background shell alone is bounded to.
pub const SHELL_WAIT_MINUTES: i64 = 20;

/// `ValidateSet('handover', 'running', 'ended')`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// a window's tab still shows the chat: the windows in `host_pids` are
    /// asked to close it
    Handover,
    /// the run goes in, every job
    Running,
    /// it is over, however
    Ended,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Handover => "handover",
            Phase::Running => "running",
            Phase::Ended => "ended",
        }
    }
}

/// `-Run`: what the start judged and did, the same across a run's writes.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    /// `HostPids`: the windows whose tab shows the chat
    pub host_pids: Vec<i32>,
    /// `OldProcess`; `none` where empty
    pub old_process: String,
    /// `Away`: the idle clock at the start, `$null` unjudged
    pub away: Option<bool>,
    /// `Beside`: why the run goes in beside a view of the chat
    pub beside: Option<String>,
    /// `HandoverId`
    pub handover_id: Option<String>,
    /// `TabClosed`: a window closed the chat's tab for this run
    pub tab_closed: bool,
}

impl Default for Run {
    /// `@{ HostPids = @(); OldProcess = 'none'; Away = $null; Beside = $null;
    /// HandoverId = $null; TabClosed = $false }`
    fn default() -> Run {
        Run {
            host_pids: Vec::new(),
            old_process: "none".into(),
            away: None,
            beside: None,
            handover_id: None,
            tab_closed: false,
        }
    }
}

/// What one write takes from outside the job: the things PowerShell asks the
/// machine for.
#[derive(Clone, Debug)]
pub struct Stamp {
    /// `[guid]::NewGuid()`
    pub id: String,
    /// [Get-ChatqRunnerPid](src/queue.ps1): chatqd's own pid
    pub runner_pid: u32,
    /// `Get-Date`, and the zone it reads in
    pub now: Instant,
    pub zone: Zone,
    /// [Get-ChatqJobPath](src/queue.ps1): the file the job was read from
    pub job_path: String,
    /// the job was read from its file just now (`Find-ChatqJob`, a pass of
    /// `Get-ChatqJobs`), not held since the start set its fields: under
    /// pwsh 7 its stamps are `[datetime]`s
    pub read: bool,
}

/// The object [write] saves, in PowerShell's key order.
pub fn state(p: &Paths, fl: Flavour, job: &Value, phase: Phase, run: &Run, at: &Stamp) -> Value {
    let field = |n: &str| get(Some(job), n);
    let text = |n: &str| Value::String(to_ps_string(field(n)));
    let or_null = |n: &str| match field(n) {
        v if truthy(v) => Value::String(to_ps_string(v)),
        _ => Value::Null,
    };
    let sends_continue =
        is_continue(field("kind")) || ieq(&to_ps_string(field("retryAs")), "continue");
    let id = to_ps_string(field("id"));
    let mut o = Map::new();
    o.insert("id".into(), json!(at.id));
    o.insert(
        "kind".into(),
        json!(if sends_continue { "continue" } else { "prompt" }),
    );
    o.insert("phase".into(), json!(phase.as_str()));
    o.insert("jobId".into(), json!(id));
    o.insert("seq".into(), field("seq").cloned().unwrap_or(Value::Null));
    o.insert("provider".into(), text("provider"));
    o.insert("sessionId".into(), or_null("sessionId"));
    o.insert("title".into(), text("title"));
    o.insert("cwd".into(), text("cwd"));
    o.insert("home".into(), or_null("home"));
    o.insert(
        "hostPids".into(),
        run.host_pids.iter().copied().filter(|n| *n != 0).collect(),
    );
    o.insert(
        "oldProcess".into(),
        json!(if run.old_process.is_empty() {
            "none"
        } else {
            &run.old_process
        }),
    );
    o.insert(
        "handoverId".into(),
        match phase {
            Phase::Handover => json!(at.id),
            _ => match run.handover_id.as_deref() {
                Some(h) if !h.is_empty() => json!(h),
                _ => Value::Null,
            },
        },
    );
    o.insert("runnerPid".into(), json!(at.runner_pid));
    o.insert("away".into(), json!(run.away));
    o.insert(
        "beside".into(),
        match run.beside.as_deref() {
            Some(b) if !b.is_empty() => json!(b),
            _ => Value::Null,
        },
    );
    o.insert("ultracode".into(), json!(truthy(field("ultracode"))));
    o.insert("effort".into(), or_null("effort"));
    o.insert("log".into(), json!(join(&p.logs, &format!("{id}.jsonl"))));
    o.insert("job".into(), json!(at.job_path));
    o.insert("state".into(), text("state"));
    o.insert("startedAt".into(), started_at(job, fl, at));
    o.insert("at".into(), json!(stamp_in(at.now, at.zone)));
    Value::Object(o)
}

/// `$Job.startedAt` as `ConvertTo-Json` writes it. A job read from its file
/// holds it as the `[datetime]` pwsh 7 made of the `o` stamp, which that
/// edition writes with the fraction's trailing zeros dropped; 5.1 keeps a
/// string a string.
fn started_at(job: &Value, fl: Flavour, at: &Stamp) -> Value {
    let v = get(Some(job), "startedAt").cloned().unwrap_or(Value::Null);
    let (Value::String(s), true) = (&v, at.read && fl == Flavour::Core) else {
        return v;
    };
    let Some(local) = FixedOffset::east_opt(at.zone.offset_at(at.now)) else {
        return v;
    };
    let doc = serde_json::to_vec(&json!({ "v": s })).unwrap_or_default();
    match json::ps_dates_in(&doc, fl, local).into_iter().next() {
        Some((_, o)) => Value::String(trim_fraction(&o)),
        None => v,
    }
}

/// `2026-12-07T01:02:03.4500000Z` as `2026-12-07T01:02:03.45Z`: the
/// fraction's trailing zeros, and the point where none is left, dropped.
fn trim_fraction(o: &str) -> String {
    let Some(dot) = o.find('.') else {
        return o.to_string();
    };
    let digits = o[dot + 1..].bytes().take_while(u8::is_ascii_digit).count();
    let frac = o[dot + 1..dot + 1 + digits].trim_end_matches('0');
    let point = if frac.is_empty() {
        String::new()
    } else {
        format!(".{frac}")
    };
    format!("{}{point}{}", &o[..dot], &o[dot + 1 + digits..])
}

/// How long an `ended` job file is kept ([prune]).
const KEEP_ENDED_HOURS: i64 = 24;

/// `data/run-states/<jobId>.json`, the job's own file.
pub fn job_file(p: &Paths, job_id: &str) -> PathBuf {
    p.run_states_dir().join(format!("{job_id}.json"))
}

/// [Write-ChatRunState](src/chatrm.ps1): the job's own file, then the slot
/// `data/run-state` with the same bytes, each written whole, replacing the
/// last, and the new write's id returned. A write that fails is let go, as
/// the `try` there lets it. The slot is the last write's, whichever job it
/// is; older windows read only that.
/// Deferred: DEFERRED.md "The legacy run-state slot".
pub fn write(p: &Paths, fl: Flavour, job: &Value, phase: Phase, run: &Run, at: &Stamp) -> String {
    write_in(p, fl, job, phase, run, at, true);
    at.id.clone()
}

/// [write], the slot too only where `slot` says so (`-NoSlot`).
fn write_in(p: &Paths, fl: Flavour, job: &Value, phase: Phase, run: &Run, at: &Stamp, slot: bool) {
    let text = json_compact(&state(p, fl, job, phase, run, at), fl);
    let _ = fsx::save_text(&job_file(p, &to_ps_string(get(Some(job), "id"))), &text);
    if slot {
        let _ = fsx::save_text(&p.run_state(), &text);
    }
    prune(p, fl, at.now, at.zone);
}

/// The run-state a watcher that died mid-run left, ended, as
/// [Repair-ChatqInterrupted](src/watcher.ps1) ends it, so a window takes back
/// the tab its handover closed. `away` is the idle clock now
/// ([away_at_end]). The handover's id is kept as it was: whether a window
/// closed the tab died with the watcher, and a 30 s hold on the chat's next
/// run costs less than a run going in while a window puts the tab back. The
/// slot is ended too only where it names the job: it may hold another run's.
/// False where there is none for `job`, or it is `ended` already.
pub fn end_left(
    p: &Paths,
    fl: Flavour,
    job: &Value,
    away: Result<bool, String>,
    at: &Stamp,
) -> bool {
    let id = to_ps_string(get(Some(job), "id"));
    let Some(rs) = read(p, fl, &id) else {
        return false;
    };
    let field = |n: &str| get(Some(&rs), n);
    let text = |n: &str| Some(to_ps_string(field(n))).filter(|s| !s.is_empty());
    if !ieq(&to_ps_string(field("jobId")), &id) || ieq(&to_ps_string(field("phase")), "ended") {
        return false;
    }
    let pids = match field("hostPids") {
        Some(Value::Array(a)) => a.iter().filter_map(|v| ps_int(Some(v), fl)).collect(),
        v => ps_int(v, fl).into_iter().collect(),
    };
    let run = Run {
        host_pids: pids,
        old_process: text("oldProcess").unwrap_or_default(),
        away: away_at_end(field("away").and_then(Value::as_bool), away),
        beside: text("beside"),
        handover_id: text("handoverId"),
        tab_closed: false,
    };
    let on_slot = read_file(&p.run_state(), fl)
        .is_some_and(|s| ieq(&to_ps_string(get(Some(&s), "jobId")), &id));
    write_in(p, fl, job, Phase::Ended, &run, at, on_slot);
    true
}

/// The files of `data/run-states/` whose phase is `ended` and whose `at` is
/// over 24 h before `now` are removed, at each write. A file that does not
/// read, or has no `at`, is left; nothing else deletes them.
fn prune(p: &Paths, fl: Flavour, now: Instant, zone: Zone) {
    let Ok(dir) = fs::read_dir(p.run_states_dir()) else {
        return;
    };
    for f in dir.flatten().map(|e| e.path()) {
        if f.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let Some(rs) = read_file(&f, fl) else {
            continue;
        };
        let old = date_of_in(get(Some(&rs), "at"), fl, zone)
            .is_some_and(|at| now - at > Duration::hours(KEEP_ENDED_HOURS));
        if old && ieq(&to_ps_string(get(Some(&rs), "phase")), "ended") {
            let _ = fs::remove_file(&f);
        }
    }
}

/// One run-state file as [Read-ChatRunState](src/chatrm.ps1) reads it: its
/// object, or None for no file, text that is not JSON or not an object.
pub fn read_file(path: &Path, fl: Flavour) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    ps_return(parse_tolerant_in(&bytes, fl).value, fl).filter(Value::is_object)
}

/// `Read-ChatRunState -JobId`: that job's file, else the slot if it names
/// that job.
pub fn read(p: &Paths, fl: Flavour, job_id: &str) -> Option<Value> {
    read_file(&job_file(p, job_id), fl).or_else(|| {
        read_file(&p.run_state(), fl).filter(|s| ieq(&to_ps_string(get(Some(s), "jobId")), job_id))
    })
}

/// `Read-ChatRunState` with no `-JobId`: every file of `data/run-states/`
/// by name (ordinal, case blind), then the slot, one entry per `jobId` - the slot's replaces its
/// job's file only when its `at` is later - so a run's end the slot has
/// since lost to another job's write is still there. Deferred: DEFERRED.md "The legacy run-state slot".
pub fn read_all(p: &Paths, fl: Flavour, zone: Zone) -> Vec<Value> {
    let mut files: Vec<PathBuf> = fs::read_dir(p.run_states_dir())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|f| f.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort_by_key(|f| f.file_name().map(|n| n.to_ascii_uppercase()));
    let mut all: Vec<Value> = files.iter().filter_map(|f| read_file(f, fl)).collect();
    if let Some(slot) = read_file(&p.run_state(), fl) {
        let key = to_ps_string(get(Some(&slot), "jobId"));
        let at = |v: &Value| date_of_in(get(Some(v), "at"), fl, zone);
        match all
            .iter()
            .position(|e| ieq(&to_ps_string(get(Some(e), "jobId")), &key))
        {
            None => all.push(slot),
            Some(i) if at(&slot).is_some_and(|s| at(&all[i]).is_none_or(|f| s > f)) => {
                all[i] = slot;
            }
            Some(_) => {}
        }
    }
    all
}

/// [Get-ChatqAwayAtEnd](src/watcher.ps1): away as a run ends, judged now.
/// `away` is what [Test-ChatqUserAway](src/alerts.ps1) answered, `Err` where
/// it threw: the start's judgement `at_start` stands then.
pub fn away_at_end(at_start: Option<bool>, away: Result<bool, String>) -> Option<bool> {
    match away {
        Ok(b) => Some(b),
        Err(_) => at_start,
    }
}

/// `@{ Action; Why; Since; Note; ShellOnly }` of
/// [Set-ChatqJobDeferred](src/watcher.ps1)'s `-Act`: what the chat is waited
/// for. `why` is the reason, `None` or empty a busy chat.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wait {
    pub why: Option<String>,
    pub since: Option<Instant>,
    pub note: Option<String>,
    /// a wait on a background shell alone, which is bounded
    pub shell_only: bool,
}

/// What [defer] decided; the job it changed is the caller's.
#[derive(Clone, Debug, PartialEq)]
pub enum Deferral {
    /// 24 hours of waiting: the job ends `failed`, for `why`, with `result`
    /// (`Complete-ChatqJob ... -Existing`); `alert` is sent when that moved
    /// the job. `Set-ChatqJobDeferred` returned `$true`.
    GaveUp {
        result: Value,
        why: &'static str,
        alert: Alert,
    },
    /// Queued again for a later look. `alert` is the 2 h word, sent whether
    /// or not the write below goes through. `moved`: `Set-ChatqJobState
    /// queued <text> -Existing`, else `Save-ChatqJob -Existing`; where it
    /// kept the job, `line` goes to watcher.log. Returned `$false`.
    Waits {
        alert: Option<Alert>,
        moved: bool,
        text: String,
        line: String,
    },
}

/// The throw `$Now - $null` makes where `deferredSince` names no time.
pub const NO_SINCE: &str =
    "Cannot find an overload for \"op_Subtraction\" and the argument count: \"2\".";

/// [Set-ChatqJobDeferred](src/watcher.ps1): a job put off because its chat
/// is in use, looked at again later. `job` is changed as `Set-ChatqProp`
/// changes it (`Err` is the throw, after the changes made so far); `now` is
/// `Get-Date` and `zone` the zone it reads in.
pub fn defer(
    job: &mut Value,
    act: &Wait,
    now: Instant,
    fl: Flavour,
    zone: Zone,
) -> Result<Deferral, String> {
    let why = act
        .why
        .clone()
        .filter(|w| !w.is_empty())
        .unwrap_or_else(|| "busy".into());
    // no reason kept yet reads as busy: what it did before was no wait this
    // one changes from
    let was = Some(to_ps_string(get(Some(job), "deferWhy")))
        .filter(|w| !w.is_empty())
        .unwrap_or_else(|| "busy".into());
    let tries = if ieq(&why, &was) {
        ps_int(get(Some(job), "deferTries"), fl).unwrap_or(0) + 1
    } else {
        1
    };
    set_prop(job, "deferTries", json!(tries));
    set_prop(job, "deferWhy", json!(why));
    set_prop(
        job,
        "deferSince",
        act.since.map_or(Value::Null, |s| json!(stamp_utc(s))),
    );
    set_prop(job, "deferNote", note_value(act));
    let what = defer_why(job, now, fl, zone);
    let note = act
        .note
        .as_deref()
        .filter(|n| !n.is_empty())
        .map_or_else(String::new, |n| format!(": {n}"));
    let mut alert = None;
    if !act.shell_only {
        if !truthy(get(Some(job), "deferredSince")) {
            set_prop(job, "deferredSince", json!(stamp_utc(now)));
        }
        let since = date_of_in(get(Some(job), "deferredSince"), fl, zone).ok_or(NO_SINCE)?;
        let waited = now - since;
        if waited >= Duration::hours(24) {
            let r = match why.to_ascii_lowercase().as_str() {
                "background" => "its background work ran for 24 h",
                "in-use" => "its tab stayed in use for 24 h",
                "turn" => "its chat stayed in a turn for 24 h",
                w => crate::provider::held_by(w)
                    .map_or("the chat stayed busy for 24 h", |h| h.gave_up),
            };
            let said = if !ieq(&why, "busy") {
                format!("{r}, gave up")
            } else {
                "busy for 24 h, gave up".to_string()
            };
            return Ok(Deferral::GaveUp {
                result: json!({"kind": "failed", "reason": r}),
                why: "busy 24h",
                alert: Alert {
                    event: "failed",
                    text: format!("{} {DOT} {said}", title_of(job)),
                    priority: 2,
                },
            });
        }
        if waited >= Duration::hours(2) && !truthy(get(Some(job), "busyAlerted")) {
            set_prop(job, "busyAlerted", json!(true));
            let said = match &what {
                Some(w) => format!("{w}{note}, for 2 h now - chatq goes on waiting"),
                None => "has been busy for 2 h - chatq waits until it is idle".to_string(),
            };
            alert = Some(Alert {
                event: "waiting",
                text: format!("{} {DOT} {said}", title_of(job)),
                priority: 0,
            });
        }
    }
    // sent as Next from the console: looked at again soon, not in 5 minutes.
    // A tab in use: each look is a start taken back and the window asked
    // again, so a tab someone stays in is asked less often. A thread VS
    // Code's Codex extension holds is the same: each look is a codex run
    // that failed at once; an open Antigravity session is a wait that long too.
    let mut back: i64 = if ["in-use", "turn"].iter().any(|w| ieq(&why, w))
        || crate::provider::held_by(&why).is_some()
    {
        [60, 120, 300][(tries.clamp(1, 3) - 1) as usize]
    } else if truthy(get(Some(job), "sendNow")) {
        30
    } else {
        300
    };
    // a wait on shells alone ends at its bound, not up to 5 minutes past it
    if let (true, Some(since)) = (act.shell_only, act.since) {
        let d = since + Duration::minutes(SHELL_WAIT_MINUTES) - now;
        let ns = d.num_nanoseconds().unwrap_or(i64::MAX);
        let left = ns.div_euclid(1_000_000_000) + i64::from(ns.rem_euclid(1_000_000_000) != 0);
        if left > 0 && left < back {
            back = left.max(5);
        }
    }
    set_prop(
        job,
        "deferUntil",
        json!(stamp_utc(now + Duration::seconds(back))),
    );
    let text = match &what {
        Some(w) => format!("{w}{note}"),
        None => "chat is in use".to_string(),
    };
    // its history says what it waits for once, not every 5 minutes
    let moved = !ieq(&to_ps_string(get(Some(job), "state")), "queued") || !ieq(&why, &was);
    let line = format!("#{} deferred: {text}", to_ps_string(get(Some(job), "seq")));
    Ok(Deferral::Waits {
        alert,
        moved,
        text,
        line,
    })
}

fn title_of(job: &Value) -> String {
    to_ps_string(get(Some(job), "title"))
}

fn note_value(act: &Wait) -> Value {
    match act.note.as_deref() {
        Some(n) if !n.is_empty() => json!(n),
        _ => Value::Null,
    }
}

/// `$was` of [Invoke-ChatqJob](src/watcher.ps1): the fields a start
/// overwrites, as the job had them before.
#[derive(Clone, Debug, PartialEq)]
pub struct Was {
    pub started_at: Value,
    pub attempts: i32,
    pub deferred_since: Value,
    pub defer_why: Value,
    pub defer_since: Value,
    pub defer_note: Value,
    pub defer_tries: Value,
}

impl Was {
    /// `@{ StartedAt = $Job.startedAt; Attempts = [int]$Job.attempts; ... }`
    pub fn of(job: &Value, fl: Flavour) -> Was {
        let at = |n: &str| get(Some(job), n).cloned().unwrap_or(Value::Null);
        Was {
            started_at: at("startedAt"),
            attempts: ps_int(get(Some(job), "attempts"), fl).unwrap_or(0),
            deferred_since: at("deferredSince"),
            defer_why: at("deferWhy"),
            defer_since: at("deferSince"),
            defer_note: at("deferNote"),
            defer_tries: at("deferTries"),
        }
    }
}

/// [Undo-ChatqJobStart](src/watcher.ps1): a job set running whose run did
/// not go in after all, as it was before it started - its attempt not
/// counted, what it waited for last back, and no Ultracode or level, which
/// the next start judges again - queued as quietly as it was set running (no
/// history, no jobs.log line).
pub fn undo_start(job: &mut Value, was: &Was) {
    set_prop(job, "state", json!("queued"));
    set_prop(job, "startedAt", was.started_at.clone());
    set_prop(job, "attempts", json!(was.attempts));
    set_prop(job, "deferredSince", was.deferred_since.clone());
    set_prop(job, "deferWhy", was.defer_why.clone());
    set_prop(job, "deferSince", was.defer_since.clone());
    set_prop(job, "deferNote", was.defer_note.clone());
    set_prop(job, "deferTries", was.defer_tries.clone());
    set_prop(job, "runnerPid", Value::Null);
    set_prop(job, "ultracode", Value::Null);
    set_prop(job, "effort", Value::Null);
}

/// What [cancelled_start] leaves for the caller: the job ends `failed`
/// (`Complete-ChatqJob`), then `line` goes to watcher.log, W is saved and
/// the board redrawn.
#[derive(Clone, Debug, PartialEq)]
pub struct CancelledStart {
    pub result: Value,
    pub why: &'static str,
    pub line: String,
}

/// [Stop-ChatqCancelledStart](src/watcher.ps1): a cancel written while the
/// job stood running before its run went in. `None` when there is none;
/// else the cancel file is taken away and `job` is as a run that never went
/// in leaves it: the start before (`was`), no Ultracode or level, and
/// ready to end `failed`, `cancelled`. W's `current` is the caller's to
/// clear.
pub fn cancelled_start(
    cancel: &Path,
    job: &mut Value,
    was: Option<&Was>,
) -> Option<CancelledStart> {
    if !cancel.exists() {
        return None;
    }
    let _ = fs::remove_file(cancel);
    if let Some(w) = was {
        set_prop(job, "startedAt", w.started_at.clone());
        set_prop(job, "attempts", json!(w.attempts));
    }
    set_prop(job, "ultracode", Value::Null);
    set_prop(job, "effort", Value::Null);
    Some(CancelledStart {
        result: json!({"kind": "failed", "reason": "cancelled"}),
        why: "cancelled",
        line: format!("#{} failed: cancelled", to_ps_string(get(Some(job), "seq"))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fraction_loses_its_trailing_zeros_and_then_its_point() {
        assert_eq!(
            trim_fraction("2026-12-07T01:02:03.4500000Z"),
            "2026-12-07T01:02:03.45Z"
        );
        assert_eq!(
            trim_fraction("2026-12-07T01:02:03.0000000Z"),
            "2026-12-07T01:02:03Z"
        );
        assert_eq!(
            trim_fraction("2026-12-07T01:02:03Z"),
            "2026-12-07T01:02:03Z"
        );
        assert_eq!(
            trim_fraction("2026-12-07T10:02:03.1234567+09:00"),
            "2026-12-07T10:02:03.1234567+09:00"
        );
    }

    #[test]
    fn the_start_s_judgement_stands_where_the_clock_cannot_be_read() {
        assert_eq!(away_at_end(Some(true), Err("x".into())), Some(true));
        assert_eq!(away_at_end(None, Err("x".into())), None);
        assert_eq!(away_at_end(Some(true), Ok(false)), Some(false));
    }

    fn world(tag: &str) -> Paths {
        let dir = std::env::temp_dir().join(format!("chatq-runstate-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Paths::new(dir.to_str().unwrap())
    }

    fn put(p: &Paths, job: &str, phase: Phase, now: &str, id: &str) {
        let job = json!({"id": job, "seq": 1, "provider": "claude", "sessionId": "s", "title": "t", "cwd": "c", "state": "running"});
        let at = Stamp {
            id: id.into(),
            runner_pid: 1,
            now: chrono::DateTime::parse_from_rfc3339(now).unwrap().into(),
            zone: Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
            job_path: String::new(),
            read: false,
        };
        write(p, Flavour::Desktop, &job, phase, &Run::default(), &at);
    }

    fn ids(v: &[Value]) -> Vec<&str> {
        v.iter().map(|e| e["id"].as_str().unwrap()).collect()
    }

    fn zone() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
    }

    #[test]
    fn a_write_saves_the_job_s_file_and_the_slot_with_the_same_bytes() {
        let p = world("both");
        put(&p, "a", Phase::Running, "2026-12-09T01:00:00Z", "w1");
        put(&p, "b", Phase::Running, "2026-12-09T01:00:05Z", "w2");
        let (a, b) = (job_file(&p, "a"), job_file(&p, "b"));
        assert!(
            std::fs::read_to_string(a)
                .unwrap()
                .contains("\"id\":\"w1\"")
        );
        // the slot is the last write's, whichever job it is
        assert_eq!(
            std::fs::read(&b).unwrap(),
            std::fs::read(p.run_state()).unwrap()
        );
        let _ = std::fs::remove_dir_all(&p.root);
    }

    #[test]
    fn an_ended_file_over_a_day_old_goes_at_the_next_write_and_nothing_else_does() {
        let p = world("prune");
        put(&p, "ended-old", Phase::Ended, "2026-12-08T01:00:00Z", "e1");
        put(&p, "ended-edge", Phase::Ended, "2026-12-08T01:00:00Z", "e2");
        put(
            &p,
            "running-old",
            Phase::Running,
            "2026-12-01T01:00:00Z",
            "r1",
        );
        std::fs::write(p.run_states_dir().join("not-json.json"), "{").unwrap();
        // exactly a day is not over a day
        put(&p, "now", Phase::Running, "2026-12-09T01:00:00Z", "n1");
        assert!(job_file(&p, "ended-old").exists());
        put(&p, "now", Phase::Running, "2026-12-09T01:00:01Z", "n2");
        assert!(!job_file(&p, "ended-old").exists());
        assert!(!job_file(&p, "ended-edge").exists());
        assert!(job_file(&p, "running-old").exists());
        assert!(job_file(&p, "now").exists());
        assert!(p.run_states_dir().join("not-json.json").exists());
        let _ = std::fs::remove_dir_all(&p.root);
    }

    #[test]
    fn a_job_s_state_is_its_file_else_the_slot_when_that_names_it() {
        let p = world("read");
        put(&p, "a", Phase::Running, "2026-12-09T01:00:00Z", "w1");
        put(&p, "b", Phase::Running, "2026-12-09T01:00:05Z", "w2");
        assert_eq!(read(&p, Flavour::Desktop, "a").unwrap()["id"], "w1");
        assert_eq!(read(&p, Flavour::Desktop, "b").unwrap()["id"], "w2");
        assert!(read(&p, Flavour::Desktop, "c").is_none());
        // a start before the folder: the slot alone
        std::fs::remove_file(job_file(&p, "b")).unwrap();
        assert_eq!(read(&p, Flavour::Desktop, "b").unwrap()["id"], "w2");
        assert!(read(&p, Flavour::Desktop, "A").is_some_and(|v| v["id"] == "w1"));
        let _ = std::fs::remove_dir_all(&p.root);
    }

    #[test]
    fn every_job_s_state_by_name_with_the_slot_where_it_is_the_later() {
        let p = world("all");
        put(&p, "b", Phase::Running, "2026-12-09T01:00:00Z", "w1");
        put(&p, "a", Phase::Running, "2026-12-09T01:00:05Z", "w2");
        // the slot is a's, the later write: a's file is the same bytes
        assert_eq!(ids(&read_all(&p, Flavour::Desktop, zone())), ["w2", "w1"]);
        // the slot of a job with no file of its own: one more
        std::fs::remove_file(job_file(&p, "a")).unwrap();
        assert_eq!(ids(&read_all(&p, Flavour::Desktop, zone())), ["w1", "w2"]);
        // a slot an older install wrote over a job's newer file loses to it
        let old = std::fs::read_to_string(job_file(&p, "b"))
            .unwrap()
            .replace("w1", "old");
        let old = old.replace("2026-12-09T10:00:00", "2026-12-09T09:00:00");
        std::fs::write(p.run_state(), old).unwrap();
        assert_eq!(ids(&read_all(&p, Flavour::Desktop, zone())), ["w1"]);
        let _ = std::fs::remove_dir_all(&p.root);
    }

    #[test]
    fn a_job_that_never_started_is_cancelled_with_no_start_put_back() {
        let dir = std::env::temp_dir().join(format!("chatq-runstate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cancel = dir.join("j1.cancel");
        let mut job =
            json!({"seq": 3, "startedAt": "x", "attempts": 1, "ultracode": true, "effort": "high"});
        assert!(cancelled_start(&cancel, &mut job, None).is_none());
        std::fs::write(&cancel, "").unwrap();
        let got = cancelled_start(&cancel, &mut job, None).unwrap();
        assert_eq!(got.line, "#3 failed: cancelled");
        assert!(!cancel.exists());
        assert_eq!(job["startedAt"], "x");
        assert_eq!(job["ultracode"], Value::Null);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
