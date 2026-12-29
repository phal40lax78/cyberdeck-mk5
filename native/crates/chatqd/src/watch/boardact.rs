//! The phone board's compose acts, :
//! the save they share with the board's `send`, `continue` and `new`
//! ([Poller::keep_compose]), the end they share ([Phone::compose_done]), and
//! the acts planned here, a [Plan] variant and a method each way a family:
//! planned before the save ([Poller::plan_act]) and run after it
//! ([Phone::composed]). `status` is the report as the ack's words, with no
//! push; `answer` is the question of the handle's chat answered,
//! acked, and pushed only where refused; `read` and `earlier` send the handle's
//! chat's last answer and the talk before it ([chatq_send::down::Look]), read
//! before the save and acked only where refused; the job buttons are
//! [chatq_core::phonejob::plan_job_act]'s; `list` is [super::boardlist]'s; and
//! `open` is judged by [plan_open](chatq_core::phonejob::plan_open) and done
//! by the overlay's exe ([super::panelexe]), as `archive` and `delete` are:
//! judged here only for the provider and a chat that is gone, decided and
//! done by `--chat-act`, and never tried a second time - an exe that dies is
//! answered from what is on disk. A message the save refuses is answered in
//! the save's words ([Phone::turned]).

use super::boardlist::{ListPlan, Listing};
use super::looping::lanes_of;
use super::reply::{Poller, Reply, Took, replayed};
use super::replyact::Phone;
use super::{Ctx, panelexe};
use chatq_core::board::Block;
use chatq_core::config::read_config;
use chatq_core::jobs::{get_jobs, ps_int};
use chatq_core::json::{get, ieq, to_ps_string};
use chatq_core::live::procs;
use chatq_core::live::registry::{RegistryCache, read_registry, registry_dir};
use chatq_core::openwords::{is_open_end, open_answer};
use chatq_core::phonejob::{JobActPlan, OpenChat, OpenPlan, plan_job_act, plan_open};
use chatq_core::replyacts::{self as acts, AskSource};
use chatq_core::replyconfig::{self, ReplyConfig};
use chatq_core::replystate::{self, ComposeMsg, Error as StateError, Pick};
use chatq_core::state::WatchState;
use chatq_core::time::{Instant, Zone};
use chatq_core::title::format_title;
use chatq_send::answer::ts_double;
use chatq_send::down::{Look, plan_earlier, plan_read};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// The acts [Poller::take_act] takes.
const TAKEN: &[&str] = &[
    "status", //
    "board", "answer", "read", "earlier", "seen", "unseen", "now", "skip", "stop", "retry",
    "allow", "list", "open", "archive", "delete",
];

/// Whether `act` is one of [TAKEN], in any case.
pub(super) fn takes(act: &str) -> bool {
    TAKEN.iter().any(|a| ieq(act, a))
}

/// What an act is planned to do.
pub enum Plan {
    /// nothing: refused, in these words
    Say(String),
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
    /// `list`: judged, its sync and its build after the save
    List(Box<ListPlan>),
    /// `open`: refused, or the exe's run
    Open(Box<Opening>),
    /// `archive` and `delete`: refused, or the exe's run
    Act(Box<Acting>),
}

/// What an `archive` or a `delete` is left to do.
pub enum Acting {
    /// refused, in these words
    Say(String),
    Run {
        exe: PathBuf,
        /// without `--out`
        args: Vec<String>,
        act: Gone,
    },
}

/// What the disk is asked where the exe says nothing.
pub struct Gone {
    pub archive: bool,
    pub sid: String,
    pub title: String,
    pub transcript: PathBuf,
}

/// What an `open` is left to do.
pub enum Opening {
    /// refused, in these words
    Say(String),
    Run {
        exe: PathBuf,
        args: Vec<String>,
        /// the chat's id, for a log line
        sid: String,
    },
}

/// A message saved and refused, and what is still said of it. No Debug: its
/// words can quote the phone's.
pub struct Turned {
    pub cid: String,
    /// the act as the phone sent it; empty for one that did not open
    pub act: String,
    /// None for a message seen before, or a second refusal within a minute
    pub say: Option<String>,
    pub budget: bool,
    pub limited: Option<i64>,
    /// the handle was out of date: the board kept for a resend holds no more
    pub drop_board: bool,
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
    pub lines: Vec<String>,
    /// refused: nothing is done but what [Turned] says
    pub refused: Option<Turned>,
}

