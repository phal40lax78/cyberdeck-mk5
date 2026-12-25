//! A program growing fast: ports [Update-ChatOverlayLeaks](src/overlay-data.ps1).
//! Once a minute each process's bytes are kept, 15 minutes of them, and
//! held against the newest kept at least 10 minutes back. The listing is
//! [crate::memory]'s, shared with memory's top programs. Vector:
//! native/vectors/overlay-memory.json (kind `leaks`).
//!
//! A sample keeps `(pid, name id, bytes)` with names interned once, not
//! PowerShell's `"<pid>|<name>"` strings: 16 of them over a few hundred
//! processes stay near 100 KB.

use crate::memory::{GB, SumsState, Walk, process_sums, round1, within};
use crate::notes::leak_text;
use crate::types::{CiMap, fold};
use chrono::{NaiveDateTime, TimeDelta};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

/// Past this many names interned, the ones no sample holds are let go.
const NAMES_KEPT: usize = 2048;

/// One growing program, as the header's `leaks` carries it.
#[derive(Clone, Debug, PartialEq)]
pub struct Leak {
    /// `name`
    pub name: String,
    /// `grewGB`
    pub grew_gb: f64,
    /// `nowGB`
    pub now_gb: f64,
    /// `pid`: its process that grew the most
    pub pid: i32,
    /// `minutes`: since the sample it is held against
    pub minutes: i32,
}

impl Leak {
    /// One of the header's `leaks`, keys in its order.
    pub fn to_json(&self) -> Value {
        json!({ "name": self.name, "grewGB": self.grew_gb, "nowGB": self.now_gb,
                "pid": self.pid, "minutes": self.minutes })
    }
}

/// One of `$Ctx.LeakSamples`: `@{ At; Bytes = @{ "<pid>|<name>" = bytes } }`,
/// sorted by pid and name id.
#[derive(Clone, Debug)]
struct Sample {
    at: NaiveDateTime,
    bytes: Vec<(i32, u32, f64)>,
}

impl Sample {
    fn get(&self, pid: i32, id: u32) -> Option<f64> {
        self.bytes
            .binary_search_by(|&(p, n, _)| (p, n).cmp(&(pid, id)))
            .ok()
            .map(|i| self.bytes[i].2)
    }
}

/// `$Ctx.LeakAt`, `LeakSamples`, `Leaks`, `LeakToldAt`, `LeakNews`.
#[derive(Clone, Debug, Default)]
pub struct LeakState {
    /// `LeakAt`: the last look
    pub at: Option<NaiveDateTime>,
    samples: Vec<Sample>,
    /// folded name to its id in the samples
    names: HashMap<String, u32>,
    next: u32,
    /// `Leaks`: the growing programs, the most grown first
    pub leaks: Vec<Leak>,
    /// `LeakToldAt`: when each program was last said
    pub told_at: CiMap<NaiveDateTime>,
    /// `LeakNews`: for the host's tray to take
    pub news: Vec<Leak>,
}

impl LeakState {
    /// When each kept sample's listing was taken, oldest first.
    pub fn sample_times(&self) -> impl Iterator<Item = NaiveDateTime> + '_ {
        self.samples.iter().map(|s| s.at)
    }

    fn id_of(&mut self, name: &str) -> u32 {
        let next = &mut self.next;
        *self.names.entry(fold(name)).or_insert_with(|| {
            *next += 1;
            *next
        })
    }

    fn clear(&mut self) {
        self.samples.clear();
        self.leaks.clear();
    }

    fn prune_names(&mut self) {
        if self.names.len() <= NAMES_KEPT {
            return;
        }
        let used: HashSet<u32> = self
            .samples
            .iter()
            .flat_map(|s| s.bytes.iter().map(|b| b.1))
            .collect();
        self.names.retain(|_, id| used.contains(id));
    }
}

/// `TimeSpan.TotalMinutes`: ticks over a minute's.
fn total_minutes(d: TimeDelta) -> f64 {
    d.num_nanoseconds()
        .map_or(f64::MAX, |n| (n / 100) as f64 / 600_000_000.0)
}

