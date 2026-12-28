//! The phone board's compose acts, [Invoke-ChatqCompose](src/phone-board.ps1):
//! the save they share with the board's `send`, `continue` and `new`
//! ([Poller::keep_compose]), the end they share ([Phone::compose_done]), and
//! the acts planned here, a [Plan] variant and a method each way a family:
//! planned before the save ([Poller::plan_act]) and run after it
//! ([Phone::composed]). `status` is the report as the ack's words, with no
//! push; `answer` is [Invoke-ChatqAskReply](src/ask.ps1) of the handle's chat,
//! acked, and pushed only where refused; `read` and `earlier` send the handle's
//! chat's last answer and the talk before it ([chatq_send::down::Look]), read
//! before the save and acked only where refused; the job buttons are
//! [chatq_core::phonejob::plan_job_act]'s. An act not in [TAKEN] is the `reply`
//! step's, as is one with no plan and one the save would refuse.

use super::Ctx;
use super::boardlist::Listing;
use super::looping::lanes_of;
use super::reply::{Poller, Reply, Took, replayed};
use super::replyact::Phone;
use chatq_core::board::Block;
use chatq_core::config::read_config;
use chatq_core::jobs::get_jobs;
use chatq_core::json::{get, ieq, to_ps_string};
use chatq_core::phonejob::{JobActPlan, plan_job_act};
use chatq_core::replyacts::{self as acts, AskSource};
use chatq_core::replyconfig::{self, ReplyConfig};
use chatq_core::replystate::{self, ComposeMsg, Error as StateError, Pick};
use chatq_core::state::WatchState;
use chatq_core::time::{Instant, Zone};
use chatq_send::answer::ts_double;
use chatq_send::down::{Look, plan_earlier, plan_read};
use serde_json::Value;

/// The acts [Poller::take_act] takes.
const TAKEN: &[&str] = &[
    "status", //
    "board", "answer", "read", "earlier", "seen", "unseen", "now", "skip", "stop", "retry",
    "allow",
];

/// Whether `act` is one of [TAKEN], in any case.
pub(super) fn takes(act: &str) -> bool {
    TAKEN.iter().any(|a| ieq(act, a))
}

/// What an act is planned to do.
pub enum Plan {
    /// `status`: the lanes its report names
    Status(Vec<(String, Block)>),
    /// `answer`: the handle's chat
    Answer(Box<Pick>),
    /// `read` and `earlier`: what was read, and when
    Look(Box<Look>, Instant),
    /// `now`, `skip`, `stop`, `retry`, `allow`: the handle's job
    Job(Box<JobActPlan>),
    /// `board`: built, its handles not yet saved
    Board(Box<Listing>),
    /// `seen` and `unseen`: the dot of the handle's chat
    Mark(Box<chatq_core::phoneboard::Mark>),
}

/// An act saved, and what is left of it. It holds the phone's message: no
/// Debug.
pub struct Composed {
    /// the compose message's id, which the answer goes down under
    pub cid: String,
    /// the act as the phone sent it
    pub act: String,
    /// one of the day's down messages was there for the answer
    pub budget: bool,
    /// the sends ntfy.sh refused, as the message reported them
    pub limited: Option<i64>,
    pub payload: Value,
    /// the message as the phone posted it, which an answer's hook opens again
    pub raw: String,
    pub plan: Plan,
}

/// What an act came to.
pub(super) struct Done {
    pub ok: bool,
    /// the ack's words
    pub say: String,
    /// the push's, where they must say less than the ack's
    pub push: Option<String>,
    /// the job the push is about, whose `seq` the ack names
    pub job: Option<Value>,
}

/// What [Poller::keep_compose] saved.
pub(super) struct Saved {
    pub budget: bool,
    pub limited: Option<i64>,
    /// replies.log's: the rate limit the phone reported, the message taken,
    /// and that it goes unanswered
    pub lines: Vec<String>,
}

