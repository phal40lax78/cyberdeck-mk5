// The Mac twin of console/sys.rs, the console's system calls. What differs:
// the window has no procedure of ours to hook, so no paint is counted, no end
// of a resize is noted (the width is saved as the console goes) and no screen
// change either (window.rs sees a changed work area by itself). Resizing by an
// edge is winit's, held to the widths by the window's own size limits. A box
// that needs more height grows the window after the fact, and there is no
// dialog of this process to close (osascript's run in their own).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSFloatingWindowLevel, NSPasteboard, NSPasteboardType,
    NSPasteboardTypeFileURL, NSPasteboardTypePNG, NSPasteboardTypeString, NSPasteboardTypeTIFF,
    NSWindowCollectionBehavior,
};
use objc2_foundation::{NSDictionary, NSSize, NSURL};

use super::clip::{Clip, Fmt, Paste, paste_kind};
use crate::win32::{self, HWND, RECT};

/// Whether the process `pid` is still there: signal 0 reaches it, or is only
/// not allowed to. 0 and numbers past a pid's range name no process (and to
/// `kill` they would mean a group of them).
pub fn process_alive(pid: u32) -> bool {
    let Some(pid) = libc::pid_t::try_from(pid).ok().filter(|p| *p > 0) else {
        return false;
    };
    // SAFETY: signal 0 sends nothing, it only asks.
    let sent = unsafe { libc::kill(pid, 0) };
    sent == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// The window in front, as the console's `key` asks (3.5): its own HWND.
pub fn in_front(hwnd: HWND) -> bool {
    win32::foreground() == hwnd
}

/// What a paste finds on the general pasteboard, read only, in [paste_kind]'s
/// order: files copied in Finder, then text (left to the box), then a PNG,
/// then a TIFF, which is made a PNG here. A pasteboard needs no owner.
pub fn read_clipboard(_owner: HWND) -> Result<Clip, String> {
    let board = NSPasteboard::generalPasteboard();
    // Finder names each file by a URL, sometimes one by number: filePathURL
    // makes a path of either
    let mut files = Vec::new();
    if let Some(items) = board.pasteboardItems() {
        for item in items.iter() {
            // SAFETY: AppKit's constant, set before any of our code runs.
            let url = item.stringForType(unsafe { NSPasteboardTypeFileURL });
            let path = url
                .and_then(|s| NSURL::URLWithString(&s))
                .and_then(|u| u.filePathURL())
                .and_then(|u| u.path());
            if let Some(p) = path {
                files.push(PathBuf::from(p.to_string()));
            }
        }
    }
    let types = board.types();
    let has = |t: &NSPasteboardType| {
        types
            .as_ref()
            .is_some_and(|a| a.iter().any(|x| x.isEqualToString(t)))
    };
    let data = |t: &NSPasteboardType| {
        board
            .dataForType(t)
            .ok_or_else(|| format!("the pasteboard gave no {t}"))
    };
    // SAFETY: AppKit's constants, set before any of our code runs.
    let (text, png, tiff) = unsafe {
        (
            NSPasteboardTypeString,
            NSPasteboardTypePNG,
            NSPasteboardTypeTIFF,
        )
    };
    let kind = paste_kind(|f| match f {
        Fmt::Files => !files.is_empty(),
        Fmt::Text => has(text),
        Fmt::Png => has(png),
        Fmt::Bitmap => has(tiff),
    });
    match kind {
        Paste::Files => Ok(Clip::Files(files)),
        Paste::Text => Ok(Clip::Text),
        Paste::Png => Ok(Clip::Png(data(png)?.to_vec())),
        Paste::Bitmap => {
            let rep = NSBitmapImageRep::imageRepWithData(&*data(tiff)?)
                .ok_or("the picture on the pasteboard was not read")?;
            // SAFETY: no properties, so none of a wrong type.
            let made = unsafe {
                rep.representationUsingType_properties(
                    NSBitmapImageFileType::PNG,
                    &NSDictionary::new(),
                )
            };
            let made = made.ok_or("the picture was not encoded")?;
            Ok(Clip::Png(made.to_vec()))
        }
        Paste::Nothing => Ok(Clip::Nothing),
    }
}

/// Nothing to do: this process puts up no dialog of its own.
pub fn close_dialogs() {}

/// The console's window, as [watch] was told it: the setters below name none.
static WINDOW: AtomicUsize = AtomicUsize::new(0);
/// The resize strip in screen pixels, 0 for none, and whether it is the left
/// edge: what [hit_test] answers from.
static STRIP: AtomicI32 = AtomicI32::new(0);
static LEFT: AtomicBool = AtomicBool::new(true);
/// The height the box or form that is up needs, screen pixels, 0 for none.
static NEED: AtomicI32 = AtomicI32::new(0);

fn window() -> HWND {
    HWND(WINDOW.load(SeqCst) as *mut _)
}

/// The window kept for the calls that are given none.
pub fn watch(hwnd: HWND) {
    WINDOW.store(hwnd.0 as usize, SeqCst);
}

/// Kept for [hit_test] alone: the resize itself is winit's.
pub fn set_edge(left: bool, strip: i32) {
    LEFT.store(left, SeqCst);
    STRIP.store(strip, SeqCst);
}

/// The widths a resize may give, screen pixels: the window's size limits,
/// which are in points.
pub fn set_widths(min: i32, max: i32) {
    let Some(w) = win32::ns_window(window()) else {
        return;
    };
    if max > 0 {
        let points = |px: i32| f64::from(px) / win32::scale();
        w.setContentMinSize(NSSize::new(points(min), 0.0));
        w.setContentMaxSize(NSSize::new(points(max), f64::from(f32::MAX)));
    }
}

/// The height needed from now on, screen pixels, 0 for none. The window is
/// grown once the caller is done: it sets the height the panel asked for right
/// after this (window.rs `need_now`), and no hook here can raise that.
pub fn set_need(px: i32) {
    NEED.store(px, SeqCst);
    slint::Timer::single_shot(Duration::ZERO, raise);
}

/// A window under the height needed, raised to it inside the work area of its
/// screen.
fn raise() {
    let (hwnd, need) = (window(), NEED.load(SeqCst));
    if need <= 0 || win32::ns_window(hwnd).is_none() {
        return;
    }
    let r = win32::window_rect(hwnd);
    let height = r.bottom - r.top;
    let (work, _) = win32::monitor_at((r.left + r.right) / 2, r.top);
    let (top, h) = super::frame::raised(r.top, height, need, work.top, work.bottom);
    if h != height {
        let bottom = top + h;
        win32::set_rect(hwnd, RECT { top, bottom, ..r });
    }
}

/// Never: AppKit tells no one here that a resize by hand has ended.
pub fn take_resized() -> bool {
    false
}

/// The console beside the panel: floating, on every Space
/// as the panel is, and out of the window cycle as a tool window is
/// out of Alt+Tab. It stays one that takes the keyboard.
pub fn make_tool(hwnd: HWND) {
    let Some(w) = win32::ns_window(hwnd) else {
        return;
    };
    w.setLevel(NSFloatingWindowLevel);
    w.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::IgnoresCycle,
    );
}

