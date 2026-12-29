//! A job for a chat from the phone, as a prompt's or a continue's, and the
//! acts around it: the reply's `prompt` and the board's `send`, `continue` and
//! `new`. And a finished job queued again, the reply's `retry` and `allow`
//! ([plan_requeue]). The board's `now`,
//! `skip`, `stop`, `retry` and `allow` are [plan_job_act]'s. Vectors:
//! native/vectors/phone-job.json, reply-receive.json and compose-receive.json.
//! native/vectors/phone-job.json, reply-receive.json and compose-receive.json.
//!
//! All of it is planned before the message is saved: [plan_reply],
//! [plan_send], [plan_continue], [plan_new_chat] and [plan_requeue] write
//! nothing, and what they refuse comes back with the words that say why. A
//! message once saved is not planned again, or its job could be made twice; a
//! job that then does not write is said as such ([ReplyPlan::run],
//! [BoardPlan::run], [RequeuePlan::run]).

use crate::askhook::config::{KEEP, mode_rank};
use crate::askpending::pending_ask;
use crate::attachsync::Attach;
use crate::autoscan::Env;
use crate::autoscan::marks::new_marker;
use crate::autoscan::row::row_by_id;
use crate::autostreak::cut_key;
use crate::board::read_prompt;
use crate::codexinfo::{chat_info, sandbox_rank, sandbox_sticks};
use crate::culture::Culture;
use crate::fsx::{Folder, write_ascii_line};
use crate::jobedit::{Stopped, set_first, stop_run};
use crate::jobs::{
    self, Updated, Written, find_exact, get_jobs, ps_int, read_jobs, set_prop, state_in,
};
use crate::jobstore::{
    Created, Info, Kind, NewChat, NewChatErr, NewJob, NewRow, blank_controls, check_new_chat_job,
    create_job, create_new_chat_job, refusal,
};
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::movedon::{Moved, Shown, Why, moved_on, ms_of};
use crate::paths::Paths;
use crate::replyacts::{
    Requeue, SKIP_FROM, SKIP_WHY, answered_say, gone_say, job_label, live_job, live_refused_say,
    moved_say, requeue_check, skip_check, skip_result, stop_check, stop_done_say, typed_say,
};
use crate::replystate::{AlertEntry, Pick};
use crate::requeue::{self, Judged, Known, Reset};
use crate::runlaunch::{codex_run_sandbox, convert_codex_sandbox};
use crate::time::{Flavour, Instant, Zone, stamp_utc};
use crate::transcript::{last_turn, net_trim};
use serde_json::{Value, json};
use std::io;
use std::path::Path;

/// The most a text from the phone may be, in UTF-16 units.
const MOST: usize = 8000;

/// What a phone job is made from.
pub struct Ask<'a> {
    /// what the text was: `message`, or an alert's `reply`
    pub noun: &'static str,
    pub row: &'a NewRow,
    /// [Kind::Continue] sends its own words: `text` is then empty
    pub kind: Kind,
    pub text: &'a str,
    /// `reply.maxMode`; `keep` or empty is no cap
    pub cap: &'a str,
    /// the mode to start from in place of the chat's own; empty for none
    pub mode: &'a str,
    /// the chat's own wins when it ranks lower than `mode`
    pub own_if_lower: bool,
    /// `-JobHome`: None where it is left out, and the environment's is taken;
    /// Some(None) for the default one
    pub home: Option<Option<String>>,
}

/// A job checked and not yet written. Its text is the phone's: no Debug.
pub struct Plan {
    row: NewRow,
    info: Info,
    kind: Kind,
    text: String,
    mode: String,
    home: Option<String>,
    /// the words about the mode, for the answer
    pub note: String,
}

impl Plan {
    fn new_job(&self) -> NewJob<'_> {
        NewJob {
            row: &self.row,
            info: &self.info,
            kind: self.kind,
            prompt: &self.text,
            rule: "phone",
            // text from the phone: nobody at the PC chose a file
            no_links: true,
            set: Vec::new(),
            log_note: None,
            home: self.home.as_deref(),
            mode: Some(self.mode.as_str()).filter(|m| !m.is_empty()),
            model: None,
        }
    }

    /// The job written ([create_job]). Err is why nothing was queued.
    pub fn make(
        &self,
        p: &Paths,
        fl: Flavour,
        zone: Zone,
        now: Instant,
    ) -> Result<Created, String> {
        create_job(p, &self.new_job(), fl, zone, now)
    }
}

/// What [limit_phone_mode] came to.
pub(crate) struct Limited {
    pub(crate) mode: String,
    pub(crate) capped: bool,
}

/// `mode` where it is within the cap, always under `keep` (no cap given is
/// keep), else the cap. Copilot CLI has no flag for most caps, so there a
/// capped mode is `plan` under a plan cap, else `default`; `provider` is empty
/// for allow, which is Claude's.
pub(crate) fn limit_phone_mode(mode: &str, cap: &str, provider: &str) -> Limited {
    let cap = if cap.is_empty() { KEEP } else { cap };
    if mode_rank(mode) <= mode_rank(cap) {
        return Limited {
            mode: mode.to_string(),
            capped: false,
        };
    }
    let other = ieq(provider, "copilotcli") && cap != "plan";
    Limited {
        mode: if other { "default" } else { cap }.to_string(),
        capped: true,
    }
}

/// May a Codex job from the phone keep this sandbox?
pub(crate) fn phone_sandbox_ok(sandbox: &str, cap: &str) -> bool {
    sandbox.is_empty()
        || cap.is_empty()
        || cap == KEEP
        || ["read-only", "workspace-write"]
            .iter()
            .any(|s| ieq(sandbox, s))
}

/// Did the chat or its job move on, as a reply asks it for a prompt (`loose`:
/// its job may run on), a retry or an allow: the chat's transcript is the
/// job's, else the alert's, found again by the chat's id where it is gone.
/// None where this cannot tell.
fn moved_since(
    p: &Paths,
    env: &Env,
    entry: &AlertEntry,
    job: Option<&Value>,
    loose: bool,
    now: Instant,
) -> Option<Moved> {
    let held = |v: &Option<String>| v.clone().unwrap_or_default();
    let field = |n: &str| to_ps_string(get(job, n));
    let sid = held(&entry.session_id);
    let provider = held(&entry.provider);
    let mut path = Some(field("path"))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| held(&entry.path));
    if !sid.is_empty()
        && (path.is_empty() || !Path::new(&path).is_file())
        && let Some(row) = row_by_id(p, env, &sid, &provider, &path, &held(&entry.cwd))
    {
        path = row.path;
    }
    let shown = Shown {
        job,
        mark: entry.mark.as_deref().unwrap_or(""),
        since: entry.seen.or(entry.at),
        since_len: entry.len,
        path: &path,
        provider: &job.map_or_else(|| provider.clone(), |_| field("provider")),
        session_id: &sid,
        loose,
        job_only: false,
    };
    moved_on(p, &shown, env.fl, env.zone, now)
}

/// A retry or an allow, planned: what is to be said, and what is to be written
/// first.
#[derive(Debug)]
pub enum RequeuePlan {
    /// words only; `moved` where the chat or the job went on at the PC
    Say { say: String, moved: bool },
    /// the job was answered in its chat: closed, as the overlay would close
    /// it, then said
    Close { id: String, say: String },
    /// queued again in `mode` (empty: its own), and `say`; `act` is the
    /// phone's word for it
    Go {
        id: String,
        act: String,
        kind: Requeue,
        mode: String,
        known: Known,
        say: String,
    },
}

