//! The pre-run of a native run, as a pure function over a [PreIo], as the lane
//! gate is over [crate::lane::LaneIo]. [plan] goes through: the re-read and the
//! checks, the holds and deferrals, the handover, the start's saves, the permit
//! and the launch. Each [PreIo] method is named as the vector names its call,
//! takes what that call takes and returns what it returns, so the vector's call
//! lists are compared one to one. Vector: native/vectors/run-start.json.
//!
//! The answer is a [Pre]:
//! - `NoGo`: the job does not run (dropped, held, deferred, skipped, failed,
//!   taken back, cancelled); `alerts` are what was sent on the way, in
//!   order, for the run's one `alert` step;
//! - `Go`: the plan the spawn and post-run carry on with;
//! - `Caught`: a step threw. The `ended` run-state is already written where the
//!   start's `try` was open ([plan] does it, not the caller).
//!
//! Where a [PreIo] method writes the job, it is the job's one Update-only
//! write (only a job still there), and the plan sees only the `bool` it
//! says.

use crate::board::prompt_stats;
use crate::fsx::list_dir;
use crate::gates::lane;
use crate::handover::{self, Handed};
use crate::hooklive::Tool;
use crate::jobs::set_prop;
use crate::json::{eq_str, get, ieq, to_ps_string, truthy};
use crate::lane::Alert;
use crate::live::stop::{Judged, Old};
use crate::live::tail::Chunk;
use crate::live::transcript::slug_in;
use crate::live::types::Entry;
use crate::livesend::Way;
use crate::paths::{Paths, join};
use crate::permitrun::{self, PermitRun};
use crate::prelive::{self, Act, LiveAction};
use crate::run::{Kept, KeptAct, Launch, PermitPlan, Plan, Started};
use crate::runcarry::{self, RunCarry};
use crate::runenv::Cli;
use crate::runstate::{self, CancelledStart, Deferral, Phase, Run, Wait, Was};
use crate::state::WatchState;
use crate::time::{Flavour, Instant, Zone, stamp_in, stamp_utc};
use crate::transcript::{self, Last};
use crate::worktree::Init;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The dot between the parts of a line
const DOT: char = '\u{00B7}';
/// The mark that ends a text cut short
const ELLIPSIS: char = '\u{2026}';
/// How much of the transcript the folder's new name is read from
const MOVED_CHUNK: u64 = 262_144;

/// An alert the start sent. `loud` is `-Loud`: past presence and quiet hours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreAlert {
    pub event: &'static str,
    pub text: String,
    pub priority: i32,
    pub loud: bool,
}

impl From<Alert> for PreAlert {
    fn from(a: Alert) -> Self {
        PreAlert {
            event: a.event,
            text: a.text,
            priority: a.priority,
            loud: false,
        }
    }
}

/// What [plan] came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Pre {
    NoGo {
        alerts: Vec<PreAlert>,
    },
    Go(Box<Plan>),
    /// the throw: `why` is its message
    Caught(String),
}

/// The text a continue sends, and when the checkpoint note it quotes was
/// written (`HH:mm`, local), None for the plain text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContinuePrompt {
    pub text: String,
    pub note_at: Option<String>,
}

