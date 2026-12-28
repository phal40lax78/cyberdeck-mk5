//! Background work an idle chat still has out: ports
//! [Update-ChatOverlayBackground](src/overlay-data.ps1), [Update-ChatBackgroundScan](src/chatrm.ps1)
//! and [Get-ChatShellChildCount](src/overlay-data.ps1). The rest of
//! what this file held ([Step-ChatBackgroundLine](src/chatrm.ps1),
//! [Select-ChatBackgroundOpen](src/chatrm.ps1), [Test-ChatAgentDone](src/chatrm.ps1),
//! [Read-ChatLastWord](src/chatrm.ps1), [Test-ChatPrintLive](src/chatrm.ps1),
//! [Get-ChatSessionDir](src/chatrm.ps1), [Get-ChatqEntryStart](src/live-chats.ps1))
//! moved to [chatq_core::live::background], so chatqd can use it; each is
//! re-exported here at its old path, and [step_line] and [entry_start] keep
//! their old signatures as wrappers.
//! The row's words for it are [crate::words::background_words].
//! Vector: native/vectors/overlay-background.json.
//!
//! Every time compared here is a local wall-clock time, as PowerShell's
//! DateTimes are: a start's At, a process start, a file's LastWriteTime.
//! Starts are held as instants and compared through [Zone::wall].

use crate::daemons::{Daemon, Foreground};
use crate::types::{BgInfo, CiMap, CiSet, Entry, Env, Pass, Proc, Seams, TextState};
use chatq_core::fsx::list_dir;
use chatq_core::json::ieq;
pub use chatq_core::live::background::{
    BackgroundCache, SDK_ENTRYPOINTS, ScanState, Start, TaskKind, agent_done, instant_of_filetime,
    last_word, min_wall, print_live, select_open, session_dir,
};
use chatq_core::live::background::{file_time, read_text_at, wall_of};
use chatq_core::time::{Instant, Zone, date_of_in};
use chrono::{Duration, NaiveDateTime};
use regex::Regex;
use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

/// `$script:ChatBackgroundWords`: what a line needs for
/// [step_line] to have anything to do with it.
const WORDS: [&[u8]; 6] = [
    b"\"async_launched\"",
    b"\"resumedAgentId\"",
    b"\"backgroundTaskId\"",
    b"\"timeoutMs\"",
    b"\"task_type\"",
    b"<task-id>",
];
/// What a line of an agent's transcript needs for [step_agent] to have
/// anything to do with it: its two ways of saying a command went to the
/// background, a stop of one, and a notice. None longer than [WORDS]' longest
/// ([KEEP]).
const AGENT_WORDS: [&[u8]; 4] = [
    b"in background with",
    b"to the background",
    b"stopped task",
    b"<task-id>",
];
/// the longest word less one: what a piece keeps for a word its end cuts
const KEEP: usize = 17;
/// a piece: 40 KB, off the large object heap in .NET
const PIECE: u64 = 40 * 1024;
/// Update-ChatBackgroundScan's default -MaxBytes
const SCAN_MAX: u64 = 8 * 1024 * 1024;
/// `$script:ChatShellChildTtlSeconds`
const SHELL_TTL_SECONDS: i64 = 3;
/// How old an agent's command is before a count of no shells at all forgets it:
/// well past [SHELL_TTL_SECONDS], so the list was taken after it started
const RAN_SETTLED_SECONDS: i64 = 10;

static SHELL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(bash|sh|zsh|dash|fish)(\.exe)?$").expect("shell regex"));

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Step-ChatBackgroundLine: one line applied to `open`.
pub fn step_line(open: &mut CiMap<Start>, line: &str, env: &Env) {
    chatq_core::live::background::step_line(open, line, env.fl, env.zone);
}

/// [step_line] over a scan's state, its `cut` with it.
fn step_state(st: &mut ScanState, line: &str, env: &Env) {
    chatq_core::live::background::step_line_cut(&mut st.open, line, st.cut, env.fl, env.zone);
    note_ended(&mut st.ended, line);
}

fn is_id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// The ids a line's notices name, kept whether or not their start is read yet.
/// One only quoted counts too: that hides a command, as before this was read,
/// and never holds a row on.
fn note_ended(ended: &mut CiSet, line: &str) {
    for part in line.split("<task-id>").skip(1) {
        if let Some((id, _)) = part.split_once("</task-id>")
            && !id.is_empty()
            && id.chars().all(is_id_char)
        {
            ended.insert(id, ());
        }
    }
}

