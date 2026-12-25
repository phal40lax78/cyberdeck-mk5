// Opening the Settings window from the panel's menu and the console's header
// chip (docs/settings-window-spec.md 3.7): this exe again,
// `--settings [<page>] --root <root>`, detached - its three standard handles
// null, no wait - and its pid granted the foreground at the click, so the
// window may come forward (open::grant). The window is one at a time
// (settings/mod.rs `claim`); a second start leaves its ask for the first.
//
// Test seam: CHATQ_SETTINGS_START=<file> takes the command line, one line a
// start, instead of starting the window. The seam's name from before the one
// window is not read.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

use super::pages::PageId;
use crate::open;

/// The window's command line for `page` (none: come forward, keep the page):
/// the root is the data folder's parent, where `--root` wants it (a folder
/// with no loader is the window's own refusal to say).
pub fn args(page: Option<PageId>, data: &Path) -> Vec<OsString> {
    let mut v: Vec<OsString> = vec!["--settings".into()];
    if let Some(page) = page {
        v.push(page.word().into());
    }
    if let Some(root) = data.parent().filter(|r| !r.as_os_str().is_empty()) {
        v.push("--root".into());
        v.push(root.as_os_str().to_os_string());
    }
    v
}

/// Starts the window for `page` on the data folder `data`; the pid, 0 where
/// the seam took the line.
pub fn start(page: Option<PageId>, data: &Path) -> std::io::Result<u32> {
    // the window is another process: a relative data folder is not its own
    let data = std::path::absolute(data).unwrap_or_else(|_| data.to_path_buf());
    let argv = args(page, &data);
    if let Some(file) = std::env::var_os("CHATQ_SETTINGS_START") {
        let line: Vec<String> = argv
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        chatq_core::fsx::append(Path::new(&file), &format!("{}\n", line.join(" ")))?;
        return Ok(0);
    }
    let child = Command::new(std::env::current_exe()?)
        .args(&argv)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let pid = child.id();
    open::grant(&[pid]);
    Ok(pid)
}

/// For a test: what `f` starts, as the seam takes it, one command line each.
/// One at a time, as the seam is the process's environment.
#[cfg(test)]
pub fn seamed(name: &str, f: impl FnOnce()) -> Vec<String> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let file = crate::maint::scratch("launch", name).join("start.txt");
    // SAFETY: the lock above keeps this the only test touching the variable
    unsafe { std::env::set_var("CHATQ_SETTINGS_START", &file) };
    f();
    unsafe { std::env::remove_var("CHATQ_SETTINGS_START") };
    std::fs::read_to_string(&file)
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page and the root: the data folder's parent; no parent, no flag; no
    /// page, no word (the window comes forward on the page it has).
    #[test]
    fn the_window_is_asked_for_a_page_on_the_data_folders_root() {
        assert_eq!(
            args(Some(PageId::Import), Path::new(r"C:\Mk5\data")),
            ["--settings", "import", "--root", r"C:\Mk5"]
        );
        assert_eq!(
            args(Some(PageId::Export), Path::new("data")),
            ["--settings", "export"]
        );
        assert_eq!(
            args(None, Path::new(r"C:\Mk5\data")),
            ["--settings", "--root", r"C:\Mk5"]
        );
    }

    /// The seam takes the line, one a start, and no process starts (pid 0).
    #[test]
    fn the_seam_takes_the_line_instead_of_a_window() {
        let lines = seamed("start", || {
            let data = Path::new(r"C:\Mk5\data");
            assert_eq!(start(Some(PageId::Export), data).unwrap(), 0);
            assert_eq!(start(Some(PageId::Import), data).unwrap(), 0);
            assert_eq!(start(None, data).unwrap(), 0);
        });
        assert_eq!(
            lines,
            [
                r"--settings export --root C:\Mk5",
                r"--settings import --root C:\Mk5",
                r"--settings --root C:\Mk5"
            ]
        );
    }

    /// The old seam's name does nothing: the line it names is not written.
    #[test]
    fn the_old_seam_name_is_not_read() {
        let old = crate::maint::scratch("launch", "old-seam").join("start.txt");
        let lines = seamed("old-seam-new", || {
            // SAFETY: `seamed` holds the lock on the process's environment
            unsafe { std::env::set_var("CHATQ_MAINT_START", &old) };
            start(Some(PageId::Check), Path::new(r"C:\Mk5\data")).unwrap();
            unsafe { std::env::remove_var("CHATQ_MAINT_START") };
        });
        assert_eq!(lines, [r"--settings check --root C:\Mk5"]);
        assert!(!old.exists(), "nothing went to the old name's file");
    }

    /// What the window's own parser reads back from the line.
    #[test]
    fn the_line_is_the_one_the_window_reads() {
        let line: Vec<String> = args(Some(PageId::Import), Path::new(r"C:\Mk5\data"))
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let a = super::super::args(line).expect("the window's flag");
        assert_eq!(a.page, Some(PageId::Import));
        assert_eq!(a.root, Some(std::path::PathBuf::from(r"C:\Mk5")));
        assert_eq!(a.source, None);
        // and with no page: none read back
        let line: Vec<String> = args(None, Path::new(r"C:\Mk5\data"))
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let a = super::super::args(line).expect("the window's flag");
        assert_eq!((a.page, a.root.is_some()), (None, true));
    }
}
