//! The cheap per-pass tests the PS loop asks before it acts. chatqd's loop
//! asks the same ones of the same state; one that comes out true means a pass
//! with work chatqd hands over instead of doing (SPEC 7 M0). Vectors:
//! native/vectors/gates.json and due.json.

use crate::culture::Culture;
use crate::json::{self, ieq};
use crate::paths::Paths;
use crate::state::{Blocked, WatchState};
use crate::time::{Flavour, Instant, Zone, parse_stamp_in, stamp_utc};
use base64::Engine as _;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use chrono::{NaiveTime, TimeDelta};
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// `$script:ChatqStrayHours`: how old a file no prompt links to must be
/// before [Clear-ChatqStrayFiles](src/queue.ps1) takes it.
pub const STRAY_HOURS: u64 = 24;

/// [Update-ChatqBlock](src/watcher.ps1): a waiting lane's limits are read
/// again at most this often (`TotalMinutes -lt 10` skips), unless forced.
pub const RESCAN_MINUTES: i64 = 10;

/// [Get-ChatqDueTime](src/watcher.ps1): a lane is free a minute after its
/// limit resets (`$b.Until.AddSeconds(60)`).
pub const AFTER_RESET_SECONDS: i64 = 60;

/// [Get-ChatqLane](src/watcher.ps1): what a limit or an overload applies to,
/// the provider, and `provider|home` when the job names its own config dir.
/// PS keeps lanes as hashtable keys, so compare them with [ieq].
pub fn lane(job: &Value) -> String {
    let provider = json::to_ps_string(json::get(Some(job), "provider"));
    let home = json::get(Some(job), "home");
    if json::truthy(home) {
        format!("{provider}|{}", json::to_ps_string(home))
    } else {
        provider
    }
}

/// [Test-ChatqPhoneEvent](src/phone.ps1): `test`, `reply`, `pair`, `summary`
/// and `permission` always reach the phone; with `phoneEvents` absent or
/// null every event does; else `$Event -in @($Cfg.phoneEvents)`, which
/// compares each item `-eq` the event, the item's type first. A lone value
/// is a list of one.
pub fn phone_event(cfg: &Value, ev: &str) -> bool {
    if ["test", "reply", "pair", "summary", "permission"]
        .iter()
        .any(|e| ieq(e, ev))
    {
        return true;
    }
    let list = match json::get(Some(cfg), "phoneEvents") {
        None | Some(Value::Null) => return true,
        Some(Value::Array(a)) => a.as_slice(),
        Some(v) => std::slice::from_ref(v),
    };
    list.iter().any(|x| match x {
        Value::String(s) => ieq(s, ev),
        // a non-empty string is $true
        Value::Bool(b) => *b == !ev.is_empty(),
        _ => false,
    })
}

/// [ConvertTo-ChatqDate](src/queue.ps1) on a job's field, a zoneless stamp
/// read in `zone` as pwsh 7 reads it.
fn date_in(v: Option<&Value>, fl: Flavour, zone: Zone) -> Option<Instant> {
    parse_stamp_in(v?.as_str()?, fl, zone)
}

/// A value as PowerShell passes it on out of a function, a scriptblock or an
/// `if`: a list is unrolled, so a list of one is its element and an empty
/// list is $null. [Read-ChatqJson](src/queue.ps1) does it to a whole file.
pub fn unroll(v: Option<&Value>) -> Option<&Value> {
    match v {
        Some(Value::Array(a)) if a.len() <= 1 => a.first(),
        v => v,
    }
}

/// [Get-ChatqDueTime](src/watcher.ps1): when the watcher may next pick
/// `job`, None for now. The latest still ahead of `now` of: its lane's limit
/// plus [AFTER_RESET_SECONDS] (`blocked_until`, `$W.blocked[lane].Until`),
/// its lane's next overload check (`outage_next`, `$W.outage[lane].NextCheck`),
/// its lane's usage reserve (`reserve_until`, `$W.reserve[lane].Until`, a
/// time that is final: [crate::reserve::hold] has added the minute; not for a
/// job with `sendNow`), and the job's notBefore, deferUntil and retryAt.
pub fn due_time(
    blocked_until: Option<Instant>,
    outage_next: Option<Instant>,
    reserve_until: Option<Instant>,
    job: &Value,
    now: Instant,
    fl: Flavour,
    zone: Zone,
) -> Option<Instant> {
    let mut times = Vec::new();
    if let Some(u) = blocked_until.filter(|u| *u > now) {
        times.push(u + TimeDelta::seconds(AFTER_RESET_SECONDS));
    }
    times.extend(outage_next.filter(|n| *n > now));
    if !json::truthy(json::get(Some(job), "sendNow")) {
        times.extend(reserve_until.filter(|u| *u > now));
    }
    for k in ["notBefore", "deferUntil", "retryAt"] {
        times.extend(date_in(json::get(Some(job), k), fl, zone).filter(|t| *t > now));
    }
    times.into_iter().max()
}

