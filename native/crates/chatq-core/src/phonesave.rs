//! What Save writes into config.json:
//! [Set-ChatqNotifyConfig](src/phone.ps1) for the keys the setup window
//! sends, with [Set-ChatqDownChanges](src/phone-board.ps1),
//! [Set-ChatqNotifyExtras](src/phone-extras.ps1) and
//! [Set-ChatqPermitChanges](src/permit.ps1), in PowerShell's order. Every
//! check comes before the first edit. Nothing is read from or written to
//! disk: [edit] changes the object
//! [configfile::change](crate::configfile::change) hands it, and says what
//! is left to do after the save.
//!
//! What the window never changes is PowerShell's: approvals in your own
//! chats (they install a plugin) and Ask.
//! Vectors: native/vectors/phone-save.json.

use crate::configfile::protect;
use crate::json::{self, eq_true, get, ieq, truthy};
use crate::pairing::{self, drop_key, key_of, object_of, set};
use crate::phonechange::Changes;
use crate::phonesetup::channel;
use crate::replyconfig::{self, relay_url};
use crate::time::{Flavour, Instant, Zone};
use regex::Regex;
use serde_json::{Map, Value, json};
use std::fmt;
use std::sync::LazyLock;

/// `$script:ChatqTunnelNameRx`.
static TUNNEL_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9_-]{0,59}$").expect("a pattern"));

/// [ConvertFrom-ChatqJoinPaste](src/phone.ps1): a whole push URL is taken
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

