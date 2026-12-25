//! Names Windows would take for something other than the file a zip says
//! (docs/maintenance-spec.md 5.1.3): the device names, and the checks a
//! name read out of a zip must pass before it is ever made a path.
//!
//! The overlay's skin packs ([packzip](../../../overlay/src/packzip.rs))
//! keep an id out of the device names with [DEVICES]; the setup zip's reader
//! (`maint::zip`) runs every segment of every name through [check]. Showing
//! a name safely (`packzip::clean`) is a different job and stays there.

/// The names Windows keeps for devices: no folder or file may have one.
pub const DEVICES: [&str; 24] = [
    "con", "prn", "aux", "nul", "com0", "com1", "com2", "com3", "com4", "com5", "com6", "com7",
    "com8", "com9", "lpt0", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// The console's two handles, devices as well, which a pack id (`[a-z0-9-]+`)
/// can never be and a zip's file name can try to be.
const CONSOLE_DEVICES: [&str; 2] = ["conin$", "conout$"];

/// Why a name is not taken. [Fault::words] says it for the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// nothing, or an empty segment (`a//b`)
    Empty,
    /// starts with a separator
    Absolute,
    /// `C:x`
    Drive,
    /// a `..` segment
    Parent,
    /// a `:` (an NTFS stream, `a.txt:evil`)
    Stream,
    /// a `\`, a control character or one of `<>"|?*`
    BadChar,
    /// a segment that is a device name, with or without an extension
    Device,
    /// a segment ending in a dot or a space (Windows drops it)
    TrailingDotOrSpace,
    /// a segment with `~` and a digit: Windows' 8.3 short name
    ShortName,
}

impl Fault {
    pub fn words(self) -> &'static str {
        match self {
            Fault::Empty => "is empty or has an empty folder name",
            Fault::Absolute => "is an absolute path",
            Fault::Drive => "names a drive",
            Fault::Parent => "steps up out of its folder (..)",
            Fault::Stream => "has a : (a stream name)",
            Fault::BadChar => "has a character Windows does not allow in a name",
            Fault::Device => "is a name Windows keeps for devices",
            Fault::TrailingDotOrSpace => "has a folder or file name ending in a dot or a space",
            Fault::ShortName => "looks like a Windows 8.3 short name (~ and a digit)",
        }
    }
}

/// Whether a segment is a device name: its stem (up to the first dot,
/// trailing spaces dropped), case-blind, is one of [DEVICES] or
/// `conin$`/`conout$`. `con.txt` is a device to Windows, so is `CON`.
pub fn is_device(segment: &str) -> bool {
    let stem = segment
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ');
    let stem = stem.to_lowercase();
    DEVICES.contains(&stem.as_str()) || CONSOLE_DEVICES.contains(&stem.as_str())
}

/// A name as a zip stores it (`/` between folders, one trailing `/` for a
/// folder entry): the first fault in it, or none.
pub fn check(name: &str) -> Result<(), Fault> {
    let body = name.strip_suffix('/').unwrap_or(name);
    if body.is_empty() {
        return Err(Fault::Empty);
    }
    if body.starts_with('/') {
        return Err(Fault::Absolute);
    }
    let b = body.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return Err(Fault::Drive);
    }
    if body.contains(':') {
        return Err(Fault::Stream);
    }
    if body
        .chars()
        .any(|c| c.is_control() || matches!(c, '\\' | '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Err(Fault::BadChar);
    }
    for seg in body.split('/') {
        if seg.is_empty() {
            return Err(Fault::Empty);
        }
        if seg == ".." {
            return Err(Fault::Parent);
        }
        if is_device(seg) {
            return Err(Fault::Device);
        }
        if seg.ends_with(['.', ' ']) {
            return Err(Fault::TrailingDotOrSpace);
        }
        if has_short_name_mark(seg) {
            return Err(Fault::ShortName);
        }
    }
    Ok(())
}

/// `~` followed by an ASCII digit anywhere in the segment.
fn has_short_name_mark(seg: &str) -> bool {
    seg.as_bytes()
        .windows(2)
        .any(|w| w[0] == b'~' && w[1].is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_list_is_the_24_and_the_console_handles_are_extra() {
        assert_eq!(DEVICES.len(), 24);
        assert!(DEVICES.contains(&"com0") && DEVICES.contains(&"lpt9"));
        assert!(!DEVICES.contains(&"conin$"));
        assert!(is_device("CONIN$") && is_device("conout$.log"));
    }

    #[test]
    fn a_device_is_one_with_or_without_an_extension_and_in_any_case() {
        for s in ["con", "CON", "Nul.txt", "com1.tar.gz", "lpt9", "aux .x"] {
            assert!(is_device(s), "{s}");
        }
        for s in [
            "console",
            "con1",
            "comx",
            "xcon",
            "a.con",
            "disk-cleanup",
            "",
        ] {
            assert!(!is_device(s), "{s}");
        }
    }

    #[test]
    fn check_takes_ordinary_names_and_folder_entries() {
        for n in [
            "Setup/claude/CLAUDE.md",
            "Setup/",
            "x/.hidden",
            "x/a b/c.d",
            "x/한글/파일.txt",
            "a~b",
            "x/disk-cleanup_scheduler_job",
        ] {
            assert_eq!(check(n), Ok(()), "{n}");
        }
    }

    #[test]
    fn check_names_the_first_fault() {
        for (n, f) in [
            ("", Fault::Empty),
            ("/", Fault::Empty),
            ("a//b", Fault::Empty),
            ("/etc/passwd", Fault::Absolute),
            ("C:/x", Fault::Drive),
            ("c:x", Fault::Drive),
            ("x/a.txt:evil", Fault::Stream),
            ("x/../y", Fault::Parent),
            ("x\\y", Fault::BadChar),
            ("x/a\u{0}b", Fault::BadChar),
            ("x/a*b", Fault::BadChar),
            ("x/nul", Fault::Device),
            ("x/CON.txt", Fault::Device),
            ("x/conin$", Fault::Device),
            ("x/a.", Fault::TrailingDotOrSpace),
            ("x/a ", Fault::TrailingDotOrSpace),
            ("x/./y", Fault::TrailingDotOrSpace),
            ("x/PROGRA~1", Fault::ShortName),
            ("x/a~2.txt", Fault::ShortName),
        ] {
            assert_eq!(check(n), Err(f), "{n:?}");
        }
    }
}
