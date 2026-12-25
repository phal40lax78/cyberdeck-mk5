// The history mirror's rules, per file (docs/maintenance-spec.md 6.2), and its
// manifest, `backup.json` (6.3). A [Mirror] is one folder; [Mirror::file] takes
// one source file into it by the rules:
//
// - not in the mirror: copied; same size and time: skipped;
// - larger at the source with the same prefix (it grew): copied over;
// - larger, not the same prefix (rewritten, then longer): the mirror's old copy
//   moves to `.kept/<yyyy-mm-dd>/<same relative path>`, then the source is copied;
// - same size and a time apart: bytes equal, only the time is set; else as the
//   line above;
// - smaller at the source (a rewrite, a compaction, a cut): the mirror's copy
//   stays and the source's version goes to `.kept/...`, unless `.kept` holds
//   a copy of the same size and SHA-256 for that path (so a source that stays
//   shorter costs one copy, not one a day). A transcript is never copied over
//   a longer copy.
//
// Times are compared with a 2 s tolerance (a FAT or exFAT drive keeps 2 s
// steps). Every copy is written to `<name>.part`, renamed, and given the
// source's modified time. A source is opened with share read/write/delete, so
// a chat being written is copied as it stands.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

pub const FORMAT: u64 = 1;

/// Two times this far apart or less are the same time.
pub const TOLERANCE_MS: i64 = 2000;

/// How much of each end of a file the same-prefix test reads.
const SPAN: u64 = 64 * 1024;

/// FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
const SHARE_ALL: u32 = 7;

// ---- times and files --------------------------------------------------------

pub fn millis(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_millis()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_millis()).unwrap_or(i64::MAX),
    }
}

pub fn from_millis(ms: i64) -> SystemTime {
    let d = Duration::from_millis(ms.unsigned_abs());
    if ms >= 0 {
        UNIX_EPOCH + d
    } else {
        UNIX_EPOCH - d
    }
}

/// `2026-12-11T10:15:00Z` for a time.
pub fn iso(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|t| t.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

/// A file opened for reading while another process may write it.
pub fn open_shared(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(SHARE_ALL)
        .open(path)
}

/// The file's modified time set.
pub fn set_modified(path: &Path, t: SystemTime) -> io::Result<()> {
    OpenOptions::new()
        .write(true)
        .share_mode(SHARE_ALL)
        .open(path)?
        .set_modified(t)
}

fn modified_ms(m: &fs::Metadata) -> i64 {
    m.modified().map(millis).unwrap_or(0)
}

fn fill(r: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        let k = r.read(&mut buf[n..])?;
        if k == 0 {
            break;
        }
        n += k;
    }
    Ok(n)
}

/// Whether `len` bytes at `at` are the same in both.
fn equal_at<A: Read + Seek, B: Read + Seek>(
    a: &mut A,
    b: &mut B,
    at: u64,
    len: u64,
) -> io::Result<bool> {
    a.seek(SeekFrom::Start(at))?;
    b.seek(SeekFrom::Start(at))?;
    let n = usize::try_from(len).unwrap_or(0);
    let (mut x, mut y) = (vec![0u8; n], vec![0u8; n]);
    let (nx, ny) = (fill(a, &mut x)?, fill(b, &mut y)?);
    Ok(nx == n && ny == n && x == y)
}

/// Same prefix (spec 6.2): the mirror's copy (`mirror`, `mlen` bytes) is no
/// longer than the source's and its first and its last 64 KB equal the
/// source's bytes at the same offsets: two reads of at most 64 KB a side,
/// whatever the size. An append changes neither, a rewrite almost always
/// changes one.
pub fn same_prefix<A: Read + Seek, B: Read + Seek>(
    mirror: &mut A,
    mlen: u64,
    source: &mut B,
    slen: u64,
) -> io::Result<bool> {
    if mlen > slen {
        return Ok(false);
    }
    let span = mlen.min(SPAN);
    if !equal_at(mirror, source, 0, span)? {
        return Ok(false);
    }
    if mlen > span {
        return equal_at(mirror, source, mlen - span, span);
    }
    Ok(true)
}

