//! The watcher started again, by the host itself: [Start-ChatqWatcherProcess](src/watcher.ps1)
//! with the engine it picks ([Get-ChatqWatcherEngine](src/watcher.ps1)),
//! which `ask-watch` ([crate::actions::ask_watch]) asks for when a watcher
//! that was up has gone with a job queued
//! ([Test-ChatqWatcherRequest](src/commands.ps1)).
//!
//! The decision and the commands are chatq-core's ([chatq_core::launch], the
//! same code chatqd's respawn runs); the launch is detached as the step
//! detaches it, in the home folder, a PowerShell watcher with a hidden
//! console of its own ([crate::sys::spawn::launch]). Pinned by the respawn
//! cases of native/vectors/overlay-actions.json: the engine, the exe, the
//! arguments and the PowerShell watcher's command, as the step's own seam
//! (`$script:ChatqSpawn`) sees them.
//!
//! What differs from the step, on purpose:
//! - the culture a native watcher is told is the user's, read from Windows
//!   ([crate::sys::current_culture]), where the step's is its PowerShell's
//!   (deferred: DEFERRED.md "A watcher's culture read by the host, not the
//!   step");
//! - a native launch's pending.json is written before the child runs, as
//!   chatqd's respawn writes it, not after, with the launch id the child is
//!   given as `--launch-id` and acks by (docs/m7-spec.md 6.1);
//! - the fuse alert a blown fuse sends ([Send-ChatqNativeFuseAlert](src/watcher.ps1))
//!   is left to the next launch from PowerShell, as it is after chatqd's own
//!   respawn.

use crate::actions::ActEnv;
use crate::sys::spawn::Kind;
use chatq_core::culture::Culture;
use chatq_core::jobstore::new_guid;
use chatq_core::launch::{
    self, Ask, Probes, ack_pending_id, binary_path, native_args, preflight, ps_watcher_args,
    ps_watcher_command, read_loader_version, record_strike, runnable, stable_path,
    write_pending_id,
};
use chatq_core::log::add_log_line;
use chatq_core::paths::{LOADER, join};
use std::path::Path;
use std::sync::Arc;

/// One watcher launch: what [Get-ChatqWatcherLaunch](src/watcher.ps1) gives
/// the start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub native: bool,
    pub exe: String,
    pub args: Vec<String>,
    /// the PowerShell watcher's command, before it is encoded
    pub command: Option<String>,
    /// the folder it starts in
    pub cwd: String,
}

/// Starts a launch, calling the function with the pid before the child runs
/// (a native launch leaves its pending.json there); Err with why it did not.
pub type SpawnFn = dyn Fn(&Launch, &mut dyn FnMut(u32)) -> Result<(), String> + Send + Sync;

/// `$env:NAME`.
pub type EnvFn = dyn Fn(&str) -> Option<String> + Send + Sync;

/// What a watcher's restart reads of the machine and does to it.
#[derive(Clone)]
pub struct Respawn {
    /// the PowerShell the step would run in, `(Get-Process -Id $PID).Path`:
    /// the PowerShell watcher's, and a native one's for the helpers it starts
    pub ps: String,
    /// `$env:NAME`
    pub env: Arc<EnvFn>,
    /// `Get-Culture`
    pub culture: Arc<dyn Fn() -> Culture + Send + Sync>,
    pub spawn: Arc<SpawnFn>,
}

impl Respawn {
    /// Starts nothing: a host that has not been given a PowerShell to start
    /// a watcher with.
    pub fn unwired() -> Respawn {
        Respawn {
            ps: String::new(),
            env: Arc::new(|n| std::env::var(n).ok()),
            culture: Arc::new(Culture::invariant),
            spawn: Arc::new(|_, _| Err("no launch is wired".into())),
        }
    }

    /// The machine's: this process's environment, the user's culture, real
    /// processes.
    pub fn real(ps: String) -> Respawn {
        Respawn {
            ps,
            env: Arc::new(|n| std::env::var(n).ok()),
            culture: Arc::new(crate::sys::current_culture),
            spawn: Arc::new(|l, before| {
                let kind = if l.native { Kind::Native } else { Kind::Ps };
                crate::sys::spawn::launch(kind, &l.exe, &l.args, &l.cwd, before)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }),
        }
    }

