//! Codex's open threads as rows, read from its own store, `<CODEX_HOME>`. The
//! Rust host's own, as [crate::copilot_cli] is. Nothing is ever written under
//! that home, and Windows alone has the rows: nothing else can tell a held
//! file.
//!
//! `thread-writer-locks/<id>.lock` names the threads Codex may have loaded.
//! Those files are never opened: Codex takes them itself. A thread is open
//! while another process holds its rollout for writing. What it is doing is
//! read off the rollout's turn marks. An approval it waits for writes
//! nothing, so it reads busy.

use crate::index::{codex_names, codex_rollouts, read_codex_prompt};
use crate::live_chats::{
    Dialect, Holders, Live, Open, Program, entries_of, first_line, lines, lock_ids, program,
    session_row, time_of, top_of, widening,
};
use crate::tabs::due;
use crate::types::{CiSet, Entry, Env, JobView, Pass, Row, Seams};
use chatq_core::fsx::list_dir;
use chatq_core::fsx::write_held;
use chatq_core::json::{eq_str, get};
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{NaiveDateTime, TimeDelta};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const PROVIDER: &str = "codex";

/// How often all of `sessions` is walked again for an id no walk found: a
/// lock outlives its thread.
const WALK: TimeDelta = TimeDelta::seconds(10);

/// How far into a rollout its first prompt is looked for.
const HEAD_MAX: u64 = 1024 * 1024;

/// What the store said at the last read, and the caches.
#[derive(Clone, Debug, Default)]
pub struct CodexState {
    /// who holds a file; a test's own, else [chatq_core::fsx::holders]
    pub holders: Option<Holders>,
    at: Option<NaiveDateTime>,
    chats: Vec<Chat>,
    /// by id: the rollout, looked up once
    rollouts: HashMap<String, PathBuf>,
    /// the ids no walk of `sessions` found, and when the last one was
    missed: HashSet<String>,
    walked: Option<NaiveDateTime>,
    /// by id, while the thread is open
    threads: HashMap<String, Thread>,
    /// session_index.jsonl's names, read again when its length or time moved
    names: HashMap<String, String>,
    names_at: Option<(u64, SystemTime)>,
}

#[derive(Clone, Debug)]
struct Thread {
    meta: Meta,
    program: Program,
    turn: Turn,
    first: Option<String>,
}

/// What the rollout's first line, `session_meta`, says.
#[derive(Clone, Debug, Default)]
struct Meta {
    cwd: String,
    originator: String,
    /// a sub-agent's thread: no chat of its own
    sub: bool,
    parent: String,
    started: Option<Instant>,
}

/// What the end of a rollout says.
#[derive(Clone, Debug, Default)]
struct Turn {
    len: u64,
    mtime: Option<SystemTime>,
    /// the turn under way, by its turn_id
    open: Option<String>,
    /// the last turn was stopped by hand
    stopped: bool,
    /// the last turn mark's time, ms
    at: Option<i64>,
    /// the last prompt sent
    prompt: Option<String>,
}

#[derive(Clone, Debug)]
struct Chat {
    sid: String,
    path: PathBuf,
    /// its sub-agents' rollouts
    others: Vec<PathBuf>,
    cwd: String,
    title: String,
    status: &'static str,
    since: Option<i64>,
    prompt: Option<String>,
    pids: Vec<u32>,
    place: &'static str,
    /// when its program started, else the rollout's first time
    born: Option<Instant>,
    /// `codex exec`'s: no row
    exec: bool,
    /// its last turn was stopped by hand
    stopped: bool,
}

