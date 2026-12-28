//! A chat at work that has gone quiet, the Rust host's own: the row key
//! `quiet` (`{since, call, at}`), on a `session` or `job` row that is busy
//! or running while neither its records have been written nor a call it has
//! open could still be taking its time. Every surface draws it from that key
//! alone; status, rank, order, counts and alerts stay as they are. Silence
//! and a call's limit count from no earlier than when the chat entered the
//! state it is in, and a chat that waits for an answer is never quiet.

use crate::card::tail::{Step, read_open_calls};
use crate::card::words::{call_label, card_arg, tool_name};
use crate::live_chats::{Dialect, Live};
use crate::types::{Env, JobView, Row, TextState};
use chatq_core::askhook::leftovers;
use chatq_core::fsx::list_dir;
use chatq_core::json::{get, to_ps_string, truthy};
use chatq_core::permitlive;
use chatq_core::runenv::RUN_ENV;
use chatq_core::time::date_of_in;
use chrono::DateTime;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

// The limits, measured on 1,262 real transcripts: with no call open a gap
// over 5 minutes is 39 in 74,227; over 2 minutes in a file tool, about 10 in
// 31,000.
const NO_CALL: i64 = 5 * 60_000;
const FILES: i64 = 2 * 60_000;
const OTHER: i64 = 5 * 60_000;
/// A shell command of another provider's, whose own limit is not read.
const SHELL: i64 = 10 * 60_000;
/// Claude Code's own limit for a command that names none.
const CLAUDE_SHELL: i64 = 120_000;
const GRACE: i64 = 15_000;
/// A record written within this is not read at all.
const LOOK: i64 = 2 * 60_000;
/// A pass this long after the one before: the PC slept.
const SLEPT: i64 = 60_000;
/// What a record's newest time stamp is looked for in.
const STAMPED: u64 = 65_536;
/// The window a record's open calls are looked for in, and the most it grows
/// to while no line in it bounds the open batch.
const WINDOW: usize = 262_144;
const MOST: usize = 4_194_304;
/// The silence asked of a chat whose open batch has no bound within [MOST].
const UNBOUNDED: i64 = 10 * 60_000;
/// A sub-agent's record written longer ago than this says nothing of calls
/// still running, and only so many of the newest are read.
const SUB_PAST: i64 = 3_600_000;
const SUBS: usize = 48;

/// What one file said when it was last read.
struct Kept<T> {
    len: u64,
    written: Option<SystemTime>,
    said: T,
}

/// A record's open calls, and whether all of the open batch was in the
/// window they were read from.
#[derive(Clone)]
struct Opens {
    steps: Vec<Step>,
    bounded: bool,
}

/// What is kept of one row's chat, while the row is there.
#[derive(Default)]
struct Chat {
    /// the row was last seen neither busy nor running
    rested: bool,
    /// the pass that first saw it at work after that
    entered: Option<i64>,
    stamps: HashMap<PathBuf, Kept<Option<i64>>>,
    opens: HashMap<PathBuf, Kept<Opens>>,
}

#[derive(Default)]
pub struct QuietState {
    last_pass: Option<i64>,
    /// no silence counts from before this: the first pass after a sleep
    floor: i64,
    /// by row key
    chats: HashMap<String, Chat>,
    /// Claude's `settings.json` by its write time: the default limit it sets
    settings: Option<(SystemTime, Option<i64>)>,
    /// the chats of the user's own with a request waiting, read once a pass
    asking: Option<HashSet<String>>,
    /// the files opened or read so far, for the tests
    reads: u64,
}

/// One file of a chat, as it was listed.
struct Listed {
    path: PathBuf,
    len: u64,
    written: Option<SystemTime>,
    /// a sub-agent's record
    sub: bool,
}

/// What a pass knows of the chats' files.
pub struct QuietIn<'a> {
    /// the open chats that are not Claude's ([crate::live_chats])
    pub live: &'a [Live],
    pub texts: &'a TextState,
    pub jobs: &'a [JobView],
    /// `data/logs`, where a queued run writes its stream
    pub logs: &'a Path,
    /// `data/permit`, a queued run's permission requests
    pub permit: &'a Path,
    /// `data/permit-live`, those of the chats you run
    pub permit_live: &'a Path,
}

enum Limit {
    Never,
    /// this much silence
    Silence(i64),
    /// this long after the call began, its own time limit
    Own(i64),
    /// a command of an open Claude chat's that names no limit
    Default,
}

fn word<'a>(row: &'a Row, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The first program a command names, past a shell that was only asked to
/// run it.
fn program(command: &str) -> String {
    let mut words = command.split_whitespace().map(|w| {
        let w = w.trim_matches(['"', '\'']);
        let leaf = w
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(w)
            .to_ascii_lowercase();
        leaf.strip_suffix(".exe")
            .map_or(leaf.clone(), str::to_string)
    });
    let Some(first) = words.next() else {
        return String::new();
    };
    if !matches!(
        first.as_str(),
        "bash" | "sh" | "zsh" | "pwsh" | "powershell" | "cmd"
    ) {
        return first;
    }
    words
        .find(|w| !w.starts_with('-') && w != "c")
        .unwrap_or(first)
}

/// The default of a command in a queued run ([RUN_ENV]).
fn queued_default() -> i64 {
    RUN_ENV
        .iter()
        .find(|e| e.0 == "BASH_DEFAULT_TIMEOUT_MS")
        .and_then(|e| e.1.parse().ok())
        .unwrap_or(CLAUDE_SHELL)
}

