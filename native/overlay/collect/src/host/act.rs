//! The verbs the Rust host acts on itself, each run as an overlay step
//! (SPEC 3.10 "Acting verbs"): src/overlay-step.ps1's acting ops, which
//! carry a verb out with the PowerShell host's own code
//! ([Invoke-ChatOverlayActStep](src/overlay-host.ps1)) and answer `{done,
//! say, request}`. One lane, one step at a time: the act lane, its
//! jobs in the order they came but a `delete` or an `archive` ahead of all
//! but those before it (`delete`, `archive`, `reload-answer`, `config`,
//! `crash-on|off`, `auto-*`, `auto-chip`, the answered jobs, the live
//! alerts, the phone extras, and the host's own: the start's, the cut-off
//! look, the reset ask's answer and its phone alert). The panel's `card`
//! is no step: the host answers it itself, on a thread of its own
//! ([crate::card::worker]). So is a `delete` or an `archive`, a native job
//! ([Run::Native], [crate::remove]) in the same lane and order: no
//! PowerShell to start, so it runs with none, and through a stall; a chat a
//! queued prompt holds is sent to the step ([Lanes::pump]). A native job's
//! error or panic is an answer that failed, and it too has [STEP_MAX]. What
//! a step said is said again here as the host's own events
//! ([apply]), and what it did is followed up in the pass's state as the
//! PowerShell host's verb follows it up in `$ctx`: config.json read again
//! ([super::read_config]), the unread dot and the recent list after a
//! delete or an archive, the answered ask, the switch's reload ([super::verbs::Batch::switch_set]). A step that
//! fails, runs past [STEP_MAX] or answers what is no answer is logged once
//! in PowerShell's words for that verb's failure, and nothing is followed
//! up - nothing waits on it. A lane whose steps are killed
//! [STALL_AT](crate::ostep::STALL_AT) in a row is stalled - PowerShell is
//! not starting: the act lane's turn is said once as a balloon; while
//! stalled, a job that waited is dropped, logged, not run its 30 s, and a
//! new one still has its one try, so a step that ends on its own again is
//! seen and ends the stall.

use super::events::{Balloon, Events};
use super::says::find_row;
use super::verbs::fold;
use crate::ostep::{Done, STEP_MAX, StepChild, Stepper};
use crate::paths::OverlayPaths;
use crate::types::{Ctx, Env};
use crate::words::text;
use chatq_core::fsx;
use chatq_core::json::{get, truthy};
use chatq_core::step::{self, Answer};
use chatq_core::time::Flavour;
use serde_json::{Map, Value, json};
use std::collections::VecDeque;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// What an acting step answered: its `result`'s `done`, whether the verb
/// was carried out (for its follow-up), and `say`, the events its host
/// state was given, each `{kind, ...}` as Add-ChatOverlayEvent made it, its
/// `id` and `at` left out. `request`, for the host to act on: null but for
/// `live-alert`'s `{outcome}`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Acted {
    pub done: bool,
    pub say: Vec<Map<String, Value>>,
    pub request: Value,
}

/// An acting step's good answer: `result` an object with a bool `done`, a
/// `say` list and a `request` key.
pub fn acted_of(m: &Map<String, Value>) -> Option<Acted> {
    let r = m.get("result")?.as_object()?;
    let done = r.get("done")?.as_bool()?;
    let say = r.get("say")?.as_array()?;
    let request = r.get("request")?.clone();
    Some(Acted {
        done,
        say: say.iter().filter_map(|e| e.as_object().cloned()).collect(),
        request,
    })
}

/// What a job's verb is followed up with, once its step says it was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Follow {
    /// the chat's sid, for a delete or an archive: its unread dot gone, the
    /// recent list due again ([Remove-ChatOverlayRow](src/overlay-host.ps1))
    Delete(String),
    /// `<pid>:<id>`, the ask answered (`$H.Ctx.ReloadAnswered`)
    Reload(String),
    /// config.json read again
    Config,
    /// the switch set: config.json read again with the next pass
    Auto,
    /// config.json read again ([Set-ChatOverlayCrashVerb](src/overlay-host.ps1))
    Crash,
    /// the switch's notice, left for later: nothing
    Notice,
    /// the ids of the jobs the pass found answered in the chat
    /// ([Close-ChatqAnsweredJobs](src/overlay-data.ps1)): the queue read
    /// again where the step did not answer, so the next pass finds them
    /// again
    Answered(Vec<String>),
    /// the chip's answer acted on: the queue read again, as
    /// [Invoke-ChatOverlayAutoChip](src/auto-continue.ps1) clears JobsSig
    Chip,
    /// a live alert's chat and event: its time taken back where the step
    /// did not send it ([crate::alerts::unsend]), offered again where it
    /// gave no answer ([crate::alerts::retry])
    Alert(String, String),
    /// the phone extras, with the usage heads-ups' keys the step weighs:
    /// marked weighed by the loop once it answers
    /// ([super::extras::Extras::weighed])
    Extras(Vec<String>),
    /// the look's writes to the job store ([crate::lookqueue]): the crash
    /// continue and auto-continue's scan, run by the host
    /// ([crate::lookstep]) or, where [needs_step] says, in PowerShell; the
    /// look again once it ends
    LookQueue,
    /// the reset ask answered: followed up by the loop
    AskAnswer,
    /// the reset ask's phone alert, for these keys
    AskPhone(Vec<String>),
    /// the watcher the console's answer asked for, followed
    AskWatch,
    /// the host's start: the reply standing and its watcher
    Startup,
}

/// What a job runs as: a PowerShell step, or the host's own code on a
/// thread of its own ([NativeRunner]) - no PowerShell, so none of a step's
/// start time and none of its stall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    Step,
    Native(NativeOp),
}

/// The ops the act lane runs natively; the job's `op` and `args` stay the
/// step's, so a job that has to fall back to the step is the same job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NativeOp {
    /// a `delete` or an `archive` ([crate::remove])
    Remove,
    /// the panel's `config` ([crate::actions::config])
    Config,
    /// `crash-on` or `crash-off` ([crate::actions::crash])
    Crash,
    /// a `reload-answer` ([crate::actions::reload_answer])
    Reload,
    /// `auto-on`, `auto-ask` or `auto-off` ([crate::actions::auto_verb])
    Auto,
    /// `auto-notice` ([crate::actions::auto_notice])
    Notice,
    /// `answered-jobs` ([crate::actions::answered])
    Answered,
    /// `ask-answer` leave ([crate::actions::ask_leave])
    AskAnswer,
    /// `ask-answer` continue, the panel's or the timer's
    /// ([crate::lookstep::ask_go])
    AskGo,
    /// `ask-watch` ([crate::actions::ask_watch])
    AskWatch,
    /// `startup` ([crate::actions::startup])
    Startup,
    /// `ask-phone` ([crate::phonesteps::ask_phone])
    AskPhone,
    /// `live-alert` ([crate::phonesteps::live_alert])
    LiveAlert,
    /// `look-queue` ([crate::lookstep::look_queue])
    LookQueue,
    /// `auto-chip` ([crate::autochip::chip])
    Chip,
    /// the console's `continue` ([crate::lookstep::ask_continue])
    Continue,
    /// `phone-extras` ([crate::phonesteps::extras])
    Extras,
}

/// One verb for a step: its op, what the step is given and its follow-up.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub op: String,
    pub args: Value,
    pub run: Run,
    pub follow: Follow,
}

impl Job {
    /// The PowerShell host's log word for this verb's failure: the panel
    /// verb's catch (`panel <word>`), Invoke-ChatOverlayAutoVerbs's and
    /// Set-ChatOverlayCrashVerb's.
    pub fn prefix(&self) -> String {
        match self.follow {
            Follow::Auto => "auto-continue".into(),
            Follow::Crash => "settings".into(),
            Follow::Notice => "auto-continue notice".into(),
            Follow::Answered(_) => "answered jobs".into(),
            Follow::Alert(..) | Follow::Extras(_) | Follow::AskPhone(_) => "phone".into(),
            Follow::LookQueue => "cut off".into(),
            Follow::AskAnswer | Follow::AskWatch => "reset ask".into(),
            Follow::Startup => "startup".into(),
            _ => format!("panel {}", self.op),
        }
    }
}

/// The job one of this pass's verbs is, as -OnCycle takes it: `crash-on`
/// and `crash-off` in any case; a click with its words (`^(delete|archive|
/// reload-answer|config|auto-chip) `, any case) that the panel verb acts
/// on - its first word as written
/// ([Invoke-ChatOverlayPanelVerb](src/overlay-host.ps1)'s case-blind
/// switch), which no other case reaches. `archive` is the Rust host's
/// alone: -OnCycle's regex has none. `snap` is this pass's
/// snapshot, where the row is looked for; None for any other verb.
pub fn job(v: &str, snap: Option<&Value>, ctx: &Ctx, env: &Env) -> Option<Job> {
    let l = fold(v);
    // the step compares with config.json as it stands, not with this
    // pass's config: a crash verb queued behind another sees its write, as
    // -OnCycle's second verb sees $ctx.Config the first set
    if l == "crash-on" || l == "crash-off" {
        return Some(Job {
            op: l,
            args: json!({ "verb": v }),
            run: Run::Native(NativeOp::Crash),
            follow: Follow::Crash,
        });
    }
    let w: Vec<&str> = v.split(' ').collect();
    if w.len() < 2 {
        return None;
    }
    let key = w[1];
    let home = env.claude_home.to_string_lossy().into_owned();
    let (args, follow, run) = match w[0] {
        // the host's own code ([crate::remove]), the step where a queued
        // prompt holds the chat ([Lanes::pump])
        "delete" | "archive" => {
            let row = find_row(snap, key);
            let sid = text(get(row, "sessionId"));
            let args = json!({ "verb": v, "row": row, "claudeHome": home });
            (args, Follow::Delete(sid), Run::Native(NativeOp::Remove))
        }
        "reload-answer" => {
            let asks: Vec<Value> = ctx
                .reloads
                .reloads
                .iter()
                .map(|a| json!({ "pid": a.pid, "id": a.id, "window": a.window }))
                .collect();
            (
                json!({ "verb": v, "reloads": asks }),
                Follow::Reload(key.to_string()),
                Run::Native(NativeOp::Reload),
            )
        }
        "config" => (
            json!({ "verb": v }),
            Follow::Config,
            Run::Native(NativeOp::Config),
        ),
        // this pass's snapshot alone: the PowerShell host looks in the last
        // one's too, for a row gone meanwhile. The host's own code
        // ([crate::autochip]), the step where [needs_step] says
        "auto-chip" => {
            let row = find_row(snap, key);
            (
                json!({ "verb": v, "row": row, "claudeHome": home }),
                Follow::Chip,
                Run::Native(NativeOp::Chip),
            )
        }
        _ => return None,
    };
    Some(Job {
        op: w[0].to_string(),
        args,
        run,
        follow,
    })
}

/// The switch's job: `a` the last `auto-*` past its `auto-`, as written
/// ([super::verbs::Batch::auto]); `closing`, a close by hand on its way,
/// which leaves the notice for later ([After::notice], [notice_job]).
pub fn auto_job(a: &str, closing: bool) -> Job {
    let verb = format!("auto-{a}");
    Job {
        op: fold(&verb),
        args: json!({ "verb": verb, "closing": closing }),
        run: Run::Native(NativeOp::Auto),
        follow: Follow::Auto,
    }
}

/// The notice a switch set on while closing left for later, said once no
/// close is on its way, as -OnCycle says it from the `$ctx.AutoSet` it kept
/// ([Show-ChatOverlayAutoNotice](src/auto-continue.ps1)).
pub fn notice_job() -> Job {
    Job {
        op: "auto-notice".into(),
        args: json!({ "verb": "auto-notice" }),
        run: Run::Native(NativeOp::Notice),
        follow: Follow::Notice,
    }
}

/// The jobs a pass found answered in the chat, closed as
/// [Close-ChatqAnsweredJobs](src/overlay-data.ps1) closes them: skipped,
/// each logged by the step.
pub fn answered_job(ids: Vec<String>) -> Job {
    Job {
        op: "answered-jobs".into(),
        args: json!({ "ids": ids }),
        run: Run::Native(NativeOp::Answered),
        follow: Follow::Answered(ids),
    }
}

/// A live alert the pass found due ([crate::alerts::update]), for the
/// `live-alert` job: its chat's entries, its text as the pass read it
/// (`$Ctx.Text`) and its auto-continue state as the last look found it
/// (`$Ctx.AutoStates`, `{state, at, tag}`, [crate::types::AutoState]).
pub fn alert_job(c: &crate::alerts::Candidate, ctx: &Ctx, auto: Option<&Value>, env: &Env) -> Job {
    let tx = ctx.text.text.get(&c.sid).map(|t| {
        json!({
            "path": t.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "customTitle": t.custom_title, "sidecar": t.sidecar,
            "aiTitle": t.ai_title, "first": t.first,
        })
    });
    Job {
        op: "live-alert".into(),
        args: json!({
            "sessionId": c.sid, "event": c.event, "jobId": c.job_id,
            "entries": c.entries, "text": tx, "auto": auto,
            "claudeHome": env.claude_home.to_string_lossy(),
        }),
        run: Run::Native(NativeOp::LiveAlert),
        follow: Follow::Alert(c.sid.clone(), c.event.to_string()),
    }
}

/// The phone extras ([super::extras]): the snapshot's usage, and the
/// heads-ups' keys it weighs.
pub fn extras_job(usage: Value, keys: Vec<String>, env: &Env) -> Job {
    Job {
        op: "phone-extras".into(),
        args: json!({ "usage": usage, "claudeHome": env.claude_home.to_string_lossy() }),
        run: Run::Native(NativeOp::Extras),
        follow: Follow::Extras(keys),
    }
}

