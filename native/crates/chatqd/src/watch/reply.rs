//! The look at the reply topic (SPEC 3.7, 7 "M3: Native listening"):
//! [Invoke-ChatqReplyPoll](src/phone.ps1) as the loop calls it. chatqd
//! fetches, triages and logs a batch of junk itself, and writes where
//! polling got to. A batch with anything worth acting on is walked line by
//! line: chatqd saves and acts on the replies it can take itself
//! ([acts::route], a prompt, a retry, an allow, a read and a status only with
//! their plan made first, [chatq_core::phonejob]), and the board's `push`, `send`,
//! `continue` and `new`; at the first message it cannot, the lines from the
//! last save on go
//! to one `reply` step, which acts on them as PowerShell would on a fetch of
//! its own. A message chatqd has saved is never handed over, and one it hands
//! over it has not saved.
//!
//! A phone's answer to a pairing is chatqd's own too: opened here, judged and
//! kept as a candidate, and after the batch paired at once where the pairing
//! alert went through Join alone ([Reply::Trusted]).
//!
//! The topic is a secret: it is in the URL and in the `reply` step's `In`,
//! and in no log line ([http::Fail] texts are fixed for that).
//!
//! The board's other acts chatqd takes are [super::boardact]'s.

use super::boardact::{self, Composed};
use super::looping::lanes_of;
use super::step::Outcome;
use super::{Ctx, probe};
use crate::http::{self, Fail};
use crate::seams::{Get, Seams};
use chatq_core::askhook::config::max_mode;
use chatq_core::autoscan;
use chatq_core::board::Block;
use chatq_core::config::read_config;
use chatq_core::configfile;
use chatq_core::fsx::{is_fixed_drive, read_json_raw};
use chatq_core::jobs::get_jobs;
use chatq_core::json::{get, ieq, to_ps_string};
use chatq_core::log::write_reply_log;
use chatq_core::pairing;
use chatq_core::phonejob::{
    BoardPlan, NewAsk, ReplyPlan, RequeuePlan, plan_continue, plan_new_chat, plan_reply,
    plan_requeue, plan_send,
};
use chatq_core::random::random_name;
use chatq_core::replyacts::{self as acts, Act, Route};
use chatq_core::replyconfig::{self, ReplyConfig};
use chatq_core::replystate::{
    self, Added, AlertEntry, Candidate, Error as StateError, Receive, ReplyState, is_kept_id,
};
use chatq_core::state::WatchState;
use chatq_core::time::{Instant, Zone};
use chatq_core::wire::{self, Feed, Kind, Line, Pass, Passed, PollCaches, Save};
use chatq_send::answer::{open_compose, open_reply, ts_double};
use chatq_send::{Env, SystemEnv};
use chrono::TimeDelta;
use serde_json::{Value, json};
use std::time::Duration;
use zeroize::Zeroizing;

/// What [Poller::take] makes of a reply before its save.
enum Planned {
    Prompt(Box<ReplyPlan>),
    Requeue(Box<RequeuePlan>),
    /// a `read` chatqd can send; [Phone::read](super::replyact) finds its job
    Read,
    /// a `status`, with the lanes its report names
    Status(Vec<(String, Block)>),
}

/// The `reply` step's `-MaxMessages` as the loop's own poll has it
/// (SPEC 3.6 "Ops"): [PollArgs::loop_poll].
const MAX_MESSAGES: u32 = 10;

/// What a poll is asked for, which the caller knows and the poller does
/// not: the loop's own poll, or a run's tick.
#[derive(Clone, Debug, PartialEq)]
pub struct PollArgs {
    /// the batch's size: the `reply` step's `maxMessages`
    pub max_messages: u32,
    /// the fetch's deadline, and the `reply` step's `timeoutSec`
    pub timeout: Duration,
    /// the `reply` step's `quick`: its alerts go out as `-Quick` sends them
    pub quick: bool,
    /// `"#<seq>"` of the run a poll happens inside: the `alertJob` of the
    /// `reply` step (PowerShell's `ChatqAlertJob`). The poller does not
    /// read it: the caller's `step` puts it on the step's `In`. None for
    /// the loop's own poll.
    pub alert_job: Option<String>,
}

impl PollArgs {
    /// The loop's poll: Invoke-ChatqReplyPoll's own defaults, no job.
    pub fn loop_poll() -> PollArgs {
        PollArgs {
            max_messages: MAX_MESSAGES,
            timeout: http::TIMEOUT,
            quick: false,
            alert_job: None,
        }
    }
}

/// A step that failed is tried again after this, doubling.
const BACKOFF_FIRST: TimeDelta = TimeDelta::minutes(1);
/// ... up to this.
const BACKOFF_MAX: TimeDelta = TimeDelta::minutes(10);
/// A failed step's watcher.log line, at most this often.
const SAY_EVERY: TimeDelta = TimeDelta::minutes(10);

/// The failed-step policy (accepted 2026-10-20): the next step of its kind
/// held back from 1 minute, doubling to 10, until one answers well; one
/// line at most every 10 minutes. It is no fuse strike.
#[derive(Default)]
struct Backoff {
    until: Option<Instant>,
    wait: TimeDelta,
    said_at: Option<Instant>,
}

impl Backoff {
    fn holds(&self, now: Instant) -> bool {
        self.until.is_some_and(|u| now < u)
    }

    /// A step failed at `now`: the next one waits; says whether to log it.
    fn failed(&mut self, now: Instant) -> bool {
        self.wait = if self.wait.is_zero() {
            BACKOFF_FIRST
        } else {
            (self.wait * 2).min(BACKOFF_MAX)
        };
        self.until = Some(now + self.wait);
        let say = self.said_at.is_none_or(|t| now - t >= SAY_EVERY);
        if say {
            self.said_at = Some(now);
        }
        say
    }

    fn ok(&mut self) {
        self.until = None;
        self.wait = TimeDelta::zero();
    }
}