/// The id of a command a tool result says went to the background: the result's
/// own first words, so that the same words quoted inside other output (a log
/// read back, a search) start nothing.
pub(crate) fn command_id(result: &str) -> Option<&str> {
    let begun = [
        "Command running in background with ID: ",
        // past its own timeout, or past the longest a foreground one may run
        "Command was moved to the background (ID: ",
    ];
    let rest = if let Some(r) = begun.iter().find_map(|b| result.strip_prefix(b)) {
        r
    } else if result.starts_with("Command did not complete within its ") {
        result
            .split_once("timeout and was moved to the background (ID: ")?
            .1
    } else {
        return None;
    };
    let end = rest.find(|c| !is_id_char(c))?;
    (end > 0).then(|| &rest[..end])
}

/// The id of a task a tool result says TaskStop stopped. No notice follows such
/// a stop in either transcript (78 of 78 real ones, 2026-12-24).
fn stopped_id(result: &str) -> Option<String> {
    if !result.starts_with(r#"{"message":"Successfully stopped task"#) {
        return None;
    }
    let o: Value = serde_json::from_str(result).ok()?;
    Some(o["task_id"].as_str()?.to_string())
}

/// One line of an agent's transcript. A command it started is a plain
/// `tool_result` there, with no `toolUseResult` to go by.
fn step_agent(st: &mut ScanState, line: &str, env: &Env) {
    note_ended(&mut st.ended, line);
    let Ok(o) = serde_json::from_str::<Value>(line.trim_start_matches('\u{feff}')) else {
        return;
    };
    let Some(content) = o["message"]["content"].as_array() else {
        return;
    };
    if o["type"] != "user" {
        return;
    }
    for c in content {
        if c["type"] != "tool_result" || c["is_error"] == true {
            continue;
        }
        let text = c["content"]
            .as_str()
            .or_else(|| c["content"][0]["text"].as_str());
        if let Some(id) = text.and_then(stopped_id) {
            st.ended.insert(id, ());
        }
        let Some(id) = text.and_then(command_id) else {
            continue;
        };
        let start = Start {
            id: id.to_string(),
            at: date_of_in(o.get("timestamp"), env.fl, env.zone),
            print: o["entrypoint"] == "sdk-cli",
            kind: TaskKind::Shell,
            run: None,
            note: None,
        };
        st.ran.insert(id, start);
    }
}

/// The commands a chat's agents started: the main transcript has no record of
/// such a start, only of its end. Reads what each agent transcript under `dir`
/// written since `since` has gained, up to `max_bytes` in all (`whole`: every
/// one to its end). True where anything was read.
fn scan_agents(
    st: &mut ScanState,
    dir: &Path,
    since: NaiveDateTime,
    max_bytes: u64,
    env: &Env,
) -> bool {
    // in one order each pass: the byte budget stops partway
    let Ok(entries) = list_dir(&dir.join("subagents")) else {
        return false;
    };
    let mut left = max_bytes;
    for e in entries {
        let name = e.file_name().to_string_lossy().into_owned();
        if !(name.starts_with("agent-") && name.ends_with(".jsonl")) {
            continue;
        }
        let Ok(md) = e.metadata() else { continue };
        // one untouched since the chat's process started holds nothing alive
        if !md.modified().is_ok_and(|m| wall_of(m, env.zone) >= since) {
            continue;
        }
        let mut at = st.logs.get(&name).copied().unwrap_or(0);
        if md.len() == at {
            continue;
        }
        if left == 0 {
            break;
        }
        let Ok(mut f) = File::open(e.path()) else {
            continue;
        };
        // shrunk (by the open file's own length, never a listing's): anew
        if f.metadata().is_ok_and(|m| m.len() < at) {
            at = 0;
        }
        let from = at;
        // a read error leaves `at` after the last line taken: asked again
        let _ = read_new(&mut f, &mut at, left, &AGENT_WORDS, &mut |line| {
            step_agent(st, line, env)
        });
        left = left.saturating_sub(at - from);
        st.logs.insert(name, at);
    }
    st.ran.retain(|id, _| !st.ended.contains_key(id));
    left < max_bytes
}

/// Update-ChatBackgroundScan: from `st.offset`, at most `max_bytes` (up to
/// a piece more, and a line longer than a piece to its end). A read error
/// leaves the state where it stopped; PowerShell throws there.
pub fn scan(st: &mut ScanState, path: &Path, max_bytes: u64, env: &Env) {
    if !ieq(&st.path.to_string_lossy(), &path.to_string_lossy()) {
        st.path = path.to_path_buf();
        st.offset = 0;
        st.open = CiMap::new();
        st.done = false;
        forget_agents(st);
    }
    // it can vanish mid-scan
    let Ok(mut f) = File::open(path) else { return };
    let _ = scan_open(st, &mut f, max_bytes, env);
}

