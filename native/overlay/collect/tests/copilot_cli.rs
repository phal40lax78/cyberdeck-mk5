//! [chatq_overlay_collect::copilot_cli] over a made store: what each tail of
//! events.jsonl says, which locks count, the titles, and where the rows go.
//! The event lines are Copilot CLI 1.0.129's own, their unread fields cut.

use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::copilot_cli::{CopilotState, refresh};
use chatq_overlay_collect::live_chats::Dialect;
use chatq_overlay_collect::live_chats::placed;
use chatq_overlay_collect::types::{CiSet, Env, Pass, Proc, Row, Seams};
use chrono::{DateTime, FixedOffset, TimeDelta};
use serde_json::{Value, json};
use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

const NOW: &str = "2026-12-24T15:40:00Z";
const SID: &str = "a6171c72-fd75-4010-955e-f96f12b1b7c5";
const PID: u32 = 9824;

const USER: &str = r#"{"type":"user.message","data":{"content":"RUN it","transformedContent":"<x>\n\nRUN it","parentAgentTaskId":"c04cc50f"},"timestamp":"2026-12-24T15:32:25.000Z"}"#;
const TURN: &str = r#"{"type":"assistant.turn_start","data":{"turnId":"0"},"timestamp":"2026-12-24T15:32:25.100Z"}"#;
const SAID: &str = r#"{"type":"assistant.message","data":{"content":"stub says PLAIN","toolRequests":[],"turnId":"0"},"timestamp":"2026-12-24T15:32:25.150Z"}"#;
const WANTS: &str = r#"{"type":"assistant.message","data":{"content":"","toolRequests":[{"toolCallId":"call_9195faf7","name":"powershell"}],"turnId":"0"},"timestamp":"2026-12-24T15:32:25.151Z"}"#;
const TOOL: &str = r#"{"type":"tool.execution_start","data":{"toolCallId":"call_9195faf7","toolName":"powershell","turnId":"0"},"timestamp":"2026-12-24T15:32:25.152Z"}"#;
const PERM: &str = r#"{"type":"permission.requested","data":{"requestId":"a7949aaa","permissionRequest":{"kind":"shell","toolCallId":"call_9195faf7","fullCommandText":"New-Item -ItemType File made-by-tool.txt","intention":"make a file"}},"timestamp":"2026-12-24T15:32:25.200Z"}"#;
const PERM_DONE: &str = r#"{"type":"permission.completed","data":{"requestId":"a7949aaa","toolCallId":"call_9195faf7","result":{"kind":"denied-no-approval-rule-and-could-not-request-from-user"}},"timestamp":"2026-12-24T15:32:26.522Z"}"#;
const TOOL_DONE: &str = r#"{"type":"tool.execution_complete","data":{"toolCallId":"call_9195faf7","success":false},"timestamp":"2026-12-24T15:32:26.524Z"}"#;
const TURN_END: &str =
    r#"{"type":"assistant.turn_end","data":{"turnId":"0"},"timestamp":"2026-12-24T15:32:26.526Z"}"#;
const ASK: &str = r#"{"type":"tool.execution_start","data":{"toolCallId":"call_be2d9c36","toolName":"ask_user","arguments":{"question":"Red or blue?"}},"timestamp":"2026-12-24T15:33:21.730Z"}"#;
const ERROR: &str = r#"{"type":"session.error","data":{"errorType":"rate_limit","message":"429 You have reached your limit (stub)","statusCode":429},"timestamp":"2026-12-24T15:32:53.389Z"}"#;
const SHUTDOWN: &str = r#"{"type":"session.shutdown","data":{"shutdownType":"routine"},"timestamp":"2026-12-24T15:32:54.699Z"}"#;
const RESUME: &str = r#"{"type":"session.resume","data":{"selectedModel":"gpt-4.1"},"timestamp":"2026-12-24T15:32:55.000Z"}"#;
const ABORT: &str =
    r#"{"type":"abort","data":{"reason":"user initiated"},"timestamp":"2026-12-24T15:33:25.000Z"}"#;
