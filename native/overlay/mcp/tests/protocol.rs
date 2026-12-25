// The protocol through the built exe: what a client
// sends on stdin and reads on stdout, and the root the exe finds.
// CARGO_BIN_EXE_chatq-mcp is the exe cargo built for this run.

mod common;

use common::*;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_chatq-mcp");
const VERSION: &str = env!("CARGO_PKG_VERSION");

struct Run {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: String,
}

impl Run {
    /// stdout's lines, each read as JSON: one message to a line.
    fn lines(&self) -> Vec<Value> {
        assert!(
            !self.stdout.starts_with(b"\xEF\xBB\xBF"),
            "stdout has no byte-order mark"
        );
        let text = std::str::from_utf8(&self.stdout).expect("stdout is UTF-8");
        assert!(
            text.is_empty() || text.ends_with('\n'),
            "every message ends its line"
        );
        text.lines()
            .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("not JSON ({e}): {l}")))
            .collect()
    }
}

/// Runs the exe with `args` and `env`, feeds it `input` and closes its stdin.
fn run(args: &[&str], env: &[(&str, &str)], input: &[u8]) -> Run {
    let mut cmd = Command::new(EXE);
    cmd.args(args)
        .env_remove("CHAT_MANAGER_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("the exe starts");
    let mut stdin = child.stdin.take().unwrap();
    // a closed pipe at the far end is the exe having ended: the answers say
    let _ = stdin.write_all(input);
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    Run {
        code: out.status.code(),
        stdout: out.stdout,
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn lines(msgs: &[Value]) -> Vec<u8> {
    msgs.iter()
        .flat_map(|m| format!("{m}\n").into_bytes())
        .collect()
}

fn req(id: Value, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

fn call(id: i64, tool: &str, args: Value) -> Value {
    req(
        json!(id),
        "tools/call",
        json!({ "name": tool, "arguments": args }),
    )
}

/// A root with a board and a queue, for the runs that need one.
fn root(case_name: &str) -> Fixture {
    let f = case(case_name);
    // the exe reads the real clock, so the snapshot is made by it too
    let clock = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    let mut doc = overlay_doc(
        std::process::id(),
        0,
        vec![session_row("A chat", "a prompt")],
    );
    doc["at"] = json!(clock - 1_000);
    f.write_json("overlay.json", &doc);
    f
}

#[test]
fn version_says_its_version_and_exits_0() {
    let r = run(&["--version"], &[], b"");
    assert_eq!(r.code, Some(0));
    assert_eq!(
        String::from_utf8(r.stdout).unwrap(),
        format!("chatq-mcp {VERSION}\n")
    );
}

#[test]
fn initialize_echoes_each_listed_version_and_answers_another_with_the_newest_it_knows() {
    let f = root("init");
    for v in ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"] {
        let r = run(
            &["--root", &f.root_str()],
            &[],
            &lines(&[req(json!(1), "initialize", json!({ "protocolVersion": v }))]),
        );
        let m = &r.lines()[0];
        assert_eq!(m["result"]["protocolVersion"], v);
    }
    for params in [
        json!({ "protocolVersion": "1999-01-01" }),
        json!({}),
        json!({ "protocolVersion": 5 }),
    ] {
        let r = run(
            &["--root", &f.root_str()],
            &[],
            &lines(&[req(json!(1), "initialize", params)]),
        );
        assert_eq!(r.lines()[0]["result"]["protocolVersion"], "2025-06-18");
    }
    let r = run(
        &["--root", &f.root_str()],
        &[],
        &lines(&[req(
            json!(1),
            "initialize",
            json!({ "protocolVersion": "2025-06-18" }),
        )]),
    );
    let m = &r.lines()[0];
    assert_eq!(m["jsonrpc"], "2.0");
    assert_eq!(m["result"]["capabilities"], json!({ "tools": {} }));
    assert_eq!(
        m["result"]["serverInfo"],
        json!({ "name": "chatq", "version": VERSION })
    );
    let hint = m["result"]["instructions"].as_str().unwrap();
    assert!(hint.contains("change nothing"), "{hint}");
}

#[test]
fn ping_list_and_a_call_answer_in_order_and_notifications_not_at_all() {
    let f = root("basic");
    let input = lines(&[
        req(
            json!(1),
            "initialize",
            json!({ "protocolVersion": "2025-06-18" }),
        ),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 9 } }),
        // a notification with an id is still no question
        json!({ "jsonrpc": "2.0", "id": 77, "method": "notifications/whatever" }),
        req(json!(2), "ping", json!({})),
        req(json!(3), "tools/list", json!({})),
        call(4, "chat_board", json!({})),
        call(5, "find_chats", json!({ "query": "x", "limit": 0 })),
    ]);
    let r = run(&["--root", &f.root_str()], &[], &input);
    assert_eq!(r.code, Some(0));
    let m = r.lines();
    let got: Vec<&Value> = m.iter().map(|x| &x["id"]).collect();
    assert_eq!(got, [&json!(1), &json!(2), &json!(3), &json!(4), &json!(5)]);
    assert_eq!(m[1]["result"], json!({}));
    let tools = m[2]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 5);
    assert_eq!(tools[0]["name"], "chat_board");
    assert_eq!(tools[0]["annotations"]["readOnlyHint"], true);
    // a call: one text block of compact JSON
    let c = &m[3]["result"];
    assert_eq!(c["isError"], false);
    assert_eq!(c["content"].as_array().unwrap().len(), 1);
    assert_eq!(c["content"][0]["type"], "text");
    let text = c["content"][0]["text"].as_str().unwrap();
    assert!(!text.contains('\n'));
    let board: Value = serde_json::from_str(text).unwrap();
    assert_eq!(board["snapshot"]["overlayRunning"], true);
    assert_eq!(board["chats"][0]["title"], "A chat");
    // a bad argument is a result with isError, not a JSON-RPC error
    assert_eq!(m[4]["result"]["isError"], true);
    assert!(
        m[4]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("limit must be an integer")
    );
    assert!(m[4].get("error").is_none());
}

