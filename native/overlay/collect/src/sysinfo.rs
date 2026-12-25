//! The Rust host's own `header.sys`: physical memory in use and the data
//! folder's drive, for the character's machine report. PowerShell writes no
//! such field, so the shadow diff masks it whole ([crate::diff::MASKS]).
//!
//! Windows is read 10 s apart at most, as [crate::memory::update_memory]
//! reads the commit figures. A new read replaces the figures shown only
//! when one moves past its slack, so the field stays byte-equal between
//! real changes and the overlay's redraw does not wake on each read.

use crate::diff::SLACK_GB;
use crate::memory::{GB, round1, within};
use crate::types::SysRead;
use chrono::{NaiveDateTime, TimeDelta};
use serde_json::{Value, json};
use std::path::Path;

/// How far `memPct` may move before the figures shown are replaced.
pub const SLACK_PCT: u32 = 2;

/// The data folder's drive, in GB as [round1] gives them.
#[derive(Clone, Debug, PartialEq)]
pub struct Disk {
    /// `D:`, or the path's root as text where it has no drive letter
    pub drive: String,
    pub free: f64,
    pub total: f64,
}

/// The header's `sys`.
#[derive(Clone, Debug, PartialEq)]
pub struct Sys {
    /// `memPct`: `dwMemoryLoad`
    pub mem_pct: u32,
    /// `memFreeGB`
    pub mem_free: f64,
    /// `memTotalGB`
    pub mem_total: f64,
    /// the three `disk*` fields, null together where the disk was not read
    pub disk: Option<Disk>,
}

/// The first two characters of `dir` when they are a drive letter and a
/// colon, else its root as text.
pub(crate) fn drive_of(dir: &Path) -> String {
    let s = dir.to_string_lossy();
    match s.as_bytes() {
        [d, b':', ..] if d.is_ascii_alphabetic() => s[..2].to_string(),
        _ => dir
            .ancestors()
            .last()
            .map(|r| r.to_string_lossy().into_owned())
            .unwrap_or_default(),
    }
}

impl Sys {
    /// A read of the machine, the disk named for `dir`.
    pub fn from_read(r: &SysRead, dir: &Path) -> Sys {
        Sys {
            mem_pct: r.pct,
            mem_free: round1(r.avail / GB),
            mem_total: round1(r.total / GB),
            disk: r.disk.map(|(free, total)| Disk {
                drive: drive_of(dir),
                free: round1(free / GB),
                total: round1(total / GB),
            }),
        }
    }

    /// The header's `sys`, keys in its order.
    pub fn to_json(&self) -> Value {
        let d = self.disk.as_ref();
        json!({
            "memPct": self.mem_pct,
            "memFreeGB": self.mem_free,
            "memTotalGB": self.mem_total,
            "diskDrive": d.map(|d| d.drive.as_str()),
            "diskFreeGB": d.map(|d| d.free),
            "diskTotalGB": d.map(|d| d.total),
        })
    }
}

/// `$Ctx`-style state: when Windows was last read, and the figures shown.
#[derive(Clone, Debug, Default)]
pub struct SysState {
    /// the last read, by the pass's wall clock
    pub at: Option<NaiveDateTime>,
    pub shown: Option<Sys>,
}

/// Whether a GB figure moved past [SLACK_GB]; the difference is rounded
/// first, so 11.8 to 12.1 is the slack and not past it.
fn gb_moved(a: f64, b: f64) -> bool {
    round1((a - b).abs()) > SLACK_GB
}

/// `new`, or `shown` where no field moved past its slack. One field past it
/// replaces the whole of `shown`.
pub fn settle(shown: Option<Sys>, new: Sys) -> Sys {
    let Some(old) = shown else { return new };
    let disk_moved = match (&old.disk, &new.disk) {
        (None, None) => false,
        (Some(a), Some(b)) => {
            a.drive != b.drive || gb_moved(a.free, b.free) || gb_moved(a.total, b.total)
        }
        _ => true,
    };
    if old.mem_pct.abs_diff(new.mem_pct) > SLACK_PCT
        || gb_moved(old.mem_free, new.mem_free)
        || gb_moved(old.mem_total, new.mem_total)
        || disk_moved
    {
        new
    } else {
        old
    }
}

