//! Deferred: DEFERRED.md "Row tiles on macOS, in -Print and on the phone's board"
//!
//! Snoozed chats: the panel's row menu hides a chat for a while. The Rust
//! host's own (the PowerShell host has no such thing, and the shadow's
//! [SnoozeState] has no file): kept in D/overlay-snooze.json, an object keyed
//! by sessionId, so a restart keeps it. [step] wakes a chat; the pass filters
//! its rows ([SnoozeState::hides]) and skips it in Recent; the host's verbs
//! add and lift ([super::host]'s loop).
//!
//! A snooze hides the chat from the rows, the counts, the tray, the HUD and
//! the phone board alone. The live alerts and the pushes still go by the
//! registry, and a cut-off chat stays in the ask.

use crate::types::{CiMap, ms_of_wall};
use chatq_core::fsx;
use chatq_core::json::to_ps_string;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::Duration;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;

/// The hour a "tomorrow" snooze ends at: the panel's own start of the day
/// ([pick.rs](native/overlay/src/pick.rs) `morning`).
pub const MORNING_HOUR: u32 = 8;

/// One snoozed chat.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snoozed {
    /// epoch ms: when it wakes by itself
    pub until: i64,
    /// the chat's status at the last pass that saw it (`waiting`, `busy`,
    /// `idle`, or empty where it is not live): what [step] compares
    pub was: String,
    pub title: String,
}

/// The snoozed chats by sessionId, and the file they are kept in: none for
/// the shadow and the tests that want no file.
#[derive(Clone, Debug, Default)]
pub struct SnoozeState {
    pub chats: CiMap<Snoozed>,
    pub path: Option<PathBuf>,
}

impl SnoozeState {
    /// The file as it is, as [Starts::read](native/overlay/collect/src/host/life.rs)
    /// reads one: a missing or a bad one is no snooze.
    pub fn load(path: PathBuf, fl: Flavour) -> SnoozeState {
        let chats = fsx::read_json(&path, fl)
            .and_then(|v| serde_json::from_value::<CiMap<Snoozed>>(v).ok())
            .unwrap_or_default();
        SnoozeState {
            chats,
            path: Some(path),
        }
    }

    /// `sid` snoozed until `until` (epoch ms), in the state `was`; any
    /// earlier snooze of it replaced. A failed save comes back.
    pub fn add(&mut self, sid: &str, title: &str, until: i64, was: &str) -> Option<String> {
        self.chats.remove(sid);
        self.chats.insert(
            sid,
            Snoozed {
                until,
                was: was.to_string(),
                title: title.to_string(),
            },
        );
        self.save()
    }

    /// `sid` woken; saved only where it was snoozed.
    pub fn remove(&mut self, sid: &str) -> Option<String> {
        self.chats.remove(sid)?;
        self.save()
    }

    /// Whether a row is hidden: any but a job row, of a snoozed chat.
    pub fn hides(&self, row: &crate::types::Row) -> bool {
        !self.chats.is_empty()
            && to_ps_string(row.get("kind")) != "job"
            && self.chats.contains_key(&to_ps_string(row.get("sessionId")))
    }

    /// `header.snoozed`: `[{sessionId, title, until}]`, the soonest first.
    pub fn header(&self) -> Value {
        let mut l: Vec<(&str, &Snoozed)> = self.chats.iter().collect();
        l.sort_by_key(|(_, s)| s.until);
        Value::Array(
            l.into_iter()
                .map(|(sid, s)| json!({ "sessionId": sid, "title": s.title, "until": s.until }))
                .collect(),
        )
    }

    /// The file, written aside and swapped in ([fsx::save_text]); nothing
    /// where there is no path. `CiMap` has no `Serialize`: the object is
    /// made by hand.
    fn save(&self) -> Option<String> {
        let path = self.path.as_ref()?;
        let obj: serde_json::Map<String, Value> = self
            .chats
            .iter()
            .filter_map(|(k, s)| Some((k.to_string(), serde_json::to_value(s).ok()?)))
            .collect();
        serde_json::to_string_pretty(&Value::Object(obj))
            .map_err(|e| e.to_string())
            .and_then(|t| fsx::save_text(path, &t).map_err(|e| e.to_string()))
            .err()
            .map(|e| format!("snooze: {e}"))
    }
}

/// When a snooze of `word` ends, epoch ms: `1h` and `4h` from `now`;
/// `tomorrow` the next calendar day at 08:00 local, whatever the hour is,
/// after midnight too. None for any other word.
pub fn until_of(word: &str, now: Instant, zone: Zone) -> Option<i64> {
    let hours = |h: i64| Some((now + Duration::hours(h)).timestamp_millis());
    match word {
        "1h" => hours(1),
        "4h" => hours(4),
        "tomorrow" => {
            let day = zone.wall(now).date().succ_opt()?;
            Some(ms_of_wall(&day.and_hms_opt(MORNING_HOUR, 0, 0)?, zone))
        }
        _ => None,
    }
}