impl Poller {
    /// The one save there is of the
    /// message `payload`, ntfy's `id`, sealed under `cid`, before anything is
    /// acted on ([replystate::ReplyState::receive_compose]). `unread` is why
    /// one whose payload did not open. Err is what became of a message not
    /// saved: it comes back.
    pub(super) fn keep_compose(
        &mut self,
        ctx: &Ctx,
        rc: &ReplyConfig,
        (id, cid, payload): (&str, &str, &Value),
        unread: Option<&str>,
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
            // `$pl.n -as [int]`
            n: ps_int(get(Some(payload), "n"), ctx.fl).map(i64::from),
            sent: ts_double(get(Some(payload), "ts"), ctx.fl),
            on: rc.compose,
            kept: rc.keep.is_some(),
            down_per_day: rc.down_per_day,
            zone,
            unread,
        };
        let hours = rc.hours.unwrap_or(0.0);
        let got = replystate::try_use_state(&ctx.p, hours, now, ctx.fl, zone, |s| {
            Ok::<_, StateError>(s.receive_compose(&m, now))
        });
        let got = match got {
            Ok(got) => got,
            Err(e) => return Err(Box::new(Took::Unsaved(e))),
        };
        let seen = got.fail.as_deref() == Some("seen before");
        let limited = acts::limited_count(payload, ctx.fl).filter(|_| !seen);
        let mut lines: Vec<String> = limited.map(acts::limited_line).into_iter().collect();
        let refused = match &got.fail {
            Some(fail) => {
                if !seen {
                    lines.push(format!("compose {id} refused - {act} - {fail}"));
                }
                Some(Turned {
                    cid: cid.to_string(),
                    act,
                    say: got.say,
                    budget: got.budget,
                    limited,
                    drop_board: fail.starts_with("handle "),
                })
            }
            None => {
                lines.push(acts::compose_line(id, &act, get(Some(payload), "h")));
                if !got.budget {
                    lines.push(acts::compose_unanswered(id));
                }
                None
            }
        };
        Ok(Saved {
            budget: got.budget,
            limited,
            lines,
            refused,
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
        quick: bool,
        now: Instant,
    ) -> Took {
        let field = |n: &str| to_ps_string(get(Some(&payload), n));
        let (nonce, act) = (field("nonce"), field("act"));
        if !nonce.is_empty() && w.reply_seen(&nonce) {
            return replayed(ctx, rc, id, nonce, now);
        }
        // read before the save, which refuses whatever has no plan for want
        // of a handle
        let plan = self.plan_act(ctx, rc, (&act, &payload, quick), now);
        let saved = match self.keep_compose(ctx, rc, (id, &cid, &payload), None, now) {
            Ok(saved) => saved,
            Err(took) => return *took,
        };
        if let Some(turned) = saved.refused {
            return Took::Saved {
                nonce,
                lines: saved.lines,
                reply: Some(Reply::Turned(Box::new(turned))),
            };
        }
        let plan = plan.unwrap_or_else(|| {
            let verb = act.to_ascii_lowercase();
            Plan::Say(cannot(ctx, &verb, "the reply state cannot be read"))
        });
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

    /// Everything read of an act before the save; None where the state cannot
    /// be read or the handle is no good.
    fn plan_act(
        &mut self,
        ctx: &Ctx,
        rc: &ReplyConfig,
        (act, payload, quick): (&str, &Value, bool),
        now: Instant,
    ) -> Option<Plan> {
        match act.to_ascii_lowercase().as_str() {
            "status" => plan_status(ctx, now),
            "answer" => self.plan_answer(ctx, payload, now),
            a @ ("read" | "earlier") => self.plan_look(ctx, rc, a, payload, now),
            "now" | "skip" | "stop" | "retry" | "allow" => self.plan_job(ctx, act, payload, now),
            "board" => self.plan_board(ctx, now),
            "seen" | "unseen" => self.plan_mark(ctx, act, payload, now),
            "list" => self.plan_list(ctx, rc, quick),
            "open" => self.plan_open(ctx, act, payload, now),
            "archive" | "delete" => self.plan_chat_act(ctx, act, payload, now),
            _ => None,
        }
    }

    /// The handle's chat.
    fn plan_answer(&mut self, ctx: &Ctx, payload: &Value, now: Instant) -> Option<Plan> {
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
        let look = look.unwrap_or(Look::Refused(UNREADABLE_TALK));
        Some(Plan::Look(Box::new(look), now))
    }
}

impl Poller {
    /// `open`, judged now: the two refusals of the job itself, then this PC's,
    /// with the reason: not Windows, the release's exe is not there, or the
    /// chat's registry or the process table cannot be read (the chip would
    /// then have nothing to judge by).
    fn plan_open(&mut self, ctx: &Ctx, act: &str, payload: &Value, now: Instant) -> Option<Plan> {
        let (st, _, mut env) = self.planning(ctx)?;
        let h = to_ps_string(get(Some(payload), "h"));
        let pick = st.compose_pick(act, &h, now)?;
        env.claude_home = panelexe::Homes::read(&self.panel, &ctx.p.root).claude;
        let chat = match plan_open(&ctx.p, act, &pick, &env) {
            OpenPlan::Refused(say) => return Some(Plan::Open(Box::new(Opening::Say(say)))),
            OpenPlan::Chat(chat) => chat,
        };
        let decline = |why: &str| {
            let say = cannot(ctx, "open", why);
            Some(Plan::Open(Box::new(Opening::Say(say))))
        };
        if !cfg!(any(windows, target_os = "macos")) {
            return decline("not Windows");
        }
        let Some(exe) = panelexe::exe(&ctx.p) else {
            return decline("the overlay's exe is not there");
        };
        let sessions = registry_dir(&chat.home, Path::new(""));
        if read_registry(&sessions, &mut RegistryCache::default(), ctx.fl).is_err() {
            return decline("the chat's registry cannot be read");
        }
        if ctx.seams.alive.is_none() && procs::table().is_none() {
            return decline("the process table cannot be read");
        }
        let OpenChat {
            sid,
            cwd,
            title,
            home,
            transcript,
        } = *chat;
        let root = std::path::absolute(&ctx.p.root)
            .map_or_else(|_| ctx.p.root.clone(), |r| r.to_string_lossy().into_owned());
        let args = [
            "--open-chat",
            "--root",
            &root,
            "--sid",
            &sid,
            "--cwd",
            &cwd,
            "--home",
            &home,
            "--transcript",
            &transcript,
            "--title",
            &title,
        ]
        .map(String::from)
        .to_vec();
        Some(Plan::Open(Box::new(Opening::Run { exe, args, sid })))
    }

    /// `archive` or `delete`: the two refusals an open makes too, then this
    /// PC's own where the release's exe is not there. Everything else is the
    /// exe's, all of it before its first write.
    fn plan_chat_act(
        &mut self,
        ctx: &Ctx,
        act: &str,
        payload: &Value,
        now: Instant,
    ) -> Option<Plan> {
        let (st, _, mut env) = self.planning(ctx)?;
        let h = to_ps_string(get(Some(payload), "h"));
        let pick = st.compose_pick(act, &h, now)?;
        env.claude_home = panelexe::Homes::read(&self.panel, &ctx.p.root).claude;
        let chat = match plan_open(&ctx.p, act, &pick, &env) {
            OpenPlan::Refused(say) => return Some(Plan::Act(Box::new(Acting::Say(say)))),
            OpenPlan::Chat(chat) => chat,
        };
        let decline = |why: &str| {
            let verb = if ieq(act, "archive") {
                "archive"
            } else {
                "delete"
            };
            let say = cannot(ctx, verb, why);
            Some(Plan::Act(Box::new(Acting::Say(say))))
        };
        if !cfg!(any(windows, target_os = "macos")) {
            return decline("not Windows");
        }
        let Some(exe) = panelexe::exe(&ctx.p) else {
            return decline("the overlay's exe is not there");
        };
        let OpenChat {
            sid,
            cwd,
            title,
            home,
            transcript,
        } = *chat;
        let archive = ieq(act, "archive");
        let data = std::path::absolute(&ctx.p.data)
            .map_or_else(|_| ctx.p.data.clone(), |d| d.to_string_lossy().into_owned());
        let mut args = [
            "--chat-act",
            "--format",
            panelexe::ACT_FORMAT,
            "--act",
            if archive { "archive" } else { "delete" },
            "--data",
            &data,
            "--sid",
            &sid,
            "--cwd",
            &cwd,
            "--title",
            &title,
            "--home",
            &home,
            "--transcript",
            &transcript,
        ]
        .map(String::from)
        .to_vec();
        if let Some(at) = pick.at {
            args.extend(["--at".into(), at.timestamp_millis().to_string()]);
        }
        if let Some(len) = pick.len {
            args.extend(["--len".into(), len.to_string()]);
        }
        let act = Gone {
            archive,
            sid,
            title,
            transcript: PathBuf::from(transcript),
        };
        Some(Plan::Act(Box::new(Acting::Run { exe, args, act })))
    }

    /// The handle's job, as [plan_job_act] judges it under the phone's cap.
    fn plan_job(&mut self, ctx: &Ctx, act: &str, payload: &Value, now: Instant) -> Option<Plan> {
        let (st, cap, env) = self.planning(ctx)?;
        let h = to_ps_string(get(Some(payload), "h"));
        let pick = st.compose_pick(act, &h, now)?;
        let plan = plan_job_act(&ctx.p, &pick, act, &cap, &env, now);
        Some(Plan::Job(Box::new(plan)))
    }
}

const UNREADABLE_TALK: &str =
    "cannot read it from here: the chat's transcript is in a form this PC's program does not read";

/// The phone's words for an act this PC cannot do, and its log line.
fn cannot(ctx: &Ctx, verb: &str, why: &str) -> String {
    ctx.dlog(&format!("{verb}: not done here: {why}"));
    format!("cannot {verb} it from here: {why}")
}

/// The lanes, as an alert's `status` reads them; where the scan fails, why.
fn plan_status(ctx: &Ctx, now: Instant) -> Option<Plan> {
    let jobs = get_jobs(&ctx.p.queue_dir(), ctx.fl, Zone::Local);
    Some(lanes_of(ctx, &jobs, now).map_or_else(
        || {
            let why = "the queue's limits could not be read in time - ask again";
            Plan::Say(cannot(ctx, "status", why))
        },
        Plan::Status,
    ))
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
            Plan::Say(say) => Done {
                ok: false,
                say: say.clone(),
                push: None,
                job: None,
            },
            Plan::Status(lanes) => self.board_status(lanes)?,
            Plan::Answer(pick) => self.board_answer(w, c, pick)?,
            Plan::Look(look, at) => return self.board_look(w, c, look, *at),
            Plan::Job(plan) => self.board_job(plan)?,
            // sends its own down body
            Plan::Board(listing) => return self.board_list(w, c, listing),
            Plan::Mark(mark) => self.board_mark(mark)?,
            // sends its own down body
            Plan::List(plan) => return self.phone_list(w, c, plan),
            Plan::Open(open) => self.board_open(open),
            Plan::Act(act) => self.board_chat_act(act),
        };
        self.compose_done(w, &c.cid, &c.act, c.budget, done)
    }

