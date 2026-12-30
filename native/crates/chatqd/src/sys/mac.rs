//! macOS: caffeinate, nohup, kill(pid, 0), proc_pidinfo. Other Unixes lack
//! the last.
//! Windows can lint it (`cargo clippy --target aarch64-apple-darwin`, with
//! that target added); only the native-macos CI leg builds and runs it.

use super::Piped;
use super::proxy::{self, Entry, Picked, ProxyKind};
use crate::http::{loopback, url_host};
use chatq_core::live::procs;
use chatq_core::time::Flavour;
use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFEqual, CFType, TCFType, kCFAllocatorDefault};
use core_foundation::dictionary::{CFDictionary, CFDictionaryGetValue, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use core_foundation::url::{CFURL, CFURLCreateWithString, CFURLRef};
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::fd::OwnedFd;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::ptr;
use std::sync::Once;
use std::thread;
use std::time::{Duration, Instant};

/// No message queue on Unix.
pub fn peek_message() {}

/// `caffeinate -i -w <pid>`, which ends by itself however chatqd dies.
#[derive(Default)]
pub struct Awake(Option<Child>);

impl Awake {
    pub fn set(&mut self, on: bool) {
        if on {
            let pid = std::process::id().to_string();
            self.0 = Command::new("caffeinate")
                .args(["-i", "-w", &pid])
                .spawn()
                .ok();
        } else if let Some(mut c) = self.0.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Is there a live process at `pid`? One we may not signal is there.
pub fn alive(pid: u32) -> bool {
    let Ok(pid) = i32::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 checks for the process and delivers nothing.
    let r = unsafe { libc::kill(pid, 0) };
    r == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Is the live process at `pid` a chatqd? By `ps`'s command name.
pub fn is_chatqd(pid: u32) -> bool {
    Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim()
                .ends_with("chatqd")
        })
}

/// `nohup <exe> <args…> > D/logs/watcher.out 2> D/logs/watcher.err`, as
/// a watcher is started. Unlike Windows,
/// the child is already running when its pid is known, so a fast ack can
/// come before pending.json does. In a session of its own, so Ctrl+C in the
/// terminal that started it does not reach it.
// Deferred: DEFERRED.md "The Mac's process groups, never run in a terminal"
pub fn launch(
    exe: &str,
    args: &[String],
    cwd: &str,
    log_dir: &str,
    _breakaway: bool,
    before_run: &mut dyn FnMut(u32),
) -> io::Result<u32> {
    fs::create_dir_all(log_dir)?;
    let out = File::create(format!("{log_dir}/watcher.out"))?;
    let err = File::create(format!("{log_dir}/watcher.err"))?;
    let mut cmd = Command::new("nohup");
    cmd.arg(exe)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err);
    // SAFETY: setsid is async-signal-safe, and it is all that runs between
    // fork and exec.
    unsafe {
        cmd.pre_exec(|| match libc::setsid() {
            -1 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        });
    }
    let child = cmd.spawn()?;
    before_run(child.id());
    Ok(child.id())
}

/// SPEC 2.7: a session of this process's own, so a terminal's Ctrl+C does not
/// reach a watcher started with nohup alone. Refused to a group
/// leader, as to one [launch] already gave a session, which changes nothing.
// Deferred: DEFERRED.md "The Mac's process groups, never run in a terminal"
pub fn own_session() {
    // SAFETY: setsid takes and touches nothing of ours.
    unsafe { libc::setsid() };
}

/// A child chatqd waits for.
pub struct Waited(Child);

/// Starts a child to be waited for (a run's `--cancel`): `exe args` in `cwd`,
/// stdio on null. Not [launch],
/// which truncates D/logs/watcher.out and .err for watcher launches only.
pub fn spawn_waited(exe: &str, args: &[String], cwd: &str) -> io::Result<Waited> {
    Command::new(exe)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(Waited)
}

impl Waited {
    /// Waits up to `timeout` for the child to end: its exit code as .NET's
    /// `ExitCode` reads it (128 + the signal for a killed one), or None
    /// while it still runs.
    pub fn wait(&mut self, timeout: Duration) -> Option<i32> {
        wait_child(&mut self.0, timeout)
    }
}

/// Runs are Windows only for now ([chatq_core::runs::cli::Refusal::WindowsOnly]):
/// the stub that keeps `chatqd run` building here. [spawn_logged] never starts
/// one, so none of its methods is reached.
pub struct Logged;

impl Logged {
    pub fn pid(&self) -> u32 {
        0
    }

    pub fn resume(&self) -> io::Result<()> {
        Ok(())
    }

    pub fn wait(&mut self, _timeout: Duration) -> Option<i32> {
        None
    }
}

// Deferred: DEFERRED.md "Runs off Windows"
pub fn spawn_logged(_line: &str, _cwd: &str, _env: &[String], _log: &Path) -> io::Result<Logged> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "runs are Windows only for now",
    ))
}

