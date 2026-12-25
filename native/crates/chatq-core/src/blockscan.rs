//! The scan for a lane's limit in the files the CLIs leave: ports
//! [Get-ChatqClaudeBlock](src/queue.ps1), [Read-ChatqUsageCache](src/queue.ps1),
//! [Get-ChatqCodexBlock](src/queue.ps1), [Get-ChatqAgyBlock](src/queue.ps1)
//! and [Get-ChatqHomeDir](src/queue.ps1), and the scan
//! [Get-ChatqBlocks](src/alerts.ps1) makes with them ([lanes]),
//! with the readers they stand on (`Read-ChatqTail`, `Read-ChatqJsonObjectAt`)
//! and the casts PowerShell makes of what it reads. Moved here from the
//! overlay's collector, which calls them as the probe's block
//! fallback does. Pinned by native/vectors/overlay-jobs.json (through
//! Get-ChatqBlocks), the `blocks` set of native/vectors/probe.json and, for
//! the agy one, native/vectors/reserve.json.
//!
//! The conversions say `Err` where PowerShell's `[int64]`, `[int]`,
//! `[double]` and `FromUnixTimeSeconds` throw, so a reader says `Err` where
//! its PowerShell twin throws. Their text forms differ from
//! [crate::jobs]'s `ps_int` (no `0x` hex, no `,` separators): the CLIs write
//! these fields as JSON numbers.

use crate::board::Block;
use crate::codexrpc;
use crate::jobs::{lane, state_in};
use crate::json::{self, eq_str, ieq, to_ps_string, truthy};
use crate::live::types::CiMap;
use crate::paths::join;
use crate::provider::Cli;
use crate::reserve;
use crate::state::Blocked;
use crate::time::{Flavour, Instant, Zone, date_of_in, parse_text};
use crate::usage::utilization_block;
use chrono::{DateTime, Duration, TimeZone, Utc};
use regex::Regex;
use serde_json::Value;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::SystemTime;

/// What a scan reads the world by: how a stamp with no zone is read, the
/// zone, and `$HOME`, which [home_dir] uses whatever the configured Claude
/// or Codex home says.
#[derive(Clone, Copy, Debug)]
pub struct Env<'a> {
    pub fl: Flavour,
    pub zone: Zone,
    pub user_home: &'a Path,
}

/// `$script:ChatqWideLimits`: the limits that stop every chat.
const WIDE_LIMITS: [&str; 5] = ["five_hour", "seven_day", "session", "weekly_all", "weekly"];

/// What a tail read takes of a transcript or a rollout.
const TAIL: u64 = 262_144;

/// `$j.<name>`
fn prop<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    json::get(Some(v), name)
}

/// `[string]$j.<name>`
fn str_of(v: &Value, name: &str) -> String {
    to_ps_string(prop(v, name))
}

fn instant_of(t: SystemTime) -> Instant {
    DateTime::<Utc>::from(t)
}

/// Get-ChatqHomeDir of a Claude or Codex job: the job's home, else `$HOME`'s,
/// never the configured Claude or Codex home. Its callers name one of the
/// two; [provider_home] is the one that answers for any provider.
pub fn home_dir(provider: &str, over: &str, user_home: &Path) -> String {
    provider_home(provider, over, user_home)
        .unwrap_or_else(|| join(&user_home.to_string_lossy(), ".claude"))
}

/// Get-ChatqHomeDir: the job's home, else `$HOME`'s for Claude or Codex.
/// Antigravity has no config-dir env and any other provider no home chatq
/// knows: None, never the Claude one it once fell to.
pub fn provider_home(provider: &str, over: &str, user_home: &Path) -> Option<String> {
    if !over.is_empty() {
        return Some(over.to_string());
    }
    let name = match provider {
        p if p.eq_ignore_ascii_case("codex") => ".codex",
        p if p.eq_ignore_ascii_case("claude") => ".claude",
        _ => return None,
    };
    Some(join(&user_home.to_string_lossy(), name))
}

/// A limit the scan keeps: its reset, its type and when its record was
/// written.
fn limit(until: Instant, kind: Value, source: &str, at: Option<Instant>) -> Blocked {
    Blocked {
        until,
        kind,
        source: source.into(),
        at,
    }
}

