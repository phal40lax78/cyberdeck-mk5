//! What chatnotify does beyond reading its switches: the save, the pairing
//! steps, the test alert, the device list and the status lines. For chatq-cli,
//! which prints what comes back. Every write is the setup window's and the
//! phone's own function; this puts them in the shell command's order.
//!
//! The keys, the token, the topic, the command and the pairing link are
//! secrets: in nothing returned here but the reply relay and server the user
//! set, which the status names as [chatnotify] always has.
//!
//! [chatnotify]: src/thin.ps1

use crate::VERSION;
use crate::claudecli;
use crate::http::Fail;
use crate::outboxcli::config_theirs;
use crate::paircli::{NO_WATCHER, scrub, send_test, watcher_there, with_sender};
use crate::phonecli::{self, UNREADABLE, ask_join, unparseable};
use crate::seams::Seams;
use crate::sys;
use chatq_core::askchange::{self, Line};
use chatq_core::askhook::config::{ask_config, max_mode};
use chatq_core::askplugin;
use chatq_core::config::read_config;
use chatq_core::configfile::{self, ChangeError};
use chatq_core::culture::Culture;
use chatq_core::json::{get, to_ps_string, truthy};
use chatq_core::launch::{hooks_exe, stable_path};
use chatq_core::paths::Paths;
use chatq_core::permit::Where;
use chatq_core::permitclifile;
use chatq_core::phonechange::Changes;
use chatq_core::phonesave::{self, Due, Edited};
use chatq_core::replyconfig::{self, ReplyConfig};
use chatq_core::replystate;
use chatq_core::time::{Flavour, Instant, Zone, date_of_in};
use chatq_core::{
    fsx, gates, joindevices, pairing, permitlive, permitrun, phonesetup, pushconf, runlive, secret,
};
use chatq_send::gate::phone_buttons;
use chatq_send::held::held_items;
use chatq_send::pairing::{self as flows, By, start_standing};
use chatq_send::{Carry, Env, Sender};
use chrono::Utc;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub use chatq_send::pairing::{Done, Refused};

const DOT: &str = "\u{b7}";

fn line(tone: &'static str, text: impl Into<String>) -> Line {
    Line {
        text: text.into(),
        tone,
        code: None,
    }
}

fn dim(text: impl Into<String>) -> Line {
    line("dim", text)
}

fn warn(text: impl Into<String>) -> Line {
    line("warn", text)
}

/// A line to type or to act on.
fn hint(text: impl Into<String>) -> Line {
    line("code", text)
}

/// What a save said. `refused`: nothing, or not all of it, was saved.
pub struct Saved {
    pub lines: Vec<Line>,
    pub changed: bool,
    pub refused: bool,
}

/// An answer to the waiting pairing.
#[derive(Clone)]
pub struct Candidate {
    pub id: String,
    pub label: String,
    pub code: String,
}

/// The waiting pairing as config.json and replies.json have it now.
pub struct Waiting {
    /// None: paired, or over
    pub until: Option<Instant>,
    pub paired: bool,
    pub phone: String,
    pub trusted: bool,
    pub candidates: Vec<Candidate>,
}

/// The test alert: what each channel did, and whether any took it.
pub struct Tested {
    pub report: Vec<String>,
    pub sent: bool,
    pub error: String,
    /// quiet hours are on now
    pub quiet: bool,
    /// the alert carries a reply link
    pub links: bool,
}

pub struct Notify {
    pub paths: Paths,
    pub fl: Flavour,
    culture: Culture,
    seams: Seams,
}

impl Notify {
    pub fn new(root: &str, fl: Flavour, culture: Option<&str>) -> Notify {
        // first, so a watcher started from here inherits neither
        sys::set_env("CHATQ_OVERLAY", None);
        sys::set_env("PSExecutionPolicyPreference", None);
        Notify {
            paths: Paths::new(root),
            fl,
            culture: culture
                .and_then(Culture::from_arg)
                .unwrap_or_else(Culture::invariant),
            seams: Seams::load(),
        }
    }

    pub fn config(&self) -> Value {
        read_config(&self.paths.config(), self.fl)
    }

