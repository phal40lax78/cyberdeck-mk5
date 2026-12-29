//! What the setup window's Save changes: the change set of the form, the
//! phone board's and the extras' with it, and the rules the save puts on the
//! answer (no way to the phone, the first setup, Pair turning replies on, Ask
//! taken out). Pure: nothing is read or written here.
//!
//! A form or `was` field of a type the window never sends, and a text .NET
//! may read otherwise, is [Stop::Theirs]: the save is declined.
//! Vectors: native/vectors/phone-setup.json (kind changeSet) and
//! phone-save.json.

use crate::json::{self, get, ieq};
use crate::phonesetup::split_join_device;
use crate::time::{Flavour, Made, json_date};
use regex::Regex;
use serde_json::Value;
use std::fmt;
use std::sync::LazyLock;
use zeroize::Zeroizing;

/// The alert events, in the panel's order.
pub const EVENTS: [&str; 8] = [
    "started",
    "needs input",
    "done",
    "failed",
    "limited",
    "overloaded",
    "waiting",
    "usage",
];

/// `-notmatch '^https://[^/\s]'`, which reads in any case.
static HTTPS_HOST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^https://[^/\s]").expect("a pattern"));

/// A secret, a topic, a command or an address: never in a `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Hidden(Zeroizing<String>);

impl Hidden {
    pub fn new(s: &str) -> Hidden {
        Hidden(Zeroizing::new(s.to_string()))
    }

    pub fn get(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Hidden {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

/// The changes as config.json's edit takes them: a field
/// is set only where the form differs from the file. The words are the
/// change set's own: `events` `["all"]`, `urgent` and `say` `["none"]`,
/// `tunnel` and `relay` `off`, `quiet_hours` `off` or `HH:mm-HH:mm`. An
/// on/off switch is its bool; `listen` is true for `always`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub api_key: Option<Hidden>,
    pub device: Option<String>,
    pub device_name: Option<String>,
    pub reply: Option<bool>,
    pub events: Option<Vec<String>>,
    pub quiet_minutes: Option<i32>,
    pub while_present: Option<bool>,
    pub live_alerts: Option<bool>,
    pub trust_join: Option<bool>,
    pub permit: Option<bool>,
    /// changed, the save runs claude plugin commands
    pub permit_chats: Option<bool>,
    pub ask: Option<bool>,
    pub toast: Option<bool>,
    pub ntfy_topic: Option<Hidden>,
    pub ntfy_server: Option<Hidden>,
    pub ntfy_token: Option<Hidden>,
    pub command: Option<Hidden>,
    pub command_links: Option<bool>,
    pub full: Option<bool>,
    pub compose: Option<bool>,
    pub listen: Option<bool>,
    pub tunnel: Option<Hidden>,
    pub relay: Option<Hidden>,
    pub usage_alerts: Option<bool>,
    pub usage_at: Option<Vec<u32>>,
    pub usage_reset: Option<bool>,
    pub tasks: Option<bool>,
    pub task_min: Option<u32>,
    pub quiet_hours: Option<String>,
    pub urgent: Option<Vec<String>>,
    pub say: Option<Vec<String>>,
    // the rest are chatnotify's alone: the window has no control for them
    /// `-Off`: Join, ntfy, the command and Web Push off; nothing else is taken
    pub off: bool,
    /// `-Push off`: forget the phones Web Push goes to
    pub push_off: bool,
    pub buttons: Option<bool>,
    /// minutes, 0 for off
    pub reping: Option<u32>,
    /// `-ReplyMaxMode`: `keep` or a mode on the ladder, checked
    pub max_mode: Option<String>,
    /// `-ReplyPage`, checked; empty for the default again
    pub page: Option<String>,
    /// `-NewMode`: a mode on the ladder
    pub new_mode: Option<String>,
    pub permit_wait: Option<u32>,
    /// empty for the usual list again
    pub permit_tools: Option<Vec<String>>,
    /// `permit.chatsIn`, empty for none
    pub permit_in: Option<Vec<String>>,
    /// `auto` or a language code
    pub say_language: Option<String>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        *self == Changes::default()
    }
}

/// Why there is no change set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// the save is declined; what was not taken
    Theirs(&'static str),
    /// nothing is saved: the op's `code` and `error`
    Refused {
        code: &'static str,
        error: &'static str,
    },
}

fn refused(code: &'static str, error: &'static str) -> Stop {
    Stop::Refused { code, error }
}

/// The change set's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Set {
    pub changes: Changes,
    /// replies were ticked and no phone is paired
    pub pair: bool,
    /// `pair` comes from the first setup's ticked box alone
    pub pair_default: bool,
}