fn forget_agents(st: &mut ScanState) {
    st.ended.clear();
    st.logs.clear();
    st.ran.clear();
}

fn scan_open(st: &mut ScanState, f: &mut File, max_bytes: u64, env: &Env) -> std::io::Result<()> {
    let len = f.metadata()?.len();
    if len < st.offset {
        st.offset = 0;
        st.open = CiMap::new();
        forget_agents(st);
    }
    if len <= st.offset {
        st.done = true;
        return Ok(());
    }
    let mut at = st.offset;
    let read = read_new(f, &mut at, max_bytes, &WORDS, &mut |line| {
        step_state(st, line, env)
    });
    st.offset = at;
    read?;
    // Done: read to the end, but for a last line still being written
    st.done = f.stream_position()? >= len;
    Ok(())
}

/// From `offset`, at most `max_bytes` (up to a piece more): each whole line
/// that holds one of `words` to `on_line`, in order, `offset` moved past the
/// lines taken.
pub(crate) fn read_new(
    f: &mut File,
    offset: &mut u64,
    max_bytes: u64,
    words: &[&[u8]],
    on_line: &mut dyn FnMut(&str),
) -> std::io::Result<()> {
    f.seek(SeekFrom::Start(*offset))?;
    let from = *offset;
    let mut buf = vec![0u8; (4 * KEEP as u64).max(PIECE.min(max_bytes)) as usize];
    let mut at = *offset; // where in the file buf starts
    let mut have = 0usize; // and how much of it is read
    let mut long: Option<u64> = None; // where a line longer than a piece starts
    let mut hit = false; // and whether a word is in it so far
    let mut eof = false;
    while !eof && *offset - from < max_bytes {
        while have < buf.len() {
            let got = f.read(&mut buf[have..])?;
            if got == 0 {
                eof = true;
                break;
            }
            have += got;
        }
        let cut = buf[..have].iter().rposition(|&b| b == b'\n');
        // nothing but a line still being written
        if cut.is_none() && eof {
            break;
        }
        let mut first = 0usize;
        if cut.is_none() || long.is_some() {
            let ls = *long.get_or_insert_with(|| {
                hit = false;
                at
            });
            let end = match cut {
                None => have,
                Some(_) => buf[..have].iter().position(|&b| b == b'\n').unwrap_or(have),
            };
            if !hit {
                hit = words.iter().any(|w| find(&buf[..end], w).is_some());
            }
            if cut.is_none() {
                buf.copy_within(have - KEEP..have, 0);
                at += (have - KEEP) as u64;
                have = KEEP;
                continue;
            }
            if hit {
                // read again whole: the one string here that can be big
                let line = read_text_at(f, ls, at + end as u64 - ls)?;
                f.seek(SeekFrom::Start(at + have as u64))?;
                on_line(line.trim_end_matches('\r'));
            }
            long = None;
            first = end + 1;
        }
        let cut = cut.expect("a cut: none went on above");
        if cut + 1 > first {
            // the lines that hold a word, in the order they were written
            let text = &buf[first..=cut];
            let mut starts = std::collections::BTreeSet::new();
            for w in words {
                let mut i = 0;
                while let Some(j) = find(&text[i..], w) {
                    let k = i + j;
                    starts.insert(
                        text[..k]
                            .iter()
                            .rposition(|&b| b == b'\n')
                            .map_or(0, |p| p + 1),
                    );
                    i = k + w.len();
                }
            }
            for s in starts {
                let e = text[s..]
                    .iter()
                    .position(|&b| b == b'\n')
                    .map_or(text.len(), |p| s + p);
                let line = String::from_utf8_lossy(&text[s..e]);
                on_line(line.trim_end_matches('\r'));
            }
        }
        *offset = at + cut as u64 + 1;
        have -= cut + 1;
        buf.copy_within(cut + 1..cut + 1 + have, 0);
        at = *offset;
    }
    Ok(())
}

