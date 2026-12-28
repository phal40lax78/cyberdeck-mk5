//! The PC to phone channel: the down topic and the whole answer
//! (native/SPEC.md), as [Send-ChatqReplyText],
//! [Send-ChatqDown], [Add-ChatqDownCount] and the turn readers
//! [Get-ChatqJobTurnText] and [Get-ChatqTurnText] in src/phone-down.ps1 make
//! them. Vector: native/vectors/send-down.json (the replies.json counts, the
//! replies.log lines and the sealed body another reader opens); what a person
//! reads (the `Why` texts, the rounds of a cut on Rust's own sizes) is pinned
//! by the unit tests below, written from the PowerShell. The ack of a board
//! send, continue or new chat, and of an alert's read that was not sent, is
//! [Sender::compose_ack]
//! (native/vectors/compose-receive.json).
//!
//! The caller's clock, zone, random bytes, transport and logs are the [Ctx]'s:
//! the Env trait comes with the sender, which hands these over. The
//! once-per-10-minutes error log keeps its time in the caller's
//! `Carry.down_error_at`, passed as `err_at`.
//!
//! The outer `catch` of Send-ChatqReplyText ("whole answer for <aid>: <msg>")
//! has no counterpart: nothing in this port throws outside the places that
//! already answer for themselves (Send-ChatqDown's own catch, the counted and
//! the recorded writes).

use crate::alert::{Carry, Sender};
use crate::seal::{down_topic, seal_down};
use crate::transport::{Method, Request, Transport};
use chatq_core::autoscan;
use chatq_core::autoscan::read::is_noise_in;
use chatq_core::autoscan::row::row_by_id;
use chatq_core::checkpoint::real_prompt;
use chatq_core::config::read_config;
use chatq_core::culture::Culture;
use chatq_core::joblog::{self, Kind};
use chatq_core::jobs::ps_int;
use chatq_core::jobstore::NewRow;
use chatq_core::json::{eq_str, eq_true, get, ieq, parse_tolerant_in, to_ps_string, truthy};
use chatq_core::live::tail::{get_string, open_read};
use chatq_core::log::add_log_line_in;
use chatq_core::paths::Paths;
use chatq_core::replyacts::{compose_unanswered, dated};
use chatq_core::replyconfig::{self, ReplyConfig};
use chatq_core::replystate::{self, DownKind, Pick};
use chatq_core::tailscan::read_slash_command_in;
use chatq_core::time::{Flavour, Instant, Zone, date_of_in, stamp_utc};
use chatq_core::title::format_title;
use chatq_core::transcript::{Rec, agy_text, codex_prompt, squash};
use chrono::TimeDelta;
use serde_json::{Map, Value, json};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

/// `$script:ChatqDownInline`: a whole answer's sealed text goes inline up to
/// this many characters; past it, an attachment.
pub const INLINE: usize = 3900;
/// `$script:ChatqDownAttachMax`: what ntfy.sh takes as one attachment from an
/// address without an account.
pub const ATTACH_MAX: usize = 1_900_000;

/// Each request is one try of 8 s ([Invoke-ChatqDownRequest](src/phone-down.ps1)).
const TIMEOUT: Duration = Duration::from_secs(8);

/// How far back a transcript's last turn is looked for: 4 MB, then 16 MB
/// when the prompt is further back.
const TAILS: [u64; 2] = [4 << 20, 16 << 20];

/// A line is not logged again within this many minutes
/// ([Write-ChatqDownError](src/phone-down.ps1)).
const ERROR_EVERY: TimeDelta = TimeDelta::minutes(10);

/// What the functions here need to know of the moment and the world: the
/// data folder, the phone's config, the one door out, the clock, the edition
/// whose JSON grammar reads files and the zone a zoneless time is read in, the
/// culture's `HH:mm`, the random bytes of a seal, the watcher's log, and the
/// question a chat of your own waiting on you makes (D9: `Env::ask_view`).
pub struct Ctx<'a> {
    pub paths: &'a Paths,
    pub rc: &'a ReplyConfig,
    pub transport: &'a dyn Transport,
    /// `Get-Date`, and [DateTimeOffset]::UtcNow for the body's `ts`
    pub now: Instant,
    pub fl: Flavour,
    pub zone: Zone,
    pub culture: &'a Culture,
    pub random: &'a dyn Fn(&mut [u8]),
    /// Write-ChatqWatchLog's file: the caller's
    pub log: &'a dyn Fn(&str),
    pub ask: &'a dyn Fn(&Value) -> Option<Value>,
}

/// One of a turn's parts, `@{ t = text|tool|note; s }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub t: String,
    pub s: String,
}

impl Part {
    fn to_json(&self) -> Value {
        json!({"t": self.t, "s": self.s})
    }

    /// `[string]$p.t` and `[string]$p.s` of a part in a body.
    fn of(v: &Value) -> Part {
        Part {
            t: to_ps_string(get(Some(v), "t")),
            s: to_ps_string(get(Some(v), "s")),
        }
    }
}

/// What Get-ChatqTurnText and Get-ChatqJobTurnText return, `@{ Parts; Cut; At }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    pub parts: Vec<Part>,
    /// the characters left out of the front
    pub cut: i64,
    pub at: Option<Instant>,
}

/// `.Length` of a string: its UTF-16 units.
fn units(s: &str) -> i64 {
    s.encode_utf16().count() as i64
}

/// [Select-ChatqPartsTail](src/phone-down.ps1)'s answer: `@{ Parts; Cut }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selected {
    pub parts: Vec<Part>,
    pub cut: i64,
}

/// [Select-ChatqPartsTail](src/phone-down.ps1): the end of a turn in `max`
/// characters (UTF-16 units): parts dropped from the front, the first one kept
/// cut to what is left, never between the two halves of a surrogate pair. The
/// conclusion is at the end, so that is what stays.
pub fn select_parts_tail(parts: &[Part], max: i64) -> Selected {
    let total: i64 = parts.iter().map(|p| units(&p.s)).sum();
    if total <= max {
        return Selected {
            parts: parts.to_vec(),
            cut: 0,
        };
    }
    // built from the back, then turned round
    let mut keep: Vec<Part> = Vec::new();
    let mut room = max.max(0);
    let mut i = parts.len();
    while i > 0 && room > 0 {
        i -= 1;
        let s: Vec<u16> = parts[i].s.encode_utf16().collect();
        let len = s.len() as i64;
        if len <= room {
            keep.push(parts[i].clone());
            room -= len;
            continue;
        }
        let mut from = (len - room) as usize;
        if from < s.len() && (0xDC00..0xE000).contains(&s[from]) {
            from += 1;
        }
        if from < s.len() {
            keep.push(Part {
                t: parts[i].t.clone(),
                s: String::from_utf16_lossy(&s[from..]),
            });
        }
        room = 0;
    }
    keep.reverse();
    let kept: i64 = keep.iter().map(|p| units(&p.s)).sum();
    Selected {
        parts: keep,
        cut: total - kept,
    }
}

/// A transcript line as `$l | ConvertFrom-Json` reads it; None for one that
/// does not read or is falsy.
fn parse(line: &str, fl: Flavour) -> Option<Value> {
    parse_tolerant_in(line.as_bytes(), fl)
        .value
        .filter(|v| truthy(Some(v)))
}

/// [Get-ChatqToolLine](src/phone-down.ps1): a tool call in a few words, its
/// name and the first line of what it ran, the file or the pattern.
fn tool_line(block: &Value) -> String {
    let input = get(Some(block), "input");
    let arg = ["command", "file_path", "pattern"]
        .iter()
        .find_map(|k| get(input, k).filter(|v| truthy(Some(v))));
    let arg = to_ps_string(arg);
    let first = arg.split('\n').next().unwrap_or_default();
    format!("{} {first}", to_ps_string(get(Some(block), "name")))
        .trim()
        .to_string()
}

