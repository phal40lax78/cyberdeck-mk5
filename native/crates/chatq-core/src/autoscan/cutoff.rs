//! The cut-off look of [Get-ChatqCutOffChats](src/queue.ps1) for the auto
//! scan: the chats the limit or a 529 stopped mid-task, among the transcripts
//! touched in the last hours, newest first. [scan_with] is the one walk, cache
//! and sort, which the overlay collector's `cutoff::scan` calls with its own
//! row (a title, a group, a read count); [scan] builds the row over this
//! crate's [crate::transcript::last_turn], with no title: the scan's callers
//! read the chat's own through [super::row::row_by_id] when they queue one.

use super::Env;
use super::read::{EPOCH_TICKS, instant_of_ticks, is_transcript_name, ps_sort, ticks_of};
use crate::autostreak;
use crate::fsx::list_dir;
use crate::json::ieq;
use crate::live::tail::read_chunk_in;
use crate::live::transcript::slug_in;
use crate::live::types::{CiMap, CiSet};
use crate::time::{Flavour, Instant, Zone};
use crate::transcript::{cwds, last_turn};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde::Deserialize;
use std::path::Path;

pub use crate::autostreak::cut_id;

/// A chat a limit or a 529 cut off, as `$Ctx.CutOff` holds it. The scan makes
/// it with the first nine fields (no title); the overlay's panel fills the
/// rest. Times are epoch ms. The one type of the overlay collector and of
/// chatqd's scan.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CutOff {
    /// `Id`: the session id
    #[serde(alias = "Id")]
    pub id: String,
    /// `Title`: the overlay's scan reads it; the watcher's leaves it empty
    #[serde(alias = "Title")]
    pub title: String,
    /// `Why`: `overloaded`, `restart`, or a limit's
    #[serde(alias = "Why")]
    pub why: String,
    /// `ResetsAt`
    #[serde(alias = "ResetsAt")]
    pub resets_at: Option<i64>,
    /// `At`
    #[serde(alias = "At")]
    pub at: Option<i64>,
    /// `Cwd`
    #[serde(alias = "Cwd")]
    pub cwd: String,
    /// `Path`
    #[serde(alias = "Path")]
    pub path: String,
    /// `Cause`: `oom`, `crash`, ... for a restart
    #[serde(alias = "Cause")]
    pub cause: String,
    /// `Group`: the project folder the transcript is in (the overlay's scan)
    #[serde(alias = "Group")]
    pub group: String,
    /// `LimitUuid`: the limit record's own uuid, which names this cut-off for
    /// good ([cut_key]); empty for an old record
    #[serde(alias = "LimitUuid")]
    pub limit_uuid: String,
    /// `At.ToUniversalTime().Ticks`: the time to 100 ns, which an old
    /// record's key without a uuid is made from ([cut_key]). None for a row
    /// that came as epoch ms (a step's, the snapshot's): the key is then made
    /// from the ms.
    #[serde(alias = "AtTicks")]
    pub at_ticks: Option<i64>,
    /// `Mid`: a restart's last message owes an answer
    #[serde(alias = "Mid")]
    pub mid: bool,
    /// `HostPid`: the extension host a restart's note is of
    #[serde(alias = "HostPid")]
    pub host_pid: i32,
    /// `Tasks`: the background work a restart's chat started and never saw
    /// end
    #[serde(alias = "Tasks")]
    pub tasks: Vec<RestartTask>,
}

/// One of a restart row's `Tasks`: `@{ Kind; Id; Note }`, each a string.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RestartTask {
    /// `Kind`: `workflow`, `agent`, `shell` or `task`
    #[serde(alias = "Kind")]
    pub kind: String,
    /// `Id`
    #[serde(alias = "Id")]
    pub id: String,
    /// `Note`: what it is, in words; empty for none
    #[serde(alias = "Note")]
    pub note: String,
}

/// `[DateTimeOffset]::FromUnixTimeMilliseconds($ms).LocalDateTime`. None
/// where chrono has no such instant.
pub fn wall_of_ms(ms: i64, zone: Zone) -> Option<NaiveDateTime> {
    DateTime::<Utc>::from_timestamp_millis(ms).map(|t| zone.wall(t))
}

/// What the cache keeps for one transcript: its `Sig` and the `Row` it made.
#[derive(Clone, Debug)]
pub struct Entry {
    pub sig: String,
    pub row: Option<CutOff>,
}

