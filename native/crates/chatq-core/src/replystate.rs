//! data/replies.json, read and written: its fixed key set and every prune
//! rule (SPEC 1.3). Vector: native/vectors/reply-state.json.
//!
//! The file is read into the state, the board's fields among them, each field
//! cast to its type, and written pruned at the save's now. There is no
//! PowerShell to hand a file to, so only a file that does not parse, or is a
//! list, is refused. A value the two PowerShells read their own ways is read
//! for what it plainly is - text that looks like a time where text goes is
//! that text - and one that says nothing certain is as good as absent.

use crate::config::read_config;
use crate::fsx;
use crate::json::{self, eq_true, get, truthy};
use crate::live::transcript::slug_in;
use crate::paths::{Paths, folder_key, join};
use crate::secret;
use crate::time::{Flavour, Instant, Zone, parse_stamp_in, stamp_utc};
use crate::utf8;
use chrono::{NaiveDate, TimeDelta, Timelike};
use serde_json::{Map, Number, Value, json};
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

/// Why [use_state] did not save: the lock, a read or the save failed, or
/// [Error::PsOnly] for a list or a reply.hours that only PowerShell reads.
#[derive(Debug)]
pub enum Error {
    /// replies.lock was held for 3 s.
    Locked,
    /// The read's error at a file that does not parse after 3 tries, or parses
    /// to nothing ($null, false, 0, "", []).
    Unreadable(String),
    /// A cast that throws there (`Cannot convert ...`), such as `[int]` of a
    /// use count that is no number; or a prune time out of .NET's calendar.
    Invalid(String),
    /// What the PowerShells read in ways not pinned here. Nothing was written:
    /// the caller leaves this change to PowerShell.
    PsOnly(String),
    /// The data folder could not be made, or the save failed.
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Locked => f.write_str("data/replies.lock is held by another process"),
            Error::Unreadable(why) => write!(f, "data/replies.json could not be read: {why}"),
            Error::Invalid(why) => write!(
                f,
                "data/replies.json holds what PowerShell cannot convert: {why}"
            ),
            Error::PsOnly(why) => write!(
                f,
                "data/replies.json holds what only PowerShell reads as it does: {why}"
            ),
            Error::Io(e) => write!(f, "data/replies.json: {e}"),
        }
    }
}

impl std::error::Error for Error {}

fn ps_only(why: impl Into<String>) -> Error {
    Error::PsOnly(why.into())
}

fn invalid(why: impl Into<String>) -> Error {
    Error::Invalid(why.into())
}

/// The state as read: the fields a change of chatqd's may set are public, the
/// rest is carried from the read to the save. Times are UTC instants, held in
/// the file as UTC strings.
#[derive(Clone, Debug, Default)]
pub struct ReplyState {
    /// `openUntil`: when the reply window closes
    pub open_until: Option<Instant>,
    /// `since`: where polling starts when there is no `lastId`
    pub since: Option<i64>,
    /// `lastId`: the last message polled
    pub last_id: Option<String>,
    /// `lastPolledAt`
    pub last_polled_at: Option<Instant>,
    /// `lastReplyAt`
    pub last_reply_at: Option<Instant>,
    /// `standing`: listening all the time (a board field)
    pub standing: bool,
    /// `composeRefusedAt` (a board field)
    pub compose_refused_at: Option<Instant>,
    /// `hotUntil` (a board field)
    pub hot_until: Option<Instant>,
    alerts: Vec<(String, AlertEntry)>,
    seen: Vec<(String, Option<Instant>)>,
    refused: Vec<(String, Option<Instant>)>,
    candidates: Vec<Candidate>,
    picks: Vec<(String, Pick)>,
    compose: Vec<Compose>,
    down: Option<Down>,
    down_sent: Vec<(String, DownSent)>,
}

/// One of `alerts`, as the read casts it, and as the alert sender builds one
/// for [ReplyState::add_alert].
#[derive(Clone, Debug, Default)]
pub struct AlertEntry {
    pub at: Option<Instant>,
    pub expires: Option<Instant>,
    pub event: String,
    pub job_id: Option<String>,
    pub seq: Option<i32>,
    pub session_id: Option<String>,
    pub provider: Option<String>,
    pub title: Option<String>,
    pub uses: i32,
    pub path: Option<String>,
    pub cwd: Option<String>,
    /// there, as `$null` or text, only when the file had it
    pub home: Option<Option<String>>,
    pub live: bool,
    pub usage: Option<String>,
    pub permit: Option<Permit>,
    pub mark: Option<String>,
    pub seen: Option<Instant>,
    pub len: Option<i64>,
}

/// An alert's `permit`, as read.
#[derive(Clone, Debug, Default)]
pub struct Permit {
    pub run: Option<String>,
    pub rid: Option<String>,
    pub digest: Option<String>,
    pub until: Option<Instant>,
    pub state: Option<String>,
    pub tool: Option<String>,
    pub tool_use_id: Option<String>,
    pub asked: Option<Instant>,
    pub answered_at: Option<Instant>,
}

/// One of `pairCandidates`; `d`, the phone's key protected, is carried as
/// read.
#[derive(Clone)]
pub struct Candidate {
    pub id: String,
    pub pid: String,
    pub d: Value,
    pub label: String,
    pub code: String,
    pub at: Option<Instant>,
    pub expires: Option<Instant>,
}

/// `d` left out.
impl fmt::Debug for Candidate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Candidate")
            .field("id", &self.id)
            .field("pid", &self.pid)
            .field("label", &self.label)
            .field("code", &self.code)
            .finish_non_exhaustive()
    }
}

/// What [ReplyState::add_candidate] made of an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Added {
    /// it waits now to be confirmed
    Added,
    /// that code and key wait already
    Again,
    /// five wait already, and they stay
    Full,
}

/// The most answers to one pairing that wait to be confirmed.
const MAX_CANDIDATES: usize = 5;

/// One of `picks`, as the read casts it: each optional field there only when
/// the file had it.
#[derive(Clone, Debug, Default)]
pub struct Pick {
    pub kind: String,
    pub session_id: Option<String>,
    pub provider: Option<String>,
    pub path: Option<String>,
    pub cwd: Option<String>,
    pub home: Option<Option<String>>,
    pub title: Option<String>,
    pub job_id: Option<String>,
    pub seq: Option<i32>,
    pub mark: Option<String>,
    pub len: Option<i64>,
    pub at: Option<Instant>,
    pub expires: Option<Instant>,
}

#[derive(Clone, Debug)]
struct Compose {
    at: Option<Instant>,
    act: String,
}

#[derive(Clone, Debug)]
struct Down {
    day: String,
    full: i32,
    other: i32,
}

/// One of `downSent`: the whole answer already sent for an alert.
#[derive(Clone, Debug)]
pub struct DownSent {
    pub at: Option<Instant>,
    pub attached: bool,
}

/// What a pairing changes in the state (the changes that starting a pairing,
/// taking a phone's answer, confirming a candidate, stopping and removing the
/// phone make under the reply state's lock). Vector:
/// native/vectors/pair-state.json.
impl ReplyState {
    /// Polling starts over a minute back.
    fn poll_from(&mut self, now: Instant) {
        self.last_id = None;
        self.since = Some(now.timestamp() - 60);
    }

    /// The cursor reset when replies come back on: what was sent while they
    /// were off is not read.
    pub fn reset_cursor(&mut self, now: Instant) {
        self.poll_from(now);
    }

    /// A pairing begins: every alert, refusal and waiting answer is dead,
    /// and the window is the pairing's.
    pub fn reset_for_pairing(&mut self, open_until: Instant, now: Instant) {
        self.alerts.clear();
        self.refused.clear();
        self.candidates.clear();
        self.poll_from(now);
        self.open_until = Some(open_until);
    }

    /// The answers to the pairing `pid`, oldest first, expired ones too.
    pub fn candidates_of(&self, pid: &str) -> Vec<&Candidate> {
        self.candidates.iter().filter(|c| c.pid == pid).collect()
    }

    /// An answer whose key is `d_text` (`new.d` is that protected): kept,
    /// unless it waits already or five do. Keeping it drops the answers to
    /// any other pairing.
    pub fn add_candidate(&mut self, new: Candidate, d_text: &str) -> Added {
        let mine = self.candidates_of(&new.pid);
        let again = mine.iter().any(|c| {
            json::ieq(&c.code, &new.code)
                && secret::unprotect(Some(&c.d)).is_some_and(|d| d.as_str() == d_text)
        });
        if again {
            return Added::Again;
        }
        if mine.len() >= MAX_CANDIDATES {
            return Added::Full;
        }
        self.candidates.retain(|c| c.pid == new.pid);
        self.candidates.push(new);
        Added::Added
    }

    /// Every waiting answer dropped.
    pub fn clear_candidates(&mut self) {
        self.candidates.clear();
    }

    /// A phone was paired: what was sealed for the old key is dead. The
    /// window stays as it is.
    pub fn reset_after_pairing(&mut self, now: Instant) {
        self.candidates.clear();
        self.alerts.clear();
        self.refused.clear();
        self.poll_from(now);
    }

    /// The cursor reset as the window shuts: the alerts forgotten and
    /// listening all the time ended.
    pub fn close_cursor(&mut self, now: Instant) {
        self.poll_from(now);
        self.open_until = None;
        self.alerts.clear();
        self.standing = false;
    }

    /// Listening all the time starts, from a minute back where polling was not
    /// going on.
    pub fn start_standing(&mut self, now: Instant) {
        if !self.standing && !after(self.open_until, now) {
            self.poll_from(now);
        }
        self.standing = true;
    }

