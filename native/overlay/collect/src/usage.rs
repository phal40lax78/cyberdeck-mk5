//! Usage, the file side: ports [Update-ChatOverlayUsage](src/overlay-data.ps1)'s
//! reads of Claude Code's cache ([Read-ChatqClaudeUsageCache](src/overlay-data.ps1)
//! over [ConvertFrom-ChatqUtilization](src/overlay-data.ps1)) and of Codex's
//! rollouts ([Read-ChatqCodexUsage](src/overlay-data.ps1)) on its cadences,
//! its pick of one figure per provider, [ConvertTo-ChatOverlayUsage](src/overlay-data.ps1),
//! and the cycle's `usageText` and [Get-ChatOverlayUsageStatus](src/overlay-data.ps1)
//! base. Pinned by native/vectors/overlay-usage-parse.json, -files.json and
//! -select.json.
//!
//! What asks the network stays PowerShell's ([Adopted]): a live figure is
//! its header entry, taken whole, where its flag is on here too; `usageWhy`
//! is its; and a status that is not the base form - asking, the refresh
//! button's note, the `, retry HH:mm` of any hold - is its entry's for the
//! same provider. The shadow never opens `.credentials.json`.

use crate::queue::{prop, ticks_of};
use crate::types::{CiMap, Env, Pass, wall_of_ms};
use chatq_core::blockscan::{from_ms, home_dir, jsonl_files, ps_int64, read_tail};
use chatq_core::board::Block;
use chatq_core::codexrpc::{self, Window};
use chatq_core::json::{eq_str, ieq, to_ps_string, truthy};
use chatq_core::paths::{folder_key, join};
use chatq_core::time::{Instant, Zone};
use chatq_core::usage::{codex_snapshot, utilization_block};
use chatq_core::utf8::read_text;
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub use chatq_core::usage::UsageWindow;

/// A figure read from a file: its windows and when it is from (`At`).
#[derive(Clone, Debug, PartialEq)]
pub struct Figure {
    pub windows: Vec<UsageWindow>,
    pub at: Instant,
}

/// `$Ctx.Cache`, `CacheStamp`, `CacheAt`, `Codex`, `CodexFiles`,
/// `CodexListAt`, `CodexStamp`, `CodexAt`. A time of None is
/// `[datetime]::MinValue`; a stamp of None is `$null`, `''` a file that
/// is not there.
#[derive(Clone, Debug, Default)]
pub struct UsageCache {
    pub cache: Option<Figure>,
    pub cache_stamp: Option<String>,
    pub cache_at: Option<NaiveDateTime>,
    pub codex: Option<Figure>,
    /// the rollouts written last, each with its LastWriteTime as listed
    /// (the newest one's as last refreshed)
    pub codex_files: Vec<(PathBuf, Instant)>,
    pub codex_list_at: Option<NaiveDateTime>,
    pub codex_stamp: Option<String>,
    pub codex_at: Option<NaiveDateTime>,
    /// each provider's last held entry, whole: what `spentAt` is stamped
    /// against ([stamp_spent]) and what the next start takes back
    /// ([UsageCache::restore_spent])
    pub spent: CiMap<Value>,
}

impl UsageCache {
    /// [Restore-ChatOverlayUsage](src/overlay-data.ps1)'s part for
    /// `spentAt`: the last snapshot's entries, each provider's first, are
    /// the figures held before the start - so a figure asked after it is
    /// compared with the one shown before, and a restart does not forget
    /// where the usage was spent (nor start a quiet provider's over). An
    /// entry with no `spentAt` (a snapshot of 1.6.8) is no figure held: the
    /// first one asked is stamped as with none before. Codex's only where
    /// asked under `cx_home`, as its live figure is taken back: another
    /// account's would be compared with this one's.
    pub fn restore_spent(&mut self, snap: Option<&Value>, cx_home: &str) {
        let usage = snap
            .and_then(|s| prop(s, "header"))
            .and_then(|h| prop(h, "usage"))
            .and_then(Value::as_array);
        for u in usage.into_iter().flatten() {
            if truthy(Some(u))
                && truthy(prop(u, "provider"))
                && num(u, "at").is_some()
                && prop(u, "spentAt").is_some()
                && (!eq_str(prop(u, "provider"), "Codex") || {
                    let was = to_ps_string(prop(u, "home"));
                    !was.is_empty() && folder_key(&was) == folder_key(cx_home)
                })
            {
                let p = to_ps_string(prop(u, "provider"));
                if !self.spent.contains_key(&p) {
                    self.spent.insert(p, u.clone());
                }
            }
        }
    }
}

/// A usage entry's span, 5 h: an entry shows its gauge while its `spentAt`
/// is this near its own `at` ([model::active_usage](native/overlay/src/model.rs)
/// keeps the same number), and the 5h window's length.
pub const SPENT_SPAN_MS: i64 = 5 * 3_600_000;

/// A window's reset time may differ by this much between two answers for
/// one window (the endpoints round to the minute): later than this is a
/// new window.
const SPENT_JITTER_MS: i64 = 60_000;

fn num(v: &Value, k: &str) -> Option<i64> {
    prop(v, k).and_then(Value::as_f64).map(|f| f as i64)
}

