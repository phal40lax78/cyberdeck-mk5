//! `chatqd phone read|save|devices --format 1 --root <R> [--culture <C>]`
//! (native/SPEC.md, "The phone verb"): the setup window's three ops that are
//! not pairing, as [Invoke-ChatqPhoneSetupOp](src/phone-setup.ps1) does them.
//! The request is one JSON object on stdin; the answer is one line of JSON,
//! the window's envelope. Exit 2 is PowerShell's to do it, said before the
//! first write or send; after one, nothing is handed back.
//!
//! The keys, the token, the topic and the command are secrets: in no log, no
//! answer (read's `form.command` as PowerShell hands it) and no `Debug`.

use crate::USAGE;
use crate::http::Fail;
use crate::outboxcli::config_theirs;
use crate::paircli::{scrub, setup_log, with_sender};
use crate::seams::Seams;
use crate::sys;
use chatq_core::config::read_config;
use chatq_core::configfile::{self, ChangeError};
use chatq_core::culture::Culture;
use chatq_core::json::{get, truthy};
use chatq_core::paths::Paths;
use chatq_core::phonechange::{self, Plan};
use chatq_core::phonesave::{self, Cursor, Due, Edited, Msg};
use chatq_core::replyconfig;
use chatq_core::replystate;
use chatq_core::time::{Flavour, Zone};
use chatq_core::{fsx, joindevices, phonesetup, secret};
use chatq_send::pairing::start_standing;
use chatq_send::{Carry, Env, Sender};
use chrono::Utc;
use serde_json::{Map, Value, json};
use std::io::{Read, Write};
use std::process::ExitCode;
use std::time::Duration;

/// What the request and the answer have to be.
const FORMAT: &str = "1";

const DONE: u8 = 0;
/// Refused, as PowerShell would refuse it.
const SAID: u8 = 1;
/// PowerShell is to do it; nothing was written or sent.
const STEP: u8 = 2;
/// Another format: nothing was written.
const OTHER: u8 = 3;

/// `Invoke-WebRequest -TimeoutSec 15`, as [Get-ChatqJoinDevices](src/phone.ps1).
const JOIN_WAIT: Duration = Duration::from_secs(15);
const JOIN_HOST: &str = "https://joinjoaomgcd.appspot.com";
const UNREADABLE: &str = "config.json cannot be read - left as it is";

#[derive(Clone, Copy, PartialEq)]
enum Verb {
    Read,
    Save,
    Devices,
}

impl Verb {
    fn of(word: &str) -> Option<Verb> {
        Some(match word {
            "read" => Verb::Read,
            "save" => Verb::Save,
            "devices" => Verb::Devices,
            _ => return None,
        })
    }

    fn op(self) -> &'static str {
        match self {
            Verb::Read => "read",
            Verb::Save => "save",
            Verb::Devices => "devices",
        }
    }
}

/// The request; `rest` holds the verb's own keys, secrets among them, so it is
/// never printed.
struct Request {
    fl: Flavour,
    rest: Map<String, Value>,
}

impl Request {
    fn parse(bytes: &[u8], verb: Verb) -> Option<Request> {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let Value::Object(mut rest) = serde_json::from_slice(bytes).ok()? else {
            return None;
        };
        let keys: &[&str] = match verb {
            Verb::Read => &[],
            Verb::Save => &["form", "was", "pair"],
            Verb::Devices => &["key"],
        };
        if rest
            .keys()
            .any(|k| k != "ps" && !keys.contains(&k.as_str()))
        {
            return None;
        }
        let fl = match rest.remove("ps")?.as_str()? {
            "desktop" => Flavour::Desktop,
            "core" => Flavour::Core,
            _ => return None,
        };
        let fits = match verb {
            Verb::Read => true,
            Verb::Save => {
                rest.contains_key("form")
                    && rest.contains_key("was")
                    && matches!(rest.get("pair"), None | Some(Value::Null | Value::Bool(_)))
            }
            Verb::Devices => matches!(rest.get("key"), None | Some(Value::Null | Value::String(_))),
        };
        fits.then_some(Request { fl, rest })
    }
}

