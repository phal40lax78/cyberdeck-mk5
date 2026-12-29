//! The archive of a Claude chat. On the archive's own
//! volume the manifest is written first and the files are then renamed into
//! `archive/claude/<id>`, the transcript first: nothing is copied, nothing is
//! deleted, and a late append goes along. On another volume they are copied,
//! compared and flushed, and the originals go to the Recycle Bin. A kill at
//! any step leaves every byte in the home or the archive, for the next
//! archive or `chatrestore` to put right.

use super::{Cx, guard, leftovers, store};
use chatq_core::json::{get, ieq};
use chatq_core::time::Flavour;
use serde_json::{Value, json};
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

const MANIFEST: &str = "manifest.json";

/// How an archive ended.
pub enum Saved {
    Yes,
    /// kept: held, a link, an archive there already, or what will not write
    No,
    /// kept: on another volume, and the Recycle Bin will not take it
    NoBin,
}

/// What is where the chat's archive is to go.
pub enum Standing {
    /// nothing
    Free,
    /// a folder with no file of an archive in it: killed before its manifest
    Empty,
    /// this chat's archive without its transcript, to carry on from: its items
    Carry(Vec<Value>),
    /// any other: never written to
    Taken,
}

pub fn standing(dest: &Path, id: &str, file: &Path, fl: Flavour) -> Standing {
    if !store::there(dest) {
        return Standing::Free;
    }
    if !fs::symlink_metadata(dest).is_ok_and(|m| m.is_dir()) {
        return Standing::Taken;
    }
    let manifest = dest.join(MANIFEST);
    if !manifest.is_file() {
        return if no_files(dest) {
            Standing::Empty
        } else {
            Standing::Taken
        };
    }
    let Some(m) = chatq_core::fsx::read_json(&manifest, fl) else {
        return Standing::Taken;
    };
    let items = crate::tabs::items(get(Some(&m), "items"));
    let mine = str_of(&m, "id").is_some_and(|i| ieq(i, id))
        && items.iter().any(|it| {
            from_of(it).is_some_and(|f| ieq(&f.to_string_lossy(), &file.to_string_lossy()))
                && stored_of(dest, it).is_some_and(|s| !store::there(&s))
        });
    if mine {
        Standing::Carry(items.into_iter().cloned().collect())
    } else {
        Standing::Taken
    }
}

/// Empty folders, and a manifest half written, at most.
fn no_files(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|mut list| {
        list.all(|e| {
            e.is_ok_and(|e| match e.file_type() {
                Ok(t) if t.is_dir() => no_files(&e.path()),
                Ok(t) => {
                    t.is_file()
                        && e.file_name()
                            .to_string_lossy()
                            .starts_with("manifest.json.")
                }
                Err(_) => false,
            })
        })
    })
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    get(Some(v), key).and_then(Value::as_str)
}

fn from_of(item: &Value) -> Option<PathBuf> {
    str_of(item, "from").map(PathBuf::from)
}

fn stored_of(dest: &Path, item: &Value) -> Option<PathBuf> {
    let rel = str_of(item, "stored").filter(|r| !r.is_empty())?;
    Some(
        rel.split(['\\', '/'])
            .fold(dest.to_path_buf(), |p, part| p.join(part)),
    )
}

/// Everything at `src` is in `copy`, byte for byte, and none of it a link. A
/// folder partly there is still held.
pub(super) fn held(src: &Path, copy: &Path) -> bool {
    let (Ok(a), Ok(b)) = (fs::symlink_metadata(src), fs::symlink_metadata(copy)) else {
        return false;
    };
    if a.file_type().is_symlink() || b.file_type().is_symlink() || a.is_dir() != b.is_dir() {
        return false;
    }
    if a.is_dir() {
        return fs::read_dir(src).is_ok_and(|mut list| {
            list.all(|e| e.is_ok_and(|e| held(&e.path(), &copy.join(e.file_name()))))
        });
    }
    a.len() == b.len() && same_bytes(src, copy).unwrap_or(false)
}

