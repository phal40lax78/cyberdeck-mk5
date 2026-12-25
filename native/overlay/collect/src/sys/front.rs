//! The window in front: ports [Get-ChatForegroundPid](src/overlay-data.ps1)
//! (`ChatForeground.Pid` / `ChatOverlayNative.ForegroundPid`), which only
//! asks; and the host's console let come forward
//! (Grant-ChatConsoleFront (removed in 0.12.0)), the one grant made
//! here; and the phone window, already open, given the front on a second
//! open ([restore_titled]). Nothing here sends input.

/// `GetForegroundWindow` + `GetWindowThreadProcessId`: the pid, 0 when no
/// window or off Windows. No `CHATQ_NOFRONT` gate, as Get-ChatForegroundPid
/// has none (its tests set `$script:ChatForegroundSeam`; ours replace
/// `Seams::foreground`); 0 is "none known", so a finishing chat is marked,
/// as PowerShell marks it when it cannot tell.
#[cfg(windows)]
pub fn foreground_pid() -> i32 {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    // SAFETY: no arguments; it returns a handle, null for none.
    let h = unsafe { GetForegroundWindow() };
    if h.0.is_null() {
        return 0;
    }
    let mut pid = 0u32;
    // SAFETY: pid outlives the call, which writes one u32 to it. A window
    // gone meanwhile gives 0 and leaves pid 0.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid as i32
}

#[cfg(not(windows))]
pub fn foreground_pid() -> i32 {
    0
}

/// `AllowSetForegroundWindow(pid)`, as
/// Grant-ChatConsoleFront's `ChatForegroundGrant`:
/// the console's process let bring its own window forward, which Windows
/// gives only to the process the last click or key went to. It grants a
/// right and takes nothing: no window is raised. Whether Windows took it.
#[cfg(windows)]
pub fn allow_set_foreground(pid: u32) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
    // SAFETY: a pid by value; a gone or wrong one is refused, not undefined.
    unsafe { AllowSetForegroundWindow(pid) }.is_ok() // allow-input-hijack - a right handed on, as Grant-ChatConsoleFront's
}

#[cfg(not(windows))]
pub fn allow_set_foreground(_: u32) -> bool {
    false
}

/// The top-level windows titled exactly `title`, a minimized one restored,
/// which shows it again where it was, then given the front: a second open of
/// the Settings window is the user's own (the tray, the panel, `chatnotify
/// -Setup`), and a window left behind others would read as nothing
/// happening. Under CHATQ_NOFRONT (the tests) it is restored only. No input.
/// Whether one was found.
#[cfg(windows)]
pub fn restore_titled(title: &str) -> bool {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
    };
    use windows::core::BOOL;
    struct Look {
        want: Vec<u16>,
        found: bool,
        front: bool,
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        // SAFETY: l is the &mut Look below, alive for the whole EnumWindows.
        let look = unsafe { &mut *(l.0 as *mut Look) };
        let mut text = [0u16; 128];
        // SAFETY: the buffer outlives the call, which writes at most its length.
        let len = unsafe { GetWindowTextW(h, &mut text) };
        if len > 0 && text[..len as usize] == look.want[..] {
            look.found = true;
            // SAFETY: a window handle by value; one gone meanwhile is refused.
            unsafe {
                if IsIconic(h).as_bool() {
                    let _ = ShowWindowAsync(h, SW_RESTORE);
                }
                if look.front {
                    let _ = SetForegroundWindow(h); // allow-input-hijack - the user's own second open of the phone window (tray, panel), as the console's bring_forward
                }
            }
        }
        BOOL::from(true)
    }
    let mut look = Look {
        want: title.encode_utf16().collect(),
        found: false,
        front: !std::env::var_os("CHATQ_NOFRONT").is_some_and(|v| !v.is_empty()),
    };
    // SAFETY: the callback reads look only during the call.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut look as *mut Look as isize)) };
    look.found
}

#[cfg(not(windows))]
pub fn restore_titled(_: &str) -> bool {
    false
}

