//! The usage alerts' send halves: the claim in
//! data/usage-alerts.json, the soon alert's text and the reset alert whole, as
//! [Use-ChatqUsageAlertState], [Send-ChatqUsageSoon] and
//! [Send-ChatqUsageReset] in src/phone-extras.ps1 do them. Which lanes are due
//! is chatq-core's [gates::usage_soon]. Vector: native/vectors/usage-keys.json
//! (the keys the file holds after, and whether an alert was asked for and its
//! event and kind: what PowerShell reads back); the texts are what a person
//! reads, pinned by the unit tests below, not by a PowerShell vector.
//!
//! As held.rs, the sender's own state is parameters, not an Env: the Env
//! trait comes with the sender. `send` is `Send-ChatqAlert 'usage'
//! <text> <priority> -UsageKind <kind>`, whose answer neither alert reads.

use crate::look::DOT;
use chatq_core::board::{self, clock_time};
use chatq_core::culture::Culture;
use chatq_core::gates::{self, BlockedLane};
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone, date_of_in};
use chatq_core::usagealert;
use serde_json::Value;
#[cfg(test)]
use std::fs;
#[cfg(test)]
use std::path::PathBuf;

/// What the functions here need to know of the moment and the world: the
/// data folder, `Get-Date`, the edition whose JSON grammar reads the file, the
/// zone and culture a time is shown in, and the watcher's log
/// (Write-ChatqWatchLog's file: the caller's).
pub struct Ctx<'a> {
    pub paths: &'a Paths,
    pub now: Instant,
    pub fl: Flavour,
    pub zone: Zone,
    pub culture: &'a Culture,
    pub log: &'a dyn Fn(&str),
}

#[cfg(test)]
fn file(p: &Paths) -> PathBuf {
    p.usage_alerts()
}

/// [Use-ChatqUsageAlertState](src/phone-extras.ps1) with the one block both
/// alerts give it: `key` recorded with the time now, only when it is not
/// there. Ok(true) when this call recorded it, Ok(false) when it was there,
/// Err when the lock cannot be had or the save fails; and then the caller
/// sends nothing, and the next pass tries again
/// ([chatq_core::usagealert::claim_all]).
pub fn claim(cx: &Ctx, key: &str) -> Result<bool, String> {
    let store = usagealert::Ctx {
        paths: cx.paths,
        now: cx.now,
        fl: cx.fl,
        zone: cx.zone,
    };
    let claims = [usagealert::Claim {
        top: key.to_string(),
        keys: vec![key.to_string()],
    }];
    Ok(usagealert::claim_all(&store, &claims)?.contains(&true))
}

/// `Get-ChatqLaneQueued $lane $jobs | Where-Object { notBefore not past
/// until }`: the jobs the soon alert counts.
fn soon_jobs<'a>(cx: &Ctx, lane: &str, until: Instant, queued: &'a [Value]) -> Vec<&'a Value> {
    queued
        .iter()
        .filter(|j| {
            ieq(&to_ps_string(get(Some(j), "state")), "queued")
                && ieq(&gates::lane(j), lane)
                && !date_of_in(get(Some(j), "notBefore"), cx.fl, cx.zone)
                    .is_some_and(|nb| nb > until)
        })
        .collect()
}

