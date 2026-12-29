//! `chatqd phone read|save|devices|ask --format 1 --root <R> [--culture <C>]`
//! (native/SPEC.md, "The phone verb"): the setup window's four ops that are
//! not pairing.
//! The request is one JSON object on stdin; the answer is one line of JSON,
//! the window's envelope. Exit 2 is not done here, said before the
//! first write or send; after one, it is never said.
//!
//! The keys, the token, the topic and the command are secrets: in no log, no
//! answer (but read's `form.command`) and no `Debug`.

use crate::USAGE;
use crate::VERSION;
use crate::claudecli::{self, Claude};
use crate::http::Fail;
use crate::outboxcli::config_theirs;
use crate::paircli::{scrub, setup_log, with_sender};
use crate::seams::Seams;
use crate::sys;
use chatq_core::askchange::{self, Line};
use chatq_core::askhook::config::ask_config;
use chatq_core::askplugin::Want;
use chatq_core::config::read_config;
use chatq_core::configfile::{self, ChangeError};
use chatq_core::culture::Culture;
use chatq_core::json::{get, truthy};
use chatq_core::launch::hooks_exe;
use chatq_core::paths::Paths;
use chatq_core::permitclifile;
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
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

/// What the request and the answer have to be.
const FORMAT: &str = "1";

const DONE: u8 = 0;
/// Refused, in words.
const SAID: u8 = 1;
/// Not done here; nothing was written or sent.
const STEP: u8 = 2;
/// Another format: nothing was written.
const OTHER: u8 = 3;

/// The request for Join's devices has a timeout of 15 s.
const JOIN_WAIT: Duration = Duration::from_secs(15);
const JOIN_HOST: &str = "https://joinjoaomgcd.appspot.com";
pub(crate) const UNREADABLE: &str = "config.json cannot be read - left as it is";

#[derive(Clone, Copy, PartialEq)]
enum Verb {
    Read,
    Save,
    Devices,
    Ask,
}

impl Verb {
    fn of(word: &str) -> Option<Verb> {
        Some(match word {
            "read" => Verb::Read,
            "save" => Verb::Save,
            "devices" => Verb::Devices,
            "ask" => Verb::Ask,
            _ => return None,
        })
    }

