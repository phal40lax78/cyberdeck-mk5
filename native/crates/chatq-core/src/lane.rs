//! The lane's gate, before a job runs: whether it may run now, with the
//! outage, login and reminder code that decides it and the status-page read.
//! Pure: no I/O and no step. What starts a process, reads a file or the page,
//! or writes watcher.log is a [LaneIo]; the alerts the gate meets are returned
//! in the [Verdict], for the caller to send.
//! Vector: native/vectors/lane.json.
//!
//! Where the gate cannot go on (a probe or a block reader that cannot run),
//! `gate` says [Gate::Failed], and the loop fails the job through
//! `pick_failed`.

use crate::culture::Culture;
use crate::gates;
use crate::json::{self, ieq, to_ps_string, truthy};
use crate::probe::{self, Probe};
use crate::state::{Blocked, Outage, WatchState};
use crate::time::{Flavour, Instant, Zone, stamp_utc};
use chrono::Duration;
use serde_json::Value;

/// `$script:ChatqDot`
const DOT: &str = "\u{00B7}";

/// A probe is reused for 3 minutes, compared as minutes `< 3`.
pub const REUSE: Duration = Duration::minutes(3);
/// A limit with no end anywhere is waited 15 minutes.
pub const LIMIT_FALLBACK: Duration = Duration::minutes(15);
/// A failed probe blocks the lane 5 minutes times `min(n, FAIL_CAP)`.
pub const FAIL_STEP: Duration = Duration::minutes(5);
/// The cap of that count.
pub const FAIL_CAP: i64 = 6;
/// The failed probe that sends the alert.
pub const FAIL_ALERT_AT: i64 = 3;
/// The outage: the minutes to the next probe, by the attempt (the last one
/// repeats).
pub const OUTAGE_STEPS: [i64; 5] = [1, 2, 5, 10, 15];
/// Is the outage over: the page is read again after 60 s.
pub const STATUS_EVERY: Duration = Duration::seconds(60);
/// Is the outage over: a probe is due 15 minutes after the last one, in case
/// the page lags (`>=`).
pub const PAGE_LAG: Duration = Duration::minutes(15);
/// The outage's reminder: one more word after 6 hours (under 6 is not yet).
pub const REMIND_AFTER: Duration = Duration::hours(6);
/// A login block: the account is looked at again after 15 minutes.
pub const LOGIN_WAIT: Duration = Duration::minutes(15);
/// The status page's read: a 15 s timeout
pub const STATUS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
/// The status page read.
pub const STATUS_URL: &str = "https://status.claude.com/api/v2/components.json";
/// The component read: else the first `Claude API*`.
pub const STATUS_COMPONENT: &str = "Claude Code";

/// An alert the caller sends, as the alert sender takes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    pub event: &'static str,
    pub text: String,
    pub priority: i32,
}

/// What the gate decided.
#[derive(Clone, Debug, PartialEq)]
pub enum Gate {
    /// The run goes on, with the lane's old block for the reset alert.
    Allowed {
        was: Option<Blocked>,
    },
    Held,
    /// The job is failed with this reason, as a run's own refusal is.
    Refused(String),
    /// `pick_failed` fails it with this why.
    Failed(String),
}

/// What the gate decided, and the alerts the caller sends.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub gate: Gate,
    pub alerts: Vec<Alert>,
}

/// What reading status.claude.com gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    /// The component's status, `""` for a component with none.
    Status(String),
    /// No page, no component, or no answer, a connect the system refused
    /// chatqd too.
    NoAnswer,
}

/// What the gate asks of the world.
pub trait LaneIo {
    fn now(&mut self) -> Instant;
    fn culture(&self) -> &Culture;
    fn zone(&self) -> Zone;
    fn flavour(&self) -> Flavour;
    /// The probe. Err: where it cannot run.
    fn probe(&mut self, job: &Value) -> Result<Probe, String>;
    /// The Codex or Claude block reader over the job's home: its `Until`. Err:
    /// where the reader fails.
    fn block(&mut self, job: &Value) -> Result<Option<Instant>, String>;
    /// The status page's answer.
    fn status(&mut self) -> Page;
    /// One line for watcher.log.
    fn log(&mut self, line: &str);
    /// Whether runs may overlap in this world, which is when a run's end
    /// meets the lane rule ([put_block], [enter_outage]).
    /// The frozen vectors' watcher ran one at a time and had no such rule, so
    /// their worlds say no: only chatqd's says yes.
    fn runs_overlap(&self) -> bool {
        false
    }
}

// --- the job, as the gate reads it ------------------------------------------

fn provider(job: &Value) -> String {
    to_ps_string(json::get(Some(job), "provider"))
}