/// [Invoke-ChatqWatchLoop](src/watcher.ps1)'s `$atHeld`: is `due`, the
/// job's [due_time], its own notBefore (`-At`/`-In`)? Then no limit or
/// deferral holds it past the time the user chose.
pub fn due_is_at(job: &Value, due: Instant, fl: Flavour, zone: Zone) -> bool {
    date_in(json::get(Some(job), "notBefore"), fl, zone) == Some(due)
}

/// [Update-ChatqBlock](src/watcher.ps1) `-Force` for one lane, as the
/// post-run's `limited` row asks it: `found` is
/// what the lane's files say (`LaneIo::block`'s `Until`), the lane takes it
/// where it is later than the limit it holds (or holds none), and is stamped
/// scanned at `now`. Answers the limit the lane holds then, which is what
/// the caller reads next (`$W.blocked[$lane].Until`).
///
/// Not here: the rule that drops a record written before the lane's last
/// allowed probe, and the entry's own fields. The caller clears
/// `lastAllowed[lane]` first, so the rule never applies, and writes
/// `blocked[lane]` itself right after, whatever this answers.
pub fn force_block(
    w: &mut WatchState,
    lane: &str,
    found: Option<Instant>,
    now: Instant,
) -> Option<Instant> {
    let held = w
        .blocked
        .iter()
        .find(|(k, _)| ieq(k, lane))
        .map(|(_, b)| b.until);
    w.scanned_at.set(lane, Value::String(stamp_utc(now)));
    match (found, held) {
        (Some(f), Some(h)) if f > h => Some(f),
        (Some(f), None) => Some(f),
        (_, held) => held,
    }
}

/// [Update-ChatqBlock](src/watcher.ps1) after its skip rule, for one lane:
/// `found` is what [crate::blockscan::claude_block_at] or
/// [crate::blockscan::codex_block_at] read.
/// - The history rule: with `lastAllowed[lane]` set, a record with no `at`
///   or one before it is dropped (a limit lifted early, or extra usage
///   carries the account).
/// - The later rule: the lane takes `found` when it holds no limit or
///   `found` resets later (an equal reset keeps the held entry).
/// - `scannedAt[lane]` is `now` whether or not a limit was found.
///
/// A read that threw never gets here: `scannedAt` stays as it was.
pub fn scan_block(w: &mut WatchState, lane: &str, found: Option<Blocked>, now: Instant) {
    let allowed = w.last_allowed.date(lane);
    let found = found.filter(|b| allowed.is_none_or(|ok| b.at.is_some_and(|at| at >= ok)));
    if let Some(b) = found {
        let later = w
            .blocked
            .iter()
            .find(|(k, _)| ieq(k, lane))
            .is_none_or(|(_, cur)| b.until > cur.until);
        if later {
            w.set_blocked(lane, b);
        }
    }
    w.scanned_at.set(lane, Value::String(stamp_utc(now)));
}

/// [Update-ChatqBlock](src/watcher.ps1)'s skip rule: does a lane last
/// scanned at `scanned_at` get its limits read again? When forced, never
/// scanned, or scanned [RESCAN_MINUTES] or more ago; a scan stamped ahead of
/// the clock waits. A scan sets the lane's `scannedAt` to `now`.
pub fn rescan_due(scanned_at: Option<Instant>, now: Instant, force: bool) -> bool {
    force || scanned_at.is_none_or(|at| now - at >= TimeDelta::minutes(RESCAN_MINUTES))
}

/// [Test-ChatqReplyOpen](src/phone.ps1): replies on with a topic, a phone
/// paired or a pairing not yet expired, and an alert window open or the
/// standing listen. Never throws; a read that fails is a closed window.
pub fn reply_open(cfg: &Value, replies: &Path, now: Instant, fl: Flavour) -> bool {
    reply_open_in(cfg, replies, now, fl, Zone::Local)
}

/// [reply_open] with a zoneless stamp read in `zone` (pwsh 7). Unlike
/// [reply_links], it opens no secret: a topic or a key that is there counts.
pub fn reply_open_in(cfg: &Value, replies: &Path, now: Instant, fl: Flavour, zone: Zone) -> bool {
    let rp = unroll(json::get(Some(cfg), "reply"));
    if !(json::truthy(rp)
        && json::eq_true(json::get(rp, "on"))
        && json::truthy(json::get(rp, "topic")))
    {
        return false;
    }
    let key = json::truthy(json::get(rp, "key"));
    if !key {
        let x = date_in(json::get(json::get(rp, "pairing"), "expires"), fl, zone);
        if !x.is_some_and(|x| x > now) {
            return false;
        }
    }
    let st = crate::fsx::read_json(replies, fl);
    let st = unroll(st.as_ref());
    if key
        && ieq(&json::to_ps_string(json::get(rp, "listen")), "always")
        && json::truthy(st)
        && json::eq_true(json::get(st, "standing"))
    {
        return true;
    }
    date_in(json::get(st, "openUntil"), fl, zone).is_some_and(|u| u > now)
}