/// The answer: the envelope's fields and the op's own.
struct Answer {
    code: Option<&'static str>,
    error: Option<String>,
    /// what the log's line adds in brackets: a refused save's yellow lines
    why: String,
    fields: Map<String, Value>,
}

impl Answer {
    fn new() -> Answer {
        Answer {
            code: None,
            error: None,
            why: String::new(),
            fields: Map::new(),
        }
    }

    fn refuse(&mut self, code: &'static str, error: &str) {
        self.code = Some(code);
        self.error = Some(scrub(error));
    }

    fn set(&mut self, name: &str, v: Value) {
        self.fields.insert(name.to_string(), v);
    }

    fn line(&self) -> String {
        let mut m = Map::new();
        m.insert("ok".into(), json!(self.code.is_none()));
        m.insert("code".into(), json!(self.code));
        m.insert("error".into(), json!(self.error));
        m.insert("lines".into(), json!([]));
        m.extend(self.fields.clone());
        Value::Object(m).to_string()
    }
}

/// PowerShell is to do it.
struct Theirs;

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
    if !cfg!(windows) {
        return (STEP, None);
    }
    let paths = Paths::new(root);
    let culture = culture.unwrap_or_else(Culture::invariant);
    let out = match verb {
        Verb::Read => read(&req, &paths, &culture),
        Verb::Save => save(&req, &paths, &culture, seams),
        Verb::Devices => devices(&req, &paths, seams),
    };
    let Ok(out) = out else {
        return (STEP, None);
    };
    if let (Some(code), Some(error)) = (out.code, &out.error) {
        let why = if out.why.is_empty() {
            String::new()
        } else {
            format!(" ({})", out.why)
        };
        setup_log(
            &paths,
            &scrub(&format!("{}: {code} - {error}{why}", verb.op())),
        );
    }
    let exit = if out.code.is_none() { DONE } else { SAID };
    (exit, Some(out.line()))
}

/// `{ form, reply }` as it stands, or PowerShell's.
fn payload(paths: &Paths, fl: Flavour, culture: &Culture) -> Result<Value, Theirs> {
    phonesetup::read(paths, fl, Zone::Local, Utc::now(), culture).map_err(|_| Theirs)
}

fn read(req: &Request, paths: &Paths, culture: &Culture) -> Result<Answer, Theirs> {
    let mut out = Answer::new();
    if let Value::Object(m) = payload(paths, req.fl, culture)? {
        out.fields = m;
    }
    Ok(out)
}

/// A Yellow line as the window takes one.
fn yellow(m: &Msg) -> Value {
    json!({"text": scrub(&m.text), "tone": "warn", "code": m.code})
}

/// config.json is there and does not parse, which [configfile::change] would
/// say too; here it is said for a save that writes nothing as well.
fn unparseable(paths: &Paths, fl: Flavour) -> bool {
    paths.config().exists() && fsx::read_json_raw(&paths.config(), fl).is_none()
}

