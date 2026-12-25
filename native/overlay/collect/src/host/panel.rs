//! The host's panel: the same exe started on the data folder, as
//! Start-ChatOverlayUi (removed in 0.12.0) started it - `"<data>" --since
//! <ms>`, its stdin a pipe the host holds, no window, in the user's home -
//! and told to go as Stop-ChatOverlayUi tells it:
//! its stdin closed, 5 s, then ended. One that exits unasked is started
//! again, 3 starts in 10 minutes at most; its exit after the third, or an
//! exe that will not start, has the host give up ([Look::Fuse]): the
//! overlay stops.
//!
//! A panel that stays up but stops answering is told by Windows, not by a
//! file: [PanelChild::hung] asks `IsHungAppWindow` of its windows and pings
//! one with a `WM_NULL` that waits at most half a second (no disk, so it
//! works on a full drive). Hung
//! for [HUNG_AFTER] without a break, it is ended and counted as an exit, a
//! start towards the same fuse ([Look::Hung]).

use std::io;
use std::time::{Duration, Instant};

/// Stop-ChatOverlayUi's -WaitMs.
pub const STOP_WAIT: Duration = Duration::from_secs(5);
/// Starts in this long at most [MAX_STARTS].
pub const WINDOW: Duration = Duration::from_secs(600);
pub const MAX_STARTS: usize = 3;
/// A panel Windows calls not responding this long at a stretch is ended.
pub const HUNG_AFTER: Duration = Duration::from_secs(60);

/// A panel's process.
pub trait PanelChild {
    /// Its exit code once it has ended, without waiting.
    fn exited(&mut self) -> Option<i32>;
    /// Told to go, its stdin closed; ended once `wait` is up.
    fn stop(&mut self, wait: Duration);
    /// Whether one of its windows does not answer right now
    /// ([crate::sys::front::process_hung]), waiting half a second at most
    /// and writing nothing. False where it has no window to ask of.
    fn hung(&mut self) -> bool {
        false
    }
}

/// What starts a panel: the OS, or a test's stand-in.
pub trait PanelSpawn {
    type Child: PanelChild;
    /// A panel on the data folder, `since` the host's first panel's start
    /// in epoch ms.
    fn spawn(&self, since: i64) -> io::Result<Self::Child>;
}

/// How a look at the panel came out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Look {
    /// running, or none started
    Running,
    /// it exited with this code and was started again
    Again(i32),
    /// it had not answered for this long, was ended and started again: an
    /// exit as far as the fuse counts
    Hung(Duration),
    /// the give-up's why: the host is to end
    Fuse(String),
}

/// The panel and its starts.
pub struct Panel<S: PanelSpawn> {
    spawn: S,
    child: Option<S::Child>,
    starts: Vec<Instant>,
    since: i64,
    /// when the panel was first seen hung in this stretch
    hung_since: Option<Instant>,
    /// how long hung ends it ([HUNG_AFTER]; a test's shorter)
    hung_after: Duration,
}

impl<S: PanelSpawn> Panel<S> {
    pub fn new(spawn: S, since: i64) -> Panel<S> {
        Panel {
            spawn,
            child: None,
            starts: Vec::new(),
            since,
            hung_since: None,
            hung_after: HUNG_AFTER,
        }
    }

    /// Hung this long ends the panel, in place of [HUNG_AFTER].
    pub fn hung_after(mut self, after: Duration) -> Panel<S> {
        self.hung_after = after;
        self
    }

    /// The first start; Err the give-up's why when it will not start.
    pub fn start(&mut self, now: Instant) -> Result<(), String> {
        self.starts.push(now);
        match self.spawn.spawn(self.since) {
            Ok(c) => {
                self.child = Some(c);
                Ok(())
            }
            Err(e) => Err(format!("it would not start: {e}")),
        }
    }

    /// A pass's look: an exit started again, or the give-up once it has
    /// started 3 times in 10 minutes. A panel hung for [HUNG_AFTER] at a
    /// stretch is ended and goes the same way as an exit.
    pub fn look(&mut self, now: Instant) -> Look {
        let exited = self.child.as_mut().and_then(PanelChild::exited);
        let hung = match exited {
            Some(_) => None,
            None => self.hang(now),
        };
        if exited.is_none() && hung.is_none() {
            return Look::Running;
        }
        self.child = None;
        self.hung_since = None;
        self.starts
            .retain(|t| now.saturating_duration_since(*t) < WINDOW);
        if self.starts.len() >= MAX_STARTS {
            return Look::Fuse(match hung {
                Some(_) => "it hung and was ended, 3 starts in 10 minutes".into(),
                None => "it exited 3 times in 10 minutes".into(),
            });
        }
        match (self.start(now), hung, exited) {
            (Err(why), ..) => Look::Fuse(why),
            (Ok(()), Some(d), _) => Look::Hung(d),
            (Ok(()), None, code) => Look::Again(code.unwrap_or(-1)),
        }
    }

