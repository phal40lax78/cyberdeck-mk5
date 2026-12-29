//! The words and decisions of the acts chatqd takes itself from a phone reply:
//! ping, skip and stop, wake, and the answers to a permission request and to a
//! question. No effect is made here: the caller reads the job and the request,
//! writes the answer file through what it passes in, finishes or stops the job,
//! and sends the alert. A prompt's job is [crate::phonejob]'s, and so are a
//! board send's and new chat's, whose log lines and rate limit report are here.
//! Vectors: native/vectors/reply-receive.json and compose-receive.json.

use crate::askhook::config::ask_config;
use crate::askhook::questions::{of_raw, same};
use crate::askhook::{answers, digest};
use crate::askpending::Pending;
use crate::autoscan::scan::auto_title;
use crate::culture::Culture;
use crate::fsx;
use crate::jobedit::Stopped;
use crate::jobs::{ps_int, state_in};
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::permitlive;
use crate::replystate::{AlertEntry, ReplyState, compose_row};
use crate::time::{Flavour, Instant, Made, Zone, date_of_in, json_date, stamp_utc};
use crate::wire::prefix_matches;
use chrono::TimeDelta;
use serde_json::{Value, json};
use std::path::Path;

/// An act chatqd takes itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Ping,
    Skip,
    Stop,
    Wake,
    Permit,
    Refuse,
    Answer,
    /// an act named as the moved-on branch is
    MovedOn,
    /// an act named as the live-refused branch is
    LiveRefused,
}

/// A finished job queued again, [crate::phonejob]'s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Requeue {
    Retry,
    Allow,
}

impl Requeue {
    /// The act in the case the words that do not repeat the phone's use.
    pub fn word(self) -> &'static str {
        match self {
            Requeue::Retry => "retry",
            Requeue::Allow => "allow",
        }
    }
}

/// Who takes a verified act. A message with no nonce, or one whose payload
/// did not read, is refused natively whatever its act.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Native(Act),
    /// a prompt, planned before anything is saved ([crate::phonejob]); where
    /// there is no plan the `reply` step takes it
    Prompt,
    /// retry or allow, planned before anything is saved as a prompt is
    Requeue(Requeue),
    /// the whole answer again, the question of a waiting chat with it
    Read,
    /// the queue and the usage in a push, its lanes read before anything is
    /// saved; where they cannot be, the `reply` step takes it
    Status,
    /// saved, then `unknown act - ignored`
    Unknown,
}

/// The switch over a reply's act, case-blind. `moved-on` and `live-refused`
/// are branch names of its own, which an act so called reaches with nothing
/// judged: each says its branch's words.
pub fn route(act: &str) -> Route {
    let native = [
        ("ping", Act::Ping),
        ("skip", Act::Skip),
        ("stop", Act::Stop),
        ("wake", Act::Wake),
        ("permit", Act::Permit),
        ("refuse", Act::Refuse),
        ("answer", Act::Answer),
        ("moved-on", Act::MovedOn),
        ("live-refused", Act::LiveRefused),
    ];
    if let Some((_, a)) = native.iter().find(|(n, _)| ieq(act, n)) {
        return Route::Native(*a);
    }
    if ieq(act, "prompt") {
        return Route::Prompt;
    }
    if ieq(act, "retry") {
        return Route::Requeue(Requeue::Retry);
    }
    if ieq(act, "allow") {
        return Route::Requeue(Requeue::Allow);
    }
    if ieq(act, "read") {
        return Route::Read;
    }
    if ieq(act, "status") {
        Route::Status
    } else {
        Route::Unknown
    }
}

/// The line logged for an act that has no branch.
pub const UNKNOWN_ACT: &str = "unknown act - ignored";

fn field(v: Option<&Value>, name: &str) -> String {
    to_ps_string(get(v, name))
}

/// replies.log's line for a board message it takes; `h` is the payload's, left
/// out when it is nothing.
pub fn compose_line(id: &str, act: &str, h: Option<&Value>) -> String {
    let h = h.filter(|h| truthy(Some(h)));
    let h = h.map_or(String::new(), |h| format!(" {}", to_ps_string(Some(h))));
    format!("compose {id} - {act}{h}")
}

/// Its line for a message it takes and cannot answer on the down topic.
pub fn compose_unanswered(id: &str) -> String {
    format!("compose {id} - no answer: the day's down messages are used (reply.downPerDay)")
}

/// A compose payload's `rl`, the phone's sends ntfy.sh refused since its
/// last report, `-as [int]`.
pub fn limited_count(payload: &Value, fl: Flavour) -> Option<i64> {
    let n = ps_int(get(Some(payload), "rl"), fl);
    n.filter(|n| *n > 0).map(|n| i64::from(n).min(999))
}

/// The replies.log line for a phone that hit its hourly limit.
pub fn limited_line(n: i64) -> String {
    format!(
        "the phone was rate limited by ntfy.sh {n} time(s) since its last report - it waits a minute and sends again"
    )
}

/// The title of the toast it shows, once a day at most.
pub const LIMITED_TITLE: &str = "Phone replies rate limited";

/// That toast's words.
pub fn limited_toast(n: i64) -> String {
    format!(
        "ntfy.sh refused the phone's sends {n} time(s) since its last report. The page sends again after a minute; replies.log has each report."
    )
}

