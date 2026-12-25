//! The console spike's Win32: the clipboard in Get-ChatConsoleClipboard's
//! order, the folder dialog, the window's opacity, a timer on each paint,
//! a pretended scale change, and the time since this process was started.
//! Nothing here moves the pointer, sends input or takes the foreground.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering::SeqCst};
use std::time::Instant;

use windows::Win32::Foundation::{
    COLORREF, ERROR_CANCELLED, FILETIME, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_BITMAP, CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId, GetProcessTimes};
use windows::Win32::UI::Shell::{
    DefSubclassProc, DragQueryFileW, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, HDROP,
    IFileOpenDialog, SIGDN_FILESYSPATH, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetClassNameW, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, LWA_ALPHA, PostMessageW, STYLESTRUCT, SendMessageW,
    SetLayeredWindowAttributes, SetWindowLongPtrW, WM_CLOSE, WM_DPICHANGED, WM_PAINT,
    WM_STYLECHANGING, WS_EX_LAYERED,
};
use windows::core::{BOOL, HRESULT, w};

/// A format a paste may bring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fmt {
    Files,
    Text,
    Png,
    Bitmap,
}

/// What a paste takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paste {
    Files,
    /// the box pastes it itself
    Text,
    Png,
    Bitmap,
    Nothing,
}

/// `Get-ChatConsoleClipboard` (src/console.ps1, gone at C5)'s order: files copied in
/// Explorer; then text, which wins over a picture since cells copied from
/// Excel bring a picture of themselves along; then a PNG as the Snipping
/// Tool writes it; then a bitmap.
pub fn paste_kind(has: impl Fn(Fmt) -> bool) -> Paste {
    if has(Fmt::Files) {
        Paste::Files
    } else if has(Fmt::Text) {
        Paste::Text
    } else if has(Fmt::Png) {
        Paste::Png
    } else if has(Fmt::Bitmap) {
        Paste::Bitmap
    } else {
        Paste::Nothing
    }
}

/// The clipboard as a paste reads it.
pub enum Clip {
    Files(Vec<PathBuf>),
    /// the file's bytes, and its extension
    Image(Vec<u8>, &'static str),
    Text,
    Nothing,
}

/// The clipboard read, opened by `owner`. Read only: nothing is put on it.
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
        Fmt::Files => avail(CF_HDROP.0 as u32),
        Fmt::Text => avail(CF_UNICODETEXT.0 as u32),
        Fmt::Png => png != 0 && avail(png),
        Fmt::Bitmap => {
            avail(CF_DIB.0 as u32) || avail(CF_DIBV5.0 as u32) || avail(CF_BITMAP.0 as u32)
        }
    });
    let data =
        |f: u32| unsafe { GetClipboardData(f).map_err(|e| format!("GetClipboardData: {e}")) };
    match kind {
        Paste::Files => {
            let drop = HDROP(data(CF_HDROP.0 as u32)?.0);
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
        Paste::Png => Ok(Clip::Image(global_bytes(data(png)?)?, "png")),
        // CF_DIB, which Windows makes from a CF_BITMAP or a CF_DIBV5 itself
        Paste::Bitmap => Ok(Clip::Image(
            bmp_file(&global_bytes(data(CF_DIB.0 as u32)?)?),
            "bmp",
        )),
        Paste::Text => Ok(Clip::Text),
        Paste::Nothing => Ok(Clip::Nothing),
    }
}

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

/// A packed DIB as a .bmp file: the 14-byte file header put before it.
pub fn bmp_file(dib: &[u8]) -> Vec<u8> {
    let u32_at = |i: usize| {
        dib.get(i..i + 4)
            .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let header = u32_at(0);
    let bits = dib
        .get(14..16)
        .map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    let used = u32_at(32);
    let mut table = if bits <= 8 {
        4 * if used == 0 { 1u32 << bits } else { used }
    } else {
        4 * used
    };
    // BI_BITFIELDS after a 40-byte header: three masks
    if u32_at(16) == 3 && header == 40 {
        table += 12;
    }
    let mut out = Vec::with_capacity(14 + dib.len());
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(14 + dib.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(14 + header + table).to_le_bytes());
    out.extend_from_slice(dib);
    out
}

/// The folder dialog, shown on the calling thread (a worker of the
/// spike's): the folder picked, or None for Cancel. `owner` is the HWND's
/// bits, None for a dialog owned by nothing.
pub fn pick_folder(owner: Option<isize>) -> Result<Option<PathBuf>, String> {
    let es = |e: windows::core::Error| e.to_string();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(es)?;
        let o = d.GetOptions().map_err(es)?;
        d.SetOptions(o | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
            .map_err(es)?;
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

/// This process's top-level dialogs (class #32770): the folder dialog.
pub fn our_dialogs() -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let found = unsafe { &mut *(l.0 as *mut Vec<isize>) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        if pid == unsafe { GetCurrentProcessId() } {
            let mut buf = [0u16; 64];
            let n = unsafe { GetClassNameW(h, &mut buf) } as usize;
            if String::from_utf16_lossy(&buf[..n]) == "#32770" {
                found.push(h.0 as isize);
            }
        }
        BOOL(1)
    }
    let mut found: Vec<isize> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize));
    }
    found.into_iter().map(|h| HWND(h as *mut _)).collect()
}