/// There is no job object to leave.
pub fn in_job() -> bool {
    false
}

/// A CLI [spawn_piped] started: std's child, its pipes already taken.
pub struct PipedChild(Child);

impl PipedChild {
    pub fn pid(&self) -> u32 {
        self.0.id()
    }

    /// Waits up to `timeout` for the process to end: its exit code as .NET's
    /// `ExitCode` reads it (128 + the signal for a killed one), or None
    /// while it still runs.
    pub fn wait(&mut self, timeout: Duration) -> Option<i32> {
        wait_child(&mut self.0, timeout)
    }
}

/// std's `Child` never reaps on drop, so one killed and dropped while chatqd
/// goes on (a fired guard) would stay a zombie that [alive] still answers
/// for. One already waited for returns at once.
impl Drop for PipedChild {
    fn drop(&mut self) {
        wait_child(&mut self.0, REAP_WAIT);
    }
}

/// How long a dropped child is given to end.
const REAP_WAIT: Duration = Duration::from_millis(500);

fn wait_child(child: &mut Child, timeout: Duration) -> Option<i32> {
    let end = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(s)) => return s.code().or(s.signal().map(|n| 128 + n)),
            Ok(None) if Instant::now() < end => thread::sleep(Duration::from_millis(50)),
            _ => return None,
        }
    }
}

/// SPEC 2.6's Unix spawn: `Command` with the argument list, no shell and no
/// `.cmd` rules, so `fl` is not read. Three pipes; every descriptor std
/// opens is close-on-exec, so nothing else reaches the child. `env` is the
/// block's `name=value` entries, replacing chatqd's own; None keeps it. The
/// child leads a process group of its own, which [kill_tree] signals.
// Deferred: DEFERRED.md "The Mac's process groups, never run in a terminal"
pub fn spawn_piped(
    exe: &str,
    args: &[String],
    cwd: &str,
    env: Option<&[String]>,
    _fl: Flavour,
) -> io::Result<Piped> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    if let Some(env) = env {
        cmd.env_clear();
        for (name, value) in env.iter().filter_map(|e| e.split_once('=')) {
            cmd.env(name, value);
        }
    }
    let mut child = cmd.spawn()?;
    let (Some(stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(io::Error::other("a pipe was not made"));
    };
    Ok(Piped {
        child: PipedChild(child),
        stdin: OwnedFd::from(stdin).into(),
        stdout: OwnedFd::from(stdout).into(),
        stderr: OwnedFd::from(stderr).into(),
    })
}

/// What ends a CLI and what it started when chatqd goes, however it goes: a
/// `chatqd tie` beside it, whose stdin only chatqd holds open. The system
/// closes that with a killed chatqd, and [hold] reads its end, as CPython's
/// `resource_tracker` learns that its parent died.
pub struct Tie(Child);

impl Tie {
    /// Ties `pid`, a CLI [spawn_piped] started and chatqd has not reaped, so
    /// that its start is its own.
    pub fn new(pid: u32) -> io::Result<Tie> {
        let start = procs::start_of(pid).ok_or(io::ErrorKind::NotFound)?;
        Command::new(std::env::current_exe()?)
            .args(["tie", "--pid", &pid.to_string()])
            .args(["--start", &start.to_string()])
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .map(Tie)
    }

    /// Nothing ends with chatqd any more: the helper is killed first, so it
    /// never reads the end.
    pub fn let_go(mut self) -> io::Result<()> {
        self.0.kill()?;
        self.0.wait().map(drop)
    }
}

