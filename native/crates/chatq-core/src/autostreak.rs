//! The auto-continue streak a run's end steps:
//! [step] is [Step-ChatqAutoStreak](src/auto-continue.ps1) and [stop_text]
//! [Get-ChatqAutoStopText](src/auto-continue.ps1), over `data/auto-continue.json`
//! as [Update-ChatqAutoState](src/auto-continue.ps1) holds it: the file read
//! again under `data/auto-continue.lock`, the streak changed and the whole file
//! written back, its chats, `since` and flags as they read.
//!
//! An auto job that ended `done` clears its chat's streak. One that ended
//! `failed` adds one when it was for the cut-off the last failure left, else
//! starts at one, and remembers the cut-off the chat is left on now: the limit
//! (or 529) turn's, else the job's own. Two in a row ([CAP]) make it stop, and
//! [step] says so. It never fails: a file, a lock or a cast that PowerShell
//! throws on ends the step with nothing stepped (`Stepped::default`).
//!
//! The last turn of the chat's transcript is the caller's: [step] asks for it
//! through `last`, only for a failed job with a `path`, as PowerShell asks
//! `Get-ChatqLastTurn`. That reader is [crate::transcript::last_turn], the
//! one copy (overlay-cutoff.json pins it) which the overlay's collector calls
//! too; the post-run reads the same turn for its `limited` row.
//!
//! What differs from PowerShell, on purpose:
//! - a `streak` that is a text or a list of two or more reads as none;
//!   PowerShell reads their .NET properties (`Length`, `Count`, `SyncRoot`)
//!   as chats' entries and writes them back;
//! - a chat's `at` stays the text it was; pwsh 7 reads an ISO stamp there as a
//!   date and writes it back in the culture's form.
//!
//! The overlay keeps its own read of the same file
//! (`overlay-collect`'s `read_auto` and `update_auto`), for the chip's and the
//! console's writes; FUTURE_WORK.md says the two are one thing to merge.
//! Vector: native/vectors/auto-streak.json.

use crate::fsx;
use crate::jobs::state_in;
use crate::json::{get, ieq, to_pretty, to_ps_string, truthy};
use crate::live::index::to_int;
use crate::live::types::CiMap;
use crate::paths::Paths;
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_utc};
use regex::Regex;
use serde_json::{Map, Value, json};
use std::cell::Cell;
use std::sync::LazyLock;
use std::time::Duration;

/// `$script:ChatqAutoStreakCap`: auto-continues in a row that failed before it
/// stops trying, as Claude Code's own wait gives up after the same number.
pub const CAP: i64 = 2;

/// `$script:ChatqDot`
const DOT: char = '\u{00B7}';

/// The ticks of 1970-01-01.
const EPOCH_TICKS: i64 = 621_355_968_000_000_000;

/// `-cmatch '^[0-9A-Za-z-]+_[0-9A-Za-z-]+$'`
static KEY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[0-9A-Za-z-]+_[0-9A-Za-z-]+$").expect("key regex"));

/// What [Get-ChatqLastTurn](src/queue.ps1) answers that the streak needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Last {
    /// `Limit`: the usage limit's own message
    pub limit: bool,
    /// `Overloaded`: the 529 turn
    pub overloaded: bool,
    /// `Uuid`, `[string]`
    pub uuid: String,
    /// `At`: its time
    pub at: Option<Instant>,
}

/// What a step did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stepped {
    /// this failure made auto-continue stop for the chat: the caller sends
    /// [stop_text]'s alert
    pub stopped: bool,
    /// the watcher.log line that goes with `stopped`
    pub line: Option<String>,
}

/// One of `Streak`: failures in a row, and the cut-off the last left.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    n: i64,
    uuid: Option<String>,
}

/// One of `Chats`: a chat set to always or never.
#[derive(Clone, Debug)]
struct Pref {
    auto: String,
    at: String,
    title: String,
}

/// [Get-ChatqAutoConfig](src/auto-continue.ps1)'s state file, less the mode.
#[derive(Clone, Debug, Default)]
struct State {
    since: Option<Instant>,
    chats: CiMap<Pref>,
    streak: CiMap<Entry>,
    noticed: bool,
    told: bool,
}

/// What a function's `return $o.$name` hands on: an empty list is no output
/// (`$null`), a list of one is its item.
fn unrolled(v: Option<&Value>) -> Option<Value> {
    match v {
        Some(Value::Array(a)) if a.is_empty() => None,
        Some(Value::Array(a)) if a.len() == 1 => Some(a[0].clone()),
        Some(v) => Some(v.clone()),
        None => None,
    }
}

/// `[string](Get-ChatField $o $name)`
fn field_text(o: &Value, name: &str) -> String {
    match unrolled(get(Some(o), name)) {
        None | Some(Value::Null) => String::new(),
        v => to_ps_string(v.as_ref()),
    }
}

