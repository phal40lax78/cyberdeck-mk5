//! The look at the reply topic (SPEC 3.7, 7 "M3: Native listening"):
//! the reply poll as the loop calls it. chatqd fetches, triages and logs a
//! batch of junk itself, and writes where polling got to. A batch with
//! anything worth acting on is walked line by line: each reply is planned
//! ([chatq_core::phonejob], [super::boardact]), saved, and only then acted on.
//! One this PC cannot do is refused in words.
//!
//! A phone's answer to a pairing is chatqd's own too: opened here, judged and
//! kept as a candidate, and after the batch paired at once where the pairing
//! alert went through Join alone ([Reply::Trusted]).
//!
//! A replies.json that does not read is left as it is and no reply is taken:
//! one log line, one page, and D/native/blocked.json for the panel.
//!
//! The topic is a secret: it is in the URL and in no log line ([http::Fail] texts are fixed for that).
//!
//! The board's other acts chatqd takes are [super::boardact]'s.

use super::boardact::{self, Composed, Turned};
use super::looping::lanes_of;
use super::panelexe::Panel;
use super::{Ctx, probe};
use crate::http::{self, Fail};
use crate::pager;
use crate::seams::{Get, Seams};
use chatq_core::askhook::config::max_mode;
use chatq_core::autoscan;
use chatq_core::board::Block;
use chatq_core::config::read_config;
use chatq_core::configfile;
use chatq_core::fsx::{FOLDER_WAIT, folder_there, read_json_raw, save_text};
use chatq_core::jobs::get_jobs;
use chatq_core::json::{get, ieq, to_pretty, to_ps_string, truthy};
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
use chatq_core::time::{Instant, Zone, parse_stamp_in, stamp_utc};
use chatq_core::wire::{self, Feed, Kind, Line, Pass, Passed, PollCaches, Save};
use chatq_send::answer::{compose_failure, open_compose, open_reply, ts_double};
use chatq_send::{Env, SystemEnv};
use chrono::TimeDelta;
use serde_json::{Value, json};
use std::rc::Rc;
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
    /// words only: it cannot be done here
    Say(String),
}

/// `-MaxMessages` as the loop's own poll has it: [PollArgs::loop_poll].
const MAX_MESSAGES: u32 = 10;

/// What a poll is asked for, which the caller knows and the poller does
/// not: the loop's own poll, or a run's tick.
#[derive(Clone, Debug, PartialEq)]
pub struct PollArgs {
    /// the most messages acted on at once
    pub max_messages: u32,
    /// the fetch's deadline
    pub timeout: Duration,
    /// its alerts go out as `-Quick` sends them
    pub quick: bool,
    /// `"#<seq>"` of the run a poll happens inside (PowerShell's
    /// `ChatqAlertJob`), read by the caller's [Effects]. None for the loop's
    /// own poll.
    pub alert_job: Option<String>,
}

impl PollArgs {
    /// The loop's poll: the poll's own defaults, no job.
    pub fn loop_poll() -> PollArgs {
        PollArgs {
            max_messages: MAX_MESSAGES,
            timeout: http::TIMEOUT,
            quick: false,
            alert_job: None,
        }
    }
}

/// The one HTTPS GET under the poll's deadline: [http::get_within], or a
/// test's stand-in.
pub type Fetch = Get;

/// What the poll keeps across the loop's passes, beside the caches `w`
/// carries.
pub struct Poller {
    proxy_auth_said: bool,
    /// why replies are not read, once it is in watcher.log
    blocked_said: Option<&'static str>,
    kept: Kept,
    fetch: Fetch,
    /// a test's: the registry does not read when a plan is made
    #[cfg(test)]
    pub(super) no_plan: bool,
    /// what a `list` and an `open` are planned by
    pub(super) panel: Rc<Panel>,
}

/// Asking the relay for the phone's messages it kept.
#[derive(Default)]
struct Kept {
    /// `ChatqReplyKeptId`: the last one recorded, asked on from
    id: String,
    /// `ChatqReplyKeptRest`: after a failure, not asked until then
    rest: Option<Instant>,
    /// `ChatqReplyKeptErrAt`: a failure last logged
    err_at: Option<Instant>,
    peek: Peek,
}