/// The scan of [Get-ChatqBlocks](src/alerts.ps1), where no running watcher's
/// state says it: the plain `claude` and `codex` lanes and each queued job's
/// `provider|home`, a lane like `codex*` from its newest Codex rollout and
/// any other from its Claude transcripts and usage cache. `jobs` is the
/// whole queue. Err where PowerShell throws.
pub fn lanes(jobs: &[Value], now: Instant, env: &Env) -> Result<Vec<(String, Block)>, String> {
    let mut lanes: CiMap<String> = CiMap::new();
    lanes.insert("claude", String::new());
    lanes.insert("codex", String::new());
    for j in jobs {
        if state_in(j, &["queued"]) && truthy(prop(j, "home")) {
            lanes.insert(lane(j), str_of(j, "home"));
        }
    }
    let like = |name: &str, p: &str| {
        name.get(..p.len())
            .is_some_and(|n| n.eq_ignore_ascii_case(p))
    };
    let mut out = Vec::new();
    for (name, home) in lanes.iter() {
        // agy has no limit chatq can read (Get-ChatqBlocks skips it too)
        // nor does Copilot CLI's say when one lifts
        if like(name, "antigravity") || like(name, "copilotcli") {
            continue;
        }
        let b = if like(name, "codex") {
            codex_block(home, now, env)?
        } else {
            claude_block(home, now, env)?
        };
        if let Some(b) = b {
            out.push((name.to_string(), b));
        }
    }
    Ok(out)
}

/// The limit on `provider`'s lane, by the job's `home` (Update-ChatqBlock). An
/// Antigravity job's is the overlay's weekly figure, `usage` read only then:
/// it leaves no transcript or rollout with a limit in it.
/// Deferred: DEFERRED.md "The Antigravity block reads the overlay's figure"
pub fn block_of(
    provider: &str,
    dir: &str,
    now: Instant,
    env: &Env,
    usage: impl FnOnce() -> Vec<Value>,
) -> Result<Option<Blocked>, String> {
    match Cli::of(provider) {
        Cli::Antigravity => Ok(agy_block(&usage(), now)),
        Cli::Codex => codex_block_at(dir, now, env),
        // its limit names no reset time, and nothing of its own says one
        Cli::CopilotCli => Ok(None),
        Cli::Claude => claude_block_at(dir, now, env),
    }
}

/// A limit as the board shows it: no `At`, no outage fields.
fn plain(b: Blocked) -> Block {
    Block {
        until: Some(b.until),
        kind: b.kind,
        source: b.source,
        status: Value::Null,
        since: None,
    }
}

/// The `"timestamp":\s*"([^"]+)"` of a line, which `-match` reads
/// case-blind (written by hand: the crate takes no regex dependency).
pub fn timestamp_of(line: &str) -> Option<&str> {
    const KEY: &str = "\"timestamp\":";
    let lower = line.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(KEY) {
        let rest = line[from + i + KEY.len()..].trim_start();
        if let Some(r) = rest.strip_prefix('"')
            && let Some(end) = r.find('"').filter(|e| *e > 0)
        {
            return Some(&r[..end]);
        }
        from += i + 1;
    }
    None
}

/// Get-ChatqRecordTime: the `timestamp` of the JSONL record that holds
/// byte `at` of `text`, None when it has none. `fl` is how a stamp with no
/// zone is read; chatq-send's footer calls this too, with its own.
pub fn record_time(text: &str, at: usize, fl: Flavour) -> Option<Instant> {
    let s = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let e = text[at..].find('\n').map_or(text.len(), |i| at + i);
    parse_text(timestamp_of(&text[s..e])?, fl)
}

/// Get-ChatqClaudeBlock: the latest future reset of a wide limit
/// "rejected" in the tails of the 30 transcripts written last in 8 days
/// (and their subagents' of the last 6 h), or the usage cache's
/// ([usage_cache]) where it is later. `config_dir` is the job's home, `''`
/// for none. [claude_block_at] without the record's time.
pub fn claude_block(config_dir: &str, now: Instant, env: &Env) -> Result<Option<Block>, String> {
    Ok(claude_block_at(config_dir, now, env)?.map(plain))
}

