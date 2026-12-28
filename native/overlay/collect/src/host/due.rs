//! The memory restart, as the PowerShell headless host times it
//! ([Start-ChatOverlayHeadlessHost](src/overlay-host.ps1)'s CompactAt): a
//! look at the host's own private memory 3 minutes in and every 5 minutes
//! after, each fed to the shared rule ([crate::restart::restart_over]).
//! PowerShell compacts its heap first and looks at what is left; the Rust
//! host has no heap to compact, so it looks at what it holds - a figure far
//! below PowerShell's, to which overlay.restartMB's 300 was set and which
//! it would never reach. The Rust host has its own limit, [RUST_RESTART_MB],
//! unless config.json names overlay.restartMB ([limit]); the 50 MB over the
//! settled figure and the run an hour old are the shared terms. The line it
//! logs is its own. The restart is taken once nothing is under way, or
//! after [MemHold]'s bound, as the version's is ([super::host]).
//!
//! On a Mac no restart is taken: what it counts there is another measure
//! than Windows' private bytes and no limit for it has been measured, so
//! the figure only goes to the hourly `sample` line.
//!
//! The times are local, as Get-Date's are.

use crate::restart::{RestartState, restart_over};
use crate::words::text;
use chrono::{NaiveDateTime, TimeDelta};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// The Rust host's own limit, in private MB, where config.json does not
/// name overlay.restartMB: about 8 times the 12 MB docs/testing-by-hand.md
/// allows at hour 20 and some 90 hours of the 1 MB/h growth it allows, a third of
/// PowerShell's. Reasoned, not yet measured (FUTURE_WORK.md "The Rust host:
/// what is left").
pub const RUST_RESTART_MB: i32 = 100;

/// The limit and whether config.json chose it: `raw` is config.json's whole
/// object, `defaulted` the overlay config's `restartMB` (clamped, 300 where
/// unset). `overlay.restartMB` present and not null, in any case, is the
/// chosen limit - 0 for never; else the Rust host's own.
pub fn limit(raw: Option<&Value>, defaulted: i32) -> (i32, bool) {
    let set = chatq_core::json::get(chatq_core::json::get(raw, "overlay"), "restartMB");
    match set {
        Some(v) if !v.is_null() => (defaulted, true),
        _ => (RUST_RESTART_MB, false),
    }
}

/// A due memory restart held while something is under way: said once, and
/// taken anyway once held `max` - a pointer left resting on the panel must
/// not keep a grown host from giving its memory back (as [super::life::CodeHold]
/// for the version's).
#[derive(Clone, Debug, Default)]
pub struct MemHold {
    since: Option<Instant>,
}

impl MemHold {
    /// A restart `due` or not at `now`, `who` what is under way (empty for
    /// nothing): whether to restart now, and the line to log.
    pub fn due(
        &mut self,
        due: bool,
        who: &[&str],
        now: Instant,
        max: Duration,
    ) -> (bool, Option<String>) {
        if !due {
            self.since = None;
            return (false, None);
        }
        if who.is_empty() {
            self.since = None;
            return (true, None);
        }
        let who = who.join(", ");
        match self.since {
            None => {
                self.since = Some(now);
                (
                    false,
                    Some(format!(
                        "the memory restart is due - waiting: {who} under way"
                    )),
                )
            }
            Some(t) => {
                let held = now.duration_since(t);
                if held < max {
                    return (false, None);
                }
                let line = format!(
                    "the memory restart is due - held {} min by {who}, restarting anyway",
                    held.as_secs() / 60
                );
                (true, Some(line))
            }
        }
    }

    /// Nothing due: nothing held.
    pub fn clear(&mut self) {
        self.since = None;
    }
}

/// The first look, this long after the start.
const FIRST: TimeDelta = TimeDelta::minutes(3);
/// Then one this often.
const EVERY: TimeDelta = TimeDelta::minutes(5);