    /// A refused message: the toast of the rate limit the phone reported, the
    /// ack, and the push a refused change gets too - the page may be closed
    /// by now. A look is not pushed: the page that asked waits for it.
    pub(super) fn turned(&mut self, w: &mut WatchState, t: &Turned) -> Result<(), String> {
        if let Some(n) = t.limited {
            self.toast_limited(n);
        }
        if t.drop_board {
            self.live.board_cache = None;
            self.live.board_scan = None;
        }
        let Some(say) = &t.say else {
            return Ok(());
        };
        if t.budget {
            let tag = self.job.as_deref();
            let spent = self.live.sending(tag, None, |sender, carry| {
                sender.compose_ack(carry, &t.cid, &t.act, false, say, 0)
            })?;
            if let Some(line) = spent {
                self.log(&line);
            }
        }
        if !replystate::compose_row(&t.act).is_some_and(|r| r.quiet) {
            self.push(w, say, None, true);
        }
        Ok(())
    }

    fn board_status(&mut self, lanes: &[(String, Block)]) -> Result<Done, String> {
        Ok(Done {
            ok: true,
            say: self.status_say(lanes)?,
            push: None,
            job: None,
        })
    }

    /// The open, waited for, so the phone hears how it went. A run that
    /// could not open it leaves one line in watcher.log, with no path and no
    /// title.
    fn board_open(&mut self, open: &Opening) -> Done {
        let (ok, say) = match open {
            Opening::Say(say) => (false, say.clone()),
            Opening::Run { exe, args, sid } => {
                let wait = self.live.panel.open_wait.get();
                let end = panelexe::run(exe, args, wait);
                if !end.code().is_some_and(is_open_end) {
                    self.live.ctx.wlog(&format!(
                        "open (phone) {}: could not open it - the overlay's exe: {}",
                        sid.get(..8).unwrap_or(sid),
                        end.words(wait)
                    ));
                }
                open_answer(end.code())
            }
        };
        Done {
            ok,
            say,
            push: None,
            job: None,
        }
    }

