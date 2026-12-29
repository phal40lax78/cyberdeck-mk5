//! `chatqd pair start|qr|confirm|trusted|cancel|forget|test --format 1
//! --root <R> [--culture <C>]` (native/SPEC.md, "The pair verb"): one step of
//! pairing a phone, run for the shell's chatnotify and the setup window. The
//! flows are [chatq_send::pairing]'s. The request is one JSON object on stdin;
//! the answer is one line of JSON, the window's envelope. A start cuts off the
//! phone paired before and sends a push, so it is never run twice, and the
//! exit code says whether anything was written.
//!
//! The pairing link, the reply topic and the keys are secrets: in nothing
//! written here and nothing answered.

use crate::USAGE;
use crate::outboxcli::{config_theirs, hours_theirs};
use crate::seams::Seams;
use crate::send::{ChatqdEnv, ChatqdTransport};
use crate::sys;
use chatq_core::config::read_config;
use chatq_core::culture::Culture;
use chatq_core::pairing;
use chatq_core::paths::Paths;
use chatq_core::permit::Where;
use chatq_core::time::{Flavour, stamp_local};
use chatq_send::pairing::{self as flows, By, Done, Refused};
use chatq_send::{Alert, Caller, CallerKind, Carry, Env, Sender, SystemEnv};
use chrono::Utc;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

/// What the request and the answer have to be.
pub const FORMAT: &str = "1";

const DONE: u8 = 0;
/// Refused, in words.
const SAID: u8 = 1;
/// Not done here; nothing was written.
const STEP: u8 = 2;
/// Another format: nothing was written.
const OTHER: u8 = 3;

/// How long a started watcher has to take its lock before it is said not to
/// be there.
const WATCHER_WAIT: Duration = Duration::from_secs(3);
/// The one text for that: the window puts it after "the watcher did not
/// start: ".
pub(crate) const NO_WATCHER: &str = "data/logs/watcher.log may say why";

#[derive(Clone, Copy, PartialEq)]
enum Verb {
    Start,
    Qr,
    Confirm,
    Trusted,
    Cancel,
    Forget,
    Test,
}

impl Verb {
    fn of(word: &str) -> Option<Verb> {
        Some(match word {
            "start" => Verb::Start,
            "qr" => Verb::Qr,
            "confirm" => Verb::Confirm,
            "trusted" => Verb::Trusted,
            "cancel" => Verb::Cancel,
            "forget" => Verb::Forget,
            "test" => Verb::Test,
            _ => return None,
        })
    }

    /// The setup window's name for it, which phone-setup.log goes by.
    fn op(self) -> &'static str {
        match self {
            Verb::Start => "pair",
            Verb::Qr => "pairqr",
            Verb::Confirm => "confirm",
            Verb::Trusted => "trusted",
            Verb::Cancel => "cancel",
            Verb::Forget => "forget",
            Verb::Test => "test",
        }
    }
}

struct Request {
    fl: Flavour,
    window: bool,
    id: Option<String>,
    code: Option<String>,
}

impl Request {
    fn parse(bytes: &[u8], verb: Verb) -> Option<Request> {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let v: Value = serde_json::from_slice(bytes).ok()?;
        let o = v.as_object()?;
        if o.keys()
            .any(|k| !["ps", "from", "id", "code"].contains(&k.as_str()))
        {
            return None;
        }
        let text = |name: &str| match o.get(name) {
            None | Some(Value::Null) => Some(None),
            Some(Value::String(s)) => Some(Some(s.clone())),
            Some(_) => None,
        };
        let fl = match text("ps")??.as_str() {
            "desktop" => Flavour::Desktop,
            "core" => Flavour::Core,
            _ => return None,
        };
        let window = match text("from")??.as_str() {
            "window" => true,
            "shell" => false,
            _ => return None,
        };
        let (id, code) = (text("id")?, text("code")?);
        let wanted = usize::from(verb == Verb::Confirm);
        if usize::from(id.is_some()) + usize::from(code.is_some()) != wanted {
            return None;
        }
        Some(Request {
            fl,
            window,
            id,
            code,
        })
    }
}

/// The answer's line.
#[derive(Default)]
struct Answer {
    code: Option<&'static str>,
    error: Option<String>,
    lines: Vec<String>,
    sent: bool,
    until: Option<String>,
    trusted: bool,
    watcher: Option<&'static str>,
    paired: bool,
    label: Option<String>,
    was: Option<bool>,
    qr: Option<Value>,
}

impl Answer {
    fn refuse(&mut self, code: &'static str, error: &str) {
        self.code = Some(code);
        self.error = Some(scrub(error));
    }

