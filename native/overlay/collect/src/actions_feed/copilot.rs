//! Copilot's events, the CLI's and Copilot Chat's: the same names, a call
//! told apart by its `toolCallId`. What each says as a call ends is not the
//! same.

use super::{Call, Change, Done, Event, Line, Open};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

/// What a line needs to be a call's start or end
pub(super) const WORDS: [&[u8]; 1] = [b"\"tool.execution_"];
/// and in Copilot Chat, or to hold a command that ended well
pub(super) const CHAT_WORDS: [&[u8]; 2] = [b"\"tool.execution_", b"\"exitCode\":0"];

/// A terminal's escape sequences, which its kept output still holds
static ESCAPES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\x1b(\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(\x07|\x1b\\)|.)").expect("escape regex")
});

/// The CLI's: a shell call kept for its command, and the files its end names,
/// whatever tool changed them.
pub(super) fn cli(line: &Line, open: &mut Open) -> Vec<Event> {
    let data = &line.o["data"];
    let Some(id) = data["toolCallId"].as_str() else {
        return Vec::new();
    };
    match line.o["type"].as_str() {
        Some("tool.execution_start") => {
            let name = data["toolName"].as_str().unwrap_or_default();
            if matches!(name, "powershell" | "bash")
                && let Some(command) = data["arguments"]["command"].as_str()
            {
                // each call has a shell of its own, begun in the chat's folder
                open.calls.insert(
                    id.to_string(),
                    Call::Shell {
                        command: command.to_string(),
                        ps: name == "powershell",
                        from: line.cwd.to_string(),
                    },
                );
            }
        }
        Some("tool.execution_complete") => {
            let call = open.calls.remove(id);
            // a command that failed has succeeded as a call
            if data["success"] != true {
                return Vec::new();
            }
            let mut done = Vec::new();
            let output = data["result"]["content"].as_str().unwrap_or_default();
            // without the closing line the CLI adds to what was printed
            let (output, closing) =
                output.split_at(output.rfind("<shellId: ").unwrap_or(output.len()));
            // the CLI's own look at a shell has its exit in that line alone
            let exit = data["shellExecution"]["exitCode"].as_i64().or_else(|| {
                let (_, code) = closing.split_once(" completed with exit code ")?;
                code.trim_end().strip_suffix('>')?.parse().ok()
            });
            let shell = data["result"]["structuredContent"]["shellId"].as_str();
            let (id, call) = match (call, shell) {
                // it goes on in the background: a later look at its shell,
                // the chat's or the CLI's own, tells how it ended
                (Some(call), Some(shell)) if exit.is_none() => {
                    open.tasks.insert(shell.to_string(), (id.to_string(), call));
                    return Vec::new();
                }
                (None, Some(shell)) if exit.is_some() => match open.tasks.remove(shell) {
                    Some((id, call)) => (id, Some(call)),
                    None => (id.to_string(), None),
                },
                (Some(call), Some(shell)) => {
                    // one stopped under this id is told of no more
                    open.tasks.remove(shell);
                    (id.to_string(), Some(call))
                }
                (call, _) => (id.to_string(), call),
            };
            if let Some(Call::Shell { command, ps, from }) = call
                && exit == Some(0)
            {
                let output = output.trim_end_matches('\n');
                done.push(Done::Shell {
                    command,
                    ps,
                    op: Value::Null,
                    output: output.to_string(),
                    from,
                });
            }
            for f in data["fileEdits"].as_array().into_iter().flatten() {
                let change = match f["kind"].as_str() {
                    Some("create") => Change::Made,
                    Some("edit") => Change::Edited,
                    Some("delete") => Change::Removed,
                    _ => continue,
                };
                if let Some(path) = f["path"].as_str() {
                    done.push(Done::File {
                        path: path.to_string(),
                        from: line.cwd.to_string(),
                        change,
                    });
                }
            }
            return ended(line, &id, done);
        }
        _ => {}
    }
    Vec::new()
}

