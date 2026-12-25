//! A row's auto-continue chip, answered by the host itself: the `auto-chip`
//! op of [Invoke-ChatOverlayActStep](src/overlay-host.ps1), which acts the
//! chip through [Invoke-ChatOverlayAutoChip](src/auto-continue.ps1). Vector:
//! native/vectors/overlay-autochip.json.
//!
//! Don't continue takes the continue auto-continue queued away
//! ([Find-ChatqJob](src/queue.ps1) `-Exact`, [Get-ChatqAutoJobs],
//! [Remove-ChatqJob](src/commands.ps1) as [chatq_core::jobstore::remove_job]),
//! its marker kept so the cut-off is not queued again; continue queues one as
//! the console's does ([crate::jobrow::continue_chats]). Either is said in a
//! balloon, the row's title cut by [Format-ChatqAutoTitle]. The host clears
//! the queue's signature as the step ends ([crate::host::act::Follow::Chip]).
//!
//! What differs from the step, on purpose:
//! - the claude home is the caller's [Env];
//! - the step's `auto chip: <msg>` line, for a throw out of the whole answer,
//!   has no Rust twin: nothing in it throws - the queue is read as PowerShell
//!   reads it (a folder that cannot be listed has no jobs), and a job
//!   refused is a refusal said, not an error.

use crate::actions::{ActEnv, Out, balloon};
use crate::host::act::Acted;
use crate::jobrow::continue_chats;
use crate::lookstep::{Watcher, auto_title, sid8};
use crate::types::{CutOff, Env};
use crate::words::text;
use chatq_core::jobs::{find_exact, get_jobs};
use chatq_core::jobstore::{Removed, remove_job};
use chatq_core::json::{get, ieq, truthy};
use chatq_core::paths::join;
use serde_json::Value;
use std::path::PathBuf;

/// `Get-ChatField $x $name`, as `[string]`.
fn field(v: Option<&Value>, name: &str) -> String {
    text(get(v, name))
}

/// [Get-ChatqAutoWhen](src/auto-continue.ps1): what a continue removed is
/// not sent for, from its marker (`<sessionId>_<cutUuid>.json` in data/auto):
/// `for this 529`, else `after this reset`. Public for the Slint console's
/// Don't continue, which removes the job itself (D18) and says the same.
pub fn auto_when(act: &ActEnv, job: &Value) -> &'static str {
    let dir = PathBuf::from(join(&act.paths.data, "auto"));
    chatq_core::autoscan::scan::auto_when(&dir, job, act.fl)
}

/// [Get-ChatqAutoJobs](src/auto-continue.ps1) `-SessionId`: the continues
/// auto-continue queued that have not run yet, the chat's own (any chat's
/// where `sid` is empty), in the queue's order.
pub fn auto_jobs<'a>(jobs: &'a [Value], sid: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    let sid = sid.to_string();
    jobs.iter().filter(move |j| {
        truthy(Some(j))
            && ieq(&field(Some(j), "state"), "queued")
            && truthy(get(Some(j), "auto"))
            && (sid.is_empty() || ieq(&field(Some(j), "sessionId"), &sid))
    })
}

/// [auto_jobs], its first.
pub fn first_auto_job<'a>(jobs: &'a [Value], sid: &str) -> Option<&'a Value> {
    auto_jobs(jobs, sid).next()
}

/// Don't continue: what is said of the job taken away, or not.
fn dont(act: &ActEnv, row: &Value, sid: &str, title: &str) -> String {
    let a = get(Some(row), "auto");
    let id = if truthy(a) {
        field(a, "jobId")
    } else {
        String::new()
    };
    let jobs = get_jobs(&act.paths.queue_dir(), act.fl, act.zone);
    let found = if id.is_empty() {
        None
    } else {
        find_exact(&jobs, &id)
    };
    let Some(j) = found.or_else(|| first_auto_job(&jobs, sid)) else {
        return "That continue is gone already.".into();
    };
    let when = auto_when(act, j);
    let by = remove_job(&act.paths, j, "chip", act.fl, act.zone, (act.now)());
    if by == Removed::Ok {
        return format!("{title} will not be continued {when}.");
    }
    // looked at again: a job that began to run meanwhile is not one to be
    // told "its file is in use" of
    let now = get_jobs(&act.paths.queue_dir(), act.fl, act.zone);
    let running = find_exact(&now, &field(Some(j), "id"))
        .is_some_and(|n| ieq(&field(Some(n), "state"), "running"));
    let seq = field(Some(j), "seq");
    if running {
        format!("#{seq} is running - it cannot be taken back now.")
    } else {
        format!("#{seq} could not be removed - its file is in use; try again.")
    }
}

/// Continue: what is said of the one job queued, or of why none was.
fn cont(act: &ActEnv, env: &Env, row: &Value, title: &str, watcher: Watcher) -> String {
    let item = CutOff {
        id: field(Some(row), "sessionId"),
        title: field(Some(row), "title"),
        path: field(Some(row), "path"),
        cwd: field(Some(row), "cwd"),
        ..CutOff::default()
    };
    let res = continue_chats(act, env, &[item]);
    if let Some(q) = res.queued.first() {
        let _ = watcher("poke");
        format!("Queued #{}, a continue for {title}", field(Some(q), "seq"))
    } else if !res.had.is_empty() {
        format!("{title} already has a job queued or running - nothing more queued.")
    } else if let Some(f) = res.fails.first()
        && f.to_lowercase().ends_with(": not found")
    {
        format!("{title} could not be read - nothing queued.")
    } else {
        // `(@($res.Fails)[0] -split ': ', 2)[-1]`
        let f = res.fails.first().map_or("", String::as_str);
        let why = f.split_once(": ").map_or(f, |(_, r)| r);
        format!("Nothing queued: {why}")
    }
}

/// The chip's step: `args` are `{verb, row, claudeHome}` as
/// [crate::host::act::job] sends them, `verb` `auto-chip <key> dont|continue`.
/// A row the panel has no more is said so, quietly, and not done. Otherwise
/// done (the chip's answer acted on), `say` its one balloon, `request` null.
/// `watcher` is asked for a poke once a continue is queued, its failure let
/// be.
pub fn chip(act: &ActEnv, env: &Env, args: &Value, watcher: Watcher, log: &mut Out) -> Acted {
    let verb = text(args.get("verb"));
    let act_word = verb.split(' ').nth(2).unwrap_or_default();
    let Some(row) = args.get("row").filter(|r| truthy(Some(r))) else {
        (log.quiet)(format!(
            "auto-chip: {act_word}, for a row the panel has no more"
        ));
        return Acted::default();
    };
    let sid = field(Some(row), "sessionId");
    let title = auto_title(&field(Some(row), "title"));
    // `$Act -eq 'dont'`: any case
    let said = match act_word.to_lowercase().as_str() {
        "dont" => {
            let s = dont(act, row, &sid, &title);
            (log.always)(format!(
                "auto-continue: don't continue {} from the chip",
                sid8(&sid)
            ));
            Some(s)
        }
        "continue" => {
            let s = cont(act, env, row, &title, watcher);
            (log.always)(format!(
                "auto-continue: continue {} from the chip",
                sid8(&sid)
            ));
            Some(s)
        }
        _ => None,
    };
    Acted {
        done: true,
        say: said.map(|s| balloon(&s, 6000)).into_iter().collect(),
        request: Value::Null,
    }
}