    /// The panel hung for [Panel::hung_after] and without a break: ended
    /// (its stdin closed and no wait, then `TerminateProcess`), and how long
    /// it had been hung. Not hung at a look, and the count starts again.
    fn hang(&mut self, now: Instant) -> Option<Duration> {
        let child = self.child.as_mut()?;
        if !child.hung() {
            self.hung_since = None;
            return None;
        }
        let since = *self.hung_since.get_or_insert(now);
        let hung = now.saturating_duration_since(since);
        if hung < self.hung_after {
            return None;
        }
        child.stop(Duration::ZERO);
        Some(hung)
    }

    /// Told to go ([STOP_WAIT]), if one runs.
    pub fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            c.stop(STOP_WAIT);
        }
    }
}

/// The OS's panel: this exe on the data folder.
pub struct Os {
    pub exe: std::path::PathBuf,
    pub data: String,
}

impl PanelSpawn for Os {
    type Child = std::process::Child;
    fn spawn(&self, since: i64) -> io::Result<std::process::Child> {
        use std::process::{Command, Stdio};
        let mut c = Command::new(&self.exe);
        // a trailing \ would escape the closing quote
        c.arg(self.data.trim_end_matches('\\'))
            .arg("--since")
            .arg(since.to_string())
            .current_dir(crate::paths::user_home())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW, as .NET's CreateNoWindow
            c.creation_flags(0x0800_0000);
        }
        c.spawn()
    }
}

impl PanelChild for std::process::Child {
    fn exited(&mut self) -> Option<i32> {
        match self.try_wait() {
            Ok(Some(s)) => Some(s.code().unwrap_or(-1)),
            _ => None,
        }
    }

    fn hung(&mut self) -> bool {
        crate::sys::front::process_hung(self.id())
    }

