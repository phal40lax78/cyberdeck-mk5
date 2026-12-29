//! A Codex run through the VS Code Codex sidebar, what `chatqd sidebar-run`
//! does: one prompt into a thread the sidebar has loaded, queued with
//! thread/queue/add and followed in its rollout, written as codex exec
//! --json writes a run, so the watcher reads it as it reads codex.
//! The rollout, the app-server, the clock, the headless codex and stdout are
//! [SidebarIo]'s, so a vector scripts all of them.
//!
//! Never sent twice: headless runs only after an add refused, a delete that
//! said deleted, or an unsure add that left no item and no turn.
//! Vector: native/vectors/codex-sidebar.json.

use crate::json::{eq_true, get, ieq, to_ps_string, truthy};
use crate::time::{Flavour, Instant, date_of};
use chrono::TimeDelta;
use regex::Regex;
use serde_json::{Value, json};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

/// The waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Waits {
    /// for the sidebar to take a queued item, in seconds the thread is not
    /// busy with another turn
    pub take: Duration,
    /// between looks at the rollout
    pub poll: Duration,
    /// a turn open with no writer for this long is closed mid-turn
    pub gone: Duration,
    /// one app-server question
    pub rpc: Duration,
}

impl Default for Waits {
    fn default() -> Waits {
        Waits {
            take: Duration::from_secs(20),
            poll: Duration::from_secs(1),
            gone: Duration::from_secs(10),
            rpc: Duration::from_secs(15),
        }
    }
}

/// A turn open this long with no record written is a dead one, not the user's.
const QUIET: TimeDelta = TimeDelta::minutes(10);
/// How long a turn is looked for after the sidebar took the item.
const TAKEN: TimeDelta = TimeDelta::seconds(60);
/// The tail of a rollout the first read takes.
pub const TAIL: u64 = 1_048_576;

/// What one app-server request came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Rpc {
    /// no reply: whether it was done is not known
    NoAnswer,
    /// the reply was an error: not done
    Error,
    Result(Value),
}

/// What a sidebar run reads and does.
pub trait SidebarIo {
    /// The rollout's complete lines from byte `from` on (None: its last
    /// [TAIL] bytes), and the offset after the last: [read_from].
    fn read(&mut self, from: Option<u64>) -> Result<(u64, Vec<String>), String>;
    /// Whether the rollout is held open for writing.
    fn held(&mut self) -> bool;
    /// The rollout's last write, None when it cannot be read.
    fn written(&mut self) -> Option<Instant>;
    fn now(&mut self) -> Instant;
    fn sleep(&mut self, d: Duration);
    /// One request to a private app-server on the thread's Codex home.
    fn rpc(&mut self, method: &str, params: &Value) -> Rpc;
    /// The headless run: codex started with the launch's own line, the
    /// prompt on its stdin, its stdout passed through; its exit code.
    fn headless(&mut self) -> Result<i32, String>;
    /// One line of stdout.
    fn emit(&mut self, line: &Value);
}

/// The run's own names.
pub struct Ask<'a> {
    pub thread: &'a str,
    /// the queue item's clientUserMessageId
    pub msg_id: &'a str,
    pub prompt: &'a str,
}

/// The Codex home a rollout lives under - the folder that holds its
/// sessions/ or archived_sessions/ - or None for a path under neither.
/// The path is read, not the disk.
pub fn home_of(path: &str) -> Option<String> {
    let cut = |p: &str| p.rfind(['\\', '/']);
    let mut end = cut(path)?;
    loop {
        let dir = &path[..end];
        let up = cut(dir)?;
        let leaf = &dir[up + 1..];
        if ieq(leaf, "sessions") || ieq(leaf, "archived_sessions") {
            return (up > 0).then(|| path[..up].to_string());
        }
        end = up;
    }
}

/// The complete lines a rollout holds from byte `from` on, and the offset
/// after the last of them; None for its last `tail` bytes, from their first
/// whole line.
pub fn read_from(path: &Path, from: Option<u64>, tail: u64) -> io::Result<(u64, Vec<String>)> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let start = from.unwrap_or_else(|| len.saturating_sub(tail));
    let mut buf = Vec::new();
    if len > start {
        f.seek(SeekFrom::Start(start))?;
        f.take(len - start).read_to_end(&mut buf)?;
    }
    // a tail that starts part way through a line: that piece is no record
    let mut first = 0;
    if from.is_none() && start > 0 {
        match buf.iter().position(|&b| b == b'\n') {
            Some(i) => first = i + 1,
            None => return Ok((start + buf.len() as u64, Vec::new())),
        }
    }
    let end = match buf.iter().rposition(|&b| b == b'\n') {
        Some(e) if e >= first => e,
        _ => return Ok((start + first as u64, Vec::new())),
    };
    let text = String::from_utf8_lossy(&buf[first..=end]);
    let lines = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    Ok((start + end as u64 + 1, lines))
}

