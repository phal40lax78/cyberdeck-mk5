//! One job's run, from the loop to its end: the pick, the start, the process
//! and the completion.
//!
//! A run is a [Cell]: [start] gives it, with
//! the pre-run done and the process spawned, [Cell::line] and [Cell::tick]
//! move it on, [Cell::finish] ends it. [run_job] is those four in order over a
//! [RunIo] (the host for its steps, the pre-run's [PreIo], the post-run's
//! [PostIo]) and a spawn closure; the single-run tests call it. The loop holds
//! the cells ([Host::start_run]) for every job the lane lets through. The
//! order of its steps and each failure row are tested with a Host stub,
//! scripted Ios and a scripted [RunProc]; the panic, `by_stop` and the cancel
//! file with `fake-cli` under the real process; the tick against the `inrun`
//! rows of native/vectors/timers.json.

use super::looping::{Host, pick_failed, send_about, sendable, text_of};
use super::orphan;
use super::permittick::PermitAsk;
use super::probe::parent_env;
use super::reply::PollArgs;
use super::runio::world::Kept;
#[cfg(test)]
use crate::cli::run::{CHECK, Ev};
use crate::cli::run::{
    ERR_WAIT, EXIT_WAIT, Events, Line, Reader, RunKey, spool_stderr, write_stdin,
};
use crate::sys::{self, Piped, PipedChild};
use chatq_core::jobs::state_in;
use chatq_core::journal::{self, Ended, Env, Files, Out};
use chatq_core::json::to_ps_string;
use chatq_core::lane::Alert;
use chatq_core::permitgate;
use chatq_core::permittick::TickRun;
use chatq_core::probe::{Proc, Stopped};
use chatq_core::run::{Launch, Open, PermitPlan, Plan, Seen};
use chatq_core::runenv::{Cli, System, block, child_env};
use chatq_core::runlive;
use chatq_core::runpost;
use chatq_core::runpost::PostIo;
use chatq_core::runpre::{self, Pre, PreAlert, PreIo};
use chatq_core::state::{Blocked, WatchState};
use chatq_core::stream::St;
use chatq_core::time::{Flavour, Instant, stamp_utc};
use chatq_core::timers::{self, RUN_ASKING_POLL_SECONDS};
use chatq_core::utf8::read_text;
use chrono::TimeDelta;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::Duration;

/// `$script:ChatqDot`
const DOT: char = '\u{00B7}';

/// The in-run poll's batch: `-MaxMessages 2`
pub const POLL_MAX: u32 = 2;
/// The in-run poll's fetch: `-TimeoutSec 5`
pub const POLL_TIMEOUT: Duration = Duration::from_secs(5);
/// `$beat.Every` before the first poll has asked
const BEAT_EVERY: u32 = 30;

// ---------------------------------------------------------------- the process

/// What [RunProc::wait] found of the process's end.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Waited {
    /// the exit code, -1 where the process was still there after
    /// [EXIT_WAIT]
    pub exit_code: i32,
    /// stderr ended within [ERR_WAIT] of the exit, and was read back
    pub stderr_done: bool,
    /// stderr as the spool holds it ("" where it did not end)
    pub std_err: String,
    /// the reader did not end within [ERR_WAIT]: it was left, cut
    pub reader_left: bool,
    /// where the run's `.jsonl` stood when the reader opened it
    pub jsonl_from: u64,
    /// the first failure to open or write the `.jsonl`
    pub log_error: Option<String>,
}

/// The CLI as [run_job] drives it: the real one over `spawn_piped_line` and
/// its threads ([LiveProc]), a scripted one in the tests.
/// A bare `wait` would give `(i32, bool, u64)`; stderr's text and the reader's
/// state have to come back as well, so it gives a [Waited], and `took` is
/// how a taken line frees its room.
pub trait RunProc {
    fn pid(&self) -> u32;
    /// what this run's events on the loop's channel are tagged with: its
    /// lines, each with where the `.jsonl` stands past it, and then its `End`
    fn key(&self) -> RunKey;
    /// the main thread has taken `line`
    fn took(&self, line: &Line);
    /// stops the writes and the sends of the reader: before the kill
    fn cut(&self);
    /// ends the process and its tree ([sys::kill_tree]). Some where the
    /// cancel of a hub or sidebar run failed, in words for the log: no
    /// argument, prompt or token is in them.
    fn kill(&self) -> Option<String>;
    /// the exit wait, the stderr wait and the reader's join
    fn wait(&mut self) -> Waited;
    /// what [RunGuard] kills the tree with
    fn tree_killer(&self) -> fn(u32) {
        sys::kill_tree
    }
}

/// Kills the CLI's tree on drop unless disarmed: a panic inside [run_job]
/// unwinds through it before `watch::run`'s `catch_unwind` hands over (spec
/// 3.8). A chatqd killed or aborted runs no Drop: [sys::Tie] ends the CLI with
/// it, and [orphan] has the next one end what is left.
pub struct RunGuard {
    pid: u32,
    kill: fn(u32),
    armed: bool,
}

impl RunGuard {
    pub fn arm(pid: u32, kill: fn(u32)) -> RunGuard {
        RunGuard {
            pid,
            kill,
            armed: true,
        }
    }

    pub fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        if self.armed {
            (self.kill)(self.pid);
        }
    }
}

/// What [run_job] starts a run with: the launch, the channel its reader
/// sends on, and the two files beside it, both in `data/native`.
pub struct SpawnAt<'a> {
    pub launch: &'a Launch,
    pub events: &'a Events,
    /// `run-<id>.stdin`: the prompt, written before the spawn; the process
    /// is fed from it and it is deleted at the end of the copy
    pub stdin: &'a Path,
    /// `run-<id>.err`: where stderr is spooled; the journal deletes it
    pub spool: &'a Path,
    pub fl: Flavour,
}

/// A spawn, as [run_job] takes it.
pub type Spawn<'a> = dyn FnMut(&SpawnAt) -> io::Result<Box<dyn RunProc>> + 'a;

