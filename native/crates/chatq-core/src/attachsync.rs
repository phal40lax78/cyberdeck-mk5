//! The files that come with a new job, and the files its prompt links to:
//! [Save-ChatqAttachSources](src/queue.ps1) and
//! [Add-ChatqAttachment](src/queue.ps1) (the console's staged files into
//! `data/queue/<job id>/`, moved or copied, taken back when one fails), and
//! [Sync-ChatqAttachments](src/queue.ps1) with
//! [Get-ChatqPromptLinks](src/queue.ps1) (a `![alt](path)` or `[text](path)`
//! that points into `data/queue/` brings that file into the job's folder and
//! is pointed at it), as [Register-ChatqJob](src/commands.ps1) runs it.
//! [jobstore::create_job_with](crate::jobstore::create_job_with) calls both,
//! in [New-ChatqJob](src/commands.ps1)'s order: the files before the prompt
//! file is written, the sync after the job's .json is. Parity is the value
//! read back (SPEC 2.2). Vector: native/vectors/jobs-attach-sync.json.
//!
//! [Clear-ChatqStrayFiles](src/queue.ps1) is not on this path: only the
//! watcher calls it, so it is not ported here.
//!
//! Ported as the PowerShell does it, quirks included:
//! - a link is found by the one pattern, on the whole prompt file, header
//!   and title too; its target is trimmed of `<` `>` and white space, a
//!   drive path is taken as it is, a URL (`[A-Za-z][\w+.-]*:`) or a path of
//!   two slashes is none, any other is read as an escaped (`%20`) path under
//!   the queue folder, made full as `GetFullPath` makes it (`.` and `..`, a
//!   trailing dot, `/` as `\`), and is a link only if it is inside the queue
//!   folder and a file there; nothing is touched on disk before those string
//!   checks;
//! - the same file linked twice is brought in once (by its lower-cased path)
//!   and every link to it is rewritten, from the end backwards, to
//!   `<job id>/<name>`; a link already in the job's own folder, and one to a
//!   `.md`, `.json` or `.cancel` of the queue's root, is left alone;
//! - a file in another job's folder (`<top>.json` is in the queue) is
//!   copied, any other is moved, and the folder it came out of goes if it
//!   is then empty (hidden files count);
//! - a file that cannot be moved or copied is listed (its full path, once for
//!   each link to it) and its link left as it was;
//! - a name goes in as `[^\w.\-]+` made `-` (.NET's `\w`: a letter, a
//!   non-spacing mark, a decimal digit or a connector, in UTF-16 units, so
//!   an astral character is none), `file` if only dots and dashes are left,
//!   and a name already in the folder gets `-2`, `-3` before its extension
//!   (`.env` has none, so it is `-2.env`); the copy's creation time is set to
//!   now, which is the order [attach::list] lists in.
//!
//! Where Rust cannot be sure to do what PowerShell does, nothing is written
//! and the Send is left to the step ([leave_to_step], and a copy that fails
//! for a reason it has no PowerShell words for, taken back first), so the
//! step says what PowerShell says. That is for a caller that has a step to
//! fall back to ([Attach::step]: the console's Send); the others
//! (auto-continue, the restart) queue as before, their links not synced:
//! - a source that is not written as its own full path (the words of a
//!   failure quote it as PowerShell resolves it);
//! - a source or a link at 260 characters or more (`GetFullPath` throws in
//!   Windows PowerShell 5.1 only), or a name that would be that long in the
//!   job's folder;
//! - a source that is a folder or hidden, or a source or linked file that is
//!   a reparse point (a symbolic link or junction); a hidden file linked
//!   from the queue is taken in and listed as missed, as PowerShell does
//!   (its `Get-Item` cannot find it), and its link is left;
//! - a name Windows reserves (`CON`, `NUL`, `COM1`) in a source or a link;
//! - a `:` inside a link's path (a stream: 5.1 throws on it, 7 does not);
//! - a linked path with a letter whose lower case is more than one
//!   (`ToLowerInvariant`'s one-for-one is what the dedupe key relies on);
//! - a failure of the move or copy other than a file that is gone before it
//!   is tried or open elsewhere (a sharing violation), whose words the
//!   vector pins; a failure of a link's own file is listed as missed, as
//!   PowerShell lists every failure there.
//!
//! Known, not guarded: the Unicode tables (`\w`, lower case) are the
//! crate's, not the edition's, so a character assigned after Windows
//! PowerShell 5.1's tables (which differ from pwsh 7's) may be a letter
//! here; the prompt file's text is saved with the rewritten links and a
//! failure to save is not raised, where PowerShell would throw.