/// Every read and write the start makes. `Err` is a throw.
pub trait PreIo {
    /// the tool's folders: the queue folder holds the job's cancel file
    fn paths(&self) -> &Paths;
    /// the edition the step's files are read and written as
    fn flavour(&self) -> Flavour;
    /// the zone `Get-Date` reads in
    fn zone(&self) -> Zone;
    /// `Get-Date`
    fn now(&mut self) -> Instant;
    /// chatqd's pid
    fn runner_pid(&mut self) -> u32;
    /// Whether handover is off, as `handoverOff` of §6.6 sets it
    fn handover_off(&self) -> bool;
    /// The job of exactly this id
    fn find_job(&mut self, id: &str) -> Option<Value>;
    /// `path` and `group` of a new chat's job
    fn new_chat_path(&mut self, job: &mut Value);
    /// `title` and `titleHeld`
    fn held_title(&mut self, job: &mut Value);
    /// The last turn of the chat's transcript
    fn last_turn(&mut self, path: &str) -> Result<Option<Last>, String>;
    /// The first and last `size` bytes of a file
    fn read_chunk(&mut self, path: &str, size: u64) -> Option<Chunk>;
    /// A lost worktree reset, which saves the job itself where it took it back
    fn reset_lost_worktree(&mut self, job: &mut Value) -> Result<bool, String>;
    /// The job's worktree made ready, which saves the job itself
    /// where it changed it
    fn initialize_worktree(&mut self, job: &mut Value) -> Result<Init, String>;
    /// The hold a chat's show has on it
    fn show_hold(&mut self, sid: &str, now: Instant) -> Option<Instant>;
    /// The live sessions of a config dir: the registry alone, never
    /// `claude agents --json` first, which would start a process in a pre-run
    fn live_sessions(&mut self, home: &str) -> Result<Vec<Entry>, String>;
    /// Whether an auto-continue job's chat is in a terminal
    fn auto_terminal(&mut self, job: &Value, live: &[Entry]) -> bool;
    /// The auto-continue hold
    fn auto_hold(&mut self, job: &Value, live: &[Entry], now: Instant) -> Option<Instant>;
    /// What to do about the chat's live sessions
    fn live_action(&mut self, job: &Value, live: &[Entry], now: Instant) -> LiveAction;
    /// The Antigravity home chatq reads chats from,
    /// where a job's path says no other ([agy_lock_path])
    fn agy_home(&mut self) -> String;
    /// What holds an Antigravity presence lock: another process holds it open.
    /// It writes its own watcher.log line for a refusal it cannot read
    /// ([Presence::Unsure]).
    fn agy_presence(&mut self, lock: &str) -> Presence;
    /// The live hub of the sidebar's store, as [agy_hub] reads it
    fn agy_hub(&mut self, home: &str) -> Option<AgyHub>;
    /// The Copilot CLI home chats are read from,
    /// where a job says no other ([copilot_dir])
    fn copilot_home(&mut self) -> String;
    /// Whether a running Copilot CLI has the chat of the folder `dir` open
    /// ([copilot_holder] over the processes there are)
    fn copilot_held(&mut self, dir: &str) -> bool;
    /// The idle processes judged only, of the act's live entries
    fn judge_idle(&mut self, job: &Value, live: &[Entry]) -> Result<Judged, String>;
    /// The idle processes stopped, of the entries still there
    fn stop_idle(&mut self, job: &Value, live: &[Entry]) -> Result<Judged, String>;
    /// The job's prompt: None where the file is not there
    fn read_prompt(&mut self, job: &Value) -> Option<String>;
    /// The continue's prompt: [crate::checkpoint::continue_prompt]
    fn continue_prompt(&mut self, job: &Value) -> ContinuePrompt;
    /// The attachments synced: the files it could not take in
    fn sync_attachments(&mut self, job: &Value) -> Vec<String>;
    /// The attachments: the files' full names
    fn attachments(&mut self, job: &Value) -> Vec<String>;
    /// The carry of the chat's session-only settings
    fn run_carry(&mut self, job: &Value) -> RunCarry;
    /// config.json
    fn config(&mut self) -> Value;
    /// Whether the user is away; `Err` where it throws
    fn user_away(&mut self, cfg: &Value) -> Result<bool, String>;
    /// The handover of the act's live entries; `run` takes its `handover_id`
    /// and `tab_closed` as they are known
    fn handover(&mut self, job: &Value, live: &[Entry], run: &mut Run) -> Result<Handed, String>;
    /// The completion helper, with its `-Existing` as `existing`; says whether
    /// it moved the job
    fn complete_job(
        &mut self,
        job: &mut Value,
        state: &str,
        result: &Value,
        why: &str,
        existing: bool,
    ) -> bool;
    /// The state move: `job` takes [move_state], then it is saved and the
    /// jobs.log line written; with `existing`, says whether the job was still
    /// there
    fn set_job_state(&mut self, job: &mut Value, state: &str, why: &str, existing: bool) -> bool;
    /// The job saved
    fn save_job(&mut self, job: &Value, existing: bool) -> bool;
    /// A line of watcher.log
    fn watch_log(&mut self, text: &str);
    /// W saved
    fn save_state(&mut self, w: &WatchState);
    /// The board written
    fn board(&mut self);
    /// The job's run-state written
    fn write_run_state(&mut self, job: &Value, phase: Phase, run: &Run);
    /// The `ended` run-state, of the job as the file holds it now
    fn write_ended(&mut self, job: &Value, run: &Run);
    /// Whether the permit bridge is ready for the job; `Err` where it throws
    fn permit_ready(&mut self, job: &Value) -> Result<bool, String>;
    /// The permit run made, which keeps `runId` on the job and saves it
    fn new_permit_run(&mut self, job: &mut Value) -> Result<PermitRun, String>;
    /// The run's launch
    fn new_run_launch(
        &mut self,
        job: &Value,
        prompt: &str,
        files: &[String],
        permit: Option<&PermitRun>,
        carry: &RunCarry,
    ) -> Result<Launch, String>;
    /// The chat's process, where the job's prompt can go into the chat as it
    /// works ([crate::livesend]) in place of waiting for it. Rust only: no
    /// world of the vectors has one.
    fn live_into(&mut self, _job: &Value, _act: &LiveAction) -> Option<i32> {
        None
    }
    /// The port of the server of the agy that has the chat open in a terminal
    /// ([agy_server]), where the job's prompt can go in through it. Rust only,
    /// as [PreIo::live_into].
    fn agy_terminal(&mut self, _job: &Value) -> Option<u32> {
        None
    }
    /// Whether an open chat of another CLI can be given the job's prompt
    /// ([crate::hooklive]). Rust only, as [PreIo::live_into].
    fn hook_live(&mut self, _job: &Value, _tool: Tool) -> bool {
        false
    }
    /// The launch of any: `chatqd live-run`, `hub-run` or `offer-run`.
    fn live_launch(
        &mut self,
        _job: &Value,
        _prompt: &str,
        _files: &[String],
        _way: Way,
    ) -> Result<Launch, String> {
        Err("no way into an open chat here".into())
    }
}

/// The part of a state move that changes the job: `state`, and a `history`
/// entry `{at, state, why}` after the ones it has.
pub fn move_state(job: &mut Value, state: &str, why: &str, at: Instant) {
    set_prop(job, "state", json!(state));
    let mut history = match get(Some(job), "history") {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Null) | None => Vec::new(),
        Some(other) => vec![other.clone()],
    };
    history.push(json!({"at": stamp_utc(at), "state": state, "why": why}));
    set_prop(job, "history", Value::Array(history));
}

fn text(job: &Value, name: &str) -> String {
    to_ps_string(get(Some(job), name))
}

fn has(job: &Value, name: &str) -> bool {
    truthy(get(Some(job), name))
}

fn result(kind: &str, reason: &str) -> Value {
    json!({"kind": kind, "reason": reason})
}

fn alert(event: &'static str, text: String, priority: i32, loud: bool) -> PreAlert {
    PreAlert {
        event,
        text,
        priority,
        loud,
    }
}

/// The leaf of the path's folder: `Split-Path -Leaf (Split-Path -Parent $p)`.
fn parent_leaf(path: &str) -> String {
    let parts: Vec<&str> = path.split(['\\', '/']).collect();
    match parts.len() {
        0..=1 => String::new(),
        n => parts[n - 2].to_string(),
    }
}

/// The folder a chat works in now where its own is gone: the cwds its
/// transcript names that exist, the one whose slug is the transcript's
/// folder first, else the last. None for a job with no transcript. `fl`
/// reads the JSON escapes as the edition does.
pub fn moved_to(io: &mut dyn PreIo, job: &Value, fl: Flavour) -> Option<String> {
    let path = text(job, "path");
    if !has(job, "path") || !Path::new(&path).exists() {
        return None;
    }
    let cwd = text(job, "cwd");
    let ch = io.read_chunk(&path, MOVED_CHUNK)?;
    let live: Vec<String> = transcript::cwds(&format!("{}\n{}", ch.head, ch.tail), fl)
        .into_iter()
        .filter(|c| !ieq(c, &cwd) && Path::new(c).exists())
        .collect();
    let slug = parent_leaf(&path);
    if let Some(c) = live.iter().rfind(|c| ieq(&slug_in(c, fl), &slug)) {
        return Some(c.clone());
    }
    match live.as_slice() {
        [] => None,
        // PowerShell's own quirk, kept (run-start.json pins it): `$live = if
        // ($ch) { @(...) }` unrolls a list of one into its string, so
        // `$live[-1]` is that string's last character, not the folder
        [one] => one
            .encode_utf16()
            .last()
            .map(|u| String::from_utf16_lossy(&[u])),
        _ => live.last().cloned(),
    }
}

/// What a presence lock's test answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// no lock file, or one nobody holds
    Free,
    /// another process has it open without sharing it: a session has the chat
    Held,
    /// refused for another reason: the run goes ahead, and the log says so
    Unsure,
}

