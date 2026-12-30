//! A queued prompt put into an Antigravity, Codex or Copilot CLI chat that is
//! open: what `chatqd offer-run` and `chatqd offer-hook` decide from plain
//! inputs. Rust only, with no PowerShell twin.
//!
//! None of the three takes a message from outside into a running turn. Each
//! runs the user's hooks in it, though, and gives its model what one prints:
//! Antigravity a `userMessage` before each call of the model
//! (antigravity.google/docs/hooks), Codex an `additionalContext` after a tool
//! (learn.chatgpt.com/docs/hooks), Copilot CLI a `reason` as the turn ends,
//! which is the user's next prompt there
//! (docs.github.com/en/copilot/reference/hooks-configuration). Copilot CLI has
//! an `additionalContext` after a tool too, but in a turn told how to end its
//! model left what came by it undone 5 times in 5, and the job read `done`. So `offer-run`,
//! the run's process, leaves the prompt as an offer in data/live-offer, and
//! `offer-hook`, in the user's hooks file of that CLI ([sync]), takes the
//! offer of its own chat. A take is a rename, so a prompt goes once.
//!
//! `offer-run` then reads the chat's transcript on ([Follow]) and prints the
//! lines the CLI's own headless run would, so the watcher and the post-run
//! read it as any run. What a stream cannot say goes by the exit codes of
//! [crate::livesend].
//!
//! A Copilot CLI chat takes a prompt by its input box too, on Windows, where
//! chatqd can type into another program's console: one that is idle, whose
//! hook would run at the end of a turn that never begins, and one whose own
//! shell command runs ([steerable]), which its model then reads next.
//!
//! An Antigravity chat needs none of it where its language server, a sidebar's
//! hub or the one an agy in a terminal has, can be reached: that takes a
//! message at any time ([crate::hubrun]). The hook is for the rest.

use crate::json::{get, ieq, to_ps_string, truthy};
use crate::permitclifile::{
    self, Act, Slot, add_part, apply, find, is_link, line_of, remove_part, step_of, strict,
};
use crate::sidebarrun::{Kind, read_from, record};
use crate::time::{Flavour, Instant, date_of};
use chrono::TimeDelta;
use regex::Regex;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// The hook's name in Antigravity's hooks file.
const NAME: &str = "chatq";
/// The word of the hook's command.
const MARK: &str = "offer-hook";

/// How much of a transcript's end is read for how the chat stands.
const TAIL: u64 = 1024 * 1024;
/// A Codex turn with no record this long is a dead one, as
/// [crate::sidebarrun] has it.
const QUIET: TimeDelta = TimeDelta::minutes(10);

/// Said before the prompt in Codex, where a hook's words are not shown to the
/// model as the user's own.
const FRAME: &str = "The user queued this prompt for this chat in chatq. \
It is theirs, to be done in this turn:\n\n";
/// The longest text of a hook's that reaches the model whole: Codex cuts at
/// about 2,500 tokens, Copilot CLI at 10 KB.
const CAP: usize = 9000;

/// The tool calls a Codex chat may end, or replies an Antigravity one may
/// give, with the offer still there: past them chatq's hook does not run in it.
pub const PASSES: usize = 8;

/// A CLI whose hooks take a prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Antigravity,
    Codex,
    Copilot,
}

impl Tool {
    pub const ALL: [Tool; 3] = [Tool::Antigravity, Tool::Codex, Tool::Copilot];

    /// What a job's `provider`, `live.chatsIn` and `--tool` call it.
    pub fn word(self) -> &'static str {
        match self {
            Tool::Antigravity => "antigravity",
            Tool::Codex => "codex",
            Tool::Copilot => "copilotcli",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tool::Antigravity => "Antigravity",
            Tool::Codex => "Codex",
            Tool::Copilot => "Copilot CLI",
        }
    }

    pub fn of(word: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| ieq(word, t.word()))
    }

    /// The chat's id in what its hook reads on stdin. None for a subagent's
    /// call, which Codex and Copilot CLI make under the chat's own id.
    pub fn chat_of(self, input: &Value) -> Option<String> {
        let id = match self {
            Tool::Antigravity => "conversationId",
            Tool::Codex => "session_id",
            Tool::Copilot => "sessionId",
        };
        let sub = ["agent_id", "agentId"].map(|n| truthy(get(Some(input), n)));
        let id = to_ps_string(get(Some(input), id));
        (!id.is_empty() && !sub.contains(&true)).then_some(id)
    }
}

