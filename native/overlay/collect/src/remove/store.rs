//! What a delete or an archive writes in data/ besides the chat itself: the
//! row taken out of chat-index.csv ([Remove-ChatIndexRow](src/core.ps1)),
//! the tombstone ([Add-ChatTombstone](src/chatrm.ps1)) and the request the
//! extension reads ([Write-ChatReloadRequest](src/chatrm.ps1) and
//! [Save-ChatRequest](src/chatrm.ps1)). Each is the PowerShell's own file,
//! in its own shape, so the PowerShell side goes on reading it.

use chatq_core::fsx;
use chatq_core::json::ieq;
use chatq_core::time::{Instant, Zone, stamp_in};
use std::fs;
use std::path::Path;

// ---------------------------------------------------------------- csv

// moved to chatq-core so chatqd can read the index too
pub use chatq_core::live::index::{Record, csv_records};

/// [Remove-ChatIndexRow](src/core.ps1): the rows of chat-index.csv whose
/// Path is `path` (case-blind) taken out. Nothing matching leaves the file
/// as it is. The records kept stay as they lie - PowerShell writes them out
/// again with Export-Csv, which is the same text for what it wrote itself -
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

/// [Add-ChatTombstone](src/chatrm.ps1): `<o stamp>\t<path>` and a line end
/// added to rewritten.txt, which Clear-ChatTombstones reads. UTF-8, with a
/// BOM when the file is new, so that Windows PowerShell 5.1 reads a Korean
/// path as it is. Start-ChatGhostWatch is a no-op in an overlay's steps
/// (`CHATQ_OVERLAY`), so there is none to start. A failure is no error: the
/// chat is gone all the same.
pub fn add_tombstone(tomb: &Path, path: &Path, now: Instant, zone: Zone) {
    if let Some(d) = tomb.parent() {
        let _ = fs::create_dir_all(d);
    }
    let fresh = !fs::metadata(tomb).is_ok_and(|m| m.len() > 0);
    let line = format!(
        "{}{}\t{}\r\n",
        if fresh { "\u{FEFF}" } else { "" },
        stamp_in(now, zone),
        path.display()
    );
    let _ = fsx::append(tomb, &line);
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
