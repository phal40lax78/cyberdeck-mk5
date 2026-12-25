//! Jobs for spare quota (`chatq -WhenSpare`, src/queue.ps1): a job that runs
//! only in the last N minutes of the Claude 5 h usage window, while the
//! window still has quota left, so quota that would reset unused gets used.
//! Until then it waits, still queued. The figure is the reserve's: the
//! overlay's (data/overlay.json `header.usage`), so with none fresh the job
//! waits and says why - it never runs blind. Like the reserve it is one more
//! time in [gates::due_time](crate::gates::due_time), for the job, and its
//! words are the board's ([board::eta](crate::board::eta)). The PowerShell
//! twin is Get-ChatqSpareHold; [hold] is pinned against it by the vectors in
//! native/vectors/spare.json (tests/vectors/spare.ps1), and each side has
//! its own tests besides (tests/sections/usage.ps1, the tests below).

use crate::config::read_config;
use crate::json::{self, ieq};
use crate::paths::Paths;
use crate::reserve::{self, Reserve};
use crate::time::{Flavour, Instant};
use chrono::TimeDelta;
use serde_json::Value;

/// [Get-ChatqSpareMinutes](src/queue.ps1): the least a job's window may be.
pub const MIN_MINUTES: i64 = 5;
/// The most a job's window may be.
pub const MAX_MINUTES: i64 = 120;
/// What `-WhenSpare` alone means.
pub const DEFAULT_MINUTES: i64 = 30;
/// A job waiting for a figure, or for a window to open, looks again this
/// often: the overlay's figure moves while the job waits.
pub const RECHECK_MINUTES: i64 = 5;

/// What a job for spare quota waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// no fresh usage figure, so no knowing
    NoFigure,
    /// a figure with no 5 h window still open (it reset, or none began)
    NoWindow,
    /// the window has no quota left (under the reserve, when one is set):
    /// until it resets and a minute
    Full,
    /// quota is left, and the last minutes begin at `until`
    Starts,
}

/// [Get-ChatqSpareHold](src/queue.ps1)'s `@{ Until; Kind; Soft }`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spare {
    /// when to look again: the reset and a minute, the start of the spare
    /// minutes, or [RECHECK_MINUTES] from now
    pub until: Instant,
    pub kind: Kind,
}

impl Spare {
    /// Only a time to look again, not one the job will run at: it does not
    /// keep the machine awake.
    pub fn soft(&self) -> bool {
        matches!(self.kind, Kind::NoFigure | Kind::NoWindow)
    }
}

/// [Get-ChatqSpareMinutes](src/queue.ps1): a job's `whenSpare`, a whole
/// number of minutes 5 to 120; None for a job that is not for spare quota
/// (also a number with a fraction, as PowerShell reads it a double).
pub fn minutes_of(job: &Value) -> Option<i64> {
    match json::get(Some(job), "whenSpare") {
        Some(Value::Number(n)) => n.as_i64(),
        _ => None,
    }
    .filter(|n| (MIN_MINUTES..=MAX_MINUTES).contains(n))
}

/// [Get-ChatqSpareHold](src/queue.ps1): whether `job`, a Claude one, waits
/// for spare quota: None when it may run now. `usage` is `header.usage[]`;
/// `reserve` the 5 h window's kept-free percent, when one is set.
///
/// The 5 h window of a figure that is fresh (the reserve's rule: not stale,
/// under 30 minutes old, the job's own home) decides. No such figure is
/// [Kind::NoFigure], a window with no reset ahead [Kind::NoWindow]. A window
/// at or past 100 minus the reserve has no quota left: [Kind::Full], until
/// its reset and a minute, as the reserve holds. Before the last N minutes
/// the job waits for them ([Kind::Starts]); inside them, with quota left, it
/// runs.
/// Deferred: DEFERRED.md "Spare quota for an Antigravity job"
pub fn hold(
    usage: &[Value],
    reserve: Option<&Reserve>,
    job: &Value,
    now: Instant,
) -> Option<Spare> {
    let n = minutes_of(job)?;
    let provider = json::to_ps_string(json::get(Some(job), "provider"));
    if !ieq(&provider, "claude") {
        return None;
    }
    let home = json::to_ps_string(json::get(Some(job), "home"));
    let again = Spare {
        until: now + TimeDelta::minutes(RECHECK_MINUTES),
        kind: Kind::NoFigure,
    };
    let Some(e) = reserve::figure(usage, &provider, &home, now) else {
        return Some(again);
    };
    let window = reserve::windows(e).iter().find(|w| {
        json::truthy(Some(w)) && ieq(&json::to_ps_string(json::get(Some(w), "label")), "5h")
    });
    let reset = window.and_then(|w| reserve::at_of(json::get(Some(w), "resetsAt")));
    let (Some(w), Some(rs)) = (window, reset.filter(|rs| *rs > now)) else {
        return Some(Spare {
            kind: Kind::NoWindow,
            ..again
        });
    };
    let kept = reserve.and_then(|r| r.five_hour).unwrap_or(0);
    if reserve::num(json::get(Some(w), "percent")) >= (100 - kept) as f64 {
        return Some(Spare {
            until: rs + TimeDelta::seconds(crate::gates::AFTER_RESET_SECONDS),
            kind: Kind::Full,
        });
    }
    let start = rs - TimeDelta::minutes(n);
    (start > now).then_some(Spare {
        until: start,
        kind: Kind::Starts,
    })
}

