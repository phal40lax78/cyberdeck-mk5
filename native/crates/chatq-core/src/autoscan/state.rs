//! What auto-continue does with one cut-off,
//! and the words its answer carries: [state], the one the overlay collector's
//! `autostate` re-exports, with the few `words` it calls. The scan queues a
//! continue for a cut-off whose state is `ready`, and says why it did not for
//! the others.

use super::conf::{AutoConfig, held_elsewhere, int_of};
use super::cutoff::{CutOff, cut_id, cut_key, wall_of_ms};
use crate::autostreak::CAP as STREAK_CAP;
use crate::jobs::ps_int;
use crate::json::{eq_str, get, ieq, to_ps_string, truthy};
use crate::live::types::{CiMap, Entry, raw_text};
use crate::time::{Flavour, Instant, Zone, date_of_in};
use chrono::{Duration, NaiveDateTime};
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;
use std::sync::LazyLock;

/// `$script:ChatqDot`
pub(crate) const DOT: char = '\u{00B7}';
/// `$script:ChatqAutoMaxAgeHours`, `$script:ChatqAutoMaxResetHours`
const MAX_AGE_HOURS: i64 = 12;
const MAX_RESET_HOURS: i64 = 24;
/// `$script:ChatqAutoLateMinutes`
const LATE_MINUTES: i64 = 30;

/// `$at -match '^\d|^[A-Z][a-z]{2} '` (`-match` is case-blind)
static TIMEISH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:\d|[A-Z][a-z]{2} )").expect("a time"));
/// `$root -match '^after #(\d+)'`
static AFTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^after #(\d+)").expect("after #n"));
/// `$e -replace '\s*\([^)]*\)$', ''`
static NOTE_CUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\([^)]*\)$").expect("a note"));
/// `$e -match '\(([^)]*)\)$'`
static NOTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(([^)]*)\)$").expect("a note"));

/// What [state] answers: the fields the scan
/// reads (`State`) and the words around it. Also one of `$Ctx.AutoStates`,
/// which the overlay's snapshot carries: the one type of both.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AutoState {
    /// `State`: `armed`, `due`, `ready`, ...
    #[serde(alias = "State")]
    pub state: String,
    /// `Words`
    #[serde(alias = "Words")]
    pub words: String,
    /// `Long`
    #[serde(alias = "Long")]
    pub long: String,
    /// `Tag`: `never auto`, `by hand`, ...; empty for none. Not in the
    /// overlay row's json.
    #[serde(alias = "Tag")]
    pub tag: String,
    /// `Why`
    #[serde(alias = "Why")]
    pub why: String,
    /// `At`: the time a queued continue goes, as the state words it; the
    /// overlay's live alert's text. Not in the row's json.
    #[serde(alias = "At")]
    pub at: String,
    /// `Seq`: raw
    #[serde(alias = "Seq")]
    pub seq: Value,
    /// `JobId`: raw
    #[serde(alias = "JobId")]
    pub job_id: Value,
}

// ---------------------------------------------------------------- words

/// A reset's time in words: `13:00` on `now`'s date,
/// `Tue 13:00` on any other, invariant.
pub fn format_time(at: NaiveDateTime, now: NaiveDateTime) -> String {
    let fmt = if at.date() == now.date() {
        "%H:%M"
    } else {
        "%a %H:%M"
    };
    at.format(fmt).to_string()
}

/// The cause of a restart, in words.
pub(crate) fn restart_cause(cause: &str) -> &'static str {
    if ieq(cause, "oom") {
        "VS Code ran out of memory"
    } else if ieq(cause, "crash") {
        "VS Code crashed"
    } else {
        "VS Code restarted"
    }
}

/// A reset still ahead
/// of `now` as a clock time, '' for none (0 is none) or one past.
fn reset_at(resets_at: Option<i64>, now: Instant, zone: Zone) -> String {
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
    format_time(at, n)
}

