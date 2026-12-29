//! chatchanges: the files each turn of a Claude chat changed
//! (the oracle is native/vectors/cli-changes.json).

use super::digest::{clip, since};
use super::resolve;
use super::rows::{self, Ctx};
use crate::out::{self, Colour};
use crate::req::Request;
use chatq_core::autoscan::read::is_noise_in;
use chatq_core::live::index::IndexRow;
use chatq_core::live::transcript::slug_in;
use chatq_core::time::{Flavour, Instant, parse_text};
use chatq_core::transcript::{cwds, unescape_json};
use regex::Regex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead as _, Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a changes pattern")
}

const NAMES: [&str; 4] = ["Edit", "MultiEdit", "Write", "NotebookEdit"];

static NAMED: LazyLock<Regex> =
    LazyLock::new(|| regex(r#"(?i)"name":"(?:Edit|MultiEdit|Write|NotebookEdit)""#));
static LITE: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r#""type":"tool_use","id":"([^"]+)","name":"(Edit|MultiEdit|Write|NotebookEdit)","input":\{.*?"(?:file_path|notebook_path)":"((?:[^"\\]|\\.)*)""#,
    )
});
static OLD: LazyLock<Regex> = LazyLock::new(|| regex(r#""old_string"\s*:"#));
static USE_ID: LazyLock<Regex> = LazyLock::new(|| regex(r#""tool_use_id":"([^"]+)""#));
static SAID: LazyLock<Regex> =
    LazyLock::new(|| regex(r#""(?:content|text)":"((?:[^"\\]|\\.){1,2000})"#));
static STAMP: LazyLock<Regex> = LazyLock::new(|| regex(r#""timestamp":"([^"]*)""#));

/// The chat's root: the cwd of the transcript whose slug is the folder it is
/// filed in, else the first one.
fn root_of(path: &Path, fl: Flavour) -> String {
    let Ok(mut f) = chatq_core::live::tail::open_read(path) else {
        return String::new();
    };
    let mut head = Vec::new();
    if (&mut f).take(65_536).read_to_end(&mut head).is_err() {
        return String::new();
    }
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let slug = path
        .parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mine = |c: &String| rows::same(&slug_in(c, fl), &slug);
    let more = len > head.len() as u64;
    let mut all = cwds(&chatq_core::live::tail::get_string(&head, fl), fl);
    let mut pick = all.iter().find(|c| mine(c)).cloned();
    // a big first record can push the cwd past the head
    if pick.is_none() && more && f.seek(SeekFrom::Start(0)).is_ok() {
        for line in std::io::BufReader::new(f).split(b'\n').take(2000) {
            let Ok(line) = line else { break };
            let line = String::from_utf8_lossy(&line);
            if !line.contains("\"cwd\"") {
                continue;
            }
            let found = cwds(&line, fl);
            pick = found.iter().find(|c| mine(c)).cloned();
            if all.is_empty() {
                all = found;
            }
            if pick.is_some() {
                break;
            }
        }
    }
    pick.or_else(|| all.first().cloned()).unwrap_or_default()
}

struct Edit {
    id: String,
    at: Instant,
    file: String,
    n: i64,
    agent: bool,
}

/// What the transcripts read so far say.
#[derive(Default)]
struct Read {
    prompts: Vec<(Instant, String)>,
    edits: Vec<Edit>,
    created: HashSet<String>,
    failed: HashSet<String>,
    /// the tool_use ids met, in every file of the chat
    seen: HashSet<String>,
}

fn text_of(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// A tool's result: whether its call failed, or made a file.
fn result_line(line: &str, out: &mut Read) {
    let bad = line.contains(r#""is_error":true"#);
    if !bad && !line.contains("File created successfully") {
        return;
    }
    let blocks = serde_json::from_str::<Value>(line)
        .ok()
        .and_then(|o| o.get("message")?.get("content")?.as_array().cloned());
    let Some(blocks) = blocks else {
        for m in USE_ID.captures_iter(line) {
            let set = if bad {
                &mut out.failed
            } else {
                &mut out.created
            };
            set.insert(m[1].to_string());
        }
        return;
    };
    for b in &blocks {
        let id = text_of(&b["tool_use_id"]);
        if text_of(&b["type"]) != "tool_result" || id.is_empty() {
            continue;
        }
        if b["is_error"] == true {
            out.failed.insert(id.to_string());
            continue;
        }
        let said = match &b["content"] {
            Value::String(s) => s.clone(),
            Value::Array(a) => a.iter().map(|p| text_of(&p["text"])).collect(),
            _ => String::new(),
        };
        if said.starts_with("File created successfully") {
            out.created.insert(id.to_string());
        }
    }
}

/// The calls of an assistant's record that change a file.
fn use_line(line: &str, fl: Flavour, agent: bool, out: &mut Read) {
    if let Ok(o) = serde_json::from_str::<Value>(line) {
        let Some(blocks) = o["message"]["content"].as_array() else {
            return;
        };
        let Some(at) = parse_text(text_of(&o["timestamp"]), fl) else {
            return;
        };
        if text_of(&o["type"]) != "assistant" {
            return;
        }
        for b in blocks {
            let name = text_of(&b["name"]);
            if text_of(&b["type"]) != "tool_use" || !NAMES.iter().any(|n| rows::same(n, name)) {
                continue;
            }
            let input = &b["input"];
            let file = Some(text_of(&input["file_path"]))
                .filter(|f| !f.is_empty())
                .unwrap_or_else(|| text_of(&input["notebook_path"]));
            let id = text_of(&b["id"]);
            if file.is_empty() || id.is_empty() || !out.seen.insert(id.to_string()) {
                continue;
            }
            let n = match &input["edits"] {
                Value::Array(a) if rows::same(name, "MultiEdit") => a.len().max(1) as i64,
                _ => 1,
            };
            out.edits.push(Edit {
                id: id.to_string(),
                at,
                file: file.to_string(),
                n,
                agent,
            });
        }
        return;
    }
    let Some(at) = STAMP
        .captures_iter(line)
        .last()
        .and_then(|m| parse_text(&m[1], fl))
    else {
        return;
    };
    let all: Vec<_> = LITE.captures_iter(line).collect();
    for (i, m) in all.iter().enumerate() {
        if !out.seen.insert(m[1].to_string()) {
            continue;
        }
        let mut n = 1;
        if &m[2] == "MultiEdit" {
            let from = m.get(0).map_or(0, |g| g.start());
            let stop = all
                .get(i + 1)
                .and_then(|x| x.get(0))
                .map_or(line.len(), |g| g.start());
            n = OLD.find_iter(&line[from..stop]).count().max(1) as i64;
        }
        out.edits.push(Edit {
            id: m[1].to_string(),
            at,
            file: unescape_json(&m[3], fl),
            n,
            agent,
        });
    }
}

/// A prompt typed: its text blocks, without what is machinery.
fn prompt_line(line: &str, fl: Flavour, out: &mut Read) {
    if line.contains(r#""isMeta":true"#)
        || line.contains(r#""isCompactSummary":true"#)
        || line.contains(r#""isSidechain":true"#)
    {
        return;
    }
    let (parts, at): (Vec<String>, Option<Instant>) = match serde_json::from_str::<Value>(line) {
        Ok(o) => {
            if text_of(&o["type"]) != "user" || !o["message"].is_object() {
                return;
            }
            let parts = match &o["message"]["content"] {
                Value::String(s) => vec![s.clone()],
                Value::Array(a) => a
                    .iter()
                    .filter(|p| text_of(&p["type"]) == "text")
                    .map(|p| text_of(&p["text"]).to_string())
                    .collect(),
                _ => Vec::new(),
            };
            (parts, parse_text(text_of(&o["timestamp"]), fl))
        }
        // a cut record: the start of each text in it
        Err(_) => (
            SAID.captures_iter(line)
                .map(|m| unescape_json(&m[1], fl))
                .collect(),
            STAMP
                .captures_iter(line)
                .last()
                .and_then(|m| parse_text(&m[1], fl)),
        ),
    };
    let text = parts
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty() && !is_noise_in(p, fl))
        .collect::<Vec<_>>()
        .join("\n");
    if let (false, Some(at)) = (text.is_empty(), at) {
        out.prompts.push((at, text));
    }
}

/// One file's turns: a subagent's first "prompt" is its task, not a turn, so
/// only the chat's own file (`main`) gives prompts.
fn read_file(path: &Path, fl: Flavour, main: bool, out: &mut Read) {
    let Ok(f) = chatq_core::live::tail::open_read(path) else {
        return;
    };
    for line in std::io::BufReader::new(f).split(b'\n') {
        let Ok(line) = line else { break };
        let line = String::from_utf8_lossy(&line);
        let line = line.trim_end_matches('\r').trim_start_matches('\u{FEFF}');
        if line.contains(r#""tool_result""#) {
            result_line(line, out);
        } else if line.contains(r#""type":"tool_use""#)
            && line.contains(r#""type":"assistant""#)
            && NAMED.is_match(line)
            && !line.starts_with(r#"{"type":"api-request-shape""#)
        {
            use_line(line, fl, !main, out);
        } else if main && line.contains(r#""type":"user""#) {
            prompt_line(line, fl, out);
        }
    }
}

/// `agent-*.jsonl` under `dir`, at any depth, in name order.
fn agent_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut all: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    all.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    let (dirs, files): (Vec<_>, Vec<_>) = all.into_iter().partition(|p| p.is_dir());
    out.extend(files.into_iter().filter(|p| {
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        name.starts_with("agent-") && name.ends_with(".jsonl")
    }));
    for p in dirs {
        agent_files(&p, out);
    }
}

// some of its fields are read by the vector's replay alone
#[cfg_attr(not(test), allow(dead_code))]
pub struct File {
    /// relative to the project's folder, `/` between
    pub path: String,
    pub full: String,
    pub edits: i64,
    pub created: bool,
    pub by_agent: i64,
}

// some of its fields are read by the vector's replay alone
#[cfg_attr(not(test), allow(dead_code))]
pub struct Turn {
    pub number: usize,
    pub at: Instant,
    pub prompt: String,
    pub edits: i64,
    pub files: Vec<File>,
}

/// The turns that changed a file, oldest first; `from` counts only the calls
/// made from then on.
pub fn turns(path: &Path, fl: Flavour, from: Option<Instant>) -> Vec<Turn> {
    let root = root_of(path, fl);
    let root = root.replace('/', "\\");
    let root = root.trim_end_matches('\\');
    let mut read = Read::default();
    read_file(path, fl, true, &mut read);
    let mut agents = Vec::new();
    agent_files(&path.with_extension(""), &mut agents);
    for f in agents {
        read_file(&f, fl, false, &mut read);
    }
    read.prompts.sort_by_key(|p| p.0);
    let mut built: Vec<Turn> = read
        .prompts
        .iter()
        .enumerate()
        .map(|(i, (at, text))| {
            let first = text
                .split('\n')
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("");
            Turn {
                number: i + 1,
                at: *at,
                prompt: first.split_whitespace().collect::<Vec<_>>().join(" "),
                edits: 0,
                files: Vec::new(),
            }
        })
        .collect();
    let mut by_file: HashMap<(usize, String), usize> = HashMap::new();
    // stable: calls of one instant stay as they were read
    read.edits.sort_by_key(|e| e.at);
    for e in &read.edits {
        if read.failed.contains(&e.id) || from.is_some_and(|f| e.at < f) {
            continue;
        }
        let Some(k) = built.iter().rposition(|t| t.at <= e.at) else {
            continue;
        };
        let full = e.file.replace('/', "\\");
        let under = !root.is_empty()
            && full
                .to_lowercase()
                .starts_with(&format!("{}\\", root.to_lowercase()));
        let rel: String = if under {
            full.chars().skip(root.chars().count() + 1).collect()
        } else {
            full.clone()
        };
        let i = *by_file.entry((k, full.to_lowercase())).or_insert_with(|| {
            built[k].files.push(File {
                path: rel.replace('\\', "/"),
                full: full.clone(),
                edits: 0,
                created: false,
                by_agent: 0,
            });
            built[k].files.len() - 1
        });
        let f = &mut built[k].files[i];
        f.edits += e.n;
        f.created |= read.created.contains(&e.id);
        if e.agent {
            f.by_agent += e.n;
        }
        built[k].edits += e.n;
    }
    built.retain(|t| !t.files.is_empty());
    built
}

/// The newest Claude chat of this project.
fn newest_here(ctx: &Ctx, rows: Vec<IndexRow>) -> Option<IndexRow> {
    let here = rows::scope(&ctx.cwd, ctx.fl);
    rows.into_iter()
        .filter(|r| !r.hidden && r.title != "(empty)" && rows::in_project(r, &here))
        .rev()
        .max_by_key(|r| ctx.when(r))
}

/// How many of `all` turns are left unshown. -Since alone asks for everything
/// since then; -Turns, or neither, a count.
fn earlier(all: usize, since: bool, turns: Option<&Value>) -> usize {
    let cap = if since && turns.is_none() {
        0
    } else {
        turns.and_then(Value::as_u64).unwrap_or(5) as usize
    };
    if cap > 0 { all.saturating_sub(cap) } else { 0 }
}

pub fn run(r: &Request) -> i32 {
    let Some(ctx) = Ctx::of(r) else { return 1 };
    let said = |text: &str| {
        out::say(text, Colour::Yellow);
        0
    };
    let asked = r.text("Since");
    let from = if asked.is_empty() {
        None
    } else {
        match since(&ctx, asked) {
            Some(f) => Some(f),
            None => {
                return said(&format!(
                    "  -Since '{asked}': use 1d, 12h, 90m or a time like 09:00"
                ));
            }
        }
    };
    let typed = r.list("Target").join(" ");
    let typed = typed.trim();
    let row = if typed.is_empty() {
        let rows = rows::sync_said(&ctx, &["claude"], false).rows;
        match newest_here(&ctx, rows) {
            Some(row) => row,
            None => {
                return said("  no Claude chat in this project - name one: chatchanges \"title\"");
            }
        }
    } else {
        let rows = rows::sync_said(&ctx, &[], false).rows;
        match resolve::resolve(&ctx, rows, typed, r.flag("AllProjects")) {
            Ok(row) => row,
            Err(why) => return said(&format!("  {why}")),
        }
    };
    if !rows::same(&row.provider, "claude") {
        return said(&format!(
            "  '{}' is a {} chat - Codex chats not yet; chatchanges reads Claude transcripts only",
            row.title, row.provider
        ));
    }
    let all = turns(Path::new(&row.path), ctx.fl, from);
    let skipped = earlier(all.len(), from.is_some(), r.args.get("Turns"));
    let shown = &all[skipped..];
    let width = out::width();
    out::line("");
    let s = if shown.len() == 1 { "" } else { "s" };
    out::say(
        &format!(
            "  {}  ·  {} turn{s} with file changes",
            clip(&row.title, width - 30),
            shown.len()
        ),
        Colour::Cyan,
    );
    if shown.is_empty() {
        out::say("  no file changes recorded in that time", Colour::DarkGray);
        out::line("");
        return 0;
    }
    for t in shown {
        out::line(&format!(
            "  {}  {}",
            ctx.clock(t.at, "%m-%d %H:%M"),
            clip(&t.prompt, width - 15)
        ));
        let longest = t.files.iter().map(|f| f.path.encode_utf16().count()).max();
        let pw = longest.unwrap_or(0).min(width.saturating_sub(40).max(20));
        for f in &t.files {
            let mut what = Vec::new();
            if f.created {
                what.push("created".to_string());
            }
            let more = f.edits - i64::from(f.created);
            if more > 0 {
                what.push(format!("{more} edit{}", if more == 1 { "" } else { "s" }));
            }
            let mut line = what.join(", ");
            if f.by_agent > 0 {
                line += &format!(" ({} by subagent)", f.by_agent);
            }
            out::say(
                &format!("      {}  {line}", out::cell(&f.path, pw)),
                Colour::DarkGray,
            );
        }
    }
    if skipped > 0 {
        let s = if skipped == 1 { "" } else { "s" };
        out::say(
            &format!("  + {skipped} earlier turn{s} changed files - a larger -Turns shows them"),
            Colour::DarkGray,
        );
    }
    out::line("");
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const AT: &str = "2026-01-02T03:0";

    fn user(minute: u8, content: Value) -> String {
        json!({"type": "user", "timestamp": format!("{AT}{minute}:00Z"),
            "message": {"role": "user", "content": content}})
        .to_string()
    }

    fn call(minute: u8, id: &str, file: &str) -> String {
        json!({"type": "assistant", "timestamp": format!("{AT}{minute}:00Z"),
            "message": {"role": "assistant", "content": [{"type": "tool_use", "id": id,
                "name": "Edit", "input": {"file_path": file}}]}})
        .to_string()
    }

    /// The turns of `lines`, filed under the folder `slug`.
    fn read(name: &str, slug: &str, lines: &[String]) -> Vec<Turn> {
        let dir = std::env::temp_dir().join(format!("chatq-changes-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(slug)).unwrap();
        let path = dir.join(slug).join("c.jsonl");
        std::fs::write(&path, lines.join("\n") + "\n").unwrap();
        let got = turns(&path, Flavour::Desktop, None);
        let _ = std::fs::remove_dir_all(&dir);
        got
    }

    #[test]
    fn a_commands_echo_is_no_turn_and_a_reminder_beside_a_prompt_leaves_it_one() {
        let text = |t: &str| json!({"type": "text", "text": t});
        let asked = json!([
            text("fix the rest"),
            text("<system-reminder>a hook said so</system-reminder>")
        ]);
        let echo = "<command-name>/model</command-name><command-args>opus</command-args>";
        let t = read(
            "noise",
            "p",
            &[
                user(1, asked),
                call(2, "a", "C:\\p\\a"),
                user(3, json!(echo)),
                call(4, "b", "C:\\p\\b"),
            ],
        );
        assert_eq!(t.len(), 1);
        assert_eq!(
            (t[0].prompt.as_str(), t[0].files.len()),
            ("fix the rest", 2)
        );
    }

    #[test]
    fn cut_lines_are_read_by_their_text() {
        let prompt = format!(
            r#"{{"type":"user","timestamp":"{AT}1:00Z","message":{{"role":"user","content":[{{"type":"text","text":"do it"}}"#
        );
        // a MultiEdit of two, a Write and a call that fails, the record cut
        let calls = format!(
            r#"{{"type":"assistant","timestamp":"{AT}2:00Z","message":{{"content":[{{"type":"tool_use","id":"m","name":"MultiEdit","input":{{"file_path":"C:\\p\\a","edits":[{{"old_string":"1","new_string":"2"}},{{"old_string":"3","new_string":"4"}}]}}}},{{"type":"tool_use","id":"w","name":"Write","input":{{"file_path":"C:\\p\\b","content":"x"}}}},{{"type":"tool_use","id":"f","name":"Edit","input":{{"file_path":"C:\\p\\c","old_string":"#
        );
        let made = r#"{"type":"user","message":{"content":[{"tool_use_id":"w","type":"tool_result","content":"File created successfully at: b"#.to_string();
        let failed = r#"{"type":"user","message":{"content":[{"tool_use_id":"f","type":"tool_result","is_error":true,"content":"no"#.to_string();
        let t = read("cut", "p", &[prompt, calls, made, failed]);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].prompt, "do it");
        let files: Vec<(&str, i64, bool)> = t[0]
            .files
            .iter()
            .map(|f| (f.full.as_str(), f.edits, f.created))
            .collect();
        assert_eq!(files, [("C:\\p\\a", 2, false), ("C:\\p\\b", 1, true)]);
    }

    #[test]
    fn a_cwd_past_the_first_64_kb_still_makes_paths_relative() {
        let t = read(
            "cwd",
            "C--p-proj",
            &[
                user(1, json!("y".repeat(70_000))),
                json!({"type": "user", "cwd": "C:\\p\\proj"}).to_string(),
                call(2, "a", "C:\\p\\proj\\src\\a.rs"),
            ],
        );
        assert_eq!(t[0].files[0].path, "src/a.rs");
    }

    #[test]
    fn a_transcript_that_is_not_there_has_no_turns() {
        let gone = std::env::temp_dir()
            .join("chatq-changes-no-such")
            .join("c.jsonl");
        assert!(turns(&gone, Flavour::Desktop, None).is_empty());
    }

    #[test]
    fn turns_keeps_the_last_ones() {
        let of = |since, turns: Option<u64>| earlier(8, since, turns.map(Value::from).as_ref());
        assert_eq!(of(false, Some(2)), 6);
        assert_eq!(of(true, Some(2)), 6);
        assert_eq!(of(false, None), 3);
        // -Since alone: all since then
        assert_eq!(of(true, None), 0);
        assert_eq!(of(false, Some(20)), 0);
    }

    /// native/vectors/cli-changes.json: the turns and their files.
    #[test]
    fn the_turns_are_the_powershells() {
        rows::test::replay("cli-changes", |dir, fl, input, now| {
            let ctx = rows::test::ctx(dir, fl, "", now);
            for f in input["files"].as_array().unwrap() {
                let path = dir.join(f["at"].as_str().unwrap());
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                let lines = f["lines"].as_array().unwrap().iter();
                let body: Vec<&str> = lines.filter_map(Value::as_str).collect();
                std::fs::write(path, body.join("\n") + "\n").unwrap();
            }
            let from = input["since"].as_str().map(rows::test::instant);
            turns(&dir.join(input["path"].as_str().unwrap()), fl, from)
                .iter()
                .map(|t| {
                    let files: Vec<Value> = t
                        .files
                        .iter()
                        .map(|f| json!([f.path, f.full, f.edits, f.created, f.by_agent]))
                        .collect();
                    let at = ctx.clock(t.at, "%Y-%m-%d %H:%M:%S");
                    json!([t.number, at, t.prompt, t.edits, files])
                })
                .collect()
        });
    }
}