/// `live.chatsIn` in config.json, which `chatq -LiveIn` sets: the CLIs a
/// prompt goes into at work. All of them until it is set.
pub fn tools_on(cfg: &Value) -> Vec<Tool> {
    let words = match get(get(Some(cfg), "live"), "chatsIn") {
        None | Some(Value::Null) => return Tool::ALL.to_vec(),
        Some(Value::Array(a)) => a.iter().map(|w| to_ps_string(Some(w))).collect(),
        v => vec![to_ps_string(v)],
    };
    Tool::ALL
        .into_iter()
        .filter(|t| words.iter().any(|w| ieq(w, t.word())))
        .collect()
}

/// Whether a job sends a continue, whose text the run makes as it starts.
pub fn continues(job: &Value) -> bool {
    ["kind", "retryAs"]
        .into_iter()
        .any(|n| ieq(&to_ps_string(get(Some(job), n)), "continue"))
}

/// Whether a job's prompt can go into an open chat that stands `at`. Not a
/// continue into one at work (it goes on by itself), a mode, model or effort
/// of the job's own (the chat has its own), a `/command` (it would be plain
/// text there), one too long for the hook, nor a job whose one try did not go
/// (`liveOff`).
pub fn takes(job: &Value, tool: Tool, prompt: &str, at: Option<At>) -> bool {
    let text = |n: &str| to_ps_string(get(Some(job), n));
    ieq(&text("provider"), tool.word())
        && !["auto", "mode", "runModel", "effort", "liveOff"]
            .into_iter()
            .any(|n| truthy(get(Some(job), n)))
        && !(at == Some(At::Work) && continues(job))
        && !prompt.trim().is_empty()
        && !prompt.trim_start().starts_with('/')
        && fits(tool, prompt)
}

/// Whether the hook's text of the prompt reaches the model whole.
pub fn fits(tool: Tool, prompt: &str) -> bool {
    tool == Tool::Antigravity || framed(prompt).len() <= CAP
}

fn framed(prompt: &str) -> String {
    format!("{FRAME}{}", prompt.trim())
}

// --- the transcript --------------------------------------------------------

/// How a chat stands after a record of its transcript.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Work,
    /// its turn ended. An Antigravity one starts again at the end of a
    /// background task
    Ended,
    /// the user stopped it
    Stopped,
}

/// How the turn stands, record by record.
#[derive(Default)]
struct Turn {
    at: Option<At>,
    /// Copilot CLI: this step of the turn called a tool, so its end is not
    /// the turn's
    called: bool,
}

/// An event of a Copilot CLI subagent, beside the chat's own.
fn scoped(e: &Value) -> bool {
    truthy(e.get("agentId")) || truthy(e["data"].get("agentId"))
}

impl Turn {
    fn take(&mut self, tool: Tool, line: &str, o: &Value) {
        match tool {
            Tool::Antigravity => {
                if o["type"].is_string() {
                    let reply = o["type"] == "PLANNER_RESPONSE";
                    self.at = Some(if reply && o["status"] == "CANCELED" {
                        At::Stopped
                    } else if !reply || truthy(o.get("tool_calls")) {
                        At::Work
                    } else {
                        At::Ended
                    });
                }
            }
            Tool::Codex => {
                let at = match record(line).map(|r| r.kind) {
                    Some(Kind::Start) => At::Work,
                    Some(Kind::Done) => At::Ended,
                    Some(Kind::Abort) => At::Stopped,
                    // a tail that begins inside the turn
                    Some(_) if self.at.is_none() => At::Work,
                    _ => return,
                };
                self.at = Some(at);
            }
            Tool::Copilot => self.copilot(o),
        }
    }

