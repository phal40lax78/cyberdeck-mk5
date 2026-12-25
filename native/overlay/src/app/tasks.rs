// What the panel asks of a VS Code task: stop it, take it out of its queue,
// go on with or clear a held queue, show it, mark one that ended read, or
// open its window's list of tasks to queue another.
// Each is written to data/task-request (collect's tasks::ask), which the
// task's own window answers by what it then does: the row changes or goes.
// Till then the row's mark is a wheel (App::wheel); with no change in LATE,
// the foot says so. Nothing here reaches the code that deletes a chat.

use std::time::{Duration, Instant};

use chatq_overlay_collect::tasks;
use serde_json::Value;
use slint::TimerMode;

use super::{App, SaidSlot, made_up, with_app};
use crate::hud::folder_key;
use crate::model::{self, eq, s};
use crate::selflog;

/// A window answers within a second, and the host reads the tasks every 2.
const LATE: Duration = Duration::from_secs(5);
/// How long the foot says what came of it.
const SAY: Duration = Duration::from_secs(6);

/// An ask not answered yet: the row's key, the row's look as it was, and
/// when it is late.
pub(super) struct Asked {
    key: String,
    was: String,
    late: Instant,
}

/// What an answer changes of a row.
pub(super) fn look_of(row: &Value) -> String {
    format!("{} {}", s(row, "status"), s(row, "stateWords"))
}

impl App {
    /// Delete on a task's row: a running one is stopped, a queued one leaves
    /// its queue, a held queue is cleared, one that ended is read. The row
    /// stays until its window has done it.
    pub(super) fn task_delete(&mut self, key: &str) {
        let act = match self.row_of(key) {
            Some(r) if model::task_held(r) => "clear",
            Some(r) if model::task_ended(r) => "read",
            _ => "stop",
        };
        self.close_open();
        self.task_ask(key, act);
    }

    /// `act` asked of the window of the row of `key`.
    pub(super) fn task_ask(&mut self, key: &str, act: &str) {
        let Some(was) = self.row_of(key).map(look_of) else {
            return;
        };
        if !self.task_send(key, act) {
            return;
        }
        self.task_asked.retain(|a| !eq(&a.key, key));
        self.task_asked.push(Asked {
            key: key.to_string(),
            was,
            late: Instant::now() + LATE,
        });
        self.task_wait();
        self.redraw();
        self.wake();
    }

    /// The timer on the oldest ask, each window having its own time.
    fn task_wait(&mut self) {
        let Some(a) = self.task_asked.first() else {
            self.task_timer.stop();
            return;
        };
        let left = a.late.saturating_duration_since(Instant::now());
        self.task_timer.start(TimerMode::SingleShot, left, || {
            with_app(|a| a.task_late(Instant::now()));
        });
    }

    /// Its window to the front, and there the task's own terminal; one that
    /// ended is read by it.
    pub(super) fn task_show(&mut self, row: &Value) {
        let key = s(row, "key");
        if self.opening.is_some() {
            self.task_say(&key, "a moment - an open is running", "WAIT");
        } else if self.task_send(&key, "show") {
            self.raise_named(&s(row, "window"), &s(row, "cwd"));
        }
    }

    /// The open VS Code window with the folder of `row`, as (name, folder);
    /// the first the host lists, of two with it.
    pub(super) fn window_on(&self, row: &Value) -> Option<(String, String)> {
        let key = folder_key(&s(row, "cwd"));
        model::list(model::get(&self.snap, "ui")?, "windows")
            .into_iter()
            .find(|w| !key.is_empty() && folder_key(&s(w, "cwd")) == key)
            .map(|w| (s(w, "window"), s(w, "cwd")))
    }

    /// Queue a task...: the row's window to the front with VS Code's list
    /// of tasks open. The list is the answer.
    pub(super) fn task_queue(&mut self, key: &str) {
        let Some(row) = self.row_of(key).cloned() else {
            return;
        };
        if self.opening.is_some() {
            self.task_say(key, "a moment - an open is running", "WAIT");
        } else if model::row_task(&row) {
            if self.task_send(key, "queue") {
                self.raise_named(&s(&row, "window"), &s(&row, "cwd"));
            }
        } else if let Some((window, cwd)) = self.window_on(&row) {
            let sent = tasks::ask_queue(&self.data, &window, &cwd);
            if self.task_sent(key, "queue", sent) {
                self.raise_named(&window, &cwd);
            }
        } else {
            self.task_say(key, "its folder has no VS Code window open", "NO WINDOW");
        }
    }

    /// `act` written for the window of a task's row.
    fn task_send(&mut self, key: &str, act: &str) -> bool {
        if made_up(key) {
            return false; // a scene's row is no window's
        }
        let sent = tasks::ask(&self.data, key, act);
        self.task_sent(key, act, sent)
    }

    /// Whether the request was written; where it could not be, said.
    fn task_sent(&mut self, key: &str, act: &str, sent: std::io::Result<()>) -> bool {
        match sent {
            Ok(()) => {
                selflog::line(&format!("ui: task {act} asked: {key}"));
                true
            }
            Err(e) => {
                selflog::line(&format!("ui: task {act} not asked: {key}: {e}"));
                self.task_say(key, "VS Code could not be asked", "NOT ASKED");
                false
            }
        }
    }

    /// A new snapshot: an ask whose row changed or went is answered.
    pub(super) fn task_answered(&mut self) {
        let mut asked = std::mem::take(&mut self.task_asked);
        let n = asked.len();
        asked.retain(|a| self.row_of(&a.key).map(look_of).as_ref() == Some(&a.was));
        self.task_asked = asked;
        if self.task_asked.len() != n {
            self.task_wait();
        }
    }

    /// No change in LATE: the wheel stops, and the foot says why.
    pub(super) fn task_late(&mut self, now: Instant) {
        while self.task_asked.first().is_some_and(|a| a.late <= now) {
            let a = self.task_asked.remove(0);
            selflog::line(&format!("ui: task: no answer: {}", a.key));
            self.task_say(&a.key, "its VS Code window did not answer", "NO ANSWER");
        }
        self.task_wait();
        self.redraw();
    }

    fn task_say(&mut self, key: &str, what: &str, word: &str) {
        let title = self.row_of(key).map(|r| s(r, "title")).unwrap_or_default();
        self.put_said(SaidSlot {
            id: String::new(),
            said: crate::panel::Said {
                kind: "task".into(),
                tone: "warn".into(),
                text: format!("'{}': {what}", model::format_title(&title, 40)),
                about: key.into(),
                word: word.into(),
            },
            until: Instant::now() + SAY,
        });
        self.redraw();
    }

    /// The row the last ask waits on.
    pub(super) fn task_wheel(&self) -> Option<&str> {
        self.task_asked.last().map(|a| a.key.as_str())
    }

    /// Whether the row of `key` is a task's, and one Delete still has
    /// something to do for: not one stopping already, nor one whose window
    /// has not answered the last ask yet.
    pub(super) fn task_takes_delete(&self, key: &str) -> bool {
        self.row_of(key)
            .is_some_and(|r| model::row_task(r) && !model::t(r, "stopping"))
            && !self.task_waits(key)
    }

    /// Whether an ask of the row of `key` is not answered yet, nor late.
    pub(super) fn task_waits(&self, key: &str) -> bool {
        self.task_asked.iter().any(|a| eq(&a.key, key))
    }
}
