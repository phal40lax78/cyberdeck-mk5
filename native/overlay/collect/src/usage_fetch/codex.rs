//! Codex's windows, asked of `codex app-server`
//! (`account/rateLimits/read`: no model turn, and Codex's own login, never
//! handed to chatq) over its JSON-RPC: one JSON object a line each way,
//! initialize and initialized, the one request, its reply - and the server
//! ended, always, answered or not. stdin
//! stays open until the reply is in: the server exits the moment it ends,
//! and a reply still being worked out is never sent.

use super::proc::{self, cli_version};
use super::{Ctx, fail_codex, windows_json};
use crate::types::Env;
use crate::usage::{UsageWindow, codex_window};
use chatq_core::clifind::{self, version_ok};
use chatq_core::codexrpc::{self, Heard};
use regex::Regex;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin};
use std::sync::{LazyLock, mpsc};
use std::time::Duration;

/// An older codex than this is never started.
pub const MIN_VERSION: &str = "0.159.0";

/// How long the server gets to leave by itself once its stdin ends, before
/// it is ended with all it started: a panel's pass gives it little.
const EXIT_WAIT: Duration = Duration::from_millis(300);

static QUIET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(no codex CLI|no Codex home at |codex \S+ is older than )")
        .expect("a valid pattern")
});

/// The windows and
/// the plan of what `account/rateLimits/read` answered. `rateLimits` is the
/// single-bucket view the rollouts carry; the per-limit view's `codex`
/// bucket stands in for it if empty. None when there is no window.
/// The windows of a reply and its plan.
pub type Read = (Vec<UsageWindow>, Option<String>);

pub fn reply(result: &Value) -> Result<Option<Read>, String> {
    Ok(codexrpc::rate_limits(result)?.map(|r| {
        let w = r.windows.into_iter().map(|w| codex_window(w).0).collect();
        (w, r.plan_type)
    }))
}

/// What the session says, in the step's shape: `why` the session's own
/// failure (None when every request was answered), `result` and `error`
/// the one request's reply. Quiet is a failure that is no news and will not
/// change by itself soon - no codex, no Codex home, one older than the
/// app-server floor - which the panel neither logs nor says.
pub fn answer(why: Option<&str>, result: Option<&Value>, error: Option<&str>) -> Value {
    if let Some(why) = why {
        return fail_codex(&format!("codex app-server: {why}"), QUIET.is_match(why));
    }
    if let Some(e) = error.filter(|e| !e.is_empty()) {
        return fail_codex(&format!("codex app-server: {e}"), false);
    }
    match result.map(reply).transpose() {
        Err(e) => fail_codex(&e, false),
        Ok(Some(Some((w, plan)))) => json!({ "ok": true, "windows": windows_json(&w),
            "planType": plan, "why": null, "quiet": false }),
        Ok(_) => fail_codex("codex app-server: no window in its answer", false),
    }
}

/// One request's end: its reply, or why there is none.
struct Got {
    why: Option<String>,
    result: Option<Value>,
    error: Option<String>,
}

fn ended(why: &str) -> Got {
    Got {
        why: Some(why.to_string()),
        result: None,
        error: None,
    }
}

/// The server of one session, its lines read on a thread.
struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<Option<String>>,
}

impl Session {
    /// One line of [codexrpc]'s, written and flushed.
    fn send(&mut self, line: &str) -> bool {
        let Some(i) = self.stdin.as_mut() else {
            return false;
        };
        i.write_all(line.as_bytes())
            .and_then(|()| i.flush())
            .is_ok()
    }