    /// By the rules of the overlay's `copilot_cli::state_of`.
    fn copilot(&mut self, e: &Value) {
        if scoped(e) {
            return;
        }
        let stopped = self.at == Some(At::Stopped);
        let at = match e["type"].as_str().unwrap_or_default() {
            "user.message" | "assistant.turn_start" => {
                self.called = false;
                At::Work
            }
            "assistant.message" if truthy(e["data"].get("toolRequests")) => {
                self.called = true;
                At::Work
            }
            "tool.execution_start" => {
                self.called = true;
                At::Work
            }
            // what a stopped turn still writes is no work
            "tool.execution_complete" if !stopped => {
                self.called = true;
                At::Work
            }
            "assistant.turn_end" if !stopped => {
                if self.called {
                    At::Work
                } else {
                    At::Ended
                }
            }
            "abort" => At::Stopped,
            // closed in the middle of the turn, or after it
            "session.shutdown" if self.at == Some(At::Work) => At::Stopped,
            "session.start" | "session.resume" | "session.error" | "session.shutdown"
            | "session.idle" | "assistant.idle" => At::Ended,
            _ => return,
        };
        self.at = Some(at);
    }
}

/// How the chat of the transcript `path` stands; None where no record says.
pub fn at(tool: Tool, path: &Path, now: Instant) -> Option<At> {
    let (_, lines) = read_from(path, None, TAIL).ok()?;
    let mut turn = Turn::default();
    let mut last = None;
    for line in &lines {
        let Ok(o) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        turn.take(tool, line, &o);
        last = date_of(o.get("timestamp"), Flavour::Core).or(last);
    }
    let dead = tool == Tool::Codex && last.is_none_or(|t| t < now - QUIET);
    match turn.at {
        Some(At::Work) if dead => Some(At::Ended),
        at => at,
    }
}

/// Whether a Copilot CLI chat at work takes what is typed into its box as the
/// next thing for its model: a shell command of its own runs, and nothing
/// else. What is typed as another tool runs, or as the model writes, may end
/// up queued behind the turn; a question or an approval has the box's keys;
/// and a subagent's call is not the chat's own.
pub fn steerable(path: &Path, now: Instant) -> bool {
    let Ok((_, lines)) = read_from(path, None, TAIL) else {
        return false;
    };
    // by id: the tools that run (whether each is a shell), the subagents, and
    // the questions that wait
    let (mut tools, mut subs, mut asked) = (Vec::new(), Vec::new(), Vec::new());
    let mut last = None;
    for line in &lines {
        let Ok(e) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        last = date_of(e.get("timestamp"), Flavour::Core).or(last);
        let ty = e["type"].as_str().unwrap_or_default();
        let id = |n: &str| to_ps_string(e["data"].get(n));
        match ty {
            "abort" | "session.start" | "session.resume" | "session.shutdown" => {
                tools.clear();
                subs.clear();
                asked.clear();
            }
            "subagent.started" => subs.push(id("toolCallId")),
            "subagent.completed" | "subagent.failed" => subs.retain(|s| *s != id("toolCallId")),
            "tool.execution_start" if !scoped(&e) => {
                let name = id("toolName").to_lowercase();
                let shell = ["powershell", "bash"].iter().any(|s| name.contains(s));
                tools.push((id("toolCallId"), shell));
            }
            "tool.execution_complete" => tools.retain(|(t, _)| *t != id("toolCallId")),
            _ if ty.ends_with(".requested") => asked.push(id("requestId")),
            _ if ty.ends_with(".completed") => asked.retain(|a| *a != id("requestId")),
            _ => {}
        }
    }
    !tools.is_empty()
        && tools.iter().all(|(_, shell)| *shell)
        && subs.is_empty()
        && asked.is_empty()
        // its next event may be on the way
        && last.is_some_and(|t| t <= now - TimeDelta::seconds(1))
}

/// The background task a step of Antigravity's says its command became.
fn task_of(step: &Value) -> Option<&str> {
    if step["type"] != "GENERIC" || step["status"] != "RUNNING" {
        return None;
    }
    let after = step["content"].as_str()?.split_once(" task id: ")?.1;
    after.split_whitespace().next()
}

