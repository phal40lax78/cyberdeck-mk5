// The next chat that needs you (nextHotkey, a project's title and the folded
// panel's marks): one walk over the chats waiting on the user, each opened as
// the chip's Open does. No Win32 here, so another platform has only the key to
// hook up.

use std::collections::HashSet;
use std::rc::Rc;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::{App, SaidSlot};
use crate::model::{self, Need, s};
use crate::{hud, panel};

/// A press this long after the last starts over, at the oldest wait.
const FRESH: Duration = Duration::from_secs(60);
/// The said line's time on the panel.
const SHOWN: Duration = Duration::from_secs(5);

/// A row's key and `since`: a chat that waits a second time counts as new.
type Mark = (String, i64);

/// Where the walk is, kept in memory alone.
#[derive(Default)]
pub(super) struct Cursor {
    visited: HashSet<Mark>,
    opened: Option<Mark>,
    pressed: Option<Instant>,
}

impl Cursor {
    /// No press has reached it (opening.rs's test).
    #[cfg(test)]
    pub(super) fn untouched(&self) -> bool {
        self.pressed.is_none() && self.visited.is_empty()
    }

    /// Which of `marks` this press opens: the first not yet visited, so a
    /// new wait comes next. All visited, the round starts again, past the
    /// one just opened where there is another. Only `marks` are forgotten
    /// for that: a title's walk over one folder leaves the rest of the
    /// round as it was.
    fn pick(&mut self, marks: &[Mark], now: Instant) -> Option<usize> {
        if self.pressed.is_some_and(|t| now.duration_since(t) >= FRESH) {
            self.visited.clear();
        }
        self.pressed = Some(now);
        let at = match marks.iter().position(|m| !self.visited.contains(m)) {
            Some(i) => i,
            None => {
                for m in marks {
                    self.visited.remove(m);
                }
                marks
                    .iter()
                    .position(|m| self.opened.as_ref() != Some(m))
                    .or((!marks.is_empty()).then_some(0))?
            }
        };
        self.visited.insert(marks[at].clone());
        self.opened = Some(marks[at].clone());
        Some(at)
    }
}

/// The chats that need the user, in the order the key takes them.
struct Candidates<'a> {
    open: Vec<&'a Value>,
    /// those with nothing to open, true for one that only finished
    blocked: Vec<(&'a Value, bool)>,
}

/// Waiting, then cut off, then finished and unread (model::need), each in the
/// snapshot's order.
fn candidates<'a>(rows: &[&'a Value]) -> Candidates<'a> {
    let (mut waiting, mut cut, mut done) = (Vec::new(), Vec::new(), Vec::new());
    for &row in rows {
        match model::need(row) {
            Some(Need::Waiting) => waiting.push((row, false)),
            Some(Need::Cut) => cut.push((row, false)),
            Some(Need::Unread) => done.push((row, true)),
            None => {}
        }
    }
    let mut found = Candidates {
        open: Vec::new(),
        blocked: Vec::new(),
    };
    for (row, finished) in waiting.into_iter().chain(cut).chain(done) {
        if model::row_openable(row) {
            found.open.push(row);
        } else {
            found.blocked.push((row, finished));
        }
    }
    found
}

/// What is said when the key has nothing it can open.
fn nothing_to_open(blocked: &[(&Value, bool)]) -> String {
    match blocked {
        [] => "No chat needs you.".into(),
        [(row, finished)] if model::row_in_vscode(row) => format!(
            "'{}' {} - it is open in VS Code.",
            model::format_title(&s(row, "title"), 40),
            if *finished {
                "has finished"
            } else {
                "needs you"
            }
        ),
        [(row, finished)] => format!(
            "'{}' {}, but it cannot be opened from here - it has no chat to open.",
            model::format_title(&s(row, "title"), 40),
            if *finished {
                "has finished"
            } else {
                "needs you"
            }
        ),
        _ => {
            let what = if blocked.iter().all(|b| b.1) {
                "have finished"
            } else {
                "need you"
            };
            format!(
                "{} chats {what}, but none can be opened from here.",
                blocked.len()
            )
        }
    }
}

impl App {
    /// One press of the key, or a click on the folded panel's marks.
    pub(super) fn next_chat(&mut self) {
        self.walk(None);
    }

