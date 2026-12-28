//! data/usage-alerts.json: the usage heads-ups already sent, a key and a
//! time each, as [Use-ChatqUsageAlertState](src/phone-extras.ps1) keeps it.
//! A heads-up is claimed here before it is sent, by the watcher and by the
//! overlay, so a crash between the two loses one and never sends two.
//! Vector: native/vectors/usage-keys.json.

use crate::fsx;
use crate::json::{ieq, parse_tolerant_in};
use crate::paths::Paths;
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_utc};
use chrono::{DateTime, TimeDelta};
use serde_json::{Map, Value};
use std::fs;
use std::time::Duration;

/// How many keys the file keeps, the oldest going.
const KEEP: usize = 200;

/// `Open-ChatqLock`'s 3 s.
const LOCK_WAIT: Duration = Duration::from_secs(3);

/// The data folder, `Get-Date`, and the edition and zone the file is read in.
pub struct Ctx<'a> {
    pub paths: &'a Paths,
    pub now: Instant,
    pub fl: Flavour,
    pub zone: Zone,
}

/// One heads-up: it goes when `top` is not recorded, and every one of
/// `keys` not recorded is recorded with it.
pub struct Claim {
    pub top: String,
    pub keys: Vec<String>,
}

/// The file as [Get-ChatqUsageAlertState](src/phone-extras.ps1) keeps it in a
/// hashtable: key to time sent, keys compared case-blind, the first spelling
/// kept.
#[derive(Debug, Default)]
struct State(Vec<(String, Instant)>);

impl State {
    fn has(&self, key: &str) -> bool {
        self.0.iter().any(|(k, _)| ieq(k, key))
    }

    fn set(&mut self, key: &str, at: Instant) {
        match self.0.iter_mut().find(|(k, _)| ieq(k, key)) {
            Some((_, t)) => *t = at,
            None => self.0.push((key.to_string(), at)),
        }
    }
}

/// [Get-ChatqUsageAlertState](src/phone-extras.ps1): a missing file is empty,
/// so is one that cannot be read (it only keeps a heads-up from going twice,
/// and a file that wedged every heads-up for good would be worse than one
/// repeat), and a value that is no time is left out. pwsh 7 unrolls a list of
/// one.
fn read_state(cx: &Ctx) -> State {
    let mut st = State::default();
    let Ok(bytes) = fs::read(cx.paths.usage_alerts()) else {
        return st;
    };
    let Some(v) = parse_tolerant_in(&bytes, cx.fl).value else {
        return st;
    };
    let v = match &v {
        Value::Array(a) if cx.fl == Flavour::Core && a.len() == 1 => &a[0],
        v => v,
    };
    if let Some(m) = v.as_object() {
        for (k, v) in m {
            if let Some(at) = date_of_in(Some(v), cx.fl, cx.zone) {
                st.set(k, at);
            }
        }
    }
    st
}

/// [Save-ChatqUsageAlertState](src/phone-extras.ps1): pruned on every save: a
/// key whose reset passed more than a day ago, an `x` key (a window with no
/// reset time) 5 h after it went for a 5-hour window and 7 days for any
/// other, and anything past 200, the oldest going first (ties by key, which
/// PowerShell compares by culture; here ordinally, case-blind: only for more
/// than 200 keys sent in one instant).
fn save_state(cx: &Ctx, st: &State) -> Result<(), String> {
    let mut keep: Vec<&(String, Instant)> = Vec::new();
    for e in &st.0 {
        let (k, at) = (&e.0, e.1);
        let parts: Vec<&str> = k.split('|').collect();
        let last = parts[parts.len() - 1];
        if last.eq_ignore_ascii_case("x") {
            let label = if parts[0].eq_ignore_ascii_case("t") && parts.len() >= 6 {
                parts[parts.len() - 3]
            } else {
                ""
            };
            let life = if label.eq_ignore_ascii_case("5h") {
                TimeDelta::hours(5)
            } else {
                TimeDelta::days(7)
            };
            if at + life < cx.now {
                continue;
            }
        } else if !last.is_empty() && last.bytes().all(|b| b.is_ascii_digit()) {
            // `[DateTimeOffset]::FromUnixTimeSeconds([int64]$last * 60)` throws
            // past its range, and so fails the save
            let reset = last
                .parse::<i64>()
                .ok()
                .and_then(|m| m.checked_mul(60))
                .and_then(|s| DateTime::from_timestamp(s, 0))
                .ok_or_else(|| format!("usage-alerts.json: {k} is out of range"))?;
            if reset + TimeDelta::days(1) < cx.now {
                continue;
            }
        }
        keep.push(e);
    }
    keep.sort_by_key(|a| (a.1, a.0.to_lowercase()));
    let from = keep.len().saturating_sub(KEEP);
    let o: Map<String, Value> = keep[from..]
        .iter()
        .map(|(k, at)| (k.clone(), stamp_utc(*at).into()))
        .collect();
    // LF and 2 spaces, where PowerShell's writer made CRLF and 4; only
    // PowerShell reads this file, as JSON
    let text = serde_json::to_string_pretty(&o).map_err(|e| e.to_string())?;
    fsx::save_text(&cx.paths.usage_alerts(), &text).map_err(|e| e.to_string())
}

/// [Use-ChatqUsageAlertState](src/phone-extras.ps1) over the claims, in
/// order, under data/usage-alerts.lock and saved once: the overlay and the
/// watcher both write the file. Which of them go, in the same order; Err when
/// the lock cannot be had or the save fails, and then the caller sends
/// nothing and the next pass tries again.
pub fn claim_all(cx: &Ctx, claims: &[Claim]) -> Result<Vec<bool>, String> {
    let _held = fsx::lock_for(&cx.paths.usage_alerts_lock(), LOCK_WAIT)
        .ok_or_else(|| "data/usage-alerts.lock is held by another process".to_string())?;
    let mut st = read_state(cx);
    let go = claims
        .iter()
        .map(|c| {
            let go = !st.has(&c.top);
            if go {
                for k in &c.keys {
                    if !st.has(k) {
                        st.set(k, cx.now);
                    }
                }
            }
            go
        })
        .collect();
    save_state(cx, &st)?;
    Ok(go)
}
