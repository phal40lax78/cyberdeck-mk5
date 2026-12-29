// The Mac twin of open/win.rs: the same pids, windows, profiles and raise for
// open.rs. What differs: there is no foreground grant to give; no window is
// listed, so none is picked by its title and `code <folder>` is left to bring
// its own window forward; and a raise activates VS Code's app, never one
// window of it.

use std::path::Path;

use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};

use super::{Raised, nofront};

/// VS Code's processes, Insiders' too: its apps, which own its windows.
/// Called from a worker thread as well (open_native.rs): NSWorkspace says
/// `runningApplications` is thread safe, and the pool frees what it returns
/// on a thread that has none of its own.
pub fn code_pids() -> Vec<u32> {
    autoreleasepool(|_| {
        let apps: Vec<Retained<NSRunningApplication>> = NSWorkspace::sharedWorkspace()
            .runningApplications()
            .iter()
            .collect();
        apps.iter()
            .filter(|a| {
                a.bundleIdentifier().is_some_and(|id| {
                    matches!(
                        id.to_string().as_str(),
                        "com.microsoft.VSCode" | "com.microsoft.VSCodeInsiders"
                    )
                })
            })
            .filter_map(|a| u32::try_from(a.processIdentifier()).ok())
            .collect()
    })
}

/// Nothing to grant: a Mac has no leave to hand on. None took it.
pub fn grant(_pids: &[u32]) -> usize {
    0
}

/// The window in front; 0 under CHATQ_NOFRONT.
pub fn foreground() -> isize {
    if nofront() {
        return 0;
    }
    crate::win32::foreground().0 as isize
}

/// None listed: another app's window titles need the Screen Recording
/// permission, which is not asked for. So no window is matched to a folder,
/// and no raise follows a look for one.
pub fn windows(_pids: &[u32]) -> Vec<(isize, String)> {
    Vec::new()
}

/// The names of VS Code's profiles, from its own storage.json, read, nothing
/// more. None when there are none or it cannot be read.
pub fn profiles() -> Vec<String> {
    let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) else {
        return Vec::new();
    };
    super::profiles_under(&Path::new(&home).join("Library/Application Support"))
}

/// VS Code brought forward, as the user's click on open asked. With no window
/// listed there is no window handle: `h` is read as the app's pid, and its
/// app is activated, which leaves a minimized window where it is.
pub fn raise(h: isize, _was_front: isize) -> Raised {
    let mut r = Raised::default();
    if nofront() {
        r.why = Some("refused - CHATQ_NOFRONT is set");
        return r;
    }
    r.front = i32::try_from(h)
        .ok()
        .and_then(NSRunningApplication::runningApplicationWithProcessIdentifier)
        .is_some_and(|app| app.activateWithOptions(NSApplicationActivationOptions(0)));
    if !r.front {
        r.why = Some("macOS kept the window in front");
    }
    r
}