/// Update-ChatOverlayLeaks at `now`, `gb` being `[double]` of config
/// overlay.leakGB: the programs with a process grown `gb` GB or more since
/// the newest sample at least 10 minutes back, the most grown first. A
/// process not in that sample does not count. `act` (a pass not -Peek)
/// says each once in 30 minutes, to `said` and the tray's news. An error is
/// the walk's: this minute's later passes then give the list as it was.
#[allow(clippy::too_many_arguments)]
pub fn update_leaks(
    st: &mut LeakState,
    sums: &mut SumsState,
    now: NaiveDateTime,
    gb: f64,
    act: bool,
    walk: Walk,
    said: &mut Vec<String>,
) -> Result<Vec<Leak>, String> {
    if gb <= 0.0 {
        st.clear();
        return Ok(Vec::new());
    }
    if !within(st.at, now, TimeDelta::seconds(60)) {
        st.at = Some(now);
        process_sums(sums, now, walk)?;
        match (&sums.sums, sums.at) {
            (Some(s), Some(at)) => {
                let mut cur = Vec::new();
                for (name, ps) in s.iter() {
                    let id = st.id_of(name);
                    for &(pid, b) in &ps.procs {
                        cur.push((pid, id, b, name));
                    }
                }
                let (ten, fifteen) = (TimeDelta::minutes(10), TimeDelta::minutes(15));
                st.samples.retain(|x| x.at <= at && at - x.at <= fifteen);
                let old = st.samples.iter().rposition(|x| at - x.at >= ten);
                let mut most: CiMap<(f64, f64, i32)> = CiMap::new();
                if let Some(o) = old.map(|i| &st.samples[i]) {
                    for &(pid, id, b, name) in &cur {
                        let Some(was) = o.get(pid, id) else {
                            continue;
                        };
                        let d = b - was;
                        if d < gb * GB || most.get(name).is_some_and(|m| m.0 >= d) {
                            continue;
                        }
                        most.insert(name, (d, b, pid));
                    }
                }
                let minutes = old.map_or(0, |i| {
                    total_minutes(at - st.samples[i].at).round_ties_even() as i32
                });
                let mut grow: Vec<Leak> = most
                    .iter()
                    .map(|(n, &(d, b, pid))| Leak {
                        name: n.to_string(),
                        grew_gb: round1(d / GB),
                        now_gb: round1(b / GB),
                        pid,
                        minutes,
                    })
                    .collect();
                grow.sort_by(|a, b| {
                    b.grew_gb
                        .partial_cmp(&a.grew_gb)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                if st.samples.last().is_none_or(|x| x.at < at) {
                    let mut bytes: Vec<(i32, u32, f64)> =
                        cur.iter().map(|&(p, n, b, _)| (p, n, b)).collect();
                    bytes.sort_by_key(|&(p, n, _)| (p, n));
                    st.samples.push(Sample { at, bytes });
                }
                st.leaks = grow;
                st.prune_names();
            }
            _ => st.clear(),
        }
    }
    if act {
        let thirty = TimeDelta::minutes(30);
        st.told_at.retain(|_, t| *t <= now && now - *t < thirty);
        for l in &st.leaks {
            if st.told_at.contains_key(&l.name) {
                continue;
            }
            st.told_at.insert(l.name.clone(), now);
            said.push(leak_text(&l.to_json()));
            st.news.push(l.clone());
        }
    }
    Ok(st.leaks.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::ProcBytes;

    #[test]
    fn names_no_sample_holds_are_let_go() {
        let mut st = LeakState::default();
        let mut sums = SumsState::default();
        let mut said = Vec::new();
        let t0 = NaiveDateTime::default();
        for i in 0..(NAMES_KEPT as i64 + 10) {
            let walk = || -> Result<Option<Vec<ProcBytes>>, String> {
                Ok(Some(vec![ProcBytes {
                    pid: 1,
                    name: format!("p{i}"),
                    bytes: 1.0,
                }]))
            };
            let now = t0 + TimeDelta::minutes(i);
            update_leaks(&mut st, &mut sums, now, 2.0, true, &walk, &mut said).unwrap();
        }
        assert!(st.names.len() <= NAMES_KEPT, "{}", st.names.len());
        assert_eq!(st.samples.len(), 16);
        let held: HashSet<u32> = st.samples.iter().map(|s| s.bytes[0].1).collect();
        assert!(held.iter().all(|id| st.names.values().any(|v| v == id)));
    }
}
