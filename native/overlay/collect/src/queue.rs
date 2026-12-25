//! The queue: ports the JobsSig block of [Invoke-ChatOverlayCycle](src/overlay-data.ps1),
//! [Get-ChatqJobs](src/queue.ps1)'s view and `First`, [Read-ChatqPrompt](src/queue.ps1),
//! [Test-ChatqJobAnswered](src/overlay-data.ps1), [Close-ChatqAnsweredJobs](src/overlay-data.ps1)
//! (read-only: it reports what it would close), [Get-ChatqBlocks](src/alerts.ps1)
//! with its scan ([Get-ChatqClaudeBlock](src/queue.ps1), [Read-ChatqUsageCache](src/queue.ps1),
//! [Get-ChatqCodexBlock](src/queue.ps1)), and [Get-ChatqEta](src/alerts.ps1)
//! with `SendAt`, and the header's `next` and counts. Pinned by
//! native/vectors/overlay-jobs.json (tests/vectors/overlay-jobs.ps1).
//!
//! The watcher's liveness is asked fresh at the blocks' look alone, as
//! Get-ChatqBlocks calls Test-ChatqWatcherAlive itself (`watcher_alive`,
//! [crate::watch::alive] in the pass).

use crate::paths::OverlayPaths;
use crate::types::{CiMap, Env, JobView, Pass, SCAN_BUDGET, TextState, ms_of_wall};
use chatq_core::blockscan;
use chatq_core::board::{self, Block, prompt_stats, read_prompt};
use chatq_core::fsx::read_json;
use chatq_core::jobs::{find_exact, get_jobs, is_continue, job_files, lane, state_in};
use chatq_core::json::{self, eq_str, ieq, to_ps_string, truthy};
use chatq_core::reserve::{self, Hold};
use chatq_core::time::{Instant, date_of_in};
use chatq_core::whyheld::WhyHeld;
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// One of `$Ctx.Answered`: what a chat's transcript was when last checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub len: i64,
    pub at: Option<NaiveDateTime>,
    pub typed_at: Option<i64>,
}

/// `$Ctx.Jobs`, `JobsSig`, `Blocks`, `BlocksAt`, `Answered`.
#[derive(Clone, Debug, Default)]
pub struct QueueCache {
    pub views: Vec<JobView>,
    pub sig: Option<String>,
    /// by lane, in Get-ChatqBlocks order
    pub blocks: Vec<(String, Block)>,
    /// None for `[datetime]::MinValue`
    pub blocks_at: Option<NaiveDateTime>,
    pub answered: CiMap<Seen>,
    /// the Rust host's own: the answered ids given to a step to close
    /// ([crate::host::act::answered_job]) - None while it is on its way,
    /// out of the views and not looked at again; Some(t) where it was not
    /// closed, left listed and not looked at again before `t`
    pub closing: CiMap<Option<NaiveDateTime>>,
}

/// One pass's queue part.
#[derive(Clone, Debug, Default)]
pub struct QueueOut {
    pub jobs: Vec<JobView>,
    /// the queued jobs (`$queued`), counted by session id; its length is
    /// not `$queued.Count` - [QueueOut::queued_count] is
    pub queued: CiMap<i32>,
    /// Get-ChatqEta's words, by job id
    pub eta: CiMap<String>,
    /// Get-ChatqEta's `SendAt`, by job id
    pub send_at: CiMap<Instant>,
    /// the ids Close-ChatqAnsweredJobs would close
    pub would_close: Vec<String>,
    /// header `next`
    pub next: Option<String>,
    pub running: i32,
    pub queued_count: i32,
    pub needs_input: i32,
    /// the last of `"queue: <message>"` and `"answered jobs: <message>"`;
    /// the message is Rust's, so compare the prefix only
    pub error: Option<String>,
}

