//! The outbox's sender started by the host (`chatqd outbox`), from the
//! verified chatqd the watcher runs from ([sender_exe]), and nothing else:
//! where it cannot be started, outbox.log says why and what is in data/outbox
//! stays there. None while one runs already - its lock held means it looks at
//! the folder again before it leaves.

use crate::actions::ActEnv;
use crate::respawn::{Launch, SpawnFn};
use chatq_core::fsx;
use chatq_core::launch::{read_loader_version, sender_exe};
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
        // the engine words that once picked a PowerShell sender are read as
        // absent
        let vars = |n: &str| (n != "CHATQ_ENGINE").then(|| (r.env)(n)).flatten();
        sender_exe(p, &version, (env.now)(), &serde_json::Value::Null, &vars)
    });
    let Some(exe) = exe else {
        not_started(env, "no chatqd of this version can be used");
        return false;
    };
    let l = Launch {
        exe,
        args: vec![
            "outbox".into(),
            "--root".into(),
            p.root.clone(),
            "--culture".into(),
            (r.culture)().to_arg(),
        ],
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

/// outbox.log: one line, whatever the error says.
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

/// A loader that says 9.9.9 under `p`'s root and a chatqd of it that needs
/// no preflight, for a test: the binary's path.
#[cfg(test)]
pub(crate) fn with_chatqd(p: &chatq_core::paths::Paths, now: chatq_core::time::Instant) -> String {
    use chatq_core::launch::{Identity, add_verified, binary_path};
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
    add_verified(p, &id, "9.9.9", now).unwrap();
    id.path
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::paths::Paths;
    use chatq_core::time::{Flavour, Zone};
    use std::path::PathBuf;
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

    /// No chatqd to use: nothing is started, outbox.log says so, and the
    /// item stays where it is.
    #[test]
    fn with_no_chatqd_nothing_is_started_and_the_item_stays() {
        let mut env = env("no-chatqd");
        let seen = recording(&mut env, false);
        fixed_env(&mut env);
        std::fs::write(
            join(&env.paths.root, LOADER),
            "$script:ChatVersion = '9.9.9'\n",
        )
        .unwrap();
        let item = PathBuf::from(&env.paths.data).join("outbox");
        std::fs::create_dir_all(&item).unwrap();
        std::fs::write(item.join("1.json"), "{}").unwrap();
        assert!(!kick(&env));
        assert!(seen.lock().unwrap().is_empty());
        assert!(item.join("1.json").exists());
        let log = std::fs::read_to_string(env.paths.log_dir().join("outbox.log")).unwrap();
        assert!(
            log.contains(
                "  the sender could not be started: no chatqd of this version can be used"
            ),
            "{log}"
        );
    }

    #[test]
    fn a_verified_chatqd_is_the_sender() {
        let mut env = env("native");
        let seen = recording(&mut env, false);
        fixed_env(&mut env);
        let exe = with_chatqd(&env.paths, (env.now)());
        assert!(kick(&env));
        let seen = seen.lock().unwrap();
        let [l] = seen.as_slice() else {
            panic!("{seen:?}")
        };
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
    fn the_engine_set_to_ps_is_read_as_absent() {
        let mut env = env("engine-ps");
        let seen = recording(&mut env, false);
        fixed_env(&mut env);
        let exe = with_chatqd(&env.paths, (env.now)());
        std::fs::write(env.paths.config(), r#"{"watcher":"ps"}"#).unwrap();
        assert!(kick(&env));
        std::fs::write(env.paths.config(), "{}").unwrap();
        env.respawn.env = Arc::new(|n| (n == "CHATQ_ENGINE").then(|| "PS".to_string()));
        assert!(kick(&env));
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert!(seen.iter().all(|l| l.exe == exe), "{seen:?}");
    }

    #[test]
    fn a_chatqd_that_will_not_start_is_a_line_and_no_other_sender() {
        let mut env = env("native-fails");
        fixed_env(&mut env);
        with_chatqd(&env.paths, (env.now)());
        let seen = recording(&mut env, true);
        assert!(!kick(&env));
        assert_eq!(seen.lock().unwrap().len(), 1);
        let log = std::fs::read_to_string(env.paths.log_dir().join("outbox.log")).unwrap();
        assert!(
            log.contains("  the sender could not be started: no such file"),
            "{log}"
        );
    }

    #[test]
    fn a_sender_holding_its_lock_is_left_to_it() {
        let mut env = env("held");
        let seen = recording(&mut env, false);
        with_chatqd(&env.paths, (env.now)());
        std::fs::write(env.paths.outbox_lock(), "").unwrap();
        let held = fsx::try_lock(&env.paths.outbox_lock()).unwrap();
        assert!(kick(&env));
        assert!(seen.lock().unwrap().is_empty());
        drop(held);
        assert!(kick(&env));
        assert_eq!(seen.lock().unwrap().len(), 1);
    }
}
