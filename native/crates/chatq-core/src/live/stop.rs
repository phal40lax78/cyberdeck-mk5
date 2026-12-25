//! The whole of [Stop-ChatIdleProcess](src/live-chats.ps1): who holds a chat
//! and, unless it only judges, ending what is a window's and idle, with
//! [Test-ChatVsCodeOwned](src/live-chats.ps1) and
//! [Get-ChatParentProcess](src/live-chats.ps1) (the parent comes from the
//! Toolhelp table, not CIM: the table is already read, CIM costs 0.7 to
//! 1.6 s). Moved out of the overlay collector's judge, which is now a wrapper
//! over [stop] with `judge_only`. It differs from PowerShell on purpose in
//! four places, each said where it sits: taskkill's own answer is read, "is
//! it running" is a fresh snapshot, a failed snapshot is `Err`, and every
//! compare PowerShell makes with `-eq` is case-blind.
//!
//! Every seam of [StopSeams] is a Stop-ChatIdleProcess global
//! (`ChatParentSeam`, `ChatqAliveSeam`, `ChatStopSeam`,
//! `ChatGraceSleepSeam`) or a thing it calls (`Get-Process`, `taskkill`,
//! `Write-ChatqWatchLog`, `Add-ChatIdleEnded`), so a test stands in for each.

use super::background::{
    background_tasks, entry_start, file_time, instant_of_filetime, min_wall, print_live, wall_of,
};
use super::procs;
use super::registry::{is_claude_process, is_session_alive, still_there};
use super::types::{Entry, Proc};
use crate::json::ieq;
use crate::time::{Flavour, Instant, Zone};
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// The process a chat's claude runs under: `Get-ChatParentProcess`'s
/// `@{ Pid; Name; StartTime }`, the start as a FILETIME.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parent {
    pub pid: u32,
    pub name: String,
    pub start: Option<u64>,
}

/// Test-ChatVsCodeOwned: is this claude a VS Code window's? Its entrypoint
/// is `claude-vscode` or none, and its parent a `Code` (or `Code - Insiders`)
/// that started before it.
// Deferred: DEFERRED.md "Auto-continue and a registry entry that names no entrypoint"
pub fn vscode_owned(
    entrypoint: &str,
    parent_name: &str,
    parent_start: Option<u64>,
    child_start: Option<u64>,
) -> bool {
    if !entrypoint.is_empty() && !ieq(entrypoint, "claude-vscode") {
        return false;
    }
    // `^Code( - Insiders)?$`, case-blind
    if !parent_name.eq_ignore_ascii_case("Code")
        && !parent_name.eq_ignore_ascii_case("Code - Insiders")
    {
        return false;
    }
    // the parent's pid was reused
    if let (Some(p), Some(c)) = (parent_start, child_start)
        && p > c
    {
        return false;
    }
    true
}

/// The parent of `pid` as the table has it: its row's `parent`, then that
/// pid's row for name and start (read from the process when the table did not).
/// None where either row is missing, as Get-Process throws there.
pub fn parent_of(pid: u32, table: &HashMap<u32, Proc>) -> Option<Parent> {
    let me = table.get(&pid)?;
    let up = table.get(&me.parent)?;
    Some(Parent {
        pid: up.pid,
        name: up.name.clone(),
        start: up.created.or_else(|| procs::start_of(up.pid)),
    })
}

/// What [stop] asks of one registry entry's process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lookup {
    /// no such process now: left out, as `Get-Process` finding none does
    pub gone: bool,
    pub child_start: Option<u64>,
    pub parent: Option<Parent>,
}

/// The real lookup, over the process table taken for the click.
pub fn lookup_in(e: &Entry, table: &HashMap<u32, Proc>) -> Lookup {
    let Some(me) = u32::try_from(e.pid).ok().and_then(|p| table.get(&p)) else {
        return Lookup {
            gone: true,
            child_start: None,
            parent: None,
        };
    };
    Lookup {
        gone: false,
        child_start: me.created.or_else(|| procs::start_of(me.pid)),
        parent: parent_of(me.pid, table),
    }
}

