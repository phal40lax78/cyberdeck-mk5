// CHATQ_CONSOLE_DRIVE (docs/console-slint-spec.md 5): a test's lines, read by
// the console itself and acted on through Slint's own `dispatch_event`,
// setters and callbacks, never through the real keyboard or mouse. The
// grammar is parsed here, pure; the console runs each [Drive] (mod.rs,
// Shell::drive). tests/m9/console-loopback.ps1 is its writer, on the pattern
// of the panel's CHATQ_PANEL_DRIVE ([App::drive_poll](native/overlay/src/app/pointer.rs)).
// What it shares with the Settings window's drive is kit/drive.rs.

use crate::kit::drive::{Line, split};
use slint::platform::Key;

/// A pointer event a drive line names: the left button, down, moved or up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ptr {
    Down,
    Move,
    Up,
}

/// A key a drive line names, as Slint is dispatched it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    CtrlEnter,
    Esc,
    CtrlV,
    Tab,
    ShiftTab,
    Up,
    Down,
    Enter,
    Space,
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    CtrlA,
    CtrlZ,
    CtrlY,
}

const MAC: bool = cfg!(target_os = "macos");

impl Press {
    /// The key's text as Slint takes it, and the modifiers held for it:
    /// (control, shift).
    pub fn keys(self) -> (slint::SharedString, bool, bool) {
        match self {
            Press::CtrlEnter => (Key::Return.into(), true, false),
            Press::Esc => (Key::Escape.into(), false, false),
            Press::CtrlV => ("v".into(), true, false),
            Press::Tab => (Key::Tab.into(), false, false),
            Press::ShiftTab => (Key::Backtab.into(), false, true),
            Press::Up => (Key::UpArrow.into(), false, false),
            Press::Down => (Key::DownArrow.into(), false, false),
            Press::Enter => (Key::Return.into(), false, false),
            Press::Space => (" ".into(), false, false),
            Press::Backspace => (Key::Backspace.into(), false, false),
            Press::Delete => (Key::Delete.into(), false, false),
            Press::Left => (Key::LeftArrow.into(), false, false),
            Press::Right => (Key::RightArrow.into(), false, false),
            // a Mac's line start and end are Command with an arrow, and
            // Slint's Control is Command there; plain Home and End move no
            // cursor
            Press::Home if MAC => (Key::LeftArrow.into(), true, false),
            Press::End if MAC => (Key::RightArrow.into(), true, false),
            Press::Home => (Key::Home.into(), false, false),
            Press::End => (Key::End.into(), false, false),
            Press::CtrlA => ("a".into(), true, false),
            Press::CtrlZ => ("z".into(), true, false),
            // redo: Ctrl+Y is Windows's alone
            Press::CtrlY if MAC => ("z".into(), true, true),
            Press::CtrlY => ("y".into(), true, false),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Drive {
    /// `set <field> <text>`: a text box's text, as typed whole (the rest of
    /// the line, spaces and all, may be empty)
    Set { field: String, text: String },
    /// `click <id>`: the element's press, as its `TouchArea` runs it
    Click(String),
    /// `key <name>`: ctrl+enter, esc, ctrl+v, tab, shift+tab, up, down, enter,
    /// space, backspace, delete, left, right, home, end, ctrl+a, ctrl+z,
    /// ctrl+y (the edit keys of the box that has the keys; delete, with the
    /// chat list or the queue holding the keys, is a click on the bin of its
    /// cursor line or of the picked job)
    Key(Press),
    /// `type <text>`: each character a key typed into the box that has the
    /// keys, as the keyboard's text arrives (an IME's finished syllable
    /// arrives the same way); the line is trimmed, so a space at its ends is
    /// `key space`
    Type(String),
    /// `focus <box>`: the keys given to prompt, folder, when, search or name
    Focus(String),
    /// `pick <key>`: a chat picked by its snapshot key
    Pick(String),
    /// `send <json>`: a Send composed from the chat picked and the json's
    /// own fields (send.rs `send_drive`)
    Send(String),
    /// `panic`: the console fails, as a bug would end it
    Panic,
    /// `drop <path>`: a file or folder dropped on the window
    Drop(String),
    /// `clip <seam file>`: what a paste finds on the clipboard
    Clip(String),
    /// `dialog <path>|hold|cancel|real`: what the folder dialog answers, that
    /// it stays up (held, until a path or cancel answers it), that it is
    /// cancelled, or the real dialog again (compose.rs `dialog_drive`)
    Dialog(String),
    /// `text <id>`: the element's text written to data/drive-text/<id>.txt
    Text(String),
    /// `pointer down|move|up <x> <y>`: the left button, at the window's point
    /// in logical pixels, dispatched into Slint's own pointer path, as a
    /// mouse's
    Pointer { kind: Ptr, x: i32, y: i32 },
    /// `dclick <x> <y>`: down, up, down, up at the point, within the
    /// double-click time
    DoubleClick { x: i32, y: i32 },
    /// `hit <x> <y>`: what `WM_NCHITTEST` answers at the window's point in
    /// pixels, asked of the real window as a message, the answer written as
    /// `text hit`
    Hit { x: i32, y: i32 },
    /// `dark yes|no|real`: whether Windows is dark for the theme `system`
    /// (yes, no), or what Windows says (real)
    Dark(Option<bool>),
}

/// One drive line, or what is wrong with it.
pub fn parse(line: &str) -> Result<Drive, String> {
    let line = Line::of(line);
    let Line { word, rest } = line;
    let one = |what: &str| line.one(what);
    let point = |what: &str| -> Result<(i32, i32), String> {
        let mut n = what.split_whitespace().map(str::parse::<i32>);
        match (n.next(), n.next(), n.next()) {
            (Some(Ok(x)), Some(Ok(y)), None) => Ok((x, y)),
            _ => Err(format!("{word}: two whole numbers, x and y, are wanted")),
        }
    };
    match word {
        "set" => {
            let (field, text) = split(rest);
            if field.is_empty() {
                return Err("set: the field is missing".into());
            }
            Ok(Drive::Set {
                field: field.into(),
                text: text.into(),
            })
        }
        "click" => Ok(Drive::Click(one("the id")?)),
        "key" => Ok(Drive::Key(match rest {
            "ctrl+enter" => Press::CtrlEnter,
            "esc" => Press::Esc,
            "ctrl+v" => Press::CtrlV,
            "tab" => Press::Tab,
            "shift+tab" => Press::ShiftTab,
            "up" => Press::Up,
            "down" => Press::Down,
            "enter" => Press::Enter,
            "space" => Press::Space,
            "backspace" => Press::Backspace,
            "delete" => Press::Delete,
            "left" => Press::Left,
            "right" => Press::Right,
            "home" => Press::Home,
            "end" => Press::End,
            "ctrl+a" => Press::CtrlA,
            "ctrl+z" => Press::CtrlZ,
            "ctrl+y" => Press::CtrlY,
            other => return Err(format!("key: {other:?} is not a key it knows")),
        })),
        "type" => Ok(Drive::Type(one("the text")?)),
        "focus" => Ok(Drive::Focus(one("the box")?)),
        "pick" => Ok(Drive::Pick(one("the key")?)),
        "send" => Ok(Drive::Send(one("the json")?)),
        "panic" => Ok(Drive::Panic),
        "drop" => Ok(Drive::Drop(one("the path")?)),
        "clip" => Ok(Drive::Clip(one("the file")?)),
        "dialog" => Ok(Drive::Dialog(one("the path, hold, cancel or real")?)),
        "text" => Ok(Drive::Text(one("the id")?)),
        "pointer" => {
            let (kind, at) = split(rest);
            let kind = match kind {
                "down" => Ptr::Down,
                "move" => Ptr::Move,
                "up" => Ptr::Up,
                other => return Err(format!("pointer: {other:?} is not down, move or up")),
            };
            point(at).map(|(x, y)| Drive::Pointer { kind, x, y })
        }
        "dclick" => point(rest).map(|(x, y)| Drive::DoubleClick { x, y }),
        "hit" => point(rest).map(|(x, y)| Drive::Hit { x, y }),
        "dark" => Ok(Drive::Dark(match rest {
            "yes" => Some(true),
            "no" => Some(false),
            "real" => None,
            other => return Err(format!("dark: {other:?} is not yes, no or real")),
        })),
        _ => Err(line.unknown()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(f: &str, t: &str) -> Drive {
        Drive::Set {
            field: f.into(),
            text: t.into(),
        }
    }

    #[test]
    fn every_word_of_the_grammar_parses() {
        assert_eq!(
            parse("set prompt hello  world "),
            Ok(set("prompt", "hello  world"))
        );
        assert_eq!(parse("set search"), Ok(set("search", "")));
        assert_eq!(parse("click leave"), Ok(Drive::Click("leave".into())));
        assert_eq!(
            parse("type 한글 abc  d"),
            Ok(Drive::Type("한글 abc  d".into()))
        );
        assert_eq!(parse("focus name"), Ok(Drive::Focus("name".into())));
        assert_eq!(parse("pick s:abc-1"), Ok(Drive::Pick("s:abc-1".into())));
        assert_eq!(
            parse(r#"send {"prompt":"a b","when":"in"}"#),
            Ok(Drive::Send(r#"{"prompt":"a b","when":"in"}"#.into()))
        );
        assert_eq!(parse("panic"), Ok(Drive::Panic));
        assert_eq!(
            parse(r"drop C:\a b\c.txt"),
            Ok(Drive::Drop(r"C:\a b\c.txt".into()))
        );
        assert_eq!(parse("clip seam.txt"), Ok(Drive::Clip("seam.txt".into())));
        assert_eq!(parse("dialog hold"), Ok(Drive::Dialog("hold".into())));
        assert_eq!(parse("text status"), Ok(Drive::Text("status".into())));
        for (line, kind) in [
            ("pointer down 640 17", Ptr::Down),
            ("pointer move -4 0", Ptr::Move),
            ("pointer up 1 2", Ptr::Up),
        ] {
            let (x, y) = match kind {
                Ptr::Down => (640, 17),
                Ptr::Move => (-4, 0),
                Ptr::Up => (1, 2),
            };
            assert_eq!(parse(line), Ok(Drive::Pointer { kind, x, y }), "{line}");
        }
        assert_eq!(
            parse("dclick 300 12"),
            Ok(Drive::DoubleClick { x: 300, y: 12 })
        );
        assert_eq!(parse("hit 979 679"), Ok(Drive::Hit { x: 979, y: 679 }));
        assert_eq!(parse("dark yes"), Ok(Drive::Dark(Some(true))));
        assert_eq!(parse("dark no"), Ok(Drive::Dark(Some(false))));
        assert_eq!(parse("dark real"), Ok(Drive::Dark(None)));
    }

    #[test]
    fn each_key_is_one_the_spec_names_and_shift_tab_holds_shift() {
        for (name, press) in [
            ("ctrl+enter", Press::CtrlEnter),
            ("esc", Press::Esc),
            ("ctrl+v", Press::CtrlV),
            ("tab", Press::Tab),
            ("shift+tab", Press::ShiftTab),
            ("up", Press::Up),
            ("down", Press::Down),
            ("enter", Press::Enter),
            ("space", Press::Space),
            ("backspace", Press::Backspace),
            ("delete", Press::Delete),
            ("left", Press::Left),
            ("right", Press::Right),
            ("home", Press::Home),
            ("end", Press::End),
            ("ctrl+a", Press::CtrlA),
            ("ctrl+z", Press::CtrlZ),
            ("ctrl+y", Press::CtrlY),
        ] {
            assert_eq!(
                parse(&format!("key {name}")),
                Ok(Drive::Key(press)),
                "{name}"
            );
        }
        assert!(parse("key f5").is_err());
        let (_, ctrl, shift) = Press::ShiftTab.keys();
        assert!(!ctrl && shift);
        let (_, ctrl, shift) = Press::CtrlEnter.keys();
        assert!(ctrl && !shift);
        let (text, ctrl, _) = Press::CtrlA.keys();
        assert!(ctrl && text == "a");
    }

    #[test]
    fn a_line_that_is_not_the_grammar_says_what_is_wrong() {
        for bad in [
            "",
            "   ",
            "click",
            "set",
            "pick",
            "send",
            "type",
            "focus",
            "text",
            "hover x",
            "dialog",
            "pointer",
            "pointer sideways 1 2",
            "pointer down 1",
            "pointer down 1 2 3",
            "pointer down a b",
            "dclick 1",
            "hit",
            "dark maybe",
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }
}