/// Whether the two hold the same `len` bytes, read in 64 KB pieces.
fn same_bytes<A: Read + Seek, B: Read + Seek>(a: &mut A, b: &mut B, len: u64) -> io::Result<bool> {
    a.seek(SeekFrom::Start(0))?;
    b.seek(SeekFrom::Start(0))?;
    let (mut x, mut y) = (vec![0u8; SPAN as usize], vec![0u8; SPAN as usize]);
    let mut left = len;
    while left > 0 {
        let want = left.min(SPAN) as usize;
        let (nx, ny) = (fill(a, &mut x[..want])?, fill(b, &mut y[..want])?);
        if nx != want || ny != want || x[..want] != y[..want] {
            return Ok(false);
        }
        left -= want as u64;
    }
    Ok(true)
}

/// `path` with `.part` after its name.
pub fn part_of(path: &Path) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(".part");
    PathBuf::from(p)
}

/// `a/b.jsonl` as `a/b.2.jsonl`: where a second file of one name goes.
fn numbered(path: &Path, n: u32) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = match path.extension() {
        Some(e) => format!("{stem}.{n}.{}", e.to_string_lossy()),
        None => format!("{stem}.{n}"),
    };
    path.with_file_name(name)
}

/// The app a mirror-relative path is of, for the words in `kept`.
fn app_of(rel: &str) -> &'static str {
    if rel.starts_with("codex/") {
        "Codex"
    } else if rel.starts_with("chatq/") {
        "Chat Manager"
    } else {
        "Claude"
    }
}

// ---- the manifest -----------------------------------------------------------

/// A copy kept aside in `.kept`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    /// below the mirror, `/`: `.kept/2026-12-11/claude/projects/...`
    pub path: String,
    /// the mirror-relative path of the file it is a version of
    pub of: String,
    pub why: String,
    pub bytes: u64,
    pub sha256: String,
}

impl Kept {
    fn to_value(&self) -> Value {
        json!({"path": self.path, "of": self.of, "why": self.why,
               "bytes": self.bytes, "sha256": self.sha256})
    }

    fn from_value(v: &Value) -> Option<Kept> {
        Some(Kept {
            path: v.get("path")?.as_str()?.to_string(),
            of: v.get("of")?.as_str()?.to_string(),
            why: v
                .get("why")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            bytes: v.get("bytes")?.as_u64()?,
            sha256: v
                .get("sha256")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
        })
    }
}

/// One chat in the mirror.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chat {
    /// `claude` or `codex`
    pub provider: String,
    pub id: String,
    /// Claude's project key; none for Codex
    pub key: Option<String>,
    pub cwd: Option<String>,
    pub title: Option<String>,
    /// the mirror's copy
    pub bytes: u64,
    /// the mirror's copy, which has the source's time
    pub modified: String,
    /// the date the source was first found gone
    pub gone: Option<String>,
    /// the mirror's copy, below the mirror, `/`
    pub file: String,
}

impl Chat {
    fn to_value(&self) -> Value {
        json!({"provider": self.provider, "id": self.id, "key": self.key,
               "cwd": self.cwd, "title": self.title, "bytes": self.bytes,
               "modified": self.modified, "gone": self.gone, "file": self.file})
    }

    fn from_value(v: &Value) -> Option<Chat> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let provider = s("provider")?;
        let id = s("id")?;
        let key = s("key");
        let file = s("file").unwrap_or_else(|| match (provider.as_str(), &key) {
            ("claude", Some(k)) => format!("claude/projects/{k}/{id}.jsonl"),
            _ => String::new(),
        });
        Some(Chat {
            provider,
            id,
            key,
            cwd: s("cwd"),
            title: s("title"),
            bytes: v.get("bytes").and_then(Value::as_u64).unwrap_or(0),
            modified: s("modified").unwrap_or_default(),
            gone: s("gone"),
            file,
        })
    }
}

/// `<dir>/backup.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    pub last_pass: String,
    pub machine: String,
    pub home: String,
    pub chats: Vec<Chat>,
    pub kept: Vec<Kept>,
}

