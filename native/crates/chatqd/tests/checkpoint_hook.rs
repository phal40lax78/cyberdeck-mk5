//! `chatqd checkpoint-hook` as a process, the way its command starts it in
//! Git Bash: piped stdio, no window (native/SPEC.md 5.5.3). Throwaway roots
//! under native/target/test-data (never %TEMP%). What it decides is
//! checkpoint-hook.json's; here are the exit codes, the streams and the files.
#![cfg(windows)]

use chatq_core::paths::Paths;
use serde_json::{Value, json};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// CHATQD_TEST_BIN, when set at build time, runs these tests against another
/// build of the watcher: the one Windows exe under the name chatqd.exe.
const BIN: &str = match option_env!("CHATQD_TEST_BIN") {
    Some(b) => b,
    None => env!("CARGO_BIN_EXE_chatqd"),
};
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const SID: &str = "11111111-2222-4333-8444-555555555555";

struct World {
    dir: PathBuf,
    paths: Paths,
}

/// A root with the checkpoint at 90, a look due and Claude at 91% of the 5h
/// window.
fn world(name: &str) -> World {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("target")
        .join("test-data")
        .join(format!("chatqd-checkpoint-it-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let paths = Paths::new(&dir.to_string_lossy());
    fs::create_dir_all(paths.config().parent().unwrap()).unwrap();
    fs::write(paths.config(), r#"{"usage":{"checkpoint":90}}"#).unwrap();
    let now = chrono::Utc::now().timestamp_millis();
    let usage = json!({"header": {"usage": [{"provider": "claude", "stale": false, "at": now,
        "windows": [{"label": "5h", "percent": 91, "resetsAt": now + 7_200_000}]}]}});
    fs::write(paths.overlay(), usage.to_string()).unwrap();
    let w = World { dir, paths };
    fs::create_dir_all(w.checkpoint()).unwrap();
    fs::write(w.checkpoint().join("gate"), "0 -\n").unwrap();
    w
}

impl World {
    fn checkpoint(&self) -> PathBuf {
        Path::new(&self.paths.data).join("checkpoint")
    }

    fn log(&self) -> String {
        fs::read_to_string(self.paths.log_dir().join("ask.log")).unwrap_or_default()
    }

    /// The exit code, stdout and stderr of `checkpoint-hook <words>`, `{R}`
    /// being this root.
    fn call(&self, words: &[&str]) -> (i32, String, String) {
        let root = self.dir.to_string_lossy().replace('\\', "/");
        let out = Command::new(BIN)
            .arg("checkpoint-hook")
            .args(words.iter().map(|w| w.replace("{R}", &root)))
            .env_remove("CLAUDE_CONFIG_DIR")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    }

    fn hook(&self, sub: &str) -> (i32, String, String) {
        self.call(&["--root", "{R}", "--session", SID, "--sub", sub])
    }
}

fn quiet(code: i32) -> (i32, String, String) {
    (code, String::new(), String::new())
}

#[test]
fn an_armed_window_tells_the_chat_once() {
    let w = world("told");
    let (code, out, err) = w.hook("0");
    assert_eq!((code, err.as_str()), (0, ""), "{}", w.log());
    assert!(!out.contains('\n'), "{out}");
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "PostToolUse");
    let context = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(
        context.starts_with("chatq checkpoint: Claude usage is at 91%"),
        "{context}"
    );
    let told: Vec<_> = fs::read_dir(w.checkpoint().join("told"))
        .unwrap()
        .flatten()
        .filter(|d| d.path().join(SID).is_file())
        .collect();
    assert_eq!(told.len(), 1);
    assert_eq!(
        w.log().matches("] checkpoint: ").count(),
        1,
        "one told line: {}",
        w.log()
    );
    assert_eq!(w.hook("0"), quiet(0), "told already");
}

#[test]
fn nothing_to_say_exits_0_and_says_nothing() {
    let w = world("silent");
    assert_eq!(w.hook("1"), quiet(0), "a subagent");
    fs::remove_file(w.paths.config()).unwrap();
    assert_eq!(w.hook("0"), quiet(0), "off");
    assert!(!w.checkpoint().join("gate").exists());
}

#[test]
fn a_bad_argv_exits_64_and_makes_no_file() {
    let w = world("argv");
    let bad: [&[&str]; 5] = [
        &["--session", SID, "--sub", "0"],
        &["--root", "{R}", "--sub", "0"],
        &["--root", "{R}", "--session", SID, "--sub", "2"],
        &["--root", "{R}", "--session", SID],
        &[],
    ];
    for words in bad {
        assert_eq!(w.call(words), quiet(64), "{words:?}");
    }
    assert!(!w.checkpoint().join("told").exists());
    assert_eq!(
        fs::read_to_string(w.checkpoint().join("gate")).unwrap(),
        "0 -\n"
    );
    assert_eq!(w.log(), "");
}

#[test]
fn a_gate_that_cannot_be_written_exits_64_and_logs_it() {
    let w = world("gate");
    // a folder reads as no gate, so a look is due, and cannot be written over
    fs::remove_file(w.checkpoint().join("gate")).unwrap();
    fs::create_dir_all(w.checkpoint().join("gate")).unwrap();
    assert_eq!(w.hook("0"), quiet(64));
    assert!(
        w.log().contains("] checkpoint hook failed: "),
        "{}",
        w.log()
    );
    assert!(!w.checkpoint().join("told").exists());
}

#[test]
fn a_failure_after_the_gate_exits_0_and_logs_it() {
    let w = world("marker");
    // told is a file: the chat's marker cannot be made
    fs::write(w.checkpoint().join("told"), "").unwrap();
    assert_eq!(w.hook("0"), quiet(0));
    assert!(
        w.log().contains("] checkpoint hook failed: "),
        "{}",
        w.log()
    );
}
