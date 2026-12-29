//! The process table's callers in the collector: a process's image file and
//! session, and the sign-in time ([sign_in_at]), from the shell's processes'
//! sessions and starts. The table itself (`table`, `snapshot`, `start_of`,
//! `exited`, `wanted`, `is_claude_or_node`, `strip_exe`) moved to chatq-core's
//! `live::procs`, so chatqd can use it, and is re-exported here at its old
//! path.
//!
//! A process is opened for `PROCESS_QUERY_LIMITED_INFORMATION` alone, and
//! only to read its creation time.

use crate::types::Proc;

pub use chatq_core::live::procs::{
    ANCESTORS, exited, is_claude_or_node, snapshot, start_of, strip_exe, table, wanted,
};

/// One process's image file (`(Get-Process -Id $pid).Path`), None when it
/// is gone or cannot be read. Opened for `PROCESS_QUERY_LIMITED_INFORMATION`
/// alone, as [start_of] is.
#[cfg(windows)]
pub fn image_path(pid: u32) -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::core::PWSTR;
    if pid == 0 {
        return None;
    }
    // 32767 UTF-16 units is the longest path Windows holds
    let mut buf = vec![0u16; 32768];
    let mut len = buf.len() as u32;
    // SAFETY: the handle is closed before returning; buf holds len units, and
    // len is a valid in/out pointer the call shortens to the text's length.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let ok =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
                .is_ok();
        let _ = CloseHandle(h);
        if !ok || len == 0 {
            return None;
        }
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

#[cfg(target_os = "macos")]
pub use chatq_core::live::procs::image_path;

#[cfg(not(any(windows, target_os = "macos")))]
pub fn image_path(_pid: u32) -> Option<String> {
    None
}

/// A process's session (`Process.SessionId`), None where it is gone or
/// Windows will not say. No handle is opened.
#[cfg(windows)]
pub fn session_of(pid: u32) -> Option<u32> {
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    let mut s = 0u32;
    // SAFETY: s is a valid out pointer for the call.
    unsafe { ProcessIdToSessionId(pid, &mut s) }.ok()?;
    Some(s)
}

#[cfg(not(windows))]
pub fn session_of(_pid: u32) -> Option<u32> {
    None
}

/// FILETIME at 1970-01-01, in 100 ns.
const FILETIME_UNIX: u64 = 116_444_736_000_000_000;

/// When this sign-in to Windows began, in epoch ms, as
/// [Get-ChatShellSignInAt](src/shell.ps1) reads it ([sign_in_from]); None
/// off Windows, where none is looked for.
// Deferred: DEFERRED.md "A close on macOS does not hold"
pub fn sign_in_at() -> Option<i64> {
    let own = session_of(std::process::id())?;
    sign_in_from(&snapshot()?, own, session_of, start_of)
}