#[test]
fn an_unknown_tool_is_32602_and_an_unknown_method_with_an_id_is_32601() {
    let f = root("unknown");
    let input = lines(&[
        call(1, "delete_chat", json!({})),
        req(json!(2), "resources/list", json!({})),
        // no id: no question, no answer
        json!({ "jsonrpc": "2.0", "method": "resources/list" }),
        req(json!(3), "tools/call", json!({})),
        req(json!(4), "ping", json!({})),
    ]);
    let r = run(&["--root", &f.root_str()], &[], &input);
    let m = r.lines();
    assert_eq!(m.len(), 4);
    assert_eq!(
        m[0]["error"],
        json!({ "code": -32602, "message": "no tool delete_chat" })
    );
    assert_eq!(
        m[1]["error"],
        json!({ "code": -32601, "message": "Method not found" })
    );
    assert_eq!(m[2]["error"]["code"], -32602);
    assert_eq!(m[3]["result"], json!({}), "the server goes on");
}

#[test]
fn a_line_that_is_not_json_is_32700_with_a_null_id_and_the_server_goes_on() {
    let f = root("garbage");
    let mut input = b"this is not json\n".to_vec();
    input.extend(b"{\"jsonrpc\":\"2.0\",\"id\":\n"); // cut off
    input.extend(b"\xff\xfe\xfd\n"); // not UTF-8
    input.extend(b"\n   \n"); // blank lines are nothing
    input.extend(b"[1,2]\n");
    input.extend(lines(&[req(json!(1), "ping", json!({}))]));
    let r = run(&["--root", &f.root_str()], &[], &input);
    assert_eq!(r.code, Some(0));
    let m = r.lines();
    assert_eq!(m.len(), 5);
    for x in &m[..3] {
        assert_eq!(x["error"]["code"], -32700);
        assert_eq!(x["id"], Value::Null);
    }
    assert_eq!(
        m[3]["error"]["code"], -32600,
        "valid JSON that is no request"
    );
    assert_eq!(m[4]["result"], json!({}));
}

#[test]
fn a_byte_order_mark_before_the_first_line_is_stepped_over() {
    let f = root("bom");
    let mut input = b"\xEF\xBB\xBF".to_vec();
    input.extend(lines(&[req(json!(1), "ping", json!({}))]));
    let r = run(&["--root", &f.root_str()], &[], &input);
    let m = r.lines();
    assert_eq!(m.len(), 1);
    assert_eq!(m[0]["result"], json!({}));
}

#[test]
fn the_id_comes_back_as_it_came() {
    let f = root("ids");
    let input = lines(&[
        req(json!("abc-1"), "ping", json!({})),
        req(json!(0), "ping", json!({})),
        req(json!(12345678901i64), "ping", json!({})),
        req(json!(1.5), "ping", json!({})),
        // a name that is no id: no way to answer it
        req(json!({ "a": 1 }), "ping", json!({})),
    ]);
    let r = run(&["--root", &f.root_str()], &[], &input);
    let m = r.lines();
    assert_eq!(m[0]["id"], "abc-1");
    assert_eq!(m[1]["id"], 0);
    assert_eq!(m[2]["id"], 12345678901i64);
    assert_eq!(m[3]["id"], 1.5);
    assert_eq!(m[4]["error"]["code"], -32600);
    assert_eq!(m[4]["id"], Value::Null);
}

#[test]
fn stdin_closed_is_a_clean_exit() {
    let f = root("eof");
    let r = run(&["--root", &f.root_str()], &[], b"");
    assert_eq!(r.code, Some(0));
    assert!(r.stdout.is_empty());
    // a last line with no newline is still a line
    let r = run(
        &["--root", &f.root_str()],
        &[],
        req(json!(1), "ping", json!({})).to_string().as_bytes(),
    );
    assert_eq!(r.code, Some(0));
    assert_eq!(r.lines().len(), 1);
}

// ---------------------------------------------------------------- the root