/// What is done of a board act once it has its outcome.
#[derive(Debug, PartialEq)]
pub struct ComposeEnd {
    /// the board kept for a resend holds no more
    pub drop_board: bool,
    /// whether a push goes, and whether with no link; None for no push
    pub no_link: Option<bool>,
}

pub fn compose_end(act: &str, ok: bool, say: &str) -> ComposeEnd {
    let drop_board = if ok {
        !ieq(act, "status")
    } else {
        say.to_ascii_lowercase().contains("out of date")
    };
    let quiet = compose_row(act).is_none_or(|r| r.quiet);
    let no_link = if quiet || (ok && ieq(act, "answer")) {
        None
    } else {
        let confirms = ["send", "new", "continue", "archive", "delete"];
        Some(!ok || confirms.iter().any(|a| ieq(act, a)))
    };
    ComposeEnd {
        drop_board,
        no_link,
    }
}

/// Whether `act`, taken with the day's down messages used, is nothing but an
/// answer, so nothing is done for it.
pub fn needs_budget(act: &str) -> bool {
    ["board", "list", "status", "read", "earlier"]
        .iter()
        .any(|a| ieq(act, a))
}

/// Whether a payload, as this PowerShell's ConvertFrom-Json reads it, holds a
/// DateTime where text was sent: what it would then say is not guessed here.
pub fn dated(v: &Value, fl: Flavour) -> bool {
    match v {
        Value::String(s) => !matches!(json_date(s, None, fl), Made::Text),
        Value::Array(a) => a.iter().any(|v| dated(v, fl)),
        Value::Object(m) => m.values().any(|v| dated(v, fl)),
        _ => false,
    }
}

/// `#<seq>` of the entry, when it has one.
fn entry_seq(entry: &AlertEntry) -> Option<i32> {
    entry.seq.filter(|n| *n != 0)
}

/// replies.log's line for a reply that is taken.
pub fn reply_line(id: &str, entry: &AlertEntry, act: &str) -> String {
    let seq = entry_seq(entry).map_or(String::new(), |n| format!(" #{n}"));
    format!("reply {id} to {}{seq}: {act}", entry.event)
}

/// `$n`: how the pushes and the log name the job.
pub fn job_label(job: Option<&Value>, entry: &AlertEntry) -> String {
    match (job, entry_seq(entry)) {
        (Some(j), _) => format!("#{}", field(Some(j), "seq")),
        (None, Some(n)) => format!("#{n}"),
        (None, None) => "that job".into(),
    }
}

/// For skip and stop about a chat that is not live: whether the job is not as
/// the alert showed it. `mark` is the entry's, `now` the job's own now
/// (chatq_send::reply::job_mark). The watcher going on by itself - queued or
/// running then and now, no new end - is not that. With no job (`now` empty)
/// nothing moved.
pub fn job_moved(mark: &str, now: &str) -> bool {
    if mark.is_empty() || now.is_empty() || mark == now {
        return false;
    }
    let part = |s: &str, i: usize| s.split('|').nth(i).unwrap_or("").to_string();
    let going = |s: &str| ieq(s, "queued") || ieq(s, "running");
    let by_itself =
        going(&part(mark, 1)) && going(&part(now, 1)) && ieq(&part(now, 2), &part(mark, 2));
    !by_itself
}

/// The push for skip or stop on a job [job_moved] found moved. `act` as the
/// phone sent it.
pub fn moved_say(job: &Value, act: &str) -> String {
    format!(
        "#{} is {} now, not as that alert saw it - nothing to {act}",
        field(Some(job), "seq"),
        field(Some(job), "state")
    )
}

/// The push for skip or stop on an alert about a chat you run yourself.
pub fn live_refused_say(act: &str) -> String {
    format!(
        "that chat is one you run yourself, not a chatq job - nothing to {act}; send it a prompt instead"
    )
}

/// The push for an act on a job no file holds; `label` is [job_label]'s. The
/// act is PowerShell's own word here, whatever case the phone sent.
pub fn gone_say(label: &str, act: Requeue) -> String {
    format!("{label} is gone - nothing to {}", act.word())
}

/// Retry's and allow's refusals of the job, in order: there, for allow a
/// Claude job, and in a state the act takes.
pub fn requeue_check(act: Requeue, job: Option<&Value>, label: &str) -> Result<(), String> {
    let Some(job) = job else {
        return Err(gone_say(label, act));
    };
    let seq = field(Some(job), "seq");
    let state = field(Some(job), "state");
    match act {
        Requeue::Retry if !state_in(job, &["failed", "needs-input"]) => {
            Err(format!("#{seq} is {state} - nothing to retry"))
        }
        Requeue::Allow if !ieq(&field(Some(job), "provider"), "claude") => {
            Err("allow is Claude only - use retry".into())
        }
        Requeue::Allow if !state_in(job, &["needs-input"]) => Err(format!(
            "#{seq} is {state} - allow is for a job that needs input"
        )),
        _ => Ok(()),
    }
}

/// The push for an act on a chat typed into at the PC since the alert.
pub fn typed_say(job: Option<&Value>, entry: &AlertEntry, act: &str) -> String {
    let title = job.and_then(|j| get(Some(j), "title"));
    let name = if truthy(title) {
        to_ps_string(title)
    } else {
        let t = entry.title.clone().unwrap_or_default();
        if t.is_empty() { "that chat".into() } else { t }
    };
    format!("{name} moved on at the PC since that alert - nothing to {act}")
}

