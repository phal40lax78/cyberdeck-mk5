//! The look's two writes to the job store, done by the host itself: the
//! `look-queue` op of the host's act step. [crate::lookqueue]
//! picks the candidates; this decides again, as the step did, from what is on
//! disk and in `args` - `procs` (the processes the host found), `crash` (the
//! restart rows) and `auto` (the cut-off rows) - so that one vector
//! (native/vectors/overlay-lookqueue-step.json) feeds both.
//!
//! The continues someone asks for write it here too: the console's
//! ([ask_continue]) and the reset ask's, from the panel, the tray, the menu
//! or its timer ([ask_go]).
//!
//! The crash continue is [crash_continue] The auto scan is [overlay_auto] (the
//! auto pass with its scan), which runs [auto_scan] and [new_auto_job]; the
//! first continue it queued is said by [announce].
//!
//! What differs from the step, on purpose:
//! - the claude home is the caller's [Env], not `args.claudeHome`;
//! - an `Err` is what the step throws outside its own try: a pid in `procs`
//!   or in the registry that does not cast. Nothing was written then.
//!   The step's `crash continue: <msg>` line, for a throw out of
//!   the crash continue, has no Rust twin: that function catches all.

use crate::actions::{ActEnv, Out, ask_watch, balloon, update_auto};
use crate::autostate::{AutoCtx, PassIn, held_for_ask, read_auto, wanted};
use crate::config::{Plat, read_overlay_config};
use crate::cutoff::{cut_key, ticks_of_instant};
use crate::host::act::Acted;
use crate::jobrow::{Continued, Requested, continue_chats};
use crate::marks;
use crate::paths::OverlayPaths;
use crate::queue::{eta_send_at, get_blocks, slots};
use crate::registry::{RegistryCache, is_session_alive, read_registry};
use crate::types::{
    AutoState, CiMap, CiSet, CutOff, Entry, Env, JobView, Proc, RestartTask, Seams,
};
use crate::words::continue_say;
use chatq_core::autoscan::scan::{Inputs as ScanInputs, Row};
use chatq_core::autoscan::{AutoEnv, Source};
use chatq_core::jobs::{get_jobs, ps_int};
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::paths::join;
use chatq_core::time::{Instant, parse_stamp_in, stamp_utc};
use regex::Regex;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::LazyLock;

/// FILETIME at 1970-01-01.
const FILETIME_UNIX: u64 = 116_444_736_000_000_000;
/// `$at -match '^\d|^[A-Z][a-z]{2} '` (`-match` is case-blind): a time, as
/// against `after #11` or `next`.
static TIMEISH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:\d|[A-Z][a-z]{2} )").expect("a time"));

/// What the step asks the watcher with (the watcher request's
/// `-Wake`: Err is what it throws. The host's is [crate::jobrow::request_watcher].
pub type Watcher<'a> = &'a dyn Fn(&str) -> Result<(), String>;

/// What [look_queue] reads before it writes anything.
struct Inputs {
    /// `$now`
    now: Instant,
    /// `$ctx.Jobs`: the jobs queued, running or needing input, in the queue
    /// order, as the step read them. The crash continue does not change it
    /// (it only clears `JobsSig`), so the auto scan reads the same
    jobs: Vec<Value>,
    /// `$alive`: the registry's entries alive, of every kind
    alive: Vec<Entry>,
    /// `$held`: the chats open where their own claude continues them
    held: CiSet,
    /// `$ctx.AskState`: the cut-offs answered, the old markers pruned
    asked: CiSet,
}

/// `@($A.<name>)`: a list, one item, or none.
fn list<'a>(args: &'a Value, name: &str) -> Vec<&'a Value> {
    match get(Some(args), name) {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
    }
}

fn cast_error(v: Option<&Value>) -> String {
    format!(
        "Cannot convert value \"{}\" to type \"System.Int32\".",
        to_ps_string(v)
    )
}

/// A date field of the step's args: an ISO stamp.
fn date(act: &ActEnv, v: Option<&Value>) -> Option<Instant> {
    parse_stamp_in(v?.as_str()?, act.fl, act.zone)
}

/// `$Ctx.Config.autoContinueCrash`, `autoContinueCrash` of config.json: off
/// where it cannot be read.
fn crash_on(act: &ActEnv) -> bool {
    let cfg = chatq_core::config::read_config(&act.paths.config(), act.fl);
    crate::config::auto_continue_crash(&cfg, act.fl).unwrap_or(false)
}

/// What the step reads of the machine: `args.procs` as the table the live
/// chats are found in, the registry kept to the chats alive, the open jobs,
/// the cut-offs answered (their old markers pruned, as the answers' read
/// does).
fn inputs(act: &ActEnv, env: &Env, args: &Value) -> Result<Inputs, String> {
    let now = (act.now)();
    let mut procs: HashMap<u32, Proc> = HashMap::new();
    for p in list(args, "procs") {
        if !truthy(Some(p)) {
            continue;
        }
        let pid =
            ps_int(get(Some(p), "pid"), act.fl).ok_or_else(|| cast_error(get(Some(p), "pid")))?;
        let Ok(pid) = u32::try_from(pid) else {
            continue;
        };
        let created = date(act, get(Some(p), "start")).and_then(|t| {
            let ticks = u64::try_from(t.timestamp()).ok()? * 10_000_000
                + u64::from(t.timestamp_subsec_nanos() / 100);
            Some(FILETIME_UNIX + ticks)
        });
        procs.insert(
            pid,
            Proc {
                pid,
                parent: ps_int(get(Some(p), "parent"), act.fl)
                    .and_then(|n| u32::try_from(n).ok())
                    .unwrap_or(0),
                name: to_ps_string(get(Some(p), "name")),
                created,
            },
        );
    }
    let entries = read_registry(
        &env.claude_home.join("sessions"),
        &mut RegistryCache::default(),
        act.fl,
    )?;
    let seams = Seams::real();
    let alive: Vec<_> = entries
        .into_iter()
        .filter(|e| {
            !e.session_id.is_empty() && is_session_alive(e, &procs, act.zone, &seams, act.fl)
        })
        .collect();
    let jobs = get_jobs(&act.paths.queue_dir(), act.fl, act.zone)
        .into_iter()
        .filter(|j| {
            let state = to_ps_string(get(Some(j), "state"));
            ["queued", "running", "needs-input"]
                .iter()
                .any(|s| ieq(&state, s))
        })
        .collect();
    let auto = auto_dir(act);
    marks::prune(&auto, now);
    Ok(Inputs {
        now,
        jobs,
        held: held_for_ask(&alive),
        asked: marks::keys(&auto, ".json", now),
        alive,
    })
}

fn auto_dir(act: &ActEnv) -> PathBuf {
    PathBuf::from(join(&act.paths.data, "auto"))
}

/// One row as ask::step_row sends it. A restart (`why` exactly) has its mid -
/// a bool since the step fix, where `[bool]"False"` read as true - host pid,
/// cause and tasks.
fn cut_off_row(act: &ActEnv, r: &Value) -> Row {
    let s = |name: &str| to_ps_string(get(Some(r), name));
    let at = date(act, get(Some(r), "at"));
    let resets = date(act, get(Some(r), "resetsAt"));
    let mut cut = CutOff {
        id: s("id"),
        title: s("title"),
        group: s("group"),
        why: s("why"),
        path: s("path"),
        cwd: s("cwd"),
        limit_uuid: s("limitUuid"),
        at: at.map(|t| t.timestamp_millis()),
        at_ticks: at.map(ticks_of_instant),
        resets_at: resets.map(|t| t.timestamp_millis()),
        ..CutOff::default()
    };
    if cut.why == "restart" {
        cut.mid = get(Some(r), "mid") == Some(&Value::Bool(true));
        cut.host_pid = ps_int(get(Some(r), "hostPid"), act.fl).unwrap_or(0);
        cut.cause = s("cause");
        cut.tasks = list(r, "tasks")
            .into_iter()
            .filter(|t| truthy(Some(t)))
            .map(|t| RestartTask {
                kind: to_ps_string(get(Some(t), "kind")),
                id: to_ps_string(get(Some(t), "id")),
                note: to_ps_string(get(Some(t), "note")),
            })
            .collect();
    }
    Row { cut, at, resets }
}

/// The answer's extra for the rows and their keys: the chat and the reset, and
/// `why` for a restart.
fn ask_extra(rows: &[&Row], keys: &[String]) -> CiMap<Map<String, Value>> {
    let mut out = CiMap::new();
    for (r, k) in rows.iter().zip(keys) {
        let mut x = Map::new();
        x.insert("sessionId".into(), r.cut.id.clone().into());
        x.insert(
            "resetsAt".into(),
            r.resets.map_or(Value::Null, |t| stamp_utc(t).into()),
        );
        if ieq(&r.cut.why, "restart") {
            x.insert("why".into(), "restart".into());
        }
        out.insert(k.clone(), x);
    }
    out
}

/// The crash continue: each chat a VS Code restart cut off - every restart
/// row, whatever took the window - with no job queued or running, not
/// answered, not set to never and not open where its own claude continues it,
/// is continued ([continue_chats], `why` restart), the watcher asked, and the
/// chat marked answered with source crash. Returns the keys continued. Never
/// fails: a throw is logged.
fn crash_continue(
    act: &ActEnv,
    env: &Env,
    i: &Inputs,
    rows: &[Row],
    watcher: Watcher,
    log: &mut Out,
) -> Vec<String> {
    match try_crash_continue(act, env, i, rows, watcher, log) {
        Ok(keys) => keys,
        Err(e) => {
            (log.always)(format!("crash: {e}"));
            Vec::new()
        }
    }
}