/// [Get-ChatShellSignInAt](src/shell.ps1) over `list`: the earliest start
/// of a `sihost` (the name in any case, as GetProcessesByName's) in session
/// `own`, else of an `explorer`, one whose session or start does not read
/// passed over; that FILETIME as `ToUnixTimeMilliseconds` gives it, the
/// milliseconds floored. None where neither name has one.
pub fn sign_in_from(
    list: &[Proc],
    own: u32,
    session: impl Fn(u32) -> Option<u32>,
    start: impl Fn(u32) -> Option<u64>,
) -> Option<i64> {
    ["sihost", "explorer"].iter().find_map(|name| {
        let first = list
            .iter()
            .filter(|p| p.name.eq_ignore_ascii_case(name) && session(p.pid) == Some(own))
            .filter_map(|p| start(p.pid))
            .min()?;
        let since = first.checked_sub(FILETIME_UNIX)?;
        i64::try_from(since / 10_000).ok()
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sign_in_is_this_sessions_first_sihost_else_its_first_explorer() {
        let p = |pid, name: &str| Proc {
            pid,
            parent: 0,
            name: name.into(),
            created: None,
        };
        let ms = |m: u64| FILETIME_UNIX + m * 10_000;
        // pid: its session and start
        let seat = |pid: u32| match pid {
            1 => (Some(1), Some(ms(5_000))),
            2 => (Some(1), Some(ms(3_000) + 9_999)),
            3 => (Some(2), Some(ms(1_000))),
            4 => (Some(1), None),
            5 => (None, Some(ms(10))),
            6 => (Some(1), Some(ms(2_000))),
            _ => (None, None),
        };
        let pick = |list: &[Proc]| sign_in_from(list, 1, |pid| seat(pid).0, |pid| seat(pid).1);
        // another session's, one with no start or no session, passed over;
        // the earliest, its part of a millisecond dropped
        let list = [
            p(1, "sihost"),
            p(2, "SiHost"),
            p(3, "sihost"),
            p(4, "sihost"),
            p(5, "sihost"),
            p(6, "explorer"),
        ];
        assert_eq!(pick(&list), Some(3_000));
        // Explorer only where no sihost of this session has a start
        assert_eq!(pick(&list[2..]), Some(2_000));
        assert_eq!(pick(&list[2..5]), None);
        assert_eq!(pick(&[p(1, "sihost.exe"), p(2, "explorerx")]), None);
        // a start before 1970 is none
        assert_eq!(
            sign_in_from(&[p(1, "sihost")], 1, |_| Some(1), |_| Some(5)),
            None
        );
    }

    #[cfg(windows)]
    #[test]
    fn this_sign_in_is_before_this_process() {
        let me = std::process::id();
        assert!(session_of(me).is_some());
        // a session with no shell (a service's) has none
        let shell = snapshot().unwrap().iter().any(|p| {
            ["sihost", "explorer"]
                .iter()
                .any(|n| p.name.eq_ignore_ascii_case(n))
                && session_of(p.pid) == session_of(me)
                && start_of(p.pid).is_some()
        });
        assert_eq!(sign_in_at().is_some(), shell);
        assert_eq!(sign_in_at(), sign_in_at());
        if let Some(at) = sign_in_at() {
            let ft = start_of(me).unwrap();
            let mine = ((ft - FILETIME_UNIX) / 10_000) as i64;
            assert!(at > 0 && at <= mine, "{at} {mine}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn this_process_has_an_image_and_pid_0_has_none() {
        let me = std::env::current_exe().unwrap();
        let got = image_path(std::process::id()).expect("an image path");
        assert!(got.eq_ignore_ascii_case(&me.to_string_lossy().replace("\\\\?\\", "")));
        assert_eq!(image_path(0), None);
    }

    /// Windows' own list, not a fake one. [table] reads a start for claude
    /// and node chains alone, so this process's start is [start_of]'s.
    #[cfg(windows)]
    #[test]
    fn the_real_list_holds_this_process_by_name_parent_and_start() {
        use std::process::{Command, Stdio};
        let me = std::process::id();
        // a child that ends once its input closes: a parent known for sure
        let mut child = Command::new("cmd")
            .args(["/d", "/c", "pause"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("cmd");
        let list = table();
        drop(child.stdin.take());
        child.wait().expect("the child");
        let list = list.expect("the process list");
        let exe = std::env::current_exe().unwrap();
        let stem = exe.file_stem().unwrap().to_string_lossy().into_owned();
        let mine = list.iter().find(|p| p.pid == me).expect("this process");
        assert!(mine.name.eq_ignore_ascii_case(&stem), "{}", mine.name);
        let kid = list
            .iter()
            .find(|p| p.pid == child.id())
            .expect("the child");
        assert_eq!((kid.name.to_lowercase(), kid.parent), ("cmd".into(), me));
        let at = start_of(me).expect("a start");
        assert!(at > FILETIME_UNIX && mine.created.is_none_or(|c| c == at));
    }
}