/// The 2 s read. With no store it is the one failed listing.
pub fn refresh(st: &mut CodexState, pass: &Pass, seams: &Seams, env: &Env) {
    if !seams.is_windows {
        st.chats.clear();
        return;
    }
    if !due(st.at, pass.wall) {
        return;
    }
    st.at = Some(pass.wall);
    st.chats.clear();
    let home = &env.codex_home;
    let ids = lock_ids(&home.join("thread-writer-locks"));
    find(st, &ids, home, pass.wall);
    let open: Vec<(String, PathBuf)> = ids
        .into_iter()
        .filter_map(|id| {
            let path = st.rollouts.get(&id)?;
            write_held(path).then(|| (id, path.clone()))
        })
        .collect();
    st.threads.retain(|id, _| open.iter().any(|o| o.0 == *id));
    if open.is_empty() {
        return;
    }
    let mut procs = None;
    for (id, path) in &open {
        if !st.threads.contains_key(id) {
            // a first line still being written is read at the next pass
            let Some(meta) = meta(path) else {
                continue;
            };
            let program = if meta.sub {
                Program::default()
            } else {
                program(path, st.holders, &mut procs, seams)
            };
            let thread = Thread {
                meta,
                program,
                turn: Turn::default(),
                first: None,
            };
            st.threads.insert(id.clone(), thread);
        }
    }
    let parents: HashMap<String, String> = st
        .threads
        .iter()
        .map(|(id, t)| (id.clone(), t.meta.parent.clone()))
        .collect();
    let names = names(st, home, env.fl);
    for (id, path) in &open {
        let Some(t) = st.threads.get_mut(id) else {
            continue;
        };
        if t.meta.sub {
            continue;
        }
        let Ok(md) = std::fs::metadata(path) else {
            continue;
        };
        let (len, mtime) = (md.len(), md.modified().ok());
        if t.turn.len != len || t.turn.mtime != mtime {
            // a file that will not open keeps what it said
            if let Some(mut turn) = read_turn(path, len, &t.turn, env.fl, env.zone) {
                turn.len = len;
                turn.mtime = mtime;
                t.turn = turn;
            }
        }
        let name = names.then(|| st.names.get(&id.to_uppercase())).flatten();
        if name.is_none() && t.first.is_none() {
            t.first = first_prompt(path, env.fl, env.zone);
        }
        let title = name.or(t.first.as_ref()).cloned().unwrap_or_default();
        let born = t.program.born;
        // a turn begun before its holder started is a dead process's: no end
        // of it will ever be written
        let dead = born
            .zip(t.turn.at)
            .is_some_and(|(b, at)| at < b.timestamp_millis());
        let busy = t.turn.open.is_some() && !dead;
        let vscode = t
            .program
            .code
            .unwrap_or(t.meta.originator == "codex_vscode");
        // one a `codex exec` began and someone went on with is a chat: in VS
        // Code, or in a program that started later than the thread
        let later = born.zip(t.meta.started).is_some_and(|(b, s)| b > s);
        let exec = t.meta.originator == "codex_exec" && t.program.code != Some(true) && !later;
        st.chats.push(Chat {
            sid: id.clone(),
            path: path.clone(),
            others: Vec::new(),
            cwd: t.meta.cwd.clone(),
            title,
            status: if busy { "busy" } else { "idle" },
            since: t
                .turn
                .at
                .or_else(|| mtime.map(|m| Instant::from(m).timestamp_millis())),
            prompt: t.turn.prompt.clone(),
            pids: t.program.pids.clone(),
            place: if vscode { "vscode" } else { "terminal" },
            born: born.or(t.meta.started),
            exec,
            stopped: t.turn.stopped,
        });
    }
    // a sub-agent's rollout goes to its topmost open parent, if that is one
    // of the chats
    for (id, path) in &open {
        if st.threads.get(id).is_some_and(|t| t.meta.sub) {
            let top = top_of(id, &parents);
            if let Some(c) = st.chats.iter_mut().find(|c| c.sid == top) {
                c.others.push(path.clone());
            }
        }
    }
}

impl CodexState {
    /// Whether the last turn of the open chat `sid` was stopped by hand.
    pub fn stopped(&self, sid: &str) -> bool {
        self.chats
            .iter()
            .any(|c| c.stopped && c.sid.eq_ignore_ascii_case(sid))
    }

    /// The open chats in VS Code, whose sidebar takes a job of theirs.
    pub fn in_vscode(&self) -> CiSet {
        let mut ids = CiSet::new();
        for c in self.chats.iter().filter(|c| !c.exec && c.place == "vscode") {
            ids.insert(c.sid.clone(), ());
        }
        ids
    }

    /// The open chats as [crate::unread::update_unread] takes them.
    pub fn entries(&self) -> Vec<Entry> {
        self.chats
            .iter()
            .filter(|c| !c.exec)
            .flat_map(|c| entries_of(&c.sid, c.status, &c.pids))
            .collect()
    }

    /// The open chats as [crate::actions_feed] reads them; a `codex exec`
    /// one only while a running job of `jobs` is in it.
    pub fn live(&self, zone: Zone, jobs: &[JobView]) -> Vec<Live> {
        let running = |sid: &str| {
            jobs.iter().any(|j| {
                eq_str(get(Some(&j.job), "state"), "running")
                    && eq_str(get(Some(&j.job), "sessionId"), sid)
            })
        };
        self.chats
            .iter()
            .filter(|c| !c.exec || running(&c.sid))
            .map(|c| Live {
                sid: c.sid.clone(),
                dialect: Dialect::Codex,
                path: c.path.clone(),
                others: c.others.clone(),
                cwd: c.cwd.clone(),
                since: c.born.map_or(NaiveDateTime::MIN, |t| zone.wall(t)),
                title: String::new(),
            })
            .collect()
    }

    /// A row each, ages told at `age_now`.
    pub fn rows(&self, unread: &CiSet, age_now: Instant, env: &Env) -> Vec<Row> {
        self.chats
            .iter()
            .filter(|c| !c.exec)
            .map(|c| {
                let open = Open {
                    provider: PROVIDER,
                    sid: &c.sid,
                    status: c.status,
                    cwd: &c.cwd,
                    title: &c.title,
                    prompt: c.prompt.as_deref(),
                    detail: None,
                    since: c.since,
                    pids: &c.pids,
                    place: c.place,
                    path: &c.path,
                };
                session_row(&open, unread, age_now, env)
            })
            .collect()
    }
}

