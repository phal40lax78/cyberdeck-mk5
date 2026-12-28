//! The outbox's sender started by the host
//! ([Start-ChatqOutboxSender](src/phone.ps1)): `chatqd outbox` from the
//! verified chatqd the watcher runs from ([sender_exe]), else the hidden
//! Windows PowerShell [Get-ChatqOutboxLaunch](src/phone.ps1) describes. None
//! while one runs already - its lock held means it looks at the folder again
//! before it leaves.

use crate::actions::ActEnv;
use crate::respawn::{Launch, SpawnFn};
use chatq_core::fsx;
use chatq_core::launch::{ps_outbox_args, ps_outbox_command, read_loader_version, sender_exe};
use chatq_core::log::add_log_line;
use chatq_core::paths::{LOADER, join};
use std::path::Path;
use std::sync::Arc;

/// What starting a sender does to the machine.
#[derive(Clone)]
pub struct Outbox {
    pub spawn: Arc<SpawnFn>,
}

impl Outbox {
    /// Starts nothing: a host that has not been given what to start it with.
    pub fn unwired() -> Outbox {
        Outbox {
            spawn: Arc::new(|_, _| Err("no launch is wired".into())),
        }
    }
}

/// A sender started for what is in data/outbox, unless one holds its lock.
/// True when one is there to send: false only where the start failed, which
/// data/logs/outbox.log says.
pub fn kick(env: &ActEnv) -> bool {
    let p = &env.paths;
    if fsx::lock_held(&p.outbox_lock()) {
        return true;
    }
    let r = &env.respawn;
    let script = join(&p.root, LOADER);
    let exe = read_loader_version(Path::new(&script)).and_then(|version| {
        let cfg = chatq_core::config::read_config(&p.config(), env.fl);
        sender_exe(p, &version, (env.now)(), &cfg, &*r.env)
    });
    if let Some(exe) = exe {
        let l = Launch {
            native: true,
            exe,
            args: vec![
                "outbox".into(),
                "--root".into(),
                p.root.clone(),
                "--culture".into(),
                (r.culture)().to_arg(),
            ],
            command: None,
            cwd: r.home(&p.root),
        };
        match (env.outbox.spawn)(&l, &mut |_| {}) {
            Ok(()) => return true,
            Err(e) => not_started(env, &e),
        }
    }
    let exe = if cfg!(windows) {
        let root = (r.env)("SystemRoot")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "C:\\Windows".into());
        join(&root, "System32\\WindowsPowerShell\\v1.0\\powershell.exe")
    } else {
        r.ps.clone()
    };
    let command = ps_outbox_command(&script, &p.logs, &*r.env);
    let l = Launch {
        native: false,
        exe,
        args: ps_outbox_args(&command),
        command: Some(command),
        cwd: r.home(&p.root),
    };
    match (env.outbox.spawn)(&l, &mut |_| {}) {
        Ok(()) => true,
        Err(e) => {
            not_started(env, &e);
            false
        }
    }
}