/// What the chat's old process is, as `OldProcess` says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Old {
    /// nothing holds the chat
    None,
    /// busy, waiting, or background work in flight: nothing ended
    Held,
    /// a terminal's claude holds it: nothing ended, no tab beside it
    Other,
    /// `judge_only`: a window's idle process, left running
    Live,
    /// every window's process of it ended (or left by itself)
    Ended,
    /// one could not be checked or ended: left running
    Kept,
}

impl Old {
    pub fn word(self) -> &'static str {
        match self {
            Old::None => "none",
            Old::Held => "held",
            Old::Other => "other",
            Old::Live => "live",
            Old::Ended => "ended",
            Old::Kept => "kept",
        }
    }
}

/// `[pscustomobject]@{ OldProcess; Stopped; HostPids; Terminal }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judged {
    pub old: Old,
    /// the Code.exe each window's process runs under, distinct, in order
    pub host_pids: Vec<i32>,
    /// the pids ended, or found gone by themselves
    pub stopped: Vec<i32>,
    /// a terminal's claude holds the chat
    pub terminal: bool,
}

/// What Stop-ChatIdleProcess is asked: its parameters.
pub struct StopAsk<'a> {
    pub sid: &'a str,
    pub transcript: Option<&'a Path>,
    /// `<claude home>/sessions` ([registry_dir](super::registry::registry_dir))
    pub registry_dir: &'a Path,
    pub judge_only: bool,
    pub grace_seconds: u32,
    pub host_pid: i32,
    /// `-StartedBefore`, parsed by the caller
    pub started_before: Option<Instant>,
}

/// Everything [stop] reaches outside itself.
pub struct StopSeams<'a> {
    /// a fresh table per call; None gives `Err`
    pub procs: &'a mut dyn FnMut() -> Option<Vec<Proc>>,
    /// `ChatParentSeam`; None is [lookup_in] over a fresh table
    pub lookup: Option<&'a dyn Fn(&Entry) -> Lookup>,
    /// `ChatqAliveSeam`, entry-level, handed to [is_session_alive]
    pub alive_seam: Option<&'a dyn Fn(&Entry) -> bool>,
    /// `Get-Process -Id`: is the pid in a fresh snapshot (an exited process
    /// whose handle another still holds must read as gone)
    pub alive: &'a dyn Fn(i32) -> bool,
    /// `$env:COMPUTERNAME`
    pub machine: &'a str,
    /// Read-ChatqSessionRegistry, fresh per call
    pub registry: &'a mut dyn FnMut(&Path) -> Vec<Entry>,
    /// `ChatGraceSleepSeam`, else a real 250 ms sleep
    pub sleep: &'a mut dyn FnMut(u32),
    /// `ChatStopSeam`: `ended`, `other` or anything
    pub stop: Option<&'a mut dyn FnMut(&Entry) -> String>,
    /// [kill_tree](super::procs::kill_tree)
    pub kill: &'a mut dyn FnMut(i32) -> bool,
    /// called just before each kill and each "left by itself": a caller
    /// that falls back to PowerShell does so only while it has not run
    pub before_end: &'a mut dyn FnMut(),
    /// Write-ChatqWatchLog, which never fails
    pub log: &'a mut dyn FnMut(&str),
    /// Add-ChatIdleEnded, per host, with that host's start
    pub note: &'a mut dyn FnMut(i32, Option<Instant>),
    /// `$script:ChatqIsWindows`
    pub is_windows: bool,
}

/// A fresh process table by pid; None is `Err`: a failed snapshot is never
/// "nothing runs".
fn fresh(procs: &mut dyn FnMut() -> Option<Vec<Proc>>) -> Result<HashMap<u32, Proc>, String> {
    procs()
        .map(|t| t.into_iter().map(|p| (p.pid, p)).collect())
        .ok_or_else(|| "the process table could not be read".to_string())
}

