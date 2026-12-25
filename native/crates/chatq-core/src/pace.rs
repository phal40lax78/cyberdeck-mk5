//! A usage window's pace: where the use so far lands at the reset - the
//! average since the window opened, there being no sample history. The
//! window's start is not reported: it is the reset less the length the
//! label names. Pure, so the heads-up can ask it as the gauges do.
//! [Get-ChatqUsagePace](src/alerts.ps1) is the PowerShell twin of `out`.

/// How long a 5h and a week window run, ms.
pub const FIVE_MS: i64 = 5 * 3_600_000;
pub const WEEK_MS: i64 = 7 * 86_400_000;

/// A window's length by its label: "5h", "week" or "<model> week"; None for
/// any other (Codex's month), whose length is not known.
pub fn length(label: &str) -> Option<i64> {
    let l = label.trim().to_lowercase();
    match l.as_str() {
        "5h" => Some(FIVE_MS),
        "week" => Some(WEEK_MS),
        _ => l.ends_with(" week").then_some(WEEK_MS),
    }
}

/// What a projection at the reset calls for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// 90 to 100%
    Warning,
    /// past 100%
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    pub level: Option<Level>,
    /// how far past the whole window it lands, as a share of it: 0.25 for
    /// 125%; 0 for one that lasts
    pub over: f64,
    /// when it runs out, epoch ms: only before the reset and after `now`
    pub out: Option<i64>,
}

/// The pace of a window at `now`; None where its start cannot be told (no
/// known length, the reset passed or further off than the length). `at` is
/// when the figure was read, not now: an old figure must not invent pace.
/// No projection at the limit, under 10% used, or with under 5% of the
/// window gone (15 min of a 5h, 8.4 h of a week), so an early burst does
/// not turn a week red.
pub fn pace(
    label: &str,
    percent: f64,
    limited: bool,
    resets_at: i64,
    at: i64,
    now: i64,
) -> Option<Pace> {
    let len = length(label)?;
    let left = resets_at.saturating_sub(now);
    if left <= 0 || left > len {
        return None;
    }
    let mut p = Pace {
        level: None,
        over: 0.0,
        out: None,
    };
    let gone = at.saturating_sub(resets_at - len);
    // by the percent as it is shown: 99.6 reads 100%, which has run out
    let shown = percent.round_ties_even();
    if limited || !(10.0..100.0).contains(&shown) || gone < len / 20 {
        return Some(p);
    }
    let projected = percent * len as f64 / gone as f64;
    if projected > 100.0 {
        p.level = Some(Level::Critical);
        p.over = projected / 100.0 - 1.0;
        let out = at + (gone as f64 * (100.0 - percent) / percent).round() as i64;
        // one already past would be a figure the real state has moved on from
        p.out = Some(out).filter(|&o| o > now && o < resets_at);
    } else if projected >= 90.0 {
        p.level = Some(Level::Warning);
    }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_760_000_000_000;
    const H: i64 = 3_600_000;
    const MIN: i64 = 60_000;
    const DAY: i64 = 24 * H;

    fn five(percent: f64, resets_at: i64, at: i64) -> Option<Pace> {
        pace("5h", percent, false, resets_at, at, T)
    }

    fn out(p: Option<Pace>) -> Option<i64> {
        p.and_then(|p| p.out)
    }

    /// The cases of tests/sections/usage.ps1.
    #[test]
    fn says_what_powershell_says() {
        // 60% after 2 h, 3 h left: out at 1 h 20 min
        assert_eq!(out(five(60.0, T + 3 * H, T)), Some(T + 80 * MIN));
        // lasts past the reset
        assert_eq!(out(five(20.0, T + 3 * H, T)), None);
        // under 10%, under 15 min gone, limited, full, reset already, past
        assert_eq!(out(five(5.0, T + 3 * H, T)), None);
        assert_eq!(out(five(60.0, T + 290 * MIN, T)), None);
        assert_eq!(out(pace("5h", 60.0, true, T + 3 * H, T, T)), None);
        assert_eq!(out(five(100.0, T + 3 * H, T)), None);
        // by the percent as shown: 99.6 reads 100%, 9.6 reads 10%
        assert_eq!(out(five(99.6, T + 3 * H, T)), None);
        assert!(out(five(99.4, T + 3 * H, T)).is_some());
        assert!(
            five(9.6, T + FIVE_MS - 16 * MIN, T)
                .unwrap()
                .level
                .is_some()
        );
        assert_eq!(five(60.0, T - MIN, T - H), None);
        let past = five(60.0, T + 3 * H, T - H).unwrap();
        assert_eq!((past.level, past.out), (Some(Level::Critical), None));
        // a week, and a model's week, are 7 days
        let week = |label, percent| out(pace(label, percent, false, T + 3 * DAY, T, T));
        assert_eq!(week("week", 75.0), Some(T + 32 * H));
        assert_eq!(week("Opus week", 25.0), None);
    }

    /// Half the window gone: the projection is twice the percent.
    #[test]
    fn warns_at_90_and_is_critical_past_100() {
        let at = |percent| five(percent, T + FIVE_MS / 2, T).unwrap();
        assert_eq!(at(44.5).level, None);
        assert_eq!((at(45.0).level, at(45.0).out), (Some(Level::Warning), None));
        assert_eq!((at(50.0).level, at(50.0).out), (Some(Level::Warning), None));
        assert_eq!(at(50.5).level, Some(Level::Critical));
        assert!(at(50.5).out.is_some());
        assert_eq!((at(50.0).over, at(62.5).over), (0.0, 0.25));
    }

    #[test]
    fn the_floor_is_a_twentieth_of_the_window() {
        let level = |gone: i64| {
            pace("week", 40.0, false, T + WEEK_MS - gone, T, T)
                .unwrap()
                .level
        };
        assert_eq!(level(WEEK_MS / 20 - 1), None);
        assert_eq!(level(WEEK_MS / 20), Some(Level::Critical));
    }

    #[test]
    fn nothing_without_a_known_window() {
        assert_eq!(pace("month", 60.0, false, T + DAY, T, T), None);
        assert_eq!(five(60.0, T + FIVE_MS + 1, T), None);
        assert_eq!(five(60.0, T, T), None);
        // at the limit: known, with nothing to project
        let p = pace("5h", 100.0, true, T + H, T - H, T).unwrap();
        assert_eq!((p.level, p.out), (None, None));
    }
}