/// The push for an act on a job answered in its chat at the PC.
pub fn answered_say(job: &Value, act: &str) -> String {
    format!(
        "#{} was answered in the chat at the PC and is closed - nothing to {act}",
        field(Some(job), "seq")
    )
}

/// ping: the whole seconds from the phone's `ts`, rounded to even. None
/// where PowerShell's `[int]` of them throws (a NaN, which the age check
/// lets by).
pub fn ping_say(machine: &str, ts: Option<f64>, now: Instant) -> Option<String> {
    let secs = match ts {
        None => "?".to_string(),
        Some(ts) => {
            let s = ((now.timestamp_millis() as f64 - ts) / 1000.0).round_ties_even();
            if !(f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&s) {
                return None;
            }
            (s as i32).to_string()
        }
    };
    Some(format!("reply reached {machine} after {secs} s"))
}

/// The `why` a skipped job's result and history carry.
pub const SKIP_WHY: &str = "skipped from the phone";

/// The states skip finishes a job from.
pub const SKIP_FROM: [&str; 3] = ["queued", "failed", "needs-input"];

/// skip's checks: Ok to finish the job ([SKIP_FROM] to `skipped`, [SKIP_WHY],
/// then [skip_done_say]), else what the push says. `label` is [job_label].
pub fn skip_check(job: Option<&Value>, label: &str) -> Result<(), String> {
    let Some(j) = job else {
        return Err(format!("{label} is gone - nothing to skip"));
    };
    let (seq, state) = (field(Some(j), "seq"), field(Some(j), "state"));
    if ieq(&state, "running") {
        return Err(format!("#{seq} is running - use stop"));
    }
    if !SKIP_FROM.iter().any(|s| ieq(&state, s)) {
        return Err(format!("#{seq} is {state} - nothing to skip"));
    }
    Ok(())
}

/// The job result skip writes.
pub fn skip_result() -> Value {
    json!({ "kind": "skipped", "reason": SKIP_WHY })
}

/// The push for a job skipped; a continue auto-continue queued says what it
/// will not be sent for (`when` from [crate::autoscan::scan::auto_when]).
pub fn skip_done_say(job: &Value, when: &str) -> String {
    let seq = field(Some(job), "seq");
    if truthy(get(Some(job), "auto")) {
        let title = auto_title(&field(Some(job), "title"));
        format!("#{seq} skipped - {title} will not be continued {when}")
    } else {
        format!("#{seq} skipped")
    }
}

/// stop's check: Ok to stop the run ([crate::jobedit::stop_run], then
/// [stop_done_say]), else what the push says.
pub fn stop_check(job: Option<&Value>, label: &str) -> Result<(), String> {
    match job {
        Some(j) if ieq(&field(Some(j), "state"), "running") => Ok(()),
        Some(j) => Err(format!(
            "{label} is {} - nothing to stop",
            field(Some(j), "state")
        )),
        None => Err(format!("{label} is gone - nothing to stop")),
    }
}

/// The push for what [crate::jobedit::stop_run] came to.
pub fn stop_done_say(job: &Value, stopped: Stopped) -> String {
    let seq = field(Some(job), "seq");
    match stopped {
        Stopped::Cancelling => format!("#{seq} stopping"),
        Stopped::Failed => format!("#{seq} marked failed - its watcher was already gone"),
        Stopped::NotRunning | Stopped::Step => format!("#{seq} had already ended"),
    }
}

/// What a wake comes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wake {
    /// nothing written
    Say(String),
    /// write `now` to data/wake, keep the time, then push this
    Send(String),
}

/// The phone's wake: `last` is the last wake this process sent, `queued`
/// counts the queued jobs, asked only when wanted.
pub fn wake(
    entry: &AlertEntry,
    last: Option<Instant>,
    now: Instant,
    queued: impl FnOnce() -> usize,
) -> Wake {
    if !ieq(&entry.event, "usage") || !ieq(entry.usage.as_deref().unwrap_or(""), "soon") {
        return Wake::Say("Send now is for a usage alert about a reset - nothing done".into());
    }
    if let Some(at) = last
        && now >= at
        && now - at < TimeDelta::minutes(2)
    {
        let m = (now - at).num_minutes().max(1);
        return Wake::Say(format!("asked {m} min ago - the watcher is on it"));
    }
    let q = queued();
    if q == 0 {
        return Wake::Say("nothing queued - nothing to send".into());
    }
    Wake::Send(format!(
        "trying the queue now - {q} queued; a probe goes first, so nothing is sent while the limit still holds"
    ))
}

/// The push when the permit answer could not be written or saved; replies.log
/// gets `permit: the answer could not be saved - <why>`.
pub const PERMIT_UNSAVED: &str = "that answer could not be handed on - try again";

/// A chat's own prompt that was answered at the PC before the phone, and one
/// whose wait ran out: the dialog stays either way.
const LIVE_PC: &str = "answered at the PC first";
/// One the PC did not show while it was held, let go as the user came back.
const LIVE_BACK: &str = "you came back first - the prompt is on the PC";
const LIVE_LATE: &str = "too late - the PC's prompt is still open";

