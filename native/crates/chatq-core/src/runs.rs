//! Runs: a long command (a build, a test run) that outlives the chat that
//! started it. Everything decided about one lives here as a pure function,
//! and chatqd only starts processes and does the I/O: the record on disk, its
//! shown state, a ref's meaning, the log's summary, a stop, and (in [cli] and
//! [text]) the arguments and every line printed.
//!
//! The store is `data/runs/<id>.json` (the record), `.log` (the command's
//! stdout and stderr, written by the command itself), `.lock` (held by the
//! supervisor, `chatqd run held`, while it lives) and `.stop` (who asked it
//! to end), plus `data/runs.lock` for the moments a run takes its number or a
//! second writer must be kept out.
//!
//! One writer: [create] writes `starting` under runs.lock; after that only
//! the supervisor writes the record, while it holds `<id>.lock`. The two
//! exceptions are an ask (no supervisor exists yet: [go], [refuse]) and a stop
//! of a run whose supervisor is gone ([stop]), both under runs.lock, the
//! second also holding `<id>.lock` itself so a supervisor that still finishes
//! cannot write at the same time.
//!
//! The supervisor counts as alive while it holds `<id>.lock` (never a pid
//! file). `lost` is computed when a record is read, in [view], and never
//! written: a record saying `running` with no supervisor and no command left
//! has no exit code to give.

pub mod cli;
pub mod ops;
pub mod text;

use crate::fsx;
use crate::live::procs;
use crate::live::types::Proc;
use crate::paths::Paths;
use crate::runenv::{self, System};
use crate::time::{Flavour, Instant, Zone, parse_stamp, stamp_utc};
use chrono::{Datelike, Timelike};
use cli::Refusal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cell::OnceCell;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// `schema` of the records written now.
pub const SCHEMA: u32 = 1;
/// An ask nobody answered in this long is `refused`.
pub const ASK_EXPIRES_SECS: i64 = 10 * 60;
/// At most this many `asked` records are open at once.
pub const ASKS_MAX: usize = 5;
/// A run created this recently has no supervisor yet: still `starting`, not
/// `lost`.
pub const START_GRACE_SECS: i64 = 15;
/// Ended runs kept by [prune].
pub const KEEP_ENDED: usize = 20;
/// Ended logs beyond this many bytes in all are removed, oldest first.
pub const LOG_BYTES_MAX: u64 = 200 * 1024 * 1024;
/// How far a command's start may differ from the recorded one for it to be
/// the same process: 30 s, in FILETIME ticks.
pub const START_TOLERANCE_TICKS: u64 = 30 * 10_000_000;
/// The log is read in chunks this big.
pub const CHUNK: usize = 64 * 1024;
/// A line of the summary and of a tail is cut to this many characters.
pub const LAST_LINE_CHARS: usize = 200;
pub const TAIL_LINE_CHARS: usize = 500;
/// A tail holds fewer characters than this in all.
pub const TAIL_CHARS_MAX: usize = 50_000;
/// A name is cut to this many characters.
pub const NAME_CHARS: usize = 60;

/// A run's state. All but `Lost` are stored; `Lost` is only ever shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Asked by MCP and not answered yet
    Asked,
    #[default]
    Starting,
    Running,
    /// Exit 0
    Done,
    /// Exit not 0, or it did not start
    Failed,
    Stopped,
    /// Asked and refused, or not answered in time
    Refused,
    /// No exit code was recorded
    Lost,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::Asked => "asked",
            State::Starting => "starting",
            State::Running => "running",
            State::Done => "done",
            State::Failed => "failed",
            State::Stopped => "stopped",
            State::Refused => "refused",
            State::Lost => "lost",
        }
    }

    /// Open runs hold a seq: not yet ended.
    pub fn is_open(self) -> bool {
        matches!(self, State::Asked | State::Starting | State::Running)
    }
}

/// Who started a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    #[default]
    Cli,
    Mcp,
    Overlay,
}