/// The look's writes to the job store ([crate::lookqueue]), for the
/// `look-queue` op: `args` its candidates ([crate::lookqueue::Candidates::args]),
/// the process table (it finds the live chats as the look did) and the home.
/// The host's own ([crate::lookstep::look_queue]); the step's where
/// [needs_step] says, with these same args. Everything else, the jobs, the
/// markers and the auto-continue states (for the first continue's balloon),
/// it reads again from disk.
pub fn look_queue_job(args: Value) -> Job {
    Job {
        op: "look-queue".into(),
        args,
        run: Run::Native(NativeOp::LookQueue),
        follow: Follow::LookQueue,
    }
}

/// Your answer to the reset ask, `go` continue else leave, on `keys`;
/// `source` the log's word for who gave it (`mac`, `timer`); `ask` the ask
/// as the pass has it ([crate::ask::Ask::to_step_json], null with none).
/// The host's own either way ([crate::actions::ask_leave],
/// [crate::lookstep::ask_go]); a continue is the `ask-answer` step where
/// [needs_step] says.
pub fn ask_job(go: bool, keys: &[String], source: &str, ask: &Value, env: &Env) -> Job {
    Job {
        op: "ask-answer".into(),
        args: json!({
            "answer": if go { "continue" } else { "leave" }, "keys": keys, "source": source,
            "ask": ask, "claudeHome": env.claude_home.to_string_lossy(),
        }),
        run: Run::Native(if go {
            NativeOp::AskGo
        } else {
            NativeOp::AskAnswer
        }),
        follow: Follow::AskAnswer,
    }
}

/// The console's Continue on `items` (ask::step_row's rows), `keys` the ones
/// of them the reset ask holds, as its keys, `ask` the ask as for [ask_job]
/// and `restart` whether every one is a chat a window's restart cut off (the
/// words it is said in), `missing` how many keys the console named that the
/// pass no longer has. Done as the WPF console's `Invoke-ChatConsoleContinue`
/// did, by the host ([crate::lookstep::ask_continue]); an `ask-answer` step
/// for where [needs_step] says, which continues the ask's own chats among
/// `keys` - there is no step for chats outside the ask (D28).
pub fn continue_job(
    items: Vec<Value>,
    keys: &[String],
    ask: &Value,
    (restart, missing): (bool, usize),
    env: &Env,
) -> Job {
    Job {
        op: "ask-answer".into(),
        args: json!({
            "answer": "continue", "keys": keys, "source": "console", "ask": ask,
            "claudeHome": env.claude_home.to_string_lossy(),
            "items": items, "restart": restart, "missing": missing,
        }),
        run: Run::Native(NativeOp::Continue),
        follow: Follow::AskAnswer,
    }
}

/// The reset ask's phone alert for `keys`; `ask` as for [ask_job].
pub fn phone_job(keys: Vec<String>, ask: &Value, env: &Env) -> Job {
    Job {
        op: "ask-phone".into(),
        args: json!({
            "keys": keys, "phone": true, "ask": ask,
            "claudeHome": env.claude_home.to_string_lossy(),
        }),
        run: Run::Native(NativeOp::AskPhone),
        follow: Follow::AskPhone(keys),
    }
}

/// The watcher the console's answer asked for (`$H.AskRequest`), followed
/// as [Update-ChatOverlayAsk](src/overlay-host.ps1) follows it: within the
/// step, its failure said in a balloon.
pub fn watch_job(alive: bool, spawned: bool) -> Job {
    Job {
        op: "ask-watch".into(),
        args: json!({ "alive": alive, "spawned": spawned }),
        run: Run::Native(NativeOp::AskWatch),
        follow: Follow::AskWatch,
    }
}

/// The host's start, as the PowerShell host's: the reply standing, the
/// watcher asked for when it stands, and the switch's notice.
pub fn startup_job(env: &Env) -> Job {
    Job {
        op: "startup".into(),
        args: json!({ "claudeHome": env.claude_home.to_string_lossy() }),
        run: Run::Native(NativeOp::Startup),
        follow: Follow::Startup,
    }
}

/// How long jobs a step did not close wait before they are looked at
/// again. Close-ChatqAnsweredJobs, in the PowerShell host's own process,
/// tries again each pass; a step each pass would start a PowerShell each
/// second while it fails, so here it is a minute, as long as a transcript
/// waits to be read again.
pub const ANSWERED_AGAIN_S: i64 = 60;

/// Answered ids given to a step: on their way, out of the board until it
/// ends ([crate::queue::QueueCache::closing]).
pub fn answered_sent(ctx: &mut Ctx, ids: &[String]) {
    for id in ids {
        ctx.queue.closing.insert(id.clone(), None);
    }
}

/// Answered ids whose step ended: closed, forgotten; not closed (it
/// failed, was killed, dropped or never started), listed again and looked
/// at again [ANSWERED_AGAIN_S] on. The queue is read again either way, so
/// what the step wrote, or did not, is what the board shows.
pub fn answered_back(ctx: &mut Ctx, ids: &[String], closed: bool, wall: chrono::NaiveDateTime) {
    for id in ids {
        if closed {
            ctx.queue.closing.remove(id);
        } else {
            let again = wall + chrono::Duration::seconds(ANSWERED_AGAIN_S);
            ctx.queue.closing.insert(id.clone(), Some(again));
        }
    }
    ctx.queue.sig = None;
}

/// A job that gave no good answer - its step failed, was killed, a
/// stalled lane dropped it or it never started ([Lanes::lost]): answered
/// ids listed again ([answered_back]), a live alert offered again
/// ([crate::alerts::retry]). The phone extras need nothing: their keys are
/// weighed only on an answer.
pub fn not_answered(ctx: &mut Ctx, f: &Follow) {
    match f {
        Follow::Answered(ids) => answered_back(ctx, ids, false, chrono::Local::now().naive_local()),
        Follow::Alert(sid, _) => crate::alerts::retry(&mut ctx.alerts, sid),
        _ => {}
    }
}

/// A job's step, ended.
#[derive(Debug)]
pub struct Ended {
    pub job: Job,
    pub done: Done<Acted>,
    /// its kill left the act lane stalled ([Stepper::stalled]): the user
    /// told, once a stall
    pub stall: bool,
}

/// What [apply] leaves for the loop.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct After {
    /// the next pass at once: something said, or done (but crash's, which
    /// -OnCycle does not hurry, and the phone's, which change nothing shown)
    pub pass_now: bool,
    /// the switch set: the next batch's [super::verbs::Batch::switch_set]
    pub switch: bool,
    /// the switch set, what becomes of its notice (`$ctx.AutoSet`, which
    /// -OnCycle keeps while a close by hand is on its way): Some(true), on
    /// set while closing, the notice left for later; Some(false), any other
    /// set, nothing left - said already, or no on to say
    pub notice: Option<bool>,
}

/// A step's end carried into the host: a failure logged (once, `log` being
/// the quiet one) in the words of its verb's own; else what it said said
/// again, a balloon through [Events::balloon] - dropped while a close by
/// hand is on its way, as the PowerShell host drops it - and a said marker
/// through [Events::said_as], then, done, its follow-up, `reread` giving
/// config.json as the passes read it. A kill that left the act lane
/// stalled is a balloon of its own ([Ended::stall]).
pub fn apply(
    e: &Ended,
    ctx: &mut Ctx,
    events: &mut Events,
    now_ms: i64,
    reread: &mut dyn FnMut() -> Option<Value>,
    log: &mut dyn FnMut(String),
) -> After {
    let a = match &e.done.answer {
        Answer::Ok(a) => a,
        other => {
            let why = e.done.killed.clone().or_else(|| other.reason());
            log(format!(
                "{}: helper step {}",
                e.job.prefix(),
                why.as_deref().unwrap_or_default()
            ));
            not_answered(ctx, &e.job.follow);
            if !e.stall {
                if matches!(e.job.follow, Follow::Delete(_)) {
                    unfinished_delete(
                        e,
                        why.as_deref().unwrap_or("no answer"),
                        ctx,
                        events,
                        now_ms,
                        log,
                    );
                    return After {
                        pass_now: true,
                        ..After::default()
                    };
                }
                return After::default();
            }
            let b = Balloon {
                icon: "Warning".into(),
                ..Balloon::new(format!(
                    "PowerShell is not starting - {} was not done. Windows may need a restart.",
                    e.job.op
                ))
            };
            events.balloon(&b, now_ms, log);
            return After {
                pass_now: true,
                ..After::default()
            };
        }
    };
    for s in &a.say {
        say(events, s, now_ms, log);
    }
    // done or not, the step looked: one it did not close was no longer
    // waiting
    if let Follow::Answered(ids) = &e.job.follow {
        answered_back(ctx, ids, true, chrono::Local::now().naive_local());
    }
    // stopped or a side chat: nothing sent. Any other answer ran
    // Send-ChatqLiveAlertFor, so is taken as sent
    if let Follow::Alert(sid, ev) = &e.job.follow
        && matches!(
            text(get(Some(&a.request), "outcome")).as_str(),
            "stopped" | "side"
        )
    {
        crate::alerts::unsend(&mut ctx.alerts, sid, ev);
    }
    if a.done {
        match &e.job.follow {
            Follow::Delete(sid) => {
                if !sid.is_empty() {
                    ctx.unread.unread.remove(sid);
                }
                // the file listing too: it is kept 60 s, and a stale one
                // still holds the deleted file (its row stays that long)
                ctx.recent.at = None;
                ctx.recent.list_at = None;
            }
            Follow::Reload(key) => {
                let now = chrono::Local::now().naive_local();
                ctx.reloads.answered.insert(key.clone(), now);
            }
            Follow::Config | Follow::Crash => match reread() {
                Some(c) => ctx.config.mine = c,
                None => log(format!(
                    "{}: config.json cannot be read again - the config kept",
                    e.job.prefix()
                )),
            },
            Follow::Chip => ctx.queue.sig = None,
            Follow::Auto
            | Follow::Notice
            | Follow::Answered(_)
            | Follow::Alert(..)
            | Follow::Extras(_)
            | Follow::LookQueue
            | Follow::AskAnswer
            | Follow::AskPhone(_)
            | Follow::AskWatch
            | Follow::Startup => {}
        }
    }
    let auto = a.done && e.job.follow == Follow::Auto;
    After {
        pass_now: !a.say.is_empty()
            || (a.done
                && !matches!(
                    e.job.follow,
                    Follow::Crash
                        | Follow::Alert(..)
                        | Follow::Extras(_)
                        | Follow::AskPhone(_)
                        | Follow::AskWatch
                        | Follow::Startup
                )),
        switch: auto,
        notice: auto.then(|| e.job.op == "auto-on" && truthy(e.job.args.get("closing"))),
    }
}

/// A delete or an archive whose step gave no answer - killed past
/// [crate::ostep::STEP_MAX], or failed - said, never left silent: the panel
/// sent its row away at the click (App::send_away), and the step may have
/// stopped before the chat went or its tab was asked to close. A warn said
/// about the row's key, which brings the row back (App::keep_dropped), the
/// same in a balloon, and the recent list read again.
fn unfinished_delete(
    e: &Ended,
    why: &str,
    ctx: &mut Ctx,
    events: &mut Events,
    now_ms: i64,
    log: &mut dyn FnMut(String),
) {
    let verb = text(e.job.args.get("verb"));
    let key = verb.split(' ').nth(1).unwrap_or("");
    let title = text(get(e.job.args.get("row"), "title"));
    let t = if title.is_empty() {
        "That chat".to_string()
    } else {
        format!("\"{title}\"")
    };
    let (word, gone) = if e.job.op == "archive" {
        ("archive", "archived")
    } else {
        ("delete", "deleted")
    };
    let say = format!(
        "{t} may not be {gone} - the {word} did not finish ({why}). Any tab of it was left open; try again."
    );
    events.said_as(word, &say, "warn", 20_000, key, now_ms, log);
    let b = Balloon {
        icon: "Warning".into(),
        ..Balloon::new(say)
    };
    events.balloon(&b, now_ms, log);
    ctx.recent.at = None;
    ctx.recent.list_at = None;
}

/// One event of a step's `say`, made again as the host's own.
pub(crate) fn say(
    events: &mut Events,
    e: &Map<String, Value>,
    now_ms: i64,
    log: &mut dyn FnMut(String),
) {
    let s = |k: &str| text(e.get(k));
    let ms = e.get("ms").and_then(Value::as_i64);
    match s("kind").as_str() {
        "balloon" => {
            let keys = e.get("keys").and_then(Value::as_array);
            let b = Balloon {
                text: s("text"),
                title: s("title"),
                ms: ms.and_then(|m| i32::try_from(m).ok()).unwrap_or(6000),
                icon: s("icon"),
                kind: s("click"),
                keys: keys.map_or_else(Vec::new, |k| k.iter().map(|k| text(Some(k))).collect()),
            };
            events.balloon(&b, now_ms, log);
        }
        "said" => events.said_as(
            &s("said"),
            &s("text"),
            &s("tone"),
            ms.unwrap_or(0),
            &s("about"),
            now_ms,
            log,
        ),
        _ => {}
    }
}

// --- the lanes ---------------------------------------------------------------

/// A step's process, whatever started it.
pub trait Kid: step::Child + StepChild {}
impl<T: step::Child + StepChild> Kid for T {}

pub struct AnyKid(Box<dyn Kid>);

impl step::Child for AnyKid {
    fn wait(&mut self, timeout: Duration) -> Option<i32> {
        self.0.wait(timeout)
    }
}

