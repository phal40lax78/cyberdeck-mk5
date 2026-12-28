//! A file or a folder into the Recycle Bin, for [crate::remove::recycle].

use std::io;
use std::path::Path;

/// `FOF_ALLOWUNDO` is the bin; the rest is no window and no question. A file
/// another process holds without sharing its delete stays, as it does for a
/// plain delete.
pub fn trash(path: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NO_UI, SHFILEOPSTRUCTW, SHFileOperationW,
    };
    use windows::core::PCWSTR;
    // backslashes alone, and a list of one: its own end, then the list's
    let from: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .map(|c| {
            if c == u16::from(b'/') {
                u16::from(b'\\')
            } else {
                c
            }
        })
        .chain([0, 0])
        .collect();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NO_UI).0 as u16,
        ..Default::default()
    };
    // SAFETY: `op` and `from` outlive the call, and `from` ends in two NULs
    let code = unsafe { SHFileOperationW(&mut op) };
    if code != 0 {
        return Err(io::Error::other(format!("the Recycle Bin said {code}")));
    }
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(io::Error::other("still on disk"));
    }
    Ok(())
}