    /// The file's JSON read into the state, the replies' fields and then the
    /// board's, in order, so the first cast to throw is the one reported. A
    /// stamp with no zone is read as `fl`'s PowerShell reads it, in `zone`.
    /// JSON that is falsy is [Error::Unreadable]; any other that is no object
    /// is a fresh state, but a list, which is [Error::PsOnly]: it is not saved
    /// over, and the overlay still has its step for it.
    pub fn from_json(j: &Value, fl: Flavour, zone: Zone) -> Result<ReplyState, Error> {
        let r = Rd { fl, zone };
        let mut s = ReplyState::default();
        if !truthy(Some(j)) {
            return Err(Error::Unreadable(String::new()));
        }
        let j = match j {
            Value::Object(_) => Some(j),
            Value::Array(_) => return Err(ps_only("it is a list")),
            _ => return Ok(s),
        };
        let f = |name| get(j, name);
        s.open_until = r.date(f("openUntil"));
        s.last_polled_at = r.date(f("lastPolledAt"));
        s.last_reply_at = r.date(f("lastReplyAt"));
        // `if ($j.since -as [int64]) { $s.since = [int64]$j.since }`
        s.since = r.as_i64(f("since")).filter(|n| *n != 0);
        s.last_id = r.opt_string(f("lastId"));
        if let Some(m) = r.map(f("alerts")) {
            for (k, v) in m {
                if let Some(a) = r.entry(v) {
                    s.alerts.push((k.clone(), r.alert(a)));
                }
            }
        }
        for (name, out) in [("seen", &mut s.seen), ("refused", &mut s.refused)] {
            if let Some(m) = r.map(f(name)) {
                for (k, v) in m {
                    out.push((k.clone(), r.date(Some(v))));
                }
            }
        }
        if let Some(cs) = f("pairCandidates").filter(|v| truthy(Some(v))) {
            for c in items(cs) {
                // `if (-not ($c -and $c.id -and $c.pid -and $c.d)) { continue }`
                let Some(c) = r.entry(c) else {
                    continue;
                };
                let g = |name| get(Some(c), name);
                if !(truthy(g("id")) && truthy(g("pid")) && truthy(g("d"))) {
                    continue;
                }
                s.candidates.push(Candidate {
                    id: r.string(g("id")),
                    pid: r.string(g("pid")),
                    d: g("d").cloned().unwrap_or(Value::Null),
                    label: r.string(g("label")),
                    code: r.string(g("code")),
                    at: r.date(g("at")),
                    expires: r.date(g("expires")),
                });
            }
        }
        // the board's fields
        s.standing = r.is_true(f("standing"));
        s.compose_refused_at = r.date(f("composeRefusedAt"));
        s.hot_until = r.date(f("hotUntil"));
        // a list's or a text's own properties (Count, Length ...) never pass
        // the name test, so anything but an object holds no pick
        if let Some(Value::Object(m)) = f("picks") {
            for (k, v) in m {
                if !truthy(Some(v)) || !code_name(k, 6) {
                    continue;
                }
                if let Some(v) = r.entry(v) {
                    s.picks.push((k.clone(), r.pick(v)));
                }
            }
        }
        if let Some(cs) = f("compose").filter(|v| truthy(Some(v))) {
            for c in items(cs) {
                // `if ($c -and $c.at)`
                let Some(c) = r.entry(c) else {
                    continue;
                };
                if truthy(get(Some(c), "at")) {
                    s.compose.push(Compose {
                        at: r.date(get(Some(c), "at")),
                        act: r.string(get(Some(c), "act")),
                    });
                }
            }
        }
        // `if ($J.down -and $J.down.day)`
        if let d @ Some(Value::Object(_)) = f("down")
            && truthy(get(d, "day"))
        {
            s.down = Some(Down {
                day: r.string(get(d, "day")),
                full: r.int(get(d, "full")),
                other: r.int(get(d, "other")),
            });
        }
        if let Some(m) = r.map(f("downSent")) {
            for (k, v) in m {
                if let Some(v) = r.entry(v) {
                    let v = Some(v);
                    s.down_sent.push((
                        k.clone(),
                        DownSent {
                            at: r.date(get(v, "at")),
                            attached: truthy(get(v, "attached")),
                        },
                    ));
                }
            }
        }
        Ok(s)
    }

    /// The answers to the pairing `pid` still waiting at `now`, oldest first
    /// and the last five, as the phone-setup window shows them: this pairing's
    /// (`pid` compared case-sensitively), the code as `123 456` when it is six
    /// digits once its white space is gone, `a phone` for no label. A
    /// read-only view of `candidates`, which `d` (the phone's key, protected)
    /// never leaves. Whether the pairing itself has run out is config.json's
    /// `expires`, the caller's check, made first; an answer's own `expires` is
    /// the same moment, kept as the save's prune keeps it.
    pub fn pair_candidates(&self, pid: &str, now: Instant) -> Vec<PairCandidate> {
        let mine: Vec<&Candidate> = self
            .candidates
            .iter()
            .filter(|c| c.pid == pid && after(c.expires, now))
            .collect();
        mine[mine.len().saturating_sub(5)..]
            .iter()
            .map(|c| shown(c))
            .collect()
    }

    /// Every answer to the pairing `pid`, run out or not and however many,
    /// which the window's read and the status line count.
    pub fn waiting_candidates(&self, pid: &str) -> Vec<PairCandidate> {
        self.candidates_of(pid).into_iter().map(shown).collect()
    }
}

/// The phone-setup window's row of an answer.
fn shown(c: &Candidate) -> PairCandidate {
    let code: String = c.code.chars().filter(|ch| !ch.is_whitespace()).collect();
    let code = if code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()) {
        format!("{} {}", &code[..3], &code[3..])
    } else {
        code
    };
    PairCandidate {
        id: c.id.clone(),
        label: if c.label.is_empty() {
            "a phone".to_string()
        } else {
            c.label.clone()
        },
        code,
        at: c.at,
    }
}

/// One answer to a waiting pairing, for [ReplyState::pair_candidates]: no
/// secret in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairCandidate {
    pub id: String,
    pub label: String,
    /// as the phone shows it, `123 456`
    pub code: String,
    pub at: Option<Instant>,
}

/// How the file is read: which PowerShell, and its zone.
#[derive(Clone, Copy)]
struct Rd {
    fl: Flavour,
    zone: Zone,
}

impl Rd {
    fn alert(self, a: &Value) -> AlertEntry {
        let f = |name| get(Some(a), name);
        let mut e = AlertEntry {
            at: self.date(f("at")),
            expires: self.date(f("expires")),
            event: self.string(f("event")),
            job_id: self.opt_string(f("jobId")),
            seq: self.opt_int(f("seq")),
            session_id: self.opt_string(f("sessionId")),
            provider: self.opt_string(f("provider")),
            title: self.opt_string(f("title")),
            uses: self.int(f("uses")),
            path: self.opt_string(f("path")),
            cwd: self.opt_string(f("cwd")),
            ..AlertEntry::default()
        };
        if let Some(h) = f("home") {
            e.home = Some(self.opt_string(Some(h)));
        }
        e.live = self.is_true(f("live"));
        e.usage = self.opt_string(f("usage"));
        if truthy(f("permit")) {
            // a field of what is no object reads as nothing, so that is a
            // permit of nulls
            let p = |name| get(f("permit"), name);
            e.permit = Some(Permit {
                run: self.permit_string(p("run")),
                rid: self.permit_string(p("rid")),
                digest: self.permit_string(p("digest")),
                until: self.date(p("until")),
                state: self.permit_string(p("state")),
                tool: self.permit_string(p("tool")),
                tool_use_id: self.permit_string(p("toolUseId")),
                asked: self.date(p("asked")),
                answered_at: self.date(p("answeredAt")),
            });
        }
        e.mark = self.opt_string(f("mark"));
        if truthy(f("seen")) {
            e.seen = self.date(f("seen"));
        }
        if f("len").is_some() {
            e.len = self.as_i64(f("len"));
        }
        e
    }

    fn pick(self, v: &Value) -> Pick {
        let f = |name| get(Some(v), name);
        let mut e = Pick {
            kind: self.string(f("kind")),
            at: self.date(f("at")),
            expires: self.date(f("expires")),
            ..Pick::default()
        };
        e.session_id = self.opt_string(f("sessionId"));
        e.provider = self.opt_string(f("provider"));
        e.path = self.opt_string(f("path"));
        e.cwd = self.opt_string(f("cwd"));
        e.title = self.opt_string(f("title"));
        e.job_id = self.opt_string(f("jobId"));
        e.mark = self.opt_string(f("mark"));
        e.seq = self.opt_int(f("seq"));
        if f("len").is_some() {
            e.len = self.as_i64(f("len"));
        }
        if let Some(h) = f("home") {
            e.home = Some(self.opt_string(Some(h)));
        }
        e
    }

    /// `& $iso $v`: a date, as UTC. What is no time here, or one within a day
    /// of the calendar's end, is none.
    fn date(self, v: Option<&Value>) -> Option<Instant> {
        match v {
            Some(Value::String(s)) => parse_stamp_in(s, self.fl, self.zone)
                // where ToLocalTime could clamp it, a day from either end
                .filter(|t| *t >= ymd(1, 1, 2) && *t < ymd(9999, 12, 31)),
            _ => None,
        }
    }

    /// `[string]$v`, a text that looks like a time kept as it is written. A
    /// list or an object holds no text.
    fn string(self, v: Option<&Value>) -> String {
        match v {
            Some(Value::Bool(b)) => if *b { "True" } else { "False" }.into(),
            Some(Value::Number(n)) => n.to_string(),
            Some(Value::String(s)) => s.clone(),
            _ => String::new(),
        }
    }

    /// `if ($v) { [string]$v } else { $null }`
    fn opt_string(self, v: Option<&Value>) -> Option<String> {
        truthy(v).then(|| self.string(v))
    }

    /// A permit's string field:
    /// `if ($null -ne $v -and '' -ne $v) { [string]$v } else { $null }`
    fn permit_string(self, v: Option<&Value>) -> Option<String> {
        match v {
            None | Some(Value::Null) | Some(Value::Array(_)) => None,
            Some(Value::String(s)) if s.is_empty() => None,
            _ => Some(self.string(v)),
        }
    }

    /// `$v -eq $true`, as [crate::json::eq_true]; a list is not
    fn is_true(self, v: Option<&Value>) -> bool {
        !matches!(v, Some(Value::Array(_))) && eq_true(v)
    }