impl By {
    pub fn word(self) -> &'static str {
        match self {
            By::Cli => "cli",
            By::Mcp => "mcp",
            By::Overlay => "overlay",
        }
    }
}

/// `data/runs/<id>.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Record {
    pub schema: u32,
    pub id: String,
    /// The lowest number no open run has; reused once its run is over
    pub seq: i64,
    pub name: String,
    /// As typed, one line
    pub command: String,
    pub cwd: String,
    pub by: By,
    pub state: State,
    /// The command's process, written before it is resumed
    pub pid: Option<u32>,
    /// Its creation FILETIME
    pub pid_start: Option<u64>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub exit: Option<i64>,
    /// Counts and last line of the log, written at the end
    pub ok: Option<u64>,
    pub fail: Option<u64>,
    pub last_line: Option<String>,
    /// Whether the supervisor got out of its session's job object
    pub breakaway: Option<bool>,
    /// An ask's hash of `cwd` and `command`
    pub ask_hash: Option<String>,
}

/// How a run ended, for [Record::finish].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    Exit(i64),
    Stopped,
    /// The command never ran, and why
    NotStarted(String),
}

impl Record {
    pub fn started(&self) -> Option<Instant> {
        parse_stamp(&self.started_at, Flavour::Core)
    }

    pub fn ended(&self) -> Option<Instant> {
        parse_stamp(self.ended_at.as_deref()?, Flavour::Core)
    }

    /// The final record: state, exit, `endedAt` and the log's totals, which
    /// alerts and ended rows read instead of the log.
    pub fn finish(&mut self, how: Ending, now: Instant, s: &Summary) {
        self.ended_at = Some(stamp_utc(now));
        match how {
            Ending::Exit(code) => {
                self.state = if code == 0 {
                    State::Done
                } else {
                    State::Failed
                };
                self.exit = Some(code);
            }
            Ending::Stopped => self.state = State::Stopped,
            Ending::NotStarted(why) => {
                self.state = State::Failed;
                self.last_line = Some(cut(&why, LAST_LINE_CHARS));
                return;
            }
        }
        self.ok = Some(s.ok);
        self.fail = Some(s.fail);
        self.last_line = Some(s.last_line.clone());
    }
}

/// A record as shown now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub state: State,
    /// Running, but its supervisor is gone, so no exit code will be recorded
    pub unwatched: bool,
}

/// The start test of a Claude process: a start that is unknown on either side
/// passes, as everywhere here; else the two agree to within
/// [START_TOLERANCE_TICKS].
pub fn start_matches(recorded: Option<u64>, actual: Option<u64>) -> bool {
    match (recorded, actual) {
        (Some(a), Some(b)) => a.abs_diff(b) <= START_TOLERANCE_TICKS,
        _ => true,
    }
}

/// A record's shown state (decisions 6 and 8). `lock_held` is whether
/// `<id>.lock` is held; `child_alive(pid, pidStart)` is asked only when the
/// lock is free and the record says there is a command.
pub fn view(
    rec: &Record,
    now: Instant,
    lock_held: bool,
    child_alive: impl FnOnce(u32, Option<u64>) -> bool,
) -> View {
    let shown = |state, unwatched| View { state, unwatched };
    let age = rec.started().map(|t| (now - t).num_seconds());
    match rec.state {
        State::Asked => match age {
            Some(a) if a > ASK_EXPIRES_SECS => shown(State::Refused, false),
            _ => shown(State::Asked, false),
        },
        State::Starting | State::Running if lock_held => shown(rec.state, false),
        State::Starting | State::Running => match rec.pid {
            // no supervisor and no command to wait for: a run just created
            // is waiting for its supervisor, any other has no exit code
            None if rec.state == State::Starting && age.is_some_and(|a| a <= START_GRACE_SECS) => {
                shown(State::Starting, false)
            }
            None => shown(State::Lost, false),
            Some(pid) if child_alive(pid, rec.pid_start) => shown(State::Running, true),
            Some(_) => shown(State::Lost, false),
        },
        s => shown(s, false),
    }
}