/// What a rollout line is to the bridge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Start,
    Done,
    Abort,
    Error,
    User,
    Assistant,
    Tool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub kind: Kind,
    pub turn: String,
    /// done: its last_agent_message; error: its message; a message's text
    pub text: String,
    /// a tool call's type
    pub tool: String,
    /// the record's own time
    pub at: Option<Instant>,
}

/// One rollout line, or None for one the bridge does not read.
pub fn record(line: &str) -> Option<Record> {
    static WANTED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r#"(?i)"type"\s*:\s*"(task_started|task_complete|turn_aborted|error|message|"#,
            r#"function_call|custom_tool_call|local_shell_call|web_search_call)""#
        ))
        .expect("a valid pattern")
    });
    if !WANTED.is_match(line) {
        return None;
    }
    let o: Value = serde_json::from_str(line.trim_start_matches('\u{feff}')).ok()?;
    let p = get(Some(&o), "payload");
    let pt = to_ps_string(get(p, "type"));
    let turn = to_ps_string(get(p, "turn_id"));
    let at = date_of(get(Some(&o), "timestamp"), Flavour::Core);
    let rec = move |kind, text: String, tool: &str| {
        Some(Record {
            kind,
            turn,
            text,
            tool: tool.to_string(),
            at,
        })
    };
    let outer = to_ps_string(get(Some(&o), "type"));
    let is = |w: &str| ieq(&pt, w);
    if ieq(&outer, "event_msg") {
        let text = |name: &str| to_ps_string(get(p, name));
        return if is("task_started") {
            rec(Kind::Start, String::new(), "")
        } else if is("task_complete") {
            rec(Kind::Done, text("last_agent_message"), "")
        } else if is("turn_aborted") {
            rec(Kind::Abort, String::new(), "")
        } else if is("error") {
            rec(Kind::Error, text("message"), "")
        } else {
            None
        };
    }
    if !ieq(&outer, "response_item") {
        return None;
    }
    if is("message") {
        let role = to_ps_string(get(p, "role"));
        let (kind, want, sep) = if ieq(&role, "user") {
            (Kind::User, "input_text", " ")
        } else if ieq(&role, "assistant") {
            (Kind::Assistant, "output_text", "\n")
        } else {
            return None;
        };
        let parts: Vec<&Value> = match get(p, "content") {
            Some(Value::Array(a)) => a.iter().collect(),
            Some(v) => vec![v],
            None => Vec::new(),
        };
        let text = parts
            .into_iter()
            .filter(|c| truthy(Some(*c)) && ieq(&to_ps_string(get(Some(*c), "type")), want))
            .map(|c| to_ps_string(get(Some(c), "text")))
            .collect::<Vec<_>>()
            .join(sep);
        return rec(kind, text, "");
    }
    if [
        "function_call",
        "custom_tool_call",
        "local_shell_call",
        "web_search_call",
    ]
    .into_iter()
    .any(is)
    {
        return rec(Kind::Tool, String::new(), &pt);
    }
    None
}

/// `-replace '\s+', ' '` then Trim.
fn collapsed(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The first 60 UTF-16 units of the collapsed prompt: what our turn's user
/// message is known by.
fn wanted(prompt: &str) -> String {
    let mut units = 0;
    collapsed(prompt)
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= 60
        })
        .collect()
}

/// The turn state of the rollout as the records say it, and its position.
#[derive(Default)]
struct State {
    pos: Option<u64>,
    open: bool,
    turn: String,
    armed: bool,
    taken: bool,
    ours: String,
    error: Option<String>,
    done: bool,
    aborted: bool,
    last: String,
    at: Option<Instant>,
}

struct Run<'a> {
    io: &'a mut dyn SidebarIo,
    ask: &'a Ask<'a>,
    want: String,
    z: State,
}