/// `$H.CompactAt`, `StartedAt`, `Settled`, `MemRestart`.
#[derive(Clone, Debug)]
pub struct MemLook {
    /// the next look
    pub at: NaiveDateTime,
    pub st: RestartState,
}

impl MemLook {
    /// A host started at `start`.
    pub fn new(start: NaiveDateTime) -> MemLook {
        MemLook {
            at: start + FIRST,
            st: RestartState {
                started_at: Some(start),
                ..RestartState::default()
            },
        }
    }

    /// After a pass at `now`: when a look is due, `mb` (the private MB) is
    /// read and held against `limit` ([limit]: the MB, and whether
    /// config.json chose it), both read only on a look. Why a restart is
    /// due, once it is.
    pub fn after_pass(
        &mut self,
        now: NaiveDateTime,
        mb: impl FnOnce() -> Option<f64>,
        limit: impl FnOnce() -> (i32, bool),
    ) -> Option<&str> {
        if now >= self.at {
            self.at = now + EVERY;
            let mb = mb();
            let (n, chosen) = limit();
            if let Some((mb, over)) = restart_over(&mut self.st, mb, now, n) {
                let f = |x: f64| text(Some(&json!(x)));
                let what = if chosen {
                    format!("over overlay.restartMB {n}")
                } else {
                    format!("over the Rust host's {n} MB")
                };
                self.st.mem_restart = Some(format!(
                    "private {} MB, {what} and {} over where this run settled - restarting to give it back",
                    f(mb),
                    f(over)
                ));
            }
        }
        self.st.mem_restart.as_deref()
    }
}

/// `[Math]::Round($p.PrivateMemorySize64 / 1MB)` of this process: whole MB,
/// half to even.
pub fn private_mb() -> Option<f64> {
    restart_mb_of(crate::sys::own_private_bytes(), cfg!(target_os = "macos"))
}

