//! Quiet hours' side of an alert: holding it, and the one summary of what was
//! held, as [Test-ChatqHoldAlert],
//! [Add-ChatqHeldAlert], [Get-ChatqHeldItems], [Get-ChatqHeldSummaryText] and
//! [Send-ChatqHeldSummary] in src/phone-extras.ps1 do it. Vector:
//! native/vectors/held-files.json (held.jsonl, the claim files and whether the
//! retry clock was set: what PowerShell's watcher reads back); the summary's
//! text and the hold's report lines are what a person reads, and the unit
//! tests below pin them, not a PowerShell vector.
//!
//! The sender's own state is parameters here, not an Env: the Env trait comes
//! with the sender, which hands these over. `send` is what
//! `Send-ChatqAlert 'summary' $text 1` is, and `sending` is
//! `$script:ChatqSendingSummary`, which Send-ChatqAlert reads too so that the
//! summary's own send does not go looking for a summary.

use crate::look::{DOT, limit_plain, one_line};
use crate::seal::random_name;
use chatq_core::checkpoint::limit_text;
use chatq_core::culture::Culture;
use chatq_core::fsx;
use chatq_core::gates::{self, HELD_RETRY_MINUTES, QuietHours};
use chatq_core::jobs::ps_int;
use chatq_core::json::{get, ieq, parse_tolerant_in, to_ps_string, truthy};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone, date_of_in, stamp_utc};
use chrono::TimeDelta;
use serde_json::{Value, json};
use std::cell::Cell;
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Add-ChatqHeldAlert's cut of the text, without an ellipsis.
const TEXT_MAX: usize = 300;

/// How many held alerts the file keeps, the oldest going.
const KEEP: usize = 200;

/// A `held-*.sending` claim older than this belongs to a sender that died
/// ([Get-ChatqStaleSending](src/phone-extras.ps1)).
const STALE: TimeDelta = TimeDelta::minutes(10);

/// The summary's length, whole lines only.
const SUMMARY_MAX: usize = 700;

/// `Open-ChatqLock`'s 3 s.
const LOCK_WAIT: Duration = Duration::from_secs(3);

/// The words of [Send-ChatqAlert](src/alerts.ps1)'s `ChatqLastAlertError`
/// that mean a summary was seen, not lost: at the PC it is the toast, and
/// with no phone channel there is nowhere else for it to go.
pub const AT_THE_PC: &str = "you are at the PC, so the phone was left alone";
pub const NO_PHONE: &str = "no phone channel set up";

/// The ellipsis (`$script:ChatqEllipsis`).
const ELLIPSIS: char = '\u{2026}';

/// What the functions here need to know of the moment and the world: the data
/// folder, `Get-Date`, `Get-ChatqNow` (the clock seam's time, which quiet
/// hours go by), the edition whose JSON grammar reads held.jsonl, the zone
/// and culture a time is shown in, and the random bytes of a claim's name.
pub struct Ctx<'a> {
    pub paths: &'a Paths,
    pub now: Instant,
    pub quiet_now: Instant,
    pub fl: Flavour,
    pub zone: Zone,
    pub culture: &'a Culture,
    pub random: &'a dyn Fn(&mut [u8]),
}

/// What [Test-ChatqHoldAlert](src/phone-extras.ps1) decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Not held: the alert goes on to the channels.
    Free,
    /// Written to held.jsonl; `until` is the window's end as `HH:mm`.
    Held { until: String },
    /// It should have been held and could not be written: sent instead.
    Unwritten,
}

impl Hold {
    /// The line the report gets (only when it holds a line already: spec
    /// 4.1 step 12, which is the caller's).
    pub fn report(&self) -> Option<String> {
        match self {
            Hold::Free => None,
            Hold::Held { until } => Some(format!("phone: held - quiet hours until {until}")),
            Hold::Unwritten => Some("phone: could not hold (quiet hours) - sent".into()),
        }
    }

    /// `$script:ChatqLastAlertError`, set by a hold that was written.
    pub fn error(&self) -> Option<String> {
        match self {
            Hold::Held { until } => Some(format!("quiet hours - held until {until}")),
            _ => None,
        }
    }
}