/// One process snapshot per pass at most, taken when a run first needs it.
#[derive(Default)]
pub struct Procs(OnceCell<Option<Vec<Proc>>>);

impl Procs {
    pub fn new() -> Procs {
        Procs::default()
    }

    /// Is this pid there with the recorded start. A snapshot that failed
    /// finds nothing lost.
    pub fn alive(&self, pid: u32, pid_start: Option<u64>) -> bool {
        let list = self.0.get_or_init(procs::snapshot);
        match list {
            None => true,
            Some(l) => {
                l.iter().any(|p| p.pid == pid) && start_matches(pid_start, procs::start_of(pid))
            }
        }
    }
}

/// A record with what it shows now.
#[derive(Clone, Debug)]
pub struct Row {
    pub rec: Record,
    pub view: View,
    /// `<id>.lock` is held: a supervisor lives
    pub locked: bool,
}

impl Row {
    pub fn state(&self) -> State {
        self.view.state
    }

    pub fn open(&self) -> bool {
        self.view.state.is_open()
    }

    /// Nothing more will be recorded: ended, lost, or running unwatched.
    pub fn finished(&self) -> bool {
        !self.open() || self.view.unwatched
    }

    /// Seconds it has run: to `endedAt`, or to now while it goes. None for a
    /// run whose end is not known.
    pub fn elapsed_secs(&self, now: Instant) -> Option<i64> {
        let start = self.rec.started()?;
        let end = match self.view.state {
            State::Asked | State::Starting | State::Running => now,
            State::Lost | State::Refused => self.rec.ended()?,
            _ => self.rec.ended().unwrap_or(now),
        };
        Some((end - start).num_seconds().max(0))
    }
}

pub fn record_path(p: &Paths, id: &str) -> PathBuf {
    p.runs_dir().join(format!("{id}.json"))
}
pub fn log_path(p: &Paths, id: &str) -> PathBuf {
    p.runs_dir().join(format!("{id}.log"))
}
pub fn lock_path(p: &Paths, id: &str) -> PathBuf {
    p.runs_dir().join(format!("{id}.lock"))
}
pub fn stop_path(p: &Paths, id: &str) -> PathBuf {
    p.runs_dir().join(format!("{id}.stop"))
}

/// `yyyyMMdd-HHmmss-xxxx`, lower-case hex.
pub fn is_id(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 20
        && b[..8].iter().all(u8::is_ascii_digit)
        && b[8] == b'-'
        && b[9..15].iter().all(u8::is_ascii_digit)
        && b[15] == b'-'
        && b[16..]
            .iter()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
}

/// An id: the local time of `now`, then 4 hex digits of `salt`.
pub fn new_id(now: Instant, zone: Zone, salt: u16) -> String {
    let w = zone.wall(now);
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}-{salt:04x}",
        w.year(),
        w.month(),
        w.day(),
        w.hour(),
        w.minute(),
        w.second()
    )
}

/// The record `<id>.json`, None when there is none or it does not read.
pub fn read(p: &Paths, id: &str) -> Option<Record> {
    if !is_id(id) {
        return None;
    }
    let v = fsx::read_json(&record_path(p, id), Flavour::Core)?;
    serde_json::from_value(v)
        .ok()
        .filter(|r: &Record| r.id == id)
}

/// [read], tried again for up to ~0.5 s. [write] swaps the file in with
/// ReplaceFileW, which on Windows is not atomic towards a reader: for an
/// instant the record is missing or locked, so a stop racing a supervisor's
/// final write read None and refused with NoRun for a run that exists.
fn read_settled(p: &Paths, id: &str) -> Option<Record> {
    for _ in 0..25 {
        if let Some(r) = read(p, id) {
            return Some(r);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    read(p, id)
}

/// Writes a record, atomically.
pub fn write(p: &Paths, rec: &Record) -> io::Result<()> {
    let text = serde_json::to_string_pretty(rec).map_err(io::Error::other)?;
    fsx::save_text(&record_path(p, &rec.id), &text)
}

/// Every record that reads, newest first.
pub fn read_all(p: &Paths) -> Vec<Record> {
    let Ok(rd) = fs::read_dir(p.runs_dir()) else {
        return Vec::new();
    };
    let mut all: Vec<Record> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            read(p, name.strip_suffix(".json")?)
        })
        .collect();
    all.sort_by(|a, b| (&b.started_at, &b.id).cmp(&(&a.started_at, &a.id)));
    all
}

