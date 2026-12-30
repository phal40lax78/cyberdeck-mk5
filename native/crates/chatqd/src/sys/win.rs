//! Windows: CreateProcessW, SetThreadExecutionState, the process probes.

use super::Piped;
use crate::http::{loopback, url_host};
use chatq_core::time::Flavour;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::time::Duration;
use windows::Win32::Foundation::{
    CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, GlobalFree, HANDLE, HGLOBAL, WAIT_OBJECT_0,
};
use windows::Win32::Networking::WinHttp::{
    WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WinHttpGetIEProxyConfigForCurrentUser,
};
use windows::Win32::System::JobObjects::{
    CreateJobObjectW, IsProcessInJob, JOB_OBJECT_LIMIT, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
#[cfg(test)]
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_CONSOLE, CREATE_NO_WINDOW, CREATE_SUSPENDED,
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
    EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess, GetExitCodeProcess,
    InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST, OpenProcess,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST, PROCESS_CREATION_FLAGS,
    PROCESS_INFORMATION, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW, ResumeThread, STARTF_USESHOWWINDOW, STARTF_USESTDHANDLES,
    STARTUPINFOEXW, STARTUPINFOW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_NOREMOVE, PeekMessageW, SW_HIDE};
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR};

const STILL_ACTIVE: u32 = 259;
const ERROR_ACCESS_DENIED: i32 = 5;

/// A GUI-subsystem process started with feedback shows the "app starting"
/// cursor for 5 s unless it looks at its message queue once (SPEC 4.1).
pub fn peek_message() {
    let mut msg = MSG::default();
    // SAFETY: msg is a valid out pointer; no window is named.
    let _ = unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE) };
}

/// `SetThreadExecutionState`: `ES_CONTINUOUS|ES_SYSTEM_REQUIRED`, or
/// `ES_CONTINUOUS` alone to let go. The flag belongs to the calling thread,
/// so only the main thread calls this.
#[derive(Default)]
pub struct Awake;

impl Awake {
    pub fn set(&mut self, on: bool) {
        let flags = if on {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        // SAFETY: plain flags, no pointers.
        unsafe { SetThreadExecutionState(flags) };
    }
}

fn open(pid: u32) -> Result<HANDLE, i32> {
    // SAFETY: the handle returned is closed by every caller.
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|e| e.code().0 & 0xFFFF)
}

fn running(h: HANDLE) -> bool {
    let mut code = 0u32;
    // SAFETY: h is a live process handle with query rights.
    unsafe { GetExitCodeProcess(h, &mut code) }.is_ok_and(|()| code == STILL_ACTIVE)
}

/// Is there a live process at `pid`? One we may not open is there.
pub fn alive(pid: u32) -> bool {
    match open(pid) {
        Ok(h) => {
            let r = running(h);
            close(h);
            r
        }
        Err(code) => code == ERROR_ACCESS_DENIED,
    }
}

/// Is the live process at `pid` a chatqd? By its image's file name, so a
/// reused pid is not taken for one.
pub fn is_chatqd(pid: u32) -> bool {
    let Ok(h) = open(pid) else {
        return false;
    };
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: buf holds len u16s; len is updated to the length written.
    let named = unsafe {
        QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
    }
    .is_ok();
    let r = named && running(h) && {
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = path.rsplit(['\\', '/']).next().unwrap_or("");
        name.eq_ignore_ascii_case("chatqd.exe")
    };
    close(h);
    r
}

fn close(h: HANDLE) {
    // SAFETY: h came from OpenProcess or CreateProcessW and is closed once.
    let _ = unsafe { CloseHandle(h) };
}

/// `CreateProcessW` of `exe args` in `cwd`. `console` gives the child its
/// own hidden console, as `Start-Process -WindowStyle Hidden` gives a PS
/// watcher. The caller closes both handles in the answer.
fn create(
    exe: &str,
    args: &[String],
    cwd: &str,
    mut flags: PROCESS_CREATION_FLAGS,
    console: bool,
) -> io::Result<PROCESS_INFORMATION> {
    let mut line: Vec<u16> = super::command_line(exe, args)
        .encode_utf16()
        .chain([0])
        .collect();
    let cwd = HSTRING::from(cwd);
    let mut si = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    if console {
        flags |= CREATE_NEW_CONSOLE;
        si.dwFlags = STARTF_USESHOWWINDOW;
        si.wShowWindow = SW_HIDE.0 as u16;
    }
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY: line is a mutable NUL-terminated buffer that outlives the call,
    // as are cwd and si; pi is a valid out pointer. No handle is inherited.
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
    Ok(pi)
}

