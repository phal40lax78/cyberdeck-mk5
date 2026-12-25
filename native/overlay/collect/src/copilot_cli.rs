//! Copilot CLI's open chats as rows, read from its own store,
//! `<COPILOT_HOME>/session-state/<uuid>/`. The Rust host's own, as
//! [crate::tasks] is: PowerShell makes no such row. Nothing is ever written
//! under that home.
//!
//! A chat is open while a `inuse.<pid>.lock` of its folder names a live
//! `copilot` (or `node`) process: a killed CLI leaves the file behind. What
//! it is doing is read off the end of its `events.jsonl`. VS Code's Copilot
//! Chat keeps its chats in the same store.

use crate::live_chats::{Dialect, Live, Open, session_row};
use crate::tabs::due;
use crate::types::{CiSet, Entry, Env, Pass, Row, Seams};
use crate::words::format_title;
use chatq_core::time::{Instant, Zone};
use chrono::NaiveDateTime;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The provider key of these rows. `copilot` is VS Code's Copilot Chat.
pub const PROVIDER: &str = "copilotcli";

/// The first tail read; a line can be 40 KB.
pub(crate) const WINDOW: u64 = 64 * 1024;
/// The widest tail read, where no narrower one says how the turn began.
pub(crate) const WINDOW_MAX: u64 = 16 * 1024 * 1024;
/// How far into a chat its first prompt is looked for.
pub(crate) const HEAD_MAX: u64 = 1024 * 1024;

/// What the chats' folders said at the last read, and the caches.
#[derive(Clone, Debug, Default)]
pub struct CopilotState {
    at: Option<NaiveDateTime>,
    chats: Vec<Chat>,
    /// by events.jsonl: read again only when its length or time moved
    tails: HashMap<PathBuf, Tail>,
    /// by events.jsonl: the first prompt, which never changes
    firsts: HashMap<PathBuf, String>,
    /// the locks' pids when the processes were last listed, those of them
    /// that are a CLI's, and when
    pids: Vec<u32>,
    /// each with when its process started, where the table says
    alive: HashMap<u32, Option<u64>>,
    alive_at: Option<NaiveDateTime>,
}

#[derive(Clone, Debug)]
struct Chat {
    sid: String,
    pids: Vec<u32>,
    cwd: String,
    title: String,
    /// `vscode` or `terminal`
    place: &'static str,
    path: PathBuf,
    tail: Tail,
    /// when its program started: the oldest live lock's process, else the
    /// record's first `session.start`
    born: Option<Instant>,
}

/// What the end of one events.jsonl says.
#[derive(Clone, Debug, Default)]
struct Tail {
    len: u64,
    mtime: Option<SystemTime>,
    /// `waiting`, `busy` or `idle`
    status: &'static str,
    /// what it waits on
    detail: Option<String>,
    since: Option<i64>,
    /// the last prompt sent
    prompt: Option<String>,
}

