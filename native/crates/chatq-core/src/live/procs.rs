//! The process table: ports `ChatProcTable` / [Get-ChatProcessTable](src/overlay-data.ps1)
//! (Toolhelp32 plus `GetProcessTimes`), and what `Get-Process -Name
//! claude*,node*` and `Get-Process -Id` answer in
//! [Invoke-ChatOverlayCycle](src/overlay-data.ps1), [Read-ChatHostFiles](src/chatrm.ps1)
//! and [Get-ChatqEntryStart](src/live-chats.ps1); plus [alive] and
//! [kill_tree], which [Stop-ChatIdleProcess](src/live-chats.ps1) and
//! [Stop-ChatqTree](src/queue.ps1) are. Moved from the overlay collector's
//! `sys::procs`, which re-exports it.
//!
//! A process is opened for `PROCESS_QUERY_LIMITED_INFORMATION` alone, and
//! only to read its creation time. This module and [fsx](crate::fsx)'s
//! ReplaceFileW are the crate's `unsafe`; every Windows call is
//! `#[cfg(windows)]`. macOS reads the same table through libproc ([mac]);
//! ending a process is Windows' alone, and any other system finds nothing.

#![allow(unsafe_code)]

use super::types::Proc;

/// How far up from a claude or node process [table] reads starts: one more
/// than the five hops [Get-ChatOverlayProcessChain](src/overlay-data.ps1)
/// walks.
pub const ANCESTORS: usize = 6;

/// Every process: pid, parent, image name with `.exe` cut (case-blind) and
/// its creation FILETIME (None where `OpenProcess(LIMITED)` or
/// `GetProcessTimes` failed, or it was 0). None when the snapshot failed.
///
/// Unlike `ChatProcTable`, which opens every process, the start is read only
/// for the `claude*`/`node*` processes and their parents up to [ANCESTORS]
/// hops: the only ones whose start the pass compares (the liveness test and
/// the chains). Every other process has `created` None.
pub fn table() -> Option<Vec<Proc>> {
    let mut list = snapshot()?;
    let want = wanted(&list);
    for p in &mut list {
        if want.contains(&p.pid) {
            p.created = start_of(p.pid);
        }
    }
    Some(list)
}

/// The pids whose start [table] reads: every `claude*`/`node*` process
/// (case-blind) and its parents, [ANCESTORS] deep, stopping at a pid seen
/// before.
pub fn wanted(list: &[Proc]) -> std::collections::HashSet<u32> {
    use std::collections::{HashMap, HashSet};
    let parent: HashMap<u32, u32> = list.iter().map(|p| (p.pid, p.parent)).collect();
    let mut want = HashSet::new();
    for p in list.iter().filter(|p| is_claude_or_node(&p.name)) {
        let mut at = p.pid;
        want.insert(at);
        for _ in 0..ANCESTORS {
            match parent.get(&at) {
                Some(&pp) if pp > 0 && want.insert(pp) => at = pp,
                _ => break,
            }
        }
    }
    want
}

/// `Get-Process -Name 'claude*', 'node*'`'s test of a ProcessName: a
/// case-blind prefix.
pub fn is_claude_or_node(name: &str) -> bool {
    starts_ci(name, "claude") || starts_ci(name, "node")
}

fn starts_ci(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len()
        && s.is_char_boundary(prefix.len())
        && s[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// `[string]$p.Name -replace '\.exe$', ''`: one trailing `.exe`, any case.
pub fn strip_exe(name: &str) -> &str {
    let n = name.len();
    if n >= 4 && name.is_char_boundary(n - 4) && name[n - 4..].eq_ignore_ascii_case(".exe") {
        &name[..n - 4]
    } else {
        name
    }
}

/// [Test-ChatCodexSidebarProc](src/codex-appserver.ps1): an extension's
/// app-server runs - a process named `codex` whose parent is `Code` or
/// `Code - Insiders`, names case-blind. No command line is read.
pub fn codex_sidebar_of(list: &[Proc]) -> bool {
    let name_of: std::collections::HashMap<u32, &str> =
        list.iter().map(|p| (p.pid, strip_exe(&p.name))).collect();
    list.iter().any(|p| {
        strip_exe(&p.name).eq_ignore_ascii_case("codex")
            && name_of.get(&p.parent).is_some_and(|n| {
                n.eq_ignore_ascii_case("Code") || n.eq_ignore_ascii_case("Code - Insiders")
            })
    })
}

/// Every process, pid, parent and name with `.exe` cut, no start read
/// ([table] reads those). None when the snapshot failed, and off Windows
/// and macOS.
#[cfg(windows)]
pub fn snapshot() -> Option<Vec<Proc>> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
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
            let len = e
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..len]);
            out.push(Proc {
                pid: e.th32ProcessID,
                parent: e.th32ParentProcessID,
                name: strip_exe(&name).to_string(),
                created: None,
            });
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    Some(out)
}

