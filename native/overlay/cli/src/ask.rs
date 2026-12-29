//! Keys from the console, or on a Mac from the terminal. None to read -
//! redirected input, a hidden shell - is never an answer: the question is
//! printed and it means no.

use crate::out;
use std::io::IsTerminal as _;

#[derive(Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Esc,
    Up,
    Down,
    Left,
    Right,
    CtrlC,
}

#[cfg(windows)]
mod console {
    use super::Key;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Console::{
        CONSOLE_MODE, ENABLE_ECHO_INPUT, ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT, GetConsoleMode,
        GetStdHandle, INPUT_RECORD, KEY_EVENT, ReadConsoleInputW, STD_INPUT_HANDLE, SetConsoleMode,
    };

    /// The console's input read key by key; its mode is put back on drop.
    pub struct Keys {
        h: HANDLE,
        mode: CONSOLE_MODE,
        high: Option<u16>,
    }

    impl Keys {
        pub fn open() -> Option<Keys> {
            // SAFETY: the standard handle, and a mode written into a local
            unsafe {
                let h = GetStdHandle(STD_INPUT_HANDLE).ok()?;
                let mut mode = CONSOLE_MODE::default();
                GetConsoleMode(h, &mut mode).ok()?;
                // Ctrl+C arrives as a key, so a question ends by its own path
                SetConsoleMode(
                    h,
                    mode & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT),
                )
                .ok()?;
                Some(Keys {
                    h,
                    mode,
                    high: None,
                })
            }
        }

        /// The next key pressed; None where the console went away.
        pub fn next(&mut self) -> Option<Key> {
            loop {
                let mut rec = [INPUT_RECORD::default()];
                let mut n = 0;
                // SAFETY: the console handle and a one-record buffer
                unsafe { ReadConsoleInputW(self.h, &mut rec, &mut n) }.ok()?;
                if n == 0 || u32::from(rec[0].EventType) != KEY_EVENT {
                    continue;
                }
                // SAFETY: a KEY_EVENT record holds a KeyEvent
                let k = unsafe { rec[0].Event.KeyEvent };
                // SAFETY: the wide arm of the union, as the W call fills it
                let unit = unsafe { k.uChar.UnicodeChar };
                // a key pressed - or Alt let go with a character, which is how
                // one with no key of its own is typed (Alt and the keypad, and
                // a console's paste of an emoji)
                if !(k.bKeyDown.as_bool() || k.wVirtualKeyCode == 0x12 && unit != 0) {
                    continue;
                }
                let key = match k.wVirtualKeyCode {
                    0x0D => Key::Enter,
                    0x1B => Key::Esc,
                    0x25 => Key::Left,
                    0x26 => Key::Up,
                    0x27 => Key::Right,
                    0x28 => Key::Down,
                    _ => match unit {
                        0 => continue,
                        3 => Key::CtrlC,
                        0xD800..=0xDBFF => {
                            self.high = Some(unit);
                            continue;
                        }
                        _ => {
                            let units: Vec<u16> =
                                self.high.take().into_iter().chain([unit]).collect();
                            match char::decode_utf16(units).next() {
                                Some(Ok(c)) => Key::Char(c),
                                _ => continue,
                            }
                        }
                    },
                };
                return Some(key);
            }
        }
    }

    impl Drop for Keys {
        fn drop(&mut self) {
            // SAFETY: the mode read in `open`
            let _ = unsafe { SetConsoleMode(self.h, self.mode) };
        }
    }
}

/// A terminal's bytes read as keys, the Windows arm's: what it passes over
/// (Home, End, Delete, F1 and the rest) is passed over here.
#[cfg(any(unix, test))]
mod decode {
    use super::Key;

    /// What the first bytes read so far are.
    #[derive(Debug, PartialEq, Eq)]
    pub enum Step {
        /// A key, made of that many bytes.
        Key(Key, usize),
        /// That many bytes that are no key.
        Skip(usize),
        /// The start of something: another byte says what.
        More,
    }

    /// Longer than any key's sequence.
    const LONGEST: usize = 32;

    pub fn step(b: &[u8]) -> Step {
        let Some(&first) = b.first() else {
            return Step::More;
        };
        match first {
            0x1B => escape(b),
            b'\r' | b'\n' => Step::Key(Key::Enter, 1),
            0x03 => Step::Key(Key::CtrlC, 1),
            // Backspace, as the Windows console names it
            0x7F => Step::Key(Key::Char('\u{8}'), 1),
            0 => Step::Skip(1),
            0x01..=0x7E => Step::Key(Key::Char(char::from(first)), 1),
            _ => utf8(b),
        }
    }