use crate::attach;
use crate::fsx;
use crate::paths::Paths;
use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// A path of this many UTF-16 units or more is where Windows PowerShell 5.1's
/// `GetFullPath` throws.
const MAX_PATH: usize = 260;

/// `-Sources` and `-MoveSources` of [New-ChatqJob](src/commands.ps1): the
/// paths of files to go in with the prompt (an empty one is skipped), and
/// whether they are the console's own staged copies, which move in rather
/// than being copied.
#[derive(Clone, Copy, Debug, Default)]
pub struct Attach<'a> {
    pub files: &'a [String],
    pub moved: bool,
    /// the caller can hand a Send [leave_to_step] names to the step, which
    /// then writes nothing here. Where not (the default: auto-continue's
    /// and the restart's own jobs), such a prompt is queued as it was before
    /// this port, its links not synced.
    pub step: bool,
}

impl Attach<'_> {
    fn given(&self) -> impl Iterator<Item = &String> {
        self.files.iter().filter(|f| !f.is_empty())
    }

    /// `$hasFiles`: there is a file to take in.
    pub fn any(&self) -> bool {
        self.given().next().is_some()
    }
}

/// Why a job was not made, other than by one of the refusals a caller reads
/// in [crate::jobstore]'s words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// New-ChatqJob's own words
    Said(String),
    /// nothing written; the step is to answer, for the reason given
    Step(&'static str),
}

/// .NET's `\w`: `[\p{L}\p{Mn}\p{Nd}\p{Pc}]`, in UTF-16 units, so no astral
/// character is one.
fn is_word(c: char) -> bool {
    static WORD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[\p{L}\p{Mn}\p{Nd}\p{Pc}]$").expect("the word class"));
    (c as u32) <= 0xFFFF && WORD.is_match(c.encode_utf8(&mut [0; 4]))
}

/// `[^\w.\-]+`
fn sanitise(name: &str) -> String {
    static NONWORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:[^\p{L}\p{Mn}\p{Nd}\p{Pc}.\-]|[\x{10000}-\x{10FFFF}])+")
            .expect("the name pattern")
    });
    NONWORD.replace_all(name, "-").into_owned()
}

/// `[System.IO.Path]::GetFileName`: what follows the last `\`, `/` or `:`.
fn file_name(p: &str) -> &str {
    p.rfind(['\\', '/', ':']).map_or(p, |i| &p[i + 1..])
}

/// `[System.IO.Path]::GetExtension` of a bare name: from the last dot, none
/// when that dot is the last character.
fn extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i + 1 < name.len() => &name[i..],
        _ => "",
    }
}

/// `[System.IO.Path]::GetFileNameWithoutExtension` of a bare name: up to the
/// last dot (`a.` is `a`, `.env` is empty).
fn without_extension(name: &str) -> &str {
    name.rfind('.').map_or(name, |i| &name[..i])
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `[System.IO.Path]::GetFullPath`, where it does not throw.
fn full(p: impl AsRef<Path>) -> Option<String> {
    std::path::absolute(p)
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
}

/// `-eq 'a' -in` and `StartsWith(.., OrdinalIgnoreCase)`, char by char.
fn starts_with_ci(s: &str, prefix: &str) -> bool {
    let mut it = s.chars();
    prefix.chars().all(|p| {
        it.next()
            .is_some_and(|c| c == p || c.to_uppercase().eq(p.to_uppercase()))
    })
}

/// A name Windows keeps for a device: `CON`, `PRN`, `AUX`, `NUL`, `COM0` to
/// `COM9`, `LPT0` to `LPT9`, with or without an extension.
fn reserved(segment: &str) -> bool {
    let stem = segment
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ')
        .to_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) {
        return true;
    }
    let cs: Vec<char> = stem.chars().collect();
    cs.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && (cs[3].is_ascii_digit() || matches!(cs[3], '\u{b9}' | '\u{b2}' | '\u{b3}'))
}

fn reserved_in(path: &str) -> bool {
    path.split(['\\', '/']).any(reserved)
}

