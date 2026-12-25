//! Where a delete or a move may reach. Every path [super] removes or moves
//! is held to the folders it is meant for - the Claude home for a chat and
//! what it leaves, the archive for where it goes, the open-tabs folder for
//! a window file - and asserted so before anything is touched: a path out
//! of them is a bug here, never a thing to do.

use std::fs;
use std::io;
use std::path::Path;

/// A path as the lower-cased names between its separators, or None where
/// one is `..` (a path that climbs out of where it starts is outside every
/// folder). A `\\?\` prefix, `.` and empty parts are dropped; no file is
/// looked at, so a path that is not there is judged all the same.
fn key(p: &Path) -> Option<Vec<String>> {
    let s = p.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let mut out = Vec::new();
    for part in s.split(['\\', '/']) {
        match part {
            "" | "." => {}
            ".." => return None,
            x => out.push(x.to_lowercase()),
        }
    }
    Some(out)
}

/// `path` is below `root` (not `root` itself), by their names, case-blind.
pub fn inside(path: &Path, root: &Path) -> bool {
    match (key(path), key(root)) {
        (Some(p), Some(r)) => !r.is_empty() && p.len() > r.len() && p[..r.len()] == r[..],
        _ => false,
    }
}

/// The assert: `path` is below one of `roots`.
pub fn confine(what: &str, path: &Path, roots: &[&Path]) {
    assert!(
        roots.iter().any(|r| inside(path, r)),
        "{what}: {} is outside {roots:?}",
        path.display()
    );
}

/// `Remove-Item -LiteralPath -Recurse -Force`: a file, or a folder and what
/// is in it; a read-only file too. A link is taken away, never followed.
pub fn remove(path: &Path, roots: &[&Path]) -> io::Result<()> {
    confine("remove", path, roots);
    let ft = fs::symlink_metadata(path)?.file_type();
    if ft.is_dir() {
        return fs::remove_dir_all(path);
    }
    if ft.is_symlink() && path.is_dir() {
        return fs::remove_dir(path);
    }
    match fs::remove_file(path) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            // -Force: the read-only attribute is not a reason to keep it
            let mut perm = fs::metadata(path)?.permissions();
            if !perm.readonly() {
                return Err(e);
            }
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            fs::set_permissions(path, perm)?;
            fs::remove_file(path)
        }
        r => r,
    }
}

/// [Move-ChatItem](src/chatrm.ps1): a rename, else a copy and the original
/// removed - a folder cannot be renamed across drives. False where neither
/// worked; the copy may be left half done, for the caller's `to` root to
/// clear.
pub fn mv(from: &Path, to: &Path, from_roots: &[&Path], to_root: &Path) -> bool {
    confine("move from", from, from_roots);
    confine("move to", to, &[to_root]);
    if let Some(d) = to.parent()
        && fs::create_dir_all(d).is_err()
    {
        return false;
    }
    if fs::rename(from, to).is_ok() {
        return true;
    }
    copy_all(from, to).is_ok() && remove(from, from_roots).is_ok()
}

/// `Copy-Item -Recurse -Force`.
fn copy_all(from: &Path, to: &Path) -> io::Result<()> {
    if fs::metadata(from)?.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)? {
            let e = e?;
            copy_all(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(from, to).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn a_path_is_inside_a_folder_by_its_names_whatever_their_case() {
        let root = PathBuf::from(r"C:\Users\me\.claude");
        assert!(inside(
            Path::new(r"c:\users\ME\.claude\projects\x.jsonl"),
            &root
        ));
        assert!(inside(Path::new("C:/Users/me/.claude/projects"), &root));
        assert!(inside(Path::new(r"\\?\C:\Users\me\.claude\a"), &root));
        assert!(!inside(&root, &root), "the folder itself is not inside it");
        assert!(!inside(Path::new(r"C:\Users\me\.claude-other\a"), &root));
        assert!(!inside(Path::new(r"C:\Users\me"), &root));
    }

    #[test]
    fn a_path_that_climbs_out_is_inside_nothing() {
        let root = PathBuf::from(r"C:\h\.claude");
        assert!(!inside(Path::new(r"C:\h\.claude\..\secret"), &root));
        assert!(!inside(Path::new(r"C:\h\.claude\a\..\..\b"), &root));
    }

    #[test]
    #[should_panic(expected = "outside")]
    fn a_remove_outside_its_folders_is_an_assert_before_anything_is_touched() {
        let _ = remove(Path::new(r"C:\h\other\x"), &[Path::new(r"C:\h\.claude")]);
    }
}