/// [claude_block] with `At`, the time the record was written (the usage
/// cache's: the fetch), which [crate::gates::scan_block]'s history rule
/// reads.
pub fn claude_block_at(
    config_dir: &str,
    now: Instant,
    env: &Env,
) -> Result<Option<Blocked>, String> {
    const KEY: &str = "\"quotaLimits\":{";
    let mut best: Option<Blocked> = None;
    let root = PathBuf::from(join(
        &home_dir("claude", config_dir, env.user_home),
        "projects",
    ));
    if root.exists() {
        let since = now - Duration::days(8);
        let mut files: Vec<(PathBuf, Instant)> = Vec::new();
        for d in entries(&root).into_iter().filter(|p| p.is_dir()) {
            files.extend(
                jsonl_files(&d, false)
                    .into_iter()
                    .filter(|(_, t)| *t > since),
            );
        }
        files.sort_by_key(|f| std::cmp::Reverse(f.1));
        files.truncate(30);
        let recent = now - Duration::hours(6);
        let mut extra = Vec::new();
        for (f, _) in &files {
            let base = f.file_stem().map(|s| s.to_os_string()).unwrap_or_default();
            let sub = f.with_file_name(base).join("subagents");
            if sub.exists() {
                extra.extend(
                    jsonl_files(&sub, true)
                        .into_iter()
                        .filter(|(_, t)| *t > recent),
                );
            }
        }
        for (f, _) in files.iter().chain(&extra) {
            let Some(t) = read_tail(f, TAIL) else {
                continue;
            };
            let mut at = t.rfind(KEY);
            while let Some(i) = at {
                let q = object_at(&t, i + 14).and_then(|o| serde_json::from_str::<Value>(o).ok());
                if let Some(q) = q.filter(|q| {
                    eq_str(prop(q, "status"), "rejected")
                        && truthy(prop(q, "resetsAt"))
                        && (!truthy(prop(q, "rateLimitType")) || wide(&str_of(q, "rateLimitType")))
                }) {
                    let until = from_secs(ps_int64(prop(&q, "resetsAt"))?)?;
                    if until > now && best.as_ref().is_none_or(|b| until > b.until) {
                        let kind = prop(&q, "rateLimitType").cloned().unwrap_or(Value::Null);
                        best = Some(limit(until, kind, "transcript", record_time(&t, i, env.fl)));
                    }
                }
                at = if i > 0 { t[..i].rfind(KEY) } else { None };
            }
        }
    }
    if let Some(hint) = usage_cache(config_dir, now, env)?
        && best.as_ref().is_none_or(|b| hint.until > b.until)
    {
        best = Some(hint);
    }
    Ok(best)
}

/// `$script:ChatqWideLimits -contains $kind`
fn wide(kind: &str) -> bool {
    WIDE_LIMITS.iter().any(|w| ieq(w, kind))
}

/// Read-ChatqUsageCache over Read-ChatqCachedUtilization: a wide limit
/// `.claude.json`'s `cachedUsageUtilization` saw full, its reset (to the
/// minute) still ahead and within 7 days of the fetch.
pub fn usage_cache(config_dir: &str, now: Instant, env: &Env) -> Result<Option<Blocked>, String> {
    let path = if config_dir.is_empty() {
        env.user_home.join(".claude.json")
    } else {
        PathBuf::from(join(config_dir, ".claude.json"))
    };
    if !path.exists() {
        return Ok(None);
    }
    let Ok(bytes) = fs::read(&path) else {
        return Ok(None);
    };
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let u = utilization_block(&String::from_utf8_lossy(bytes));
    let Some(u) = u.filter(|u| truthy(prop(u, "fetchedAtMs"))) else {
        return Ok(None);
    };
    let fetched = from_ms(ps_int64(prop(&u, "fetchedAtMs"))?)?;
    let limits = match json::get(prop(&u, "utilization"), "limits") {
        Some(Value::Array(a)) => a.clone(),
        Some(v) => vec![v.clone()],
        None => vec![Value::Null],
    };
    let mut best: Option<Blocked> = None;
    for l in &limits {
        if !truthy(Some(l))
            || ps_double(prop(l, "percent"))? < 100.0
            || !truthy(prop(l, "resets_at"))
        {
            continue;
        }
        if truthy(prop(l, "scope")) {
            continue;
        }
        if truthy(prop(l, "kind")) && !wide(&str_of(l, "kind")) {
            continue;
        }
        let Some(until) = date_of_in(prop(l, "resets_at"), env.fl, env.zone).map(to_minute) else {
            continue;
        };
        if until > now
            && fetched > until - Duration::days(7)
            && best.as_ref().is_none_or(|b| until > b.until)
        {
            let kind = prop(l, "kind").cloned().unwrap_or(Value::Null);
            best = Some(limit(until, kind, "usage cache", Some(fetched)));
        }
    }
    Ok(best)
}

