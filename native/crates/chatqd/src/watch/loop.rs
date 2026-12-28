//! [Invoke-ChatqWatchLoop](src/watcher.ps1) as chatqd runs it (SPEC 7): the
//! control flow, the gates, the board and the reply poll native, each piece
//! of PowerShell work a helper step (SPEC 3.6). An open reply window is
//! listened to here; only a panic, or the system refusing chatqd its
//! connect, hands over to the PS watcher. Every input
//! from outside and every effect goes through [Host], so a replay can stand
//! in for the files, the clock and the steps.

use super::lane::LiveLane;
use super::permittick::{Asks, PermitAsk};
use super::probe::{self, Memo};
use super::repair::repair;
use super::replyact::Phone;
use super::resume::resume_disk;
use super::run::{self, Pick, RunLook, RunSeams, Shared, Started, ask_landed};
use super::runio::RunWorld;
use super::spawn::home;
use super::wait::{mtime, wait_until};
use super::{Ctx, KeepAwake, reply, save_state};
use crate::VERSION;
use crate::cli::run::{CHECK, Ev, Events, Line, RunKey};
use crate::cli::version::Versions;
use crate::http::Fail;
use crate::send::{ChatqdEnv, ChatqdTransport};
use crate::settled::Tell;
use chatq_core::asklanded;
use chatq_core::autooutage;
use chatq_core::autoscan::{self, AutoEnv, CutEntry, Env, Said};
use chatq_core::blockscan;
use chatq_core::board;
use chatq_core::config::read_config;
use chatq_core::fsx::{read_json, save_text, write_ascii_line};
use chatq_core::gates::{self, BlockedLane, UsageSoon};
use chatq_core::jobs::{self, Written, any_queued, found_by_id, get_jobs, lane, state_in};
use chatq_core::journal::Disk;
use chatq_core::json::{self, ieq, parse_tolerant_in, to_ps_string};
use chatq_core::lane::{self, Alert, Gate, Verdict};
use chatq_core::live::types::CiMap;
use chatq_core::log::add_log_line;
use chatq_core::paths::Paths;
use chatq_core::permittick::{self, Held, TickEnv};
use chatq_core::repeat;
use chatq_core::reping;
use chatq_core::replystate;
use chatq_core::reserve::{self, Hold};
use chatq_core::runlaunch::ExeFound;
use chatq_core::runpre::PreAlert;
use chatq_core::spare::{self, Spare};
use chatq_core::state::{Blocked, WatchState};
use chatq_core::stray;
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use chatq_core::timers::{self, Timers};
use chatq_core::whyheld::WhyHeld;
use chatq_send::{Alert as SendAlert, Caller, CallerKind, Carry, Sender, SystemEnv};
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

/// How the loop ended, and so what last.json says and what comes after.
pub enum Exit {
    Stopped,
    Empty,
    Restart,
    /// a panic, or the system refusing chatqd a poll's connect: the PS
    /// watcher takes over
    Handoff(String),
}

/// A `-Now` is a request of the moment: older than this it is ignored.
const NOW_FRESH: TimeDelta = TimeDelta::minutes(5);

/// The least between two looks for a reminder, unless the time the last gave
/// has come: a needs-input left for good must not have its transcript read
/// every pass.
const REPING_EVERY: TimeDelta = TimeDelta::minutes(1);

/// The wait before a job whose file could not be written is tried again.
const UNWRITTEN_WAIT: TimeDelta = TimeDelta::minutes(1);

/// `$script:ChatqDot`
pub(super) const DOT: char = '\u{00B7}';

/// Everything the loop reads from outside it and everything it does there.
pub trait Host {
    /// `Get-Date`
    fn now(&mut self) -> Instant;
    /// how the PowerShell chatqd stands in for reads a stamp
    fn flavour(&self) -> Flavour;
    /// the `panic` seam (SPEC 6.5): the first pass panics
    fn panic_seam(&self) -> bool {
        false
    }
    /// data/stop is there; it is deleted
    fn take_stop(&mut self) -> bool;
    /// data/stop is there; it is left
    fn stop_waiting(&mut self) -> bool;
    /// data/restart is there; it is deleted
    fn take_restart(&mut self) -> bool;
    /// data/restart is there; it is left
    fn restart_waiting(&mut self) -> bool {
        false
    }
    /// N, the runs the loop holds at once, read at each pick: 1 is one run
    /// at a time, [board::NO_CAP] no limit.
    fn parallel(&mut self) -> u32 {
        1
    }
    /// A fill from the look is a pass of its own: the pass is
    /// counted, as [Host::take_stop] counts the idle pass's, without taking
    /// the stop file.
    fn count_pass(&mut self) {}
    /// data/wake's `LastWriteTimeUtc`, None when it is not there
    fn wake_mtime(&mut self) -> Option<SystemTime>;
    /// data/wake's word, trimmed; "" when it does not read
    fn wake_word(&mut self) -> String;
    /// `Send-ChatqWake 'seen'`
    fn wake_seen(&mut self);
    /// [Get-ChatqJobs](src/queue.ps1), every job in the queue's order
    fn jobs(&mut self) -> Vec<Value>;
    /// [Confirm-ChatqAllowed](src/watcher.ps1), native: what the lane
    /// gate decided for `job`, and the alerts for the caller to send. Every
    /// write it makes is to `w`, before they go.
    fn confirm(&mut self, w: &mut WatchState, job: &Value) -> Verdict;
    /// [jobs::files_with_id]
    fn job_files(&mut self, id: &str) -> Vec<String>;
    /// [gates::usage_soon] on [Get-ChatqConfig](src/queue.ps1) as it is: the
    /// one place a replay stands in for Send-ChatqUsageSoon's answer
    fn usage_soon(
        &mut self,
        blocked: &[BlockedLane],
        queued: &[Value],
        sent: &[String],
        tried_at: Option<Instant>,
        now: Instant,
    ) -> UsageSoon;
    /// [Get-ChatqReserveHolds](src/queue.ps1) of the queued jobs, once a
    /// pass: the usage reserve's hold on each lane. None where there is no
    /// reserve, no usable figure, or a replay that has none.
    fn reserve(&mut self, _queued: &[Value], _now: Instant) -> Vec<(String, Hold)> {
        Vec::new()
    }
    /// [Get-ChatqSpareHolds](src/queue.ps1) of the queued jobs, once a pass:
    /// what each job for spare quota (`-WhenSpare`) waits for, by job id.
    /// None where no job is for spare quota or a replay that has none.
    fn spare(&mut self, _queued: &[Value], _now: Instant) -> Vec<(String, Spare)> {
        Vec::new()
    }
    /// [Test-ChatqReplyOpen](src/phone.ps1)
    fn reply_open(&mut self) -> bool;
    /// [Get-ChatqReplyPollSeconds](src/phone-down.ps1)
    fn poll_seconds(&mut self) -> u32;
    /// [Get-ChatqReplyPollSeconds](src/phone-down.ps1) `-InRun`: a run's
    /// tick asks it after each poll
    fn run_poll_seconds(&mut self) -> u32 {
        self.poll_seconds()
    }
    /// [Invoke-ChatqReplyPoll](src/phone.ps1) `-MinSeconds <min_seconds>`,
    /// as [reply::Poller::poll] runs it, asked for what `args` says (the
    /// loop's own poll: [reply::PollArgs::loop_poll]): how many messages
    /// were acted on
    fn poll(&mut self, w: &mut WatchState, min_seconds: u32, args: &reply::PollArgs) -> u32;
    /// the system refused a poll its connect ([reply::Poller::forbidden])
    fn poll_forbidden(&mut self) -> bool {
        false
    }
    /// [Get-ChatqReplyListenText](src/phone-down.ps1)
    fn listen_text(&mut self) -> String;
    /// [gates::held_summary_due], the summary's last failed try `tried_at`
    fn held_due(&mut self, tried_at: Option<Instant>) -> bool;
    /// [gates::reping_due] on the config and the jobs as they are. A replay
    /// that has no reminders leaves it false.
    fn reping_due(&mut self) -> bool {
        false
    }
    /// [reping::run]: the reminders due, recorded and sent. The time the
    /// next falls due, None for none.
    fn reping(&mut self, _w: &mut WatchState) -> Option<Instant> {
        None
    }
    /// [asklanded::look]: whether the answers the phone sent landed, each
    /// taken out of `w`, and the alert of one that did not. `quick` is the
    /// alert's, `tag` the `#<seq>` its log lines carry.
    fn ask_landed(&mut self, w: &mut WatchState, quick: bool, tag: Option<&str>);
    /// [gates::auto_wanted]
    fn auto_wanted(&mut self) -> bool;
    /// [Invoke-ChatqWatchAutoScan](src/auto-continue.ps1), native
    /// (docs/m7-spec.md 5.4): the scan for the chats a limit cut off, which
    /// queues a continue for each that passes its checks. Never fails: it
    /// logs. No step, and so no W.
    fn auto_scan(&mut self);
    /// [Clear-ChatqStrayFiles](src/queue.ps1), native (docs/m7-spec.md
    /// 3.3), and the log line the loop writes after it. Never fails.
    fn stray_sweep(&mut self);
    /// [Update-ChatqBlock](src/watcher.ps1) for `job`'s lane, native
    /// (docs/m7-spec.md 4.2): its limits read from the files and taken into
    /// `w`, the lane stamped scanned. Err is the read that threw, logged by
    /// the host, with `scannedAt` left as it was.
    fn block_scan(&mut self, job: &Value, w: &mut WatchState) -> Result<(), String>;
    /// data/usage-alerts.json as read, with no lock and no retry
    fn usage_alerts(&mut self) -> Option<Value>;
    /// [jobs::clear_defer]
    fn clear_defer(&mut self, id: &str) -> io::Result<Written>;
    /// [Find-ChatqJob](src/queue.ps1) `-Exact`: the job as its file holds it
    /// now. None when no job, or more than one, has the id.
    fn job(&mut self, id: &str) -> Option<Value> {
        jobs::find_exact(&self.jobs(), id).cloned()
    }
    /// [jobs::finish_job], while the job is `queued` or `running`: a job's
    /// end, for [complete].
    fn finish(&mut self, id: &str, state: &str, why: &str, result: Value) -> io::Result<Written>;
    /// [repeat::add]: `job` as its file holds it has ended for `why`, and one
    /// with an `every` has its next copy queued. Never fails: jobs.log says
    /// what came of it.
    fn repeat(&mut self, job: &Value, why: &str);
    /// [run::start](super::run::start): one job's run from the pre-run to
    /// the spawn, a job the lane let through. Some is the key of its cell,
    /// which the host holds and the loop drives;
    /// None where the run ended inside, its W saved and the board
    /// written. No step runs a job.
    fn start_run(&mut self, w: &mut WatchState, pick: &Pick) -> Option<RunKey>;
    /// The next event of any run's reader, waiting up to `wait`
    fn event(&mut self, wait: Duration) -> Option<Ev>;
    /// A line no run has was taken off the channel: its room is free again
    fn took(&mut self, line: &Line);
    /// A line of the run's stdout, taken
    fn run_line(&mut self, key: RunKey, line: &Line);
    /// The run's stdout closed
    fn run_end(&mut self, key: RunKey);
    /// What the look judges a run by
    fn run_look(&mut self, key: RunKey) -> RunLook;
    /// The look's permission gate of the run
    fn run_permit(&mut self, key: RunKey, w: &mut WatchState, now: Instant);
    /// `data/stop` is there: the run is to be cancelled
    fn run_by_stop(&mut self, key: RunKey);
    /// The look's cancel and deadline of the run: it is over, but for its
    /// finish, when one holds. And the alert of one that goes on, quiet
    fn run_check(&mut self, key: RunKey, now: Instant);
    /// The end of the run: the exit waits, the post-run, W saved and the
    /// board written
    fn run_finish(&mut self, key: RunKey, w: &mut WatchState);
    /// The run's test seams (`runTimeout`, `stDump`, `spawnFail`, `dieAt`),
    /// all off unless a seam file turns one on.
    fn run_seams(&self) -> RunSeams {
        RunSeams::default()
    }
    /// The post-runs a chatqd that died left in `data/native/run-*.post.json`,
    /// finished or dropped:
    /// before [Host::repair], which then fails what is left.
    fn resume(&mut self, _w: &mut WatchState) {}
    /// [repair]: what else a dead chatqd left, and the plugin's sync, once
    /// as the loop starts
    fn repair(&mut self) {}
    /// [probe::find_cli]: the CLI a run of `provider` starts, its version
    /// read into `versions`. No step, and so no W.
    fn find_cli(&mut self, provider: &str, versions: &mut Versions) -> ExeFound;
    /// [permittick::tick] of a run whose gate opened: whether a request of
    /// it is open. Without the job's file nothing is looked at.
    fn permit_tick(&mut self, w: &mut WatchState, ask: PermitAsk) -> bool;
    /// The phone told that a run's permission request ended as `state`: its
    /// alert's page, and the browser's notification where one went. Never
    /// fails: it logs.
    fn permit_ended(&mut self, _rid: &str, _state: &str) {}
    /// [Send-ChatqAlert](src/phone-extras.ps1) for each of `alerts`, in
    /// order, as chatq-send ports it: `job` is
    /// the job as the caller read it from disk, `tag` its `#<seq>` (the
    /// `$script:ChatqAlertJob` of the alerts' log lines). True when it ran;
    /// a panic in the crate is caught, logged `#<seq>: the alerts did not
    /// go: <why>` and false. No step, and so no W.
    fn send_alerts(&mut self, alerts: &[PreAlert], job: Option<&Value>, tag: &str) -> bool;
    /// [Send-ChatqHeldSummary](src/phone-extras.ps1) with no `-Force`, the
    /// carry (`ChatqSummaryTriedAt`) taken from `w` and given back to it.
    /// True when it ran: false only for a panic caught in the crate.
    fn held_summary(&mut self, w: &mut WatchState) -> bool;
    /// The send half of [Send-ChatqUsageSoon](src/phone-extras.ps1) for one
    /// `lane` [gates::usage_soon] found due, `queued` the pass's list, the
    /// carry taken from `w` and given back to it. Err is the claim that
    /// threw, or a panic caught in the crate, with `ChatqSoonTriedAt` set
    /// to now: the caller stops for the pass and waits out the retry.
    fn soon_send(
        &mut self,
        w: &mut WatchState,
        lane: &BlockedLane,
        queued: &[Value],
    ) -> Result<bool, String>;
    /// [Send-ChatqUsageReset](src/phone-extras.ps1) of `job`, the lane's
    /// block `was`, on the jobs file as it is read now. True when it went.
    fn usage_reset(&mut self, job: &Value, was: &Blocked, tag: &str) -> bool;
    /// [Set-ChatqKeepAwake](src/watcher.ps1)
    fn awake(&mut self, on: bool);
    /// [Save-ChatqWatchState](src/watcher.ps1)
    fn save_state(&mut self, w: &WatchState);
    /// [Write-ChatqBoard](src/alerts.ps1), from the state just saved
    fn board(&mut self);
    /// [Wait-ChatqUntil](src/watcher.ps1)
    fn wait(&mut self, until: Instant);
    /// [Write-ChatqWatchLog](src/watcher.ps1)
    fn wlog(&mut self, text: &str);
    /// chatqd.log
    fn dlog(&mut self, text: &str);
}

