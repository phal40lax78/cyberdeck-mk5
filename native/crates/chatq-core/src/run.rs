//! The types of a native run that more than one
//! module reads: [Launch], what a run's CLI is started with; [Seen] and
//! [Open], what the permission gate holds between its steps; and the plan
//! ([Plan], [PermitPlan], [Kept], [Started]), which [crate::runpre::plan]
//! makes and the spawn and post-run read.

use crate::permitrun::PermitRun;
use crate::prelive::Act;
use crate::runcarry::RunCarry;
use crate::runenv::Cli;
use crate::runstate::{Run, Was};
use crate::time::Instant;
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

/// A run's deadline, zero for none: [$script:ChatqRunTimeoutSec](src/queue.ps1),
/// which Invoke-ChatqRun hands Invoke-ChatqProcess. A run that goes quiet is
/// said ([crate::timers::RUN_QUIET_MINUTES]), not ended; only the
/// `runTimeout` seam gives one a deadline.
pub const RUN_TIMEOUT: Duration = Duration::ZERO;

/// Everything a run is started with and nothing of it started:
/// [New-ChatqRunLaunch](src/queue.ps1)'s object, made by
/// [crate::runlaunch::launch].
///
/// `out` is a refusal, the outcome the run ends with before any process:
/// no CLI, Claude Code too old, an argument a `.cmd` cannot carry. The other
/// fields then hold what was known when the run could not start (`exe`,
/// `log`, `mode`, `stdin`, and `set_env` where it was made), and `args`,
/// `arg_line`, `cmd_line`, `own_set` (its file is already deleted) and
/// `run_at` stay empty, as PowerShell's do.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Launch {
    pub out: Option<Value>,
    pub exe: String,
    pub args: Vec<String>,
    /// [ConvertTo-ChatqArgLine](src/queue.ps1)'s line, what .NET puts in
    /// `Arguments`
    pub arg_line: String,
    /// The whole Windows command line: `"<exe>"`, then a space and
    /// `arg_line` when it is not empty
    pub cmd_line: String,
    /// What the CLI's environment is changed by, in PowerShell's insertion
    /// order; None removes the variable
    pub set_env: Vec<(String, Option<String>)>,
    /// The job's folder, `-WorkDir`; empty for none
    pub cwd: String,
    pub mode: Option<String>,
    /// The prompt with its footer: UTF-8, no BOM
    pub stdin: Vec<u8>,
    /// `data/logs/<id>.jsonl`
    pub log: PathBuf,
    /// `data/run-settings/<id>.json`, the settings file this run wrote and
    /// its end deletes
    pub own_set: Option<PathBuf>,
    /// PowerShell's `RunAt`, taken after the refusals and just before the
    /// process; None where the run was refused
    pub run_at: Option<Instant>,
    /// zero for none
    pub timeout: Duration,
}

/// A request the permit function has looked at ([Update-ChatqPermitRequests](src/permit.ps1)'s
/// `Run.Seen[rid]`): when it was first read, and whether it is decided (sent,
/// declined, or withdrawn). Held by chatqd's tick for the run's life.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub first: Instant,
    pub done: bool,
}

/// A request sent to the phone and not yet answered, withdrawn or run out
/// (`Run.Open[rid]`): its deadline, its tool, and the file's time as the
/// last tick that ran left it.
#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    pub until: Instant,
    pub tool: String,
    pub mtime: Option<SystemTime>,
}

/// What the started alert says of the run, cut when the pre-run made the plan
/// (`Plan.Started`): `keep_out` is the warning that follows the chat's old
/// view ("open in VS Code: do not type in it until done"), `what` the prompt's
/// first line, or `continue` / `auto-continue`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Started {
    pub keep_out: String,
    pub what: String,
}

/// [New-ChatqPermitRun](src/permit.ps1)'s run as the plan keeps it: what the
/// permission gate and the close read, without the settings the launch has
/// already used.
#[derive(Clone, Debug, PartialEq)]
pub struct PermitPlan {
    pub run_id: String,
    /// `data/permit/<jobId>`
    pub dir: PathBuf,
    pub mcp_path: PathBuf,
    pub settings_path: PathBuf,
    pub wait_minutes: i64,
    pub timeout_ms: i64,
}

impl From<&PermitRun> for PermitPlan {
    fn from(p: &PermitRun) -> Self {
        PermitPlan {
            run_id: p.run_id.clone(),
            dir: p.dir.clone(),
            mcp_path: p.mcp_path.clone(),
            settings_path: p.settings_path.clone(),
            wait_minutes: i64::from(p.wait_minutes),
            timeout_ms: i64::try_from(p.timeout_ms).unwrap_or(i64::MAX),
        }
    }
}

/// `Ps.Act` of the plan: the live action the start resolved, as the pre-run
/// last read it (the handover does not change it).
#[derive(Clone, Debug, PartialEq)]
pub struct KeptAct {
    pub action: Act,
    /// `Beside`: `background`, or none
    pub beside: Option<String>,
}

/// What only post-run reads of the start: [Start-ChatqJobRun](src/watcher.ps1)'s
/// `Ps` field by field. It never crosses to
/// PowerShell.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub sends_continue: bool,
    pub fresh: bool,
    pub act: KeptAct,
    pub was_live: bool,
    pub stale: bool,
    /// the record the run's start wrote to data/run-state, as the handover
    /// left it
    pub run: Run,
    pub run_start: Instant,
    /// the transcript's length as the run goes in; None where nothing was
    /// carried or the file would not say
    pub run_len: Option<i64>,
    /// the prompt as read, with no attachment footer
    pub prompt: String,
    pub carry: RunCarry,
    /// `$was`: what the start overwrote, for a run that [Undo-ChatqJobStart]
    /// puts back (a Codex thread VS Code's extension holds)
    pub was: Was,
}

/// A job that goes in: [Start-ChatqJobRun](src/watcher.ps1)'s plan, what
/// [crate::runpre::plan] hands to the spawn and to post-run.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub id: String,
    pub seq: String,
    pub title: String,
    /// [Get-ChatqLane](src/watcher.ps1)
    pub lane: String,
    pub provider: Cli,
    /// the job as the pre-run saved it: running, its history written
    pub job: Value,
    pub launch: Launch,
    pub permit: Option<PermitPlan>,
    /// `data/queue/<id>.cancel`
    pub cancel: PathBuf,
    pub started: Started,
    pub kept: Kept,
}
