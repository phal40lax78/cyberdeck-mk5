//! What the look leaves to PowerShell: the two places it writes the job
//! store, the crash continue
//! ([Invoke-ChatqCrashContinue](src/overlay-data.ps1)) and auto-continue's
//! scan ([Invoke-ChatqAutoContinueScan](src/auto-continue.ps1)). Rust finds
//! the candidates the pass a scan lands - the same filters, ported - and the
//! host sends them to a `look-queue` step only where there are any
//! ([crate::host::act::look_queue_job]); the step decides again, with
//! PowerShell's own checks, so a candidate Rust is wrong about is a step
//! that queues nothing. Never the same set twice in 5 minutes
//! ([Guard]): Rust saying ready where PowerShell says otherwise is not a
//! loop.
//!
//! The `not queued` lines the scan logs for a cut-off it would not queue
//! (`auto-continue: <sid8> not queued - never auto`) are Rust's too, quiet,
//! once in the host's life for each `sid|cut id|state`: PowerShell's said
//! them again from every step's fresh process, once a minute.

use crate::ask::step_row;
use crate::autostate::{self, AutoConfig, PassIn};
use crate::cutoff::cut_key;
use crate::types::{CiSet, Ctx, CutOff, Entry, Env, JobView, ms_of_wall, wall_of_ms};
use chatq_core::json::{get, ieq, truthy};
use chatq_core::time::Instant;
use chrono::{Duration, NaiveDateTime};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// The same candidates are not sent again within this long.
const AGAIN_MS: i64 = 5 * 60_000;
/// `Update-ChatOverlayAuto -Rows`: the scan rows' reach.
const SCAN_ROWS_HOURS: i64 = 13;

/// `$script:ChatqAutoSaid`: the `sid|cut id|state` keys whose `not queued`
/// line was said, lower-cased. Shared by the pass's pre-check here and the
/// step ([crate::lookstep::look_queue], through [crate::actions::ActEnv]),
/// which run on different threads, so that a line is said once in the host's
/// life, as in the one PowerShell process it was written for.
pub type Said = Arc<Mutex<HashSet<String>>>;

/// What the guard and the log keep between passes.
#[derive(Debug, Default)]
pub struct Guard {
    /// the keys last sent and when, epoch ms
    last: Option<(String, i64)>,
    /// the `not queued` lines said, for the host's life
    pub(crate) said: Said,
}

impl Guard {
    /// Whether `keys` could go now: not the set sent in the last 5 minutes.
    /// Nothing is recorded: the host does that once the job is queued
    /// ([Candidates::queued]).
    pub(crate) fn allows(&self, keys: &str, now_ms: i64) -> bool {
        !self
            .last
            .as_ref()
            .is_some_and(|(k, t)| k == keys && now_ms - t < AGAIN_MS)
    }

    /// [Guard::allows], and the set recorded as sent.
    #[cfg(test)]
    fn allow(&mut self, keys: &str, now_ms: i64) -> bool {
        let ok = self.allows(keys, now_ms);
        if ok {
            self.record(keys, now_ms);
        }
        ok
    }

    pub(crate) fn record(&mut self, keys: &str, now_ms: i64) {
        self.last = Some((keys.to_string(), now_ms));
    }

    /// The set last sent not held against a retry: its step failed or was
    /// dropped, so nothing was done with it.
    pub fn forget(&mut self) {
        self.last = None;
    }
}

/// What a landed scan found for the step.
#[derive(Clone, Debug, Default)]
pub struct Candidates {
    /// the restart rows the crash continue would continue
    pub crash: Vec<CutOff>,
    /// the cut-offs auto-continue's scan would look at: every scan row
    /// under 13 hours old, where one is ready, or `Since` is yet to be
    /// written
    pub auto: Vec<CutOff>,
    /// quiet log lines: the `not queued` ones
    pub logs: Vec<String>,
    /// the guard's key for the set, and the epoch ms it was found at
    keys: String,
    now_ms: i64,
    /// the crash rows [find] took out of `ctx.restart.scan` for the step:
    /// back there unless the job is queued ([Candidates::restore])
    removed: Vec<CutOff>,
}

impl Candidates {
    /// Anything for the step to do.
    pub fn any(&self) -> bool {
        !self.crash.is_empty() || !self.auto.is_empty()
    }

    /// The job is queued: the set is recorded as sent, so not sent again for
    /// 5 minutes, and the crash rows stay out of the scan.
    pub fn queued(&mut self, ctx: &mut Ctx) {
        ctx.lookq.record(&self.keys, self.now_ms);
        self.removed.clear();
    }

    /// The job is not queued (the lane busy or stalled, no steps): nothing
    /// is recorded and the crash rows are back, for the next pass.
    pub fn restore(&mut self, ctx: &mut Ctx) {
        ctx.restart.scan.append(&mut self.removed);
    }

