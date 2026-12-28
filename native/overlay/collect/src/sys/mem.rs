//! Windows' memory: the commit figures [Get-ChatMemoryCommit](src/overlay-data.ps1)
//! reads (`GlobalMemoryStatusEx`) and the walk of every process's private
//! bytes [Get-ChatMemorySums](src/overlay-data.ps1) takes through .NET's
//! `Process.GetProcesses()`, which is one
//! `NtQuerySystemInformation(SystemProcessInformation)`. Neither opens a
//! process, so the walk sees what .NET sees: System, Registry, Memory
//! Compression and the rest.

use crate::memory::ProcBytes;
use crate::types::SysRead;
use std::path::Path;

/// `GlobalMemoryStatusEx`, which `commit` and `phys` each read a part of.
/// None when Windows will not say.
#[cfg(windows)]
fn status() -> Option<windows::Win32::System::SystemInformation::MEMORYSTATUSEX> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut s = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: s is a MEMORYSTATUSEX whose dwLength says its size.
    unsafe { GlobalMemoryStatusEx(&mut s) }.ok()?;
    Some(s)
}

/// `ullTotalPageFile` and `ullAvailPageFile`: the commit limit and what is
/// left of it, in bytes. None when Windows will not say.
#[cfg(windows)]
pub fn commit() -> Option<(f64, f64)> {
    let s = status()?;
    Some((s.ullTotalPageFile as f64, s.ullAvailPageFile as f64))
}

#[cfg(not(windows))]
pub fn commit() -> Option<(f64, f64)> {
    None
}

/// `dwMemoryLoad`, `ullAvailPhys` and `ullTotalPhys`: the percent of
/// physical memory in use, and what is free and there, in bytes. None when
/// Windows will not say.
#[cfg(windows)]
pub fn phys() -> Option<(u32, f64, f64)> {
    let s = status()?;
    Some((s.dwMemoryLoad, s.ullAvailPhys as f64, s.ullTotalPhys as f64))
}

#[cfg(not(windows))]
pub fn phys() -> Option<(u32, f64, f64)> {
    None
}

/// `(free, total)` bytes of the drive `dir` is on: what the caller may
/// write, not what the drive holds free in all. None when Windows will not
/// say.
#[cfg(windows)]
pub fn disk(dir: &Path) -> Option<(f64, f64)> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::PCWSTR;
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let (mut avail, mut total) = (0u64, 0u64);
    // SAFETY: wide is NUL-terminated and outlives the call; avail and total
    // are valid out pointers.
    unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(wide.as_ptr()),
            Some(&mut avail),
            Some(&mut total),
            None,
        )
    }
    .ok()?;
    Some((avail as f64, total as f64))
}

