//! What a phone reply chatqd saved comes to ([reply::Reply]), through a
//! [Live]: [Invoke-ChatqReply](src/phone.ps1)'s ping, skip, stop and wake,
//! [Invoke-ChatqPermitReply](src/permit.ps1) and
//! [Invoke-ChatqAskReply](src/ask.ps1), its retry and allow, and the push
//! that says how it went; its status, the queue and the usage in that push;
//! its read, which sends the chat's answer down and pushes nothing;
//! and the board's `send`, `continue` and `new` as
//! [Invoke-ChatqCompose](src/phone-board.ps1) ends them, with their ack. The
//! words and the checks are [chatq_core::replyacts]'s; a prompt's, a send's,
//! a continue's and a new chat's job, and a retry's and an allow's requeue,
//! [chatq_core::phonejob]'s. The trusted pairing after a batch is
//! [chatq_send::pairing]'s. The board's other acts are
//! [super::boardact]'s, which ends every one of them as `send` ends here.

use super::boardact::Done;
use super::looping::{Live, holds_of};
use super::reply::{Effects, Reply, Sending, Taken};
use super::runio::RunLive;
use super::step::{self, Outcome};
use super::{Ctx, probe};
use chatq_core::answered::close_answered;
use chatq_core::askhook::leftovers::alive_by_process;
use chatq_core::askhook::{gates, request};
use chatq_core::askpending;
use chatq_core::autoscan::scan::auto_when;
use chatq_core::board;
use chatq_core::fsx::{read_json, save_text, write_ascii_line};
use chatq_core::jobedit;
use chatq_core::jobs::{self, Written, state_in};
use chatq_core::json::ieq;
use chatq_core::live::procs;
use chatq_core::live::transcript::{find_transcript_in, slug_in};
use chatq_core::live::types::Proc;
use chatq_core::log::write_reply_log;
use chatq_core::permit::Where;
use chatq_core::permitlive;
use chatq_core::phonejob::{ReplyPlan, RequeuePlan, read_job};
use chatq_core::replyacts::{self as acts, Act, AskSaid, AskSource, Wake};
use chatq_core::replystate::{self, AlertEntry, Error as StateError};
use chatq_core::state::WatchState;
use chatq_core::time::{Instant, Zone, stamp_utc};
use chatq_send::Alert;
use chatq_send::answer::ts_double;
use chatq_send::pairing;
use chatq_send::reply::job_mark;
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::{fmt, io};

/// The effects of one poll.
pub(super) struct Phone<'h, 'c> {
    pub live: &'h mut Live<'c>,
    /// the loop's pass, which a step's record names
    pub pass: u32,
    /// the poll's `-Quick`
    pub quick: bool,
    /// `"#<seq>"` of the run the poll happens inside
    pub job: Option<String>,
}

impl Effects for Phone<'_, '_> {
    fn step(&mut self, op: &str, w: &WatchState, args: Value) -> Outcome {
        // one Send now throttle and one rate limit toast a day for both: the
        // step is told chatqd's last of each, and says its own back
        let mut args = args;
        time_to_step("wakeAt", self.live.wake_asked, &mut args);
        time_to_step("limitedAt", self.live.limited_toasted, &mut args);
        board_to_step(self.live.board_stale, &mut args);
        let out = step::run(self.live.ctx, self.pass, op, self.job.as_deref(), w, args);
        time_from_step("wakeAt", &out, &mut self.live.wake_asked);
        time_from_step("limitedAt", &out, &mut self.live.limited_toasted);
        board_from_step(&out, &mut self.live.board_stale);
        // a step may have changed what the kept board shows
        self.live.board_cache = None;
        out
    }

