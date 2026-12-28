//! The overlay's half of a PowerShell step's launch ([chatq_core::step::Spawn],
//! SPEC 3.9): `CreateProcessW` with `CREATE_NO_WINDOW`, so a step has no
//! console at all, its handle kept for the exit code and, once it ended,
//! its peak private bytes; and this process's own start ticks, which the
//! step checks its parent by. The only process this module starts, the
//! only one whose handle it holds and the only one it can end
//! ([Waited::kill]): the step it started, and what that step started in
//! turn - each step runs in a job object of its own, so a kill ends its
//! whole tree (a usage step's gh and codex app-server). A step that ends
//! on its own leaves what it started running: the job is never killed
//! when its handle closes.
//!
//! On a Unix a step, and each usage child (usage_fetch/proc.rs), leads a
//! process group of its own in place of the job ([kill_group]), and a
//! watcher or a host is started in a session of its own. None of it has
//! run on a Mac.

use std::io;
use std::time::Duration;

/// [Spawn](chatq_core::step::Spawn) for the overlay's steps.
pub struct Os;

impl chatq_core::step::Spawn for Os {
    type Child = Waited;
    fn spawn(&self, exe: &str, args: &[String], cwd: &str) -> io::Result<Waited> {
        imp::spawn(exe, args, cwd)
    }
    fn own_start_ticks(&self) -> io::Result<i64> {
        imp::own_start_ticks()
    }
}

impl chatq_core::step::Child for Waited {
    fn wait(&mut self, timeout: Duration) -> Option<i32> {
        imp::wait(self, timeout)
    }
}

pub use imp::Waited;

/// .NET ticks at 1601-01-01, the FILETIME epoch.
const FILETIME_TICKS: i64 = 504_911_232_000_000_000;

/// What a watcher's launch is ([launch]): a PowerShell watcher has a console
/// of its own, hidden, as `Start-Process -WindowStyle Hidden` gives it; chatqd
/// is a GUI-subsystem exe and has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ps,
    Native,
}

/// A watcher started to outlive this process
/// ([Start-ChatqWatcherProcess](src/watcher.ps1)): `exe args` in `cwd`,
/// suspended, `before_run` called with its pid, then resumed - as chatqd's own
/// respawn does it - so a native launch can leave pending.json before its
/// child could ack it. No job object, no handle kept: the watcher is no one's
/// child to end. Returns the pid.
#[cfg(windows)]
pub fn launch(
    kind: Kind,
    exe: &str,
    args: &[String],
    cwd: &str,
    before_run: &mut dyn FnMut(u32),
) -> io::Result<u32> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        CREATE_NEW_CONSOLE, CREATE_SUSPENDED, CreateProcessW, PROCESS_INFORMATION, ResumeThread,
        STARTF_USESHOWWINDOW, STARTUPINFOW, TerminateProcess,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use windows::core::{HSTRING, PCWSTR, PWSTR};
    let mut line: Vec<u16> = command_line(exe, args).encode_utf16().chain([0]).collect();
    let cwd = HSTRING::from(cwd);
    let mut flags = CREATE_SUSPENDED;
    let mut si = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    if kind == Kind::Ps {
        flags |= CREATE_NEW_CONSOLE;
        si.dwFlags = STARTF_USESHOWWINDOW;
        si.wShowWindow = SW_HIDE.0 as u16;
    }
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
            flags,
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
/// it, and needs none: PowerShell's launch text logs its own failure, and
/// chatqd writes chatqd.log.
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
    _kind: Kind,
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
        let mut line: Vec<u16> = super::command_line(exe, args)
            .encode_utf16()
            .chain([0])
            .collect();
        let (app, cwd) = (HSTRING::from(exe), HSTRING::from(cwd));
        let env = env_block(env_remove);
        let si = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            dwFlags: STARTF_USESHOWWINDOW,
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
/// quotes it, then [ConvertTo-ChatqArgLine](src/queue.ps1)'s line.
pub fn command_line(exe: &str, args: &[String]) -> String {
    format!("\"{exe}\" {}", chatq_core::argline::arg_line(args))
}

