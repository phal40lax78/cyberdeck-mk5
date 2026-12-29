//! `chatqd permit` as a process, the way claude starts a stdio MCP server:
//! piped stdio, JSON lines on stdin (native/SPEC.md 5.5.2, 5.5.8). Throwaway roots
//! under native/target/test-data (never %TEMP%). Calls the rule engine denies
//! at once need no phone, so every case here ends by closing stdin.
#![cfg(any(windows, target_os = "macos"))]

use chatq_core::paths::Paths;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// CHATQD_TEST_BIN, when set at build time, runs these tests against another
/// build of the watcher: the one Windows exe under the name chatqd.exe.
const BIN: &str = match option_env!("CHATQD_TEST_BIN") {
    Some(b) => b,
    None => env!("CARGO_BIN_EXE_chatqd"),
};

/// No console window for a child on Windows.
fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    cmd
}

fn root(name: &str, config: &Value) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("target")
        .join("test-data")
        .join(format!("chatqd-permit-it-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let paths = Paths::new(&dir.to_string_lossy());
    fs::create_dir_all(paths.config().parent().unwrap()).unwrap();
    fs::write(paths.config(), config.to_string()).unwrap();
    dir
}

/// The bridge started on `root`, `lines` written to it, stdin closed:
/// (exit code, the lines it answered, stderr, permit.log).
fn bridge(root: &Path, lines: &[String], thin_env: bool) -> (i32, Vec<String>, String, String) {
    bridge_with(root, lines, thin_env, &[])
}

/// [bridge] with more arguments after `--run r1`.
fn bridge_with(
    root: &Path,
    lines: &[String],
    thin_env: bool,
    more: &[&str],
) -> (i32, Vec<String>, String, String) {
    let mut cmd = Command::new(BIN);
    cmd.args(["permit", "--root"])
        .arg(root)
        .args(["--job", "j1", "--run", "r1"])
        .args(more)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    quiet(&mut cmd);
    if thin_env {
        // what claude hands a server: not even USERPROFILE or COMPUTERNAME
        cmd.env_clear();
        if let Some(sr) = std::env::var_os("SystemRoot") {
            cmd.env("SystemRoot", sr);
        }
    }
    let mut child = cmd.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for l in lines {
        stdin.write_all(format!("{l}\n").as_bytes()).unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let log = fs::read_to_string(
        Paths::new(&root.to_string_lossy())
            .log_dir()
            .join("permit.log"),
    )
    .unwrap_or_default();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(String::from)
            .collect(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        log,
    )
}

fn call(id: u32, tool: &str, input: &Value) -> String {
    json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {"name": "decide", "arguments": {"tool_name": tool, "input": input, "tool_use_id": format!("toolu_{id}")}}
    })
    .to_string()
}

fn verdict_message(line: &str) -> String {
    let v: Value = serde_json::from_str(line).unwrap();
    let text = v["result"]["content"][0]["text"].as_str().unwrap();
    let d: Value = serde_json::from_str(text).unwrap();
    assert_eq!(d["behavior"], "deny", "{line}");
    d["message"].as_str().unwrap().to_string()
}

#[test]
fn it_answers_the_handshake_and_ignores_what_is_not_json() {
    let r = root("hello", &json!({}));
    let (code, out, err, log) = bridge(
        &r,
        &[
            "\u{feff}{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-03-26\"}}".into(),
            String::new(),
            "not json".into(),
            "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}".into(),
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}".into(),
            "{\"jsonrpc\":\"2.0\",\"id\":\"p\",\"method\":\"PING\"}".into(),
        ],
        false,
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(err, "");
    assert_eq!(out.len(), 3, "{out:?}");
    assert!(out[0].starts_with(
        "{\"jsonrpc\":\"2.0\",\"id\":0,\"result\":{\"protocolVersion\":\"2025-03-26\""
    ));
    assert!(out[1].contains("\"name\":\"decide\""));
    assert_eq!(out[2], "{\"jsonrpc\":\"2.0\",\"id\":\"p\",\"result\":{}}");
    assert!(log.contains("] bridge: up for job j1 run r1 in "), "{log}");
    assert!(
        log.contains("] bridge: a line that is not JSON - ignored"),
        "{log}"
    );
    assert!(
        log.contains("] bridge: stdin closed - leaving (0 still waiting)"),
        "{log}"
    );
}