    fn act(&mut self, w: &mut WatchState, reply: &Reply) -> Result<(), String> {
        match reply {
            // a refusal gets no new link
            Reply::Refused(say) => self.push(w, say, None, true),
            Reply::Push(cid, payload) => {
                let lines = self.live.sending(self.job.as_deref(), None, |sender, _| {
                    sender.push_act(cid, payload)
                })?;
                for line in lines {
                    self.log(&line);
                }
            }
            Reply::Act(t) => {
                let say = self.run(w, t)?;
                self.log(&format!("-> {say}"));
                // the job as it is now, else the chat the alert was about
                let moved = t.act == Act::MovedOn;
                let about = self.find(&t.entry).or_else(|| {
                    acts::about_live(false, &t.entry, moved).then(|| acts::live_job(&t.entry))
                });
                self.push(w, &say, about, false);
            }
            Reply::Prompt(p) => self.prompt(w, &p.0, &p.1),
            Reply::Requeue(r) => self.requeue(w, &r.0, &r.1)?,
            Reply::Read(r) => self.read(&r.0, &r.1)?,
            Reply::Status(r) => self.status(w, &r.0, &r.1)?,
            Reply::Send(s) => self.send(w, s)?,
            Reply::Board(c) => self.composed(w, c)?,
            // its own lines go to replies.log; nothing comes of a pairing
            // that is not trusted
            Reply::Trusted => {
                let quick = self.quick;
                let tag = self.job.as_deref();
                self.live.sending(tag, Some(w), |sender, carry| {
                    let _ = pairing::confirm_trusted(sender, carry, quick);
                })?;
            }
        }
        Ok(())
    }
}

/// A time chatqd and the `reply` step each keep of what is done only so
/// often, as the step's arg `name`: `wakeAt`, PowerShell's
/// `$script:ChatqPhoneWakeAt`, and `limitedAt`, its
/// `$script:ChatqPhoneLimitedAt`.
fn time_to_step(name: &str, last: Option<Instant>, args: &mut Value) {
    if let Some(at) = last {
        args[name] = stamp_utc(at).into();
    }
}

/// The later of chatqd's time and the `name` a step answered with.
fn time_from_step(name: &str, out: &Outcome, last: &mut Option<Instant>) {
    if let Outcome::Ok(_, result) = out
        && let Some(at) = result.get(name).and_then(Value::as_str)
        && let Ok(at) = DateTime::parse_from_rfc3339(at)
    {
        *last = (*last).max(Some(at.with_timezone(&Utc)));
    }
}

/// The `reply` step's `dropBoard`: chatqd changed the queue since the step
/// that kept a board for a resend (`$script:ChatqBoardCache`), so that one is
/// not sent again.
fn board_to_step(stale: bool, args: &mut Value) {
    if stale {
        args["dropBoard"] = true.into();
    }
}

/// A step that answered has dropped it.
fn board_from_step(out: &Outcome, stale: &mut bool) {
    if let Outcome::Ok(..) = out {
        *stale = false;
    }
}

/// Whether the chat `sid` under the config dir `home` is on a prompt at the
/// PC, as its live entry says.
fn waits(ctx: &Ctx) -> impl Fn(&str, &str) -> bool + '_ {
    |home, sid| {
        RunLive::from_ctx(ctx).live_sessions(home).is_ok_and(|all| {
            all.iter()
                .any(|e| ieq(&e.session_id, sid) && ieq(&e.status, "waiting"))
        })
    }
}

/// Why a permit answer was not saved: the registry, or the answer file.
enum Unsaved {
    State(StateError),
    Answer(PathBuf, io::Error),
}

impl From<StateError> for Unsaved {
    fn from(e: StateError) -> Self {
        Unsaved::State(e)
    }
}

impl fmt::Display for Unsaved {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Unsaved::State(e) => e.fmt(f),
            Unsaved::Answer(path, e) => write!(f, "{}: {e}", path.display()),
        }
    }
}

impl Phone<'_, '_> {
    pub(super) fn log(&self, line: &str) {
        let logs = self.live.ctx.p.log_dir();
        write_reply_log(&logs, line, Utc::now(), Zone::Local);
    }

