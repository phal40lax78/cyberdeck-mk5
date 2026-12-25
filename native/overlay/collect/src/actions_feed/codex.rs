//! Codex's rollout. What a turn ran comes as a finished item, its
//! `CommandExecution` or its `FileChange`. A record with neither, one with
//! the `legacy` history VS Code's panel can still keep, has its patches as
//! `patch_apply_end` and its shell calls as a call and the call's output. A
//! model that writes scripts calls one `exec` there, JavaScript that calls the
//! shell, and its output is what the script printed: often no exit code.

use super::{COMMIT_LINE, Call, Change, Done, Event, Line, Open, full, push_line};
use chatq_core::agysums::from_file_uri;
use chatq_core::time::Instant;
use serde_json::Value;
use std::collections::HashMap;
use std::iter::Peekable;
use std::str::Chars;

/// What a line needs to be one of those read; a rollout has a space after
/// each colon, so no word holds one
pub(super) const WORDS: [&[u8]; 4] = [
    b"\"item_completed\"",
    b"\"patch_apply_end\"",
    b"\"function_call",
    b"\"custom_tool_call",
];

pub(super) fn step(line: &Line, open: &mut Open) -> Vec<Event> {
    let p = &line.o["payload"];
    let ended = match (line.o["type"].as_str(), p["type"].as_str()) {
        (Some("event_msg"), Some("item_completed")) => item(line, open),
        (Some("event_msg"), Some("patch_apply_end")) if p["success"] == true => p["call_id"]
            .as_str()
            .zip(line.at("timestamp"))
            .map(|(id, at)| patched(line, id, &p["changes"], at)),
        (Some("response_item"), Some("function_call")) => {
            asked(line, open);
            None
        }
        (Some("response_item"), Some("function_call_output")) => answered(line, open),
        (Some("response_item"), Some("custom_tool_call")) => {
            if let Some(id) = p["call_id"].as_str().filter(|_| p["name"] == "exec") {
                let calls = scripted(p["input"].as_str().unwrap_or_default(), line.cwd);
                if calls.iter().any(Option::is_some) {
                    open.scripts.insert(id.to_string(), calls);
                }
            }
            None
        }
        (Some("response_item"), Some("custom_tool_call_output")) => printed(line, open),
        _ => None,
    };
    ended.into_iter().collect()
}

fn item(line: &Line, open: &mut Open) -> Option<Event> {
    let p = &line.o["payload"];
    let it = &p["item"];
    let id = it["id"].as_str()?;
    let at = p["completed_at_ms"]
        .as_i64()
        .and_then(chrono::DateTime::from_timestamp_millis)
        .or_else(|| line.at("timestamp"))?;
    match it["type"].as_str()? {
        "CommandExecution" => {
            // the call and its output say the same, with less
            open.calls.remove(id);
            open.items = true;
            if it["status"] != "completed" || it["exit_code"] != 0 {
                return None;
            }
            let (command, ps) = script(&it["command"])?;
            let from = match it["cwd"].as_str() {
                Some(c) if c.starts_with("file:") => from_file_uri(c)?,
                Some(c) if !c.is_empty() => c.to_string(),
                _ => line.cwd.to_string(),
            };
            let output = it["aggregated_output"].as_str().unwrap_or_default();
            Some(Event {
                id: id.to_string(),
                at,
                done: vec![Done::Shell {
                    command,
                    ps,
                    op: Value::Null,
                    output: output.to_string(),
                    from,
                }],
            })
        }
        "FileChange" if it["status"] == "completed" => Some(patched(line, id, &it["changes"], at)),
        _ => None,
    }
}

/// A patch's files, by their full paths; a move is one gone and one made.
fn patched(line: &Line, id: &str, changes: &Value, at: Instant) -> Event {
    let file = |path: &str, change| Done::File {
        path: path.to_string(),
        from: line.cwd.to_string(),
        change,
    };
    let mut done = Vec::new();
    for (path, c) in changes.as_object().into_iter().flatten() {
        match c["type"].as_str() {
            Some("add") => done.push(file(path, Change::Made)),
            Some("delete") => done.push(file(path, Change::Removed)),
            Some("update") => match c["move_path"].as_str().filter(|to| !to.is_empty()) {
                Some(to) => {
                    done.push(file(path, Change::Removed));
                    done.push(file(to, Change::Made));
                }
                None => done.push(file(path, Change::Edited)),
            },
            _ => {}
        }
    }
    Event {
        id: id.to_string(),
        at,
        done,
    }
}