impl Manifest {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join("backup.json")
    }

    /// The manifest of `dir`: none yet is an empty one. One that does not
    /// parse is set aside as `backup.json.bad` and read as empty (the next
    /// pass writes a new one); one of a newer format, or that cannot be read
    /// now, is Err and left alone.
    pub fn read(dir: &Path) -> Result<Manifest, String> {
        let path = Manifest::path(dir);
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Manifest::default()),
            // held by a sync client or a scanner: reading it as empty would
            // let the pass write over the whole list
            Err(e) => return Err(format!("backup.json could not be read ({e}); left alone")),
        };
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        let Ok(Value::Object(o)) = serde_json::from_slice::<Value>(bytes) else {
            let _ = fs::copy(&path, path.with_file_name("backup.json.bad"));
            return Ok(Manifest::default());
        };
        if o.get("format").and_then(Value::as_u64).unwrap_or(FORMAT) > FORMAT {
            return Err("backup.json was made by a newer Chat Manager and is left alone".into());
        }
        let s = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let list = |k: &str| {
            o.get(k)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        Ok(Manifest {
            last_pass: s("lastPass"),
            machine: s("machine"),
            home: s("home"),
            chats: list("chats").iter().filter_map(Chat::from_value).collect(),
            kept: list("kept").iter().filter_map(Kept::from_value).collect(),
        })
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("format".into(), json!(FORMAT));
        m.insert("lastPass".into(), json!(self.last_pass));
        m.insert("machine".into(), json!(self.machine));
        m.insert("home".into(), json!(self.home));
        m.insert(
            "chats".into(),
            Value::Array(self.chats.iter().map(Chat::to_value).collect()),
        );
        m.insert(
            "kept".into(),
            Value::Array(self.kept.iter().map(Kept::to_value).collect()),
        );
        Value::Object(m)
    }

    /// Written atomically.
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        let text = serde_json::to_string_pretty(&self.to_value()).map_err(io::Error::other)? + "\n";
        chatq_core::fsx::save_text(&Manifest::path(dir), &text)
    }
}

// ---- one folder -------------------------------------------------------------

/// What [Mirror::file] did with one file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    Skipped,
    /// copied, new or grown; the bytes written
    Copied(u64),
    /// the old copy kept aside, the source copied; the bytes written
    KeptOld(u64),
    /// only the time set
    TimeSet,
    /// the source is shorter: its version kept aside, the mirror's stays
    KeptSource,
    /// the source is shorter, and `.kept` holds that version already
    AlreadyKept,
}

pub struct Mirror {
    pub dir: PathBuf,
    /// today, `2026-12-11`: the `.kept` folder's name
    date: String,
    pub kept: Vec<Kept>,
    /// how many `.kept` copies this pass has made
    pub kept_new: u64,
}

impl Mirror {
    pub fn new(dir: &Path, date: &str, kept: Vec<Kept>) -> Mirror {
        Mirror {
            dir: dir.to_path_buf(),
            date: date.to_string(),
            kept,
            kept_new: 0,
        }
    }

    /// `src` copied to `dest` by way of `<dest>.part`, with `mtime`, from its
    /// start; the bytes written. Fewer than `min` bytes (the source was
    /// rewritten shorter meanwhile) is an error and `dest` is left as it was.
    fn put(src: &mut File, dest: &Path, mtime: SystemTime, min: u64) -> io::Result<u64> {
        if let Some(d) = dest.parent() {
            fs::create_dir_all(d)?;
        }
        let part = part_of(dest);
        let r = (|| {
            let mut out = File::create(&part)?;
            src.seek(SeekFrom::Start(0))?;
            let n = io::copy(src, &mut out)?;
            if n < min {
                return Err(io::Error::other(
                    "the source became shorter while it was copied",
                ));
            }
            out.set_modified(mtime)?;
            drop(out);
            fs::rename(&part, dest)?;
            Ok(n)
        })();
        if r.is_err() {
            let _ = fs::remove_file(&part);
        }
        r
    }

    /// Where a version of `rel` goes in today's `.kept`; a file already
    /// there (a second rewrite the same day) is never replaced.
    fn kept_slot(&self, rel: &str) -> PathBuf {
        let base = self.dir.join(".kept").join(&self.date).join(rel);
        let mut n = 2;
        let mut p = base.clone();
        while p.exists() {
            p = numbered(&base, n);
            n += 1;
        }
        p
    }

