//! The outage an auto-continue after a 529 stands for: its lane is taken as
//! overloaded from the cut-off on, as if the watcher had seen the 529 itself.
//! [Clear-ChatqAutoOutage](src/auto-continue.ps1), then
//! [Enter-ChatqAutoOutage](src/auto-continue.ps1), as
//! [Confirm-ChatqAllowed](src/watcher.ps1) runs them before the lane's gate
//! ([crate::lane::gate]).
//! Vector: native/vectors/lane.json, its `autogate` cases.

use crate::autostreak::{cut_id, cut_key};
use crate::board::clock_time;
use crate::fsx::read_json;
use crate::gates;
use crate::jobs::{find_exact, get_jobs, state_in};
use crate::json::{eq_str, get, ieq, to_ps_string, truthy};
use crate::paths::Paths;
use crate::prelive::auto_marker_path;
use crate::state::{Outage, WatchState};
use crate::time::{Flavour, Instant, Zone, date_of_in};
use crate::transcript::{Last, last_turn};
use serde_json::Value;
use std::path::Path;

/// What the check reads the world by.
pub struct Env<'a> {
    pub p: &'a Paths,
    pub now: Instant,
    pub fl: Flavour,
    pub zone: Zone,
}

fn text(job: &Value, name: &str) -> String {
    to_ps_string(get(Some(job), name))
}

/// Clear, then enter, for the lane of `job`, which is about to be gated.
/// `log` takes their lines for watcher.log.
pub fn check(env: &Env, w: &mut WatchState, job: &Value, log: &mut dyn FnMut(&str)) {
    clear(env, w, job, log);
    enter(env, w, job, log);
}

/// [Get-ChatqAutoCutTurn](src/auto-continue.ps1): the last turn of an auto
/// job's chat while that is still the cut-off the job was queued for. None
/// where the chat is gone or moved on: retried in the panel, or cut off
/// again since.
pub fn cut_turn(env: &Env, job: &Value) -> Option<Last> {
    let path = text(job, "path");
    if path.is_empty() {
        return None;
    }
    let last = last_turn(Path::new(&path), env.fl, env.zone).ok()??;
    if !last.limit && !last.overloaded {
        return None;
    }
    let key = cut_key(&text(job, "sessionId"), &last.uuid, last.at)?;
    ieq(cut_id(&key), &text(job, "cutUuid")).then_some(last)
}

fn overloaded_still(env: &Env, job: &Value) -> bool {
    cut_turn(env, job).is_some_and(|t| t.overloaded)
}

/// [Clear-ChatqAutoOutage](src/auto-continue.ps1): the outage [enter] made
/// ends once the job it was for no longer waits on it: removed, run,
/// skipped, or its chat moved on. One a probe has since met a 529 in is the
/// watcher's own ([crate::lane::enter_outage] drops `auto_job`) and stays.
/// True where it ended one.
pub fn clear(env: &Env, w: &mut WatchState, job: &Value, log: &mut dyn FnMut(&str)) -> bool {
    let lane = gates::lane(job);
    let held = w.outage.iter().find(|(k, _)| ieq(k, &lane));
    let Some(id) = held
        .and_then(|(_, o)| o.auto_job.clone())
        .filter(|j| !j.is_empty())
    else {
        return false;
    };
    let jobs = get_jobs(&env.p.queue_dir(), env.fl, env.zone);
    let its = find_exact(&jobs, &id);
    if its.is_some_and(|j| state_in(j, &["queued"]) && overloaded_still(env, j)) {
        return false;
    }
    w.clear_outage(&lane);
    let which = its.map_or("its job".to_string(), |j| format!("#{}", text(j, "seq")));
    log(&format!(
        "{lane} no longer waits for Claude: {which}, the 529's auto-continue, is no longer waiting"
    ));
    true
}

/// [Enter-ChatqAutoOutage](src/auto-continue.ps1). Not when the lane is in
/// an outage already, nor when a probe said allowed since the 529, nor when
/// the chat no longer stands where the 529 left it: that one is about to be
/// skipped as already continued, and must not hold the account's other
/// prompts. No alert: the 529 was the chat's own. True where it made one.
pub fn enter(env: &Env, w: &mut WatchState, job: &Value, log: &mut dyn FnMut(&str)) -> bool {
    if !truthy(get(Some(job), "auto")) || !ieq(&text(job, "provider"), "claude") {
        return false;
    }
    let lane = gates::lane(job);
    if w.outage.iter().any(|(k, _)| ieq(k, &lane)) {
        return false;
    }
    let Some(marker) = auto_marker_path(&env.p.auto_dir(), job)
        .and_then(|p| read_json(&p, env.fl))
        .filter(|m| eq_str(get(Some(m), "why"), "overloaded"))
    else {
        return false;
    };
    let Some(cut_at) = date_of_in(get(Some(&marker), "cutAt"), env.fl, env.zone) else {
        return false;
    };
    if w.last_allowed.date(&lane).is_some_and(|ok| ok >= cut_at) || !overloaded_still(env, job) {
        return false;
    }
    w.set_outage(
        &lane,
        Outage {
            // now, not the 529: the six-hour reminder counts from here
            since: env.now,
            next_check: env.now,
            // the 529, so the page's 15 minutes run from it
            last_probe: cut_at,
            status: Value::Null,
            attempts: 0,
            alerted: true,
            reminded: false,
            auto_job: Some(text(job, "id")),
        },
    );
    log(&format!(
        "#{} auto-continue after a 529 at {}: waits for Claude to be back",
        text(job, "seq"),
        clock_time(cut_at, env.now, env.zone)
    ));
    true
}
