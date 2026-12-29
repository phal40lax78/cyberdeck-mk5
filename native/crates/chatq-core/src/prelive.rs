//! What the pre-run decides of the live chats: each a check of a run's start
//! that reads a signal file, the registry's entries or a transcript, and
//! answers a plain value. They sit under `RunLive` in chatqd, which gives them
//! the files, the registry, the process table and the config; `runpre::plan`
//! calls those methods.
//!
//! - [show_hold]: until when a window may still be showing the chat fresh.
//! - [auto_hold] and [auto_terminal]: auto-continue's wait for a panel and its
//!   leaving a terminal's chat alone.
//! - [live_action] over [live_background]: run, defer, stop or warn.
//! - [shell_child_count] over a process table.
//!
//! The idle chat's judgement (judge only) and its stop are `live::stop`
//! through `RunLive::stop_idle`; the background reads are
//! `live::background`'s. Whether a chat moved on and the behind-an-ask mark
//! are no pre-run call: the phone's, in [movedon](crate::movedon) and
//! [phonejob](crate::phonejob).
//! Vector: native/vectors/run-live.json.

use crate::json::{get, ieq, to_ps_string, truthy};
use crate::live::background::{
    BackgroundCache, SDK_ENTRYPOINTS, Start, TaskKind, entry_start, read_open, select_open,
    session_dir,
};
use crate::live::types::{CiMap, Entry, Proc};
use crate::time::{Flavour, Instant, Zone, date_of_in};
use chrono::{Duration, NaiveDateTime};
use regex::Regex;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// How long a window may still be showing a
/// chat fresh after the request that said so.
pub const SHOW_HOLD_SECONDS: i64 = 30;
/// Past the reset, for the panel's own
/// auto-continue to go first.
pub const AUTO_HOLD_MINUTES: i64 = 5;
/// How long a queued run waits on a
/// background shell alone before it goes in beside it.
pub const SHELL_WAIT_MINUTES: i64 = 20;

// ---------------------------------------------------------------- show hold

/// Until when a window may still be showing `sid` fresh,
/// or None. `requests` are the requests of data/reload-request and then of
/// data/open-request (oldest first), `run_states` are the
/// run-states of every job (`runstate::read_all`, not
/// one job's). Every `ran` or `open` request of the chat, and each `ended`
/// run-state that carries a handover id for it, holds `hold_seconds` from its
/// `at`; the latest end still ahead of `now` is the answer. `hold_seconds` of 0 or less, or no chat, is none.
pub fn show_hold(
    sid: &str,
    now: Instant,
    hold_seconds: i64,
    requests: &[Value],
    run_states: &[Value],
    fl: Flavour,
    zone: Zone,
) -> Option<Instant> {
    if sid.is_empty() || hold_seconds <= 0 {
        return None;
    }
    let mut held: Vec<&Value> = requests
        .iter()
        .filter(|r| {
            let kind = to_ps_string(get(Some(r), "kind"));
            ieq(&kind, "ran") || ieq(&kind, "open")
        })
        .collect();
    held.extend(run_states.iter().filter(|rs| {
        ieq(&to_ps_string(get(Some(rs), "phase")), "ended") && truthy(get(Some(rs), "handoverId"))
    }));
    let mut until: Option<Instant> = None;
    for r in held {
        if !ieq(&to_ps_string(get(Some(r), "sessionId")), sid) {
            continue;
        }
        let Some(at) = date_of_in(get(Some(r), "at"), fl, zone) else {
            continue;
        };
        let end = at + Duration::seconds(hold_seconds);
        if end > now && until.is_none_or(|u| end > u) {
            until = Some(end);
        }
    }
    until
}

// ---------------------------------------------------------------- auto-continue

/// `^[0-9A-Za-z-]+_[0-9A-Za-z-]+$` as .NET reads `$`: at the end or before a
/// final line feed.
static MARKER_KEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9A-Za-z-]+_[0-9A-Za-z-]+\n?$").expect("marker key regex"));

