// The UI thread's time, as the panel's log keeps it (selflog.rs): every
// call into the panel's state (app::with_app) timed by where it was made.
// A call of SLOW_MS or more is a line of its own, at once; once a minute a
// line gives the callers that took the most, each with its calls, its
// slowest and its longest wait between two calls close together (an
// animation's ticks: a late one is a dropped frame). The HUD's redraws
// once took 291 ms each on the bent quest list's golden scene, about 2 ms
// since visor::WarpCache; this is how a stall shows in a user's log rather
// than only on their screen. Pure but for `record`.
//
// A slow line also says the thread's own CPU time over the call (`cpu`):
// near the wall time, the call was our work (the bent HUD's frames on a
// row's finish took 70 to 90 ms on a busy PC, 5 ms at rest); far under it,
// the thread waited - for the scheduler, or for a file write - and the PC
// is to blame, or the wait's own call. The CPU clock ticks every 15.6 ms,
// so its figure is read only on a line this long.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::Location;
use std::time::{Duration, Instant};

#[cfg(windows)]
use windows::Win32::Foundation::FILETIME;
#[cfg(windows)]
use windows::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};

/// A call this long is logged at once: three frames gone.
pub const SLOW_MS: f64 = 50.0;
/// At most this many slow lines a minute, the rest only counted.
const SLOW_CAP: u32 = 20;
/// Two calls closer than this are one run of ticks, their gap a wait.
const RUN: Duration = Duration::from_millis(500);
/// How often the summary is written.
const EVERY: Duration = Duration::from_secs(60);
/// Callers in the summary, the most time first.
const TOP: usize = 5;

#[derive(Default)]
struct Caller {
    calls: u32,
    total_ms: f64,
    max_ms: f64,
    max_gap_ms: f64,
    last_end: Option<Instant>,
}

pub struct Stats {
    since: Instant,
    by: BTreeMap<String, Caller>,
    slow: u32,
}

impl Stats {
    pub fn new(now: Instant) -> Stats {
        Stats {
            since: now,
            by: BTreeMap::new(),
            slow: 0,
        }
    }

    /// One call from `at`, run from `start` to `end` and taking `cpu` of the
    /// thread's own time: the lines to log.
    pub fn record(&mut self, at: &str, start: Instant, end: Instant, cpu: Duration) -> Vec<String> {
        let mut out = Vec::new();
        let ms = ms(end - start);
        let c = self.by.entry(at.to_string()).or_default();
        c.calls += 1;
        c.total_ms += ms;
        c.max_ms = c.max_ms.max(ms);
        if let Some(last) = c.last_end {
            let gap = start.saturating_duration_since(last);
            if gap < RUN {
                c.max_gap_ms = c.max_gap_ms.max(self::ms(gap));
            }
        }
        c.last_end = Some(end);
        if ms >= SLOW_MS {
            self.slow += 1;
            if self.slow <= SLOW_CAP {
                out.push(format!(
                    "ui slow: {at} {ms:.0} ms (cpu {:.0})",
                    self::ms(cpu)
                ));
            }
        }
        if end.saturating_duration_since(self.since) >= EVERY {
            out.push(self.summary(end));
        }
        out
    }

    /// The minute's line, and the counts begun again.
    fn summary(&mut self, now: Instant) -> String {
        let secs = now.saturating_duration_since(self.since).as_secs_f64();
        let busy: f64 = self.by.values().map(|c| c.total_ms).sum();
        let mut top: Vec<_> = self.by.iter().collect();
        top.sort_by(|a, b| b.1.total_ms.total_cmp(&a.1.total_ms));
        let parts: Vec<String> = top
            .iter()
            .take(TOP)
            .map(|(at, c)| {
                format!(
                    "{at} n{} sum {:.0} max {:.1} gap {:.0}",
                    c.calls, c.total_ms, c.max_ms, c.max_gap_ms
                )
            })
            .collect();
        let line = format!(
            "ui {secs:.0}s: busy {busy:.0} ms ({:.1}%), slow {}; {}",
            busy / (secs * 10.0).max(1.0),
            self.slow,
            parts.join("; ")
        );
        self.since = now;
        self.by.clear();
        self.slow = 0;
        line
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

thread_local! {
    static STATS: RefCell<Option<Stats>> = const { RefCell::new(None) };
}

/// This thread's CPU time so far (kernel and user), 15.6 ms apart at best.
#[cfg(windows)]
pub fn cpu_now() -> Duration {
    let (mut c, mut e, mut k, mut u) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: the four are ours; the pseudo handle needs no closing.
    if unsafe { GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u) }.is_err() {
        return Duration::ZERO;
    }
    let ticks = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    // 100 ns units
    Duration::from_nanos((ticks(k) + ticks(u)) * 100)
}

/// This thread's CPU time so far, off Windows: the POSIX thread clock.
#[cfg(not(windows))]
pub fn cpu_now() -> Duration {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: t is ours and outlives the call.
    if unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) } != 0 {
        return Duration::ZERO;
    }
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

