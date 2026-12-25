// The setup zip's writer and reader (docs/maintenance-spec.md 5.1.3). Not
// [packzip](../packzip.rs): a pack is 23 fixed names, a setup is any tree.
//
// Writer: streaming (one 64 KB buffer, never a file in memory), Deflate
// through flate2, CRC through crc32fast, names UTF-8 with the
// language-encoding flag, ZIP64 records when an entry or the archive passes
// 4 GiB - 1 or the entries pass 65,535. Each entry's modified time goes in
// as its DOS time (local, 2 s steps, what Python's `zipfile` writes) and as
// the extended-timestamp extra field 0x5455 (UTC, 1 s). It writes
// `<zip>.part` and renames it when the central directory is down, so a zip
// that exists is a complete one. Sizes and the CRC are not known when an
// entry starts, so the local header is written with zeros and patched once
// the data is down (the file is seekable); no data descriptors.
//
// Reader: the central directory first, every local header checked against
// it at the time an entry is read. The zip is refused whole, before any of
// it reaches a disk, for an unsafe name (chatq_core::zipname), a name outside
// the one top folder, two names Windows would take for one, too many
// entries, a big central directory, a declared size far past the compressed
// one, or sizes that will not fit the free space it was told; while an entry
// is read it is cut at its declared size and its CRC checked.

use std::collections::HashSet;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use chatq_core::zipname;
use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike};
use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;

use crate::packzip::clean;

const LOCAL: &[u8; 4] = b"PK\x03\x04";
const CENTRAL: &[u8; 4] = b"PK\x01\x02";
const END: &[u8; 4] = b"PK\x05\x06";
const END64: &[u8; 4] = b"PK\x06\x06";
const LOCATOR64: &[u8; 4] = b"PK\x06\x07";

const U16_MAX: u64 = 0xFFFF;
const U32_MAX: u64 = 0xFFFF_FFFF;

/// General-purpose flag bits: the entry is encrypted; its name is UTF-8.
const ENCRYPTED: u16 = 0x0001;
const UTF8: u16 = 0x0800;

const STORED: u16 = 0;
const DEFLATED: u16 = 8;

/// 1980-01-01 00:00, the DOS time of an entry that has no time of its own.
const DOS_EPOCH: (u16, u16) = (0x0021, 0);

const BUF: usize = 64 * 1024;

/// What the reader holds a zip to (spec 5.1.3).
#[derive(Clone, Debug)]
pub struct Limits {
    pub entries: u64,
    /// the central directory's bytes
    pub dir_bytes: u64,
    /// declared size over compressed size, at most
    pub ratio: u64,
    /// the free space of the target drive, if the caller knows it
    pub free: Option<u64>,
}

impl Limits {
    pub fn new(free: Option<u64>) -> Limits {
        Limits {
            entries: 1_000_000,
            dir_bytes: 256 * 1024 * 1024,
            ratio: 1_000,
            free,
        }
    }
}

/// Why a zip was not written or read. `Refused` is the text for the
/// window, built from the zip's own words only through [clean].
#[derive(Debug)]
pub enum Error {
    Refused(String),
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Refused(t) => f.write_str(t),
            Error::Io(e) => e.fmt(f),
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error::Io(e)
    }
}

fn refused<T>(text: impl Into<String>) -> Result<T, Error> {
    Err(Error::Refused(text.into()))
}

fn damaged<T>(what: &str) -> Result<T, Error> {
    refused(format!("The .zip is damaged: {what}."))
}

// ---- times ---------------------------------------------------------------

/// `unix` seconds as a DOS date and time in local time, 2 s steps, clamped
/// to 1980..=2107.
pub fn dos_from_unix(unix: i64) -> (u16, u16) {
    let Some(t) = Local.timestamp_opt(unix, 0).single() else {
        return DOS_EPOCH;
    };
    if t.year() < 1980 {
        return DOS_EPOCH;
    }
    if t.year() > 2107 {
        return (127 << 9 | 12 << 5 | 31, 23 << 11 | 59 << 5 | 29);
    }
    let date = ((t.year() - 1980) as u16) << 9 | (t.month() as u16) << 5 | t.day() as u16;
    let time = (t.hour() as u16) << 11 | (t.minute() as u16) << 5 | (t.second() / 2) as u16;
    (date, time)
}

/// A DOS date and time read as local time, as Unix seconds; None for one
/// that is no moment (month 0, hour 31).
pub fn unix_from_dos(date: u16, time: u16) -> Option<i64> {
    let day = NaiveDate::from_ymd_opt(
        1980 + i32::from(date >> 9),
        u32::from((date >> 5) & 15),
        u32::from(date & 31),
    )?;
    let naive = day.and_hms_opt(
        u32::from(time >> 11),
        u32::from((time >> 5) & 63),
        u32::from(time & 31) * 2,
    )?;
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|t| t.timestamp())
}

// ---- writer --------------------------------------------------------------

/// One entry as the central directory says it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Rec {
    name: String,
    method: u16,
    /// DOS date, DOS time
    dos: (u16, u16),
    /// the 0x5455 field's UTC seconds, when the entry has a time
    ext: Option<u32>,
    crc: u32,
    csize: u64,
    size: u64,
    offset: u64,
    /// the local header carries a ZIP64 extra field
    local64: bool,
}

impl Rec {
    /// Whether the central record needs a ZIP64 field for each of
    /// size, csize, offset.
    fn big(&self) -> [bool; 3] {
        [
            self.size >= U32_MAX,
            self.csize >= U32_MAX,
            self.offset >= U32_MAX,
        ]
    }

    fn needs64(&self) -> bool {
        self.local64 || self.big().contains(&true)
    }
}

fn p16(v: &mut Vec<u8>, n: u16) {
    v.extend_from_slice(&n.to_le_bytes());
}
fn p32(v: &mut Vec<u8>, n: u32) {
    v.extend_from_slice(&n.to_le_bytes());
}
fn p64(v: &mut Vec<u8>, n: u64) {
    v.extend_from_slice(&n.to_le_bytes());
}

/// The 0x5455 field's body for an entry with a time: flags 1, then mtime.
fn ext_time(v: &mut Vec<u8>, t: u32) {
    p16(v, 0x5455);
    p16(v, 5);
    v.push(1);
    p32(v, t);
}

/// The local header, crc and sizes zero (patched when the data is down), with
/// a ZIP64 extra field first when `local64`.
fn local_header(r: &Rec) -> Vec<u8> {
    let mut extra = Vec::new();
    if r.local64 {
        p16(&mut extra, 0x0001);
        p16(&mut extra, 16);
        p64(&mut extra, 0);
        p64(&mut extra, 0);
    }
    if let Some(t) = r.ext {
        ext_time(&mut extra, t);
    }
    let mut h = Vec::with_capacity(30 + r.name.len() + extra.len());
    h.extend_from_slice(LOCAL);
    p16(&mut h, if r.local64 { 45 } else { 20 });
    p16(&mut h, UTF8);
    p16(&mut h, r.method);
    p16(&mut h, r.dos.1);
    p16(&mut h, r.dos.0);
    p32(&mut h, 0); // crc, patched
    let marker = if r.local64 { U32_MAX as u32 } else { 0 };
    p32(&mut h, marker);
    p32(&mut h, marker);
    p16(&mut h, r.name.len() as u16);
    p16(&mut h, extra.len() as u16);
    h.extend_from_slice(r.name.as_bytes());
    h.extend_from_slice(&extra);
    h
}