    /// A click on a project's title: the key's walk over that folder's chats
    /// alone, `group` its `hud::new_key`. Nothing at all for a title with no
    /// chat that needs the user.
    pub(super) fn next_here(&mut self, group: &str) {
        self.walk(Some(group));
    }

    fn walk(&mut self, group: Option<&str>) {
        let snap = Rc::clone(&self.snap);
        // by the headings' own key, so what a "+N more" cut is there too
        let rows = match group {
            None => model::list(&snap, "rows"),
            Some(group) => hud::folder_groups(&snap)
                .into_iter()
                .find(|g| hud::new_key(&g.key) == group)
                .map_or_else(Vec::new, |g| g.rows),
        };
        if group.is_some() && model::most_urgent(&rows).is_none() {
            return;
        }
        // nothing advances while an open runs: the next press gets this one
        if self.opening.is_some() {
            let busy = "a moment - an open is running";
            self.chip.say(busy, "dim");
            self.next_say(busy);
            return;
        }
        if self.snap.is_null() {
            self.next_say("No chat list yet.");
            return;
        }
        let found = candidates(&rows);
        let marks: Vec<Mark> = found
            .open
            .iter()
            .map(|r| (s(r, "key"), model::n(r, "since")))
            .collect();
        match self.jump.pick(&marks, Instant::now()) {
            Some(i) => self.open_row(found.open[i]),
            None => self.next_say(&nothing_to_open(&found.blocked)),
        }
    }