/// Starts `cmdline` in `cwd`, suspended, and calls `before_run` with its pid
/// before it runs a single instruction: a native launch writes pending.json
/// there, so the child's ack (deleting it) can never come first. It gets no
/// console. `breakaway` asks to leave
/// the caller's job object (a session's tree kill cannot reach what left it);
/// a job that does not allow it refuses the launch with access denied.
pub fn launch(
    exe: &str,
    args: &[String],
    cwd: &str,
    _log_dir: &str,
    breakaway: bool,
    before_run: &mut dyn FnMut(u32),
) -> io::Result<u32> {
    let mut flags = CREATE_SUSPENDED;
    if breakaway {
        flags |= CREATE_BREAKAWAY_FROM_JOB;
    }
    let pi = create(exe, args, cwd, flags, false)?;
    before_run(pi.dwProcessId);
    // SAFETY: the thread handle is the suspended main thread just created.
    let resumed = unsafe { ResumeThread(pi.hThread) } != u32::MAX;
    // A child that cannot be resumed would sit suspended for good, with no
    // handle left to it: end it, so the caller sees a launch that failed.
    let err = (!resumed).then(|| {
        let e = io::Error::last_os_error();
        // SAFETY: the process handle is the one CreateProcessW just gave.
        let _ = unsafe { TerminateProcess(pi.hProcess, 1) };
        e
    });
    close(pi.hThread);
    close(pi.hProcess);
    match err {
        Some(e) => Err(e),
        None => Ok(pi.dwProcessId),
    }
}

/// A child chatqd waits for, its handle kept for the exit code. Not in a job
/// object, so it outlives chatqd.
pub struct Waited(HANDLE);

/// Starts a child to be waited for (a run's `--cancel`): `exe args` in `cwd`
/// with its own hidden console (SPEC 3.6 "Window"). Not [launch], whose
/// suspend-and-ack belongs to watcher launches.
pub fn spawn_waited(exe: &str, args: &[String], cwd: &str) -> io::Result<Waited> {
    let pi = create(exe, args, cwd, PROCESS_CREATION_FLAGS(0), true)?;
    close(pi.hThread);
    Ok(Waited(pi.hProcess))
}

impl Waited {
    /// Waits up to `timeout` for the child to end: its exit code as .NET's
    /// `ExitCode` reads it, or None while it still runs.
    pub fn wait(&mut self, timeout: Duration) -> Option<i32> {
        wait_on(self.0, timeout)
    }
}

/// Waits up to `timeout` for the process behind `h`, a live handle with
/// SYNCHRONIZE and query rights that the caller owns: its exit code, or
/// None while it still runs.
fn wait_on(h: HANDLE, timeout: Duration) -> Option<i32> {
    let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: h is a live process handle, as above.
    if unsafe { WaitForSingleObject(h, ms) } != WAIT_OBJECT_0 {
        return None;
    }
    let mut code = 0u32;
    // SAFETY: as above; code is a valid out pointer.
    unsafe { GetExitCodeProcess(h, &mut code) }.ok()?;
    Some(code as i32)
}

fn os_err(e: windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(e.code().0 & 0xFFFF)
}

/// Takes ownership of a handle a call just gave.
///
/// # Safety
/// `h` is a valid handle nothing else will close.
unsafe fn owned(h: HANDLE) -> OwnedHandle {
    // SAFETY: by the caller's word.
    unsafe { OwnedHandle::from_raw_handle(h.0) }
}