/// The window's opacity, 255 opaque.
pub fn set_alpha(hwnd: HWND, alpha: u8) {
    if let Some(w) = win32::ns_window(hwnd) {
        w.setAlphaValue(f64::from(alpha) / 255.0);
    }
}

/// Whether the window is up and not in the Dock: a size read from one that is
/// not is not the size to keep.
pub fn normal(hwnd: HWND) -> bool {
    win32::ns_window(hwnd).is_some_and(|w| w.isVisible() && !w.isMiniaturized())
}

/// The window's alpha as it stands, 255 with no window.
pub fn alpha_of(hwnd: HWND) -> u8 {
    win32::ns_window(hwnd).map_or(255, |w| (w.alphaValue() * 255.0).round() as u8)
}

/// Never: window.rs compares the window's screen itself, once a second.
pub fn screen_changed() -> bool {
    false
}

/// What Windows' `WM_NCHITTEST` would answer at (x, y) in the window's own
/// pixels, by the same rule, for the drive's `hit`: 10 or 11 on the strip
/// (HTLEFT, HTRIGHT), else 1 (HTCLIENT), and 0 with no window.
pub fn hit_test(hwnd: HWND, x: i32, _y: i32) -> isize {
    if win32::ns_window(hwnd).is_none() {
        return 0;
    }
    let r = win32::window_rect(hwnd);
    let (strip, left) = (STRIP.load(SeqCst), LEFT.load(SeqCst));
    if strip > 0 && super::frame::edge_hit(r.right - r.left, x, strip, left) {
        return if left { 10 } else { 11 };
    }
    1
}

/// No paint hook here: none counted.
pub fn paints() -> u32 {
    0
}

/// Unknown here, as no paint is seen.
pub fn first_paint_ms() -> Option<f64> {
    None
}