#[cfg(windows)]
mod imp {
    use super::FILETIME_TICKS;
    use std::io;
    use std::time::Duration;
    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
    };
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, CreateProcessW, GetCurrentProcess, GetExitCodeProcess,
        GetProcessTimes, PROCESS_INFORMATION, ResumeThread, STARTUPINFOW, TerminateProcess,
        WaitForSingleObject,
    };
    use windows::core::{HSTRING, PCWSTR, PWSTR};

    /// A step's process, its handle kept for the exit code and the memory
    /// figures, and the job it runs in, None where it could not be put in
    /// one; both closed when this goes.
    pub struct Waited(HANDLE, Option<HANDLE>);

    pub fn spawn(exe: &str, args: &[String], cwd: &str) -> io::Result<Waited> {
        let mut line: Vec<u16> = super::command_line(exe, args)
            .encode_utf16()
            .chain([0])
            .collect();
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
                CREATE_NO_WINDOW | CREATE_SUSPENDED,
                None,
                &cwd,
                &si,
                &mut pi,
            )
        }
        .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
        // Started suspended, so it is in its job before it can start
        // anything. A job that cannot be made or joined leaves the step
        // as it was before jobs: TerminateProcess alone.
        let job = job_for(pi.hProcess);
        // SAFETY: hThread is the live main thread handle CreateProcessW gave.
        let resumed = unsafe { ResumeThread(pi.hThread) } != u32::MAX;
        let why = (!resumed).then(io::Error::last_os_error);
        close(pi.hThread);
        let mut w = Waited(pi.hProcess, job);
        // one left suspended would only be killed at its limit, counted as
        // PowerShell not starting: a launch that failed, said so
        if let Some(e) = why {
            w.kill();
            return Err(e);
        }
        Ok(w)
    }

    /// A job of its own for `process`, with no limits and no kill on close.
    fn job_for(process: HANDLE) -> Option<HANDLE> {
        // SAFETY: no attributes, no name; the handle is ours to close.
        let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }.ok()?;
        // SAFETY: both are live handles; process came from CreateProcessW
        // with all access.
        match unsafe { AssignProcessToJobObject(job, process) } {
            Ok(()) => Some(job),
            Err(_) => {
                close(job);
                None
            }
        }
    }

    fn close(h: HANDLE) {
        // SAFETY: h came from CreateProcessW or CreateJobObjectW and is
        // closed once.
        let _ = unsafe { CloseHandle(h) };
    }

    pub fn wait(w: &mut Waited, timeout: Duration) -> Option<i32> {
        let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: w.0 is the live process handle CreateProcessW gave.
        if unsafe { WaitForSingleObject(w.0, ms) } != WAIT_OBJECT_0 {
            return None;
        }
        let mut code = 0u32;
        // SAFETY: as above; code is a valid out pointer.
        unsafe { GetExitCodeProcess(w.0, &mut code) }.ok()?;
        Some(code as i32)
    }

    impl Waited {
        /// Ends the step at once, and every process in its job - what it
        /// started, and what those started (`TerminateJobObject`, exit
        /// code 1); with no job, the step alone (`TerminateProcess`). A
        /// step that already ended is left as it is.
        pub fn kill(&mut self) {
            if let Some(job) = self.1
                // SAFETY: job is the live job handle CreateJobObjectW gave.
                && unsafe { TerminateJobObject(job, 1) }.is_ok()
            {
                return;
            }
            // SAFETY: self.0 is the live process handle CreateProcessW gave,
            // all access.
            let _ = unsafe { TerminateProcess(self.0, 1) };
        }

        /// The most private bytes the step held at any one time
        /// (`PeakPagefileUsage`, the peak of what .NET's
        /// `PrivateMemorySize64` reads), kept by Windows for as long as a
        /// handle is open, so it reads after the step ended.
        pub fn peak_private(&self) -> Option<u64> {
            let mut c = PROCESS_MEMORY_COUNTERS_EX {
                cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                ..Default::default()
            };
            // SAFETY: c is a PROCESS_MEMORY_COUNTERS_EX of the size cb says,
            // which the call may fill as the smaller struct it begins with;
            // self.0 is the process handle CreateProcessW gave, all access.
            unsafe {
                GetProcessMemoryInfo(self.0, (&raw mut c).cast::<PROCESS_MEMORY_COUNTERS>(), c.cb)
            }
            .ok()?;
            Some(c.PeakPagefileUsage as u64)
        }

        /// How long the step ran, from its own creation to its own exit
        /// (`GetProcessTimes`), so the figure is the step's and not how
        /// often the host polls it. None while it runs.
        pub fn run_ms(&self) -> Option<u128> {
            let mut times = [FILETIME::default(); 4];
            let [created, exited, kernel, user] = &mut times;
            // SAFETY: self.0 is the process handle CreateProcessW gave, all
            // access; all four are valid out pointers.
            unsafe { GetProcessTimes(self.0, created, exited, kernel, user) }.ok()?;
            let ft = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
            let (from, to) = (ft(times[0]), ft(times[1]));
            // a running process's exit time reads as zero
            (to >= from && to != 0).then(|| u128::from(to - from) / 10_000)
        }

        /// The CPU time the step has had, kernel and user
        /// (`GetProcessTimes`), running or ended: one killed with ~0 hung
        /// before PowerShell's own start ran.
        pub fn cpu_ms(&self) -> Option<u128> {
            let mut times = [FILETIME::default(); 4];
            let [created, exited, kernel, user] = &mut times;
            // SAFETY: self.0 is the process handle CreateProcessW gave, all
            // access; all four are valid out pointers.
            unsafe { GetProcessTimes(self.0, created, exited, kernel, user) }.ok()?;
            let ft = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
            Some(u128::from(ft(times[2]) + ft(times[3])) / 10_000)
        }
    }

    impl Drop for Waited {
        fn drop(&mut self) {
            close(self.0);
            if let Some(job) = self.1 {
                close(job);
            }
        }
    }

    /// This process's start as .NET UTC ticks: the creation FILETIME from
    /// `GetProcessTimes`, the source of .NET's `Process.StartTime`.
    pub fn own_start_ticks() -> io::Result<i64> {
        let mut times = [FILETIME::default(); 4];
        let [created, exited, kernel, user] = &mut times;
        // SAFETY: the pseudo handle needs no closing; all four are valid out
        // pointers.
        unsafe { GetProcessTimes(GetCurrentProcess(), created, exited, kernel, user) }
            .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
        let ft = (u64::from(times[0].dwHighDateTime) << 32) | u64::from(times[0].dwLowDateTime);
        Ok(FILETIME_TICKS + ft as i64)
    }
}