    /// The server ended: its stdin closed - its own way out - and, one
    /// that is still there a moment later, it and all it started ended.
    fn close(&mut self) {
        self.stdin = None;
        let until = std::time::Instant::now() + EXIT_WAIT;
        loop {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            if std::time::Instant::now() >= until {
                proc::kill_tree(&mut self.child);
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Reads lines until `want` (an id) is answered: `Ok(None)` for an
/// answered one, Err the session's why. A request from the server is
/// refused at once; a notification skipped; a line that is no JSON skipped,
/// or, where its id can be read, an answer with an error.
fn receive(s: &mut Session, want: &str, ctx: &Ctx) -> Result<Got, String> {
    loop {
        if ctx.stopped() {
            return Err("stopped".into());
        }
        if ctx.left().is_zero() {
            return Err("timed out".into());
        }
        let step = ctx.left().min(Duration::from_millis(200));
        let line = match s.lines.recv_timeout(step) {
            Ok(Some(l)) => l,
            Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => return Err("exited".into()),
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
        };
        match codexrpc::hear(&line, want) {
            Heard::Nothing => {}
            Heard::Request(id) => {
                s.send(&codexrpc::refusal(&id));
            }
            Heard::Reply(Ok(result)) => {
                return Ok(Got {
                    why: None,
                    result,
                    error: None,
                });
            }
            Heard::Reply(Err(error)) => {
                return Ok(Got {
                    why: None,
                    result: None,
                    error: Some(error),
                });
            }
        }
    }
}

/// `exe`'s version, read again where the cached one is under the floor,
/// before it is refused: the cache outlives an upgrade in place.
fn floor_version(exe: &std::path::Path) -> Option<String> {
    let v = cli_version(exe, false);
    if v.as_deref().is_some_and(|v| !version_ok(v, MIN_VERSION)) {
        return cli_version(exe, true);
    }
    v
}

/// The session: start, initialize, the request, the server ended.
fn session(home: &str, version: &str, env: &Env, ctx: &Ctx) -> Got {
    let found = clifind::exe_pick(
        "codex",
        &clifind::Env::process(&env.user_home, &env.claude_home),
    );
    let Some(exe) = found.map(|p| std::path::PathBuf::from(p.path)) else {
        return ended("no codex CLI");
    };
    let home = if home.is_empty() {
        env.user_home.join(".codex").to_string_lossy().into_owned()
    } else {
        home.to_string()
    };
    if !std::path::Path::new(&home).is_dir() {
        return ended(&format!("no Codex home at {home}"));
    }
    // older than the floor: not asked at all - it would only answer
    // "unknown variant"
    if let Some(v) = floor_version(&exe).filter(|v| !version_ok(v, MIN_VERSION)) {
        return ended(&format!("codex {v} is older than {MIN_VERSION}"));
    }
    let mut c = proc::command(&exe, &["app-server"]);
    c.env("CODEX_HOME", &home);
    let mut child = match c.spawn() {
        Ok(c) => c,
        Err(e) => return ended(&format!("did not start: {e}")),
    };
    // stderr read to its end beside: a full pipe would stall the server
    if let Some(e) = child.stderr.take() {
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut { e }, &mut std::io::sink());
        });
    }
    let (tx, lines) = mpsc::channel();
    if let Some(o) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut r = BufReader::new(o);
            loop {
                let mut b = Vec::new();
                match r.read_until(b'\n', &mut b) {
                    Ok(0) | Err(_) => {
                        let _ = tx.send(None);
                        return;
                    }
                    Ok(_) => {
                        let l = String::from_utf8_lossy(&b)
                            .trim_end_matches(['\r', '\n'])
                            .to_string();
                        if tx.send(Some(l)).is_err() {
                            return;
                        }
                    }
                }
            }
        });
    }
    let stdin = child.stdin.take();
    let mut s = Session {
        child,
        stdin,
        lines,
    };
    let got = talk(&mut s, version, ctx);
    s.close();
    got
}

fn talk(s: &mut Session, version: &str, ctx: &Ctx) -> Got {
    if !s.send(&codexrpc::initialize(version)) {
        return ended("exited");
    }
    match receive(s, codexrpc::INITIALIZE_ID, ctx) {
        Err(why) => return ended(&why),
        Ok(g) if g.error.is_some() => {
            return ended(&format!("initialize: {}", g.error.unwrap_or_default()));
        }
        Ok(_) => {}
    }
    if !s.send(&codexrpc::initialized()) || !s.send(&codexrpc::rate_limits_read()) {
        return ended("exited");
    }
    receive(s, codexrpc::RATE_LIMITS_ID, ctx).unwrap_or_else(|why| ended(&why))
}

/// The fetch: the server asked and ended, by `ctx`'s deadline at most.
pub fn fetch(home: &str, version: &str, env: &Env, ctx: &Ctx) -> Value {
    let g = session(home, version, env, ctx);
    answer(g.why.as_deref(), g.result.as_ref(), g.error.as_deref())
}

#[cfg(all(test, windows))]
mod version_tests {
    use super::*;

    #[test]
    fn a_codex_upgraded_in_place_is_seen_though_its_old_version_was_cached() {
        let dir = std::env::temp_dir().join(format!("chatq-codex-version-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("codex.cmd");
        let says = |v: &str| std::fs::write(&exe, format!("@echo codex-cli {v}\r\n")).unwrap();
        says("0.100.0");
        assert_eq!(floor_version(&exe).as_deref(), Some("0.100.0"));
        says(MIN_VERSION);
        assert_eq!(floor_version(&exe).as_deref(), Some(MIN_VERSION));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
