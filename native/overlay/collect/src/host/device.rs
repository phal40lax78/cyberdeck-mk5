//! The desk device's link as the host keeps it (docs/desk-device-spec.md 5.1):
//! `chatq-overlay.exe --device <data>`, a process of its own that holds the one
//! sealed session with the device. The host starts it when config.json's
//! `device` block says `on` and holds an `id` and a `key`, and tells it to go
//! as it tells the panel: its stdin, a pipe the host holds, closed, then
//! [panel::STOP_WAIT], then ended.
//!
//! This is not a second [panel::Panel]. The panel's fuse (3 starts in 10
//! minutes ends the host) is right for a window the whole overlay stands on,
//! and wrong here: a device that is unplugged, or a link that cannot take its
//! lock for a moment, must never cost the host. So a link that exits is started
//! again [FIRST] later, the wait doubling each time up to [MOST], and back to
//! [FIRST] once a run lasted [SETTLED]; nothing here ends the host.
//!
//! The host reads only the block's `on`, `id` and whether `key` holds a value,
//! at its start and at each `reload` verb: it never decrypts the key (the link
//! does), and `device` stays out of the typed config that overlay.json and its
//! vectors carry.

use super::panel::{self, PanelChild};
use crate::paths::user_home;
use chatq_core::fsx;
use chatq_core::time::Flavour;
use serde_json::Value;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The wait after the first exit.
pub const FIRST: Duration = Duration::from_secs(5);
/// The wait never grows past this.
pub const MOST: Duration = Duration::from_secs(300);
/// A run this long puts the wait back to [FIRST].
pub const SETTLED: Duration = Duration::from_secs(600);

/// What starts the link's process: the OS, or a test's stand-in.
pub type Spawn = Box<dyn Fn() -> io::Result<Box<dyn PanelChild>>>;

/// `^[a-z2-7]{10}$`: a device id (spec 5.5), here and in the link.
pub fn valid_id(id: &str) -> bool {
    id.len() == 10 && id.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'))
}

/// What config.json's `device` block asks of the host: no secret in it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Want {
    pub on: bool,
    pub id: String,
    /// `key.value` is a non-empty text (not whether it opens)
    pub key: bool,
}

impl Want {
    /// From the `device` block, if any: `on` is JSON `true` only.
    pub fn of(block: Option<&Value>) -> Want {
        let b = |k: &str| block.and_then(|b| b.get(k));
        Want {
            on: b("on") == Some(&Value::Bool(true)),
            id: b("id")
                .and_then(Value::as_str)
                .map(String::from)
                .unwrap_or_default(),
            key: b("key")
                .and_then(|k| k.get("value"))
                .and_then(Value::as_str)
                .is_some_and(|v| !v.is_empty()),
        }
    }

    /// Whether the link should run: on, a valid id, a key.
    pub fn runs(&self) -> bool {
        self.on && self.key && valid_id(&self.id)
    }
}

/// The want of the config.json at `config`; a missing or unreadable file is
/// off.
pub fn read_want(config: &Path, fl: Flavour) -> Want {
    let cfg = fsx::read_json(config, fl);
    Want::of(cfg.as_ref().and_then(|c| c.get("device")))
}

/// The OS's link: this exe as `--device <data>`, its stdin a pipe the host
/// holds, no window, no output, in the user's home.
pub fn os_spawn(exe: PathBuf, data: String) -> Spawn {
    Box::new(move || {
        use std::process::{Command, Stdio};
        let mut c = Command::new(&exe);
        // a trailing \ would escape the closing quote
        c.arg("--device")
            .arg(data.trim_end_matches('\\'))
            .current_dir(user_home())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW, as the panel's: a console child of a windowless
            // host would otherwise get a Windows Terminal tab each
            c.creation_flags(0x0800_0000);
        }
        Ok(Box::new(c.spawn()?))
    })
}

/// The link and what the host keeps of it.
pub struct Link<'a> {
    spawn: &'a Spawn,
    want: Want,
    child: Option<Box<dyn PanelChild>>,
    /// when the running child started
    since: Option<Instant>,
    /// the earliest next start; None is now
    retry: Option<Instant>,
    /// the wait after the next exit
    delay: Duration,
}

