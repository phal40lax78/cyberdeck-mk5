//! Does a command, or a path, reach chatq's data folder, which `run_start`
//! and `chatrun -Cwd` (runs) ask. No vector pins them: the tests below copy
//! the forms the rule is to catch.
//!
//! Best effort: a command can reach a folder without naming it.
//! Deferred: DEFERRED.md "chatq's data folder named in a command, every way".

use crate::fsx::long_form;
use std::path::Path;

/// What the rule reads of the machine, so a test can give its own: `$HOME`,
/// where claude runs (`[Environment]::CurrentDirectory`) and
/// `[Environment]::MachineName`.
pub struct Where {
    pub home: String,
    pub cwd: String,
    pub machine: String,
}

impl Where {
    pub fn here() -> Where {
        let var = |n: &str| std::env::var(n).unwrap_or_default();
        Where {
            home: if cfg!(windows) {
                var("USERPROFILE")
            } else {
                var("HOME")
            },
            cwd: std::env::current_dir()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            machine: var("COMPUTERNAME"),
        }
    }

    /// `here` with `home` and `machine` asked of the OS, as .NET asks them
    /// (`SHGetKnownFolderPath(FOLDERID_Profile)`, `GetComputerNameW`), not
    /// of the environment: a server started with a thin env still knows the
    /// `~` and `$HOME` forms and the `\\<machine>\c$\` form of the data
    /// folder (native/SPEC.md 5.5.2). A call that fails keeps `here`'s value.
    #[cfg(windows)]
    #[allow(unsafe_code)]
    pub fn from_os() -> Where {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::System::WindowsProgramming::GetComputerNameW;
        use windows::Win32::UI::Shell::{FOLDERID_Profile, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
        use windows::core::PWSTR;
        let mut w = Where::here();
        // SAFETY: the folder id is a valid static, the token is null (the
        // current user); a success hands back a CoTaskMem string, read once
        // and freed once.
        unsafe {
            if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Profile, KF_FLAG_DEFAULT, None) {
                let s = p.to_string().ok().filter(|s| !s.is_empty());
                CoTaskMemFree(Some(p.as_ptr().cast()));
                if let Some(s) = s {
                    w.home = s;
                }
            }
            // MAX_COMPUTERNAME_LENGTH is 15; the size is in and out
            let mut buf = [0u16; 32];
            let mut n = buf.len() as u32;
            if GetComputerNameW(Some(PWSTR(buf.as_mut_ptr())), &mut n).is_ok() && n > 0 {
                w.machine = String::from_utf16_lossy(&buf[..n as usize]);
            }
        }
        w
    }

    /// `here`, with the home folder asked of the OS where `$HOME` is not
    /// set, so a server with a thin env still knows the `~` form of the data
    /// folder. A Mac's path has no `\\<machine>\` form to know; its name is
    /// asked all the same, for what a pairing calls this computer.
    #[cfg(not(windows))]
    pub fn from_os() -> Where {
        let mut w = Where::here();
        #[cfg(target_os = "macos")]
        if let Some(name) = mac_name() {
            w.machine = name;
        }
        if w.home.is_empty()
            && let Some(h) = std::env::home_dir()
        {
            w.home = h.to_string_lossy().into_owned();
        }
        w
    }
}

/// `gethostname` up to its first dot, as .NET's `MachineName` is.
#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn mac_name() -> Option<String> {
    let mut buf = [0u8; 256];
    // SAFETY: buf is as long as it is said to be; its last byte is left to
    // end a name that was cut.
    let got = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len() - 1) };
    let name = buf.split(|b| *b == 0 || *b == b'.').next()?;
    (got == 0 && !name.is_empty()).then(|| String::from_utf8_lossy(name).into_owned())
}

/// Does `command` name the
/// folder `dir`, in any form a shell takes, or run inside it?
pub fn command_names_dir(command: &str, dir: &Path) -> bool {
    command_names_dir_in(command, &dir.to_string_lossy(), &Where::here())
}