/// Every run with its shown state, newest first.
pub fn load(p: &Paths, now: Instant, procs: &Procs) -> Vec<Row> {
    read_all(p)
        .into_iter()
        .map(|rec| {
            let locked = fsx::lock_held(&lock_path(p, &rec.id));
            let view = view(&rec, now, locked, |pid, st| procs.alive(pid, st));
            Row { rec, view, locked }
        })
        .collect()
}

/// A ref's run (decision 7): an id; a seq, of an open run only (it is
/// reused); else a name, the newest run with it. A leading `#` is the
/// listing's. `rows` newest first, as [load] gives them.
pub fn find<'a>(rows: &'a [Row], r: &str) -> Option<&'a Row> {
    let r = r.trim().trim_start_matches('#');
    if r.is_empty() {
        return None;
    }
    if is_id(r) {
        return rows.iter().find(|x| x.rec.id == r);
    }
    if r.bytes().all(|c| c.is_ascii_digit())
        && let Ok(n) = r.parse::<i64>()
        && let Some(x) = rows.iter().find(|x| x.open() && x.rec.seq == n)
    {
        return Some(x);
    }
    rows.iter().find(|x| x.rec.name.eq_ignore_ascii_case(r))
}

/// What a tab completion offers for a word: the open runs' seqs, then every
/// id, then each name once, those that start with the word (any case).
pub fn complete(rows: &[Row], word: &str) -> Vec<String> {
    let w = word.trim().trim_start_matches('#').to_lowercase();
    let mut out: Vec<String> = Vec::new();
    let mut add = |s: String| {
        if s.to_lowercase().starts_with(&w) && !out.contains(&s) {
            out.push(s);
        }
    };
    for r in rows.iter().filter(|r| r.open()) {
        add(r.rec.seq.to_string());
    }
    for r in rows {
        add(r.rec.id.clone());
    }
    for r in rows {
        add(r.rec.name.clone());
    }
    out
}

/// A name as shown anywhere: control and bidirectional-control characters
/// out, trimmed, [NAME_CHARS] long.
pub fn clean_name(s: &str) -> String {
    let t: String = s
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(*c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    t.trim().chars().take(NAME_CHARS).collect()
}

/// A run's name when none was given: the command's program, without its
/// folder and extension; `run` if there is none.
pub fn default_name(command: &str) -> String {
    let c = command.trim_start();
    let first = match c.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or(""),
        None => c.split_whitespace().next().unwrap_or(""),
    };
    let base = first.rsplit(['\\', '/']).next().unwrap_or("");
    let stem = base.rsplit_once('.').map_or(base, |(s, _)| s);
    let name = clean_name(if stem.is_empty() { base } else { stem });
    if name.is_empty() { "run".into() } else { name }
}

