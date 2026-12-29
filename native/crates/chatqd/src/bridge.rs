//! `chatqd hub-run` and `chatqd sidebar-run`: what the watcher starts in
//! agy's or codex's place for a chat an IDE holds. The prompt comes on
//! stdin; stream lines go to stdout, one flushed line each; the exit code is
//! the CLI's. `--cancel` runs no turn: the watcher starts it after it has
//! killed a run, which had no chance to run code.
//!
//! The steps are [chatq_core::hubrun]'s and [chatq_core::sidebarrun]'s; here
//! are the hub's calls, the app-server, the headless codex and stdout. A
//! write to stdout that fails is ignored: the run goes on when the watcher
//! that reads it has died. No token is on a command line, in a line written
//! or in a log.
//!
//! `hub-run --root <R> --home <agy home> --port <p> --id <chat> [--cancel]`
//! `sidebar-run --root <R> --thread <id> --rollout <path> --msg-id <m>
//!  --exe <codex> --arg-line <base64> [--cancel]`

use crate::cli::appserver::{self, Limits, Session};
use crate::cli::run::{read_lines, write_stdin};
use crate::cli::version::Versions;
use crate::seams::Seams;
use crate::watch::probe::parent_env;
use crate::{USAGE, VERSION, claudecli, http, sys};
use chatq_core::hubrun::{self, HubIo};
use chatq_core::live::procs;
use chatq_core::paths::Paths;
use chatq_core::runpre::{AgyHub, agy_hub_file};
use chatq_core::sidebarrun::{self, Ask, Rpc, SidebarIo, Waits};
use chatq_core::time::{Flavour, Instant};
use chrono::Utc;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;
use zeroize::Zeroizing;

const FL: Flavour = Flavour::Core;

/// A hub answers with a chat's whole history, which the 10 MiB a page is
/// read to would cut.
const ANSWER_LIMIT: u64 = 256 * 1024 * 1024;

/// `--name value` pairs, each of `names` once and no other, and `--cancel`.
fn parse(args: &[String], names: &[&str]) -> Option<(HashMap<String, String>, bool)> {
    let mut got = HashMap::new();
    let mut cancel = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--cancel" {
            cancel = true;
            continue;
        }
        let name = a.strip_prefix("--").filter(|n| names.contains(n))?;
        if got
            .insert(name.to_string(), it.next()?.to_string())
            .is_some()
        {
            return None;
        }
    }
    (got.len() == names.len()).then_some((got, cancel))
}

/// stdin to its end, UTF-8 with its BOM dropped.
fn prompt() -> String {
    let mut bytes = Vec::new();
    let _ = io::stdin().lock().read_to_end(&mut bytes);
    let text = String::from_utf8_lossy(&bytes);
    text.strip_prefix('\u{feff}').unwrap_or(&text).to_string()
}

fn write_line(line: &str) {
    let mut out = io::stdout().lock();
    let _ = out
        .write_all(line.as_bytes())
        .and_then(|()| out.write_all(b"\n"))
        .and_then(|()| out.flush());
}

struct Hub {
    home: String,
    note: PathBuf,
    found: Option<(AgyHub, PathBuf)>,
    poll: Duration,
}

/// One Connect call, with no proxy and no redirect. Every failure is one of
/// two fixed texts: the URL, the body and the token are in neither.
fn post(
    hub: &AgyHub,
    file: &Path,
    method: &str,
    body: &Value,
    limit: Duration,
) -> Result<Value, String> {
    let silent = || "the Antigravity sidebar did not answer".to_string();
    let answered = |code: u16| format!("the Antigravity sidebar answered HTTP {code}");
    // the token is read here, at the call, and goes onto the header only
    let text = Zeroizing::new(fs::read_to_string(file).map_err(|_| silent())?);
    let read: Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| silent())?;
    let token = Zeroizing::new(chatq_core::json::to_ps_string(chatq_core::json::get(
        Some(&read),
        "csrfToken",
    )));
    let url = format!(
        "http://127.0.0.1:{}/exa.language_server_pb.LanguageServerService/{method}",
        hub.port
    );
    let agent = http::agent_with(None, limit, 0).map_err(|_| silent())?;
    let bytes = serde_json::to_vec(body).map_err(|_| silent())?;
    let mut resp = agent
        .post(&url)
        .header("content-type", "application/json")
        .header("Connect-Protocol-Version", "1")
        .header("x-codeium-csrf-token", token.as_str())
        .send(&bytes[..])
        .map_err(|e| match e {
            ureq::Error::StatusCode(code) => answered(code),
            _ => silent(),
        })?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(answered(status));
    }
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(ANSWER_LIMIT)
        .read_to_vec()
        .map_err(|_| silent())?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(text).map_err(|_| silent())
}

