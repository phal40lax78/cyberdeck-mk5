//! `chatnotify`: the switches into the setup window's change set, and what
//! comes back said. Every write and send is [chatqd::notify]'s, which hands
//! the setup window's and the phone's own functions.
//!
//! The keys, the token, the topic, the command and the relay are secrets: a
//! refusal here quotes none of them.

use crate::out::{self, Colour};
use crate::req::Request;
use chatq_core::askchange::Line;
use chatq_core::phonechange::{Changes, EVENTS, Hidden};
use chatqd::notify::{Done, Notify, Refused};
use serde_json::Value;
use std::collections::HashSet;
use std::io::IsTerminal as _;
use std::time::{Duration, Instant};

const MODES: [&str; 7] = [
    "plan",
    "default",
    "manual",
    "acceptEdits",
    "auto",
    "dontAsk",
    "bypassPermissions",
];

/// What the switches ask to have saved, and whether to pair after.
#[derive(Debug, Default, PartialEq, Eq)]
struct Asked {
    changes: Changes,
    manual: bool,
    ask_wait: Option<u32>,
    pair: bool,
}

pub fn run(r: &Request) -> i32 {
    let n = Notify::new(&r.root, r.flavour(), None);
    if let Some(code) = r.args.get("Confirm").and_then(Value::as_str) {
        return confirmed(n.confirm_code(code));
    }
    let forget = r.flag("Forget");
    if forget || r.flag("CancelPair") {
        // Forget first when both are given: it removes any pairing too
        let got = if forget { n.forget() } else { n.cancel() };
        let (yes, no) = if forget {
            (
                "phone forgotten - chatnotify -Pair pairs one again",
                "no phone was paired",
            )
        } else {
            ("pairing cancelled", "no pairing was waiting")
        };
        return match got {
            Ok(d) if d.was => said(yes, Colour::Green),
            Ok(_) => said(no, Colour::DarkGray),
            Err(e) => refused(&e.error),
        };
    }
    if r.flag("Setup") {
        return setup(r);
    }
    if r.flag("Devices") {
        return devices(&n, r.text("ApiKey"));
    }
    let asked = match parse(r) {
        Ok(a) => a,
        Err(why) => return refused(&why),
    };
    change(r, &n, asked)
}

fn said(text: &str, colour: Colour) -> i32 {
    out::say(&format!("  {text}"), colour);
    0
}

fn refused(why: &str) -> i32 {
    out::say(&format!("  {why}"), Colour::Yellow);
    1
}

fn print(lines: &[Line]) {
    for l in lines {
        let colour = match l.tone {
            "ok" => Colour::Green,
            "warn" => Colour::Yellow,
            "dim" => Colour::DarkGray,
            "code" => Colour::Cyan,
            _ => Colour::Plain,
        };
        out::say(&format!("  {}", l.text), colour);
    }
}

fn paired_line(d: &Done) -> String {
    let push = if d.sent {
        " - a push says so on the phone"
    } else {
        ""
    };
    format!("paired - {}{push}", d.label.as_deref().unwrap_or(""))
}

fn confirmed(got: Result<Done, Refused>) -> i32 {
    match got {
        Ok(d) => said(&paired_line(&d), Colour::Green),
        Err(e) => refused(&e.error),
    }
}

/// What `-Setup` lists where there is no setup window.
const ELSEWHERE: &[&str] = &[
    "chatnotify -ApiKey <key> -Device <device id | group.phone>   Join",
    "chatnotify -Devices                                          the devices on that key",
    "chatnotify -Reply on                                         answer alerts from the phone",
    "chatnotify -Pair                                             pair the phone (again)",
    "chatnotify -Pair -Qr                                         pair by the phone's camera: a QR code here",
    "chatnotify -Confirm 123456                                   confirm the code the phone shows",
    "chatnotify -Forget / -CancelPair                             forget the paired phone / end a pairing that waits",
    "chatnotify -Events done, failed, 'needs input'               what reaches the phone",
    "chatnotify -QuietMinutes 5 / -Toast on / -Test",
    "chatnotify -Reping 15..720|off                               say an unanswered needs input again, twice at most",
    "chatnotify -Ntfy <topic> [-NtfyServer <url>] / -Command <ps>   other channels",
    "chatnotify -CommandLinks on|off                              the command carries the reply link",
    "chatnotify -Buttons on|off                                   answers as buttons on the ntfy notification",
    "chatnotify -Push off                                         stop Web Push to the phone's browser",
    "chatnotify -LiveAlerts on|off / -WhilePresent on|off / -ReplyPage <https URL>",
    "chatnotify -TrustJoin on|off                                 pair at once when Join alone carries the pairing alert",
    "chatnotify -UsageAt 90 / -UsageReset on|off / -TaskAlerts on|off / -QuietHours 00:00-07:00 / -Say 'needs input'",
    "chatnotify -Permit on|off [-PermitWait <min>]                 approve tool calls from the phone",
    "chatnotify -PermitChats on|off                               the same in chats you run yourself (needs chatqd)",
    "chatnotify -PermitIn codex,copilotcli|none                   and in Codex and Copilot CLI chats, while you are away",
    "chatnotify -Ask on|off [-AskWait <min>] [-Manual]              answer Claude's questions from the phone",
    "chatnotify -FullText on|off / -Compose on|off / -Listen alerts|always / -NewMode <mode>",
    "chatnotify -ReplyMaxMode keep|<mode>                           the mode a phone reply runs in at most",
    "chatnotify -Tunnel <name>|off                                  the board links to this PC's VS Code tunnel",
    "chatnotify -Relay <https address>|off                          the phone talks to a relay, not ntfy.sh",
];