/// SHA-256 of `cwd`, a NUL and `command`, in hex: what an ask is held to when
/// it is answered.
pub fn ask_hash(cwd: &str, command: &str) -> String {
    Sha256::digest(format!("{cwd}\0{command}").as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A run to create.
pub struct NewRun<'a> {
    pub command: &'a str,
    pub name: Option<&'a str>,
    pub cwd: &'a str,
    pub by: By,
    /// An ask: nothing starts until [go]
    pub ask: bool,
}

/// What a start is refused for before anything is written: no command, more
/// than one line, a cwd in chatq's data folder.
pub fn check_start(command: &str, cwd: &str, data: &Path) -> Result<(), Refusal> {
    if command.trim().is_empty() {
        return Err(Refusal::Usage);
    }
    if command.contains(['\r', '\n']) {
        return Err(Refusal::OneLine);
    }
    if !cwd.is_empty() && crate::permit::path_under(cwd, data) {
        return Err(Refusal::CwdInData);
    }
    Ok(())
}

/// The record of a new run, `starting` (or `asked`), under runs.lock: its
/// seq is the lowest number no open run has. Old runs are pruned too.
pub fn create(
    p: &Paths,
    n: &NewRun,
    now: Instant,
    zone: Zone,
    procs: &Procs,
) -> Result<Record, Refusal> {
    if !cfg!(windows) {
        return Err(Refusal::WindowsOnly);
    }
    check_start(n.command, n.cwd, Path::new(&p.data))?;
    let _lock = fsx::lock_for(&p.runs_lock(), Duration::from_secs(5)).ok_or(Refusal::Busy)?;
    let rows = load(p, now, procs);
    if n.ask && rows.iter().filter(|r| r.state() == State::Asked).count() >= ASKS_MAX {
        return Err(Refusal::TooManyAsks);
    }
    let seq = (1..)
        .find(|s| !rows.iter().any(|r| r.open() && r.rec.seq == *s))
        .unwrap_or(1);
    let id = loop {
        use std::hash::{BuildHasher, RandomState};
        let salt = RandomState::new().hash_one(now.timestamp_nanos_opt()) as u16;
        let id = new_id(now, zone, salt);
        if !record_path(p, &id).exists() {
            break id;
        }
    };
    let name = n.name.map(clean_name).filter(|s| !s.is_empty());
    let rec = Record {
        schema: SCHEMA,
        id,
        seq,
        name: name.unwrap_or_else(|| default_name(n.command)),
        command: n.command.to_string(),
        cwd: n.cwd.to_string(),
        by: n.by,
        state: if n.ask { State::Asked } else { State::Starting },
        started_at: stamp_utc(now),
        ask_hash: n.ask.then(|| ask_hash(n.cwd, n.command)),
        ..Record::default()
    };
    write(p, &rec).map_err(|_| Refusal::Busy)?;
    prune(p, &rows);
    Ok(rec)
}

/// An ask answered yes: `starting`, from now, for the caller to launch its
/// supervisor. Refused when the ask changed since it was made (its hash).
pub fn go(p: &Paths, id: &str, now: Instant, procs: &Procs) -> Result<Record, Refusal> {
    let _lock = fsx::lock_for(&p.runs_lock(), Duration::from_secs(5)).ok_or(Refusal::Busy)?;
    let mut rec = read(p, id).ok_or_else(|| Refusal::NoRun(id.into()))?;
    let v = view(&rec, now, false, |pid, st| procs.alive(pid, st));
    if v.state != State::Asked {
        return Err(Refusal::NotAsked {
            seq: rec.seq,
            state: v.state,
        });
    }
    if rec.ask_hash.as_deref() != Some(&ask_hash(&rec.cwd, &rec.command)) {
        rec.finish(
            Ending::NotStarted("the ask was changed".into()),
            now,
            &Summary::default(),
        );
        rec.state = State::Refused;
        write(p, &rec).map_err(|_| Refusal::Busy)?;
        return Err(Refusal::AskChanged);
    }
    rec.state = State::Starting;
    rec.started_at = stamp_utc(now);
    write(p, &rec).map_err(|_| Refusal::Busy)?;
    Ok(rec)
}

/// An ask answered no.
pub fn refuse(p: &Paths, id: &str, now: Instant, procs: &Procs) -> Result<Record, Refusal> {
    let _lock = fsx::lock_for(&p.runs_lock(), Duration::from_secs(5)).ok_or(Refusal::Busy)?;
    let mut rec = read(p, id).ok_or_else(|| Refusal::NoRun(id.into()))?;
    let v = view(&rec, now, false, |pid, st| procs.alive(pid, st));
    if v.state != State::Asked {
        return Err(Refusal::NotAsked {
            seq: rec.seq,
            state: v.state,
        });
    }
    rec.state = State::Refused;
    rec.ended_at = Some(stamp_utc(now));
    write(p, &rec).map_err(|_| Refusal::Busy)?;
    Ok(rec)
}

/// What [stop] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// The supervisor was asked; it ends the tree and records `stopped`
    Stopping,
    /// There was no supervisor: the tree was ended and `stopped` recorded
    Stopped,
    AlreadyEnded,
}