/// An anonymous pipe: the end the child gets, inheritable, and the end
/// chatqd keeps, not. The child's end is a duplicate, made inheritable on
/// its own, so no handle of chatqd's is ever inheritable for a moment, and
/// a CreateProcess running at the same time elsewhere cannot take one.
fn pipe(child_reads: bool) -> io::Result<(OwnedHandle, OwnedHandle)> {
    let (mut r, mut w) = (HANDLE::default(), HANDLE::default());
    // SAFETY: both are valid out pointers; no security attributes, so
    // neither end is inheritable; the default buffer.
    unsafe { CreatePipe(&mut r, &mut w, None, 0) }.map_err(os_err)?;
    // SAFETY: CreatePipe gave both, each closed once by its owner.
    let (r, w) = unsafe { (owned(r), owned(w)) };
    let (theirs, ours) = if child_reads { (r, w) } else { (w, r) };
    // `theirs` itself closes as it drops
    Ok((inheritable(&theirs)?, ours))
}

/// A duplicate of `h` that a child can inherit. The original stays not
/// inheritable, so no handle of chatqd's is ever inheritable for a moment.
fn inheritable(h: &OwnedHandle) -> io::Result<OwnedHandle> {
    let mut dup = HANDLE::default();
    // SAFETY: h is live; the pseudo handle of this process is both source and
    // target; dup is a valid out pointer.
    unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            HANDLE(h.as_raw_handle()),
            GetCurrentProcess(),
            &mut dup,
            0,
            true,
            DUPLICATE_SAME_ACCESS,
        )
    }
    .map_err(os_err)?;
    // SAFETY: DuplicateHandle gave dup.
    Ok(unsafe { owned(dup) })
}

/// The block `env` (`name=value` entries) as `CreateProcessW` reads it: each
/// entry NUL-ended, then one more NUL; an empty block is two NULs.
fn env_block(env: &[String]) -> Vec<u16> {
    let mut b: Vec<u16> = env
        .iter()
        .flat_map(|v| v.encode_utf16().chain([0]))
        .collect();
    b.push(0);
    if env.is_empty() {
        b.push(0);
    }
    b
}

/// `CreateProcessW` with `bInheritHandles` true, the child's standard handles
/// `std` (input, output, error) and `handles` named by
/// `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`, so no other inheritable handle
/// reaches it. `line` is the whole command line, `block` its environment as
/// [env_block] makes it (chatqd's own for None); the caller closes both
/// handles in the answer. With a `tie` the child is made inside its job, so
/// nothing it starts can be outside.
fn create_inheriting(
    line: &str,
    block: Option<&[u16]>,
    cwd: &str,
    std: [HANDLE; 3],
    handles: &[HANDLE],
    flags: PROCESS_CREATION_FLAGS,
    tie: Option<&Tie>,
) -> io::Result<PROCESS_INFORMATION> {
    let job = tie.map(|t| [HANDLE(t.0.as_raw_handle())]);
    let count = 1 + u32::from(job.is_some());
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let cwd = HSTRING::from(cwd);
    let mut size = 0usize;
    // SAFETY: asks only for the size; it fails with ERROR_INSUFFICIENT_BUFFER
    // by design.
    let _ = unsafe { InitializeProcThreadAttributeList(None, count, None, &mut size) };
    // 8-byte units, so the list is aligned
    let mut buf = vec![0u64; size.div_ceil(8)];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(buf.as_mut_ptr().cast());
    // SAFETY: buf holds `size` bytes, as the call above asked.
    unsafe { InitializeProcThreadAttributeList(Some(list), count, None, &mut size) }
        .map_err(os_err)?;
    // SAFETY: handles outlives the attribute list's use, which ends below;
    // every one is a live, inheritable handle of this process.
    let set = unsafe {
        UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            Some(handles.as_ptr().cast()),
            size_of_val(handles),
            None,
            None,
        )
    };
    let set = set.and_then(|()| match &job {
        // SAFETY: as above, for the one job handle, which tie keeps open.
        Some(job) => unsafe {
            UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_JOB_LIST as usize,
                Some(job.as_ptr().cast()),
                size_of_val(job),
                None,
                None,
            )
        },
        None => Ok(()),
    });
    let si = STARTUPINFOEXW {
        StartupInfo: STARTUPINFOW {
            cb: size_of::<STARTUPINFOEXW>() as u32,
            dwFlags: STARTF_USESTDHANDLES,
            hStdInput: std[0],
            hStdOutput: std[1],
            hStdError: std[2],
            ..Default::default()
        },
        lpAttributeList: list,
    };
    let mut pi = PROCESS_INFORMATION::default();
    let created = set.map_err(os_err).and_then(|()| {
        // SAFETY: line is a mutable NUL-terminated buffer, block a double
        // NUL-terminated one (Unicode, as the flags say), and cwd, si and
        // the list outlive the call; pi is a valid out pointer.
        unsafe {
            CreateProcessW(
                PCWSTR::null(),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                true,
                flags | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
                block.map(|b| b.as_ptr().cast()),
                &cwd,
                // the whole STARTUPINFOEXW, which cb says it is
                (&raw const si).cast(),
                &mut pi,
            )
        }
        .map_err(os_err)
    });
    // SAFETY: the list was initialised above and is deleted once.
    unsafe { DeleteProcThreadAttributeList(list) };
    created?;
    Ok(pi)
}

