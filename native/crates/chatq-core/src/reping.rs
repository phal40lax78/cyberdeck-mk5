//! A second ping for a needs-input nobody answered:
//! [Invoke-ChatqReping](src/watcher.ps1). With chatnotify -Reping on, a job
//! still parked that long after it ended sends its alert again, and once
//! more that long after, then never again. Each is recorded on the job
//! (`repingAt`, of which only the stamps after `endedAt` count) before it
//! goes, so a restart or the other watcher never sends one twice.
//! Vector: native/vectors/reping.json.

use crate::jobs::{Updated, find_exact, get_jobs, set_prop, state_in, update_job};
use crate::json::{get, ieq, to_ps_string};
use crate::paths::Paths;
use crate::tailscan::{find_tail_records, typed_at};
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_utc};
use chrono::Duration;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

/// `$script:ChatqDot`
const DOT: char = '\u{00B7}';

/// How many reminders one stop gets.
const MOST: usize = 2;
/// One that fell due longer ago than this (past a long job's run) is a job
/// left for days, or the setting just turned on: not worth a ping, and never
/// a burst.
const STALE: Duration = Duration::hours(3);
/// `$script:ChatOverlayScanBudget`: how much of a transcript's end is read.
const SCAN_BUDGET: u64 = 16 * 1024 * 1024;

/// A reminder recorded, for the caller to send.
#[derive(Clone, Debug, PartialEq)]
pub struct Ping {
    /// the job as it was written
    pub job: Value,
    /// the `needs input` alert, priority 2
    pub text: String,
    /// watcher.log's line, after the alert
    pub line: String,
}

/// What the reminders do outside the queue's files.
pub trait Io {
    /// The write failed.
    fn failed(&mut self, id: &str, why: &str);
    /// Sends the alert, then logs the line.
    fn ping(&mut self, p: Ping);
}

/// Every reminder due `now`, `mins` the setting
/// ([crate::gates::reping_minutes], not 0). The time the next falls due, for
/// the loop to wait for and to stay up for, else None.
pub fn run(
    p: &Paths,
    mins: u32,
    now: Instant,
    fl: Flavour,
    zone: Zone,
    io: &mut dyn Io,
) -> Option<Instant> {
    let every = Duration::minutes(i64::from(mins));
    let date = |j: &Value, n: &str| date_of_in(get(Some(j), n), fl, zone);
    let text = |j: &Value, n: &str| to_ps_string(get(Some(j), n));
    let mut next: Option<Instant> = None;
    let mut sooner = |at: Instant| next = Some(next.map_or(at, |n| n.min(at)));
    let jobs = get_jobs(&p.queue_dir(), fl, zone);
    for j in jobs.iter().filter(|j| state_in(j, &["needs-input"])) {
        let Some(end) = date(j, "endedAt") else {
            continue;
        };
        let sent = sent_since(j, end, fl, zone);
        if sent.len() >= MOST {
            continue;
        }
        let due = sent.last().copied().unwrap_or(end) + every;
        if now > due + STALE {
            continue;
        }
        // an answer from the phone queues a job on the same chat: answered,
        // though it waits behind another job and the transcript has nothing
        let sid = text(j, "sessionId");
        let answered = |k: &Value| {
            state_in(k, &["queued", "running"])
                && ieq(&text(k, "sessionId"), &sid)
                && date(k, "createdAt").is_some_and(|at| at > end)
        };
        if !sid.is_empty() && jobs.iter().any(answered) {
            continue;
        }
        if due > now {
            sooner(due);
            continue;
        }
        // typed into at the PC since it stopped: answered, whatever the job
        // says. Test-ChatqJobAnswered compares whole milliseconds.
        if typed_since(j, end, fl, zone).is_some_and(|t| t > end.timestamp_millis()) {
            continue;
        }
        let mut stamps: Vec<String> = sent.iter().map(|t| stamp_utc(*t)).collect();
        stamps.push(stamp_utc(now));
        let id = text(j, "id");
        // Find-ChatqJob -Exact: an id that finds no one job is passed over
        if find_exact(&jobs, &id).is_none() {
            continue;
        }
        // looked at again as it is recorded: a reply may have moved it
        let wrote = update_job(p, &id, fl, |job| {
            let still =
                state_in(job, &["needs-input"]) && ieq(&text(job, "endedAt"), &text(j, "endedAt"));
            if still {
                set_prop(job, "repingAt", json!(stamps));
            }
            still
        });
        let job = match wrote {
            Ok(Updated::Saved(job)) => job,
            Ok(_) => continue,
            Err(e) => {
                io.failed(&id, &e.to_string());
                continue;
            }
        };
        let n = stamps.len();
        let why = to_ps_string(get(get(Some(&job), "result"), "reason"));
        let mut say = format!("{} {DOT} still waiting on you", text(&job, "title"));
        if !why.is_empty() {
            say.push_str(&format!(" {DOT} {why}"));
        }
        if n >= MOST {
            say.push_str(&format!(" {DOT} last reminder"));
        }
        let line = format!(
            "#{} still needs input: reminder {n} of {MOST}",
            text(&job, "seq")
        );
        io.ping(Ping {
            job,
            text: say,
            line,
        });
        if n < MOST {
            sooner(now + every);
        }
    }
    next
}

/// The reminders of this stop already sent, in order.
fn sent_since(job: &Value, end: Instant, fl: Flavour, zone: Zone) -> Vec<Instant> {
    let all: Vec<&Value> = match get(Some(job), "repingAt") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    };
    let mut sent: Vec<Instant> = all
        .into_iter()
        .filter_map(|v| date_of_in(Some(v), fl, zone))
        .filter(|t| *t > end)
        .collect();
    sent.sort();
    sent
}

/// When the newest thing typed into a Claude chat was sent, epoch ms, read
/// only from a transcript written since `end`. None where it does not read.
fn typed_since(job: &Value, end: Instant, fl: Flavour, zone: Zone) -> Option<i64> {
    let path = to_ps_string(get(Some(job), "path"));
    if path.is_empty() || !ieq(&to_ps_string(get(Some(job), "provider")), "claude") {
        return None;
    }
    let path = Path::new(&path);
    let written = fs::metadata(path).ok()?.modified().ok()?;
    if Instant::from(written) <= end {
        return None;
    }
    let read = find_tail_records(path, 0, SCAN_BUDGET, false, fl, zone).ok()?;
    typed_at(&read)
}