/// The start of a prompt as both sides of a comparison write it. The start
/// alone: Antigravity's transcript cuts a long one.
fn head(text: &str) -> String {
    text.replace("\r\n", "\n")
        .trim()
        .chars()
        .take(100)
        .collect()
}

/// The chat's transcript, read on from where it was before the offer.
pub struct Follow {
    tool: Tool,
    id: String,
    want: String,
    turn: Turn,
    /// the prompt is in the transcript
    pub landed: bool,
    /// the tool calls that ended, or replies that came, before it was
    pub passed: usize,
    /// Antigravity's background tasks begun since the offer that have not
    /// ended
    tasks: Vec<String>,
    last: String,
    turns: usize,
    error: Option<String>,
}

impl Follow {
    /// The chat `id`, which stands `at`, that is offered `prompt`.
    pub fn new(tool: Tool, id: &str, prompt: &str, at: At) -> Follow {
        let want = head(prompt);
        Follow {
            tool,
            id: id.to_string(),
            want: if tool == Tool::Codex {
                format!("{FRAME}{want}")
            } else {
                want
            },
            turn: Turn {
                at: Some(at),
                called: at == At::Work,
            },
            landed: false,
            passed: 0,
            tasks: Vec::new(),
            last: String::new(),
            turns: 0,
            error: None,
        }
    }

    pub fn at(&self) -> At {
        self.turn.at.unwrap_or(At::Work)
    }

    /// The prompt's turn ended for good: what follows is another's.
    pub fn over(&self) -> bool {
        self.landed && self.tool != Tool::Antigravity && self.at() != At::Work
    }

    /// One whole line of the transcript: the stream lines it makes.
    pub fn line(&mut self, line: &str) -> Vec<String> {
        let Ok(o) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        self.turn.take(self.tool, line, &o);
        let out = match self.tool {
            Tool::Antigravity => self.antigravity(&o),
            Tool::Codex => self.codex(line, &o),
            Tool::Copilot => return self.copilot(line, &o),
        };
        out.iter().map(Value::to_string).collect()
    }

    fn antigravity(&mut self, step: &Value) -> Vec<Value> {
        let said = step["content"].as_str().unwrap_or_default();
        if let Some(id) = task_of(step) {
            self.tasks.push(id.to_string());
        } else if step["type"] == "SYSTEM_MESSAGE" {
            self.tasks
                .retain(|id| !said.contains(&format!("Task id \"{id}\"")));
        }
        let reply = step["type"] == "PLANNER_RESPONSE";
        if !self.landed {
            self.passed += usize::from(reply);
            if step["type"] != "USER_INPUT" {
                return Vec::new();
            }
            let said = said.split_once("<USER_REQUEST>").map_or(said, |x| x.1);
            let said = said.split_once("</USER_REQUEST>").map_or(said, |x| x.0);
            if head(said) != self.want {
                return Vec::new();
            }
            self.landed = true;
            return vec![json!({"event": "init", "conversation_id": self.id, "init": {}})];
        }
        if !reply {
            return Vec::new();
        }
        self.turns += 1;
        if !said.is_empty() {
            self.last = said.to_string();
        }
        vec![
            json!({"event": "step_update", "step_update": {"step_index": step["step_index"],
                "state": "DONE", "step_type": "agent_response", "text_delta": said}}),
        ]
    }

    /// Whether a text of the transcript holds the hook's.
    fn holds(&self, text: &str) -> bool {
        text.replace("\r\n", "\n").contains(&self.want)
    }

