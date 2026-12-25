//! The five tools: their listing, and a call run over a
//! chatq root. Every tool is read-only and says so in its annotations; every
//! answer is one text block of compact JSON.

use crate::{board, chats, queue, root};
use chatq_core::paths::Paths;
use chatq_core::time::Instant;
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// What a call answers: the text of its one content block, and whether it is
/// an error (`isError`).
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    pub text: String,
    pub is_error: bool,
}

/// The chatq root a server answers for.
pub struct Ctx {
    pub root: String,
    pub paths: Paths,
}

impl Ctx {
    pub fn new(root: &str) -> Ctx {
        Ctx {
            root: root.to_string(),
            paths: root::paths(root),
        }
    }
}

/// One tool: its name, what a client's model is told of it, and its input.
struct Tool {
    name: &'static str,
    description: &'static str,
    schema: fn() -> Value,
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "chat_board",
        description: "The live chats on the chatq board (Claude Code, Codex, Copilot): each chat's project, title, state and how long it has been in it, with the usage and the queue's counts. Read from the overlay's last snapshot.",
        schema: || json!({ "type": "object", "properties": {}, "additionalProperties": false }),
    },
    Tool {
        name: "usage",
        description: "How much of each AI usage limit is used and when each resets (Claude's 5-hour and weekly windows, Codex, Copilot), from the overlay's last reading.",
        schema: || json!({ "type": "object", "properties": {}, "additionalProperties": false }),
    },
    Tool {
        name: "find_chats",
        description: "Find past chats by words in their title or first and last prompts, from chatq's index of Claude Code, Codex, Copilot, Gemini CLI, Antigravity CLI and Copilot CLI chats. Newest first.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    // `\S`, not `minLength`: the server trims, so blank text is no query
                    "query": { "type": "string", "pattern": "\\S", "maxLength": 200,
                        "description": "Words to find; every word must be in the title or a prompt." },
                    "provider": { "type": "string", "enum": chats::PROVIDERS,
                        "description": "Only this provider's chats." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100, "default": 20,
                        "description": "How many chats to list at most." },
                    "includeHidden": { "type": "boolean", "default": false,
                        "description": "Also the chats hidden in chatq." },
                },
                "required": ["query"],
                "additionalProperties": false,
            })
        },
    },
    Tool {
        name: "queue_list",
        description: "The prompts chatq has queued to send when a usage limit resets, and the ones that ran: state, chat, when it sends or ran, and how it ended.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "all": { "type": "boolean", "default": false,
                        "description": "Also the jobs that are done or skipped; a failed one is always listed." },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200, "default": 50,
                        "description": "How many jobs to list at most." },
                },
                "additionalProperties": false,
            })
        },
    },
    Tool {
        name: "job_log",
        description: "What one queued run did: its reply, the tools it used, errors - the entries of its log.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "job": { "type": "string", "pattern": "\\S", "maxLength": 200,
                        "description": "A job's id, or its number as queue_list gives it." },
                    "last": { "type": "integer", "minimum": 1, "maximum": 200, "default": 30,
                        "description": "How many of the log's last entries to list." },
                },
                "required": ["job"],
                "additionalProperties": false,
            })
        },
    },
];

/// What `tools/list` answers: the five tools.
pub fn list() -> Value {
    Value::Array(
        TOOLS
            .iter()
            .map(|t| {
                json!({
                    "name": t.name,
                    "description": t.description,
                    "inputSchema": (t.schema)(),
                    "annotations": { "readOnlyHint": true, "destructiveHint": false, "openWorldHint": false },
                })
            })
            .collect(),
    )
}

/// Runs `f` as a call: a panic in it is the call's `isError` answer, and the
/// server goes on.
pub fn guarded(f: impl FnOnce() -> Result<Value, String>) -> Outcome {
    let made = match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(p) => {
            let why = p
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| p.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "a panic".into());
            Err(format!("chatq-mcp failed: {why}"))
        }
    };
    match made {
        Ok(v) => Outcome {
            text: v.to_string(),
            is_error: false,
        },
        Err(text) => Outcome {
            text,
            is_error: true,
        },
    }
}

/// A call of tool `name` with `args` at time `now`; None where there is no
/// such tool. With no chatq at the root every tool answers the install hint.
pub fn call(ctx: &Ctx, name: &str, args: Option<&Value>, now: Instant) -> Option<Outcome> {
    let tool = TOOLS.iter().find(|t| t.name == name)?;
    if !root::found(&ctx.paths) {
        return Some(Outcome {
            text: root::missing_text(&ctx.root),
            is_error: true,
        });
    }
    let p = &ctx.paths;
    Some(guarded(|| match tool.name {
        "chat_board" => no_args(args).and_then(|()| board::chat_board(p, now)),
        "usage" => no_args(args).and_then(|()| board::usage(p, now)),
        "find_chats" => chats::find_chats(p, args),
        "queue_list" => queue::queue_list(p, args),
        _ => queue::job_log(p, args),
    }))
}

/// A tool that takes none: any key is unknown.
fn no_args(args: Option<&Value>) -> Result<(), String> {
    crate::args::Args::new(args, &[]).map(|_| ())
}