impl<'a> Link<'a> {
    pub fn new(spawn: &'a Spawn, want: Want) -> Link<'a> {
        Link {
            spawn,
            want,
            child: None,
            since: None,
            retry: None,
            delay: FIRST,
        }
    }

    /// One pass's look: an exit is said and schedules the next start, and a
    /// start that is due is made. Never returns anything that ends the host.
    pub fn look(&mut self, now: Instant, say: &mut dyn FnMut(String)) {
        if let Some(code) = self.child.as_mut().and_then(|c| c.exited()) {
            self.child = None;
            let ran = self
                .since
                .take()
                .map_or(Duration::ZERO, |s| now.saturating_duration_since(s));
            say(format!(
                "device: the link ended ({code}) after {} s",
                ran.as_secs()
            ));
            self.ended(ran, now);
        }
        if self.child.is_none() && self.want.runs() && self.retry.is_none_or(|t| now >= t) {
            self.start(now, say);
        }
    }

    /// config.json was read again. Off stops the link; another id stops it
    /// and starts the new one at once; on from off starts it at once. The same
    /// want does nothing (a link in its backoff keeps its wait).
    pub fn reload(&mut self, want: Want, now: Instant, say: &mut dyn FnMut(String)) {
        let was = std::mem::replace(&mut self.want, want);
        let now_runs = self.want.runs();
        if !now_runs {
            if self.child.is_some() {
                say("device: turned off - stopping the link".into());
            }
            self.stop();
            self.fresh();
        } else if !was.runs() || was.id != self.want.id {
            if self.child.is_some() {
                say("device: another device - stopping the link".into());
            }
            self.stop();
            self.fresh();
            self.start(now, say);
        }
    }

    /// Told to go ([panel::STOP_WAIT]), if one runs.
    pub fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            c.stop(panel::STOP_WAIT);
        }
        self.since = None;
    }

    /// A start that is not an exit's: no wait owed.
    fn fresh(&mut self) {
        self.retry = None;
        self.delay = FIRST;
    }

    fn start(&mut self, now: Instant, say: &mut dyn FnMut(String)) {
        match (self.spawn)() {
            Ok(c) => {
                say("device: the link started".into());
                self.child = Some(c);
                self.since = Some(now);
                self.retry = None;
            }
            Err(e) => {
                // an exit as far as the wait goes, with no run behind it
                say(format!("device: the link did not start: {e}"));
                self.ended(Duration::ZERO, now);
            }
        }
    }

    /// The wait before the next start, after an exit that ran `ran`.
    fn ended(&mut self, ran: Duration, now: Instant) {
        if ran >= SETTLED {
            self.delay = FIRST;
        }
        self.retry = Some(now + self.delay);
        self.delay = (self.delay * 2).min(MOST);
    }
}