/// [Get-ChatOverlayUsageSpentAt](src/overlay-data.ps1): when usage was last
/// spent on `new`'s account, in epoch ms, as the entries show it. Against
/// the figure held before (`prev`, an entry): spent now if any window's
/// percent rose, a window of a label held before has a later reset and
/// percent above 0 (a new window begun by use), or a window not there
/// before is above 0; a reset dropping percents to 0 is not spending. Not
/// spent, `prev`'s `spentAt` stays. With no figure before, a 5h window
/// running (a reset ahead of the figure, percent above 0) began 5 h before
/// that reset, with use; any other has none.
pub fn spent_at(prev: Option<&Value>, new: &Value) -> Option<i64> {
    let at = num(new, "at")?;
    let windows = |e: &Value| -> Vec<Value> {
        prop(e, "windows")
            .and_then(Value::as_array)
            .map_or_else(Vec::new, Clone::clone)
    };
    let pct = |w: &Value| prop(w, "percent").and_then(Value::as_f64).unwrap_or(0.0);
    let ws = windows(new);
    let Some(prev) = prev else {
        return ws
            .iter()
            .find(|w| ieq(&to_ps_string(prop(w, "label")), "5h"))
            .and_then(|w| num(w, "resetsAt").filter(|r| *r > at && pct(w) > 0.0))
            .map(|r| r - SPENT_SPAN_MS);
    };
    let was = windows(prev);
    for w in &ws {
        let label = to_ps_string(prop(w, "label"));
        let Some(b) = was
            .iter()
            .find(|b| ieq(&to_ps_string(prop(b, "label")), &label))
        else {
            if pct(w) > 0.0 {
                return Some(at);
            }
            continue;
        };
        let later = num(w, "resetsAt")
            .is_some_and(|r| num(b, "resetsAt").is_none_or(|p| r > p + SPENT_JITTER_MS));
        if pct(w) > pct(b) || (later && pct(w) > 0.0) {
            return Some(at);
        }
    }
    num(prev, "spentAt")
}

/// The pass's entries stamped with `spentAt`: a figure not held before
/// ([spent_at], against the last of its provider's) is stamped and held,
/// one held already keeps its stamp.
pub fn stamp_spent(held: &mut CiMap<Value>, usage: &mut [Value]) {
    for u in usage {
        let p = to_ps_string(prop(u, "provider"));
        let at = num(u, "at");
        let prev = held.get(&p);
        let same = prev.is_some_and(|h| num(h, "at") == at);
        let v = if same {
            prev.and_then(|h| num(h, "spentAt"))
        } else {
            spent_at(prev, u)
        };
        u["spentAt"] = v.map_or(Value::Null, Value::from);
        if !same {
            held.insert(p, u.clone());
        }
    }
}

/// What a pass takes from PowerShell's header: its live entries, picked as
/// [Restore-ChatOverlayUsage](src/overlay-data.ps1) picks them (an entry
/// with a provider, source `live` and an `at`), each provider's status
/// (its first entry's), and `usageWhy`.
#[derive(Clone, Debug, Default)]
pub struct Adopted {
    pub live: Vec<Value>,
    pub status: CiMap<String>,
    pub why: Value,
}

impl Adopted {
    /// From header.usage and header.usageWhy as PowerShell's snapshot
    /// carries them (any shape: what is not a list of entries is none).
    pub fn from_header(usage: Option<&Value>, why: Option<&Value>) -> Adopted {
        let mut a = Adopted {
            why: why.cloned().unwrap_or(Value::Null),
            ..Adopted::default()
        };
        for u in usage
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
        {
            if !truthy(Some(u)) || !truthy(prop(u, "provider")) {
                continue;
            }
            let p = to_ps_string(prop(u, "provider"));
            if !a.status.contains_key(&p) {
                a.status.insert(p, to_ps_string(prop(u, "status")));
            }
            if eq_str(prop(u, "source"), "live") && truthy(prop(u, "at")) {
                a.live.push(u.clone());
            }
        }
        a
    }

    /// The live entry for `provider`, if PowerShell shows one.
    fn live_of(&self, provider: &str) -> Option<&Value> {
        self.live
            .iter()
            .find(|u| eq_str(prop(u, "provider"), provider))
    }
}

/// One pass's usage: header.usage, usageText, and `"usage: <message>"`
/// where a read threw (the usage is then none, as the cycle's catch
/// leaves it).
#[derive(Clone, Debug, Default)]
pub struct UsageOut {
    pub usage: Vec<Value>,
    pub text: String,
    pub error: Option<String>,
}

// ---------------------------------------------------------------- readers

/// [chatq_core::usage::reset_date] in `env`'s edition and zone.
pub fn reset_date(v: Option<&Value>, env: &Env) -> Option<Instant> {
    chatq_core::usage::reset_date(v, env.fl, env.zone)
}

/// [chatq_core::usage::from_utilization], which the phone alert's footer
/// reads with too, in `env`'s edition and zone.
pub fn from_utilization(u: Option<&Value>, env: &Env) -> Result<Vec<UsageWindow>, String> {
    chatq_core::usage::from_utilization(u, env.fl, env.zone)
}

/// [ConvertFrom-ChatqCodexLimits](src/queue.ps1) with its `Label`: the
/// window and the label its type gives it.
pub fn codex_limits(r: &Value) -> Result<Vec<(UsageWindow, &'static str)>, String> {
    Ok(codexrpc::windows(r)?
        .into_iter()
        .map(codex_window)
        .collect())
}

pub(crate) fn codex_window(w: Window) -> (UsageWindow, &'static str) {
    (
        UsageWindow {
            label: w.label.into(),
            percent: w.percent,
            resets_at: w.resets_at,
            severity: String::new(),
        },
        w.kind,
    )
}

