//! Writing: WriteConsoleW to a console, so Korean shows whatever the code
//! page, and UTF-8 with no mark into a pipe or a file. Colour only on a
//! console that takes VT sequences. No code page is changed.

use std::io::Write as _;

/// The colours the PowerShell's Write-Host calls used.
#[derive(Clone, Copy, Debug)]
pub enum Colour {
    Plain,
    DarkGray,
    Gray,
    Yellow,
    DarkYellow,
    Cyan,
    DarkCyan,
    Red,
    Green,
    Blue,
    Magenta,
    /// no colour, but VT on for the sequences in the text ([screen])
    Screen,
    /// a QR code's: black on white whatever the theme
    BlackOnWhite,
}

impl Colour {
    fn sgr(self) -> Option<&'static str> {
        match self {
            Colour::Plain => None,
            Colour::DarkGray => Some("90"),
            Colour::Gray => Some("37"),
            Colour::Yellow => Some("93"),
            Colour::DarkYellow => Some("33"),
            Colour::Cyan => Some("96"),
            Colour::DarkCyan => Some("36"),
            Colour::Red => Some("91"),
            Colour::Green => Some("92"),
            Colour::Blue => Some("94"),
            Colour::Magenta => Some("95"),
            Colour::Screen => Some("0"),
            Colour::BlackOnWhite => Some("30;107"),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum To {
    Out,
    Err,
}

#[cfg(windows)]
mod console {
    use super::To;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Console::{
        CONSOLE_MODE, ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING, GetConsoleMode,
        GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetConsoleMode, WriteConsoleW,
    };

    fn handle(to: To) -> Option<(HANDLE, CONSOLE_MODE)> {
        let which = match to {
            To::Out => STD_OUTPUT_HANDLE,
            To::Err => STD_ERROR_HANDLE,
        };
        // SAFETY: a standard handle, and a mode written into a local
        unsafe {
            let h = GetStdHandle(which).ok()?;
            let mut mode = CONSOLE_MODE::default();
            GetConsoleMode(h, &mut mode).ok()?;
            Some((h, mode))
        }
    }

    /// False where `to` is no console. `sgr` colours the line where the
    /// console takes VT; its mode is put back after.
    pub fn write(to: To, text: &str, sgr: Option<&str>, newline: bool) -> bool {
        let Some((h, mode)) = handle(to) else {
            return false;
        };
        let vt = sgr.is_some()
            // SAFETY: the console handle just read
            && unsafe {
                SetConsoleMode(
                    h,
                    mode | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING,
                )
            }
            .is_ok();
        let mut all = match sgr {
            Some(s) if vt => format!("\x1b[{s}m{text}\x1b[0m"),
            _ => text.to_string(),
        };
        if newline {
            all.push_str("\r\n");
        }
        let wide: Vec<u16> = all.encode_utf16().collect();
        for piece in wide.chunks(8192) {
            // SAFETY: the console handle and a slice of this call
            if unsafe { WriteConsoleW(h, piece, None, None) }.is_err() {
                break;
            }
        }
        if vt {
            // SAFETY: the mode read above
            let _ = unsafe { SetConsoleMode(h, mode) };
        }
        true
    }
}

#[cfg(windows)]
fn write(to: To, text: &str, colour: Colour, newline: bool) {
    #[cfg(test)]
    if capture::push(to == To::Err, text, newline) {
        capture::colour(text, colour.sgr());
        return;
    }
    if !console::write(to, text, colour.sgr(), newline) {
        match colour.sgr() {
            Some(s) if colour_asked() => plain(to, &format!("\x1b[{s}m{text}\x1b[0m"), newline),
            _ => plain(to, text, newline),
        }
    }
}

#[cfg(not(windows))]
fn write(to: To, text: &str, colour: Colour, newline: bool) {
    use std::io::IsTerminal as _;
    #[cfg(test)]
    if capture::push(to == To::Err, text, newline) {
        capture::colour(text, colour.sgr());
        return;
    }
    let tty = match to {
        To::Out => std::io::stdout().is_terminal(),
        To::Err => std::io::stderr().is_terminal(),
    };
    match colour.sgr() {
        Some(s) if tty => plain(to, &format!("\x1b[{s}m{text}\x1b[0m"), newline),
        _ => plain(to, text, newline),
    }
}

/// docs/make-demo.ps1 draws its frames from a pipe and needs the colours in
/// it. Under [crate::req::TEST_ROOT] alone.
#[cfg(windows)]
fn colour_asked() -> bool {
    std::env::var_os("CHATQ_CLI_COLOUR").is_some() && crate::req::test_root().is_some()
}

fn plain(to: To, text: &str, newline: bool) {
    let end = if newline { "\n" } else { "" };
    let _ = match to {
        To::Out => write!(std::io::stdout(), "{text}{end}"),
        To::Err => write!(std::io::stderr(), "{text}{end}"),
    };
}

/// What a test's thread wrote, in place of the console: stderr's lines
/// with `! ` before them.
#[cfg(test)]
pub mod capture {
    use std::cell::RefCell;

    thread_local! {
        static SAID: RefCell<Option<String>> = const { RefCell::new(None) };
        static COLOURS: RefCell<Vec<(String, Option<&'static str>)>> =
            const { RefCell::new(Vec::new()) };
    }

    pub fn colour(text: &str, sgr: Option<&'static str>) {
        COLOURS.with(|c| c.borrow_mut().push((text.to_string(), sgr)));
    }

    /// Each piece written since the last call, with its colour.
    pub fn colours() -> Vec<(String, Option<&'static str>)> {
        COLOURS.with(|c| std::mem::take(&mut *c.borrow_mut()))
    }

    pub fn start() {
        SAID.with(|s| *s.borrow_mut() = Some(String::new()));
    }

    pub fn take() -> String {
        SAID.with(|s| s.borrow_mut().take()).unwrap_or_default()
    }

    pub fn push(err: bool, text: &str, newline: bool) -> bool {
        SAID.with(|s| {
            let mut s = s.borrow_mut();
            let Some(all) = s.as_mut() else {
                return false;
            };
            if err {
                all.push_str("! ");
            }
            all.push_str(text);
            if newline {
                all.push('\n');
            }
            true
        })
    }
}

/// A result's line.
pub fn line(text: &str) {
    write(To::Out, text, Colour::Plain, true);
}

pub fn say(text: &str, colour: Colour) {
    write(To::Out, text, colour, true);
}

/// A piece of a line in its colour, no newline after it.
pub fn part(text: &str, colour: Colour) {
    write(To::Out, text, colour, false);
}

/// Another program's output, as it stands.
pub fn raw(text: &str) {
    write(To::Out, text, Colour::Plain, false);
}

/// A warning or a refusal: stderr, never among the results.
pub fn error(text: &str) {
    write(To::Err, text, Colour::Yellow, true);
}

/// A line that is no result: stderr, in its colour.
pub fn note(text: &str, colour: Colour) {
    write(To::Err, text, colour, true);
}

/// A question, no newline after it.
pub fn prompt(text: &str) {
    write(To::Err, text, Colour::Plain, false);
    let _ = std::io::stderr().flush();
}

/// A picker's lines, redrawn in place by the VT sequences in `text`.
pub fn screen(text: &str) {
    write(To::Err, text, Colour::Screen, false);
    let _ = std::io::stderr().flush();
}

/// The width a picker has on stderr's console, 80 where it cannot be told.
pub fn screen_width() -> usize {
    #[cfg(windows)]
    {
        use windows::Win32::System::Console::{
            CONSOLE_SCREEN_BUFFER_INFO, GetConsoleScreenBufferInfo, GetStdHandle, STD_ERROR_HANDLE,
        };
        // SAFETY: a standard handle, and the info written into a local
        unsafe {
            let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
            if GetStdHandle(STD_ERROR_HANDLE)
                .is_ok_and(|h| GetConsoleScreenBufferInfo(h, &mut info).is_ok())
            {
                let w = i32::from(info.srWindow.Right) - i32::from(info.srWindow.Left) + 1;
                return usize::try_from(w).unwrap_or(80).max(20);
            }
        }
    }
    // SAFETY: a zeroed winsize the call fills
    #[cfg(unix)]
    unsafe {
        let mut w: libc::winsize = std::mem::zeroed();
        if libc::ioctl(libc::STDERR_FILENO, libc::TIOCGWINSZ, &mut w) == 0 && w.ws_col != 0 {
            return usize::from(w.ws_col).max(20);
        }
    }
    80
}

pub fn flush() {
    let _ = std::io::stdout().flush();
}

/// The cells a line may take: the console's width less one and 40 at least,
/// 100 where there is no console, as the PowerShell's lists count it.
pub fn width() -> usize {
    columns().map_or(100, |c| c.saturating_sub(1).max(40))
}

#[cfg(windows)]
fn columns() -> Option<usize> {
    use windows::Win32::System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, GetConsoleScreenBufferInfo, GetStdHandle, STD_OUTPUT_HANDLE,
    };
    let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
    // SAFETY: a standard handle, and an answer written into a local
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE).ok()?;
        GetConsoleScreenBufferInfo(h, &mut info).ok()?;
    }
    usize::try_from(info.srWindow.Right - info.srWindow.Left + 1).ok()
}