/// Between two looks at the relay alone ([Poller::peek]).
const PEEK_EVERY: TimeDelta = TimeDelta::seconds(2);
/// The most of them a UTC day: 4 hours' worth. A look reads up to the 200
/// rows a topic holds, of the 5 million a day a free D1 database gives.
const PEEKS_PER_DAY: u32 = 7200;
/// A look's deadline: the loop and a run's tick wait on it.
const PEEK_TIMEOUT: Duration = Duration::from_secs(3);

/// The looks at the relay between polls.
#[derive(Default)]
struct Peek {
    at: Option<Instant>,
    /// after a failure, none until then; the poll still asks the relay
    rest: Option<Instant>,
    /// how many, on which day
    day: (chrono::NaiveDate, u32),
    /// the last message one brought a poll forward for: one the poll could
    /// not record is not to bring every next poll forward
    id: String,
    /// what it read, for the poll it brings forward
    text: Option<String>,
}

impl Default for Poller {
    fn default() -> Poller {
        Poller {
            proxy_auth_said: false,
            blocked_said: None,
            kept: Kept::default(),
            fetch: http::get_within,
            #[cfg(test)]
            no_plan: false,
            panel: Rc::default(),
        }
    }
}

/// watcher.log's line when the system refuses chatqd its connect.
pub const FORBIDDEN_LINE: &str =
    "a firewall blocks chatqd, so phone replies cannot be read - allow chatqd.exe out";

/// watcher.log's line and the page where replies.json does not read.
const STATE_LINE: &str = "phone replies are not taken: data/replies.json does not read - \
                          it is left as it is; mend it or delete it";
/// The same where `reply.hours` is no number every PowerShell reads alike.
const HOURS_LINE: &str = "phone replies are not taken: reply.hours in data/config.json \
                          cannot be read - set a plain number";

/// Between two pages of a block no page has got out for. A firewall that
/// stops the poll may stop the page too.
const RETELL: TimeDelta = TimeDelta::hours(1);

/// D/native/blocked.json for the panel, and a page until one is sent: `told`
/// in the file says so, to a chatqd after this one too. On Windows, where
/// this chatqd meets `why` for the first time (`new`), a toast as well, which
/// needs no network.
fn note_blocked(
    ctx: &Ctx,
    pager: Option<&pager::Pager>,
    why: &str,
    text: &str,
    now: Instant,
    new: bool,
) {
    let file = ctx.p.blocked();
    let held = read_json_raw(&file, ctx.fl)
        .and_then(|(_, t)| t.value)
        .filter(|v| to_ps_string(get(Some(v), "why")) == why);
    let same = held.is_some();
    let mut at = stamp_utc(now);
    if let Some(v) = &held {
        let stamp = |n: &str| {
            let s = to_ps_string(get(Some(v), n));
            parse_stamp_in(&s, ctx.fl, Zone::Local).map(|t| (t, s))
        };
        if truthy(get(Some(v), "told")) || stamp("tried").is_some_and(|(t, _)| now - t < RETELL) {
            return;
        }
        if let Some((_, s)) = stamp("at") {
            at = s;
        }
    }
    let mut v = json!({"why": why, "at": at, "told": false, "tried": stamp_utc(now)});
    let _ = save_text(&file, &to_pretty(&v));
    if new && !same && cfg!(windows) {
        blocked_toast(ctx, text);
    }
    if pager::blocked_page(pager, text) == pager::Outcome::Sent {
        v["told"] = json!(true);
        let _ = save_text(&file, &to_pretty(&v));
    }
}

/// The toast of [note_blocked], to the capture seam where there is one. A
/// unit test without the seam shows none.
fn blocked_toast(ctx: &Ctx, text: &str) {
    let title = "chatq: phone replies cannot be read";
    let shown = match &ctx.seams.alert_capture {
        Some(c) => c.save("toast", &json!({"title": title, "text": text})),
        None if cfg!(test) => Ok(()),
        None => chatq_send::toast::show(title, text),
    };
    if let Err(e) = shown {
        ctx.dlog(&format!("the blocked toast did not show: {e}"));
    }
}