/// What a permit or refuse came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermitSaid {
    pub say: String,
    /// the whole replies.log line, when one goes
    pub log: Option<String>,
}

/// What [permit_reply] reads besides the registry.
pub struct PermitAsk<'a> {
    /// the alert the message was sealed for
    pub aid: &'a str,
    /// the alert as [ReplyState::receive] gave it
    pub entry: &'a AlertEntry,
    pub payload: &'a Value,
    /// the message as the phone posted it
    pub raw: &'a str,
    /// the job of the entry's jobId, found by that exact id
    pub job: Option<&'a Value>,
    pub now: Instant,
    pub zone: Zone,
    pub culture: &'a Culture,
    pub fl: Flavour,
    /// data/permit-live, where a chat's own request has its lock
    pub live_dir: &'a Path,
}

fn verb(payload: &Value) -> &'static str {
    if ieq(&field(Some(payload), "act"), "permit") {
        "allow"
    } else {
        "deny"
    }
}

/// The permit reply's check before the lock: what the push says for an alert
/// that asked for nothing. None to go on into [permit_reply] under
/// [crate::replystate::try_use_state].
pub fn permit_none(entry: &AlertEntry, payload: &Value) -> Option<String> {
    entry.permit.is_none().then(|| {
        format!(
            "that alert asks for no permission - nothing to {}",
            verb(payload)
        )
    })
}

/// The permit reply's block under the reply state's lock: run it in
/// [crate::replystate::try_use_state]. `request` reads
/// data/permit/<jobId>/<rid>.req.json (None where it does not read); `write`
/// saves the answer file ([permit_answer_file]) as <rid>.ans.json beside it.
/// The entry says answered only once `write` answered Ok; its Err saves
/// nothing. An alert of a chat the user runs has no job: both are in
/// data/permit-live (native/SPEC.md 5.5.9).
pub fn permit_reply<E>(
    st: &mut ReplyState,
    ask: &PermitAsk,
    request: impl FnOnce(&str) -> Option<Value>,
    write: impl FnOnce(&str, &Value) -> Result<(), E>,
) -> Result<PermitSaid, E> {
    let verb = verb(ask.payload);
    let allow = verb == "allow";
    let none = || PermitSaid {
        say: format!("that alert asks for no permission - nothing to {verb}"),
        log: None,
    };
    let Some(pe) = st.alert_mut(ask.aid).and_then(|e| e.permit.as_mut()) else {
        return Ok(none());
    };
    let pre = ask.entry.permit.as_ref();
    let live = pre
        .and_then(|p| p.run.as_deref())
        .is_some_and(|r| ieq(r, permitlive::LIVE));
    let line = |what: &str| {
        let rid = pre.and_then(|p| p.rid.as_deref()).unwrap_or("");
        let tool = pre.and_then(|p| p.tool.as_deref()).unwrap_or("");
        if live {
            return format!("permit {rid} {tool}: {what}");
        }
        let seq = ask.entry.seq.map_or(String::new(), |n| n.to_string());
        format!("permit {rid} #{seq} {tool}: {what}")
    };
    let said = |say: String, what: Option<&str>| {
        Ok(PermitSaid {
            say,
            log: what.map(line),
        })
    };
    let hhmm =
        |t: Option<Instant>| t.map_or("?".to_string(), |t| ask.culture.hh_mm(&ask.zone.wall(t)));
    let state = pe.state.clone().unwrap_or_default();
    let late = |until| {
        if live {
            LIVE_LATE.to_string()
        } else {
            format!("too late - at {until} nobody had answered, so Claude was told no")
        }
    };
    // what says the prompt is no longer anyone's to answer
    let ended = || {
        if live {
            format!("that chat has ended - nothing to {verb}")
        } else {
            format!("that run is over - nothing to {verb}")
        }
    };
    if ieq(&state, "allowed") {
        return said(
            format!("already answered - allowed at {}", hhmm(pe.answered_at)),
            None,
        );
    }
    if ieq(&state, "refused") {
        return said(
            format!("already answered - denied at {}", hhmm(pe.answered_at)),
            None,
        );
    }
    if ieq(&state, "timeout") {
        return said(late(hhmm(pe.until)), None);
    }
    if live && ieq(&state, "pc") {
        return said(LIVE_PC.to_string(), None);
    }
    if live && ieq(&state, "back") {
        return said(LIVE_BACK.to_string(), None);
    }
    if ieq(&state, "gone") || (live && ieq(&state, "off")) {
        return said(ended(), None);
    }
    if pe.until.is_none_or(|u| u < ask.now) {
        pe.state = Some("timeout".into());
        return said(late(hhmm(pe.until)), Some("timeout"));
    }
    let h = field(Some(ask.payload), "h");
    if allow && !prefix_matches(&h, pe.digest.as_deref().unwrap_or(""), ask.fl) {
        return said(
            "the request changed after it was shown - nothing allowed".into(),
            Some("declined the answer names another request"),
        );
    }
    let rid = pe.rid.clone().unwrap_or_default();
    let rq = request(&rid).filter(|r| truthy(Some(r)));
    if live {
        let is = rq
            .as_ref()
            .map_or(String::new(), |r| field(Some(r), "state"));
        if ieq(&is, "pc") {
            pe.state = Some("pc".into());
            return said(LIVE_PC.to_string(), Some("pc"));
        }
        if ieq(&is, "back") {
            pe.state = Some("back".into());
            return said(LIVE_BACK.to_string(), Some("back"));
        }
        if ieq(&is, "allowed") || ieq(&is, "refused") {
            let word = if ieq(&is, "allowed") {
                "allowed"
            } else {
                "denied"
            };
            pe.state = Some(is.clone());
            pe.answered_at = Some(ask.now);
            return said(
                format!("already answered - {word} at {}", hhmm(pe.answered_at)),
                Some(&is),
            );
        }
        if ieq(&is, "timeout") {
            pe.state = Some("timeout".into());
            return said(LIVE_LATE.to_string(), Some("timeout"));
        }
        // with no aid saved the hook takes no answer, so none is said sent
        let sent = fsx::read_json(&permitlive::sent_file(ask.live_dir, &rid), ask.fl);
        if sent.as_ref().and_then(permitlive::aid_of).is_none()
            || !rq
                .as_ref()
                .is_some_and(|r| permitlive::is_open(r, ask.live_dir, ask.now, ask.fl, ask.zone))
        {
            pe.state = Some("gone".into());
            return said(ended(), Some("gone"));
        }
    }
    // settled by the bridge from a device answer, before a tick said so
    let done = rq
        .as_ref()
        .map_or(String::new(), |r| field(Some(r), "answer"));
    if ieq(&done, "allowed") || ieq(&done, "refused") {
        let word = if ieq(&done, "allowed") {
            "allowed"
        } else {
            "denied"
        };
        pe.state = Some(done.clone());
        pe.answered_at = Some(ask.now);
        return said(
            format!("already answered - {word} at {}", hhmm(pe.answered_at)),
            Some(&done),
        );
    }
    let over = !live
        && (ask.job.is_none_or(|j| {
            !ieq(&field(Some(j), "state"), "running")
                || !prefix_matches(
                    &field(Some(j), "runId"),
                    pe.run.as_deref().unwrap_or(""),
                    ask.fl,
                )
        }) || rq
            .as_ref()
            .is_none_or(|r| truthy(get(Some(r), "withdrawn"))));
    if over {
        pe.state = Some("gone".into());
        return said(
            format!("that run is over - nothing to {verb}"),
            Some("gone"),
        );
    }
    // the answer is on disk before the entry says answered
    let act = field(Some(ask.payload), "act");
    write(
        &rid,
        &permit_answer_file(&rid, ask.aid, &act, ask.raw, ask.now),
    )?;
    let new = if allow { "allowed" } else { "refused" };
    pe.state = Some(new.into());
    pe.answered_at = Some(ask.now);
    let tool = pe.tool.clone().unwrap_or_default();
    let n = ask.job.map_or("the job".to_string(), |j| {
        format!("#{}", field(Some(j), "seq"))
    });
    let note = if field(Some(ask.payload), "text").trim().is_empty() {
        ""
    } else {
        " (with your note)"
    };
    let say = if live {
        let title = ask.entry.title.as_deref().filter(|t| !t.is_empty());
        let title = title.unwrap_or("the chat");
        if allow {
            format!("sent - Allow once for {tool} in {title}")
        } else {
            format!("sent - Deny for {tool} in {title}{note}")
        }
    } else if allow {
        format!("allowed - {tool} for {n}, the run goes on")
    } else {
        format!("denied - {tool} for {n}; Claude was told{note}")
    };
    said(say, Some(new))
}