    /// As `codex exec --json` writes a run.
    fn codex(&mut self, line: &str, o: &Value) -> Vec<Value> {
        if !self.landed {
            let p = &o["payload"];
            if o["type"] != "response_item" {
                return Vec::new();
            }
            let ends = |t: &str| t.ends_with("_output");
            self.passed += usize::from(p["type"].as_str().is_some_and(ends));
            // the hook's words, before the output of the tool it ran after
            let texts = p["content"].as_array().into_iter().flatten();
            self.landed = p["role"] == "developer"
                && texts
                    .filter_map(|c| c["text"].as_str())
                    .any(|t| self.holds(t));
            return if self.landed {
                vec![
                    json!({"type": "thread.started", "thread_id": self.id}),
                    json!({"type": "turn.started"}),
                ]
            } else {
                Vec::new()
            };
        }
        let Some(r) = record(line) else {
            return Vec::new();
        };
        let item = |item: Value| vec![json!({"type": "item.completed", "item": item})];
        match r.kind {
            Kind::Assistant if !r.text.is_empty() => {
                item(json!({"type": "agent_message", "text": r.text}))
            }
            Kind::Tool => item(json!({"type": r.tool})),
            Kind::Error => {
                self.error = Some(r.text.clone());
                vec![json!({"type": "error", "message": r.text})]
            }
            Kind::Done => {
                self.last = r.text;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// As `copilot --output-format json` writes a run: its events are the
    /// transcript's own.
    fn copilot(&mut self, line: &str, e: &Value) -> Vec<String> {
        if scoped(e) {
            return Vec::new();
        }
        let ty = e["type"].as_str().unwrap_or_default();
        if !self.landed {
            let said = e["data"]["content"]
                .as_str()
                .filter(|_| ty == "user.message");
            self.landed = said.is_some_and(|t| head(t) == self.want);
            return if self.landed {
                vec![json!({"type": "session.resume", "data": {}}).to_string()]
            } else {
                Vec::new()
            };
        }
        if ty == "session.error" {
            self.error = Some(to_ps_string(e["data"].get("message")));
        }
        let kept = [
            "assistant.message",
            "assistant.turn_end",
            "tool.execution_start",
            "session.error",
        ];
        if kept.contains(&ty) {
            vec![line.to_string()]
        } else {
            Vec::new()
        }
    }

    /// Whether the turn goes on by itself: a background task of it is out.
    pub fn waits(&self) -> bool {
        !self.tasks.is_empty()
    }

    /// The line that closes the stream of a turn that ended.
    pub fn result(&self) -> String {
        match self.tool {
            Tool::Antigravity => json!({"event": "result", "result": {"status": "SUCCESS",
                "conversation_id": self.id, "response": self.last, "num_turns": self.turns}}),
            // an error it got over is a notice
            Tool::Codex => match &self.error {
                Some(e) if self.last.is_empty() => {
                    json!({"type": "turn.failed", "error": {"message": e}})
                }
                _ => json!({"type": "turn.completed"}),
            },
            Tool::Copilot => {
                json!({"type": "result", "exitCode": i32::from(self.error.is_some())})
            }
        }
        .to_string()
    }
}

// --- the offer -------------------------------------------------------------

/// The prompt left at `file` for the hook of its chat, by the process `pid`
/// that started at `start`: one whose process is gone is nobody's.
pub fn offer(file: &Path, prompt: &str, pid: u32, start: Option<u64>) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let text = json!({"prompt": prompt, "pid": pid, "start": start}).to_string();
    crate::fsx::save_text(file, &text)
}

/// The offer at `file` taken away, for the one who moved it.
fn claim(file: &Path, as_: &str) -> Option<Value> {
    let mine = file.with_extension(as_);
    fs::rename(file, &mine).ok()?;
    let got = fs::read(&mine).ok();
    let _ = fs::remove_file(&mine);
    serde_json::from_slice(&got?).ok()
}

/// The hook's side: the offered prompt, once. `start_of` is a live process's
/// start.
pub fn take(file: &Path, start_of: &dyn Fn(u32) -> Option<u64>) -> Option<String> {
    let o = claim(file, "taken")?;
    let pid = u32::try_from(o["pid"].as_u64()?).ok()?;
    let start = start_of(pid)?;
    (o["start"] == start).then(|| o["prompt"].as_str().map(String::from))?
}

/// The run's side: the offer taken back. False where the hook had it first.
pub fn withdraw(file: &Path) -> bool {
    let mine = file.with_extension("back");
    let back = fs::rename(file, &mine).is_ok();
    let _ = fs::remove_file(&mine);
    back
}

/// What the hook prints: the prompt for the chat's model, or nothing to add.
pub fn hook_answer(tool: Tool, prompt: Option<&str>) -> String {
    let Some(p) = prompt else { return "{}".into() };
    match tool {
        Tool::Antigravity => json!({"injectSteps": [{"userMessage": p}]}),
        Tool::Codex => json!({"hookSpecificOutput": {
            "hookEventName": "PostToolUse", "additionalContext": framed(p)}}),
        Tool::Copilot => json!({"decision": "block", "reason": p}),
    }
    .to_string()
}

// --- the hooks file --------------------------------------------------------

/// The folders the CLIs keep the user's hooks and chats in.
pub struct Homes {
    /// the user's profile. Antigravity's is under it whatever
    /// GEMINI_CLI_HOME says: agy does not follow that
    pub user: PathBuf,
    pub codex: PathBuf,
    pub copilot: PathBuf,
}

impl Homes {
    /// The hooks file chatq's entry is in.
    pub fn file(&self, tool: Tool) -> PathBuf {
        match tool {
            Tool::Antigravity => self.user.join(".gemini").join("config").join("hooks.json"),
            Tool::Codex => self.codex.join("hooks.json"),
            Tool::Copilot => self.copilot.join("hooks").join("chatq-live.json"),
        }
    }

    /// Whether the CLI has been used here: its chats' folder is there.
    pub fn used(&self, tool: Tool) -> bool {
        match tool {
            Tool::Antigravity => self.user.join(".gemini").join("antigravity-cli"),
            Tool::Codex => self.codex.join("sessions"),
            Tool::Copilot => self.copilot.join("session-state"),
        }
        .is_dir()
    }
}

fn backslashed(root: &str) -> String {
    root.trim_end_matches(['\\', '/']).replace('/', "\\")
}

/// The hook's entry, or None for a path no command line can carry. Codex and
/// Antigravity run a command in a shell: sh off Windows (`unix`), and there
/// cmd, where `call` keeps the quotes of a first word that has them. Copilot
/// CLI takes the exe and its arguments.
fn entry(tool: Tool, exe: &str, root: &str, unix: bool) -> Option<Value> {
    let path = |p: &str| {
        if unix {
            p.trim_end_matches('/').to_string()
        } else {
            backslashed(p)
        }
    };
    let (exe, root) = (path(exe), path(root));
    let word = tool.word();
    let bad: &[char] = match tool {
        Tool::Antigravity | Tool::Codex if unix => &['\'', '\n'],
        Tool::Antigravity => &['%', '^', '"'],
        Tool::Codex => &['%', '$', '`', '!', '^', '&', '"', ',', ';', '='],
        Tool::Copilot => &['"'],
    };
    if format!("{exe}{root}").contains(bad) {
        return None;
    }
    let call = if unix {
        format!("'{exe}' {MARK} --tool {word} --root '{root}'")
    } else {
        format!("call \"{exe}\" {MARK} --tool {word} --root \"{root}\"")
    };
    Some(match tool {
        Tool::Antigravity => {
            json!({"PreInvocation": [{"type": "command", "command": call, "timeout": 30}]})
        }
        Tool::Codex => json!({"hooks": [{"type": "command",
            "command": if unix { call } else { format!("cmd.exe /d /c {call}") },
            "timeout": 30}]}),
        Tool::Copilot => json!({"type": "command", "exec": exe,
            "args": [MARK, "--tool", word, "--root", root], "timeoutSec": 30}),
    })
}

/// The chatq folder a handler that is chatq's for the tool names.
fn root_of(handler: &Value, tool: Tool) -> Option<String> {
    static LINE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)\boffer-hook --tool (\w+) --root (?:'([^']+)'|"?([^"]+)"?)$"#)
            .expect("a valid pattern")
    });
    let line = line_of(handler);
    let c = LINE.captures(line.trim())?;
    let root = c.get(2).or(c.get(3))?.as_str();
    ieq(&c[1], tool.word()).then(|| root.to_string())
}