/// The marker of the cut-off an auto job was queued
/// for, in `auto_dir` (data/auto), or None where the key makes no file name.
pub fn auto_marker_path(auto_dir: &Path, job: &Value) -> Option<PathBuf> {
    let key = format!(
        "{}_{}",
        to_ps_string(get(Some(job), "sessionId")),
        to_ps_string(get(Some(job), "cutUuid"))
    );
    MARKER_KEY
        .is_match(&key)
        .then(|| auto_dir.join(format!("{key}.json")))
}

/// Until when a continue waits for a chat open in a
/// VS Code panel: `base` (the reset, else now) and 5 minutes, once a
/// `claude-vscode` interactive entry of the chat holds it; None when none
/// does, or that time has passed.
pub fn auto_hold_until(sid: &str, base: Instant, live: &[Entry], now: Instant) -> Option<Instant> {
    let panel = live.iter().any(|e| {
        ieq(&e.session_id, sid)
            && ieq(&e.entrypoint, "claude-vscode")
            && (e.kind.is_empty() || ieq(&e.kind, "interactive"))
    });
    if !panel {
        return None;
    }
    let until = base + Duration::minutes(AUTO_HOLD_MINUTES);
    (until > now).then_some(until)
}

/// The VS Code hold for an auto job as the watcher
/// reaches it: the chat live in a panel, and the reset - from its marker
/// (`marker`: [auto_marker_path]'s file, as read) - plus 5
/// minutes still ahead; for a 529's, the cut-off plus 5 minutes. None
/// otherwise, and for any other job.
pub fn auto_hold(
    job: &Value,
    marker: Option<&Value>,
    live: &[Entry],
    now: Instant,
    fl: Flavour,
    zone: Zone,
) -> Option<Instant> {
    if !truthy(get(Some(job), "auto")) || !truthy(get(Some(job), "sessionId")) {
        return None;
    }
    let field = if marker.is_some_and(|m| ieq(&to_ps_string(get(Some(m), "why")), "overloaded")) {
        "cutAt"
    } else {
        "resetsAt"
    };
    let reset = date_of_in(get(marker, field), fl, zone)?;
    auto_hold_until(&to_ps_string(get(Some(job), "sessionId")), reset, live, now)
}

/// Is an auto job's chat held, as it is about to run,
/// by a process that is not a VS Code panel's:
/// a terminal's claude, a background session, claude -p.
pub fn auto_terminal(job: &Value, live: &[Entry]) -> bool {
    if !truthy(get(Some(job), "auto")) {
        return false;
    }
    let sid = to_ps_string(get(Some(job), "sessionId"));
    live.iter().any(|e| {
        ieq(&e.session_id, &sid)
            && !((e.kind.is_empty() || ieq(&e.kind, "interactive"))
                && ieq(&e.entrypoint, "claude-vscode"))
    })
}

// ---------------------------------------------------------------- the live action

static SHELL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(bash|sh|zsh|dash|fish)(\.exe)?$").expect("shell regex"));

/// The shell count over a process table's rows: how many shells run straight
/// under these chat processes. None where
/// it cannot be told: no pid asked, or off Windows (`is_windows`), where a
/// shell holds nothing. The overlay keeps the table for 3 seconds, one for
/// every chat of a pass; here the caller reads it as often as it asks.
pub fn shell_child_count(table: &[Proc], pids: &[i32], is_windows: bool) -> Option<i32> {
    let want: Vec<u32> = pids
        .iter()
        .filter_map(|&p| u32::try_from(p).ok().filter(|&p| p > 0))
        .collect();
    if want.is_empty() || !is_windows {
        return None;
    }
    let n = table
        .iter()
        .filter(|p| want.contains(&p.parent) && SHELL.is_match(&p.name))
        .count();
    i32::try_from(n).ok()
}

/// What [live_background] and [live_action] reach of the machine: the
/// process table, a stand-in for the shell count, and the
/// reading of the transcript's start lines.
pub struct World<'a> {
    pub fl: Flavour,
    pub zone: Zone,
    /// The process table, None where it cannot be read
    pub table: &'a dyn Fn() -> Option<Vec<Proc>>,
    /// A stand-in: how many shells are under a pid, or None
    pub shell_child: Option<&'a dyn Fn(i32) -> Option<i32>>,
    /// is this Windows
    pub is_windows: bool,
}

