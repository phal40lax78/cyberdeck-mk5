//! Reload asks: the pending reloads read from the host files, the Reloads
//! block of the cycle (the 2 s read, ReloadAnswered's and ReloadSeen's
//! 30 s), the header's `reload`, its text and the reload notes. Vector:
//! native/vectors/overlay-unread.json (kinds `hostfiles` and `reloads`).
//!
//! ReloadAnswered is set by the host when its `reload-answer` verb has
//! answered an ask.

use crate::tabs::{HostFile, HostFilesCache, due, items, read_host_files};
use crate::types::{CiMap, Pass, ReloadAsk, Seams};
use chatq_core::json::{get, to_ps_string, truthy};
use chatq_core::time::{Flavour, Zone};
use chrono::{NaiveDateTime, TimeDelta};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// `$Ctx.Reloads`, `ReloadsAt`, `ReloadAnswered`, `ReloadSeen`, and the
/// reload-pending file cache.
#[derive(Clone, Debug, Default)]
pub struct ReloadState {
    /// `$Ctx.Reloads`: every window's ask, as last read
    pub reloads: Vec<ReloadAsk>,
    /// `ReloadsAt`
    pub at: Option<NaiveDateTime>,
    /// `ReloadAnswered`: `"<pid>:<id>"` to when it was answered here
    pub answered: CiMap<NaiveDateTime>,
    /// `ReloadSeen`: `"<pid>:<id>"` to when a pass first had it
    pub seen: CiMap<NaiveDateTime>,
    pub files: HostFilesCache,
    /// the cycle's `$reloads`: the asks the header shows this pass
    pub shown: Vec<ReloadAsk>,
    /// the last read's files PowerShell would have removed, for the log
    pub would_remove: Vec<PathBuf>,
}

/// The files read: one entry a window,
/// its newest ask with an id, and how many it has.
pub fn asks_of(files: &[HostFile]) -> Vec<ReloadAsk> {
    let mut out = Vec::new();
    for h in files {
        let r = Some(&h.data);
        // the asks of this file that are there and have an id
        let asks: Vec<&Value> = match get(r, "asks") {
            None => Vec::new(),
            v => items(v),
        }
        .into_iter()
        .filter(|a| truthy(Some(a)) && truthy(get(Some(a), "id")))
        .collect();
        let Some(last) = asks.last() else {
            continue;
        };
        let s = |k: &str| to_ps_string(get(Some(last), k));
        out.push(ReloadAsk {
            pid: h.host_pid as i32,
            window: to_ps_string(get(r, "window")),
            id: s("id"),
            state: s("state"),
            say: s("say"),
            text: s("text"),
            count: asks.len() as i32,
        });
    }
    out
}

/// The pending reloads read from `dir`: the asks, or what it throws; and the
/// files it would have removed.
pub fn read_reload_pending(
    dir: &Path,
    files: &mut HostFilesCache,
    wall_now: NaiveDateTime,
    fl: Flavour,
    zone: Zone,
    seams: &Seams,
) -> (Result<Vec<ReloadAsk>, String>, Vec<PathBuf>) {
    let r = read_host_files(dir, files, wall_now, fl, zone, seams);
    match r.error {
        Some(e) => (Err(e), r.would_remove),
        None => (Ok(asks_of(&r.files)), r.would_remove),
    }
}

/// The cycle's Reloads block at `now`, `read` standing for
/// [read_reload_pending] when the 2 s are up: leaves the asks to show in
/// `st.shown`. Some(`reload-pending: <message>`) where the read failed,
/// which the cycle logs (never `$err`).
pub fn select_reloads(
    st: &mut ReloadState,
    now: NaiveDateTime,
    read: impl FnOnce(&mut HostFilesCache) -> (Result<Vec<ReloadAsk>, String>, Vec<PathBuf>),
) -> Option<String> {
    let mut log = None;
    if due(st.at, now) {
        st.at = Some(now);
        let (r, gone) = read(&mut st.files);
        st.would_remove = gone;
        match r {
            Ok(v) => st.reloads = v,
            Err(m) => {
                st.reloads.clear();
                log = Some(format!("reload-pending: {m}"));
            }
        }
    }
    let thirty = TimeDelta::seconds(30);
    st.answered.retain(|_, t| now - *t < thirty);
    let asked: Vec<String> = st.reloads.iter().map(key).collect();
    let asked_set: CiMap<()> = asked.iter().map(|k| (k.clone(), ())).collect();
    st.seen.retain(|k, _| asked_set.contains_key(k));
    for k in &asked {
        if st.seen.get(k).is_none_or(|t| *t > now) {
            st.seen.insert(k.clone(), now);
        }
    }
    st.shown = st
        .reloads
        .iter()
        .filter(|r| {
            let k = key(r);
            !st.answered.contains_key(&k) && st.seen.get(&k).is_some_and(|t| now - *t < thirty)
        })
        .cloned()
        .collect();
    log
}