/// How long the call `s` may say nothing, by its tool.
fn limit(s: &Step, dialect: Dialect, queued: bool) -> Limit {
    let name = s.name.to_ascii_lowercase();
    match name.as_str() {
        // questions, and waits on something else
        "askuserquestion" | "exitplanmode" | "ask_user" | "taskoutput" | "monitor"
        | "schedulewakeup" | "workflow" | "read_powershell" | "read_bash" | "wait"
        | "wait_agent" | "write_stdin" => Limit::Never,
        "bash" | "powershell" | "run_in_terminal" | "shell" | "shell_command" | "exec_command"
        | "local_shell" | "exec" | "run_command" => {
            if matches!(
                program(&s.arg).as_str(),
                "sleep" | "start-sleep" | "timeout"
            ) {
                Limit::Never
            } else if dialect == Dialect::Claude {
                match s.timeout {
                    Some(ms) => Limit::Own(ms),
                    None if queued => Limit::Own(queued_default()),
                    None => Limit::Default,
                }
            } else {
                Limit::Own(SHELL)
            }
        }
        "read"
        | "write"
        | "edit"
        | "multiedit"
        | "notebookread"
        | "notebookedit"
        | "grep"
        | "glob"
        | "ls"
        | "apply_patch"
        | "create"
        | "create_file"
        | "insert_edit_into_file"
        | "replace_string_in_file"
        | "multi_replace_string_in_file"
        | "write_file"
        | "edit_file"
        | "view_file"
        | "write_to_file"
        | "grep_search" => Limit::Silence(FILES),
        _ => Limit::Silence(OTHER),
    }
}

/// A file's length and write time, from an opened handle: Windows may show a
/// stale time by name for a file another process holds open, as Codex does.
fn opened(path: &Path) -> Option<(File, u64, Option<SystemTime>)> {
    let f = crate::tail::open_read(path).ok()?;
    let m = f.metadata().ok()?;
    Some((f, m.len(), m.modified().ok()))
}

