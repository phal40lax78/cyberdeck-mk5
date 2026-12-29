//! What the overlay starts: a watcher or the outbox's sender to outlive it
//! ([launch]), and the next host with its handle kept ([launch_kept]).
//! On a Unix each is started in a session of its own, and each usage child
//! (usage_fetch/proc.rs) leads a process group of its own ([kill_group]).

use std::io;
use std::time::Duration;

/// A watcher started to outlive this process
/// (a launch): `exe args` in `cwd`,
/// suspended, `before_run` called with its pid, then resumed - as chatqd's own
/// respawn does it - so a native launch can leave pending.json before its
/// child could ack it. No job object, no handle kept: the watcher is no one's
/// child to end. Returns the pid.
#[cfg(windows)]
pub fn launch(
    exe: &str,
    args: &[String],
    cwd: &str,
    before_run: &mut dyn FnMut(u32),
) -> io::Result<u32> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        CREATE_SUSPENDED, CreateProcessW, PROCESS_INFORMATION, ResumeThread, STARTUPINFOW,
        TerminateProcess,
    };
    use windows::core::{HSTRING, PCWSTR, PWSTR};
    let mut line: Vec<u16> = command_line(exe, args).encode_utf16().chain([0]).collect();
    let cwd = HSTRING::from(cwd);
    let si = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY: line is a mutable NUL-terminated buffer that outlives the
    // call, as are cwd and si; pi is a valid out pointer. No handle is
    // inherited.
    unsafe {
        CreateProcessW(
            PCWSTR::null(),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_SUSPENDED,
            None,
            &cwd,
            &si,
            &mut pi,
        )
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    before_run(pi.dwProcessId);
    // SAFETY: hThread is the suspended main thread just created.
    let resumed = unsafe { ResumeThread(pi.hThread) } != u32::MAX;
    // one that cannot be resumed would sit suspended for good: ended, so the
    // caller sees a launch that failed
    let err = (!resumed).then(|| {
        let e = io::Error::last_os_error();
        // SAFETY: hProcess is the one CreateProcessW just gave.
        let _ = unsafe { TerminateProcess(pi.hProcess, 1) };
        e
    });
    // SAFETY: both handles came from CreateProcessW and are closed once.
    unsafe {
        let _ = CloseHandle(pi.hThread);
        let _ = CloseHandle(pi.hProcess);
    }
    match err {
        Some(e) => Err(e),
        None => Ok(pi.dwProcessId),
    }
}

/// `exe args` in `cwd` in a session of its own, stdio on null: a terminal's
/// Ctrl+C or its close does not reach it. chatqd's own start
/// (chatqd/src/sys/mac.rs) writes watcher.out; this one has no folder for
/// it, and needs none: chatqd writes chatqd.log.
#[cfg(unix)]
fn detached(exe: &str, args: &[String], cwd: &str) -> std::process::Command {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    let mut c = std::process::Command::new(exe);
    c.args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // SAFETY: setsid is async-signal-safe, and it is all that runs between
    // fork and exec.
    unsafe {
        c.pre_exec(|| match libc::setsid() {
            -1 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        });
    }
    c
}

/// [launch] on a Unix. Unlike Windows the child already runs when
/// `before_run` is called, so it can ack before anything done there: what
/// its ack must find is written before this is called (respawn.rs).
#[cfg(unix)]
pub fn launch(
    exe: &str,
    args: &[String],
    cwd: &str,
    before_run: &mut dyn FnMut(u32),
) -> io::Result<u32> {
    let mut child = detached(exe, args, cwd).spawn()?;
    let pid = child.id();
    before_run(pid);
    // waited for on a thread of its own, else each outbox sender and each
    // ended watcher stays a zombie for the host's life
    std::thread::spawn(move || child.wait());
    Ok(pid)
}

/// SIGKILL to the group `pid` leads. Only for a child started with
/// process_group(0) and not yet waited for, so the pid is still its own.
/// Never for 0 or 1.
#[cfg(unix)]
pub fn kill_group(pid: u32) {
    if let Ok(pid) = libc::pid_t::try_from(pid)
        && pid > 1
    {
        // SAFETY: a signal to a group; a gone one is no harm.
        unsafe { libc::kill(-pid, libc::SIGKILL) };
    }
}