/// What [Find-ChatTailRecords](src/overlay-data.ps1) then
/// [Get-ChatTypedAt](src/overlay-data.ps1) make of a transcript: the newest
/// typed prompt or command, epoch ms; Err where the read throws.
pub type TailTyped<'a> = &'a dyn Fn(&Path) -> Result<Option<i64>, String>;

/// .NET ticks of 1970-01-01.
const EPOCH_TICKS: i128 = 621_355_968_000_000_000;

// ---------------------------------------------------------------- jobs

/// The JobsSig: `"<count>|<max LastWriteTimeUtc.Ticks>"` over the
/// queue's `*.json` files, `''` with no queue folder.
pub fn jobs_sig(queue_dir: &Path) -> String {
    if !queue_dir.exists() {
        return String::new();
    }
    let files = job_files(queue_dir);
    let max = files
        .iter()
        .filter_map(|f| fs::metadata(f).and_then(|m| m.modified()).ok())
        .map(ticks_of)
        .fold(0_i128, i128::max);
    format!("{}|{max}", files.len())
}

/// A file time as `LastWriteTimeUtc.Ticks`.
pub(crate) fn ticks_of(t: SystemTime) -> i128 {
    let since = match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i128 / 100,
        Err(e) => -(e.duration().as_nanos() as i128 / 100),
    };
    since + EPOCH_TICKS
}

/// Get-ChatqJobs, queued, running and needing input, each as
/// `@{ Job; First }`: `continue` for a continue, else the prompt file's
/// first line (`''` for none, no `promptFile` or a folder included). Err
/// where a prompt file that is there does not read: the cycle then keeps
/// its old views.
pub fn read_views(queue_dir: &Path, env: &Env) -> Result<Vec<JobView>, String> {
    let dir = queue_dir.to_string_lossy();
    let mut out = Vec::new();
    for j in get_jobs(queue_dir, env.fl, env.zone) {
        if !state_in(&j, &["queued", "running", "needs-input"]) {
            continue;
        }
        let first = if is_continue(json::get(Some(&j), "kind")) {
            "continue".to_string()
        } else {
            let p = read_prompt(&dir, &j).map_err(|e| e.to_string())?;
            prompt_stats(&p.unwrap_or_default()).first
        };
        out.push(JobView { job: j, first });
    }
    Ok(out)
}

/// `$j.<name>`
pub(crate) fn prop<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    json::get(Some(v), name)
}

/// `[string]$j.<name>`
fn str_of(v: &Value, name: &str) -> String {
    to_ps_string(prop(v, name))
}

/// `$j.state -eq <state>`
fn is(j: &Value, state: &str) -> bool {
    eq_str(prop(j, "state"), state)
}

/// `if ($t)` of an epoch-ms value: 0 is none.
fn some_ms(v: Option<i64>) -> Option<i64> {
    v.filter(|&n| n != 0)
}

// ---------------------------------------------------------------- answered

/// Test-ChatqJobAnswered: a job on needs-input whose chat was typed into
/// (`typed_at`, epoch ms) strictly after it stopped (`endedAt`).
pub fn job_answered(job: &Value, typed_at: Option<i64>, env: &Env) -> bool {
    if job.is_null() || !is(job, "needs-input") {
        return false;
    }
    let Some(typed) = some_ms(typed_at) else {
        return false;
    };
    let Some(end) = date_of_in(prop(job, "endedAt"), env.fl, env.zone) else {
        return false;
    };
    // ConvertTo-ChatOverlayMs of the local DateTime ConvertTo-ChatqDate made
    typed > ms_of_wall(&env.zone.wall(end), env.zone)
}

/// Close-ChatqAnsweredJobs, read-only: the ids it would close. The
/// transcript of a chat not open is read through
/// [crate::tail::find_tail_records] and [crate::tail::typed_at].
pub fn answered_ids(
    cache: &mut QueueCache,
    texts: &TextState,
    queue_dir: &Path,
    wall_now: NaiveDateTime,
    env: &Env,
) -> Result<Vec<String>, String> {
    let tail = |p: &Path| real_tail(p, env);
    answered_ids_with(cache, texts, queue_dir, wall_now, env, &tail)
}