/// `[int]$v` of a value read from JSON; Err where PowerShell throws.
fn int_of(v: Option<&Value>, fl: Flavour) -> Result<i64, String> {
    match v {
        None | Some(Value::Null) => Ok(0),
        Some(v) => to_int(
            v,
            "System.Int32",
            i64::from(i32::MIN),
            i64::from(i32::MAX),
            fl,
        ),
    }
}

/// [Get-ChatqAutoConfig](src/auto-continue.ps1) -Fresh: Err where it throws,
/// a switch in config.json that is an empty list (`([string]$null).Trim()`'s
/// null) or a streak whose `n` will not cast.
///
/// Deferred: DEFERRED.md "The auto streak read as PowerShell's .NET properties"
fn read(p: &Paths, fl: Flavour, zone: Zone) -> Result<State, String> {
    let cfg = crate::config::read_config(&p.config(), fl);
    if matches!(get(Some(&cfg), "autoContinue"), Some(Value::Array(a)) if a.is_empty()) {
        return Err("the autoContinue switch is an empty list".into());
    }
    let st = fsx::read_json(&p.auto_state(), fl);
    let field = |n: &str| unrolled(get(st.as_ref(), n));
    let mut chats = CiMap::new();
    if let Some(Value::Object(m)) = field("chats") {
        for (name, v) in &m {
            let auto = field_text(v, "auto");
            if ieq(&auto, "always") || ieq(&auto, "never") {
                chats.insert(
                    name.clone(),
                    Pref {
                        auto,
                        at: field_text(v, "at"),
                        title: field_text(v, "title"),
                    },
                );
            }
        }
    }
    let mut streak = CiMap::new();
    if let Some(Value::Object(m)) = field("streak") {
        for (name, v) in &m {
            // a bare number is the older shape; { n, uuid } says which
            // cut-off the last failure left, so a turn in between starts over
            if matches!(v, Value::Number(_) | Value::Bool(_)) {
                streak.insert(
                    name.clone(),
                    Entry {
                        n: int_of(Some(v), fl)?,
                        uuid: None,
                    },
                );
            } else if truthy(Some(v)) {
                let u = field_text(v, "uuid");
                streak.insert(
                    name.clone(),
                    Entry {
                        n: int_of(unrolled(get(Some(v), "n")).as_ref(), fl)?,
                        uuid: (!u.is_empty()).then_some(u),
                    },
                );
            }
        }
    }
    Ok(State {
        since: date_of_in(field("since").as_ref(), fl, zone),
        chats,
        streak,
        noticed: truthy(field("noticed").as_ref()),
        told: truthy(field("told").as_ref()),
    })
}

/// [Save-ChatqAutoState](src/auto-continue.ps1): the whole file, the chats
/// and the streak by name without regard to case.
fn write(p: &Paths, st: &State) -> Result<(), String> {
    fn sorted<V>(m: &CiMap<V>) -> Vec<&str> {
        let mut names: Vec<&str> = m.keys().collect();
        names.sort_by_key(|n| n.to_lowercase());
        names
    }
    let mut chats = Map::new();
    for k in sorted(&st.chats) {
        if let Some(x) = st.chats.get(k) {
            chats.insert(
                k.to_string(),
                json!({ "auto": x.auto, "at": x.at, "title": x.title }),
            );
        }
    }
    let mut streak = Map::new();
    for k in sorted(&st.streak) {
        if let Some(x) = st.streak.get(k) {
            streak.insert(k.to_string(), json!({ "n": x.n, "uuid": x.uuid }));
        }
    }
    let o = json!({
        "v": 1,
        "since": st.since.map_or(Value::Null, |t| Value::String(stamp_utc(t))),
        "noticed": st.noticed,
        "told": st.told,
        "chats": chats,
        "streak": streak,
    });
    fsx::save_text(&p.auto_state(), &to_pretty(&o)).map_err(|e| e.to_string())
}

/// [Update-ChatqAutoState](src/auto-continue.ps1): the file read again under
/// its lock (3 s of tries), `change`d and written. Err where the lock is not
/// had or the read or the write throws.
fn update(
    p: &Paths,
    fl: Flavour,
    zone: Zone,
    change: impl FnOnce(&mut State),
) -> Result<(), String> {
    let _held = fsx::lock_for(&p.auto_lock(), Duration::from_secs(3))
        .ok_or("data/auto-continue.lock is held by another process")?;
    let mut st = read(p, fl, zone)?;
    change(&mut st);
    write(p, &st)
}