/// The permit answer file, <rid>.ans.json.
pub fn permit_answer_file(rid: &str, aid: &str, act: &str, raw: &str, now: Instant) -> Value {
    json!({"v": 1, "rid": rid, "aid": aid, "act": act, "raw": raw, "at": stamp_utc(now)})
}

/// The answer file of a question, saved as data/ask/<rid>.ans.json.
pub fn ask_answer_file(rid: &str, via: &str, raw: &str, now: Instant) -> Value {
    json!({"v": 1, "rid": rid, "via": via, "raw": raw, "at": stamp_utc(now)})
}

/// `-cmatch '^[a-z2-7]{10}$'`: a request id that may name a file. Ask
/// [ask_reply]'s caller reads data/ask/<rid>.req.json only for one.
pub fn ask_rid_ok(rid: &str) -> bool {
    let rid = rid.strip_suffix('\n').unwrap_or(rid);
    rid.len() == 10 && rid.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'))
}

/// The chat an answer is for: an alert's entry, or a board handle's pick.
pub struct AskSource<'a> {
    /// its sessionId, "" for none
    pub session_id: &'a str,
    /// its title, "" for none
    pub title: &'a str,
    /// its transcript, folder and config dir, by which the caller finds the
    /// transcript of the question
    pub path: Option<&'a str>,
    pub cwd: Option<&'a str>,
    pub home: Option<&'a str>,
}

/// What [ask_reply] reads.
pub struct AskAsk<'a> {
    /// config.json
    pub config: &'a Value,
    pub payload: &'a Value,
    pub source: &'a AskSource<'a>,
    /// `-Via`: `alert` or `board`
    pub via: &'a str,
    /// data/ask/<rid>.req.json as read; None for none, or an rid [ask_rid_ok]
    /// refuses
    pub req: Option<&'a Value>,
    pub now: Instant,
    pub zone: Zone,
    pub culture: &'a Culture,
    pub fl: Flavour,
}