fn held_lock(p: &Paths) -> PathBuf {
    Path::new(&p.data).join("held.lock")
}

/// `Invoke-ChatqLocked`'s words for a lock that cannot be had.
fn lock(p: &Paths) -> Result<std::fs::File, String> {
    fsx::lock_for(&held_lock(p), LOCK_WAIT)
        .ok_or_else(|| "data/held.lock is held by another process".to_string())
}

/// `[System.IO.File]::ReadAllLines(...) | Where-Object { $_.Trim() }`: the
/// lines of a UTF-8 file (a BOM dropped, as the reader does), split at CRLF,
/// LF or CR, blank ones gone.
fn read_lines(path: &Path) -> io::Result<Vec<String>> {
    let bytes = fs::read(path)?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    Ok(String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .split(['\n', '\r'])
        .filter(|l| !l.trim().is_empty())
        .map(str::to_string)
        .collect())
}

/// [read_lines] of a file that may not be there (`Test-Path` first).
fn read_lines_or_none(path: &Path) -> io::Result<Vec<String>> {
    match read_lines(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        r => r,
    }
}

/// `WriteAllText(path, ($lines -join "`n") + "`n")`.
fn write_lines(path: &Path, lines: &[String]) -> io::Result<()> {
    fs::write(path, lines.join("\n") + "\n")
}

/// [Test-ChatqHoldAlert](src/phone-extras.ps1): is this alert held for quiet
/// hours, and when it is, written down. Never for `loud`, or an event that
/// always goes (summary, test, reply, pair), or an urgent one, or outside
/// the window.
pub fn hold_alert(
    cx: &Ctx,
    cfg: &Value,
    event: &str,
    text: &str,
    priority: i32,
    job: Option<&Value>,
    loud: bool,
) -> Hold {
    if loud
        || ["summary", "test", "reply", "pair"]
            .iter()
            .any(|e| ieq(event, e))
    {
        return Hold::Free;
    }
    let Some(qh) = gates::quiet_hours(cfg) else {
        return Hold::Free;
    };
    let q = gates::quiet_now(&qh, cx.quiet_now, cx.zone);
    if !q.inside || qh.urgent.iter().any(|u| ieq(event, u)) {
        return Hold::Free;
    }
    let until = cx.culture.hh_mm(&cx.zone.wall(q.until));
    if add_held(cx, event, text, priority, job, q.until) {
        Hold::Held { until }
    } else {
        Hold::Unwritten
    }
}

/// [Add-ChatqHeldAlert](src/phone-extras.ps1): one JSON line onto
/// data/held.jsonl under data/held.lock, 200 at most, the oldest going. False
/// when it could not be written, and for anything PowerShell's `catch` takes:
/// a seq that is no number, a lock that is not to be had.
pub fn add_held(
    cx: &Ctx,
    event: &str,
    text: &str,
    priority: i32,
    job: Option<&Value>,
    until: Instant,
) -> bool {
    let job = job.filter(|j| !j.is_null());
    let field = |name: &str| get(job, name).filter(|v| truthy(Some(v)));
    let seq = match field("seq") {
        Some(v) => match ps_int(Some(v), cx.fl) {
            Some(n) => json!(n),
            None => return false,
        },
        None => Value::Null,
    };
    let title = field("title").map_or(Value::Null, |v| to_ps_string(Some(v)).into());
    let line = json!({
        "at": stamp_utc(cx.quiet_now), "event": event,
        "text": limit_plain(&one_line(text), TEXT_MAX),
        "priority": priority, "seq": seq, "title": title,
        "until": stamp_utc(until),
    })
    .to_string();
    let write = || -> Result<(), String> {
        let _held = lock(cx.paths)?;
        let path = cx.paths.held();
        let mut lines = read_lines_or_none(&path).map_err(|e| e.to_string())?;
        lines.push(line.clone());
        if lines.len() > KEEP {
            lines.drain(..lines.len() - KEEP);
        }
        write_lines(&path, &lines).map_err(|e| e.to_string())
    };
    write().is_ok()
}