fn same_bytes(a: &Path, b: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (fs::File::open(a)?, fs::File::open(b)?);
    let (mut x, mut y) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            return Ok(b.read(&mut y)? == 0);
        }
        if b.read_exact(&mut y[..n]).is_err() || x[..n] != y[..n] {
            return Ok(false);
        }
    }
}

/// A link, or a folder with one anywhere in it, or one that will not list:
/// what a link leads to is not the chat's, and it stays at home.
fn linked(p: &Path) -> bool {
    let Ok(m) = fs::symlink_metadata(p) else {
        return true;
    };
    if m.file_type().is_symlink() {
        return true;
    }
    m.is_dir()
        && !fs::read_dir(p).is_ok_and(|mut list| list.all(|e| e.is_ok_and(|e| !linked(&e.path()))))
}

/// One thing out of an archive: what is not at home moves there, in a folder
/// that is, its files one by one, and nothing is written over. True when none
/// of it is left that home does not have.
pub(super) fn restore_item(from: &Path, to: &Path) -> bool {
    if !store::there(to) {
        return put_back(from, to).is_ok();
    }
    let (Ok(a), Ok(b)) = (fs::symlink_metadata(from), fs::symlink_metadata(to)) else {
        return false;
    };
    if a.file_type().is_symlink() || b.file_type().is_symlink() {
        return false;
    }
    if a.is_dir() && b.is_dir() {
        let Ok(list) = fs::read_dir(from) else {
            return false;
        };
        // every one is tried, whatever an earlier one did
        let mut all = true;
        for e in list {
            all &= e.is_ok_and(|e| restore_item(&e.path(), &to.join(e.file_name())));
        }
        return all && fs::remove_dir(from).is_ok();
    }
    // the same bytes are at home already: the archive's copy is not needed
    held(from, to) && fs::remove_file(from).is_ok()
}

/// A file, or a folder and what is in it, copied and on the disk, each file
/// with its time. `to` must not be there; `made` gets every path created,
/// the outer before the inner.
fn copy(from: &Path, to: &Path, made: &mut Vec<PathBuf>) -> io::Result<()> {
    let m = fs::symlink_metadata(from)?;
    if m.file_type().is_symlink() {
        return Err(io::Error::other("a link"));
    }
    if let Some(d) = to.parent() {
        fs::create_dir_all(d)?;
    }
    if m.is_dir() {
        fs::create_dir(to)?;
        made.push(to.to_path_buf());
        for e in fs::read_dir(from)? {
            let e = e?;
            copy(&e.path(), &to.join(e.file_name()), made)?;
        }
        return Ok(());
    }
    let mut out = fs::File::create_new(to)?;
    made.push(to.to_path_buf());
    io::copy(&mut fs::File::open(from)?, &mut out)?;
    out.set_modified(m.modified()?)?;
    out.sync_all()
}

#[cfg(windows)]
fn one_volume(from: &Path, to: &Path) -> bool {
    crate::sys::bin::same_volume(from, to)
}

#[cfg(not(windows))]
fn one_volume(from: &Path, to: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    matches!((fs::metadata(from), fs::metadata(to)), (Ok(a), Ok(b)) if a.dev() == b.dev())
}

/// Whether `file` is on another volume than the archive, so that its
/// original would go to the bin.
pub(super) fn crosses(cx: &Cx, file: &Path) -> bool {
    let root = cx.env.archive_dir.join("claude");
    // the archive's folder may not be made yet: the nearest one there is
    let at = root.ancestors().find(|p| p.exists());
    cx.seams.across || !file.parent().zip(at).is_some_and(|(d, a)| one_volume(d, a))
}

/// One thing on its way into the archive.
struct Source {
    from: PathBuf,
    /// its name in `files`
    leaf: String,
    /// on another volume than the archive
    across: bool,
}

