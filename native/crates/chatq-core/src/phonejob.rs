//! A job for a chat from the phone, as [New-ChatqPhoneJob](src/phone-board.ps1)
//! makes a prompt's or a continue's, and the acts around it: the `prompt` of
//! [Invoke-ChatqReply](src/phone.ps1) and the board's `send`, `continue` and
//! `new` of [Invoke-ChatqCompose](src/phone-board.ps1), the last by
//! [New-ChatqPhoneNewChat](src/phone-board.ps1). And a finished job queued
//! again, the reply's `retry` and `allow`, by
//! [Reset-ChatqPhoneJob](src/phone.ps1) ([plan_requeue]). The board's `now`,
//! `skip`, `stop`, `retry` and `allow` are [plan_job_act]'s. Vectors:
//! native/vectors/phone-job.json, reply-receive.json and compose-receive.json.
//!
//! All of it is planned before the message is saved: [plan_reply],
//! [plan_send], [plan_continue], [plan_new_chat] and [plan_requeue] write
//! nothing, and None hands the message to the `reply` step unsaved, which says
//! why in PowerShell's words. So no refusal of a new job is worded here;
//! [plan_requeue]'s are few and are. A message once saved is never handed
//! over, or its job could be made twice; a job that then does not write is
//! said as such ([ReplyPlan::run], [BoardPlan::run], [RequeuePlan::run]).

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
use crate::fsx::write_ascii_line;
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

/// What [New-ChatqPhoneJob](src/phone-board.ps1) is given.
pub struct Ask<'a> {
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

/// [Limit-ChatqPhoneMode](src/phone.ps1): `mode` where it is within the cap,
/// always under `keep` (no cap given is keep), else the cap. Copilot CLI has
/// no flag for most caps, so there a capped mode is `plan` under a plan cap,
/// else `default`; `provider` is empty for allow, which is Claude's.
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

/// [Test-ChatqPhoneSandbox](src/phone.ps1): may a Codex job from the phone
/// keep this sandbox?
pub(crate) fn phone_sandbox_ok(sandbox: &str, cap: &str) -> bool {
    sandbox.is_empty()
        || cap.is_empty()
        || cap == KEEP
        || ["read-only", "workspace-write"]
            .iter()
            .any(|s| ieq(sandbox, s))
}

/// [Get-ChatqMovedOn](src/phone.ps1) as [Invoke-ChatqReply](src/phone.ps1)
/// asks it for a prompt (`loose`: its job may run on), a retry or an allow:
/// the chat's transcript is the job's, else the alert's, found again by the
/// chat's id where it is gone. None where this cannot tell.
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

/// The `retry` and `allow` branches of [Invoke-ChatqReply](src/phone.ps1) and
/// [Reset-ChatqPhoneJob](src/phone.ps1) up to their write, in that order: a
/// chat you run yourself is refused, a chat or job that went on at the PC
/// since the alert does nothing, then the job's own refusals, the mode under
/// the cap, and [requeue::judge]. `name` is the act as the phone sent it.
/// Nothing of the message picks the job or the mode. None hands it over.
pub fn plan_requeue(
    p: &Paths,
    entry: &AlertEntry,
    act: Requeue,
    name: &str,
    cap: &str,
    env: &Env,
    now: Instant,
) -> Option<RequeuePlan> {
    let (fl, zone) = (env.fl, env.zone);
    let say = |say: String| Some(RequeuePlan::Say { say, moved: false });
    if entry.live {
        return say(live_refused_say(name));
    }
    let jobs = get_jobs(&p.queue_dir(), fl, zone);
    let job = entry
        .job_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .and_then(|id| find_exact(&jobs, id));
    if let Some(why) = moved_since(p, env, entry, job, false, now)?.why {
        let said = match (why, job) {
            (Why::Answered, Some(job)) => {
                // PowerShell's write throws with no history, so it never says
                // the job is closed: hand it over
                get(Some(job), "history")?;
                return Some(RequeuePlan::Close {
                    id: to_ps_string(get(Some(job), "id")),
                    say: answered_say(job, name),
                });
            }
            (Why::Job, Some(job)) => moved_say(job, name),
            _ => typed_say(job, entry, name),
        };
        return Some(RequeuePlan::Say {
            say: said,
            moved: true,
        });
    }
    let label = job_label(job, entry);
    if let Err(why) = requeue_check(act, job, &label) {
        return say(why);
    }
    let job = job?;
    Some(match requeue_on(p, job, act, cap, env, now)? {
        Ok(go) => RequeuePlan::Go {
            id: go.id,
            act: name.to_string(),
            kind: act,
            mode: go.mode,
            say: go.say,
            known: go.known,
        },
        Err(why) => RequeuePlan::Say {
            say: why,
            moved: false,
        },
    })
}