/// [Get-ChatqStaleSending](src/phone-extras.ps1): the `held-*.sending` files
/// a sender claimed more than 10 minutes before `now` and never cleared,
/// by name.
pub fn stale_sending(p: &Paths, now: Instant) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(&p.data) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            n.starts_with("held-")
                && n.ends_with(".sending")
                && e.metadata().is_ok_and(|m| {
                    m.is_file() && m.modified().is_ok_and(|t| now - Instant::from(t) > STALE)
                })
        })
        .map(|e| e.path())
        .collect();
    out.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    out
}

/// [Test-ChatqHeldWaiting](src/phone-extras.ps1) at `Get-Date`.
pub fn waiting(cx: &Ctx) -> bool {
    gates::held_waiting(cx.paths, SystemTime::from(cx.now))
}

/// [Get-ChatqHeldItems](src/phone-extras.ps1): the held alerts of a file,
/// oldest first. A blank line is skipped, and a line that is not JSON or has
/// no truthy `event` too (it still takes a file-order number). Ordered by
/// `at` as a UTC 'o' string, an `at` that does not read as '' (so first),
/// then by file order.
pub fn held_items(path: &Path, fl: Flavour, zone: Zone) -> io::Result<Vec<Value>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut out: Vec<(String, usize, Value)> = Vec::new();
    for (n, line) in read_lines(path)?.iter().enumerate() {
        let item = parse_tolerant_in(line.as_bytes(), fl)
            .value
            .filter(|o| truthy(get(Some(o), "event")));
        if let Some(o) = item {
            let at = date_of_in(get(Some(&o), "at"), fl, zone).map_or_else(String::new, stamp_utc);
            out.push((at, n, o));
        }
    }
    out.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    Ok(out.into_iter().map(|(_, _, o)| o).collect())
}

/// `.Length` of a .NET string.
fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// [Get-ChatqHeldSummaryText](src/phone-extras.ps1): `held 00:00-07:00: 2
/// done, 1 needs input` (`held in quiet hours: ...` with quiet hours off),
/// then one line per held alert, oldest first: its time, its event, the job's
/// number and its text cut to 80, and ` (yesterday)` after a time more than
/// 24 h before `now`. 700 characters at most, whole lines only, the rest
/// counted: `… and 4 more (data/logs/alerts.log)`.
pub fn summary_text(
    items: &[Value],
    qh: Option<&QuietHours>,
    now: Instant,
    fl: Flavour,
    zone: Zone,
    culture: &Culture,
) -> String {
    let event_of = |i: &Value| to_ps_string(get(Some(i), "event"));
    // an ordered hashtable: its keys are case-blind, the first spelling kept
    let mut counts: Vec<(String, usize)> = Vec::new();
    for i in items {
        let e = event_of(i);
        match counts.iter_mut().find(|(k, _)| ieq(k, &e)) {
            Some((_, n)) => *n += 1,
            None => counts.push((e, 1)),
        }
    }
    let what: Vec<String> = counts.iter().map(|(k, n)| format!("{n} {k}")).collect();
    let what = what.join(", ");
    let mut text = match qh {
        Some(q) => format!("held {}: {what}", q.text),
        None => format!("held in quiet hours: {what}"),
    };
    let lines: Vec<String> = items
        .iter()
        .map(|i| {
            let at = date_of_in(get(Some(i), "at"), fl, zone);
            let mut time = at.map_or_else(|| "--:--".to_string(), |a| culture.hh_mm(&zone.wall(a)));
            if at.is_some_and(|a| now - a > TimeDelta::hours(24)) {
                time.push_str(" (yesterday)");
            }
            let seq = get(Some(i), "seq");
            let n = if truthy(seq) {
                format!("#{} ", to_ps_string(seq))
            } else {
                String::new()
            };
            let said = limit_text(&to_ps_string(get(Some(i), "text")), 80);
            format!("{time} {} {DOT} {n}{said}", event_of(i))
        })
        .collect();
    let more = |left: usize| format!("\n{ELLIPSIS} and {left} more (data/logs/alerts.log)");
    let mut shown = 0;
    for l in &lines {
        let left = lines.len() - shown - 1;
        let tail = if left > 0 { more(left) } else { String::new() };
        if units(&text) + 1 + units(l) + units(&tail) > SUMMARY_MAX {
            break;
        }
        text.push('\n');
        text.push_str(l);
        shown += 1;
    }
    if shown < lines.len() {
        text.push_str(&more(lines.len() - shown));
    }
    text
}