/// Get-ChatShellChildCount: bash/sh/zsh/dash/fish children of `pids`, None
/// for unknown. The list is `seams.procs` as `"<parent>|<name>"` rows, kept
/// 3 s. A row whose parent is not a number makes PowerShell's `[int]`
/// throw; here it is passed over (Toolhelp32 writes none).
pub fn shell_child_count(
    cache: &mut BackgroundCache,
    pids: &[i32],
    wall_now: NaiveDateTime,
    seams: &Seams,
) -> Option<i32> {
    let want: Vec<i32> = pids.iter().copied().filter(|&p| p > 0).collect();
    if want.is_empty() {
        return None;
    }
    if let Some(seam) = &seams.shell_child {
        let mut n = 0i32;
        for &p in &want {
            n = n.wrapping_add(seam(p)?);
        }
        return Some(n);
    }
    if !seams.is_windows {
        return None;
    }
    let stale = match cache.shells_at {
        None => true,
        Some(at) => at > wall_now || wall_now - at >= Duration::seconds(SHELL_TTL_SECONDS),
    };
    if stale {
        cache.shell_rows = (seams.procs)().map(|ps: Vec<Proc>| {
            ps.iter()
                .map(|p| format!("{}|{}", p.parent, p.name))
                .collect()
        });
        cache.shells_at = Some(wall_now);
    }
    let rows = cache.shell_rows.as_ref()?;
    let mut n = 0;
    for r in rows {
        let Some(bar) = r.find('|').filter(|&b| b >= 1) else {
            continue;
        };
        let Ok(parent) = r[..bar].trim().parse::<i32>() else {
            continue;
        };
        if want.contains(&parent) && SHELL.is_match(&r[bar + 1..]) {
            n += 1;
        }
    }
    Some(n)
}

/// Get-ChatqEntryStart: StartedAt as local time, else the process's own
/// start from the table (`Get-Process -Id`), else MinValue. `procs` is
/// the table, taken once a pass when first wanted.
pub(crate) fn entry_start(
    e: &Entry,
    procs: &mut Option<Option<Vec<Proc>>>,
    seams: &Seams,
    zone: Zone,
) -> NaiveDateTime {
    chatq_core::live::background::entry_start(e, procs, &mut || (seams.procs)(), zone)
}

/// Update-ChatOverlayBackground: by sid, the chats with work out. `whole`
/// is `-Whole` (no slice).
#[allow(clippy::too_many_arguments)]
pub fn update_background(
    cache: &mut BackgroundCache,
    live: &[Entry],
    alive: &[Entry],
    texts: &TextState,
    pass: &Pass,
    whole: bool,
    seams: &Seams,
    env: &Env,
) -> CiMap<BgInfo> {
    look(cache, None, live, alive, texts, pass, whole, seams, env).0
}

/// [update_background], and by sid what each chat has out one by one, a chat
/// in its turn too ([crate::daemons]), which PowerShell does not look at. Its
/// foreground agents are among them.
#[allow(clippy::too_many_arguments)]
pub fn update_work(
    cache: &mut BackgroundCache,
    foreground: &mut Foreground,
    live: &[Entry],
    alive: &[Entry],
    texts: &TextState,
    pass: &Pass,
    seams: &Seams,
    env: &Env,
) -> (CiMap<BgInfo>, CiMap<Vec<Daemon>>) {
    let fg = Some(foreground);
    look(cache, fg, live, alive, texts, pass, false, seams, env)
}