/// [Test-ChatqHeldWaiting](src/phone-extras.ps1): held.jsonl is there, or a
/// `held-*.sending` claimed more than 10 minutes ago
/// ([Get-ChatqStaleSending](src/phone-extras.ps1)).
pub fn held_waiting(p: &Paths, now: SystemTime) -> bool {
    if p.held().exists() {
        return true;
    }
    let Ok(rd) = fs::read_dir(&p.data) else {
        return false;
    };
    rd.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        n.starts_with("held-")
            && n.ends_with(".sending")
            && e.metadata().is_ok_and(|m| {
                m.is_file()
                    && m.modified().is_ok_and(|t| {
                        now.duration_since(t)
                            .is_ok_and(|d| d > Duration::from_secs(600))
                    })
            })
    })
}

/// [Send-ChatqHeldSummary](src/phone-extras.ps1): a push that failed is
/// tried again this many minutes later at the soonest.
pub const HELD_RETRY_MINUTES: i64 = 5;

/// [ConvertTo-ChatqClock](src/phone-extras.ps1), not `-Loose`: `HH:mm` as
/// `^([01]\d|2[0-3]):([0-5]\d)$` takes it, a final newline let by as .NET's
/// `$` does. Only ASCII digits, where .NET's `\d` takes any.
fn clock(s: &str) -> Option<NaiveTime> {
    let s = s.strip_suffix('\n').unwrap_or(s);
    let b = s.as_bytes();
    let digit = |i: usize| b[i].is_ascii_digit().then(|| u32::from(b[i] - b'0'));
    if b.len() != 5 || b[2] != b':' {
        return None;
    }
    let h = digit(0)? * 10 + digit(1)?;
    let m = digit(3)? * 10 + digit(4)?;
    NaiveTime::from_hms_opt(h, m, 0)
}

/// [Get-ChatqQuietHours](src/phone-extras.ps1)'s answer: the window, the
/// events let through it and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuietHours {
    pub from: NaiveTime,
    pub to: NaiveTime,
    /// `Urgent`: absent or null is `["failed"]`, an empty list is none; each
    /// item as `[string]` with the empty ones dropped
    pub urgent: Vec<String>,
    /// `Text`: `HH:mm-HH:mm`
    pub text: String,
}

/// [Get-ChatqQuietHours](src/phone-extras.ps1), or None when quiet hours are
/// off: no quietHours, a from or to that is not `HH:mm`, or a from equal to
/// the to.
pub fn quiet_hours(cfg: &Value) -> Option<QuietHours> {
    let q = json::get(Some(cfg), "quietHours").filter(|v| json::truthy(Some(v)));
    let q = unroll(q).filter(|v| json::truthy(Some(v)))?;
    let from = clock(&json::to_ps_string(json::get(Some(q), "from")))?;
    let to = clock(&json::to_ps_string(json::get(Some(q), "to")))?;
    if from == to {
        return None;
    }
    // `@($q.urgent) | ForEach-Object { [string]$_ } | Where-Object { $_ }`
    let urgent = match json::get(Some(q), "urgent").filter(|v| !v.is_null()) {
        None => vec!["failed".to_string()],
        Some(Value::Array(a)) => a
            .iter()
            .map(|v| json::to_ps_string(Some(v)))
            .filter(|s| !s.is_empty())
            .collect(),
        Some(v) => Some(json::to_ps_string(Some(v)))
            .filter(|s| !s.is_empty())
            .into_iter()
            .collect(),
    };
    let text = format!("{}-{}", from.format("%H:%M"), to.format("%H:%M"));
    Some(QuietHours {
        from,
        to,
        urgent,
        text,
    })
}

/// [Test-ChatqQuietNow](src/phone-extras.ps1)'s answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuietNow {
    /// `In`: the time of day on the wall clock of `zone`, inside a window that
    /// may run past midnight
    pub inside: bool,
    /// `Until`: the next end of the window, today's when the time is before
    /// it, else tomorrow's, as the instant it names in `zone`
    pub until: Instant,
}

/// [Test-ChatqQuietNow](src/phone-extras.ps1) of `q` at `now`.
pub fn quiet_now(q: &QuietHours, now: Instant, zone: Zone) -> QuietNow {
    let wall = zone.wall(now);
    let t = wall.time();
    let inside = if q.from < q.to {
        t >= q.from && t < q.to
    } else {
        t >= q.from || t < q.to
    };
    let day = if t < q.to {
        wall.date()
    } else {
        wall.date() + TimeDelta::days(1)
    };
    QuietNow {
        inside,
        until: zone.instant_of(&day.and_time(q.to)),
    }
}