#[test]
fn a_fault_in_one_call_denies_it_and_the_loop_goes_on() {
    // a tool pattern PowerShell's -like throws on
    let r = root("fault", &json!({"permit": {"tools": ["Ba["]}}));
    let (code, out, _, log) = bridge(
        &r,
        &[
            call(5, "Bash", &json!({"command": "ls"})),
            "{\"jsonrpc\":\"2.0\",\"id\":6,\"method\":\"ping\"}".into(),
        ],
        false,
    );
    assert_eq!(code, 0);
    assert_eq!(out.len(), 2, "{out:?}");
    assert_eq!(
        verdict_message(&out[0]),
        "chatq's permission bridge failed - denied"
    );
    assert_eq!(out[1], "{\"jsonrpc\":\"2.0\",\"id\":6,\"result\":{}}");
    assert!(log.contains("] bridge: the call failed - "), "{log}");
}

#[test]
fn eof_with_a_request_waiting_leaves_it_asked_and_exits_0() {
    let r = root("eof", &json!({}));
    let (code, out, _, log) = bridge(&r, &[call(7, "Bash", &json!({"command": "ls"}))], false);
    assert_eq!(code, 0);
    assert!(out.is_empty(), "{out:?}");
    assert!(
        log.contains("] bridge: stdin closed - leaving (1 still waiting)"),
        "{log}"
    );
    let dir = Paths::new(&r.to_string_lossy()).permit_dir().join("j1");
    let reqs: Vec<_> = fs::read_dir(dir).unwrap().flatten().collect();
    assert_eq!(reqs.len(), 1);
    let o: Value = serde_json::from_str(&fs::read_to_string(reqs[0].path()).unwrap()).unwrap();
    assert_eq!(
        (o["tool"].as_str(), o["run"].as_str()),
        (Some("Bash"), Some("r1"))
    );
    assert_eq!(o["toolUseId"], "toolu_7");
}

#[cfg(windows)]
#[test]
fn a_stripped_env_still_guards_the_data_folder() {
    let r = root("thin", &json!({}));
    let machine = std::env::var("COMPUTERNAME").unwrap();
    let data = r
        .join("data")
        .join("config.json")
        .to_string_lossy()
        .into_owned();
    // the data folder as another machine's share names it: only the OS knows
    // this machine's name when the env holds none
    let (drive, rest) = data.split_at(2);
    let unc = format!("\\\\{machine}\\{}${rest}", &drive[..1]);
    let (code, out, _, _) = bridge(
        &r,
        &[
            call(1, "Edit", &json!({"file_path": unc})),
            call(2, "Bash", &json!({"command": format!("type \"{unc}\"")})),
        ],
        true,
    );
    assert_eq!(code, 0);
    assert_eq!(out.len(), 2, "{out:?}");
    assert!(
        verdict_message(&out[0])
            .starts_with("chatq never lets the phone approve an edit of chatq's own files")
    );
    assert!(verdict_message(&out[1]).starts_with(
        "chatq never lets the phone approve a command that names chatq's data folder"
    ));
}

