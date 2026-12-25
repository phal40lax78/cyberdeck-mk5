//! Antigravity's open chats as rows, read from its two stores under
//! `~/.gemini`: `antigravity-cli`, a terminal's, and `antigravity`, the
//! sidebar's. The Rust host's own, as [crate::copilot_cli] is. Nothing is
//! ever written there, no `hub_*.json` or auth file is opened, and Windows
//! alone has the rows: the database's reader is Windows'.
//!
//! A chat is open while its `presence/<id>.lock` is held. What it is doing is
//! read off the end of its transcript and off `conversation_summaries.db`,
//! which alone says a step waits for you, or that a turn failed: that leaves
//! the prompt as the transcript's last line. It alone names the sub-agents
//! too, which hold no lock of their own.

use crate::live_chats::{
    Dialect, Holders, Live, Open, Program, entries_of, first_line, lines, lock_ids, program,
    session_row, time_of, top_of, widening,
};
use crate::tabs::due;
use crate::types::{CiSet, Entry, Env, Pass, Row, Seams};
use chatq_core::agysums;
use chatq_core::fsx::lock_held;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::transcript::{Rec, agy_text};
use chrono::NaiveDateTime;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const PROVIDER: &str = "antigravity";

/// The stores, and whether the chats of each are the sidebar's.
const STORES: [(&str, bool); 2] = [("antigravity-cli", false), ("antigravity", true)];

const DB: &str = "conversation_summaries.db";

/// What the stores said at the last read, and the caches.
#[derive(Clone, Debug, Default)]
pub struct AgyState {
    /// who holds a file; a test's own, else [chatq_core::fsx::holders]
    pub holders: Option<Holders>,
    /// how many times a database was copied to be read
    pub reads: u32,
    at: Option<NaiveDateTime>,
    chats: Vec<Chat>,
    /// by store
    dbs: HashMap<PathBuf, Db>,
    /// by record, while the chat is open
    known: HashMap<PathBuf, Known>,
}

/// The length and time of the db and of its -wal.
type Stamp = [Option<(u64, SystemTime)>; 2];

#[derive(Clone, Debug, Default)]
struct Db {
    stamp: Stamp,
    /// by id, in lower case
    chats: HashMap<String, agysums::Chat>,
}

#[derive(Clone, Debug, Default)]
struct Known {
    program: Program,
    tail: Tail,
    /// the record's first time
    started: Option<Instant>,
}

/// What the end of a transcript says.
#[derive(Clone, Debug, Default)]
struct Tail {
    len: u64,
    mtime: Option<SystemTime>,
    /// its last line leaves the model something to do
    busy: bool,
    /// that line is a step stopped by hand
    stopped: bool,
    /// that line's time, ms
    at: Option<i64>,
    /// the last prompt sent
    prompt: Option<String>,
}

#[derive(Clone, Debug)]
struct Chat {
    sid: String,
    path: PathBuf,
    /// its sub-agents' records
    others: Vec<PathBuf>,
    cwd: String,
    title: String,
    status: &'static str,
    since: Option<i64>,
    prompt: Option<String>,
    pids: Vec<u32>,
    place: &'static str,
    /// when its program started, else the record's first time
    born: Option<Instant>,
    /// its last turn was stopped by hand
    stopped: bool,
}