/// [Get-ChatqClaudeJsonPath](src/overlay-data.ps1) of the Claude home:
/// inside it where it is not `$HOME\.claude` (by its text, as PowerShell
/// compares it: a `/` where `\` would be reads as another home), else
/// `$HOME\.claude.json`. Windows' Join-Path writes every `/` of what it
/// joins as `\`.
// Deferred: DEFERRED.md "The overlay's cached usage and `CLAUDE_CONFIG_DIR` set to `~/.claude`"
pub fn claude_json_path(env: &Env) -> String {
    let home = env.claude_home.to_string_lossy();
    let user = env.user_home.to_string_lossy();
    let p = if !home.is_empty() && !ieq(home.trim_end_matches(['\\', '/']), &join(&user, ".claude"))
    {
        join(&home, ".claude.json")
    } else {
        join(&user, ".claude.json")
    };
    if cfg!(windows) {
        p.replace('/', "\\")
    } else {
        p
    }
}

/// [Read-ChatqClaudeUsageCache](src/overlay-data.ps1) over
/// [Read-ChatqCachedUtilization](src/queue.ps1): only the
/// `cachedUsageUtilization` block is lifted out and parsed. None for no
/// file, no block, one that will not parse, no `fetchedAtMs` or no window;
/// Err where a cast throws.
pub fn read_cache(path: &Path, env: &Env) -> Result<Option<Figure>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let Ok(bytes) = fs::read(path) else {
        return Ok(None);
    };
    let (t, _) = read_text(&bytes, env.fl);
    let u = utilization_block(&t);
    let Some(u) = u.filter(|u| truthy(Some(u)) && truthy(prop(u, "fetchedAtMs"))) else {
        return Ok(None);
    };
    let windows = from_utilization(prop(&u, "utilization"), env)?;
    if windows.is_empty() {
        return Ok(None);
    }
    let at = from_ms(ps_int64(prop(&u, "fetchedAtMs"))?)?;
    Ok(Some(Figure { windows, at }))
}

/// [Read-ChatqCodexUsage](src/overlay-data.ps1): the newest snapshot with a
/// window, rollout by rollout in the order given, as old as its record or,
/// with no timestamp, its file. Err where a cast throws.
pub fn read_codex(files: &[(PathBuf, Instant)], env: &Env) -> Result<Option<Figure>, String> {
    for (f, mtime) in files {
        let Some(text) = read_tail(f, 262_144) else {
            continue;
        };
        if let Some(f) = snapshot(&text, *mtime, env)? {
            return Ok(Some(f));
        }
    }
    Ok(None)
}

/// [codex_snapshot] of a rollout's tail, as old as its record or, with no
/// timestamp, `mtime`.
fn snapshot(text: &str, mtime: Instant, env: &Env) -> Result<Option<Figure>, String> {
    let Some((windows, start)) = codex_snapshot(text)? else {
        return Ok(None);
    };
    let at =
        crate::tail::line_stamp(text, start, env).and_then(DateTime::<Utc>::from_timestamp_millis);
    Ok(Some(Figure {
        windows: windows.into_iter().map(|w| codex_window(w).0).collect(),
        at: at.unwrap_or(mtime),
    }))
}

/// `"$Length|$LastWriteTimeUtc.Ticks"` of a file, `''` where there is
/// none (or a folder, whose Length throws).
fn stamp(p: &Path) -> String {
    match fs::metadata(p) {
        Ok(m) if m.is_file() => match m.modified() {
            Ok(t) => format!("{}|{}", m.len(), ticks_of(t)),
            Err(_) => String::new(),
        },
        _ => String::new(),
    }
}

// ---------------------------------------------------------------- the entry

/// [ConvertTo-ChatOverlayUsage](src/overlay-data.ps1): epoch ms, whole
/// percents (banker's rounding; Err past an Int32, as `[int]` throws), a
/// window whose reset passed read as empty (and `normal`, whatever severity
/// it came with), and a figure not live limited where the blocks wait out
/// its window. Times compare as wall clocks.
#[allow(clippy::too_many_arguments)]
pub fn to_entry(
    provider: &str,
    source: &str,
    data: &Figure,
    now: NaiveDateTime,
    why: Option<&str>,
    blocks: &[(String, Block)],
    stale_minutes: f64,
    zone: Zone,
) -> Result<Value, String> {
    let lane = provider.to_lowercase();
    let pre = format!("{lane}|");
    let kinds: Vec<String> = blocks
        .iter()
        .filter(|(k, b)| {
            (ieq(k, &lane) || k.get(..pre.len()).is_some_and(|p| ieq(p, &pre))) && b.until.is_some()
        })
        .map(|(_, b)| to_ps_string(Some(&b.kind)))
        .collect();
    let has = |set: &[&str]| kinds.iter().any(|k| set.iter().any(|s| ieq(s, k)));
    let mut ws = Vec::new();
    for w in &data.windows {
        let mut p = w.percent;
        let mut reset = w.resets_at;
        let mut severity = w.severity.as_str();
        if reset.is_some_and(|r| zone.wall(r) <= now) {
            p = 0.0;
            reset = None;
            // the server's colour was for the window that has ended
            severity = "";
        }
        let mut limited = p >= 100.0;
        // a cached figure predates the limit the watcher is waiting out
        if !ieq(source, "live") {
            if w.label == "5h" && has(&["five_hour", "session"]) {
                limited = true;
            }
            if w.label == "week" && has(&["seven_day", "weekly", "weekly_all"]) {
                limited = true;
            }
        }
        let sev = if limited {
            "critical".to_string()
        } else if !severity.is_empty() {
            severity.to_string()
        } else if p >= 90.0 {
            "critical".into()
        } else if p >= 75.0 {
            "warning".into()
        } else {
            "normal".into()
        };
        let r = p.round_ties_even();
        if !(r >= f64::from(i32::MIN) && r <= f64::from(i32::MAX)) {
            return Err(format!(
                "Cannot convert value \"{p}\" to type \"System.Int32\"."
            ));
        }
        ws.push(json!({
            "label": w.label, "percent": r as i64,
            "resetsAt": reset.map(|r| r.timestamp_millis()),
            "severity": sev, "limited": limited,
        }));
    }
    let age = now - zone.wall(data.at);
    let minutes = age.num_microseconds().map_or(f64::MAX, |u| u as f64 / 60e6);
    Ok(json!({
        "provider": provider, "source": source, "at": data.at.timestamp_millis(),
        "stale": minutes >= stale_minutes,
        "why": why.filter(|w| !w.is_empty()),
        "windows": ws, "plan": null, "home": null, "status": null,
    }))
}