impl StepChild for AnyKid {
    fn peak_private(&self) -> Option<u64> {
        self.0.peak_private()
    }
    fn run_ms(&self) -> Option<u128> {
        self.0.run_ms()
    }
    fn cpu_ms(&self) -> Option<u128> {
        self.0.cpu_ms()
    }
    fn kill(&mut self) {
        self.0.kill()
    }
}

type SpawnFn = dyn Fn(&str, &[String], &str) -> io::Result<AnyKid>;

/// The launch both lanes share: the machine's ([AnySpawn::os]) or a
/// test's.
#[derive(Clone)]
pub struct AnySpawn {
    spawn: Rc<SpawnFn>,
    ticks: Rc<dyn Fn() -> io::Result<i64>>,
}

impl AnySpawn {
    pub fn new(
        spawn: impl Fn(&str, &[String], &str) -> io::Result<AnyKid> + 'static,
        ticks: impl Fn() -> io::Result<i64> + 'static,
    ) -> AnySpawn {
        AnySpawn {
            spawn: Rc::new(spawn),
            ticks: Rc::new(ticks),
        }
    }

    /// A step with no window ([crate::sys::spawn]).
    pub fn os() -> AnySpawn {
        use chatq_core::step::Spawn;
        AnySpawn::new(
            |exe, args, cwd| {
                crate::sys::spawn::Os
                    .spawn(exe, args, cwd)
                    .map(|k| AnyKid(Box::new(k)))
            },
            || crate::sys::spawn::Os.own_start_ticks(),
        )
    }

    pub fn kid(k: impl Kid + 'static) -> AnyKid {
        AnyKid(Box::new(k))
    }
}

impl step::Spawn for AnySpawn {
    type Child = AnyKid;
    fn spawn(&self, exe: &str, args: &[String], cwd: &str) -> io::Result<AnyKid> {
        (self.spawn)(exe, args, cwd)
    }
    fn own_start_ticks(&self) -> io::Result<i64> {
        (self.ticks)()
    }
}

/// How the host runs its steps: the launch, the PowerShell, the kill's
/// time.
#[derive(Clone)]
pub struct Kit {
    pub spawn: AnySpawn,
    pub ps: String,
    pub limit: Duration,
}

/// Where Homebrew (Intel, then Apple silicon) and the pkg leave pwsh, else
/// the bare name: a host started with a short PATH finds neither by it.
#[cfg(any(not(windows), test))]
fn unix_pwsh(is_file: &dyn Fn(&str) -> bool) -> String {
    ["/usr/local/bin/pwsh", "/opt/homebrew/bin/pwsh"]
        .into_iter()
        .find(|p| is_file(p))
        .unwrap_or("pwsh")
        .into()
}

/// The PowerShell the host's steps run in: config.json
/// overlay.stepPowerShell, a full path to a file that is there; pwsh on
/// the PATH; the standard install; else, on Windows, Windows PowerShell 5.1.
pub fn step_ps(config: &Path, fl: Flavour) -> String {
    let cfg = fsx::read_json(config, fl);
    let set = text(get(get(cfg.as_ref(), "overlay"), "stepPowerShell"));
    if !set.is_empty() && Path::new(&set).is_absolute() && Path::new(&set).is_file() {
        return set;
    }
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
    installed_ps()
}

/// pwsh 7's standard install, else Windows PowerShell 5.1.
#[cfg(windows)]
fn installed_ps() -> String {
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

/// What a native job runs: the op and the job (its `args` the step's), the
/// answer the step would give, or why there is none. It runs on a thread
/// of its own, so it is `Send`.
/// Whether a native job is the step's after all ([needs_step]).
pub type NeedsStepFn = dyn Fn(NativeOp, &Job) -> bool + Send + Sync;

pub type NativeFn = dyn Fn(NativeOp, &Job) -> Result<Acted, String> + Send + Sync;

/// The host's own code for the native jobs ([Run::Native]): one thread per
/// job, held to a limit ([STEP_MAX]) as a step is.
#[derive(Clone)]
pub struct NativeRunner {
    run: Arc<NativeFn>,
    /// whether a job is the step's after all, as it starts
    needs_step: Option<Arc<NeedsStepFn>>,
    limit: Duration,
}

impl NativeRunner {
    pub fn new(
        run: impl Fn(NativeOp, &Job) -> Result<Acted, String> + Send + Sync + 'static,
    ) -> NativeRunner {
        NativeRunner {
            run: Arc::new(run),
            needs_step: None,
            limit: STEP_MAX,
        }
    }

    /// The jobs that are the step's after all ([needs_step]).
    pub fn with_needs_step(
        mut self,
        f: impl Fn(NativeOp, &Job) -> bool + Send + Sync + 'static,
    ) -> NativeRunner {
        self.needs_step = Some(Arc::new(f));
        self
    }

    /// For a test: the time a job has.
    pub fn within(mut self, limit: Duration) -> NativeRunner {
        self.limit = limit;
        self
    }
}

/// [NativeOp::Remove]: the delete or archive the job's args name
/// ([job]'s `verb`, `row` and `claudeHome`), done by [crate::remove::answer]
/// over `env`, whose Claude home is the args' where they give one.
pub fn remove_native(
    job: &Job,
    env: &crate::remove::RemoveEnv,
    seams: &crate::remove::RemoveSeams,
    log: &mut dyn FnMut(String),
) -> Result<Acted, String> {
    let mut env = env.clone();
    let home = text(job.args.get("claudeHome"));
    if !home.is_empty() {
        env.env.claude_home = home.into();
    }
    let row = job.args.get("row").filter(|r| !r.is_null());
    crate::remove::answer(&text(job.args.get("verb")), row, &env, seams, log)
}

/// A native job whose case is the step's after all, decided as it starts,
/// where nothing has been written yet:
/// - the start's, where config.json, replies.json or `reply.hours` reads in
///   PowerShell alone ([crate::actions::startup_needs_step]);
/// - a look-queue's, where its inputs will not read (a config.json left as it
///   is, a jobs folder that cannot be listed);
/// - a chip's or a continue's, over the jobs folder: what a job it queues
///   there is refused for is the operating system's word, which is
///   PowerShell's to give;
/// - the reset ask's phone alert, over a config.json that will not read;
/// - a live alert, over that or a jobs folder that cannot be listed (the
///   title a job holds is never passed over for the first prompt);
/// - the phone extras', over a config.json that will not read, a jobs folder
///   that cannot be listed or a task's file that reads only repaired or
///   lossy.
pub fn needs_step(op: NativeOp, _job: &Job, env: &crate::actions::ActEnv) -> bool {
    match op {
        NativeOp::Startup => crate::actions::startup_needs_step(env),
        NativeOp::AskPhone => crate::actions::read_cfg(env).is_err(),
        NativeOp::LookQueue | NativeOp::LiveAlert => {
            crate::actions::read_cfg(env).is_err() || queue_unlistable(env)
        }
        // a continue over a folder that reads as no jobs would queue a chat
        // that has one a second time
        NativeOp::Chip | NativeOp::Continue | NativeOp::AskGo => queue_unlistable(env),
        // the queued count of a heads-up is read from the jobs folder
        NativeOp::Extras => {
            crate::actions::read_cfg(env).is_err()
                || queue_unlistable(env)
                || task_file_as_written_is_not(env)
        }
        _ => false,
    }
}

/// A VS Code task's file that reads only repaired or lossy: what it holds is
/// PowerShell's to say.
fn task_file_as_written_is_not(env: &crate::actions::ActEnv) -> bool {
    crate::phonesteps::task_files(env).iter().any(|(_, path)| {
        std::fs::read(path).is_ok_and(|b| {
            let t = chatq_core::json::parse_tolerant_in(&b, env.fl);
            t.value.is_some() && (t.repaired || t.lossy)
        })
    })
}

/// A jobs folder that cannot be listed (one that is not there is no jobs):
/// what Get-ChatqJobs would meet, and what a job written there is refused
/// for is the operating system's word, which is PowerShell's to give.
pub fn queue_unlistable(env: &crate::actions::ActEnv) -> bool {
    std::fs::read_dir(env.paths.queue_dir())
        .is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound)
}

/// [NativeOp::Chip]: [crate::autochip::chip] over the job's args (`verb`,
/// `row`), `env` the host's own with the Claude home the args give where they
/// give one, the watcher asked as the step asks it
/// ([crate::jobrow::request_watcher]).
pub fn chip_native(
    job: &Job,
    act: &crate::actions::ActEnv,
    env: &crate::types::Env,
    out: &mut crate::actions::Out,
) -> Result<Acted, String> {
    let mut env = env.clone();
    let home = text(job.args.get("claudeHome"));
    if !home.is_empty() {
        env.claude_home = home.into();
    }
    Ok(crate::autochip::chip(
        act,
        &env,
        &job.args,
        &|wake| crate::jobrow::request_watcher(act, wake).map(|_| ()),
        out,
    ))
}

/// [NativeOp::LookQueue]: [crate::lookstep::look_queue] over the job's args
/// (`procs`, `crash`, `auto`), `env` the host's own with the Claude home the
/// args give where they give one, the watcher asked as the step asks it
/// ([crate::jobrow::request_watcher]).
pub fn look_queue_native(
    job: &Job,
    act: &crate::actions::ActEnv,
    env: &crate::types::Env,
    out: &mut crate::actions::Out,
) -> Result<Acted, String> {
    let mut env = env.clone();
    let home = text(job.args.get("claudeHome"));
    if !home.is_empty() {
        env.claude_home = home.into();
    }
    crate::lookstep::look_queue(
        act,
        &env,
        &job.args,
        &|wake| crate::jobrow::request_watcher(act, wake).map(|_| ()),
        out,
    )
}

/// [NativeOp::Continue]: [crate::lookstep::ask_continue] over the job's args
/// (`items`, `ask`), `env` the host's own with the Claude home the args give
/// where they give one, the watcher asked as the step asks it
/// ([crate::jobrow::request_watcher]).
pub fn continue_native(
    job: &Job,
    act: &crate::actions::ActEnv,
    env: &crate::types::Env,
    out: &mut crate::actions::Out,
) -> Result<Acted, String> {
    let mut env = env.clone();
    let home = text(job.args.get("claudeHome"));
    if !home.is_empty() {
        env.claude_home = home.into();
    }
    let items: Vec<Value> = job
        .args
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let ask = job.args.get("ask").unwrap_or(&Value::Null);
    Ok(crate::lookstep::ask_continue(
        act,
        &env,
        &items,
        ask,
        &|wake| crate::jobrow::request_watcher(act, wake).map(|_| ()),
        out,
    ))
}

/// [NativeOp::AskGo]: [crate::lookstep::ask_go] over the job's args (`keys`,
/// `source`, `ask`), `env` the host's own with the Claude home the args give
/// where they give one, the watcher asked as the step asks it
/// ([crate::jobrow::request_watcher]).
pub fn ask_go_native(
    job: &Job,
    act: &crate::actions::ActEnv,
    env: &crate::types::Env,
    out: &mut crate::actions::Out,
) -> Result<Acted, String> {
    let mut env = env.clone();
    let home = text(job.args.get("claudeHome"));
    if !home.is_empty() {
        env.claude_home = home.into();
    }
    Ok(crate::lookstep::ask_go(
        act,
        &env,
        &keys_of(job),
        &text(job.args.get("source")),
        job.args.get("ask").unwrap_or(&Value::Null),
        &|wake| crate::jobrow::request_watcher(act, wake),
        out,
    ))
}

/// An `ask-answer` job's `keys`.
fn keys_of(job: &Job) -> Vec<String> {
    job.args
        .get("keys")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |a| a.iter().map(|k| text(Some(k))).collect())
}

/// The native ops but [NativeOp::Remove]: the verb the job's args name
/// ([crate::actions]), done over `env`.
pub fn act_native(
    op: NativeOp,
    job: &Job,
    env: &crate::actions::ActEnv,
    out: &mut crate::actions::Out,
) -> Result<Acted, String> {
    let verb = text(job.args.get("verb"));
    match op {
        NativeOp::Remove => Err("a delete is the remove code's".into()),
        NativeOp::LookQueue => Err("a look-queue is look_queue_native's".into()),
        NativeOp::Chip => Err("a chip is chip_native's".into()),
        NativeOp::Continue => Err("a continue is continue_native's".into()),
        NativeOp::Config => crate::actions::config(env, &verb, out),
        NativeOp::Crash => crate::actions::crash(env, &verb, out),
        NativeOp::Reload => {
            let asks = job.args.get("reloads").unwrap_or(&Value::Null);
            crate::actions::reload_answer(env, &verb, asks, out)
        }
        NativeOp::Auto => {
            let closing = truthy(job.args.get("closing"));
            crate::actions::auto_verb(env, &verb, closing, out)
        }
        NativeOp::Notice => crate::actions::auto_notice(env, out),
        NativeOp::AskGo => Err("a continue of the ask is ask_go_native's".into()),
        NativeOp::AskAnswer => {
            let ask = job.args.get("ask").unwrap_or(&Value::Null);
            if text(job.args.get("answer")) == "leave" {
                let source = text(job.args.get("source"));
                crate::actions::ask_leave(env, &keys_of(job), &source, ask, out)
            } else {
                Err("a continue is ask_go_native's".into())
            }
        }
        NativeOp::AskWatch => crate::actions::ask_watch(env, truthy(job.args.get("alive"))),
        NativeOp::Startup => crate::actions::startup(env, out),
        NativeOp::AskPhone => crate::phonesteps::ask_phone(env, &job.args, out),
        NativeOp::LiveAlert => crate::phonesteps::live_alert(env, &job.args, out),
        NativeOp::Extras => crate::phonesteps::extras(env, &job.args, out),
        NativeOp::Answered => {
            let ids: Vec<String> = job
                .args
                .get("ids")
                .and_then(Value::as_array)
                .map_or_else(Vec::new, |a| a.iter().map(|i| text(Some(i))).collect());
            crate::actions::answered(env, &ids, out)
        }
    }
}

