// The chip's open (Invoke-ChatOverlayOpen, Update-ChatOverlayOpen,
// Start-ChatOverlayRaise and Update-ChatOverlayRaise of the WPF overlay):
// the child started at the user's click, after
// VS Code's own processes are let take the front (open::grant); its end
// waited for 60 s at most, looked at every POLL;
// the chat's VS Code window brought to the front as its end asks
// (open.rs), looked for every POLL too. How it went goes to the
// host as `opened <key> <code> <look>` (or late, nostart), which
// says it - a balloon and the panel's line (Get-ChatOverlayOpenSay) - and
// takes the chat's unread dot. Logged as the WPF overlay logs it: in ASCII,
// never a window's title.
// Unless CHATQ_OPEN=ps the child is a thread (open_native.rs) that runs the
// open in-process and sends Judged (the request is written: the window is
// looked for from now, while `code -n` still runs), then Done; a Fallback,
// sent only before anything is written, starts the PowerShell child after all.
// The row's wheel (App::wheel) turns until the window is found and raised
// (look front or behind), not until `code -n` returns 2 to 4 s later; the
// open itself still waits for its Done, whose code is the final one, and a
// click in that tail is let go by open_row, which says "a moment - an open
// is running" on the chip (an answer wait makes the tail up to 10 s). With no window
// found the wheel turns until Done, as the PowerShell child's does.
// A new, empty chat tab (App::new_chat) is the same thread with `Opening.new`:
// always native, its window raised by `code -n` alone (look none, no
// start_raise), and a Fallback ends it as `nostart` (no PowerShell twin).
// Deferred: DEFERRED.md "The unread dot lives in the overlay's memory"

use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use chatq_overlay_collect::chip::{ChipIn, Step};
use serde_json::Value;

use slint::TimerMode;

use super::{App, with_app};
use crate::model::{self, s};
use crate::{open, open_native, selflog};

/// How long an open's child is waited for.
const WAIT: Duration = Duration::from_secs(60);
/// An open's child, then its window, looked at this often: the tick's
/// second left the window up to a second behind the child's end, and a
/// new window a second behind each look.
const POLL: Duration = Duration::from_millis(100);

/// What an open waits on: the PowerShell child, or the native worker's steps.
enum Kid {
    Ps(open::Child),
    Native(Receiver<Step>),
}

pub(super) struct Opening {
    kid: Kid,
    at: Instant,
    pub(super) key: String,
    sid: String,
    sid8: String,
    /// the chat's folder; the pull's tests read it (pointer.rs)
    pub(super) cwd: String,
    title: String,
    front: isize,
    /// the window's look so far, once the native open has said `Judged`
    look: Option<&'static str>,
    /// a new chat's open (`new_chat`): `sid` is empty, and `sid8` says `new`
    /// in the log in its place
    new: bool,
    /// a terminal's open (another provider's chat), which like a new chat's
    /// has no PowerShell twin
    terminal: bool,
}

impl Opening {
    /// The window is found and raised: the open is only waiting on `code -n`.
    fn raised(&self) -> bool {
        matches!(self.look, Some("front" | "behind"))
    }
}

/// An end's window looked for: by its folder, or by the name its tab says.
pub(super) struct Raise {
    sid8: String,
    cwd: String,
    name: String,
    was_front: isize,
    /// the click, for the ms its raise took from it
    clicked: Instant,
    until: Instant,
    profiles: Vec<String>,
}

