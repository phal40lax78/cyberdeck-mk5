// The panel's tooltips: one of the system's own (tooltips_class32), a
// tracking one shown where and when app.rs says - the WPF ToolTips of the
// bar's buttons and the markers, and the menu's item tips (app/popup.rs).
// Tracking, so nothing of ours is subclassed and no window of ours is
// asked for its tools.

use std::mem::offset_of;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Controls::{
    ICC_WIN95_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, TOOLTIPS_CLASSW, TTF_ABSOLUTE,
    TTF_TRACK, TTM_ADDTOOLW, TTM_SETMAXTIPWIDTH, TTM_TRACKACTIVATE, TTM_TRACKPOSITION,
    TTM_UPDATETIPTEXTW, TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DestroyWindow, SendMessageW, WINDOW_STYLE, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::{PCWSTR, PWSTR};

pub use crate::tipplace::{WIDTH, beside_menu};

pub struct Tip {
    hwnd: HWND,
    info: TTTOOLINFOW,
    text: Vec<u16>,
    shown: Option<(String, i32, i32)>,
}

impl Tip {
    /// One tooltip whose tool is `owner`; None if the system gives none.
    /// The tip's window has no owner: owned by the panel, each show lifted
    /// the panel to just under it, over the bar, the card and the menu, so
    /// a button rested on long enough for its tip went under the panel and
    /// its click landed on the panel (Tier 0 probe, the test below).
    pub fn new(owner: HWND) -> Option<Tip> {
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES,
            };
            let _ = InitCommonControlsEx(&icc);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST,
                TOOLTIPS_CLASSW,
                PCWSTR::null(),
                WINDOW_STYLE(WS_POPUP.0 | TTS_NOPREFIX | TTS_ALWAYSTIP),
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                None,
                None,
                None,
                None,
            )
            .ok()?;
            let mut tip = Tip {
                hwnd,
                // the size before lpReserved: what comctl32 5 and 6 both take
                info: TTTOOLINFOW {
                    cbSize: offset_of!(TTTOOLINFOW, lpReserved) as u32,
                    uFlags: TTF_TRACK | TTF_ABSOLUTE,
                    hwnd: owner,
                    uId: 1,
                    ..Default::default()
                },
                text: vec![0],
                shown: None,
            };
            tip.info.lpszText = PWSTR(tip.text.as_mut_ptr());
            SendMessageW(
                hwnd,
                TTM_ADDTOOLW,
                None,
                Some(LPARAM(&tip.info as *const _ as isize)),
            );
            SendMessageW(hwnd, TTM_SETMAXTIPWIDTH, None, Some(LPARAM(WIDTH)));
            Some(tip)
        }
    }

    /// `text` with its top left at (x, y), screen pixels, over every
    /// topmost window of ours, the menu's included.
    pub fn show(&mut self, text: &str, x: i32, y: i32) {
        if self
            .shown
            .as_ref()
            .is_some_and(|(t, sx, sy)| t == text && *sx == x && *sy == y)
        {
            return;
        }
        let was = self.shown.is_some();
        self.text = text.encode_utf16().chain(std::iter::once(0)).collect();
        self.info.lpszText = PWSTR(self.text.as_mut_ptr());
        let info = LPARAM(&self.info as *const _ as isize);
        unsafe {
            SendMessageW(self.hwnd, TTM_UPDATETIPTEXTW, None, Some(info));
            // MAKELPARAM(x, y): each a 16-bit half, a screen left of the
            // main one's negative x kept in its two's complement
            let at = ((y as u16 as isize) << 16) | x as u16 as isize;
            SendMessageW(self.hwnd, TTM_TRACKPOSITION, None, Some(LPARAM(at)));
            if !was {
                SendMessageW(self.hwnd, TTM_TRACKACTIVATE, Some(WPARAM(1)), Some(info));
            }
        }
        crate::win32::reassert_topmost(self.hwnd);
        self.shown = Some((text.to_string(), x, y));
    }

    pub fn hide(&mut self) {
        if self.shown.take().is_some() {
            let info = LPARAM(&self.info as *const _ as isize);
            unsafe { SendMessageW(self.hwnd, TTM_TRACKACTIVATE, Some(WPARAM(0)), Some(info)) };
        }
    }

    /// What it shows now, if anything.
    pub fn text(&self) -> Option<&str> {
        self.shown.as_ref().map(|(t, _, _)| t.as_str())
    }
}

impl Drop for Tip {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongPtrW, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_VISIBLE,
    };
    use windows::core::w;

    /// A shown topmost popup of ours' kind, off every screen.
    fn win() -> HWND {
        unsafe {
            let h = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                PCWSTR::null(),
                WS_POPUP,
                -32000,
                -32000,
                10,
                10,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            h
        }
    }

    /// A tip shown, moved and hidden leaves the panel under the bar, as
    /// App::stack put them, and shows over both. Owned by the panel, its
    /// first show put the panel over the bar.
    #[test]
    fn a_tip_shown_leaves_the_panel_under_the_bar() {
        let (panel, bar) = (win(), win());
        crate::win32::stack_topmost(&[bar, panel]);
        let over = |h: HWND| crate::win32::above(bar).contains(&h);
        assert!(!over(panel), "stacked: the bar over the panel");
        let mut tip = Tip::new(panel).unwrap();
        tip.show("tip", -31000, -31000);
        assert!(!over(panel), "shown: the panel still under the bar");
        assert!(over(tip.hwnd), "the tip over the bar");
        // its own flag, not IsWindowVisible: over SSH the desktop itself is
        // hidden, and that call answers no for every window on it
        let style = unsafe { GetWindowLongPtrW(tip.hwnd, GWL_STYLE) } as u32;
        assert!(style & WS_VISIBLE.0 != 0, "and up");
        tip.show("tip 2", -31000, -30000);
        assert!(!over(panel), "moved: the same");
        tip.hide();
        assert!(!over(panel), "hidden: the same");
        unsafe {
            let _ = DestroyWindow(panel);
            let _ = DestroyWindow(bar);
        }
    }
}