/// On a Unix: std's child leading a process group of its own, polled; no
/// peak, run or CPU figure.
#[cfg(unix)]
mod imp {
    use super::FILETIME_TICKS;
    use std::io;
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    pub struct Waited {
        child: Child,
        /// waited for already: its pid may be another's by now
        reaped: bool,
    }

    pub fn spawn(exe: &str, args: &[String], cwd: &str) -> io::Result<Waited> {
        Command::new(exe)
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map(|child| Waited {
                child,
                reaped: false,
            })
    }

    /// The exit code as .NET's `ExitCode` reads it, 128 + the signal for a
    /// killed one: std's `code()` alone is None there, which would read as
    /// still running until the step's limit.
    pub fn wait(w: &mut Waited, timeout: Duration) -> Option<i32> {
        let end = Instant::now() + timeout;
        loop {
            match w.child.try_wait() {
                Ok(Some(s)) => {
                    w.reaped = true;
                    return s.code().or_else(|| s.signal().map(|n| 128 + n));
                }
                Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
                _ => return None,
            }
        }
    }

    impl Waited {
        /// Ends the step's whole group: what it started too, but for what
        /// took a session of its own (a watcher, Set-ChatqOwnSession).
        pub fn kill(&mut self) {
            if !self.reaped {
                super::kill_group(self.child.id());
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
            self.reaped = true;
        }

        pub fn peak_private(&self) -> Option<u64> {
            None
        }

        pub fn run_ms(&self) -> Option<u128> {
            None
        }

        pub fn cpu_ms(&self) -> Option<u128> {
            None
        }
    }

