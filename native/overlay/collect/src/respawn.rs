//! The watcher started again, by the host itself, which `ask-watch`
//! ([crate::actions::ask_watch]) asks for when a watcher that was up has gone
//! with a job queued
//! (the watcher request).
//!
//! chatqd and nothing else: where it cannot be started, chatqd.log says why
//! and the queued prompts stay where they are.
//! The decision is chatq-core's ([chatq_core::launch], the same code chatqd's
//! respawn runs), with the words that once picked a PowerShell watcher
//! (`CHATQ_ENGINE=ps`, config.json's `watcher`) read as absent; the launch is
//! detached, in the home folder ([crate::sys::spawn::launch]). The outbox's
//! sender is the other launch the host makes, over the same [SpawnFn]
//! ([crate::outbox::kick]). Pinned by the respawn cases of
//! native/vectors/overlay-actions.json: the exe and the arguments.
//!
//! Two things to know:
//! - the culture the child is told is the user's, read from Windows
//!   ([crate::sys::current_culture])
//!   (deferred: DEFERRED.md "A watcher's culture read by the host, not the
//!   step");
//! - a native launch's pending.json is written before the child runs, as
//!   chatqd's respawn writes it, not after, with the launch id the child is
//!   given as `--launch-id` and acks by (docs/m7-spec.md 6.1). Off Windows
//!   nothing holds the child back, so the record goes in before the spawn,
//!   with no pid, and the pid is added after ([launch_recorded]).

use crate::actions::ActEnv;
use chatq_core::culture::Culture;
use chatq_core::jobstore::new_guid;
use chatq_core::launch::{
    self, Ask, Probes, ack_pending_id, add_pending_pid, binary_path, fuse_blown, native_args,
    preflight, read_loader_version, record_strike, runnable, stable_path, write_pending_id,
};
use chatq_core::log::add_log_line;
use chatq_core::paths::{LOADER, Paths, join};
use chatq_core::time::Instant;
use std::path::Path;
use std::sync::Arc;

/// One watcher launch: what the start is
/// given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub exe: String,
    pub args: Vec<String>,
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
    /// the PowerShell chatqd is told of (`--ps`): its edition decides how
    /// stamps and JSON are read, and a command of the user's runs in it
    pub ps: String,
    /// `$env:NAME`
    pub env: Arc<EnvFn>,
    /// `Get-Culture`
    pub culture: Arc<dyn Fn() -> Culture + Send + Sync>,
    pub spawn: Arc<SpawnFn>,
}

impl Respawn {
    /// Starts nothing: a host that has not been given what to start a
    /// watcher with.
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
                crate::sys::spawn::launch(&l.exe, &l.args, &l.cwd, before)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }),
        }
    }

    fn var(&self, n: &str) -> Option<String> {
        (self.env)(n).filter(|s| !s.is_empty())
    }

    /// `$HOME`, never the caller's folder: the watcher runs on for hours.
    pub(crate) fn home(&self, root: &str) -> String {
        let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        self.var(var).unwrap_or_else(|| root.to_string())
    }
}

/// The PowerShell a watcher is told of (`--ps`): pwsh on the PATH;
/// else, on Windows, pwsh 7's standard install or Windows PowerShell 5.1.
/// Elsewhere where Homebrew (Intel, then Apple silicon) and the pkg leave
/// pwsh, else the bare name: a host started with a short PATH finds neither
/// by it.
pub fn installed_ps() -> String {
    let exe = if cfg!(windows) { "pwsh.exe" } else { "pwsh" };
    let on_path = std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p)
            .map(|d| d.join(exe))
            .find(|f| f.is_file())
    });
    if let Some(p) = on_path {
        return p.to_string_lossy().into_owned();
    }
    #[cfg(not(windows))]
    return unix_pwsh(&|p| Path::new(p).is_file());
    #[cfg(windows)]
    standard_ps()
}

#[cfg(any(not(windows), test))]
fn unix_pwsh(is_file: &dyn Fn(&str) -> bool) -> String {
    ["/usr/local/bin/pwsh", "/opt/homebrew/bin/pwsh"]
        .into_iter()
        .find(|p| is_file(p))
        .unwrap_or("pwsh")
        .into()
}

/// pwsh 7's standard install, else Windows PowerShell 5.1.
#[cfg(windows)]
fn standard_ps() -> String {
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        let std7 = Path::new(&pf).join("PowerShell").join("7").join("pwsh.exe");
        if std7.is_file() {
            return std7.to_string_lossy().into_owned();
        }
    }
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Path::new(&root)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
        .to_string_lossy()
        .into_owned()
}

/// chatqd.log, beside chatqd's own lines.
fn dlog(env: &ActEnv, text: &str) {
    let _ = add_log_line(&env.paths.log_dir(), "chatqd.log", text, (env.now)());
}

