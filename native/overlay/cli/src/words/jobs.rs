//! `hand-over`, `job-stop` and `auto-continue`.

use super::{Args, FL, ZONE, test_spawn};
use chatq_core::autoscan::Out;
use chatq_core::json::{get, ieq, to_ps_string};
use chatq_core::{fsx, jobedit, jobs};
use chatq_overlay_collect::actions::{self, ActEnv};
use chatq_overlay_collect::respawn::{Respawn, installed_ps};
use serde_json::{Value, json};
use std::sync::Arc;

/// An [ActEnv] that starts a watcher as the panel's does.
fn act_env(a: &Args) -> ActEnv {
    let paths = a.paths();
    let mut act = ActEnv::new(paths.clone(), FL, ZONE);
    act.respawn = Respawn::real(installed_ps());
    if std::env::var_os(crate::req::TEST_ROOT).is_some_and(|v| !v.is_empty()) {
        act.respawn.spawn = Arc::new(move |l, _| {
            test_spawn(&paths, &l.exe, &l.args)
                .unwrap_or(Ok(()))
                .map_err(|e| e.to_string())
        });
    }
    act
}

/// The wait for its tab cleared and the watcher poked (the extension's
/// ask). A job no longer waiting for its tab is left alone.
pub(super) fn hand_over(a: &Args) -> Result<Value, String> {
    let paths = a.paths();
    let done = jobs::update_job(&paths, a.get("job"), FL, |j| {
        let why = to_ps_string(get(Some(j), "deferWhy"));
        let waits = ieq(&to_ps_string(get(Some(j), "state")), "queued")
            && (ieq(&why, "in-use") || ieq(&why, "turn"));
        if waits {
            jobs::set_prop(j, "deferUntil", Value::Null);
        }
        waits
    })
    .map_err(|e| e.to_string())?;
    if !matches!(done, jobs::Updated::Saved(_)) {
        return Ok(json!({ "word": "not waiting" }));
    }
    chatq_overlay_collect::jobrow::request_watcher(&act_env(a), "poke")?;
    Ok(json!({ "word": "now" }))
}

/// A run stopped: the cancel file for the watcher, which alone ends a run's
/// process (the one its record names); where no watcher lives, the job is
/// marked failed. Nothing is killed here.
pub(super) fn stop(a: &Args) -> Result<Value, String> {
    let paths = a.paths();
    let jobs = jobs::get_jobs(&paths.queue_dir(), FL, ZONE);
    let Some(job) = jobs::find_exact(&jobs, a.get("job")) else {
        return Ok(json!({ "said": "no such job" }));
    };
    let alive = fsx::lock_held(&paths.lock());
    let said = match jobedit::stop_run(&paths, job, (FL, ZONE, chrono::Utc::now()), alive)
        .map_err(|e| e.to_string())?
    {
        jobedit::Stopped::NotRunning => "not running",
        jobedit::Stopped::Cancelling => "cancelling",
        jobedit::Stopped::Failed | jobedit::Stopped::Step => "failed",
    };
    Ok(json!({ "said": said }))
}

/// `chatq -AutoContinue on|ask|off`: config.json's autoContinue
/// (the switch set) and a running overlay told to read it.
pub(super) fn auto_continue(a: &Args) -> Result<Value, String> {
    let value = a.value.to_lowercase();
    if !["on", "ask", "off"].contains(&value.as_str()) {
        return Err("on, ask or off".into());
    }
    let act = act_env(a);
    let mut quiet = |_: String| {};
    let mut always = |_: String| {};
    let mut out = Out {
        always: &mut always,
        quiet: &mut quiet,
    };
    // closing: the balloon notice is the panel's, not this caller's
    if !actions::auto_verb(&act, &format!("auto-{value}"), true, &mut out)?.done {
        return Err("could not save it".into());
    }
    super::overlay::tell(&a.paths(), "reload");
    Ok(json!({ "result": value }))
}