/// SPEC 3.6's held pre-gate: would [Send-ChatqHeldSummary](src/phone-extras.ps1)
/// get as far as its claim? Something held is waiting ([held_waiting]), its
/// last failed push (`tried_at`, `ChatqSummaryTriedAt`) is not under
/// [HELD_RETRY_MINUTES] old, and now is outside quiet hours on the local
/// clock.
pub fn held_summary_due(
    p: &Paths,
    cfg: &Value,
    tried_at: Option<Instant>,
    now_sys: SystemTime,
    now: Instant,
) -> bool {
    held_summary_due_in(p, cfg, tried_at, now_sys, now, Zone::Local)
}

/// [held_summary_due] with quiet hours read on the wall clock of `zone`.
pub fn held_summary_due_in(
    p: &Paths,
    cfg: &Value,
    tried_at: Option<Instant>,
    now_sys: SystemTime,
    now: Instant,
    zone: Zone,
) -> bool {
    held_summary_due_quiet(p, cfg, tried_at, now_sys, now, now, zone)
}

/// [held_summary_due_in] with quiet hours judged at `quiet_at`, where
/// [Get-ChatqNow](src/phone-extras.ps1) would be: the `clock` seam's time
/// (SPEC 6.5), while the retry wait goes by the real clock, as
/// [Send-ChatqHeldSummary](src/phone-extras.ps1)'s `Get-Date` does.
pub fn held_summary_due_quiet(
    p: &Paths,
    cfg: &Value,
    tried_at: Option<Instant>,
    now_sys: SystemTime,
    now: Instant,
    quiet_at: Instant,
    zone: Zone,
) -> bool {
    held_waiting(p, now_sys)
        && !tried_at.is_some_and(|t| now - t < TimeDelta::minutes(HELD_RETRY_MINUTES))
        && !quiet_hours(cfg).is_some_and(|q| quiet_now(&q, quiet_at, zone).inside)
}

/// [Get-ChatqAutoContinue](src/queue.ps1): only the word "on" is on.
fn auto_continue_on(cfg: &Value) -> bool {
    match json::get(Some(cfg), "autoContinue") {
        Some(Value::Bool(_)) => false,
        v => json::to_ps_string(v).trim().to_lowercase() == "on",
    }
}

