// A skin pack as a plain .zip (docs/skin-pack.md, "A pack as a .zip"):
// import reads one, export writes one. The reader and the writer are
// written here, on flate2 and crc32fast, which png already pulls in, so
// no new package is built.
//
// The zip's central directory is the source of truth, and each local
// header is checked against it. An entry name is never turned into a
// path: it is compared, as bytes, with the 24 names a pack may hold
// ([PACK_FILES]) and written under that name. Nothing else in the zip
// reaches the disk. Every refusal is a [Fail::Refused] whose text is
// shown to the user as it is; a text built from the zip's own words goes
// through [clean] first.
//
// An import stages the pack in a folder of its own, checks it with the
// loader (skin::load_dir), then renames it into data/skins/<id>/. An old
// pack with that id is asked about first, and then kept in
// data/skins/.replaced/, never deleted.

use std::borrow::Cow;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{MAIN_SEPARATOR, MAIN_SEPARATOR_STR, Path, PathBuf};
use std::time::Duration;

use chatq_core::zipname::DEVICES;
use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::mood::Phrases;
use crate::skin;

/// The 24 names a pack holds, in the order export writes them.
pub const PACK_FILES: [&str; 24] = [
    "skin.json",
    "lines.json",
    "moodmap.json",
    "voice.md",
    "LICENSE",
    "NOTICE",
    "stills/tray.png",
    "moods/idle.json",
    "moods/idle.png",
    "moods/ready.json",
    "moods/ready.png",
    "moods/pleased.json",
    "moods/pleased.png",
    "moods/sad.json",
    "moods/sad.png",
    "moods/smug.json",
    "moods/smug.png",
    "moods/angry.json",
    "moods/angry.png",
    "moods/scared.json",
    "moods/scared.png",
    "moods/swap.json",
    "moods/swap.png",
    "device.cqs",
];

/// The .zip's size, its entries, its list of entries, and an id's length.
pub const MAX_ZIP: u64 = 104_857_600;
pub const MAX_ENTRIES: u64 = 4_096;
pub const MAX_DIR: u64 = 4_194_304;
pub const MAX_ID: usize = 64;

/// The most bytes a file of a pack may have: a .png, lines.json, the
/// prose files, the desk device's own pack (its limit there), and the rest (skin.json, moodmap.json, a mood's .json).
pub fn cap(name: &str) -> u64 {
    if name.ends_with(".png") {
        skin::MAX_PNG_BYTES
    } else if name == "lines.json" {
        4 * 1024 * 1024
    } else if matches!(name, "voice.md" | "LICENSE" | "NOTICE") {
        1024 * 1024
    } else if name == "device.cqs" {
        6 * 1024 * 1024
    } else {
        64 * 1024
    }
}

/// [cap] as the refusals say it.
fn cap_words(name: &str) -> &'static str {
    match cap(name) {
        skin::MAX_PNG_BYTES => "8 MB",
        c if c == 6 * 1024 * 1024 => "6 MB",
        c if c == 4 * 1024 * 1024 => "4 MB",
        c if c == 1024 * 1024 => "1 MB",
        _ => "64 KB",
    }
}

/// Text that came from a zip, fit to show: every control character and
/// bidi control becomes `?`, then it is cut to `max` characters with
/// `...` after a cut, so a hostile name cannot fake a box's words or
/// overflow a pipe.
pub fn clean(s: &str, max: usize) -> String {
    let mut out: String = s
        .chars()
        .map(|c| {
            if matches!(c,
                '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            {
                '?'
            } else {
                c
            }
        })
        .collect();
    if let Some((cut, _)) = out.char_indices().nth(max) {
        out.truncate(cut);
        out.push_str("...");
    }
    out
}

/// A pack with the zip's id is there already.
#[derive(Clone, Debug, PartialEq)]
pub struct Exists {
    pub id: String,
    pub name: String,
    pub version: String,
    pub old_name: String,
    pub old_version: String,
}

/// Why an import or export did not happen: refused, with the text to show
/// (and whether to offer the format page), or the user said no to a
/// replace.
#[derive(Debug, PartialEq)]
pub enum Fail {
    Refused { text: String, help: bool },
    Kept(Exists),
}

/// What an import did. `replaced` is `.replaced/<backup>` or "";
/// `skipped` holds the first 20 left-out names, `skipped_count` all of
/// them; `notes` are the loader's, all of them.
#[derive(Debug, PartialEq)]
pub struct Imported {
    pub id: String,
    pub name: String,
    pub version: String,
    pub replaced: String,
    pub skipped: Vec<String>,
    pub skipped_count: usize,
    pub notes: Vec<String>,
}

/// What an export wrote: the id in the zip (a starter's is new).
#[derive(Debug, PartialEq)]
pub struct Exported {
    pub id: String,
    pub name: String,
    pub version: String,
    pub files: usize,
    pub starter: bool,
}

fn no(text: String) -> Fail {
    Fail::Refused { text, help: false }
}

fn help(text: String) -> Fail {
    Fail::Refused { text, help: true }
}

fn damaged(what: &str) -> Fail {
    help(format!(
        "The .zip is damaged: {what}. Zip the pack folder again."
    ))
}

fn not_zip() -> Fail {
    help("This file is not a .zip, or it is damaged.".into())
}

fn bad_list() -> Fail {
    damaged("its entry list does not read")
}

fn zip64() -> Fail {
    help("This .zip is ZIP64, made for archives over 4 GB; a skin pack is far smaller. Zip the pack folder alone.".into())
}

fn split() -> Fail {
    help("This .zip is split into parts. Join it into one .zip first.".into())
}

/// A path as the texts show it, this system's separator between folders.
fn show(p: &Path) -> String {
    let text = p.display().to_string();
    if cfg!(windows) {
        text.replace('/', "\\")
    } else {
        text
    }
}

fn write_fail(skins: &Path, e: &io::Error) -> Fail {
    no(format!("Could not write the pack to {}: {e}", show(skins)))
}

fn load_fail(what: &str) -> Fail {
    help(format!(
        "This pack does not load: {}. The pack's author needs to fix that file.",
        clean(what, 120)
    ))
}

/// A pack made for a skin pack format newer than the loader reads: the
/// fix is a newer Mk5, not the pack.
fn newer_format(major: u64) -> String {
    format!(
        "This pack is made for a newer skin pack format ({major}); this overlay reads {}. Update Mk5 (Chat Manager: Install terminal commands), then import again.",
        skin::FORMAT.0
    )
}

/// A read of the .zip that failed: a short read is a damaged list, any
/// other error is itself.
fn rd(e: io::Error) -> Fail {
    if e.kind() == io::ErrorKind::UnexpectedEof {
        bad_list()
    } else {
        no(format!("Could not read the .zip: {e}"))
    }
}

fn lossy(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// A symlink or a junction: a reparse point that stands for another path
/// (std's is_symlink on Windows tests the tag's name-surrogate bit). A
/// OneDrive placeholder is a reparse point too, but it is the file itself,
/// so it is no link.
fn is_link(m: &std::fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

/// `f` again, up to 5 tries 200 ms apart, while `again` says the error is
/// worth another go (an antivirus or Explorer holding a handle lets go
/// in moments).
fn retry<T>(
    mut f: impl FnMut() -> io::Result<T>,
    again: impl Fn(&io::Error) -> bool,
) -> io::Result<T> {
    let mut tries = 1;
    loop {
        match f() {
            Err(e) if tries < 5 && again(&e) => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(200));
            }
            r => return r,
        }
    }
}

/// The lock on data/skins/, held for as long as the file lives. It makes
/// skins/ first (a fresh install has none, and chatq_core::fsx::try_lock
/// makes no folder), and tries again only while another process has the
/// lock.
fn lock(skins: &Path) -> Result<File, Fail> {
    std::fs::create_dir_all(skins).map_err(|e| write_fail(skins, &e))?;
    // 32 is Windows' sharing violation; WouldBlock is the same on unix
    let busy =
        |e: &io::Error| e.raw_os_error() == Some(32) || e.kind() == io::ErrorKind::WouldBlock;
    let path = skins.join(".lock");
    retry(|| chatq_core::fsx::try_lock(&path), busy).map_err(|e| {
        if busy(&e) {
            no("Another skin pack import or export is running. Try again when it ends.".into())
        } else {
            write_fail(skins, &e)
        }
    })
}

