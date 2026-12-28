//! data/replies.json as [Use-ChatqReplyState](src/phone.ps1) reads it and
//! [Save-ChatqReplyState](src/phone.ps1) writes it: its fixed key set and
//! every prune rule (SPEC 1.3). Vector: native/vectors/reply-state.json.
//!
//! The file is read as [Get-ChatqReplyState](src/phone.ps1) and
//! [Read-ChatqBoardState](src/phone-down.ps1) read it into their state
//! hashtable, each field cast as there, and written as Save-ChatqReplyState
//! and [Get-ChatqBoardState](src/phone-down.ps1) write it, pruned at the
//! save's now. Where the two PowerShells read a value in a way not pinned
//! here - their looser number and date parsing, a list where a map goes, a
//! pwsh 7 DateTime where text goes, a file that needed repair (SPEC 2.2) -
//! the answer is [Error::PsOnly] and the file is left for PowerShell.

use crate::config::read_config;
use crate::fsx;
use crate::json::{self, eq_true, get, truthy};
use crate::live::transcript::slug_in;
use crate::paths::{Paths, folder_key, join};
use crate::secret;
use crate::time::{self, Flavour, Instant, Made, Zone, parse_stamp_in, stamp_utc};
use crate::utf8;
use chrono::{NaiveDate, TimeDelta, Timelike};
use serde_json::{Map, Number, Value, json};
use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

/// Why [use_state] did not save: what [Use-ChatqReplyState](src/phone.ps1)
/// throws, and [Error::PsOnly] for a file only PowerShell can answer for.
#[derive(Debug)]
pub enum Error {
    /// [Open-ChatqLock](src/queue.ps1) found replies.lock held for 3 s.
    Locked,
    /// [Get-ChatqReplyState](src/phone.ps1)'s throw at a file that does not
    /// parse after 3 tries, or parses to nothing ($null, false, 0, "", []).
    Unreadable(String),
    /// A cast that throws there (`Cannot convert ...`), such as `[int]` of a
    /// use count that is no number; or a prune time out of .NET's calendar.
    Invalid(String),
    /// What the PowerShells read in ways not pinned here. Nothing was written:
    /// the caller leaves this change to PowerShell.
    PsOnly(String),
    /// The data folder could not be made, or the save failed
    /// ([Save-ChatqText](src/queue.ps1)'s throw).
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

/// The state hashtable [Get-ChatqReplyState](src/phone.ps1) hands its block:
/// the fields a change of chatqd's may set are public, the rest is carried
/// from the read to the save. Times are UTC instants, as the hashtable holds
/// them as UTC strings.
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
    /// `standing`: listening all the time ([Read-ChatqBoardState](src/phone-down.ps1))
    pub standing: bool,
    /// `composeRefusedAt` ([Read-ChatqBoardState](src/phone-down.ps1))
    pub compose_refused_at: Option<Instant>,
    /// `hotUntil` ([Read-ChatqBoardState](src/phone-down.ps1))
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

/// One of `alerts`, as Get-ChatqReplyState casts it, and as
/// [New-ChatqReplyAlert](src/phone.ps1) builds one for [ReplyState::add_alert].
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

/// An alert's `permit`, as [ConvertFrom-ChatqPermitEntry](src/permit.ps1)
/// reads it.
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

/// One of `picks`, as [Read-ChatqBoardState](src/phone-down.ps1) casts it:
/// each optional field there only when the file had it.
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

/// What a pairing changes in the state (the changes
/// [Start-ChatqReplyPairing](src/phone.ps1),
/// [Receive-ChatqPairing](src/phone.ps1),
/// [Confirm-ChatqPairCandidate](src/phone.ps1),
/// [Stop-ChatqReplyPairing](src/phone.ps1) and
/// [Remove-ChatqReplyPhone](src/phone.ps1) make inside
/// [Use-ChatqReplyState](src/phone.ps1)). Vector:
/// native/vectors/pair-state.json.
impl ReplyState {
    /// Polling starts over a minute back.
    fn poll_from(&mut self, now: Instant) {
        self.last_id = None;
        self.since = Some(now.timestamp() - 60);
    }

    /// [Reset-ChatqReplyCursor](src/phone.ps1) with no `-Close`: replies came
    /// back on, and what was sent while they were off is not read.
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

    /// [Reset-ChatqReplyCursor](src/phone.ps1) `-Close`: the window shut,
    /// the alerts forgotten and listening all the time ended.
    pub fn close_cursor(&mut self, now: Instant) {
        self.poll_from(now);
        self.open_until = None;
        self.alerts.clear();
        self.standing = false;
    }

    /// The block of [Start-ChatqReplyStanding](src/phone-down.ps1):
    /// listening all the time, from a minute back where polling was not
    /// going on.
    pub fn start_standing(&mut self, now: Instant) {
        if !self.standing && !after(self.open_until, now) {
            self.poll_from(now);
        }
        self.standing = true;
    }