    /// `[int]($v -as [int])`: a count, 0 where the cast fails as where it is
    /// not there. Before 1.3.8 an `[int]` that threw, and with it every
    /// reply, the pairing and the board, until the file was mended by hand.
    fn int(self, v: Option<&Value>) -> i32 {
        self.as_int(v).unwrap_or(0)
    }

    /// `if ($v) { $v -as [int] } else { $null }`
    fn opt_int(self, v: Option<&Value>) -> Option<i32> {
        if truthy(v) { self.as_int(v) } else { None }
    }

    /// `$v -as [int]`: [Rd::as_i64], then None past Int32. A list never
    /// converts: `@(5) -as [int]` is `$null` under both PowerShells.
    fn as_int(self, v: Option<&Value>) -> Option<i32> {
        self.as_i64(v).and_then(|n| i32::try_from(n).ok())
    }

    /// `$v -as [int64]`: None where the cast fails (`$null` casts to 0)
    fn as_i64(self, v: Option<&Value>) -> Option<i64> {
        let n = match v {
            None | Some(Value::Null) => Some(0),
            Some(Value::Bool(b)) => Some(i128::from(*b)),
            Some(Value::Number(n)) => rounded(n),
            Some(Value::String(s)) => text_int(s),
            Some(Value::Object(_) | Value::Array(_)) => None,
        };
        n.and_then(|n| i64::try_from(n).ok())
    }

    /// What holds names: an object's own. Anything else holds none.
    fn map(self, v: Option<&Value>) -> Option<&Map<String, Value>> {
        v.and_then(Value::as_object)
    }

    /// One value in a map or a list, before its fields are read: an object,
    /// or None to pass over. A text or a number has none of the fields, so
    /// what it makes is pruned at the save.
    fn entry(self, v: &Value) -> Option<&Value> {
        v.is_object().then_some(v)
    }
}

/// `@($v)`: a list's elements, or the value alone.
fn items(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        _ => vec![v],
    }
}

/// A compose message as [ReplyState::receive_compose] takes it.
pub struct ComposeMsg<'a> {
    /// ntfy's id of the message
    pub id: &'a str,
    pub nonce: &'a str,
    pub act: &'a str,
    /// `h`, the board's handle
    pub handle: &'a str,
    /// `id`, the first 8 of the session id the page means
    pub short_id: &'a str,
    /// `n`, the job's number, only where the message has a plain integer
    pub n: Option<i64>,
    /// `ts`, when the phone sealed it, in milliseconds
    pub sent: Option<f64>,
    /// reply.compose
    pub on: bool,
    /// a relay keeps what goes down, so none of the day's is taken here
    pub kept: bool,
    pub down_per_day: i32,
    /// whose date the day's down messages are counted by
    pub zone: Zone,
    /// `stage: error` of a message whose payload did not open
    pub unread: Option<&'a str>,
}

/// What [ReplyState::receive_compose] came to.
#[derive(Clone, Debug, Default)]
pub struct ComposeGot {
    /// why the message is refused: `compose <id> refused - <act> - <fail>`
    pub fail: Option<String>,
    /// what the phone is told of a refusal, unless one was told this minute
    pub say: Option<String>,
    /// one of the day's down messages was there for the answer
    pub budget: bool,
}

/// What an act names beside a handle of its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickCheck {
    None,
    /// `id`: the first 8 of the handle's session id
    Id8,
    /// `n`: the handle's job number
    Seq,
}

/// A row of the board's acts, with its class's limit and whether it is one of
/// the quiet ones.
#[derive(Debug)]
pub struct ComposeRow {
    pub act: &'static str,
    /// how old a message may be, in seconds
    pub age: f64,
    /// what the hour's acts are counted by
    pub class: &'static str,
    pub per_hour: usize,
    /// the kind of handle it names
    pub kind: Option<&'static str>,
    pub check: PickCheck,
    /// only the page that asked waits for it: no push, taken or refused
    pub quiet: bool,
}

/// `new` has a limit of its own beside its class's.
const NEW_PER_HOUR: usize = 5;

#[rustfmt::skip]
const COMPOSE_ACTS: [ComposeRow; 20] = {
    use PickCheck::{Id8, Seq};
    const fn row(act: &'static str, age: f64, class: &'static str, per_hour: usize,
                 kind: Option<&'static str>, check: PickCheck, quiet: bool) -> ComposeRow {
        ComposeRow { act, age, class, per_hour, kind, check, quiet }
    }
    const CHAT: Option<&str> = Some("chat");
    const JOB: Option<&str> = Some("job");
    const NO: PickCheck = PickCheck::None;
    [
        row("board",    600.0,  "board",   120, None,           NO,  true),
        row("list",     600.0,  "look",    30,  None,           NO,  true),
        row("status",   600.0,  "look",    30,  None,           NO,  true),
        row("push",     600.0,  "push",    20,  None,           NO,  true),
        row("read",     600.0,  "read",    20,  CHAT,           NO,  true),
        row("earlier",  600.0,  "earlier", 60,  CHAT,           NO,  true),
        row("send",     3600.0, "change",  20,  CHAT,           Id8, false),
        row("continue", 3600.0, "change",  20,  CHAT,           NO,  false),
        row("new",      3600.0, "change",  20,  Some("folder"), NO,  false),
        row("now",      3600.0, "change",  20,  JOB,            Seq, false),
        row("skip",     3600.0, "change",  20,  JOB,            Seq, false),
        row("stop",     3600.0, "change",  20,  JOB,            Seq, false),
        row("retry",    3600.0, "change",  20,  JOB,            Seq, false),
        row("allow",    3600.0, "change",  20,  JOB,            Seq, false),
        row("answer",   3600.0, "change",  20,  CHAT,           Id8, false),
        row("open",     600.0,  "mark",    30,  CHAT,           Id8, true),
        row("seen",     600.0,  "mark",    30,  CHAT,           Id8, true),
        row("unseen",   600.0,  "mark",    30,  CHAT,           Id8, true),
        row("archive",  600.0,  "remove",  10,  CHAT,           Id8, false),
        row("delete",   600.0,  "remove",  10,  CHAT,           Id8, false),
    ]
};

/// The row of `act`, whatever its case, as the hashtable finds it.
pub fn compose_row(act: &str) -> Option<&'static ComposeRow> {
    COMPOSE_ACTS.iter().find(|r| json::ieq(r.act, act))
}

/// A name `-cmatch '^[a-z2-7]{len}$'` passes: .NET's `$` lets one newline
/// follow.
fn code_name(k: &str, len: usize) -> bool {
    let k = k.strip_suffix('\n').unwrap_or(k);
    k.len() == len && k.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'))
}

/// Whether `h` is an alert's id, which `earlier` takes for a handle: the alert
/// page pages back by its own. A board's handle is 6 letters.
pub fn is_alert_id(h: &str) -> bool {
    code_name(h, 10)
}

fn ymd(y: i32, m: u32, d: u32) -> Instant {
    NaiveDate::from_ymd_opt(y, m, d)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .expect("a real day")
        .and_utc()
}

/// White space as .NET's integer parse allows around a number.
pub(crate) fn num_trim(s: &str) -> &str {
    s.trim_matches(|c| matches!(c, '\t'..='\r' | ' '))
}

/// Text as `[int]` and `-as [int64]` read a number from it: "" is 0, a plain
/// integer its value, anything else ("1e3", "0x10", "1kb", " ") none.
fn text_int(s: &str) -> Option<i128> {
    if s.is_empty() {
        return Some(0);
    }
    let t = num_trim(s);
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n = body.bytes().fold(0i128, |a, b| {
        a.saturating_mul(10).saturating_add(i128::from(b - b'0'))
    });
    Some(if t.starts_with('-') { -n } else { n })
}

/// A JSON number as .NET's casts round one: to even.
fn rounded(n: &Number) -> Option<i128> {
    if let Some(i) = n.as_i64() {
        return Some(i.into());
    }
    if let Some(u) = n.as_u64() {
        return Some(u.into());
    }
    let f = n.as_f64()?;
    f.is_finite().then(|| f.round_ties_even() as i128)
}

/// An entry [ReplyState::close_permit_run] set from `open`: what the permit
/// run's close logs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermitMoved {
    pub rid: String,
    pub tool: String,
    /// `timeout` when the entry's window had run out, else `gone`
    pub state: String,
}

/// What [ReplyState::close_permit_run] found: the entries it moved, and the
/// tool_use ids of the run's entries that stand refused or timed out, which
/// the run's denials are read by. Each list is in the order of the file's
/// alerts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PermitClosed {
    pub moved: Vec<PermitMoved>,
    pub refused: Vec<String>,
    pub no_answer: Vec<String>,
}

impl ReplyState {
    /// The close of a permit run, made under the reply state's lock: every
    /// entry of run `run_id` (compared case-sensitively) still `open` takes
    /// its request's word in `answered` (rid and `allowed` or `refused`, what
    /// the bridge settled), else becomes `timeout` when its `until` is before
    /// `now`, else `gone`; then the run's `refused` entries with a tool_use
    /// id, and its `timeout` ones (those just moved among them), are listed.
    /// Calling it again moves nothing and lists the same.
    pub fn close_permit_run(
        &mut self,
        run_id: &str,
        answered: &[(String, String)],
        now: Instant,
    ) -> PermitClosed {
        let mut out = PermitClosed::default();
        for (_, a) in &mut self.alerts {
            let Some(pe) = a.permit.as_mut() else {
                continue;
            };
            if pe.run.as_deref().unwrap_or("") != run_id {
                continue;
            }
            if pe.state.as_deref().is_some_and(|s| json::ieq(s, "open")) {
                let rid = pe.rid.clone().unwrap_or_default();
                let state = match answered.iter().find(|(r, _)| json::ieq(r, &rid)) {
                    Some((_, a)) => {
                        pe.answered_at = Some(now);
                        a.clone()
                    }
                    None if pe.until.is_some_and(|u| u < now) => "timeout".to_string(),
                    None => "gone".to_string(),
                };
                pe.state = Some(state.clone());
                out.moved.push(PermitMoved {
                    rid,
                    tool: pe.tool.clone().unwrap_or_default(),
                    state,
                });
            }
            let Some(id) = pe.tool_use_id.clone() else {
                continue;
            };
            match pe.state.as_deref() {
                Some(s) if json::ieq(s, "refused") => out.refused.push(id),
                Some(s) if json::ieq(s, "timeout") => out.no_answer.push(id),
                _ => {}
            }
        }
        out
    }