impl App {
    /// The chip's open clicked: one at a time.
    pub(super) fn open_row(&mut self, row: &Value) {
        if self.opening.is_some() {
            self.chip.say("a moment - an open is running", "dim");
            return;
        }
        self.raise = None;
        let (key, cwd, title, sid) = (
            s(row, "key"),
            s(row, "cwd"),
            s(row, "title"),
            s(row, "sessionId"),
        );
        let front = open::foreground();
        open::grant(&open::code_pids());
        let sid8: String = sid.chars().take(8).collect();
        let at = Instant::now();
        // a Codex chat's watch row: its job's watch tab, native whatever
        // CHATQ_OPEN says (open_native::wanted_for)
        let watch_job = model::row_watch_job(row);
        let pids = model::row_terminal_pids(row);
        let terminal = !pids.is_empty();
        let kid = if open_native::wanted_for(&watch_job, &pids) {
            selflog::line(&format!("open: {sid8} native"));
            Kid::Native(open_native::start(ChipIn {
                sid: sid.clone(),
                cwd: cwd.clone(),
                title: title.clone(),
                config_dir: self.host.claude_home.clone(),
                data: self.data.clone(),
                watch_job,
                pids,
            }))
        } else {
            let Some(child) = self.ps_child(&sid, &cwd, &title) else {
                selflog::line("open: its child did not start");
                self.cmd(&format!("opened {key} nostart"));
                return;
            };
            selflog::line(&format!("open: {sid8}"));
            Kid::Ps(child)
        };
        // no "opening 'title'" said line: Skippy already says it; and no
        // word on the chip: the row's own mark turns into a wheel until the
        // open ends or its window is raised, hovered or not (panel::Input's
        // opening, App::frame, App::wheel);
        // a `click again` said before the click goes
        self.chip.say("", "dim");
        self.opening = Some(Opening {
            kid,
            at,
            key,
            sid,
            sid8,
            cwd,
            title,
            front,
            look: None,
            new: false,
            terminal,
        });
        self.open_timer
            .start(TimerMode::Repeated, POLL, || with_app(|a| a.open_poll()));
        self.redraw();
        self.wake();
    }

    /// A new, empty chat tab in the window on `cwd` (`key` is the "+" or the
    /// "(new chat)" row's synthetic one, `hud::new_key`): one open at a time,
    /// as `open_row`. Always native, even with `CHATQ_OPEN=ps`, because
    /// PowerShell has no twin of it (open_native::start_new).
    pub(super) fn new_chat(&mut self, cwd: &str, key: &str) {
        if self.opening.is_some() {
            self.chip.say("a moment - an open is running", "dim");
            return;
        }
        self.raise = None;
        open::grant(&open::code_pids());
        selflog::line("open: new native");
        let kid = Kid::Native(open_native::start_new(ChipIn {
            sid: String::new(),
            cwd: cwd.to_string(),
            title: String::new(),
            config_dir: self.host.claude_home.clone(),
            data: self.data.clone(),
            watch_job: String::new(),
            pids: Vec::new(),
        }));
        self.chip.say("", "dim");
        self.opening = Some(Opening {
            kid,
            at: Instant::now(),
            key: key.to_string(),
            sid: String::new(),
            sid8: "new".into(),
            cwd: cwd.to_string(),
            title: String::new(),
            front: 0,
            look: None,
            new: true,
            terminal: false,
        });
        self.open_timer
            .start(TimerMode::Repeated, POLL, || with_app(|a| a.open_poll()));
        self.redraw();
        self.wake();
    }

    /// The VS Code window named `name` brought to the front, looked for as an
    /// open's is: for a task's row, which has no chat to open. By name, as
    /// the title of a window with several folders holds none of them.
    pub(super) fn raise_named(&mut self, name: &str, cwd: &str) {
        open::grant(&open::code_pids());
        self.raise = Some(Raise {
            sid8: "task".into(),
            cwd: cwd.to_string(),
            name: name.to_string(),
            was_front: open::foreground(),
            clicked: Instant::now(),
            until: Instant::now() + Duration::from_secs(1),
            profiles: open::profiles(),
        });
        self.open_timer
            .start(TimerMode::Repeated, POLL, || with_app(|a| a.open_poll()));
    }

    /// The row a wheel turns on: the open's, until its window is raised, or
    /// a task's until its window has done what was asked (App::task_ask).
    pub(super) fn wheel(&self) -> Option<&str> {
        self.opening
            .as_ref()
            .filter(|o| !o.raised())
            .map(|o| o.key.as_str())
            .or_else(|| self.task_wheel())
    }

