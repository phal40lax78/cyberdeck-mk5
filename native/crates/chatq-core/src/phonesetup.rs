//! The phone setup window's `read` op (docs/phone-setup-slint-spec.md 4.4),
//! [Get-ChatqPhoneSetupRead](src/phone-setup.ps1): every value the form
//! shows and what the replies line says, with
//! [Get-ChatqPhoneStatusText](src/phone.ps1); and the config readers it
//! shares with the overlay, one copy each. Nothing here writes or sends. No
//! secret, pairing link or topic is in a payload, and a decline names no
//! value. Vector: native/vectors/phone-read.json.
//!
//! [read] declines where a PowerShell could read the files another way than
//! this does: the caller leaves the op to PowerShell then.

use crate::askhook::config::ask_config;
use crate::culture::Culture;
use crate::json::{self, eq_true, get, ieq, to_ps_string, truthy};
use crate::live::registry::core_date;
use crate::paths::Paths;
use crate::phonechange::EVENTS;
use crate::replyconfig::{self, ReplyConfig, eq_false, reply_block};
use crate::replystate::{self, PairCandidate, ReplyState};
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_in};
use crate::{fsx, gates, pairing, permitlive, permitrun, pushconf, runlive};
use gates::unroll;
use serde_json::{Map, Value, json};
use std::fs;

// ---------------------------------------------------------------------------
// the config readers the overlay shares

/// [Test-ChatqPhoneChannel](src/phone.ps1): Join, ntfy, a browser that takes
/// push, or a command carrying the reply link (Test-ChatqCommandLinks).
pub fn channel(cfg: &Value) -> bool {
    let c = Some(cfg);
    truthy(get(c, "join"))
        || truthy(get(c, "ntfy"))
        || pushconf::ready(cfg)
        || permitrun::command_links(cfg)
}

/// [Test-ChatqLiveAlertsOn](src/phone.ps1): on unless liveAlerts is set to
/// false.
pub fn live_alerts_on(cfg: &Value) -> bool {
    !get(Some(cfg), "liveAlerts").is_some_and(eq_false)
}

/// [Test-ChatqPhoneWhilePresent](src/alerts.ps1): config `phoneWhilePresent`.
pub fn while_present(cfg: &Value) -> bool {
    truthy(get(Some(cfg), "phoneWhilePresent"))
}

/// config usage.at's thresholds, as
/// [ConvertTo-ChatqUsageThresholds](src/phone-extras.ps1) reads them - one to
/// three whole percents from 1 to 99, a list or a comma-separated text -
/// ascending; else 90.
pub fn thresholds(config: &Value) -> Vec<i64> {
    // `if (... $Cfg.usage) { $Cfg.usage }` hands on a list of one as its item
    let usage = unroll(get(Some(config), "usage"));
    let at = get(usage, "at");
    let Some(v) = at.filter(|v| !v.is_null()) else {
        return vec![90];
    };
    let items: Vec<Value> = match v {
        Value::Array(a) => a.clone(),
        other => vec![other.clone()],
    };
    let parts: Vec<String> = items
        .iter()
        .flat_map(|i| {
            to_ps_string(Some(i))
                .split(',')
                .map(|p| p.trim().to_string())
                .collect::<Vec<_>>()
        })
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() || parts.len() > 3 {
        return vec![90];
    }
    let mut out = Vec::new();
    for p in &parts {
        if p.len() > 2 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return vec![90];
        }
        let n: i64 = p.parse().unwrap_or(0);
        if !(1..=99).contains(&n) {
            return vec![90];
        }
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out.sort_unstable();
    out
}

/// [Get-ChatqTaskAlertConfig](src/phone-extras.ps1): `alerts` and
/// `minSeconds` of config `tasks`, on and 30 where it says nothing usable.
pub fn task_config(cfg: &Value) -> (bool, i64) {
    let t = unroll(get(Some(cfg), "tasks")).filter(|t| truthy(Some(t)));
    let alerts = !matches!(get(t, "alerts"), Some(Value::Bool(false)));
    let min = get(t, "minSeconds").and_then(|v| {
        let s = to_ps_string(Some(v));
        let s = s.trim();
        let digits = (1..=5).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
        s.parse::<i64>().ok().filter(|n| digits && *n <= 86400)
    });
    (alerts, min.unwrap_or(30))
}