/// A real CLI process: [sys::spawn_piped_line] and its threads.
pub struct LiveProc {
    child: PipedChild,
    reader: Reader,
    err_end: Receiver<()>,
    spool: PathBuf,
    stdin: PathBuf,
    fl: Flavour,
    /// a hub or sidebar run: its exe and args with `--cancel`, run after the
    /// kill
    hub_cancel: Option<(String, Vec<String>)>,
    /// what names this CLI to the next chatqd ([orphan::note])
    note: Option<PathBuf>,
    /// what ends this CLI with a killed chatqd ([tied])
    tie: Option<sys::Tie>,
}

/// How long [LiveProc::kill] waits for the run's `--cancel` (the hub call's
/// own limit is 10 s)
pub(super) const HUB_CANCEL_WAIT: Duration = Duration::from_secs(15);

/// Runs a run's `--cancel` and waits up to `wait`; Some says what failed. It
/// starts in the exe's own folder: the run's may be gone by now, and an empty
/// folder fails the start on Windows.
pub(super) fn send_cancel(exe: &str, args: &[String], wait: Duration) -> Option<String> {
    let dir = Path::new(exe)
        .parent()
        .and_then(Path::to_str)
        .filter(|d| !d.is_empty())
        .unwrap_or(".");
    let Ok(mut c) = sys::spawn_waited(exe, args, dir) else {
        return Some("did not start".into());
    };
    match c.wait(wait) {
        Some(0) => None,
        Some(code) => Some(format!("ended {code}")),
        None => Some(format!("has not ended after {} s", wait.as_secs())),
    }
}

/// `hub-run ... --cancel` for a launch that is a hub run, or `sidebar-run ...
/// --cancel` for a Codex sidebar run, which takes its prompt's queue item
/// back ([launch](chatq_core::runlaunch) builds both lines), else None.
fn hub_cancel_of(l: &Launch) -> Option<(String, Vec<String>)> {
    if !matches!(
        l.args.first().map(String::as_str),
        Some("hub-run" | "sidebar-run")
    ) {
        return None;
    }
    let mut args = l.args.clone();
    args.push("--cancel".into());
    Some((l.exe.clone(), args))
}

/// Whether the run's CLI ends with a killed chatqd. Not a hub or sidebar
/// run's: its turn is in another program, which only the cancel ends, and
/// [orphan::end_left] sends that where it finds the run's own process.
/// Deferred: DEFERRED.md "What a dead chatqd leaves of a run"
fn tied(l: &Launch) -> bool {
    hub_cancel_of(l).is_none()
}

/// A run's command line is given whole on Windows; Unix spawns from the
/// plan's exe and args. The tie is None too where it cannot be made: [orphan]
/// is left.
#[cfg(windows)]
fn spawn_child(l: &Launch, env: &[String], _fl: Flavour) -> io::Result<(Piped, Option<sys::Tie>)> {
    let tie = tied(l).then(sys::Tie::new).and_then(Result::ok);
    let p = sys::spawn_piped_line(&l.cmd_line, &l.cwd, Some(env), tie.as_ref())?;
    Ok((p, tie))
}

/// Deferred: DEFERRED.md "A run's environment off Windows"
#[cfg(unix)]
fn spawn_child(l: &Launch, env: &[String], fl: Flavour) -> io::Result<(Piped, Option<sys::Tie>)> {
    let p = sys::spawn_piped(&l.exe, &l.args, &l.cwd, Some(env), fl)?;
    let tie = tied(l).then(|| sys::Tie::new(p.child.pid()));
    Ok((p, tie.and_then(Result::ok)))
}

/// The real [Spawn]: `claude` or `codex` started as `launch.cmd_line` says,
/// in `launch.cwd`, with `launch.set_env` over chatqd's environment.
pub fn spawn_live(at: &SpawnAt) -> io::Result<Box<dyn RunProc>> {
    let (l, fl) = (at.launch, at.fl);
    let sys = System::HERE;
    let env = block(&child_env(&parent_env(), &l.set_env, fl, sys), fl, sys);
    let (piped, tie) = spawn_child(l, &env, fl)?;
    let Piped {
        child,
        stdin,
        stdout,
        stderr,
    } = piped;
    let hub_cancel = hub_cancel_of(l);
    let cancel = hub_cancel.as_ref().map(|(_, args)| args.as_slice());
    let note = orphan::note(at.stdin, child.pid(), cancel);
    write_stdin(stdin, Vec::new(), Some(at.stdin));
    let err_end = spool_stderr(stderr, at.spool);
    let reader = Reader::start_on(at.events, stdout, fl, Some(&l.log));
    Ok(Box::new(LiveProc {
        child,
        reader,
        err_end,
        spool: at.spool.to_path_buf(),
        stdin: at.stdin.to_path_buf(),
        fl,
        hub_cancel,
        note,
        tie,
    }))
}

impl RunProc for LiveProc {
    fn pid(&self) -> u32 {
        self.child.pid()
    }

    fn key(&self) -> RunKey {
        self.reader.key()
    }

    fn took(&self, line: &Line) {
        self.reader.took(line);
    }

    fn cut(&self) {
        self.reader.cut();
    }

    fn kill(&self) -> Option<String> {
        sys::kill_tree(self.child.pid());
        // a hub or sidebar run died with no code run: its cancel is sent from
        // a process of its own
        let (exe, args) = self.hub_cancel.as_ref()?;
        send_cancel(exe, args, HUB_CANCEL_WAIT)
    }

    fn wait(&mut self) -> Waited {
        let exit_code = self.child.wait(EXIT_WAIT).unwrap_or(-1);
        // the run is over: what its CLI left at work is the chat's
        if let Some(tie) = self.tie.take() {
            let _ = tie.let_go();
        }
        let stderr_done = self.err_end.recv_timeout(ERR_WAIT).is_ok();
        let std_err = if stderr_done {
            fs::read(&self.spool)
                .map(|b| read_text(&b, self.fl).0)
                .unwrap_or_default()
        } else {
            String::new()
        };
        let reader_left = !self.reader.join(ERR_WAIT);
        let _ = fs::remove_file(&self.stdin);
        if let Some(note) = &self.note {
            let _ = fs::remove_file(note);
        }
        Waited {
            exit_code,
            stderr_done,
            std_err,
            reader_left,
            jsonl_from: self.reader.from(),
            log_error: self.reader.log_error(),
        }
    }
}