    fn op(self) -> &'static str {
        match self {
            Verb::Read => "read",
            Verb::Save => "save",
            Verb::Devices => "devices",
            Verb::Ask => "ask",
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
            Verb::Ask => &["on"],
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
            Verb::Ask => matches!(rest.get("on"), Some(Value::Bool(_))),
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

/// Not done here: exit 2.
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
        Verb::Ask => ask(&req, &paths),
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

/// `{ form, reply }` as it stands, or [Theirs].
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
pub(crate) fn unparseable(paths: &Paths, fl: Flavour) -> bool {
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
    // said before any decline too: such a file reads as empty, and a save
    // would write a new one over it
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
    // Codex's and Copilot CLI's hook files are read and edited in memory
    // before config.json is written: a file in doubt leaves the whole save,
    // and nothing written
    let tick = match plan.changes.permit_chats {
        Some(on) => Some(Tick::plan(paths, fl, on)?),
        None => None,
    };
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
    // from here on exit 2 is never said
    if let Some(e) = edited {
        match after(paths, fl, culture, seams, &e.due, tick.as_ref()) {
            Ok(warn) => {
                let warn = warn.or(e.warn);
                out.set("warn", warn.as_ref().map_or(Value::Null, yellow));
            }
            // the save failed here, and nothing after it is done
            Err(why) => {
                out.refuse("refused", &why);
                out.set("messages", json!([]));
                return Ok(out);
            }
        }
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

/// What the permit tick needs beside config.json: the hook files' folders,
/// the exe their entry runs, what was found before the write, and
/// `permit.chats` as it was.
struct Tick {
    codex: PathBuf,
    copilot: PathBuf,
    root: String,
    exe: Option<String>,
    fl: Flavour,
    found: permitclifile::Plan,
    was: Option<Value>,
    was_on: bool,
}

impl Tick {
    fn ctx(&self) -> permitclifile::Ctx<'_> {
        permitclifile::Ctx {
            codex_home: &self.codex,
            copilot_home: &self.copilot,
            root: &self.root,
            exe: self.exe.as_deref(),
            fl: self.fl,
        }
    }

    /// Theirs for a permit block no key can be added to, and for a hook file
    /// in doubt. Writes nothing.
    fn plan(paths: &Paths, fl: Flavour, on: bool) -> Result<Tick, Theirs> {
        let cfg = read_config(&paths.config(), fl);
        if !askchange::block_fits(&cfg, "permit") {
            return Err(Theirs);
        }
        let home = claudecli::home(&paths.root);
        let cli_home = |var: &str, dir: &str| {
            std::env::var_os(var)
                .filter(|v| !v.is_empty())
                .map_or_else(|| Path::new(&home).join(dir), PathBuf::from)
        };
        let codex = cli_home("CODEX_HOME", ".codex");
        let copilot = cli_home("COPILOT_HOME", ".copilot");
        let exe = hooks_exe(paths, VERSION, Utc::now());
        let found = permitclifile::plan(
            &permitclifile::Ctx {
                codex_home: &codex,
                copilot_home: &copilot,
                root: &paths.root,
                exe: exe.as_deref(),
                fl,
            },
            on,
            &permitclifile::chats_in(&cfg),
        )
        .map_err(|_| Theirs)?;
        Ok(Tick {
            codex,
            copilot,
            root: paths.root.clone(),
            exe,
            fl,
            found,
            was: get(get(Some(&cfg), "permit"), "chats").cloned(),
            was_on: permitclifile::chats_on(&cfg),
        })
    }

    /// The hook files as config.json now has it. Where one could not be
    /// changed for a reason not seen before the write, and the tick was being
    /// turned on, `permit.chats` and the plugin are put back, and the answer
    /// says so. A tick turned off stays off: a hook left in a file stands
    /// aside by itself, and its line names the file.
    fn sync(&self, paths: &Paths, mut said: Vec<Line>) -> Result<Vec<Line>, String> {
        let fl = self.fl;
        let cfg = read_config(&paths.config(), fl);
        let mut backed = Vec::new();
        let synced = permitclifile::sync(&self.ctx(), &cfg, Some(&self.found), &mut backed);
        said.extend(synced.lines.into_iter().map(|l| Line {
            text: l.text,
            tone: l.tone,
            code: l.code,
        }));
        let Some((_, why)) = synced.failed else {
            return Ok(said);
        };
        // no key is "on": a tick turned on always had one
        let Some(was) = self.was.as_ref().filter(|_| !self.was_on) else {
            return Ok(said);
        };
        if !permitclifile::chats_on(&cfg) {
            return Ok(said);
        }
        claude(paths, fl).with_setup(paths, Utc::now(), Want::default(), |s, c| {
            askchange::set_permit_chats(s, c, false)
        })?;
        askchange::put_back_permit_chats(paths, fl, was)?;
        let cfg = read_config(&paths.config(), fl);
        permitclifile::sync(&self.ctx(), &cfg, None, &mut backed);
        said.push(Line {
            text: format!("{why} - the approvals setting was put back as it was"),
            tone: "warn",
            code: Some("permit-in-kept"),
        });
        Ok(said)
    }
}

/// `claude` for this op, its stderr apart from the watcher's.
pub(crate) fn claude(paths: &Paths, fl: Flavour) -> Claude {
    let home = claudecli::home(&paths.root);
    Claude {
        fl,
        claude_home: claudecli::claude_home(&home),
        home,
        spool: paths.native_file("phone-ask.err"),
    }
}

/// The window's `ask`: the question hook turned on or off, with what was said
/// of it and `on` as config.json then has it.
fn ask(req: &Request, paths: &Paths) -> Result<Answer, Theirs> {
    let fl = req.fl;
    let on = req.rest.get("on") == Some(&Value::Bool(true));
    if config_theirs(paths, fl) {
        return Err(Theirs);
    }
    let mut out = Answer::new();
    let is_on = || json!(ask_config(&read_config(&paths.config(), fl), fl).on);
    // the lock is asked for once before anything, as
    // the notify config's save does
    match configfile::change(paths, fl, |_| Ok(false)) {
        Ok(()) => {}
        Err(ChangeError::Theirs) => return Err(Theirs),
        Err(e @ ChangeError::Busy) => {
            let line = format!("config.json is busy - {e}; nothing saved, try again");
            out.set(
                "messages",
                json!([{"text": line, "tone": "warn", "code": null}]),
            );
            out.set("on", is_on());
            out.refuse("config-busy", "config.json is busy");
            out.why = line;
            return Ok(out);
        }
        Err(e) => {
            out.set("messages", json!([]));
            out.refuse("refused", &e.to_string());
            return Ok(out);
        }
    }
    let cfg = read_config(&paths.config(), fl);
    if !askchange::block_fits(&cfg, "ask") {
        return Err(Theirs);
    }
    let said = claude(paths, fl).with_setup(paths, Utc::now(), Want::default(), |s, c| {
        askchange::set_ask(s, c, on)
    });
    match said {
        Ok(lines) => {
            let messages: Vec<Value> = lines
                .iter()
                .map(|l| json!({"text": scrub(&l.text), "tone": l.tone, "code": l.code}))
                .collect();
            out.set("messages", json!(messages));
            out.set("on", is_on());
        }
        Err(why) => out.refuse("fault", &why),
    }
    Ok(out)
}

/// What a save leaves to do, in order. The last Yellow line of it, if any;
/// the Err is why it stopped.
fn after(
    paths: &Paths,
    fl: Flavour,
    culture: &Culture,
    seams: &Seams,
    due: &Due,
    tick: Option<&Tick>,
) -> Result<Option<Msg>, String> {
    if *due == Due::default() && tick.is_none() {
        return Ok(None);
    }
    with_sender(paths, fl, culture, seams, |sender, env| {
        let mut warn = None;
        if due.held_summary
            && let Some(Err(why)) = sender.held_summary_said(&mut Carry::default())
        {
            warn = Some(phonesave::held_not_sent(&scrub(&why)));
        }
        // `tick` is there when the form ticked or cleared it, `due` when
        // that changes something: the hook files are read either way
        if let Some(tick) = tick {
            let mut said = Vec::new();
            if let Some(on) = due.permit_chats {
                said =
                    claude(paths, fl).with_setup(paths, Utc::now(), Want::default(), |s, c| {
                        askchange::set_permit_chats(s, c, on)
                    })?;
            }
            let said = tick.sync(paths, said)?;
            if let Some(l) = said.into_iter().rfind(|l| l.tone == "warn") {
                warn = Some(Msg {
                    text: l.text,
                    code: l.code,
                });
            }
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
            // The standing listen for the phone's board stops
            Some(false) if paths.replies().exists() => {
                let _ = replystate::use_state(paths, 0.0, env.now(), fl, env.zone(), |st| {
                    st.standing = false;
                });
            }
            _ => {}
        }
        Ok(warn)
    })
}

/// The reply cursor reset.
pub(crate) fn reset(
    sender: &Sender,
    env: &dyn Env,
    cursor: Cursor,
) -> Result<(), replystate::Error> {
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
        // a firewall refused this exe the connect: exit 2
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
pub(crate) fn ask_join(url: &str, seams: &Seams) -> Result<String, Fail> {
    if seams.connect_forbidden {
        return crate::http::get_forbidden(url);
    }
    match (&seams.join_base, url.strip_prefix(JOIN_HOST)) {
        (Some(base), Some(rest)) => crate::http::get_within(&format!("{base}{rest}"), JOIN_WAIT),
        _ => crate::http::get_within(url, JOIN_WAIT),
    }
}