    /// A permit entry set, under the reply state's lock: the entry of request
    /// `rid` (compared case-sensitively) moves on to `state` when it is still
    /// `open`, answered `now` for the bridge's `allowed` or `refused`. True
    /// when it was.
    pub fn set_permit(&mut self, rid: &str, state: &str, now: Instant) -> bool {
        let mut hit = false;
        for (_, a) in &mut self.alerts {
            let Some(pe) = a.permit.as_mut() else {
                continue;
            };
            if pe.rid.as_deref().unwrap_or("") != rid
                || !pe.state.as_deref().is_some_and(|s| json::ieq(s, "open"))
            {
                continue;
            }
            pe.state = Some(state.to_string());
            if json::ieq(state, "allowed") || json::ieq(state, "refused") {
                pe.answered_at = Some(now);
            }
            hit = true;
        }
        hit
    }

    /// The permit leftovers' change, under the reply state's lock: every entry
    /// still `open` whose run is none of `runs`, the running jobs' (compared
    /// as `-contains` does, case-blind), is `gone`. A chat's own prompt
    /// ([crate::permitlive::LIVE]) has no job to be running: its hook ends it.
    pub fn close_permits_but(&mut self, runs: &[String]) {
        for (_, a) in &mut self.alerts {
            let Some(pe) = a.permit.as_mut() else {
                continue;
            };
            let run = pe.run.as_deref().unwrap_or("");
            if pe.state.as_deref().is_some_and(|s| json::ieq(s, "open"))
                && !json::ieq(run, crate::permitlive::LIVE)
                && !runs.iter().any(|r| json::ieq(r, run))
            {
                pe.state = Some("gone".into());
            }
        }
    }

    /// What is written for this state at `now`, `hours` being reply.hours: its
    /// 16 keys in its order, pruned - alerts past their expiry and all but the
    /// newest 200; spent nonces once older than twice the timestamp window and
    /// every alert still out, less 10 minutes; refusals past the hour; pairing
    /// answers past their expiry - and the board, pruned too.
    pub fn to_json(&self, hours: f64, now: Instant) -> Result<Value, Error> {
        // Get-Date's resolution
        let now = now - TimeDelta::nanoseconds(i64::from(now.nanosecond() % 100));
        let mut live: Vec<_> = self
            .alerts
            .iter()
            .filter(|(_, a)| after(a.expires, now))
            .collect();
        // Sort-Object { [string]$_.Value.at }: the UTC strings sort in time
        // order, a missing one ("") first
        live.sort_by_key(|(_, a)| a.at);
        let live = &live[live.len().saturating_sub(200)..];
        let mut cut = nonce_cut(now, hours)?;
        for at in live.iter().filter_map(|(_, a)| a.at) {
            cut = cut.min(at - TimeDelta::minutes(10));
        }
        let hour_ago = now - TimeDelta::hours(1);
        let mut picks: Vec<_> = self
            .picks
            .iter()
            .filter(|(_, p)| after(p.expires, now))
            .collect();
        picks.sort_by_key(|(_, p)| p.at);
        let picks = &picks[picks.len().saturating_sub(300)..];
        let kept = |m: &[(String, Option<Instant>)], than: Instant| -> Value {
            m.iter()
                .filter(|(_, t)| after(*t, than))
                .map(|(k, t)| (k.clone(), stamp(*t)))
                .collect::<Map<_, _>>()
                .into()
        };
        let mut o = Map::new();
        put(&mut o, "openUntil", stamp(self.open_until));
        put(&mut o, "since", self.since);
        put(&mut o, "lastId", self.last_id.clone());
        put(&mut o, "lastPolledAt", stamp(self.last_polled_at));
        put(&mut o, "lastReplyAt", stamp(self.last_reply_at));
        let alerts: Map<_, _> = live.iter().map(|(k, a)| (k.clone(), a.to_json())).collect();
        put(&mut o, "alerts", alerts);
        put(&mut o, "seen", kept(&self.seen, cut));
        put(&mut o, "refused", kept(&self.refused, hour_ago));
        let cands: Vec<Value> = self
            .candidates
            .iter()
            .filter(|c| after(c.expires, now))
            .map(|c| {
                json!({"id": c.id, "pid": c.pid, "d": c.d, "label": c.label, "code": c.code,
                    "at": stamp(c.at), "expires": stamp(c.expires)})
            })
            .collect();
        put(&mut o, "pairCandidates", cands);
        let picks: Map<_, _> = picks
            .iter()
            .map(|(k, p)| (k.clone(), p.to_json()))
            .collect();
        put(&mut o, "picks", picks);
        put(&mut o, "standing", self.standing);
        let compose: Vec<Value> = self
            .compose
            .iter()
            .filter(|c| after(c.at, hour_ago))
            .map(|c| json!({"at": stamp(c.at), "act": c.act}))
            .collect();
        put(&mut o, "compose", compose);
        let down = self
            .down
            .as_ref()
            .map(|d| json!({"day": d.day, "full": d.full, "other": d.other}));
        put(&mut o, "down", down);
        let sent: Map<_, _> = self
            .down_sent
            .iter()
            .filter(|(_, d)| after(d.at, now - TimeDelta::hours(12)))
            .map(|(k, d)| {
                (
                    k.clone(),
                    json!({"at": stamp(d.at), "attached": d.attached}),
                )
            })
            .collect();
        put(&mut o, "downSent", sent);
        put(&mut o, "composeRefusedAt", stamp(self.compose_refused_at));
        put(&mut o, "hotUntil", stamp(self.hot_until));
        Ok(Value::Object(o))
    }
}

/// How old a sealed act may be by the phone's clock, in seconds
/// status, ping and read 600, anything else 3600.
/// reply.hours and 10 minutes caps it ([ReplyState::receive]).
pub fn act_age(act: &str) -> f64 {
    if ["status", "ping", "read"].iter().any(|a| json::ieq(act, a)) {
        600.0
    } else {
        3600.0
    }
}