/// [Get-ChatOverlayUsageStatus](src/overlay-data.ps1)'s base, with nothing
/// asked: when the figure is from ([Format-ChatOverlayWhen](src/overlay-data.ps1)),
/// after `cached` or `last run` by its source.
pub fn base_status(entry: &Value, now: NaiveDateTime, zone: Zone) -> String {
    let at = ps_int64(prop(entry, "at"))
        .ok()
        .and_then(|ms| wall_of_ms(ms, zone));
    let when = at.map_or_else(String::new, |a| crate::words::overlay_when(a, now));
    let source = to_ps_string(prop(entry, "source"));
    if ieq(&source, "rollout") {
        format!("last run {when}")
    } else if ieq(&source, "cache") {
        format!("cached {when}")
    } else {
        when
    }
}

/// The status of an entry made here: PowerShell's where it says what an
/// ask is doing (asking, the refresh button's note), else the base, with
/// a why PowerShell's wait (`, retry HH:mm`) or `, ask failed`.
pub fn status(entry: &Value, ps: Option<&str>, now: NaiveDateTime, zone: Zone) -> String {
    let ps = ps.unwrap_or("");
    let asked = ps == "asking..."
        || ps.starts_with("checked ")
        || ["just asked", "not asked - wait", "live usage off"].contains(&ps);
    if asked {
        return ps.to_string();
    }
    let base = base_status(entry, now, zone);
    if !truthy(prop(entry, "why")) {
        return base;
    }
    match ps.rfind(", retry ") {
        Some(i) if ps.len() - i == ", retry HH:mm".len() => format!("{base}{}", &ps[i..]),
        _ => format!("{base}, ask failed"),
    }
}

/// The cycle's `usageText`: `<provider> <label> <n>%` per window, the
/// windows joined by ` · `, the providers by `  ·  `.
pub fn usage_text(usage: &[Value]) -> String {
    let dot = crate::types::DOT;
    usage
        .iter()
        .map(|u| {
            let ws: Vec<String> = match prop(u, "windows") {
                Some(Value::Array(a)) => a
                    .iter()
                    .map(|w| {
                        format!(
                            "{} {}%",
                            to_ps_string(prop(w, "label")),
                            to_ps_string(prop(w, "percent"))
                        )
                    })
                    .collect(),
                _ => Vec::new(),
            };
            format!(
                "{} {}",
                to_ps_string(prop(u, "provider")),
                ws.join(&format!(" {dot} "))
            )
        })
        .collect::<Vec<_>>()
        .join(&format!("  {dot}  "))
}

/// The cycle's `$limited` for the reset ask: a Claude 5h or week window of
/// `header.usage` at its limit with its reset ahead of `now_ms`, compared
/// without case as `-ne` and `-in` compare ([Invoke-ChatOverlayCycle](src/overlay-data.ps1)).
pub fn claude_limited(usage: Option<&Value>, now_ms: i64) -> bool {
    let Some(Value::Array(us)) = usage else {
        return false;
    };
    us.iter()
        .filter(|u| ieq(&to_ps_string(prop(u, "provider")), "Claude"))
        .filter_map(|u| prop(u, "windows").and_then(Value::as_array))
        .flatten()
        .any(|w| {
            let label = to_ps_string(prop(w, "label"));
            (ieq(&label, "5h") || ieq(&label, "week"))
                && truthy(prop(w, "limited"))
                && truthy(prop(w, "resetsAt"))
                && ps_int64(prop(w, "resetsAt")).is_ok_and(|r| r > now_ms)
        })
}

// ---------------------------------------------------------------- the pass

/// Whole seconds since `at`, MinValue's being forever.
fn since(at: Option<NaiveDateTime>, now: NaiveDateTime) -> Duration {
    at.map_or(Duration::MAX, |a| now - a)
}

