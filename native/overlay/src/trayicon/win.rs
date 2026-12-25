// The tray icon's Win32 half (trayicon.rs, whose `sys` this is; the Mac
// twin is mac/trayicon.rs): the hidden window, Shell_NotifyIcon for the
// icon and its balloons, RegisterHotKey, and the icon made of picture's
// pixels.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::Once;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIIF_NONE, NIIF_WARNING,
    NIM_ADD, NIM_DELETE, NIM_MODIFY, NIN_BALLOONHIDE, NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK,
    NOTIFYICONDATAW, NOTIFYICONDATAW_0, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIcon, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, GetSystemMetrics,
    HICON, PostMessageW, RegisterClassW, RegisterWindowMessageW, SM_CXSMICON, WINDOW_EX_STYLE,
    WM_APP, WM_HOTKEY, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use super::{Art, CONSOLE, DISGUISE, Ev, MAIN, NEXT, brand, picture};
use crate::model;

const WM_TRAY: u32 = WM_APP + 1;
const WM_DRAIN: u32 = WM_APP + 2;
const CLASS: PCWSTR = w!("chatq-overlay-tray");

thread_local! {
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
}

/// `text` into a fixed NUL-ended field, cut to fit.
fn fill(field: &mut [u16], text: &str) {
    let units: Vec<u16> = text.encode_utf16().take(field.len() - 1).collect();
    field[..units.len()].copy_from_slice(&units);
    field[units.len()] = 0;
}

fn push(hwnd: HWND, ev: Ev) {
    QUEUE.with(|q| q.borrow_mut().push_back(ev));
    let _ = unsafe { PostMessageW(Some(hwnd), WM_DRAIN, WPARAM(0), LPARAM(0)) };
}