/// [Get-ChatqAskAnswerText](src/phone-down.ps1): what the user answered
/// Claude's AskUserQuestion, from the user line whose `tool_result` carries a
/// `toolUseResult` with answers: the answers only, one a line, in the order
/// of the questions, then any keyed to none, in their own. None for any other
/// line, a side chat's, a refused or errored call, or one with no answer.
fn ask_answer_text(line: &str, fl: Flavour) -> Option<String> {
    if ["\"type\":\"user\"", "\"toolUseResult\"", "\"answers\""]
        .iter()
        .any(|k| !line.contains(k))
    {
        return None;
    }
    let o = parse(line, fl)?;
    let msg = get(Some(&o), "message").filter(|m| truthy(Some(m)))?;
    if !ieq(&to_ps_string(get(Some(&o), "type")), "user") || eq_true(get(Some(&o), "isSidechain")) {
        return None;
    }
    let Some(Value::Array(blocks)) = get(Some(msg), "content") else {
        return None;
    };
    let results: Vec<&Value> = blocks
        .iter()
        .filter(|b| truthy(Some(b)) && eq_str(get(Some(b), "type"), "tool_result"))
        .collect();
    if results.is_empty() || results.iter().any(|b| eq_true(get(Some(b), "is_error"))) {
        return None;
    }
    let tr = get(Some(&o), "toolUseResult");
    let Some(Value::Object(given)) = get(tr, "answers") else {
        return None;
    };
    let mut left: Vec<(&String, String)> = given
        .iter()
        .map(|(k, v)| (k, to_ps_string(Some(v)).trim().to_string()))
        .collect();
    let mut lines: Vec<String> = Vec::new();
    if let Some(Value::Array(qs)) = get(tr, "questions") {
        for q in qs {
            let name = to_ps_string(get(Some(q), "question"));
            if let Some(i) = left.iter().position(|(k, v)| **k == name && !v.is_empty()) {
                lines.push(left.remove(i).1);
            }
        }
    }
    lines.extend(left.into_iter().map(|(_, v)| v).filter(|v| !v.is_empty()));
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Whose transcript a turn is read from, `-Provider` in any case. Anything
/// but these three shows nothing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    Claude,
    Codex,
    Antigravity,
    CopilotCli,
    Other,
}

impl Who {
    fn of(provider: &str) -> Who {
        if ieq(provider, "claude") {
            Who::Claude
        } else if ieq(provider, "codex") {
            Who::Codex
        } else if ieq(provider, "antigravity") {
            Who::Antigravity
        } else if ieq(provider, "copilotcli") {
            Who::CopilotCli
        } else {
            Who::Other
        }
    }
}

/// What one Codex or Antigravity line says, [Get-ChatqTalkLine](src/phone-down.ps1)'s
/// `@{ Prompt; Parts; At }`: whether it is something the user typed (then
/// its `you` part is its only one), the parts it shows, and when it was
/// written.
#[derive(Default)]
struct Talk {
    prompt: bool,
    parts: Vec<Part>,
    at: Option<Instant>,
}

/// The `$cmd` of [Get-ChatqTalkLine](src/phone-down.ps1): a tool call in a few
/// words, the name and the first line of what it ran; a list of words is
/// joined by a space first.
fn cmd_line(name: &str, arg: Option<&Value>) -> String {
    let a = match arg {
        Some(Value::Array(items)) => items
            .iter()
            .map(|x| to_ps_string(Some(x)))
            .collect::<Vec<_>>()
            .join(" "),
        v => to_ps_string(v),
    };
    let first = a.split('\n').next().unwrap_or_default();
    format!("{name} {first}").trim().to_string()
}

fn tool(s: String) -> Part {
    Part {
        t: "tool".into(),
        s,
    }
}

fn codex_talk(line: &str, fl: Flavour, zone: Zone) -> Talk {
    let mut talk = Talk::default();
    if !line.contains("\"response_item\"") {
        return talk;
    }
    let Some(mut rec) = Rec::parse(line.as_bytes(), fl, zone) else {
        return talk;
    };
    let v = rec.v.clone();
    if !ieq(&to_ps_string(get(Some(&v), "type")), "response_item") {
        return talk;
    }
    let p = get(Some(&v), "payload");
    talk.at = date_of_in(get(Some(&v), "timestamp"), fl, zone);
    let name = to_ps_string(get(p, "name"));
    let kind = to_ps_string(get(p, "type"));
    if ieq(&kind, "message") {
        let role = to_ps_string(get(p, "role"));
        if ieq(&role, "user") {
            // [codex_prompt] gives "" for white space alone, which is no
            // prompt here; its noise test lets by a `<` with a combining
            // mark on it, which is a tag here all the same
            if let Some(you) =
                codex_prompt(&mut rec, fl).filter(|t| !t.is_empty() && !t.starts_with('<'))
            {
                talk.prompt = true;
                talk.parts.push(Part {
                    t: "you".into(),
                    s: you,
                });
            }
        } else if ieq(&role, "assistant") {
            let items: Vec<&Value> = match get(p, "content") {
                Some(Value::Array(a)) => a.iter().collect(),
                Some(one) => vec![one],
                None => Vec::new(),
            };
            let say: Vec<String> = items
                .into_iter()
                .filter(|c| {
                    truthy(Some(c))
                        && ieq(&to_ps_string(get(Some(c), "type")), "output_text")
                        && !to_ps_string(get(Some(c), "text")).trim().is_empty()
                })
                .map(|c| to_ps_string(get(Some(c), "text")))
                .collect();
            if !say.is_empty() {
                talk.parts.push(Part {
                    t: "text".into(),
                    s: say.join("\n\n"),
                });
            }
        }
    } else if ieq(&kind, "custom_tool_call") {
        talk.parts.push(tool(cmd_line(&name, get(p, "input"))));
    } else if ieq(&kind, "function_call") {
        let args = to_ps_string(get(p, "arguments"));
        let a = parse(&args, fl);
        let run = get(a.as_ref(), "command")
            .filter(|r| truthy(Some(r)))
            .or_else(|| get(a.as_ref(), "cmd"));
        talk.parts.push(tool(cmd_line(&name, run)));
    } else if ieq(&kind, "local_shell_call") {
        let run = get(get(p, "action"), "command");
        talk.parts.push(tool(cmd_line("local_shell", run)));
    } else if ieq(&kind, "web_search_call") {
        let q = get(get(p, "action"), "query");
        talk.parts.push(tool(cmd_line("web_search", q)));
    }
    talk
}

fn agy_talk(line: &str, fl: Flavour, zone: Zone) -> Talk {
    let mut talk = Talk::default();
    if line.contains("\"USER_INPUT\"") {
        // Read-AgyPrompt is agy_text; a step with no prompt in it shows nothing
        if let Some(mut rec) = Rec::parse(line.as_bytes(), fl, zone) {
            let you = agy_text(&mut rec, fl);
            if !you.is_empty() {
                talk.prompt = true;
                talk.parts.push(Part {
                    t: "you".into(),
                    s: you,
                });
            }
        }
        return talk;
    }
    if !line.contains("\"PLANNER_RESPONSE\"") {
        return talk;
    }
    let Some(o) = parse(line, fl) else {
        return talk;
    };
    if !ieq(&to_ps_string(get(Some(&o), "type")), "PLANNER_RESPONSE") {
        return talk;
    }
    if let Some(Value::String(say)) = get(Some(&o), "content")
        && !say.trim().is_empty()
    {
        talk.parts.push(Part {
            t: "text".into(),
            s: say.clone(),
        });
    }
    let calls: Vec<&Value> = match get(Some(&o), "tool_calls") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(one) => vec![one],
        None => Vec::new(),
    };
    for c in calls.into_iter().filter(|c| truthy(Some(c))) {
        // the first argument's value, a JSON string decoded when it holds one
        let first = match get(Some(c), "args") {
            Some(Value::Object(m)) => m.values().next(),
            _ => None,
        };
        let arg = match first {
            Some(Value::String(s)) => Some(Value::String(
                match parse_tolerant_in(s.as_bytes(), fl).value {
                    Some(Value::String(d)) => d,
                    _ => s.clone(),
                },
            )),
            Some(Value::Null) | None => None,
            Some(other) => Some(Value::String(other.to_string())),
        };
        let name = to_ps_string(get(Some(c), "name"));
        talk.parts.push(tool(cmd_line(&name, arg.as_ref())));
    }
    talk.at = date_of_in(get(Some(&o), "created_at"), fl, zone);
    talk
}

