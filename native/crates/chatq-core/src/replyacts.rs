//! The words and decisions of the acts chatqd takes itself from a phone
//! reply: [Invoke-ChatqReply](src/phone.ps1)'s ping, skip and stop,
//! [Invoke-ChatqReplyWake](src/phone-extras.ps1),
//! [Invoke-ChatqPermitReply](src/permit.ps1) and
//! [Invoke-ChatqAskReply](src/ask.ps1). No effect is made here: the caller
//! reads the job and the request, writes the answer file through what it
//! passes in, finishes or stops the job, and sends the alert. Vector:
//! native/vectors/reply-receive.json.

use crate::askhook::config::ask_config;
use crate::askhook::questions::{of_raw, same};
use crate::askhook::{answers, digest};
use crate::askpending::Pending;
use crate::autoscan::scan::auto_title;
use crate::culture::Culture;
use crate::jobedit::Stopped;
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::replystate::{AlertEntry, ReplyState};
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_utc};
use crate::wire::prefix_matches;
use chrono::TimeDelta;
use serde_json::{Value, json};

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
}

/// Who takes a verified act. A message with no nonce, or one whose payload
/// did not read, is refused natively whatever its act.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Native(Act),
    /// left to the `reply` step, decided before anything is saved
    HandOver,
    /// saved, then `unknown act - ignored`
    Unknown,
}

/// [Invoke-ChatqReply](src/phone.ps1)'s switch, case-blind as it is.
/// `moved-on` and `live-refused` are its own branch names, which an act so
/// called would reach: handed over.
pub fn route(act: &str) -> Route {
    let native = [
        ("ping", Act::Ping),
        ("skip", Act::Skip),
        ("stop", Act::Stop),
        ("wake", Act::Wake),
        ("permit", Act::Permit),
        ("refuse", Act::Refuse),
        ("answer", Act::Answer),
    ];
    if let Some((_, a)) = native.iter().find(|(n, _)| ieq(act, n)) {
        return Route::Native(*a);
    }
    let other = [
        "prompt",
        "retry",
        "allow",
        "status",
        "read",
        "moved-on",
        "live-refused",
    ];
    if other.iter().any(|n| ieq(act, n)) {
        Route::HandOver
    } else {
        Route::Unknown
    }
}

/// The line [Invoke-ChatqReply](src/phone.ps1) logs for an act it has no
/// branch for.
pub const UNKNOWN_ACT: &str = "unknown act - ignored";

fn field(v: Option<&Value>, name: &str) -> String {
    to_ps_string(get(v, name))
}

/// `#<seq>` of the entry, when it has one.
fn entry_seq(entry: &AlertEntry) -> Option<i32> {
    entry.seq.filter(|n| *n != 0)
}

/// [Receive-ChatqReply](src/phone.ps1)'s line for a reply it takes.
pub fn reply_line(id: &str, entry: &AlertEntry, act: &str) -> String {
    let seq = entry_seq(entry).map_or(String::new(), |n| format!(" #{n}"));
    format!("reply {id} to {}{seq}: {act}", entry.event)
}

/// `$n`: how [Invoke-ChatqReply](src/phone.ps1) names the job.
pub fn job_label(job: Option<&Value>, entry: &AlertEntry) -> String {
    match (job, entry_seq(entry)) {
        (Some(j), _) => format!("#{}", field(Some(j), "seq")),
        (None, Some(n)) => format!("#{n}"),
        (None, None) => "that job".into(),
    }
}

/// [Get-ChatqMovedOn](src/phone.ps1) `-JobOnly`, for skip and stop about a
/// chat that is not live: whether the job is not as the alert showed it.
/// `mark` is the entry's, `now` the job's own now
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
/// will not be sent for ([Get-ChatqAutoSkipText](src/auto-continue.ps1),
/// `when` from [crate::autoscan::scan::auto_when]).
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
    /// write `now` to data/wake ([Send-ChatqWake](src/watcher.ps1)), keep the
    /// time, then push this
    Send(String),
}

/// [Invoke-ChatqReplyWake](src/phone-extras.ps1): `last` is the last wake
/// this process sent, `queued` counts the queued jobs, asked only when
/// wanted.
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
    /// [Find-ChatqJob](src/queue.ps1) `-Exact` of the entry's jobId
    pub job: Option<&'a Value>,
    pub now: Instant,
    pub zone: Zone,
    pub culture: &'a Culture,
    pub fl: Flavour,
}

fn verb(payload: &Value) -> &'static str {
    if ieq(&field(Some(payload), "act"), "permit") {
        "allow"
    } else {
        "deny"
    }
}

/// [Invoke-ChatqPermitReply](src/permit.ps1)'s check before the lock: what
/// the push says for an alert that asked for nothing. None to go on into
/// [permit_reply] under [crate::replystate::try_use_state].
pub fn permit_none(entry: &AlertEntry, payload: &Value) -> Option<String> {
    entry.permit.is_none().then(|| {
        format!(
            "that alert asks for no permission - nothing to {}",
            verb(payload)
        )
    })
}