/// The lookup of one entry: the seam's, else the real one over a table taken
/// when first wanted (`table` is the pass's, kept for the next entry).
fn look(
    e: &Entry,
    seam: Option<&dyn Fn(&Entry) -> Lookup>,
    table: &mut Option<HashMap<u32, Proc>>,
    procs: &mut dyn FnMut() -> Option<Vec<Proc>>,
) -> Result<Lookup, String> {
    if let Some(l) = seam {
        return Ok(l(e));
    }
    if table.is_none() {
        *table = Some(fresh(procs)?);
    }
    Ok(lookup_in(e, table.as_ref().expect("just taken")))
}

/// Get-ChatqEntryStart as an instant, for `-StartedBefore`'s compare: None
/// is `[datetime]::MinValue`, which no cutoff is before. The wall time
/// [entry_start] gives is mapped back through the source it came from, so a
/// DST change that repeats the hour cannot shift the instant.
fn entry_instant(
    e: &Entry,
    cache: &mut Option<Option<Vec<Proc>>>,
    procs: &mut dyn FnMut() -> Option<Vec<Proc>>,
    zone: Zone,
) -> Option<Instant> {
    let wall = entry_start(e, cache, procs, zone);
    if wall == min_wall() {
        return None;
    }
    let from_at = e
        .started_at
        .as_ref()
        .and_then(|v| match v {
            Value::Number(n) => n.as_i64(),
            Value::String(t) => t.trim().parse().ok(),
            _ => None,
        })
        .and_then(DateTime::<Utc>::from_timestamp_millis);
    let from_proc = u32::try_from(e.pid)
        .ok()
        .and_then(|pid| cache.as_ref()?.as_ref()?.iter().find(|p| p.pid == pid))
        .and_then(|p| p.created)
        .and_then(instant_of_filetime);
    [from_at, from_proc]
        .into_iter()
        .flatten()
        .find(|t| zone.wall(*t) == wall)
        .or_else(|| Some(zone.instant_of(&wall)))
}

/// Get-ChatqStillThere over a fresh table.
fn there(
    ask: &StopAsk,
    s: &mut StopSeams,
    pids: &[i32],
    fl: Flavour,
    zone: Zone,
) -> Result<Vec<i32>, String> {
    if pids.iter().all(|&p| p == 0) {
        return Ok(Vec::new());
    }
    let map = fresh(&mut *s.procs)?;
    Ok(still_there(
        ask.registry_dir,
        ask.sid,
        pids,
        &map,
        zone,
        s.alive_seam,
        s.machine,
        fl,
    ))
}

/// The windows each stopped process was ended in, or left as its tab
/// closed, noted once each: a side bar there may still show the chat with
/// nothing under it, and a claude -p going into it then holds that window's
/// reload (Get-ChatHostWork).
fn note_hosts(stopped: &[i32], host_of: &HashMap<i32, Parent>, s: &mut StopSeams) {
    let mut noted: Vec<i32> = Vec::new();
    for pid in stopped {
        let Some(par) = host_of.get(pid) else {
            continue;
        };
        let host = par.pid as i32;
        if noted.contains(&host) {
            continue;
        }
        noted.push(host);
        (s.note)(host, par.start.and_then(instant_of_filetime));
    }
}