fn setup(r: &Request) -> i32 {
    if !cfg!(windows) {
        out::say(
            "  the setup window is Windows-only - the same from here:",
            Colour::Yellow,
        );
        for l in ELSEWHERE {
            out::say(&format!("      {l}"), Colour::Cyan);
        }
        return 0;
    }
    let v = match crate::words::phone_setup(&r.root) {
        Ok(v) => v,
        Err(why) => return refused(&why),
    };
    match v["result"].as_str().unwrap_or("") {
        "opening" => said("phone setup opens in its own window", Colour::Green),
        "already" => said("phone setup is already open", Colour::DarkGray),
        "starting" => said(
            "phone setup is still starting - if no window comes, data/logs/setup.log says why",
            Colour::DarkGray,
        ),
        _ => refused(v["why"].as_str().unwrap_or("phone setup did not open")),
    }
}

fn devices(n: &Notify, key: &str) -> i32 {
    let list = match n.devices(key) {
        Ok(list) => list,
        Err(why) => return refused(&why),
    };
    for d in &list {
        let name = if d.model.is_empty() {
            d.name.clone()
        } else {
            format!("{} ({})", d.name, d.model)
        };
        let colour = if d.kind == "group" {
            Colour::DarkGray
        } else {
            Colour::Cyan
        };
        out::say(&format!("  {} {}", out::cell_pad(&name, 34), d.id), colour);
    }
    said(
        "chatnotify -Device <id> sends to that one",
        Colour::DarkGray,
    )
}

/// The list a `[string[]]` switch gives, split at `,` too.
fn parts(r: &Request, name: &str) -> Option<Vec<String>> {
    let list = r.args.get(name)?.as_array()?;
    Some(
        list.iter()
            .filter_map(Value::as_str)
            .flat_map(|s| s.split(','))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
    )
}

/// An event as config.json spells it: `needs_input` is `needs input`.
fn event(name: &str) -> String {
    let n = name.replace(['-', '_'], " ").to_lowercase();
    if n == "needsinput" {
        "needs input".into()
    } else {
        n
    }
}

/// Events each once, or the refusal that lists `all`.
fn events(names: &[String], all: &[&str]) -> Result<Vec<String>, String> {
    let mut kept: Vec<String> = Vec::new();
    for raw in names {
        let n = event(raw);
        if !all.contains(&n.as_str()) {
            return Err(format!("no event '{raw}' - these are: {}", all.join(", ")));
        }
        if !kept.contains(&n) {
            kept.push(n);
        }
    }
    Ok(kept)
}

/// `-Urgent` and `-Say`: events, or `none` alone for the empty list, which the
/// change set calls `["none"]`.
fn event_list(names: &[String], extra: &[&str]) -> Result<Vec<String>, String> {
    let none = ["none".to_string()];
    if names.is_empty() || (names.len() == 1 && names[0].eq_ignore_ascii_case("none")) {
        return Ok(none.to_vec());
    }
    let all: Vec<&str> = EVENTS.iter().chain(extra).copied().collect();
    events(names, &all).map_err(|e| e.replace("these are: ", "these are: none, "))
}

/// `H:mm` or `HH:mm` as `HH:mm`.
fn clock(text: &str) -> Option<String> {
    let (h, m) = text.trim().split_once(':')?;
    let h = number(h, 2, 0, 23)?;
    let m = number(m, 2, 0, 59).filter(|_| m.len() == 2)?;
    Some(format!("{h:02}:{m:02}"))
}

/// A whole number written as digits alone, within both ends.
fn number(text: &str, digits: usize, lo: u32, hi: u32) -> Option<u32> {
    let fits = (1..=digits).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
    text.parse().ok().filter(|n| fits && (lo..=hi).contains(n))
}