    /// The `reply` alert: priority 1, loud.
    pub(super) fn push(
        &mut self,
        w: &mut WatchState,
        say: &str,
        job: Option<Value>,
        no_reply: bool,
    ) {
        let alert = Alert {
            job,
            loud: true,
            quick: self.quick,
            no_reply,
            ..Alert::new("reply", say, 1)
        };
        self.live.alert(self.job.as_deref(), w, &alert);
    }

    /// A saved prompt: its job ([ReplyPlan::run]) and the push that says so,
    /// about the new job with no link to answer, else about what the alert
    /// was about.
    fn prompt(&mut self, w: &mut WatchState, entry: &AlertEntry, plan: &ReplyPlan) {
        let ctx = self.live.ctx;
        let got = plan.run(&ctx.p, ctx.fl, Zone::Local, Utc::now(), waits(ctx));
        if let Some(line) = &got.trouble {
            self.log(line);
        }
        self.log(&format!("-> {}", got.say));
        let queued = got.about.is_some();
        let about = got.about.or_else(|| {
            self.find(entry)
                .or_else(|| entry.live.then(|| acts::live_job(entry)))
        });
        self.push(w, &got.say, about, queued);
    }

    /// A saved retry or allow: its one write ([RequeuePlan::run]) and the
    /// push that says how it went, about the job as it is now, else the chat
    /// where you run it yourself or went on in it.
    fn requeue(
        &mut self,
        w: &mut WatchState,
        entry: &AlertEntry,
        plan: &RequeuePlan,
    ) -> Result<(), String> {
        let ctx = self.live.ctx;
        let got = plan
            .run(&ctx.p, entry, ctx.fl, Zone::Local, Utc::now())
            .map_err(|e| e.to_string())?;
        self.log(&format!("-> {}", got.say));
        let about = self
            .find(entry)
            .or_else(|| acts::about_live(false, entry, got.moved).then(|| acts::live_job(entry)));
        self.push(w, &got.say, about, false);
        Ok(())
    }

    /// A saved `read`: the whole answer on the down topic again, or the ack
    /// that says why not ([chatq_send::Sender::read_act]). No push: the page
    /// is open and waiting.
    fn read(&mut self, aid: &str, entry: &AlertEntry) -> Result<(), String> {
        let ctx = self.live.ctx;
        let job = read_job(&ctx.p, entry, ctx.fl, Zone::Local);
        let tag = self.job.as_deref();
        let unanswered = self.live.sending(tag, None, |sender, carry| {
            sender.read_act(carry, aid, &entry.event, job.as_ref())
        })?;
        if let Some(line) = unanswered {
            self.log(&line);
        }
        Ok(())
    }

    /// A saved `status`: the jobs answered in their chats closed, then the
    /// queue and the usage, pushed ([board::phone_status]).
    fn status(
        &mut self,
        w: &mut WatchState,
        entry: &AlertEntry,
        lanes: &[(String, board::Block)],
    ) -> Result<(), String> {
        // what the push is about, read before anything closes, as PowerShell
        // holds the alert's job from before its report
        let about = self
            .find(entry)
            .or_else(|| acts::about_live(false, entry, false).then(|| acts::live_job(entry)));
        let say = self.status_say(lanes)?;
        self.log(&format!("-> {say}"));
        self.push(w, &say, about, false);
        Ok(())
    }

    /// [Get-ChatqPhoneStatusReport](src/phone.ps1): the jobs answered in their
    /// chats closed, then the queue and the usage in words.
    pub(super) fn status_say(
        &mut self,
        lanes: &[(String, board::Block)],
    ) -> Result<String, String> {
        let ctx = self.live.ctx;
        let (fl, zone, now) = (ctx.fl, Zone::Local, Utc::now());
        let dir = ctx.p.queue_dir();
        let mut jobs = jobs::get_jobs(&dir, fl, zone);
        if close_answered(&ctx.p, &jobs, fl, zone, now) {
            jobs = jobs::get_jobs(&dir, fl, zone);
        }
        let tag = self.job.as_deref();
        let usage = self
            .live
            .sending(tag, None, |sender, _| sender.status_usage(lanes))?;
        let (reserve, spare) = holds_of(&ctx.p, &jobs, now, fl);
        Ok(board::phone_status(
            &jobs,
            lanes,
            &reserve,
            &spare,
            self.live.slots(),
            usage.as_deref(),
            now,
            fl,
            zone,
            &ctx.culture,
        ))
    }

