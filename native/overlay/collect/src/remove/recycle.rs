//! A chat's files into Windows' Recycle Bin, from where Explorer puts them
//! back: for the overlay's delete ([super]) and, through
//! `chatq-overlay --recycle`, the shell's
//! [Remove-ChatSession](src/chatrm.ps1).
//!
//! What cannot go there is removed as before, by [guard::remove]: every file
//! off Windows (FUTURE_WORK.md "A chat deleted on a Mac does not go to the
//! Trash"), a link, and a path too long for the shell's file operation. Where
//! the user turned the bin off for the drive, or the drive has none, Windows
//! itself deletes for good, as Explorer does.

use super::guard;
#[cfg(windows)]
use crate::sys::trash::trash;
use std::io;
use std::path::Path;

/// The longest path `SHFileOperationW` takes, in UTF-16 units, its end
/// included (MAX_PATH).
#[cfg(windows)]
const MAX: usize = 260;

/// [guard::remove], but into the Recycle Bin where it can. An error where
/// the path is still there.
pub fn remove(path: &Path, roots: &[&Path]) -> io::Result<()> {
    guard::confine("recycle", path, roots);
    if !takes(path) {
        return guard::remove(path, roots);
    }
    trash(path)
}

/// Whether the bin is asked for `path`: an absolute one, no link, not too
/// long.
#[cfg(windows)]
fn takes(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    path.is_absolute()
        && path.as_os_str().encode_wide().count() < MAX
        && std::fs::symlink_metadata(path).is_ok_and(|m| !m.file_type().is_symlink())
}

#[cfg(not(windows))]
fn takes(_: &Path) -> bool {
    false
}

#[cfg(not(windows))]
fn trash(path: &Path) -> io::Result<()> {
    unreachable!("{} is not for the bin", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "outside")]
    fn a_recycle_outside_its_folders_is_an_assert_before_anything_is_touched() {
        let _ = remove(Path::new(r"C:\h\other\x"), &[Path::new(r"C:\h\.claude")]);
    }

    #[cfg(windows)]
    #[test]
    fn a_relative_a_missing_or_a_too_long_path_is_not_for_the_bin() {
        assert!(!takes(Path::new("x.jsonl")));
        assert!(!takes(Path::new(r"C:\no such folder\x.jsonl")));
        assert!(!takes(Path::new(&format!(r"C:\{}", "x".repeat(MAX)))));
    }

    /// The real bin, so by hand only: `cargo test -p chatq-overlay-collect
    /// --lib real_recycle -- --ignored`. It leaves one small file and one
    /// small folder there, named chatq-recycle-test.
    #[cfg(windows)]
    #[test]
    #[ignore = "puts a file and a folder in this user's Recycle Bin"]
    fn real_recycle_takes_a_file_and_a_folder_and_leaves_a_held_one() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = std::env::temp_dir().join(format!("chatq-recycle-{}", std::process::id()));
        let dir = root.join("chatq-recycle-test");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join("a.txt"), "a").unwrap();
        let file = root.join("chatq-recycle-test \u{d55c}\u{ae00}.jsonl");
        std::fs::write(&file, "{}\n").unwrap();
        // held as another process holds it: no sharing of the delete
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&file)
            .unwrap();
        assert!(remove(&file, &[&root]).is_err());
        assert!(file.exists(), "a held file stays");
        drop(held);
        remove(&file, &[&root]).unwrap();
        remove(&dir, &[&root]).unwrap();
        assert!(!file.exists() && !dir.exists());
        std::fs::remove_dir(&root).unwrap();
    }
}