/// Update-ChatOverlayUsage with nothing asked: the cache checked every
/// 30 s and read again once it moved, the rollouts listed every 5 minutes
/// and the newest checked every 30 s; then the figure per provider, the
/// newer of PowerShell's live one and the file's. A read that throws
/// leaves the stamp it set, so it is not tried again till the file moves.
pub fn update(
    c: &mut UsageCache,
    config: &Value,
    ps: &Adopted,
    blocks: &[(String, Block)],
    pass: &Pass,
    env: &Env,
) -> Result<Vec<Value>, String> {
    let now = pass.wall;
    let zone = env.zone;
    if since(c.cache_at, now) >= Duration::seconds(30) {
        c.cache_at = Some(now);
        let p = claude_json_path(env);
        let s = stamp(Path::new(&p));
        if c.cache_stamp.as_deref() != Some(s.as_str()) {
            c.cache_stamp = Some(s);
            c.cache = read_cache(Path::new(&p), env)?;
        }
    }
    let home = home_dir("codex", &env.codex_home.to_string_lossy(), &env.user_home);
    if since(c.codex_list_at, now) >= Duration::minutes(5) {
        c.codex_list_at = Some(now);
        let root = PathBuf::from(join(&home, "sessions"));
        c.codex_files = if root.exists() {
            let mut f = jsonl_files(&root, true);
            // newest first by the local LastWriteTime, as Sort-Object
            // compares it: an hour repeated at a fall-back sorts by its wall
            f.sort_by_key(|f| std::cmp::Reverse(wall_of_ms(f.1.timestamp_millis(), zone)));
            f.truncate(10);
            f
        } else {
            Vec::new()
        };
        c.codex_stamp = None;
    }
    if !c.codex_files.is_empty() && since(c.codex_at, now) >= Duration::seconds(30) {
        c.codex_at = Some(now);
        let f = &mut c.codex_files[0];
        if let Ok(t) = fs::metadata(&f.0).and_then(|m| m.modified()) {
            f.1 = DateTime::<Utc>::from(t);
        }
        let s = stamp(&f.0);
        if c.codex_stamp.as_deref() != Some(s.as_str()) {
            c.codex_stamp = Some(s);
            c.codex = read_codex(&c.codex_files, env)?;
        }
    }

    let flag = |k: &str| truthy(prop(config, k));
    let newer = |live: &Value, fig: &Option<Figure>| {
        let at = ps_int64(prop(live, "at"))
            .ok()
            .and_then(|ms| wall_of_ms(ms, zone));
        fig.as_ref()
            .is_none_or(|f| at.is_some_and(|a| a >= zone.wall(f.at)))
    };
    let mut out = Vec::new();
    let why = (flag("liveUsage") && truthy(Some(&ps.why))).then(|| to_ps_string(Some(&ps.why)));
    let live = ps.live_of("Claude").filter(|_| flag("liveUsage"));
    match (live, &c.cache) {
        (Some(l), cache) if newer(l, cache) => out.push(l.clone()),
        (_, Some(k)) => out.push(to_entry(
            "Claude",
            "cache",
            k,
            now,
            why.as_deref(),
            blocks,
            15.0,
            zone,
        )?),
        _ => {}
    }
    let cx = ps.live_of("Codex").filter(|_| flag("codexUsage"));
    match (cx, &c.codex) {
        (Some(l), codex) if newer(l, codex) => out.push(l.clone()),
        (_, Some(k)) => out.push(to_entry(
            "Codex", "rollout", k, now, None, blocks, 15.0, zone,
        )?),
        _ => {}
    }
    if let Some(l) = ps.live_of("Copilot").filter(|_| flag("copilotUsage")) {
        out.push(l.clone());
    }
    if let Some(l) = ps
        .live_of("Antigravity")
        .filter(|_| flag("antigravityUsage"))
    {
        out.push(l.clone());
    }
    stamp_spent(&mut c.spent, &mut out);
    Ok(out)
}