// ---------------------------------------------------------------------------
// the device list

/// One of Join's lines of the device list:
/// [Get-ChatqPhoneSetupDeviceList](src/phone-setup.ps1)'s `Rows`. `kind` is
/// `type`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub model: String,
    pub kind: String,
}

impl Row {
    pub fn new(id: &str, name: &str, model: &str, kind: &str) -> Row {
        Row {
            id: id.into(),
            name: name.into(),
            model: model.into(),
            kind: kind.into(),
        }
    }

    pub fn from_json(v: &Value) -> Row {
        let s = |k: &str| match v.get(k) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Number(n)) => n.to_string(),
            _ => String::new(),
        };
        Row::new(&s("id"), &s("name"), &s("model"), &s("type"))
    }

    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "name": self.name, "model": self.model, "type": self.kind})
    }

    pub fn is_group(&self) -> bool {
        is_group(&self.id)
    }
}

/// `$id -like 'group.*'`
pub fn is_group(id: &str) -> bool {
    id.get(..6)
        .is_some_and(|p| p.eq_ignore_ascii_case("group."))
}

/// Join's fixed groups, as [Get-ChatqPhoneSetupGroups](src/phone-setup.ps1)
/// lists them: offered before any lookup. The vector's `deviceList` rows end
/// with them, so they are not read from anywhere.
pub const GROUPS: [(&str, &str); 3] = [
    ("group.phone", "all phones"),
    ("group.android", "all Android"),
    ("group.all", "every device"),
];