/// A line of Copilot CLI's events.jsonl: what was typed is a user.message's
/// `data.content` (never `transformedContent`), an assistant.message its
/// text, a tool.execution_start a tool line.
fn copilot_talk(line: &str, fl: Flavour, zone: Zone) -> Talk {
    let mut talk = Talk::default();
    let Some(o) = parse(line, fl) else {
        return talk;
    };
    let kind = to_ps_string(get(Some(&o), "type"));
    let data = get(Some(&o), "data");
    let said = match get(data, "content") {
        Some(Value::String(s)) => s.trim(),
        _ => "",
    };
    match kind.as_str() {
        "user.message" if !said.is_empty() && !is_noise_in(said, fl) => {
            talk.prompt = true;
            talk.parts.push(Part {
                t: "you".into(),
                s: squash(said),
            });
        }
        "assistant.message" if !said.is_empty() => talk.parts.push(Part {
            t: "text".into(),
            s: said.to_string(),
        }),
        "tool.execution_start" => {
            let args = get(data, "arguments");
            let arg = get(args, "command").or_else(|| get(args, "path"));
            let name = to_ps_string(get(data, "toolName"));
            talk.parts.push(tool(cmd_line(&name, arg)));
        }
        _ => {}
    }
    talk.at = date_of_in(get(Some(&o), "timestamp"), fl, zone);
    talk
}

/// [Get-ChatqTalkLine](src/phone-down.ps1) of a Codex or Antigravity line:
/// the one reader of what such a line shows. Claude's turn keeps its own
/// loop, and any other provider shows nothing.
fn talk_line(who: Who, line: &str, fl: Flavour, zone: Zone) -> Talk {
    match who {
        Who::Codex => codex_talk(line, fl, zone),
        Who::Antigravity => agy_talk(line, fl, zone),
        Who::CopilotCli => copilot_talk(line, fl, zone),
        Who::Claude | Who::Other => Talk::default(),
    }
}

/// [Get-ChatqTurnText](src/phone-down.ps1): the last turn of a Claude
/// transcript, for the phone: everything after the last real prompt, Claude's
/// text, one line per tool it used, what the user answered Claude's question
/// (a `you` part), and Claude Code's own `<synthetic>`
/// records (a limit, a 529) as a note, in order. The tail is read, 4 MB and
/// then 16 MB when the prompt is further back; a turn longer than that is the
/// part that fits. Over `max` characters the front goes. None for no file, no
/// tail, or no turn found.
pub fn turn_text(path: &Path, max: i64, fl: Flavour, zone: Zone) -> Option<Turn> {
    turn_text_of(path, max, "claude", fl, zone)
}

/// [Get-ChatqAssistantParts](src/phone-down.ps1): what an assistant record's
/// `message` says, in order: its text (a note where Claude Code wrote it) and
/// a line for each tool it called.
fn assistant_parts(msg: Option<&Value>) -> Vec<Part> {
    let synthetic = ieq(&to_ps_string(get(msg, "model")), "<synthetic>");
    let blocks: Vec<&Value> = match get(msg, "content") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(one) => vec![one],
        None => Vec::new(),
    };
    let mut parts = Vec::new();
    for b in blocks.into_iter().filter(|b| truthy(Some(b))) {
        let kind = get(Some(b), "type");
        if eq_str(kind, "text") && !to_ps_string(get(Some(b), "text")).trim().is_empty() {
            parts.push(Part {
                t: if synthetic { "note" } else { "text" }.into(),
                s: to_ps_string(get(Some(b), "text")),
            });
        } else if eq_str(kind, "tool_use") {
            parts.push(tool(tool_line(b)));
        }
    }
    parts
}

/// A Claude assistant line's record and its `message`, where it is one the
/// phone is told about: not a side chat's.
fn assistant_record(line: &str, fl: Flavour) -> Option<Value> {
    let o = parse(line, fl)?;
    let said = ieq(&to_ps_string(get(Some(&o), "type")), "assistant")
        && !eq_true(get(Some(&o), "isSidechain"))
        && truthy(get(Some(&o), "message"));
    said.then_some(o)
}

/// Whether pwsh 7 may read `line` otherwise than this does: it makes a
/// DateTime of a date-shaped string, so a text, a prompt or a tool's argument
/// that is one is not guessed at. Only the records' own times are read as
/// times. Antigravity's first tool argument as a list or an object is written
/// back as JSON by ConvertTo-Json, which is not guessed at either.
fn read_otherwise(line: &str, who: Who, fl: Flavour) -> bool {
    fn dated_text(v: &Value, fl: Flavour) -> bool {
        match v {
            // JSON inside a string is parsed again where it is read
            Value::String(s) if s.starts_with(['{', '[', '"']) => {
                parse_tolerant_in(s.as_bytes(), fl)
                    .value
                    .is_some_and(|v| dated_text(&v, fl))
            }
            Value::String(_) => dated(v, fl),
            Value::Array(a) => a.iter().any(|v| dated_text(v, fl)),
            Value::Object(m) => m
                .iter()
                .any(|(k, v)| !ieq(k, "timestamp") && !ieq(k, "created_at") && dated_text(v, fl)),
            _ => false,
        }
    }
    let structured = who == Who::Antigravity
        && parse(line, fl).is_some_and(|o| {
            let calls = match get(Some(&o), "tool_calls") {
                Some(Value::Array(a)) => a.clone(),
                Some(one) => vec![one.clone()],
                None => Vec::new(),
            };
            calls.iter().any(|c| {
                matches!(get(Some(c), "args"), Some(Value::Object(m))
                    if matches!(m.values().next(), Some(Value::Array(_) | Value::Object(_))))
            })
        });
    structured || (fl == Flavour::Core && parse(line, fl).is_some_and(|o| dated_text(&o, fl)))
}

/// [Read-ChatqBytesAt](src/phone-down.ps1): `count` bytes of an open file from
/// `at`, fewer where the file ends first.
fn read_at(f: &mut File, at: u64, count: u64) -> Option<Vec<u8>> {
    f.seek(SeekFrom::Start(at)).ok()?;
    let mut buf = Vec::new();
    f.take(count).read_to_end(&mut buf).ok()?;
    Some(buf)
}

/// [Get-ChatqLineIndex](src/phone-down.ps1): where each whole line of `buf`
/// starts and ends, the `\n` not in it. `drop_first`: the first piece is part
/// of a line. `keep_tail`: a last piece with no `\n` counts.
fn line_index(buf: &[u8], drop_first: bool, keep_tail: bool) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let mut pos = 0;
    let mut first = true;
    while pos < buf.len() {
        let skip = first && drop_first;
        let Some(n) = buf[pos..].iter().position(|b| *b == b'\n') else {
            if keep_tail && !skip {
                lines.push((pos, buf.len()));
            }
            break;
        };
        if !skip {
            lines.push((pos, pos + n));
        }
        first = false;
        pos += n + 1;
    }
    lines
}

/// The lines of a window of a transcript, each decoded on its own
/// ([Get-ChatqLineText](src/phone-down.ps1)): offsets never come from a
/// decoded string.
struct Window {
    buf: Vec<u8>,
    start: u64,
    lines: Vec<(usize, usize)>,
}

impl Window {
    fn len(&self) -> usize {
        self.lines.len()
    }

    fn text(&self, i: usize, fl: Flavour) -> String {
        let (s, e) = self.lines[i];
        get_string(&self.buf[s..e], fl)
    }

    /// The byte offset of line `i` in the file.
    fn at(&self, i: usize) -> i64 {
        (self.start + self.lines[i].0 as u64) as i64
    }

    /// Whether it holds the file's BOM, which the readers may not take
    /// alike.
    fn marked(&self) -> bool {
        self.start == 0 && self.buf.starts_with(b"\xEF\xBB\xBF")
    }
}

/// [Get-ChatqTurnText](src/phone-down.ps1)'s switches: `-SkipSummary` and
/// `-End` (0 or less is the file as it is).
#[derive(Clone, Copy, Default)]
pub struct TurnOpts {
    pub skip_summary: bool,
    pub end: i64,
}

/// A turn with `-From`, and whether PowerShell may read it otherwise.
pub struct LastTurn {
    pub turn: Turn,
    /// the byte offset of the line the turn's earliest part came from
    pub from: i64,
    pub otherwise: bool,
}

/// [turn_text] of `provider`'s transcript, in any case: Codex's and
/// Antigravity's lines are read by [talk_line] (the prompt is its prompt, the
/// parts after it its parts, the time the last line that showed something
/// had); an unknown provider's show nothing, as the PowerShell's do.
pub fn turn_text_of(
    path: &Path,
    max: i64,
    provider: &str,
    fl: Flavour,
    zone: Zone,
) -> Option<Turn> {
    last_turn(path, max, provider, TurnOpts::default(), fl, zone).map(|t| t.turn)
}