#[cfg(test)]
mod tests {
    use super::super::panel::tests::Stub;
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone, Default)]
    struct Fake {
        child: Stub,
        starts: Rc<RefCell<u32>>,
        fail: Rc<RefCell<bool>>,
    }

    fn spawn_of(f: &Fake) -> Spawn {
        let f = f.clone();
        Box::new(move || {
            if *f.fail.borrow() {
                return Err(io::Error::other("no exe"));
            }
            *f.starts.borrow_mut() += 1;
            Ok(Box::new(f.child.clone()))
        })
    }

    fn on(id: &str) -> Want {
        Want {
            on: true,
            id: id.into(),
            key: true,
        }
    }

    const A: &str = "abcdefghij";
    const B: &str = "klmnopqrst";

    fn secs(t0: Instant, s: u64) -> Instant {
        t0 + Duration::from_secs(s)
    }

    fn quiet() -> impl FnMut(String) {
        |_| {}
    }

    #[test]
    fn want_reads_on_the_id_and_whether_there_is_a_key() {
        let w = |v: Value| Want::of(Some(&v));
        assert!(w(json!({"on": true, "id": A, "key": {"value": "ab", "protected": true}})).runs());
        // each of the three missing
        assert!(!w(json!({"on": false, "id": A, "key": {"value": "ab"}})).runs());
        assert!(!w(json!({"on": "true", "id": A, "key": {"value": "ab"}})).runs());
        assert!(!w(json!({"on": true, "key": {"value": "ab"}})).runs());
        assert!(!w(json!({"on": true, "id": "ABCDEFGHIJ", "key": {"value": "ab"}})).runs());
        assert!(!w(json!({"on": true, "id": "abcdefghi1", "key": {"value": "ab"}})).runs());
        assert!(!w(json!({"on": true, "id": A})).runs());
        assert!(!w(json!({"on": true, "id": A, "key": {"value": ""}})).runs());
        assert!(!w(json!({"on": true, "id": A, "key": "ab"})).runs());
        assert!(!Want::of(None).runs());
        // the key's text is never kept
        assert_eq!(
            w(json!({"on": true, "id": A, "key": {"value": "ab"}})),
            on(A)
        );
    }

    #[test]
    fn a_config_file_is_read_as_a_want() {
        let dir = crate::host::test_data().join("device-want");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("config.json");
        assert_eq!(read_want(&p, Flavour::Core), Want::default());
        std::fs::write(
            &p,
            json!({"device": {"on": true, "id": A, "key": {"value": "ab"}}}).to_string(),
        )
        .unwrap();
        assert!(read_want(&p, Flavour::Core).runs());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_exit_is_started_again_5_s_on_then_doubling_to_5_minutes() {
        let f = Fake::default();
        let s = spawn_of(&f);
        let mut l = Link::new(&s, on(A));
        let t0 = Instant::now();
        l.look(t0, &mut quiet());
        assert_eq!(*f.starts.borrow(), 1);
        let mut t = t0;
        // the waits after each exit: 5, 10, 20, 40, 80, 160, 300, 300
        for (n, wait) in [5u64, 10, 20, 40, 80, 160, 300, 300]
            .into_iter()
            .enumerate()
        {
            *f.child.exit.borrow_mut() = Some(1);
            t += Duration::from_secs(1);
            l.look(t, &mut quiet());
            // not before the wait is up
            l.look(t + Duration::from_secs(wait - 1), &mut quiet());
            assert_eq!(*f.starts.borrow(), 1 + n as u32, "wait {wait}");
            t += Duration::from_secs(wait);
            l.look(t, &mut quiet());
            assert_eq!(*f.starts.borrow(), 2 + n as u32, "wait {wait}");
        }
    }

    #[test]
    fn a_run_of_10_minutes_puts_the_wait_back_to_5_s() {
        let f = Fake::default();
        let s = spawn_of(&f);
        let mut l = Link::new(&s, on(A));
        let t0 = Instant::now();
        l.look(t0, &mut quiet());
        // three quick exits: the wait is 40 s by now
        let mut t = t0;
        for wait in [5u64, 10, 20] {
            *f.child.exit.borrow_mut() = Some(1);
            t += Duration::from_secs(1);
            l.look(t, &mut quiet());
            t += Duration::from_secs(wait);
            l.look(t, &mut quiet());
        }
        assert_eq!(*f.starts.borrow(), 4);
        // it runs 10 minutes, then ends: 5 s, not 40
        t += SETTLED;
        *f.child.exit.borrow_mut() = Some(0);
        l.look(t, &mut quiet());
        l.look(secs(t, 4), &mut quiet());
        assert_eq!(*f.starts.borrow(), 4);
        l.look(secs(t, 5), &mut quiet());
        assert_eq!(*f.starts.borrow(), 5);
    }

    #[test]
    fn a_start_that_fails_counts_as_an_exit_and_nothing_ends_the_host() {
        let f = Fake::default();
        *f.fail.borrow_mut() = true;
        let s = spawn_of(&f);
        let mut l = Link::new(&s, on(A));
        let t0 = Instant::now();
        let mut said = Vec::new();
        l.look(t0, &mut |m| said.push(m));
        assert!(said.iter().any(|m| m.contains("did not start")), "{said:?}");
        // 5 s, then 10 s: the failures back off like exits
        l.look(secs(t0, 4), &mut quiet());
        l.look(secs(t0, 5), &mut quiet());
        l.look(secs(t0, 14), &mut quiet());
        assert_eq!(*f.starts.borrow(), 0);
        *f.fail.borrow_mut() = false;
        l.look(secs(t0, 15), &mut quiet());
        assert_eq!(*f.starts.borrow(), 1);
        // look returns nothing: there is no path to a host end
    }

    #[test]
    fn a_reload_turns_the_link_off_changes_its_device_or_leaves_it() {
        let f = Fake::default();
        let s = spawn_of(&f);
        let mut l = Link::new(&s, on(A));
        let t0 = Instant::now();
        l.look(t0, &mut quiet());
        assert_eq!(*f.starts.borrow(), 1);
        // the same want: nothing
        l.reload(on(A), t0, &mut quiet());
        assert_eq!((*f.starts.borrow(), *f.child.stopped.borrow()), (1, 0));
        // another id: stopped and started at once
        l.reload(on(B), t0, &mut quiet());
        assert_eq!((*f.starts.borrow(), *f.child.stopped.borrow()), (2, 1));
        // off: stopped, and not started again by a look
        l.reload(Want::default(), t0, &mut quiet());
        assert_eq!(*f.child.stopped.borrow(), 2);
        l.look(secs(t0, 100), &mut quiet());
        assert_eq!(*f.starts.borrow(), 2);
        // on again: at once, with no wait owed
        l.reload(on(B), secs(t0, 101), &mut quiet());
        assert_eq!(*f.starts.borrow(), 3);
    }

    #[test]
    fn a_link_that_was_never_wanted_is_never_started() {
        let f = Fake::default();
        let s = spawn_of(&f);
        let mut l = Link::new(&s, Want::default());
        l.look(Instant::now(), &mut quiet());
        assert_eq!(*f.starts.borrow(), 0);
        // stop with nothing running is quiet
        l.stop();
        assert_eq!(*f.child.stopped.borrow(), 0);
    }

    #[test]
    fn a_host_stop_tells_the_link_to_go() {
        let f = Fake::default();
        let s = spawn_of(&f);
        let mut l = Link::new(&s, on(A));
        l.look(Instant::now(), &mut quiet());
        l.stop();
        assert_eq!(*f.child.stopped.borrow(), 1);
    }
}