/// A native job on its thread, its answer waited for.
struct Afield {
    job: Job,
    rx: mpsc::Receiver<Answer<Acted>>,
    at: Instant,
    limit: Duration,
}

/// The act lane, one job at a time: a PowerShell step, or a native job.
pub struct Lanes {
    /// None where there is no PowerShell to start: only native jobs run
    act: Option<Stepper<AnySpawn, Acted>>,
    native: Option<NativeRunner>,
    /// a test's wait for a native job's answer ([Lanes::settling])
    settle: Option<Duration>,
    /// the native job on its thread; the lane is busy until it ends
    afield: Option<Afield>,
    /// a native job given up on whose thread still runs: it may yet move
    /// files, so the lane stays busy until it ends; with whether that was
    /// logged
    abandoned: Option<(String, mpsc::Receiver<Answer<Acted>>, bool)>,
    queue: VecDeque<Job>,
    on_act: Option<Job>,
    /// the answered-jobs and live-alert jobs dropped or not started: no
    /// step's end for [apply], so [Lanes::lost] hands them back
    lost: Vec<Job>,
    /// how Out is read: by the edition that wrote it
    fl: Flavour,
    /// each ended step's wall ms and peak private bytes since the hourly
    /// sample took them ([Lanes::take_figures])
    figures: Vec<(u64, u64)>,
}

impl Lanes {
    /// For the host `pid` at `version`: act steps numbered 1, 4, 7, ...
    /// (the stride of 3 is from when a read lane and a net lane ran
    /// beside them; kept so step file names stay as they were). With no
    /// `kit` there are no steps ([Lanes::has_steps]) and a step job is
    /// never run; the native jobs still are, once [Lanes::with_native]
    /// gives them their code.
    pub fn new(kit: Option<&Kit>, version: &str, pid: u32) -> Lanes {
        let lane = |k: &Kit, first| {
            Stepper::with(k.spawn.clone(), &k.ps, version, pid, k.limit, acted_of).lane(first, 3)
        };
        Lanes {
            act: kit.map(|k| lane(k, 1)),
            native: None,
            settle: None,
            afield: None,
            abandoned: None,
            queue: VecDeque::new(),
            on_act: None,
            lost: Vec::new(),
            fl: kit.map_or(Flavour::Core, |k| crate::shadow::step_flavour(&k.ps)),
            figures: Vec::new(),
        }
    }

    /// The code the native jobs run.
    pub fn with_native(mut self, r: NativeRunner) -> Lanes {
        self.native = Some(r);
        self
    }

    /// For a test: [Lanes::poll] gives a native job up to `wait` to answer
    /// before it goes on, so a rig's few passes are a count of the job's
    /// ends and not a race with its thread (a loaded machine starts a
    /// thread late). A job past its own time still ends as past it.
    pub fn settling(mut self, wait: Duration) -> Lanes {
        self.settle = Some(wait);
        self
    }

    /// There is a PowerShell to run steps in.
    pub fn has_steps(&self) -> bool {
        self.act.is_some()
    }

    /// Whether a native job is the step's after all ([needs_step]).
    pub fn native_needs_step(&self, j: &Job) -> bool {
        match j.run {
            Run::Native(op) => self
                .native
                .as_ref()
                .and_then(|r| r.needs_step.as_ref())
                .is_some_and(|f| f(op, j)),
            _ => false,
        }
    }

    /// The figures of the steps that ended since the last call.
    pub fn take_figures(&mut self) -> Vec<(u64, u64)> {
        std::mem::take(&mut self.figures)
    }

    /// Nothing runs: no step, no native job.
    fn free(&self) -> bool {
        self.afield.is_none()
            && self.abandoned.is_none()
            && self.act.as_ref().is_none_or(|a| a.idle())
    }

    /// An abandoned native job whose thread ended frees the lane.
    fn reap(&mut self) {
        if self
            .abandoned
            .as_ref()
            .is_some_and(|(_, rx, _)| !matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)))
        {
            self.abandoned = None;
        }
    }

    /// The step lane is stalled; a native job is never.
    fn stalled(&self) -> bool {
        self.act.as_ref().is_some_and(|a| a.stalled())
    }

    /// A job for the lane, started at once where it is free. A stalled
    /// lane's new step job, the lane free, still has its one try.
    pub fn add(&mut self, job: Job, paths: &OverlayPaths, log: &mut dyn FnMut(String)) {
        let step = job.run == Run::Step;
        if step && self.act.is_none() {
            // the host's [super::queue] says so quietly and sends none
            // here; a job that gets here is dropped as a stalled lane
            // drops it
            log(format!("{}: helper step off - no steps here", job.prefix()));
            lose(&mut self.lost, job);
            return;
        }
        if step && self.stalled() && self.free() {
            if let Some(st) = self.act.as_mut()
                && start(st, &job, paths, log)
            {
                self.on_act = Some(job);
            } else {
                lose(&mut self.lost, job);
            }
        } else if matches!(job.follow, Follow::Delete(_)) {
            // a delete or an archive is a click the panel already shows
            // done: ahead of the host's own jobs, behind those before it
            let at = self
                .queue
                .iter()
                .position(|j| !matches!(j.follow, Follow::Delete(_)))
                .unwrap_or(self.queue.len());
            self.queue.insert(at, job);
        } else {
            self.queue.push_back(job);
        }
        self.pump(paths, log);
    }

    /// The free lane's next job started; one whose launch fails logged as
    /// its verb's failure, and the next tried. A stalled lane's waiting
    /// step jobs are dropped, each logged, rather than killed 30 s each; a
    /// native job needs no PowerShell, so it waits for nothing of the
    /// stall.
    pub fn pump(&mut self, paths: &OverlayPaths, log: &mut dyn FnMut(String)) {
        self.reap();
        if let Some((prefix, _, told)) = self.abandoned.as_mut()
            && !*told
        {
            *told = true;
            log(format!(
                "{prefix}: an abandoned native job still runs - the lane waits for it"
            ));
        }
        if !self.free() {
            return;
        }
        if self.stalled() {
            for j in std::mem::take(&mut self.queue) {
                if j.run == Run::Step {
                    log(not_run(&j));
                    lose(&mut self.lost, j);
                } else {
                    self.queue.push_back(j);
                }
            }
        }
        while let Some(mut j) = self.queue.pop_front() {
            // a chat a queued prompt holds is the step's: it drops an
            // auto-continue's job first and writes jobs.log
            let to_step = match (j.run, &j.follow) {
                (Run::Native(NativeOp::Remove), Follow::Delete(sid)) => {
                    crate::remove::needs_step(&paths.core.queue_dir(), self.fl, sid)
                }
                (Run::Native(_), _) => self.native_needs_step(&j),
                _ => false,
            };
            if to_step {
                j.run = Run::Step;
                if self.act.is_none() {
                    log(format!("{}: helper step off - no steps here", j.prefix()));
                    lose(&mut self.lost, j);
                    continue;
                }
                if self.stalled() {
                    log(not_run(&j));
                    lose(&mut self.lost, j);
                    continue;
                }
            }
            match j.run {
                Run::Step => {
                    let Some(st) = self.act.as_mut() else {
                        lose(&mut self.lost, j);
                        continue;
                    };
                    if start(st, &j, paths, log) {
                        self.on_act = Some(j);
                        break;
                    }
                    lose(&mut self.lost, j);
                }
                Run::Native(op) => {
                    let Some(r) = self.native.clone() else {
                        log(format!("{}: no native code here", j.prefix()));
                        lose(&mut self.lost, j);
                        continue;
                    };
                    let (tx, rx) = mpsc::channel();
                    let on = j.clone();
                    let limit = r.limit;
                    std::thread::spawn(move || {
                        // a panic is an answer that failed, not a thread
                        // lost with the lane waiting on it
                        let a = match catch_unwind(AssertUnwindSafe(|| (r.run)(op, &on))) {
                            Ok(Ok(a)) => Answer::Ok(a),
                            Ok(Err(e)) => Answer::Failed(e),
                            Err(_) => Answer::Failed("panicked".into()),
                        };
                        let _ = tx.send(a);
                    });
                    self.afield = Some(Afield {
                        job: j,
                        rx,
                        at: Instant::now(),
                        limit,
                    });
                    break;
                }
            }
        }
    }

    /// The jobs that ended since the last look, a step past its time
    /// killed, a native job past its time left behind on its thread;
    /// then the free lane's next job started. A lane's stall logged as it
    /// turns and as it ends.
    pub fn poll(&mut self, paths: &OverlayPaths, log: &mut dyn FnMut(String)) -> Vec<Ended> {
        let mut out = Vec::new();
        self.reap();
        if let Some(n) = self.afield.take() {
            let mut late = false;
            let got = match self.settle {
                Some(w) => n.rx.recv_timeout(w).map_err(|e| match e {
                    mpsc::RecvTimeoutError::Timeout => mpsc::TryRecvError::Empty,
                    mpsc::RecvTimeoutError::Disconnected => mpsc::TryRecvError::Disconnected,
                }),
                None => n.rx.try_recv(),
            };
            let ended = match got {
                Ok(a) => Some((a, None)),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some((Answer::Failed("panicked".into()), None))
                }
                Err(mpsc::TryRecvError::Empty) if n.at.elapsed() >= n.limit => {
                    late = true;
                    Some((
                        Answer::NoAnswer(-1),
                        Some(format!("past {} s", n.limit.as_secs())),
                    ))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            };
            match ended {
                Some((answer, killed)) => {
                    out.push(Ended {
                        done: Done {
                            n: 0,
                            op: n.job.op.clone(),
                            code: if killed.is_some() { -1 } else { 0 },
                            ms: n.at.elapsed().as_millis(),
                            peak: None,
                            cpu: None,
                            answer,
                            killed,
                        },
                        job: n.job.clone(),
                        stall: false,
                    });
                    // its thread runs on: the lane waits for it, so a new
                    // delete cannot start while it still moves files
                    if late {
                        self.abandoned = Some((n.job.prefix(), n.rx, false));
                    }
                }
                None => self.afield = Some(n),
            }
        }
        let was = self.stalled();
        if let Some(st) = self.act.as_mut()
            && let Some(done) = st.poll(self.fl)
            && let Some(job) = self.on_act.take()
        {
            self.figures.push((done.ms as u64, done.peak.unwrap_or(0)));
            let turned = !was && st.stalled();
            if turned {
                log(format!(
                    "steps: act lane: PowerShell is not starting ({}) - Windows may need a restart",
                    st.stall()
                ));
            } else if was && !st.stalled() {
                log("steps: act lane: PowerShell starts again".to_string());
            }
            out.push(Ended {
                job,
                done,
                stall: turned,
            });
        }
        self.pump(paths, log);
        out
    }

    /// The follow-ups of the jobs dropped or not started since the last
    /// look, for [not_answered].
    pub fn lost(&mut self) -> Vec<Follow> {
        self.lost.drain(..).map(|j| j.follow).collect()
    }

    /// A job runs or waits.
    pub fn busy(&self) -> bool {
        !self.free() || !self.queue.is_empty()
    }

    /// A job of this kind runs or waits in the act lane.
    pub fn has(&self, f: impl Fn(&Follow) -> bool) -> bool {
        self.on_act.as_ref().is_some_and(|j| f(&j.follow))
            || self.afield.as_ref().is_some_and(|n| f(&n.job.follow))
            || self.queue.iter().any(|j| f(&j.follow))
    }

    /// The act lane is stalled ([Stepper::stalled]).
    pub fn act_stalled(&self) -> bool {
        self.stalled()
    }
}

/// A job that never ran kept, where it is an answered-jobs, a live-alert,
/// a look-queue or an ask-answer one: the host takes the ids, the alert's
/// time, the look's guard or the ask back ([super::live]'s `lost` loop).
fn lose(lost: &mut Vec<Job>, j: Job) {
    if matches!(
        j.follow,
        Follow::Answered(_) | Follow::Alert(..) | Follow::LookQueue | Follow::AskAnswer
    ) {
        lost.push(j);
    }
}

/// A job a stalled lane dropped, in the words of its verb's failure.
fn not_run(j: &Job) -> String {
    format!(
        "{}: helper step not run - PowerShell is not starting",
        j.prefix()
    )
}

fn start(
    st: &mut Stepper<AnySpawn, Acted>,
    j: &Job,
    paths: &OverlayPaths,
    log: &mut dyn FnMut(String),
) -> bool {
    match st.start(paths, &j.op, j.args.clone(), Instant::now()) {
        Ok(()) => true,
        Err(e) => {
            let why = e.split_once(": ").map_or(e.as_str(), |(_, w)| w);
            log(format!("{}: {why}", j.prefix()));
            false
        }
    }
}