/// A process started by [launch_kept], its handle kept for the exit code.
/// Dropping it closes the handle and leaves the process running.
pub use kept::Kept;

/// `exe args` in `cwd`, hidden as `Start-Process -WindowStyle Hidden` starts
/// it, with this process's environment less `env_remove`: the overlay's host
/// as its launcher starts it (host/launch.rs). No job, so it outlives this
/// process, and no handle inherited, so no pipe of the caller's is held open
/// by it. The exe is given by its full path, so none is searched for.
pub fn launch_kept(exe: &str, args: &[String], cwd: &str, env_remove: &[&str]) -> io::Result<Kept> {
    kept::launch(exe, args, cwd, env_remove)
}

/// [launch_kept] of a program with a window of its own, so not started
/// hidden: a GUI exe's first ShowWindow honours SW_HIDE.
#[cfg(windows)]
pub fn launch_shown(exe: &str, args: &[String], cwd: &str) -> io::Result<Kept> {
    kept::launch_as(exe, args, cwd, &[], false)
}

/// Waits until `pid` has ended, at most `limit`; at once where there is no
/// such process to open.
pub fn wait_pid(pid: u32, limit: Duration) {
    kept::wait_pid(pid, limit)
}

#[cfg(windows)]
mod kept {
    use std::io;
    use std::time::Duration;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{
        CREATE_UNICODE_ENVIRONMENT, CreateProcessW, GetExitCodeProcess, OpenProcess,
        PROCESS_INFORMATION, PROCESS_SYNCHRONIZE, STARTF_USESHOWWINDOW, STARTUPINFOW,
        TerminateProcess, WaitForSingleObject,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use windows::core::{HSTRING, PWSTR};

    pub struct Kept {
        process: HANDLE,
        pid: u32,
    }

    /// This process's environment less `remove`, as CreateProcessW takes it.
    fn env_block(remove: &[&str]) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        let mut block = Vec::new();
        for (k, v) in std::env::vars_os() {
            if remove
                .iter()
                .any(|r| k.to_str().is_some_and(|k| k.eq_ignore_ascii_case(r)))
            {
                continue;
            }
            block.extend(k.encode_wide());
            block.push(u16::from(b'='));
            block.extend(v.encode_wide());
            block.push(0);
        }
        block.push(0);
        block
    }

    pub fn launch(exe: &str, args: &[String], cwd: &str, env_remove: &[&str]) -> io::Result<Kept> {
        launch_as(exe, args, cwd, env_remove, true)
    }

    pub fn launch_as(
        exe: &str,
        args: &[String],
        cwd: &str,
        env_remove: &[&str],
        hidden: bool,
    ) -> io::Result<Kept> {
        let mut line: Vec<u16> = super::command_line(exe, args)
            .encode_utf16()
            .chain([0])
            .collect();
        let (app, cwd) = (HSTRING::from(exe), HSTRING::from(cwd));
        let env = env_block(env_remove);
        let si = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            dwFlags: if hidden {
                STARTF_USESHOWWINDOW
            } else {
                Default::default()
            },
            wShowWindow: SW_HIDE.0 as u16,
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        // SAFETY: line is a mutable NUL-terminated buffer and env a double-
        // NUL-terminated UTF-16 block, both outliving the call, as app, cwd
        // and si do; pi is a valid out pointer. No handle is inherited.
        unsafe {
            CreateProcessW(
                &app,
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_UNICODE_ENVIRONMENT,
                Some(env.as_ptr().cast()),
                &cwd,
                &si,
                &mut pi,
            )
        }
        .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
        // SAFETY: hThread came from CreateProcessW and is closed once.
        let _ = unsafe { CloseHandle(pi.hThread) };
        Ok(Kept {
            process: pi.hProcess,
            pid: pi.dwProcessId,
        })
    }

    impl Kept {
        pub fn pid(&self) -> u32 {
            self.pid
        }

