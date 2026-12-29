//! The checkpoint hook's command, run in the Git Bash Claude Code runs hooks
//! in: what its gate lets through to chatqd and what it stops, and a chatqd
//! that fails. A script of the test's own stands in for chatqd. Skipped with
//! no Git Bash. Windows only: macOS's bash 3.2 has no `read -N`.
#![cfg(windows)]

use chatq_core::askplugin::{Site, checkpoint_command};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SID: &str = "11111111-2222-4333-8444-555555555555";

fn bash() -> Option<PathBuf> {
    let set = std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from);
    set.filter(|p| p.is_file()).or_else(|| {
        let out = Command::new("git").arg("--exec-path").output().ok()?;
        let exec = String::from_utf8(out.stdout).ok()?;
        let git = Path::new(exec.trim()).ancestors().nth(3)?;
        Some(git.join("bin").join("bash.exe")).filter(|p| p.is_file())
    })
}

struct Hook {
    bash: PathBuf,
    root: PathBuf,
}

impl Hook {
    fn new(name: &str) -> Option<Hook> {
        let bash = bash()?;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("checkpoint-gate-{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let root = std::path::absolute(root).unwrap();
        Some(Hook { bash, root })
    }

    fn slashed(&self, p: &Path) -> String {
        p.to_string_lossy().replace('\\', "/")
    }

    /// What stands in for chatqd: a shell script of this body.
    fn stand_in(&self, body: &str) -> PathBuf {
        let p = self.root.join("stand-in");
        fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        p
    }

    /// The gate file: the next look `in_s` seconds from now, and the key.
    fn gate(&self, in_s: i64, key: &str) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let next = if in_s == 0 {
            0
        } else {
            now.as_secs() as i64 + in_s
        };
        self.gate_text(&format!("{next} {key}\n"));
    }

    fn gate_text(&self, text: &str) {
        let dir = self.root.join("data").join("checkpoint");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("gate"), text).unwrap();
    }

    fn run(&self, exe: &Path, input: &str) -> Output {
        let data = self.root.join("data");
        let (root, data) = (self.slashed(&self.root), self.slashed(&data));
        let site = Site {
            root: &root,
            data: &data,
            exe: None,
        };
        let script = self.root.join("hook.sh");
        fs::write(&script, checkpoint_command(&self.slashed(exe), &site)).unwrap();
        let mut child = Command::new(&self.bash)
            .arg(self.slashed(&script))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // a gate that stops at once reads none of it: the pipe breaks
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        child.wait_with_output().unwrap()
    }

    /// What it prints, having ended well and said nothing on stderr.
    fn said(&self, exe: &Path, input: &str) -> String {
        let o = self.run(exe, input);
        assert!(o.status.success() && o.stderr.is_empty(), "{o:?}");
        String::from_utf8_lossy(&o.stdout).trim_end().to_string()
    }

    /// The stand-in's line when chatqd is reached.
    fn reached(&self, sub: u8) -> String {
        let root = self.slashed(&self.root);
        format!("NV checkpoint-hook --root {root} --session {SID} --sub {sub}")
    }
}

fn input(more: &str) -> String {
    format!(
        r#"{{"session_id":"{SID}","transcript_path":"C:/x",{more}"hook_event_name":"PostToolUse"}}"#
    )
}

#[test]
fn the_gate_stops_or_passes_on_to_chatqd() {
    let Some(h) = Hook::new("gate") else {
        return;
    };
    let exe = h.stand_in(r#"echo "NV $*"; exit 0"#);
    let say = |i: &str| h.said(&exe, i);
    let own = input("");
    let sub = input(r#""agent_id":"abc123","#);
    let pad = format!(r#""tool_input":{{"x":"{}"}},"#, "a".repeat(6000));
    let late_sub = input(&format!(r#"{pad}"agent_id":"abc123","#));
    let big_own = input(&pad);
    let big = input(&format!(r#""tool_response":"{}","#, "b".repeat(1_000_000)));

    // no gate file
    assert_eq!(say(&own), "");
    assert_eq!(say(&big), "");
    // a look due
    h.gate(0, "-");
    assert_eq!(say(&own), h.reached(0));
    assert_eq!(say(r#"{"hook_event_name":"PostToolUse"}"#), "");
    // the next look in the future
    h.gate(300, "-");
    assert_eq!(say(&own), "");
    assert_eq!(say(&big), "");
    // an armed window
    h.gate(300, "5h-777");
    assert_eq!(say(&own), h.reached(0));
    assert_eq!(say(&sub), "");
    assert_eq!(say(&late_sub), "");
    assert_eq!(say(&big_own), h.reached(0));
    let told = h
        .root
        .join("data")
        .join("checkpoint")
        .join("told")
        .join("5h-777");
    fs::create_dir_all(&told).unwrap();
    fs::write(told.join(SID), "").unwrap();
    assert_eq!(say(&own), "");
    // a look due: a told chat and a subagent go on too
    h.gate(0, "5h-777");
    assert_eq!(say(&own), h.reached(0));
    assert_eq!(say(&sub), h.reached(1));
    assert_eq!(say(&late_sub), h.reached(1));
    h.gate_text("garbage\n");
    assert_eq!(say(&own), h.reached(0));
}

#[test]
fn a_chatqd_that_fails_leaves_the_hook_saying_nothing() {
    let Some(h) = Hook::new("native") else {
        return;
    };
    h.gate(0, "-");
    let own = input("");
    for body in ["exit 64", "exit 101"] {
        assert_eq!(h.said(&h.stand_in(body), &own), "", "{body}");
    }
    assert_eq!(h.said(&h.root.join("gone"), &own), "");
    let no_program = h.root.join("no-program.exe");
    fs::write(&no_program, [0u8, 1, 255, 254, 2, 128, 0, 3]).unwrap();
    assert_eq!(h.said(&no_program, &own), "");
    // the command's `timeout 5` ends one that hangs
    let t = Instant::now();
    assert_eq!(h.said(&h.stand_in("exec sleep 9"), &own), "");
    assert!(t.elapsed() < Duration::from_secs(9), "{:?}", t.elapsed());
}