// ------------------------------------------------------------------ the Io

/// What a run's end left, which the post-run reads as PowerShell's `$Ran`
/// (the stream state, the process's answer) and, for the journal, the rest of
/// the spec's `ran` besides W and the flags: [RunIo::ended] hands it to the
/// Io, [RunIo::world] gives it back as the journal's `world`.
#[derive(Clone, Debug)]
pub struct RunEnd {
    pub st: St,
    /// None where nothing ran (a refusal)
    pub proc: Option<Proc>,
    /// where stderr was spooled; the journal deletes it
    pub spool: Option<PathBuf>,
    pub run_at: Option<Instant>,
    pub jsonl_from: u64,
    pub jsonl_to: u64,
    pub seen: BTreeMap<String, Seen>,
    pub open: BTreeMap<String, Open>,
}

impl RunEnd {
    fn nothing(plan: &Plan) -> RunEnd {
        RunEnd {
            st: St::new(),
            proc: None,
            spool: None,
            run_at: plan.launch.run_at,
            jsonl_from: 0,
            jsonl_to: 0,
            seen: BTreeMap::new(),
            open: BTreeMap::new(),
        }
    }
}

fn instant(v: &Value) -> Option<Instant> {
    chrono::DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|d| d.with_timezone(&chrono::Utc))
}

impl RunEnd {
    /// What [RunIo::world] wrote, read back for a post-run that resumes
    /// after chatqd died: None where the journal's
    /// `world` is not one. An [Open]'s file time is not kept, and the gate
    /// of a resumed run asks nothing of it.
    pub fn from_world(world: &Map<String, Value>) -> Option<RunEnd> {
        let st = St::from_json(world.get("st")?)?;
        let (proc, spool) = match world.get("proc")? {
            Value::Null => (None, None),
            p => {
                let stopped = match p.get("stopped")?.as_str() {
                    None => None,
                    Some("timeout") => Some(Stopped::Timeout),
                    Some("cancelled") => Some(Stopped::Cancelled),
                    Some(_) => return None,
                };
                let proc = Proc {
                    exit_code: i32::try_from(p.get("exitCode")?.as_i64()?).ok()?,
                    std_err: p.get("stdErr")?.as_str()?.to_string(),
                    stopped,
                    pid: u32::try_from(p.get("pid")?.as_u64()?).ok()?,
                };
                let spool = p
                    .get("stderrPath")
                    .and_then(Value::as_str)
                    .map(PathBuf::from);
                (Some(proc), spool)
            }
        };
        let run_at = match world.get("runAt")? {
            Value::Null => None,
            t => Some(instant(t)?),
        };
        let seen = world
            .get("seen")?
            .as_object()?
            .iter()
            .map(|(k, s)| {
                let seen = Seen {
                    first: instant(s.get("first")?)?,
                    done: s.get("done")?.as_bool()?,
                };
                Some((k.clone(), seen))
            })
            .collect::<Option<_>>()?;
        let open = world
            .get("open")?
            .as_object()?
            .iter()
            .map(|(k, o)| {
                let open = Open {
                    until: instant(o.get("until")?)?,
                    tool: o.get("tool")?.as_str()?.to_string(),
                    mtime: None,
                };
                Some((k.clone(), open))
            })
            .collect::<Option<_>>()?;
        Some(RunEnd {
            st,
            proc,
            spool,
            run_at,
            jsonl_from: world.get("jsonlFrom")?.as_u64()?,
            jsonl_to: world.get("jsonlTo")?.as_u64()?,
            seen,
            open,
        })
    }
}

/// Everything a run touches: the host of the steps and the polls, and the two
/// Io traits of chatq-core's pre-run and post-run. One object, not three, as
/// the Ios' alerts and steps go through the host, which a second borrow of
/// the host could not.
///
/// A trait method both Ios have (`config`, `now`, `write_ended`, ...) is
/// named as `PreIo::name(io, ...)` or `PostIo::name(io, ...)`.
pub trait RunIo: PreIo + PostIo {
    fn host(&mut self) -> &mut dyn Host;
    /// The run's `#<seq>`, which the Ios' log lines and alerts name
    fn set_seq(&mut self, seq: &str);
    /// The run's end, for the post-run to read
    fn ended(&mut self, end: RunEnd);
    /// The journal's `world`: what [RunIo::ended] was given, as the journal
    /// keeps it
    fn world(&self) -> Map<String, Value>;
    /// What the Io keeps for one run's life, taken out: a [Cell] holds it
    /// between its calls, each of which may be given a new Io
    fn keep(&mut self) -> Kept;
    /// What [RunIo::keep] took, put back in the Io of the next call
    fn restore(&mut self, kept: Kept);
}

/// `plan`'s `Seen` and `Open`, as the journal's `world` holds them.
pub fn seen_json(seen: &BTreeMap<String, Seen>) -> Value {
    seen.iter()
        .map(|(k, s)| {
            (
                k.clone(),
                json!({"first": stamp_utc(s.first), "done": s.done}),
            )
        })
        .collect::<Map<_, _>>()
        .into()
}

pub fn open_json(open: &BTreeMap<String, Open>) -> Value {
    open.iter()
        .map(|(k, o)| {
            (
                k.clone(),
                json!({"until": stamp_utc(o.until), "tool": o.tool}),
            )
        })
        .collect::<Map<_, _>>()
        .into()
}

// ------------------------------------------------------------------ run_job