    fn stop(&mut self, wait: Duration) {
        drop(self.stdin.take());
        let until = Instant::now() + wait;
        while Instant::now() < until {
            if self.exited().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.kill();
        let _ = self.wait();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A stand-in panel: exits with `code` once `exit` is set; `stopped`
    /// says it was told to go.
    #[derive(Clone, Default)]
    pub struct Stub {
        pub exit: Rc<RefCell<Option<i32>>>,
        pub stopped: Rc<RefCell<u32>>,
        /// what Windows says of its windows
        pub hung: Rc<RefCell<bool>>,
    }

    impl PanelChild for Stub {
        fn exited(&mut self) -> Option<i32> {
            self.exit.borrow_mut().take()
        }
        fn stop(&mut self, _: Duration) {
            *self.stopped.borrow_mut() += 1;
        }
        fn hung(&mut self) -> bool {
            *self.hung.borrow()
        }
    }

    /// Starts [Stub]s, or fails with `fail`; counts its starts.
    #[derive(Clone, Default)]
    pub struct Spawner {
        pub child: Stub,
        pub starts: Rc<RefCell<Vec<i64>>>,
        pub fail: Option<String>,
    }

    impl PanelSpawn for Spawner {
        type Child = Stub;
        fn spawn(&self, since: i64) -> io::Result<Stub> {
            if let Some(f) = &self.fail {
                return Err(io::Error::other(f.clone()));
            }
            self.starts.borrow_mut().push(since);
            Ok(self.child.clone())
        }
    }

    #[test]
    fn an_exit_is_started_again_and_the_third_gives_up() {
        let s = Spawner::default();
        let mut p = Panel::new(s.clone(), 77);
        let t0 = Instant::now();
        p.start(t0).unwrap();
        assert_eq!(p.look(t0), Look::Running);
        *s.child.exit.borrow_mut() = Some(5);
        assert_eq!(p.look(t0 + Duration::from_secs(60)), Look::Again(5));
        *s.child.exit.borrow_mut() = Some(1);
        assert_eq!(p.look(t0 + Duration::from_secs(120)), Look::Again(1));
        *s.child.exit.borrow_mut() = Some(1);
        assert_eq!(
            p.look(t0 + Duration::from_secs(180)),
            Look::Fuse("it exited 3 times in 10 minutes".into())
        );
        // each start given the host's first start, for --since
        assert_eq!(*s.starts.borrow(), vec![77, 77, 77]);
    }

    fn secs(t0: Instant, s: u64) -> Instant {
        t0 + Duration::from_secs(s)
    }

    #[test]
    fn a_panel_hung_for_a_minute_is_ended_and_counts_as_an_exit() {
        let s = Spawner::default();
        let mut p = Panel::new(s.clone(), 7);
        let t0 = Instant::now();
        p.start(t0).unwrap();
        *s.child.hung.borrow_mut() = true;
        // hung, and not for long enough yet
        assert_eq!(p.look(secs(t0, 10)), Look::Running);
        assert_eq!(p.look(secs(t0, 69)), Look::Running);
        assert_eq!(*s.child.stopped.borrow(), 0);
        // 60 s since it was first seen hung: ended with no wait, started again
        assert_eq!(p.look(secs(t0, 70)), Look::Hung(Duration::from_secs(60)));
        assert_eq!(*s.child.stopped.borrow(), 1);
        assert_eq!(*s.starts.borrow(), vec![7, 7]);
        // the new one is counted afresh from when it is first seen hung
        assert_eq!(p.look(secs(t0, 71)), Look::Running);
        assert_eq!(p.look(secs(t0, 130)), Look::Running);
        assert_eq!(p.look(secs(t0, 131)), Look::Hung(Duration::from_secs(60)));
        // the third start in 10 minutes is the last: the next hang is the fuse
        assert_eq!(p.look(secs(t0, 132)), Look::Running);
        assert_eq!(
            p.look(secs(t0, 192)),
            Look::Fuse("it hung and was ended, 3 starts in 10 minutes".into())
        );
        assert_eq!(*s.child.stopped.borrow(), 3);
        assert_eq!(*s.starts.borrow(), vec![7, 7, 7]);
    }

    #[test]
    fn a_panel_that_answers_in_between_starts_its_count_again() {
        let s = Spawner::default();
        let mut p = Panel::new(s.clone(), 0);
        let t0 = Instant::now();
        p.start(t0).unwrap();
        *s.child.hung.borrow_mut() = true;
        assert_eq!(p.look(secs(t0, 0)), Look::Running);
        assert_eq!(p.look(secs(t0, 50)), Look::Running);
        // a busy minute, not a hang: one look that finds it answering
        *s.child.hung.borrow_mut() = false;
        assert_eq!(p.look(secs(t0, 55)), Look::Running);
        *s.child.hung.borrow_mut() = true;
        assert_eq!(p.look(secs(t0, 60)), Look::Running);
        assert_eq!(p.look(secs(t0, 119)), Look::Running);
        assert_eq!(*s.child.stopped.borrow(), 0);
        assert_eq!(p.look(secs(t0, 120)), Look::Hung(Duration::from_secs(60)));
    }

    #[test]
    fn a_hung_panel_that_exits_by_itself_is_an_exit_and_one_that_cannot_be_started_is_the_fuse() {
        let s = Spawner::default();
        let mut p = Panel::new(s.clone(), 0);
        let t0 = Instant::now();
        p.start(t0).unwrap();
        *s.child.hung.borrow_mut() = true;
        assert_eq!(p.look(secs(t0, 1)), Look::Running);
        // it went by itself in the end: an exit, not a hang, nothing to end
        *s.child.exit.borrow_mut() = Some(4);
        assert_eq!(p.look(secs(t0, 2)), Look::Again(4));
        assert_eq!(*s.child.stopped.borrow(), 0);
        // no panel, nothing to be hung
        let mut none = Panel::new(Spawner::default(), 0);
        assert_eq!(none.look(t0), Look::Running);
    }

    #[test]
    fn a_hung_after_of_a_tests_own_is_used() {
        let s = Spawner::default();
        let mut p = Panel::new(s.clone(), 0).hung_after(Duration::from_secs(5));
        let t0 = Instant::now();
        p.start(t0).unwrap();
        *s.child.hung.borrow_mut() = true;
        assert_eq!(p.look(secs(t0, 0)), Look::Running);
        assert_eq!(p.look(secs(t0, 5)), Look::Hung(Duration::from_secs(5)));
    }

    #[test]
    fn starts_older_than_10_minutes_count_for_nothing() {
        let s = Spawner::default();
        let mut p = Panel::new(s.clone(), 0);
        let t0 = Instant::now();
        p.start(t0).unwrap();
        for m in [11, 22, 33, 44] {
            *s.child.exit.borrow_mut() = Some(0);
            assert_eq!(p.look(t0 + Duration::from_secs(m * 60)), Look::Again(0));
        }
        // one start in the last 10 minutes, so another
        *s.child.exit.borrow_mut() = Some(0);
        assert_eq!(p.look(t0 + Duration::from_secs(50 * 60)), Look::Again(0));
    }

    #[test]
    fn an_exe_that_will_not_start_gives_up() {
        let s = Spawner {
            fail: Some("Access is denied.".into()),
            ..Spawner::default()
        };
        let mut p = Panel::new(s, 0);
        assert_eq!(
            p.start(Instant::now()),
            Err("it would not start: Access is denied.".into())
        );
        // nothing to tell to go
        p.stop();
    }

    #[test]
    fn a_stop_tells_the_running_panel_once() {
        let s = Spawner::default();
        let mut p = Panel::new(s.clone(), 0);
        p.start(Instant::now()).unwrap();
        p.stop();
        p.stop();
        assert_eq!(*s.child.stopped.borrow(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn the_os_panel_goes_when_its_stdin_closes() {
        // cmd's `more` reads stdin to its end: the panel's own rule
        let mut c = std::process::Command::new(std::env::var("ComSpec").unwrap())
            .args(["/c", "more >nul"])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        assert_eq!(c.exited(), None);
        let t = Instant::now();
        c.stop(Duration::from_secs(5));
        assert_eq!(c.exited(), Some(0));
        assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
    }
}