/// What the save does with a change set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// what the save hands on: Ask taken out
    pub changes: Changes,
    /// `next.pair`
    pub pair: bool,
    /// `next.ask`: the question hook is the window's to install afterwards
    pub ask: Option<bool>,
    /// `next.askHeld`
    pub ask_held: bool,
    /// the rest saves, and the answer is `no-way`
    pub no_way: bool,
}

impl Plan {
    /// The answer is `nothing`. An empty change set alone is not that: Pair
    /// pressed, a missing way and a changed Ask each still want an answer.
    pub fn nothing(&self) -> bool {
        self.changes.is_empty() && !self.pair && !self.no_way && self.ask.is_none()
    }
}

/// One JSON object read as PowerShell reads a field: `[string]`, `[bool]`,
/// `@()`. Absent and null are `$null`.
struct Fields<'a> {
    v: &'a Value,
    fl: Flavour,
}

impl<'a> Fields<'a> {
    fn new(v: &'a Value, fl: Flavour) -> Result<Fields<'a>, Stop> {
        if !v.is_object() {
            return Err(Stop::Theirs("the form or was is no object"));
        }
        Ok(Fields { v, fl })
    }

    fn raw(&self, name: &str) -> Option<&'a Value> {
        get(Some(self.v), name)
    }

    fn set(&self, name: &str) -> Option<&'a Value> {
        self.raw(name).filter(|v| !v.is_null())
    }

    /// pwsh 7 makes a DateTime of a date-shaped string, and `[string]` of
    /// that is another text.
    fn string(&self, v: &Value) -> Result<String, Stop> {
        let Value::String(s) = v else {
            return Err(Stop::Theirs("a field that is no text"));
        };
        if self.fl == Flavour::Core && !matches!(json_date(s, None, self.fl), Made::Text) {
            return Err(Stop::Theirs("a date-shaped text"));
        }
        Ok(s.clone())
    }

    fn text(&self, name: &str) -> Result<String, Stop> {
        self.set(name).map_or(Ok(String::new()), |v| self.string(v))
    }

    fn flag(&self, name: &str) -> Result<bool, Stop> {
        match self.set(name) {
            None => Ok(false),
            Some(Value::Bool(b)) => Ok(*b),
            Some(_) => Err(Stop::Theirs("a field that is no bool")),
        }
    }

    fn list(&self, name: &str) -> Result<Vec<String>, Stop> {
        match self.set(name) {
            None => Ok(Vec::new()),
            Some(Value::Array(a)) => a.iter().map(|v| self.string(v)).collect(),
            Some(_) => Err(Stop::Theirs("a field that is no list")),
        }
    }

    /// `devices` rows that are ticked and have an id: (id, name).
    fn ticked(&self) -> Result<Vec<(String, String)>, Stop> {
        let Some(v) = self.set("devices") else {
            return Ok(Vec::new());
        };
        let Value::Array(rows) = v else {
            return Err(Stop::Theirs("devices is no list"));
        };
        let mut out = Vec::new();
        for row in rows {
            if row.is_null() {
                continue;
            }
            let r = Fields::new(row, self.fl)?;
            let (id, name) = (r.text("id")?, r.text("name")?);
            if r.flag("ticked")? && !id.is_empty() {
                out.push((id, name));
            }
        }
        Ok(out)
    }
}