/// The 2 s read; `data` is where a database's scratch copy goes. With no
/// store it is the two failed listings.
pub fn refresh(st: &mut AgyState, pass: &Pass, seams: &Seams, env: &Env, data: &Path) {
    if !seams.is_windows {
        st.chats.clear();
        return;
    }
    if !due(st.at, pass.wall) {
        return;
    }
    st.at = Some(pass.wall);
    st.chats.clear();
    let mut procs = None;
    let mut records = HashSet::new();
    for (store, sidebar) in STORES {
        let home = env.user_home.join(".gemini").join(store);
        let presence = home.join("presence");
        let open: Vec<(String, PathBuf, PathBuf)> = lock_ids(&presence)
            .into_iter()
            .filter_map(|id| {
                let lock = presence.join(format!("{id}.lock"));
                if !lock_held(&lock) {
                    return None;
                }
                // no record yet: no chat yet
                let record = record(&home, &id)?;
                Some((id, lock, record))
            })
            .collect();
        if open.is_empty() {
            continue;
        }
        read_db(st, data, &home, env.fl);
        let mut here = Vec::new();
        let mut parents = HashMap::new();
        for (id, lock, path) in open {
            records.insert(path.clone());
            let Ok(md) = std::fs::metadata(&path) else {
                continue;
            };
            let holders = st.holders;
            let k = st.known.entry(path.clone()).or_insert_with(|| Known {
                program: program(&lock, holders, &mut procs, seams),
                tail: Tail::default(),
                started: first_line(&path).and_then(|l| time_of(&l["created_at"])),
            });
            let (len, mtime) = (md.len(), md.modified().ok());
            if k.tail.len != len || k.tail.mtime != mtime {
                // a file that will not open keeps what it said
                if let Some(mut t) = read_tail(&path, len, &k.tail, env.fl, env.zone) {
                    t.len = len;
                    t.mtime = mtime;
                    k.tail = t;
                }
            }
            let row = st
                .dbs
                .get(&home)
                .and_then(|d| d.chats.get(&id.to_ascii_lowercase()));
            let born = k.program.born;
            // a line older than its holder is a dead process's: nothing is
            // coming after it. agy writes its times to the second.
            let dead = born
                .zip(k.tail.at)
                .is_some_and(|(b, at)| at + 1000 < b.timestamp_millis());
            // a row written after that line, saying no turn runs: a failed
            // turn's prompt has nothing coming either
            let settled = row
                .and_then(|r| r.modified)
                .is_some_and(|m| k.tail.at.is_some_and(|at| m.timestamp_millis() >= at));
            // nor what a killed one left in the row
            let now = row.filter(|r| !older(r, mtime, born));
            let status = if now.is_some_and(|r| r.waiting) {
                "waiting"
            } else if now.is_some_and(|r| r.running) || k.tail.busy && !dead && !settled {
                "busy"
            } else {
                "idle"
            };
            let title = row
                .and_then(|r| [&r.title, &r.preview].into_iter().find(|t| !t.is_empty()))
                .or(k.tail.prompt.as_ref())
                .cloned()
                .unwrap_or_default();
            let parent = row
                .map(|r| r.parent.to_ascii_lowercase())
                .unwrap_or_default();
            parents.insert(id.to_ascii_lowercase(), parent);
            here.push(Chat {
                sid: id,
                path,
                others: Vec::new(),
                cwd: row.and_then(|r| r.cwd.clone()).unwrap_or_default(),
                title,
                status,
                since: k
                    .tail
                    .at
                    .or_else(|| mtime.map(|m| Instant::from(m).timestamp_millis())),
                prompt: k.tail.prompt.clone(),
                pids: k.program.pids.clone(),
                place: if sidebar { "vscode" } else { "terminal" },
                born: born.or(k.started),
                stopped: k.tail.stopped,
            });
        }
        // a chat whose parent is open goes under the topmost open one
        let (mut own, subs): (Vec<Chat>, Vec<Chat>) = here.into_iter().partition(|c| {
            let parent = &parents[&c.sid.to_ascii_lowercase()];
            !parents.contains_key(parent)
        });
        for s in subs {
            let sid = s.sid.to_ascii_lowercase();
            let top = top_of(&sid, &parents);
            if let Some(c) = own.iter_mut().find(|c| c.sid.eq_ignore_ascii_case(top)) {
                c.others.push(s.path);
                c.status = busier(c.status, s.status);
            }
        }
        let rows = st.dbs.get(&home).map(|d| &d.chats);
        for (sid, r) in rows.into_iter().flatten() {
            if r.parent.is_empty() || parents.contains_key(sid) {
                continue;
            }
            let Some(c) = own_above(sid, rows, &mut own) else {
                continue;
            };
            let path = record(&home, &r.id);
            let mtime = path
                .as_ref()
                .and_then(|p| p.metadata().ok()?.modified().ok());
            // one of an earlier run has nothing more to say
            if older(r, mtime, c.born) {
                continue;
            }
            // the chat's one row tells of its agents too
            let status = match (r.waiting, r.running) {
                (true, _) => "waiting",
                (_, true) => "busy",
                _ => "idle",
            };
            c.status = busier(c.status, status);
            c.others.extend(path);
        }
        for c in &mut own {
            c.others.sort_unstable();
        }
        st.chats.append(&mut own);
    }
    st.known.retain(|p, _| records.contains(p));
}

impl AgyState {
    /// Whether the last turn of the open chat `sid` was stopped by hand.
    pub fn stopped(&self, sid: &str) -> bool {
        self.chats
            .iter()
            .any(|c| c.stopped && c.sid.eq_ignore_ascii_case(sid))
    }

    /// The open chats as [crate::unread::update_unread] takes them.
    pub fn entries(&self) -> Vec<Entry> {
        self.chats
            .iter()
            .flat_map(|c| entries_of(&c.sid, c.status, &c.pids))
            .collect()
    }