/// [command_names_dir] with the machine given.
pub fn command_names_dir_in(command: &str, dir: &str, w: &Where) -> bool {
    if command.is_empty() {
        return false;
    }
    let c = command.replace('/', "\\").to_lowercase();
    let forms = dir_forms(dir, w);
    let h = w
        .home
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase();
    let mut needles: Vec<String> = Vec::new();
    for d in &forms {
        needles.push(d.clone());
        let b = d.as_bytes();
        if b.len() >= 3 && b[0].is_ascii_lowercase() && b[1] == b':' && b[2] == b'\\' {
            needles.push(format!("\\{}{}", b[0] as char, &d[2..]));
        }
        if !h.is_empty() && d.starts_with(&format!("{h}\\")) {
            let rest = &d[h.len()..];
            for hv in [
                "~",
                "$home",
                "${home}",
                "$env:userprofile",
                "${env:userprofile}",
                "%userprofile%",
                "$userprofile",
                "${userprofile}",
            ] {
                needles.push(format!("{hv}{rest}"));
            }
        }
    }
    if needles.iter().any(|n| c.contains(n.as_str())) {
        return true;
    }
    if under(&w.cwd, &forms, true, w) {
        return true;
    }
    let path_like = |s: &&str| !s.is_empty() && (s.contains(['\\', '/']) || s.starts_with('~'));
    let plain = command
        .split(|ch: char| matches!(ch, '\'' | '"') || ends_word(ch))
        .filter(path_like)
        .take(200)
        .any(|word| under(word, &forms, true, w));
    // a Mac's shell takes quotes and backslashes off before it opens a word
    plain
        || (!cfg!(windows)
            && shell_words(command)
                .iter()
                .map(String::as_str)
                .filter(path_like)
                .take(200)
                .any(|word| under(word, &forms, true, w)))
}

/// What ends a word outside quotes.
fn ends_word(c: char) -> bool {
    c.is_whitespace() || matches!(c, '`' | '|' | ';' | '&' | '<' | '>' | '(' | ')' | '=' | ',')
}

/// A command's words as a shell
/// reads them off Windows: quotes taken off and joined to what they touch, a
/// backslash giving the next character (in double quotes only before `"`,
/// `\`, `$` and a backtick).
fn shell_words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some('\''), _) => word.push(c),
            (_, '\\') => match chars.peek().copied() {
                // a line continued
                Some('\n') => {
                    chars.next();
                }
                Some(n) if quote.is_none() || matches!(n, '"' | '\\' | '$' | '`') => {
                    chars.next();
                    word.push(n);
                }
                _ => word.push(c),
            },
            (Some(_), _) => word.push(c),
            (None, '\'' | '"') => quote = Some(c),
            (None, _) if ends_word(c) => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            (None, _) => word.push(c),
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// Is `path` in, by the strict test,
/// the folder `dir`, or the folder itself, in every form a tool could read it.
/// Fails closed: a path that cannot be made full counts as in it.
pub fn path_under(path: &str, dir: &Path) -> bool {
    let w = Where::here();
    under(path, &dir_forms(&dir.to_string_lossy(), &w), false, &w)
}

/// [path_under] with the machine given: the bridge's rule engine reads home
/// and machine from the OS, not the env.
pub fn path_under_in(path: &str, dir: &str, w: &Where) -> bool {
    under(path, &dir_forms(dir, w), false, w)
}