/// What an answer from the phone came to.
#[derive(Clone, Debug, PartialEq)]
pub enum AskSaid {
    No {
        say: String,
        /// a replies.log line, when one goes
        log: Option<String>,
        /// the hook is gone: set the request's state to `gone`, from `open`
        gone: bool,
    },
    Send {
        rid: String,
        /// the pending call's id, for [crate::asklanded]'s record
        tool_use_id: String,
        /// question text to answer, in order
        answers: Vec<(String, String)>,
        say: String,
        log: String,
    },
}

/// A question's answer from the phone, its checks in order. `alive` is whether
/// the request's ask hook still runs; `pending` is the question pending in the
/// chat's own transcript, read afresh. On [AskSaid::Send] the caller saves
/// [ask_answer_file], records the answer as sent, then logs.
pub fn ask_reply(
    a: &AskAsk,
    alive: impl FnOnce(&Value) -> bool,
    pending: impl FnOnce() -> Option<Pending>,
) -> AskSaid {
    let no = |say: String| AskSaid::No {
        say,
        log: None,
        gone: false,
    };
    if !ask_config(a.config, a.fl).on {
        return no(
            "nothing answered - the PC takes no answers from the phone (chatnotify -Ask on)".into(),
        );
    }
    let held = "that question is no longer held - answer it at the PC";
    let rid = field(Some(a.payload), "rid");
    let Some(req) = a.req.filter(|r| ask_rid_ok(&rid) && truthy(Some(r))) else {
        return no(held.into());
    };
    let session = field(Some(req), "session");
    if !ieq(&session, a.source.session_id) {
        return AskSaid::No {
            say: held.into(),
            log: Some(format!("ask {rid} - an answer for another chat's question")),
            gone: false,
        };
    }
    let date = |name: &str| date_of_in(get(Some(req), name), a.fl, a.zone);
    let hhmm = |t: Option<Instant>| t.map_or("?".to_string(), |t| a.culture.hh_mm(&a.zone.wall(t)));
    let until = date("until");
    let late = format!(
        "too late - the phone could answer until {}; answer it at the PC",
        hhmm(until)
    );
    let state = field(Some(req), "state");
    let overlay = ieq(&field(Some(req), "answeredVia"), "overlay");
    if ieq(&state, "pc") || (ieq(&state, "answered") && overlay) {
        return no("already answered at the PC".into());
    }
    if ieq(&state, "answered") {
        return no(format!(
            "already answered - from the phone at {}",
            hhmm(date("answeredAt"))
        ));
    }
    if ieq(&state, "declined") {
        return no(format!(
            "not answered - {} (see the page)",
            field(Some(req), "why")
        ));
    }
    if !ieq(&state, "open") || until.is_none_or(|u| u <= a.now) {
        return no(late);
    }
    if !alive(req) {
        return AskSaid::No {
            say: late,
            log: None,
            gone: true,
        };
    }
    let raw = field(Some(req), "questionsRaw");
    if !prefix_matches(
        &field(Some(a.payload), "qh"),
        &digest(&rid, &session, &raw),
        a.fl,
    ) {
        return AskSaid::No {
            say: "that question changed after it was shown - nothing sent".into(),
            log: Some(format!("ask {rid} - the digest does not match")),
            gone: false,
        };
    }
    let waiting = pending();
    let questions = of_raw(&raw);
    let call = field(Some(req), "toolUseId");
    let Some(p) = waiting.filter(|p| {
        same(&p.questions, &questions)
            && (!truthy(get(Some(req), "toolUseId")) || ieq(&call, &p.tool_use_id))
    }) else {
        return no("that chat is not waiting on that question any more".into());
    };
    let got = answers::convert(
        &questions,
        get(Some(a.payload), "a"),
        get(Some(a.payload), "o"),
    );
    let answers = match got {
        Ok(v) => v,
        Err(why) => return no(format!("answer every question - nothing sent ({why})")),
    };
    let name = if a.source.title.is_empty() {
        "the chat"
    } else {
        a.source.title
    };
    AskSaid::Send {
        say: format!(
            "sent your answer to {name} - it goes on, unless it was answered at the PC first"
        ),
        log: format!("ask {rid} - answer sent to the hook ({})", a.via),
        tool_use_id: p.tool_use_id,
        answers,
        rid,
    }
}

/// An alert as a job: what a push about a chat you run yourself is about, in a
/// job's shape.
pub fn live_job(entry: &AlertEntry) -> Value {
    let text = |v: &Option<String>| v.clone().filter(|s| !s.is_empty());
    json!({
        "id": null,
        "seq": null,
        "sessionId": text(&entry.session_id),
        "provider": text(&entry.provider).unwrap_or_else(|| "claude".into()),
        "title": text(&entry.title),
        "path": text(&entry.path),
        "cwd": text(&entry.cwd),
        "home": entry.home.as_ref().and_then(text),
        "state": "live",
        "live": true,
    })
}