    /// What is left when no byte followed an Esc in time: the Esc key where
    /// it stood alone, nothing where a sequence was cut short.
    pub fn cut(b: &[u8]) -> Option<Key> {
        (b == [0x1B]).then_some(Key::Esc)
    }

    /// `b` starts with Esc: `ESC [` or `ESC O`, parameters and one last byte,
    /// or else the Esc key and what was typed after it.
    fn escape(b: &[u8]) -> Step {
        let Some(&kind) = b.get(1) else {
            return Step::More;
        };
        if kind != b'[' && kind != b'O' {
            return Step::Key(Key::Esc, 1);
        }
        let Some(end) = (2..b.len()).find(|&i| !(0x20..=0x3F).contains(&b[i])) else {
            return if b.len() < LONGEST {
                Step::More
            } else {
                Step::Skip(b.len())
            };
        };
        let key = match b[end] {
            b'A' => Key::Up,
            b'B' => Key::Down,
            b'C' => Key::Right,
            b'D' => Key::Left,
            // the keypad's Enter
            b'M' if kind == b'O' => Key::Enter,
            0x40..=0x7E => return Step::Skip(end + 1),
            // no sequence has it: it is read by itself
            _ => return Step::Skip(end),
        };
        Step::Key(key, end + 1)
    }

    fn utf8(b: &[u8]) -> Step {
        let n = match b[0] {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => return Step::Skip(1),
        };
        if let Some(i) = (1..n.min(b.len())).find(|&i| b[i] & 0xC0 != 0x80) {
            return Step::Skip(i);
        }
        if b.len() < n {
            return Step::More;
        }
        match std::str::from_utf8(&b[..n])
            .ok()
            .and_then(|s| s.chars().next())
        {
            Some(c) => Step::Key(Key::Char(c), n),
            None => Step::Skip(n),
        }
    }
}

#[cfg(unix)]
mod console {
    use super::Key;
    use super::decode::{self, Step};
    use std::cell::UnsafeCell;
    use std::fs::File;
    use std::io::{Error, ErrorKind, IsTerminal as _};
    use std::mem::MaybeUninit;
    use std::os::fd::AsRawFd as _;
    use std::sync::Once;
    use std::sync::atomic::{AtomicI32, Ordering};

    /// How long the rest of a sequence has to follow its Esc.
    const ESC_WAIT_US: u32 = 100_000;

    /// The terminal [put_back] restores, -1 while no key is awaited.
    static HELD: AtomicI32 = AtomicI32::new(-1);

    /// Its settings as they were.
    struct Was(UnsafeCell<MaybeUninit<libc::termios>>);
    // SAFETY: written by `hold` alone, while HELD is -1 and nothing reads it
    unsafe impl Sync for Was {}
    static WAS: Was = Was(UnsafeCell::new(MaybeUninit::uninit()));

    /// Only calls that may be made from a signal handler.
    extern "C" fn put_back() {
        let fd = HELD.load(Ordering::SeqCst);
        if fd >= 0 {
            // SAFETY: a fd above -1 says `hold` filled WAS
            unsafe { libc::tcsetattr(fd, libc::TCSANOW, WAS.0.get().cast()) };
        }
    }

    extern "C" fn on_signal(signal: libc::c_int) {
        put_back();
        // SA_RESETHAND made it the default again: the program ends by it
        // SAFETY: raise may be called from a signal handler
        unsafe { libc::raise(signal) };
    }

