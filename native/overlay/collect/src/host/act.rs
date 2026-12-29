//! The verbs the Rust host acts on itself (SPEC 3.10 "Acting verbs"), each a
//! job in the host's own code answering `{done, say, request}`. One lane, one
//! job at a time, in the order they came but a `delete` or an `archive` ahead
//! of all but those before it (`delete`, `archive`, `reload-answer`,
//! `config`, `crash-on|off`, `auto-*`, `auto-chip`, the answered jobs, the
//! live alerts, the phone extras, and the host's own: the start's, the
//! cut-off look, the reset ask's answer and its phone alert). The panel's
//! `card` is none of them: a thread of its own answers it
//! ([crate::card::worker]). A job runs on its own thread with [STEP_MAX] to
//! answer in; an error or a panic is an answer that failed. One whose inputs
//! will not read is not run, and says why ([refusal]): nothing is written or
//! sent on a guess. What a job said is said again here as the host's own
//! events ([apply]), and what it did is followed up in the pass's state:
//! config.json read again ([super::read_config]), the unread dot and the
//! recent list after a delete or an archive, the answered ask, the switch's
//! reload ([super::verbs::Batch::switch_set]). A job that fails or runs past
//! its time is logged once, and nothing is followed up - nothing waits on it.

use super::events::{Balloon, Events};
use super::says::find_row;
use super::verbs::fold;
use crate::ostep::STEP_MAX;
use crate::types::{Ctx, Env};
use crate::words::text;
use chatq_core::json::{get, truthy};
use chatq_core::step::Answer;
use serde_json::{Map, Value, json};
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// What an acting step answered: its `result`'s `done`, whether the verb
/// was carried out (for its follow-up), and `say`, the events its host
/// state was given, each `{kind, ...}` as an event is added, its
/// `id` and `at` left out. `request`, for the host to act on: null but for
/// `live-alert`'s `{outcome}`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Acted {
    pub done: bool,
    pub say: Vec<Map<String, Value>>,
    pub request: Value,
}

/// What a job's verb is followed up with, once its step says it was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Follow {
    /// the chat's sid, for a delete or an archive: its unread dot gone, the
    /// recent list due again
    Delete(String),
    /// `<pid>:<id>`, the ask answered (`$H.Ctx.ReloadAnswered`)
    Reload(String),
    /// config.json read again
    Config,
    /// the switch set: config.json read again with the next pass
    Auto,
    /// config.json read again
    Crash,
    /// the switch's notice, left for later: nothing
    Notice,
    /// the ids of the jobs the pass found answered in the chat
    /// (found answered in the chat): the queue read again where the step did
    /// not answer, so the next pass finds them again
    Answered(Vec<String>),
    /// the chip's answer acted on: the queue read again, as
    /// the queue's JobsSig is cleared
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
    /// ([crate::lookstep]); the look again once it ends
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

/// What the act lane runs; a job's `op` and `args` are named as the
/// PowerShell host's step had them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    pub run: NativeOp,
    pub follow: Follow,
}