/// The `parent` and the `leaf` of a path, as `Split-Path` cuts it at its last
/// separator; None where there is none to cut at.
fn cut(path: &str) -> Option<(&str, &str)> {
    path.rfind(['\\', '/'])
        .map(|i| (&path[..i], &path[i + 1..]))
}

/// Where an Antigravity chat lives: the `home` (`antigravity-cli`, or the
/// sidebar's `antigravity`) and the chat's `id`.
pub struct AgyStore {
    pub home: String,
    pub id: String,
}

/// The one `brain\<id>` check. A chat's own transcript is
/// `<home>\brain\<id>\.system_generated\logs\transcript.jsonl`; None where
/// `path` is not that shape (names by ASCII case, the home and the id not
/// empty).
pub fn agy_store(path: &str) -> Option<AgyStore> {
    let (logs, leaf) = cut(path)?;
    if !leaf.eq_ignore_ascii_case("transcript.jsonl") {
        return None;
    }
    let (gen_dir, logs_leaf) = cut(logs)?;
    let (conv, gen_leaf) = cut(gen_dir)?;
    let (brain, id) = cut(conv)?;
    let (home, brain_leaf) = cut(brain)?;
    (logs_leaf.eq_ignore_ascii_case("logs")
        && gen_leaf.eq_ignore_ascii_case(".system_generated")
        && brain_leaf.eq_ignore_ascii_case("brain")
        && !home.is_empty()
        && !id.is_empty())
    .then(|| AgyStore {
        home: home.to_string(),
        id: id.to_string(),
    })
}

/// What agy's `--app_data_dir` is told for a chat of this store: the home's
/// own name, None for the CLI's (`antigravity-cli`), which is agy's default.
pub fn app_data_dir(store: &AgyStore) -> Option<String> {
    let leaf = store.home.rsplit(['\\', '/']).next()?;
    (!leaf.is_empty() && !leaf.eq_ignore_ascii_case("antigravity-cli")).then(|| leaf.to_string())
}

/// The folder of a Copilot CLI job's chat: its events.jsonl's own, else
/// `<home>/session-state/<id>` in the job's home, `home` where it has none.
pub fn copilot_dir(job: &Value, home: &str) -> String {
    let path = to_ps_string(get(Some(job), "path"));
    let p = Path::new(&path);
    if p.file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("events.jsonl"))
        && let Some(dir) = p.parent()
    {
        return dir.to_string_lossy().into_owned();
    }
    let own = to_ps_string(get(Some(job), "home"));
    let home = if own.is_empty() { home } else { &own };
    let sid = to_ps_string(get(Some(job), "sessionId"));
    join(&join(home, "session-state"), &sid)
}

/// Whether a Copilot CLI has the chat of this folder open ([copilot_pid]).
pub fn copilot_holder(dir: &str, procs: &[crate::live::types::Proc]) -> bool {
    copilot_pid(dir, procs).is_some()
}

/// The pid of an `inuse.<pid>.lock` in a chat's folder whose process is in
/// `procs` and named `copilot` or `node` (the CLI from npm). A killed CLI
/// leaves its file, so the pid alone does not say.
pub fn copilot_pid(dir: &str, procs: &[crate::live::types::Proc]) -> Option<u32> {
    std::fs::read_dir(dir).ok()?.flatten().find_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        let pid = name
            .strip_prefix("inuse.")?
            .strip_suffix(".lock")?
            .parse::<u32>()
            .ok()?;
        procs
            .iter()
            .any(|p| {
                p.pid == pid
                    && (p.name.eq_ignore_ascii_case("copilot")
                        || p.name.eq_ignore_ascii_case("node"))
            })
            .then_some(pid)
    })
}

/// The presence lock of an Antigravity chat, `<home>\presence\<id>.lock`, in
/// the home the chat's own transcript lives under ([agy_store]; agy ignores
/// GEMINI_CLI_HOME, so the home the job was queued from is the one its sessions
/// use). Where the job's path is not that shape, `agy_home`, the home chatq
/// reads chats from.
pub fn agy_lock_path(job: &Value, agy_home: &str) -> String {
    let (home, id) = match agy_store(&text(job, "path")) {
        Some(s) => (s.home, s.id),
        None => (agy_home.to_string(), text(job, "sessionId")),
    };
    join(&join(&home, "presence"), &format!("{id}.lock"))
}

/// The hub an Antigravity home's sidebar runs, as [agy_hub] reads it: its
/// port and pid, never its token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgyHub {
    pub port: u32,
    pub pid: u32,
}

/// The three fields of `<home>\daemon\hub_<port>.json` that [agy_hub] reads;
/// the token is left unparsed, so it never enters a value here.
#[derive(serde::Deserialize)]
struct HubFile {
    #[serde(rename = "subclientType")]
    subclient_type: Option<Value>,
    pid: Option<Value>,
    #[serde(rename = "httpPort")]
    http_port: Option<Value>,
}