/// The overlay version a root's board says: told apart per root.
fn board_version(r: &Run) -> String {
    let m = r.lines();
    let text = m[0]["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string();
    let a: Value = serde_json::from_str(&text).unwrap();
    a["snapshot"]["version"].as_str().unwrap().to_string()
}

fn named_root(case_name: &str, version: &str) -> Fixture {
    let f = case(case_name);
    let mut doc = overlay_doc(std::process::id(), 1_000, vec![]);
    doc["version"] = json!(version);
    f.write_json("overlay.json", &doc);
    f
}

#[test]
fn the_root_is_the_flag_then_the_variable_then_the_profile() {
    let by_flag = named_root("root-flag", "flag");
    let by_var = named_root("root-var", "var");
    let profile = case("root-profile");
    let home = profile.root.join("home");
    let tools = home.join("Tools").join("Chat-Session-Agent-Mk5");
    std::fs::create_dir_all(tools.join("data")).unwrap();
    let mut doc = overlay_doc(std::process::id(), 1_000, vec![]);
    doc["version"] = json!("profile");
    std::fs::write(tools.join("data").join("overlay.json"), doc.to_string()).unwrap();
    let home_s = home.to_string_lossy().into_owned();
    let var_s = by_var.root_str();
    let env = [
        ("CHAT_MANAGER_DIR", var_s.as_str()),
        ("USERPROFILE", home_s.as_str()),
        ("HOME", home_s.as_str()),
    ];
    let input = lines(&[call(1, "chat_board", json!({}))]);

    let r = run(&["--root", &by_flag.root_str()], &env, &input);
    assert_eq!(board_version(&r), "flag");
    let r = run(&[&format!("--root={}", by_flag.root_str())], &env, &input);
    assert_eq!(board_version(&r), "flag", "the = form");
    let r = run(&[], &env, &input);
    assert_eq!(board_version(&r), "var");
    let r = run(&["--root", ""], &env, &input);
    assert_eq!(board_version(&r), "var", "an empty flag is none");
    let r = run(&["--root"], &env, &input);
    assert_eq!(board_version(&r), "var", "a flag with no value is none");
    let r = run(
        &[],
        &[("USERPROFILE", home_s.as_str()), ("HOME", home_s.as_str())],
        &input,
    );
    assert_eq!(board_version(&r), "profile");
    let r = run(
        &[],
        &[
            ("CHAT_MANAGER_DIR", ""),
            ("USERPROFILE", home_s.as_str()),
            ("HOME", home_s.as_str()),
        ],
        &input,
    );
    assert_eq!(board_version(&r), "profile", "an empty variable is none");
}

#[test]
fn a_missing_root_still_lists_the_tools_and_every_call_says_to_install() {
    let f = empty_case("root-missing");
    let input = lines(&[
        req(
            json!(1),
            "initialize",
            json!({ "protocolVersion": "2025-06-18" }),
        ),
        req(json!(2), "tools/list", json!({})),
        call(3, "chat_board", json!({})),
        call(4, "job_log", json!({ "job": "1" })),
    ]);
    let r = run(&["--root", &f.root_str()], &[], &input);
    assert_eq!(r.code, Some(0));
    let m = r.lines();
    assert!(m[0].get("result").is_some());
    assert_eq!(m[1]["result"]["tools"].as_array().unwrap().len(), 5);
    for x in &m[2..] {
        assert_eq!(x["result"]["isError"], true);
        let t = x["result"]["content"][0]["text"].as_str().unwrap();
        assert!(t.starts_with("chatq was not found at "), "{t}");
        assert!(t.contains(&f.root_str()));
        assert!(
            t.ends_with("or set the chatq folder in this extension's settings."),
            "{t}"
        );
    }
    assert!(
        r.stderr.contains(VERSION),
        "stderr says what it serves: {}",
        r.stderr
    );
}

#[test]
fn the_server_writes_no_file() {
    let f = root("no-writes");
    f.write_json(
        "queue/j.json",
        &json!({ "id": "j", "seq": 1, "state": "queued" }),
    );
    f.write(
        "chat-index.csv",
        index_csv(&[Chat::new("claude", "a", "T", "")]),
    );
    let before = tree(&f.root);
    let input = lines(&[
        call(1, "chat_board", json!({})),
        call(2, "usage", json!({})),
        call(3, "find_chats", json!({ "query": "t" })),
        call(4, "queue_list", json!({ "all": true })),
        call(5, "job_log", json!({ "job": "j" })),
    ]);
    let r = run(&["--root", &f.root_str()], &[], &input);
    assert_eq!(r.lines().len(), 5);
    assert_eq!(tree(&f.root), before);
}

/// Every file under `dir` with its size and write time.
fn tree(dir: &std::path::Path) -> Vec<(String, u64, std::time::SystemTime)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let m = e.metadata().unwrap();
            if m.is_dir() {
                stack.push(e.path());
            } else {
                out.push((path_of(&e.path()), m.len(), m.modified().unwrap()));
            }
        }
    }
    out.sort();
    out
}