impl Job {
    /// The log word for this verb's failure: the panel verb's
    /// (`panel <word>`), the auto-continue verbs' and the crash switch's.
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
/// on - its first word as written (the panel verb's case-blind switch), which
/// no other case reaches. `archive` is the Rust host's alone: -OnCycle's regex
/// has none. `snap` is this pass's snapshot, where the row is looked for; None
/// for any other verb.
pub fn job(v: &str, snap: Option<&Value>, ctx: &Ctx, env: &Env) -> Option<Job> {
    let l = fold(v);
    // the step compares with config.json as it stands, not with this
    // pass's config: a crash verb queued behind another sees its write, as
    // -OnCycle's second verb sees $ctx.Config the first set
    if l == "crash-on" || l == "crash-off" {
        return Some(Job {
            op: l,
            args: json!({ "verb": v }),
            run: NativeOp::Crash,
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
            (args, Follow::Delete(sid), NativeOp::Remove)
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
                NativeOp::Reload,
            )
        }
        "config" => (json!({ "verb": v }), Follow::Config, NativeOp::Config),
        // this pass's snapshot alone: the PowerShell host looks in the last
        // one's too, for a row gone meanwhile. The host's own code
        // ([crate::autochip])
        "auto-chip" => {
            let row = find_row(snap, key);
            (
                json!({ "verb": v, "row": row, "claudeHome": home }),
                Follow::Chip,
                NativeOp::Chip,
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
        run: NativeOp::Auto,
        follow: Follow::Auto,
    }
}

/// The notice a switch set on while closing left for later, said once no
/// close is on its way, as -OnCycle says it from the `$ctx.AutoSet` it kept
/// (the one-time notice).
pub fn notice_job() -> Job {
    Job {
        op: "auto-notice".into(),
        args: json!({ "verb": "auto-notice" }),
        run: NativeOp::Notice,
        follow: Follow::Notice,
    }
}

/// The jobs a pass found answered in the chat, closed as skipped, each logged
/// by the step.
pub fn answered_job(ids: Vec<String>) -> Job {
    Job {
        op: "answered-jobs".into(),
        args: json!({ "ids": ids }),
        run: NativeOp::Answered,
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
        run: NativeOp::LiveAlert,
        follow: Follow::Alert(c.sid.clone(), c.event.to_string()),
    }
}

/// The phone extras ([super::extras]): the snapshot's usage, and the
/// heads-ups' keys it weighs.
pub fn extras_job(usage: Value, keys: Vec<String>, env: &Env) -> Job {
    Job {
        op: "phone-extras".into(),
        args: json!({ "usage": usage, "claudeHome": env.claude_home.to_string_lossy() }),
        run: NativeOp::Extras,
        follow: Follow::Extras(keys),
    }
}

/// The look's writes to the job store ([crate::lookqueue]), for the
/// `look-queue` op: `args` its candidates ([crate::lookqueue::Candidates::args]),
/// the process table (it finds the live chats as the look did) and the home.
/// The host's own ([crate::lookstep::look_queue]). Everything else, the jobs,
/// the markers and the auto-continue states (for the first continue's
/// balloon), it reads again from disk.
pub fn look_queue_job(args: Value) -> Job {
    Job {
        op: "look-queue".into(),
        args,
        run: NativeOp::LookQueue,
        follow: Follow::LookQueue,
    }
}

/// Your answer to the reset ask, `go` continue else leave, on `keys`;
/// `source` the log's word for who gave it (`mac`, `timer`); `ask` the ask
/// as the pass has it ([crate::ask::Ask::to_step_json], null with none).
/// The host's own either way ([crate::actions::ask_leave],
/// [crate::lookstep::ask_go]).
pub fn ask_job(go: bool, keys: &[String], source: &str, ask: &Value, env: &Env) -> Job {
    Job {
        op: "ask-answer".into(),
        args: json!({
            "answer": if go { "continue" } else { "leave" }, "keys": keys, "source": source,
            "ask": ask, "claudeHome": env.claude_home.to_string_lossy(),
        }),
        run: if go {
            NativeOp::AskGo
        } else {
            NativeOp::AskAnswer
        },
        follow: Follow::AskAnswer,
    }
}

/// The console's Continue on `items` (ask::step_row's rows), `keys` the ones
/// of them the reset ask holds, as its keys, `ask` the ask as for [ask_job]
/// and `restart` whether every one is a chat a window's restart cut off (the
/// words it is said in), `missing` how many keys the console named that the
/// pass no longer has. Done by the host ([crate::lookstep::ask_continue]).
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
        run: NativeOp::Continue,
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
        run: NativeOp::AskPhone,
        follow: Follow::AskPhone(keys),
    }
}

/// The watcher the console's answer asked for (`$H.AskRequest`), followed
/// The watcher the console's answer asked for (`$H.AskRequest`), followed: within the
/// step, its failure said in a balloon.
pub fn watch_job(alive: bool, spawned: bool) -> Job {
    Job {
        op: "ask-watch".into(),
        args: json!({ "alive": alive, "spawned": spawned }),
        run: NativeOp::AskWatch,
        follow: Follow::AskWatch,
    }
}

/// The host's start, as the PowerShell host's: the reply standing, the
/// watcher asked for when it stands, and the switch's notice.
pub fn startup_job(env: &Env) -> Job {
    Job {
        op: "startup".into(),
        args: json!({ "claudeHome": env.claude_home.to_string_lossy() }),
        run: NativeOp::Startup,
        follow: Follow::Startup,
    }
}

/// How long jobs a step did not close wait before they are looked at
/// again. The PowerShell host, closing in its own process, tries again each
/// pass; a step each pass would start a PowerShell each second while it fails,
/// so here it is a minute, as long as a transcript waits to be read again.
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
    pub answer: Answer<Acted>,
    /// why it was given up on: past its time
    pub killed: Option<String>,
    /// not run ([refusal]): whether the panel is to be told why
    pub refused: Option<bool>,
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
/// config.json as the passes read it.
pub fn apply(
    e: &Ended,
    ctx: &mut Ctx,
    events: &mut Events,
    now_ms: i64,
    reread: &mut dyn FnMut() -> Option<Value>,
    log: &mut dyn FnMut(String),
) -> After {
    let a = match &e.answer {
        Answer::Ok(a) => a,
        other => {
            not_answered(ctx, &e.job.follow);
            // refused before it ran: why, in the log and on the panel, once
            if let (Some(tell), Answer::Failed(why)) = (e.refused, other) {
                if tell {
                    log(format!("{}: not done - {why}", e.job.prefix()));
                    events.said_as("note", why, "warn", 20_000, "", now_ms, log);
                }
                return After {
                    pass_now: tell,
                    ..After::default()
                };
            }
            let why = e.killed.clone().or_else(|| other.reason());
            log(format!(
                "{}: not done - {}",
                e.job.prefix(),
                why.as_deref().unwrap_or_default()
            ));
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
    // the live alert's send, so is taken as sent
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

/// A delete or an archive that gave no answer - given up on past [STEP_MAX],
/// or failed - said, never left silent: the panel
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

/// Why a job is not run at all ([refusal]).
pub type RefusalFn = dyn Fn(NativeOp, &Job) -> Option<String> + Send + Sync;

/// What a job runs: the op and the job, the answer, or why there is none.
/// It runs on a thread of its own, so it is `Send`.
pub type NativeFn = dyn Fn(NativeOp, &Job) -> Result<Acted, String> + Send + Sync;

/// The host's code for the jobs: one thread per job, held to a limit
/// ([STEP_MAX]).
#[derive(Clone)]
pub struct NativeRunner {
    run: Arc<NativeFn>,
    /// whether a job is refused, asked as it starts
    refusal: Option<Arc<RefusalFn>>,
    limit: Duration,
}

impl NativeRunner {
    pub fn new(
        run: impl Fn(NativeOp, &Job) -> Result<Acted, String> + Send + Sync + 'static,
    ) -> NativeRunner {
        NativeRunner {
            run: Arc::new(run),
            refusal: None,
            limit: STEP_MAX,
        }
    }

    /// The jobs that are not run ([refusal]).
    pub fn with_refusal(
        mut self,
        f: impl Fn(NativeOp, &Job) -> Option<String> + Send + Sync + 'static,
    ) -> NativeRunner {
        self.refusal = Some(Arc::new(f));
        self
    }

    /// For a test: `f` in the host's own code's place, the refusals kept.
    #[cfg(test)]
    pub fn instead(mut self, f: Arc<NativeFn>) -> NativeRunner {
        self.run = f;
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

/// Why a job is not run, asked as it starts, where nothing has been written
/// yet: what it rests on will not read, so nothing is queued or sent on a
/// guess and no file is written over.
/// - the start's, over config.json, or replies.json or `reply.hours` where a
///   standing is wanted ([crate::actions::startup_unreadable]);
/// - a look-queue's, over config.json or a jobs folder that cannot be listed;
/// - a chip's or a continue's, over that folder;
/// - the reset ask's phone alert, over config.json;
/// - a live alert's and the phone extras', over either (the title a job holds
///   is never passed over for the first prompt, and a heads-up's queued
///   count is read from the folder).
pub fn refusal(op: NativeOp, env: &crate::actions::ActEnv) -> Option<String> {
    let config = || crate::actions::read_cfg(env).is_err();
    let queue = || queue_unlistable(env);
    let why = match op {
        NativeOp::Startup => crate::actions::startup_unreadable(env)?,
        NativeOp::AskPhone | NativeOp::LiveAlert | NativeOp::Extras if config() => {
            "config.json cannot be read - nothing was sent to the phone."
        }
        NativeOp::LiveAlert | NativeOp::Extras if queue() => {
            "the queue folder cannot be listed - nothing was sent to the phone."
        }
        NativeOp::LookQueue if config() => {
            "config.json cannot be read - cut-off chats are not continued."
        }
        // a continue over a folder that reads as no jobs would queue a chat
        // that has one a second time
        NativeOp::LookQueue | NativeOp::Chip | NativeOp::Continue | NativeOp::AskGo if queue() => {
            "the queue folder cannot be listed - nothing was queued."
        }
        _ => return None,
    };
    Some(why.to_string())
}

/// A jobs folder that cannot be listed (one that is not there is no jobs).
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

/// A job on its thread, its answer waited for.
struct Afield {
    job: Job,
    rx: mpsc::Receiver<Answer<Acted>>,
    at: Instant,
    limit: Duration,
    /// not run ([refusal]): whether to say why on the panel
    refused: Option<bool>,
}

/// The act lane, one job at a time.
#[derive(Default)]
pub struct Lanes {
    native: Option<NativeRunner>,
    /// a test's wait for a job's answer ([Lanes::settling])
    settle: Option<Duration>,
    /// the job on its thread; the lane is busy until it ends
    afield: Option<Afield>,
    /// a job given up on whose thread still runs: it may yet move files, so
    /// the lane stays busy until it ends; with whether that was logged
    abandoned: Option<(String, mpsc::Receiver<Answer<Acted>>, bool)>,
    queue: VecDeque<Job>,
    /// the answered-jobs and live-alert jobs dropped or not started: no
    /// end for [apply], so [Lanes::lost] hands them back
    lost: Vec<Job>,
    /// the refusals already said, until the op runs again
    told: std::collections::HashSet<NativeOp>,
}

impl Lanes {
    /// A lane that runs nothing until [Lanes::with_native] gives it the code.
    pub fn new() -> Lanes {
        Lanes::default()
    }

    /// The code the jobs run.
    pub fn with_native(mut self, r: NativeRunner) -> Lanes {
        self.native = Some(r);
        self
    }

    /// For a test: [Lanes::poll] gives a job up to `wait` to answer before it
    /// goes on, so a rig's few passes are a count of the job's ends and not a
    /// race with its thread (a loaded machine starts a thread late). A job
    /// past its own time still ends as past it.
    pub fn settling(mut self, wait: Duration) -> Lanes {
        self.settle = Some(wait);
        self
    }

    /// Nothing runs.
    fn free(&self) -> bool {
        self.afield.is_none() && self.abandoned.is_none()
    }

    /// An abandoned job whose thread ended frees the lane.
    fn reap(&mut self) {
        if self
            .abandoned
            .as_ref()
            .is_some_and(|(_, rx, _)| !matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)))
        {
            self.abandoned = None;
        }
    }

    /// The job would not be run ([refusal]).
    pub fn refuses(&self, j: &Job) -> bool {
        self.native
            .as_ref()
            .and_then(|r| r.refusal.as_ref())
            .is_some_and(|f| f(j.run, j).is_some())
    }

    /// A job for the lane, started at once where it is free.
    pub fn add(&mut self, job: Job, log: &mut dyn FnMut(String)) {
        if matches!(job.follow, Follow::Delete(_)) {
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
        self.pump(log);
    }

    /// The free lane's next job started.
    pub fn pump(&mut self, log: &mut dyn FnMut(String)) {
        self.reap();
        if let Some((prefix, _, told)) = self.abandoned.as_mut()
            && !*told
        {
            *told = true;
            log(format!(
                "{prefix}: an abandoned job still runs - the lane waits for it"
            ));
        }
        while self.free() {
            let Some(j) = self.queue.pop_front() else {
                break;
            };
            let Some(r) = self.native.clone() else {
                log(format!("{}: no code here", j.prefix()));
                lose(&mut self.lost, j);
                continue;
            };
            let (tx, rx) = mpsc::channel();
            let op = j.run;
            let refused = match r.refusal.as_ref().and_then(|f| f(op, &j)) {
                Some(why) => {
                    let _ = tx.send(Answer::Failed(why));
                    // a click is answered each time; what the host does by
                    // itself, pass after pass, is said once
                    let click = matches!(op, NativeOp::Chip | NativeOp::Continue)
                        || (op == NativeOp::AskGo && text(j.args.get("source")) != "timer");
                    Some(self.told.insert(op) || click)
                }
                None => {
                    self.told.remove(&op);
                    let on = j.clone();
                    let run = r.run.clone();
                    std::thread::spawn(move || {
                        // a panic is an answer that failed, not a thread
                        // lost with the lane waiting on it
                        let a = match catch_unwind(AssertUnwindSafe(|| run(op, &on))) {
                            Ok(Ok(a)) => Answer::Ok(a),
                            Ok(Err(e)) => Answer::Failed(e),
                            Err(_) => Answer::Failed("panicked".into()),
                        };
                        let _ = tx.send(a);
                    });
                    None
                }
            };
            self.afield = Some(Afield {
                job: j,
                rx,
                at: Instant::now(),
                limit: r.limit,
                refused,
            });
        }
    }

    /// The jobs that ended since the last look, a job past its time left
    /// behind on its thread; then the free lane's next job started.
    pub fn poll(&mut self, log: &mut dyn FnMut(String)) -> Vec<Ended> {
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
                        job: n.job.clone(),
                        answer,
                        killed,
                        refused: n.refused,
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
        self.pump(log);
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
        self.afield.as_ref().is_some_and(|n| f(&n.job.follow))
            || self.queue.iter().any(|j| f(&j.follow))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::OverlayPaths;
    use crate::types::{JobView, ReloadAsk, TextEntry};
    use chatq_core::time::Flavour;

    fn data(name: &str) -> OverlayPaths {
        let d = super::super::test_data().join("collect-act").join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data").join("native")).unwrap();
        OverlayPaths::from_data(d.join("data").to_str().unwrap())
    }

    /// The lane's ends until there are `n`, waited for as the lane settles.
    fn until(l: &mut Lanes, n: usize) -> Vec<Ended> {
        let mut all = Vec::new();
        let t = Instant::now();
        while all.len() < n {
            assert!(t.elapsed() < Duration::from_secs(30), "{} ended", all.len());
            all.extend(l.poll(&mut |_| {}));
            std::thread::sleep(Duration::from_millis(5));
        }
        all
    }

    fn events(p: &OverlayPaths) -> Events {
        Events::new(p.events(), 7)
    }

    fn ended(follow: Follow, op: &str, answer: Answer<Acted>, killed: Option<&str>) -> Ended {
        Ended {
            job: Job {
                op: op.into(),
                args: Value::Null,
                run: NativeOp::Config,
                follow,
            },
            answer,
            killed: killed.map(String::from),
            refused: None,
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
        assert_eq!(j.run, NativeOp::Chip);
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
        assert_eq!(said, ["phone: not done - failed: boom"]);
        assert_eq!(ctx.alerts.memory("s1"), Some((false, vec!["done"])));
    }

    #[test]
    fn a_jobs_answer_is_said_and_followed_up() {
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
            Answer::Ok(Acted {
                done,
                say: say
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|e| e.as_object().cloned())
                    .collect(),
                request: Value::Null,
            })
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
            (Follow::Auto, "auto-on", Answer::Failed("boom".into()), None),
            (Follow::Crash, "crash-on", Answer::NoAnswer(0), None),
            (
                Follow::Config,
                "config",
                Answer::NoAnswer(-1),
                Some("past 30 s"),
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
                "auto-continue: not done - failed: boom",
                "settings: not done - exited 0 with no answer",
                "panel config: not done - past 30 s",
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

    fn job_of(verb: &str, follow: Follow) -> Job {
        Job {
            op: verb.into(),
            args: json!({ "verb": verb }),
            run: NativeOp::Remove,
            follow,
        }
    }

    fn until_logged(l: &mut Lanes, n: usize, logs: &mut Vec<String>) -> Vec<Ended> {
        let mut all = Vec::new();
        let t = Instant::now();
        while all.len() < n {
            assert!(t.elapsed() < Duration::from_secs(30), "{} ended", all.len());
            all.extend(l.poll(&mut |s| logs.push(s)));
            std::thread::sleep(Duration::from_millis(5));
        }
        all
    }

    #[test]
    fn a_delete_goes_ahead_of_the_host_own_jobs() {
        // the first job waits on a gate, so what is behind it waits
        let (gate, hold) = mpsc::channel::<()>();
        let hold = std::sync::Mutex::new(hold);
        let mut l = Lanes::new().with_native(NativeRunner::new(move |_, _| {
            let _ = hold.lock().unwrap().recv();
            Ok(Acted::default())
        }));
        for (v, f) in [
            ("running", Follow::LookQueue),
            ("c1", Follow::Config),
            ("d1", Follow::Delete("1".into())),
            ("c2", Follow::Config),
            ("d2", Follow::Delete("2".into())),
            // an archive carries the same follow-up, so the same place
            ("a1", Follow::Delete("3".into())),
        ] {
            l.add(job_of(v, f), &mut |s| panic!("{s}"));
        }
        let order: Vec<&str> = l
            .queue
            .iter()
            .map(|j| j.args["verb"].as_str().unwrap())
            .collect();
        assert_eq!(order, ["d1", "d2", "a1", "c1", "c2"]);
        drop(gate);
    }

    #[test]
    fn a_job_without_its_code_is_dropped_and_logged_and_some_are_handed_back() {
        // the host forgets the look's guard, puts the ask back, holds the
        // answered ids and offers the alert again for these; a settings job
        // dropped the same way is not handed back
        let mut l = Lanes::new();
        let mut logs = Vec::new();
        let alert = Follow::Alert("s1".into(), "done".into());
        for (verb, f) in [
            ("look-queue", Follow::LookQueue),
            ("ask-go", Follow::AskAnswer),
            ("config", Follow::Config),
            ("live-alert", alert.clone()),
        ] {
            l.add(job_of(verb, f), &mut |e| logs.push(e));
        }
        assert_eq!(logs.len(), 4);
        assert_eq!(logs[2], "panel config: no code here");
        assert!(!l.busy());
        assert_eq!(l.lost(), [Follow::LookQueue, Follow::AskAnswer, alert]);
        assert!(l.lost().is_empty());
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
        let mut quick = Lanes::new().with_native(r.clone());
        let mut l = Lanes::new().with_native(r.within(Duration::from_millis(80)));
        for v in ["err", "panic"] {
            quick.add(job_of(v, Follow::Delete("1".into())), &mut |s| {
                panic!("{s}")
            });
        }
        l.add(job_of("hang", Follow::Delete("1".into())), &mut |s| {
            panic!("{s}")
        });
        let mut all = until(&mut quick, 2);
        all.extend(until(&mut l, 1));
        assert_eq!(all[0].answer, Answer::Failed("no such file".into()));
        assert_eq!(all[1].answer, Answer::Failed("panicked".into()));
        assert_eq!(all[2].answer, Answer::NoAnswer(-1));
        assert_eq!(all[2].killed.as_deref(), Some("past 0 s"));
        // the hung job's thread still runs: the lane stays busy until it ends
        assert!(l.busy());
        drop(gate);
        for _ in 0..2000 {
            if !l.busy() {
                break;
            }
            l.poll(&mut |_| {});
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
        assert!(logs[0].starts_with("panel err: not done - "), "{logs:?}");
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
        let mut l = Lanes::new().with_native(r);
        let mut logs = Vec::new();
        l.add(job_of("hang", Follow::Delete("1".into())), &mut |s| {
            logs.push(s)
        });
        l.add(job_of("next", Follow::Delete("2".into())), &mut |s| {
            logs.push(s)
        });
        let all = until_logged(&mut l, 1, &mut logs);
        assert_eq!(all[0].answer, Answer::NoAnswer(-1));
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
            assert!(l.poll(&mut |s| logs.push(s)).is_empty());
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(l.busy());
        assert_eq!(started.load(std::sync::atomic::Ordering::SeqCst), 1);
        let told = logs.iter().filter(|s| s.contains("abandoned job")).count();
        assert_eq!(told, 1, "{logs:?}");
        // it ends: the lane runs the next
        drop(gate);
        let rest = until_logged(&mut l, 1, &mut logs);
        assert_eq!(rest[0].job.args["verb"], "next");
        assert!(
            matches!(rest[0].answer, Answer::Ok(_)),
            "{:?}",
            rest[0].answer
        );
        assert_eq!(started.load(std::sync::atomic::Ordering::SeqCst), 2);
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
                logs[0].starts_with("answered jobs: not done - "),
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

    fn act_env(p: &OverlayPaths) -> crate::actions::ActEnv {
        let zone = chatq_core::time::Zone::Local;
        crate::actions::ActEnv::new(p.core.clone(), Flavour::Desktop, zone)
    }

    /// Nothing is written and nothing sent on a guess: a config.json left as
    /// it is, a jobs folder that cannot be listed (a file stands where it
    /// is). A missing config or folder is no reason.
    #[test]
    fn a_job_is_refused_only_where_what_it_rests_on_will_not_read() {
        let p = data("refusal");
        let env = act_env(&p);
        let why = |op| refusal(op, &env);
        let sends = [NativeOp::AskPhone, NativeOp::LiveAlert, NativeOp::Extras];
        let queues = [
            NativeOp::LookQueue,
            NativeOp::Chip,
            NativeOp::Continue,
            NativeOp::AskGo,
        ];
        let all = sends.into_iter().chain(queues);
        for op in all.clone() {
            assert_eq!(why(op), None, "{op:?}");
        }
        // a date is the host's own (a phone's pairedAt kept as written)
        std::fs::write(p.core.config(), r#"{"stamp":"\/Date(1700000000000)\/"}"#).unwrap();
        std::fs::create_dir_all(p.core.queue_dir()).unwrap();
        for op in all.clone() {
            assert_eq!(why(op), None, "{op:?}");
        }
        // a lone surrogate, which the read repairs; and no JSON
        for bad in [r#"{"stamp":"\ud83dx"}"#, "{ not json"] {
            std::fs::write(p.core.config(), bad).unwrap();
            for op in sends {
                assert_eq!(
                    why(op).unwrap(),
                    "config.json cannot be read - nothing was sent to the phone."
                );
            }
            assert_eq!(
                why(NativeOp::LookQueue).unwrap(),
                "config.json cannot be read - cut-off chats are not continued."
            );
            assert_eq!(why(NativeOp::Config), None);
        }
        std::fs::write(p.core.config(), "{}").unwrap();
        std::fs::remove_dir_all(p.core.queue_dir()).unwrap();
        std::fs::write(p.core.queue_dir(), "").unwrap();
        for op in queues {
            assert_eq!(
                why(op).unwrap(),
                "the queue folder cannot be listed - nothing was queued."
            );
        }
        for op in [NativeOp::LiveAlert, NativeOp::Extras] {
            assert_eq!(
                why(op).unwrap(),
                "the queue folder cannot be listed - nothing was sent to the phone."
            );
        }
        assert_eq!(why(NativeOp::AskPhone), None);
    }

    /// What the host does by itself is said once while it goes on being
    /// refused; a click is answered each time; a run in between has the next
    /// refusal said again.
    #[test]
    fn a_refused_job_is_not_run_and_is_said_once_but_a_click_every_time() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
        let p = data("refused");
        let refuse = Arc::new(AtomicBool::new(true));
        let now = refuse.clone();
        let ran = Arc::new(AtomicUsize::new(0));
        let n = ran.clone();
        let r = NativeRunner::new(move |_, _| {
            n.fetch_add(1, SeqCst);
            Ok(Acted::default())
        })
        .with_refusal(move |_, _| now.load(SeqCst).then(|| "it will not read.".to_string()));
        let mut l = Lanes::new()
            .with_native(r)
            .settling(Duration::from_secs(10));
        let mut ctx = Ctx::default();
        let mut ev = events(&p);
        let mut logs = Vec::new();
        let mut go = |op: NativeOp, f: Follow, source: &str, logs: &mut Vec<String>| {
            let j = Job {
                op: "x".into(),
                args: json!({ "source": source }),
                run: op,
                follow: f,
            };
            assert_eq!(l.refuses(&j), refuse.load(SeqCst));
            l.add(j, &mut |s| logs.push(s));
            for e in until(&mut l, 1) {
                apply(&e, &mut ctx, &mut ev, 1, &mut || panic!("read"), &mut |s| {
                    logs.push(s)
                });
            }
        };
        for _ in 0..2 {
            go(NativeOp::LookQueue, Follow::LookQueue, "", &mut logs);
        }
        assert_eq!(logs, ["cut off: not done - it will not read."]);
        for _ in 0..2 {
            go(NativeOp::Chip, Follow::Chip, "", &mut logs);
            go(NativeOp::AskGo, Follow::AskAnswer, "mac", &mut logs);
        }
        // four clicks, each said
        assert_eq!(logs.len(), 5, "{logs:?}");
        // the timer's is no click, and its op was said
        for _ in 0..2 {
            go(NativeOp::AskGo, Follow::AskAnswer, "timer", &mut logs);
        }
        assert_eq!(logs.len(), 5, "{logs:?}");
        assert_eq!(ran.load(SeqCst), 0);
        refuse.store(false, SeqCst);
        go(NativeOp::LookQueue, Follow::LookQueue, "", &mut logs);
        refuse.store(true, SeqCst);
        go(NativeOp::LookQueue, Follow::LookQueue, "", &mut logs);
        assert_eq!(logs.len(), 6, "{logs:?}");
        assert_eq!(ran.load(SeqCst), 1);
    }
}
