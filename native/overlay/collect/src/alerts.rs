//! The live alerts' candidates: ports [Update-ChatqLiveAlerts](src/phone.ps1)
//! up to the alert it would hand to the outbox - which chats you run
//! yourself waited on you 20 s (`needs input`) or went from busy to idle
//! and stayed 5 s (`done`, `limited` where auto-continue queued a continue),
//! while you are away, once per chat and event every 3 minutes - with its
//! gates in [crate::phone] and [Get-ChatqWatchedSessions](src/phone.ps1).
//!
//! The alert itself - the stopped-by-hand and side-chat checks, its title
//! and words, Send-ChatqLiveAlert - is PowerShell's: the Rust host sends a
//! candidate through its `live-alert` job ([crate::host::act::alert_job]).
//! A candidate is settled and its time kept as a sent alert's is; one the
//! step did not send has its time taken back ([unsend]); one whose step
//! gave no answer is offered again 3 minutes on ([retry]). Two deliberate
//! differences: PowerShell reads the stopped-by-hand check once a done
//! comes due, at the PC or not; here it is read only once you are away, in
//! the step, which a done at the PC never starts. And PowerShell, sending
//! in its own process, never loses one to a step that failed.

use crate::paths::OverlayPaths;
use crate::types::{AutoState, BgInfo, CiMap, Entry, Env, JobView, TextEntry};
use chatq_core::askhook::leftovers;
use chatq_core::fsx::read_json;
use chatq_core::jobs::{find_exact, get_jobs};
use chatq_core::json::{eq_str, get, ieq, to_ps_string, truthy};
use chatq_core::permitlive;
use chatq_core::runstate::SHELL_WAIT_MINUTES;
use chatq_core::time::Flavour;
use chrono::{Duration, NaiveDateTime};
use std::collections::HashMap;
use std::path::Path;

/// A chat's memory in `$Ctx.PhoneSeen`.
#[derive(Clone, Debug)]
struct Seen {
    state: String,
    since: NaiveDateTime,
    from: Option<String>,
    armed: bool,
    settled: bool,
    /// when each event last went
    last: HashMap<&'static str, NaiveDateTime>,
    /// the `since` the at-the-PC skip was last logged for (`$m.ToldAt`)
    told: Option<NaiveDateTime>,
    /// `$m.Holds`: this idle spell's done waits for the chat's background
    /// work, or, false, does not, since the turn needs you. None until read
    holds: Option<bool>,
}

/// A chat's `last` and `told` kept aside while the gate is off
/// (`$Ctx.PhoneLast`): a gate that flaps must not let a chat that alerted a
/// minute ago alert again.
#[derive(Clone, Debug)]
struct Kept {
    last: HashMap<&'static str, NaiveDateTime>,
    told: Option<NaiveDateTime>,
}

/// An alert the pass would send.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    /// `needs input`, `done` or `limited`
    pub event: &'static str,
    pub sid: String,
    /// `limited`'s job: the continue auto-continue queued
    pub job_id: Option<String>,
    /// the chat's registry entries, in the registry's order, as
    /// Get-ChatqLiveAlertText reads them: `{Cwd, Name, WaitingFor}`
    pub entries: Vec<serde_json::Value>,
}

/// A candidate the step did not send - you stopped it, or it is a side
/// chat: its event's time taken back, as PowerShell settles such a chat
/// and keeps no time. It stays settled.
pub fn unsend(st: &mut State, sid: &str, event: &str) {
    if let Some(m) = st.seen.as_mut().and_then(|s| s.get_mut(sid)) {
        m.last.remove(event);
    }
}

/// A candidate whose step gave no answer - it failed, was killed, a
/// stalled lane dropped it or it never started: no longer settled, its
/// time kept, so the pass offers it again once the 3 minutes between two
/// of one event are up, while the chat still stands so. Not at once: a
/// PowerShell that keeps failing would be started each pass.
pub fn retry(st: &mut State, sid: &str) {
    if let Some(m) = st.seen.as_mut().and_then(|s| s.get_mut(sid)) {
        m.settled = false;
    }
}

