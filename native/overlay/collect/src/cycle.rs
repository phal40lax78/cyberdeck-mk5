//! One pass of the overlay: the order over the areas, with what lies outside
//! the core (cut-offs, auto states, live usage, the reset ask) taken from the
//! host's snapshot of the same moment, so a difference is the core's. The
//! watcher's word is asked here ([crate::watch]); the host-work notes are
//! written to the folder [crate::hostwork::State::dir] names, and the live
//! alerts' candidates come out in [PassOut::alerts], sent by no one yet.
//!
//! Left out, as gaps.md section 3 says: the verbs and `commands`, usage's
//! asks (its files are read: [crate::usage]), auto-continue (and the restart
//! look's crash continue; its rows are read: [crate::restarts]), the reset ask, the phone's sending, the log lines
//! PowerShell writes (but for what memory and the leaks log `-Always`, in
//! [PassOut::said]) and the save. Leaks and memory run as the hosts'
//! passes run them, never -Peek.
//! The pass order is gaps.md 1h's; `$err` is overwritten in 1b's order.

use crate::config::{Plat, config_value, ps_double, ps_int_round, read_overlay_config};
use crate::host::look::{AGAIN_MS, Due};
use crate::paths::OverlayPaths;
use crate::recent::{RecentCfg, age_recent, update_recent};
use crate::rows::{RowsIn, counts, rows};
use crate::types::{AutoState, CiMap, CiSet, Ctx, CutOff, Env, Pass, Row, Seams};
use chatq_core::json::{eq_str, get, ieq, to_ps_string, truthy};
use chatq_core::time::{Flavour, Instant};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::time::UNIX_EPOCH;

/// What the shadow takes from PowerShell's overlay.json.
#[derive(Clone, Debug, Default)]
pub struct PsInputs {
    /// `$Ctx.CutOff`, rebuilt from the rows PowerShell cut off: enough for
    /// the rows to take the same shape (every cut-off field is masked)
    pub cutoff: Vec<CutOff>,
    /// `$Ctx.AutoStates`, from the cut-off rows' `auto`
    pub auto: CiMap<AutoState>,
    /// the PS header, whose out-of-core fields the shadow's carries
    pub header: Map<String, Value>,
    /// the PS snapshot's `ui`, for the fields only its host knows
    pub ui: Value,
    /// `$Ctx.Config` as the snapshot carries it: what [ConfigWatch] follows,
    /// not what the shadow's pass runs on
    pub config: Value,
    /// the snapshot's `at`, epoch ms: when PowerShell's pass made it
    pub at: Option<i64>,
    /// PowerShell's `header.error` when only PowerShell could have raised
    /// it ([PS_ONLY])
    pub ps_error: Option<String>,
    /// header.usage's live entries and statuses, and header.usageWhy
    pub usage: crate::usage::Adopted,
    /// the shadow's own peek look's cut-offs, from a PowerShell step
    /// ([crate::ostep]): the pass makes the cut-off rows again from these
    /// ([PassOut::peek_rows]), to be compared with PowerShell's
    pub peek_cutoff: Option<Vec<CutOff>>,
    /// `header.ask` the Rust host's held one: dropped while Claude is at
    /// its limit by this pass's usage, as the reset ask's -Limited
    /// drops it each pass ([crate::usage::claude_limited])
    pub ask_limited: bool,
    /// the pass runs the cut-off look itself ([crate::cutoff]): its rows,
    /// the 12 h keep and its `cut off: ` error are the pass's own, and
    /// [PsInputs::cutoff] holds only the rows of a restart. Off for the
    /// Rust host, whose look runs as a PowerShell step
    pub native_look: bool,
    /// the Rust host's own look ([PsInputs::native_look] too): the scans run
    /// on a thread ([crate::host::lookscan]) - the pass decides by the
    /// cadence and hands back a [crate::host::lookscan::ScanJob] in
    /// [PassOut::scan] - and the host owns the restart rows even with
    /// autoContinueCrash on: nothing of PowerShell's to borrow
    pub worker: bool,
    /// a scan is out: the cadence holds, a look that comes due waits for it
    pub scan_out: bool,
    /// a scan's result landed in the context before this pass: the pass the
    /// markers are read again in (`$Ctx.CutAt -eq $Now`), and the one that
    /// finds the look-queue's candidates ([crate::lookqueue])
    pub landed: bool,
    /// the errors the landed scan raised, in the cycle's order and with its
    /// leads (`cut off: `, `restart: `), held to the next landing
    pub look_errors: Vec<String>,
    /// an answer's step is out, or the scan that follows it not yet landed:
    /// no ask in the header meanwhile, its timer counting on
    pub ask_out: bool,
    /// `header.tokens` as the Rust host's thread holds it
    /// ([crate::host::tokens]): the key is absent until a first sum is in,
    /// and a PowerShell host never has one
    pub tokens: Option<Value>,
    /// background work read to its end in this pass, past the slice and the
    /// 8 MB a pass: the board's scan ([crate::boardscan]), which has no next
    /// pass. A host's is false
    pub whole: bool,
}

/// The errors only PowerShell raises, by their lead: background work's,
/// which the Rust read never throws; the answered jobs', which it never
/// closes; and those of the parts that run in PowerShell alone - usage's
/// among them, as a live ask's throw reads as a file's. Each is set where
/// PowerShell sets it: the answered jobs' after the queue's, the rest after
/// usage's own and before Recent's.
const PS_ONLY: [&str; 7] = [
    "background: ",
    "answered jobs: ",
    "usage: ",
    "cut off: ",
    "restart: ",
    "auto-continue: ",
    "reset ask: ",
];

/// What the shadow takes from PowerShell rather than works out, and why;
/// its log lists them at the start. A field masked in the diff is either
/// here or the host's own ([HOST_OWN]).
pub const ADOPTED: &[(&str, &str)] = &[
    (
        "rows (cut off by a restart), only while autoContinueCrash is on",
        "the crash continue runs in PowerShell, with its own scan",
    ),
    (
        "header.usage (the live entries, and a status saying what an ask does)",
        "live usage asks the network",
    ),
    ("header.usageWhy", "live usage asks the network"),
    ("header.liveHold", "live usage asks the network"),
    (
        "header.ask.deadline",
        "the timer counts from when PowerShell's host first had the ask; taken where its keys are the shadow's",
    ),
    (
        "header.error (PowerShell's only)",
        "raised where the shadow cannot fail or does not run",
    ),
    ("ui.spin", "the host's own"),
    ("ui.console", "the host's own"),
    ("ui.consoleWin", "the host's own"),
    ("ui.closing", "the host's own"),
    (
        "config (at the start, and a read that differs from a file written as PowerShell read it)",
        "PowerShell reads it on verbs the shadow cannot see",
    ),
];

/// The masked fields the shadow makes but cannot see changed: the
/// snapshot's own, unread, which a click on the panel clears in the
/// PowerShell host alone, and stoppedByHand, daemons, sys and
/// snoozed and quiet, which PowerShell does not write.
pub const HOST_OWN: &[&str] = &[
    "pid",
    "at",
    "commands",
    "events",
    "counts.unread",
    "rows[*].unread",
    "rows[*].stoppedByHand",
    "rows[*].daemons",
    "rows[*].ctx",
    "rows[*].branch",
    "rows[*].quiet",
    "rows[*].modeSaid",
    "header.sys",
    "header.snoozed",
    "header.keychainHeld",
];

fn ms(v: Option<&Value>) -> Option<i64> {
    match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        _ => None,
    }
}

