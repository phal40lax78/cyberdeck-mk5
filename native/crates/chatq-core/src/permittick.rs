//! [Update-ChatqPermitRequests](src/permit.ps1): what the watcher does with a
//! run's permission requests at a tick the gate ([crate::permitgate::due])
//! opened.
//!
//! Each new request the bridge wrote is checked - this run's, a deadline no
//! further than `permit.waitMinutes`, a tool call the stream really showed
//! (within 10 s), still ready, 20 an hour - and sent to the phone, or
//! declined. Each one sent is then looked at again: answered (the bridge
//! marks the file), withdrawn by claude, or run out.
//!
//! The request files and `<rid>.sent.json` are read and written here; the
//! push, the registry, the log and the job are a [TickIo]'s.
//!
//! PowerShell's Restore-ChatqPermitSent has no twin: `Seen` and `Open` live
//! in chatqd's memory for as long as the run they are of, and a run's folder
//! is made afresh at its start.
//!
//! Vector: native/vectors/permit-gate.json.

use crate::culture::Culture;
use crate::fsx::{read_json, save_text};
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::permitbridge::digest;
use crate::permitgate::{Listed, WINDOW};
use crate::permitrun::{Ready, TOOL, json_text};
use crate::run::{Open, Seen};
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_utc};
use chrono::TimeDelta;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

/// Test-ChatqPermitHourly: so many permission pushes in an hour, from every
/// run of this watcher.
pub const HOURLY: usize = 20;

/// The effects of a tick outside the run's folder. An Err is where PowerShell
/// throws: the tick ends there and says so in watcher.log.
pub trait TickIo {
    /// [Test-ChatqPermitReady](src/permit.ps1) of the job, on the settings as
    /// they are now
    fn ready(&mut self) -> Result<Ready, String>;
    /// [Send-ChatqPermitAlert](src/permit.ps1) of `req`: the alert's id, or
    /// why the push did not go
    fn push(&mut self, req: &Value, digest: &str, until: Instant) -> Result<String, String>;
    /// [Set-ChatqPermitEntry](src/permit.ps1): was the registry's entry open
    fn entry(&mut self, rid: &str, state: &str) -> bool;
    /// [Write-ChatqPermitLine](src/permit.ps1)
    fn line(&mut self, rid: &str, tool: &str, what: &str);
    /// the phone told that the request ended as `state`, by whatever ended it
    /// (native/SPEC.md 5.5.9; PowerShell's watcher does not say it)
    fn settled(&mut self, rid: &str, state: &str);
    /// the job's `permitWaiting`; None clears it, where it holds something
    fn waiting(&mut self, on: Option<(&str, Instant)>) -> Result<(), String>;
    /// watcher.log
    fn log(&mut self, text: &str);
}

/// The run whose requests are looked at.
pub struct TickRun<'a> {
    pub run_id: &'a str,
    /// `data/permit/<jobId>`
    pub dir: &'a Path,
    pub wait_minutes: i64,
    /// the job's number, for the log
    pub seq: &'a str,
}

pub struct TickEnv<'a> {
    pub fl: Flavour,
    pub zone: Zone,
    pub culture: &'a Culture,
}

/// What the watcher holds between ticks: the run's requests seen and open,
/// and the pushes of the last hour, whichever run they were for.
pub struct Held<'a> {
    pub seen: &'a mut BTreeMap<String, Seen>,
    pub open: &'a mut BTreeMap<String, Open>,
    pub asked: &'a mut Vec<Instant>,
}

/// One tick. `listing` is the folder as the gate read it, `tool_of` the name
/// of a tool call the stream has shown, by its id. True while any request is
/// open: the reply topic is then polled every 5 s.
pub fn tick(
    io: &mut dyn TickIo,
    run: &TickRun,
    env: &TickEnv,
    listing: &[Listed],
    tool_of: &dyn Fn(&str) -> Option<String>,
    held: &mut Held,
    now: Instant,
) -> bool {
    let done = asks(io, run, env, listing, tool_of, held, now)
        .and_then(|()| settle(io, run, env, held, now));
    match done {
        Ok(()) => !held.open.is_empty(),
        Err(why) => {
            io.log(&format!("#{} permit: {why}", run.seq));
            false
        }
    }
}

/// The requests not decided yet.
fn asks(
    io: &mut dyn TickIo,
    run: &TickRun,
    env: &TickEnv,
    listing: &[Listed],
    tool_of: &dyn Fn(&str) -> Option<String>,
    held: &mut Held,
    now: Instant,
) -> Result<(), String> {
    for l in listing {
        let rid = l.rid.as_str();
        if held.seen.get(rid).is_some_and(|s| s.done) {
            continue;
        }
        let Some(req) = l.parsed.as_ref().filter(|r| truthy(Some(r))) else {
            continue;
        };
        let seen = held.seen.entry(rid.to_string()).or_insert(Seen {
            first: now,
            done: false,
        });
        // claude gave up on it before the phone was asked (S35: a call it
        // timed out itself): nothing waits on an answer any more
        if truthy(get(Some(req), "withdrawn")) {
            seen.done = true;
            continue;
        }
        let tool = to_ps_string(get(Some(req), "tool"));
        match judge(io, run, env, rid, req, &tool, tool_of, seen.first, now)? {
            Judged::Wait => continue,
            Judged::Decline(why) => {
                seen.done = true;
                decline(io, run, env, (rid, &tool), &why, now);
            }
            Judged::Ask { until, digest } => {
                held.asked.retain(|t| *t >= now - TimeDelta::hours(1));
                if held.asked.len() >= HOURLY {
                    seen.done = true;
                    let why = format!("{HOURLY} permission alerts went out in the last hour");
                    decline(io, run, env, (rid, &tool), &why, now);
                    continue;
                }
                held.asked.push(now);
                let sent = io.push(req, &digest, until);
                seen.done = true;
                let aid = match sent {
                    Ok(aid) => aid,
                    Err(why) => {
                        let why = format!("could not reach the phone - {why}");
                        decline(io, run, env, (rid, &tool), &why, now);
                        continue;
                    }
                };
                let sent = json!({
                    "v": 1, "rid": rid, "aid": aid,
                    "until": stamp_utc(until), "at": stamp_utc(now),
                });
                save_sent(run, env, rid, &sent).map_err(|e| e.to_string())?;
                let o = Open {
                    until,
                    tool: tool.clone(),
                    mtime: None,
                };
                held.open.insert(rid.to_string(), o);
                io.waiting(Some((&tool, until)))?;
                let by = env.culture.hh_mm(&env.zone.wall(until));
                io.line(rid, &tool, &format!("asked, alert {aid}, until {by}"));
            }
        }
    }
    Ok(())
}