        /// The exit code, None while it runs.
        pub fn code(&self) -> Option<i32> {
            // SAFETY: the live process handle CreateProcessW gave.
            if unsafe { WaitForSingleObject(self.process, 0) } != WAIT_OBJECT_0 {
                return None;
            }
            let mut code = 0u32;
            // SAFETY: as above; code is a valid out pointer.
            unsafe { GetExitCodeProcess(self.process, &mut code) }.ok()?;
            Some(code as i32)
        }

        pub fn kill(&mut self) {
            // SAFETY: the live process handle CreateProcessW gave, all access.
            let _ = unsafe { TerminateProcess(self.process, 1) };
        }
    }

    impl Drop for Kept {
        fn drop(&mut self) {
            // SAFETY: the handle CreateProcessW gave, closed once.
            let _ = unsafe { CloseHandle(self.process) };
        }
    }

    pub fn wait_pid(pid: u32, limit: Duration) {
        let ms = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: the handle is waited on and closed once, here alone.
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                let _ = WaitForSingleObject(h, ms);
                let _ = CloseHandle(h);
            }
        }
    }
}

/// On a Unix: std's child in a session of its own ([super::detached]).
#[cfg(unix)]
mod kept {
    use std::cell::RefCell;
    use std::io;
    use std::os::unix::process::ExitStatusExt;
    use std::process::Child;
    use std::time::{Duration, Instant};

    /// try_wait needs the child mutably, [Kept::code] does not.
    pub struct Kept(RefCell<Child>);

    pub fn launch(exe: &str, args: &[String], cwd: &str, env_remove: &[&str]) -> io::Result<Kept> {
        let mut c = super::detached(exe, args, cwd);
        for k in env_remove {
            c.env_remove(k);
        }
        c.spawn().map(|child| Kept(RefCell::new(child)))
    }

    impl Kept {
        pub fn pid(&self) -> u32 {
            self.0.borrow().id()
        }

        /// The exit code, 128 + the signal for a killed one; None while it
        /// runs.
        pub fn code(&self) -> Option<i32> {
            let s = self.0.borrow_mut().try_wait().ok()??;
            s.code().or_else(|| s.signal().map(|n| 128 + n))
        }

