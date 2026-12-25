//! Windows' memory running short: ports [Update-ChatOverlayMemory](src/overlay-data.ps1),
//! [Get-ChatOverlayProcessSums](src/overlay-data.ps1), the reduce of
//! [Get-ChatMemorySums](src/overlay-data.ps1) and [Get-ChatMemoryTop](src/overlay-data.ps1).
//! The walk and the commit figures are [crate::sys::mem]'s; the leak look
//! that shares the walk is [crate::leaks]. Vector:
//! native/vectors/overlay-memory.json (kinds `memory` and `reduce`).
//!
//! Every gate subtracts `pass.wall`s, as PowerShell subtracts local
//! `[datetime]`s: across a DST change the ages are an hour off.

use crate::notes::memory_text;
use crate::types::CiMap;
use crate::words::text;
use chrono::{NaiveDateTime, TimeDelta};
use serde_json::{Value, json};

/// `1GB`
pub const GB: f64 = 1_073_741_824.0;

/// One process of the walk, as `[System.Diagnostics.Process]` gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct ProcBytes {
    /// `Id`
    pub pid: i32,
    /// `ProcessName`
    pub name: String,
    /// `PrivateMemorySize64`
    pub bytes: f64,
}

/// One program of [Sums]: `@{ Bytes; Procs = @{ <pid> = bytes } }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProcSum {
    /// `Bytes`: every process's, summed
    pub bytes: f64,
    /// `Procs`, in the order first seen
    pub procs: Vec<(i32, f64)>,
}

/// Get-ChatMemorySums' answer: by name, case-blind, the first spelling kept.
pub type Sums = CiMap<ProcSum>;

/// The walk, as the seam stands for it: None off Windows.
pub type Walk<'a> = &'a dyn Fn() -> Result<Option<Vec<ProcBytes>>, String>;

/// The commit figures, `(Limit, Free)`: None where Windows would not say.
pub type Commit<'a> = &'a dyn Fn() -> Option<(f64, f64)>;

/// Get-ChatMemorySums' loop: each process's bytes added to its name's, and
/// kept by its pid, a pid seen twice holding the last.
pub fn reduce(procs: &[ProcBytes]) -> Sums {
    let mut sum = Sums::new();
    for p in procs {
        if sum.get(&p.name).is_none() {
            sum.insert(p.name.clone(), ProcSum::default());
        }
        let s = sum.get_mut(&p.name).expect("just added");
        s.bytes += p.bytes;
        match s.procs.iter_mut().find(|(pid, _)| *pid == p.pid) {
            Some(x) => x.1 = p.bytes,
            None => s.procs.push((p.pid, p.bytes)),
        }
    }
    sum
}

/// `$at -is [datetime] -and $at -le $Now -and ($Now - $at) -lt $span`
pub(crate) fn within(at: Option<NaiveDateTime>, now: NaiveDateTime, span: TimeDelta) -> bool {
    at.is_some_and(|a| a <= now && now - a < span)
}

/// `[Math]::Round($x, 1)`: times ten, half to even, back; as is from 1e16.
pub fn round1(x: f64) -> f64 {
    if x.abs() < 1e16 {
        (x * 10.0).round_ties_even() / 10.0
    } else {
        x
    }
}

/// `$Ctx.SumsAt` and `$Ctx.Sums`.
#[derive(Clone, Debug, Default)]
pub struct SumsState {
    /// `SumsAt`: when the listing was taken
    pub at: Option<NaiveDateTime>,
    /// `Sums`
    pub sums: Option<Sums>,
}

/// Get-ChatOverlayProcessSums: the walk at most once a minute. The listing
/// is emptied before it, so a walk that fails leaves none under this
/// minute's time; its error is the caller's.
pub fn process_sums<'a>(
    st: &'a mut SumsState,
    now: NaiveDateTime,
    walk: Walk,
) -> Result<Option<&'a Sums>, String> {
    if !within(st.at, now, TimeDelta::seconds(60)) {
        st.at = Some(now);
        st.sums = None;
        st.sums = walk()?.map(|p| reduce(&p));
    }
    Ok(st.sums.as_ref())
}

/// Get-ChatMemoryTop: the `count` programs holding the most, the most
/// first (a tie in the listing's order), as `"Code 9.8 GB"`.
pub fn top(sums: &Sums, count: usize) -> Vec<String> {
    let mut v: Vec<(&str, f64)> = sums.iter().map(|(k, s)| (k, s.bytes)).collect();
    v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    v.into_iter()
        .take(count)
        .map(|(k, b)| format!("{k} {} GB", text(Some(&json!(round1(b / GB))))))
        .collect()
}

/// Update-ChatOverlayMemory's answer while memory is low.
#[derive(Clone, Debug, PartialEq)]
pub struct MemLow {
    /// `percent`: of the commit limit in use
    pub percent: i32,
    /// `freeGB`
    pub free_gb: f64,
    /// `top`
    pub top: Vec<String>,
}