/// A symbolic link, junction or other reparse point.
#[cfg(windows)]
fn reparse(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn reparse(m: &fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

/// `[uri]::UnescapeDataString`: each run of `%XX` read as UTF-8, a byte that
/// is not part of a valid sequence left as its `%XX` as written, a `%` that
/// begins no escape left alone.
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |i: usize| -> Option<u8> {
        let pair = b.get(i + 1..i + 3)?;
        if b[i] != b'%' || !pair.iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
        u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()
    };
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if hex(i).is_none() {
            let c = s[i..].chars().next().unwrap_or_default();
            out.push(c);
            i += c.len_utf8().max(1);
            continue;
        }
        let start = i;
        let mut run = Vec::new();
        while let Some(v) = hex(i) {
            run.push(v);
            i += 3;
        }
        let mut k = 0;
        while k < run.len() {
            let rest = &run[k..];
            let bad = match std::str::from_utf8(rest) {
                Ok(t) => {
                    out.push_str(t);
                    break;
                }
                Err(e) => {
                    let good = e.valid_up_to();
                    out.push_str(std::str::from_utf8(&rest[..good]).unwrap_or_default());
                    k += good;
                    e.error_len().unwrap_or(rest.len() - good)
                }
            };
            out.push_str(&s[start + 3 * k..start + 3 * (k + bad)]);
            k += bad;
        }
    }
    out
}

/// A link of a prompt: where its target sits in the text, and the full path
/// it names.
pub(crate) struct Link {
    index: usize,
    length: usize,
    pub(crate) path: String,
}

/// What [scan] found, and what it was not sure of.
pub(crate) struct Scan {
    pub(crate) links: Vec<Link>,
    pub(crate) unsure: Option<&'static str>,
}

/// `$queue` of [Get-ChatqPromptLinks](src/queue.ps1) before its separator.
fn queue_root(paths: &Paths) -> Option<String> {
    full(paths.queue_dir()).map(|q| q.trim_end_matches(['\\', '/']).to_string())
}

/// [Get-ChatqPromptLinks](src/queue.ps1): every link of `text` that names a
/// file inside the queue folder, in order.
pub(crate) fn scan(paths: &Paths, text: &str) -> Scan {
    static LINK: LazyLock<Regex> = LazyLock::new(|| {
        // .NET's `\s`: [\f\n\r\t\v\x85\p{Z}]
        let sp = r"[\x09-\x0d\x{85}\p{Z}]";
        let no = r"\x09-\x0d\x{85}\p{Z}";
        Regex::new(&format!(
            r#"!?\[[^\]\r\n]*\]\({sp}*(<[^>\r\n]+>|(?:[^(){no}]|\([^(){no}]*\))+)(?:{sp}+"[^"\r\n]*")?{sp}*\)"#
        ))
        .expect("the link pattern")
    });
    let mut scan = Scan {
        links: Vec::new(),
        unsure: None,
    };
    let Some(root) = queue_root(paths) else {
        scan.unsure = Some("a queue folder path Windows would not make full");
        return scan;
    };
    let prefix = format!("{root}\\");
    for m in LINK.captures_iter(text) {
        let Some(g) = m.get(1) else { continue };
        let p = g.as_str().trim_matches(['<', '>']).trim();
        let pb = p.as_bytes();
        let sep = |i: usize| matches!(pb.get(i), Some(b'\\' | b'/'));
        let drive =
            pb.first().is_some_and(u8::is_ascii_alphabetic) && pb.get(1) == Some(&b':') && sep(2);
        let cand = if drive {
            if p[2..].contains(':') {
                scan.unsure = Some("a ':' inside a link's path");
            }
            if reserved_in(&p[2..]) {
                scan.unsure = Some("a name Windows reserves in a link's path");
            }
            p.to_string()
        } else if is_url(p) || (sep(0) && sep(1)) {
            continue;
        } else {
            let rel = unescape(p);
            if rel.contains(':') {
                scan.unsure = Some("a ':' inside a link's path");
            }
            if reserved_in(&rel) {
                scan.unsure = Some("a name Windows reserves in a link's path");
            }
            format!("{}\\{rel}", paths.queue_dir().to_string_lossy())
        };
        let Some(path) = full(&cand) else { continue };
        if !starts_with_ci(&path, &prefix) {
            continue;
        }
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if units(&path) >= MAX_PATH {
            scan.unsure = Some("a link's path of 260 characters or more");
        }
        if fs::symlink_metadata(&path).is_ok_and(|m| reparse(&m)) {
            scan.unsure = Some("a link to a symbolic link or junction");
        }
        if path.chars().any(|c| c.to_lowercase().count() != 1) {
            scan.unsure = Some("a link's path with a letter that lower-cases to more than one");
        }
        scan.links.push(Link {
            index: g.start(),
            length: g.len(),
            path,
        });
    }
    scan
}

