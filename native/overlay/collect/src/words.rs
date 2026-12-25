//! The rows' words, each function named for the PowerShell one it ports:
//! [Get-ChatOverlayStateWords](src/overlay-data.ps1),
//! [Get-ChatOverlayStateText](src/overlay-data.ps1),
//! [Get-ChatAge](src/core.ps1), [Format-ChatTitle](src/core.ps1),
//! [Get-ChatOverlayWhere](src/overlay-data.ps1),
//! [Format-ChatOverlayBackground](src/overlay-data.ps1),
//! [Format-ChatOverlayCutOff](src/overlay-data.ps1),
//! [Format-ChatOverlayResetAt](src/overlay-data.ps1),
//! [Get-ChatOverlayCutOffReset](src/overlay-data.ps1),
//! [Format-ChatOverlayDeferral](src/overlay-data.ps1) with
//! [Format-ChatqDeferWhy](src/alerts.ps1),
//! [Format-ChatRestartCause](src/host-work.ps1),
//! [Get-ChatOverlayRowClock](src/overlay-data.ps1), and the `Split-Path
//! -Leaf` and 240-unit prompt cut of
//! [Get-ChatOverlayRows](src/overlay-data.ps1).
//!
//! PowerShell's ways are kept: `-eq`, `-in`, `-match` and `switch` ignore
//! case, lengths are UTF-16 units, wall-clock times are compared as the
//! local DateTimes PowerShell holds, and day and month names are the
//! invariant culture's. Pinned by native/vectors/overlay-rows.json
//! (tests/vectors/overlay-rows.ps1).

use crate::types::{AutoState, BgInfo, CutOff, DOT, ELLIPSIS, Env, Row, wall_of_ms};
use chatq_core::board;
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::time::{Flavour, Instant, Zone, date_of_in};
use chatq_core::whyheld::WhyHeld;
use chrono::{Duration, NaiveDateTime};
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

// ---------------------------------------------------------------- PS casts

/// `[int]$x`: 0 for none; a fraction rounds half to even; a string reads as
/// a number (one that is none is 0, where PowerShell would throw).
pub fn ps_int(v: Option<&Value>) -> i32 {
    ps_int64(v).map_or(0, |n| n.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
}

/// `[int64]$x` of a JSON value: None where PowerShell's cast throws.
pub fn ps_int64(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Null => Some(0),
        Value::Bool(b) => Some(i64::from(*b)),
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().and_then(round_f64)),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                return Some(0);
            }
            t.parse::<i64>()
                .ok()
                .or_else(|| t.parse::<f64>().ok().and_then(round_f64))
        }
        _ => None,
    }
}

fn round_f64(f: f64) -> Option<i64> {
    let r = f.round_ties_even();
    (r.is_finite() && r >= i64::MIN as f64 && r < i64::MAX as f64).then_some(r as i64)
}

/// [ConvertTo-ChatOverlayMs](src/overlay-data.ps1) of a value that is no
/// DateTime (a registry stamp): `$null` and `''` give None, else
/// `[int64]$When`, None where that throws.
pub fn overlay_ms(v: Option<&Value>) -> Option<i64> {
    match v {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.is_empty() => None,
        v => ps_int64(v),
    }
}

/// `[string]$x`
pub fn text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        v => to_ps_string(v),
    }
}

/// A field of a row or a job, as `[string]$o.name` reads it.
pub fn field<'a>(o: &'a Row, name: &str) -> Option<&'a Value> {
    o.get(name).or_else(|| {
        o.iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v)
    })
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `$s.Substring(0, $n)` in UTF-16 units; a surrogate cut in half becomes
/// U+FFFD, as it does on its way to disk.
fn cut_units(s: &str, n: usize) -> String {
    let u: Vec<u16> = s.encode_utf16().take(n).collect();
    String::from_utf16_lossy(&u)
}

// ---------------------------------------------------------------- text

