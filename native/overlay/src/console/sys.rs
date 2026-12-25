// The console's Win32 (docs/console-slint-spec.md 3.5, 3.6, 7): whether the
// host is still there, the window's paint count, its alpha, the styles of a
// tool window, the edge that resizes it, the height a box asks for, a note
// when the screens change and the clipboard. What every window process
// shares - the cloak until the first paint, the window brought forward and the
// folder picker - is kit::sys. Every call that touches Windows sits in one of
// the two, so the rest of `console` stays platform-neutral. Nothing here moves
// the pointer or sends input, and nothing here takes the foreground.

// Win32's clean-up and window calls (close, unlock, enumerate, move, opacity):
// there is nothing to do about a failure, and none is a click's answer
#![cfg_attr(
    not(test),
    expect(
        clippy::let_underscore_must_use,
        reason = "Win32 calls with nothing to do on a failure"
    )
)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU32, AtomicU64, Ordering::SeqCst};

use windows::Win32::Foundation::{
    COLORREF, CloseHandle, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, HGLOBAL, HWND, LPARAM,
    LRESULT, RECT, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_BITMAP, CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_SYNCHRONIZE,
    WaitForSingleObject,
};
use windows::Win32::UI::Shell::{DefSubclassProc, DragQueryFileW, HDROP, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetClassNameW, GetLayeredWindowAttributes, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, HTCLIENT, HTLEFT, HTRIGHT, IsIconic, IsZoomed,
    LWA_ALPHA, MINMAXINFO, PostMessageW, SPI_SETWORKAREA, STYLESTRUCT, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetLayeredWindowAttributes,
    SetWindowLongPtrW, SetWindowPos, WINDOWPOS, WM_CLOSE, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_EXITSIZEMOVE, WM_GETMINMAXINFO, WM_NCHITTEST, WM_PAINT, WM_SETTINGCHANGE, WM_STYLECHANGING,
    WM_WINDOWPOSCHANGING, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, HRESULT, w};

use super::clip::{Clip, Fmt, Paste, paste_kind};
use crate::win32;

/// Whether the process `pid` is still there: the WPF console's `Start-ChatConsoleHost` asked by
/// `Get-Process -Id`. One that cannot be opened for a reason other than "no
/// such process" (access denied) is there all the same. A process that has
/// ended but is held open by someone's handle opens, and is told by its
/// signalled handle.
pub fn process_alive(pid: u32) -> bool {
    unsafe {
        match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(h) => {
                let ended = WaitForSingleObject(h, 0) == WAIT_OBJECT_0;
                let _ = CloseHandle(h);
                !ended
            }
            Err(e) => e.code() != HRESULT::from_win32(ERROR_INVALID_PARAMETER.0),
        }
    }
}

/// The window in front, as the console's `key` asks (3.5): its own HWND.
pub fn in_front(hwnd: HWND) -> bool {
    win32::foreground() == hwnd
}

/// What a paste finds on the real clipboard, opened by `owner` and read
/// only - nothing is put on it (`Get-ChatConsoleClipboard`):
/// the order is [paste_kind]'s, files as `CF_HDROP`, a PNG as the registered
/// format `PNG` (the Snipping Tool's), a bitmap as `CF_DIB`, which Windows
/// makes from a `CF_BITMAP` or a `CF_DIBV5` itself. Text is not read: the box
/// pastes it.
pub fn read_clipboard(owner: HWND) -> Result<Clip, String> {
    unsafe {
        OpenClipboard(Some(owner)).map_err(|e| format!("OpenClipboard: {e}"))?;
        let r = read_open();
        let _ = CloseClipboard();
        r
    }
}

unsafe fn read_open() -> Result<Clip, String> {
    let png = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    let avail = |f: u32| unsafe { IsClipboardFormatAvailable(f).is_ok() };
    let kind = paste_kind(|f| match f {
        Fmt::Files => avail(u32::from(CF_HDROP.0)),
        Fmt::Text => avail(u32::from(CF_UNICODETEXT.0)),
        Fmt::Png => png != 0 && avail(png),
        Fmt::Bitmap => {
            avail(u32::from(CF_DIB.0))
                || avail(u32::from(CF_DIBV5.0))
                || avail(u32::from(CF_BITMAP.0))
        }
    });
    let data =
        |f: u32| unsafe { GetClipboardData(f).map_err(|e| format!("GetClipboardData: {e}")) };
    match kind {
        Paste::Files => {
            let drop = HDROP(data(u32::from(CF_HDROP.0))?.0);
            let n = unsafe { DragQueryFileW(drop, u32::MAX, None) };
            let mut files = Vec::new();
            for i in 0..n {
                let len = unsafe { DragQueryFileW(drop, i, None) } as usize;
                let mut buf = vec![0u16; len + 1];
                unsafe { DragQueryFileW(drop, i, Some(&mut buf)) };
                files.push(PathBuf::from(String::from_utf16_lossy(&buf[..len])));
            }
            Ok(Clip::Files(files))
        }
        Paste::Png => Ok(Clip::Png(global_bytes(data(png)?)?)),
        Paste::Bitmap => Ok(Clip::Dib(global_bytes(data(u32::from(CF_DIB.0))?)?)),
        Paste::Text => Ok(Clip::Text),
        Paste::Nothing => Ok(Clip::Nothing),
    }
}