/// chatq's hook put into the tool's file for the exe, or taken out for None;
/// whether the file was changed. The rest of it stays byte for byte, with the
/// file as it was beside it as `.bak`. Err with why it was left alone. The
/// hook of another chatq folder that is still there is left, unless `over`:
/// the user's own switch.
pub fn sync(
    tool: Tool,
    homes: &Homes,
    exe: Option<&str>,
    root: &str,
    over: bool,
    fl: Flavour,
) -> Result<bool, String> {
    let uncarried = "chatq's folder has a character no command line carries";
    let add = match exe {
        Some(x) => Some(entry(tool, x, root, !cfg!(windows)).ok_or(uncarried)?),
        None => None,
    };
    let file = &homes.file(tool);
    let others: RefCell<Option<String>> = RefCell::new(None);
    let ours = |h: &Value| {
        let Some(r) = root_of(h, tool) else {
            return false;
        };
        let other = !over && !ieq(&backslashed(&r), &backslashed(root)) && Path::new(&r).is_dir();
        if other {
            *others.borrow_mut() = Some(r);
        }
        !other
    };
    let act = if tool == Tool::Antigravity {
        named_step(file, add.as_ref(), &ours, fl)?
    } else {
        let (event, fresh) = match tool {
            Tool::Codex => ("PostToolUse", permitclifile::Tool::Codex.fresh()),
            _ => ("agentStop", permitclifile::Tool::Copilot.fresh()),
        };
        let slot = Slot {
            path: file,
            event,
            mark: MARK,
            ours: &ours,
            fresh,
        };
        step_of(&slot, add.as_ref(), fl).map_err(|f| f.say().to_string())?
    };
    match others.into_inner() {
        Some(_) if add.is_none() => return Ok(false),
        Some(r) => return Err(format!("the chatq in {r} has its hook there")),
        None => {}
    }
    if matches!(act, Act::Nothing) {
        return Ok(false);
    }
    apply(file, &act, &mut Vec::new()).map_err(|e| e.to_string())?;
    Ok(true)
}