    /// The file's JSON as [Get-ChatqReplyState](src/phone.ps1) and
    /// [Read-ChatqBoardState](src/phone-down.ps1) read it into the state, in
    /// their order, so the first cast to throw is the one reported. A stamp
    /// with no zone is read as `fl`'s PowerShell reads it, in `zone`. JSON
    /// that is falsy is [Error::Unreadable], as the read throws on it; any
    /// other that is no object is a fresh state.
    /// Deferred: DEFERRED.md "The reply registry's reads left to PowerShell"
    pub fn from_json(j: &Value, fl: Flavour, zone: Zone) -> Result<ReplyState, Error> {
        let r = Rd { fl, zone };
        let mut s = ReplyState::default();
        if !truthy(Some(j)) {
            return Err(Error::Unreadable(String::new()));
        }
        let j = match j {
            Value::Object(_) => Some(j),
            // its fields would be its elements' (member enumeration)
            Value::Array(_) => return Err(ps_only("the file is a list")),
            _ => return Ok(s),
        };
        let f = |name| get(j, name);
        s.open_until = r.date(f("openUntil"))?;
        s.last_polled_at = r.date(f("lastPolledAt"))?;
        s.last_reply_at = r.date(f("lastReplyAt"))?;
        // `if ($j.since -as [int64]) { $s.since = [int64]$j.since }`
        s.since = r.as_i64(f("since"))?.filter(|n| *n != 0);
        s.last_id = r.opt_string(f("lastId"))?;
        if let Some(m) = r.map(f("alerts"), "alerts")? {
            for (k, v) in m {
                if let Some(a) = r.entry(v, "an alert")? {
                    s.alerts.push((k.clone(), r.alert(a)?));
                }
            }
        }
        for (name, out) in [("seen", &mut s.seen), ("refused", &mut s.refused)] {
            if let Some(m) = r.map(f(name), name)? {
                for (k, v) in m {
                    out.push((k.clone(), r.date(Some(v))?));
                }
            }
        }
        if let Some(cs) = f("pairCandidates").filter(|v| truthy(Some(v))) {
            for c in items(cs) {
                // `if (-not ($c -and $c.id -and $c.pid -and $c.d)) { continue }`
                let Some(c) = r.entry(c, "a pairing answer")? else {
                    continue;
                };
                let g = |name| get(Some(c), name);
                if !(truthy(g("id")) && truthy(g("pid")) && truthy(g("d"))) {
                    continue;
                }
                s.candidates.push(Candidate {
                    id: r.string(g("id"))?,
                    pid: r.string(g("pid"))?,
                    d: r.raw(g("d"))?,
                    label: r.string(g("label"))?,
                    code: r.string(g("code"))?,
                    at: r.date(g("at"))?,
                    expires: r.date(g("expires"))?,
                });
            }
        }
        // Read-ChatqBoardState
        s.standing = r.is_true(f("standing"))?;
        s.compose_refused_at = r.date(f("composeRefusedAt"))?;
        s.hot_until = r.date(f("hotUntil"))?;
        // a list's or a text's own properties (Count, Length ...) never pass
        // the name test, so anything but an object holds no pick
        if let Some(Value::Object(m)) = f("picks") {
            for (k, v) in m {
                if !truthy(Some(v)) || !code_name(k, 6) {
                    continue;
                }
                if let Some(v) = r.entry(v, "a pick")? {
                    s.picks.push((k.clone(), r.pick(v)?));
                }
            }
        }
        if let Some(cs) = f("compose").filter(|v| truthy(Some(v))) {
            for c in items(cs) {
                // `if ($c -and $c.at)`
                let Some(c) = r.entry(c, "a compose act")? else {
                    continue;
                };
                if truthy(get(Some(c), "at")) {
                    s.compose.push(Compose {
                        at: r.date(get(Some(c), "at"))?,
                        act: r.string(get(Some(c), "act"))?,
                    });
                }
            }
        }
        // `if ($J.down -and $J.down.day)`
        if let Some(d) = r.obj(f("down"), "down")? {
            let d = Some(d);
            if truthy(get(d, "day")) {
                s.down = Some(Down {
                    day: r.string(get(d, "day"))?,
                    full: r.int(get(d, "full"))?,
                    other: r.int(get(d, "other"))?,
                });
            }
        }
        if let Some(m) = r.map(f("downSent"), "downSent")? {
            for (k, v) in m {
                if let Some(v) = r.entry(v, "a whole answer sent")? {
                    let v = Some(v);
                    s.down_sent.push((
                        k.clone(),
                        DownSent {
                            at: r.date(get(v, "at"))?,
                            attached: truthy(get(v, "attached")),
                        },
                    ));
                }
            }
        }
        Ok(s)
    }

    /// The answers to the pairing `pid` still waiting at `now`, oldest first
    /// and the last five, as the phone-setup window shows them: what
    /// [Get-ChatqPairCandidates](src/phone.ps1) keeps (this pairing's, `pid`
    /// compared as `-cne` does) and [Get-ChatqPhoneSetupCandidates](src/phone-setup.ps1)
    /// makes of them (the code as `123 456` when it is six digits once its
    /// white space is gone, `a phone` for no label). A read-only view of
    /// `candidates`, which `d` (the phone's key, protected) never leaves.
    /// Whether the pairing itself has run out is config.json's `expires`, the
    /// caller's check, as Get-ChatqPairCandidates makes it first; an answer's
    /// own `expires` is the same moment, kept as the save's prune keeps it.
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