/// `^[a-zA-Z][\w+.-]*:`
fn is_url(p: &str) -> bool {
    let mut cs = p.chars();
    if !cs.next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    for c in cs {
        if c == ':' {
            return true;
        }
        if !(is_word(c) || matches!(c, '+' | '.' | '-')) {
            return false;
        }
    }
    false
}

/// What is to be left to the step, as the module's note lists it, or None.
/// `dir` is the job's folder, `text` the prompt file as it will be written,
/// `no_links` that the sync is not run. Looks at the disk and writes nothing.
///
/// Deferred: DEFERRED.md "What the console still leaves to steps"
pub fn leave_to_step(
    paths: &Paths,
    dir: &Path,
    text: &str,
    att: &Attach,
    no_links: bool,
) -> Option<&'static str> {
    let dir_units = units(&dir.to_string_lossy());
    let too_long = |name: &str| dir_units + 1 + units(&sanitise(name)) + 8 >= MAX_PATH;
    for s in att.given() {
        if full(s).as_deref() != Some(s.as_str()) {
            return Some("a file that is not written as its full path");
        }
        if units(s) >= MAX_PATH || too_long(file_name(s)) {
            return Some("a path of 260 characters or more");
        }
        if reserved_in(file_name(s)) {
            return Some("a name Windows reserves");
        }
        match fs::symlink_metadata(s) {
            Ok(m) if reparse(&m) => return Some("a file that is a symbolic link or junction"),
            Ok(m) if !m.is_file() => return Some("a source that is not a file"),
            Ok(m) if attach::hidden(&m) => return Some("a source that is hidden"),
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Some("a file that cannot be looked at");
            }
            _ => {}
        }
    }
    if no_links {
        return None;
    }
    let found = scan(paths, text);
    if found.unsure.is_none() && found.links.iter().any(|l| too_long(file_name(&l.path))) {
        return Some("a path of 260 characters or more");
    }
    found.unsure
}

/// `Move-Item`: a rename, and across volumes a copy and a delete.
fn move_file(from: &str, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        // ERROR_NOT_SAME_DEVICE
        Err(e) if e.raw_os_error() == Some(17) => {
            fs::copy(from, to)?;
            fs::remove_file(from).inspect_err(|_| {
                let _ = fs::remove_file(to);
            })
        }
        r => r,
    }
}

/// `$f.CreationTimeUtc = [datetime]::UtcNow`: a copy keeps its original's
/// times, and the order goes by when it came in. Failing is no matter.
#[cfg(windows)]
fn stamp_created(path: &Path) {
    use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
    const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
    let _ = fs::OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES)
        .open(path)
        .and_then(|f| f.set_times(fs::FileTimes::new().set_created(std::time::SystemTime::now())));
}

#[cfg(not(windows))]
fn stamp_created(_: &Path) {}

/// The words PowerShell's `-ErrorAction Stop` gives, for the two reasons the
/// vector pins: a file that is not there, and one open elsewhere.
fn gone(source: &str, moved: bool) -> String {
    if moved {
        format!("Cannot move item because the item at '{source}' does not exist.")
    } else {
        format!("Cannot find path '{source}' because it does not exist.")
    }
}

fn busy(source: &str, moved: bool) -> String {
    if moved {
        "The process cannot access the file because it is being used by another process.".into()
    } else {
        format!(
            "The process cannot access the file '{source}' because it is being used by another process."
        )
    }
}