/// Every check before anything is written, in PowerShell's order.
fn parse(r: &Request) -> Result<Asked, String> {
    let mut a = Asked::default();
    let c = &mut a.changes;
    // `if ($X)`: an empty text is not given
    let text = |name: &str| Some(r.text(name)).filter(|s| !s.is_empty());
    let hidden = |name: &str| text(name).map(Hidden::new);
    let onoff = |name: &str| text(name).map(|v| v.eq_ignore_ascii_case("on"));
    let bound = |name: &str| r.args.get(name).and_then(Value::as_str);

    c.off = r.flag("Off");
    c.quiet_minutes = r
        .args
        .get("QuietMinutes")
        .and_then(Value::as_i64)
        .filter(|m| *m >= 0)
        .and_then(|m| i32::try_from(m).ok());
    c.command = bound("Command").map(Hidden::new);
    if let Some(names) = parts(r, "Events") {
        let all = names.is_empty() || names.iter().any(|n| n.eq_ignore_ascii_case("all"));
        c.events = Some(if all {
            vec!["all".into()]
        } else {
            let known: Vec<&str> = std::iter::once("all").chain(EVENTS).collect();
            events(&names, &known)?
        });
    }
    match text("Reply") {
        Some(v) if v.eq_ignore_ascii_case("renew") => a.pair = true,
        Some(v) => c.reply = Some(v.eq_ignore_ascii_case("on")),
        None => a.pair = r.flag("Qr"),
    }
    a.pair |= r.flag("Pair");
    if let Some(v) = text("ReplyMaxMode") {
        let found = std::iter::once("keep")
            .chain(MODES)
            .find(|m| m.eq_ignore_ascii_case(v));
        let Some(mode) = found else {
            return Err(format!(
                "a reply's mode cap is keep or one of: {}",
                MODES.join(", ")
            ));
        };
        c.max_mode = Some(mode.into());
    }
    if let Some(v) = bound("ReplyPage") {
        let page = v.trim();
        let rest = page
            .get(..8)
            .filter(|s| s.eq_ignore_ascii_case("https://"))
            .map(|_| &page[8..]);
        let good = rest.is_some_and(|h| !h.is_empty() && !h.starts_with('/'))
            && !page.contains(|ch: char| ch.is_whitespace() || ch == '#');
        if !page.is_empty() && !good {
            return Err(format!(
                "the reply page must be an https URL with no #, not '{v}'"
            ));
        }
        c.page = Some(page.into());
    }
    if let Some(v) = bound("Reping").filter(|v| !v.is_empty()) {
        c.reping = Some(if v.eq_ignore_ascii_case("off") {
            0
        } else {
            number(v, 3, 15, 720)
                .ok_or_else(|| format!("-Reping takes 15 to 720 minutes, or off, not '{v}'"))?
        });
    }
    c.live_alerts = onoff("LiveAlerts");
    c.while_present = onoff("WhilePresent");
    c.trust_join = onoff("TrustJoin");
    c.command_links = onoff("CommandLinks");
    c.buttons = onoff("Buttons");
    c.usage_alerts = onoff("UsageAlerts");
    if let Some(list) = parts(r, "UsageAt").filter(|l| !l.is_empty()) {
        let mut at: Vec<u32> = list.iter().filter_map(|p| number(p, 2, 1, 99)).collect();
        if at.len() != list.len() || list.len() > 3 {
            return Err("usage thresholds: up to three whole percents from 1 to 99".into());
        }
        at.sort_unstable();
        at.dedup();
        c.usage_at = Some(at);
    }
    c.usage_reset = onoff("UsageReset");
    c.tasks = onoff("TaskAlerts");
    if let Some(v) = text("TaskMinSeconds") {
        c.task_min = Some(number(v, 5, 0, 86400).ok_or_else(|| {
            format!("-TaskMinSeconds takes a whole number of seconds from 0 to 86400, not '{v}'")
        })?);
    }
    if let Some(v) = text("QuietHours") {
        c.quiet_hours = Some(if v.trim().eq_ignore_ascii_case("off") {
            "off".into()
        } else {
            let both = v
                .split_once('-')
                .and_then(|(from, to)| Some((clock(from)?, clock(to)?)));
            let Some((from, to)) = both else {
                return Err("quiet hours: HH:mm-HH:mm, like 00:00-07:00, or off".into());
            };
            if from == to {
                return Err("quiet hours: from and to cannot be the same time".into());
            }
            format!("{from}-{to}")
        });
    }
    if let Some(names) = parts(r, "Urgent") {
        c.urgent = Some(event_list(&names, &[])?);
    }
    if let Some(names) = parts(r, "Say") {
        c.say = Some(event_list(&names, &["test"])?);
    }
    if let Some(v) = text("SayLanguage") {
        let v = v.trim();
        let mut bits = v.split('-');
        let first = bits.next().unwrap_or("");
        let code = (2..=3).contains(&first.len())
            && first.bytes().all(|b| b.is_ascii_lowercase())
            && bits.all(|b| {
                (2..=8).contains(&b.len()) && b.bytes().all(|x| x.is_ascii_alphanumeric())
            });
        if v != "auto" && !code {
            return Err(format!(
                "the spoken language: auto, en, ko or a language code like de-DE, not '{v}'"
            ));
        }
        c.say_language = Some(v.into());
    }
    c.permit = onoff("Permit");
    if let Some(v) = text("PermitWait") {
        c.permit_wait = Some(
            number(v, 2, 1, 25)
                .filter(|n| n.to_string() == v)
                .ok_or("-PermitWait takes 1 to 25 minutes")?,
        );
    }
    let words = |name: &str| -> Option<Vec<String>> {
        Some(
            parts(r, name)?
                .iter()
                .flat_map(|s| s.split_whitespace().map(str::to_string))
                .collect(),
        )
    };
    if let Some(list) = words("PermitTools") {
        let usual = list.is_empty() || list.iter().any(|t| t.eq_ignore_ascii_case("default"));
        let mut kept: Vec<String> = Vec::new();
        for t in list.iter().filter(|_| !usual) {
            if !tool_name(t) {
                return Err(format!(
                    "no tool '{t}' - a tool's name, like Bash, or an MCP one like mcp__server__*; 'default' for the usual list"
                ));
            }
            if !kept.contains(t) {
                kept.push(t.clone());
            }
        }
        c.permit_tools = Some(kept);
    }
    c.permit_chats = onoff("PermitChats");
    if let Some(list) = words("PermitIn") {
        let list: Vec<String> = list.iter().map(|w| w.to_lowercase()).collect();
        let known: HashSet<&str> = list.iter().map(String::as_str).collect();
        if known.is_empty()
            || known
                .iter()
                .any(|w| !["codex", "copilotcli", "none"].contains(w))
            || (known.contains("none") && known.len() > 1)
        {
            return Err(format!(
                "-PermitIn takes codex, copilotcli or both, or none - not '{}'",
                list.join(",")
            ));
        }
        c.permit_in = Some(
            ["codex", "copilotcli"]
                .into_iter()
                .filter(|w| known.contains(w))
                .map(String::from)
                .collect(),
        );
    }
    c.ask = onoff("Ask");
    a.manual = c.ask.is_some() && r.flag("Manual");
    if let Some(v) = text("AskWait") {
        a.ask_wait = Some(number(v, 3, 5, 720).ok_or("-AskWait takes 5 to 720 minutes")?);
    }
    c.full = onoff("FullText");
    c.compose = onoff("Compose");
    c.listen = text("Listen").map(|v| v.eq_ignore_ascii_case("always"));
    if let Some(v) = text("NewMode") {
        if !MODES.contains(&v) {
            return Err(format!("a new chat's mode is one of: {}", MODES.join(", ")));
        }
        c.new_mode = Some(v.into());
    }
    c.tunnel = hidden("Tunnel");
    c.relay = hidden("Relay");
    c.api_key = hidden("ApiKey");
    c.device = parts(r, "Device")
        .filter(|d| !d.is_empty())
        .map(|d| d.join(","));
    c.ntfy_topic = hidden("Ntfy");
    c.ntfy_server = hidden("NtfyServer");
    c.ntfy_token = hidden("NtfyToken");
    c.push_off = text("Push").is_some();
    c.toast = onoff("Toast");
    Ok(a)
}

