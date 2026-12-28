//! A job's attached files and the line that says them: the console's
//! attachments row. Ports [Get-ChatqAttachments](src/queue.ps1) (the files in
//! `data/queue/<job id>/`) and [Format-ChatqAttachSummary](src/queue.ps1)
//! (`2 files (1.5 MB): a.png, b.pdf`). The link sync,
//! [Sync-ChatqAttachments](src/queue.ps1), and the files that come with a
//! prompt are [crate::attachsync]'s (spec 4.3, C9).
//! Vector: native/vectors/jobs-attach.json.
//!
//! The listing is ported as the PowerShell reads, because what it keeps is
//! the contract:
//! - a missing folder is no files, and so is a folder of folders;
//! - `Get-ChildItem -File` with no `-Force` leaves out a hidden file (a
//!   system file is listed, as the vector found), so does this;
//! - a file where the folder should be is listed as itself (Get-ChildItem
//!   given a file path returns it), unless it is hidden, as above;
//! - the order is the creation time (UTC) first: a copy is made when it is
//!   added, whatever time its original says (Add-ChatqAttachment sets it).
//!   Files made in the same instant go by name, then as the folder lists
//!   them (Sort-Object is stable).
//!
//! The name tie-break is the one thing not ported whole. Sort-Object compares
//! names by the current culture's collation, which differs by edition (5.1 is
//! Windows' NLS, which ignores a hyphen; pwsh 7 is ICU, which orders
//! punctuation its own way) and is not a table this crate holds. Here a tie
//! goes by the names upper-cased, character by character: what both give for
//! names of letters, digits and a dot, and for Hangul. A tie between names
//! with other punctuation may come out in the other order. The vector
//! keeps to the names this holds for.
//!
//! The summary is the PowerShell's wording: `n file(s) (size): first four
//! names, +k more`. The size is in MB with one decimal from 1 MB up, else in
//! KB, never under 1, both as `'{0:N}'` writes them, so the culture's group
//! and decimal separators are in them. [Culture] holds the group separator
//! and sizes (the launcher passes them); the decimal separator is not in its
//! block, so the caller gives it.

use crate::culture::Culture;
use crate::paths::Paths;
use crate::time::Flavour;
use std::cmp::Ordering;
use std::fs;
use std::path::Path;
use std::time::SystemTime;

/// One attached file: what the summary and the console's row need of the
/// FileInfo [Get-ChatqAttachments](src/queue.ps1) returns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub name: String,
    /// `Length`, in bytes
    pub length: u64,
    /// `CreationTimeUtc`
    pub created: SystemTime,
}

/// The files of a job, in the order they were added:
/// [Get-ChatqAttachments](src/queue.ps1) over `data/queue/<id>/`.
pub fn list_for(paths: &Paths, job_id: &str) -> Vec<Attachment> {
    list(&paths.queue_dir().join(job_id))
}