/// The record of the central directory.
fn central_record(r: &Rec) -> Vec<u8> {
    let big = r.big();
    let mut extra = Vec::new();
    if big.contains(&true) {
        let mut body = Vec::new();
        for (b, v) in big.iter().zip([r.size, r.csize, r.offset]) {
            if *b {
                p64(&mut body, v);
            }
        }
        p16(&mut extra, 0x0001);
        p16(&mut extra, body.len() as u16);
        extra.extend_from_slice(&body);
    }
    if let Some(t) = r.ext {
        ext_time(&mut extra, t);
    }
    let field = |b: bool, v: u64| if b { U32_MAX as u32 } else { v as u32 };
    let mut c = Vec::with_capacity(46 + r.name.len() + extra.len());
    c.extend_from_slice(CENTRAL);
    p16(&mut c, if r.needs64() { 45 } else { 20 }); // made by
    p16(&mut c, if r.needs64() { 45 } else { 20 }); // needed
    p16(&mut c, UTF8);
    p16(&mut c, r.method);
    p16(&mut c, r.dos.1);
    p16(&mut c, r.dos.0);
    p32(&mut c, r.crc);
    p32(&mut c, field(big[1], r.csize));
    p32(&mut c, field(big[0], r.size));
    p16(&mut c, r.name.len() as u16);
    p16(&mut c, extra.len() as u16);
    p16(&mut c, 0); // comment
    p16(&mut c, 0); // disk
    p16(&mut c, 0); // internal attributes
    p32(&mut c, 0); // external attributes
    p32(&mut c, field(big[2], r.offset));
    c.extend_from_slice(r.name.as_bytes());
    c.extend_from_slice(&extra);
    c
}

/// The end of the archive: the ZIP64 record and locator when the entry count
/// or the central directory needs them, then the end record.
fn end_records(total: u64, cd_off: u64, cd_len: u64) -> Vec<u8> {
    let mut e = Vec::new();
    let zip64 = total >= U16_MAX || cd_off >= U32_MAX || cd_len >= U32_MAX;
    if zip64 {
        e.extend_from_slice(END64);
        p64(&mut e, 44);
        p16(&mut e, 45);
        p16(&mut e, 45);
        p32(&mut e, 0);
        p32(&mut e, 0);
        p64(&mut e, total);
        p64(&mut e, total);
        p64(&mut e, cd_len);
        p64(&mut e, cd_off);
        e.extend_from_slice(LOCATOR64);
        p32(&mut e, 0);
        p64(&mut e, cd_off + cd_len);
        p32(&mut e, 1);
    }
    e.extend_from_slice(END);
    p16(&mut e, 0);
    p16(&mut e, 0);
    let n = if zip64 { U16_MAX as u16 } else { total as u16 };
    p16(&mut e, n);
    p16(&mut e, n);
    p32(&mut e, if zip64 { U32_MAX as u32 } else { cd_len as u32 });
    p32(&mut e, if zip64 { U32_MAX as u32 } else { cd_off as u32 });
    p16(&mut e, 0);
    e
}

/// Counts what goes through to the file: an entry's compressed size.
struct Counter<'a, W: Write> {
    w: &'a mut W,
    n: u64,
}

impl<W: Write> Write for Counter<'_, W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = self.w.write(b)?;
        self.n += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.w.flush()
    }
}

/// What a finished zip is: its size, its entries, its SHA-256.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    pub bytes: u64,
    pub entries: u64,
    pub sha256: String,
}

pub struct Writer {
    dest: PathBuf,
    part: PathBuf,
    out: Option<BufWriter<File>>,
    at: u64,
    recs: Vec<Rec>,
    /// an [Writer::add] failed part-way: the file's position and `at` are
    /// out of step, so nothing more is added and [Writer::finish] fails
    failed: bool,
}

impl Writer {
    /// Starts `<dest>.part` (emptied if it is there from an earlier run).
    pub fn create(dest: &Path) -> io::Result<Writer> {
        let mut part = dest.as_os_str().to_owned();
        part.push(".part");
        let part = PathBuf::from(part);
        let f = File::create(&part)?;
        Ok(Writer {
            dest: dest.to_path_buf(),
            part,
            out: Some(BufWriter::with_capacity(BUF, f)),
            at: 0,
            recs: Vec::new(),
            failed: false,
        })
    }

    /// The `.part` file the zip is being written to.
    #[cfg(test)]
    pub fn part(&self) -> &Path {
        &self.part
    }