impl PsInputs {
    /// From PowerShell's snapshot as read (any shape: a missing part is
    /// none of it).
    pub fn from_snapshot(snap: &Value) -> PsInputs {
        let header = snap
            .get("header")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let mut cutoff = Vec::new();
        let mut auto = CiMap::new();
        for r in snap
            .get("rows")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
        {
            if !eq_str(r.get("status"), "cutoff") {
                continue;
            }
            let sid = to_ps_string(r.get("sessionId"));
            let a = r.get("auto").filter(|a| a.is_object());
            // Why is auto's cutWhy, its case kept, where the row has auto;
            // else the row's stop (words::stop_of) gives it back. Cause is
            // a restart's stop either way
            let stop = to_ps_string(r.get("stop"));
            let ended = ["oom", "crash", "restart"]
                .iter()
                .any(|k| stop.eq_ignore_ascii_case(k));
            let why = match a {
                Some(a) => to_ps_string(a.get("cutWhy")),
                None if ended => "restart".into(),
                None => stop.clone(),
            };
            cutoff.push(CutOff {
                id: sid.clone(),
                title: to_ps_string(r.get("title")),
                why,
                resets_at: ms(r.get("resetsAt")),
                at: ms(r.get("since")),
                cwd: to_ps_string(r.get("cwd")),
                path: to_ps_string(r.get("path")),
                cause: if ended { stop } else { String::new() },
                ..CutOff::default()
            });
            if let Some(a) = a {
                let s = |k: &str| to_ps_string(a.get(k));
                auto.insert(
                    sid,
                    AutoState {
                        state: s("state"),
                        words: s("words"),
                        long: s("long"),
                        tag: String::new(),
                        why: s("why"),
                        at: String::new(),
                        seq: a.get("seq").cloned().unwrap_or(Value::Null),
                        job_id: a.get("jobId").cloned().unwrap_or(Value::Null),
                    },
                );
            }
        }
        let ps_error = header
            .get("error")
            .and_then(Value::as_str)
            .filter(|e| PS_ONLY.iter().any(|l| e.starts_with(l)))
            .map(str::to_string);
        PsInputs {
            usage: crate::usage::Adopted::from_header(header.get("usage"), header.get("usageWhy")),
            ps_error,
            cutoff,
            auto,
            header,
            ui: snap.get("ui").cloned().unwrap_or(Value::Null),
            config: snap.get("config").cloned().unwrap_or(Value::Null),
            at: ms(snap.get("at")),
            peek_cutoff: None,
            ask_limited: false,
            native_look: false,
            worker: false,
            scan_out: false,
            landed: false,
            look_errors: Vec::new(),
            ask_out: false,
            tokens: None,
            whole: false,
        }
    }

    /// [PsInputs::ps_error] if it has one of these leads: each is set at its
    /// place in the pass.
    fn ps_error(&self, leads: &[&str]) -> Option<String> {
        self.ps_error
            .clone()
            .filter(|e| leads.iter().any(|l| e.starts_with(l)))
    }

    /// A header field PowerShell made outside the core, or `default`.
    fn take(&self, k: &str, default: Value) -> Value {
        self.header.get(k).cloned().unwrap_or(default)
    }
}

/// `$Ctx.Config` as the shadow keeps it. PowerShell reads config.json at
/// its start, on a reload and on a setting the panel changes: verbs the
/// shadow cannot see, so it reads the file when PowerShell's snapshot shows
/// a new config, and runs on its own parse. PowerShell read it after the
/// snapshot before that one was made; a file written since may not be
/// what it read, so where that file's parse differs the shadow takes
/// PowerShell's, and says so. At the start it takes PowerShell's too,
/// which may be older than the file.
#[derive(Clone, Debug, Default)]
pub struct ConfigWatch {
    /// what the pass runs on
    pub mine: Value,
    /// PowerShell's config as its last readable snapshot carried it
    pub last_ps: Value,
    /// a readable snapshot has been seen
    pub started: bool,
    /// the `at` of the last readable snapshot
    pub last_at: Option<i64>,
}

impl ConfigWatch {
    /// One step, before the pass: `ps` is PowerShell's snapshot (None when
    /// unreadable, which keeps [ConfigWatch::mine]), `path` config.json. A
    /// line for the log at the start and at each change PowerShell shows.
    pub fn step(
        &mut self,
        ps: Option<&PsInputs>,
        path: &Path,
        plat: Plat,
        fl: Flavour,
    ) -> Option<String> {
        let ps = ps?;
        let fresh =
            || read_overlay_config(path, plat, fl).map_or(Value::Null, |c| config_value(&c));
        let since = std::mem::replace(&mut self.last_at, ps.at);
        if !self.started {
            self.started = true;
            self.mine = ps.config.clone();
            self.last_ps = ps.config.clone();
            return differ(&fresh(), &ps.config).map(|d| {
                format!("config: config.json is not PowerShell's at the start, at {d}: following PowerShell's")
            });
        }
        if ps.config == self.last_ps {
            return None;
        }
        self.last_ps = ps.config.clone();
        let written = std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .is_some_and(|d| since.is_none_or(|at| d.as_millis() as i64 > at));
        let mine = fresh();
        let Some(d) = differ(&mine, &ps.config) else {
            self.mine = mine;
            return Some("config: read again at PowerShell's change, agree".into());
        };
        if written {
            self.mine = ps.config.clone();
            return Some(format!(
                "config: read again at PowerShell's change, differ at {d}, but config.json was written as PowerShell read it: following PowerShell's"
            ));
        }
        self.mine = mine;
        Some(format!(
            "config: read again at PowerShell's change, differ at {d}"
        ))
    }
}