/// The 2 s read. With no store it is the one failed listing.
pub fn refresh(st: &mut CopilotState, pass: &Pass, seams: &Seams, env: &Env) {
    if !due(st.at, pass.wall) {
        return;
    }
    st.at = Some(pass.wall);
    st.chats.clear();
    let Ok(dirs) = std::fs::read_dir(env.copilot_home.join("session-state")) else {
        st.tails.clear();
        st.firsts.clear();
        return;
    };
    // the folders some lock is in: (id, folder, the locks' pids)
    let mut locked: Vec<(String, PathBuf, Vec<u32>)> = Vec::new();
    for d in dirs.flatten() {
        let sid = d.file_name().to_string_lossy().into_owned();
        if sid.starts_with('.') {
            continue;
        }
        let pids = locks(&d.path());
        if !pids.is_empty() {
            locked.push((sid, d.path(), pids));
        }
    }
    locked.sort();
    liveness(st, &locked, pass.wall, seams);
    for (sid, dir, mut pids) in locked {
        pids.retain(|p| st.alive.contains_key(p));
        if pids.is_empty() {
            continue;
        }
        let path = dir.join("events.jsonl");
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        let (len, mtime) = (meta.len(), meta.modified().ok());
        let old = st.tails.get(&path);
        if old.is_none_or(|t| t.len != len || t.mtime != mtime) {
            // a file that will not open keeps what it said
            if let Some(mut t) = read_tail(&path, len, old) {
                t.len = len;
                t.mtime = mtime;
                if t.since.is_none() {
                    t.since = mtime.map(|m| Instant::from(m).timestamp_millis());
                }
                st.tails.insert(path.clone(), t);
            }
        }
        let Some(tail) = st.tails.get(&path).cloned() else {
            continue;
        };
        let (cwd, name, client) = workspace(&dir.join("workspace.yaml"));
        let place = if client == "vscode-agent-host" {
            "vscode"
        } else {
            "terminal"
        };
        let title = if !name.is_empty() {
            name
        } else if let Some(f) = st.firsts.get(&path) {
            f.clone()
        } else if let Some(f) = first_prompt(&path) {
            st.firsts.insert(path.clone(), f.clone());
            f
        } else {
            String::new()
        };
        let born = pids
            .iter()
            .filter_map(|p| st.alive.get(p).copied().flatten())
            .min()
            .and_then(crate::background::instant_of_filetime)
            .or_else(|| started(&path));
        st.chats.push(Chat {
            sid,
            pids,
            cwd,
            title,
            place,
            path,
            tail,
            born,
        });
    }
    let open: HashSet<&PathBuf> = st.chats.iter().map(|c| &c.path).collect();
    st.tails.retain(|p, _| open.contains(p));
    st.firsts.retain(|p, _| open.contains(p));
}

impl CopilotState {
    /// The open chats as [crate::unread::update_unread] takes them.
    pub fn entries(&self) -> Vec<Entry> {
        self.chats
            .iter()
            .flat_map(|c| {
                c.pids.iter().map(|&p| Entry {
                    pid: p as i32,
                    session_id: c.sid.clone(),
                    status: c.tail.status.to_string(),
                    ..Entry::default()
                })
            })
            .collect()
    }

    /// The open chats as [crate::actions_feed] reads them.
    pub fn live(&self, zone: Zone) -> Vec<Live> {
        self.chats
            .iter()
            .map(|c| Live {
                sid: c.sid.clone(),
                dialect: Dialect::CopilotCli,
                path: c.path.clone(),
                // its sub-agents write into the same file
                others: Vec::new(),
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
            .map(|c| {
                let t = &c.tail;
                let open = Open {
                    provider: PROVIDER,
                    sid: &c.sid,
                    status: t.status,
                    cwd: &c.cwd,
                    title: &c.title,
                    prompt: t.prompt.as_deref(),
                    detail: t.detail.as_deref(),
                    since: t.since,
                    pids: &c.pids,
                    place: c.place,
                    path: &c.path,
                };
                session_row(&open, unread, age_now, env)
            })
            .collect()
    }
}

/// The pids of a folder's `inuse.<pid>.lock` files.
fn locks(dir: &Path) -> Vec<u32> {
    let Ok(files) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut pids: Vec<u32> = files
        .flatten()
        .filter_map(|f| {
            let name = f.file_name();
            let pid = name.to_str()?.strip_prefix("inuse.")?;
            pid.strip_suffix(".lock")?.parse().ok()
        })
        .collect();
    pids.sort_unstable();
    pids
}

/// Which of the locks' pids are a CLI's, on the registry's rule
/// ([crate::registry::what_runs]): the processes are listed when the pids
/// changed or 10 s passed, not every read.
fn liveness(
    st: &mut CopilotState,
    locked: &[(String, PathBuf, Vec<u32>)],
    wall: NaiveDateTime,
    seams: &Seams,
) {
    let mut pids: Vec<u32> = locked.iter().flat_map(|l| l.2.iter().copied()).collect();
    pids.sort_unstable();
    let fresh = st
        .alive_at
        .is_some_and(|at| wall - at < chrono::TimeDelta::seconds(10));
    if pids == st.pids && fresh {
        return;
    }
    st.alive.clear();
    if !pids.is_empty() {
        let cli = |name: &str| {
            let n = name.to_ascii_lowercase();
            n.starts_with("copilot") || n.starts_with("node")
        };
        for p in (seams.procs)().unwrap_or_default() {
            if pids.binary_search(&p.pid).is_ok() && cli(&p.name) {
                st.alive.insert(p.pid, p.created);
            }
        }
    }
    st.pids = pids;
    st.alive_at = Some(wall);
}

/// `cwd`, `name` and `client_name` of workspace.yaml's flat `key: value`
/// lines, each '' where absent.
fn workspace(path: &Path) -> (String, String, String) {
    let (mut cwd, mut name, mut client) = (String::new(), String::new(), String::new());
    let text = std::fs::read_to_string(path).unwrap_or_default();
    for line in text.lines() {
        match line.split_once(':') {
            Some(("cwd", v)) => cwd = scalar(v),
            Some(("name", v)) => name = scalar(v),
            Some(("client_name", v)) => client = scalar(v),
            _ => {}
        }
    }
    (cwd, name, client)
}

/// A YAML scalar as written on one line. A block's mark (`|-`) is none: its
/// text is on the lines below.
fn scalar(v: &str) -> String {
    let v = v.trim();
    if v.starts_with(['|', '>']) {
        return String::new();
    }
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        // YAML's double-quoted escapes are JSON's, for all a name holds
        return serde_json::from_str(v).unwrap_or_else(|_| v[1..v.len() - 1].to_string());
    }
    if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        return v[1..v.len() - 1].replace("''", "'");
    }
    v.to_string()
}

