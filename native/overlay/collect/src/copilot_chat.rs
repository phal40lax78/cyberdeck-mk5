//! VS Code's local Copilot chats: the inline and the terminal one, older
//! versions', and Local picked by hand. Nothing says one is open, so none
//! gets a row; what it did is still told ([crate::actions_feed]). The Rust
//! host's own, as [crate::copilot_cli] is. Nothing is ever written under VS
//! Code's folder.
//!
//! A chat has two files under `workspaceStorage/<hash>/`: its transcript,
//! `GitHub.copilot-chat/transcripts/<id>.jsonl`, and
//! `chatSessions/<id>.jsonl`, which for a window with no folder is in
//! `globalStorage/emptyWindowChatSessions/`. It is listed while either was
//! written within two hours.

use crate::background::read_new;
use crate::live_chats::{Dialect, Live};
use crate::types::Pass;
use crate::words::format_title;
use chatq_core::agysums::from_file_uri;
use chatq_core::fsx::list_dir;
use chrono::NaiveDateTime;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// the folders are listed anew this often, not every pass
const LIST_MS: i64 = 10_000;
/// a chat not written for this long is not listed
const FRESH: Duration = Duration::from_secs(2 * 60 * 60);
/// how far into a file its first prompt is looked for
const HEAD_MAX: u64 = 1024 * 1024;

/// The chats at the last listing, and the names read.
#[derive(Default)]
pub struct CopilotChatState {
    /// VS Code's user folder, stood in for by the tests; None: the machine's
    user: Option<PathBuf>,
    /// when last listed ([Pass::mono_ms])
    listed: Option<i64>,
    chats: Vec<Live>,
    /// by sid
    titles: HashMap<String, Title>,
}

/// One of a chat's files as listed.
struct Seen {
    at: SystemTime,
    path: PathBuf,
    /// the `workspaceStorage` folder it is in
    storage: Option<PathBuf>,
}

/// The listing, every [LIST_MS]. With no store it is the one failed listing.
pub fn refresh(st: &mut CopilotChatState, pass: &Pass) {
    if st.listed.is_some_and(|at| pass.mono_ms - at < LIST_MS) {
        return;
    }
    st.listed = Some(pass.mono_ms);
    st.chats.clear();
    let user = st.user.clone().unwrap_or_else(crate::paths::code_user);
    // two folders' transcripts of one time: the first listed stands
    let Ok(folders) = list_dir(&user.join("workspaceStorage")) else {
        st.titles.clear();
        return;
    };
    let (mut transcripts, mut sessions) = (BTreeMap::new(), BTreeMap::new());
    for f in folders {
        let dir = f.path();
        let told = dir.join("GitHub.copilot-chat/transcripts");
        look(&told, Some(&dir), &mut transcripts);
        look(&dir.join("chatSessions"), Some(&dir), &mut sessions);
    }
    let empty = user.join("globalStorage/emptyWindowChatSessions");
    look(&empty, None, &mut sessions);
    let since = SystemTime::from(pass.now) - FRESH;
    let fresh: BTreeSet<&String> = transcripts
        .iter()
        .chain(&sessions)
        .filter(|(_, s)| s.at >= since)
        .map(|(sid, _)| sid)
        .collect();
    for sid in fresh {
        let (transcript, session) = (transcripts.get(sid), sessions.get(sid));
        let storage = [transcript, session]
            .into_iter()
            .flatten()
            .find_map(|s| s.storage.as_deref());
        let title = st.titles.entry(sid.clone()).or_default().look(
            transcript.map(|s| s.path.as_path()),
            session.map(|s| s.path.as_path()),
        );
        st.chats.push(Live {
            sid: sid.clone(),
            dialect: Dialect::CopilotChat,
            path: transcript.map(|s| s.path.clone()).unwrap_or_default(),
            others: session.map(|s| s.path.clone()).into_iter().collect(),
            cwd: storage.map(folder).unwrap_or_default(),
            // no program's start is known: an edit ages out by its own time
            since: NaiveDateTime::MIN,
            title,
        });
    }
    st.titles
        .retain(|sid, _| st.chats.iter().any(|c| c.sid == *sid));
}