/// [Format-ChatTitle](src/core.ps1), chatq-core's one copy.
pub use chatq_core::title::format_title;

/// A row's prompt: past 240 UTF-16 units, the first 239 and an ellipsis,
/// with no trim and no surrogate guard.
pub fn cap_prompt(text: &str) -> String {
    if units(text) > 240 {
        format!("{}{ELLIPSIS}", cut_units(text, 239))
    } else {
        text.to_string()
    }
}

/// `Split-Path ($cwd.TrimEnd('\', '/')) -Leaf`, '' for no cwd. Probed
/// under both editions (tests/vectors/overlay-rows.ps1): a drive alone
/// (`C:\` trimmed to `C:`) gives `C:\`, its root taken as the drive's
/// current location; a UNC share's root gives '' on 5.1, the share on 7;
/// a drive-relative `Q:foo` stays whole. Not ported: what a drive that
/// exists gives (its current location's leaf for `C:`, `foo` for
/// `C:foo`), `.` and `..` segments, which Split-Path resolves against the
/// host's current location, and a cwd of slashes alone, on which
/// Split-Path throws. So a chat in the root of a drive that exists (`D:\`)
/// is `D:\` here and, in PowerShell, the leaf of the host's current folder
/// on D: - a known difference, left as is.
// Deferred: DEFERRED.md "A chat open in a bare root, and the overlay's rows"
pub fn project_leaf(cwd: &str, fl: Flavour) -> String {
    if cwd.is_empty() {
        return String::new();
    }
    let p = cwd.trim_end_matches(['\\', '/']);
    let b = p.as_bytes();
    if b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return format!("{p}\\");
    }
    let unc = p.strip_prefix("\\\\").or_else(|| p.strip_prefix("//"));
    if let Some(rest) = unc
        && fl == Flavour::Desktop
        && rest.split(['\\', '/']).count() == 2
    {
        return String::new();
    }
    match p.rfind(['\\', '/']) {
        Some(i) => p[i + 1..].to_string(),
        None => p.to_string(),
    }
}

/// [Get-ChatOverlayWhere](src/overlay-data.ps1): `vscode`, `run` for an
/// SDK entrypoint (case-sensitive: `-cin`), `terminal`, or '' for none.
pub fn where_of(entrypoint: &str) -> &'static str {
    if entrypoint.is_empty() {
        ""
    } else if ieq(entrypoint, "claude-vscode") {
        "vscode"
    } else if ["sdk-cli", "sdk-ts", "sdk-py"].contains(&entrypoint) {
        "run"
    } else {
        "terminal"
    }
}

/// [Format-ChatOverlayBackground](src/overlay-data.ps1)
pub fn background_words(b: &BgInfo) -> String {
    let n = b.count;
    if n <= 0 {
        return String::new();
    }
    for (have, word) in [
        (b.workflows, "workflow"),
        (b.agents, "agent"),
        (b.shells, "shell"),
    ] {
        if have == n {
            return if n == 1 {
                word.into()
            } else {
                format!("{n} {word}s")
            };
        }
    }
    "background".into()
}

/// A model id as it is said: `claude-opus-5-6` is `Opus 5.6`,
/// `claude-haiku-4-5-20251001` `Haiku 4.5`, a bare `sonnet` `Sonnet`. An id
/// of another shape is said as it is.
pub fn model_words(id: &str) -> String {
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    let mut parts: Vec<&str> = id
        .strip_prefix("claude-")
        .unwrap_or(id)
        .split('-')
        .collect();
    if parts.len() > 1 && parts.last().is_some_and(|p| p.len() == 8 && digits(p)) {
        parts.pop();
    }
    let family = parts.remove(0);
    if family.is_empty()
        || !family.bytes().all(|b| b.is_ascii_alphabetic())
        || !parts.iter().all(|p| digits(p) && p.len() <= 2)
    {
        return id.into();
    }
    let mut name = family.to_ascii_lowercase();
    name[..1].make_ascii_uppercase();
    if !parts.is_empty() {
        name.push(' ');
        name.push_str(&parts.join("."));
    }
    name
}