/// ConvertTo-ChatqResetDate's rounding: to the nearest minute, in UTC.
pub fn to_minute(t: Instant) -> Instant {
    let x = t + Duration::seconds(30);
    Utc.timestamp_opt(x.timestamp().div_euclid(60) * 60, 0)
        .single()
        .unwrap_or(t)
}

/// `$script:ChatqCodexLimitRx`
pub static CODEX_LIMITS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""rate_limits"\s*:\s*\{"#).expect("the rate_limits pattern is valid")
});

/// Get-ChatqCodexBlock: the newest rollout snapshot of the 10 rollouts
/// written last (one with no window stops the walk: `-Newest`), and of
/// its windows the full one that resets latest, after now.
/// [codex_block_at] without the record's time.
pub fn codex_block(config_dir: &str, now: Instant, env: &Env) -> Result<Option<Block>, String> {
    Ok(codex_block_at(config_dir, now, env)?.map(plain))
}

/// [codex_block] with `At`, the time of the snapshot's record (`$s.At`).
pub fn codex_block_at(
    config_dir: &str,
    now: Instant,
    env: &Env,
) -> Result<Option<Blocked>, String> {
    let root = PathBuf::from(join(
        &home_dir("codex", config_dir, env.user_home),
        "sessions",
    ));
    if !root.exists() {
        return Ok(None);
    }
    let mut files = jsonl_files(&root, true);
    files.sort_by_key(|f| std::cmp::Reverse(f.1));
    files.truncate(10);
    let mut found = None;
    for (f, _) in &files {
        if let Some(s) = read_tail(f, TAIL)
            .as_deref()
            .map(|t| newest_windows(t, env))
            .transpose()?
            .flatten()
        {
            found = Some(s);
            break;
        }
    }
    let Some((windows, record)) = found else {
        return Ok(None);
    };
    let mut best: Option<Blocked> = None;
    for w in windows {
        let Some(at) = w.resets_at else { continue };
        if w.percent < 100.0 {
            continue;
        }
        if at > now && best.as_ref().is_none_or(|b| at > b.until) {
            best = Some(limit(at, w.kind.into(), "rollout", record));
        }
    }
    Ok(best)
}

/// Get-ChatqAgyBlock: agy leaves no rollout to read, so the block is the
/// overlay's figure (`usage`, `header.usage[]`) for it: of its full `week`
/// windows whose reset is ahead, the latest, with the figure's own time as
/// its `At`. None for a figure that is stale or over 30 minutes old
/// ([reserve::figure]).
/// Deferred: DEFERRED.md "The Antigravity block reads the overlay's figure"
pub fn agy_block(usage: &[Value], now: Instant) -> Option<Blocked> {
    let e = reserve::figure(usage, "antigravity", "", now)?;
    let at = reserve::at_of(json::get(Some(e), "at"));
    let mut best: Option<Blocked> = None;
    for w in reserve::windows(e).iter().filter(|w| json::truthy(Some(w))) {
        // limited, not percent: see Get-ChatqAgyBlock (the percent is rounded)
        if !json::to_ps_string(json::get(Some(w), "label")).eq_ignore_ascii_case("week")
            || !json::truthy(json::get(Some(w), "limited"))
        {
            continue;
        }
        let Some(rs) = reserve::at_of(json::get(Some(w), "resetsAt")) else {
            continue;
        };
        if rs > now && best.as_ref().is_none_or(|b| rs > b.until) {
            best = Some(limit(rs, "weekly".into(), "usage", at));
        }
    }
    best
}

/// The windows of a snapshot and the time of its record.
type Snapshot = (Vec<codexrpc::Window>, Option<Instant>);

/// Read-ChatqCodexLimitSnapshot `-Newest`: the windows of the newest
/// snapshot that parses, none at all included, and its `At`; None for no
/// snapshot.
fn newest_windows(text: &str, env: &Env) -> Result<Option<Snapshot>, String> {
    if text.is_empty() {
        return Ok(None);
    }
    let ms: Vec<_> = CODEX_LIMITS.find_iter(text).collect();
    for m in ms.iter().rev() {
        let r = object_at(text, m.end() - 1).and_then(|o| serde_json::from_str::<Value>(o).ok());
        let Some(r) = r.filter(|r| !r.is_null()) else {
            continue;
        };
        return codexrpc::windows(&r).map(|w| Some((w, record_time(text, m.start(), env.fl))));
    }
    Ok(None)
}