/// Stops a run (decision 9): the one function the CLI, the overlay and MCP
/// share. `who` is by whom: an MCP stop reaches only the runs MCP started.
/// Deferred: DEFERRED.md "Grandchildren a run's stop cannot see"
pub fn stop(p: &Paths, id: &str, who: By, now: Instant, procs: &Procs) -> Result<Stopped, Refusal> {
    let rec = read_settled(p, id).ok_or_else(|| Refusal::NoRun(id.into()))?;
    if who == By::Mcp && rec.by != By::Mcp {
        return Err(Refusal::NotYours);
    }
    let locked = fsx::lock_held(&lock_path(p, id));
    let v = view(&rec, now, locked, |pid, st| procs.alive(pid, st));
    match v.state {
        State::Asked => return Err(Refusal::OnlyAsked(rec.seq)),
        State::Done | State::Failed | State::Stopped | State::Refused | State::Lost => {
            return Ok(Stopped::AlreadyEnded);
        }
        _ if !v.unwatched => return ask_stop(p, id, who),
        _ => {}
    }
    // no supervisor: end the tree here, with nobody else writing
    let _lock = fsx::lock_for(&p.runs_lock(), Duration::from_secs(5)).ok_or(Refusal::Busy)?;
    // tried for a while: a probe's no-sharing open is not a supervisor
    let Some(held) = fsx::lock_for(&lock_path(p, id), Duration::from_secs(1)) else {
        return ask_stop(p, id, who); // a supervisor came up meanwhile
    };
    let mut rec = read_settled(p, id).ok_or_else(|| Refusal::NoRun(id.into()))?;
    let v = view(&rec, now, false, |pid, st| procs.alive(pid, st));
    let (State::Running, true, Some(pid)) = (v.state, v.unwatched, rec.pid) else {
        return Ok(Stopped::AlreadyEnded);
    };
    let ended = procs::kill_tree_bounded(pid, procs::KILL_BOUND) || !procs::alive(pid);
    if !ended {
        return Err(Refusal::StopFailed);
    }
    let summary = summarize(&log_path(p, id)).unwrap_or_default();
    rec.finish(Ending::Stopped, now, &summary);
    write(p, &rec).map_err(|_| Refusal::Busy)?;
    drop(held);
    let _ = fs::remove_file(stop_path(p, id));
    Ok(Stopped::Stopped)
}

fn ask_stop(p: &Paths, id: &str, who: By) -> Result<Stopped, Refusal> {
    fs::create_dir_all(p.runs_dir()).map_err(|_| Refusal::Busy)?;
    fs::write(stop_path(p, id), who.word()).map_err(|_| Refusal::Busy)?;
    Ok(Stopped::Stopping)
}

/// Who asked the supervisor to end the run, if anyone has.
pub fn stop_requested(p: &Paths, id: &str) -> Option<String> {
    fs::read_to_string(stop_path(p, id)).ok()
}

/// Removes ended runs beyond the newest [KEEP_ENDED], then the oldest ended
/// logs while they total over [LOG_BYTES_MAX]; never a run whose lock is
/// held. `rows` newest first.
/// Deferred: DEFERRED.md "A size cap on a running run's log"
pub fn prune(p: &Paths, rows: &[Row]) {
    prune_with(p, rows, KEEP_ENDED, LOG_BYTES_MAX);
}