#[cfg(unix)]
fn columns() -> Option<usize> {
    // SAFETY: an ioctl that fills the struct it is given
    let size = unsafe {
        let mut size: libc::winsize = std::mem::zeroed();
        (libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) == 0).then_some(size)
    }?;
    (size.ws_col > 0).then_some(usize::from(size.ws_col))
}

/// Console cells, Hangul and CJK
/// taking two. Per UTF-16 unit, as the thin half counts.
pub fn cells(text: &str) -> usize {
    text.encode_utf16()
        .map(|u| match u {
            0x1100..=0x115F
            | 0x2E80..=0x303E
            | 0x3041..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE6F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6 => 2,
            _ => 1,
        })
        .sum()
}

/// Clipped or padded to `width` cells, three dots where it was clipped.
pub fn cell(text: &str, width: usize) -> String {
    let w = cells(text);
    if w <= width {
        return format!("{text}{}", " ".repeat(width - w));
    }
    if width <= 3 {
        return ".".repeat(width);
    }
    let mut kept = String::new();
    let mut used = 0;
    for c in text.chars() {
        let cw = cells(c.encode_utf8(&mut [0; 4]));
        if used + cw > width - 3 {
            break;
        }
        used += cw;
        kept.push(c);
    }
    kept.push_str("...");
    used += 3;
    kept.push_str(&" ".repeat(width.saturating_sub(used)));
    kept
}