/// The test seams of a run, which the host gives
/// [run_job]: all off for a real run.
#[derive(Clone, Debug, Default)]
pub struct RunSeams {
    /// `runTimeout`: the run's deadline in place of the plan's
    pub timeout: Option<Duration>,
    /// `stDump`: the run's stream state is written to
    /// `data/native/st-<id>.json`
    pub st_dump: bool,
    /// `spawnFail`: the spawn returns [SPAWN_FAIL] without trying
    pub spawn_fail: bool,
    /// `dieAt`: [journal::Env::die_at]
    pub die_at: Option<String>,
}

/// What the loop knows of the job it picked: [run_job]'s arguments past the
/// Io.
pub struct Pick<'a> {
    pub id: &'a str,
    pub seq: &'a str,
    /// the block the lane had, for the usage reset
    pub was: Option<&'a Blocked>,
    /// the gate's alerts
    pub alerts: &'a [Alert],
}

/// What a cell is to the loop's look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RunLook {
    /// its stdout closed or a look stopped it: [Cell::finish] is next
    pub over: bool,
    /// a permission request of its is open: the shared poll runs at 5 s
    pub asking: bool,
    /// its lane is found stopped (it has ended, or its stream holds a limit
    /// or an overload) before its post-run has blocked it
    pub lane_stopped: bool,
}

/// What [start] came to.
pub enum Started {
    /// the run ended inside [start], its `tail` written: no go, a failed
    /// pre-run, a spawn that did not start, or a refusal (whose post-run
    /// ran at once, as [Cell::finish]'s does)
    Done,
    /// the process runs; [Cell::line] and [Cell::tick] move it on and
    /// [Cell::finish] ends it. Boxed: a [Plan] is large.
    Go(Box<Cell>),
}

/// [Pick] as the cell owns it: [Pick] borrows its words from the loop's
/// verdict, which the cell outlives.
struct Picked {
    id: String,
    seq: String,
    was: Option<Blocked>,
    alerts: Vec<Alert>,
}

impl Picked {
    fn of(a: &Pick) -> Picked {
        Picked {
            id: a.id.to_string(),
            seq: a.seq.to_string(),
            was: a.was.cloned(),
            alerts: a.alerts.to_vec(),
        }
    }

    fn as_pick(&self) -> Pick<'_> {
        Pick {
            id: &self.id,
            seq: &self.seq,
            was: self.was.as_ref(),
            alerts: &self.alerts,
        }
    }
}

/// One run that is going: what `run_job` held in its locals between
/// the looks. Its calls take the Io of the
/// moment, each possibly a new one: what an Io keeps for the run's life is
/// the cell's ([RunIo::keep]).
///
/// Dropped before [Cell::finish] (a panic unwinding) it kills the CLI's tree
/// and takes the run's settings file away, as `run_job` does.
pub struct Cell {
    picked: Picked,
    plan: Plan,
    // before `proc`: fields drop in this order, and the guard's kill has to
    // come before the drop that reaps the child
    guard: RunGuard,
    proc: Box<dyn RunProc>,
    /// the run's own settings file, which the CLI reads as it starts: it
    /// is here, not in [start], so that it outlives it
    own: Remove,
    stdin: PathBuf,
    spool: PathBuf,
    seams: RunSeams,
    fl: Flavour,
    st: St,
    started: Instant,
    tick: Tick,
    jsonl_to: u64,
    lines: usize,
    /// the look stopped it: cut and killed there, [Cell::finish] is next
    stopped: Option<Stopped>,
    /// its stdout closed
    ended: bool,
    kept: Option<Kept>,
}

/// The pick of a job the lane let through, to the spawn: the gate's alerts and
/// the usage reset, the pre-run and the spawn. `files` is what the journal is
/// written through, for a refusal's post-run.
pub fn start(
    io: &mut dyn RunIo,
    events: &Events,
    spawn: &mut Spawn,
    files: &dyn Files,
    w: &mut WatchState,
    a: &Pick,
) -> Started {
    let seams = io.host().run_seams();
    // 0: what the lane left to say, and the reset, before anything else
    if !a.alerts.is_empty() || a.was.is_some() {
        // the job as the file holds it before the alerts go, as the step
        // read it once: the reset is only for a job still queued
        let h = io.host();
        let job = h.job(a.id);
        let tag = format!("#{}", a.seq);
        h.send_alerts(&sendable(a.alerts), job.as_ref(), &tag);
        if let (Some(job), Some(was)) = (&job, a.was)
            && state_in(job, &["queued"])
        {
            h.usage_reset(job, was, &tag);
        }
    }
    // 1: the pre-run
    io.set_seq(a.seq);
    let pre = runpre::plan(io, w, a.id);
    let mut plan = match pre {
        Pre::NoGo { alerts } => {
            no_go(io.host(), a, &alerts);
            tail(io.host(), w);
            return Started::Done;
        }
        // `plan` has written `ended` where PowerShell's `finally` does
        Pre::Caught(why) => {
            pick_failed(io.host(), w, a.id, a.seq, &why, &[]);
            tail(io.host(), w);
            return Started::Done;
        }
        Pre::Go(plan) => *plan,
    };
    if let Some(t) = seams.timeout {
        plan.launch.timeout = t;
    }
    launch(io, events, spawn, files, w, a, plan, seams)
}