/// A clipboard handle's bytes, copied out while it is locked.
fn global_bytes(h: HANDLE) -> Result<Vec<u8>, String> {
    let g = HGLOBAL(h.0);
    unsafe {
        let p = GlobalLock(g) as *const u8;
        if p.is_null() {
            return Err("GlobalLock: null".into());
        }
        let bytes = std::slice::from_raw_parts(p, GlobalSize(g)).to_vec();
        let _ = GlobalUnlock(g);
        Ok(bytes)
    }
}

/// WM_CLOSE posted to this process's top-level dialogs (class #32770: the
/// folder dialog is its only one): the dialog ends as by its Cancel. The end
/// of stdin asks it, so the console that goes takes its dialog with it (4.6).
pub fn close_dialogs() {
    unsafe extern "system" fn each(h: HWND, _: LPARAM) -> BOOL {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        if pid == unsafe { GetCurrentProcessId() } {
            let mut buf = [0u16; 64];
            let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
            if String::from_utf16_lossy(&buf[..n]) == "#32770" {
                let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
        }
        BOOL(1)
    }
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(0));
    }
}

static PAINTS: AtomicU32 = AtomicU32::new(0);
/// Spawn to the end of the first paint, ms, as f64 bits; NaN until then.
static FIRST_PAINT: AtomicU64 = AtomicU64::new(0x7ff8_0000_0000_0000);

/// The console's hook on its window, before its first show: the first
/// paint's time, the style guard, the edge's hit test, the width's limits, the
/// height asked for, and the notes of a resize's end and a screen change. The
/// cloak until that paint is [crate::kit::sys::watch]'s own hook, installed
/// after this one. Not [win32::make_overlay]'s guard: that one makes a
/// no-activate window, and a click must give the console the keyboard.
pub fn watch(hwnd: HWND) {
    unsafe { assert!(SetWindowSubclass(hwnd, Some(proc_), 0x5c0e, 0).as_bool()) };
}

/// The window's alpha (255 opaque) as last set, for the style guard.
static ALPHA: AtomicU8 = AtomicU8::new(255);
/// The resize strip in screen pixels, 0 for none (not yet placed), and whether
/// it is the left edge: what the `WM_NCHITTEST` answer reads.
static STRIP: AtomicI32 = AtomicI32::new(0);
static LEFT: AtomicBool = AtomicBool::new(true);
/// The least and the most width, screen pixels, 0 for none.
static MIN_W: AtomicI32 = AtomicI32::new(0);
static MAX_W: AtomicI32 = AtomicI32::new(0);
/// The height the box or form that is up needs, screen pixels, 0 for none.
static NEED: AtomicI32 = AtomicI32::new(0);
/// A resize or a move by hand has ended since [take_resized] last asked.
static RESIZED: AtomicBool = AtomicBool::new(false);
/// A WM_DPICHANGED, WM_DISPLAYCHANGE or work-area change came to the window
/// since [screen_changed] last asked.
static SCREEN: AtomicBool = AtomicBool::new(false);

/// The resize strip along the outer edge: `strip` screen pixels wide, on the
/// window's `left` or its right ([super::frame::edge_hit]). The subclass
/// answers `HTLEFT` or `HTRIGHT` there, and Windows runs the resize and shows
/// its cursor.
pub fn set_edge(left: bool, strip: i32) {
    LEFT.store(left, SeqCst);
    STRIP.store(strip, SeqCst);
}

/// The widths a resize may give, screen pixels.
pub fn set_widths(min: i32, max: i32) {
    MIN_W.store(min, SeqCst);
    MAX_W.store(max, SeqCst);
}

/// The height needed from now on, screen pixels, 0 for none: any size the
/// window is given after it - the panel's own moves too - is raised to it
/// ([super::frame::raised]).
pub fn set_need(px: i32) {
    NEED.store(px, SeqCst);
}

/// Whether a resize by hand has ended since the last ask.
pub fn take_resized() -> bool {
    RESIZED.swap(false, SeqCst)
}