/// Ties a CLI and all it starts to chatqd's own life: a job object that ends
/// what is in it when its last handle closes, which the system does for a
/// chatqd that was killed. What asks to leave a job may leave this one (a
/// `chatqd run start`). [Tie::let_go] is for a run that ended: what its CLI
/// left at work stays. Cargo's `job.rs` does both, with itself in the job.
pub struct Tie(OwnedHandle);

impl Tie {
    pub fn new() -> io::Result<Tie> {
        // SAFETY: no attributes, so the handle is not inheritable, and no
        // name; CreateJobObjectW gives the handle, which this owns.
        let tie = Tie(unsafe { owned(CreateJobObjectW(None, None).map_err(os_err)?) });
        tie.limit(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK)?;
        Ok(tie)
    }

    /// Nothing in the job ends with chatqd any more.
    pub fn let_go(self) -> io::Result<()> {
        self.limit(JOB_OBJECT_LIMIT_BREAKAWAY_OK)
    }

    fn limit(&self, flags: JOB_OBJECT_LIMIT) -> io::Result<()> {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = flags;
        // SAFETY: the job is live, and info is the struct this class takes,
        // with its size.
        unsafe {
            SetInformationJobObject(
                HANDLE(self.0.as_raw_handle()),
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of_val(&info) as u32,
            )
        }
        .map_err(os_err)
    }
}

/// A CLI [spawn_piped] started. Its process handle is kept for the exit
/// code, and closed with this.
pub struct PipedChild {
    process: OwnedHandle,
    pid: u32,
}

impl PipedChild {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Waits up to `timeout` for the process to end: its exit code, or None
    /// while it still runs.
    pub fn wait(&mut self, timeout: Duration) -> Option<i32> {
        wait_on(HANDLE(self.process.as_raw_handle()), timeout)
    }
}

/// SPEC 2.6's Windows spawn: `CreateProcessW(NULL, "<exe>" <argline>, ...,
/// bInheritHandles=TRUE, CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT |
/// EXTENDED_STARTUPINFO_PRESENT, env, cwd)`, as .NET starts a process with
/// `UseShellExecute=false` and `CreateNoWindow=true`, and not `Command`,
/// whose batch-file rules differ. `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` names
/// exactly the child's three pipe ends, so no other inheritable handle
/// reaches it. The line is the quoted exe, then
/// [arg_line_for](chatq_core::argline::arg_line_for) for `fl`, which refuses
/// what a `.cmd` cannot carry; .NET adds no space after the exe when there
/// are no arguments, and nor does this. `env` is the block's `name=value`
/// entries in the order [runenv::block](chatq_core::runenv::block) gives
/// them; None is chatqd's own. The start itself is [spawn_piped_line]'s.
pub fn spawn_piped(
    exe: &str,
    args: &[String],
    cwd: &str,
    env: Option<&[String]>,
    fl: Flavour,
) -> io::Result<Piped> {
    let args_line = chatq_core::argline::arg_line_for(args, exe, fl)
        .map_err(|no| io::Error::new(io::ErrorKind::InvalidInput, String::from_utf16_lossy(&no)))?;
    let line = if args_line.is_empty() {
        format!("\"{exe}\"")
    } else {
        format!("\"{exe}\" {args_line}")
    };
    spawn_piped_line(&line, cwd, env, None)
}