/// What [RequeuePlan::run] came to.
#[derive(Clone, Debug, PartialEq)]
pub struct Requeued {
    pub say: String,
    pub moved: bool,
}

/// The reply's `retry` and `allow` up to their write, in this order: a chat
/// you run yourself is refused, a chat or job that went on at the PC since
/// the alert does nothing, then the job's own refusals, the mode under the
/// cap, and [requeue::judge]. `name` is the act as the phone sent it. Nothing
/// of the message picks the job or the mode. Where this PC cannot judge it,
/// the words say so.
pub fn plan_requeue(
    p: &Paths,
    entry: &AlertEntry,
    act: Requeue,
    name: &str,
    cap: &str,
    env: &Env,
    now: Instant,
) -> RequeuePlan {
    let (fl, zone) = (env.fl, env.zone);
    let say = |say: String| RequeuePlan::Say { say, moved: false };
    let unable = |why: &str| say(cannot(&name.to_ascii_lowercase(), why));
    if entry.live {
        return say(live_refused_say(name));
    }
    let jobs = get_jobs(&p.queue_dir(), fl, zone);
    let job = entry
        .job_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .and_then(|id| find_exact(&jobs, id));
    let Some(moved) = moved_since(p, env, entry, job, false, now) else {
        return unable("the job or its chat cannot be read");
    };
    if let Some(why) = moved.why {
        let said = match (why, job) {
            (Why::Answered, Some(job)) => {
                // the write would fail with no history, so it never says the
                // job is closed
                if get(Some(job), "history").is_none() {
                    return unable(NO_HISTORY);
                }
                return RequeuePlan::Close {
                    id: to_ps_string(get(Some(job), "id")),
                    say: answered_say(job, name),
                };
            }
            (Why::Job, Some(job)) => moved_say(job, name),
            _ => typed_say(job, entry, name),
        };
        return RequeuePlan::Say {
            say: said,
            moved: true,
        };
    }
    let label = job_label(job, entry);
    if let Err(why) = requeue_check(act, job, &label) {
        return say(why);
    }
    // requeue_check refuses no job
    let Some(job) = job else {
        return say(gone_say(&label, act));
    };
    match requeue_on(p, job, act, cap, env, now) {
        Some(Ok(go)) => RequeuePlan::Go {
            id: go.id,
            act: name.to_string(),
            kind: act,
            mode: go.mode,
            say: go.say,
            known: go.known,
        },
        Some(Err(why)) => say(why),
        None if get(Some(job), "history").is_none() => unable(NO_HISTORY),
        None => unable(UNJUDGED),
    }
}

/// A job's state cannot be set with no history.
const NO_HISTORY: &str = "the job's file has no history";

/// What [requeue::judge] leaves unjudged.
const UNJUDGED: &str = "its prompt, chat or sandbox cannot be read";

/// A retry or an allow to be written: the job, the mode it is queued again in
/// (empty: its own), and the words once it is.
#[derive(Debug)]
struct Requeueing {
    id: String,
    mode: String,
    say: String,
    known: Known,
}

/// A job queued again, from `job`, found in a state the act
/// takes, up to its write: the mode under `cap`, [requeue::judge] and the
/// words, the alert's reply and the board's alike. Err is the queue's
/// refusal; None where this PC cannot judge it.
fn requeue_on(
    p: &Paths,
    job: &Value,
    act: Requeue,
    cap: &str,
    env: &Env,
    now: Instant,
) -> Option<Result<Requeueing, String>> {
    let field = |n: &str| to_ps_string(get(Some(job), n));
    // the job's mode, else the one it had when queued
    let own = if truthy(get(Some(job), "mode")) {
        field("mode")
    } else {
        field("modeAtQueue")
    };
    // the words after `(continue|full prompt)`, and what stands before them
    let (mode, within, note) = match act {
        Requeue::Allow => {
            // up to acceptEdits when below it, and whatever it was, never
            // above the cap
            let want = if mode_rank(&own) < mode_rank("acceptEdits") {
                "acceptEdits"
            } else {
                &own
            };
            let lim = limit_phone_mode(want, cap, "");
            let mode = if lim.mode == own {
                String::new()
            } else {
                lim.mode.clone()
            };
            let note = if lim.capped {
                " - the phone's limit".to_string()
            } else {
                String::new()
            };
            (mode, format!(" in {}", lim.mode), note)
        }
        Requeue::Retry if ieq(&field("provider"), "codex") => {
            // the cap set as the job's own pick, its chat's left as it is on
            // the job; the run then leaves the chat in it (spike S11)
            let (mut mode, mut note) = (String::new(), String::new());
            if !phone_sandbox_ok(codex_run_sandbox(job).sandbox, cap) {
                mode = "workspace-write".into();
                note = " - runs in workspace-write, the phone's limit".into();
                if sandbox_sticks(convert_codex_sandbox(&field("sandbox")).0, &mode) {
                    note.push_str(" - and the chat keeps it for later jobs");
                }
            }
            (mode, String::new(), note)
        }
        Requeue::Retry => {
            let lim = limit_phone_mode(&own, cap, &field("provider"));
            if lim.capped {
                let note = format!(" - runs in {}, the phone's limit", lim.mode);
                (lim.mode, String::new(), note)
            } else {
                (String::new(), String::new(), String::new())
            }
        }
    };
    let env = requeue::Env {
        p,
        fl: env.fl,
        zone: env.zone,
        now,
    };
    let landed = match requeue::judge(&env, job, &mode) {
        Judged::Landed(landed) => landed,
        Judged::Refused(why) => return Some(Err(why)),
        Judged::Step => return None,
    };
    let goes = if landed { "continue" } else { "full prompt" };
    Some(Ok(Requeueing {
        id: field("id"),
        mode,
        say: format!("#{} queued again{within} ({goes}){note}", field("seq")),
        known: Known {
            job: job.clone(),
            landed,
        },
    }))
}

impl RequeuePlan {
    /// The rest of the branch, once the message is saved: the one write, and
    /// the words. A job that changed since the plan is not written, and said
    /// as it is now. Err where the file would not write.
    pub fn run(
        &self,
        p: &Paths,
        entry: &AlertEntry,
        fl: Flavour,
        zone: Zone,
        now: Instant,
    ) -> io::Result<Requeued> {
        let done = |say: &str, moved| {
            Ok(Requeued {
                say: say.to_string(),
                moved,
            })
        };
        match self {
            RequeuePlan::Say { say, moved } => done(say, *moved),
            RequeuePlan::Close { id, say } => {
                const ANSWERED: &str = "answered in the chat";
                let result = json!({"kind": "skipped", "reason": ANSWERED});
                let to = (&["needs-input"][..], "skipped", ANSWERED);
                // one that left needs-input meanwhile is left as it is
                jobs::finish_job(p, id, to, result, (fl, now, Some(zone)))?;
                done(say, true)
            }
            RequeuePlan::Go {
                id,
                act,
                kind,
                mode,
                known,
                say,
            } => {
                let env = requeue::Env { p, fl, zone, now };
                if let Reset::Queued(_) = requeue::reset_job(&env, id, mode, Some(known))? {
                    return done(say, false);
                }
                let jobs = get_jobs(&p.queue_dir(), fl, zone);
                match find_exact(&jobs, id) {
                    Some(job) if *job != known.job => done(&moved_say(job, act), true),
                    None if !jobs
                        .iter()
                        .any(|j| ieq(&to_ps_string(get(Some(j), "id")), id)) =>
                    {
                        done(&gone_say(&job_label(Some(&known.job), entry), *kind), false)
                    }
                    // a second file of the same id, come since the plan
                    _ => done(
                        &format!(
                            "#{} could not be queued again - nothing done",
                            to_ps_string(get(Some(&known.job), "seq"))
                        ),
                        false,
                    ),
                }
            }
        }
    }
}