/// `$Ctx.WantPhone`, `$Ctx.PhoneCfg` and `$Ctx.PhoneSeen`.
#[derive(Default)]
pub struct State {
    /// the pass looks for alerts: the Windows hosts', the shadow's
    pub want: bool,
    cfg: crate::phone::CfgCache,
    /// None until a pass with the alerts on: its first only notes
    seen: Option<CiMap<Seen>>,
    /// `$Ctx.PhoneGateWasOff`: a pass found the gate off since the last
    /// first pass; that pass arms a chat found waiting
    was_off: bool,
    /// `$Ctx.PhoneLast`, put back on the chats the next first pass records
    kept: Option<CiMap<Kept>>,
}

impl State {
    /// config.json as the live alerts read it (Get-ChatqLiveAlertConfig,
    /// its 10 s cache), for the phone extras' gate too
    pub fn config(
        &mut self,
        path: &Path,
        mono: std::time::Instant,
        fl: Flavour,
    ) -> &serde_json::Value {
        self.cfg.get(path, mono, fl)
    }

    /// A chat's memory, for the tests: settled, and the events with a time
    #[cfg(test)]
    pub fn memory(&self, sid: &str) -> Option<(bool, Vec<&'static str>)> {
        let m = self.seen.as_ref()?.get(sid)?;
        let mut evs: Vec<&'static str> = m.last.keys().copied().collect();
        evs.sort();
        Some((m.settled, evs))
    }

    /// A chat noted settled, `ev` sent at `at`, for the tests
    #[cfg(test)]
    pub fn sent_at(&mut self, sid: &str, ev: &'static str, at: NaiveDateTime) {
        self.seen.get_or_insert_with(CiMap::new).insert(
            sid,
            Seen {
                state: "idle".into(),
                since: at,
                from: Some("busy".into()),
                armed: true,
                settled: true,
                last: HashMap::from([(ev, at)]),
                told: None,
                holds: None,
            },
        );
    }
}

/// `waiting` 0, `busy` 1, `idle` 2: the more urgent of two windows wins.
fn rank(s: &str) -> u8 {
    if ieq(s, "waiting") {
        0
    } else if ieq(s, "busy") {
        1
    } else {
        2
    }
}

/// Get-ChatqLiveAutoJob: auto-continue's job for the chat while it is
/// armed or due.
fn auto_job(auto: &CiMap<AutoState>, sid: &str) -> Option<String> {
    let s = auto.get(sid)?;
    (["armed", "due"].iter().any(|x| ieq(&s.state, x)) && truthy(Some(&s.job_id)))
        .then(|| to_ps_string(Some(&s.job_id)))
}

/// Get-ChatqWatchedSessions over the pass's jobs: the running jobs' chats
/// and the chats of the jobs state.json's `runs` names (its `current` where
/// it has no runs), each found in them or in the queue.
fn watched(jobs: &[JobView], state: &Path, queue: &Path, env: &Env) -> CiMap<()> {
    let mut out = CiMap::new();
    for j in jobs {
        let sid = to_ps_string(get(Some(&j.job), "sessionId"));
        if eq_str(get(Some(&j.job), "state"), "running") && !sid.is_empty() {
            out.insert(sid, ());
        }
    }
    let st = read_json(state, env.fl).unwrap_or(serde_json::Value::Null);
    let mut ids: Vec<String> = match get(Some(&st), "runs") {
        Some(serde_json::Value::Array(a)) => a.iter().map(|v| to_ps_string(Some(v))).collect(),
        Some(v) => vec![to_ps_string(Some(v))],
        None => vec![],
    };
    ids.retain(|i| !i.is_empty());
    if ids.is_empty() {
        ids.push(to_ps_string(get(Some(&st), "current")));
    }
    for cur in ids.into_iter().filter(|c| !c.is_empty()) {
        let id = |j: &serde_json::Value| to_ps_string(get(Some(j), "id"));
        let sid = |j: &serde_json::Value| to_ps_string(get(Some(j), "sessionId"));
        let found = match jobs.iter().find(|j| ieq(&id(&j.job), &cur)) {
            Some(j) => Some(sid(&j.job)),
            None => find_exact(&get_jobs(queue, env.fl, env.zone), &cur).map(sid),
        };
        if let Some(s) = found.filter(|s| !s.is_empty()) {
            out.insert(s, ());
        }
    }
    out
}