/// The spawn of a plan (items 2 and 3). A refusal (`launch.out`) spawns
/// nothing and goes on to the post-run. A failure that is not the post-run's
/// (a stdin file that cannot be written, a process that did not start) is
/// the catch path's.
#[allow(clippy::too_many_arguments)]
fn launch(
    io: &mut dyn RunIo,
    events: &Events,
    spawn: &mut Spawn,
    files: &dyn Files,
    w: &mut WatchState,
    a: &Pick,
    plan: Plan,
    seams: RunSeams,
) -> Started {
    // PowerShell's `finally`: the run's own settings file, however it ended
    let own = scopeguard_remove(plan.launch.own_set.as_deref());
    if plan.launch.out.is_some() {
        drop(own);
        let end = RunEnd::nothing(&plan);
        let ran = runpost::Ran {
            cancelled: plan.cancel.exists(),
            by_stop: false,
        };
        post_run(io, files, w, a, plan, end, ran, &seams);
        return Started::Done;
    }
    let p = PreIo::paths(io).clone();
    let stdin = p.native_file(&format!("run-{}.stdin", a.id));
    let spool = p.native_file(&format!("run-{}.err", a.id));
    if let Some(dir) = stdin.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Err(e) = fs::write(&stdin, &plan.launch.stdin) {
        drop(own);
        let why = format!("the stdin file cannot be written: {e}");
        failed(io, w, a, &plan, &why);
        return Started::Done;
    }
    let fl = PreIo::flavour(io);
    let spawned = if seams.spawn_fail {
        Err(io::Error::other(crate::seams::SPAWN_FAIL))
    } else {
        spawn(&SpawnAt {
            launch: &plan.launch,
            events,
            stdin: &stdin,
            spool: &spool,
            fl,
        })
    };
    let proc = match spawned {
        Ok(p) => p,
        Err(e) => {
            let _ = fs::remove_file(&stdin);
            io.host()
                .dlog(&format!("run #{}: did not start: {e}", a.seq));
            drop(own);
            failed(io, w, a, &plan, &e.to_string());
            return Started::Done;
        }
    };
    io.host().dlog(&format!(
        "run #{}: started {} pid {} (stdin {} bytes)",
        a.seq,
        plan.launch.exe,
        proc.pid(),
        plan.launch.stdin.len()
    ));
    let guard = RunGuard::arm(proc.pid(), proc.tree_killer());
    let started = io.host().now();
    Started::Go(Box::new(Cell {
        picked: Picked::of(a),
        proc,
        guard,
        own,
        stdin,
        spool,
        seams,
        fl,
        st: St::new(),
        started,
        tick: Tick::new(started),
        jsonl_to: 0,
        lines: 0,
        stopped: None,
        ended: false,
        kept: Some(io.keep()),
        plan,
    }))
}

/// The Antigravity job takes the chat id the stream named and the transcript's
/// path ([runlive::adopt_agy_chat]), and is written where it changed. The job
/// as its file holds it now, so an edit made meanwhile is kept; one removed
/// meanwhile stays gone.
fn keep_agy_chat(io: &mut dyn RunIo, id: &str, st: &St) {
    let Some(mut job) = io.host().job(id) else {
        return;
    };
    let home = PreIo::agy_home(io);
    if runlive::adopt_agy_chat(&mut job, &to_ps_string(Some(&st.session)), &home) {
        PreIo::save_job(io, &job, true);
    }
}

/// A failure after `Go` that is not the post-run's: `ended` is ours.
fn failed(io: &mut dyn RunIo, w: &mut WatchState, a: &Pick, plan: &Plan, why: &str) {
    let job = io.host().job(a.id).unwrap_or_else(|| plan.job.clone());
    PreIo::write_ended(io, &job, &plan.kept.run);
    pick_failed(io.host(), w, a.id, a.seq, why, &[]);
    tail(io.host(), w);
}

impl Cell {
    /// A line of the CLI's stdout: into the stream state, and the started
    /// alert at its init.
    pub fn line(&mut self, io: &mut dyn RunIo, line: &Line) {
        // what was queued before the kill is no part of the run: a run at N = 1 never
        // took it, since its finish came at once
        if self.stopped.is_some() {
            return;
        }
        match self.plan.provider {
            Cli::Codex => self.st.update_codex(&line.text, self.fl),
            Cli::Antigravity => self.st.update_agy(&line.text, self.fl),
            Cli::CopilotCli => self.st.update_copilot(&line.text, self.fl),
            Cli::Claude => self.st.update_claude(&line.text, self.fl),
        }
        self.jsonl_to = line.end;
        self.lines += 1;
        self.tick.line(&line.text);
        if self.st.init && !self.st.started {
            self.st.started = true;
            // a new Antigravity chat: its id is known now, and kept on the
            // job at once, so a run cut from here on is resumed, not made
            // again - before the alert, which may wait on a push or a hook
            if self.plan.provider == Cli::Antigravity {
                keep_agy_chat(io, &self.picked.id, &self.st);
            }
            let a = self.picked.as_pick();
            started_alert(io.host(), &a, &self.plan, &self.st);
        }
    }

    /// The look: `shared` is what every run's look holds in
    /// common. Some stops the run, which is cut and killed there. The
    /// loop makes the same look in its own pieces ([Cell::permit] and
    /// [Cell::check] beside the shared heartbeat and poll), so this is the
    /// one-run whole of them that [run_job]'s tests drive.
    #[cfg(test)]
    pub fn tick(
        &mut self,
        io: &mut dyn RunIo,
        w: &mut WatchState,
        shared: &mut Shared,
    ) -> Option<Stopped> {
        let a = self.picked.as_pick();
        let plan = TickPlan::of(&self.plan);
        let stopped = self
            .tick
            .run(io.host(), w, &a, &plan, &self.st, self.fl, shared);
        self.stop(stopped, io.host())
    }

    /// The look found the run stopped: the cut and then the kill happen here,
    /// as a run's tick has them, not at a finish that may wait behind other
    /// runs'. Once: a later look finds the same stop.
    fn stop(&mut self, stopped: Option<Stopped>, h: &mut dyn Host) -> Option<Stopped> {
        if stopped.is_some() && self.stopped.is_none() {
            // the cut first: no line is written or sent after the kill
            self.proc.cut();
            if let Some(why) = self.proc.kill() {
                let seq = &self.picked.seq;
                h.dlog(&format!("run #{seq}: its cancel {why}"));
            }
        }
        self.stopped = stopped.or(self.stopped);
        stopped
    }

    /// What this run's events are tagged with.
    pub fn key(&self) -> RunKey {
        self.proc.key()
    }

    /// The job's id.
    pub fn id(&self) -> &str {
        &self.picked.id
    }

    /// The main thread has taken `line` off the channel.
    pub fn took(&self, line: &Line) {
        self.proc.took(line);
    }

    /// The stream ended (its `End` came).
    pub fn end(&mut self) {
        self.ended = true;
    }

