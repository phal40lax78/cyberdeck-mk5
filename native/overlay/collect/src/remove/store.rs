//! What a delete or an archive writes in data/ besides the chat itself: the
//! row taken out of chat-index.csv, the tombstone and the request the
//! extension reads. Each file keeps the shape it has had, which its readers
//! expect.

use chatq_core::fsx;
use chatq_core::json::ieq;
use chatq_core::time::{Instant, Zone, stamp_in};
use std::fs;
use std::path::Path;

// ---------------------------------------------------------------- csv

// moved to chatq-core so chatqd can read the index too
pub use chatq_core::live::index::{Record, csv_records};

/// The rows of chat-index.csv whose
/// Path is `path` (case-blind) taken out. Nothing matching leaves the file
/// as it is. The records kept stay as they lie, in Export-Csv's text,
/// and with no row left the file is empty, as pwsh 7 leaves it. Whatever
/// cannot be read or written is no error: the index is rebuilt by the next
/// sync. data/index.lock is held from the read to the write, so a sync's
/// save does not come between them; not had in 3 s, the row goes all the
/// same.
///
/// Deferred: DEFERRED.md "The chat index's lock is a best effort"
pub fn drop_index_row(index: &Path, path: &Path) {
    // no index, no row, and no data folder made for the lock
    if !index.is_file() {
        return;
    }
    let _lock = fsx::lock_for(&index.with_file_name(crate::index::LOCK), LOCK_FOR);
    let Ok(bytes) = fs::read(index) else { return };
    let Ok(text) = String::from_utf8(bytes) else {
        return;
    };
    let (bom, body) = match text.strip_prefix('\u{FEFF}') {
        Some(b) => ("\u{FEFF}", b),
        None => ("", text.as_str()),
    };
    let recs = csv_records(body);
    let Some((head, rows)) = recs.split_first() else {
        return;
    };
    let Some(col) = head
        .fields
        .iter()
        .position(|f| f.eq_ignore_ascii_case("Path"))
    else {
        return;
    };
    let target = path.to_string_lossy();
    let hit = |r: &Record| !r.blank() && r.fields.get(col).is_some_and(|p| ieq(p, &target));
    if !rows.iter().any(hit) {
        return;
    }
    let kept: Vec<&Record> = rows.iter().filter(|r| !hit(r)).collect();
    let mut out = String::from(bom);
    if kept.iter().any(|r| !r.blank()) {
        out.push_str(head.raw);
        for r in kept {
            out.push_str(r.raw);
        }
    }
    let _ = fsx::save_text(index, &out);
}

// ---------------------------------------------------------------- tombstone

/// The tombstone: `<o stamp>\t<path>` and a line end
/// added to rewritten.txt, the list of files rewritten or deleted. UTF-8,
/// with a BOM when the file is new, so that Windows PowerShell 5.1 reads a
/// Korean path as it is. A failure is no error: the chat is gone all the
/// same. Written before the transcript goes, so that a kill between the two
/// leaves no gone chat without it.
pub fn add_tombstone(tomb: &Path, path: &Path, now: Instant, zone: Zone) -> String {
    if let Some(d) = tomb.parent() {
        let _ = fs::create_dir_all(d);
    }
    let fresh = !fs::metadata(tomb).is_ok_and(|m| m.len() > 0);
    let line = format!("{}\t{}\r\n", stamp_in(now, zone), path.display());
    let bom = if fresh { "\u{FEFF}" } else { "" };
    let _ = fsx::append(tomb, &format!("{bom}{line}"));
    line
}

/// The `line` [add_tombstone] wrote taken out again: the chat stayed. A file
/// left with nothing in it goes. Read as bytes, since Windows PowerShell 5.1
/// writes ANSI, and may have rewritten ours so: the line is then known by its
/// stamp. No writer of this file takes a lock.
pub fn drop_tombstone(tomb: &Path, line: &str) {
    const BOM: &[u8] = "\u{FEFF}".as_bytes();
    let Ok(bytes) = fs::read(tomb) else {
        return;
    };
    let stamp = &line[..line.find('\t').map_or(line.len(), |t| t + 1)];
    let mut lines: Vec<&[u8]> = bytes.split_inclusive(|b| *b == b'\n').collect();
    let bare = |l: &[u8]| l.strip_prefix(BOM).unwrap_or(l).to_vec();
    let ours = lines
        .iter()
        .rposition(|l| bare(l) == line.as_bytes())
        .or_else(|| {
            lines
                .iter()
                .rposition(|l| bare(l).starts_with(stamp.as_bytes()))
        });
    let Some(at) = ours else {
        return;
    };
    let had_bom = lines[at].starts_with(BOM);
    lines.remove(at);
    let mut rest = lines.concat();
    if had_bom && !rest.is_empty() {
        rest.splice(0..0, BOM.iter().copied());
    }
    if rest.is_empty() || rest == BOM {
        let _ = fs::remove_file(tomb);
    } else {
        let _ = fsx::save_bytes(tomb, &rest);
    }
}

// ---------------------------------------------------------------- request

// moved to chatq-core so chatqd can write a run's request too
pub use chatq_core::live::signals::{
    CARRY_MAX, CARRY_SECONDS, LOCK_FOR, Reload, Request, guid, noise, read_requests, save_request,
    write_reload, write_request,
};

/// A file or folder `p` is there to remove: `Test-Path -LiteralPath`, a
/// link that leads nowhere included, which is still something to remove.
pub fn there(p: &Path) -> bool {
    p.exists() || fs::symlink_metadata(p).is_ok()
}