#[cfg(target_os = "macos")]
pub use mac::{image_path, snapshot, start_of};

/// libproc's process table. A process that has ended but is not yet waited
/// for is not in it, as Get-Process lists none.
#[cfg(target_os = "macos")]
mod mac {
    use super::{Proc, mac_name};
    use std::ffi::{CStr, c_int, c_void};

    /// 1970-01-01 as a FILETIME, in 100 ns.
    const FILETIME_UNIX: u64 = 116_444_736_000_000_000;

    /// `flavor`'s record of `pid`, None where the kernel gives no whole one.
    /// `T` must be that flavor's struct: integers and byte arrays alone.
    unsafe fn info<T>(pid: u32, flavor: c_int) -> Option<T> {
        let pid = c_int::try_from(pid).ok()?;
        let size = size_of::<T>() as c_int;
        // SAFETY: all zeroes is a value of such a struct; the call writes at
        // most `size` bytes, which `out` has.
        unsafe {
            let mut out: T = std::mem::zeroed();
            let got = libc::proc_pidinfo(pid, flavor, 0, (&raw mut out).cast(), size);
            (got == size).then_some(out)
        }
    }

    pub fn snapshot() -> Option<Vec<Proc>> {
        // SAFETY: with no buffer it only counts.
        let n = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
        // room for what starts between the two calls
        let mut pids: Vec<c_int> = vec![0; usize::try_from(n).ok().filter(|&n| n > 0)? + 64];
        let bytes = size_of_val(pids.as_slice()) as c_int;
        // SAFETY: pids is `bytes` long.
        let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast::<c_void>(), bytes) };
        pids.truncate(usize::try_from(n).ok().filter(|&n| n > 0)?);
        Some(pids.into_iter().filter_map(row).collect())
    }

    fn row(pid: c_int) -> Option<Proc> {
        let pid = u32::try_from(pid).ok()?;
        // the short record: the whole one is refused for another user's
        // process, and a terminal's `login`, on the way up to it, is root's
        // SAFETY: the flavor's own struct.
        let i: libc::proc_bsdshortinfo = unsafe { info(pid, libc::PROC_PIDT_SHORTBSDINFO) }?;
        let comm: Vec<u8> = i
            .pbsi_comm
            .iter()
            .map(|&c| c as u8)
            .take_while(|&c| c != 0)
            .collect();
        Some(Proc {
            pid,
            parent: i.pbsi_ppid,
            name: mac_name(
                &image_path(pid).unwrap_or_default(),
                &String::from_utf8_lossy(&comm),
            ),
            created: None,
        })
    }

    pub fn start_of(pid: u32) -> Option<u64> {
        // SAFETY: the flavor's own struct.
        let i: libc::proc_bsdinfo = unsafe { info(pid, libc::PROC_PIDTBSDINFO) }?;
        (i.pbi_start_tvsec > 0)
            .then(|| FILETIME_UNIX + i.pbi_start_tvsec * 10_000_000 + i.pbi_start_tvusec * 10)
    }

    /// A process's image file.
    pub fn image_path(pid: u32) -> Option<String> {
        let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: buf is that long; the call ends what it writes with a 0.
        let n = unsafe {
            libc::proc_pidpath(
                c_int::try_from(pid).ok()?,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
            )
        };
        (n > 0)
            .then(|| CStr::from_bytes_until_nul(&buf).ok())
            .flatten()
            .map(|s| s.to_string_lossy().into_owned())
    }
}