/// Write-ChatqOutboxLog: one line, whatever the error says.
fn not_started(env: &ActEnv, e: &str) {
    let why = e
        .split(['\r', '\n'])
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    let _ = add_log_line(
        &env.paths.log_dir(),
        "outbox.log",
        &format!("the sender could not be started: {}", why.join(" ")),
        (env.now)(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::launch::{Identity, add_verified, binary_path};
    use chatq_core::paths::Paths;
    use chatq_core::time::{Flavour, Zone};
    use std::sync::Mutex;

    fn env(name: &str) -> ActEnv {
        let d = crate::host::test_data().join("collect-outbox").join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data")).unwrap();
        ActEnv::new(
            Paths::new(d.to_str().unwrap()),
            Flavour::Desktop,
            Zone::Local,
        )
    }

    fn recording(env: &mut ActEnv, fail: bool) -> Arc<Mutex<Vec<Launch>>> {
        let seen: Arc<Mutex<Vec<Launch>>> = Arc::default();
        let s = seen.clone();
        env.outbox.spawn = Arc::new(move |l, _| {
            s.lock().unwrap().push(l.clone());
            if fail {
                Err("no such\r\nfile".into())
            } else {
                Ok(())
            }
        });
        seen
    }

    fn fixed_env(env: &mut ActEnv) {
        env.respawn.env = Arc::new(|n| match n {
            "SystemRoot" => Some("C:\\nv\\Windows".into()),
            "USERPROFILE" | "HOME" => Some("C:\\nv\\home".into()),
            "CODEX_HOME" => Some("C:\\nv\\codex".into()),
            _ => None,
        });
    }

    #[test]
    fn a_sender_is_windows_powershell_hidden_running_the_outbox() {
        let mut env = env("starts");
        let seen = recording(&mut env, false);
        fixed_env(&mut env);
        assert!(kick(&env));
        let seen = seen.lock().unwrap();
        let [l] = seen.as_slice() else {
            panic!("{seen:?}")
        };
        assert!(!l.native);
        let command = l.command.as_deref().unwrap();
        assert!(command.contains("$null = Send-ChatqOutbox"), "{command}");
        // the whole launch: the loader, the logs folder, this environment's
        // homes, and the home folder to start in
        let p = &env.paths;
        let want = ps_outbox_command(&join(&p.root, LOADER), &p.logs, &*env.respawn.env);
        assert_eq!(command, want);
        assert!(
            command.contains("$env:CODEX_HOME='C:\\nv\\codex'; "),
            "{command}"
        );
        assert_eq!(l.args, ps_outbox_args(&want));
        assert_eq!(l.cwd, env.respawn.home(&p.root));
        if cfg!(windows) {
            assert_eq!(
                l.exe,
                "C:\\nv\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"
            );
            assert_eq!(l.cwd, "C:\\nv\\home");
            assert!(l.args.iter().any(|a| a == "Hidden"));
        }
    }

    /// The loader's version and a chatqd of it that needs no preflight.
    fn with_chatqd(env: &ActEnv) -> String {
        let p = &env.paths;
        std::fs::write(join(&p.root, LOADER), "$script:ChatVersion = '9.9.9'\n").unwrap();
        let bin = binary_path(p, "9.9.9", None);
        std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
        std::fs::write(&bin, "not run").unwrap();
        // off Windows a file with no exec bit is not run
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let id = Identity::of(&bin).unwrap();
        add_verified(p, &id, "9.9.9", (env.now)()).unwrap();
        id.path
    }

    #[test]
    fn a_verified_chatqd_is_the_sender() {
        let mut env = env("native");
        let seen = recording(&mut env, false);
        fixed_env(&mut env);
        let exe = with_chatqd(&env);
        assert!(kick(&env));
        let seen = seen.lock().unwrap();
        let [l] = seen.as_slice() else {
            panic!("{seen:?}")
        };
        assert!(l.native && l.command.is_none(), "{l:?}");
        assert_eq!(l.exe, exe);
        let culture = (env.respawn.culture)().to_arg();
        assert_eq!(
            l.args,
            [
                "outbox",
                "--root",
                env.paths.root.as_str(),
                "--culture",
                culture.as_str()
            ]
        );
    }

    #[test]
    fn the_engine_set_to_ps_takes_the_powershell_sender() {
        let mut env = env("engine-ps");
        let seen = recording(&mut env, false);
        fixed_env(&mut env);
        with_chatqd(&env);
        std::fs::write(env.paths.config(), r#"{"watcher":"ps"}"#).unwrap();
        assert!(kick(&env));
        std::fs::write(env.paths.config(), "{}").unwrap();
        env.respawn.env = Arc::new(|n| (n == "CHATQ_ENGINE").then(|| "PS".to_string()));
        assert!(kick(&env));
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen.iter().all(|l| !l.native), "{seen:?}");
    }

    #[test]
    fn a_native_start_that_fails_takes_the_powershell_sender() {
        let mut env = env("native-fails");
        fixed_env(&mut env);
        with_chatqd(&env);
        let seen: Arc<Mutex<Vec<bool>>> = Arc::default();
        let s = seen.clone();
        env.outbox.spawn = Arc::new(move |l, _| {
            s.lock().unwrap().push(l.native);
            if l.native {
                Err("blocked".into())
            } else {
                Ok(())
            }
        });
        assert!(kick(&env));
        assert_eq!(*seen.lock().unwrap(), [true, false]);
        let log = std::fs::read_to_string(env.paths.log_dir().join("outbox.log")).unwrap();
        assert!(
            log.contains("  the sender could not be started: blocked"),
            "{log}"
        );
    }

    #[test]
    fn a_sender_holding_its_lock_is_left_to_it() {
        let mut env = env("held");
        let seen = recording(&mut env, false);
        std::fs::write(env.paths.outbox_lock(), "").unwrap();
        let held = fsx::try_lock(&env.paths.outbox_lock()).unwrap();
        assert!(kick(&env));
        assert!(seen.lock().unwrap().is_empty());
        drop(held);
        assert!(kick(&env));
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_start_that_fails_is_a_line_in_outbox_log() {
        let mut env = env("fails");
        recording(&mut env, true);
        assert!(!kick(&env));
        let log = std::fs::read_to_string(env.paths.log_dir().join("outbox.log")).unwrap();
        assert!(
            log.contains("  the sender could not be started: no such file"),
            "{log}"
        );
    }
}