/// [spawn_piped] with the command line given whole, as a run's plan holds
/// it (`cmd_line`: [runlaunch](chatq_core::runlaunch)
/// built it with the same rule). `line` is `CreateProcessW`'s
/// `lpCommandLine` verbatim, with `lpApplicationName` NULL, so the child's
/// `GetCommandLineW` is these bytes and the exe is the line's first token:
/// no `exe` and no flavour here, as both are in the line already. A line
/// with a NUL in it is refused (`InvalidInput`), as a NUL would end it where
/// it stands. With a `tie` the child ends when chatqd does.
pub fn spawn_piped_line(
    line: &str,
    cwd: &str,
    env: Option<&[String]>,
    tie: Option<&Tie>,
) -> io::Result<Piped> {
    if line.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the command line holds a NUL",
        ));
    }
    let block = env.map(env_block);
    let (in_theirs, in_ours) = pipe(true)?;
    let (out_theirs, out_ours) = pipe(false)?;
    let (err_theirs, err_ours) = pipe(false)?;
    let handles = [
        HANDLE(in_theirs.as_raw_handle()),
        HANDLE(out_theirs.as_raw_handle()),
        HANDLE(err_theirs.as_raw_handle()),
    ];
    let pi = create_inheriting(
        line,
        block.as_deref(),
        cwd,
        handles,
        &handles,
        CREATE_NO_WINDOW,
        tie,
    )?;
    close(pi.hThread);
    // SAFETY: CreateProcessW gave hProcess; this owns it from here.
    let process = unsafe { owned(pi.hProcess) };
    // the child's ends close here, so the parent's see the end of file when
    // the child is gone
    drop((in_theirs, out_theirs, err_theirs));
    Ok(Piped {
        child: PipedChild {
            process,
            pid: pi.dwProcessId,
        },
        stdin: in_ours.into(),
        stdout: out_ours.into(),
        stderr: err_ours.into(),
    })
}

/// A run's command ([spawn_logged]), suspended until [Logged::resume]. Its
/// handles close when this drops; the command itself goes on.
pub struct Logged {
    process: OwnedHandle,
    thread: OwnedHandle,
    pid: u32,
}