/// What a poll has done for it by the loop: the act of a saved reply
/// ([super::replyact]).
pub trait Effects {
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
    /// a message saved and refused
    Turned(Box<Turned>),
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

/// A reply the poll took, for one of chatqd's acts. The payload and the
/// message are the phone's: no Debug.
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
    /// nothing that can be taken: this line for replies.log, and polling
    /// moves past it
    Junk(String),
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
    pub fn new(seams: &Seams, panel: Rc<Panel>) -> Poller {
        let fetch: Fetch = if seams.connect_forbidden {
            |url, _| http::get_forbidden(url)
        } else {
            http::get_within
        };
        Poller {
            fetch,
            panel,
            ..Poller::default()
        }
    }

    /// A poller whose fetch is `fetch`, for tests.
    #[cfg(test)]
    fn with_fetch(fetch: Fetch) -> Poller {
        Poller {
            fetch,
            ..Poller::default()
        }
    }

    /// One poll of the reply topic, at least `min_seconds` after the last,
    /// the window already found open: how many messages were acted on.
    /// `args` is what the caller asked for. Never fails; acts go through
    /// `fx`, which the caller gives `args.alert_job`.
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
        // the time since the last poll, by the wall clock
        let min = TimeDelta::seconds(i64::from(min_seconds));
        // taken whatever comes of it, so that it brings one poll forward
        let peeked = self.kept.peek.text.take();
        if peeked.is_none()
            && caches
                .polled_at
                .is_some_and(|t| zone.wall(now) - zone.wall(t) < min)
        {
            return 0;
        }
        let cfg = read_config(&ctx.p.config(), ctx.fl);
        let rc = replyconfig::read(&cfg, now, ctx.fl);
        if !rc.on {
            // nothing is read, so nothing is kept from being read
            self.blocked_said = None;
            let _ = std::fs::remove_file(ctx.p.blocked());
            return 0;
        }
        caches.polled_at = Some(now);
        w.set_poll_caches(&caches);
        let st = match replystate::read(&ctx.p.replies(), ctx.fl, zone) {
            Ok(st) if rc.hours.is_some() => st,
            Ok(_) => {
                self.blocked(ctx, HOURS_LINE, "Phone replies are not read: set reply.hours in data/config.json on the PC to a plain number.", now);
                return 0;
            }
            Err(StateError::Unreadable(_) | StateError::Invalid(_) | StateError::PsOnly(_)) => {
                self.blocked(ctx, STATE_LINE, "Phone replies are not read: data/replies.json on the PC does not read. Mend it or delete it.", now);
                return 0;
            }
            Err(e) => {
                write_reply_log(&ctx.p.log_dir(), &format!("poll error: {e}"), now, zone);
                return 0;
            }
        };
        let kept = self.fetch_kept(ctx, &rc, peeked, args.timeout, now);
        let url = self.url(ctx, &rc, &since_of(&st, now));
        let body = (self.fetch)(&url, args.timeout);
        drop(url);
        // a firewall that blocks programs by default refuses the connect:
        // said once, and asked again no sooner than any other poll
        if matches!(body, Err(Fail::Forbidden)) && kept.is_empty() {
            self.blocked(ctx, FORBIDDEN_LINE, "A firewall rule on the PC keeps chatqd from listening, so replies from the phone are not read. Allow chatqd.exe out.", now);
            return 0;
        }
        if body.is_ok() {
            self.blocked_said = None;
            let _ = std::fs::remove_file(ctx.p.blocked());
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

    /// Replies are not read: one line in watcher.log and [note_blocked].
    fn blocked(&mut self, ctx: &Ctx, why: &'static str, text: &str, now: Instant) {
        let new = self.blocked_said.replace(why) != Some(why);
        if new {
            ctx.wlog(why);
        }
        note_blocked(ctx, pager::shared(), why, text, now, new);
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
                self.end_pass(ctx, w, rc, (caches, log, save), now);
                0
            }
        }
    }

    /// A batch with a message that checked out, walked line by line. `w` is
    /// written only where a save was made. Where an answer to a pairing was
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
        let (mut acted, mut unsaved) = (0u32, false);
        // the lines and junk since the last save
        let mut log = Vec::new();
        let mut passed = Passed::default();
        // the pairing's private key, opened at the first answer
        let mut pair_key = None;
        for line in lines {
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
            // not open is junk, as a reply that does not check out
            let mut answer = None;
            if kind == Kind::Pair {
                let key = pair_key.get_or_insert_with(|| {
                    let cfg = read_config(&ctx.p.config(), ctx.fl);
                    replyconfig::pair_key(&cfg, rc.pair_id.as_deref()).unwrap_or_default()
                });
                let pair_id = rc.pair_id.as_deref().unwrap_or("");
                let opened = if key.is_empty() {
                    Err("the pairing key cannot be read here".to_string())
                } else {
                    pairing::open_answer(&message, key, pair_id)
                };
                match opened {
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
                None => self.take(ctx, w, rc, (&id, &message, kind, args.quick), now),
            };
            match took {
                Took::Junk(line) => {
                    log.extend(wire::write_junk(
                        &mut caches.junk_log,
                        "reply",
                        &line,
                        now,
                        zone,
                        &ctx.culture,
                    ));
                    passed.tags.push(format!("{}|{id}", tc.topic.as_str()));
                    passed.id = Some(id);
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
        self.end_pass(ctx, w, rc, (caches, log, save), now);
        acted
    }

    /// One candidate: what it is, and the one save made before anything is
    /// done. Writes nothing into `w`.
    fn take(
        &mut self,
        ctx: &Ctx,
        w: &WatchState,
        rc: &ReplyConfig,
        (id, message, kind, quick): (&str, &str, Kind, bool),
        now: Instant,
    ) -> Took {
        let zone = Zone::Local;
        let master = rc.master.as_deref().map(Vec::as_slice);
        if kind == Kind::Compose {
            if let Some((cid, payload)) = open_compose(message, master, ctx.fl) {
                let act = to_ps_string(get(Some(&payload), "act"));
                if ieq(&act, "push") {
                    return self.take_push(ctx, w, rc, (id, cid, payload), now);
                }
                if ["send", "continue", "new"].iter().any(|a| ieq(&act, a)) {
                    return self.take_send(ctx, w, rc, (id, cid, payload), now);
                }
                if boardact::takes(&act) {
                    return self.take_act(ctx, w, rc, (id, message, cid, payload), quick, now);
                }
                // an act this PC does not know, refused by the save
                return self.take_refused(ctx, w, rc, (id, &cid, &payload), None, now);
            }
            if let Some((cid, why)) = compose_failure(message, master, ctx.fl) {
                return self.take_refused(ctx, w, rc, (id, &cid, &Value::Null), Some(&why), now);
            }
        }
        // a compose message that did not open (a pairing answer was opened
        // by the caller)
        if kind != Kind::Reply {
            return Took::Junk(format!("reply {id} refused - it does not open"));
        }
        let (aid, payload) = match open_reply(message, master, ctx.fl) {
            Ok((aid, p)) => (aid, Ok(p)),
            Err(f) => match f.aid {
                Some(aid) => (aid, Err((f.stage, f.error))),
                None => {
                    let why = format!("{}: {}", f.stage, f.error);
                    return Took::Junk(format!("reply {id} refused - {why}"));
                }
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
        // the save; where there is no alert to plan for, the save refuses
        let planned = matches!(
            route,
            Route::Prompt | Route::Requeue(_) | Route::Read | Route::Status
        );
        let plan = match &payload {
            Ok(p) if planned && !nonce.is_empty() => {
                // saved with no plan, it would be spent and never done
                let Some(state) = self.planning(ctx) else {
                    return Took::Unsaved(StateError::Unreadable(
                        "it did not read when the reply was to be planned".into(),
                    ));
                };
                self.plan_of(ctx, state, &aid, p, (route, &name), now)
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
        let got = replystate::use_state(&ctx.p, hours, now, ctx.fl, zone, |s| s.receive(&m, now));
        let got = match got {
            Ok(got) => got,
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
                (_, Some(Planned::Say(say))) => {
                    lines.push(format!("-> {say}"));
                    Some(Reply::Refused(say))
                }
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

    /// [Poller::take] of a message only the save has anything to say about:
    /// one that did not open (`unread`), or an act this PC does not know.
    fn take_refused(
        &mut self,
        ctx: &Ctx,
        w: &WatchState,
        rc: &ReplyConfig,
        (id, cid, payload): (&str, &str, &Value),
        unread: Option<&str>,
        now: Instant,
    ) -> Took {
        let nonce = to_ps_string(get(Some(payload), "nonce"));
        if !nonce.is_empty() && w.reply_seen(&nonce) {
            return replayed(ctx, rc, id, nonce, now);
        }
        let saved = match self.keep_compose(ctx, rc, (id, cid, payload), unread, now) {
            Ok(saved) => saved,
            Err(took) => return *took,
        };
        Took::Saved {
            nonce,
            lines: saved.lines,
            reply: saved.refused.map(|t| Reply::Turned(Box::new(t))),
        }
    }

    /// An opened answer to the pairing: judged, and kept as a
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
            return Took::Junk(format!("pairing {id} refused - no pairing is waiting"));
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
    /// held, and the phone's mode cap. None where the registry does not read.
    pub(super) fn planning(&mut self, ctx: &Ctx) -> Option<(ReplyState, String, autoscan::Env)> {
        #[cfg(test)]
        if self.no_plan {
            return None;
        }
        let zone = Zone::Local;
        let st = replystate::read(&ctx.p.replies(), ctx.fl, zone).ok()?;
        let cap = max_mode(&read_config(&ctx.p.config(), ctx.fl));
        let env = autoscan::Env {
            fl: ctx.fl,
            zone,
            claude_home: probe::claude_home(ctx),
        };
        Some((st, cap, env))
    }

    /// [plan_reply] of the prompt `payload`, [plan_requeue] of the act `name`,
    /// that a `read` is to be sent, as each one is, or the lanes of a `status`
    /// ([lanes_of]), for the alert `aid` as [Poller::planning] read the
    /// registry. None where it holds no such alert.
    fn plan_of(
        &mut self,
        ctx: &Ctx,
        (st, cap, env): (ReplyState, String, autoscan::Env),
        aid: &str,
        payload: &Value,
        (route, name): (Route, &str),
        now: Instant,
    ) -> Option<Planned> {
        let entry = st.alert(aid)?;
        Some(match route {
            Route::Requeue(act) => Planned::Requeue(Box::new(plan_requeue(
                &ctx.p, entry, act, name, &cap, &env, now,
            ))),
            Route::Status => {
                let jobs = get_jobs(&ctx.p.queue_dir(), env.fl, env.zone);
                lanes_of(ctx, &jobs, now).map_or_else(
                    || {
                        Planned::Say(
                            "cannot status it from here: the queue's limits could not be read \
                             in time - ask again"
                                .into(),
                        )
                    },
                    Planned::Status,
                )
            }
            Route::Read => Planned::Read,
            _ => {
                let var = |name: &str| std::env::var(name).ok();
                Planned::Prompt(Box::new(plan_reply(
                    &ctx.p, entry, payload, &cap, &env, &var, now,
                )))
            }
        })
    }

    /// [Poller::take] of the board's `send`, `continue` or `new`: planned
    /// first, then one save. A replay this process has seen is only moved
    /// past.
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
        if !nonce.is_empty() && w.reply_seen(&nonce) {
            return replayed(ctx, rc, id, nonce, now);
        }
        let plan = self.planning(ctx).and_then(|(st, cap, env)| {
            let pick = st.pick(&handle)?;
            let var = |name: &str| std::env::var(name).ok();
            Some(if ieq(&act, "new") {
                let ask = NewAsk {
                    mode: &rc.new_mode,
                    cap: &cap,
                    culture: &ctx.culture,
                    there: |dir| folder_there(dir, FOLDER_WAIT),
                };
                plan_new_chat(&ctx.p, pick, &payload, &ask, &env, now).map(BoardPlan::New)
            } else if ieq(&act, "continue") {
                plan_continue(&ctx.p, pick, &cap, &env, &var, now)
                    .map(|go| BoardPlan::Continue(Box::new(go)))
            } else {
                plan_send(&ctx.p, pick, &payload, &cap, &env, &var, now)
                    .map(|send| BoardPlan::Send(Box::new(send)))
            })
        });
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
        let new = ieq(&act, "new");
        let plan = match plan {
            Some(Ok(plan)) => plan,
            Some(Err(say)) => BoardPlan::Refused { say, new },
            None => BoardPlan::Refused {
                say: "nothing queued: the reply state cannot be read".into(),
                new,
            },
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

    /// The save a pass ends with, and its lines.
    fn end_pass(
        &mut self,
        ctx: &Ctx,
        w: &mut WatchState,
        rc: &ReplyConfig,
        (mut caches, log, save): (PollCaches, Vec<String>, Save),
        now: Instant,
    ) {
        let zone = Zone::Local;
        let hours = rc.hours.unwrap_or(0.0);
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
                    Err(e) => Some(format!("could not save where polling got to: {e}")),
                }
            }
            Save::PolledAt => {
                // a failure is silent, as PowerShell's
                let _ = replystate::use_state(&ctx.p, hours, now, ctx.fl, zone, |s| {
                    s.last_polled_at = Some(now);
                });
                None
            }
            Save::None => None,
        };
        let logs = ctx.p.log_dir();
        for line in log.iter().chain(&failed) {
            write_reply_log(&logs, line, now, zone);
        }
        w.set_poll_caches(&caches);
    }

    /// What the relay kept of the phone's messages, in ntfy's lines; empty for
    /// no relay the phone uses and for one that failed, as ntfy.sh is asked
    /// too. One that failed is not asked again for a minute, one with no such
    /// route for 10.
    fn fetch_kept(
        &mut self,
        ctx: &Ctx,
        rc: &ReplyConfig,
        peeked: Option<String>,
        timeout: Duration,
        now: Instant,
    ) -> String {
        let Some(url) = self.kept_url(rc) else {
            return String::new();
        };
        if let Some(text) = peeked {
            return text;
        }
        if self.kept.rest.is_some_and(|t| now < t) {
            return String::new();
        }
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

    /// The relay's route for what the phone sent after the last recorded.
    fn kept_url(&self, rc: &ReplyConfig) -> Option<Zeroizing<String>> {
        let (relay, topic) = (rc.keep.as_ref()?, rc.topic.as_ref()?);
        let (topic, id) = (topic.as_str(), &self.kept.id);
        Some(Zeroizing::new(format!("{relay}/{topic}/up?since={id}")))
    }

    /// One look at the relay alone, between polls, while the phone is in use
    /// (the caller's to know): is something new there? Then the next
    /// [Poller::poll] runs whatever its `min_seconds`, on what this read.
    /// ntfy.sh is not asked, whose rate limit is why the polls are 6 s apart.
    /// chatqd's own: PowerShell's watcher has only the polls.
    pub fn peek(&mut self, ctx: &Ctx, now: Instant) -> bool {
        let k = &self.kept;
        if k.peek.text.is_some() {
            return true;
        }
        let held = |t: Option<Instant>| t.is_some_and(|t| now < t);
        // a clock set back is no reason to wait
        let soon = k
            .peek
            .at
            .is_some_and(|t| (TimeDelta::zero()..PEEK_EVERY).contains(&(now - t)));
        let today = now.date_naive();
        let used = if k.peek.day.0 == today {
            k.peek.day.1
        } else {
            0
        };
        if soon || held(k.rest) || held(k.peek.rest) || used >= PEEKS_PER_DAY {
            return false;
        }
        let rc = replyconfig::read(&read_config(&ctx.p.config(), ctx.fl), now, ctx.fl);
        let Some(url) = self.kept_url(&rc).filter(|_| rc.on) else {
            return false;
        };
        let got = (self.fetch)(&url, PEEK_TIMEOUT);
        let p = &mut self.kept.peek;
        p.at = Some(now);
        p.day = (today, used + 1);
        let Ok(text) = got else {
            p.rest = Some(now + TimeDelta::minutes(1));
            return false;
        };
        let last = text
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|m| {
                m["id"]
                    .as_str()
                    .filter(|id| is_kept_id(id))
                    .map(str::to_string)
            })
            .next_back();
        match last {
            Some(id) if id != p.id => {
                p.id = id;
                p.text = Some(text);
                true
            }
            _ => false,
        }
    }

    /// The relay is asked on from the last of its messages with every one
    /// before it recorded, as `w` has them.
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
}

#[cfg(test)]
#[path = "reply_tests.rs"]
mod tests;