    /// The row Character view's wheel turns on: only a new chat's open has
    /// one, on its "(new chat)" row (a chat's own row there draws none, its
    /// state is on the chip). None on a folded list, which has no such row.
    pub(super) fn quest_wheel(&self) -> Option<&str> {
        self.opening
            .as_ref()
            .filter(|o| o.new && !o.raised() && !self.st.collapsed)
            .map(|o| o.key.as_str())
    }

    /// The hidden PowerShell child that runs Show-ChatFresh for a chat.
    fn ps_child(&self, sid: &str, cwd: &str, title: &str) -> Option<open::Child> {
        let cmd = open::command(
            &self.host.script,
            sid,
            cwd,
            title,
            &self.host.claude_home,
            &open::env_now(),
        );
        open::spawn(&self.host.script, &cmd)
    }

    /// Every POLL while an open's child runs or its window is looked for:
    /// the child's end taken at once (open_tick), else one more look for
    /// the window (raise_tick). Stops itself with neither left.
    fn open_poll(&mut self) {
        match self.opening.as_ref().map(|o| &o.kid) {
            Some(Kid::Ps(c)) if c.exited().is_some() => self.open_tick(),
            Some(Kid::Ps(_)) => {}
            Some(Kid::Native(_)) => self.native_poll(),
            None => self.raise_tick(),
        }
        if self.opening.is_none() && self.raise.is_none() {
            self.open_timer.stop();
        }
    }

    /// Update-ChatOverlayOpen, every tick.
    pub(super) fn open_tick(&mut self) {
        let Some(o) = self.opening.as_ref() else {
            self.raise_tick();
            return;
        };
        // a native open's end comes as a step (native_poll); here it only
        // waits, and is let go of at WAIT
        let code = match &o.kid {
            Kid::Ps(c) => c.exited(),
            Kid::Native(_) => None,
        };
        if code.is_none() && o.at.elapsed() < WAIT {
            return;
        }
        let Some(o) = self.opening.take() else { return };
        match code {
            Some(code) => {
                // the child's ms: its PowerShell's start and Show-ChatFresh's
                // steps, which watcher.log's `show (chip)` line splits
                selflog::line(&format!(
                    "open: {} ended {code} after {} ms",
                    o.sid8,
                    o.at.elapsed().as_millis()
                ));
                let look = self.start_raise(&o, code);
                self.cmd(&format!("opened {} {code} {look}", o.key));
            }
            None => {
                selflog::line(&format!(
                    "open: {} no answer after 60 s - stopped waiting",
                    o.sid8
                ));
                self.cmd(&format!("opened {} late", o.key));
            }
        }
        self.chip.say("", "dim");
        self.hide_chip();
        self.redraw();
    }

    /// What the native open has sent since the last POLL: the window looked
    /// for as `Judged` says, its end as `Done`, or the PowerShell child after
    /// a `Fallback`. A worker that went without a `Done` ended with 1.
    pub(super) fn native_poll(&mut self) {
        // not raise_tick: until `opened`, the look found is the open's own
        if let Some(r) = self.raise.as_mut() {
            // no time-out while `code -n` runs: the child's look began
            // only once it returned, so a slow cold start was still caught
            r.until = r.until.max(Instant::now() + Duration::from_secs(1));
            let look = self.update_raise();
            if look != "looking"
                && let Some(o) = self.opening.as_mut()
            {
                o.look = Some(look);
                if o.raised() {
                    self.redraw();
                }
            }
        }
        loop {
            let step = match self.opening.as_ref().map(|o| &o.kid) {
                Some(Kid::Native(rx)) => rx.try_recv(),
                _ => return,
            };
            match step {
                Ok(Step::Judged(c)) => self.native_judged(c),
                Ok(Step::Done(c)) => return self.native_done(c),
                Ok(Step::Fallback(why)) => return self.native_fallback(&why),
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => return self.native_done(1),
            }
        }
    }

    /// The request is written and `code -n` is about to run: the window is
    /// looked for from here, as an end of this code would.
    fn native_judged(&mut self, code: i64) {
        let Some(mut o) = self.opening.take() else {
            return;
        };
        selflog::line(&format!(
            "open: {} judged {code} after {} ms",
            o.sid8,
            o.at.elapsed().as_millis()
        ));
        // a new chat's window is raised by `code -n` itself: a plan would look
        // for a window the extension may not have yet (and for 40 and 41 raise
        // the front for 5 s)
        o.look = Some(if o.new {
            "none"
        } else {
            self.start_raise(&o, code)
        });
        let raised = o.raised();
        self.opening = Some(o);
        if raised {
            self.redraw();
        }
    }