/// The paths in a folder, by name as NTFS lists them.
pub(crate) fn entries(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<(String, PathBuf)> = rd
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().to_uppercase(), e.path()))
        .collect();
    v.sort();
    v.into_iter().map(|(_, p)| p).collect()
}

/// `Get-ChildItem <dir> -Filter *.jsonl -File [-Recurse]`, each with its
/// LastWriteTime.
pub fn jsonl_files(dir: &Path, recurse: bool) -> Vec<(PathBuf, Instant)> {
    let mut out = Vec::new();
    let all = entries(dir);
    for p in &all {
        let Ok(m) = fs::metadata(p) else { continue };
        let jsonl = p
            .extension()
            .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case("jsonl"));
        if m.is_file()
            && jsonl
            && let Ok(t) = m.modified()
        {
            out.push((p.clone(), instant_of(t)));
        }
    }
    if recurse {
        for p in all.iter().filter(|p| p.is_dir()) {
            out.extend(jsonl_files(p, true));
        }
    }
    out
}

/// Read-ChatqTail: the last `size` bytes as UTF-8; None where the file
/// will not open.
pub fn read_tail(path: &Path, size: u64) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let n = size.min(len);
    if n == 0 {
        return Some(String::new());
    }
    f.seek(SeekFrom::Start(len - n)).ok()?;
    let mut buf = Vec::with_capacity(n as usize);
    f.take(n).read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// Read-ChatqJsonObjectAt: the `{...}` starting at `start`, braces matched
/// outside strings.
pub fn object_at(text: &str, start: usize) -> Option<&str> {
    let b = text.as_bytes();
    let (mut depth, mut in_str, mut esc) = (0_i32, false, false);
    for (i, &c) in b.iter().enumerate().skip(start) {
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            }
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return text.get(start..=i);
                }
            }
            _ => {}
        }
    }
    None
}

/// `[int64]$x` of a JSON value: Err where it throws.
/// Deferred: DEFERRED.md "Numbers as a JSON read holds them"
pub fn ps_int64(v: Option<&Value>) -> Result<i64, String> {
    let bad = || format!("cannot convert {} to Int64", to_ps_string(v));
    match v {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Bool(b)) => Ok(i64::from(*b)),
        Some(Value::Number(n)) => match n.as_i64() {
            Some(i) => Ok(i),
            None => n
                .as_f64()
                .map(f64::round_ties_even)
                .filter(|r| r.abs() < 9.2e18)
                .map(|r| r as i64)
                .ok_or_else(bad),
        },
        Some(Value::String(s)) => {
            let t = s.trim();
            t.parse::<i64>()
                .ok()
                .or_else(|| {
                    t.parse::<f64>()
                        .ok()
                        .filter(|f| f.is_finite() && f.abs() < 9.2e18)
                        .map(|f| f.round_ties_even() as i64)
                })
                .ok_or_else(bad)
        }
        Some(_) => Err(bad()),
    }
}

/// `[int]$x`
pub fn ps_int32(v: &Value) -> Result<i64, String> {
    let n = ps_int64(Some(v))?;
    if i32::try_from(n).is_err() {
        return Err(format!("cannot convert {n} to Int32"));
    }
    Ok(n)
}

/// `[double]$x`: Err where it throws.
pub fn ps_double(v: Option<&Value>) -> Result<f64, String> {
    match v {
        None | Some(Value::Null) => Ok(0.0),
        Some(Value::Bool(b)) => Ok(f64::from(u8::from(*b))),
        Some(Value::Number(n)) => Ok(n.as_f64().unwrap_or(0.0)),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(0.0),
        Some(Value::String(s)) => s
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("cannot convert {s} to Double")),
        Some(_) => Err(format!("cannot convert {} to Double", to_ps_string(v))),
    }
}

/// `[DateTimeOffset]::FromUnixTimeSeconds`: Err out of range.
pub fn from_secs(s: i64) -> Result<Instant, String> {
    Utc.timestamp_opt(s, 0)
        .single()
        .filter(|t| t.timestamp() <= 253_402_300_799)
        .ok_or_else(|| format!("{s} is out of range"))
}