    /// Has [put_back] run however the program ends short of SIGKILL: at
    /// exit, which the panic hook of main.rs takes past every drop, and at
    /// the signals that end it. A signal the shell had ignored stays so.
    fn guard() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            // SAFETY: a handler with no state of its own, and structs of
            // this call that sigaction reads and fills
            unsafe {
                libc::atexit(put_back);
                for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT] {
                    let mut old: libc::sigaction = std::mem::zeroed();
                    if libc::sigaction(signal, std::ptr::null(), &mut old) != 0
                        || old.sa_sigaction != libc::SIG_DFL
                    {
                        continue;
                    }
                    let mut new: libc::sigaction = std::mem::zeroed();
                    new.sa_sigaction = on_signal as *const () as libc::sighandler_t;
                    new.sa_flags = libc::SA_RESETHAND;
                    libc::sigemptyset(&mut new.sa_mask);
                    libc::sigaction(signal, &new, std::ptr::null_mut());
                }
            }
        });
    }

    /// The terminal read key by key; its settings are put back on drop. One
    /// at a time.
    pub struct Keys {
        tty: File,
        read: Vec<u8>,
    }

    enum Byte {
        Got(u8),
        Late,
        Gone,
    }

    impl Keys {
        pub fn open() -> Option<Keys> {
            // as on Windows, redirected input is no console, though a
            // terminal could still be opened
            if !std::io::stdin().is_terminal() {
                return None;
            }
            let tty = File::options()
                .read(true)
                .write(true)
                .open("/dev/tty")
                .ok()?;
            let fd = tty.as_raw_fd();
            // SAFETY: the terminal's fd, and settings written into a local
            let was = unsafe {
                let mut was: libc::termios = std::mem::zeroed();
                if libc::tcgetattr(fd, &mut was) != 0 {
                    return None;
                }
                was
            };
            guard();
            // SAFETY: HELD is -1, so nothing reads WAS
            unsafe { (*WAS.0.get()).write(was) };
            HELD.store(fd, Ordering::SeqCst);
            let keys = Keys {
                tty,
                read: Vec::new(),
            };
            let mut raw = was;
            // no line, no echo, and Ctrl+C arrives as a key, so a question
            // ends by its own path
            raw.c_lflag &= !(libc::ICANON | libc::ECHO | libc::ISIG | libc::IEXTEN);
            raw.c_iflag &= !libc::ISTRIP;
            raw.c_cc[libc::VMIN] = 1;
            raw.c_cc[libc::VTIME] = 0;
            // SAFETY: the terminal's fd and settings of this call
            if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &raw) } != 0 {
                return None;
            }
            Some(keys)
        }

        /// The next key pressed; None where the terminal went away.
        pub fn next(&mut self) -> Option<Key> {
            loop {
                match decode::step(&self.read) {
                    Step::Key(key, n) => {
                        self.read.drain(..n);
                        return Some(key);
                    }
                    Step::Skip(n) => {
                        self.read.drain(..n);
                        continue;
                    }
                    Step::More => {}
                }
                // a sequence comes at once, so an Esc is waited after briefly;
                // the bytes of a character are waited for
                match self.byte(self.read.first() == Some(&0x1B)) {
                    Byte::Got(b) => self.read.push(b),
                    Byte::Late => {
                        let key = decode::cut(&self.read);
                        self.read.clear();
                        if key.is_some() {
                            return key;
                        }
                    }
                    Byte::Gone => return None,
                }
            }
        }

        /// One byte, so that what was typed ahead stays the terminal's.
        fn byte(&self, briefly: bool) -> Byte {
            let fd = self.tty.as_raw_fd();
            loop {
                if briefly {
                    // select, as macOS has no poll for a device
                    // SAFETY: a set and a time of this call, and a fd that is
                    // among the process's first few
                    let ready = unsafe {
                        let mut set: libc::fd_set = std::mem::zeroed();
                        libc::FD_ZERO(&mut set);
                        libc::FD_SET(fd, &mut set);
                        let mut wait = libc::timeval {
                            tv_sec: 0,
                            tv_usec: ESC_WAIT_US as libc::suseconds_t,
                        };
                        libc::select(
                            fd + 1,
                            &mut set,
                            std::ptr::null_mut(),
                            std::ptr::null_mut(),
                            &mut wait,
                        )
                    };
                    if ready == 0 {
                        return Byte::Late;
                    }
                    if ready < 0 {
                        if Error::last_os_error().kind() == ErrorKind::Interrupted {
                            continue;
                        }
                        return Byte::Gone;
                    }
                }
                let mut b = 0u8;
                // SAFETY: a one-byte buffer
                match unsafe { libc::read(fd, (&raw mut b).cast(), 1) } {
                    1 => return Byte::Got(b),
                    n if n < 0 && Error::last_os_error().kind() == ErrorKind::Interrupted => {}
                    // 0: the terminal was closed, and stays so
                    _ => return Byte::Gone,
                }
            }
        }
    }

    impl Drop for Keys {
        fn drop(&mut self) {
            put_back();
            HELD.store(-1, Ordering::SeqCst);
        }
    }
}

pub use console::Keys;

/// `question [y/N]`: y is yes; n, Enter, Esc, Ctrl+C and no console are no.
/// The question goes to stderr, so with that sent away it is not asked: it
/// would wait unseen. `force`: the command has -Force, which the refusal names.
pub fn confirm(question: &str, force: bool) -> bool {
    let keys = std::io::stderr().is_terminal().then(Keys::open).flatten();
    confirm_on(keys, question, force)
}