fn try_crash_continue(
    act: &ActEnv,
    env: &Env,
    i: &Inputs,
    rows: &[Row],
    watcher: Watcher,
    log: &mut Out,
) -> Result<Vec<String>, String> {
    let mut busy = CiSet::new();
    for j in &i.jobs {
        let state = to_ps_string(get(Some(j), "state"));
        let sid = get(Some(j), "sessionId");
        if (ieq(&state, "queued") || ieq(&state, "running")) && truthy(sid) {
            busy.insert(to_ps_string(sid), ());
        }
    }
    let auto = auto_dir(act);
    let mut cfg = None;
    let mut items: Vec<&Row> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    for r in rows {
        let c = &r.cut;
        if !ieq(&c.why, "restart") {
            continue;
        }
        let Some(key) = cut_key(c) else { continue };
        if c.id.is_empty()
            || busy.contains_key(&c.id)
            || i.asked.contains_key(&key)
            || i.held.contains_key(&c.id)
        {
            continue;
        }
        if cfg.is_none() {
            cfg = Some(read_auto(
                &act.paths.config(),
                &act.paths.auto_state(),
                act.fl,
                act.zone,
            )?);
        }
        if cfg
            .as_ref()
            .and_then(|a| a.chats.get(&c.id))
            .is_some_and(|p| ieq(&p.auto, "never"))
        {
            continue;
        }
        items.push(r);
        keys.push(key);
    }
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let cuts: Vec<CutOff> = items.iter().map(|r| r.cut.clone()).collect();
    let res = continue_chats(act, env, &cuts);
    let mut out: Vec<String> = Vec::new();
    let mut seqs = CiMap::new();
    for (r, k) in items.iter().zip(&keys) {
        let job = res
            .queued
            .iter()
            .find(|j| ieq(&to_ps_string(get(Some(j), "sessionId")), &r.cut.id));
        if let Some(j) = job {
            out.push(k.clone());
            seqs.insert(
                k.clone(),
                vec![get(Some(j), "seq").and_then(Value::as_i64).unwrap_or(0)],
            );
        }
    }
    if !out.is_empty() {
        if let Err(e) = watcher("poke") {
            (log.quiet)(format!("crash: the watcher: {e}"));
        }
        marks::save_answer(
            &auto,
            &out,
            "continue",
            "crash",
            &seqs,
            &ask_extra(&items, &keys),
            (act.now)(),
        );
        let said: Vec<String> = res
            .queued
            .iter()
            .map(|j| format!("#{}", to_ps_string(get(Some(j), "seq"))))
            .collect();
        (log.always)(format!(
            "crash: continued {} - {}",
            out.len(),
            said.join(" ")
        ));
    }
    if !res.fails.is_empty() {
        (log.quiet)(format!(
            "crash: could not continue: {}",
            res.fails.join("; ")
        ));
    }
    Ok(out)
}

/// The console's Continue: `items` (ask::step_row's rows, a restart's as the
/// collector's row of it) continued ([continue_chats]), the watcher poked once
/// if any got a job, and the chats of `ask` (ask::Ask::to_step_json, null with
/// none) that got a job or had one marked answered - `continue`, source
/// `console`, the new jobs' numbers. A chat that failed stays unanswered. Done
/// always. request {stale: false, queued, had, fails, watcher}: the counts and
/// failures the host says in the console ([crate::words::continue_say]).
pub fn ask_continue(
    act: &ActEnv,
    env: &Env,
    items: &[Value],
    ask: &Value,
    watcher: Watcher,
    out: &mut Out,
) -> Acted {
    let cuts: Vec<CutOff> = items.iter().map(|r| cut_off_row(act, r).cut).collect();
    let res = if cuts.is_empty() {
        Continued::default()
    } else {
        continue_chats(act, env, &cuts)
    };
    if !res.queued.is_empty()
        && let Err(e) = watcher("poke")
    {
        (out.quiet)(format!("ask: the watcher: {e}"));
    }
    let rows: Vec<Row> = list(ask, "items")
        .into_iter()
        .map(|r| cut_off_row(act, r))
        .collect();
    let aks: Vec<String> = list(ask, "keys")
        .into_iter()
        .map(|k| to_ps_string(Some(k)))
        .collect();
    let mut keys: Vec<String> = Vec::new();
    let mut seqs = CiMap::new();
    for (r, k) in rows.iter().zip(&aks) {
        let job = res
            .queued
            .iter()
            .find(|j| ieq(&to_ps_string(get(Some(j), "sessionId")), &r.cut.id));
        if let Some(j) = job {
            keys.push(k.clone());
            seqs.insert(
                k.clone(),
                vec![get(Some(j), "seq").and_then(Value::as_i64).unwrap_or(0)],
            );
        } else if res.had.iter().any(|h| ieq(h, &r.cut.id)) {
            keys.push(k.clone());
        }
    }
    if !keys.is_empty() {
        let all: Vec<&Row> = rows.iter().collect();
        marks::save_answer(
            &auto_dir(act),
            &keys,
            "continue",
            "console",
            &seqs,
            &ask_extra(&all, &aks),
            (act.now)(),
        );
        (out.always)(format!(
            "ask: continued from the console - {} of {}",
            keys.len(),
            rows.len()
        ));
    }
    Acted {
        done: true,
        say: Vec::new(),
        request: json!({ "stale": false, "queued": res.queued.len(), "had": res.had.len(),
            "fails": res.fails, "watcher": "none" }),
    }
}

/// The panel's and the timer's Continue, the `ask-answer` step's `continue`
/// (the host's act step): the chats of `ask` (ask::Ask::to_step_json, null
/// with none) named by `keys` continued ([continue_chats]), the watcher asked
/// once if any got a job, each chat with a job marked answered - one that had
/// one already with every seq it has waiting or running - the words said, and
/// the watcher asked for watched ([ask_watch]). None of `keys` in the ask:
/// stale, nothing done. Done: not stale. request {stale, queued, watcher}. Not
/// [ask_continue], whose chats are the console's and which follows no watcher
/// of its own. Vector: native/vectors/overlay-ask-answer.json.
///
/// One difference from the step, on purpose: where the watcher cannot be
/// asked (its wake file not written) the step logs that, and marks and says
/// nothing, though the jobs are queued. Here it is logged, and the chats are
/// still marked and the words still said, as the crash continue does.
pub fn ask_go(
    act: &ActEnv,
    env: &Env,
    keys: &[String],
    source: &str,
    ask: &Value,
    watcher: &dyn Fn(&str) -> Result<Requested, String>,
    out: &mut Out,
) -> Acted {
    let auto = auto_dir(act);
    // the step reads the answers before it looks at the ask, and that read
    // prunes (the old markers): on a stale answer too
    marks::prune(&auto, (act.now)());
    let (rows, aks): (Vec<Row>, Vec<String>) = list(ask, "items")
        .into_iter()
        .zip(list(ask, "keys"))
        .filter_map(|(r, k)| {
            let k = to_ps_string(Some(k));
            (!k.is_empty() && keys.iter().any(|w| ieq(w, &k))).then(|| (cut_off_row(act, r), k))
        })
        .unzip();
    if rows.is_empty() {
        return Acted {
            done: false,
            say: Vec::new(),
            request: json!({ "stale": true, "queued": 0, "watcher": "none" }),
        };
    }
    let source = if source.is_empty() { "overlay" } else { source };
    if ieq(source, "timer") {
        // as config.json has it now, as the step read it; 0 where it will not
        let plat = Plat {
            windows: cfg!(windows),
            mac: cfg!(target_os = "macos"),
        };
        let secs = read_overlay_config(&act.paths.config(), plat, act.fl)
            .map_or(0, |c| c.ask_auto_seconds);
        (out.always)(format!(
            "ask: no answer in {secs} s - continuing them (overlay.askAutoSeconds)"
        ));
    }
    let cuts: Vec<CutOff> = rows.iter().map(|r| r.cut.clone()).collect();
    let res = continue_chats(act, env, &cuts);
    let mut requested = None;
    if !res.queued.is_empty() {
        match watcher("poke") {
            Ok(r) => requested = Some(r),
            Err(e) => (out.always)(format!("ask: the watcher: {e}")),
        }
    }
    // the jobs each chat now has: the ones just made, and for one that had
    // one already, those waiting or running, in the queue's order
    let seq = |j: &Value| i64::from(ps_int(get(Some(j), "seq"), act.fl).unwrap_or(0));
    let mut seq_of: CiMap<Vec<i64>> = CiMap::new();
    for j in &res.queued {
        let sid = to_ps_string(get(Some(j), "sessionId"));
        if !sid.is_empty() {
            seq_of.insert(sid, vec![seq(j)]);
        }
    }
    let mut older = CiSet::new();
    for id in res.had.iter().filter(|id| !seq_of.contains_key(id)) {
        older.insert(id.clone(), ());
    }
    if !older.is_empty() {
        for j in get_jobs(&act.paths.queue_dir(), act.fl, act.zone) {
            let sid = to_ps_string(get(Some(&j), "sessionId"));
            let state = to_ps_string(get(Some(&j), "state"));
            if (ieq(&state, "queued") || ieq(&state, "running")) && older.contains_key(&sid) {
                match seq_of.get_mut(&sid) {
                    Some(s) => s.push(seq(&j)),
                    None => {
                        seq_of.insert(sid, vec![seq(&j)]);
                    }
                }
            }
        }
    }
    // marked only once it has a job, so one that failed is asked about again
    let mut done: Vec<String> = Vec::new();
    let mut seqs = CiMap::new();
    for (r, k) in rows.iter().zip(&aks) {
        if let Some(s) = seq_of.get(&r.cut.id) {
            done.push(k.clone());
            seqs.insert(k.clone(), s.clone());
        }
    }
    let saved = if done.is_empty() {
        0
    } else {
        let all: Vec<&Row> = rows.iter().collect();
        marks::save_answer(
            &auto,
            &done,
            "continue",
            source,
            &seqs,
            &ask_extra(&all, &aks),
            (act.now)(),
        )
        .len()
    };
    let (n, had) = (res.queued.len(), res.had.len());
    let fails = res.fails.join("; ");
    let text = if n > 0 || had > 0 {
        let restart = rows.iter().all(|r| ieq(&r.cut.why, "restart"));
        let paths = OverlayPaths {
            core: act.paths.clone(),
        };
        let mut t = continue_say(n as i64, had as i64, restart, slots(&paths, env));
        if !res.fails.is_empty() {
            t = format!("{t}; {fails}");
        }
        t
    } else {
        format!("could not continue: {fails}")
    };
    let mut line = format!("ask: continued {n}");
    if n > 0 {
        let nums: Vec<String> = res
            .queued
            .iter()
            .map(|j| format!("#{}", to_ps_string(get(Some(j), "seq"))))
            .collect();
        line.push_str(&format!(" - {}", nums.join(" ")));
    }
    if had > 0 {
        line.push_str(&format!("; {had} had one already"));
    }
    if !res.fails.is_empty() {
        line.push_str(&format!("; failed: {fails}"));
    }
    (out.always)(line);
    if saved < done.len() {
        (out.always)(format!(
            "ask: {} to mark answered, {saved} marked - data/auto",
            done.len()
        ));
    }
    // the words first, then what became of the watcher, which may take 10 s
    let mut say = vec![balloon(&text, 6000)];
    let mut up = json!("none");
    if let Some(r) = requested
        // ask_watch never fails: its Result is act_native's shape
        && let Ok(w) = ask_watch(act, r.alive)
    {
        say.extend(w.say);
        up = w.request["watcher"].clone();
    }
    Acted {
        done: true,
        say,
        request: json!({ "stale": false, "queued": n, "watcher": up }),
    }
}

