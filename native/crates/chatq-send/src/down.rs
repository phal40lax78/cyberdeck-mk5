//! The PC to phone channel: the down topic and the whole answer
//! (native/SPEC.md), as [Send-ChatqReplyText],
//! [Send-ChatqDown], [Add-ChatqDownCount] and the turn readers
//! [Get-ChatqJobTurnText] and [Get-ChatqTurnText] in src/phone-down.ps1 make
//! them. Vector: native/vectors/send-down.json (the replies.json counts, the
//! replies.log lines and the sealed body another reader opens); what a person
//! reads (the `Why` texts, the rounds of a cut on Rust's own sizes) is pinned
//! by the unit tests below, written from the PowerShell.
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

use crate::seal::{down_topic, seal_down};
use crate::transport::{Method, Request, Transport};
use chatq_core::autoscan::read::is_noise_in;
use chatq_core::checkpoint::real_prompt;
use chatq_core::culture::Culture;
use chatq_core::joblog::{self, Kind};
use chatq_core::jobs::ps_int;
use chatq_core::json::{eq_str, eq_true, get, ieq, parse_tolerant_in, to_ps_string, truthy};
use chatq_core::live::index::read_tail;
use chatq_core::log::add_log_line_in;
use chatq_core::paths::Paths;
use chatq_core::replyconfig::ReplyConfig;
use chatq_core::replystate::{self, DownKind};
use chatq_core::time::{Flavour, Instant, Zone, date_of_in, stamp_utc};
use chatq_core::transcript::{Rec, agy_text, codex_prompt, squash};
use chrono::TimeDelta;
use serde_json::{Map, Value, json};
use std::fs;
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
/// question a chat of your own waiting on you makes (D9: `Env::ask_view`,
/// which answers None for chatqd).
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
    if path.as_os_str().is_empty() || !path.exists() {
        return None;
    }
    let who = Who::of(provider);
    let len = fs::metadata(path).ok()?.len();
    for size in TAILS {
        // `if (-not $t)`: an empty tail is none either
        let t = read_tail(path, size, fl).filter(|t| !t.is_empty())?;
        let lines: Vec<&str> = t.split('\n').collect();
        // the first line of a tail is cut in two
        let start = usize::from(size < len);
        let prompt = (start..lines.len()).rev().find(|&i| match who {
            Who::Claude => real_prompt(lines[i], fl),
            _ => talk_line(who, lines[i], fl, zone).prompt,
        });
        if prompt.is_none() && size < len {
            continue;
        }
        let mut parts: Vec<Part> = Vec::new();
        let mut at: Option<Value> = None;
        let mut talk_at: Option<Instant> = None;
        for l in &lines[prompt.map_or(start, |p| p + 1)..] {
            if who != Who::Claude {
                let tl = talk_line(who, l, fl, zone);
                if !tl.parts.is_empty() {
                    parts.extend(tl.parts);
                    if tl.at.is_some() {
                        talk_at = tl.at;
                    }
                }
                continue;
            }
            if !l.contains("\"type\":\"assistant\"") {
                if let Some(s) = ask_answer_text(l, fl) {
                    parts.push(Part { t: "you".into(), s });
                }
                continue;
            }
            let Some(o) = parse(l, fl) else { continue };
            let msg = get(Some(&o), "message");
            if !ieq(&to_ps_string(get(Some(&o), "type")), "assistant")
                || eq_true(get(Some(&o), "isSidechain"))
                || !truthy(msg)
            {
                continue;
            }
            if truthy(get(Some(&o), "timestamp")) {
                at = get(Some(&o), "timestamp").cloned();
            }
            let synthetic = ieq(&to_ps_string(get(msg, "model")), "<synthetic>");
            let content = get(msg, "content");
            let blocks: Vec<&Value> = match content {
                Some(Value::Array(a)) => a.iter().collect(),
                Some(one) => vec![one],
                None => Vec::new(),
            };
            for b in blocks {
                if !truthy(Some(b)) {
                    continue;
                }
                let kind = get(Some(b), "type");
                if eq_str(kind, "text") && !to_ps_string(get(Some(b), "text")).trim().is_empty() {
                    parts.push(Part {
                        t: if synthetic { "note" } else { "text" }.into(),
                        s: to_ps_string(get(Some(b), "text")),
                    });
                } else if eq_str(kind, "tool_use") {
                    parts.push(Part {
                        t: "tool".into(),
                        s: tool_line(b),
                    });
                }
            }
        }
        let sel = select_parts_tail(&parts, max);
        return Some(Turn {
            parts: sel.parts,
            cut: sel.cut,
            at: if who == Who::Claude {
                date_of_in(at.as_ref(), fl, zone)
            } else {
                talk_at
            },
        });
    }
    None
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
    let mut out = Sent::default();
    let master: &[u8] = cx.rc.master.as_deref().map_or(&[], |m| m.as_slice());
    let Some(topic) = down_topic(master) else {
        out.error = Some("no phone paired".into());
        return out;
    };
    match send_inner(cx, err_at, did, &mut body, &topic, fallback, &mut out) {
        Ok(()) => out,
        Err(e) => {
            down_error(cx, err_at, &format!("{did} not sent - {e}"));
            out.ok = false;
            out.error = Some(e);
            out
        }
    }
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
/// it keeps an inline one 12 (chatqd never passes it). A chat you run yourself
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