/// One record of the zip's central directory.
struct Entry {
    name: Vec<u8>,
    /// the name the texts use: a pack file's own, once the entry is taken
    label: String,
    flags: u16,
    method: u16,
    made_by: u16,
    attrs: u32,
    crc: u32,
    csize: u64,
    usize: u64,
    offset: u64,
    /// where the data starts, once the local header is read
    data_at: u64,
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The zip's entries and where its central directory starts, or why it
/// is no zip we read: too big, no end record, split, ZIP64, too many
/// entries, a list that does not read.
// Deferred: DEFERRED.md "Skin pack zips: Deflate64, ZIP64 and split archives"
fn entries(f: &mut File, len: u64) -> Result<(Vec<Entry>, u64), Fail> {
    if len > MAX_ZIP {
        return Err(help(
            "The .zip is over 100 MB; a skin pack is far smaller. Zip the pack folder alone."
                .into(),
        ));
    }
    if len < 22 {
        return Err(not_zip());
    }
    // the end record is 22 bytes and a comment of up to 65,535; a ZIP64
    // locator may sit 20 bytes before it
    let tail_len = len.min(65_557 + 20);
    f.seek(SeekFrom::Start(len - tail_len)).map_err(rd)?;
    let mut tail = vec![0; tail_len as usize];
    f.read_exact(&mut tail).map_err(rd)?;
    let i = (0..=tail.len() - 22)
        .rev()
        .find(|&i| {
            tail[i..i + 4] == *b"PK\x05\x06" && i + 22 + le16(&tail, i + 20) as usize == tail.len()
        })
        .ok_or_else(not_zip)?;
    let p = len - tail_len + i as u64;
    let e = &tail[i..];
    let (disk, cd_disk, on_disk, total) = (le16(e, 4), le16(e, 6), le16(e, 8), le16(e, 10));
    let (cd_size, cd_off) = (le32(e, 12), le32(e, 16));
    if disk != 0 || cd_disk != 0 || on_disk != total {
        return Err(split());
    }
    if total == 0xFFFF
        || cd_size == u32::MAX
        || cd_off == u32::MAX
        || (i >= 20 && tail[i - 20..i - 16] == *b"PK\x06\x07")
    {
        return Err(zip64());
    }
    if u64::from(total) > MAX_ENTRIES {
        return Err(help(
            "The .zip holds more than 4,096 entries. Zip the pack folder alone.".into(),
        ));
    }
    if u64::from(cd_size) > MAX_DIR {
        return Err(help(
            "The .zip's list of entries is over 4 MB. Zip the pack folder alone.".into(),
        ));
    }
    if u64::from(cd_off) + u64::from(cd_size) != p {
        return Err(bad_list());
    }

    let mut cd = vec![0; cd_size as usize];
    f.seek(SeekFrom::Start(u64::from(cd_off))).map_err(rd)?;
    f.read_exact(&mut cd).map_err(rd)?;
    let mut out = Vec::with_capacity(total as usize);
    let mut at = 0;
    for _ in 0..total {
        if cd.len() - at < 46 || cd[at..at + 4] != *b"PK\x01\x02" {
            return Err(bad_list());
        }
        let (nlen, xlen, clen) = (
            le16(&cd, at + 28) as usize,
            le16(&cd, at + 30) as usize,
            le16(&cd, at + 32) as usize,
        );
        let end = at + 46 + nlen + xlen + clen;
        if end > cd.len() {
            return Err(bad_list());
        }
        let (csize, size, offset) = (le32(&cd, at + 20), le32(&cd, at + 24), le32(&cd, at + 42));
        if [csize, size, offset].contains(&u32::MAX) {
            return Err(zip64());
        }
        if le16(&cd, at + 34) != 0 {
            return Err(split());
        }
        out.push(Entry {
            name: cd[at + 46..at + 46 + nlen].to_vec(),
            label: String::new(),
            flags: le16(&cd, at + 8),
            method: le16(&cd, at + 10),
            made_by: le16(&cd, at + 4),
            attrs: le32(&cd, at + 38),
            crc: le32(&cd, at + 16),
            csize: u64::from(csize),
            usize: u64::from(size),
            offset: u64::from(offset),
            data_at: 0,
        });
        at = end;
    }
    if at != cd.len() {
        return Err(bad_list());
    }
    Ok((out, u64::from(cd_off)))
}

/// An entry's bytes, inflated if need be, and held to its record: the
/// size it says, the crc it says. The data is read through `take`, so a
/// lie about a size reads no more than the cap.
fn read_entry(f: &mut File, e: &Entry, cap: u64) -> Result<Vec<u8>, Fail> {
    f.seek(SeekFrom::Start(e.data_at)).map_err(rd)?;
    let src = f.take(e.csize);
    let mut out = Vec::new();
    if e.method == 0 {
        src.take(cap + 1).read_to_end(&mut out).map_err(rd)?;
    } else {
        flate2::read::DeflateDecoder::new(src)
            .take(cap + 1)
            .read_to_end(&mut out)
            .map_err(|_| damaged(&format!("{} does not inflate", e.label)))?;
    }
    if out.len() as u64 != e.usize {
        return Err(damaged(&format!(
            "{} is not the size its entry says",
            e.label
        )));
    }
    if crc32fast::hash(&out) != e.crc {
        return Err(damaged(&format!("{} fails its checksum", e.label)));
    }
    Ok(out)
}

/// A staging folder that goes when the import is over, committed or not:
/// after a commit it has been renamed away and there is nothing to go.
struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `name` (a [PACK_FILES] name) written into the staging folder, its
/// folder made when first needed, the file new and flushed.
fn put(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    if let Some((folder, _)) = name.split_once('/') {
        match std::fs::create_dir(dir.join(folder)) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
    }
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dir.join(name))?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// What a pack folder holds that a pack does not (a link, a `.git`, a
/// draft, a video, a README): the paths, joined by this system's separator,
/// a folder shown with a trailing one and not walked. Only the top-level
/// moods and stills are walked; links are never followed.
fn extras(dir: &Path, rel: &str, out: &mut Vec<String>) -> io::Result<()> {
    let mut names = std::fs::read_dir(dir)?
        .map(|e| e.map(|e| e.file_name()))
        .collect::<io::Result<Vec<_>>>()?;
    names.sort();
    for n in names {
        let name = n.to_string_lossy().into_owned();
        let md = std::fs::symlink_metadata(dir.join(&n))?;
        let shown = format!("{rel}{name}");
        if is_link(&md) {
            out.push(shown);
        } else if md.is_dir() {
            if rel.is_empty()
                && (name.eq_ignore_ascii_case("moods") || name.eq_ignore_ascii_case("stills"))
            {
                extras(&dir.join(&n), &format!("{shown}{MAIN_SEPARATOR}"), out)?;
            } else {
                out.push(format!("{shown}{MAIN_SEPARATOR}"));
            }
        } else {
            let key = shown.replace('\\', "/");
            let ours = PACK_FILES.iter().any(|p| p.eq_ignore_ascii_case(&key))
                || name.eq_ignore_ascii_case("Thumbs.db")
                || name.eq_ignore_ascii_case("desktop.ini");
            if !ours {
                out.push(shown);
            }
        }
    }
    Ok(())
}

/// What [swap] did.
#[derive(Debug, PartialEq)]
enum Swapped {
    /// The old pack is in the backup and the staged one in its place.
    Done,
    /// The old pack was gone before the first move: nothing moved.
    Vanished,
}

/// Moves `target` to `backup` and `staged` into its place. If the second
/// move fails the first is undone. Each move is tried up to 5 times. A
/// `target` that is not there (it went while the ask was open) moves
/// nothing, and the caller puts `staged` in as for a new id.
// Deferred: DEFERRED.md "Skin pack zips: replaced packs kept with no pruning"
fn swap(target: &Path, staged: &Path, backup: &Path) -> io::Result<Swapped> {
    let again = |e: &io::Error| e.kind() != io::ErrorKind::NotFound;
    match retry(|| std::fs::rename(target, backup), again) {
        Err(e)
            if e.kind() == io::ErrorKind::NotFound
                && std::fs::symlink_metadata(target).is_err() =>
        {
            return Ok(Swapped::Vanished);
        }
        r => r?,
    }
    if let Err(e) = retry(|| std::fs::rename(staged, target), again) {
        let _ = retry(|| std::fs::rename(backup, target), again);
        return Err(e);
    }
    Ok(Swapped::Done)
}

/// The name in `.replaced/` for the pack `id` leaving now: free there.
fn backup_name(kept: &Path, id: &str, now: DateTime<Utc>) -> String {
    let stamp = format!("{id}-{}", now.format("%Y%m%dT%H%M%SZ"));
    let mut backup = stamp.clone();
    let mut n = 1;
    while std::fs::symlink_metadata(kept.join(&backup)).is_ok() {
        n += 1;
        backup = format!("{stamp}-{n}");
    }
    backup
}

/// Takes the pack in the folder `id` out of `<data>/skins/`, one that does
/// not load too: its folder moves to `.replaced/<backup>`, which is returned,
/// and nothing is deleted. `id` is a folder's name as skin::scan lists it.
// Deferred: DEFERRED.md "Skin pack zips: replaced packs kept with no pruning"
pub fn remove(data: &Path, id: &str, now: DateTime<Utc>) -> Result<String, Fail> {
    let skins = data.join("skins");
    let target = skins.join(id);
    // one plain name: no path out of skins/, none of its dot folders
    let plain = !id.starts_with('.') && Path::new(id).file_name().is_some_and(|n| n == id);
    if !plain || !target.is_dir() {
        return Err(no(format!(
            "No pack with the id \"{}\" is there.",
            clean(id, 120)
        )));
    }
    let _lock = lock(&skins)?;
    let kept = skins.join(".replaced");
    let backup = backup_name(&kept, id, now);
    std::fs::create_dir_all(&kept)
        .and_then(|()| {
            retry(
                || std::fs::rename(&target, kept.join(&backup)),
                |e| e.kind() != io::ErrorKind::NotFound,
            )
        })
        .map_err(|e| {
            no(format!(
                "Could not move {}: {e}. The pack is as it was.",
                show(&target)
            ))
        })?;
    Ok(format!(".replaced/{backup}"))
}

/// A staging folder made new: no create_dir_all, a folder that is there
/// already is not ours.
fn make_staging(path: &Path) -> io::Result<()> {
    std::fs::create_dir(path)
}

/// Takes the pack in `zip` into `<data>/skins/<id>/`, where `id` is
/// skin.json's. Every check passes before anything is asked, and nothing
/// reaches skins/ until the staged pack has loaded. If a pack with that
/// id is there and looks like a pack, `ask` decides; the old one goes to
/// `skins/.replaced/`.
pub fn import(
    data: &Path,
    zip: &Path,
    ask: &mut dyn FnMut(&Exists) -> bool,
    now: DateTime<Utc>,
) -> Result<Imported, Fail> {
    if !data.is_dir() {
        return Err(no(format!(
            "No data folder at {}. Set up Chat Manager first.",
            show(data)
        )));
    }
    let skins = data.join("skins");
    let skins_shown = show(&skins);
    let _lock = lock(&skins)?;

    // Only the lock holder stages, so any staging folder here is a crash's
    // leftover.
    // Deferred: DEFERRED.md "Skin pack zips: a replace cut off between its renames is not put back by itself"
    if let Ok(dir) = std::fs::read_dir(&skins) {
        for e in dir.flatten() {
            if e.file_name().to_string_lossy().starts_with(".import-") {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }

    let read_fail = |e: io::Error| no(format!("Could not read {}: {e}", show(zip)));
    let mut f = File::open(zip).map_err(read_fail)?;
    let len = f.metadata().map_err(read_fail)?.len();
    let (mut all, cd_off) = entries(&mut f, len)?;

    // Which entries are junk, folders, the pack's skin.json, or other.
    let norms: Vec<Vec<u8>> = all
        .iter()
        .map(|e| {
            e.name
                .iter()
                .map(|&b| if b == b'\\' { b'/' } else { b })
                .collect()
        })
        .collect();
    let segs: Vec<Vec<&[u8]>> = norms
        .iter()
        .map(|n| n.split(|&b| b == b'/').filter(|s| !s.is_empty()).collect())
        .collect();
    let mut cleaned_junk = vec![false; all.len()];
    let mut roots: Vec<(usize, &[&[u8]])> = Vec::new();
    for (i, s) in segs.iter().enumerate() {
        let junk = s.is_empty()
            || s.iter()
                .any(|x| x.first() == Some(&b'.') || *x == b"__MACOSX")
            || s.last().is_some_and(|x| {
                x.eq_ignore_ascii_case(b"Thumbs.db") || x.eq_ignore_ascii_case(b"desktop.ini")
            })
            || norms[i].ends_with(b"/");
        cleaned_junk[i] = junk;
        if !junk
            && s.last()
                .is_some_and(|x| x.eq_ignore_ascii_case(b"skin.json"))
        {
            roots.push((i, &s[..s.len() - 1]));
        }
    }
    let shown = |i: usize| clean(&lossy(&norms[i]), 120);
    let root = match roots.as_slice() {
        [] => {
            return Err(help(format!(
                "No skin.json in this .zip. A pack's .zip holds skin.json, with moods{MAIN_SEPARATOR} beside it."
            )));
        }
        [(_, root)] => *root,
        [(a, _), (b, _), ..] => {
            return Err(help(format!(
                "This .zip holds more than one pack ({} and {}). Import one pack per .zip.",
                shown(*a),
                shown(*b)
            )));
        }
    };

    // Taken: under the root and a pack file. Left out: every other file.
    let mut taken: Vec<(usize, usize)> = Vec::new();
    let mut seen = [false; PACK_FILES.len()];
    let mut skipped = Vec::new();
    let mut skipped_count = 0;
    for i in 0..all.len() {
        if cleaned_junk[i] {
            continue;
        }
        let s = &segs[i];
        let rest =
            (s.len() > root.len() && s[..root.len()] == *root).then(|| s[root.len()..].join(&b'/'));
        let slot = rest.and_then(|r| {
            PACK_FILES
                .iter()
                .position(|p| p.as_bytes().eq_ignore_ascii_case(&r))
        });
        match slot {
            Some(k) => {
                if std::mem::replace(&mut seen[k], true) {
                    return Err(help(format!("The .zip holds {} twice.", PACK_FILES[k])));
                }
                all[i].label = PACK_FILES[k].to_string();
                taken.push((i, k));
            }
            None => {
                skipped_count += 1;
                if skipped.len() < 20 {
                    // Deferred: DEFERRED.md "Skin pack zips: non-UTF-8 names shown as replacement characters"
                    skipped.push(shown(i));
                }
            }
        }
    }

    // What each taken entry says of itself.
    for &(i, k) in &taken {
        let e = &all[i];
        let name = PACK_FILES[k];
        if e.flags & (0x0001 | 0x0040 | 0x2000) != 0 {
            return Err(help(format!(
                "{name} is password-protected. Zip the pack again without a password."
            )));
        }
        if e.method == 9 {
            return Err(help(format!(
                "{name} is packed with Deflate64, which import does not read. Zip the pack folder again with Deflate (Windows: right-click > Compress to ZIP file; 7-Zip: method Deflate)."
            )));
        }
        if e.method != 0 && e.method != 8 {
            return Err(help(format!(
                "{name} is packed with method {}; import reads only Stored and Deflate. Zip the pack folder again with Deflate.",
                e.method
            )));
        }
        let kind = (e.attrs >> 16) & 0o170000;
        if e.made_by >> 8 == 3 && kind != 0 && kind != 0o100000 {
            return Err(help(format!(
                "{name} is a link, not a file. Zip the pack's real files."
            )));
        }
        if e.method == 0 && e.csize != e.usize {
            return Err(damaged(&format!("{name} is not the size its entry says")));
        }
        if e.usize > cap(name) {
            return Err(help(format!(
                "{name} is over {}, the most import takes for it.",
                cap_words(name)
            )));
        }
    }

    // Each local header agrees with its record, and no entry's bytes run
    // into another's or into the directory.
    let mut ranges = Vec::new();
    for &(i, _) in &taken {
        let e = &mut all[i];
        let mismatch = damaged(&format!("{} does not match its entry", e.label));
        let mut h = [0; 30];
        f.seek(SeekFrom::Start(e.offset)).map_err(|_| bad_list())?;
        if f.read_exact(&mut h).is_err() || h[..4] != *b"PK\x03\x04" {
            return Err(mismatch);
        }
        let (nlen, xlen) = (le16(&h, 26) as usize, le16(&h, 28) as u64);
        let mut name = vec![0; nlen];
        if f.read_exact(&mut name).is_err() || name != e.name || le16(&h, 8) != e.method {
            return Err(mismatch);
        }
        let flags = le16(&h, 6);
        if flags & 8 == 0
            && (
                le32(&h, 14),
                u64::from(le32(&h, 18)),
                u64::from(le32(&h, 22)),
            ) != (e.crc, e.csize, e.usize)
        {
            return Err(mismatch);
        }
        e.data_at = e.offset + 30 + nlen as u64 + xlen;
        ranges.push((e.offset, e.data_at + e.csize));
    }
    ranges.sort_unstable();
    if ranges.windows(2).any(|w| w[1].0 < w[0].1) || ranges.last().is_some_and(|r| r.1 > cd_off) {
        return Err(damaged("its entries overlap"));
    }

    // Staged: each file new and flushed.
    // Deferred: DEFERRED.md "Skin pack zips: disk space not checked up front"
    let staging = Staging(skins.join(format!(
        ".import-{}-{}",
        std::process::id(),
        now.timestamp_millis()
    )));
    make_staging(&staging.0).map_err(|e| write_fail(&skins, &e))?;
    for &(i, k) in &taken {
        let name = PACK_FILES[k];
        let bytes = read_entry(&mut f, &all[i], cap(name))?;
        put(&staging.0, name, &bytes).map_err(|e| write_fail(&skins, &e))?;
    }

    // The id, then the loader's own say.
    let skin_json =
        std::fs::read(staging.0.join("skin.json")).map_err(|e| write_fail(&skins, &e))?;
    let manifest =
        skin::object(&skin_json).map_err(|rule| load_fail(&format!("skin.json: {rule}")))?;
    if let Some((major, _)) = skin::format_of(&manifest)
        && major > skin::FORMAT.0
    {
        return Err(help(newer_format(major)));
    }
    let id = match manifest.get("id").and_then(Value::as_str) {
        Some(id) if skin::valid_id(id) => id.to_string(),
        _ => return Err(load_fail("skin.json: id must be [a-z0-9-]+")),
    };
    if id == skin::DEFAULT {
        return Err(help("This pack has the built-in Default's id. To start a pack of your own, export Default as a new pack (Settings > Skin > Export pack in the overlay, or \"Skin pack: export as a .zip...\" in VS Code).".into()));
    }
    if id.len() > MAX_ID {
        return Err(help(format!(
            "skin.json's id is longer than {MAX_ID} characters; import takes ids of up to {MAX_ID}."
        )));
    }
    if DEVICES.contains(&id.as_str()) {
        return Err(help(format!(
            "skin.json's id {id} is a name Windows keeps for devices. Pick another id."
        )));
    }
    let loaded = skin::load_dir(&staging.0, &id).map_err(|e| load_fail(&e.to_string()))?;
    let mut notes = loaded.notes.clone();
    notes.extend(Phrases::compile(&id, &loaded.moodmap).1);
    let name = clean(&loaded.manifest.name, 120);
    let version = clean(&loaded.manifest.version, 120);

    // Where it goes. A folder here that is no pack is an author's working
    // copy: never replaced.
    // Deferred: DEFERRED.md "Skin pack zips: no import under another id"
    let target = skins.join(&id);
    let target_shown = format!("{skins_shown}{MAIN_SEPARATOR}{id}");
    let exists = match std::fs::symlink_metadata(&target) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => return Err(write_fail(&skins, &e)),
        Ok(m) if is_link(&m) => return Err(working(&target_shown, "a link")),
        Ok(m) if !m.is_dir() => {
            return Err(no(format!(
                "{target_shown} is a file, not a pack folder. Move it away and import again."
            )));
        }
        Ok(_) => true,
    };
    if exists {
        let mut found = Vec::new();
        extras(&target, "", &mut found).map_err(|e| write_fail(&skins, &e))?;
        if !found.is_empty() {
            let mut what = found
                .iter()
                .take(3)
                .map(|p| clean(p, 120))
                .collect::<Vec<_>>()
                .join(", ");
            if found.len() > 3 {
                what.push_str(&format!(" and {} more", found.len() - 3));
            }
            return Err(working(&target_shown, &what));
        }
        let (old_name, old_version) = match skin::load_dir(&target, &id) {
            Ok(s) => (
                clean(&s.manifest.name, 120),
                clean(&s.manifest.version, 120),
            ),
            Err(_) => (id.clone(), String::new()),
        };
        let found = Exists {
            id: id.clone(),
            name: name.clone(),
            version: version.clone(),
            old_name,
            old_version,
        };
        if !ask(&found) {
            return Err(Fail::Kept(found));
        }
    }

    // Committed. A new id is a rename; a replace is a swap through
    // .replaced/, rolled back if it fails.
    let mut replaced = String::new();
    let move_in = || {
        retry(
            || std::fs::rename(&staging.0, &target),
            |e| e.kind() != io::ErrorKind::NotFound,
        )
        .map_err(|e| no(format!("Could not move the pack into {target_shown}: {e}")))
    };
    if !exists {
        move_in()?;
    } else {
        let kept = skins.join(".replaced");
        let replace_fail = |e: &io::Error| {
            no(format!(
                "Could not replace {target_shown}: {e}. The pack there is as it was."
            ))
        };
        std::fs::create_dir_all(&kept).map_err(|e| replace_fail(&e))?;
        let backup = backup_name(&kept, &id, now);
        match swap(&target, &staging.0, &kept.join(&backup)) {
            Ok(Swapped::Done) => replaced = format!(".replaced/{backup}"),
            // the old pack went while the ask was open: a new id's move
            Ok(Swapped::Vanished) => move_in()?,
            // the old pack is back at its place unless the undo failed too,
            // and then it is in the backup
            Err(e) => {
                return Err(if std::fs::symlink_metadata(kept.join(&backup)).is_err() {
                    replace_fail(&e)
                } else {
                    no(format!(
                        "Could not replace {target_shown}: {e}. The old pack is in {skins_shown}{MAIN_SEPARATOR}.replaced{MAIN_SEPARATOR}{backup}."
                    ))
                });
            }
        }
    }
    Ok(Imported {
        id,
        name,
        version,
        replaced,
        skipped,
        skipped_count,
        notes,
    })
}

fn working(target: &str, what: &str) -> Fail {
    no(format!(
        "{target} holds {what}, which a pack does not hold, so it looks like an author's working folder. Import will not replace it: rename or move that folder, then import again."
    ))
}

/// The id and name of a starter pack, from the save file's name without
/// its .zip: the id its letters and digits with `-` between, 64 at most;
/// `my-pack` where nothing is left or the id is Default's or a device's.
pub fn starter_id(stem: &str) -> (String, String) {
    let mut id = String::new();
    for c in stem.to_ascii_lowercase().chars() {
        let c = if c.is_ascii_lowercase() || c.is_ascii_digit() {
            c
        } else {
            '-'
        };
        if c != '-' || !id.ends_with('-') {
            id.push(c);
        }
    }
    let mut id: String = id.trim_matches('-').chars().take(MAX_ID).collect();
    if id.is_empty() || id == skin::DEFAULT || DEVICES.contains(&id.as_str()) {
        id = "my-pack".into();
        return (id, "My Pack".into());
    }
    let name: String = stem.trim().chars().take(64).collect();
    (id, clean(&name, 120))
}

/// The file name a pack is saved under: `<id>-<version>.zip` where the
/// version is plain, else `<id>.zip`.
pub fn save_name(id: &str, version: &str) -> String {
    let plain = (1..=32).contains(&version.len())
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    if plain {
        format!("{id}-{version}.zip")
    } else {
        format!("{id}.zip")
    }
}

/// Writes `files` (name, bytes) as a .zip: every entry Stored, the DOS
/// date 1980-01-01, no extra fields and no comment, so the same files
/// give the same bytes. A pack is mostly PNGs, which are packed already.
pub fn write_zip(out: &mut impl Write, files: &[(String, Cow<'_, [u8]>)]) -> io::Result<()> {
    fn put16(v: &mut Vec<u8>, n: u16) {
        v.extend_from_slice(&n.to_le_bytes());
    }
    fn put32(v: &mut Vec<u8>, n: u32) {
        v.extend_from_slice(&n.to_le_bytes());
    }
    let too_big = || io::Error::new(io::ErrorKind::InvalidInput, "the .zip would be too big");
    let (mut at, mut central) = (0u32, Vec::new());
    for (name, bytes) in files {
        let crc = crc32fast::hash(bytes);
        let size = u32::try_from(bytes.len()).map_err(|_| too_big())?;
        let nlen = u16::try_from(name.len()).map_err(|_| too_big())?;
        let mut head = Vec::with_capacity(30 + name.len());
        head.extend_from_slice(b"PK\x03\x04");
        put16(&mut head, 10); // version needed
        put16(&mut head, 0); // flags
        put16(&mut head, 0); // Stored
        put16(&mut head, 0); // time
        put16(&mut head, 0x0021); // date: 1980-01-01
        put32(&mut head, crc);
        put32(&mut head, size);
        put32(&mut head, size);
        put16(&mut head, nlen);
        put16(&mut head, 0); // no extra
        head.extend_from_slice(name.as_bytes());
        out.write_all(&head)?;
        out.write_all(bytes)?;

        central.extend_from_slice(b"PK\x01\x02");
        put16(&mut central, 20); // made by
        put16(&mut central, 10);
        put16(&mut central, 0);
        put16(&mut central, 0);
        put16(&mut central, 0);
        put16(&mut central, 0x0021);
        put32(&mut central, crc);
        put32(&mut central, size);
        put32(&mut central, size);
        put16(&mut central, nlen);
        put16(&mut central, 0); // no extra
        put16(&mut central, 0); // no comment
        put16(&mut central, 0); // disk
        put16(&mut central, 0); // internal attributes
        put32(&mut central, 0); // external attributes
        put32(&mut central, at);
        central.extend_from_slice(name.as_bytes());
        at = at
            .checked_add(30 + u32::from(nlen))
            .and_then(|a| a.checked_add(size))
            .ok_or_else(too_big)?;
    }
    let mut end = Vec::new();
    end.extend_from_slice(b"PK\x05\x06");
    put16(&mut end, 0);
    put16(&mut end, 0);
    let n = u16::try_from(files.len()).map_err(|_| too_big())?;
    put16(&mut end, n);
    put16(&mut end, n);
    put32(
        &mut end,
        u32::try_from(central.len()).map_err(|_| too_big())?,
    );
    put32(&mut end, at);
    put16(&mut end, 0);
    out.write_all(&central)?;
    out.write_all(&end)
}

/// Saves the pack `id` as a .zip at `zip`: the pack's files in a `<id>/`
/// folder, in [PACK_FILES] order. Default saves as a starter, a new pack
/// of its own whose id and name come from the file's name. Nothing is
/// followed through a link and nothing over a cap is read, so what is
/// saved imports again.
// Deferred: DEFERRED.md "Skin pack zips: only Default exports as a new pack"
pub fn export(data: &Path, id: &str, zip: &Path) -> Result<Exported, Fail> {
    if !data.is_dir() {
        return Err(no(format!(
            "No data folder at {}. Set up Chat Manager first.",
            show(data)
        )));
    }
    let file = zip
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if !file.to_ascii_lowercase().ends_with(".zip") {
        return Err(no("The file name must end in .zip.".into()));
    }
    let dir = match zip.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    if !dir.is_dir() {
        return Err(no(format!("The folder {} is not there.", show(dir))));
    }
    if id.len() > MAX_ID {
        return Err(no(format!(
            "The pack id {} is longer than {MAX_ID} characters, so an import would refuse it. Rename the folder and its skin.json id, then export again.",
            clean(id, 120)
        )));
    }
    let skins = data.join("skins");
    let _lock = lock(&skins)?;
    if let (Ok(d), Ok(s)) = (dir.canonicalize(), skins.canonicalize())
        && d.starts_with(&s)
    {
        return Err(no(format!(
            "Save the .zip outside {} - a file there is not part of any pack.",
            show(&skins)
        )));
    }

    let mut files: Vec<(String, Cow<[u8]>)> = Vec::new();
    let (wrapper, name, version, starter) = if id == skin::DEFAULT {
        let stem = Path::new(&file)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (new_id, new_name) = starter_id(&stem);
        let mut m =
            skin::object(skin::builtin_file("skin.json").unwrap_or_default()).unwrap_or_default();
        m.insert("id".into(), Value::String(new_id.clone()));
        m.insert("voice".into(), Value::String(new_name.to_uppercase()));
        m.insert("name".into(), Value::String(new_name.clone()));
        m.insert("version".into(), Value::String("0.1.0".into()));
        m.remove("author");
        let mut skin_json = serde_json::to_vec_pretty(&m).unwrap_or_default();
        skin_json.push(b'\n');
        for n in PACK_FILES {
            let bytes: Cow<[u8]> = match n {
                "skin.json" => Cow::Owned(skin_json.clone()),
                "voice.md" => Cow::Borrowed(include_bytes!("../../../skins/default/voice.md")),
                "LICENSE" => Cow::Borrowed(include_bytes!("../../../skins/default/LICENSE")),
                _ => match skin::builtin_file(n) {
                    Some(b) => Cow::Borrowed(b),
                    None => continue,
                },
            };
            files.push((format!("{new_id}/{n}"), bytes));
        }
        (new_id, new_name, "0.1.0".to_string(), true)
    } else {
        let loaded = skin::load(data, id).map_err(|e| {
            if e.rule == "not found" {
                no(format!(
                    "There is no skin pack {} in {}.",
                    clean(id, 120),
                    show(&skins)
                ))
            } else {
                no(format!(
                    "{} does not load, so it is not exported: {}",
                    clean(id, 120),
                    clean(&e.to_string(), 300)
                ))
            }
        })?;
        let root = skins.join(id);
        for n in PACK_FILES {
            let p = root.join(n);
            // a moods or stills folder that is a link would lead the read away
            if let Some((folder, _)) = n.split_once('/')
                && std::fs::symlink_metadata(root.join(folder)).is_ok_and(|m| is_link(&m))
            {
                return Err(no(format!(
                    "{folder} is a link, not a file; the pack is not exported."
                )));
            }
            let read_fail = |e: io::Error| {
                no(format!(
                    "Could not read {}{MAIN_SEPARATOR}{id}{MAIN_SEPARATOR}{}: {e}",
                    show(&skins),
                    n.replace('/', MAIN_SEPARATOR_STR)
                ))
            };
            match std::fs::symlink_metadata(&p) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(read_fail(e)),
                Ok(m) if is_link(&m) => {
                    return Err(no(format!(
                        "{n} is a link, not a file; the pack is not exported."
                    )));
                }
                Ok(m) if !m.is_file() => continue,
                Ok(_) => {}
            }
            let mut bytes = Vec::new();
            File::open(&p)
                .and_then(|f| f.take(cap(n) + 1).read_to_end(&mut bytes))
                .map_err(read_fail)?;
            if bytes.len() as u64 > cap(n) {
                return Err(no(format!(
                    "{n} is over {}, more than import takes; the pack is not exported.",
                    cap_words(n)
                )));
            }
            files.push((format!("{id}/{n}"), Cow::Owned(bytes)));
        }
        (
            id.to_string(),
            clean(&loaded.manifest.name, 120),
            clean(&loaded.manifest.version, 120),
            false,
        )
    };

    let mut part = zip.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let wrote = (|| {
        let mut out = io::BufWriter::new(File::create(&part)?);
        write_zip(&mut out, &files)?;
        let f = out.into_inner().map_err(io::IntoInnerError::into_error)?;
        f.sync_all()?;
        drop(f);
        // a scanner may hold the fresh file for a moment
        retry(
            || std::fs::rename(&part, zip),
            |e| e.kind() != io::ErrorKind::NotFound,
        )
    })();
    if let Err(e) = wrote {
        let _ = std::fs::remove_file(&part);
        return Err(no(format!("Could not write {}: {e}", show(zip))));
    }
    Ok(Exported {
        id: wrapper,
        name,
        version,
        files: files.len(),
        starter,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::Mood;
    use chrono::TimeZone;
    use serde_json::{Map, json};
    #[cfg(windows)]
    use std::os::windows::fs::OpenOptionsExt;
    use std::sync::OnceLock;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 2, 3, 4, 5).unwrap()
    }

    /// A folder of its own for one test, beside the test exe (as skin.rs's
    /// tests), emptied first.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("packzip-test")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A blank w x h PNG, 1 bit grey: a real sheet's header at a few
    /// hundred bytes.
    fn blank_png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut e = png::Encoder::new(&mut out, w, h);
            e.set_color(png::ColorType::Grayscale);
            e.set_depth(png::BitDepth::One);
            let mut wr = e.write_header().unwrap();
            wr.write_image_data(&vec![0; w.div_ceil(8) as usize * h as usize])
                .unwrap();
            wr.finish().unwrap();
        }
        out
    }

    /// A vector's file as bytes: {"png": [w, h]} a blank sheet, {"bytes": n}
    /// n zeros, {"text": t} t itself, {"regexes": n} a moodmap of n
    /// regexes, null nothing, anything else its JSON.
    fn content(v: &Value) -> Vec<u8> {
        if v.is_null() {
            return Vec::new();
        }
        if let Some(p) = v.get("png") {
            let n = |i: usize| p[i].as_u64().unwrap() as u32;
            return blank_png(n(0), n(1));
        }
        if let Some(n) = v.get("bytes").and_then(Value::as_u64) {
            return vec![0; n as usize];
        }
        if let Some(t) = v.get("text").and_then(Value::as_str) {
            return t.as_bytes().to_vec();
        }
        if let Some(n) = v.get("regexes").and_then(Value::as_u64) {
            let list: Vec<String> = (0..n).map(|i| format!("word{i}")).collect();
            return serde_json::to_vec(&json!({"phrases": [{"mood": "angry", "regex": list}]}))
                .unwrap();
        }
        serde_json::to_vec_pretty(v).unwrap()
    }

    fn read_vectors(file: &str) -> Value {
        let path = format!("{}/../vectors/{file}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        serde_json::from_str(&text).unwrap()
    }

    /// skin-manifest.json's base: the minimal pack every test starts from.
    fn base() -> &'static Value {
        static BASE: OnceLock<Value> = OnceLock::new();
        BASE.get_or_init(|| read_vectors("skin-manifest.json")["base"].clone())
    }

    /// The minimal pack's files in [PACK_FILES] order, as `id` at `version`.
    fn pack_files(id: &str, version: &str) -> Vec<(String, Vec<u8>)> {
        PACK_FILES
            .iter()
            .filter_map(|n| {
                let mut v = base().get(*n)?.clone();
                if *n == "skin.json" {
                    v["id"] = json!(id);
                    v["version"] = json!(version);
                }
                Some((n.to_string(), content(&v)))
            })
            .collect()
    }

    /// One entry of a zip under test: every field a bad zip may lie in.
    struct Ent {
        name: Vec<u8>,
        local: Vec<u8>,
        data: Vec<u8>,
        method: u16,
        flags: u16,
        made_by: u16,
        attrs: u32,
        crc: u32,
        usize: u32,
        csize: u32,
        /// a data descriptor after the data: with its signature or without
        desc: Option<bool>,
    }

    fn deflate(b: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(b).unwrap();
        e.finish().unwrap()
    }

    impl Ent {
        fn new(name: &[u8], bytes: &[u8], method: u16) -> Ent {
            let data = if method == 8 {
                deflate(bytes)
            } else {
                bytes.to_vec()
            };
            Ent {
                name: name.to_vec(),
                local: name.to_vec(),
                method,
                flags: 0,
                made_by: 20,
                attrs: 0,
                crc: crc32fast::hash(bytes),
                usize: bytes.len() as u32,
                csize: data.len() as u32,
                data,
                desc: None,
            }
        }
    }

    /// What is wrong with the zip around its entries.
    #[derive(Default)]
    struct Tweak {
        eocd: Map<String, Value>,
        comment: Vec<u8>,
        trailing: usize,
        locator: bool,
    }

    fn p16(v: &mut Vec<u8>, n: u64) {
        v.extend_from_slice(&(n as u16).to_le_bytes());
    }

    fn p32(v: &mut Vec<u8>, n: u64) {
        v.extend_from_slice(&(n as u32).to_le_bytes());
    }

    fn build(ents: &[Ent], t: &Tweak) -> Vec<u8> {
        let mut out = Vec::new();
        let mut offsets = Vec::new();
        for e in ents {
            offsets.push(out.len() as u64);
            out.extend_from_slice(b"PK\x03\x04");
            p16(&mut out, 20);
            p16(&mut out, e.flags.into());
            p16(&mut out, e.method.into());
            p16(&mut out, 0);
            p16(&mut out, 0x21);
            if e.desc.is_some() {
                p32(&mut out, 0);
                p32(&mut out, 0);
                p32(&mut out, 0);
            } else {
                p32(&mut out, e.crc.into());
                p32(&mut out, e.csize.into());
                p32(&mut out, e.usize.into());
            }
            p16(&mut out, e.local.len() as u64);
            p16(&mut out, 0);
            out.extend_from_slice(&e.local);
            out.extend_from_slice(&e.data);
            if let Some(sig) = e.desc {
                if sig {
                    p32(&mut out, 0x0807_4b50);
                }
                p32(&mut out, e.crc.into());
                p32(&mut out, e.csize.into());
                p32(&mut out, e.usize.into());
            }
        }
        let cd_off = out.len() as u64;
        for (e, off) in ents.iter().zip(&offsets) {
            out.extend_from_slice(b"PK\x01\x02");
            p16(&mut out, e.made_by.into());
            p16(&mut out, 20);
            p16(&mut out, e.flags.into());
            p16(&mut out, e.method.into());
            p16(&mut out, 0);
            p16(&mut out, 0x21);
            p32(&mut out, e.crc.into());
            p32(&mut out, e.csize.into());
            p32(&mut out, e.usize.into());
            p16(&mut out, e.name.len() as u64);
            p16(&mut out, 0);
            p16(&mut out, 0);
            p16(&mut out, 0);
            p16(&mut out, 0);
            p32(&mut out, e.attrs.into());
            p32(&mut out, *off);
            out.extend_from_slice(&e.name);
        }
        let cd_size = out.len() as u64 - cd_off;
        if t.locator {
            out.extend_from_slice(b"PK\x06\x07");
            out.extend_from_slice(&[0; 16]);
        }
        let field = |key: &str, default: u64| match t.eocd.get(key) {
            Some(Value::Number(n)) => n.as_u64().unwrap(),
            Some(o) => default + o["add"].as_u64().unwrap(),
            None => default,
        };
        out.extend_from_slice(b"PK\x05\x06");
        p16(&mut out, field("disk", 0));
        p16(&mut out, field("cdDisk", 0));
        p16(&mut out, field("onDisk", ents.len() as u64));
        p16(&mut out, field("entries", ents.len() as u64));
        p32(&mut out, field("cdSize", cd_size));
        p32(&mut out, field("cdOffset", cd_off));
        p16(&mut out, t.comment.len() as u64);
        out.extend_from_slice(&t.comment);
        out.extend(std::iter::repeat_n(b'T', t.trailing));
        out
    }

    /// The minimal pack as a zip, `extra` files beside it; `prefix` is its
    /// wrapper folder.
    fn pack_zip(
        prefix: &str,
        id: &str,
        version: &str,
        method: u16,
        extra: &[(&str, Vec<u8>)],
    ) -> Vec<u8> {
        let mut ents: Vec<Ent> = pack_files(id, version)
            .iter()
            .map(|(n, b)| Ent::new(format!("{prefix}{n}").as_bytes(), b, method))
            .collect();
        for (n, b) in extra {
            ents.push(Ent::new(format!("{prefix}{n}").as_bytes(), b, method));
        }
        build(&ents, &Tweak::default())
    }

    /// The minimal pack as a folder: <data>/skins/<id>/, `extra` files beside it.
    fn write_pack(data: &Path, id: &str, version: &str, extra: &[(&str, Vec<u8>)]) -> PathBuf {
        let dir = data.join("skins").join(id);
        for (n, b) in pack_files(id, version)
            .iter()
            .map(|(n, b)| (n.as_str(), b))
            .chain(extra.iter().map(|(n, b)| (*n, b)))
        {
            let p = dir.join(n);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        }
        dir
    }

    /// A data folder with a zip in it, outside skins/.
    fn setup(name: &str, zip: &[u8]) -> (PathBuf, PathBuf) {
        let root = scratch(name);
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let path = root.join("in.zip");
        std::fs::write(&path, zip).unwrap();
        (data, path)
    }

    fn run(data: &Path, zip: &Path, replace: bool) -> Result<Imported, Fail> {
        import(data, zip, &mut |_| replace, now())
    }

    fn refused<T: std::fmt::Debug>(r: Result<T, Fail>) -> (String, bool) {
        match r {
            Err(Fail::Refused { text, help }) => (text, help),
            other => panic!("not refused: {other:?}"),
        }
    }

    fn names_in(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    #[cfg(windows)]
    /// A directory junction `link` to `target`: needs no privilege, so
    /// it must be made.
    fn junction(link: &Path, target: &Path) {
        // a folder just renamed away can hold its name a moment longer
        let mut tries = 0;
        let out = loop {
            let out = std::process::Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(link)
                .arg(target)
                .output()
                .unwrap();
            tries += 1;
            if out.status.success() || tries == 5 {
                break out;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        };
        assert!(
            out.status.success(),
            "mklink /J {} {}: {}{}",
            link.display(),
            target.display(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let m = std::fs::symlink_metadata(link).unwrap();
        assert!(is_link(&m), "a junction is a link");
    }

    // ---- the vectors -------------------------------------------------

    fn bytes_of(name: &Value, hex: &Value) -> Vec<u8> {
        let mut out = name.as_str().unwrap_or_default().as_bytes().to_vec();
        for pair in hex.as_str().unwrap_or_default().as_bytes().chunks(2) {
            out.push(u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap());
        }
        out
    }

    /// An entry from a vector's options, which a pack's members share:
    /// method, flags, madeBy, mode, descriptor, localName, localSuffix,
    /// badCrc, usize, csize.
    fn make(name: Vec<u8>, bytes: &[u8], o: &Value) -> Ent {
        let method = match &o["method"] {
            Value::Null => 0,
            Value::String(s) if s == "stored" => 0,
            Value::String(s) if s == "deflate" => 8,
            n => n.as_u64().unwrap() as u16,
        };
        let mut e = Ent::new(&name, bytes, if method == 8 { 8 } else { 0 });
        e.method = method;
        e.flags = o["flags"].as_u64().unwrap_or(0) as u16;
        e.made_by = o["madeBy"].as_u64().unwrap_or(20) as u16;
        e.attrs = (o["mode"].as_u64().unwrap_or(0) as u32) << 16;
        match o["descriptor"].as_str() {
            Some("sig") => e.desc = Some(true),
            Some("nosig") => e.desc = Some(false),
            _ => {}
        }
        if e.desc.is_some() {
            e.flags |= 8;
        }
        if let Some(l) = o["localName"].as_str() {
            e.local = l.as_bytes().to_vec();
        }
        if let Some(s) = o["localSuffix"].as_str() {
            e.local.extend_from_slice(s.as_bytes());
        }
        if o["badCrc"].as_bool() == Some(true) {
            e.crc ^= 1;
        }
        if let Some(n) = o["usize"].as_u64() {
            e.usize = n as u32;
        }
        if let Some(n) = o["csize"].as_u64() {
            e.csize = n as u32;
        }
        e
    }

    /// A vector's zip: its `raw` bytes, else the pack (see the file's
    /// "about") and the entries, then the tweaks.
    fn zip_of(spec: &Value) -> Vec<u8> {
        if !spec["raw"].is_null() {
            return content(&spec["raw"]);
        }
        let mut ents = Vec::new();
        let pack = &spec["pack"];
        if pack.is_object() {
            let id = pack["id"].as_str().unwrap_or("mini");
            let mut files = pack_files(id, "0.1.0");
            if let Some(edit) = pack["skin"].as_object() {
                let mut v: Value = serde_json::from_slice(&files[0].1).unwrap();
                for (k, x) in edit {
                    if x.is_null() {
                        v.as_object_mut().unwrap().remove(k);
                    } else {
                        v[k] = x.clone();
                    }
                }
                files[0].1 = content(&v);
            }
            for (rel, c) in pack["content"].as_object().into_iter().flatten() {
                files.retain(|f| f.0 != *rel);
                if !c.is_null() {
                    files.push((rel.clone(), content(c)));
                }
            }
            for (rel, b) in &files {
                let mut rel = rel.clone();
                if pack["upper"].as_bool() == Some(true) {
                    rel = rel.to_uppercase();
                }
                if pack["backslash"].as_bool() == Some(true) {
                    rel = rel.replace('/', "\\");
                }
                let mut name = bytes_of(&pack["prefix"], &pack["prefixHex"]);
                name.extend_from_slice(rel.as_bytes());
                ents.push(make(name, b, pack));
            }
        }
        for en in spec["entries"].as_array().into_iter().flatten() {
            for i in 0..en["repeat"].as_u64().unwrap_or(1) {
                let mut name = bytes_of(&en["name"], &en["nameHex"]);
                if let Some(t) = en["name"].as_str() {
                    name = t.replace("{i}", &i.to_string()).into_bytes();
                }
                if let Some(n) = en["nameLen"].as_u64() {
                    name.resize(n as usize, b'x');
                }
                ents.push(make(name, &content(&en["content"]), en));
            }
        }
        let t = Tweak {
            eocd: spec["eocd"].as_object().cloned().unwrap_or_default(),
            comment: spec["comment"]
                .as_str()
                .unwrap_or_default()
                .as_bytes()
                .to_vec(),
            trailing: spec["trailing"].as_u64().unwrap_or(0) as usize,
            locator: spec["zip64Locator"].as_bool() == Some(true),
        };
        build(&ents, &t)
    }

    /// What a case's import came to, in the file's words.
    fn answer(r: &Result<Imported, Fail>) -> Value {
        match r {
            Ok(i) => json!({
                "outcome": "imported", "id": i.id, "name": i.name, "version": i.version,
                "replaced": i.replaced, "skipped": i.skipped,
                "skippedCount": i.skipped_count, "notes": i.notes,
            }),
            Err(Fail::Refused { text, help }) => {
                json!({"outcome": "refused", "error": text, "help": help})
            }
            Err(Fail::Kept(e)) => json!({"outcome": "exists", "id": e.id, "oldName": e.old_name}),
        }
    }

    /// Every case of skin-zip.json: its zip built, the pack folder it
    /// starts with written, imported, and the answer the case's. All
    /// mismatches at once.
    #[test]
    fn the_vectors_hold() {
        let file = read_vectors("skin-zip.json");
        let cases = file["cases"].as_array().unwrap();
        assert_eq!(cases.len(), 52);
        let mut bad = Vec::new();
        for (n, c) in cases.iter().enumerate() {
            let name = c["name"].as_str().unwrap();
            let (data, zip) = setup(&format!("vectors-{n}"), &zip_of(&c["zip"]));
            let skins = data.join("skins");
            let have = &c["have"];
            if let Some(id) = have["pack"].as_str() {
                write_pack(&data, id, "0.0.1", &[]);
                for x in have["extra"].as_array().into_iter().flatten() {
                    let p = skins.join(id).join(x.as_str().unwrap());
                    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                    std::fs::write(p, "x").unwrap();
                }
            }
            if let Some(id) = have["file"].as_str() {
                std::fs::create_dir_all(&skins).unwrap();
                std::fs::write(skins.join(id), "x").unwrap();
            }
            let replace = c["replace"].as_bool() == Some(true);
            let mut got = answer(&run(&data, &zip, replace));
            let mut want = c["expect"].clone();
            if want["outcome"] == "imported" {
                for (k, d) in [
                    ("skipped", json!([])),
                    ("skippedCount", json!(0)),
                    ("notes", json!([])),
                ] {
                    if want.get(k).is_none() {
                        want[k] = d;
                    }
                }
            }
            // the file writes Windows' `\`; the text takes this system's
            // separator
            if let Some(e) = want["error"].as_str() {
                want["error"] = json!(
                    e.replace('\\', MAIN_SEPARATOR_STR)
                        .replace("{skins}", &show(&skins))
                );
            }
            let keys: Vec<String> = want.as_object().unwrap().keys().cloned().collect();
            got.as_object_mut().unwrap().retain(|k, _| keys.contains(k));
            if got != want {
                bad.push(format!("'{name}':\n    want {want}\n    got  {got}"));
            }
            let _ = std::fs::remove_dir_all(data.parent().unwrap());
        }
        assert!(
            bad.is_empty(),
            "{} of {} differ\n{}",
            bad.len(),
            cases.len(),
            bad.join("\n")
        );
    }

    // ---- names and numbers -------------------------------------------

    #[test]
    fn pack_files_follow_mood_all() {
        let want: Vec<String> = [
            "skin.json",
            "lines.json",
            "moodmap.json",
            "voice.md",
            "LICENSE",
            "NOTICE",
            "stills/tray.png",
        ]
        .iter()
        .map(|s| s.to_string())
        .chain(Mood::ALL.iter().flat_map(|m| {
            [
                format!("moods/{}.json", m.as_str()),
                format!("moods/{}.png", m.as_str()),
            ]
        }))
        .chain([
            format!("moods/{}.json", skin::SWAP),
            format!("moods/{}.png", skin::SWAP),
            crate::device::pack::READY.to_string(),
        ])
        .collect();
        assert_eq!(PACK_FILES.to_vec(), want);
        assert_eq!(DEVICES.len(), 24);
        assert!(DEVICES.contains(&"com0") && DEVICES.contains(&"lpt9"));
    }

    #[test]
    fn starter_ids_come_from_the_file_name() {
        assert_eq!(starter_id("My Pack"), ("my-pack".into(), "My Pack".into()));
        for stem in ["default", "!!!", "CON", "com0", "LPT0", ""] {
            assert_eq!(
                starter_id(stem),
                ("my-pack".into(), "My Pack".into()),
                "{stem}"
            );
        }
        assert_eq!(
            starter_id("Ünïcode Ok"),
            ("n-code-ok".into(), "Ünïcode Ok".into())
        );
        assert_eq!(starter_id("  --a__b--  ").0, "a-b");
        assert_eq!(starter_id(&"a".repeat(80)).0.len(), 64);
        assert_eq!(starter_id(&"b".repeat(80)).1.chars().count(), 64);
    }

    #[test]
    fn the_save_name_is_id_and_version() {
        assert_eq!(save_name("x", "1.0.0"), "x-1.0.0.zip");
        assert_eq!(save_name("x", "1.0 beta"), "x.zip");
        assert_eq!(save_name("x", ""), "x.zip");
        assert_eq!(save_name("x", &"1".repeat(33)), "x.zip");
        assert_eq!(save_name("x", &"1".repeat(32)).len(), 32 + 6);
    }

    #[test]
    fn clean_cuts_and_replaces_control_and_bidi_characters() {
        assert_eq!(
            clean("a\nb\u{202e}c\u{7f}\u{85}\u{2066}d\0", 120),
            "a?b?c???d?"
        );
        assert_eq!(clean("abc", 3), "abc");
        assert_eq!(clean("abcd", 3), "abc...");
        assert_eq!(clean("가나다라", 2), "가나...");
        assert_eq!(clean("", 5), "");
        assert_eq!(clean(&"x".repeat(300), 300).len(), 300);
    }

    // ---- reading -----------------------------------------------------

    #[test]
    fn a_zip_over_100_mib_is_refused_before_reading() {
        let (data, zip) = setup("big", b"");
        let f = OpenOptions::new().write(true).open(&zip).unwrap();
        f.set_len(MAX_ZIP + 1).unwrap();
        drop(f);
        assert_eq!(
            refused(run(&data, &zip, false)),
            (
                "The .zip is over 100 MB; a skin pack is far smaller. Zip the pack folder alone."
                    .to_string(),
                true
            )
        );
        std::fs::remove_file(&zip).unwrap();
    }

    #[test]
    fn the_end_record_is_found_only_where_its_comment_ends_the_file() {
        let ents: Vec<Ent> = pack_files("mini", "0.1.0")
            .iter()
            .map(|(n, b)| Ent::new(n.as_bytes(), b, 0))
            .collect();
        let with = |comment: Vec<u8>, trailing: usize| {
            build(
                &ents,
                &Tweak {
                    comment,
                    trailing,
                    ..Tweak::default()
                },
            )
        };
        // the record exactly 65,557 bytes from the end: found
        let (data, path) = setup("eocd-far", &with(vec![b'c'; 65_535], 0));
        assert_eq!(run(&data, &path, false).unwrap().id, "mini");
        // a byte further: no end record
        let (data, path) = setup("eocd-farther", &with(vec![b'c'; 65_535], 1));
        assert_eq!(
            refused(run(&data, &path, false)),
            (
                "This file is not a .zip, or it is damaged.".to_string(),
                true
            )
        );
        // a record's signature inside the comment is not the record
        let mut sneaky = b"PK\x05\x06".to_vec();
        sneaky.extend_from_slice(&[0; 40]);
        let (data, path) = setup("eocd-sneaky", &with(sneaky, 0));
        assert_eq!(run(&data, &path, false).unwrap().id, "mini");
    }

    // ---- writing -----------------------------------------------------

    /// A pack with every slot, its files as the loader takes them.
    fn full_pack(data: &Path, id: &str) -> PathBuf {
        write_pack(
            data,
            id,
            "1.2.3",
            &[
                (
                    "lines.json",
                    content(&json!({"events": [{"id": "done", "killer": ["Done."]}]})),
                ),
                (
                    "moodmap.json",
                    content(&json!({"phrases": [{"mood": "angry", "match": ["Stop"]}]})),
                ),
                ("voice.md", b"A voice.\n".to_vec()),
                ("LICENSE", b"MIT\n".to_vec()),
                ("NOTICE", b"Notice.\n".to_vec()),
                ("stills/tray.png", blank_png(64, 64)),
            ],
        )
    }

    #[test]
    fn an_export_imports_again_file_for_file() {
        let root = scratch("roundtrip");
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let pack = full_pack(&a, "mini");
        let zip = root.join("mini-1.2.3.zip");
        let out = export(&a, "mini", &zip).unwrap();
        assert_eq!(
            out,
            Exported {
                id: "mini".into(),
                name: "Mini".into(),
                version: "1.2.3".into(),
                files: 11,
                starter: false
            }
        );
        let got = run(&b, &zip, false).unwrap();
        assert_eq!((got.id.as_str(), got.version.as_str()), ("mini", "1.2.3"));
        assert!(got.skipped.is_empty() && got.notes.is_empty());
        let again = b.join("skins").join("mini");
        for n in PACK_FILES {
            assert_eq!(
                std::fs::read(pack.join(n)).ok(),
                std::fs::read(again.join(n)).ok(),
                "{n}"
            );
        }
        assert_eq!(names_in(&pack), names_in(&again));
        assert_eq!(
            names_in(&pack.join("moods")),
            names_in(&again.join("moods"))
        );
    }

    /// A pack's moods/swap.json and .png, and device.cqs, are its files: exported
    /// after the moods in [PACK_FILES] order, imported again byte for byte,
    /// loaded with the swap atlas, and not left out as extras.
    #[test]
    fn a_swap_atlas_goes_through_export_and_import() {
        let root = scratch("swap-roundtrip");
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let swap = [
            (
                "moods/swap.json",
                content(&json!({"frames": 16, "fps": 30, "w": 320, "h": 256, "cols": 4})),
            ),
            ("moods/swap.png", blank_png(1280, 1024)),
            ("device.cqs", vec![7; 100 * 1024]),
        ];
        let pack = write_pack(&a, "mini", "1.2.3", &swap);
        let zip = root.join("mini-1.2.3.zip");
        let out = export(&a, "mini", &zip).unwrap();
        assert_eq!(out.files, 8, "five, the swap's two, device.cqs");
        let got = run(&b, &zip, false).unwrap();
        assert!(got.skipped.is_empty() && got.notes.is_empty(), "{got:?}");
        let again = b.join("skins").join("mini");
        for n in ["moods/swap.json", "moods/swap.png", "device.cqs"] {
            assert_eq!(
                std::fs::read(pack.join(n)).unwrap(),
                std::fs::read(again.join(n)).unwrap()
            );
        }
        let loaded = skin::load(&b, "mini").unwrap();
        assert_eq!(loaded.swap().map(|s| s.meta.frames), Some(16));
        let mut found = Vec::new();
        extras(&again, "", &mut found).unwrap();
        assert!(found.is_empty(), "{found:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A bad swap atlas does not refuse the pack's import: it imports with
    /// the loader's note, no swap.
    #[test]
    fn a_bad_swap_atlas_imports_with_a_note() {
        let root = scratch("swap-bad-import");
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let swap = [
            (
                "moods/swap.json",
                content(&json!({"frames": 16, "fps": 30, "w": 320, "h": 256, "cols": 4})),
            ),
            ("moods/swap.png", blank_png(1000, 1000)),
        ];
        write_pack(&a, "mini", "1.2.3", &swap);
        let zip = root.join("mini-1.2.3.zip");
        export(&a, "mini", &zip).unwrap();
        let got = run(&b, &zip, false).unwrap();
        assert_eq!(
            got.notes,
            ["skin mini: moods/swap.png: 1000x1000 is not 4 x 320 by 4 x 256 (1280x1024); no swap"]
        );
        assert!(skin::load(&b, "mini").unwrap().swap().is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_export_is_the_same_bytes_twice() {
        let root = scratch("twice");
        full_pack(&root, "mini");
        // the starter's id comes from the file name, so Default's two
        // copies share it and differ in the folder
        for d in ["one", "two"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        for (id, a, b) in [
            ("mini", "a.zip", "b.zip"),
            ("default", "one/s.zip", "two/s.zip"),
        ] {
            export(&root, id, &root.join(a)).unwrap();
            export(&root, id, &root.join(b)).unwrap();
            let (x, y) = (
                std::fs::read(root.join(a)).unwrap(),
                std::fs::read(root.join(b)).unwrap(),
            );
            assert!(x == y && !x.is_empty(), "{id}");
        }
        // over an existing file it replaces it
        export(&root, "mini", &root.join("a.zip")).unwrap();
        assert_eq!(
            std::fs::read(root.join("a.zip")).unwrap(),
            std::fs::read(root.join("b.zip")).unwrap()
        );
        assert!(!root.join("a.zip.part").exists());
    }

    #[test]
    fn an_export_is_stored_in_its_id_folder_with_1980_dates() {
        let root = scratch("layout");
        full_pack(&root, "mini");
        let zip = root.join("o.zip");
        export(&root, "mini", &zip).unwrap();
        let b = std::fs::read(&zip).unwrap();
        let want: Vec<String> = PACK_FILES
            .iter()
            .filter(|n| root.join("skins/mini").join(n).is_file())
            .map(|n| format!("mini/{n}"))
            .collect();
        // the end record: no comment, and the file ends there
        let e = b.len() - 22;
        assert_eq!(&b[e..e + 4], b"PK\x05\x06");
        assert_eq!(le16(&b, e + 20), 0);
        assert_eq!(le16(&b, e + 10) as usize, want.len());
        let mut at = le32(&b, e + 16) as usize;
        let mut got = Vec::new();
        for _ in 0..want.len() {
            assert_eq!(&b[at..at + 4], b"PK\x01\x02");
            assert_eq!(le16(&b, at + 4), 20, "made by");
            assert_eq!(le16(&b, at + 6), 10, "needed");
            assert_eq!(le16(&b, at + 8), 0, "flags");
            assert_eq!(le16(&b, at + 10), 0, "Stored");
            assert_eq!((le16(&b, at + 12), le16(&b, at + 14)), (0, 0x21));
            assert_eq!(le32(&b, at + 20), le32(&b, at + 24), "csize = usize");
            let (n, x, c) = (
                le16(&b, at + 28) as usize,
                le16(&b, at + 30),
                le16(&b, at + 32),
            );
            assert_eq!(
                (x, c, le32(&b, at + 38)),
                (0, 0, 0),
                "no extra, comment, attrs"
            );
            got.push(String::from_utf8(b[at + 46..at + 46 + n].to_vec()).unwrap());
            // the local header agrees
            let l = le32(&b, at + 42) as usize;
            assert_eq!(&b[l..l + 4], b"PK\x03\x04");
            assert_eq!(
                (le16(&b, l + 8), le16(&b, l + 10), le16(&b, l + 12)),
                (0, 0, 0x21)
            );
            assert_eq!(le16(&b, l + 28), 0);
            at += 46 + n;
        }
        assert_eq!(got, want);
        assert_eq!(at, e, "the directory ends at the end record");
    }

    #[test]
    fn the_default_starter_imports_under_the_file_name_s_id() {
        let root = scratch("starter");
        let (a, b) = (root.join("a"), root.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let zip = root.join("Hello World.zip");
        let out = export(&a, "default", &zip).unwrap();
        assert_eq!(
            out,
            Exported {
                id: "hello-world".into(),
                name: "Hello World".into(),
                version: "0.1.0".into(),
                files: 20,
                starter: true
            }
        );
        let got = run(&b, &zip, false).unwrap();
        assert_eq!(
            (got.id.as_str(), got.name.as_str(), got.version.as_str()),
            ("hello-world", "Hello World", "0.1.0")
        );
        assert!(got.skipped.is_empty() && got.notes.is_empty(), "{got:?}");
        let dir = b.join("skins/hello-world");
        let m: Value =
            serde_json::from_slice(&std::fs::read(dir.join("skin.json")).unwrap()).unwrap();
        assert_eq!(m["voice"], "HELLO WORLD");
        assert!(m.get("author").is_none());
        assert!(dir.join("voice.md").is_file() && dir.join("LICENSE").is_file());
        assert!(!dir.join("NOTICE").exists());
        let s = skin::load(&b, "hello-world").unwrap();
        assert_eq!(s.moods().count(), 7);
        // the built-in is untouched by all this
        assert_eq!(skin::Skin::default().id(), "default");
    }

    #[test]
    fn an_export_of_default_works_with_no_skins_folder() {
        let root = scratch("noskins");
        assert!(!root.join("skins").exists());
        let out = export(&root, "default", &root.join("x.zip")).unwrap();
        assert_eq!((out.id.as_str(), out.files), ("x", 20));
        assert!(root.join("skins").is_dir() && root.join("x.zip").is_file());
    }

    #[test]
    fn an_export_into_data_skins_is_refused() {
        let root = scratch("inside");
        full_pack(&root, "mini");
        for dir in ["skins", "skins/mini"] {
            let zip = root.join(dir).join("o.zip");
            let (text, help) = refused(export(&root, "mini", &zip));
            assert_eq!(
                text,
                format!(
                    "Save the .zip outside {} - a file there is not part of any pack.",
                    show(&root.join("skins"))
                )
            );
            assert!(!help && !zip.exists());
        }
    }

    #[test]
    fn an_export_refuses_a_bad_name_or_folder() {
        let root = scratch("badout");
        let d = root.join("nodata");
        assert_eq!(
            refused(export(&d, "default", &root.join("a.zip"))).0,
            format!("No data folder at {}. Set up Chat Manager first.", show(&d))
        );
        assert_eq!(
            refused(export(&root, "default", &root.join("a.txt"))).0,
            "The file name must end in .zip."
        );
        let gone = root.join("gone");
        assert_eq!(
            refused(export(&root, "default", &gone.join("a.zip"))).0,
            format!("The folder {} is not there.", show(&gone))
        );
        assert_eq!(
            refused(export(&root, "nope", &root.join("a.zip"))).0,
            format!(
                "There is no skin pack nope in {}.",
                show(&root.join("skins"))
            )
        );
        write_pack(&root, "broke", "1", &[]);
        std::fs::remove_file(root.join("skins/broke/moods/idle.png")).unwrap();
        assert_eq!(
            refused(export(&root, "broke", &root.join("a.zip"))).0,
            "broke does not load, so it is not exported: moods/idle.png: missing"
        );
    }

    #[test]
    fn an_id_import_would_refuse_is_not_exported() {
        let root = scratch("longid");
        let id = "a".repeat(MAX_ID + 1);
        write_pack(&root, &id, "1", &[]);
        let zip = root.join("o.zip");
        let (text, help) = refused(export(&root, &id, &zip));
        assert_eq!(
            text,
            format!(
                "The pack id {id} is longer than 64 characters, so an import would refuse it. Rename the folder and its skin.json id, then export again."
            )
        );
        assert!(!help && !zip.exists() && !root.join("o.zip.part").exists());
        // 64 is the most import takes, so it goes
        let ok = "b".repeat(MAX_ID);
        write_pack(&root, &ok, "1", &[]);
        assert_eq!(export(&root, &ok, &zip).unwrap().id, ok);
    }

    #[test]
    fn a_pack_of_a_newer_format_says_to_update_mk5() {
        for format in [json!(2), json!("2.0"), json!("3.1")] {
            let root = scratch("newer");
            let data = root.join("data");
            std::fs::create_dir_all(&data).unwrap();
            let zip = root.join("in.zip");
            std::fs::write(&zip, zip_of(&json!({"pack": {"skin": {"format": format}}}))).unwrap();
            let major = format.as_str().map_or(2, |s| s[..1].parse().unwrap());
            let (text, help) = refused(run(&data, &zip, true));
            assert_eq!(
                text,
                format!(
                    "This pack is made for a newer skin pack format ({major}); this overlay reads 1. Update Mk5 (Chat Manager: Install terminal commands), then import again."
                )
            );
            assert!(help);
            assert!(!data.join("skins/mini").exists());
        }
        // an older major is still the loader's own say
        let root = scratch("older");
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let zip = root.join("in.zip");
        std::fs::write(&zip, zip_of(&json!({"pack": {"skin": {"format": 0}}}))).unwrap();
        let (text, _) = refused(run(&data, &zip, true));
        assert!(
            text.starts_with("This pack does not load: skin.json: format 0 is not 1."),
            "{text}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn an_export_onto_a_file_held_open_leaves_no_part() {
        let root = scratch("held");
        let out = root.join("o.zip");
        std::fs::write(&out, b"old").unwrap();
        let hold = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&out)
            .unwrap();
        let (text, help) = refused(export(&root, "default", &out));
        assert!(
            text.starts_with(&format!("Could not write {}: ", show(&out))),
            "{text}"
        );
        assert!(!help);
        drop(hold);
        assert!(!root.join("o.zip.part").exists());
        assert_eq!(std::fs::read(&out).unwrap(), b"old");
    }

    #[test]
    fn a_pack_over_a_cap_is_not_exported() {
        let root = scratch("overcap");
        write_pack(
            &root,
            "fat",
            "1",
            &[("LICENSE", vec![b'x'; 1024 * 1024 + 1])],
        );
        let zip = root.join("o.zip");
        assert_eq!(
            refused(export(&root, "fat", &zip)),
            (
                "LICENSE is over 1 MB, more than import takes; the pack is not exported."
                    .to_string(),
                false
            )
        );
        assert!(!zip.exists() && !root.join("o.zip.part").exists());
        // at the cap it goes
        write_pack(&root, "fat", "1", &[("LICENSE", vec![b'x'; 1024 * 1024])]);
        assert!(export(&root, "fat", &zip).is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn a_linked_file_is_not_exported() {
        let root = scratch("linked");
        let pack = write_pack(&root, "mini", "1", &[]);
        let secret = root.join("secret.txt");
        std::fs::write(&secret, "private").unwrap();
        // a file link needs a privilege some accounts lack: skip it there
        if std::os::windows::fs::symlink_file(&secret, pack.join("LICENSE")).is_ok() {
            let zip = root.join("o.zip");
            assert_eq!(
                refused(export(&root, "mini", &zip)),
                (
                    "LICENSE is a link, not a file; the pack is not exported.".to_string(),
                    false
                )
            );
            assert!(!zip.exists());
            std::fs::remove_file(pack.join("LICENSE")).unwrap();
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_linked_moods_folder_is_not_exported() {
        let root = scratch("linkedmoods");
        let pack = write_pack(&root, "mini", "1", &[]);
        // the whole folder moved out, so the pack still loads through the link
        let outside = root.join("outside");
        std::fs::rename(pack.join("moods"), &outside).unwrap();
        junction(&pack.join("moods"), &outside);
        let zip = root.join("o.zip");
        assert_eq!(
            refused(export(&root, "mini", &zip)),
            (
                "moods is a link, not a file; the pack is not exported.".to_string(),
                false
            )
        );
        assert!(!zip.exists());
        assert!(outside.join("idle.png").is_file());
    }

    // ---- replacing ---------------------------------------------------

    fn version_of(data: &Path, id: &str) -> String {
        skin::load(data, id).unwrap().manifest.version
    }

    #[test]
    fn a_replace_keeps_the_old_pack_in_replaced() {
        let (data, zip) = setup("replace", &pack_zip("", "mini", "0.2.0", 8, &[]));
        write_pack(&data, "mini", "0.1.0", &[]);
        let mut asked = Vec::new();
        let got = import(
            &data,
            &zip,
            &mut |e| {
                asked.push(e.clone());
                true
            },
            now(),
        )
        .unwrap();
        assert_eq!(
            asked,
            vec![Exists {
                id: "mini".into(),
                name: "Mini".into(),
                version: "0.2.0".into(),
                old_name: "Mini".into(),
                old_version: "0.1.0".into(),
            }]
        );
        assert_eq!(got.replaced, ".replaced/mini-20261102T030405Z");
        let skins = data.join("skins");
        assert_eq!(version_of(&data, "mini"), "0.2.0");
        let kept = skins.join(".replaced/mini-20261102T030405Z");
        let m: Value =
            serde_json::from_slice(&std::fs::read(kept.join("skin.json")).unwrap()).unwrap();
        assert_eq!(m["version"], "0.1.0");
        assert!(kept.join("moods/idle.png").is_file());
        // the same second again: the next name is free
        std::fs::write(&zip, pack_zip("", "mini", "0.3.0", 0, &[])).unwrap();
        let got = run(&data, &zip, true).unwrap();
        assert_eq!(got.replaced, ".replaced/mini-20261102T030405Z-2");
        assert_eq!(version_of(&data, "mini"), "0.3.0");
        assert_eq!(
            names_in(&skins),
            vec![".lock", ".replaced", "mini"],
            "no staging left"
        );
        assert_eq!(
            names_in(&skins.join(".replaced")),
            vec!["mini-20261102T030405Z", "mini-20261102T030405Z-2"]
        );
        // none of the dot folders is a Skin menu entry
        let ids: Vec<String> = skin::scan(&data).into_iter().map(|p| p.id).collect();
        assert_eq!(ids, vec!["default", "mini"]);
    }

    #[test]
    fn a_removed_pack_is_kept_in_replaced_a_broken_one_too() {
        let (data, _) = setup("remove", &[]);
        let skins = data.join("skins");
        write_pack(&data, "mini", "0.1.0", &[]);
        std::fs::create_dir_all(skins.join("My Draft")).unwrap();
        let got = remove(&data, "mini", now()).unwrap();
        assert_eq!(got, ".replaced/mini-20261102T030405Z");
        assert!(skins.join(&got).join("moods/idle.png").is_file());
        // back in, and out again in the same second
        write_pack(&data, "mini", "0.2.0", &[]);
        let got = remove(&data, "mini", now()).unwrap();
        assert_eq!(got, ".replaced/mini-20261102T030405Z-2");
        let got = remove(&data, "My Draft", now()).unwrap();
        assert!(skins.join(got).is_dir());
        assert_eq!(names_in(&skins), vec![".lock", ".replaced"]);
        // nothing but a pack's own folder is ever moved
        for id in [
            "mini",
            "",
            ".",
            "..",
            ".replaced",
            "../skins",
            "a/b",
            "a\\b",
            ".lock",
        ] {
            assert!(remove(&data, id, now()).is_err(), "{id}");
        }
        assert_eq!(names_in(&skins), vec![".lock", ".replaced"]);
    }

    #[test]
    fn a_declined_replace_leaves_both_as_they_were() {
        let (data, zip) = setup("declined", &pack_zip("", "mini", "0.2.0", 0, &[]));
        write_pack(&data, "mini", "0.1.0", &[]);
        match run(&data, &zip, false) {
            Err(Fail::Kept(e)) => assert_eq!(
                (e.version.as_str(), e.old_version.as_str()),
                ("0.2.0", "0.1.0")
            ),
            other => panic!("{other:?}"),
        }
        assert_eq!(version_of(&data, "mini"), "0.1.0");
        assert_eq!(names_in(&data.join("skins")), vec![".lock", "mini"]);
        assert!(zip.is_file());
    }

    #[test]
    fn a_swap_that_cannot_move_the_new_pack_in_puts_the_old_back() {
        let root = scratch("swap");
        let (target, backup) = (root.join("pack"), root.join("backup"));
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("skin.json"), "old").unwrap();
        // the new pack is not there to move
        assert!(swap(&target, &root.join("missing"), &backup).is_err());
        assert_eq!(std::fs::read(target.join("skin.json")).unwrap(), b"old");
        assert!(!backup.exists());
        // and when it is, the old goes to the backup
        let staged = root.join("staged");
        std::fs::create_dir_all(&staged).unwrap();
        std::fs::write(staged.join("skin.json"), "new").unwrap();
        swap(&target, &staged, &backup).unwrap();
        assert_eq!(std::fs::read(target.join("skin.json")).unwrap(), b"new");
        assert_eq!(std::fs::read(backup.join("skin.json")).unwrap(), b"old");
        assert!(!staged.exists());
    }

    #[test]
    fn a_replace_whose_old_pack_vanished_during_the_ask_still_imports() {
        let (data, zip) = setup("vanished", &pack_zip("", "mini", "0.2.0", 0, &[]));
        let dir = write_pack(&data, "mini", "0.1.0", &[]);
        let got = import(
            &data,
            &zip,
            &mut |_| {
                std::fs::remove_dir_all(&dir).unwrap();
                true
            },
            now(),
        )
        .unwrap();
        assert_eq!(got.replaced, "");
        assert_eq!(version_of(&data, "mini"), "0.2.0");
        let skins = data.join("skins");
        assert_eq!(names_in(&skins), vec![".lock", ".replaced", "mini"]);
        assert!(names_in(&skins.join(".replaced")).is_empty());
    }

    #[test]
    fn a_working_folder_is_never_replaced() {
        let (data, zip) = setup("working", &pack_zip("", "mini", "0.2.0", 0, &[]));
        let dir = write_pack(&data, "mini", "0.1.0", &[]);
        for n in [
            ".git/config",
            "drafts/a.txt",
            "moods/idle.webm",
            "README.md",
            "moods/moods/x.txt",
        ] {
            let p = dir.join(n);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let skins = show(&data.join("skins"));
        let (text, help) = refused(run(&data, &zip, true));
        assert_eq!(
            text,
            format!(
                "{skins}{MAIN_SEPARATOR}mini holds .git{MAIN_SEPARATOR}, README.md, drafts{MAIN_SEPARATOR} and 2 more, which a pack does not hold, so it looks like an author's working folder. Import will not replace it: rename or move that folder, then import again."
            )
        );
        assert!(!help);
        assert_eq!(version_of(&data, "mini"), "0.1.0");
        assert_eq!(names_in(&data.join("skins")), vec![".lock", "mini"]);
        // a pack folder with only what a pack holds is replaced
        std::fs::remove_dir_all(dir.join(".git")).unwrap();
        std::fs::remove_dir_all(dir.join("drafts")).unwrap();
        std::fs::remove_dir_all(dir.join("moods/moods")).unwrap();
        std::fs::remove_file(dir.join("moods/idle.webm")).unwrap();
        std::fs::remove_file(dir.join("README.md")).unwrap();
        std::fs::write(dir.join("Thumbs.db"), "x").unwrap();
        assert!(run(&data, &zip, true).is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn a_link_in_or_as_the_target_is_never_replaced() {
        let (data, zip) = setup("linkdirs", &pack_zip("", "mini", "0.2.0", 0, &[]));
        let outside = data.parent().unwrap().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep.txt"), "x").unwrap();
        let dir = write_pack(&data, "mini", "0.1.0", &[]);
        junction(&dir.join("drafts"), &outside);
        let skins = show(&data.join("skins"));
        let (text, _) = refused(run(&data, &zip, true));
        assert!(
            text.starts_with(&format!("{skins}\\mini holds drafts, which")),
            "{text}"
        );
        // the link itself as the folder; the pack renamed away, not deleted:
        // a deleted folder can linger delete-pending, and mklink then finds
        // its name taken
        std::fs::rename(&dir, data.join("mini-old")).unwrap();
        junction(&dir, &outside);
        let (text, _) = refused(run(&data, &zip, true));
        assert!(
            text.starts_with(&format!("{skins}\\mini holds a link, which")),
            "{text}"
        );
        assert!(outside.join("keep.txt").is_file());
    }

    // ---- staging and the lock ----------------------------------------

    #[test]
    fn a_staging_folder_that_is_there_is_never_reused() {
        let root = scratch("leftover");
        let same = root.join(".import-1-2");
        std::fs::create_dir_all(same.join("moods")).unwrap();
        std::fs::write(same.join("moods/stale.png"), "x").unwrap();
        std::fs::write(same.join("skin.json"), "not json").unwrap();
        let e = make_staging(&same).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(same.join("moods/stale.png")).unwrap(), b"x");
        assert_eq!(std::fs::read(same.join("skin.json")).unwrap(), b"not json");
        // a new one is made
        let fresh = root.join(".import-1-3");
        make_staging(&fresh).unwrap();
        assert!(fresh.is_dir());
    }

    #[test]
    fn staging_left_by_a_crash_is_swept_and_never_listed() {
        let (data, zip) = setup("crashed", &pack_zip("", "mini", "0.1.0", 0, &[]));
        let left = data.join("skins/.import-9-9");
        std::fs::create_dir_all(&left).unwrap();
        for (n, b) in pack_files("ghost", "1") {
            let p = left.join(n);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b).unwrap();
        }
        let ids = |d: &Path| skin::scan(d).into_iter().map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids(&data), vec!["default"]);
        run(&data, &zip, false).unwrap();
        assert!(!left.exists());
        assert_eq!(ids(&data), vec!["default", "mini"]);
    }

    #[test]
    fn a_held_lock_says_busy() {
        let (data, zip) = setup("busy", &pack_zip("", "mini", "0.1.0", 0, &[]));
        std::fs::create_dir_all(data.join("skins")).unwrap();
        let held = chatq_core::fsx::try_lock(&data.join("skins/.lock")).unwrap();
        let busy = "Another skin pack import or export is running. Try again when it ends.";
        assert_eq!(refused(run(&data, &zip, false)), (busy.to_string(), false));
        assert_eq!(
            refused(export(&data, "default", &data.join("o.zip"))),
            (busy.to_string(), false)
        );
        assert!(!data.join("skins/mini").exists());
        drop(held);
        assert!(run(&data, &zip, false).is_ok());
    }

    #[test]
    fn an_import_needs_a_data_folder_and_a_zip() {
        let root = scratch("nodata");
        let (text, help) = refused(import(
            &root.join("nope"),
            &root.join("a.zip"),
            &mut |_| true,
            now(),
        ));
        assert_eq!(
            text,
            format!(
                "No data folder at {}. Set up Chat Manager first.",
                show(&root.join("nope"))
            )
        );
        assert!(!help);
        let (text, _) = refused(import(&root, &root.join("a.zip"), &mut |_| true, now()));
        assert!(
            text.starts_with(&format!("Could not read {}: ", show(&root.join("a.zip")))),
            "{text}"
        );
    }
}