    /// The run is over but for [Cell::finish]: its stdout closed, or the
    /// look stopped it.
    fn over(&self) -> bool {
        self.ended || self.stopped.is_some()
    }

    /// What the loop judges the run by.
    pub fn look(&self) -> RunLook {
        let st = &self.st;
        RunLook {
            over: self.over(),
            asking: self.tick.asking,
            // its post-run has not yet blocked the lane, so the gate cannot
            // know
            lane_stopped: self.ended
                || st.limit.is_some()
                || st.synthetic_limit.is_some()
                || st.overloaded.is_some(),
        }
    }

    /// The look's per-run permission gate.
    pub fn permit(&mut self, io: &mut dyn RunIo, w: &mut WatchState, now: Instant) {
        let plan = TickPlan::of(&self.plan);
        let a = self.picked.as_pick();
        self.tick
            .permit(io.host(), w, &a, &plan, &self.st, self.fl, now);
    }

    /// `data/stop` is there: the run is cancelled at [Cell::check].
    pub fn by_stop(&mut self) {
        self.tick.by_stop = true;
    }

    /// The look's per-run cancel and deadline, and the quiet alert of a run
    /// that goes on. Some stops the run: it is cut and killed here, and
    /// [Cell::finish] comes in its turn.
    pub fn check(&mut self, io: &mut dyn RunIo, now: Instant) -> Option<Stopped> {
        let plan = TickPlan::of(&self.plan);
        let a = self.picked.as_pick();
        let stopped = self.tick.judge(io.host(), &a, &plan, now);
        self.stop(stopped, io.host())
    }

    /// The end of the run (items 3 to 6): the exit waits, the post-run through the journal, W's save and the
    /// board.
    pub fn finish(self: Box<Self>, io: &mut dyn RunIo, files: &dyn Files, w: &mut WatchState) {
        let Cell {
            picked,
            plan,
            mut proc,
            mut guard,
            own,
            stdin,
            spool,
            seams,
            st,
            started,
            tick,
            jsonl_to,
            lines,
            stopped,
            kept,
            ..
        } = *self;
        if let Some(k) = kept {
            io.restore(k);
        }
        let a = picked.as_pick();
        let waited = proc.wait();
        guard.disarm();
        drop(own);
        let _ = fs::remove_file(&stdin);

        // as the init line did, for a run whose init write failed or whose
        // id came only with its result: a chat agy made is resumed from now on
        if plan.provider == Cli::Antigravity {
            keep_agy_chat(io, a.id, &st);
        }
        let by_stop = tick.by_stop;
        let secs = (io.host().now() - started).num_seconds();
        let stopped_word = match stopped {
            Some(Stopped::Cancelled) => "cancelled",
            Some(Stopped::Timeout) => "timeout",
            None => "-",
        };
        let h = io.host();
        h.dlog(&format!(
            "run #{}: ended {} after {secs} s ({lines} lines, stopped {stopped_word}, byStop {by_stop})",
            a.seq, waited.exit_code
        ));
        if let Some(e) = &waited.log_error {
            h.dlog(&format!("run #{}: .jsonl write failed: {e}", a.seq));
        }
        if waited.reader_left {
            h.dlog(&format!(
                "run #{}: the reader did not end within 5 s - left cut",
                a.seq
            ));
        }
        let end = RunEnd {
            st,
            proc: Some(Proc {
                exit_code: waited.exit_code,
                std_err: waited.std_err,
                stopped,
                pid: proc.pid(),
            }),
            spool: Some(spool),
            run_at: plan.launch.run_at,
            jsonl_from: waited.jsonl_from,
            jsonl_to,
            seen: tick.seen,
            open: tick.open,
        };
        // `$wasCancelled`, read now (after the exit wait) as PowerShell does: a cancel
        // written while this finish waited is this run's, retry kinds included
        let ran = runpost::Ran {
            cancelled: plan.cancel.exists() || by_stop,
            by_stop,
        };
        post_run(io, files, w, &a, plan, end, ran, &seams);
    }
}

/// The post-run through the journal and `tail`, on the job as the file holds
/// it now (the pre-run's and the hand-over's own writes, so an edit made to
/// the job during the run is kept).
/// A refusal's is run by [launch], a run's by [Cell::finish].
#[allow(clippy::too_many_arguments)]
fn post_run(
    io: &mut dyn RunIo,
    files: &dyn Files,
    w: &mut WatchState,
    a: &Pick,
    mut plan: Plan,
    end: RunEnd,
    ran: runpost::Ran,
    seams: &RunSeams,
) {
    if let Some(j) = io.host().job(a.id) {
        plan.job = j;
    }
    if seams.st_dump {
        dump_st(&PreIo::paths(io).clone(), a.id, &plan, &end);
    }
    io.ended(end);
    let world = io.world();
    let paths = PreIo::paths(io).clone();
    let env = Env {
        paths: &paths,
        version: crate::VERSION,
        pid: PreIo::runner_pid(io),
        files,
        die_at: seams.die_at.as_deref(),
    };
    io.set_seq(a.seq);
    let Out { ended, lines } = journal::post(&env, io, w, plan, ran, world);
    for line in &lines {
        io.host().dlog(line);
    }
    if let Ended::Caught(post) = ended {
        let why = post.caught.clone().unwrap_or_default();
        pick_failed(io.host(), w, a.id, a.seq, &why, &post.alerts);
    }
    // 6
    tail(io.host(), w);
}