/// The host of a real run: the files under the tool's root, the clock and
/// real steps.
pub struct Live<'a> {
    pub(super) ctx: &'a Ctx,
    awake: KeepAwake,
    poller: reply::Poller,
    /// what the probe keeps from one confirm to the next
    pub(super) memo: Memo,
    /// the loop's passes begun, which a step's record names
    pass: u32,
    /// The ids of the runs going, in start order, for state.json's `runs`.
    /// Not in W: every step's answer replaces W whole
    /// Empty whenever no run is.
    pub(super) runs: Vec<String>,
    /// The N in force, for state.json's `slots`
    slots: u32,
    /// The one channel and byte bound of every run's reader
    events: Rc<Events>,
    /// The runs going, in start order, as the loop's [Going] names them.
    /// Held here, not by the loop, so that [Live::drop_runs] can kill them
    /// where a panic has unwound the loop.
    cells: Vec<(RunKey, Box<run::Cell>)>,
    /// `Write-ChatqDownError`'s once in ten minutes: the one carry of
    /// chatq-send's that W has no place for
    down_error_at: Option<Instant>,
    /// `parallel` in config.json was not a whole number, and chatqd.log said so
    parallel_said: bool,
    /// `$W.CutCache`: what the auto scan has read of each transcript, kept
    /// for chatqd's life (docs/m7-spec.md 5.4; a handoff starts the PS
    /// watcher's empty). Not in W, which no step carries it in any more.
    cut_cache: CiMap<CutEntry>,
    /// `$script:ChatqAutoSaid`: the `not queued` lines the scan has said
    auto_said: Said,
    /// `$script:ChatqPermitAsked`: the permission pushes of the last hour,
    /// every run's
    permits_asked: Vec<Instant>,
    /// the requests whose alert went by Web Push, till they end
    pub(super) permits_pushed: HashSet<String>,
    /// `$script:ChatqWakeAsked`: the last wake the phone asked for
    pub(super) wake_asked: Option<Instant>,
    /// chatqd queued something from the phone since the last `reply` step:
    /// the board that step kept for a resend is out of date
    pub(super) board_stale: bool,
    /// the `board` answer last sent and when it was built, sent again within
    /// 10 s ([super::boardlist])
    pub(super) board_cache: Option<(Instant, Value)>,
    /// `data/ask/` last tidied for a board
    pub(super) ask_tidied_at: Option<Instant>,
    /// `$script:ChatqPhoneLimitedAt`: the last toast of the phone's rate
    /// limit report, chatqd's or a `reply` step's
    pub(super) limited_toasted: Option<Instant>,
}

/// N, 1 to [board::NO_CAP], and whether `config.json`'s `parallel` was there
/// and not a whole number. Absent is no limit, and so is a value that is no
/// number (the loop says so once): every queued chat's job may run at once.
/// The `parallel` seam, which only a test sets, outranks the key. Read afresh
/// at each call, so a change takes effect at the next pick with no restart.
// Deferred: DEFERRED.md "Jobs side by side: known limits"
pub(super) fn parallel_in_force(ctx: &Ctx) -> (u32, bool) {
    if let Some(n) = ctx.seams.parallel {
        return (n.clamp(1, board::NO_CAP), false);
    }
    let cfg = read_config(&ctx.p.config(), ctx.fl);
    match json::get(Some(&cfg), "parallel") {
        None => (board::NO_CAP, false),
        Some(Value::Number(n)) => match n.as_f64().filter(|f| f.fract() == 0.0) {
            Some(f) => (f.clamp(1.0, f64::from(board::NO_CAP)) as u32, false),
            None => (board::NO_CAP, true),
        },
        Some(_) => (board::NO_CAP, true),
    }
}

/// N as [parallel_in_force] has it. The lane rule's switch reads it too
/// ([chatq_core::lane::LaneIo::runs_overlap]), so the rule is on exactly when
/// the loop runs side by side: the very value the loop's pick reads, read
/// again at each post-run. A `parallel` lowered to 1 while runs go therefore
/// turns the rule off for the post-runs of those runs.
pub(super) fn n_in_force(ctx: &Ctx) -> u32 {
    parallel_in_force(ctx).0
}

impl<'a> Live<'a> {
    pub fn new(ctx: &'a Ctx) -> Live<'a> {
        Live {
            ctx,
            awake: KeepAwake::default(),
            poller: reply::Poller::new(&ctx.seams),
            memo: Memo::new(ctx),
            pass: 0,
            runs: Vec::new(),
            slots: n_in_force(ctx),
            events: Rc::new(Events::new()),
            cells: Vec::new(),
            down_error_at: None,
            parallel_said: false,
            cut_cache: CiMap::new(),
            auto_said: Said::default(),
            permits_asked: Vec::new(),
            permits_pushed: HashSet::new(),
            wake_asked: None,
            board_stale: false,
            board_cache: None,
            ask_tidied_at: None,
            limited_toasted: None,
        }
    }

    /// The N in force
    pub fn slots(&self) -> u32 {
        self.slots
    }

    /// Every run's CLI killed and its settings file taken away, where a
    /// panic left the loop: each cell's guard does it as it drops.
    pub fn drop_runs(&mut self) {
        self.cells.clear();
        self.runs.clear();
    }

    /// A run the loop did not start, in the set: a test's way to hold cells
    /// without a pick.
    #[cfg(test)]
    pub(super) fn adopt(&mut self, id: &str, cell: Box<run::Cell>) {
        self.runs.push(id.to_string());
        self.cells.push((cell.key(), cell));
    }

    /// Calls `f` with the run's cell, which is out of the set while it is
    /// called, so that `f` may build an Io on the host.
    fn with_cell<R>(
        &mut self,
        key: RunKey,
        f: impl FnOnce(&mut Self, &mut run::Cell) -> R,
    ) -> Option<R> {
        let i = self.cells.iter().position(|(k, _)| *k == key)?;
        let (k, mut cell) = self.cells.remove(i);
        let r = f(self, &mut cell);
        self.cells.insert(i, (k, cell));
        Some(r)
    }

    pub(super) fn cfg_now(&self) -> Value {
        read_config(&self.ctx.p.config(), self.ctx.fl)
    }

    /// data/replies.json as [Read-ChatqBoardState](src/phone-down.ps1)
    /// reads it, for the poll's cadence and the listening line.
    fn replies_now(&self) -> Option<Value> {
        read_json(&self.ctx.p.replies(), self.ctx.fl)
    }
}

impl Live<'_> {
    /// [Host::auto_scan] over `env`, with the cache and the said-set this
    /// host keeps.
    fn auto_scan_in(&mut self, env: &AutoEnv) {
        autoscan::watch_scan(env, &mut self.cut_cache, &self.auto_said);
    }