    /// A saved `send`, `continue` or `new`: the toast of the rate limit the
    /// phone reported, the job ([BoardPlan::run]), then the ack on the down
    /// topic and the push - which for a new chat names neither its title nor
    /// its folder - about the new job with no link to answer
    /// ([Phone::compose_done]).
    fn send(&mut self, w: &mut WatchState, s: &Sending) -> Result<(), String> {
        if let Some(n) = s.limited {
            self.toast_limited(n);
        }
        let ctx = self.live.ctx;
        let got = s
            .plan
            .run(&ctx.p, ctx.fl, Zone::Local, Utc::now(), waits(ctx));
        if let Some(line) = &got.trouble {
            self.log(line);
        }
        let done = Done {
            ok: got.about.is_some(),
            say: got.say,
            push: got.push,
            job: got.about,
        };
        self.compose_done(w, &s.cid, &s.act, s.budget, done)
    }

    /// [Write-ChatqPhoneLimited](src/phone-board.ps1)'s toast, once a day at
    /// most; its line is logged already.
    pub(super) fn toast_limited(&mut self, n: i64) {
        let now = Utc::now();
        let day = TimeDelta::hours(24);
        if self.live.limited_toasted.is_some_and(|t| now - t < day) {
            return;
        }
        self.live.limited_toasted = Some(now);
        let text = acts::limited_toast(n);
        let shown = self.live.sending(self.job.as_deref(), None, |sender, _| {
            sender.env.toast(acts::LIMITED_TITLE, &text)
        });
        if let Err(e) = shown.and_then(|r| r) {
            self.live
                .ctx
                .dlog(&format!("the rate limit toast did not show: {e}"));
        }
    }

    /// [Find-ChatqJob](src/queue.ps1) `-Exact` of the alert's job.
    fn find(&self, entry: &AlertEntry) -> Option<Value> {
        let id = entry.job_id.as_deref().filter(|s| !s.is_empty())?;
        let ctx = self.live.ctx;
        let all = jobs::get_jobs(&ctx.p.queue_dir(), ctx.fl, Zone::Local);
        jobs::find_exact(&all, id).cloned()
    }

    /// One act: what the push says. Err is where PowerShell's would throw.
    fn run(&mut self, w: &mut WatchState, t: &Taken) -> Result<String, String> {
        let (fl, zone, now) = (self.live.ctx.fl, Zone::Local, Utc::now());
        let entry = &t.entry;
        match t.act {
            Act::Ping => {
                let ts = ts_double(chatq_core::json::get(Some(&t.payload), "ts"), fl);
                acts::ping_say(&Where::from_os().machine, ts, now)
                    .ok_or_else(|| "its time does not fit an [int] of seconds".to_string())
            }
            Act::Skip | Act::Stop => {
                if entry.live {
                    return Ok(acts::live_refused_say(&t.name));
                }
                let job = self.find(entry);
                if let Some(j) = &job {
                    let mark = job_mark(Some(j), fl, zone)?.unwrap_or_default();
                    if acts::job_moved(entry.mark.as_deref().unwrap_or(""), &mark) {
                        return Ok(acts::moved_say(j, &t.name));
                    }
                }
                let label = acts::job_label(job.as_ref(), entry);
                if t.act == Act::Skip {
                    self.skip(entry, job, &label, now)
                } else {
                    self.stop(job, &label, now)
                }
            }
            Act::Wake => Ok(self.wake(entry, now)),
            Act::Permit | Act::Refuse => Ok(self.permit(t, now)),
            Act::Answer => self.answer(w, t, now),
            // nothing was judged: the branch's words alone
            Act::MovedOn => Ok(acts::typed_say(self.find(entry).as_ref(), entry, &t.name)),
            Act::LiveRefused => Ok(acts::live_refused_say(&t.name)),
        }
    }