    /// The native open's end: today's exit of the child, with the look the
    /// window has by now.
    fn native_done(&mut self, code: i64) {
        let Some(o) = self.opening.take() else { return };
        selflog::line(&format!(
            "open: {} ended {code} after {} ms",
            o.sid8,
            o.at.elapsed().as_millis()
        ));
        // a window already found keeps its look; else the final code's plan
        // starts now, as the child's did once it ended (40-43 look once)
        let look = match o.look {
            _ if o.new => "none",
            Some(seen @ ("front" | "behind")) => seen,
            _ => self.start_raise(&o, code),
        };
        self.cmd(&format!("opened {} {code} {look}", o.key));
        self.open_end();
    }

    /// Native cannot answer, and wrote nothing: the PowerShell child opens it.
    fn native_fallback(&mut self, why: &str) {
        let Some(mut o) = self.opening.take() else {
            return;
        };
        selflog::line(&format!("open: {} native fell back - {why}", o.sid8));
        if o.new || o.terminal {
            // no PowerShell twin: Show-ChatFresh with an empty session id
            // would be a different open, and it has no Copilot CLI chat
            self.cmd(&format!("opened {} nostart", o.key));
            self.open_end();
            return;
        }
        match self.ps_child(&o.sid, &o.cwd, &o.title) {
            Some(child) => {
                o.kid = Kid::Ps(child);
                self.opening = Some(o);
            }
            None => {
                selflog::line("open: its child did not start");
                self.cmd(&format!("opened {} nostart", o.key));
                self.open_end();
            }
        }
    }

    /// An open's end: its line cleared, the chip put away.
    fn open_end(&mut self) {
        self.chip.say("", "dim");
        self.hide_chip();
        self.redraw();
    }

