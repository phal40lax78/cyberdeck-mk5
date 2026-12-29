//! `shell-start`: what a shell does as it opens, once
//! [Test-ChatShellDuty](src/shell.ps1) finds something to do, as
//! [Start-ChatShellDuties] did it in the shell: the watcher for what waits
//! and for a phone's replies, the standing listen, the overlay. The shell
//! does not wait for it, so it says nothing; what fails is in the logs. A
//! fuse blown is said to the phone, once.

use super::overlay;
use super::{Args, FL, ZONE, args, test_spawn};
use chatq_core::config::read_config;
use chatq_core::json::{get, ieq, to_ps_string};
use chatq_core::launch::{fuse_blown, read_loader_version};
use chatq_core::paths::Paths;
use chatq_core::{fsx, gates, jobs, repeat};
use chatq_overlay_collect::actions::{self, ActEnv};
use chatq_overlay_collect::respawn::{self, Respawn};
use serde_json::Value;
use std::time::Duration;

pub(super) fn start(a: &Args) -> Result<Value, String> {
    let p = a.paths();
    let _ = std::fs::create_dir_all(p.native_file(""));
    // one shell's duties at a time: the others that open with it leave them
    // to it, and it holds the lock until the watcher it started holds its own
    let Ok(_held) = fsx::try_lock(&p.native_file("shell-start.lock")) else {
        return Ok(Value::Null);
    };
    let ps = a.get("ps");
    let now = chrono::Utc::now();
    let all = jobs::get_jobs(&p.queue_dir(), FL, ZONE);
    // none queued, but a chatqd that died owes a series its next copy
    if all.iter().any(|j| jobs::state_in(j, &["queued"])) || !repeat::owed(&p, FL).is_empty() {
        watcher(&p, ps);
    }
    let cfg = read_config(&p.config(), FL);
    if let Value::Object(cfg) = &cfg {
        let env = ActEnv::new(p.clone(), FL, ZONE);
        actions::reply_standing(&env, cfg);
    }
    // listening all the time, or for a reply to an alert still out there
    if gates::reply_open(&cfg, &p.replies(), now, FL) {
        watcher(&p, ps);
    }
    // -AutoStart vscode: a VS Code window's start alone
    let o = get(Some(&cfg), "overlay");
    if !ieq(&to_ps_string(get(o, "autoStart")), "vscode") {
        let _ = overlay::auto(&args(&a.root, ""));
    }
    Ok(Value::Null)
}

/// chatqd started where none holds the lock; where its fuse is blown, or
/// this start blew it, the phone is told instead.
fn watcher(p: &Paths, ps: &str) {
    if fsx::lock_held(&p.lock()) {
        return;
    }
    let version = read_loader_version(&p.loader()).unwrap_or_else(|| crate::VERSION.to_string());
    let blown = || fuse_blown(p, &version, chrono::Utc::now());
    if !blown() && launch(p, ps) {
        // an empty queue ends it at once, so not seeing it is no failure
        for _ in 0..40 {
            if std::env::var_os(crate::req::TEST_ROOT).is_some() || fsx::lock_held(&p.lock()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        return;
    }
    if blown() {
        chatqd::fuse_alert(&p.root, &version);
    }
}

fn launch(p: &Paths, ps: &str) -> bool {
    if let Some(r) = test_spawn(p, "watcher", &[]) {
        return r.is_ok();
    }
    let ps = if ps.is_empty() {
        respawn::installed_ps()
    } else {
        ps.to_string()
    };
    let mut env = ActEnv::new(p.clone(), FL, ZONE);
    env.respawn = Respawn::real(ps);
    // the shell's handles are not for the watcher to hold open
    #[cfg(windows)]
    crate::cmd::keep_handles();
    respawn::start_process(&env)
}