// ------------------------------------------------------------ the auto scan
/// A chat's title as the auto log cuts it, `$sid.Substring(0, 8)`: the words
/// of the scan's log line. The scan itself and the job it makes are
/// chatq-core's ([chatq_core::autoscan]), which chatqd runs as
/// `Source::Watcher`; here it runs as `Source::Overlay`, whose words and
/// `source` field are the overlay's.
pub use chatq_core::autoscan::scan::{auto_title, sid8};

/// What the scan reads the machine by, from this step's: its paths, clock,
/// edition and zone, the racer, and the `CLAUDE_CONFIG_DIR` the respawn seam
/// reads (a job's `home`). The process table, registry and log it carries
/// are the watcher's entry's only: [auto_scan] is given its rows and its sink.
fn auto_env(act: &ActEnv, env: &Env) -> AutoEnv {
    AutoEnv {
        paths: act.paths.clone(),
        fl: act.fl,
        zone: act.zone,
        claude_home: env.claude_home.clone(),
        user_home: env.user_home.clone(),
        machine: String::new(),
        now: act.now.clone(),
        config_dir: (act.respawn.env)("CLAUDE_CONFIG_DIR"),
        alive: None,
        procs: Arc::new(|| None),
        log: Arc::new(|_| {}),
        racer: act.racer.clone(),
    }
}

/// The auto scan over `rows`, `every` the jobs there are, as the overlay:
/// [chatq_core::autoscan::scan::auto_scan] with `Source::Overlay`. The jobs
/// queued; an Err half way is logged, not thrown.
fn auto_scan(
    act: &ActEnv,
    env: &Env,
    i: &Inputs,
    rows: &[Row],
    every: Vec<Value>,
    log: &mut Out,
) -> Vec<Value> {
    let scan_in = ScanInputs {
        now: i.now,
        alive: i.alive.clone(),
    };
    chatq_core::autoscan::scan::auto_scan(
        &auto_env(act, env),
        &env.auto(),
        &scan_in,
        rows,
        every,
        log,
        &act.said,
        Source::Overlay,
    )
}

/// Where the jobs' order puts a continue in `views` (the jobs queued,
/// running or needing input): behind the jobs put first, the continues and the
/// restarts' prompts, ahead of every other prompt - so that this pass's
/// "sends" agree with the watcher's.
fn put_continue(views: &mut Vec<JobView>, job: Value) {
    let at = views
        .iter()
        .rposition(|v| {
            truthy(get(Some(&v.job), "first"))
                || ieq(&to_ps_string(get(Some(&v.job), "kind")), "continue")
                || ieq(&to_ps_string(get(Some(&v.job), "rule")), "restart")
        })
        .map_or(0, |k| k + 1);
    views.insert(
        at,
        JobView {
            job,
            first: "continue".to_string(),
        },
    );
}

/// The auto pass with its scan over `rows`, in the step's look: nothing
/// happens where the mode wants nothing (no switch on, no chat set to always);
/// else the scan, each job it queued put in `views` ([put_continue]) and kept
/// in `queued` (`$Ctx.AutoQueued`), the watcher poked once, and the config
/// read again. Whether it queued anything. An Err leaves `queued` as it was.
#[allow(clippy::too_many_arguments)]
fn overlay_auto(
    act: &ActEnv,
    env: &Env,
    i: &Inputs,
    rows: &[Row],
    watcher: Watcher,
    log: &mut Out,
    views: &mut Vec<JobView>,
    queued: &mut Vec<Value>,
) -> Result<bool, String> {
    let (cfg_path, state_path) = (act.paths.config(), act.paths.auto_state());
    if !wanted(&read_auto(&cfg_path, &state_path, act.fl, act.zone)?) {
        return Ok(false);
    }
    // every job, not only the open ones the pass keeps: a marker's job that
    // failed says so
    let every = get_jobs(&act.paths.queue_dir(), act.fl, act.zone);
    let made = auto_scan(act, env, i, rows, every, log);
    let got = !made.is_empty();
    for j in made {
        put_continue(views, j.clone());
        queued.push(j);
    }
    if got && let Err(e) = watcher("poke") {
        (log.quiet)(format!("auto-continue: the watcher: {e}"));
    }
    read_auto(&cfg_path, &state_path, act.fl, act.zone)?;
    Ok(got)
}

/// What [look_queue] does once the scan queued something: the queue's times
/// worked out again over `views` (the blocks and the ETA), and the states of
/// the cut-offs by chat from them.
fn auto_states(
    act: &ActEnv,
    env: &Env,
    i: &Inputs,
    rows: &[Row],
    views: &[JobView],
) -> Result<CiMap<AutoState>, String> {
    let now = (act.now)();
    let paths = OverlayPaths {
        core: act.paths.clone(),
    };
    let blocks = get_blocks(&paths, &|| crate::watch::alive(&act.paths.lock()), now, env);
    let (eta, _) = eta_send_at(views, &blocks, slots(&paths, env), now, env);
    let cut: Vec<CutOff> = rows.iter().map(|r| r.cut.clone()).collect();
    let (cfg_path, state_path, dir, queue) = (
        act.paths.config(),
        act.paths.auto_state(),
        auto_dir(act),
        act.paths.queue_dir(),
    );
    let mut ctx = AutoCtx::default();
    ctx.pass(&PassIn {
        cfg_path: &cfg_path,
        auto_path: &state_path,
        auto_dir: &dir,
        queue_dir: &queue,
        cut: &cut,
        open: views,
        live: &i.alive,
        eta: &eta,
        now: act.zone.wall(i.now),
        clock: i.now,
        look: true,
        zone: act.zone,
        fl: act.fl,
    })?;
    Ok(ctx.states)
}

/// The first continue the scan queued is said in a balloon - when it goes,
/// from its state in `states` - with where to take it back, unless that was
/// said before; then the state is marked told. A failure is logged; what was
/// said stays.
fn announce(
    act: &ActEnv,
    queued: &[Value],
    states: Option<&CiMap<AutoState>>,
    say: &mut Vec<Map<String, Value>>,
    log: &mut Out,
) {
    let Some(j) = queued.first() else {
        return;
    };
    let said = (|| -> Result<(), String> {
        let cfg = read_auto(
            &act.paths.config(),
            &act.paths.auto_state(),
            act.fl,
            act.zone,
        )?;
        if cfg.told {
            return Ok(());
        }
        let sid = to_ps_string(get(Some(j), "sessionId"));
        let at = states
            .and_then(|s| s.get(&sid))
            .map(|s| s.at.as_str())
            .unwrap_or_default();
        // a time, or "after #11" - behind another continue, one at a time
        let when = match at {
            "" => String::new(),
            t if TIMEISH.is_match(t) => format!(" at {t}"),
            t => format!(" {t}"),
        };
        say.push(balloon(
            &format!(
                "{} will be continued{when}. Rest on its row for \"don't continue\".",
                auto_title(&to_ps_string(get(Some(j), "title")))
            ),
            8000,
        ));
        update_auto(act, |v| v.told = true)
    })();
    if let Err(e) = said {
        (log.quiet)(format!("auto-continue: {e}"));
    }
}