    /// Start-ChatOverlayRaise: an end's window looked for, where its plan
    /// asks - front, behind, none, or looking.
    fn start_raise(&mut self, o: &Opening, code: i64) -> &'static str {
        self.raise = None;
        let Some(plan) = model::raise_plan(code) else {
            return "none";
        };
        let mut name = String::new();
        if plan.by_name {
            name = self
                .host
                .tabs
                .iter()
                .find(|(sid, _)| *sid == o.sid)
                .map(|(_, w)| w.clone())
                .unwrap_or_default();
            if name.is_empty() {
                selflog::line(&format!(
                    "open: {} to the front: its window has other folders, and no tab of it is listed - left as it is",
                    o.sid8
                ));
                return "none";
            }
        }
        self.raise = Some(Raise {
            sid8: o.sid8.clone(),
            cwd: o.cwd.clone(),
            name,
            was_front: o.front,
            clicked: o.at,
            until: Instant::now() + Duration::from_secs(plan.seconds.max(0) as u64),
            profiles: open::profiles(),
        });
        self.update_raise()
    }

    /// Update-ChatOverlayRaise: one look for the window.
    fn update_raise(&mut self) -> &'static str {
        let Some(r) = self.raise.as_ref() else {
            return "none";
        };
        let windows = open::windows(&open::code_pids());
        let Some(h) = model::select_window(&r.cwd, &windows, &r.profiles, &r.name) else {
            if Instant::now() < r.until {
                return "looking";
            }
            let of = if r.name.is_empty() {
                "on its folder"
            } else {
                "of its name"
            };
            selflog::line(&format!(
                "open: {} to the front: no one VS Code window {of} - left to VS Code, {} ms after the click",
                r.sid8,
                r.clicked.elapsed().as_millis()
            ));
            self.raise = None;
            return "none";
        };
        let Some(r) = self.raise.take() else {
            return "none";
        };
        let x = open::raise(h, r.was_front);
        let how: Vec<&str> = [(x.restored, "restored"), (x.joined, "joined")]
            .into_iter()
            .filter(|(on, _)| *on)
            .map(|(_, w)| w)
            .collect();
        let mut line = format!(
            "open: {} to the front: {}",
            r.sid8,
            if x.front { "in front" } else { "still behind" }
        );
        if !how.is_empty() {
            line += &format!(" ({})", how.join(", "));
        }
        if let Some(why) = x.why {
            line += &format!(" - {why}");
        }
        line += &format!(", {} ms after the click", r.clicked.elapsed().as_millis());
        selflog::line(&line);
        if x.front { "front" } else { "behind" }
    }

    /// With no child, a window still looked for: one more look. One found
    /// but left behind is only logged: an open that worked has said so
    /// already, and behind is no warning (says::open_say).
    fn raise_tick(&mut self) {
        if self.raise.is_some() {
            self.update_raise();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Sender, channel};

    use super::*;
    use crate::app::test_app;

    /// An open waiting on a channel the test holds the other end of.
    fn native(a: &mut App) -> Sender<Step> {
        let (tx, rx) = channel();
        a.opening = Some(Opening {
            kid: Kid::Native(rx),
            at: Instant::now(),
            key: "s:one".into(),
            sid: "aaaaaaaa-0000-4000-8000-000000000001".into(),
            sid8: "aaaaaaaa".into(),
            cwd: r"C:\no\such\folder-open-native".into(),
            title: "a chat".into(),
            front: 0,
            look: None,
            new: false,
            terminal: false,
        });
        tx
    }

    /// A new chat's open on a channel the test holds the other end of: what
    /// `new_chat` leaves, less its thread (which would run the real `code`).
    fn native_new(a: &mut App) -> Sender<Step> {
        let tx = native(a);
        let o = a.opening.as_mut().unwrap();
        o.key = "new:abc123def456".into();
        o.sid = String::new();
        o.sid8 = "new".into();
        o.title = String::new();
        o.new = true;
        tx
    }

    /// The `opened` lines the host was sent, less their time.
    fn opened(a: &App) -> Vec<String> {
        std::fs::read_to_string(a.data.join("overlay-cmd"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once(' ').map(|(_, v)| v.to_string()))
            .filter(|v| v.starts_with("opened "))
            .collect()
    }

    /// The next-chat key during an open: nothing is opened, and the chat it
    /// would have taken is still the next press's.
    #[test]
    fn the_next_chat_key_waits_for_a_running_open() {
        let mut a = test_app("open-native-next");
        let _tx = native(&mut a);
        a.snap = std::rc::Rc::new(serde_json::json!({ "rows": [{
            "key": "s:two", "kind": "session", "provider": "claude", "status": "waiting",
            "sessionId": "0b5c1a52-7a07-4a51-9b55-1c2a3f4e5d6c", "cwd": "C:/w",
        }] }));
        a.next_chat();
        assert!(a.jump.untouched());
        assert_eq!(a.opening.as_ref().map(|o| o.key.as_str()), Some("s:one"));
        assert!(opened(&a).is_empty());
    }

    #[test]
    fn a_native_open_that_ends_with_no_window_asked_says_opened_once() {
        let mut a = test_app("open-native-done");
        let tx = native(&mut a);
        tx.send(Step::Done(30)).unwrap();
        a.native_poll();
        a.native_poll();
        assert!(a.opening.is_none());
        assert_eq!(opened(&a), ["opened s:one 30 none"]);
    }

    #[test]
    fn a_native_open_judged_then_done_looks_for_the_window_and_says_opened_once() {
        let mut a = test_app("open-native-judged");
        let tx = native(&mut a);
        tx.send(Step::Judged(0)).unwrap();
        a.native_poll();
        // asked for, not found: still looked for, and nothing said yet
        assert!(a.opening.is_some() && a.raise.is_some());
        assert!(opened(&a).is_empty());
        tx.send(Step::Done(0)).unwrap();
        a.native_poll();
        assert!(a.opening.is_none());
        assert_eq!(opened(&a), ["opened s:one 0 looking"]);
        // the look goes on after the end
        assert!(a.raise.is_some());
    }

    #[test]
    fn a_slow_code_does_not_end_the_look_before_done() {
        let mut a = test_app("open-native-slow");
        let tx = native(&mut a);
        tx.send(Step::Judged(0)).unwrap();
        a.native_poll();
        // the 5 s plan run out while `code -n` still runs
        a.raise.as_mut().unwrap().until = Instant::now() - Duration::from_secs(1);
        a.native_poll();
        assert!(a.raise.is_some());
        assert_eq!(a.opening.as_ref().and_then(|o| o.look), Some("looking"));
        tx.send(Step::Done(0)).unwrap();
        a.native_poll();
        assert_eq!(opened(&a), ["opened s:one 0 looking"]);
    }

    #[test]
    fn the_wheel_turns_until_the_window_is_raised_not_until_done() {
        let mut a = test_app("open-native-wheel");
        let tx = native(&mut a);
        assert_eq!(a.wheel(), Some("s:one"));
        assert_eq!(
            a.quest_wheel(),
            None,
            "Character view draws a chat's own none"
        );
        // judged, the window not found yet: the wheel still turns
        tx.send(Step::Judged(0)).unwrap();
        a.native_poll();
        assert_eq!(a.wheel(), Some("s:one"));
        // found and raised, as native_poll's look has it: the wheel is off,
        // the open still waits for its Done
        for look in ["front", "behind"] {
            a.opening.as_mut().unwrap().look = Some(look);
            assert!(a.wheel().is_none(), "{look}");
            assert!(a.opening.is_some() && opened(&a).is_empty());
        }
        // a click in the tail is let go of: one open at a time, and said
        let row = serde_json::json!({ "key": "s:two", "sessionId": "bbbbbbbb-0000-4000-8000-000000000002" });
        a.open_row(&row);
        assert_eq!(a.opening.as_ref().map(|o| o.key.as_str()), Some("s:one"));
        assert_eq!(
            a.chip.hint,
            ("a moment - an open is running".to_string(), "dim")
        );
        tx.send(Step::Done(0)).unwrap();
        a.native_poll();
        a.native_poll();
        assert!(a.opening.is_none() && a.wheel().is_none());
        assert_eq!(opened(&a), ["opened s:one 0 behind"]);
    }

    #[test]
    fn with_no_window_found_the_wheel_turns_until_done() {
        let mut a = test_app("open-native-wheel-none");
        let tx = native(&mut a);
        tx.send(Step::Judged(0)).unwrap();
        a.native_poll();
        for look in [None, Some("looking"), Some("none")] {
            a.opening.as_mut().unwrap().look = look;
            assert_eq!(a.wheel(), Some("s:one"), "{look:?}");
        }
        tx.send(Step::Done(0)).unwrap();
        a.native_poll();
        assert!(a.wheel().is_none());
    }

    #[test]
    fn a_failed_code_after_judged_looks_once_as_the_child_did() {
        let mut a = test_app("open-native-41");
        let tx = native(&mut a);
        tx.send(Step::Judged(0)).unwrap();
        a.native_poll();
        tx.send(Step::Done(41)).unwrap();
        a.native_poll();
        assert_eq!(opened(&a), ["opened s:one 41 none"]);
        assert!(a.raise.is_none());
    }

    #[test]
    fn a_worker_that_goes_without_a_done_ends_the_open_with_1() {
        let mut a = test_app("open-native-gone");
        drop(native(&mut a));
        a.native_poll();
        assert_eq!(opened(&a), ["opened s:one 1 none"]);
    }

    #[test]
    fn a_fallback_whose_child_does_not_start_says_nostart() {
        let mut a = test_app("open-native-nostart");
        let tx = native(&mut a);
        tx.send(Step::Fallback("no transcript".into())).unwrap();
        a.native_poll();
        assert!(a.opening.is_none());
        assert_eq!(opened(&a), ["opened s:one nostart"]);
    }

    /// A terminal's open (a Copilot CLI chat) has no PowerShell twin: a
    /// fallback says `nostart`, though a script is there to start.
    #[test]
    fn a_terminals_fallback_starts_no_powershell() {
        let mut a = test_app("open-native-terminal-fallback");
        let script = a.data.join("chatq.ps1");
        std::fs::write(&script, "").unwrap();
        a.host.script = script.to_string_lossy().into_owned();
        let tx = native(&mut a);
        if let Some(o) = a.opening.as_mut() {
            o.terminal = true;
        }
        tx.send(Step::Fallback("thread".into())).unwrap();
        a.native_poll();
        assert!(a.opening.is_none());
        assert_eq!(opened(&a), ["opened s:one nostart"]);
    }

    /// A new chat is judged with no look planned and ended with `none`, for any
    /// code: `code -n` raised the window already, and `raise_plan` would
    /// otherwise look 5 s for a front even after 40 and 41.
    #[test]
    fn a_new_open_is_judged_without_a_raise_and_done_says_none() {
        for code in [0, 24, 27, 40, 41, 50] {
            let mut a = test_app(&format!("open-native-new-{code}"));
            let tx = native_new(&mut a);
            tx.send(Step::Judged(0)).unwrap();
            a.native_poll();
            assert!(a.raise.is_none(), "{code}");
            assert_eq!(a.opening.as_ref().and_then(|o| o.look), Some("none"));
            // not raised: the wheel turns until Done
            assert_eq!(a.wheel(), Some("new:abc123def456"));
            assert_eq!(a.quest_wheel(), Some("new:abc123def456"));
            assert!(opened(&a).is_empty());
            tx.send(Step::Done(code)).unwrap();
            a.native_poll();
            assert!(a.opening.is_none() && a.raise.is_none(), "{code}");
            assert_eq!(opened(&a), [format!("opened new:abc123def456 {code} none")]);
        }
    }

    /// With no `Judged` (an end before the write, such as 50) the end plans no
    /// raise either.
    #[test]
    fn a_new_open_done_without_judged_plans_no_raise() {
        for code in [0, 40, 41, 50] {
            let mut a = test_app(&format!("open-native-new-bare-{code}"));
            let tx = native_new(&mut a);
            tx.send(Step::Done(code)).unwrap();
            a.native_poll();
            assert!(a.raise.is_none(), "{code}");
            assert_eq!(opened(&a), [format!("opened new:abc123def456 {code} none")]);
        }
    }

    /// A fallback of a new open says `nostart` and starts no child, though a
    /// script is there that a chat's fallback would start.
    #[test]
    fn a_new_opens_fallback_says_nostart_and_starts_no_powershell() {
        let mut a = test_app("open-native-new-fallback");
        let script = a.data.join("chatq.ps1");
        std::fs::write(&script, "").unwrap();
        a.host.script = script.to_string_lossy().into_owned();
        let tx = native_new(&mut a);
        tx.send(Step::Fallback("panic".into())).unwrap();
        a.native_poll();
        assert!(a.opening.is_none());
        assert_eq!(opened(&a), ["opened new:abc123def456 nostart"]);
    }

    #[test]
    fn a_new_chat_click_in_the_tail_of_an_open_is_let_go_of() {
        let mut a = test_app("open-native-new-busy");
        let _tx = native(&mut a);
        a.new_chat(r"C:\no\such\folder-open-native", "new:abc123def456");
        assert_eq!(a.opening.as_ref().map(|o| o.key.as_str()), Some("s:one"));
        assert_eq!(
            a.chip.hint,
            ("a moment - an open is running".to_string(), "dim")
        );
    }

    #[test]
    fn a_fallback_starts_the_powershell_child_and_says_nothing_yet() {
        let mut a = test_app("open-native-fallback");
        // a script that is there, so the child starts (and ends at once,
        // Show-ChatFresh being unknown to it)
        let script = a.data.join("chatq.ps1");
        std::fs::write(&script, "").unwrap();
        a.host.script = script.to_string_lossy().into_owned();
        let tx = native(&mut a);
        tx.send(Step::Fallback("no transcript".into())).unwrap();
        a.native_poll();
        let o = a.opening.as_ref().expect("the open goes on");
        assert!(matches!(o.kid, Kid::Ps(_)));
        assert!(opened(&a).is_empty());
    }
}
