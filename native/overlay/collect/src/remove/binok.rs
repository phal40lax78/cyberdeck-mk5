//! Whether the Recycle Bin or the Mac's Trash would take a file or a folder
//! and keep it. Asked by the phone's delete ([super::chatact]) before
//! anything is written.

use std::path::Path;

/// The longest path the shell takes, its end included.
#[cfg(windows)]
const MAX: usize = 260;

/// Every file under `path` short enough, no link among them, and the drive's
/// bin on and large enough for the whole.
#[cfg(windows)]
pub fn takes(path: &Path) -> bool {
    path.is_absolute() && size(path).is_some_and(|n| crate::sys::bin::keeps(path, n))
}

/// An absolute path that is there and is no link. Whether the volume has a
/// Trash only the move itself says, and it keeps the file where not.
#[cfg(target_os = "macos")]
pub fn takes(path: &Path) -> bool {
    path.is_absolute() && std::fs::symlink_metadata(path).is_ok_and(|m| !m.file_type().is_symlink())
}

/// There is no bin here yet (DEFERRED.md).
#[cfg(not(any(windows, target_os = "macos")))]
pub fn takes(_: &Path) -> bool {
    false
}

/// The bytes under `path`, or None where the shell could not take all of it.
#[cfg(windows)]
fn size(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::fs::MetadataExt;
    let m = std::fs::symlink_metadata(path).ok()?;
    if path.as_os_str().encode_wide().count() >= MAX || m.file_attributes() & 0x400 != 0 {
        return None;
    }
    if !m.is_dir() {
        return Some(m.len());
    }
    let mut n = 0u64;
    for e in std::fs::read_dir(path).ok()? {
        n = n.saturating_add(size(&e.ok()?.path())?);
    }
    Some(n)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Reads this PC's bin settings; nothing is written or removed.
    #[test]
    fn a_relative_a_missing_a_too_long_or_a_network_path_is_not_for_the_bin() {
        assert!(!takes(Path::new("x.jsonl")));
        assert!(!takes(Path::new(r"C:\no such folder\x.jsonl")));
        assert!(!takes(Path::new(&format!(r"C:\{}", "x".repeat(MAX)))));
        assert!(!takes(Path::new(r"\\localhost\nowhere\x.jsonl")));
    }

    #[test]
    fn a_junction_inside_a_folder_keeps_the_folder_out_and_sizes_add_up() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/test-data/binok/sizes");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("d").join("sub")).expect("folders");
        std::fs::write(root.join("d").join("a"), "12345").expect("a");
        std::fs::write(root.join("d").join("sub").join("b"), "123").expect("b");
        assert_eq!(size(&root.join("d")), Some(8));
        let made = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            // cmd reads a "/" as the start of a switch
            .arg(
                root.join("d")
                    .join("link")
                    .to_string_lossy()
                    .replace('/', "\\"),
            )
            .arg(
                root.join("d")
                    .join("sub")
                    .to_string_lossy()
                    .replace('/', "\\"),
            )
            .output()
            .expect("mklink");
        assert!(made.status.success(), "{made:?}");
        assert_eq!(size(&root.join("d")), None);
    }
}