    /// On the panel's said line, and as a balloon while the panel is hidden.
    fn next_say(&mut self, text: &str) {
        self.put_said(SaidSlot {
            id: String::new(),
            said: panel::Said {
                kind: "next".into(),
                tone: "dim".into(),
                text: text.into(),
                about: String::new(),
                word: String::new(),
            },
            until: Instant::now() + SHOWN,
        });
        if self.st.hidden || self.full_hidden {
            self.local_balloon(text, 5000, "Info");
        }
        self.redraw();
        self.wake();
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::app::test_app;

    fn said(a: &App) -> &str {
        a.said.as_ref().map_or("", |x| x.said.text.as_str())
    }

    /// The drive's line goes the chord's way, past the catch-all `queue key`.
    #[test]
    fn the_keys_drive_line_reaches_the_walk() {
        let mut a = test_app("next-drive");
        a.drive_line("hotkey next");
        assert_eq!(said(&a), "No chat list yet.");
    }

    #[test]
    fn a_balloon_says_it_only_while_the_panel_is_hidden() {
        let mut a = test_app("next-balloon");
        a.snap = Rc::new(json!({ "rows": [] }));
        a.next_chat();
        assert_eq!(said(&a), "No chat needs you.");
        assert_eq!(a.balloon.text, "");
        a.st.hidden = true;
        a.next_chat();
        assert_eq!(a.balloon.text, "No chat needs you.");
    }

    /// A title walks its own folder: one with nothing waiting does nothing,
    /// even while others wait, and one whose chats cannot be opened says
    /// why, as the key does.
    #[test]
    fn a_titles_click_walks_its_own_folder() {
        let mut a = test_app("next-title");
        a.snap = Rc::new(json!({ "rows": [
            { "key": "j:1", "kind": "job", "status": "needs-input", "title": "j", "cwd": "C:/w/api" },
            { "key": "s:1", "kind": "session", "status": "idle", "cwd": "C:/w/web" },
        ] }));
        let groups: Vec<String> = hud::folder_groups(&a.snap)
            .iter()
            .map(|g| hud::new_key(&g.key))
            .collect();
        assert_eq!(groups.len(), 2);
        let key = |cwd: &str| {
            let groups = hud::folder_groups(&a.snap);
            let g = groups.iter().find(|g| s(g.rows[0], "cwd") == cwd).unwrap();
            hud::new_key(&g.key)
        };
        let (api, web) = (key("C:/w/api"), key("C:/w/web"));
        a.next_here(&web);
        a.next_here("new:gone");
        assert_eq!(said(&a), "");
        a.next_here(&api);
        assert_eq!(
            said(&a),
            "'j' needs you, but it cannot be opened from here - it has no chat to open."
        );
        assert!(a.opening.is_none());
    }

    #[test]
    fn several_blocked_chats_are_counted() {
        let row = json!({ "title": "t" });
        assert_eq!(
            nothing_to_open(&[(&row, false), (&row, true)]),
            "2 chats need you, but none can be opened from here."
        );
        assert_eq!(
            nothing_to_open(&[(&row, true), (&row, true)]),
            "2 chats have finished, but none can be opened from here."
        );
    }

    fn chat(key: &str, status: &str, unread: bool) -> Value {
        json!({ "key": key, "kind": "session", "provider": "claude", "status": status,
                "sessionId": "0b5c1a52-7a07-4a51-9b55-1c2a3f4e5d6c", "cwd": "C:/w",
                "unread": unread, "title": key })
    }

    #[test]
    fn waiting_comes_first_then_cut_off_then_unread() {
        let mut armed = chat("armed", "cutoff", false);
        armed["auto"] = json!({ "state": "armed" });
        let mut queued = chat("queued", "cutoff", false);
        queued["job"] = json!({ "state": "queued" });
        let rows = [
            chat("done", "idle", true),
            chat("seen", "idle", false),
            chat("cut", "cutoff", false),
            armed,
            queued,
            chat("wait", "waiting", false),
            chat("demo:1", "waiting", false),
            json!({ "key": "task", "kind": "task", "status": "waiting" }),
            json!({ "key": "j:1", "kind": "job", "status": "needs-input", "title": "j" }),
        ];
        let list: Vec<&Value> = rows.iter().collect();
        let found = candidates(&list);
        let keys: Vec<String> = found.open.iter().map(|r| s(r, "key")).collect();
        assert_eq!(keys, ["wait", "cut", "done"]);
        let blocked: Vec<String> = found.blocked.iter().map(|b| s(b.0, "key")).collect();
        assert_eq!(blocked, ["j:1"]);
        assert_eq!(
            nothing_to_open(&found.blocked),
            "'j' needs you, but it cannot be opened from here - it has no chat to open."
        );
        assert_eq!(nothing_to_open(&[]), "No chat needs you.");
    }

    #[test]
    fn a_blocked_chat_open_in_vs_code_is_said_to_be_there() {
        let mut row = chat("Fix it", "waiting", false);
        row["provider"] = json!("codex");
        row["where"] = json!("vscode");
        let found = candidates(&[&row]);
        assert!(found.open.is_empty());
        assert_eq!(
            nothing_to_open(&found.blocked),
            "'Fix it' needs you - it is open in VS Code."
        );
    }

    #[test]
    fn presses_walk_the_list_and_start_over() {
        let m = |k: &str, since: i64| (k.to_string(), since);
        let (a, b, new) = (m("a", 1), m("b", 2), m("c", 3));
        let mut c = Cursor::default();
        let t = Instant::now();
        assert_eq!(c.pick(&[], t), None);
        let two = [a.clone(), b.clone()];
        assert_eq!(c.pick(&two, t), Some(0));
        assert_eq!(c.pick(&two, t), Some(1));
        // a new wait jumps the round
        assert_eq!(c.pick(&[a.clone(), b.clone(), new], t), Some(2));
        assert_eq!(c.pick(&two, t), Some(0));
        // the same chat waiting again is new
        assert_eq!(c.pick(&[a.clone(), m("b", 9)], t), Some(1));
        assert_eq!(c.pick(std::slice::from_ref(&a), t), Some(0));
        assert_eq!(c.pick(std::slice::from_ref(&a), t), Some(0));
        assert_eq!(c.pick(&two, t + FRESH), Some(0));
    }

    /// A title's walk over its own chats starting again forgets no other:
    /// the key's round goes on with the one it had not reached.
    #[test]
    fn a_folders_round_starting_again_keeps_the_rest_of_the_round() {
        let m = |k: &str| (k.to_string(), 1);
        let all = [m("a"), m("b"), m("c")];
        let mut c = Cursor::default();
        let t = Instant::now();
        assert_eq!(c.pick(&all, t), Some(0));
        assert_eq!(c.pick(&all, t), Some(1));
        assert_eq!(c.pick(&all[..1], t), Some(0));
        assert_eq!(c.pick(&all, t), Some(2));
    }
}