/// An id the relay gave, not ntfy.sh. Polling ntfy.sh never starts from one.
pub fn is_kept_id(id: &str) -> bool {
    let id = id.strip_suffix('\n').unwrap_or(id);
    id.strip_prefix("keep").is_some_and(|h| {
        h.len() == 28
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// One verified message as [ReplyState::receive] takes it: what the message
/// check made of it. No Debug: it holds the opened payload.
pub struct Receive<'a> {
    /// the message's ntfy (or relay) id
    pub id: &'a str,
    /// the alert it was sealed for
    pub aid: &'a str,
    /// the opened payload, or `(stage, error)` of one that did not read
    pub payload: Result<&'a Value, (&'a str, &'a str)>,
    /// `$pl.ts -as [double]` (chatq_send::answer::ts_double); not read for a
    /// payload that did not read
    pub ts: Option<f64>,
    /// reply.hours
    pub hours: f64,
    /// this PC's zone: the refusal throttle subtracts wall clocks
    pub zone: Zone,
}

/// What [ReplyState::receive] answers.
#[derive(Clone, Debug, Default)]
pub struct Received {
    /// why the message is refused: `reply <id> refused - <fail>`
    pub fail: Option<String>,
    /// what the phone is told of a refusal, unless throttled
    pub say: Option<String>,
    /// the alert, its use already counted
    pub entry: Option<AlertEntry>,
}

/// A map of times, `$m[$key] = $t` with hashtable keys' case blindness.
fn set_time(m: &mut Vec<(String, Option<Instant>)>, key: &str, t: Instant) {
    match m.iter_mut().find(|(k, _)| json::ieq(k, key)) {
        Some((_, v)) => *v = Some(t),
        None => m.push((key.to_string(), Some(t))),
    }
}

impl ReplyState {
    /// The alert `aid`, its name compared as a hashtable's keys are.
    pub fn alert(&self, aid: &str) -> Option<&AlertEntry> {
        self.alerts
            .iter()
            .find(|(k, _)| json::ieq(k, aid))
            .map(|(_, a)| a)
    }

    /// The alert that asked the permission request `rid`.
    pub fn permit_alert(&self, rid: &str) -> Option<&str> {
        self.alerts
            .iter()
            .find(|(_, a)| a.permit.as_ref().and_then(|p| p.rid.as_deref()) == Some(rid))
            .map(|(k, _)| k.as_str())
    }

    /// The `needs input` alerts of the chat `sid`, one you run yourself, that
    /// went since `at`.
    pub fn asked_alerts(&self, sid: &str, at: Instant) -> Vec<String> {
        self.alerts
            .iter()
            .filter(|(_, a)| {
                a.live
                    && json::ieq(&a.event, "needs input")
                    && a.session_id.as_deref().is_some_and(|s| json::ieq(s, sid))
                    && a.at.is_some_and(|t| t >= at)
            })
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// [ReplyState::alert], to change.
    pub fn alert_mut(&mut self, aid: &str) -> Option<&mut AlertEntry> {
        self.alerts
            .iter_mut()
            .find(|(k, _)| json::ieq(k, aid))
            .map(|(_, a)| a)
    }

    /// The block for a `push` act, which chatqd takes itself: lastId and
    /// lastPolledAt, the nonce spent, a message `sent` within 10 minutes of
    /// `now`, 20 an hour, then 2 minutes of faster polling. Err is why it is
    /// refused; `seen before` is silent.
    pub fn take_push(
        &mut self,
        id: &str,
        nonce: &str,
        sent: Option<f64>,
        now: Instant,
    ) -> Result<(), String> {
        // a push act's age in seconds, and how many an hour
        const PUSH_AGE: f64 = 600.0;
        const PUSH_PER_HOUR: usize = 20;
        self.last_id = Some(id.to_string());
        self.last_polled_at = Some(now);
        if nonce.is_empty() {
            return Err("no nonce".into());
        }
        if self.nonce_seen(nonce) {
            return Err("seen before".into());
        }
        set_time(&mut self.seen, nonce, now);
        let age = sent.map(|ts| (now.timestamp_millis() as f64 - ts) / 1000.0);
        if !age.is_some_and(|a| a.abs() <= PUSH_AGE) {
            return Err("sent too long ago".into());
        }
        let hour_ago = now - TimeDelta::hours(1);
        let used = self
            .compose
            .iter()
            .filter(|c| json::ieq(&c.act, "push") && c.at.is_some_and(|t| t > hour_ago))
            .count();
        if used >= PUSH_PER_HOUR {
            return Err("too many (push)".into());
        }
        self.compose.push(Compose {
            at: Some(now),
            act: "push".into(),
        });
        self.hot_until = Some(now + TimeDelta::minutes(2));
        Ok(())
    }

    /// The handle `h` of the board, `$st.picks[$h]` once
    /// `-cmatch '^[a-z2-7]{6}$'` passed it.
    pub fn pick(&self, h: &str) -> Option<&Pick> {
        let named = code_name(h, 6);
        self.picks
            .iter()
            .find(|(k, _)| named && json::ieq(k, h))
            .map(|(_, p)| p)
    }

    /// What the handle `h` of an `act` stands for, unexpired and of the act's
    /// kind: the board's pick, a copy, or for an `earlier` by an alert's id a
    /// chat made of the alert, none of whose uses is spent. None for an act
    /// that names no handle, and wherever the handle is refused.
    pub fn compose_pick(&self, act: &str, h: &str, now: Instant) -> Option<Pick> {
        let row = compose_row(act)?;
        let kind = row.kind?;
        if row.act == "earlier" && is_alert_id(h) {
            let a = self.alert(h)?;
            let sid = a.session_id.clone().filter(|s| !s.is_empty())?;
            a.expires.filter(|x| *x >= now)?;
            return Some(Pick {
                kind: kind.to_string(),
                session_id: Some(sid),
                provider: a.provider.clone(),
                path: a.path.clone(),
                cwd: a.cwd.clone(),
                home: Some(a.home.clone().flatten()),
                len: a.len,
                ..Pick::default()
            });
        }
        let pick = self.pick(h)?;
        let live = pick.expires.is_some_and(|x| x >= now) && json::ieq(&pick.kind, kind);
        live.then(|| pick.clone())
    }

    /// The block for any board message that is no `push` of chatqd's own:
    /// lastId and lastPolledAt, the nonce spent, then either the act counted
    /// for the hour with 2 minutes of faster polling, or why it is refused and
    /// what the phone is told, once a minute at most. One of the day's down
    /// messages is taken either way (a whole answer's for `read` and
    /// `earlier`), and an act whose day is used is accepted all the same. All
    /// of it is to be saved, a refusal too: a message seen is never acted on
    /// again.
    pub fn receive_compose(&mut self, m: &ComposeMsg, now: Instant) -> ComposeGot {
        self.last_id = Some(m.id.to_string());
        self.last_polled_at = Some(now);
        let seen = !m.nonce.is_empty() && self.nonce_seen(m.nonce);
        if !m.nonce.is_empty() && !seen {
            set_time(&mut self.seen, m.nonce, now);
        }
        let refused = if seen {
            Some(("seen before".to_string(), None))
        } else {
            self.compose_refusal(m, now)
                .map(|(fail, say)| (fail, Some(say)))
        };
        let (fail, mut say) = match refused {
            Some((fail, say)) => (Some(fail), say),
            None => (None, None),
        };
        let mut budget = false;
        if fail.is_none() || say.is_some() {
            let spend = match m.act.to_ascii_lowercase().as_str() {
                "read" | "earlier" if fail.is_none() => DownKind::Full,
                _ => DownKind::Other,
            };
            let day = m.zone.wall(now).format("%Y-%m-%d").to_string();
            budget = m.kept || self.add_down_count(spend, m.down_per_day, &day);
        }
        if fail.is_none() {
            self.compose.push(Compose {
                at: Some(now),
                act: m.act.to_string(),
            });
            self.hot_until = Some(now + TimeDelta::minutes(2));
        }
        if say.is_some() {
            let last = self.compose_refused_at;
            if last.is_some_and(|t| now - t < TimeDelta::seconds(60)) {
                say = None;
            } else {
                self.compose_refused_at = Some(now);
            }
        }
        ComposeGot { fail, say, budget }
    }

    /// Why `m`, not seen before, is refused, and what the phone is told.
    fn compose_refusal(&self, m: &ComposeMsg, now: Instant) -> Option<(String, String)> {
        let no = |fail: String, say: &str| Some((fail, say.to_string()));
        const UNREAD: &str = "a message came in that could not be read - nothing done";
        if let Some(why) = m.unread {
            return no(why.to_string(), UNREAD);
        }
        if m.nonce.is_empty() {
            return no("no nonce".into(), UNREAD);
        }
        let Some(row) = compose_row(m.act) else {
            let say = format!(
                "this PC does not know '{}' - the page is newer than chatq here",
                m.act
            );
            return Some(("unknown act".into(), say));
        };
        if !m.on && !matches!(row.act, "status" | "push") {
            return no(
                "compose off".into(),
                "the PC does not take chats from the phone - chatnotify -Compose on",
            );
        }
        // a NaN is no time
        let age = m
            .sent
            .map(|ts| (now.timestamp_millis() as f64 - ts) / 1000.0)
            .filter(|a| !a.is_nan());
        if age.is_none_or(|a| a.abs() > row.age) {
            let fail = match age {
                Some(a) => format!("sent {} s ago", a.round_ties_even() as i64),
                None => "no time in it".into(),
            };
            return no(
                fail,
                "that was sent too long ago, or the phone's clock is off - nothing done",
            );
        }
        let hour_ago = now - TimeDelta::hours(1);
        let hour = || {
            let all = self.compose.iter();
            all.filter(|c| c.at.is_some_and(|t| t > hour_ago))
        };
        // by class: chatqd's own `push` entries are on the list and never
        // count against a change
        let used = hour()
            .filter(|c| compose_row(&c.act).is_some_and(|r| r.class == row.class))
            .count();
        let news = hour().filter(|c| json::ieq(&c.act, "new")).count();
        if used >= row.per_hour || (row.act == "new" && news >= NEW_PER_HOUR) {
            return no(
                format!("too many ({})", row.class),
                "too many from the phone this hour - nothing done",
            );
        }
        let kind = row.kind?;
        let pick = self.compose_pick(m.act, m.handle, now);
        if row.act == "earlier" && is_alert_id(m.handle) {
            if pick.is_some() {
                return None;
            }
            return no(
                format!("alert {} unknown or expired", m.handle),
                "that alert expired - open the chat from the board",
            );
        }
        let named = pick.is_some_and(|pick| match row.check {
            PickCheck::None => true,
            PickCheck::Id8 => {
                let sid = pick.session_id.unwrap_or_default();
                let short: String = sid.chars().take(8).collect();
                !sid.is_empty() && m.short_id == short
            }
            PickCheck::Seq => pick
                .seq
                .is_some_and(|seq| seq != 0 && m.n == Some(i64::from(seq))),
        });
        if named {
            return None;
        }
        no(
            format!("handle {} unknown, expired or not a {kind}", m.handle),
            "that list is out of date - refresh it",
        )
    }

    /// The handle `h` as a `read` leaves it: the chat seen `at`, and its
    /// transcript's length then, kept only for the file the handle means.
    pub fn set_pick_seen(&mut self, h: &str, at: Instant, path: &str, len: Option<i64>) {
        let Some((_, p)) = self.picks.iter_mut().find(|(k, _)| json::ieq(k, h)) else {
            return;
        };
        p.at = Some(at);
        let same = p
            .path
            .as_deref()
            .is_none_or(|own| own.is_empty() || json::ieq(own, path));
        p.len = len.filter(|_| same);
    }

    /// The picks registered: a handle for each key of `items`, the one that
    /// stands for it already (unexpired) where there is one, else a fresh one
    /// from `name`; the record is written anew, `at` now and `expires` `hours`
    /// on. A Claude chat's or job's `len` is its transcript's length, set
    /// before by [pick_len]. Gives each key's handle.
    pub fn register_picks(
        &mut self,
        items: &[(String, Pick)],
        now: Instant,
        hours: f64,
        name: &mut dyn FnMut() -> String,
    ) -> Vec<(String, String)> {
        let until = now + TimeDelta::milliseconds((hours * 3_600_000.0) as i64);
        let by_key: Vec<(String, String)> = self
            .picks
            .iter()
            .filter(|(_, p)| p.expires.is_some_and(|x| x >= now))
            .filter_map(|(h, p)| Some((pick_key(p)?, h.clone())))
            .collect();
        let mut map: Vec<(String, String)> = Vec::new();
        for (key, pick) in items {
            if key.is_empty() || map.iter().any(|(k, _)| json::ieq(k, key)) {
                continue;
            }
            let had = by_key.iter().rev().find(|(k, _)| json::ieq(k, key));
            let handle = match had {
                Some((_, h)) => h.clone(),
                None => loop {
                    let h = name();
                    if !self.picks.iter().any(|(k, _)| json::ieq(k, &h)) {
                        break h;
                    }
                },
            };
            let record = Pick {
                at: Some(now),
                expires: Some(until),
                ..pick.clone()
            };
            match self.picks.iter_mut().find(|(k, _)| json::ieq(k, &handle)) {
                Some((_, p)) => *p = record,
                None => self.picks.push((handle.clone(), record)),
            }
            map.push((key.clone(), handle));
        }
        map
    }

    /// Whether the nonce was spent, `$st.seen.ContainsKey($nonce)`.
    pub fn nonce_seen(&self, nonce: &str) -> bool {
        self.seen.iter().any(|(k, _)| json::ieq(k, nonce))
    }

    /// The block for a message that checked out, under the reply state's lock:
    /// lastId and lastPolledAt, its nonce spent, a use of its alert counted,
    /// then the refusals in their order, the 10 minute throttle of one alert's
    /// refusals, and lastReplyAt for a message taken. Run it under
    /// [try_use_state], which also keeps a relay's id out of lastId; act on
    /// nothing unless that saved. A replay this process has seen never comes
    /// here (the caller keeps those).
    ///
    /// A `ts` no clock can mean (infinite, absurd, no number) is too old or
    /// no time, and refused like any other: an error here would leave the
    /// message to be met at every poll.
    pub fn receive(&mut self, m: &Receive, now: Instant) -> Received {
        let nonce = match m.payload {
            Ok(pl) => json::to_ps_string(get(Some(pl), "nonce")),
            Err(_) => String::new(),
        };
        self.last_id = Some(m.id.to_string());
        self.last_polled_at = Some(now);
        let seen = !nonce.is_empty() && self.nonce_seen(&nonce);
        if !nonce.is_empty() && !seen {
            set_time(&mut self.seen, &nonce, now);
        }
        let mut uses = 0;
        let mut entry = None;
        if let Some(e) = self.alert_mut(m.aid) {
            uses = e.uses;
            if !seen {
                e.uses = uses.saturating_add(1);
            }
            entry = Some(e.clone());
        }
        let mut fail = None;
        let mut say = None;
        let mut refuse = |f: String, s: Option<&str>| {
            fail = Some(f);
            say = s.map(str::to_string);
        };
        const UNREAD: &str = "a reply came in that could not be read - nothing done";
        if seen {
            refuse("seen before".into(), None);
        } else {
            match m.payload {
                Err((stage, error)) => refuse(format!("{stage}: {error}"), Some(UNREAD)),
                Ok(_) if nonce.is_empty() => refuse("no nonce".into(), Some(UNREAD)),
                Ok(pl) => {
                    let act = json::to_ps_string(get(Some(pl), "act"));
                    let max = (m.hours * 3600.0 + 600.0).min(act_age(&act));
                    let age = m.ts.map(|ts| (now.timestamp_millis() as f64 - ts) / 1000.0);
                    let exp = entry.as_ref().and_then(|e| e.expires);
                    match age.filter(|a| !a.is_nan()) {
                        Some(a) if a.abs() > max => {
                            // the words stop at Int32's end
                            let secs = a.abs().round_ties_even().min(f64::from(i32::MAX)) as i32;
                            let f = if a >= 0.0 {
                                format!("too old: sent {secs} s ago")
                            } else {
                                format!("too old: {secs} s ahead")
                            };
                            refuse(f, Some(TOO_OLD));
                        }
                        None => refuse("no time in it".into(), Some(TOO_OLD)),
                        Some(_) if exp.is_none_or(|x| x < now) => refuse(
                            "expired".into(),
                            Some("that alert expired - reply to a newer one"),
                        ),
                        Some(_) if uses >= 20 => refuse(
                            "used up".into(),
                            Some("that alert was answered 20 times already - reply to a newer one"),
                        ),
                        Some(_) => self.last_reply_at = Some(now),
                    }
                }
            }
        }
        // one refusal per alert every 10 minutes, only for those a replay
        // can earn
        if say.is_some() && !matches!(fail.as_deref(), Some("expired" | "used up")) {
            let last = self
                .refused
                .iter()
                .find(|(k, _)| json::ieq(k, m.aid))
                .and_then(|(_, t)| *t);
            if last.is_some_and(|t| m.zone.wall(now) - m.zone.wall(t) < TimeDelta::minutes(10)) {
                say = None;
            } else {
                set_time(&mut self.refused, m.aid, now);
            }
        }
        Received { fail, say, entry }
    }
}

/// What [ReplyState::receive] says of a time out of range.
const TOO_OLD: &str = "that reply is too old, or the phone's clock is off - nothing done";

/// Which of the day's counts a down message is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownKind {
    /// a whole answer
    Full,
    /// a list, a board or an ack
    Other,
}

/// How far past the day's cap the other down messages may go, so that whole
/// answers cannot use up every one.
const DOWN_OTHER_EXTRA: i64 = 50;

/// The writes the alert sender makes, each a `change` for [use_state].
impl ReplyState {
    /// A new alert, `$st.alerts[$aid] = $e`: a name already there (hashtable
    /// keys ignore case) is replaced. The save prunes ([ReplyState::to_json]).
    pub fn add_alert(&mut self, aid: &str, entry: AlertEntry) {
        match self.alerts.iter_mut().find(|(k, _)| json::ieq(k, aid)) {
            Some((_, a)) => *a = entry,
            None => self.alerts.push((aid.to_string(), entry)),
        }
    }

    /// The reply window opened, at `now` with `hours` of reply.hours: a window
    /// that had shut (none, or ending at or before now) starts polling a minute
    /// back, from no `lastId`; the window then ends at the later of its end and
    /// `now + hours`. An `hours` that puts the end past the calendar leaves it
    /// alone: the save fails on it anyway ([ReplyState::to_json]).
    pub fn open_window(&mut self, now: Instant, hours: f64) {
        // Get-Date's resolution
        let now = now - TimeDelta::nanoseconds(i64::from(now.nanosecond() % 100));
        if self.open_until.is_none_or(|u| u <= now) {
            self.since = Some(now.timestamp() - 60);
            self.last_id = None;
        }
        let want = TimeDelta::try_milliseconds((hours * 3_600_000.0).round() as i64)
            .and_then(|d| now.checked_add_signed(d));
        if let Some(want) = want
            && self.open_until.is_none_or(|u| u < want)
        {
            self.open_until = Some(want);
        }
    }

    /// The whole answer sent for alert `aid`, if one went.
    pub fn down_sent(&self, aid: &str) -> Option<&DownSent> {
        self.down_sent
            .iter()
            .find(|(k, _)| json::ieq(k, aid))
            .map(|(_, d)| d)
    }

    /// After a text is sent down, `$st.downSent[$Aid] = @{ at; attached }`.
    pub fn record_down_sent(&mut self, aid: &str, at: Instant, attached: bool) {
        let sent = DownSent {
            at: Some(at),
            attached,
        };
        match self.down_sent.iter_mut().find(|(k, _)| json::ieq(k, aid)) {
            Some((_, d)) => *d = sent,
            None => self.down_sent.push((aid.to_string(), sent)),
        }
    }

    /// The whole answers and the other messages `day` (local `yyyy-MM-dd`)
    /// has counted: none for another day.
    pub fn down_count(&self, day: &str) -> (i32, i32) {
        match &self.down {
            Some(d) if d.day == day => (d.full, d.other),
            _ => (0, 0),
        }
    }

    /// One down message spent on `day`: a new day resets the record, then a
    /// whole answer counts while the day has fewer than `cap`, anything else
    /// while all of them come to fewer than `cap` + 50 (whole answers are not
    /// held to that, so the total can pass it). True when this one may go.
    pub fn add_down_count(&mut self, kind: DownKind, cap: i32, day: &str) -> bool {
        if !self.down.as_ref().is_some_and(|d| d.day == day) {
            self.down = Some(Down {
                day: day.to_string(),
                full: 0,
                other: 0,
            });
        }
        let d = self.down.as_mut().expect("the day's record, made above");
        match kind {
            DownKind::Full => {
                if d.full >= cap {
                    return false;
                }
                d.full = d.full.saturating_add(1);
            }
            DownKind::Other => {
                if i64::from(d.full) + i64::from(d.other) >= i64::from(cap) + DOWN_OTHER_EXTRA {
                    return false;
                }
                d.other = d.other.saturating_add(1);
            }
        }
        true
    }
}

impl AlertEntry {
    fn to_json(&self) -> Value {
        let mut o = Map::new();
        put(&mut o, "at", stamp(self.at));
        put(&mut o, "expires", stamp(self.expires));
        put(&mut o, "event", self.event.clone());
        put(&mut o, "jobId", self.job_id.clone());
        put(&mut o, "seq", self.seq);
        put(&mut o, "sessionId", self.session_id.clone());
        put(&mut o, "provider", self.provider.clone());
        put(&mut o, "title", self.title.clone());
        put(&mut o, "uses", self.uses);
        put(&mut o, "path", self.path.clone());
        put(&mut o, "cwd", self.cwd.clone());
        if let Some(h) = &self.home {
            put(&mut o, "home", h.clone());
        }
        if self.live {
            put(&mut o, "live", true);
        }
        if let Some(u) = &self.usage {
            put(&mut o, "usage", u.clone());
        }
        if let Some(p) = &self.permit {
            // the permit entry's order
            put(
                &mut o,
                "permit",
                json!({
                    "run": p.run, "rid": p.rid, "digest": p.digest, "until": stamp(p.until),
                    "state": p.state, "tool": p.tool, "toolUseId": p.tool_use_id,
                    "asked": stamp(p.asked), "answeredAt": stamp(p.answered_at)
                }),
            );
        }
        if let Some(m) = &self.mark {
            put(&mut o, "mark", m.clone());
        }
        if let Some(s) = self.seen {
            put(&mut o, "seen", stamp(Some(s)));
        }
        if let Some(l) = self.len {
            put(&mut o, "len", l);
        }
        Value::Object(o)
    }
}

/// What a handle stands for, as a pick's key.
fn pick_key(p: &Pick) -> Option<String> {
    let text = |v: &Option<String>| v.clone().unwrap_or_default();
    if json::ieq(&p.kind, "chat") {
        Some(format!("chat|{}", text(&p.session_id)))
    } else if json::ieq(&p.kind, "job") {
        Some(format!("job|{}", text(&p.job_id)))
    } else if json::ieq(&p.kind, "folder") {
        Some(format!("folder|{}", folder_key(&text(&p.cwd))))
    } else {
        None
    }
}

/// The transcript length recorded with a chat's or a job's handle, keyed on
/// the pick's `provider` (a job's pick has none, a Codex job's too): the file
/// at its path, else where Claude Code puts it for that folder.
pub fn pick_len(p: &mut Pick, claude_home: &Path, fl: Flavour) {
    let kind = ["chat", "job"].iter().any(|k| json::ieq(&p.kind, k));
    let provider = p.provider.as_deref().unwrap_or_default();
    if !kind || !(provider.is_empty() || json::ieq(provider, "claude")) {
        return;
    }
    let text = |v: &Option<String>| v.clone().unwrap_or_default();
    let mut path = text(&p.path);
    let (sid, cwd) = (text(&p.session_id), text(&p.cwd));
    if path.is_empty() && !sid.is_empty() && !cwd.is_empty() {
        let mut home = text(&p.home.clone().flatten());
        if home.is_empty() {
            home = claude_home.to_string_lossy().into_owned();
        }
        let dir = join(&join(&home, "projects"), &slug_in(&cwd, fl));
        path = join(&dir, &format!("{sid}.jsonl"));
    }
    if let Ok(md) = fs::metadata(&path)
        && md.is_file()
    {
        p.len = i64::try_from(md.len()).ok();
    }
}

impl Pick {
    /// The record as data/replies.json keeps it.
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        put(&mut o, "kind", self.kind.clone());
        for (k, v) in [
            ("sessionId", &self.session_id),
            ("provider", &self.provider),
            ("path", &self.path),
            ("cwd", &self.cwd),
        ] {
            if let Some(v) = v {
                put(&mut o, k, v.clone());
            }
        }
        if let Some(h) = &self.home {
            put(&mut o, "home", h.clone());
        }
        for (k, v) in [("title", &self.title), ("jobId", &self.job_id)] {
            if let Some(v) = v {
                put(&mut o, k, v.clone());
            }
        }
        if let Some(s) = self.seq {
            put(&mut o, "seq", s);
        }
        if let Some(m) = &self.mark {
            put(&mut o, "mark", m.clone());
        }
        if let Some(l) = self.len {
            put(&mut o, "len", l);
        }
        put(&mut o, "at", stamp(self.at));
        put(&mut o, "expires", stamp(self.expires));
        Value::Object(o)
    }
}

fn put(o: &mut Map<String, Value>, k: &str, v: impl Into<Value>) {
    o.insert(k.to_string(), v.into());
}

/// A time as the state holds it: `.ToUniversalTime().ToString('o')`.
fn stamp(t: Option<Instant>) -> Value {
    t.map_or(Value::Null, |t| stamp_utc(t).into())
}

/// `$x -and $x.ToUniversalTime() -gt $than`
fn after(t: Option<Instant>, than: Instant) -> bool {
    t.is_some_and(|t| t > than)
}

/// `$now.AddSeconds(-2 * ($Hours * 3600 + 600))`. .NET Framework rounds the
/// seconds to the millisecond, .NET 7 cuts them at the tick: hours where the
/// two differ (1.00000001) are [Error::PsOnly]; a cut out of DateTime's
/// range throws there, [Error::Invalid].
fn nonce_cut(now: Instant, hours: f64) -> Result<Instant, Error> {
    const MAX_MILLIS: i64 = 315_537_897_600_000;
    let secs = -2.0 * (hours * 3600.0 + 600.0);
    let fx = secs
        .is_finite()
        .then(|| (secs * 1000.0 + if secs >= 0.0 { 0.5 } else { -0.5 }) as i64)
        .filter(|ms| *ms > -MAX_MILLIS && *ms < MAX_MILLIS)
        .map(|ms| ms * 10_000);
    let core = (secs.is_finite() && secs.abs() <= (MAX_MILLIS / 1000 - 1) as f64).then(|| {
        let whole = secs.trunc();
        whole as i64 * 10_000_000 + ((secs - whole) * 1e7) as i64
    });
    let ticks = match (fx, core) {
        (Some(a), Some(b)) if a == b => a,
        (None, None) => {
            return Err(invalid(format!(
                "reply.hours {hours} is past a date's range"
            )));
        }
        _ => {
            return Err(ps_only(format!(
                "reply.hours {hours}, which 5.1 and 7 prune by differently"
            )));
        }
    };
    now.checked_add_signed(
        TimeDelta::seconds(ticks / 10_000_000) + TimeDelta::nanoseconds(ticks % 10_000_000 * 100),
    )
    .filter(|t| *t >= ymd(1, 1, 1))
    .ok_or_else(|| invalid(format!("reply.hours {hours} cuts before the year 1")))
}

/// The read of the file at `path`: a fresh state for none, or for one of white
/// space only; up to 3 tries, 100 ms apart, at one that does not read or
/// parse, then [Error::Unreadable]. It parses by `fl`'s ConvertFrom-Json
/// grammar, so pwsh 7 reads a comment that 5.1 throws at. A UTF-16 file, one
/// that needed repair and one holding a `NaN` (SPEC 2.2) are read as they
/// decode.
pub fn read(path: &Path, fl: Flavour, zone: Zone) -> Result<ReplyState, Error> {
    let mut why = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            sleep(Duration::from_millis(100));
        }
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(ReplyState::default()),
            Err(e) => {
                why = e.to_string();
                continue;
            }
        };
        match parse(&bytes, fl) {
            Ok(Some(v)) => return ReplyState::from_json(&v, fl, zone),
            Ok(None) => return Ok(ReplyState::default()),
            Err(e) => why = e,
        }
    }
    Err(Error::Unreadable(why))
}