/// [Split-ChatqJoinDevice](src/phone-setup.ps1): a target or a comma list.
pub fn split_join_device(s: &str) -> Vec<String> {
    s.split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// [Get-ChatqPhoneSetupDeviceList](src/phone-setup.ps1): the rows, and the
/// indexes to tick.
pub fn device_list(
    found: &[Row],
    saved: &[String],
    saved_names: &[String],
    want: &str,
    ticked: &[String],
) -> (Vec<Row>, Vec<usize>) {
    let mut list: Vec<Row> = found.iter().filter(|d| !d.id.is_empty()).cloned().collect();
    for (id, name) in GROUPS {
        if !list.iter().any(|r| ieq(&r.id, id)) {
            list.push(Row::new(id, name, "", "group"));
        }
    }
    let wants = split_join_device(want);
    let mut at = 0;
    for w in &wants {
        if list.iter().any(|r| ieq(&r.id, w) || ieq(&r.name, w)) {
            continue;
        }
        let name = match saved.iter().position(|s| s == w) {
            Some(i) if saved_names.len() == saved.len() => saved_names[i].clone(),
            _ => String::new(),
        };
        list.insert(at, Row::new(w, &name, "", ""));
        at += 1;
    }
    let real: Vec<&Row> = list
        .iter()
        .filter(|r| !r.is_group() && !r.name.is_empty())
        .collect();
    let pick: Vec<String> = if !wants.is_empty() {
        wants.clone()
    } else if !ticked.is_empty() {
        split_join_device(&ticked.join(","))
    } else if !found.is_empty() && real.len() == 1 {
        vec![real[0].id.clone()]
    } else {
        Vec::new()
    };
    let ticks = if pick.is_empty() {
        Vec::new()
    } else {
        (0..list.len())
            .filter(|&i| {
                let r = &list[i];
                pick.iter()
                    .any(|p| ieq(&r.id, p) || (!r.name.is_empty() && ieq(&r.name, p)))
            })
            .collect()
    };
    (list, ticks)
}

// ---------------------------------------------------------------------------
// what only PowerShell is left to read

/// Why a read is PowerShell's: no value of a file is in it.
pub type Decline = &'static str;

const DATE_TEXT: Decline = "a date where pwsh 7 reads text";
const NUMBER_TEXT: Decline = "a number PowerShell may write another way";
const DIGITS: Decline = "digits other than 0 to 9";

/// `[string]$x`, where both editions give one text.
fn text(v: Option<&Value>, fl: Flavour) -> Result<String, Decline> {
    fn scalar(v: &Value, fl: Flavour) -> Result<(), Decline> {
        match v {
            Value::String(s) if fl == Flavour::Core && core_date(s).is_some() => Err(DATE_TEXT),
            Value::Number(n) if !n.is_i64() && !n.is_u64() => Err(NUMBER_TEXT),
            Value::Array(_) | Value::Object(_) => Err("a list or an object where text is read"),
            _ => Ok(()),
        }
    }
    match v {
        None => {}
        Some(Value::Array(a)) => a.iter().try_for_each(|x| scalar(x, fl))?,
        Some(v) => scalar(v, fl)?,
    }
    Ok(to_ps_string(v))
}

/// `@($x) | ForEach-Object { [string]$_ }`
fn texts(v: &Value, fl: Flavour) -> Result<Vec<String>, Decline> {
    match v {
        Value::Array(a) => a.iter().map(|x| text(Some(x), fl)).collect(),
        v => Ok(vec![text(Some(v), fl)?]),
    }
}

/// .NET's `\d` takes any decimal digit, the readers here 0 to 9 alone.
fn ascii_digits(v: Option<&Value>) -> Result<(), Decline> {
    let other = |s: &str| s.chars().any(|c| c.is_numeric() && !c.is_ascii());
    let found = match v {
        Some(Value::String(s)) => other(s),
        Some(Value::Array(a)) => a.iter().any(|x| x.as_str().is_some_and(other)),
        _ => false,
    };
    if found { Err(DIGITS) } else { Ok(()) }
}

/// config.json as Get-ChatqConfig reads it, `{}` where there is none.
/// A file that does not parse, or that had to be repaired, is declined.
fn config(paths: &Paths, fl: Flavour) -> Result<Value, Decline> {
    const UNREADABLE: Decline = "config.json did not read as written";
    let path = paths.config();
    let read = match fsx::read_json_raw(&path, fl) {
        Some((_, t)) if t.repaired || t.lossy => return Err(UNREADABLE),
        Some((_, t)) => t.value,
        None => match fs::read(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Ok(b)
                if String::from_utf8_lossy(&b)
                    .trim_start_matches('\u{feff}')
                    .trim()
                    .is_empty() =>
            {
                None
            }
            _ => return Err(UNREADABLE),
        },
    };
    let v = match json::ps_return(read, fl) {
        Some(v) if truthy(Some(&v)) => match v {
            Value::Array(mut a) if a.len() == 1 => a.pop().unwrap_or_default(),
            v => v,
        },
        _ => Value::Object(Map::new()),
    };
    if v.is_object() {
        Ok(v)
    } else {
        Err(UNREADABLE)
    }
}

/// `[string][int](Get-ChatqQuietMinutes $Cfg)`, for null, a bool, a number
/// and a plain decimal text; any other cast is declined.
fn quiet(cfg: &Value) -> Result<String, Decline> {
    const OTHER: Decline = "quietMinutes is read by PowerShell's cast alone";
    let minutes = match get(Some(cfg), "quietMinutes") {
        Some(Value::String(s)) if s.is_empty() => 0.0,
        Some(Value::String(s)) if !replystate::simple_decimal(s.trim()) => return Err(OTHER),
        Some(Value::Array(_) | Value::Object(_)) => return Err(OTHER),
        _ => runlive::quiet_minutes(cfg).map_err(|_| OTHER)?,
    };
    let r = minutes.round_ties_even();
    if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&r) {
        return Err(OTHER);
    }
    Ok((r as i64).to_string())
}

/// The reply block's values that are read as text or as a time.
fn reply_texts(cfg: &Value, fl: Flavour) -> Result<(), Decline> {
    let rp = reply_block(cfg);
    for n in ["phone", "tunnel", "relay", "listen"] {
        text(get(rp, n), fl)?;
    }
    let time = |v: Option<&Value>| match v {
        None | Some(Value::Null | Value::String(_)) => Ok(()),
        v if !truthy(v) => Ok(()),
        _ => Err("a time that is no text"),
    };
    time(get(rp, "pairedAt"))?;
    let pairing = get(rp, "pairing");
    let id = get(pairing, "id");
    if truthy(id) {
        text(id, fl)?;
        let expires = get(pairing, "expires");
        time(expires)?;
        // pwsh 7 writes a time that had no zone with none
        if let Some(Value::String(s)) = expires
            && fl == Flavour::Core
            && core_date(s).is_some()
            && !zoned(s)
        {
            return Err("a pairing time with no zone");
        }
    }
    Ok(())
}