/// A Mac process's name as every rule here compares it, which are Windows'
/// names: its image file's, but `claude` for Claude Code's own build, whose
/// file is named by its version (`.../claude/versions/2.1.9`), and `Code` for
/// VS Code's processes, `Electron` and `Code Helper (Plugin)` there. `comm`,
/// the kernel's 15 bytes of a name, stands in where there is no path.
#[cfg(any(target_os = "macos", test))]
fn mac_name(path: &str, comm: &str) -> String {
    let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
    if dir.ends_with("/claude/versions") {
        return "claude".into();
    }
    // its own programs alone: rg, in the same app, is no window
    if dir.ends_with("/MacOS") {
        for (app, name) in [
            ("/Visual Studio Code.app/", "Code"),
            ("/Visual Studio Code - Insiders.app/", "Code - Insiders"),
        ] {
            if path.contains(app) {
                return name.into();
            }
        }
    }
    if file.is_empty() { comm } else { file }.to_string()
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn snapshot() -> Option<Vec<Proc>> {
    None
}

/// One process's creation FILETIME (`(Get-Process -Id $pid).StartTime`),
/// None when it is gone or cannot be read.
#[cfg(windows)]
pub fn start_of(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    if pid == 0 {
        return None;
    }
    // SAFETY: the handle is closed before returning; the four FILETIMEs are
    // valid out pointers.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut t = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut t;
        let ok = GetProcessTimes(h, created, exited, kernel, user).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return None;
        }
        let ft = (u64::from(t[0].dwHighDateTime) << 32) | u64::from(t[0].dwLowDateTime);
        // `created <= 0` is no start: a long, so the top bit is negative too
        (ft > 0 && ft <= i64::MAX as u64).then_some(ft)
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn start_of(_pid: u32) -> Option<u64> {
    None
}

/// Has the process with this pid exited, though a handle someone holds
/// keeps it open by pid? VS Code's main process holds its extension hosts'
/// handles for hours after they exit, and [start_of] still reads such a
/// one's start. Get-Process lists no exited process.
#[cfg(windows)]
pub fn exited(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    if pid == 0 {
        return false;
    }
    // SAFETY: the handle is closed before returning; the four FILETIMEs are
    // valid out pointers.
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut t = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut t;
        let ok = GetProcessTimes(h, created, exited, kernel, user).is_ok();
        let _ = CloseHandle(h);
        ok && (t[1].dwHighDateTime | t[1].dwLowDateTime) != 0
    }
}

#[cfg(not(windows))]
pub fn exited(_pid: u32) -> bool {
    false
}

/// `Get-Process -Id $pid`'s answer: the pid is in a fresh Toolhelp snapshot.
/// Never `OpenProcess` or [start_of]: VS Code's main process holds handles to
/// exited extension hosts for hours, so both succeed on a dead pid while
/// Get-Process lists none. False where the snapshot failed.
pub fn alive(pid: u32) -> bool {
    snapshot().is_some_and(|list| list.iter().any(|p| p.pid == pid))
}

/// [Stop-ChatqTree](src/queue.ps1) on Windows: `taskkill.exe /PID n /T /F`,
/// the CLI's own children (shells, MCP servers) taken with it. By absolute
/// path under `%SystemRoot%`, since the exe may run from an extension's
/// payload folder and PATH is not searched; no console window. True when it
/// exited 0. PowerShell ignores taskkill's result; a caller here that must
/// not say "ended" for a live process checks [alive] after a false.
#[cfg(windows)]
pub fn kill_tree(pid: u32) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let exe = std::path::Path::new(&root)
        .join("System32")
        .join("taskkill.exe");
    Command::new(exe)
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success())
}

/// Off Windows nothing is ended here (DEFERRED "Ending a chat's process off
/// Windows").
#[cfg(not(windows))]
pub fn kill_tree(_pid: u32) -> bool {
    false
}

/// How long [kill_tree_bounded] waits for taskkill.
pub const KILL_BOUND: std::time::Duration = std::time::Duration::from_secs(15);

/// [kill_tree], but taskkill is waited for `bound` at most and then killed
/// itself: a caller that runs in process (chatq-mcp's `run_stop`) must not
/// hang on it. False when it did not exit 0 in time. [kill_tree] stays as it
/// was, for the callers that have no one to keep waiting.
#[cfg(windows)]
pub fn kill_tree_bounded(pid: u32, bound: std::time::Duration) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::Instant;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let exe = std::path::Path::new(&root)
        .join("System32")
        .join("taskkill.exe");
    let Ok(mut child) = Command::new(exe)
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    else {
        return false;
    };
    let until = Instant::now() + bound;
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return s.success(),
            Ok(None) if Instant::now() < until => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