/// A tool window's extended style: off the taskbar and Alt+Tab, and, unlike an
/// overlay window's, one a click still activates.
fn tool_style(ex: u32) -> u32 {
    (ex | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0
}

/// The window made a tool window; [watch]'s guard keeps it one through winit's
/// rewrites of the style.
pub fn make_tool(hwnd: HWND) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, tool_style(ex as u32) as isize);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// The window's opacity, 255 opaque, by LWA_ALPHA on a layered window
/// ([win32::layered_opaque]'s pattern). winit rewrites GWL_EXSTYLE from its
/// own flags, which have no WS_EX_LAYERED: the subclass keeps it while the
/// window is see-through.
pub fn set_alpha(hwnd: HWND, alpha: u8) {
    ALPHA.store(alpha, SeqCst);
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if ex as u32 & WS_EX_LAYERED.0 == 0 {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        }
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
    }
}

/// Whether the window is in its normal state: not minimized, not maximized by
/// Windows (a size read from one is not the size to keep).
// Deferred: DEFERRED.md "Windows' own maximize on the console"
pub fn normal(hwnd: HWND) -> bool {
    unsafe { !IsIconic(hwnd).as_bool() && !IsZoomed(hwnd).as_bool() }
}

/// The alpha Windows has for the window: what it was last given, 255 while
/// it is not layered.
pub fn alpha_of(hwnd: HWND) -> u8 {
    let mut a = 255u8;
    let _ = unsafe { GetLayeredWindowAttributes(hwnd, None, Some(&mut a), None) };
    a
}

/// Whether a screen change - a window's DPI, the monitors, the work area -
/// has come since the last ask. [win32::on_screen_change] hears the windows
/// under win32's own guard; the console's is its own (`watch`), so it keeps
/// its own note, which the shell reads on its timer: the message handler
/// only notes, as that one asks of its callers.
pub fn screen_changed() -> bool {
    SCREEN.swap(false, SeqCst)
}

/// What `WM_NCHITTEST` answers at (x, y) in the window's own pixels: sent to
/// the window as a message, never as input, so a test asks the hit rule of
/// the real window procedure.
pub fn hit_test(hwnd: HWND, x: i32, y: i32) -> isize {
    let mut r = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut r) }.is_err() {
        return 0;
    }
    let (sx, sy) = (r.left + x, r.top + y);
    let lparam = LPARAM((((sy & 0xFFFF) << 16) | (sx & 0xFFFF)) as isize);
    unsafe { SendMessageW(hwnd, WM_NCHITTEST, None, Some(lparam)) }.0
}

unsafe extern "system" fn proc_(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_STYLECHANGING && wparam.0 as i32 == GWL_EXSTYLE.0 {
        let s = unsafe { &mut *(lparam.0 as *mut STYLESTRUCT) };
        s.styleNew = tool_style(s.styleNew);
        if ALPHA.load(SeqCst) < 255 {
            s.styleNew |= WS_EX_LAYERED.0;
        }
    }
    let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    // the last word on a size, after winit's and Windows' own
    if msg == WM_WINDOWPOSCHANGING {
        unsafe { raise(hwnd, &mut *(lparam.0 as *mut WINDOWPOS)) };
    }
    if msg == WM_GETMINMAXINFO {
        let m = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
        let (min, max) = (MIN_W.load(SeqCst), MAX_W.load(SeqCst));
        if max > 0 {
            m.ptMinTrackSize.x = min;
            m.ptMaxTrackSize.x = max;
        }
    }
    if msg == WM_EXITSIZEMOVE {
        RESIZED.store(true, SeqCst);
    }
    // Deferred: DEFERRED.md "Resizing the console from every edge"
    if msg == WM_NCHITTEST && result.0 == HTCLIENT as isize {
        // winit takes the frame off in WM_NCCALCSIZE: the client is the whole
        // window, so every point is HTCLIENT and the strip's is ours to claim
        let strip = STRIP.load(SeqCst);
        let mut r = RECT::default();
        if strip > 0 && unsafe { GetWindowRect(hwnd, &mut r) }.is_ok() {
            let x = i32::from(lparam.0 as i16) - r.left;
            let left = LEFT.load(SeqCst);
            if super::frame::edge_hit(r.right - r.left, x, strip, left) {
                return LRESULT(if left { HTLEFT } else { HTRIGHT } as isize);
            }
        }
    }
    if msg == WM_DPICHANGED
        || msg == WM_DISPLAYCHANGE
        || (msg == WM_SETTINGCHANGE && wparam.0 == SPI_SETWORKAREA.0 as usize)
    {
        SCREEN.store(true, SeqCst);
    }
    // winit sends RedrawRequested from inside WM_PAINT and Slint draws there:
    // once it returns the window holds its frame
    if msg == WM_PAINT && PAINTS.fetch_add(1, SeqCst) == 0 {
        FIRST_PAINT.store(since_spawn_ms().to_bits(), SeqCst);
    }
    result
}