fn real_tail(p: &Path, env: &Env) -> Result<Option<i64>, String> {
    crate::tail::find_tail_records(p, 0, SCAN_BUDGET, false, env)
        .map(|r| crate::tail::typed_at(&r))
        .map_err(|e| e.to_string())
}

/// [answered_ids] with the transcript read given: what each of
/// `cache.views` that waits on you in a Claude chat would be closed for -
/// typed into since it stopped, by the open chat's `TypedAt` or, for one
/// not open, its transcript's tail, read once it changed since the job
/// stopped and at most once a minute (`cache.answered`) - and that the
/// queue, read again, still has waiting. Nothing is written; the ids'
/// `answered` entries go, as Close removes them. Err as Close throws
/// (a transcript read failing), with the cache as far as it got.
pub fn answered_ids_with(
    cache: &mut QueueCache,
    texts: &TextState,
    queue_dir: &Path,
    wall_now: NaiveDateTime,
    env: &Env,
    tail: TailTyped,
) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let views: Vec<Value> = cache.views.iter().map(|v| v.job.clone()).collect();
    for j in &views {
        if j.is_null()
            || !is(j, "needs-input")
            || !eq_str(prop(j, "provider"), "claude")
            || !truthy(prop(j, "sessionId"))
        {
            continue;
        }
        let id = str_of(j, "id");
        match cache.closing.get(&id) {
            Some(None) => continue,
            Some(Some(t)) if wall_now < *t => continue,
            Some(Some(_)) => {
                cache.closing.remove(&id);
            }
            None => {}
        }
        let mut typed = texts
            .text
            .get(&str_of(j, "sessionId"))
            .and_then(|t| t.typed_at);
        if some_ms(typed).is_none() && truthy(prop(j, "path")) {
            let seen = cache.answered.get(&id).cloned();
            let path = PathBuf::from(str_of(j, "path"));
            let meta = fs::metadata(&path).ok().filter(|m| m.is_file());
            let end = date_of_in(prop(j, "endedAt"), env.fl, env.zone);
            let moved = match (&meta, end) {
                (Some(m), Some(end)) => m
                    .modified()
                    .ok()
                    .is_some_and(|t| env.zone.wall(instant_of(t)) > env.zone.wall(end)),
                _ => false,
            };
            let len = meta.as_ref().map_or(0, |m| m.len() as i64);
            let due = match &seen {
                None => true,
                Some(s) => {
                    s.len != len && s.at.is_none_or(|at| wall_now - at >= Duration::seconds(60))
                }
            };
            if moved && due {
                typed = tail(&path)?;
                let s = Seen {
                    len,
                    at: Some(wall_now),
                    typed_at: typed,
                };
                cache.answered.insert(id.clone(), s);
            } else if let Some(s) = seen {
                typed = s.typed_at;
            }
        }
        if !job_answered(j, typed, env) {
            continue;
        }
        // Find-ChatqJob -Exact: a fresh read of the whole queue
        let all = get_jobs(queue_dir, env.fl, env.zone);
        match find_exact(&all, &id) {
            Some(cur) if is(cur, "needs-input") => {}
            _ => continue,
        }
        cache.answered.remove(&id);
        out.push(id);
    }
    Ok(out)
}

fn instant_of(t: SystemTime) -> Instant {
    DateTime::<Utc>::from(t)
}

// ---------------------------------------------------------------- blocks