fn under(path: &str, forms: &[String], lenient: bool, w: &Where) -> bool {
    if path.is_empty() {
        return false;
    }
    for form in path_forms(path, w) {
        match canon(&form, w) {
            None if lenient => continue,
            None => return true,
            Some(f) => {
                if forms
                    .iter()
                    .any(|d| f == *d || f.starts_with(&format!("{d}\\")))
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Each way a tool could read the
/// path: as written; Git Bash's `/c/Users/...` (Cygwin's `/cygdrive/c/...`,
/// WSL's `/mnt/c/...`) as `c:\Users\...`; `~` as the home folder. Off Windows
/// `~`, `$HOME` and `${HOME}` at the start are the home folder.
pub fn path_forms(path: &str, w: &Where) -> Vec<String> {
    let p = path.trim().trim_matches(['"', '\'']);
    if p.is_empty() {
        return Vec::new();
    }
    let mut out = vec![p.to_string()];
    if !cfg!(windows) {
        let rest = ["~", "$HOME", "${HOME}"]
            .iter()
            .find_map(|pre| p.strip_prefix(pre))
            .filter(|r| r.is_empty() || r.starts_with('/'));
        if let Some(r) = rest
            && !w.home.is_empty()
        {
            out.push(format!("{}{r}", w.home));
        }
        return out;
    }
    let s = p.replace('\\', "/");
    let rest = ["/cygdrive/", "/mnt/", "/"]
        .iter()
        .find_map(|pre| s.strip_prefix(pre));
    if let Some(r) = rest {
        let b = r.as_bytes();
        if !b.is_empty() && b[0].is_ascii_alphabetic() && (b.len() == 1 || b[1] == b'/') {
            let tail = if b.len() == 1 { "/" } else { &r[1..] };
            out.push(format!("{}:{tail}", b[0] as char));
        }
    }
    if s == "~" || s.starts_with("~/") {
        out.push(format!("{}{}", w.home, &s[1..]));
    }
    out
}

/// A guarded folder in each form a
/// canonical path can take: long, and 8.3 short where its volume keeps short
/// names.
fn dir_forms(dir: &str, w: &Where) -> Vec<String> {
    let mut forms = vec![
        canon(dir, w)
            .unwrap_or_else(|| dir.replace('/', "\\").trim_end_matches('\\').to_lowercase()),
    ];
    if let Some(short) = short_path(dir) {
        let short = short.trim_end_matches('\\').to_lowercase();
        if !short.is_empty() && !forms.contains(&short) {
            forms.push(short);
        }
    }
    forms
}

/// A path as the file system
/// would open it, for comparing, lower case; off Windows as [canon_unix] says.
/// On Windows: backslashes; a `\\?\` or
/// `\\.\` prefix off; `\\localhost\c$\` (or this machine's name) as `c:\`; an
/// NTFS stream cut; each part's trailing dots and spaces off; then made full
/// against where claude runs, which also expands 8.3 short names where the
/// path, or a folder above it, is there. A path on another machine is only
/// tidied, never looked at. None when it cannot be made full.
pub fn canon(path: &str, w: &Where) -> Option<String> {
    if !cfg!(windows) {
        return canon_unix(path, &w.cwd);
    }
    let mut p = path.trim().replace('/', "\\");
    if p.is_empty() {
        return None;
    }
    for unc in ["\\\\?\\unc\\", "\\\\.\\unc\\"] {
        if p.to_lowercase().starts_with(unc) {
            p = format!("\\\\{}", &p[unc.len()..]);
        }
    }
    if p.starts_with("\\\\?\\") || p.starts_with("\\\\.\\") {
        p = p[4..].to_string();
    }
    if let Some(local) = administrative_share(&p, &w.machine) {
        p = local;
    }
    let from = if has_drive(&p) { 2 } else { 0 };
    if let Some(i) = p[from..].find(':') {
        p.truncate(from + i);
    }
    let parts: Vec<&str> = p
        .split('\\')
        .map(|s| {
            if s == "." || s == ".." {
                s
            } else {
                s.trim_end_matches(['.', ' '])
            }
        })
        .collect();
    let p = parts.join("\\");
    if p.is_empty() {
        return None;
    }
    if p.starts_with("\\\\") || (has_drive(&p) && network_drive(&p[..1])) {
        return Some(p.trim_end_matches('\\').to_lowercase());
    }
    let full = full_path(&p, &w.cwd)?;
    Some(long_form(&full).trim_end_matches('\\').to_lowercase())
}

/// [canon]'s other branch, a Mac's:
/// `[IO.Path]::GetFullPath` (against `cwd`; `.`, `..` and doubled slashes
/// settled), then backslashes, the trailing ones off, lower case. Nothing
/// else: a colon, a trailing dot or space and a backslash are all parts of a
/// Mac name, so none is cut - by the Windows rule `/x:/../<data>/config.json`
/// was `/x`, and passed. No symlink is resolved.
/// Built on every target, so every test run holds it to
/// native/vectors/permit-path-mac.json.
pub fn canon_unix(path: &str, cwd: &str) -> Option<String> {
    let p = path.trim();
    if p.is_empty() || p.contains('\0') {
        return None;
    }
    let joined = if p.starts_with('/') {
        p.to_string()
    } else if cwd.is_empty() {
        return None;
    } else {
        format!("{cwd}/{p}")
    };
    let mut keep: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                keep.pop();
            }
            s => keep.push(s),
        }
    }
    let full = format!("\\{}", keep.join("\\"));
    Some(full.trim_end_matches('\\').to_lowercase())
}

fn has_drive(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

/// `\\localhost\c$\rest` (also `127.0.0.1` and this machine's name) as
/// `c:\rest`.
fn administrative_share(p: &str, machine: &str) -> Option<String> {
    let rest = p.strip_prefix("\\\\")?;
    let (host, rest) = rest.split_once('\\')?;
    if !(host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || (!machine.is_empty() && host.eq_ignore_ascii_case(machine)))
    {
        return None;
    }
    let (share, tail) = match rest.split_once('\\') {
        Some((s, t)) => (s, Some(t)),
        None => (rest, None),
    };
    let b = share.as_bytes();
    if b.len() != 2 || !b[0].is_ascii_alphabetic() || b[1] != b'$' {
        return None;
    }
    Some(match tail {
        Some(t) => format!("{}:\\{t}", b[0] as char),
        None => format!("{}:\\", b[0] as char),
    })
}

/// `[IO.Path]::GetFullPath` by hand: against `cwd`, `.` and `..` settled.
fn full_path(p: &str, cwd: &str) -> Option<String> {
    let joined = if has_drive(p) {
        if p[2..].starts_with('\\') {
            p.to_string()
        } else if has_drive(cwd) && cwd[..1].eq_ignore_ascii_case(&p[..1]) {
            format!("{}\\{}", cwd.trim_end_matches('\\'), &p[2..])
        } else {
            format!("{}\\{}", &p[..2], &p[2..])
        }
    } else if p.starts_with('\\') {
        format!("{}{p}", if has_drive(cwd) { &cwd[..2] } else { "" })
    } else if cwd.is_empty() {
        return None;
    } else {
        format!("{}\\{p}", cwd.trim_end_matches('\\'))
    };
    let (root, rest) = if has_drive(&joined) {
        joined.split_at(2)
    } else {
        ("", joined.as_str())
    };
    let mut keep: Vec<&str> = Vec::new();
    for part in rest.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                keep.pop();
            }
            s => keep.push(s),
        }
    }
    Some(format!("{root}\\{}", keep.join("\\")))
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetShortPathNameW};
    use windows::core::HSTRING;

    const DRIVE_REMOTE: u32 = 4;

    pub fn network_drive(letter: &str) -> bool {
        let root = HSTRING::from(format!("{}:\\", letter.to_uppercase()));
        // SAFETY: `root` is NUL-terminated and outlives the call.
        unsafe { GetDriveTypeW(&root) == DRIVE_REMOTE }
    }

    fn call(path: &str, f: impl Fn(&HSTRING, &mut [u16]) -> u32) -> Option<String> {
        let h = HSTRING::from(path);
        let mut buf = vec![0u16; 1024];
        let mut n = f(&h, &mut buf) as usize;
        if n > buf.len() {
            buf = vec![0u16; n];
            n = f(&h, &mut buf) as usize;
        }
        (n > 0 && n <= buf.len()).then(|| String::from_utf16_lossy(&buf[..n]))
    }

    pub fn short(path: &str) -> Option<String> {
        // SAFETY: both strings are valid for the call.
        call(path, |h, b| unsafe { GetShortPathNameW(h, Some(b)) })
    }
}