/// A step stand-in for the tests: in-process, its Out written as it
/// starts, ending when its script says.
#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::cell::RefCell;

    /// What a fake step does with its In: the Out it leaves (None: none),
    /// and when it ends (None: never, until killed).
    pub struct Plan {
        pub out: Option<String>,
        pub ends: Option<Duration>,
    }

    struct Child {
        ends: Option<Instant>,
        killed: bool,
    }

    impl step::Child for Child {
        fn wait(&mut self, timeout: Duration) -> Option<i32> {
            if self.killed {
                return Some(1);
            }
            let end = Instant::now() + timeout;
            loop {
                if self.ends.is_some_and(|e| Instant::now() >= e) {
                    return Some(0);
                }
                let now = Instant::now();
                if now >= end {
                    return None;
                }
                std::thread::sleep((end - now).min(Duration::from_millis(5)));
            }
        }
    }

    impl StepChild for Child {
        fn peak_private(&self) -> Option<u64> {
            None
        }
        fn run_ms(&self) -> Option<u128> {
            None
        }
        fn kill(&mut self) {
            self.killed = true;
        }
    }

    /// The In each step was given, in order.
    pub type Ins = Rc<RefCell<Vec<Value>>>;

    /// A launch whose steps do what `plan` says of their In.
    pub fn spawn(plan: impl Fn(&Value) -> Plan + 'static) -> (AnySpawn, Ins) {
        let ins: Ins = Rc::default();
        let seen = ins.clone();
        let sp = AnySpawn::new(
            move |_, args, _| {
                let at = |f: &str| &args[args.iter().position(|a| a == f).unwrap() + 1];
                let input: Value =
                    serde_json::from_str(&std::fs::read_to_string(at("-In")).unwrap()).unwrap();
                let p = plan(&input);
                seen.borrow_mut().push(input);
                if let Some(o) = &p.out {
                    std::fs::write(at("-Out"), o).unwrap();
                }
                Ok(AnySpawn::kid(Child {
                    ends: p.ends.map(|d| Instant::now() + d),
                    killed: false,
                }))
            },
            || Ok(1),
        );
        (sp, ins)
    }

    /// A good Out: `done` and `say`.
    pub fn answer(done: bool, say: Value) -> Option<String> {
        Some(
            json!({ "v": 1, "ok": true, "error": null, "w": null,
                "result": { "done": done, "say": say, "request": null } })
            .to_string(),
        )
    }

    pub fn kit(sp: AnySpawn, limit: Duration) -> Kit {
        Kit {
            spawn: sp,
            ps: "pwsh.exe".into(),
            limit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{Plan, answer, kit, spawn};
    use super::*;
    use crate::types::{JobView, ReloadAsk, TextEntry};

    fn data(name: &str) -> OverlayPaths {
        let d = super::super::test_data().join("collect-act").join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data").join("native")).unwrap();
        OverlayPaths::from_data(d.join("data").to_str().unwrap())
    }

    fn until(l: &mut Lanes, p: &OverlayPaths, n: usize) -> Vec<Ended> {
        let mut all = Vec::new();
        for _ in 0..400 {
            all.extend(l.poll(p, &mut |_| {}));
            if all.len() >= n {
                return all;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("only {} of {n} ended", all.len());
    }

    fn events(p: &OverlayPaths) -> Events {
        Events::new(p.events(), 7)
    }

    fn ended(follow: Follow, op: &str, answer: Answer<Acted>, killed: Option<&str>) -> Ended {
        Ended {
            job: Job {
                op: op.into(),
                args: Value::Null,
                run: Run::Step,
                follow,
            },
            done: Done {
                n: 1,
                op: op.into(),
                code: 0,
                ms: 1,
                peak: None,
                cpu: None,
                answer,
                killed: killed.map(String::from),
            },
            stall: false,
        }
    }

    #[test]
    fn an_answer_is_done_a_say_list_and_a_request() {
        let out = |r: Value| json!({ "v": 1, "ok": true, "error": null, "result": r });
        let ok = out(json!({ "done": true, "say": [{ "kind": "said" }, 5], "request": null }));
        assert_eq!(
            step::classify(Some(&ok), 0, acted_of),
            Answer::Ok(Acted {
                done: true,
                say: vec![json!({ "kind": "said" }).as_object().unwrap().clone()],
                request: Value::Null,
            })
        );
        for bad in [
            json!({ "done": 1, "say": [], "request": null }),
            json!({ "done": true, "say": {}, "request": null }),
            json!({ "done": true, "say": [] }),
            json!("done"),
        ] {
            assert_eq!(
                step::classify(Some(&out(bad)), 0, acted_of),
                Answer::NoAnswer(0)
            );
        }
    }

    #[test]
    fn a_verbs_job_carries_what_the_step_needs() {
        let mut ctx = Ctx::default();
        ctx.config.mine = json!({ "autoContinueCrash": true });
        ctx.reloads.reloads.push(ReloadAsk {
            pid: 42,
            window: "Win".into(),
            id: "r1".into(),
            ..ReloadAsk::default()
        });
        ctx.text.text.insert(
            "S1",
            TextEntry {
                path: Some("C:\\t.jsonl".into()),
                prompt: Some("hi".into()),
                typed_at: Some(5),
                ..TextEntry::default()
            },
        );
        ctx.queue.views.push(JobView {
            job: json!({ "id": "AB", "provider": "claude" }),
            ..JobView::default()
        });
        let env = Env {
            claude_home: "C:\\home".into(),
            ..Env::real(Flavour::Desktop)
        };
        let snap = json!({ "rows": [{ "key": "s:S1", "sessionId": "S1", "kind": "session" }, { "key": "j:ab", "kind": "job" }] });
        let j = job("delete s:S1", Some(&snap), &ctx, &env).unwrap();
        assert_eq!(
            (j.op.as_str(), &j.follow),
            ("delete", &Follow::Delete("S1".into()))
        );
        assert_eq!(j.args["row"]["sessionId"], "S1");
        assert_eq!(j.args["claudeHome"], "C:\\home");
        // an archive is the same job, its own op and verb
        let j = job("archive s:S1", Some(&snap), &ctx, &env).unwrap();
        assert_eq!(
            (j.op.as_str(), &j.follow, j.prefix()),
            (
                "archive",
                &Follow::Delete("S1".into()),
                "panel archive".into()
            )
        );
        assert_eq!(j.args["verb"], "archive s:S1");
        assert_eq!(j.args["row"]["sessionId"], "S1");
        assert_eq!(j.args["claudeHome"], "C:\\home");
        // a row gone: none, and nothing to follow up
        let j = job("delete s:gone", Some(&snap), &ctx, &env).unwrap();
        assert_eq!(
            (j.args["row"].clone(), j.follow),
            (Value::Null, Follow::Delete(String::new()))
        );
        // the card is the host's own, no step
        assert!(job("card s:S1", Some(&snap), &ctx, &env).is_none());
        let j = job("reload-answer 42:r1 later", None, &ctx, &env).unwrap();
        assert_eq!(
            j.args["reloads"],
            json!([{ "pid": 42, "id": "r1", "window": "Win" }])
        );
        assert_eq!(j.follow, Follow::Reload("42:r1".into()));
        let j = job("config maxRows 5", None, &ctx, &env).unwrap();
        assert_eq!(
            (j.op.as_str(), j.args.clone()),
            ("config", json!({ "verb": "config maxRows 5" }))
        );
        let j = job("Crash-Off", None, &ctx, &env).unwrap();
        assert_eq!(
            (j.op.as_str(), j.args.clone()),
            ("crash-off", json!({ "verb": "Crash-Off" }))
        );
        assert_eq!(j.prefix(), "settings");
        // the panel verb's case-blind switch: Delete is no delete; the rest
        // is no step's
        for v in [
            "Delete s:S1",
            "Archive s:S1",
            "delete",
            "archive",
            "Auto-chip s:S1 dont",
            "opened s:S1 0",
            "hide",
        ] {
            assert_eq!(job(v, Some(&snap), &ctx, &env), None, "{v}");
        }
        let j = job("auto-chip s:S1 dont", Some(&snap), &ctx, &env).unwrap();
        assert_eq!(
            (j.op.as_str(), &j.follow, j.prefix()),
            ("auto-chip", &Follow::Chip, "panel auto-chip".into())
        );
        assert_eq!(j.args["row"]["sessionId"], "S1");
        assert_eq!(j.args["verb"], "auto-chip s:S1 dont");
        assert_eq!(j.run, Run::Native(NativeOp::Chip));
        // a live alert: the chat's entries and its text as the pass read it
        let c = crate::alerts::Candidate {
            event: "done",
            sid: "s1".into(),
            job_id: None,
            entries: vec![json!({ "Cwd": "C:\\w", "Name": "n", "WaitingFor": null })],
        };
        let j = alert_job(&c, &ctx, None, &env);
        assert_eq!(
            (j.op.as_str(), &j.follow, j.prefix()),
            (
                "live-alert",
                &Follow::Alert("s1".into(), "done".into()),
                "phone".into()
            )
        );
        assert_eq!(j.args["text"]["path"], "C:\\t.jsonl");
        assert_eq!(j.args["entries"][0]["Name"], "n");
        assert_eq!(
            (&j.args["sessionId"], &j.args["event"], &j.args["jobId"]),
            (&json!("s1"), &json!("done"), &Value::Null)
        );
        let x = extras_job(json!([1]), vec!["k".into()], &env);
        assert_eq!(
            (x.op.as_str(), x.args.clone(), x.prefix(), x.follow),
            (
                "phone-extras",
                json!({ "usage": [1], "claudeHome": "C:\\home" }),
                "phone".into(),
                Follow::Extras(vec!["k".into()])
            )
        );
        let a = auto_job("On", true);
        assert_eq!(
            (a.op.as_str(), a.args.clone(), a.prefix()),
            (
                "auto-on",
                json!({ "verb": "auto-On", "closing": true }),
                "auto-continue".into()
            )
        );
    }

    #[test]
    fn a_chip_reads_the_queue_again_and_an_alert_not_sent_takes_its_time_back() {
        let p = data("phone");
        let mut ctx = Ctx::default();
        let t = chrono::Local::now().naive_local();
        let mut ev = events(&p);
        let ok = |done, request| {
            Answer::Ok(Acted {
                done,
                say: Vec::new(),
                request,
            })
        };
        ctx.queue.sig = Some("x".into());
        let r = apply(
            &ended(Follow::Chip, "auto-chip", ok(true, Value::Null), None),
            &mut ctx,
            &mut ev,
            1,
            &mut || None,
            &mut |l| panic!("{l}"),
        );
        assert!(r.pass_now && ctx.queue.sig.is_none());
        // sent, or not: no pass at once for it, nothing said; stopped or a
        // side chat has its time taken back, the chat settled still; any
        // other answer is taken as sent
        for (out, kept) in [
            ("sent", true),
            ("stopped", false),
            ("side", false),
            ("", true),
        ] {
            ctx.alerts.sent_at("s1", "done", t);
            let r = apply(
                &ended(
                    Follow::Alert("s1".into(), "done".into()),
                    "live-alert",
                    ok(out == "sent", json!({ "outcome": out })),
                    None,
                ),
                &mut ctx,
                &mut ev,
                1,
                &mut || None,
                &mut |l| panic!("{l}"),
            );
            assert_eq!(r, After::default(), "{out}");
            let evs: Vec<&str> = if kept { vec!["done"] } else { Vec::new() };
            assert_eq!(ctx.alerts.memory("s1"), Some((true, evs)), "{out}");
        }
        let r = apply(
            &ended(
                Follow::Extras(Vec::new()),
                "phone-extras",
                ok(true, Value::Null),
                None,
            ),
            &mut ctx,
            &mut ev,
            1,
            &mut || None,
            &mut |l| panic!("{l}"),
        );
        assert_eq!(r, After::default());
        // a failure in the phone's words, the alert offered again: no
        // longer settled, its time kept
        ctx.alerts.sent_at("s1", "done", t);
        let mut said = Vec::new();
        apply(
            &ended(
                Follow::Alert("s1".into(), "done".into()),
                "live-alert",
                Answer::Failed("boom".into()),
                None,
            ),
            &mut ctx,
            &mut ev,
            1,
            &mut || None,
            &mut |l| said.push(l),
        );
        assert_eq!(said, ["phone: helper step failed: boom"]);
        assert_eq!(ctx.alerts.memory("s1"), Some((false, vec!["done"])));
    }

    #[test]
    fn a_steps_answer_is_said_and_followed_up() {
        let p = data("apply");
        let mut ctx = Ctx::default();
        ctx.unread.unread.insert("S1", ());
        ctx.recent.at = Some(chrono::Local::now().naive_local());
        ctx.recent.list_at = ctx.recent.at;
        let mut ev = events(&p);
        let say = json!([
            { "kind": "balloon", "click": "", "icon": "None", "keys": [], "ms": 6000, "text": "Deleted \"A\".", "title": "Mk.5" },
            { "kind": "said", "about": "s:S1", "ms": 5000, "said": "delete", "text": "Deleted \"A\".", "tone": "dim" },
        ]);
        let ok = |done, say: &Value| {
            Answer::Ok(
                acted_of(
                    serde_json::from_str::<Value>(&answer(done, say.clone()).unwrap())
                        .unwrap()
                        .as_object()
                        .unwrap(),
                )
                .unwrap(),
            )
        };
        let mut reread = || -> Option<Value> { panic!("no config read for a delete") };
        let r = apply(
            &ended(Follow::Delete("S1".into()), "delete", ok(true, &say), None),
            &mut ctx,
            &mut ev,
            100,
            &mut reread,
            &mut |l| panic!("{l}"),
        );
        assert_eq!(
            r,
            After {
                pass_now: true,
                switch: false,
                notice: None
            }
        );
        assert!(!ctx.unread.unread.contains_key("S1") && ctx.recent.at.is_none());
        // the file listing is read again too, or the deleted file's row stays 60 s
        assert!(ctx.recent.list_at.is_none());
        let list = ev.value();
        assert_eq!(
            list[0],
            json!({ "id": "7-1", "at": 100, "kind": "balloon", "click": "", "icon": "None", "keys": [], "ms": 6000, "text": "Deleted \"A\".", "title": "Mk.5" })
        );
        assert_eq!(
            list[1],
            json!({ "id": "7-2", "at": 100, "kind": "said", "about": "s:S1", "ms": 5000, "said": "delete", "text": "Deleted \"A\".", "tone": "dim" })
        );
        // while a close by hand is on its way, its balloon dropped
        ev.closing = true;
        apply(
            &ended(
                Follow::Delete(String::new()),
                "delete",
                ok(false, &say),
                None,
            ),
            &mut ctx,
            &mut ev,
            100,
            &mut reread,
            &mut |l| panic!("{l}"),
        );
        assert_eq!(ev.value().as_array().unwrap().len(), 3);
        // an archive done is followed up as a delete is
        ctx.unread.unread.insert("S2", ());
        ctx.recent.at = Some(chrono::Local::now().naive_local());
        let r = apply(
            &ended(
                Follow::Delete("S2".into()),
                "archive",
                ok(true, &json!([])),
                None,
            ),
            &mut ctx,
            &mut ev,
            100,
            &mut reread,
            &mut |l| panic!("{l}"),
        );
        assert!(r.pass_now);
        assert!(!ctx.unread.unread.contains_key("S2") && ctx.recent.at.is_none());
        // the answered ask
        let r = apply(
            &ended(
                Follow::Reload("42:r1".into()),
                "reload-answer",
                ok(true, &json!([])),
                None,
            ),
            &mut ctx,
            &mut ev,
            100,
            &mut reread,
            &mut |l| panic!("{l}"),
        );
        assert!(r.pass_now && ctx.reloads.answered.contains_key("42:R1"));
    }

    #[test]
    fn a_setting_or_crash_reads_the_config_again_and_the_switch_asks_a_reload() {
        let p = data("config");
        let mut ctx = Ctx::default();
        ctx.config.mine = json!({ "maxRows": 9 });
        let mut ev = events(&p);
        let ok = |done| {
            Answer::Ok(Acted {
                done,
                say: Vec::new(),
                request: Value::Null,
            })
        };
        let mut n = 0;
        let mut reread = || {
            n += 1;
            Some(json!({ "maxRows": 30 + n }))
        };
        let r = apply(
            &ended(Follow::Config, "config", ok(true), None),
            &mut ctx,
            &mut ev,
            1,
            &mut reread,
            &mut |l| panic!("{l}"),
        );
        assert_eq!(
            (r.pass_now, ctx.config.mine.clone()),
            (true, json!({ "maxRows": 31 }))
        );
        let r = apply(
            &ended(Follow::Crash, "crash-on", ok(true), None),
            &mut ctx,
            &mut ev,
            1,
            &mut reread,
            &mut |l| panic!("{l}"),
        );
        assert_eq!(
            (r.pass_now, ctx.config.mine.clone()),
            (false, json!({ "maxRows": 32 }))
        );
        // not done: not read
        apply(
            &ended(Follow::Crash, "crash-on", ok(false), None),
            &mut ctx,
            &mut ev,
            1,
            &mut reread,
            &mut |l| panic!("{l}"),
        );
        assert_eq!(ctx.config.mine, json!({ "maxRows": 32 }));
        // one that cannot be read: the config kept, said
        let mut logs = Vec::new();
        apply(
            &ended(Follow::Config, "config", ok(true), None),
            &mut ctx,
            &mut ev,
            1,
            &mut || None,
            &mut |l| logs.push(l),
        );
        assert_eq!(ctx.config.mine, json!({ "maxRows": 32 }));
        assert_eq!(
            logs,
            ["panel config: config.json cannot be read again - the config kept"]
        );
        let r = apply(
            &ended(Follow::Auto, "auto-on", ok(true), None),
            &mut ctx,
            &mut ev,
            1,
            &mut || panic!("read with the reload"),
            &mut |l| panic!("{l}"),
        );
        assert_eq!(
            r,
            After {
                pass_now: true,
                switch: true,
                notice: Some(false)
            }
        );
        // on set while closing: its notice left for later; anything else
        // set then: none left
        for (j, left) in [(auto_job("on", true), true), (auto_job("off", true), false)] {
            let mut e = ended(Follow::Auto, &j.op, ok(true), None);
            e.job = j;
            let r = apply(&e, &mut ctx, &mut ev, 1, &mut || None, &mut |l| {
                panic!("{l}")
            });
            assert_eq!(r.notice, Some(left));
        }
        let r = apply(
            &ended(Follow::Notice, "auto-notice", ok(false), None),
            &mut ctx,
            &mut ev,
            1,
            &mut || panic!("read for the notice"),
            &mut |l| panic!("{l}"),
        );
        assert_eq!(r, After::default());
        assert_eq!(notice_job().prefix(), "auto-continue notice");
        let r = apply(
            &ended(Follow::Auto, "auto-on", ok(false), None),
            &mut ctx,
            &mut ev,
            1,
            &mut || None,
            &mut |l| panic!("{l}"),
        );
        assert_eq!(r, After::default());
    }

    #[test]
    fn a_failure_is_logged_in_its_verbs_words_and_nothing_followed_up() {
        let p = data("fail");
        let mut ctx = Ctx::default();
        ctx.unread.unread.insert("S1", ());
        let mut ev = events(&p);
        let mut logs = Vec::new();
        for (f, op, a, k) in [
            (Follow::Auto, "auto-on", Answer::DidNotLoad, None),
            (Follow::Crash, "crash-on", Answer::NoAnswer(0), None),
            (
                Follow::Config,
                "config",
                Answer::NoAnswer(-1),
                Some("ran past 30000 ms"),
            ),
        ] {
            let r = apply(
                &ended(f, op, a, k),
                &mut ctx,
                &mut ev,
                1,
                &mut || panic!("read"),
                &mut |l| logs.push(l),
            );
            assert_eq!(r, After::default());
        }
        assert_eq!(
            logs,
            [
                "auto-continue: helper step did not load (exit 3)",
                "settings: helper step exited 0 with no answer",
                "panel config: helper step ran past 30000 ms",
            ]
        );
        assert!(ctx.unread.unread.contains_key("S1"));
        assert_eq!(ev.value(), json!([]));
    }

    /// A delete or an archive whose step was killed or failed is never
    /// silent: logged as before, then a warn said about the row's key (the
    /// panel brings the row back on it) and a warning balloon, both in the
    /// row's title and the reason, and the recent list read again. Not its
    /// done follow-up: the unread dot stays.
    #[test]
    fn an_unfinished_delete_is_said_about_its_row_and_the_recent_list_read_again() {
        let p = data("unfinished");
        for (op, a, k, gone) in [
            (
                "delete",
                Answer::NoAnswer(-1),
                Some("ran past 30000 ms"),
                "deleted - the delete",
            ),
            (
                "archive",
                Answer::Failed("boom".into()),
                None,
                "archived - the archive",
            ),
        ] {
            let mut ctx = Ctx::default();
            ctx.unread.unread.insert("S1", ());
            ctx.recent.at = Some(chrono::Local::now().naive_local());
            let mut ev = events(&p);
            let mut logs = Vec::new();
            let mut e = ended(Follow::Delete("S1".into()), op, a, k);
            e.job.args = json!({ "verb": format!("{op} s:S1"), "row": { "title": "Big chat", "sessionId": "S1" } });
            let r = apply(
                &e,
                &mut ctx,
                &mut ev,
                100,
                &mut || panic!("read"),
                &mut |l| logs.push(l),
            );
            assert!(r.pass_now, "{op}");
            assert_eq!(logs.len(), 1, "{op}: {logs:?}");
            assert!(
                ctx.unread.unread.contains_key("S1") && ctx.recent.at.is_none(),
                "{op}"
            );
            let list = ev.value();
            let said = &list[0];
            assert_eq!(
                (
                    said["kind"].as_str(),
                    said["said"].as_str(),
                    said["tone"].as_str(),
                    said["about"].as_str()
                ),
                (Some("said"), Some(op), Some("warn"), Some("s:S1")),
                "{op}"
            );
            let text = said["text"].as_str().unwrap_or_default();
            assert!(
                text.starts_with("\"Big chat\" may not be ") && text.contains(gone),
                "{text}"
            );
            assert!(text.contains(k.unwrap_or("boom")), "{text}");
            assert_eq!(
                (
                    list[1]["kind"].as_str(),
                    list[1]["icon"].as_str(),
                    list[1]["text"].as_str()
                ),
                (Some("balloon"), Some("Warning"), Some(text)),
                "{op}"
            );
        }
    }

    fn job_of(op: &str, follow: Follow) -> Job {
        Job {
            op: op.into(),
            args: json!({ "verb": op }),
            run: Run::Step,
            follow,
        }
    }

    #[test]
    fn an_answer_a_failure_a_hang_and_bad_json_each_end_and_the_next_goes() {
        let p = data("lane");
        let (sp, ins) = spawn(|i| match i["args"]["verb"].as_str().unwrap() {
            "good" => Plan {
                out: answer(true, json!([])),
                ends: Some(Duration::ZERO),
            },
            "failed" => Plan {
                out: Some(r#"{"v":1,"ok":false,"error":"bad step input"}"#.into()),
                ends: Some(Duration::ZERO),
            },
            "hang" => Plan {
                out: None,
                ends: None,
            },
            _ => Plan {
                out: Some("{ not json".into()),
                ends: Some(Duration::ZERO),
            },
        });
        let mut l = Lanes::new(Some(&kit(sp, Duration::from_millis(150))), "9.9.9", 4242);
        for v in ["good", "failed", "hang", "bad"] {
            l.add(job_of(v, Follow::Config), &p, &mut |e| panic!("{e}"));
        }
        // one at a time, in order
        assert_eq!(ins.borrow().len(), 1);
        let t = Instant::now();
        let all = until(&mut l, &p, 4);
        let ops: Vec<&str> = all.iter().map(|e| e.job.op.as_str()).collect();
        assert_eq!(ops, ["good", "failed", "hang", "bad"]);
        assert!(matches!(
            all[0].done.answer,
            Answer::Ok(Acted { done: true, .. })
        ));
        assert_eq!(all[1].done.answer, Answer::Failed("bad step input".into()));
        assert_eq!(all[2].done.killed.as_deref(), Some("ran past 150 ms"));
        assert_eq!(all[3].done.answer, Answer::NoAnswer(0));
        assert!(t.elapsed() >= Duration::from_millis(150));
        // act steps numbered 1, 4, 7, 10; In as the step reads it; no file left
        let n: Vec<u64> = all.iter().map(|e| u64::from(e.done.n)).collect();
        assert_eq!(n, [1, 4, 7, 10]);
        assert_eq!(
            ins.borrow()[0],
            json!({ "v": 1, "op": "good", "version": "9.9.9", "hostPid": 4242, "args": { "verb": "good" } })
        );
        assert_eq!(std::fs::read_dir(p.core.native_dir()).unwrap().count(), 0);
        assert!(!l.busy());
    }

    /// The lanes polled until `n` steps ended, what they logged kept.
    fn until_logged(
        l: &mut Lanes,
        p: &OverlayPaths,
        n: usize,
        logs: &mut Vec<String>,
    ) -> Vec<Ended> {
        let mut all = Vec::new();
        for _ in 0..400 {
            all.extend(l.poll(p, &mut |s| logs.push(s)));
            if all.len() >= n {
                return all;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("only {} of {n} ended", all.len());
    }

    #[test]
    fn three_kills_in_a_row_stall_the_act_lane_said_once_and_what_waits_is_dropped() {
        let p = data("stall");
        let (sp, ins) = spawn(|i| match i["args"]["verb"].as_str().unwrap() {
            "ok" => Plan {
                out: answer(true, json!([])),
                ends: Some(Duration::ZERO),
            },
            _ => Plan {
                out: None,
                ends: None,
            },
        });
        let mut l = Lanes::new(Some(&kit(sp, Duration::from_millis(150))), "9.9.9", 4242);
        let mut logs = Vec::new();
        for v in ["a", "b", "c", "d"] {
            l.add(job_of(v, Follow::Config), &p, &mut |s| logs.push(s));
        }
        let all = until_logged(&mut l, &p, 3, &mut logs);
        let stall: Vec<bool> = all.iter().map(|e| e.stall).collect();
        assert_eq!(stall, [false, false, true]);
        // the fourth dropped, never launched; the lane free
        assert_eq!(ins.borrow().len(), 3);
        assert!(!l.busy());
        assert_eq!(
            logs,
            [
                "steps: act lane: PowerShell is not starting (3 killed at 150 ms in a row, 0 ms CPU) - Windows may need a restart",
                "panel d: helper step not run - PowerShell is not starting",
            ]
        );
        // only answered jobs, live alerts, look queues and ask answers are
        // handed back
        assert!(l.lost().is_empty());
        // the user told once, in the host's words, a balloon
        let mut ctx = Ctx::default();
        let mut ev = events(&p);
        let mut said = Vec::new();
        for e in &all {
            let r = apply(e, &mut ctx, &mut ev, 1, &mut || panic!("read"), &mut |s| {
                said.push(s)
            });
            assert_eq!(r.pass_now, e.stall);
        }
        assert_eq!(said.len(), 3, "{said:?}");
        let list = ev.value();
        assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
        assert_eq!(list[0]["kind"], "balloon");
        assert_eq!(list[0]["icon"], "Warning");
        assert_eq!(
            list[0]["text"],
            "PowerShell is not starting - c was not done. Windows may need a restart."
        );
        // a new verb while stalled has its one try; one queued behind it is
        // dropped once the try is killed, and nothing more is said
        logs.clear();
        l.add(job_of("e", Follow::Config), &p, &mut |s| logs.push(s));
        l.add(job_of("f", Follow::Config), &p, &mut |s| logs.push(s));
        assert_eq!(ins.borrow().len(), 4);
        let e = until_logged(&mut l, &p, 1, &mut logs);
        assert!(!e[0].stall && e[0].done.killed.is_some());
        assert_eq!(ins.borrow().len(), 4);
        assert_eq!(
            logs,
            ["panel f: helper step not run - PowerShell is not starting"]
        );
        // one that ends on its own ends the stall: what waits runs again
        logs.clear();
        l.add(job_of("ok", Follow::Config), &p, &mut |s| logs.push(s));
        until_logged(&mut l, &p, 1, &mut logs);
        assert_eq!(logs, ["steps: act lane: PowerShell starts again"]);
        logs.clear();
        for v in ["ok", "ok"] {
            l.add(job_of(v, Follow::Config), &p, &mut |s| logs.push(s));
        }
        until_logged(&mut l, &p, 2, &mut logs);
        assert_eq!(ins.borrow().len(), 7);
        assert!(logs.is_empty(), "{logs:?}");
    }

    /// A delete or an archive waits only for the step running and those
    /// before it: the panel already shows it done.
    #[test]
    fn a_delete_goes_ahead_of_the_host_own_jobs() {
        let p = data("delete-first");
        let (sp, _ins) = spawn(|_| Plan {
            out: None,
            ends: None,
        });
        let mut l = Lanes::new(Some(&kit(sp, Duration::from_secs(5))), "9.9.9", 4242);
        let mut logs = Vec::new();
        for (v, f) in [
            ("running", Follow::LookQueue),
            ("c1", Follow::Config),
            ("d1", Follow::Delete("1".into())),
            ("c2", Follow::Config),
            ("d2", Follow::Delete("2".into())),
            // an archive carries the same follow-up, so the same place
            ("a1", Follow::Delete("3".into())),
        ] {
            l.add(job_of(v, f), &p, &mut |s| logs.push(s));
        }
        let order: Vec<&str> = l
            .queue
            .iter()
            .map(|j| j.args["verb"].as_str().unwrap())
            .collect();
        assert_eq!(order, ["d1", "d2", "a1", "c1", "c2"]);
        assert!(logs.is_empty(), "{logs:?}");
    }

    fn native_of(verb: &str, follow: Follow) -> Job {
        Job {
            run: Run::Native(NativeOp::Remove),
            ..job_of(verb, follow)
        }
    }

    /// A native runner that answers done, saying its verb.
    fn saying() -> NativeRunner {
        NativeRunner::new(|_, j| {
            Ok(Acted {
                done: true,
                say: vec![
                    json!({ "kind": "said", "text": j.args["verb"] })
                        .as_object()
                        .unwrap()
                        .clone(),
                ],
                request: Value::Null,
            })
        })
    }

    #[test]
    fn a_native_job_runs_with_no_steps_and_a_step_job_is_not_run() {
        let p = data("native-no-kit");
        let mut l = Lanes::new(None, "9.9.9", 4242).with_native(saying());
        assert!(!l.has_steps());
        let mut logs = Vec::new();
        l.add(native_of("d1", Follow::Delete("1".into())), &p, &mut |s| {
            logs.push(s)
        });
        l.add(job_of("c1", Follow::Config), &p, &mut |s| logs.push(s));
        assert_eq!(logs, ["panel c1: helper step off - no steps here"]);
        let all = until(&mut l, &p, 1);
        assert_eq!(all[0].job.op, "d1");
        assert!(matches!(&all[0].done.answer, Answer::Ok(a) if a.done && a.say.len() == 1));
        assert_eq!(
            (all[0].done.killed.as_deref(), all[0].done.cpu),
            (None, None)
        );
        assert_eq!(all[0].done.op, "d1");
        assert!(!l.busy());
    }

    #[test]
    fn a_native_job_without_its_code_is_dropped_and_logged() {
        let p = data("native-no-code");
        let mut l = Lanes::new(None, "9.9.9", 4242);
        let mut logs = Vec::new();
        l.add(native_of("d1", Follow::Delete("1".into())), &p, &mut |s| {
            logs.push(s)
        });
        assert_eq!(logs, ["panel d1: no native code here"]);
        assert!(!l.busy());
    }

    #[test]
    fn a_native_job_runs_while_the_lane_is_stalled_and_the_steps_waiting_are_dropped() {
        let p = data("native-stall");
        let (sp, ins) = spawn(|_| Plan {
            out: None,
            ends: None,
        });
        let mut l = Lanes::new(Some(&kit(sp, Duration::from_millis(100))), "9.9.9", 4242)
            .with_native(saying());
        let mut logs = Vec::new();
        for v in ["a", "b", "c"] {
            l.add(job_of(v, Follow::Config), &p, &mut |s| logs.push(s));
        }
        until_logged(&mut l, &p, 3, &mut logs);
        assert!(l.act_stalled());
        logs.clear();
        // a step and a native job wait behind the one try a stalled lane
        // gives a new step: the step is dropped, the native job runs
        l.add(job_of("e", Follow::Config), &p, &mut |s| logs.push(s));
        l.add(job_of("f", Follow::Config), &p, &mut |s| logs.push(s));
        l.add(native_of("d1", Follow::Delete("1".into())), &p, &mut |s| {
            logs.push(s)
        });
        let all = until_logged(&mut l, &p, 2, &mut logs);
        let ops: Vec<&str> = all.iter().map(|e| e.job.op.as_str()).collect();
        assert_eq!(ops, ["e", "d1"]);
        assert!(matches!(all[1].done.answer, Answer::Ok(_)) && !all[1].stall);
        assert_eq!(
            logs,
            ["panel f: helper step not run - PowerShell is not starting"]
        );
        assert_eq!(ins.borrow().len(), 4);
        // and with the lane free and stalled, a native job starts at once
        logs.clear();
        l.add(native_of("d2", Follow::Delete("2".into())), &p, &mut |s| {
            logs.push(s)
        });
        let all = until_logged(&mut l, &p, 1, &mut logs);
        assert_eq!(all[0].job.op, "d2");
        assert!(logs.is_empty(), "{logs:?}");
        assert!(l.act_stalled());
    }

    #[test]
    fn a_native_job_waits_behind_a_running_step_and_a_step_behind_it() {
        let p = data("native-serial");
        let (sp, ins) = spawn(|i| match i["args"]["verb"].as_str().unwrap() {
            "slow" => Plan {
                out: answer(true, json!([])),
                ends: Some(Duration::from_millis(60)),
            },
            _ => Plan {
                out: answer(true, json!([])),
                ends: Some(Duration::ZERO),
            },
        });
        let gate = Arc::new(std::sync::Mutex::new(()));
        let held = gate.lock().unwrap();
        let g = gate.clone();
        let r = NativeRunner::new(move |_, _| {
            let _in = g.lock().unwrap();
            Ok(Acted::default())
        });
        let mut l =
            Lanes::new(Some(&kit(sp, Duration::from_secs(5))), "9.9.9", 4242).with_native(r);
        l.add(job_of("slow", Follow::Config), &p, &mut |s| panic!("{s}"));
        l.add(native_of("d1", Follow::Delete("1".into())), &p, &mut |s| {
            panic!("{s}")
        });
        l.add(job_of("after", Follow::LookQueue), &p, &mut |s| {
            panic!("{s}")
        });
        // the delete is queued ahead of the look, behind the running step;
        // the native job is not started while the step runs
        assert_eq!(ins.borrow().len(), 1);
        assert!(l.afield.is_none());
        let first = until(&mut l, &p, 1);
        assert_eq!(first[0].job.op, "slow");
        // now the native job runs, held on its gate: the step waits
        assert!(l.afield.is_some());
        std::thread::sleep(Duration::from_millis(30));
        assert!(l.poll(&p, &mut |s| panic!("{s}")).is_empty());
        assert_eq!(ins.borrow().len(), 1);
        assert!(l.has(|f| *f == Follow::LookQueue));
        drop(held);
        let rest = until(&mut l, &p, 2);
        let ops: Vec<&str> = rest.iter().map(|e| e.job.op.as_str()).collect();
        assert_eq!(ops, ["d1", "after"]);
        assert_eq!(ins.borrow().len(), 2);
    }

    #[test]
    fn native_deletes_keep_the_delete_order() {
        let p = data("native-order");
        let (sp, _ins) = spawn(|_| Plan {
            out: None,
            ends: None,
        });
        let mut l =
            Lanes::new(Some(&kit(sp, Duration::from_secs(5))), "9.9.9", 4242).with_native(saying());
        for (v, f, n) in [
            ("running", Follow::LookQueue, false),
            ("c1", Follow::Config, false),
            ("d1", Follow::Delete("1".into()), true),
            ("c2", Follow::Config, false),
            ("d2", Follow::Delete("2".into()), true),
        ] {
            let j = if n { native_of(v, f) } else { job_of(v, f) };
            l.add(j, &p, &mut |s| panic!("{s}"));
        }
        let order: Vec<&str> = l
            .queue
            .iter()
            .map(|j| j.args["verb"].as_str().unwrap())
            .collect();
        assert_eq!(order, ["d1", "d2", "c1", "c2"]);
    }

    #[test]
    fn a_native_job_that_fails_panics_or_runs_past_its_time_ends_without_an_answer() {
        let p = data("native-ends");
        // the hung job waits on a gate held by the test, not on the clock:
        // its end is the test's, so the lane's time cannot be beaten to it
        let (gate, hold) = mpsc::channel::<()>();
        let hold = std::sync::Mutex::new(hold);
        let r = NativeRunner::new(move |_, j| match j.args["verb"].as_str().unwrap() {
            "err" => Err("no such file".into()),
            "panic" => panic!("boom"),
            _ => {
                let _ = hold.lock().unwrap().recv();
                Ok(Acted::default())
            }
        });
        // the failing jobs have the step's whole time, since a thread that a
        // loaded machine starts late would be past 80 ms before it answered;
        // the hung one has 80 ms, which it can only pass
        let mut quick = Lanes::new(None, "9.9.9", 4242).with_native(r.clone());
        let mut l =
            Lanes::new(None, "9.9.9", 4242).with_native(r.within(Duration::from_millis(80)));
        for v in ["err", "panic"] {
            quick.add(native_of(v, Follow::Delete("1".into())), &p, &mut |s| {
                panic!("{s}")
            });
        }
        l.add(
            native_of("hang", Follow::Delete("1".into())),
            &p,
            &mut |s| panic!("{s}"),
        );
        let mut all = until(&mut quick, &p, 2);
        all.extend(until(&mut l, &p, 1));
        assert_eq!(all[0].done.answer, Answer::Failed("no such file".into()));
        assert_eq!(all[1].done.answer, Answer::Failed("panicked".into()));
        assert_eq!(all[2].done.answer, Answer::NoAnswer(-1));
        assert_eq!(all[2].done.killed.as_deref(), Some("past 0 s"));
        assert!(all.iter().all(|e| !e.stall));
        // the hung job's thread still runs: the lane stays busy until it ends
        assert!(l.busy());
        drop(gate);
        for _ in 0..2000 {
            if !l.busy() {
                break;
            }
            l.poll(&p, &mut |_| {});
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!l.busy());
        // each said as an unfinished delete: the row back, the recent list
        // read again, never a silent end
        let mut ctx = Ctx::default();
        ctx.recent.at = Some(chrono::Local::now().naive_local());
        ctx.recent.list_at = ctx.recent.at;
        let mut ev = events(&p);
        let mut logs = Vec::new();
        for e in &all {
            let r = apply(e, &mut ctx, &mut ev, 1, &mut || panic!("read"), &mut |s| {
                logs.push(s)
            });
            assert!(r.pass_now);
        }
        assert!(ctx.recent.at.is_none() && ctx.recent.list_at.is_none());
        assert!(logs[0].starts_with("panel err: helper step "), "{logs:?}");
        let list = ev.value();
        let said: Vec<&Value> = list
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "said")
            .collect();
        assert_eq!(said.len(), 3, "{list}");
        assert!(said.iter().all(|e| e["tone"] == "warn"));
    }

    /// A delete that ran past its time is ended as failed, but its thread
    /// may still move files: the next delete waits for it, and the wait is
    /// logged once.
    #[test]
    fn a_native_job_abandoned_holds_the_lane_until_its_thread_ends() {
        let p = data("native-abandoned");
        let (gate, hold) = mpsc::channel::<()>();
        let hold = std::sync::Mutex::new(hold);
        let started = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let n = started.clone();
        let r = NativeRunner::new(move |_, j| {
            n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if j.args["verb"] == "hang" {
                let _ = hold.lock().unwrap().recv();
            }
            Ok(Acted::default())
        })
        .within(Duration::from_millis(60));
        let mut l = Lanes::new(None, "9.9.9", 4242).with_native(r);
        let mut logs = Vec::new();
        l.add(
            native_of("hang", Follow::Delete("1".into())),
            &p,
            &mut |s| logs.push(s),
        );
        l.add(
            native_of("next", Follow::Delete("2".into())),
            &p,
            &mut |s| logs.push(s),
        );
        let all = until_logged(&mut l, &p, 1, &mut logs);
        assert_eq!(all[0].done.answer, Answer::NoAnswer(-1));
        // its thread has started (a loaded machine can give up on it
        // before it runs), and the next job has the step's whole time: 60 ms
        // is the hung job's, and is no time to start a thread in
        let t = Instant::now();
        while started.load(std::sync::atomic::Ordering::SeqCst) < 1 {
            assert!(
                t.elapsed() < Duration::from_secs(30),
                "the hung job never started"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        l.native.as_mut().unwrap().limit = STEP_MAX;
        // the next delete is not started while the abandoned one runs
        for _ in 0..10 {
            assert!(l.poll(&p, &mut |s| logs.push(s)).is_empty());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(l.busy());
        assert_eq!(started.load(std::sync::atomic::Ordering::SeqCst), 1);
        let told = logs
            .iter()
            .filter(|s| s.contains("abandoned native job"))
            .count();
        assert_eq!(told, 1, "{logs:?}");
        // it ends: the lane runs the next
        drop(gate);
        let rest = until_logged(&mut l, &p, 1, &mut logs);
        assert_eq!(rest[0].job.args["verb"], "next");
        assert!(
            matches!(rest[0].done.answer, Answer::Ok(_)),
            "{:?}",
            rest[0].done.answer
        );
        assert_eq!(started.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    /// A chat with a prompt queued or running is the PowerShell step's
    /// ([crate::remove::needs_step]): that code drops its auto jobs and
    /// writes the jobs log. Another chat's delete stays native.
    #[test]
    fn a_native_delete_of_a_chat_with_a_queued_prompt_goes_to_the_step() {
        let p = data("native-queued");
        let q = p.core.queue_dir();
        std::fs::create_dir_all(&q).unwrap();
        std::fs::write(
            q.join("j1.json"),
            r#"{"id":"j1","seq":1,"kind":"prompt","state":"queued","sessionId":"S1"}"#,
        )
        .unwrap();
        let (sp, ins) = spawn(|_| Plan {
            out: answer(true, json!([])),
            ends: Some(Duration::ZERO),
        });
        let mut l =
            Lanes::new(Some(&kit(sp, Duration::from_secs(5))), "9.9.9", 4242).with_native(saying());
        l.add(native_of("d1", Follow::Delete("S1".into())), &p, &mut |s| {
            panic!("{s}")
        });
        let all = until(&mut l, &p, 1);
        assert_eq!(ins.borrow().len(), 1);
        assert!(matches!(&all[0].done.answer, Answer::Ok(a) if a.say.is_empty()));
        l.add(native_of("d2", Follow::Delete("S2".into())), &p, &mut |s| {
            panic!("{s}")
        });
        let all = until(&mut l, &p, 1);
        assert_eq!(ins.borrow().len(), 1);
        assert!(matches!(&all[0].done.answer, Answer::Ok(a) if a.say.len() == 1));
    }

    /// Without steps the queued chat's delete cannot run: it is dropped and
    /// logged, as every lost step job is.
    #[test]
    fn a_native_delete_that_needs_the_step_is_dropped_when_there_is_none() {
        let p = data("native-queued-nokit");
        let q = p.core.queue_dir();
        std::fs::create_dir_all(&q).unwrap();
        std::fs::write(
            q.join("j1.json"),
            r#"{"id":"j1","seq":1,"kind":"prompt","state":"running","sessionId":"S1"}"#,
        )
        .unwrap();
        let mut l = Lanes::new(None, "9.9.9", 4242).with_native(saying());
        let mut logs = Vec::new();
        l.add(native_of("d1", Follow::Delete("S1".into())), &p, &mut |s| {
            logs.push(s)
        });
        let _ = l.poll(&p, &mut |s| logs.push(s));
        assert!(!l.busy());
        assert_eq!(logs.len(), 1, "{logs:?}");
    }

    /// A native archive that is done clears the unread dot and has the recent
    /// list read again, as the step's did.
    #[test]
    fn a_native_archive_done_clears_the_unread_dot_and_the_recent_read() {
        let p = data("native-done");
        let mut ctx = Ctx::default();
        ctx.unread.unread.insert("S1", ());
        ctx.recent.at = Some(chrono::Local::now().naive_local());
        let mut ev = events(&p);
        let a = Acted {
            done: true,
            say: vec![],
            request: Value::Null,
        };
        let e = ended(Follow::Delete("S1".into()), "archive", Answer::Ok(a), None);
        let r = apply(&e, &mut ctx, &mut ev, 1, &mut || panic!("read"), &mut |s| {
            panic!("{s}")
        });
        assert!(r.pass_now);
        assert!(!ctx.unread.unread.contains_key("S1") && ctx.recent.at.is_none());
    }

    #[test]
    fn a_launch_that_fails_is_logged_and_the_next_goes() {
        let p = data("launch");
        let n = Rc::new(std::cell::Cell::new(0));
        let seen = n.clone();
        let sp = AnySpawn::new(
            move |_, _, _| {
                seen.set(seen.get() + 1);
                Err(io::Error::other("no such file"))
            },
            || Ok(1),
        );
        let mut l = Lanes::new(Some(&kit(sp, Duration::from_secs(5))), "9.9.9", 4242);
        let mut logs = Vec::new();
        l.add(job_of("crash-on", Follow::Crash), &p, &mut |e| logs.push(e));
        l.add(
            job_of("delete", Follow::Delete(String::new())),
            &p,
            &mut |e| logs.push(e),
        );
        // answered-jobs is native now; the step it falls back on is the lane's
        let step = Job {
            run: Run::Step,
            ..answered_job(vec!["AB".into()])
        };
        l.add(step, &p, &mut |e| logs.push(e));
        let alert = Follow::Alert("s1".into(), "done".into());
        l.add(job_of("live-alert", alert.clone()), &p, &mut |e| {
            logs.push(e)
        });
        assert_eq!(
            logs,
            [
                "settings: helper step did not start (no such file)",
                "panel delete: helper step did not start (no such file)",
                "answered jobs: helper step did not start (no such file)",
                "phone: helper step did not start (no such file)"
            ]
        );
        assert_eq!(n.get(), 4);
        assert!(!l.busy());
        // the answered ids and the alert handed back, once
        assert_eq!(l.lost(), [Follow::Answered(vec!["AB".into()]), alert]);
        assert!(l.lost().is_empty());
    }

    #[test]
    fn a_look_queue_or_ask_answer_dropped_with_no_steps_is_handed_back() {
        // the host forgets the look's guard and puts the ask back for these;
        // a settings job dropped the same way is not handed back
        let p = data("lost-look");
        let mut l = Lanes::new(None, "9.9.9", 4242);
        let mut logs = Vec::new();
        for (verb, f) in [
            ("look-queue", Follow::LookQueue),
            ("ask-go", Follow::AskAnswer),
            ("config", Follow::Config),
        ] {
            let j = Job {
                run: Run::Step,
                ..job_of(verb, f)
            };
            l.add(j, &p, &mut |e| logs.push(e));
        }
        assert_eq!(logs.len(), 3);
        assert_eq!(l.lost(), [Follow::LookQueue, Follow::AskAnswer]);
    }

    #[test]
    fn answered_ids_not_closed_are_held_back_and_the_queue_read_again() {
        let p = data("answered");
        let mut ev = events(&p);
        let ids = vec!["AB".to_string()];
        let mut ctx = Ctx::default();
        answered_sent(&mut ctx, &ids);
        assert_eq!(ctx.queue.closing.get("ab"), Some(&None));
        let before = chrono::Local::now().naive_local();
        for (a, k) in [
            (Answer::Failed("bad step input".into()), None),
            (Answer::NoAnswer(-1), Some("ran past 30000 ms")),
        ] {
            ctx.queue.sig = Some("x".into());
            answered_sent(&mut ctx, &ids);
            let mut logs = Vec::new();
            apply(
                &ended(Follow::Answered(ids.clone()), "answered-jobs", a, k),
                &mut ctx,
                &mut ev,
                1,
                &mut || panic!("read"),
                &mut |l| logs.push(l),
            );
            assert!(
                logs[0].starts_with("answered jobs: helper step "),
                "{logs:?}"
            );
            let again = ctx.queue.closing.get("AB").cloned().flatten().unwrap();
            assert!(again >= before + chrono::Duration::seconds(ANSWERED_AGAIN_S));
            assert_eq!(ctx.queue.sig, None);
        }
        // one that answered, closed or not: forgotten, the queue read again
        ctx.queue.sig = Some("x".into());
        answered_sent(&mut ctx, &ids);
        let ok = Answer::Ok(Acted {
            done: false,
            say: Vec::new(),
            request: Value::Null,
        });
        apply(
            &ended(Follow::Answered(ids.clone()), "answered-jobs", ok, None),
            &mut ctx,
            &mut ev,
            1,
            &mut || panic!("read"),
            &mut |l| panic!("{l}"),
        );
        assert!(!ctx.queue.closing.contains_key("AB"));
        assert_eq!(ctx.queue.sig, None);
    }

    /// A look-queue is the step's only where nothing is written yet and its
    /// inputs will not read: a config.json left as it is, a jobs folder that
    /// cannot be listed (a file stands where it is). A missing config or
    /// folder is the host's own.
    #[test]
    fn a_look_queue_is_the_steps_only_where_its_config_or_jobs_folder_will_not_read() {
        let p = data("lookq-needs");
        let job = look_queue_job(json!({}));
        let zone = chatq_core::time::Zone::Local;
        let env = crate::actions::ActEnv::new(p.core.clone(), Flavour::Desktop, zone);
        let needs = || needs_step(NativeOp::LookQueue, &job, &env);
        assert!(!needs());
        std::fs::write(p.core.config(), r#"{"autoContinue":"on"}"#).unwrap();
        std::fs::create_dir_all(p.core.queue_dir()).unwrap();
        assert!(!needs());
        // a date is the host's own now (a phone's pairedAt kept as written)
        std::fs::write(p.core.config(), r#"{"stamp":"\/Date(1700000000000)\/"}"#).unwrap();
        assert!(!needs());
        // a lone surrogate, which the read repairs
        std::fs::write(p.core.config(), r#"{"stamp":"\ud83dx"}"#).unwrap();
        assert!(needs());
        std::fs::write(p.core.config(), "{ not json").unwrap();
        assert!(needs());
        std::fs::write(p.core.config(), "{}").unwrap();
        std::fs::remove_dir_all(p.core.queue_dir()).unwrap();
        std::fs::write(p.core.queue_dir(), "").unwrap();
        assert!(needs());
        // the job itself is the host's own until the lane finds it so
        assert_eq!(job.run, Run::Native(NativeOp::LookQueue));
    }

    /// A chip is the step's only where the jobs folder cannot be listed (a
    /// file stands where it is): a missing folder, or no config.json, is the
    /// host's own.
    #[test]
    fn a_chip_is_the_steps_only_where_the_jobs_folder_will_not_list() {
        let p = data("chip-needs");
        let job = Job {
            op: "auto-chip".into(),
            args: json!({ "verb": "auto-chip s:S1 dont", "row": null }),
            run: Run::Native(NativeOp::Chip),
            follow: Follow::Chip,
        };
        let zone = chatq_core::time::Zone::Local;
        let env = crate::actions::ActEnv::new(p.core.clone(), Flavour::Desktop, zone);
        let needs = || needs_step(NativeOp::Chip, &job, &env);
        assert!(!needs());
        std::fs::create_dir_all(p.core.queue_dir()).unwrap();
        assert!(!needs());
        std::fs::remove_dir_all(p.core.queue_dir()).unwrap();
        std::fs::write(p.core.queue_dir(), "").unwrap();
        assert!(needs());
    }

    /// Every answer of the reset ask is the host's own, the timer's too; a
    /// continue is the step's only where the jobs folder cannot be listed.
    #[test]
    fn an_asks_continue_is_the_steps_only_where_the_jobs_folder_will_not_list() {
        let p = data("ask-go-needs");
        let home = crate::types::Env {
            fl: Flavour::Desktop,
            zone: chatq_core::time::Zone::Local,
            culture: chatq_core::culture::Culture::invariant(),
            claude_home: p.core.root.clone().into(),
            codex_home: p.core.root.clone().into(),
            copilot_home: p.core.root.clone().into(),
            user_home: p.core.root.clone().into(),
        };
        for source in ["mac", "timer"] {
            let leave = ask_job(false, &[], source, &Value::Null, &home);
            assert_eq!(leave.run, Run::Native(NativeOp::AskAnswer), "{source}");
        }
        let job = ask_job(true, &[], "timer", &Value::Null, &home);
        assert_eq!(job.run, Run::Native(NativeOp::AskGo));
        assert_eq!(job.op, "ask-answer");
        let zone = chatq_core::time::Zone::Local;
        let env = crate::actions::ActEnv::new(p.core.clone(), Flavour::Desktop, zone);
        let needs = || needs_step(NativeOp::AskGo, &job, &env);
        assert!(!needs());
        std::fs::create_dir_all(p.core.queue_dir()).unwrap();
        assert!(!needs());
        std::fs::remove_dir_all(p.core.queue_dir()).unwrap();
        std::fs::write(p.core.queue_dir(), "").unwrap();
        assert!(needs());
    }

    #[test]
    fn a_macs_pwsh_is_looked_for_where_it_installs() {
        let brew = "/opt/homebrew/bin/pwsh";
        assert_eq!(unix_pwsh(&|p| p == brew), brew);
        assert_eq!(unix_pwsh(&|_| true), "/usr/local/bin/pwsh");
        assert_eq!(unix_pwsh(&|_| false), "pwsh");
    }

    #[test]
    fn the_step_powershell_is_the_configs_when_it_is_there() {
        let p = data("ps");
        let exe = Path::new(&p.core.root).join("my-pwsh.exe");
        std::fs::write(&exe, "").unwrap();
        let cfg = p.core.config();
        std::fs::write(
            &cfg,
            json!({ "overlay": { "stepPowerShell": exe.to_string_lossy() } }).to_string(),
        )
        .unwrap();
        assert_eq!(step_ps(&cfg, Flavour::Desktop), exe.to_string_lossy());
        // one not there, or not a full path: passed over
        for set in ["C:\\no\\such\\pwsh.exe", "my-pwsh.exe"] {
            std::fs::write(
                &cfg,
                json!({ "overlay": { "stepPowerShell": set } }).to_string(),
            )
            .unwrap();
            let ps = step_ps(&cfg, Flavour::Desktop);
            assert_ne!(ps, set);
            assert!(
                ps.ends_with("pwsh.exe") || ps.ends_with("powershell.exe") || ps.ends_with("pwsh"),
                "{ps}"
            );
        }
    }
}