/// One pass's usage at the cycle's place: [update], then usageText, then
/// each status - the live entries' are PowerShell's already.
pub fn pass(
    c: &mut UsageCache,
    config: &Value,
    ps: &Adopted,
    blocks: &[(String, Block)],
    pass: &Pass,
    env: &Env,
) -> UsageOut {
    let mut usage = match update(c, config, ps, blocks, pass, env) {
        Ok(u) => u,
        Err(e) => {
            return UsageOut {
                error: Some(format!("usage: {e}")),
                ..UsageOut::default()
            };
        }
    };
    let text = usage_text(&usage);
    for u in &mut usage {
        if eq_str(prop(u, "source"), "live") {
            continue;
        }
        let ps_status = ps.status.get(&to_ps_string(prop(u, "provider")));
        let s = status(u, ps_status.map(String::as_str), pass.wall, env.zone);
        u["status"] = Value::from(s);
    }
    UsageOut {
        usage,
        text,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::culture::Culture;
    use chatq_core::time::Flavour;
    use chrono::{FixedOffset, TimeZone};

    fn env(root: &Path) -> Env {
        Env {
            fl: Flavour::Desktop,
            zone: Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap()),
            culture: Culture::invariant(),
            claude_home: root.join("claude"),
            codex_home: root.join("codex"),
            copilot_home: root.join("copilot"),
            user_home: root.join("home"),
        }
    }

    fn sandbox(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-usage")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("claude")).unwrap();
        d
    }

    const NOW: i64 = 1_792_465_200_000; // 2026-10-20T03:00:00Z, 12:00 KST

    fn at(ms: i64) -> Instant {
        Utc.timestamp_millis_opt(ms).unwrap()
    }

    fn pass_at(ms: i64, e: &Env) -> Pass {
        Pass::start(at(ms), e.zone)
    }

    fn cache_file(root: &Path, fetched: i64, percent: Value) {
        let t = json!({ "userID": "x", "cachedUsageUtilization": {
            "utilization": { "limits": [ { "kind": "session", "percent": percent } ] },
            "fetchedAtMs": fetched } });
        fs::write(root.join("claude").join(".claude.json"), t.to_string()).unwrap();
    }

    fn live(provider: &str, at_ms: i64, status: &str) -> Value {
        json!({ "provider": provider, "source": "live", "at": at_ms, "stale": false, "why": null,
                "spentAt": null,
                "windows": [ { "label": "5h", "percent": 40, "resetsAt": null, "severity": "normal", "limited": false } ],
                "plan": null, "home": null, "status": status })
    }

    const ON: &str = r#"{ "liveUsage": true, "codexUsage": true, "copilotUsage": true }"#;

    fn config(s: &str) -> Value {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn a_live_entry_is_taken_only_with_a_provider_source_live_and_an_at() {
        let u = json!([
            null,
            { "provider": "Claude", "source": "LIVE", "at": 5, "status": "14:00" },
            { "provider": "Codex", "source": "live", "at": 0, "status": "x" },
            { "provider": "", "source": "live", "at": 5 },
            { "provider": "Copilot", "source": "rollout", "at": 5, "status": "y" },
        ]);
        let a = Adopted::from_header(Some(&u), Some(&json!("why")));
        assert_eq!(a.live.len(), 1);
        assert!(a.live_of("claude").is_some() && a.live_of("Codex").is_none());
        assert_eq!(a.status.get("codex").map(String::as_str), Some("x"));
        assert_eq!(a.why, json!("why"));
        let none = Adopted::from_header(Some(&json!({ "provider": "Claude" })), None);
        assert!(none.live.is_empty() && none.why.is_null());
    }

    #[test]
    fn the_newer_of_the_live_figure_and_the_cache_is_shown() {
        let root = sandbox("newer");
        let e = env(&root);
        cache_file(&root, NOW - 10 * 60_000, json!(12));
        let ps = Adopted::from_header(Some(&json!([live("Claude", NOW - 60_000, "11:59")])), None);
        let mut c = UsageCache::default();
        let u = update(&mut c, &config(ON), &ps, &[], &pass_at(NOW, &e), &e).unwrap();
        assert_eq!(u, [live("Claude", NOW - 60_000, "11:59")]);
        // a cache fetched after the live answer wins
        let ps = Adopted::from_header(Some(&json!([live("Claude", NOW - 20 * 60_000, "x")])), None);
        let u = update(&mut c, &config(ON), &ps, &[], &pass_at(NOW, &e), &e).unwrap();
        assert_eq!(u[0]["source"], "cache");
        assert_eq!(u[0]["windows"][0]["percent"], 12);
        // live usage off here: the cache alone, PowerShell's live one or not
        let ps = Adopted::from_header(
            Some(&json!([
                live("Claude", NOW - 60_000, "x"),
                live("Copilot", NOW, "y")
            ])),
            None,
        );
        let u = update(&mut c, &config("{}"), &ps, &[], &pass_at(NOW, &e), &e).unwrap();
        assert_eq!(u.len(), 1);
        assert_eq!(u[0]["source"], "cache");
    }

    #[test]
    fn a_status_is_powershells_where_an_ask_is_in_it() {
        let z = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
        let now = z.wall(at(NOW));
        let e = json!({ "source": "cache", "at": NOW - 5 * 60_000, "why": null });
        let w = json!({ "source": "cache", "at": NOW - 5 * 60_000, "why": "HTTP 429" });
        assert_eq!(status(&e, None, now, z), "cached 11:55");
        assert_eq!(status(&e, Some("just asked"), now, z), "just asked");
        assert_eq!(
            status(&e, Some("checked 11:59:58"), now, z),
            "checked 11:59:58"
        );
        assert_eq!(status(&e, Some("asking..."), now, z), "asking...");
        // a base of PowerShell's own is never taken: the figure's time is ours
        assert_eq!(status(&e, Some("cached 11:54"), now, z), "cached 11:55");
        assert_eq!(
            status(&e, Some("cached 11:54, ask failed"), now, z),
            "cached 11:55"
        );
        // a why: PowerShell's wait, else the ask failed
        assert_eq!(
            status(&w, Some("cached 11:54, retry 12:30"), now, z),
            "cached 11:55, retry 12:30"
        );
        assert_eq!(
            status(&w, Some("cached 11:55"), now, z),
            "cached 11:55, ask failed"
        );
        assert_eq!(status(&w, None, now, z), "cached 11:55, ask failed");
        let r = json!({ "source": "rollout", "at": NOW - 3 * 86_400_000 });
        assert_eq!(status(&r, None, now, z), "last run Sat 12:00");
    }

    #[test]
    fn a_read_that_throws_is_not_tried_again_till_the_file_moves() {
        let root = sandbox("throws");
        let e = env(&root);
        cache_file(&root, NOW - 60_000, json!("lots"));
        let mut c = UsageCache::default();
        let out = pass(
            &mut c,
            &config(ON),
            &Adopted::default(),
            &[],
            &pass_at(NOW, &e),
            &e,
        );
        assert!(out.error.is_some_and(|e| e.starts_with("usage: ")));
        assert!(out.usage.is_empty() && out.text.is_empty());
        let out = pass(
            &mut c,
            &config(ON),
            &Adopted::default(),
            &[],
            &pass_at(NOW + 31_000, &e),
            &e,
        );
        assert_eq!((out.error, out.usage.len()), (None, 0));
        // within 30 s the file is not looked at
        cache_file(&root, NOW - 60_000, json!(99.5));
        let out = pass(
            &mut c,
            &config(ON),
            &Adopted::default(),
            &[],
            &pass_at(NOW + 40_000, &e),
            &e,
        );
        assert!(out.usage.is_empty());
        let out = pass(
            &mut c,
            &config(ON),
            &Adopted::default(),
            &[],
            &pass_at(NOW + 62_000, &e),
            &e,
        );
        assert_eq!(out.text, "Claude 5h 100%");
        assert_eq!(out.usage[0]["status"], "cached 11:59");
        assert_eq!(out.usage[0]["windows"][0]["severity"], "critical");
    }

    #[test]
    fn a_window_past_its_reset_reads_empty_and_a_block_limits_a_cached_one() {
        let z = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
        let now = z.wall(at(NOW));
        let w = |label: &str, p: f64, r: Option<i64>| UsageWindow {
            label: label.into(),
            percent: p,
            resets_at: r.map(at),
            severity: String::new(),
        };
        let f = Figure {
            windows: vec![
                w("5h", 80.0, Some(NOW)),
                w("week", 2.5, None),
                w("5h", 0.5, None),
            ],
            at: at(NOW - 15 * 60_000),
        };
        let b = Block {
            until: Some(at(NOW + 3_600_000)),
            kind: json!("weekly"),
            source: "x".into(),
            status: Value::Null,
            since: None,
        };
        let e = to_entry(
            "Codex",
            "rollout",
            &f,
            now,
            None,
            &[("CODEX|D:\\cx".into(), b)],
            15.0,
            z,
        )
        .unwrap();
        let ws: Vec<_> = e["windows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| {
                (
                    w["percent"].as_i64().unwrap(),
                    w["limited"].as_bool().unwrap(),
                    w["resetsAt"].is_null(),
                )
            })
            .collect();
        assert_eq!(ws, [(0, false, true), (2, true, true), (0, false, true)]);
        assert_eq!(e["stale"], true);
        let huge = Figure {
            windows: vec![w("5h", 3e9, None)],
            at: at(NOW),
        };
        assert!(to_entry("Claude", "cache", &huge, now, None, &[], 15.0, z).is_err());
    }

    #[test]
    fn a_passed_reset_takes_the_servers_severity_with_it() {
        let z = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
        let now = z.wall(at(NOW));
        let w = |label: &str, r: i64| UsageWindow {
            label: label.into(),
            percent: 96.0,
            resets_at: Some(at(r)),
            severity: "critical".into(),
        };
        let f = Figure {
            windows: vec![w("5h", NOW - 60_000), w("week", NOW + 60_000)],
            at: at(NOW - 120_000),
        };
        let sev = |e: &Value| [0, 1].map(|i| to_ps_string(prop(&e["windows"][i], "severity")));
        for source in ["live", "cache"] {
            let e = to_entry("Claude", source, &f, now, None, &[], 15.0, z).unwrap();
            assert_eq!(sev(&e), ["normal", "critical"], "{source}");
        }
        // a block the watcher waits out still limits a cached one
        let b = Block {
            until: Some(at(NOW + 3_600_000)),
            kind: json!("five_hour"),
            source: "x".into(),
            status: Value::Null,
            since: None,
        };
        let blocks = [("claude".to_string(), b)];
        let e = to_entry("Claude", "cache", &f, now, None, &blocks, 15.0, z).unwrap();
        assert_eq!(sev(&e), ["critical", "critical"]);
        assert_eq!(e["windows"][0]["limited"], true);
    }

    #[test]
    fn claude_is_limited_only_by_a_5h_or_week_window_at_its_limit_with_its_reset_ahead() {
        let u = |prov: &str, label: &str, limited: bool, reset: Value| {
            json!([{ "provider": prov, "windows": [
                { "label": "other", "limited": true, "resetsAt": 9_000 },
                { "label": label, "limited": limited, "resetsAt": reset } ] }])
        };
        assert!(claude_limited(
            Some(&u("Claude", "5h", true, json!(2_000))),
            1_000
        ));
        assert!(claude_limited(
            Some(&u("claude", "WEEK", true, json!(2_000))),
            1_000
        ));
        assert!(!claude_limited(
            Some(&u("Claude", "5h", false, json!(2_000))),
            1_000
        ));
        assert!(!claude_limited(
            Some(&u("Claude", "5h", true, json!(1_000))),
            1_000
        ));
        assert!(!claude_limited(
            Some(&u("Claude", "5h", true, Value::Null)),
            1_000
        ));
        assert!(!claude_limited(
            Some(&u("Codex", "5h", true, json!(2_000))),
            1_000
        ));
        assert!(!claude_limited(None, 1_000));
    }
    const H: i64 = 3_600_000;

    /// An entry as to_entry makes it: windows of (label, percent, reset).
    fn entry(at: i64, ws: &[(&str, i64, Option<i64>)], spent: Option<i64>) -> Value {
        json!({ "provider": "Claude", "at": at, "spentAt": spent, "windows": ws.iter()
            .map(|(l, p, r)| json!({ "label": l, "percent": p, "resetsAt": r })).collect::<Vec<_>>() })
    }

    #[test]
    fn spent_at_with_no_figure_before_is_a_running_5h_less_5h() {
        let at = NOW;
        // a 5h running, used: it began 5 h before its reset
        let e = entry(
            at,
            &[("5h", 40, Some(at + 3 * H)), ("week", 9, Some(at + 99 * H))],
            None,
        );
        assert_eq!(spent_at(None, &e), Some(at - 2 * H));
        // unused, no reset, a reset passed, or no 5h window: none
        for ws in [
            vec![("5h", 0, Some(at + 3 * H))],
            vec![("5h", 40, None)],
            vec![("5h", 40, Some(at - 1))],
            vec![("week", 40, Some(at + 3 * H))],
        ] {
            assert_eq!(spent_at(None, &entry(at, &ws, None)), None);
        }
    }

    #[test]
    fn spent_at_against_the_figure_before() {
        let at = NOW;
        let w = |p: i64, r: i64| {
            entry(
                at + 600_000,
                &[("5h", p, Some(r)), ("week", 10, Some(at + 99 * H))],
                None,
            )
        };
        let before = entry(
            at,
            &[
                ("5h", 40, Some(at + 3 * H)),
                ("week", 10, Some(at + 99 * H)),
            ],
            Some(at - 2 * H),
        );
        let now = at + 600_000;
        // a rise: now
        assert_eq!(spent_at(Some(&before), &w(41, at + 3 * H)), Some(now));
        // the same, or less: the stamp stays
        assert_eq!(
            spent_at(Some(&before), &w(40, at + 3 * H)),
            Some(at - 2 * H)
        );
        assert_eq!(
            spent_at(Some(&before), &w(20, at + 3 * H)),
            Some(at - 2 * H)
        );
        // the reset's minute rounding is no new window; a later reset is
        assert_eq!(
            spent_at(Some(&before), &w(40, at + 3 * H + 30_000)),
            Some(at - 2 * H)
        );
        assert_eq!(spent_at(Some(&before), &w(40, at + 8 * H)), Some(now));
        // a reset dropping the percents to 0 is not spending, whatever the
        // reset it is read with
        assert_eq!(spent_at(Some(&before), &w(0, at + 8 * H)), Some(at - 2 * H));
        // a window not there before: spending above 0 only
        let mut more = w(40, at + 3 * H);
        more["windows"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "label": "Opus week", "percent": 0, "resetsAt": null }));
        assert_eq!(spent_at(Some(&before), &more), Some(at - 2 * H));
        more["windows"][2]["percent"] = json!(3);
        assert_eq!(spent_at(Some(&before), &more), Some(now));
        // nothing before with no stamp: none
        let bare = entry(
            at,
            &[
                ("5h", 40, Some(at + 3 * H)),
                ("week", 10, Some(at + 99 * H)),
            ],
            None,
        );
        assert_eq!(spent_at(Some(&bare), &w(40, at + 3 * H)), None);
    }

    #[test]
    fn a_figure_is_stamped_once_and_kept_across_the_passes_and_a_restart() {
        let at = NOW;
        let fig = |t: i64, p: i64| entry(t, &[("5h", p, Some(at + 3 * H))], None);
        let mut held = CiMap::new();
        let mut u = vec![fig(at, 40)];
        stamp_spent(&mut held, &mut u);
        assert_eq!(u[0]["spentAt"], json!(at - 2 * H));
        // the same figure again, its stamp kept without a new look
        let mut u = vec![fig(at, 40)];
        stamp_spent(&mut held, &mut u);
        assert_eq!(u[0]["spentAt"], json!(at - 2 * H));
        // a newer one used: now; one not used: the stamp stays
        let mut u = vec![fig(at + 60_000, 41)];
        stamp_spent(&mut held, &mut u);
        assert_eq!(u[0]["spentAt"], json!(at + 60_000));
        let mut u = vec![fig(at + 120_000, 41)];
        stamp_spent(&mut held, &mut u);
        assert_eq!(u[0]["spentAt"], json!(at + 60_000));
        // a restart: the snapshot's entries are the figures held, so an
        // unchanged figure keeps its stamp and a provider with none is not
        // started over
        // (a 1.6.8 entry with no `spentAt`, and another account's Codex, are
        // no figure held)
        let snap = json!({ "header": { "usage": [u[0].clone(), { "provider": "Antigravity", "at": at,
            "spentAt": at - H, "windows": [] }, { "provider": "x" }, null,
            { "provider": "Copilot", "at": at, "windows": [] },
            { "provider": "Codex", "at": at, "spentAt": at, "home": r"C:\other", "windows": [] }] } });
        let mut c = UsageCache::default();
        c.restore_spent(Some(&snap), r"C:\cx");
        c.restore_spent(None, r"C:\cx");
        assert_eq!(c.spent.len(), 2);
        let own = json!({ "header": { "usage": [{ "provider": "Codex", "at": at, "spentAt": at,
            "home": r"C:\CX\", "windows": [] }] } });
        c.restore_spent(Some(&own), r"C:\cx");
        assert_eq!(c.spent.len(), 3);
        let mut u = vec![
            fig(at + 180_000, 41),
            json!({ "provider": "Antigravity", "at": at + 1, "windows": [] }),
        ];
        stamp_spent(&mut c.spent, &mut u);
        assert_eq!(u[0]["spentAt"], json!(at + 60_000));
        assert_eq!(u[1]["spentAt"], json!(at - H));
    }
}