impl World<'_> {
    /// The shell count of `pids`.
    pub fn shells_under(&self, pids: &[i32]) -> Option<i32> {
        let want: Vec<i32> = pids.iter().copied().filter(|&p| p > 0).collect();
        if want.is_empty() {
            return None;
        }
        if let Some(seam) = self.shell_child {
            let mut n = 0i32;
            for &p in &want {
                n = n.wrapping_add(seam(p)?);
            }
            return Some(n);
        }
        if !self.is_windows {
            return None;
        }
        shell_child_count(&(self.table)()?, &want, true)
    }
}

/// What a chat's live interactive processes started and still have out.
#[derive(Clone, Debug, PartialEq)]
pub struct Background {
    /// workflows, agents and other tasks, in the order they were found
    pub work: Vec<Start>,
    /// background shells, as many of the newest as run under the process
    pub shells: Vec<Start>,
}

/// What the chat's live interactive processes
/// (`live`, its own entries, none busy) started since each process started and
/// still have out, or None for none. None a print-mode run made: SDK entries
/// are left out. Shells as many of the newest as run under that process
/// ([shell_child_count]), and none where that cannot be told.
pub fn live_background(
    transcript: &Path,
    live: &[Entry],
    world: &World,
    wrote: impl FnOnce(&Path) -> Option<NaiveDateTime>,
) -> Option<Background> {
    if transcript.as_os_str().is_empty() {
        return None;
    }
    let wrote = wrote(transcript)?;
    let mine: Vec<&Entry> = live
        .iter()
        .filter(|e| {
            (e.kind.is_empty() || ieq(&e.kind, "interactive"))
                && !SDK_ENTRYPOINTS.contains(&e.entrypoint.as_str())
        })
        .collect();
    if mine.is_empty() {
        return None;
    }
    let dir = session_dir(transcript);
    let mut open: Option<Option<CiMap<Start>>> = None;
    let mut work: Vec<Start> = Vec::new();
    let mut shells: Vec<Start> = Vec::new();
    let mut seen: CiMap<()> = CiMap::new();
    let mut procs: Option<Option<Vec<Proc>>> = None;
    let mut cache = BackgroundCache::default();
    for e in mine {
        let since = entry_start(e, &mut procs, &mut || (world.table)(), world.zone);
        // untouched since this process started: it has started nothing
        if wrote < since {
            continue;
        }
        let o = open.get_or_insert_with(|| read_open(transcript, world.fl, world.zone));
        let Some(open) = o.as_ref().filter(|o| !o.is_empty()) else {
            break;
        };
        let got = select_open(open, since, true, true, Some(&dir), &mut cache, world.zone);
        let mut sh: Vec<Start> = got
            .iter()
            .filter(|t| t.kind == TaskKind::Shell)
            .cloned()
            .collect();
        if !sh.is_empty() {
            sh = match world.shells_under(&[e.pid]) {
                None => Vec::new(),
                Some(n) if (n.max(0) as usize) < sh.len() => {
                    sh.split_off(sh.len() - n.max(0) as usize)
                }
                Some(_) => sh,
            };
        }
        for t in got.into_iter().filter(|t| t.kind != TaskKind::Shell) {
            if seen.insert(&t.id, ()).is_none() {
                work.push(t);
            }
        }
        for t in sh {
            if seen.insert(&t.id, ()).is_none() {
                shells.push(t);
            }
        }
    }
    if work.is_empty() && shells.is_empty() {
        return None;
    }
    Some(Background { work, shells })
}

/// What [live_action] says to do with a chat that may be live.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// nothing holds the chat - the next click on it loads the run from disk
    Run,
    /// busy or waiting, or background work its window's process started is
    /// still out
    Defer,
    /// idle: end that process first, so the next click has to re-load
    Stop,
    /// idle: run anyway and say to reload the window before typing there
    Warn,
}

