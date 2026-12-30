//! `chatqd console-box`: the input box of a Copilot CLI open in a terminal,
//! read and typed into. Copilot CLI has no other way in for a chat at rest:
//! its hooks run in a turn, and it answers no other program. Windows only: a
//! console can be joined there by the pid of a program on it, its screen read
//! and keys put in its input, whatever window shows it and with none brought to
//! the front.
//! Deferred: DEFERRED.md "An idle Codex or Copilot CLI chat"
//!
//! `console-box --pid N [--type]`, the prompt on stdin, is a process of its
//! own: a program is on one console, and what is on one ends with it, so
//! neither the watcher nor a run ever joins another's. Its exit code says how
//! it went ([Typed]).
//!
//! The prompt goes in as one paste (bracketed, so its line breaks are text),
//! is read back from the screen, and only then sent with Enter. Nothing is
//! typed while the user is: the box must be empty on two looks and the PC's
//! last input some seconds old.

/// What became of a prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Typed {
    Sent,
    /// not a key went in
    Not,
    /// it may be in the box, not sent
    Left,
}

/// Whether a prompt is plain text in the box: not a command, a shell line, a
/// task for GitHub's agent or the help, by its first character, and with no
/// character that is a key of its own.
pub fn typable(prompt: &str) -> bool {
    !prompt.trim_start().starts_with(['/', '!', '&', '?'])
        && !prompt
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
}

#[cfg(not(windows))]
pub use other::{ready, run, type_in};
#[cfg(windows)]
pub use win::{ready, run, type_in};

#[cfg(not(windows))]
mod other {
    use super::Typed;
    use std::process::ExitCode;

    pub fn ready(_pid: u32) -> bool {
        false
    }

    pub fn type_in(_pid: u32, _prompt: &str) -> Typed {
        Typed::Not
    }

    pub fn run(_args: &[String]) -> ExitCode {
        ExitCode::from(crate::USAGE)
    }
}

/// What is in the input box on a screen: the lines between its last two
/// rules, of which the first begins with the box's mark. None where the box is
/// not there: a question, an approval or a menu is in its place.
#[cfg(any(windows, test))]
fn box_of(screen: &[String]) -> Option<String> {
    let rule = |l: &String| {
        let l = l.trim();
        l.chars().count() >= 20 && l.chars().all(|c| c == '─')
    };
    let end = screen.iter().rposition(rule)?;
    let start = screen[..end].iter().rposition(rule)?;
    let text = screen[start + 1..end].join("\n");
    Some(text.trim_start().strip_prefix('❯')?.trim().to_string())
}

/// Whether the box holds the prompt: its end, as a long one scrolls, by the
/// letters and digits alone, as a console shows some other characters its own
/// way; or the mark that stands for a paste of many lines.
#[cfg(any(windows, test))]
fn holds(text: &str, prompt: &str) -> bool {
    let plain = |s: &str| -> Vec<char> { s.chars().filter(|c| c.is_alphanumeric()).collect() };
    if text.contains("[Paste #") {
        return true;
    }
    let want = plain(prompt);
    let want = &want[want.len().saturating_sub(40)..];
    !text.is_empty() && plain(text).ends_with(want)
}