/// The whole run of a job the lane let through: [start], then the cell's lines
/// and looks, [CHECK] apart, until its stream ends or a look stops it, then
/// [Cell::finish]. `files` is what the journal is written through
/// ([journal::Disk] for a real run); `events` is the channel its reader sends
/// on, which a left reader's late events may share: those name no cell here
/// and are dropped. The loop holds cells itself ([looping::hold]); this is the
/// one-run driver the tests run a whole run through.
#[cfg(test)]
pub fn run_job(
    io: &mut dyn RunIo,
    events: &Events,
    spawn: &mut Spawn,
    files: &dyn Files,
    w: &mut WatchState,
    a: &Pick,
) {
    let Started::Go(mut cell) = start(io, events, spawn, files, w, a) else {
        return;
    };
    let mut shared = Shared::new(io.host());
    let mut last = std::time::Instant::now();
    while !cell.over() {
        let due = match events.wait(CHECK) {
            Some(Ev::Line(k, line)) if k == cell.key() => {
                cell.proc.took(&line);
                cell.line(io, &line);
                last.elapsed() >= CHECK
            }
            Some(Ev::Line(_, line)) => {
                events.took(&line);
                last.elapsed() >= CHECK
            }
            Some(Ev::End(k)) => {
                if k == cell.key() {
                    cell.end();
                }
                false
            }
            None => true,
        };
        if due {
            last = std::time::Instant::now();
            cell.tick(io, w, &mut shared);
        }
    }
    cell.finish(io, files, w);
    // what a stopped run left queued must not hold the next run's room
    events.discard();
}

/// The pre-run's NoGo: its alerts, `loud` as the pre-run has it.
fn no_go(h: &mut dyn Host, a: &Pick, alerts: &[PreAlert]) {
    if !alerts.is_empty() {
        send_about(h, a.id, a.seq, alerts);
    }
}

/// The state file and the board.
fn tail(h: &mut dyn Host, w: &mut WatchState) {
    h.save_state(w);
    h.board();
}

/// The `stDump` seam: `data/native/st-<id>.json`, the stream state as
/// [St::to_json] carries it and where the `.jsonl` stood at the run's start
/// and end, for the twin harness to replay those lines through PowerShell's
/// own update functions. A run that started
/// nothing (a refusal) leaves none.
fn dump_st(p: &chatq_core::paths::Paths, id: &str, plan: &Plan, end: &RunEnd) {
    if end.proc.is_none() {
        return;
    }
    let dump = json!({
        "v": 1,
        "provider": plan.provider.name(),
        "st": end.st.to_json(),
        "jsonlFrom": end.jsonl_from,
        "jsonlTo": end.jsonl_to,
        "log": plan.launch.log,
    });
    let _ = fs::write(p.native_file(&format!("st-{id}.json")), dump.to_string());
}

/// Removes a file when dropped.
struct Remove(Option<PathBuf>);

impl Drop for Remove {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = fs::remove_file(p);
        }
    }
}

fn scopeguard_remove(p: Option<&Path>) -> Remove {
    Remove(p.map(Path::to_path_buf))
}

/// The run-started alert: the chat, the mode the CLI reports (the run's own,
/// `launch.mode`, until it does: agy's and Codex's init lines name none), and
/// what the prompt asks.
fn started_alert(h: &mut dyn Host, a: &Pick, plan: &Plan, st: &St) {
    let mode = to_ps_string(Some(&st.mode));
    let m = if mode.is_empty() {
        plan.launch.mode.clone().unwrap_or_default()
    } else {
        mode
    };
    let text = format!(
        "{} {DOT} {m} {DOT} {}{}",
        text_of(&plan.job, "title"),
        plan.started.what,
        plan.started.keep_out
    );
    let started = PreAlert {
        event: "started",
        text,
        priority: 0,
        loud: false,
    };
    send_about(h, a.id, a.seq, &[started]);
}

/// The quiet-run alert: no progress for [timers::RUN_QUIET_MINUTES], and the
/// run goes on.
fn quiet_alert(h: &mut dyn Host, a: &Pick, job: &Value) {
    let said = format!("quiet for {} min, still running", timers::RUN_QUIET_MINUTES);
    let quiet = PreAlert {
        event: "waiting",
        text: format!("{} {DOT} {said}", text_of(job, "title")),
        priority: 1,
        loud: false,
    };
    send_about(h, a.id, a.seq, &[quiet]);
    h.wlog(&format!("#{} {said}", a.seq));
}

/// What a tick reads of the plan: the job, the permit run, the cancel file
/// and the deadline.
struct TickPlan<'a> {
    job: &'a Value,
    permit: Option<&'a PermitPlan>,
    cancel: &'a Path,
    timeout: Duration,
}

impl<'a> TickPlan<'a> {
    fn of(plan: &'a Plan) -> TickPlan<'a> {
        TickPlan {
            job: &plan.job,
            permit: plan.permit.as_ref(),
            cancel: &plan.cancel,
            timeout: plan.launch.timeout,
        }
    }
}

/// What every run's look holds in common:
/// the clocks of the heartbeat and of the in-run poll, which are W's and the
/// one `Poller`'s, not a run's.
pub struct Shared {
    beat_at: Instant,
    beat_poll: Instant,
    beat_every: u32,
}

impl Shared {
    /// Made when the first run starts: both clocks are now.
    pub fn new(h: &mut dyn Host) -> Shared {
        let now = h.now();
        Shared {
            beat_at: now,
            beat_poll: now,
            beat_every: BEAT_EVERY,
        }
    }

    /// 2. the heartbeat: W saved every minute or so, once for every run.
    pub fn heartbeat(&mut self, h: &mut dyn Host, w: &mut WatchState, now: Instant) {
        if timers::heartbeat_due(self.beat_at, now) {
            self.beat_at = now;
            h.save_state(w);
        }
    }