    /// The exe's archive or delete, waited for and run once. Its answer is
    /// read from its file; where there is none, the disk says how far it got.
    fn board_chat_act(&mut self, act: &Acting) -> Done {
        let (ok, say) = match act {
            Acting::Say(say) => (false, say.clone()),
            Acting::Run { exe, args, act } => self.run_chat_act(exe, args, act),
        };
        Done {
            ok,
            say,
            push: None,
            job: None,
        }
    }

    fn run_chat_act(&mut self, exe: &Path, args: &[String], act: &Gone) -> (bool, String) {
        static RUNS: AtomicU32 = AtomicU32::new(0);
        let p = &self.live.ctx.p;
        let name = format!(
            "chat-act-{}-{}.json",
            std::process::id(),
            RUNS.fetch_add(1, Ordering::Relaxed)
        );
        let out = p.native_file(&name);
        let out = std::path::absolute(&out).unwrap_or(out);
        // one left by an earlier watcher of this process's id is not its own
        let _ = std::fs::remove_file(&out);
        let mut args = args.to_vec();
        args.extend(["--out".into(), out.to_string_lossy().into_owned()]);
        let wait = self.live.panel.act_wait.get();
        let end = panelexe::run(exe, &args, wait);
        let said = matches!(end.code(), Some(0 | 1))
            .then(|| chatq_core::fsx::read_json(&out, self.live.ctx.fl))
            .flatten()
            .and_then(|v| {
                let ok = v["ok"].as_bool()?;
                let say = v["say"].as_str().filter(|s| !s.is_empty())?.to_string();
                Some((ok, say, v["why"].as_str().map(str::to_string)))
            });
        let _ = std::fs::remove_file(&out);
        let verb = if act.archive { "archive" } else { "delete" };
        if let Some((ok, say, why)) = said {
            if let Some(why) = why {
                self.log(&format!("{verb}: {why}"));
            }
            return (ok, say);
        }
        self.live.ctx.wlog(&format!(
            "{verb} (phone) {}: no answer from the overlay's exe: {}",
            act.sid.get(..8).unwrap_or(&act.sid),
            end.words(wait)
        ));
        let done = if act.archive { "archived" } else { "deleted" };
        // a disk that will not say is a chat still there
        if act.transcript.try_exists().unwrap_or(true) {
            return (false, format!("not {done}, look at the PC"));
        }
        let manifest = Path::new(&self.live.ctx.p.data)
            .join("archive")
            .join("claude")
            .join(&act.sid)
            .join("manifest.json");
        if act.archive && !manifest.is_file() {
            return (
                false,
                "moved to the archive only in part - look at the PC".into(),
            );
        }
        let done = if act.archive { "Archived" } else { "Deleted" };
        (
            true,
            format!("{done} \"{}\".", format_title(&act.title, 40)),
        )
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

    /// The end of a compose act: the words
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
        if end.drop_board {
            self.live.board_cache = None;
            self.live.board_scan = None;
        }
        if budget {
            let fl = self.live.ctx.fl;
            let seq = done
                .job
                .as_ref()
                .and_then(|j| ps_int(get(Some(j), "seq"), fl));
            let tag = self.job.as_deref();
            let spent = self.live.sending(tag, None, |sender, carry| {
                sender.compose_ack(carry, cid, act, done.ok, &done.say, seq.unwrap_or(0).into())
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