    fn done(&mut self, d: Done) {
        self.sent = d.sent;
        self.until = d.until.map(stamp_local);
        self.trusted = d.trusted;
        self.label = d.label;
        self.lines = d.lines.iter().map(|l| scrub(l)).collect();
        self.qr =
            d.qr.map(|q| json!({"version": q.version, "size": q.size, "rows": q.rows()}));
    }

    fn refused(&mut self, r: Refused) {
        self.was = self.was.map(|_| r.was);
        self.lines = r.lines.iter().map(|l| scrub(l)).collect();
        self.refuse(r.code, &r.error);
    }

    fn line(&self) -> String {
        json!({
            "ok": self.code.is_none(), "code": self.code, "error": self.error,
            "lines": self.lines, "sent": self.sent, "until": self.until,
            "trusted": self.trusted, "watcher": self.watcher, "paired": self.paired,
            "label": self.label, "was": self.was, "qr": self.qr,
        })
        .to_string()
    }
}

/// A Join key in an error's URL, out, as the helper's `$scrub` takes it.
pub(crate) fn scrub(text: &str) -> String {
    let mut parts = text.split("apikey=");
    let mut out = parts.next().unwrap_or("").to_string();
    for part in parts {
        let end = part
            .find(|c: char| c == '&' || c == '\'' || c == '"' || c.is_whitespace())
            .unwrap_or(part.len());
        out.push_str(if end > 0 { "apikey=..." } else { "apikey=" });
        out.push_str(&part[end..]);
    }
    out
}

pub fn run(args: &[String]) -> ExitCode {
    // first, so a watcher started from here inherits neither
    sys::set_env("CHATQ_OVERLAY", None);
    sys::set_env("PSExecutionPolicyPreference", None);
    let (code, line) = answer(args, &mut std::io::stdin().lock(), &Seams::load());
    if let Some(line) = line {
        // a pipe gone by now is the caller's doubt, not a panic over work done
        let _ = writeln!(std::io::stdout(), "{line}");
    }
    ExitCode::from(code)
}

/// The exit code and the line for stdout.
fn answer(args: &[String], stdin: &mut dyn Read, seams: &Seams) -> (u8, Option<String>) {
    let usage = (USAGE, None);
    let [verb, format, version, rest @ ..] = args else {
        return usage;
    };
    let (Some(verb), "--format") = (Verb::of(verb), format.as_str()) else {
        return usage;
    };
    // the format first: another one's other arguments are not ours to judge
    if version != FORMAT {
        return (OTHER, None);
    }
    let (root, culture) = match rest {
        [flag, root] if flag == "--root" => (root, None),
        [flag, root, c, culture] if flag == "--root" && c == "--culture" => {
            (root, Culture::from_arg(culture))
        }
        _ => return usage,
    };
    let mut bytes = Vec::new();
    if stdin.read_to_end(&mut bytes).is_err() {
        return usage;
    }
    let Some(req) = Request::parse(&bytes, verb) else {
        return usage;
    };
    let paths = Paths::new(root);
    // decided before the first write
    if !cfg!(any(windows, target_os = "macos"))
        || config_theirs(&paths, req.fl)
        || hours_theirs(&read_config(&paths.config(), req.fl))
    {
        return (STEP, None);
    }
    let culture = culture.unwrap_or_else(Culture::invariant);
    let out = act(verb, &req, &paths, &culture, seams);
    if req.window
        && let (Some(code), Some(error)) = (out.code, &out.error)
    {
        setup_log(&paths, &format!("{}: {code} - {error}", verb.op()));
    }
    let exit = if out.code.is_none() { DONE } else { SAID };
    (exit, Some(out.line()))
}

/// One line in the phone setup's log.
pub(crate) fn setup_log(paths: &Paths, text: &str) {
    let dir = paths.log_dir();
    let _ = std::fs::create_dir_all(&dir);
    let line = format!("{}  {text}\n", stamp_local(Utc::now()));
    let file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(dir.join("phone-setup.log"));
    if let Ok(mut f) = file {
        let _ = f.write_all(line.as_bytes());
    }
}

