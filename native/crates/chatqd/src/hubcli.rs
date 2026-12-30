//! `chatqd hub-run`: what the watcher starts in agy's place for a chat whose
//! language server takes the prompt, a sidebar's hub or that of an agy open in
//! a terminal; and what it shares with `chatqd sidebar-run`. The prompt comes
//! on stdin; stream lines go to stdout, one flushed line each; the exit code
//! is the CLI's, or [NOT_SENT] where an open terminal chat was not given the
//! prompt. `--cancel` runs no turn: the watcher starts it after it has killed
//! a run, which had no chance to run code.
//!
//! The steps are [chatq_core::hubrun]'s; here are the server's calls and
//! stdout. A write to stdout that fails is ignored: the run goes on when the
//! watcher that reads it has died. No token is on a command line, in a line
//! written or in a log.
//!
//! `hub-run --root <R> --home <agy home> --port <p> --id <chat> [--cancel]`

use crate::seams::Seams;
use crate::{USAGE, http};
use chatq_core::fsx;
use chatq_core::hubrun::{self, HubIo};
use chatq_core::live::procs;
use chatq_core::livesend::NOT_SENT;
use chatq_core::paths::Paths;
use chatq_core::runpre::{AgyHub, AgyStore, agy_server, app_data_dir};
use chatq_core::time::Instant;
use chrono::Utc;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;
use zeroize::Zeroizing;

/// A hub answers with a chat's whole history, which the 10 MiB a page is
/// read to would cut.
const ANSWER_LIMIT: u64 = 256 * 1024 * 1024;

/// `--name value` pairs, each of `names` once and no other, and `--cancel`.
pub fn parse(args: &[String], names: &[&str]) -> Option<(HashMap<String, String>, bool)> {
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
pub fn prompt() -> String {
    let mut bytes = Vec::new();
    let _ = io::stdin().lock().read_to_end(&mut bytes);
    let text = String::from_utf8_lossy(&bytes);
    text.strip_prefix('\u{feff}').unwrap_or(&text).to_string()
}

pub fn write_line(line: &str) {
    let mut out = io::stdout().lock();
    let _ = out
        .write_all(line.as_bytes())
        .and_then(|()| out.write_all(b"\n"))
        .and_then(|()| out.flush());
}

struct Hub {
    store: AgyStore,
    /// an agy in a terminal has the chat, no sidebar
    terminal: bool,
    note: PathBuf,
    found: Option<(AgyHub, PathBuf)>,
    poll: Duration,
    /// the prompt was handed over, whatever came of it
    sent: bool,
    /// why the run failed
    why: String,
}

fn who(terminal: bool) -> &'static str {
    if terminal {
        "the Antigravity session"
    } else {
        "the Antigravity sidebar"
    }
}

/// One Connect call, with no proxy and no redirect. Every failure is one of
/// two fixed texts: the URL, the body and the token are in neither.
fn post(
    hub: &AgyHub,
    file: &Path,
    who: &str,
    method: &str,
    body: &Value,
    limit: Duration,
) -> Result<Value, String> {
    let silent = || format!("{who} did not answer");
    let answered = |code: u16| format!("{who} answered HTTP {code}");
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
        self.found = agy_server(&self.store, &fsx::holders, &|pid| {
            list.iter()
                .any(|p| p.pid == pid)
                .then(|| procs::start_of(pid))
                .flatten()
        });
        self.found.as_ref().map(|(h, _)| h.port)
    }

    fn call(&mut self, method: &str, body: &Value, limit: Duration) -> Result<Value, String> {
        let who = who(self.terminal);
        self.sent |= method == "SendUserCascadeMessage";
        match &self.found {
            Some((hub, file)) => post(hub, file, who, method, body, limit),
            None => Err(format!("{who} did not answer")),
        }
    }

    fn emit(&mut self, line: &Value) {
        if let Some(why) = line["result"]["error"].as_str() {
            self.why = why.to_string();
        }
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

    fn who(&self) -> &'static str {
        who(self.terminal)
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
    let store = AgyStore {
        home: v["home"].clone(),
        id: id.clone(),
    };
    let mut io = Hub {
        terminal: app_data_dir(&store).is_none(),
        store,
        note: Paths::new(&v["root"])
            .agy_hub_sent_dir()
            .join(hubrun::note_name(id)),
        found: None,
        poll: seams.agy_hub_poll.unwrap_or(hubrun::POLL),
        sent: false,
        why: String::new(),
    };
    if cancel {
        hubrun::cancel(&mut io, port, id);
        return 0;
    }
    let prompt = prompt();
    let start = seams.agy_hub_start.unwrap_or(hubrun::START);
    let code = hubrun::run(&mut io, port, id, &prompt, start);
    // an open chat's job waits for it, as after any other way in
    if io.terminal && code != 0 && !io.sent {
        let _ = writeln!(io::stderr(), "{}", io.why);
        return i32::from(NOT_SENT);
    }
    code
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