    /// Every answer to the pairing `pid`, run out or not and however many:
    /// [Get-ChatqPairCandidates](src/phone.ps1) as it stands, which the
    /// window's read and the status line count.
    pub fn waiting_candidates(&self, pid: &str) -> Vec<PairCandidate> {
        self.candidates_of(pid).into_iter().map(shown).collect()
    }
}

/// [Get-ChatqPhoneSetupCandidates](src/phone-setup.ps1)'s row of an answer.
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
    fn alert(self, a: &Value) -> Result<AlertEntry, Error> {
        let f = |name| get(Some(a), name);
        let mut e = AlertEntry {
            at: self.date(f("at"))?,
            expires: self.date(f("expires"))?,
            event: self.string(f("event"))?,
            job_id: self.opt_string(f("jobId"))?,
            seq: self.opt_int(f("seq"))?,
            session_id: self.opt_string(f("sessionId"))?,
            provider: self.opt_string(f("provider"))?,
            title: self.opt_string(f("title"))?,
            uses: self.int(f("uses"))?,
            path: self.opt_string(f("path"))?,
            cwd: self.opt_string(f("cwd"))?,
            ..AlertEntry::default()
        };
        if let Some(h) = f("home") {
            e.home = Some(self.opt_string(Some(h))?);
        }
        e.live = self.is_true(f("live"))?;
        e.usage = self.opt_string(f("usage"))?;
        if truthy(f("permit")) {
            // ConvertFrom-ChatqPermitEntry: Get-ChatField finds nothing on
            // what is no object, so that is a permit of nulls
            let p = |name| get(f("permit"), name);
            e.permit = Some(Permit {
                run: self.permit_string(p("run"))?,
                rid: self.permit_string(p("rid"))?,
                digest: self.permit_string(p("digest"))?,
                until: self.date(p("until"))?,
                state: self.permit_string(p("state"))?,
                tool: self.permit_string(p("tool"))?,
                tool_use_id: self.permit_string(p("toolUseId"))?,
                asked: self.date(p("asked"))?,
                answered_at: self.date(p("answeredAt"))?,
            });
        }
        e.mark = self.opt_string(f("mark"))?;
        if truthy(f("seen")) {
            e.seen = self.date(f("seen"))?;
        }
        if f("len").is_some() {
            e.len = self.as_i64(f("len"))?;
        }
        Ok(e)
    }

    fn pick(self, v: &Value) -> Result<Pick, Error> {
        let f = |name| get(Some(v), name);
        let mut e = Pick {
            kind: self.string(f("kind"))?,
            at: self.date(f("at"))?,
            expires: self.date(f("expires"))?,
            ..Pick::default()
        };
        e.session_id = self.opt_string(f("sessionId"))?;
        e.provider = self.opt_string(f("provider"))?;
        e.path = self.opt_string(f("path"))?;
        e.cwd = self.opt_string(f("cwd"))?;
        e.title = self.opt_string(f("title"))?;
        e.job_id = self.opt_string(f("jobId"))?;
        e.mark = self.opt_string(f("mark"))?;
        e.seq = self.opt_int(f("seq"))?;
        if f("len").is_some() {
            e.len = self.as_i64(f("len"))?;
        }
        if let Some(h) = f("home") {
            e.home = Some(self.opt_string(Some(h))?);
        }
        Ok(e)
    }

    /// Text that is a DateTime once this PowerShell's ConvertFrom-Json has
    /// read it ([time::json_date]; a 5.1 `/Date(ms)/` was escaped, or
    /// [parse] left the file to PowerShell). Cast to text or tested, it is
    /// no longer the text.
    fn datey(self, s: &str) -> bool {
        matches!(time::json_date(s, None, self.fl), Made::Date(_))
    }

    /// `& $iso $v`: [ConvertTo-ChatqDate](src/queue.ps1), as UTC.
    /// Deferred: DEFERRED.md "The reply registry's reads left to PowerShell"
    fn date(self, v: Option<&Value>) -> Result<Option<Instant>, Error> {
        if !truthy(v) {
            return Ok(None);
        }
        match v {
            Some(Value::String(s)) => {
                // pwsh 7's DateTimes, and what it leaves text, in the ISO
                // shapes read alike here; [datetime]::Parse takes the rest
                if self.fl == Flavour::Core && maybe_iso(s) && !newtonsoft_iso(s) {
                    return Err(ps_only(format!("a time pwsh 7 reads its own way: {s}")));
                }
                match parse_stamp_in(s, self.fl, self.zone) {
                    // where ToLocalTime could clamp it, a day from either end
                    Some(t) if t >= ymd(1, 1, 2) && t < ymd(9999, 12, 31) => Ok(Some(t)),
                    Some(_) => Err(ps_only(format!("a time at the end of the calendar: {s}"))),
                    // .NET parses many more shapes, but none without a digit
                    None if s.bytes().any(|b| b.is_ascii_digit()) => {
                        Err(ps_only(format!("a time not read here: {s}")))
                    }
                    None => Ok(None),
                }
            }
            // [datetime]::Parse fails at an integer's text, a bool's and an
            // object's; a fraction's ("1.5") may be a day this year
            Some(Value::Number(n)) if n.is_f64() => Err(ps_only("a fraction where a time goes")),
            Some(Value::Array(_)) => Err(ps_only("a list where a time goes")),
            _ => Ok(None),
        }
    }

    /// `[string]$v`
    fn string(self, v: Option<&Value>) -> Result<String, Error> {
        match v {
            None | Some(Value::Null) => Ok(String::new()),
            Some(Value::Bool(b)) => Ok(if *b { "True" } else { "False" }.into()),
            Some(Value::Number(n)) if !n.is_f64() => Ok(n.to_string()),
            Some(Value::String(s)) if self.datey(s) => {
                Err(ps_only(format!("a time where text goes: {s}")))
            }
            Some(Value::String(s)) => Ok(s.clone()),
            // 5.1 keeps 1.0 a Decimal, "1.0", where 7 has a Double, "1"
            Some(_) => Err(ps_only("a fraction, a list or an object where text goes")),
        }
    }