impl MemLow {
    /// The header's `memory`, keys in its order.
    pub fn to_json(&self) -> Value {
        json!({ "percent": self.percent, "freeGB": self.free_gb, "top": self.top })
    }
}

/// `$Ctx.MemLow`, `MemAt`, `MemTopAt`, `MemSaid`, `MemToldAt`, `MemNews`.
#[derive(Clone, Debug, Default)]
pub struct MemState {
    /// `MemLow`
    pub low: Option<MemLow>,
    /// `MemAt`: the last look
    pub at: Option<NaiveDateTime>,
    /// `MemTopAt`: when the top programs were last named
    pub top_at: Option<NaiveDateTime>,
    /// `MemSaid`: going low was said, and going back not yet
    pub said: bool,
    /// `MemToldAt`: the host's tray last told
    pub told_at: Option<NaiveDateTime>,
    /// `MemNews`: for the host's tray to take
    pub news: Option<MemLow>,
    /// `MemPct`: the last look's percent, low or not
    pub pct: Option<i32>,
}

/// The percent above which `header.memoryPct` is written (and the panel
/// shows its status box), whatever `memoryWarn` is.
pub const BOX_FROM: i32 = 85;

/// The header's `memoryPct`: the last look's percent above [BOX_FROM], or
/// at any level while a leak is active (the box then shows for the leak and
/// its ring needs the figure). Measured when `memoryWarn` is 0 too.
pub fn header_pct(pct: Option<i32>, leaks_active: bool) -> Option<i32> {
    pct.filter(|&p| leaks_active || p > BOX_FROM)
}

/// `[int][Math]::Floor(100 * ($Limit - $Free) / $Limit)`, in that order; an
/// error, PowerShell's, past an Int32.
fn floor_pct(limit: f64, free: f64) -> Result<i32, String> {
    let x = (100.0 * (limit - free) / limit).floor();
    if x >= i32::MIN as f64 && x <= i32::MAX as f64 {
        Ok(x as i32)
    } else {
        Err(format!(
            "Cannot convert value \"{}\" to type \"System.Int32\". Error: \"Value was either too large or too small for an Int32.\"",
            text(Some(&json!(x)))
        ))
    }
}

