// The drive-file machinery the console and the Settings window share
// (docs/settings-window-spec.md 5.5): a test's file of lines read and taken
// away, a line split into its word and the rest, keys and typed text
// dispatched into Slint's own event path, the lines held behind a `wait`, and
// the `text <id>` readbacks in <data>/drive-text/. Each window keeps its own
// grammar (console/drive.rs, phone/drive.rs) and runs its own lines.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::fmt::Debug;
use std::hash::Hash;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use slint::SharedString;
use slint::platform::{Key, WindowEvent};

/// The drive file's lines, the file taken away: each trimmed, the BOM and the
/// empty ones gone. None where there is no file to read.
pub fn take(file: &Path) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(file).ok()?;
    let _ = std::fs::remove_file(file);
    Some(
        text.trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect(),
    )
}

/// `s` at its first space: what is before it and what follows, "" where there
/// is none.
pub fn split(s: &str) -> (&str, &str) {
    s.split_once(char::is_whitespace).unwrap_or((s, ""))
}

/// A drive line: its first word and what follows it.
#[derive(Clone, Copy)]
pub struct Line<'a> {
    pub word: &'a str,
    pub rest: &'a str,
}

impl<'a> Line<'a> {
    pub fn of(line: &'a str) -> Line<'a> {
        let (word, rest) = split(line.trim());
        Line {
            word,
            rest: rest.trim_start(),
        }
    }

    /// The rest, for a word that cannot do without it; `what` names it.
    pub fn one(&self, what: &str) -> Result<String, String> {
        if self.rest.is_empty() {
            Err(format!("{}: {what} is missing", self.word))
        } else {
            Ok(self.rest.to_string())
        }
    }

    /// What is wrong with a line whose word a grammar does not have.
    pub fn unknown(&self) -> String {
        if self.word.is_empty() {
            "an empty line".into()
        } else {
            format!("{:?} is not a drive word", self.word)
        }
    }
}

/// `clock +<s>`: the whole seconds a model's clock is moved on.
pub fn clock(rest: &str) -> Result<i64, String> {
    rest.strip_prefix('+')
        .and_then(|n| n.trim().parse::<i64>().ok())
        .filter(|n| *n >= 0)
        .ok_or_else(|| "clock: +<seconds> is wanted".to_string())
}

/// A key pressed and let go, control and shift held around it: (its text as
/// Slint takes it, control, shift).
pub fn press(w: &slint::Window, (text, ctrl, shift): (SharedString, bool, bool)) {
    let down = |k: Key| w.dispatch_event(WindowEvent::KeyPressed { text: k.into() });
    let up = |k: Key| w.dispatch_event(WindowEvent::KeyReleased { text: k.into() });
    if ctrl {
        down(Key::Control);
    }
    if shift {
        down(Key::Shift);
    }
    w.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    w.dispatch_event(WindowEvent::KeyReleased { text });
    if shift {
        up(Key::Shift);
    }
    if ctrl {
        up(Key::Control);
    }
}

/// Each character typed, as the keyboard's text reaches the box that has the
/// keys: Slint's own insertion, so `edited` runs per character.
pub fn type_text(w: &slint::Window, text: &str) {
    for c in text.chars() {
        let t: SharedString = c.into();
        w.dispatch_event(WindowEvent::KeyPressed { text: t.clone() });
        w.dispatch_event(WindowEvent::KeyReleased { text: t });
    }
}

/// How long a `wait` holds the lines behind it: past this it is let go and
/// said so (a test that waited for an answer that never comes must not hang
/// the run).
const WAIT_LIMIT: Duration = Duration::from_secs(60);

/// The lines read and not yet run, what they wait for and the answers that
/// came and no `wait` has taken. `L` is a window's parsed line, `U` what its
/// `wait` names.
pub struct Script<L, U> {
    lines: RefCell<VecDeque<L>>,
    waiting: Cell<Option<(U, Instant)>>,
    arrived: RefCell<HashMap<U, u32>>,
}

impl<L, U: Copy + Eq + Hash + Debug> Script<L, U> {
    pub fn new() -> Script<L, U> {
        Script {
            lines: RefCell::new(VecDeque::new()),
            waiting: Cell::new(None),
            arrived: RefCell::new(HashMap::new()),
        }
    }

    pub fn push(&self, line: L) {
        self.lines.borrow_mut().push_back(line);
    }

    /// An answer came: one more for a `wait` of its kind to take.
    pub fn arrive(&self, u: U) {
        *self.arrived.borrow_mut().entry(u).or_insert(0) += 1;
    }

