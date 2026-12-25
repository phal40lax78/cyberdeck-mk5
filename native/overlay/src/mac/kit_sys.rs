// The Mac twin of kit/sys.rs, as far as the console uses it: the cloak until
// the first paint, the window brought forward and the folder and file
// pickers. The rest there serves the settings window, which is Windows only.
// What differs: the cloak is mac/win32.rs's own, with no paint hook to set;
// the console comes to the front with its app (make_key); and the pickers are AppleScript's (mac/osa.rs), owned by no window of ours, so the
// console is not disabled by the system while one is up.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use crate::osa;
use crate::win32::{self, HWND};

/// CHATQ_CLOAK: the window stays cloaked after its first paint, drawn and
/// never seen.
static KEEP_CLOAK: AtomicBool = AtomicBool::new(false);

/// What [cloak_until_painted] is to do; there is no hook to put on the window.
pub fn watch(_hwnd: HWND, keep_cloak: bool) {
    KEEP_CLOAK.store(keep_cloak, SeqCst);
}

/// Cloaked now, uncloaked after the next paint unless CHATQ_CLOAK says
/// otherwise.
pub fn cloak_until_painted(hwnd: HWND) {
    if KEEP_CLOAK.load(SeqCst) {
        win32::set_cloak(hwnd, true);
    } else {
        win32::cloak_until_painted(hwnd);
    }
}

/// The window given the keyboard on its first show.
pub fn to_front(hwnd: HWND) {
    win32::make_key(hwnd);
}

/// A minimized window restored and given the keyboard, for the user's own
/// open of it. Under CHATQ_NOFRONT (`nofront`) it is left as it is.
pub fn bring_forward(hwnd: HWND, nofront: bool) {
    if nofront {
        return;
    }
    if let Some(window) = win32::ns_window(hwnd)
        && window.isMiniaturized()
    {
        window.deminiaturize(None);
    }
    win32::make_key(hwnd);
}

const FOLDER: &str = r#"on run argv
    activate
    if (count of argv) > 1 then
        set here to (POSIX file (item 2 of argv)) as alias
        return POSIX path of (choose folder with prompt (item 1 of argv) default location here)
    end if
    return POSIX path of (choose folder with prompt (item 1 of argv))
end run"#;

/// A path may hold a newline, so the paths are parted by a line of two
/// slashes: no path has two in a row.
const FILES: &str = r#"on run argv
    activate
    set picked to choose file with prompt (item 1 of argv) with multiple selections allowed
    set paths to {}
    repeat with one in picked
        set end of paths to POSIX path of one
    end repeat
    set AppleScript's text item delimiters to linefeed & "//" & linefeed
    return paths as text
end run"#;

const PART: &str = "\n//\n";

/// The folder dialog, waited for on the calling thread, a worker's: the folder
/// picked, or None for Cancel. `title` heads the dialog; `start` is the folder
/// it opens in, where it is one.
pub fn pick_folder(
    _owner: Option<isize>,
    title: &str,
    start: &str,
) -> Result<Option<PathBuf>, String> {
    let mut args = vec![title];
    if !start.is_empty() && Path::new(start).is_dir() {
        args.push(start);
    }
    Ok(osa::run(FOLDER, &args)?.map(|p| {
        // AppleScript ends a folder's path with a slash, Windows' dialog not
        let bare = p.trim_end_matches('/');
        PathBuf::from(if bare.is_empty() { "/" } else { bare })
    }))
}

/// The file dialog, as [pick_folder]'s: the files picked, none for Cancel.
pub fn pick_files(_owner: Option<isize>, title: &str) -> Result<Vec<PathBuf>, String> {
    Ok(osa::run(FILES, &[title])?
        .map(|all| all.split(PART).map(PathBuf::from).collect())
        .unwrap_or_default())
}