/// [step_of] for Antigravity's file, whose hooks go by name.
fn named_step(
    file: &Path,
    add: Option<&Value>,
    ours: &dyn Fn(&Value) -> bool,
    fl: Flavour,
) -> Result<Act, String> {
    let there = match fs::symlink_metadata(file) {
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.to_string()),
    };
    if !there && add.is_none() {
        return Ok(Act::Nothing);
    }
    let raw = if there {
        fs::read(file).map_err(|e| e.to_string())?
    } else {
        b"{\n}\n".to_vec()
    };
    let whole = String::from_utf8(raw).map_err(|_| "it is not UTF-8")?;
    let bom = whole.starts_with('\u{feff}');
    let old = whole.trim_start_matches('\u{feff}');
    // off, and nothing of chatq's in it: not read any further
    if add.is_none() && !old.contains(MARK) {
        return Ok(Act::Nothing);
    }
    // a swap would put a file where the link was
    if there && is_link(file) {
        return Err("it is a link".into());
    }
    let old = if old.trim().is_empty() { "{}" } else { old };
    strict(old).map_err(|d| d.0)?;
    let root_at = old.len() - old.trim_start().len();
    if !old[root_at..].starts_with('{') {
        return Err("it is not a JSON object".into());
    }
    let broken = "it is not JSON";
    let mut new = old.to_string();
    if let Some((_, i)) = find(old, root_at, NAME) {
        let whole: Value = serde_json::from_str(old).map_err(|_| broken)?;
        if add == Some(&whole[NAME]) {
            return Ok(Act::Nothing);
        }
        if !ours(&whole[NAME]["PreInvocation"][0]) {
            return if add.is_some() {
                Err(format!(
                    "it has a hook named {NAME} that is not this chatq's"
                ))
            } else {
                Ok(Act::Nothing)
            };
        }
        new = remove_part(old, root_at, i).ok_or(broken)?;
    }
    if let Some(e) = add {
        let eol = if old.contains("\r\n") { "\r\n" } else { "\n" };
        let unit = if old.trim_end().contains('\n') {
            "  "
        } else {
            ""
        };
        new = add_part(&new, root_at, e, Some(NAME), unit, eol, fl).ok_or(broken)?;
    }
    strict(&new).map_err(|d| d.0)?;
    let empty = new.split_whitespace().collect::<String>() == "{}";
    Ok(if add.is_none() && empty {
        // a file left holding nothing is one chatq made
        Act::Delete
    } else {
        Act::Write { text: new, bom }
    })
}

#[cfg(test)]
mod tests;