fn ms_of(t: SystemTime) -> i64 {
    t.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Every file under `dir`, its sub-folders too (a workflow's agents), by the
/// folder's own listing: nothing is opened. False at the first that `recent`
/// takes, the rest left unlisted.
fn under(dir: &Path, out: &mut Vec<Listed>, recent: &dyn Fn(Option<SystemTime>) -> bool) -> bool {
    let Ok(read) = list_dir(dir) else {
        return true;
    };
    for e in read {
        match e.file_type() {
            Ok(t) if t.is_dir() => {
                if !under(&e.path(), out, recent) {
                    return false;
                }
            }
            Ok(_) => {
                let Ok(m) = e.metadata() else { continue };
                let written = m.modified().ok();
                if recent(written) {
                    return false;
                }
                out.push(Listed {
                    path: e.path(),
                    len: m.len(),
                    written,
                    sub: true,
                });
            }
            Err(_) => {}
        }
    }
    true
}

/// The newest time stamp among a record's last lines. A stamp quoted in a
/// result's text is escaped, and never matches.
fn newest_stamp(f: &mut File, len: u64, now: i64) -> Option<i64> {
    let mut b = Vec::new();
    f.seek(SeekFrom::Start(len.saturating_sub(STAMPED))).ok()?;
    f.take(STAMPED).read_to_end(&mut b).ok()?;
    let t = String::from_utf8_lossy(&b);
    ["\"timestamp\":\"", "\"created_at\":\""]
        .iter()
        .flat_map(|key| {
            t.match_indices(key).filter_map(|(i, _)| {
                let v = &t[i + key.len()..];
                let v = &v[..v.find('"')?];
                Some(DateTime::parse_from_rfc3339(v).ok()?.timestamp_millis())
            })
        })
        .filter(|&ms| ms <= now)
        .max()
}

impl QuietState {
    /// Puts `quiet` on the rows that are quiet at `now`, epoch ms.
    pub fn fill(&mut self, rows: &mut [Row], i: &QuietIn, now: i64, env: &Env) {
        if self.last_pass.is_some_and(|at| now - at > SLEPT) {
            self.floor = now;
        }
        self.last_pass = Some(now);
        self.asking = None;
        let mut here = HashSet::new();
        for row in rows.iter_mut() {
            let key = word(row, "key").to_string();
            let mut chat = self.chats.remove(&key).unwrap_or_default();
            if matches!(word(row, "status"), "busy" | "running") {
                if chat.rested {
                    (chat.rested, chat.entered) = (false, Some(now));
                }
                if let Some(q) = self.of(row, &mut chat, i, now, env) {
                    row.insert("quiet".into(), q);
                }
            } else {
                (chat.rested, chat.entered) = (true, None);
            }
            here.insert(key.clone());
            self.chats.insert(key, chat);
        }
        self.chats.retain(|k, _| here.contains(k));
    }

    fn of(
        &mut self,
        row: &Row,
        chat: &mut Chat,
        i: &QuietIn,
        now: i64,
        env: &Env,
    ) -> Option<Value> {
        if !matches!(word(row, "kind"), "session" | "job")
            || row.get("background").is_some_and(Value::is_object)
        {
            return None;
        }
        let dialect = match word(row, "provider") {
            "codex" => Dialect::Codex,
            "antigravity" => Dialect::Agy,
            "copilotcli" => Dialect::CopilotCli,
            _ => Dialect::Claude,
        };
        let sid = word(row, "sessionId");
        let id = word(row, "key").strip_prefix("j:");
        let jobs: Vec<&Value> = i
            .jobs
            .iter()
            .map(|j| &j.job)
            .filter(|&j| {
                let own = |k: &str| to_ps_string(get(Some(j), k));
                id.is_some_and(|id| own("id") == id)
                    || (!sid.is_empty()
                        && own("state") == "running"
                        && own("sessionId").eq_ignore_ascii_case(sid))
            })
            .collect();
        if self.awaited(sid, &jobs, i, now, env) {
            // what it waits for is answered at some time: count from then
            chat.entered = Some(now);
            return None;
        }
        // when the chat entered the state it is in
        let floor = jobs
            .iter()
            .filter(|j| j["state"] == "running")
            .filter_map(|j| date_of_in(j.get("startedAt"), env.fl, env.zone))
            .map(|t| t.timestamp_millis())
            .chain(row.get("since").and_then(Value::as_i64))
            .chain(chat.entered)
            .fold(self.floor, i64::max);
        if now - floor <= LOOK {
            return None;
        }
        let live = i
            .live
            .iter()
            .find(|l| l.dialect == dialect && l.sid.eq_ignore_ascii_case(sid));
        // the record the card reads
        let own = Some(word(row, "path")).filter(|p| !p.is_empty());
        let record: Option<PathBuf> = match dialect {
            Dialect::Claude => i.texts.text.get(sid).and_then(|t| t.path.clone()),
            _ => None,
        }
        .or_else(|| own.map(PathBuf::from))
        .or_else(|| live.map(|l| l.path.clone()))
        .or_else(|| {
            jobs.iter()
                .filter_map(|j| j["path"].as_str())
                .find(|p| !p.is_empty())
                .map(PathBuf::from)
        })
        .filter(|p| !p.as_os_str().is_empty());

        // the chat's files, the record first: the first written within
        // [LOOK] ends the look, so a chat that writes costs one of them
        let recent = |w: Option<SystemTime>| w.is_some_and(|w| now - ms_of(w) <= LOOK);
        let mut files: Vec<Listed> = Vec::new();
        let mut listed: HashSet<PathBuf> = HashSet::new();
        let named = record
            .iter()
            .map(|p| (p.clone(), false))
            .chain(live.iter().map(|l| (l.path.clone(), false)))
            .chain(
                live.iter()
                    .flat_map(|l| l.others.iter().map(|p| (p.clone(), true))),
            )
            .chain(jobs.iter().filter_map(|j| {
                let id = j["id"].as_str()?;
                Some((i.logs.join(format!("{id}.jsonl")), false))
            }));
        for (path, sub) in named {
            if !listed.insert(path.clone()) {
                continue;
            }
            // a Codex rollout is held open, and its time by name may be old
            let m = if dialect == Dialect::Codex {
                self.reads += 1;
                opened(&path).map(|(_, len, written)| (len, written))
            } else {
                std::fs::metadata(&path)
                    .ok()
                    .map(|m| (m.len(), m.modified().ok()))
            };
            let Some((len, written)) = m else {
                // there but not to be read now: nothing is known of it
                if path.exists() {
                    return None;
                }
                continue;
            };
            if recent(written) {
                return None;
            }
            files.push(Listed {
                path,
                len,
                written,
                sub,
            });
        }
        if let Some(r) = record.as_ref().filter(|_| dialect == Dialect::Claude)
            && !under(&r.with_extension("").join("subagents"), &mut files, &recent)
        {
            return None;
        }
        // with those the folder listed, the sub-agents'
        listed.extend(files.iter().map(|f| f.path.clone()));
        chat.stamps.retain(|p, _| listed.contains(p));
        chat.opens.retain(|p, _| listed.contains(p));

        let mut last = files.iter().filter_map(|f| f.written).map(ms_of).max()?;
        // only the chat's own record and a Codex rollout are opened for their
        // stamps: any other file is as new as its listed write time
        let rollout = |p: &Path| dialect == Dialect::Codex && !p.starts_with(i.logs);
        for f in &files {
            if record.as_ref() == Some(&f.path) || rollout(&f.path) {
                last = last.max(self.stamp(chat, f, now).unwrap_or(0));
            }
        }
        let since = last.max(floor);
        if now - since <= LOOK {
            return None;
        }
        let queued = !jobs.is_empty();
        let opens = match record
            .as_ref()
            .and_then(|r| files.iter().find(|f| f.path == *r))
        {
            Some(f) => self.open_calls(chat, f, false, env)?,
            None => Opens {
                steps: Vec::new(),
                bounded: true,
            },
        };
        let mut all = opens.steps.clone();
        let mut bounded = opens.bounded;
        // a sub-agent at work has calls of its own, which may take longer
        // than the parent's - one in the background too, with no call of the
        // parent's open: those of the records written lately, the newest first.
        // Lately is since the chat entered its state, or since a call still
        // open began: an answer given late moves the first past the record.
        let began = opens.steps.iter().filter_map(|s| s.at).min();
        let past = began.map_or(floor, |b| b.min(floor)).max(now - SUB_PAST);
        let mut subs: Vec<&Listed> = files
            .iter()
            .filter(|f| f.sub && f.written.is_some_and(|w| ms_of(w) >= past))
            .collect();
        subs.sort_by_key(|f| std::cmp::Reverse(f.written));
        for f in subs.into_iter().take(SUBS) {
            let sub = self.open_calls(chat, f, dialect == Dialect::Claude, env)?;
            bounded &= sub.bounded;
            all.extend(sub.steps);
        }
        // with no call of the chat's own open, its silence is asked too
        let mut deadline = opens.steps.is_empty().then_some(since + NO_CALL);
        for s in &all {
            let own = |ms: i64| (s.at.unwrap_or(since).max(floor) + ms + GRACE).max(since + LOOK);
            let end = match limit(s, dialect, queued) {
                Limit::Never => return None,
                Limit::Silence(ms) => since + ms,
                Limit::Own(ms) => own(ms),
                Limit::Default => own(self.claude_default(env)),
            };
            deadline = deadline.max(Some(end));
        }
        if !bounded {
            deadline = deadline.max(Some(since + UNBOUNDED));
        }
        if now < deadline? {
            return None;
        }
        // the oldest open call, as the card's foot says it: the reader goes
        // from the end back, so it is the last
        let (call, at) = opens.steps.last().map_or((String::new(), None), |s| {
            let what = card_arg(&s.name, &s.arg, word(row, "cwd"), env.fl);
            let what = call_label(&s.name, &s.label, &s.arg, &what);
            let call = format!("{} {what}", tool_name(&s.name));
            (call.trim().to_string(), s.at)
        });
        Some(json!({ "since": since, "call": call, "at": at }))
    }

    /// A permission request of the chat's, or of a run in it, waits for its
    /// answer: the call it asks about is open and writes nothing. One of the
    /// user's own chats is in the files only while its hook holds it.
    fn awaited(&mut self, sid: &str, jobs: &[&Value], i: &QuietIn, now: i64, env: &Env) -> bool {
        let asking = self.asking.get_or_insert_with(|| {
            let Some(at) = DateTime::from_timestamp_millis(now) else {
                return HashSet::new();
            };
            leftovers::read_requests(i.permit_live, env.fl)
                .iter()
                .filter(|(_, r)| permitlive::is_open(r, i.permit_live, at, env.fl, env.zone))
                .map(|(_, r)| to_ps_string(get(Some(r), "session")).to_ascii_lowercase())
                .collect()
        });
        if !sid.is_empty() && asking.contains(&sid.to_ascii_lowercase()) {
            return true;
        }
        jobs.iter().filter(|j| j["state"] == "running").any(|j| {
            let run = to_ps_string(j.get("runId"));
            j["id"].as_str().is_some_and(|id| {
                leftovers::read_requests(&i.permit.join(id), env.fl)
                    .iter()
                    .any(|(_, r)| {
                        !["answer", "withdrawn", "timedOut"]
                            .iter()
                            .any(|k| truthy(get(Some(r), k)))
                            && to_ps_string(get(Some(r), "run")) == run
                    })
            })
        })
    }

    /// The limit of a command that names none, in a chat you run: the
    /// user's own `BASH_DEFAULT_TIMEOUT_MS` where the settings set one.
    fn claude_default(&mut self, env: &Env) -> i64 {
        let path = env.claude_home.join("settings.json");
        let Ok(at) = std::fs::metadata(&path).and_then(|m| m.modified()) else {
            return CLAUDE_SHELL;
        };
        if self.settings.is_none_or(|s| s.0 != at) {
            self.reads += 1;
            let set = std::fs::read(&path).ok().and_then(|b| {
                let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b);
                let v: Value = serde_json::from_slice(b).ok()?;
                let v = &v["env"]["BASH_DEFAULT_TIMEOUT_MS"];
                v.as_str()
                    .map_or_else(|| v.as_i64(), |s| s.trim().parse().ok())
                    .filter(|&ms: &i64| ms > 0)
            });
            self.settings = Some((at, set));
        }
        self.settings.and_then(|s| s.1).unwrap_or(CLAUDE_SHELL)
    }

    /// The record's newest stamp, read once while it stays as it is.
    fn stamp(&mut self, chat: &mut Chat, f: &Listed, now: i64) -> Option<i64> {
        if let Some(k) = chat.stamps.get(&f.path)
            && k.len == f.len
            && k.written == f.written
        {
            return k.said;
        }
        self.reads += 1;
        let (mut file, len, _) = opened(&f.path)?;
        let said = newest_stamp(&mut file, len, now);
        chat.stamps.insert(
            f.path.clone(),
            Kept {
                len: f.len,
                written: f.written,
                said,
            },
        );
        said
    }

    /// Every call the record's tail has open, read by the card's own reader.
    /// None where the file could not be read: nothing is known of it, so
    /// nothing is kept and the chat is not called quiet this pass.
    fn open_calls(
        &mut self,
        chat: &mut Chat,
        f: &Listed,
        sidechain: bool,
        env: &Env,
    ) -> Option<Opens> {
        if let Some(k) = chat.opens.get(&f.path)
            && k.len == f.len
            && k.written == f.written
        {
            return Some(k.said.clone());
        }
        let mut size = WINDOW;
        let said = loop {
            self.reads += 1;
            let tail = read_open_calls(&f.path, size, sidechain, env.fl, env.zone).ok()?;
            // the reader answers a file it could not open with an empty tail
            if tail.length == 0 && f.len > 0 {
                return None;
            }
            let bounded = tail.bounded || tail.length <= size as u64;
            if bounded || size >= MOST {
                break Opens {
                    steps: tail.opens,
                    bounded,
                };
            }
            size = (size * 4).min(MOST);
        };
        chat.opens.insert(
            f.path.clone(),
            Kept {
                len: f.len,
                written: f.written,
                said: said.clone(),
            },
        );
        Some(said)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::CiMap;
    use chatq_core::time::{Flavour, Zone};
    use chrono::TimeZone;
    use std::time::Duration;

    const T0: i64 = 1_765_800_000_000;
    const MIN: i64 = 60_000;

    fn env() -> Env {
        Env {
            zone: Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap()),
            ..Env::real(Flavour::Core)
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("chatq-quiet-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn stamp(ms: i64) -> String {
        chrono::Utc
            .timestamp_millis_opt(ms)
            .unwrap()
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    }

    /// `lines` at `path`, written at `ms`.
    fn put(path: &Path, lines: &[String], ms: i64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
        let f = std::fs::File::options().write(true).open(path).unwrap();
        f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_millis(ms as u64))
            .unwrap();
    }

    fn claude(id: &str, name: &str, input: &str) -> String {
        format!(
            r#"{{"parentUuid":"p","type":"assistant","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"{id}","name":"{name}","input":{input}}}]}},"timestamp":"{}"}}"#,
            stamp(T0)
        )
    }

    fn done(id: &str) -> String {
        format!(
            r#"{{"parentUuid":"p","type":"user","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{id}","content":"ok"}}]}},"timestamp":"{}"}}"#,
            stamp(T0)
        )
    }

    fn row(provider: &str, path: &Path) -> Row {
        let v = json!({"key": "s:abc", "kind": "session", "provider": provider, "status": "busy",
            "sessionId": "abc", "cwd": "C:/w", "path": path.to_string_lossy()});
        let Value::Object(r) = v else { unreachable!() };
        r
    }

    fn run(
        state: &mut QuietState,
        row: &Row,
        jobs: &[JobView],
        dir: &Path,
        now: i64,
    ) -> Option<Value> {
        let texts = TextState {
            text: CiMap::new(),
            ..TextState::default()
        };
        let mut rows = [row.clone()];
        let i = QuietIn {
            live: &[],
            texts: &texts,
            jobs,
            logs: &dir.join("logs"),
            permit: &dir.join("permit"),
            permit_live: &dir.join("permit-live"),
        };
        let env = Env {
            claude_home: dir.join("home"),
            ..env()
        };
        state.fill(&mut rows, &i, now, &env);
        rows[0].get("quiet").cloned()
    }

    fn queued_job() -> [JobView; 1] {
        [JobView {
            job: json!({"id": "j1", "state": "running", "sessionId": "abc"}),
            first: String::new(),
        }]
    }

    /// What is said `after` the record was written.
    fn at(provider: &str, lines: &[String], after: i64, jobs: &[JobView]) -> Option<Value> {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = scratch(&format!("at{n}"));
        let path = dir.join("abc.jsonl");
        put(&path, lines, T0);
        let got = run(
            &mut QuietState::default(),
            &row(provider, &path),
            jobs,
            &dir,
            T0 + after,
        );
        let _ = std::fs::remove_dir_all(&dir);
        got
    }

    /// Quiet from `ms` of silence on, and not a second before.
    fn limit_is(provider: &str, lines: &[String], ms: i64, jobs: &[JobView]) {
        assert!(
            at(provider, lines, ms - 1000, jobs).is_none(),
            "{lines:?} early"
        );
        assert!(at(provider, lines, ms, jobs).is_some(), "{lines:?} late");
    }

    fn never(provider: &str, lines: &[String]) {
        assert!(at(provider, lines, 600 * MIN, &[]).is_none(), "{lines:?}");
    }

    #[test]
    fn each_limit() {
        let read = claude("t1", "Read", r#"{"file_path":"C:/w/a.rs"}"#);
        // no call open: the one above, answered
        let answered = [read.clone(), done("t1")];
        limit_is("claude", &answered, 5 * MIN, &[]);
        let got = at("claude", &answered, 14 * MIN, &[]).unwrap();
        assert_eq!(got, json!({"since": T0, "call": "", "at": null}));
        // a file tool: 2 minutes, past the look's own
        limit_is("claude", std::slice::from_ref(&read), 2 * MIN + 1000, &[]);
        let got = at("claude", &[read], 14 * MIN, &[]).unwrap();
        assert_eq!(got, json!({"since": T0, "call": "Read a.rs", "at": T0}));
        for tool in ["WebFetch", "mcp__x__y", "Agent", "SomethingNew"] {
            limit_is("claude", &[claude("t1", tool, "{}")], 5 * MIN, &[]);
        }
        // a shell command: its own limit and 15 s, from when it began
        let sh = |t: &str| claude("t1", "Bash", &format!(r#"{{"command":"cargo test"{t}}}"#));
        limit_is("claude", &[sh("")], 2 * MIN + 15_000, &[]);
        limit_is(
            "claude",
            &[sh(r#","timeout":600000"#)],
            10 * MIN + 15_000,
            &[],
        );
        // one inside the command's text is not the call's
        let quoted = r#"{"command":"echo \"timeout\":900000"}"#;
        limit_is(
            "claude",
            &[claude("t1", "Bash", quoted)],
            2 * MIN + 15_000,
            &[],
        );
        // a queued run's default is the run's own setting
        limit_is("claude", &[sh("")], 30 * MIN + 15_000, &queued_job());
    }

    #[test]
    fn questions_waits_and_naps_are_never_quiet() {
        for tool in [
            "AskUserQuestion",
            "ExitPlanMode",
            "TaskOutput",
            "Monitor",
            "ScheduleWakeup",
            "Workflow",
        ] {
            never("claude", &[claude("t1", tool, "{}")]);
        }
        for command in [
            "sleep 900",
            "Start-Sleep -Seconds 900",
            "timeout 900 tail -f x",
            "/usr/bin/sleep 9",
        ] {
            let input = json!({ "command": command }).to_string();
            never("claude", &[claude("t1", "Bash", &input)]);
        }
        assert_eq!(program("bash -lc \"sleep 5\""), "sleep");
        assert_eq!(program("cargo test"), "cargo");
    }

    #[test]
    fn of_calls_open_together_the_longest_limit_decides_and_a_never_wins() {
        let read = claude("t1", "Read", "{}");
        let long = claude("t2", "Bash", r#"{"command":"make","timeout":1200000}"#);
        let both = [read.clone(), long.clone()];
        limit_is("claude", &both, 20 * MIN + 15_000, &[]);
        let turned = [long.clone(), read.clone()];
        limit_is("claude", &turned, 20 * MIN + 15_000, &[]);
        // the long one answered: the read's limit again
        let one = [read.clone(), long, done("t2")];
        limit_is("claude", &one, 2 * MIN + 1000, &[]);
        never("claude", &[read, claude("t3", "Monitor", "{}")]);
    }

    #[test]
    fn a_sub_agents_write_is_the_chats() {
        let dir = scratch("sub");
        let path = dir.join("abc.jsonl");
        put(&path, &[claude("t1", "Agent", "{}")], T0);
        let agent = dir.join("abc/subagents/workflows/w/agent-1.jsonl");
        put(&agent, &["{}".into()], T0 + 20 * MIN);
        let mut s = QuietState::default();
        let r = row("claude", &path);
        // the row's own path is not Claude's record: the pass's texts name it
        assert!(run(&mut s, &r, &[], &dir, T0 + 24 * MIN).is_none());
        let got = run(&mut s, &r, &[], &dir, T0 + 25 * MIN).unwrap();
        assert_eq!(got["since"], T0 + 20 * MIN);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_queued_runs_stream_is_the_chats() {
        let dir = scratch("log");
        let path = dir.join("abc.jsonl");
        put(&path, &[done("t0")], T0);
        put(&dir.join("logs/j1.jsonl"), &["{}".into()], T0 + 10 * MIN);
        let mut s = QuietState::default();
        let r = row("claude", &path);
        assert!(run(&mut s, &r, &queued_job(), &dir, T0 + 14 * MIN).is_none());
        assert!(run(&mut s, &r, &queued_job(), &dir, T0 + 15 * MIN).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_record_stamped_later_than_its_write_time_is_as_new_as_its_stamp() {
        let line = format!(r#"{{"type":"x","timestamp":"{}"}}"#, stamp(T0 + 10 * MIN));
        let lines = [line];
        assert!(at("claude", &lines, 14 * MIN, &[]).is_none());
        assert!(at("claude", &lines, 15 * MIN, &[]).is_some());
    }

    #[test]
    fn time_the_pc_was_off_is_not_quiet_time() {
        let dir = scratch("off");
        let path = dir.join("abc.jsonl");
        put(&path, &[done("t0")], T0);
        let r = row("claude", &path);
        let mut s = QuietState::default();
        assert!(run(&mut s, &r, &[], &dir, T0 + 2000).is_none());
        // the next pass an hour on: silence counts from it
        let woke = T0 + 60 * MIN;
        assert!(run(&mut s, &r, &[], &dir, woke).is_none());
        for n in 1..10 {
            assert!(run(&mut s, &r, &[], &dir, woke + n * 30_000).is_none());
        }
        let got = run(&mut s, &r, &[], &dir, woke + 5 * MIN).unwrap();
        assert_eq!(got["since"], woke);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_chat_at_work_with_nothing_in_the_background() {
        let dir = scratch("rows");
        let path = dir.join("abc.jsonl");
        put(&path, &[done("t0")], T0);
        let quiet = |k: &str, v: Value| {
            let mut r = row("claude", &path);
            r.insert(k.into(), v);
            run(&mut QuietState::default(), &r, &[], &dir, T0 + 60 * MIN).is_some()
        };
        assert!(quiet("status", "busy".into()));
        assert!(quiet("status", "running".into()));
        assert!(quiet("kind", "job".into()));
        for s in ["waiting", "cutoff", "idle", "queued"] {
            assert!(!quiet("status", s.into()), "{s}");
        }
        assert!(!quiet("kind", "task".into()));
        assert!(!quiet("background", json!({"count": 1})));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_dialects_record() {
        let t = stamp(T0);
        let codex = |name: &str, args: &str| {
            format!(
                r#"{{"timestamp":"{t}","type":"response_item","payload":{{"type":"function_call","name":"{name}","arguments":"{args}","call_id":"c1"}}}}"#
            )
        };
        let agy = format!(
            r#"{{"step_index":3,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"{t}","tool_calls":[{{"name":"run_command","args":{{"CommandLine":"\"npm test\""}}}}]}}"#
        );
        let copilot = |name: &str| {
            format!(
                r#"{{"type":"assistant.message","data":{{"content":"","toolRequests":[{{"toolCallId":"c1","name":"{name}","arguments":{{"command":"npm test"}}}}]}},"timestamp":"{t}"}}"#
            )
        };
        for (provider, line, call) in [
            (
                "codex",
                codex("exec_command", r#"{\"cmd\":\"cargo build\"}"#),
                "exec_command cargo build",
            ),
            ("antigravity", agy, "run_command npm test"),
            ("copilotcli", copilot("powershell"), "powershell npm test"),
        ] {
            // another provider's command: 10 minutes
            let lines = [line];
            limit_is(provider, &lines, 10 * MIN + 15_000, &[]);
            let got = at(provider, &lines, 30 * MIN, &[]).unwrap();
            assert_eq!(got["call"], call, "{provider}");
        }
        never("copilotcli", &[copilot("read_powershell")]);
        never("codex", &[codex("wait", "{}")]);
    }

    fn pass(s: &mut QuietState, r: &Row, status: &str, dir: &Path, now: i64) -> Option<Value> {
        let mut r = r.clone();
        r.insert("status".into(), status.into());
        run(s, &r, &[], dir, now)
    }

    /// Passes 30 s apart from `from` to `to`, so that none looks like a
    /// sleep; what the last said.
    fn walk(
        s: &mut QuietState,
        r: &Row,
        status: &str,
        dir: &Path,
        from: i64,
        to: i64,
    ) -> Option<Value> {
        for at in (from..to).step_by(30_000) {
            pass(s, r, status, dir, at);
        }
        pass(s, r, status, dir, to)
    }

    #[test]
    fn a_limit_counts_from_when_the_chat_went_back_to_work() {
        let copilot = format!(
            r#"{{"type":"assistant.message","data":{{"content":"","toolRequests":[{{"toolCallId":"c1","name":"powershell","arguments":{{"command":"npm test"}}}}]}},"timestamp":"{}"}}"#,
            stamp(T0)
        );
        for (provider, line, limit) in [
            (
                "claude",
                claude("t1", "Bash", r#"{"command":"make"}"#),
                2 * MIN + 15_000,
            ),
            ("copilotcli", copilot, 10 * MIN + 15_000),
        ] {
            let dir = scratch(&format!("approve-{provider}"));
            let path = dir.join("abc.jsonl");
            put(&path, &[line], T0);
            let r = row(provider, &path);
            let mut s = QuietState::default();
            assert!(walk(&mut s, &r, "waiting", &dir, T0, T0 + 30 * MIN).is_none());
            let approved = T0 + 30 * MIN + 2000;
            assert!(pass(&mut s, &r, "busy", &dir, approved).is_none());
            let early = approved + limit - 1000;
            assert!(
                walk(&mut s, &r, "busy", &dir, approved, early).is_none(),
                "{provider}"
            );
            let got = pass(&mut s, &r, "busy", &dir, approved + limit).unwrap();
            assert_eq!(got["since"], approved, "{provider}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_state_or_a_run_just_started_on_an_old_record_is_not_quiet() {
        let dir = scratch("started");
        let path = dir.join("abc.jsonl");
        put(&path, &[done("t0")], T0);
        let start = T0 + 180 * MIN;
        let at = |r: &Row, jobs: &[JobView], after: i64| {
            run(&mut QuietState::default(), r, jobs, &dir, start + after)
        };
        let mut r = row("claude", &path);
        r.insert("since".into(), start.into());
        assert!(at(&r, &[], MIN).is_none());
        assert_eq!(at(&r, &[], 5 * MIN).unwrap()["since"], start);
        // a queued run riding on a chat's row: its own start
        let r = row("claude", &path);
        let job = [JobView {
            job: json!({"id": "j1", "state": "running", "sessionId": "abc",
                "startedAt": stamp(start)}),
            first: String::new(),
        }];
        assert!(at(&r, &job, MIN).is_none());
        assert_eq!(at(&r, &job, 5 * MIN).unwrap()["since"], start);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A hook's lock, held as the hook holds it: no sharing on Windows, an
    /// flock elsewhere.
    fn hold(path: &Path) -> File {
        std::fs::write(path, "").unwrap();
        chatq_core::fsx::try_lock(path).unwrap()
    }

    #[test]
    fn a_request_that_waits_for_its_answer_is_never_quiet() {
        let dir = scratch("asked");
        let path = dir.join("abc.jsonl");
        put(&path, &[claude("t1", "Bash", r#"{"command":"make"}"#)], T0);
        let job = [JobView {
            job: json!({"id": "j1", "state": "running", "sessionId": "abc", "runId": "r1"}),
            first: String::new(),
        }];
        let req = dir.join("permit/j1/q.req.json");
        let r = row("claude", &path);
        put(&req, &[r#"{"rid":"q","run":"r1"}"#.into()], T0);
        let mut s = QuietState::default();
        let asked = T0 + 60 * MIN;
        assert!(run(&mut s, &r, &job, &dir, asked).is_none());
        // answered: counted from the last pass that saw it waiting
        let body = r#"{"rid":"q","run":"r1","answer":"allow"}"#;
        put(&req, &[body.into()], T0);
        for n in 1..=60 {
            assert!(run(&mut s, &r, &job, &dir, asked + n * 30_000).is_none());
        }
        assert!(run(&mut s, &r, &job, &dir, asked + 61 * 30_000).is_some());

        // one of a chat you run, its hook's lock held
        std::fs::remove_file(&req).unwrap();
        let live = dir.join("permit-live");
        let digest = chatq_core::permitbridge::digest("q", "Bash", "{}");
        let body = json!({"rid": "q", "session": "ABC", "state": "open", "tool": "Bash",
            "inputRaw": "{}", "digest": digest, "lock": true,
            "until": stamp(T0 + 999 * MIN)});
        put(&live.join("q.req.json"), &[body.to_string()], T0);
        let held = hold(&live.join("q.lock"));
        assert!(run(&mut QuietState::default(), &r, &[], &dir, asked).is_none());
        drop(held);
        assert!(run(&mut QuietState::default(), &r, &[], &dir, asked).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_chat_that_writes_opens_nothing_and_a_still_one_is_read_once() {
        let dir = scratch("cost");
        let path = dir.join("abc.jsonl");
        put(&path, &[claude("t1", "Agent", "{}")], T0);
        for n in 0..400 {
            let sub = dir.join(format!("abc/subagents/agent-{n}.jsonl"));
            put(&sub, &["{}".into()], T0);
        }
        let r = row("claude", &path);
        let mut s = QuietState::default();
        assert!(run(&mut s, &r, &[], &dir, T0 + MIN).is_none());
        assert_eq!(s.reads, 0);
        // only a sub-agent writes: its listing says so, with nothing opened
        let nine = dir.join("abc/subagents/agent-9.jsonl");
        put(&nine, &["{}".into()], T0 + 29 * MIN);
        let mut s = QuietState::default();
        assert!(run(&mut s, &r, &[], &dir, T0 + 30 * MIN).is_none());
        assert_eq!(s.reads, 0);
        let mut s = QuietState::default();
        assert!(run(&mut s, &r, &[], &dir, T0 + 90 * MIN).is_some());
        // past the hour no sub-agent record is opened: the main one alone,
        // for its stamp and its open calls
        let read = s.reads;
        assert_eq!(read, 2);
        assert!(run(&mut s, &r, &[], &dir, T0 + 90 * MIN + 2000).is_some());
        assert_eq!(s.reads, read);
        // within it the newest of the 400, for their open calls
        std::fs::remove_file(&nine).unwrap();
        let mut s = QuietState::default();
        assert!(run(&mut s, &r, &[], &dir, T0 + 30 * MIN).is_some());
        assert_eq!(s.reads, 2 + SUBS as u64);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_batch_cut_by_the_window_is_read_further_back() {
        let long = claude("t1", "Bash", r#"{"command":"make","timeout":1200000}"#);
        let big = format!(
            r#"{{"parentUuid":"p","type":"user","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t2","content":"{}"}}]}},"timestamp":"{}"}}"#,
            "x".repeat(400_000),
            stamp(T0)
        );
        let small = format!(r#"{{"type":"x","timestamp":"{}"}}"#, stamp(T0));
        let prompt = format!(
            r#"{{"parentUuid":"p","type":"user","message":{{"role":"user","content":"go"}},"origin":{{"kind":"human"}},"timestamp":"{}"}}"#,
            stamp(T0)
        );
        let read = claude("t2", "Read", "{}");
        let lines = [prompt, long, read, big, small.clone()];
        limit_is("claude", &lines, 20 * MIN + 15_000, &[]);
        // no bound within the cap: not before 10 minutes
        let blob = format!(r#"{{"type":"x","blob":"{}"}}"#, "y".repeat(5_000_000));
        let lines = [claude("t1", "Read", "{}"), blob, small];
        limit_is("claude", &lines, 10 * MIN, &[]);
    }

    #[test]
    fn a_sub_agents_open_call_has_its_own_limit() {
        let side = |line: String| line.replacen(r#""type""#, r#""isSidechain":true,"type""#, 1);
        let dir = scratch("subcall");
        let path = dir.join("abc.jsonl");
        put(&path, &[claude("t1", "Agent", "{}")], T0);
        let agent = dir.join("abc/subagents/agent-1.jsonl");
        let r = row("claude", &path);
        let quiet = |now: i64| run(&mut QuietState::default(), &r, &[], &dir, now).is_some();
        let long = r#"{"command":"cargo test","timeout":1200000}"#;
        put(&agent, &[side(claude("s1", "Bash", long))], T0);
        assert!(!quiet(T0 + 20 * MIN + 14_000));
        assert!(quiet(T0 + 20 * MIN + 15_000));
        put(&agent, &[side(claude("s1", "Monitor", "{}"))], T0);
        assert!(!quiet(T0 + 59 * MIN));
        // one written over an hour ago says nothing
        put(
            &agent,
            &[side(claude("s1", "Monitor", "{}"))],
            T0 - 56 * MIN,
        );
        assert!(!quiet(T0 + 4 * MIN));
        assert!(quiet(T0 + 5 * MIN));
        // with no call of the parent's open, a background one's decides too
        put(&path, &[claude("t1", "Agent", "{}"), done("t1")], T0);
        put(&agent, &[side(claude("s1", "Bash", long))], T0);
        assert!(!quiet(T0 + 20 * MIN + 14_000));
        assert!(quiet(T0 + 20 * MIN + 15_000));
        // one with a shorter limit takes nothing off the chat's own silence
        put(&agent, &[side(claude("s1", "Read", "{}"))], T0);
        assert!(!quiet(T0 + 5 * MIN - 1000));
        assert!(quiet(T0 + 5 * MIN));
        // an answer given late: the agent's command was written before the
        // chat went back to work, and is still the one that runs
        let mut entered = r.clone();
        entered.insert("since".into(), (T0 + 2 * MIN).into());
        put(&path, &[claude("t1", "Agent", "{}")], T0);
        put(&agent, &[side(claude("s1", "Bash", long))], T0);
        let late = |m: i64| {
            run(
                &mut QuietState::default(),
                &entered,
                &[],
                &dir,
                T0 + m * MIN,
            )
        };
        assert!(late(20).is_none());
        assert!(late(23).is_some());
        // with no call of the parent's open, one written before the chat
        // entered its state says nothing
        put(&path, &[claude("t1", "Agent", "{}"), done("t1")], T0);
        put(&agent, &[side(claude("s1", "Bash", long))], T0 - MIN);
        let mut entered = r.clone();
        entered.insert("since".into(), T0.into());
        assert!(
            run(
                &mut QuietState::default(),
                &entered,
                &[],
                &dir,
                T0 + 5 * MIN
            )
            .is_some()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn of_many_sub_records_the_newest_are_read() {
        let dir = scratch("newest");
        let path = dir.join("abc.jsonl");
        put(&path, &[done("t0")], T0);
        let sub = |n: usize| dir.join(format!("abc/subagents/agent-{n}.jsonl"));
        let waiting =
            claude("s1", "Monitor", "{}").replacen(r#""type""#, r#""isSidechain":true,"type""#, 1);
        for n in 1..=SUBS {
            put(&sub(n), &["{}".into()], T0);
        }
        let r = row("claude", &path);
        let quiet = || run(&mut QuietState::default(), &r, &[], &dir, T0 + 30 * MIN).is_some();
        put(&sub(0), &[waiting], T0 - MIN);
        assert!(quiet(), "one past the newest is not read");
        put(&sub(SUBS), &["{}".into()], T0 - 2 * MIN);
        assert!(!quiet(), "one of them is");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_record_that_cannot_be_read_is_neither_quiet_nor_kept() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = scratch("shut");
        let path = dir.join("abc.jsonl");
        put(&path, &[claude("t1", "Read", "{}")], T0);
        let r = row("claude", &path);
        let mut s = QuietState::default();
        let shut = std::fs::File::options()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        assert!(run(&mut s, &r, &[], &dir, T0 + 60 * MIN).is_none());
        drop(shut);
        let got = run(&mut s, &r, &[], &dir, T0 + 60 * MIN + 2000).unwrap();
        assert_eq!(got["call"], "Read");
        // a Codex rollout too, with its run's log there to read
        let r = row("codex", &path);
        let job = [JobView {
            job: json!({"id": "j1", "state": "running", "sessionId": "abc", "runId": "r1"}),
            first: String::new(),
        }];
        put(&dir.join("logs/j1.jsonl"), &["{}".into()], T0);
        let quiet = || run(&mut QuietState::default(), &r, &job, &dir, T0 + 60 * MIN);
        assert!(quiet().is_some());
        let shut = std::fs::File::options()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        assert!(quiet().is_none());
        drop(shut);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_default_limit_is_the_settings_own() {
        let dir = scratch("settings");
        let path = dir.join("abc.jsonl");
        put(&path, &[claude("t1", "Bash", r#"{"command":"make"}"#)], T0);
        let settings = dir.join("home/settings.json");
        let r = row("claude", &path);
        let quiet = |ms: i64| run(&mut QuietState::default(), &r, &[], &dir, T0 + ms).is_some();
        for said in [r#""900000""#, "900000"] {
            let line = format!(r#"{{"env":{{"BASH_DEFAULT_TIMEOUT_MS":{said}}}}}"#);
            put(&settings, &[line], T0);
            assert!(!quiet(15 * MIN + 14_000), "{said}");
            assert!(quiet(15 * MIN + 15_000), "{said}");
        }
        let line = r#"{"env":{"BASH_DEFAULT_TIMEOUT_MS":"-5"}}"#;
        put(&settings, &[line.into()], T0);
        assert!(quiet(2 * MIN + 15_000));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_file_tools_of_other_providers_have_the_file_limit() {
        for tool in [
            "view_file",
            "write_to_file",
            "grep_search",
            "create",
            "edit",
        ] {
            let step = Step {
                name: tool.into(),
                ..Step::default()
            };
            let got = limit(&step, Dialect::Agy, false);
            assert!(matches!(got, Limit::Silence(FILES)), "{tool}");
        }
    }
}