impl CopilotChatState {
    /// Over a VS Code user folder of the caller's own.
    pub fn at(user: PathBuf) -> CopilotChatState {
        CopilotChatState {
            user: Some(user),
            ..CopilotChatState::default()
        }
    }

    /// The listed chats as [crate::actions_feed] reads them.
    pub fn live(&self) -> Vec<Live> {
        self.chats.clone()
    }
}

/// `<sid>.jsonl` under `dir` into `into`, the newest of a sid standing.
fn look(dir: &Path, storage: Option<&Path>, into: &mut BTreeMap<String, Seen>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(sid) = name.strip_suffix(".jsonl") else {
            continue;
        };
        let Ok(at) = e.metadata().and_then(|m| m.modified()) else {
            continue;
        };
        if into.get(sid).is_none_or(|s| s.at < at) {
            let seen = Seen {
                at,
                path: e.path(),
                storage: storage.map(Path::to_path_buf),
            };
            into.insert(sid.to_string(), seen);
        }
    }
}

/// The folder a `workspaceStorage` entry is for; "" where its
/// `workspace.json` names none on this PC.
fn folder(storage: &Path) -> String {
    let path = fs::read(storage.join("workspace.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| {
            let uri = v["folder"].as_str().filter(|u| u.starts_with("file:"))?;
            from_file_uri(uri)
        })
        .unwrap_or_default();
    if cfg!(windows) {
        path
    } else {
        path.replace('\\', "/")
    }
}

/// A chat's name: the one VS Code gave it, else its first prompt.
#[derive(Default)]
struct Title {
    /// how far the `chatSessions` file was read for a name
    read: u64,
    given: String,
    first: String,
}

impl Title {
    fn look(&mut self, transcript: Option<&Path>, session: Option<&Path>) -> String {
        if let Some(path) = session
            && let Ok(mut f) = File::open(path)
        {
            // the file is sometimes rewritten shorter
            if f.metadata().is_ok_and(|m| m.len() < self.read) {
                self.read = 0;
            }
            let given = &mut self.given;
            let words: [&[u8]; 1] = [b"\"customTitle\""];
            // a file that will not read keeps what it said
            let _ = read_new(&mut f, &mut self.read, u64::MAX, &words, &mut |l| {
                if let Some(t) = named(l) {
                    *given = t;
                }
            });
        }
        if self.given.is_empty() && self.first.is_empty() {
            let first = transcript.into_iter().chain(session).find_map(first_prompt);
            self.first = first.unwrap_or_default();
        }
        let name = if self.given.is_empty() {
            &self.first
        } else {
            &self.given
        };
        format_title(name, 80)
    }
}

/// The name a `chatSessions` line gives: the whole chat's, or one set.
fn named(line: &str) -> Option<String> {
    let v: Value = serde_json::from_str(line).ok()?;
    let title = match v["kind"].as_u64()? {
        0 => &v["v"]["customTitle"],
        1 if v["k"] == json!(["customTitle"]) => &v["v"],
        _ => return None,
    };
    title.as_str().map(str::to_string)
}

/// The first prompt in either file.
fn first_prompt(path: &Path) -> Option<String> {
    for line in BufReader::new(File::open(path).ok()?.take(HEAD_MAX)).split(b'\n') {
        let Ok(v) = serde_json::from_slice::<Value>(&line.ok()?) else {
            continue;
        };
        let text = match v["kind"].as_u64() {
            None if v["type"] == "user.message" => &v["data"]["content"],
            Some(0) => &v["v"]["requests"][0]["message"]["text"],
            Some(2) if v["k"] == json!(["requests"]) => &v["v"][0]["message"]["text"],
            _ => continue,
        };
        if let Some(t) = text.as_str() {
            return Some(t.to_string());
        }
    }
    None
}