/// [Add-ChatqAttachment](src/queue.ps1): one file into `dir` under a name
/// nothing else in it has, with no space in it. Ok is where it went and its
/// name. Err(Some) is PowerShell's words for a file gone or open elsewhere,
/// Err(None) any other failure.
fn put(dir: &Path, source: &str, moved: bool) -> Result<(PathBuf, String), Option<String>> {
    fs::create_dir_all(dir).map_err(|_| None)?;
    let name = sanitise(file_name(source));
    let name = if name.trim_matches(['.', '-']).is_empty() {
        "file".to_string()
    } else {
        name
    };
    let (base, ext) = (without_extension(&name), extension(&name));
    let mut dest = dir.join(&name);
    let mut n = 2;
    while dest.exists() {
        dest = dir.join(format!("{base}-{n}{ext}"));
        n += 1;
    }
    match fs::metadata(source) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Some(gone(source, moved))),
        Err(_) => return Err(None),
        Ok(_) => {}
    }
    let done = if moved {
        move_file(source, &dest)
    } else {
        fs::copy(source, &dest).map(|_| ())
    };
    if let Err(e) = done {
        // ERROR_SHARING_VIOLATION
        return Err((e.raw_os_error() == Some(32)).then(|| busy(source, moved)));
    }
    // `Get-Item` without -Force does not find a hidden file: the file is in,
    // and PowerShell throws as if it were not
    if fs::metadata(&dest).is_ok_and(|m| attach::hidden(&m)) {
        return Err(None);
    }
    stamp_created(&dest);
    let got = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or(name);
    Ok((dest, got))
}

/// What [save_sources] brought in: where each file went, and for a moved one
/// where it came from.
pub type Taken = Vec<(PathBuf, Option<String>)>;

/// [Save-ChatqAttachSources](src/queue.ps1)'s `catch`: what was taken in put
/// back - a moved file moved back, a copy removed - and the folder `dir` if
/// it is then empty.
pub fn put_back(dir: &Path, taken: &Taken) {
    for (to, from) in taken {
        let _ = match from {
            Some(from) => fs::rename(to, from),
            None => fs::remove_file(to),
        };
    }
    if !fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some()) {
        let _ = fs::remove_dir(dir);
    }
}

/// [Save-ChatqAttachSources](src/queue.ps1): the files into `dir`, in order;
/// one that cannot go stops it, having put back what it took
/// ([put_back]). Stop::Said holds PowerShell's words for it, Stop::Step a
/// failure it has none for. What went in is given back, for a caller whose
/// next write fails: PowerShell's `New-ChatqJob` leaves the files in the
/// job's folder then, and the console's chips name paths that are gone; here
/// they are put back.
pub fn save_sources(dir: &Path, att: &Attach) -> Result<Taken, Stop> {
    let mut added: Taken = Vec::new();
    for s in att.given() {
        match put(dir, s, att.moved) {
            Ok((to, _)) => added.push((to, att.moved.then(|| s.clone()))),
            Err(why) => {
                put_back(dir, &added);
                return Err(match why {
                    Some(words) => Stop::Said(words),
                    None => Stop::Step("a file that Windows would not copy or move"),
                });
            }
        }
    }
    Ok(added)
}