    /// The run is out of the set.
    fn leave(&mut self, id: &str) {
        if let Some(i) = self.runs.iter().rposition(|r| r == id) {
            self.runs.remove(i);
        }
    }

    /// The run's own save still listed it: state.json must not keep it
    /// until the next save, which may be a pre-run that marks the next job
    /// running beside it, or the board's 30 s off.
    fn save_left(&mut self, w: &WatchState) {
        self.save_state(w);
    }

    /// One alert of the watcher's own, sent. What kept it from going, or its
    /// reply link off it, is in chatqd.log. A send may take the held summary
    /// along, so `w` says when that was last tried and is told of this try.
    pub(super) fn alert(&mut self, tag: Option<&str>, w: &mut WatchState, alert: &SendAlert) {
        let who = tag.map(|t| format!("{t}: ")).unwrap_or_default();
        match self.sending(tag, Some(w), |sender, carry| {
            sender.send(carry, alert).reply_skipped
        }) {
            // PowerShell logs no reason for a missing link
            Ok(Some(why)) => self.ctx.dlog(&format!("{who}no reply link - {why}")),
            Ok(None) => {}
            Err(why) => self.ctx.dlog(&format!("{who}the alert did not go: {why}")),
        }
    }

    /// chatq-send's Sender for one call,
    /// built here from what the seams hold, so that no step and no `Ctx`
    /// field is needed. The [Carry] is `w`'s three (`ChatqSummaryTriedAt`,
    /// `ChatqSoonTriedAt`, `ChatqUsageSent`) when `w` is given, and the down
    /// topic's mark always; all are given back after the call, a panic's
    /// too. A panic in the crate is caught and its text is the Err.
    pub(super) fn sending<R>(
        &mut self,
        tag: Option<&str>,
        w: Option<&mut WatchState>,
        f: impl FnOnce(&Sender, &mut Carry) -> R,
    ) -> Result<R, String> {
        let ctx = self.ctx;
        let seams = &ctx.seams;
        let capture = seams.alert_capture.clone();
        let transport = ChatqdTransport::new(capture.clone());
        let env = ChatqdEnv::new(
            SystemEnv::new(&ctx.p, ctx.fl),
            Box::new(Utc::now),
            seams.clock,
            seams.idle_seconds,
            seams.alive,
            capture,
        )
        .with_reply_server(seams.ntfy_base.clone());
        let caller = Caller {
            kind: CallerKind::Watcher,
            ps: PathBuf::from(&ctx.args.ps),
            job_tag: tag.map(str::to_string),
        };
        let log = |t: &str| ctx.wlog(t);
        let sender = Sender {
            paths: &ctx.p,
            caller: &caller,
            transport: &transport,
            env: &env,
            fl: ctx.fl,
            culture: &ctx.culture,
            log: &log,
        };
        let mut carry = Carry {
            summary_tried_at: w.as_deref().and_then(WatchState::summary_tried_at),
            soon_tried_at: w.as_deref().and_then(WatchState::soon_tried_at),
            usage_sent: w.as_deref().map(WatchState::usage_sent).unwrap_or_default(),
            down_error_at: self.down_error_at,
        };
        let r = catch_unwind(AssertUnwindSafe(|| f(&sender, &mut carry)));
        self.down_error_at = carry.down_error_at;
        if let Some(w) = w {
            if let Some(t) = carry
                .summary_tried_at
                .filter(|t| Some(*t) != w.summary_tried_at())
            {
                w.set_summary_tried_at(t);
            }
            if let Some(t) = carry
                .soon_tried_at
                .filter(|t| Some(*t) != w.soon_tried_at())
            {
                w.set_soon_tried_at(t);
            }
            let had = w.usage_sent();
            for k in carry.usage_sent.iter().filter(|k| !had.contains(k)) {
                w.add_usage_sent(k);
            }
        }
        r.map_err(|p| panic_text(&*p))
    }
}

/// What the reminders do through a [Live].
struct Reminders<'h, 'c> {
    live: &'h mut Live<'c>,
    w: &'h mut WatchState,
}

impl reping::Io for Reminders<'_, '_> {
    fn failed(&mut self, id: &str, why: &str) {
        self.live
            .dlog(&format!("{id}.json: the reminder was not recorded ({why})"));
    }
    fn ping(&mut self, p: reping::Ping) {
        let alert = SendAlert {
            job: Some(p.job),
            ..SendAlert::new("needs input", &p.text, 2)
        };
        self.live.alert(None, self.w, &alert);
        self.live.wlog(&p.line);
    }
}

/// What a caught panic said.
fn panic_text(p: &(dyn Any + Send)) -> String {
    p.downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic".to_string())
}

/// Deletes `path` when it is there, and says whether it was.
fn take(path: PathBuf) -> bool {
    if !path.exists() {
        return false;
    }
    let _ = fs::remove_file(path);
    true
}

/// What the auto scan reads and writes (docs/m7-spec.md 5.4): this watcher's
/// files, `$script:ChatClaudeHome` as chatqd's own `CLAUDE_CONFIG_DIR` else
/// `{home}/.claude`, the `alive` seam where a test sets it, and
/// watcher.log for the log lines.
fn auto_env(ctx: &Ctx) -> AutoEnv {
    let home = PathBuf::from(home(ctx));
    let claude_home = std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".claude"));
    auto_env_in(ctx, claude_home, home)
}

/// [auto_env] over the two homes it is given.
fn auto_env_in(ctx: &Ctx, claude_home: PathBuf, home: PathBuf) -> AutoEnv {
    let dir = ctx.p.log_dir();
    let log: Arc<dyn Fn(&str) + Send + Sync> = Arc::new(move |t| {
        let _ = add_log_line(&dir, "watcher.log", t, Utc::now());
    });
    let mut env = AutoEnv::new(ctx.p.clone(), ctx.fl, Zone::Local, claude_home, home, log);
    if let Some(alive) = ctx.seams.alive {
        env.alive = Some(Arc::new(move |_| alive));
    }
    env
}

/// The stray sweep's lines: `Write-ChatqWatchLog` of what
/// [Clear-ChatqStrayFiles](src/queue.ps1) took, and chatqd.log's
/// `stray sweep stopped: <why>`, which PowerShell has no word for.
fn stray_lines(ctx: &Ctx, s: &stray::Sweep) {
    if !s.removed.is_empty() {
        let n = s.removed.len();
        ctx.wlog(&format!(
            "removed {n} stray file(s) and folder(s) from data/queue"
        ));
    }
    if let Some(why) = s.stopped {
        ctx.dlog(&format!("stray sweep stopped: {why}"));
    }
}

/// [Update-ChatqBlock](src/watcher.ps1) for `job`'s lane at `now`: the
/// limits its provider's files give, by the job's `home`, taken into `w`
/// ([gates::scan_block]).
/// For an Antigravity job the block is the overlay's figure.
/// Deferred: DEFERRED.md "The Antigravity block reads the overlay's figure"
fn block_scan_of(ctx: &Ctx, job: &Value, w: &mut WatchState, now: Instant) -> Result<(), String> {
    let provider = to_ps_string(json::get(Some(job), "provider"));
    let dir = to_ps_string(json::get(Some(job), "home"));
    let user_home = home(ctx);
    let env = blockscan::Env {
        fl: ctx.fl,
        zone: Zone::Local,
        user_home: Path::new(&user_home),
    };
    let usage = || reserve::overlay_usage(&ctx.p, ctx.fl);
    let found = blockscan::block_of(&provider, &dir, now, &env, usage)?;
    gates::scan_block(w, &lane(job), found, now);
    Ok(())
}

/// The queued jobs' reserve waits and spare-quota waits, each by job id.
pub(super) type Holds = (Vec<(String, reserve::Hold)>, Vec<(String, spare::Spare)>);

/// What holds each queued job of `jobs` from going, for the board's `sends`
/// and the phone's Status: each lane's usage reserve, and each spare job's
/// wait.
pub(super) fn holds_of(p: &Paths, jobs: &[Value], now: Instant, fl: Flavour) -> Holds {
    let queued: Vec<Value> = jobs
        .iter()
        .filter(|j| state_in(j, &["queued"]))
        .cloned()
        .collect();
    (
        reserve::holds(p, &queued, now, fl),
        spare::holds(p, &queued, now, fl),
    )
}

/// [Get-ChatqBlocks](src/alerts.ps1) for the board and the phone's Status: the saved state's lanes,
/// or a scan while that state is only listening, which learns nothing about
/// limits. None where the scan fails, which PowerShell's board answers by
/// writing none.
pub(super) fn lanes_of(
    ctx: &Ctx,
    jobs: &[Value],
    now: Instant,
) -> Option<Vec<(String, board::Block)>> {
    let (fl, zone) = (ctx.fl, Zone::Local);
    let state = read_json(&ctx.p.state(), fl);
    if !json::truthy(json::get(state.as_ref(), "listening")) {
        return Some(board::blocks(state.as_ref(), now, fl, zone));
    }
    let user_home = home(ctx);
    let user_home = Path::new(&user_home);
    let env = blockscan::Env {
        fl,
        zone,
        user_home,
    };
    blockscan::lanes(jobs, now, &env)
        .inspect_err(|e| ctx.dlog(&format!("board: the lane scan failed: {e}")))
        .ok()
}