/// Stop-ChatIdleProcess, step for step (SPEC 4.3). `live` is the registry
/// already filtered to processes that are alive. `Err` where a process table
/// could not be read: nothing has been ended by then unless the error came
/// after a kill, which `before_end` has told the caller.
// Deferred: DEFERRED.md "Background shells and "safe to reload""
// Deferred: DEFERRED.md "A `claude -p` that is not chatq's"
// Deferred: DEFERRED.md "PowerShell's culture compares, approximated"
pub fn stop(
    live: &[Entry],
    ask: &StopAsk,
    s: &mut StopSeams,
    fl: Flavour,
    zone: Zone,
) -> Result<Judged, String> {
    let mut res = Judged {
        old: Old::None,
        host_pids: Vec::new(),
        stopped: Vec::new(),
        terminal: false,
    };
    // 1. a print-mode claude writing into the chat now
    if print_live(live, ask.sid) {
        res.old = Old::Held;
        return Ok(res);
    }
    // 2. off Windows no parent can be read, so a host pid says nothing
    let seam = s.lookup;
    let by_host = ask.host_pid != 0 && (seam.is_some() || s.is_windows);

    // 3. interactive only: an ended print-mode run of the same chat holds
    // nothing; with a cutoff, only what started before it (MinValue does);
    // with a host, only that window's
    let mut cache: Option<Option<Vec<Proc>>> = None;
    let mut table: Option<HashMap<u32, Proc>> = None;
    let mut mine: Vec<&Entry> = Vec::new();
    for e in live {
        if !ieq(&e.session_id, ask.sid) {
            continue;
        }
        if !(e.kind.is_empty() || ieq(&e.kind, "interactive")) {
            continue;
        }
        if let Some(before) = ask.started_before
            && let Some(at) = entry_instant(e, &mut cache, &mut *s.procs, zone)
            && at >= before
        {
            continue;
        }
        if by_host {
            let l = look(e, seam, &mut table, &mut *s.procs)?;
            if l.parent.map(|p| p.pid as i32) != Some(ask.host_pid) {
                continue;
            }
        }
        mine.push(e);
    }
    if mine.is_empty() {
        return Ok(res);
    }

    // 4. held: busy or waiting; else idle as Claude sees it, which a turn
    // that sent work to the background also is, while that work goes on
    let mut held = mine
        .iter()
        .any(|e| ieq(&e.status, "busy") || ieq(&e.status, "waiting"));
    if !held
        && let Some(t) = ask.transcript
        && let Some((_, mtime)) = file_time(t)
    {
        let wrote = wall_of(mtime, zone);
        for e in &mine {
            let since = entry_start(e, &mut cache, &mut *s.procs, zone);
            if wrote < since {
                continue;
            }
            if !background_tasks(t, since, true, fl, zone).is_empty() {
                held = true;
                break;
            }
        }
    }
    // 5. held, and about to be ended: said at once, whoever's it is
    if held && !ask.judge_only {
        res.old = Old::Held;
        return Ok(res);
    }

    // 6. whose each one is, parent first: a window's, or a terminal's
    let mut ours: Vec<&Entry> = Vec::new();
    let mut host_of: HashMap<i32, Parent> = HashMap::new();
    for e in &mine {
        let l = look(e, seam, &mut table, &mut *s.procs)?;
        if l.gone {
            // gone since the list was made
            continue;
        }
        // Deferred: DEFERRED.md "Ending a chat's process off Windows"
        if seam.is_none() && !s.is_windows {
            // nothing to ask for its parent here: the registry's word
            // alone, and never ended (kept, below)
            if !e.entrypoint.is_empty() && !ieq(&e.entrypoint, "claude-vscode") {
                res.terminal = true;
            } else {
                ours.push(e);
            }
            continue;
        }
        let owned = l
            .parent
            .as_ref()
            .is_some_and(|p| vscode_owned(&e.entrypoint, &p.name, p.start, l.child_start));
        let Some(p) = l.parent.filter(|_| owned) else {
            res.terminal = true;
            continue;
        };
        ours.push(e);
        let hp = p.pid as i32;
        if hp != 0 {
            if !res.host_pids.contains(&hp) {
                res.host_pids.push(hp);
            }
            host_of.insert(e.pid, p);
        }
    }
    // 7. host_pids is set, before every return below
    // 8. a terminal holds it: any refresh in VS Code would start a second writer
    if res.terminal {
        res.old = Old::Other;
        return Ok(res);
    }
    if held {
        res.old = Old::Held;
        return Ok(res);
    }
    if ours.is_empty() {
        return Ok(res);
    }
    if ask.judge_only {
        res.old = Old::Live;
        return Ok(res);
    }

    // 9. the grace: those with a registry file to tell by, given the time to
    // leave by themselves - counted in steps, so a test's seam stands in for
    // the clock
    let dir = ask.registry_dir;
    let mut had: Vec<i32> = Vec::new();
    if ask.grace_seconds > 0 {
        let wait: Vec<i32> = ours.iter().map(|e| e.pid).collect();
        had = there(ask, s, &wait, fl, zone)?;
        let mut ms = 0u64;
        while ms < u64::from(ask.grace_seconds) * 1000 {
            if there(ask, s, &had, fl, zone)?.is_empty() {
                break;
            }
            (s.sleep)(250);
            ms += 250;
        }
    }

    // 10. each one read again from its registry file, then ended at once:
    // the gap someone could start typing in is the time taskkill takes to
    // start. Every read is fresh at that moment.
    let mut kept = false;
    let short: String = ask.sid.chars().take(8).collect();
    for e in &ours {
        let pid = e.pid;
        let left = format!("show: idle chat process {pid} ({short}) left by itself");
        // 10.1
        if had.contains(&pid) && there(ask, s, &[pid], fl, zone)?.is_empty() {
            (s.before_end)();
            res.stopped.push(pid);
            (s.log)(&left);
            continue;
        }
        // 10.2
        let re = (s.registry)(dir).into_iter().find(|r| r.pid == pid);
        // 10.3 With a grace, a file gone with its process is one that left
        // as its tab closed - maybe before the grace's first look (`had`),
        // and so never waited for.
        if re.is_none() && ask.grace_seconds > 0 && !(s.alive)(pid) {
            (s.before_end)();
            res.stopped.push(pid);
            (s.log)(&left);
            continue;
        }
        // 10.4 no file to check it against, its process still there: not
        // ended on a guess
        let Some(re) = re else {
            kept = true;
            continue;
        };
        // 10.5 the pid is another chat's now: this one's process is gone
        if !re.session_id.is_empty() && !ieq(&re.session_id, ask.sid) {
            continue;
        }
        // 10.6
        if !ieq(&re.status, "idle") {
            res.old = Old::Held;
            note_hosts(&res.stopped, &host_of, s);
            return Ok(res);
        }
        // 10.7 tests: ended, other (not verified - kept) or gone
        if let Some(seam) = s.stop.as_mut() {
            match seam(&re).as_str() {
                "ended" => res.stopped.push(pid),
                "other" => kept = true,
                _ => {}
            }
            continue;
        }
        // 10.8
        if !(s.alive)(pid) {
            continue;
        }
        let map = fresh(&mut *s.procs)?;
        if !is_session_alive(&re, &map, zone, s.alive_seam, s.machine, fl) {
            continue;
        }
        let proc = u32::try_from(pid).ok().and_then(|p| map.get(&p));
        if !is_claude_process(proc, re.proc_start.as_ref()) {
            continue;
        }
        // 10.9
        // Deferred: DEFERRED.md "Ending a chat's process off Windows"
        if !s.is_windows {
            kept = true;
            continue;
        }
        // 10.10 taskkill's answer is not PowerShell's `ended` for a process
        // that is still there: a false `ended` would let a tab open beside
        // a live claude
        (s.before_end)();
        if (s.kill)(pid) || !(s.alive)(pid) {
            res.stopped.push(pid);
            (s.log)(&format!("show: ended idle chat process {pid} ({short})"));
        } else {
            kept = true;
            (s.log)(&format!(
                "show: could not end idle chat process {pid} ({short})"
            ));
        }
    }
    // 11.
    res.old = if kept {
        Old::Kept
    } else if res.stopped.is_empty() {
        Old::None
    } else {
        Old::Ended
    };
    note_hosts(&res.stopped, &host_of, s);
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn proc(pid: u32, parent: u32, name: &str, created: Option<u64>) -> Proc {
        Proc {
            pid,
            parent,
            name: name.into(),
            created,
        }
    }

    fn table_of(rows: Vec<Proc>) -> HashMap<u32, Proc> {
        rows.into_iter().map(|p| (p.pid, p)).collect()
    }

    fn entry(pid: i32) -> Entry {
        Entry {
            pid,
            ..Entry::default()
        }
    }

    // pids are odd: nothing real answers them, so start_of finds no process
    #[test]
    fn the_parent_is_the_rows_parent_by_name_and_start() {
        let t = table_of(vec![
            proc(11, 13, "claude", Some(200)),
            proc(13, 15, "Code", Some(100)),
        ]);
        assert_eq!(
            parent_of(11, &t),
            Some(Parent {
                pid: 13,
                name: "Code".into(),
                start: Some(100)
            })
        );
        // a parent the table does not list, a pid it does not list
        assert_eq!(parent_of(13, &t), None);
        assert_eq!(parent_of(99, &t), None);
    }

    #[test]
    fn a_parent_with_no_start_in_the_table_has_none_when_it_cannot_be_read() {
        let t = table_of(vec![
            proc(11, 13, "claude", None),
            proc(13, 15, "Code", None),
        ]);
        assert_eq!(parent_of(11, &t).map(|p| p.start), Some(None));
    }

    #[test]
    fn a_lookup_over_a_made_table() {
        let t = table_of(vec![
            proc(11, 13, "claude", Some(200)),
            proc(13, 15, "Code", Some(100)),
        ]);
        let l = lookup_in(&entry(11), &t);
        assert!(!l.gone);
        assert_eq!(l.child_start, Some(200));
        assert_eq!(l.parent.map(|p| p.pid), Some(13));
        // no row is no process
        assert!(lookup_in(&entry(17), &t).gone);
        assert!(lookup_in(&entry(-1), &t).gone);
    }

    #[test]
    fn the_words_of_every_outcome() {
        let words: Vec<&str> = [
            Old::None,
            Old::Held,
            Old::Other,
            Old::Live,
            Old::Ended,
            Old::Kept,
        ]
        .into_iter()
        .map(Old::word)
        .collect();
        assert_eq!(words, ["none", "held", "other", "live", "ended", "kept"]);
    }

    /// One call of [stop] with every seam recorded.
    struct Run<'a> {
        live: Vec<Entry>,
        judge_only: bool,
        host_pid: i32,
        started_before: Option<Instant>,
        lookup: Option<&'a dyn Fn(&Entry) -> Lookup>,
        kill_ok: bool,
        alive: &'a dyn Fn(i32) -> bool,
        windows: bool,
        table: Option<Vec<Proc>>,
    }

    struct Out {
        got: Result<Judged, String>,
        log: Vec<String>,
        killed: Vec<i32>,
        notes: Vec<(i32, Option<Instant>)>,
        before_end: u32,
    }

    fn idle(pid: i32, entrypoint: &str) -> Entry {
        Entry {
            pid,
            session_id: "s1234567890".into(),
            status: "idle".into(),
            entrypoint: entrypoint.into(),
            ..Entry::default()
        }
    }

    fn drive(r: Run) -> Out {
        let mut log = Vec::new();
        let mut killed = Vec::new();
        let mut notes = Vec::new();
        let before_end = Cell::new(0u32);
        let live = r.live.clone();
        let table = r.table.clone();
        let mut procs = move || table.clone();
        let mut registry = move |_: &Path| live.clone();
        let mut sleep = |_: u32| {};
        let mut kill = |p: i32| {
            killed.push(p);
            r.kill_ok
        };
        let mut before = || before_end.set(before_end.get() + 1);
        let mut logger = |l: &str| log.push(l.to_string());
        let mut note = |h: i32, st: Option<Instant>| notes.push((h, st));
        let every = |_: &Entry| true;
        let ask = StopAsk {
            sid: "S1234567890",
            transcript: None,
            registry_dir: Path::new("no-such-registry-for-stop"),
            judge_only: r.judge_only,
            grace_seconds: 0,
            host_pid: r.host_pid,
            started_before: r.started_before,
        };
        let mut seams = StopSeams {
            procs: &mut procs,
            lookup: r.lookup,
            alive_seam: Some(&every),
            alive: r.alive,
            machine: "BOX",
            registry: &mut registry,
            sleep: &mut sleep,
            stop: None,
            kill: &mut kill,
            before_end: &mut before,
            log: &mut logger,
            note: &mut note,
            is_windows: r.windows,
        };
        let got = stop(&r.live, &ask, &mut seams, Flavour::Desktop, Zone::Local);
        Out {
            got,
            log,
            killed,
            notes,
            before_end: before_end.get(),
        }
    }

    fn window_lookup(_: &Entry) -> Lookup {
        Lookup {
            gone: false,
            child_start: Some(200),
            parent: Some(Parent {
                pid: 13,
                name: "Code".into(),
                start: Some(100),
            }),
        }
    }

    fn claude_table() -> Option<Vec<Proc>> {
        Some(vec![proc(11, 13, "claude", Some(200))])
    }

    fn run_window(kill_ok: bool, alive: &dyn Fn(i32) -> bool) -> Out {
        drive(Run {
            live: vec![idle(11, "claude-vscode")],
            judge_only: false,
            host_pid: 0,
            started_before: None,
            lookup: Some(&window_lookup),
            kill_ok,
            alive,
            windows: true,
            table: claude_table(),
        })
    }

    #[test]
    fn a_kill_that_failed_on_a_live_process_is_kept_and_says_so() {
        let o = run_window(false, &|_| true);
        let j = o.got.expect("judged");
        assert_eq!(j.old, Old::Kept);
        assert!(j.stopped.is_empty());
        assert_eq!(o.killed, [11]);
        assert_eq!(o.before_end, 1);
        assert_eq!(
            o.log,
            ["show: could not end idle chat process 11 (S1234567)"]
        );
        assert!(o.notes.is_empty());
    }

    #[test]
    fn a_kill_that_failed_on_a_process_that_left_is_ended() {
        // alive at the check, gone by the time taskkill's answer is read
        let calls = Cell::new(0);
        let alive = |_: i32| {
            calls.set(calls.get() + 1);
            calls.get() == 1
        };
        let o = run_window(false, &alive);
        let j = o.got.expect("judged");
        assert_eq!(j.old, Old::Ended);
        assert_eq!(j.stopped, [11]);
        assert_eq!(j.host_pids, [13]);
        assert_eq!(o.log, ["show: ended idle chat process 11 (S1234567)"]);
        // the window it was in, with that window's start
        assert_eq!(o.notes.len(), 1);
        assert_eq!(o.notes[0].0, 13);
        assert!(o.notes[0].1.is_some());
    }

    #[test]
    fn a_kill_that_worked_is_ended() {
        let o = run_window(true, &|_| true);
        assert_eq!(o.got.expect("judged").old, Old::Ended);
        assert_eq!(o.log, ["show: ended idle chat process 11 (S1234567)"]);
    }

    #[test]
    fn a_table_that_cannot_be_read_is_an_error_with_nothing_done() {
        let o = drive(Run {
            live: vec![idle(11, "claude-vscode")],
            judge_only: false,
            host_pid: 0,
            started_before: None,
            lookup: None,
            kill_ok: true,
            alive: &|_| true,
            windows: true,
            table: None,
        });
        assert!(o.got.is_err());
        assert!(o.log.is_empty());
        assert!(o.killed.is_empty());
        assert_eq!(o.before_end, 0);
        assert!(o.notes.is_empty());
    }

    #[test]
    fn a_real_lookup_that_finds_no_process_leaves_it_out() {
        // pid 11 is not in the table: neither terminal nor ours
        let o = drive(Run {
            live: vec![idle(11, "claude-vscode")],
            judge_only: false,
            host_pid: 0,
            started_before: None,
            lookup: None,
            kill_ok: true,
            alive: &|_| true,
            windows: true,
            table: Some(vec![proc(17, 13, "claude", Some(200))]),
        });
        let j = o.got.expect("judged");
        assert_eq!(j.old, Old::None);
        assert!(!j.terminal);
        assert!(j.host_pids.is_empty());
        assert!(o.log.is_empty());
    }

    #[test]
    fn off_windows_the_entrypoint_decides_and_nothing_is_ended() {
        let rows = || Some(vec![proc(11, 13, "claude", Some(200))]);
        let off = |entrypoint: &str, judge_only: bool| {
            drive(Run {
                live: vec![idle(11, entrypoint)],
                judge_only,
                host_pid: 0,
                started_before: None,
                lookup: None,
                kill_ok: true,
                alive: &|_| true,
                windows: false,
                table: rows(),
            })
        };
        // a window's, or no entrypoint: ours, with no host, and kept
        for ep in ["claude-vscode", ""] {
            let o = off(ep, false);
            let j = o.got.expect("judged");
            assert_eq!(j.old, Old::Kept, "{ep:?}");
            assert!(j.host_pids.is_empty());
            assert!(o.killed.is_empty());
            assert!(o.log.is_empty());
            assert_eq!(off(ep, true).got.expect("judged").old, Old::Live);
        }
        // a terminal's
        let j = off("cli", false).got.expect("judged");
        assert_eq!(j.old, Old::Other);
        assert!(j.terminal);
    }

    #[test]
    fn off_windows_a_host_pid_is_ignored_without_a_lookup_seam() {
        let run = |windows: bool| {
            drive(Run {
                live: vec![idle(11, "claude-vscode")],
                judge_only: true,
                host_pid: 99,
                started_before: None,
                lookup: None,
                kill_ok: true,
                alive: &|_| true,
                windows,
                table: Some(vec![
                    proc(11, 13, "claude", Some(200)),
                    proc(13, 15, "Code", Some(100)),
                ]),
            })
            .got
            .expect("judged")
        };
        // off Windows the entry is not filtered by a host it cannot read
        assert_eq!(run(false).old, Old::Live);
        // on Windows it is, and window 13 is not window 99
        assert_eq!(run(true).old, Old::None);
    }

    #[test]
    fn a_window_process_judges_live_and_names_its_host() {
        let o = drive(Run {
            live: vec![idle(11, "claude-vscode")],
            judge_only: true,
            host_pid: 13,
            started_before: None,
            lookup: Some(&window_lookup),
            kill_ok: true,
            alive: &|_| true,
            windows: false,
            table: claude_table(),
        });
        let j = o.got.expect("judged");
        assert_eq!(j.old, Old::Live);
        assert_eq!(j.host_pids, [13]);
        assert!(o.killed.is_empty());
    }

    #[test]
    fn a_cutoff_leaves_out_what_started_after_it_and_lets_an_unknown_start_pass() {
        let at = |ms: i64| DateTime::<Utc>::from_timestamp_millis(ms).expect("an instant");
        let run = |started_at: Option<i64>, cutoff: Instant| {
            let mut e = idle(11, "claude-vscode");
            e.started_at = started_at.map(Value::from);
            drive(Run {
                live: vec![e],
                judge_only: true,
                host_pid: 0,
                started_before: Some(cutoff),
                lookup: Some(&window_lookup),
                kill_ok: true,
                alive: &|_| true,
                windows: true,
                table: Some(vec![]),
            })
            .got
            .expect("judged")
            .old
        };
        // started before the cutoff, at it, after it
        assert_eq!(run(Some(1_000), at(2_000)), Old::Live);
        assert_eq!(run(Some(2_000), at(2_000)), Old::None);
        assert_eq!(run(Some(3_000), at(2_000)), Old::None);
        // no startedAt and no process: MinValue, which passes
        assert_eq!(run(None, at(2_000)), Old::Live);
    }

    #[test]
    fn a_busy_or_print_mode_chat_is_held_and_a_held_one_is_not_ended() {
        let mut busy = idle(11, "claude-vscode");
        busy.status = "BUSY".into();
        let o = drive(Run {
            live: vec![busy.clone()],
            judge_only: false,
            host_pid: 0,
            started_before: None,
            lookup: Some(&window_lookup),
            kill_ok: true,
            alive: &|_| true,
            windows: true,
            table: claude_table(),
        });
        assert_eq!(o.got.expect("judged").old, Old::Held);
        assert!(o.killed.is_empty());
        // judging only still says whose it is
        let o = drive(Run {
            live: vec![busy],
            judge_only: true,
            host_pid: 0,
            started_before: None,
            lookup: Some(&window_lookup),
            kill_ok: true,
            alive: &|_| true,
            windows: true,
            table: claude_table(),
        });
        let j = o.got.expect("judged");
        assert_eq!(j.old, Old::Held);
        assert_eq!(j.host_pids, [13]);
    }
}