/// Test-ChatqLiveWorkOut: the chat's background work is still out. A
/// workflow or an agent for as long as it runs; shells alone 20 minutes from
/// the oldest one's start at most, as a queued run waits on them - a dev
/// server never ends.
fn work_out(b: Option<&BgInfo>, now: NaiveDateTime, env: &Env) -> bool {
    let Some(b) = b.filter(|b| b.count > 0) else {
        return false;
    };
    b.count > b.shells
        || b.since
            .and_then(chrono::DateTime::from_timestamp_millis)
            .is_some_and(|s| now < env.zone.wall(s) + Duration::minutes(SHELL_WAIT_MINUTES))
}

/// Test-ChatqLiveNeedsYou: the turn ended on a question, or the usage limit
/// or an overload ended it - its alert waits for no background work. Nor
/// does a turn you stopped: the step tells that by its last message, which a
/// /cost typed during the wait would replace.
fn needs_you(path: Option<&Path>, env: &Env) -> bool {
    path.and_then(|p| crate::cutoff::last_turn(p, env).ok().flatten())
        .is_some_and(|l| {
            l.limit
                || l.overloaded
                || crate::restarts::stopped_by_hand(&l)
                || chatq_core::outcome::asks(&l.text, env.fl)
        })
}

/// The chats with a permission request of their own that waits
/// ([permitlive::session_waits], for all of them in one read of the folder;
/// none where there is no folder).
fn chats_asking(dir: &Path, now: NaiveDateTime, env: &Env) -> CiMap<()> {
    let mut out = CiMap::new();
    if !dir.is_dir() {
        return out;
    }
    let now = env.zone.instant_of(&now);
    for (_, r) in leftovers::read_requests(dir, env.fl) {
        if permitlive::rings(&r) && permitlive::is_open(&r, dir, now, env.fl, env.zone) {
            out.insert(to_ps_string(get(Some(&r), "session")), ());
        }
    }
    out
}