const IDLE: &str = r#"{"type":"assistant.idle","data":{},"timestamp":"2026-12-24T15:33:26.000Z"}"#;
const SESSION_IDLE: &str =
    r#"{"type":"session.idle","data":{},"timestamp":"2026-12-24T15:33:27.000Z"}"#;
const SUB_IDLE: &str =
    r#"{"type":"session.idle","data":{"agentId":"sub-1"},"timestamp":"2026-12-24T15:33:28.000Z"}"#;
const HOOK: &str =
    r#"{"type":"hook.end","data":{"success":true},"timestamp":"2026-12-24T15:33:30.000Z"}"#;

fn instant(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s).unwrap().to_utc()
}

fn ms(s: &str) -> i64 {
    instant(s).timestamp_millis()
}

struct Store {
    root: PathBuf,
}

impl Store {
    fn new(name: &str) -> Store {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("copilot_cli")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        fs::create_dir_all(&root).unwrap();
        Store { root }
    }

    fn dir(&self, sid: &str) -> PathBuf {
        self.root.join("session-state").join(sid)
    }

    /// A chat with a lock of `pid`, its events `lines`.
    fn chat(&self, sid: &str, pid: u32, lines: &[&str]) {
        let d = self.dir(sid);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join(format!("inuse.{pid}.lock")), format!("{pid}\n")).unwrap();
        fs::write(d.join("events.jsonl"), lines.join("\n") + "\n").unwrap();
        self.yaml(sid, "");
    }

    fn yaml(&self, sid: &str, extra: &str) {
        let y = format!("id: {sid}\ncwd: C:\\w\\web\nclient_name: github/cli\n{extra}");
        fs::write(self.dir(sid).join("workspace.yaml"), y).unwrap();
    }

    fn env(&self) -> Env {
        Env {
            fl: Flavour::Core,
            zone: Zone::Fixed(FixedOffset::east_opt(0).unwrap()),
            culture: Culture::invariant(),
            claude_home: PathBuf::new(),
            codex_home: PathBuf::new(),
            copilot_home: self.root.clone(),
            user_home: PathBuf::new(),
        }
    }
}

/// The processes `list` names, counting the listings.
fn seams(list: &[(u32, &str)], asked: Rc<Cell<u32>>) -> Seams {
    let list: Vec<Proc> = list
        .iter()
        .map(|&(pid, name)| Proc {
            pid,
            parent: 0,
            name: name.into(),
            created: None,
        })
        .collect();
    Seams {
        sender: std::sync::Arc::new(|_, _| Ok(())),
        procs: Box::new(move || {
            asked.set(asked.get() + 1);
            Some(list.clone())
        }),
        ..Seams::real()
    }
}

fn read_at(st: &mut CopilotState, store: &Store, s: &Seams, now: Instant) -> Vec<Row> {
    let env = store.env();
    refresh(st, &Pass::start(now, env.zone), s, &env);
    st.rows(&CiSet::new(), now, &env)
}

fn read(store: &Store) -> Vec<Row> {
    let s = seams(&[(PID, "copilot")], Rc::default());
    read_at(&mut CopilotState::default(), store, &s, instant(NOW))
}

/// The one row of a chat of these lines.
fn one(name: &str, lines: &[&str]) -> Row {
    let store = Store::new(name);
    store.chat(SID, PID, lines);
    let mut rows = read(&store);
    assert_eq!(rows.len(), 1);
    rows.remove(0)
}

/// A record with a subagent in it, the reader's fixture: `C:\w\shop`.
const WITH_SUB: &str = include_str!("../src/actions_feed/tests/copilot-sub.jsonl");

#[test]
fn a_subagents_prompt_is_not_the_chats() {
    let lines: Vec<&str> = WITH_SUB.lines().collect();
    // at the subagent's own prompt, and at the record's end
    for n in [5, lines.len()] {
        let row = one(&format!("sub-prompt-{n}"), &lines[..n]);
        assert_eq!(row["prompt"], "SCEN:sub please", "{n}");
        assert_eq!(row["title"], "SCEN:sub please", "{n}");
    }
    let theirs = lines
        .iter()
        .find(|l| l.contains("SCEN:child") && l.contains("user.message"))
        .unwrap();
    // nor the title, where the record's head has only theirs before ours
    assert_eq!(one("sub-first", &[theirs, USER])["title"], "RUN it");
    // nor where a long turn's tail holds theirs and not the chat's
    let big = json!({ "type": "tool.execution_complete", "timestamp": "2026-12-24T15:32:26.524Z",
        "data": { "toolCallId": "call_9195faf7", "result": "x".repeat(100_000) } })
    .to_string();
    let row = one("sub-long", &[USER, TURN, &big, theirs, TURN]);
    assert_eq!(row["prompt"], "RUN it");
}