    fn reply(&self, cfg: &Value) -> ReplyConfig {
        replyconfig::read(cfg, Utc::now(), self.fl)
    }

    /// config.json is there and cannot be read: nothing is written over it.
    pub fn unreadable(&self) -> Option<&'static str> {
        (config_theirs(&self.paths, self.fl) || unparseable(&self.paths, self.fl))
            .then_some(UNREADABLE)
    }

    fn with<T>(&self, run: impl FnOnce(&Sender, &dyn Env) -> T) -> T {
        with_sender(
            &self.paths,
            self.fl,
            &self.culture,
            &self.seams,
            |sender, env| run(sender, env),
        )
    }

    fn with_setup<R>(&self, f: impl FnOnce(&askplugin::Setup, askplugin::Cli) -> R) -> R {
        let cfg = self.config();
        let want = askplugin::wanted(&cfg, askplugin::saver_on(&self.paths), self.fl);
        phonecli::claude(&self.paths, self.fl).with_setup(&self.paths, Utc::now(), want, f)
    }

    /// Saves `changes`, the question hook
    /// (`manual`: a hook the user adds) and `ask_wait` among them.
    pub fn save(&self, mut changes: Changes, manual: bool, ask_wait: Option<u32>) -> Saved {
        let mut saved = Saved {
            lines: Vec::new(),
            changed: false,
            refused: false,
        };
        if let Err(why) = self.write(&mut saved, &mut changes, manual, ask_wait) {
            saved.lines.push(warn(why));
            saved.refused = true;
        }
        saved
    }

    fn write(
        &self,
        saved: &mut Saved,
        changes: &mut Changes,
        manual: bool,
        ask_wait: Option<u32>,
    ) -> Result<(), String> {
        let (paths, fl) = (&self.paths, self.fl);
        if let Some(why) = self.unreadable() {
            return Err(why.into());
        }
        let ask = changes.ask.take();
        // a block no key can be added to, before the first write
        let cfg = self.config();
        for (wanted, block) in [
            (ask.is_some() || ask_wait.is_some(), "ask"),
            (changes.permit_chats.is_some(), "permit"),
        ] {
            if wanted && !askchange::block_fits(&cfg, block) {
                return Err(format!(
                    "config.json's {block} is no block of settings - left as it is"
                ));
            }
        }
        let mut got: Option<Result<Edited, phonesave::Stop>> = None;
        let locked = configfile::change(paths, fl, |cfg| {
            if changes.is_empty() {
                return Ok(false);
            }
            let r = phonesave::edit(cfg, changes, Utc::now(), fl, Zone::Local);
            let write = r.as_ref().is_ok_and(|e| e.changed);
            got = Some(r);
            Ok(write)
        });
        match locked {
            Ok(()) => {}
            Err(e @ ChangeError::Busy) => {
                return Err(format!(
                    "config.json is busy - {e}; nothing saved, try again"
                ));
            }
            Err(e) => return Err(e.to_string()),
        }
        let edited = match got {
            None => None,
            Some(Ok(e)) => Some(e),
            Some(Err(phonesave::Stop::Theirs(why))) => {
                return Err(format!("config.json holds {why} - nothing saved"));
            }
            Some(Err(phonesave::Stop::Refused { error, msg, .. })) => {
                return Err(msg.map_or(error, |m| m.text));
            }
        };
        let mut due = Due::default();
        if let Some(e) = edited {
            saved.lines.extend(e.messages);
            saved.changed = e.changed;
            due = e.due;
        }
        saved.changed |= ask.is_some()
            || ask_wait.is_some()
            || changes.permit_chats.is_some()
            || changes.permit_in.is_some();
        if changes.off {
            return Ok(());
        }
        if due.held_summary {
            self.with(
                |sender, _| match sender.held_summary_said(&mut Carry::default()) {
                    Some(Ok(())) => saved
                        .lines
                        .push(line("ok", "what quiet hours held went as one summary")),
                    Some(Err(why)) => saved
                        .lines
                        .push(warn(phonesave::held_not_sent(&scrub(&why)).text)),
                    None => {}
                },
            );
        }
        if let Some(minutes) = ask_wait {
            saved
                .lines
                .extend(self.with_setup(|s, _| askchange::set_ask_wait(s, minutes))?);
        }
        if let Some(on) = ask {
            let said = self.with_setup(|s, c| {
                if on && manual {
                    askchange::set_ask_manual(s, c, &self.manual_command())
                } else {
                    askchange::set_ask(s, c, on)
                }
            })?;
            saved.lines.extend(said);
        }
        if let Some(on) = changes.permit_chats {
            let said = self.with_setup(|s, c| askchange::set_permit_chats(s, c, on))?;
            saved.lines.extend(said);
        }
        // an approval turned off stays off where a hook file will not write
        if changes.permit_chats.is_some() || changes.permit_in.is_some() {
            saved.lines.extend(self.hook_files());
        }
        self.with(|sender, env| {
            if let Some(cursor) = due.cursor
                && let Err(e) = phonecli::reset(sender, env, cursor)
            {
                saved
                    .lines
                    .push(warn(phonesave::cursor_not_reset(&e.to_string()).text));
            }
            let listen = due.listen_always.or_else(|| {
                changes
                    .listen
                    .filter(|_| changes.permit_chats.is_some() || ask.is_some())
            });
            match listen {
                Some(true) => {
                    if start_standing(sender) && !env.watcher_alive() {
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
        });
        Ok(())
    }

    /// The PermissionRequest hook `-Ask on -Manual` prints.
    fn manual_command(&self) -> String {
        let exe = hooks_exe(&self.paths, VERSION, Utc::now());
        manual_hook(exe.as_deref(), &self.paths)
    }

    fn cli_homes(&self) -> (PathBuf, PathBuf) {
        let home = claudecli::home(&self.paths.root);
        let of = |var: &str, dir: &str| {
            std::env::var_os(var)
                .filter(|v| !v.is_empty())
                .map_or_else(|| Path::new(&home).join(dir), PathBuf::from)
        };
        (of("CODEX_HOME", ".codex"), of("COPILOT_HOME", ".copilot"))
    }

    fn with_hook_files<R>(&self, f: impl FnOnce(&permitclifile::Ctx) -> R) -> R {
        let (codex, copilot) = self.cli_homes();
        let exe = hooks_exe(&self.paths, VERSION, Utc::now());
        f(&permitclifile::Ctx {
            codex_home: &codex,
            copilot_home: &copilot,
            root: &self.paths.root,
            exe: exe.as_deref(),
            fl: self.fl,
        })
    }

    /// Codex's and Copilot CLI's hook files as
    /// config.json now has them.
    fn hook_files(&self) -> Vec<Line> {
        let cfg = self.config();
        let mut backed = Vec::new();
        let synced = self.with_hook_files(|ctx| permitclifile::sync(ctx, &cfg, None, &mut backed));
        synced
            .lines
            .into_iter()
            .map(|l| Line {
                text: l.text,
                tone: l.tone,
                code: l.code,
            })
            .collect()
    }

    /// `-Confirm <code>`: the phone's name, and whether the push that says so
    /// went.
    pub fn confirm_code(&self, code: &str) -> Result<Done, Refused> {
        self.with(|s, _| flows::confirm(s, &mut Carry::default(), By::Code(code), false))
    }

    pub fn confirm_id(&self, id: &str) -> Result<Done, Refused> {
        self.with(|s, _| flows::confirm(s, &mut Carry::default(), By::Id(id), false))
    }

    pub fn confirm_trusted(&self) -> Option<Result<Done, Refused>> {
        self.with(|s, _| flows::confirm_trusted(s, &mut Carry::default(), false))
    }

    pub fn forget(&self) -> Result<Done, Refused> {
        self.with(|s, _| flows::forget(s))
    }

    pub fn cancel(&self) -> Result<Done, Refused> {
        self.with(|s, _| flows::cancel(s))
    }

    /// A pairing started, by push or QR code. The second is the line to say
    /// where no watcher came up to read the phone's answer.
    pub fn pair(&self, qr: bool) -> (Result<Done, Refused>, Option<String>) {
        with_sender(
            &self.paths,
            self.fl,
            &self.culture,
            &self.seams,
            |s, env| {
                let got = flows::start(s, &mut Carry::default(), qr, false);
                let none = (got.is_ok() && !watcher_there(env))
                    .then(|| format!("cannot start the watcher: {NO_WATCHER}"));
                (got, none)
            },
        )
    }

    pub fn qr_plan(&self) -> pairing::Plan {
        let host = Where::from_os().machine;
        pairing::qr_plan(&self.config(), &host, Utc::now(), self.fl)
    }

    pub fn waiting(&self) -> Waiting {
        let cfg = self.config();
        let now = Utc::now();
        let rc = self.reply(&cfg);
        let state = replystate::read(&self.paths.replies(), self.fl, Zone::Local).ok();
        let candidates = match (&rc.pair_id, &state) {
            (Some(id), Some(st)) => st.waiting_candidates(id),
            _ => Vec::new(),
        };
        Waiting {
            until: rc.pair_id.as_ref().and(rc.pair_until),
            paired: rc.paired,
            phone: phone_name(&cfg),
            trusted: pairing::trusted(&cfg, now, self.fl),
            candidates: candidates
                .into_iter()
                .map(|c| Candidate {
                    id: c.id,
                    label: c.label,
                    code: c.code,
                })
                .collect(),
        }
    }

    fn quiet_now(&self, cfg: &Value) -> Option<(gates::QuietHours, gates::QuietNow)> {
        let q = gates::quiet_hours(cfg)?;
        let n = gates::quiet_now(&q, Utc::now(), Zone::Local);
        Some((q, n))
    }

    pub fn test(&self) -> Tested {
        let got = self.with(|s, _| send_test(s, &mut Carry::default()));
        let cfg = self.config();
        Tested {
            report: got.report.iter().map(|l| scrub(l)).collect(),
            sent: got.sent,
            error: scrub(&got.last_error.unwrap_or_default()),
            quiet: self.quiet_now(&cfg).is_some_and(|(_, n)| n.inside),
            links: self.reply(&cfg).links,
        }
    }

    /// `-Devices`: the Join account's, asked with `typed` or the saved key.
    /// The Err is the line to say, without a key.
    pub fn devices(&self, typed: &str) -> Result<Vec<joindevices::Device>, String> {
        let typed = typed.trim();
        let key = if typed.is_empty() {
            let cfg = self.config();
            get(get(Some(&cfg), "join"), "apiKey")
                .filter(|v| truthy(get(Some(v), "value")))
                .and_then(|v| secret::unprotect(Some(v)))
                .map(|k| k.to_string())
                .unwrap_or_default()
        } else {
            phonesave::join_paste(typed).key
        };
        if key.trim().is_empty() {
            return Err(
                "no Join key - chatnotify -Devices -ApiKey <key>, or save one first".into(),
            );
        }
        let body = ask_join(&joindevices::list_url(&key), &self.seams)
            .map_err(|f: Fail| scrub(&format!("could not reach Join: {}", f.text())))?;
        joindevices::parse(&body).map_err(|r| scrub(&r.error))
    }

    /// reply.trustJoin is on.
    pub fn trust_join(&self) -> bool {
        pairing::trust_join(&self.config())
    }

    /// reply.relay, which a pairing's lines name.
    pub fn relay(&self) -> Option<String> {
        self.reply(&self.config()).relay
    }

    /// For a PC that can reach a phone and is paired with
    /// none.
    pub fn pair_hint(&self) -> Option<&'static str> {
        let cfg = self.config();
        let rc = self.reply(&cfg);
        if !pairing::link_channel(&cfg)
            || rc.paired
            || rc.pair_until.is_some()
            || (rc.chosen && !rc.wanted)
        {
            return None;
        }
        Some("taps on alerts open nothing until the phone is paired - chatnotify -Pair")
    }

    /// Replies are on and no phone is paired or being paired.
    pub fn needs_pairing(&self) -> bool {
        let rc = self.reply(&self.config());
        rc.wanted && !rc.paired && rc.pair_until.is_none()
    }

    fn overlay_off(&self) -> &'static str {
        if fsx::lock_held(Path::new(&self.paths.data).join("overlay.lock").as_path()) {
            ""
        } else {
            " - the overlay is not running, so none go now (cyberdeck)"
        }
    }

    /// chatnotify with nothing to change: every setting, a line each.
    pub fn status(&self) -> Vec<Line> {
        let cfg = self.config();
        let c = Some(&cfg);
        let text = |v: Option<&Value>| to_ps_string(v);
        let mut out = Vec::new();
        let mut any = false;
        let join = get(c, "join");
        if truthy(join) && truthy(get(join, "apiKey")) {
            any = true;
            out.push(dim(format!(
                "Join on {DOT} device {}",
                text(get(join, "device"))
            )));
        }
        let ntfy = get(c, "ntfy");
        if truthy(ntfy) && truthy(get(ntfy, "topic")) {
            any = true;
            let server = get(ntfy, "server");
            let server = if truthy(server) {
                text(server)
            } else {
                "https://ntfy.sh".into()
            };
            out.push(dim(format!("ntfy on {DOT} {server}")));
        }
        if truthy(get(c, "command")) {
            let links = if permitrun::command_links(&cfg) {
                format!(" {DOT} carries the reply link, as a phone channel")
            } else {
                String::new()
            };
            out.push(dim(format!("command on{links}")));
        }
        if pushconf::ready(&cfg) {
            any = true;
            let who: Vec<String> = pushconf::subs(&cfg)
                .iter()
                .map(|s| {
                    if s.name.is_empty() {
                        "a phone".to_string()
                    } else {
                        s.name.clone()
                    }
                })
                .collect();
            out.push(dim(format!("push on {DOT} {} (-Push off)", who.join(", "))));
        } else {
            out.push(dim("push off - turned on from the reply page on the phone"));
        }
        let toast = if get(c, "toast") == Some(&Value::Bool(false)) {
            "off"
        } else {
            "on"
        };
        let minutes = runlive::quiet_minutes(&cfg).unwrap_or(5.0);
        let quiet = if minutes != 0.0 {
            format!("{minutes} min")
        } else {
            "off".into()
        };
        out.push(dim(format!(
            "toast {toast} {DOT} phone quiet while at the PC: {quiet}"
        )));
        if let Some(v) = get(c, "phoneEvents").filter(|v| !v.is_null()) {
            out.push(dim(format!(
                "the phone gets: {} (and tests and replies)",
                list(v).join(", ")
            )));
        }
        let again = match gates::reping_minutes(&cfg) {
            0 => "said once (-Reping 15..720 says it again)".to_string(),
            m => format!("said again after {m} min, and once more {m} min later"),
        };
        out.push(dim(format!("a needs input nobody answers: {again}")));
        out.push(dim(format!(
            "chats you run yourself: {}",
            self.live_text(&cfg, minutes)
        )));
        self.extras(&cfg, &mut out);
        self.replies(&cfg, &mut out);
        if any {
            out.push(dim("chatnotify -Test sends one"));
        } else {
            out.push(dim("no phone alerts yet - Join or ntfy:"));
            if cfg!(windows) {
                out.push(hint("    chatnotify -Setup                                           all of it in a window"));
            }
            out.push(hint("    chatnotify -ApiKey <key> -Device <device id | group.phone>   (https://joinjoaomgcd.appspot.com, Join API)"));
            out.push(dim("      the key, or the push URL in quotes - PowerShell stops at the & in a bare one"));
            out.push(hint("    chatnotify -Ntfy <long random topic>                        (https://ntfy.sh, free)"));
        }
        out
    }

    fn live_text(&self, cfg: &Value, minutes: f64) -> String {
        if !phonesetup::live_alerts_on(cfg) {
            return "off - only what chatq runs reaches the phone".into();
        }
        let present = phonesetup::while_present(cfg);
        if minutes <= 0.0 && !present {
            return "on, but quiet minutes is 0 - you never count as away, so none go".into();
        }
        if !cfg!(windows) {
            return "on - but only the Windows overlay sends them".into();
        }
        let when = if present {
            "even while you use this PC".to_string()
        } else {
            format!("while you are away {minutes} min")
        };
        format!(
            "on - waiting on you or finished, {when}{}",
            self.overlay_off()
        )
    }

    /// The extras' status lines.
    fn extras(&self, cfg: &Value, out: &mut Vec<Line>) {
        let c = Some(cfg);
        let overlay = |on: bool| match on {
            false => "",
            true if !cfg!(windows) => " - only the Windows overlay checks",
            true => self.overlay_off(),
        };
        let usage = get(c, "usage");
        let alerts = get(usage, "alerts") != Some(&Value::Bool(false));
        let reset = get(usage, "reset") != Some(&Value::Bool(false));
        let at: Vec<String> = phonesetup::thresholds(cfg)
            .iter()
            .map(|n| format!("{n}%"))
            .collect();
        let said = if alerts {
            format!("at {} (the overlay checks)", at.join(", "))
        } else {
            "heads-ups off".into()
        };
        out.push(dim(format!(
            "usage    {said}{} {DOT} resets {}",
            overlay(alerts),
            if reset { "on" } else { "off" }
        )));
        if (alerts || reset) && !gates::phone_event(cfg, "usage") {
            out.push(warn(
                "    usage heads-ups are on, but 'usage' is not among the phone's events",
            ));
        }
        let (tasks, seconds) = phonesetup::task_config(cfg);
        let said = if tasks {
            format!("over {seconds} s (the overlay sends)")
        } else {
            "off".into()
        };
        out.push(dim(format!("tasks    {said}{}", overlay(tasks))));
        let held = held_items(&self.paths.held(), self.fl, Zone::Local).unwrap_or_default();
        let quiet = self.quiet_now(cfg);
        if let Some((q, now)) = &quiet {
            let through = if q.urgent.is_empty() {
                "nothing comes through".to_string()
            } else {
                format!("{} comes through", q.urgent.join(", "))
            };
            let mut t = format!("quiet    {} {DOT} {through}", q.text);
            if now.inside {
                t.push_str(&format!(
                    " {DOT} now until {} {DOT} {} held",
                    hh_mm(now.until),
                    held.len()
                ));
            }
            out.push(dim(t));
        }
        if let Some(first) = held.first()
            && !quiet.as_ref().is_some_and(|(_, n)| n.inside)
        {
            let since = date_of_in(get(Some(first), "at"), self.fl, Zone::Local)
                .map(hh_mm)
                .unwrap_or_default();
            out.push(warn(format!(
                "    {} held since {since} - the summary goes with the next alert",
                held.len()
            )));
        }
        let join = get(c, "join");
        let say = get(join, "say").filter(|v| !v.is_null()).map(list);
        if let Some(say) = say.filter(|l| !l.is_empty()) {
            let lang = get(join, "sayLanguage");
            let lang = if truthy(lang) {
                to_ps_string(lang)
            } else {
                "auto".into()
            };
            out.push(dim(format!(
                "voice    {} {DOT} language {lang}",
                say.join(", ")
            )));
        }
    }

    /// The replies line and everything a phone's answer can do.
    fn replies(&self, cfg: &Value, out: &mut Vec<Line>) {
        let (now, fl) = (Utc::now(), self.fl);
        let state = replystate::read(&self.paths.replies(), fl, Zone::Local).ok();
        let status =
            phonesetup::status_line(cfg, state.as_ref(), fl, Zone::Local, now, &self.culture);
        out.push(dim(format!("replies from the phone: {status}")));
        if let Some(h) = self.pair_hint() {
            out.push(warn(format!("  {h}")));
        }
        let rc = self.reply(cfg);
        if let (Some(id), Some(st)) = (&rc.pair_id, &state) {
            for p in st.waiting_candidates(id) {
                let at =
                    p.at.map(|t| format!(" at {}", hh_mm(t)))
                        .unwrap_or_default();
                let digits: String = p.code.chars().filter(char::is_ascii_digit).collect();
                out.push(hint(format!(
                    "  {} answered{at} - code {}   chatnotify -Confirm {digits}",
                    p.label, p.code
                )));
            }
        }
        let cap = max_mode(cfg);
        if rc.wanted && cap != "keep" {
            out.push(dim(format!("  a reply runs a job in {cap} at most")));
        }
        let ntfy = get(Some(cfg), "ntfy");
        let server = to_ps_string(get(ntfy, "server"));
        let shown = rc.links
            && truthy(ntfy)
            && (server.is_empty()
                || server
                    .get(..8)
                    .is_some_and(|s| s.eq_ignore_ascii_case("https://")));
        let buttons = if !phone_buttons(cfg) {
            "off (-Buttons on)"
        } else if shown {
            "on (-Buttons off)"
        } else {
            "on, but none show - they need ntfy over https and a paired phone"
        };
        out.push(dim(format!("buttons on the ntfy notification: {buttons}")));
        out.push(dim(format!(
            "permissions from the phone: {}",
            self.permit_text(cfg, &rc)
        )));
        self.hooks_text(cfg, &rc, out);
        if rc.wanted {
            let on = |b: bool| if b { "on" } else { "off" };
            let mut parts = vec![
                format!("whole answers {}", on(rc.full)),
                format!("board and new chats {}", on(rc.compose)),
                format!(
                    "listen {}",
                    if rc.listen {
                        "always"
                    } else {
                        "while an alert is out"
                    }
                ),
            ];
            if !rc.tunnel.is_empty() {
                parts.push(format!("VS Code tunnel {}", rc.tunnel));
            }
            if let Some(r) = &rc.relay {
                parts.push(format!("relay {r}"));
            }
            out.push(dim(format!("  {}", parts.join(&format!(" {DOT} ")))));
            if rc.compose && !rc.listen {
                out.push(dim("  the board reaches the PC only while an alert is out - chatnotify -Listen always for any time"));
            }
        }
    }

    /// The permission buttons' status line.
    fn permit_text(&self, cfg: &Value, rc: &ReplyConfig) -> String {
        let p = permitrun::config(cfg, self.fl);
        if !p.on {
            return "off - a run that needs one stops as needs input".into();
        }
        if !rc.links {
            return "on, but no phone is paired - runs deny as before".into();
        }
        let names = if p.tools.len() > 3 {
            format!("{}, ...", p.tools[..3].join(", "))
        } else {
            p.tools.join(", ")
        };
        let mut s = format!(
            "on - {names} asked on the phone, {} min to answer",
            p.wait_minutes
        );
        if self.paths.permit_dir().join("bridge-failed.json").exists() {
            s.push_str(" - the last run could not start the bridge, see data/logs/permit.log");
        }
        s
    }

    /// The approvals in the user's own chats, Claude Code's, Codex's and
    /// Copilot CLI's, and the questions.
    fn hooks_text(&self, cfg: &Value, rc: &ReplyConfig, out: &mut Vec<Line>) {
        let ask = ask_config(cfg, self.fl);
        let want = askplugin::wanted(cfg, askplugin::saver_on(&self.paths), self.fl);
        let chats = permitlive::chosen(cfg).unwrap_or(true);
        let permits = self.with_setup(|s, _| s.want.at(&s.site).permits);
        let approvals = if !chats {
            "off - you answer at the PC".to_string()
        } else if !rc.links {
            "on, but no phone is paired - you answer at the PC".into()
        } else if !permits {
            "on, but chatqd is not in use here - you answer at the PC".into()
        } else {
            format!(
                "on - the phone can allow or deny for {} min, the PC's prompt stays",
                ask.wait_minutes
            )
        };
        out.push(dim(format!("approvals in your own chats: {approvals}")));
        let tools = permitclifile::chats_in(cfg);
        if !tools.is_empty() {
            let names: Vec<&str> = tools.iter().map(|t| t.name()).collect();
            let names = names.join(" and ");
            let missing = self.with_hook_files(|ctx| {
                tools.iter().any(|t| {
                    !std::fs::read(ctx.file(*t))
                        .is_ok_and(|b| String::from_utf8_lossy(&b).contains("permit-hook"))
                })
            });
            let said = if !chats {
                format!("set for {names}, off with -PermitChats - you answer at the PC")
            } else if missing {
                let words: Vec<&str> = tools.iter().map(|t| t.word()).collect();
                format!(
                    "set for {names}, but the hook is not in place - chatnotify -PermitIn {}",
                    words.join(",")
                )
            } else {
                format!("on for {names} while you are away")
            };
            out.push(dim(format!("in Codex and Copilot CLI chats: {said}")));
        }
        let question = if !ask.on {
            let dir = Path::new(&self.paths.data).join("claude-plugin");
            if !ask.manual && !want.checkpoint && !want.saver && !want.permits && dir.exists() {
                "off, but the plugin chatq-ask may still be installed - chatnotify -Ask off again"
                    .to_string()
            } else {
                "off - the phone shows them, you answer at the PC".into()
            }
        } else if !rc.links {
            "on, but no phone is paired - you answer at the PC".into()
        } else {
            self.question_on(ask.manual, ask.wait_minutes)
        };
        out.push(dim(format!("questions from the phone: {question}")));
    }

    fn question_on(&self, manual: bool, minutes: impl std::fmt::Display) -> String {
        let (hook, home) = self.with_setup(|s, c| {
            (
                askplugin::hook_state(s, manual, c),
                s.claude_home.to_string_lossy().into_owned(),
            )
        });
        if hook.blocked {
            return "on, but your Claude Code policy allows only managed hooks - you answer at the PC"
                .into();
        }
        if !hook.installed {
            let flag = if manual { " -Manual" } else { "" };
            return format!("on, but the hook is not installed - chatnotify -Ask on{flag}");
        }
        if hook.stale {
            return "on, but the hook points at an old copy - chatnotify -Ask on".into();
        }
        let mut s = format!("on - the phone can answer them for {minutes} min");
        if manual {
            s.push_str(" (a hook you added)");
        } else {
            s.push_str(&format!(" (plugin chatq-ask, {home})"));
        }
        // the last answer from the phone that did not land, in the last day
        let missed = fsx::read_json_raw(&self.paths.ask_dir().join("missed.json"), self.fl)
            .and_then(|(_, t)| t.value)
            .and_then(|v| date_of_in(get(Some(&v), "at"), self.fl, Zone::Local))
            .filter(|at| *at >= Utc::now() - chrono::TimeDelta::days(1));
        if let Some(at) = missed {
            s.push_str(&format!(
                " - the last answer from the phone did not land ({}), see data/logs/replies.log",
                hh_mm(at)
            ));
        }
        s
    }
}