/// [Format-ChatRestartCause](src/host-work.ps1)
pub fn restart_cause(cause: &str) -> &'static str {
    if ieq(cause, "oom") {
        "VS Code ran out of memory"
    } else if ieq(cause, "crash") {
        "VS Code crashed"
    } else {
        "VS Code restarted"
    }
}

/// What a Continue said it did, for the console's status and the reset ask:
/// [Format-ChatqContinueSay](src/commands.ps1) ported. How many it queued,
/// that they go ahead of the prompts waiting and one at a time (the watcher
/// runs one job, then the next), and how many already had one. A restart's
/// chats have no limit to wait for, so their words leave that part out.
/// `queued` continues made, `had` chats that had one already; `restart`:
/// every one of them is a chat a window's restart cut off. A count below 1
/// queues none; any `had` but 0 is said, a negative one too, as PowerShell
/// reads it as true. The host says them to the Slint console
/// (`say`), whose model shows the same words. `slots` is the N the watcher
/// runs with: the continues are one per chat, so "one at a time" is
/// [board::go_words] of them (the same words at 1).
pub fn continue_say(queued: i64, had: i64, restart: bool, slots: u32) -> String {
    let go = board::go_words(slots, queued.max(0) as usize, queued.max(0) as usize);
    let how = if queued < 1 {
        String::new()
    } else if restart {
        if queued > 1 {
            format!(" ahead of the prompts waiting - {go}")
        } else {
            " ahead of the prompts waiting".to_string()
        }
    } else if queued > 1 {
        format!(" ahead of the prompts waiting - {go}, each when its limit is over")
    } else {
        " ahead of the prompts waiting - it goes when its limit is over".to_string()
    };
    let plural = if queued != 1 { "s" } else { "" };
    let had_say = if had != 0 {
        format!("; {had} had one already")
    } else {
        String::new()
    };
    format!("queued {queued} continue{plural}{how}{had_say}")
}

// ---------------------------------------------------------------- times

/// [Get-ChatAge](src/core.ps1) of an age in ms: `now`, `Nm`, `Nh`, `Nd`,
/// `Nmo`, `Ny`, floored.
pub fn chat_age(ms: i64) -> String {
    let s = ms / 1000;
    if ms < 60_000 {
        "now".into()
    } else if s < 3600 {
        format!("{}m", ms / 60_000)
    } else if s < 86_400 {
        format!("{}h", ms / 3_600_000)
    } else if s < 2_592_000 {
        format!("{}d", ms / 86_400_000)
    } else if s < 31_536_000 {
        format!("{}mo", ms / 2_592_000_000)
    } else {
        format!("{}y", ms / 31_536_000_000)
    }
}

/// Get-ChatAge of `when` at `now`: a difference of local wall-clock times,
/// as `[datetime]::Now - $When` is, so an hour off across a DST change.
pub fn chat_age_at(when: NaiveDateTime, now: NaiveDateTime) -> String {
    chat_age((now - when).num_milliseconds())
}

/// [Format-ChatqClockTime](src/phone-extras.ps1): `13:00` on `now`'s
/// date, `Tue 13:00` on any other, invariant.
pub fn clock_time(at: NaiveDateTime, now: NaiveDateTime) -> String {
    let fmt = if at.date() == now.date() {
        "%H:%M"
    } else {
        "%a %H:%M"
    };
    at.format(fmt).to_string()
}

/// [Format-ChatOverlayWhen](src/overlay-data.ps1): `14:05` today, `Fri
/// 14:05` under six days back (or ahead), `Oct 5` before, invariant.
pub fn overlay_when(at: NaiveDateTime, now: NaiveDateTime) -> String {
    let fmt = if at.date() == now.date() {
        "%H:%M"
    } else if now - at < Duration::days(6) {
        "%a %H:%M"
    } else {
        "%b %-d"
    };
    at.format(fmt).to_string()
}