impl Logged {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Lets the command run its first instruction.
    pub fn resume(&self) -> io::Result<()> {
        // SAFETY: the thread handle is the suspended main thread just created.
        if unsafe { ResumeThread(HANDLE(self.thread.as_raw_handle())) } == u32::MAX {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Waits up to `timeout` for the command to end: its exit code as .NET's
    /// `ExitCode` reads it, or None while it still runs.
    pub fn wait(&mut self, timeout: Duration) -> Option<i32> {
        wait_on(HANDLE(self.process.as_raw_handle()), timeout)
    }
}

/// A run's command, suspended: `line` is its whole command line (built by
/// the caller, so nothing re-quotes it), `env` the block's `name=value`
/// entries, and its standard output and error are `log`, written by the
/// command itself, so they outlive chatqd. Standard input is NUL, since
/// `STARTF_USESTDHANDLES` needs a real handle for it. The handle list names
/// those two handles only. No window: `CREATE_NO_WINDOW`, and no breakaway,
/// since the supervisor that calls this has left its job already.
/// Deferred: DEFERRED.md "Run logs in the console code page"
pub fn spawn_logged(line: &str, cwd: &str, env: &[String], log: &Path) -> io::Result<Logged> {
    let log = inheritable(&OwnedHandle::from(
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(log)?,
    ))?;
    let nul = inheritable(&OwnedHandle::from(File::open("NUL")?))?;
    let (log_h, nul_h) = (HANDLE(log.as_raw_handle()), HANDLE(nul.as_raw_handle()));
    let pi = create_inheriting(
        line,
        Some(&env_block(env)),
        cwd,
        [nul_h, log_h, log_h],
        &[nul_h, log_h],
        CREATE_NO_WINDOW | CREATE_SUSPENDED,
        None,
    )?;
    // SAFETY: CreateProcessW gave both handles; this owns each from here.
    let (process, thread) = unsafe { (owned(pi.hProcess), owned(pi.hThread)) };
    Ok(Logged {
        process,
        thread,
        pid: pi.dwProcessId,
    })
}

/// A Mac's: a Windows watcher is started hidden, on a console of its own.
pub fn own_session() {}

/// Is chatqd in a job object? A supervisor that is not has left its session's
/// (or never had one), so the session's tree kill cannot reach it.
pub fn in_job() -> bool {
    let mut r = BOOL::default();
    // SAFETY: the pseudo handle needs no closing; r is a valid out pointer.
    unsafe { IsProcessInJob(GetCurrentProcess(), None, &mut r) }.is_ok() && r.as_bool()
}

/// Ends `pid` and everything it started: `taskkill.exe /PID {pid} /T /F`
/// from `%SystemRoot%\System32`, by absolute path where PowerShell's
/// Stop-ChatqTree finds it on PATH (SPEC 2.6). As there, nothing it says is
/// read and a failure is not reported; the caller waits for the exit it
/// wants. taskkill itself is waited for 15 s at most.
pub fn kill_tree(pid: u32) {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    // a folder that exists: an empty one would fail the start
    let dir = format!(r"{root}\System32");
    let exe = format!(r"{dir}\taskkill.exe");
    let args = [
        "/PID".to_string(),
        pid.to_string(),
        "/T".into(),
        "/F".into(),
    ];
    let Ok(pi) = create(&exe, &args, &dir, CREATE_NO_WINDOW, false) else {
        return;
    };
    close(pi.hThread);
    // SAFETY: CreateProcessW gave hProcess; this owns it until it drops.
    let taskkill = unsafe { owned(pi.hProcess) };
    let _ = wait_on(HANDLE(taskkill.as_raw_handle()), Duration::from_secs(15));
}

impl Drop for Waited {
    fn drop(&mut self) {
        close(self.0);
    }
}

/// Takes a WinHTTP-allocated string: its text, and the string GlobalFree'd.
fn take_wstr(p: PWSTR) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: p is a NUL-terminated string WinHTTP GlobalAlloc'd for its
    // caller, read once and freed once here.
    let s = unsafe { p.to_string() }.ok();
    // SAFETY: as above; p is not used after this.
    let _ = unsafe { GlobalFree(Some(HGLOBAL(p.0.cast()))) };
    s.filter(|s| !s.trim().is_empty())
}

/// The system proxy for `url` as .NET's default `WebRequest` proxy finds it:
/// the user's IE settings, then auto-detect (WPAD) or the PAC script they
/// name, then the manual proxy and its bypass list. Only a proxy's first
/// entry is used; DIRECT, a failure or nothing set is None. The answer is
/// `http://host:port`. `url` is the origin alone, `scheme://authority/`
/// ([crate::http::get]), so no path or topic reaches a PAC script.
pub fn system_proxy(url: &str) -> Option<String> {
    // .NET's WebProxy.IsBypassed: a loopback host never goes through a
    // proxy, found by WPAD, a PAC or by hand
    let host = url_host(url);
    if loopback(host) {
        return None;
    }
    let mut ie = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
    // SAFETY: ie is a valid out pointer; its strings are taken below.
    let have = unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut ie) }.is_ok();
    let (auto_detect, pac, manual, bypass) = if have {
        (
            ie.fAutoDetect.as_bool(),
            take_wstr(ie.lpszAutoConfigUrl),
            take_wstr(ie.lpszProxy),
            take_wstr(ie.lpszProxyBypass),
        )
    } else {
        (true, None, None, None)
    };
    // nothing found there: the manual settings, as .NET falls back
    if (auto_detect || pac.is_some())
        && let Some(found) = auto_proxy(url, auto_detect, pac.as_deref())
    {
        return found;
    }
    let manual = manual?;
    if bypassed(host, bypass.as_deref().unwrap_or("")) {
        return None;
    }
    pick_proxy(&manual, url.starts_with("https:")).map(|p| with_scheme(&p))
}