/// reply.phone, the name the paired phone gave.
fn phone_name(cfg: &Value) -> String {
    to_ps_string(get(replyconfig::reply_block(cfg), "phone"))
}

/// `@($v)` as texts.
fn list(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().map(|i| to_ps_string(Some(i))).collect(),
        other => vec![to_ps_string(Some(other))],
    }
}

fn hh_mm(t: Instant) -> String {
    Zone::Local.wall(t).format("%H:%M").to_string()
}

/// The hook command for settings the user keeps by hand: as the one the
/// watcher installs, at the stable copy's path where no exe passes yet.
fn manual_hook(exe: Option<&str>, paths: &Paths) -> String {
    let stable = stable_path(paths);
    let exe = exe.map_or_else(|| stable.to_string_lossy().into_owned(), str::to_owned);
    askplugin::ask_command(&exe.replace('\\', "/"), &paths.root.replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manual_hook_runs_chatqd_and_names_no_script() {
        let paths = Paths::new("C:\\chat");
        let c = manual_hook(Some("C:\\x\\chatqd.exe"), &paths);
        assert_eq!(
            c,
            "[ -x 'C:/x/chatqd.exe' ] && exec 'C:/x/chatqd.exe' ask-hook --root 'C:/chat'; exit 0"
        );
        let c = manual_hook(None, &paths);
        assert!(
            c.contains("/bin/current/") && c.contains(" ask-hook --root "),
            "{c}"
        );
        assert!(!c.contains(".ps1"), "{c}");
    }
}