impl HubIo for Hub {
    fn hub(&mut self) -> Option<u32> {
        let list = procs::snapshot()?;
        self.found = agy_hub_file(&self.home, &|pid| {
            list.iter()
                .any(|p| p.pid == pid)
                .then(|| procs::start_of(pid))
                .flatten()
        });
        self.found.as_ref().map(|(h, _)| h.port)
    }

    fn call(&mut self, method: &str, body: &Value, limit: Duration) -> Result<Value, String> {
        match &self.found {
            Some((hub, file)) => post(hub, file, method, body, limit),
            None => Err("the Antigravity sidebar did not answer".into()),
        }
    }

    fn emit(&mut self, line: &Value) {
        write_line(&line.to_string());
    }

    fn pause(&mut self) {
        thread::sleep(self.poll);
    }

    fn now(&mut self) -> Instant {
        Utc::now()
    }

    fn note(&mut self) -> Result<(), String> {
        let failed = |e: io::Error| format!("the note of the send could not be written: {e}");
        if let Some(dir) = self.note.parent() {
            fs::create_dir_all(dir).map_err(failed)?;
        }
        fs::write(&self.note, "").map_err(failed)
    }

    fn take_note(&mut self) -> bool {
        fs::remove_file(&self.note).is_ok()
    }
}

/// `chatqd hub-run`.
pub fn hub_run(args: &[String]) -> i32 {
    let Some((v, cancel)) = parse(args, &["root", "home", "port", "id"]) else {
        return i32::from(USAGE);
    };
    let Ok(port) = v["port"].parse::<u32>() else {
        return i32::from(USAGE);
    };
    let id = &v["id"];
    let seams = Seams::load();
    let mut io = Hub {
        home: v["home"].clone(),
        note: Paths::new(&v["root"])
            .agy_hub_sent_dir()
            .join(hubrun::note_name(id)),
        found: None,
        poll: seams.agy_hub_poll.unwrap_or(hubrun::POLL),
    };
    if cancel {
        hubrun::cancel(&mut io, port, id);
        return 0;
    }
    let prompt = prompt();
    let start = seams.agy_hub_start.unwrap_or(hubrun::START);
    hubrun::run(&mut io, port, id, &prompt, start)
}

struct Sidebar {
    rollout: PathBuf,
    codex_home: String,
    exe: String,
    arg_line: String,
    prompt: String,
    /// where a `--version` read's stderr goes
    spool: PathBuf,
    versions: Versions,
    work_dir: String,
    env: Vec<(String, String)>,
    rpc: Duration,
}

impl SidebarIo for Sidebar {
    fn read(&mut self, from: Option<u64>) -> Result<(u64, Vec<String>), String> {
        sidebarrun::read_from(&self.rollout, from, sidebarrun::TAIL)
            .map_err(|e| format!("the chat's rollout could not be read: {e}"))
    }

    fn held(&mut self) -> bool {
        chatq_core::fsx::write_held(&self.rollout)
    }

    fn written(&mut self) -> Option<Instant> {
        fs::metadata(&self.rollout)
            .and_then(|m| m.modified())
            .ok()
            .map(Instant::from)
    }

    fn now(&mut self) -> Instant {
        Utc::now()
    }

    fn sleep(&mut self, d: Duration) {
        thread::sleep(d);
    }

    fn rpc(&mut self, method: &str, params: &Value) -> Rpc {
        // read before the request's own clock starts, which it would spend
        self.versions.get(&self.exe, false);
        let session = Session {
            codex_home: &self.codex_home,
            cwd: &self.work_dir,
            fl: FL,
            parent: &self.env,
            client_version: VERSION,
            limits: Limits {
                deadline: self.rpc,
                ..Limits::PROBE
            },
        };
        let exe = self.exe.clone();
        let a = appserver::call(
            &session,
            &mut || Some(exe.clone()),
            &mut self.versions,
            method,
            params,
        );
        let _ = fs::remove_file(&self.spool);
        if a.why.is_some() {
            Rpc::NoAnswer
        } else if a.error.is_some() {
            Rpc::Error
        } else {
            Rpc::Result(a.result.unwrap_or(Value::Null))
        }
    }

