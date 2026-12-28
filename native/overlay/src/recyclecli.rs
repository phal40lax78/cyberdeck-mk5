// `--recycle PATH...`: files and folders into Windows' Recycle Bin, as a
// command of this exe, for the shell's chatrm (Remove-ChatSession,
// src/chatrm.ps1), with no window and nothing on stdout.
//
// The paths are absolute, and none a drive or a share itself. Exit codes: 0
// none of them is there any more; 1 one still is, held by another process; 64
// bad usage, nothing touched.

use std::ffi::OsString;
use std::path::Path;

use chatq_overlay_collect::remove::recycle;

/// Whether this run of the exe is one of ours (the arguments after the exe).
pub fn wants(argv: &[OsString]) -> bool {
    argv.first().is_some_and(|a| a == "--recycle")
}

/// The run, `bin` putting one path away.
fn run(argv: &[OsString], bin: impl Fn(&Path)) -> i32 {
    let paths: Vec<&Path> = argv.iter().skip(1).map(Path::new).collect();
    let fine = |p: &&Path| p.is_absolute() && p.parent().is_some();
    if paths.is_empty() || !paths.iter().all(fine) {
        return 64;
    }
    let there = |p: &Path| std::fs::symlink_metadata(p).is_ok();
    for p in &paths {
        if there(p) {
            bin(p);
        }
    }
    i32::from(paths.iter().any(|p| there(p)))
}

/// [run] for the real exe.
pub fn main(argv: &[OsString]) -> i32 {
    run(argv, |p| {
        // its own folder is the one it is held to: the caller names the path
        if let Some(d) = p.parent() {
            let _ = recycle::remove(p, &[d]);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::scratch;

    fn words(first: &str, rest: &[&Path]) -> Vec<OsString> {
        let mut v = vec![OsString::from(first)];
        v.extend(rest.iter().map(|p| p.as_os_str().to_os_string()));
        v
    }

    #[test]
    fn only_recycle_is_wanted() {
        assert!(wants(&words("--recycle", &[])));
        assert!(!wants(&words("--host", &[Path::new("--recycle")])));
        assert!(!wants(&[]));
    }

    #[test]
    fn the_exit_code_says_whether_a_path_is_still_there() {
        let dir = scratch("recycle", "codes");
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.jsonl"), dir.join("b.jsonl"));
        let gone = dir.join("gone.jsonl");
        let put = || {
            std::fs::write(&a, "a").unwrap();
            std::fs::write(&b, "b").unwrap();
        };
        put();
        let all = words("--recycle", &[&a, &b, &gone]);
        assert_eq!(run(&all, |p| std::fs::remove_file(p).unwrap()), 0);
        put();
        // the first one held: the second still goes
        let held = |p: &Path| {
            if p != a {
                std::fs::remove_file(p).unwrap();
            }
        };
        assert_eq!(run(&all, held), 1);
        assert!(a.exists() && !b.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_path_that_is_not_whole_or_is_a_drive_touches_nothing() {
        let dir = scratch("recycle", "usage");
        let whole = dir.join("a.jsonl");
        let root = dir.ancestors().last().unwrap();
        for bad in [Path::new("a.jsonl"), root] {
            let argv = words("--recycle", &[&whole, bad]);
            assert_eq!(run(&argv, |p| panic!("{}", p.display())), 64);
        }
        assert_eq!(run(&words("--recycle", &[]), |_| panic!()), 64);
    }
}