impl Host for Live<'_> {
    fn now(&mut self) -> Instant {
        Utc::now()
    }
    fn flavour(&self) -> Flavour {
        self.ctx.fl
    }
    fn panic_seam(&self) -> bool {
        self.ctx.seams.panic
    }
    /// Each pass begins here, so it is where the pass is counted.
    fn take_stop(&mut self) -> bool {
        self.pass += 1;
        take(self.ctx.p.stop())
    }
    fn stop_waiting(&mut self) -> bool {
        self.ctx.p.stop().exists()
    }
    fn take_restart(&mut self) -> bool {
        take(self.ctx.p.restart())
    }
    fn restart_waiting(&mut self) -> bool {
        self.ctx.p.restart().exists()
    }
    fn parallel(&mut self) -> u32 {
        let (n, bad) = parallel_in_force(self.ctx);
        if bad && !self.parallel_said {
            self.parallel_said = true;
            self.dlog("config parallel is not a whole number: no limit on runs at once");
        }
        self.slots = n;
        n
    }
    fn count_pass(&mut self) {
        self.pass += 1;
    }
    fn wake_mtime(&mut self) -> Option<SystemTime> {
        mtime(&self.ctx.p.wake())
    }
    fn wake_word(&mut self) -> String {
        fs::read_to_string(self.ctx.p.wake())
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    }
    fn wake_seen(&mut self) {
        let _ = fs::create_dir_all(&self.ctx.p.data);
        let _ = write_ascii_line(&self.ctx.p.wake(), "seen");
    }
    fn jobs(&mut self) -> Vec<Value> {
        get_jobs(&self.ctx.p.queue_dir(), self.ctx.fl, Zone::Local)
    }
    fn job_files(&mut self, id: &str) -> Vec<String> {
        jobs::files_with_id(&self.ctx.p.queue_dir(), id, self.ctx.fl)
    }
    fn confirm(&mut self, w: &mut WatchState, job: &Value) -> Verdict {
        let ctx = self.ctx;
        let env = autooutage::Env {
            p: &ctx.p,
            now: Utc::now(),
            fl: ctx.fl,
            zone: Zone::Local,
        };
        autooutage::check(&env, w, job, &mut |line| ctx.wlog(line));
        lane::gate(&mut LiveLane::new(ctx, &mut self.memo), w, job)
    }
    fn usage_soon(
        &mut self,
        blocked: &[BlockedLane],
        queued: &[Value],
        sent: &[String],
        tried_at: Option<Instant>,
        now: Instant,
    ) -> UsageSoon {
        let cfg = self.cfg_now();
        let fl = self.ctx.fl;
        gates::usage_soon(&cfg, blocked, queued, sent, tried_at, now, fl, Zone::Local)
    }
    fn reserve(&mut self, queued: &[Value], now: Instant) -> Vec<(String, Hold)> {
        reserve::holds(&self.ctx.p, queued, now, self.ctx.fl)
    }
    fn spare(&mut self, queued: &[Value], now: Instant) -> Vec<(String, Spare)> {
        spare::holds(&self.ctx.p, queued, now, self.ctx.fl)
    }
    fn reply_open(&mut self) -> bool {
        let p = &self.ctx.p;
        gates::reply_open(&self.cfg_now(), &p.replies(), Utc::now(), self.ctx.fl)
    }
    fn poll_seconds(&mut self) -> u32 {
        let st = self.replies_now();
        gates::reply_poll_seconds(st.as_ref(), false, Utc::now(), self.ctx.fl, Zone::Local)
    }
    fn run_poll_seconds(&mut self) -> u32 {
        let st = self.replies_now();
        gates::reply_poll_seconds(st.as_ref(), true, Utc::now(), self.ctx.fl, Zone::Local)
    }
    fn poll(&mut self, w: &mut WatchState, min_seconds: u32, args: &reply::PollArgs) -> u32 {
        let (ctx, pass) = (self.ctx, self.pass);
        // the poller is out while it runs, so that its acts have the host
        let mut poller = std::mem::take(&mut self.poller);
        let mut phone = Phone {
            live: self,
            pass,
            quick: args.quick,
            job: args.alert_job.clone(),
        };
        let acted = poller.poll(ctx, w, min_seconds, args, Utc::now(), &mut phone);
        self.poller = poller;
        acted
    }
    fn poll_forbidden(&mut self) -> bool {
        self.poller.forbidden()
    }
    fn listen_text(&mut self) -> String {
        let st = self.replies_now();
        let (fl, culture) = (self.ctx.fl, &self.ctx.culture);
        gates::listen_text(st.as_ref(), Utc::now(), fl, Zone::Local, culture)
    }
    fn held_due(&mut self, tried_at: Option<Instant>) -> bool {
        let cfg = self.cfg_now();
        let now = Utc::now();
        // the clock seam moves quiet hours only, as Get-ChatqNow does
        let quiet_at = self.ctx.seams.clock.unwrap_or(now);
        let (p, sys_now) = (&self.ctx.p, SystemTime::now());
        gates::held_summary_due_quiet(p, &cfg, tried_at, sys_now, now, quiet_at, Zone::Local)
    }
    fn reping_due(&mut self) -> bool {
        // the config first: with no -Reping the queue is not read for it
        let cfg = self.cfg_now();
        gates::reping_minutes(&cfg) > 0 && gates::reping_due(&cfg, &self.jobs())
    }
    fn reping(&mut self, w: &mut WatchState) -> Option<Instant> {
        let ctx = self.ctx;
        let mins = gates::reping_minutes(&self.cfg_now());
        if mins == 0 {
            return None;
        }
        // Get-ChatqNow: the clock seam, else now
        let now = ctx.seams.clock.unwrap_or_else(Utc::now);
        let mut io = Reminders { live: self, w };
        reping::run(&ctx.p, mins, now, ctx.fl, Zone::Local, &mut io)
    }
    fn ask_landed(&mut self, w: &mut WatchState, quick: bool, tag: Option<&str>) {
        let ctx = self.ctx;
        for l in asklanded::look(&ctx.p, w, Utc::now(), ctx.fl, Zone::Local) {
            let Some((text, chat)) = l.say else {
                continue;
            };
            let alert = SendAlert {
                job: Some(chat),
                loud: true,
                quick,
                ..SendAlert::new("reply", &text, 1)
            };
            self.alert(tag, w, &alert);
        }
    }
    fn auto_wanted(&mut self) -> bool {
        let state = read_json(&self.ctx.p.auto_state(), self.ctx.fl);
        gates::auto_wanted(&self.cfg_now(), state.as_ref())
    }
    fn auto_scan(&mut self) {
        let env = auto_env(self.ctx);
        self.auto_scan_in(&env);
    }
    fn stray_sweep(&mut self) {
        let ctx = self.ctx;
        let s = stray::sweep(&ctx.p, SystemTime::now(), gates::STRAY_HOURS, ctx.fl);
        stray_lines(ctx, &s);
    }
    fn block_scan(&mut self, job: &Value, w: &mut WatchState) -> Result<(), String> {
        let ctx = self.ctx;
        block_scan_of(ctx, job, w, Utc::now()).inspect_err(|e| {
            let lane = lane(job);
            ctx.dlog(&format!("block scan {lane}: {e}"));
        })
    }
    fn usage_alerts(&mut self) -> Option<Value> {
        // Get-ChatqUsageAlertState reads it once: no retry, as fsx's has
        let bytes = fs::read(self.ctx.p.usage_alerts()).ok()?;
        parse_tolerant_in(&bytes, self.ctx.fl).value
    }
    fn clear_defer(&mut self, id: &str) -> io::Result<Written> {
        jobs::clear_defer(&self.ctx.p, id, self.ctx.fl)
    }
    fn finish(&mut self, id: &str, state: &str, why: &str, result: Value) -> io::Result<Written> {
        let from: &[&str] = &["queued", "running"];
        let (p, fl, now) = (&self.ctx.p, self.ctx.fl, Utc::now());
        if let Some(job) = self.job(id) {
            repeat::owe(p, &job, why);
        }
        let w = jobs::finish_job(p, id, (from, state, why), result, (fl, now, None));
        if !matches!(w, Ok(Written::Saved(_))) {
            repeat::settled(p, id);
        }
        w
    }
    fn repeat(&mut self, job: &Value, why: &str) {
        let ctx = self.ctx;
        // the `dieAt` seam's one name that is no post-run call: the end is
        // written, its next copy is not made
        if ctx.seams.die_at.as_deref() == Some("repeat") {
            std::process::exit(chatq_core::journal::DIE_EXIT);
        }
        let env = Env {
            fl: ctx.fl,
            zone: Zone::Local,
            claude_home: probe::claude_home(ctx),
        };
        repeat::add(&ctx.p, job, why, &env, Utc::now());
        repeat::settled(&ctx.p, &text_of(job, "id"));
    }
    fn run_seams(&self) -> RunSeams {
        let s = &self.ctx.seams;
        RunSeams {
            timeout: s.run_timeout,
            st_dump: s.st_dump,
            spawn_fail: s.spawn_fail,
            die_at: s.die_at.clone(),
        }
    }
    fn start_run(&mut self, w: &mut WatchState, pick: &Pick) -> Option<RunKey> {
        let (ctx, events) = (self.ctx, Rc::clone(&self.events));
        // the run is in the set from before its pre-run, so each of the
        // run's saves has it (and `current` as a run wrote it), and out when
        // it has finished
        self.runs.push(pick.id.to_string());
        let mut io = RunWorld::new(self, ctx);
        let started = run::start(&mut io, &events, &mut run::spawn_live, &Disk, w, pick);
        drop(io);
        match started {
            Started::Go(cell) => {
                let key = cell.key();
                self.cells.push((key, cell));
                Some(key)
            }
            Started::Done => {
                self.leave(pick.id);
                self.save_left(w);
                None
            }
        }
    }
    fn event(&mut self, wait: Duration) -> Option<Ev> {
        self.events.wait(wait)
    }
    fn took(&mut self, line: &Line) {
        self.events.took(line);
    }
    fn run_line(&mut self, key: RunKey, line: &Line) {
        let ctx = self.ctx;
        self.with_cell(key, |h, cell| {
            cell.took(line);
            cell.line(&mut RunWorld::new(h, ctx), line);
        });
    }
    fn run_end(&mut self, key: RunKey) {
        self.with_cell(key, |_, cell| cell.end());
    }
    fn run_look(&mut self, key: RunKey) -> RunLook {
        let cell = self.cells.iter().find(|(k, _)| *k == key);
        cell.map(|(_, c)| c.look()).unwrap_or_default()
    }
    fn run_permit(&mut self, key: RunKey, w: &mut WatchState, now: Instant) {
        let ctx = self.ctx;
        self.with_cell(key, |h, cell| {
            cell.permit(&mut RunWorld::new(h, ctx), w, now);
        });
    }
    fn run_by_stop(&mut self, key: RunKey) {
        self.with_cell(key, |_, cell| cell.by_stop());
    }
    fn run_check(&mut self, key: RunKey, now: Instant) {
        let ctx = self.ctx;
        self.with_cell(key, |h, cell| {
            cell.check(&mut RunWorld::new(h, ctx), now);
        });
    }
    fn run_finish(&mut self, key: RunKey, w: &mut WatchState) {
        let Some(i) = self.cells.iter().position(|(k, _)| *k == key) else {
            return;
        };
        let (_, cell) = self.cells.remove(i);
        let id = cell.id().to_string();
        let ctx = self.ctx;
        cell.finish(&mut RunWorld::new(self, ctx), &Disk, w);
        self.leave(&id);
        self.save_left(w);
        // what a stopped run left queued must not hold the next run's room
        if self.cells.is_empty() {
            self.events.discard();
        }
    }
    fn resume(&mut self, w: &mut WatchState) {
        let ctx = self.ctx;
        resume_disk(self, ctx, w);
    }
    fn repair(&mut self) {
        let ctx = self.ctx;
        repair(self, ctx);
    }
    fn find_cli(&mut self, provider: &str, versions: &mut Versions) -> ExeFound {
        probe::find_cli(provider, &probe::find_env(self.ctx), versions)
    }
    fn permit_tick(&mut self, w: &mut WatchState, ask: PermitAsk) -> bool {
        let Some(job) = self.job(ask.job) else {
            return !ask.open.is_empty();
        };
        let ctx = self.ctx;
        let env = TickEnv {
            fl: ctx.fl,
            zone: Zone::Local,
            culture: &ctx.culture,
        };
        let mut asked = std::mem::take(&mut self.permits_asked);
        let mut held = Held {
            seen: ask.seen,
            open: ask.open,
            asked: &mut asked,
        };
        let mut io = Asks { live: self, w, job };
        let tool_of = |id: &str| ask.st.tool_of(id, ctx.fl);
        let asking = permittick::tick(
            &mut io,
            &ask.run,
            &env,
            ask.listing,
            &tool_of,
            &mut held,
            ask.now,
        );
        self.permits_asked = asked;
        asking
    }
    fn permit_ended(&mut self, rid: &str, state: &str) {
        let pushed = self.permits_pushed.remove(rid);
        let ctx = self.ctx;
        let st = match replystate::read(&ctx.p.replies(), ctx.fl, Zone::Local) {
            Ok(st) => st,
            Err(e) => return ctx.dlog(&format!("permit {rid}: the page was not told: {e}")),
        };
        let Some(aid) = st.permit_alert(rid) else {
            return;
        };
        let log = |t: &str| ctx.dlog(&format!("permit {rid}: {t}"));
        let tell = Tell {
            paths: &ctx.p,
            fl: ctx.fl,
            zone: Zone::Local,
            seams: &ctx.seams,
            log: &log,
        };
        tell.page(&read_config(&ctx.p.config(), ctx.fl), aid, state);
        if pushed {
            let text = match state {
                "allowed" => "Allowed",
                "refused" => "Denied",
                "timeout" => "Too late - the run went on without it",
                _ => "That run is over",
            };
            tell.browser(&format!("chatq-p-{rid}"), text);
        }
    }
    fn send_alerts(&mut self, alerts: &[PreAlert], job: Option<&Value>, tag: &str) -> bool {
        let ctx = self.ctx;
        let sent = self.sending(Some(tag), None, |sender, carry| {
            for a in alerts {
                let alert = SendAlert {
                    job: job.cloned(),
                    loud: a.loud,
                    ..SendAlert::new(a.event, &a.text, a.priority)
                };
                // PowerShell logs no reason for a missing link
                if let Some(why) = sender.send(carry, &alert).reply_skipped {
                    ctx.dlog(&format!("{tag}: no reply link - {why}"));
                }
            }
        });
        if let Err(why) = &sent {
            ctx.dlog(&format!("{tag}: the alerts did not go: {why}"));
        }
        sent.is_ok()
    }
    fn held_summary(&mut self, w: &mut WatchState) -> bool {
        let sent = self.sending(None, Some(w), |sender, carry| {
            sender.held_summary(carry, false);
        });
        if let Err(why) = &sent {
            self.ctx
                .dlog(&format!("the held summary did not go: {why}"));
        }
        sent.is_ok()
    }
    fn soon_send(
        &mut self,
        w: &mut WatchState,
        lane: &BlockedLane,
        queued: &[Value],
    ) -> Result<bool, String> {
        let slots = self.slots;
        let sent = self.sending(None, Some(&mut *w), |sender, carry| {
            sender.usage_soon(carry, lane, queued, slots)
        });
        sent.unwrap_or_else(|why| {
            // the claim that threw has logged and set this itself
            self.ctx.wlog(&format!("usage soon alert: {why}"));
            w.set_soon_tried_at(Utc::now());
            Err(why)
        })
    }
    fn usage_reset(&mut self, job: &Value, was: &Blocked, tag: &str) -> bool {
        let (jobs, was) = (self.jobs(), was_json(was));
        let sent = self.sending(Some(tag), None, |sender, carry| {
            sender.usage_reset(carry, job, &was, &jobs)
        });
        sent.unwrap_or_else(|why| {
            self.ctx
                .dlog(&format!("{tag}: the reset alert did not go: {why}"));
            false
        })
    }
    fn awake(&mut self, on: bool) {
        self.awake.set(on);
    }
    fn save_state(&mut self, w: &WatchState) {
        save_state(self.ctx, w, &self.runs, self.slots);
    }
    fn board(&mut self) {
        // Write-ChatqBoard's catch writes no board where its text throws
        let (p, fl, now) = (&self.ctx.p, self.ctx.fl, Utc::now());
        let jobs = get_jobs(&p.queue_dir(), fl, Zone::Local);
        let Some(blocks) = lanes_of(self.ctx, &jobs, now) else {
            return;
        };
        let (reserve, spare) = holds_of(p, &jobs, now, fl);
        let text = board::text(
            &p.queue,
            &jobs,
            &blocks,
            &reserve,
            &spare,
            self.slots,
            now,
            fl,
            Zone::Local,
            &self.ctx.culture,
        );
        if let Some(t) = text {
            let _ = save_text(&p.board(), &t);
        }
    }
    fn wait(&mut self, until: Instant) {
        wait_until(&self.ctx.p, until);
    }
    fn wlog(&mut self, text: &str) {
        self.ctx.wlog(text);
    }
    fn dlog(&mut self, text: &str) {
        self.ctx.dlog(text);
    }
}