/// What a board's job act does once the message is saved.
#[derive(Debug)]
enum JobDo {
    /// refused: the words only
    Refuse(String),
    /// the job was answered in its chat: closed, then said
    Close(String),
    Now,
    Skip,
    Stop,
    Requeue(Box<Requeueing>),
}

/// A board's `now`, `skip`, `stop`, `retry` or `allow`, planned.
#[derive(Debug)]
pub struct JobActPlan {
    /// the job the handle was made for, as it was judged
    job: Option<Value>,
    /// the handle's `#n`
    seq: i32,
    /// the act as the phone sent it
    act: String,
    does: JobDo,
}

/// What [JobActPlan::run] came to.
#[derive(Debug)]
pub struct JobActed {
    pub ok: bool,
    pub say: String,
    /// the job the push is about, whose `seq` the ack names: of a refusal too
    pub job: Option<Value>,
    /// a line for the debug log
    pub trouble: Option<String>,
}

fn now_say(job: &Value) -> String {
    format!(
        "#{} is {} now - the list is out of date, refresh it",
        to_ps_string(get(Some(job), "seq")),
        to_ps_string(get(Some(job), "state"))
    )
}

fn not_queued(job: &Value) -> String {
    format!(
        "#{} is {} - send now is for a queued job",
        to_ps_string(get(Some(job), "seq")),
        to_ps_string(get(Some(job), "state"))
    )
}

/// A board's job act up to its write, on the job of
/// the handle `pick`: found by its id and `#n`, not gone on since the board
/// showed it ([moved_on]; `now`, `skip` and `stop` read no transcript), then
/// the act's own state check, in the board's words. `act` is as the phone
/// sent it; `cap` is `reply.maxMode`. A job this cannot judge, or whose write
/// would fail, is refused with why.
pub fn plan_job_act(
    p: &Paths,
    pick: &Pick,
    act: &str,
    cap: &str,
    env: &Env,
    now: Instant,
) -> JobActPlan {
    let (fl, zone) = (env.fl, env.zone);
    let seq = pick.seq.unwrap_or(0);
    let jobs = get_jobs(&p.queue_dir(), fl, zone);
    let mut job = find_exact(&jobs, pick.job_id.as_deref().unwrap_or(""));
    // never another under its id; a `#n` that is no number is none
    if job.is_some_and(|j| ps_int(get(Some(j), "seq"), fl) != Some(seq)) {
        job = None;
    }
    let plan = |job: Option<&Value>, does| JobActPlan {
        job: job.cloned(),
        seq,
        act: act.to_string(),
        does,
    };
    let Some(job) = job else {
        let say = format!("#{seq} is gone - nothing to {act}");
        return plan(None, JobDo::Refuse(say));
    };
    let field = |n: &str| to_ps_string(get(Some(job), n));
    let is = |a: &str| ieq(act, a);
    let (path, provider) = (field("path"), field("provider"));
    let shown = Shown {
        job: Some(job),
        mark: pick.mark.as_deref().unwrap_or(""),
        since: pick.at,
        since_len: pick.len,
        path: &path,
        provider: &provider,
        session_id: "",
        loose: false,
        job_only: is("now") || is("skip") || is("stop"),
    };
    let n = field("seq");
    let refuse = |say: String| plan(Some(job), JobDo::Refuse(say));
    let cannot_act = |why: &str| refuse(cannot(&act.to_ascii_lowercase(), why));
    // a job's state cannot be set with no history
    let writes = || get(Some(job), "history").is_some();
    let Some(moved) = moved_on(p, &shown, fl, zone, now) else {
        return cannot_act("the job or its chat cannot be read");
    };
    match moved.why {
        Some(Why::Job) => return refuse(now_say(job)),
        Some(Why::Answered) => {
            if !writes() {
                return cannot_act(NO_HISTORY);
            }
            let say = format!(
                "#{n} was answered in the chat at the PC and is closed - the list is out of date, refresh it"
            );
            return plan(Some(job), JobDo::Close(say));
        }
        Some(Why::Typed) => {
            return refuse(format!(
                "the chat of #{n} moved on at the PC - the list is out of date, refresh it"
            ));
        }
        None => {}
    }
    let label = format!("#{n}");
    if is("now") {
        return match state_in(job, &["queued"]) {
            true => plan(Some(job), JobDo::Now),
            false => refuse(not_queued(job)),
        };
    }
    if is("skip") {
        if let Err(say) = skip_check(Some(job), &label) {
            return refuse(say);
        }
        if !writes() {
            return cannot_act(NO_HISTORY);
        }
        return plan(Some(job), JobDo::Skip);
    }
    if is("stop") {
        return match stop_check(Some(job), &label) {
            Ok(()) => plan(Some(job), JobDo::Stop),
            Err(say) => refuse(say),
        };
    }
    let kind = if is("retry") {
        Requeue::Retry
    } else if is("allow") {
        Requeue::Allow
    } else {
        return refuse(format!("nothing to {act}"));
    };
    if let Err(say) = requeue_check(kind, Some(job), &label) {
        return refuse(say);
    }
    match requeue_on(p, job, kind, cap, env, now) {
        Some(Ok(go)) => plan(Some(job), JobDo::Requeue(Box::new(go))),
        Some(Err(say)) => refuse(say),
        None if get(Some(job), "history").is_none() => cannot_act(NO_HISTORY),
        None => cannot_act(UNJUDGED),
    }
}

/// The phone's words for what this PC cannot do, where the board's acts have
/// none of their own.
fn cannot(verb: &str, why: &str) -> String {
    format!("cannot {verb} it from here: {why}")
}