/// The header's `sys` at `now`: Windows read through `read` 10 s apart at
/// most, `dir` being the data folder, whose drive is the one named. Null
/// where memory cannot be read.
pub fn update_sys(
    st: &mut SysState,
    now: NaiveDateTime,
    dir: &Path,
    read: &dyn Fn(&Path) -> Option<SysRead>,
) -> Value {
    if !within(st.at, now, TimeDelta::seconds(10)) {
        st.at = Some(now);
        st.shown = read(dir).map(|r| settle(st.shown.take(), Sys::from_read(&r, dir)));
    }
    st.shown.as_ref().map_or(Value::Null, Sys::to_json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::path::PathBuf;

    fn read(pct: u32, avail_gb: f64) -> SysRead {
        SysRead {
            pct,
            avail: avail_gb * GB,
            total: 32.0 * GB,
            disk: Some((400.0 * GB, 900.0 * GB)),
        }
    }

    fn sys(pct: u32, free: f64) -> Sys {
        Sys::from_read(&read(pct, free), Path::new(r"D:\x\data"))
    }

    #[test]
    fn a_read_inside_the_slack_keeps_the_shown_figures() {
        let shown = sys(63, 11.8);
        let kept = settle(Some(shown.clone()), sys(64, 11.9));
        assert_eq!((kept.mem_pct, kept.mem_free), (63, 11.8));
        assert_eq!(kept, shown);
        // two percent and 0.3 GB are the slack, not past it
        assert_eq!(settle(Some(shown.clone()), sys(65, 12.1)), shown);
        // past it, in one field: the whole is replaced
        let moved = settle(Some(shown.clone()), sys(66, 11.9));
        assert_eq!((moved.mem_pct, moved.mem_free), (66, 11.9));
        let moved = settle(Some(shown.clone()), sys(63, 12.2));
        assert_eq!((moved.mem_pct, moved.mem_free), (63, 12.2));
        let mut other = sys(63, 11.8);
        other.disk.as_mut().unwrap().free = 411.0;
        assert_eq!(settle(Some(shown.clone()), other.clone()), other);
        assert_eq!(settle(None, other.clone()), other);
    }

    #[test]
    fn reads_come_ten_seconds_apart() {
        let n = Cell::new(0);
        let seam = |_: &Path| {
            n.set(n.get() + 1);
            Some(read(63, 11.8))
        };
        let t0 = NaiveDateTime::default();
        let mut st = SysState::default();
        let dir = Path::new(r"D:\x\data");
        let first = update_sys(&mut st, t0, dir, &seam);
        for s in [4, 11] {
            update_sys(&mut st, t0 + TimeDelta::seconds(s), dir, &seam);
        }
        assert_eq!(n.get(), 2);
        // between reads the figures shown are written again
        let again = update_sys(&mut st, t0 + TimeDelta::seconds(12), dir, &seam);
        assert_eq!(again, first);
        assert_eq!(n.get(), 2);
    }

    #[test]
    fn no_disk_writes_nulls_and_no_memory_writes_null() {
        let dir = Path::new(r"D:\x\data");
        let t0 = NaiveDateTime::default();
        let mut st = SysState::default();
        let no_disk = |_: &Path| {
            Some(SysRead {
                disk: None,
                ..read(63, 11.8)
            })
        };
        assert_eq!(
            update_sys(&mut st, t0, dir, &no_disk),
            json!({ "memPct": 63, "memFreeGB": 11.8, "memTotalGB": 32.0,
                    "diskDrive": null, "diskFreeGB": null, "diskTotalGB": null })
        );
        let none = |_: &Path| None;
        let later = t0 + TimeDelta::seconds(10);
        assert_eq!(update_sys(&mut st, later, dir, &none), Value::Null);
        assert!(st.shown.is_none());
    }

    #[test]
    fn the_drive_is_the_letter_and_colon_or_the_root() {
        assert_eq!(drive_of(Path::new(r"D:\Workspace\x\data")), "D:");
        assert_eq!(drive_of(Path::new("c:/data")), "c:");
        assert_eq!(drive_of(&PathBuf::from("/srv/data")), "/");
        assert_eq!(drive_of(Path::new("data")), "");
    }
}