/// Start-up's own writes, before the loop: the pid, a stale stop gone, the
/// `started` line, and the restore of a handed-over state.
pub fn start(ctx: &Ctx, w: &mut WatchState) {
    let p = &ctx.p;
    let _ = write_ascii_line(&p.pid(), &ctx.pid.to_string());
    if p.stop().exists() {
        let _ = fs::remove_file(p.stop());
    }
    ctx.wlog(&format!("watcher {} started ({VERSION})", ctx.pid));
    if w.restore(read_json(&p.state(), ctx.fl).as_ref(), Utc::now(), ctx.fl) {
        ctx.wlog("carrying on from the watcher before it");
    }
}

/// After `queue empty`: a shell that sent an answerable alert as this
/// watcher left saw it alive and started none, so one is to be started.
/// Never over a stop.
pub fn listen_after_empty(h: &mut dyn Host) -> bool {
    if h.stop_waiting() || !h.reply_open() {
        return false;
    }
    h.wlog("a phone alert went out as this watcher left - starting another to listen");
    true
}

/// `$j.<name>` as a string puts it.
pub(super) fn text_of(job: &Value, name: &str) -> String {
    json::to_ps_string(json::get(Some(job), name))
}

/// The queued jobs a walk passes over, whatever their lane says.
#[derive(Default)]
struct Aside {
    /// the ids a job not found by its own id has been named under
    lost_said: HashSet<String>,
    /// a job whose file could not be written, as it was then, by id, and the
    /// time it is tried again
    unwritten: HashMap<String, (Instant, Value)>,
    /// the reason each waiting job was last said to wait for, by id
    told: HashMap<String, WhyHeld>,
    /// a `-Now` no walk has answered yet
    asked: bool,
}

impl Aside {
    /// watcher.log's `#<seq> waits: <words>`, once until the job's reason
    /// changes. A lost job has its own line ([lost]).
    fn say(&mut self, h: &mut dyn Host, job: &Value, why: WhyHeld) {
        let id = text_of(job, "id");
        if why == WhyHeld::Lost || self.told.get(&id) == Some(&why) {
            return;
        }
        h.wlog(&why.line(&text_of(job, "seq")));
        self.told.insert(id, why);
    }

    /// Drops what was said of a job that is neither queued nor running any
    /// more: a running one may come back to the same wait.
    fn forget(&mut self, all: &[Value]) {
        self.told.retain(|id, _| {
            all.iter()
                .any(|j| text_of(j, "id") == *id && state_in(j, &["queued", "running"]))
        });
    }

    /// `job`, taken by a walk and dealt with, is queued as it was: neither
    /// its end nor its run's start was written (a file with no `history`, or
    /// one that stays locked), and the next walk would take it again at once.
    fn unwritten(&mut self, h: &mut dyn Host, job: &Value) {
        let id = text_of(job, "id");
        if h.job(&id).as_ref() != Some(job) {
            self.unwritten.remove(&id);
            return;
        }
        let until = h.now() + UNWRITTEN_WAIT;
        if self.unwritten.insert(id, (until, job.clone())).is_none() {
            h.dlog(&format!(
                "#{}: its job file could not be written - left queued, tried again every minute",
                text_of(job, "seq")
            ));
        }
    }

    /// The time `job` is held until, while its file is as it was.
    fn held(&self, job: &Value, now: Instant) -> Option<Instant> {
        let (until, was) = self.unwritten.get(&text_of(job, "id"))?;
        (*until > now && was == job).then_some(*until)
    }

    /// `chatqrun -Now`: every job held is tried again on this walk.
    fn release(&mut self, now: Instant) {
        for (until, _) in self.unwritten.values_mut() {
            *until = now;
        }
    }
}

/// What the idle pass and the look's between-runs duties share:
/// the timers, and what each duty remembers.
struct Duties {
    wake_seen: Option<SystemTime>,
    t: Timers,
    aside: Aside,
    /// the next reminder's time as the last look gave it, and when that look
    /// was
    reping_at: Option<Instant>,
    reping_tried: Option<Instant>,
}

impl Duties {
    fn new() -> Duties {
        Duties {
            wake_seen: None,
            t: Timers::new(),
            aside: Aside::default(),
            reping_at: None,
            reping_tried: None,
        }
    }