impl JobActPlan {
    /// The rest of the act, once the message is saved: the one write, over
    /// the job as its file has it then, and the words. Err where a file would
    /// not write.
    pub fn run(&self, p: &Paths, fl: Flavour, zone: Zone, now: Instant) -> io::Result<JobActed> {
        let done = |ok, say: String, job: Option<Value>| {
            Ok(JobActed {
                ok,
                say,
                job,
                trouble: None,
            })
        };
        let planned = self.job.as_ref();
        let id = to_ps_string(get(planned, "id"));
        let find = || find_exact(&get_jobs(&p.queue_dir(), fl, zone), &id).cloned();
        let gone = || {
            let say = format!("#{} is gone - nothing to {}", self.seq, self.act);
            done(false, say, self.job.clone())
        };
        // it changed under us: what a fresh read shows
        let changed = || match find() {
            Some(job) => done(false, now_say(&job), Some(job)),
            None => gone(),
        };
        match &self.does {
            JobDo::Refuse(say) => done(false, say.clone(), self.job.clone()),
            JobDo::Close(say) => {
                const ANSWERED: &str = "answered in the chat";
                let result = json!({"kind": "skipped", "reason": ANSWERED});
                let to = (&["needs-input"][..], "skipped", ANSWERED);
                // one that left needs-input meanwhile is left as it is
                jobs::finish_job(p, &id, to, result, (fl, now, Some(zone)))?;
                done(false, say.clone(), self.job.clone())
            }
            JobDo::Now => {
                let Some(job) = find() else { return gone() };
                if !state_in(&job, &["queued"]) {
                    return done(false, not_queued(&job), Some(job));
                }
                let n = to_ps_string(get(Some(&job), "seq"));
                match set_first(p, &id, fl, now)? {
                    Updated::Saved(job) => {
                        // the watcher woken, with no throttle
                        let trouble = write_ascii_line(&p.wake(), "now")
                            .err()
                            .map(|e| format!("data/wake not written: {e}"));
                        Ok(JobActed {
                            ok: true,
                            say: format!(
                                "#{n} goes next - a probe first, so nothing is sent while the limit still holds"
                            ),
                            job: Some(job),
                            trouble,
                        })
                    }
                    _ => changed(),
                }
            }
            JobDo::Skip => {
                let to = (&SKIP_FROM[..], "skipped", SKIP_WHY);
                match jobs::finish_job(p, &id, to, skip_result(), (fl, now, Some(zone)))? {
                    Written::Saved(job) => {
                        let say = format!("#{} skipped", to_ps_string(get(Some(&job), "seq")));
                        done(true, say, Some(job))
                    }
                    Written::Left => changed(),
                }
            }
            JobDo::Stop => {
                let Some(job) = find() else { return gone() };
                // chatqd is the watcher, so it is alive: the run is asked to
                // stop
                let stopped = stop_run(p, &job, (fl, zone, now), true)?;
                let ok = stopped != Stopped::NotRunning;
                done(ok, stop_done_say(&job, stopped), Some(job))
            }
            JobDo::Requeue(go) => {
                let env = requeue::Env { p, fl, zone, now };
                let got = requeue::reset_job(&env, &go.id, &go.mode, Some(&go.known))?;
                if let Reset::Queued(_) = got {
                    return done(true, go.say.clone(), find());
                }
                match find() {
                    // a second file of the same id, come since the plan
                    Some(job) if job == go.known.job => {
                        let n = to_ps_string(get(Some(&job), "seq"));
                        let say = format!("#{n} could not be queued again - nothing done");
                        done(false, say, Some(job))
                    }
                    _ => changed(),
                }
            }
        }
    }
}

/// A phone job up to its write: a prompt's text
/// and the same words still to run (a continue has neither), the chat's info,
/// and its mode (a Codex chat's sandbox) brought down to the cap. Err is its
/// refusal in its words, and why where the chat cannot be read. `chat` is
/// [chat_info] of the row; `var` reads an environment variable.
pub fn plan_prompt(
    p: &Paths,
    ask: &Ask,
    chat: impl FnOnce() -> Option<Result<Info, String>>,
    var: &dyn Fn(&str) -> Option<String>,
    fl: Flavour,
) -> Result<Plan, String> {
    let row = ask.row;
    if ask.kind == Kind::Prompt {
        check_text(ask.text, ask.noun)?;
        let want = net_trim(ask.text);
        // the same words for the same chat while the first is still to run
        let queue = p.queue_dir().to_string_lossy().into_owned();
        for j in read_jobs(&p.queue_dir(), fl) {
            let field = |n: &str| to_ps_string(get(Some(&j), n));
            if state_in(&j, &["queued", "running"])
                && ieq(&field("sessionId"), &row.id)
                && ieq(&field("provider"), &row.provider)
                && !ieq(&field("kind"), "continue")
                && read_prompt(&queue, &j).ok().flatten().as_deref() == Some(want)
            {
                return Err(format!(
                    "the same {} is already queued as #{} - nothing queued",
                    ask.noun,
                    field("seq")
                ));
            }
        }
    }
    let info = match chat() {
        Some(Ok(info)) => info,
        Some(Err(why)) => return Err(format!("nothing queued: {why}")),
        None => return Err("nothing queued: the chat cannot be read".into()),
    };
    let mut note = String::new();
    let mode = if ieq(&row.provider, "codex") {
        // a sandbox word here; a Claude mode an older chatq stored is none
        let mut jm = if sandbox_rank(ask.mode) >= 0 {
            ask.mode.to_string()
        } else {
            String::new()
        };
        let own = info.sandbox.clone().unwrap_or_default();
        if !jm.is_empty() && ask.own_if_lower && sandbox_rank(&own) < sandbox_rank(&jm) {
            jm.clone_from(&own);
            note = format!(" - runs in {jm}, the chat's own at the PC");
        }
        let runs = if jm.is_empty() { &own } else { &jm };
        if !phone_sandbox_ok(runs, ask.cap) {
            jm = "workspace-write".into();
            note = " - runs in workspace-write, the phone's limit".into();
            if sandbox_sticks(&own, &jm) {
                note.push_str(" - and the chat keeps it for later jobs");
            }
        }
        jm
    } else {
        let mut jm = ask.mode.to_string();
        let own = info.mode.clone().unwrap_or_default();
        if !jm.is_empty() && ask.own_if_lower && mode_rank(&own) < mode_rank(&jm) {
            jm.clone_from(&own);
            note = format!(" - runs in {jm}, the chat's own at the PC");
        }
        let runs = if jm.is_empty() { &own } else { &jm };
        let lim = limit_phone_mode(runs, ask.cap, &row.provider);
        if lim.capped {
            note = format!(" - runs in {}, the phone's limit", lim.mode);
            jm = lim.mode;
        }
        jm
    };
    // the job record's home
    let home = match &ask.home {
        Some(given) => given.clone(),
        None if ieq(&row.provider, "codex") => var("CODEX_HOME"),
        None if ieq(&row.provider, "antigravity") => None,
        None if ieq(&row.provider, "copilotcli") => var("COPILOT_HOME"),
        None => var("CLAUDE_CONFIG_DIR"),
    };
    let plan = Plan {
        row: row.clone(),
        info,
        kind: ask.kind,
        text: ask.text.to_string(),
        mode,
        home: home.filter(|h| !h.is_empty()),
        note,
    };
    match refusal(&plan.new_job()) {
        Some(why) => Err(format!("nothing queued: {why}")),
        None => Ok(plan),
    }
}

/// A phone job's checks of a text: not empty,
/// [MOST] UTF-16 units at most. `noun` is what it was.
fn check_text(text: &str, noun: &str) -> Result<(), String> {
    if net_trim(text).is_empty() {
        return Err(format!("an empty {noun} - nothing queued"));
    }
    let units = text.encode_utf16().count();
    if units > MOST {
        return Err(format!(
            "that {noun} is {units} characters, {MOST} at most - nothing queued"
        ));
    }
    Ok(())
}

/// A reply's prompt, planned. It holds the phone's text: no Debug.
pub enum ReplyPlan {
    /// queued
    Go(Box<PromptGo>),
    /// words only; `moved` where the chat or the job went on at the PC
    Say { say: String, moved: bool },
    /// the job was answered in its chat: closed, as the overlay would close
    /// it, then said
    Close { id: String, say: String },
}

/// A reply's prompt to be queued. It holds the phone's text: no Debug.
pub struct PromptGo {
    plan: Plan,
    /// the job the alert was about, as it was read
    job: Option<Value>,
    /// the alert's chat is one you run yourself
    live: bool,
}