/// The block [Invoke-ChatqPermitReply](src/permit.ps1) runs under
/// [Use-ChatqReplyState](src/phone.ps1): run it in
/// [crate::replystate::try_use_state]. `request` reads
/// data/permit/<jobId>/<rid>.req.json as Read-ChatqJson does; `write` saves
/// the answer file ([permit_answer_file]) as <rid>.ans.json beside it. The
/// entry says answered only once `write` answered Ok; its Err saves nothing.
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
    let line = |what: &str| {
        let rid = pre.and_then(|p| p.rid.as_deref()).unwrap_or("");
        let tool = pre.and_then(|p| p.tool.as_deref()).unwrap_or("");
        let seq = ask.entry.seq.map_or(String::new(), |n| n.to_string());
        format!("permit {rid} #{seq} {tool}: {what}")
    };
    let said = |say: String, what: Option<&str>| {
        Ok(PermitSaid {
            say,
            log: what.map(&line),
        })
    };
    let hhmm =
        |t: Option<Instant>| t.map_or("?".to_string(), |t| ask.culture.hh_mm(&ask.zone.wall(t)));
    let state = pe.state.clone().unwrap_or_default();
    let late = |until| format!("too late - at {until} nobody had answered, so Claude was told no");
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
    if ieq(&state, "gone") {
        return said(format!("that run is over - nothing to {verb}"), None);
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
    let over = ask.job.is_none_or(|j| {
        !ieq(&field(Some(j), "state"), "running")
            || !prefix_matches(
                &field(Some(j), "runId"),
                pe.run.as_deref().unwrap_or(""),
                ask.fl,
            )
    }) || rq
        .as_ref()
        .is_none_or(|r| truthy(get(Some(r), "withdrawn")));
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
    let say = if allow {
        format!("allowed - {tool} for {n}, the run goes on")
    } else {
        let note = if field(Some(ask.payload), "text").trim().is_empty() {
            ""
        } else {
            " (with your note)"
        };
        format!("denied - {tool} for {n}; Claude was told{note}")
    };
    said(say, Some(new))
}

/// [Write-ChatqPermitAnswer](src/permit.ps1)'s <rid>.ans.json.
pub fn permit_answer_file(rid: &str, aid: &str, act: &str, raw: &str, now: Instant) -> Value {
    json!({"v": 1, "rid": rid, "aid": aid, "act": act, "raw": raw, "at": stamp_utc(now)})
}

/// The answer file [Invoke-ChatqAskReply](src/ask.ps1) saves as
/// data/ask/<rid>.ans.json.
pub fn ask_answer_file(rid: &str, via: &str, raw: &str, now: Instant) -> Value {
    json!({"v": 1, "rid": rid, "via": via, "raw": raw, "at": stamp_utc(now)})
}

/// `-cmatch '^[a-z2-7]{10}$'`: a request id that may name a file. Ask
/// [ask_reply]'s caller reads data/ask/<rid>.req.json only for one.
pub fn ask_rid_ok(rid: &str) -> bool {
    let rid = rid.strip_suffix('\n').unwrap_or(rid);
    rid.len() == 10 && rid.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'))
}

/// What [ask_reply] reads.
pub struct AskAsk<'a> {
    /// config.json
    pub config: &'a Value,
    pub payload: &'a Value,
    /// the entry's sessionId, "" for none
    pub session_id: &'a str,
    /// the entry's title, "" for none
    pub title: &'a str,
    /// data/ask/<rid>.req.json as Read-ChatqJson read it; None for none, or
    /// an rid [ask_rid_ok] refuses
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

/// [Invoke-ChatqAskReply](src/ask.ps1), its checks in its order. `alive` is
/// Test-ChatqAskHookAlive of the request; `pending` is Get-ChatqPendingAsk of
/// the chat's own transcript, read afresh. On [AskSaid::Send] the caller
/// saves [ask_answer_file], records ChatqAskSent, then logs.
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
    if !ieq(&session, a.session_id) {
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
    if ieq(&state, "pc") {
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
    let name = if a.title.is_empty() {
        "the chat"
    } else {
        a.title
    };
    AskSaid::Send {
        say: format!(
            "sent your answer to {name} - it goes on, unless it was answered at the PC first"
        ),
        log: format!("ask {rid} - answer sent to the hook (alert)"),
        tool_use_id: p.tool_use_id,
        answers,
        rid,
    }
}

/// [ConvertTo-ChatqLiveJob](src/phone.ps1) of an alert: what a push about a
/// chat you run yourself is about, in a job's shape.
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

    #[test]
    fn acts_route_case_blind() {
        assert_eq!(route("SKIP"), Route::Native(Act::Skip));
        assert_eq!(route("Prompt"), Route::HandOver);
        assert_eq!(route("moved-on"), Route::HandOver);
        assert_eq!(route("compose"), Route::Unknown);
        assert_eq!(route(""), Route::Unknown);
    }
}