    fn held(&mut self, h: &mut dyn Host, w: &mut WatchState) {
        if h.held_due(w.summary_tried_at()) {
            // a panic waits as Send-ChatqHeldSummary's own failed try does
            if !h.held_summary(w) && h.held_due(w.summary_tried_at()) {
                let at = h.now();
                w.set_summary_tried_at(at);
            }
        }
    }

    /// A needs-input nobody answered, said again (chatnotify -Reping): looked
    /// for only while one is parked and the setting is on, at most once a
    /// minute unless the time the last look gave has come; that time keeps
    /// the loop up and caps its wait.
    fn reping(&mut self, h: &mut dyn Host, w: &mut WatchState) {
        if h.reping_due() {
            let at = h.now();
            let due = self.reping_at.is_some_and(|r| at >= r);
            if due || self.reping_tried.is_none_or(|t| at - t >= REPING_EVERY) {
                self.reping_tried = Some(at);
                self.reping_at = h.reping(w);
            }
        } else {
            self.reping_at = None;
        }
    }

    /// Both timers move whether the duty runs or not. Neither is a step
    /// (docs/m7-spec.md 3.3, 5.4): the host does the scan and the sweep.
    fn auto_stray(&mut self, h: &mut dyn Host, now: Instant) {
        if self.t.auto_due(now) && h.auto_wanted() {
            h.auto_scan();
        }
        if self.t.stray_due(now) {
            h.stray_sweep();
        }
    }
}

pub fn run(h: &mut dyn Host, w: &mut WatchState) -> Exit {
    // a run's journal is looked for on every start, a downgrade's too
    h.resume(w);
    h.repair();
    let mut first = true;
    let mut d = Duties::new();
    // PowerShell's $replyWasOpen and $listening: the loop's own, so false
    // after a restore too
    let mut reply_was_open = false;
    let mut listening = false;
    loop {
        if h.take_stop() {
            h.wlog("stop requested");
            return Exit::Stopped;
        }
        if h.take_restart() {
            h.wlog("a newer copy was installed - handing over");
            w.handoff = true;
            return Exit::Restart;
        }
        if first && h.panic_seam() {
            panic!("the panic seam");
        }
        first = false;
        let now = h.now();
        wake(h, w, &mut d, now);

        d.held(h, w);
        d.reping(h, w);
        // the phone's replies, while an alert that can be answered is out
        // or listening stands: at most every poll_every, however often the
        // loop comes round
        let reply_open = h.reply_open();
        if reply_was_open && !reply_open {
            h.wlog("replies closed");
        }
        reply_was_open = reply_open;
        let poll_every = if reply_open {
            h.poll_seconds()
        } else {
            timers::CLOSED_POLL_SECONDS
        };
        let polled = if reply_open {
            h.poll(w, poll_every, &reply::PollArgs::loop_poll())
        } else {
            0
        };
        // the system lets PowerShell out but not chatqd (a firewall): the
        // PS watcher listens, W and the caches with it, as up to 0.10.20;
        // the next chatqd to start tries again
        if h.poll_forbidden() {
            w.handoff = true;
            return Exit::Handoff(Fail::Forbidden.text());
        }
        let at = h.now();
        ask_landed(h, w, at, false, None);
        d.auto_stray(h, now);

        let all = h.jobs();
        let queued: Vec<Value> = all
            .iter()
            .filter(|j| state_in(j, &["queued"]))
            .cloned()
            .collect();
        if queued.is_empty() && reply_open {
            // Nothing to run, only listening: the machine may sleep, and
            // the board and the state are written on the way in and when a
            // reply did something, not every poll.
            if !listening || polled > 0 {
                h.awake(false);
                w.current = None;
                w.next = None;
                w.listening = true;
                h.save_state(w);
                h.board();
            }
            if !listening {
                listening = true;
                let text = h.listen_text();
                h.wlog(&format!("listening for phone replies {text}"));
            }
            // after a poll that acted, the next pass's MinSeconds waits
            if polled == 0 {
                let at = h.now();
                h.wait(at + TimeDelta::seconds(i64::from(poll_every)));
            }
            continue;
        }
        listening = false;
        w.listening = false;
        if queued.is_empty() {
            d.aside.forget(&all);
            // Tidy up first and look once more last thing: a job queued
            // while this one is on its way out gets only a poke.
            h.awake(false);
            w.current = None;
            w.next = None;
            h.save_state(w);
            h.board();
            if any_queued(&h.jobs()) {
                continue;
            }
            // the same for an alert a shell sent meanwhile
            if h.reply_open() {
                continue;
            }
            // a reminder still to send keeps the watcher up for it: the
            // same idle wait as queued jobs' (15 minutes at most)
            if let Some(r) = d.reping_at {
                let at = h.now();
                h.wait(r.min(timers::default_next_at(at)));
                continue;
            }
            h.wlog("queue empty");
            return Exit::Empty;
        }

        let now = h.now();
        let Walk {
            next_walk: mut next_at,
            mut due_at,
            at_held,
        } = match pick_one(h, w, &all, &queued, &mut d.aside, &[], now) {
            Walked::Took => continue,
            // the run holds the loop until the cells are done, the last
            // finish going back to the top of the pass
            Walked::Started(g) => {
                hold(h, w, &mut d, vec![g]);
                continue;
            }
            Walked::Nothing(walk) => walk,
        };

        if let Some(s) = soon(h, w, &queued, now) {
            next_at = next_at.min(s);
            due_at = Some(due_at.map_or(s, |d| d.min(s)));
        }
        h.awake(timers::keep_awake(now, due_at, at_held));
        w.next = Some(stamp_utc(next_at));
        // listening shortens the wait, which must not rewrite the board
        // any more often than before; both by the clock as it is now
        let at = h.now();
        if d.t.board_due(at, reply_open, polled > 0) {
            h.save_state(w);
            h.board();
        }
        // a reminder due sooner caps the wait, not the state's `next`
        let wake = d.reping_at.map_or(next_at, |r| next_at.min(r));
        h.wait(timers::wake_at(wake, at, reply_open, poll_every));
    }
}

/// A run going, as the loop holds it: what
/// a pick judges by. The run itself is the host's, under `key`.
struct Going {
    key: RunKey,
    seq: String,
    /// [lane] of the job
    lane: String,
    /// its chat: None for a job with no `sessionId`, which never collides
    chat: Option<String>,
}

/// A job's chat key: its lane and `sessionId`, case-blind, since a session
/// id is addressed inside a home.
fn chat_of(job: &Value) -> Option<String> {
    let sid = text_of(job, "sessionId");
    (!sid.is_empty()).then(|| format!("{}\n{sid}", lane(job)).to_lowercase())
}

/// `CHECK` as the look's clock counts it.
fn check_span() -> TimeDelta {
    TimeDelta::from_std(CHECK).unwrap_or(TimeDelta::seconds(5))
}

/// What the look took of a turn's events: a line or an end goes to its run,
/// one that names none goes back to the budget. True for an end.
fn take_event(h: &mut dyn Host, going: &[Going], ev: Ev) -> bool {
    let mine = |k: RunKey| going.iter().any(|g| g.key == k);
    let end = matches!(ev, Ev::End(_));
    match ev {
        Ev::Line(k, line) if mine(k) => h.run_line(k, &line),
        Ev::Line(_, line) => h.took(&line),
        Ev::End(k) if mine(k) => h.run_end(k),
        Ev::End(_) => {}
    }
    end
}

/// The loop with runs going, in place of
/// the idle pass until the last of them has finished. Each turn takes an
/// event, makes the look when `CHECK` has passed, finishes the first run
/// that is over, and fills a free slot, but never in a turn that finished a
/// run.
///
/// At N = 1 no slot is ever free beside a run, there is no drain and no
/// between-runs duty: the turn is a run's tick and finish, and the last finish
/// returns to the idle pass.
fn hold(h: &mut dyn Host, w: &mut WatchState, d: &mut Duties, mut going: Vec<Going>) {
    let mut shared = Shared::new(h);
    let mut last_look = h.now();
    // when the next walk is due: now after a fill or a finish, the walk's
    // own time after one that found nothing
    let mut next_walk = last_look;
    // what the last walk read of each queued job ([walk_key]): a job queued
    // beside a run writes no wake, so a job not in this, new or changed, is
    // what makes the look walk again (see the look's between-runs duties)
    let mut seen: HashSet<String> = HashSet::new();
    loop {
        let slots = h.parallel() as usize;
        let over = going.iter().any(|g| h.run_look(g.key).over);
        let free = slots.saturating_sub(going.len());
        // while a stop or a restart waits no pick runs: a new run would be cut at once, or would starve the restart
        let picking = free > 0 && !h.stop_waiting() && !h.restart_waiting();
        let wait = if over {
            Duration::ZERO
        } else if picking {
            let until = (next_walk - h.now()).to_std().unwrap_or(Duration::ZERO);
            CHECK.min(until)
        } else {
            CHECK
        };
        let mut end = false;
        let ev = h.event(wait);
        // a whole CHECK with no event is a look whatever the wall clock
        // says: a run timed it on a steady clock, which time sync does not slow
        let timed_out = ev.is_none() && wait >= CHECK;
        if let Some(ev) = ev {
            end = take_event(h, &going, ev);
            // after any hold the events queued behind it are taken before
            // the look judges the permit gate against them, so a permit is
            // judged on the stream as far as it has come, as far as CHECK lets
            if slots >= 2 {
                let from = h.now();
                // a clock set back is no bound either
                while (TimeDelta::zero()..check_span()).contains(&(h.now() - from)) {
                    let Some(ev) = h.event(Duration::ZERO) else {
                        break;
                    };
                    take_event(h, &going, ev);
                }
            }
        }

        let now = h.now();
        // a run's tick waits on a line or the timeout, never on an end: a clock
        // set back looks at once and starts over
        let looked = !(end && slots == 1)
            && (timed_out || now < last_look || now - last_look >= check_span());
        if looked {
            last_look = now;
            shared.heartbeat(h, w, now);
            // a run whose stream has ended is judged by its finish alone: a
            // stop, a cancel or the deadline now would fail what completed
            let live: Vec<RunKey> = going
                .iter()
                .map(|g| (g.key, h.run_look(g.key)))
                .filter(|(_, l)| !l.over)
                .map(|(k, _)| k)
                .collect();
            for &k in &live {
                h.run_permit(k, w, now);
            }
            let asking = live.iter().any(|&k| h.run_look(k).asking);
            let tag = (going.len() == 1).then(|| format!("#{}", going[0].seq));
            shared.poll(h, w, now, asking, tag.as_deref());
            ask_landed(h, w, now, true, tag.as_deref());
            if h.stop_waiting() {
                for &k in &live {
                    h.run_by_stop(k);
                }
            }
            for &k in &live {
                h.run_check(k, now);
            }
        }

        // one finish a turn, the first run in start order that is over
        let first = going.iter().position(|g| h.run_look(g.key).over);
        let finished = first.is_some();
        if let Some(i) = first {
            let g = going.remove(i);
            h.run_finish(g.key, w);
            next_walk = h.now();
        }
        if going.is_empty() {
            return;
        }

        let slots = h.parallel() as usize;
        let mut unseen = false;
        if slots >= 2 && (looked || finished) {
            let now = h.now();
            let b = between_runs(h, w, d, now, &seen);
            if b.woke {
                next_walk = now;
            }
            if let Some(s) = b.soon {
                next_walk = next_walk.min(s);
            }
            unseen = b.unseen;
        }

        let free = slots.saturating_sub(going.len());
        if d.aside.asked && (free == 0 || h.stop_waiting() || h.restart_waiting()) {
            no_walk(h, w, &mut d.aside, &going, free == 0);
        }
        // A job queued beside a run (the phone's reply, the chatq command,
        // the console) writes no wake, and a walk that found nothing has set
        // next_walk 15 minutes off: with a slot free, a job the last walk
        // did not see is walked for at this look. A job it saw and could not
        // start (its chat has a run, its lane is stopped, due later) is in
        // `seen` and does not walk again; only a change in what is queued
        // does. The walk's gates still decide whether the job starts.
        if free > 0 && unseen {
            next_walk = h.now();
        }
        if finished || free == 0 || h.stop_waiting() || h.restart_waiting() || h.now() < next_walk {
            continue;
        }
        let all = h.jobs();
        let queued: Vec<Value> = all
            .iter()
            .filter(|j| state_in(j, &["queued"]))
            .cloned()
            .collect();
        let now = h.now();
        seen = queued.iter().map(walk_key).collect();
        if queued.is_empty() {
            next_walk = timers::default_next_at(now);
            continue;
        }
        // a fill is a pass of its own, so the lane's one step a pass holds for it
        h.count_pass();
        match pick_one(h, w, &all, &queued, &mut d.aside, &going, now) {
            Walked::Took => next_walk = now,
            Walked::Started(g) => {
                going.push(g);
                next_walk = now;
            }
            Walked::Nothing(walk) => next_walk = walk.next_walk,
        }
    }
}

