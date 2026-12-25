// The terminal a chat runs in, brought to the front by a click on its row:
// its window, and in Windows Terminal its tab. A Mac has mac/terminal.rs in
// its place.
//
// The window is asked of the console itself: its own window under the old
// console host, and under Windows Terminal a hidden one that the terminal's
// window owns. A process has one console, and a Ctrl+C typed there would end
// every process on it, so this exe is run again to look (`--console-of`), and
// the panel never joins one.

use std::io::Write;
use std::os::windows::io::AsHandle;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Console::{
    AttachConsole, FreeConsole, GetConsoleTitleW, GetConsoleWindow,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationSelectionItemPattern,
    TreeScope_Descendants, UIA_ControlTypePropertyId, UIA_SelectionItemPatternId,
    UIA_TabItemControlTypeId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOTOWNER, GetAncestor, GetClassNameW, IsWindowVisible,
};

use crate::{open, selflog, termpick};

/// Windows Terminal's window class.
const WINDOWS_TERMINAL: &str = "CASCADIA_HOSTING_WINDOW_CLASS";

/// The terminal of the first of `pids` that has one, shown: its tab picked,
/// its window raised as [open::raise] does. `was_front` is the window in
/// front at the click. False where none has a window of its own, as one in
/// VS Code's terminal has not. Called off the UI thread.
pub fn show(pids: &[i32], was_front: isize) -> bool {
    if open::nofront() {
        return false;
    }
    let Some((h, title)) = pids.iter().find_map(|&p| console_of(p)) else {
        return false;
    };
    let tab = (class_of(h) == WINDOWS_TERMINAL).then(|| match pick_tab(h, &title) {
        Ok(true) => "its tab picked",
        Ok(false) => "no one tab of its title",
        Err(_) => "its tabs could not be read",
    });
    let r = open::raise(h, was_front);
    // never the title: a chat's
    selflog::line(&format!(
        "open: its terminal to the front: {}{}{}",
        if r.front { "in front" } else { "still behind" },
        tab.map(|t| format!(", {t}")).unwrap_or_default(),
        r.why.map(|w| format!(" - {w}")).unwrap_or_default(),
    ));
    true
}

/// The visible window that shows `pid`'s console, and the console's title.
fn console_of(pid: i32) -> Option<(isize, String)> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = Command::new(std::env::current_exe().ok()?)
        .args([ARG, &pid.to_string()])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let (h, title) = text.split_once('\n')?;
    let h: isize = h.parse().ok()?;
    // SAFETY: only asked about; a window that is gone is not visible.
    (h != 0 && unsafe { IsWindowVisible(HWND(h as *mut _)) }.as_bool())
        .then(|| (h, title.to_string()))
}

/// `--console-of <pid>`: the look at one console, in a process of its own.
pub const ARG: &str = "--console-of";

/// The run of [ARG]: joins `pid`'s console, prints its window and its title,
/// and ends. Nothing is printed where there is no such console, or it is an
/// administrator's.
pub fn look(pid: &str) {
    let Ok(pid) = pid.parse::<u32>() else { return };
    // joining a console may replace the standard handles, so ours is kept
    let Ok(out) = std::io::stdout().as_handle().try_clone_to_owned() else {
        return;
    };
    let mut title = [0u16; 1024];
    // SAFETY: plain calls about this process's own console; title is ours.
    let (h, len) = unsafe {
        let _ = FreeConsole();
        if AttachConsole(pid).is_err() {
            return;
        }
        let own = GetConsoleWindow();
        let len = GetConsoleTitleW(&mut title) as usize;
        let root = GetAncestor(own, GA_ROOTOWNER);
        let _ = FreeConsole();
        (if root.is_invalid() { own } else { root }, len)
    };
    let title = String::from_utf16_lossy(&title[..len.min(title.len())]);
    let _ = write!(std::fs::File::from(out), "{}\n{title}", h.0 as isize);
}

fn class_of(h: isize) -> String {
    let mut buf = [0u16; 64];
    // SAFETY: buf is ours.
    let n = unsafe { GetClassNameW(HWND(h as *mut _), &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The tab titled `title` picked in the Windows Terminal window `h`, through
/// UI Automation: no key, no mouse. False where no one tab is.
fn pick_tab(h: isize, title: &str) -> windows::core::Result<bool> {
    /// COM on this thread, let go of after everything made with it.
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: made only once CoInitializeEx has worked here.
            unsafe { CoUninitialize() }
        }
    }
    // SAFETY: COM calls on this thread's own objects.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _com = Com;
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let is_tab = ui.CreatePropertyCondition(
            UIA_ControlTypePropertyId,
            &VARIANT::from(UIA_TabItemControlTypeId.0),
        )?;
        let found = ui
            .ElementFromHandle(HWND(h as *mut _))?
            .FindAll(TreeScope_Descendants, &is_tab)?;
        let tabs = (0..found.Length()?)
            .map(|i| found.GetElement(i))
            .collect::<windows::core::Result<Vec<IUIAutomationElement>>>()?;
        let names: Vec<String> = tabs
            .iter()
            .map(|t| t.CurrentName().map(|n| n.to_string()).unwrap_or_default())
            .collect();
        let Some(at) = termpick::tab_of(&names, title) else {
            return Ok(false);
        };
        tabs[at]
            .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?
            .Select()?;
        Ok(true)
    }
}