/// The one HTTPS GET under the poll's deadline: [http::get_within], or a
/// test's stand-in.
pub type Fetch = Get;

/// What the poll keeps across the loop's passes, beside the caches `w`
/// carries.
pub struct Poller {
    reply: Backoff,
    ps_only_said: bool,
    proxy_auth_said: bool,
    /// a poll's connect was refused by the system ([Fail::Forbidden])
    forbidden: bool,
    kept: Kept,
    fetch: Fetch,
}

/// Asking the relay for the phone's messages it kept
/// ([Get-ChatqKeptReplies](src/phone.ps1)).
#[derive(Default)]
struct Kept {
    /// `ChatqReplyKeptId`: the last one recorded, asked on from
    id: String,
    /// `ChatqReplyKeptRest`: after a failure, not asked until then
    rest: Option<Instant>,
    /// `ChatqReplyKeptErrAt`: a failure last logged
    err_at: Option<Instant>,
}

impl Default for Poller {
    fn default() -> Poller {
        Poller {
            reply: Backoff::default(),
            ps_only_said: false,
            proxy_auth_said: false,
            forbidden: false,
            kept: Kept::default(),
            fetch: http::get_within,
        }
    }
}

/// watcher.log's line when the system refuses chatqd its connect.
pub const FORBIDDEN_LINE: &str = "the firewall blocks chatqd, so the PowerShell watcher listens for phone replies instead - allowing chatqd.exe out saves the memory that watcher takes";

/// What a poll has done for it by the loop: the `reply` step for what chatqd
/// hands over, and the act of a reply chatqd saved itself
/// ([super::replyact]).
pub trait Effects {
    /// One step over `w`: op, W, args.
    fn step(&mut self, op: &str, w: &WatchState, args: Value) -> Outcome;
    /// What `reply`, saved, comes to. Its Err is logged and ends the poll.
    fn act(&mut self, w: &mut WatchState, reply: &Reply) -> Result<(), String>;
}

/// A saved reply that has something left to do.
pub enum Reply {
    /// refused: what the phone is told, with no new link
    Refused(String),
    /// taken: an act of chatqd's own
    Act(Box<Taken>),
    /// taken: a `push` act, the compose message's id and payload
    Push(String, Value),
    /// taken: a prompt, the alert as the save left it and the job planned
    /// for it
    Prompt(Box<(AlertEntry, ReplyPlan)>),
    /// a retry or an allow, planned before the save
    Requeue(Box<(AlertEntry, RequeuePlan)>),
    /// taken: a `read`, the alert's id and the alert
    Read(Box<(String, AlertEntry)>),
    /// taken: a `status`, the alert and the lanes
    Status(Box<(AlertEntry, Vec<(String, Block)>)>),
    /// taken: the board's `send`, `continue` or `new`
    Send(Box<Sending>),
    /// taken: another act of the board's ([super::boardact])
    Board(Box<Composed>),
    /// an answer to the pairing was taken in this batch: paired now, where
    /// the pairing alert went through Join alone
    Trusted,
}

/// A board's send, continue or new chat saved, and what is left of it. The
/// plan holds the phone's text: no Debug.
pub struct Sending {
    /// the compose message's id, which the answer goes down under
    pub cid: String,
    /// the act as the phone sent it
    pub act: String,
    /// one of the day's down messages was there for the answer
    pub budget: bool,
    /// the sends ntfy.sh refused, as the message reported them
    pub limited: Option<i64>,
    pub plan: BoardPlan,
}

/// A reply [Receive-ChatqReply](src/phone.ps1) took, for one of chatqd's
/// acts. The payload and the message are the phone's: no Debug.
pub struct Taken {
    pub act: Act,
    /// the act as the phone sent it
    pub name: String,
    /// the alert it was sealed for
    pub aid: String,
    /// that alert, as the save left it
    pub entry: AlertEntry,
    pub payload: Value,
    /// the message as the phone posted it
    pub raw: String,
}

/// What became of one candidate of a batch.
pub(super) enum Took {
    /// not chatqd's, and nothing saved
    HandOver,
    /// the save failed: it comes back with the next poll
    Unsaved(StateError),
    /// a refused pairing answer whose save failed: its junk line, when the
    /// throttle gave one. It comes back too
    Unmarked(Option<String>, StateError),
    /// saved: its nonce, the replies.log lines, and what is left to do
    Saved {
        nonce: String,
        lines: Vec<String>,
        reply: Option<Reply>,
    },
}