/// [prune] with its two bounds given.
pub fn prune_with(p: &Paths, rows: &[Row], keep: usize, max_log_bytes: u64) {
    let ended: Vec<&Row> = rows.iter().filter(|r| !r.open() && !r.locked).collect();
    for r in ended.iter().skip(keep) {
        for path in [
            record_path(p, &r.rec.id),
            log_path(p, &r.rec.id),
            lock_path(p, &r.rec.id),
            stop_path(p, &r.rec.id),
        ] {
            let _ = fs::remove_file(path);
        }
    }
    let kept = &ended[..ended.len().min(keep)];
    let size = |r: &Row| {
        fs::metadata(log_path(p, &r.rec.id))
            .map(|m| m.len())
            .unwrap_or(0)
    };
    let mut total: u64 = kept.iter().map(|r| size(r)).sum();
    for r in kept.iter().rev() {
        if total <= max_log_bytes {
            break;
        }
        let n = size(r);
        if fs::remove_file(log_path(p, &r.rec.id)).is_ok() {
            total -= n;
        }
    }
}

/// The environment of a command's supervisor without the variables that
/// carried the call to `chatqd run` (`CHATQ_RUN_*`, any case), so the
/// command never sees them.
pub fn without_run_vars(env: &[(String, String)]) -> Vec<(String, String)> {
    env.iter()
        .filter(|(n, _)| !n.to_ascii_uppercase().starts_with("CHATQ_RUN_"))
        .cloned()
        .collect()
}

/// An approved MCP run's environment: without the names that carry a secret,
/// `*_API_KEY`, `*_TOKEN`, `*_SECRET`, `*_PASSWORD`, `ANTHROPIC_*`,
/// `OPENAI_*`, `GH_*` and `GITHUB_*` (any case, as Windows names are). Not
/// [runenv::ENV_DROP]: a CLI run keeps its shell's environment whole.
pub fn mcp_env_filter(env: &[(String, String)]) -> Vec<(String, String)> {
    env.iter()
        .filter(|(n, _)| {
            let n = n.to_ascii_uppercase();
            !(["_API_KEY", "_TOKEN", "_SECRET", "_PASSWORD"]
                .iter()
                .any(|s| n.ends_with(s))
                || ["ANTHROPIC_", "OPENAI_", "GH_", "GITHUB_"]
                    .iter()
                    .any(|s| n.starts_with(s)))
        })
        .cloned()
        .collect()
}

/// The environment block of a run's command, from its supervisor's own `env`:
/// [without_run_vars], then [mcp_env_filter] for an MCP run, as
/// [runenv::block] writes it on Windows, where alone a command is run
/// (DEFERRED.md "Runs off Windows"): the filters above read names case-blind.
pub fn child_block(env: &[(String, String)], by: By) -> Vec<String> {
    let env = without_run_vars(env);
    let env = if by == By::Mcp {
        mcp_env_filter(&env)
    } else {
        env
    };
    runenv::block(&env, Flavour::Core, System::Windows)
}

/// The command line of the shell that runs a command, built by hand so
/// nothing re-quotes it: `"<comspec>" /d /s /c "<command>"`. With `/s`, cmd
/// takes off the first and the last quote and keeps the rest as typed.
pub fn shell_line(comspec: &str, command: &str) -> String {
    format!("\"{comspec}\" /d /s /c \"{command}\"")
}

fn cut(s: &str, chars: usize) -> String {
    s.chars().take(chars).collect()
}

/// What a log says: its `  ok` and `  FAIL` lines (the format of
/// tests/run-tests.ps1's `Check`, at column 2) and its last line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub ok: u64,
    pub fail: u64,
    pub last_line: String,
}

/// A log read a chunk at a time: feed it the bytes in order, from any
/// offsets, and it gives the same [Summary] as the whole.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    ok: u64,
    fail: u64,
    last: String,
    pending: Vec<u8>,
    lines: u64,
}

impl Scan {
    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if b == b'\n' || b == b'\r' {
                self.end_line();
            } else {
                self.pending.push(b);
            }
        }
    }

    fn end_line(&mut self) {
        let mut raw = std::mem::take(&mut self.pending);
        if self.lines == 0 && raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
            raw.drain(..3);
        }
        self.lines += 1;
        let line = clean_line(&raw);
        if line.trim().is_empty() {
            return;
        }
        let tag = |t: &str| {
            line.strip_prefix(t)
                .is_some_and(|r| r.is_empty() || r.starts_with(char::is_whitespace))
        };
        if tag("  ok") {
            self.ok += 1;
        } else if tag("  FAIL") {
            self.fail += 1;
        }
        self.last = cut(&line, LAST_LINE_CHARS);
    }

    /// The summary so far; `partial` counts a last line not ended yet (the
    /// log of a run that has ended, not of one still writing it).
    pub fn summary(&self, partial: bool) -> Summary {
        let mut s = self.clone();
        if partial {
            s.end_line();
        }
        Summary {
            ok: s.ok,
            fail: s.fail,
            last_line: s.last,
        }
    }
}

