//! What Save writes into config.json for the keys the setup window sends:
//! the notify settings, the board's, the extras' and the permit's, in that
//! order. Every
//! check comes before the first edit. Nothing is read from or written to
//! disk: [edit] changes the object
//! [configfile::change](crate::configfile::change) hands it, and says what
//! is left to do after the save.
//!
//! Approvals in your own chats are not a key written here: they are set with
//! the plugin, after the save ([askchange](crate::askchange)). Ask is the
//! window's `ask` op, never part of a save.
//! Vectors: native/vectors/phone-save.json.

use crate::askchange::Line;
use crate::askhook::config::max_mode;
use crate::configfile::protect;
use crate::json::{self, eq_true, get, ieq, truthy};
use crate::pairing::{self, drop_key, key_of, object_of, set};
use crate::phonechange::Changes;
use crate::phonesetup::{channel, task_config, thresholds};
use crate::replyconfig::{self, relay_url};
use crate::time::{Flavour, Instant, Zone};
use regex::Regex;
use serde_json::{Map, Value, json};
use std::fmt;
use std::sync::LazyLock;

/// What a tunnel's name may be.
static TUNNEL_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_-]{0,59}$").expect("a pattern"));

/// A pasted Join key: a whole push URL is taken
/// apart, anything else is the key.
#[derive(Clone, PartialEq, Eq)]
pub struct JoinPaste {
    pub key: String,
    pub device: Option<String>,
    pub from_url: bool,
}

impl fmt::Debug for JoinPaste {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JoinPaste")
            .field("from_url", &self.from_url)
            .finish_non_exhaustive()
    }
}

pub fn join_paste(text: &str) -> JoinPaste {
    let t = text.trim();
    match query_value(t, &["apikey"]) {
        Some(key) => JoinPaste {
            key,
            device: query_value(t, &["deviceids", "deviceid", "devicenames"]).map(|d| unescape(&d)),
            from_url: true,
        },
        None => JoinPaste {
            key: t.to_string(),
            device: None,
            from_url: false,
        },
    }
}

/// The first `[?&]<name>=([^&\s]+)` of `t` for one of `names` (case-blind, as
/// `-match` is), the value as it stands.
fn query_value(t: &str, names: &[&str]) -> Option<String> {
    let lower = t.to_lowercase();
    // byte positions in `lower` are `t`'s when lowercasing keeps lengths, which
    // it does for every character a URL carries; else fall back to a plain scan
    if lower.len() != t.len() {
        return None;
    }
    let bytes = lower.as_bytes();
    let mut best: Option<(usize, String)> = None;
    for name in names {
        let pat = format!("{name}=");
        let mut from = 0;
        while let Some(p) = lower[from..].find(&pat) {
            let at = from + p;
            from = at + 1;
            if at == 0 || !matches!(bytes[at - 1], b'?' | b'&') {
                continue;
            }
            let v = &t[at + pat.len()..];
            let end = v
                .find(|c: char| c == '&' || c.is_whitespace())
                .unwrap_or(v.len());
            if end == 0 {
                continue;
            }
            if best.as_ref().is_none_or(|(b, _)| at < *b) {
                best = Some((at, v[..end].to_string()));
            }
            break;
        }
    }
    best.map(|(_, v)| v)
}

/// `[uri]::UnescapeDataString`: %XX bytes decoded as UTF-8, a bad escape left.
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push(h * 16 + l);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(c: u8) -> Option<u8> {
    (c as char).to_digit(16).map(|d| d as u8)
}

/// A Yellow line of the save, for the window. The text of a refused tunnel or
/// relay quotes what was typed, so it is in no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Msg {
    pub text: String,
    pub code: Option<&'static str>,
}

impl fmt::Debug for Msg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Msg")
            .field("code", &self.code)
            .finish_non_exhaustive()
    }
}

fn msg(text: impl Into<String>, code: Option<&'static str>) -> Msg {
    Msg {
        text: text.into(),
        code,
    }
}

/// What a reset of the reply cursor is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    /// `-Close`: replies went off
    Close,
    /// replies came back on
    Back,
}

/// What is left to do once config.json is saved, outside its lock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Due {
    /// quiet hours went off: what they held goes now, if anything waits
    pub held_summary: bool,
    /// approvals in your own chats were ticked (true) or cleared: after the
    /// held summary, before the cursor
    pub permit_chats: Option<bool>,
    pub cursor: Option<Cursor>,
    /// `reply.listen` was set (true: always): start or stop standing
    pub listen_always: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edited {
    /// false: config.json is not to be written
    pub changed: bool,
    /// the last Yellow line, the op's `warn`
    pub warn: Option<Msg>,
    /// every line said of the edit, in its order and colours:
    /// chatnotify prints them
    pub messages: Vec<Line>,
    pub due: Due,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Stop {
    /// the save is declined; what was not taken
    Theirs(&'static str),
    /// nothing is saved: the op's `error`, its one line, and what the log may
    /// say of it (no tunnel name or address)
    Refused {
        error: String,
        msg: Option<Msg>,
        why: String,
    },
}

impl fmt::Debug for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stop::Theirs(why) => write!(f, "Theirs({why:?})"),
            Stop::Refused { error, why, .. } => write!(f, "Refused({error:?}, {why:?})"),
        }
    }
}

fn refused(error: &str, text: impl Into<String>, code: Option<&'static str>) -> Stop {
    let text = text.into();
    Stop::Refused {
        error: error.to_string(),
        why: text.clone(),
        msg: Some(msg(text, code)),
    }
}