/// A size being given that is under the height needed, raised to it inside the
/// work area of the screen it goes to. A move alone, and a minimized window,
/// are left as asked.
unsafe fn raise(hwnd: HWND, pos: &mut WINDOWPOS) {
    let need = NEED.load(SeqCst);
    if need <= 0 || pos.flags.contains(SWP_NOSIZE) || unsafe { IsIconic(hwnd) }.as_bool() {
        return;
    }
    let (mut x, mut y) = (pos.x, pos.y);
    if pos.flags.contains(SWP_NOMOVE) {
        let mut r = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut r) }.is_err() {
            return;
        }
        (x, y) = (r.left, r.top);
    }
    let (work, _) = win32::monitor_at(x + pos.cx / 2, y);
    let (y, h) = super::frame::raised(y, pos.cy, need, work.top, work.bottom);
    if h != pos.cy {
        (pos.x, pos.y, pos.cy) = (x, y, h);
        pos.flags &= !SWP_NOMOVE;
    }
}

/// WM_PAINTs handled so far.
pub fn paints() -> u32 {
    PAINTS.load(SeqCst)
}

/// Spawn to the end of the first paint, ms.
pub fn first_paint_ms() -> Option<f64> {
    Some(f64::from_bits(FIRST_PAINT.load(SeqCst))).filter(|v| !v.is_nan())
}

/// From this process's creation to now, ms: what a spawn-to-frame figure
/// counts from (the spike's P9).
fn since_spawn_ms() -> f64 {
    let ticks = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    let (mut c, mut e, mut k, mut u) = Default::default();
    unsafe {
        if GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u).is_err() {
            return f64::NAN;
        }
        ticks(GetSystemTimeAsFileTime()).saturating_sub(ticks(c)) as f64 / 10_000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hook on a real window that is never shown: its styles stay a tool
    /// window's through a rewrite, its outer edge answers for the resize, its
    /// width keeps to the limits, and a size under the height needed is raised
    /// inside the work area. The statics are the console's own, so this test
    /// is the one that sets them.
    #[test]
    fn the_hook_keeps_a_tool_window_its_edge_its_widths_and_the_height_needed() {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_STYLE, WS_POPUP, WS_THICKFRAME,
        };
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_APPWINDOW,
                w!("STATIC"),
                w!(""),
                // SS_NOTIFY: a static control without it lets the mouse
                // through (HTTRANSPARENT), and the strip is claimed from the
                // client
                WS_POPUP | WS_THICKFRAME | WINDOW_STYLE(0x100),
                0,
                0,
                400,
                300,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        watch(hwnd);
        make_tool(hwnd);
        let ex = || unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
        let tool = |ex: u32| ex & WS_EX_TOOLWINDOW.0 != 0 && ex & WS_EX_APPWINDOW.0 == 0;
        assert!(tool(ex()));
        // winit writing its own flags over the style
        unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, WS_EX_APPWINDOW.0 as isize) };
        assert!(tool(ex()), "{:#x}", ex());
        let size = |x: i32, y: i32, w: i32, h: i32| {
            unsafe { SetWindowPos(hwnd, None, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER) }.unwrap();
            let r = win32::window_rect(hwnd);
            (r.left, r.top, r.right - r.left, r.bottom - r.top)
        };
        let work = win32::work_area();
        let (l, t) = (work.left, work.top);
        assert_eq!(size(l, t, 400, 300), (l, t, 400, 300));
        set_widths(340, 640);
        assert_eq!(size(l, t, 900, 300).2, 640);
        assert_eq!(size(l, t, 100, 300).2, 340);
        set_edge(true, 6);
        assert_eq!(hit_test(hwnd, 2, 100), HTLEFT as isize);
        assert_ne!(hit_test(hwnd, 338, 100), HTRIGHT as isize);
        set_edge(false, 6);
        assert_eq!(hit_test(hwnd, 338, 100), HTRIGHT as isize);
        assert_ne!(hit_test(hwnd, 2, 100), HTLEFT as isize);
        set_need(500);
        assert_eq!(size(l, t + 10, 400, 160), (l, t + 10, 400, 500));
        // near the foot it moves up to keep the height
        let low = work.bottom - 160;
        assert_eq!(size(l, low, 400, 160), (l, work.bottom - 500, 400, 500));
        set_need(0);
        assert_eq!(size(l, t, 400, 160), (l, t, 400, 160));
        unsafe { DestroyWindow(hwnd) }.unwrap();
    }

    #[test]
    fn this_process_is_there_and_a_number_no_process_has_is_not() {
        assert!(process_alive(std::process::id()));
        // process ids are multiples of 4 and stay far under this
        assert!(!process_alive(0x7fff_fff1));
    }
}