/// WPAD or the named PAC script through WinHttpGetProxyForUrl: Some(None)
/// for DIRECT, Some(Some(proxy)) for its first proxy, None when it found
/// nothing.
fn auto_proxy(url: &str, detect: bool, pac: Option<&str>) -> Option<Option<String>> {
    use windows::Win32::Networking::WinHttp::*;
    // SAFETY: plain arguments; the session is closed below.
    let session = unsafe {
        WinHttpOpen(
            PCWSTR::null(),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session.is_null() {
        return None;
    }
    // The PAC download's resolve, connect, send and receive: 7 s at most
    // together, inside the poll's 8 s. The DHCP and DNS discovery of WPAD
    // itself is not bound by these.
    // SAFETY: session is the open handle from WinHttpOpen.
    let _ = unsafe { WinHttpSetTimeouts(session, 1000, 2000, 2000, 2000) };
    let url_w = HSTRING::from(url);
    let pac_w = pac.map(HSTRING::from);
    let mut opts = WINHTTP_AUTOPROXY_OPTIONS {
        fAutoLogonIfChallenged: true.into(),
        ..Default::default()
    };
    if detect {
        opts.dwFlags |= WINHTTP_AUTOPROXY_AUTO_DETECT;
        opts.dwAutoDetectFlags = WINHTTP_AUTO_DETECT_TYPE_DHCP | WINHTTP_AUTO_DETECT_TYPE_DNS_A;
    }
    if let Some(p) = &pac_w {
        opts.dwFlags |= WINHTTP_AUTOPROXY_CONFIG_URL;
        opts.lpszAutoConfigUrl = PCWSTR(p.as_ptr());
    }
    let mut info = WINHTTP_PROXY_INFO::default();
    // SAFETY: session is open; url_w, pac_w and opts outlive the call; info's
    // strings are taken below.
    let ok = unsafe { WinHttpGetProxyForUrl(session, &url_w, &mut opts, &mut info) }.is_ok();
    // SAFETY: session came from WinHttpOpen and is closed once.
    let _ = unsafe { WinHttpCloseHandle(session) };
    if !ok {
        return None;
    }
    let proxy = take_wstr(info.lpszProxy);
    let _ = take_wstr(info.lpszProxyBypass);
    if info.dwAccessType != WINHTTP_ACCESS_TYPE_NAMED_PROXY {
        return Some(None);
    }
    Some(
        proxy
            .and_then(|p| pick_proxy(&p, url.starts_with("https:")))
            .map(|p| with_scheme(&p)),
    )
}

/// The first usable entry of a WinHTTP proxy list (`;` or space apart):
/// `https=` for an https URL, else a bare `host:port`.
fn pick_proxy(list: &str, https: bool) -> Option<String> {
    let entries = || {
        list.split([';', ' ', '\t'])
            .map(str::trim)
            .filter(|e| !e.is_empty())
    };
    let want = if https { "https=" } else { "http=" };
    entries()
        .find_map(|e| e.strip_prefix(want).map(str::to_string))
        .or_else(|| entries().find(|e| !e.contains('=')).map(str::to_string))
        .filter(|p| !p.eq_ignore_ascii_case("DIRECT"))
}

fn with_scheme(p: &str) -> String {
    if p.contains("://") {
        p.to_string()
    } else {
        format!("http://{p}")
    }
}

/// The IE bypass list: `<local>` for a dotless host, else `*` wildcards,
/// case-blind.
fn bypassed(host: &str, list: &str) -> bool {
    list.split([';', ' ', '\t'])
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .any(|e| {
            if e.eq_ignore_ascii_case("<local>") {
                !host.contains('.')
            } else {
                wildcard(&e.to_ascii_lowercase(), &host.to_ascii_lowercase())
            }
        })
}

fn wildcard(pat: &str, s: &str) -> bool {
    match pat.split_once('*') {
        None => pat == s,
        Some((head, rest)) => {
            s.starts_with(head) && {
                let s = &s[head.len()..];
                (0..=s.len()).any(|i| s.is_char_boundary(i) && wildcard(rest, &s[i..]))
            }
        }
    }
}

/// chatqd's own peak working set in bytes, for the tests that bound what a
/// flood holds in memory; 0 when it cannot be
/// read.
#[cfg(test)]
pub fn peak_working_set() -> u64 {
    let mut c = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: the pseudo handle needs no closing; c is a valid out pointer
    // of the size given.
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) }
        .map_or(0, |()| c.PeakWorkingSetSize as u64)
}