/// [Get-ChatqSpareHolds](src/queue.ps1): the hold of each of `jobs` that is
/// for spare quota and waits, by job id. Empty with none for spare quota,
/// before config.json and overlay.json are read.
pub fn holds(p: &Paths, jobs: &[Value], now: Instant, fl: Flavour) -> Vec<(String, Spare)> {
    let mut out = Vec::new();
    let wanting: Vec<&Value> = jobs.iter().filter(|j| minutes_of(j).is_some()).collect();
    if wanting.is_empty() {
        return out;
    }
    let reserve = reserve::reserve_of(&read_config(&p.config(), fl));
    let usage = reserve::overlay_usage(p, fl);
    for j in wanting {
        if let Some(s) = hold(&usage, reserve.as_ref(), j, now) {
            out.push((json::to_ps_string(json::get(Some(j), "id")), s));
        }
    }
    out
}

/// A job's entry of [holds]' answer, ids being case-blind hashtable keys.
pub fn of_job<'a>(holds: &'a [(String, Spare)], id: &str) -> Option<&'a Spare> {
    holds.iter().find(|(i, _)| ieq(i, id)).map(|(_, s)| s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};
    use serde_json::json;

    fn at(s: &str) -> Instant {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    fn ms(t: Instant) -> i64 {
        t.timestamp_millis()
    }

    /// a figure read `ago` minutes before `now`, its 5 h window at
    /// `percent`, resetting at `reset`
    fn figure(now: Instant, ago: i64, percent: i64, reset: Instant) -> Vec<Value> {
        vec![json!({
            "provider": "Claude", "stale": false,
            "at": ms(now - TimeDelta::minutes(ago)),
            "windows": [
                {"label": "week", "percent": 5, "resetsAt": ms(reset + TimeDelta::days(3))},
                {"label": "5h", "percent": percent, "resetsAt": ms(reset)},
            ],
        })]
    }

    fn job(minutes: Value) -> Value {
        json!({"id": "j1", "provider": "claude", "state": "queued", "whenSpare": minutes})
    }

    #[test]
    fn minutes_are_whole_five_to_one_twenty() {
        for (v, want) in [
            (json!(30), Some(30)),
            (json!(5), Some(5)),
            (json!(120), Some(120)),
            (json!(4), None),
            (json!(121), None),
            (json!(30.5), None),
            (json!("30"), None),
            (json!(null), None),
            (json!(true), None),
        ] {
            assert_eq!(minutes_of(&job(v.clone())), want, "{v}");
        }
        assert_eq!(minutes_of(&json!({"id": "x"})), None);
    }

    #[test]
    fn waits_for_the_last_minutes_then_runs() {
        let reset = at("2026-12-04T15:00:00Z");
        let j = job(json!(30));
        // 14:00: spare begins 14:30
        let now = at("2026-12-04T14:00:00Z");
        let s = hold(&figure(now, 2, 40, reset), None, &j, now).unwrap();
        assert_eq!(s.kind, Kind::Starts);
        assert_eq!(s.until, at("2026-12-04T14:30:00Z"));
        assert!(!s.soft());
        // exactly at the start, and after it: runs
        for t in ["2026-12-04T14:30:00Z", "2026-12-04T14:59:59Z"] {
            let now = at(t);
            assert_eq!(hold(&figure(now, 2, 40, reset), None, &j, now), None, "{t}");
        }
        // a longer window starts earlier
        let long = job(json!(120));
        assert_eq!(
            hold(&figure(now, 2, 40, reset), None, &long, now),
            None,
            "inside a 120 minute window at 14:00"
        );
    }

    #[test]
    fn a_full_window_waits_for_its_reset() {
        let reset = at("2026-12-04T15:00:00Z");
        let now = at("2026-12-04T14:40:00Z");
        let j = job(json!(30));
        for p in [100, 250] {
            let s = hold(&figure(now, 1, p, reset), None, &j, now).unwrap();
            assert_eq!(s.kind, Kind::Full, "{p}%");
            assert_eq!(s.until, at("2026-12-04T15:01:00Z"));
            assert!(!s.soft());
        }
        assert_eq!(hold(&figure(now, 1, 99, reset), None, &j, now), None);
        // the reserve's 5h share is quota the job may not use
        let kept = Reserve {
            five_hour: Some(20),
            week: None,
        };
        assert_eq!(hold(&figure(now, 1, 79, reset), Some(&kept), &j, now), None);
        let s = hold(&figure(now, 1, 80, reset), Some(&kept), &j, now).unwrap();
        assert_eq!(s.kind, Kind::Full);
        // a full window before the spare minutes waits for the reset, not them
        let early = at("2026-12-04T11:00:00Z");
        let s = hold(&figure(early, 1, 95, reset), Some(&kept), &j, early).unwrap();
        assert_eq!((s.kind, s.until), (Kind::Full, at("2026-12-04T15:01:00Z")));
        // only the week reserve is none of the 5 h window's business
        let week = Reserve {
            five_hour: None,
            week: Some(50),
        };
        assert_eq!(hold(&figure(now, 1, 90, reset), Some(&week), &j, now), None);
    }

    #[test]
    fn no_fresh_figure_waits_and_looks_again() {
        let reset = at("2026-12-04T15:00:00Z");
        let now = at("2026-12-04T14:40:00Z");
        let j = job(json!(30));
        let again = now + TimeDelta::minutes(RECHECK_MINUTES);
        let nothing = hold(&[], None, &j, now).unwrap();
        assert_eq!((nothing.kind, nothing.until), (Kind::NoFigure, again));
        assert!(nothing.soft());
        // 31 minutes old, stale, another provider, another home
        let old = figure(now, 31, 10, reset);
        assert_eq!(hold(&old, None, &j, now).unwrap().kind, Kind::NoFigure);
        let mut stale = figure(now, 1, 10, reset);
        stale[0]["stale"] = json!(true);
        assert_eq!(hold(&stale, None, &j, now).unwrap().kind, Kind::NoFigure);
        let mut codex = figure(now, 1, 10, reset);
        codex[0]["provider"] = json!("Codex");
        assert_eq!(hold(&codex, None, &j, now).unwrap().kind, Kind::NoFigure);
        let mut homed = job(json!(30));
        homed["home"] = json!("C:\\other\\home");
        assert_eq!(
            hold(&figure(now, 1, 10, reset), None, &homed, now)
                .unwrap()
                .kind,
            Kind::NoFigure
        );
        // a figure with no 5 h window, or one whose reset is past
        let mut none = figure(now, 1, 10, reset);
        none[0]["windows"] = json!([{"label": "week", "percent": 5, "resetsAt": ms(reset)}]);
        assert_eq!(hold(&none, None, &j, now).unwrap().kind, Kind::NoWindow);
        let gone = figure(now, 1, 10, now - TimeDelta::seconds(1));
        let s = hold(&gone, None, &j, now).unwrap();
        assert_eq!((s.kind, s.until, s.soft()), (Kind::NoWindow, again, true));
        let mut zero = figure(now, 1, 0, reset);
        zero[0]["windows"][1]["resetsAt"] = json!(0);
        assert_eq!(hold(&zero, None, &j, now).unwrap().kind, Kind::NoWindow);
    }

    #[test]
    fn only_a_claude_job_for_spare_quota() {
        let now = at("2026-12-04T14:00:00Z");
        let mut codex = job(json!(30));
        codex["provider"] = json!("codex");
        assert_eq!(hold(&[], None, &codex, now), None);
        assert_eq!(
            hold(&[], None, &json!({"id": "x", "provider": "claude"}), now),
            None
        );
        let mut up = job(json!(30));
        up["provider"] = json!("Claude");
        assert!(hold(&[], None, &up, now).is_some());
    }

    #[test]
    fn holds_read_the_files_and_key_by_id() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-spare");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("data")).unwrap();
        let p = Paths::new(root.to_str().unwrap());
        let now = at("2026-12-04T14:00:00Z");
        let reset = at("2026-12-04T15:00:00Z");
        let plain = json!({"id": "a", "provider": "claude"});
        let spare = |id: &str, m: i64| json!({"id": id, "provider": "claude", "whenSpare": m});
        let jobs = [plain.clone(), spare("B-1", 30), spare("c", 120)];
        // no files: both wait for a figure; the plain job has no entry
        let h = holds(&p, &jobs, now, Flavour::Desktop);
        assert_eq!(h.len(), 2);
        assert_eq!(of_job(&h, "b-1").unwrap().kind, Kind::NoFigure);
        assert!(of_job(&h, "a").is_none());
        // a figure and a reserve
        std::fs::write(
            p.overlay(),
            json!({"header": {"usage": figure(now, 1, 85, reset)}}).to_string(),
        )
        .unwrap();
        let h = holds(&p, &jobs, now, Flavour::Desktop);
        assert_eq!(of_job(&h, "B-1").unwrap().kind, Kind::Starts);
        assert!(of_job(&h, "c").is_none(), "inside its 120 minutes");
        std::fs::write(
            p.config(),
            json!({"usage": {"reserve": {"5h": 20}}}).to_string(),
        )
        .unwrap();
        let h = holds(&p, &jobs, now, Flavour::Desktop);
        assert_eq!(of_job(&h, "c").unwrap().kind, Kind::Full);
        assert!(holds(&p, &[plain], now, Flavour::Desktop).is_empty());
    }
}
