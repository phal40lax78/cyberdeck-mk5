//! The alert footer, and the usage readers it stands on (spec 4.3): the
//! phone alert's last line, "Claude 5h 42% (2h10m), week 18% (3d4h) · 3
//! working, 1 waiting".
//!
//! This is the footer's text and the usage it reads.
//! What the overlay's collector reads too is chatq-core's
//! ([chatq_core::usage]): Claude's utilisation, the block of `.claude.json`
//! that caches it and the walk back through a Codex rollout. Here are the
//! rest - the overlay's live figures, which rollouts are walked, and the one
//! rule from a window to its text. Every reader is a `Result` that its
//! caller swallows, so that one failing costs only its own:
//! an `Err` is where PowerShell throws (a `[double]` of text, a date out of
//! range), and drops that one entry.
//!
//! What only a person reads, so unit tests written from the PowerShell pin
//! it (spec D11). chatqlist's usage line ([Footer::list_usage]) is made here
//! too, over the same windows.

use crate::look::DOT;
use chatq_core::blockscan::{
    self, from_ms, jsonl_files, ps_double, ps_int32, ps_int64, read_tail, record_time,
};
use chatq_core::board::{self, Block};
use chatq_core::codexrpc::Window;
use chatq_core::culture::Culture;
use chatq_core::fsx::read_json;
use chatq_core::jobs::get_jobs;
use chatq_core::json::{eq_str, get, ps_return, to_ps_string, truthy};
use chatq_core::pace;
use chatq_core::paths::{Paths, folder_key, join};
use chatq_core::phoneboard::overlay_fresh;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::usage::{codex_snapshot, from_utilization, utilization_block};
use chrono::Duration;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The tail read for a rollout: the last 256 KiB.
const TAIL: u64 = 262_144;

/// One usage window.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageWindow {
    pub label: String,
    pub resets_at: Option<Instant>,
    /// 0 once the reset has passed
    pub percent: f64,
    pub limited: bool,
}

/// One provider's usage line: its parts (`5h 42%`) and when the
/// figure was read, which decides whether a live one replaces an older one.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageEntry {
    /// `Claude`, `Codex`, `Copilot` or `Antigravity`
    pub provider: &'static str,
    pub parts: Vec<String>,
    /// the numbers behind each part, in the order of `parts`
    pub windows: Vec<UsageWindow>,
    /// `AsOfAt`
    pub at: Option<Instant>,
}

/// The time left: `3d4h`, `2h10m`, `25m`, up to the
/// next minute; None once `until` has passed.
fn time_left(until: Instant, now: Instant) -> Option<String> {
    let ms = (until - now).num_milliseconds();
    if ms <= 0 {
        return None;
    }
    let m = (ms + 59_999) / 60_000;
    let (d, h, m) = (m / 1440, m / 60 % 24, m % 60);
    Some(if d > 0 {
        format!("{d}d{h}h")
    } else if h > 0 {
        format!("{h}h{m}m")
    } else {
        format!("{m}m")
    })
}

/// The window labels `blocks` hold
/// limited for `provider`, on any of its lanes.
fn limited_labels(blocks: &[(String, Block)], provider: &str) -> Vec<&'static str> {
    let held = |kinds: &[&str]| {
        blocks.iter().any(|(lane, b)| {
            let name = lane.split('|').next().unwrap_or_default();
            b.until.is_some()
                && name.eq_ignore_ascii_case(provider)
                && kinds.iter().any(|k| eq_str(Some(&b.kind), k))
        })
    };
    let mut out = Vec::new();
    if held(&["five_hour", "session"]) {
        out.push("5h");
    }
    if held(&["seven_day", "weekly", "weekly_all"]) {
        out.push("week");
    }
    out
}

/// A part and the numbers behind it.
type Shaped = (String, UsageWindow);

/// A rollout's snapshot: its windows and the time of the record they are in.
type Snapshot = (Vec<Window>, Option<Instant>);

/// What the footer reads the world by. The environment's two variables are
/// data, so a test or another caller need not set them.
pub struct Footer<'a> {
    /// Where `overlay.json`, `state.json` and the queue are.
    pub paths: &'a Paths,
    /// `$HOME`
    pub user_home: &'a Path,
    /// `$env:CLAUDE_CONFIG_DIR`: where `.claude.json` is when set
    pub claude_config_dir: Option<&'a str>,
    /// `$env:CODEX_HOME`: the Codex home when set
    pub codex_home: Option<&'a str>,
    /// `Get-Date`
    pub now: Instant,
    pub zone: Zone,
    pub fl: Flavour,
    pub culture: &'a Culture,
}

/// `$x` as `@($x)` makes a list of it: an array's items, nothing for an
/// absent or null value, else the one value.
fn items(v: Option<&Value>) -> Vec<&Value> {
    match v {
        Some(Value::Array(a)) => a.iter().collect(),
        None | Some(Value::Null) => Vec::new(),
        Some(v) => vec![v],
    }
}

/// `[int][Math]::Round($x)`: banker's rounding, and an `[int]` that does not
/// fit throws.
fn round_int(f: f64) -> Result<i64, String> {
    let r = f.round_ties_even();
    if r < f64::from(i32::MIN) || r > f64::from(i32::MAX) {
        return Err(format!("cannot convert {r} to Int32"));
    }
    Ok(r as i64)
}

/// `$_.provider -eq <provider> -and $_.source -eq 'live' -and $_.at`: the
/// first such entry of the overlay's `header.usage`.
fn live_entry<'a>(overlay: Option<&'a Value>, provider: &str) -> Option<&'a Value> {
    items(get(get(overlay, "header"), "usage"))
        .into_iter()
        .find(|u| {
            truthy(Some(u))
                && eq_str(get(Some(u), "provider"), provider)
                && eq_str(get(Some(u), "source"), "live")
                && truthy(get(Some(u), "at"))
        })
}

/// A live window's `resetsAt`, when it has one, as `FromUnixTimeMilliseconds`
/// reads it; Err where that throws.
fn live_reset(w: &Value) -> Result<Option<Instant>, String> {
    let r = get(Some(w), "resetsAt");
    if !truthy(r) {
        return Ok(None);
    }
    from_ms(ps_int64(r)?).map(Some)
}

/// The `cachedUsageUtilization`
/// block of the `.claude.json` at `path`, parsed, or None (for one with no
/// `fetchedAtMs` too). Only that block is lifted out: the rest of the file
/// holds the account.
pub fn cached_utilization(path: &Path) -> Option<Value> {
    let bytes = std::fs::read(path).ok()?;
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let u = utilization_block(&String::from_utf8_lossy(bytes))?;
    truthy(get(Some(&u), "fetchedAtMs")).then_some(u)
}