pub fn ticks_of_instant(t: Instant) -> i64 {
    EPOCH_TICKS + t.timestamp() * 10_000_000 + i64::from(t.timestamp_subsec_nanos() / 100)
}

/// [Get-ChatqCutOffChats](src/queue.ps1) with no jobs: the chats the limit
/// or a 529 stopped mid-task, among the transcripts touched in the last
/// `hours` hours before the wall time `now`, newest first. `skip` the ids
/// working now. A transcript is read again only once its length or time
/// moved (`cache`); what fell out of the window is forgotten - but not when
/// a read throws, which ends the scan with its message, the cache as it
/// stood (the PowerShell throw leaves the same).
pub fn scan(
    env: &Env,
    now: NaiveDateTime,
    hours: i64,
    skip: &CiSet,
    cache: &mut CiMap<Entry>,
) -> Result<Vec<CutOff>, String> {
    scan_with(
        env,
        now,
        hours,
        skip,
        cache,
        &mut |full, base, group, key| {
            let last = last_turn(full, env.fl, env.zone)?;
            Ok(last.filter(|l| l.limit || l.overloaded).map(|l| CutOff {
                id: base.to_string(),
                why: if l.limit { "limit" } else { "overloaded" }.into(),
                resets_at: l.resets_at.map(|t| t.timestamp_millis()),
                at: l.at.map(|t| t.timestamp_millis()),
                cwd: own_folder(full, group, l.cwd, env.fl),
                path: key.to_string(),
                cause: String::new(),
                limit_uuid: l.uuid,
                at_ticks: l.at.map(ticks_of_instant),
                ..CutOff::default()
            }))
        },
    )
}

/// [Get-ChatqOwnFolder](src/queue.ps1): the folder a chat is filed under,
/// where the record that cut it off names another. Claude Code writes the
/// shell's folder on each record, so one written after a `cd` names a
/// subfolder. Of the `cwd`s at the transcript's ends, the first whose slug is
/// the project folder's name `group`; `cwd` itself where none is.
pub fn own_folder(path: &Path, group: &str, cwd: Option<String>, fl: Flavour) -> String {
    let cwd = cwd.unwrap_or_default();
    let own = |c: &str| ieq(&slug_in(c, fl), group);
    if cwd.is_empty() || own(&cwd) {
        return cwd;
    }
    read_chunk_in(path, 262_144, fl)
        .and_then(|c| {
            cwds(&format!("{}\n{}", c.head, c.tail), fl)
                .into_iter()
                .find(|c| own(c))
        })
        .unwrap_or(cwd)
}

/// What [scan_with] asks of its caller for a transcript it must read again:
/// the full path, the session id, the project folder's name and the path as
/// the cache key. The row of a chat a limit or a 529 cut off, else None; Err
/// where the read throws.
pub type RowOf<'a> = dyn FnMut(&Path, &str, &str, &str) -> Result<Option<CutOff>, String> + 'a;

/// [scan] with the reading of one transcript left to `row_of`: the one walk,
/// cache and sort of the auto scan and of the overlay collector's look, which
/// differ in the row they build (the collector's has a title and a group, and
/// counts its reads).
pub fn scan_with(
    env: &Env,
    now: NaiveDateTime,
    hours: i64,
    skip: &CiSet,
    cache: &mut CiMap<Entry>,
    row_of: &mut RowOf<'_>,
) -> Result<Vec<CutOff>, String> {
    let root = env.claude_home.join("projects");
    if !root.exists() {
        return Ok(Vec::new());
    }
    let since = ticks_of_instant(env.zone.instant_of(&(now - Duration::hours(hours))));
    let mut seen = CiSet::new();
    let mut out: Vec<CutOff> = Vec::new();
    let dirs = list_dir(&root).unwrap_or_default();
    for d in dirs {
        let Ok(ft) = d.file_type() else { continue };
        if !(ft.is_dir() || (ft.is_symlink() && d.path().is_dir())) {
            continue;
        }
        let group = d.file_name().to_string_lossy().into_owned();
        let Ok(files) = list_dir(&d.path()) else {
            continue;
        };
        for f in files {
            let Ok(ft) = f.file_type() else { continue };
            if ft.is_dir() {
                continue;
            }
            let name = f.file_name().to_string_lossy().into_owned();
            if !is_transcript_name(&name) {
                continue;
            }
            let Ok(md) = f.metadata() else { continue };
            let ticks = md.modified().map(ticks_of).unwrap_or(0);
            let base = &name[..36];
            if ticks <= since || skip.contains_key(base) {
                continue;
            }
            let full = f.path();
            let key = full.to_string_lossy().into_owned();
            let sig = format!("{}|{ticks}", md.len());
            seen.insert(key.clone(), ());
            if let Some(e) = cache.get(&key)
                && e.sig == sig
            {
                out.extend(e.row.clone());
                continue;
            }
            let row = row_of(&full, base, &group, &key)?;
            cache.insert(
                key,
                Entry {
                    sig,
                    row: row.clone(),
                },
            );
            out.extend(row);
        }
    }
    cache.retain(|k, _| seen.contains_key(k));
    sort_newest(&mut out, env);
    Ok(out)
}