    /// The lines after this one wait for an answer of `u`'s kind. Only one
    /// that comes from now on counts: those before (a first read, a timer's
    /// poll, an earlier op) are dropped. Nothing can arrive between the lines
    /// of one run, which holds the event loop.
    pub fn wait(&self, u: U) {
        self.arrived.borrow_mut().remove(&u);
        self.waiting.set(Some((u, Instant::now())));
    }

    /// The next line to run; None where there is none, or while a `wait` holds
    /// it. `note` is told of a `wait` given up on.
    pub fn next(&self, note: impl FnOnce(&str)) -> Option<L> {
        if let Some((u, since)) = self.waiting.get() {
            if !self.take_arrival(u) {
                if since.elapsed() <= WAIT_LIMIT {
                    return None;
                }
                note(&format!("wait {u:?}: nothing came in 60 s"));
            }
            self.waiting.set(None);
        }
        self.lines.borrow_mut().pop_front()
    }

    fn take_arrival(&self, u: U) -> bool {
        match self.arrived.borrow_mut().get_mut(&u) {
            Some(n) if *n > 0 => {
                *n -= 1;
                true
            }
            _ => false,
        }
    }
}

/// Whether `id` may name a readback's file: letters, digits, `-`, `_` and the
/// window's own `also`, so that no `text <id>` writes outside drive-text/.
pub fn name_ok(id: &str, also: &[char]) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || also.contains(&c))
}

fn dir(data: &Path) -> PathBuf {
    data.join("drive-text")
}

/// `<data>/drive-text/<name>.txt` written.
pub fn write_text(data: &Path, name: &str, text: &str) -> io::Result<()> {
    chatq_core::fsx::save_text(&dir(data).join(format!("{name}.txt")), text)
}

/// A line added to `<data>/drive-text/<file>`: what a drive could not act on.
pub fn note(data: &Path, file: &str, text: &str) {
    let dir = dir(data);
    let _ = std::fs::create_dir_all(&dir);
    let _ = chatq_core::fsx::append(&dir.join(file), &format!("{text}\n"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("kit-test")
            .join(format!("p{}", std::process::id()))
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_file_is_taken_without_its_bom_and_its_empty_lines() {
        let file = scratch("drive-take").join("drive.txt");
        assert_eq!(take(&file), None);
        std::fs::write(&file, "\u{feff}key esc\r\n\r\n  set a b  \r\n").unwrap();
        assert_eq!(take(&file), Some(vec!["key esc".into(), "set a b".into()]));
        assert!(!file.exists(), "read once");
    }

    #[test]
    fn a_line_splits_into_its_word_and_the_rest() {
        let l = Line::of("  set   a  b ");
        assert_eq!((l.word, l.rest), ("set", "a  b"));
        assert_eq!(split(l.rest), ("a", " b"));
        assert_eq!(l.one("the id"), Ok("a  b".into()));
        assert_eq!(
            Line::of("click").one("the id"),
            Err("click: the id is missing".into())
        );
        assert_eq!(
            Line::of("hover x").unknown(),
            r#""hover" is not a drive word"#
        );
        assert_eq!(Line::of("  ").unknown(), "an empty line");
        assert_eq!(clock("+61"), Ok(61));
        assert!(clock("61").is_err() && clock("+-3").is_err());
    }

    #[test]
    fn a_wait_holds_the_lines_until_an_answer_that_comes_after_it() {
        let s: Script<u8, u8> = Script::new();
        let next = || s.next(|_| panic!("no wait is given up on"));
        s.push(1);
        s.push(2);
        // an answer before the wait does not count
        s.arrive(9);
        assert_eq!(next(), Some(1));
        s.wait(9);
        assert_eq!(next(), None);
        s.arrive(8);
        assert_eq!(next(), None, "another kind's answer");
        s.arrive(9);
        assert_eq!(next(), Some(2));
        assert_eq!(next(), None);
    }

    #[test]
    fn a_readback_stays_in_drive_text() {
        for (id, also, ok) in [
            ("status-tone", &[][..], true),
            ("setup:hooks", &[':'][..], true),
            ("setup:hooks", &[][..], false),
            ("", &[':'][..], false),
            ("../x", &[':'][..], false),
            (r"a\b", &[':'][..], false),
        ] {
            assert_eq!(name_ok(id, also), ok, "{id:?}");
        }
        let data = scratch("drive-write");
        write_text(&data, "status", "a\nb").unwrap();
        note(&data, "x.log", "one");
        note(&data, "x.log", "two");
        let read = |f: &str| std::fs::read_to_string(data.join("drive-text").join(f)).unwrap();
        assert_eq!(read("status.txt"), "a\nb");
        assert_eq!(read("x.log"), "one\ntwo\n");
    }
}