    /// Adds `name` (forward slashes, no leading slash) from `src`. `hint` is
    /// the size the source is expected to have, so that an entry that will
    /// pass 4 GiB - 1 gets its ZIP64 field before its data; a source that
    /// grows past that without the hint is an error. `unix` is the modified
    /// time, UTC seconds. Returns the entry's size. An error after the
    /// name was accepted (a read or write failed, a file grew past 4 GiB)
    /// leaves the zip unusable: every later add and the finish fail, and
    /// dropping the writer removes `.part`.
    pub fn add(
        &mut self,
        name: &str,
        src: &mut dyn Read,
        hint: u64,
        unix: Option<i64>,
    ) -> io::Result<u64> {
        let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidInput, m.to_string());
        if name.is_empty() || name.len() > U16_MAX as usize {
            return Err(bad("a zip entry's name is empty or too long"));
        }
        if self.failed {
            return Err(bad("an earlier entry failed; the zip cannot go on"));
        }
        let r = self.write_entry(name, src, hint, unix);
        self.failed = r.is_err() && self.out.is_some();
        r
    }

    fn write_entry(
        &mut self,
        name: &str,
        src: &mut dyn Read,
        hint: u64,
        unix: Option<i64>,
    ) -> io::Result<u64> {
        let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidInput, m.to_string());
        let out = self
            .out
            .as_mut()
            .ok_or_else(|| bad("the zip is already finished"))?;
        let mut rec = Rec {
            name: name.to_string(),
            method: DEFLATED,
            dos: unix.map(dos_from_unix).unwrap_or(DOS_EPOCH),
            ext: unix.and_then(|t| u32::try_from(t).ok()),
            crc: 0,
            csize: 0,
            size: 0,
            offset: self.at,
            local64: hint >= U32_MAX,
        };
        let head = local_header(&rec);
        out.write_all(&head)?;
        let data_at = rec.offset + head.len() as u64;

        let mut counter = Counter { w: &mut *out, n: 0 };
        let mut enc = DeflateEncoder::new(&mut counter, Compression::default());
        let mut crc = crc32fast::Hasher::new();
        let mut buf = vec![0u8; BUF];
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            crc.update(&buf[..n]);
            enc.write_all(&buf[..n])?;
            rec.size += n as u64;
        }
        enc.finish()?;
        rec.csize = counter.n;
        rec.crc = crc.finalize();
        if !rec.local64 && (rec.size >= U32_MAX || rec.csize >= U32_MAX) {
            return Err(bad(
                "a file grew past 4 GiB while it was being copied; try again",
            ));
        }

        // patch the header: crc, then the sizes (or the ZIP64 field's)
        let end = data_at + rec.csize;
        out.seek(SeekFrom::Start(rec.offset + 14))?;
        out.write_all(&rec.crc.to_le_bytes())?;
        if rec.local64 {
            out.seek(SeekFrom::Start(rec.offset + 30 + rec.name.len() as u64 + 4))?;
            out.write_all(&rec.size.to_le_bytes())?;
            out.write_all(&rec.csize.to_le_bytes())?;
        } else {
            out.write_all(&(rec.csize as u32).to_le_bytes())?;
            out.write_all(&(rec.size as u32).to_le_bytes())?;
        }
        out.seek(SeekFrom::Start(end))?;

        self.at = end;
        let size = rec.size;
        self.recs.push(rec);
        Ok(size)
    }

    /// [Writer::add] of bytes in memory.
    pub fn add_bytes(&mut self, name: &str, bytes: &[u8], unix: Option<i64>) -> io::Result<u64> {
        self.add(name, &mut &bytes[..], bytes.len() as u64, unix)
    }

    /// Writes the central directory and the end, renames `.part` to the zip
    /// and reads its SHA-256. On an error `.part` is removed.
    pub fn finish(mut self) -> io::Result<Done> {
        let r = self.close();
        if r.is_err() {
            let _ = fs::remove_file(&self.part);
        }
        r
    }

    fn close(&mut self) -> io::Result<Done> {
        if self.failed {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "an entry failed; the zip is not complete",
            ));
        }
        let mut out = self
            .out
            .take()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "already finished"))?;
        let cd_off = self.at;
        let mut cd_len = 0u64;
        for r in &self.recs {
            let c = central_record(r);
            cd_len += c.len() as u64;
            out.write_all(&c)?;
        }
        out.write_all(&end_records(self.recs.len() as u64, cd_off, cd_len))?;
        out.flush()?;
        out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        fs::rename(&self.part, &self.dest)?;
        Ok(Done {
            bytes: fs::metadata(&self.dest)?.len(),
            entries: self.recs.len() as u64,
            sha256: chatq_core::fsx::sha256_file(&self.dest)?,
        })
    }
}

impl Drop for Writer {
    /// A zip not finished leaves nothing behind.
    fn drop(&mut self) {
        if self.out.take().is_some() {
            let _ = fs::remove_file(&self.part);
        }
    }
}

// ---- reader --------------------------------------------------------------

/// An entry of the central directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// as stored: forward slashes, a folder entry ends in `/`
    pub name: String,
    pub dir: bool,
    pub size: u64,
    pub csize: u64,
    pub crc: u32,
    method: u16,
    /// where its local header is
    offset: u64,
    /// modified time, UTC seconds: the 0x5455 field's when there is one, else
    /// the DOS time as local time
    pub unix: Option<i64>,
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn le64(b: &[u8], at: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(a)
}

/// The entry's time: 0x5455's, else the DOS fields' as local time.
fn entry_time(extra: &[u8], date: u16, time: u16) -> Option<i64> {
    let mut at = 0;
    while at + 4 <= extra.len() {
        let (id, len) = (le16(extra, at), usize::from(le16(extra, at + 2)));
        let body = extra.get(at + 4..at + 4 + len)?;
        if id == 0x5455 && len >= 5 && body[0] & 1 == 1 {
            return Some(i64::from(le32(body, 1)));
        }
        at += 4 + len;
    }
    unix_from_dos(date, time)
}

/// The ZIP64 field of an entry's extra: (size, csize, offset), each only
/// where the 32-bit field said it is here.
fn zip64_of(extra: &[u8], need: [bool; 3]) -> Result<[Option<u64>; 3], Error> {
    let mut got = [None, None, None];
    if !need.contains(&true) {
        return Ok(got);
    }
    let mut at = 0;
    while at + 4 <= extra.len() {
        let (id, len) = (le16(extra, at), usize::from(le16(extra, at + 2)));
        let Some(body) = extra.get(at + 4..at + 4 + len) else {
            return damaged("an entry's extra field is cut short");
        };
        if id == 0x0001 {
            let mut p = 0;
            for (i, n) in need.iter().enumerate() {
                if *n {
                    if p + 8 > body.len() {
                        return damaged("an entry's ZIP64 field is too short");
                    }
                    got[i] = Some(le64(body, p));
                    p += 8;
                }
            }
            return Ok(got);
        }
        at += 4 + len;
    }
    damaged("an entry says its size is in a ZIP64 field it does not have")
}

/// The central directory's `total` records, checked one by one as bytes;
/// names are checked after, as a whole.
fn parse_central(cd: &[u8], total: u64, limits: &Limits) -> Result<Vec<Entry>, Error> {
    let mut out = Vec::with_capacity(total.min(65_536) as usize);
    let mut at = 0usize;
    for _ in 0..total {
        if cd.len() - at < 46 || cd[at..at + 4] != *CENTRAL {
            return damaged("its list of entries does not read");
        }
        let flags = le16(cd, at + 8);
        let (nlen, xlen, clen) = (
            usize::from(le16(cd, at + 28)),
            usize::from(le16(cd, at + 30)),
            usize::from(le16(cd, at + 32)),
        );
        let end = at + 46 + nlen + xlen + clen;
        if end > cd.len() {
            return damaged("its list of entries does not read");
        }
        if le16(cd, at + 34) != 0 {
            return refused("The .zip is one part of a split archive; a setup is one file.");
        }
        let name_bytes = &cd[at + 46..at + 46 + nlen];
        let extra = &cd[at + 46 + nlen..at + 46 + nlen + xlen];
        let name = String::from_utf8(name_bytes.to_vec()).or_else(|_| {
            refused("The .zip has an entry whose name is not UTF-8; a setup's names always are.")
        })?;
        let shown = clean(&name, 80);
        if flags & ENCRYPTED != 0 {
            return refused(format!("The .zip's entry \"{shown}\" is encrypted."));
        }
        let method = le16(cd, at + 10);
        if method != STORED && method != DEFLATED {
            return refused(format!(
                "The .zip's entry \"{shown}\" is packed a way only Stored and Deflate are read."
            ));
        }
        let (mut csize, mut size, mut offset) = (
            u64::from(le32(cd, at + 20)),
            u64::from(le32(cd, at + 24)),
            u64::from(le32(cd, at + 42)),
        );
        let wide = zip64_of(
            extra,
            [size == U32_MAX, csize == U32_MAX, offset == U32_MAX],
        )?;
        if let Some(v) = wide[0] {
            size = v;
        }
        if let Some(v) = wide[1] {
            csize = v;
        }
        if let Some(v) = wide[2] {
            offset = v;
        }
        let dir = name.ends_with('/');
        if dir && (size != 0 || csize != 0) {
            return damaged(&format!("the folder entry \"{shown}\" holds data"));
        }
        if method == STORED && csize != size {
            return damaged(&format!("\"{shown}\" is stored with two sizes"));
        }
        if size > csize.saturating_mul(limits.ratio) {
            return refused(format!(
                "The .zip's entry \"{shown}\" declares {size} bytes from {csize}: more than {} to 1, which a real file does not do.",
                limits.ratio
            ));
        }
        out.push(Entry {
            dir,
            size,
            csize,
            crc: le32(cd, at + 16),
            method,
            offset,
            unix: entry_time(extra, le16(cd, at + 14), le16(cd, at + 12)),
            name,
        });
        at = end;
    }
    if at != cd.len() {
        return damaged("its list of entries has bytes after the last one");
    }
    Ok(out)
}

