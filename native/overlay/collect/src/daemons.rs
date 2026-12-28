//! What a chat has out, one by one: its agents, workflows and background
//! commands, for the marks on its row and the list on its card. The Rust
//! host's own; PowerShell counts them on an idle chat alone.
//!
//! The pass ([crate::background::update_work]) says only what is out, by id:
//! row key `daemons`, [Daemon]s, a chat in its turn too. What each is called,
//! its model and its context are read from the transcripts when a card asks
//! ([card]), on the card's thread, so the host's loop never waits on them.
//!
//! A foreground agent has no start in the chat's transcript, only its call
//! with no result yet: [Foreground] finds it by the agent's own
//! `subagents/agent-<id>.meta.json`, which names that call.

use crate::background::{Start, TaskKind};
use crate::card::secrets::hide_secrets;
use crate::card::words::limit_text;
use crate::tail::{net_trim, squash};
use crate::types::{CiMap, Env};
use crate::words::model_words;
use chatq_core::fsx::list_dir;
use chatq_core::live::background::{file_time, wall_of};
use chatq_core::time::{Flavour, Instant};
use chrono::{DateTime, NaiveDateTime, Utc};
use regex::bytes::Regex;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

/// One thing a chat has out, as its row carries it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Daemon {
    pub id: String,
    /// `agent`, `workflow`, `shell` or `task`
    pub kind: &'static str,
    /// epoch ms
    pub since: Option<i64>,
}

impl Daemon {
    pub fn of(s: &Start) -> Daemon {
        Daemon {
            id: s.id.clone(),
            kind: s.kind.as_str(),
            since: s.at.map(|a| a.timestamp_millis()),
        }
    }
}

// ---------------------------------------------------------------- reading back

/// The windows a transcript is read back in, from its end.
const WINDOWS: [u64; 4] = [256 * 1024, 2 * 1024 * 1024, 8 * 1024 * 1024, NAME_BACK];
/// How far back a foreground agent's call is looked for: a pass's own reading
/// ([crate::background]'s SCAN_MAX).
pub(crate) const CALL_BACK: u64 = 8 * 1024 * 1024;
/// How far back a command's start is, once a command.
const NAME_BACK: u64 = 32 * 1024 * 1024;

/// The newest whole line before `end` that holds one of `needles`, and where
/// it starts; None with none in the `max` bytes before `end`.
pub(crate) fn find_back(
    path: &Path,
    end: u64,
    needles: &[String],
    max: u64,
) -> Option<(u64, String)> {
    let any: Vec<String> = needles.iter().map(|n| regex::escape(n)).collect();
    let any = Regex::new(&any.join("|")).ok()?;
    let mut f = File::open(path).ok()?;
    let end = end.min(f.metadata().ok()?.len());
    for size in WINDOWS.into_iter().filter(|&w| w <= max) {
        let take = size.min(end);
        let from = end - take;
        f.seek(SeekFrom::Start(from)).ok()?;
        let mut buf = Vec::with_capacity(take as usize);
        f.by_ref().take(take).read_to_end(&mut buf).ok()?;
        if let Some(hit) = any.find_iter(&buf).last() {
            let start = buf[..hit.start()].iter().rposition(|&b| b == b'\n');
            let stop = buf[hit.end()..]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(buf.len(), |p| hit.end() + p);
            // a line the window cuts is read whole in the next one
            if start.is_some() || from == 0 {
                let s = start.map_or(0, |p| p + 1);
                let line = String::from_utf8_lossy(&buf[s..stop]).into_owned();
                return Some((from + s as u64, line));
            }
        }
        if from == 0 {
            break;
        }
    }
    None
}

// ---------------------------------------------------------------- foreground agents

/// How long an agent whose call is not in the transcript yet is asked again.
const UNWRITTEN_MS: i64 = 60_000;

/// What is known of an agent that no start in the transcript names.
enum Seen {
    /// it ended, or was never a foreground one: not asked again
    Over,
    /// its call had no result when the transcript was this long
    Runs(u64),
}

/// The foreground agents, by their `meta.json`.
#[derive(Default)]
pub struct Foreground {
    seen: HashMap<PathBuf, Seen>,
}