/// Ends with `Z` or an offset.
fn zoned(s: &str) -> bool {
    let after_time = s.split_once('T').map_or("", |(_, t)| t);
    after_time.ends_with(['Z', 'z']) || after_time.contains(['+', '-'])
}

// ---------------------------------------------------------------------------
// the status line

/// `HH:mm` today, in the culture's time separator; else `ddd HH:mm`,
/// invariant.
fn when(t: Instant, now: Instant, zone: Zone, culture: &Culture) -> String {
    let wall = zone.wall(t);
    if wall.date() == zone.wall(now).date() {
        culture.hh_mm(&wall)
    } else {
        wall.format("%a %H:%M").to_string()
    }
}

/// [Get-ChatqPhoneStatusText](src/phone.ps1) with
/// [Get-ChatqBoardStatusParts](src/phone-board.ps1). `state` is None where
/// replies.json cannot be read; `waiting` the answers to the open pairing.
#[allow(clippy::too_many_arguments)]
fn status(
    rc: &ReplyConfig,
    state: Option<&ReplyState>,
    waiting: usize,
    trusted: bool,
    phone: Option<&str>,
    paired_at: Option<Instant>,
    now: Instant,
    zone: Zone,
    culture: &Culture,
) -> String {
    let fmt = |t| when(t, now, zone, culture);
    if !rc.wanted {
        return "off".into();
    }
    if let Some(until) = rc.pair_until {
        let mut more = match waiting {
            0 => String::new(),
            1 => " - 1 answer to confirm by code".into(),
            n => format!(" - {n} answers to confirm by code"),
        };
        if trusted {
            more = " - the first answer pairs (Join alone carried it)".into();
        }
        let act = if rc.pair_qr {
            "scan the QR code"
        } else {
            "tap the pairing alert"
        };
        return format!("waiting for the phone - {act} (until {}){more}", fmt(until));
    }
    if !rc.paired {
        return "not paired".into();
    }
    let mut parts = vec!["paired".to_string()];
    if let Some(p) = phone.filter(|p| !p.is_empty()) {
        parts.push(p.into());
    }
    if let Some(t) = paired_at {
        parts.push(format!("since {}", fmt(t)));
    }
    if let Some(st) = state {
        if let Some(u) = st.open_until.filter(|u| *u > now) {
            parts.push(format!("listening until {}", fmt(u)));
        }
        if let Some(l) = st.last_reply_at {
            parts.push(format!("last reply {}", fmt(l)));
        }
    }
    if rc.listen {
        parts.push(if state.is_some_and(|s| s.standing) {
            "listening all the time".into()
        } else {
            "listens all the time from the next shell (a stop ended it)".into()
        });
    }
    parts.push(if rc.full {
        "whole answers on".into()
    } else {
        "whole answers off".into()
    });
    parts.join(" - ")
}

// ---------------------------------------------------------------------------
// the payload

/// The `read` op's `{ form, reply }` for the data folder `paths`, as the
/// PowerShell `fl` builds it at `now` in `zone`, the status line's today in
/// `culture`. Err where the answer is PowerShell's to give.
pub fn read(
    paths: &Paths,
    fl: Flavour,
    zone: Zone,
    now: Instant,
    culture: &Culture,
) -> Result<Value, Decline> {
    if !cfg!(windows) {
        return Err("not Windows");
    }
    let cfg = config(paths, fl)?;
    let state = match replystate::read(&paths.replies(), fl, zone) {
        Ok(s) => Some(s),
        Err(replystate::Error::PsOnly(_)) => return Err("replies.json did not read as written"),
        Err(_) => None,
    };
    if matches!(
        replystate::reply_hours(&cfg),
        Err(replystate::Error::PsOnly(_))
    ) {
        return Err("reply.hours is PowerShell's to read");
    }
    reply_texts(&cfg, fl)?;
    // PowerShell reads a field through a list in one place and not in another
    if ["join", "ntfy"]
        .iter()
        .any(|n| get(Some(&cfg), n).is_some_and(Value::is_array))
    {
        return Err("join or ntfy as a list");
    }
    let form = form(&cfg, fl, zone, now)?;
    let reply = reply(&cfg, state.as_ref(), fl, zone, now, culture)?;
    Ok(json!({"form": form, "reply": reply}))
}