/// `[IO.File]::ReadAllText` (its BOM detection) and ConvertFrom-Json under
/// `fl`, by the crate's one grammar ([json::parse_tolerant_in]): None for
/// white space only. Err is what that ConvertFrom-Json throws at - a parse
/// error, an empty name, case twins as that .NET folds them - tried again.
fn parse(bytes: &[u8], fl: Flavour) -> Result<Option<Value>, String> {
    let (text, _) = utf8::read_text(bytes, fl);
    if text.trim().is_empty() {
        return Ok(None);
    }
    match json::parse_tolerant_in(bytes, fl).value {
        Some(v) => Ok(Some(v)),
        None => Err("ConvertFrom-Json threw".into()),
    }
}

/// The save: [ReplyState::to_json] written by [fsx::save_private]: a pair
/// candidate's key is in it.
pub fn save(path: &Path, state: &ReplyState, hours: f64, now: Instant) -> Result<(), Error> {
    let v = state.to_json(hours, now)?;
    let text = serde_json::to_string_pretty(&v).map_err(|e| Error::Io(io::Error::other(e)))?;
    fsx::save_private(path, &text).map_err(Error::Io)
}

/// replies.lock held from the read to the save, `change` run on the state
/// between them, its answer returned once saved. `hours` is reply.hours, read
/// from config.json ([reply_hours]) when it is not above 0; `now` is the
/// save's time.
pub fn use_state<T>(
    paths: &Paths,
    hours: f64,
    now: Instant,
    fl: Flavour,
    zone: Zone,
    change: impl FnOnce(&mut ReplyState) -> T,
) -> Result<T, Error> {
    try_use_state(paths, hours, now, fl, zone, |s| Ok::<T, Error>(change(s)))
}