/// The cut-off's words with no auto state: what
/// a cut-off chat waits on.
fn cut_off_words(c: &CutOff, now: Instant, zone: Zone) -> String {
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

// ---------------------------------------------------------------- jobs

pub fn sid_of(j: &Value) -> String {
    raw_text(get(Some(j), "sessionId"))
}

/// `[int]$j.seq`
pub fn seq_of(j: &Value, fl: Flavour) -> Option<i64> {
    int_of(get(Some(j), "seq"), fl)
}

/// `@(@(Get-ChatField $Marker 'seq') | ? { $null -ne $_ } | % { [int]$_ })`
pub fn seqs_of(m: &Value, fl: Flavour) -> Vec<i64> {
    let items: Vec<&Value> = match get(Some(m), "seq") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    };
    items
        .into_iter()
        .filter(|v| !v.is_null())
        .filter_map(|v| int_of(Some(v), fl))
        .collect()
}

/// The jobs a marker
/// names, among `jobs`: this mode's jobId, or the ask's seq list.
fn jobs_named<'a>(m: &Value, sid: &str, jobs: &'a [Value], fl: Flavour) -> Vec<&'a Value> {
    let id = raw_text(get(Some(m), "jobId"));
    if !id.is_empty() {
        return jobs
            .iter()
            .filter(|j| truthy(Some(j)) && ieq(&raw_text(get(Some(j), "id")), &id))
            .collect();
    }
    let seqs = seqs_of(m, fl);
    if seqs.is_empty() {
        return Vec::new();
    }
    jobs.iter()
        .filter(|j| {
            truthy(Some(j))
                && ieq(&sid_of(j), sid)
                && seq_of(j, fl).is_some_and(|s| seqs.contains(&s))
        })
        .collect()
}
// ---------------------------------------------------------------- state

/// `$brief`: each tag's one-word form on the row
fn brief(tag: &str) -> &'static str {
    match tag {
        "never auto" => "never",
        "in a terminal" => "terminal",
        "auto stopped" => "stopped",
        "auto-continue failed" => "failed",
        "not continued" => "skipped",
        _ => "by hand",
    }
}

/// `$make`, with `$when` and `$lead`
struct Make {
    when: String,
    lead: String,
    ov: bool,
    fl: Flavour,
}

impl Make {
    #[allow(clippy::too_many_arguments)]
    fn make(
        &self,
        state: &str,
        short: &str,
        tag: &str,
        why: &str,
        job: Option<&Value>,
        long: &str,
        at: &str,
    ) -> AutoState {
        let words = if !short.is_empty() {
            short.to_string()
        } else if !tag.is_empty() {
            format!("{} {DOT} {}", self.when, brief(tag))
        } else if self.ov {
            "529 - waits for Claude".to_string()
        } else {
            self.when.clone()
        };
        let long = if !long.is_empty() {
            long.to_string()
        } else if !tag.is_empty() {
            format!("{} {DOT} {tag}", self.lead)
        } else {
            self.lead.clone()
        };
        AutoState {
            state: state.into(),
            words,
            long,
            tag: tag.into(),
            why: why.into(),
            at: at.into(),
            seq: job
                .and_then(|j| ps_int(get(Some(j), "seq"), self.fl))
                .map_or(Value::Null, Value::from),
            job_id: job.map_or(Value::Null, |j| Value::String(raw_text(get(Some(j), "id")))),
        }
    }
}

/// `"at $at"` for a time, else the words as they are
fn at_words(at: &str) -> String {
    if TIMEISH.is_match(at) {
        format!("at {at}")
    } else {
        at.to_string()
    }
}

fn note_suffix(note: &str) -> String {
    if note.is_empty() {
        String::new()
    } else {
        format!(" - {note}")
    }
}

/// An ETA text without its final `(note)`, trimmed.
fn eta_at(e: &str) -> String {
    NOTE_CUT.replace(e, "").trim().to_string()
}

fn eta_of(eta: &CiMap<String>, job: &Value) -> String {
    eta.get(&raw_text(get(Some(job), "id")))
        .cloned()
        .unwrap_or_default()
}