/// `[int]::TryParse` of a field's string: a number, or a string of one.
fn int_field(v: &Value) -> Option<i32> {
    match v {
        Value::Number(n) => n.as_i64().and_then(|n| i32::try_from(n).ok()),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// The live hub of an Antigravity home. Among `<home>\daemon\hub_*.json`,
/// newest write first, the first whose `subclientType` is `hub` and whose `pid`
/// runs and started no later than the file's last write (a stale file whose pid
/// was reused started after it). `start_of` is [crate::live::procs::start_of]:
/// a process's start as a FILETIME, None for one that does not run.
pub fn agy_hub(home: &str, start_of: &dyn Fn(u32) -> Option<u64>) -> Option<AgyHub> {
    agy_hub_file(home, start_of).map(|(h, _)| h)
}

/// [agy_hub] with the file it was read from, which holds the hub's token:
/// for the call that sends it.
pub fn agy_hub_file(
    home: &str,
    start_of: &dyn Fn(u32) -> Option<u64>,
) -> Option<(AgyHub, std::path::PathBuf)> {
    server_file(home, "hub", &|_| true, start_of)
}

/// The language server that has a chat open, and its file: a sidebar chat's
/// is its home's hub ([agy_hub_file]). One of agy in a terminal has a server
/// of its own, in the same process, named in `<home>\daemon\cli_<port>.json`:
/// it is the one whose process holds the chat's presence lock. `holders` are
/// the processes that have a file open ([crate::fsx::holders]).
pub fn agy_server(
    store: &AgyStore,
    holders: &dyn Fn(&Path) -> Vec<u32>,
    start_of: &dyn Fn(u32) -> Option<u64>,
) -> Option<(AgyHub, std::path::PathBuf)> {
    if app_data_dir(store).is_some() {
        return agy_hub_file(&store.home, start_of);
    }
    let lock = join(
        &join(&store.home, "presence"),
        &format!("{}.lock", store.id),
    );
    let held = holders(Path::new(&lock));
    if held.is_empty() {
        return None;
    }
    server_file(&store.home, "cli", &|pid| held.contains(&pid), start_of)
}

/// The newest `<home>\daemon\<kind>_*.json` of a live server of that kind
/// whose pid `wanted` takes.
fn server_file(
    home: &str,
    kind: &str,
    wanted: &dyn Fn(u32) -> bool,
    start_of: &dyn Fn(u32) -> Option<u64>,
) -> Option<(AgyHub, std::path::PathBuf)> {
    const EPOCH: u64 = 11_644_473_600;
    let mut files: Vec<(u64, std::path::PathBuf)> = list_dir(Path::new(&join(home, "daemon")))
        .ok()?
        .into_iter()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            n.strip_prefix(kind).is_some_and(|n| n.starts_with('_'))
                && n.ends_with(".json")
                && e.path().is_file()
        })
        .filter_map(|e| {
            let m = e.metadata().ok()?.modified().ok()?;
            let d = m.duration_since(std::time::UNIX_EPOCH).ok()?;
            let ft = (d.as_secs() + EPOCH) * 10_000_000 + u64::from(d.subsec_nanos()) / 100;
            Some((ft, e.path()))
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    for (written, path) in files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(f) = serde_json::from_str::<HubFile>(text.trim_start_matches('\u{feff}')) else {
            continue;
        };
        let is_kind =
            matches!(&f.subclient_type, Some(Value::String(s)) if s.eq_ignore_ascii_case(kind));
        let (Some(pid), Some(port)) = (
            f.pid.as_ref().and_then(int_field),
            f.http_port.as_ref().and_then(int_field),
        ) else {
            continue;
        };
        if !is_kind || port <= 0 || pid < 0 || !wanted(pid as u32) {
            continue;
        }
        match start_of(pid as u32) {
            Some(start) if start <= written => {
                let hub = AgyHub {
                    port: port as u32,
                    pid: pid as u32,
                };
                return Some((hub, path));
            }
            _ => {}
        }
    }
    None
}

/// What a deferral is told of a live action: what it waits for.
fn wait_of(a: &LiveAction) -> Wait {
    match &a.background {
        Some(b) => Wait {
            why: Some("background".into()),
            since: Some(b.since),
            note: b.note.clone(),
            shell_only: b.shell_only,
        },
        None => Wait::default(),
    }
}

/// The job deferred: the writes [runstate::defer] decided, in its order. `Err`
/// is its throw; `Ok(true)` that it gave up instead.
fn defer_job(
    io: &mut dyn PreIo,
    job: &mut Value,
    act: &Wait,
    now: Instant,
    alerts: &mut Vec<PreAlert>,
) -> Result<bool, String> {
    let (fl, zone) = (io.flavour(), io.zone());
    match runstate::defer(job, act, now, fl, zone)? {
        Deferral::GaveUp { result, why, alert } => {
            if io.complete_job(job, "failed", &result, why, true) {
                alerts.push(alert.into());
            }
            return Ok(true);
        }
        Deferral::Waits {
            alert,
            moved,
            text,
            line,
        } => {
            alerts.extend(alert.map(PreAlert::from));
            let kept = if moved {
                io.set_job_state(job, "queued", &text, true)
            } else {
                io.save_job(job, true)
            };
            if kept {
                io.watch_log(&line);
            }
        }
    }
    Ok(false)
}

/// True where a cancel was there, and the job ended as a cancelled run does.
fn cancelled(
    io: &mut dyn PreIo,
    w: &mut WatchState,
    cancel: &Path,
    job: &mut Value,
    was: &Was,
) -> bool {
    let Some(CancelledStart { result, why, line }) =
        runstate::cancelled_start(cancel, job, Some(was))
    else {
        return false;
    };
    w.current = None;
    io.complete_job(job, "failed", &result, why, false);
    io.watch_log(&line);
    io.save_state(w);
    io.board();
    true
}

/// `HH:mm` of an instant in the zone's local time.
fn clock(t: Instant, zone: Zone) -> String {
    stamp_in(t, zone).chars().skip(11).take(5).collect()
}

/// What the start settled before its `try`, which the `try` goes on with.
struct Pend {
    job: Value,
    was: Was,
    cancel: PathBuf,
    lane: String,
    sends_continue: bool,
    fresh: bool,
    act: LiveAction,
    was_live: bool,
    /// [PreIo::live_into], [PreIo::agy_terminal], [PreIo::hook_live]
    into: Option<Way>,
    judge: Option<Judged>,
    prompt: String,
    files: Vec<String>,
    carry: RunCarry,
    run_start: Instant,
}

/// The start over `io`: the job `job_id` as the file holds it now, to a plan or
/// to the reason it does not run. `w.current` is the job's id once it is
/// running, and cleared where the start is taken back.
pub fn plan(io: &mut dyn PreIo, w: &mut WatchState, job_id: &str) -> Pre {
    let mut alerts = Vec::new();
    match start(io, w, job_id, &mut alerts) {
        Ok(Some(p)) => Pre::Go(p),
        Ok(None) => Pre::NoGo { alerts },
        Err(why) => Pre::Caught(why),
    }
}

/// The start up to the `running` save: PowerShell's code before its `try`,
/// where a throw leaves no `ended` write.
fn start(
    io: &mut dyn PreIo,
    w: &mut WatchState,
    job_id: &str,
    alerts: &mut Vec<PreAlert>,
) -> Result<Option<Box<Plan>>, String> {
    let (fl, zone) = (io.flavour(), io.zone());
    let now = io.now();
    let Some(mut job) = io.find_job(job_id) else {
        return Ok(None);
    };
    if !eq_str(get(Some(&job), "state"), "queued") {
        return Ok(None);
    }
    let lane = lane(&job);
    let sends_continue = eq_str(get(Some(&job), "kind"), "continue")
        || eq_str(get(Some(&job), "retryAs"), "continue");
    io.new_chat_path(&mut job);
    io.held_title(&mut job);
    let fresh = runcarry::fresh_chat(&job);
    let claude = eq_str(get(Some(&job), "provider"), "claude");
    let seq = text(&job, "seq");
    let title = text(&job, "title");
    let path = text(&job, "path");
    if claude && (!fresh || sends_continue) {
        let exists = !fresh && has(&job, "path") && Path::new(&path).exists();
        let last = if exists { io.last_turn(&path)? } else { None };
        if !exists && has(&job, "auto") {
            let r = result("skipped", "the chat is gone");
            if io.complete_job(&mut job, "skipped", &r, "chat gone", true) {
                io.watch_log(&format!("#{seq} skipped: the chat is gone"));
            }
            return Ok(None);
        }
        if !exists {
            let r = result("failed", "the chat is gone - its transcript was deleted");
            if io.complete_job(&mut job, "failed", &r, "chat gone", true) {
                alerts.push(alert(
                    "failed",
                    format!("{title} {DOT} chat is gone"),
                    2,
                    false,
                ));
            }
            return Ok(None);
        }
        let stopped = last.as_ref().is_some_and(|l| l.limit || l.overloaded);
        let check_stop = eq_str(get(Some(&job), "kind"), "continue")
            || (eq_str(get(Some(&job), "retryAs"), "continue") && has(&job, "autoContinue"));
        if check_stop && last.is_some() && !stopped {
            let r = result(
                "skipped",
                "already continued - by you or by Claude's own auto-continue",
            );
            if io.complete_job(&mut job, "skipped", &r, "already continued", true) {
                io.watch_log(&format!("#{seq} skipped: already continued"));
            }
            return Ok(None);
        }
        let ru = text(&job, "restartUuid");
        let attempts = crate::jobs::ps_int(get(Some(&job), "attempts"), fl).unwrap_or(0);
        if !ru.is_empty()
            && attempts == 0
            && let Some(l) = &last
            && !l.uuid.is_empty()
            && !ieq(&l.uuid, &ru)
        {
            let r = result(
                "skipped",
                "already continued - the chat went on after the restart",
            );
            if io.complete_job(&mut job, "skipped", &r, "already continued", true) {
                io.watch_log(&format!(
                    "#{seq} skipped: already continued after the restart"
                ));
            }
            return Ok(None);
        }
    }
    if fresh && has(&job, "worktree") && io.reset_lost_worktree(&mut job)? {
        io.watch_log(&format!(
            "#{seq} its worktree folder was gone - its first try's is dropped, a new one is made"
        ));
    }
    let cwd = text(&job, "cwd");
    if !has(&job, "cwd") || !Path::new(&cwd).exists() {
        let mut why = format!("the chat's folder is gone: {cwd} - moved or renamed?");
        if let Some(to) = moved_to(io, &job, fl) {
            why.push_str(&format!(
                " The chat works in {to} now; queue it again there"
            ));
        }
        let r = result("failed", &why);
        if io.complete_job(&mut job, "failed", &r, "folder gone", true) {
            io.watch_log(&format!("#{seq} failed: {why}"));
            alerts.push(alert(
                "failed",
                format!("{title} {DOT} folder gone - moved or renamed? queue it again"),
                2,
                true,
            ));
        }
        return Ok(None);
    }
    let sid = text(&job, "sessionId");
    let hold = if claude && !fresh {
        io.show_hold(&sid, now)
    } else {
        None
    };
    if let Some(h) = hold {
        set_prop(&mut job, "deferUntil", json!(stamp_utc(h)));
        for f in ["deferWhy", "deferSince", "deferNote", "deferTries"] {
            set_prop(&mut job, f, Value::Null);
        }
        if io.save_job(&job, true) {
            io.watch_log(&format!("#{seq} held back: a window is showing that chat"));
        }
        return Ok(None);
    }
    let live = if claude && !fresh {
        io.live_sessions(&text(&job, "home"))?
    } else {
        Vec::new()
    };
    if io.auto_terminal(&job, &live) {
        let r = result("skipped", "the chat is open in a terminal - left to it");
        if io.complete_job(&mut job, "skipped", &r, "in a terminal", true) {
            io.watch_log(&format!("#{seq} skipped: the chat is open in a terminal"));
        }
        return Ok(None);
    }
    if let Some(h) = io.auto_hold(&job, &live, now) {
        set_prop(&mut job, "deferUntil", json!(stamp_utc(h)));
        set_prop(&mut job, "deferWhy", json!("vscode"));
        if io.save_job(&job, true) {
            io.watch_log(&format!(
                "#{seq} held: auto-continue waits until {} - the chat is open in VS Code",
                clock(h, zone)
            ));
        }
        return Ok(None);
    }
    let mut act = io.live_action(&job, &live, now);
    let mut into = if act.action == Act::Defer || act.beside {
        io.live_into(&job, &act).map(Way::Claude)
    } else {
        None
    };
    if into.is_some() {
        act.action = Act::Run;
        act.background = None;
        act.beside = false;
    }
    let mut judge = None;
    let mut defer_now = false;
    if matches!(act.action, Act::Stop | Act::Warn) {
        let j = io.judge_idle(&job, &act.live)?;
        defer_now = j.old == Old::Held;
        judge = Some(j);
    }
    if defer_now || act.action == Act::Defer {
        let wait = if defer_now {
            Wait::default()
        } else {
            wait_of(&act)
        };
        defer_job(io, &mut job, &wait, now, alerts)?;
        return Ok(None);
    }
    // An Antigravity session that has the chat open holds its presence lock;
    // a run into it would fight that session over the conversation. Looked at
    // again, as a busy chat is, before anything of the start is written. A
    // look that cannot tell is a run: the lock is a courtesy, not a wall.
    // While a hub runs, a chat of the sidebar's store goes through it, and
    // the lock is the sidebar's own: it is not looked at.
    // Deferred: DEFERRED.md "A sidebar chat's hold is not looked at while a hub runs"
    let hub = ieq(&text(&job, "provider"), "antigravity")
        && !fresh
        && agy_store(&text(&job, "path"))
            .filter(|s| app_data_dir(s).is_some())
            .is_some_and(|s| io.agy_hub(&s.home).is_some());
    if ieq(&text(&job, "provider"), "antigravity") && !fresh && !hub {
        let home = io.agy_home();
        let lock = agy_lock_path(&job, &home);
        let presence = io.agy_presence(&lock);
        if presence == Presence::Held {
            into = match io.agy_terminal(&job) {
                Some(port) => Some(Way::Server(port)),
                None => io
                    .hook_live(&job, Tool::Antigravity)
                    .then_some(Way::Hook(Tool::Antigravity)),
            };
        }
        match presence {
            Presence::Held if into.is_some() => {}
            Presence::Held => {
                let why = Cli::Antigravity.held_why();
                let already = eq_str(get(Some(&job), "deferWhy"), why);
                let wait = Wait {
                    why: Some(why.into()),
                    ..Wait::default()
                };
                let gave_up = defer_job(io, &mut job, &wait, now, alerts)?;
                // said once, as the hold begins - not at each look after,
                // and not when the 24 h mark (counted from an earlier wait)
                // gave it up
                if !already && !gave_up {
                    alerts.push(alert(
                        "waiting",
                        format!(
                            "{title} {DOT} open in another Antigravity session - close it there; chatq tries again"
                        ),
                        0,
                        false,
                    ));
                }
                return Ok(None);
            }
            Presence::Unsure => io.watch_log(&format!(
                "#{seq} could not tell whether an Antigravity session holds the chat ({lock}) - running it"
            )),
            Presence::Free => {}
        }
    }
    // A Copilot CLI that has the chat open leaves its lock in the chat's
    // folder, and refuses a second process: the job waits, nothing written.
    if ieq(&text(&job, "provider"), "copilotcli") && !fresh {
        let home = io.copilot_home();
        let held = io.copilot_held(&copilot_dir(&job, &home));
        if held && io.hook_live(&job, Tool::Copilot) {
            into = Some(Way::Hook(Tool::Copilot));
        } else if held {
            let why = Cli::CopilotCli.held_why();
            let already = eq_str(get(Some(&job), "deferWhy"), why);
            let wait = Wait {
                why: Some(why.into()),
                ..Wait::default()
            };
            let gave_up = defer_job(io, &mut job, &wait, now, alerts)?;
            if !already && !gave_up {
                alerts.push(alert(
                    "waiting",
                    format!(
                        "{title} {DOT} the chat is open in Copilot CLI - close it there; chatq tries again"
                    ),
                    0,
                    false,
                ));
            }
            return Ok(None);
        }
    }
    // A Codex chat at work, in the sidebar or a terminal. One that takes
    // nothing goes as it did: the sidebar queues it behind the turn, and a
    // terminal's is tried again later.
    if ieq(&text(&job, "provider"), "codex") && !fresh && io.hook_live(&job, Tool::Codex) {
        into = Some(Way::Hook(Tool::Codex));
    }
    let was_live = matches!(act.action, Act::Stop | Act::Warn);
    if act.beside {
        let since = if prelive::from_phone(&job) {
            "still runs in the chat, not waited for by a prompt from the phone".to_string()
        } else {
            format!(
                "has run in the chat for {} min",
                runstate::SHELL_WAIT_MINUTES
            )
        };
        io.watch_log(&format!(
            "#{seq} a background command {since} - running beside it, its tab left open"
        ));
    }
    let again = io.find_job(job_id);
    if !again.is_some_and(|a| eq_str(get(Some(&a), "state"), "queued")) {
        return Ok(None);
    }
    if has(&job, "behindAsk") {
        let why = "the question it was sent behind was answered at the PC - send it still?";
        set_prop(&mut job, "behindAsk", Value::Null);
        let r = json!({"kind": "needs-input", "reason": why, "behindAsk": true});
        if io.complete_job(&mut job, "needs-input", &r, why, true) {
            alerts.push(alert(
                "needs input",
                format!("{title} {DOT} {why}"),
                2,
                false,
            ));
            io.watch_log(&format!("#{seq} needs input: {why}"));
        }
        return Ok(None);
    }
    let mut files = Vec::new();
    let prompt;
    if sends_continue {
        let cp = io.continue_prompt(&job);
        prompt = cp.text;
        if let Some(at) = cp.note_at {
            io.watch_log(&format!(
                "#{seq} continue quotes its checkpoint note from {at}"
            ));
        }
    } else {
        for x in io.sync_attachments(&job) {
            io.watch_log(&format!("#{seq} could not take in {x} - sent without it"));
        }
        prompt = io.read_prompt(&job).unwrap_or_default();
        files = io.attachments(&job);
    }
    if prompt.is_empty() {
        let r = result("failed", "the prompt file is empty or gone");
        io.complete_job(&mut job, "failed", &r, "empty prompt", true);
        return Ok(None);
    }
    if fresh && has(&job, "worktree") {
        let wt = io.initialize_worktree(&mut job)?;
        if let Some(e) = wt.error {
            let why = format!("could not make its worktree: {e}");
            let r = result("failed", &why);
            if io.complete_job(&mut job, "failed", &r, "worktree", true) {
                io.watch_log(&format!("#{seq} failed: {why}"));
                alerts.push(alert(
                    "failed",
                    format!("{title} {DOT} could not make its worktree"),
                    2,
                    false,
                ));
            }
            return Ok(None);
        }
        io.watch_log(&format!(
            "#{seq} worktree {}: {} at {}",
            if wt.made { "made" } else { "reused" },
            wt.branch.unwrap_or_default(),
            wt.path.unwrap_or_default()
        ));
    }
    // the chat's own process has its settings
    let carry = if into.is_some() {
        RunCarry::default()
    } else {
        io.run_carry(&job)
    };
    let cancel = PathBuf::from(join(&io.paths().queue, &format!("{job_id}.cancel")));
    let _ = std::fs::remove_file(&cancel);
    let was = Was::of(&job, fl);
    let attempts = was.attempts + 1;
    let stamp = stamp_utc(io.now());
    set_prop(&mut job, "startedAt", json!(stamp));
    set_prop(&mut job, "attempts", json!(attempts));
    let pid = io.runner_pid();
    set_prop(&mut job, "runnerPid", json!(pid));
    for f in ["deferUntil", "deferredSince", "retryAt"] {
        set_prop(&mut job, f, Value::Null);
    }
    for f in ["deferWhy", "deferSince", "deferNote", "deferTries"] {
        set_prop(&mut job, f, Value::Null);
    }
    set_prop(
        &mut job,
        "ultracode",
        if carry.ultracode {
            json!(true)
        } else {
            Value::Null
        },
    );
    set_prop(
        &mut job,
        "effort",
        match carry.effort.as_deref() {
            Some(e) if !e.is_empty() => json!(e),
            _ => Value::Null,
        },
    );
    set_prop(&mut job, "state", json!("running"));
    if !io.save_job(&job, true) {
        io.watch_log(&format!("#{seq} removed as it was about to run - not sent"));
        return Ok(None);
    }
    w.current = Some(job_id.to_string());
    let run_start = io.now();
    let mut run = Run::default();
    if let Some(j) = &judge {
        run.host_pids = j.host_pids.iter().copied().filter(|p| *p != 0).collect();
        run.old_process = j.old.word().to_string();
    }
    let mut p = Pend {
        job,
        was,
        cancel,
        lane,
        sends_continue,
        fresh,
        act,
        was_live,
        into,
        judge,
        prompt,
        files,
        carry,
        run_start,
    };
    // PowerShell's `try` opens here: whatever ends the start from now on,
    // but handing the plan back, writes `ended` on the way out
    let end = going(io, w, &mut p, &mut run, alerts);
    match end {
        Ok(Some(plan)) => Ok(Some(plan)),
        Ok(None) => {
            io.write_ended(&p.job, &run);
            Ok(None)
        }
        Err(e) => {
            io.write_ended(&p.job, &run);
            Err(e)
        }
    }
}

/// The start from its `running` save to the plan: the handover, the idle
/// stop, the permit and the launch.
fn going(
    io: &mut dyn PreIo,
    w: &mut WatchState,
    p: &mut Pend,
    run: &mut Run,
    alerts: &mut Vec<PreAlert>,
) -> Result<Option<Box<Plan>>, String> {
    let job_id = text(&p.job, "id");
    let seq = text(&p.job, "seq");
    let cfg = io.config();
    run.away = Some(io.user_away(&cfg)?);
    let mut left = false;
    let mut live_now = p.act.live.clone();
    let judged_live = p.judge.as_ref().is_some_and(|j| j.old == Old::Live);
    let mut stale = false;
    if p.was_live
        && !p.act.beside
        && judged_live
        && !run.host_pids.is_empty()
        && handover::on(&cfg, io.handover_off())
    {
        let hand = io.handover(&p.job, &p.act.live, run)?;
        if cancelled(io, w, &p.cancel, &mut p.job, &p.was) {
            return Ok(None);
        }
        let (back, beside, live) = match hand {
            Handed::InUse { turn, .. } => (
                Some(Wait {
                    why: Some(if turn { "turn" } else { "in-use" }.into()),
                    ..Wait::default()
                }),
                None,
                None,
            ),
            Handed::Defer { act, .. } => (Some(wait_of(&act)), None, None),
            Handed::Left { live, .. } => {
                left = true;
                (None, None, live)
            }
            Handed::Beside { beside, live, .. } => (None, Some(beside), Some(live)),
        };
        if let Some(wait) = back {
            runstate::undo_start(&mut p.job, &p.was);
            w.current = None;
            let now = io.now();
            defer_job(io, &mut p.job, &wait, now, alerts)?;
            return Ok(None);
        }
        run.beside = beside;
        if let Some(l) = live {
            live_now = l;
        }
    } else if p.was_live && !run.host_pids.is_empty() {
        run.beside = Some(if p.act.beside {
            "background".to_string()
        } else {
            "unsure".to_string()
        });
    }
    if p.act.action == Act::Stop && !left && !p.act.beside {
        let stop = io.stop_idle(&p.job, &live_now)?;
        if cancelled(io, w, &p.cancel, &mut p.job, &p.was) {
            return Ok(None);
        }
        if stop.old == Old::Held {
            runstate::undo_start(&mut p.job, &p.was);
            w.current = None;
            let now = io.now();
            defer_job(io, &mut p.job, &Wait::default(), now, alerts)?;
            return Ok(None);
        }
        if !stop.stopped.is_empty() {
            let pids: Vec<String> = stop.stopped.iter().map(i32::to_string).collect();
            io.watch_log(&format!(
                "#{seq} stopped idle chat process {}",
                pids.join(",")
            ));
        }
        if matches!(stop.old, Old::Other | Old::Kept) {
            stale = true;
            io.watch_log(&format!(
                "#{seq} idle chat process left running ({})",
                stop.old.word()
            ));
        } else if matches!(stop.old, Old::Ended | Old::None) {
            run.beside = None;
        }
    } else if p.was_live && !left {
        stale = true;
    }
    if cancelled(io, w, &p.cancel, &mut p.job, &p.was) {
        return Ok(None);
    }
    let keep_out = if !p.was_live || left {
        String::new()
    } else if run.old_process == "other" {
        format!(" {DOT} open in a terminal too: do not type there until done")
    } else {
        format!(" {DOT} open in VS Code: do not type in it until done")
    };
    // what the history, the log and the console say of the run's carry
    let carry_say = runcarry::carry_words(&p.job);
    let ultra_say = if carry_say.is_empty() {
        String::new()
    } else {
        let them = if p.carry.ultracode && p.carry.effort.as_deref().is_some_and(|e| !e.is_empty())
        {
            "them"
        } else {
            "it"
        };
        format!(" - {carry_say}, as the chat had {them}")
    };
    let held = p.carry.ultracode_held.clone().unwrap_or_default();
    let held_why = runcarry::held_words(&p.carry);
    let held_say = if held.is_empty() {
        String::new()
    } else {
        format!(" - Ultracode left off ({held_why})")
    };
    let beside_say = if p.into.is_some() {
        " - sent into the open chat"
    } else if p.act.beside {
        " - beside a background command of the chat's, left running"
    } else {
        ""
    };
    let attempts = text(&p.job, "attempts");
    io.set_job_state(
        &mut p.job,
        "running",
        &format!("attempt {attempts}{ultra_say}{held_say}{beside_say}"),
        false,
    );
    io.save_state(w);
    io.board();
    let title = text(&p.job, "title");
    io.watch_log(&format!("#{seq} running: {title}{ultra_say}"));
    if p.into.is_some() {
        io.watch_log(&format!("#{seq} the chat is open - sent into it"));
    }
    let by = p.carry.held_by.clone().unwrap_or_default();
    if !held.is_empty() && (ieq(&by, "deny") || ieq(&by, "ask")) {
        io.watch_log(&format!(
            "#{seq} Ultracode left off: the chat had it, but {held_why}, and no one can answer a run"
        ));
    } else if ieq(&held, "plan") {
        io.watch_log(&format!(
            "#{seq} Ultracode left off: the chat had it, but {held_why}"
        ));
    } else if !held.is_empty() {
        io.watch_log(&format!(
            "#{seq} Ultracode left off: the chat had it, but {held} mode would ask before each Workflow, and no one can answer a run"
        ));
    } else if ieq(&by, "allow") {
        io.watch_log(&format!(
            "#{seq} Ultracode carried in {} mode: the {} settings allow Workflow",
            permitrun::mode(&p.job),
            p.carry.rule_in.clone().unwrap_or_default()
        ));
    }
    io.write_run_state(&p.job, Phase::Running, run);
    // the open chat asks its own window
    let ready = if p.into.is_some() {
        Ok(false)
    } else {
        io.permit_ready(&p.job)
    };
    let permit = match ready.and_then(|ok| {
        if ok {
            io.new_permit_run(&mut p.job).map(Some)
        } else {
            Ok(None)
        }
    }) {
        Ok(r) => r,
        Err(e) => {
            io.watch_log(&format!(
                "#{seq} permit: {e} - the run denies prompts as before"
            ));
            None
        }
    };
    let run_len = if p.carry.ultracode || p.carry.effort.as_deref().is_some_and(|e| !e.is_empty()) {
        // `[int64][FileInfo]::new($path).Length`: an empty path throws in the
        // constructor (none), but a file that is not there makes `Length`
        // throw, which a property read swallows as `$null`: 0
        let path = text(&p.job, "path");
        if path.is_empty() {
            None
        } else {
            Some(
                std::fs::metadata(&path)
                    .ok()
                    .filter(|m| m.is_file())
                    .and_then(|m| i64::try_from(m.len()).ok())
                    .unwrap_or(0),
            )
        }
    } else {
        None
    };
    let launch = match p.into {
        Some(way) => io.live_launch(&p.job, &p.prompt, &p.files, way)?,
        None => io.new_run_launch(&p.job, &p.prompt, &p.files, permit.as_ref(), &p.carry)?,
    };
    let what = if p.sends_continue {
        if has(&p.job, "auto") {
            "auto-continue".to_string()
        } else {
            "continue".to_string()
        }
    } else {
        // Antigravity's prompt rides in its argv with an empty stdin, so the
        // prompt is what it was sent (its attachment footer is not in the
        // first line)
        let sent = String::from_utf8_lossy(&launch.stdin);
        let sent = if sent.is_empty() {
            p.prompt.as_str()
        } else {
            &sent
        };
        prompt_stats(sent).first
    };
    let units: Vec<u16> = what.encode_utf16().collect();
    let what = if units.len() > 80 {
        format!("{}{ELLIPSIS}", String::from_utf16_lossy(&units[..80]))
    } else {
        what
    };
    let provider = Cli::of(&text(&p.job, "provider"));
    Ok(Some(Box::new(Plan {
        id: job_id,
        seq,
        title,
        lane: p.lane.clone(),
        provider,
        job: p.job.clone(),
        launch,
        permit: permit.as_ref().map(PermitPlan::from),
        cancel: p.cancel.clone(),
        started: Started { keep_out, what },
        kept: Kept {
            sends_continue: p.sends_continue,
            fresh: p.fresh,
            act: KeptAct {
                action: p.act.action,
                beside: p.act.beside.then(|| "background".to_string()),
            },
            was_live: p.was_live,
            stale,
            into: p.into.is_some(),
            run: run.clone(),
            run_start: p.run_start,
            run_len,
            prompt: p.prompt.clone(),
            carry: p.carry.clone(),
            was: p.was.clone(),
        },
    })))
}

#[cfg(test)]
mod server_tests {
    use super::*;

    /// A terminal chat's server is the one of the process that holds its lock.
    #[test]
    fn a_terminal_chats_server_is_its_lock_holders() {
        let d = std::env::temp_dir().join(format!("core-agy-server-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let home = |leaf: &str| {
            let h = d.join(leaf);
            std::fs::create_dir_all(h.join("daemon")).unwrap();
            h.to_string_lossy().into_owned()
        };
        let put = |home: &str, name: &str, kind: &str, pid: u32, port: u32| {
            let f = json!({"subclientType": kind, "pid": pid, "httpPort": port, "csrfToken": "t"});
            std::fs::write(Path::new(home).join("daemon").join(name), f.to_string()).unwrap();
        };
        let cli = home("antigravity-cli");
        put(&cli, "cli_1.json", "cli", 11, 1);
        put(&cli, "cli_2.json", "cli", 22, 2);
        put(&cli, "hub_3.json", "hub", 22, 3);
        let of = |home: &str, held: &[u32], start: Option<u64>| {
            let store = AgyStore {
                home: home.into(),
                id: "c1".into(),
            };
            let held = held.to_vec();
            let holders = move |p: &Path| {
                assert!(p.ends_with("presence/c1.lock"), "{}", p.display());
                held.clone()
            };
            agy_server(&store, &holders, &|_| start).map(|(h, f)| (h.port, f))
        };
        let (port, file) = of(&cli, &[7, 22], Some(1)).unwrap();
        assert_eq!(port, 2);
        assert!(file.ends_with("cli_2.json"));
        assert_eq!(of(&cli, &[], Some(1)), None, "nobody has it");
        assert_eq!(of(&cli, &[7], Some(1)), None, "one with no server");
        assert_eq!(of(&cli, &[22], None), None, "one that is gone");
        assert_eq!(of(&cli, &[22], Some(u64::MAX)), None, "its pid's next");
        // a sidebar's chat is its hub's, whoever holds the lock
        let side = home("antigravity");
        put(&side, "hub_4.json", "hub", 5, 4);
        put(&side, "cli_6.json", "cli", 5, 6);
        assert_eq!(of(&side, &[], Some(1)).unwrap().0, 4);
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod copilot_tests {
    use super::*;
    use crate::live::types::Proc;

    #[test]
    fn a_chat_is_held_only_by_a_live_copilot_or_node_of_its_lock() {
        let d = std::env::temp_dir().join(format!("core-copilot-held-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("inuse.9824.lock"), "9824\n").unwrap();
        std::fs::write(d.join("inuse.9824.hold"), "").unwrap();
        let dir = d.to_string_lossy().into_owned();
        let p = |pid, name: &str| Proc {
            pid,
            parent: 1,
            name: name.into(),
            created: None,
        };
        assert!(copilot_holder(&dir, &[p(9824, "copilot")]));
        assert!(copilot_holder(&dir, &[p(9824, "node")]));
        // a pid handed to another program since, and a pid that is gone
        assert!(!copilot_holder(&dir, &[p(9824, "chrome")]));
        assert!(!copilot_holder(&dir, &[p(1, "copilot")]));
        let _ = std::fs::remove_dir_all(&d);

        let job = json!({"sessionId": "s1", "path": "C:/h/session-state/s1/events.jsonl"});
        assert_eq!(copilot_dir(&job, "H"), "C:/h/session-state/s1");
        let job = json!({"sessionId": "s1"});
        assert_eq!(
            copilot_dir(&job, "H"),
            join(&join("H", "session-state"), "s1")
        );
    }
}
