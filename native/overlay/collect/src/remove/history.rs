//! One chat's entries out of a file every chat shares: the AI's prompt
//! history and its indexes. Under the owner's lock where it has one, written
//! beside, flushed and swapped; every other byte as it lay. What is taken out
//! is kept nowhere and said in no log.
//!
//! The formats and the locks are the owners' own: Claude Code's
//! `history.jsonl.lock` folder (ataleckij/claude-chats-delete, history.go),
//! Codex's OS locks on `history.jsonl` and `session_index.jsonl.lock`
//! (openai/codex, message-history and rollout/session_index.rs); Gemini CLI
//! takes none on `logs.json`.

use serde_json::Value;
use serde_json::value::RawValue;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

const BOM: &[u8] = b"\xEF\xBB\xBF";
/// Waits for a lock, [PAUSE] apart.
const TRIES: u32 = 30;
/// Reads of a file that changes under the edit.
const READS: u32 = 3;
const PAUSE: Duration = Duration::from_millis(100);

/// The lock the file's owner takes to write it.
#[derive(Clone, Debug)]
pub enum Lock {
    None,
    /// a folder `<file>.lock`, there while it is held
    Folder,
    /// an OS lock on this other file
    File(PathBuf),
    /// an OS lock on the file itself
    Itself,
}

/// Where the entries are.
#[derive(Clone, Copy, Debug)]
pub enum Shape<'a> {
    /// a JSON object on each line
    Lines,
    /// the elements of a JSON array, the whole document or this member
    Array(Option<&'a str>),
}

/// The file's entries whose `key` is `id` are taken out. The entries that
/// went are returned: none where the file has none, or is not there. Err says
/// why the file was left as it was.
pub fn drop_entries(
    path: &Path,
    lock: &Lock,
    shape: Shape,
    key: &str,
    id: &str,
    mut step: impl FnMut(&str),
) -> Result<(Vec<Value>, Vec<u8>), String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let fail = |why: &str| Err(format!("{name}: {why}"));
    let hit = |v: &Value| {
        v.get(key)
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case(id))
    };
    // a linked file is edited where it lies, the link left as it is
    let path = match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => match fs::canonicalize(path) {
            Ok(p) => p,
            Err(_) => return fail("its link leads nowhere"),
        },
        Ok(_) => path.to_path_buf(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((Vec::new(), Vec::new())),
        Err(_) => return fail("it cannot be read"),
    };
    // looked at before locking: nothing to take out, nothing to write
    match fs::read(&path) {
        Ok(b) => match cut(&b, shape, &hit) {
            Some((gone, _)) if gone.is_empty() => return Ok((gone, b)),
            Some(_) => {}
            None => return fail("it is not the JSON expected, so it was left"),
        },
        // held by a lock that shuts readers out: the locked read says more
        Err(_) if matches!(lock, Lock::Itself) => {}
        Err(_) => return fail("it cannot be read"),
    }
    let mut held = match Held::take(&path, lock) {
        Ok(h) => h,
        Err(_) => return fail("its owner holds it, so it was left"),
    };
    for _ in 0..READS {
        let Ok(before) = held.read(&path) else {
            return fail("it cannot be read");
        };
        let Some((gone, after)) = cut(&before, shape, &hit) else {
            return fail("it is not the JSON expected, so it was left");
        };
        if gone.is_empty() {
            return Ok((gone, before));
        }
        let beside = beside(&path);
        if write_new(&beside, &after, &path).is_err() {
            let _ = fs::remove_file(&beside);
            return fail("the new copy could not be written");
        }
        step("history-written");
        // the one who writes without the lock is caught here
        if !held.read(&path).is_ok_and(|now| now == before) {
            let _ = fs::remove_file(&beside);
            continue;
        }
        if swap(&beside, &path).is_err() {
            let _ = fs::remove_file(&beside);
            return fail("it could not be replaced");
        }
        step("history-swapped");
        held.salvage(&path, before.len() as u64);
        return Ok((gone, after));
    }
    fail("it kept changing, so it was left")
}

/// The entries `hit` names, and the file without them. None where the
/// document is not what `shape` says.
fn cut(bytes: &[u8], shape: Shape, hit: &dyn Fn(&Value) -> bool) -> Option<(Vec<Value>, Vec<u8>)> {
    let bom = if bytes.starts_with(BOM) { BOM.len() } else { 0 };
    let mut gone = Vec::new();
    match shape {
        Shape::Lines => {
            let mut out = bytes[..bom].to_vec();
            for line in bytes[bom..].split_inclusive(|b| *b == b'\n') {
                // a line that does not read is nobody's: it stays
                match serde_json::from_slice::<Value>(line) {
                    Ok(v) if hit(&v) => gone.push(v),
                    _ => out.extend_from_slice(line),
                }
            }
            Some((gone, out))
        }
        Shape::Array(member) => {
            let mut out = bytes.to_vec();
            while let Some((from, to, v)) = next_cut(&out[bom..], member, hit)? {
                out.drain(bom + from..bom + to);
                gone.push(v);
            }
            Some((gone, out))
        }
    }
}