/// `Sort-Object At -Descending`: a null is the smallest. pwsh 7 keeps the
/// order of ties up to 16 rows (its introsort is an insertion sort there),
/// Windows PowerShell 5.1's quicksort never does.
fn sort_newest(out: &mut [CutOff], env: &Env) {
    sort_newest_by(out, |c| c.at, env.fl, env.zone);
}

/// [sort_newest] over anything that has an `At` (epoch ms): the overlay's
/// reset ask sorts its items, a row with its key and reset, the same way.
pub fn sort_newest_by<T: Clone>(
    out: &mut [T],
    at: impl Fn(&T) -> Option<i64>,
    fl: Flavour,
    zone: Zone,
) {
    let wall = |c: &T| at(c).and_then(|ms| wall_of_ms(ms, zone));
    if out.len() > 1 {
        ps_sort(out, fl, &|a, b| wall(b).cmp(&wall(a)));
    }
}

/// [Get-ChatqCutKey](src/queue.ps1): the chat and the limit record that
/// stopped it, else the time standing in for the record's uuid; None where
/// it would not make a file name. [autostreak::cut_key] over the time to
/// 100 ns where the scan made it, else the ms.
pub fn cut_key(c: &CutOff) -> Option<String> {
    let at = match c.at_ticks {
        Some(t) => instant_of_ticks(t),
        None => c.at.and_then(DateTime::<Utc>::from_timestamp_millis),
    };
    autostreak::cut_key(&c.id, &c.limit_uuid, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::{Flavour, Zone};

    #[test]
    fn a_key_is_the_id_and_the_limit_record_or_the_time() {
        let c = |id: &str, u: &str, at: Option<i64>| CutOff {
            id: id.into(),
            limit_uuid: u.into(),
            at,
            ..CutOff::default()
        };
        assert_eq!(cut_key(&c("a-b", "u-1", None)).as_deref(), Some("a-b_u-1"));
        assert_eq!(
            cut_key(&c("a", "", Some(0))).as_deref(),
            Some("a_621355968000000000")
        );
        assert_eq!(cut_key(&c("a", "", None)), None);
        assert_eq!(cut_key(&c("", "u", Some(0))), None);
        assert_eq!(cut_key(&c("a", "u u", None)), None);
        assert_eq!(cut_key(&c("a", "u\n", None)).as_deref(), Some("a_u\n"));
    }

    #[test]
    fn a_key_without_a_uuid_keeps_the_ticks_of_the_time() {
        let c = CutOff {
            id: "a".into(),
            at: Some(0),
            at_ticks: Some(621_355_968_001_234_567),
            ..CutOff::default()
        };
        assert_eq!(cut_key(&c).as_deref(), Some("a_621355968001234567"));
    }

    #[test]
    fn the_newest_sort_puts_a_null_last_and_keeps_up_to_16_ties_on_core() {
        let env = Env {
            fl: Flavour::Core,
            zone: Zone::Fixed(chrono::FixedOffset::east_opt(0).expect("an offset")),
            claude_home: Default::default(),
        };
        let cut = |n: u32, at: Option<i64>| CutOff {
            id: n.to_string(),
            at,
            ..CutOff::default()
        };
        let mut rows = vec![
            cut(0, Some(5_000)),
            cut(1, None),
            cut(2, Some(5_000)),
            cut(3, Some(1_000)),
            cut(4, Some(5_000)),
            cut(5, Some(9_000)),
        ];
        sort_newest(&mut rows, &env);
        let order: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(order, ["5", "0", "2", "4", "3", "1"]);
        let mut tied: Vec<CutOff> = (0..16).map(|n| cut(n, Some(7_000))).collect();
        sort_newest(&mut tied, &env);
        let order: Vec<u32> = tied
            .iter()
            .map(|r| r.id.parse().expect("a number"))
            .collect();
        assert_eq!(order, (0..16).collect::<Vec<u32>>());
    }
}