/// `[DateTimeOffset]::FromUnixTimeMilliseconds`: Err out of range.
pub fn from_ms(ms: i64) -> Result<Instant, String> {
    DateTime::<Utc>::from_timestamp_millis(ms)
        .filter(|t| t.timestamp() <= 253_402_300_799)
        .ok_or_else(|| format!("{ms} is out of range"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_is_cut_where_its_braces_close() {
        let t = r#"x{"a":"}{","b":{"c":1}} tail"#;
        assert_eq!(object_at(t, 1), Some(r#"{"a":"}{","b":{"c":1}}"#));
        assert_eq!(object_at(r#"{"a":"\"}"#, 0), None);
        assert_eq!(object_at("{", 5), None);
    }

    #[test]
    fn a_record_time_is_the_first_quoted_timestamp_of_the_line() {
        assert_eq!(timestamp_of(r#"{"timestamp":"A"}"#), Some("A"));
        assert_eq!(
            timestamp_of(r#"{"x":1,"Timestamp":   "B","timestamp":"C"}"#),
            Some("B")
        );
        // an empty value or an unquoted one is no match there; the next may be
        assert_eq!(
            timestamp_of(r#"{"timestamp":"","timestamp":"D"}"#),
            Some("D")
        );
        assert_eq!(timestamp_of(r#"{"timestamp":5}"#), None);
        assert_eq!(timestamp_of(r#"{"time":"E"}"#), None);
    }

    #[test]
    fn numbers_convert_as_powershell_casts_them() {
        assert_eq!(ps_int64(Some(&Value::from(2.5))), Ok(2));
        assert_eq!(ps_int64(Some(&Value::from(3.5))), Ok(4));
        assert_eq!(ps_int64(Some(&Value::from(" 12 "))), Ok(12));
        assert!(ps_int64(Some(&Value::from("x"))).is_err());
        assert_eq!(ps_double(None), Ok(0.0));
        assert_eq!(
            to_minute(Utc.timestamp_opt(119, 999_000_000).unwrap()).timestamp(),
            120
        );
        assert_eq!(to_minute(Utc.timestamp_opt(89, 0).unwrap()).timestamp(), 60);
    }

    #[test]
    fn the_narrow_casts_and_dates_say_err_where_powershell_throws() {
        assert_eq!(ps_int32(&Value::from(2_147_483_647_i64)), Ok(2_147_483_647));
        assert!(ps_int32(&Value::from(2_147_483_648_i64)).is_err());
        assert!(ps_int64(Some(&Value::from(1e19))).is_err());
        assert_eq!(ps_int64(Some(&Value::from(true))), Ok(1));
        assert!(ps_double(Some(&Value::from("x"))).is_err());
        assert_eq!(ps_double(Some(&Value::from("  "))), Ok(0.0));
        assert!(from_secs(253_402_300_799).is_ok());
        assert!(from_secs(253_402_300_800).is_err());
        assert!(from_ms(253_402_300_799_999).is_ok());
        assert!(from_ms(253_402_300_800_000).is_err());
    }

    #[test]
    fn a_job_home_beats_the_user_home_and_a_provider_names_its_folder() {
        let home = Path::new("/u");
        assert_eq!(home_dir("codex", "/job", home), "/job");
        assert!(home_dir("codex", "", home).ends_with(".codex"));
        assert!(home_dir("claude", "", home).ends_with(".claude"));
        assert_eq!(provider_home("antigravity", "", home), None);
        assert_eq!(provider_home("copilotcli", "", home), None);
        assert_eq!(provider_home("anything", "", home), None);
        assert_eq!(
            provider_home("anything", "/job", home).as_deref(),
            Some("/job")
        );
    }

    #[test]
    fn a_tail_is_the_last_bytes_and_none_for_a_file_that_is_not_there() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/core-blockscan");
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let f = d.join("t.jsonl");
        fs::write(&f, "abcdef").unwrap();
        assert_eq!(read_tail(&f, 3).as_deref(), Some("def"));
        assert_eq!(read_tail(&f, 99).as_deref(), Some("abcdef"));
        fs::write(&f, "").unwrap();
        assert_eq!(read_tail(&f, 3).as_deref(), Some(""));
        assert_eq!(read_tail(&d.join("none"), 3), None);
        let _ = fs::remove_dir_all(&d);
    }
}