/// The step: the crash continue on `args.crash`, where autoContinueCrash is
/// on, and auto-continue's scan on `args.auto`, the first continue it queued
/// said. Done: anything queued; request `{queued, crash, auto}`, the number
/// each queued - for the scan 1 where it queued any. Err only where the step
/// throws before it writes anything (see the module's notes).
pub fn look_queue(
    act: &ActEnv,
    env: &Env,
    args: &Value,
    watcher: Watcher,
    log: &mut Out,
) -> Result<Acted, String> {
    let i = inputs(act, env, args)?;
    let crash_rows: Vec<Row> = list(args, "crash")
        .into_iter()
        .filter(|r| truthy(Some(r)))
        .map(|r| cut_off_row(act, r))
        .collect();
    let mut crash = 0;
    if !crash_rows.is_empty() && crash_on(act) {
        crash = crash_continue(act, env, &i, &crash_rows, watcher, log).len();
    }
    let auto_rows: Vec<Row> = list(args, "auto")
        .into_iter()
        .filter(|r| truthy(Some(r)))
        .map(|r| cut_off_row(act, r))
        .collect();
    let (mut auto, mut say, mut queued, mut states) = (0, Vec::new(), Vec::new(), None);
    if !auto_rows.is_empty() {
        let mut views: Vec<JobView> = i
            .jobs
            .iter()
            .map(|j| JobView {
                job: j.clone(),
                first: String::new(),
            })
            .collect();
        match overlay_auto(
            act,
            env,
            &i,
            &auto_rows,
            watcher,
            log,
            &mut views,
            &mut queued,
        ) {
            Err(e) => (log.quiet)(format!("auto-continue: {e}")),
            Ok(false) => {}
            Ok(true) => {
                auto = 1;
                match auto_states(act, env, &i, &auto_rows, &views) {
                    Ok(s) => states = Some(s),
                    Err(e) => (log.quiet)(format!("auto-continue: {e}")),
                }
            }
        }
    }
    announce(act, &queued, states.as_ref(), &mut say, log);
    Ok(Acted {
        done: crash + auto > 0,
        say,
        request: json!({ "queued": crash + auto > 0, "crash": crash, "auto": auto }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autostate::format_time;
    use crate::types::ELLIPSIS;
    use chatq_core::paths::Paths;
    use chatq_core::prelive::auto_hold_until;
    use chatq_core::time::{Flavour, Zone};
    use chrono::Duration;
    use std::cell::RefCell;
    use std::fs;
    use std::path::Path;
    use std::sync::Arc;

    /// What the scan's hold reads: a panel keeps the chat 5 minutes
    /// past `base`, now where there is none.
    fn hold_until(
        sid: &str,
        base: Option<Instant>,
        live: &[Entry],
        now: Instant,
    ) -> Option<Instant> {
        auto_hold_until(sid, base.unwrap_or(now), live, now)
    }

    const SID1: &str = "01010101-0b0b-40b0-80b0-0b0b0b0b0001";
    const SID2: &str = "02020202-0b0b-40b0-80b0-0b0b0b0b0002";

    /// A case's folder: data/, a claude home and the chats' project folder.
    struct Rig {
        root: PathBuf,
        act: ActEnv,
        env: Env,
        now: Instant,
    }

    fn rig(name: &str) -> Rig {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-lookstep")
            .join(name);
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("proj")).expect("a folder");
        fs::create_dir_all(root.join("claude").join("projects")).expect("a folder");
        let root = root.canonicalize().expect("a path");
        // the extended prefix canonicalize gives on Windows is no path to the
        // chat's cwd as the transcript writes it
        let root = PathBuf::from(root.to_string_lossy().trim_start_matches(r"\\?\"));
        let now = chrono::Utc::now();
        let mut act = ActEnv::new(
            Paths::new(&root.to_string_lossy()),
            Flavour::Core,
            Zone::Fixed(chrono::FixedOffset::east_opt(0).expect("an offset")),
        );
        act.now = Arc::new(move || now);
        let env = Env {
            fl: Flavour::Core,
            zone: act.zone,
            culture: chatq_core::culture::Culture::invariant(),
            claude_home: root.join("claude"),
            codex_home: root.join("codex"),
            copilot_home: root.join("copilot"),
            user_home: root.clone(),
        };
        Rig {
            root,
            act,
            env,
            now,
        }
    }

    impl Rig {
        fn data(&self, name: &str) -> PathBuf {
            self.root.join("data").join(name)
        }

        fn put(&self, name: &str, text: &str) {
            let p = self.data(name);
            fs::create_dir_all(p.parent().expect("a folder")).expect("a folder");
            fs::write(p, text).expect("a file");
        }

        /// claude/projects/<group>/<id>.jsonl, a prompt and a reply
        fn chat(&self, id: &str, title: &str) -> PathBuf {
            let cwd = self
                .root
                .join("proj")
                .to_string_lossy()
                .replace('\\', "\\\\");
            let dir = self.root.join("claude").join("projects").join("grp");
            fs::create_dir_all(&dir).expect("a folder");
            let p = dir.join(format!("{id}.jsonl"));
            fs::write(
                &p,
                format!(
                    "{{\"type\":\"user\",\"timestamp\":\"2026-10-19T01:00:00.000Z\",\"cwd\":\"{cwd}\",\"message\":{{\"role\":\"user\",\"content\":\"{title}\"}}}}\n\
                     {{\"type\":\"assistant\",\"timestamp\":\"2026-10-19T01:00:05.000Z\",\"cwd\":\"{cwd}\",\"message\":{{\"model\":\"claude-opus-4-1\",\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":\"ok\"}}]}}}}\n"
                ),
            )
            .expect("a transcript");
            p
        }

        /// a restart row as the host sends it, 3 minutes old
        fn row(&self, id: &str, title: &str, cause: &str) -> Value {
            json!({
                "id": id, "title": title, "why": "restart", "resetsAt": null,
                "at": stamp_utc(self.now - Duration::minutes(3)),
                "cwd": self.root.join("proj").to_string_lossy(),
                "path": self.root.join("claude/projects/grp").join(format!("{id}.jsonl")).to_string_lossy(),
                "cause": cause, "group": "grp", "limitUuid": "h4242", "mid": false,
                "hostPid": 4242, "tasks": [],
            })
        }

        fn crash_on(&self) {
            self.put("config.json", r#"{"autoContinueCrash":true}"#);
        }

        fn marker(&self, key: &str) -> Option<Value> {
            let t = fs::read_to_string(self.data("auto").join(format!("{key}.json"))).ok()?;
            serde_json::from_str(&t).ok()
        }

        fn jobs(&self) -> Vec<Value> {
            get_jobs(&self.act.paths.queue_dir(), Flavour::Core, self.act.zone)
        }

        /// The step over `args`: the answer, the lines logged (text, always)
        /// and the wakes the watcher was asked for. The watcher throws where
        /// `throws`.
        fn run(&self, args: &Value, throws: bool) -> (Acted, Vec<(String, bool)>, Vec<String>) {
            let lines = RefCell::new(Vec::new());
            let wakes = RefCell::new(Vec::new());
            let watcher = |w: &str| {
                wakes.borrow_mut().push(w.to_string());
                if throws {
                    Err("boom".to_string())
                } else {
                    Ok(())
                }
            };
            let mut always = |t: String| lines.borrow_mut().push((t, true));
            let mut quiet = |t: String| lines.borrow_mut().push((t, false));
            let mut log = Out {
                always: &mut always,
                quiet: &mut quiet,
            };
            let got = look_queue(&self.act, &self.env, args, &watcher, &mut log).expect("a step");
            (got, lines.into_inner(), wakes.into_inner())
        }
    }

    /// The console's Continue over `items` on `ask`: the answer, the lines
    /// logged (text, always) and the wakes the watcher was asked for.
    fn continued(
        r: &Rig,
        items: &[Value],
        ask: &Value,
    ) -> (Acted, Vec<(String, bool)>, Vec<String>) {
        let lines = RefCell::new(Vec::new());
        let wakes = RefCell::new(Vec::new());
        let watcher = |w: &str| {
            wakes.borrow_mut().push(w.to_string());
            Ok(())
        };
        let mut always = |t: String| lines.borrow_mut().push((t, true));
        let mut quiet = |t: String| lines.borrow_mut().push((t, false));
        let mut log = Out {
            always: &mut always,
            quiet: &mut quiet,
        };
        let got = ask_continue(&r.act, &r.env, items, ask, &watcher, &mut log);
        (got, lines.into_inner(), wakes.into_inner())
    }

    #[test]
    fn a_console_continue_queues_a_restart_prompt_marks_the_ask_and_pokes_the_watcher() {
        let r = rig("console-continue");
        r.chat(SID1, "Fix the build");
        let row = r.row(SID1, "Fix the build", "crash");
        let key = format!("{SID1}_h4242");
        let ask = json!({ "items": [row.clone()], "keys": [key] });
        let (got, lines, wakes) = continued(&r, &[row], &ask);
        assert!(got.done);
        assert_eq!(
            got.request,
            json!({ "stale": false, "queued": 1, "had": 0, "fails": [], "watcher": "none" })
        );
        assert_eq!(wakes, ["poke"]);
        // a restart's own prompt, as the crash continue's
        let jobs = r.jobs();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["kind"], "prompt");
        assert_eq!(jobs[0]["rule"], "restart");
        let seq = jobs[0]["seq"].as_i64().expect("seq");
        let m = r.marker(&key).expect("a marker");
        assert_eq!(m["answer"], "continue");
        assert_eq!(m["source"], "console");
        assert_eq!(m["seq"], json!([seq]));
        assert_eq!(m["why"], "restart");
        assert_eq!(
            lines,
            [("ask: continued from the console - 1 of 1".to_string(), true)]
        );
    }

    #[test]
    fn a_console_continue_marks_a_chat_that_had_one_and_leaves_a_failed_one_unanswered() {
        let r = rig("console-continue-had");
        r.chat(SID1, "Fix the build");
        let a = r.row(SID1, "Fix the build", "crash");
        // no transcript for this one
        let b = r.row(SID2, "Lost chat", "crash");
        let (ka, kb) = (format!("{SID1}_h4242"), format!("{SID2}_h4242"));
        let ask = json!({ "items": [a.clone(), b.clone()], "keys": [ka, kb] });
        continued(&r, std::slice::from_ref(&a), &ask);
        fs::remove_file(r.data("auto").join(format!("{ka}.json"))).expect("a marker");
        let (got, lines, wakes) = continued(&r, &[a, b], &ask);
        // one had a job already, one is not there: nothing queued, no poke
        assert_eq!(got.request["queued"], 0);
        assert_eq!(got.request["had"], 1);
        assert_eq!(got.request["fails"], json!(["Lost chat: not found"]));
        assert!(wakes.is_empty());
        assert_eq!(r.jobs().len(), 1);
        assert_eq!(r.marker(&ka).expect("marked")["answer"], "continue");
        assert!(r.marker(&kb).is_none());
        assert_eq!(
            lines,
            [("ask: continued from the console - 1 of 2".to_string(), true)]
        );
    }

    #[test]
    fn a_console_continue_with_no_ask_queues_and_marks_nothing() {
        let r = rig("console-continue-no-ask");
        r.chat(SID1, "Fix the build");
        let row = r.row(SID1, "Fix the build", "crash");
        let (got, lines, wakes) = continued(&r, &[row], &Value::Null);
        assert_eq!(got.request["queued"], 1);
        assert_eq!(wakes, ["poke"]);
        assert_eq!(r.jobs().len(), 1);
        assert!(lines.is_empty());
        assert!(
            !r.data("auto").exists()
                || fs::read_dir(r.data("auto")).expect("a folder").count() == 0
        );
    }

    /// [ask_go] over `keys` of `ask`, from the panel: the answer and the
    /// lines logged (text, always). The watcher answers as `watcher` says.
    fn asked(
        r: &Rig,
        keys: &[&str],
        ask: &Value,
        watcher: Result<Requested, String>,
    ) -> (Acted, Vec<(String, bool)>) {
        let lines = RefCell::new(Vec::new());
        let mut always = |t: String| lines.borrow_mut().push((t, true));
        let mut quiet = |t: String| lines.borrow_mut().push((t, false));
        let mut log = Out {
            always: &mut always,
            quiet: &mut quiet,
        };
        let keys: Vec<String> = keys.iter().map(|k| k.to_string()).collect();
        let got = ask_go(
            &r.act,
            &r.env,
            &keys,
            "mac",
            ask,
            &|_| watcher.clone(),
            &mut log,
        );
        (got, lines.into_inner())
    }

    fn said(a: &Acted) -> Vec<&str> {
        a.say.iter().filter_map(|m| m["text"].as_str()).collect()
    }

    #[test]
    fn a_stale_continue_queues_and_logs_nothing() {
        let r = rig("ask-go-stale");
        r.chat(SID1, "Fix the build");
        let row = r.row(SID1, "Fix the build", "oom");
        let ask = json!({ "items": [row], "keys": [format!("{SID1}_h4242")] });
        for a in [&ask, &Value::Null] {
            let (got, lines) = asked(&r, &["other_key"], a, Err("not asked".into()));
            assert!(!got.done && got.say.is_empty() && lines.is_empty());
            assert_eq!(
                got.request,
                json!({ "stale": true, "queued": 0, "watcher": "none" })
            );
        }
        assert!(r.jobs().is_empty());
        assert!(!r.data("auto").exists());
    }

    #[test]
    fn a_continue_of_a_chat_that_had_one_marks_every_seq_it_has() {
        let r = rig("ask-go-had");
        r.chat(SID1, "Fix the build");
        for (id, seq, state) in [
            ("j-a", 7, "queued"),
            ("j-b", 2, "running"),
            ("j-c", 1, "done"),
        ] {
            r.put(
                &format!("queue/{id}.json"),
                &json!({ "id": id, "seq": seq, "state": state, "kind": "prompt",
                    "sessionId": SID1, "createdAt": "2026-10-19T01:00:00.0000000Z" })
                .to_string(),
            );
        }
        let key = format!("{SID1}_h4242");
        let row = r.row(SID1, "Fix the build", "oom");
        let ask = json!({ "items": [row], "keys": [key] });
        // the queue's own order, not the numbers'
        let order: Vec<i64> = r
            .jobs()
            .iter()
            .filter(|j| j["state"] != "done")
            .map(|j| j["seq"].as_i64().expect("seq"))
            .collect();
        let (got, lines) = asked(&r, &[&key], &ask, Err("not asked".into()));
        assert!(got.done);
        assert_eq!(
            got.request,
            json!({ "stale": false, "queued": 0, "watcher": "none" })
        );
        assert_eq!(said(&got), ["queued 0 continues; 1 had one already"]);
        assert_eq!(
            lines,
            [("ask: continued 0; 1 had one already".to_string(), true)]
        );
        assert_eq!(r.jobs().len(), 3);
        assert_eq!(r.marker(&key).expect("marked")["seq"], json!(order));
    }

    #[test]
    fn a_continue_leaves_a_failed_chat_unanswered_and_follows_the_watcher() {
        let mut r = rig("ask-go-failed");
        // a clock only the waits move, past the watcher's 10 s
        let at = Arc::new(std::sync::Mutex::new(r.now));
        let seen = at.clone();
        r.act.now = Arc::new(move || *seen.lock().expect("the clock"));
        r.act.nap = Arc::new(move |d| {
            *at.lock().expect("the clock") += Duration::from_std(d).expect("a wait");
        });
        r.chat(SID1, "Fix the build");
        let a = r.row(SID1, "Fix the build", "oom");
        // no transcript for this one
        let b = r.row(SID2, "Lost chat", "oom");
        let (ka, kb) = (format!("{SID1}_h4242"), format!("{SID2}_h4242"));
        let ask = json!({ "items": [a, b], "keys": [ka, kb] });
        let never = Requested {
            alive: false,
            spawned: true,
        };
        let (got, lines) = asked(&r, &[&ka, &kb], &ask, Ok(never));
        assert_eq!(
            got.request,
            json!({ "stale": false, "queued": 1, "watcher": "failed" })
        );
        assert_eq!(
            said(&got),
            [
                "queued 1 continue ahead of the prompts waiting; Lost chat: not found",
                "the watcher did not start - data/logs/chatqd.log may say why",
            ]
        );
        let seq = r.jobs()[0]["seq"].as_i64().expect("seq");
        assert_eq!(
            lines,
            [(
                format!("ask: continued 1 - #{seq}; failed: Lost chat: not found"),
                true
            )]
        );
        assert_eq!(r.marker(&ka).expect("marked")["source"], "mac");
        assert!(r.marker(&kb).is_none());
    }

    /// On purpose not the step's, which marks and says nothing then.
    #[test]
    fn a_continue_whose_watcher_cannot_be_asked_still_marks_and_says_so() {
        let r = rig("ask-go-no-wake");
        r.chat(SID1, "Fix the build");
        let key = format!("{SID1}_h4242");
        let row = r.row(SID1, "Fix the build", "oom");
        let ask = json!({ "items": [row], "keys": [key] });
        let (got, lines) = asked(&r, &[&key], &ask, Err("boom".into()));
        assert!(got.done);
        assert_eq!(
            got.request,
            json!({ "stale": false, "queued": 1, "watcher": "none" })
        );
        assert_eq!(
            said(&got),
            ["queued 1 continue ahead of the prompts waiting"]
        );
        let seq = r.jobs()[0]["seq"].as_i64().expect("seq");
        assert_eq!(
            lines,
            [
                ("ask: the watcher: boom".to_string(), true),
                (format!("ask: continued 1 - #{seq}"), true),
            ]
        );
        assert_eq!(r.marker(&key).expect("marked")["seq"], json!([seq]));
    }

    fn request(a: &Acted) -> (bool, i64, i64) {
        (
            a.request["queued"].as_bool().expect("queued"),
            a.request["crash"].as_i64().expect("crash"),
            a.request["auto"].as_i64().expect("auto"),
        )
    }

    #[test]
    fn a_crash_is_continued_and_marked() {
        let r = rig("one");
        r.crash_on();
        r.chat(SID1, "Fix the build");
        let (got, lines, wakes) = r.run(
            &json!({ "crash": [r.row(SID1, "Fix the build", "oom")] }),
            false,
        );
        assert_eq!(request(&got), (true, 1, 0));
        assert!(got.done && got.say.is_empty());
        assert_eq!(wakes, ["poke"]);
        let jobs = r.jobs();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["sessionId"], SID1);
        assert_eq!(jobs[0]["kind"], "prompt");
        assert_eq!(jobs[0]["rule"], "restart");
        assert_eq!(jobs[0]["restartUuid"], Value::Null);
        let seq = jobs[0]["seq"].as_i64().expect("seq");
        assert_eq!(lines, [(format!("crash: continued 1 - #{seq}"), true)]);
        let m = r.marker(&format!("{SID1}_h4242")).expect("a marker");
        assert_eq!(m["answer"], "continue");
        assert_eq!(m["source"], "crash");
        assert_eq!(m["seq"], json!([seq]));
        assert_eq!(m["sessionId"], SID1);
        assert_eq!(m["resetsAt"], Value::Null);
        assert_eq!(m["why"], "restart");
    }

    #[test]
    fn the_switch_off_queues_nothing() {
        let r = rig("off");
        r.chat(SID1, "Fix the build");
        let args = json!({ "crash": [r.row(SID1, "Fix the build", "oom")] });
        for cfg in [
            r#"{"autoContinueCrash":"off"}"#,
            r#"{"autoContinueCrash":false,"autoContinue":"on"}"#,
            r#"{"autoContinue":"off"}"#,
        ] {
            r.put("config.json", cfg);
            let (got, lines, wakes) = r.run(&args, false);
            assert_eq!(request(&got), (false, 0, 0), "{cfg}");
            assert!(!got.done && lines.is_empty() && wakes.is_empty());
        }
        assert!(r.jobs().is_empty());
        assert!(!r.data("auto").exists());
    }

    #[test]
    fn the_switch_reads_as_get_chatq_auto_continue_crash_does() {
        for (cfg, on) in [
            ("true", true),
            ("\"on\"", true),
            ("\" TRUE \"", true),
            ("false", false),
            ("\" Off \"", false),
            ("\"false\"", false),
            ("\"yes\"", true),
            ("1", true),
            ("null", true),
            ("null,\"autoContinue\":\"on\"", true),
            ("null,\"autoContinue\":\"off\"", false),
            ("true,\"autoContinue\":\"off\"", true),
        ] {
            let r = rig("switch");
            r.put("config.json", &format!("{{\"autoContinueCrash\":{cfg}}}"));
            assert_eq!(crash_on(&r.act), on, "{cfg}");
        }
        assert!(crash_on(&rig("switch").act), "no config.json");
    }

    #[test]
    fn two_chats_are_numbered_in_turn_and_the_watcher_poked_once() {
        let r = rig("two");
        r.crash_on();
        r.chat(SID1, "Fix the build");
        r.chat(SID2, "Review the diff");
        let args = json!({ "crash": [
            r.row(SID1, "Fix the build", "oom"), r.row(SID2, "Review the diff", "crash"),
        ] });
        let (got, lines, wakes) = r.run(&args, false);
        assert_eq!(request(&got), (true, 2, 0));
        assert_eq!(wakes, ["poke"]);
        let seqs: Vec<i64> = r
            .jobs()
            .iter()
            .map(|j| j["seq"].as_i64().expect("seq"))
            .collect();
        assert_eq!(seqs.len(), 2);
        assert_eq!(
            lines,
            [(
                format!("crash: continued 2 - #{} #{}", seqs[0], seqs[1]),
                true
            )]
        );
        assert!(r.marker(&format!("{SID1}_h4242")).is_some());
        assert!(r.marker(&format!("{SID2}_h4242")).is_some());
    }

    #[test]
    fn two_rows_of_one_chat_count_twice_and_make_one_job() {
        let r = rig("same");
        r.crash_on();
        r.chat(SID1, "Fix the build");
        let mut other = r.row(SID1, "Fix the build", "oom");
        other["limitUuid"] = json!("h5151");
        let (got, _, wakes) = r.run(
            &json!({ "crash": [r.row(SID1, "Fix the build", "oom"), other] }),
            false,
        );
        assert_eq!(request(&got), (true, 2, 0));
        assert_eq!(wakes, ["poke"]);
        assert_eq!(r.jobs().len(), 1);
        let a = r.marker(&format!("{SID1}_h4242")).expect("a marker");
        let b = r.marker(&format!("{SID1}_h5151")).expect("a marker");
        assert_eq!(a["seq"], b["seq"]);
    }

    #[test]
    fn every_restart_row_is_continued_whatever_took_the_window() {
        let r = rig("any");
        r.crash_on();
        r.chat(SID1, "Fix the build");
        let old = |cause: &str, at: Duration| {
            let mut x = r.row(SID1, "Fix the build", cause);
            x["at"] = json!(stamp_utc(r.now - at));
            x
        };
        let mut command = old("", Duration::minutes(3));
        command["mid"] = json!(false);
        command["tasks"] = json!([{ "kind": "shell", "id": "b1", "note": "" }]);
        for (what, row) in [
            ("a reload has no cause", old("", Duration::minutes(3))),
            ("another cause", old("reload", Duration::minutes(3))),
            ("hours old", old("oom", Duration::hours(11))),
            ("only a background command lost", command),
        ] {
            let _ = fs::remove_dir_all(r.data("queue"));
            let _ = fs::remove_dir_all(r.data("auto"));
            let (got, _, _) = r.run(&json!({ "crash": [row] }), false);
            assert_eq!(request(&got), (true, 1, 0), "{what}");
        }
    }

    #[test]
    fn rows_the_continue_leaves_alone() {
        let r = rig("left");
        r.crash_on();
        r.chat(SID1, "Fix the build");
        let mut limit = r.row(SID1, "Fix the build", "oom");
        limit["why"] = json!("limit");
        let mut no_key = r.row(SID1, "Fix the build", "oom");
        no_key["limitUuid"] = json!("");
        no_key["at"] = Value::Null;
        for (what, row) in [
            ("a limit row", limit),
            ("no time, no key", no_key),
            ("no id", r.row("", "No id", "oom")),
        ] {
            let (got, lines, _) = r.run(&json!({ "crash": [row] }), false);
            assert_eq!(request(&got), (false, 0, 0), "{what}");
            assert!(lines.is_empty(), "{what}");
        }
        assert!(r.jobs().is_empty());
    }

    #[test]
    fn a_chat_with_a_job_or_an_answer_is_left() {
        let r = rig("busy");
        r.crash_on();
        r.chat(SID1, "Fix the build");
        let args = json!({ "crash": [r.row(SID1, "Fix the build", "oom")] });
        let job = |state: &str, sid: &str| {
            format!(
                "{{\"id\":\"j-{state}\",\"seq\":1,\"kind\":\"prompt\",\"state\":\"{state}\",\"sessionId\":\"{sid}\",\"createdAt\":\"2026-10-19T01:01:00.0000000Z\"}}"
            )
        };
        for (state, sid, left) in [
            ("queued", SID1, true),
            ("running", SID1, true),
            ("Queued", SID1, true),
            ("needs-input", SID1, false),
            ("done", SID1, false),
            ("queued", SID2, false),
        ] {
            let _ = fs::remove_dir_all(r.data("queue"));
            let _ = fs::remove_dir_all(r.data("auto"));
            r.put(&format!("queue/j-{state}.json"), &job(state, sid));
            let (got, _, _) = r.run(&args, false);
            assert_eq!(request(&got).1, i64::from(!left), "{state} {sid}");
        }
        let _ = fs::remove_dir_all(r.data("queue"));
        let _ = fs::remove_dir_all(r.data("auto"));
        // answered: the ask's marker of the key, but not a .shown one
        r.put(&format!("auto/{SID1}_h4242.shown"), "");
        assert_eq!(request(&r.run(&args, false).0).1, 1);
        let _ = fs::remove_dir_all(r.data("queue"));
        let _ = fs::remove_dir_all(r.data("auto"));
        r.put(&format!("auto/{SID1}_h4242.json"), r#"{"answer":"leave"}"#);
        assert_eq!(request(&r.run(&args, false).0).1, 0);
        // continued from another cut-off just now: continued again
        let _ = fs::remove_dir_all(r.data("auto"));
        r.put(&format!("auto/{SID1}_h1111.json"), r#"{"source":"crash"}"#);
        assert_eq!(request(&r.run(&args, false).0).1, 1);
    }

    #[test]
    fn a_chat_set_to_never_is_left() {
        let r = rig("never");
        r.crash_on();
        r.chat(SID1, "Fix the build");
        let st = |auto: &str| {
            format!(
                "{{\"v\":1,\"since\":null,\"noticed\":true,\"told\":false,\"chats\":{{\"{SID1}\":{{\"auto\":\"{auto}\",\"at\":\"x\",\"title\":\"t\"}}}},\"streak\":{{}}}}"
            )
        };
        let args = json!({ "crash": [r.row(SID1, "Fix the build", "oom")] });
        r.put("auto-continue.json", &st("never"));
        assert_eq!(request(&r.run(&args, false).0).1, 0);
        r.put("auto-continue.json", &st("always"));
        assert_eq!(request(&r.run(&args, false).0).1, 1);
    }

    #[test]
    fn a_chat_open_in_a_terminal_is_left_a_panel_is_not() {
        let r = rig("held");
        r.crash_on();
        r.chat(SID1, "Fix the build");
        let began = (r.now - Duration::hours(1)).timestamp_millis();
        let session = |kind: &str, entry: &str| {
            r.put(
                "../claude/sessions/4100.json",
                &format!("{{\"pid\":4100,\"sessionId\":\"{SID1}\",\"status\":\"idle\",\"kind\":\"{kind}\",\"entrypoint\":\"{entry}\",\"startedAt\":{began}}}"),
            );
        };
        let proc = |name: &str| json!([{ "pid": 4100, "parent": 1, "name": name, "start": stamp_utc(r.now - Duration::hours(1)) }]);
        let row = r.row(SID1, "Fix the build", "oom");
        let run = |kind: &str, entry: &str, name: &str| {
            let _ = fs::remove_dir_all(r.data("queue"));
            let _ = fs::remove_dir_all(r.data("auto"));
            session(kind, entry);
            request(
                &r.run(&json!({ "procs": proc(name), "crash": [row] }), false)
                    .0,
            )
            .1
        };
        assert_eq!(run("interactive", "cli", "claude"), 0, "a terminal's");
        assert_eq!(
            run("bg", "claude-vscode", "claude"),
            0,
            "a background session"
        );
        assert_eq!(run("interactive", "cli", "node"), 0, "a node process");
        assert_eq!(run("interactive", "claude-vscode", "claude"), 1, "a panel");
        assert_eq!(run("", "", "claude"), 1, "no kind, no entrypoint");
        assert_eq!(
            run("interactive", "cli", "chrome"),
            1,
            "another program under the pid"
        );
    }

    #[test]
    fn a_chat_that_cannot_be_continued_is_told_quietly_and_not_marked() {
        let r = rig("fails");
        r.crash_on();
        let args = json!({ "crash": [r.row(SID1, "a: b", "oom")] });
        let (got, lines, wakes) = r.run(&args, false);
        assert_eq!(request(&got), (false, 0, 0));
        assert!(wakes.is_empty());
        assert_eq!(
            lines,
            [(
                "crash: could not continue: a: b: not found".to_string(),
                false
            )]
        );
        assert!(!r.data("auto").exists());
        // the first continued, the second not found
        r.chat(SID1, "Fix the build");
        let args = json!({ "crash": [r.row(SID1, "Fix the build", "oom"), r.row(SID2, "Review the diff", "oom")] });
        let (got, lines, _) = r.run(&args, false);
        assert_eq!(request(&got), (true, 1, 0));
        assert_eq!(lines.len(), 2);
        assert!(lines[0].0.starts_with("crash: continued 1 - #") && lines[0].1);
        assert_eq!(
            lines[1],
            (
                "crash: could not continue: Review the diff: not found".to_string(),
                false
            )
        );
        assert!(r.marker(&format!("{SID2}_h4242")).is_none());
    }

    #[test]
    fn a_watcher_that_cannot_be_asked_is_logged_and_the_answer_saved() {
        let r = rig("watcher");
        r.crash_on();
        r.chat(SID1, "Fix the build");
        let (got, lines, wakes) = r.run(
            &json!({ "crash": [r.row(SID1, "Fix the build", "oom")] }),
            true,
        );
        assert_eq!(request(&got), (true, 1, 0));
        assert_eq!(wakes, ["poke"]);
        assert_eq!(lines[0], ("crash: the watcher: boom".to_string(), false));
        assert!(lines[1].0.starts_with("crash: continued 1 - #") && lines[1].1);
        assert!(r.marker(&format!("{SID1}_h4242")).is_some());
    }

    #[test]
    fn a_restart_prompt_says_mid_turn_only_for_a_true_mid() {
        let r = rig("mid");
        r.crash_on();
        r.chat(SID1, "Fix the build");
        r.chat(SID2, "Review the diff");
        let mut a = r.row(SID1, "Fix the build", "oom");
        a["mid"] = json!("False");
        let mut b = r.row(SID2, "Review the diff", "oom");
        b["mid"] = json!(true);
        r.run(&json!({ "crash": [a, b] }), false);
        let jobs = r.jobs();
        let prompt = |sid: &str| {
            let j = jobs.iter().find(|j| j["sessionId"] == sid).expect("a job");
            let f = to_ps_string(get(Some(j), "promptFile"));
            fs::read_to_string(r.data("queue").join(&f))
                .or_else(|_| fs::read_to_string(&f))
                .unwrap_or_else(|e| panic!("{f}: {e}"))
        };
        assert!(!prompt(SID1).contains("mid-turn"));
        assert!(prompt(SID2).contains("mid-turn"));
    }

    #[test]
    fn the_rows_are_read_as_the_step_reads_them() {
        let r = rig("rows");
        let row = |v: Value| cut_off_row(&r.act, &v);
        let x = row(json!({
            "id": "i", "title": "t", "why": "restart", "at": "2026-10-19T02:57:00.1234567Z",
            "resetsAt": "2026-10-19T04:00:00.0000000Z", "cause": "oom", "mid": true,
            "hostPid": 7, "limitUuid": "u", "path": "p", "cwd": "c", "group": "g",
            "tasks": [{ "kind": "agent", "id": "a", "note": "n" }, null],
        }));
        assert_eq!(x.cut.cause, "oom");
        assert!(x.cut.mid);
        assert_eq!(x.cut.host_pid, 7);
        assert_eq!(
            x.cut.tasks,
            [RestartTask {
                kind: "agent".into(),
                id: "a".into(),
                note: "n".into()
            }]
        );
        assert_eq!(x.cut.at_ticks.map(|t| t % 10_000_000), Some(1_234_567));
        assert_eq!(x.cut.resets_at, x.resets.map(|t| t.timestamp_millis()));
        // a mid that is the text "False" is no mid; a why in other case is no restart
        assert!(!row(json!({ "why": "restart", "mid": "False" })).cut.mid);
        let y = row(
            json!({ "why": "Restart", "cause": "oom", "mid": true, "tasks": [{ "kind": "agent" }] }),
        );
        assert!(y.cut.cause.is_empty() && !y.cut.mid && y.cut.tasks.is_empty());
        // none of it
        let z = row(json!({}));
        assert!(z.at.is_none() && z.cut.id.is_empty() && z.cut.limit_uuid.is_empty());
    }

    #[test]
    fn nothing_to_do_is_an_answer_of_nothing() {
        let r = rig("empty");
        r.crash_on();
        for args in [
            json!({}),
            json!({ "procs": [null], "crash": [null], "auto": [null] }),
            json!(null),
        ] {
            let (got, lines, wakes) = r.run(&args, false);
            assert_eq!(request(&got), (false, 0, 0));
            assert!(!got.done && lines.is_empty() && wakes.is_empty());
        }
    }

    #[test]
    fn a_pid_that_does_not_cast_is_the_steps_throw() {
        let r = rig("pid");
        let mut quiet = |_: String| {};
        let mut always = |_: String| {};
        let mut log = Out {
            always: &mut always,
            quiet: &mut quiet,
        };
        let args = json!({ "procs": [{ "pid": "x", "name": "claude" }] });
        let e = look_queue(&r.act, &r.env, &args, &|_| Ok(()), &mut log).expect_err("a throw");
        assert_eq!(e, "Cannot convert value \"x\" to type \"System.Int32\".");
    }

    // ------------------------------------------------------ the auto scan

    /// autoContinue on, the scan's `since` 3 hours back
    fn auto_on(r: &Rig) {
        r.put("config.json", r#"{"autoContinue":"on"}"#);
        r.put(
            "auto-continue.json",
            &format!(
                "{{\"v\":1,\"since\":\"{}\",\"noticed\":true,\"told\":false,\"chats\":{{}},\"streak\":{{}}}}",
                stamp_utc(r.now - Duration::hours(3))
            ),
        );
    }

    /// a limit row, cut 1 hour ago, its reset 1 hour on
    fn limit_row(r: &Rig, id: &str, title: &str, uuid: &str) -> Value {
        let mut x = r.row(id, title, "");
        x["why"] = json!("limit");
        x["at"] = json!(stamp_utc(r.now - Duration::hours(1)));
        x["resetsAt"] = json!(stamp_utc(r.now + Duration::hours(1)));
        x["limitUuid"] = json!(uuid);
        x
    }

    fn clock(r: &Rig, t: Instant) -> String {
        format_time(r.act.zone.wall(t), r.act.zone.wall(r.now))
    }

    fn auto_state_file(r: &Rig) -> Value {
        let t = fs::read_to_string(r.data("auto-continue.json")).expect("a state");
        serde_json::from_str(&t).expect("json")
    }

    #[test]
    fn a_limit_is_continued_marked_logged_and_said() {
        let r = rig("auto-limit");
        auto_on(&r);
        r.chat(SID1, "Fix the build");
        let row = limit_row(&r, SID1, "Fix the build", "u-1");
        let resets = r.now + Duration::hours(1);
        let (got, lines, wakes) = r.run(&json!({ "auto": [row] }), false);
        assert_eq!(request(&got), (true, 0, 1));
        assert!(got.done);
        assert_eq!(wakes, ["poke"]);
        let jobs = r.jobs();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["kind"], "continue");
        assert_eq!(jobs[0]["rule"], "auto");
        assert_eq!(jobs[0]["auto"], true);
        assert_eq!(jobs[0]["cutUuid"], "u-1");
        let seq = jobs[0]["seq"].as_i64().expect("seq");
        assert_eq!(
            lines,
            [(
                format!(
                    "auto-continue: queued #{seq} for 01010101 (Fix the build), resets {}",
                    clock(&r, resets)
                ),
                true
            )]
        );
        let m = r.marker(&format!("{SID1}_u-1")).expect("a marker");
        assert_eq!(m["answer"], "continue");
        assert_eq!(m["source"], "overlay");
        assert_eq!(m["why"], "limit");
        assert_eq!(m["jobId"], jobs[0]["id"]);
        assert_eq!(m["seq"], json!([seq]));
        assert_eq!(m["resetsAt"], json!(stamp_utc(resets)));
        // the balloon, once, and then the state says it was told
        assert_eq!(got.say.len(), 1);
        let text = got.say[0]["text"].as_str().expect("a text");
        assert!(
            text.starts_with(&format!(
                "Fix the build will be continued at {}. ",
                clock(&r, resets + Duration::minutes(1))
            )) && text.ends_with(". Rest on its row for \"don't continue\"."),
            "{text}"
        );
        assert_eq!(got.say[0]["ms"], 8000);
        assert_eq!(auto_state_file(&r)["told"], true);
        // told: the next one is not said again
        let (got, _, _) = r.run(
            &json!({ "auto": [limit_row(&r, SID2, "Other", "u-2")] }),
            false,
        );
        assert!(got.say.is_empty());
    }

    #[test]
    fn a_529_is_continued_when_claude_is_back() {
        let r = rig("auto-529");
        auto_on(&r);
        r.chat(SID1, "Fix the build");
        let mut row = limit_row(&r, SID1, "Fix the build", "u-1");
        row["why"] = json!("overloaded");
        row["at"] = json!(stamp_utc(r.now - Duration::minutes(3)));
        let (got, lines, _) = r.run(&json!({ "auto": [row] }), false);
        assert_eq!(request(&got), (true, 0, 1));
        let seq = r.jobs()[0]["seq"].as_i64().expect("seq");
        assert_eq!(
            lines,
            [(
                format!(
                    "auto-continue: queued #{seq} for 01010101 (Fix the build), a 529, goes when Claude is back"
                ),
                true
            )]
        );
        let m = r.marker(&format!("{SID1}_u-1")).expect("a marker");
        assert_eq!(m["why"], "overloaded");
        assert_eq!(m["resetsAt"], Value::Null);
    }

    #[test]
    fn nothing_wanted_scans_nothing_and_writes_no_since() {
        let r = rig("auto-unwanted");
        r.chat(SID1, "Fix the build");
        let args = json!({ "auto": [limit_row(&r, SID1, "Fix the build", "u-1")] });
        for cfg in [
            None,
            Some("{}"),
            Some(r#"{"autoContinue":"off"}"#),
            Some(r#"{"autoContinue":"ask"}"#),
            Some(r#"{"autoContinue":"maybe"}"#),
        ] {
            if let Some(c) = cfg {
                r.put("config.json", c);
            }
            let (got, lines, wakes) = r.run(&args, false);
            assert_eq!(request(&got), (false, 0, 0), "{cfg:?}");
            assert!(lines.is_empty() && wakes.is_empty() && got.say.is_empty());
        }
        assert!(r.jobs().is_empty());
        assert!(!r.data("auto-continue.json").exists());
    }

    #[test]
    fn a_scan_without_a_since_writes_it() {
        let r = rig("auto-since");
        r.put("config.json", r#"{"autoContinue":"on"}"#);
        r.chat(SID1, "Fix the build");
        // cut before the switch was on: said once, quietly, not queued
        let (got, lines, _) = r.run(
            &json!({ "auto": [limit_row(&r, SID1, "Fix the build", "u-1")] }),
            false,
        );
        assert_eq!(request(&got), (false, 0, 0));
        assert_eq!(
            lines,
            [(
                "auto-continue: 01010101 not queued - far".to_string(),
                false
            )]
        );
        assert_eq!(
            auto_state_file(&r)["since"],
            json!(stamp_utc(r.now)),
            "the time of the scan"
        );
    }

    #[test]
    fn a_chat_with_a_job_and_the_chat_set_to_never_are_left() {
        let r = rig("auto-left");
        auto_on(&r);
        r.chat(SID1, "Fix the build");
        let args = json!({ "auto": [limit_row(&r, SID1, "Fix the build", "u-1")] });
        r.put(
            "queue/j-1.json",
            &format!("{{\"id\":\"j-1\",\"seq\":1,\"kind\":\"prompt\",\"state\":\"queued\",\"sessionId\":\"{SID1}\",\"createdAt\":\"2026-10-19T01:01:00.0000000Z\"}}"),
        );
        let (got, lines, _) = r.run(&args, false);
        assert_eq!(request(&got), (false, 0, 0));
        assert!(lines.is_empty(), "a busy chat says nothing");
        let _ = fs::remove_dir_all(r.data("queue"));
        r.put(
            "auto-continue.json",
            &format!(
                "{{\"v\":1,\"since\":\"{}\",\"noticed\":true,\"told\":false,\"chats\":{{\"{SID1}\":{{\"auto\":\"never\",\"at\":\"x\",\"title\":\"t\"}}}},\"streak\":{{}}}}",
                stamp_utc(r.now - Duration::hours(3))
            ),
        );
        for said in [true, false, false] {
            let (got, lines, _) = r.run(&args, false);
            assert_eq!(request(&got), (false, 0, 0));
            // a state is said once in the host's life, not each scan
            let want = [(
                "auto-continue: 01010101 not queued - never auto".to_string(),
                false,
            )];
            assert_eq!(lines, if said { &want[..] } else { &[] });
        }
        assert!(r.jobs().is_empty());
    }

    #[test]
    fn a_state_said_by_one_look_is_not_said_by_the_next_that_shares_the_set() {
        let r = rig("auto-said-shared");
        r.put("config.json", r#"{"autoContinue":"on"}"#);
        r.chat(SID1, "Fix the build");
        let args = json!({ "auto": [limit_row(&r, SID1, "Fix the build", "u-1")] });
        // the pre-check of [crate::lookqueue] said it, on the host's thread
        r.act
            .said
            .lock()
            .unwrap()
            .insert(format!("{SID1}|u-1|far").to_lowercase());
        let (got, lines, _) = r.run(&args, false);
        assert_eq!(request(&got), (false, 0, 0));
        assert!(lines.is_empty(), "{lines:?}");
    }

    #[test]
    fn a_marker_another_scan_makes_first_is_kept_and_nothing_is_queued() {
        let mut r = rig("auto-racer");
        auto_on(&r);
        r.chat(SID1, "Fix the build");
        let args = json!({ "auto": [limit_row(&r, SID1, "Fix the build", "u-1")] });
        // after the scan read data/auto, before the exclusive create
        r.act.racer = Arc::new(|dir, key| {
            fs::create_dir_all(dir).expect("a folder");
            fs::write(
                dir.join(format!("{key}.json")),
                r#"{"answer":"continue","source":"watcher","jobId":"j-theirs"}"#,
            )
            .expect("a marker");
        });
        let (got, lines, wakes) = r.run(&args, false);
        assert_eq!(request(&got), (false, 0, 0));
        assert!(lines.is_empty() && wakes.is_empty() && got.say.is_empty());
        assert!(r.jobs().is_empty());
        let m = r.marker(&format!("{SID1}_u-1")).expect("a marker");
        assert_eq!(m["source"], "watcher", "the racer's, not overwritten");
    }

    #[test]
    fn two_rows_of_one_chat_queue_one_and_three_chats_number_in_turn() {
        let r = rig("auto-two");
        auto_on(&r);
        r.chat(SID1, "Fix the build");
        r.chat(SID2, "Review the diff");
        let (got, lines, wakes) = r.run(
            &json!({ "auto": [
                limit_row(&r, SID1, "Fix the build", "u-1"),
                limit_row(&r, SID1, "Fix the build", "u-2"),
                limit_row(&r, SID2, "Review the diff", "u-3"),
            ] }),
            false,
        );
        assert_eq!(request(&got), (true, 0, 1), "auto is 1, not a count");
        assert_eq!(wakes, ["poke"]);
        assert_eq!(r.jobs().len(), 2);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|(_, always)| *always));
        // the first one queued is the one said
        assert_eq!(got.say.len(), 1);
        assert!(
            got.say[0]["text"]
                .as_str()
                .expect("text")
                .starts_with("Fix the build ")
        );
    }

    #[test]
    fn a_watcher_that_throws_is_logged_and_the_job_stays() {
        let r = rig("auto-watcher");
        auto_on(&r);
        r.chat(SID1, "Fix the build");
        let (got, lines, wakes) = r.run(
            &json!({ "auto": [limit_row(&r, SID1, "Fix the build", "u-1")] }),
            true,
        );
        assert_eq!(request(&got), (true, 0, 1));
        assert_eq!(wakes, ["poke"]);
        assert!(lines.contains(&("auto-continue: the watcher: boom".to_string(), false)));
        assert_eq!(r.jobs().len(), 1);
    }

    #[test]
    fn a_chat_that_cannot_be_read_says_so_in_its_marker_and_the_log() {
        let r = rig("auto-fails");
        auto_on(&r);
        // no transcript
        let (got, lines, _) = r.run(
            &json!({ "auto": [limit_row(&r, SID1, "Fix the build", "u-1")] }),
            false,
        );
        assert_eq!(request(&got), (false, 0, 0));
        assert!(r.jobs().is_empty());
        assert_eq!(
            lines,
            [(
                "auto-continue: 01010101 not queued - error: the chat could not be read"
                    .to_string(),
                true
            )]
        );
        let m = r.marker(&format!("{SID1}_u-1")).expect("a marker");
        assert_eq!(m["error"], "the chat could not be read");
        assert_eq!(m["jobId"], Value::Null);
        assert_eq!(m["seq"], json!([]));
    }

    #[test]
    fn titles_are_cut_at_24_units() {
        assert_eq!(
            auto_title("a title of 24 characters"),
            "a title of 24 characters"
        );
        assert_eq!(
            auto_title("a title of 25 characters!"),
            format!("a title of 25 character{ELLIPSIS}")
        );
        assert_eq!(sid8(SID1), "01010101");
        assert_eq!(sid8("abc"), "abc");
    }

    #[test]
    fn a_continue_goes_behind_the_first_ones_and_the_continues() {
        let view = |kind: &str, rule: &str, first: &str| JobView {
            job: json!({ "id": format!("{kind}{rule}{first}"), "kind": kind, "rule": rule }),
            first: first.to_string(),
        };
        let ids = |v: &[JobView]| -> Vec<String> {
            v.iter()
                .map(|x| x.job["id"].as_str().expect("id").to_string())
                .collect()
        };
        let mut v = vec![view("prompt", "", "x"), view("prompt", "", "y")];
        put_continue(&mut v, json!({ "id": "n1", "kind": "continue" }));
        assert_eq!(ids(&v)[0], "n1", "no continue or restart: first");
        let mut v = vec![
            view("prompt", "restart", "x"),
            view("prompt", "", "y"),
            view("Continue", "", "continue"),
            view("prompt", "", "z"),
        ];
        put_continue(&mut v, json!({ "id": "n2", "kind": "continue" }));
        assert_eq!(v[3].job["id"], "n2", "behind the last continue");
        assert_eq!(v[3].first, "continue");
        let mut v = vec![view("prompt", "restart", "x"), view("prompt", "", "y")];
        put_continue(&mut v, json!({ "id": "n3" }));
        assert_eq!(v[1].job["id"], "n3", "behind a restart");
    }

    #[test]
    fn a_panel_holds_a_chat_5_minutes_past_its_base() {
        let r = rig("hold");
        let entry = |sid: &str, entry: &str, kind: &str| Entry {
            session_id: sid.to_string(),
            entrypoint: entry.to_string(),
            kind: kind.to_string(),
            ..Entry::default()
        };
        let live = [entry(SID1, "claude-vscode", "interactive")];
        let now = r.now;
        assert_eq!(
            hold_until(SID1, Some(now), &live, now),
            Some(now + Duration::minutes(5))
        );
        assert_eq!(
            hold_until(SID1, None, &live, now),
            Some(now + Duration::minutes(5))
        );
        assert_eq!(
            hold_until(SID1, Some(now - Duration::minutes(5)), &live, now),
            None
        );
        assert_eq!(hold_until(SID2, Some(now), &live, now), None);
        assert_eq!(
            hold_until(SID1, Some(now), &[entry(SID1, "cli", "interactive")], now),
            None
        );
        assert_eq!(
            hold_until(SID1, Some(now), &[entry(SID1, "claude-vscode", "bg")], now),
            None
        );
        assert!(hold_until(SID1, Some(now), &[entry(SID1, "claude-vscode", "")], now).is_some());
    }

    /// A panel retries a 529 by itself: its chat waits till 5 minutes past
    /// the 529, not past now.
    #[test]
    fn a_529_chat_open_in_a_panel_is_held_5_minutes_past_the_529() {
        let r = rig("auto-529-panel");
        auto_on(&r);
        r.chat(SID1, "Fix the build");
        let began = (r.now - Duration::hours(1)).timestamp_millis();
        r.put(
            "../claude/sessions/4100.json",
            &format!("{{\"pid\":4100,\"sessionId\":\"{SID1}\",\"status\":\"idle\",\"kind\":\"interactive\",\"entrypoint\":\"claude-vscode\",\"startedAt\":{began}}}"),
        );
        let procs = json!([{ "pid": 4100, "parent": 1, "name": "claude",
            "start": stamp_utc(r.now - Duration::hours(1)) }]);
        let at = r.now - Duration::minutes(3);
        let mut row = limit_row(&r, SID1, "Fix the build", "u-1");
        row["why"] = json!("overloaded");
        row["at"] = json!(stamp_utc(at));
        row["resetsAt"] = Value::Null;
        let (got, _, _) = r.run(&json!({ "procs": procs, "auto": [row] }), false);
        assert_eq!(request(&got), (true, 0, 1));
        let jobs = r.jobs();
        assert_eq!(jobs[0]["deferWhy"], "vscode");
        assert_eq!(
            jobs[0]["deferUntil"],
            json!(stamp_utc(at + Duration::minutes(5)))
        );
    }
}
