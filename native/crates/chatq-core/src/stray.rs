//! The stray sweep: [Clear-ChatqStrayFiles](src/queue.ps1), which removes
//! what VS Code saved into `data/queue/` for a prompt tab that was then
//! cancelled: a file at the root that is none of the queue's own, or one in
//! a folder that is no job's, that no prompt links to and that is a day old
//! (by the newer of its creation and write times).
//!
//! Ported as the PowerShell does it:
//! - the linked set is every link of every root `*.md` (not hidden: the
//!   `Get-ChildItem` has no `-Force`), read as `ReadAllText(path, UTF8)`
//!   reads it ([utf8::read_text]) and found by
//!   [Get-ChatqPromptLinks](src/queue.ps1)'s port, [attachsync::scan];
//! - a root file is taken when its extension (any case) is none of `.md`,
//!   `.json`, `.cancel` and `.tmp`; a root folder is left alone when it is
//!   named as a job id (`^\d{8}-\d{6}-`, .NET's `\d`) or has a `<name>.json`
//!   beside it, and is otherwise swept: every file in it, then each folder
//!   in it that was old before the sweep started, deepest first, and the
//!   folder itself, once empty;
//! - an item is taken when it is old and, for a file, not linked (its path
//!   lower-cased, as `ToLowerInvariant` keys the set);
//! - an item that cannot be removed is left; nothing here throws.
//!
//! Where it differs on purpose (SPEC M7 D1 to D3):
//! - a link `scan` is unsure of, or a prompt that cannot be read, stops the
//!   sweep with nothing removed ([Sweep::stopped]): PowerShell's
//!   `GetFullPath` may resolve such a path differently, and removing a
//!   linked image is worse than keeping a stray one more pass (D1);
//! - a reparse point (junction or symlink, file or folder) is never
//!   followed, entered or removed (D2);
//! - the job-folder pattern is the regex crate's Unicode `\d`, as .NET's, not
//!   [crate::gates]'s ASCII `job_id_shaped` (D3);
//! - off Windows a file that some link opens is kept whatever its path's text
//!   says: one folder can be written two ways there (a symbolic link on the
//!   way, `/var` and `/private/var`), and APFS takes a letter composed or not
//!   as one name. Matching by text alone would remove a linked file. A path
//!   and a `file:` link are tried as written and percent-decoded, with and
//!   without a `?` or `#` tail, and a `file:` link that names no
//!   path here, or a path that cannot be looked at, stops the sweep.

use crate::attachsync;
use crate::fsx::list_dir;
use crate::gates::{extension, older_than};
use crate::paths::Paths;
use crate::time::Flavour;
use crate::utf8;
use regex::Regex;
use std::cmp::Reverse;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

/// What a pass did: the paths it removed, and why it stopped before
/// removing anything, when it did.
#[derive(Debug, Default)]
pub struct Sweep {
    pub removed: Vec<PathBuf>,
    pub stopped: Option<&'static str>,
}