/// A shell call, kept until its output.
fn asked(line: &Line, open: &mut Open) {
    let p = &line.o["payload"];
    let (Some(id), Some(args)) = (p["call_id"].as_str(), p["arguments"].as_str()) else {
        return;
    };
    let Ok(args) = serde_json::from_str::<Value>(args) else {
        return;
    };
    let text = |v: &Value| {
        v.as_str()
            .map(|c| (c.to_string(), powershell(args["shell"].as_str())))
    };
    let command = match p["name"].as_str() {
        Some("exec_command") => text(&args["cmd"]),
        Some("shell_command") => text(&args["command"]),
        Some("shell") => script(&args["command"]).or_else(|| text(&args["command"])),
        _ => None,
    };
    let Some((command, ps)) = command else {
        return;
    };
    let from = match args["workdir"].as_str().filter(|w| !w.is_empty()) {
        Some(w) => full(line.cwd, "", w),
        None => line.cwd.to_string(),
    };
    open.calls
        .insert(id.to_string(), Call::Shell { command, ps, from });
}

/// A shell call's output, where it says the call exited 0.
fn answered(line: &Line, open: &mut Open) -> Option<Event> {
    let p = &line.o["payload"];
    let id = p["call_id"].as_str()?;
    let Call::Shell { command, ps, from } = open.calls.remove(id)? else {
        return None;
    };
    let said = p["output"].as_str()?;
    let json = serde_json::from_str::<Value>(said).unwrap_or_default();
    let output = if json["metadata"]["exit_code"] == 0 {
        json["output"].as_str().unwrap_or_default()
    } else {
        // the header's line, not one the command printed
        let (head, output) = said.split_once("\nOutput:").unwrap_or((said, ""));
        let well = ["Process exited with code 0", "Exit code: 0"];
        if !head.lines().any(|l| well.contains(&l)) {
            return None;
        }
        output.trim_start_matches('\n')
    };
    Some(Event {
        id: id.to_string(),
        at: line.at("timestamp")?,
        done: vec![Done::Shell {
            command,
            ps,
            op: Value::Null,
            output: output.to_string(),
            from,
        }],
    })
}

/// Whether a line given as text is read as PowerShell: the system's own
/// shell's, unless it names one.
fn powershell(shell: Option<&str>) -> bool {
    shell.map_or(cfg!(windows), |s| {
        matches!(shell_name(s).as_str(), "pwsh" | "powershell")
    })
}

/// The shell commands a script calls, each a literal: one put together from
/// a variable is not guessed at, and is None.
fn scripted(js: &str, cwd: &str) -> Vec<Option<Call>> {
    let calls = js.split("tools.exec_command(").skip(1);
    calls
        .map(|rest| {
            let args = literals(rest)?;
            let from = match args.get("workdir") {
                Some(Some(w)) if !w.is_empty() => full(cwd, "", w),
                Some(None) => return None,
                _ => cwd.to_string(),
            };
            Some(Call::Shell {
                command: args.get("cmd")?.clone()?,
                ps: powershell(args.get("shell").and_then(|s| s.as_deref())),
                from,
            })
        })
        .collect()
}

/// The fields of the object `js` starts with, each a string or None for
/// anything else.
fn literals(js: &str) -> Option<HashMap<String, Option<String>>> {
    let mut c = js.trim_start().strip_prefix('{')?.chars().peekable();
    let mut out = HashMap::new();
    loop {
        while c.next_if(|c| c.is_whitespace() || *c == ',').is_some() {}
        let key = match c.peek()? {
            '}' => return Some(out),
            '"' | '\'' => string(&mut c)?,
            _ => {
                let mut key = String::new();
                while let Some(k) = c.next_if(|c| c.is_alphanumeric() || *c == '_' || *c == '$') {
                    key.push(k);
                }
                key
            }
        };
        while c.next_if(|c| c.is_whitespace()).is_some() {}
        // `...rest`, or a name alone
        if c.next()? != ':' {
            return None;
        }
        while c.next_if(|c| c.is_whitespace()).is_some() {}
        let mut value = match c.peek()? {
            '"' | '\'' | '`' => string(&mut c),
            _ => None,
        };
        // to the field's end; a string something is done to is no literal
        let mut depth = 0u32;
        loop {
            match *c.peek()? {
                ',' | '}' if depth == 0 => break,
                '"' | '\'' | '`' => {
                    value = None;
                    string(&mut c);
                    continue;
                }
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                w if w.is_whitespace() => {
                    c.next();
                    continue;
                }
                _ => {}
            }
            value = None;
            c.next();
        }
        out.insert(key, value);
    }
}

/// A JavaScript string from its opening quote, past its closing one; None
/// for a template that holds a value.
fn string(c: &mut Peekable<Chars>) -> Option<String> {
    let quote = c.next()?;
    let mut out: Vec<u16> = Vec::new();
    let mut whole = true;
    let hex = |c: &mut Peekable<Chars>, n: usize| {
        let code: String = c.take(n).collect();
        u16::from_str_radix(&code, 16).ok()
    };
    let mut buf = [0; 2];
    loop {
        let ch = match c.next()? {
            q if q == quote => break,
            '$' if quote == '`' && c.peek() == Some(&'{') => {
                whole = false;
                '$'
            }
            '\\' => match c.next()? {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                'b' => '\u{8}',
                'f' => '\u{c}',
                'v' => '\u{b}',
                '0' => '\0',
                '\n' => continue,
                'x' => {
                    out.push(hex(c, 2)?);
                    continue;
                }
                'u' if c.next_if_eq(&'{').is_some() => {
                    let code: String = c.by_ref().take_while(|&c| c != '}').collect();
                    u32::from_str_radix(&code, 16)
                        .ok()
                        .and_then(char::from_u32)?
                }
                'u' => {
                    // half of a pair where it is one: the other follows
                    out.push(hex(c, 4)?);
                    continue;
                }
                other => other,
            },
            other => other,
        };
        out.extend_from_slice(ch.encode_utf16(&mut buf));
    }
    whole.then(|| String::from_utf16_lossy(&out))
}

