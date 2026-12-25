// The Mac twin of open/win.rs: the same child, pids, windows, profiles and
// raise for open.rs. What differs: the child is PowerShell 7 (pwsh), as a
// Mac has no Windows PowerShell; there is no foreground grant to give; no
// window is listed, so none is picked by its title and `code <folder>` is
// left to bring its own window forward; and a raise activates VS Code's app,
// never one window of it.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWorkspace};

use super::{Raised, encoded, nofront};

/// The child. Dropping it leaves it running, as closing its handles does on
/// Windows.
pub struct Child {
    /// `try_wait` needs it mutably, and `exited` takes &self
    child: Mutex<std::process::Child>,
    /// the Windows tests read it
    #[allow(dead_code)]
    pub pid: u32,
}

impl Child {
    /// Its exit code once it has ended, -1 if a signal ended it or it cannot
    /// be read.
    pub fn exited(&self) -> Option<i64> {
        let mut child = self.child.lock().unwrap_or_else(PoisonError::into_inner);
        match child.try_wait() {
            Ok(Some(status)) => Some(status.code().map_or(-1, i64::from)),
            Ok(None) => None,
            Err(_) => Some(-1),
        }
    }
}

/// PowerShell 7: on PATH, else where its installer or Homebrew puts it. A
/// process started from the Finder or at login has a PATH without those.
fn pwsh() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join("pwsh"))
        .chain([
            "/usr/local/bin/pwsh".into(),
            "/opt/homebrew/bin/pwsh".into(),
        ])
        .find(|p| p.is_file())
}

/// `cmd` run by PowerShell 7 with no input or output. None if it did not
/// start, or pwsh or the script is not there.
pub fn spawn(script: &str, cmd: &str) -> Option<Child> {
    if script.is_empty() || !Path::new(script).exists() {
        return None;
    }
    let child = Command::new(pwsh()?)
        .args(["-NoProfile", "-NonInteractive", "-EncodedCommand"])
        .arg(encoded(cmd))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    Some(Child {
        pid: child.id(),
        child: Mutex::new(child),
    })
}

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