    fn skip(
        &self,
        entry: &AlertEntry,
        job: Option<Value>,
        label: &str,
        now: Instant,
    ) -> Result<String, String> {
        if let Err(say) = acts::skip_check(job.as_ref(), label) {
            return Ok(say);
        }
        let Some(job) = job else {
            return Ok(format!("{label} is gone - nothing to skip"));
        };
        let ctx = self.live.ctx;
        let when = auto_when(&ctx.p.auto_dir(), &job, ctx.fl);
        let id = chatq_core::json::to_ps_string(chatq_core::json::get(Some(&job), "id"));
        let written = jobs::finish_job(
            &ctx.p,
            &id,
            (&acts::SKIP_FROM, "skipped", acts::SKIP_WHY),
            acts::skip_result(),
            (ctx.fl, now, Some(Zone::Local)),
        )
        .map_err(|e| e.to_string())?;
        Ok(match written {
            Written::Saved(_) => acts::skip_done_say(&job, when),
            // it changed under us: what a fresh read shows
            Written::Left => {
                let fresh = self.find(entry);
                let label = acts::job_label(fresh.as_ref(), entry);
                acts::skip_check(fresh.as_ref(), &label)
                    .err()
                    .unwrap_or_else(|| {
                        let state = fresh
                            .as_ref()
                            .and_then(|j| j["state"].as_str())
                            .unwrap_or("gone");
                        format!("{label} is {state} - nothing to skip")
                    })
            }
        })
    }

    fn stop(&self, job: Option<Value>, label: &str, now: Instant) -> Result<String, String> {
        if let Err(say) = acts::stop_check(job.as_ref(), label) {
            return Ok(say);
        }
        let Some(job) = job else {
            return Ok(format!("{label} is gone - nothing to stop"));
        };
        let ctx = self.live.ctx;
        // chatqd is the watcher, so it is alive: the run is asked to stop
        let stopped = jobedit::stop_run(&ctx.p, &job, (ctx.fl, Zone::Local, now), true)
            .map_err(|e| e.to_string())?;
        Ok(acts::stop_done_say(&job, stopped))
    }

    /// [Invoke-ChatqReplyWake](src/phone-extras.ps1)
    fn wake(&mut self, entry: &AlertEntry, now: Instant) -> String {
        let ctx = self.live.ctx;
        let queued = || {
            jobs::get_jobs(&ctx.p.queue_dir(), ctx.fl, Zone::Local)
                .iter()
                .filter(|j| state_in(j, &["queued"]))
                .count()
        };
        match acts::wake(entry, self.live.wake_asked, now, queued) {
            Wake::Say(say) => say,
            Wake::Send(say) => {
                // [Send-ChatqWake](src/watcher.ps1): the loop's look sees it
                if let Err(e) = write_ascii_line(&ctx.p.wake(), "now") {
                    ctx.dlog(&format!("data/wake not written: {e}"));
                }
                self.live.wake_asked = Some(now);
                say
            }
        }
    }