        pub fn kill(&mut self) {
            let c = self.0.get_mut();
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// Polled: there is no handle to wait on for a process not one's child.
    /// [crate::sys::alive] lists no zombie.
    pub fn wait_pid(pid: u32, limit: Duration) {
        let until = Instant::now() + limit;
        while crate::sys::alive(pid) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// The Windows command line of a launch: the exe always quoted, as .NET
/// quotes it, then the arguments' line.
pub fn command_line(exe: &str, args: &[String]) -> String {
    format!("\"{exe}\" {}", chatq_core::argline::arg_line(args))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::time::Instant;

    fn cmd(script: &str) -> (String, Vec<String>) {
        (
            std::env::var("ComSpec").unwrap(),
            vec!["/c".into(), script.into()],
        )
    }

    /// `code()` once it ended, 30 s at most.
    fn ended(k: &Kept) -> i32 {
        for _ in 0..600 {
            if let Some(c) = k.code() {
                return c;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("it never ended");
    }

    fn fresh(name: &str) -> std::path::PathBuf {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::path::absolute(&dir).unwrap()
    }

    #[test]
    fn a_kept_start_gives_its_exit_code() {
        let (exe, args) = cmd("exit 3");
        let k = launch_kept(&exe, &args, env!("CARGO_MANIFEST_DIR"), &[]).unwrap();
        assert!(k.pid() > 0);
        assert_eq!(ended(&k), 3);
        assert!(launch_kept(r"C:\no\such.exe", &[], ".", &[]).is_err());
    }

    #[test]
    fn a_kept_start_outlives_its_handle() {
        let dir = fresh("collect-kept-drop");
        let at = dir.join("done.txt");
        let (exe, args) = cmd("ping -n 3 127.0.0.1 >nul & echo x>done.txt");
        let k = launch_kept(&exe, &args, &dir.to_string_lossy(), &[]).unwrap();
        assert_eq!(k.code(), None);
        drop(k);
        let there = (0..600).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            at.exists()
        });
        assert!(there, "the child went with its handle");
    }

    #[test]
    fn a_kept_start_has_the_environment_less_what_is_named() {
        let dir = fresh("collect-kept-env");
        // two names every Windows process has, one taken out in another
        // case, so nothing has to be set here
        let (exe, args) = cmd("set SystemDrive >a.txt 2>nul & set SystemRoot >b.txt");
        let k = launch_kept(&exe, &args, &dir.to_string_lossy(), &["systemdrive"]).unwrap();
        ended(&k);
        let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_default();
        assert_eq!(read("a.txt"), "", "SystemDrive reached the child");
        // any case: Git Bash hands its children SYSTEMROOT
        let kept = read("b.txt").to_lowercase();
        assert!(kept.starts_with("systemroot="), "{kept}");
    }

    #[test]
    fn wait_pid_waits_for_a_live_one_and_not_for_a_gone_one() {
        let (exe, args) = cmd("ping -n 3 127.0.0.1 >nul");
        let k = launch_kept(&exe, &args, env!("CARGO_MANIFEST_DIR"), &[]).unwrap();
        let t = Instant::now();
        wait_pid(k.pid(), Duration::from_millis(300));
        assert!(
            t.elapsed() >= Duration::from_millis(250),
            "{:?}",
            t.elapsed()
        );
        assert_eq!(k.code(), None);
        wait_pid(k.pid(), Duration::from_secs(30));
        assert_eq!(k.code(), Some(0));
        let pid = k.pid();
        drop(k);
        let t = Instant::now();
        wait_pid(pid, Duration::from_secs(30));
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    }
}

/// Linted on Windows, run only on a Mac.
#[cfg(all(test, target_os = "macos"))]
mod mac_tests {
    use super::*;
    use std::time::Instant;

    fn sh(script: &str) -> (&'static str, Vec<String>) {
        ("/bin/sh", vec!["-c".into(), script.into()])
    }

    fn fresh(name: &str) -> std::path::PathBuf {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::path::absolute(&dir).unwrap()
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let end = Instant::now() + Duration::from_secs(30);
        while !done() {
            assert!(Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn a_kept_start_has_a_session_of_its_own_and_gives_its_code() {
        let (exe, args) = sh("sleep 1; exit 3");
        let k = launch_kept(exe, &args, "/", &[]).unwrap();
        assert_eq!(k.code(), None);
        let pid = k.pid() as libc::pid_t;
        // SAFETY: a read of the child's session.
        assert_eq!(unsafe { libc::getsid(pid) }, pid);
        until("it never ended", || k.code().is_some());
        assert_eq!(k.code(), Some(3));
        let mut k = launch_kept("/bin/sleep", &["30".into()], "/", &[]).unwrap();
        k.kill();
        assert_eq!(k.code(), Some(128 + libc::SIGKILL));
    }

    #[test]
    fn a_kept_start_has_the_environment_less_what_is_named() {
        let dir = fresh("collect-mac-env");
        let (exe, args) = sh("env > env.txt");
        let k = launch_kept(exe, &args, &dir.to_string_lossy(), &["HOME"]).unwrap();
        until("it never ended", || k.code().is_some());
        let env = std::fs::read_to_string(dir.join("env.txt")).unwrap();
        assert!(!env.lines().any(|l| l.starts_with("HOME=")), "{env}");
        assert!(env.lines().any(|l| l.starts_with("PATH=")), "{env}");
    }

    #[test]
    fn wait_pid_waits_for_a_live_one_and_not_for_an_ended_one() {
        let k = launch_kept("/bin/sleep", &["2".into()], "/", &[]).unwrap();
        let t = Instant::now();
        wait_pid(k.pid(), Duration::from_millis(300));
        assert!(
            t.elapsed() >= Duration::from_millis(300),
            "{:?}",
            t.elapsed()
        );
        until("it never ended", || k.code().is_some());
        let t = Instant::now();
        wait_pid(k.pid(), Duration::from_secs(30));
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    }

    #[test]
    fn a_launched_child_that_ended_is_reaped() {
        let pid = launch("/usr/bin/true", &[], "/", &mut |_| {}).unwrap();
        // a zombie still answers signal 0
        // SAFETY: signal 0 checks for the process and delivers nothing.
        until("it stayed a zombie", || unsafe {
            libc::kill(pid as libc::pid_t, 0) != 0
        });
    }
}