/// [use_state] for a change that can fail: one that answers Err saves
/// nothing, as a block that throws. A lastId the change left on a relay's
/// id ([is_kept_id]) goes back to what was read, as there.
pub fn try_use_state<T, E: From<Error>>(
    paths: &Paths,
    hours: f64,
    now: Instant,
    fl: Flavour,
    zone: Zone,
    change: impl FnOnce(&mut ReplyState) -> Result<T, E>,
) -> Result<T, E> {
    let hours = if hours <= 0.0 {
        reply_hours(&read_config(&paths.config(), fl))?
    } else {
        hours
    };
    // the data folder, for the lock
    fs::create_dir_all(&paths.data).map_err(Error::Io)?;
    let _lock =
        fsx::lock_for(&paths.replies_lock(), Duration::from_secs(3)).ok_or(Error::Locked)?;
    let mut state = read(&paths.replies(), fl, zone)?;
    let last_id = state.last_id.clone();
    let out = change(&mut state)?;
    if state.last_id.as_deref().is_some_and(is_kept_id) {
        state.last_id = last_id;
    }
    save(&paths.replies(), &state, hours, now)?;
    Ok(out)
}

/// reply.hours when it is a number above 0, else 12. Text that 5.1 and 7 read
/// as numbers their own ways ("0x10", "1kb", "1e400") is [Error::PsOnly].
pub fn reply_hours(cfg: &Value) -> Result<f64, Error> {
    // `$rp = if (...) { $Cfg.reply }`: a list of one is its item
    let rp = crate::gates::unroll(get(Some(cfg), "reply"));
    if !truthy(rp) {
        return Ok(12.0);
    }
    // `$rp.hours -as [double]`
    let h = match get(rp, "hours") {
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => {
            let t = num_trim(s);
            let lower = t.to_ascii_lowercase();
            if t.bytes().any(|b| b.is_ascii_digit()) {
                match t.parse::<f64>() {
                    Ok(x) if x.is_finite() && simple_decimal(t) => x,
                    // the value is not quoted: this line goes to replies.log
                    _ => return Err(ps_only("reply.hours is no plain number")),
                }
            } else if lower.contains("inf") || lower.contains("nan") || t.contains('\u{221E}') {
                return Err(ps_only("reply.hours is no plain number"));
            } else {
                0.0
            }
        }
        // `@(5) -as [double]` is $null in both, as an object's is
        _ => 0.0,
    };
    Ok(if h > 0.0 { h } else { 12.0 })
}