    /// A headless Codex run: the launch's own
    /// line, the prompt on its stdin, its stdout lines passed through and its
    /// stderr copied to this process's.
    fn headless(&mut self) -> Result<i32, String> {
        let line = if self.arg_line.is_empty() {
            format!("\"{}\"", self.exe)
        } else {
            format!("\"{}\" {}", self.exe, self.arg_line)
        };
        // the watcher's folder for this run is the job's
        let cwd = std::env::current_dir()
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        let sys::Piped {
            mut child,
            stdin,
            stdout,
            mut stderr,
        } = sys::spawn_piped_line(&line, &cwd, None)
            .map_err(|e| format!("codex did not start: {e}"))?;
        let (err_done, err_end) = mpsc::channel();
        thread::spawn(move || {
            let mut buf = [0u8; 8192];
            // drained whether or not anyone reads ours: a full pipe would
            // stall codex
            while let Ok(n @ 1..) = stderr.read(&mut buf) {
                let _ = io::stderr().write_all(&buf[..n]);
            }
            let _ = err_done.send(());
        });
        write_stdin(stdin, self.prompt.clone().into_bytes(), None);
        for l in read_lines(stdout, FL) {
            write_line(&l);
        }
        let code = loop {
            if let Some(code) = child.wait(Duration::from_secs(60)) {
                break code;
            }
        };
        let _ = err_end.recv_timeout(Duration::from_secs(5));
        Ok(code)
    }

    fn emit(&mut self, line: &Value) {
        write_line(&line.to_string());
    }
}

/// `$script:ChatCodexHome`: `CODEX_HOME`, else `{home}/.codex`.
fn codex_home_default(home: &str) -> String {
    std::env::var("CODEX_HOME")
        .ok()
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| chatq_core::paths::join(home, ".codex"))
}

/// `chatqd sidebar-run`.
pub fn sidebar_run(args: &[String]) -> i32 {
    let names = ["root", "thread", "rollout", "msg-id", "exe", "arg-line"];
    let Some((v, cancel)) = parse(args, &names) else {
        return i32::from(USAGE);
    };
    let Some(arg_line) = sidebarrun::decode_line(&v["arg-line"]) else {
        return i32::from(USAGE);
    };
    let paths = Paths::new(&v["root"]);
    let seams = Seams::load();
    let work_dir = claudecli::home(&v["root"]);
    let spool = paths.native_file(&format!("sidebar-{}.err", std::process::id()));
    let d = Waits::default();
    let waits = Waits {
        take: seams.codex_take.unwrap_or(d.take),
        poll: seams.codex_poll.unwrap_or(d.poll),
        gone: seams.codex_gone.unwrap_or(d.gone),
        rpc: seams.codex_rpc.unwrap_or(d.rpc),
    };
    let prompt = if cancel { String::new() } else { prompt() };
    let mut io = Sidebar {
        rollout: PathBuf::from(&v["rollout"]),
        codex_home: sidebarrun::home_of(&v["rollout"])
            .unwrap_or_else(|| codex_home_default(&work_dir)),
        exe: v["exe"].clone(),
        arg_line,
        prompt: prompt.clone(),
        versions: Versions::new(work_dir.clone(), FL, spool.clone()),
        spool,
        work_dir,
        env: parent_env(),
        rpc: waits.rpc,
    };
    if cancel {
        sidebarrun::remove_queued(&mut io, &v["thread"], &v["msg-id"]);
        return 0;
    }
    let ask = Ask {
        thread: &v["thread"],
        msg_id: &v["msg-id"],
        prompt: &prompt,
    };
    sidebarrun::run(&mut io, &ask, &waits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_arguments_are_pairs_each_once_and_cancel() {
        let p = |a: &[&str]| parse(&words(a), &["home", "id"]);
        let (v, cancel) = p(&["--id", "--cancel", "--home", "h"]).unwrap();
        // a value is taken whatever it looks like
        assert_eq!(v["id"], "--cancel");
        assert!(!cancel);
        assert!(p(&["--home", "h", "--id", "c", "--cancel"]).unwrap().1);
        assert!(p(&["--home", "h"]).is_none());
        assert!(p(&["--home", "h", "--id"]).is_none());
        assert!(p(&["--home", "h", "--id", "c", "--id", "d"]).is_none());
        assert!(p(&["--home", "h", "--id", "c", "--x", "y"]).is_none());
        assert!(p(&["--home", "h", "--id", "c", "stray"]).is_none());
    }
}
