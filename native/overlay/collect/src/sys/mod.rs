//! Every OS call the collector makes, and the crate's only `unsafe`. All of
//! them read but [spawn]'s and [front]'s grant: none takes a lock, raises a
//! window or touches another process. [procs] lists the processes, [front]
//! names the window in front and lets the host's console come forward,
//! [mem] reads Windows' memory, [spawn] starts a PowerShell step (SPEC 3.9)
//! and waits for it, or ends it past its time; the small ones every area
//! may need are here.

#![allow(unsafe_code)]

pub mod front;
pub mod http;
pub mod mem;
pub mod procs;
pub mod spawn;

/// `[Environment]::MachineName`: the NetBIOS name ([Test-ChatqSessionAlive](src/live-chats.ps1)'s
/// pidDomain test).
#[cfg(windows)]
pub fn machine_name() -> String {
    use windows::Win32::System::WindowsProgramming::GetComputerNameW;
    use windows::core::PWSTR;
    let mut buf = [0u16; 256];
    let mut n = buf.len() as u32;
    // SAFETY: buf holds n code units; the call writes at most that many and
    // sets n to the count written.
    match unsafe { GetComputerNameW(Some(PWSTR(buf.as_mut_ptr())), &mut n) } {
        Ok(()) => String::from_utf16_lossy(&buf[..n as usize]),
        Err(_) => std::env::var("COMPUTERNAME").unwrap_or_default(),
    }
}

#[cfg(not(windows))]
pub fn machine_name() -> String {
    std::env::var("HOSTNAME").unwrap_or_default()
}

/// `[System.IO.DriveInfo]::new($letter).DriveType -eq 'Network'`
/// ([Test-ChatOverlayNetworkPath](src/overlay-data.ps1)).
#[cfg(windows)]
pub fn is_network_drive(letter: char) -> bool {
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows::Win32::System::WindowsProgramming::DRIVE_REMOTE;
    use windows::core::PCWSTR;
    if !letter.is_ascii_alphabetic() {
        return false;
    }
    let root: Vec<u16> = format!("{}:\\", letter.to_ascii_uppercase())
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: root is a NUL-terminated UTF-16 string that outlives the call.
    unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == DRIVE_REMOTE }
}

#[cfg(not(windows))]
pub fn is_network_drive(_letter: char) -> bool {
    false
}

/// A drive Windows answers a folder test on at once: `GetDriveTypeW` says
/// fixed. A mapped drive whose server is gone (or a card reader, a disc) can
/// hold a `Path::is_dir` for the network's timeout, and the console's write
/// thread has no bound of its own (a step has 120 s): the console leaves such
/// a folder to the step.
#[cfg(windows)]
pub fn is_fixed_drive(letter: char) -> bool {
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows::Win32::System::WindowsProgramming::DRIVE_FIXED;
    use windows::core::PCWSTR;
    if !letter.is_ascii_alphabetic() {
        return false;
    }
    let root: Vec<u16> = format!("{}:\\", letter.to_ascii_uppercase())
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: root is a NUL-terminated UTF-16 string that outlives the call.
    unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == DRIVE_FIXED }
}

#[cfg(not(windows))]
pub fn is_fixed_drive(_letter: char) -> bool {
    true
}

/// [Get-ChatqIdleSeconds](src/alerts.ps1)'s figure, which a PowerShell
/// step is fed so that it compiles nothing: seconds since the last key or
/// mouse input in the session (GetLastInputInfo against GetTickCount, both
/// the 32-bit tick, so the wrap subtracts away). None where Windows will
/// not say.
#[cfg(windows)]
pub fn idle_seconds() -> Option<f64> {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut li = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: li is a LASTINPUTINFO whose cbSize is its size.
    if !unsafe { GetLastInputInfo(&mut li) }.as_bool() {
        return None;
    }
    // SAFETY: no arguments.
    let now = unsafe { GetTickCount() };
    Some(f64::from(now.wrapping_sub(li.dwTime)) / 1000.0)
}

#[cfg(not(windows))]
pub fn idle_seconds() -> Option<f64> {
    None
}