/// Dropped and not let go, it ends the CLI, as the job object's last handle
/// does on Windows.
impl Drop for Tie {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        wait_child(&mut self.0, REAP_WAIT);
    }
}

/// `chatqd tie`: stays until its stdin ends, then ends the CLI at `pid` and
/// its group. Not where `start` says the pid is another process's by now; one
/// with no start is gone, and its group may still hold what it left.
pub fn hold(pid: u32, start: u64) {
    let _ = io::copy(&mut io::stdin(), &mut io::sink());
    if procs::start_of(pid).is_none_or(|s| s == start) {
        kill_tree(pid);
    }
}

/// The same set as .NET's `Kill(true)` then `Kill()` (SPEC 2.6): SIGKILL to
/// `pid` and every descendant found at the call, which is walked first, as
/// a killed parent's children would be re-parented out of reach. And to the
/// group `pid` leads ([spawn_piped], [launch]), where one whose parent had
/// exited before the walk still is. A pid that leads none names no group.
pub fn kill_tree(pid: u32) {
    let Ok(root) = libc::pid_t::try_from(pid) else {
        return;
    };
    let mut all = vec![root];
    let mut at = 0;
    while at < all.len() {
        for child in children(all[at]) {
            if !all.contains(&child) {
                all.push(child);
            }
        }
        at += 1;
    }
    // never our own group, nor 0 (ours too) or 1 (-1 is every process)
    // SAFETY: getpgrp only reads; a signal to a gone group is no harm.
    if root > 1 && root != unsafe { libc::getpgrp() } {
        unsafe { libc::kill(-root, libc::SIGKILL) };
    }
    for p in all {
        // SAFETY: a signal to a pid; a gone one is no harm.
        unsafe { libc::kill(p, libc::SIGKILL) };
    }
}

/// The direct children of `pid`, by `proc_listchildpids`. The call's answer
/// is read as a count by some libproc and as bytes by others, so the buffer
/// is read to its first 0 instead.
fn children(pid: libc::pid_t) -> Vec<libc::pid_t> {
    let mut buf = [0 as libc::pid_t; 1024];
    // SAFETY: buf is a writable buffer of exactly the size given.
    unsafe {
        libc::proc_listchildpids(
            pid,
            buf.as_mut_ptr().cast(),
            size_of_val(&buf) as libc::c_int,
        )
    };
    buf.into_iter().take_while(|&p| p > 0).collect()
}

#[link(name = "CFNetwork", kind = "framework")]
unsafe extern "C" {
    fn CFNetworkCopySystemProxySettings() -> CFDictionaryRef;
    fn CFNetworkCopyProxiesForURL(url: CFURLRef, settings: CFDictionaryRef) -> CFArrayRef;
    static kCFProxyTypeKey: CFStringRef;
    static kCFProxyHostNameKey: CFStringRef;
    static kCFProxyPortNumberKey: CFStringRef;
    static kCFProxyTypeHTTP: CFStringRef;
    static kCFProxyTypeHTTPS: CFStringRef;
    static kCFProxyTypeAutoConfigurationURL: CFStringRef;
    static kCFProxyTypeAutoConfigurationJavaScript: CFStringRef;
}

/// The system proxy for `url` (the origin alone), as .NET's `MacProxy` finds
/// it: CFNetwork's list for the URL under the system's settings, its
/// exceptions list included, then [proxy::pick]. A loopback host goes
/// direct, as on Windows. The answer is `http://host:port`. A PAC script is
/// not run: said once on stderr (a launched watcher's data/logs/watcher.err),
/// and the request goes direct. `HTTPS_PROXY`, which pwsh puts first, is not
/// read.
// Deferred: DEFERRED.md "chatqd's listening on a Mac"
pub fn system_proxy(url: &str) -> Option<String> {
    if loopback(url_host(url)) {
        return None;
    }
    match proxy::pick(&proxies(url)) {
        Picked::Proxy(p) => Some(p),
        Picked::Script => {
            static SAID: Once = Once::new();
            SAID.call_once(|| {
                let _ = writeln!(
                    io::stderr(),
                    "the system proxy is a PAC script, which chatqd does not run: going direct"
                );
            });
            None
        }
        Picked::Direct => None,
    }
}

