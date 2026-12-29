//! chatrun and chatruns: `chatqd run` has all of it
//! (native/crates/chatq-core/src/runs) and stays the program that does it,
//! since a run's supervisor is the exe that started it. This finds it,
//! hands it the words, and passes its lines and its exit code on.
//! Deferred: DEFERRED.md "Runs without chatqd"

use crate::out::{self, Colour};
use crate::req::Request;
use chatq_core::launch;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// The `CHATQ_RUN_*` variable each argument of chatrun goes in: free text
/// reaches chatqd through the environment, not the command line.
const VARS: [(&str, &str); 7] = [
    ("Command", "CHATQ_RUN_START"),
    ("Name", "CHATQ_RUN_NAME"),
    ("Cwd", "CHATQ_RUN_CWD"),
    ("Stop", "CHATQ_RUN_STOP"),
    ("Wait", "CHATQ_RUN_WAIT"),
    ("Go", "CHATQ_RUN_GO"),
    ("Refuse", "CHATQ_RUN_REFUSE"),
];

/// The stable copy, else the version's own or `CHATQ_CHATQD`, as the
/// PowerShell forwarder looked.
fn chatqd(r: &Request) -> Option<PathBuf> {
    let paths = r.paths();
    let stable = launch::stable_path(&paths);
    if launch::runnable(&stable) {
        return Some(stable);
    }
    let env = std::env::var("CHATQ_CHATQD").ok();
    let own = launch::binary_path(&paths, &r.loader, env.as_deref());
    let own = std::path::absolute(&own).unwrap_or(own);
    launch::runnable(&own).then_some(own)
}

/// The words after `run`, and the variables set; every other CHATQ_RUN_*
/// the shell had is dropped.
fn command(r: &Request, exe: &Path, words: &[&str]) -> Command {
    let mut c = Command::new(exe);
    c.arg("run")
        .args(words)
        .arg("--root")
        .arg(&r.root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (_, var) in VARS {
        c.env_remove(var);
    }
    c.env_remove("CHATQ_RUN_ALL").env_remove("CHATQ_RUN_JSON");
    c
}

#[cfg(windows)]
fn start(mut c: Command) -> std::io::Result<Child> {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    crate::cmd::keep_handles();
    c.creation_flags(CREATE_NO_WINDOW).spawn()
}

#[cfg(not(windows))]
fn start(mut c: Command) -> std::io::Result<Child> {
    c.spawn()
}

fn pass_on(c: Command, waits: bool) -> i32 {
    let child = match start(c) {
        Ok(child) => child,
        Err(e) => {
            out::say(&format!("  chatqd did not start: {e}"), Colour::Yellow);
            return 1;
        }
    };
    if waits {
        crate::cmd::end_with_ctrl_c(&child);
    }
    match child.wait_with_output() {
        Ok(done) => {
            out::raw(&String::from_utf8_lossy(&done.stdout));
            done.status.code().unwrap_or(1)
        }
        Err(e) => {
            out::say(&format!("  chatqd was not read: {e}"), Colour::Yellow);
            1
        }
    }
}

fn missing() -> i32 {
    out::say("  runs need chatqd: native\\stage.ps1", Colour::Yellow);
    1
}

pub fn run(r: &Request) -> i32 {
    let Some(exe) = chatqd(r) else {
        return missing();
    };
    let mut c = command(r, &exe, &[]);
    for (name, var) in VARS {
        let value = match name {
            "Cwd" if !r.args.contains_key(name) => r.cwd.as_str(),
            _ => r.text(name),
        };
        if !value.is_empty() {
            c.env(var, value);
        }
    }
    pass_on(c, !r.text("Wait").is_empty())
}

pub fn list(r: &Request) -> i32 {
    let Some(exe) = chatqd(r) else {
        return missing();
    };
    let mut c = command(r, &exe, &["list"]);
    let word = |b: bool| if b { "True" } else { "False" };
    c.env("CHATQ_RUN_ALL", word(r.flag("All")))
        .env("CHATQ_RUN_JSON", word(r.flag("Json")));
    pass_on(c, false)
}

/// The refs `chatqd run complete` offers; none where there is no chatqd.
pub fn complete(r: &Request, word: &str) -> Vec<String> {
    let Some(exe) = chatqd(r) else {
        return Vec::new();
    };
    let c = command(r, &exe, &["complete", word]);
    let Ok(done) = start(c).and_then(Child::wait_with_output) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&done.stdout)
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}