/// [cell] -NoPad: cut as it cuts, never padded; nothing for no room.
pub fn clipped(s: &str, width: i64) -> String {
    if width <= 0 {
        String::new()
    } else if cells(s) <= width as usize {
        s.to_string()
    } else {
        // cell() pads a wide character's odd cell out
        let c = cell(s, width as usize);
        c.trim_end_matches(' ').to_string()
    }
}

/// [cell]'s padding alone, as `{0,-34}`:
/// a longer text stays whole.
pub fn cell_pad(text: &str, width: usize) -> String {
    format!("{text}{}", " ".repeat(width.saturating_sub(cells(text))))
}

const NOT_A_CONSOLE: &str = "-Qr draws the code in a console window, and this output is not one - run it in a terminal, or chatnotify -Pair for the pairing alert";

/// Can this console show a code `cols`
/// wide so a camera reads it. Ok: the window's height.
pub fn qr_console(cols: usize) -> Result<usize, String> {
    qr_fits(window(), half_block_is_wide, cols)
}

/// [qr_console] of a `window` (width, height), with `wide` asked only where
/// there is one.
fn qr_fits(
    window: Option<(usize, usize)>,
    wide: impl FnOnce() -> bool,
    cols: usize,
) -> Result<usize, String> {
    let (width, height) = window.ok_or(NOT_A_CONSOLE)?;
    if width > cols && wide() {
        return Err("this console draws block characters two columns wide (a Korean, Chinese or Japanese console font), so the code would not scan - run it in Windows Terminal, or chatnotify -Pair for the pairing alert".into());
    }
    if width <= cols {
        return Err(format!(
            "the code needs {} columns and the window has {width} - widen it or zoom out (Ctrl+minus), then run it again",
            cols + 1
        ));
    }
    Ok(height)
}

