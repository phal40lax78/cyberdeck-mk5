//! The usage reserve (src/queue.ps1): part of the 5 h and weekly windows kept
//! free for the user's own work, a queued job waiting while a window is that
//! much used. A held window stays held until it resets, so the hold is one
//! more time in [gates::due_time], as a lane's limit is, and its words
//! (`keeps 20% of 5h`) are the board's ([board::eta](crate::board::eta)). The
//! figure is the overlay's (data/overlay.json `header.usage`): none usable,
//! no hold. Vectors: native/vectors/reserve.json (tests/vectors/reserve.ps1).

use crate::config::read_config;
use crate::gates::{self, AFTER_RESET_SECONDS};
use crate::json::{self, ieq};
use crate::paths::{Paths, folder_key};
use crate::time::{Flavour, Instant};
use chrono::{DateTime, TimeDelta};
use serde_json::Value;

/// A figure older than this holds nothing (`TotalMinutes -gt 30`).
pub(crate) const FIGURE_MINUTES: i64 = 30;

/// [Get-ChatqReserve](src/queue.ps1)'s answer: the percent kept free of each
/// window, None for a window with no reserve.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reserve {
    pub five_hour: Option<i64>,
    pub week: Option<i64>,
}

/// What a lane waits for: [Get-ChatqReserveHold](src/queue.ps1)'s
/// `@{ Until; Why }`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hold {
    /// a held window's reset plus [AFTER_RESET_SECONDS]
    pub until: Instant,
    /// `keeps 20% of 5h`
    pub why: String,
}

/// [Get-ChatqReserve](src/queue.ps1): `usage.reserve` of config.json, the
/// windows named with a whole number 1 to 99; None when none is.
pub fn reserve_of(cfg: &Value) -> Option<Reserve> {
    let r = json::get(json::get(Some(cfg), "usage"), "reserve");
    let pick = |k: &str| {
        match json::get(r, k) {
            Some(Value::Number(n)) => n.as_i64(),
            _ => None,
        }
        .filter(|n| (1..=99).contains(n))
    };
    let out = Reserve {
        five_hour: pick("5h"),
        week: pick("week"),
    };
    (out != Reserve::default()).then_some(out)
}

/// A number of a figure as a `[double]` or `[int64]` cast takes it: a number,
/// or a string that reads as one; anything else (a missing field) is 0.
pub(crate) fn num(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// An epoch-milliseconds field as an instant, None for a missing or zero one
/// (`-not $x`) and for one past DateTime's range.
pub(crate) fn at_of(v: Option<&Value>) -> Option<Instant> {
    json::truthy(v)
        .then(|| DateTime::from_timestamp_millis(num(v).round() as i64))
        .flatten()
}

/// [Get-ChatqUsageFigure](src/queue.ps1): the entry of `header.usage[]` for
/// `provider` that can be relied on, shared by the reserve and by a job for
/// spare quota. None for one that is stale or over 30 minutes old, one for
/// no such provider, or one asked under another home than the lane's
/// (`home`, empty for the default one).
pub(crate) fn figure<'a>(
    usage: &'a [Value],
    provider: &str,
    home: &str,
    now: Instant,
) -> Option<&'a Value> {
    let e = usage.iter().find(|e| {
        json::truthy(Some(e))
            && ieq(
                &json::to_ps_string(json::get(Some(e), "provider")),
                provider,
            )
    })?;
    if json::truthy(json::get(Some(e), "stale")) {
        return None;
    }
    let at = at_of(json::get(Some(e), "at"))?;
    if now - at > TimeDelta::minutes(FIGURE_MINUTES) {
        return None;
    }
    if !home.is_empty() {
        let eh = json::to_ps_string(json::get(Some(e), "home"));
        if eh.is_empty() || folder_key(&eh) != folder_key(home) {
            return None;
        }
    }
    Some(e)
}

/// A figure's `windows`, one or a list, as `@(Get-ChatField $e 'windows')`.
pub(crate) fn windows(e: &Value) -> &[Value] {
    match json::get(Some(e), "windows") {
        Some(Value::Array(a)) => a.as_slice(),
        Some(w) => std::slice::from_ref(w),
        None => &[],
    }
}