    /// [Invoke-ChatqPermitReply](src/permit.ps1): the answer file is on disk
    /// before the entry says answered, both under replies.lock.
    fn permit(&self, t: &Taken, now: Instant) -> String {
        if let Some(say) = acts::permit_none(&t.entry, &t.payload) {
            return say;
        }
        let ctx = self.live.ctx;
        let zone = Zone::Local;
        let job = self.find(&t.entry);
        let live_dir = ctx.p.permit_live_dir();
        let ask = acts::PermitAsk {
            aid: &t.aid,
            entry: &t.entry,
            payload: &t.payload,
            raw: &t.raw,
            job: job.as_ref(),
            now,
            zone,
            culture: &ctx.culture,
            fl: ctx.fl,
            live_dir: &live_dir,
        };
        let live = t
            .entry
            .permit
            .as_ref()
            .and_then(|p| p.run.as_deref())
            .is_some_and(|r| ieq(r, permitlive::LIVE));
        let dir = if live {
            live_dir.clone()
        } else {
            ctx.p
                .permit_dir()
                .join(t.entry.job_id.as_deref().unwrap_or(""))
        };
        let said = replystate::try_use_state(&ctx.p, 0.0, now, ctx.fl, zone, |st| {
            acts::permit_reply::<Unsaved>(
                st,
                &ask,
                |rid| read_json(&dir.join(format!("{rid}.req.json")), ctx.fl),
                |rid, file| {
                    let path = dir.join(format!("{rid}.ans.json"));
                    save_text(&path, &file.to_string()).map_err(|e| Unsaved::Answer(path, e))
                },
            )
        });
        match said {
            Ok(said) => {
                if let Some(line) = &said.log {
                    self.log(line);
                }
                said.say
            }
            Err(e) => {
                self.log(&format!("permit: the answer could not be saved - {e}"));
                acts::PERMIT_UNSAVED.to_string()
            }
        }
    }

    /// [Get-ChatqAskTranscript](src/ask.ps1): the chat's own transcript,
    /// else where Claude Code keeps it.
    fn transcript(&self, source: &AskSource) -> Option<PathBuf> {
        let own = source.path.filter(|s| !s.is_empty());
        if let Some(p) = own.map(PathBuf::from).filter(|p| p.is_file()) {
            return Some(p);
        }
        let sid = Some(source.session_id).filter(|s| !s.is_empty())?;
        let cwd = source.cwd.filter(|s| !s.is_empty())?;
        let ctx = self.live.ctx;
        let home = source
            .home
            .filter(|s| !s.is_empty())
            .map_or_else(|| probe::claude_home(ctx), PathBuf::from);
        let direct = home
            .join("projects")
            .join(slug_in(cwd, ctx.fl))
            .join(format!("{sid}.jsonl"));
        if direct.exists() {
            return Some(direct);
        }
        find_transcript_in(&home, cwd, sid, ctx.fl)
    }

    /// [Invoke-ChatqAskReply](src/ask.ps1) of an answer to an alert.
    fn answer(&mut self, w: &mut WatchState, t: &Taken, now: Instant) -> Result<String, String> {
        let e = &t.entry;
        let source = AskSource {
            session_id: e.session_id.as_deref().unwrap_or(""),
            title: e.title.as_deref().unwrap_or(""),
            path: e.path.as_deref(),
            cwd: e.cwd.as_deref(),
            home: e.home.as_ref().and_then(Option::as_deref),
        };
        let (_, say) = self.ask(w, &source, "alert", (&t.payload, &t.raw), now)?;
        Ok(say)
    }