#[test]
fn an_open_chat_is_listed_for_the_reader() {
    let lines: Vec<&str> = WITH_SUB.lines().collect();
    let store = Store::new("live");
    store.chat(SID, PID, &lines);
    let mut st = CopilotState::default();
    let s = seams(&[(PID, "copilot")], Rc::default());
    read_at(&mut st, &store, &s, instant(NOW));
    let live = st.live(store.env().zone);
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].dialect, Dialect::CopilotCli);
    assert_eq!(live[0].path, store.dir(SID).join("events.jsonl"));
    assert_eq!(live[0].cwd, "C:\\w\\web");
    // the process table says no start: the record's session.start stands
    assert_eq!(
        live[0].since,
        instant("2026-12-25T02:06:36.397Z").naive_utc()
    );
}

#[test]
fn the_state_comes_from_the_last_events() {
    let cases: [(&str, &[&str], &str, Value, &str); 19] = [
        (
            "esc",
            &[USER, TURN, WANTS, TOOL, ABORT],
            "idle",
            Value::Null,
            "15:33:25.000",
        ),
        (
            "esc-then-late-ends",
            &[USER, TURN, WANTS, TOOL, PERM, ABORT, TOOL_DONE, TURN_END],
            "idle",
            Value::Null,
            "15:33:25.000",
        ),
        (
            "idle-on-an-ask",
            &[USER, TURN, ASK, IDLE, TOOL_DONE],
            "idle",
            Value::Null,
            "15:33:26.000",
        ),
        (
            "session-idle",
            &[USER, TURN, WANTS, TOOL, SESSION_IDLE],
            "idle",
            Value::Null,
            "15:33:27.000",
        ),
        (
            "a-subagents-idle",
            &[USER, TURN, WANTS, TOOL, SUB_IDLE],
            "busy",
            Value::Null,
            "15:32:25.152",
        ),
        ("new", &[], "idle", Value::Null, ""),
        ("sent", &[USER], "busy", Value::Null, "15:32:25.000"),
        ("turn", &[USER, TURN], "busy", Value::Null, "15:32:25.100"),
        (
            "answered",
            &[USER, TURN, SAID, TURN_END, HOOK],
            "idle",
            Value::Null,
            "15:32:26.526",
        ),
        (
            "tool",
            &[USER, TURN, WANTS, TOOL],
            "busy",
            Value::Null,
            "15:32:25.152",
        ),
        (
            "perm",
            &[USER, TURN, WANTS, TOOL, PERM, HOOK],
            "waiting",
            json!("make a file"),
            "15:32:25.200",
        ),
        (
            "perm-done",
            &[USER, TURN, WANTS, TOOL, PERM, PERM_DONE],
            "busy",
            Value::Null,
            "15:32:26.522",
        ),
        (
            "between-turns",
            &[USER, TURN, WANTS, TOOL, TOOL_DONE, TURN_END],
            "busy",
            Value::Null,
            "15:32:26.526",
        ),
        (
            "wants-only",
            &[USER, TURN, WANTS, TURN_END],
            "busy",
            Value::Null,
            "15:32:26.526",
        ),
        (
            "then-answered",
            &[
                USER, TURN, WANTS, TOOL, TOOL_DONE, TURN_END, TURN, SAID, TURN_END,
            ],
            "idle",
            Value::Null,
            "15:32:26.526",
        ),
        (
            "ask",
            &[USER, TURN, ASK],
            "waiting",
            json!("asks you"),
            "15:33:21.730",
        ),
        (
            "error",
            &[USER, TURN, TURN_END, ERROR],
            "idle",
            Value::Null,
            "15:32:53.389",
        ),
        (
            "shutdown",
            &[USER, TURN, TOOL, SHUTDOWN],
            "idle",
            Value::Null,
            "15:32:54.699",
        ),
        (
            "resumed-after-a-kill",
            &[USER, TURN, TOOL, RESUME],
            "idle",
            Value::Null,
            "15:32:55.000",
        ),
    ];
    for (name, lines, status, detail, at) in cases {
        let r = one(name, lines);
        assert_eq!(r["status"], status, "{name}");
        assert_eq!(r["chat"], status, "{name}");
        assert_eq!(r["detail"], detail, "{name}");
        // with no event, the file's own time
        if !at.is_empty() {
            assert_eq!(r["since"], ms(&format!("2026-12-24T{at}Z")), "{name}");
        }
    }
}