/// `"$($_.pid):$($_.id)"`
fn key(r: &ReloadAsk) -> String {
    format!("{}:{}", r.pid, r.id)
}

/// The cycle's Reloads block over `dir`, read as the host's PowerShell
/// `fl` reads it in `zone`; the asks to show are left in `st.shown`.
pub fn header_reloads(
    st: &mut ReloadState,
    dir: &Path,
    pass: &Pass,
    fl: Flavour,
    zone: Zone,
    seams: &Seams,
) -> Option<String> {
    let wall = pass.wall;
    select_reloads(st, wall, |files| {
        read_reload_pending(dir, files, wall, fl, zone, seams)
    })
}

/// The header's `reload`: always a list, keys in the cycle's order.
pub fn reload_json(asks: &[ReloadAsk]) -> Value {
    Value::Array(
        asks.iter()
            .map(|r| {
                json!({ "pid": r.pid, "window": r.window, "id": r.id, "state": r.state,
                        "say": r.say, "text": r.text, "count": r.count })
            })
            .collect(),
    )
}

/// The header's `reload` as the cycle writes it: [reload_json]'s items, each
/// with `seenAt`, the epoch ms of `ReloadSeen["<pid>:<id>"]` (null if none),
/// which the panel's status box counts its 30 s from.
pub fn reload_json_seen(asks: &[ReloadAsk], seen: &CiMap<NaiveDateTime>, zone: Zone) -> Value {
    let mut v = reload_json(asks);
    if let Value::Array(items) = &mut v {
        for (item, r) in items.iter_mut().zip(asks) {
            let at = seen.get(&key(r)).map_or(Value::Null, |t| {
                Value::from(crate::types::ms_of_wall(t, zone))
            });
            item["seenAt"] = at;
        }
    }
    v
}

/// A reload ask's text: `"<window> needs a reload[ - <say>]"`.
pub fn reload_text(r: &ReloadAsk) -> String {
    let w = if r.window.is_empty() {
        "a VS Code window"
    } else {
        r.window.as_str()
    };
    let mut t = format!("{w} needs a reload");
    if !r.say.is_empty() {
        t.push_str(" - ");
        t.push_str(&r.say);
    }
    t
}

/// The reload notes: one `{text, tone: warn, kind: reload}`
/// a shown ask.
pub fn reload_notes(asks: &[ReloadAsk]) -> Vec<Value> {
    asks.iter()
        .map(|r| json!({ "text": reload_text(r), "tone": "warn", "kind": "reload" }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    /// header.reload carries `seenAt`, the epoch ms the ask was first seen:
    /// the status box counts its 30 s from it.
    #[test]
    fn the_headers_reload_carries_seen_at() {
        let zone = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
        let ask = |id: &str| ReloadAsk {
            pid: 7,
            id: id.into(),
            ..ReloadAsk::default()
        };
        let t = NaiveDateTime::parse_from_str("2026-03-01 09:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
        let mut seen = CiMap::default();
        seen.insert("7:r1", t);
        let v = reload_json_seen(&[ask("r1"), ask("r2")], &seen, zone);
        assert_eq!(v[0]["seenAt"], 1_772_323_200_000_i64);
        assert!(v[1]["seenAt"].is_null(), "no seen time, null");
        assert_eq!(v[0]["count"], 0, "the other fields as before");
        // the map reads a key in any case, as ReloadSeen does
        seen.insert("7:R2", t);
        assert!(reload_json_seen(&[ask("r2")], &seen, zone)[0]["seenAt"].is_number());
    }

    /// No data/reload-pending at all: nothing asked, and nothing said of it.
    #[test]
    fn no_pending_folder_is_no_asks_and_no_error() {
        let dir = std::env::temp_dir().join(format!("chatq-no-pending-{}", std::process::id()));
        assert!(!dir.exists());
        let mut st = ReloadState::default();
        let t = NaiveDateTime::parse_from_str("2026-03-01 09:00:00", "%Y-%m-%d %H:%M:%S").unwrap();
        let log = select_reloads(&mut st, t, |files| {
            let zone = Zone::Fixed(FixedOffset::east_opt(0).unwrap());
            let seams = Seams::real();
            read_reload_pending(&dir, files, t, Flavour::Core, zone, &seams)
        });
        assert_eq!(log, None);
        assert!(st.shown.is_empty() && st.would_remove.is_empty());
    }
}