/// [Get-ChatqTurnText](src/phone-down.ps1) whole: [turn_text_of] with its
/// switches, and `From`.
pub fn last_turn(
    path: &Path,
    max: i64,
    provider: &str,
    opts: TurnOpts,
    fl: Flavour,
    zone: Zone,
) -> Option<LastTurn> {
    if path.as_os_str().is_empty() || !path.exists() {
        return None;
    }
    let who = Who::of(provider);
    let mut f = open_read(path).ok()?;
    // the length once, from the handle the bytes are read through
    let mut len = f.metadata().ok()?.len();
    if opts.end > 0 {
        if opts.end as u64 > len {
            return None;
        }
        len = opts.end as u64;
    }
    if len == 0 {
        return None;
    }
    for size in TAILS {
        let start = len.saturating_sub(size);
        let buf = read_at(&mut f, start, len - start)?;
        // the first line of a tail is cut in two
        let lines = line_index(&buf, start > 0, true);
        let w = Window { buf, start, lines };
        let n = w.len();
        let prompt = (0..n).rev().find(|&i| {
            let l = w.text(i, fl);
            match who {
                Who::Claude => {
                    !(opts.skip_summary && l.contains("\"isCompactSummary\":true"))
                        && real_prompt(&l, fl)
                }
                _ => talk_line(who, &l, fl, zone).prompt,
            }
        });
        if prompt.is_none() && start > 0 {
            continue;
        }
        let mut otherwise =
            w.marked() || prompt.is_some_and(|i| read_otherwise(&w.text(i, fl), who, fl));
        let mut parts: Vec<Part> = Vec::new();
        let mut part_at: Vec<i64> = Vec::new();
        let mut at: Option<Value> = None;
        let mut talk_at: Option<Instant> = None;
        for i in prompt.map_or(0, |p| p + 1)..n {
            let l = w.text(i, fl);
            let had = parts.len();
            if who != Who::Claude {
                let tl = talk_line(who, &l, fl, zone);
                if !tl.parts.is_empty() {
                    parts.extend(tl.parts);
                    if tl.at.is_some() {
                        talk_at = tl.at;
                    }
                }
            } else if !l.contains("\"type\":\"assistant\"") {
                if let Some(s) = ask_answer_text(&l, fl) {
                    parts.push(Part { t: "you".into(), s });
                }
            } else if let Some(o) = assistant_record(&l, fl) {
                if truthy(get(Some(&o), "timestamp")) {
                    at = get(Some(&o), "timestamp").cloned();
                }
                parts.extend(assistant_parts(get(Some(&o), "message")));
            }
            part_at.resize(parts.len(), w.at(i));
            if parts.len() > had {
                otherwise |= read_otherwise(&l, who, fl);
            }
        }
        let sel = select_parts_tail(&parts, max);
        let from = if sel.cut > 0 {
            part_at
                .get(parts.len() - sel.parts.len())
                .copied()
                .unwrap_or(0)
        } else if let Some(p) = prompt {
            w.at(p)
        } else if n > 0 {
            w.at(0)
        } else {
            start as i64
        };
        return Some(LastTurn {
            turn: Turn {
                parts: sel.parts,
                cut: sel.cut,
                at: if who == Who::Claude {
                    date_of_in(at.as_ref(), fl, zone)
                } else {
                    talk_at
                },
            },
            from,
            otherwise,
        });
    }
    None
}

/// [Get-ChatqEarlierText](src/phone-down.ps1)'s window and its cap.
const EARLIER: (u64, u64) = (8 << 20, 16 << 20);

/// What one Claude line shows as earlier talk,
/// [Get-ChatqEarlierLineParts](src/phone-down.ps1): a compaction's boundary
/// (`cmp`), a typed prompt or a slash command or an answered question (`you`),
/// and Claude's text, tools and notes. A compaction's summary is never a
/// `you`.
fn claude_earlier_parts(line: &str, fl: Flavour, zone: Zone) -> Vec<Part> {
    let you = |s: String| vec![Part { t: "you".into(), s }];
    if line.contains("\"subtype\":\"compact_boundary\"") {
        let Some(o) = parse(line, fl) else {
            return Vec::new();
        };
        let Some(Value::String(content)) = get(Some(&o), "content") else {
            return Vec::new();
        };
        if !ieq(&to_ps_string(get(Some(&o), "type")), "system")
            || !ieq(&to_ps_string(get(Some(&o), "subtype")), "compact_boundary")
            || eq_true(get(Some(&o), "isSidechain"))
        {
            return Vec::new();
        }
        let mut s = content.clone();
        if let Some(when) = date_of_in(get(Some(&o), "timestamp"), fl, zone) {
            s.push_str(&format!(" \u{b7} {}", zone.wall(when).format("%H:%M")));
        }
        return vec![Part { t: "cmp".into(), s }];
    }
    if line.contains("\"type\":\"user\"") {
        if line.contains("\"isCompactSummary\":true") {
            return Vec::new();
        }
        if let Some(s) = ask_answer_text(line, fl) {
            return you(s);
        }
        if !real_prompt(line, fl) {
            return Vec::new();
        }
        if let Some(slash) = read_slash_command_in(line, fl, zone).filter(|s| !s.is_empty()) {
            return you(slash);
        }
        let Some(o) = parse(line, fl) else {
            return Vec::new();
        };
        let say = match get(get(Some(&o), "message"), "content") {
            Some(Value::String(c)) => c.trim().to_string(),
            content => {
                let blocks: Vec<&Value> = match content {
                    Some(Value::Array(a)) => a.iter().collect(),
                    Some(one) => vec![one],
                    None => Vec::new(),
                };
                blocks
                    .into_iter()
                    .filter(|b| truthy(Some(b)) && eq_str(get(Some(b), "type"), "text"))
                    .map(|b| to_ps_string(get(Some(b), "text")))
                    .filter(|t| !t.trim().is_empty() && !t.trim_start().starts_with('<'))
                    .map(|t| t.trim().to_string())
                    .collect::<Vec<_>>()
                    .join("\n\n")
            }
        };
        if say.is_empty() || say.starts_with('<') {
            return Vec::new();
        }
        return you(say);
    }
    if line.contains("\"type\":\"assistant\"")
        && let Some(o) = assistant_record(line, fl)
    {
        return assistant_parts(get(Some(&o), "message"));
    }
    Vec::new()
}

/// What [Get-ChatqEarlierText](src/phone-down.ps1) returns, `@{ Parts; Cut;
/// From; Top }`, and whether PowerShell may read it otherwise.
pub struct Earlier {
    pub parts: Vec<Part>,
    pub cut: i64,
    pub from: i64,
    pub top: bool,
    pub otherwise: bool,
}

/// [Get-ChatqEarlierText](src/phone-down.ps1): whole lines back from the line
/// start `before` until their text reaches `max` characters or the window's
/// lines are used up. None for no file or a `before` that is no line start of
/// it.
pub fn earlier_text(
    path: &Path,
    before: i64,
    max: i64,
    provider: &str,
    fl: Flavour,
    zone: Zone,
) -> Option<Earlier> {
    earlier_within(path, before, max, provider, EARLIER, fl, zone)
}

/// [earlier_text] with its window and the cap it grows to.
pub fn earlier_within(
    path: &Path,
    before: i64,
    max: i64,
    provider: &str,
    (window, cap): (u64, u64),
    fl: Flavour,
    zone: Zone,
) -> Option<Earlier> {
    if path.as_os_str().is_empty() || before < 1 {
        return None;
    }
    let before = before as u64;
    let who = Who::of(provider);
    let mut f = open_read(path).ok()?;
    if before > f.metadata().ok()?.len() || read_at(&mut f, before - 1, 1)? != b"\n" {
        return None;
    }
    let mut size = window.max(1);
    let cap = cap.max(size);
    let w = loop {
        let start = before.saturating_sub(size);
        let buf = read_at(&mut f, start, before - start)?;
        let lines = line_index(&buf, start > 0, false);
        if !lines.is_empty() || start == 0 {
            break Window { buf, start, lines };
        }
        if size >= cap {
            // one line longer than the cap: past it, unread
            let mut at = start;
            let mut edge = 0;
            while at > 0 {
                let n = at.min(1 << 20);
                at -= n;
                let chunk = read_at(&mut f, at, n)?;
                if let Some(k) = chunk.iter().rposition(|b| *b == b'\n') {
                    edge = at + k as u64 + 1;
                    break;
                }
            }
            return Some(Earlier {
                parts: vec![Part {
                    t: "note".into(),
                    s: "a line too long to read was left out".into(),
                }],
                cut: 0,
                from: edge as i64,
                top: edge == 0,
                otherwise: false,
            });
        }
        size = (size * 4).min(cap);
    };
    let mut groups: Vec<Vec<Part>> = Vec::new();
    let mut total = 0;
    let mut edge = before as i64;
    let mut otherwise = w.marked();
    for i in (0..w.len()).rev() {
        edge = w.at(i);
        let l = w.text(i, fl);
        let parts = match who {
            Who::Claude => claude_earlier_parts(&l, fl, zone),
            _ => talk_line(who, &l, fl, zone).parts,
        };
        if !parts.is_empty() {
            otherwise |= read_otherwise(&l, who, fl);
            total += parts.iter().map(|p| units(&p.s)).sum::<i64>();
            groups.push(parts);
        }
        if total >= max {
            break;
        }
    }
    let parts: Vec<Part> = groups.into_iter().rev().flatten().collect();
    let sel = select_parts_tail(&parts, max);
    Some(Earlier {
        parts: sel.parts,
        cut: sel.cut,
        from: edge,
        top: edge == 0,
        otherwise,
    })
}