impl Run<'_> {
    /// An open turn written to lately: not a failed one that left no closer.
    /// The file's time lags behind a writer that holds it open, so the
    /// records' own count too.
    fn busy(&mut self) -> bool {
        if !self.z.open {
            return false;
        }
        let Some(mut w) = self.io.written() else {
            return false;
        };
        if let Some(at) = self.z.at {
            w = w.max(at);
        }
        w > self.io.now() - QUIET
    }

    /// Reads on, and takes each record in.
    fn pull(&mut self) -> Result<(), String> {
        let (pos, lines) = self.io.read(self.z.pos)?;
        self.z.pos = Some(pos);
        for l in lines {
            let Some(c) = record(&l) else { continue };
            let z = &mut self.z;
            if c.at.is_some() && c.at > z.at {
                z.at = c.at;
            }
            let mine = z.taken && z.open && ieq(&z.turn, &z.ours);
            match c.kind {
                Kind::Start => {
                    z.open = true;
                    z.turn = c.turn;
                }
                Kind::User => {
                    if z.armed && !z.taken && z.open && collapsed(&c.text).contains(&self.want) {
                        z.taken = true;
                        z.ours = z.turn.clone();
                        self.io
                            .emit(&json!({"type": "chatq.sidebar", "route": "sidebar"}));
                        self.io
                            .emit(&json!({"type": "thread.started", "thread_id": self.ask.thread}));
                        self.io.emit(&json!({"type": "turn.started"}));
                    }
                }
                Kind::Assistant => {
                    if mine && !c.text.is_empty() {
                        self.io.emit(&json!({"type": "item.completed",
                            "item": {"type": "agent_message", "text": c.text}}));
                    }
                }
                Kind::Tool => {
                    if mine {
                        self.io
                            .emit(&json!({"type": "item.completed", "item": {"type": c.tool}}));
                    }
                }
                Kind::Error => {
                    if mine {
                        self.io
                            .emit(&json!({"type": "error", "message": c.text.clone()}));
                        z.error = Some(c.text);
                    }
                }
                Kind::Done | Kind::Abort => {
                    if mine && (c.turn.is_empty() || ieq(&c.turn, &z.ours)) {
                        if c.kind == Kind::Done {
                            z.done = true;
                            z.last = c.text;
                        } else {
                            z.aborted = true;
                        }
                    }
                    z.open = false;
                }
            }
        }
        Ok(())
    }

    fn fail(&mut self, why: &str) -> i32 {
        self.io
            .emit(&json!({"type": "turn.failed", "error": {"message": why}}));
        1
    }

    fn headless(&mut self, why: &str) -> Result<i32, String> {
        self.io
            .emit(&json!({"type": "chatq.sidebar", "route": "headless", "why": why}));
        self.io.headless()
    }

    fn go(&mut self, waits: &Waits) -> Result<i32, String> {
        // 1: the user's own turn in the sidebar is waited out, so the prompt
        // is queued behind it
        self.pull()?;
        while self.busy() {
            if !self.io.held() {
                return self.headless("the sidebar let the chat go");
            }
            self.io.sleep(waits.poll * 2);
            self.pull()?;
        }
        // 2: queued; only records written from here on can be our take (an
        // earlier turn that holds the same words is history)
        self.z.armed = true;
        let add = self.io.rpc(
            "thread/queue/add",
            &json!({"threadId": self.ask.thread, "clientUserMessageId": self.ask.msg_id,
                "input": [{"type": "text", "text": self.ask.prompt, "text_elements": []}]}),
        );
        if add == Rpc::Error {
            return self.headless("nothing queued");
        }
        let unsure = add == Rpc::NoAnswer;
        // 3: waited for; the clock counts the seconds the thread is not busy
        let mut clock = TimeDelta::zero();
        let mut at = self.io.now();
        let mut held = true;
        let take = TimeDelta::from_std(waits.take).unwrap_or(TimeDelta::MAX);
        while !self.z.taken {
            self.io.sleep(waits.poll);
            self.pull()?;
            let now = self.io.now();
            if !self.busy() {
                clock += now - at;
            }
            at = now;
            if self.z.taken {
                break;
            }
            held = self.io.held();
            if !held || clock >= take {
                break;
            }
        }
        if !self.z.taken {
            // 4: not taken: taken back
            let mut gone = remove_queued(self.io, self.ask.thread, self.ask.msg_id);
            if gone == Removed::Unknown {
                self.io.sleep(Duration::from_secs(2));
                gone = remove_queued(self.io, self.ask.thread, self.ask.msg_id);
            }
            match gone {
                Removed::Unknown => {
                    return Ok(self.fail(
                        "the Codex sidebar's queue did not answer - the prompt may still be waiting there",
                    ));
                }
                Removed::Deleted => {
                    return self.headless(if held {
                        "not taken"
                    } else {
                        "the sidebar let the chat go"
                    });
                }
                Removed::Gone => {}
            }
            // the sidebar took it: its turn is looked for another minute
            let until = self.io.now() + TAKEN;
            while !self.z.taken && self.io.now() < until {
                self.io.sleep(waits.poll);
                self.pull()?;
            }
            if !self.z.taken {
                if unsure {
                    return self.headless("nothing queued");
                }
                return Ok(self.fail("the Codex sidebar took the prompt but no turn showed"));
            }
        }
        // 5-7: our turn followed to its end
        let mut gone_at: Option<Instant> = None;
        let gone = TimeDelta::from_std(waits.gone).unwrap_or(TimeDelta::MAX);
        loop {
            if self.z.done {
                if let Some(e) = self.z.error.clone()
                    && !e.is_empty()
                    && self.z.last.is_empty()
                {
                    return Ok(self.fail(&e));
                }
                self.io.emit(&json!({"type": "turn.completed"}));
                return Ok(0);
            }
            if self.z.aborted {
                return Ok(self.fail("stopped in the Codex sidebar"));
            }
            if self.io.held() {
                gone_at = None;
            } else {
                let now = self.io.now();
                match gone_at {
                    None => gone_at = Some(now),
                    Some(since) if now - since >= gone => {
                        return Ok(self
                            .fail("the Codex sidebar closed mid-turn - the turn did not finish"));
                    }
                    Some(_) => {}
                }
            }
            self.io.sleep(waits.poll);
            self.pull()?;
        }
    }
}

