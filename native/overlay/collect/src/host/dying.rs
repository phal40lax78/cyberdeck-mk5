//! What the host pages the phone about while it or its drive is dying
//! ([crate::pager]: no file written, no PowerShell started, so it goes out
//! on a full drive too). The pager sends and keeps its limits; this says
//! what is worth a page and what each says.
//!
//! - the drive under the data folder nearly full ([DiskWatch]): a heads-up
//!   under `overlay.diskWarnGB`, urgent under `overlay.diskUrgentGB`;
//! - the snapshot that cannot be saved ([SaveWatch]): a full drive at once,
//!   any other failure on the third pass in a row;
//! - the host ending badly ([ended]) or being ended by its watchdog
//!   ([stale]), and a panic anywhere in it ([install_panic_hook]);
//! - a panel that hung and was ended ([panel_hung]).
//!
//! Stop, close, restart and the memory restart are the user's or the
//! host's own order, and page nothing.

use super::{PANICS, Why};
use crate::memory::GB;
use crate::pager::{HIGH, Outcome, Page, Pager, URGENT, WAIT};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The drive is looked at this often, as the memory is.
pub const DISK_EVERY: Duration = Duration::from_secs(10);
/// A page is let go (the latch reset) once the drive has this much free
/// over its higher limit.
pub const DISK_RESET_GB: f64 = 1.0;
/// Saves in a row that fail, other than for a full drive, before a page.
pub const SAVE_FAILS: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
enum Level {
    Ok,
    Low,
    Urgent,
}

/// The drive's page, said once as it goes under each limit and let go once
/// it is well clear ([DISK_RESET_GB]): what `said` is to the memory look.
#[derive(Debug)]
pub struct DiskWatch {
    level: Level,
    at: Option<Instant>,
}

impl Default for DiskWatch {
    fn default() -> DiskWatch {
        DiskWatch {
            level: Level::Ok,
            at: None,
        }
    }
}

impl DiskWatch {
    /// A look at `now`, [DISK_EVERY] apart at most: `read` gives the drive's
    /// `(free, total)` bytes, `limits` the `(warn, urgent)` GB (0 or less
    /// off), `drive` its name for the text. Where the drive is under a limit
    /// it has not been paged for, `page` is called and its outcome given;
    /// one that did not go (no channel, failed, limited) is asked again at
    /// the next look.
    pub fn look(
        &mut self,
        now: Instant,
        read: impl FnOnce() -> Option<(f64, f64)>,
        limits: (f64, f64),
        drive: &str,
        page: impl FnOnce(Page) -> Outcome,
    ) -> Option<Outcome> {
        if self
            .at
            .is_some_and(|t| now.saturating_duration_since(t) < DISK_EVERY)
        {
            return None;
        }
        self.at = Some(now);
        let (warn, urgent) = limits;
        let on = |g: f64| g > 0.0;
        if !on(warn) && !on(urgent) {
            self.level = Level::Ok;
            return None;
        }
        let (free, total) = read()?;
        let (free_gb, total_gb) = (free / GB, total / GB);
        if free_gb > warn.max(urgent) + DISK_RESET_GB {
            self.level = Level::Ok;
        }
        let level = if on(urgent) && free_gb < urgent {
            Level::Urgent
        } else if on(warn) && free_gb < warn {
            Level::Low
        } else {
            Level::Ok
        };
        if level <= self.level {
            return None;
        }
        let out = page(disk_page(level == Level::Urgent, drive, free_gb, total_gb));
        if matches!(out, Outcome::Sent | Outcome::Pending) {
            self.level = level;
        }
        Some(out)
    }
}

fn disk_page(urgent: bool, drive: &str, free_gb: f64, total_gb: f64) -> Page {
    let has = format!("{drive} has {free_gb:.1} GB free of {total_gb:.1} GB");
    if urgent {
        Page::new(
            "disk-urgent",
            &format!("Disk nearly full on {drive}"),
            &format!(
                "{has}. The overlay's data folder is on it: its files cannot be saved and its usual phone alerts will not go out. Free some space now."
            ),
            URGENT,
        )
    } else {
        Page::new(
            "disk-low",
            &format!("Disk low on {drive}"),
            &format!(
                "{has}. The overlay's data folder is on it: when it fills, the overlay stops saving and its usual phone alerts stop."
            ),
            HIGH,
        )
    }
}