/// The reply's `prompt` up to its job,
/// for the alert `entry`: the chat did not move on at the PC since it
/// ([moved_on]), and [plan_prompt] takes it; else the words that say why
/// not. `cap` is [max_mode](crate::askhook::config::max_mode).
pub fn plan_reply(
    p: &Paths,
    entry: &AlertEntry,
    payload: &Value,
    cap: &str,
    env: &Env,
    var: &dyn Fn(&str) -> Option<String>,
    now: Instant,
) -> ReplyPlan {
    let (fl, zone) = (env.fl, env.zone);
    // `[string]$Payload.text`
    let text = &to_ps_string(get(Some(payload), "text"));
    let held = |v: &Option<String>| v.clone().unwrap_or_default();
    let sid = entry.session_id.as_deref().filter(|s| !s.is_empty());
    let say = |say: &str| ReplyPlan::Say {
        say: say.to_string(),
        moved: false,
    };
    let provider = held(&entry.provider);
    let jobs = get_jobs(&p.queue_dir(), fl, zone);
    let job = entry
        .job_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .and_then(|id| find_exact(&jobs, id))
        .cloned();
    let job = job.as_ref();
    let field = |n: &str| to_ps_string(get(job, n));
    let Some(moved) = moved_since(p, env, entry, job, true, now) else {
        return say("nothing queued: the chat cannot be read");
    };
    if let Some(why) = moved.why {
        const TAIL: &str = "nothing queued; answer this push if it still stands";
        let said = match (why, job) {
            (Why::Answered, Some(_)) => {
                // the write would fail with no history
                if get(job, "history").is_none() {
                    return say(&format!("nothing queued: {NO_HISTORY}"));
                }
                let n = field("seq");
                return ReplyPlan::Close {
                    id: field("id"),
                    say: format!("#{n} was answered in the chat at the PC and is closed - {TAIL}"),
                };
            }
            (Why::Job, Some(_)) => format!(
                "#{} is {} now, not as that alert saw it - {TAIL}",
                field("seq"),
                field("state")
            ),
            _ => {
                let name = [field("title"), held(&entry.title)]
                    .into_iter()
                    .find(|s| !s.is_empty())
                    .unwrap_or_else(|| "that chat".into());
                format!("{name} moved on at the PC since that alert - {TAIL}")
            }
        };
        return ReplyPlan::Say {
            say: said,
            moved: true,
        };
    }
    let Some(sid) = sid else {
        return say("that alert is not about a chat - nothing queued");
    };
    let (at, cwd) = match job {
        Some(_) => (field("path"), field("cwd")),
        None => (held(&entry.path), held(&entry.cwd)),
    };
    let Some(row) = row_by_id(p, env, sid, &provider, &at, &cwd) else {
        return say("that chat is gone - nothing queued");
    };
    // the job's mode no higher than the chat's own once a prompt went into it
    // after the job ended, or it was closed as answered there
    let ended = job.and_then(|j| ms_of(get(Some(j), "endedAt"), fl, zone));
    let answered = ieq(
        &to_ps_string(get(get(job, "result"), "reason")),
        "answered in the chat",
    );
    let typed_after = moved
        .typed_at
        .zip(ended.filter(|&t| t != 0))
        .is_some_and(|(typed, end)| typed > end);
    let mode = if truthy(get(job, "mode")) {
        field("mode")
    } else {
        String::new()
    };
    let ask = Ask {
        row: &row,
        kind: Kind::Prompt,
        text,
        cap,
        mode: &mode,
        own_if_lower: typed_after || answered,
        // the chat lives under its own config dir: the old job's, else the
        // alert's where it holds one, else the environment's
        home: match job {
            Some(_) => Some(Some(field("home"))),
            None => entry.home.clone(),
        },
        noun: "reply",
    };
    match plan_prompt(p, &ask, || chat_info(p, &row, env), var, fl) {
        Ok(plan) => ReplyPlan::Go(Box::new(PromptGo {
            plan,
            job: job.cloned(),
            live: entry.live,
        })),
        Err(why) => say(&why),
    }
}

/// A board's send, planned. It holds the phone's text: no Debug.
pub struct SendPlan {
    plan: Plan,
}

/// The chat of the board's handle `pick` as it is now. Err where it is gone,
/// or cannot be read, or a prompt went into it since the board showed it
/// ([moved_on]).
fn row_of(p: &Paths, pick: &Pick, env: &Env, now: Instant) -> Result<NewRow, String> {
    let held = |v: &Option<String>| v.clone().unwrap_or_default();
    let sid = pick.session_id.as_deref().filter(|s| !s.is_empty());
    let (provider, path, cwd) = (held(&pick.provider), held(&pick.path), held(&pick.cwd));
    let Some(row) = sid.and_then(|sid| row_by_id(p, env, sid, &provider, &path, &cwd)) else {
        return Err("that chat is gone - nothing queued".into());
    };
    let shown = Shown {
        since: pick.at,
        since_len: pick.len,
        path: &row.path,
        provider: &row.provider,
        session_id: &row.id,
        ..Shown::default()
    };
    match moved_on(p, &shown, env.fl, env.zone, now) {
        None => Err("nothing queued: the chat cannot be read".into()),
        Some(moved) if moved.why.is_some() => {
            Err("that chat moved on at the PC - the list is out of date, refresh it".into())
        }
        Some(_) => Ok(row),
    }
}

/// The board's `send` up to its
/// job, for the handle's record `pick`: its chat is as the board showed it
/// ([row_of]), and [plan_prompt] takes the text. Nothing else of the payload
/// is read: the chat and its config dir are the pick's, the mode the chat's
/// own under `cap` ([max_mode](crate::askhook::config::max_mode)). Err is the
/// refusal in its words.
pub fn plan_send(
    p: &Paths,
    pick: &Pick,
    payload: &Value,
    cap: &str,
    env: &Env,
    var: &dyn Fn(&str) -> Option<String>,
    now: Instant,
) -> Result<SendPlan, String> {
    // `[string]$Payload.text`
    let text = &to_ps_string(get(Some(payload), "text"));
    let row = row_of(p, pick, env, now)?;
    let ask = Ask {
        row: &row,
        kind: Kind::Prompt,
        text,
        cap,
        mode: "",
        own_if_lower: false,
        home: pick.home.clone(),
        noun: "message",
    };
    let plan = plan_prompt(p, &ask, || chat_info(p, &row, env), var, env.fl)?;
    Ok(SendPlan { plan })
}

/// The chat a board's `open` is for, as the open is given it.
#[derive(Debug, PartialEq)]
pub struct OpenChat {
    pub sid: String,
    pub cwd: String,
    pub title: String,
    /// the config dir: the pick's `home`, else `$script:ChatClaudeHome`
    pub home: String,
    /// the chat's transcript, as the index or its description has it
    pub transcript: String,
}

/// A board's `open`, judged.
#[derive(Debug, PartialEq)]
pub enum OpenPlan {
    /// refused, in these words
    Refused(String),
    Chat(Box<OpenChat>),
}

/// The board's `open` up to the open itself: `act` as the phone sent it, the
/// handle's record `pick`.
/// `env.claude_home` is the home of a pick that names none.
pub fn plan_open(p: &Paths, act: &str, pick: &Pick, env: &Env) -> OpenPlan {
    let held = |v: &Option<String>| v.clone().unwrap_or_default();
    let provider = held(&pick.provider);
    if !provider.is_empty() && !ieq(&provider, "claude") {
        return OpenPlan::Refused(format!("{act} is for Claude chats only"));
    }
    let (sid, path, cwd) = (held(&pick.session_id), held(&pick.path), held(&pick.cwd));
    let row = row_by_id(p, env, &sid, "claude", &path, &cwd);
    // the index may still have a row whose file is gone
    let Some(row) = row.filter(|r| !r.path.is_empty() && Path::new(&r.path).exists()) else {
        return OpenPlan::Refused("that chat is gone".into());
    };
    let home = pick.home.clone().flatten().filter(|h| !h.is_empty());
    OpenPlan::Chat(Box::new(OpenChat {
        sid,
        cwd,
        title: held(&pick.title),
        home: home.unwrap_or_else(|| env.claude_home.to_string_lossy().into_owned()),
        transcript: row.path,
    }))
}