/// Copilot Chat's two files. Its transcript tells the file tools, by their
/// arguments, but not how a command ended (a call succeeds whatever the exit);
/// its `chatSessions` file does.
pub(super) fn chat(line: &Line, open: &mut Open) -> Vec<Event> {
    // a `chatSessions` line: a number says what it changes
    if line.o["kind"].is_number() {
        let mut found = Vec::new();
        ran(line, line.o, &mut found);
        return found;
    }
    let data = &line.o["data"];
    let Some(id) = data["toolCallId"].as_str() else {
        return Vec::new();
    };
    match line.o["type"].as_str() {
        Some("tool.execution_start") => {
            let args = match &data["arguments"] {
                Value::String(s) => serde_json::from_str(s).unwrap_or_default(),
                v => v.clone(),
            };
            let named = |v: &Value, change| v["filePath"].as_str().map(|p| (p.to_string(), change));
            let files: Vec<(String, Change)> = match data["toolName"].as_str() {
                Some("create_file") => named(&args, Change::Made).into_iter().collect(),
                Some("replace_string_in_file" | "insert_edit_into_file") => {
                    named(&args, Change::Edited).into_iter().collect()
                }
                Some("multi_replace_string_in_file") => args["replacements"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|r| named(r, Change::Edited))
                    .collect(),
                Some("apply_patch") => patch(args["input"].as_str().unwrap_or_default()),
                _ => Vec::new(),
            };
            if !files.is_empty() {
                let from = line.cwd.to_string();
                open.calls
                    .insert(id.to_string(), Call::Files { files, from });
            }
        }
        Some("tool.execution_complete") => {
            let Some(Call::Files { files, from }) = open.calls.remove(id) else {
                return Vec::new();
            };
            if data["success"] == true {
                let done = files
                    .into_iter()
                    .map(|(path, change)| Done::File {
                        path,
                        from: from.clone(),
                        change,
                    })
                    .collect();
                return ended(line, id, done);
            }
        }
        _ => {}
    }
    Vec::new()
}

fn ended(line: &Line, id: &str, done: Vec<Done>) -> Vec<Event> {
    let id = id.to_string();
    line.at("timestamp")
        .map(|at| Event { id, at, done })
        .into_iter()
        .collect()
}

/// The commands that ended well anywhere in `v`: a whole chat, or the parts
/// of one answer, which a later line gives again.
fn ran(line: &Line, v: &Value, found: &mut Vec<Event>) {
    match v {
        Value::Array(a) => a.iter().for_each(|v| ran(line, v, found)),
        Value::Object(o) if v["kind"] != "toolInvocationSerialized" => {
            o.values().for_each(|v| ran(line, v, found));
        }
        Value::Object(_) => found.extend(command(line, v)),
        _ => {}
    }
}

/// A terminal call's part, where its command exited 0.
fn command(line: &Line, part: &Value) -> Option<Event> {
    let data = &part["toolSpecificData"];
    let state = &data["terminalCommandState"];
    if state["exitCode"] != 0 {
        return None;
    }
    // what ran, where it was changed before it did
    let command = ["userEdited", "toolEdited", "original"]
        .iter()
        .find_map(|k| data["commandLine"][k].as_str())?;
    // a URI's path: `/c:/x` for a drive's
    let from = match data["cwd"]["path"].as_str() {
        Some(p) if matches!(p.as_bytes(), [b'/', _, b':', ..]) => &p[1..],
        Some(p) => p,
        None => line.cwd,
    };
    let output = data["terminalCommandOutput"]["text"]
        .as_str()
        .unwrap_or_default();
    Some(Event {
        id: part["toolCallId"].as_str()?.to_string(),
        at: chrono::DateTime::from_timestamp_millis(state["timestamp"].as_i64()?)?,
        done: vec![Done::Shell {
            command: command.to_string(),
            ps: matches!(data["language"].as_str(), Some("pwsh" | "powershell")),
            op: Value::Null,
            output: ESCAPES.replace_all(output, "").into_owned(),
            from: from.to_string(),
        }],
    })
}

/// The files a patch names, by its headers.
fn patch(text: &str) -> Vec<(String, Change)> {
    let mut files: Vec<(String, Change)> = Vec::new();
    for line in text.lines() {
        let header = [
            ("*** Add File: ", Change::Made),
            ("*** Update File: ", Change::Edited),
            ("*** Delete File: ", Change::Removed),
        ];
        if let Some((path, change)) = header
            .iter()
            .find_map(|&(h, c)| Some((line.strip_prefix(h)?, c)))
        {
            files.push((path.trim().to_string(), change));
        } else if let Some(to) = line.strip_prefix("*** Move to: ") {
            // the file updated is gone from where it was
            if let Some(last) = files.last_mut() {
                last.1 = Change::Removed;
            }
            files.push((to.trim().to_string(), Change::Made));
        }
    }
    files
}