/// The rollouts of the ids not yet known: one walk of `sessions` for all of
/// them, when one is new, else every [WALK]. A new thread locks before it
/// writes its rollout, so between the walks the newest day's folder is listed.
fn find(st: &mut CodexState, ids: &[String], home: &Path, wall: NaiveDateTime) {
    st.rollouts.retain(|id, _| ids.contains(id));
    let unknown: HashSet<String> = ids
        .iter()
        .filter(|id| !st.rollouts.contains_key(*id))
        .cloned()
        .collect();
    let new = unknown.iter().any(|id| !st.missed.contains(id));
    let lately = st.walked.is_some_and(|at| wall >= at && wall - at < WALK);
    if unknown.is_empty() {
        return;
    }
    if !new && lately {
        newest_day(st, &unknown, home);
        return;
    }
    for (id, path) in codex_rollouts(home) {
        if unknown.contains(&id) {
            st.rollouts.insert(id, path);
        }
    }
    st.missed = unknown;
    st.missed.retain(|id| !st.rollouts.contains_key(id));
    st.walked = Some(wall);
}

/// Looks for `ids` in the last of `sessions/<year>/<month>/<day>` alone.
fn newest_day(st: &mut CodexState, ids: &HashSet<String>, home: &Path) {
    let mut dir = home.join("sessions");
    for _ in 0..3 {
        let folders = std::fs::read_dir(&dir).into_iter().flatten().flatten();
        let last = folders
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.file_name())
            .max();
        let Some(last) = last else {
            return;
        };
        dir.push(last);
    }
    // the last listed of one thread's two rollouts stands
    for f in list_dir(&dir).into_iter().flatten() {
        let name = f.file_name();
        let name = name.to_string_lossy();
        let id = ids.iter().find(|id| {
            name.strip_suffix(".jsonl")
                .is_some_and(|n| n.ends_with(id.as_str()))
        });
        if let Some(id) = id {
            st.rollouts.insert(id.clone(), f.path());
        }
    }
}

/// Brings `st.names` up to session_index.jsonl; whether there is one.
fn names(st: &mut CodexState, home: &Path, fl: Flavour) -> bool {
    let at = std::fs::metadata(home.join("session_index.jsonl"))
        .ok()
        .and_then(|m| Some((m.len(), m.modified().ok()?)));
    if at != st.names_at {
        st.names = codex_names(home, fl);
        st.names_at = at;
    }
    at.is_some()
}

fn meta(path: &Path) -> Option<Meta> {
    let line = first_line(path)?;
    if line["type"] != "session_meta" {
        return None;
    }
    let p = &line["payload"];
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let spawned = &p["source"]["subagent"];
    let mut parent = s(&p["parent_thread_id"]);
    if parent.is_empty() {
        parent = s(&spawned["thread_spawn"]["parent_thread_id"]);
    }
    Some(Meta {
        cwd: s(&p["cwd"]),
        originator: s(&p["originator"]),
        sub: !spawned.is_null() || !parent.is_empty(),
        parent,
        started: time_of(&line["timestamp"]),
    })
}

/// The turn at the end of a rollout of `len` bytes, its tail widened until it
/// holds a turn's start. Where it reaches back to the end of the `old` read,
/// any newer mark is inside it, so the marks go on from there.
fn read_turn(path: &Path, len: u64, old: &Turn, fl: Flavour, zone: Zone) -> Option<Turn> {
    widening(path, len, |bytes, from, widest| {
        let seen = old.len > 0 && from <= old.len && old.len <= len;
        let mut turn = if seen { old.clone() } else { Turn::default() };
        let mut started = false;
        for (e, line) in lines(bytes) {
            let p = &e["payload"];
            let at = || time_of(&e["timestamp"]).map(|t| t.timestamp_millis());
            let id = p["turn_id"].as_str().unwrap_or_default();
            match (e["type"].as_str(), p["type"].as_str()) {
                (Some("event_msg"), Some("task_started")) => {
                    turn.open = Some(id.to_string());
                    turn.at = at();
                    turn.stopped = false;
                    started = true;
                }
                (Some("event_msg"), Some("task_complete" | "turn_aborted"))
                    if turn.open.as_deref().is_none_or(|o| o == id) =>
                {
                    turn.open = None;
                    turn.at = at();
                    turn.stopped = p["reason"] == "interrupted";
                }
                (Some("response_item"), Some("message")) if p["role"] == "user" => {
                    let text = std::str::from_utf8(line).ok();
                    if let Some(t) = text.and_then(|l| read_codex_prompt(l, fl, zone))
                        && !t.is_empty()
                    {
                        turn.prompt = Some(t);
                    }
                }
                _ => {}
            }
        }
        (started || seen || widest).then_some(turn)
    })
}

fn first_prompt(path: &Path, fl: Flavour, zone: Zone) -> Option<String> {
    let mut head = BufReader::new(File::open(path).ok()?.take(HEAD_MAX));
    let mut line = String::new();
    while head.read_line(&mut line).ok()? > 0 {
        if line.contains("\"user\"")
            && let Some(t) = read_codex_prompt(line.trim_end(), fl, zone)
            && !t.is_empty()
        {
            return Some(t);
        }
        line.clear();
    }
    None
}