fn form(cfg: &Value, fl: Flavour, zone: Zone, now: Instant) -> Result<Value, Decline> {
    let c = Some(cfg);
    // `$has`: its holder truthy, the value there, not null and not ''
    let has = |o, n: &str| {
        get(o, n).filter(|v| truthy(o) && !v.is_null() && !(to_ps_string(Some(v)).is_empty()))
    };
    let has_text = |o, n: &str| has(o, n).map_or(Ok(String::new()), |v| text(Some(v), fl));
    let join = has(c, "join");
    let ntfy = has(c, "ntfy");
    let secret = |o, n: &str| truthy(get(unroll(has(o, n)), "value"));
    let device = has_text(join, "device")?;
    let device_name = has_text(join, "deviceName")?;
    let (rows, _) = device_list(
        &[],
        &split_join_device(&device),
        &split_join_device(&device_name),
        &device,
        &[],
    );
    let rc = replyconfig::read_in(cfg, now, fl, zone);

    // an empty list out of the `if` is $null: every event
    let chosen = match get(c, "phoneEvents").filter(|v| !v.is_null()) {
        Some(v) => Some(texts(v, fl)?).filter(|p| !p.is_empty()),
        None => None,
    };
    let among = |list: &[String], e: &str| list.iter().any(|x| ieq(x, e));
    let events: Vec<&str> = EVENTS
        .into_iter()
        .filter(|e| chosen.as_ref().is_none_or(|p| among(p, e)))
        .collect();
    let qh_block = get(c, "quietHours").filter(|v| truthy(Some(v)));
    let urgent = match get(qh_block, "urgent").filter(|v| !v.is_null()) {
        Some(v) => texts(v, fl)?,
        None => vec!["failed".into()],
    };
    let say = match get(join, "say").filter(|v| !v.is_null()) {
        Some(v) => texts(v, fl)?,
        None => Vec::new(),
    };
    let say_events: Vec<&str> = EVENTS.into_iter().chain(["test"]).collect();

    let quiet = quiet(cfg)?;
    let permit = permitrun::config(cfg, fl);
    let usage = unroll(get(c, "usage").filter(|v| truthy(Some(v))));
    ascii_digits(get(usage, "at"))?;
    let usage_on = |n: &str| !matches!(unroll(get(usage, n)), Some(Value::Bool(false)));
    let tasks = unroll(get(c, "tasks").filter(|v| truthy(Some(v))));
    ascii_digits(get(tasks, "minSeconds"))?;
    let (task_alerts, task_min) = task_config(cfg);
    let hours = gates::quiet_hours(cfg);
    let (from, to) = match &hours {
        Some(q) => (
            q.from.format("%H:%M").to_string(),
            q.to.format("%H:%M").to_string(),
        ),
        None => ("00:00".into(), "07:00".into()),
    };
    let server = has_text(ntfy, "server")?;
    let command = has_text(c, "command")?;
    let usage_at: Vec<String> = thresholds(cfg).iter().map(i64::to_string).collect();

    Ok(json!({
        "hasKey": secret(join, "apiKey"),
        "device": device,
        "deviceName": device_name,
        "devices": rows.iter().map(Row::to_json).collect::<Vec<_>>(),
        "allEvents": EVENTS,
        "events": events,
        "quiet": quiet,
        "present": while_present(cfg),
        "live": live_alerts_on(cfg),
        "toast": !get(c, "toast").is_some_and(eq_false),
        "replyOn": rc.wanted,
        "replyFresh": !rc.chosen,
        "trustJoin": pairing::trust_join(cfg),
        "permit": permit.on,
        "permitWait": permit.wait_minutes,
        "permitChats": permitlive::on(cfg),
        "ask": ask_config(cfg, fl).on,
        "full": rc.full,
        "compose": rc.compose,
        "listen": rc.listen,
        "tunnel": rc.tunnel,
        "relay": rc.relay.clone().unwrap_or_default(),
        "hasTopic": secret(ntfy, "topic"),
        "hasToken": secret(ntfy, "token"),
        "server": server.trim_end_matches('/'),
        "command": command,
        "commandLinks": has(c, "commandLinks").is_some_and(|v| eq_true(Some(v))),
        "usage": usage_on("alerts"),
        "usageAt": usage_at.join(", "),
        "reset": usage_on("reset"),
        "tasks": task_alerts,
        "taskMin": task_min.to_string(),
        "quietHours": hours.is_some(),
        "from": from,
        "to": to,
        "urgent": EVENTS.into_iter().filter(|e| among(&urgent, e)).collect::<Vec<_>>(),
        "say": say_events.iter().filter(|e| among(&say, e)).collect::<Vec<_>>(),
        "sayEvents": say_events,
    }))
}