/// [Format-ChatOverlayResetAt](src/overlay-data.ps1): a reset still ahead
/// of `now` as a clock time, '' for none (0 is none) or one past.
pub fn reset_at(resets_at: Option<i64>, now: Instant, zone: Zone) -> String {
    let Some(ms) = resets_at.filter(|&m| m != 0) else {
        return String::new();
    };
    let Some(at) = wall_of_ms(ms, zone) else {
        return String::new();
    };
    let n = zone.wall(now);
    if at <= n {
        return String::new();
    }
    clock_time(at, n)
}

/// [Format-ChatOverlayCutOff](src/overlay-data.ps1): what a cut-off chat
/// waits on; `auto`'s words first.
pub fn cut_off_words(c: &CutOff, auto: Option<&AutoState>, now: Instant, zone: Zone) -> String {
    if let Some(a) = auto.filter(|a| !a.words.is_empty()) {
        return a.words.clone();
    }
    if ieq(&c.why, "overloaded") {
        return "529 - waits for Claude".into();
    }
    if ieq(&c.why, "restart") {
        return format!("cut off - {}", restart_cause(&c.cause));
    }
    let at = reset_at(c.resets_at, now, zone);
    if !at.is_empty() {
        return format!("cut off - resets {at}");
    }
    "cut off - limit over".into()
}

/// [Get-ChatOverlayCutOffReset](src/overlay-data.ps1): the reset's ms, a
/// past one too; None for a 529 or a restart.
pub fn cut_off_reset(c: &CutOff) -> Option<i64> {
    if ieq(&c.why, "overloaded") || ieq(&c.why, "restart") {
        return None;
    }
    c.resets_at
}

/// [Get-ChatOverlayRows](src/overlay-data.ps1)'s `$stopOf`: what stopped a
/// cut-off - its `Why` as it is (a limit's, `overloaded`), but for a
/// restart what ended the window's chats: `oom` or `crash` as the cause
/// has it, else `restart`.
pub fn stop_of(c: &CutOff) -> String {
    if !ieq(&c.why, "restart") {
        return c.why.clone();
    }
    if ieq(&c.cause, "oom") || ieq(&c.cause, "crash") {
        return c.cause.clone();
    }
    "restart".into()
}

/// [Format-ChatqDeferWhy](src/alerts.ps1): a background command (since
/// when), you in the chat's tab and so on; None for busy and auto-continue's
/// hold ([WhyHeld::shown]).
pub fn defer_why(job: &Value, now: Instant, env: &Env) -> Option<String> {
    WhyHeld::of_defer(job, now, env.fl, env.zone).shown()
}

/// [Format-ChatOverlayDeferral](src/overlay-data.ps1): a queued job's
/// wait while its hold (`deferUntil`) is still ahead of `now`.
pub fn deferral(job: &Value, now: Instant, env: &Env) -> Option<String> {
    if !job.is_object() || !ieq(&text(get(Some(job), "state")), "queued") {
        return None;
    }
    let du = date_of_in(get(Some(job), "deferUntil"), env.fl, env.zone)?;
    if env.zone.wall(du) <= env.zone.wall(now) {
        return None;
    }
    defer_why(job, now, env)
}

// ---------------------------------------------------------------- state

fn eta_sends() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^(\d|[A-Z][a-z]{2} \d)").expect("the eta pattern"))
}

