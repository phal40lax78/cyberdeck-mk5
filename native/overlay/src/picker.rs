// The Open and Save windows and the message boxes of a `--pick` run of the
// exe (packcli.rs): the child the panel starts for a skin pack's .zip, so
// shell extensions and COM stay out of the panel. Windows' own pickers,
// GetOpenFileNameW and GetSaveFileNameW, owned by a hidden topmost 1x1
// window made at the cursor: the owner and the modal state put them above
// the topmost panel. The foreground is never taken by a call of ours; the
// panel was the foreground when it started this child, so the child may
// have it. Tier 1 only (TESTING.md): no desktop in the tests.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Controls::Dialogs::{
    COMMON_DLG_ERRORS, CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER,
    OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetCursorPos, IDYES, MB_DEFBUTTON2, MB_ICONQUESTION,
    MB_ICONWARNING, MB_OK, MB_TOPMOST, MB_YESNO, MESSAGEBOX_STYLE, MessageBoxW, SW_SHOWNORMAL,
    WINDOW_STYLE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, PWSTR, w};

use crate::packcli::{self, FORMAT_URL};

/// A Win32 string: UTF-16 and a closing zero.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub struct Picker {
    /// the hidden topmost window every picker and box is owned by; null
    /// where Windows gave none (they then have no owner)
    owner: HWND,
}

impl Picker {
    pub fn new() -> Picker {
        let mut at = POINT::default();
        unsafe {
            // this child is its own process, DPI-unaware until told: the
            // pickers would be drawn small and stretched on a scaled display
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            // apartment threaded, as the shell's pickers want
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let _ = GetCursorPos(&mut at);
        }
        let owner = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!(""),
                WINDOW_STYLE(WS_POPUP.0),
                at.x,
                at.y,
                1,
                1,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap_or_default();
        Picker { owner }
    }

    /// One picker: the Open window, or the Save window offering `name`.
    /// None where the user cancelled, Err(the error code) where Windows
    /// could not show the window.
    fn file(&self, title: &str, name: &str, save: bool) -> Result<Option<PathBuf>, String> {
        let title = wide(title);
        let ext = wide("zip");
        // pairs of a label and its pattern, closed by a second zero
        let mut filter = wide("Skin pack (*.zip)");
        filter.extend(wide("*.zip"));
        filter.push(0);
        // room for the longest path Windows has
        let mut file = vec![0u16; 32768];
        for (slot, c) in file.iter_mut().zip(name.encode_utf16().take(32767)) {
            *slot = c;
        }
        let flags = if save {
            OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
        } else {
            OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
        } | OFN_HIDEREADONLY;
        let mut ofn = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: self.owner,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: PWSTR(file.as_mut_ptr()),
            nMaxFile: file.len() as u32,
            lpstrTitle: PCWSTR(title.as_ptr()),
            lpstrDefExt: PCWSTR(ext.as_ptr()),
            Flags: flags,
            ..Default::default()
        };
        let picked = unsafe {
            if save {
                GetSaveFileNameW(&mut ofn)
            } else {
                GetOpenFileNameW(&mut ofn)
            }
        };
        if !picked.as_bool() {
            // 0 is a cancel; any other code is a window that failed
            return match unsafe { CommDlgExtendedError() } {
                COMMON_DLG_ERRORS(0) => Ok(None),
                code => Err(format!("0x{:X}", code.0)),
            };
        }
        let end = file.iter().position(|&c| c == 0).unwrap_or(file.len());
        Ok(Some(PathBuf::from(OsString::from_wide(&file[..end]))))
    }

    /// A message box over the owner, always on top; whether Yes was pressed.
    fn message(&self, title: &str, text: &str, style: MESSAGEBOX_STYLE) -> bool {
        let (title, text) = (wide(title), wide(text));
        let pressed = unsafe {
            MessageBoxW(
                Some(self.owner),
                PCWSTR(text.as_ptr()),
                PCWSTR(title.as_ptr()),
                style | MB_TOPMOST,
            )
        };
        pressed == IDYES
    }
}

/// A warning box of its own, for a run with no window ([crate::launchcli]).
pub fn warn(title: &str, text: &str) {
    Picker::new().message(title, text, MB_OK | MB_ICONWARNING);
}

impl Drop for Picker {
    fn drop(&mut self) {
        if !self.owner.is_invalid() {
            let _ = unsafe { DestroyWindow(self.owner) };
        }
    }
}

impl packcli::Ui for Picker {
    fn open(&mut self, title: &str) -> Result<Option<PathBuf>, String> {
        self.file(title, "", false)
    }

    fn save(&mut self, title: &str, name: &str) -> Result<Option<PathBuf>, String> {
        self.file(title, name, true)
    }

    fn ask(&mut self, title: &str, text: &str) -> bool {
        self.message(title, text, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2)
    }

    fn tell(&mut self, title: &str, text: &str, help: bool) {
        if !help {
            self.message(title, text, MB_OK | MB_ICONWARNING);
            return;
        }
        let text = format!("{text}\n\nOpen the skin pack format page?");
        if self.message(title, &text, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) {
            let url = wide(FORMAT_URL);
            unsafe {
                ShellExecuteW(
                    None,
                    w!("open"),
                    PCWSTR(url.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                );
            }
        }
    }
}