/// Both: with no `foreground` a chat in its turn is passed over.
#[allow(clippy::too_many_arguments)]
fn look(
    cache: &mut BackgroundCache,
    mut foreground: Option<&mut Foreground>,
    live: &[Entry],
    alive: &[Entry],
    texts: &TextState,
    pass: &Pass,
    whole: bool,
    seams: &Seams,
    env: &Env,
) -> (CiMap<BgInfo>, CiMap<Vec<Daemon>>) {
    let zone = env.zone;
    let mut out = CiMap::new();
    let mut lists = CiMap::new();
    let mut by_sid: CiMap<Vec<&Entry>> = CiMap::new();
    for e in live {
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
    let mut procs = None;
    let mut keep = CiSet::new();
    let mut work = 0;
    let mut order: Vec<(&str, &Vec<&Entry>, bool)> = by_sid
        .iter()
        .map(|(sid, es)| {
            let busy = es
                .iter()
                .any(|e| ieq(&e.status, "busy") || ieq(&e.status, "waiting"));
            (sid, es, busy)
        })
        .collect();
    // the idle chats first: their rows' state hangs on it
    order.sort_by_key(|o| o.2);
    for (sid, es, busy) in order {
        let Some(path) = texts.text.get(sid).and_then(|t| t.path.clone()) else {
            continue;
        };
        let key = path.to_string_lossy().into_owned();
        if key.is_empty() {
            continue;
        }
        keep.insert(key.clone(), ());
        if busy && foreground.is_none() {
            continue;
        }
        let since = es
            .iter()
            .map(|e| entry_start(e, &mut procs, seams, zone))
            .min()
            .unwrap_or(NaiveDateTime::MAX);
        // untouched since its first process started: that has started nothing
        let Some((len, mtime)) = file_time(&path) else {
            continue;
        };
        if wall_of(mtime, zone) < since {
            continue;
        }
        let late = !whole && work > 0 && pass.past_slice();
        if !cache.scans.contains_key(&key) {
            if late {
                continue;
            }
            cache.scans.insert(key.clone(), ScanState::default());
        }
        let st = cache.scans.get_mut(&key).expect("just put in");
        if !late && (len != st.offset || !st.done) {
            work += 1;
            scan(st, &path, SCAN_MAX, env);
            // -Whole: to its end now, a piece at a time
            while whole && !st.done {
                let was = st.offset;
                scan(st, &path, SCAN_MAX, env);
                if st.offset == was {
                    break;
                }
            }
        }
        if !st.done {
            continue;
        }
        let dir = session_dir(&path);
        if !late {
            let max = if whole { u64::MAX } else { SCAN_MAX };
            if scan_agents(st, &dir, since, max, env) {
                work += 1;
            }
        }
        // with the commands the agents started and no notice has ended
        let mut opened = st.open.clone();
        let mut ran = CiSet::new();
        for t in st.ran.values() {
            if !st.ended.contains_key(&t.id) && !opened.contains_key(&t.id) {
                ran.insert(t.id.clone(), ());
                opened.insert(t.id.clone(), t.clone());
            }
        }
        let skip = !print_live(alive, sid);
        let mut open = select_open(&opened, since, skip, true, Some(&dir), cache, zone);
        let shells = open.iter().filter(|t| t.kind == TaskKind::Shell).count();
        if shells > 0 {
            // every process of the chat, a print-mode run's too
            let mut pids: Vec<i32> = Vec::new();
            for e in es
                .iter()
                .copied()
                .chain(alive.iter().filter(|e| ieq(&e.session_id, sid)))
            {
                if e.pid > 0 && !pids.contains(&e.pid) {
                    pids.push(e.pid);
                }
            }
            let now = zone.wall((seams.clock)());
            let count = shell_child_count(cache, &pids, now, seams);
            if let Some(n) = count
                && (n as i64) < shells as i64
            {
                // the oldest by when they were last started
                let drop = (shells as i64 - n as i64).min(shells as i64) as usize;
                let gone: Vec<String> = open
                    .iter()
                    .filter(|t| t.kind == TaskKind::Shell)
                    .take(drop)
                    .map(|t| t.id.clone())
                    .collect();
                open.retain(|t| !gone.iter().any(|g| ieq(g, &t.id)));
            }
            match count {
                // no telling whether it lives: an agent's command is not taken
                // on its transcript alone, which may never say it ended
                None => open.retain(|t| !ran.contains_key(&t.id)),
                // no shell at all: an agent's command that old is gone for
                // good, and a later shell of another's must not bring it back
                Some(0) => {
                    if let Some(st) = cache.scans.get_mut(&key) {
                        let old = now - Duration::seconds(RAN_SETTLED_SECONDS);
                        st.ran
                            .retain(|_, t| t.at.is_some_and(|a| zone.wall(a) > old));
                    }
                }
                Some(_) => {}
            }
        }
        if let Some(fg) = foreground.as_deref_mut() {
            let mut list: Vec<Daemon> = open.iter().map(Daemon::of).collect();
            if busy && let Some(st) = cache.scans.get(&key) {
                let now = (seams.clock)();
                list.extend(fg.running(&path, &dir, &st.open, since, now, env));
            }
            if !list.is_empty() {
                lists.insert(sid.to_string(), list);
            }
        }
        if busy || open.is_empty() {
            continue;
        }
        // the earliest by wall-clock time; its ms are the instant's, as
        // [DateTimeOffset]::new keeps which of a repeated hour ToLocalTime made
        let mut first: Option<(NaiveDateTime, Instant)> = None;
        for a in open.iter().filter_map(|t| t.at) {
            let w = zone.wall(a);
            if first.is_none_or(|(f, _)| w < f) {
                first = Some((w, a));
            }
        }
        let count = |k: TaskKind| open.iter().filter(|t| t.kind == k).count() as i32;
        out.insert(
            sid.to_string(),
            BgInfo {
                count: open.len() as i32,
                workflows: count(TaskKind::Workflow),
                agents: count(TaskKind::Agent),
                shells: count(TaskKind::Shell),
                since: first.map(|(_, a)| a.timestamp_millis()),
            },
        );
    }
    cache.scans.retain(|k, _| keep.contains_key(k));
    (out, lists)
}
