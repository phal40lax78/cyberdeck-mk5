//! The daily history pass (docs/maintenance-spec.md 6.4, Q10): the host looks
//! once an hour, the first look in the pass that starts the panel. When
//! choices.json's `history.daily` is on and `backup-last.json`'s `at` is more
//! than 24 h old (or the file is missing), it starts its own exe as
//! `chatq-overlay.exe backup run --quiet --root <R>` with no window and does
//! not wait: a child, so a pass's buffers never stay in this long-running
//! host, and this crate does not link the maintenance code. The child is
//! looked at on each pass only to be seen ending (said, with its code) and to
//! keep a second from starting beside it; it is never told to go, so a pass
//! outlives a host that stops.
//!
//! The pass writes `backup-last.json` itself (a refusal does not), so a
//! refused pass (an unplugged drive, a pass already running) is tried again at
//! the next look, an hour on. Off unless the user chose it: a missing or
//! unreadable choices.json is off.

use super::panel::PanelChild;
use crate::paths::OverlayPaths;
use chatq_core::setupchoices;
use chrono::{DateTime, NaiveDateTime, TimeDelta, Utc};
use serde_json::Value;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant as Mono};

/// The looks are this far apart.
pub const LOOK: Duration = Duration::from_secs(3600);
/// A pass older than this is due.
const OLD: TimeDelta = TimeDelta::hours(24);

/// What starts the pass: the OS, or a test's stand-in. It is given the exe's
/// arguments ([args]) and does not wait.
pub type Spawn = Box<dyn Fn(&[String]) -> io::Result<Box<dyn PanelChild>>>;

/// The arguments after the exe: `backup run --quiet --root <root>`.
pub fn args(root: &str) -> Vec<String> {
    ["backup", "run", "--quiet", "--root", root]
        .map(String::from)
        .to_vec()
}

/// The OS's pass: `exe` with those arguments, no window, no stdio, in the
/// user's home.
pub fn os_spawn(exe: PathBuf) -> Spawn {
    Box::new(move |args| {
        use std::process::{Command, Stdio};
        let mut c = Command::new(&exe);
        c.args(args)
            .current_dir(crate::paths::user_home())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW
            c.creation_flags(0x0800_0000);
        }
        Ok(Box::new(c.spawn()?))
    })
}

/// The pass and what the host keeps of it.
pub struct Daily<'a> {
    spawn: &'a Spawn,
    args: Vec<String>,
    /// `data/setup/choices.json`
    choices: PathBuf,
    /// `data/setup/backup-last.json`
    last: PathBuf,
    /// the next look; None before the first
    next: Option<Mono>,
    child: Option<Box<dyn PanelChild>>,
}