fn first_prompt(path: &Path) -> Option<String> {
    let mut head = BufReader::new(File::open(path).ok()?.take(HEAD_MAX));
    let mut line = Vec::new();
    while head.read_until(b'\n', &mut line).ok()? > 0 {
        if let Ok(e) = serde_json::from_slice::<Value>(&line)
            && e["type"] == "user.message"
            && !scoped(&e)
        {
            return e["data"]["content"].as_str().map(str::to_string);
        }
        line.clear();
    }
    None
}

/// The record's first `session.start`, its first line.
fn started(path: &Path) -> Option<Instant> {
    let mut line = Vec::new();
    BufReader::new(File::open(path).ok()?.take(HEAD_MAX))
        .read_until(b'\n', &mut line)
        .ok()?;
    let e: Value = serde_json::from_slice(&line).ok()?;
    let at = e["timestamp"]
        .as_str()
        .filter(|_| e["type"] == "session.start")?;
    Some(chrono::DateTime::parse_from_rfc3339(at).ok()?.to_utc())
}

/// Whether the event is a subagent's, not the chat's own.
fn scoped(e: &Value) -> bool {
    [&e["agentId"], &e["data"]["agentId"]]
        .iter()
        .any(|a| a.as_str().is_some_and(|a| !a.is_empty()))
}

/// The state at the end of a file of `len` bytes: a tail of [WINDOW], widened
/// until it holds the turn's prompt or the session's start. Where it reaches
/// back to the end of the `old` read, any newer prompt is inside it, so less
/// will do and the old one stands: a long turn is not read whole each time. A
/// cut first line and a half-written last one do not parse and are passed
/// over.
fn read_tail(path: &Path, len: u64, old: Option<&Tail>) -> Option<Tail> {
    let mut f = File::open(path).ok()?;
    let mut window = WINDOW;
    loop {
        let from = len.saturating_sub(window);
        f.seek(SeekFrom::Start(from)).ok()?;
        let mut bytes = Vec::new();
        (&mut f).take(window).read_to_end(&mut bytes).ok()?;
        let events: Vec<Value> = bytes
            .split(|&b| b == b'\n')
            .filter_map(|l| serde_json::from_slice(l).ok())
            .collect();
        let seen = old.filter(|o| o.len >= from);
        let anchored = events.iter().any(|e| match e["type"].as_str() {
            Some("session.start" | "session.resume") => true,
            // a subagent's prompt says nothing of where the turn began
            Some("user.message") => !scoped(e),
            Some("assistant.turn_start" | "session.error" | "session.shutdown") => seen.is_some(),
            Some("abort" | "assistant.idle" | "session.idle") => seen.is_some() && !scoped(e),
            _ => false,
        });
        if anchored || from == 0 || window >= WINDOW_MAX {
            let mut tail = state_of(&events);
            tail.prompt = tail.prompt.or_else(|| seen.and_then(|o| o.prompt.clone()));
            return Some(tail);
        }
        window *= 4;
    }
}

