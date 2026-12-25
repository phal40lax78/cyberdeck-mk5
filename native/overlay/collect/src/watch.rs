//! The watcher word: ports `$Ctx.Watcher` in [Invoke-ChatOverlayCycle](src/overlay-data.ps1),
//! [Test-ChatqWatcherAlive](src/alerts.ps1) asked again once 10 s have
//! passed since the last ask, and the header's `watcher` made from it.
//!
//! The 10 s are on the monotonic clock, where PowerShell's are on the wall
//! clock (`$now - $Ctx.WatcherAt`): a clock set back does not hold the word
//! for as long as it went back. A deliberate difference (SPEC 3.10).

use chatq_core::fsx::lock_held;
use std::path::Path;
use std::time::{Duration, Instant};

/// How long a word stands before the lock is asked again.
pub const EVERY: Duration = Duration::from_secs(10);

/// `$Ctx.Watcher` and `$Ctx.WatcherAt`: none asked yet at the start.
#[derive(Clone, Debug, Default)]
pub struct Word {
    pub alive: bool,
    pub at: Option<Instant>,
}

impl Word {
    /// The word at `now`: `probe` asked where none was asked yet or 10 s
    /// have passed, else the last answer.
    pub fn step(&mut self, now: Instant, probe: &dyn Fn() -> bool) -> bool {
        if self
            .at
            .is_none_or(|at| now.saturating_duration_since(at) >= EVERY)
        {
            self.alive = probe();
            self.at = Some(now);
        }
        self.alive
    }
}

/// Test-ChatqWatcherAlive: whether data/watcher.lock is held
/// ([chatq_core::fsx::lock_held]).
pub fn alive(lock: &Path) -> bool {
    lock_held(lock)
}

/// The header's `watcher`: `running`, else `stopped` with a job queued,
/// else `none`.
pub fn header(alive: bool, queued: i32) -> &'static str {
    if alive {
        "running"
    } else if queued > 0 {
        "stopped"
    } else {
        "none"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn the_lock_is_asked_at_the_start_then_once_each_10_s() {
        let asked = Cell::new(0);
        let answer = Cell::new(true);
        let probe = || {
            asked.set(asked.get() + 1);
            answer.get()
        };
        let t0 = Instant::now();
        let mut w = Word::default();
        assert!(w.step(t0, &probe));
        answer.set(false);
        assert!(w.step(t0 + Duration::from_millis(9_999), &probe));
        assert_eq!(asked.get(), 1);
        assert!(!w.step(t0 + EVERY, &probe));
        assert_eq!(asked.get(), 2);
    }

    #[test]
    fn the_header_word_is_running_stopped_or_none() {
        assert_eq!(header(true, 0), "running");
        assert_eq!(header(false, 2), "stopped");
        assert_eq!(header(false, 0), "none");
    }
}