/// Whether a failed write is the drive being full: `ERROR_DISK_FULL` (112)
/// and `ERROR_HANDLE_DISK_FULL` (39), or what std makes of them.
pub fn is_full(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::StorageFull || matches!(e.raw_os_error(), Some(112 | 39))
}

/// The snapshot's saves in a row that failed.
#[derive(Debug, Default)]
pub struct SaveWatch {
    fails: u32,
}

impl SaveWatch {
    /// A save went through.
    pub fn saved(&mut self) {
        self.fails = 0;
    }

    /// A save failed: the page it calls for. A full drive pages at once;
    /// any other failure on its [SAVE_FAILS]th in a row and after (the
    /// pager's own limit keeps them apart).
    pub fn failed(&mut self, e: &io::Error) -> Option<Page> {
        self.fails = self.fails.saturating_add(1);
        if is_full(e) {
            return Some(Page::new(
                "save-full",
                "Overlay cannot save: disk full",
                &format!(
                    "The overlay host could not write overlay.json: {e}. The drive is full: the panel goes stale and the usual phone alerts will not go out."
                ),
                URGENT,
            ));
        }
        (self.fails >= SAVE_FAILS).then(|| {
            Page::new(
                "save-failed",
                "Overlay cannot save its snapshot",
                &format!(
                    "The overlay host could not write overlay.json {} passes in a row: {e}. The panel goes stale until it can.",
                    self.fails
                ),
                URGENT,
            )
        })
    }
}

/// The page for a host that ends badly, none for a stop, a close, a restart
/// (the user's or the host's own) or the memory restart.
pub fn ended(why: &Why) -> Option<Page> {
    match why {
        Why::GaveUp => Some(Page::new(
            "host-gave-up",
            "Overlay host gave up",
            "The overlay host ended unasked 3 times in 10 minutes and was not started again. Run chatoverlay, or wait for the next version.",
            URGENT,
        )),
        Why::Panel(pw) => Some(Page::new(
            "host-panel",
            "Overlay stopped: its panel will not stay up",
            &format!(
                "The overlay's panel will not stay up ({pw}); the overlay stopped and nothing started in its place. Run chatoverlay to start it again."
            ),
            URGENT,
        )),
        Why::Panics => Some(Page::new(
            "host-panics",
            "Overlay host panicking",
            &format!(
                "{PANICS} passes of the overlay host in a row panicked; it ended and is starting again."
            ),
            URGENT,
        )),
        Why::Running | Why::Stop | Why::Close | Why::Restart | Why::Memory | Why::Max => None,
    }
}

/// The watchdog's: no pass came round for `since`, and the host is being
/// started again.
pub fn stale(since: Duration) -> Page {
    Page::new(
        "host-hung",
        "Overlay host hung",
        &format!(
            "The overlay host's passes stopped for {} s; its watchdog is ending it and starting it again.",
            since.as_secs()
        ),
        URGENT,
    )
}

/// A panel that did not answer for `hung`, ended and started again.
pub fn panel_hung(hung: Duration) -> Page {
    Page::new(
        "panel-hung",
        "Overlay panel hung",
        &format!(
            "The overlay's panel did not answer for {} s; the host ended it and started it again.",
            hung.as_secs()
        ),
        URGENT,
    )
}

fn panicked(msg: &str, at: &str) -> Page {
    Page::new(
        "host-panic",
        "Overlay host panicked",
        &format!("The overlay host hit a panic at {at}: {msg}"),
        URGENT,
    )
}

/// A panic, paged once in this process: `once` is the latch. Sent from a
/// thread of its own, so a panic that struck inside the pager's lock cannot
/// have the hook wait for it for good.
fn on_panic(pager: &Pager, once: &AtomicBool, msg: &str, at: &str) -> Option<Outcome> {
    if once.swap(true, Ordering::SeqCst) {
        return None;
    }
    Some(pager.page_apart(panicked(msg, at), WAIT))
}