/// Are these ticks
/// (id, name) the saved devices? Each by id, or by name.
pub fn same_device(device: &str, picked: &[(String, String)]) -> bool {
    let saved = split_join_device(device);
    picked.len() == saved.len()
        && saved.iter().all(|s| {
            picked
                .iter()
                .any(|(id, name)| ieq(id, s) || (!name.is_empty() && ieq(name, s)))
        })
}

/// A number's or a time's text that .NET reads as Rust does: ASCII, with no
/// NUL, which `[int]::TryParse` skips at the end.
fn plain(s: &str) -> Result<&str, Stop> {
    if !s.is_ascii() || s.contains('\0') {
        return Err(Stop::Theirs("a number or time .NET may read otherwise"));
    }
    Ok(s)
}

fn digits(s: &str, most: usize) -> Option<u32> {
    if s.is_empty() || s.len() > most || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// The usage thresholds: one to three whole
/// percents from 1 to 99, ascending.
fn thresholds(text: &str) -> Option<Vec<u32>> {
    let items: Vec<&str> = text
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if items.is_empty() || items.len() > 3 {
        return None;
    }
    let mut out = Vec::new();
    for i in items {
        let n = digits(i, 2).filter(|n| (1..=99).contains(n))?;
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out.sort_unstable();
    Some(out)
}

/// A clock time read loosely, as `HH:mm`.
fn clock(text: &str) -> Option<String> {
    let (h, m) = text.split_once(':')?;
    let h = digits(h, 2).filter(|h| *h < 24)?;
    let m = digits(m, 2).filter(|n| m.len() == 2 && *n < 60)?;
    Some(format!("{h:02}:{m:02}"))
}

/// The words of `order` that are in `list`, in `order`'s order.
fn ordered(order: &[&str], list: &[String]) -> Vec<String> {
    order
        .iter()
        .filter(|e| list.iter().any(|x| ieq(x, e)))
        .map(|e| e.to_string())
        .collect()
}

/// `$new` when it differs from `was`.
fn diff(new: bool, was: bool) -> Option<bool> {
    (new != was).then_some(new)
}

/// The change set: `form` the controls
/// now, `was` what the file had, `paired` as config.json said when the save
/// began. The first refusal saves nothing.
pub fn change_set(form: &Value, was: &Value, paired: bool, fl: Flavour) -> Result<Set, Stop> {
    let f = Fields::new(form, fl)?;
    let w = Fields::new(was, fl)?;
    let mut c = Changes::default();
    let key = f.text("key")?.trim().to_string();
    if !key.is_empty() {
        c.api_key = Some(Hidden::new(&key));
    }
    let d = f.ticked()?;
    let ids = d
        .iter()
        .map(|(id, _)| id.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let names = if d.iter().any(|(_, n)| n.is_empty() || n.contains(',')) {
        String::new()
    } else {
        d.iter()
            .map(|(_, n)| n.as_str())
            .collect::<Vec<_>>()
            .join(",")
    };
    let saved = w.text("device")?;
    // none ticked would save nothing while the old device kept getting alerts
    if d.is_empty() && !saved.is_empty() {
        return Err(refused("need-device", "Tick at least one device."));
    }
    if !d.is_empty() && !same_device(&saved, &d) {
        c.device = Some(ids);
        c.device_name = Some(names);
    } else if !d.is_empty()
        && ieq(&ids, &saved)
        && !names.is_empty()
        && !ieq(&names, &w.text("deviceName")?)
    {
        c.device_name = Some(names);
    }
    let mut pair = false;
    let on = f.flag("replyOn")?;
    let was_on = w.flag("replyOn")?;
    let fresh = w.flag("replyFresh")?;
    if on && !was_on {
        if paired {
            c.reply = Some(true);
        } else {
            pair = true;
        }
    } else if !on && (was_on || fresh) {
        c.reply = Some(false);
    }
    let events = f.list("events")?;
    let ev = ordered(&EVENTS, &events);
    if ev != ordered(&EVENTS, &w.list("events")?) {
        // none is refused: an empty list reads as every event
        if ev.is_empty() {
            return Err(refused("need-event", "Tick at least one event."));
        }
        c.events = Some(if ev.len() == EVENTS.len() {
            vec!["all".to_string()]
        } else {
            ev
        });
    }
    let (quiet, quiet_was) = (f.text("quiet")?, w.text("quiet")?);
    let Some(qm) = plain(&quiet)?
        .trim()
        .parse::<i32>()
        .ok()
        .filter(|n| (0..=1440).contains(n))
    else {
        return Err(refused(
            "bad-quiet",
            "Quiet minutes: a whole number from 0 to 1440.",
        ));
    };
    if qm != plain(&quiet_was)?.trim().parse::<i32>().unwrap_or(0) {
        c.quiet_minutes = Some(qm);
    }
    c.while_present = diff(f.flag("present")?, w.flag("present")?);
    c.live_alerts = diff(f.flag("live")?, w.flag("live")?);
    c.trust_join = diff(f.flag("trustJoin")?, w.flag("trustJoin")?);
    c.permit = diff(f.flag("permit")?, w.flag("permit")?);
    // a window of an older build sends no box, which is not the box cleared
    if f.raw("permitChats").is_some() {
        c.permit_chats = diff(f.flag("permitChats")?, w.flag("permitChats")?);
    }
    c.ask = diff(f.flag("ask")?, w.flag("ask")?);
    c.toast = diff(f.flag("toast")?, w.flag("toast")?);
    let topic = f.text("topic")?.trim().to_string();
    if !topic.is_empty() {
        c.ntfy_topic = Some(Hidden::new(&topic));
    }
    let server = f.text("server")?.trim().trim_end_matches('/').to_string();
    let server_was = w.text("server")?;
    let token = f.text("token")?.trim().to_string();
    let has_topic = f.flag("hasTopic")?;
    let new_server = !server.is_empty() && !ieq(&server, &server_was);
    if new_server || !token.is_empty() {
        // a server or token alone would make an ntfy channel with no topic
        if topic.is_empty() && !has_topic {
            return Err(refused(
                "ntfy-no-topic",
                "ntfy: a server or token needs the topic too.",
            ));
        }
        if new_server {
            if !HTTPS_HOST.is_match(&server) {
                return Err(refused(
                    "ntfy-https",
                    "ntfy server: https only, like https://ntfy.sh",
                ));
            }
            c.ntfy_server = Some(Hidden::new(&server));
        }
        if !token.is_empty() {
            c.ntfy_token = Some(Hidden::new(&token));
        }
    } else if server.is_empty() && !server_was.is_empty() {
        c.ntfy_server = Some(Hidden::new("https://ntfy.sh"));
    }
    let command = f.text("command")?;
    if !ieq(&command, &w.text("command")?) {
        c.command = Some(Hidden::new(&command));
    }
    c.command_links = diff(f.flag("commandLinks")?, w.flag("commandLinks")?);
    if f.raw("full").is_some() {
        board(&f, &w, &mut c)?;
    }
    if f.raw("usage").is_some() {
        extras(&f, &w, &events, &key, &mut c)?;
    }
    Ok(Set {
        changes: c,
        pair,
        pair_default: pair && fresh,
    })
}

/// The phone board's changes. The tunnel and the relay
/// are compared case and all, where the rest is not.
fn board(f: &Fields, w: &Fields, c: &mut Changes) -> Result<(), Stop> {
    c.full = diff(f.flag("full")?, w.flag("full")?);
    c.compose = diff(f.flag("compose")?, w.flag("compose")?);
    c.listen = diff(f.flag("listen")?, w.flag("listen")?);
    let off = |s: &str| Hidden::new(if s.is_empty() { "off" } else { s });
    let tunnel = f.text("tunnel")?.trim().to_string();
    if tunnel != w.text("tunnel")? {
        c.tunnel = Some(off(&tunnel));
    }
    let relay = f.text("relay")?.trim().trim_end_matches('/').to_string();
    if relay != w.text("relay")? {
        // .NET's Uri reads a host past ASCII its own way
        if !relay.is_ascii() {
            return Err(Stop::Theirs("a relay .NET may read otherwise"));
        }
        c.relay = Some(off(&relay));
    }
    Ok(())
}

/// The extras' changes. A bad number refuses
/// only while its box is in use.
fn extras(
    f: &Fields,
    w: &Fields,
    events: &[String],
    key: &str,
    c: &mut Changes,
) -> Result<(), Stop> {
    let usage = f.flag("usage")?;
    c.usage_alerts = diff(usage, w.flag("usage")?);
    let at = f.text("usageAt")?.trim().to_string();
    let at_was = w.text("usageAt")?;
    if usage || !ieq(&at, &at_was) {
        match thresholds(plain(&at)?) {
            None if usage => {
                return Err(refused(
                    "bad-usage",
                    "Usage: up to three whole percents from 1 to 99.",
                ));
            }
            None => {}
            Some(p) => {
                let said: Vec<String> = p.iter().map(u32::to_string).collect();
                if !ieq(&said.join(", "), &at_was) {
                    c.usage_at = Some(p);
                }
            }
        }
    }
    c.usage_reset = diff(f.flag("reset")?, w.flag("reset")?);
    if f.set("tasks").is_some() {
        let tasks = f.flag("tasks")?;
        c.tasks = diff(tasks, w.flag("tasks")?);
        let min = f.text("taskMin")?.trim().to_string();
        let min_was = w.text("taskMin")?;
        if tasks || !ieq(&min, &min_was) {
            // the least seconds of a task alert
            match digits(plain(&min)?, 5).filter(|n| *n <= 86_400) {
                None if tasks => {
                    return Err(refused(
                        "bad-task-min",
                        "VS Code tasks: a whole number of seconds from 0 to 86400.",
                    ));
                }
                None => {}
                Some(n) if n.to_string() != min_was => c.task_min = Some(n),
                Some(_) => {}
            }
        }
    }
    if f.flag("quietHours")? {
        let (from, to) = (f.text("from")?, f.text("to")?);
        let from = clock(plain(from.trim())?);
        let to = clock(plain(to.trim())?);
        let (Some(from), Some(to)) = (from, to) else {
            return Err(bad_quiet_hours());
        };
        if from == to {
            return Err(bad_quiet_hours());
        }
        let win = format!("{from}-{to}");
        let had = format!("{}-{}", w.text("from")?, w.text("to")?);
        if !w.flag("quietHours")? || !ieq(&win, &had) {
            c.quiet_hours = Some(win);
        }
        // a form that does not say which can be ticked now gets the rule
        let usable = match f.set("urgentUsable") {
            Some(_) => f.list("urgentUsable")?,
            None => ordered(&EVENTS, events),
        };
        let mut urgent = ordered(&EVENTS, &f.list("urgent")?);
        urgent.retain(|e| usable.iter().any(|x| ieq(x, e)));
        if urgent != ordered(&EVENTS, &w.list("urgent")?) {
            c.urgent = Some(or_none(urgent));
        }
    } else if w.flag("quietHours")? {
        c.quiet_hours = Some("off".to_string());
    }
    let mut order = EVENTS.to_vec();
    order.push("test");
    let enabled = match f.set("sayEnabled") {
        Some(_) => f.flag("sayEnabled")?,
        None => f.flag("hasKey")? || !key.is_empty(),
    };
    if enabled {
        let usable = match f.set("sayUsable") {
            Some(_) => f.list("sayUsable")?,
            None => {
                let mut can = ordered(&EVENTS, events);
                can.push("test".to_string());
                can
            }
        };
        let mut said = ordered(&order, &f.list("say")?);
        said.retain(|e| usable.iter().any(|x| ieq(x, e)));
        if said != ordered(&order, &w.list("say")?) {
            c.say = Some(or_none(said));
        }
    }
    Ok(())
}

fn bad_quiet_hours() -> Stop {
    refused(
        "bad-quiet-hours",
        "Quiet hours: times like 07:00, and not the same twice.",
    )
}

fn or_none(list: Vec<String>) -> Vec<String> {
    if list.is_empty() {
        vec!["none".to_string()]
    } else {
        list
    }
}

/// The save up to
/// its write: `pressed` is Pair phone or the QR code.
pub fn plan(
    form: &Value,
    was: &Value,
    pressed: bool,
    paired: bool,
    fl: Flavour,
) -> Result<Plan, Stop> {
    let set = change_set(form, was, paired, fl)?;
    let mut changes = set.changes;
    let mut pair = pressed || set.pair;
    // its install runs several claude plugin commands: the window runs it
    // after the rest is saved
    let ask = changes.ask.take();
    let text = |v: &Value, n: &str| json::to_ps_string(get(Some(v), n)).trim().to_string();
    let flag = |v: &Value, n: &str| get(Some(v), n) == Some(&Value::Bool(true));
    // $cmdWay = [bool]$form.commandLinks -and ([string]$form.command).Trim()
    let cmd_way = flag(form, "commandLinks") && !text(form, "command").is_empty();
    // $noWay = $pair -and -not ([bool]$was.hasKey -or [bool]$was.hasTopic -or
    // ([string]$form.key).Trim() -or ([string]$form.topic).Trim() -or $cmdWay)
    let typed = |n: &str| match get(Some(form), n) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::String(s)) => Ok(!s.trim().is_empty()),
        Some(_) => Err(Stop::Theirs("a field that is no text")),
    };
    let has = |n: &str| match get(Some(was), n) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(Stop::Theirs("a field that is no bool")),
    };
    let way = has("hasKey")? || has("hasTopic")? || typed("key")? || typed("topic")? || cmd_way;
    let mut no_way = pair && !way;
    let mut hold_ask = false;
    // if ($noWay -and $cs.PairDefault -and -not $pressed): the tick is only
    // the first setup's default - no warning, the rest saves
    if no_way && set.pair_default && !pressed {
        no_way = false;
        pair = false;
        hold_ask = true;
    }
    // if ($noWay) { $pair = $false; $cs.Changes.Remove('Reply') }
    // elseif ($pair -and -not [bool]$was.replyOn) { $cs.Changes.Reply = 'on' }
    if no_way {
        pair = false;
        changes.reply = None;
    } else if pair && !has("replyOn")? {
        changes.reply = Some(true);
    }
    // askHeld = [bool]($askWant -and ($pair -or $noWay -or $holdAsk))
    let ask_held = ask.is_some() && (pair || no_way || hold_ask);
    Ok(Plan {
        changes,
        pair,
        ask,
        ask_held,
        no_way,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The question hook alone is the window's to install: handed on, not
    /// saved, and not held for a pairing.
    #[test]
    fn ask_off_alone_is_handed_on_and_not_saved() {
        let was = json!({"quiet": "15", "ask": true});
        let form = json!({"quiet": "15", "ask": false});
        let p = plan(&form, &was, false, false, Flavour::Desktop).unwrap();
        assert!(p.changes.is_empty());
        assert_eq!(p.ask, Some(false));
        assert!(!p.ask_held && !p.pair && !p.no_way && !p.nothing());
    }
}