/// The chat a board's `read` or `earlier` names, the handle's record as
/// [Get-ChatqRowById](src/commands.ps1) finds it. None where it finds none,
/// which it says; Err where the index's row is one only PowerShell makes.
fn looked_up(p: &Paths, env: &autoscan::Env, pick: &Pick) -> Result<Option<NewRow>, ()> {
    let held = |v: &Option<String>| v.clone().unwrap_or_default();
    let (provider, path) = (held(&pick.provider), held(&pick.path));
    let row = row_by_id(
        p,
        env,
        &held(&pick.session_id),
        &provider,
        &path,
        &held(&pick.cwd),
    );
    // [row_by_id] describes no Codex chat the index lacks, nor an Antigravity
    // one only its prompts can title
    if row.is_none()
        && !provider.is_empty()
        && !ieq(&provider, "claude")
        && Path::new(&path).is_file()
    {
        return Err(());
    }
    Ok(row)
}

/// What a board's `read` or `earlier` is answered with, read before anything
/// is saved.
pub enum Look {
    /// refused, in these words
    Refused(&'static str),
    /// `read`: the chat's last turn; `path` and `len` are what the handle
    /// keeps once it has gone
    Read {
        title: String,
        turn: Turn,
        from: i64,
        path: String,
        len: Option<i64>,
    },
    /// `earlier`: a page of the talk before what the phone has
    Earlier(Earlier),
}

const FULL_OFF: &str = "whole answers are off on the PC - chatnotify -FullText on";
const GONE: &str = "that chat is gone";

/// The `read` of [Invoke-ChatqCompose](src/phone-board.ps1) up to its send:
/// reply.full on, the row, the transcript's length noted before it is read,
/// the last turn. None where only PowerShell reads it.
pub fn plan_read(
    p: &Paths,
    env: &autoscan::Env,
    pick: &Pick,
    full: bool,
    max: i64,
) -> Option<Look> {
    if !full {
        return Some(Look::Refused(FULL_OFF));
    }
    let Some(row) = looked_up(p, env, pick).ok()? else {
        return Some(Look::Refused(GONE));
    };
    let len = fs::metadata(&row.path)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.len() as i64);
    let opts = TurnOpts {
        skip_summary: true,
        end: 0,
    };
    let path = Path::new(&row.path);
    let turn = last_turn(path, max, &row.provider, opts, env.fl, env.zone);
    if turn.as_ref().is_some_and(|t| t.otherwise) {
        return None;
    }
    let Some(t) = turn.filter(|t| !t.turn.parts.is_empty()) else {
        return Some(Look::Refused("that chat has no answer yet"));
    };
    Some(Look::Read {
        title: format_title(&row.title, 60),
        turn: t.turn,
        from: t.from,
        path: row.path,
        len,
    })
}

/// The `earlier` of [Invoke-ChatqCompose](src/phone-board.ps1) up to its
/// send. `from` is the payload's; `alert` is whether the handle was an alert's
/// id, whose first page (`from` -1) ends where the alert's turn began. None
/// where only PowerShell reads it.
pub fn plan_earlier(
    p: &Paths,
    env: &autoscan::Env,
    (pick, alert): (&Pick, bool),
    from: Option<&Value>,
    full: bool,
    max: i64,
) -> Option<Look> {
    if !full {
        return Some(Look::Refused(FULL_OFF));
    }
    let Some(row) = looked_up(p, env, pick).ok()? else {
        return Some(Look::Refused(GONE));
    };
    // `$fromAt -is [int] ... -and $fromAt -eq [Math]::Floor($fromAt) -and
    // [Math]::Abs($fromAt) -lt 9e15`
    let before = match from {
        Some(Value::Number(n)) => n
            .as_f64()
            .filter(|x| x.fract() == 0.0 && x.abs() < 9e15)
            .map(|x| x as i64),
        _ => None,
    };
    let (path, provider) = (Path::new(&row.path), row.provider.as_str());
    let page = match before {
        Some(-1) if alert => {
            // Get-ChatqTurnText -From -End ([int64]$Pick.len), with no
            // -SkipSummary: the alert's own answer starts after a mid-turn
            // summary, so this page ends there
            let opts = TurnOpts {
                skip_summary: false,
                end: pick.len.unwrap_or(0),
            };
            match last_turn(path, max, provider, opts, env.fl, env.zone) {
                Some(t) if t.otherwise => return None,
                // the alert's turn is the chat's first: nothing above it
                Some(t) if t.from == 0 => Some(Earlier {
                    parts: Vec::new(),
                    cut: 0,
                    from: 0,
                    top: true,
                    otherwise: false,
                }),
                Some(t) => earlier_text(path, t.from, max, provider, env.fl, env.zone),
                None => None,
            }
        }
        Some(before) => earlier_text(path, before, max, provider, env.fl, env.zone),
        None => None,
    };
    Some(match page {
        Some(page) if page.otherwise => return None,
        Some(page) => Look::Earlier(page),
        None => Look::Refused("that chat's transcript changed - open it again"),
    })
}

impl Look {
    /// The body of it under the request's `cid`, and None for a refusal,
    /// which goes as an ack.
    pub fn body(&self, cid: &str, ts: i64) -> Option<Value> {
        let parts = |p: &[Part]| Value::Array(p.iter().map(Part::to_json).collect());
        match self {
            Look::Refused(_) => None,
            Look::Read {
                title, turn, from, ..
            } => Some(
                json!({"v": 3, "kind": "reply", "ref": cid, "ts": ts, "event": "",
                "title": title, "at": turn.at.map(stamp_utc), "cut": turn.cut,
                "parts": parts(&turn.parts), "from": from}),
            ),
            Look::Earlier(e) => Some(json!({"v": 3, "kind": "earlier", "ref": cid, "ts": ts,
                "from": e.from, "top": e.top, "cut": e.cut, "parts": parts(&e.parts)})),
        }
    }
}

/// [Get-ChatqJobTurnText](src/phone-down.ps1): the last turn of a job chatq
/// ran, from its own log: the entries after the log's last init (one run), its
/// text and tool lines, Claude and Codex alike. The whole log, so the run's
/// start is found however long it ran. A job with no log falls back on its
/// transcript, read as its provider's. The shape of [turn_text], or None.
pub fn job_turn_text(cx: &Ctx, job: &Value, max: i64) -> Option<Turn> {
    let id = to_ps_string(get(Some(job), "id"));
    let e = joblog::entries(cx.paths, &id, 0, cx.fl);
    let from = e
        .iter()
        .rposition(|x| x.kind == Kind::Init)
        .map_or(0, |i| i + 1);
    let parts: Vec<Part> = e[from..]
        .iter()
        .filter_map(|x| match x.kind {
            Kind::Text if !x.text.trim().is_empty() => Some(("text", x)),
            Kind::Tool => Some(("tool", x)),
            _ => None,
        })
        .map(|(t, x)| Part {
            t: t.into(),
            s: x.text.clone(),
        })
        .collect();
    if !parts.is_empty() {
        let sel = select_parts_tail(&parts, max);
        // a job with no end time says when its log was last written
        let when = date_of_in(get(Some(job), "endedAt"), cx.fl, cx.zone).or_else(|| {
            let log = cx.paths.log_dir().join(format!("{id}.jsonl"));
            fs::metadata(log)
                .and_then(|m| m.modified())
                .ok()
                .map(Instant::from)
        });
        return Some(Turn {
            parts: sel.parts,
            cut: sel.cut,
            at: when,
        });
    }
    if truthy(get(Some(job), "provider")) && truthy(get(Some(job), "path")) {
        let path = to_ps_string(get(Some(job), "path"));
        let provider = to_ps_string(get(Some(job), "provider"));
        return turn_text_of(Path::new(&path), max, &provider, cx.fl, cx.zone);
    }
    None
}

