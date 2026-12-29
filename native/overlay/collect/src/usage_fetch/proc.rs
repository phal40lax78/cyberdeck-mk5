//! The child processes the usage fetch starts - `gh` and `codex` - found
//! and started as chatq starts every CLI: no window, the session's own
//! variables dropped, a tree ended whole.

use super::Ctx;
use chatq_core::live::procs::{KILL_BOUND, kill_tree_bounded};
use chatq_core::runenv::ENV_DROP;
use regex::Regex;
use std::collections::HashMap;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How long past a child's own end its pipes are waited for: a process it
/// started may hold them for as long as it lives.
const DRAIN_GRACE: Duration = Duration::from_secs(1);

/// How often a running child, then its pipes, are looked at.
const POLL: Duration = Duration::from_millis(20);

/// A command for `exe` and `args`, in no window, with the dropped
/// variables removed, its three pipes ours.
pub fn command(exe: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(exe);
    c.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for k in ENV_DROP {
        c.env_remove(k);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    c
}

/// The child and all it started, ended: taskkill by its full path, waited
/// for [KILL_BOUND] at most ([kill_tree_bounded]); on a Unix, where that
/// ends nothing, the group [command] has the child lead. Only for a child
/// not yet waited for. The child's own kill stays behind both.
pub fn kill_tree(child: &mut Child) {
    kill_tree_bounded(child.id(), KILL_BOUND);
    #[cfg(unix)]
    crate::sys::spawn::kill_group(child.id());
    let _ = child.kill();
    let _ = child.wait();
}

/// What a child that ran to its end said.
pub struct Ran {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

/// Why a child did not run to its end.
pub enum Cut {
    Start(String),
    Timeout,
    Stopped,
}

/// A pipe read on a thread of its own: what has come so far, and the
/// thread, finished once the pipe has ended.
struct Drain {
    got: Arc<Mutex<Vec<u8>>>,
    reader: JoinHandle<()>,
}

fn drain(mut r: impl Read + Send + 'static) -> Drain {
    let got: Arc<Mutex<Vec<u8>>> = Arc::default();
    // weak: a reader that [run] leaves behind stores no more of what it reads
    let to = Arc::downgrade(&got);
    let reader = std::thread::spawn(move || {
        let mut b = [0; 8192];
        loop {
            match r.read(&mut b) {
                Ok(0) => return,
                Ok(n) => {
                    if let Some(to) = to.upgrade()
                        && let Ok(mut to) = to.lock()
                    {
                        to.extend_from_slice(&b[..n]);
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    });
    Drain { got, reader }
}

/// Runs `c` to its end, its stdin closed at once, its output read until its
/// pipes end or [DRAIN_GRACE] after it; ended with its tree at `ctx`'s
/// deadline or its stop.
pub fn run(mut c: Command, ctx: &Ctx) -> Result<Ran, Cut> {
    let mut child = c.spawn().map_err(|e| Cut::Start(e.to_string()))?;
    drop(child.stdin.take());
    let out = child.stdout.take().map(drain);
    let err = child.stderr.take().map(drain);
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                // A process the child started may hold a pipe on. What has
                // come is then the answer, never a timeout, and no tree is
                // killed: the child's pid is free. The reader left behind
                // keeps its thread until that process ends.
                let now = Instant::now();
                // not past the deadline, but for one look when the child
                // ended right at it
                let until = (now + DRAIN_GRACE).min(ctx.deadline.max(now + POLL));
                while [&out, &err]
                    .into_iter()
                    .flatten()
                    .any(|d| !d.reader.is_finished())
                    && Instant::now() < until
                {
                    if ctx.stopped() {
                        return Err(Cut::Stopped);
                    }
                    std::thread::sleep(POLL);
                }
                let text = |d: Option<Drain>| {
                    d.and_then(|d| {
                        let b = d.got.lock().ok()?;
                        Some(String::from_utf8_lossy(&b).into_owned())
                    })
                    .unwrap_or_default()
                };
                return Ok(Ran {
                    code: st.code(),
                    out: text(out),
                    err: text(err),
                });
            }
            Ok(None) => {}
            Err(e) => {
                kill_tree(&mut child);
                return Err(Cut::Start(e.to_string()));
            }
        }
        if ctx.stopped() {
            kill_tree(&mut child);
            return Err(Cut::Stopped);
        }
        if ctx.left().is_zero() {
            kill_tree(&mut child);
            return Err(Cut::Timeout);
        }
        std::thread::sleep(POLL);
    }
}

/// The `gh` to ask: `CHATQ_GH`, else the one on PATH; it must exist.
pub fn find_gh() -> Option<PathBuf> {
    let p = match std::env::var("CHATQ_GH").ok().filter(|v| !v.is_empty()) {
        Some(v) => PathBuf::from(v),
        None => {
            let env = chatq_core::clifind::Env::process(Path::new(""), Path::new(""));
            env.on_path("gh")?
        }
    };
    p.exists().then_some(p)
}

static CLI_VERSIONS: LazyLock<Mutex<HashMap<PathBuf, Option<String>>>> =
    LazyLock::new(Mutex::default);
static SEMVER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\d+\.\d+\.\d+)").expect("a valid pattern"));

/// `<exe> --version`'s first line's
/// x.y.z, cached by path for the process's life; `fresh` asks again. A
/// version that will not come in 10 s is none.
pub fn cli_version(exe: &Path, fresh: bool) -> Option<String> {
    if !fresh && let Some(v) = CLI_VERSIONS.lock().ok()?.get(exe) {
        return v.clone();
    }
    let ctx = Ctx {
        deadline: std::time::Instant::now() + Duration::from_secs(10),
        stop: Default::default(),
    };
    let v = run(command(exe, &["--version"]), &ctx).ok().and_then(|r| {
        let line = r.out.lines().next().unwrap_or("").to_string();
        SEMVER.captures(&line).map(|m| m[1].to_string())
    });
    if let Ok(mut m) = CLI_VERSIONS.lock() {
        m.insert(exe.to_path_buf(), v.clone());
    }
    v
}

#[cfg(test)]
mod stdin_tests {
    use super::*;

    /// A child that reads its stdin first (agy, gh) gets its own, closed: it
    /// does not wait on the console.
    #[test]
    fn a_child_that_reads_its_stdin_first_ends_at_once() {
        let c = if cfg!(windows) {
            command(Path::new("cmd"), &["/d", "/c", "set /p x=& echo done"])
        } else {
            command(Path::new("sh"), &["-c", "cat; echo done"])
        };
        let ctx = Ctx {
            deadline: Instant::now() + Duration::from_secs(10),
            stop: Default::default(),
        };
        let r = run(c, &ctx).unwrap_or_else(|_| panic!("it waited on its stdin"));
        assert!(r.out.contains("done"), "{}", r.out);
    }
}