#[test]
fn a_row_has_a_session_rows_fields() {
    let store = Store::new("fields");
    store.chat(SID, PID, &[USER, TURN]);
    let r = read(&store).remove(0);
    let keys: Vec<&str> = r.keys().map(String::as_str).collect();
    assert_eq!(
        keys.join(" "),
        "key kind provider status chat rank project title prompt promptKind detail since \
         sessionId pids cwd job order stateText where unread mode titled path stateWords"
    );
    assert_eq!(r["key"], format!("s:{SID}"));
    assert_eq!(r["provider"], "copilotcli");
    assert_eq!(r["where"], "terminal");
    assert_eq!(r["project"], "web");
    assert_eq!(r["cwd"], "C:\\w\\web");
    assert_eq!(r["pids"], json!([PID]));
    assert_eq!(r["prompt"], "RUN it");
    assert_eq!(r["rank"], 1);
    assert_eq!(
        r["path"],
        store
            .dir(SID)
            .join("events.jsonl")
            .to_string_lossy()
            .as_ref()
    );
}

/// A line wider than the first window, and a cut last line.
#[test]
fn the_tail_widens_to_the_turns_start() {
    let big = json!({ "type": "tool.execution_complete", "timestamp": "2026-12-24T15:32:26.524Z",
        "data": { "toolCallId": "call_9195faf7", "result": "x".repeat(100_000) } })
    .to_string();
    let r = one(
        "wide",
        &[
            USER,
            TURN,
            WANTS,
            TOOL,
            &big,
            TURN_END,
            "{\"type\":\"assist",
        ],
    );
    assert_eq!(r["status"], "busy");
    assert_eq!(r["prompt"], "RUN it");
}

/// A long turn's prompt is found behind its later turn_starts, and a newer
/// one that lands far back between two reads replaces the cached one.
#[test]
fn a_long_turns_row_has_its_own_prompt() {
    let big = json!({ "type": "tool.execution_complete", "timestamp": "2026-12-24T15:32:26.524Z",
        "data": { "toolCallId": "call_9195faf7", "result": "x".repeat(100_000) } })
    .to_string();
    let first = one("long-first", &[USER, TURN, &big, TURN]);
    assert_eq!(first["prompt"], "RUN it");

    let store = Store::new("long-between");
    let s = seams(&[(PID, "copilot")], Rc::default());
    let mut st = CopilotState::default();
    let at = |sec| instant(NOW) + TimeDelta::seconds(sec);
    let second = USER.replace("RUN it", "and again");
    store.chat(SID, PID, &[USER]);
    assert_eq!(read_at(&mut st, &store, &s, at(0))[0]["prompt"], "RUN it");
    store.chat(SID, PID, &[USER, TURN, &second, &big, TURN]);
    assert_eq!(
        read_at(&mut st, &store, &s, at(2))[0]["prompt"],
        "and again"
    );
    // the cached one stands while the window reaches the last read's end
    store.chat(SID, PID, &[USER, TURN, &second, &big, TURN, TURN]);
    assert_eq!(
        read_at(&mut st, &store, &s, at(4))[0]["prompt"],
        "and again"
    );
}

#[test]
fn a_dead_or_foreign_pid_holds_nothing() {
    let store = Store::new("stale");
    store.chat(SID, PID, &[USER]);
    let at = instant(NOW);
    for list in [&[][..], &[(PID, "explorer")][..], &[(1, "copilot")][..]] {
        let s = seams(list, Rc::default());
        assert!(read_at(&mut CopilotState::default(), &store, &s, at).is_empty());
    }
    let s = seams(&[(PID, "node")], Rc::default());
    assert_eq!(
        read_at(&mut CopilotState::default(), &store, &s, at).len(),
        1
    );
}