/// A symbolic link, junction or other reparse point.
#[cfg(windows)]
fn reparse(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn reparse(m: &fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

/// The Hidden attribute, which `Get-ChildItem` without `-Force` skips.
#[cfg(windows)]
fn hidden(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 0x2 != 0
}

#[cfg(not(windows))]
fn hidden(_: &fs::Metadata) -> bool {
    false
}

/// `-match '^\d{8}-\d{6}-'`
fn job_folder(name: &str) -> bool {
    static JOB: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^\d{8}-\d{6}-").expect("the job folder pattern"));
    JOB.is_match(name)
}

/// What `Sort-Object { $_.FullName.Length }` sorts by: UTF-16 units.
fn units(p: &Path) -> usize {
    p.to_string_lossy().encode_utf16().count()
}

/// Which file a path opens, its device and inode; None on Windows, where the
/// links are matched by their text, as PowerShell matches them.
#[cfg(unix)]
fn identity(m: &fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((m.dev(), m.ino()))
}

#[cfg(not(unix))]
fn identity(_: &fs::Metadata) -> Option<(u64, u64)> {
    None
}

/// Whether this failure says a link's path opens no file. Any other (a folder
/// that may not be looked into) leaves it unknown.
fn no_file(e: &io::Error) -> bool {
    use io::ErrorKind::{InvalidFilename, InvalidInput, NotADirectory, NotFound};
    matches!(
        e.kind(),
        NotFound | NotADirectory | InvalidFilename | InvalidInput
    )
}

/// What the prompts link to: the paths lower-cased, and off Windows the files
/// they open.
#[derive(Default)]
struct Linked {
    paths: Vec<String>,
    files: Vec<(u64, u64)>,
}

impl Linked {
    fn holds(&self, p: &Path, m: &fs::Metadata) -> bool {
        self.paths.contains(&p.to_string_lossy().to_lowercase())
            || identity(m).is_some_and(|i| self.files.contains(&i))
    }
}

/// The prompts' links; or why they cannot be trusted.
fn linked(paths: &Paths, root: &Path, fl: Flavour) -> Result<Linked, &'static str> {
    const UNREAD: &str = "a prompt could not be read";
    let mut out = Linked::default();
    // the first prompt that cannot be trusted says why
    for e in list_dir(root).map_err(|_| UNREAD)? {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let Ok(m) = e.metadata() else { continue };
        if !name.ends_with(".md") || m.is_dir() || hidden(&m) {
            continue;
        }
        let bytes = fs::read(e.path()).map_err(|_| UNREAD)?;
        let (text, _) = utf8::read_text(&bytes, fl);
        let found = attachsync::scan(paths, &text);
        // `unread` is never set on Windows
        if let Some(why) = found.unsure.or(found.unread) {
            return Err(why);
        }
        out.paths
            .extend(found.links.iter().map(|l| l.path.to_lowercase()));
        if cfg!(unix) {
            for p in &found.named {
                match fs::metadata(p) {
                    Ok(m) => out.files.extend(identity(&m)),
                    Err(e) if no_file(&e) => {}
                    Err(_) => return Err("a link's file could not be looked at"),
                }
            }
        }
    }
    Ok(out)
}

/// Everything under `dir` that is not a reparse point: its folders, each
/// with whether it is old, and its files.
fn walk(
    dir: &Path,
    cut: SystemTime,
    dirs: &mut Vec<(PathBuf, bool)>,
    files: &mut Vec<(PathBuf, fs::Metadata)>,
) {
    let Ok(rd) = list_dir(dir) else { return };
    for e in rd {
        let Ok(m) = e.metadata() else { continue };
        if reparse(&m) {
            continue;
        }
        if m.is_dir() {
            dirs.push((e.path(), older_than(&m, cut)));
            walk(&e.path(), cut, dirs, files);
        } else {
            files.push((e.path(), m));
        }
    }
}

/// `Clear-ChatqStrayFiles -Hours $hours -Now $now`. `fl` is the flavour of
/// the watcher it stands in for, which decides how a prompt's bytes read.
pub fn sweep(paths: &Paths, now: SystemTime, hours: u64, fl: Flavour) -> Sweep {
    let mut out = Sweep::default();
    let queue = paths.queue_dir();
    if !queue.is_dir() {
        return out;
    }
    let Some(cut) = now.checked_sub(Duration::from_secs(hours.saturating_mul(3600))) else {
        return out;
    };
    // the paths read below start as `scan`'s links do
    let root = std::path::absolute(&queue).unwrap_or(queue);
    let linked = match linked(paths, &root, fl) {
        Ok(l) => l,
        Err(why) => {
            out.stopped = Some(why);
            return out;
        }
    };
    // `$drop`
    let mut drop_file = |p: &Path, m: &fs::Metadata| {
        if linked.holds(p, m) || !older_than(m, cut) {
            return;
        }
        if fs::remove_file(p).is_ok() {
            out.removed.push(p.to_path_buf());
        }
    };
    let Ok(rd) = list_dir(&root) else {
        return out;
    };
    let mut folders = Vec::new();
    for e in rd {
        let Ok(m) = e.metadata() else { continue };
        if reparse(&m) {
            continue;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if !m.is_dir() {
            let ext = extension(&name).to_lowercase();
            if ![".md", ".json", ".cancel", ".tmp"].contains(&ext.as_str()) {
                drop_file(&e.path(), &m);
            }
            continue;
        }
        if job_folder(&name) || root.join(format!("{name}.json")).exists() {
            continue;
        }
        folders.push((e.path(), older_than(&m, cut)));
    }
    let mut gone_dirs = Vec::new();
    for (folder, folder_old) in folders {
        // a folder's age as it was before the sweep: taking a file out of
        // it makes its write time now
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        walk(&folder, cut, &mut dirs, &mut files);
        let mut old: Vec<PathBuf> = dirs.into_iter().filter(|d| d.1).map(|d| d.0).collect();
        old.sort_by_key(|d| Reverse(units(d)));
        if folder_old {
            old.push(folder);
        }
        for (f, m) in &files {
            drop_file(f, m);
        }
        gone_dirs.extend(old);
    }
    for d in gone_dirs {
        // listed again just before: a file left in it keeps it
        if fs::read_dir(&d).is_ok_and(|mut r| r.next().is_some()) {
            continue;
        }
        if fs::remove_dir(&d).is_ok() {
            out.removed.push(d);
        }
    }
    out
}

/// The links the sweep must honour, on every system: stray_vectors and the
/// tests below are Windows only. A day-old file is had by asking the sweep
/// three days on.
#[cfg(test)]
mod link_tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::path::absolute(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/stray_links"),
        )
        .unwrap()
        .join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn later(paths: &Paths) -> Sweep {
        let now = SystemTime::now() + Duration::from_secs(3 * 24 * 3600);
        sweep(paths, now, 24, Flavour::Core)
    }

    /// Relative and full links, with `/`, the system's own separator and
    /// `..`, under the queue folder written plainly and through a `..`.
    #[test]
    fn a_linked_file_stays_however_the_link_is_written() {
        for (name, root) in [("plain", "root"), ("dotted", "other/../root")] {
            let dir = scratch(name);
            fs::create_dir_all(dir.join("other")).unwrap();
            let p = Paths::new(dir.join(root).to_str().unwrap());
            let q = dir.join("root").join("data").join("queue");
            let kept = [
                "rel.png",
                "dot.png",
                "up.png",
                "sub/deep.png",
                "sub/full.png",
                "sub/slash.png",
                "a b.png",
            ];
            for f in kept {
                write(&q.join(f), "x");
            }
            write(&q.join("stray.png"), "y");
            write(&q.join("sub").join("stray.png"), "y");
            let full = q.join("sub").join("full.png");
            let slash = q.join("sub").join("slash.png");
            let text = format!(
                "![a](rel.png) ![b](./dot.png) ![c](sub/../up.png) [d](sub/deep.png)\n\
                 ![e](<{}>) ![f](<{}>) ![g](a%20b.png)",
                full.display(),
                slash.to_string_lossy().replace('\\', "/"),
            );
            write(&q.join("#1 x.md"), &text);
            let s = later(&p);
            assert_eq!(s.stopped, None, "{name}");
            for f in kept {
                assert!(q.join(f).is_file(), "{name}: {f}");
            }
            assert!(!q.join("stray.png").exists(), "{name}");
            assert!(!q.join("sub").join("stray.png").exists(), "{name}");
        }
    }

    #[test]
    fn only_a_path_that_surely_opens_nothing_is_passed_over() {
        use io::ErrorKind::{NotADirectory, NotFound, PermissionDenied, TimedOut};
        for k in [NotFound, NotADirectory] {
            assert!(no_file(&k.into()), "{k:?}");
        }
        for k in [PermissionDenied, TimedOut] {
            assert!(!no_file(&k.into()), "{k:?}");
        }
    }

    /// An escaped full path and a `file:` link name the file as a plain one does.
    #[cfg(unix)]
    #[test]
    fn a_file_linked_escaped_or_by_a_file_url_stays() {
        let dir = scratch("escaped");
        let p = Paths::new(dir.join("my root").to_str().unwrap());
        let q = p.queue_dir();
        for f in ["a.png", "b c.png", "d.png", "e%20f.png", "stray.png"] {
            write(&q.join(f), "x");
        }
        let at = q.to_string_lossy().replace(' ', "%20");
        write(
            &q.join("#1 x.md"),
            &format!(
                "![a]({at}/a.png) ![b](file://{at}/b%20c.png) ![d]({at}/d.png#top) ![e](e%20f.png)"
            ),
        );
        let s = later(&p);
        assert_eq!(s.stopped, None);
        assert_eq!(s.removed, vec![q.join("stray.png")]);
        write(&q.join("#2 y.md"), "![a](file://nas/a.png)");
        write(&q.join("late.png"), "x");
        let s = later(&p);
        assert_eq!(s.stopped, Some("a file: link that cannot be read"));
        assert!(q.join("late.png").is_file());
    }

    /// A link by full path through a symbolic link to the tool's folder: the
    /// text is not the queue's, the file is.
    #[cfg(unix)]
    #[test]
    fn a_file_linked_by_another_name_of_its_folder_stays() {
        let dir = scratch("alias");
        let p = Paths::new(dir.join("root").to_str().unwrap());
        let q = p.queue_dir();
        write(&q.join("kept.png"), "x");
        write(&q.join("stray.png"), "y");
        std::os::unix::fs::symlink(dir.join("root"), dir.join("alias")).unwrap();
        let link = dir.join("alias/data/queue/kept.png");
        write(&q.join("#1 x.md"), &format!("![a]({})", link.display()));
        let s = later(&p);
        assert_eq!(s.stopped, None);
        assert!(q.join("kept.png").is_file());
        assert_eq!(s.removed, vec![q.join("stray.png")]);
    }
}

/// The rules PowerShell and Rust differ on (D1, D2) and the stops; the rest
/// is pinned by native/vectors/stray.json (tests/stray_vectors.rs).
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs::{File, FileTimes};
    use std::io::Write;
    use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
    use std::process::Command;

    const OLD: u64 = 3 * 24 * 3600;

    struct World {
        paths: Paths,
        queue: PathBuf,
        outside: PathBuf,
        dir: PathBuf,
    }

    impl Drop for World {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    fn world(name: &str) -> World {
        let dir = std::path::absolute(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/stray_unit"),
        )
        .unwrap()
        .join(name);
        let _ = fs::remove_dir_all(&dir);
        let paths = Paths::new(dir.join("root").to_str().unwrap());
        let queue = paths.queue_dir();
        let outside = dir.join("outside");
        fs::create_dir_all(&queue).unwrap();
        fs::create_dir_all(&outside).unwrap();
        World {
            paths,
            queue,
            outside,
            dir,
        }
    }

    fn when(secs_ago: u64) -> SystemTime {
        SystemTime::now() - Duration::from_secs(secs_ago)
    }

    fn age(path: &Path, secs_ago: u64) {
        let t = when(secs_ago);
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_times(FileTimes::new().set_created(t).set_modified(t))
            .unwrap();
    }

    /// An old file with `text` in it.
    fn old_file(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::File::create(path)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
        age(path, OLD);
    }

    fn old_dir(path: &Path) {
        fs::create_dir_all(path).unwrap();
        let t = when(OLD);
        File::options()
            .access_mode(0x100)
            .custom_flags(0x0200_0000)
            .open(path)
            .unwrap()
            .set_times(FileTimes::new().set_created(t).set_modified(t))
            .unwrap();
    }

    fn run(w: &World) -> Sweep {
        sweep(&w.paths, SystemTime::now(), 24, Flavour::Core)
    }

    fn junction(link: &Path, target: &Path) {
        let st = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(st.status.success(), "mklink /J");
    }

    /// A stray old file next to a prompt whose link `scan` is unsure of:
    /// nothing is removed, and the reason is given.
    fn unsure(name: &str, link: &str, file: &str, why: &str) {
        let w = world(name);
        old_file(&w.queue.join(file), "x");
        old_file(&w.queue.join("stray.png"), "y");
        old_file(&w.queue.join("p.md"), &format!("![a]({link})"));
        let s = run(&w);
        assert_eq!(s.stopped, Some(why), "{name}");
        assert!(s.removed.is_empty(), "{name}");
        assert!(w.queue.join("stray.png").exists(), "{name}");
    }

    #[test]
    fn a_stray_goes_a_linked_file_and_a_new_one_stay() {
        let w = world("basic");
        old_file(&w.queue.join("stray.png"), "x");
        old_file(&w.queue.join("kept.png"), "x");
        old_file(&w.queue.join("fresh.png"), "x");
        age(&w.queue.join("fresh.png"), 60);
        old_file(&w.queue.join("p.md"), "![a](KEPT.png)");
        let s = run(&w);
        assert_eq!(s.stopped, None);
        assert_eq!(s.removed, vec![w.queue.join("stray.png")]);
    }

    #[test]
    fn each_link_scan_is_unsure_of_stops_the_sweep() {
        // a ':' is doubted where it names a stream that is there, written after
        // the file: writing the file again would take the stream with it
        let w = world("colon");
        old_file(&w.queue.join("a.png"), "x");
        fs::write(w.queue.join("a.png:s"), "z").unwrap();
        old_file(&w.queue.join("stray.png"), "y");
        old_file(&w.queue.join("p.md"), "![a](./a.png:s)");
        let s = run(&w);
        assert_eq!(s.stopped, Some("a ':' inside a link's path"));
        assert!(s.removed.is_empty() && w.queue.join("stray.png").exists());
        unsure(
            "reserved",
            "con.png",
            "con.png",
            "a name Windows reserves in a link's path",
        );
        let long = format!("{}.png", "a".repeat(200));
        unsure(
            "long",
            &long,
            &long,
            "a link's path of 260 characters or more",
        );
        unsure(
            "lower",
            "\u{130}.png",
            "\u{130}.png",
            "a link's path with a letter that lower-cases to more than one",
        );
    }

    #[test]
    fn a_link_to_a_symbolic_link_stops_the_sweep() {
        let w = world("symlink");
        old_file(&w.outside.join("real.png"), "x");
        old_file(&w.queue.join("stray.png"), "y");
        if std::os::windows::fs::symlink_file(w.outside.join("real.png"), w.queue.join("l.png"))
            .is_err()
        {
            eprintln!("skipped: no right to make a symbolic link on this PC");
            return;
        }
        old_file(&w.queue.join("p.md"), "![a](l.png)");
        let s = run(&w);
        assert_eq!(s.stopped, Some("a link to a symbolic link or junction"));
        assert!(s.removed.is_empty());
    }

    #[test]
    fn a_prompt_that_cannot_be_read_stops_the_sweep() {
        let w = world("unread");
        old_file(&w.queue.join("stray.png"), "y");
        old_file(&w.queue.join("p.md"), "![a](stray.png)");
        let held = File::options()
            .read(true)
            .share_mode(0)
            .open(w.queue.join("p.md"))
            .unwrap();
        let s = run(&w);
        drop(held);
        assert_eq!(s.stopped, Some("a prompt could not be read"));
        assert!(s.removed.is_empty());
        assert!(w.queue.join("stray.png").exists());
    }

    #[test]
    fn a_junction_is_never_followed_entered_or_removed() {
        let w = world("junction");
        old_file(&w.outside.join("far.png"), "x");
        old_dir(&w.outside);
        old_file(&w.queue.join("orphan").join("near.png"), "x");
        old_dir(&w.queue.join("orphan"));
        junction(&w.queue.join("jump"), &w.outside);
        junction(&w.queue.join("orphan").join("inner"), &w.outside);
        old_dir(&w.queue.join("jump"));
        let s = run(&w);
        assert_eq!(s.stopped, None);
        assert!(w.outside.join("far.png").exists());
        assert!(w.queue.join("jump").exists());
        assert!(w.queue.join("orphan").join("inner").exists());
        // the orphan folder lost its file, and stays for the junction in it
        assert_eq!(s.removed, vec![w.queue.join("orphan").join("near.png")]);
        let _ = Command::new("cmd")
            .args(["/C", "rmdir"])
            .arg(w.queue.join("jump"))
            .status();
        let _ = Command::new("cmd")
            .args(["/C", "rmdir"])
            .arg(w.queue.join("orphan").join("inner"))
            .status();
    }

    #[test]
    fn a_symbolic_link_at_the_root_is_never_removed() {
        let w = world("rootlink");
        old_file(&w.outside.join("real.png"), "x");
        if std::os::windows::fs::symlink_file(w.outside.join("real.png"), w.queue.join("l.png"))
            .is_err()
        {
            eprintln!("skipped: no right to make a symbolic link on this PC");
            return;
        }
        let s = run(&w);
        assert!(s.removed.is_empty());
        assert!(w.queue.join("l.png").exists() && w.outside.join("real.png").exists());
    }

    /// `scan` only asks whether the linked path's last part is a reparse
    /// point, and a link to a junction (a folder) is no link at all; so a
    /// file reached through a junction is a plain link, and the sweep goes
    /// on. The "queue folder path Windows would not make full" stop cannot
    /// be built here: `std::path::absolute` fails only for an empty path.
    #[test]
    fn a_file_reached_through_a_junction_is_a_plain_link() {
        let w = world("junctionlink");
        old_file(&w.outside.join("real.png"), "x");
        old_file(&w.queue.join("stray.png"), "y");
        junction(&w.queue.join("jx"), &w.outside);
        old_file(&w.queue.join("p.md"), "![a](jx/real.png)");
        let s = run(&w);
        let _ = Command::new("cmd")
            .args(["/C", "rmdir"])
            .arg(w.queue.join("jx"))
            .status();
        assert_eq!(s.stopped, None);
        assert_eq!(s.removed, vec![w.queue.join("stray.png")]);
        assert!(w.outside.join("real.png").exists());
    }

    #[test]
    fn no_queue_folder_removes_nothing() {
        let w = world("noqueue");
        fs::remove_dir_all(&w.queue).unwrap();
        let s = run(&w);
        assert!(s.removed.is_empty() && s.stopped.is_none());
    }
}