/// `$Job.provider -eq 'claude'`: a null provider is not.
fn is_claude(job: &Value) -> bool {
    ieq(&provider(job), "claude")
}

/// `$Job.provider -eq 'codex'`: a null provider is not, so it is Claude's.
fn is_codex(job: &Value) -> bool {
    ieq(&provider(job), "codex")
}

/// `$Job.provider -eq 'antigravity'`.
fn is_antigravity(job: &Value) -> bool {
    ieq(&provider(job), "antigravity")
}

/// `$Job.provider -eq 'copilotcli'`.
fn is_copilot(job: &Value) -> bool {
    ieq(&provider(job), "copilotcli")
}

fn title(job: &Value) -> String {
    to_ps_string(json::get(Some(job), "title"))
}

fn outage_of<'a>(w: &'a WatchState, lane: &str) -> Option<&'a Outage> {
    w.outage.iter().find(|(k, _)| ieq(k, lane)).map(|(_, o)| o)
}

fn outage_mut<'a>(w: &'a mut WatchState, lane: &str) -> Option<&'a mut Outage> {
    w.outage
        .iter_mut()
        .find(|(k, _)| ieq(k, lane))
        .map(|(_, o)| o)
}

fn hh_mm(io: &dyn LaneIo, t: Instant) -> String {
    io.culture().hh_mm(&io.zone().wall(t))
}

fn hh_mm_ss(io: &dyn LaneIo, t: Instant) -> String {
    io.culture().hh_mm_ss(&io.zone().wall(t))
}

/// ` · status.claude.com: major outage` for a status that is set, else
/// nothing: `if ($o.Status)`, then `-replace '_', ' '`.
fn page_text(status: &Value) -> String {
    if truthy(Some(status)) {
        let s = to_ps_string(Some(status));
        format!(" {DOT} status.claude.com: {}", s.replace('_', " "))
    } else {
        String::new()
    }
}

/// `[int]` of a pair's value: null is 0, a double rounds to even.
fn int_of(v: Option<&Value>) -> i64 {
    match v {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f.round_ties_even() as i64))
            .unwrap_or(0),
        Some(Value::Bool(b)) => i64::from(*b),
        Some(Value::String(s)) => s
            .trim()
            .parse::<f64>()
            .map_or(0, |f| f.round_ties_even() as i64),
        _ => 0,
    }
}

fn text(s: &Option<String>) -> &str {
    s.as_deref().unwrap_or("")
}

fn opt(s: &Option<String>) -> Value {
    s.as_ref().map_or(Value::Null, |s| Value::String(s.clone()))
}

fn held(alerts: Vec<Alert>) -> Verdict {
    Verdict {
        gate: Gate::Held,
        alerts,
    }
}

// --- the gate ---------------------------------------------------------------