    /// [Invoke-ChatqAskReply](src/ask.ps1) of the answer `payload`, posted as
    /// `raw`, to the chat `source`, `via` an alert or the board: whether it
    /// went to the hook, and the words.
    pub(super) fn ask(
        &mut self,
        w: &mut WatchState,
        source: &AskSource,
        via: &str,
        (payload, raw): (&Value, &str),
        now: Instant,
    ) -> Result<(bool, String), String> {
        let ctx = self.live.ctx;
        let (fl, zone) = (ctx.fl, Zone::Local);
        let tp = self.transcript(source);
        let dir = ctx.p.ask_dir();
        let rid = chatq_core::json::to_ps_string(chatq_core::json::get(Some(payload), "rid"));
        let req_path = dir.join(format!("{rid}.req.json"));
        let req = acts::ask_rid_ok(&rid)
            .then(|| read_json(&req_path, fl))
            .flatten();
        let config = read_json(&ctx.p.config(), fl).unwrap_or_else(|| json!({}));
        let ask = acts::AskAsk {
            config: &config,
            payload,
            source,
            via,
            req: req.as_ref(),
            now,
            zone,
            culture: &ctx.culture,
            fl,
        };
        // [Test-ChatqAskHookAlive](src/ask.ps1)
        let alive = |r: &Value| {
            gates::alive_by_lock(r, &dir).unwrap_or_else(|| {
                let table: HashMap<u32, Proc> = procs::table()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|p| (p.pid, p))
                    .collect();
                alive_by_process(r, &table, fl, zone)
            })
        };
        let pending = || {
            let tp = tp.as_deref();
            tp.and_then(|p| askpending::pending_ask(p, fl, zone))
        };
        Ok(match acts::ask_reply(&ask, alive, pending) {
            AskSaid::No { say, log, gone } => {
                if let Some(line) = &log {
                    self.log(line);
                }
                if gone
                    && let Some(o) = read_json(&req_path, fl)
                    && let Some(moved) =
                        request::set_state(&o, "gone", &[], &stamp_utc(now), Some("open"))
                {
                    let _ = save_text(&req_path, &request::text(&moved));
                }
                (false, say)
            }
            AskSaid::Send {
                rid,
                tool_use_id,
                answers,
                say,
                log,
            } => {
                let file = acts::ask_answer_file(&rid, via, raw, now);
                save_text(&dir.join(format!("{rid}.ans.json")), &file.to_string())
                    .map_err(|e| e.to_string())?;
                let answers: Vec<Value> = answers
                    .iter()
                    .map(|(k, v)| json!({"k": k, "v": v}))
                    .collect();
                w.add_ask_sent(
                    &rid,
                    json!({
                        "Rid": rid,
                        "At": stamp_utc(now),
                        "ToolUseId": tool_use_id,
                        "Answers": answers,
                        "Transcript": tp.as_deref().map(|p| p.to_string_lossy()),
                        "SessionId": source.session_id,
                        "Title": source.title,
                    }),
                );
                self.log(&log);
                (true, say)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_drops_the_board_until_one_answers() {
        let mut args = json!({});
        board_to_step(false, &mut args);
        assert_eq!(args, json!({}));
        board_to_step(true, &mut args);
        assert_eq!(args, json!({"dropBoard": true}));
        let mut stale = true;
        board_from_step(&Outcome::NoAnswer(5), &mut stale);
        assert!(stale, "that step kept nothing new");
        let answered = Outcome::Ok(Box::default(), Default::default());
        board_from_step(&answered, &mut stale);
        assert!(!stale);
    }

    #[test]
    fn a_step_is_told_the_last_time_and_says_its_own_back() {
        let at = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        let (first, second) = (at("2026-10-18T10:00:00Z"), at("2026-10-18T10:01:00Z"));
        let mut args = json!({});
        time_to_step("wakeAt", None, &mut args);
        assert_eq!(args, json!({}));
        time_to_step("wakeAt", Some(first), &mut args);
        time_to_step("limitedAt", Some(second), &mut args);
        assert_eq!(args["wakeAt"], stamp_utc(first));
        assert_eq!(args["limitedAt"], stamp_utc(second));

        let ok = |result: Value| {
            let Value::Object(m) = result else {
                panic!("{result}")
            };
            Outcome::Ok(Box::default(), m)
        };
        let mut last = None;
        time_from_step("wakeAt", &ok(json!({"acted": 1})), &mut last);
        assert_eq!(last, None);
        let answered = ok(json!({"wakeAt": stamp_utc(second)}));
        time_from_step("limitedAt", &answered, &mut last);
        assert_eq!(last, None, "each clock takes its own");
        time_from_step("wakeAt", &answered, &mut last);
        assert_eq!(last, Some(second));
        // an older one does not turn the throttle back
        time_from_step(
            "wakeAt",
            &ok(json!({"wakeAt": stamp_utc(first)})),
            &mut last,
        );
        time_from_step("wakeAt", &Outcome::NoAnswer(5), &mut last);
        assert_eq!(last, Some(second));
    }
}