/// [Write-ChatqReplyLog](src/phone.ps1): `text` on one line (each run of line
/// breaks a space), as `phone: <text>` in the watcher's log and as itself in
/// replies.log. A write that fails is let go.
fn reply_log(cx: &Ctx, text: &str) {
    let mut one = String::with_capacity(text.len());
    let mut run = false;
    for c in text.chars() {
        let brk = c == '\r' || c == '\n';
        if !brk {
            one.push(c);
        } else if !run {
            one.push(' ');
        }
        run = brk;
    }
    (cx.log)(&format!("phone: {one}"));
    let _ = add_log_line_in(&cx.paths.log_dir(), "replies.log", &one, cx.now, cx.zone);
}

/// [Write-ChatqDownError](src/phone-down.ps1): a failed send, in replies.log
/// as `down: <text>`, one line per 10 minutes. `err_at` is the caller's
/// `Carry.down_error_at`.
fn down_error(cx: &Ctx, err_at: &mut Option<Instant>, text: &str) {
    if err_at.is_some_and(|t| cx.now - t < ERROR_EVERY) {
        return;
    }
    *err_at = Some(cx.now);
    reply_log(cx, &format!("down: {text}"));
}

/// [Invoke-ChatqDownRequest](src/phone-down.ps1): one request to the down
/// topic, `text/plain` with no charset, 8 s, no retry. None when it went, else
/// what went wrong. A failure with no words is no failure, as `if ($err)`
/// counts it.
fn down_request(
    cx: &Ctx,
    method: Method,
    url: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> Option<String> {
    let r = Request {
        method,
        url,
        headers,
        content_type: Some("text/plain"),
        body: body.as_bytes(),
        timeout: TIMEOUT,
    };
    cx.transport.send(&r).err().filter(|e| !e.is_empty())
}

/// What [Send-ChatqDown](src/phone-down.ps1) returns: `@{ Ok; Error; Bytes;
/// Attached; Cut; Kept; Spent }`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sent {
    pub ok: bool,
    pub error: Option<String>,
    /// the sealed text's length
    pub bytes: usize,
    /// it went as an attachment (a PUT)
    pub attached: bool,
    /// the characters the last round of cutting left out
    pub cut: i64,
    /// the relay keeps it: nothing went to ntfy.sh and nothing was counted
    pub kept: bool,
    /// the relay did not keep it and the day's count is used, so it did not
    /// go to ntfy.sh either
    pub spent: bool,
}

/// `$Body[$key] = $v`: a key that is there (an ordered hashtable's keys ignore
/// case) keeps its place, a new one goes last.
fn set_key(body: &mut Value, key: &str, v: Value) {
    let Some(m) = body.as_object_mut() else {
        return;
    };
    match m.keys().find(|k| ieq(k, key)).cloned() {
        Some(k) => {
            m.insert(k, v);
        }
        None => {
            m.insert(key.to_string(), v);
        }
    }
}

/// `$Body.Contains($key)`.
fn has_key(body: &Value, key: &str) -> bool {
    get(Some(body), key).is_some()
}

/// `@($Body[$key])`: a list is its items, anything else (a null too) one.
fn rows_of(body: &Value, key: &str) -> Vec<Value> {
    match get(Some(body), key) {
        Some(Value::Array(a)) => a.clone(),
        Some(v) => vec![v.clone()],
        None => Vec::new(),
    }
}

/// `[int]$Body[$key]`: 0 for none.
fn int_of(body: &Value, key: &str, fl: Flavour) -> i64 {
    ps_int(get(Some(body), key), fl).map_or(0, i64::from)
}

/// The body as JSON, sealed for `did` with a fresh IV: `$seal` in
/// Send-ChatqDown. Err is Protect-ChatqDownMessage's throw.
fn seal_of(cx: &Ctx, master: &[u8], did: &str, body: &Value) -> Result<String, String> {
    let mut iv = [0u8; 16];
    (cx.random)(&mut iv);
    seal_down(master, did, &body.to_string(), &iv)
}

/// [Send-ChatqDown](src/phone-down.ps1): one message to the down topic, `body`
/// (an object, `v` first) as JSON, sealed for `did`. Up to 3,900 sealed
/// characters it goes inline (a POST, kept by ntfy.sh 12 hours). Longer, as
/// one attachment (a PUT with X-Filename, kept 3 hours, 2 MB at most for an
/// address with no account). Over that, or a server that refuses the PUT, a
/// whole answer's parts are cut from the front until it fits inline and its
/// cut says how much; a board's or a list's rows are halved, `more` saying how
/// many went. One try, 8 s. Never fails: failures are in the answer and go to
/// replies.log.
///
/// With a relay the phone looks at ([ReplyConfig::keep]) the whole sealed text, however long, is
/// first POSTed to `<relay>/<topic>/keep?title=<did>`. Kept there, that is
/// all: nothing goes to ntfy.sh and nothing is counted. Not kept, for any
/// reason (a relay with no store answers 404): `fallback` None stops there
/// (-NoFallback); else its kind is taken from the day's count (-Count) and it
/// goes to ntfy.sh as above, or not at all with the count used
/// ([Sent::spent]). Without a relay `fallback` means nothing: the caller has
/// counted already.
///
/// Where PowerShell would never get out of its loop (a body whose parts are
/// all gone and that is still over 3,900, a title of thousands of characters,
/// or one a round no longer shrinks) this gives the error "too long to go
/// inline" instead.
pub fn send_down(
    cx: &Ctx,
    err_at: &mut Option<Instant>,
    did: &str,
    mut body: Value,
    fallback: Option<DownKind>,
) -> Sent {
    send_down_in_place(cx, err_at, did, &mut body, fallback)
}

/// [send_down] over the caller's body, which keeps any cut made to it, as
/// PowerShell's does.
fn send_down_in_place(
    cx: &Ctx,
    err_at: &mut Option<Instant>,
    did: &str,
    body: &mut Value,
    fallback: Option<DownKind>,
) -> Sent {
    let mut out = Sent::default();
    let master: &[u8] = cx.rc.master.as_deref().map_or(&[], |m| m.as_slice());
    let Some(topic) = down_topic(master) else {
        out.error = Some("no phone paired".into());
        return out;
    };
    match send_inner(cx, err_at, did, body, &topic, fallback, &mut out) {
        Ok(()) => out,
        Err(e) => {
            down_error(cx, err_at, &format!("{did} not sent - {e}"));
            out.ok = false;
            out.error = Some(e);
            out
        }
    }
}

/// `settled` (native/SPEC.md 5.5.9): the prompt behind the alert `aid` ended
/// as `state` by something other than the phone's answer, so the page stops
/// offering its buttons.
pub fn send_settled(cx: &Ctx, aid: &str, state: &str) -> Sent {
    let body =
        json!({"v": 1, "kind": "settled", "aid": aid, "state": state, "at": stamp_utc(cx.now)});
    send_down(cx, &mut None, aid, body, Some(DownKind::Other))
}