/// The lane's verdict for `job`, after the auto-outage calls
/// ([crate::autooutage::check]), and the alerts the caller sends. The reuse
/// window, the outage, the probe and what it found.
pub fn gate(io: &mut dyn LaneIo, w: &mut WatchState, job: &Value) -> Verdict {
    let lane = gates::lane(job);
    let key = format!("{lane}|{}", probe::run_model(job));
    let mut alerts = Vec::new();
    let now = io.now();
    let in_outage = outage_of(w, &lane).is_some();
    if let Some(last) = w.last_allowed.date(&key)
        && now - last < REUSE
        && !in_outage
    {
        return Verdict {
            gate: Gate::Allowed { was: None },
            alerts,
        };
    }
    if in_outage && !outage_over(io, w, job, &mut alerts) {
        return held(alerts);
    }
    let r = match io.probe(job) {
        Ok(r) => r,
        Err(why) => {
            return Verdict {
                gate: Gate::Failed(why),
                alerts,
            };
        }
    };
    let seq = to_ps_string(json::get(Some(job), "seq"));
    if r.allowed {
        let now = io.now();
        w.last_allowed.set(&key, stamp_utc(now).into());
        w.last_allowed.set(&lane, stamp_utc(now).into());
        let was = w
            .blocked
            .iter()
            .find(|(k, _)| ieq(k, &lane))
            .map(|(_, b)| b.clone())
            // Copilot CLI's "allowed" was never asked, so no reset is known,
            // only a wait over: no reset alert
            .filter(|_| !is_copilot(job));
        w.clear_blocked(&lane);
        w.probe_fails.set(&lane, 0.into());
        // Copilot CLI's "allowed" was never asked, so it says nothing of the
        // sign-in: cleared here, each retry would send the login alert again
        // (a run that ends any other way clears it, runpost::policy)
        if !is_copilot(job) {
            w.clear_auth(&lane);
        }
        if let Some(since) = outage_of(w, &lane).map(|o| o.since) {
            w.clear_outage(&lane);
            let ticks = (now - since).num_nanoseconds().unwrap_or(0) / 100;
            let minutes = (ticks as f64 / 600_000_000.0).round_ties_even() as i64;
            io.log(&format!("{lane} back after {minutes} min"));
        }
        io.log(&format!("{lane} allowed"));
        return Verdict {
            gate: Gate::Allowed { was },
            alerts,
        };
    }
    if r.refused {
        io.log(&format!("#{seq} refused: {}", text(&r.error)));
        return Verdict {
            gate: Gate::Refused(text(&r.error).to_string()),
            alerts,
        };
    }
    if r.overloaded {
        let what = if is_claude(job) {
            "the probe got 529 Overloaded".to_string()
        } else {
            let name = io.culture().provider_name(&lane, io.flavour());
            format!("the probe found {name} overloaded")
        };
        enter_outage(io, w, job, &what, &mut alerts, None);
        return held(alerts);
    }
    if r.auth {
        block_login(
            io,
            w,
            job,
            r.error.as_deref(),
            r.detail.as_deref(),
            &mut alerts,
        );
        return held(alerts);
    }
    if r.limited {
        let mut until = r.until;
        if until.is_none() {
            match io.block(job) {
                Ok(u) => until = u,
                Err(why) => {
                    return Verdict {
                        gate: Gate::Failed(why),
                        alerts,
                    };
                }
            }
        }
        let now = io.now();
        let until = match until {
            Some(u) if u > now => u,
            _ => now + LIMIT_FALLBACK,
        };
        w.set_blocked(
            &lane,
            Blocked {
                until,
                kind: opt(&r.kind),
                source: Value::String("probe".into()),
                at: Some(now),
            },
        );
        w.last_allowed.set(&lane, Value::Null);
        let from = if r.no_turn {
            format!(" - {}, no turn spent", text(&r.detail))
        } else {
            String::new()
        };
        io.log(&format!(
            "{lane} still limited until {}{from}",
            hh_mm(io, until)
        ));
        return held(alerts);
    }
    // network, login, a CLI that will not start: back off, and say so on the
    // third miss rather than the first
    let n = int_of(w.probe_fails.get(&lane)) + 1;
    w.probe_fails.set(&lane, n.into());
    let now = io.now();
    w.set_blocked(
        &lane,
        Blocked {
            until: now + FAIL_STEP * i32::try_from(n.min(FAIL_CAP)).unwrap_or(i32::MAX),
            kind: Value::String("probe failed".into()),
            source: opt(&r.error),
            at: None,
        },
    );
    io.log(&format!("{lane} probe failed ({n}): {}", text(&r.error)));
    if n == FAIL_ALERT_AT {
        alerts.push(Alert {
            event: "failed",
            text: format!(
                "can't reach {} to check the limit: {}",
                provider(job),
                text(&r.error)
            ),
            priority: 2,
        });
    }
    held(alerts)
}

// --- the outage -------------------------------------------------------------

/// Into an outage: a 529 or another 5xx, the server's trouble. A page that
/// cannot be read reads as no answer. Public for the post-run's `overloaded`
/// row, which enters it with the run's reason.
///
/// `run_start` is the start of the run whose end this is, None for a probe.
/// Where runs overlap, an outage the lane already holds that a probe or a
/// run's end stepped since then is the same fact this run met: it is left as
/// it is, no second step of the backoff. An outage only an auto job guessed
/// is not that fact, and goes on as always.
pub fn enter_outage(
    io: &mut dyn LaneIo,
    w: &mut WatchState,
    job: &Value,
    why: &str,
    alerts: &mut Vec<Alert>,
    run_start: Option<Instant>,
) {
    let lane = gates::lane(job);
    let now = io.now();
    let known = run_start.filter(|_| io.runs_overlap()).and_then(|start| {
        outage_of(w, &lane)
            .filter(|o| !o.auto_job.as_deref().is_some_and(|j| !j.is_empty()))
            .filter(|o| o.last_probe >= start)
            .map(|o| o.next_check)
    });
    if let Some(next_check) = known {
        io.log(&format!(
            "{lane} overloaded ({why}) - already in an outage, next check {}",
            hh_mm_ss(io, next_check)
        ));
        return;
    }
    if outage_of(w, &lane).is_none() {
        w.set_outage(
            &lane,
            Outage {
                since: now,
                next_check: now,
                last_probe: now,
                status: Value::Null,
                attempts: 0,
                alerted: false,
                reminded: false,
                auto_job: None,
            },
        );
    }
    let page = is_claude(job).then(|| io.status());
    let (status, next_check, alerted) = {
        let Some(o) = outage_mut(w, &lane) else {
            return;
        };
        // a probe met the 529 itself: no longer only an auto job's guess
        o.auto_job = None;
        o.attempts += 1;
        o.last_probe = now;
        let step = OUTAGE_STEPS[usize::try_from(o.attempts.clamp(1, 5)).unwrap_or(1) - 1];
        o.next_check = now + Duration::minutes(step);
        if let Some(p) = page {
            o.status = match p {
                Page::Status(s) => Value::String(s),
                Page::NoAnswer => Value::Null,
            };
        }
        let alerted = o.alerted;
        o.alerted = true;
        (o.status.clone(), o.next_check, alerted)
    };
    let page = page_text(&status);
    io.log(&format!(
        "{lane} overloaded ({why}){page} - next check {}",
        hh_mm_ss(io, next_check)
    ));
    if !alerted {
        let name = io.culture().provider_name(&lane, io.flavour());
        alerts.push(Alert {
            event: "overloaded",
            text: format!(
                "{} {DOT} {why}{page} {DOT} resumes when {name} is back",
                title(job)
            ),
            priority: 0,
        });
    }
    remind(io, w, &lane, job, alerts);
}

