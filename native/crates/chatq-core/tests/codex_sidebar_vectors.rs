//! native/vectors/codex-sidebar.json: the process half of the Codex sidebar
//! test, as
//! [chatq_core::live::procs::codex_sidebar_of] answers it.
//! A case with a `kind` is a run or a cancel through the sidebar:
//! [sidebarrun].

mod common;

use chatq_core::live::procs::codex_sidebar_of;
use chatq_core::live::types::Proc;
use chatq_core::sidebarrun::{self, Ask, Removed, Rpc, SidebarIo, TAIL, Waits, read_from};
use chatq_core::time::Instant;
use chrono::{DateTime, TimeDelta};
use common::{Report, load};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[test]
fn every_process_list_as_powershell_reads_it() {
    let mut r = Report::new("codex-sidebar.json");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/codex-sidebar");
    for (n, c) in load("codex-sidebar").into_iter().enumerate() {
        if c.input.get("kind").is_some() {
            let got = scripted(&c.input, &root.join(n.to_string()));
            for fl in c.flavours() {
                r.check(&c, fl, &got);
            }
            continue;
        }
        let list: Vec<Proc> = c.input["processes"]
            .as_array()
            .expect("processes")
            .iter()
            .map(|p| Proc {
                pid: p["pid"].as_u64().expect("pid") as u32,
                parent: p["parent"].as_u64().expect("parent") as u32,
                name: p["name"].as_str().expect("name").to_string(),
                created: None,
            })
            .collect();
        let got = json!({"sidebar": codex_sidebar_of(&list)});
        for fl in c.flavours() {
            r.check(&c, fl, &got);
        }
    }
    r.finish();
}

/// The rollout is a real file; the clock, the hold on it, its write time, the
/// app-server and the headless codex are the case's.
struct Scripted {
    path: PathBuf,
    now: Instant,
    slept: f64,
    sleeps: usize,
    held: bool,
    stale: bool,
    ticks: Vec<Value>,
    answers: VecDeque<Rpc>,
    headless: i32,
    calls: Vec<Value>,
    lines: Vec<Value>,
}

fn append(path: &Path, lines: &Value) {
    let mut f = std::fs::File::options()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    for l in lines.as_array().into_iter().flatten() {
        if let Some(l) = l.as_str() {
            writeln!(f, "{l}").unwrap();
        }
    }
}

impl Scripted {
    fn of(i: &Value, path: PathBuf) -> Scripted {
        let answers = i["rpc"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|a| !a.is_null())
            .map(|a| {
                if a.get("ok").is_some() {
                    Rpc::NoAnswer
                } else if a.get("error").is_some() {
                    Rpc::Error
                } else {
                    Rpc::Result(a["result"].clone())
                }
            })
            .collect();
        Scripted {
            path,
            now: DateTime::UNIX_EPOCH + TimeDelta::days(20_454),
            slept: 0.0,
            sleeps: 0,
            held: i["held"].as_bool().unwrap_or(true),
            stale: i["stale"].as_bool().unwrap_or(false),
            ticks: i["ticks"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|t| !t.is_null())
                .cloned()
                .collect(),
            answers,
            headless: i["headless"].as_i64().unwrap_or(0) as i32,
            calls: Vec::new(),
            lines: Vec::new(),
        }
    }
}

impl SidebarIo for Scripted {
    fn read(&mut self, from: Option<u64>) -> Result<(u64, Vec<String>), String> {
        read_from(&self.path, from, TAIL).map_err(|e| e.to_string())
    }
    fn held(&mut self) -> bool {
        self.held
    }
    fn written(&mut self) -> Option<Instant> {
        let ago = if self.stale { 60 } else { 0 };
        Some(self.now - TimeDelta::minutes(ago))
    }
    fn now(&mut self) -> Instant {
        self.now
    }
    fn sleep(&mut self, d: Duration) {
        self.now += TimeDelta::from_std(d).unwrap();
        self.slept += d.as_secs_f64();
        if let Some(t) = self.ticks.get(self.sleeps).cloned() {
            append(&self.path, &t["append"]);
            if let Some(held) = t.get("held").and_then(Value::as_bool) {
                self.held = held;
            }
        }
        self.sleeps += 1;
        assert!(self.sleeps <= 1000, "the case runs away");
    }
    fn rpc(&mut self, method: &str, params: &Value) -> Rpc {
        self.calls.push(json!({"method": method, "params": params}));
        self.answers.pop_front().unwrap_or(Rpc::NoAnswer)
    }
    fn headless(&mut self) -> Result<i32, String> {
        Ok(self.headless)
    }
    fn emit(&mut self, line: &Value) {
        self.lines.push(line.clone());
    }
}

fn scripted(i: &Value, dir: &Path) -> Value {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join("rollout.jsonl");
    std::fs::write(&path, "").unwrap();
    append(&path, &i["rollout"]);
    let mut io = Scripted::of(i, path);
    if i["kind"] == "cancel" {
        let removed = match sidebarrun::remove_queued(&mut io, "t1", "chatq-j1-1") {
            Removed::Deleted => "deleted",
            Removed::Gone => "gone",
            Removed::Unknown => "unknown",
        };
        return json!({"removed": removed, "rpc": io.calls});
    }
    let ask = Ask {
        thread: "t1",
        msg_id: "chatq-j1-1",
        prompt: i["prompt"].as_str().expect("prompt"),
    };
    let code = sidebarrun::run(&mut io, &ask, &Waits::default());
    json!({"code": code, "lines": io.lines, "rpc": io.calls, "slept": io.slept})
}

/// The sidebar takes the item just as it is deleted: the delete says false,
/// and the turn that then shows is followed to its end, never run headless.
#[test]
fn a_delete_that_says_false_and_whose_turn_then_shows_is_followed_to_the_end() {
    let line = |kind: &str, payload: Value| {
        json!({"timestamp": "2020-01-01T00:00:00.000Z", "type": kind, "payload": payload})
            .to_string()
    };
    let turn = [
        line(
            "event_msg",
            json!({"type": "task_started", "turn_id": "u1"}),
        ),
        line(
            "response_item",
            json!({"type": "message", "role": "user",
                "content": [{"type": "input_text", "text": "Fix the build."}]}),
        ),
        line(
            "event_msg",
            json!({"type": "task_complete", "turn_id": "u1", "last_agent_message": "done"}),
        ),
    ];
    // the wait for a take is 20 polls of a second; the turn shows after it
    let mut ticks = vec![json!({"append": []}); 30];
    ticks.push(json!({"append": turn}));
    let input = json!({"kind": "run", "prompt": "Fix the build.", "rollout": [],
        "ticks": ticks, "headless": 7,
        "rpc": [{"result": {}},
            {"result": {"data": [{"id": "q9", "clientUserMessageId": "chatq-j1-1"}]}},
            {"result": {"deleted": false}}]});
    let dir = std::env::current_exe()
        .expect("exe")
        .with_file_name("codex-sidebar-late-take");
    let got = scripted(&input, &dir);
    assert_eq!(got["code"], 0, "{got}");
    let calls: Vec<&str> = got["rpc"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["method"].as_str().unwrap())
        .collect();
    assert_eq!(
        calls,
        [
            "thread/queue/add",
            "thread/queue/list",
            "thread/queue/delete"
        ]
    );
    let last = got["lines"].as_array().unwrap().last().unwrap();
    assert_eq!(last["type"], "turn.completed", "{got}");
}
