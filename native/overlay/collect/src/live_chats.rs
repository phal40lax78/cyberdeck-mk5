//! The running chats whose records [crate::actions_feed] reads, in one shape
//! whatever their provider. Claude's are put together here from the session
//! registry's entries; the others' by their own modules,
//! [crate::copilot_cli], [crate::codex_live] and [crate::agy_live], whose
//! rows are made and placed here, and [crate::copilot_chat], whose chats
//! get none.

use crate::background::{entry_start, instant_of_filetime};
use crate::copilot_cli::{HEAD_MAX, WINDOW, WINDOW_MAX};
use crate::types::{CiMap, CiSet, Entry, Env, Proc, Row, Seams, TextState};
use crate::unread::is_code;
use crate::words::{cap_prompt, format_title, project_leaf, state_text, state_words};
use chatq_core::json::{eq_str, to_ps_string};
use chatq_core::live::procs::start_of;
use chatq_core::time::Instant;
use chrono::NaiveDateTime;
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// How a chat's record is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    Claude,
    Codex,
    Agy,
    CopilotCli,
    CopilotChat,
}

/// One running chat and what it writes.
#[derive(Clone, Debug)]
pub struct Live {
    pub sid: String,
    pub dialect: Dialect,
    /// its record
    pub path: PathBuf,
    /// and its sub-agents', where they have their own; Claude's are found
    /// under the record's folder
    pub others: Vec<PathBuf>,
    pub cwd: String,
    /// its program's start, local wall-clock
    pub since: NaiveDateTime,
    /// for a chat with no row, its name; "" where a row tells it
    pub title: String,
}

/// Claude's: the entries whose transcript is found, each sid once, with the
/// earliest start of its processes.
pub fn claude(entries: &[Entry], texts: &TextState, seams: &Seams, env: &Env) -> Vec<Live> {
    let mut procs = None;
    let mut chats: CiMap<Live> = CiMap::new();
    for e in entries {
        let Some(path) = texts
            .text
            .get(&e.session_id)
            .and_then(|t| t.path.clone())
            .filter(|p| !p.as_os_str().is_empty())
        else {
            continue;
        };
        let since = entry_start(e, &mut procs, seams, env.zone);
        match chats.get_mut(&e.session_id) {
            Some(c) => c.since = c.since.min(since),
            None => {
                chats.insert(
                    e.session_id.clone(),
                    Live {
                        sid: e.session_id.clone(),
                        dialect: Dialect::Claude,
                        path,
                        others: Vec::new(),
                        cwd: e.cwd.clone(),
                        since,
                        title: String::new(),
                    },
                );
            }
        }
    }
    chats.values().cloned().collect()
}

// ---------------------------------------------------------------- the rows

/// An open chat as its row tells it, whatever the provider.
pub(crate) struct Open<'a> {
    pub provider: &'static str,
    pub sid: &'a str,
    /// `waiting`, `busy` or `idle`
    pub status: &'a str,
    pub cwd: &'a str,
    pub title: &'a str,
    pub prompt: Option<&'a str>,
    pub detail: Option<&'a str>,
    pub since: Option<i64>,
    pub pids: &'a [u32],
    /// `where`: `vscode` or `terminal`
    pub place: &'a str,
    /// its record
    pub path: &'a Path,
}

/// The row of one open chat, its age told at `age_now`.
pub(crate) fn session_row(c: &Open, unread: &CiSet, age_now: Instant, env: &Env) -> Row {
    let rank = match c.status {
        "waiting" => 0,
        "busy" => 1,
        _ => 3,
    };
    let row = json!({
        "key": format!("s:{}", c.sid), "kind": "session", "provider": c.provider,
        "status": c.status, "chat": c.status, "rank": rank,
        "project": project_leaf(c.cwd, env.fl),
        "title": format_title(c.title, 80),
        "prompt": c.prompt.map(cap_prompt),
        "promptKind": c.prompt.map(|_| "user"),
        "detail": c.detail, "since": c.since, "sessionId": c.sid, "pids": c.pids,
        "cwd": c.cwd, "job": null, "order": 0, "stateText": "",
        "where": c.place, "unread": unread.contains_key(c.sid),
        "mode": null, "titled": true, "path": c.path.to_string_lossy(),
    });
    let Value::Object(mut row) = row else {
        unreachable!("an object literal")
    };
    tell(&mut row, age_now, env);
    row
}