/// The host's panic hook, in front of the one there was (which prints): the
/// first panic in the process pages the phone, waiting at most [WAIT].
/// Not set by [super::host], so the tests' own panics page nothing.
pub fn install_panic_hook(pager: Pager) {
    let prev = std::panic::take_hook();
    let once = AtomicBool::new(false);
    std::panic::set_hook(Box::new(move |info| {
        prev(info);
        let p = info.payload();
        let msg = p
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| p.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let at = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        on_panic(&pager, &once, &msg, &at);
    }));
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::pager::{Request, Wire};
    use crate::sys::http::Reply;
    use serde_json::Value;
    use std::sync::atomic::AtomicUsize;
    use std::sync::{Arc, Mutex};

    /// A wire that takes every page and keeps the bodies of the ntfy ones.
    #[derive(Default)]
    pub struct Tap {
        pub bodies: Mutex<Vec<String>>,
        /// the pager's sends on their threads, once it has one
        flight: Mutex<Option<Arc<AtomicUsize>>>,
    }

    impl Tap {
        /// The pages sent, as JSON, once the sends nobody waited for have
        /// ended.
        pub fn pages(&self) -> Vec<Value> {
            let flight = self.flight.lock().unwrap().clone();
            let until = Instant::now() + Duration::from_secs(5);
            while flight
                .as_ref()
                .is_some_and(|f| f.load(Ordering::SeqCst) > 0)
                && Instant::now() < until
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            self.bodies
                .lock()
                .unwrap()
                .iter()
                .map(|b| serde_json::from_str(b).unwrap())
                .collect()
        }
    }

    impl Wire for Tap {
        fn send(&self, req: &Request, _: Duration) -> Result<Reply, String> {
            if let Some(b) = &req.body {
                self.bodies.lock().unwrap().push(b.to_string());
            }
            Ok(Reply {
                status: 200,
                retry_after: None,
                body: Vec::new(),
            })
        }
    }

    /// A config.json with an ntfy topic that opens.
    pub const NTFY_CFG: &str = r#"{"ntfy":{"topic":{"value":"dying-topic","protected":false}}}"#;

    /// A pager over a [Tap], its log nowhere.
    pub fn tapped() -> (Pager, Arc<Tap>) {
        let tap = Arc::new(Tap::default());
        let pager = Pager::new(tap.clone(), Arc::new(|_| {}));
        *tap.flight.lock().unwrap() = Some(pager.flight());
        (pager, tap)
    }

    const FREE: f64 = GB;

    fn at(t0: Instant, s: u64) -> Instant {
        t0 + Duration::from_secs(s)
    }

    /// One look of a watch at `s` seconds with `free_gb` free of 100 and
    /// the default limits: the pages it asked for, as (kind, priority).
    fn look(w: &mut DiskWatch, t0: Instant, s: u64, free_gb: f64) -> Vec<(&'static str, u8)> {
        look_with(w, t0, s, free_gb, (5.0, 1.0), Outcome::Sent)
    }

    fn look_with(
        w: &mut DiskWatch,
        t0: Instant,
        s: u64,
        free_gb: f64,
        limits: (f64, f64),
        out: Outcome,
    ) -> Vec<(&'static str, u8)> {
        let mut paged = Vec::new();
        w.look(
            at(t0, s),
            || Some((free_gb * FREE, 100.0 * FREE)),
            limits,
            "C:",
            |p| {
                paged.push((p.kind, p.priority));
                out
            },
        );
        paged
    }

    #[test]
    fn under_warn_is_a_high_page_and_under_urgent_an_urgent_one() {
        let mut w = DiskWatch::default();
        let t0 = Instant::now();
        assert_eq!(look(&mut w, t0, 0, 50.0), []);
        assert_eq!(look(&mut w, t0, 10, 5.0), []);
        assert_eq!(look(&mut w, t0, 20, 4.9), [("disk-low", 4)]);
        // said once: still under warn, no second page
        assert_eq!(look(&mut w, t0, 30, 3.0), []);
        assert_eq!(look(&mut w, t0, 40, 1.0), []);
        assert_eq!(look(&mut w, t0, 50, 0.9), [("disk-urgent", 5)]);
        assert_eq!(look(&mut w, t0, 60, 0.1), []);
    }

    #[test]
    fn a_drive_that_drops_past_both_at_once_pages_urgent_only() {
        let mut w = DiskWatch::default();
        let t0 = Instant::now();
        assert_eq!(look(&mut w, t0, 0, 0.5), [("disk-urgent", 5)]);
        // back over urgent but under warn: nothing more
        assert_eq!(look(&mut w, t0, 10, 3.0), []);
    }

    #[test]
    fn the_latch_lets_go_only_one_gb_over_the_limit() {
        let mut w = DiskWatch::default();
        let t0 = Instant::now();
        assert_eq!(look(&mut w, t0, 0, 4.0), [("disk-low", 4)]);
        // over warn but not 1 GB over it: still latched
        assert_eq!(look(&mut w, t0, 10, 5.5), []);
        assert_eq!(look(&mut w, t0, 20, 4.0), []);
        assert_eq!(look(&mut w, t0, 30, 6.0), []);
        // past it: reset, and the next fall pages again
        assert_eq!(look(&mut w, t0, 40, 6.1), []);
        assert_eq!(look(&mut w, t0, 50, 4.0), [("disk-low", 4)]);
    }

    #[test]
    fn a_page_that_did_not_go_is_asked_again_and_one_in_flight_is_not() {
        let mut w = DiskWatch::default();
        let t0 = Instant::now();
        for (s, out) in [
            (0, Outcome::NoChannel),
            (10, Outcome::Failed("x".into())),
            (20, Outcome::Limited),
        ] {
            assert_eq!(
                look_with(&mut w, t0, s, 4.0, (5.0, 1.0), out),
                [("disk-low", 4)]
            );
        }
        assert_eq!(
            look_with(&mut w, t0, 30, 4.0, (5.0, 1.0), Outcome::Pending),
            [("disk-low", 4)]
        );
        assert_eq!(look(&mut w, t0, 40, 4.0), []);
    }

    #[test]
    fn it_looks_ten_seconds_apart_and_reads_nothing_between() {
        let mut w = DiskWatch::default();
        let t0 = Instant::now();
        let mut reads = 0;
        for s in [0, 3, 9, 10, 12, 20] {
            w.look(
                at(t0, s),
                || {
                    reads += 1;
                    None
                },
                (5.0, 1.0),
                "C:",
                |_| Outcome::Sent,
            );
        }
        // 0, 10 and 20
        assert_eq!(reads, 3);
    }

    #[test]
    fn a_limit_of_zero_is_off_and_both_off_reads_no_drive() {
        let t0 = Instant::now();
        let mut w = DiskWatch::default();
        // warn off: urgent alone
        let o = Outcome::Sent;
        assert_eq!(look_with(&mut w, t0, 0, 3.0, (0.0, 1.0), o.clone()), []);
        assert_eq!(
            look_with(&mut w, t0, 10, 0.5, (0.0, 1.0), o.clone()),
            [("disk-urgent", 5)]
        );
        // urgent off: warn alone
        let mut w = DiskWatch::default();
        assert_eq!(
            look_with(&mut w, t0, 0, 0.5, (5.0, 0.0), o.clone()),
            [("disk-low", 4)]
        );
        // both off (or not a number): the drive is not read
        for limits in [(0.0, 0.0), (-1.0, f64::NAN)] {
            let mut w = DiskWatch::default();
            let mut read = false;
            w.look(
                t0,
                || {
                    read = true;
                    Some((0.0, FREE))
                },
                limits,
                "C:",
                |_| panic!("paged"),
            );
            assert!(!read, "{limits:?}");
        }
    }

    #[test]
    fn a_drive_that_cannot_be_read_pages_nothing() {
        let mut w = DiskWatch::default();
        let r = w.look(
            Instant::now(),
            || None,
            (5.0, 1.0),
            "C:",
            |_| panic!("paged"),
        );
        assert_eq!(r, None);
    }

    #[test]
    fn the_disk_pages_name_the_drive_and_the_figures() {
        let mut w = DiskWatch::default();
        let mut text = None;
        w.look(
            Instant::now(),
            || Some((3.5 * FREE, 465.0 * FREE)),
            (5.0, 1.0),
            "D:",
            |p| {
                text = Some((p.title, p.text));
                Outcome::Sent
            },
        );
        let (title, text) = text.unwrap();
        assert_eq!(title, "Disk low on D:");
        assert!(
            text.starts_with("D: has 3.5 GB free of 465.0 GB."),
            "{text}"
        );
    }

    fn os(code: i32) -> io::Error {
        io::Error::from_raw_os_error(code)
    }

    #[test]
    fn a_full_drive_pages_at_once_and_other_failures_on_the_third_in_a_row() {
        let mut w = SaveWatch::default();
        let p = w.failed(&os(112)).expect("os error 112 pages at once");
        assert_eq!((p.kind, p.priority), ("save-full", 5));
        assert!(p.text.contains("overlay.json"), "{}", p.text);
        // ERROR_HANDLE_DISK_FULL, and std's own kind
        assert!(w.failed(&os(39)).is_some());
        assert!(
            w.failed(&io::Error::from(io::ErrorKind::StorageFull))
                .is_some()
        );
        // any other: the third in a row
        let mut w = SaveWatch::default();
        let denied = || io::Error::from_raw_os_error(5);
        assert!(w.failed(&denied()).is_none());
        assert!(w.failed(&denied()).is_none());
        let p = w.failed(&denied()).expect("the third pages");
        assert_eq!((p.kind, p.priority), ("save-failed", 5));
        assert!(p.text.contains("3 passes in a row"), "{}", p.text);
        // and so on while it lasts (the pager's limit spaces them)
        assert!(w.failed(&denied()).is_some());
    }

    #[test]
    fn a_save_that_goes_through_starts_the_count_again() {
        let mut w = SaveWatch::default();
        let denied = || io::Error::from_raw_os_error(5);
        assert!(w.failed(&denied()).is_none());
        assert!(w.failed(&denied()).is_none());
        w.saved();
        assert!(w.failed(&denied()).is_none());
        assert!(w.failed(&denied()).is_none());
        assert!(w.failed(&denied()).is_some());
    }

    #[test]
    fn only_a_host_ending_badly_pages() {
        let pages: Vec<(&str, Option<&str>)> = [
            Why::Running,
            Why::GaveUp,
            Why::Stop,
            Why::Close,
            Why::Restart,
            Why::Memory,
            Why::Panel("it exited 3 times in 10 minutes".into()),
            Why::Panics,
            Why::Max,
        ]
        .iter()
        .map(|w| (w.word(), ended(w).map(|p| p.kind)))
        .collect();
        assert_eq!(
            pages,
            [
                ("running", None),
                ("gave up", Some("host-gave-up")),
                ("stop", None),
                ("close", None),
                ("restart", None),
                ("restart", None),
                ("panel", Some("host-panel")),
                ("panics", Some("host-panics")),
                ("max", None),
            ]
        );
        let p = ended(&Why::Panel("it hung".into())).unwrap();
        assert!(p.text.contains("(it hung)"), "{}", p.text);
        assert_eq!(p.priority, 5);
    }

    #[test]
    fn the_watchdogs_and_the_hung_panels_pages_say_for_how_long() {
        let p = stale(Duration::from_secs(61));
        assert_eq!((p.kind, p.priority), ("host-hung", 5));
        assert!(p.text.contains("61 s"), "{}", p.text);
        let p = panel_hung(Duration::from_secs(60));
        assert_eq!((p.kind, p.priority), ("panel-hung", 5));
        assert!(p.text.contains("60 s"), "{}", p.text);
    }

    #[test]
    fn a_panic_pages_once_in_the_process() {
        let (pager, tap) = tapped();
        let dir = crate::host::test_data().join("dying-panic");
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = dir.join("config.json");
        std::fs::write(&cfg, NTFY_CFG).unwrap();
        pager.refresh(&cfg, Instant::now(), chatq_core::time::Flavour::Core);
        let once = AtomicBool::new(false);
        assert_eq!(
            on_panic(&pager, &once, "boom", "src/x.rs:1"),
            Some(Outcome::Sent)
        );
        assert_eq!(on_panic(&pager, &once, "again", "src/y.rs:2"), None);
        let pages = tap.pages();
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0]["priority"], 5);
        assert_eq!(
            pages[0]["message"],
            "The overlay host hit a panic at src/x.rs:1: boom"
        );
    }
}