/// [Get-ChatqAttachments](src/queue.ps1) of the folder `dir`.
pub fn list(dir: &Path) -> Vec<Attachment> {
    let Ok(meta) = fs::metadata(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if meta.is_file() {
        // Get-ChildItem -LiteralPath <file> -File gives the file itself, but
        // without -Force not a hidden one
        if !hidden(&meta)
            && let Some(a) = attachment(dir, &meta)
        {
            out.push(a);
        }
        return out;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return out;
    };
    for e in rd.flatten() {
        let Ok(m) = e.metadata() else { continue };
        if !m.is_file() || hidden(&m) {
            continue;
        }
        if let Some(a) = attachment(&e.path(), &m) {
            out.push(a);
        }
    }
    // stable, like Sort-Object CreationTimeUtc, Name
    out.sort_by(|a, b| {
        a.created
            .cmp(&b.created)
            .then_with(|| name_order(&a.name, &b.name))
    });
    out
}

fn attachment(path: &Path, m: &fs::Metadata) -> Option<Attachment> {
    Some(Attachment {
        name: path.file_name()?.to_string_lossy().into_owned(),
        length: m.len(),
        created: m.created().ok()?,
    })
}

/// What `Get-ChildItem` leaves out without `-Force`.
#[cfg(windows)]
pub(crate) fn hidden(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    m.file_attributes() & HIDDEN != 0
}

#[cfg(not(windows))]
pub(crate) fn hidden(_m: &fs::Metadata) -> bool {
    false
}

/// The names' tie-break: see the module's note.
fn name_order(a: &str, b: &str) -> Ordering {
    a.chars()
        .flat_map(char::to_uppercase)
        .cmp(b.chars().flat_map(char::to_uppercase))
}

/// [Format-ChatqAttachSummary](src/queue.ps1): `3 files (1.5 MB): a, b, c`,
/// or nothing for no files. `decimal` is the culture's decimal separator.
///
/// Two roundings, which the vector found:
/// - under 1 MB the KB is `[Math]::Max(1, $bytes / 1KB)`, which PowerShell
///   binds to the int overload: the quotient goes to the nearest whole
///   number, a half to the even one (2.5 KB is 2), the same in both editions;
/// - from 1 MB the `{0:N1}` of the MB differs: Windows PowerShell 5.1 rounds
///   a half up (1.25 MB is 1.3), pwsh 7 to the even tenth (1.2). Only an
///   exact quarter is a half here. The product runs 5.1 by default, so
///   `fl` is `Flavour::Desktop` for the console.
pub fn summary(files: &[Attachment], culture: &Culture, decimal: &str, fl: Flavour) -> String {
    let n = files.len();
    if n == 0 {
        return String::new();
    }
    let (names, size) = names_and_size(files, culture, decimal, fl);
    format!(
        "{n} file{} ({size}): {names}",
        if n == 1 { "" } else { "s" }
    )
}

/// [summary]'s two parts, for a view that draws them apart: the names, four
/// at most and how many more, and the size of them all.
pub fn names_and_size(
    files: &[Attachment],
    culture: &Culture,
    decimal: &str,
    fl: Flavour,
) -> (String, String) {
    let n = files.len();
    let bytes: u128 = files.iter().map(|f| u128::from(f.length)).sum();
    const MB: u128 = 1 << 20;
    let size = if bytes >= MB {
        let scaled = bytes * 10;
        let (mut tenths, rem) = (scaled / MB, scaled % MB);
        if rem > MB / 2 || (rem == MB / 2 && (fl == Flavour::Desktop || tenths % 2 == 1)) {
            tenths += 1;
        }
        let whole = u64::try_from(tenths / 10).unwrap_or(u64::MAX);
        format!("{}{decimal}{} MB", culture.n0(whole), tenths % 10)
    } else {
        let (mut kb, rem) = (bytes / 1024, bytes % 1024);
        if rem > 512 || (rem == 512 && kb % 2 == 1) {
            kb += 1;
        }
        format!(
            "{} KB",
            culture.n0(u64::try_from(kb.max(1)).unwrap_or(u64::MAX))
        )
    };
    let mut names: Vec<&str> = files.iter().take(4).map(|f| f.name.as_str()).collect();
    let more = format!("+{} more", n.saturating_sub(4));
    if n > 4 {
        names.push(&more);
    }
    (names.join(", "), size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn file(name: &str, length: u64) -> Attachment {
        Attachment {
            name: name.into(),
            length,
            created: SystemTime::UNIX_EPOCH + Duration::from_secs(1),
        }
    }

    #[test]
    fn no_files_say_nothing() {
        assert_eq!(
            summary(&[], &Culture::invariant(), ".", Flavour::Desktop),
            ""
        );
    }

    #[test]
    fn a_missing_folder_is_no_files() {
        assert!(list(Path::new("Z:/no/such/chatq/folder")).is_empty());
    }

    #[test]
    fn sizes_round_as_the_two_editions_do() {
        let c = Culture::invariant();
        let d = Flavour::Desktop;
        let s = |len, fl| summary(&[file("a", len)], &c, ".", fl);
        assert_eq!(s(2560, d), "1 file (2 KB): a");
        assert_eq!(s(1536, d), "1 file (2 KB): a");
        assert_eq!(s(3584, d), "1 file (4 KB): a");
        assert_eq!(s(0, d), "1 file (1 KB): a");
        assert_eq!(s(512, d), "1 file (1 KB): a");
        assert_eq!(s(1310720, d), "1 file (1.3 MB): a");
        assert_eq!(s(1310720, Flavour::Core), "1 file (1.2 MB): a");
        assert_eq!(s(1835008, Flavour::Core), "1 file (1.8 MB): a");
        assert_eq!(s(1048575, d), "1 file (1,024 KB): a");
    }

    #[test]
    fn the_names_stop_at_four() {
        let f: Vec<_> = (1..=6).map(|i| file(&format!("f{i}"), 1)).collect();
        let (c, d) = (Culture::invariant(), Flavour::Desktop);
        assert_eq!(
            summary(&f, &c, ".", d),
            "6 files (1 KB): f1, f2, f3, f4, +2 more"
        );
        assert_eq!(
            summary(&f[..4], &c, ".", d),
            "4 files (1 KB): f1, f2, f3, f4"
        );
    }
}