/// A line of a log as shown: lossy UTF-8, ANSI escapes and other control
/// characters out, trailing white space off.
fn clean_line(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw);
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\u{1b}' => match it.peek() {
                Some('[') => {
                    it.next();
                    for n in it.by_ref() {
                        if ('@'..='~').contains(&n) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    it.next();
                    while let Some(n) = it.next() {
                        if n == '\u{7}' {
                            break;
                        }
                        if n == '\u{1b}' {
                            it.next_if_eq(&'\\');
                            break;
                        }
                    }
                }
                Some(_) => {
                    it.next();
                }
                None => {}
            },
            '\t' => out.push(' '),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// Feeds `scan` the log from `offset` to its end, a chunk at a time; the new
/// offset.
pub fn scan_from(path: &Path, offset: u64, scan: &mut Scan) -> io::Result<u64> {
    let mut f = File::open(path)?;
    f.seek(SeekFrom::Start(offset))?;
    let mut buf = vec![0u8; CHUNK];
    let mut at = offset;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(at);
        }
        scan.feed(&buf[..n]);
        at += n as u64;
    }
}

/// The summary of a whole log, its last line counted though not ended.
pub fn summarize(path: &Path) -> io::Result<Summary> {
    let mut scan = Scan::default();
    scan_from(path, 0, &mut scan)?;
    Ok(scan.summary(true))
}

/// The last `last` lines of a log (only those holding `needle`, any case, when
/// given), read by seeking from the end: its last [CHUNK] bytes. Each line is
/// cut to [TAIL_LINE_CHARS], and the lot to under [TAIL_CHARS_MAX]
/// characters, dropping the oldest.
pub fn tail_lines(path: &Path, last: usize, needle: Option<&str>) -> io::Result<Vec<String>> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let from = len.saturating_sub(CHUNK as u64);
    f.seek(SeekFrom::Start(from))?;
    let mut buf = Vec::new();
    f.take(CHUNK as u64).read_to_end(&mut buf)?;
    let mut bytes = &buf[..];
    if from > 0 {
        // it starts inside a line: that one is not whole
        let cut = bytes.iter().position(|&b| b == b'\n' || b == b'\r');
        bytes = &bytes[cut.map_or(bytes.len(), |i| i + 1)..];
    }
    let mut lines: Vec<String> = Vec::new();
    let mut at = 0;
    while at <= bytes.len() {
        let end = bytes[at..]
            .iter()
            .position(|&b| b == b'\n' || b == b'\r')
            .map_or(bytes.len(), |i| at + i);
        lines.push(clean_line(&bytes[at..end]));
        if bytes.get(end) == Some(&b'\r') && bytes.get(end + 1) == Some(&b'\n') {
            at = end + 2;
        } else {
            at = end + 1;
        }
    }
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let needle = needle.map(str::to_lowercase);
    let mut kept: Vec<String> = lines
        .into_iter()
        .filter(|l| needle.as_ref().is_none_or(|n| l.to_lowercase().contains(n)))
        .map(|l| cut(l.trim_start_matches('\u{feff}'), TAIL_LINE_CHARS))
        .collect();
    let drop = kept.len().saturating_sub(last);
    kept.drain(..drop);
    let mut total: usize = kept.iter().map(|l| l.chars().count() + 1).sum();
    while total >= TAIL_CHARS_MAX && !kept.is_empty() {
        total -= kept.remove(0).chars().count() + 1;
    }
    Ok(kept)
}

#[cfg(test)]
mod tests;