    /// The step's rows, in the shape [step_row] gives.
    pub fn args(&self) -> Value {
        json!({
            "crash": self.crash.iter().map(step_row).collect::<Vec<_>>(),
            "auto": self.auto.iter().map(step_row).collect::<Vec<_>>(),
        })
    }
}

/// What [find] reads of the pass.
pub struct FindIn<'a> {
    pub config: &'a Value,
    pub paths: &'a crate::paths::OverlayPaths,
    pub wall: NaiveDateTime,
    pub clock: Instant,
    pub alive: &'a [Entry],
    pub jobs: &'a [JobView],
    pub eta: &'a crate::types::CiMap<String>,
    pub env: &'a Env,
}

fn busy_sessions(jobs: &[JobView]) -> CiSet {
    let mut s = CiSet::new();
    for j in jobs {
        let state = crate::words::text(get(Some(&j.job), "state"));
        let sid = crate::words::text(get(Some(&j.job), "sessionId"));
        if (ieq(&state, "queued") || ieq(&state, "running")) && !sid.is_empty() {
            s.insert(sid, ());
        }
    }
    s
}

/// The candidates of this landing, the guard applied but not recorded: a
/// crash row to send is taken out of `ctx.restart.scan`, so it is no row and
/// no ask meanwhile (`$ctx.RestartScan` without the keys sent), and is put
/// back by [Candidates::restore] where the job is not queued. None-but-logs
/// where there is nothing to send, or the same was sent in the last 5
/// minutes.
pub fn find(ctx: &mut Ctx, i: &FindIn) -> Candidates {
    let mut out = Candidates::default();
    let now_ms = ms_of_wall(&i.wall, i.env.zone);
    let zone = i.env.zone;
    let cfg_path = i.paths.core.config();
    let auto_path = i.paths.core.auto_state();
    let cfg: Option<AutoConfig> = ctx
        .auto
        .watch
        .get(&cfg_path, &auto_path, i.env.fl, zone)
        .ok()
        .cloned();
    let busy = busy_sessions(i.jobs);
    let asked = ctx.ask.asked.clone().unwrap_or_default();

    // the crash continue: every restart row, only where autoContinueCrash
    // is on
    if truthy(get(Some(i.config), "autoContinueCrash")) {
        let held = autostate::held_for_ask(i.alive);
        for r in &ctx.restart.scan {
            if !ieq(&r.why, "restart") {
                continue;
            }
            let Some(key) = cut_key(r) else { continue };
            if r.id.is_empty()
                || busy.contains_key(&r.id)
                || asked.contains_key(&key)
                || held.contains_key(&r.id)
            {
                continue;
            }
            if cfg
                .as_ref()
                .and_then(|c| c.chats.get(&r.id))
                .is_some_and(|p| ieq(&p.auto, "never"))
            {
                continue;
            }
            out.crash.push(r.clone());
        }
    }

    // auto-continue's scan, over the cut-offs of the last 13 hours
    if let Some(cfg) = cfg.filter(autostate::wanted) {
        let floor = i.wall - Duration::hours(SCAN_ROWS_HOURS);
        let rows: Vec<CutOff> = ctx
            .cut
            .scan
            .iter()
            .filter(|c| {
                !c.id.is_empty()
                    && c.at
                        .and_then(|m| wall_of_ms(m, zone))
                        .is_some_and(|a| a > floor)
            })
            .cloned()
            .collect();
        if !rows.is_empty() {
            // the markers and the jobs they name, of these rows
            let mut tmp = autostate::AutoCtx::default();
            let pass_in = PassIn {
                cfg_path: &cfg_path,
                auto_path: &auto_path,
                auto_dir: &i.paths.auto_dir(),
                queue_dir: &i.paths.core.queue_dir(),
                cut: &rows,
                open: i.jobs,
                live: i.alive,
                eta: i.eta,
                now: i.wall,
                clock: i.clock,
                look: true,
                zone,
                fl: i.env.fl,
            };
            tmp.read_markers(&pass_in);
            let mut every: Vec<Value> = i.jobs.iter().map(|j| j.job.clone()).collect();
            every.extend(tmp.ended.iter().filter(|j| truthy(Some(j))).cloned());
            let mut ready = false;
            for c in &rows {
                if busy.contains_key(&c.id) {
                    continue;
                }
                let st = autostate::state(
                    c,
                    &every,
                    i.alive,
                    &cfg,
                    tmp.markers.as_ref(),
                    i.wall,
                    i.eta,
                    zone,
                    i.env.fl,
                );
                if st.state == "ready" {
                    ready = true;
                    continue;
                }
                if matches!(
                    st.state.as_str(),
                    "terminal" | "never" | "far" | "late" | "stopped"
                ) {
                    let sid8: String = c.id.chars().take(8).collect();
                    let id = cut_key(c).map(|k| autostate::cut_id(&k).to_string());
                    let key = format!("{}|{}|{}", c.id, id.unwrap_or_default(), st.state);
                    let first = ctx
                        .lookq
                        .said
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(key.to_lowercase());
                    if first {
                        let words = match st.state.as_str() {
                            "never" => "never auto",
                            "terminal" => "in a terminal",
                            s => s,
                        };
                        out.logs
                            .push(format!("auto-continue: {sid8} not queued - {words}"));
                    }
                }
            }
            // a scan that finds no since writes it: the step is sent once
            if ready || cfg.since.is_none() {
                out.auto = rows;
            }
        }
    }

    // the guard: one step for a landing, never the same set within 5 minutes
    let mut keys: Vec<String> = out
        .crash
        .iter()
        .filter_map(cut_key)
        .map(|k| format!("crash|{k}"))
        .chain(
            out.auto
                .iter()
                .filter_map(cut_key)
                .map(|k| format!("auto|{k}")),
        )
        .collect();
    keys.sort();
    let keys = keys.join(",");
    if out.any() && !ctx.lookq.allows(&keys, now_ms) {
        out.crash.clear();
        out.auto.clear();
    }
    out.keys = keys;
    out.now_ms = now_ms;
    // a crash row sent is no row and no ask until the step ends
    if !out.crash.is_empty() {
        let sent: CiSet = out
            .crash
            .iter()
            .filter_map(cut_key)
            .map(|k| (k, ()))
            .collect();
        let (gone, kept): (Vec<CutOff>, Vec<CutOff>) = std::mem::take(&mut ctx.restart.scan)
            .into_iter()
            .partition(|r| cut_key(r).is_some_and(|k| sent.contains_key(&k)));
        ctx.restart.scan = kept;
        out.removed = gone;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_set_is_not_sent_again_within_five_minutes() {
        let mut g = Guard::default();
        assert!(g.allow("a,b", 0));
        assert!(!g.allow("a,b", 4 * 60_000));
        assert!(g.allow("a,b", 5 * 60_000));
    }

    #[test]
    fn the_guard_records_only_where_told_and_forgets_on_a_failure() {
        let mut g = Guard::default();
        assert!(g.allows("a", 0));
        assert!(g.allows("a", 1_000), "not recorded by asking");
        g.record("a", 0);
        assert!(!g.allows("a", 1_000));
        g.forget();
        assert!(g.allows("a", 1_000));
    }

    fn crash_row() -> CutOff {
        CutOff {
            id: "s1".into(),
            why: "restart".into(),
            cause: "crash".into(),
            at: Some(1),
            ..CutOff::default()
        }
    }

    #[test]
    fn a_set_not_queued_costs_no_guard_and_gives_the_crash_rows_back() {
        let mut ctx = Ctx::default();
        let mut c = Candidates {
            keys: "crash|s1".into(),
            now_ms: 0,
            removed: vec![crash_row()],
            ..Candidates::default()
        };
        c.restore(&mut ctx);
        assert_eq!(ctx.restart.scan.len(), 1);
        assert!(c.removed.is_empty());
        assert!(ctx.lookq.allows("crash|s1", 1_000));
    }

    #[test]
    fn a_set_queued_is_held_for_five_minutes_and_a_failed_step_frees_it() {
        let mut ctx = Ctx::default();
        let mut c = Candidates {
            keys: "crash|s1".into(),
            now_ms: 0,
            removed: vec![crash_row()],
            ..Candidates::default()
        };
        c.queued(&mut ctx);
        assert!(ctx.restart.scan.is_empty() && c.removed.is_empty());
        assert!(!ctx.lookq.allows("crash|s1", 4 * 60_000));
        ctx.lookq.forget();
        assert!(ctx.lookq.allows("crash|s1", 4 * 60_000));
    }

    #[test]
    fn another_set_goes_at_once_and_the_first_may_return_after_it() {
        let mut g = Guard::default();
        assert!(g.allow("a", 0));
        assert!(g.allow("b", 1_000));
        assert!(g.allow("a", 2_000));
    }

    #[test]
    fn candidates_are_any_when_a_row_is_in_either() {
        let mut c = Candidates::default();
        assert!(!c.any());
        c.logs.push("x".into());
        assert!(!c.any());
        c.auto.push(CutOff::default());
        assert!(c.any());
        assert_eq!(c.args()["auto"].as_array().map(Vec::len), Some(1));
        assert_eq!(c.args()["crash"].as_array().map(Vec::len), Some(0));
    }
}