/// `bytes` as the figure a restart is judged on: none on a Mac.
fn restart_mb_of(bytes: Option<u64>, mac: bool) -> Option<f64> {
    bytes
        .filter(|_| !mac)
        .map(|b| (b as f64 / 1_048_576.0).round_ties_even())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(min: i64) -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 10, 29)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap()
            + TimeDelta::minutes(min)
    }

    #[test]
    fn it_looks_3_minutes_in_then_every_5_and_is_due_at_the_first_look_past_the_hour() {
        let mut m = MemLook::new(at(0));
        let mut looks = Vec::new();
        let mut due = None;
        // a pass a minute: 250 throughout the first hour, so settled at 250
        // by the look at 33; 400 from 60, first looked at 63
        for min in 0..=70 {
            let mb = if min >= 60 { 400.0 } else { 250.0 };
            let r = m.after_pass(
                at(min),
                || {
                    looks.push(min);
                    Some(mb)
                },
                || (300, true),
            );
            if due.is_none() {
                due = r.map(|s| (min, s.to_string()));
            }
        }
        assert_eq!(
            looks,
            [3, 8, 13, 18, 23, 28, 33, 38, 43, 48, 53, 58, 63, 68]
        );
        let (min, why) = due.unwrap();
        assert_eq!(min, 63);
        assert_eq!(
            why,
            "private 400 MB, over overlay.restartMB 300 and 150 over where this run settled - restarting to give it back"
        );
    }

    /// A run `min` minutes old looked at once at `mb`, settled at `settled`.
    fn look_at(min: i64, settled: f64, mb: f64, lim: (i32, bool)) -> Option<String> {
        let mut m = MemLook::new(at(0));
        m.st.settled = Some(settled);
        m.at = at(min);
        m.after_pass(at(min), || Some(mb), || lim)
            .map(str::to_string)
    }

    #[test]
    fn with_no_restart_mb_set_the_rust_host_s_own_100_is_the_limit() {
        assert_eq!(
            look_at(63, 20.0, 120.0, (RUST_RESTART_MB, false)).as_deref(),
            Some(
                "private 120 MB, over the Rust host's 100 MB and 100 over where this run settled - restarting to give it back"
            )
        );
        // under 100, or under 50 over the settled figure, is not due
        assert!(look_at(63, 20.0, 90.0, (RUST_RESTART_MB, false)).is_none());
        assert!(look_at(63, 90.0, 130.0, (RUST_RESTART_MB, false)).is_none());
    }

    #[test]
    fn restart_mb_set_by_hand_is_the_limit_and_0_is_never() {
        assert!(look_at(63, 20.0, 120.0, (300, true)).is_none());
        assert_eq!(
            look_at(63, 20.0, 400.0, (300, true)).as_deref(),
            Some(
                "private 400 MB, over overlay.restartMB 300 and 380 over where this run settled - restarting to give it back"
            )
        );
        assert!(look_at(63, 20.0, 4000.0, (0, true)).is_none());
    }

    #[test]
    fn limit_reads_the_raw_word_case_blind_and_null_as_unset() {
        let none = (RUST_RESTART_MB, false);
        assert_eq!(limit(None, 300), none);
        assert_eq!(limit(Some(&json!({})), 300), none);
        assert_eq!(limit(Some(&json!({ "overlay": {} })), 300), none);
        assert_eq!(
            limit(Some(&json!({ "overlay": { "restartMB": null } })), 300),
            none
        );
        assert_eq!(
            limit(Some(&json!({ "overlay": { "restartMB": 500 } })), 500),
            (500, true)
        );
        assert_eq!(
            limit(Some(&json!({ "OVERLAY": { "RestartMb": 0 } })), 0),
            (0, true)
        );
        // any non-null word counts as chosen; the figure is the caller's
        assert_eq!(
            limit(Some(&json!({ "overlay": { "restartMB": "abc" } })), 0),
            (0, true)
        );
        assert_eq!(
            limit(Some(&json!({ "overlay": { "restartMB": 9999 } })), 4096),
            (4096, true)
        );
    }

    #[test]
    fn mem_hold_goes_at_once_with_nothing_under_way_says_a_hold_once_then_goes_at_its_bound() {
        let max = Duration::from_secs(600);
        let t0 = Instant::now();
        let mut h = MemHold::default();
        assert_eq!(h.due(true, &[], t0, max), (true, None));
        assert_eq!(
            h.due(true, &["the panel"], t0, max),
            (
                false,
                Some("the memory restart is due - waiting: the panel under way".into())
            )
        );
        assert_eq!(
            h.due(true, &["the panel"], t0 + Duration::from_secs(599), max),
            (false, None)
        );
        assert_eq!(
            h.due(
                true,
                &["the panel", "the console"],
                t0 + Duration::from_secs(660),
                max
            ),
            (
                true,
                Some("the memory restart is due - held 11 min by the panel, the console, restarting anyway".into())
            )
        );
    }

    #[test]
    fn mem_hold_clears_when_no_longer_due() {
        let max = Duration::from_secs(600);
        let t0 = Instant::now();
        let mut h = MemHold::default();
        assert!(h.due(true, &["the panel"], t0, max).1.is_some());
        assert_eq!(h.due(false, &["the panel"], t0, max), (false, None));
        // held afresh: said again, not taken as an old hold
        assert!(
            h.due(true, &["the panel"], t0 + Duration::from_secs(900), max)
                .1
                .unwrap()
                .contains("waiting")
        );
    }

    #[test]
    fn a_macs_footprint_is_no_figure_to_restart_on() {
        let bytes = Some(400 * 1_048_576);
        assert_eq!(restart_mb_of(bytes, false), Some(400.0));
        assert_eq!(restart_mb_of(bytes, true), None);
    }

    #[test]
    fn no_figure_and_no_limit_never_restart() {
        let mut m = MemLook::new(at(0));
        for min in 0..=120 {
            assert!(m.after_pass(at(min), || None, || (300, true)).is_none());
        }
        let mut m = MemLook::new(at(0));
        for min in 0..=120 {
            assert!(
                m.after_pass(at(min), || Some(4000.0), || (0, true))
                    .is_none()
            );
        }
    }
}