impl Act {
    pub fn as_str(self) -> &'static str {
        match self {
            Act::Run => "run",
            Act::Defer => "defer",
            Act::Stop => "stop",
            Act::Warn => "warn",
        }
    }
}

/// [live_action]'s answer: `@{ Action; Live; Why; Since; Note; ShellOnly;
/// Beside }`.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveAction {
    pub action: Act,
    /// the chat's own live entries (`Live`; none for `Run`)
    pub live: Vec<Entry>,
    /// `Why 'background'`, with what is out
    pub background: Option<Waits>,
    /// `Beside 'background'`: past the shells' 20 minutes, or at once for a
    /// prompt from the phone, the idle action comes back and the run goes in beside the chat with no handover
    pub beside: bool,
}

/// What a background wait is for, as the job's deferral says it.
#[derive(Clone, Debug, PartialEq)]
pub struct Waits {
    /// when the oldest of it started, else now
    pub since: Instant,
    /// what it is, where known
    pub note: Option<String>,
    /// no workflow or agent, a shell alone: never counts towards giving up
    pub shell_only: bool,
}

fn plain(action: Act) -> LiveAction {
    LiveAction {
        action,
        live: Vec::new(),
        background: None,
        beside: false,
    }
}

/// A job whose prompt was sent from the phone: its `rule` says so.
pub fn from_phone(job: &Value) -> bool {
    ieq(&to_ps_string(get(Some(job), "rule")), "phone")
}

