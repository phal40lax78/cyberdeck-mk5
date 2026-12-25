// What the console reads of the host (docs/console-slint-spec.md 4.1, 4.2):
// data/overlay.json, read again by its time about once a second with
// [snapshot::parse], the last good one held as [ui::Hold] holds it for the
// panel. The console never collects (D4): rows, header and ask come from here.
// Like the panel it does not quit on a stale snapshot; it says so and holds
// off the acts that go to the host.

use std::path::PathBuf;
use std::time::{Instant, SystemTime};

use serde_json::Value;

use crate::selflog;
use crate::snapshot;
use crate::ui::{self, Hold};

/// How the snapshot stands, for the status line and for the acts that go to
/// the host (`ask-leave`, `config`, `opened`, `continue`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// no overlay.json read yet: the host has not made its first pass
    Waiting,
    /// the newest `at` is this many seconds old, past [ui::STALE]
    Stale(u64),
    Fresh,
}

impl Standing {
    /// The words for the status line and their tone, None while all is well.
    pub fn say(&self) -> Option<(String, &'static str)> {
        match self {
            Standing::Waiting => Some(("waiting for the overlay's first pass".into(), "dim")),
            Standing::Stale(s) => Some((format!("the overlay has not updated for {s} s"), "warn")),
            Standing::Fresh => None,
        }
    }

    /// Whether acts that need the host are held off (4.2): a stale snapshot
    /// means the host has hung or gone, so what it would be told is lost.
    /// In-process writes still run.
    pub fn host_acts_held(&self) -> bool {
        matches!(self, Standing::Stale(_))
    }
}

/// `last_at`, the newest snapshot's `at` (epoch ms), against `now_ms`. Taken
/// from the wall clock, not from when the console first saw it: a snapshot
/// that is old when the console opens is stale at once, not 20 s later. One
/// from the future (a clock set back) is fresh.
pub fn standing(last_at: Option<i64>, now_ms: i64) -> Standing {
    let Some(at) = last_at else {
        return Standing::Waiting;
    };
    let age = now_ms.saturating_sub(at);
    if age > ui::STALE.as_millis() as i64 {
        Standing::Stale((age / 1000) as u64)
    } else {
        Standing::Fresh
    }
}

pub struct Feed {
    path: PathBuf,
    hold: Hold,
    /// the file's time and length at the last read that took
    stamp: Option<(SystemTime, u64)>,
    /// the last read that failed, for one log line a kind, not one a second
    failed: String,
}

impl Feed {
    pub fn new(data: &std::path::Path, now: Instant) -> Feed {
        Feed {
            path: data.join("overlay.json"),
            hold: Hold::new(now),
            stamp: None,
            failed: String::new(),
        }
    }

    /// The file read when it has a new time or length, or when `force` says
    /// the host just answered; true when it holds a snapshot not seen before.
    /// A file that is missing, half written or not a snapshot leaves the last
    /// good one held, and is read again next time.
    pub fn read(&mut self, force: bool, now: Instant) -> bool {
        let Ok(meta) = std::fs::metadata(&self.path) else {
            return false;
        };
        let stamp = (
            meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
            meta.len(),
        );
        if !force && self.stamp == Some(stamp) {
            return false;
        }
        let Ok(bytes) = std::fs::read(&self.path) else {
            return false;
        };
        let new = self.hold.take(Some(&bytes), now);
        if new {
            self.stamp = Some(stamp);
            self.failed.clear();
        } else {
            match snapshot::parse(&bytes) {
                // the same `at` again: nothing new, and read
                Ok(_) => self.stamp = Some(stamp),
                Err(e) => {
                    if self.failed != e {
                        selflog::line(&format!("console: overlay.json not taken: {e}"));
                        self.failed = e;
                    }
                }
            }
        }
        new
    }

    pub fn standing(&self, now_ms: i64) -> Standing {
        standing(self.hold.last.as_ref().map(|s| s.at), now_ms)
    }

    /// The rows of the snapshot held.
    pub fn rows(&self) -> usize {
        self.hold.last.as_ref().map_or(0, |s| s.rows.len())
    }

    /// The snapshot held as the JSON the host wrote, for what the typed
    /// [snapshot::Snapshot] leaves out: the config, `header.usage`, `counts`.
    pub fn raw(&self) -> Option<&Value> {
        self.hold.last.as_ref().map(|s| &*s.v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_snapshot_waits_old_is_stale_by_the_wall_clock_and_new_is_fresh() {
        let now = 1_800_000_000_000;
        assert_eq!(standing(None, now), Standing::Waiting);
        assert_eq!(standing(Some(now - 20_000), now), Standing::Fresh);
        assert_eq!(standing(Some(now - 20_001), now), Standing::Stale(20));
        assert_eq!(standing(Some(now - 61_500), now), Standing::Stale(61));
        assert_eq!(standing(Some(now + 5_000), now), Standing::Fresh);
    }

    #[test]
    fn what_each_standing_says_and_which_hold_the_hosts_acts() {
        assert_eq!(
            Standing::Waiting.say().unwrap().0,
            "waiting for the overlay's first pass"
        );
        let (t, tone) = Standing::Stale(34).say().unwrap();
        assert_eq!(
            (t.as_str(), tone),
            ("the overlay has not updated for 34 s", "warn")
        );
        assert!(Standing::Fresh.say().is_none());
        assert!(Standing::Stale(1).host_acts_held());
        assert!(!Standing::Waiting.host_acts_held());
        assert!(!Standing::Fresh.host_acts_held());
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("console-test")
            .join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn snap(at: i64, rows: usize) -> String {
        let rows: Vec<String> = (0..rows)
            .map(|i| format!(r#"{{"key":"s:{i}","title":"t{i}"}}"#))
            .collect();
        format!(
            r#"{{"schema":1,"at":{at},"header":{{}},"rows":[{}],"events":[]}}"#,
            rows.join(",")
        )
    }

    /// Missing: nothing, and still waiting. A good file: taken. The same file:
    /// not read again. A damaged one: the last good held, said once. A new
    /// one: taken; `force` reads the same file at once.
    #[test]
    fn the_file_is_read_by_its_stamp_and_the_last_good_one_held() {
        let d = dir("feed");
        let t = Instant::now();
        let mut f = Feed::new(&d, t);
        assert!(!f.read(false, t));
        assert_eq!(f.standing(10), Standing::Waiting);
        std::fs::write(d.join("overlay.json"), snap(1_000, 3)).unwrap();
        assert!(f.read(false, t));
        assert_eq!((f.rows(), f.standing(1_500)), (3, Standing::Fresh));
        assert_eq!(f.raw().unwrap()["at"], 1_000, "the JSON as written");
        assert!(!f.read(false, t), "unchanged: not read again");
        assert!(!f.read(true, t), "forced, but the same `at`");
        std::fs::write(d.join("overlay.json"), "{\"schema\":1,").unwrap();
        assert!(!f.read(false, t));
        assert_eq!(f.rows(), 3, "the last good one stays");
        std::fs::write(d.join("overlay.json"), snap(2_000, 5)).unwrap();
        assert!(f.read(false, t));
        assert_eq!(f.rows(), 5);
        assert_eq!(f.standing(30_000), Standing::Stale(28));
    }
}
