//! Claude's lines: a `tool_use` kept until its `tool_result`, or, for a
//! command sent to the background, until the notice of its end.

use super::{Call, Change, Done, Event, Line, Open, said};
use crate::background::command_id;
use chatq_core::time::date_of_in;
use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

/// What a line needs for a call, its result or a notice to be in it
pub(super) const WORDS: [&[u8]; 3] = [
    b"\"type\":\"tool_use\"",
    b"\"tool_use_id\"",
    b"<tool-use-id>",
];
/// the most read of a background command's output, from its end
const OUTPUT: u64 = 64 * 1024;

pub(super) fn step(line: &Line, open: &mut Open) -> Vec<Event> {
    let o = line.o;
    let kind = o["type"].as_str().unwrap_or_default();
    let Some(content) = o["message"]["content"].as_array() else {
        // a notice as it is queued, as it is given, or beside a prompt
        return [
            &o["content"],
            &o["message"]["content"],
            &o["attachment"]["prompt"],
        ]
        .into_iter()
        .filter_map(Value::as_str)
        .find(|s| s.starts_with("<task-notification>"))
        .and_then(|s| finished(line, s, open))
        .into_iter()
        .collect();
    };
    if kind == "assistant" {
        // where the shell was as the command was asked for
        let from = o["cwd"].as_str().filter(|c| !c.is_empty());
        let from = from.unwrap_or(line.cwd);
        for c in content.iter().filter(|c| c["type"] == "tool_use") {
            let (Some(id), Some(name)) = (c["id"].as_str(), c["name"].as_str()) else {
                continue;
            };
            let input = &c["input"];
            let call = match name {
                "Bash" | "PowerShell" => input["command"].as_str().map(|command| Call::Shell {
                    command: command.to_string(),
                    ps: name == "PowerShell",
                    from: from.to_string(),
                }),
                "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => input["file_path"]
                    .as_str()
                    .or_else(|| input["notebook_path"].as_str())
                    .map(|path| {
                        // a Write says at its end whether the file was new
                        let change = if name == "Write" {
                            Change::Made
                        } else {
                            Change::Edited
                        };
                        Call::Files {
                            files: vec![(path.to_string(), change)],
                            from: from.to_string(),
                        }
                    }),
                _ => None,
            };
            if let Some(call) = call {
                open.calls.insert(id.to_string(), call);
            }
        }
        return Vec::new();
    }
    if kind != "user" {
        return Vec::new();
    }
    let Some(at) = date_of_in(o.get("timestamp"), line.env.fl, line.env.zone) else {
        return Vec::new();
    };
    let extra = &o["toolUseResult"];
    let mut ended = Vec::new();
    for c in content.iter().filter(|c| c["type"] == "tool_result") {
        let Some(id) = c["tool_use_id"].as_str() else {
            continue;
        };
        let Some(call) = open.calls.remove(id) else {
            continue;
        };
        if c["is_error"] == true || extra["interrupted"] == true {
            continue;
        }
        // only begun: its end is told later. An agent's file says so in the
        // result's own words alone.
        if matches!(call, Call::Shell { .. })
            && (extra["backgroundTaskId"]
                .as_str()
                .is_some_and(|t| !t.is_empty())
                || command_id(&said(&c["content"])).is_some())
        {
            open.calls.insert(id.to_string(), call);
            continue;
        }
        let done = match call {
            Call::Shell { command, ps, from } => {
                let mut output = said(&c["content"]);
                for k in ["stdout", "stderr"] {
                    if let Some(s) = extra[k].as_str() {
                        output.push('\n');
                        output.push_str(s);
                    }
                }
                vec![Done::Shell {
                    command,
                    ps,
                    op: extra["gitOperation"].clone(),
                    output,
                    from,
                }]
            }
            Call::Files { files, from } => {
                let created = extra["type"] == "create"
                    || (!extra.is_object()
                        && said(&c["content"]).starts_with("File created successfully"));
                files
                    .into_iter()
                    .map(|(path, change)| Done::File {
                        path,
                        from: from.clone(),
                        change: match change {
                            Change::Made if !created => Change::Edited,
                            c => c,
                        },
                    })
                    .collect()
            }
        };
        ended.push(Event {
            id: id.to_string(),
            at,
            done,
        });
    }
    ended
}

/// A background command's end, by its call's id, where it exited 0.
fn finished(line: &Line, notice: &str, open: &mut Open) -> Option<Event> {
    let tag = |name: &str| {
        let rest = notice.split_once(&format!("<{name}>"))?.1;
        Some(rest.split_once(&format!("</{name}>"))?.0)
    };
    let id = tag("tool-use-id")?;
    // a Monitor's notices come while it runs, and hold no status
    let status = tag("status")?;
    let at = date_of_in(line.o.get("timestamp"), line.env.fl, line.env.zone)?;
    let Call::Shell { command, ps, from } = open.calls.remove(id)? else {
        return None;
    };
    if status != "completed" || !tag("summary")?.ends_with("completed (exit code 0)") {
        return None;
    }
    // git's own words are in the file alone, where it still is
    let output = match command.contains("git") {
        true => tag("output-file").and_then(tail).unwrap_or_default(),
        false => String::new(),
    };
    Some(Event {
        id: id.to_string(),
        at,
        done: vec![Done::Shell {
            command,
            ps,
            op: Value::Null,
            output,
            from,
        }],
    })
}

fn tail(path: &str) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(OUTPUT))).ok()?;
    let mut bytes = Vec::new();
    f.take(OUTPUT).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