fn save(req: &Request, paths: &Paths, culture: &Culture, seams: &Seams) -> Result<Answer, Theirs> {
    let fl = req.fl;
    if config_theirs(paths, fl) {
        return Err(Theirs);
    }
    let form = req.rest.get("form").unwrap_or(&Value::Null);
    let was = req.rest.get("was").unwrap_or(&Value::Null);
    let pressed = req.rest.get("pair") == Some(&Value::Bool(true));
    let cfg = read_config(&paths.config(), fl);
    let paired = replyconfig::read_in(&cfg, Utc::now(), fl, Zone::Local).paired;
    let mut out = Answer::new();
    out.set("nothing", json!(false));
    out.set("warn", Value::Null);
    out.set(
        "next",
        json!({"pair": false, "ask": null, "askHeld": false}),
    );
    // said before any decline too: PowerShell reads such a file as empty, and
    // its save would write a new one over it
    let broken = |mut out: Answer| {
        out.refuse("refused", UNREADABLE);
        out.set("messages", json!([]));
        Ok(out)
    };
    let plan = match phonechange::plan(form, was, pressed, paired, fl) {
        Ok(plan) => plan,
        Err(phonechange::Stop::Theirs(_)) if unparseable(paths, fl) => return broken(out),
        Err(phonechange::Stop::Theirs(_)) => return Err(Theirs),
        Err(phonechange::Stop::Refused { code, error }) => {
            out.refuse(code, error);
            return Ok(out);
        }
    };
    if plan.nothing() {
        out.set("nothing", json!(true));
        return Ok(out);
    }
    if unparseable(paths, fl) {
        return broken(out);
    }
    // it runs claude plugin commands and writes the CLIs' hook files
    if plan.changes.permit_chats.is_some() {
        return Err(Theirs);
    }
    let mut edited = None;
    if plan.changes.is_empty() {
        payload(paths, fl, culture)?;
    } else {
        match write(paths, fl, culture, &plan)? {
            Written::Done(e) => edited = Some(e),
            Written::Refused {
                code,
                error,
                why,
                messages,
            } => {
                out.refuse(code, &error);
                out.why = why;
                out.set("messages", json!(messages));
                return Ok(out);
            }
        }
    }
    // from here on nothing is handed back
    if let Some(e) = edited {
        let warn = after(paths, fl, culture, seams, &e.due).or(e.warn);
        out.set("warn", warn.as_ref().map_or(Value::Null, yellow));
    }
    let ask = plan.ask.map(|on| if on { "on" } else { "off" });
    out.set(
        "next",
        json!({"pair": plan.pair, "ask": ask, "askHeld": plan.ask_held}),
    );
    // none that could not be built: the window then asks for one
    out.set("read", payload(paths, fl, culture).unwrap_or(Value::Null));
    if plan.no_way {
        out.refuse("no-way", "Pairing needs Join or an ntfy topic first.");
    }
    Ok(out)
}

enum Written {
    Done(Edited),
    Refused {
        code: &'static str,
        error: String,
        why: String,
        messages: Vec<Value>,
    },
}

/// The plan's changes into config.json, under its lock. The read and the
/// edit both see the text read there, so a decline writes nothing.
fn write(paths: &Paths, fl: Flavour, culture: &Culture, plan: &Plan) -> Result<Written, Theirs> {
    let mut got = None;
    let locked = configfile::change(paths, fl, |cfg| {
        // the answer's read has to be one this side can build
        if payload(paths, fl, culture).is_err() {
            return Ok(false);
        }
        let r = phonesave::edit(cfg, &plan.changes, Utc::now(), fl, Zone::Local);
        let write = r.as_ref().is_ok_and(|e| e.changed);
        got = Some(r);
        Ok(write)
    });
    let refused = |code, error: &str, why: &str, messages| {
        Ok(Written::Refused {
            code,
            error: error.to_string(),
            why: why.to_string(),
            messages,
        })
    };
    match locked {
        Ok(()) => {}
        Err(ChangeError::Theirs) => return Err(Theirs),
        Err(e @ ChangeError::Busy) => {
            let line = format!("config.json is busy - {e}; nothing saved, try again");
            let messages = vec![json!({"text": line, "tone": "warn", "code": null})];
            return refused("config-busy", "config.json is busy", &line, messages);
        }
        Err(e) => return refused("refused", &e.to_string(), "", Vec::new()),
    }
    match got {
        Some(Ok(e)) => Ok(Written::Done(e)),
        Some(Err(phonesave::Stop::Refused { error, msg, why })) => {
            let messages = msg.iter().map(yellow).collect();
            // `why` is the line without what was typed
            let why = if msg.is_some() { why } else { String::new() };
            refused("refused", &error, &why, messages)
        }
        Some(Err(phonesave::Stop::Theirs(_))) | None => Err(Theirs),
    }
}