/// This process's private bytes (`PROCESS_MEMORY_COUNTERS_EX.PrivateUsage`,
/// the number .NET's `PrivateMemorySize64` gives), for the shadow's log.
#[cfg(windows)]
pub fn own_private_bytes() -> Option<u64> {
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut c = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    // SAFETY: c is a PROCESS_MEMORY_COUNTERS_EX of the size cb says, which
    // the call may fill as the smaller struct it begins with.
    unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&raw mut c).cast::<PROCESS_MEMORY_COUNTERS>(),
            c.cb,
        )
    }
    .ok()?;
    Some(c.PrivateUsage as u64)
}

#[cfg(not(windows))]
pub fn own_private_bytes() -> Option<u64> {
    None
}

/// This process's thread count (Toolhelp32's `cntThreads`), for the
/// shadow's log.
#[cfg(windows)]
pub fn own_threads() -> Option<u32> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let me = std::process::id();
    let mut out = None;
    // SAFETY: the snapshot handle is closed below; `e` is a PROCESSENTRY32W
    // whose dwSize says its size, which both calls fill.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            if e.th32ProcessID == me {
                out = Some(e.cntThreads);
                break;
            }
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

#[cfg(not(windows))]
pub fn own_threads() -> Option<u32> {
    None
}

/// `[System.IO.File]::GetLastWriteTimeUtc($f).Ticks` where the file is
/// there, else 0, as [Get-ChatOverlayCredStamp](src/overlay-data.ps1) has
/// it: through the file's attributes, as .NET reads them, so the file
/// itself is never opened - the usage asks' look at `.credentials.json`.
#[cfg(windows)]
pub fn write_ticks(path: &std::path::Path) -> i64 {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{
        GetFileAttributesExW, GetFileExInfoStandard, WIN32_FILE_ATTRIBUTE_DATA,
    };
    use windows::core::PCWSTR;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut d = WIN32_FILE_ATTRIBUTE_DATA::default();
    // SAFETY: wide is a NUL-terminated UTF-16 path that outlives the call;
    // d is the WIN32_FILE_ATTRIBUTE_DATA GetFileExInfoStandard fills.
    let ok = unsafe {
        GetFileAttributesExW(
            PCWSTR(wide.as_ptr()),
            GetFileExInfoStandard,
            (&raw mut d).cast(),
        )
    };
    if ok.is_err() {
        return 0;
    }
    let ft = (u64::from(d.ftLastWriteTime.dwHighDateTime) << 32)
        | u64::from(d.ftLastWriteTime.dwLowDateTime);
    // a FILETIME counts from 1601, .NET's ticks from year 1
    ft as i64 + 504_911_232_000_000_000
}

#[cfg(not(windows))]
pub fn write_ticks(path: &std::path::Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| (d.as_nanos() / 100) as i64 + 621_355_968_000_000_000)
}

/// `[CultureInfo]::CurrentCulture`'s block for a native watcher's launch
/// ([Get-ChatqWatcherLaunch](src/watcher.ps1)): the user's locale as Windows
/// has it, with the user's own overrides - the name, the time separator, the
/// digit group separator and the group sizes. Its sizes are .NET's
/// `ConvertWin32GroupString` of the locale's grouping (`3;0` is `[3]`,
/// `3;2;0` is `[3, 2]`, `3;2` is `[3, 2, 0]`, `0` and a first 0 are `[0]`).
/// Invariant where Windows will not say. Matched
/// [CultureInfo]::CurrentCulture under Windows PowerShell 5.1 and pwsh 7 on
/// an en-US PC.
/// Deferred: DEFERRED.md "A watcher's culture read by the host, not the step"
#[cfg(windows)]
pub fn current_culture() -> chatq_core::culture::Culture {
    use windows::Win32::Globalization::{
        GetLocaleInfoEx, GetUserDefaultLocaleName, LOCALE_SGROUPING, LOCALE_STHOUSAND, LOCALE_STIME,
    };
    use windows::core::PCWSTR;
    let mut name = [0u16; 86];
    // SAFETY: name holds LOCALE_NAME_MAX_LENGTH (85) + 1 code units.
    let n = unsafe { GetUserDefaultLocaleName(&mut name) };
    if n < 1 {
        return chatq_core::culture::Culture::invariant();
    }
    let loc = &name[..n as usize]; // with its NUL
    let get = |what| -> Option<String> {
        let mut buf = [0u16; 80];
        // SAFETY: loc is NUL-terminated; buf is the output the call fills.
        let k = unsafe { GetLocaleInfoEx(PCWSTR(loc.as_ptr()), what, Some(&mut buf)) };
        (k > 0).then(|| String::from_utf16_lossy(&buf[..k as usize - 1]))
    };
    let inv = chatq_core::culture::Culture::invariant();
    chatq_core::culture::Culture {
        name: String::from_utf16_lossy(&loc[..loc.len() - 1]),
        time_sep: get(LOCALE_STIME).unwrap_or(inv.time_sep),
        group_sep: get(LOCALE_STHOUSAND).unwrap_or(inv.group_sep),
        group_sizes: get(LOCALE_SGROUPING).map_or(inv.group_sizes, |g| group_sizes(&g)),
    }
}