#[cfg(windows)]
mod win {
    use super::{Typed, box_of, holds, typable};
    use crate::USAGE;
    use crate::seams::Seams;
    use chatq_core::idle;
    use chatq_core::time::Flavour;
    use std::fs::{File, OpenOptions};
    use std::io::{Read, Write};
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, ExitCode, Stdio};
    use std::thread::sleep;
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Console::{
        AttachConsole, CONSOLE_SCREEN_BUFFER_INFO, COORD, FreeConsole, GetConsoleScreenBufferInfo,
        INPUT_RECORD, INPUT_RECORD_0, KEY_EVENT, KEY_EVENT_RECORD, KEY_EVENT_RECORD_0,
        ReadConsoleOutputCharacterW, SetConsoleCtrlHandler, WriteConsoleInputW,
    };

    /// How long the process is given: it reads a screen and waits for one.
    const LIMIT: Duration = Duration::from_secs(15);
    /// How long nobody has touched the PC's keyboard or mouse.
    const HANDS_OFF: f64 = 2.0;

    /// Whether the box of the Copilot CLI `pid` is empty and nobody is typing.
    pub fn ready(pid: u32) -> bool {
        ask(pid, None) == Some(0)
    }

    /// The prompt typed into its box and sent.
    pub fn type_in(pid: u32, prompt: &str) -> Typed {
        match ask(pid, Some(prompt)) {
            Some(0) => Typed::Sent,
            // it did not start, or refused before the first key
            Some(1 | 64) => Typed::Not,
            _ => Typed::Left,
        }
    }

    /// `console-box`'s exit code, None where it was ended.
    fn ask(pid: u32, prompt: Option<&str>) -> Option<i32> {
        const DETACHED_PROCESS: u32 = 0x8;
        let Ok(mut child) = std::env::current_exe().and_then(|exe| {
            Command::new(exe)
                .args(["console-box", "--pid", &pid.to_string()])
                .args(prompt.map(|_| "--type"))
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(DETACHED_PROCESS)
                .spawn()
        }) else {
            return Some(1);
        };
        if let Some(mut to) = child.stdin.take() {
            let _ = to.write_all(prompt.unwrap_or_default().as_bytes());
        }
        let since = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(s)) => return s.code(),
                Ok(None) if since.elapsed() < LIMIT => sleep(Duration::from_millis(20)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
    }

    /// `chatqd console-box`.
    pub fn run(args: &[String]) -> ExitCode {
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let (pid, ty) = match words[..] {
            ["--pid", pid] => (pid, false),
            ["--pid", pid, "--type"] => (pid, true),
            _ => return ExitCode::from(USAGE),
        };
        let Ok(pid) = pid.parse() else {
            return ExitCode::from(USAGE);
        };
        let mut prompt = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut prompt);
        let prompt = String::from_utf8_lossy(&prompt);
        let done = match Console::join(pid) {
            Some(c) if ty => c.type_in(&prompt),
            Some(c) if c.ready() => Typed::Sent,
            _ => Typed::Not,
        };
        ExitCode::from(match done {
            Typed::Sent => 0,
            Typed::Not => 1,
            Typed::Left => 2,
        })
    }

    /// The console another program is on.
    struct Console {
        keys: File,
        screen: File,
    }

    fn handle(f: &File) -> HANDLE {
        HANDLE(f.as_raw_handle())
    }

    impl Console {
        /// This process put on the console of `pid`, for the rest of its life.
        fn join(pid: u32) -> Option<Console> {
            // SAFETY: they take no pointer; the handler is none, which has
            // this process pass over a Ctrl+C typed there.
            unsafe {
                let _ = FreeConsole();
                let _ = SetConsoleCtrlHandler(None, true);
                AttachConsole(pid).ok()?;
            }
            let open = |name| OpenOptions::new().read(true).write(true).open(name).ok();
            Some(Console {
                keys: open("CONIN$")?,
                screen: open("CONOUT$")?,
            })
        }

        /// The lines its window shows.
        fn lines(&self) -> Option<Vec<String>> {
            let mut i = CONSOLE_SCREEN_BUFFER_INFO::default();
            // SAFETY: `i` is the call's to fill.
            unsafe { GetConsoleScreenBufferInfo(handle(&self.screen), &raw mut i) }.ok()?;
            let w = i.srWindow;
            let width = usize::try_from(w.Right - w.Left + 1).ok()?;
            (w.Top..=w.Bottom)
                .map(|y| {
                    let mut line = vec![0u16; width];
                    let mut n = 0;
                    let at = COORD { X: w.Left, Y: y };
                    // SAFETY: the call writes no more than `line` holds.
                    unsafe {
                        ReadConsoleOutputCharacterW(handle(&self.screen), &mut line, at, &raw mut n)
                    }
                    .ok()?;
                    let text = String::from_utf16_lossy(&line[..n as usize]);
                    Some(text.replace('\0', ""))
                })
                .collect()
        }

        fn text(&self) -> Option<String> {
            box_of(&self.lines()?)
        }

        /// The box is empty on two looks, and nobody is typing.
        fn ready(&self) -> bool {
            let empty = || self.text().is_some_and(|t| t.is_empty());
            let idle = Seams::load()
                .idle_seconds
                .or_else(|| idle::seconds(Flavour::Core));
            idle.is_some_and(|s| s >= HANDS_OFF) && empty() && {
                sleep(Duration::from_millis(300));
                empty()
            }
        }

        fn type_in(&self, prompt: &str) -> Typed {
            let prompt = prompt.replace("\r\n", "\n");
            let prompt = prompt.trim();
            if prompt.is_empty() || !typable(prompt) || !self.ready() {
                return Typed::Not;
            }
            // the space closes the list that a last word with an @ opens
            if !self.keys(&format!("\x1b[200~{prompt} \x1b[201~")) {
                return Typed::Left;
            }
            let since = Instant::now();
            while !self.text().is_some_and(|t| holds(&t, prompt)) {
                if since.elapsed() > Duration::from_secs(4) {
                    return Typed::Left;
                }
                sleep(Duration::from_millis(100));
            }
            // an Enter read with the paste would be a line break of it
            sleep(Duration::from_millis(200));
            if self.text().is_some_and(|t| holds(&t, prompt)) && self.keys("\r") {
                Typed::Sent
            } else {
                Typed::Left
            }
        }

        /// The text as key presses, all of it or false.
        fn keys(&self, text: &str) -> bool {
            let records: Vec<INPUT_RECORD> = text
                .encode_utf16()
                .flat_map(|unit| [true, false].map(|down| key(unit, down)))
                .collect();
            records.chunks(512).all(|part| {
                let mut part = part;
                while !part.is_empty() {
                    let mut n = 0;
                    // SAFETY: both borrows outlive the call.
                    let went = unsafe { WriteConsoleInputW(handle(&self.keys), part, &raw mut n) };
                    if went.is_err() || n == 0 {
                        return false;
                    }
                    part = &part[n as usize..];
                }
                true
            })
        }
    }

    fn key(unit: u16, down: bool) -> INPUT_RECORD {
        let code = match unit {
            0x0D | 0x1B => unit,
            _ => 0,
        };
        INPUT_RECORD {
            EventType: KEY_EVENT as u16,
            Event: INPUT_RECORD_0 {
                KeyEvent: KEY_EVENT_RECORD {
                    bKeyDown: down.into(),
                    wRepeatCount: 1,
                    wVirtualKeyCode: code,
                    wVirtualScanCode: 0,
                    uChar: KEY_EVENT_RECORD_0 { UnicodeChar: unit },
                    dwControlKeyState: 0,
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(inside: &[&str]) -> Vec<String> {
        let rule = "─".repeat(60);
        let mut s = vec!["● done".to_string(), rule.clone()];
        s.extend(inside.iter().map(|l| (*l).to_string()));
        s.extend([rule, " / commands".to_string(), String::new()]);
        s
    }

    #[test]
    fn the_box_is_what_its_mark_is_before_between_the_last_two_rules() {
        assert_eq!(box_of(&screen(&["❯  "])).as_deref(), Some(""));
        assert_eq!(
            box_of(&screen(&["❯ one", "  two"])).as_deref(),
            Some("one\n  two")
        );
        // another box's rules above it
        let mut two = screen(&["❯ theirs"]);
        two.extend(screen(&["❯ "]));
        assert_eq!(box_of(&two).as_deref(), Some(""));
        for none in [
            screen(&["Do you want to run it?", "❯ 1. Yes", "  2. No"]),
            vec!["❯ ".to_string()],
            vec!["─".repeat(60), "❯".to_string()],
            Vec::new(),
        ] {
            assert_eq!(box_of(&none), None, "{none:?}");
        }
    }

    #[test]
    fn a_prompt_is_known_again_as_a_console_shows_it() {
        let ko = "안녕하세요 테스트 — “quoted” 😀 끝 @READ";
        assert!(holds("안녕하세요 테스트 — “quoted” \u{FFFD} 끝 @READ", ko));
        // wrapped, and its start scrolled away
        let long = "word ".repeat(100);
        assert!(holds(
            "ord word\n  word word word word word word wo\n  rd word word word word word word word",
            &long
        ));
        assert!(holds("[Paste #1 - 12 lines]", "a\nb"));
        assert!(!holds("안녕하세요", ko));
        assert!(!holds("do it x", "do it"));
        assert!(!holds("", "do it"));
        assert!(!holds("", "!"));
    }

    #[test]
    fn only_plain_text_is_typed() {
        for ok in ["fix it", "a\r\n\tb", "a / b", "안녕"] {
            assert!(typable(ok), "{ok:?}");
        }
        for no in ["/clear", " !dir", "& do", "?", "a\u{1b}[201~b", "a\u{3}"] {
            assert!(!typable(no), "{no:?}");
        }
    }
}