/// Why each queued job waits, for a `-Now` while no walk can pick: its chat's
/// run, else its own time, else the slots, else the stop or restart that
/// waits.
fn no_walk(h: &mut dyn Host, w: &WatchState, aside: &mut Aside, going: &[Going], full: bool) {
    aside.asked = false;
    let (now, fl) = (h.now(), h.flavour());
    for j in h.jobs().iter().filter(|j| state_in(j, &["queued"])) {
        let why = if let Some(seq) = same_chat(going, j) {
            WhyHeld::SameChat(seq)
        } else if let Some((_, why)) = timed(w, j, None, None, now, fl) {
            why
        } else if full {
            WhyHeld::NoSlot
        } else {
            WhyHeld::Leaving
        };
        aside.say(h, j, why);
    }
}

/// The `seq` of the run going in `job`'s chat, if one is.
fn same_chat(going: &[Going], job: &Value) -> Option<String> {
    let chat = chat_of(job)?;
    let run = going.iter().find(|g| g.chat.as_ref() == Some(&chat))?;
    Some(run.seq.clone())
}

/// [gates::due_time] of `job` with what W holds of its lane, and why.
fn timed(
    w: &WatchState,
    job: &Value,
    reserve: Option<&reserve::Hold>,
    spare: Option<&Spare>,
    now: Instant,
    fl: Flavour,
) -> Option<(Instant, WhyHeld)> {
    let ln = lane(job);
    let until = w
        .blocked
        .iter()
        .find(|(k, _)| ieq(k, &ln))
        .map(|(_, b)| b.until);
    let check = w
        .outage
        .iter()
        .find(|(k, _)| ieq(k, &ln))
        .map(|(_, o)| o.next_check);
    // the reserve's and the job's own spare-quota wait count alike:
    // the later of them, and neither for a job sent now
    let held = reserve
        .map(|r| r.until)
        .into_iter()
        .chain(spare.map(|s| s.until))
        .max();
    let due = gates::due_time(until, check, held, job, now, fl, Zone::Local)?;
    let why = WhyHeld::of_due(due, until, check, reserve, spare, job, now, fl, Zone::Local);
    Some((due, why))
}

/// What one walk judges every job by.
struct Look<'a> {
    all: &'a [Value],
    going: &'a [Going],
    /// the lanes a run going found stopped
    stopped: Vec<&'a str>,
    /// the usage reserve's hold on each lane, read once a pass
    reserve: Vec<(String, reserve::Hold)>,
    /// and each job for spare quota's own wait (-WhenSpare)
    spare: Vec<(String, Spare)>,
    now: Instant,
}

/// Why this walk passes `j` over, None to take it: the only way past a job,
/// so none is passed over with no reason. What the job's time adds to the
/// wait goes into `walk`.
fn passed_over(
    h: &mut dyn Host,
    w: &mut WatchState,
    look: &Look,
    aside: &mut Aside,
    walk: &mut Walk,
    j: &Value,
) -> Option<WhyHeld> {
    let now = look.now;
    if !found_by_id(look.all, j) {
        lost(h, &mut aside.lost_said, j);
        return Some(WhyHeld::Lost);
    }
    if let Some(until) = aside.held(j, now) {
        walk.next_walk = walk.next_walk.min(until);
        return Some(WhyHeld::Unwritten);
    }
    if let Some(seq) = same_chat(look.going, j) {
        return Some(WhyHeld::SameChat(seq));
    }
    let ln = lane(j);
    if look.stopped.iter().any(|s| ieq(s, &ln)) {
        return Some(WhyHeld::LaneStopped);
    }
    if gates::rescan_due(w.scanned_at.date(&ln), now, false) {
        // a good scan stamps the lane itself ([gates::scan_block])
        if h.block_scan(j, w).is_err() {
            // a read that threw counts as tried (SPEC 3.6 "Failure"), so
            // the next pass does not read again
            let at = h.now();
            w.scanned_at.set(&ln, stamp_utc(at).into());
        }
    }
    let fl = h.flavour();
    let mine = spare::of_job(&look.spare, &text_of(j, "id"));
    let held = reserve::of_lane(&look.reserve, &ln);
    let (due, why) = timed(w, j, held, mine, now, fl)?;
    walk.next_walk = walk.next_walk.min(due);
    // only a time to look again for a figure or a window that is not there:
    // it wakes the loop, and holds the machine awake for nothing
    let soft = mine.is_some_and(|s| s.soft() && s.until == due);
    if !soft {
        walk.due_at = Some(walk.due_at.map_or(due, |d| d.min(due)));
        walk.at_held |= gates::due_is_at(j, due, fl, Zone::Local);
    }
    Some(why)
}

/// A queued job as a walk read it: its id and what a walk judges it by, so a
/// job that ran and came back queued under the same id (its `startedAt` and
/// `attempts` moved) or whose time was edited is not the one the walk saw.
fn walk_key(job: &Value) -> String {
    let mut key = text_of(job, "id");
    for k in [
        "startedAt",
        "attempts",
        "notBefore",
        "deferUntil",
        "retryAt",
    ] {
        key.push('\n');
        key.push_str(&text_of(job, k));
    }
    key
}

/// What the between-runs duties found.
struct Between {
    /// the `wake` file changed: a `-Now` or a poke
    woke: bool,
    /// the soon alert's time, which joins the next walk's
    soon: Option<Instant>,
    /// a queued job the last walk did not see, or saw otherwise
    unseen: bool,
}

/// The pass-top duties the idle pass does not get to while runs overlap
/// at each look and after each finish at N >= 2: a `-Now`, Hand over now or a
/// poke would otherwise wait for every run to end.
fn between_runs(
    h: &mut dyn Host,
    w: &mut WatchState,
    d: &mut Duties,
    now: Instant,
    seen: &HashSet<String>,
) -> Between {
    let woke = wake(h, w, d, now);
    d.held(h, w);
    d.reping(h, w);
    let queued: Vec<Value> = h
        .jobs()
        .into_iter()
        .filter(|j| state_in(j, &["queued"]))
        .collect();
    let soon = soon(h, w, &queued, now);
    d.auto_stray(h, now);
    // the queue is read here already, so the sign costs one id compare a job
    let unseen = queued.iter().any(|j| !seen.contains(&walk_key(j)));
    Between { woke, soon, unseen }
}

/// What [pick_one] came to.
enum Walked {
    /// a job was taken and dealt with (a run that ended inside its start,
    /// held, refused or failed), W saved and the board written: the loop
    /// goes round at once
    Took,
    /// a run started: the host holds it, and the loop drives it
    Started(Going),
    /// no job is due: what the walk saw
    Nothing(Walk),
}

/// What a walk that picked nothing saw.
struct Walk {
    /// the earliest due time seen, or the idle pass's own period
    next_walk: Instant,
    /// `$dueAt`: what the wait is for, apart from the cap; the keep-awake is
    /// decided on it, and on `at_held`, a job waiting for its own -At
    due_at: Option<Instant>,
    at_held: bool,
}

