//! What Describe and Discover share: the readers of a transcript, which are
//! chatq-core's ([chatq_core::describe], whose claude `Describe` reads with
//! them too), and the listing `Get-ChildItem` makes ([list], [found]).

use crate::cutoff::ticks_of_instant;
use chatq_core::fsx::list_dir;
use chatq_core::live::transcript::{is_listed_dir, is_listed_file};
use chatq_core::time::Instant;
use std::fs::Metadata;
use std::path::{Path, PathBuf};

pub(super) use chatq_core::describe::{head_tail_prompts, read_all_text, when_of};

/// A transcript as Discover lists it: its row's `Path`, `Size` and `Mtime`
/// (taken from the directory entry, as a FileInfo from Get-ChildItem is; from
/// the file itself in [super::copilotcli::discover]) and its `LastWriteTime`.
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

/// What `Get-ChildItem` lists of `dir`, in its order ([list_dir]; a tie in a
/// row's `When` falls to this order): its files and its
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
    let Ok(rd) = list_dir(dir) else {
        return out;
    };
    for e in rd {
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

    #[test]
    fn a_leaf_is_what_split_path_says() {
        assert_eq!(split_leaf(r"C:\a\b"), "b");
        assert_eq!(split_leaf(r"C:\a\b\\"), "b");
        assert_eq!(split_leaf("/home/u/repo"), "repo");
        assert_eq!(split_leaf("C:/a/b"), "b");
        assert_eq!(split_leaf(r"C:\"), r"C:\");
        assert_eq!(split_leaf("a"), "a");
    }
}