impl Foreground {
    /// The agents a chat in its turn waits for: each whose call in `main` has
    /// no result yet. `dir` is the chat's own folder, `since` its process
    /// start; `known` are the starts the transcript itself tells of.
    pub fn running(
        &mut self,
        main: &Path,
        dir: &Path,
        known: &CiMap<Start>,
        since: NaiveDateTime,
        now: Instant,
        env: &Env,
    ) -> Vec<Daemon> {
        let Ok(entries) = list_dir(&dir.join("subagents")) else {
            return Vec::new();
        };
        if self.seen.len() > 4096 {
            self.seen.clear();
        }
        let mut out = Vec::new();
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(id) = name
                .strip_prefix("agent-")
                .and_then(|n| n.strip_suffix(".meta.json"))
            else {
                continue;
            };
            let path = e.path();
            if known.contains_key(id) || matches!(self.seen.get(&path), Some(Seen::Over)) {
                continue;
            }
            // nothing written yet: it is only starting
            let Some((_, wrote)) = file_time(&path.with_file_name(format!("agent-{id}.jsonl")))
            else {
                continue;
            };
            let began = e.metadata().and_then(|m| m.modified()).ok();
            let began = began.map(DateTime::<Utc>::from);
            let len = fs::metadata(main).map_or(0, |m| m.len());
            let call = Some(wrote)
                .filter(|&w| wall_of(w, env.zone) >= since)
                .and_then(|_| call_of(&path));
            let runs = match (call, self.seen.get(&path)) {
                (None, _) => Some(false),
                (Some(_), Some(Seen::Runs(at))) if *at == len => Some(true),
                (Some(c), _) => waits(main, &c),
            };
            match runs {
                Some(true) => {
                    self.seen.insert(path, Seen::Runs(len));
                    out.push(Daemon {
                        id: id.to_string(),
                        kind: TaskKind::Agent.as_str(),
                        since: began.map(|b| b.timestamp_millis()),
                    });
                }
                Some(false) => {
                    self.seen.insert(path, Seen::Over);
                }
                // the call is not written yet, or too far back to say
                None if began.is_none_or(|b| (now - b).num_milliseconds().abs() > UNWRITTEN_MS) => {
                    self.seen.insert(path, Seen::Over);
                }
                None => {}
            }
        }
        out.sort_by_key(|d| d.since);
        out
    }
}

/// The call a running agent answers, by its `meta.json`: None for one that
/// finished, and for an agent's own agent, whose call is not in the chat's
/// transcript.
fn call_of(meta: &Path) -> Option<String> {
    let m: Value = serde_json::from_slice(&fs::read(meta).ok()?).ok()?;
    if m["finished"] == true || m["spawnDepth"].as_i64().is_some_and(|d| d > 1) {
        return None;
    }
    m["toolUseId"].as_str().map(str::to_string)
}

/// Whether `call` has no result yet in `main`; None where neither is found.
fn waits(main: &Path, call: &str) -> Option<bool> {
    let needles = [
        format!("\"tool_use_id\":\"{call}\""),
        format!("\"id\":\"{call}\""),
    ];
    let mut end = u64::MAX;
    // Claude Code's other records may name a call too: passed over
    for _ in 0..32 {
        let (start, line) = find_back(main, end, &needles, CALL_BACK)?;
        let o: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        match o["type"].as_str() {
            Some("user") => return Some(false),
            Some("assistant") => return Some(true),
            _ => end = start,
        }
    }
    None
}

// ---------------------------------------------------------------- the card's part

/// The names found, by transcript and id: a start is never written twice, so
/// each is looked for once, found or not.
static NAMES: LazyLock<Mutex<HashMap<String, Option<String>>>> = LazyLock::new(Default::default);

/// The card's `Daemons`: `{Chat: {Model, Tokens}, List: [{Id, Kind, Name,
/// Model, Tokens, Since}]}`, from the row's `daemons`. None with none out.
/// `Tokens` is what the last answer had in its context.
pub fn card(row: &Value, main: &Path, fl: Flavour) -> Option<Value> {
    let out = row["daemons"].as_array().filter(|a| !a.is_empty())?;
    let dir = chatq_core::live::background::session_dir(main).join("subagents");
    let list: Vec<Value> = out
        .iter()
        .map(|d| {
            let id = d["id"].as_str().unwrap_or_default();
            let kind = d["kind"].as_str().unwrap_or_default();
            let (name, ctx) = if kind == TaskKind::Agent.as_str() {
                let meta = fs::read(dir.join(format!("agent-{id}.meta.json"))).ok();
                let meta: Value = meta
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or(Value::Null);
                // before its first answer, the model it was asked for
                let asked = meta["model"].as_str().map(|m| (m.to_string(), None));
                let said = context(&dir.join(format!("agent-{id}.jsonl")), true)
                    .map(|(m, t)| (m, Some(t)));
                (
                    meta["description"].as_str().map(str::to_string),
                    said.or(asked),
                )
            } else {
                (named(main, &dir, id), None)
            };
            let name = name.map(|n| {
                limit_text(net_trim(&squash(&hide_secrets(&n, fl))), 80, true).to_string()
            });
            json!({
                "Id": id, "Kind": kind, "Name": name,
                "Model": ctx.as_ref().map(|c| model_words(&c.0)),
                "Tokens": ctx.and_then(|c| c.1),
                "Since": d["since"],
            })
        })
        .collect();
    let chat = context(main, false).map(|(m, t)| json!({"Model": model_words(&m), "Tokens": t}));
    Some(json!({"Chat": chat, "List": list}))
}