/// Why a message was not saved.
enum Unkept {
    /// PowerShell refuses it, in its own words
    Refused,
    State(StateError),
}

impl From<StateError> for Unkept {
    fn from(e: StateError) -> Unkept {
        Unkept::State(e)
    }
}

impl Poller {
    /// The one save [Receive-ChatqCompose](src/phone-board.ps1) makes of the
    /// message `payload`, ntfy's `id`, before anything is acted on
    /// ([replystate::ReplyState::receive_compose]). Err is what became of a
    /// message not saved.
    pub(super) fn keep_compose(
        &mut self,
        ctx: &Ctx,
        rc: &ReplyConfig,
        (id, payload): (&str, &Value),
        now: Instant,
    ) -> Result<Saved, Box<Took>> {
        let zone = Zone::Local;
        let field = |n: &str| to_ps_string(get(Some(payload), n));
        let (nonce, act) = (field("nonce"), field("act"));
        let (handle, short_id) = (field("h"), field("id"));
        let m = ComposeMsg {
            id,
            nonce: &nonce,
            act: &act,
            handle: &handle,
            short_id: &short_id,
            n: get(Some(payload), "n").and_then(Value::as_i64),
            sent: ts_double(get(Some(payload), "ts"), ctx.fl),
            on: rc.compose,
            kept: rc.keep.is_some(),
            down_per_day: rc.down_per_day,
            zone,
        };
        let hours = rc.hours.unwrap_or(0.0);
        let got = replystate::try_use_state(&ctx.p, hours, now, ctx.fl, zone, |s| {
            s.receive_compose(&m, now).ok_or(Unkept::Refused)
        });
        let budget = match got {
            Ok(budget) => budget,
            Err(Unkept::Refused) => return Err(Box::new(Took::HandOver)),
            Err(Unkept::State(e @ StateError::PsOnly(_))) => {
                self.say_ps_only(ctx, &e);
                return Err(Box::new(Took::HandOver));
            }
            Err(Unkept::State(e)) => return Err(Box::new(Took::Unsaved(e))),
        };
        let limited = acts::limited_count(payload, ctx.fl);
        let mut lines: Vec<String> = limited.map(acts::limited_line).into_iter().collect();
        lines.push(acts::compose_line(id, &act, get(Some(payload), "h")));
        if !budget {
            lines.push(acts::compose_unanswered(id));
        }
        Ok(Saved {
            budget,
            limited,
            lines,
        })
    }

    /// [Poller::take] of an act of [TAKEN]: planned first, then saved. A
    /// replay this process has seen is only moved past.
    pub(super) fn take_act(
        &mut self,
        ctx: &Ctx,
        w: &WatchState,
        rc: &ReplyConfig,
        (id, message, cid, payload): (&str, &str, String, Value),
        now: Instant,
    ) -> Took {
        let field = |n: &str| to_ps_string(get(Some(&payload), n));
        let (nonce, act) = (field("nonce"), field("act"));
        if nonce.is_empty() {
            return Took::HandOver;
        }
        if w.reply_seen(&nonce) {
            return replayed(ctx, rc, id, nonce, now);
        }
        let Some(plan) = self.plan_act(ctx, rc, &act, &payload, now) else {
            return Took::HandOver;
        };
        let saved = match self.keep_compose(ctx, rc, (id, &payload), now) {
            Ok(saved) => saved,
            Err(took) => return *took,
        };
        Took::Saved {
            nonce,
            lines: saved.lines,
            reply: Some(Reply::Board(Box::new(Composed {
                cid,
                act,
                budget: saved.budget,
                limited: saved.limited,
                payload,
                raw: message.to_string(),
                plan,
            }))),
        }
    }

