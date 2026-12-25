// The Maintenance pages' Windows: the Open and Save windows for a setup
// .zip (Windows' own GetOpenFileNameW and GetSaveFileNameW); the folder
// picker for an extracted setup is kit::sys::pick_folder. Each picker is
// called from a thread of its own, because it runs a message loop of its own,
// with the window's HWND as the owner so the window is disabled while it is
// up. Tier 1 only (TESTING.md): no desktop in the tests.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Controls::Dialogs::{
    COMMON_DLG_ERRORS, CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER,
    OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows::core::{PCWSTR, PWSTR};

/// A Win32 string: UTF-16 and a closing zero.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn owner_of(owner: Option<isize>) -> HWND {
    owner.map_or(HWND::default(), |h| HWND(h as *mut _))
}

/// The Open window (`save` false) or the Save window offering `name`, for a
/// .zip: the file picked, None for Cancel, Err for a window Windows could not
/// show. `owner` is the window's HWND bits.
pub fn zip(
    owner: Option<isize>,
    title: &str,
    name: &str,
    save: bool,
) -> Result<Option<PathBuf>, String> {
    let title = wide(title);
    let ext = wide("zip");
    // pairs of a label and its pattern, closed by a second zero
    let mut filter = wide("Setup zip (*.zip)");
    filter.extend(wide("*.zip"));
    filter.extend(wide("All files"));
    filter.extend(wide("*.*"));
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
        hwndOwner: owner_of(owner),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(ext.as_ptr()),
        Flags: flags,
        ..Default::default()
    };
    let picked = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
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

/// A title for the Save window, in the spec's words.
pub const SAVE_TITLE: &str = "Export setup as";
pub const OPEN_TITLE: &str = "Choose the setup .zip";
pub const FOLDER_TITLE: &str = "Choose the folder the setup was extracted to";
pub const BACKUP_TITLE: &str = "Choose the folder for the chat history backup";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_win32_string_is_utf16_with_its_zero() {
        assert_eq!(wide("a"), [97, 0]);
        assert_eq!(wide(""), [0]);
        assert_eq!(wide("한"), [0xD55C, 0]);
    }

    #[test]
    fn a_missing_owner_is_the_null_window() {
        assert!(owner_of(None).is_invalid());
        assert_eq!(owner_of(Some(8)).0 as isize, 8);
    }
}