/// WM_CLOSE posted: the dialog ends as by its Cancel.
pub fn post_close(h: HWND) {
    unsafe {
        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

pub fn window_rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    r
}

static ALPHA: AtomicU8 = AtomicU8::new(255);
static LAYERED_FIXES: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// Each WM_PAINT's time inside Slint's drawing, ms.
    static PAINT_MS: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
    /// Spawn to the end of the first paint, ms.
    static FIRST_PAINT: Cell<Option<f64>> = const { Cell::new(None) };
}

/// The paint timer and the layered guard on the window, before its show.
pub fn watch(hwnd: HWND) {
    unsafe { assert!(SetWindowSubclass(hwnd, Some(proc_), 0x5c0e, 0).as_bool()) };
}

unsafe extern "system" fn proc_(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    if msg == WM_PAINT {
        let t = Instant::now();
        let r = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        PAINT_MS.with(|p| p.borrow_mut().push(ms));
        if FIRST_PAINT.get().is_none() {
            FIRST_PAINT.set(Some(since_spawn_ms()));
        }
        return r;
    }
    // winit rewrites GWL_EXSTYLE from its own flags, which have no
    // WS_EX_LAYERED here: kept while the window is see-through
    if msg == WM_STYLECHANGING && wparam.0 as i32 == GWL_EXSTYLE.0 && ALPHA.load(SeqCst) < 255 {
        let s = unsafe { &mut *(lparam.0 as *mut STYLESTRUCT) };
        if s.styleNew & WS_EX_LAYERED.0 == 0 {
            s.styleNew |= WS_EX_LAYERED.0;
            LAYERED_FIXES.fetch_add(1, SeqCst);
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// The paint times since the last call, ms.
pub fn take_paints() -> Vec<f64> {
    PAINT_MS.with(|p| std::mem::take(&mut *p.borrow_mut()))
}

pub fn first_paint_ms() -> Option<f64> {
    FIRST_PAINT.get()
}

/// The window's opacity, 255 opaque, by LWA_ALPHA on a layered window.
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

pub fn layered_fixes() -> u32 {
    LAYERED_FIXES.load(SeqCst)
}

pub fn is_layered(hwnd: HWND) -> bool {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0 != 0 }
}

/// WM_DPICHANGED from `from` to `to`, with the rect Windows would suggest:
/// the window's own, scaled. Only winit and Slint hear of it.
pub fn pretend_dpi(hwnd: HWND, from: u32, to: u32) {
    let r = window_rect(hwnd);
    let scale = |v: i32| (v as i64 * to as i64 / from as i64) as i32;
    let s = RECT {
        left: r.left,
        top: r.top,
        right: r.left + scale(r.right - r.left),
        bottom: r.top + scale(r.bottom - r.top),
    };
    unsafe {
        SendMessageW(
            hwnd,
            WM_DPICHANGED,
            Some(WPARAM((to | to << 16) as usize)),
            Some(LPARAM(&s as *const RECT as isize)),
        );
    }
}

/// From this process's creation to now, ms: what a spawn-to-frame
/// figure counts from.
pub fn since_spawn_ms() -> f64 {
    let ticks = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    let (mut c, mut e, mut k, mut u) = Default::default();
    unsafe {
        if GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u).is_err() {
            return f64::NAN;
        }
        let now = GetSystemTimeAsFileTime();
        ticks(now).saturating_sub(ticks(c)) as f64 / 10_000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(has: &[Fmt]) -> Paste {
        paste_kind(|f| has.contains(&f))
    }

    #[test]
    fn the_clipboard_is_read_in_the_wpf_consoles_order() {
        // Explorer's copy: a file list, no text
        assert_eq!(kind(&[Fmt::Files]), Paste::Files);
        // the Snipping Tool: a PNG and the bitmap
        assert_eq!(kind(&[Fmt::Png, Fmt::Bitmap]), Paste::Png);
        // a bitmap alone (Print Screen)
        assert_eq!(kind(&[Fmt::Bitmap]), Paste::Bitmap);
        // Excel's cells: text and a picture of them; text wins
        assert_eq!(kind(&[Fmt::Text, Fmt::Bitmap, Fmt::Png]), Paste::Text);
        // files win over anything
        assert_eq!(kind(&[Fmt::Text, Fmt::Files, Fmt::Png]), Paste::Files);
        assert_eq!(kind(&[]), Paste::Nothing);
    }

    #[test]
    fn a_dib_gets_a_file_header_that_points_past_its_table() {
        // 40-byte header, 32 bits, BI_RGB, 1x1
        let mut dib = vec![0u8; 44];
        dib[0] = 40;
        dib[14] = 32;
        let bmp = bmp_file(&dib);
        assert_eq!(&bmp[..2], b"BM");
        assert_eq!(u32::from_le_bytes(bmp[2..6].try_into().unwrap()), 58);
        assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 54);
        // BI_BITFIELDS: three masks after the header
        dib[16] = 3;
        assert_eq!(
            u32::from_le_bytes(bmp_file(&dib)[10..14].try_into().unwrap()),
            66
        );
        // 8 bits, palette of 256
        dib[16] = 0;
        dib[14] = 8;
        assert_eq!(
            u32::from_le_bytes(bmp_file(&dib)[10..14].try_into().unwrap()),
            54 + 1024
        );
    }
}