    /// The open chats as [crate::actions_feed] reads them.
    pub fn live(&self, zone: Zone) -> Vec<Live> {
        self.chats
            .iter()
            .map(|c| Live {
                sid: c.sid.clone(),
                dialect: Dialect::Agy,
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
            .map(|c| {
                // the short one is the chat's to the index and the queue
                let short = c.path.with_file_name("transcript.jsonl");
                let path = if short.is_file() { &short } else { &c.path };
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
                    path,
                };
                session_row(&open, unread, age_now, env)
            })
            .collect()
    }
}

/// Whether a database row and the chat's record, last written at `mtime`,
/// are both from before the program started. The row alone does not say: while
/// a turn runs its date is the turn before's, in a first turn the year 1.
fn older(row: &agysums::Chat, mtime: Option<SystemTime>, born: Option<Instant>) -> bool {
    row.modified
        .max(mtime.map(Instant::from))
        .zip(born)
        // times here are kept to the second
        .is_some_and(|(at, b)| at.timestamp_millis() + 1000 < b.timestamp_millis())
}

/// The one of two that says more of what a chat does.
fn busier(a: &'static str, b: &'static str) -> &'static str {
    ["waiting", "busy"]
        .into_iter()
        .find(|s| [a, b].contains(s))
        .unwrap_or("idle")
}

/// The open chat above the sub-agent `sid`, up the database's parents.
fn own_above<'a>(
    sid: &str,
    rows: Option<&HashMap<String, agysums::Chat>>,
    own: &'a mut [Chat],
) -> Option<&'a mut Chat> {
    let mut at = sid.to_string();
    // bounded: two rows naming each other would go round
    for _ in 0..8 {
        at = rows?.get(&at)?.parent.to_ascii_lowercase();
        if let Some(i) = own.iter().position(|c| c.sid.eq_ignore_ascii_case(&at)) {
            return Some(&mut own[i]);
        }
    }
    None
}

/// The chat's transcript: the full one, else the short one.
fn record(home: &Path, id: &str) -> Option<PathBuf> {
    let logs = home
        .join("brain")
        .join(id)
        .join(".system_generated")
        .join("logs");
    ["transcript_full.jsonl", "transcript.jsonl"]
        .into_iter()
        .map(|n| logs.join(n))
        .find(|p| p.is_file())
}

/// The store's database, read again only when it or its -wal moved. One that
/// will not read keeps what it said.
fn read_db(st: &mut AgyState, data: &Path, home: &Path, fl: Flavour) {
    let stamp = [DB.to_string(), format!("{DB}-wal")].map(|n| {
        let m = std::fs::metadata(home.join(n)).ok()?;
        Some((m.len(), m.modified().ok()?))
    });
    if stamp[0].is_none() || st.dbs.get(home).is_some_and(|d| d.stamp == stamp) {
        return;
    }
    st.reads += 1;
    let db = st.dbs.entry(home.to_path_buf()).or_default();
    if let Some(chats) = agysums::chats(data, home, fl) {
        db.stamp = stamp;
        db.chats = chats
            .into_iter()
            .map(|c| (c.id.to_ascii_lowercase(), c))
            .collect();
    }
}

/// The state at the end of a transcript of `len` bytes, its tail widened
/// until it holds a prompt. Where it reaches back to the end of the `old`
/// read, any newer prompt is inside it, so the old one stands.
fn read_tail(path: &Path, len: u64, old: &Tail, fl: Flavour, zone: Zone) -> Option<Tail> {
    widening(path, len, |bytes, from, widest| {
        let seen = old.len > 0 && from <= old.len && old.len <= len;
        let mut tail = if seen { old.clone() } else { Tail::default() };
        let mut asked = false;
        let mut any = false;
        for (e, line) in lines(bytes) {
            if e["type"] == "USER_INPUT" {
                asked = true;
                let text = Rec::parse(line, fl, zone).map(|mut r| agy_text(&mut r, fl));
                if let Some(t) = text.filter(|t| !t.is_empty()) {
                    tail.prompt = Some(t);
                }
            }
            tail.busy = to_do(&e);
            // Esc leaves the step it cut as the last line
            tail.stopped = e["source"] == "MODEL" && e["status"] == "CANCELED";
            tail.at = time_of(&e["created_at"])
                .map(|t| t.timestamp_millis())
                .or(tail.at);
            any = true;
        }
        // a window inside one long line holds nothing to go by
        (asked || seen && any || widest).then_some(tail)
    })
}

/// Whether the model has something to do after this line: a prompt, a
/// response that calls, or a call's result.
fn to_do(e: &Value) -> bool {
    match e["type"].as_str() {
        Some("USER_INPUT") => true,
        Some("PLANNER_RESPONSE") => e["tool_calls"].as_array().is_some_and(|c| !c.is_empty()),
        _ => e["source"] == "MODEL" && e["status"] == "DONE",
    }
}