/// `^([A-Z][A-Za-z0-9]{1,40}|mcp__[A-Za-z0-9_-]{1,120}\*?)$`.
fn tool_name(t: &str) -> bool {
    if let Some(rest) = t.strip_prefix("mcp__") {
        let rest = rest.strip_suffix('*').unwrap_or(rest);
        return (1..=120).contains(&rest.len())
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    }
    (2..=41).contains(&t.len())
        && t.starts_with(|c: char| c.is_ascii_uppercase())
        && t.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// A question can be asked and answered at the keyboard.
fn can_ask() -> bool {
    std::io::stdin().is_terminal()
        && std::io::stderr().is_terminal()
        && std::env::var_os("CHATQ_WATCHER").is_none_or(|v| v != "1")
}

fn change(r: &Request, n: &Notify, mut a: Asked) -> i32 {
    let test = r.flag("Test");
    let off = a.changes.off;
    let way = a.changes.api_key.is_some() || a.changes.ntfy_topic.is_some();
    let linked = way || a.changes.command_links == Some(true);
    // only the call that turns replies on pairs unasked
    let replying = a.changes.reply == Some(true);
    let saving = !a.changes.is_empty() || a.ask_wait.is_some();
    let mut changed = false;
    if saving {
        let saved = n.save(std::mem::take(&mut a.changes), a.manual, a.ask_wait);
        print(&saved.lines);
        if saved.refused {
            return 1;
        }
        changed = saved.changed;
    } else if let Some(why) = n.unreadable() {
        return refused(why);
    }
    if off {
        return 0;
    }
    let needs = replying && n.needs_pairing();
    let mut pair = a.pair;
    let mut hinted = false;
    if !pair
        && !needs
        && linked
        && let Some(h) = n.pair_hint()
    {
        if can_ask()
            && crate::ask::confirm(
                "  pair the phone now, so a tap on an alert can answer it?",
                false,
            )
        {
            pair = true;
        } else {
            out::say(&format!("  {h}"), Colour::Yellow);
            hinted = true;
        }
    }
    if pair || needs {
        let got = if r.flag("Qr") {
            pair_qr(n)
        } else {
            pair_push(n)
        };
        if let Err(code) = got {
            return code;
        }
        if !test {
            return 0;
        }
    }
    if test || way {
        return test_alert(n, hinted);
    }
    if !changed && !pair {
        print(&n.status());
    }
    0
}

fn test_alert(n: &Notify, hinted: bool) -> i32 {
    let t = n.test();
    report(&t.report);
    if t.quiet {
        out::say(
            "  quiet hours now - only urgent alerts and tests go",
            Colour::DarkGray,
        );
    }
    if t.sent {
        out::say("  check your phone", Colour::Green);
        if t.links {
            out::say(
                "  tap it for the reply page - \"Send a test reply\" comes back here as a push",
                Colour::DarkGray,
            );
        }
    } else if t.report.is_empty() && !t.error.is_empty() {
        out::say(&format!("  {}", t.error), Colour::Yellow);
    }
    if !hinted && let Some(h) = n.pair_hint() {
        out::say(&format!("  {h}"), Colour::Yellow);
    }
    i32::from(!t.sent)
}

/// The push's report, a channel each.
fn report(lines: &[String]) {
    for l in lines {
        let went = [": sent", ": shown", ": ran"]
            .iter()
            .any(|e| l.ends_with(e));
        let colour = if went { Colour::Green } else { Colour::Yellow };
        out::say(&format!("  {l}"), colour);
    }
}

fn hh_mm(t: chrono::DateTime<chrono::Utc>) -> String {
    t.with_timezone(&chrono::Local).format("%H:%M").to_string()
}

fn old_pairing_gone(n: &Notify) {
    out::say(
        "  the phone's pairing with this PC no longer works; its pairings with other PCs stay",
        Colour::DarkGray,
    );
    if let Some(relay) = n.relay() {
        out::say(
            &format!("  the phone talks to the relay {relay} (reply.relay), not ntfy.sh"),
            Colour::DarkGray,
        );
    }
}

fn confirm_hint() {
    out::say(
        "  the phone then shows a code: chatnotify -Confirm <that code> pairs it",
        Colour::DarkGray,
    );
}

/// The pairing push. Err: the exit code, with nothing more to do.
fn pair_push(n: &Notify) -> Result<(), i32> {
    let (got, no_watcher) = n.pair(false);
    let done = match got {
        Ok(d) => d,
        Err(e) => {
            report(&e.lines);
            return Err(refused(&format!("pairing: {}", e.error)));
        }
    };
    report(&done.lines);
    if let Some(why) = no_watcher {
        out::say(&format!("  {why}"), Colour::Yellow);
    }
    let until = done.until.map(hh_mm).unwrap_or_default();
    out::say(
        &format!(
            "  pairing alert sent - tap it on the phone by {until}, then Pair on the page that opens"
        ),
        Colour::Green,
    );
    old_pairing_gone(n);
    if done.trusted {
        out::say(
            "  sent through Join alone: the first phone to answer is paired, no code (-TrustJoin off asks for one)",
            Colour::Green,
        );
    }
    if can_ask() {
        wait(n, &ask_code);
    } else if !done.trusted {
        confirm_hint();
    }
    Ok(())
}

/// The pairing link as a QR code here. Every refusal is before the pairing
/// starts, so the phone paired before keeps working.
fn pair_qr(n: &Notify) -> Result<(), i32> {
    let no = |why: &str| {
        let code = refused(&format!("pairing: {why}"));
        if n.waiting().paired {
            out::say(
                "  nothing changed: the phone paired before still works",
                Colour::DarkGray,
            );
        }
        code
    };
    let plan = n.qr_plan();
    if plan.version == 0 {
        return Err(no(&format!(
            "the pairing link is {} characters, more than a QR code here holds (858) - a shorter -ReplyPage, or chatnotify -Pair for the pairing alert",
            plan.length
        )));
    }
    let height = out::qr_console(plan.cols).map_err(|why| no(&why))?;
    let (got, no_watcher) = n.pair(true);
    let done = got.map_err(|e| no(&e.error))?;
    if let Some(why) = no_watcher {
        out::say(&format!("  {why}"), Colour::Yellow);
    }
    let until = done.until.map(hh_mm).unwrap_or_default();
    out::say(
        &format!(
            "  scan this with the phone's camera by {until}, then Pair on the page that opens"
        ),
        Colour::Green,
    );
    if let Some(code) = &done.qr {
        say_qr(code.size, &code.rows());
    }
    out::say(
        &format!(
            "  whoever scans it can only ask to pair - confirm only the code your own phone shows; it stops working at {until} or once paired"
        ),
        Colour::DarkGray,
    );
    old_pairing_gone(n);
    if n.trust_join() {
        out::say(
            "  the QR code always asks for the code (-TrustJoin covers the pairing alert alone)",
            Colour::DarkGray,
        );
    }
    if let Some(note) = short_window(height, plan.rows) {
        out::say(&note, Colour::Yellow);
    }
    if can_ask() {
        wait(n, &ask_code);
    } else {
        confirm_hint();
    }
    Ok(())
}

fn say_qr(size: usize, rows: &[String]) {
    for l in qr_lines(size, rows) {
        out::part("  ", Colour::Plain);
        out::say(&l, Colour::BlackOnWhite);
    }
}

/// What a window too short for the code is told; the code is shown all the
/// same.
fn short_window(height: usize, rows: usize) -> Option<String> {
    (height < rows + 4).then(|| {
        format!(
            "  the code is {rows} rows and the window shows {height} - zoom out (Ctrl+minus) until all of it shows"
        )
    })
}

/// The question of an answer's code, at the keyboard.
fn ask_code(question: &str) -> bool {
    crate::ask::confirm(question, false)
}

/// The QR code as lines: two module rows to a line in half blocks, four light
/// modules around.
fn qr_lines(size: usize, rows: &[String]) -> Vec<String> {
    const QUIET: usize = 4;
    let total = size + 2 * QUIET;
    let dark = |y: usize, x: usize| {
        let inside = |v: usize| v.checked_sub(QUIET).filter(|v| *v < size);
        match (inside(y), inside(x)) {
            (Some(r), Some(c)) => rows[r].as_bytes()[c] == b'1',
            _ => false,
        }
    };
    (0..total.div_ceil(2))
        .map(|l| {
            (0..total)
                .map(|x| match (dark(2 * l, x), dark(2 * l + 1, x)) {
                    (false, false) => ' ',
                    (true, false) => '\u{2580}',
                    (false, true) => '\u{2584}',
                    (true, true) => '\u{2588}',
                })
                .collect()
        })
        .collect()
}

/// After a pairing started: each answer that comes in, with its code, to
/// confirm or not, until a phone is paired or the pairing is over.
fn wait(n: &Notify, ask: &dyn Fn(&str) -> bool) {
    out::say(
        "  waiting for the phone (Ctrl+C stops waiting; the pairing stays open)",
        Colour::DarkGray,
    );
    let mut asked = HashSet::new();
    let mut trusted_seen: Option<Instant> = None;
    loop {
        let w = n.waiting();
        let Some(until) = w.until else {
            if w.paired {
                out::say(&format!("  paired - {}", w.phone), Colour::Green);
            } else {
                out::say(
                    "  the pairing is over - chatnotify -Pair starts another",
                    Colour::Yellow,
                );
            }
            return;
        };
        if chrono::Utc::now() >= until {
            break;
        }
        // a trusted pairing is the watcher's to take: no question here
        if w.trusted {
            if !w.candidates.is_empty() {
                let seen = *trusted_seen.get_or_insert_with(Instant::now);
                if seen.elapsed() >= Duration::from_secs(10) {
                    let _ = n.confirm_trusted();
                    trusted_seen = None;
                }
            }
        } else {
            for c in &w.candidates {
                if !asked.insert(c.id.clone()) {
                    continue;
                }
                out::say(
                    &format!("  {} answered - code {}", c.label, c.code),
                    Colour::Cyan,
                );
                if !ask("  same code on the phone?") {
                    out::say(
                        "  not that one - still waiting (an answer you do not recognise is someone else's)",
                        Colour::DarkGray,
                    );
                    continue;
                }
                confirmed(n.confirm_id(&c.id));
                return;
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    out::say(
        "  the pairing ran out - chatnotify -Pair starts another",
        Colour::Yellow,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(args: &str) -> Request {
        let text = format!(r#"{{"v":1,"cmd":"chatnotify","args":{args},"root":"r"}}"#);
        crate::req::parse(&text, false).unwrap_or_else(|_| panic!("{args}"))
    }

    fn asked(args: &str) -> Result<Asked, String> {
        parse(&request(args))
    }

    #[test]
    fn the_switches_become_the_change_set() {
        let a = asked(
            r#"{"Events":["done","needs_input,done"],"QuietHours":"0:30-7:00","Reping":"off",
                "Urgent":["none"],"UsageAt":["95","80"],"PermitIn":["CopilotCli","codex"],
                "Ask":"on","Manual":true,"AskWait":"30","Reply":"renew","Qr":true}"#,
        )
        .unwrap();
        let c = &a.changes;
        assert_eq!(c.events.as_deref().unwrap(), ["done", "needs input"]);
        assert_eq!(c.quiet_hours.as_deref(), Some("00:30-07:00"));
        assert_eq!(c.reping, Some(0));
        assert_eq!(c.urgent.as_deref().unwrap(), ["none"]);
        assert_eq!(c.usage_at.as_deref().unwrap(), [80, 95]);
        assert_eq!(c.permit_in.as_deref().unwrap(), ["codex", "copilotcli"]);
        assert_eq!((c.ask, a.manual, a.ask_wait), (Some(true), true, Some(30)));
        assert!(a.pair);
        assert_eq!(c.reply, None);
        // -Qr beside -Reply on pairs nothing by itself
        let on = asked(r#"{"Reply":"on","Qr":true}"#).unwrap();
        assert_eq!((on.changes.reply, on.pair), (Some(true), false));
        assert_eq!(asked("{}").unwrap(), Asked::default());
    }

    #[test]
    fn a_wrong_value_is_refused_in_powershells_words() {
        for (args, said) in [
            (
                r#"{"Reping":"14"}"#,
                "-Reping takes 15 to 720 minutes, or off, not '14'",
            ),
            (
                r#"{"QuietHours":"07:00-07:00"}"#,
                "quiet hours: from and to cannot be the same time",
            ),
            (
                r#"{"QuietHours":"7-8"}"#,
                "quiet hours: HH:mm-HH:mm, like 00:00-07:00, or off",
            ),
            (
                r#"{"UsageAt":["100"]}"#,
                "usage thresholds: up to three whole percents from 1 to 99",
            ),
            (
                r#"{"PermitWait":"26"}"#,
                "-PermitWait takes 1 to 25 minutes",
            ),
            (r#"{"AskWait":"4"}"#, "-AskWait takes 5 to 720 minutes"),
            (
                r#"{"PermitIn":["codex","none"]}"#,
                "-PermitIn takes codex, copilotcli or both, or none - not 'codex,none'",
            ),
        ] {
            assert_eq!(asked(args).unwrap_err(), said, "{args}");
        }
    }

    #[test]
    fn no_secret_shows_in_what_debug_prints() {
        let args = r#"{"ApiKey":"sk-key","Ntfy":"sk-topic","NtfyServer":"sk-server",
            "NtfyToken":"sk-token","Command":"sk-command","Relay":"sk-relay","Tunnel":"sk-tunnel"}"#;
        let r = request(args);
        let shown = format!("{r:?} {:?}", parse(&r).unwrap());
        assert!(!shown.contains("sk-"), "a secret in Debug");
    }

    #[test]
    fn off_windows_setup_lists_every_switch_powershell_listed() {
        assert_eq!(ELSEWHERE.len(), 25);
        let all = ELSEWHERE.join("\n");
        for switch in [
            "-Push off",
            "-LiveAlerts",
            "-WhilePresent",
            "-ReplyPage",
            "-TrustJoin",
            "-UsageAt",
            "-UsageReset",
            "-TaskAlerts",
            "-QuietHours",
            "-Say",
            "-Permit on|off",
            "-PermitWait",
            "-PermitChats",
            "-PermitIn",
            "-Ask on|off",
            "-AskWait",
            "-Manual",
            "-FullText",
            "-Compose",
            "-Listen",
            "-NewMode",
            "-ReplyMaxMode",
            "-Tunnel",
            "-Relay",
        ] {
            assert!(all.contains(switch), "{switch}");
        }
    }

    #[test]
    fn a_qr_code_is_two_rows_a_line_inside_four_light_modules() {
        let got = qr_lines(2, &["10".to_string(), "11".to_string()]);
        let blank = " ".repeat(10);
        assert_eq!(got.len(), 5);
        assert_eq!(got[0], blank);
        assert_eq!(got[2], "    \u{2588}\u{2584}    ");
        assert_eq!(got[4], blank);
    }

    #[test]
    fn the_qr_code_goes_black_on_white_behind_two_plain_spaces() {
        let rows = ["101".to_string(), "010".to_string(), "101".to_string()];
        out::capture::start();
        out::capture::colours();
        say_qr(3, &rows);
        let said = out::capture::take();
        let pieces = out::capture::colours();
        let lines = qr_lines(3, &rows);
        assert_eq!(pieces.len(), 2 * lines.len());
        for (two, line) in pieces.chunks(2).zip(&lines) {
            assert_eq!(two[0], ("  ".to_string(), None));
            assert_eq!(two[1], (line.clone(), Some("30;107")));
        }
        assert_eq!(said.lines().count(), lines.len());
    }

    #[test]
    fn a_window_too_short_for_the_code_is_told_to_zoom_out() {
        let note = short_window(23, 20).unwrap();
        assert!(
            note.contains("the code is 20 rows and the window shows 23"),
            "{note}"
        );
        assert_eq!(short_window(24, 20), None);
    }

    /// A scratch root with a pairing that waits, one answer to it in, and no
    /// channel to push anything through.
    fn pairing(name: &str, trusted: bool, seconds: i64) -> (std::path::PathBuf, Notify) {
        let dir = std::env::temp_dir().join(format!("chatq-wait-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let until = (chrono::Utc::now() + chrono::Duration::seconds(seconds)).to_rfc3339();
        let plain = |v: &str| serde_json::json!({"value": v, "protected": false});
        let cfg = serde_json::json!({"toast": false, "reply": {"on": true,
            "topic": plain("scratch-topic-of-no-one"), "trustJoin": trusted,
            "pairing": {"id": "p1", "expires": until, "joinOnly": trusted}}});
        std::fs::write(dir.join("data").join("config.json"), cfg.to_string()).unwrap();
        let answer = serde_json::json!({"pairCandidates": [{"id": "c1", "pid": "p1",
            "label": "Test phone", "code": "123 456",
            "d": plain("BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc"),
            "at": "2999-01-01T00:00:00Z", "expires": "2999-01-01T00:00:00Z"}]});
        std::fs::write(dir.join("data").join("replies.json"), answer.to_string()).unwrap();
        let n = Notify::new(
            &dir.to_string_lossy(),
            chatq_core::time::Flavour::Core,
            None,
        );
        (dir, n)
    }

    #[test]
    fn waiting_asks_about_the_answers_code_and_a_yes_pairs_it() {
        let (dir, n) = pairing("yes", false, 120);
        let asked = std::cell::RefCell::new(Vec::new());
        out::capture::start();
        wait(&n, &|q| {
            asked.borrow_mut().push(q.to_string());
            true
        });
        let said = out::capture::take();
        assert_eq!(*asked.borrow(), ["  same code on the phone?"]);
        assert!(
            said.contains("Test phone answered - code 123 456"),
            "{said}"
        );
        assert!(said.contains("paired - Test phone"), "{said}");
        assert!(n.waiting().paired);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_question_that_cannot_be_asked_is_a_no_and_pairs_nothing() {
        let (dir, n) = pairing("no", false, 4);
        out::capture::start();
        wait(&n, &|q| crate::ask::confirm_on(None, q, false));
        let said = out::capture::take();
        assert!(
            said.contains("not asked: no console to ask on, so it is no"),
            "{said}"
        );
        assert!(said.contains("not that one - still waiting"), "{said}");
        assert!(!n.waiting().paired);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn waiting_on_a_trusted_pairing_asks_nothing_and_says_paired() {
        let (dir, n) = pairing("trusted", true, 120);
        let root = dir.to_string_lossy().into_owned();
        // the watcher's poll takes the first answer while this waits
        let poll = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(2));
            let other = Notify::new(&root, chatq_core::time::Flavour::Core, None);
            assert!(other.confirm_trusted().is_some_and(|r| r.is_ok()));
        });
        out::capture::start();
        wait(&n, &|_| panic!("a trusted pairing asked"));
        let said = out::capture::take();
        poll.join().unwrap();
        assert!(!said.contains("answered - code"), "{said}");
        assert!(said.contains("paired - Test phone"), "{said}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
