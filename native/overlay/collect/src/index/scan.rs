//! What Describe and Discover share, from [src/core.ps1](src/core.ps1):
//! [Get-ChatHeadTailPrompts] ([head_tail_prompts]), [Select-ChatDistinctRun]
//! ([distinct_run]), [Read-ChatAllText] ([read_all_text]),
//! [Get-ChatTimestampFromText] ([when_of]), and the listing
//! `Get-ChildItem` makes ([list], [found]).

use crate::cutoff::ticks_of_instant;
use crate::tail::{
    get_string, json_lines_back_in, json_lines_in, open_read, read_chunk_in, wide_bom_text,
};
use chatq_core::live::index::last_stamp;
use chatq_core::live::tail::Chunk;
use chatq_core::live::transcript::{is_listed_dir, is_listed_file};
use chatq_core::time::{Flavour, Instant, Zone};
use regex::Regex;
use std::fs::Metadata;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// `$script:ChatPreview`: the prompts kept for `First` and for `Last`.
const COUNT: usize = 3;
/// Read-ChatChunk's default `-Size`.
const CHUNK: u64 = 524_288;

/// .NET's `\w`, which Rust's is wider than.
static NON_WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[^\p{L}\p{Mn}\p{Nd}\p{Pc}]").expect("non-word regex"));

/// A transcript as Discover lists it: its row's `Path`, `Size` and `Mtime`
/// (taken from the directory entry, as a FileInfo from Get-ChildItem is) and
/// its `LastWriteTime`.
pub(super) struct Found {
    pub path: PathBuf,
    /// `BaseName`
    pub base: String,
    pub size: i64,
    pub ticks: i64,
    pub mtime: Instant,
}

/// `Get-ChildItem -Filter *.jsonl`'s file: the name ends `.jsonl`, in any
/// case.
pub(super) fn found(dir: &Path, name: &str, md: &Metadata) -> Option<Found> {
    let base = name.get(..name.len().checked_sub(6)?)?;
    if !name[base.len()..].eq_ignore_ascii_case(".jsonl") {
        return None;
    }
    let mtime = Instant::from(md.modified().ok()?);
    Some(Found {
        path: dir.join(name),
        base: base.to_string(),
        size: i64::try_from(md.len()).ok()?,
        ticks: ticks_of_instant(mtime),
        mtime,
    })
}

/// What `Get-ChildItem` lists of `dir`, in the order the OS gives it (never
/// sorted: a tie in a row's `When` falls to this order): its files and its
/// folders, a hidden or system one of either left out, a folder that is a
/// link told so. A folder that will not open is empty.
pub(super) struct Listing {
    pub files: Vec<(String, Metadata)>,
    pub dirs: Vec<(String, bool)>,
}

pub(super) fn list(dir: &Path) -> Listing {
    let mut out = Listing {
        files: Vec::new(),
        dirs: Vec::new(),
    };
    let Ok(rd) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let Ok(md) = e.metadata() else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        if is_listed_file(&md) {
            out.files.push((name, md));
        } else if is_listed_dir(&md) {
            let link = is_link(&md);
            out.dirs.push((name, link));
        }
    }
    out
}