#[cfg(windows)]
fn network_drive(letter: &str) -> bool {
    win::network_drive(letter)
}

#[cfg(not(windows))]
fn network_drive(_: &str) -> bool {
    false
}

/// A UNC path, or one on
/// a mapped network drive.
pub fn network_path(path: &str) -> bool {
    let b = path.as_bytes();
    let slash = |i: usize| b.get(i).is_some_and(|c| matches!(c, b'\\' | b'/'));
    (slash(0) && slash(1)) || (has_drive(path) && network_drive(&path[..1]))
}

/// The 8.3 short name of a folder that is there, `GetFolder(...).ShortPath`.
#[cfg(windows)]
fn short_path(dir: &str) -> Option<String> {
    Path::new(dir).is_dir().then(|| win::short(dir)).flatten()
}

#[cfg(not(windows))]
fn short_path(_: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    use super::*;

    #[cfg(windows)]
    #[test]
    fn the_os_names_the_profile_and_the_machine() {
        let os = Where::from_os();
        let env = Where::here();
        assert!(os.home.eq_ignore_ascii_case(&env.home), "{}", os.home);
        assert!(
            os.machine.eq_ignore_ascii_case(&env.machine),
            "{}",
            os.machine
        );
        assert_eq!(os.cwd, env.cwd);
    }

    /// The Mac spellings of the home folder change nothing on Windows.
    #[cfg(windows)]
    #[test]
    fn a_windows_path_is_read_as_before() {
        let w = w("C:\\x");
        for p in ["$HOME/x", "${HOME}/x", "a\\ b"] {
            assert_eq!(super::path_forms(p, &w), [p]);
        }
    }

    #[test]
    fn a_shells_words_lose_their_quotes_and_backslashes() {
        assert_eq!(
            super::shell_words("cat \"$HOME\"/a\\ b 'c d'\\\ne|f \"g\\h\\\"i\""),
            ["cat", "$HOME/a b", "c de", "f", "g\\h\"i"]
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_macs_name_is_asked_of_the_os_with_no_domain() {
        let name = super::Where::from_os().machine;
        assert!(!name.is_empty() && !name.contains('.'), "{name}");
    }

    #[cfg(windows)]
    fn w(cwd: &str) -> Where {
        Where {
            home: r"C:\Users\Me".into(),
            cwd: cwd.into(),
            machine: "BOX".into(),
        }
    }

    #[cfg(windows)]
    fn names(command: &str, dir: &str, cwd: &str) -> bool {
        command_names_dir_in(command, dir, &w(cwd))
    }

    #[cfg(windows)]
    const DIR: &str = r"C:\chatq\data";

    #[cfg(windows)]
    #[test]
    fn a_command_names_the_folder_in_the_forms_a_shell_takes() {
        for c in [
            "type C:/chatq/data/config.json",
            r"type c:\CHATQ\DATA\x",
            "cat /c/chatq/data/replies.json",
            "cat /mnt/c/chatq/data/x",
            "cat /cygdrive/c/chatq/data/x",
            r"Get-Content '\\?\C:\chatq\data\config.json'",
            r"type \\localhost\c$\chatq\data\x",
            r"type \\BOX\C$\chatq\data\x",
            r"type C:\chatq\data\config.json::$DATA",
            r"type C:\chatq\data.\x",
            r"echo hi > C:\chatq\data\..\data\x",
            "cd 'C:/chatq/data' ; ls",
        ] {
            assert!(names(c, DIR, r"C:\work"), "{c}");
        }
        for c in [
            "",
            "ls",
            "cargo test",
            r"type C:\chatq\dat\x",
            // a name that merely begins with the folder's is not a path in it
            // (a command containing the folder's text is, by the rule's
            // text test)
            r"echo C:\chatq\datum",
            "git log HEAD~1 -- src/a.cs && curl https://example.com/data/x",
        ] {
            assert!(!names(c, DIR, r"C:\work"), "{c}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_home_folder_goes_by_its_shell_names() {
        let dir = r"C:\Users\Me\chatq\data";
        for c in [
            "type ~/chatq/data/x",
            r"type $HOME\chatq\data\x",
            "type ${HOME}/chatq/data/x",
            "type $env:USERPROFILE/chatq/data/x",
            r"type %USERPROFILE%\chatq\data\x",
        ] {
            assert!(names(c, dir, r"C:\work"), "{c}");
        }
        assert!(!names("type ~/chatq/other/x", dir, r"C:\work"));
    }

    #[cfg(windows)]
    #[test]
    fn a_relative_path_and_the_working_folder_count() {
        assert!(names(r"type data\config.json", DIR, r"C:\chatq"));
        assert!(!names(r"type data\config.json", DIR, r"C:\work"));
        assert!(names(r"type ..\data\x", DIR, r"C:\chatq\sub"));
        // run inside the folder, or under it: any command does
        assert!(names("ls", DIR, DIR));
        assert!(names("ls", DIR, r"C:\chatq\data\sub"));
        assert!(!names("ls", DIR, r"C:\chatq"));
    }

    #[cfg(windows)]
    #[test]
    fn a_path_is_under_a_folder_by_its_canonical_form() {
        let w = w(r"C:\chatq\sub");
        let forms = dir_forms(DIR, &w);
        assert_eq!(forms, [r"c:\chatq\data"]);
        let t = |p: &str| under(p, &forms, false, &w);
        assert!(t(r"C:\chatq\data"));
        assert!(t(r"C:\chatq\data\a\b"));
        assert!(t("c:/CHATQ/Data/x"));
        assert!(t("/c/chatq/data/x"));
        assert!(t(r"..\data\x"));
        assert!(t(r"\\localhost\c$\chatq\data\x"));
        assert!(t(r"\\?\C:\chatq\data\x"));
        assert!(!t(r"C:\chatq\database"));
        assert!(!t(r"C:\chatq\data\..\x"));
        assert!(!t(r"C:\chatq"));
        assert!(!t(""));
    }

    #[cfg(windows)]
    #[test]
    fn a_path_that_cannot_be_made_full_is_in_unless_lenient() {
        let w = w("");
        let forms = dir_forms(DIR, &w);
        // no working folder to make `x` full against
        assert!(under("x", &forms, false, &w));
        assert!(!under("x", &forms, true, &w));
    }

    #[cfg(windows)]
    #[test]
    fn a_short_name_of_a_folder_that_is_there_names_it() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/core-permit");
        std::fs::create_dir_all(d.join("a long folder name")).unwrap();
        let d = d.canonicalize().unwrap();
        let dir = d.join("a long folder name");
        let dir = dir
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_string();
        let Some(short) = short_path(&dir) else {
            return;
        };
        if short.eq_ignore_ascii_case(&dir) {
            return; // the volume keeps no short names
        }
        let w = Where::here();
        assert!(command_names_dir_in(&format!("type {short}\\x"), &dir, &w));
        assert!(under(
            &format!("{short}\\x"),
            &dir_forms(&dir, &w),
            false,
            &w
        ));
        assert!(!under(
            &format!("{short}X\\x"),
            &dir_forms(&dir, &w),
            false,
            &w
        ));
    }
}