/// The row's words, again after what they are made of changed.
fn tell(row: &mut Row, age_now: Instant, env: &Env) {
    let text = state_text(row, age_now, env.zone);
    row.insert("stateText".into(), text.into());
    let words = state_words(row);
    row.insert("stateWords".into(), words.into());
}

/// `mine` (the open chats that are not Claude's, every provider's together)
/// put among `chats`, which come sorted and keep their order: by rank, then
/// the newer since, the older at rank 0. A chat is its provider's and its
/// id. One a running job's row already shows is left out; any other job of
/// one rides on the chat's own row, on the rank and words rule of
/// [crate::rows::rows], and its row goes, as does a job's watch tab's, whose
/// `watchJob` and `ended` the chat's row takes. The ages are told at
/// `age_now`.
pub fn placed(mut chats: Vec<Row>, mut mine: Vec<Row>, age_now: Instant, env: &Env) -> Vec<Row> {
    let key = |r: &Row| {
        let (provider, sid) = (r.get("provider"), r.get("sessionId"));
        format!("{}\n{}", to_ps_string(provider), to_ps_string(sid))
    };
    let mut running = CiSet::new();
    for r in &chats {
        if eq_str(r.get("kind"), "job") && eq_str(r.get("status"), "running") {
            running.insert(key(r), ());
        }
    }
    mine.retain(|r| !running.contains_key(&key(r)));
    let mut ours: CiMap<usize> = CiMap::new();
    for (i, r) in mine.iter().enumerate() {
        ours.insert(key(r), i);
    }
    let num = |r: &Row, k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    chats.retain(|r| {
        let Some(&i) = ours.get(&key(r)) else {
            return true;
        };
        let m = &mut mine[i];
        if eq_str(r.get("kind"), "session") {
            // a click still opens the job's tab, and how the job ended is
            // still told
            for k in ["watchJob", "ended"] {
                if let Some(v) = r.get(k) {
                    m.insert(k.into(), v.clone());
                }
            }
            tell(m, age_now, env);
            return false;
        }
        if !eq_str(r.get("kind"), "job") {
            return true;
        }
        // job rows come by rank: the first one's is the badge
        if m.get("job").is_none_or(Value::is_null) {
            m.insert("job".into(), r.get("job").cloned().unwrap_or(Value::Null));
        }
        if num(r, "rank") < num(m, "rank") {
            m.insert("rank".into(), r["rank"].clone());
            m.insert("status".into(), r["status"].clone());
        }
        tell(m, age_now, env);
        false
    });
    let order = |a: &Row, b: &Row| -> Ordering {
        let rank = num(a, "rank");
        let newer = num(b, "since").total_cmp(&num(a, "since"));
        rank.total_cmp(&num(b, "rank"))
            .then(if rank == 0.0 { newer.reverse() } else { newer })
    };
    mine.sort_by(order);
    let mut mine = mine.into_iter().peekable();
    let mut out = Vec::new();
    for c in chats {
        while let Some(m) = mine.next_if(|m| order(m, &c) == Ordering::Less) {
            out.push(m);
        }
        out.push(c);
    }
    out.extend(mine);
    out
}

/// One entry a process, as [crate::unread::update_unread] takes them; pid 0
/// where none was found.
pub(crate) fn entries_of(sid: &str, status: &str, pids: &[u32]) -> Vec<Entry> {
    let pids = if pids.is_empty() { &[0] } else { pids };
    pids.iter()
        .map(|&p| Entry {
            pid: p as i32,
            session_id: sid.to_string(),
            status: status.to_string(),
            ..Entry::default()
        })
        .collect()
}

// ------------------------------------------------------ who holds a chat

/// Which processes have a file open: [chatq_core::fsx::holders], or a
/// test's.
pub type Holders = fn(&Path) -> Vec<u32>;