#[cfg(target_os = "macos")]
pub fn disk(dir: &Path) -> Option<(f64, f64)> {
    use std::os::unix::ffi::OsStrExt;
    let dir = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut s = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    // SAFETY: dir is NUL-terminated and outlives the call; s is plain
    // integers, so zeroed is valid, and it is read only after a 0 return.
    let s = unsafe {
        if libc::statvfs(dir.as_ptr(), s.as_mut_ptr()) != 0 {
            return None;
        }
        s.assume_init()
    };
    // f_bavail: what one who is not root may write
    let size = s.f_frsize as f64;
    Some((f64::from(s.f_bavail) * size, f64::from(s.f_blocks) * size))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn disk(_dir: &Path) -> Option<(f64, f64)> {
    None
}

/// The seam's own: physical memory, and the disk under `dir` where it can
/// be read. None where memory cannot.
pub fn read_sys(dir: &Path) -> Option<SysRead> {
    let (pct, avail, total) = phys()?;
    Some(SysRead {
        pct,
        avail,
        total,
        disk: disk(dir),
    })
}

/// Every process: its pid, its name as .NET's `ProcessName` gives it
/// ([short_name]) and `PrivatePageCount`, which is `PrivateMemorySize64`.
/// None off Windows; an error where the call failed.
#[cfg(windows)]
pub fn walk() -> Result<Option<Vec<ProcBytes>>, String> {
    use windows::Wdk::System::SystemInformation::{
        NtQuerySystemInformation, SystemProcessInformation,
    };
    use windows::Win32::Foundation::STATUS_INFO_LENGTH_MISMATCH;
    use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;
    // u64s keep the records 8-byte aligned, as Windows lays them out
    let mut buf: Vec<u64> = vec![0; 128 * 1024 / 8];
    let mut got = 0u32;
    loop {
        let len = (buf.len() * 8) as u32;
        // SAFETY: buf is len writable bytes; got is a valid out pointer.
        let st = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                buf.as_mut_ptr().cast(),
                len,
                &mut got,
            )
        };
        if st == STATUS_INFO_LENGTH_MISMATCH {
            // room for the processes started since it said
            buf = vec![0; (got.max(len) as usize + 64 * 1024) / 8];
            continue;
        }
        if st.is_err() {
            return Err(format!(
                "NtQuerySystemInformation failed: 0x{:08X}",
                st.0 as u32
            ));
        }
        break;
    }
    let base = buf.as_ptr().cast::<u8>();
    let end = (got as usize).min(buf.len() * 8);
    let rec = size_of::<SYSTEM_PROCESS_INFORMATION>();
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + rec <= end {
        // SAFETY: the record lies inside the bytes Windows wrote, at an
        // offset its NextEntryOffset chain gave.
        let p = unsafe {
            base.add(at)
                .cast::<SYSTEM_PROCESS_INFORMATION>()
                .read_unaligned()
        };
        let units = p.ImageName.Length as usize / 2;
        let name_at = p.ImageName.Buffer.0 as usize;
        let inside = name_at >= base as usize && name_at + units * 2 <= base as usize + end;
        let image = (!p.ImageName.Buffer.is_null() && inside).then(|| {
            // SAFETY: the name's units lie inside the same buffer (checked
            // just above).
            unsafe { std::slice::from_raw_parts(p.ImageName.Buffer.0, units) }
        });
        let pid = p.UniqueProcessId.0 as usize as i32;
        out.push(ProcBytes {
            pid,
            name: short_name(image, pid),
            bytes: p.PrivatePageCount as f64,
        });
        if p.NextEntryOffset == 0 {
            break;
        }
        at += p.NextEntryOffset as usize;
    }
    Ok(Some(out))
}

#[cfg(not(windows))]
pub fn walk() -> Result<Option<Vec<ProcBytes>>, String> {
    Ok(None)
}

/// .NET's `ProcessName` of an image name: past its last `\`, less one
/// trailing `.exe` in any case (`GetProcessShortName`). With no name at
/// all, pid 4 is `System`, 0 `Idle`, any other its pid.
pub fn short_name(image: Option<&[u16]>, pid: i32) -> String {
    match image {
        Some(u) => {
            let leaf = match u.iter().rposition(|&c| c == u16::from(b'\\')) {
                Some(i) => &u[i + 1..],
                None => u,
            };
            let name = String::from_utf16_lossy(leaf);
            crate::sys::procs::strip_exe(&name).to_string()
        }
        None if pid == 4 => "System".into(),
        None if pid == 0 => "Idle".into(),
        None => pid.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn names_are_dotnets() {
        assert_eq!(short_name(Some(&u("Code.exe")), 9), "Code");
        assert_eq!(short_name(Some(&u("a.EXE.exe")), 9), "a.EXE");
        assert_eq!(
            short_name(Some(&u("Memory Compression")), 9),
            "Memory Compression"
        );
        assert_eq!(short_name(Some(&u(r"C:\x\y.exe")), 9), "y");
        assert_eq!(short_name(Some(&u("")), 9), "");
        assert_eq!(short_name(None, 0), "Idle");
        assert_eq!(short_name(None, 4), "System");
        assert_eq!(short_name(None, 77), "77");
    }

    #[cfg(windows)]
    #[test]
    fn the_walk_holds_this_process_and_idle() {
        let me = std::process::id() as i32;
        let w = walk().expect("a walk").expect("a list");
        let mine = w.iter().find(|p| p.pid == me).expect("this process");
        assert!(mine.bytes > 0.0, "{mine:?}");
        assert!(w.iter().any(|p| p.pid == 0 && p.name == "Idle"));
        assert!(w.iter().any(|p| p.pid == 4 && p.name == "System"));
        let (limit, free) = commit().expect("commit figures");
        assert!(limit > 0.0 && free >= 0.0 && free <= limit);
    }

    #[cfg(windows)]
    #[test]
    fn physical_memory_and_the_disk_under_a_folder_read() {
        let (pct, avail, total) = phys().expect("physical figures");
        assert!(pct <= 100 && total > 0.0 && avail <= total);
        let r = read_sys(&std::env::temp_dir()).expect("a read");
        let (free, size) = r.disk.expect("the temp folder's drive");
        assert!(size > 0.0 && free <= size);
    }
}
