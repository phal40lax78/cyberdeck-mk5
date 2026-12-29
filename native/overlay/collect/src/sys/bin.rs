//! Would the Recycle Bin keep a file of this size from this place: for
//! [crate::remove::binok]. Windows deletes for good, without a word, what
//! its bin cannot take, so this is asked first.

use std::path::Path;
use windows::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW,
};
use windows::core::PCWSTR;

/// `DRIVE_FIXED`.
const FIXED: u32 = 3;
const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion";

fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain([0]).collect()
}

/// A registry DWORD: Ok(None) where there is none, Err where it will not
/// read.
fn dword(root: HKEY, key: &str, name: &str) -> Result<Option<u32>, ()> {
    let (key, name) = (wide(key.as_ref()), wide(name.as_ref()));
    let (mut out, mut len) = (0u32, 4u32);
    // SAFETY: both names end in a NUL, and `out` is the 4 bytes `len` says
    let code = unsafe {
        RegGetValueW(
            root,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut out).cast()),
            Some(&mut len),
        )
    };
    match code.0 {
        0 => Ok(Some(out)),
        // ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND
        2 | 3 => Ok(None),
        _ => Err(()),
    }
}

/// Whether a rename from `a`'s folder to `b` stays on one volume. False for
/// whatever cannot be told.
pub fn same_volume(a: &Path, b: &Path) -> bool {
    let mount = |p: &Path| {
        let real = std::fs::canonicalize(p).ok()?;
        let from = wide(real.as_os_str());
        let mut mount = [0u16; 512];
        // SAFETY: `from` ends in a NUL; the call writes within `mount`
        unsafe { GetVolumePathNameW(PCWSTR(from.as_ptr()), &mut mount) }.ok()?;
        Some(String::from_utf16_lossy(&mount).to_lowercase())
    };
    matches!((mount(a), mount(b)), (Some(x), Some(y)) if x == y)
}

/// Is `path` on a fixed drive whose bin is on and holds `size` bytes. False
/// for whatever cannot be told.
pub fn keeps(path: &Path, size: u64) -> bool {
    // where it leads: a link higher up may end on another drive or a share
    let Ok(real) = std::fs::canonicalize(path) else {
        return false;
    };
    let real = real.to_string_lossy();
    let real = real.strip_prefix(r"\\?\").unwrap_or(&real);
    if real.starts_with(r"UNC\") {
        return false;
    }
    let from = wide(real.as_ref());
    let mut mount = [0u16; 512];
    // SAFETY: `from` ends in a NUL; the call writes within `mount`
    if unsafe { GetVolumePathNameW(PCWSTR(from.as_ptr()), &mut mount) }.is_err() {
        return false;
    }
    // SAFETY: `mount` ends in a NUL, written by the call above
    if unsafe { GetDriveTypeW(PCWSTR(mount.as_ptr())) } != FIXED {
        return false;
    }
    let mut volume = [0u16; 64];
    // SAFETY: as above; a volume's name is 49 characters
    if unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(mount.as_ptr()), &mut volume) }.is_err() {
        return false;
    }
    let volume = String::from_utf16_lossy(&volume);
    let (Some(open), Some(close)) = (volume.find('{'), volume.find('}')) else {
        return false;
    };
    let policy = format!(r"{EXPLORER}\Policies\Explorer");
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if !matches!(dword(root, &policy, "NoRecycleFiles"), Ok(None | Some(0))) {
            return false;
        }
    }
    let key = format!(
        r"{EXPLORER}\Explorer\BitBucket\Volume\{}",
        &volume[open..=close]
    );
    if !matches!(
        dword(HKEY_CURRENT_USER, &key, "NukeOnDelete"),
        Ok(None | Some(0))
    ) {
        return false;
    }
    match dword(HKEY_CURRENT_USER, &key, "MaxCapacity") {
        // in MB; unset, the bin is a share of the drive
        Ok(Some(mb)) => size <= u64::from(mb) << 20,
        Ok(None) => true,
        Err(()) => false,
    }
}
