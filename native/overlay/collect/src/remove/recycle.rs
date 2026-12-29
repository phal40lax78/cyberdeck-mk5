//! A chat's files into the Recycle Bin or the Mac's Trash, from where the
//! file manager puts them back: for the overlay's and the phone's delete
//! ([super]) and `chatq-overlay --recycle`.
//!
//! What cannot go there stays: a link, a path too long for the shell, a
//! drive with no bin or with the bin off, a volume with no Trash. Off
//! Windows and macOS there is no bin here yet (DEFERRED.md), and [remove]
//! takes the file for good, by [guard::remove].

use super::guard;
#[cfg(any(windows, target_os = "macos"))]
use crate::sys::trash::recycle_item;
use std::io;
use std::path::Path;

/// The longest path the shell takes, in UTF-16 units, its end included
/// (MAX_PATH).
#[cfg(windows)]
const MAX: usize = 260;

/// The panel's and the console's delete: [remove_kept] where there is a bin.
#[cfg(any(windows, target_os = "macos"))]
pub fn remove(path: &Path, roots: &[&Path]) -> io::Result<()> {
    remove_kept(path, roots)
}

/// Where there is no bin yet: [guard::remove].
#[cfg(not(any(windows, target_os = "macos")))]
pub fn remove(path: &Path, roots: &[&Path]) -> io::Result<()> {
    guard::confine("recycle", path, roots);
    guard::refuse_linked(path, roots)?;
    guard::remove(path, roots)
}

/// Into the bin and nowhere else ([recycle_item]); what it will not keep
/// stays, said as `Unsupported`. An error where the path is still there.
pub fn remove_kept(path: &Path, roots: &[&Path]) -> io::Result<()> {
    guard::confine("recycle", path, roots);
    guard::refuse_linked(path, roots)?;
    #[cfg(any(windows, target_os = "macos"))]
    if takes(path) {
        return recycle_item(path);
    }
    Err(io::ErrorKind::Unsupported.into())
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

#[cfg(target_os = "macos")]
use super::binok::takes;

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

    /// A share has no Recycle Bin: the delete leaves the file, and so
    /// does the shell call under it. Nothing reaches the bin.
    #[cfg(windows)]
    #[test]
    fn a_file_the_bin_cannot_keep_stays() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target/test-data/recycle-share");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("mine.jsonl");
        std::fs::write(&file, "{}\n").unwrap();
        let Some(share) = on_share(&std::fs::canonicalize(&file).unwrap()) else {
            eprintln!("SKIPPED: this user cannot read the drive's admin share");
            return;
        };
        let dir = share.parent().unwrap();
        assert!(remove(&share, &[dir]).is_err(), "{}", share.display());
        assert!(file.exists(), "the panel's delete is no other way");
        assert!(remove_kept(&share, &[dir]).is_err(), "{}", share.display());
        assert!(file.exists(), "not deleted for good");
        assert!(crate::sys::trash::recycle_item(&share).is_err());
        assert!(file.exists(), "not deleted for good by the call itself");
    }

    /// `C:\x` as `\\localhost\C$\x`, where it reads.
    #[cfg(windows)]
    fn on_share(p: &Path) -> Option<std::path::PathBuf> {
        let s = p.to_string_lossy();
        let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
        let (drive, rest) = s.split_once(":\\")?;
        let out = std::path::PathBuf::from(format!(r"\\localhost\{drive}$\{rest}"));
        out.exists().then_some(out)
    }

    /// The delete into the real bin, so by hand only: `cargo test -p
    /// chatq-overlay-collect --lib real_recycle -- --ignored`. It leaves one
    /// small file and one small folder there, named chatq-recycle-test.
    #[cfg(windows)]
    #[test]
    #[ignore = "puts a file and a folder in this user's Recycle Bin"]
    fn real_recycle_kept_takes_a_file_and_a_folder_and_leaves_a_held_one() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = std::env::temp_dir().join(format!("chatq-recycle-kept-{}", std::process::id()));
        let dir = root.join("chatq-recycle-test");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join("a.txt"), "a").unwrap();
        let file = root.join("chatq-recycle-test \u{d55c}\u{ae00}.jsonl");
        std::fs::write(&file, "{}\n").unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&file)
            .unwrap();
        let e = remove_kept(&file, &[&root]).unwrap_err();
        assert_ne!(e.kind(), io::ErrorKind::Unsupported, "{e}");
        assert!(file.exists(), "a held file stays");
        drop(held);
        remove_kept(&file, &[&root]).unwrap();
        remove_kept(&dir, &[&root]).unwrap();
        assert!(!file.exists() && !dir.exists());
        std::fs::remove_dir(&root).unwrap();
    }

    /// What the real bin does with a folder one of whose files is held open:
    /// reported, by hand only.
    #[cfg(windows)]
    #[test]
    #[ignore = "may put a folder in this user's Recycle Bin"]
    fn real_recycle_kept_of_a_folder_with_a_held_file() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = std::env::temp_dir().join(format!("chatq-recycle-held-{}", std::process::id()));
        let dir = root.join("chatq-recycle-test-folder");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for f in ["a.txt", "held.txt", "sub/b.txt"] {
            std::fs::write(dir.join(f), f).unwrap();
        }
        for share in [1, 3, 7] {
            let held = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(share)
                .open(dir.join("held.txt"))
                .unwrap();
            let r = remove_kept(&dir, &[&root]).map_err(|e| (e.kind(), e.to_string()));
            drop(held);
            let left: Vec<&str> = ["a.txt", "held.txt", "sub/b.txt"]
                .into_iter()
                .filter(|f| dir.join(f).exists())
                .collect();
            eprintln!(
                "HELD share {share}: {r:?}; folder there {}; left {left:?}",
                dir.exists()
            );
            if !dir.join("held.txt").exists() {
                break;
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A folder higher up that leads to a share is judged by where it leads.
    #[cfg(windows)]
    #[test]
    fn a_path_that_leads_to_a_share_is_not_for_the_bin() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target/test-data/recycle-link");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("there")).unwrap();
        std::fs::write(root.join("there").join("mine.jsonl"), "{}\n").unwrap();
        let full = std::fs::canonicalize(root.join("there")).unwrap();
        let Some(share) = on_share(&full) else {
            eprintln!("SKIPPED: this user cannot read the drive's admin share");
            return;
        };
        let link = root.join("link");
        if std::os::windows::fs::symlink_dir(&share, &link).is_err() {
            eprintln!("SKIPPED: this user cannot make a symbolic link");
            return;
        }
        let through = std::path::absolute(link.join("mine.jsonl")).unwrap();
        assert!(!crate::remove::binok::takes(&through));
    }
}