/// A refusal whose line quotes `typed`, which the log does not get.
fn refused_typed(error: &str, start: &str, typed: &str) -> Stop {
    Stop::Refused {
        error: error.to_string(),
        why: start.to_string(),
        msg: Some(msg(format!("{start} - not '{typed}'"), None)),
    }
}

/// Quiet hours went off, and what they held could not be sent now.
pub fn held_not_sent(err: &str) -> Msg {
    msg(
        format!("what quiet hours held did not go yet: {err} - it goes with the next alert"),
        None,
    )
}

/// The reply cursor's reset failed.
pub fn cursor_not_reset(why: &str) -> Msg {
    msg(format!("could not reset data/replies.json: {why}"), None)
}

fn protected(text: &str) -> Result<Value, Stop> {
    protect(text).map_err(|e| Stop::Refused {
        why: e.clone(),
        error: e,
        msg: None,
    })
}

/// `$o = if ($Cfg.<name>) { $Cfg.<name> } else { @{} }`: a copy to edit, or
/// None when it is not set. A value that is no object is not edited here.
fn block(cfg: &Map<String, Value>, name: &str) -> Result<Option<Map<String, Value>>, Stop> {
    let v = key_of(cfg, name)
        .and_then(|k| cfg.get(&k))
        .filter(|v| truthy(Some(v)));
    match crate::gates::unroll(v) {
        None => Ok(None),
        Some(Value::Object(m)) => Ok(Some(m.clone())),
        Some(_) => Err(Stop::Theirs("a config block that is no object")),
    }
}

fn has_truthy(obj: &Map<String, Value>, name: &str) -> bool {
    truthy(key_of(obj, name).and_then(|k| obj.get(&k)))
}

/// Set, or taken out.
fn put(obj: &mut Map<String, Value>, name: &str, v: Option<Value>) {
    match v {
        Some(v) => set(obj, name, v),
        None => {
            drop_key(obj, name);
        }
    }
}

/// The checks, all before the first edit, so a bad value saves nothing: the
/// devices to set, comma separated.
fn check(cfg: &Value, c: &Changes, fl: Flavour) -> Result<String, Stop> {
    if c.ask.is_some() {
        return Err(Stop::Theirs("a hook to install or remove"));
    }
    let key = c.api_key.as_ref().map_or("", |k| k.get());
    let from = match c.device.as_deref().filter(|d| !d.is_empty()) {
        Some(d) => Some(d.to_string()),
        None if !key.is_empty() => join_paste(key).device,
        None => None,
    };
    let mut devices: Vec<&str> = Vec::new();
    for d in from.as_deref().unwrap_or("").split(',').map(str::trim) {
        // once each, whatever the case: Join's ids are hex
        if !d.is_empty() && !devices.iter().any(|x| ieq(x, d)) {
            devices.push(d);
        }
    }
    if devices.len() > 5 {
        return Err(refused(
            "too many devices",
            format!(
                "Join reaches up to 5 devices at once, not {} - or a group: group.phone, group.android, group.all",
                devices.len()
            ),
            None,
        ));
    }
    let group = |d: &&str| d.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("group."));
    if devices.len() > 1 && devices.iter().any(group) {
        return Err(refused(
            "group in a device list",
            "a group goes alone - it reaches its devices already",
            None,
        ));
    }
    if c.say
        .as_ref()
        .is_some_and(|s| s[..] != ["none"] && !s.is_empty())
    {
        let join = get(Some(cfg), "join");
        let now = truthy(join) && truthy(get(join, "apiKey"));
        if !now && key.trim().is_empty() {
            return Err(refused(
                "no Join",
                "reading aloud is Join's - set up Join first (chatnotify -Setup, or -ApiKey)",
                Some("say-no-join"),
            ));
        }
    }
    if let Some(t) = c.tunnel.as_ref().map(|t| t.get())
        && !ieq(t, "off")
        && !TUNNEL_NAME.is_match(t)
    {
        return Err(refused_typed(
            "bad tunnel name",
            "-Tunnel takes the tunnel's name as code tunnel says it (letters, digits, - and _), or off",
            t,
        ));
    }
    if let Some(u) = c.relay.as_ref().map(|u| u.get())
        && !ieq(u, "off")
        && relay_url(u, fl).is_none()
    {
        return Err(refused_typed(
            "bad relay",
            "-Relay takes an https address with no user, ? or # in it, or off",
            u,
        ));
    }
    Ok(devices.join(","))
}

/// The config as it stands being edited.
struct Edit<'a> {
    cfg: &'a mut Map<String, Value>,
    fl: Flavour,
    now: Instant,
    zone: Zone,
    changed: bool,
    warn: Option<Msg>,
    messages: Vec<Line>,
}

