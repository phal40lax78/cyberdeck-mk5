// The Win32 the settings window and the console share (docs/settings-window-spec.md
// 5.1, 5.4): the dark title bar, the cloak until the first paint, the window
// brought forward, the place the window goes, the height it may grow to, the
// link opened in the browser and the folder picker. Nothing here moves the
// pointer or sends input; the two calls that take the foreground are the user's
// own open of a window (`to_front`, `bring_forward`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use windows::Win32::Foundation::{ERROR_CANCELLED, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, IBindCtx,
};
use windows::Win32::UI::Shell::{
    DefSubclassProc, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS,
    FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
    SetWindowSubclass, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IsIconic, SW_RESTORE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SetForegroundWindow, ShowWindow,
    WM_PAINT,
};
use windows::core::{HRESULT, PCWSTR, w};

use crate::win32;

/// The logical pixels the window leaves free of the work area's height
/// (docs/phone-setup-slint-spec.md 3.3).
const MARGIN: f32 = 24.0;
/// The shortest the window is made, logical pixels.
pub const MIN_HEIGHT: f32 = 360.0;

/// CHATQ_CLOAK: the window stays cloaked after its first paint, drawn and
/// never seen.
static KEEP_CLOAK: AtomicBool = AtomicBool::new(false);
/// Cloaked until the next WM_PAINT has been handled.
static UNCLOAK: AtomicBool = AtomicBool::new(false);

/// The paint hook on the window, before its first show. With `keep_cloak`
/// false, [cloak_until_painted] lifts the cloak once a frame is in; true
/// (CHATQ_CLOAK) keeps it.
pub fn watch(hwnd: HWND, keep_cloak: bool) {
    KEEP_CLOAK.store(keep_cloak, SeqCst);
    unsafe { assert!(SetWindowSubclass(hwnd, Some(proc_), 0x5c0f, 0).as_bool()) };
}

/// Cloaked now, uncloaked after the next paint unless CHATQ_CLOAK says
/// otherwise: meant for just before the show, so the first picture DWM has of
/// the window is a painted one, in the right place.
pub fn cloak_until_painted(hwnd: HWND) {
    UNCLOAK.store(true, SeqCst);
    win32::set_cloak(hwnd, true);
}

unsafe extern "system" fn proc_(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    // winit sends RedrawRequested from inside WM_PAINT and Slint draws there:
    // once it returns the window holds its frame
    if msg == WM_PAINT && UNCLOAK.swap(false, SeqCst) && !KEEP_CLOAK.load(SeqCst) {
        win32::set_cloak(hwnd, false);
    }
    result
}

/// The window given the front on its first show. winit's `with_active` alone
/// is refused by Windows for a process the user's click did not go to; the
/// host grants this process the right first
/// ([start_phone](native/overlay/collect/src/host/console.rs)), so the call
/// is the user's own open, as [bring_forward] is.
pub fn to_front(hwnd: HWND) {
    let _ = unsafe { SetForegroundWindow(hwnd) }; // allow-input-hijack - the user's own open of the window (tray, panel), after the host's grant to this process
}

/// A minimized window restored, and the window given the foreground, for the
/// console's open (the tray, a maximize, the hotkey; after the host's grant)
/// and for a second start that asks for it (Import.cmd, the palette): the user
/// just asked for it, and Windows lets the second process hand the foreground on only
/// for a moment, so this is a best effort that falls back to the taskbar's
/// flash. Under CHATQ_NOFRONT (`nofront`, the tests) nothing asks for the
/// front: a minimized window comes back unactivated, and no foreground is
/// taken.
pub fn bring_forward(hwnd: HWND, nofront: bool) {
    let iconic = unsafe { IsIconic(hwnd).as_bool() };
    if iconic {
        let how = if nofront {
            SW_SHOWNOACTIVATE
        } else {
            SW_RESTORE
        };
        let _ = unsafe { ShowWindow(hwnd, how) };
    }
    if !nofront {
        let _ = unsafe { SetForegroundWindow(hwnd) }; // allow-input-hijack - the user's own open of the window (the tray, a maximize, the hotkey, Import.cmd, the palette), the one window of the process
    }
}

/// The title bar dark or light by the theme (DWMWA_USE_IMMERSIVE_DARK_MODE,
/// 20; 19 before Windows 10 20H1): the frame is Windows', the client is ours.
pub fn dark_title(hwnd: HWND, dark: bool) {
    let value: i32 = i32::from(dark);
    for attr in [20, 19] {
        let ok = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(attr),
                &value as *const i32 as *const _,
                size_of::<i32>() as u32,
            )
        };
        if ok.is_ok() {
            break;
        }
    }
}