/// [Get-ChatqReserveHold](src/queue.ps1): whether the reserve holds a job of
/// `provider` (and `home`, when its lane names one) back. `usage` is
/// `header.usage[]`. A window holds when its percent is at or past 100 minus
/// its reserve, until its reset and a minute; the latest of those, the first
/// of two alike. Only the `5h` and `week` windows count. No hold on a figure
/// that is stale or over 30 minutes old, one for no such provider, one asked
/// under another home than the lane's, or a window whose reset plus a
/// minute is not ahead.
pub fn hold(
    usage: &[Value],
    reserve: &Reserve,
    provider: &str,
    home: &str,
    now: Instant,
) -> Option<Hold> {
    if *reserve == Reserve::default() {
        return None;
    }
    let e = figure(usage, provider, home, now)?;
    let mut best: Option<Hold> = None;
    for w in windows(e).iter().filter(|w| json::truthy(Some(w))) {
        let label = json::to_ps_string(json::get(Some(w), "label")).to_lowercase();
        let n = match label.as_str() {
            "5h" => reserve.five_hour,
            "week" => reserve.week,
            _ => None,
        };
        let Some(n) = n else { continue };
        if num(json::get(Some(w), "percent")) < (100 - n) as f64 {
            continue;
        }
        let Some(rs) = at_of(json::get(Some(w), "resetsAt")) else {
            continue;
        };
        // the minute after the reset holds with no state: a window is
        // dropped only once its reset + 60 s is past (the percent is from
        // before the reset and still reads high)
        let until = rs + TimeDelta::seconds(AFTER_RESET_SECONDS);
        if until <= now {
            continue;
        }
        if best.as_ref().is_none_or(|b| until > b.until) {
            best = Some(Hold {
                until,
                why: format!("keeps {n}% of {label}"),
            });
        }
    }
    best
}

/// `header.usage[]` of data/overlay.json as the overlay wrote it, empty when
/// the file is missing or unreadable
/// ([Read-ChatqOverlayUsage](src/queue.ps1)).
pub fn overlay_usage(p: &Paths, fl: Flavour) -> Vec<Value> {
    let s = json::ps_return(crate::fsx::read_json(&p.overlay(), fl), fl);
    let usage = json::get(json::get(s.as_ref(), "header"), "usage");
    let all = match usage {
        Some(Value::Array(a)) => a.clone(),
        Some(v) => vec![v.clone()],
        None => Vec::new(),
    };
    all.into_iter().filter(|e| json::truthy(Some(e))).collect()
}

/// [Get-ChatqReserveHolds](src/queue.ps1): the hold of each lane of `jobs`,
/// lane first, none for a lane it does not hold. Empty with no reserve set,
/// before overlay.json is read. A lane is a case-blind key: the first job of
/// a lane speaks for it.
pub fn holds(p: &Paths, jobs: &[Value], now: Instant, fl: Flavour) -> Vec<(String, Hold)> {
    let mut out: Vec<(String, Hold)> = Vec::new();
    let Some(r) = reserve_of(&read_config(&p.config(), fl)) else {
        return out;
    };
    if jobs.is_empty() {
        return out;
    }
    let usage = overlay_usage(p, fl);
    let mut seen: Vec<String> = Vec::new();
    for j in jobs {
        let lane = gates::lane(j);
        if seen.iter().any(|s| ieq(s, &lane)) {
            continue;
        }
        let provider = json::to_ps_string(json::get(Some(j), "provider"));
        let home = json::to_ps_string(json::get(Some(j), "home"));
        if let Some(h) = hold(&usage, &r, &provider, &home, now) {
            out.push((lane.clone(), h));
        }
        seen.push(lane);
    }
    out
}

/// A lane's entry of [holds]' answer, lanes being case-blind keys.
pub fn of_lane<'a>(holds: &'a [(String, Hold)], lane: &str) -> Option<&'a Hold> {
    holds.iter().find(|(l, _)| ieq(l, lane)).map(|(_, h)| h)
}