/// What to do with a chat that may be live. `cfg` is config.json (`liveIdle`:
/// `stop` or `warn`, `warn` for anything else), `wrote` the transcript's write
/// time as local wall time where it is a file.
///
/// An agent or a workflow holds the chat for as long as it runs, as a busy
/// chat does. A background shell only while the process still has shells
/// under it, and 20 minutes from its start at most: a dev server never ends.
/// A prompt sent from the phone ([from_phone]) does not wait for one at all.
pub fn live_action(
    job: &Value,
    live: &[Entry],
    now: Instant,
    cfg: &Value,
    world: &World,
    wrote: impl FnOnce(&Path) -> Option<NaiveDateTime>,
) -> LiveAction {
    if !ieq(&to_ps_string(get(Some(job), "provider")), "claude") {
        return plain(Act::Run);
    }
    let sid = get(Some(job), "sessionId").filter(|v| !v.is_null());
    let hit: Vec<Entry> = match sid {
        Some(s) => {
            let s = to_ps_string(Some(s));
            live.iter()
                .filter(|e| ieq(&e.session_id, &s))
                .cloned()
                .collect()
        }
        None => Vec::new(),
    };
    if hit.is_empty() {
        return plain(Act::Run);
    }
    if hit
        .iter()
        .any(|e| ieq(&e.status, "busy") || ieq(&e.status, "waiting"))
    {
        return LiveAction {
            live: hit,
            ..plain(Act::Defer)
        };
    }
    let idle = match get(Some(cfg), "liveIdle") {
        Some(Value::String(s)) if ieq(s, "stop") => Act::Stop,
        _ => Act::Warn,
    };
    let path = to_ps_string(get(Some(job), "path"));
    let bg = live_background(Path::new(&path), &hit, world, wrote);
    let Some(bg) = bg else {
        return LiveAction {
            live: hit,
            ..plain(idle)
        };
    };
    let held: Vec<&Start> = bg.work.iter().chain(bg.shells.iter()).collect();
    let mut first: Option<&Start> = None;
    for t in &held {
        if let Some(at) = t.at
            && first.is_none_or(|f| f.at.is_some_and(|fa| at < fa))
        {
            first = Some(t);
        }
    }
    let first = first.unwrap_or(held[0]);
    let since = first.at.unwrap_or(now);
    let note = first.note.clone().filter(|n| !n.is_empty()).or_else(|| {
        held.iter()
            .find_map(|t| t.note.clone().filter(|n| !n.is_empty()))
    });
    let shell_only = bg.work.is_empty();
    let mut out = LiveAction {
        action: Act::Defer,
        live: hit,
        background: Some(Waits {
            since,
            note,
            shell_only,
        }),
        beside: false,
    };
    if shell_only && (from_phone(job) || now >= since + Duration::minutes(SHELL_WAIT_MINUTES)) {
        out.action = idle;
        out.beside = true;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn proc(pid: u32, parent: u32, name: &str) -> Proc {
        Proc {
            pid,
            parent,
            name: name.into(),
            created: None,
        }
    }

    #[test]
    fn the_marker_key_is_two_names_with_one_underscore() {
        let dir = Path::new("auto");
        let path =
            |s: &str, c: &str| auto_marker_path(dir, &json!({ "sessionId": s, "cutUuid": c }));
        assert_eq!(path("a-1", "b-2"), Some(dir.join("a-1_b-2.json")));
        assert_eq!(path("a_1", "b"), None, "a second underscore");
        assert_eq!(path("a", ""), None, "no cut");
        assert_eq!(path("a", "b c"), None, "a space");
        // .NET's `$` also ends the key before a final line feed
        assert!(path("a", "b\n").is_some());
        assert_eq!(path("a", "b\n\n"), None);
        assert_eq!(
            auto_marker_path(dir, &json!({ "sessionId": "a" })),
            None,
            "a job with no cutUuid"
        );
    }

    #[test]
    fn only_a_shell_straight_under_the_pid_is_counted() {
        let table = [
            proc(10, 1, "claude"),
            proc(20, 10, "bash"),
            proc(21, 10, "Sh"),
            proc(22, 10, "conhost"),
            proc(23, 20, "bash"),
            proc(24, 11, "zsh"),
        ];
        assert_eq!(shell_child_count(&table, &[10], true), Some(2));
        assert_eq!(shell_child_count(&table, &[10, 11], true), Some(3));
        assert_eq!(shell_child_count(&table, &[10, 0, -4], true), Some(2));
        assert_eq!(shell_child_count(&table, &[0], true), None);
        assert_eq!(shell_child_count(&table, &[], true), None);
        assert_eq!(shell_child_count(&table, &[10], false), None, "off Windows");
    }

    #[test]
    fn a_panel_holds_a_continue_until_its_reset_and_5_minutes_has_passed() {
        let at = |s: &str| {
            chrono::DateTime::parse_from_rfc3339(s)
                .unwrap()
                .with_timezone(&chrono::Utc)
        };
        let panel = Entry {
            session_id: "S".into(),
            entrypoint: "claude-vscode".into(),
            ..Entry::default()
        };
        let reset = at("2026-10-15T03:00:00Z");
        assert_eq!(
            auto_hold_until(
                "s",
                reset,
                std::slice::from_ref(&panel),
                at("2026-10-15T03:04:59Z")
            ),
            Some(at("2026-10-15T03:05:00Z"))
        );
        assert_eq!(
            auto_hold_until(
                "s",
                reset,
                std::slice::from_ref(&panel),
                at("2026-10-15T03:05:00Z")
            ),
            None
        );
        assert_eq!(
            auto_hold_until("s", reset, &[], at("2026-10-15T03:00:00Z")),
            None
        );
    }

    #[test]
    fn a_529s_panel_hold_runs_from_the_cut_off_not_a_reset() {
        let at = |s: &str| {
            chrono::DateTime::parse_from_rfc3339(s)
                .unwrap()
                .with_timezone(&chrono::Utc)
        };
        let panel = Entry {
            session_id: "S".into(),
            entrypoint: "claude-vscode".into(),
            ..Entry::default()
        };
        let job = serde_json::json!({"auto": true, "sessionId": "s"});
        let marker = serde_json::json!({"why": "overloaded", "cutAt": "2026-10-15T03:00:00Z",
            "resetsAt": "2026-10-15T08:00:00Z"});
        let got = auto_hold(
            &job,
            Some(&marker),
            std::slice::from_ref(&panel),
            at("2026-10-15T03:01:00Z"),
            Flavour::Core,
            Zone::Local,
        );
        assert_eq!(got, Some(at("2026-10-15T03:05:00Z")));
    }
}