/// `run` with a Sender built as the outbox's is.
pub(crate) fn with_sender<T>(
    paths: &Paths,
    fl: Flavour,
    culture: &Culture,
    seams: &Seams,
    run: impl FnOnce(&Sender, &ChatqdEnv) -> T,
) -> T {
    let capture = seams.alert_capture.clone();
    let env = ChatqdEnv::new(
        SystemEnv::new(paths, fl),
        Box::new(Utc::now),
        seams.clock,
        seams.idle_seconds,
        seams.alive,
        capture.clone(),
    )
    .with_reply_server(seams.ntfy_base.clone());
    #[cfg(any(windows, target_os = "macos"))]
    let env = {
        let (root, seams) = (paths.root.clone(), seams.clone());
        env.with_starter(Box::new(move || {
            crate::watch::start_watcher(&root, seams.clone())
        }))
    };
    let transport = ChatqdTransport::new(capture);
    let ps = crate::watch::host_ps();
    let caller = Caller {
        kind: CallerKind::Host,
        ps: PathBuf::from(ps),
        job_tag: None,
    };
    let log = |t: &str| {
        let _ = chatq_core::log::add_log_line(&paths.log_dir(), "chatqd.log", t, Utc::now());
    };
    let sender = Sender {
        paths,
        caller: &caller,
        transport: &transport,
        env: &env,
        fl,
        culture,
        log: &log,
    };
    run(&sender, &env)
}

/// The verb, with its Sender.
fn act(verb: Verb, req: &Request, paths: &Paths, culture: &Culture, seams: &Seams) -> Answer {
    with_sender(paths, req.fl, culture, seams, |sender, env| {
        step(verb, req, paths, sender, env)
    })
}

fn step(verb: Verb, req: &Request, paths: &Paths, sender: &Sender, env: &ChatqdEnv) -> Answer {
    let mut carry = Carry::default();
    let mut out = Answer::default();
    match verb {
        Verb::Start | Verb::Qr => {
            let qr = verb == Verb::Qr;
            let host = Where::from_os().machine;
            let cfg = read_config(&paths.config(), req.fl);
            if qr && pairing::qr_plan(&cfg, &host, env.now(), req.fl).version == 0 {
                out.refuse("qr-too-long", "the pairing link is too long for a QR code");
                return out;
            }
            match flows::start(sender, &mut carry, qr, false) {
                Ok(done) => {
                    out.done(done);
                    out.watcher = (!watcher_there(env)).then_some(NO_WATCHER);
                }
                Err(r) => out.refused(r),
            }
            if !qr {
                let cfg = read_config(&paths.config(), req.fl);
                out.paired = chatq_core::replyconfig::read(&cfg, env.now(), req.fl).paired;
            }
        }
        Verb::Confirm => {
            let by = match (&req.id, &req.code) {
                (Some(id), _) => By::Id(id),
                (None, code) => By::Code(code.as_deref().unwrap_or("")),
            };
            match flows::confirm(sender, &mut carry, by, false) {
                Ok(done) => out.done(done),
                Err(r) => out.refused(r),
            }
        }
        // nothing trusted or nothing waiting is done, with no label
        Verb::Trusted => match flows::confirm_trusted(sender, &mut carry, false) {
            Some(Ok(done)) => out.done(done),
            Some(Err(r)) => out.refused(r),
            None => {}
        },
        Verb::Cancel | Verb::Forget => {
            out.was = Some(false);
            let got = if verb == Verb::Cancel {
                flows::cancel(sender)
            } else {
                flows::forget(sender)
            };
            match got {
                Ok(done) => out.was = Some(done.was),
                Err(r) => out.refused(r),
            }
        }
        Verb::Test => test(sender, &mut carry, &mut out),
    }
    out
}

/// Is a watcher there to read the phone's answer, given a moment to start.
pub(crate) fn watcher_there(env: &ChatqdEnv) -> bool {
    let from = std::time::Instant::now();
    loop {
        if env.watcher_alive() {
            return true;
        }
        if from.elapsed() >= WATCHER_WAIT {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The window's `test` op.
fn test(sender: &Sender, carry: &mut Carry, out: &mut Answer) {
    let got = send_test(sender, carry);
    out.sent = got.sent;
    out.lines = got.report.iter().map(|l| scrub(l)).collect();
    if !got.sent {
        let error = got.last_error.unwrap_or_default();
        let code = if error == "no phone channel set up" {
            "no-channel"
        } else {
            "not-sent"
        };
        out.refuse(code, &error);
    }
}

/// The test alert, to every channel, loud.
pub(crate) fn send_test(sender: &Sender, carry: &mut Carry) -> chatq_send::Outcome {
    let machine = Where::from_os().machine;
    let alert = Alert {
        loud: true,
        ..Alert::new(
            "test",
            &format!("chatq reaches this device \u{b7} {machine}"),
            1,
        )
    };
    sender.send(carry, &alert)
}

#[cfg(test)]
mod tests {
    use super::scrub;

    #[test]
    fn a_join_key_in_an_error_is_taken_out() {
        assert_eq!(
            scrub("GET /x?apikey=abc123&y=1 failed 'apikey=zz' apikey=end"),
            "GET /x?apikey=...&y=1 failed 'apikey=...' apikey=..."
        );
        assert_eq!(scrub("apikey= & nothing"), "apikey= & nothing");
    }
}