/// [send_down]'s `try`: Err is what it throws.
fn send_inner(
    cx: &Ctx,
    err_at: &mut Option<Instant>,
    did: &str,
    body: &mut Value,
    topic: &str,
    fallback: Option<DownKind>,
    out: &mut Sent,
) -> Result<(), String> {
    let master: &[u8] = cx.rc.master.as_deref().map_or(&[], |m| m.as_slice());
    let url = &format!("{}/{topic}", cx.rc.server);
    let mut said = false;
    if let Some(relay) = &cx.rc.keep {
        // a board's "left" counts ntfy.sh's day, which a kept one does not
        // spend: it goes without, so the page warns of nothing. Only a board
        // that falls back on ntfy.sh carries it
        let mut keep = body.clone();
        if let Some(m) = keep.as_object_mut() {
            m.retain(|k, _| !ieq(k, "left"));
        }
        let sealed = seal_of(cx, master, did, &keep)?;
        let to = format!("{relay}/{topic}/keep?title={did}");
        let Some(err) = down_request(cx, Method::Post, &to, &[], &sealed) else {
            out.ok = true;
            out.kept = true;
            out.bytes = sealed.len();
            return Ok(());
        };
        let at = *err_at;
        down_error(cx, err_at, &format!("the relay did not keep {did} - {err}"));
        // that line took the 10 minutes' one: ntfy.sh refusing too still says so
        said = *err_at != at;
        let Some(kind) = fallback else {
            out.error = Some(err);
            return Ok(());
        };
        // counted here, in a lock block of its own, never around a send
        if !add_down_count(cx, kind) {
            out.spent = true;
            out.error = Some("the day's budget is used".into());
            return Ok(());
        }
    }
    let mut sealed = seal_of(cx, master, did, body)?;
    let h = [
        ("X-Title", did),
        ("X-Firebase", "no"),
        ("X-Cache", "yes"),
        ("X-Priority", "1"),
    ];
    if sealed.len() > INLINE && sealed.len() <= ATTACH_MAX {
        let name = format!("{did}.txt");
        let ph = [
            h[0],
            h[1],
            h[2],
            h[3],
            ("X-Filename", &name),
            ("X-Message", "chatq"),
        ];
        match down_request(cx, Method::Put, url, &ph, &sealed) {
            None => {
                out.ok = true;
                out.attached = true;
                out.bytes = sealed.len();
                return Ok(());
            }
            Some(err) => down_error(
                cx,
                err_at,
                &format!("an attachment for {did} was refused ({err}) - cut to go inline"),
            ),
        }
    }
    if sealed.len() > INLINE && body.is_object() && !has_key(body, "parts") {
        // A board or a list too long to go inline, and no attachment: the rows
        // that matter least go first, half of what is left of one each time
        for key in ["recent", "chats", "folders", "queue", "cut", "open"] {
            while sealed.len() > INLINE && has_key(body, key) && !rows_of(body, key).is_empty() {
                let rows = rows_of(body, key);
                let keep = rows.len() / 2;
                set_key(body, key, Value::Array(rows[..keep].to_vec()));
                let more = int_of(body, "more", cx.fl) + (rows.len() - keep) as i64;
                set_key(body, "more", more.into());
                sealed = seal_of(cx, master, did, body)?;
            }
        }
    }
    if sealed.len() > INLINE {
        // only a whole answer can be cut: its parts, from the front
        let parts: Vec<Part> = if body.is_object() && has_key(body, "parts") {
            rows_of(body, "parts").iter().map(Part::of).collect()
        } else {
            Vec::new()
        };
        let too_long =
            |sealed: &str| format!("{} characters sealed, too long to go inline", sealed.len());
        if parts.is_empty() {
            let e = too_long(&sealed);
            down_error(cx, err_at, &e);
            out.error = Some(e);
            return Ok(());
        }
        let cut0 = int_of(body, "cut", cx.fl);
        let mut max: i64 = parts.iter().map(|p| units(&p.s)).sum();
        while sealed.len() > INLINE && max > 0 {
            // `[int]($max * 0.75)` rounds half to even
            let next = (max as f64 * 0.75).round_ties_even() as i64;
            if next >= max {
                break;
            }
            max = next;
            let sel = select_parts_tail(&parts, max);
            set_key(
                body,
                "parts",
                Value::Array(sel.parts.iter().map(Part::to_json).collect()),
            );
            set_key(body, "cut", (cut0 + sel.cut).into());
            out.cut = sel.cut;
            sealed = seal_of(cx, master, did, body)?;
        }
        if sealed.len() > INLINE {
            let e = too_long(&sealed);
            down_error(cx, err_at, &e);
            out.error = Some(e);
            return Ok(());
        }
    }
    if let Some(err) = down_request(cx, Method::Post, url, &h, &sealed) {
        if said {
            *err_at = None;
        }
        down_error(cx, err_at, &format!("{did} not sent - {err}"));
        out.error = Some(err);
        return Ok(());
    }
    out.ok = true;
    out.bytes = sealed.len();
    Ok(())
}

/// [Add-ChatqDownCount](src/phone-down.ps1): the day's down messages, counted
/// before one is sent, in a lock block of its own. ntfy.sh gives an address
/// with no account 250 messages a day, and alerts through ntfy spend the same
/// ones: whole answers stop at reply.downPerDay (150), and lists, boards and
/// acks at 50 more. The day is the local date. True when this one may go;
/// false too when replies.json cannot be saved.
pub fn add_down_count(cx: &Ctx, kind: DownKind) -> bool {
    let cap = if cx.rc.down_per_day > 0 {
        cx.rc.down_per_day
    } else {
        150
    };
    let day = cx.zone.wall(cx.now).format("%Y-%m-%d").to_string();
    // a reply.hours only PowerShell reads is 0 here, which use_state reads from
    // config.json again and fails on, as it does for the registry's writes
    let hours = cx.rc.hours.unwrap_or(0.0);
    replystate::use_state(cx.paths, hours, cx.now, cx.fl, cx.zone, |st| {
        st.add_down_count(kind, cap, &day)
    })
    .unwrap_or(false)
}

impl Sender<'_> {
    /// The down channel as `cfg`, config.json, has it now, for what answers
    /// one message of the phone's.
    pub(crate) fn on_down<T>(&self, cfg: &Value, f: impl FnOnce(&Ctx) -> T) -> T {
        let now = self.env.now();
        let zone = self.env.zone();
        let mut rc = replyconfig::read_in(cfg, now, self.fl, zone);
        if rc.server_default
            && let Some(s) = self.env.reply_server()
        {
            rc.server = s;
        }
        let random = |b: &mut [u8]| self.env.random(b);
        let ask = |j: &Value| self.env.ask_view(j);
        f(&Ctx {
            paths: self.paths,
            rc: &rc,
            transport: self.transport,
            now,
            fl: self.fl,
            zone,
            culture: self.culture,
            random: &random,
            log: self.log,
            ask: &ask,
        })
    }

    /// [Send-ChatqComposeAck](src/phone-board.ps1): the PC's word on a compose
    /// act, `{v:3, kind:'ack', ref, ts, act, ok, say, seq}` on the down topic
    /// under the request's `cid`; `seq` 0 is left out. [Sender::read_act] uses
    /// it too, for an alert's `read` that was not sent: the ref is then the
    /// alert's id and the act `read` (native/vectors/reply-receive.json). With
    /// a relay a day's
    /// message is counted only if it falls back on ntfy.sh, without one the
    /// caller took it already. Returns the line for replies.log when the
    /// day's are used up.
    pub fn compose_ack(
        &self,
        carry: &mut Carry,
        cid: &str,
        act: &str,
        ok: bool,
        say: &str,
        seq: i64,
    ) -> Option<String> {
        let cfg = read_config(&self.paths.config(), self.fl);
        let sent = self.on_down(&cfg, |cx| {
            let ts = cx.now.timestamp_millis();
            let mut body = json!({"v": 3, "kind": "ack", "ref": cid, "ts": ts,
                "act": act, "ok": ok, "say": say});
            if seq != 0 {
                body["seq"] = seq.into();
            }
            send_down(
                cx,
                &mut carry.down_error_at,
                cid,
                body,
                Some(DownKind::Other),
            )
        });
        sent.spent.then(|| compose_unanswered(cid))
    }

    /// The send of a board's `read` or `earlier`
    /// ([Send-ChatqComposeDown](src/phone-board.ps1), counted as a whole
    /// answer): whether it went, and the line for replies.log where the day's
    /// are used up. A refusal is not sent here.
    pub fn compose_look(
        &self,
        carry: &mut Carry,
        cid: &str,
        look: &Look,
    ) -> (bool, Option<String>) {
        let cfg = read_config(&self.paths.config(), self.fl);
        let sent = self.on_down(&cfg, |cx| {
            let body = look.body(cid, cx.now.timestamp_millis())?;
            let full = Some(DownKind::Full);
            Some(send_down(cx, &mut carry.down_error_at, cid, body, full))
        });
        match sent {
            Some(s) => (s.ok, s.spent.then(|| compose_unanswered(cid))),
            None => (false, None),
        }
    }

    /// [Send-ChatqComposeDown](src/phone-board.ps1) of a board built by the
    /// caller: `head` fills it in from the context it is sent by, and `body`
    /// is left as it went, with any rows a cut took. Returns
    /// [Sender::compose_ack]'s line.
    pub fn compose_body(
        &self,
        carry: &mut Carry,
        cid: &str,
        body: &mut Value,
        head: impl FnOnce(&Value, &mut Value),
    ) -> Option<String> {
        let cfg = read_config(&self.paths.config(), self.fl);
        let sent = self.on_down(&cfg, |cx| {
            head(&cfg, body);
            send_down_in_place(
                cx,
                &mut carry.down_error_at,
                cid,
                body,
                Some(DownKind::Other),
            )
        });
        sent.spent.then(|| compose_unanswered(cid))
    }

    /// [Invoke-ChatqReadAct](src/phone-board.ps1): the whole answer of the
    /// alert `aid`'s chat sent again, with no push: the page is open and
    /// waiting. What was not sent is an ack under the alert's id. Every
    /// request here is [down_request]'s, one try of 8 s as PowerShell's, in a
    /// run's quick poll too: `quick` shortens the alert channels only. Returns
    /// [Sender::compose_ack]'s line.
    pub fn read_act(
        &self,
        carry: &mut Carry,
        aid: &str,
        event: &str,
        job: Option<&Value>,
    ) -> Option<String> {
        let cfg = read_config(&self.paths.config(), self.fl);
        let (say, ack) = self.on_down(&cfg, |cx| {
            let done = send_reply_text(cx, &mut carry.down_error_at, aid, event, job, true);
            read_end(cx, done)
        });
        if !ack {
            return None;
        }
        self.compose_ack(carry, aid, "read", false, &say, 0)
    }
}