impl Footer<'_> {
    /// A time's label: `HH:mm` (the culture's separator)
    /// when `d` is today, else `ddd HH:mm` invariant.
    fn clock_label(&self, d: Instant) -> String {
        let w = self.zone.wall(d);
        if w.date() == self.zone.wall(self.now).date() {
            self.culture.hh_mm(&w)
        } else {
            w.format("%a %H:%M").to_string()
        }
    }

    /// One window of any of the four sources as its part: `<label> 0%`
    /// once its reset has passed (the figure can be days old), else
    /// `<label> p%`: the window's text. The
    /// `, resets 13:00` its `Parts` give a full one is chatqlist's alone.
    /// Err where `[int]` of the percent throws.
    fn part(
        &self,
        label: &str,
        percent: f64,
        resets_at: Option<Instant>,
    ) -> Result<String, String> {
        if resets_at.is_some_and(|r| r <= self.now) {
            return Ok(format!("{label} 0%"));
        }
        Ok(format!("{label} {}%", round_int(percent)?))
    }

    /// [Footer::part] with the numbers behind it. `held` is the source's own
    /// `Limited`.
    fn window(
        &self,
        label: &str,
        percent: f64,
        resets_at: Option<Instant>,
        held: bool,
    ) -> Result<Shaped, String> {
        let text = self.part(label, percent, resets_at)?;
        let passed = resets_at.is_some_and(|r| r <= self.now);
        let percent = if passed { 0.0 } else { percent };
        let window = UsageWindow {
            label: label.to_string(),
            resets_at,
            percent,
            limited: percent >= 100.0 || (!passed && held),
        };
        Ok((text, window))
    }

    /// Codex's home: the set home, else `~/.codex`.
    fn codex_home_dir(&self) -> String {
        match self.codex_home.filter(|h| !h.is_empty()) {
            Some(h) => h.to_string(),
            None => join(&self.user_home.to_string_lossy(), ".codex"),
        }
    }

    /// overlay.json as read
    fn overlay(&self) -> Option<Value> {
        ps_return(read_json(&self.paths.overlay(), self.fl), self.fl)
    }

    /// The usage's Claude block over the cache `.claude.json` keeps,
    /// its windows read as [from_utilization] reads them for the panel.
    fn claude_cached(&self) -> Result<Option<UsageEntry>, String> {
        let path = match self.claude_config_dir.filter(|d| !d.is_empty()) {
            Some(d) => PathBuf::from(join(d, ".claude.json")),
            None => self.user_home.join(".claude.json"),
        };
        let Some(u) = cached_utilization(&path) else {
            return Ok(None);
        };
        let (parts, windows) = from_utilization(get(Some(&u), "utilization"), self.fl, self.zone)?
            .iter()
            .map(|w| self.window(&w.label, w.percent, w.resets_at, false))
            .collect::<Result<(Vec<_>, Vec<_>), String>>()?;
        if parts.is_empty() {
            return Ok(None);
        }
        let at = from_ms(ps_int64(get(Some(&u), "fetchedAtMs"))?)?;
        Ok(Some(UsageEntry {
            provider: "Claude",
            parts,
            windows,
            at: Some(at),
        }))
    }

    /// The parts of a live entry, either provider's: each of its windows
    /// that has a label, and each one's label and reset.
    fn live_parts(&self, lu: &Value) -> Result<(Vec<String>, Vec<UsageWindow>), String> {
        let mut parts = Vec::new();
        let mut windows = Vec::new();
        for w in items(get(Some(lu), "windows")) {
            if !truthy(Some(w)) || !truthy(get(Some(w), "label")) {
                continue;
            }
            let rs = live_reset(w)?;
            // a passed reset reads 0%: its percent is not looked at
            let pc = if rs.is_some_and(|r| r <= self.now) {
                0.0
            } else {
                ps_double(get(Some(w), "percent"))?
            };
            let label = to_ps_string(get(Some(w), "label"));
            let (part, window) = self.window(&label, pc, rs, truthy(get(Some(w), "limited")))?;
            parts.push(part);
            windows.push(window);
        }
        Ok((parts, windows))
    }

    /// The overlay's own answer for `provider`: `header.usage`'s first live
    /// entry of it.
    fn live(
        &self,
        overlay: Option<&Value>,
        provider: &'static str,
    ) -> Result<Option<UsageEntry>, String> {
        let Some(lu) = live_entry(overlay, provider) else {
            return Ok(None);
        };
        let (parts, windows) = self.live_parts(lu)?;
        if parts.is_empty() {
            return Ok(None);
        }
        let at = from_ms(ps_int64(get(Some(lu), "at"))?)?;
        Ok(Some(UsageEntry {
            provider,
            parts,
            windows,
            at: Some(at),
        }))
    }

    /// [codex_snapshot] of a rollout's tail, with the time of its record.
    fn snapshot(&self, text: &str) -> Result<Option<Snapshot>, String> {
        Ok(codex_snapshot(text)?.map(|(w, start)| (w, record_time(text, start, self.fl))))
    }

    /// The usage's Codex block over the newest rollout:
    /// the walk of the 10
    /// rollouts written last, the first with a snapshot winning.
    fn codex_rollout(&self) -> Result<Option<UsageEntry>, String> {
        let root = PathBuf::from(join(&self.codex_home_dir(), "sessions"));
        if !root.exists() {
            return Ok(None);
        }
        let mut files = jsonl_files(&root, true);
        files.sort_by_key(|f| std::cmp::Reverse(f.1));
        files.truncate(10);
        let mut found = None;
        for (f, _) in &files {
            let Some(t) = read_tail(f, TAIL) else {
                continue;
            };
            if let Some(s) = self.snapshot(&t)? {
                found = Some(s);
                break;
            }
        }
        let Some((windows, at)) = found else {
            return Ok(None);
        };
        let (parts, windows) = windows
            .iter()
            .map(|w| self.window(w.label, w.percent, w.resets_at, false))
            .collect::<Result<(Vec<_>, Vec<_>), String>>()?;
        if parts.is_empty() {
            return Ok(None);
        }
        Ok(Some(UsageEntry {
            provider: "Codex",
            parts,
            windows,
            at,
        }))
    }

    /// The overlay's live Codex figure, only when it asked under this home
    /// (it is a process of its own, with the `CODEX_HOME` of the shell that
    /// started it; another account's figure would be a wrong number, not an
    /// old one). One that names no home is never taken.
    fn codex_live(&self, overlay: Option<&Value>) -> Result<Option<UsageEntry>, String> {
        let Some(lu) = live_entry(overlay, "Codex") else {
            return Ok(None);
        };
        let mine = self.codex_home_dir();
        let theirs = to_ps_string(get(Some(lu), "home"));
        if mine.is_empty() || theirs.is_empty() || folder_key(&mine) != folder_key(&theirs) {
            return Ok(None);
        }
        let (parts, windows) = self.live_parts(lu)?;
        if parts.is_empty() {
            return Ok(None);
        }
        let at = from_ms(ps_int64(get(Some(lu), "at"))?)?;
        Ok(Some(UsageEntry {
            provider: "Codex",
            parts,
            windows,
            at: Some(at),
        }))
    }

    /// The usage's parts: Claude's from the cache
    /// `.claude.json` keeps, Codex's from the newest rollout, each replaced
    /// by the overlay's live answer where that is newer (or, for a Claude
    /// the cache lacks, put first), each reader on its own so one that
    /// fails costs only its entry. Copilot's and Antigravity's are the
    /// overlay's answer alone. In the panel's order.
    pub fn usage(&self) -> Vec<UsageEntry> {
        let mut out: Vec<UsageEntry> = Vec::new();
        let overlay = self.overlay();
        out.extend(self.claude_cached().ok().flatten());
        if let Some(live) = self.live(overlay.as_ref(), "Claude").ok().flatten() {
            match out.iter().position(|e| e.provider == "Claude") {
                None => out.insert(0, live),
                Some(i) if live.at > out[i].at => out[i] = live,
                Some(_) => {}
            }
        }
        out.extend(self.codex_rollout().ok().flatten());
        if let Some(live) = self.codex_live(overlay.as_ref()).ok().flatten() {
            match out.iter().position(|e| e.provider == "Codex") {
                None => out.push(live),
                // `-not $old.AsOfAt -or $at -gt $old.AsOfAt`: None is oldest
                Some(i) if live.at > out[i].at => out[i] = live,
                Some(_) => {}
            }
        }
        for p in ["Copilot", "Antigravity"] {
            out.extend(self.live(overlay.as_ref(), p).ok().flatten());
        }
        out
    }

    /// The chat counts' first branch: `(busy,
    /// waiting)` from `overlay.json` while it is fresh (`schema` 1, an `at`
    /// within 2 minutes either way, `counts`). None otherwise, and for any
    /// field that does not read: rebuilding the counts from
    /// the session registry is left out (D8).
    // Deferred: DEFERRED.md "The alert footer's counts without the overlay"
    pub fn counts(&self) -> Option<(i64, i64)> {
        let s = self.overlay()?;
        let null = Value::Null;
        let int = |v: Option<&Value>| ps_int32(v.unwrap_or(&null)).ok();
        let c = get(Some(&s), "counts");
        if !overlay_fresh(&s, self.now).ok()? || !truthy(c) {
            return None;
        }
        Some((int(get(c, "busy"))?, int(get(c, "waiting"))?))
    }

    /// The lanes the watcher holds, from
    /// its state.json, or a scan while it only listens and so learns nothing
    /// about limits. Whether a watcher runs is not asked: only one sends
    /// through here.
    fn blocks(&self) -> Vec<(String, Block)> {
        let state = read_json(&self.paths.state(), self.fl);
        if !truthy(get(state.as_ref(), "listening")) {
            return board::blocks(state.as_ref(), self.now, self.fl, self.zone);
        }
        let jobs = get_jobs(&self.paths.queue_dir(), self.fl, self.zone);
        let env = blockscan::Env {
            fl: self.fl,
            zone: self.zone,
            user_home: self.user_home,
        };
        blockscan::lanes(&jobs, self.now, &env).unwrap_or_default()
    }

    /// One provider's usage entry, the phone's Status and the
    /// footer alike: `"Claude 5h 42% (2h10m), week limited (3d4h), as of
    /// 09:00"`, with the time left until each reset that is known, `limited`
    /// for a window in `held`, and when the figure was read once that is 10
    /// minutes ago.
    fn entry(&self, u: &UsageEntry, held: &[&str]) -> String {
        let windows: Vec<String> = u
            .parts
            .iter()
            .zip(&u.windows)
            .map(|(p, w)| {
                let p = if held.contains(&w.label.as_str()) {
                    format!("{} limited", w.label)
                } else {
                    p.clone()
                };
                match w.resets_at.and_then(|r| time_left(r, self.now)) {
                    Some(left) => format!("{p} ({left})"),
                    None => p,
                }
            })
            .collect();
        let old = match u.at {
            Some(at) if self.now - at >= Duration::minutes(10) => {
                format!(", as of {}", self.clock_label(at))
            }
            _ => String::new(),
        };
        format!("{} {}{old}", u.provider, windows.join(", "))
    }

    /// chatqlist's usage line after its
    /// `usage`: each provider's windows, a full one with when it resets,
    /// `limited` for one `blocks` hold, the time left, when it runs out at
    /// the pace so far (not from a figure 10 minutes old), and when the
    /// figure was read. None where there is no figure.
    pub fn list_usage(&self, blocks: &[(String, Block)]) -> Option<String> {
        let all: Vec<String> = self
            .usage()
            .iter()
            .map(|u| self.list_entry(u, &limited_labels(blocks, u.provider)))
            .collect();
        (!all.is_empty()).then(|| all.join("  \u{00B7}  "))
    }

    fn list_entry(&self, u: &UsageEntry, held: &[&str]) -> String {
        let old =
            u.at.is_some_and(|at| self.now - at >= Duration::minutes(10));
        let ms = |t: Instant| t.timestamp_millis();
        let windows: Vec<String> = u
            .parts
            .iter()
            .zip(&u.windows)
            .map(|(text, w)| {
                let held = held.contains(&w.label.as_str());
                let full = w.resets_at.filter(|_| w.percent >= 100.0);
                let mut p = match full {
                    _ if held => format!("{} limited", w.label),
                    Some(r) => format!("{text}, resets {}", self.clock_label(r)),
                    None => text.clone(),
                };
                // the pace is the unchanged part's alone
                let plain = p == *text;
                if let Some(left) = w.resets_at.and_then(|r| time_left(r, self.now)) {
                    p = format!("{p} ({left})");
                }
                let out = match (w.resets_at, u.at) {
                    (Some(r), Some(at)) if plain && !old => {
                        pace::pace(&w.label, w.percent, w.limited, ms(r), ms(at), ms(self.now))
                            .and_then(|x| x.out)
                            .and_then(chrono::DateTime::from_timestamp_millis)
                    }
                    _ => None,
                };
                if let Some(out) = out {
                    let when = board::clock_time(out, self.now, self.zone);
                    p = format!("{p} - runs out ~{when}");
                }
                p
            })
            .collect();
        let as_of = u.at.map_or_else(String::new, |at| {
            let stale = if old { " - stale" } else { "" };
            format!(" (as of {}{stale})", self.clock_label(at))
        });
        let windows = windows.join(" \u{00B7} ");
        format!("{} {windows}{as_of}", u.provider)
    }

    /// The usage line of the phone's status report: every
    /// provider's [Footer::entry], one at 0% everywhere too, held by
    /// `blocks`, the lanes the report's status line was made of. None where
    /// there is no figure.
    pub fn status_usage(&self, blocks: &[(String, Block)]) -> Option<String> {
        let all: Vec<String> = self
            .usage()
            .iter()
            .map(|u| self.entry(u, &limited_labels(blocks, u.provider)))
            .collect();
        (!all.is_empty()).then(|| all.join(" \u{00B7} "))
    }

    /// The footer past its seam: the usage of
    /// each provider in use ([Footer::entry]; one at 0% everywhere with no
    /// limit held is left out), then `"3 working, 1 waiting"`, joined by the
    /// middle dot; None when neither has anything to say.
    pub fn text(&self) -> Option<String> {
        let mut parts = Vec::new();
        let blocks = self.blocks();
        for u in self.usage() {
            let held = limited_labels(&blocks, u.provider);
            if u.parts.iter().all(|p| p.ends_with(" 0%"))
                && !u.windows.iter().any(|w| held.contains(&w.label.as_str()))
            {
                continue;
            }
            parts.push(self.entry(&u, &held));
        }
        if let Some((busy, waiting)) = self.counts() {
            parts.push(if waiting != 0 {
                format!("{busy} working, {waiting} waiting")
            } else {
                format!("{busy} working")
            });
        }
        (!parts.is_empty()).then(|| parts.join(&format!(" {DOT} ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use serde_json::json;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::SystemTime;

    /// A folder per test, cleaned up on drop.
    struct Dir(PathBuf);

    impl Dir {
        fn new() -> Dir {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!(
                "chatq-send-footer-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&p).unwrap();
            Dir(p)
        }

        fn write(&self, name: &str, text: &str) -> PathBuf {
            let p = self.0.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, text).unwrap();
            p
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Thursday 2026-12-10 12:00 UTC, which is also the test zone's time.
    fn now() -> Instant {
        Utc.with_ymd_and_hms(2026, 12, 10, 12, 0, 0).unwrap()
    }

    fn at(h: u32, m: u32) -> Instant {
        Utc.with_ymd_and_hms(2026, 12, 10, h, m, 0).unwrap()
    }

    fn ms(t: Instant) -> i64 {
        t.timestamp_millis()
    }

    fn footer<'a>(home: &'a Dir, data: &'a Path, c: &'a Culture) -> Footer<'a> {
        // one folder as data and home, as these tests write their files
        let mut paths = Paths::new("");
        paths.data = data.to_string_lossy().into_owned();
        paths.queue = join(&paths.data, "queue");
        Footer {
            // leaked: a few in one test run
            paths: Box::leak(Box::new(paths)),
            user_home: &home.0,
            claude_config_dir: None,
            codex_home: None,
            now: now(),
            zone: Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap()),
            fl: Flavour::Desktop,
            culture: c,
        }
    }

    /// `.claude.json` as Claude Code writes it: the account around the block.
    fn claude_json(home: &Dir, fetched: Instant, limits: Value) {
        let body = json!({
            "oauthAccount": { "emailAddress": "x@y.z" },
            "cachedUsageUtilization": {
                "fetchedAtMs": ms(fetched),
                "utilization": { "limits": limits }
            },
            "after": 1
        });
        home.write(".claude.json", &body.to_string());
    }

    fn rollout(home: &Dir, name: &str, lines: &[String], mtime_s: u64) {
        let p = home.write(
            &format!(".codex/sessions/2026/12/{name}.jsonl"),
            &lines.join("\n"),
        );
        let f = fs::File::options().write(true).open(p).unwrap();
        f.set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(mtime_s))
            .unwrap();
    }

    /// A token_count record: primary 5 h at `p5`, secondary a week at `pw`,
    /// both resetting at `reset5` and `reset_w` (epoch seconds).
    fn token_count(stamp: &str, p5: f64, reset5: i64, pw: f64, reset_w: i64) -> String {
        format!(
            r#"{{"timestamp":"{stamp}","type":"event_msg","payload":{{"type":"token_count","rate_limits":{{"primary":{{"used_percent":{p5},"window_minutes":300,"resets_at":{reset5}}},"secondary":{{"used_percent":{pw},"window_minutes":10080,"resets_at":{reset_w}}}}}}}}}"#
        )
    }

    #[test]
    fn claude_cached_names_each_limit_as_it_is_used() {
        let home = Dir::new();
        let c = Culture::invariant();
        claude_json(
            &home,
            at(11, 55),
            json!([
                { "kind": "session", "percent": 41.6, "resets_at": "2026-12-10T15:00:00Z" },
                { "kind": "Weekly_All", "percent": 18, "resets_at": "2026-12-14T00:00:00Z" },
                { "kind": "weekly_scoped", "percent": 5, "scope": { "model": { "display_name": "Opus" } } },
                { "kind": "weekly_scoped", "percent": 7, "scope": { "model": {} } },
                // unused scoped, and a kind with no scope: left out
                { "kind": "weekly_scoped", "percent": 0, "scope": { "model": { "display_name": "Sonnet" } } },
                { "kind": "extra", "percent": 50 },
                null
            ]),
        );
        let f = footer(&home, &home.0, &c);
        let u = f.usage();
        assert_eq!(u.len(), 1);
        assert_eq!(u[0].provider, "Claude");
        // a scoped limit whose model has no name is left out, as the panel's
        assert_eq!(u[0].parts, ["5h 42%", "week 18%", "Opus week 5%"]);
        assert_eq!(u[0].at, Some(at(11, 55)));
        assert_eq!(
            f.text().as_deref(),
            Some("Claude 5h 42% (3h0m), week 18% (3d12h), Opus week 5%")
        );
    }

    #[test]
    fn percent_rounds_to_even() {
        let home = Dir::new();
        let c = Culture::invariant();
        claude_json(
            &home,
            at(11, 0),
            json!([
                { "kind": "five_hour", "percent": 2.5 },
                { "kind": "seven_day", "percent": 3.5 }
            ]),
        );
        assert_eq!(
            footer(&home, &home.0, &c).usage()[0].parts,
            ["5h 2%", "week 4%"]
        );
    }

    #[test]
    fn a_stale_cache_reads_zero_for_a_reset_that_has_passed() {
        let home = Dir::new();
        let c = Culture::invariant();
        claude_json(
            &home,
            at(3, 0),
            json!([
                { "kind": "session", "percent": 90, "resets_at": "2026-12-10T08:00:00Z" },
                { "kind": "weekly", "percent": 60, "resets_at": "2026-12-12T00:00:00Z" }
            ]),
        );
        let f = footer(&home, &home.0, &c);
        assert_eq!(f.usage()[0].parts, ["5h 0%", "week 60%"]);
        // the passed window is 0, but the week still counts: Claude is in use
        assert_eq!(
            f.text().as_deref(),
            Some("Claude 5h 0%, week 60% (1d12h), as of 03:00")
        );
        // every window empty: the provider is not in use and goes unsaid
        claude_json(
            &home,
            at(3, 0),
            json!([{ "kind": "session", "percent": 90, "resets_at": "2026-12-10T08:00:00Z" }]),
        );
        assert_eq!(f.usage()[0].parts, ["5h 0%"]);
        assert_eq!(f.text(), None);
    }

    #[test]
    fn an_absent_or_unreadable_cache_gives_no_entry() {
        let home = Dir::new();
        let c = Culture::invariant();
        let f = footer(&home, &home.0, &c);
        assert!(f.usage().is_empty());
        assert_eq!(f.text(), None);
        // no fetchedAtMs
        home.write(
            ".claude.json",
            r#"{"cachedUsageUtilization":{"utilization":{"limits":[{"kind":"session","percent":9}]}}}"#,
        );
        assert!(f.usage().is_empty());
        // no block at all, and one that is not JSON
        home.write(".claude.json", r#"{"other":1}"#);
        assert!(f.usage().is_empty());
        home.write(".claude.json", "cachedUsageUtilization {{ not json");
        assert!(f.usage().is_empty());
        // a percent that is no number throws in PowerShell: no Claude entry
        claude_json(
            &home,
            at(11, 0),
            json!([{ "kind": "session", "percent": "lots" }]),
        );
        assert!(f.usage().is_empty());
    }

    #[test]
    fn the_older_cache_shape_is_read_where_there_is_no_limits() {
        let home = Dir::new();
        let c = Culture::invariant();
        let body = json!({ "cachedUsageUtilization": {
            "fetchedAtMs": ms(at(11, 0)),
            "utilization": {
                "five_hour": { "utilization": 41.6, "resets_at": "2026-12-10T15:00:00Z" },
                "seven_day": { "utilization": 18 }
            }
        } });
        home.write(".claude.json", &body.to_string());
        assert_eq!(
            footer(&home, &home.0, &c).usage()[0].parts,
            ["5h 42%", "week 18%"]
        );
    }

    #[test]
    fn a_full_claude_window_reads_100_and_the_time_left() {
        let home = Dir::new();
        let c = Culture::invariant();
        claude_json(
            &home,
            at(11, 0),
            json!([
                { "kind": "session", "percent": 100, "resets_at": "2026-12-10T15:30:00Z" },
                { "kind": "weekly", "percent": 101, "resets_at": "2026-12-11T08:00:00Z" },
                // full with no reset to name, and not quite full
                { "kind": "weekly_scoped", "percent": 100, "scope": { "model": { "display_name": "Opus" } } },
                { "kind": "weekly_scoped", "percent": 99.6, "resets_at": "2026-12-11T08:00:00Z",
                  "scope": { "model": { "display_name": "Sonnet" } } }
            ]),
        );
        let f = footer(&home, &home.0, &c);
        assert_eq!(
            f.usage()[0].parts,
            ["5h 100%", "week 101%", "Opus week 100%", "Sonnet week 100%"]
        );
        assert_eq!(
            f.text().as_deref(),
            Some(
                "Claude 5h 100% (3h30m), week 101% (20h0m), Opus week 100%, Sonnet week 100% (20h0m), as of 11:00"
            )
        );
        // the live figure says it the same way
        home.write(
            "overlay.json",
            &live_json(
                json!([{ "provider": "Claude", "source": "live", "at": ms(at(11, 30)),
                "windows": [{ "label": "5h", "percent": 100, "resetsAt": ms(at(16, 45)) }] }]),
            ),
        );
        assert_eq!(f.usage()[0].parts, ["5h 100%"]);
        assert_eq!(
            f.text().as_deref(),
            Some("Claude 5h 100% (4h45m), as of 11:30")
        );
    }

    #[test]
    fn a_figure_says_when_it_was_read_from_10_minutes_on() {
        let home = Dir::new();
        let c = Culture::invariant();
        let f = footer(&home, &home.0, &c);
        let limits = json!([{ "kind": "session", "percent": 42 }]);
        claude_json(&home, at(11, 51), limits.clone());
        assert_eq!(f.text().as_deref(), Some("Claude 5h 42%"));
        claude_json(&home, at(11, 50), limits.clone());
        assert_eq!(f.text().as_deref(), Some("Claude 5h 42%, as of 11:50"));
        claude_json(&home, at(11, 50) - Duration::days(1), limits);
        assert_eq!(f.text().as_deref(), Some("Claude 5h 42%, as of Wed 11:50"));
    }

    #[test]
    fn a_window_the_queue_waits_out_reads_limited() {
        let home = Dir::new();
        let c = Culture::invariant();
        let f = footer(&home, &home.0, &c);
        let limits = |p5: i64, pw: i64| {
            json!([
                { "kind": "session", "percent": p5, "resets_at": "2026-12-10T14:10:00Z" },
                { "kind": "weekly_all", "percent": pw },
                { "kind": "weekly_scoped", "percent": 5, "scope": { "model": { "display_name": "Opus" } } }
            ])
        };
        let state = |blocked: Value| {
            home.write("state.json", &json!({ "blocked": blocked }).to_string());
        };
        let block = |until: &str, kind: &str| json!({ "until": until, "type": kind, "source": "transcript" });
        claude_json(&home, now(), limits(40, 18));
        state(json!({ "claude": block("2026-12-10T14:10:00Z", "five_hour") }));
        assert_eq!(
            f.text().as_deref(),
            Some("Claude 5h limited (2h10m), week 18%, Opus week 5%")
        );
        // another account's lane counts, a model's own week does not
        state(json!({ "claude|C:\\two": block("2026-12-12T00:00:00Z", "weekly_all") }));
        assert_eq!(
            f.text().as_deref(),
            Some("Claude 5h 40% (2h10m), week limited, Opus week 5%")
        );
        // one that ended, and another provider's
        state(json!({
            "claude": block("2026-12-10T11:00:00Z", "five_hour"),
            "codex": block("2026-12-10T14:00:00Z", "five_hour")
        }));
        assert_eq!(
            f.text().as_deref(),
            Some("Claude 5h 40% (2h10m), week 18%, Opus week 5%")
        );
        // 0% everywhere, read before the limit: in use all the same
        claude_json(&home, now(), json!([{ "kind": "session", "percent": 0 }]));
        assert_eq!(f.text(), None);
        state(json!({ "claude": block("2026-12-10T14:10:00Z", "five_hour") }));
        assert_eq!(f.text().as_deref(), Some("Claude 5h limited"));
    }

    #[test]
    fn time_left_is_up_to_the_next_minute() {
        let left = |s: i64| time_left(now() + Duration::seconds(s), now());
        assert_eq!(left(0), None);
        assert_eq!(left(-60), None);
        assert_eq!(left(1).as_deref(), Some("1m"));
        assert_eq!(left(25 * 60).as_deref(), Some("25m"));
        assert_eq!(left(59 * 60 + 1).as_deref(), Some("1h0m"));
        assert_eq!(left(130 * 60).as_deref(), Some("2h10m"));
        assert_eq!(left(76 * 3600).as_deref(), Some("3d4h"));
    }

    #[test]
    fn a_live_claude_window_past_its_reset_reads_zero() {
        let home = Dir::new();
        let c = Culture::invariant();
        home.write(
            "overlay.json",
            &live_json(
                json!([{ "provider": "Claude", "source": "live", "at": ms(at(8, 0)),
                "windows": [
                    { "label": "5h", "percent": 100, "resetsAt": ms(at(12, 0)) },
                    { "label": "week", "percent": 30, "resetsAt": ms(at(13, 0)) },
                    // a passed one's percent is not looked at
                    { "label": "month", "percent": "?", "resetsAt": ms(at(9, 0)) }
                ] }]),
            ),
        );
        let f = footer(&home, &home.0, &c);
        assert_eq!(f.usage()[0].parts, ["5h 0%", "week 30%", "month 0%"]);
    }

    #[test]
    fn only_a_window_truly_full_says_its_reset_and_reads_limited() {
        let home = Dir::new();
        let c = Culture::invariant();
        claude_json(
            &home,
            at(11, 0),
            json!([
                { "kind": "session", "percent": 100, "resets_at": "2026-12-10T15:30:00Z" },
                { "kind": "weekly_all", "percent": 99.6, "resets_at": "2026-12-10T15:30:00Z" },
                { "kind": "weekly_scoped", "percent": 90, "resets_at": "2026-12-10T08:00:00Z",
                  "scope": { "model": { "display_name": "Opus" } } }
            ]),
        );
        let f = footer(&home, &home.0, &c);
        let limited: Vec<bool> = f.usage()[0].windows.iter().map(|w| w.limited).collect();
        assert_eq!(limited, [true, false, false]);
        let line = f.list_usage(&[]).unwrap();
        assert!(line.contains("5h 100%, resets 15:30 (3h30m)"), "{line}");
        assert!(line.contains("week 100% (3h30m)"), "{line}");
        assert!(line.contains("Opus week 0%"), "{line}");
        assert_eq!(line.matches("resets").count(), 1, "{line}");
        // live: a passed one is not limited whatever it says, and the
        // overlay's own flag stands below 100
        home.write(
            "overlay.json",
            &live_json(
                json!([{ "provider": "Claude", "source": "live", "at": ms(at(11, 58)),
                "windows": [
                    { "label": "5h", "percent": 100, "limited": true, "resetsAt": ms(at(11, 0)) },
                    { "label": "week", "percent": 100, "resetsAt": ms(at(15, 30)) },
                    { "label": "Opus week", "percent": 40, "limited": true, "resetsAt": ms(at(15, 30)) }
                ] }]),
            ),
        );
        let got: Vec<(f64, bool)> = f.usage()[0]
            .windows
            .iter()
            .map(|w| (w.percent, w.limited))
            .collect();
        assert_eq!(got, [(0.0, false), (100.0, true), (40.0, true)]);
        let line = f.list_usage(&[]).unwrap();
        assert!(line.contains("week 100%, resets 15:30"), "{line}");
    }

    #[test]
    fn claude_config_dir_moves_the_cache() {
        let home = Dir::new();
        let other = Dir::new();
        let c = Culture::invariant();
        claude_json(
            &other,
            at(11, 0),
            json!([{ "kind": "session", "percent": 12 }]),
        );
        let mut f = footer(&home, &home.0, &c);
        assert!(f.usage().is_empty());
        let dir = other.0.to_string_lossy().into_owned();
        f.claude_config_dir = Some(&dir);
        assert_eq!(f.usage()[0].parts, ["5h 12%"]);
    }

    fn live_json(entries: Value) -> String {
        json!({ "schema": 1, "header": { "usage": entries } }).to_string()
    }

    #[test]
    fn the_newer_live_claude_figure_replaces_the_cache() {
        let home = Dir::new();
        let c = Culture::invariant();
        claude_json(
            &home,
            at(11, 0),
            json!([{ "kind": "session", "percent": 37 }]),
        );
        let live = |when: Instant, p: i64| {
            live_json(json!([
                { "provider": "Codex", "source": "live", "at": ms(when), "windows": [] },
                { "provider": "Claude", "source": "live", "at": ms(when),
                  "windows": [{ "label": "5h", "percent": p }, { "label": "week", "percent": 20.4 }, { "percent": 5 }] }
            ]))
        };
        let f = footer(&home, &home.0, &c);
        // newer: replaces, with only the windows that have a label
        home.write("overlay.json", &live(at(11, 30), 62));
        let u = f.usage();
        assert_eq!(u.len(), 1);
        assert_eq!(u[0].parts, ["5h 62%", "week 20%"]);
        // older than the cache: the cache stays
        home.write("overlay.json", &live(at(10, 0), 62));
        assert_eq!(f.usage()[0].parts, ["5h 37%"]);
        // no cache: the live one is first, ahead of Codex
        fs::remove_file(home.0.join(".claude.json")).unwrap();
        rollout(
            &home,
            "a",
            &[token_count(
                "2026-12-10T10:00:00Z",
                10.0,
                at(15, 0).timestamp(),
                5.0,
                at(15, 0).timestamp() + 86_400,
            )],
            1000,
        );
        let u = f.usage();
        assert_eq!(
            u.iter().map(|e| e.provider).collect::<Vec<_>>(),
            ["Claude", "Codex"]
        );
        assert_eq!(u[0].parts, ["5h 62%", "week 20%"]);
    }

    #[test]
    fn a_live_claude_window_that_does_not_read_costs_the_entry() {
        let home = Dir::new();
        let c = Culture::invariant();
        let f = footer(&home, &home.0, &c);
        for bad in [
            json!({ "label": "5h", "percent": "x" }),
            json!({ "label": "5h", "percent": 4, "resetsAt": "soon" }),
        ] {
            home.write(
                "overlay.json",
                &live_json(json!([{ "provider": "claude", "source": "LIVE", "at": ms(now()), "windows": [bad] }])),
            );
            assert!(f.usage().is_empty());
        }
        // case-blind on provider and source, and an entry with no `at` is not live
        home.write(
            "overlay.json",
            &live_json(json!([
                { "provider": "Claude", "source": "live", "windows": [{ "label": "5h", "percent": 9 }] },
                { "provider": "claude", "source": "LIVE", "at": ms(now()), "windows": [{ "label": "5h", "percent": 4 }] }
            ])),
        );
        assert_eq!(f.usage()[0].parts, ["5h 4%"]);
    }

    #[test]
    fn codex_reads_the_newest_rollout_with_a_snapshot() {
        let home = Dir::new();
        let c = Culture::invariant();
        let soon = at(15, 30).timestamp();
        let tomorrow = Utc
            .with_ymd_and_hms(2026, 12, 11, 8, 0, 0)
            .unwrap()
            .timestamp();
        let gone = at(9, 0).timestamp();
        // the older rollout has the snapshot the newer one lacks (its only
        // rate_limits has no window), and its last line is half written
        rollout(
            &home,
            "old",
            &[
                token_count("2026-12-10T08:00:00.500Z", 99.0, soon, 3.0, tomorrow),
                token_count("2026-12-10T10:00:00Z", 30.0, soon, 100.0, tomorrow),
                r#"{"timestamp":"2026-12-10T11:00:00Z","payload":{"rate_limits":{"primary":{"used_pe"#.into(),
            ],
            1000,
        );
        rollout(
            &home,
            "new",
            &[r#"{"timestamp":"2026-12-10T11:30:00Z","payload":{"rate_limits":{"primary":null}}}"#.into()],
            2000,
        );
        let f = footer(&home, &home.0, &c);
        let u = f.usage();
        assert_eq!(u.len(), 1);
        assert_eq!(u[0].provider, "Codex");
        assert_eq!(u[0].parts, ["5h 30%", "week 100%"]);
        assert_eq!(
            u[0].at,
            Some(Utc.with_ymd_and_hms(2026, 12, 10, 10, 0, 0).unwrap())
        );
        // a window whose reset passed is 0%; when it was read has the
        // culture's separator
        rollout(
            &home,
            "newest",
            &[token_count("2026-12-10T11:00:00Z", 100.0, soon, 40.0, gone)],
            3000,
        );
        let mut dotted = Culture::invariant();
        dotted.time_sep = ".".into();
        let d = footer(&home, &home.0, &dotted);
        assert_eq!(d.usage()[0].parts, ["5h 100%", "week 0%"]);
        assert_eq!(
            d.text().as_deref(),
            Some("Codex 5h 100% (3h30m), week 0%, as of 11.00")
        );
        // CODEX_HOME moves the walk
        let other = Dir::new();
        let mut g = footer(&home, &home.0, &c);
        let dir = other.0.to_string_lossy().into_owned();
        g.codex_home = Some(&dir);
        assert!(g.usage().is_empty());
    }

    #[test]
    fn a_codex_record_without_a_timestamp_has_no_time() {
        let home = Dir::new();
        let c = Culture::invariant();
        rollout(
            &home,
            "x",
            &[r#"{"payload":{"rate_limits":{"primary":{"used_percent":4,"window_minutes":300}}}}"#.into()],
            1000,
        );
        let u = footer(&home, &home.0, &c).usage();
        assert_eq!(u[0].parts, ["5h 4%"]);
        assert_eq!(u[0].at, None);
    }

    #[test]
    fn a_live_codex_figure_counts_only_for_this_home() {
        let home = Dir::new();
        let c = Culture::invariant();
        let codex = home.0.join(".codex");
        rollout(
            &home,
            "r",
            &[token_count(
                "2026-12-10T10:00:00Z",
                10.0,
                at(15, 0).timestamp(),
                5.0,
                at(15, 0).timestamp() + 86_400,
            )],
            1000,
        );
        let live = |home_dir: &str, when: Instant| {
            live_json(json!([{
                "provider": "Codex", "source": "live", "at": ms(when), "home": home_dir,
                "windows": [
                    { "label": "5h", "percent": 100, "resetsAt": ms(at(16, 45)) },
                    { "label": "week", "percent": 8, "resetsAt": ms(at(9, 0)) },
                    { "label": "month", "percent": 3.5 }
                ]
            }]))
        };
        let f = footer(&home, &home.0, &c);
        // another home, or a case and slash variant of this one
        home.write("overlay.json", &live("C:\\elsewhere", at(11, 30)));
        assert_eq!(f.usage()[0].parts, ["5h 10%", "week 5%"]);
        let mine = codex.to_string_lossy().to_uppercase();
        home.write(
            "overlay.json",
            &live(&format!("{mine}{}", std::path::MAIN_SEPARATOR), at(11, 30)),
        );
        if cfg!(windows) {
            assert_eq!(f.usage()[0].parts, ["5h 100%", "week 0%", "month 4%"]);
        }
        // a home of its own naming, older than the rollout: the rollout stays
        home.write("overlay.json", &live(&codex.to_string_lossy(), at(9, 30)));
        assert_eq!(f.usage()[0].parts, ["5h 10%", "week 5%"]);
        // newer: replaces it
        home.write("overlay.json", &live(&codex.to_string_lossy(), at(10, 30)));
        assert_eq!(f.usage()[0].parts, ["5h 100%", "week 0%", "month 4%"]);
        // a figure that names no home is never taken
        home.write("overlay.json", &live("", at(11, 30)));
        assert_eq!(f.usage()[0].parts, ["5h 10%", "week 5%"]);
    }

    #[test]
    fn a_live_codex_figure_stands_alone_when_there_is_no_rollout() {
        let home = Dir::new();
        let c = Culture::invariant();
        home.write(
            "overlay.json",
            &live_json(json!([{
                "provider": "Codex", "source": "live", "at": ms(at(11, 0)),
                "home": home.0.join(".codex").to_string_lossy(),
                "windows": [{ "label": "5h", "percent": 22 }]
            }])),
        );
        let u = footer(&home, &home.0, &c).usage();
        assert_eq!(u.len(), 1);
        assert_eq!(u[0].parts, ["5h 22%"]);
    }

    #[test]
    fn copilot_and_antigravity_are_the_overlays_answer() {
        let home = Dir::new();
        let c = Culture::invariant();
        let f = footer(&home, &home.0, &c);
        let live = |agy: i64| {
            live_json(json!([
                { "provider": "Antigravity", "source": "live", "at": ms(at(11, 40)),
                  "windows": [{ "label": "week", "percent": agy, "resetsAt": ms(at(14, 10)) }] },
                { "provider": "Copilot", "source": "live", "at": ms(at(11, 55)),
                  "windows": [{ "label": "chat", "percent": 0 }, { "label": "code", "percent": 7 }] }
            ]))
        };
        home.write("overlay.json", &live(12));
        assert_eq!(
            f.text().as_deref(),
            Some("Copilot chat 0%, code 7% \u{B7} Antigravity week 12% (2h10m), as of 11:40")
        );
        // the queue waits out agy's week; a provider at 0% goes unsaid
        home.write("overlay.json", &live(0));
        assert_eq!(f.text().as_deref(), Some("Copilot chat 0%, code 7%"));
        home.write(
            "state.json",
            r#"{"blocked":{"antigravity":{"until":"2026-12-10T14:10:00Z","type":"weekly","source":"usage"}}}"#,
        );
        assert_eq!(
            f.text().as_deref(),
            Some("Copilot chat 0%, code 7% \u{B7} Antigravity week limited (2h10m), as of 11:40")
        );
    }

    fn counts_json(schema: i64, at_ms: i64) -> String {
        json!({ "schema": schema, "at": at_ms, "counts": { "busy": 3, "waiting": 1 } }).to_string()
    }

    #[test]
    fn counts_come_from_a_fresh_overlay_only() {
        let home = Dir::new();
        let c = Culture::invariant();
        let f = footer(&home, &home.0, &c);
        // no overlay (D8: the rebuild from the registry is left out)
        assert_eq!(f.counts(), None);
        home.write("overlay.json", &counts_json(1, ms(now())));
        assert_eq!(f.counts(), Some((3, 1)));
        // within 2 minutes either side; at 2 it is stale
        home.write("overlay.json", &counts_json(1, ms(now()) - 119_000));
        assert_eq!(f.counts(), Some((3, 1)));
        home.write("overlay.json", &counts_json(1, ms(now()) + 119_000));
        assert_eq!(f.counts(), Some((3, 1)));
        home.write("overlay.json", &counts_json(1, ms(now()) - 120_000));
        assert_eq!(f.counts(), None);
        home.write("overlay.json", &counts_json(2, ms(now())));
        assert_eq!(f.counts(), None);
        // no at, no counts, a count that is no number
        home.write("overlay.json", r#"{"schema":1,"counts":{"busy":1}}"#);
        assert_eq!(f.counts(), None);
        home.write(
            "overlay.json",
            &format!(r#"{{"schema":1,"at":{}}}"#, ms(now())),
        );
        assert_eq!(f.counts(), None);
        home.write(
            "overlay.json",
            &format!(
                r#"{{"schema":1,"at":{},"counts":{{"busy":"many"}}}}"#,
                ms(now())
            ),
        );
        assert_eq!(f.counts(), None);
        // a missing count is 0, as `[int]$null`
        home.write(
            "overlay.json",
            &format!(r#"{{"schema":1,"at":{},"counts":{{"busy":2}}}}"#, ms(now())),
        );
        assert_eq!(f.counts(), Some((2, 0)));
    }

    #[test]
    fn the_footer_joins_usage_and_counts_with_the_middle_dot() {
        let home = Dir::new();
        let c = Culture::invariant();
        let f = footer(&home, &home.0, &c);
        assert_eq!(f.text(), None);
        claude_json(
            &home,
            at(11, 0),
            json!([
                { "kind": "session", "percent": 42 },
                { "kind": "weekly", "percent": 18 }
            ]),
        );
        assert_eq!(
            f.text().as_deref(),
            Some("Claude 5h 42%, week 18%, as of 11:00")
        );
        home.write("overlay.json", &counts_json(1, ms(now())));
        assert_eq!(
            f.text().as_deref(),
            Some("Claude 5h 42%, week 18%, as of 11:00 \u{B7} 3 working, 1 waiting")
        );
        // counts alone, with none waiting
        fs::remove_file(home.0.join(".claude.json")).unwrap();
        home.write(
            "overlay.json",
            &format!(
                r#"{{"schema":1,"at":{},"counts":{{"busy":2,"waiting":0}}}}"#,
                ms(now())
            ),
        );
        assert_eq!(f.text().as_deref(), Some("2 working"));
        // Codex after Claude, a provider at 0% left out
        rollout(
            &home,
            "r",
            &[token_count(
                "2026-12-10T10:00:00Z",
                0.0,
                at(15, 0).timestamp(),
                0.0,
                at(15, 0).timestamp(),
            )],
            1000,
        );
        assert_eq!(f.text().as_deref(), Some("2 working"));
        rollout(
            &home,
            "r2",
            &[token_count(
                "2026-12-10T10:00:00Z",
                12.0,
                at(15, 0).timestamp(),
                0.0,
                at(15, 0).timestamp(),
            )],
            2000,
        );
        assert_eq!(
            f.text().as_deref(),
            Some("Codex 5h 12% (3h0m), week 0% (3h0m), as of 10:00 \u{B7} 2 working")
        );
    }
}