    /// `if ($v) { [string]$v } else { $null }`
    fn opt_string(self, v: Option<&Value>) -> Result<Option<String>, Error> {
        if truthy(v) {
            self.string(v).map(Some)
        } else {
            Ok(None)
        }
    }

    /// ConvertFrom-ChatqPermitEntry's
    /// `if ($null -ne $v -and '' -ne $v) { [string]$v } else { $null }`
    fn permit_string(self, v: Option<&Value>) -> Result<Option<String>, Error> {
        match v {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if s.is_empty() => Ok(None),
            Some(Value::Array(_)) => Err(ps_only("a list in a permit")),
            _ => self.string(v).map(Some),
        }
    }

    /// `$v -eq $true`, as [crate::json::eq_true]
    fn is_true(self, v: Option<&Value>) -> Result<bool, Error> {
        match v {
            Some(Value::Array(_)) => Err(ps_only("a list where true or false goes")),
            Some(Value::String(s)) if self.datey(s) => {
                Err(ps_only(format!("a time where true or false goes: {s}")))
            }
            _ => Ok(eq_true(v)),
        }
    }

    /// `[int]($v -as [int])`: a count, 0 where the cast fails as where it is
    /// not there. Before 1.3.8 an `[int]` that threw, and with it every
    /// reply, the pairing and the board, until the file was mended by hand.
    fn int(self, v: Option<&Value>) -> Result<i32, Error> {
        Ok(self.as_int(v)?.unwrap_or(0))
    }

    /// `if ($v) { $v -as [int] } else { $null }`
    fn opt_int(self, v: Option<&Value>) -> Result<Option<i32>, Error> {
        if truthy(v) { self.as_int(v) } else { Ok(None) }
    }

    /// `$v -as [int]`: [Rd::as_i64], then None past Int32. A list never
    /// converts: `@(5) -as [int]` is `$null` under both PowerShells.
    fn as_int(self, v: Option<&Value>) -> Result<Option<i32>, Error> {
        if matches!(v, Some(Value::Array(_))) {
            return Ok(None);
        }
        Ok(self.as_i64(v)?.and_then(|n| i32::try_from(n).ok()))
    }

    /// `$v -as [int64]`: None where the cast fails (`$null` casts to 0)
    fn as_i64(self, v: Option<&Value>) -> Result<Option<i64>, Error> {
        let n = match v {
            None | Some(Value::Null) => Some(0),
            Some(Value::Bool(b)) => Some(i128::from(*b)),
            Some(Value::Number(n)) => rounded(n),
            Some(Value::String(s)) => text_int(s)?,
            Some(Value::Object(_)) => None,
            Some(Value::Array(_)) => return Err(ps_only("a list where a number goes")),
        };
        Ok(n.and_then(|n| i64::try_from(n).ok()))
    }