/// What a `read` says once [send_reply_text] is through, logged before any
/// ack, and whether the ack goes: only for what was not sent, and without a
/// relay only with one of the day's messages left for it (with one, the ack
/// counts itself, on its way to ntfy.sh).
pub fn read_end(cx: &Ctx, done: ReplyText) -> (String, bool) {
    let say = match done {
        ReplyText { sent: true, .. } => "the whole answer sent again".to_string(),
        ReplyText { why: Some(why), .. } if !why.is_empty() => why,
        _ => "the whole answer could not be sent".to_string(),
    };
    reply_log(cx, &format!("-> read: {say}"));
    let ack = !done.sent && (cx.rc.keep.is_some() || add_down_count(cx, DownKind::Other));
    (say, ack)
}

/// [Get-ChatqDownSent](src/phone-down.ps1): the whole answer already sent for
/// an alert, `(At, Attached)`, or None.
fn down_sent(cx: &Ctx, aid: &str) -> Option<(Option<Instant>, bool)> {
    let st = replystate::read(&cx.paths.replies(), cx.fl, cx.zone).ok()?;
    st.down_sent(aid).map(|d| (d.at, d.attached))
}

/// What [Send-ChatqReplyText](src/phone-down.ps1) leaves: its return value and
/// `$script:ChatqReplyTextWhy`, the words for the phone when nothing was sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplyText {
    pub sent: bool,
    pub why: Option<String>,
}

fn refused(why: impl Into<String>) -> ReplyText {
    ReplyText {
        sent: false,
        why: Some(why.into()),
    }
}

/// [Send-ChatqReplyText](src/phone-down.ps1): the whole answer of an alert's
/// chat, on the down topic for the page to show above its box: only with
/// reply.full on, for done, needs input, failed and limited (a turn the usage
/// limit ended), about a chat, when there is text, and while the day's whole
/// answers are under reply.downPerDay, counted once per alert, before it
/// goes. From the job's own log for a job chatq ran, else the transcript of a
/// chat you run yourself. `again`: the
/// phone asked (act read); within 3 hours of the first send it is sent again
/// only when that one went as an attachment, which ntfy.sh keeps 3 hours where
/// it keeps an inline one 12 (chatqd passes it for a phone's `read`,
/// [Sender::read_act]). A chat you run yourself
/// that waits on a question gets the question along as `ask`, with whole
/// answers off too, alone then (parts empty, counted with the boards). With a
/// relay to keep it, `again` sends it whatever the first send did.
///
/// With a relay the count is [send_down]'s, taken only on the way to ntfy.sh,
/// and only what was asked for goes that way: without `again` an answer the
/// relay will not keep is not sent at all - not counted, not in downSent - and
/// the page asks for it when opened.
pub fn send_reply_text(
    cx: &Ctx,
    err_at: &mut Option<Instant>,
    aid: &str,
    event: &str,
    job: Option<&Value>,
    again: bool,
) -> ReplyText {
    let rc = cx.rc;
    if !rc.links {
        return refused("replies are off on the PC");
    }
    if !["done", "needs input", "failed", "limited"]
        .iter()
        .any(|e| ieq(event, e))
    {
        return refused(format!("a {event} alert has no answer to send"));
    }
    let job = job.filter(|j| truthy(Some(j)) && truthy(get(Some(j), "sessionId")));
    let Some(job) = job else {
        return refused("that alert is not about a chat");
    };
    let has_id = truthy(get(Some(job), "id"));
    let has_path = truthy(get(Some(job), "path"));
    // a queued run cannot ask, so only a live alert's transcript is looked at
    let ask = if ieq(event, "needs input") && !has_id && has_path {
        (cx.ask)(job)
    } else {
        None
    };
    if !rc.full && ask.is_none() {
        return refused("whole answers are off on the PC - chatnotify -FullText on");
    }
    let max = i64::from(rc.full_max);
    let turn = if !rc.full {
        None
    } else if has_id {
        job_turn_text(cx, job, max)
    } else if has_path {
        let p = to_ps_string(get(Some(job), "path"));
        // a chat with no provider is Claude's
        let provider = if truthy(get(Some(job), "provider")) {
            to_ps_string(get(Some(job), "provider"))
        } else {
            "claude".to_string()
        };
        turn_text_of(Path::new(&p), max, &provider, cx.fl, cx.zone)
    } else {
        None
    };
    let parts: &[Part] = turn.as_ref().map_or(&[], |t| &t.parts);
    if parts.is_empty() && ask.is_none() {
        return refused("the chat has no answer to send");
    }
    let count_as = if parts.is_empty() {
        DownKind::Other
    } else {
        DownKind::Full
    };
    let before = down_sent(cx, aid);
    // with a relay it is sent again all the same: kept, it costs nothing, and
    // the refusal's ack would be all the relay answers with for this alert
    if again
        && rc.keep.is_none()
        && let Some((Some(at), false)) = before
        && cx.now - at < TimeDelta::hours(3)
    {
        let hhmm = cx.culture.hh_mm(&cx.zone.wall(at));
        reply_log(
            cx,
            &format!(
                "read {aid} - the answer went inline at {hhmm} and is still there - not sent again"
            ),
        );
        return refused(format!(
            "it went at {hhmm} and ntfy.sh still has it - reload the page"
        ));
    }
    let used = || {
        reply_log(
            cx,
            &format!(
                "whole answer for {aid} not sent - the day's {} are used (reply.downPerDay)",
                rc.down_per_day
            ),
        );
        refused(format!(
            "today's {} whole answers are used (ntfy.sh's free limit)",
            rc.down_per_day
        ))
    };
    if rc.keep.is_none() && before.is_none() && !add_down_count(cx, count_as) {
        return used();
    }
    let mut body = Map::new();
    body.insert("v".into(), 3.into());
    body.insert("kind".into(), "reply".into());
    body.insert("ref".into(), aid.into());
    body.insert("ts".into(), cx.now.timestamp_millis().into());
    body.insert("event".into(), event.into());
    body.insert("title".into(), to_ps_string(get(Some(job), "title")).into());
    body.insert(
        "at".into(),
        turn.as_ref()
            .and_then(|t| t.at)
            .map_or(Value::Null, |t| stamp_utc(t).into()),
    );
    body.insert("cut".into(), turn.as_ref().map_or(0, |t| t.cut).into());
    body.insert(
        "parts".into(),
        Value::Array(parts.iter().map(Part::to_json).collect()),
    );
    if let Some(a) = ask {
        body.insert("ask".into(), a);
    }
    // with a relay every send that reaches ntfy.sh is counted, `before` or
    // not: one the relay kept was never counted, and downSent does not say
    // which it was
    let r = send_down(
        cx,
        err_at,
        aid,
        Value::Object(body),
        again.then_some(count_as),
    );
    if !r.ok {
        if r.spent {
            return used();
        }
        return refused(if rc.keep.is_some() && !again {
            "the relay did not take it"
        } else {
            "ntfy.sh did not take it"
        });
    }
    // errors swallowed: the answer went, and this is only the note of it. A
    // kept one is noted as an attachment is, so a later read sends it again
    // within the 3 hours: that costs nothing
    let attached = r.attached || r.kept;
    let hours = cx.rc.hours.unwrap_or(0.0);
    let _ = replystate::use_state(cx.paths, hours, cx.now, cx.fl, cx.zone, |st| {
        st.record_down_sent(aid, cx.now, attached)
    });
    ReplyText {
        sent: true,
        why: None,
    }
}

#[cfg(test)]
mod tests;