/// The outage's reminder: one more word after six hours.
fn remind(
    io: &mut dyn LaneIo,
    w: &mut WatchState,
    lane: &str,
    job: &Value,
    alerts: &mut Vec<Alert>,
) {
    let now = io.now();
    let Some(o) = outage_mut(w, lane) else {
        return;
    };
    if o.reminded || now - o.since < REMIND_AFTER {
        return;
    }
    o.reminded = true;
    let page = page_text(&o.status);
    // Claude's page is read every minute; Codex is only tried, every 15 by now
    let how = if is_claude(job) {
        "checked every minute"
    } else {
        "tried again every 15 min"
    };
    let name = io.culture().provider_name(&provider(job), io.flavour());
    alerts.push(Alert {
        event: "overloaded",
        text: format!(
            "{name} still overloaded after 6 h{page} {DOT} {} waits, {how}",
            title(job)
        ),
        priority: 1,
    });
}

/// Is the outage over, or worth a probe yet?
fn outage_over(
    io: &mut dyn LaneIo,
    w: &mut WatchState,
    job: &Value,
    alerts: &mut Vec<Alert>,
) -> bool {
    let lane = gates::lane(job);
    let Some(next_check) = outage_of(w, &lane).map(|o| o.next_check) else {
        return true;
    };
    let now = io.now();
    if now < next_check {
        return false;
    }
    if !is_claude(job) {
        remind(io, w, &lane, job, alerts);
        return true;
    }
    let s = match io.status() {
        Page::Status(s) => Some(s),
        Page::NoAnswer => None,
    };
    let Some(o) = outage_mut(w, &lane) else {
        return true;
    };
    // `$s -ne $o.Status`: null and "" differ, the letters' case does not
    let same = match (&s, &o.status) {
        (None, Value::Null) => true,
        (Some(a), Value::String(b)) => ieq(a, b),
        _ => false,
    };
    let last_probe = o.last_probe;
    o.status = opt(&s);
    if !same {
        io.log(&format!("status.claude.com: Claude Code {}", text(&s)));
    }
    remind(io, w, &lane, job, alerts);
    if s.as_deref().is_some_and(|s| ieq(s, "operational")) || now - last_probe >= PAGE_LAG {
        return true;
    }
    if let Some(o) = outage_mut(w, &lane) {
        o.next_check = now + STATUS_EVERY;
    }
    false
}

/// `$W.blocked[$lane] = $b` as a run's end writes it, where runs overlap: a
/// block the lane already holds that ends later or at the same moment, and is
/// still ahead of `now`, stays as it is, `kind` and `source` with it, and the
/// run's reason (`said`) is one line of watcher.log.
/// A run that ended in a shorter stop must not cut what another found,
/// and one with no reset of its own, which `gates::force_block` answers the
/// held end for, must not rewrite its `kind` and `at`. Answers the end
/// of the block the lane holds after, which is what the caller tells the user.
/// Where runs do not overlap, a block held and still ahead cannot be (a job
/// starts only once its lane's has passed), and this is `set_blocked`.
pub fn put_block(
    io: &mut dyn LaneIo,
    w: &mut WatchState,
    lane: &str,
    b: Blocked,
    said: &str,
    now: Instant,
) -> Instant {
    let held = w
        .blocked
        .iter()
        .find(|(k, _)| ieq(k, lane))
        .map(|(_, h)| h.until)
        .filter(|u| io.runs_overlap() && *u > now && *u >= b.until);
    let Some(held) = held else {
        let until = b.until;
        w.set_blocked(lane, b);
        return until;
    };
    io.log(&format!(
        "{lane} keeps its block until {} - {said} would end at {}",
        hh_mm(io, held),
        hh_mm(io, b.until)
    ));
    held
}