impl Edit<'_> {
    fn say(&mut self, text: impl Into<String>, code: Option<&'static str>) {
        let text = text.into();
        self.messages.push(Line {
            text: text.clone(),
            tone: "warn",
            code,
        });
        self.warn = Some(msg(text, code));
    }

    /// A Green (`ok`) or DarkGray (`dim`) line.
    fn note(&mut self, tone: &'static str, text: impl Into<String>) {
        self.messages.push(Line {
            text: text.into(),
            tone,
            code: None,
        });
    }

    fn value(&self) -> Value {
        Value::Object(self.cfg.clone())
    }

    fn put(&mut self, name: &str, v: Option<Value>) {
        put(self.cfg, name, v);
        self.changed = true;
    }

    fn reply_config(&self) -> replyconfig::ReplyConfig {
        replyconfig::read_in(&self.value(), self.now, self.fl, self.zone)
    }

    fn phone_event(&self, ev: &str) -> bool {
        crate::gates::phone_event(&self.value(), ev)
    }

    fn join(&mut self, c: &Changes, device: &str) -> Result<(), Stop> {
        let mut key = c
            .api_key
            .as_ref()
            .map(|k| k.get())
            .filter(|k| !k.trim().is_empty())
            .unwrap_or("")
            .to_string();
        let paste = join_paste(&key);
        if paste.from_url && !paste.key.is_empty() {
            key = paste.key;
            self.note("dim", "took the key out of the URL you pasted");
        }
        let had = has_truthy(self.cfg, "join");
        // `$apiKey -or $device.Trim() -or ($joinExtras.Count -and $cfg.join)`
        if key.is_empty() && device.is_empty() && !(c.device_name.is_some() && had) {
            return Ok(());
        }
        let mut j = block(self.cfg, "join")?.unwrap_or_default();
        if !key.is_empty() {
            set(&mut j, "apiKey", protected(key.trim())?);
        }
        if !device.is_empty() {
            set(&mut j, "device", json!(device));
        }
        if !has_truthy(&j, "device") {
            set(&mut j, "device", json!("group.phone"));
        }
        if let Some(n) = &c.device_name {
            put(
                &mut j,
                "deviceName",
                (!n.is_empty()).then(|| json!(n.trim())),
            );
        }
        let said = (!key.is_empty() || !device.is_empty()).then(|| {
            let kept = truthy(json::get(
                key_of(&j, "apiKey").and_then(|k| j.get(&k)),
                "protected",
            ));
            format!(
                "Join saved \u{b7} device {}{}",
                json::to_ps_string(key_of(&j, "device").and_then(|k| j.get(&k))),
                if kept {
                    " \u{b7} key protected with DPAPI"
                } else {
                    ""
                }
            )
        });
        self.put("join", Some(Value::Object(j)));
        if let Some(said) = said {
            self.note("ok", said);
        }
        Ok(())
    }

    /// `-Push off`.
    fn push_off(&mut self, c: &Changes) {
        if !c.push_off {
            return;
        }
        if crate::pushconf::clear_subs(self.cfg) {
            self.changed = true;
            self.note(
                "ok",
                "push off - this PC sends to no browser now; turn it on again from the reply page",
            );
        } else {
            self.note("dim", "push was not on");
        }
    }

    fn ntfy(&mut self, c: &Changes) -> Result<(), Stop> {
        let text = |v: &Option<crate::phonechange::Hidden>| {
            v.as_ref().map(|h| h.get().to_string()).unwrap_or_default()
        };
        let (topic, server, token) = (
            text(&c.ntfy_topic),
            text(&c.ntfy_server),
            text(&c.ntfy_token),
        );
        if topic.is_empty() && server.is_empty() && token.is_empty() {
            return Ok(());
        }
        let mut n = block(self.cfg, "ntfy")?.unwrap_or_default();
        if !topic.is_empty() {
            set(&mut n, "topic", protected(topic.trim())?);
        }
        if !server.is_empty() {
            set(&mut n, "server", json!(server.trim().trim_end_matches('/')));
        }
        if !token.is_empty() {
            set(&mut n, "token", protected(token.trim())?);
        }
        let kept = key_of(&n, "server").and_then(|k| n.get(&k));
        let plain = truthy(kept)
            && !json::to_ps_string(kept)
                .get(..8)
                .is_some_and(|p| p.eq_ignore_ascii_case("https://"));
        let shown = key_of(&n, "topic")
            .and_then(|k| n.get(&k))
            .and_then(|v| crate::secret::unprotect(Some(v)))
            .filter(|t| !t.is_empty())
            .map(|t| format!("{}...", t.chars().take(3).collect::<String>()))
            .unwrap_or_default();
        let at = key_of(&n, "server").and_then(|k| n.get(&k));
        let at = if truthy(at) {
            json::to_ps_string(at)
        } else {
            "https://ntfy.sh".to_string()
        };
        self.put("ntfy", Some(Value::Object(n)));
        self.note("ok", format!("ntfy saved \u{b7} topic {shown} \u{b7} {at}"));
        if plain {
            self.say(
                "that ntfy server is not https: alerts through it carry no reply link",
                None,
            );
        }
        Ok(())
    }

    /// The command and what is said at once: links, toast, quiet minutes,
    /// reping, while present, buttons.
    fn switches(&mut self, c: &Changes) {
        if let Some(cmd) = &c.command {
            let cmd = cmd.get();
            let had = key_of(self.cfg, "command").is_some();
            let set = !cmd.trim().is_empty();
            self.put("command", set.then(|| json!(cmd)));
            if set {
                self.note("ok", "command saved - it runs on every alert");
            } else if had {
                self.note("dim", "command removed");
            }
        }
        if let Some(on) = c.command_links {
            self.put("commandLinks", Some(json!(on)));
            if !on {
                self.note(
                    "ok",
                    "the command gets no reply link - it runs on every alert, as before",
                );
            } else if has_truthy(self.cfg, "command") {
                self.note(
                    "ok",
                    "the command gets the reply link as $env:CHATQ_LINK \u{b7} on an alert that reaches the phone; at the PC it runs as before, with none",
                );
            } else {
                self.say(
                    "the command will get the reply link - no command is set yet (-Command)",
                    Some("links-no-command"),
                );
            }
        }
        if let Some(on) = c.toast {
            self.put("toast", Some(json!(on)));
            self.note("ok", format!("desktop toast {}", on_off(on)));
        }
        if let Some(q) = c.quiet_minutes {
            self.put("quietMinutes", Some(json!(q)));
            self.note(
                "ok",
                if q != 0 {
                    format!("the phone stays quiet while you used the PC in the last {q} min")
                } else {
                    "the phone is always sent to".to_string()
                },
            );
        }
        if let Some(m) = c.reping {
            self.put("repingMinutes", (m != 0).then(|| json!(m)));
            self.note(
                "ok",
                if m != 0 {
                    format!(
                        "a needs input nobody answers is said again after {m} min, and once more {m} min later"
                    )
                } else {
                    "a needs input is said once".to_string()
                },
            );
            if m != 0 && !self.phone_event("needs input") {
                self.say(
                    "the phone does not get 'needs input' alerts (-Events), so only the toast and your command repeat",
                    None,
                );
            }
        }
        if let Some(on) = c.while_present {
            self.put("phoneWhilePresent", on.then(|| json!(true)));
            self.note(
                "ok",
                if on {
                    "the phone is sent to at the PC too, as soon as it happens"
                } else {
                    "the phone is sent to once you are away"
                },
            );
        }
        if let Some(on) = c.buttons {
            self.put("phoneButtons", (!on).then(|| json!(false)));
            if !on {
                self.note(
                    "ok",
                    "buttons on the ntfy notification off - a tap opens the reply page, as before",
                );
                return;
            }
            self.note(
                "ok",
                "buttons on the ntfy notification on - a button opens the reply page with its answer ready; you tap it there",
            );
            let value = self.value();
            let ntfy = get(Some(&value), "ntfy");
            let server = json::to_ps_string(get(ntfy, "server"));
            let https = server.is_empty()
                || server
                    .get(..8)
                    .is_some_and(|p| p.eq_ignore_ascii_case("https://"));
            if !(truthy(ntfy) && https) {
                self.say("no ntfy over https set up - Join shows no buttons", None);
            }
        }
    }

    fn trust_join(&mut self, c: &Changes) -> Result<(), Stop> {
        let Some(on) = c.trust_join else {
            return Ok(());
        };
        let mut rp = block(self.cfg, "reply")?.unwrap_or_default();
        put(&mut rp, "trustJoin", on.then(|| json!(true)));
        self.put("reply", Some(Value::Object(rp)));
        if !on {
            self.note("ok", "pairing: the phone's code is confirmed here");
            return Ok(());
        }
        self.note(
            "ok",
            "pairing: when only Join carries the pairing alert, the first phone to answer is paired - no code",
        );
        if pairing::pair_channels(&self.value()) != ["join"] {
            self.say(
                "ntfy or your command carries the pairing alert too, so a pairing still asks for its code",
                None,
            );
        }
        Ok(())
    }

    /// `-ReplyMaxMode` and `-ReplyPage`.
    fn max_mode_and_page(&mut self, c: &Changes) -> Result<(), Stop> {
        if let Some(mode) = &c.max_mode {
            let mut rp = block(self.cfg, "reply")?.unwrap_or_default();
            set(&mut rp, "maxMode", json!(mode));
            self.put("reply", Some(Value::Object(rp)));
            self.note(
                "ok",
                if mode == "keep" {
                    "a reply runs a job in the chat's own mode".to_string()
                } else {
                    format!("a reply runs a job in {mode} at most")
                },
            );
        }
        if let Some(page) = &c.page {
            let mut rp = block(self.cfg, "reply")?.unwrap_or_default();
            let was = self.reply_config().page;
            put(&mut rp, "page", (!page.is_empty()).then(|| json!(page)));
            self.put("reply", Some(Value::Object(rp)));
            let now = if page.is_empty() {
                replyconfig::DEFAULT_PAGE
            } else {
                page.as_str()
            };
            self.note("ok", format!("the reply page: {now}"));
            if self.reply_config().paired && origin(&was) != origin(now) {
                self.say(
                    "a page on another site has no key for the phone - pair it again there (chatnotify -Pair)",
                    None,
                );
            }
        }
        Ok(())
    }

    /// The board's changes.
    fn down(&mut self, c: &Changes) -> Result<(), Stop> {
        if c.full.is_none()
            && c.compose.is_none()
            && c.new_mode.is_none()
            && c.listen.is_none()
            && c.tunnel.is_none()
            && c.relay.is_none()
        {
            return Ok(());
        }
        let mut any = false;
        let mut rp = block(self.cfg, "reply")?.unwrap_or_default();
        let cap = max_mode(&self.value());
        if let Some(v) = c.full {
            set(&mut rp, "full", json!(v));
            any = true;
            let via = if self.reply_config().keep.is_some() {
                "kept by the relay"
            } else {
                "through ntfy.sh"
            };
            self.note(
                "ok",
                if v {
                    format!(
                        "the whole answer goes to the phone with done, needs input, failed and limited - sealed, {via}"
                    )
                } else {
                    "whole answers off - the phone gets the alert's excerpt only".to_string()
                },
            );
        }
        if let Some(v) = c.compose {
            set(&mut rp, "compose", json!(v));
            any = true;
            let within = if cap == "keep" {
                "in the chat's own mode".to_string()
            } else {
                format!("in {cap} at most")
            };
            self.note(
                "ok",
                if v {
                    format!(
                        "the phone's board can queue to any chat, act on the queue and start new chats - {within}"
                    )
                } else {
                    "the phone takes no chats but its alerts'".to_string()
                },
            );
        }
        if let Some(mode) = &c.new_mode {
            set(&mut rp, "newMode", json!(mode));
            any = true;
            let lim = crate::phonejob::limit_phone_mode(mode, &cap, "");
            let over = if lim.capped {
                format!(" - {mode} is above the phone's limit")
            } else {
                String::new()
            };
            self.note(
                "ok",
                format!("a chat started from the phone runs in {}{over}", lim.mode),
            );
        }
        if let Some(always) = c.listen {
            let word = if always { "always" } else { "alerts" };
            set(&mut rp, "listen", json!(word));
            any = true;
            self.note(
                "ok",
                if always {
                    "listening all the time while a phone is paired - the watcher stays running and asks ntfy.sh every 20 s"
                } else {
                    "listening only while an alert is out"
                },
            );
        }
        if let Some(t) = c.tunnel.as_ref().map(|t| t.get()) {
            if ieq(t, "off") {
                any |= drop_key(&mut rp, "tunnel");
                self.note("ok", "the phone's board has no link to VS Code");
            } else {
                set(&mut rp, "tunnel", json!(t));
                any = true;
                self.note(
                    "ok",
                    format!(
                        "the phone's board links to https://vscode.dev/tunnel/{t} - the name goes sealed, with the board only; chatq does not start the tunnel"
                    ),
                );
            }
        }
        let mut again = false;
        if let Some(u) = c.relay.as_ref().map(|u| u.get()) {
            let new = if ieq(u, "off") {
                String::new()
            } else {
                relay_url(u, self.fl).unwrap_or_default()
            };
            let rc = self.reply_config();
            let was = rc.relay.clone().unwrap_or_default();
            // `$rcWas.Paired -and $was -cne $D.Relay -and -not
            // $rp.PSObject.Properties['pairedRelay']`: a pairing made before
            // its relay was noted gets the one it had noted, so nothing is
            // kept where this phone does not look
            if rc.paired && was != new && key_of(&rp, "pairedRelay").is_none() {
                set(&mut rp, "pairedRelay", json!(was));
                any = true;
            }
            if new.is_empty() {
                any |= drop_key(&mut rp, "relay");
                self.note("ok", "the phone talks to ntfy.sh itself");
            } else {
                set(&mut rp, "relay", json!(new));
                any = true;
                self.note(
                    "ok",
                    format!(
                        "the phone talks to the relay {new}, not ntfy.sh - and what the PC sends the phone is kept there"
                    ),
                );
            }
            // The relay changed, a phone is paired, and it goes back to the
            // relay the pairing carried: nothing to pair again for
            let noted = key_of(&rp, "pairedRelay").and_then(|k| rp.get(&k));
            let noted = relay_url(&json::to_ps_string(noted), self.fl).unwrap_or_default();
            again = was != new && rc.paired && noted != new;
        }
        if any {
            self.put("reply", Some(Value::Object(rp)));
        }
        if again {
            self.say("the phone uses it from its next pairing: pair again", None);
        }
        Ok(())
    }

    /// Replies on or off: whether that flipped them.
    fn reply(&mut self, c: &Changes) -> Result<bool, Stop> {
        let Some(on) = c.reply else {
            return Ok(false);
        };
        let mut rp = block(self.cfg, "reply")?.unwrap_or_default();
        let was = eq_true(key_of(&rp, "on").and_then(|k| rp.get(&k)));
        set(&mut rp, "on", json!(on));
        self.put("reply", Some(Value::Object(rp)));
        let cfg = self.value();
        if !on {
            self.note(
                "dim",
                "replies from the phone off - the phone stays paired, the alerts out there stop working; -Reply on picks it up again",
            );
        } else if self.reply_config().paired {
            self.note(
                "ok",
                "replies from the phone on \u{b7} tap an alert, type the next prompt \u{b7} it goes sealed through ntfy.sh",
            );
        } else {
            self.note("ok", "replies from the phone on - no phone is paired yet");
        }
        if on && !channel(&cfg) {
            self.say(
                "a reply needs an alert to tap - set up Join first (chatnotify -Setup, or -ApiKey)",
                Some("reply-no-channel"),
            );
        }
        Ok(was != on)
    }

    /// The extras: usage, tasks, quiet
    /// hours, what is read aloud.
    fn extras(&mut self, c: &Changes) -> Result<(), Stop> {
        if c.usage_alerts.is_some() || c.usage_at.is_some() || c.usage_reset.is_some() {
            let mut u = block(self.cfg, "usage")?.unwrap_or_default();
            if let Some(v) = c.usage_alerts {
                set(&mut u, "alerts", json!(v));
            }
            if let Some(v) = &c.usage_at {
                set(&mut u, "at", json!(v));
            }
            if let Some(v) = c.usage_reset {
                set(&mut u, "reset", json!(v));
            }
            // usage alerts: on unless the file says false
            let on =
                |name: &str| key_of(&u, name).and_then(|k| u.get(&k)) != Some(&Value::Bool(false));
            let (alerts, reset) = (on("alerts"), on("reset"));
            self.put("usage", Some(Value::Object(u)));
            let value = self.value();
            if c.usage_alerts.is_some() || c.usage_at.is_some() {
                let said = if alerts {
                    let at: Vec<String> =
                        thresholds(&value).iter().map(|n| format!("{n}%")).collect();
                    format!(
                        "usage heads-ups at {} of a 5-hour or weekly window",
                        at.join(", ")
                    )
                } else {
                    "usage heads-ups off".to_string()
                };
                self.note("ok", said);
            }
            if c.usage_reset.is_some() {
                let said = if reset {
                    format!(
                        "resets: an alert {} min before one with prompts queued, and when it happens",
                        soon_minutes(&value)
                    )
                } else {
                    "resets: no alerts".to_string()
                };
                self.note("ok", said);
            }
            if alerts && !self.phone_event("usage") {
                self.say(
                    "usage heads-ups are on, but 'usage' is not among the phone's events",
                    None,
                );
            }
        }
        if c.tasks.is_some() || c.task_min.is_some() {
            let mut t = block(self.cfg, "tasks")?.unwrap_or_default();
            if let Some(v) = c.tasks {
                set(&mut t, "alerts", json!(v));
            }
            if let Some(v) = c.task_min {
                set(&mut t, "minSeconds", json!(v));
            }
            self.put("tasks", Some(Value::Object(t)));
            let (alerts, min) = task_config(&self.value());
            self.note(
                "ok",
                if alerts {
                    format!("VS Code task alerts on: a task that ran {min} s or more")
                } else {
                    "VS Code task alerts off".to_string()
                },
            );
        }
        self.quiet_hours(c)?;
        self.read_aloud(c)?;
        Ok(())
    }

    fn quiet_hours(&mut self, c: &Changes) -> Result<(), Stop> {
        if c.quiet_hours.is_none() && c.urgent.is_none() {
            return Ok(());
        }
        let mut q = block(self.cfg, "quietHours")?;
        let off = c.quiet_hours.as_deref() == Some("off");
        match c.quiet_hours.as_deref() {
            Some("off") => {
                self.put("quietHours", None);
                q = None;
                self.note("ok", "quiet hours off");
            }
            Some(window) => {
                let (from, to) = window
                    .split_once('-')
                    .ok_or(Stop::Theirs("quiet hours that are no window"))?;
                let q = q.get_or_insert_default();
                set(q, "from", json!(from));
                set(q, "to", json!(to));
            }
            None => {}
        }
        if let Some(u) = &c.urgent {
            let list: &[String] = if u[..] == ["none"] { &[] } else { u };
            set(q.get_or_insert_default(), "urgent", json!(list));
        }
        if let Some(q) = q {
            self.put("quietHours", Some(Value::Object(q)));
        }
        self.changed = true;
        if let Some(qh) = crate::gates::quiet_hours(&self.value()) {
            let through = if qh.urgent.is_empty() {
                "nothing comes through".to_string()
            } else {
                format!("{} still comes through", qh.urgent.join(", "))
            };
            let end = qh.text.split('-').nth(1).unwrap_or_default().to_string();
            self.note(
                "ok",
                format!(
                    "quiet hours {} (this PC's clock) \u{b7} {through} \u{b7} the rest in one summary at {end}",
                    qh.text
                ),
            );
        } else if c.urgent.is_some() && !off {
            self.note(
                "dim",
                "saved - quiet hours are off (-QuietHours 00:00-07:00 turns them on)",
            );
        }
        Ok(())
    }

    /// `join.say` and `join.sayLanguage`, edited where they are; nothing
    /// without a `join`.
    fn read_aloud(&mut self, c: &Changes) -> Result<(), Stop> {
        if c.say.is_none() && c.say_language.is_none() {
            return Ok(());
        }
        if !has_truthy(self.cfg, "join") {
            return Ok(());
        }
        let Some(j) = object_of(self.cfg, "join") else {
            return Ok(());
        };
        if let Some(say) = &c.say {
            let list: &[String] = if say[..] == ["none"] { &[] } else { say };
            put(j, "say", (!list.is_empty()).then(|| json!(list)));
        }
        if let Some(lang) = &c.say_language {
            put(j, "sayLanguage", (lang != "auto").then(|| json!(lang)));
        }
        self.changed = true;
        let value = self.value();
        let join = get(Some(&value), "join");
        let list: Vec<String> = match get(join, "say").filter(|v| !v.is_null()) {
            Some(Value::Array(a)) => a.iter().map(|v| json::to_ps_string(Some(v))).collect(),
            Some(v) => vec![json::to_ps_string(Some(v))],
            None => Vec::new(),
        };
        let lang = get(join, "sayLanguage").filter(|v| truthy(Some(v)));
        let lang = lang.map_or("auto".to_string(), |v| json::to_ps_string(Some(v)));
        let how = if lang == "auto" {
            "auto - Korean for a Hangul title".to_string()
        } else {
            lang
        };
        if !list.is_empty() {
            self.note(
                "ok",
                format!(
                    "read aloud on the phone: {} (language: {how})",
                    list.join(", ")
                ),
            );
            for e in &list {
                if e != "test" && !self.phone_event(e) {
                    self.say(
                        format!(
                            "{e} is not among the phone's events - it is never read aloud until it is (-Events)"
                        ),
                        None,
                    );
                }
            }
            self.note(
                "dim",
                "Join speaks through the phone's speaker as well as headphones",
            );
        } else if c.say.is_some() {
            self.note("ok", "nothing is read aloud on the phone");
        } else {
            self.note("ok", format!("the spoken language: {how}"));
        }
        Ok(())
    }

    /// The permit changes: the `permit` block but
    /// `chats`, which is set with the plugin.
    fn permit(&mut self, c: &Changes) -> Result<(), Stop> {
        if c.permit.is_none()
            && c.permit_wait.is_none()
            && c.permit_tools.is_none()
            && c.permit_in.is_none()
        {
            return Ok(());
        }
        let mut p = block(self.cfg, "permit")?.unwrap_or_default();
        if let Some(on) = c.permit {
            set(&mut p, "on", json!(on));
        }
        if let Some(w) = c.permit_wait {
            set(&mut p, "waitMinutes", json!(w));
        }
        if let Some(t) = &c.permit_tools {
            put(&mut p, "tools", (!t.is_empty()).then(|| json!(t)));
        }
        if let Some(i) = &c.permit_in {
            put(&mut p, "chatsIn", (!i.is_empty()).then(|| json!(i)));
        }
        self.put("permit", Some(Value::Object(p)));
        let pc = crate::permitrun::config(&self.value(), self.fl);
        match c.permit {
            Some(true) => {
                self.note(
                    "ok",
                    format!(
                        "permissions from the phone on - a queued run that needs one asks the phone and waits {} min",
                        pc.wait_minutes
                    ),
                );
                let rc = self.reply_config();
                if !rc.paired {
                    self.say(
                        "no phone is paired, so runs deny as before - chatnotify -Pair",
                        Some("permit-no-pair"),
                    );
                } else if !rc.on {
                    self.say(
                        "replies from the phone are off, so runs deny as before - chatnotify -Reply on",
                        Some("permit-reply-off"),
                    );
                }
            }
            Some(false) => self.note(
                "dim",
                "permissions from the phone off - a run that needs one stops as needs input",
            ),
            None if c.permit_wait.is_some() => self.note(
                "ok",
                format!(
                    "permissions from the phone: {} min to answer",
                    pc.wait_minutes
                ),
            ),
            None => {}
        }
        if c.permit_tools.is_some() {
            self.note(
                "ok",
                format!(
                    "permissions from the phone: {} can be approved",
                    pc.tools.join(", ")
                ),
            );
        }
        Ok(())
    }
}