/// A retry or an allow to be written: the job, the mode it is queued again in
/// (empty: its own), and the words once it is.
#[derive(Debug)]
struct Requeueing {
    id: String,
    mode: String,
    say: String,
    known: Known,
}

/// [Reset-ChatqPhoneJob](src/phone.ps1) of `job`, found in a state the act
/// takes, up to its write: the mode under `cap`, [requeue::judge] and the
/// words, the alert's reply and the board's alike. Err is the queue's
/// refusal; None hands it over.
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
            // PowerShell compares these words by its culture
            if !field("sandbox").is_ascii() {
                return None;
            }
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

/// [Invoke-ChatqJobAct](src/phone-board.ps1) up to its write, on the job of
/// the handle `pick`: found by its id and `#n`, not gone on since the board
/// showed it ([moved_on]; `now`, `skip` and `stop` read no transcript), then
/// the act's own state check, in the board's words. `act` is as the phone
/// sent it; `cap` is `reply.maxMode`. None hands it over, a job PowerShell's
/// write would throw on too.
pub fn plan_job_act(
    p: &Paths,
    pick: &Pick,
    act: &str,
    cap: &str,
    env: &Env,
    now: Instant,
) -> Option<JobActPlan> {
    let (fl, zone) = (env.fl, env.zone);
    let seq = pick.seq?;
    let jobs = get_jobs(&p.queue_dir(), fl, zone);
    let mut job = find_exact(&jobs, pick.job_id.as_deref().unwrap_or(""));
    if let Some(j) = job {
        // never another under its id; a `#n` that is no number throws there
        if ps_int(get(Some(j), "seq"), fl)? != seq {
            job = None;
        } else if !get(Some(j), "seq").is_some_and(Value::is_i64) {
            // the ack would not name it as PowerShell's cast does
            return None;
        }
    }
    let plan = |job: Option<&Value>, does| {
        Some(JobActPlan {
            job: job.cloned(),
            seq,
            act: act.to_string(),
            does,
        })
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
    // Set-ChatqJobState throws with no history
    let writes = || get(Some(job), "history").map(|_| ());
    match moved_on(p, &shown, fl, zone, now)?.why {
        Some(Why::Job) => return refuse(now_say(job)),
        Some(Why::Answered) => {
            writes()?;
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
        writes()?;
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
        return None;
    };
    if let Err(say) = requeue_check(kind, Some(job), &label) {
        return refuse(say);
    }
    match requeue_on(p, job, kind, cap, env, now)? {
        Ok(go) => plan(Some(job), JobDo::Requeue(Box::new(go))),
        Err(say) => refuse(say),
    }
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
                        // [Send-ChatqWake](src/watcher.ps1), with no throttle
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

/// [New-ChatqPhoneJob](src/phone-board.ps1) up to its write: a prompt's text
/// and the same words still to run (a continue has neither), the chat's info,
/// and its mode (a Codex chat's sandbox) brought down to the cap. None for
/// each of its refusals, and where the chat or a queued prompt cannot be read.
/// `chat` is [chat_info] of the row; `var` reads an environment variable.
pub fn plan_prompt(
    p: &Paths,
    ask: &Ask,
    chat: impl FnOnce() -> Option<Result<Info, String>>,
    var: &dyn Fn(&str) -> Option<String>,
    fl: Flavour,
) -> Option<Plan> {
    let row = ask.row;
    if ask.kind == Kind::Prompt {
        let want = net_trim(ask.text);
        if want.is_empty() || ask.text.encode_utf16().count() > MOST {
            return None;
        }
        // the same words for the same chat while the first is still to run
        let queue = p.queue_dir().to_string_lossy().into_owned();
        for j in read_jobs(&p.queue_dir(), fl) {
            let field = |n: &str| to_ps_string(get(Some(&j), n));
            if state_in(&j, &["queued", "running"])
                && ieq(&field("sessionId"), &row.id)
                && ieq(&field("provider"), &row.provider)
                && !ieq(&field("kind"), "continue")
                && read_prompt(&queue, &j).ok()?.as_deref() == Some(want)
            {
                return None;
            }
        }
    }
    let info = chat()?.ok()?;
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
    // New-ChatqJobRecord's home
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
        Some(_) => None,
        None => Some(plan),
    }
}

/// A reply's prompt, planned. It holds the phone's text: no Debug.
pub struct ReplyPlan {
    plan: Plan,
    /// the job the alert was about, as it was read
    job: Option<Value>,
    /// the alert's chat is one you run yourself
    live: bool,
}

/// The `prompt` branch of [Invoke-ChatqReply](src/phone.ps1) up to its job,
/// for the alert `entry`: the chat did not move on at the PC since it
/// ([moved_on]), and [plan_prompt] takes it. None hands the message over.
/// `cap` is [max_mode](crate::askhook::config::max_mode).
pub fn plan_reply(
    p: &Paths,
    entry: &AlertEntry,
    payload: &Value,
    cap: &str,
    env: &Env,
    var: &dyn Fn(&str) -> Option<String>,
    now: Instant,
) -> Option<ReplyPlan> {
    let (fl, zone) = (env.fl, env.zone);
    let text = string_of(payload, "text")?;
    let held = |v: &Option<String>| v.clone().unwrap_or_default();
    let sid = entry.session_id.as_deref().filter(|s| !s.is_empty())?;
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
    let moved = moved_since(p, env, entry, job, true, now)?;
    if moved.why.is_some() {
        return None;
    }
    let (at, cwd) = match job {
        Some(_) => (field("path"), field("cwd")),
        None => (held(&entry.path), held(&entry.cwd)),
    };
    let row = row_by_id(p, env, sid, &provider, &at, &cwd)?;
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
    };
    let plan = plan_prompt(p, &ask, || chat_info(p, &row, env), var, fl)?;
    Some(ReplyPlan {
        plan,
        job: job.cloned(),
        live: entry.live,
    })
}

/// A board's send, planned. It holds the phone's text: no Debug.
pub struct SendPlan {
    plan: Plan,
}

/// The chat of the board's handle `pick` as it is now. None where it is gone
/// or cannot be read, or a prompt went into it since the board showed it
/// ([moved_on]).
fn row_of(p: &Paths, pick: &Pick, env: &Env, now: Instant) -> Option<NewRow> {
    let held = |v: &Option<String>| v.clone().unwrap_or_default();
    let sid = pick.session_id.as_deref().filter(|s| !s.is_empty())?;
    let (provider, path, cwd) = (held(&pick.provider), held(&pick.path), held(&pick.cwd));
    let row = row_by_id(p, env, sid, &provider, &path, &cwd)?;
    let shown = Shown {
        since: pick.at,
        since_len: pick.len,
        path: &row.path,
        provider: &row.provider,
        session_id: &row.id,
        ..Shown::default()
    };
    if moved_on(p, &shown, env.fl, env.zone, now)?.why.is_some() {
        return None;
    }
    Some(row)
}

/// The `send` branch of [Invoke-ChatqCompose](src/phone-board.ps1) up to its
/// job, for the handle's record `pick`: its chat is as the board showed it
/// ([row_of]), and [plan_prompt] takes the text. Nothing else of the payload
/// is read: the chat and its config dir are the pick's, the mode the chat's
/// own under `cap` ([max_mode](crate::askhook::config::max_mode)). None hands
/// the message over.
pub fn plan_send(
    p: &Paths,
    pick: &Pick,
    payload: &Value,
    cap: &str,
    env: &Env,
    var: &dyn Fn(&str) -> Option<String>,
    now: Instant,
) -> Option<SendPlan> {
    let text = string_of(payload, "text")?;
    let row = row_of(p, pick, env, now)?;
    let ask = Ask {
        row: &row,
        kind: Kind::Prompt,
        text,
        cap,
        mode: "",
        own_if_lower: false,
        home: pick.home.clone(),
    };
    let plan = plan_prompt(p, &ask, || chat_info(p, &row, env), var, env.fl)?;
    Some(SendPlan { plan })
}

/// A board's continue, planned.
pub struct ContinuePlan {
    plan: Plan,
}

/// The `continue` branch of [Invoke-ChatqCompose](src/phone-board.ps1) up to
/// its job: the chat of `pick` is as the board showed it ([row_of]) and no job
/// of it is queued or running. Nothing of the payload is read. None hands the
/// message over.
pub fn plan_continue(
    p: &Paths,
    pick: &Pick,
    cap: &str,
    env: &Env,
    var: &dyn Fn(&str) -> Option<String>,
    now: Instant,
) -> Option<ContinuePlan> {
    let row = row_of(p, pick, env, now)?;
    // of any kind, rule or provider, as PowerShell asks
    let busy = get_jobs(&p.queue_dir(), env.fl, env.zone).iter().any(|j| {
        ieq(&to_ps_string(get(Some(j), "sessionId")), &row.id)
            && state_in(j, &["queued", "running"])
    });
    if busy {
        return None;
    }
    let ask = Ask {
        row: &row,
        kind: Kind::Continue,
        text: "",
        cap,
        mode: "",
        own_if_lower: false,
        home: pick.home.clone(),
    };
    let plan = plan_prompt(p, &ask, || chat_info(p, &row, env), var, env.fl)?;
    Some(ContinuePlan { plan })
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

/// The cut-off answered, as the reset ask's own answers mark it
/// ([Save-ChatqAskAnswer](src/queue.ps1)): the automatic mode and the ask then
/// read the job, skipped later, as declined. Nothing for a chat whose last
/// turn is no cut-off. Written after the job: a mark with no job would stop
/// the chat from ever being continued. A marker that cannot be made or is
/// there already is passed over, as PowerShell passes it.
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

/// `[string]$Payload.<name>`; None for what is no string, which is left to the
/// step.
fn string_of<'a>(payload: &'a Value, name: &str) -> Option<&'a str> {
    match get(Some(payload), name) {
        None | Some(Value::Null) => Some(""),
        Some(Value::String(s)) => Some(s),
        Some(_) => None,
    }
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

/// What [plan_new_chat] is given besides the folder's handle and the payload.
pub struct NewAsk<'a> {
    /// `reply.newMode`
    pub mode: &'a str,
    /// `reply.maxMode`; `keep` or empty is no cap
    pub cap: &'a str,
    /// whose time separator the neutral title's `HH:mm` takes
    pub culture: &'a Culture,
    /// whether a drive letter's is a fixed drive
    /// ([is_fixed_drive](crate::fsx::is_fixed_drive))
    pub fixed: fn(char) -> bool,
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

/// [New-ChatqPhoneNewChat](src/phone-board.ps1) up to its write: a text, the
/// folder of the handle `pick` - never one the payload names - a title of the
/// name or a neutral one, and `reply.newMode` brought down to the cap, in the
/// default config dir. None for each of its refusals and for what
/// [check_new_chat_job] would not write. chatqd plans on its loop thread, so
/// no disk is asked of a folder but one on a lettered fixed drive: a share,
/// or a mapped drive whose server is gone, would hold the loop, and is the
/// step's.
///
/// Deferred: DEFERRED.md "What the console still leaves to steps"
pub fn plan_new_chat(
    p: &Paths,
    pick: &Pick,
    payload: &Value,
    ask: &NewAsk,
    env: &Env,
    now: Instant,
) -> Option<NewPlan> {
    let text = string_of(payload, "text")?;
    if net_trim(text).is_empty() || text.encode_utf16().count() > MOST {
        return None;
    }
    let cwd = pick.cwd.as_deref()?;
    let fixed = matches!(cwd.as_bytes(), [d, b':', b'\\' | b'/', ..]
        if d.is_ascii_alphabetic() && (ask.fixed)(char::from(*d)));
    if !fixed {
        return None;
    }
    let spaced = blank_controls(string_of(payload, "name")?, env.fl)?;
    // Limit-ChatqText $title 60: UTF-16 units, never half of a pair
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
    // [Limit-ChatqPhoneMode](src/phone.ps1)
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
    plan.with_job(|chat, job| check_new_chat_job(p, chat, job, env.fl))
        .ok()?;
    Some(plan)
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
        // Split-Path -Leaf of the folder, its trailing separators cut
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
        }
    }
}