    fn var(&self, n: &str) -> Option<String> {
        (self.env)(n).filter(|s| !s.is_empty())
    }

    /// `$HOME`, never the caller's folder: the watcher runs on for hours.
    fn home(&self, root: &str) -> String {
        let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        self.var(var).unwrap_or_else(|| root.to_string())
    }
}

/// chatqd.log, beside chatqd's own lines ([Add-ChatqLogLine](src/queue.ps1)).
fn dlog(env: &ActEnv, text: &str) {
    let _ = add_log_line(&env.paths.log_dir(), "chatqd.log", text, (env.now)());
}

/// The decision (SPEC 4.2): the loader's version and the binary to start, or
/// why the PowerShell watcher. Every strike it finds is logged, as the step logs it.
fn decide(env: &ActEnv, script: &str) -> Result<(String, String), String> {
    let p = &env.paths;
    let Some(version) = read_loader_version(Path::new(script)) else {
        return Err(format!("the scripts' version cannot be read from {script}"));
    };
    let probes = Probes {
        live_chatqd: &crate::sys::is_chatqd,
        alive: &crate::sys::alive,
    };
    let engine = env.respawn.var("CHATQ_ENGINE");
    let cfg = chatq_core::config::read_config(&p.config(), env.fl);
    let named = env.respawn.var("CHATQ_CHATQD");
    let bin = binary_path(p, &version, named.as_deref());
    let stable = stable_path(p);
    let mut pre = |b: &Path| preflight(b, &p.root, &version);
    let ask = Ask {
        engine_env: engine.as_deref(),
        cfg: &cfg,
        native_os: cfg!(any(windows, target_os = "macos")),
        bin: &bin,
        stable: named.is_none().then_some(stable.as_path()),
        runnable: &runnable,
        preflight: &mut pre,
        strike: true,
    };
    let d = launch::decide(p, &version, (env.now)(), &probes, ask);
    for s in &d.strikes {
        dlog(env, &format!("fuse strike: {s}"));
    }
    d.native.map(|bin| (version, bin))
}

/// Start-ChatqWatcherProcess: the watcher this launch's decision picks,
/// started. Whether one was started, not whether it came up.
pub fn start_process(env: &ActEnv) -> bool {
    let p = &env.paths;
    let r = &env.respawn;
    let script = join(&p.root, LOADER);
    if !Path::new(&script).is_file() {
        return false;
    }
    let cwd = r.home(&p.root);
    if let Ok((version, bin)) = decide(env, &script) {
        let version = version.as_str();
        let culture = (r.culture)().to_arg();
        // this launch's id (docs/m7-spec.md 6.1): on the child's line, and in
        // the record it acks by
        let id = new_guid();
        let mut args = native_args(&p.root, &script, &r.ps, Some(&culture));
        args.extend(["--launch-id".to_string(), id.clone()]);
        let l = Launch {
            native: true,
            exe: bin,
            args,
            command: None,
            cwd: cwd.clone(),
        };
        let mut wrote = None;
        let mut pending = |pid: u32| {
            wrote = Some(pid);
            let _ = write_pending_id(p, &id, Some(pid), version, (env.now)());
        };
        match (r.spawn)(&l, &mut pending) {
            Ok(()) => return true,
            Err(e) => {
                // a child ended before it ran never acks: its pending record
                // goes, or this one failure would be a second strike later
                if let Some(pid) = wrote {
                    ack_pending_id(p, &id, pid);
                }
                let _ = record_strike(p, version, "start failed", None, (env.now)());
                dlog(env, &format!("fuse strike: chatqd did not start: {e}"));
            }
        }
    }
    let cmd = ps_watcher_command(
        &script,
        &p.logs,
        r.var("CHATQ_CLAUDE").as_deref(),
        r.var("CHATQ_CODEX").as_deref(),
        r.var("CHATQ_ANTIGRAVITY").as_deref(),
        r.var("CHATQ_COPILOTCLI").as_deref(),
    );
    let l = Launch {
        native: false,
        exe: r.ps.clone(),
        args: ps_watcher_args(&cmd),
        command: Some(cmd),
        cwd,
    };
    (r.spawn)(&l, &mut |_| {}).is_ok()
}