/// [Sync-ChatqAttachments](src/queue.ps1) of the job `id` whose prompt file
/// is `prompt`: the files its links name in the queue folder brought into
/// the job's folder, the links pointed at them. Returns the full paths it
/// could not take in, one for each link.
pub fn sync(paths: &Paths, id: &str, prompt: &Path) -> Vec<String> {
    if !prompt.is_file() {
        return Vec::new();
    }
    let Ok(bytes) = fs::read(prompt) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_string();
    let (Some(dir), Some(queue)) = (full(paths.queue_dir().join(id)), queue_root(paths)) else {
        return Vec::new();
    };
    let links = scan(paths, &text).links;
    // char by char: `str::to_lowercase` turns a capital sigma at the end of a
    // word into the final sigma, which `ToLowerInvariant` never does
    let key = |p: &str| p.chars().flat_map(char::to_lowercase).collect::<String>();
    let mut new: HashMap<String, String> = HashMap::new();
    let mut failed = Vec::new();
    for l in &links {
        let k = key(&l.path);
        if new.contains_key(&k) || starts_with_ci(&l.path, &format!("{dir}\\")) {
            continue;
        }
        let rel: String = l.path.chars().skip(queue.chars().count() + 1).collect();
        let top = rel.split(['\\', '/']).next().unwrap_or_default();
        let at_root = !rel.contains(['\\', '/']);
        if at_root
            && [".md", ".json", ".cancel"]
                .iter()
                .any(|e| extension(&rel).eq_ignore_ascii_case(e))
        {
            continue;
        }
        let other_job = !at_root && paths.queue_dir().join(format!("{top}.json")).exists();
        let Ok((_, name)) = put(Path::new(&dir), &l.path, !other_job) else {
            failed.push(l.path.clone());
            continue;
        };
        new.insert(k, format!("{id}/{name}"));
        if !at_root
            && !other_job
            && let Some(from) = Path::new(&l.path).parent()
            && fs::read_dir(from).is_ok_and(|mut d| d.next().is_none())
        {
            let _ = fs::remove_dir(from);
        }
    }
    if !new.is_empty() {
        // from the end backwards, so each rewrite leaves the earlier
        // positions true
        for l in links.iter().rev() {
            if let Some(to) = new.get(&key(&l.path)) {
                text.replace_range(l.index..l.index + l.length, to);
            }
        }
        let _ = fsx::save_text(prompt, &text);
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_percent_escape_is_read_as_dot_net_reads_it() {
        // probed under Windows PowerShell 5.1 and pwsh 7, which agree
        assert_eq!(unescape("a%20b%C3%A9b"), "a b\u{e9}b");
        assert_eq!(unescape("a%C3%28b"), "a%C3(b");
        assert_eq!(unescape("a%E2%82%28b"), "a%E2%82(b");
        assert_eq!(unescape("a%E2%82b"), "a%E2%82b");
        assert_eq!(unescape("a%FFb"), "a%FFb");
        assert_eq!(unescape("a%C3"), "a%C3");
        assert_eq!(unescape("a%C3%C3%A9"), "a%C3\u{e9}");
        assert_eq!(unescape("a%F0%9F%98%80b"), "a\u{1f600}b");
        assert_eq!(unescape("a%F0%9F%98b"), "a%F0%9F%98b");
        assert_eq!(unescape("a%ED%A0%80b"), "a%ED%A0%80b");
        assert_eq!(unescape("a%C0%80b"), "a%C0%80b");
        assert_eq!(unescape("a%41%2541"), "aA%41");
        assert_eq!(unescape("a%zzb%4"), "a%zzb%4");
        assert_eq!(unescape("a%E2%82%AC%E2%82"), "a\u{20ac}%E2%82");
        assert_eq!(unescape("%c3%a9"), "\u{e9}");
        assert_eq!(unescape("a%80b"), "a%80b");
    }

    #[test]
    fn a_name_goes_in_as_powershell_names_it() {
        assert_eq!(sanitise("my shot (1).png"), "my-shot-1-.png");
        assert_eq!(sanitise("a\u{1f600}b"), "a-b");
        assert_eq!(sanitise("\u{d55c}\u{ae00} x.png"), "\u{d55c}\u{ae00}-x.png");
        assert_eq!(file_name("C:\\a\\b/c:d.png"), "d.png");
        assert_eq!(extension("a."), "");
        assert_eq!(without_extension("a."), "a");
        assert_eq!(extension(".gitignore"), ".gitignore");
        assert_eq!(without_extension(".gitignore"), "");
        assert_eq!(extension("a.tar.gz"), ".gz");
        assert_eq!(without_extension("a.tar.gz"), "a.tar");
    }

    #[test]
    fn a_target_is_a_url_as_the_pattern_says() {
        assert!(is_url("https://x"));
        assert!(is_url("C:shot.png"));
        assert!(is_url("x+y.z:shot.png"));
        assert!(is_url("mailto:a@b.c"));
        assert!(!is_url("shot.png"));
        assert!(!is_url("a/b:c"));
        assert!(!is_url("1a:b"));
        assert!(!is_url("a\u{1d49c}:b"));
    }

    #[test]
    fn a_device_name_is_reserved_with_or_without_an_extension() {
        for r in ["con", "NUL.txt", "Com1", "lpt9.x", "aux ", "COM\u{b2}"] {
            assert!(reserved(r), "{r}");
        }
        for r in ["conn", "com10", "shot.png", "nul-1", "com"] {
            assert!(!reserved(r), "{r}");
        }
    }

    #[test]
    fn what_comes_with_a_prompt_is_none_with_no_file() {
        let a = Attach::default();
        assert!(!a.any());
        let files = vec![String::new()];
        assert!(
            !Attach {
                files: &files,
                moved: true,
                ..Attach::default()
            }
            .any()
        );
    }
}