/// One pass at `now` (Get-Date), `mono` the config's 10 s clock, `idle`
/// Get-ChatqIdleSeconds: the candidates, by session id. What PowerShell
/// logs goes to `logs`.
#[allow(clippy::too_many_arguments)]
pub fn update(
    st: &mut State,
    live: &[Entry],
    auto: &CiMap<AutoState>,
    bg: &CiMap<BgInfo>,
    texts: &CiMap<TextEntry>,
    jobs: &[JobView],
    paths: &OverlayPaths,
    now: NaiveDateTime,
    mono: std::time::Instant,
    idle: &dyn Fn() -> Option<f64>,
    env: &Env,
    logs: &mut Vec<String>,
) -> Vec<Candidate> {
    let cfg = st.cfg.get(&paths.core.config(), mono, env.fl).clone();
    // off: forgotten, so that on again starts from a first pass - quiet,
    // except that a chat found waiting then is armed (`was_off`; a restart
    // starts with it false, so its first pass stays quiet). Each chat's
    // `last` and `told` are kept aside; only the first off pass has a `seen`
    // to keep them from.
    if !crate::phone::channel(&cfg) || !crate::phone::live_alerts_on(&cfg) {
        if let Some(old) = st.seen.take() {
            let mut k = CiMap::new();
            for (sid, m) in old.iter() {
                k.insert(
                    sid,
                    Kept {
                        last: m.last.clone(),
                        told: m.told,
                    },
                );
            }
            st.kept = Some(k);
        }
        st.was_off = true;
        return Vec::new();
    }
    let mut states: CiMap<String> = CiMap::new();
    let mut mine: CiMap<Vec<serde_json::Value>> = CiMap::new();
    for e in live {
        let sid = &e.session_id;
        if sid.is_empty()
            || (!e.kind.is_empty() && !ieq(&e.kind, "interactive"))
            || crate::background::SDK_ENTRYPOINTS.contains(&e.entrypoint.as_str())
        {
            continue;
        }
        let s = if ieq(&e.status, "waiting") || ieq(&e.status, "busy") {
            e.status.clone()
        } else {
            "idle".to_string()
        };
        if states.get(sid).is_none_or(|was| rank(&s) < rank(was)) {
            states.insert(sid.clone(), s);
        }
        let entry =
            serde_json::json!({ "Cwd": e.cwd, "Name": e.name, "WaitingFor": e.waiting_for });
        match mine.get_mut(sid) {
            Some(v) => v.push(entry),
            None => {
                mine.insert(sid.clone(), vec![entry]);
            }
        }
    }
    let first = st.seen.is_none();
    // the gate came on again: a chat already waiting is armed and the
    // 3-minute memory comes back, both used up by this pass
    let (was_off, mut kept) = if first {
        (std::mem::take(&mut st.was_off), st.kept.take())
    } else {
        (false, None)
    };
    let seen = st.seen.get_or_insert_with(CiMap::new);
    for (sid, s) in states.iter() {
        match seen.get_mut(sid) {
            None => {
                let k = kept.as_mut().and_then(|k| k.remove(sid));
                seen.insert(
                    sid.to_string(),
                    Seen {
                        state: s.clone(),
                        since: now,
                        from: None,
                        armed: was_off && ieq(s, "waiting"),
                        settled: false,
                        last: k.as_ref().map(|k| k.last.clone()).unwrap_or_default(),
                        told: k.and_then(|k| k.told),
                        holds: None,
                    },
                );
            }
            Some(m) if !ieq(&m.state, s) => {
                m.from = Some(std::mem::replace(&mut m.state, s.clone()));
                m.since = now;
                m.armed = true;
                m.settled = false;
                m.holds = None;
            }
            Some(_) => {}
        }
    }
    seen.retain(|k, _| states.contains_key(k));
    if first {
        return Vec::new();
    }
    let quiet = match crate::phone::quiet_minutes(&cfg, env.fl) {
        Ok(q) => q,
        Err(e) => {
            logs.push(format!("phone: {e}"));
            return Vec::new();
        }
    };
    let mut away = None;
    let mut seen_jobs = None;
    let mut asking = None;
    let mut out = Vec::new();
    for (sid, _) in states.iter() {
        let m = seen.get_mut(sid).expect("noted above");
        if !m.armed || m.settled {
            continue;
        }
        // its permission request waits: the hook's own push says so. The 20 s
        // count from the request's end, so a wait that outlives it is still
        // told; the chat reads as waiting for some seconds after the answer
        if ieq(&m.state, "waiting")
            && asking
                .get_or_insert_with(|| chats_asking(&paths.core.permit_live_dir(), now, env))
                .contains_key(sid)
        {
            m.since = now;
            continue;
        }
        let held = (now - m.since).num_milliseconds() as f64 / 1000.0;
        // its background work is still out: the chat goes on when that
        // reports back, so it is not done yet. The wait counts from the
        // work's end - `since` moves with each pass - and the 5 s after it
        // are time for the chat to wake.
        if ieq(&m.state, "idle")
            && m.from.as_deref().is_some_and(|f| ieq(f, "busy"))
            && (m.holds == Some(true) || (m.holds.is_none() && held >= 5.0))
            && auto_job(auto, sid).is_none()
            && work_out(bg.get(sid), now, env)
        {
            if m.holds.is_none() {
                let path = texts.get(sid).and_then(|t| t.path.as_deref());
                m.holds = Some(!needs_you(path, env));
                if m.holds == Some(true) {
                    logs.push(format!(
                        "phone: no done alert for {sid} yet - its background work still runs"
                    ));
                }
            }
            if m.holds == Some(true) {
                m.since = now;
                continue;
            }
        }
        let mut ev = if ieq(&m.state, "waiting") && held >= 20.0 {
            "needs input"
        } else if ieq(&m.state, "idle")
            && m.from.as_deref().is_some_and(|f| ieq(f, "busy"))
            && held >= 5.0
        {
            // news for quietMinutes, or while the 3 minutes since the last
            // one about this chat hold it back, should they end later
            let again = ["done", "limited"]
                .iter()
                .filter_map(|e| m.last.get(e))
                .map(|l| (*l - m.since).num_milliseconds() as f64 / 1000.0 + 180.0)
                .fold(0.0, f64::max);
            if held > (quiet * 60.0).max(again) + 30.0 {
                m.settled = true;
                continue;
            }
            "done"
        } else {
            continue;
        };
        let job = (ev == "done").then(|| auto_job(auto, sid)).flatten();
        if job.is_some() {
            ev = "limited";
        }
        if !crate::phone::event_on(&cfg, ev) {
            m.settled = true;
            continue;
        }
        let a = match away {
            Some(a) => a,
            None => match crate::phone::phone_away(&cfg, env.fl, idle) {
                Ok(a) => *away.insert(a),
                Err(e) => {
                    logs.push(format!("phone: {e}"));
                    return out;
                }
            },
        };
        // at the PC: nothing goes and nothing is settled; said once per
        // chat and wait (`told` is the `since` it was said for)
        if !a {
            if m.told != Some(m.since) {
                m.told = Some(m.since);
                logs.push(format!(
                    "phone: no {ev} alert for {sid} yet - you are at the PC"
                ));
            }
            continue;
        }
        if m.last
            .get(ev)
            .is_some_and(|l| (now - *l).abs() < Duration::minutes(3))
        {
            continue;
        }
        let w = seen_jobs.get_or_insert_with(|| {
            watched(jobs, &paths.core.state(), Path::new(&paths.core.queue), env)
        });
        if w.contains_key(sid) {
            m.settled = true;
            logs.push(format!(
                "phone: no {ev} alert for {sid} - the watcher is running a job in it"
            ));
            continue;
        }
        m.settled = true;
        m.last.insert(ev, now);
        out.push(Candidate {
            event: ev,
            sid: sid.to_string(),
            job_id: job,
            entries: mine.get(sid).cloned().unwrap_or_default(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsend_takes_back_one_events_time_and_keeps_the_chat_settled() {
        let t = chrono::NaiveDate::from_ymd_opt(2026, 10, 30)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap();
        let mut seen = CiMap::new();
        seen.insert(
            "S1",
            Seen {
                state: "idle".into(),
                since: t,
                from: Some("busy".into()),
                armed: true,
                settled: true,
                last: HashMap::from([("done", t), ("needs input", t)]),
                told: None,
                holds: None,
            },
        );
        let mut st = State {
            seen: Some(seen),
            ..State::default()
        };
        unsend(&mut st, "s1", "done");
        // a chat or a state not known: nothing
        unsend(&mut st, "gone", "done");
        unsend(&mut State::default(), "s1", "done");
        let m = st.seen.as_ref().unwrap().get("S1").unwrap();
        assert!(m.settled);
        assert_eq!(m.last.keys().collect::<Vec<_>>(), [&"needs input"]);
    }

    #[test]
    fn retry_unsettles_the_chat_and_keeps_its_time() {
        let t = chrono::NaiveDate::from_ymd_opt(2026, 10, 30)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap();
        let mut st = State::default();
        st.sent_at("S1", "done", t);
        retry(&mut st, "s1");
        retry(&mut st, "gone");
        retry(&mut State::default(), "s1");
        assert_eq!(st.memory("S1"), Some((false, vec!["done"])));
    }
}