impl Source {
    fn item(&self, transcript: bool) -> Value {
        // `files\` on every system, as the manifest writes it, and its
        // readers take it anywhere; off Windows a `\` in a path we join is
        // part of the file's name
        json!({ "from": self.from.to_string_lossy(),
            "stored": format!("files\\{}", self.leaf), "transcript": transcript })
    }

    fn at(&self, dir: &Path) -> PathBuf {
        dir.join("files").join(&self.leaf)
    }
}

/// One thing out of the archive again. Nothing is written over: Err where
/// `to` is there, or the move fails. Across volumes the copy is compared
/// before the archive's goes.
pub(super) fn put_back(from: &Path, to: &Path) -> io::Result<()> {
    if store::there(to) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    if let Some(d) = to.parent() {
        fs::create_dir_all(d)?;
    }
    move_new(from, to, to.parent().is_some_and(|d| one_volume(from, d)))
}

/// [put_back]'s move. Something at `to`, come since it was looked for, is
/// neither written over nor removed: only what this call created goes.
pub(super) fn move_new(from: &Path, to: &Path, same_volume: bool) -> io::Result<()> {
    if same_volume {
        return crate::sys::rename_new(from, to);
    }
    let mut made = Vec::new();
    let copied = copy(from, to, &mut made);
    if !(copied.is_ok() && held(from, to)) {
        for p in made.iter().rev() {
            // a folder that holds something else by now stays
            let _ = fs::remove_file(p).or_else(|_| fs::remove_dir(p));
        }
        return Err(copied
            .err()
            .unwrap_or_else(|| io::Error::other("the copy does not match")));
    }
    if from.is_dir() {
        fs::remove_dir_all(from)
    } else {
        fs::remove_file(from)
    }
}

