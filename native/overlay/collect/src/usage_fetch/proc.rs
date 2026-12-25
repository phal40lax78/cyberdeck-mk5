//! The child processes the usage fetch starts - `gh` and `codex` - found
//! and started as chatq starts every CLI ([New-ChatqProcessStartInfo](src/queue.ps1)):
//! no window, the session's own variables dropped, a tree ended whole
//! ([Stop-ChatqTree](src/queue.ps1)).

use super::Ctx;
use chatq_core::runenv::ENV_DROP;
use regex::Regex;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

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
    c
}

/// The child and all it started, ended.
pub fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        let mut k = Command::new("taskkill.exe");
        k.args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        {
            use std::os::windows::process::CommandExt;
            k.creation_flags(0x0800_0000);
        }
        let _ = k.status();
    }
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

fn drain(r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut b = Vec::new();
        let mut r = r;
        let _ = r.read_to_end(&mut b);
        String::from_utf8_lossy(&b).into_owned()
    })
}

/// Runs `c` to its end, its stdin closed at once, its output read whole;
/// ended with its tree at `ctx`'s deadline or its stop.
pub fn run(mut c: Command, ctx: &Ctx) -> Result<Ran, Cut> {
    let mut child = c.spawn().map_err(|e| Cut::Start(e.to_string()))?;
    drop(child.stdin.take());
    let out = child.stdout.take().map(drain);
    let err = child.stderr.take().map(drain);
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                let text = |h: Option<std::thread::JoinHandle<String>>| {
                    h.and_then(|h| h.join().ok()).unwrap_or_default()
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
        std::thread::sleep(Duration::from_millis(20));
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

/// [Get-ChatqCliVersion](src/queue.ps1): `<exe> --version`'s first line's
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