/// The pick of one pass, lifted out of
/// [run]: the walk over the queued jobs in [get_jobs]'s order, the lane's
/// gate on the first that is due, and what each verdict comes to. A job the
/// lane lets through is started, [Host::start_run]. `going` are the runs
/// there are already (none in the idle pass): a job of a chat one of them
/// has, or of a lane one of them found stopped, is passed over and left
/// queued, with no `deferUntil`. Nothing else keeps a job from going beside
/// them: the chat is the only rule, so no per-folder hold.
fn pick_one(
    h: &mut dyn Host,
    w: &mut WatchState,
    all: &[Value],
    queued: &[Value],
    aside: &mut Aside,
    going: &[Going],
    now: Instant,
) -> Walked {
    aside.asked = false;
    aside.forget(all);
    let look = Look {
        all,
        going,
        stopped: going
            .iter()
            .filter(|g| h.run_look(g.key).lane_stopped)
            .map(|g| g.lane.as_str())
            .collect(),
        reserve: h.reserve(queued, now),
        spare: h.spare(queued, now),
        now,
    };
    let mut walk = Walk {
        next_walk: timers::default_next_at(now),
        due_at: None,
        at_held: false,
    };
    let mut pick = None;
    for j in queued {
        match passed_over(h, w, &look, aside, &mut walk, j) {
            Some(why) => aside.say(h, j, why),
            None => {
                pick = Some(j);
                break;
            }
        }
    }
    let Some(j) = pick else {
        return Walked::Nothing(walk);
    };
    // the idle pass holds the machine awake for the pick; beside runs it
    // already is, and the look never calls it
    if going.is_empty() {
        h.awake(true);
    }
    let (id, seq) = (text_of(j, "id"), text_of(j, "seq"));
    // the lane's gate, native
    let v = h.confirm(w, j);
    match v.gate {
        Gate::Allowed { was } => {
            // the run's own end saves W and writes the board
            let pick = Pick {
                id: &id,
                seq: &seq,
                was: was.as_ref(),
                alerts: &v.alerts,
            };
            let walked = start_run(h, w, j, &pick);
            if matches!(walked, Walked::Took) {
                aside.unwritten(h, j);
            }
            return walked;
        }
        // the flags the gate set for the alerts are already in W, so a send
        // that does not run leaves them set, as a failed send does in
        // PowerShell
        Gate::Held => {
            if !v.alerts.is_empty() {
                send_about(h, &id, &seq, &sendable(&v.alerts));
            }
        }
        Gate::Refused(reason) => {
            refuse(h, j, &seq, &reason, &v.alerts);
            aside.unwritten(h, j);
        }
        Gate::Failed(why) => {
            pick_failed(h, w, &id, &seq, &why, &v.alerts);
            aside.unwritten(h, j);
        }
    }
    // round again at once, with no wait
    h.save_state(w);
    h.board();
    Walked::Took
}

/// [Host::start_run] of a job the lane let through, and what it came to for
/// the loop: the run's record, or Took where it ended inside its start.
fn start_run(h: &mut dyn Host, w: &mut WatchState, job: &Value, pick: &Pick) -> Walked {
    match h.start_run(w, pick) {
        Some(key) => Walked::Started(Going {
            key,
            seq: pick.seq.to_string(),
            lane: lane(job),
            chat: chat_of(job),
        }),
        None => Walked::Took,
    }
}

/// A queued job its own id does not find ([found_by_id]), passed over
/// without a step, as the PS loop passes it over: watcher.log names its
/// file(s) the first time its id is met. Nothing is written to them: with
/// the id shared, a write by id could land in its twin's file.
fn lost(h: &mut dyn Host, said: &mut HashSet<String>, j: &Value) {
    let id = text_of(j, "id");
    if !said.insert(id.clone()) {
        return;
    }
    let files = h.job_files(&id).join(", ");
    h.wlog(&format!(
        "{files}: the id '{id}' does not find one job - left queued, not run, until that is put right"
    ));
}

/// `chatqrun -Now`: forget every wait and ask again, as the loop does on a
/// fresh `now` in data/wake. True where the file is not the one seen last,
/// a poke or a `-Now`: the look walks again for it.
fn wake(h: &mut dyn Host, w: &mut WatchState, d: &mut Duties, now: Instant) -> bool {
    let Some(m) = h.wake_mtime() else {
        return false;
    };
    if Some(m) == d.wake_seen {
        return false;
    }
    d.wake_seen = Some(m);
    // a wake dated in the future counts as fresh, as in PS
    let fresh = now - DateTime::<Utc>::from(m) < NOW_FRESH;
    if !(ieq(&h.wake_word(), "now") && fresh) {
        return true;
    }
    h.wake_seen();
    w.clear_for_wake();
    d.aside.release(now);
    // every job still held says why again
    d.aside.told.clear();
    d.aside.asked = true;
    let jobs = h.jobs();
    for j in jobs.iter().filter(|j| state_in(j, &["queued"])) {
        w.scanned_at.set(&lane(j), stamp_utc(now).into());
        // a job its own id does not find is left as it is, as in the loop
        // below: a write by id could land in its twin's file
        if !json::truthy(json::get(Some(j), "deferUntil")) || !found_by_id(&jobs, j) {
            continue;
        }
        let id = text_of(j, "id");
        if let Err(e) = h.clear_defer(&id) {
            h.dlog(&format!("{id}.json: deferUntil not cleared ({e})"));
        }
    }
    h.wlog("woken: -Now");
    true
}

/// `{Until, Type, Source, At}` of the block a lane had, as
/// Send-ChatqUsageReset reads `was`: `At` is left
/// out when it is None.
pub(super) fn was_json(b: &Blocked) -> Value {
    let mut was = json!({"Until": stamp_utc(b.until), "Type": b.kind, "Source": b.source});
    if let Some(at) = b.at {
        was["At"] = stamp_utc(at).into();
    }
    was
}

/// The lane's alerts as [Host::send_alerts] takes them: none is loud.
pub(super) fn sendable(alerts: &[Alert]) -> Vec<PreAlert> {
    alerts.iter().cloned().map(PreAlert::from).collect()
}

/// [Host::send_alerts] of the alerts about job `id`, as the job's file holds
/// it now (the `alert` step's `jobId` lookup), under its `#<seq>`.
pub(super) fn send_about(h: &mut dyn Host, id: &str, seq: &str, alerts: &[PreAlert]) -> bool {
    let job = h.job(id);
    h.send_alerts(alerts, job.as_ref(), &format!("#{seq}"))
}

/// A job the probe refused (a model or a value no CLI takes): the lane's
/// alerts, then the job failed ([complete]), and its `failed` alert sent only
/// when it was saved, about the job as the write left it.
fn refuse(h: &mut dyn Host, job: &Value, seq: &str, reason: &str, alerts: &[Alert]) {
    let id = text_of(job, "id");
    // the job as read before the write, which the lane's alerts are about
    if !alerts.is_empty() {
        send_about(h, &id, seq, &sendable(alerts));
    }
    let done = json!({"state": "failed", "why": "refused",
        "result": {"kind": "failed", "reason": reason}});
    if complete(h, &id, seq, &done).is_some() {
        let failed = PreAlert {
            event: "failed",
            text: format!("{} {DOT} {reason}", text_of(job, "title")),
            priority: 2,
            loud: false,
        };
        send_about(h, &id, seq, &[failed]);
    }
}

/// A job's end, as [Complete-ChatqJob](src/watcher.ps1) `-Existing` makes it:
/// `done` is `{state, why, result}` ([jobs::fail_complete] for a failure),
/// written only while the job is `queued` or `running`, and a repeating job's
/// next copy made ([Host::repeat]). The job as written, None when nothing
/// was.
pub fn complete(h: &mut dyn Host, id: &str, seq: &str, done: &Value) -> Option<Value> {
    let text = |k: &str| done[k].as_str().unwrap_or_default().to_string();
    let (state, why) = (text("state"), text("why"));
    match h.finish(id, &state, &why, done["result"].clone()) {
        Ok(Written::Saved(job)) => {
            h.repeat(&job, &why);
            Some(job)
        }
        Ok(Written::Left) => None,
        Err(e) => {
            let said = if state == "failed" { "failed" } else { "ended" };
            h.dlog(&format!("#{seq} could not be {said}: {e}"));
            None
        }
    }
}

/// SPEC 2.4: a pass that did not end well. PS's own catch did not run, so
/// its nearest: the line, the job failed while still open, and only then its
/// `failed` alert, behind the lane's own (`alerts`, which the pass would have
/// sent). `why` is the whole reason, the probe's own text for a probe that
/// threw.
pub(super) fn pick_failed(
    h: &mut dyn Host,
    w: &mut WatchState,
    id: &str,
    seq: &str,
    why: &str,
    alerts: &[Alert],
) {
    h.wlog(&format!("#{seq} error: {why}"));
    w.current = None;
    let job = complete(h, id, seq, &jobs::fail_complete(why));
    let Some(job) = job else {
        // no alert of its own, but the lane's were due on the pass
        if !alerts.is_empty() {
            send_about(h, id, seq, &sendable(alerts));
        }
        return;
    };
    let mut all = sendable(alerts);
    all.push(PreAlert {
        event: "failed",
        text: format!("{} {DOT} chatq error: {why}", text_of(&job, "title")),
        priority: 2,
        loud: false,
    });
    send_about(h, id, seq, &all);
}

/// [Send-ChatqUsageSoon](src/phone-extras.ps1)'s pre-gate (SPEC 3.6): the
/// soonest time an alert is still to come, which the loop waits for, a due
/// key data/usage-alerts.json already has recorded, and [Host::soon_send]
/// for any other.
fn soon(h: &mut dyn Host, w: &mut WatchState, queued: &[Value], now: Instant) -> Option<Instant> {
    let fl = h.flavour();
    // owned, so that W can be given to the send while the lanes are held
    let lanes: Vec<(String, Instant, String, Option<Instant>)> = w
        .blocked
        .iter()
        .map(|(k, b)| (k.clone(), b.until, json::to_ps_string(Some(&b.kind)), b.at))
        .collect();
    let blocked: Vec<BlockedLane> = lanes
        .iter()
        .map(|(lane, until, kind, at)| BlockedLane {
            lane,
            until: *until,
            kind,
            at: *at,
        })
        .collect();
    let gate = h.usage_soon(&blocked, queued, &w.usage_sent(), w.soon_tried_at(), now);
    let mut next = gate.next;
    if gate.due.is_empty() {
        return next;
    }
    let file = h.usage_alerts();
    let mut left = Vec::new();
    for key in &gate.due {
        if gates::soon_already_sent(file.as_ref(), key, fl) {
            w.add_usage_sent(key);
        } else {
            left.push(key);
        }
    }
    for key in left {
        let due = blocked
            .iter()
            .find(|b| gates::soon_key(b.lane, b.until) == *key);
        let Some(lane) = due else { continue };
        if h.soon_send(w, lane, queued).is_err() {
            // a claim that threw waits as Send-ChatqUsageSoon's own failed
            // try does, for the rest of the pass too (its one catch is round
            // the whole lane loop): the gate holds the lane for the retry
            // wait, and the loop wakes for the end of it
            let at = w.soon_tried_at().unwrap_or_else(|| h.now());
            let retry = at + TimeDelta::minutes(gates::HELD_RETRY_MINUTES);
            next = Some(next.map_or(retry, |n| n.min(retry)));
            break;
        }
    }
    next
}

// the host's three native duties (docs/m7-spec.md 3.3, 4.2, 5.4)
#[cfg(test)]
#[path = "duties_tests.rs"]
mod duties_tests;

// beside the loop, not in tests/: Host is the bin's own
#[cfg(test)]
#[path = "timers_replay.rs"]
mod timers_replay;