/// CFNetwork's proxies for `url`, in the order to try them; none when a call
/// gives NULL. What a `Copy` or `Create` call returns is released here, by the
/// wrapper's drop; what is read out of the list is borrowed from it.
fn proxies(url: &str) -> Vec<Entry> {
    // SAFETY: no arguments; the dictionary is ours to release, or NULL.
    let settings = unsafe { CFNetworkCopySystemProxySettings() };
    if settings.is_null() {
        return Vec::new();
    }
    // SAFETY: not NULL, and owned by the Create rule.
    let settings: CFDictionary = unsafe { TCFType::wrap_under_create_rule(settings) };
    let text = CFString::new(url);
    // SAFETY: text lives over the call; NULL for a string that is no URL.
    let url = unsafe {
        CFURLCreateWithString(kCFAllocatorDefault, text.as_concrete_TypeRef(), ptr::null())
    };
    if url.is_null() {
        return Vec::new();
    }
    // SAFETY: not NULL, and owned by the Create rule.
    let url = unsafe { CFURL::wrap_under_create_rule(url) };
    // SAFETY: both arguments are live objects of the types asked for.
    let list = unsafe {
        CFNetworkCopyProxiesForURL(url.as_concrete_TypeRef(), settings.as_concrete_TypeRef())
    };
    if list.is_null() {
        return Vec::new();
    }
    // SAFETY: not NULL, and owned by the Create rule.
    let list: CFArray = unsafe { TCFType::wrap_under_create_rule(list) };
    list.get_all_values()
        .into_iter()
        .filter(|d| !d.is_null())
        // SAFETY: CFNetwork's list holds dictionaries, alive as long as it.
        .map(|d| unsafe { entry(d.cast()) })
        .collect()
}

/// One dictionary of CFNetwork's list.
///
/// # Safety
/// `d` is a live CFDictionary of CFNetwork's proxy keys.
unsafe fn entry(d: CFDictionaryRef) -> Entry {
    let value = |key: CFStringRef| {
        // SAFETY: d is live (the caller) and key is one of CFNetwork's.
        let v = unsafe { CFDictionaryGetValue(d, key.cast()) };
        // SAFETY: a value borrowed from d, retained by the wrapper.
        (!v.is_null()).then(|| unsafe { CFType::wrap_under_get_rule(v) })
    };
    // SAFETY: the constants are CFNetwork's own strings, only read.
    unsafe {
        let is = |v: &CFType, name: CFStringRef| CFEqual(v.as_CFTypeRef(), name.cast()) != 0;
        let kind = match value(kCFProxyTypeKey) {
            Some(t) if is(&t, kCFProxyTypeHTTP) => ProxyKind::Http,
            Some(t) if is(&t, kCFProxyTypeHTTPS) => ProxyKind::Https,
            Some(t)
                if is(&t, kCFProxyTypeAutoConfigurationURL)
                    || is(&t, kCFProxyTypeAutoConfigurationJavaScript) =>
            {
                ProxyKind::Script
            }
            _ => ProxyKind::Other,
        };
        Entry {
            kind,
            host: value(kCFProxyHostNameKey)
                .and_then(|v| v.downcast::<CFString>())
                .map(|s| s.to_string()),
            port: value(kCFProxyPortNumberKey)
                .and_then(|v| v.downcast::<CFNumber>())
                .and_then(|n| n.to_i64()),
        }
    }
}

/// chatqd's own peak resident set in bytes, for the tests that bound what a
/// flood holds in memory; 0 when it cannot be
/// read.
#[cfg(test)]
pub fn peak_working_set() -> u64 {
    let mut u = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // SAFETY: u is a valid out pointer; it is read only when the call says
    // it was filled in.
    unsafe {
        if libc::getrusage(libc::RUSAGE_SELF, u.as_mut_ptr()) != 0 {
            return 0;
        }
        // macOS counts bytes, other Unixes kilobytes
        let kb = if cfg!(target_os = "macos") { 1 } else { 1024 };
        u.assume_init().ru_maxrss as u64 * kb
    }
}
