//! Invoke-ChatqAlertCommand: the plan and the spawn (spec 4.6). The plan is
//! split from the spawn so a test can compare what would run, per caller,
//! without a process.

use crate::alert::Caller;
use chatq_core::json::{get, to_ps_string, truthy};
use chatq_core::launch::encode_command;
use chatq_core::runenv::child_env;
use chatq_core::time::Flavour;
use serde_json::Value;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// `$script:ChatqHookTimeoutSec`'s default: how long a command runs.
const HOOK_TIMEOUT: Duration = Duration::from_secs(30);

/// A push a run waits on holds its command to this.
const QUICK_TIMEOUT: Duration = Duration::from_secs(8);

/// What [Invoke-ChatqAlertCommand](src/alerts.ps1) runs: the caller's own
/// PowerShell with the command as `-EncodedCommand`, so no chat title ever
/// lands on a command line where cmd's `%VAR%` expansion or a stray `&` could
/// make it code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandPlan {
    /// What `(Get-Process -Id $PID).Path` names: the watcher's `--ps`, the
    /// CLI's own exe, the host's configured one
    pub exe: PathBuf,
    pub args: Vec<String>,
    /// `-SetEnv`, in the order the function builds it: a value sets the
    /// variable, None (PowerShell's empty string) removes it
    pub env: Vec<(String, Option<String>)>,
    pub timeout: Duration,
}

/// What the function is given besides the config: `$Event`, `$Title`, `$Text`
/// (the look's body), `$Priority`, `$Present`, `-Link` (empty for none),
/// `-Quick`, and Test-ChatqQuietIn's answer, which the function asks of the
/// clock itself.
#[derive(Clone, Copy, Default)]
pub struct Fields<'a> {
    pub event: &'a str,
    pub title: &'a str,
    pub text: &'a str,
    pub priority: i32,
    pub present: bool,
    pub link: &'a str,
    pub quiet: bool,
    pub quick: bool,
}

/// The command `cfg` holds, `[string]$Cfg.command` where it is set.
pub fn command_of(cfg: &Value) -> Option<String> {
    let c = get(Some(cfg), "command");
    truthy(c).then(|| to_ps_string(c))
}

/// The plan of [Invoke-ChatqAlertCommand](src/alerts.ps1), None when no
/// command is set (the function returns `$null`). The alert goes in as
/// `CHATQ_EVENT`, `CHATQ_TITLE`, `CHATQ_TEXT`, `CHATQ_PRIORITY`, `CHATQ_JOB`
/// (the caller's `#<seq>` or empty), `CHATQ_PRESENT` (`1` or `0`),
/// `CHATQ_LINK` and `CHATQ_QUIET` (`1` or `0`: quiet hours hold the phone's
/// alerts, not the command, which is told). The limit is 30 s, at most 8 with
/// `quick`.
pub fn plan(caller: &Caller, cfg: &Value, f: &Fields) -> Option<CommandPlan> {
    let cmd = command_of(cfg)?;
    let flag = |b: bool| if b { "1" } else { "0" };
    let set = |k: &str, v: &str| (k.to_string(), Some(v.to_string()).filter(|v| !v.is_empty()));
    let timeout = if f.quick {
        HOOK_TIMEOUT.min(QUICK_TIMEOUT)
    } else {
        HOOK_TIMEOUT
    };
    Some(CommandPlan {
        exe: caller.ps.clone(),
        args: vec![
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-EncodedCommand".into(),
            encode_command(&cmd),
        ],
        env: vec![
            set("CHATQ_EVENT", f.event),
            set("CHATQ_TITLE", f.title),
            set("CHATQ_TEXT", f.text),
            set("CHATQ_PRIORITY", &f.priority.to_string()),
            set("CHATQ_JOB", caller.job_tag.as_deref().unwrap_or("")),
            set("CHATQ_PRESENT", flag(f.present)),
            set("CHATQ_LINK", f.link),
            set("CHATQ_QUIET", flag(f.quiet)),
        ],
        timeout,
    })
}

/// A thread that reads a pipe to its end and throws it away.
fn drain<R: Read + Send + 'static>(s: Option<R>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        if let Some(mut s) = s {
            let _ = std::io::copy(&mut s, &mut std::io::sink());
        }
    })
}
/// The spawn, as `New-ChatqProcessStartInfo` and `Invoke-ChatqProcess` do it
/// (src/queue.ps1) with nothing to read from the command. No window,
/// stdin an empty pipe closed at once, stdout and stderr piped and drained on
/// threads (so a chatty command cannot fill a pipe and hang), the
/// environment [child_env] makes, the cwd left as it is. Past the deadline
/// the process tree is killed. Ok is the exit code; Err is what follows
/// `command: `: `stopped after N s`, or why it did not start.
pub fn run(plan: &CommandPlan, fl: Flavour) -> Result<i32, String> {
    let parent: Vec<(String, String)> = std::env::vars_os()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.to_string_lossy().into_owned(),
            )
        })
        .collect();
    let mut cmd = Command::new(&plan.exe);
    cmd.args(&plan.args)
        .env_clear()
        .envs(child_env(&parent, &plan.env, fl))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    drop(child.stdin.take());
    let out = drain(child.stdout.take());
    let err = drain(child.stderr.take());
    let deadline = Instant::now() + plan.timeout;
    let result = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status.code().unwrap_or(-1)),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(None) => {
                chatq_core::live::procs::kill_tree_bounded(
                    child.id(),
                    chatq_core::live::procs::KILL_BOUND,
                );
                let _ = child.kill();
                let _ = child.wait();
                break Err(format!("stopped after {} s", plan.timeout.as_secs()));
            }
            Err(e) => break Err(e.to_string()),
        }
    };
    // the pipes close with the process; a grandchild that holds one open must
    // not keep the sender waiting, so the drains are not joined past a moment
    for t in [out, err] {
        let end = Instant::now() + Duration::from_secs(5);
        while !t.is_finished() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    result
}

#[cfg(test)]
mod tests;