enum Judged {
    /// the stream has not shown its tool call yet
    Wait,
    Decline(String),
    Ask {
        until: Instant,
        digest: String,
    },
}

/// Is `req` one to ask the phone about?
#[allow(clippy::too_many_arguments)]
fn judge(
    io: &mut dyn TickIo,
    run: &TickRun,
    env: &TickEnv,
    rid: &str,
    req: &Value,
    tool: &str,
    tool_of: &dyn Fn(&str) -> Option<String>,
    first: Instant,
    now: Instant,
) -> Result<Judged, String> {
    let field = |n: &str| get(Some(req), n);
    let text = |n: &str| to_ps_string(field(n));
    let no = |why: &str| Ok(Judged::Decline(why.to_string()));
    let last = now + TimeDelta::minutes(run.wait_minutes) + TimeDelta::seconds(30);
    let until = date_of_in(field("until"), env.fl, env.zone).filter(|u| *u <= last);
    let Some(until) = until.filter(|_| text("rid") == rid && text("run") == run.run_id) else {
        return no("not a request of this run's");
    };
    // the tool call behind it, as the stream showed it: the model calling
    // decide itself would push a made-up request otherwise
    let id = text("toolUseId");
    let known = tool_of(&id).filter(|n| !id.is_empty() && !n.is_empty());
    let other = known.as_deref().is_some_and(|k| !ieq(k, tool));
    if known.is_none() || other || ieq(tool, TOOL) {
        let window = TimeDelta::from_std(WINDOW).unwrap_or(TimeDelta::MAX);
        if now - first < window && !other {
            return Ok(Judged::Wait);
        }
        return no("not a tool call of this run's");
    }
    // The input the phone will be shown must be the one the digest names: the
    // file is read as found, and a writer that changed inputRaw but kept
    // digest would have the phone approve a call it never saw. A forgery of
    // both fails the bridge's own copy of the digest, held in memory, and can
    // only run out as a deny.
    let digest = digest(rid, tool, &text("inputRaw"));
    if text("digest") != digest {
        return no("the request changed on disk after it was asked");
    }
    let ready = io.ready()?;
    if !ready.ok {
        return no(&ready.why.unwrap_or_default());
    }
    Ok(Judged::Ask { until, digest })
}

fn save_sent(run: &TickRun, env: &TickEnv, rid: &str, v: &Value) -> std::io::Result<()> {
    let path = run.dir.join(format!("{rid}.sent.json"));
    save_text(&path, &json_text(v, env.fl))
}

/// `$decline`: the bridge reads it in `<rid>.sent.json` and answers claude.
fn decline(
    io: &mut dyn TickIo,
    run: &TickRun,
    env: &TickEnv,
    (rid, tool): (&str, &str),
    why: &str,
    now: Instant,
) {
    let v = json!({"v": 1, "rid": rid, "declined": why, "at": stamp_utc(now)});
    let _ = save_sent(run, env, rid, &v);
    io.line(rid, tool, &format!("declined {why}"));
}

/// The open ones: answered, withdrawn or run out.
fn settle(
    io: &mut dyn TickIo,
    run: &TickRun,
    env: &TickEnv,
    held: &mut Held,
    now: Instant,
) -> Result<(), String> {
    let rids: Vec<String> = held.open.keys().cloned().collect();
    let mut ended = Vec::new();
    for rid in rids {
        let req = read_json(&run.dir.join(format!("{rid}.req.json")), env.fl);
        let answer = to_ps_string(get(req.as_ref(), "answer"));
        let withdrawn = truthy(get(req.as_ref(), "withdrawn"));
        let late = held.open.get(&rid).is_some_and(|o| now > o.until);
        if answer.is_empty() && !withdrawn && !late {
            continue;
        }
        let Some(o) = held.open.remove(&rid) else {
            continue;
        };
        let (state, what) = if ieq(&answer, "allowed") || ieq(&answer, "refused") {
            // the phone's path has closed its entry already; a desk device's
            // answer reaches the registry only here
            (answer.as_str(), answer.as_str())
        } else if withdrawn {
            // a late Allow is then told the run is over, not "allowed"
            ("gone", "gone - claude stopped waiting")
        } else if late {
            ("timeout", "timeout")
        } else {
            continue;
        };
        if io.entry(&rid, state) {
            io.line(&rid, &o.tool, what);
        }
        ended.push((rid, state.to_string()));
    }
    let cleared = if held.open.is_empty() {
        io.waiting(None)
    } else {
        Ok(())
    };
    // last: the network may be slow
    for (rid, state) in &ended {
        io.settled(rid, state);
    }
    cleared
}