    /// This process's start as .NET UTC ticks, from chatq-core's FILETIME
    /// of it. Off macOS chatq-core reads none, so no step starts there.
    pub fn own_start_ticks() -> io::Result<i64> {
        chatq_core::live::procs::start_of(std::process::id())
            .map(|ft| FILETIME_TICKS + ft as i64)
            .ok_or_else(|| io::Error::from(io::ErrorKind::Unsupported))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use chatq_core::step::{Child, Spawn};
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

    fn cmd(script: &str) -> (String, Vec<String>) {
        (
            std::env::var("ComSpec").unwrap(),
            vec!["/c".into(), script.into()],
        )
    }

    fn end(w: &mut Waited) -> i32 {
        for _ in 0..600 {
            if let Some(c) = w.try_wait() {
                return c;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the step never ended");
    }

    #[test]
    fn a_step_gives_its_exit_code_and_its_peak_once_ended() {
        let (exe, args) = cmd("exit 7");
        let asked = Instant::now();
        let mut w = Os.spawn(&exe, &args, env!("CARGO_MANIFEST_DIR")).unwrap();
        assert_eq!(end(&mut w), 7);
        // cmd.exe holds a few hundred KB at least
        assert!(w.peak_private().unwrap() > 100_000);
        // its own run, not how late it was asked: how long a cmd takes to
        // start and end is the machine's load, so the run is held against
        // the time since the spawn, which is at least 600 ms more than the
        // run (a clock of "since it started" would read all of it)
        std::thread::sleep(Duration::from_millis(600));
        let (ran, since) = (w.run_ms().unwrap(), asked.elapsed().as_millis());
        assert!(
            ran + 500 <= since,
            "{ran} ms run, {since} ms since the spawn"
        );
    }

    #[test]
    fn a_running_step_has_no_run_time_yet() {
        let (exe, args) = cmd("ping -n 3 127.0.0.1 >nul");
        let mut w = Os.spawn(&exe, &args, env!("CARGO_MANIFEST_DIR")).unwrap();
        assert_eq!(w.run_ms(), None);
        assert_eq!(end(&mut w), 0);
        let ms = w.run_ms().unwrap();
        // ms, not ticks or seconds: ping's 2 s is the floor, the machine's
        // load the rest
        assert!((1_500..120_000).contains(&ms), "{ms}");
    }

    #[test]
    fn try_wait_does_not_block_and_a_bad_exe_is_an_error() {
        let (exe, args) = cmd("ping -n 3 127.0.0.1 >nul");
        let mut w = Os.spawn(&exe, &args, env!("CARGO_MANIFEST_DIR")).unwrap();
        let t = Instant::now();
        assert_eq!(w.try_wait(), None);
        // a wait would last the ping's 2 s
        assert!(
            t.elapsed() < Duration::from_millis(1_500),
            "{:?}",
            t.elapsed()
        );
        assert_eq!(end(&mut w), 0);
        assert!(Os.spawn(r"C:\no\such.exe", &[], ".").is_err());
    }

    #[test]
    fn a_killed_step_ends_at_once_with_exit_1() {
        let (exe, args) = cmd("ping -n 6 127.0.0.1 >nul");
        let mut w = Os.spawn(&exe, &args, env!("CARGO_MANIFEST_DIR")).unwrap();
        assert_eq!(w.try_wait(), None);
        let t = Instant::now();
        w.kill();
        assert_eq!(w.wait(Duration::from_secs(5)), Some(1));
        // at once, not when the ping's 5 s are over
        assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
        // a second kill of an ended step is no harm
        w.kill();
        assert_eq!(w.try_wait(), Some(1));
        // a ping's wait is next to no CPU, and it reads after the kill
        assert!(w.cpu_ms().unwrap() < 1_000, "{:?}", w.cpu_ms());
    }

    #[test]
    fn a_kill_ends_what_the_step_started_too() {
        // the step starts a cmd of its own, which adds a line to tick.txt
        // about once a second for 30 s
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-spawn-tree");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dir = std::path::absolute(&dir).unwrap();
        let tick = dir.join("tick.txt");
        let (inner, tree) = (dir.join("inner.cmd"), dir.join("tree.cmd"));
        std::fs::write(
            &inner,
            format!(
                "@for /l %%i in (1,1,30) do @(echo x>>\"{}\"& ping -n 2 127.0.0.1 >nul)\r\n",
                tick.display()
            ),
        )
        .unwrap();
        std::fs::write(
            &tree,
            format!(
                "@start /b \"\" cmd /d /c \"{}\"\r\n@ping -n 30 127.0.0.1 >nul\r\n",
                inner.display()
            ),
        )
        .unwrap();
        let (exe, args) = cmd(&tree.to_string_lossy());
        let mut w = Os.spawn(&exe, &args, &dir.to_string_lossy()).unwrap();
        let lines = || {
            std::fs::read_to_string(&tick)
                .map(|t| t.lines().count())
                .unwrap_or(0)
        };
        // ends as the second line is there; up to 20 s for a slow start
        // (the inner loop runs for 30)
        let ticks = (0..400).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            lines() >= 2
        });
        assert!(ticks, "the grandchild never ticked");
        w.kill();
        assert_eq!(w.wait(Duration::from_secs(5)), Some(1));
        // the grandchild gone with it: no tick after the kill
        std::thread::sleep(Duration::from_millis(500));
        let at = lines();
        std::thread::sleep(Duration::from_millis(2500));
        assert_eq!(lines(), at, "the grandchild outlived the kill");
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
        assert!(
            read("b.txt").starts_with("SystemRoot="),
            "{}",
            read("b.txt")
        );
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

    #[test]
    fn own_start_ticks_is_now_as_dotnet_reads_it() {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let now = 621_355_968_000_000_000 + (since.as_nanos() / 100) as i64;
        let start = Os.own_start_ticks().unwrap();
        assert!(start <= now + 10_000_000, "{start} is after {now}");
        assert!(
            now - start < 300 * 10_000_000,
            "{start} is long before {now}"
        );
    }
}

/// Linted on Windows, run only on a Mac.
#[cfg(all(test, target_os = "macos"))]
mod mac_tests {
    use super::*;
    use chatq_core::step::{Child, Spawn};
    use std::time::{Instant, SystemTime, UNIX_EPOCH};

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
    fn a_killed_step_takes_what_it_started_and_reads_137() {
        let dir = fresh("collect-mac-tree");
        let (exe, args) = sh("sleep 30 & echo $! > pid; wait");
        let mut w = Os.spawn(exe, &args, &dir.to_string_lossy()).unwrap();
        let mut inner = 0u32;
        until("the step's sleep never started", || {
            inner = std::fs::read_to_string(dir.join("pid"))
                .ok()
                .and_then(|t| t.trim().parse().ok())
                .unwrap_or(0);
            inner > 0
        });
        w.kill();
        assert_eq!(w.wait(Duration::from_secs(5)), Some(128 + libc::SIGKILL));
        until("the step's sleep outlived the kill", || {
            !crate::sys::alive(inner)
        });
    }

    #[test]
    fn a_launched_child_that_ended_is_reaped() {
        let pid = launch(Kind::Native, "/usr/bin/true", &[], "/", &mut |_| {}).unwrap();
        // a zombie still answers signal 0
        // SAFETY: signal 0 checks for the process and delivers nothing.
        until("it stayed a zombie", || unsafe {
            libc::kill(pid as libc::pid_t, 0) != 0
        });
    }

    #[test]
    fn own_start_ticks_is_what_dotnet_reads() {
        let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let now = 621_355_968_000_000_000 + (since.as_nanos() / 100) as i64;
        let start = Os.own_start_ticks().unwrap();
        assert!(start <= now + 10_000_000, "{start} is after {now}");
        assert!(
            now - start < 300 * 10_000_000,
            "{start} is long before {now}"
        );
        // the step's own check of its parent; where pwsh is there
        let ask = format!(
            "(Get-Process -Id {}).StartTime.ToUniversalTime().Ticks",
            std::process::id()
        );
        let Ok(o) = std::process::Command::new("pwsh")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ask])
            .output()
        else {
            return;
        };
        let theirs: i64 = String::from_utf8_lossy(&o.stdout).trim().parse().unwrap();
        assert!((theirs - start).abs() <= 10_000, "{theirs} against {start}");
    }
}