/// The names, as a set: each safe, all in one top folder, none twice (nor
/// twice with its case folded), no file that is also a folder. Returns the
/// top folder.
fn check_names(entries: &[Entry]) -> Result<String, Error> {
    let mut top: Option<&str> = None;
    let mut seen = HashSet::new();
    for e in entries {
        let shown = clean(&e.name, 80);
        if let Err(f) = zipname::check(&e.name) {
            return refused(format!(
                "The .zip has an entry named \"{shown}\" that {}.",
                f.words()
            ));
        }
        let body = e.name.strip_suffix('/').unwrap_or(&e.name);
        let first = body.split('/').next().unwrap_or("");
        if top.is_some_and(|t| t != first) || (!e.dir && !body.contains('/')) {
            return refused(format!(
                "The .zip's entry \"{shown}\" lies outside its one top folder; a setup is a single folder."
            ));
        }
        top.get_or_insert(first);
        if !seen.insert(body.to_lowercase()) {
            return refused(format!(
                "The .zip has two entries Windows would write as one file: \"{shown}\" (names that differ only in case are one name)."
            ));
        }
    }
    // a file that is also a folder on the way to another entry (`T/a` with
    // `T/a/b`): refused here, not when the import's write fails
    let folders: HashSet<String> = entries
        .iter()
        .flat_map(|e| {
            let body = e.name.strip_suffix('/').unwrap_or(&e.name).to_lowercase();
            body.match_indices('/')
                .map(|(i, _)| body[..i].to_string())
                .collect::<Vec<_>>()
        })
        .collect();
    for e in entries.iter().filter(|e| !e.dir) {
        if folders.contains(&e.name.to_lowercase()) {
            return refused(format!(
                "The .zip's entry \"{}\" is both a file and a folder.",
                clean(&e.name, 80)
            ));
        }
    }
    Ok(top.unwrap_or("").to_string())
}

pub struct Reader {
    file: File,
    len: u64,
    entries: Vec<Entry>,
    top: String,
}

impl Reader {
    /// Opens `path` and reads its central directory, every check of spec
    /// 5.1.3 that needs no entry's data.
    pub fn open(path: &Path, limits: &Limits) -> Result<Reader, Error> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let not_zip = || Error::Refused("That file is not a .zip.".into());
        if len < 22 {
            return Err(not_zip());
        }
        // the end record is 22 bytes and a comment of up to 65,535; a ZIP64
        // locator sits 20 bytes before it
        let tail_len = len.min(22 + U16_MAX + 20);
        file.seek(SeekFrom::Start(len - tail_len))?;
        let mut tail = vec![0; tail_len as usize];
        file.read_exact(&mut tail)?;
        let i = (0..=tail.len() - 22)
            .rev()
            .find(|&i| {
                tail[i..i + 4] == *END && i + 22 + usize::from(le16(&tail, i + 20)) == tail.len()
            })
            .ok_or_else(not_zip)?;
        let p = len - tail_len + i as u64;
        let e = &tail[i..];
        let (disk, cd_disk, on_disk, total16) = (le16(e, 4), le16(e, 6), le16(e, 8), le16(e, 10));
        if disk != 0 || cd_disk != 0 || on_disk != total16 {
            return refused("The .zip is one part of a split archive; a setup is one file.");
        }
        let (mut total, mut cd_size, mut cd_off) = (
            u64::from(total16),
            u64::from(le32(e, 12)),
            u64::from(le32(e, 16)),
        );
        let mut cd_end = p;
        if i >= 20 && tail[i - 20..i - 16] == *LOCATOR64 {
            let at = le64(&tail, i - 20 + 8);
            if le32(&tail, i - 20 + 4) != 0
                || le32(&tail, i - 20 + 16) > 1
                || at.checked_add(56).is_none_or(|end| end > p)
            {
                return damaged("its ZIP64 end record is out of place");
            }
            let mut z = [0u8; 56];
            file.seek(SeekFrom::Start(at))?;
            file.read_exact(&mut z)?;
            if z[..4] != *END64
                || le32(&z, 16) != 0
                || le32(&z, 20) != 0
                || le64(&z, 24) != le64(&z, 32)
            {
                return damaged("its ZIP64 end record does not read");
            }
            (total, cd_size, cd_off, cd_end) = (le64(&z, 32), le64(&z, 40), le64(&z, 48), at);
        }
        if total > limits.entries {
            return refused(format!(
                "The .zip holds more than {} entries; a setup is far smaller.",
                limits.entries
            ));
        }
        if cd_size > limits.dir_bytes {
            return refused(format!(
                "The .zip's list of entries is over {} MB; a setup is far smaller.",
                limits.dir_bytes / (1024 * 1024)
            ));
        }
        if cd_off.checked_add(cd_size) != Some(cd_end) {
            return damaged("its list of entries is not where the end says");
        }
        let mut cd = vec![0; cd_size as usize];
        file.seek(SeekFrom::Start(cd_off))?;
        file.read_exact(&mut cd)?;
        let entries = parse_central(&cd, total, limits)?;
        let top = check_names(&entries)?;
        if let Some(free) = limits.free {
            let need = entries.iter().fold(0u64, |a, e| a.saturating_add(e.size));
            if need > free {
                return refused(format!(
                    "The .zip's files add up to {need} bytes and the target drive has {free} free."
                ));
            }
        }
        Ok(Reader {
            file,
            len,
            entries,
            top,
        })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The one folder every entry is in, the zip's own file name when an
    /// export made it; empty for a zip with no entries.
    pub fn top(&self) -> &str {
        &self.top
    }