/// What Send-ChatqAlert left for [held_summary] to read: its return value and
/// `$script:ChatqLastAlertError`.
pub struct Pushed {
    pub sent: bool,
    pub last_error: Option<String>,
}

/// `claim` back onto the front of held.jsonl, under its lock, and the claim
/// deleted.
fn put_back(p: &Paths, claim: &Path) -> Result<(), String> {
    let _held = lock(p)?;
    let back = read_lines(claim).map_err(|e| e.to_string())?;
    let rest = read_lines_or_none(&p.held()).map_err(|e| e.to_string())?;
    write_lines(&p.held(), &[back, rest].concat()).map_err(|e| e.to_string())?;
    fs::remove_file(claim).map_err(|e| e.to_string())
}

/// The claim: held.jsonl renamed to `held-<8 letters>.sending` under held.lock,
/// after the stale claims were put back in front of it, and its write time set
/// to now so its age is its own. None when nothing is held.
fn claim(cx: &Ctx) -> Result<Option<PathBuf>, String> {
    let io = |e: io::Error| e.to_string();
    let _held = lock(cx.paths)?;
    let path = cx.paths.held();
    for old in stale_sending(cx.paths, cx.now) {
        let back = read_lines(&old).map_err(io)?;
        let rest = read_lines_or_none(&path).map_err(io)?;
        write_lines(&path, &[back, rest].concat()).map_err(io)?;
        fs::remove_file(&old).map_err(io)?;
    }
    if !path.exists() {
        return Ok(None);
    }
    let mut name = [0u8; 8];
    (cx.random)(&mut name);
    let dest = Path::new(&cx.paths.data).join(format!("held-{}.sending", random_name(&name)));
    fs::rename(&path, &dest).map_err(io)?;
    OpenOptions::new()
        .write(true)
        .open(&dest)
        .and_then(|f| f.set_modified(SystemTime::from(cx.now)))
        .map_err(io)?;
    Ok(Some(dest))
}

/// [Send-ChatqHeldSummary](src/phone-extras.ps1): what quiet hours held, as
/// one push, once they are over. The file is claimed (see [claim]), and the
/// push goes outside the lock, as `summary` at priority 1 with `sending` set.
/// Sent, or shown at the PC (or no phone to send to), the claim is deleted
/// and `tried_at` cleared; a push that failed puts its lines back in front of
/// whatever was held since, and sets `tried_at`: it is tried again 5 minutes
/// later at the soonest (`force`: now). True when a summary went; never
/// fails.
pub fn held_summary(
    cx: &Ctx,
    cfg: &Value,
    force: bool,
    tried_at: &mut Option<Instant>,
    sending: &Cell<bool>,
    send: &mut dyn FnMut(&str) -> Pushed,
) -> bool {
    if sending.get() || !waiting(cx) {
        return false;
    }
    if !force && tried_at.is_some_and(|t| cx.now - t < TimeDelta::minutes(HELD_RETRY_MINUTES)) {
        return false;
    }
    let qh = gates::quiet_hours(cfg);
    if qh
        .as_ref()
        .is_some_and(|q| gates::quiet_now(q, cx.quiet_now, cx.zone).inside)
    {
        return false;
    }
    let Ok(Some(claim)) = claim(cx) else {
        return false;
    };
    let Ok(items) = held_items(&claim, cx.fl, cx.zone) else {
        return false;
    };
    if items.is_empty() {
        let _ = fs::remove_file(&claim);
        return false;
    }
    let text = summary_text(
        &items,
        qh.as_ref(),
        cx.quiet_now,
        cx.fl,
        cx.zone,
        cx.culture,
    );
    sending.set(true);
    let pushed = send(&text);
    sending.set(false);
    let shown = pushed.sent
        || pushed
            .last_error
            .as_deref()
            .is_some_and(|e| ieq(e, AT_THE_PC) || ieq(e, NO_PHONE));
    if shown {
        let _ = fs::remove_file(&claim);
        *tried_at = None;
        return true;
    }
    *tried_at = Some(cx.now);
    let _ = put_back(cx.paths, &claim);
    false
}

#[cfg(test)]
mod tests;