/// A chat's wake, and why: for the log.
fn wake_of(s: &Snoozed, now: &str, now_ms: i64) -> Option<&'static str> {
    let waiting = |t: &str| t.eq_ignore_ascii_case("waiting");
    let busy = |t: &str| t.eq_ignore_ascii_case("busy");
    if s.until <= now_ms {
        Some("its time is up")
    } else if waiting(now) && !waiting(&s.was) {
        Some("it waits on you")
    } else if (busy(&s.was) || waiting(&s.was)) && now.eq_ignore_ascii_case("idle") {
        // [update_unread](native/overlay/collect/src/unread.rs)'s own rule,
        // so a busy spell shorter than one pass still counts
        Some("its turn ended")
    } else {
        None
    }
}

/// One pass's waking, over the states [update_unread](native/overlay/collect/src/unread.rs)
/// just wrote (`states`: sid to `waiting`, `busy` or `idle`; a chat not live
/// has none): a chat whose time is up, that starts to wait from not waiting,
/// or that goes from busy or waiting to idle, is woken. The others take the
/// state seen. Saved once, only if something changed. Going from not live
/// to busy wakes nothing. The log lines come back.
pub fn step(st: &mut SnoozeState, states: &CiMap<String>, now_ms: i64) -> Vec<String> {
    let mut lines = Vec::new();
    let mut changed = false;
    let sids: Vec<String> = st.chats.keys().map(str::to_string).collect();
    for sid in sids {
        let now = states.get(&sid).map_or("", String::as_str);
        let Some(s) = st.chats.get_mut(&sid) else {
            continue;
        };
        if let Some(why) = wake_of(s, now, now_ms) {
            let short: String = sid.chars().take(8).collect();
            lines.push(format!("snooze: {short} woke, {why}"));
            st.chats.remove(&sid);
            changed = true;
        } else if s.was != now {
            s.was = now.to_string();
            changed = true;
        }
    }
    if changed {
        lines.extend(st.save());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, TimeZone, Utc};

    fn kst() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
    }

    /// local KST wall time as an instant
    fn at(d: u32, h: u32, m: u32) -> Instant {
        Utc.with_ymd_and_hms(2026, 11, d, h, m, 0).unwrap() - Duration::hours(9)
    }

    fn ms(i: Instant) -> i64 {
        i.timestamp_millis()
    }

    fn states(l: &[(&str, &str)]) -> CiMap<String> {
        l.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn one(until: i64, was: &str) -> SnoozeState {
        let mut st = SnoozeState::default();
        st.add("abcdef0123456789", "Fix it", until, was);
        st
    }

    #[test]
    fn tomorrow_is_the_next_calendar_days_8_oclock_at_any_hour() {
        let z = kst();
        // 10:00, 03:00 and just past midnight: always the next day's 08:00
        for (h, m) in [(10, 0), (3, 0), (0, 30), (23, 59)] {
            assert_eq!(until_of("tomorrow", at(5, h, m), z), Some(ms(at(6, 8, 0))));
        }
        assert_eq!(until_of("1h", at(5, 10, 0), z), Some(ms(at(5, 11, 0))));
        assert_eq!(until_of("4h", at(5, 10, 0), z), Some(ms(at(5, 14, 0))));
        for bad in ["", "2h", "60", "Tomorrow", "1H", "tomorrow "] {
            assert_eq!(until_of(bad, at(5, 10, 0), z), None, "{bad}");
        }
    }

    #[test]
    fn tomorrow_across_a_zone_change_is_8_oclock_on_the_other_side() {
        // the clocks go back at 2026-11-01 09:00 UTC in a US Pacific zone
        let z = Zone::Change {
            at: Utc.with_ymd_and_hms(2026, 11, 1, 9, 0, 0).unwrap(),
            before: FixedOffset::west_opt(7 * 3600).unwrap(),
            after: FixedOffset::west_opt(8 * 3600).unwrap(),
        };
        // 2026-10-31 22:00 local (PDT) -> 2026-11-01 08:00 local (PST) = 16:00 UTC
        let now = Utc.with_ymd_and_hms(2026, 11, 1, 5, 0, 0).unwrap();
        assert_eq!(
            until_of("tomorrow", now, z),
            Some(ms(Utc.with_ymd_and_hms(2026, 11, 1, 16, 0, 0).unwrap()))
        );
        // 2026-11-01 10:00 local (PST) -> 11-02 08:00 local = 16:00 UTC
        let now = Utc.with_ymd_and_hms(2026, 11, 1, 18, 0, 0).unwrap();
        assert_eq!(
            until_of("tomorrow", now, z),
            Some(ms(Utc.with_ymd_and_hms(2026, 11, 2, 16, 0, 0).unwrap()))
        );
    }

    #[test]
    fn a_chat_wakes_once_it_waits_or_ends_a_turn_not_in_the_state_it_was_snoozed_in() {
        let far = i64::MAX;
        // snoozed busy: busy again sleeps on, idle wakes
        let mut st = one(far, "busy");
        assert!(step(&mut st, &states(&[("abcdef0123456789", "busy")]), 0).is_empty());
        assert_eq!(st.chats.len(), 1);
        let l = step(&mut st, &states(&[("ABCDEF0123456789", "idle")]), 0);
        assert!(st.chats.is_empty());
        assert_eq!(l, ["snooze: abcdef01 woke, its turn ended"]);
        // snoozed idle: waiting wakes, busy sleeps on and then idle wakes
        let mut st = one(far, "idle");
        step(&mut st, &states(&[("abcdef0123456789", "busy")]), 0);
        assert_eq!(st.chats.get("abcdef0123456789").unwrap().was, "busy");
        step(&mut st, &states(&[("abcdef0123456789", "idle")]), 0);
        assert!(st.chats.is_empty());
        let mut st = one(far, "idle");
        step(&mut st, &states(&[("abcdef0123456789", "waiting")]), 0);
        assert!(st.chats.is_empty());
        // snoozed waiting: still waiting sleeps on, idle wakes
        let mut st = one(far, "waiting");
        step(&mut st, &states(&[("abcdef0123456789", "waiting")]), 0);
        assert_eq!(st.chats.len(), 1);
        step(&mut st, &states(&[("abcdef0123456789", "idle")]), 0);
        assert!(st.chats.is_empty());
        // not live to busy wakes nothing; a chat not live keeps its sleep
        let mut st = one(far, "");
        step(&mut st, &states(&[("abcdef0123456789", "busy")]), 0);
        assert_eq!(st.chats.len(), 1);
        step(&mut st, &states(&[]), 0);
        assert_eq!(st.chats.get("abcdef0123456789").unwrap().was, "");
    }

    #[test]
    fn a_snooze_ends_at_its_time() {
        let mut st = one(1_000, "idle");
        assert!(step(&mut st, &states(&[]), 999).is_empty());
        assert_eq!(st.chats.len(), 1);
        let l = step(&mut st, &states(&[]), 1_000);
        assert!(st.chats.is_empty());
        assert_eq!(l, ["snooze: abcdef01 woke, its time is up"]);
    }

    #[test]
    fn the_file_reads_back_as_saved_and_a_bad_one_is_none() {
        let dir = std::env::temp_dir().join(format!("snooze-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("data").join("overlay-snooze.json");
        let mut st = SnoozeState::load(path.clone(), Flavour::Desktop);
        assert!(st.chats.is_empty());
        assert_eq!(st.add("b-sid", "Later", 9_000, "busy"), None);
        assert_eq!(st.add("a-sid", "Soon", 5_000, "idle"), None);
        // a second snooze of the same chat replaces the first
        assert_eq!(st.add("B-SID", "Later 2", 9_500, "idle"), None);
        let back = SnoozeState::load(path.clone(), Flavour::Desktop);
        assert_eq!(back.chats.len(), 2);
        assert_eq!(
            back.chats.get("b-sid"),
            Some(&Snoozed {
                until: 9_500,
                was: "idle".into(),
                title: "Later 2".into()
            })
        );
        assert_eq!(
            back.header(),
            json!([
                { "sessionId": "a-sid", "title": "Soon", "until": 5_000 },
                { "sessionId": "B-SID", "title": "Later 2", "until": 9_500 },
            ])
        );
        assert_eq!(st.remove("nobody"), None);
        assert_eq!(st.remove("a-sid"), None);
        assert_eq!(
            SnoozeState::load(path.clone(), Flavour::Desktop)
                .chats
                .len(),
            1
        );
        // bad files read as none
        for bad in ["not json", "[1]", "{\"x\": 3}", ""] {
            std::fs::write(&path, bad).unwrap();
            assert!(
                SnoozeState::load(path.clone(), Flavour::Desktop)
                    .chats
                    .is_empty()
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_job_row_is_never_hidden() {
        let st = one(i64::MAX, "idle");
        let row = |v: Value| v.as_object().unwrap().clone();
        let sid = "ABCDEF0123456789";
        assert!(st.hides(&row(json!({ "kind": "session", "sessionId": sid }))));
        assert!(st.hides(&row(json!({ "kind": "cutoff", "sessionId": sid }))));
        assert!(!st.hides(&row(json!({ "kind": "job", "sessionId": sid }))));
        assert!(!st.hides(&row(json!({ "kind": "session", "sessionId": "other" }))));
        assert!(!st.hides(&row(json!({ "kind": "session" }))));
    }
}