    /// Everything that can leave an act to the step, read before the save.
    fn plan_act(
        &mut self,
        ctx: &Ctx,
        rc: &ReplyConfig,
        act: &str,
        payload: &Value,
        now: Instant,
    ) -> Option<Plan> {
        match act.to_ascii_lowercase().as_str() {
            "status" => plan_status(ctx, now),
            "answer" => self.plan_answer(ctx, payload, now),
            a @ ("read" | "earlier") => self.plan_look(ctx, rc, a, payload, now),
            "now" | "skip" | "stop" | "retry" | "allow" => self.plan_job(ctx, act, payload, now),
            "board" => self.plan_board(ctx, now),
            "seen" | "unseen" => self.plan_mark(ctx, act, payload, now),
            _ => None,
        }
    }

    /// The handle's chat. None too for an answer with text this PowerShell
    /// reads as a time.
    fn plan_answer(&mut self, ctx: &Ctx, payload: &Value, now: Instant) -> Option<Plan> {
        if acts::dated(payload, ctx.fl) {
            return None;
        }
        let (st, _, _) = self.planning(ctx)?;
        let h = to_ps_string(get(Some(payload), "h"));
        let pick = st.compose_pick("answer", &h, now)?;
        Some(Plan::Answer(Box::new(pick)))
    }

    /// The handle's chat, read ([plan_read], [plan_earlier]).
    fn plan_look(
        &mut self,
        ctx: &Ctx,
        rc: &ReplyConfig,
        act: &str,
        payload: &Value,
        now: Instant,
    ) -> Option<Plan> {
        let (st, _, env) = self.planning(ctx)?;
        let h = to_ps_string(get(Some(payload), "h"));
        let pick = st.compose_pick(act, &h, now)?;
        let (full, max) = (rc.full, i64::from(rc.full_max));
        let look = if act == "read" {
            plan_read(&ctx.p, &env, &pick, full, max)
        } else {
            let from = get(Some(payload), "from");
            let of = (&pick, replystate::is_alert_id(&h));
            plan_earlier(&ctx.p, &env, of, from, full, max)
        };
        Some(Plan::Look(Box::new(look?), now))
    }
}

impl Poller {
    /// The handle's job, as [plan_job_act] judges it under the phone's cap.
    fn plan_job(&mut self, ctx: &Ctx, act: &str, payload: &Value, now: Instant) -> Option<Plan> {
        let (st, cap, env) = self.planning(ctx)?;
        let h = to_ps_string(get(Some(payload), "h"));
        let pick = st.compose_pick(act, &h, now)?;
        let plan = plan_job_act(&ctx.p, &pick, act, &cap, &env, now)?;
        Some(Plan::Job(Box::new(plan)))
    }
}

/// The lanes, as an alert's `status` reads them; None where the scan fails.
fn plan_status(ctx: &Ctx, now: Instant) -> Option<Plan> {
    let jobs = get_jobs(&ctx.p.queue_dir(), ctx.fl, Zone::Local);
    lanes_of(ctx, &jobs, now).map(Plan::Status)
}

impl Phone<'_, '_> {
    /// A saved act: the toast of the rate limit the phone reported, the act,
    /// and its end. With the day's down messages used an act that is nothing
    /// but an answer is not done.
    pub(super) fn composed(&mut self, w: &mut WatchState, c: &Composed) -> Result<(), String> {
        if let Some(n) = c.limited {
            self.toast_limited(n);
        }
        if !c.budget && acts::needs_budget(&c.act) {
            return Ok(());
        }
        let done = match &c.plan {
            Plan::Status(lanes) => self.board_status(lanes)?,
            Plan::Answer(pick) => self.board_answer(w, c, pick)?,
            Plan::Look(look, at) => return self.board_look(w, c, look, *at),
            Plan::Job(plan) => self.board_job(plan)?,
            // sends its own down body
            Plan::Board(listing) => return self.board_list(w, c, listing),
            Plan::Mark(mark) => self.board_mark(mark)?,
        };
        self.compose_done(w, &c.cid, &c.act, c.budget, done)
    }

    fn board_status(&mut self, lanes: &[(String, Block)]) -> Result<Done, String> {
        Ok(Done {
            ok: true,
            say: self.status_say(lanes)?,
            push: None,
            job: None,
        })
    }