/// The send half of [Send-ChatqUsageSoon](src/phone-extras.ps1) for one lane
/// [gates::usage_soon] found due: the claim, then the key into `usage_sent`
/// (whether the claim said go or not: PowerShell sets
/// `$script:ChatqUsageSent[$key]` before it tests `$go`), then the alert,
/// `<lane> resets <time> · <n> queued · it goes then`, and the log line. With
/// several queued the words say how they go at `slots` at once
/// ([board::go_words]): `one at a time` at 1, else `k at once` or `k at a
/// time`, k the smaller of `slots` and the chats among them.
/// Ok(true) when it was sent, Ok(false) when the key was claimed already.
/// Err when the claim threw: nothing is added to `usage_sent` (the retry would
/// be lost), `soon_tried_at` is set to now, the log says `usage soon alert:
/// <why>`, and the caller stops for this pass.
pub fn usage_soon(
    cx: &Ctx,
    lane: &BlockedLane,
    queued: &[Value],
    slots: u32,
    usage_sent: &mut Vec<String>,
    soon_tried_at: &mut Option<Instant>,
    send: &mut dyn FnMut(&str, i32, &str),
) -> Result<bool, String> {
    let jobs = soon_jobs(cx, lane.lane, lane.until, queued);
    if jobs.is_empty() {
        return Ok(false);
    }
    let key = gates::soon_key(lane.lane, lane.until);
    let go = match claim(cx, &key) {
        Ok(go) => go,
        Err(e) => {
            *soon_tried_at = Some(cx.now);
            (cx.log)(&format!("usage soon alert: {e}"));
            return Err(e);
        }
    };
    if !usage_sent.iter().any(|k| ieq(k, &key)) {
        usage_sent.push(key);
    }
    if !go {
        return Ok(false);
    }
    // the watcher runs one job per chat, up to `slots` at once; a job with
    // no session is a chat of its own
    let then = if jobs.len() > 1 {
        format!(
            "they go then, {}",
            board::go_words(slots, jobs.len(), board::chats_of(&jobs))
        )
    } else {
        "it goes then".to_string()
    };
    let text = format!(
        "{} resets {} {DOT} {} queued {DOT} {then}",
        cx.culture.lane_name(lane.lane, cx.fl),
        clock_time(lane.until, cx.now, cx.zone),
        jobs.len()
    );
    send(&text, 0, "soon");
    (cx.log)(&format!(
        "{} resets at {} with {} queued - soon alert sent",
        lane.lane,
        cx.culture.hh_mm(&cx.zone.wall(lane.until)),
        jobs.len()
    ));
    Ok(true)
}

/// [Test-ChatqUsageLimitBlock](src/phone-extras.ps1) of a `was` as chatqd
/// writes it, `{Until, Type, ...}`: its time, when the block is a usage
/// limit: not a probe that failed, a login refused or an overload.
fn limit_until(cx: &Ctx, was: &Value) -> Option<Instant> {
    let until = date_of_in(get(Some(was), "Until"), cx.fl, cx.zone)?;
    let kind = to_ps_string(get(Some(was), "Type"));
    let not_limit = ["probe failed", "login needed", "overloaded"];
    (!not_limit.iter().any(|k| ieq(&kind, k))).then_some(until)
}

/// [Get-ChatqUsageAlertConfig](src/phone-extras.ps1)'s `Reset`: on unless
/// usage.reset is the boolean false.
fn reset_on(cfg: &Value) -> bool {
    let usage = get(Some(cfg), "usage").filter(|u| truthy(Some(u)));
    !matches!(get(usage, "reset"), Some(Value::Bool(false)))
}

/// [Send-ChatqUsageReset](src/phone-extras.ps1): the alert for a lane that was
/// limited and probes allowed with two or more prompts queued in it, before
/// `job` runs. One per lane and reset: `r|<lane>|<epoch minutes>` is claimed.
/// `was` is the block the lane had; `jobs` the jobs file as read at that
/// moment (the queued count is a disk read in PowerShell). True when it went;
/// never fails.
pub fn usage_reset(
    cx: &Ctx,
    cfg: &Value,
    job: &Value,
    was: &Value,
    jobs: &[Value],
    send: &mut dyn FnMut(&str, i32, &str),
) -> bool {
    let Some(until) = limit_until(cx, was) else {
        return false;
    };
    if !reset_on(cfg) {
        return false;
    }
    let lane = gates::lane(job);
    let queued = jobs
        .iter()
        .filter(|j| {
            ieq(&to_ps_string(get(Some(j), "state")), "queued") && ieq(&gates::lane(j), &lane)
        })
        .count();
    if queued < 2 {
        return false;
    }
    let key = format!("r|{lane}|{}", until.timestamp().div_euclid(60));
    match claim(cx, &key) {
        Ok(true) => {}
        Ok(false) => return false,
        Err(e) => {
            (cx.log)(&format!("usage reset alert: {e}"));
            return false;
        }
    }
    let text = format!(
        "{} limit reset {DOT} {queued} queued {DOT} sending #{} now",
        cx.culture.lane_name(&lane, cx.fl),
        to_ps_string(get(Some(job), "seq"))
    );
    send(&text, 1, "reset");
    (cx.log)(&format!(
        "{lane} limit reset with {queued} queued - reset alert sent"
    ));
    true
}

#[cfg(test)]
mod tests;
