//! The hover card of a Codex or Antigravity row (src/card/cli.rs). The lines
//! have the shapes of real files of 2026-12: Codex 0.178 and 0.179 rollouts,
//! agy's and the sidebar's transcript.jsonl. A message sent mid-turn had no
//! real sample to copy: it is a user line among the turn's own.

use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::card::source::SourceIn;
use chatq_overlay_collect::card::{self, Ask, CardEnv};
use chrono::FixedOffset;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("card-cli")
        .join(name);
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// The card of a job's own row, and of the row its watch tab leaves.
fn cards(name: &str, provider: &str, lines: &[Value], more: usize) -> [Value; 2] {
    let d = dir(name);
    let file = d.join("t.jsonl");
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    fs::write(&file, text).unwrap();
    let queue = d.join("queue");
    fs::create_dir_all(&queue).unwrap();
    let job = json!({"id": "w1", "provider": provider, "state": "running",
        "sessionId": "1", "path": file.to_string_lossy()});
    fs::write(queue.join("w1.json"), job.to_string()).unwrap();
    let env = CardEnv {
        fl: Flavour::Core,
        zone: Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
        claude_home: d,
        queue_dir: queue,
    };
    let ask = |row: Value, job: Option<Value>| {
        let ask = Ask {
            key: "k".into(),
            row: Some(row),
            inp: SourceIn { text: None, job },
            more,
        };
        card::answer_at(&ask, &env, None, Some(1_798_000_000_000)).unwrap()
    };
    [
        ask(
            json!({"key": "j:w1", "kind": "job", "provider": provider, "status": "running",
                "project": "p", "title": "T", "sessionId": "1", "cwd": "C:/p"}),
            Some(job),
        ),
        ask(
            json!({"key": "s:1", "kind": "session", "provider": provider, "status": "idle",
                "project": "p", "title": "T", "sessionId": "1", "cwd": "C:/p", "watchJob": "w1"}),
            None,
        ),
    ]
}

fn stream(m: &Value) -> Vec<String> {
    m["Turns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| match t["Who"].as_str().unwrap() {
            "CALL" => format!(
                "CALL {} {}",
                t["Tool"].as_str().unwrap(),
                t["What"].as_str().unwrap()
            ),
            w => format!("{w} {}", t["Text"].as_str().unwrap()),
        })
        .collect()
}

fn item(sec: usize, payload: Value) -> Value {
    json!({"timestamp": format!("2026-12-20T18:{:02}:{:02}.000Z", sec / 60, sec % 60),
        "ordinal": sec, "type": "response_item", "payload": payload})
}

fn event(sec: usize, payload: Value) -> Value {
    json!({"timestamp": format!("2026-12-20T18:{:02}:{:02}.000Z", sec / 60, sec % 60),
        "ordinal": sec, "type": "event_msg", "payload": payload})
}

fn msg(sec: usize, role: &str, text: &str) -> Value {
    let kind = if role == "assistant" {
        "output_text"
    } else {
        "input_text"
    };
    item(
        sec,
        json!({"type": "message", "id": "m", "role": role, "content": [{"type": kind, "text": text}]}),
    )
}

fn codex() -> Vec<Value> {
    vec![
        json!({"timestamp": "2026-12-20T18:00:00.000Z", "ordinal": 0, "type": "session_meta",
            "payload": {"cwd": "C:\\p"}}),
        msg(1, "developer", "rules"),
        msg(
            2,
            "user",
            "<environment_context>\n  <cwd>C:\\p</cwd>\n</environment_context>",
        ),
        msg(3, "user", "fix the build"),
        event(
            3,
            json!({"type": "item_completed", "item": {"type": "UserMessage",
            "content": [{"type": "text", "text": "fix the build"}]}}),
        ),
        msg(4, "assistant", "Looking."),
        item(
            5,
            json!({"type": "custom_tool_call", "id": "c", "call_id": "a", "name": "exec",
            "input": "ls -la\nmore"}),
        ),
        item(
            6,
            json!({"type": "custom_tool_call_output", "id": "o", "call_id": "a", "output": "x"}),
        ),
        msg(7, "user", "only the tests"),
        item(
            8,
            json!({"type": "function_call", "call_id": "b", "name": "shell",
            "arguments": "{\"workdir\":\"C:/p\",\"command\":[\"cargo\",\"test\"]}"}),
        ),
    ]
}

#[test]
fn a_codex_card_has_the_talk_and_the_message_sent_mid_turn() {
    let mut lines = codex();
    lines.push(item(
        9,
        json!({"type": "function_call_output", "call_id": "b", "output": "ok"}),
    ));
    lines.push(msg(10, "assistant", "Done."));
    for m in cards("codex", "codex", &lines, 0) {
        assert_eq!(
            stream(&m),
            [
                "YOU fix the build",
                "CLAUDE Looking.",
                "CALL exec ls -la",
                "YOU only the tests",
                "CALL shell cargo test",
                "CLAUDE Done.",
            ]
        );
        assert_eq!(m["Older"], json!({"Asked": 0, "Start": true}));
    }
}

#[test]
fn a_codex_call_with_no_result_yet_is_the_one_at_work() {
    let [job, _] = cards("codex-open", "codex", &codex(), 0);
    assert_eq!(
        (&job["Tool"], &job["What"]),
        (&json!("shell"), &json!("cargo test"))
    );
    let mut lines = codex();
    lines.push(item(
        9,
        json!({"type": "function_call_output", "call_id": "b", "output": "ok"}),
    ));
    let [job, _] = cards("codex-shut", "codex", &lines, 0);
    assert_eq!(job["Tool"], Value::Null);
}