/// [confirm] with the console's keys, or none.
pub(crate) fn confirm_on(keys: Option<Keys>, question: &str, force: bool) -> bool {
    let Some(mut keys) = keys else {
        let way = if force {
            " (-Force does it without asking)"
        } else {
            ""
        };
        out::error(&format!(
            "{question} [y/N] not asked: no console to ask on, so it is no{way}"
        ));
        return false;
    };
    out::prompt(&format!("{question} [y/N] "));
    let yes = loop {
        match keys.next() {
            Some(Key::Char('y' | 'Y')) => break true,
            Some(Key::Char('n' | 'N') | Key::Enter | Key::Esc | Key::CtrlC) | None => break false,
            _ => {}
        }
    };
    out::error(if yes { "y" } else { "n" });
    yes
}

/// The keys of a picker: None where there is no console to pick on, which
/// is never an answer.
pub fn picker() -> Option<Keys> {
    std::io::stderr().is_terminal().then(Keys::open).flatten()
}

/// One of `n` lines, walked on one line: up and down, Enter takes the one
/// shown, Esc none.
pub fn one_of(keys: &mut Keys, n: usize, line: &dyn Fn(usize) -> String) -> Option<usize> {
    let mut i = 0;
    loop {
        out::screen(&format!("\r\x1b[2K{}", line(i)));
        let picked = match keys.next() {
            Some(Key::Up | Key::Char('k')) => {
                i = i.saturating_sub(1);
                continue;
            }
            Some(Key::Down | Key::Char('j')) => {
                i = (i + 1).min(n - 1);
                continue;
            }
            Some(Key::Enter) => Some(i),
            Some(Key::Esc | Key::CtrlC | Key::Char('q')) | None => None,
            _ => continue,
        };
        out::screen("\r\n");
        return picked;
    }
}

/// What a tick list holds.
#[derive(Debug, PartialEq, Eq)]
pub struct Ticks {
    pub at: usize,
    pub on: Vec<bool>,
}

impl Ticks {
    pub fn new(n: usize) -> Ticks {
        Ticks {
            at: 0,
            on: vec![false; n],
        }
    }

    /// Some at the end: the ticked ones on Enter, none of them otherwise.
    pub fn key(&mut self, key: Option<Key>) -> Option<Vec<usize>> {
        let n = self.on.len();
        match key {
            Some(Key::Up | Key::Char('k')) => self.at = self.at.saturating_sub(1),
            Some(Key::Down | Key::Char('j')) => self.at = (self.at + 1).min(n - 1),
            Some(Key::Char(' ')) => self.on[self.at] = !self.on[self.at],
            Some(Key::Char('a')) => {
                let all = !self.on.iter().all(|x| *x);
                self.on.fill(all);
            }
            Some(Key::Enter) => return Some((0..n).filter(|i| self.on[*i]).collect()),
            Some(Key::Esc | Key::CtrlC | Key::Char('q')) | None => return Some(Vec::new()),
            _ => {}
        }
        None
    }
}

/// Several of `n`: a ticked list, at most 15 lines of it shown.
pub fn many_of(keys: &mut Keys, n: usize, line: &dyn Fn(usize) -> String) -> Vec<usize> {
    let window = n.min(15);
    let mut t = Ticks::new(n);
    let mut top = 0;
    let mut drawn = false;
    out::screen("  up/down move   space toggle   a all   enter delete   esc cancel\r\n");
    loop {
        top = top.min(t.at).max((t.at + 1).saturating_sub(window));
        let mut all = String::new();
        if drawn {
            all.push_str(&format!("\x1b[{}A", window + 1));
        }
        for i in top..top + window {
            let mark = if t.on[i] { "[x]" } else { "[ ]" };
            let here = if i == t.at { ">" } else { " " };
            all.push_str(&format!("\r\x1b[2K{here} {mark} {}\r\n", line(i)));
        }
        let count = t.on.iter().filter(|x| **x).count();
        all.push_str(&format!("\r\x1b[2K  {count} of {n} selected\r\n"));
        out::screen(&all);
        drawn = true;
        if let Some(done) = t.key(keys.next()) {
            return done;
        }
    }
}

/// The delete's own y/N where part of a title was typed: Enter is yes too,
/// as the PowerShell's line has it.
pub fn yes_or_enter(keys: &mut Keys, question: &str) -> bool {
    out::prompt(&format!("  {question}  y / Enter = yes,  n / Esc = no "));
    let yes = loop {
        match keys.next() {
            Some(Key::Char('y' | 'Y') | Key::Enter) => break true,
            Some(Key::Char('n' | 'N' | 'q') | Key::Esc | Key::CtrlC) | None => break false,
            _ => {}
        }
    };
    out::error(if yes { "y" } else { "n" });
    yes
}