/// [Get-ChatqRepingMinutes](src/watcher.ps1): config `repingMinutes`, 15 to
/// 720, else 0 (off).
pub fn reping_minutes(cfg: &Value) -> u32 {
    let s = json::to_ps_string(json::get(Some(cfg), "repingMinutes"));
    let digits = (1..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    match s.parse::<u32>() {
        Ok(m) if digits && (15..=720).contains(&m) => m,
        _ => 0,
    }
}

/// Whether to look for a reminder at all ([crate::reping::run]): `repingMinutes` is on and a job
/// is parked on needs-input. Everything else [Invoke-ChatqReping](src/watcher.ps1)
/// weighs (the reminders sent, the age, an answer) stays with the step.
pub fn reping_due(cfg: &Value, jobs: &[Value]) -> bool {
    reping_minutes(cfg) > 0
        && jobs
            .iter()
            .any(|j| crate::jobs::state_in(j, &["needs-input"]))
}

/// [Test-ChatqAutoWanted](src/auto-continue.ps1): the switch on, or one chat
/// in data/auto-continue.json set to always.
pub fn auto_wanted(cfg: &Value, auto_state: Option<&Value>) -> bool {
    if auto_continue_on(cfg) {
        return true;
    }
    let chats = unroll(json::get(unroll(auto_state), "chats"));
    let Some(chats) = chats.and_then(Value::as_object) else {
        return false;
    };
    chats
        .values()
        .any(|c| ieq(&json::to_ps_string(json::get(Some(c), "auto")), "always"))
}

/// [ConvertFrom-ChatqB64Url](src/phone.ps1)'s decode: padding optional, and
/// .NET lets the bits a last character leaves over be anything.
const B64URL: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::URL_SAFE,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

/// [ConvertFrom-ChatqB64Url](src/phone.ps1): None where it gives $null. Its
/// `-cnotmatch '^[A-Za-z0-9_-]*$'` lets a final newline by, as .NET's `$`
/// does, but no such text then decodes, so the check here is exact.
fn b64url(s: &str) -> Option<Vec<u8>> {
    if !s
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        || s.len() % 4 == 1
    {
        return None;
    }
    B64URL.decode(s).ok()
}

/// [Get-ChatqReplyConfig](src/phone.ps1)'s Links: alerts carry a reply link.
/// Replies switched on (`on -eq $true`), a topic that opens, and a phone's
/// key that opens and reads back as 32 bytes; a pairing still waiting is not
/// enough. `unprotect` is [Unprotect-ChatqSecret](src/alerts.ps1) on a
/// secret field's value: None where it gives $null.
pub fn reply_links(cfg: &Value, unprotect: &dyn Fn(&Value) -> Option<String>) -> bool {
    let rp = unroll(json::get(Some(cfg), "reply").filter(|v| json::truthy(Some(v))));
    let has = |n: &str| json::get(rp, n).filter(|v| !v.is_null());
    let opens = |n: &str| has(n).and_then(unprotect).filter(|s| !s.is_empty());
    has("on").is_some_and(|v| json::eq_true(Some(v)))
        && opens("topic").is_some()
        && opens("key")
            .and_then(|k| b64url(&k))
            .is_some_and(|m| m.len() == 32)
}

/// SPEC 1.4: does [Send-ChatqAlert](src/alerts.ps1) register this alert as
/// answerable (New-ChatqReplyAlert, then Update-ChatqReplyFull), once past
/// its earlier gates? Every alert not sent `-NoReply` while [reply_links].
/// The watcher sends no pairing push, so `-PairLink` is not here.
pub fn alert_answerable(
    cfg: &Value,
    no_reply: bool,
    unprotect: &dyn Fn(&Value) -> Option<String>,
) -> bool {
    !no_reply && reply_links(cfg, unprotect)
}

/// [Get-ChatqUsageAlertConfig](src/phone-extras.ps1): usage.soonMinutes when
/// unset or not a whole number from 0 to 120.
pub const SOON_DEFAULT_MINUTES: i64 = 10;

/// [Get-ChatqUsageAlertConfig](src/phone-extras.ps1): the largest
/// usage.soonMinutes taken.
pub const SOON_MAX_MINUTES: i64 = 120;

/// [Send-ChatqUsageSoon](src/phone-extras.ps1): a lane blocked for less than
/// this is the watcher's guess at a reset, not one a limit named.
pub const SOON_MIN_WAIT_MINUTES: i64 = 30;

/// [Test-ChatqUsageLimitBlock](src/phone-extras.ps1): block types that are
/// no usage limit (`-notin`, so case-blind).
const NOT_A_LIMIT: [&str; 3] = ["probe failed", "login needed", "overloaded"];

/// [Get-ChatqUsageAlertConfig](src/phone-extras.ps1)'s Reset and SoonMinutes,
/// as [Send-ChatqUsageSoon](src/phone-extras.ps1) reads them: how many
/// minutes before a reset the soon alert goes, None when it is off (reset
/// alerts switched off, or soonMinutes 0). A field changes its default only
/// as PowerShell takes it: reset only when it is a bool, soonMinutes only
/// when `[string]$v -match '^\d{1,3}$'` and no more than 120.
pub fn usage_soon_minutes(cfg: &Value) -> Option<i64> {
    let u = unroll(json::get(Some(cfg), "usage").filter(|v| json::truthy(Some(v))));
    let field = |n: &str| unroll(json::get(u, n));
    if matches!(field("reset"), Some(Value::Bool(false))) {
        return None;
    }
    let soon = field("soonMinutes")
        .filter(|v| !v.is_null())
        .and_then(|v| {
            let s = json::to_ps_string(Some(v));
            let digits = s.strip_suffix('\n').unwrap_or(&s);
            if !(1..=3).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            digits
                .parse::<i64>()
                .ok()
                .filter(|n| *n <= SOON_MAX_MINUTES)
        })
        .unwrap_or(SOON_DEFAULT_MINUTES);
    (soon > 0).then_some(soon)
}

/// A lane in `$W.blocked` as [Send-ChatqUsageSoon](src/phone-extras.ps1)
/// reads it: the key, `Until`, `Type`, and `At`, when the lane was blocked.
#[derive(Clone, Copy, Debug)]
pub struct BlockedLane<'a> {
    pub lane: &'a str,
    pub until: Instant,
    pub kind: &'a str,
    pub at: Option<Instant>,
}

/// What [Send-ChatqUsageSoon](src/phone-extras.ps1) decides on a pass.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UsageSoon {
    /// The soonest time a soon alert still waits for (its return value), so
    /// the loop wakes for it.
    pub next: Option<Instant>,
    /// The [soon_key] of each lane due its alert now, in `blocked`'s order.
    /// The process records each as sent (`$script:ChatqUsageSent`), and the
    /// alert goes only where data/usage-alerts.json does not have the key
    /// yet, which is added under its lock (Use-ChatqUsageAlertState).
    pub due: Vec<String>,
}

/// `"s|$lane|$(Get-ChatqEpochMinutes $b.Until)"`: one lane's one reset, in
/// `$script:ChatqUsageSent` and data/usage-alerts.json.
pub fn soon_key(lane: &str, until: Instant) -> String {
    format!("s|{lane}|{}", until.timestamp().div_euclid(60))
}