/// A login block: the account waits, not each job: one alert, and it is
/// looked at again after 15 minutes. Public for the post-run's `auth` row.
/// A block the lane holds that lasts longer stays ([put_block]); the one
/// login alert still goes.
pub fn block_login(
    io: &mut dyn LaneIo,
    w: &mut WatchState,
    job: &Value,
    reason: Option<&str>,
    detail: Option<&str>,
    alerts: &mut Vec<Alert>,
) {
    let lane = gates::lane(job);
    let said = match reason {
        Some(r) if !r.is_empty() => r,
        _ => "login refused",
    };
    let now = io.now();
    let b = Blocked {
        until: now + LOGIN_WAIT,
        kind: Value::String("login needed".into()),
        source: Value::String(said.into()),
        at: None,
    };
    put_block(io, w, &lane, b, "the login", now);
    w.last_allowed.set(&lane, Value::Null);
    io.log(&format!("{lane} {said}"));
    if let Some(d) = detail.filter(|d| !d.is_empty()) {
        io.log(&format!("{lane} error text: {d}"));
    }
    if !w.auth_alerted.iter().any(|k| ieq(k, &lane)) {
        w.set_auth(&lane);
        let how = if is_codex(job) {
            "codex login"
        } else if is_antigravity(job) {
            "sign in to Antigravity (agy)"
        } else if is_copilot(job) {
            "copilot, then /login"
        } else {
            "claude, then /login"
        };
        let name = io.culture().lane_name(&lane, io.flavour());
        alerts.push(Alert {
            event: "failed",
            text: format!(
                "{name} {said} {DOT} run {how}, or check the subscription {DOT} queued prompts wait for it"
            ),
            priority: 2,
        });
    }
}

// --- the status page --------------------------------------------------------