    /// Entry `i` into `out`: its local header checked against the central
    /// record (name, encryption flag, method and bounds; the CRC and sizes
    /// are the central record's), then the data inflated and cut at the declared size, and the
    /// CRC held to the one declared. `out` may hold part of a bad entry when
    /// this returns `Refused`: the caller writes to a staging file.
    pub fn read_to(&mut self, i: usize, out: &mut dyn Write) -> Result<(), Error> {
        let e = self.entries[i].clone();
        let shown = clean(&e.name, 80);
        let mut h = [0u8; 30];
        self.file.seek(SeekFrom::Start(e.offset))?;
        if self.file.read_exact(&mut h).is_err() || h[..4] != *LOCAL {
            return damaged(&format!("\"{shown}\" has no local header where it should"));
        }
        let (nlen, xlen) = (usize::from(le16(&h, 26)), usize::from(le16(&h, 28)));
        let mut name = vec![0u8; nlen];
        if self.file.read_exact(&mut name).is_err() || name != e.name.as_bytes() {
            return damaged(&format!("\"{shown}\" has another name in its local header"));
        }
        if le16(&h, 6) & ENCRYPTED != 0 {
            return refused(format!("The .zip's entry \"{shown}\" is encrypted."));
        }
        // The central directory rules: the CRC and sizes are its (a local
        // header may hold zeros behind a data descriptor), so only the
        // method, which decides how the data is read, is held to it.
        if le16(&h, 8) != e.method {
            return damaged(&format!(
                "\"{shown}\" has another method in its local header"
            ));
        }
        let data_at = e.offset + 30 + nlen as u64 + xlen as u64;
        if data_at
            .checked_add(e.csize)
            .is_none_or(|end| end > self.len)
        {
            return damaged(&format!("\"{shown}\" runs past the end of the file"));
        }
        self.file.seek(SeekFrom::Start(data_at))?;
        let packed = (&mut self.file).take(e.csize);
        let plain: Box<dyn Read + '_> = if e.method == STORED {
            Box::new(packed)
        } else {
            Box::new(DeflateDecoder::new(packed))
        };
        // one byte past the declared size, to see that there is more
        let mut src = plain.take(e.size + 1);
        let mut buf = vec![0u8; BUF];
        let mut crc = crc32fast::Hasher::new();
        let mut n_all = 0u64;
        loop {
            let n = match src.read(&mut buf) {
                Ok(n) => n,
                Err(_) if e.method == DEFLATED => {
                    return damaged(&format!("\"{shown}\" does not inflate"));
                }
                Err(err) => return Err(err.into()),
            };
            if n == 0 {
                break;
            }
            n_all += n as u64;
            if n_all > e.size {
                return damaged(&format!("\"{shown}\" is bigger than its entry says"));
            }
            crc.update(&buf[..n]);
            out.write_all(&buf[..n])?;
        }
        if n_all != e.size {
            return damaged(&format!("\"{shown}\" is not the size its entry says"));
        }
        if crc.finalize() != e.crc {
            return damaged(&format!("\"{shown}\" fails its checksum"));
        }
        Ok(())
    }

    /// Entry `i` in memory, if it is at most `cap` bytes.
    pub fn read_bytes(&mut self, i: usize, cap: u64) -> Result<Vec<u8>, Error> {
        if self.entries[i].size > cap {
            return refused(format!(
                "The .zip's entry \"{}\" is over {cap} bytes.",
                clean(&self.entries[i].name, 80)
            ));
        }
        let mut v = Vec::with_capacity(self.entries[i].size as usize);
        self.read_to(i, &mut v)?;
        Ok(v)
    }

    /// Reads every entry through once, for its CRC: the import's plan does
    /// this, so a damaged zip is refused before step 3 writes anything.
    pub fn verify(&mut self) -> Result<(), Error> {
        for i in 0..self.entries.len() {
            if !self.entries[i].dir {
                self.read_to(i, &mut io::sink())?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::scratch;

    fn sandbox(name: &str) -> PathBuf {
        scratch("zip", name)
    }

    fn open(p: &Path) -> Result<Reader, Error> {
        Reader::open(p, &Limits::new(None))
    }

    fn refusal<T>(r: Result<T, Error>) -> String {
        match r {
            Err(Error::Refused(t)) => t,
            Err(e) => panic!("not a refusal: {e}"),
            Ok(_) => panic!("was not refused"),
        }
    }

    /// A zip of (name, bytes), written by [Writer].
    fn make(dir: &Path, files: &[(&str, &[u8])]) -> PathBuf {
        let p = dir.join("t.zip");
        let mut w = Writer::create(&p).unwrap();
        for (n, b) in files {
            w.add_bytes(n, b, Some(1_700_000_000)).unwrap();
        }
        w.finish().unwrap();
        p
    }

    /// The bytes of a zip whose entries are written by hand, so a test can
    /// say what a hostile zip says: (name bytes, flags, method, data as
    /// stored, crc, declared size).
    struct Hand {
        name: Vec<u8>,
        flags: u16,
        method: u16,
        data: Vec<u8>,
        crc: u32,
        size: u32,
    }

    impl Hand {
        fn stored(name: &str, data: &[u8]) -> Hand {
            Hand {
                name: name.as_bytes().to_vec(),
                flags: UTF8,
                method: STORED,
                data: data.to_vec(),
                crc: crc32fast::hash(data),
                size: data.len() as u32,
            }
        }
    }

    fn zip_of(entries: &[Hand]) -> Vec<u8> {
        let (mut out, mut cd) = (Vec::new(), Vec::new());
        for e in entries {
            let off = out.len() as u32;
            out.extend_from_slice(LOCAL);
            p16(&mut out, 20);
            p16(&mut out, e.flags);
            p16(&mut out, e.method);
            p16(&mut out, 0);
            p16(&mut out, 0x21);
            p32(&mut out, e.crc);
            p32(&mut out, e.data.len() as u32);
            p32(&mut out, e.size);
            p16(&mut out, e.name.len() as u16);
            p16(&mut out, 0);
            out.extend_from_slice(&e.name);
            out.extend_from_slice(&e.data);
            cd.extend_from_slice(CENTRAL);
            p16(&mut cd, 20);
            p16(&mut cd, 20);
            p16(&mut cd, e.flags);
            p16(&mut cd, e.method);
            p16(&mut cd, 0);
            p16(&mut cd, 0x21);
            p32(&mut cd, e.crc);
            p32(&mut cd, e.data.len() as u32);
            p32(&mut cd, e.size);
            p16(&mut cd, e.name.len() as u16);
            p16(&mut cd, 0);
            p16(&mut cd, 0);
            p16(&mut cd, 0);
            p16(&mut cd, 0);
            p32(&mut cd, 0);
            p32(&mut cd, off);
            cd.extend_from_slice(&e.name);
        }
        let off = out.len() as u64;
        let len = cd.len() as u64;
        out.extend_from_slice(&cd);
        out.extend_from_slice(&end_records(entries.len() as u64, off, len));
        out
    }

    fn write_zip(dir: &Path, bytes: &[u8]) -> PathBuf {
        let p = dir.join("h.zip");
        fs::write(&p, bytes).unwrap();
        p
    }

    fn all(r: &mut Reader, i: usize) -> Vec<u8> {
        let mut v = Vec::new();
        r.read_to(i, &mut v).unwrap();
        v
    }

    #[test]
    fn zip_round_trips_names_sizes_and_crc() {
        let d = sandbox("round");
        let big: Vec<u8> = (0..300_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let zeros = vec![0u8; 100_000];
        let p = make(
            &d,
            &[
                ("Top/Import.cmd", b"@echo off\r\n"),
                ("Top/claude/CLAUDE.md", b"hello"),
                ("Top/claude/big.bin", &big),
                ("Top/claude/zeros.bin", &zeros),
                ("Top/empty.txt", b""),
            ],
        );
        let mut r = open(&p).unwrap();
        assert_eq!(r.top(), "Top");
        let names: Vec<&str> = r.entries().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Top/Import.cmd",
                "Top/claude/CLAUDE.md",
                "Top/claude/big.bin",
                "Top/claude/zeros.bin",
                "Top/empty.txt"
            ]
        );
        let sizes: Vec<u64> = r.entries().iter().map(|e| e.size).collect();
        assert_eq!(sizes, [11, 5, 300_000, 100_000, 0]);
        assert_eq!(r.entries()[2].crc, crc32fast::hash(&big));
        assert!(r.entries()[3].csize < 1_000, "zeros pack small");
        assert_eq!(all(&mut r, 0), b"@echo off\r\n");
        assert_eq!(all(&mut r, 2), big);
        assert_eq!(all(&mut r, 3), zeros);
        assert_eq!(all(&mut r, 4), b"");
        assert_eq!(r.read_bytes(1, 100).unwrap(), b"hello");
        assert!(refusal(r.read_bytes(2, 100)).contains("over 100 bytes"));
        r.verify().unwrap();
    }

    #[test]
    fn zip_writes_zip64_past_65535_entries() {
        let d = sandbox("zip64");
        let p = d.join("many.zip");
        let mut w = Writer::create(&p).unwrap();
        for i in 0..65_540u32 {
            w.add_bytes(&format!("T/{i}"), b"x", None).unwrap();
        }
        let done = w.finish().unwrap();
        assert_eq!(done.entries, 65_540);
        let bytes = fs::read(&p).unwrap();
        // the ZIP64 end record and its locator are there, and the 16-bit
        // count says "see ZIP64"
        let i = bytes.len() - 22;
        assert_eq!(&bytes[i..i + 4], END);
        assert_eq!(le16(&bytes, i + 10), 0xFFFF);
        assert_eq!(&bytes[i - 20..i - 16], LOCATOR64);
        let mut r = open(&p).unwrap();
        assert_eq!(r.entries().len(), 65_540);
        assert_eq!(r.entries()[65_539].name, "T/65539");
        assert_eq!(all(&mut r, 65_539), b"x");
    }

    #[test]
    fn zip_central_records_carry_zip64_sizes_and_offset_and_read_back() {
        // an entry too big to make for a test, as the record says it
        let r = Rec {
            name: "T/huge.bin".into(),
            method: DEFLATED,
            dos: (0x5A21, 0x6000),
            ext: Some(1_700_000_000),
            crc: 0xDEAD_BEEF,
            csize: 5_000_000_000,
            size: 9_000_000_000,
            offset: 6_000_000_000,
            local64: true,
        };
        let mut cd = central_record(&r);
        let ratio = Limits::new(None);
        let got = parse_central(&cd, 1, &ratio).unwrap();
        assert_eq!(got.len(), 1);
        let e = &got[0];
        assert_eq!(
            (e.size, e.csize, e.offset, e.crc, e.unix),
            (
                9_000_000_000,
                5_000_000_000,
                6_000_000_000,
                0xDEAD_BEEF,
                Some(1_700_000_000)
            )
        );
        // a record that says its size is in a ZIP64 field it lacks is damaged
        let at = 46 + r.name.len();
        cd[at..at + 2].copy_from_slice(&0x9999u16.to_le_bytes());
        assert!(refusal(parse_central(&cd, 1, &ratio)).contains("ZIP64"));
        // only the fields that overflow are in the field
        let small = Rec {
            size: 10,
            csize: 10,
            offset: 5_000_000_000,
            local64: false,
            ..r.clone()
        };
        let cd = central_record(&small);
        assert_eq!(le16(&cd, 30), 12 + 9, "one 8-byte field, then 0x5455");
        let e = parse_central(&cd, 1, &ratio).unwrap().remove(0);
        assert_eq!((e.size, e.csize, e.offset), (10, 10, 5_000_000_000));
    }

    #[test]
    fn zip_writes_utf8_names_with_the_flag() {
        let d = sandbox("utf8");
        let p = make(&d, &[("한글/파일 이름.txt", "내용".as_bytes())]);
        let bytes = fs::read(&p).unwrap();
        // the first local header and the central record carry bit 11
        assert_eq!(&bytes[..4], LOCAL);
        assert_eq!(le16(&bytes, 6) & UTF8, UTF8);
        let c = bytes.windows(4).position(|w| w == CENTRAL).unwrap();
        assert_eq!(le16(&bytes, c + 8) & UTF8, UTF8);
        let nlen = usize::from(le16(&bytes, c + 28));
        assert_eq!(
            &bytes[c + 46..c + 46 + nlen],
            "한글/파일 이름.txt".as_bytes()
        );
        let mut r = open(&p).unwrap();
        assert_eq!(r.entries()[0].name, "한글/파일 이름.txt");
        assert_eq!(r.top(), "한글");
        assert_eq!(all(&mut r, 0), "내용".as_bytes());
    }

    #[test]
    fn zip_reader_refuses_dotdot_absolute_drive_stream_and_device_names() {
        let d = sandbox("names");
        for (name, says) in [
            ("T/../x", "steps up"),
            ("/T/x", "absolute"),
            ("C:/T/x", "drive"),
            ("T/a.txt:evil", "stream"),
            ("T/nul", "devices"),
            ("T/COM1.txt", "devices"),
            ("T/aux", "devices"),
            ("T\\x", "character"),
            ("T/a//b", "empty"),
        ] {
            let p = write_zip(&d, &zip_of(&[Hand::stored(name, b"x")]));
            let t = refusal(open(&p));
            assert!(t.contains(says), "{name}: {t}");
        }
        // a name outside the top folder: another folder, or none
        let p = write_zip(
            &d,
            &zip_of(&[Hand::stored("T/a", b"x"), Hand::stored("U/b", b"x")]),
        );
        assert!(refusal(open(&p)).contains("top folder"));
        let p = write_zip(&d, &zip_of(&[Hand::stored("loose.txt", b"x")]));
        assert!(refusal(open(&p)).contains("top folder"));
        // and the refusal shows the name cleaned (a bidi control becomes ?)
        let p = write_zip(&d, &zip_of(&[Hand::stored("T/a:\u{202e}b", b"x")]));
        assert!(refusal(open(&p)).contains("a:?b"));
    }

    #[test]
    fn zip_reader_refuses_conin_conout_trailing_dot_space_and_short_names() {
        let d = sandbox("names2");
        for (name, says) in [
            ("T/conin$", "devices"),
            ("T/CONOUT$.log", "devices"),
            ("T/a.", "ending in a dot"),
            ("T/b ", "ending in a dot or a space"),
            ("T/dir./f", "ending in a dot"),
            ("T/PROGRA~1", "8.3"),
            ("T/x~2.txt", "8.3"),
        ] {
            let p = write_zip(&d, &zip_of(&[Hand::stored(name, b"x")]));
            let t = refusal(open(&p));
            assert!(t.contains(says), "{name}: {t}");
        }
        // what looks like them but is not
        let p = write_zip(
            &d,
            &zip_of(&[
                Hand::stored("T/console.txt", b"x"),
                Hand::stored("T/a~b", b"x"),
                Hand::stored("T/disk-cleanup_scheduler_job", b"x"),
            ]),
        );
        open(&p).unwrap();
    }

    #[test]
    fn zip_reader_refuses_duplicate_and_case_folded_names() {
        let d = sandbox("dups");
        let p = write_zip(
            &d,
            &zip_of(&[Hand::stored("T/a.txt", b"1"), Hand::stored("T/a.txt", b"2")]),
        );
        assert!(refusal(open(&p)).contains("one file"));
        let p = write_zip(
            &d,
            &zip_of(&[
                Hand::stored("T/Readme.md", b"1"),
                Hand::stored("T/README.MD", b"2"),
            ]),
        );
        assert!(refusal(open(&p)).contains("differ only in case"));
        let p = write_zip(
            &d,
            &zip_of(&[
                Hand::stored("T/", b""),
                Hand::stored("T/x/", b""),
                Hand::stored("T/X/", b""),
            ]),
        );
        assert!(refusal(open(&p)).contains("one file"));
        // a file that is also a folder on the way to another entry, with or
        // without a folder entry of its own, in either order, case folded
        for names in [
            ["T/a", "T/a/b"],
            ["T/a/b", "T/a"],
            ["T/A", "T/a/b"],
            ["T/a", "T/a/b/c"],
        ] {
            let hands: Vec<Hand> = names.iter().map(|n| Hand::stored(n, b"x")).collect();
            let t = refusal(open(&write_zip(&d, &zip_of(&hands))));
            assert!(t.contains("both a file and a folder"), "{names:?}: {t}");
        }
        // a folder with files in it is not that
        let p = write_zip(
            &d,
            &zip_of(&[
                Hand::stored("T/", b""),
                Hand::stored("T/a/", b""),
                Hand::stored("T/a/b", b"x"),
                Hand::stored("T/ab", b"y"),
            ]),
        );
        open(&p).unwrap();
    }

    #[test]
    fn zip_reader_refuses_too_many_entries_and_a_bomb_ratio() {
        let d = sandbox("limits");
        // an end record that says a million and one entries, with nothing
        // under it: refused before a directory is read
        let mut z = Vec::new();
        z.extend_from_slice(&end_records(1_000_001, 0, 0));
        let t = refusal(open(&write_zip(&d, &z)));
        assert!(t.contains("1000000 entries"), "{t}");
        // exactly the limit is not refused for its count
        let z = zip_of(&[Hand::stored("T/a", b"x")]);
        let mut small = Limits::new(None);
        small.entries = 1;
        Reader::open(&write_zip(&d, &z), &small).unwrap();
        small.entries = 0;
        assert!(refusal(Reader::open(&write_zip(&d, &z), &small)).contains("more than 0 entries"));

        // a central directory over the cap
        let mut z = Vec::new();
        z.extend_from_slice(&end_records(1, 0, 300 * 1024 * 1024));
        assert!(refusal(open(&write_zip(&d, &z))).contains("256 MB"));

        // a declared size 1,001 times the packed one
        let p = make(&d, &[("T/a", &[b'a'; 10])]);
        let mut b = fs::read(&p).unwrap();
        let c = b.windows(4).position(|w| w == CENTRAL).unwrap();
        let packed = u64::from(le32(&b, c + 20));
        for (size, ok) in [(packed * 1_000, true), (packed * 1_000 + 1, false)] {
            b[c + 24..c + 28].copy_from_slice(&(size as u32).to_le_bytes());
            let r = open(&write_zip(&d, &b));
            assert_eq!(r.is_ok(), ok, "{size} from {packed}");
            if !ok {
                assert!(refusal(r).contains("to 1"));
            }
        }
        // and the free space the caller said
        let p = make(&d, &[("T/a", &[b'a'; 1000])]);
        assert!(Reader::open(&p, &Limits::new(Some(1000))).is_ok());
        assert!(refusal(Reader::open(&p, &Limits::new(Some(999)))).contains("999 free"));
    }

    #[test]
    fn zip_reader_cuts_an_entry_at_its_declared_size_and_checks_crc() {
        let d = sandbox("cut");
        // more data than declared: the read stops one byte past the
        // declared size and refuses, with nothing past it written
        let p = make(&d, &[("T/a", b"abcdefgh")]);
        let mut b = fs::read(&p).unwrap();
        let c = b.windows(4).position(|w| w == CENTRAL).unwrap();
        b[c + 24..c + 28].copy_from_slice(&4u32.to_le_bytes());
        let mut r = open(&write_zip(&d, &b)).unwrap();
        let mut got = Vec::new();
        assert!(refusal(r.read_to(0, &mut got)).contains("bigger than its entry says"));
        assert!(got.len() <= 4, "nothing past the declared size is written");
        // a bad CRC
        let mut h = Hand::stored("T/a", b"abcdef");
        h.crc ^= 1;
        let mut r = open(&write_zip(&d, &zip_of(&[h]))).unwrap();
        assert!(refusal(r.verify()).contains("checksum"));
        // a deflated entry that is shorter than it says
        let p = make(&d, &[("T/a", b"abcdefgh")]);
        let mut b = fs::read(&p).unwrap();
        let c = b.windows(4).position(|w| w == CENTRAL).unwrap();
        b[c + 24..c + 28].copy_from_slice(&9u32.to_le_bytes());
        let mut r = open(&write_zip(&d, &b)).unwrap();
        assert!(refusal(r.verify()).contains("not the size"));
        // a local header with another name
        let mut z = zip_of(&[Hand::stored("T/abc", b"x")]);
        z[30 + 2] = b'X';
        let mut r = open(&write_zip(&d, &z)).unwrap();
        assert!(refusal(r.verify()).contains("another name"));
        // a local header with another method than the central record's
        let mut z = zip_of(&[Hand::stored("T/a", b"x")]);
        z[8..10].copy_from_slice(&DEFLATED.to_le_bytes());
        let mut r = open(&write_zip(&d, &z)).unwrap();
        assert!(refusal(r.verify()).contains("another method"));
        // an encrypted entry
        let mut h = Hand::stored("T/a", b"x");
        h.flags |= ENCRYPTED;
        assert!(refusal(open(&write_zip(&d, &zip_of(&[h])))).contains("encrypted"));
        // a method this reader does not know
        let mut h = Hand::stored("T/a", b"x");
        h.method = 14;
        assert!(refusal(open(&write_zip(&d, &zip_of(&[h])))).contains("Stored and Deflate"));
    }

    #[test]
    fn zip_round_trips_modified_times_utc_and_dos() {
        let d = sandbox("times");
        let times = [1_700_000_000i64, 1_700_000_001, 951_782_400, 1_999_999_999];
        let p = d.join("t.zip");
        let mut w = Writer::create(&p).unwrap();
        for (i, t) in times.iter().enumerate() {
            w.add_bytes(&format!("T/{i}"), b"x", Some(*t)).unwrap();
        }
        w.add_bytes("T/none", b"x", None).unwrap();
        w.finish().unwrap();
        let r = open(&p).unwrap();
        // the UTC field is exact, odd seconds included
        for (i, t) in times.iter().enumerate() {
            assert_eq!(r.entries()[i].unix, Some(*t), "{i}");
        }
        // an entry with no time reads as 1980-01-01 local
        assert_eq!(r.entries()[4].unix, unix_from_dos(0x21, 0));

        // the DOS fields, as local time in 2 s steps: 2 s down, back exact
        for t in times {
            let (date, time) = dos_from_unix(t);
            let back = unix_from_dos(date, time).unwrap();
            assert_eq!(back, t - t.rem_euclid(2), "{t}");
        }
        // and a record without the UTC field reads the DOS time
        let rec = Rec {
            name: "T/x".into(),
            method: STORED,
            dos: dos_from_unix(1_700_000_000),
            ext: None,
            crc: 0,
            csize: 0,
            size: 0,
            offset: 0,
            local64: false,
        };
        let e = parse_central(&central_record(&rec), 1, &Limits::new(None))
            .unwrap()
            .remove(0);
        assert_eq!(e.unix, Some(1_700_000_000));
        // out of the DOS range: clamped, not wrapped
        assert_eq!(dos_from_unix(0), DOS_EPOCH);
        assert_eq!(unix_from_dos(0, 0), None, "month 0 is no date");
        assert_eq!(unix_from_dos(0x21, 31 << 11), None, "hour 31 is no time");
    }

    #[test]
    fn zip_part_file_is_renamed_only_when_complete() {
        let d = sandbox("part");
        let p = d.join("out.zip");
        let part = d.join("out.zip.part");
        let mut w = Writer::create(&p).unwrap();
        assert_eq!(w.part(), part);
        w.add_bytes("T/a", b"abc", None).unwrap();
        assert!(
            part.is_file() && !p.exists(),
            "while writing there is only .part"
        );
        let done = w.finish().unwrap();
        assert!(p.is_file() && !part.exists(), "complete: renamed");
        assert_eq!(done.bytes, fs::metadata(&p).unwrap().len());
        assert_eq!(done.sha256, chatq_core::fsx::sha256_file(&p).unwrap());
        assert_eq!(done.sha256.len(), 64);
        assert_eq!(done.entries, 1);

        // dropped unfinished: nothing is left, and a zip that was there stays
        let before = fs::read(&p).unwrap();
        let mut w = Writer::create(&p).unwrap();
        w.add_bytes("T/b", b"zzz", None).unwrap();
        assert!(part.is_file());
        drop(w);
        assert!(!part.exists(), "an unfinished zip leaves no .part");
        assert_eq!(
            fs::read(&p).unwrap(),
            before,
            "the earlier zip is untouched"
        );

        // a finished zip over an earlier one replaces it
        let mut w = Writer::create(&p).unwrap();
        w.add_bytes("T/c", b"new", None).unwrap();
        w.finish().unwrap();
        assert_eq!(open(&p).unwrap().entries()[0].name, "T/c");
    }

    #[test]
    fn zip_writer_after_a_failed_add_adds_and_finishes_nothing() {
        let d = sandbox("failed");
        let p = d.join("f.zip");
        struct Breaks(bool);
        impl Read for Breaks {
            fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
                if self.0 {
                    return Err(io::Error::other("the source broke"));
                }
                self.0 = true;
                b[..4].copy_from_slice(b"abcd");
                Ok(4)
            }
        }
        let mut w = Writer::create(&p).unwrap();
        w.add_bytes("T/a", b"ok", None).unwrap();
        assert!(w.add("T/b", &mut Breaks(false), 4, None).is_err());
        assert!(w.add_bytes("T/c", b"later", None).is_err());
        // a refused name is not a failed entry: it wrote nothing
        let mut w2 = Writer::create(&d.join("g.zip")).unwrap();
        assert!(w2.add_bytes("", b"x", None).is_err());
        w2.add_bytes("T/a", b"x", None).unwrap();
        w2.finish().unwrap();
        assert!(w.finish().is_err());
        assert!(!p.exists() && !d.join("f.zip.part").exists());
    }

    #[test]
    fn zip_streams_a_file_it_does_not_hold_in_memory() {
        let d = sandbox("stream");
        let p = d.join("s.zip");
        // 5 MB made on the fly, never as one buffer
        struct Gen(u64);
        impl Read for Gen {
            fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
                let n = b.len().min(self.0 as usize);
                for (i, x) in b[..n].iter_mut().enumerate() {
                    *x = (self.0 as usize + i) as u8;
                }
                self.0 -= n as u64;
                Ok(n)
            }
        }
        let mut w = Writer::create(&p).unwrap();
        let n = w
            .add("T/gen", &mut Gen(5_000_000), 5_000_000, None)
            .unwrap();
        assert_eq!(n, 5_000_000);
        w.add_bytes("T/after", b"ok", None).unwrap();
        w.finish().unwrap();
        let mut r = open(&p).unwrap();
        r.verify().unwrap();
        assert_eq!(r.entries()[0].size, 5_000_000);
        assert_eq!(all(&mut r, 1), b"ok");
    }

    #[test]
    fn zip_reader_refuses_what_is_no_zip_or_cut_short() {
        let d = sandbox("nozip");
        assert!(refusal(open(&write_zip(&d, b"hello"))).contains("not a .zip"));
        assert!(refusal(open(&write_zip(&d, &[0u8; 100]))).contains("not a .zip"));
        let z = zip_of(&[Hand::stored("T/a", b"x")]);
        // the end cut off
        assert!(refusal(open(&write_zip(&d, &z[..z.len() - 5]))).contains("not a .zip"));
        // a directory that is not where the end says
        let mut b = z.clone();
        let e = b.len() - 22;
        let off = le32(&b, e + 16) + 1;
        b[e + 16..e + 20].copy_from_slice(&off.to_le_bytes());
        assert!(refusal(open(&write_zip(&d, &b))).contains("damaged"));
        // a split archive
        let mut b = z.clone();
        let e = b.len() - 22;
        b[e + 4] = 1;
        assert!(refusal(open(&write_zip(&d, &b))).contains("split"));
        // a name that is not UTF-8
        let mut h = Hand::stored("T/a", b"x");
        h.name = vec![b'T', b'/', 0xFF, 0xFE];
        h.flags = 0;
        assert!(refusal(open(&write_zip(&d, &zip_of(&[h])))).contains("UTF-8"));
        // no entries at all is a zip with no top folder
        let r = open(&write_zip(&d, &zip_of(&[]))).unwrap();
        assert!(r.entries().is_empty() && r.top().is_empty());
    }
}