    fn rel_of(&self, p: &Path) -> String {
        p.strip_prefix(&self.dir)
            .unwrap_or(p)
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/")
    }

    /// The mirror's old copy of `rel` moved into today's `.kept`; where it
    /// went.
    fn keep_old(&mut self, rel: &str, mpath: &Path, mlen: u64) -> io::Result<PathBuf> {
        let slot = self.kept_slot(rel);
        if let Some(d) = slot.parent() {
            fs::create_dir_all(d)?;
        }
        fs::rename(mpath, &slot)?;
        let sha = chatq_core::fsx::sha256_file(&slot)?;
        self.kept.push(Kept {
            path: self.rel_of(&slot),
            of: rel.to_string(),
            why: format!("rewritten in {}", app_of(rel)),
            bytes: mlen,
            sha256: sha,
        });
        self.kept_new += 1;
        Ok(slot)
    }

    /// The source's shorter version: kept aside once.
    fn keep_shorter(
        &mut self,
        rel: &str,
        src: &mut File,
        src_path: &Path,
        slen: u64,
        mtime: SystemTime,
    ) -> io::Result<Done> {
        let held =
            |m: &Mirror, k: &Kept| k.of == rel && k.bytes == slen && m.dir.join(&k.path).is_file();
        if self.kept.iter().any(|k| held(self, k)) {
            let sha = chatq_core::fsx::sha256_file(src_path)?;
            if self.kept.iter().any(|k| held(self, k) && k.sha256 == sha) {
                return Ok(Done::AlreadyKept);
            }
        }
        let slot = self.kept_slot(rel);
        let n = Mirror::put(src, &slot, mtime, 0)?;
        let sha = chatq_core::fsx::sha256_file(&slot)?;
        self.kept.push(Kept {
            path: self.rel_of(&slot),
            of: rel.to_string(),
            why: format!("shorter in {}", app_of(rel)),
            bytes: n,
            sha256: sha,
        });
        self.kept_new += 1;
        Ok(Done::KeptSource)
    }

