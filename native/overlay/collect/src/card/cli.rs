//! What one line of a Codex rollout, an Antigravity transcript or a Copilot
//! CLI events.jsonl says to a card. Rust only: PowerShell's card reads
//! Claude's transcripts alone. A line is known by how it starts, which no
//! line of Claude's does, so [super::tail] reads all four with one window,
//! one paging and one cache.

use crate::index::read_codex_prompt;
use crate::tail::{net_trim, squash};
use chatq_core::json::{get, truthy};
use chatq_core::time::{Flavour, Zone, date_of_in};
use chatq_core::transcript::{Rec, agy_text};
use serde_json::Value;

/// One thing a line says.
#[derive(Debug, PartialEq)]
pub enum Item {
    /// what the user sent, while a turn ran or not
    You(String),
    /// the agent's words
    Agent(String),
    /// a tool call: its id, name and what it works on
    Call(String, String, String),
    /// the result of the call with this id
    Done(String),
    /// a result that names no call
    Result,
}

/// What a line says, in its own order, and when it was written.
#[derive(Debug, Default, PartialEq)]
pub struct Line {
    pub at: Option<i64>,
    pub items: Vec<Item>,
}

/// None for a line that is none of theirs; an empty [Line] for one of theirs
/// that says nothing here. `head` is the line's start.
pub fn read(head: &str, line: &str, fl: Flavour, zone: Zone) -> Option<Line> {
    if head.starts_with("{\"step_index\":") {
        return Some(antigravity(line, fl, zone).unwrap_or_default());
    }
    if head.starts_with("{\"timestamp\":") && head.contains("\"payload\":") {
        if !head.contains("\"type\":\"response_item\"") {
            return Some(Line::default());
        }
        return Some(codex(line, fl, zone).unwrap_or_default());
    }
    if let Some(kind) = copilot_kind(head) {
        return Some(copilot(kind, line, fl, zone).unwrap_or_default());
    }
    None
}

/// The type of a Copilot CLI line: one with a dot in it, then `data`. Claude's
/// lines can start `{"type":"` and go on with `data`, but no type of theirs
/// has a dot.
fn copilot_kind(head: &str) -> Option<&str> {
    let (kind, rest) = head.strip_prefix("{\"type\":\"")?.split_once('"')?;
    (kind.contains('.') && rest.starts_with(",\"data\":{")).then_some(kind)
}

fn word<'a>(v: Option<&'a Value>, k: &str) -> &'a str {
    get(v, k).and_then(Value::as_str).unwrap_or_default()
}

/// The first line of what a call ran, cut as a Claude call's argument is; a
/// list of words is joined first.
fn arg(v: Option<&Value>) -> String {
    let said = match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_string))
            .collect::<Vec<_>>()
            .join(" "),
        Some(x) => x.to_string(),
    };
    let first = said.trim_start().lines().next().unwrap_or_default();
    net_trim(&squash(first)).chars().take(600).collect()
}

