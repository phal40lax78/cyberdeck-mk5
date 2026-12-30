//! `chatqd sidebar-run`: what the watcher starts in codex's place for a chat
//! the VS Code sidebar holds, by the rules of [crate::hubcli]. The steps are
//! [chatq_core::sidebarrun]'s; here are the app-server and the headless codex.
//!
//! `sidebar-run --root <R> --thread <id> --rollout <path> --msg-id <m>
//!  --exe <codex> --arg-line <base64> [--cancel]`

use crate::cli::appserver::{self, Limits, Session};
use crate::cli::run::{read_lines, write_stdin};
use crate::cli::version::Versions;
use crate::hubcli::{parse, prompt, write_line};
use crate::seams::Seams;
use crate::watch::probe::parent_env;
use crate::{USAGE, VERSION, claudecli, sys};
use chatq_core::paths::Paths;
use chatq_core::sidebarrun::{self, Ask, Rpc, SidebarIo, Waits};
use chatq_core::time::{Flavour, Instant};
use chrono::Utc;
use serde_json::Value;
use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const FL: Flavour = Flavour::Core;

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
        } = sys::spawn_piped_line(&line, &cwd, None, None)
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