/// What [Reset-ChatqReplyCursor](src/phone.ps1) is asked for.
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
    pub due: Due,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Stop {
    /// PowerShell is to do the save; what was not taken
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

/// [Reset-ChatqReplyCursor](src/phone.ps1) failed.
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
/// None when it is not set. A value that is no object PowerShell edits its
/// own way.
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
    if c.permit_chats.is_some() || c.ask.is_some() {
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
}

impl Edit<'_> {
    fn say(&mut self, text: impl Into<String>, code: Option<&'static str>) {
        self.warn = Some(msg(text, code));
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
        self.put("join", Some(Value::Object(j)));
        Ok(())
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
        self.put("ntfy", Some(Value::Object(n)));
        if plain {
            self.say(
                "that ntfy server is not https: alerts through it carry no reply link",
                None,
            );
        }
        Ok(())
    }

    /// The command and what is said at once: links, toast, quiet minutes,
    /// while present.
    fn switches(&mut self, c: &Changes) {
        if let Some(cmd) = &c.command {
            let cmd = cmd.get();
            self.put("command", (!cmd.trim().is_empty()).then(|| json!(cmd)));
        }
        if let Some(on) = c.command_links {
            self.put("commandLinks", Some(json!(on)));
            if on && !has_truthy(self.cfg, "command") {
                self.say(
                    "the command will get the reply link - no command is set yet (-Command)",
                    Some("links-no-command"),
                );
            }
        }
        if let Some(on) = c.toast {
            self.put("toast", Some(json!(on)));
        }
        if let Some(q) = c.quiet_minutes {
            self.put("quietMinutes", Some(json!(q)));
        }
        if let Some(on) = c.while_present {
            self.put("phoneWhilePresent", on.then(|| json!(true)));
        }
    }

    fn trust_join(&mut self, c: &Changes) -> Result<(), Stop> {
        let Some(on) = c.trust_join else {
            return Ok(());
        };
        let mut rp = block(self.cfg, "reply")?.unwrap_or_default();
        put(&mut rp, "trustJoin", on.then(|| json!(true)));
        self.put("reply", Some(Value::Object(rp)));
        if on && pairing::pair_channels(&self.value()) != ["join"] {
            self.say(
                "ntfy or your command carries the pairing alert too, so a pairing still asks for its code",
                None,
            );
        }
        Ok(())
    }

    /// [Set-ChatqDownChanges](src/phone-board.ps1).
    fn down(&mut self, c: &Changes) -> Result<(), Stop> {
        if c.full.is_none()
            && c.compose.is_none()
            && c.listen.is_none()
            && c.tunnel.is_none()
            && c.relay.is_none()
        {
            return Ok(());
        }
        let mut any = false;
        let mut rp = block(self.cfg, "reply")?.unwrap_or_default();
        if let Some(v) = c.full {
            set(&mut rp, "full", json!(v));
            any = true;
        }
        if let Some(v) = c.compose {
            set(&mut rp, "compose", json!(v));
            any = true;
        }
        if let Some(always) = c.listen {
            let word = if always { "always" } else { "alerts" };
            set(&mut rp, "listen", json!(word));
            any = true;
        }
        if let Some(t) = c.tunnel.as_ref().map(|t| t.get()) {
            if ieq(t, "off") {
                any |= drop_key(&mut rp, "tunnel");
            } else {
                set(&mut rp, "tunnel", json!(t));
                any = true;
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
            } else {
                set(&mut rp, "relay", json!(new));
                any = true;
            }
            // `$was -cne $D.Relay -and $rcWas.Paired -and
            // [string](ConvertTo-ChatqRelayUrl $rp.pairedRelay) -cne $D.Relay`:
            // back to the relay the pairing carried, nothing to pair again for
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
        if on && !channel(&cfg) {
            self.say(
                "a reply needs an alert to tap - set up Join first (chatnotify -Setup, or -ApiKey)",
                Some("reply-no-channel"),
            );
        }
        Ok(was != on)
    }

    /// [Set-ChatqNotifyExtras](src/phone-extras.ps1): usage, tasks, quiet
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
            // Get-ChatqUsageAlertConfig: on unless the file says false
            let alerts = key_of(&u, "alerts").and_then(|k| u.get(&k)) != Some(&Value::Bool(false));
            self.put("usage", Some(Value::Object(u)));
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
        }
        self.quiet_hours(c)?;
        self.read_aloud(c);
        Ok(())
    }

    fn quiet_hours(&mut self, c: &Changes) -> Result<(), Stop> {
        if c.quiet_hours.is_none() && c.urgent.is_none() {
            return Ok(());
        }
        let mut q = block(self.cfg, "quietHours")?;
        match c.quiet_hours.as_deref() {
            Some("off") => {
                self.put("quietHours", None);
                q = None;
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
        Ok(())
    }

    /// `join.say`, edited where it is; nothing without a `join`.
    fn read_aloud(&mut self, c: &Changes) {
        let Some(say) = &c.say else {
            return;
        };
        if !has_truthy(self.cfg, "join") {
            return;
        }
        let list: &[String] = if say[..] == ["none"] { &[] } else { say };
        let Some(j) = object_of(self.cfg, "join") else {
            return;
        };
        put(j, "say", (!list.is_empty()).then(|| json!(list)));
        self.changed = true;
        for e in list {
            if e != "test" && !self.phone_event(e) {
                self.say(
                    format!(
                        "{e} is not among the phone's events - it is never read aloud until it is (-Events)"
                    ),
                    None,
                );
            }
        }
    }

    /// [Set-ChatqPermitChanges](src/permit.ps1): `permit.on`.
    fn permit(&mut self, c: &Changes) -> Result<(), Stop> {
        let Some(on) = c.permit else {
            return Ok(());
        };
        let mut p = block(self.cfg, "permit")?.unwrap_or_default();
        set(&mut p, "on", json!(on));
        self.put("permit", Some(Value::Object(p)));
        if on {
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
        Ok(())
    }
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
    };
    e.join(c, &device)?;
    e.ntfy(c)?;
    e.switches(c);
    e.trust_join(c)?;
    if let Some(on) = c.live_alerts {
        e.put("liveAlerts", Some(json!(on)));
    }
    if let Some(events) = &c.events {
        e.put(
            "phoneEvents",
            (events[..] != ["all"]).then(|| json!(events)),
        );
    }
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
        due: Due {
            held_summary: c.quiet_hours.as_deref() == Some("off"),
            cursor,
            listen_always: c.listen.filter(|_| changed),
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
}