/// A transcript's last answer: its model, and the tokens in its context.
/// `side`: an agent's own transcript, whose every line is a side chain's.
fn context(path: &Path, side: bool) -> Option<(String, i64)> {
    let mut end = u64::MAX;
    for _ in 0..32 {
        let (start, line) = find_back(path, end, &["\"usage\":{".to_string()], CALL_BACK)?;
        end = start;
        let o: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        if let Some(said) = answer_of(&o, side) {
            return Some(said);
        }
    }
    None
}

/// What a record says as an answer: its model and the tokens in its context.
pub(crate) fn answer_of(o: &Value, side: bool) -> Option<(String, i64)> {
    let m = &o["message"];
    let model = m["model"].as_str().unwrap_or_default();
    // Claude Code's own notes (an API error) are by no model
    if o["type"] != "assistant"
        || !m["usage"].is_object()
        || model.is_empty()
        || model == "<synthetic>"
        || (o["isSidechain"] == true && !side)
    {
        return None;
    }
    let n = |k: &str| m["usage"][k].as_i64().unwrap_or(0);
    let tokens = n("input_tokens")
        + n("cache_creation_input_tokens")
        + n("cache_read_input_tokens")
        + n("output_tokens");
    Some((model.to_string(), tokens))
}

/// What a command, a Monitor or a workflow is called ([start_name]), kept.
fn named(main: &Path, agents: &Path, id: &str) -> Option<String> {
    let key = format!("{}|{id}", main.display());
    let lock = || NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = lock().get(&key) {
        return n.clone();
    }
    let own = [
        format!("\"backgroundTaskId\":\"{id}\""),
        format!("\"taskId\":\"{id}\""),
    ];
    // else a command one of the chat's agents started, the newest first
    let name = start_name(main, id, &own).or_else(|| {
        let mut logs: Vec<_> = list_dir(agents)
            .ok()?
            .into_iter()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
            .filter_map(|p| Some((file_time(&p)?.1, p)))
            .collect();
        logs.sort_by_key(|l| std::cmp::Reverse(l.0));
        logs.iter()
            .take(64)
            .find_map(|(_, p)| start_name(p, id, &[format!("ID: {id}")]))
    });
    let mut names = lock();
    if names.len() > 256 {
        names.clear();
    }
    names.insert(key, name.clone());
    name
}

/// The words of `id`'s start in `path`, the newest of the lines `needles`
/// find that is one: the result's own, else its call's description, else the
/// command itself.
fn start_name(path: &Path, id: &str, needles: &[String]) -> Option<String> {
    let word = |v: &Value, keys: &[&str]| {
        keys.iter()
            .filter_map(|k| v[*k].as_str())
            .find(|s| !s.trim().is_empty())
            .map(str::to_string)
    };
    let mut end = u64::MAX;
    // Claude Code names a task again as it goes on (a `task_status` after
    // each compaction, a request's copy): passed over
    for _ in 0..32 {
        let (at, line) = find_back(path, end, needles, NAME_BACK)?;
        end = at;
        let o: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        let Some(call) = start_call(&o, id) else {
            continue;
        };
        if let Some(w) = word(&o["toolUseResult"], &["description", "workflowName"]) {
            return Some(w);
        }
        let (_, line) = find_back(path, at, &[format!("\"id\":\"{call}\"")], NAME_BACK)?;
        let o: Value = serde_json::from_str(&line).ok()?;
        let made = o["message"]["content"]
            .as_array()?
            .iter()
            .find(|c| c["id"] == call)?;
        return word(&made["input"], &["description", "name", "command"]);
    }
    None
}

/// The call that started `id`, where the line is its start: the chat's own
/// result that holds the id, or a result in an agent's transcript that says
/// so in Claude Code's words ("" for a result that names no call).
fn start_call(o: &Value, id: &str) -> Option<String> {
    if o["type"] != "user" {
        return None;
    }
    let own = &o["toolUseResult"];
    let own = own["backgroundTaskId"] == id || own["taskId"] == id;
    let none = Vec::new();
    let results = o["message"]["content"].as_array().unwrap_or(&none);
    let said = results.iter().find(|c| {
        let text = c["content"].as_str().or(c["content"][0]["text"].as_str());
        text.is_some_and(|t| t.contains(id) && (own || t.starts_with("Command ")))
    });
    let call = said.or(results.first().filter(|_| own));
    match call {
        Some(c) => Some(c["tool_use_id"].as_str().unwrap_or_default().to_string()),
        None => own.then(String::new),
    }
}