/// The call from `at`, run from `start` (when this thread had used `cpu0`)
/// until now, kept and logged.
pub fn record(at: &Location<'static>, start: Instant, cpu0: Duration) {
    let end = Instant::now();
    let cpu = cpu_now().saturating_sub(cpu0);
    let name = format!("{}:{}", short(at.file()), at.line());
    let lines = STATS.with(|s| {
        s.borrow_mut()
            .get_or_insert_with(|| Stats::new(start))
            .record(&name, start, end, cpu)
    });
    for l in lines {
        crate::selflog::line(&l);
    }
}

/// `src\app\stage.rs` as `app/stage.rs`.
fn short(file: &str) -> String {
    let f = file.replace('\\', "/");
    f.strip_prefix("src/").unwrap_or(&f).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
    }

    const NO_CPU: Duration = Duration::ZERO;

    /// A slow call is its own line; a fast one is only counted.
    #[test]
    fn a_slow_call_is_logged_at_once() {
        let t0 = Instant::now();
        let mut s = Stats::new(t0);
        assert!(s.record("a.rs:1", at(t0, 0), at(t0, 5), NO_CPU).is_empty());
        let out = s.record("a.rs:1", at(t0, 10), at(t0, 300), NO_CPU);
        assert_eq!(out, ["ui slow: a.rs:1 290 ms (cpu 0)"]);
    }

    /// The line says the thread's own time too: a call that ran the whole
    /// while (our work) and one that waited (the PC's) read differently.
    #[test]
    fn a_slow_line_gives_the_threads_own_time() {
        let t0 = Instant::now();
        let mut s = Stats::new(t0);
        let ran = s.record("a.rs:1", at(t0, 0), at(t0, 95), Duration::from_millis(94));
        let waited = s.record(
            "b.rs:2",
            at(t0, 200),
            at(t0, 295),
            Duration::from_millis(16),
        );
        assert_eq!(ran, ["ui slow: a.rs:1 95 ms (cpu 94)"]);
        assert_eq!(waited, ["ui slow: b.rs:2 95 ms (cpu 16)"]);
    }

    /// The thread's CPU clock moves with its work and only with it.
    #[test]
    fn the_cpu_clock_counts_work_not_waiting() {
        let a = cpu_now();
        std::thread::sleep(Duration::from_millis(100));
        // its clock ticks every 15.6 ms: a sleep is at most one tick
        let slept = cpu_now() - a;
        assert!(slept < Duration::from_millis(32), "{slept:?}");
        // a spin moves it past two ticks, however busy the PC (it only
        // takes the longer): bounded, so a clock that never moves fails
        let b = cpu_now();
        let t = Instant::now();
        let mut x = 0u64;
        while cpu_now() - b < Duration::from_millis(32) && t.elapsed() < Duration::from_secs(20) {
            x = std::hint::black_box(x.wrapping_add(1));
        }
        assert!(cpu_now() - b >= Duration::from_millis(32), "{x}");
    }

    /// The minute's line: the callers by time taken, each one's slowest
    /// and longest wait within a run of ticks; a wait past RUN is not one.
    #[test]
    fn the_minute_gives_the_callers_by_time() {
        let t0 = Instant::now();
        let mut s = Stats::new(t0);
        s.record("tick.rs:9", at(t0, 0), at(t0, 2), NO_CPU);
        s.record("tick.rs:9", at(t0, 18), at(t0, 20), NO_CPU);
        s.record("tick.rs:9", at(t0, 60), at(t0, 62), NO_CPU);
        s.record("once.rs:3", at(t0, 1000), at(t0, 1010), NO_CPU);
        s.record("once.rs:3", at(t0, 5000), at(t0, 5001), NO_CPU);
        let out = s.record("tick.rs:9", at(t0, 60_000), at(t0, 60_001), NO_CPU);
        let line = out.last().unwrap();
        assert!(line.starts_with("ui 60s: busy 18 ms"), "{line}");
        let (once, tick) = (
            line.find("once.rs:3").unwrap(),
            line.find("tick.rs:9").unwrap(),
        );
        assert!(once < tick, "the most time first: {line}");
        assert!(
            line.contains("once.rs:3 n2 sum 11 max 10.0 gap 0"),
            "{line}"
        );
        assert!(line.contains("tick.rs:9 n4 sum 7 max 2.0 gap 40"), "{line}");
        // begun again
        assert!(s.by.is_empty() && s.slow == 0);
    }

    /// Past the cap a minute's slow calls are counted, not each a line.
    #[test]
    fn slow_lines_are_capped() {
        let t0 = Instant::now();
        let mut s = Stats::new(t0);
        let lines: usize = (0..30)
            .map(|i| {
                s.record("x.rs:1", at(t0, i * 100), at(t0, i * 100 + 60), NO_CPU)
                    .len()
            })
            .sum();
        assert_eq!(lines, SLOW_CAP as usize);
        assert_eq!(s.slow, 30);
    }

    #[test]
    fn a_path_is_shortened() {
        assert_eq!(short(r"src\app\stage.rs"), "app/stage.rs");
    }
}