/// A Win32 string: UTF-16 and a closing zero.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// `url` in the default browser (B1: the Join site). `ShellExecuteW`, as the
/// skin picker's help link is opened.
pub fn open_url(url: &str) {
    let wide = wide(url);
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// The monitor under the pointer (the first one where there is no pointer):
/// its work area and its scale, 1.0 at 96 dpi.
pub fn screen() -> (RECT, f32) {
    let (x, y) = win32::cursor_now().unwrap_or((0, 0));
    let (work, dpi) = win32::monitor_at(x, y);
    (work, dpi as f32 / 96.0)
}

/// The tallest the window grows, logical pixels: the work area's height less
/// 24, and never under 360.
pub fn height_cap(work: &RECT, scale: f32) -> f32 {
    (((work.bottom - work.top) as f32 / scale) - MARGIN).max(MIN_HEIGHT)
}

/// The window centred on the work area of the monitor under the pointer,
/// kept inside it where it fits.
pub fn centre(hwnd: HWND) {
    let (work, _) = screen();
    let r = win32::window_rect(hwnd);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let x = work.left + ((work.right - work.left) - w) / 2;
    let y = work.top + ((work.bottom - work.top) - h) / 2;
    win32::move_window(hwnd, x.max(work.left), y.max(work.top));
}

/// The folder dialog, shown on the calling thread - a worker's, as the dialog
/// runs a message loop of its own: the folder picked, or None for Cancel.
/// `owner` is the window's HWND (its bits), which the dialog disables while
/// it is up; `title` heads the dialog; `start` is the folder it opens in,
/// where it is one.
pub fn pick_folder(
    owner: Option<isize>,
    title: &str,
    start: &str,
) -> Result<Option<PathBuf>, String> {
    let es = |e: windows::core::Error| e.to_string();
    let title = wide(title);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(es)?;
        let o = d.GetOptions().map_err(es)?;
        d.SetOptions(o | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .map_err(es)?;
        let _ = d.SetTitle(PCWSTR(title.as_ptr()));
        if !start.is_empty() && Path::new(start).is_dir() {
            let start = wide(start);
            if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                PCWSTR(start.as_ptr()),
                None::<&IBindCtx>,
            ) {
                let _ = d.SetFolder(&item);
            }
        }
        if let Err(e) = d.Show(owner.map(|h| HWND(h as *mut _))) {
            if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(None);
            }
            return Err(e.to_string());
        }
        let item = d.GetResult().map_err(es)?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(es)?;
        let s = p.to_string().map_err(|e| e.to_string());
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(Some(PathBuf::from(s?)))
    }
}

/// The file dialog, as [pick_folder]'s: the files picked, none for Cancel.
pub fn pick_files(owner: Option<isize>, title: &str) -> Result<Vec<PathBuf>, String> {
    let es = |e: windows::core::Error| e.to_string();
    let title = wide(title);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(es)?;
        let o = d.GetOptions().map_err(es)?;
        d.SetOptions(o | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)
            .map_err(es)?;
        let _ = d.SetTitle(PCWSTR(title.as_ptr()));
        if let Err(e) = d.Show(owner.map(|h| HWND(h as *mut _))) {
            if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(Vec::new());
            }
            return Err(e.to_string());
        }
        let all = d.GetResults().map_err(es)?;
        let mut out = Vec::new();
        for i in 0..all.GetCount().map_err(es)? {
            let item = all.GetItemAt(i).map_err(es)?;
            let p = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(es)?;
            let s = p.to_string().map_err(|e| e.to_string());
            CoTaskMemFree(Some(p.0 as *const _));
            out.push(PathBuf::from(s?));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(height: i32) -> RECT {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: height,
        }
    }

    #[test]
    fn the_height_cap_is_the_work_area_less_the_margin_and_never_under_the_floor() {
        assert_eq!(height_cap(&work(1040), 1.0), 1016.0);
        // at 150 % the work area is 1040 physical = 693.3 logical
        assert!((height_cap(&work(1040), 1.5) - (1040.0 / 1.5 - 24.0)).abs() < 0.01);
        assert_eq!(height_cap(&work(300), 1.0), MIN_HEIGHT);
    }

    #[test]
    fn a_win32_string_is_utf16_with_its_zero() {
        assert_eq!(wide("a가"), vec![0x61, 0xac00, 0]);
    }
}