/// `[Uri]::EscapeDataString`: every byte of the UTF-8 but RFC 3986's
/// unreserved characters as `%XX`, upper case.
pub fn escape_data(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A replay: nothing to do, only polling to move past it.
pub(super) fn replayed(ctx: &Ctx, rc: &ReplyConfig, id: &str, nonce: String, now: Instant) -> Took {
    let hours = rc.hours.unwrap_or(0.0);
    let _ = replystate::use_state(&ctx.p, hours, now, ctx.fl, Zone::Local, |s| {
        if !is_kept_id(id) {
            s.last_id = Some(id.to_string());
        }
    });
    Took::Saved {
        nonce,
        lines: Vec::new(),
        reply: None,
    }
}

/// Can a pairing answer be opened and taken here: Windows' RSA, and a
/// config.json that reads as written. Elsewhere it is the step's.
fn opens_here(ctx: &Ctx) -> bool {
    cfg!(windows)
        && !read_json_raw(&ctx.p.config(), ctx.fl).is_some_and(|(_, t)| t.repaired || t.lossy)
}

/// Where the poll starts: `lastId`, else the state's `since` (0 is none, as
/// PowerShell's `elseif` has it), else a minute ago.
fn since_of(st: &ReplyState, now: Instant) -> String {
    match (&st.last_id, st.since) {
        (Some(id), _) if !id.is_empty() => id.clone(),
        (_, Some(s)) if s != 0 => s.to_string(),
        _ => (now.timestamp() - 60).to_string(),
    }
}

impl Poller {
    /// The live poller: [http::get_within], or [http::get_forbidden] under
    /// the `connectForbidden` seam.
    pub fn new(seams: &Seams) -> Poller {
        let fetch: Fetch = if seams.connect_forbidden {
            |url, _| http::get_forbidden(url)
        } else {
            http::get_within
        };
        Poller {
            fetch,
            ..Poller::default()
        }
    }

    /// A poll's connect was refused by the system: the loop hands the
    /// window to the PS watcher, which that system lets out.
    pub fn forbidden(&self) -> bool {
        self.forbidden
    }

    /// A poller whose fetch is `fetch`, for tests.
    #[cfg(test)]
    fn with_fetch(fetch: Fetch) -> Poller {
        Poller {
            fetch,
            ..Poller::default()
        }
    }

    /// [Invoke-ChatqReplyPoll](src/phone.ps1) `-MinSeconds <min_seconds>`,
    /// the window already found open: how many messages were acted on.
    /// `args` is what the caller asked for: the fetch's deadline, and the
    /// `reply` step's `maxMessages`, `timeoutSec` and `quick`. Never fails;
    /// steps and acts go through `fx`, which the caller gives
    /// `args.alert_job`.
    pub fn poll(
        &mut self,
        ctx: &Ctx,
        w: &mut WatchState,
        min_seconds: u32,
        args: &PollArgs,
        now: Instant,
        fx: &mut dyn Effects,
    ) -> u32 {
        let zone = Zone::Local;
        let mut caches = w.poll_caches();
        // (Get-Date) - $script:ChatqReplyPolledAt, by the wall clock
        let min = TimeDelta::seconds(i64::from(min_seconds));
        // a failed step holds back the next step, not the poll: PowerShell
        // polls each pass, so junk is still logged and saved (SPEC 8)
        if caches
            .polled_at
            .is_some_and(|t| zone.wall(now) - zone.wall(t) < min)
        {
            return 0;
        }
        let cfg = read_config(&ctx.p.config(), ctx.fl);
        let rc = replyconfig::read(&cfg, now, ctx.fl);
        if !rc.on {
            return 0;
        }
        let prior = caches.polled_at;
        caches.polled_at = Some(now);
        w.set_poll_caches(&caches);
        let st = match replystate::read(&ctx.p.replies(), ctx.fl, zone) {
            Ok(st) => st,
            Err(e @ StateError::PsOnly(_)) => {
                self.say_ps_only(ctx, &e);
                let args = self.step_args(args, json!({"fetch": true}));
                return self.reply_step(ctx, w, args, now, fx);
            }
            Err(e) => {
                write_reply_log(&ctx.p.log_dir(), &format!("poll error: {e}"), now, zone);
                return 0;
            }
        };
        let kept = self.fetch_kept(ctx, &rc, args.timeout, now);
        let url = self.url(ctx, &rc, &since_of(&st, now));
        let body = (self.fetch)(&url, args.timeout);
        drop(url);
        // the system lets PowerShell out but not chatqd (a firewall that
        // blocks programs by default): this poll did not happen, and the
        // PS watcher the loop hands over to polls at once
        if matches!(body, Err(Fail::Forbidden)) && kept.is_empty() {
            self.forbidden = true;
            caches.polled_at = prior;
            w.set_poll_caches(&caches);
            ctx.wlog(FORBIDDEN_LINE);
            return 0;
        }
        // the relay's go first, so that lastId ends on one of ntfy.sh's
        let body = if kept.is_empty() {
            body
        } else {
            Ok(format!("{kept}\n{}", body.unwrap_or_default()))
        };
        let acted = self.batch(ctx, w, (&rc, body, caches), args, now, fx);
        self.step_kept(w, &rc, &kept);
        acted
    }

    /// The rest of [Poller::poll], over what was fetched.
    fn batch(
        &mut self,
        ctx: &Ctx,
        w: &mut WatchState,
        (rc, body, mut caches): (&ReplyConfig, Result<String, Fail>, PollCaches),
        args: &PollArgs,
        now: Instant,
        fx: &mut dyn Effects,
    ) -> u32 {
        let zone = Zone::Local;
        let why;
        let feed = match &body {
            Ok(text) => Feed::Text(text),
            Err(f) => {
                // Deferred: DEFERRED.md "A proxy that asks for credentials"
                if *f == Fail::ProxyAuth && !self.proxy_auth_said {
                    self.proxy_auth_said = true;
                    ctx.dlog("proxy needs authentication");
                }
                why = f.text();
                Feed::Failed(&why)
            }
        };
        let pass = wire::poll_batch(
            &mut caches,
            &rc.triage(),
            feed,
            now,
            zone,
            &ctx.culture,
            ctx.fl,
        );
        match pass {
            Pass::Candidate => {
                let text = body.unwrap_or_default();
                self.walk(ctx, w, (rc, &text, caches), args, now, fx)
            }
            Pass::Done { log, save } => {
                if self.end_pass(ctx, w, rc, (caches, log, save), now) {
                    0
                } else {
                    let text = body.unwrap_or_default();
                    let args = self.step_args(args, json!({"text": text}));
                    self.reply_step(ctx, w, args, now, fx)
                }
            }
        }
    }

    /// A batch with a message that checked out, line by line as
    /// [Invoke-ChatqReplyPoll](src/phone.ps1)'s loop goes. `w` is written
    /// only where a save was made, so what is handed over finds it as at the
    /// first line no save covers (`mark`). Where an answer to a pairing was
    /// taken, the trusted pairing is tried once, after the batch.
    fn walk(
        &mut self,
        ctx: &Ctx,
        w: &mut WatchState,
        batch: (&ReplyConfig, &str, PollCaches),
        args: &PollArgs,
        now: Instant,
        fx: &mut dyn Effects,
    ) -> u32 {
        let mut pair_in = false;
        let acted = self.walk_lines(ctx, w, batch, (args, &mut pair_in), now, fx);
        // not inside the walk: a later message of the batch would be judged
        // with a config that is stale by then
        if pair_in && let Err(e) = fx.act(w, &Reply::Trusted) {
            let line = format!("trusted pairing failed - {e}");
            write_reply_log(&ctx.p.log_dir(), &line, now, Zone::Local);
        }
        acted
    }

    fn walk_lines(
        &mut self,
        ctx: &Ctx,
        w: &mut WatchState,
        (rc, text, mut caches): (&ReplyConfig, &str, PollCaches),
        (args, pair_in): (&PollArgs, &mut bool),
        now: Instant,
        fx: &mut dyn Effects,
    ) -> u32 {
        let zone = Zone::Local;
        let tc = rc.triage();
        let logs = ctx.p.log_dir();
        let say = |line: &str| write_reply_log(&logs, line, now, zone);
        let lines: Vec<&str> = text.split('\n').collect();
        let (mut mark, mut acted, mut unsaved) = (0, 0u32, false);
        // the lines and junk since `mark`
        let mut log = Vec::new();
        let mut passed = Passed::default();
        // the pairing's private key, opened at the first answer
        let mut pair_key = None;
        for (i, line) in lines.iter().enumerate() {
            let Some(seen) = wire::look_line(line, &tc, &caches.handled, ctx.fl) else {
                continue;
            };
            let Line::Candidate { id, message, kind } = seen else {
                wire::note_line(
                    &mut caches,
                    &tc,
                    seen,
                    &mut passed,
                    &mut log,
                    now,
                    zone,
                    &ctx.culture,
                );
                continue;
            };
            // a pairing answer is opened before it is counted: one that does
            // not open is junk, as Test-ChatqReplyMessage has it
            let mut answer = None;
            if kind == Kind::Pair && opens_here(ctx) {
                let key = pair_key.get_or_insert_with(|| {
                    let cfg = read_config(&ctx.p.config(), ctx.fl);
                    replyconfig::pair_key(&cfg, rc.pair_id.as_deref()).unwrap_or_default()
                });
                let pair_id = rc.pair_id.as_deref().unwrap_or("");
                match pairing::open_answer(&message, key, pair_id) {
                    Ok(payload) => answer = Some(payload),
                    Err(why) => {
                        log.extend(wire::write_junk(
                            &mut caches.junk_log,
                            "pairing",
                            &format!("pairing {id} refused - {why}"),
                            now,
                            zone,
                            &ctx.culture,
                        ));
                        passed.tags.push(format!("{}|{id}", tc.topic.as_str()));
                        passed.id = Some(id);
                        continue;
                    }
                }
            }
            // the rest waits for the next poll: lastId stays before it
            if acted >= args.max_messages {
                break;
            }
            let took = match &answer {
                Some(payload) => {
                    self.take_pair(ctx, rc, (&id, payload), (&mut caches, pair_in), now)
                }
                None => self.take(ctx, w, rc, (&id, &message, kind), now),
            };
            match took {
                Took::HandOver => {
                    return self.hand_over(ctx, w, &lines[mark..], acted, args, now, fx);
                }
                Took::Unsaved(e) => {
                    for l in &log {
                        say(l);
                    }
                    log.clear();
                    let what = match kind {
                        Kind::Compose => format!("compose {id} not acted on"),
                        Kind::Pair => format!("pairing {id} not taken"),
                        Kind::Reply => format!("reply {id} not acted on"),
                    };
                    say(&format!("{what} - the reply state could not be saved: {e}"));
                    unsaved = true;
                    break;
                }
                Took::Unmarked(line, e) => {
                    for l in log.drain(..).chain(line) {
                        say(&l);
                    }
                    say(&format!("could not save where polling got to: {e}"));
                    unsaved = true;
                    break;
                }
                Took::Saved {
                    nonce,
                    lines: said,
                    reply,
                } => {
                    for l in log.drain(..).chain(said) {
                        say(&l);
                    }
                    for tag in std::mem::take(&mut passed).tags {
                        caches.handled.add(&tag);
                    }
                    caches.handled.add(&format!("{}|{id}", tc.topic.as_str()));
                    w.set_poll_caches(&caches);
                    if !nonce.is_empty() {
                        w.add_reply_seen(&nonce);
                    }
                    mark = i + 1;
                    acted += 1;
                    if let Some(reply) = reply
                        && let Err(e) = fx.act(w, &reply)
                    {
                        // saved, so as good as done; nothing after it now
                        say(&format!("reply {id}: error {e}"));
                        unsaved = true;
                        break;
                    }
                }
            }
        }
        // after a failure no junk save: the PolledAt one alone, as there
        let tail = if unsaved { Passed::default() } else { passed };
        let save = wire::end_save(&mut caches, tail, acted > 0, now, zone);
        let rest = &lines[mark..];
        if !self.end_pass(ctx, w, rc, (caches, log, save), now)
            && !unsaved
            && (mark == 0 || rest.iter().any(|l| !l.trim().is_empty()))
        {
            return self.hand_over(ctx, w, rest, acted, args, now, fx);
        }
        acted
    }

    /// One candidate: whose it is, and for chatqd's own, the one save
    /// [Receive-ChatqReply](src/phone.ps1) makes before anything is done.
    /// Writes nothing into `w`.
    fn take(
        &mut self,
        ctx: &Ctx,
        w: &WatchState,
        rc: &ReplyConfig,
        (id, message, kind): (&str, &str, Kind),
        now: Instant,
    ) -> Took {
        let zone = Zone::Local;
        let master = rc.master.as_deref().map(Vec::as_slice);
        if kind == Kind::Compose
            && let Some((cid, payload)) = open_compose(message, master, ctx.fl)
        {
            let act = to_ps_string(get(Some(&payload), "act"));
            if ieq(&act, "push") {
                return self.take_push(ctx, w, rc, (id, cid, payload), now);
            }
            if ["send", "continue", "new"].iter().any(|a| ieq(&act, a)) {
                return self.take_send(ctx, w, rc, (id, cid, payload), now);
            }
            if boardact::takes(&act) {
                return self.take_act(ctx, w, rc, (id, message, cid, payload), now);
            }
        }
        // any other compose is PowerShell's, and a pairing answer this
        // computer or its config cannot take here
        if kind != Kind::Reply {
            return Took::HandOver;
        }
        let (aid, payload) = match open_reply(message, master, ctx.fl) {
            Ok((aid, p)) => (aid, Ok(p)),
            Err(f) => match f.aid {
                Some(aid) => (aid, Err((f.stage, f.error))),
                None => return Took::HandOver,
            },
        };
        let field = |n: &str| {
            payload
                .as_ref()
                .map_or(String::new(), |p| to_ps_string(get(Some(p), n)))
        };
        let (nonce, name) = (field("nonce"), field("act"));
        let route = acts::route(&name);
        let hours = rc.hours.unwrap_or(0.0);
        if !nonce.is_empty() && w.reply_seen(&nonce) {
            return replayed(ctx, rc, id, nonce, now);
        }
        // a prompt, a retry, an allow, a read and a status are planned before
        // the save: without a plan it is the step's, unsaved, and the step
        // answers it
        let planned = matches!(
            route,
            Route::Prompt | Route::Requeue(_) | Route::Read | Route::Status
        );
        let plan = match &payload {
            Ok(p) if planned && !nonce.is_empty() => {
                match self.plan_of(ctx, &aid, p, (route, &name), now) {
                    Some(plan) => Some(plan),
                    None => return Took::HandOver,
                }
            }
            _ => None,
        };
        let m = Receive {
            id,
            aid: &aid,
            payload: match &payload {
                Ok(p) => Ok(p),
                Err((stage, error)) => Err((stage, error.as_str())),
            },
            ts: payload
                .as_ref()
                .ok()
                .and_then(|p| ts_double(get(Some(p), "ts"), ctx.fl)),
            hours,
            zone,
        };
        let got =
            replystate::try_use_state(&ctx.p, hours, now, ctx.fl, zone, |s| s.receive(&m, now));
        let got = match got {
            Ok(got) => got,
            Err(e @ StateError::PsOnly(_)) => {
                self.say_ps_only(ctx, &e);
                return Took::HandOver;
            }
            Err(e) => return Took::Unsaved(e),
        };
        let mut lines = Vec::new();
        let reply = if let Some(fail) = got.fail {
            lines.push(format!("reply {id} refused - {fail}"));
            got.say.map(Reply::Refused)
        } else if let (Some(entry), Ok(payload)) = (got.entry, payload) {
            // an alert taken has its entry and a payload
            lines.push(acts::reply_line(id, &entry, &name));
            match (route, plan) {
                (Route::Native(act), _) => Some(Reply::Act(Box::new(Taken {
                    act,
                    name,
                    aid,
                    entry,
                    payload,
                    raw: message.to_string(),
                }))),
                (_, Some(Planned::Prompt(plan))) => Some(Reply::Prompt(Box::new((entry, *plan)))),
                (_, Some(Planned::Requeue(plan))) => Some(Reply::Requeue(Box::new((entry, *plan)))),
                (_, Some(Planned::Read)) => Some(Reply::Read(Box::new((aid, entry)))),
                (_, Some(Planned::Status(lanes))) => Some(Reply::Status(Box::new((entry, lanes)))),
                _ => {
                    lines.push(acts::UNKNOWN_ACT.into());
                    None
                }
            }
        } else {
            None
        };
        Took::Saved {
            nonce,
            lines,
            reply,
        }
    }

    /// An opened answer to the pairing, as
    /// [Receive-ChatqPairing](src/phone.ps1) takes it: judged, and kept as a
    /// candidate in the one save that also moves polling past it. It pairs
    /// nothing; `pair_in` is set where it waits to be confirmed.
    fn take_pair(
        &mut self,
        ctx: &Ctx,
        rc: &ReplyConfig,
        (id, payload): (&str, &Value),
        (caches, pair_in): (&mut PollCaches, &mut bool),
        now: Instant,
    ) -> Took {
        let zone = Zone::Local;
        let hours = rc.hours.unwrap_or(0.0);
        let mark = |s: &mut ReplyState| {
            s.last_id = Some(id.to_string());
            s.last_polled_at = Some(now);
        };
        // a message triaged as a pairing answer has a pairing waiting
        let (Some(pid), Some(until)) = (rc.pair_id.as_deref(), rc.pair_until) else {
            return Took::HandOver;
        };
        let answer = match pairing::judge(payload, now, ctx.fl) {
            Ok(a) => a,
            Err(why) => {
                let line = wire::write_junk(
                    &mut caches.junk_log,
                    "pairing answer",
                    &format!("pairing {id} refused - {why}"),
                    now,
                    zone,
                    &ctx.culture,
                );
                return match replystate::use_state(&ctx.p, hours, now, ctx.fl, zone, mark) {
                    Ok(()) => Took::Saved {
                        nonce: String::new(),
                        lines: line.into_iter().collect(),
                        reply: None,
                    },
                    Err(e @ StateError::PsOnly(_)) => {
                        self.say_ps_only(ctx, &e);
                        Took::HandOver
                    }
                    Err(e) => Took::Unmarked(line, e),
                };
            }
        };
        let d = match configfile::protect(&answer.d) {
            Ok(d) => d,
            Err(e) => return Took::Unsaved(StateError::Io(std::io::Error::other(e))),
        };
        let mut bytes = [0u8; 6];
        SystemEnv::new(&ctx.p, ctx.fl).random(&mut bytes);
        let candidate = Candidate {
            id: random_name(&bytes),
            pid: pid.to_string(),
            d,
            label: answer.label.clone(),
            code: answer.code.clone(),
            at: Some(now),
            expires: Some(until),
        };
        let got = replystate::use_state(&ctx.p, hours, now, ctx.fl, zone, |s| {
            mark(s);
            s.add_candidate(candidate, &answer.d)
        });
        let added = match got {
            Ok(added) => added,
            Err(e @ StateError::PsOnly(_)) => {
                self.say_ps_only(ctx, &e);
                return Took::HandOver;
            }
            Err(e) => return Took::Unsaved(e),
        };
        let from = format!("pairing answer from {}", answer.label);
        let code = &answer.code;
        let line = match added {
            Added::Added => format!("{from}, code {code}"),
            Added::Again => format!("{from} again, code {code} - already waiting to be confirmed"),
            Added::Full => format!(
                "{from}, code {code}, refused - five answers are already waiting to be \
                 confirmed (chatnotify -Pair starts a new pairing)"
            ),
        };
        *pair_in |= added != Added::Full;
        Took::Saved {
            nonce: String::new(),
            lines: vec![line],
            reply: None,
        }
    }

    /// What a plan is made of: the registry as it is now, read with no lock
    /// held, and the phone's mode cap. None where the registry cannot be
    /// read here.
    pub(super) fn planning(&mut self, ctx: &Ctx) -> Option<(ReplyState, String, autoscan::Env)> {
        let zone = Zone::Local;
        let st = match replystate::read(&ctx.p.replies(), ctx.fl, zone) {
            Ok(st) => st,
            Err(e @ StateError::PsOnly(_)) => {
                self.say_ps_only(ctx, &e);
                return None;
            }
            Err(_) => return None,
        };
        let cap = max_mode(&read_config(&ctx.p.config(), ctx.fl));
        let env = autoscan::Env {
            fl: ctx.fl,
            zone,
            claude_home: probe::claude_home(ctx),
        };
        Some((st, cap, env))
    }

    /// [plan_reply] of the prompt `payload`, [plan_requeue] of the act `name`,
    /// that a `read` is chatqd's to send, as each one is, or the lanes
    /// of a `status` ([lanes_of]), for the alert `aid` as the registry has it
    /// now. None too where the registry
    /// cannot be read here or holds no such alert.
    fn plan_of(
        &mut self,
        ctx: &Ctx,
        aid: &str,
        payload: &Value,
        (route, name): (Route, &str),
        now: Instant,
    ) -> Option<Planned> {
        let (st, cap, env) = self.planning(ctx)?;
        let entry = st.alert(aid)?;
        if let Route::Requeue(act) = route {
            let plan = plan_requeue(&ctx.p, entry, act, name, &cap, &env, now);
            return plan.map(Box::new).map(Planned::Requeue);
        }
        if route == Route::Status {
            let jobs = get_jobs(&ctx.p.queue_dir(), env.fl, env.zone);
            return lanes_of(ctx, &jobs, now).map(Planned::Status);
        }
        if route == Route::Read {
            return Some(Planned::Read);
        }
        let var = |name: &str| std::env::var(name).ok();
        plan_reply(&ctx.p, entry, payload, &cap, &env, &var, now)
            .map(Box::new)
            .map(Planned::Prompt)
    }

    /// [Poller::take] of the board's `send`, `continue` or `new`: planned
    /// first, then the one save [Receive-ChatqCompose](src/phone-board.ps1)
    /// makes. Without a plan, or where that save would refuse it, it is the
    /// step's, unsaved, and the step says why. A replay this process has seen
    /// is only moved past.
    fn take_send(
        &mut self,
        ctx: &Ctx,
        w: &WatchState,
        rc: &ReplyConfig,
        (id, cid, payload): (&str, String, Value),
        now: Instant,
    ) -> Took {
        let field = |n: &str| to_ps_string(get(Some(&payload), n));
        let (nonce, act, handle) = (field("nonce"), field("act"), field("h"));
        if nonce.is_empty() {
            return Took::HandOver;
        }
        if w.reply_seen(&nonce) {
            return replayed(ctx, rc, id, nonce, now);
        }
        let plan = self.planning(ctx).and_then(|(st, cap, env)| {
            let pick = st.pick(&handle)?;
            if ieq(&act, "new") {
                let ask = NewAsk {
                    mode: &rc.new_mode,
                    cap: &cap,
                    culture: &ctx.culture,
                    fixed: is_fixed_drive,
                };
                return plan_new_chat(&ctx.p, pick, &payload, &ask, &env, now).map(BoardPlan::New);
            }
            let var = |name: &str| std::env::var(name).ok();
            if ieq(&act, "continue") {
                let go = plan_continue(&ctx.p, pick, &cap, &env, &var, now)?;
                return Some(BoardPlan::Continue(Box::new(go)));
            }
            let send = plan_send(&ctx.p, pick, &payload, &cap, &env, &var, now)?;
            Some(BoardPlan::Send(Box::new(send)))
        });
        let Some(plan) = plan else {
            return Took::HandOver;
        };
        let saved = match self.keep_compose(ctx, rc, (id, &payload), now) {
            Ok(saved) => saved,
            Err(took) => return *took,
        };
        Took::Saved {
            nonce,
            lines: saved.lines,
            reply: Some(Reply::Send(Box::new(Sending {
                cid,
                act,
                budget: saved.budget,
                limited: saved.limited,
                plan,
            }))),
        }
    }

    /// A compose message's id and payload when it is a `push` act.
    fn push_of(
        &self,
        rc: &ReplyConfig,
        message: &str,
        fl: chatq_core::time::Flavour,
    ) -> Option<(String, Value)> {
        let master = rc.master.as_deref().map(Vec::as_slice);
        open_compose(message, master, fl)
            .filter(|(_, o)| ieq(&to_ps_string(get(Some(o), "act")), "push"))
    }

    /// [Poller::take] of a `push` act: its nonce spent and the save made. One
    /// seen before, too old or one too many is passed over, a line for the
    /// refusals that are not replays.
    fn take_push(
        &mut self,
        ctx: &Ctx,
        w: &WatchState,
        rc: &ReplyConfig,
        (id, cid, payload): (&str, String, Value),
        now: Instant,
    ) -> Took {
        let zone = Zone::Local;
        let field = |n: &str| to_ps_string(get(Some(&payload), n));
        let (nonce, op) = (field("nonce"), field("op"));
        let sent = ts_double(get(Some(&payload), "ts"), ctx.fl);
        let hours = rc.hours.unwrap_or(0.0);
        let replay = !nonce.is_empty() && w.reply_seen(&nonce);
        let got = replystate::try_use_state(&ctx.p, hours, now, ctx.fl, zone, |s| {
            let last = s.last_id.clone();
            let taken = s.take_push(id, &nonce, sent, now);
            // the relay's ids mean nothing to ntfy.sh
            if is_kept_id(id) {
                s.last_id = last;
            }
            Ok::<_, StateError>(taken)
        });
        let taken = match got {
            Ok(taken) => taken,
            Err(e @ StateError::PsOnly(_)) => {
                self.say_ps_only(ctx, &e);
                return Took::HandOver;
            }
            Err(e) => return Took::Unsaved(e),
        };
        let again = replay || matches!(&taken, Err(why) if why == "seen before");
        let limited = acts::limited_count(&payload, ctx.fl)
            .filter(|_| !again)
            .map(acts::limited_line);
        let (lines, reply) = match taken {
            _ if replay => (Vec::new(), None),
            Ok(()) => (
                vec![format!("compose {id} - push {op}")],
                Some(Reply::Push(cid, payload)),
            ),
            Err(why) if why == "seen before" => (Vec::new(), None),
            Err(why) => (vec![format!("compose {id} refused - push - {why}")], None),
        };
        Took::Saved {
            nonce,
            lines: limited.into_iter().chain(lines).collect(),
            reply,
        }
    }

    /// The `push` acts among the lines a `reply` step is about to take, taken
    /// here first: PowerShell then finds their nonces spent and passes them
    /// over, where it would answer that push needs the native program.
    fn pushes_in(
        &mut self,
        ctx: &Ctx,
        w: &mut WatchState,
        rc: &ReplyConfig,
        rest: &[&str],
        now: Instant,
        fx: &mut dyn Effects,
    ) {
        let tc = rc.triage();
        let caches = w.poll_caches();
        for line in rest {
            let Some(Line::Candidate {
                id,
                message,
                kind: Kind::Compose,
            }) = wire::look_line(line, &tc, &caches.handled, ctx.fl)
            else {
                continue;
            };
            let Some((cid, payload)) = self.push_of(rc, &message, ctx.fl) else {
                continue;
            };
            let zone = Zone::Local;
            let field = |n: &str| to_ps_string(get(Some(&payload), n));
            let (nonce, op) = (field("nonce"), field("op"));
            let sent = ts_double(get(Some(&payload), "ts"), ctx.fl);
            let hours = rc.hours.unwrap_or(0.0);
            // where polling got to is the step's to move, or nothing before
            // this line would be looked at again after a step that failed
            let taken = replystate::try_use_state(&ctx.p, hours, now, ctx.fl, zone, |s| {
                let (last, at) = (s.last_id.clone(), s.last_polled_at);
                let taken = s.take_push(&id, &nonce, sent, now);
                (s.last_id, s.last_polled_at) = (last, at);
                Ok::<_, StateError>(taken)
            });
            let Ok(taken) = taken else {
                continue;
            };
            if w.reply_seen(&nonce) || matches!(&taken, Err(why) if why == "seen before") {
                continue;
            }
            // a refused one too: the step finds its nonce spent and says nothing
            if let Some(line) = acts::limited_count(&payload, ctx.fl).map(acts::limited_line) {
                write_reply_log(&ctx.p.log_dir(), &line, now, zone);
            }
            if taken.is_err() {
                continue;
            }
            write_reply_log(
                &ctx.p.log_dir(),
                &format!("compose {id} - push {op}"),
                now,
                zone,
            );
            w.add_reply_seen(&nonce);
            if let Err(e) = fx.act(w, &Reply::Push(cid, payload)) {
                write_reply_log(&ctx.p.log_dir(), &format!("push: error {e}"), now, zone);
            }
        }
    }

    /// The lines from the first chatqd does not take, to one `reply` step:
    /// how many messages were acted on, `acted` of them chatqd's.
    #[allow(clippy::too_many_arguments)]
    fn hand_over(
        &mut self,
        ctx: &Ctx,
        w: &mut WatchState,
        rest: &[&str],
        acted: u32,
        args: &PollArgs,
        now: Instant,
        fx: &mut dyn Effects,
    ) -> u32 {
        let rc = replyconfig::read(&read_config(&ctx.p.config(), ctx.fl), now, ctx.fl);
        self.pushes_in(ctx, w, &rc, rest, now, fx);
        let more = json!({
            "text": rest.join("\n"),
            "maxMessages": args.max_messages.saturating_sub(acted),
        });
        let args = self.step_args(args, more);
        acted + self.reply_step(ctx, w, args, now, fx)
    }

    /// The save a pass ends with, and its lines. False where only PowerShell
    /// can make it: nothing is written, and `w` is as it was.
    fn end_pass(
        &mut self,
        ctx: &Ctx,
        w: &mut WatchState,
        rc: &ReplyConfig,
        (mut caches, log, save): (PollCaches, Vec<String>, Save),
        now: Instant,
    ) -> bool {
        let zone = Zone::Local;
        let hours = rc.hours.unwrap_or(0.0);
        // the save before the lines: a save PowerShell must make is a step
        // that writes the lines itself
        let failed = match &save {
            Save::LastId { id, tags } => {
                let r = replystate::use_state(&ctx.p, hours, now, ctx.fl, zone, |s| {
                    // the relay's ids mean nothing to ntfy.sh
                    if !is_kept_id(id) {
                        s.last_id = Some(id.clone());
                    }
                    s.last_polled_at = Some(now);
                });
                match r {
                    Ok(()) => {
                        caches.saved(tags, now);
                        None
                    }
                    Err(e @ StateError::PsOnly(_)) => {
                        self.say_ps_only(ctx, &e);
                        return false;
                    }
                    Err(e) => Some(format!("could not save where polling got to: {e}")),
                }
            }
            Save::PolledAt => {
                let r = replystate::use_state(&ctx.p, hours, now, ctx.fl, zone, |s| {
                    s.last_polled_at = Some(now);
                });
                // any other failure is silent, as PowerShell's; a file only
                // PowerShell reads goes to a step, which saves it there
                if let Err(e @ StateError::PsOnly(_)) = r {
                    self.say_ps_only(ctx, &e);
                    return false;
                }
                None
            }
            Save::None => None,
        };
        let logs = ctx.p.log_dir();
        for line in log.iter().chain(&failed) {
            write_reply_log(&logs, line, now, zone);
        }
        w.set_poll_caches(&caches);
        true
    }

    /// [Get-ChatqKeptReplies](src/phone.ps1): what the relay kept of the
    /// phone's messages, in ntfy's lines; empty for no relay the phone uses
    /// and for one that failed, as ntfy.sh is asked too. One that failed is
    /// not asked again for a minute, one with no such route for 10.
    fn fetch_kept(
        &mut self,
        ctx: &Ctx,
        rc: &ReplyConfig,
        timeout: Duration,
        now: Instant,
    ) -> String {
        let (Some(relay), Some(topic)) = (&rc.keep, &rc.topic) else {
            return String::new();
        };
        if self.kept.rest.is_some_and(|t| now < t) {
            return String::new();
        }
        let url = Zeroizing::new(format!(
            "{relay}/{}/up?since={}",
            topic.as_str(),
            self.kept.id
        ));
        self.kept.rest = None;
        let fail = match (self.fetch)(&url, timeout) {
            Ok(text) => return text,
            Err(f) => f,
        };
        let old = fail == Fail::Status(404);
        self.kept.rest = Some(now + TimeDelta::minutes(if old { 10 } else { 1 }));
        let quiet = self
            .kept
            .err_at
            .is_some_and(|t| now - t < TimeDelta::minutes(10));
        if !old && !quiet {
            self.kept.err_at = Some(now);
            let line = format!("the relay could not be asked for replies: {}", fail.text());
            write_reply_log(&ctx.p.log_dir(), &line, now, Zone::Local);
        }
        String::new()
    }

    /// [Step-ChatqKeptId](src/phone.ps1): the relay is asked on from the last
    /// of its messages with every one before it recorded, as `w` has them.
    fn step_kept(&mut self, w: &WatchState, rc: &ReplyConfig, kept: &str) {
        if kept.is_empty() {
            return;
        }
        let topic = rc.topic.as_ref().map_or("", |t| t.as_str());
        let handled = w.poll_caches().handled;
        for line in kept.lines() {
            let Ok(m) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            let Some(id) = m["id"].as_str().filter(|id| is_kept_id(id)) else {
                continue;
            };
            if !handled.contains(&format!("{topic}|{id}")) {
                return;
            }
            self.kept.id = id.to_string();
        }
    }

    /// The `reply` step's args: `more` with the poll's three.
    fn step_args(&self, args: &PollArgs, more: Value) -> Value {
        let mut a = json!({
            "maxMessages": args.max_messages,
            "quick": args.quick,
            "timeoutSec": args.timeout.as_secs(),
        });
        for (k, v) in more.as_object().into_iter().flatten() {
            a[k] = v.clone();
        }
        a
    }

    /// `$rc.Server/$rc.Topic/json?poll=1&since=<since escaped>`, the topic
    /// as it is. The `ntfyBase` seam stands in for the default server only.
    fn url(&self, ctx: &Ctx, rc: &ReplyConfig, since: &str) -> Zeroizing<String> {
        let server = match &ctx.seams.ntfy_base {
            Some(b) if rc.server_default => b.as_str(),
            _ => rc.server.as_str(),
        };
        let topic = rc.topic.as_ref().map_or("", |t| t.as_str());
        let since = escape_data(since);
        Zeroizing::new(format!("{server}/{topic}/json?poll=1&since={since}"))
    }

    /// DEFERRED.md "The reply registry's reads left to PowerShell": said
    /// once in watcher.log.
    pub(super) fn say_ps_only(&mut self, ctx: &Ctx, e: &StateError) {
        if !self.ps_only_said {
            self.ps_only_said = true;
            ctx.wlog(&format!("{e} - PowerShell steps read the phone's replies"));
        }
    }

    /// One `reply` step over `w`, unless a failed one holds it back: the
    /// batch is then kept, as `lastId` has not moved. Its W is taken whole,
    /// all but `ChatqReplyPolledAt`: chatqd's, set as it polled, stays.
    fn reply_step(
        &mut self,
        ctx: &Ctx,
        w: &mut WatchState,
        args: Value,
        polled_at: Instant,
        fx: &mut dyn Effects,
    ) -> u32 {
        if self.reply.holds(polled_at) {
            return 0;
        }
        match fx.step("reply", w, args) {
            Outcome::Ok(next, result) => {
                *w = *next;
                let mut c: PollCaches = w.poll_caches();
                c.polled_at = Some(polled_at);
                w.set_poll_caches(&c);
                self.reply.ok();
                let acted = result.get("acted").and_then(Value::as_i64).unwrap_or(0);
                u32::try_from(acted).unwrap_or(0)
            }
            _ => {
                if self.reply.failed(polled_at) {
                    ctx.wlog(
                        "phone replies wait: a reply step failed - tried again in a minute or more",
                    );
                }
                0
            }
        }
    }
}

#[cfg(test)]
#[path = "reply_tests.rs"]
mod tests;