impl<'a> Daily<'a> {
    pub fn new(spawn: &'a Spawn, paths: &OverlayPaths) -> Daily<'a> {
        let setup = paths.core.setup_dir();
        Daily {
            spawn,
            args: args(&paths.core.root),
            choices: setup.join("choices.json"),
            last: setup.join("backup-last.json"),
            next: None,
            child: None,
        }
    }

    /// One pass of the host's loop at `now`, `wall` the wall clock: a pass
    /// that ended is said, and at a look - the first, then each [LOOK] - a
    /// pass is started when one is due and none runs. `say` is a line for
    /// overlay.log.
    pub fn look(&mut self, now: Mono, wall: DateTime<Utc>, say: &mut dyn FnMut(String)) {
        if let Some(code) = self.child.as_mut().and_then(|c| c.exited()) {
            self.child = None;
            say(format!("backup: the daily pass ended ({code})"));
        }
        if self.next.is_some_and(|t| now < t) {
            return;
        }
        self.next = Some(now + LOOK);
        if self.child.is_some() || !self.due(wall) {
            return;
        }
        match (self.spawn)(&self.args) {
            Ok(c) => {
                self.child = Some(c);
                say("backup: the daily pass started".into());
            }
            Err(e) => say(format!("backup: the daily pass did not start: {e}")),
        }
    }

    /// Chosen, and the last pass more than a day before `wall`.
    fn due(&self, wall: DateTime<Utc>) -> bool {
        if !setupchoices::read(&self.choices).history.daily {
            return false;
        }
        let at = std::fs::read(&self.last)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v["at"].as_str().map(str::to_string))
            .and_then(|s| NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%SZ").ok());
        at.is_none_or(|t| wall.signed_duration_since(t.and_utc()) > OLD)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::panel::tests::Stub;
    use super::*;
    use chatq_core::setupchoices::Choices;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Starts [Stub]s and keeps the arguments of each start.
    #[derive(Clone, Default)]
    pub struct Spawner {
        pub starts: Rc<RefCell<Vec<Vec<String>>>>,
        pub child: Stub,
        pub fail: bool,
    }

    impl Spawner {
        pub fn spawn(&self) -> Spawn {
            let me = self.clone();
            Box::new(move |a| {
                if me.fail {
                    return Err(io::Error::other("no exe"));
                }
                me.starts.borrow_mut().push(a.to_vec());
                Ok(Box::new(me.child.clone()))
            })
        }
    }

    pub struct Day {
        pub paths: OverlayPaths,
    }

    pub fn day(name: &str) -> Day {
        let d = super::super::test_data().join(name);
        let _ = std::fs::remove_dir_all(&d);
        let data = d.join("data");
        std::fs::create_dir_all(&data).unwrap();
        Day {
            paths: OverlayPaths::from_data(&data.to_string_lossy()),
        }
    }

    impl Day {
        /// choices.json with the daily pass `on` or off
        pub fn choose(&self, on: bool) {
            let mut c = Choices::default();
            c.history.daily = on;
            setupchoices::write(&self.paths.core.setup_dir().join("choices.json"), &c).unwrap();
        }

        /// backup-last.json with the last pass at `at`
        pub fn last(&self, at: DateTime<Utc>) {
            let f = self.paths.core.setup_dir().join("backup-last.json");
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let text = format!(r#"{{"at":"{}"}}"#, at.format("%Y-%m-%dT%H:%M:%SZ"));
            std::fs::write(f, text).unwrap();
        }
    }

    fn wall() -> DateTime<Utc> {
        "2026-12-14T09:00:00Z".parse().unwrap()
    }

    fn look(d: &mut Daily, now: Mono, wall: DateTime<Utc>) -> Vec<String> {
        let mut said = Vec::new();
        d.look(now, wall, &mut |l| said.push(l));
        said
    }

    #[test]
    fn the_arguments_are_backup_run_quiet_with_the_root() {
        let d = day("collect-daily-args");
        let sp = Spawner::default();
        let spawn = sp.spawn();
        d.choose(true);
        let mut p = Daily::new(&spawn, &d.paths);
        look(&mut p, Mono::now(), wall());
        // the root is the data folder's parent
        let root = d.paths.core.root.clone();
        assert_eq!(PathBuf::from(&root).join("data"), d.paths.data());
        assert_eq!(
            *sp.starts.borrow(),
            [["backup", "run", "--quiet", "--root", root.as_str()]]
        );
    }

    #[test]
    fn the_daily_pass_starts_once_a_day_when_chosen() {
        let d = day("collect-daily-once");
        let sp = Spawner::default();
        let spawn = sp.spawn();
        let mut p = Daily::new(&spawn, &d.paths);
        let t = Mono::now();
        let w = wall();
        // not chosen: none, however old (none made yet)
        assert!(look(&mut p, t, w).is_empty());
        assert!(sp.starts.borrow().is_empty());
        // chosen, and no pass made yet: one at the next look
        d.choose(true);
        let t = t + LOOK;
        assert_eq!(look(&mut p, t, w), ["backup: the daily pass started"]);
        assert_eq!(sp.starts.borrow().len(), 1);
        // it ends and writes backup-last.json: the looks after it are idle
        *sp.child.exit.borrow_mut() = Some(0);
        d.last(w);
        let t = t + LOOK;
        assert_eq!(look(&mut p, t, w), ["backup: the daily pass ended (0)"]);
        // 23 h on is not a day; looks every hour start none
        let mut t = t;
        for h in 1..=23 {
            t += LOOK;
            let said = look(&mut p, t, w + TimeDelta::hours(h));
            assert!(said.is_empty(), "{h}: {said:?}");
        }
        assert_eq!(sp.starts.borrow().len(), 1);
        // more than 24 h on: due, and one start
        t += LOOK;
        let said = look(&mut p, t, w + TimeDelta::hours(24) + TimeDelta::seconds(1));
        assert_eq!(said, ["backup: the daily pass started"]);
        assert_eq!(sp.starts.borrow().len(), 2);
    }

    #[test]
    fn between_looks_nothing_is_read_or_started() {
        let d = day("collect-daily-between");
        let sp = Spawner::default();
        let spawn = sp.spawn();
        d.choose(true);
        let mut p = Daily::new(&spawn, &d.paths);
        let t = Mono::now();
        // the first look is at once, not an hour on
        assert_eq!(look(&mut p, t, wall()).len(), 1);
        *sp.child.exit.borrow_mut() = Some(1);
        assert_eq!(
            look(&mut p, t + Duration::from_secs(2), wall()),
            ["backup: the daily pass ended (1)"]
        );
        // a pass not made, but the hour is not up: no second start
        assert!(look(&mut p, t + Duration::from_secs(60), wall()).is_empty());
        assert_eq!(sp.starts.borrow().len(), 1);
        // at the hour it is tried again (the pass wrote nothing)
        assert_eq!(look(&mut p, t + LOOK, wall()).len(), 1);
        assert_eq!(sp.starts.borrow().len(), 2);
    }

    #[test]
    fn a_pass_still_running_is_not_started_beside() {
        let d = day("collect-daily-running");
        let sp = Spawner::default();
        let spawn = sp.spawn();
        d.choose(true);
        let mut p = Daily::new(&spawn, &d.paths);
        let t = Mono::now();
        look(&mut p, t, wall());
        // the hour's look, the child still there
        assert!(look(&mut p, t + LOOK, wall()).is_empty());
        assert_eq!(sp.starts.borrow().len(), 1);
    }

    #[test]
    fn off_is_off_and_a_fresh_pass_or_a_bad_file_is_read_as_it_stands() {
        let d = day("collect-daily-off");
        let sp = Spawner::default();
        let spawn = sp.spawn();
        let mut t = Mono::now();
        let mut p = Daily::new(&spawn, &d.paths);
        // choices.json says off, and one that will not parse is off too
        d.choose(false);
        assert!(look(&mut p, t, wall()).is_empty());
        let c = d.paths.core.setup_dir().join("choices.json");
        std::fs::write(&c, "{ not json").unwrap();
        t += LOOK;
        assert!(look(&mut p, t, wall()).is_empty());
        assert!(sp.starts.borrow().is_empty());
        // on, a pass an hour old: none
        d.choose(true);
        d.last(wall() - TimeDelta::hours(1));
        t += LOOK;
        assert!(look(&mut p, t, wall()).is_empty());
        // on, a backup-last.json that will not parse: due
        std::fs::write(
            d.paths.core.setup_dir().join("backup-last.json"),
            "{ not json",
        )
        .unwrap();
        t += LOOK;
        assert_eq!(look(&mut p, t, wall()).len(), 1);
    }

    #[test]
    fn a_pass_that_will_not_start_is_said_and_tried_at_the_next_look() {
        let d = day("collect-daily-fail");
        let sp = Spawner {
            fail: true,
            ..Spawner::default()
        };
        let spawn = sp.spawn();
        d.choose(true);
        let mut p = Daily::new(&spawn, &d.paths);
        let t = Mono::now();
        assert_eq!(
            look(&mut p, t, wall()),
            ["backup: the daily pass did not start: no exe"]
        );
        assert!(look(&mut p, t + Duration::from_secs(30), wall()).is_empty());
        assert_eq!(look(&mut p, t + LOOK, wall()).len(), 1);
    }
}