    /// The reply poll (4), once for every run: at 5 s while one of them is
    /// `asking`, else at the cadence the last poll asked for, or at once for
    /// what the relay has ([Host::peek]). `tag` is the
    /// `#<seq>` its alerts carry: the one run's, none with several.
    pub fn poll(
        &mut self,
        h: &mut dyn Host,
        w: &mut WatchState,
        now: Instant,
        asking: bool,
        tag: Option<&str>,
    ) {
        let every = if asking {
            RUN_ASKING_POLL_SECONDS
        } else {
            self.beat_every
        };
        if now - self.beat_poll >= TimeDelta::seconds(i64::from(every)) || h.peek() {
            self.beat_poll = now;
            if h.reply_open() {
                let args = PollArgs {
                    max_messages: POLL_MAX,
                    timeout: POLL_TIMEOUT,
                    quick: true,
                    alert_job: tag.map(str::to_string),
                };
                h.poll(w, every, &args);
            }
            self.beat_every = h.run_poll_seconds();
        }
    }
}

/// Whether each answer the phone sent landed (5), once 20 s have passed:
/// once for every run, as `w.ask_sent()` is W's. `quick` and `tag` are the
/// alert's: beside a run it waits for nothing, and `tag` is as
/// [Shared::poll]'s.
pub fn ask_landed(
    h: &mut dyn Host,
    w: &mut WatchState,
    now: Instant,
    quick: bool,
    tag: Option<&str>,
) {
    if w.ask_sent()
        .iter()
        .any(|(_, at)| at.is_some_and(|t| timers::ask_landed_due(t, now)))
    {
        h.ask_landed(w, quick, tag);
    }
}

/// What the tick holds of one run between its calls.
struct Tick {
    started: Instant,
    asking: bool,
    /// `tools.len()` at the last [Host::permit_tick]
    tools_at_last: usize,
    seen: BTreeMap<String, Seen>,
    open: BTreeMap<String, Open>,
    by_stop: bool,
    /// a line of progress came since the last look ([Tick::line])
    moved: bool,
    /// the last look that found progress
    progress_at: Instant,
    /// this quiet spell was said
    quiet_told: bool,
}

impl Tick {
    fn new(started: Instant) -> Tick {
        Tick {
            started,
            asking: false,
            tools_at_last: 0,
            seen: BTreeMap::new(),
            open: BTreeMap::new(),
            by_stop: false,
            moved: false,
            progress_at: started,
            quiet_told: false,
        }
    }

    /// A line of the CLI's stdout. Claude Code says every 30 s that a tool
    /// still runs (`tool_progress`), hung or not: that is no progress.
    fn line(&mut self, text: &str) {
        if !text.contains(r#""type":"tool_progress""#) {
            self.moved = true;
        }
    }

    /// `tick()`, in PowerShell's order: the heartbeat, the permission gate,
    /// the reply poll, the ask that landed, the stop, then the cancel and the
    /// deadline, and the quiet alert. Some stops the run. The loop makes its
    /// pieces itself; this is their composition for one run, [Cell::tick]'s.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    fn run(
        &mut self,
        h: &mut dyn Host,
        w: &mut WatchState,
        a: &Pick,
        plan: &TickPlan,
        st: &St,
        fl: Flavour,
        shared: &mut Shared,
    ) -> Option<Stopped> {
        let tag = format!("#{}", a.seq);
        let now = h.now();
        shared.heartbeat(h, w, now);
        self.permit(h, w, a, plan, st, fl, now);
        shared.poll(h, w, now, self.asking, Some(&tag));
        ask_landed(h, w, now, true, Some(&tag));
        // 6. data/stop: left for the loop, which takes it after the run
        if h.stop_waiting() {
            self.by_stop = true;
        }
        self.judge(h, a, plan, now)
    }

    /// [Tick::stops], then the quiet alert, for a run that goes on: once per
    /// quiet spell. A phone's open permission request is a run waiting on
    /// you, which its own alert has said.
    fn judge(
        &mut self,
        h: &mut dyn Host,
        a: &Pick,
        plan: &TickPlan,
        now: Instant,
    ) -> Option<Stopped> {
        if std::mem::take(&mut self.moved) || self.asking {
            self.progress_at = now;
            self.quiet_told = false;
        }
        let stopped = self.stops(plan, now);
        if stopped.is_none() && !self.quiet_told && timers::run_quiet_due(self.progress_at, now) {
            self.quiet_told = true;
            quiet_alert(h, a, plan.job);
        }
        stopped
    }

    /// 3. the permission gate
    #[allow(clippy::too_many_arguments)]
    fn permit(
        &mut self,
        h: &mut dyn Host,
        w: &mut WatchState,
        a: &Pick,
        plan: &TickPlan,
        st: &St,
        fl: Flavour,
        now: Instant,
    ) {
        if let Some(pp) = plan.permit {
            self.permit_gate(h, w, a, pp, st, fl, now);
        }
    }

    /// 7. cancel, 8. the deadline, where the run has one
    fn stops(&self, plan: &TickPlan, now: Instant) -> Option<Stopped> {
        if plan.cancel.exists() || self.by_stop {
            return Some(Stopped::Cancelled);
        }
        let limit = TimeDelta::from_std(plan.timeout).unwrap_or(TimeDelta::MAX);
        (!plan.timeout.is_zero() && now - self.started > limit).then_some(Stopped::Timeout)
    }

    #[allow(clippy::too_many_arguments)]
    fn permit_gate(
        &mut self,
        h: &mut dyn Host,
        w: &mut WatchState,
        a: &Pick,
        pp: &PermitPlan,
        st: &St,
        fl: Flavour,
        now: Instant,
    ) {
        let Some(listing) = permitgate::list(&pp.dir, fl, &self.seen, &self.open) else {
            // the folder is gone: the function would return false first
            self.asking = false;
            return;
        };
        let tools = st.tools.len();
        if !permitgate::due(
            &listing,
            &self.seen,
            &self.open,
            tools,
            self.tools_at_last,
            now,
        ) {
            self.asking = permitgate::asking_idle(true, &self.open);
            return;
        }
        let ask = PermitAsk {
            job: a.id,
            run: TickRun {
                run_id: &pp.run_id,
                dir: &pp.dir,
                wait_minutes: pp.wait_minutes,
                seq: a.seq,
            },
            listing: &listing,
            st,
            seen: &mut self.seen,
            open: &mut self.open,
            now,
        };
        self.asking = h.permit_tick(w, ask);
        self.tools_at_last = tools;
        // the times [permitgate::due] compares against until the next tick
        for (rid, o) in &mut self.open {
            let file = fs::metadata(pp.dir.join(format!("{rid}.req.json")));
            o.mtime = file.and_then(|m| m.modified()).ok();
        }
    }
}

#[cfg(test)]
mod tests;