/// What a save leaves to do, in PowerShell's order. The last Yellow line of
/// it, if any.
fn after(paths: &Paths, fl: Flavour, culture: &Culture, seams: &Seams, due: &Due) -> Option<Msg> {
    if *due == Due::default() {
        return None;
    }
    with_sender(paths, fl, culture, seams, |sender, env| {
        let mut warn = None;
        if due.held_summary
            && let Some(Err(why)) = sender.held_summary_said(&mut Carry::default())
        {
            warn = Some(phonesave::held_not_sent(&scrub(&why)));
        }
        if let Some(cursor) = due.cursor
            && let Err(e) = reset(sender, env, cursor)
        {
            warn = Some(phonesave::cursor_not_reset(&e.to_string()));
        }
        match due.listen_always {
            Some(true) => {
                if start_standing(sender)
                    && std::env::var_os("CHATQ_WATCHER").is_none_or(|v| v != "1")
                    && !env.watcher_alive()
                {
                    env.start_watcher();
                }
            }
            // [Stop-ChatqReplyStanding](src/phone-down.ps1)
            Some(false) if paths.replies().exists() => {
                let _ = replystate::use_state(paths, 0.0, env.now(), fl, env.zone(), |st| {
                    st.standing = false;
                });
            }
            _ => {}
        }
        warn
    })
}

/// [Reset-ChatqReplyCursor](src/phone.ps1).
fn reset(sender: &Sender, env: &dyn Env, cursor: Cursor) -> Result<(), replystate::Error> {
    let now = env.now();
    replystate::use_state(
        sender.paths,
        0.0,
        now,
        sender.fl,
        env.zone(),
        |st| match cursor {
            Cursor::Close => st.close_cursor(now),
            Cursor::Back => st.reset_cursor(now),
        },
    )
}

/// The window's `devices`: one GET to Join, with the typed key or the saved
/// one.
fn devices(req: &Request, paths: &Paths, seams: &Seams) -> Result<Answer, Theirs> {
    let fl = req.fl;
    let typed = req.rest.get("key").and_then(Value::as_str).unwrap_or("");
    let typed = typed.trim();
    let key = if typed.is_empty() {
        if config_theirs(paths, fl) {
            return Err(Theirs);
        }
        let cfg = read_config(&paths.config(), fl);
        let saved = get(get(Some(&cfg), "join"), "apiKey");
        saved
            .filter(|v| truthy(get(Some(v), "value")))
            .and_then(|v| secret::unprotect(Some(v)))
            .map(|k| k.to_string())
            .unwrap_or_default()
    } else {
        phonesave::join_paste(typed).key
    };
    let mut out = Answer::new();
    out.set("devices", json!([]));
    if key.trim().is_empty() {
        out.refuse("no-key", "no Join API key");
        return Ok(out);
    }
    let body = match ask_join(&joindevices::list_url(&key), seams) {
        Ok(body) => body,
        // a firewall refused this exe the connect, which lets PowerShell out
        Err(Fail::Forbidden) => return Err(Theirs),
        Err(fail) => {
            let code = if fail == Fail::Timeout {
                "join-timeout"
            } else {
                "join-unreachable"
            };
            out.refuse(code, &format!("could not reach Join: {}", fail.text()));
            return Ok(out);
        }
    };
    match joindevices::parse(&body) {
        Ok(list) => {
            let rows: Vec<Value> = list
                .iter()
                .map(|d| json!({"id": d.id, "name": d.name, "model": d.model, "type": d.kind}))
                .collect();
            out.set("devices", json!(rows));
        }
        Err(r) => out.refuse(r.code, &r.error),
    }
    Ok(out)
}

/// The GET, or a test's own server or refusal. `url` holds the key.
fn ask_join(url: &str, seams: &Seams) -> Result<String, Fail> {
    if seams.connect_forbidden {
        return crate::http::get_forbidden(url);
    }
    match (&seams.join_base, url.strip_prefix(JOIN_HOST)) {
        (Some(base), Some(rest)) => crate::http::get_within(&format!("{base}{rest}"), JOIN_WAIT),
        _ => crate::http::get_within(url, JOIN_WAIT),
    }
}