    /// `if ($x)` before `$x.PSObject.Properties` is walked: an object's own.
    /// A list's walk reaches its elements' fields (through SyncRoot), and a
    /// pwsh 7 DateTime's its own (Date, Day ...): only PowerShell follows.
    fn obj<'a>(self, v: Option<&'a Value>, what: &str) -> Result<Option<&'a Value>, Error> {
        match v {
            Some(Value::Object(_)) => Ok(v),
            Some(a @ Value::Array(_)) if truthy(Some(a)) => {
                Err(ps_only(format!("{what} is a list")))
            }
            Some(Value::String(s)) if self.datey(s) => Err(ps_only(format!("{what} is a time"))),
            _ => Ok(None),
        }
    }

    /// [Rd::obj] for a map whose names become a hashtable's keys: a name
    /// out of printable ASCII may fold into another by 5.1's culture rules.
    fn map<'a>(
        self,
        v: Option<&'a Value>,
        what: &str,
    ) -> Result<Option<&'a Map<String, Value>>, Error> {
        let Some(m) = self.obj(v, what)?.and_then(Value::as_object) else {
            return Ok(None);
        };
        if m.keys()
            .any(|k| !k.bytes().all(|b| (0x20..0x7f).contains(&b)))
        {
            return Err(ps_only(format!("a name in {what} out of printable ASCII")));
        }
        Ok(Some(m))
    }

    /// One value in a map or a list, before its fields are read: an object,
    /// or None to pass over. What is falsy is passed over there; a text or a
    /// number has none of the fields, so what it makes is pruned at the save.
    fn entry<'a>(self, v: &'a Value, what: &str) -> Result<Option<&'a Value>, Error> {
        match v {
            Value::Object(_) => Ok(Some(v)),
            Value::Array(_) if truthy(Some(v)) => Err(ps_only(format!("{what} is a list"))),
            _ => Ok(None),
        }
    }

    /// `d = $c.d`, which the save writes back as read: so only one with no
    /// text that either PowerShell made a DateTime, nesting no deeper than
    /// ConvertTo-Json's -Depth 8 was probed to keep.
    fn raw(self, v: Option<&Value>) -> Result<Value, Error> {
        fn plain(r: Rd, v: &Value, depth: usize) -> bool {
            match v {
                Value::String(s) => !r.datey(s),
                Value::Array(a) => depth < 3 && a.iter().all(|x| plain(r, x, depth + 1)),
                Value::Object(m) => depth < 3 && m.values().all(|x| plain(r, x, depth + 1)),
                _ => true,
            }
        }
        let v = v.cloned().unwrap_or(Value::Null);
        if plain(self, &v, 0) {
            Ok(v)
        } else {
            Err(ps_only("a pairing answer's d holds a time or nests deep"))
        }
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

/// A row of `$script:ChatqComposeActs` ([Receive-ChatqCompose](src/phone-board.ps1)),
/// with its class's `$script:ChatqComposeLimits` and whether it is in
/// `$script:ChatqComposeQuiet`.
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

fn ms_shaped(s: &str) -> bool {
    s.len() >= 8 && s.starts_with("/Date(") && s.ends_with(")/")
}

/// Text Newtonsoft (pwsh 7's ConvertFrom-Json) may make a DateTime: what
/// its ISO test looks at - 19 to 40 long, `yyyy-MM-ddTHH:mm:ss` first.
fn maybe_iso(s: &str) -> bool {
    let b = s.as_bytes();
    (19..=40).contains(&b.len())
        && b[..19]
            .iter()
            .zip(b"dddd-dd-ddTdd:dd:dd")
            .all(|(c, p)| match p {
                b'd' => c.is_ascii_digit(),
                _ => c == p,
            })
}

/// What Newtonsoft does make a DateTime, of [maybe_iso]'s text, in the
/// shapes [parse_stamp_in] reads alike: a real day, an hour to 23, seven
/// fraction digits at most, then nothing, `Z`, or an offset to 14 hours.
fn newtonsoft_iso(s: &str) -> bool {
    if !maybe_iso(s) {
        return false;
    }
    let b = s.as_bytes();
    let two = |x: &[u8], max: u32| {
        x.len() == 2
            && x.iter().all(u8::is_ascii_digit)
            && u32::from(x[0] - b'0') * 10 + u32::from(x[1] - b'0') <= max
    };
    let n = |i: usize| u32::from(b[i] - b'0') * 10 + u32::from(b[i + 1] - b'0');
    let year = n(0) * 100 + n(2);
    if year < 1
        || NaiveDate::from_ymd_opt(year as i32, n(5), n(8)).is_none()
        || n(11) > 23
        || n(14) > 59
        || n(17) > 59
    {
        return false;
    }
    let mut i = 19;
    if b.get(i) == Some(&b'.') {
        i += 1;
        let start = i;
        while i < b.len() && i - start < 7 && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    match &b[i..] {
        [] | [b'Z' | b'z'] => true,
        [b'+' | b'-', h @ ..] => match h.len() {
            2 => two(h, 14),
            4 => two(&h[..2], 14) && two(&h[2..], 59),
            5 => two(&h[..2], 14) && h[2] == b':' && two(&h[3..], 59),
            _ => false,
        },
        _ => false,
    }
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
/// integer its value, text with no digit none; the rest the PowerShells
/// parse each its own way ("1e3", "0x10", "1kb", " ").
/// Deferred: DEFERRED.md "Numbers as a JSON read holds them"
fn text_int(s: &str) -> Result<Option<i128>, Error> {
    if s.is_empty() {
        return Ok(Some(0));
    }
    let t = num_trim(s);
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    if !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit()) {
        let n = body.bytes().fold(0i128, |a, b| {
            a.saturating_mul(10).saturating_add(i128::from(b - b'0'))
        });
        return Ok(Some(if t.starts_with('-') { -n } else { n }));
    }
    if s.trim().is_empty() || s.bytes().any(|b| b.is_ascii_digit()) {
        return Err(ps_only(format!(
            "a number in text read here only as an integer: '{s}'"
        )));
    }
    Ok(None)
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

/// 5.1's JavaScriptSerializer makes a DateTime only of the very text
/// `"\/Date(ms)\/"`; anything that reads as `/Date(ms)/` but was written
/// otherwise stays text there, and [Rd::date] would take it for a time.
fn ms_dates_escaped(v: &Value, raw: &str) -> bool {
    match v {
        Value::String(s) if ms_shaped(s) => {
            raw.contains(&format!("\"\\/Date({})\\/\"", &s[6..s.len() - 2]))
        }
        Value::Array(a) => a.iter().all(|x| ms_dates_escaped(x, raw)),
        Value::Object(m) => m.values().all(|x| ms_dates_escaped(x, raw)),
        _ => true,
    }
}

/// An entry [ReplyState::close_permit_run] set from `open`: what
/// [Close-ChatqPermitRun](src/permit.ps1)'s log line names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermitMoved {
    pub rid: String,
    pub tool: String,
    /// `timeout` when the entry's window had run out, else `gone`
    pub state: String,
}

/// What [ReplyState::close_permit_run] found: the entries it moved, and the
/// tool_use ids of the run's entries that stand refused or timed out, which
/// [Get-ChatqClaudeOutcome](src/queue.ps1) reads the run's denials by. Each
/// list is in the order of the file's alerts, which PowerShell's own is not
/// (a hashtable's).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PermitClosed {
    pub moved: Vec<PermitMoved>,
    pub refused: Vec<String>,
    pub no_answer: Vec<String>,
}

impl ReplyState {
    /// The change [Close-ChatqPermitRun](src/permit.ps1) makes under
    /// [Use-ChatqReplyState](src/phone.ps1)'s lock: every entry of run
    /// `run_id` (compared case-sensitively) still `open` takes its request's
    /// word in `answered` (rid and `allowed` or `refused`, what the bridge
    /// settled), else becomes `timeout` when its `until` is before `now`,
    /// else `gone`; then the run's
    /// `refused` entries with a tool_use id, and its `timeout` ones (those
    /// just moved among them), are listed. Calling it again moves nothing and
    /// lists the same.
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

    /// The change [Set-ChatqPermitEntry](src/permit.ps1) makes under
    /// [Use-ChatqReplyState](src/phone.ps1)'s lock: the entry of request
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

    /// The change [Remove-ChatqPermitLeftovers](src/permit.ps1) makes under
    /// [Use-ChatqReplyState](src/phone.ps1)'s lock: every entry still `open`
    /// whose run is none of `runs`, the running jobs' (compared as
    /// `-contains` does, case-blind), is `gone`. A chat's own prompt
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

    /// What [Save-ChatqReplyState](src/phone.ps1) writes for this state at
    /// `now`, `hours` being reply.hours: its 16 keys in its order, pruned -
    /// alerts past their expiry and all but the newest 200; spent nonces once
    /// older than twice the timestamp window and every alert still out, less
    /// 10 minutes; refusals past the hour; pairing answers past their expiry
    /// - and [Get-ChatqBoardState](src/phone-down.ps1)'s board, pruned too.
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
/// ($script:ChatqReplyActAge, src/phone.ps1): status, ping and read 600,
/// anything else 3600. reply.hours and 10 minutes caps it
/// ([ReplyState::receive]).
pub fn act_age(act: &str) -> f64 {
    if ["status", "ping", "read"].iter().any(|a| json::ieq(act, a)) {
        600.0
    } else {
        3600.0
    }
}

/// [Test-ChatqKeptId](src/phone.ps1): an id the relay gave, not ntfy.sh.
/// Polling ntfy.sh never starts from one.
pub fn is_kept_id(id: &str) -> bool {
    let id = id.strip_suffix('\n').unwrap_or(id);
    id.strip_prefix("keep").is_some_and(|h| {
        h.len() == 28
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// One verified message as [ReplyState::receive] takes it: what
/// [Test-ChatqReplyMessage](src/phone.ps1) made of it. No Debug: it holds
/// the opened payload.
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

/// What [Receive-ChatqReply](src/phone.ps1)'s block answers.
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

    /// [Receive-ChatqCompose](src/phone-board.ps1)'s block for a `push` act,
    /// which chatqd takes itself: lastId and lastPolledAt, the nonce spent, a
    /// message `sent` within 10 minutes of `now`, 20 an hour, then 2 minutes
    /// of faster polling. Err is why it is refused; `seen before` is silent.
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
    /// chat made of the alert, none of whose uses is spent
    /// ([Receive-ChatqCompose](src/phone-board.ps1)). None for an act that
    /// names no handle, and wherever PowerShell refuses the handle.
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

    /// [Receive-ChatqCompose](src/phone-board.ps1)'s block for any act of
    /// [compose_row], up to where it is accepted: lastId and lastPolledAt, the
    /// nonce spent, the act counted for the hour, one of the day's down
    /// messages taken (a whole answer's for `read` and `earlier`) and 2
    /// minutes of faster polling. Gives whether the answer may go on the down
    /// topic: an act whose day is used is accepted all the same.
    /// None wherever PowerShell refuses it: the message is then the `reply`
    /// step's, which says why, so nothing must be saved (run it under
    /// [try_use_state] and give that an Err).
    pub fn receive_compose(&mut self, m: &ComposeMsg, now: Instant) -> Option<bool> {
        self.last_id = Some(m.id.to_string());
        self.last_polled_at = Some(now);
        let row = compose_row(m.act)?;
        let on = m.on || matches!(row.act, "status" | "push");
        if !on || m.nonce.is_empty() || self.nonce_seen(m.nonce) {
            return None;
        }
        set_time(&mut self.seen, m.nonce, now);
        // a NaN is over no age, as PowerShell compares it
        let age = (now.timestamp_millis() as f64 - m.sent?) / 1000.0;
        if age.abs() > row.age {
            return None;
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
            return None;
        }
        if row.kind.is_some() {
            let pick = self.compose_pick(m.act, m.handle, now)?;
            match row.check {
                PickCheck::None => {}
                PickCheck::Id8 => {
                    let sid = pick.session_id.as_deref().filter(|s| !s.is_empty())?;
                    let short: String = sid.chars().take(8).collect();
                    if m.short_id != short {
                        return None;
                    }
                }
                PickCheck::Seq => {
                    let seq = pick.seq.filter(|n| *n != 0)?;
                    if m.n != Some(i64::from(seq)) {
                        return None;
                    }
                }
            }
        }
        let day = m.zone.wall(now).format("%Y-%m-%d").to_string();
        let spend = match row.act {
            "read" | "earlier" => DownKind::Full,
            _ => DownKind::Other,
        };
        let budget = m.kept || self.add_down_count(spend, m.down_per_day, &day);
        self.compose.push(Compose {
            at: Some(now),
            act: m.act.to_string(),
        });
        self.hot_until = Some(now + TimeDelta::minutes(2));
        Some(budget)
    }

    /// The handle `h` as a `read` leaves it
    /// ([Invoke-ChatqCompose](src/phone-board.ps1)): the chat seen `at`, and
    /// its transcript's length then, kept only for the file the handle means.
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

    /// [Register-ChatqPicks](src/phone-board.ps1)'s block: a handle for each
    /// key of `items`, the one that stands for it already (unexpired) where
    /// there is one, else a fresh one from `name`; the record is written
    /// anew, `at` now and `expires` `hours` on. A Claude chat's or job's
    /// `len` is its transcript's length, set before by [pick_len]. Gives each
    /// key's handle.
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

    /// The block [Receive-ChatqReply](src/phone.ps1) runs under
    /// [Use-ChatqReplyState](src/phone.ps1) for a message that checked out:
    /// lastId and lastPolledAt, its nonce spent, a use of its alert counted,
    /// then the refusals in their order, the 10 minute throttle of one alert's
    /// refusals, and lastReplyAt for a message taken. Run it under
    /// [try_use_state], which also keeps a relay's id out of lastId; act on
    /// nothing unless that saved. A replay this process has seen never comes
    /// here (the caller's ChatqReplySeen).
    ///
    /// Err is [Error::PsOnly] where PowerShell's `[int]` of the age throws
    /// inside the block (an infinite or absurd `ts`): nothing is saved, and
    /// PowerShell says it in its own words.
    pub fn receive(&mut self, m: &Receive, now: Instant) -> Result<Received, Error> {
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
                    // a NaN is past no bound, as in PowerShell
                    match age {
                        Some(a) if a.abs() > max => {
                            let secs = if a >= 0.0 { a } else { -a }.round_ties_even();
                            if secs > f64::from(i32::MAX) {
                                return Err(ps_only("a ts whose age is past [int]"));
                            }
                            let secs = secs as i32;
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
        Ok(Received { fail, say, entry })
    }
}

/// What [Receive-ChatqReply](src/phone.ps1) says of a time out of range.
const TOO_OLD: &str = "that reply is too old, or the phone's clock is off - nothing done";

/// Which of the day's counts a down message is on ([Add-ChatqDownCount](src/phone-down.ps1)'s
/// `-Kind`).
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

/// The writes the alert sender makes, each the block [Use-ChatqReplyState](src/phone.ps1)
/// runs for the function named, for [use_state]'s `change`.
impl ReplyState {
    /// [New-ChatqReplyAlert](src/phone.ps1)'s block, `$st.alerts[$aid] = $e`:
    /// a name already there (hashtable keys ignore case) is replaced. The
    /// save prunes ([ReplyState::to_json]).
    pub fn add_alert(&mut self, aid: &str, entry: AlertEntry) {
        match self.alerts.iter_mut().find(|(k, _)| json::ieq(k, aid)) {
            Some((_, a)) => *a = entry,
            None => self.alerts.push((aid.to_string(), entry)),
        }
    }

    /// [Open-ChatqReplyWindow](src/phone.ps1)'s block, at `now` with
    /// `hours` of reply.hours: a window that had shut (none, or ending at or
    /// before now) starts polling a minute back, from no `lastId`; the
    /// window then ends at the later of its end and `now + hours`. An
    /// `hours` that puts the end past the calendar leaves it alone: the
    /// save fails on it anyway ([ReplyState::to_json]).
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

    /// [Get-ChatqDownSent](src/phone-down.ps1): the whole answer sent for
    /// alert `aid`, if one went.
    pub fn down_sent(&self, aid: &str) -> Option<&DownSent> {
        self.down_sent
            .iter()
            .find(|(k, _)| json::ieq(k, aid))
            .map(|(_, d)| d)
    }

    /// [Send-ChatqReplyText](src/phone-down.ps1)'s block after the send,
    /// `$st.downSent[$Aid] = @{ at; attached }`.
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
    /// has counted, as [Get-ChatqDownLeft](src/phone-down.ps1) reads them:
    /// none for another day.
    pub fn down_count(&self, day: &str) -> (i32, i32) {
        match &self.down {
            Some(d) if d.day == day => (d.full, d.other),
            _ => (0, 0),
        }
    }

    /// [Add-ChatqDownSpent](src/phone-down.ps1) on `day`: a new day resets
    /// the record, then a whole answer counts while the day has fewer than
    /// `cap`, anything else while all of them come to fewer than `cap` + 50
    /// (whole answers are not held to that, so the total can pass it). True
    /// when this one may go.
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
            // ConvertTo-ChatqPermitEntry's order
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

/// [Get-ChatqPickKey](src/phone-board.ps1): what a handle stands for.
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

/// The transcript length [Register-ChatqPicks](src/phone-board.ps1) records
/// with a chat's or a job's handle, keyed on the pick's `provider` (a job's
/// pick has none, a Codex job's too): the file at its path, else where
/// Claude Code puts it for that folder.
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

/// [Get-ChatqReplyState](src/phone.ps1)'s read of the file at `path`: a
/// fresh state for none, or for one of white space only; up to 3 tries,
/// 100 ms apart, at one that does not read or parse, then
/// [Error::Unreadable]. It parses by `fl`'s ConvertFrom-Json grammar, so
/// pwsh 7 reads a comment that 5.1 throws at. A file PowerShell decodes
/// otherwise - UTF-16 or UTF-32, one that needed repair, or one holding a
/// `NaN` or an infinity (SPEC 2.2) - is [Error::PsOnly].
/// Deferred: DEFERRED.md "The reply registry's reads left to PowerShell"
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
            Err(Bad::Again(e)) => why = e,
            Err(Bad::Stop(e)) => return Err(e),
        }
    }
    Err(Error::Unreadable(why))
}

enum Bad {
    /// ConvertFrom-Json threw: tried again
    Again(String),
    Stop(Error),
}

/// `[IO.File]::ReadAllText` (its BOM detection) and ConvertFrom-Json under
/// `fl`, by the crate's one grammar ([json::parse_tolerant_in]): None for
/// white space only. What that ConvertFrom-Json throws at - a parse error,
/// an empty name, case twins as that .NET folds them - is tried again.
fn parse(bytes: &[u8], fl: Flavour) -> Result<Option<Value>, Bad> {
    if bytes.starts_with(b"\xFE\xFF")
        || bytes.starts_with(b"\xFF\xFE")
        || bytes.starts_with(b"\0\0\xFE\xFF")
    {
        return Err(Bad::Stop(ps_only("a UTF-16 or UTF-32 file")));
    }
    let (text, _) = utf8::read_text(bytes, fl);
    if text.trim().is_empty() {
        return Ok(None);
    }
    let read = json::parse_tolerant_in(bytes, fl);
    let Some(v) = read.value else {
        return Err(Bad::Again("ConvertFrom-Json threw".into()));
    };
    if read.repaired || read.lossy {
        return Err(Bad::Stop(ps_only(
            "a file that needed repair, or a number JSON cannot hold (SPEC 2.2)",
        )));
    }
    if fl == Flavour::Desktop && !ms_dates_escaped(&v, &text) {
        return Err(Bad::Stop(ps_only("a /Date(ms)/ that 5.1 keeps as text")));
    }
    Ok(Some(v))
}

/// [Save-ChatqReplyState](src/phone.ps1): [ReplyState::to_json] saved as
/// [Save-ChatqJson](src/queue.ps1) saves, by [fsx::save_text].
pub fn save(path: &Path, state: &ReplyState, hours: f64, now: Instant) -> Result<(), Error> {
    let v = state.to_json(hours, now)?;
    let text = serde_json::to_string_pretty(&v).map_err(|e| Error::Io(io::Error::other(e)))?;
    fsx::save_text(path, &text).map_err(Error::Io)
}

/// [Use-ChatqReplyState](src/phone.ps1): replies.lock held from the read
/// to the save, `change` run on the state between them, its answer
/// returned once saved. `hours` is reply.hours, read from config.json
/// ([reply_hours]) when it is not above 0; `now` is the save's time.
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
    // Open-ChatqLock's New-ChatqDir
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

/// [Get-ChatqReplyHours](src/phone.ps1): reply.hours when it is a number
/// above 0, else 12. Text that 5.1 and 7 read as numbers their own ways
/// ("0x10", "1kb", "1e400") is [Error::PsOnly].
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
                    _ => return Err(ps_only(format!("reply.hours '{s}'"))),
                }
            } else if lower.contains("inf") || lower.contains("nan") || t.contains('\u{221E}') {
                return Err(ps_only(format!("reply.hours '{s}'")));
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
    fn leaves_to_powershell_what_it_reads_its_own_way() {
        let d = Flavour::Desktop;
        for v in [
            json!([{"lastId": "a"}]),
            json!({"alerts": [{"at": "2026-10-15T11:00:00Z"}]}),
            json!({"openUntil": 1.5}),
            json!({"alerts": {"a": {"uses": " "}}}),
            json!({"since": "1e3"}),
            json!({"lastId": "/Date(1)/"}),
            json!({"seen": {"n\u{e9}": "2026-10-15T11:00:00Z"}}),
        ] {
            assert!(
                matches!(read_as(v.clone(), d), Err(Error::PsOnly(_))),
                "{v}"
            );
        }
        // a DateTime to pwsh 7 by then, text to 5.1
        let t = json!({"alerts": {"a": {"title": "2026-10-15T11:00:00Z"}}});
        assert!(matches!(
            read_as(t.clone(), Flavour::Core),
            Err(Error::PsOnly(_))
        ));
        assert!(read_as(t, d).is_ok());
        let late = json!({"openUntil": "2026-10-15T24:00:00Z"});
        assert!(matches!(
            read_as(late, Flavour::Core),
            Err(Error::PsOnly(_))
        ));
    }

    #[test]
    fn files_read_otherwise_are_left_alone() {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/core-replystate");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("replies.json");
        for bytes in [
            &b"\xFF\xFE{\0}\0"[..],
            b"{\"lastId\":\"a\xFFb\"}",
            b"{\"lastId\":\"cut \\ud83d\"}",
            b"{\"openUntil\":\"/Date(1760529600000)/\"}",
            b"{\"since\":NaN}",
        ] {
            fs::write(&p, bytes).unwrap();
            let r = read(&p, Flavour::Desktop, kst());
            assert!(matches!(r, Err(Error::PsOnly(_))), "{bytes:?}: {r:?}");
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
    fn iso_text_as_newtonsoft_sees_it() {
        for s in [
            "2026-10-15T01:02:03",
            "2026-10-15T01:02:03.1234567Z",
            "2026-10-15T01:02:03+0900",
            "2026-10-15T01:02:03-05:30",
        ] {
            assert!(newtonsoft_iso(s), "{s}");
        }
        for s in [
            "2026-10-15 01:02:03",
            "2026-10-15",
            "2026-02-30T01:02:03",
            "2026-10-15T01:02:03.12345678",
            "2026-10-15T01:02:03+15:00",
        ] {
            assert!(!newtonsoft_iso(s), "{s}");
        }
        assert!(maybe_iso("2026-02-30T01:02:03"));
        assert!(!maybe_iso("2026-10-15 01:02:03"));
    }

    /// Every `candidates` case of native/vectors/phone-setup.json
    /// (Get-ChatqPhoneSetupCandidates at the vector's clock, 09:00Z): the
    /// replies.json the case builds, with the `d` and `expires` the vector's
    /// writer gives each answer, read and asked as the window will.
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
            // Get-ChatqPairCandidates: no pairing, or one that ran out, is none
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