/// What auto-continue does
/// with one cut-off. `jobs` the open jobs and the ended ones the markers
/// name, `live` every alive registry entry (a terminal's too), `markers`
/// None for none read, `eta` the board's "sends" answer.
// Deferred: DEFERRED.md "Auto-continue: what was left out"
#[allow(clippy::too_many_arguments)]
pub fn state(
    c: &CutOff,
    jobs: &[Value],
    live: &[Entry],
    cfg: &AutoConfig,
    markers: Option<&CiMap<Value>>,
    now: NaiveDateTime,
    eta: &CiMap<String>,
    zone: Zone,
    fl: Flavour,
) -> AutoState {
    state_with(c, jobs, live, cfg, markers, now, eta, zone, fl, &mut false)
}

/// [state], and whether the answer is a declined that a marker not yet
/// finished gives: no job, no error and no answer in it (`raw`).
#[allow(clippy::too_many_arguments)]
pub fn state_with(
    c: &CutOff,
    jobs: &[Value],
    live: &[Entry],
    cfg: &AutoConfig,
    markers: Option<&CiMap<Value>>,
    now: NaiveDateTime,
    eta: &CiMap<String>,
    zone: Zone,
    fl: Flavour,
    raw: &mut bool,
) -> AutoState {
    let sid = c.id.as_str();
    let ov = !ieq(&c.why, "limit");
    let wall = |ms: Option<i64>| ms.filter(|m| *m != 0).and_then(|m| wall_of_ms(m, zone));
    let reset = if ov { None } else { wall(c.resets_at) };
    let at0 = wall(c.at);
    let when = if ov {
        "529".to_string()
    } else if let Some(r) = reset.filter(|r| *r > now) {
        format!("resets {}", format_time(r, now))
    } else {
        "limit over".to_string()
    };
    let lead = if ov {
        "cut off by a 529".to_string()
    } else {
        format!("cut off - {when}")
    };
    let m = Make { when, lead, ov, fl };
    let cut_at = at0.map_or(String::new(), |a| format!(" at {}", format_time(a, now)));

    // a VS Code window's restart: never queued here
    if ieq(&c.why, "restart") {
        let went = format!("cut off - {}", restart_cause(&c.cause));
        let how = if ieq(&c.cause, "oom") {
            "VS Code ran out of memory while it worked"
        } else if ieq(&c.cause, "crash") {
            "VS Code crashed while it worked"
        } else {
            "a VS Code window restarted under it"
        };
        return m.make(
            "restart",
            &went,
            "",
            &format!(
                "{how} - auto-continue never continues one by itself; the reset ask offers it"
            ),
            None,
            &went,
            "",
        );
    }

    // a continue auto-continue queued for it: running, or waiting
    let job = jobs.iter().find(|j| {
        truthy(Some(j))
            && ieq(&sid_of(j), sid)
            && (eq_str(get(Some(j), "state"), "queued") || eq_str(get(Some(j), "state"), "running"))
            && truthy(get(Some(j), "auto"))
    });
    if let Some(job) = job {
        let seq = raw_text(get(Some(job), "seq"));
        if eq_str(get(Some(job), "state"), "running") {
            let w = format!("#{seq} running");
            return m.make(
                "running",
                &w,
                "",
                "auto-continue is running it now",
                Some(job),
                &w,
                "",
            );
        }
        let e = eta_of(eta, job);
        let mut at = eta_at(&e);
        let note = NOTE
            .captures(&e)
            .and_then(|k| k.get(1))
            .map_or(String::new(), |g| g.as_str().to_string());
        let long_note = if note.is_empty() {
            String::new()
        } else {
            format!(" ({note})")
        };
        if ov {
            // the watcher sends it once Claude is back
            if at.is_empty() || ieq(&at, "next") || ieq(&at, "when Claude is back") {
                at = "when Claude is back".into();
            }
            let short = if ieq(&at, "when Claude is back") {
                format!("#{seq} auto {DOT} 529")
            } else {
                format!("#{seq} auto {at}")
            };
            let why = format!(
                "a 529 cut it off{cut_at}, and auto-continue sends \"continue\" {}{}",
                at_words(&at),
                note_suffix(&note)
            );
            let long = format!("#{seq} auto-continues {at}{long_note}");
            return m.make("due", &short, "", &why, Some(job), &long, &at);
        }
        // never before its own reset, whatever the queue says - but after a
        // job that itself waits for a time is the truth
        let mut root = at.clone();
        for _ in 0..50 {
            let Some(n) = AFTER
                .captures(&root)
                .and_then(|k| k.get(1))
                .map(|g| g.as_str().parse::<i64>().unwrap_or(-1))
            else {
                break;
            };
            let before = jobs.iter().find(|j| {
                truthy(Some(j))
                    && seq_of(j, fl) == Some(n)
                    && eq_str(get(Some(j), "state"), "queued")
            });
            root = before.map_or(String::new(), |b| eta_at(&eta_of(eta, b)));
        }
        let after = at
            .get(..6)
            .is_some_and(|p| p.eq_ignore_ascii_case("after "));
        let behind_wait = after && TIMEISH.is_match(&root);
        if let Some(r) = reset.filter(|r| *r > now)
            && (at.is_empty() || ieq(&at, "next") || (after && !behind_wait))
        {
            at = format_time(r + Duration::minutes(1), now);
        }
        if at.is_empty() {
            at = "next".into();
        }
        let state = if reset.is_some_and(|r| r > now) {
            "armed"
        } else {
            "due"
        };
        let why = format!(
            "the limit cut it off{cut_at}, and auto-continue sends \"continue\" {}{}",
            at_words(&at),
            note_suffix(&note)
        );
        let long = format!("#{seq} auto-continues {at}{long_note}");
        return m.make(
            state,
            &format!("#{seq} auto {at}"),
            "",
            &why,
            Some(job),
            &long,
            &at,
        );
    }

    let pref = cfg.chats.get(sid).map_or("", |p| p.auto.as_str());
    if ieq(pref, "never") {
        return m.make(
            "never",
            "",
            "never auto",
            "this chat is set to never auto-continue - chatq '<title>' -AutoContinue default follows the switch again",
            None,
            "",
            "",
        );
    }
    if !ieq(pref, "always") && !cfg.on {
        let ask = cfg.mode == "ask";
        if ov {
            let how = if ask {
                "auto-continue asks after the limit only - Continue queues one now"
            } else {
                "auto-continue is off - Continue queues one"
            };
            return m.make(
                "overloaded",
                "529 - waits for Claude",
                "",
                &format!("Claude was overloaded (a 529) - {how}"),
                None,
                "529 - waits for Claude",
                "",
            );
        }
        let how = if ask {
            "auto-continue asks once the limit is over - Continue queues one now"
        } else {
            "auto-continue is off - Continue queues one"
        };
        // the words the row had before auto-continue
        let old = cut_off_words(c, zone.instant_of(&now), zone);
        return m.make("off", &old, "", how, None, &old, "");
    }
    if held_elsewhere(sid, live) {
        return m.make(
            "terminal",
            "",
            "in a terminal",
            "open in a terminal, or held by another claude - Claude Code's own wait continues it there",
            None,
            "",
            "",
        );
    }
    let key = cut_key(c);
    let cut = key.as_deref().map(cut_id);
    if let Some(sk) = cfg.streak.get(sid)
        && sk.n >= STREAK_CAP
        && sk
            .uuid
            .as_deref()
            .is_none_or(|u| cut.is_some_and(|c| ieq(u, c)))
    {
        return m.make(
            "stopped",
            "",
            "auto stopped",
            &format!(
                "{} auto-continues in a row failed - continue it yourself; -AutoContinue always tries again",
                sk.n
            ),
            None,
            "",
            "",
        );
    }
    let mut mk: Option<&Value> = match (markers, cut) {
        (Some(ms), Some(cut)) => ms.get(&format!("{sid}_{cut}")).filter(|v| truthy(Some(v))),
        _ => None,
    };
    // Don't continue is for this reset: a chat woken again before it hits
    // the limit again under a new uuid with the same reset
    if mk.is_none()
        && let (Some(ms), Some(reset)) = (markers, reset)
    {
        let reset_i = zone.instant_of(&reset);
        for (k, o) in ms.iter() {
            let mut osid = raw_text(get(Some(o), "sessionId"));
            if osid.is_empty() {
                osid = k.split('_').next().unwrap_or("").to_string();
            }
            if !ieq(&osid, sid) || truthy(get(Some(o), "error")) {
                continue;
            }
            let Some(or) = date_of_in(get(Some(o), "resetsAt"), fl, zone) else {
                continue;
            };
            if (or - reset_i).num_milliseconds().abs() > 60_000 {
                continue;
            }
            let failed = jobs_named(o, sid, jobs, fl).into_iter().any(|j| {
                eq_str(get(Some(j), "state"), "failed")
                    || eq_str(get(Some(j), "state"), "needs-input")
            });
            if failed {
                continue;
            }
            mk = Some(o);
            break;
        }
    }
    if let Some(mk) = mk {
        let err = raw_text(get(Some(mk), "error"));
        if !err.is_empty() {
            return m.make(
                "failed",
                "",
                "auto-continue failed",
                &format!("auto-continue could not queue it: {err}"),
                None,
                "",
                "",
            );
        }
        let mj = jobs_named(mk, sid, jobs, fl).into_iter().find(|j| {
            eq_str(get(Some(j), "state"), "failed") || eq_str(get(Some(j), "state"), "needs-input")
        });
        if let Some(mj) = mj {
            let reason = get(get(Some(mj), "result"), "reason");
            let r = if truthy(get(Some(mj), "result")) && truthy(reason) {
                format!(": {}", to_ps_string(reason))
            } else {
                String::new()
            };
            return m.make(
                "failed",
                "",
                "auto-continue failed",
                &format!(
                    "#{} ended {}{r}",
                    raw_text(get(Some(mj), "seq")),
                    raw_text(get(Some(mj), "state"))
                ),
                None,
                "",
                "",
            );
        }
        let answer = raw_text(get(Some(mk), "answer"));
        if ieq(&answer, "leave") {
            return m.make(
                "declined",
                "",
                "not continued",
                "left as it was when the reset was asked about - Continue queues one",
                None,
                "",
                "",
            );
        }
        // a marker made before its job: the PowerShell scan writes the
        // jobId a moment later
        *raw = raw_text(get(Some(mk), "jobId")).is_empty() && answer.is_empty();
        let why = if ov {
            "its continue was removed - not sent for this 529; the next cut-off is continued again"
        } else {
            "its continue was removed - not sent after this reset; the next time the limit cuts it off, it is continued again"
        };
        return m.make("declined", "", "not continued", why, None, "", "");
    }
    let since = cfg.since.unwrap_or(now);
    let far = match (at0, cut) {
        (None, _) | (_, None) => Some("no time was recorded for the cut-off".to_string()),
        (Some(a), Some(_)) => {
            if !ov && reset.is_none() {
                Some("no reset time was recorded".to_string())
            } else if a < since {
                Some("it was cut off before auto-continue was on here".to_string())
            } else if now - a > Duration::hours(MAX_AGE_HOURS) {
                Some(format!("it was cut off over {MAX_AGE_HOURS} h ago"))
            } else if !ov && reset.is_some_and(|r| r - a > Duration::hours(MAX_RESET_HOURS)) {
                Some(format!(
                    "its reset is over {MAX_RESET_HOURS} h away - a weekly limit"
                ))
            } else {
                None
            }
        }
    };
    if let Some(far) = far {
        return m.make(
            "far",
            "",
            "by hand",
            &format!("{far} - continue it yourself"),
            None,
            "",
            "",
        );
    }
    let edge = now - Duration::minutes(LATE_MINUTES);
    // a 529 has no reset: the 30 minutes run from the cut-off itself
    if ov && at0.is_some_and(|a| a < edge) {
        return m.make(
            "late",
            "",
            "by hand",
            &format!("first seen over {LATE_MINUTES} minutes after the 529 - continue it yourself"),
            None,
            "",
            "",
        );
    }
    if !ov && reset.is_some_and(|r| r < edge) {
        return m.make(
            "late",
            "",
            "by hand",
            &format!(
                "first seen over {LATE_MINUTES} minutes after its reset - continue it yourself"
            ),
            None,
            "",
            "",
        );
    }
    let long = format!("{} {DOT} auto-continue queues it", m.lead);
    m.make(
        "ready",
        "",
        "",
        "auto-continue queues \"continue\" for it at its next look",
        None,
        &long,
        "",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autoscan::conf::{ChatPref, Streak};
    use chrono::{FixedOffset, NaiveDate};
    use serde_json::json;

    const FL: Flavour = Flavour::Core;

    fn zone() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(0).expect("utc"))
    }

    fn at(h: u32, m: u32, s: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 9, 27)
            .and_then(|d| d.and_hms_opt(h, m, s))
            .expect("a time")
    }

    fn ms(t: NaiveDateTime) -> i64 {
        t.and_utc().timestamp_millis()
    }

    fn now() -> NaiveDateTime {
        at(12, 41, 0)
    }

    /// a limit cut-off of `sid1`, 11 minutes old, its reset at 13:00
    fn cut() -> CutOff {
        CutOff {
            id: "sid1".into(),
            why: "limit".into(),
            at: Some(ms(at(12, 30, 0))),
            resets_at: Some(ms(at(13, 0, 0))),
            limit_uuid: "u1".into(),
            ..CutOff::default()
        }
    }

    fn on() -> AutoConfig {
        AutoConfig {
            mode: "on",
            on: true,
            since: Some(at(0, 0, 0)),
            ..AutoConfig::default()
        }
    }

    fn pref(a: &str) -> ChatPref {
        ChatPref {
            auto: a.into(),
            ..ChatPref::default()
        }
    }

    fn live(sid: &str, kind: &str, ep: &str) -> Entry {
        Entry {
            session_id: sid.into(),
            kind: kind.into(),
            entrypoint: ep.into(),
            ..Entry::default()
        }
    }

    fn job(id: &str, seq: i64, state: &str) -> Value {
        json!({ "id": id, "seq": seq, "sessionId": "sid1", "state": state, "auto": true })
    }

    fn marks(items: &[(&str, Value)]) -> CiMap<Value> {
        items
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    fn st(
        c: &CutOff,
        jobs: &[Value],
        l: &[Entry],
        cfg: &AutoConfig,
        m: Option<&CiMap<Value>>,
    ) -> AutoState {
        state(c, jobs, l, cfg, m, now(), &CiMap::new(), zone(), FL)
    }

    #[test]
    fn held_elsewhere_empty_entrypoint_held() {
        assert!(held_elsewhere("sid1", &[live("sid1", "interactive", "")]));
        assert!(held_elsewhere("SID1", &[live("sid1", "", "cli")]));
        assert!(held_elsewhere(
            "sid1",
            &[live("sid1", "print", "claude-vscode")]
        ));
        assert!(!held_elsewhere(
            "sid1",
            &[live("sid1", "Interactive", "claude-vscode")]
        ));
        assert!(!held_elsewhere(
            "sid1",
            &[live("sid1", "", "claude-vscode")]
        ));
        assert!(!held_elsewhere("sid1", &[live("other", "print", "cli")]));
    }

    #[test]
    fn order_restart_before_job() {
        let mut c = cut();
        c.why = "restart".into();
        c.cause = "oom".into();
        let s = st(&c, &[job("j", 1, "queued")], &[], &on(), None);
        assert_eq!(
            (s.state.as_str(), s.words.as_str()),
            ("restart", "cut off - VS Code ran out of memory")
        );
    }

    #[test]
    fn in_ask_mode_a_529_says_it_asks_after_the_limit_only() {
        let mut c = cut();
        c.why = "overloaded".into();
        let cfg = AutoConfig {
            mode: "ask",
            ..AutoConfig::default()
        };
        let s = st(&c, &[], &[], &cfg, None);
        assert_eq!(s.state, "overloaded");
        assert_eq!(
            s.why,
            "Claude was overloaded (a 529) - auto-continue asks after the limit only - Continue queues one now"
        );
    }

    #[test]
    fn order_job_before_never() {
        let mut cfg = on();
        cfg.chats.insert("sid1", pref("never"));
        let s = st(&cut(), &[job("j", 4, "queued")], &[], &cfg, None);
        assert_eq!(s.state, "armed");
        assert_eq!(s.words, "#4 auto 13:01");
        assert_eq!(s.job_id, json!("j"));
        assert_eq!(s.seq, json!(4));
        let r = st(&cut(), &[job("j", 4, "running")], &[], &cfg, None);
        assert_eq!(
            (r.state.as_str(), r.words.as_str()),
            ("running", "#4 running")
        );
    }

    #[test]
    fn order_never_before_off() {
        let mut cfg = AutoConfig {
            mode: "ask",
            ..AutoConfig::default()
        };
        cfg.chats.insert("sid1", pref("never"));
        let s = st(&cut(), &[], &[], &cfg, None);
        assert_eq!((s.state.as_str(), s.tag.as_str()), ("never", "never auto"));
        assert_eq!(s.words, "resets 13:00 \u{b7} never");
        let off = st(
            &cut(),
            &[],
            &[],
            &AutoConfig {
                mode: "ask",
                ..AutoConfig::default()
            },
            None,
        );
        assert_eq!(
            (off.state.as_str(), off.words.as_str()),
            ("off", "cut off - resets 13:00")
        );
    }

    #[test]
    fn order_terminal_before_stopped() {
        let mut cfg = on();
        cfg.streak.insert("sid1", Streak { n: 2, uuid: None });
        let s = st(&cut(), &[], &[live("sid1", "", "cli")], &cfg, None);
        assert_eq!(s.state, "terminal");
        assert_eq!(s.words, "resets 13:00 \u{b7} terminal");
    }

    #[test]
    fn order_stopped_before_marker() {
        let mut cfg = on();
        cfg.streak.insert(
            "sid1",
            Streak {
                n: 2,
                uuid: Some("u1".into()),
            },
        );
        let m = marks(&[("sid1_u1", json!({ "jobId": "j" }))]);
        assert_eq!(st(&cut(), &[], &[], &cfg, Some(&m)).state, "stopped");
        // another cut-off's streak does not stop this one
        cfg.streak.insert(
            "sid1",
            Streak {
                n: 2,
                uuid: Some("u0".into()),
            },
        );
        assert_eq!(st(&cut(), &[], &[], &cfg, Some(&m)).state, "declined");
    }

    #[test]
    fn order_marker_before_far() {
        let mut cfg = on();
        cfg.since = Some(at(12, 40, 0));
        let m = marks(&[("sid1_u1", json!({ "jobId": "j" }))]);
        assert_eq!(st(&cut(), &[], &[], &cfg, Some(&m)).state, "declined");
        assert_eq!(st(&cut(), &[], &[], &cfg, Some(&marks(&[]))).state, "far");
    }

    #[test]
    fn order_far_before_late() {
        let mut c = cut();
        c.resets_at = Some(ms(at(11, 0, 0)));
        let mut cfg = on();
        assert_eq!(st(&c, &[], &[], &cfg, Some(&marks(&[]))).state, "late");
        cfg.since = Some(at(12, 40, 0));
        let s = st(&c, &[], &[], &cfg, Some(&marks(&[])));
        assert_eq!(s.state, "far");
        assert_eq!(
            s.why,
            "it was cut off before auto-continue was on here - continue it yourself"
        );
    }

    fn chain_eta(end: &str) -> (Vec<Value>, CiMap<String>) {
        let mut jobs = vec![job("jm", 0, "queued")];
        let mut eta = CiMap::new();
        eta.insert("jm", "after #1".to_string());
        for n in 1..=60 {
            jobs.push(job(&format!("j{n}"), n, "queued"));
            eta.insert(format!("j{n}"), format!("after #{}", n + 1));
        }
        if !end.is_empty() {
            eta.insert("j3", end.to_string());
        }
        (jobs, eta)
    }

    #[test]
    fn after_chain_stops_at_50() {
        let (jobs, eta) = chain_eta("");
        let s = state(&cut(), &jobs, &[], &on(), None, now(), &eta, zone(), FL);
        assert_eq!(s.words, "#0 auto 13:01");
    }

    #[test]
    fn a_multibyte_eta_text_does_not_panic_the_after_test() {
        // byte 6 of "aéééé" falls inside a character
        let jobs = vec![job("jm", 0, "queued")];
        let mut eta = CiMap::new();
        eta.insert("jm", "a\u{e9}\u{e9}\u{e9}\u{e9}".to_string());
        let s = state(&cut(), &jobs, &[], &on(), None, now(), &eta, zone(), FL);
        assert_eq!(s.state, "armed");
    }

    #[test]
    fn behind_wait_keeps_at() {
        let (jobs, eta) = chain_eta("13:05");
        let s = state(&cut(), &jobs, &[], &on(), None, now(), &eta, zone(), FL);
        assert_eq!(s.words, "#0 auto after #1");
        assert_eq!(s.state, "armed");
    }

    /// With N jobs side by side an `after #n` names the job N places back or
    /// the chat's last, not the one just before it:
    /// any #n is followed, to the time it waits for or the end of its
    /// chain. The overlay collector's own test of the same name, which the
    /// jobs session added after this copy was made, carried over.
    #[test]
    fn an_after_names_any_job_and_is_followed_to_its_time() {
        let jobs = vec![
            job("jm", 0, "queued"),
            job("j5", 5, "queued"),
            job("j9", 9, "queued"),
        ];
        let mut eta = CiMap::new();
        eta.insert("jm", "after #5".to_string());
        eta.insert("j5", "after #9".to_string());
        eta.insert("j9", "13:05 (retry)".to_string());
        let s = state(&cut(), &jobs, &[], &on(), None, now(), &eta, zone(), FL);
        assert_eq!(
            (s.words.as_str(), s.state.as_str()),
            ("#0 auto after #5", "armed")
        );
        // the chain ends at a job that is free: the reset's time is the cut-off's own
        eta.insert("j9", "next".to_string());
        let s = state(&cut(), &jobs, &[], &on(), None, now(), &eta, zone(), FL);
        assert_eq!(s.words, "#0 auto 13:01");
    }

    fn sibling(reset: &str, sid: &str) -> CiMap<Value> {
        marks(&[(
            "sid1_other",
            json!({ "sessionId": sid, "resetsAt": reset, "jobId": "j9" }),
        )])
    }

    #[test]
    fn sibling_within_60s_utc() {
        let ms_ = Some(sibling("2026-09-27T13:00:59Z", "sid1"));
        assert_eq!(st(&cut(), &[], &[], &on(), ms_.as_ref()).state, "declined");
        let out = Some(sibling("2026-09-27T13:01:01Z", "sid1"));
        assert_eq!(st(&cut(), &[], &[], &on(), out.as_ref()).state, "ready");
        let other = Some(sibling("2026-09-27T13:00:00Z", "sid2"));
        assert_eq!(st(&cut(), &[], &[], &on(), other.as_ref()).state, "ready");
    }

    #[test]
    fn sibling_skips_failed_job() {
        let m = Some(sibling("2026-09-27T13:00:00Z", "sid1"));
        let failed = json!({ "id": "j9", "seq": 9, "sessionId": "sid1", "state": "failed" });
        assert_eq!(st(&cut(), &[failed], &[], &on(), m.as_ref()).state, "ready");
        let m = Some(marks(&[(
            "sid1_other",
            json!({ "sessionId": "sid1", "resetsAt": "2026-09-27T13:00:00Z", "error": "x" }),
        )]));
        assert_eq!(st(&cut(), &[], &[], &on(), m.as_ref()).state, "ready");
    }
}