#[cfg(not(windows))]
pub fn current_culture() -> chatq_core::culture::Culture {
    chatq_core::culture::Culture::invariant()
}

/// Bytes in the system's ANSI code page (what Windows PowerShell 5.1's
/// `Add-Content` writes with no `-Encoding`: cp949 on a Korean Windows) as
/// text; lossy UTF-8 where Windows will not decode them.
#[cfg(windows)]
pub fn ansi_text(raw: &[u8]) -> String {
    use windows::Win32::Globalization::{
        CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar,
    };
    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    // SAFETY: raw is a byte slice; the first call only measures.
    let n = unsafe { MultiByteToWideChar(CP_ACP, flags, raw, None) };
    if n < 1 {
        return String::from_utf8_lossy(raw).into_owned();
    }
    let mut wide = vec![0u16; n as usize];
    // SAFETY: wide holds the n code units the first call asked for.
    let k = unsafe { MultiByteToWideChar(CP_ACP, flags, raw, Some(&mut wide)) };
    String::from_utf16_lossy(&wide[..k.max(0) as usize])
}

#[cfg(not(windows))]
pub fn ansi_text(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw).into_owned()
}

/// .NET's `ConvertWin32GroupString`.
pub fn group_sizes(win32: &str) -> Vec<u32> {
    if win32.is_empty() {
        return vec![3];
    }
    if win32.starts_with('0') {
        return vec![0];
    }
    let mut sizes: Vec<u32> = win32.split(';').map(|p| p.parse().unwrap_or(0)).collect();
    // a trailing 0 says "repeat the last"; without one the digits left of the
    // last group stay ungrouped
    if sizes.last() == Some(&0) {
        sizes.pop();
    } else {
        sizes.push(0);
    }
    sizes
}

/// Is there a live process at `pid`? One we may not open is there
/// ([Test-ChatqNativeAlive](src/watcher.ps1)).
#[cfg(windows)]
pub fn alive(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: the handle is closed below.
    match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
        Ok(h) => {
            let mut code = 0u32;
            // SAFETY: h is a live process handle with query rights.
            let r = unsafe { GetExitCodeProcess(h, &mut code) }.is_ok_and(|()| code == 259);
            // SAFETY: h came from OpenProcess and is closed once.
            let _ = unsafe { CloseHandle(h) };
            r
        }
        Err(e) => e.code().0 & 0xFFFF == 5,
    }
}

#[cfg(not(windows))]
pub fn alive(_pid: u32) -> bool {
    false
}

/// Is the live process at `pid` a chatqd? By its image's file name, so a
/// reused pid is not taken for one ([Test-ChatqNativeAlive](src/watcher.ps1)
/// -Chatqd).
#[cfg(windows)]
pub fn is_chatqd(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::core::PWSTR;
    // SAFETY: the handle is closed below.
    let Ok(h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return false;
    };
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: buf holds len u16s; len is updated to the length written.
    let named = unsafe {
        QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
    }
    .is_ok();
    // SAFETY: h came from OpenProcess and is closed once.
    let _ = unsafe { CloseHandle(h) };
    named
        && {
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            path.rsplit(['\\', '/'])
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case("chatqd.exe"))
        }
        && alive(pid)
}

#[cfg(not(windows))]
pub fn is_chatqd(_pid: u32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::group_sizes;

    #[test]
    fn win32_grouping_as_dotnet_reads_it() {
        assert_eq!(group_sizes("3;0"), [3]);
        assert_eq!(group_sizes("3;2;0"), [3, 2]);
        assert_eq!(group_sizes("3;2"), [3, 2, 0]);
        assert_eq!(group_sizes("0"), [0]);
        assert_eq!(group_sizes("0;0"), [0]);
        assert_eq!(group_sizes(""), [3]);
    }
}