/// The usage alerts' "soon" minutes: `usage.soonMinutes` up to 120,
/// else 10.
pub fn soon_minutes(cfg: &Value) -> u32 {
    let v = get(get(Some(cfg), "usage"), "soonMinutes").filter(|v| !v.is_null());
    let text = v.map(|v| json::to_ps_string(Some(v))).unwrap_or_default();
    let digits = (1..=3).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
    text.parse()
        .ok()
        .filter(|n| digits && *n <= 120)
        .unwrap_or(10)
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// `scheme://host[:port]` of a page's address in lower case, empty where it
/// is none.
fn origin(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return String::new();
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or("");
    let host = host.strip_suffix(":443").unwrap_or(host);
    format!("{scheme}://{host}").to_lowercase()
}

/// `c` into `cfg`, config.json's object. On a [Stop] `cfg` may be half
/// edited and is not to be saved.
pub fn edit(
    cfg: &mut Map<String, Value>,
    c: &Changes,
    now: Instant,
    fl: Flavour,
    zone: Zone,
) -> Result<Edited, Stop> {
    let device = check(&Value::Object(cfg.clone()), c, fl)?;
    let mut e = Edit {
        cfg,
        fl,
        now,
        zone,
        changed: false,
        warn: None,
        messages: Vec::new(),
    };
    if c.off {
        for name in ["join", "ntfy", "command"] {
            drop_key(e.cfg, name);
        }
        crate::pushconf::clear_subs(e.cfg);
        e.note(
            "dim",
            "phone alerts and the command off - they still go to data/logs/alerts.log (and the toast)",
        );
        return Ok(Edited {
            changed: true,
            warn: None,
            messages: e.messages,
            due: Due::default(),
        });
    }
    e.join(c, &device)?;
    e.push_off(c);
    e.ntfy(c)?;
    e.switches(c);
    e.trust_join(c)?;
    if let Some(on) = c.live_alerts {
        e.put("liveAlerts", Some(json!(on)));
        e.note(
            "ok",
            if on {
                "chats you run yourself: the phone hears when one waits on you or finishes while you are away"
            } else {
                "chats you run yourself: no phone alerts - only what chatq runs"
            },
        );
    }
    if let Some(events) = &c.events {
        let all = events[..] == ["all"];
        e.put("phoneEvents", (!all).then(|| json!(events)));
        let said = if all {
            "the phone gets every alert".to_string()
        } else {
            format!(
                "the phone gets: {} (and tests and replies)",
                events.join(", ")
            )
        };
        e.note("ok", said);
    }
    e.max_mode_and_page(c)?;
    e.down(c)?;
    let flipped = e.reply(c)?;
    e.extras(c)?;
    e.permit(c)?;
    let changed = e.changed;
    let cursor = match c.reply {
        Some(false) => Some(Cursor::Close),
        Some(true) if flipped => Some(Cursor::Back),
        _ => None,
    };
    Ok(Edited {
        changed,
        warn: e.warn,
        messages: e.messages,
        due: Due {
            held_summary: c.quiet_hours.as_deref() == Some("off"),
            permit_chats: c.permit_chats,
            cursor,
            // approvals count as a change, saved or not
            listen_always: c.listen.filter(|_| changed || c.permit_chats.is_some()),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phonechange::Hidden;

    #[test]
    fn a_refusal_keeps_what_was_typed_out_of_debug_and_the_log() {
        let words = ["bad name!", "http://relay-host.example"];
        for c in [
            Changes {
                tunnel: Some(Hidden::new(words[0])),
                ..Changes::default()
            },
            Changes {
                relay: Some(Hidden::new(words[1])),
                ..Changes::default()
            },
        ] {
            let mut cfg = Map::new();
            let stop = edit(
                &mut cfg,
                &c,
                Instant::UNIX_EPOCH,
                Flavour::Desktop,
                Zone::Local,
            )
            .expect_err("refused");
            let text = format!("{stop:?} {c:?}");
            let Stop::Refused { msg, why, .. } = stop else {
                panic!("{text}");
            };
            let shown = msg.expect("a line").text;
            assert!(words.iter().any(|w| shown.contains(w)), "the window's line");
            for w in words {
                assert!(!text.contains(w) && !why.contains(w), "typed text kept");
            }
            assert!(cfg.is_empty());
        }
    }

    #[test]
    fn a_pasted_push_url_is_in_no_debug() {
        let p = join_paste("https://x.example/sendPush?apikey=KEY123&deviceId=aaaa");
        assert!(p.from_url && p.key == "KEY123");
        let text = format!("{p:?}");
        assert!(!text.contains("KEY123") && !text.contains("aaaa"));
    }

    fn saved(cfg: &mut Map<String, Value>, c: &Changes) -> Edited {
        edit(cfg, c, Instant::UNIX_EPOCH, Flavour::Desktop, Zone::Local).expect("saved")
    }

    fn said(e: &Edited) -> Vec<&str> {
        e.messages.iter().map(|m| m.text.as_str()).collect()
    }

    fn object(v: Value) -> Map<String, Value> {
        v.as_object().cloned().expect("an object")
    }

    /// A made-up pairing: the key is no key of anything.
    fn paired() -> Map<String, Value> {
        let key = json!({"value": "A".repeat(43), "protected": false});
        object(json!({"reply": {"on": true, "key": key}}))
    }

    #[test]
    fn permit_on_keeps_the_wait_and_the_tools_and_off_says_so() {
        let mut cfg = paired();
        let e = saved(
            &mut cfg,
            &Changes {
                permit: Some(true),
                permit_wait: Some(15),
                permit_tools: Some(vec!["Bash".into(), "mcp__github__*".into()]),
                ..Changes::default()
            },
        );
        assert_eq!(cfg["permit"]["on"], true);
        assert_eq!(cfg["permit"]["waitMinutes"], 15);
        assert_eq!(cfg["permit"]["tools"], json!(["Bash", "mcp__github__*"]));
        assert!(
            said(&e).iter().any(|t| t.contains(
                "permissions from the phone on - a queued run that needs one asks the phone and waits 15 min"
            )),
            "{:?}",
            said(&e)
        );
        let e = saved(
            &mut cfg,
            &Changes {
                permit: Some(false),
                ..Changes::default()
            },
        );
        assert_eq!(cfg["permit"]["on"], false);
        assert!(
            said(&e).contains(
                &"permissions from the phone off - a run that needs one stops as needs input"
            ),
            "{:?}",
            said(&e)
        );
    }

    #[test]
    fn tunnel_off_takes_the_key_out_and_a_second_off_changes_nothing() {
        let mut cfg = object(json!({"reply": {"tunnel": "my-pc_2"}}));
        let off = Changes {
            tunnel: Some(Hidden::new("off")),
            ..Changes::default()
        };
        assert!(saved(&mut cfg, &off).changed);
        assert!(cfg["reply"].get("tunnel").is_none());
        assert!(!saved(&mut cfg, &off).changed);
    }

    #[test]
    fn relay_off_takes_the_key_out() {
        let mut cfg = object(json!({"reply": {"relay": "https://x.example"}}));
        let off = Changes {
            relay: Some(Hidden::new("off")),
            ..Changes::default()
        };
        assert!(saved(&mut cfg, &off).changed);
        assert!(cfg["reply"].get("relay").is_none());
    }

    #[test]
    fn urgent_none_saves_an_empty_list_and_a_list_saves_each() {
        let mut cfg = Map::new();
        let e = saved(
            &mut cfg,
            &Changes {
                quiet_hours: Some("00:00-07:00".into()),
                urgent: Some(vec!["none".into()]),
                ..Changes::default()
            },
        );
        assert_eq!(cfg["quietHours"]["urgent"], json!([]));
        assert!(
            said(&e).iter().any(|t| t.contains("nothing comes through")),
            "{:?}",
            said(&e)
        );
        saved(
            &mut cfg,
            &Changes {
                urgent: Some(vec!["failed".into(), "needs input".into()]),
                ..Changes::default()
            },
        );
        assert_eq!(
            cfg["quietHours"]["urgent"],
            json!(["failed", "needs input"])
        );
    }

    #[test]
    fn buttons_on_takes_the_key_out_and_says_so() {
        let mut cfg = object(json!({"phoneButtons": false}));
        let e = saved(
            &mut cfg,
            &Changes {
                buttons: Some(true),
                ..Changes::default()
            },
        );
        assert!(cfg.get("phoneButtons").is_none());
        assert!(
            said(&e).iter().any(|t| t.contains(
                "buttons on the ntfy notification on - a button opens the reply page with its answer ready; you tap it there"
            )),
            "{:?}",
            said(&e)
        );
    }

    #[test]
    fn a_reply_page_on_another_site_tells_a_paired_phone_to_pair_again() {
        let mut cfg = paired();
        let page = "https://replies.example.org/reply.html";
        let e = saved(
            &mut cfg,
            &Changes {
                page: Some(page.into()),
                ..Changes::default()
            },
        );
        assert_eq!(cfg["reply"]["page"], page);
        assert!(
            said(&e).iter().any(|t| t.contains("pair it again there")),
            "{:?}",
            said(&e)
        );
    }

    #[test]
    fn push_off_forgets_the_phones_and_keeps_the_key() {
        let mut cfg = object(json!({"push": {"on": true, "subs": [{"id": "p1"}],
            "key": {"value": "k", "protected": false}}}));
        let e = saved(
            &mut cfg,
            &Changes {
                push_off: true,
                ..Changes::default()
            },
        );
        assert_eq!(cfg["push"]["on"], false);
        assert!(cfg["push"].get("subs").is_none());
        assert_eq!(cfg["push"]["key"]["value"], "k");
        assert!(
            said(&e).iter().any(|t| t.contains("push off")),
            "{:?}",
            said(&e)
        );
    }
}
