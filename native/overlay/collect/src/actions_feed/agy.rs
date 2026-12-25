//! Antigravity's transcript. A call has no id and no result of its own: the
//! lines the model takes after a response answer that response's calls, in
//! their order. A command sent to the background is told of later, by its
//! task's id.

use super::{Call, Change, Done, Event, Line, Open};
use serde_json::{Map, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// What a line needs to be a response, an answer, a new prompt or a task's
/// message
pub(super) const WORDS: [&[u8]; 3] = [b"\"MODEL\"", b"\"USER_INPUT\"", b"\"SYSTEM_MESSAGE\""];

/// The record that leaves each value in a string, and may cut one short
const SHORT: &str = "transcript.jsonl";

/// One file's calls still to be answered, each with its id; None holds the
/// place of one nothing is read from.
#[derive(Default)]
pub(super) struct Asked(VecDeque<Option<(String, Call)>>);

/// The record read: the full one where there is one.
pub(super) fn record(path: &Path) -> PathBuf {
    if path.file_name().is_some_and(|n| n == SHORT) {
        let full = path.with_file_name("transcript_full.jsonl");
        if full.exists() {
            return full;
        }
    }
    path.to_path_buf()
}

pub(super) fn step(line: &Line, open: &mut Open, asked: &mut Asked) -> Vec<Event> {
    let o = line.o;
    match (o["source"].as_str(), o["type"].as_str()) {
        (_, Some("USER_INPUT")) => asked.0.clear(),
        (_, Some("SYSTEM_MESSAGE")) => return finished(line, open).into_iter().collect(),
        (Some("MODEL"), Some("PLANNER_RESPONSE")) => {
            asked.0.clear();
            let Some(calls) = o["tool_calls"].as_array() else {
                return Vec::new();
            };
            // a sub-agent's conversation counts its steps from 0 again
            let conv = line
                .path
                .ancestors()
                .find(|p| p.file_name().is_some_and(|n| n == ".system_generated"))
                .and_then(|p| p.parent()?.file_name())
                .map_or(line.sid.into(), |n| n.to_string_lossy());
            let short = line.path.file_name().is_some_and(|n| n == SHORT);
            for (k, c) in calls.iter().enumerate() {
                let id = format!("{conv}:{}:{}", o["step_index"], k + 1);
                asked
                    .0
                    .push_back(call(c, short, line.cwd).map(|call| (id, call)));
            }
        }
        (Some("MODEL"), _) => return answered(line, open, asked).into_iter().collect(),
        _ => {}
    }
    Vec::new()
}

/// A response's call, if it is one of those read.
fn call(c: &Value, short: bool, cwd: &str) -> Option<Call> {
    let args = c["args"].as_object()?;
    // one value cut short, and nothing is guessed of the call
    let args: Map<String, Value> = match short {
        true => args
            .iter()
            .map(|(k, v)| Some((k.clone(), serde_json::from_str(v.as_str()?).ok()?)))
            .collect::<Option<_>>()?,
        false => args.clone(),
    };
    let text = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_string);
    let set = |k: &str| args.get(k).is_some_and(|v| *v == true);
    let file = |change| {
        Some(Call::Files {
            files: vec![(text("Path")?, change)],
            from: cwd.to_string(),
        })
    };
    match c["name"].as_str()? {
        "run_command" => Some(Call::Shell {
            command: text("CommandLine")?,
            ps: cfg!(windows),
            from: cwd.to_string(),
        }),
        "write_file" if set("Overwrite") || set("Append") => file(Change::Edited),
        "write_file" => file(Change::Made),
        "edit_file" => file(Change::Edited),
        _ => None,
    }
}

/// The next call's own line.
fn answered(line: &Line, open: &mut Open, asked: &mut Asked) -> Option<Event> {
    let o = line.o;
    let (id, call) = asked.0.pop_front()??;
    let said = o["content"].as_str().unwrap_or_default();
    match (o["status"].as_str()?, call) {
        ("DONE", Call::Shell { command, ps, from }) if o["exit_code"] == 0 => Some(Event {
            id,
            at: line.at("created_at")?,
            done: vec![shell(command, ps, from, said)],
        }),
        ("DONE", Call::Files { files, from }) => Some(Event {
            id,
            at: line.at("created_at")?,
            done: files
                .into_iter()
                .map(|(path, change)| Done::File {
                    path,
                    from: from.clone(),
                    change,
                })
                .collect(),
        }),
        ("RUNNING", call @ Call::Shell { .. }) => {
            let task = said.split_once("task id: ")?.1.split_whitespace().next()?;
            open.tasks.insert(task.to_string(), (id, call));
            None
        }
        _ => None,
    }
}

/// A background command's end, told by its task.
fn finished(line: &Line, open: &mut Open) -> Option<Event> {
    let said = line.o["content"].as_str()?;
    let task = said.split_once("sender=")?.1.split_whitespace().next()?;
    // a message with no exit code leaves the command running
    let code = said.split_once("Command exited with code ")?.1;
    let code: String = code.chars().take_while(char::is_ascii_digit).collect();
    let (id, call) = open.tasks.remove(task)?;
    match call {
        Call::Shell { command, ps, from } if code == "0" => Some(Event {
            id,
            at: line.at("created_at")?,
            done: vec![shell(command, ps, from, said)],
        }),
        _ => None,
    }
}

fn shell(command: String, ps: bool, from: String, said: &str) -> Done {
    let output = said.split_once("Command output:\n").map_or("", |s| s.1);
    let output = output.split_once("\nLog: ").map_or(output, |s| s.0);
    Done::Shell {
        command,
        ps,
        op: Value::Null,
        output: output.to_string(),
        from,
    }
}