/// stdout's window, None where stdout is no console.
#[cfg(windows)]
fn window() -> Option<(usize, usize)> {
    let info = output_info()?;
    let span = |a: i16, b: i16| usize::try_from(i32::from(b) - i32::from(a) + 1).unwrap_or(0);
    Some((
        span(info.srWindow.Left, info.srWindow.Right),
        span(info.srWindow.Top, info.srWindow.Bottom),
    ))
}

#[cfg(windows)]
fn output_info() -> Option<windows::Win32::System::Console::CONSOLE_SCREEN_BUFFER_INFO> {
    use windows::Win32::System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, GetConsoleScreenBufferInfo, GetStdHandle, STD_OUTPUT_HANDLE,
    };
    // SAFETY: a standard handle, and the info written into a local
    unsafe {
        let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
        let h = GetStdHandle(STD_OUTPUT_HANDLE).ok()?;
        GetConsoleScreenBufferInfo(h, &mut info).ok()?;
        Some(info)
    }
}

/// Asked of the console itself: the glyph written, the cursor read, the line
/// erased.
#[cfg(windows)]
fn half_block_is_wide() -> bool {
    let at = || output_info().map(|i| i.dwCursorPosition.X);
    if at().is_some_and(|x| x != 0) {
        line("");
    }
    let before = at();
    raw("\u{2580}");
    let after = at();
    raw("\r  \r");
    matches!((before, after), (Some(a), Some(b)) if b - a != 1)
}

#[cfg(unix)]
fn window() -> Option<(usize, usize)> {
    // SAFETY: a zeroed winsize the call fills
    unsafe {
        let mut w: libc::winsize = std::mem::zeroed();
        if libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut w) != 0 || w.ws_col == 0 {
            return None;
        }
        Some((usize::from(w.ws_col), usize::from(w.ws_row)))
    }
}

/// A Mac's terminals draw it one column wide.
#[cfg(not(windows))]
fn half_block_is_wide() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_qr_code_is_refused_off_a_console_on_wide_blocks_and_in_a_narrow_window() {
        let why = qr_fits(None, || false, 41).unwrap_err();
        assert_eq!(why, NOT_A_CONSOLE);
        let why = qr_fits(Some((120, 50)), || true, 41).unwrap_err();
        assert!(why.contains("two columns wide"), "{why}");
        for width in [40, 41] {
            let why = qr_fits(Some((width, 50)), || false, 41).unwrap_err();
            assert!(
                why.contains(&format!("needs 42 columns and the window has {width}")),
                "{why}"
            );
        }
        // wide enough is all it takes: a short window is not refused
        assert_eq!(qr_fits(Some((42, 10)), || false, 41), Ok(10));
    }

    #[test]
    fn a_korean_cell_is_measured_in_cells() {
        let han = "\u{d55c}";
        assert_eq!(cells("a\u{d55c}"), 3);
        assert_eq!(cell("ab", 4), "ab  ");
        assert_eq!(cell(&han.repeat(3), 6), han.repeat(3));
        // one Hangul, the dots, and a cell no second Hangul fits
        assert_eq!(cell(&han.repeat(4), 6), format!("{han}... "));
        assert_eq!(cell("abcdef", 3), "...");
    }
}