/// Get-ChatqBlocks. A watcher that is not listening and runs
/// (`watcher_alive`, asked only then, as PowerShell's `-and`): its state.json's
/// view ([board::blocks]). Otherwise the scan ([blockscan::lanes]). Empty
/// where PowerShell throws (the cycle's catch).
pub fn get_blocks(
    paths: &OverlayPaths,
    watcher_alive: &dyn Fn() -> bool,
    now: Instant,
    env: &Env,
) -> Vec<(String, Block)> {
    let state = read_json(&paths.core.state(), env.fl);
    if !truthy(json::get(state.as_ref(), "listening")) && watcher_alive() {
        return board::blocks(state.as_ref(), now, env.fl, env.zone);
    }
    let jobs = get_jobs(Path::new(&paths.core.queue), env.fl, env.zone);
    blockscan::lanes(&jobs, now, &env.scan()).unwrap_or_default()
}

// ---------------------------------------------------------------- eta

/// Get-ChatqSlots: state.json's `slots`, the N the watcher runs with ([board::slots]):
/// 1 where it has none, as the PowerShell watcher's and an older chatqd's do not.
pub fn slots(paths: &OverlayPaths, env: &Env) -> u32 {
    board::slots(read_json(&paths.core.state(), env.fl).as_ref())
}

/// Get-ChatqEta: the words and `SendAt` by job id. `SendAt` holds the
/// time of each job whose words are a clock time of its own: none tied
/// after another, none of a deferral's words, an overload, `after #n` or
/// `next`. Port of [board::eta], which has no `SendAt`, and its `slots`: the
/// N the watcher runs with ([slots]), whose chain of `after #n` and times
/// said once are [board::behind]'s.
pub fn eta_send_at(
    jobs: &[JobView],
    blocks: &[(String, Block)],
    slots: u32,
    now: Instant,
    env: &Env,
) -> (CiMap<String>, CiMap<Instant>) {
    eta_held(jobs, blocks, &[], slots, now, env)
}

/// [eta_send_at] with `reserve`, each lane's usage reserve hold
/// ([reserve::holds]), as [board::eta] takes it: a job not sent now waits for
/// the hold too, and says `keeps 20% of 5h` when that is the last it waits
/// for - without it a held job's row read `next` with no why.
pub fn eta_held(
    jobs: &[JobView],
    blocks: &[(String, Block)],
    reserve: &[(String, Hold)],
    slots: u32,
    now: Instant,
    env: &Env,
) -> (CiMap<String>, CiMap<Instant>) {
    let (fl, zone) = (env.fl, env.zone);
    let mut eta = CiMap::new();
    let mut send_at = CiMap::new();
    // the runs, then each free job after them: what holds the places; at 1
    // the first run alone, as it was
    let mut chain: Vec<&Value> = jobs
        .iter()
        .map(|v| &v.job)
        .filter(|j| is(j, "running"))
        .take(if slots > 1 { usize::MAX } else { 1 })
        .collect();
    let mut tied: CiMap<Vec<&Value>> = CiMap::new();
    let blocks: CiMap<&Block> = blocks.iter().map(|(k, b)| (k.clone(), b)).collect();
    for j in jobs
        .iter()
        .map(|v| &v.job)
        .filter(|j| state_in(j, &["queued", "running"]))
    {
        let id = str_of(j, "id");
        if is(j, "running") {
            eta.insert(id, "running".to_string());
            continue;
        }
        let lane = lane(j);
        let date = |name: &str| date_of_in(prop(j, name), fl, zone);
        let mut times = Vec::new();
        let mut why: Option<String> = None;
        match blocks.get(&lane) {
            Some(b) if eq_str(Some(&b.kind), "overloaded") => why = Some("overloaded".into()),
            Some(Block { until: Some(u), .. }) => times.push(*u + Duration::minutes(1)),
            _ => {}
        }
        if let Some(nb) = date("notBefore") {
            times.push(nb);
        }
        let du = date("deferUntil");
        let mut words = None;
        if let Some(d) = du.filter(|d| *d > now) {
            times.push(d);
            words = defer_why(j, now, env);
            if why.is_none() {
                why = Some(if eq_str(prop(j, "deferWhy"), "vscode") {
                    "open in VS Code".to_string()
                } else {
                    words.clone().unwrap_or_else(|| "chat busy".to_string())
                });
            }
        }
        if let Some(ra) = date("retryAt").filter(|r| *r > now) {
            times.push(ra);
            if why.is_none() {
                why = Some("retry".to_string());
            }
        }
        // the usage reserve holds every job but one sent now
        let rv = reserve::of_lane(reserve, &lane)
            .filter(|h| h.until > now && !truthy(prop(j, "sendNow")));
        if let Some(h) = rv {
            times.push(h.until);
        }
        let at = times.iter().copied().filter(|t| *t > now).max();
        // its words only when it is what the job waits for last
        if let Some(h) = rv.filter(|h| Some(h.until) == at && why.as_deref() != Some("overloaded"))
        {
            why = Some(h.why.clone());
        }
        let said = words
            .as_ref()
            .filter(|w| why.as_deref().is_some_and(|y| ieq(y, w)) && at == du);
        let text = if why.as_deref() == Some("overloaded") {
            format!("when {} is back", env.culture.provider_name(&lane, fl))
        } else if let Some(w) = said {
            w.clone()
        } else if let Some(at) = at {
            let mut s = clock_time(at, now, env);
            let mut group = tied.get(&s).cloned().unwrap_or_default();
            match board::behind(&group, slots, board::chat_key(j).as_deref()) {
                Some(b) => s = format!("after #{}", str_of(b, "seq")),
                None => {
                    send_at.insert(id.clone(), at);
                }
            }
            group.push(j);
            tied.insert(clock_time(at, now, env), group);
            match &why {
                Some(w) => format!("{s} ({w})"),
                None => s,
            }
        } else if let Some(b) = board::behind(&chain, slots, board::chat_key(j).as_deref()) {
            format!("after #{}", str_of(b, "seq"))
        } else {
            "next".to_string()
        };
        if at.is_none() && why.is_none() {
            chain.push(j);
        }
        eta.insert(id, text);
    }
    (eta, send_at)
}

