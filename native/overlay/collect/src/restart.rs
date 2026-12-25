//! The memory restart's fuse: ports [Update-ChatOverlayRestartDue](src/overlay-host.ps1),
//! The rule is shared: [restart_over] settles the figure and says whether it
//! is over the limit. [restart_due] adds PowerShell's text, "after the heap
//! compacted" and all, held to PowerShell's by the vector
//! native/vectors/overlay-memory.json (kind `restart`); the Rust host words
//! its own line from [restart_over] ([crate::host::due]).

use crate::words::text;
use chrono::{NaiveDateTime, TimeDelta};
use serde_json::json;

/// `$H.StartedAt`, `Settled`, `MemRestart`.
#[derive(Clone, Debug, Default)]
pub struct RestartState {
    /// `StartedAt`: None where it is no `[datetime]`
    pub started_at: Option<NaiveDateTime>,
    /// `Settled`: the lowest figure from 30 minutes into the run on
    pub settled: Option<f64>,
    /// `MemRestart`: why a restart is due, once it is
    pub mem_restart: Option<String>,
}

/// The rule of Update-ChatOverlayRestartDue at `now` with `after_mb`, the
/// private MB a look gave (None for none), `limit` being the MB to restart
/// at: the figure kept as settled where it is the lowest from 30 minutes in,
/// and `Some((mb, over settled))` where it is due - at the limit or more, 50
/// or more over where the run settled, the run an hour old; 0 is never. None
/// too where a restart is already due.
pub fn restart_over(
    st: &mut RestartState,
    after_mb: Option<f64>,
    now: NaiveDateTime,
    limit: i32,
) -> Option<(f64, f64)> {
    let (Some(mb), None, Some(start)) = (after_mb, &st.mem_restart, st.started_at) else {
        return None;
    };
    let age = now - start;
    if age >= TimeDelta::minutes(30) && st.settled.is_none_or(|s| mb < s) {
        st.settled = Some(mb);
    }
    let settled = st.settled?;
    if limit <= 0 || age < TimeDelta::minutes(60) {
        return None;
    }
    if mb < f64::from(limit) || mb < settled + 50.0 {
        return None;
    }
    Some((mb, mb - settled))
}

/// Update-ChatOverlayRestartDue at `now` with `after_mb`, `restart_mb` being
/// `[int]` of config overlay.restartMB ([restart_over]), in PowerShell's words.
pub fn restart_due(
    st: &mut RestartState,
    after_mb: Option<f64>,
    now: NaiveDateTime,
    restart_mb: i32,
) {
    let Some((mb, over)) = restart_over(st, after_mb, now, restart_mb) else {
        return;
    };
    let n = |x: f64| text(Some(&json!(x)));
    st.mem_restart = Some(format!(
        "private {} MB after the heap compacted, over overlay.restartMB {restart_mb} and {} over where this run settled - restarting to give it back",
        n(mb),
        n(over)
    ));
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
    fn restart_over_matches_restart_due() {
        for limit in [0, 100, 300] {
            for (settled_mb, mb, min) in [(250.0, 400.0, 63), (20.0, 120.0, 63), (250.0, 400.0, 40)]
            {
                let fresh = || RestartState {
                    started_at: Some(at(0)),
                    settled: Some(settled_mb),
                    mem_restart: None,
                };
                let (mut a, mut b) = (fresh(), fresh());
                let over = restart_over(&mut a, Some(mb), at(min), limit);
                restart_due(&mut b, Some(mb), at(min), limit);
                assert_eq!(
                    over.is_some(),
                    b.mem_restart.is_some(),
                    "{limit} {mb} {min}"
                );
                assert_eq!(a.settled, b.settled);
                if let Some((m, o)) = over {
                    assert_eq!((m, o), (mb, mb - settled_mb));
                }
            }
        }
    }

    #[test]
    fn restart_over_leaves_a_restart_already_due_and_an_unstamped_run_alone() {
        let mut st = RestartState {
            started_at: Some(at(0)),
            settled: Some(20.0),
            mem_restart: Some("due".into()),
        };
        assert!(restart_over(&mut st, Some(400.0), at(63), 100).is_none());
        let mut st = RestartState {
            started_at: None,
            settled: Some(20.0),
            mem_restart: None,
        };
        assert!(restart_over(&mut st, Some(400.0), at(63), 100).is_none());
    }

    #[test]
    fn restart_over_settles_from_30_minutes_on_and_the_lowest_figure_wins() {
        let mut st = RestartState {
            started_at: Some(at(0)),
            ..Default::default()
        };
        // before 30 minutes: nothing settled
        assert!(restart_over(&mut st, Some(250.0), at(29), 100).is_none());
        assert_eq!(st.settled, None);
        assert!(restart_over(&mut st, Some(250.0), at(30), 100).is_none());
        assert_eq!(st.settled, Some(250.0));
        assert!(restart_over(&mut st, Some(200.0), at(40), 100).is_none());
        assert_eq!(st.settled, Some(200.0));
        assert!(restart_over(&mut st, Some(220.0), at(45), 100).is_none());
        assert_eq!(st.settled, Some(200.0));
    }
}