/// Where two configs differ, by the diff's rules (numbers by value), or
/// None.
fn differ(rust: &Value, ps: &Value) -> Option<String> {
    let d = crate::diff::diff(&json!({ "config": ps }), &json!({ "config": rust }), &[]);
    (!d.is_empty()).then(|| {
        d.iter()
            .map(|d| d.path.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    })
}

/// One pass's outcome: the snapshot, and what PowerShell would have said in
/// overlay.log (`$err` too), for the shadow's own log.
#[derive(Debug, Default)]
pub struct PassOut {
    pub snap: Value,
    pub logs: Vec<String>,
    /// what PowerShell logs `-Always`, each an event: memory going low and
    /// back, a program growing
    pub said: Vec<String>,
    /// with [PsInputs::peek_cutoff]: this pass's cut-off rows, made from
    /// those in place of PowerShell's
    pub peek_rows: Option<Vec<Row>>,
    /// usage's `$busy`: a live chat busy or waiting, or a job running - for
    /// the Rust host's asks ([crate::host::usage]), the next pass's
    pub busy: bool,
    /// usage's `$cxBusy`: a Codex job running
    pub cx_busy: bool,
    /// the jobs found answered in the chat, for the host to close
    /// (the `answered-jobs` step)
    pub answered: Vec<String>,
    /// the live alerts the pass would send ([crate::alerts])
    pub alerts: Vec<crate::alerts::Candidate>,
    /// the cut-off look's `CutSig` ([crate::host::look::cut_sig]) and the
    /// pass's ETA, for the Rust host's look
    pub cut_sig: String,
    pub eta: CiMap<String>,
    /// the cut-off rows the pass made its rows of, where it ran the look
    /// ([PsInputs::native_look]): for the shadow to hold the ask's keys to
    pub cutoff: Vec<CutOff>,
    /// the scan the cadence said to start ([PsInputs::worker]): the host
    /// starts it on its thread
    pub scan: Option<crate::host::lookscan::ScanJob>,
    /// the ask the header carries, typed: the host announces it, and hands
    /// it to PowerShell's answer in the step's shape
    pub ask: Option<crate::ask::Ask>,
    /// what PowerShell's look-queue step is to do, found the pass a scan
    /// landed ([crate::lookqueue])
    pub look_queue: Option<crate::lookqueue::Candidates>,
}

/// The pass's rows again, on the shadow's peek look's cut-offs in place of
/// PowerShell's, and of those the cut-off rows alone: what [crate::diff::cut_rows]
/// holds against PowerShell's own.
pub fn peek_rows(ri: RowsIn, peek: &[CutOff], age_now: Instant, env: &Env) -> Vec<Row> {
    rows(&RowsIn { cutoff: peek, ..ri }, age_now, env)
        .into_iter()
        .filter(|r| eq_str(r.get("status"), "cutoff"))
        .collect()
}

/// `[int]` or `[double]` of a value it cannot take: the first sentence of
/// PowerShell's message alone, as its `Error: "..."` reason is worded by
/// each edition its own way. Only the shadow's log carries it, and a config
/// read by [read_overlay_config] never holds a value that cannot cast.
fn cast_error(v: Option<&Value>, ty: &str) -> String {
    format!(
        "Cannot convert value \"{}\" to type \"{ty}\".",
        to_ps_string(v)
    )
}

/// Step 12, the cut-off look: [crate::host::look::Cadence] says whether it
/// is due (the live chats' states and the queue's sig, a minute apart, at
/// once on a change), a look reads what moved ([crate::cutoff::scan]) with
/// the chats at work left out, and what no longer serves anything drops
/// the rows. What the cadence said, and the error a look raised.
fn cut_look(
    ctx: &mut Ctx,
    config: &Value,
    paths: &OverlayPaths,
    pass: &Pass,
    live: &[crate::types::Entry],
    seams: &Seams,
    env: &Env,
) -> (Due, Option<String>) {
    let sig = crate::host::look::cut_sig(
        live.iter()
            .map(|e| (e.session_id.as_str(), e.status.as_str())),
        ctx.queue.sig.as_deref().unwrap_or_default(),
    );
    let auto_want = ctx.auto.wanted(
        &paths.core.config(),
        &paths.core.auto_state(),
        env.fl,
        env.zone,
    );
    let on = crate::host::look::on(config, auto_want);
    let mut skip = CiSet::new();
    for e in live {
        let at_work = ieq(&e.status, "busy") || ieq(&e.status, "waiting");
        if at_work && !e.session_id.is_empty() {
            skip.insert(e.session_id.clone(), ());
        }
    }
    // the 168 h reach is counted from the clock at the scan, as `(Get-Date)`
    crate::cutoff::look_due(
        &mut ctx.cut,
        &sig,
        on,
        &skip,
        &pass.wall,
        env.zone.wall((seams.clock)()),
        env,
    )
}

/// Steps 12 and 13 for the Rust host ([PsInputs::worker]): the cadence
/// ([crate::host::look::Cadence], held while `scan_out`), and on a
/// [Due::Look] the [crate::host::lookscan::ScanJob], the caches moved into
/// it. Off drops both scans; the restart notes are looked at only where
/// cutOff, the ask or the crash continue is on.
#[allow(clippy::too_many_arguments)]
fn worker_look(
    ctx: &mut Ctx,
    config: &Value,
    paths: &OverlayPaths,
    pass: &Pass,
    wr: &crate::registry::WhatRuns,
    jobs: &[crate::types::JobView],
    scan_out: bool,
    seams: &Seams,
    env: &Env,
) -> (Due, Option<crate::host::lookscan::ScanJob>) {
    let sig = crate::host::look::cut_sig(
        wr.live
            .iter()
            .map(|e| (e.session_id.as_str(), e.status.as_str())),
        ctx.queue.sig.as_deref().unwrap_or_default(),
    );
    let auto_want = ctx.auto.wanted(
        &paths.core.config(),
        &paths.core.auto_state(),
        env.fl,
        env.zone,
    );
    let on = crate::host::look::on(config, auto_want);
    // the host counts the minute on the monotonic clock, not the wall's
    let mono_ms = pass.mono_ms;
    let due = ctx.cut.cadence.step(&sig, on, scan_out, mono_ms);
    match due {
        Due::Off => {
            ctx.cut.scan.clear();
            ctx.restart.scan.clear();
            (due, None)
        }
        Due::Wait => (due, None),
        Due::Look => {
            let mut working = CiSet::new();
            for e in &wr.live {
                let at_work = ieq(&e.status, "busy") || ieq(&e.status, "waiting");
                if at_work && !e.session_id.is_empty() {
                    working.insert(e.session_id.clone(), ());
                }
            }
            let restart_on = truthy(get(Some(config), "cutOff"))
                || crate::host::look::ask_any(config)
                || truthy(get(Some(config), "autoContinueCrash"));
            // the rows stay in the context while the scan is out
            let restart = std::mem::take(&mut ctx.restart);
            ctx.restart.scan = restart.scan.clone();
            let job = crate::host::lookscan::ScanJob {
                env: env.clone(),
                clock: (seams.clock)(),
                wall: pass.wall,
                mono_ms,
                working,
                cut_cache: std::mem::take(&mut ctx.cut.cache),
                reads: ctx.cut.reads,
                restart,
                restart_on,
                alive: wr.alive.clone(),
                jobs: jobs.to_vec(),
                host_work: paths.host_work(),
                auto_dir: paths.auto_dir(),
                procs: (seams.procs)(),
                code_logs: seams.code_logs.clone(),
                is_windows: seams.is_windows,
                host_alive: ctx.hostwork.alive.take(),
                background: Default::default(),
            };
            (due, Some(job))
        }
    }
}

/// Step 13, the restart look, on a [Due::Look] of the cut-off look's: the
/// chats a window's restart cut off ([crate::restarts::cutoffs]), for the
/// rows and the ask; none while neither is on. Dropped on a [Due::Off]. A
/// window still waiting for VS Code's log is looked at again in 2 s. `asked`
/// is the answered marks the cut-off look read ([crate::ask::AskCtx::asked]).
/// The error a look raised; the scan then stands.
#[allow(clippy::too_many_arguments)]
fn restart_look(
    ctx: &mut Ctx,
    config: &Value,
    paths: &OverlayPaths,
    pass: &Pass,
    due: Due,
    asked: &CiSet,
    alive: &[crate::types::Entry],
    jobs: &[crate::types::JobView],
    seams: &Seams,
    env: &Env,
) -> Option<String> {
    match due {
        Due::Off => ctx.restart.scan.clear(),
        Due::Wait => {}
        Due::Look => {
            if !(truthy(get(Some(config), "cutOff")) || crate::host::look::ask_any(config)) {
                ctx.restart.scan.clear();
                return None;
            }
            let real = crate::hostwork::alive_once();
            let hw = &ctx.hostwork.alive;
            let host_alive = |pid: i32, start: Option<Instant>| match hw {
                Some(f) => f(pid, start),
                None => real(pid, start),
            };
            let dir = paths.host_work();
            let i = crate::restarts::Inputs {
                dir: &dir,
                live: alive,
                asked,
                jobs,
                now: pass.wall,
                host_alive: &host_alive,
                prune: false,
            };
            return match crate::restarts::cutoffs(
                &mut ctx.restart,
                &mut ctx.background,
                &i,
                seams,
                env,
            ) {
                Ok(f) => {
                    ctx.restart.scan = f.rows;
                    if f.pending {
                        ctx.cut
                            .cadence
                            .again(crate::cutoff::wall_ms(&pass.wall) + AGAIN_MS);
                    }
                    None
                }
                Err(e) => Some(format!("restart: {e}")),
            };
        }
    }
    None
}

/// What [native_ask] takes from the pass.
struct AskIn<'a> {
    config: &'a Value,
    /// `header.usage`, for the limit
    usage: Option<&'a Value>,
    /// the restart rows are PowerShell's (the crash continue is on)
    borrowed: bool,
    alive: &'a [crate::types::Entry],
    jobs: &'a [crate::types::JobView],
}