/// A Mac's forms of the data folder, the server's env empty: a full path, one
/// that steps over a name with a colon, and `~`, whose home only the OS knows
/// then.
#[cfg(target_os = "macos")]
#[test]
fn a_stripped_env_still_guards_the_data_folder() {
    let r = root("thin", &json!({}));
    let data = r
        .join("data")
        .join("config.json")
        .to_string_lossy()
        .into_owned();
    let mut lines = vec![
        call(1, "Edit", &json!({"file_path": format!("/x:/..{data}")})),
        call(2, "Bash", &json!({"command": format!("cat \"{data}\"")})),
    ];
    let home = std::env::var("HOME").unwrap();
    if let Some(rest) = data.strip_prefix(&format!("{}/", home.trim_end_matches('/'))) {
        lines.push(call(
            3,
            "Bash",
            &json!({"command": format!("cat ~/{rest}")}),
        ));
    }
    let (code, out, _, _) = bridge(&r, &lines, true);
    assert_eq!(code, 0);
    assert_eq!(out.len(), lines.len(), "{out:?}");
    assert!(
        verdict_message(&out[0])
            .starts_with("chatq never lets the phone approve an edit of chatq's own files")
    );
    for l in &out[1..] {
        assert!(verdict_message(l).starts_with(
            "chatq never lets the phone approve a command that names chatq's data folder"
        ));
    }
}

#[test]
fn a_bad_argv_exits_64() {
    let run = |args: &[&str]| {
        quiet(Command::new(BIN).arg("permit").args(args))
            .stdin(Stdio::null())
            .output()
            .unwrap()
            .status
            .code()
    };
    let r = root("argv", &json!({}));
    let r = r.to_str().unwrap();
    assert_eq!(run(&["--job", "j1", "--run", "r1"]), Some(64));
    assert_eq!(run(&["--root", r, "--run", "r1"]), Some(64));
    assert_eq!(run(&["--root", r, "--job", "j1"]), Some(64));
    assert_eq!(
        run(&["--root", r, "--job", "j1", "--run", "r1", "--wait", "x"]),
        Some(64)
    );
}

#[test]
fn wait_replaces_the_configs_minutes() {
    let r = root("wait", &json!({}));
    let (code, _, _, _) = bridge_with(
        &r,
        &[call(1, "Bash", &json!({"command": "ls"}))],
        false,
        &["--wait", "7"],
    );
    assert_eq!(code, 0);
    let dir = Paths::new(&r.to_string_lossy()).permit_dir().join("j1");
    let f = fs::read_dir(dir).unwrap().flatten().next().unwrap();
    let o: Value = serde_json::from_str(&fs::read_to_string(f.path()).unwrap()).unwrap();
    let t = |k: &str| {
        chrono::DateTime::parse_from_rfc3339(o[k].as_str().unwrap())
            .unwrap()
            .timestamp()
    };
    assert_eq!(t("until") - t("at"), 7, "{o}");
}

#[test]
fn a_line_that_arrives_in_two_parts_is_one_line() {
    let r = root("parts", &json!({}));
    let mut child = quiet(Command::new(BIN).args(["permit", "--root"]).arg(&r))
        .args(["--job", "j1", "--run", "r1"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":3,").unwrap();
    stdin.flush().unwrap();
    // longer than the loop's 250 ms step: a pass runs between the parts
    std::thread::sleep(std::time::Duration::from_millis(600));
    stdin.write_all(b"\"method\":\"ping\"}\n").unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "{\"jsonrpc\":\"2.0\",\"id\":3,\"result\":{}}\n"
    );
}

#[test]
fn a_request_that_cannot_be_written_fails_its_call_at_once() {
    let r = root("nowrite", &json!({}));
    // a file where the run's folder should be: the request cannot be saved
    let paths = Paths::new(&r.to_string_lossy());
    fs::create_dir_all(paths.permit_dir()).unwrap();
    fs::write(paths.permit_dir().join("j1"), "x").unwrap();
    let (code, out, _, log) = bridge(
        &r,
        &[
            call(1, "Bash", &json!({"command": "ls"})),
            "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"ping\"}".into(),
        ],
        false,
    );
    assert_eq!(code, 0);
    assert_eq!(out.len(), 2, "{out:?}");
    assert_eq!(
        verdict_message(&out[0]),
        "chatq's permission bridge failed - denied"
    );
    assert!(log.contains("] bridge: the call failed - "), "{log}");
    assert!(log.contains("(0 still waiting)"), "{log}");
}