/// The queue, event by event, each to App::tray with its state borrowed
/// for that event alone - a right click's opening the menu (App::open_menu).
fn drain() {
    while let Some(ev) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
        crate::app::with_app(move |a| a.tray(ev));
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // no NOTIFYICON_VERSION_4 asked for: lParam is the mouse message,
        // or a balloon's NIN_*
        WM_TRAY => match (lparam.0 as u32) & 0xFFFF {
            WM_LBUTTONUP => push(hwnd, Ev::Left),
            WM_RBUTTONUP => push(hwnd, Ev::Right),
            NIN_BALLOONUSERCLICK => push(hwnd, Ev::BalloonClick),
            NIN_BALLOONTIMEOUT | NIN_BALLOONHIDE => push(hwnd, Ev::BalloonGone),
            _ => {}
        },
        WM_HOTKEY => push(hwnd, Ev::Hotkey(wparam.0 as i32)),
        WM_DRAIN => drain(),
        m if m != 0 && m == TASKBAR.get() => push(hwnd, Ev::Readd),
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

/// The icon in the tray, and the hotkeys held on its window.
pub struct Tray {
    hwnd: HWND,
    icon: HICON,
    /// the skin's still under the dot (set_art); None, the dot alone
    art: Option<Art>,
    key: String,
    tip: String,
    added: bool,
    told: bool,
    keys: [bool; 8],
}

impl Tray {
    /// Its window; the icon comes with the first set. None if Windows
    /// gives no window.
    pub fn new() -> Option<Tray> {
        static REGISTER: Once = Once::new();
        let instance = unsafe { GetModuleHandleW(None) }.ok()?;
        REGISTER.call_once(|| {
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance.into(),
                lpszClassName: CLASS,
                ..Default::default()
            };
            unsafe { RegisterClassW(&class) };
        });
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                CLASS,
                w!("Mk.5 tray"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )
        }
        .ok()?;
        TASKBAR.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
        Some(Tray {
            hwnd,
            icon: HICON::default(),
            art: None,
            key: String::new(),
            tip: "Mk.5".into(),
            added: false,
            told: false,
            keys: [false; 8],
        })
    }

    fn nid(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            ..Default::default()
        }
    }

    fn add(&mut self) {
        let mut nid = self.nid();
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = self.icon;
        fill(&mut nid.szTip, &brand(&self.tip));
        self.added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool();
        if !self.added && !self.told {
            crate::selflog::line("tray: the icon was not added - tried again each second");
        }
        self.told = !self.added;
    }

    /// The icon in `dot` (ARGB) ringed in `ring` (RGB), and its tooltip:
    /// each sent only when it changed; an icon not yet in the tray is
    /// added (again, after a failed add).
    pub fn set(&mut self, dot: u32, ring: u32, tip: &str) {
        let key = format!("{dot:08x}|{ring:06x}");
        let mut old = None;
        let icon_new = key != self.key;
        if icon_new && let Some(icon) = icon(dot, ring, self.art.as_ref()) {
            if !self.icon.0.is_null() {
                old = Some(self.icon);
            }
            self.icon = icon;
            self.key = key;
        }
        let tip_new = tip != self.tip;
        if tip_new {
            self.tip = tip.into();
        }
        if !self.added {
            self.add();
        } else if icon_new || tip_new {
            let mut nid = self.nid();
            if icon_new {
                nid.uFlags |= NIF_ICON;
                nid.hIcon = self.icon;
            }
            if tip_new {
                nid.uFlags |= NIF_TIP;
                fill(&mut nid.szTip, &brand(&self.tip));
            }
            let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
        }
        if let Some(old) = old {
            let _ = unsafe { DestroyIcon(old) };
        }
    }

    /// Another skin's still under the dot: drawn at the next set, whose
    /// colours then count as new.
    pub fn set_art(&mut self, art: Option<Art>) {
        self.art = art;
        self.key.clear();
    }

    /// The icon added again, as it was: Explorer started over.
    pub fn readd(&mut self) {
        self.added = false;
        self.add();
    }

    /// A balloon from the icon, as NotifyIcon.ShowBalloonTip sends one:
    /// `icon` None, Info, Warning or Error. False with no icon to show it.
    pub fn balloon(&mut self, title: &str, text: &str, icon: &str, ms: u32) -> bool {
        if !self.added {
            return false;
        }
        let mut nid = self.nid();
        nid.uFlags = NIF_INFO;
        fill(&mut nid.szInfo, text);
        fill(&mut nid.szInfoTitle, &brand(title));
        nid.Anonymous = NOTIFYICONDATAW_0 { uTimeout: ms };
        nid.dwInfoFlags = match icon.to_ascii_lowercase().as_str() {
            "info" => NIIF_INFO,
            "warning" => NIIF_WARNING,
            "error" => NIIF_ERROR,
            _ => NIIF_NONE,
        };
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) }.as_bool()
    }

    /// `k` under `id` (MAIN, CONSOLE, DISGUISE or NEXT), held with
    /// MOD_NOREPEAT: false when another program holds those keys.
    pub fn register(&mut self, id: i32, k: &model::Hotkey) -> bool {
        self.unregister(id);
        let ok = unsafe {
            RegisterHotKey(
                Some(self.hwnd),
                id,
                HOT_KEY_MODIFIERS(k.mods | MOD_NOREPEAT.0),
                k.vk,
            )
        }
        .is_ok();
        self.keys[(id - 1) as usize] = ok;
        ok
    }

    pub fn unregister(&mut self, id: i32) {
        let i = (id - 1) as usize;
        if self.keys[i] {
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), id) };
            self.keys[i] = false;
        }
    }

    pub fn held(&self, id: i32) -> bool {
        self.keys[(id - 1) as usize]
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if self.added {
            let nid = self.nid();
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
        }
        if !self.icon.0.is_null() {
            let _ = unsafe { DestroyIcon(self.icon) };
        }
        for id in [MAIN, CONSOLE, DISGUISE, NEXT] {
            self.unregister(id);
        }
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// The icon at the small-icon size Windows shows now (16 to 64), its mask
/// set where the picture is clear.
fn icon(dot: u32, ring: u32, art: Option<&Art>) -> Option<HICON> {
    let n = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as usize;
    let bgra = picture(n, dot, ring, art);
    // each mask row a whole number of 16-bit words
    let row = n.div_ceil(16) * 2;
    let mut mask = vec![0u8; row * n];
    for y in 0..n {
        for x in 0..n {
            if bgra[(y * n + x) * 4 + 3] == 0 {
                mask[y * row + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    unsafe {
        CreateIcon(
            None,
            n as i32,
            n as i32,
            1,
            32,
            mask.as_ptr(),
            bgra.as_ptr(),
        )
    }
    .ok()
}