/// Does data/usage-alerts.json, as read ([crate::fsx::read_json]), have
/// `key` already, so that [Send-ChatqUsageSoon](src/phone-extras.ps1) would
/// record it as sent and send nothing? What
/// [Get-ChatqUsageAlertState](src/phone-extras.ps1) keeps is a top-level
/// name whose value [ConvertTo-ChatqDate](src/queue.ps1) reads as a time;
/// `ContainsKey` finds it case-blind. A file that is no object holds none,
/// but for a list of one on pwsh 7, whose ConvertFrom-Json unrolls it.
pub fn soon_already_sent(usage_alerts: Option<&Value>, key: &str, fl: Flavour) -> bool {
    let st = match usage_alerts {
        Some(Value::Array(a)) if fl == Flavour::Core && a.len() == 1 => a.first(),
        v => v,
    };
    st.and_then(Value::as_object).is_some_and(|m| {
        m.iter()
            .any(|(k, v)| ieq(k, key) && crate::time::date_of(Some(v), fl).is_some())
    })
}

/// [Send-ChatqUsageSoon](src/phone-extras.ps1)'s gate. A lane counts when
/// its block is a usage limit, at least [SOON_MIN_WAIT_MINUTES] long when
/// it was set, its reset still ahead, and a job queued in it that its
/// notBefore does not hold past the reset; `sent` holds the keys this
/// process recorded already (compared case-blind, as hashtable keys are).
/// The alert is due once the reset is no more than the lead away, unless a
/// try that failed (`tried_at`, `ChatqSoonTriedAt`) is under
/// [HELD_RETRY_MINUTES] old: the lane then waits for the end of them.
#[allow(clippy::too_many_arguments)]
pub fn usage_soon(
    cfg: &Value,
    blocked: &[BlockedLane],
    queued: &[Value],
    sent: &[String],
    tried_at: Option<Instant>,
    now: Instant,
    fl: Flavour,
    zone: Zone,
) -> UsageSoon {
    let mut out = UsageSoon::default();
    let Some(soon) = usage_soon_minutes(cfg) else {
        return out;
    };
    let lead = TimeDelta::minutes(soon);
    for b in blocked {
        if NOT_A_LIMIT.iter().any(|k| ieq(b.kind, k))
            || !b
                .at
                .is_some_and(|at| b.until - at >= TimeDelta::minutes(SOON_MIN_WAIT_MINUTES))
            || b.until <= now
        {
            continue;
        }
        let waiting = queued.iter().any(|j| {
            ieq(&json::to_ps_string(json::get(Some(j), "state")), "queued")
                && ieq(&lane(j), b.lane)
                && !date_in(json::get(Some(j), "notBefore"), fl, zone)
                    .is_some_and(|nb| nb > b.until)
        });
        let key = soon_key(b.lane, b.until);
        if !waiting || sent.iter().any(|s| ieq(s, &key)) {
            continue;
        }
        let tried = tried_at.filter(|t| now - *t < TimeDelta::minutes(HELD_RETRY_MINUTES));
        let wake = if b.until - now > lead {
            Some(b.until - lead)
        } else {
            tried.map(|t| t + TimeDelta::minutes(HELD_RETRY_MINUTES))
        };
        if let Some(at) = wake {
            if out.next.is_none_or(|n| at < n) {
                out.next = Some(at);
            }
        } else {
            out.due.push(key);
        }
    }
    out
}

/// [Get-ChatqReplyPollSeconds](src/phone-down.ps1): the loop's wait while
/// the phone asked for something in the last 2 minutes (hotUntil).
pub const POLL_HOT_SECONDS: u32 = 6;
/// [Get-ChatqReplyPollSeconds](src/phone-down.ps1): while an alert is out.
pub const POLL_OPEN_SECONDS: u32 = 15;
/// [Get-ChatqReplyPollSeconds](src/phone-down.ps1): only listening.
pub const POLL_IDLE_SECONDS: u32 = 20;
/// [Get-ChatqReplyPollSeconds](src/phone-down.ps1) `-InRun`: from inside a run.
pub const RUN_POLL_SECONDS: u32 = 30;
/// [Get-ChatqReplyPollSeconds](src/phone-down.ps1) `-InRun`, while hot.
pub const RUN_POLL_HOT_SECONDS: u32 = 10;

/// [Get-ChatqReplyPollSeconds](src/phone-down.ps1): how long between two
/// looks at the reply topic, from data/replies.json as read
/// ([crate::fsx::read_json]): hot, then an alert window, then listening.
pub fn reply_poll_seconds(
    replies: Option<&Value>,
    in_run: bool,
    now: Instant,
    fl: Flavour,
    zone: Zone,
) -> u32 {
    let st = unroll(replies);
    let ahead = |k: &str| date_in(json::get(st, k), fl, zone).is_some_and(|t| t > now);
    match (in_run, ahead("hotUntil")) {
        (true, true) => RUN_POLL_HOT_SECONDS,
        (true, false) => RUN_POLL_SECONDS,
        (false, true) => POLL_HOT_SECONDS,
        (false, false) if ahead("openUntil") => POLL_OPEN_SECONDS,
        _ => POLL_IDLE_SECONDS,
    }
}