/// The span to take out of `text` for the first element `hit` names, the
/// comma that goes with it included.
#[allow(clippy::type_complexity)]
fn next_cut(
    text: &[u8],
    member: Option<&str>,
    hit: &dyn Fn(&Value) -> bool,
) -> Option<Option<(usize, usize, Value)>> {
    let text = std::str::from_utf8(text).ok()?;
    let list: Vec<&RawValue> = match member {
        None => serde_json::from_str(text).ok()?,
        Some(m) => {
            let doc: std::collections::HashMap<String, &RawValue> =
                serde_json::from_str(text).ok()?;
            match doc.get(m) {
                Some(raw) => serde_json::from_str(raw.get()).ok()?,
                None => return Some(None),
            }
        }
    };
    let start = |r: &RawValue| r.get().as_ptr() as usize - text.as_ptr() as usize;
    let end = |r: &RawValue| start(r) + r.get().len();
    for (i, raw) in list.iter().enumerate() {
        let Ok(v) = serde_json::from_str::<Value>(raw.get()) else {
            continue;
        };
        if !hit(&v) {
            continue;
        }
        let span = if let Some(next) = list.get(i + 1) {
            (start(raw), start(next))
        } else if i > 0 {
            (end(list[i - 1]), end(raw))
        } else {
            (start(raw), end(raw))
        };
        return Some(Some((span.0, span.1, v)));
    }
    Some(None)
}

/// The lock while it is held.
enum Held {
    None,
    Folder(PathBuf),
    File(#[allow(dead_code)] File),
    Itself(File),
}

impl Held {
    fn take(path: &Path, lock: &Lock) -> io::Result<Held> {
        let os_lock = |p: &Path, make: bool| -> io::Result<File> {
            let f = OpenOptions::new()
                .read(true)
                .write(true)
                .create(make)
                .truncate(false)
                .open(p)?;
            for _ in 0..TRIES {
                match f.try_lock() {
                    Ok(()) => return Ok(f),
                    Err(fs::TryLockError::WouldBlock) => std::thread::sleep(PAUSE),
                    Err(fs::TryLockError::Error(e)) => return Err(e),
                }
            }
            Err(io::ErrorKind::WouldBlock.into())
        };
        match lock {
            Lock::None => Ok(Held::None),
            Lock::File(p) => Ok(Held::File(os_lock(p, true)?)),
            Lock::Itself => Ok(Held::Itself(os_lock(path, false)?)),
            Lock::Folder => {
                let mut name = path.as_os_str().to_os_string();
                name.push(".lock");
                let dir = PathBuf::from(name);
                for _ in 0..TRIES {
                    match fs::create_dir(&dir) {
                        Ok(()) => return Ok(Held::Folder(dir)),
                        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                            std::thread::sleep(PAUSE);
                        }
                        Err(e) => return Err(e),
                    }
                }
                Err(io::ErrorKind::WouldBlock.into())
            }
        }
    }

    /// The file's bytes. An OS lock shuts out every other handle on Windows,
    /// so a file locked by itself is read through the lock's own.
    fn read(&mut self, path: &Path) -> io::Result<Vec<u8>> {
        match self {
            Held::Itself(f) => {
                let mut out = Vec::new();
                f.seek(SeekFrom::Start(0))?;
                f.read_to_end(&mut out)?;
                Ok(out)
            }
            _ => fs::read(path),
        }
    }

    /// A writer that had the old file open before the swap and waited for its
    /// lock writes its line there: it is carried over.
    fn salvage(&mut self, path: &Path, had: u64) {
        let Held::Itself(f) = self else { return };
        let _ = f.unlock();
        std::thread::sleep(PAUSE * 3);
        let mut late = Vec::new();
        if f.try_lock_shared().is_err()
            || f.seek(SeekFrom::Start(had)).is_err()
            || f.read_to_end(&mut late).is_err()
            || late.is_empty()
        {
            return;
        }
        if let Ok(mut now) = OpenOptions::new().append(true).open(path) {
            let _ = now.write_all(&late);
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Held::Folder(d) = self {
            let _ = fs::remove_dir(d);
        }
    }
}

fn beside(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".chatq-{}.tmp", std::process::id()));
    PathBuf::from(name)
}

fn write_new(at: &Path, bytes: &[u8], like: &Path) -> io::Result<()> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(at)?;
    f.set_permissions(fs::metadata(like)?.permissions())?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// A rename over the file, tried again while a reader without delete sharing
/// has it open.
fn swap(from: &Path, to: &Path) -> io::Result<()> {
    let mut last = fs::rename(from, to);
    for _ in 0..TRIES {
        if last.is_ok() {
            break;
        }
        std::thread::sleep(PAUSE);
        last = fs::rename(from, to);
    }
    last
}

#[cfg(test)]
mod tests;