fn state_of(events: &[Value]) -> Tail {
    // asked and not answered: (requestId, what, when)
    let mut asks: Vec<(&str, Option<String>, Option<i64>)> = Vec::new();
    // started and not completed: (toolCallId, toolName, when)
    let mut tools: Vec<(&str, &str, Option<i64>)> = Vec::new();
    // this turn called a tool: its turn_end is not the answer's end
    let mut called = false;
    // stopped or gone idle: what the stopped turn still writes is no work
    let mut settled = false;
    let (mut busy, mut since, mut prompt) = (false, None, None);
    for e in events {
        let data = &e["data"];
        let s = |k: &str| data[k].as_str().unwrap_or_default();
        let at = e["timestamp"]
            .as_str()
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .map(|t| t.timestamp_millis());
        match e["type"].as_str().unwrap_or_default() {
            "user.message" if !scoped(e) => {
                asks.clear();
                tools.clear();
                called = false;
                settled = false;
                busy = true;
                prompt = data["content"].as_str().map(str::to_string);
            }
            "assistant.turn_start" => {
                called = false;
                settled = false;
                busy = true;
            }
            "assistant.message" => {
                if data["toolRequests"].as_array().is_none_or(Vec::is_empty) {
                    continue;
                }
                called = true;
                busy = true;
            }
            "tool.execution_start" => {
                tools.push((s("toolCallId"), s("toolName"), at));
                called = true;
                busy = true;
            }
            "tool.execution_complete" | "assistant.turn_end" if settled => continue,
            "tool.execution_complete" => {
                tools.retain(|t| t.0 != s("toolCallId"));
                called = true;
                busy = true;
            }
            "permission.requested" => {
                let p = &data["permissionRequest"];
                let what = ["intention", "fullCommandText"]
                    .iter()
                    .find_map(|k| p[*k].as_str().filter(|v| !v.is_empty()))
                    .map(|v| format_title(v, 60));
                asks.push((s("requestId"), what, at));
            }
            "permission.completed" => asks.retain(|a| a.0 != s("requestId")),
            "assistant.turn_end" => busy = called || !tools.is_empty(),
            "session.start" | "session.resume" | "session.error" | "session.shutdown" => {
                asks.clear();
                tools.clear();
                called = false;
                busy = false;
            }
            // Esc writes `abort`; the CLI's own code takes these three alike,
            // as the scope settled
            "abort" | "assistant.idle" | "session.idle" if !scoped(e) => {
                asks.clear();
                tools.clear();
                called = false;
                settled = true;
                busy = false;
            }
            _ => continue,
        }
        since = at;
    }
    let mut tail = Tail {
        status: if busy { "busy" } else { "idle" },
        since,
        prompt,
        ..Tail::default()
    };
    let asked = asks.first().map(|a| (a.1.clone(), a.2));
    let asks_you = || {
        let t = tools.iter().find(|t| t.1 == "ask_user")?;
        Some((Some("asks you".to_string()), t.2))
    };
    if let Some((detail, at)) = asked.or_else(asks_you) {
        tail.status = "waiting";
        tail.detail = detail;
        tail.since = at;
    }
    tail
}