/// `[+-]?(d+[.d*]|.d+)([eE][+-]?d+)?`: what both PowerShells' `-as [double]`
/// read alike.
pub(crate) fn simple_decimal(t: &str) -> bool {
    let b = t.strip_prefix(['+', '-']).unwrap_or(t).as_bytes();
    let (mant, exp) = match b.iter().position(|c| *c == b'e' || *c == b'E') {
        Some(i) => (&b[..i], Some(&b[i + 1..])),
        None => (b, None),
    };
    let digits = |x: &[u8]| x.iter().all(u8::is_ascii_digit);
    let mant_ok = match mant.iter().position(|c| *c == b'.') {
        Some(i) => digits(&mant[..i]) && digits(&mant[i + 1..]) && mant.len() > 1,
        None => !mant.is_empty() && digits(mant),
    };
    let exp_ok = exp.is_none_or(|e| {
        let e = e
            .strip_prefix(b"+")
            .or_else(|| e.strip_prefix(b"-"))
            .unwrap_or(e);
        !e.is_empty() && digits(e)
    });
    mant_ok && exp_ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, FixedOffset, Utc};

    fn utc(s: &str) -> Instant {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    fn kst() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
    }

    fn read_as(v: Value, fl: Flavour) -> Result<ReplyState, Error> {
        ReplyState::from_json(&v, fl, kst())
    }

    #[test]
    fn throws_in_powershell_words() {
        assert_eq!(
            Error::Locked.to_string(),
            "data/replies.lock is held by another process"
        );
        assert_eq!(
            Error::Unreadable(String::new()).to_string(),
            "data/replies.json could not be read: "
        );
        // a use count no number is 0, a seq past Int32 none: no throw
        let uses = read_as(
            json!({"alerts": {"a": {"uses": "abc", "seq": "99999999999"}}}),
            Flavour::Desktop,
        )
        .expect("reads");
        assert_eq!(uses.alerts[0].1.uses, 0);
        assert_eq!(uses.alerts[0].1.seq, None);
        assert!(matches!(
            read_as(json!([]), Flavour::Core),
            Err(Error::Unreadable(_))
        ));
    }

    #[test]
    fn what_looks_like_a_time_where_text_goes_is_that_text() {
        let stamp = "2026-10-15T11:00:00Z";
        for fl in [Flavour::Desktop, Flavour::Core] {
            let v = json!({"lastId": "/Date(1)/", "alerts": {"a": {"title": stamp,
                    "live": stamp, "uses": " ", "seq": [1], "cwd": 1.5,
                    "path": {"x": 1}, "expires": "2026-10-15T24:00:00Z x"}},
                "seen": {"n\u{e9}": stamp}, "since": "1e3", "openUntil": 1.5,
                "lastReplyAt": [stamp], "down": [1], "picks": "x"});
            let s = read_as(v, fl).expect("reads");
            let e = &s.alerts[0].1;
            assert_eq!(e.title.as_deref(), Some(stamp), "{fl:?}");
            assert_eq!((e.live, e.uses, e.seq), (false, 0, None));
            assert_eq!(
                (e.cwd.as_deref(), e.path.as_deref()),
                (Some("1.5"), Some(""))
            );
            assert_eq!(
                (e.expires, s.open_until, s.last_reply_at),
                (None, None, None)
            );
            assert_eq!((s.since, s.last_id.as_deref()), (None, Some("/Date(1)/")));
            assert_eq!(s.seen[0].1, Some(utc(stamp)));
        }
    }

    #[test]
    fn only_a_file_that_does_not_parse_or_is_a_list_is_refused() {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/core-replystate");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("replies.json");
        fs::write(&p, b"{\"lastId\":").unwrap();
        let r = read(&p, Flavour::Desktop, kst());
        assert!(matches!(r, Err(Error::Unreadable(_))), "{r:?}");
        fs::write(&p, b"[{\"lastId\":\"a\"}]").unwrap();
        let r = read(&p, Flavour::Desktop, kst());
        assert!(matches!(r, Err(Error::PsOnly(_))), "{r:?}");
        for bytes in [
            &b"\xFF\xFE{\0\"\0l\0a\0s\0t\0I\0d\0\"\0:\0\"\0b\0\"\0}\0"[..],
            b"{\"lastId\":\"b\",\"since\":NaN}",
            b"{\"openUntil\":\"/Date(1760529600000)/\",\"lastId\":\"b\"}",
        ] {
            fs::write(&p, bytes).unwrap();
            let s = read(&p, Flavour::Desktop, kst()).expect("reads");
            assert_eq!(s.last_id.as_deref(), Some("b"), "{bytes:?}");
        }
        // a byte or a lone surrogate that does not decode is U+FFFD, and used
        for bytes in [
            &b"{\"lastId\":\"a\xFFb\"}"[..],
            b"{\"lastId\":\"a\\ud83d\"}",
        ] {
            fs::write(&p, bytes).unwrap();
            let s = read(&p, Flavour::Desktop, kst()).unwrap();
            assert!(
                s.last_id.is_some_and(|i| i.contains('\u{fffd}')),
                "{bytes:?}"
            );
        }
        // "last\u{131}d": no .NET folds the dotless i to ASCII
        fs::write(&p, b"{\"last\xC4\xB1d\":\"b\"}").unwrap();
        for fl in [Flavour::Desktop, Flavour::Core] {
            assert!(read(&p, fl, kst()).unwrap().last_id.is_none());
        }
        // the escaped form is 5.1's DateTime
        fs::write(&p, b"{\"openUntil\":\"\\/Date(1760529600000)\\/\"}").unwrap();
        let s = read(&p, Flavour::Desktop, kst()).unwrap();
        assert_eq!(s.open_until, Some(utc("2025-10-15T12:00:00Z")));
        fs::write(&p, b" \r\n").unwrap();
        assert!(read(&p, Flavour::Core, kst()).unwrap().last_id.is_none());
    }

    #[test]
    fn a_ts_no_clock_means_is_refused_and_taken_note_of() {
        let now = utc("2026-10-15T12:00:00Z");
        let payload = json!({"nonce": "n1", "act": "send"});
        for ts in [f64::INFINITY, f64::NEG_INFINITY, 1e300, -1e300, f64::NAN] {
            let mut s = ReplyState::default();
            let got = s.receive(
                &Receive {
                    id: "m1",
                    aid: "a",
                    payload: Ok(&payload),
                    ts: Some(ts),
                    hours: 12.0,
                    zone: kst(),
                },
                now,
            );
            // refused for its time, not only for the alert that is not there
            let why = got.fail.unwrap_or_default();
            let timed = why == "no time in it" || why.starts_with("too old: ");
            assert!(timed, "{ts}: {why}");
            assert_eq!(s.last_id.as_deref(), Some("m1"), "{ts}");
            assert!(s.last_reply_at.is_none(), "{ts}");
        }
    }

    #[test]
    fn reply_hours_as_powershell_reads_them() {
        for (cfg, want) in [
            (json!({}), 12.0),
            (json!({"reply": {"hours": 1}}), 1.0),
            (json!({"Reply": {"Hours": " 6 "}}), 6.0),
            (json!({"reply": {"hours": -1}}), 12.0),
            (json!({"reply": {"hours": true}}), 1.0),
            (json!({"reply": {"hours": [5]}}), 12.0),
            (json!({"reply": "x"}), 12.0),
        ] {
            assert_eq!(reply_hours(&cfg).unwrap(), want, "{cfg}");
        }
        for h in ["0x10", "1kb", "1e400", "Infinity"] {
            let r = reply_hours(&json!({"reply": {"hours": h}}));
            assert!(matches!(r, Err(Error::PsOnly(_))), "{h}");
            // the line this makes goes to replies.log
            assert!(!r.unwrap_err().to_string().contains(h), "{h}");
        }
    }

    #[test]
    fn the_nonce_cut_as_both_dotnets_add_seconds() {
        let now = utc("2026-10-15T12:00:00Z");
        assert_eq!(nonce_cut(now, 12.0).unwrap(), utc("2026-10-14T11:40:00Z"));
        assert_eq!(
            nonce_cut(now, 0.0001).unwrap(),
            utc("2026-10-15T11:39:59.28Z")
        );
        // 09:40:00 to 5.1, 09:39:59.9999281 to 7
        assert!(matches!(nonce_cut(now, 1.00000001), Err(Error::PsOnly(_))));
        assert!(matches!(nonce_cut(now, f64::NAN), Err(Error::Invalid(_))));
        assert!(matches!(nonce_cut(now, 1e12), Err(Error::Invalid(_))));
    }

    #[test]
    fn pair_candidates_answer_the_phone_setup_vector() {
        let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../vectors/phone-setup.json");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).expect("vector file"))
            .expect("vector json");
        let now = utc("2026-10-15T09:00:00Z");
        let mut ran = 0;
        for c in v["cases"].as_array().expect("cases") {
            let i = &c["input"];
            if i["kind"] != "candidates" {
                continue;
            }
            ran += 1;
            let name = c["name"].as_str().unwrap();
            let rows: Vec<Value> = i["candidates"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    let mut r = r.clone();
                    r["d"] = json!("ZGF0YQ");
                    r["expires"] = json!("2026-10-15T09:20:00.0000000Z");
                    r
                })
                .collect();
            let s = read_as(json!({"pairCandidates": rows}), Flavour::Desktop).expect("reads");
            // no pairing, or one that ran out, has no candidates
            let got = match i["pairing"].as_object() {
                Some(g) if utc(g["expires"].as_str().unwrap()) > now => {
                    s.pair_candidates(g["id"].as_str().unwrap(), now)
                }
                _ => vec![],
            };
            let got: Vec<Value> = got
                .iter()
                .map(|c| json!({"id": c.id, "label": c.label, "code": c.code, "at": stamp(c.at)}))
                .collect();
            assert_eq!(Value::Array(got), c["expect"]["candidates"], "{name}");
        }
        assert!(ran >= 9, "the candidates cases ran: {ran}");
    }

    #[test]
    fn pair_candidates_keep_the_last_five_unexpired_of_the_pairing() {
        let now = utc("2026-10-15T09:00:00Z");
        let row = |n: usize, pid: &str, exp: &str| {
            json!({"id": format!("id{n}"), "pid": pid, "d": "x", "label": "L", "code": "111111",
                "at": "2026-10-15T08:50:00Z", "expires": exp})
        };
        let mut rows: Vec<Value> = (0..7)
            .map(|n| row(n, "mine", "2026-10-15T09:10:00Z"))
            .collect();
        rows.push(row(7, "Mine", "2026-10-15T09:10:00Z"));
        rows.push(row(8, "mine", "2026-10-15T08:59:00Z"));
        let s = read_as(json!({"pairCandidates": rows}), Flavour::Desktop).expect("reads");
        let ids: Vec<String> = s
            .pair_candidates("mine", now)
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(ids, ["id2", "id3", "id4", "id5", "id6"]);
        assert!(s.pair_candidates("nobody", now).is_empty());
    }
}
