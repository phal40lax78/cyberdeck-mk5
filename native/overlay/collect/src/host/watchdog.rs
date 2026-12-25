//! The host's watchdog: a thread of its own that ends the process when the
//! pass loop has not come round for [LIMIT] - a pass stuck on a file or a
//! lock, which no `catch_unwind` sees. The loop beats once a turn, a pass
//! that panicked too; the watchdog looks once a second.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// No pass for this long and the host goes ([super::run]'s watchdog: the
/// relaunch, then the exit, a start that counts as unclean).
pub const LIMIT: Duration = Duration::from_secs(60);
/// How often the watchdog looks.
const LOOK: Duration = Duration::from_secs(1);

/// The loop's last turn, as ms since the watchdog began: shared with it.
#[derive(Debug)]
pub struct Beat {
    base: Instant,
    last: AtomicU64,
}

impl Beat {
    pub fn new() -> Arc<Beat> {
        Arc::new(Beat {
            base: Instant::now(),
            last: AtomicU64::new(0),
        })
    }

    /// The loop came round.
    pub fn beat(&self) {
        self.last
            .store(self.base.elapsed().as_millis() as u64, Ordering::Relaxed);
    }

    /// How long since the last turn.
    pub fn since(&self) -> Duration {
        let last = Duration::from_millis(self.last.load(Ordering::Relaxed));
        self.base.elapsed().saturating_sub(last)
    }
}

/// Starts the watchdog: once no turn has come in `limit`, `stale` runs, and
/// the watchdog ends. `stale` ends the process in the host; a test's only
/// says so.
pub fn spawn(beat: Arc<Beat>, limit: Duration, stale: impl FnOnce(Duration) + Send + 'static) {
    std::thread::spawn(move || {
        let look = LOOK.min(limit);
        loop {
            std::thread::sleep(look);
            let since = beat.since();
            if since >= limit {
                stale(since);
                return;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn a_loop_that_beats_is_left_and_one_that_stops_is_ended() {
        let beat = Beat::new();
        let (tx, rx) = mpsc::channel();
        spawn(beat.clone(), Duration::from_millis(300), move |since| {
            let _ = tx.send(since);
        });
        // beating: nothing in four times the limit
        let until = Instant::now() + Duration::from_millis(1200);
        while Instant::now() < until {
            beat.beat();
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(rx.try_recv().is_err());
        // stopped: said once the limit is past
        let since = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(since >= Duration::from_millis(300), "{since:?}");
    }

    #[test]
    fn the_time_since_is_from_the_last_beat() {
        let beat = Beat::new();
        std::thread::sleep(Duration::from_millis(120));
        assert!(beat.since() >= Duration::from_millis(100));
        beat.beat();
        assert!(beat.since() < Duration::from_millis(100));
    }
}