/// The processes are listed when the locks change or 10 s passed; the read
/// is every 2 s, and a moved file is read again.
#[test]
fn the_reads_keep_their_cadence() {
    let store = Store::new("cadence");
    store.chat(SID, PID, &[USER]);
    let asked = Rc::new(Cell::new(0));
    let s = seams(&[(PID, "copilot")], asked.clone());
    let mut st = CopilotState::default();
    let at = |sec| instant(NOW) + TimeDelta::seconds(sec);
    assert_eq!(read_at(&mut st, &store, &s, at(0))[0]["status"], "busy");
    store.chat(SID, PID, &[USER, TURN, SAID, TURN_END]);
    assert_eq!(read_at(&mut st, &store, &s, at(1))[0]["status"], "busy");
    assert_eq!(read_at(&mut st, &store, &s, at(2))[0]["status"], "idle");
    assert_eq!(asked.get(), 1);
    read_at(&mut st, &store, &s, at(12));
    assert_eq!(asked.get(), 2);
}

#[test]
fn no_store_lists_nothing() {
    let store = Store::new("none");
    let asked = Rc::new(Cell::new(0));
    let s = seams(&[(PID, "copilot")], asked.clone());
    let mut st = CopilotState::default();
    assert!(read_at(&mut st, &store, &s, instant(NOW)).is_empty());
    assert_eq!(asked.get(), 0);
    // a folder with no events.jsonl, and a dotted one, are no chats
    store.chat(".session-operation-locks", PID, &[USER]);
    store.chat(SID, PID, &[USER]);
    fs::remove_file(store.dir(SID).join("events.jsonl")).unwrap();
    assert!(read_at(&mut CopilotState::default(), &store, &s, instant(NOW)).is_empty());
}

#[test]
fn the_title_is_the_name_else_the_first_prompt() {
    let store = Store::new("title");
    let second = USER.replace("RUN it", "and again");
    store.chat(SID, PID, &[USER, &second]);
    assert_eq!(read(&store)[0]["title"], "RUN it");
    assert_eq!(read(&store)[0]["prompt"], "and again");
    for (yaml, want) in [
        ("name: Fix the tail\nuser_named: false\n", "Fix the tail"),
        ("name: \"a \\\"b\\\": c\"\n", "a \"b\": c"),
        ("name: 'it''s'\n", "it's"),
        ("name: |-\n  two lines\n", "RUN it"),
    ] {
        store.yaml(SID, yaml);
        assert_eq!(read(&store)[0]["title"], want, "{yaml}");
    }
    assert_eq!(one("untitled", &[])["title"], "(empty)");
}

/// VS Code's own Copilot Chat keeps its chats in the CLI's store.
#[test]
fn a_chat_of_vs_codes_agent_host_is_in_vs_code() {
    let store = Store::new("where");
    store.chat(SID, PID, &[USER]);
    assert_eq!(read(&store)[0]["where"], "terminal");
    let yaml = format!("id: {SID}\ncwd: C:\\w\\web\nclient_name: vscode-agent-host\n");
    fs::write(store.dir(SID).join("workspace.yaml"), yaml).unwrap();
    assert_eq!(read(&store)[0]["where"], "vscode");
}

fn placed_now(chats: Vec<Row>, mine: Vec<Row>) -> Vec<Row> {
    let env = Store {
        root: PathBuf::new(),
    }
    .env();
    placed(chats, mine, instant(NOW), &env)
}