/// The words for a new job whose chat is on a prompt at the PC, which the
/// text cannot answer: it waits until someone there does. On a question
/// ([Set-ChatqBehindAsk](src/ask.ps1)) `job` is also marked to ask before it
/// sends.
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
        let made = match self.plan.make(p, fl, zone, now) {
            Ok(made) => made,
            Err(why) => return Replied::nothing(&why),
        };
        let mut new = made.job;
        let seq = made.seq;
        let title = to_ps_string(get(Some(&new), "title"));
        let note = &self.plan.note;
        let mut trouble = None;
        if let Some(old) = self.job.as_ref().filter(|j| state_in(j, &["needs-input"])) {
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
        if self.live && waits(&field("home"), &field("sessionId")) {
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
    use std::fs;

    /// The drive is asked about before the disk: chatqd plans on its loop
    /// thread.
    #[test]
    fn a_new_chat_is_planned_only_for_a_folder_on_a_fixed_drive() {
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
        let plan = |cwd: &str, fixed: fn(char) -> bool| {
            let pick = Pick {
                cwd: Some(cwd.to_string()),
                ..Default::default()
            };
            let ask = NewAsk {
                mode: "default",
                cap: KEEP,
                culture: &culture,
                fixed,
            };
            let payload = json!({"text": "x"});
            plan_new_chat(&p, &pick, &payload, &ask, &env, Instant::default()).is_some()
        };
        let work = root.join("work");
        let work = work.to_str().unwrap();
        assert!(plan(work, |_| true));
        assert!(!plan(work, |_| false), "a network or removable drive");
        for share in [
            r"\\srv\x",
            "//srv/x",
            r"\\?\C:\Windows",
            "work",
            "C:work",
            "",
        ] {
            assert!(
                !plan(share, |_| panic!("asked of no drive letter")),
                "{share:?}"
            );
        }
        assert!(!p.queue_dir().exists(), "a plan writes nothing");
        let _ = fs::remove_dir_all(&root);
    }
}

/// What [Invoke-ChatqReadAct](src/phone-board.ps1) sends the answer of: the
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