#[test]
fn a_codex_card_pages_back_to_the_start() {
    let lines: Vec<Value> = (0..40)
        .flat_map(|i| {
            [
                msg(i * 2, "user", &format!("p{i}")),
                msg(i * 2 + 1, "assistant", &format!("a{i}")),
            ]
        })
        .collect();
    let [_, near] = cards("codex-near", "codex", &lines, 0);
    assert_eq!(near["Older"]["Start"], false);
    let [_, all] = cards("codex-all", "codex", &lines, 9);
    assert_eq!(all["Older"]["Start"], true);
    let want: Vec<String> = (0..40)
        .flat_map(|i| [format!("YOU p{i}"), format!("CLAUDE a{i}")])
        .collect();
    assert_eq!(stream(&all), want);
}

fn agy() -> Vec<Value> {
    let step = |i: usize, kind: &str, more: Value| {
        let mut v = json!({"step_index": i, "source": "MODEL", "type": kind, "status": "DONE",
            "created_at": format!("2026-12-17T08:20:{i:02}Z")});
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    };
    let you = |s: &str| json!({"content": format!("<USER_REQUEST>\n{s}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is: x.\n</ADDITIONAL_METADATA>")});
    vec![
        step(0, "USER_INPUT", you("write probe.txt")),
        step(
            1,
            "SYSTEM_MESSAGE",
            json!({"content": "not actually sent by the user"}),
        ),
        step(
            2,
            "PLANNER_RESPONSE",
            json!({"content": "Writing.", "tool_calls": [{"name": "write_file",
            "args": {"Content": "\"hi\"", "Path": "\"C:\\\\p\\\\probe.txt\""}}]}),
        ),
        step(3, "GENERIC", json!({"content": "Created file."})),
        step(4, "USER_INPUT", you("and a second one")),
        step(
            5,
            "PLANNER_RESPONSE",
            json!({"tool_calls": [{"name": "run_command",
            "args": {"CommandLine": "\"dir\""}}]}),
        ),
    ]
}

#[test]
fn an_antigravity_card_has_the_talk_and_the_message_sent_mid_turn() {
    let mut lines = agy();
    let [job, _] = cards("agy-open", "antigravity", &lines, 0);
    assert_eq!(
        (&job["Tool"], &job["What"]),
        (&json!("run_command"), &json!("dir"))
    );
    lines.push(
        json!({"step_index": 6, "source": "MODEL", "type": "GENERIC", "status": "ERROR",
        "created_at": "2026-12-17T08:20:06Z"}),
    );
    let [job, _] = cards("agy-shut", "antigravity", &lines, 0);
    assert_eq!(job["Tool"], Value::Null);
    lines.push(
        json!({"step_index": 7, "source": "MODEL", "type": "PLANNER_RESPONSE",
        "status": "DONE", "created_at": "2026-12-17T08:20:07Z", "content": "Both done."}),
    );
    for m in cards("agy", "antigravity", &lines, 0) {
        assert_eq!(
            stream(&m),
            [
                "YOU write probe.txt",
                "CLAUDE Writing.",
                "CALL write_file C:\\p\\probe.txt",
                "YOU and a second one",
                "CALL run_command dir",
                "CLAUDE Both done.",
            ]
        );
    }
}

/// An open chat's row has no job: its own `path` is the file read.
#[test]
fn an_open_chats_row_names_the_file_its_card_reads() {
    let copilot = vec![
        json!({"type": "user.message", "data": {"content": "go"},
            "timestamp": "2026-12-20T18:00:01.000Z"}),
        json!({"type": "assistant.message", "data": {"content": "Gone."},
            "timestamp": "2026-12-20T18:00:02.000Z"}),
    ];
    for (provider, lines, first) in [
        ("codex", codex(), "YOU fix the build"),
        ("antigravity", agy(), "YOU write probe.txt"),
        ("copilotcli", copilot, "YOU go"),
    ] {
        let d = dir(&format!("live-{provider}"));
        let file = d.join("t.jsonl");
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        fs::write(&file, text).unwrap();
        let env = CardEnv {
            fl: Flavour::Core,
            zone: Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
            queue_dir: d.join("queue"),
            claude_home: d,
        };
        let ask = Ask {
            key: "s:1".into(),
            row: Some(
                json!({"key": "s:1", "kind": "session", "provider": provider,
                "status": "busy", "project": "p", "title": "T", "sessionId": "1",
                "cwd": "C:/p", "path": file.to_string_lossy()}),
            ),
            inp: SourceIn {
                text: None,
                job: None,
            },
            more: 0,
        };
        let m = card::answer_at(&ask, &env, None, Some(1_798_000_000_000)).unwrap();
        assert_eq!(stream(&m)[0], first, "{provider}");
    }
}

#[test]
fn a_claude_row_never_takes_a_watch_jobs_file() {
    let [_, m] = cards("claude", "claude", &codex(), 0);
    assert!(m.get("Older").is_none());
}

#[test]
fn an_older_reply_stays_before_two_messages_not_answered_yet() {
    let lines = [
        msg(1, "user", "first"),
        msg(2, "assistant", "Done first."),
        msg(3, "user", "second"),
        msg(4, "user", "and this"),
    ];
    for m in cards("codex-wait", "codex", &lines, 0) {
        assert_eq!(
            stream(&m)[..3],
            ["YOU first", "CLAUDE Done first.", "YOU second"]
        );
        assert_eq!(stream(&m)[3], "YOU and this");
    }
}