/// Step 16, the reset ask, and the timed answer's deadline: `header.ask`
/// ([crate::ask::reset_ask]), or null. The scan of the cut-off look, all of
/// it, with the restart look's rows. The deadline is PowerShell's where its
/// ask has this one's keys, else the shadow's own timer's.
///
/// While the crash continue is on the restart rows are PowerShell's, made
/// without a uuid or ticks, so their keys cannot match its own: an ask of
/// PowerShell's with a restart in it is taken whole.
fn native_ask(
    ctx: &mut Ctx,
    ps: &PsInputs,
    i: &AskIn,
    paths: &OverlayPaths,
    pass: &Pass,
    seams: &Seams,
    env: &Env,
) -> (Value, Option<crate::ask::Ask>) {
    let secs = i64::from(crate::words::ps_int(get(Some(i.config), "askAutoSeconds")));
    let now_ms = pass.now.timestamp_millis();
    let ps_ask = ps.header.get("ask").filter(|a| a.is_object());
    if i.borrowed
        && let Some(a) = ps_ask
        && let Some((keys, restart)) = crate::host::look::keys_of(a)
        && restart > 0
    {
        ctx.ask.timer.step(Some((&keys[..], restart)), secs, now_ms);
        return (a.clone(), None);
    }
    let ask = crate::host::look::ask_any(i.config).then(|| {
        let asked = ctx.ask.asked.get_or_insert_with(|| {
            crate::restarts::ask_marks(&paths.auto_dir(), ".json", (seams.clock)())
        });
        let mut cut = ctx.cut.scan.clone();
        if !i.borrowed {
            cut.extend(ctx.restart.scan.iter().cloned());
        }
        crate::ask::reset_ask(
            &cut,
            &crate::autostate::held_for_ask(i.alive),
            asked,
            i.jobs,
            crate::usage::claude_limited(i.usage, now_ms),
            pass.wall,
            !ieq(&to_ps_string(get(Some(i.config), "autoContinue")), "ask"),
            env,
        )
    });
    let ask = ask.flatten();
    let own = ctx
        .ask
        .timer
        .step(ask.as_ref().map(|a| (&a.keys[..], a.restart)), secs, now_ms);
    // an answer out: the ask kept out of the header, its timer counting on
    let Some(a) = ask.filter(|_| !ps.ask_out) else {
        return (Value::Null, None);
    };
    let mut json = a.to_json(env.zone);
    if let (Some(d), Some(m)) = (
        crate::ask::deadline(ps_ask, Some(&a), own),
        json.as_object_mut(),
    ) {
        m.insert("deadline".into(), d.into());
    }
    // the N the watcher runs with, only where it is more than one: the words
    // of a Continue say how they go (the slots)
    let slots = crate::queue::slots(paths, env);
    if let (true, Some(m)) = (slots > 1, json.as_object_mut()) {
        m.insert("slots".into(), slots.into());
    }
    (json, Some(a))
}

/// The `why` of data/native/down.json, chatqd's line for a watcher that could
/// not be started (removed once one holds), or of blocked.json, its line for
/// phone replies it cannot read (removed once it reads them), as one line of
/// plain text. None for a file that is not there, or is odd or unreadable.
fn watcher_why(path: &std::path::Path, fl: chatq_core::time::Flavour) -> Option<String> {
    let v = chatq_core::fsx::read_json(path, fl);
    let why = get(v.as_ref(), "why")?.as_str()?;
    let line: String = why
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(200)
        .collect();
    Some(line.trim().to_string()).filter(|l| !l.is_empty())
}