/// Format-ChatqDeferWhy
fn defer_why(j: &Value, now: Instant, env: &Env) -> Option<String> {
    WhyHeld::of_defer(j, now, env.fl, env.zone).shown()
}

/// Format-ChatqClockTime: `13:00` on the day of `now`, `Tue 13:00` on any
/// other, invariant.
fn clock_time(at: Instant, now: Instant, env: &Env) -> String {
    let (a, n) = (env.zone.wall(at), env.zone.wall(now));
    let fmt = if a.date() == n.date() {
        "%H:%M"
    } else {
        "%a %H:%M"
    };
    a.format(fmt).to_string()
}

/// The header's `next`: the words of the first queued job that has any.
pub fn next_of(jobs: &[JobView], eta: &CiMap<String>) -> Option<String> {
    jobs.iter()
        .map(|v| &v.job)
        .filter(|j| is(j, "queued"))
        .find_map(|j| eta.get(&str_of(j, "id")).filter(|e| !e.is_empty()).cloned())
}

// ---------------------------------------------------------------- pass

/// The cycle's queue part: the views read again when the sig changed (the
/// old ones kept where that read fails), the answered jobs taken out, the
/// blocks (none with nothing queued, else refreshed each 60 s), and the
/// words, `SendAt`, `next` and counts.
pub fn pass(
    cache: &mut QueueCache,
    paths: &OverlayPaths,
    texts: &TextState,
    pass: &Pass,
    env: &Env,
    watcher_alive: &dyn Fn() -> bool,
) -> QueueOut {
    let tail = |p: &Path| real_tail(p, env);
    pass_with(cache, paths, texts, pass, env, watcher_alive, &tail)
}