/// A reparse point, which Get-ChildItem -Recurse does not go into.
#[cfg(windows)]
fn is_link(md: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    md.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_link(md: &Metadata) -> bool {
    md.file_type().is_symlink()
}

/// The text of a whole file as [Read-ChatAllText](src/core.ps1)'s
/// StreamReader reads it: a UTF-16 or UTF-32 mark decoded as it names, a
/// UTF-8 one dropped.
pub(super) fn read_all_text(path: &Path, fl: Flavour) -> Option<String> {
    let mut bytes = Vec::new();
    open_read(path).ok()?.read_to_end(&mut bytes).ok()?;
    if let Some(t) = wide_bom_text(&bytes, fl) {
        return Some(t);
    }
    if bytes.starts_with(b"\xEF\xBB\xBF") {
        bytes.drain(..3);
    }
    Some(get_string(&bytes, fl))
}

/// `ToLowerInvariant`, a character at a time: a dotted capital I stays.
fn lower_invariant(c: char) -> char {
    if c == '\u{130}' {
        return c;
    }
    let mut l = c.to_lowercase();
    match (l.next(), l.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

/// Select-ChatDistinctRun: a text that is the one before it, by its first 80
/// UTF-16 units less everything that is no word character, lower-cased, is
/// dropped. The first is always kept.
pub(super) fn distinct_run(texts: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut prev: Option<Vec<u16>> = None;
    for t in texts {
        let key: Vec<u16> = NON_WORD
            .replace_all(&t, "")
            .chars()
            .map(lower_invariant)
            .collect::<String>()
            .encode_utf16()
            .take(80)
            .collect();
        if prev.as_ref() != Some(&key) {
            out.push(t);
        }
        prev = Some(key);
    }
    out
}

/// What [head_tail_prompts] read: the `First` and `Last` previews and the
/// two texts Describe goes on to read the rest from (the whole file as
/// `head`, and no `tail`, where the ends held no prompt).
pub(super) struct Prompts {
    pub first: Vec<String>,
    pub last: Vec<String>,
    pub head: String,
    pub tail: String,
}

/// Get-ChatJsonLines for the first of `markers` the text holds (the lines'
/// own skip words are the default three).
fn lines(text: &str, markers: &[&str], back: bool, fl: Flavour) -> Vec<String> {
    let Some(m) = markers.iter().find(|m| text.contains(**m)) else {
        return Vec::new();
    };
    // over-fetch: some candidates parse out as noise
    if back {
        json_lines_back_in(text, m, COUNT * 4, fl)
    } else {
        json_lines_in(text, m, COUNT * 4, fl)
    }
}

/// Get-ChatHeadTailPrompts: the prompts of a transcript's two ends, and of
/// the whole file where an end of a split one has none (a turn bigger than
/// the chunk hid them). None where the file will not read.
pub(super) fn head_tail_prompts(
    path: &Path,
    markers: &[&str],
    parse: &dyn Fn(&str) -> Option<String>,
    fl: Flavour,
) -> Option<Prompts> {
    let mut chunk = read_chunk_in(path, CHUNK, fl)?;
    let mut head = chunk.head.clone();
    let mut tail = if chunk.split {
        chunk.tail.clone()
    } else {
        chunk.head.clone()
    };
    let texts = |ls: Vec<String>| -> Vec<String> {
        distinct_run(
            ls.iter()
                .filter_map(|l| parse(l))
                .filter(|t| !t.is_empty())
                .collect(),
        )
    };
    let (mut first, mut last) = (Vec::new(), Vec::new());
    for pass in 1..=2 {
        let heads = texts(lines(&head, markers, false, fl));
        let tails = texts(lines(&tail, markers, true, fl));
        first = heads.into_iter().take(COUNT).collect();
        last = tails[tails.len().saturating_sub(COUNT)..].to_vec();
        if !chunk.split || (!first.is_empty() && !last.is_empty()) {
            break;
        }
        if pass == 1 {
            head = read_all_text(path, fl)?;
            tail = head.clone();
            chunk = Chunk {
                head: head.clone(),
                tail: String::new(),
                split: false,
            };
        }
    }
    Some(Prompts {
        first,
        last,
        head: chunk.head,
        tail: chunk.tail,
    })
}

/// Get-ChatTimestampFromText: the last `"timestamp"` of the tail, else of
/// the head, never later than the file's write time (compared as wall-clock
/// time, as `-gt` on two DateTimes does); that time itself where there is
/// none.
pub(super) fn when_of(p: &Prompts, mtime: Instant, fl: Flavour, zone: Zone) -> Instant {
    match [&p.tail, &p.head]
        .into_iter()
        .find_map(|t| last_stamp(t, fl))
    {
        Some(t) if zone.wall(t) <= zone.wall(mtime) => t,
        _ => mtime,
    }
}

/// `Split-Path $path -Leaf`: the last name, none for a folder's own trailing
/// separators; a root (`C:\`) is its own.
pub(super) fn split_leaf(path: &str) -> String {
    let t = path.trim_end_matches(['\\', '/']);
    if t.is_empty() || (t.len() == 2 && t.ends_with(':')) {
        return path.to_string();
    }
    t.rsplit(['\\', '/']).next().unwrap_or(t).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_repeat_is_dropped_by_its_words_only() {
        let t = v(&[
            "Fix the bug!",
            "fix  the BUG",
            "next",
            "Fix the bug?",
            "next",
        ]);
        assert_eq!(
            distinct_run(t),
            v(&["Fix the bug!", "next", "Fix the bug?", "next"])
        );
        // past 80 units a difference is not seen
        let long = "a".repeat(80);
        assert_eq!(
            distinct_run(vec![format!("{long}x"), format!("{long}y")]).len(),
            1
        );
        // a dotted capital I is itself, and a combining mark is a word character
        assert_eq!(distinct_run(v(&["\u{130}", "i"])).len(), 2);
        assert_eq!(distinct_run(v(&["e\u{301}", "e"])).len(), 2);
        // the first is kept whatever it is
        assert_eq!(distinct_run(v(&["!!!", "???"])), v(&["!!!"]));
    }

    #[test]
    fn a_leaf_is_what_split_path_says() {
        assert_eq!(split_leaf(r"C:\a\b"), "b");
        assert_eq!(split_leaf(r"C:\a\b\\"), "b");
        assert_eq!(split_leaf("/home/u/repo"), "repo");
        assert_eq!(split_leaf("C:/a/b"), "b");
        assert_eq!(split_leaf(r"C:\"), r"C:\");
        assert_eq!(split_leaf("a"), "a");
    }

    #[test]
    fn the_time_is_the_last_stamp_held_to_the_write_time() {
        use chrono::{FixedOffset, TimeZone, Utc};
        let utc = |h, m| {
            Utc.with_ymd_and_hms(2026, 11, 1, h, m, 0)
                .single()
                .expect("time")
        };
        let at = |s: &str| Prompts {
            first: Vec::new(),
            last: Vec::new(),
            head: s.into(),
            tail: String::new(),
        };
        let z = Zone::Fixed(FixedOffset::east_opt(9 * 3600).expect("offset"));
        let (fl, wrote) = (Flavour::Desktop, utc(10, 0));
        // the head's, where the tail has none
        let p = at("{\"timestamp\":\"2026-11-01T09:00:00Z\"}");
        assert_eq!(when_of(&p, wrote, fl, z), utc(9, 0));
        // later than the file: the file's
        let p = at("{\"timestamp\":\"2026-11-01T11:00:00Z\"}");
        assert_eq!(when_of(&p, wrote, fl, z), wrote);
        // none: the file's
        assert_eq!(when_of(&at("{}"), wrote, fl, z), wrote);
        // the tail first
        let both = Prompts {
            tail: "{\"timestamp\":\"2026-11-01T08:00:00Z\"}".into(),
            ..at("{\"timestamp\":\"2026-11-01T09:00:00Z\"}")
        };
        assert_eq!(when_of(&both, wrote, fl, z), utc(8, 0));
        // wall-clock time, not the instant: where the clock goes back an hour
        // (at 00:30 UTC, +2 to +1) the stamp, at 00:40 UTC, reads 01:40 and
        // the file, at 00:20 UTC, reads 02:20. The stamp is the later instant
        // and the earlier wall time, so it stands.
        let back = Zone::Change {
            at: utc(0, 30),
            before: FixedOffset::east_opt(2 * 3600).expect("offset"),
            after: FixedOffset::east_opt(3600).expect("offset"),
        };
        let p = at("{\"timestamp\":\"2026-11-01T00:40:00Z\"}");
        assert_eq!(when_of(&p, utc(0, 20), fl, back), utc(0, 40));
    }
}