/// [Get-ChatqReplyListenText](src/phone-down.ps1): the watcher's log line as
/// it starts to listen, "until HH:mm" in `zone` and the launcher's culture,
/// "all the time", or "until". From data/replies.json as read, of which it
/// looks at openUntil and standing only.
pub fn listen_text(
    replies: Option<&Value>,
    now: Instant,
    fl: Flavour,
    zone: Zone,
    culture: &Culture,
) -> String {
    let st = unroll(replies);
    if let Some(u) = date_in(json::get(st, "openUntil"), fl, zone).filter(|u| *u > now) {
        return format!("until {}", culture.hh_mm(&zone.wall(u)));
    }
    if json::eq_true(json::get(st, "standing")) {
        return "all the time".into();
    }
    "until".into()
}

/// `$i.Extension`: from the last dot of the name, "" when there is none or
/// it ends the name.
pub(crate) fn extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(k) if k + 1 < name.len() => &name[k..],
        _ => "",
    }
}

/// By the newer of creation and write times, as the sweep ages a file.
pub(crate) fn older_than(m: &fs::Metadata, cut: SystemTime) -> bool {
    let w = m.modified().ok();
    let c = m.created().ok();
    match w.max(c) {
        Some(t) => t < cut,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration as Cd, Utc};
    use serde_json::json;

    fn root(name: &str) -> Paths {
        let r = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-gates")
            .join(name);
        let _ = fs::remove_dir_all(&r);
        fs::create_dir_all(r.join("data")).unwrap();
        Paths::new(r.to_str().unwrap())
    }

    #[test]
    fn reply_window() {
        let p = root("reply");
        let now = Utc::now();
        let open = crate::time::stamp_utc(now + Cd::minutes(30));
        fs::write(p.replies(), json!({"openUntil": open}).to_string()).unwrap();
        let fl = Flavour::Desktop;
        for on in [json!(true), json!("TRUE"), json!(1)] {
            let cfg = json!({"reply": {"on": on, "topic": "t", "key": {"value": "00"}}});
            assert!(reply_open(&cfg, &p.replies(), now, fl));
        }
        assert!(!reply_open(
            &json!({"reply": {"on": "1", "topic": "t", "key": "k"}}),
            &p.replies(),
            now,
            fl
        ));
        assert!(!reply_open(
            &json!({"reply": {"on": true, "topic": "t"}}),
            &p.replies(),
            now,
            fl
        ));
        let pairing = json!({"reply": {"on": true, "topic": "t",
            "pairing": {"expires": crate::time::stamp_utc(now + Cd::minutes(5))}}});
        assert!(reply_open(&pairing, &p.replies(), now, fl));
        fs::write(p.replies(), json!({"standing": true}).to_string()).unwrap();
        let always = json!({"reply": {"on": true, "topic": "t", "key": "k", "listen": "Always"}});
        assert!(reply_open(&always, &p.replies(), now, fl));
        assert!(!reply_open(
            &json!({"reply": {"on": true, "topic": "t", "key": "k"}}),
            &p.replies(),
            now,
            fl
        ));
        assert!(!reply_open(&json!({}), &p.replies(), now, fl));
    }

    #[test]
    fn auto_switch_and_chats() {
        assert!(auto_wanted(&json!({"autoContinue": " ON "}), None));
        assert!(!auto_wanted(&json!({"autoContinue": true}), None));
        assert!(!auto_wanted(
            &json!({}),
            Some(&json!({"chats": {"a": {"auto": "never"}}}))
        ));
        assert!(auto_wanted(
            &json!({}),
            Some(&json!({"chats": {"a": {"auto": "Always"}}}))
        ));
    }

    #[test]
    fn reping_gate() {
        for (v, want) in [
            (json!(15), 15),
            (json!("30"), 30),
            (json!(720), 720),
            (json!(14), 0),
            (json!(721), 0),
            (json!(1.5), 0),
            (json!("x"), 0),
            (json!(null), 0),
        ] {
            assert_eq!(reping_minutes(&json!({ "repingMinutes": v })), want, "{v}");
        }
        assert_eq!(reping_minutes(&json!({})), 0);
        let waiting = [json!({"state": "done"}), json!({"state": "needs-input"})];
        let on = json!({"repingMinutes": 30});
        assert!(reping_due(&on, &waiting));
        assert!(!reping_due(&on, &waiting[..1]));
        assert!(!reping_due(&json!({}), &waiting));
    }

    #[test]
    fn held_waiting_reads_the_files() {
        let p = root("held");
        let now = SystemTime::now();
        assert!(!held_waiting(&p, now));
        let sending = std::path::Path::new(&p.data).join("held-1.sending");
        fs::write(&sending, "").unwrap();
        assert!(!held_waiting(&p, now), "claimed just now");
        assert!(held_waiting(&p, now + Duration::from_secs(601)));
        fs::write(p.held(), "{}\n").unwrap();
        assert!(held_waiting(&p, now));
    }

    #[test]
    fn quiet_hours_with_urgent_and_until() {
        let zone = Zone::Fixed(chrono::FixedOffset::east_opt(9 * 3600).unwrap());
        let q = |v: Value| quiet_hours(&json!({ "quietHours": v }));
        let w = q(json!({"from": "22:00", "to": "07:00"})).unwrap();
        assert_eq!(
            (w.text.as_str(), w.urgent.as_slice()),
            ("22:00-07:00", &["failed".to_string()][..])
        );
        let none = q(json!({"from": "22:00", "to": "07:00", "urgent": []})).unwrap();
        assert!(none.urgent.is_empty());
        let some =
            q(json!({"from": "22:00", "to": "07:00", "urgent": ["failed", "", null, 5]})).unwrap();
        assert_eq!(some.urgent, ["failed", "5"]);
        let one = q(json!({"from": "22:00", "to": "07:00", "urgent": "done"})).unwrap();
        assert_eq!(one.urgent, ["done"]);
        assert!(q(json!({"from": "07:00", "to": "07:00"})).is_none());
        // 23:30 KST is inside, and the window ends at 07:00 the next day
        let at = |s: &str| {
            parse_stamp_in(
                s,
                Flavour::Core,
                Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap()),
            )
            .unwrap()
        };
        let n = quiet_now(&w, at("2026-10-15T14:30:00Z"), zone);
        assert!(n.inside);
        assert_eq!(n.until, at("2026-10-15T22:00:00Z"));
        // 06:00 KST is inside too, and the window ends the same day
        let n = quiet_now(&w, at("2026-10-14T21:00:00Z"), zone);
        assert!(n.inside);
        assert_eq!(n.until, at("2026-10-14T22:00:00Z"));
        // 12:00 KST is outside, and the next end is tomorrow's
        let n = quiet_now(&w, at("2026-10-15T03:00:00Z"), zone);
        assert!(!n.inside);
        assert_eq!(n.until, at("2026-10-15T22:00:00Z"));
    }

    #[test]
    fn extension_is_from_the_last_dot() {
        assert_eq!(extension(".gitignore"), ".gitignore");
        assert_eq!(extension("a."), "");
    }

    fn found(until: Instant, at: Option<Instant>) -> Blocked {
        Blocked {
            until,
            kind: json!("five_hour"),
            source: json!("transcript"),
            at,
        }
    }

    /// The history rule's edges and the later rule, as Update-ChatqBlock
    /// writes them: `-lt` drops a record before `lastAllowed` and no more,
    /// `-gt` takes only a later reset.
    #[test]
    fn scan_block_rules() {
        let now = Utc::now();
        let ok = now - Cd::minutes(30);
        let until = now + Cd::hours(1);
        let held = |w: &WatchState| w.blocked.first().map(|(_, b)| b.until);
        let scanned = |w: &WatchState| w.scanned_at.date("claude");
        let allowed = || {
            let mut w = WatchState::default();
            w.last_allowed
                .set("claude", Value::String(stamp_utc(now - Cd::minutes(30))));
            w
        };

        let mut w = WatchState::default();
        scan_block(&mut w, "claude", Some(found(until, None)), now);
        assert_eq!(held(&w), Some(until), "no lastAllowed, no history rule");
        assert!(scanned(&w).is_some());

        let mut w = allowed();
        scan_block(&mut w, "claude", Some(found(until, None)), now);
        assert_eq!(held(&w), None, "a record with no At is history");
        assert!(scanned(&w).is_some(), "stamped though nothing was found");

        let mut w = allowed();
        scan_block(
            &mut w,
            "claude",
            Some(found(until, Some(ok - Cd::seconds(1)))),
            now,
        );
        assert_eq!(held(&w), None, "a record before lastAllowed is history");

        let mut w = allowed();
        scan_block(&mut w, "Claude", Some(found(until, Some(ok))), now);
        assert_eq!(held(&w), Some(until), "At equal to lastAllowed stays");

        let mut w = WatchState::default();
        scan_block(&mut w, "claude", None, now);
        assert_eq!(held(&w), None);
        assert!(
            scanned(&w).is_some(),
            "a scan that finds nothing is stamped"
        );

        let mut w = WatchState::default();
        scan_block(&mut w, "claude", Some(found(until, Some(ok))), now);
        let mut same = found(until, Some(now));
        same.kind = json!("seven_day");
        scan_block(&mut w, "CLAUDE", Some(same), now);
        assert_eq!(w.blocked.len(), 1);
        assert_eq!(
            w.blocked[0].1.kind,
            json!("five_hour"),
            "an equal Until keeps the entry"
        );
        scan_block(
            &mut w,
            "claude",
            Some(found(until - Cd::minutes(1), Some(ok))),
            now,
        );
        assert_eq!(held(&w), Some(until), "an earlier reset is not taken");
        scan_block(
            &mut w,
            "claude",
            Some(found(until + Cd::minutes(1), Some(ok))),
            now,
        );
        assert_eq!(held(&w), Some(until + Cd::minutes(1)), "a later one is");
    }
}