    fn board_answer(
        &mut self,
        w: &mut WatchState,
        c: &Composed,
        pick: &Pick,
    ) -> Result<Done, String> {
        let text = |v: &Option<String>| v.clone().unwrap_or_default();
        let (session, title) = (text(&pick.session_id), text(&pick.title));
        let source = AskSource {
            session_id: &session,
            title: &title,
            path: pick.path.as_deref(),
            cwd: pick.cwd.as_deref(),
            home: pick.home.as_ref().and_then(Option::as_deref),
        };
        let (ok, say) = self.ask(
            w,
            &source,
            "board",
            (&c.payload, &c.raw),
            chrono::Utc::now(),
        )?;
        Ok(Done {
            ok,
            say,
            push: None,
            job: None,
        })
    }

    /// A `read` or an `earlier`: a refusal ends as any act's; else the body
    /// goes on the down topic with no ack and no push, and a `read` that went
    /// leaves the handle's chat as the phone now has it.
    fn board_look(
        &mut self,
        w: &mut WatchState,
        c: &Composed,
        look: &Look,
        at: Instant,
    ) -> Result<(), String> {
        if let Look::Refused(say) = look {
            let done = Done {
                ok: false,
                say: say.to_string(),
                push: None,
                job: None,
            };
            return self.compose_done(w, &c.cid, &c.act, c.budget, done);
        }
        let tag = self.job.as_deref();
        let (sent, spent) = self.live.sending(tag, None, |sender, carry| {
            sender.compose_look(carry, &c.cid, look)
        })?;
        if let Some(line) = spent {
            self.log(&line);
        }
        if let Look::Read { path, len, .. } = look
            && sent
        {
            let h = to_ps_string(get(Some(&c.payload), "h"));
            let ctx = self.live.ctx;
            let hours = replyconfig::read_in(
                &read_config(&ctx.p.config(), ctx.fl),
                at,
                ctx.fl,
                Zone::Local,
            )
            .hours
            .unwrap_or(0.0);
            // a save that fails is let go: the answer went
            let _ = replystate::use_state(&ctx.p, hours, at, ctx.fl, Zone::Local, |s| {
                s.set_pick_seen(&h, at, path, *len)
            });
        }
        Ok(())
    }

    fn board_job(&mut self, plan: &JobActPlan) -> Result<Done, String> {
        let ctx = self.live.ctx;
        let got = plan
            .run(&ctx.p, ctx.fl, Zone::Local, chrono::Utc::now())
            .map_err(|e| e.to_string())?;
        if let Some(line) = &got.trouble {
            ctx.dlog(line);
        }
        Ok(Done {
            ok: got.ok,
            say: got.say,
            push: None,
            job: got.job,
        })
    }

    /// The end of [Invoke-ChatqCompose](src/phone-board.ps1): the words
    /// logged, the board kept for a resend dropped, the ack on the down topic
    /// and the push ([acts::compose_end]). Err is where the ack could not be
    /// tried at all.
    pub(super) fn compose_done(
        &mut self,
        w: &mut WatchState,
        cid: &str,
        act: &str,
        budget: bool,
        done: Done,
    ) -> Result<(), String> {
        self.log(&format!("-> {}", done.say));
        let end = acts::compose_end(act, done.ok, &done.say);
        self.live.board_stale |= end.drop_board;
        if end.drop_board {
            self.live.board_cache = None;
        }
        if budget {
            let seq = done.job.as_ref().and_then(|j| j["seq"].as_i64());
            let tag = self.job.as_deref();
            let spent = self.live.sending(tag, None, |sender, carry| {
                sender.compose_ack(carry, cid, act, done.ok, &done.say, seq.unwrap_or(0))
            })?;
            if let Some(line) = spent {
                self.log(&line);
            }
        }
        if let Some(no_link) = end.no_link {
            let words = done.push.as_deref().unwrap_or(&done.say);
            self.push(w, words, done.job, no_link);
        }
        Ok(())
    }
}