#[cfg(test)]
mod tests {
    use super::decode::{Step, cut, step};
    use super::{Key, Ticks};

    /// The keys of a whole input, an unfinished end read as after the wait.
    fn keys(mut b: &[u8]) -> Vec<Key> {
        let mut out = Vec::new();
        let mut n = 1;
        while n <= b.len() {
            match step(&b[..n]) {
                Step::Key(k, used) => {
                    out.push(k);
                    b = &b[used..];
                    n = 1;
                }
                Step::Skip(used) => {
                    b = &b[used..];
                    n = 1;
                }
                Step::More => n += 1,
            }
        }
        out.extend(cut(b));
        out
    }

    fn chars(text: &str) -> Vec<Key> {
        text.chars().map(Key::Char).collect()
    }

    #[test]
    fn typed_characters_are_keys_hangul_too() {
        assert_eq!(keys(b"yN "), chars("yN "));
        assert_eq!(
            keys("\u{d55c}\u{e9}\u{1f600}".as_bytes()),
            chars("\u{d55c}\u{e9}\u{1f600}")
        );
        assert_eq!(step(&"\u{d55c}".as_bytes()[..2]), Step::More);
    }

    #[test]
    fn enter_ctrl_c_and_backspace_are_the_windows_keys() {
        assert_eq!(
            keys(b"\r\n\x03\x7f\x00\t"),
            [
                Key::Enter,
                Key::Enter,
                Key::CtrlC,
                Key::Char('\u{8}'),
                Key::Char('\t')
            ]
        );
    }

    #[test]
    fn the_arrows_in_every_form() {
        let all = [Key::Up, Key::Down, Key::Right, Key::Left];
        assert_eq!(keys(b"\x1b[A\x1b[B\x1b[C\x1b[D"), all);
        assert_eq!(keys(b"\x1bOA\x1bOB\x1bOC\x1bOD"), all);
        assert_eq!(keys(b"\x1b[1;5A\x1b[1;2B\x1b[1;3C\x1b[1;5D"), all);
        assert_eq!(keys(b"\x1bOM"), [Key::Enter]);
    }

    #[test]
    fn home_end_delete_and_function_keys_are_passed_over_whole() {
        let none = b"\x1b[H\x1b[F\x1bOH\x1bOF\x1b[1~\x1b[4~\x1b[3~\x1b[3;5~\x1bOP\x1b[15~";
        assert_eq!(keys(none), []);
        assert_eq!(keys(b"\x1b[3~y"), chars("y"));
    }

    #[test]
    fn a_lone_esc_is_esc_and_a_cut_sequence_is_nothing() {
        assert_eq!(step(b"\x1b"), Step::More);
        assert_eq!(keys(b"\x1b"), [Key::Esc]);
        assert_eq!(keys(b"\x1by"), [Key::Esc, Key::Char('y')]);
        assert_eq!(keys(b"\x1b\x1b[A"), [Key::Esc, Key::Up]);
        assert_eq!(keys(b"\x1b["), []);
        assert_eq!(keys(b"\x1b[1;"), []);
        // a byte no sequence has ends it, and is read itself
        assert_eq!(keys(b"\x1b[1\r"), [Key::Enter]);
        let long = [b"\x1b[".as_slice(), &[b'1'; 40]].concat();
        assert_eq!(step(&long), Step::Skip(long.len()));
    }

    #[test]
    fn bytes_that_are_no_utf8_are_passed_over() {
        assert_eq!(keys(b"\x80\xff\xc0y"), chars("y"));
        // a character cut short leaves the next key
        assert_eq!(keys(b"\xed\x95y"), chars("y"));
        // a surrogate, well formed and still no character
        assert_eq!(keys(b"\xed\xa0\x80y"), chars("y"));
    }

    #[test]
    fn a_tick_list_takes_what_was_ticked_and_nothing_on_esc() {
        let mut t = Ticks::new(3);
        assert_eq!(t.key(Some(Key::Char(' '))), None);
        t.key(Some(Key::Down));
        t.key(Some(Key::Down));
        t.key(Some(Key::Down));
        t.key(Some(Key::Char(' ')));
        assert_eq!(t.key(Some(Key::Enter)), Some(vec![0, 2]));
        assert_eq!(t.key(Some(Key::Esc)), Some(vec![]));
        assert_eq!(t.key(None), Some(vec![]));
        t.key(Some(Key::Char('a')));
        assert_eq!(t.key(Some(Key::Enter)), Some(vec![0, 1, 2]));
    }
}