    /// Takes `src` into the mirror as `rel` (below the mirror, `/`).
    pub fn file(&mut self, rel: &str, src_path: &Path) -> io::Result<Done> {
        let mut src = open_shared(src_path)?;
        let sm = src.metadata()?;
        let (slen, sms) = (sm.len(), modified_ms(&sm));
        let mtime = from_millis(sms);
        let mpath = self.dir.join(rel);
        let Some(mm) = fs::metadata(&mpath).ok().filter(fs::Metadata::is_file) else {
            return Ok(Done::Copied(Mirror::put(&mut src, &mpath, mtime, 0)?));
        };
        let (mlen, mms) = (mm.len(), modified_ms(&mm));
        if slen < mlen {
            return self.keep_shorter(rel, &mut src, src_path, slen, mtime);
        }
        let same_time = (sms - mms).abs() <= TOLERANCE_MS;
        if slen == mlen && same_time {
            return Ok(Done::Skipped);
        }
        let mut mirror = open_shared(&mpath)?;
        let prefix = same_prefix(&mut mirror, mlen, &mut src, slen)?;
        if slen > mlen && prefix {
            drop(mirror);
            // never over a longer copy, even when the source shrinks meanwhile
            return Ok(Done::Copied(Mirror::put(&mut src, &mpath, mtime, mlen)?));
        }
        if slen == mlen && prefix && same_bytes(&mut mirror, &mut src, slen)? {
            drop(mirror);
            set_modified(&mpath, mtime)?;
            return Ok(Done::TimeSet);
        }
        drop(mirror);
        let slot = self.keep_old(rel, &mpath, mlen)?;
        match Mirror::put(&mut src, &mpath, mtime, 0) {
            Ok(n) => Ok(Done::KeptOld(n)),
            Err(e) => {
                // the old copy goes back: restore reads only the main path
                if fs::rename(&slot, &mpath).is_ok() {
                    self.kept.pop();
                    self.kept_new -= 1;
                }
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::scratch;
    use std::io::Cursor;

    fn put(dir: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, bytes).unwrap();
        p
    }

    fn at(p: &Path, ms: i64) {
        set_modified(p, from_millis(ms)).unwrap();
    }

    fn cur(b: &[u8]) -> Cursor<Vec<u8>> {
        Cursor::new(b.to_vec())
    }

    #[test]
    fn the_same_prefix_reads_the_first_and_the_last_64_kb() {
        let long: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let n = 200_000usize;
        let test = |m: &[u8], s: &[u8]| {
            same_prefix(&mut cur(m), m.len() as u64, &mut cur(s), s.len() as u64).unwrap()
        };
        // an append: both ends of the shorter one are the same
        assert!(test(&long[..n], &long));
        // equal
        assert!(test(&long, &long));
        // empty is a prefix of anything
        assert!(test(&[], &long));
        // longer than the source is never one
        assert!(!test(&long, &long[..n]));
        // a change in the first 64 KB, and in the last 64 KB of the mirror's copy
        let mut head = long.clone();
        head[10] ^= 1;
        assert!(!test(&long[..n], &head));
        let mut tail = long.clone();
        tail[n - 5] ^= 1;
        assert!(!test(&long[..n], &tail));
        // a change in the middle, past both reads, is not seen: a rewrite
        // "almost always" changes an end
        let mut mid = long.clone();
        mid[100_000] ^= 1;
        assert!(test(&long[..n], &mid));
        // a small file is read whole
        assert!(!test(b"abc", b"abd"));
        assert!(test(b"abc", b"abcd"));
    }

    #[test]
    fn same_bytes_sees_a_change_anywhere() {
        let a: Vec<u8> = (0..200_000u32).map(|i| (i % 7) as u8).collect();
        let mut b = a.clone();
        assert!(same_bytes(&mut cur(&a), &mut cur(&b), a.len() as u64).unwrap());
        b[150_000] ^= 1;
        assert!(!same_bytes(&mut cur(&a), &mut cur(&b), a.len() as u64).unwrap());
    }

    #[test]
    fn a_kept_slot_never_replaces_a_file() {
        let d = scratch("mirror", "slots");
        let m = Mirror::new(&d, "2026-12-11", Vec::new());
        let one = m.kept_slot("claude/projects/k/a.jsonl");
        assert_eq!(m.rel_of(&one), ".kept/2026-12-11/claude/projects/k/a.jsonl");
        put(&d, ".kept/2026-12-11/claude/projects/k/a.jsonl", b"1");
        let two = m.kept_slot("claude/projects/k/a.jsonl");
        assert_eq!(
            m.rel_of(&two),
            ".kept/2026-12-11/claude/projects/k/a.2.jsonl"
        );
        put(&d, ".kept/2026-12-11/claude/projects/k/a.2.jsonl", b"2");
        assert_eq!(
            m.rel_of(&m.kept_slot("claude/projects/k/a.jsonl")),
            ".kept/2026-12-11/claude/projects/k/a.3.jsonl"
        );
    }

    #[test]
    fn the_manifest_round_trips_and_a_newer_one_is_left_alone() {
        let d = scratch("mirror", "manifest");
        assert_eq!(Manifest::read(&d).unwrap(), Manifest::default());
        let m = Manifest {
            last_pass: "2026-12-11T11:00:00Z".into(),
            machine: "PC".into(),
            home: r"C:\Users\u".into(),
            chats: vec![Chat {
                provider: "claude".into(),
                id: "1d4d".into(),
                key: Some("c---Workspace-app".into()),
                cwd: Some(r"c:\_Workspace\app".into()),
                title: Some("t".into()),
                bytes: 5,
                modified: "2026-12-11T10:00:00Z".into(),
                gone: None,
                file: "claude/projects/c---Workspace-app/1d4d.jsonl".into(),
            }],
            kept: vec![Kept {
                path: ".kept/2026-12-11/x".into(),
                of: "x".into(),
                why: "shorter in Claude".into(),
                bytes: 4,
                sha256: "ab".into(),
            }],
        };
        m.save(&d).unwrap();
        assert_eq!(Manifest::read(&d).unwrap(), m);
        // a torn file is set aside and read as empty
        fs::write(Manifest::path(&d), "{\"format\":").unwrap();
        assert_eq!(Manifest::read(&d).unwrap(), Manifest::default());
        assert!(d.join("backup.json.bad").is_file());
        // a newer format is Err, and untouched
        fs::write(Manifest::path(&d), r#"{"format":2,"chats":[]}"#).unwrap();
        assert!(Manifest::read(&d).unwrap_err().contains("newer"));
        assert_eq!(
            fs::read_to_string(Manifest::path(&d)).unwrap(),
            r#"{"format":2,"chats":[]}"#
        );
    }

    #[test]
    fn a_manifest_that_cannot_be_read_is_err_and_not_read_as_empty() {
        // a folder where the file should be: fs::read fails, and it is not
        // "no manifest yet"
        let d = scratch("mirror", "unreadable");
        fs::create_dir_all(Manifest::path(&d)).unwrap();
        let e = Manifest::read(&d).unwrap_err();
        assert!(e.contains("could not be read"), "{e}");
        assert!(Manifest::path(&d).is_dir());
        assert!(!d.join("backup.json.bad").exists());
    }

    #[test]
    fn a_copy_that_comes_out_shorter_than_the_mirrors_never_replaces_it() {
        // the source shrank between the size test and the copy
        let d = scratch("mirror", "shrunk");
        let mut src = File::open(put(&d, "src/a.jsonl", b"abc")).unwrap();
        let mp = put(&d.join("m"), "claude/a.jsonl", b"abcde");
        let e = Mirror::put(&mut src, &mp, from_millis(1_700_000_000_000), 5).unwrap_err();
        assert!(e.to_string().contains("shorter"));
        assert_eq!(fs::read(&mp).unwrap(), b"abcde");
        assert!(!part_of(&mp).exists());
    }

    #[test]
    fn a_failed_copy_after_the_old_one_is_kept_puts_the_old_one_back() {
        let d = scratch("mirror", "putback");
        let src = put(&d, "src/a.jsonl", b"BBBB");
        at(&src, 1_600_000_000_000);
        let mut m = Mirror::new(&d.join("m"), "2026-12-11", Vec::new());
        let mp = put(&d.join("m"), "claude/a.jsonl", b"AAAA");
        at(&mp, 1_700_000_000_000);
        // a folder where the .part goes: the new copy cannot be written
        fs::create_dir_all(part_of(&mp)).unwrap();
        assert!(m.file("claude/a.jsonl", &src).is_err());
        assert_eq!(fs::read(&mp).unwrap(), b"AAAA");
        assert!(m.kept.is_empty());
        assert_eq!(m.kept_new, 0);
        assert!(!d.join("m/.kept/2026-12-11/claude/a.jsonl").exists());
    }

    #[test]
    fn a_missing_mirror_file_is_copied_with_the_sources_time() {
        let d = scratch("mirror", "new");
        let src = put(&d, "src/a.jsonl", b"hello");
        at(&src, 1_700_000_000_500);
        let mut m = Mirror::new(&d.join("m"), "2026-12-11", Vec::new());
        assert_eq!(m.file("claude/a.jsonl", &src).unwrap(), Done::Copied(5));
        let c = d.join("m/claude/a.jsonl");
        assert_eq!(fs::read(&c).unwrap(), b"hello");
        assert_eq!(modified_ms(&fs::metadata(&c).unwrap()), 1_700_000_000_500);
        assert!(!part_of(&c).exists());
    }

    #[test]
    fn an_old_time_apart_with_the_same_size_and_other_bytes_keeps_the_old_one() {
        // the source's time before the mirror's: not only "newer" is a rewrite
        let d = scratch("mirror", "older");
        let src = put(&d, "src/a.jsonl", b"AAAA");
        at(&src, 1_600_000_000_000);
        let mut m = Mirror::new(&d.join("m"), "2026-12-11", Vec::new());
        let mp = put(&d.join("m"), "claude/a.jsonl", b"BBBB");
        at(&mp, 1_700_000_000_000);
        assert_eq!(m.file("claude/a.jsonl", &src).unwrap(), Done::KeptOld(4));
        assert_eq!(fs::read(&mp).unwrap(), b"AAAA");
        assert_eq!(
            fs::read(d.join("m/.kept/2026-12-11/claude/a.jsonl")).unwrap(),
            b"BBBB"
        );
    }
}