/// A script's end: what it printed, a text each time. An exit code is known
/// where the result was printed whole, or the code alone after the output;
/// where it was not, a command counts by git's own line.
fn printed(line: &Line, open: &mut Open) -> Option<Event> {
    let p = &line.o["payload"];
    let id = p["call_id"].as_str()?;
    let calls = open.scripts.remove(id)?;
    if open.items {
        return None;
    }
    let texts: Vec<&str> = p["output"]
        .as_array()?
        .iter()
        .filter_map(|t| t["text"].as_str())
        .collect();
    let (head, texts) = texts.split_first()?;
    if !head.starts_with("Script completed") {
        return None;
    }
    let results: Vec<(i64, String)> = texts
        .iter()
        .filter_map(|t| serde_json::from_str::<Value>(t).ok())
        .flat_map(|v| match v {
            Value::Array(a) => a,
            v => vec![v],
        })
        .filter_map(|v| {
            let output = v["output"].as_str().unwrap_or_default();
            Some((v["exit_code"].as_i64()?, output.to_string()))
        })
        .collect();
    let code = texts.last().and_then(|t| t.trim().parse::<i64>().ok());
    let told = if results.len() == calls.len() {
        Some(results)
    } else if let ([_], [output @ .., _], Some(code)) = (&calls[..], texts, code)
        && !output.is_empty()
    {
        Some(vec![(code, output.join("\n"))])
    } else {
        None
    };
    let done = match told {
        Some(told) => calls
            .into_iter()
            .zip(told)
            .filter_map(|(c, (code, output))| match c? {
                Call::Shell { command, ps, from } if code == 0 => Some(Done::Shell {
                    command,
                    ps,
                    op: Value::Null,
                    output,
                    from,
                }),
                _ => None,
            })
            .collect(),
        None => {
            let output = texts.join("\n");
            let commands: Vec<_> = calls
                .into_iter()
                .filter_map(|c| match c? {
                    Call::Shell { command, ps, from } => Some((command, ps, from)),
                    Call::Files { .. } => None,
                })
                .collect();
            // the one command that names `word`: of two, which one's line it
            // is cannot be told
            let one = |word: &str, line: bool| {
                let mut named = (0..commands.len()).filter(|&i| commands[i].0.contains(word));
                named.next().filter(|_| line && named.next().is_none())
            };
            let commit = one("commit", COMMIT_LINE.is_match(&output));
            let push = one("push", push_line(&output).is_some());
            let both = commit.into_iter().chain(push.filter(|_| push != commit));
            both.map(|i| {
                let (command, ps, from) = commands[i].clone();
                Done::Git {
                    command,
                    ps,
                    output: output.clone(),
                    from,
                }
            })
            .collect()
        }
    };
    Some(Event {
        id: id.to_string(),
        at: line.at("timestamp")?,
        done,
    })
}

/// A program's file name, lower-case, without `.exe`.
fn shell_name(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let name = name.to_ascii_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

/// A command's argv as the line a shell was given, and whether it reads as
/// PowerShell, where `\` is an ordinary character: the script handed to a
/// shell, else the words themselves.
fn script(argv: &Value) -> Option<(String, bool)> {
    let words: Vec<&str> = argv.as_array()?.iter().filter_map(Value::as_str).collect();
    let name = shell_name(words.first()?);
    let posix = matches!(name.as_str(), "bash" | "sh" | "zsh");
    if posix || matches!(name.as_str(), "pwsh" | "powershell" | "cmd") {
        let flag = words.iter().position(|w| {
            ["-command", "-c", "-lc", "/c"]
                .iter()
                .any(|f| w.eq_ignore_ascii_case(f))
        });
        if let Some(i) = flag {
            let rest = &words[i + 1..];
            // what follows a POSIX shell's script are its arguments
            let line = match posix {
                true => rest.first()?.to_string(),
                false => rest.join(" "),
            };
            return Some((line, !posix));
        }
    }
    let ps = cfg!(windows);
    let quote = if ps { "''" } else { "'\\''" };
    let line: Vec<String> = words
        .iter()
        .map(|w| match w.contains(char::is_whitespace) {
            true => format!("'{}'", w.replace('\'', quote)),
            false => w.to_string(),
        })
        .collect();
    Some((line.join(" "), ps))
}