/// One pass at `pass`'s time, on the config [ConfigWatch] keeps in `ctx`
/// (null where there is none, which `[int]` reads as 0).
pub fn pass(
    ctx: &mut Ctx,
    ps: &PsInputs,
    paths: &OverlayPaths,
    pass: &Pass,
    seams: &Seams,
    env: &Env,
) -> PassOut {
    let mut logs = Vec::new();
    let mut err: Option<String> = None;
    let config = ctx.config.mine.clone();
    let set = |err: &mut Option<String>, e: Option<String>| {
        if e.is_some() {
            *err = e;
        }
    };

    // 1. what runs
    let read = crate::registry::read_registry(
        &env.claude_home.join("sessions"),
        &mut ctx.registry,
        env.fl,
    );
    let wr = crate::registry::what_runs(&mut ctx.live, read, pass.wall, env.zone, seams, env.fl);
    set(&mut err, wr.error.clone());

    // 2-4. the tabs (read every 2 s), what each chat said, the prune; the
    // errors in PowerShell's order: the chats', the tabs' read, the tabs'
    let tabs_err = crate::tabs::refresh_tabs(
        &mut ctx.tabs,
        &paths.open_tabs(),
        pass,
        env.fl,
        env.zone,
        seams,
    );
    let (_open, terr) =
        crate::text::refresh_texts(&mut ctx.text, &wr.order, &ctx.tabs.tabs, pass, env);
    set(&mut err, terr.sessions);
    set(&mut err, tabs_err);
    set(&mut err, terr.tabs);

    // 5. background work, as the overlay host's pass does it: no -Whole
    // (8 MB a pass, past the slice one transcript)
    let (bg, out) = crate::background::update_work(
        &mut ctx.background,
        &mut ctx.foreground,
        &wr.live,
        &wr.alive,
        &ctx.text,
        pass,
        ps.whole,
        seams,
        env,
    );
    set(&mut err, ps.ps_error(&PS_ONLY[..1]));

    // 6-10. the queue, the answered jobs (closed in PowerShell alone, so its
    // error stands for theirs), the watcher's word, blocks (which ask the
    // lock afresh), eta
    let lock = paths.core.lock();
    let probe = || crate::watch::alive(&lock);
    let q = crate::queue::pass(&mut ctx.queue, paths, &ctx.text, pass, env, &probe);
    set(&mut err, q.error.clone());
    set(&mut err, ps.ps_error(&PS_ONLY[1..2]));
    let watcher = ctx.watcher.step(std::time::Instant::now(), &probe);

    // 10b. the host-work notes: the Windows hosts' passes alone
    if seams.is_windows && ctx.hostwork.dir.is_some() {
        crate::hostwork::update(
            &mut ctx.hostwork,
            &mut ctx.unread.chains,
            &wr.live,
            &wr.alive,
            &bg,
            &q.jobs,
            &ctx.text,
            pass,
            seams,
            env,
        );
    }

    // 11. usage: the files read here on PowerShell's cadences, the live
    // figures taken from its snapshot ([crate::usage::Adopted])
    let usage = crate::usage::pass(
        &mut ctx.usage,
        &config,
        &ps.usage,
        &ctx.queue.blocks,
        pass,
        env,
    );
    set(&mut err, usage.error.clone());

    // a live ask's throw, then 12-16. the cut-off look, restarts,
    // auto-continue, the reset ask. Run in PowerShell, so its error stands
    // for theirs - but for the cut-off look's own, where the pass runs the
    // look ([PsInputs::native_look]): its rows then, the 12 h keep applied,
    // and those of a restart, which PowerShell reads from its notes
    set(&mut err, ps.ps_error(&PS_ONLY[2..3]));
    // the restart rows are PowerShell's, not the pass's own
    let mut borrowed = false;
    let mut scan_job = None;
    let mut look_queue = None;
    let native_cut = if ps.native_look {
        // the Rust host's look: the cadence here, the scan on a thread
        // ([crate::host::lookscan]) whose result landed before the pass
        let due = if ps.worker {
            let (due, job) = worker_look(
                ctx,
                &config,
                paths,
                pass,
                &wr,
                &q.jobs,
                ps.scan_out,
                seams,
                env,
            );
            scan_job = job;
            for e in &ps.look_errors {
                set(&mut err, Some(e.clone()));
            }
            due
        } else {
            let (due, cut_err) = cut_look(ctx, &config, paths, pass, &wr.live, seams, env);
            set(&mut err, cut_err);
            // another process may have answered since: the marks are read at
            // the look, whatever the restart look's gate says (`$Ctx.AskState`)
            if matches!(due, Due::Look) {
                ctx.ask.asked = Some(crate::restarts::ask_marks(
                    &paths.auto_dir(),
                    ".json",
                    (seams.clock)(),
                ));
            }
            due
        };
        // the restart look: the chats a window's restart cut off, from the
        // notes. While autoContinueCrash is on, the shadow's crash continue
        // runs in PowerShell with its own scan, so its rows are borrowed; the
        // host's own are not.
        let crash = truthy(get(Some(&config), "autoContinueCrash"));
        let own = !crash || ps.worker;
        borrowed = !own;
        if ps.worker {
            // the candidates for PowerShell's look-queue step, the pass a scan
            // lands; a crash row sent is no row and no ask
            if ps.landed {
                look_queue = Some(crate::lookqueue::find(
                    ctx,
                    &crate::lookqueue::FindIn {
                        config: &config,
                        paths,
                        wall: pass.wall,
                        clock: (seams.clock)(),
                        alive: &wr.alive,
                        jobs: &q.jobs,
                        eta: &q.eta,
                        env,
                    },
                ));
            }
        } else if own {
            let asked = ctx.ask.asked.clone().unwrap_or_default();
            set(
                &mut err,
                restart_look(
                    ctx, &config, paths, pass, due, &asked, &wr.alive, &q.jobs, seams, env,
                ),
            );
        } else {
            // not this look's: a scan left from before must not come back
            ctx.restart.scan.clear();
        }
        // the limit rows, then a restart's: both only while cutOff is on
        let mut rows = Vec::new();
        if truthy(get(Some(&config), "cutOff")) {
            rows = crate::cutoff::keep(&ctx.cut.scan, pass.wall, env);
            if own {
                rows.extend(crate::restarts::keep(&ctx.restart.scan, pass.wall, env));
            } else {
                rows.extend(ps.cutoff.iter().filter(|c| ieq(&c.why, "restart")).cloned());
            }
        }
        // 14. auto-continue's states, over these rows; its own error, then
        // the reset ask's (PowerShell's, and the restart's when borrowed)
        if !own {
            // the borrowed restart's error stands before auto-continue's
            set(&mut err, ps.ps_error(&PS_ONLY[4..5]));
        }
        let a = crate::autostate::PassIn {
            cfg_path: &paths.core.config(),
            auto_path: &paths.core.auto_state(),
            auto_dir: &paths.auto_dir(),
            queue_dir: &paths.core.queue_dir(),
            cut: &rows,
            open: &q.jobs,
            live: &wr.alive,
            eta: &q.eta,
            now: pass.wall,
            clock: (seams.clock)(),
            look: if ps.worker {
                ps.landed
            } else {
                matches!(due, Due::Look)
            },
            zone: env.zone,
            fl: env.fl,
        };
        if let Err(e) = ctx.auto.pass(&a) {
            set(&mut err, Some(format!("auto-continue: {e}")));
        }
        // PowerShell's own auto-continue error (5) and reset ask error (6)
        // are never taken: the pass makes these states and this ask, crash
        // continue or not
        Some(rows)
    } else {
        set(&mut err, ps.ps_error(&PS_ONLY[3..]));
        None
    };
    let states = if ps.native_look {
        &ctx.auto.states
    } else {
        &ps.auto
    };

    // 16b. Copilot CLI's open chats, the Rust host's own
    // ([crate::copilot_cli]): read before unread, which follows them too
    crate::copilot_cli::refresh(&mut ctx.copilot, pass, seams, env);
    // Codex's and Antigravity's too ([crate::codex_live], [crate::agy_live])
    crate::codex_live::refresh(&mut ctx.codex, pass, seams, env);
    crate::agy_live::refresh(&mut ctx.agy, pass, seams, env, &paths.data());
    // the other providers' open chats, listed once for the feed and for
    // [crate::quiet]
    let mut others = ctx.copilot.live(env.zone);
    others.extend(ctx.codex.live(env.zone, &q.jobs));
    others.extend(ctx.agy.live(env.zone));
    // what the running chats did since, for the host to stamp; read only
    // where the host has set its start ([crate::actions_feed])
    if ctx.feed.start.is_some() {
        let mut live = crate::live_chats::claude(&wr.live, &ctx.text, seams, env);
        live.extend(others.iter().cloned());
        // Copilot Chat's, which get no row ([crate::copilot_chat]); a sid
        // already in the list is read as that one
        crate::copilot_chat::refresh(&mut ctx.copilot_chat, pass);
        let mut chats = ctx.copilot_chat.live();
        chats.retain(|c| live.iter().all(|l| !l.sid.eq_ignore_ascii_case(&c.sid)));
        live.extend(chats);
        ctx.feed.read(&live, pass, env);
    }

    // 17. unread, Windows only
    if seams.is_windows {
        let mut live = wr.live.clone();
        live.extend(ctx.copilot.entries());
        live.extend(ctx.codex.entries());
        live.extend(ctx.agy.entries());
        if let Some(l) = crate::unread::update_unread(&mut ctx.unread, &live, &ctx.tabs.tabs, seams)
        {
            logs.push(l);
        }
    }

    // 17a. a turn you stopped is no news: its dot taken back
    if seams.is_windows {
        let texts = &ctx.text.text;
        let (codex, agy) = (&ctx.codex, &ctx.agy);
        let by_hand = |sid: &str| {
            let path = texts.get(sid).and_then(|t| t.path.as_deref());
            path.and_then(|p| crate::cutoff::last_turn(p, env).ok().flatten())
                .is_some_and(|l| crate::restarts::stopped_by_hand(&l))
                || codex.stopped(sid)
                || agy.stopped(sid)
        };
        let at = pass.now.timestamp_millis();
        for sid in crate::stops::step(&mut ctx.stops, &ctx.unread.last_status, at, &by_hand) {
            ctx.unread.unread.remove(&sid);
        }
    }

    // 17b. snoozed chats woken, by the states unread just read: the Rust
    // host's own, no step of PowerShell's
    logs.extend(crate::snooze::step(
        &mut ctx.snooze,
        &ctx.unread.last_status,
        pass.now.timestamp_millis(),
    ));

    // 18. the live alerts, Windows only: Get-Date, not the pass's $now
    let alerts = if seams.is_windows && ctx.alerts.want {
        crate::alerts::update(
            &mut ctx.alerts,
            &wr.live,
            states,
            &bg,
            &ctx.text.text,
            &q.jobs,
            paths,
            env.zone.wall((seams.clock)()),
            std::time::Instant::now(),
            &crate::sys::idle_seconds,
            env,
            &mut logs,
        )
    } else {
        Vec::new()
    };

    // 19. rows; the chat's age reads the clock itself
    let ri = RowsIn {
        sessions: &wr.live,
        texts: &ctx.text,
        jobs: &q.jobs,
        eta: &q.eta,
        now: pass.now,
        cutoff: native_cut.as_deref().unwrap_or(&ps.cutoff),
        unread: &ctx.unread.unread,
        auto: states,
        background: &bg,
        tabs: &ctx.tabs.tabs,
        send_at: &q.send_at,
    };
    let mut rs = rows(&ri, (seams.clock)(), env);
    // 19a. the other providers' open chats among them, which rows(), whose
    // list is PowerShell's, does not make
    let at = (seams.clock)();
    let mut open = ctx.copilot.rows(&ctx.unread.unread, at, env);
    open.extend(ctx.codex.rows(&ctx.unread.unread, at, env));
    open.extend(ctx.agy.rows(&ctx.unread.unread, at, env));
    rs = crate::live_chats::placed(rs, open, at, env);
    // a snoozed chat is off the rows, so off the counts, the tray, the HUD
    // and the phone board; its job rows stay
    rs.retain(|r| !ctx.snooze.hides(r));
    // ... and a chat whose last turn you stopped says so
    for r in &mut rs {
        let sid = to_ps_string(r.get("sessionId"));
        if eq_str(r.get("status"), "idle") && ctx.stops.stopped.contains_key(&sid) {
            r.insert("stoppedByHand".into(), true.into());
        }
        // ... and what a chat has out, one by one ([crate::daemons])
        if let Some(list) = out.get(&sid).filter(|_| eq_str(r.get("kind"), "session")) {
            r.insert("daemons".into(), serde_json::json!(list));
        }
    }
    // ... and how full each chat's context is, its folder's branch and its mode
    // ([crate::context]); the Rust host's own too
    ctx.context.sidebar = ctx.codex.in_vscode();
    ctx.context
        .fill(&mut rs, &ctx.text, &q.jobs, env, &paths.core.queue_dir());
    // ... and which of those at work have gone quiet ([crate::quiet])
    ctx.quiet.fill(
        &mut rs,
        &crate::quiet::QuietIn {
            live: &others,
            texts: &ctx.text,
            jobs: &q.jobs,
            logs: std::path::Path::new(&paths.core.logs),
            permit: &paths.core.permit_dir(),
            permit_live: &paths.core.permit_live_dir(),
        },
        pass.now.timestamp_millis(),
        env,
    );
    // 19b. the VS Code tasks' rows, the Rust host's own, put among those of
    // rows(), whose list is PowerShell's
    if seams.is_windows {
        logs.extend(crate::tasks::refresh(
            &mut ctx.tasks,
            &paths.tasks(),
            pass,
            seams,
            env,
        ));
        rs = crate::tasks::placed(rs, &ctx.tasks.files, (seams.clock)(), env);
    }
    let peek_rows = ps
        .peek_cutoff
        .as_ref()
        .map(|pc| peek_rows(ri, pc, (seams.clock)(), env));

    // 20. Recent, less every live chat and every chat a row is for (the
    // shadow's own rows, the cut-off ones among them; update_recent drops
    // an empty id) and every snoozed one, then its ages
    let mut skip = CiSet::new();
    for s in wr
        .live
        .iter()
        .map(|e| e.session_id.clone())
        .chain(rs.iter().map(|r| to_ps_string(r.get("sessionId"))))
        .chain(ctx.snooze.chats.keys().map(str::to_string))
    {
        skip.insert(s, ());
    }
    let cfg_field = |k: &str| get(Some(&config), k);
    let rcfg = RecentCfg {
        count: ps_int_round(cfg_field("recent").unwrap_or(&Value::Null), env.fl).unwrap_or(0),
        pool: true,
        whole: true,
    };
    set(
        &mut err,
        update_recent(
            &mut ctx.recent,
            rcfg,
            &env.claude_home,
            &skip,
            pass,
            seams,
            env,
        )
        .map(|e| format!("recent: {e}")),
    );
    let now_ms = (seams.clock)().timestamp_millis();
    age_recent(&mut ctx.recent.recent, now_ms, env.zone);
    age_recent(&mut ctx.recent.more, now_ms, env.zone);

    // 21. counts, next, watch
    let c = counts(&rs, &q.jobs);
    let watch = crate::watch::header(watcher, q.queued_count);
    if let Some(e) = &err {
        logs.push(e.clone());
    }

    // 24. reloads
    if let Some(l) = crate::reloads::header_reloads(
        &mut ctx.reloads,
        &paths.reload_pending(),
        pass,
        env.fl,
        env.zone,
        seams,
    ) {
        logs.push(l);
    }

    // 25. a program growing fast, looked at first as memory's top programs
    // read its listing, then Windows' memory running short: the hosts'
    // passes alone (WantAsk), which never -Peek. Each throw is its own
    // overlay.log line and an empty answer, never $err
    let mut said = Vec::new();
    let walk = &*seams.sums;
    let leaks = match ps_double(cfg_field("leakGB").unwrap_or(&Value::Null), env.fl) {
        Some(gb) => crate::leaks::update_leaks(
            &mut ctx.leaks,
            &mut ctx.sums,
            pass.wall,
            gb,
            true,
            walk,
            &mut said,
        ),
        None => Err(cast_error(cfg_field("leakGB"), "System.Double")),
    }
    .unwrap_or_else(|e| {
        logs.push(format!("leak: {e}"));
        Vec::new()
    });
    let memory = match ps_int_round(cfg_field("memoryWarn").unwrap_or(&Value::Null), env.fl) {
        Some(warn) => crate::memory::update_memory(
            &mut ctx.mem,
            &mut ctx.sums,
            pass.wall,
            warn,
            true,
            &*seams.commit,
            walk,
            &mut said,
        ),
        None => Err(cast_error(cfg_field("memoryWarn"), "System.Int32")),
    }
    .unwrap_or_else(|e| {
        logs.push(format!("memory: {e}"));
        None
    });

    // the Rust host's own sys: physical memory and the data folder's drive,
    // which PowerShell does not write
    let sys = crate::sysinfo::update_sys(&mut ctx.sys, pass.wall, &paths.data(), &*seams.sys);

    // 26. the header, then its notes
    let auto_continue = to_ps_string(cfg_field("autoContinue"));
    let mut header = Row::new();
    header.insert("usage".into(), Value::Array(usage.usage));
    header.insert("usageText".into(), usage.text.into());
    if let Some(t) = &ps.tokens {
        header.insert("tokens".into(), t.clone());
    }
    header.insert("usageWhy".into(), ps.take("usageWhy", Value::Null));
    header.insert(
        "reload".into(),
        crate::reloads::reload_json_seen(&ctx.reloads.shown, &ctx.reloads.seen, env.zone),
    );
    header.insert("liveHold".into(), ps.take("liveHold", Value::Null));
    // the Rust host's alone, and only while a Mac's Keychain is held
    if let Some(k) = ps.header.get("keychainHeld").filter(|k| !k.is_null()) {
        header.insert("keychainHeld".into(), k.clone());
    }
    header.insert(
        "next".into(),
        q.next.clone().map_or(Value::Null, Value::from),
    );
    header.insert("watcher".into(), watch.into());
    // no watcher, and chatqd wrote why none could be started
    if !watcher && let Some(why) = watcher_why(&paths.core.native_file("down.json"), env.fl) {
        header.insert("watcherDown".into(), why.into());
    }
    // a watcher that runs and is kept from reading the phone
    if watcher && let Some(why) = watcher_why(&paths.core.blocked(), env.fl) {
        header.insert("watcherBlocked".into(), why.into());
    }
    header.insert("error".into(), err.clone().map_or(Value::Null, Value::from));
    header.insert("notes".into(), json!([]));
    header.insert("memory".into(), memory.map_or(Value::Null, |m| m.to_json()));
    // the last look's percent above 85, low or not, or at any level while a
    // leak is active: the status box's
    header.insert(
        "memoryPct".into(),
        crate::memory::header_pct(ctx.mem.pct, !leaks.is_empty()).map_or(Value::Null, Value::from),
    );
    header.insert(
        "leaks".into(),
        leaks.iter().map(crate::leaks::Leak::to_json).collect(),
    );
    header.insert("sys".into(), sys);
    header.insert("snoozed".into(), ctx.snooze.header());
    let (ask, ask_found) = if ps.native_look {
        native_ask(
            ctx,
            ps,
            &AskIn {
                config: &config,
                usage: header.get("usage"),
                borrowed,
                alive: &wr.alive,
                jobs: &q.jobs,
            },
            paths,
            pass,
            seams,
            env,
        )
    } else {
        let limited = ps.ask_limited
            && crate::usage::claude_limited(header.get("usage"), pass.now.timestamp_millis());
        let v = if limited {
            Value::Null
        } else {
            ps.take("ask", Value::Null)
        };
        (v, None)
    };
    header.insert("ask".into(), ask);
    header.insert("autoContinue".into(), auto_continue.clone().into());
    header.insert("autoOn".into(), ieq(&auto_continue, "on").into());
    // the live chats whose status word this version does not know, for the
    // notes; no field where there is none
    let odd: Vec<Value> = wr
        .alive
        .iter()
        .filter(|e| !e.status_word.is_empty())
        .map(|e| json!({ "word": e.status_word, "version": e.version }))
        .collect();
    if !odd.is_empty() {
        header.insert("unknownState".into(), Value::Array(odd));
    }
    let notes = crate::notes::notes(&header, (seams.clock)(), env);
    header.insert("notes".into(), Value::Array(notes));

    // 27. the snapshot, and ui as the headless host adds it
    let pv = |k: &str| truthy(get(Some(&ps.ui), k));
    let console_win = get(Some(&ps.ui), "consoleWin").and_then(Value::as_i64);
    let ui = json!({
        "spin": pv("spin"), "console": pv("console"), "closing": pv("closing"),
        "consoleWin": console_win.unwrap_or(0),
        "script": paths.script().to_string_lossy(),
        "claudeHome": env.claude_home.to_string_lossy(),
        "tabs": crate::tabs::ui_tabs(&ctx.tabs.tabs),
        "windows": crate::tabs::ui_windows(&ctx.tabs.windows),
    });
    let snap = crate::render::snapshot(&crate::render::Parts {
        header: &header,
        counts: &c.to_value(),
        config: &config,
        rows: &rs,
        recent: &ctx.recent.recent,
        recent_more: &ctx.recent.more,
        ui: &ui,
        at: (seams.clock)().timestamp_millis(),
    });
    let running = |j: &crate::types::JobView| eq_str(j.job.get("state"), "running");
    let busy = wr
        .live
        .iter()
        .any(|e| ieq(&e.status, "busy") || ieq(&e.status, "waiting"))
        || q.jobs.iter().any(running);
    let cx_busy = q
        .jobs
        .iter()
        .any(|j| running(j) && eq_str(j.job.get("provider"), "codex"));
    PassOut {
        snap,
        logs,
        said,
        peek_rows,
        busy,
        cx_busy,
        answered: q.would_close.clone(),
        alerts,
        cut_sig: crate::host::look::cut_sig(
            wr.live
                .iter()
                .map(|e| (e.session_id.as_str(), e.status.as_str())),
            ctx.queue.sig.as_deref().unwrap_or_default(),
        ),
        eta: q.eta.clone(),
        cutoff: native_cut.unwrap_or_default(),
        scan: scan_job,
        ask: ask_found,
        look_queue,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ps_inputs_come_from_its_cut_off_rows_and_header() {
        let s = json!({
            "header": { "watcher": "running", "usageText": "Claude 5h 3%" },
            "rows": [
                { "status": "idle", "sessionId": "a" },
                { "status": "cutoff", "kind": "cutoff", "sessionId": "b", "title": "t", "since": 5,
                  "resetsAt": 7.0, "cwd": "C:\\w", "path": "p",
                  "auto": { "state": "armed", "words": "w", "long": "l", "why": "", "seq": 3,
                            "jobId": null, "cutWhy": "five_hour" } },
            ],
            "ui": { "spin": true },
            "config": { "recent": 2, "autoContinue": "on" },
            "at": 1700000000000_i64,
        });
        let p = PsInputs::from_snapshot(&s);
        assert_eq!(p.config["recent"], json!(2));
        assert_eq!(p.at, Some(1700000000000));
        assert_eq!(p.cutoff.len(), 1);
        let c = &p.cutoff[0];
        assert_eq!(
            (c.id.as_str(), c.why.as_str(), c.at, c.resets_at),
            ("b", "five_hour", Some(5), Some(7))
        );
        assert_eq!(p.auto.get("B").map(|a| a.state.as_str()), Some("armed"));
        assert_eq!(p.take("usageText", Value::Null), json!("Claude 5h 3%"));
        let none = PsInputs::from_snapshot(&Value::Null);
        assert!(none.cutoff.is_empty() && none.config.is_null());
    }

    #[test]
    fn only_an_error_powershell_alone_raises_is_taken() {
        let p = |t: &str| PsInputs::from_snapshot(&json!({ "header": { "error": t } }));
        let e = |t: &str| p(t).ps_error;
        assert_eq!(e("cut off: x").as_deref(), Some("cut off: x"));
        assert_eq!(e("usage: x").as_deref(), Some("usage: x"));
        assert_eq!(e("reset ask: x").as_deref(), Some("reset ask: x"));
        assert_eq!(e("answered jobs: x").as_deref(), Some("answered jobs: x"));
        assert_eq!(e("queue: x"), None);
        assert_eq!(e("recent: x"), None);
        assert_eq!(e("usage x"), None);
        // background work's goes before the queue's, the answered jobs'
        // after it, the rest after usage's own
        let bg = p("background: x");
        assert_eq!(bg.ps_error(&PS_ONLY[..1]).as_deref(), Some("background: x"));
        assert_eq!(bg.ps_error(&PS_ONLY[1..]), None);
        let jobs = p("answered jobs: x");
        assert_eq!(
            jobs.ps_error(&PS_ONLY[1..2]).as_deref(),
            Some("answered jobs: x")
        );
        assert_eq!(jobs.ps_error(&PS_ONLY[2..]), None);
        let late = p("usage: x");
        assert_eq!(late.ps_error(&PS_ONLY[..2]), None);
        assert_eq!(late.ps_error(&PS_ONLY[2..]).as_deref(), Some("usage: x"));
    }

    #[test]
    fn the_peek_rows_are_the_cut_off_rows_of_the_peek_looks_cut_offs() {
        use crate::types::{Entry, TextState};
        let env = Env::real(Flavour::Desktop);
        let now = Instant::from_timestamp_millis(1_793_149_200_000).unwrap();
        // an idle chat, one cut off in PowerShell's look and one in the peek's
        let live = [Entry {
            session_id: "s".into(),
            status: "idle".into(),
            name: "S".into(),
            ..Entry::default()
        }];
        let cut = |id: &str, title: &str| CutOff {
            id: id.into(),
            title: title.into(),
            why: "limit".into(),
            at: Some(1_793_149_000_000),
            ..CutOff::default()
        };
        let (ps_cut, peek) = ([cut("p", "from PowerShell")], [cut("k", "from the peek")]);
        let (texts, jobs, eta, unread) = (TextState::default(), [], CiMap::new(), CiSet::new());
        let (auto, bg, send_at) = (CiMap::new(), CiMap::new(), CiMap::new());
        let ri = RowsIn {
            sessions: &live,
            texts: &texts,
            jobs: &jobs,
            eta: &eta,
            now,
            cutoff: &ps_cut,
            unread: &unread,
            auto: &auto,
            background: &bg,
            tabs: &[],
            send_at: &send_at,
        };
        let all = rows(&ri, now, &env);
        assert_eq!(all.len(), 2, "the idle row and PowerShell's cut-off");
        let pr = peek_rows(ri, &peek, now, &env);
        let got: Vec<(String, String)> = pr
            .iter()
            .map(|r| (to_ps_string(r.get("key")), to_ps_string(r.get("title"))))
            .collect();
        assert_eq!(got, [("c:k".to_string(), "from the peek".to_string())]);
        // the idle chat cut off in the peek is its own row, now a cut-off one
        let pr = peek_rows(ri, &[cut("s", "")], now, &env);
        assert_eq!(pr.len(), 1);
        assert_eq!(to_ps_string(pr[0].get("key")), "s:s");
        assert!(peek_rows(ri, &[], now, &env).is_empty());
    }

    /// A folder of its own for one [ConfigWatch] test, and config.json in it.
    fn watch_file(name: &str) -> std::path::PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/collect-config-watch")
            .join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d.join("config.json")
    }

    /// config.json as `cfg`, last written at epoch ms `at`.
    fn write_at(p: &Path, cfg: Value, at: i64) {
        std::fs::write(p, cfg.to_string()).unwrap();
        let t = UNIX_EPOCH + std::time::Duration::from_millis(at as u64);
        std::fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    const PLAT: Plat = Plat {
        windows: true,
        mac: false,
    };
    const AT: i64 = 1_800_000_000_000;

    /// PowerShell's snapshot with `config`, made at [AT].
    fn ps_with(config: Value) -> PsInputs {
        ps_at(config, AT)
    }

    /// PowerShell's snapshot with `config`, made at `at`.
    fn ps_at(config: Value, at: i64) -> PsInputs {
        PsInputs {
            config,
            at: Some(at),
            ..PsInputs::default()
        }
    }

    /// What [read_overlay_config] makes of `p` now.
    fn parsed(p: &Path) -> Value {
        config_value(&read_overlay_config(p, PLAT, Flavour::Desktop).unwrap())
    }

    #[test]
    fn the_watch_starts_on_powershells_config_not_the_files() {
        let p = watch_file("start");
        write_at(&p, json!({ "overlay": { "recent": 5 } }), AT - 10_000);
        let mut w = ConfigWatch::default();
        let ps = json!({ "recent": 1 });
        let l = w.step(Some(&ps_with(ps.clone())), &p, PLAT, Flavour::Desktop);
        assert!(w.started);
        assert_eq!(w.mine, ps);
        assert!(l.is_some_and(|l| l.contains("config.recent")));
        // a file that agrees says nothing
        let mut w = ConfigWatch::default();
        let same = parsed(&p);
        assert_eq!(
            w.step(Some(&ps_with(same)), &p, PLAT, Flavour::Desktop),
            None
        );
    }

    #[test]
    fn a_change_powershell_shows_takes_the_files_parse() {
        let p = watch_file("change");
        write_at(&p, json!({ "overlay": { "recent": 5 } }), AT - 10_000);
        let mut w = ConfigWatch::default();
        w.step(
            Some(&ps_with(json!({ "recent": 1 }))),
            &p,
            PLAT,
            Flavour::Desktop,
        );
        // PowerShell read the file again: the shadow runs on its own parse
        let fresh = parsed(&p);
        let l = w.step(Some(&ps_with(fresh.clone())), &p, PLAT, Flavour::Desktop);
        assert_eq!(w.mine, fresh);
        assert_eq!(
            l.as_deref(),
            Some("config: read again at PowerShell's change, agree")
        );
        // one PowerShell read some other way: the parse still, and a line
        write_at(&p, json!({ "overlay": { "recent": 7 } }), AT - 5_000);
        let mut theirs = parsed(&p);
        theirs["recent"] = json!(6);
        let l = w.step(Some(&ps_with(theirs)), &p, PLAT, Flavour::Desktop);
        assert_eq!(w.mine["recent"], json!(7));
        assert!(l.is_some_and(|l| l.ends_with("differ at config.recent")));
    }

    #[test]
    fn a_file_written_since_the_last_snapshot_that_differs_leaves_powershells() {
        let p = watch_file("newer");
        write_at(&p, json!({ "overlay": { "recent": 5 } }), AT - 10_000);
        let mut w = ConfigWatch::default();
        w.step(
            Some(&ps_with(json!({ "recent": 1 }))),
            &p,
            PLAT,
            Flavour::Desktop,
        );
        // written after PowerShell's read, before its snapshot: not its
        write_at(&p, json!({ "overlay": { "recent": 9 } }), AT + 1_000);
        let ps = json!({ "recent": 2 });
        let l = w.step(
            Some(&ps_at(ps.clone(), AT + 2_000)),
            &p,
            PLAT,
            Flavour::Desktop,
        );
        assert_eq!(w.mine, ps);
        assert!(l.is_some_and(|l| l.contains("config.recent")
            && l.ends_with(
                "but config.json was written as PowerShell read it: following PowerShell's"
            )));
        // written after the snapshot too
        write_at(&p, json!({ "overlay": { "recent": 4 } }), AT + 9_000);
        let ps = json!({ "recent": 3 });
        w.step(
            Some(&ps_at(ps.clone(), AT + 4_000)),
            &p,
            PLAT,
            Flavour::Desktop,
        );
        assert_eq!(w.mine, ps);
        // written as PowerShell read it, as the panel's setting is: its
        // parse where it agrees
        write_at(&p, json!({ "overlay": { "recent": 6 } }), AT + 11_000);
        let fresh = parsed(&p);
        let l = w.step(
            Some(&ps_at(fresh.clone(), AT + 12_000)),
            &p,
            PLAT,
            Flavour::Desktop,
        );
        assert_eq!(w.mine, fresh);
        assert_eq!(
            l.as_deref(),
            Some("config: read again at PowerShell's change, agree")
        );
    }

    #[test]
    fn no_change_powershell_shows_keeps_mine() {
        let p = watch_file("still");
        write_at(&p, json!({ "overlay": { "recent": 5 } }), AT - 10_000);
        let mut w = ConfigWatch::default();
        w.step(
            Some(&ps_with(json!({ "recent": 1 }))),
            &p,
            PLAT,
            Flavour::Desktop,
        );
        let ps = json!({ "recent": 3 });
        w.step(Some(&ps_with(ps.clone())), &p, PLAT, Flavour::Desktop);
        let mine = w.mine.clone();
        assert_eq!(mine["recent"], json!(5));
        // a hand edit with no reload: PowerShell's is the same, so is mine
        write_at(&p, json!({ "overlay": { "recent": 8 } }), AT - 1_000);
        assert_eq!(w.step(Some(&ps_with(ps)), &p, PLAT, Flavour::Desktop), None);
        assert_eq!(w.mine, mine);
    }

    #[test]
    fn a_null_config_on_both_sides_stays_null() {
        let p = watch_file("null");
        write_at(&p, json!({ "overlay": { "width": "wide" } }), AT - 10_000);
        let mut w = ConfigWatch::default();
        assert_eq!(
            w.step(Some(&ps_with(Value::Null)), &p, PLAT, Flavour::Desktop),
            None
        );
        assert_eq!(
            w.step(Some(&ps_with(Value::Null)), &p, PLAT, Flavour::Desktop),
            None
        );
        assert!(w.started && w.mine.is_null());
    }

    #[test]
    fn an_unreadable_snapshot_keeps_mine() {
        let p = watch_file("unreadable");
        write_at(&p, json!({ "overlay": { "recent": 5 } }), AT - 10_000);
        let mut w = ConfigWatch::default();
        assert_eq!(w.step(None, &p, PLAT, Flavour::Desktop), None);
        assert!(!w.started && w.mine.is_null());
        let ps = json!({ "recent": 1 });
        w.step(Some(&ps_with(ps.clone())), &p, PLAT, Flavour::Desktop);
        assert_eq!(w.step(None, &p, PLAT, Flavour::Desktop), None);
        assert_eq!(w.mine, ps);
    }

    #[test]
    fn every_masked_field_is_adopted_or_the_hosts_own() {
        for m in crate::diff::MASKS {
            assert!(
                HOST_OWN.contains(m) || ADOPTED.iter().any(|(a, _)| a == m),
                "{m} is masked but neither adopted nor the host's own"
            );
        }
    }

    #[test]
    fn a_cut_off_rows_stop_gives_its_why_and_cause_back() {
        let row = |sid: &str, stop: &str, auto: Value| json!({ "status": "cutoff", "sessionId": sid, "stop": stop, "auto": auto });
        let s = json!({ "rows": [
            row("a", "oom", Value::Null),
            row("b", "CRASH", Value::Null),
            row("c", "restart", Value::Null),
            row("d", "Overloaded", Value::Null),
            row("e", "restart", json!({ "state": "ask", "cutWhy": "RESTART" })),
        ] });
        let p = PsInputs::from_snapshot(&s);
        let got: Vec<_> = p
            .cutoff
            .iter()
            .map(|c| (c.why.as_str(), c.cause.as_str(), crate::words::stop_of(c)))
            .collect();
        assert_eq!(
            got,
            [
                ("restart", "oom", "oom".to_string()),
                ("restart", "CRASH", "CRASH".into()),
                ("restart", "restart", "restart".into()),
                ("Overloaded", "", "Overloaded".into()),
                ("RESTART", "restart", "restart".into()),
            ]
        );
    }
}