/// Update-ChatOverlayMemory at `now`, `warn` being `[int]` of config
/// overlay.memoryWarn: the figures `commit` gives looked at 10 s apart at
/// most, low from `warn` percent until under `warn - 3`, the top programs
/// named a minute apart from the listing `sums` shares with the leak look.
/// `act` (a pass not -Peek) says going low once, with news for the tray
/// that is not told again within 15 minutes, and going back; what it says
/// goes to `said`. An error is what PowerShell threw, MemLow untouched.
#[allow(clippy::too_many_arguments)]
pub fn update_memory(
    st: &mut MemState,
    sums: &mut SumsState,
    now: NaiveDateTime,
    warn: i32,
    act: bool,
    commit: Commit,
    walk: Walk,
    said: &mut Vec<String>,
) -> Result<Option<MemLow>, String> {
    if within(st.at, now, TimeDelta::seconds(10)) {
        return Ok(st.low.clone());
    }
    st.at = Some(now);
    let Some((limit, free)) = commit().filter(|&(l, _)| l > 0.0 || l.is_nan()) else {
        st.low = None;
        st.pct = None;
        return Ok(None);
    };
    let pct = floor_pct(limit, free)?;
    st.pct = Some(pct);
    // memoryWarn 0 is never low: only the percent (the status box's) is read
    if warn <= 0 {
        st.low = None;
        return Ok(None);
    }
    let was = st.low.take();
    if pct < if was.is_some() { warn - 3 } else { warn } {
        if act && st.said {
            st.said = false;
            said.push(format!("memory: back to {pct}% used"));
        }
        return Ok(None);
    }
    let top = match was {
        Some(w) if within(st.top_at, now, TimeDelta::seconds(60)) => w.top,
        _ => {
            st.top_at = Some(now);
            match process_sums(sums, now, walk) {
                Ok(Some(s)) => top(s, 3),
                _ => Vec::new(),
            }
        }
    };
    let low = MemLow {
        percent: pct,
        free_gb: round1(free / GB),
        top,
    };
    if act && !st.said {
        st.said = true;
        said.push(memory_text(&low.to_json()));
        if !within(st.told_at, now, TimeDelta::minutes(15)) {
            st.news = Some(low.clone());
            st.told_at = Some(now);
        }
    }
    st.low = Some(low.clone());
    Ok(Some(low))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: i32, name: &str, bytes: f64) -> ProcBytes {
        ProcBytes {
            pid,
            name: name.into(),
            bytes,
        }
    }

    #[test]
    fn header_pct_is_above_85_or_while_a_leak_is_active() {
        assert_eq!(header_pct(Some(85), false), None);
        assert_eq!(header_pct(Some(86), false), Some(86));
        assert_eq!(header_pct(Some(60), true), Some(60));
        assert_eq!(header_pct(None, true), None);
    }

    #[test]
    fn round1_is_dotnets() {
        assert_eq!(round1(0.25), 0.2);
        assert_eq!(round1(0.75), 0.8);
        assert_eq!(round1(-0.25), -0.2);
        assert_eq!(round1(1e17 + 0.5), 1e17 + 0.5);
    }

    #[test]
    fn a_tie_keeps_the_listings_order_and_three_are_named() {
        let s = reduce(&[
            p(1, "b", GB),
            p(2, "a", GB),
            p(3, "c", 5.0 * GB),
            p(4, "d", 0.5 * GB),
        ]);
        assert_eq!(top(&s, 3), ["c 5 GB", "b 1 GB", "a 1 GB"]);
    }

    /// `pct` is the last look's percent, low or not, for the panel's status
    /// box; low (the note, the tray) stays at memoryWarn.
    #[test]
    fn the_percent_is_kept_below_memory_warn_without_going_low() {
        let walk = || -> Result<Option<Vec<ProcBytes>>, String> { Ok(None) };
        let t0 = NaiveDateTime::default();
        let look = |used: f64, at: i64, st: &mut MemState| {
            let commit = move || -> Option<(f64, f64)> { Some((100.0, 100.0 - used)) };
            let mut sums = SumsState::default();
            let mut said = Vec::new();
            let r = update_memory(
                st,
                &mut sums,
                t0 + TimeDelta::seconds(at),
                95,
                true,
                &commit,
                &walk,
                &mut said,
            )
            .unwrap();
            (r, said)
        };
        let mut st = MemState::default();
        let (low, said) = look(92.0, 0, &mut st);
        assert!(
            low.is_none() && said.is_empty() && st.news.is_none(),
            "92 is not low at 95"
        );
        assert_eq!(st.pct, Some(92));
        let (low, _) = look(96.0, 20, &mut st);
        assert_eq!((low.map(|l| l.percent), st.pct), (Some(96), Some(96)));
        let (low, _) = look(40.0, 40, &mut st);
        assert_eq!((low, st.pct), (None, Some(40)));
        // memoryWarn 0 is never low (no note, no tray, no top listing), but
        // the percent is still read for the status box
        let mut off = MemState::default();
        let mut sums = SumsState::default();
        let commit = || -> Option<(f64, f64)> { Some((100.0, 1.0)) };
        let walked = std::cell::Cell::new(0);
        let counting = || -> Result<Option<Vec<ProcBytes>>, String> {
            walked.set(walked.get() + 1);
            Ok(Some(vec![p(1, "a", GB)]))
        };
        let mut said = Vec::new();
        let r = update_memory(
            &mut off, &mut sums, t0, 0, true, &commit, &counting, &mut said,
        )
        .unwrap();
        assert!(r.is_none() && off.low.is_none() && off.news.is_none() && said.is_empty());
        assert_eq!((off.pct, walked.get()), (Some(99), 0));
    }

    #[test]
    fn the_listing_is_walked_once_a_minute_and_gone_after_a_failure() {
        let mut st = SumsState::default();
        let t0 = NaiveDateTime::default();
        let n = std::cell::Cell::new(0);
        let ok = || -> Result<Option<Vec<ProcBytes>>, String> {
            n.set(n.get() + 1);
            Ok(Some(vec![p(1, "a", 1.0)]))
        };
        assert!(process_sums(&mut st, t0, &ok).unwrap().is_some());
        assert!(process_sums(&mut st, t0 + TimeDelta::seconds(59), &ok).is_ok());
        assert_eq!(n.get(), 1);
        let bad = || -> Result<Option<Vec<ProcBytes>>, String> { Err("broke".into()) };
        let t1 = t0 + TimeDelta::seconds(60);
        assert_eq!(process_sums(&mut st, t1, &bad).unwrap_err(), "broke");
        assert_eq!(st.at, Some(t1));
        assert!(process_sums(&mut st, t1, &ok).unwrap().is_none());
        assert_eq!(n.get(), 1);
    }

    #[test]
    fn the_leak_look_and_the_top_programs_share_one_walk_a_minute() {
        let mut sums = SumsState::default();
        let mut mem = MemState::default();
        let mut leaks = crate::leaks::LeakState::default();
        let n = std::cell::Cell::new(0);
        let walk = || -> Result<Option<Vec<ProcBytes>>, String> {
            n.set(n.get() + 1);
            Ok(Some(vec![p(1, "a", GB)]))
        };
        let commit = || -> Option<(f64, f64)> { Some((10.0 * GB, 0.5 * GB)) };
        let t0 = NaiveDateTime::default();
        let mut said = Vec::new();
        for s in (0..120).step_by(2) {
            let now = t0 + TimeDelta::seconds(s);
            crate::leaks::update_leaks(&mut leaks, &mut sums, now, 2.0, true, &walk, &mut said)
                .unwrap();
            update_memory(
                &mut mem, &mut sums, now, 90, true, &commit, &walk, &mut said,
            )
            .unwrap();
        }
        assert_eq!(n.get(), 2);
        assert_eq!(mem.low.unwrap().top, ["a 1 GB"]);
        assert_eq!(leaks.sample_times().count(), 2);
    }
}