/// A board's continue, planned.
pub struct ContinuePlan {
    plan: Plan,
}

/// The board's `continue` up to
/// its job: the chat of `pick` is as the board showed it ([row_of]) and no job
/// of it is queued or running. Nothing of the payload is read. Err is the
/// refusal in its words.
pub fn plan_continue(
    p: &Paths,
    pick: &Pick,
    cap: &str,
    env: &Env,
    var: &dyn Fn(&str) -> Option<String>,
    now: Instant,
) -> Result<ContinuePlan, String> {
    let row = row_of(p, pick, env, now)?;
    // of any kind, rule or provider, as the refusal asks
    let jobs = get_jobs(&p.queue_dir(), env.fl, env.zone);
    let busy = jobs.iter().find(|j| {
        ieq(&to_ps_string(get(Some(j), "sessionId")), &row.id)
            && state_in(j, &["queued", "running"])
    });
    if let Some(j) = busy {
        let field = |n: &str| to_ps_string(get(Some(j), n));
        return Err(format!(
            "#{} is {} for that chat already - nothing queued",
            field("seq"),
            field("state")
        ));
    }
    let ask = Ask {
        row: &row,
        kind: Kind::Continue,
        text: "",
        cap,
        mode: "",
        own_if_lower: false,
        home: pick.home.clone(),
        noun: "message",
    };
    let plan = plan_prompt(p, &ask, || chat_info(p, &row, env), var, env.fl)?;
    Ok(ContinuePlan { plan })
}

impl ContinuePlan {
    /// The rest of the `continue` branch, once the message is saved: the job,
    /// the words, and the cut-off marked as answered.
    pub fn run(&self, p: &Paths, fl: Flavour, zone: Zone, now: Instant) -> Replied {
        let made = match self.plan.make(p, fl, zone, now) {
            Ok(made) => made,
            Err(why) => return Replied::nothing(&why),
        };
        let seq = made.seq;
        let title = to_ps_string(get(Some(&made.job), "title"));
        let note = &self.plan.note;
        let trouble = mark_cut(p, &self.plan.row, json!(seq), fl, zone, now)
            .err()
            .map(|e| format!("continue #{seq}: its cut-off not marked - {e}"));
        Replied {
            say: format!(
                "continue queued as #{seq} for {title} - it goes when the limit resets{note}"
            ),
            push: None,
            about: Some(made.job),
            trouble,
        }
    }
}

/// The cut-off answered, as the reset ask's own answers mark it: the
/// automatic mode and the ask then
/// read the job, skipped later, as declined. Nothing for a chat whose last
/// turn is no cut-off. Written after the job: a mark with no job would stop
/// the chat from ever being continued. A marker that cannot be made or is
/// there already is passed over.
fn mark_cut(
    p: &Paths,
    row: &NewRow,
    seq: Value,
    fl: Flavour,
    zone: Zone,
    now: Instant,
) -> Result<(), String> {
    if !ieq(&row.provider, "claude") || row.path.is_empty() {
        return Ok(());
    }
    let Some(last) = last_turn(Path::new(&row.path), fl, zone)? else {
        return Ok(());
    };
    if !(last.limit || last.overloaded) {
        return Ok(());
    }
    if let Some(key) = cut_key(&row.id, &last.uuid, last.at) {
        let body = json!({
            "at": stamp_utc(now),
            "answer": "continue",
            "source": "phone",
            "seq": [seq],
            "sessionId": row.id,
            "resetsAt": last.resets_at.map(stamp_utc),
        });
        let _ = new_marker(&p.auto_dir(), &key, &body);
    }
    Ok(())
}

impl SendPlan {
    /// The rest of the `send` branch, once the message is saved: the job and
    /// the words, with what it goes after or waits on. A job of the chat's
    /// that needs input is left alone: nothing says this answers it. `waits`
    /// is [ReplyPlan::run]'s, asked for every Claude chat.
    pub fn run(
        &self,
        p: &Paths,
        fl: Flavour,
        zone: Zone,
        now: Instant,
        waits: impl FnOnce(&str, &str) -> bool,
    ) -> Replied {
        let made = match self.plan.make(p, fl, zone, now) {
            Ok(made) => made,
            Err(why) => return Replied::nothing(&why),
        };
        let mut new = made.job;
        let seq = made.seq;
        let note = &self.plan.note;
        let field = |j: &Value, n: &str| to_ps_string(get(Some(j), n));
        let sid = field(&new, "sessionId");
        let others: Vec<Value> = get_jobs(&p.queue_dir(), fl, zone)
            .into_iter()
            .filter(|j| ieq(&field(j, "sessionId"), &sid) && !ieq(&field(j, "id"), &made.id))
            .collect();
        let first = |state: &str| {
            let found = others.iter().find(|j| state_in(j, &[state]));
            found.map(|j| field(j, "seq"))
        };
        let mut say = format!("queued #{seq} for {}{note}", field(&new, "title"));
        if ieq(&self.plan.row.provider, "claude") && waits(&field(&new, "home"), &sid) {
            say = held_at_pc(p, &made.id, &mut new, note, fl, zone);
        } else if let Some(run) = first("running") {
            say.push_str(&format!(" - it goes after #{run}, running now"));
        }
        if let Some(input) = first("needs-input") {
            say.push_str(&format!(" - #{input} still needs input"));
        }
        Replied {
            say,
            push: None,
            about: Some(new),
            trouble: None,
        }
    }
}

/// Whether the phone's folder is a whole path, so that it is the same folder
/// wherever a process is: a drive's or a share's on Windows - no device path
/// and no bare `C:` - and one from the root elsewhere.
fn whole_folder(cwd: &str, windows: bool) -> bool {
    if !windows {
        return cwd.starts_with('/');
    }
    match cwd.as_bytes() {
        [d, b':', b'\\' | b'/', ..] => d.is_ascii_alphabetic(),
        [b'\\' | b'/', b'\\' | b'/', server, ..] => !matches!(server, b'?' | b'.' | b'\\' | b'/'),
        _ => false,
    }
}

/// What [plan_new_chat] is given besides the folder's handle and the payload.
pub struct NewAsk<'a> {
    /// `reply.newMode`
    pub mode: &'a str,
    /// `reply.maxMode`; `keep` or empty is no cap
    pub cap: &'a str,
    /// whose time separator the neutral title's `HH:mm` takes
    pub culture: &'a Culture,
    /// whether the folder is there, asked under a limit
    /// ([folder_there](crate::fsx::folder_there))
    pub there: fn(&Path) -> Folder,
}

/// A board's `new`, planned. It holds the phone's text: no Debug.
pub struct NewPlan {
    cwd: String,
    claude_home: String,
    title: String,
    /// no name came: the title is a neutral one, held until Claude titles the
    /// chat
    held: bool,
    text: String,
    mode: String,
    capped: bool,
}