#[cfg(not(windows))]
pub fn kill_tree_bounded(_pid: u32, _bound: std::time::Duration) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lose_one_exe_and_match_by_prefix() {
        assert_eq!(strip_exe("claude.EXE"), "claude");
        assert_eq!(strip_exe("node.exe.exe"), "node.exe");
        assert_eq!(strip_exe("exe"), "exe");
        assert!(is_claude_or_node("Claude"));
        assert!(is_claude_or_node("nodejs"));
        assert!(!is_claude_or_node("xnode"));
        assert!(!is_claude_or_node("cla"));
    }

    #[test]
    fn a_macs_names_are_the_ones_compared() {
        for (path, want) in [
            ("/Users/u/.local/share/claude/versions/2.1.9", "claude"),
            ("/opt/homebrew/bin/claude", "claude"),
            (
                "/Applications/Visual Studio Code.app/Contents/MacOS/Electron",
                "Code",
            ),
            (
                "/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper (Plugin).app/Contents/MacOS/Code Helper (Plugin)",
                "Code",
            ),
            (
                "/Applications/Visual Studio Code - Insiders.app/Contents/MacOS/Electron",
                "Code - Insiders",
            ),
            (
                "/Applications/Visual Studio Code.app/Contents/Resources/app/node_modules/@vscode/ripgrep/bin/rg",
                "rg",
            ),
            ("/Applications/iTerm.app/Contents/MacOS/iTerm2", "iTerm2"),
            ("", "login"),
        ] {
            assert_eq!(mac_name(path, "login"), want, "{path}");
        }
    }

    #[test]
    fn an_extension_app_server_is_a_codex_under_code() {
        let p = |pid, parent, name: &str| Proc {
            pid,
            parent,
            name: name.into(),
            created: None,
        };
        assert!(codex_sidebar_of(&[p(1, 0, "Code"), p(2, 1, "codex")]));
        assert!(codex_sidebar_of(&[
            p(1, 0, "code - insiders"),
            p(2, 1, "CODEX")
        ]));
        assert!(!codex_sidebar_of(&[p(1, 0, "pwsh"), p(2, 1, "codex")]));
        assert!(!codex_sidebar_of(&[p(1, 0, "Code"), p(2, 1, "codex-x")]));
        assert!(!codex_sidebar_of(&[p(2, 7, "codex")]));
        assert!(!codex_sidebar_of(&[]));
    }

    #[test]
    fn starts_are_read_for_claude_node_and_their_parents() {
        let p = |pid, parent, name: &str| Proc {
            pid,
            parent,
            name: name.into(),
            created: None,
        };
        let list = vec![
            p(1, 0, "System"),
            p(10, 1, "explorer"),
            p(20, 10, "Code"),
            p(30, 20, "Code"),
            p(40, 30, "claude"),
            p(50, 1, "other"),
            p(60, 60, "node"),
        ];
        let mut w: Vec<u32> = wanted(&list).into_iter().collect();
        w.sort();
        assert_eq!(w, [1, 10, 20, 30, 40, 60]);
    }

    #[cfg(windows)]
    #[test]
    fn a_bounded_kill_ends_the_tree_and_a_dead_pid_is_false() {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        let mut sleeper = Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(Stdio::null())
            .creation_flags(0x0800_0000)
            .spawn()
            .unwrap();
        let pid = sleeper.id();
        assert!(alive(pid));
        assert!(kill_tree_bounded(pid, KILL_BOUND));
        sleeper.wait().unwrap();
        assert!(!alive(pid));
        // taskkill exits 128 for a pid that is gone
        assert!(!kill_tree_bounded(pid, KILL_BOUND));
    }

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn the_table_holds_this_process_and_its_start() {
        let me = std::process::id();
        let t = table().expect("a process list");
        assert!(t.iter().any(|p| p.pid == me));
        assert!(start_of(me).is_some());
        assert!(alive(me));
    }
}