/// The chat `id` with its transcript `file` into the archive.
pub(super) fn save(cx: &Cx, file: &Path, id: &str, title: &str, group: &str) -> Saved {
    let arch = cx.env.archive_dir.clone();
    let root = arch.join("claude");
    let dest = root.join(id);
    let part = root.join(format!(".partial-{id}"));
    let drop_path = |d: &Path| {
        if store::there(d) {
            let _ = guard::remove(d, &[&arch]);
        }
    };
    if fs::create_dir_all(&root).is_err() || !fs::symlink_metadata(file).is_ok_and(|m| m.is_file())
    {
        return Saved::No;
    }
    // only ever copies: nothing leaves the home while it has this name
    drop_path(&part);
    let carried = match standing(&dest, id, file, cx.env.env.fl) {
        Standing::Free => None,
        Standing::Empty => {
            drop_path(&dest);
            None
        }
        Standing::Carry(items) => Some(items),
        Standing::Taken => return Saved::No,
    };
    let home = cx.home().to_path_buf();
    let extras = leftovers::of(file, &home, cx.env.env.fl)
        .into_iter()
        .filter(|p| !linked(p) && guard::inside(p, &home));
    let sources: Vec<Source> = std::iter::once(file.to_path_buf())
        .chain(extras)
        .enumerate()
        .map(|(mut n, from)| {
            let name = from
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            while store::there(&dest.join("files").join(format!("{n}-{name}"))) {
                n += 100;
            }
            let across = cx.seams.across || !from.parent().is_some_and(|d| one_volume(d, &root));
            Source {
                leaf: format!("{n}-{name}"),
                from,
                across,
            }
        })
        .collect();
    let across = sources.iter().any(|s| s.across);

    // what a carried archive holds besides: kept unless home has it all again
    let old_text = fs::read(dest.join(MANIFEST)).ok();
    let mut old = Vec::new();
    for it in carried.iter().flatten() {
        let Some(stored) = stored_of(&dest, it).filter(|s| store::there(s)) else {
            continue;
        };
        match from_of(it) {
            Some(from) if held(&stored, &from) => drop_path(&stored),
            _ => old.push(it.clone()),
        }
    }

    // a new archive of copies is made beside its name and then given it; any
    // other is made in place, the folder ours alone
    let staged = across && carried.is_none();
    let build = if staged { &part } else { &dest };
    if carried.is_none() && fs::create_dir(build).is_err() {
        return Saved::No;
    }
    cx.step("made");
    let undo = |build: &Path| {
        if carried.is_none() {
            drop_path(build);
            return;
        }
        for s in &sources {
            drop_path(&s.at(build));
        }
        if let Some(text) = &old_text {
            let _ = chatq_core::fsx::save_bytes(&build.join(MANIFEST), text);
        }
    };

    // the transcript and each extra on another volume, copied first
    let mut listed = vec![true; sources.len()];
    for (i, s) in sources.iter().enumerate().filter(|(_, s)| s.across) {
        let to = s.at(build);
        if copy(&s.from, &to, &mut Vec::new()).is_ok() && held(&s.from, &to) {
            cx.step("copied");
        } else if i == 0 {
            undo(build);
            return Saved::No;
        } else {
            // it stays where it is, and the manifest does not name it
            drop_path(&to);
            listed[i] = false;
        }
    }
    let manifest = |listed: &[bool]| {
        let items: Vec<Value> = sources
            .iter()
            .enumerate()
            .filter(|(i, _)| listed[*i])
            .map(|(i, s)| s.item(i == 0))
            .chain(old.iter().cloned())
            .collect();
        json!({
            "v": 1, "provider": "claude", "id": id, "title": title, "group": group,
            "archivedAt": chatq_core::time::stamp_utc(cx.now()), "items": items,
        })
        .to_string()
    };
    let write = |dir: &Path, listed: &[bool]| {
        let path = dir.join(MANIFEST);
        chatq_core::fsx::save_text(&path, &manifest(listed))?;
        fs::OpenOptions::new().write(true).open(&path)?.sync_all()
    };
    if fs::create_dir_all(build.join("files")).is_err() || write(build, &listed).is_err() {
        undo(build);
        return Saved::No;
    }
    cx.step("manifest");
    if staged {
        if fs::rename(&part, &dest).is_err() {
            undo(&part);
            return Saved::No;
        }
        cx.step("placed");
    }

    // the window writes a listed chat back as a stub when it reloads, exactly
    // as it does a deleted one - the same tombstone takes that back, and is
    // there before the transcript goes
    let tomb = &cx.env.tomb_path;
    let line = store::add_tombstone(tomb, file, cx.now(), cx.env.env.zone);
    cx.step("tombstone");
    let take = |s: &Source| -> io::Result<()> {
        let done = if s.across {
            (cx.seams.keep)(&s.from, &[&home])
        } else {
            fs::rename(&s.from, s.at(&dest))
        };
        cx.step("taken");
        done
    };
    let moved = take(&sources[0]);
    // the move's own answer says what happened: something at the old path
    // after a move that went is a stub written back, and the archive holds
    // the only transcript. Across volumes a bin that errs with the file gone
    // leaves the copy as all there is.
    if moved.is_err() && (!sources[0].across || store::there(file)) {
        store::drop_tombstone(tomb, &line);
        undo(&dest);
        return match moved {
            Err(e) if sources[0].across && e.kind() == io::ErrorKind::Unsupported => Saved::NoBin,
            _ => Saved::No,
        };
    }
    cx.step("moved");
    let mut dropped = false;
    for (i, s) in sources.iter().enumerate().skip(1) {
        if !listed[i] {
            continue;
        }
        let gone = take(s).is_ok();
        if gone {
            cx.step("moved");
        } else if !s.across || held(&s.at(&dest), &s.from) {
            // all of it is still at home, so ours is not needed; a folder the
            // bin took part of keeps its copy and its place
            if s.across {
                drop_path(&s.at(&dest));
            }
            listed[i] = false;
            dropped = true;
        }
    }
    if dropped {
        // one not there is skipped by chatrestore, so a failure here is none
        let _ = write(&dest, &listed);
    }
    store::drop_index_row(&cx.env.index_path, file);
    Saved::Yes
}