/// [pass] with the transcript read given.
pub fn pass_with(
    cache: &mut QueueCache,
    paths: &OverlayPaths,
    texts: &TextState,
    pass: &Pass,
    env: &Env,
    watcher_alive: &dyn Fn() -> bool,
    tail: TailTyped,
) -> QueueOut {
    let queue_dir = Path::new(&paths.core.queue);
    let mut error = None;
    let sig = jobs_sig(queue_dir);
    if cache.sig.as_deref() != Some(sig.as_str()) {
        cache.sig = Some(sig);
        match read_views(queue_dir, env) {
            Ok(v) => cache.views = v,
            Err(e) => error = Some(format!("queue: {e}")),
        }
        cache.blocks_at = None;
    }
    let mut would_close = Vec::new();
    match answered_ids_with(cache, texts, queue_dir, pass.wall, env, tail) {
        Ok(gone) => {
            cache
                .views
                .retain(|v| !gone.iter().any(|g| ieq(g, &str_of(&v.job, "id"))));
            would_close = gone;
        }
        Err(e) => error = Some(format!("answered jobs: {e}")),
    }
    // the ones a step closes, gone as they would be had it closed them
    let closing = &cache.closing;
    cache
        .views
        .retain(|v| !matches!(closing.get(&str_of(&v.job, "id")), Some(None)));
    let mut queued: CiMap<i32> = CiMap::new();
    let mut queued_count = 0;
    for v in cache.views.iter().filter(|v| is(&v.job, "queued")) {
        queued_count += 1;
        let sid = str_of(&v.job, "sessionId");
        let n = queued.get(&sid).copied().unwrap_or(0);
        queued.insert(sid, n + 1);
    }
    if queued_count == 0 {
        cache.blocks.clear();
    } else if cache
        .blocks_at
        .is_none_or(|at| pass.wall - at >= Duration::seconds(60))
    {
        cache.blocks = get_blocks(paths, watcher_alive, pass.now, env);
        cache.blocks_at = Some(pass.wall);
    }
    let jobs = cache.views.clone();
    let (eta, send_at) = if jobs.is_empty() {
        (CiMap::new(), CiMap::new())
    } else {
        // read each pass, not with the blocks: the hold moves with the usage
        // figure and with `chatq -Reserve`
        let waiting: Vec<Value> = jobs
            .iter()
            .filter(|v| is(&v.job, "queued"))
            .map(|v| v.job.clone())
            .collect();
        let held = reserve::holds(&paths.core, &waiting, pass.now, env.fl);
        eta_held(
            &jobs,
            &cache.blocks,
            &held,
            slots(paths, env),
            pass.now,
            env,
        )
    };
    let next = next_of(&jobs, &eta);
    let count = |s: &str| jobs.iter().filter(|v| is(&v.job, s)).count() as i32;
    QueueOut {
        running: count("running"),
        needs_input: count("needs-input"),
        queued_count,
        queued,
        eta,
        send_at,
        would_close,
        next,
        error,
        jobs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_codex_held_job_says_whose_window_to_reload() {
        let env = Env::real(chatq_core::time::Flavour::Desktop);
        let now = Utc::now();
        let said = "held by VS Code's Codex extension - reload its window";
        for why in ["codex-held", "Codex-Held"] {
            let job = serde_json::json!({ "deferWhy": why });
            assert_eq!(defer_why(&job, now, &env).as_deref(), Some(said));
        }
    }

    #[test]
    fn an_antigravity_held_job_says_to_close_the_other_session() {
        let env = Env::real(chatq_core::time::Flavour::Desktop);
        let now = Utc::now();
        let said = "open in another Antigravity session - close it there";
        for why in ["antigravity-held", "Antigravity-Held"] {
            let job = serde_json::json!({ "deferWhy": why });
            assert_eq!(defer_why(&job, now, &env).as_deref(), Some(said));
        }
    }

    #[test]
    fn a_job_the_usage_reserve_holds_says_why_on_its_row() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-queue-reserve");
        let _ = fs::remove_dir_all(&d);
        let data = d.join("data");
        fs::create_dir_all(data.join("queue")).unwrap();
        for (id, seq, now) in [("AA", 1, false), ("BB", 2, true)] {
            let job = serde_json::json!({ "id": id, "seq": seq, "state": "queued",
                "provider": "claude", "kind": "continue", "sendNow": now });
            fs::write(
                data.join("queue").join(format!("{id}.json")),
                job.to_string(),
            )
            .unwrap();
        }
        let now = DateTime::parse_from_rfc3339("2026-10-20T12:00:00Z")
            .unwrap()
            .to_utc();
        let reset = (now + Duration::hours(1)).timestamp_millis();
        let usage = serde_json::json!({ "header": { "usage": [{ "provider": "claude",
            "at": now.timestamp_millis(),
            "windows": [{ "label": "5h", "percent": 85, "resetsAt": reset }] }] } });
        fs::write(data.join("overlay.json"), usage.to_string()).unwrap();
        let home = d.join("home");
        let env = Env {
            fl: chatq_core::time::Flavour::Desktop,
            zone: chatq_core::time::Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap()),
            culture: chatq_core::culture::Culture::invariant(),
            claude_home: home.join(".claude"),
            codex_home: home.join(".codex"),
            copilot_home: home.join(".copilot"),
            user_home: home,
        };
        let paths = OverlayPaths::from_data(&data.to_string_lossy());
        let rows = || {
            let pass = Pass::start(now, env.zone);
            let mut cache = QueueCache::default();
            let texts = TextState::default();
            let q = pass_with(&mut cache, &paths, &texts, &pass, &env, &|| false, &|_| {
                Ok(None)
            });
            let at = |id: &str| q.send_at.get(id).copied();
            (q.eta.get("AA").cloned(), q.eta.get("BB").cloned(), at("AA"))
        };
        let next = Some("next".to_string());
        // no reserve set: as before
        let behind = Some("after #1".to_string());
        assert_eq!(rows(), (next.clone(), behind, None));
        let cfg = serde_json::json!({ "usage": { "reserve": { "5h": 20 } } });
        fs::write(data.join("config.json"), cfg.to_string()).unwrap();
        let held = Some("13:01 (keeps 20% of 5h)".to_string());
        let until = now + Duration::minutes(61);
        // the one sent now is not held
        assert_eq!(rows(), (held, next, Some(until)));
    }

    #[test]
    fn an_answered_id_on_its_way_or_held_back_is_not_looked_at() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-queue-closing");
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let job = serde_json::json!({ "id": "AB", "state": "needs-input", "provider": "claude",
            "sessionId": "S1", "endedAt": "2020-01-01T00:00:00Z" });
        fs::write(d.join("AB.json"), job.to_string()).unwrap();
        let mut texts = TextState::default();
        texts.text.insert(
            "S1",
            crate::types::TextEntry {
                typed_at: Some(1_900_000_000_000),
                ..Default::default()
            },
        );
        let env = Env::real(chatq_core::time::Flavour::Desktop);
        let tail = |_: &Path| -> Result<Option<i64>, String> { panic!("no tail read") };
        let mut cache = QueueCache {
            views: vec![JobView {
                job,
                ..JobView::default()
            }],
            ..QueueCache::default()
        };
        let now = chrono::NaiveDate::from_ymd_opt(2026, 1, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        let ids =
            |c: &mut QueueCache, at| answered_ids_with(c, &texts, &d, at, &env, &tail).unwrap();
        assert_eq!(ids(&mut cache, now), ["AB"]);
        // on its way: not asked again, however long
        cache.closing.insert("ab", None);
        assert!(ids(&mut cache, now + Duration::days(1)).is_empty());
        // held back: not before its time, then once more, the hold gone
        cache
            .closing
            .insert("AB", Some(now + Duration::seconds(60)));
        assert!(ids(&mut cache, now + Duration::seconds(59)).is_empty());
        assert_eq!(ids(&mut cache, now + Duration::seconds(60)), ["AB"]);
        assert!(!cache.closing.contains_key("AB"));
        let _ = fs::remove_dir_all(&d);
    }
}