/// The launch's `--arg-line`: base64 of the headless run's command line.
pub fn decode_line(b64: &str) -> Option<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    String::from_utf8(STANDARD.decode(b64).ok()?).ok()
}

/// The bridge: codex's exit code.
pub fn run(io: &mut dyn SidebarIo, ask: &Ask, waits: &Waits) -> i32 {
    let mut r = Run {
        want: wanted(ask.prompt),
        io,
        ask,
        z: State::default(),
    };
    match r.go(waits) {
        Ok(code) => code,
        Err(why) => r.fail(&why),
    }
}

/// What taking a queued prompt back came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Removed {
    Deleted,
    /// not there: the sidebar took it, or it was never added - or the delete
    /// said false
    Gone,
    Unknown,
}

/// Our queued item removed: the thread's queue is listed, and the item with our
/// clientUserMessageId deleted.
pub fn remove_queued(io: &mut dyn SidebarIo, thread: &str, msg_id: &str) -> Removed {
    let Rpc::Result(list) = io.rpc("thread/queue/list", &json!({ "threadId": thread })) else {
        return Removed::Unknown;
    };
    let items: Vec<&Value> = match get(Some(&list), "data") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    };
    let Some(item) = items.into_iter().find(|i| {
        truthy(Some(*i)) && ieq(&to_ps_string(get(Some(*i), "clientUserMessageId")), msg_id)
    }) else {
        return Removed::Gone;
    };
    let params = json!({"threadId": thread,
        "queuedSubmissionId": to_ps_string(get(Some(item), "id"))});
    match io.rpc("thread/queue/delete", &params) {
        Rpc::Result(d) if eq_true(get(Some(&d), "deleted")) => Removed::Deleted,
        Rpc::Result(_) => Removed::Gone,
        _ => Removed::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rollouts_home_is_the_folder_holding_its_sessions() {
        assert_eq!(
            home_of(r"C:\u\.codex\sessions\2026\10\r.jsonl").as_deref(),
            Some(r"C:\u\.codex")
        );
        assert_eq!(
            home_of("/h/.codex/Archived_Sessions/r.jsonl").as_deref(),
            Some("/h/.codex")
        );
        assert_eq!(home_of(r"C:\u\other\r.jsonl"), None);
        assert_eq!(home_of("r.jsonl"), None);
        // the file's own name is not a folder
        assert_eq!(home_of(r"C:\u\sessions"), None);
    }

    #[test]
    fn a_read_keeps_whole_lines_and_a_tail_drops_its_first_piece() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/sidebarrun");
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("r.jsonl");
        std::fs::write(&f, "aaaa\r\nbb\n\ncc").unwrap();
        let lines = |from, tail| read_from(&f, from, tail).unwrap();
        assert_eq!(lines(None, TAIL), (10, vec!["aaaa".into(), "bb".into()]));
        assert_eq!(lines(Some(6), TAIL), (10, vec!["bb".into()]));
        assert_eq!(lines(Some(10), TAIL), (10, Vec::new()));
        // 8 bytes from the end start inside the first line
        assert_eq!(lines(None, 8), (10, vec!["bb".into()]));
        assert_eq!(lines(None, 1), (12, Vec::new()));
        assert!(read_from(&dir.join("none"), None, TAIL).is_err());
    }

    #[test]
    fn a_prompt_is_known_by_its_first_sixty_units() {
        assert_eq!(wanted("  a\r\n\tb  c "), "a b c");
        assert_eq!(wanted(&"x".repeat(80)).len(), 60);
        // no half of a surrogate pair
        assert_eq!(wanted(&format!("{}\u{1F600}y", "x".repeat(59))).len(), 59);
    }
}