/// The status page's bytes, a file or a body, read as `fl`'s ConvertFrom-Json
/// reads them: the status of the first component named `Claude Code`, else of
/// the first named `Claude API*` (both case-blind), as a string. No parse, no
/// components or no such component is [Page::NoAnswer].
pub fn parse_status(bytes: &[u8], fl: Flavour) -> Page {
    let read = json::parse_tolerant_in(bytes, fl);
    let Some(doc) = read.value else {
        return Page::NoAnswer;
    };
    // `$j.components | Where-Object`: a list is walked, one object is one
    let comps: Vec<&Value> = match json::get(Some(&doc), "components") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(o @ Value::Object(_)) => vec![o],
        _ => Vec::new(),
    };
    fn name(c: &Value) -> Option<&str> {
        match json::get(Some(c), "name") {
            Some(Value::String(s)) => Some(s.as_str()),
            _ => None,
        }
    }
    let found = comps
        .iter()
        .find(|c| name(c).is_some_and(|n| ieq(n, STATUS_COMPONENT)))
        .or_else(|| {
            comps.iter().find(|c| {
                name(c).is_some_and(|n| {
                    n.get(..10)
                        .is_some_and(|p| p.eq_ignore_ascii_case("Claude API"))
                })
            })
        });
    match found {
        Some(c) => Page::Status(to_ps_string(json::get(Some(c), "status"))),
        None => Page::NoAnswer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};
    use serde_json::json;
    use std::collections::VecDeque;

    struct Fake {
        now: Instant,
        culture: Culture,
        probes: VecDeque<Result<Probe, String>>,
        blocks: VecDeque<Result<Option<Instant>, String>>,
        pages: VecDeque<Page>,
        calls: Vec<String>,
        overlap: bool,
    }

    impl LaneIo for Fake {
        fn now(&mut self) -> Instant {
            self.now
        }
        fn culture(&self) -> &Culture {
            &self.culture
        }
        fn zone(&self) -> Zone {
            Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap())
        }
        fn flavour(&self) -> Flavour {
            Flavour::Core
        }
        fn probe(&mut self, _job: &Value) -> Result<Probe, String> {
            self.calls.push("probe".into());
            self.probes.pop_front().expect("one probe too many")
        }
        fn block(&mut self, _job: &Value) -> Result<Option<Instant>, String> {
            self.calls.push("block".into());
            self.blocks.pop_front().expect("one block read too many")
        }
        fn status(&mut self) -> Page {
            self.calls.push("status".into());
            self.pages.pop_front().expect("one page read too many")
        }
        fn log(&mut self, line: &str) {
            self.calls.push(format!("log {line}"));
        }
        fn runs_overlap(&self) -> bool {
            self.overlap
        }
    }

    fn t0() -> Instant {
        DateTime::parse_from_rfc3339("2026-10-15T09:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn fake() -> Fake {
        Fake {
            now: t0(),
            culture: Culture::invariant(),
            probes: VecDeque::new(),
            blocks: VecDeque::new(),
            pages: VecDeque::new(),
            calls: Vec::new(),
            overlap: false,
        }
    }

    /// A world where runs overlap: the lane rule holds.
    fn side_by_side() -> Fake {
        Fake {
            overlap: true,
            ..fake()
        }
    }

    fn held_until(mins: i64) -> Blocked {
        Blocked {
            until: t0() + Duration::minutes(mins),
            kind: json!("weekly"),
            source: json!("probe"),
            at: Some(t0() - Duration::minutes(1)),
        }
    }

    fn allowed() -> Probe {
        Probe {
            allowed: true,
            ..Probe::default()
        }
    }

    fn overloaded() -> Probe {
        Probe {
            overloaded: true,
            ..Probe::default()
        }
    }

    fn claude() -> Value {
        json!({"id": "j7", "seq": 7, "title": "chat 7", "provider": "claude"})
    }

    /// A claude lane in an outage whose next check is due.
    fn down(since_secs: i64, status: Value) -> WatchState {
        let mut w = WatchState::default();
        w.set_outage(
            "claude",
            Outage {
                since: t0() - Duration::seconds(since_secs),
                next_check: t0() - Duration::seconds(5),
                last_probe: t0() - Duration::seconds(60),
                status,
                attempts: 1,
                alerted: true,
                reminded: false,
                auto_job: None,
            },
        );
        w
    }

    #[test]
    fn a_recheck_not_yet_due_reads_no_page() {
        let mut io = fake();
        let mut w = down(600, json!("major_outage"));
        w.outage[0].1.next_check = t0() + Duration::seconds(30);
        let v = gate(&mut io, &mut w, &claude());
        assert_eq!(v.gate, Gate::Held);
        assert!(io.calls.is_empty(), "no page read before next_check");
    }

    #[test]
    fn after_a_probe_a_page_with_no_answer_leaves_no_status() {
        let mut io = fake();
        io.probes.push_back(Ok(overloaded()));
        io.pages.push_back(Page::NoAnswer);
        let mut w = WatchState::default();
        let v = gate(&mut io, &mut w, &claude());
        assert_eq!(v.gate, Gate::Held);
        let o = &w.outage[0].1;
        assert_eq!(
            o.status,
            Value::Null,
            "no status, as for a page that gave none"
        );
        assert_eq!(o.attempts, 1);
        assert_eq!(
            io.calls,
            [
                "probe".to_string(),
                "status".into(),
                "log claude overloaded (the probe got 529 Overloaded) - next check 09:01:00".into()
            ],
            "no page text in the line"
        );
        assert_eq!(v.alerts.len(), 1);
        assert_eq!(
            v.alerts[0].text,
            "chat 7 \u{b7} the probe got 529 Overloaded \u{b7} resumes when Claude is back"
        );
    }

    #[test]
    fn a_page_read_that_changes_the_status_logs_it_with_its_trailing_space() {
        let mut io = fake();
        io.pages.push_back(Page::NoAnswer);
        let mut w = down(600, json!("major_outage"));
        let v = gate(&mut io, &mut w, &claude());
        // 60 s after the last probe, the page says nothing: it waits a minute
        assert_eq!(v.gate, Gate::Held);
        assert_eq!(io.calls[1], "log status.claude.com: Claude Code ");
        assert_eq!(w.outage[0].1.status, Value::Null);
        assert_eq!(w.outage[0].1.next_check, t0() + STATUS_EVERY);
    }

    #[test]
    fn an_allowed_probe_makes_the_null_and_false_pairs_and_names_the_old_block() {
        let mut io = fake();
        io.probes.push_back(Ok(allowed()));
        let mut w = WatchState::default();
        w.set_blocked(
            "Claude",
            Blocked {
                until: t0() + Duration::minutes(5),
                kind: json!("five_hour"),
                source: json!("probe"),
                at: None,
            },
        );
        let v = gate(&mut io, &mut w, &claude());
        match v.gate {
            Gate::Allowed { was: Some(b) } => assert_eq!(b.kind, json!("five_hour")),
            g => panic!("{g:?}"),
        }
        assert!(w.blocked.is_empty());
        let out = w.to_w();
        assert_eq!(out["blocked"], json!([{"k": "Claude", "v": null}]));
        assert_eq!(out["authAlerted"], json!([{"k": "claude", "v": false}]));
        assert_eq!(io.calls, ["probe", "log claude allowed"]);
    }

    #[test]
    fn a_probe_that_cannot_run_fails_the_job_with_the_alerts_so_far() {
        let mut io = fake();
        io.probes.push_back(Err("claude.exe did not start".into()));
        io.pages.push_back(Page::Status("operational".into()));
        let mut w = down(7 * 3600, json!("major_outage"));
        let v = gate(&mut io, &mut w, &claude());
        assert_eq!(v.gate, Gate::Failed("claude.exe did not start".into()));
        assert_eq!(v.alerts.len(), 1, "the six-hour reminder went with it");
        assert_eq!(v.alerts[0].priority, 1);
        assert!(w.outage[0].1.reminded, "its write stays");
    }

    #[test]
    fn a_block_reader_that_throws_fails_the_job() {
        let mut io = fake();
        io.probes.push_back(Ok(Probe {
            limited: true,
            ..Probe::default()
        }));
        io.blocks.push_back(Err("Cannot convert value".into()));
        let mut w = WatchState::default();
        let v = gate(&mut io, &mut w, &claude());
        assert_eq!(v.gate, Gate::Failed("Cannot convert value".into()));
        assert!(w.blocked.is_empty());
    }

    #[test]
    fn the_page_is_read_as_the_editions_read_it() {
        let doc = br#"{"components":[{"name":"claude.ai","status":"x"},{"name":"CLAUDE api (x)","status":"under_maintenance"}]}"#;
        assert_eq!(
            parse_status(doc, Flavour::Desktop),
            Page::Status("under_maintenance".into())
        );
        let comma = br#"{"components":[{"name":"Claude Code","status":"operational"},]}"#;
        assert_eq!(parse_status(comma, Flavour::Desktop), Page::NoAnswer);
        assert_eq!(
            parse_status(comma, Flavour::Core),
            Page::Status("operational".into())
        );
        assert_eq!(parse_status(b"[]", Flavour::Core), Page::NoAnswer);
    }

    #[test]
    fn a_login_failure_keeps_a_longer_block_and_still_sends_its_one_alert() {
        let mut io = side_by_side();
        let mut w = WatchState::default();
        w.set_blocked("claude", held_until(120));
        w.last_allowed.set("claude", json!("2026-10-15T08:59:00Z"));
        let mut alerts = Vec::new();
        block_login(
            &mut io,
            &mut w,
            &claude(),
            Some("login refused: x"),
            None,
            &mut alerts,
        );
        assert_eq!(
            w.blocked[0].1,
            held_until(120),
            "the limit stands as it was"
        );
        assert!(
            w.last_allowed.date("claude").is_none(),
            "last_allowed is nulled either way"
        );
        assert_eq!(alerts.len(), 1, "the login alert goes");
        assert!(w.auth_alerted.iter().any(|k| k == "claude"));
        assert_eq!(
            io.calls,
            [
                "log claude keeps its block until 11:00 - the login would end at 09:15",
                "log claude login refused: x"
            ]
        );
        // told already: the block is still kept, and no second alert
        block_login(&mut io, &mut w, &claude(), None, None, &mut alerts);
        assert_eq!(alerts.len(), 1);
        assert_eq!(w.blocked[0].1, held_until(120));
    }

    #[test]
    fn a_signed_out_antigravity_job_is_told_to_sign_in_to_agy() {
        let mut io = side_by_side();
        let mut w = WatchState::default();
        let job = json!({"id": "j8", "seq": 8, "title": "chat 8", "provider": "antigravity"});
        let mut alerts = Vec::new();
        block_login(&mut io, &mut w, &job, None, None, &mut alerts);
        assert_eq!(alerts.len(), 1);
        let text = &alerts[0].text;
        assert!(text.contains("run sign in to Antigravity (agy),"), "{text}");
        assert!(!text.contains("/login"), "{text}");
    }

    #[test]
    fn a_login_failure_replaces_a_block_that_ends_sooner_or_has_passed() {
        for held in [5, -5] {
            let mut io = side_by_side();
            let mut w = WatchState::default();
            w.set_blocked("claude", held_until(held));
            block_login(&mut io, &mut w, &claude(), None, None, &mut Vec::new());
            let b = &w.blocked[0].1;
            assert_eq!(b.until, t0() + LOGIN_WAIT, "held {held}");
            assert_eq!(b.kind, json!("login needed"));
            assert_eq!(io.calls, ["log claude login refused"]);
        }
    }

    #[test]
    fn where_runs_do_not_overlap_the_login_replaces_any_block() {
        let mut io = fake();
        let mut w = WatchState::default();
        w.set_blocked("claude", held_until(120));
        block_login(&mut io, &mut w, &claude(), None, None, &mut Vec::new());
        assert_eq!(w.blocked[0].1.until, t0() + LOGIN_WAIT);
    }

    #[test]
    fn a_block_of_the_same_end_keeps_the_held_kind_and_source() {
        let mut io = side_by_side();
        let mut w = WatchState::default();
        w.set_blocked("claude", held_until(15));
        let held = w.blocked[0].1.clone();
        let b = Blocked {
            until: t0() + Duration::minutes(15),
            kind: json!("five_hour"),
            source: json!("run"),
            at: None,
        };
        let until = put_block(&mut io, &mut w, "claude", b.clone(), "a run's limit", t0());
        assert_eq!(until, b.until);
        assert_eq!(w.blocked[0].1, held);
        assert_eq!(io.calls.len(), 1, "{:?}", io.calls);
    }

    #[test]
    fn a_second_outage_met_by_a_run_that_began_before_it_is_one_step() {
        let mut io = side_by_side();
        let mut w = down(600, json!("major_outage"));
        // stepped a minute ago, by a run that ended: this run began before that
        let (attempts, next, probe) = {
            let o = &w.outage[0].1;
            (o.attempts, o.next_check, o.last_probe)
        };
        let mut alerts = Vec::new();
        let began = t0() - Duration::minutes(5);
        enter_outage(
            &mut io,
            &mut w,
            &claude(),
            "API Error: 529",
            &mut alerts,
            Some(began),
        );
        let o = &w.outage[0].1;
        assert_eq!(
            (o.attempts, o.next_check, o.last_probe),
            (attempts, next, probe)
        );
        assert!(alerts.is_empty(), "no alert, no reminder");
        assert_eq!(
            io.calls,
            ["log claude overloaded (API Error: 529) - already in an outage, next check 08:59:55"],
            "no page read, one line"
        );
    }

    #[test]
    fn an_outage_older_than_the_run_is_new_evidence_and_steps() {
        let mut io = side_by_side();
        io.pages.push_back(Page::Status("major_outage".into()));
        let mut w = down(600, json!("major_outage"));
        let mut alerts = Vec::new();
        // the run began after the last probe: it met the 529 on its own
        let began = t0() - Duration::seconds(30);
        enter_outage(&mut io, &mut w, &claude(), "x", &mut alerts, Some(began));
        let o = &w.outage[0].1;
        assert_eq!(o.attempts, 2);
        assert_eq!(o.last_probe, t0());
        assert_eq!(o.next_check, t0() + Duration::minutes(2));
    }

    #[test]
    fn a_probe_and_a_world_of_one_run_step_the_outage_as_they_did() {
        // a probe has no run to begin before it
        let mut io = side_by_side();
        io.pages.push_back(Page::Status("x".into()));
        let mut w = down(600, json!("x"));
        enter_outage(&mut io, &mut w, &claude(), "x", &mut Vec::new(), None);
        assert_eq!(w.outage[0].1.attempts, 2);
        // and where runs do not overlap, a run's end steps it too
        let mut io = fake();
        io.pages.push_back(Page::Status("x".into()));
        let mut w = down(600, json!("x"));
        let began = t0() - Duration::minutes(5);
        enter_outage(
            &mut io,
            &mut w,
            &claude(),
            "x",
            &mut Vec::new(),
            Some(began),
        );
        assert_eq!(w.outage[0].1.attempts, 2);
    }

    #[test]
    fn an_outage_an_auto_job_guessed_is_stepped_by_the_run_that_met_it() {
        let mut io = side_by_side();
        io.pages.push_back(Page::Status("x".into()));
        let mut w = down(600, json!("x"));
        w.outage[0].1.auto_job = Some("j9".into());
        w.outage[0].1.alerted = false;
        let mut alerts = Vec::new();
        let began = t0() - Duration::minutes(5);
        enter_outage(&mut io, &mut w, &claude(), "x", &mut alerts, Some(began));
        let o = &w.outage[0].1;
        assert_eq!(o.attempts, 2);
        assert!(o.auto_job.is_none(), "now a probe's fact");
        assert_eq!(alerts.len(), 1, "its alert goes once");
    }

    /// The status page as captured: the incident, all well, and only
    /// claude.ai down.
    #[test]
    fn the_captured_status_pages_read_as_claude_codes_status() {
        for (name, want) in [
            ("claude-summary-incident", "partial_outage"),
            ("claude-summary-ok", "operational"),
            ("claude-summary-claudeai-only", "operational"),
        ] {
            let bytes = std::fs::read(format!(
                "{}/../../../tests/fixtures/status/{name}.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap();
            match parse_status(&bytes, Flavour::Desktop) {
                Page::Status(s) => assert_eq!(s, want, "{name}"),
                Page::NoAnswer => panic!("{name}: no answer"),
            }
        }
    }
}