/// The decision (SPEC 4.2): the loader's version and the binary to start, or
/// why none. Every strike it finds is logged. Asked
/// again after a strike it found, unless that blew the fuse: there is nothing
/// else to start, and the second look finds the strike already counted.
fn decide(env: &ActEnv, script: &str) -> Result<(String, String), String> {
    let p = &env.paths;
    let Some(version) = read_loader_version(Path::new(script)) else {
        return Err(format!("the scripts' version cannot be read from {script}"));
    };
    let probes = Probes {
        live_chatqd: &crate::sys::is_chatqd,
        alive: &crate::sys::alive,
    };
    let named = env.respawn.var("CHATQ_CHATQD");
    let bin = binary_path(p, &version, named.as_deref());
    let stable = stable_path(p);
    let look = || {
        let mut pre = |b: &Path| preflight(b, &p.root, &version);
        let ask = Ask {
            engine_env: None,
            cfg: &serde_json::Value::Null,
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
        d
    };
    let mut d = look();
    if d.native.is_err() && !d.strikes.is_empty() && !fuse_blown(p, &version, (env.now)()) {
        d = look();
    }
    d.native.map(|bin| (version, bin))
}

/// A native watcher's launch with its pending.json, which the child acks by
/// `id`. `held`: the spawn keeps the child from running until the function it
/// calls has returned (Windows), so the record is written whole in there.
/// Else the child may ack at once: the record is there, with no pid, before
/// the spawn, and the pid is added only if the child has not acked yet. A
/// child that never ran takes its record back, or this one failure would be a
/// second strike later.
fn launch_recorded(
    p: &Paths,
    spawn: &SpawnFn,
    l: &Launch,
    id: &str,
    version: &str,
    now: &dyn Fn() -> Instant,
    held: bool,
) -> Result<(), String> {
    if !held {
        let _ = write_pending_id(p, id, None, version, now());
    }
    let mut ran = None;
    let out = spawn(l, &mut |pid| {
        ran = Some(pid);
        let _ = if held {
            write_pending_id(p, id, Some(pid), version, now())
        } else {
            add_pending_pid(p, id, pid).map(drop)
        };
    });
    // by id: the pid matters only for a record that has none
    if out.is_err() && (ran.is_some() || !held) {
        ack_pending_id(p, id, ran.unwrap_or(0));
    }
    out
}

/// chatqd's watcher, started. Whether one was
/// started, not whether it came up; where none was, chatqd.log says why.
pub fn start_process(env: &ActEnv) -> bool {
    let p = &env.paths;
    let r = &env.respawn;
    let script = join(&p.root, LOADER);
    if !Path::new(&script).is_file() {
        return false;
    }
    let (version, bin) = match decide(env, &script) {
        Ok(d) => d,
        Err(why) => {
            dlog(env, &format!("the watcher was not started: {why}"));
            return false;
        }
    };
    let version = version.as_str();
    let culture = (r.culture)().to_arg();
    // this launch's id (docs/m7-spec.md 6.1): on the child's line, and in
    // the record it acks by
    let id = new_guid();
    let mut args = native_args(&p.root, &script, &r.ps, Some(&culture));
    args.extend(["--launch-id".to_string(), id.clone()]);
    let l = Launch {
        exe: bin,
        args,
        cwd: r.home(&p.root),
    };
    let now = || (env.now)();
    match launch_recorded(p, &*r.spawn, &l, &id, version, &now, cfg!(windows)) {
        Ok(()) => true,
        Err(e) => {
            let _ = record_strike(p, version, "start failed", None, (env.now)());
            dlog(env, &format!("fuse strike: chatqd did not start: {e}"));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// The record as the spawn finds it, as its child has it, and as it is
    /// left: a child that acks as soon as it runs, and one that never runs.
    #[test]
    fn a_launch_leaves_its_record_where_its_child_can_ack_it() {
        for (held, runs, acks) in [
            (true, true, false),
            (false, true, false),
            (false, true, true),
            (true, false, false),
            (false, false, false),
        ] {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
                "../../target/test-data/collect-launch-record-{held}{runs}{acks}"
            ));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            let p = Paths::new(&root.to_string_lossy());
            let read = |p: &Paths| -> Option<Value> {
                serde_json::from_str(&std::fs::read_to_string(p.pending()).ok()?).ok()
            };
            let seen = std::sync::Mutex::new((None, None));
            let at = p.clone();
            let (s2, p2) = (std::sync::Arc::new(seen), at.clone());
            let s3 = s2.clone();
            let spawn: Box<SpawnFn> = Box::new(move |_, before| {
                let found = read(&p2);
                if acks {
                    ack_pending_id(&p2, "the-id", 77);
                }
                if runs {
                    before(77);
                }
                *s3.lock().unwrap() = (found, read(&p2));
                if runs { Ok(()) } else { Err("denied".into()) }
            });
            let l = Launch {
                exe: String::new(),
                args: Vec::new(),
                cwd: String::new(),
            };
            let now = || chrono::Utc::now();
            let out = launch_recorded(&p, &*spawn, &l, "the-id", "9.9.9", &now, held);
            assert_eq!(out.is_ok(), runs);
            let (found, after) = s2.lock().unwrap().clone();
            let case = format!("held {held}, runs {runs}, acks {acks}");
            // held back, nothing is written until the pid is known
            assert_eq!(found.is_some(), !held, "{case}");
            if let Some(v) = &found {
                assert_eq!(v["id"], "the-id", "{case}");
                assert!(v.get("pid").is_none(), "{case}");
            }
            if acks {
                assert!(after.is_none(), "{case}: an acked record came back");
            } else if runs {
                assert_eq!(after.unwrap()["pid"], 77, "{case}");
            }
            assert_eq!(p.pending().exists(), runs && !acks, "{case}");
        }
    }

    /// A root with its loader (9.9.9) and a binary that is no program, past
    /// preflight where `verified`; each launch kept, and answered by `ok`.
    fn rig(name: &str, verified: bool, ok: bool) -> (ActEnv, Arc<std::sync::Mutex<Vec<Launch>>>) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../target/test-data/collect-respawn-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join("bin").join("9.9.9").join(launch::TARGET);
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(root.join("data").join("native")).unwrap();
        std::fs::write(root.join(LOADER), "$script:ChatVersion = '9.9.9'\n").unwrap();
        let bin = bin.join(if cfg!(windows) {
            "chatqd.exe"
        } else {
            "chatqd"
        });
        std::fs::write(&bin, [1, 2, 3]).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut env = ActEnv::new(
            Paths::new(&root.to_string_lossy()),
            chatq_core::time::Flavour::Core,
            chatq_core::time::Zone::Local,
        );
        if verified {
            let id = launch::Identity::of(&bin).unwrap();
            launch::add_verified(&env.paths, &id, "9.9.9", (env.now)()).unwrap();
        }
        let seen: Arc<std::sync::Mutex<Vec<Launch>>> = Arc::default();
        let keep = seen.clone();
        let home = root.join("home [1]").to_string_lossy().into_owned();
        env.respawn = Respawn {
            ps: "ps".into(),
            env: Arc::new(move |n| (n == "USERPROFILE" || n == "HOME").then(|| home.clone())),
            culture: Arc::new(Culture::invariant),
            spawn: Arc::new(move |l, _| {
                keep.lock().unwrap().push(l.clone());
                if ok { Ok(()) } else { Err("refused".into()) }
            }),
        };
        (env, seen)
    }

    fn said(env: &ActEnv) -> (String, String) {
        let read = |p: std::path::PathBuf| std::fs::read_to_string(p).unwrap_or_default();
        (
            read(env.paths.fuse()),
            read(env.paths.log_dir().join("chatqd.log")),
        )
    }

    #[test]
    fn a_launch_starts_at_home_with_a_new_id_each_time() {
        let (env, seen) = rig("args", true, true);
        assert!(start_process(&env) && start_process(&env));
        let seen = seen.lock().unwrap();
        let home = seen[0].cwd.clone();
        assert!(home.ends_with("home [1]"), "{home}");
        let a = &seen[0].args;
        assert_eq!(a[0], "watch");
        assert_eq!(a[7], "--culture");
        assert_eq!(a[8], Culture::invariant().to_arg());
        assert_eq!(a[9], "--launch-id");
        assert_ne!(a[10], seen[1].args[10]);
    }

    #[test]
    fn a_launch_never_acked_or_a_dead_holder_is_a_strike_and_chatqd_starts_again() {
        let (env, seen) = rig("strikes", true, true);
        let old = (env.now)() - chrono::Duration::minutes(1);
        launch::write_pending(&env.paths, 4_000_000_000, "9.9.9", old).unwrap();
        assert!(start_process(&env));
        assert!(said(&env).0.contains("no ack"));
        launch::write_last(&env.paths, 4_000_000_000, "9.9.9", "holding", old).unwrap();
        std::fs::write(env.paths.pid(), "4000000000\n").unwrap();
        assert!(start_process(&env));
        let (fuse, log) = said(&env);
        assert!(fuse.contains("crash"), "{fuse}");
        assert!(
            log.contains("fuse strike: a launch was never acked"),
            "{log}"
        );
        assert_eq!(seen.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_failed_preflight_or_start_is_a_strike_and_starts_nothing() {
        let (env, seen) = rig("preflight", false, true);
        assert!(!start_process(&env));
        let (fuse, log) = said(&env);
        assert!(fuse.contains("preflight"), "{fuse}");
        assert!(log.contains("preflight failed"), "{log}");
        assert!(seen.lock().unwrap().is_empty());

        let (env, _) = rig("refused", true, false);
        assert!(!start_process(&env));
        let (fuse, log) = said(&env);
        assert!(fuse.contains("start failed"), "{fuse}");
        assert!(log.contains("chatqd did not start: refused"), "{log}");

        // no version to read from the scripts: nothing is decided or started
        let (env, seen) = rig("noversion", true, true);
        std::fs::write(join(&env.paths.root, LOADER), "# nothing\n").unwrap();
        assert!(!start_process(&env));
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn a_macs_pwsh_is_looked_for_where_homebrew_and_the_pkg_leave_it() {
        let has = |want: &'static str| move |p: &str| p == want;
        for p in ["/usr/local/bin/pwsh", "/opt/homebrew/bin/pwsh"] {
            assert_eq!(super::unix_pwsh(&has(p)), p);
        }
        assert_eq!(super::unix_pwsh(&|_| false), "pwsh");
    }
}