/// A rollout has each message twice, as a `response_item` and as an event;
/// the first is read.
fn codex(line: &str, fl: Flavour, zone: Zone) -> Option<Line> {
    let v: Value = serde_json::from_str(line).ok()?;
    let p = get(Some(&v), "payload");
    let id = match word(p, "call_id") {
        "" => word(p, "id"),
        id => id,
    }
    .to_string();
    let call = |name: &str, a: Option<&Value>| Item::Call(id.clone(), name.to_string(), arg(a));
    let items = match word(p, "type") {
        "message" => match word(p, "role") {
            // a tag first is Codex's own: the environment, a turn cut short
            "user" => read_codex_prompt(line, fl, zone)
                .filter(|s| !s.is_empty() && !s.starts_with('<'))
                .map(Item::You)
                .into_iter()
                .collect(),
            "assistant" => {
                let said: Vec<&str> = get(p, "content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter(|c| word(Some(c), "type") == "output_text")
                    .map(|c| net_trim(word(Some(c), "text")))
                    .filter(|t| !t.is_empty())
                    .collect();
                if said.is_empty() {
                    Vec::new()
                } else {
                    vec![Item::Agent(said.join("\n\n"))]
                }
            }
            _ => Vec::new(),
        },
        "custom_tool_call" => vec![call(word(p, "name"), get(p, "input"))],
        "function_call" => {
            let a: Value = serde_json::from_str(word(p, "arguments")).unwrap_or_default();
            let run = ["command", "cmd"]
                .into_iter()
                .find_map(|k| get(Some(&a), k).filter(|r| truthy(Some(r))));
            vec![call(word(p, "name"), run)]
        }
        "local_shell_call" => vec![call("local_shell", get(get(p, "action"), "command"))],
        // written once it has run, with no result of its own
        "web_search_call" => vec![
            call("web_search", get(get(p, "action"), "query")),
            Item::Done(id.clone()),
        ],
        "function_call_output" | "custom_tool_call_output" | "local_shell_call_output" => {
            vec![Item::Done(id.clone())]
        }
        _ => Vec::new(),
    };
    Some(Line {
        at: date_of_in(get(Some(&v), "timestamp"), fl, zone).map(|t| t.timestamp_millis()),
        items,
    })
}

fn copilot(kind: &str, line: &str, fl: Flavour, zone: Zone) -> Option<Line> {
    // by the head alone: a system.message is 40 KB
    if !matches!(
        kind,
        "user.message" | "assistant.message" | "tool.execution_complete"
    ) {
        return Some(Line::default());
    }
    let v: Value = serde_json::from_str(line).ok()?;
    let data = get(Some(&v), "data");
    // what was typed, never `transformedContent`
    let said = net_trim(word(data, "content"));
    let mut items = Vec::new();
    match kind {
        "user.message" => {
            if !said.is_empty() {
                items.push(Item::You(said.to_string()));
            }
        }
        "assistant.message" => {
            if !said.is_empty() {
                items.push(Item::Agent(said.to_string()));
            }
            let calls = get(data, "toolRequests").and_then(Value::as_array);
            for c in calls.into_iter().flatten() {
                let args = get(Some(c), "arguments");
                // the command or the file, else the first argument; a tool
                // that takes plain text has no names to look for
                let a = match args.and_then(Value::as_object) {
                    Some(m) => m
                        .get("command")
                        .or_else(|| m.get("path"))
                        .or_else(|| m.values().next()),
                    None => args,
                };
                items.push(Item::Call(
                    word(Some(c), "toolCallId").to_string(),
                    word(Some(c), "name").to_string(),
                    arg(a),
                ));
            }
        }
        // a tool that failed or was denied is over too
        _ => items.push(Item::Done(word(data, "toolCallId").to_string())),
    }
    Some(Line {
        at: date_of_in(get(Some(&v), "timestamp"), fl, zone).map(|t| t.timestamp_millis()),
        items,
    })
}

fn antigravity(line: &str, fl: Flavour, zone: Zone) -> Option<Line> {
    let v: Value = serde_json::from_str(line).ok()?;
    let o = Some(&v);
    let mut items = Vec::new();
    match word(o, "type") {
        "USER_INPUT" => {
            let mut rec = Rec::parse(line.as_bytes(), fl, zone)?;
            let you = agy_text(&mut rec, fl);
            if !you.is_empty() {
                items.push(Item::You(you));
            }
        }
        "PLANNER_RESPONSE" => {
            let said = net_trim(word(o, "content"));
            if !said.is_empty() {
                items.push(Item::Agent(said.to_string()));
            }
            let step = get(o, "step_index").map(Value::to_string);
            let calls = get(o, "tool_calls").and_then(Value::as_array);
            for (i, c) in calls.into_iter().flatten().enumerate() {
                // a call has no id: its step's number and its place make one
                let id = format!("{}/{i}", step.as_deref().unwrap_or_default());
                // the file it works on, else its first argument
                let args = get(Some(c), "args").and_then(Value::as_object);
                let a = args.and_then(|m| m.get("Path").or_else(|| m.values().next()));
                // each argument is JSON of its own, in a string
                let inner = a
                    .and_then(Value::as_str)
                    .and_then(|s| serde_json::from_str::<Value>(s).ok());
                items.push(Item::Call(
                    id,
                    word(Some(c), "name").to_string(),
                    arg(inner.as_ref().or(a)),
                ));
            }
        }
        "SYSTEM_MESSAGE" => {}
        // a tool's own step
        _ => items.push(Item::Result),
    }
    Some(Line {
        at: date_of_in(get(o, "created_at"), fl, zone).map(|t| t.timestamp_millis()),
        items,
    })
}