/// Whether the push of a native act is about [live_job] rather than nothing:
/// no job, and the alert a live one, or `moved` ([job_moved]) on a chat.
pub fn about_live(job: bool, entry: &AlertEntry, moved: bool) -> bool {
    !job && (entry.live || (moved && entry.session_id.as_deref().is_some_and(|s| !s.is_empty())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::DateTime;

    // what reply-receive's masked seconds cannot pin
    #[test]
    fn ping_rounds_to_even_as_ps_int_does() {
        let now = DateTime::from_timestamp(1000, 0).unwrap();
        let say = |ms: f64| ping_say("pc", Some(1_000_000.0 - ms), now);
        assert_eq!(say(2500.0).unwrap(), "reply reached pc after 2 s");
        assert_eq!(say(3500.0).unwrap(), "reply reached pc after 4 s");
        assert_eq!(ping_say("pc", Some(f64::NAN), now), None);
        assert_eq!(
            ping_say("pc", None, now).unwrap(),
            "reply reached pc after ? s"
        );
    }

    /// The phone's answer to a chat's own prompt: the alert's state `alert`,
    /// the request's `request`, its hook holding the lock while `held`.
    #[cfg(windows)]
    fn live(name: &str, alert: &str, request: &str, held: bool, act: &str, note: &str) -> String {
        tap(name, "the build", alert, request, held, act, note).say
    }

    /// What one [tap] left, and what a second one on the same alert says.
    #[cfg(windows)]
    struct Tapped {
        say: String,
        /// the answer file as written, None where none was
        ans: Option<Value>,
        /// the alert's permit state as replies.json keeps it
        state: String,
        again: String,
    }

    #[cfg(windows)]
    fn tap(
        name: &str,
        title: &str,
        alert: &str,
        request: &str,
        held: bool,
        act: &str,
        note: &str,
    ) -> Tapped {
        use crate::paths::Paths;
        use crate::permitbridge::digest;
        use crate::replystate::try_use_state;
        use std::os::windows::fs::OpenOptionsExt;
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("replyacts-live-{name}"));
        let _ = std::fs::remove_dir_all(&d);
        let p = Paths::new(&std::path::absolute(&d).unwrap().to_string_lossy());
        let dir = p.permit_live_dir();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(p.queue_dir()).unwrap();
        let now = chrono::Utc::now();
        let until = stamp_utc(now + TimeDelta::hours(1));
        let dig = digest("r", "Bash", "{}");
        let entry = json!({"at": stamp_utc(now), "expires": until, "event": "permission",
            "uses": 0, "title": title, "permit": {"rid": "r", "run": "live",
            "digest": dig, "state": alert, "tool": "Bash", "until": until}});
        std::fs::write(
            p.replies(),
            json!({"alerts": {"aaaaaaaaaa": entry}}).to_string(),
        )
        .unwrap();
        let rq = json!({"v": 1, "rid": "r", "state": request, "tool": "Bash", "inputRaw": "{}",
            "digest": dig, "until": until, "lock": true});
        let _lock = held.then(|| {
            std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .share_mode(0)
                .open(dir.join("r.lock"))
                .unwrap()
        });
        let sent = match name {
            "no-sent" => None,
            "no-aid" => Some(json!({"v": 1, "rid": "r"})),
            _ => Some(json!({"v": 1, "rid": "r", "aid": "aaaaaaaaaa"})),
        };
        if let Some(s) = sent {
            std::fs::write(permitlive::sent_file(&dir, "r"), s.to_string()).unwrap();
        }
        let payload = json!({"act": act, "h": dig, "text": note});
        let culture = Culture::invariant();
        let mut ans = None;
        let mut tap_once = || {
            try_use_state(&p, 0.0, now, Flavour::Core, Zone::Local, |st| {
                let entry = st.alert("aaaaaaaaaa").unwrap().clone();
                let ask = PermitAsk {
                    aid: "aaaaaaaaaa",
                    entry: &entry,
                    payload: &payload,
                    raw: "sealed",
                    job: None,
                    now,
                    zone: Zone::Local,
                    culture: &culture,
                    fl: Flavour::Core,
                    live_dir: &dir,
                };
                permit_reply::<crate::replystate::Error>(
                    st,
                    &ask,
                    |_| Some(rq.clone()),
                    |_, v| {
                        ans = Some(v.clone());
                        Ok(())
                    },
                )
            })
            .unwrap()
            .say
        };
        let say = tap_once();
        let again = tap_once();
        let state = crate::replystate::read(&p.replies(), Flavour::Core, Zone::Local)
            .unwrap()
            .alert("aaaaaaaaaa")
            .and_then(|e| e.permit.as_ref())
            .and_then(|p| p.state.clone())
            .unwrap_or_default();
        assert_eq!(ans.is_some(), say.starts_with("sent - "), "{say}");
        Tapped {
            say,
            ans,
            state,
            again,
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_chats_own_prompt_is_answered_while_its_hook_waits() {
        for (name, alert, request, held, act, note, say) in [
            (
                "allow",
                "open",
                "open",
                true,
                "permit",
                "",
                "sent - Allow once for Bash in the build",
            ),
            (
                "deny",
                "open",
                "open",
                true,
                "refuse",
                "",
                "sent - Deny for Bash in the build",
            ),
            (
                "note",
                "open",
                "open",
                true,
                "refuse",
                "no",
                "sent - Deny for Bash in the build (with your note)",
            ),
            (
                "pc",
                "pc",
                "pc",
                false,
                "permit",
                "",
                "answered at the PC first",
            ),
            (
                "pc-file",
                "open",
                "pc",
                false,
                "permit",
                "",
                "answered at the PC first",
            ),
            (
                "back",
                "back",
                "back",
                false,
                "permit",
                "",
                "you came back first - the prompt is on the PC",
            ),
            (
                "back-file",
                "open",
                "back",
                false,
                "permit",
                "",
                "you came back first - the prompt is on the PC",
            ),
            (
                "timeout",
                "open",
                "timeout",
                false,
                "permit",
                "",
                "too late - the PC's prompt is still open",
            ),
            (
                "gone",
                "gone",
                "gone",
                false,
                "permit",
                "",
                "that chat has ended - nothing to allow",
            ),
            (
                "off",
                "off",
                "off",
                false,
                "refuse",
                "",
                "that chat has ended - nothing to deny",
            ),
            (
                "dead",
                "open",
                "open",
                false,
                "refuse",
                "",
                "that chat has ended - nothing to deny",
            ),
        ] {
            assert_eq!(live(name, alert, request, held, act, note), say, "{name}");
        }
        let said = live("done", "open", "allowed", false, "permit", "");
        assert!(said.starts_with("already answered - allowed at "), "{said}");
    }

    /// An Allow leaves the answer as posted and the entry allowed; the second
    /// tap is told so. A chat with no title is "the chat".
    #[cfg(windows)]
    #[test]
    fn a_live_answer_is_kept_as_posted_and_a_second_tap_told() {
        let a = tap("kept", "the build", "open", "open", true, "permit", "");
        let ans = a.ans.unwrap();
        assert_eq!(ans["aid"], "aaaaaaaaaa");
        assert_eq!(ans["act"], "permit");
        assert_eq!(ans["raw"], "sealed");
        assert_eq!(a.state, "allowed");
        assert!(
            a.again.starts_with("already answered - allowed at "),
            "{}",
            a.again
        );
        let d = tap("bare", "", "open", "open", true, "refuse", "not that one");
        assert_eq!(d.say, "sent - Deny for Bash in the chat (with your note)");
        assert_eq!(d.state, "refused");
    }

    /// A request whose sent.json is missing or names no aid: the hook could
    /// not open an answer, so none is written and none is said sent.
    #[cfg(windows)]
    #[test]
    fn a_request_with_no_aid_saved_takes_no_answer() {
        for name in ["no-sent", "no-aid"] {
            let t = tap(name, "the build", "open", "open", true, "permit", "");
            assert_eq!(t.say, "that chat has ended - nothing to allow", "{name}");
            assert_eq!(t.state, "gone", "{name}");
            assert!(t.ans.is_none(), "{name}");
        }
    }

    /// Answered at the PC, or gone: the state is kept in replies.json, the
    /// second tap says the same and no answer is written.
    #[cfg(windows)]
    #[test]
    fn a_request_that_is_over_keeps_its_state_and_takes_no_answer() {
        for (name, alert, request, state) in [
            ("k-pc", "open", "pc", "pc"),
            ("k-back", "open", "back", "back"),
            ("k-timeout", "open", "timeout", "timeout"),
            ("k-off", "off", "off", "off"),
            ("k-dead", "open", "open", "gone"),
        ] {
            let t = tap(name, "the build", alert, request, false, "permit", "");
            assert_eq!(t.state, state, "{name}");
            assert_eq!(t.again, t.say, "{name}");
            assert!(t.ans.is_none(), "{name}");
        }
    }

    #[test]
    fn an_overlay_answer_was_not_the_phones() {
        let config = json!({"ask": {"on": true}});
        let payload = json!({"rid": "abcdefghij"});
        let now = chrono::Utc::now();
        let said = |via: &str| {
            let req = json!({"rid": "abcdefghij", "session": "s", "state": "answered",
                "answeredAt": stamp_utc(now), "answeredVia": via});
            let asked = AskAsk {
                config: &config,
                payload: &payload,
                source: &AskSource {
                    session_id: "s",
                    title: "",
                    path: None,
                    cwd: None,
                    home: None,
                },
                via: "alert",
                req: Some(&req),
                now,
                zone: Zone::Local,
                culture: &Culture::invariant(),
                fl: Flavour::Desktop,
            };
            match ask_reply(&asked, |_| false, || None) {
                AskSaid::No { say, .. } => say,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(said("overlay"), "already answered at the PC");
        assert!(said("").starts_with("already answered - from the phone at "));
    }

    #[test]
    fn acts_route_case_blind() {
        assert_eq!(route("SKIP"), Route::Native(Act::Skip));
        assert_eq!(route("Prompt"), Route::Prompt);
        assert_eq!(route("RETRY"), Route::Requeue(Requeue::Retry));
        assert_eq!(route("Allow"), Route::Requeue(Requeue::Allow));
        assert_eq!(route("Status"), Route::Status);
        assert_eq!(route("Read"), Route::Read);
        assert_eq!(route("Moved-On"), Route::Native(Act::MovedOn));
        assert_eq!(route("compose"), Route::Unknown);
        assert_eq!(route(""), Route::Unknown);
    }
}