/// Whether a top-level window of process `pid` does not answer: Windows
/// calls it not responding (`IsHungAppWindow`), or a `WM_NULL` sent to its
/// first window is not taken within [PING]. The ping is what catches a
/// thread that is stuck with an empty queue, which Windows counts as
/// "waiting for input" and never as hung: a suspended panel read as fine to
/// `IsHungAppWindow` on Tier 1 D3 and timed out the ping. It waits at most
/// [PING] (`SMTO_ABORTIFHUNG` returns at once for a window Windows already
/// calls hung) and writes nothing, so it answers on a full drive. False for
/// a process with no window.
///
/// Only the windows of the process' UI thread are asked of
/// ([ui_thread]): a worker thread that once touched user32 gets a hidden
/// "Default IME" window it never pumps, which `IsHungAppWindow` calls hung
/// for good - on one PC that ended a healthy panel every 60 s.
#[cfg(windows)]
pub fn process_hung(pid: u32) -> bool {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsHungAppWindow, IsWindow,
        SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_NULL,
    };
    use windows::core::BOOL;
    struct Look {
        pid: u32,
        /// each window of pid: its handle, thread and class
        wins: Vec<(HWND, u32, String)>,
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        // SAFETY: l is the &mut Look below, alive for the whole EnumWindows.
        let look = unsafe { &mut *(l.0 as *mut Look) };
        let mut owner = 0u32;
        // SAFETY: owner outlives the call, which writes one u32 to it; a
        // window gone meanwhile leaves it 0.
        let tid = unsafe { GetWindowThreadProcessId(h, Some(&mut owner)) };
        if owner != look.pid {
            return BOOL::from(true);
        }
        let mut buf = [0u16; 64];
        // SAFETY: buf outlives the call, which writes at most its length.
        let n = unsafe { GetClassNameW(h, &mut buf) }.max(0) as usize;
        look.wins
            .push((h, tid, String::from_utf16_lossy(&buf[..n])));
        BOOL::from(true)
    }
    let mut look = Look {
        pid,
        wins: Vec::new(),
    };
    // SAFETY: the callback reads look only during the call.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut look as *mut Look as isize)) };
    let threads: Vec<(u32, &str)> = look.wins.iter().map(|(_, t, c)| (*t, c.as_str())).collect();
    let Some(ui) = ui_thread(&threads) else {
        return false;
    };
    let mine: Vec<HWND> = look
        .wins
        .iter()
        .filter(|(_, t, _)| *t == ui)
        .map(|(h, ..)| *h)
        .collect();
    // SAFETY: a window handle by value; one gone meanwhile reads false.
    if mine
        .iter()
        .any(|h| unsafe { IsHungAppWindow(*h) }.as_bool())
    {
        return true;
    }
    let h = mine[0];
    // SAFETY: a window handle by value and no result asked for; a window
    // gone meanwhile fails at once, and IsWindow then tells it from a hang.
    let answered = unsafe {
        SendMessageTimeoutW(
            h,
            WM_NULL,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            PING.as_millis() as u32,
            None,
        )
    }
    .0 != 0;
    // SAFETY: as above.
    !answered && unsafe { IsWindow(Some(h)) }.as_bool()
}

/// How long [process_hung]'s ping waits for the panel's window: well over
/// a busy frame (the panel logs 150 ms ones as slow), and short enough for
/// the host's pass.
#[cfg(windows)]
const PING: std::time::Duration = std::time::Duration::from_millis(500);

#[cfg(not(windows))]
pub fn process_hung(_: u32) -> bool {
    false
}

/// The UI thread among a process' windows (thread, class): the thread of
/// its first window that is not an input-method helper, which Windows
/// makes on any thread that touches user32, pumped or not. None when it
/// has no other window.
pub fn ui_thread(wins: &[(u32, &str)]) -> Option<u32> {
    const HELPERS: [&str; 2] = ["IME", "MSCTFIME UI"];
    wins.iter()
        .find(|(_, c)| !HELPERS.contains(c))
        .map(|(t, _)| *t)
}

#[cfg(test)]
mod ui_thread_tests {
    use super::ui_thread;

    /// As seen live: a worker's Default IME window listed before the
    /// panel's own - the panel's thread is the one asked of.
    #[test]
    fn a_workers_ime_window_is_not_the_ui_thread() {
        let wins = [
            (21824, "IME"),
            (6320, "Winit Thread Event Target"),
            (6320, "IME"),
            (6320, "Window Class"),
        ];
        assert_eq!(ui_thread(&wins), Some(6320));
    }

    #[test]
    fn only_helper_windows_is_no_ui_thread() {
        assert_eq!(ui_thread(&[(1, "IME"), (2, "MSCTFIME UI")]), None);
        assert_eq!(ui_thread(&[]), None);
    }
}

#[cfg(all(test, windows))]
mod hung_tests {
    /// This test process has no window to be hung, and no process of that
    /// number is one that is: the answer for both is no.
    #[test]
    fn a_process_with_no_window_is_not_hung() {
        assert!(!super::process_hung(std::process::id()));
        assert!(!super::process_hung(u32::MAX));
    }
}

#[cfg(all(test, windows))]
mod tests {
    use crate::host::console::SETTINGS_TITLE;
    use std::time::Duration;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SW_MINIMIZE, ShowWindow};
    use windows::core::PCWSTR;

    /// Tier 1, by hand: with the Settings window open, it is minimized and
    /// restore_titled brings it back. Ignored in the suite - it changes a
    /// real window on the desk. `cargo test -p chatq-overlay-collect --lib
    /// -- --ignored settings_window_minimized`.
    #[test]
    #[ignore]
    fn settings_window_minimized_is_restored_live() {
        let title: Vec<u16> = SETTINGS_TITLE.encode_utf16().chain([0]).collect();
        // SAFETY: a null class and a NUL-ended title that outlives the call.
        let h = unsafe { FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) }
            .expect("open the Settings window first");
        // SAFETY: a window handle by value; one gone meanwhile reads false.
        let iconic = || unsafe { IsIconic(h) }.as_bool();
        // SAFETY: as above.
        let _ = unsafe { ShowWindow(h, SW_MINIMIZE) };
        std::thread::sleep(Duration::from_millis(500));
        assert!(iconic(), "not minimized");
        assert!(super::restore_titled(SETTINGS_TITLE));
        std::thread::sleep(Duration::from_millis(500));
        assert!(!iconic(), "still minimized");
    }
}