#[test]
fn rows_go_by_rank_then_the_newer_since() {
    let row = |v: Value| -> Row { v.as_object().unwrap().clone() };
    let chat = |key: &str, rank: f64, since: i64| {
        row(json!({ "key": key, "kind": "session", "provider": "claude",
            "sessionId": key, "rank": rank, "since": since }))
    };
    let mine = |key: &str, rank: i64, since: i64| {
        row(
            json!({ "key": key, "kind": "session", "provider": "copilotcli",
            "sessionId": key, "rank": rank, "since": since }),
        )
    };
    // the chats' own order stands, whatever it is
    let chats = vec![
        chat("ask-old", 0.0, 10),
        chat("ask-new", 0.0, 30),
        chat("cut", 0.5, 5),
        chat("busy", 1.0, 20),
        chat("idle", 3.0, 20),
    ];
    let ours = vec![
        mine("i", 3, 40),
        mine("b-old", 1, 1),
        mine("w", 0, 20),
        mine("b-new", 1, 50),
        mine("w-old", 0, 5),
    ];
    let keys: Vec<String> = placed_now(chats, ours)
        .iter()
        .map(|r| r["key"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        keys.join(" "),
        "w-old ask-old w ask-new cut b-new busy b-old i idle"
    );
}

#[test]
fn a_running_jobs_chat_is_shown_once() {
    let row = |v: Value| -> Row { v.as_object().unwrap().clone() };
    let job = |sid: &str, status: &str| {
        row(
            json!({ "key": format!("j:{sid}"), "kind": "job", "provider": "copilotcli",
            "sessionId": sid, "status": status, "rank": 2 }),
        )
    };
    let tab = row(
        json!({ "key": "s:c", "kind": "session", "provider": "copilotcli",
        "sessionId": "c", "rank": 3, "tab": true }),
    );
    let mine = |sid: &str| {
        row(
            json!({ "key": format!("s:{sid}"), "kind": "session", "provider": "copilotcli",
            "sessionId": sid, "rank": 1 }),
        )
    };
    let out = placed_now(
        vec![job("a", "running"), job("b", "queued"), tab],
        vec![mine("a"), mine("b"), mine("c")],
    );
    let keys: Vec<&str> = out.iter().map(|r| r["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["s:b", "s:c", "j:a"]);
    assert!(out[1].get("tab").is_none());
}

/// One row for a chat with a job that is not running, as for Claude.
#[test]
fn a_waiting_jobs_badge_rides_on_the_chats_row() {
    let row = |v: Value| -> Row { v.as_object().unwrap().clone() };
    let job = |sid: &str, seq: i64, status: &str, rank: i64| {
        row(
            json!({ "key": format!("j:{seq}"), "kind": "job", "provider": "copilotcli",
            "sessionId": sid, "status": status, "rank": rank,
            "job": { "seq": seq, "state": status, "eta": null, "wait": null } }),
        )
    };
    let mine = |sid: &str| {
        row(
            json!({ "key": format!("s:{sid}"), "kind": "session", "provider": "copilotcli",
            "sessionId": sid, "status": "idle", "chat": "idle", "rank": 3, "job": null }),
        )
    };
    // rows()' order: needs-input first, queued last
    let out = placed_now(
        vec![
            job("a", 2, "needs-input", 0),
            job("a", 3, "queued", 4),
            job("b", 4, "queued", 4),
        ],
        vec![mine("a"), mine("b")],
    );
    let keys: Vec<&str> = out.iter().map(|r| r["key"].as_str().unwrap()).collect();
    assert_eq!(keys, ["s:a", "s:b"]);
    assert_eq!(out[0]["job"]["seq"], 2);
    assert_eq!(out[0]["rank"], 0);
    assert_eq!(out[0]["status"], "needs-input");
    assert_eq!(out[0]["stateWords"], "#2 needs you");
    assert_eq!(out[1]["job"]["seq"], 4);
    assert_eq!(out[1]["rank"], 3);
    assert_eq!(out[1]["status"], "idle");
    assert!(out[1]["stateWords"].as_str().unwrap().contains("#4 queued"));
}

#[test]
fn unread_gets_an_entry_a_pid() {
    let store = Store::new("entries");
    store.chat(SID, PID, &[USER]);
    let s = seams(&[(PID, "copilot")], Rc::default());
    let mut st = CopilotState::default();
    read_at(&mut st, &store, &s, instant(NOW));
    let e = st.entries();
    assert_eq!(e.len(), 1);
    assert_eq!(
        (e[0].pid, e[0].session_id.as_str(), e[0].status.as_str()),
        (PID as i32, SID, "busy")
    );
}
