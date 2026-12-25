//! The look at the reply topic (SPEC 3.7, 7 "M3: Native listening"):
//! [Invoke-ChatqReplyPoll](src/phone.ps1) as the loop calls it. chatqd
//! fetches, triages and logs a batch of junk itself, and writes where
//! polling got to. A batch with anything worth acting on is walked line by
//! line: chatqd saves and acts on the replies it can take itself
//! ([acts::route]); at the first message it cannot, the lines from the last
//! save on go to one `reply` step, which acts on them as PowerShell would on
//! a fetch of its own. A message chatqd has saved is never handed over, and
//! one it hands over it has not saved.
//!
//! The topic is a secret: it is in the URL and in the `reply` step's `In`,
//! and in no log line ([http::Fail] texts are fixed for that).

use super::Ctx;
use super::step::Outcome;
use crate::http::{self, Fail};
use crate::seams::{Get, Seams};
use chatq_core::config::read_config;
use chatq_core::json::{get, to_ps_string};
use chatq_core::log::write_reply_log;
use chatq_core::replyacts::{self as acts, Act, Route};
use chatq_core::replyconfig::{self, ReplyConfig};
use chatq_core::replystate::{
    self, AlertEntry, Error as StateError, Receive, ReplyState, is_kept_id,
};
use chatq_core::state::WatchState;
use chatq_core::time::{Instant, Zone};
use chatq_core::wire::{self, Feed, Kind, Line, Pass, Passed, PollCaches, Save};
use chatq_send::answer::{open_reply, ts_double};
use chrono::TimeDelta;
use serde_json::{Value, json};
use std::time::Duration;
use zeroize::Zeroizing;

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
enum Took {
    /// not chatqd's, and nothing saved
    HandOver,
    /// the save failed: it comes back with the next poll
    Unsaved(StateError),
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
    /// first line no save covers (`mark`).
    fn walk(
        &mut self,
        ctx: &Ctx,
        w: &mut WatchState,
        (rc, text, mut caches): (&ReplyConfig, &str, PollCaches),
        args: &PollArgs,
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
            // the rest waits for the next poll: lastId stays before it
            if acted >= args.max_messages {
                break;
            }
            match self.take(ctx, w, rc, (&id, &message, kind), now) {
                Took::HandOver => {
                    return self.hand_over(ctx, w, &lines[mark..], acted, args, now, fx);
                }
                Took::Unsaved(e) => {
                    for l in &log {
                        say(l);
                    }
                    log.clear();
                    say(&format!(
                        "reply {id} not acted on - the reply state could not be saved: {e}"
                    ));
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
        // a compose or a pairing answer is PowerShell's
        if kind != Kind::Reply {
            return Took::HandOver;
        }
        let master = rc.master.as_deref().map(Vec::as_slice);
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
        if payload.is_ok() && !nonce.is_empty() && route == Route::HandOver {
            return Took::HandOver;
        }
        let hours = rc.hours.unwrap_or(0.0);
        // a replay: nothing to do, only polling to move past it
        if !nonce.is_empty() && w.reply_seen(&nonce) {
            let _ = replystate::use_state(&ctx.p, hours, now, ctx.fl, zone, |s| {
                if !is_kept_id(id) {
                    s.last_id = Some(id.to_string());
                }
            });
            return Took::Saved {
                nonce,
                lines: Vec::new(),
                reply: None,
            };
        }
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
            match route {
                Route::Native(act) => Some(Reply::Act(Box::new(Taken {
                    act,
                    name,
                    aid,
                    entry,
                    payload,
                    raw: message.to_string(),
                }))),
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
    fn say_ps_only(&mut self, ctx: &Ctx, e: &StateError) {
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