/// The program behind an open chat. Asked once, when the chat is first seen
/// open: Restart Manager is nothing to ask every pass.
#[derive(Clone, Debug, Default)]
pub(crate) struct Program {
    pub pids: Vec<u32>,
    /// when the oldest of them started
    pub born: Option<Instant>,
    /// one of them is Code's own child, an extension's: one in a terminal
    /// inside VS Code has a shell between; None where none was found
    pub code: Option<bool>,
}

/// The program that has `file` open. `procs` is the table of one read, listed
/// for the first chat that asks.
pub(crate) fn program(
    file: &Path,
    holders: Option<Holders>,
    procs: &mut Option<Vec<Proc>>,
    seams: &Seams,
) -> Program {
    let mut pids = holders.unwrap_or(chatq_core::fsx::holders)(file);
    if pids.is_empty() {
        return Program::default();
    }
    pids.sort_unstable();
    let table = procs.get_or_insert_with(|| (seams.procs)().unwrap_or_default());
    let find = |pid: u32| table.iter().find(|p| p.pid == pid);
    let born = pids
        .iter()
        .filter_map(|&p| find(p).and_then(|p| p.created).or_else(|| start_of(p)))
        .min()
        .and_then(instant_of_filetime);
    let code = pids.iter().any(|&p| {
        find(p)
            .and_then(|p| find(p.parent))
            .is_some_and(|p| is_code(&p.name))
    });
    Program {
        pids,
        born,
        code: Some(code),
    }
}

/// The ids a folder's `<id>.lock` files name, sorted. None of them is opened.
pub(crate) fn lock_ids(dir: &Path) -> Vec<String> {
    let Ok(files) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = files
        .flatten()
        .filter_map(|f| {
            let name = f.file_name();
            let id = name.to_str()?.strip_suffix(".lock")?;
            (!id.is_empty() && !id.starts_with('.')).then(|| id.to_string())
        })
        .collect();
    ids.sort_unstable();
    ids
}

/// The open chat a sub-agent's belongs under: up `parents` (each open chat's
/// parent, by id, '' where none) for as long as the parent is open too.
pub(crate) fn top_of<'a>(sid: &'a str, parents: &'a HashMap<String, String>) -> &'a str {
    let mut at = sid;
    // bounded: two records naming each other would go round
    for _ in 0..8 {
        match parents.get(at) {
            Some(p) if parents.contains_key(p) => at = p,
            _ => break,
        }
    }
    at
}

// ------------------------------------------------------------ the records

/// `read` of the end of a file of `len` bytes: a tail of [WINDOW], widened
/// fourfold until it answers, as [crate::copilot_cli] widens its own. It is
/// given the bytes, where they start and whether no wider read comes.
pub(crate) fn widening<T>(
    path: &Path,
    len: u64,
    mut read: impl FnMut(&[u8], u64, bool) -> Option<T>,
) -> Option<T> {
    let mut f = File::open(path).ok()?;
    let mut window = WINDOW;
    loop {
        let from = len.saturating_sub(window);
        f.seek(SeekFrom::Start(from)).ok()?;
        let mut bytes = Vec::new();
        (&mut f).take(window).read_to_end(&mut bytes).ok()?;
        let widest = from == 0 || window >= WINDOW_MAX;
        let got = read(&bytes, from, widest);
        if got.is_some() || widest {
            return got;
        }
        window *= 4;
    }
}

/// The lines of `bytes` that parse, each with its text: a cut first line and
/// a half-written last one do not.
pub(crate) fn lines(bytes: &[u8]) -> impl Iterator<Item = (Value, &[u8])> {
    bytes
        .split(|&b| b == b'\n')
        .filter_map(|l| Some((serde_json::from_slice(l).ok()?, l)))
}

/// The first line of a record.
pub(crate) fn first_line(path: &Path) -> Option<Value> {
    let mut line = Vec::new();
    BufReader::new(File::open(path).ok()?.take(HEAD_MAX))
        .read_until(b'\n', &mut line)
        .ok()?;
    serde_json::from_slice(&line).ok()
}

/// A record's RFC 3339 time.
pub(crate) fn time_of(v: &Value) -> Option<Instant> {
    Some(
        chrono::DateTime::parse_from_rfc3339(v.as_str()?)
            .ok()?
            .to_utc(),
    )
}