/// A new chat from the phone up to its write: a text, the
/// folder of the handle `pick` - never one the payload names - a title of the
/// name or a neutral one, and `reply.newMode` brought down to the cap, in the
/// default config dir. Err is each of its refusals in its words, and that of
/// what [check_new_chat_job] would not write. chatqd plans on its loop thread,
/// so the folder, a share's too, is asked about only so long.
pub fn plan_new_chat(
    p: &Paths,
    pick: &Pick,
    payload: &Value,
    ask: &NewAsk,
    env: &Env,
    now: Instant,
) -> Result<NewPlan, String> {
    const GONE: &str = "that folder is gone - nothing queued";
    let text = &to_ps_string(get(Some(payload), "text"));
    let cwd = pick.cwd.as_deref().filter(|c| !c.is_empty()).ok_or(GONE)?;
    if !whole_folder(cwd, cfg!(windows)) {
        return Err("cannot queue it from here: not a full folder path".into());
    }
    match (ask.there)(Path::new(cwd)) {
        Folder::There => {}
        Folder::Gone => return Err(GONE.into()),
        Folder::NoAnswer => {
            return Err("that folder did not answer in time - nothing queued".into());
        }
    }
    check_text(text, "message")?;
    // 5.1 keeps the soft hyphen; a character it may class otherwise goes by
    // 7's table
    let name = to_ps_string(get(Some(payload), "name"));
    let spaced = blank_controls(&name, env.fl)
        .or_else(|| blank_controls(&name, Flavour::Core))
        .unwrap_or(name);
    // the title cut to 60: UTF-16 units, never half of a pair
    let mut units = 0;
    let cut: String = net_trim(&spaced)
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= 60
        })
        .collect();
    let mut title = cut.trim_end().to_string();
    let held = title.is_empty();
    if held {
        title = format!("phone chat {}", ask.culture.hh_mm(&env.zone.wall(now)));
    }
    // the mode under the cap
    let cap = if ask.cap.is_empty() { KEEP } else { ask.cap };
    let capped = mode_rank(ask.mode) > mode_rank(cap);
    let mode = if capped { cap } else { ask.mode };
    let plan = NewPlan {
        cwd: cwd.to_string(),
        claude_home: env.claude_home.to_string_lossy().into_owned(),
        title,
        held,
        text: text.to_string(),
        mode: mode.to_string(),
        capped,
    };
    match plan.with_job(|chat, job| check_new_chat_job(p, chat, job, env.fl)) {
        Ok(()) => Ok(plan),
        Err(NewChatErr::Refused(why)) => Err(format!("nothing queued: {why}")),
        Err(NewChatErr::Step(why)) => Err(format!("nothing queued: {why}")),
    }
}

impl NewPlan {
    /// `f` of the new chat and the job [create_new_chat_job] is given.
    fn with_job<T>(&self, f: impl FnOnce(&NewChat, &NewJob) -> T) -> T {
        let (row, info) = (NewRow::default(), Info::default());
        let chat = NewChat {
            cwd: &self.cwd,
            title: &self.title,
            // `cwd` is absolute: nothing is resolved against this
            base: Path::new(&self.cwd),
            claude_home: &self.claude_home,
        };
        let held = self.held.then(|| ("titleHeld".to_string(), json!(true)));
        let job = NewJob {
            row: &row,
            info: &info,
            kind: Kind::Prompt,
            prompt: &self.text,
            rule: "phone",
            // text from the phone: nobody at the PC chose a file
            no_links: true,
            set: held.into_iter().collect(),
            log_note: None,
            // the default config dir, as the console's new chat
            home: None,
            mode: Some(self.mode.as_str()).filter(|m| !m.is_empty()),
            model: None,
        };
        f(&chat, &job)
    }

    /// The rest of the `new` branch, once the message is saved: the chat's job
    /// and the words. The answer names the title and the folder; the push,
    /// which is not sealed, neither - nor why a write failed, whose words can
    /// name the folder.
    pub fn run(&self, p: &Paths, fl: Flavour, zone: Zone, now: Instant) -> Replied {
        let made = self.with_job(|chat, job| {
            create_new_chat_job(p, chat, job, &Attach::default(), fl, zone, now)
        });
        let made = match made {
            Ok(made) => made,
            Err(e) => {
                let why = match &e {
                    NewChatErr::Refused(why) => why.as_str(),
                    NewChatErr::Step(why) => why,
                };
                return Replied {
                    push: Some("no new chat queued - the folder could not be used".into()),
                    ..Replied::nothing(why)
                };
            }
        };
        let field = |n: &str| to_ps_string(get(Some(&made.job), n));
        let (title, cwd) = (field("title"), field("cwd"));
        // the folder's last part, its trailing separators cut
        let cwd = cwd.trim_end_matches(['\\', '/']);
        let leaf = cwd.rsplit(['\\', '/']).next().unwrap_or(cwd);
        let capped = if self.capped {
            ", the phone's limit"
        } else {
            ""
        };
        let how = format!(" - runs in {}{capped}", self.mode);
        let seq = made.seq;
        Replied {
            say: format!("new chat \"{title}\" queued as #{seq} in {leaf}{how}"),
            push: Some(format!("new chat queued as #{seq}{how}")),
            about: Some(made.job),
            trouble: None,
        }
    }
}

/// A board's `send`, `continue` or `new`, planned. It holds the phone's text:
/// no Debug.
pub enum BoardPlan {
    Send(Box<SendPlan>),
    Continue(Box<ContinuePlan>),
    New(NewPlan),
    /// refused, in these words
    Refused {
        say: String,
        new: bool,
    },
}

impl BoardPlan {
    /// The act run, once the message is saved; `waits` is [SendPlan::run]'s.
    pub fn run(
        &self,
        p: &Paths,
        fl: Flavour,
        zone: Zone,
        now: Instant,
        waits: impl FnOnce(&str, &str) -> bool,
    ) -> Replied {
        match self {
            BoardPlan::Send(send) => send.run(p, fl, zone, now, waits),
            BoardPlan::Continue(go) => go.run(p, fl, zone, now),
            BoardPlan::New(new) => new.run(p, fl, zone, now),
            BoardPlan::Refused { say, new } => Replied {
                say: say.clone(),
                // A new job's own words can name the folder, which the
                // push never carries
                push: (*new && say.starts_with("nothing queued:"))
                    .then(|| "no new chat queued - the folder could not be used".into()),
                about: None,
                trouble: None,
            },
        }
    }
}

/// The words for a new job whose chat is on a prompt at the PC, which the
/// text cannot answer: it waits until someone there does. On a question `job`
/// is also marked to ask before it sends.
fn held_at_pc(p: &Paths, id: &str, job: &mut Value, note: &str, fl: Flavour, zone: Zone) -> String {
    let field = |n: &str| to_ps_string(get(Some(job), n));
    let (seq, title, path) = (field("seq"), field("title"), field("path"));
    if let Some(call) = pending_ask(Path::new(&path), fl, zone)
        .map(|a| a.tool_use_id)
        .filter(|id| !id.is_empty())
        && let Ok(Updated::Saved(saved)) = jobs::update_job(p, id, fl, |j| {
            set_prop(j, "behindAsk", Value::String(call));
            true
        })
    {
        *job = saved;
        return format!(
            "queued #{seq} as a new prompt, not as the answer - once the question is answered at the PC, it asks before sending{note}"
        );
    }
    format!("queued #{seq} - it goes once {title} is free: it waits on a prompt at the PC{note}")
}

