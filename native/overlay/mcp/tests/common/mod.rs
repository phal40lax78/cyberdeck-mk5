// The fixtures the tests share: a chatq root built under the test exe's own
// folder, data/mcp-test/<case>, as the console's index tests build theirs
// (native/overlay/src/console/index.rs), never in the system's temp. Each
// case starts from an empty folder, so a run never reads the last one's.

#![allow(dead_code)]

use chatq_core::time::Instant;
use chrono::DateTime;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The moment every in-process test calls at: a fixed one, so an age is a
/// number and not a clock.
pub const NOW_MS: i64 = 1_796_349_058_719;

pub fn now() -> Instant {
    DateTime::from_timestamp_millis(NOW_MS).unwrap()
}

/// One case's chatq root.
pub struct Fixture {
    pub root: PathBuf,
}

/// An empty root for `case`, its `data` folder made.
pub fn case(name: &str) -> Fixture {
    let root = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("data")
        .join("mcp-test")
        .join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("data")).unwrap();
    Fixture { root }
}

/// A root with no `data` folder: chatq is not installed there.
pub fn empty_case(name: &str) -> Fixture {
    let f = case(name);
    std::fs::remove_dir_all(f.root.join("data")).unwrap();
    f
}

impl Fixture {
    pub fn root_str(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }

    pub fn data(&self, rel: &str) -> PathBuf {
        self.root.join("data").join(rel)
    }

    pub fn ctx(&self) -> chatq_mcp::tools::Ctx {
        chatq_mcp::tools::Ctx::new(&self.root_str())
    }

    pub fn write(&self, rel: &str, bytes: impl AsRef<[u8]>) {
        let p = self.data(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, bytes).unwrap();
    }

    pub fn write_json(&self, rel: &str, v: &Value) {
        self.write(rel, v.to_string());
    }

    /// data/overlay.json as the overlay writes it, with `rows` and a header
    /// holding the watcher word and a usage list.
    pub fn overlay(&self, pid: u32, age_ms: i64, rows: Vec<Value>) {
        self.write_json("overlay.json", &overlay_doc(pid, age_ms, rows));
    }
}

pub fn overlay_doc(pid: u32, age_ms: i64, rows: Vec<Value>) -> Value {
    json!({
        "schema": 1,
        "version": "1.3.23",
        "pid": pid,
        "at": NOW_MS - age_ms,
        "header": {
            "usage": [{
                "provider": "Claude", "source": "live", "at": NOW_MS - 400_000, "stale": false,
                "why": null, "plan": null, "status": "10:47",
                "windows": [
                    { "label": "5h", "percent": 13, "resetsAt": NOW_MS + 3_600_000, "severity": "normal", "limited": false },
                    { "label": "week", "percent": 80, "resetsAt": NOW_MS + 86_400_000, "severity": "normal", "limited": true },
                ],
            }, {
                "provider": "Copilot", "source": "cache", "at": null, "stale": true,
                "why": "gh gave no answer in 20 s", "windows": [],
            }],
            "usageWhy": "live usage asks the network",
            "watcher": "running",
        },
        "counts": { "waiting": 1, "busy": 5, "idle": 8, "running": 0, "queued": 2, "needsInput": 0, "cutOff": 0, "unread": 3, "auto": 9 },
        "rows": rows,
    })
}

/// A session row as the collector writes it.
pub fn session_row(title: &str, prompt: &str) -> Value {
    json!({
        "key": "s:abc", "kind": "session", "provider": "claude", "status": "busy", "chat": "busy",
        "rank": 1, "project": "Chat-Session-Agent-Mk5", "title": title, "prompt": prompt,
        "promptKind": "last", "detail": null, "since": NOW_MS - 360_000, "sessionId": "abc",
        "pids": [4], "cwd": "c:\\work\\chatq", "job": null, "order": 0, "stateText": "working 6m",
        "where": "vscode", "unread": false, "mode": "auto", "titled": true,
    })
}

// ---------------------------------------------------------------- the index

/// One row of chat-index.csv.
pub struct Chat<'a> {
    pub provider: &'a str,
    pub id: &'a str,
    pub title: &'a str,
    pub group: &'a str,
    pub hidden: bool,
    pub when: &'a str,
    pub first: &'a [&'a str],
    pub last: &'a [&'a str],
    pub cwd: &'a str,
}

impl<'a> Chat<'a> {
    pub fn new(provider: &'a str, id: &'a str, title: &'a str, when: &'a str) -> Chat<'a> {
        Chat {
            provider,
            id,
            title,
            group: "grp",
            hidden: false,
            when,
            first: &[],
            last: &[],
            cwd: "",
        }
    }
}

fn csv(fields: &[&str]) -> String {
    let q: Vec<String> = fields
        .iter()
        .map(|f| format!("\"{}\"", f.replace('"', "\"\"")))
        .collect();
    q.join(",") + "\r\n"
}

/// chat-index.csv as Windows PowerShell 5.1's Export-Csv writes it: every
/// field quoted, the previews joined by U+001F.
pub fn index_csv(rows: &[Chat]) -> String {
    let mut out = csv(&[
        "Provider", "Path", "Size", "Mtime", "Id", "Title", "Titled", "Group", "Hidden", "When",
        "First", "Last", "Cwd", "NoCwd",
    ]);
    for r in rows {
        out += &csv(&[
            r.provider,
            &format!("C:\\logs\\{}.jsonl", r.id),
            "100",
            "639303330237603214",
            r.id,
            r.title,
            "auto",
            r.group,
            if r.hidden { "True" } else { "False" },
            r.when,
            &r.first.join("\u{1F}"),
            &r.last.join("\u{1F}"),
            r.cwd,
            "False",
        ]);
    }
    out
}

pub fn write_index(f: &Fixture, rows: &[Chat]) {
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend(index_csv(rows).into_bytes());
    f.write("chat-index.csv", bytes);
}

// ---------------------------------------------------------------- answers

/// The answer of a tool call, its one text block read as JSON.
pub fn answer(out: &chatq_mcp::tools::Outcome) -> Value {
    serde_json::from_str(&out.text).unwrap_or_else(|e| panic!("not JSON ({e}): {}", out.text))
}

/// A call over a root, at [now], with the arguments given as JSON.
pub fn call(f: &Fixture, tool: &str, args: Value) -> chatq_mcp::tools::Outcome {
    chatq_mcp::tools::call(&f.ctx(), tool, Some(&args), now()).expect("a known tool")
}

pub fn ok(f: &Fixture, tool: &str, args: Value) -> Value {
    let o = call(f, tool, args);
    assert!(!o.is_error, "{tool} failed: {}", o.text);
    answer(&o)
}

pub fn fails(f: &Fixture, tool: &str, args: Value) -> String {
    let o = call(f, tool, args);
    assert!(o.is_error, "{tool} answered: {}", o.text);
    o.text
}

pub fn ids(chats: &Value) -> Vec<String> {
    chats
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap().to_string())
        .collect()
}

pub fn path_of(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