fn reply(
    cfg: &Value,
    state: Option<&ReplyState>,
    fl: Flavour,
    zone: Zone,
    now: Instant,
    culture: &Culture,
) -> Result<Value, Decline> {
    let rc = replyconfig::read_in(cfg, now, fl, zone);
    let waiting: Vec<PairCandidate> = match (&rc.pair_id, state) {
        (Some(id), Some(st)) => st.waiting_candidates(id),
        _ => Vec::new(),
    };
    for c in &waiting {
        for s in [&c.id, &c.label, &c.code] {
            text(Some(&Value::String(s.clone())), fl)?;
        }
    }
    let rp = reply_block(cfg);
    let phone = match get(rp, "phone").filter(|v| !v.is_null()) {
        Some(v) => Some(text(Some(v), fl)?),
        None => None,
    };
    let paired_at = date_of_in(get(rp, "pairedAt"), fl, zone);
    let trusted = pairing::trusted_in(cfg, now, fl, zone);
    let status = status(
        &rc,
        state,
        waiting.len(),
        trusted,
        phone.as_deref(),
        paired_at,
        now,
        zone,
        culture,
    );
    let candidates: Vec<Value> = waiting
        .iter()
        .map(|c| {
            let label = if c.label.is_empty() {
                "a phone"
            } else {
                c.label.as_str()
            };
            json!({"id": c.id, "label": label, "code": c.code,
                "at": c.at.map(|t| stamp_in(t, zone))})
        })
        .collect();
    Ok(json!({
        "linkChannel": pairing::link_channel(cfg),
        "phoneChannel": channel(cfg),
        "paired": rc.paired,
        "pairId": rc.pair_id,
        "until": rc.pair_until.map(|t| stamp_in(t, zone)),
        "trusted": trusted,
        "qr": rc.pair_qr,
        "status": status,
        "candidates": candidates,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_pwsh_would_read_another_way_is_declined() {
        let date = json!("2026-10-15T09:00:00Z");
        assert_eq!(text(Some(&date), Flavour::Core), Err(DATE_TEXT));
        assert_eq!(
            text(Some(&date), Flavour::Desktop).as_deref(),
            Ok("2026-10-15T09:00:00Z")
        );
        assert_eq!(text(Some(&json!(1.5)), Flavour::Desktop), Err(NUMBER_TEXT));
        assert_eq!(
            text(Some(&json!(["a", 2])), Flavour::Core).as_deref(),
            Ok("a 2")
        );
        assert_eq!(ascii_digits(Some(&json!(["\u{661}"]))), Err(DIGITS));
        assert!(!zoned("2026-10-15T09:00:00") && zoned("2026-10-15T09:00:00+09:00"));
    }

    #[test]
    fn quiet_minutes_are_given_or_declined() {
        for (v, want) in [
            (json!(null), "0"),
            (json!(""), "0"),
            (json!(true), "1"),
            (json!(2.5), "2"),
            (json!(" 3.5 "), "4"),
        ] {
            assert_eq!(
                quiet(&json!({"quietMinutes": v})).as_deref(),
                Ok(want),
                "{v}"
            );
        }
        assert_eq!(quiet(&json!({})).as_deref(), Ok("5"));
        for v in [
            json!("1,000"),
            json!("1kb"),
            json!("x"),
            json!(1e12),
            json!([1]),
        ] {
            assert!(quiet(&json!({"quietMinutes": v})).is_err(), "{v}");
        }
    }
}