/// What a saved prompt, send, continue or new chat came to.
pub struct Replied {
    /// the words for the log and the ack, and the push's but where `push` is
    pub say: String,
    /// the push's words where they must say less than `say`
    pub push: Option<String>,
    /// the new job the push is about, with no link to answer: it only
    /// confirms. None where nothing was queued
    pub about: Option<Value>,
    /// a line for replies.log besides the words: the old job did not close,
    /// or a continue's cut-off was not marked
    pub trouble: Option<String>,
}

impl Replied {
    /// Words with nothing queued.
    fn said(say: &str) -> Replied {
        Replied {
            say: say.to_string(),
            push: None,
            about: None,
            trouble: None,
        }
    }

    /// Saved, and then the job did not write.
    fn nothing(why: &str) -> Replied {
        Replied {
            say: format!("nothing queued: {why}"),
            push: None,
            about: None,
            trouble: None,
        }
    }
}

impl ReplyPlan {
    /// Whether the chat or the job went on at the PC, so that nothing was
    /// queued.
    pub fn moved(&self) -> bool {
        matches!(
            self,
            ReplyPlan::Say { moved: true, .. } | ReplyPlan::Close { .. }
        )
    }

    /// The rest of the `prompt` branch, once the message is saved: the job,
    /// the old one closed where it waited on input, and the words. `waits`
    /// says whether the chat `sid` under the config dir `home` is on a prompt
    /// at the PC, as the live registry has it.
    pub fn run(
        &self,
        p: &Paths,
        fl: Flavour,
        zone: Zone,
        now: Instant,
        waits: impl FnOnce(&str, &str) -> bool,
    ) -> Replied {
        let go = match self {
            ReplyPlan::Go(go) => go,
            ReplyPlan::Say { say, .. } => return Replied::said(say),
            ReplyPlan::Close { id, say } => {
                const ANSWERED: &str = "answered in the chat";
                let result = json!({"kind": "skipped", "reason": ANSWERED});
                let to = (&["needs-input"][..], "skipped", ANSWERED);
                // one that left needs-input meanwhile is left as it is
                return match jobs::finish_job(p, id, to, result, (fl, now, Some(zone))) {
                    Ok(_) => Replied::said(say),
                    Err(e) => {
                        let mut r = Replied::nothing("the job's file will not write");
                        r.trouble = Some(format!("job {id} could not be closed: {e}"));
                        r
                    }
                };
            }
        };
        let made = match go.plan.make(p, fl, zone, now) {
            Ok(made) => made,
            Err(why) => return Replied::nothing(&why),
        };
        let mut new = made.job;
        let seq = made.seq;
        let title = to_ps_string(get(Some(&new), "title"));
        let note = &go.plan.note;
        let mut trouble = None;
        if let Some(old) = go.job.as_ref().filter(|j| state_in(j, &["needs-input"])) {
            let id = to_ps_string(get(Some(old), "id"));
            let reason = format!("answered from the phone with #{seq}");
            if let Err(e) = jobs::finish_job(
                p,
                &id,
                (&["needs-input"], "skipped", "answered from the phone"),
                json!({"kind": "skipped", "reason": reason}),
                (fl, now, Some(zone)),
            ) {
                trouble = Some(format!("job {id} could not be closed: {e}"));
            }
        }
        let mut say = format!("queued #{seq} for {title}{note}");
        // a chat you run yourself, still on a prompt at the PC
        let field = |n: &str| to_ps_string(get(Some(&new), n));
        if go.live && waits(&field("home"), &field("sessionId")) {
            say = held_at_pc(p, &made.id, &mut new, note, fl, zone);
        }
        Replied {
            say,
            push: None,
            about: Some(new),
            trouble,
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::fsx::{FOLDER_WAIT, folder_there};
    use std::fs;

    #[test]
    fn a_folder_is_whole_from_a_drive_a_share_or_the_root() {
        for cwd in [r"C:\x", "c:/x", r"\\srv\x", "//srv/x"] {
            assert!(whole_folder(cwd, true), "{cwd}");
        }
        for cwd in [
            r"\\?\C:\x",
            r"\\.\pipe",
            r"\\",
            r"\x",
            "/x",
            "work",
            "C:work",
            "C:",
            "",
        ] {
            assert!(!whole_folder(cwd, true), "{cwd}");
        }
        for cwd in ["/", "/Users/a/work", "//srv/x"] {
            assert!(whole_folder(cwd, false), "{cwd}");
        }
        for cwd in ["work", "./work", r"C:\x", "~/work", ""] {
            assert!(!whole_folder(cwd, false), "{cwd}");
        }
    }

    /// Any whole folder that is there, a share's too; no device path or bare
    /// drive, and no answer is not "gone".
    #[test]
    fn a_new_chat_is_planned_only_for_a_whole_folder_that_answers() {
        let root = std::env::temp_dir().join(format!("chatq-plan-new-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("work")).unwrap();
        let p = Paths::new(root.join("data").to_str().unwrap());
        let env = Env {
            fl: Flavour::Core,
            zone: Zone::Local,
            claude_home: root.join("claude"),
        };
        let culture = Culture::invariant();
        let plan = |cwd: &str, there: fn(&Path) -> Folder| {
            let pick = Pick {
                cwd: Some(cwd.to_string()),
                ..Default::default()
            };
            let ask = NewAsk {
                mode: "default",
                cap: KEEP,
                culture: &culture,
                there,
            };
            let payload = json!({"text": "x"});
            plan_new_chat(&p, &pick, &payload, &ask, &env, Instant::default()).err()
        };
        let real: fn(&Path) -> Folder = |d| folder_there(d, FOLDER_WAIT);
        let work = root.join("work");
        let work = work.to_str().unwrap();
        assert_eq!(plan(work, real), None);
        for share in [r"\\?\C:\Windows", "work", "C:work", "C:"] {
            assert_eq!(
                plan(share, |_| panic!("asked of no whole folder")).as_deref(),
                Some("cannot queue it from here: not a full folder path"),
                "{share:?}"
            );
        }
        // a share is asked, and what no answer says is not "gone"
        for share in [r"\\srv\x", work] {
            assert_eq!(
                plan(share, |_| Folder::NoAnswer).as_deref(),
                Some("that folder did not answer in time - nothing queued"),
                "{share}"
            );
            assert_eq!(
                plan(share, |_| Folder::Gone).as_deref(),
                Some("that folder is gone - nothing queued"),
                "{share}"
            );
        }
        // the folder's own share of this PC, where it is reachable
        let unc = format!(r"\\localhost\{}$\{}", &work[..1], &work[3..]);
        if Path::new(&unc).is_dir() {
            assert_eq!(plan(&unc, real), None);
        }
        assert!(!p.queue_dir().exists(), "a plan writes nothing");
        let _ = fs::remove_dir_all(&root);
    }
}

/// What a read act sends the answer of: the
/// alert's job, else the chat it names in a job's shape. None for an alert
/// about neither.
pub fn read_job(p: &Paths, entry: &AlertEntry, fl: Flavour, zone: Zone) -> Option<Value> {
    let id = entry.job_id.as_deref().filter(|s| !s.is_empty());
    let found = id.and_then(|id| {
        let all = get_jobs(&p.queue_dir(), fl, zone);
        find_exact(&all, id).cloned()
    });
    let chat = || entry.session_id.as_deref().is_some_and(|s| !s.is_empty());
    found.or_else(|| chat().then(|| live_job(entry)))
}