/// [Get-ChatOverlayStateWords](src/overlay-data.ps1): a row's state, and
/// a job it carries as a badge (`#1 sends 17:10 · idle`); a cut-off row's
/// detail alone.
pub fn state_words(row: &Row) -> String {
    let status = text(field(row, "status"));
    let detail = field(row, "detail");
    let lower = status.to_lowercase();
    let mut what = match lower.as_str() {
        "waiting" if truthy(detail) => text(detail),
        "waiting" | "needs-input" => "needs you".into(),
        "busy" if truthy(detail) => text(detail),
        "busy" => "working".into(),
        "running" => "running".into(),
        // a chat whose job's watch tab is all that is open says how the
        // job ended (the row's `ended`) where it would say idle
        "idle" => match text(field(row, "ended")) {
            e if e.is_empty() => "idle".into(),
            e => e,
        },
        "cutoff" => return text(detail),
        _ => status.clone(),
    };
    let mut badge = String::new();
    let job = field(row, "job");
    if truthy(job) {
        let j = job.expect("a truthy job");
        let state = text(get(Some(j), "state"));
        let eta = get(Some(j), "eta");
        let jt = match state.to_lowercase().as_str() {
            "queued" => {
                let wait = get(Some(j), "wait");
                if truthy(wait) {
                    text(wait)
                } else if !truthy(eta) {
                    "queued".into()
                } else if eta_sends().is_match(&text(eta)) {
                    format!("sends {}", text(eta))
                } else {
                    text(eta)
                }
            }
            "running" => "running".into(),
            "needs-input" => "needs you".into(),
            _ => state.clone(),
        };
        let seq = text(get(Some(j), "seq"));
        if ieq(&text(field(row, "kind")), "job") || ieq(&status, &state) {
            what = format!("#{seq} {jt}");
        } else {
            badge = format!("#{seq} {jt} {DOT} ");
        }
    }
    format!("{badge}{what}")
}

/// [Get-ChatOverlayStateText](src/overlay-data.ps1): the state words and,
/// but for a cut-off or a queued row, the age of its since at `age_now`
/// (PowerShell's own `[datetime]::Now`, not the pass's).
pub fn state_text(row: &Row, age_now: Instant, zone: Zone) -> String {
    let words = state_words(row);
    let status = text(field(row, "status"));
    if ieq(&status, "cutoff") {
        return words;
    }
    let since = field(row, "since");
    if truthy(since)
        && !ieq(&status, "queued")
        && let Some(when) = ps_int64(since).and_then(|ms| wall_of_ms(ms, zone))
    {
        return format!("{words} {}", chat_age_at(when, zone.wall(age_now)));
    }
    words
}

/// [Get-ChatOverlayRowClock](src/overlay-data.ps1): what a row's clock
/// counts, the panel's to draw (`model.rs::row_clock` there).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowClock {
    /// `From`: up from its since
    pub from: Option<i64>,
    /// `To`: down to a reset or a send time
    pub to: Option<i64>,
    /// `Hold`: a queued job's
    pub hold: bool,
}

/// Get-ChatOverlayRowClock of a row.
pub fn row_clock(row: &Row) -> RowClock {
    let st = text(field(row, "status"));
    let ms = |k: &str| {
        field(row, k)
            .filter(|v| truthy(Some(v)))
            .and_then(|v| ps_int64(Some(v)))
    };
    let mut c = RowClock {
        from: ms("since"),
        to: None,
        hold: ieq(&st, "queued"),
    };
    if c.hold {
        c.from = None;
        c.to = ms("sendAt");
    } else if ieq(&st, "cutoff") {
        c.to = ms("resetsAt");
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_codex_held_job_says_whose_window_to_reload() {
        let env = Env::real(Flavour::Desktop);
        let now = chrono::Utc::now();
        let said = "held by VS Code's Codex extension - reload its window";
        for why in ["codex-held", "Codex-Held"] {
            let job = serde_json::json!({ "deferWhy": why });
            assert_eq!(defer_why(&job, now, &env).as_deref(), Some(said));
        }
    }

    #[test]
    fn an_antigravity_held_job_says_to_close_the_other_session() {
        let env = Env::real(Flavour::Desktop);
        let now = chrono::Utc::now();
        let said = "open in another Antigravity session - close it there";
        for why in ["antigravity-held", "Antigravity-Held"] {
            let job = serde_json::json!({ "deferWhy": why });
            assert_eq!(defer_why(&job, now, &env).as_deref(), Some(said));
        }
    }
}