/// [Get-ChatqCutKey](src/queue.ps1): the chat and the limit record that
/// stopped it, else the record's time standing in for its uuid; None where it
/// would not make a file name.
pub fn cut_key(id: &str, limit_uuid: &str, at: Option<Instant>) -> Option<String> {
    if id.is_empty() {
        return None;
    }
    let k = if limit_uuid.is_empty() {
        let t = at?;
        let ticks =
            EPOCH_TICKS + t.timestamp() * 10_000_000 + i64::from(t.timestamp_subsec_nanos() / 100);
        format!("{id}_{ticks}")
    } else {
        format!("{id}_{limit_uuid}")
    };
    // `$` also stands before a final line feed
    let body = k.strip_suffix('\n').unwrap_or(&k);
    KEY.is_match(body).then_some(k)
}

/// [Get-ChatqCutId](src/auto-continue.ps1): a key's part after its first `_`.
pub fn cut_id(key: &str) -> &str {
    key.split_once('_').map_or(key, |(_, rest)| rest)
}

/// [Step-ChatqAutoStreak](src/auto-continue.ps1): an auto job ended. `last`
/// reads the chat's last turn from the job's `path` (None where there is no
/// turn or it will not read), and is asked only for a failed job that has one.
pub fn step(
    p: &Paths,
    fl: Flavour,
    zone: Zone,
    job: &Value,
    last: &mut dyn FnMut(&str) -> Option<Last>,
) -> Stepped {
    let nothing = Stepped::default();
    if !truthy(get(Some(job), "auto")) || !truthy(get(Some(job), "sessionId")) {
        return nothing;
    }
    let sid = to_ps_string(get(Some(job), "sessionId"));
    if state_in(job, &["done"]) {
        if read(p, fl, zone).is_ok_and(|st| st.streak.contains_key(&sid)) {
            let _ = update(p, fl, zone, |st| {
                st.streak.remove(&sid);
            });
        }
        return nothing;
    }
    if !state_in(job, &["failed"]) {
        return nothing;
    }
    let path = get(Some(job), "path").filter(|v| truthy(Some(*v)));
    let turn = path.and_then(|v| last(&to_ps_string(Some(v))));
    let was = field_text(job, "cutUuid");
    let left = turn
        .filter(|t| t.limit || t.overloaded)
        .and_then(|t| cut_key(&sid, &t.uuid, t.at))
        .map(|k| cut_id(&k).to_string())
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| was.clone());
    let n = Cell::new(0);
    let done = update(p, fl, zone, |st| {
        let next = match st.streak.get(&sid) {
            Some(e) if e.uuid.as_deref().is_none_or(|u| ieq(u, &was)) => e.n.saturating_add(1),
            _ => 1,
        };
        n.set(next);
        st.streak.insert(
            sid.clone(),
            Entry {
                n: next,
                uuid: (!left.is_empty()).then(|| left.clone()),
            },
        );
    });
    if done.is_err() || n.get() < CAP {
        return nothing;
    }
    let short = String::from_utf16_lossy(&sid.encode_utf16().take(8).collect::<Vec<_>>());
    Stepped {
        stopped: true,
        line: Some(format!(
            "auto-continue stopped for {short}: {} in a row failed",
            n.get()
        )),
    }
}

/// [Get-ChatqAutoStopText](src/auto-continue.ps1): the failed alert for the
/// auto-continue that made it stop.
pub fn stop_text(job: &Value) -> String {
    format!(
        "{} {DOT} auto-continue stopped: {CAP} tries in a row got no reply - continue it yourself",
        to_ps_string(get(Some(job), "title"))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    #[test]
    fn a_cut_key_is_the_chat_and_the_record_or_its_time() {
        assert_eq!(cut_key("a-b", "u-1", None).as_deref(), Some("a-b_u-1"));
        let t = Utc.with_ymd_and_hms(1970, 1, 1, 0, 0, 1).unwrap();
        assert_eq!(
            cut_key("a", "", Some(t)).as_deref(),
            Some("a_621355968010000000")
        );
        assert_eq!(cut_key("a", "", None), None);
        assert_eq!(cut_key("", "u", None), None);
        assert_eq!(cut_key("a", "u u", None), None);
        assert_eq!(cut_key("a_b", "u", None), None);
        assert_eq!(cut_key("a", "u\n", None).as_deref(), Some("a_u\n"));
        assert_eq!(cut_id("a_u-1"), "u-1");
        assert_eq!(cut_id("nokey"), "nokey");
    }

    #[test]
    fn the_stop_text_names_the_job_and_the_cap() {
        assert_eq!(
            stop_text(&json!({"title": "Fix"})),
            "Fix \u{b7} auto-continue stopped: 2 tries in a row got no reply - continue it yourself"
        );
        assert!(stop_text(&json!({})).starts_with(" \u{b7} auto-continue"));
    }
}
