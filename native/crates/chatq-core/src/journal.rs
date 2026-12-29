//! The post-run journal: a chatqd that dies after
//! the CLI's end must not lose the run's result. The post-run is journaled in
//! `data/native/run-<id>.post.json` and finished by the next chatqd,
//! idempotently: never a second result, alert or job-state write.
//!
//! [runpost::finish] is deterministic given its inputs and the answers its
//! [PostIo] gives, so the journal is the inputs plus a call log. [JournalIo]
//! wraps the real [PostIo], records each call's answer, and on a resume
//! serves the recorded answers back, so the judge walks the same path and
//! reaches the first call not yet done. Each call has a [Class]:
//!
//! - `read`: not marked; its answer waits in memory and is written with the
//!   next mark, so a read lost with a death is read again;
//! - `idem`: marked `doing` before it and `done` after; found `doing`, done
//!   again;
//! - `guarded`: the job write; found `doing`, [restart] first asks whether it
//!   landed (the job's `startedAt` is the journal's and its last history entry
//!   has this write's state and `why`): then it is marked done, else the job
//!   must still be `running` with the journal's `startedAt` and pid, or the
//!   journal is stale and dropped;
//! - `once`: found `doing`, skipped, and its answer taken as the
//!   default for "not known".
//!
//! W is not edited in place: the judge works on the snapshot the journal
//! holds, and its edits go to chatqd's W as key sets by one `w_apply` call
//! before W's save. That call is memory only, so a resume applies it again
//! whatever its mark says; the sets are absolute values, so applying one twice
//! is applying it once.
//!
//! The journal writes the plan by hand over `serde_json` and not by serde's
//! derive: an [Instant] needs chrono's `serde` feature, which would move
//! Cargo.lock, and the plan's types stay as they are.

use crate::autostreak::Stepped;
use crate::culture::Culture;
use crate::fsx;
use crate::json::{get, ieq, to_ps_string};
use crate::lane::{Alert, LaneIo, Page};
use crate::paths::Paths;
use crate::prelive::Act;
use crate::probe::Probe;
use crate::run::{Kept, KeptAct, Launch, PermitPlan, Plan, Started};
use crate::runcarry::{RunCarry, Took};
use crate::runenv::Cli;
use crate::runlive::{Listed, ShowArgs};
use crate::runpost::{self, Post, PostIo, Ran};
use crate::runstate::{Run, Was};
use crate::state::WatchState;
use crate::time::{Flavour, Instant, Zone, stamp_utc};
use crate::transcript::Last;
use crate::worktree::Status;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use chrono::{DateTime, Utc};
use serde_json::{Map, Value, json};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The journal's `v`.
pub const V: i64 = 1;
/// A journal is walked this many times at most: one that keeps ending a
/// chatqd (a call that crashes it) must not do so at every start.
pub const MAX_ATTEMPTS: i64 = 3;
/// What a call answers where the journal has stopped: a throw.
const STOPPED: &str = "the post-run journal has stopped";

/// `data/native/run-<id>.post.json`
pub fn file(p: &Paths, id: &str) -> PathBuf {
    p.native_file(&format!("run-{id}.post.json"))
}

/// What a call does to the world, which says what a resume does with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Read,
    Idem,
    Guarded,
    Once,
}

impl Class {
    fn as_str(self) -> &'static str {
        match self {
            Class::Read => "read",
            Class::Idem => "idem",
            Class::Guarded => "guarded",
            Class::Once => "once",
        }
    }

    fn of(s: &str) -> Option<Class> {
        Some(match s {
            "read" => Class::Read,
            "idem" => Class::Idem,
            "guarded" => Class::Guarded,
            "once" => Class::Once,
            _ => return None,
        })
    }
}

/// The class of each call, by the name its [JournalIo] method records it under
/// (`w_apply`, the walk's own W call, is `idem`).
pub const CLASSES: [(&str, Class); 32] = [
    ("now", Class::Read),
    ("block", Class::Read),
    ("status", Class::Read),
    ("log", Class::Once),
    ("prompt_landed", Class::Read),
    ("last_turn", Class::Read),
    ("config", Class::Read),
    ("complete_job", Class::Read),
    ("set_job_state", Class::Read),
    ("auto_streak", Class::Once),
    ("save_state", Class::Idem),
    ("board", Class::Idem),
    ("run_outcome", Class::Read),
    ("remove_cancel", Class::Idem),
    ("close_permit_run", Class::Idem),
    ("clear_permit_failure", Class::Idem),
    ("new_chat_path", Class::Read),
    ("held_title", Class::Idem),
    ("permit_log", Class::Once),
    ("save_permit_failure", Class::Idem),
    ("late_window", Class::Read),
    ("run_took", Class::Read),
    ("relist", Class::Idem),
    ("idle_seconds", Class::Read),
    ("show_fresh", Class::Once),
    ("reload_request", Class::Once),
    ("worktree_status", Class::Read),
    ("job_log", Class::Once),
    ("write_job", Class::Guarded),
    ("write_ended", Class::Idem),
    ("send_alerts", Class::Once),
    ("w_apply", Class::Idem),
];

/// [CLASSES]' class of `op`. An op not in the table is a bug in this file.
pub fn class_of(op: &str) -> Class {
    CLASSES
        .iter()
        .find(|(o, _)| *o == op)
        .map(|(_, c)| *c)
        .unwrap_or_else(|| panic!("the journal has no class for {op}"))
}

/// A call's mark: the call has begun, or it has ended and its answer is
/// kept. A read has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Doing,
    Done,
}

/// One call of the log. Its `k` is its place in the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Rec {
    pub op: String,
    pub class: Class,
    pub state: Option<State>,
    pub args: Value,
    pub answer: Option<Value>,
}

/// What the run's end left, which [runpost::finish] and the Io that serves it
/// are made from: the plan, W as the end found it, `wasCancelled` and
/// `byStop`, and the rest of the run's `ran` record (`st`, `proc`, `runAt`,
/// `jsonlFrom`, `jsonlTo`, `seen`, `open`) as the run's Io wrote it, in
/// `world`, which the journal hands back untouched.
#[derive(Clone, Debug, PartialEq)]
pub struct Inputs {
    pub plan: Plan,
    /// [WatchState::to_w]
    pub w: Value,
    pub ran: Ran,
    pub world: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Journal {
    pub chatq_version: String,
    /// chatqd's pid: the job's `runnerPid` until the run's end clears it
    pub pid: u32,
    pub id: String,
    pub seq: String,
    /// the job's `startedAt`, as the pre-run left it: no write of post-run's
    /// changes it
    pub started_at: String,
    /// how many times the walk has begun
    pub attempts: i64,
    pub ran: Inputs,
    pub calls: Vec<Rec>,
}

// ---- the values ---------------------------------------------------------

fn t_enc(t: Instant) -> Value {
    json!(stamp_utc(t))
}

fn t_opt(t: Option<Instant>) -> Value {
    t.map_or(Value::Null, t_enc)
}

fn t_dec(v: &Value) -> Option<Instant> {
    DateTime::parse_from_rfc3339(v.as_str()?)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

fn t_opt_dec(v: Option<&Value>) -> Option<Option<Instant>> {
    match v? {
        Value::Null => Some(None),
        s => t_dec(s).map(Some),
    }
}

fn gs(v: &Value, k: &str) -> Option<String> {
    v.get(k)?.as_str().map(str::to_string)
}

fn gs_opt(v: &Value, k: &str) -> Option<Option<String>> {
    match v.get(k)? {
        Value::Null => Some(None),
        Value::String(s) => Some(Some(s.clone())),
        _ => None,
    }
}

fn gb(v: &Value, k: &str) -> Option<bool> {
    v.get(k)?.as_bool()
}

fn path_s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn launch_json(l: &Launch) -> Value {
    json!({
        "out": l.out,
        "exe": l.exe,
        "args": l.args,
        "argLine": l.arg_line,
        "cmdLine": l.cmd_line,
        "setEnv": l.set_env.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "cwd": l.cwd,
        "mode": l.mode,
        "stdin": B64.encode(&l.stdin),
        "log": path_s(&l.log),
        "ownSet": l.own_set.as_deref().map(path_s),
        "runAt": t_opt(l.run_at),
        "timeout": {"secs": l.timeout.as_secs(), "nanos": l.timeout.subsec_nanos()},
    })
}

fn launch_of(v: &Value) -> Option<Launch> {
    let out = match v.get("out")? {
        Value::Null => None,
        o => Some(o.clone()),
    };
    let set_env = v
        .get("setEnv")?
        .as_array()?
        .iter()
        .map(|p| {
            Some((
                p.get(0)?.as_str()?.to_string(),
                p.get(1)?.as_str().map(str::to_string),
            ))
        })
        .collect::<Option<Vec<_>>>()?;
    let t = v.get("timeout")?;
    Some(Launch {
        out,
        exe: gs(v, "exe")?,
        args: v
            .get("args")?
            .as_array()?
            .iter()
            .map(|a| a.as_str().map(str::to_string))
            .collect::<Option<_>>()?,
        arg_line: gs(v, "argLine")?,
        cmd_line: gs(v, "cmdLine")?,
        set_env,
        cwd: gs(v, "cwd")?,
        mode: gs_opt(v, "mode")?,
        stdin: B64.decode(v.get("stdin")?.as_str()?).ok()?,
        log: PathBuf::from(gs(v, "log")?),
        own_set: gs_opt(v, "ownSet")?.map(PathBuf::from),
        run_at: t_opt_dec(v.get("runAt"))?,
        timeout: Duration::new(
            t.get("secs")?.as_u64()?,
            u32::try_from(t.get("nanos")?.as_u64()?).ok()?,
        ),
    })
}

fn permit_json(p: &PermitPlan) -> Value {
    json!({
        "runId": p.run_id,
        "dir": path_s(&p.dir),
        "mcpPath": path_s(&p.mcp_path),
        "settingsPath": path_s(&p.settings_path),
        "waitMinutes": p.wait_minutes,
        "timeoutMs": p.timeout_ms,
    })
}

fn permit_of(v: &Value) -> Option<PermitPlan> {
    Some(PermitPlan {
        run_id: gs(v, "runId")?,
        dir: PathBuf::from(gs(v, "dir")?),
        mcp_path: PathBuf::from(gs(v, "mcpPath")?),
        settings_path: PathBuf::from(gs(v, "settingsPath")?),
        wait_minutes: v.get("waitMinutes")?.as_i64()?,
        timeout_ms: v.get("timeoutMs")?.as_i64()?,
    })
}

fn act_of(s: &str) -> Option<Act> {
    [Act::Run, Act::Defer, Act::Stop, Act::Warn]
        .into_iter()
        .find(|a| a.as_str() == s)
}

fn run_json(r: &Run) -> Value {
    json!({
        "hostPids": r.host_pids,
        "oldProcess": r.old_process,
        "away": r.away,
        "beside": r.beside,
        "handoverId": r.handover_id,
        "tabClosed": r.tab_closed,
    })
}

fn run_of(v: &Value) -> Option<Run> {
    Some(Run {
        host_pids: v
            .get("hostPids")?
            .as_array()?
            .iter()
            .map(|p| p.as_i64().and_then(|n| i32::try_from(n).ok()))
            .collect::<Option<_>>()?,
        old_process: gs(v, "oldProcess")?,
        away: match v.get("away")? {
            Value::Null => None,
            a => Some(a.as_bool()?),
        },
        beside: gs_opt(v, "beside")?,
        handover_id: gs_opt(v, "handoverId")?,
        tab_closed: gb(v, "tabClosed")?,
    })
}

fn kept_json(k: &Kept) -> Value {
    json!({
        "sendsContinue": k.sends_continue,
        "fresh": k.fresh,
        "act": {"action": k.act.action.as_str(), "beside": k.act.beside},
        "wasLive": k.was_live,
        "stale": k.stale,
        "into": k.into,
        "run": run_json(&k.run),
        "runStart": t_enc(k.run_start),
        "runLen": k.run_len,
        "prompt": k.prompt,
        "carry": {
            "ultracode": k.carry.ultracode,
            "effort": k.carry.effort,
            "ultracodeHeld": k.carry.ultracode_held,
            "heldBy": k.carry.held_by,
            "ruleIn": k.carry.rule_in,
        },
        "was": {
            "startedAt": k.was.started_at,
            "attempts": k.was.attempts,
            "deferredSince": k.was.deferred_since,
            "deferWhy": k.was.defer_why,
            "deferSince": k.was.defer_since,
            "deferNote": k.was.defer_note,
            "deferTries": k.was.defer_tries,
        },
    })
}

/// A journal written before `was` was kept has none: it is taken from the
/// plan's job, as the start saved it - its own `startedAt` kept, the attempt
/// not counted, no earlier wait put back (the start had cleared it), which a
/// restart across that upgrade can live with.
fn was_of(v: Option<&Value>, job: &Value) -> Option<Was> {
    let Some(w) = v else {
        let n = job.get("attempts").and_then(Value::as_i64).unwrap_or(0);
        return Some(Was {
            started_at: job.get("startedAt").cloned().unwrap_or(Value::Null),
            attempts: i32::try_from((n - 1).max(0)).unwrap_or(0),
            deferred_since: Value::Null,
            defer_why: Value::Null,
            defer_since: Value::Null,
            defer_note: Value::Null,
            defer_tries: Value::Null,
        });
    };
    let at = |n: &str| w.get(n).cloned();
    Some(Was {
        started_at: at("startedAt")?,
        attempts: i32::try_from(w.get("attempts")?.as_i64()?).ok()?,
        deferred_since: at("deferredSince")?,
        defer_why: at("deferWhy")?,
        defer_since: at("deferSince")?,
        defer_note: at("deferNote")?,
        defer_tries: at("deferTries")?,
    })
}

fn kept_of(v: &Value, job: &Value) -> Option<Kept> {
    let a = v.get("act")?;
    let c = v.get("carry")?;
    Some(Kept {
        sends_continue: gb(v, "sendsContinue")?,
        fresh: gb(v, "fresh")?,
        act: KeptAct {
            action: act_of(a.get("action")?.as_str()?)?,
            beside: gs_opt(a, "beside")?,
        },
        was_live: gb(v, "wasLive")?,
        stale: gb(v, "stale")?,
        // a journal of an older build has none
        into: gb(v, "into").unwrap_or(false),
        run: run_of(v.get("run")?)?,
        run_start: t_dec(v.get("runStart")?)?,
        run_len: match v.get("runLen")? {
            Value::Null => None,
            n => Some(n.as_i64()?),
        },
        prompt: gs(v, "prompt")?,
        carry: RunCarry {
            ultracode: gb(c, "ultracode")?,
            effort: gs_opt(c, "effort")?,
            ultracode_held: gs_opt(c, "ultracodeHeld")?,
            held_by: gs_opt(c, "heldBy")?,
            rule_in: gs_opt(c, "ruleIn")?,
        },
        was: was_of(v.get("was"), job)?,
    })
}

fn plan_json(p: &Plan) -> Value {
    json!({
        "id": p.id,
        "seq": p.seq,
        "title": p.title,
        "lane": p.lane,
        "provider": p.provider.name(),
        "job": p.job,
        "launch": launch_json(&p.launch),
        "permit": p.permit.as_ref().map(permit_json),
        "cancel": path_s(&p.cancel),
        "started": {"keepOut": p.started.keep_out, "what": p.started.what},
        "kept": kept_json(&p.kept),
    })
}

fn plan_of(v: &Value) -> Option<Plan> {
    let s = v.get("started")?;
    Some(Plan {
        id: gs(v, "id")?,
        seq: gs(v, "seq")?,
        title: gs(v, "title")?,
        lane: gs(v, "lane")?,
        provider: Cli::named(v.get("provider")?.as_str()?)?,
        job: v.get("job")?.clone(),
        launch: launch_of(v.get("launch")?)?,
        permit: match v.get("permit")? {
            Value::Null => None,
            p => Some(permit_of(p)?),
        },
        cancel: PathBuf::from(gs(v, "cancel")?),
        started: Started {
            keep_out: gs(s, "keepOut")?,
            what: gs(s, "what")?,
        },
        kept: kept_of(v.get("kept")?, v.get("job")?)?,
    })
}

/// The job's `seq` the way the journal's record holds it: a number where it is
/// one.
fn seq_json(seq: &str) -> Value {
    match seq.parse::<i64>() {
        Ok(n) if n.to_string() == seq => json!(n),
        _ => json!(seq),
    }
}

impl Rec {
    fn to_json(&self, k: usize) -> Value {
        let mut m = Map::new();
        m.insert("k".into(), json!(k));
        m.insert("op".into(), json!(self.op));
        m.insert("class".into(), json!(self.class.as_str()));
        match self.state {
            Some(State::Doing) => {
                m.insert("state".into(), json!("doing"));
            }
            Some(State::Done) => {
                m.insert("state".into(), json!("done"));
            }
            None => {}
        }
        if !self.args.is_null() {
            m.insert("args".into(), self.args.clone());
        }
        if let Some(a) = &self.answer {
            m.insert("answer".into(), a.clone());
        }
        Value::Object(m)
    }

    fn of(v: &Value) -> Option<Rec> {
        Some(Rec {
            op: gs(v, "op")?,
            class: Class::of(v.get("class")?.as_str()?)?,
            state: match v.get("state").and_then(Value::as_str) {
                Some("doing") => Some(State::Doing),
                Some("done") => Some(State::Done),
                Some(_) => return None,
                None => None,
            },
            args: v.get("args").cloned().unwrap_or(Value::Null),
            answer: v.get("answer").cloned(),
        })
    }
}

/// Why a journal's text is not a [Journal].
#[derive(Clone, Debug, PartialEq)]
pub enum Unread {
    /// a `v` this chatqd does not know: the file is left as it is
    Version(String),
    /// anything else: the file is renamed `.bad`
    Bad(String),
}

impl Unread {
    fn why(&self) -> &str {
        match self {
            Unread::Version(s) | Unread::Bad(s) => s,
        }
    }
}

impl Journal {
    /// A journal for a run's end, no call made yet.
    pub fn new(
        env: &Env,
        plan: Plan,
        w: &WatchState,
        ran: Ran,
        world: Map<String, Value>,
    ) -> Journal {
        Journal {
            chatq_version: env.version.to_string(),
            pid: env.pid,
            id: plan.id.clone(),
            seq: plan.seq.clone(),
            started_at: to_ps_string(get(Some(&plan.job), "startedAt")),
            attempts: 1,
            ran: Inputs {
                plan,
                w: w.to_w(),
                ran,
                world,
            },
            calls: Vec::new(),
        }
    }

    pub fn to_json(&self) -> Value {
        let mut ran = Map::new();
        ran.insert("plan".into(), plan_json(&self.ran.plan));
        ran.insert("w".into(), self.ran.w.clone());
        ran.insert("byStop".into(), json!(self.ran.ran.by_stop));
        ran.insert("wasCancelled".into(), json!(self.ran.ran.cancelled));
        for (k, v) in &self.ran.world {
            ran.insert(k.clone(), v.clone());
        }
        json!({
            "v": V,
            "chatqVersion": self.chatq_version,
            "pid": self.pid,
            "id": self.id,
            "seq": seq_json(&self.seq),
            "startedAt": self.started_at,
            "attempts": self.attempts,
            "ran": ran,
            "calls": self.calls.iter().enumerate().map(|(k, c)| c.to_json(k)).collect::<Vec<_>>(),
        })
    }

    /// Err says what is wrong; a `v` this chatqd does not know is not read.
    pub fn from_json(v: &Value) -> Result<Journal, Unread> {
        if v.get("v").and_then(Value::as_i64) != Some(V) {
            let seen =
                get(Some(v), "v").map_or_else(|| "none".to_string(), |x| to_ps_string(Some(x)));
            return Err(Unread::Version(format!("a journal of version {seen}")));
        }
        let bad = |what: &str| Unread::Bad(format!("the journal's {what} does not read"));
        let ran = v
            .get("ran")
            .and_then(Value::as_object)
            .ok_or_else(|| bad("ran"))?;
        let rv = Value::Object(ran.clone());
        let mut world = ran.clone();
        for k in ["plan", "w", "byStop", "wasCancelled"] {
            world.remove(k);
        }
        let calls = v
            .get("calls")
            .and_then(Value::as_array)
            .ok_or_else(|| bad("calls"))?
            .iter()
            .map(|c| Rec::of(c).ok_or_else(|| bad("calls")))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Journal {
            chatq_version: gs(v, "chatqVersion").ok_or_else(|| bad("chatqVersion"))?,
            pid: v
                .get("pid")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| bad("pid"))?,
            id: gs(v, "id").ok_or_else(|| bad("id"))?,
            seq: to_ps_string(v.get("seq")),
            started_at: gs(v, "startedAt").ok_or_else(|| bad("startedAt"))?,
            attempts: v
                .get("attempts")
                .and_then(Value::as_i64)
                .ok_or_else(|| bad("attempts"))?,
            ran: Inputs {
                plan: plan_of(rv.get("plan").ok_or_else(|| bad("plan"))?)
                    .ok_or_else(|| bad("plan"))?,
                w: rv.get("w").cloned().ok_or_else(|| bad("w"))?,
                ran: Ran {
                    cancelled: gb(&rv, "wasCancelled").ok_or_else(|| bad("wasCancelled"))?,
                    by_stop: gb(&rv, "byStop").ok_or_else(|| bad("byStop"))?,
                },
                world,
            },
            calls,
        })
    }

    /// The `.err` spool the journal names (`ran.proc.stderrPath`).
    fn spool(&self) -> Option<PathBuf> {
        let p = self.ran.world.get("proc")?.get("stderrPath")?.as_str()?;
        (!p.is_empty()).then(|| PathBuf::from(p))
    }
}

/// The files the journal keeps and reads back. [Disk] is the real folder; a
/// test that kills a walk at every call (tests/journal.rs) keeps them in
/// memory, since a real write of the journal at each of a case's marks, times
/// each of its calls, times both ways, is minutes of antivirus.
pub trait Files {
    /// [fsx::save_text]: the whole file written aside and swapped in
    fn save(&self, path: &Path, text: &str) -> io::Result<()>;
    fn read(&self, path: &Path) -> io::Result<String>;
    fn remove(&self, path: &Path);
    /// `path` renamed to `<path>.bad`
    fn set_aside(&self, path: &Path);
    /// the names of the files in `dir`
    fn list(&self, dir: &Path) -> Vec<String>;
}

/// [Files] on the disk.
pub struct Disk;

impl Files for Disk {
    fn save(&self, path: &Path, text: &str) -> io::Result<()> {
        fsx::save_text(path, text)
    }
    fn read(&self, path: &Path) -> io::Result<String> {
        fs::read_to_string(path)
    }
    fn remove(&self, path: &Path) {
        let _ = fs::remove_file(path);
    }
    fn set_aside(&self, path: &Path) {
        let mut bad = path.as_os_str().to_owned();
        bad.push(".bad");
        let _ = fs::rename(path, bad);
    }
    fn list(&self, dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .collect()
    }
}

fn save(files: &dyn Files, path: &Path, j: &Journal) -> io::Result<()> {
    files.save(path, &j.to_json().to_string())
}

/// The journal, then the `.err` spool it names (5.9 item 5). The catch path
/// calls this first, before it writes anything.
pub fn drop_files(files: &dyn Files, path: &Path, spool: Option<&Path>) {
    files.remove(path);
    if let Some(s) = spool {
        files.remove(s);
    }
}

// ---- W as key sets --------------------------------------------------------

/// The maps of `w` the post-run edits (`lastAllowed`, `blocked`, `outage`,
/// the login block's `authAlerted`, and the stamps and counts of the lane's
/// readers), each a list of `{k, v}`.
const W_MAPS: [&str; 6] = [
    "blocked",
    "lastAllowed",
    "probeFails",
    "scannedAt",
    "outage",
    "authAlerted",
];
/// The scalars it edits.
const W_SCALARS: [&str; 2] = ["current", "next"];

fn pairs_of(w: &Value, name: &str) -> Vec<(String, Value)> {
    w.get(name)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p.get("k")?.as_str()?.to_string(), p.get("v")?.clone())))
        .collect()
}

/// What `now` changed of `base`, both in the `w` encoding: for each map, the
/// pairs set (new or changed, absolute values) and the keys dropped, and the
/// scalars that differ. Empty where nothing changed.
pub fn w_diff(base: &Value, now: &Value) -> Value {
    let mut maps = Map::new();
    for name in W_MAPS {
        let (b, n) = (pairs_of(base, name), pairs_of(now, name));
        let set: Vec<Value> = n
            .iter()
            .filter(|(k, v)| {
                b.iter()
                    .find(|(bk, _)| ieq(bk, k))
                    .is_none_or(|(_, bv)| bv != v)
            })
            .map(|(k, v)| json!({"k": k, "v": v}))
            .collect();
        let del: Vec<&String> = b
            .iter()
            .map(|(k, _)| k)
            .filter(|k| !n.iter().any(|(nk, _)| ieq(nk, k)))
            .collect();
        if !set.is_empty() || !del.is_empty() {
            maps.insert(name.into(), json!({"set": set, "del": del}));
        }
    }
    let mut scalars = Map::new();
    for name in W_SCALARS {
        if base.get(name) != now.get(name) {
            scalars.insert(name.into(), now.get(name).cloned().unwrap_or(Value::Null));
        }
    }
    json!({"maps": maps, "scalars": scalars})
}

fn diff_is_empty(d: &Value) -> bool {
    d["maps"].as_object().is_none_or(Map::is_empty)
        && d["scalars"].as_object().is_none_or(Map::is_empty)
}

/// [w_diff]'s sets and drops applied to `w`, where `w` is chatqd's own.
pub fn w_apply(w: &mut WatchState, diff: &Value) -> Result<(), String> {
    if diff_is_empty(diff) {
        return Ok(());
    }
    let mut j = w.to_w();
    if let Some(maps) = diff["maps"].as_object() {
        for (name, e) in maps {
            let mut list = pairs_of(&j, name);
            for k in e["del"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                list.retain(|(lk, _)| !ieq(lk, k));
            }
            for p in e["set"].as_array().into_iter().flatten() {
                let (Some(k), Some(v)) = (p.get("k").and_then(Value::as_str), p.get("v")) else {
                    return Err("a key set of the journal does not read".into());
                };
                match list.iter_mut().find(|(lk, _)| ieq(lk, k)) {
                    Some(slot) => slot.1 = v.clone(),
                    None => list.push((k.to_string(), v.clone())),
                }
            }
            j[name.as_str()] = Value::Array(
                list.into_iter()
                    .map(|(k, v)| json!({"k": k, "v": v}))
                    .collect(),
            );
        }
    }
    if let Some(sc) = diff["scalars"].as_object() {
        for (name, v) in sc {
            j[name.as_str()] = v.clone();
        }
    }
    *w = WatchState::from_w(&j).ok_or("W does not read back after the journal's key sets")?;
    Ok(())
}

// ---- JournalIo -----------------------------------------------------------

/// What a journal is run by: the tool's folders, this chatqd's version and
/// pid.
pub struct Env<'a> {
    pub paths: &'a Paths,
    pub version: &'a str,
    pub pid: u32,
    pub files: &'a dyn Files,
    /// The `dieAt` seam: a call's op name, or the
    /// name and `+`; the walk exits there ([DIE_EXIT]). None outside a test.
    pub die_at: Option<&'a str>,
}

/// chatqd's exit code where `dieAt` ends it: no unwind, no cleanup, as a kill
/// would leave it.
pub const DIE_EXIT: i32 = 86;

/// A [PostIo] that journals the calls of an inner one. `live` is chatqd's W,
/// which [PostIo::save_state] writes after the walk's key sets are applied to
/// it.
pub struct JournalIo<'a> {
    inner: &'a mut dyn PostIo,
    live: &'a mut WatchState,
    files: &'a dyn Files,
    base_w: Value,
    path: PathBuf,
    j: Journal,
    cursor: usize,
    /// why the walk cannot go on: every later call is answered as a throw or
    /// the default, and does nothing
    stop: Option<String>,
    last_now: Instant,
    notes: Vec<String>,
    /// the `dieAt` seam, as [Env] has it
    die_at: Option<String>,
    /// the lane rule's switch as the journal holds it (`ran.overlap`), not as
    /// the inner Io has it now: a resume that finds it changed would take
    /// other calls than the walk it continues
    overlap: bool,
    /// the last [JournalIo::step] was answered from the journal, not made
    served: bool,
}

/// The `ran` key of [post]'s `world` that holds the lane rule's switch.
const OVERLAP: &str = "overlap";

type Call<'r> = &'r mut dyn FnMut(&mut dyn PostIo, &WatchState) -> Value;

impl<'a> JournalIo<'a> {
    pub fn new(
        inner: &'a mut dyn PostIo,
        live: &'a mut WatchState,
        files: &'a dyn Files,
        path: PathBuf,
        j: Journal,
    ) -> Self {
        JournalIo {
            inner,
            live,
            files,
            base_w: j.ran.w.clone(),
            path,
            overlap: j.ran.world.get(OVERLAP) == Some(&Value::Bool(true)),
            j,
            cursor: 0,
            stop: None,
            last_now: Utc::now(),
            notes: Vec::new(),
            die_at: None,
            served: false,
        }
    }

    /// Exits where the `dieAt` seam says: `at` is a call's op name before it
    /// is made, and the name and `+` after its effect and before its mark.
    fn die(&self, at: &str) {
        if self.die_at.as_deref() == Some(at) {
            std::process::exit(DIE_EXIT);
        }
    }

    fn halt(&mut self, why: String) {
        if self.stop.is_none() {
            self.stop = Some(why);
        }
    }

    fn save(&mut self) {
        if let Err(e) = save(self.files, &self.path, &self.j) {
            self.halt(format!("the journal cannot be written: {e}"));
        }
    }

    /// The journal's record for the next call, which must be `op`'s.
    fn next(&mut self, op: &str) -> Option<usize> {
        let at = self.cursor;
        self.cursor += 1;
        match self.j.calls.get(at) {
            Some(r) if r.op != op => {
                let why = format!(
                    "call {at} of the journal is {}, the post-run asks for {op}",
                    r.op
                );
                self.halt(why);
                None
            }
            _ => Some(at),
        }
    }

    /// One call: served from the journal where it is done, else made as its
    /// class says. None where the call is skipped (a `once` found `doing`) or
    /// the walk has stopped.
    fn step(&mut self, op: &'static str, args: Value, run: Call) -> Option<Value> {
        self.served = false;
        if self.stop.is_some() {
            return None;
        }
        let class = class_of(op);
        let at = self.next(op)?;
        let known = self.j.calls.get(at).cloned();
        if let Some(r) = &known {
            match (r.class, r.state, &r.answer) {
                (Class::Read, _, Some(a)) | (_, Some(State::Done), Some(a)) => {
                    self.served = true;
                    return Some(a.clone());
                }
                (_, Some(State::Done), None) => {
                    self.served = true;
                    return Some(Value::Null);
                }
                (Class::Once, Some(State::Doing), _) => {
                    self.notes.push(format!(
                        "post-run resume skipped {op} - it may have been done"
                    ));
                    return None;
                }
                _ => {}
            }
        }
        if class == Class::Read {
            self.die(op);
            let a = run(&mut *self.inner, &*self.live);
            self.put(
                at,
                Rec {
                    op: op.into(),
                    class,
                    state: None,
                    args,
                    answer: Some(a.clone()),
                },
            );
            return Some(a);
        }
        self.put(
            at,
            Rec {
                op: op.into(),
                class,
                state: Some(State::Doing),
                args,
                answer: None,
            },
        );
        self.save();
        if self.stop.is_some() {
            return None;
        }
        self.die(op);
        let a = run(&mut *self.inner, &*self.live);
        self.die(&format!("{op}+"));
        self.j.calls[at].state = Some(State::Done);
        self.j.calls[at].answer = Some(a.clone());
        self.save();
        Some(a)
    }

    fn put(&mut self, at: usize, r: Rec) {
        match self.j.calls.get_mut(at) {
            Some(slot) => *slot = r,
            None => self.j.calls.push(r),
        }
    }

    /// The walk's W edits, applied to chatqd's W: always, since the effect is
    /// memory and a death took it.
    fn w_apply(&mut self, diff: Value) {
        if self.stop.is_some() {
            return;
        }
        let Some(at) = self.next("w_apply") else {
            return;
        };
        if at >= self.j.calls.len() {
            self.put(
                at,
                Rec {
                    op: "w_apply".into(),
                    class: Class::Idem,
                    state: Some(State::Done),
                    args: diff.clone(),
                    answer: None,
                },
            );
        }
        if let Err(e) = w_apply(self.live, &diff) {
            self.halt(e);
        }
    }

    /// The post-run's one `alert` step, after [runpost::finish]: a `once`
    /// call. True where the step answered.
    pub fn send_alert_step(&mut self, alerts: &[Alert], tag: &str) -> bool {
        PostIo::send_alerts(self, alerts, tag)
    }
}

fn enc_res(r: Result<Value, String>) -> Value {
    match r {
        Ok(v) => json!({"ok": v}),
        Err(e) => json!({"err": e}),
    }
}

fn dec_res(v: Option<Value>) -> Result<Value, String> {
    match v {
        Some(v) => match (v.get("ok"), v.get("err").and_then(Value::as_str)) {
            (Some(ok), _) => Ok(ok.clone()),
            (None, Some(e)) => Err(e.to_string()),
            _ => Err(STOPPED.into()),
        },
        None => Err(STOPPED.into()),
    }
}

fn last_enc(l: &Last) -> Value {
    json!({
        "uuid": l.uuid, "limit": l.limit, "overloaded": l.overloaded,
        "resetsAt": t_opt(l.resets_at), "at": t_opt(l.at), "cwd": l.cwd,
        "kind": l.kind, "text": l.text, "stopReason": l.stop_reason,
    })
}

fn last_dec(v: &Value) -> Option<Last> {
    Some(Last {
        uuid: gs(v, "uuid")?,
        limit: gb(v, "limit")?,
        overloaded: gb(v, "overloaded")?,
        resets_at: t_opt_dec(v.get("resetsAt"))?,
        at: t_opt_dec(v.get("at"))?,
        cwd: gs_opt(v, "cwd")?,
        kind: gs(v, "kind")?,
        text: gs(v, "text")?,
        stop_reason: gs(v, "stopReason")?,
    })
}

fn listed_dec(s: &str) -> Listed {
    [
        Listed::Listed,
        Listed::Relisted,
        Listed::Unlistable,
        Listed::Held,
    ]
    .into_iter()
    .find(|l| l.as_str() == s)
    .unwrap_or(Listed::Unknown)
}

fn alerts_json(alerts: &[Alert]) -> Value {
    Value::Array(
        alerts
            .iter()
            .map(|a| json!({"event": a.event, "text": a.text, "priority": a.priority}))
            .collect(),
    )
}

impl LaneIo for JournalIo<'_> {
    fn now(&mut self) -> Instant {
        let a = self.step("now", Value::Null, &mut |io, _| t_enc(io.now()));
        let t = a.as_ref().and_then(t_dec).unwrap_or(self.last_now);
        self.last_now = t;
        t
    }
    fn culture(&self) -> &Culture {
        self.inner.culture()
    }
    fn zone(&self) -> Zone {
        self.inner.zone()
    }
    fn flavour(&self) -> Flavour {
        self.inner.flavour()
    }
    fn runs_overlap(&self) -> bool {
        self.overlap
    }
    /// The post-run never probes the lane.
    fn probe(&mut self, _job: &Value) -> Result<Probe, String> {
        Err("the post-run never probes the lane".into())
    }
    fn block(&mut self, job: &Value) -> Result<Option<Instant>, String> {
        let a = self.step("block", Value::Null, &mut |io, _| {
            enc_res(io.block(job).map(t_opt))
        });
        dec_res(a).map(|v| t_dec(&v))
    }
    fn status(&mut self) -> Page {
        let a = self.step("status", Value::Null, &mut |io, _| match io.status() {
            Page::Status(s) => json!({"status": s}),
            Page::NoAnswer => json!("none"),
        });
        match a {
            Some(v) => v
                .get("status")
                .and_then(Value::as_str)
                .map_or(Page::NoAnswer, |s| Page::Status(s.to_string())),
            None => Page::NoAnswer,
        }
    }
    fn log(&mut self, line: &str) {
        self.step("log", json!({"text": line}), &mut |io, _| {
            io.log(line);
            Value::Null
        });
    }
}

impl PostIo for JournalIo<'_> {
    fn prompt_landed(&mut self, job: &Value, prompt: &str) -> bool {
        let a = self.step("prompt_landed", Value::Null, &mut |io, _| {
            json!(io.prompt_landed(job, prompt))
        });
        a.and_then(|v| v.as_bool()).unwrap_or(false)
    }
    fn last_turn(&mut self, path: &str) -> Result<Option<Last>, String> {
        let a = self.step("last_turn", json!({"path": path}), &mut |io, _| {
            enc_res(
                io.last_turn(path)
                    .map(|o| o.as_ref().map_or(Value::Null, last_enc)),
            )
        });
        dec_res(a).map(|v| last_dec(&v))
    }
    fn config(&mut self) -> Value {
        self.step("config", Value::Null, &mut |io, _| io.config())
            .unwrap_or(Value::Null)
    }
    fn complete_job(&mut self, job: &mut Value, state: &str, result: &Value, why: &str) {
        let args = json!({"state": state, "why": why});
        let a = self.step("complete_job", args, &mut |io, _| {
            io.complete_job(job, state, result, why);
            job.clone()
        });
        // A move served from the journal is not made again, yet the Io's
        // memory of it (the write's jobs.log line, why a repeating job
        // ended) died with the chatqd that made it: the Io is told on a copy.
        if self.served {
            self.inner
                .complete_job(&mut job.clone(), state, result, why);
        }
        if let Some(j) = a {
            *job = j;
        }
    }
    fn set_job_state(&mut self, job: &mut Value, state: &str, why: &str) {
        let args = json!({"state": state, "why": why});
        let a = self.step("set_job_state", args, &mut |io, _| {
            io.set_job_state(job, state, why);
            job.clone()
        });
        // as [JournalIo::complete_job]
        if self.served {
            self.inner.set_job_state(&mut job.clone(), state, why);
        }
        if let Some(j) = a {
            *job = j;
        }
    }
    /// As [JournalIo::complete_job], the move made `-Existing`.
    fn complete_job_existing(&mut self, job: &mut Value, state: &str, result: &Value, why: &str) {
        let args = json!({"state": state, "why": why});
        let a = self.step("complete_job", args, &mut |io, _| {
            io.complete_job_existing(job, state, result, why);
            job.clone()
        });
        if self.served {
            self.inner
                .complete_job_existing(&mut job.clone(), state, result, why);
        }
        if let Some(j) = a {
            *job = j;
        }
    }
    /// As [JournalIo::set_job_state], the move made `-Existing`.
    fn set_job_state_existing(&mut self, job: &mut Value, state: &str, why: &str) {
        let args = json!({"state": state, "why": why});
        let a = self.step("set_job_state", args, &mut |io, _| {
            io.set_job_state_existing(job, state, why);
            job.clone()
        });
        if self.served {
            self.inner
                .set_job_state_existing(&mut job.clone(), state, why);
        }
        if let Some(j) = a {
            *job = j;
        }
    }
    fn auto_streak(&mut self, job: &Value) -> Stepped {
        let args = json!({"id": to_ps_string(get(Some(job), "id"))});
        let a = self.step("auto_streak", args, &mut |io, _| {
            let s = io.auto_streak(job);
            json!({"stopped": s.stopped, "line": s.line})
        });
        a.map_or_else(Stepped::default, |v| Stepped {
            stopped: gb(&v, "stopped").unwrap_or(false),
            line: gs_opt(&v, "line").flatten(),
        })
    }
    fn save_state(&mut self, w: &WatchState) {
        let diff = w_diff(&self.base_w, &w.to_w());
        self.w_apply(diff);
        self.step("save_state", Value::Null, &mut |io, live| {
            io.save_state(live);
            Value::Null
        });
    }
    fn board(&mut self) {
        self.step("board", Value::Null, &mut |io, _| {
            io.board();
            Value::Null
        });
    }
    fn run_outcome(&mut self, plan: &Plan) -> Result<Value, String> {
        let a = self.step("run_outcome", Value::Null, &mut |io, _| {
            enc_res(io.run_outcome(plan))
        });
        dec_res(a)
    }
    fn remove_cancel(&mut self, path: &Path) {
        self.step(
            "remove_cancel",
            json!({"path": path_s(path)}),
            &mut |io, _| {
                io.remove_cancel(path);
                Value::Null
            },
        );
    }
    fn close_permit_run(&mut self, job: &mut Value, permit: &PermitPlan) {
        let args = json!({"runId": permit.run_id});
        let a = self.step("close_permit_run", args, &mut |io, _| {
            io.close_permit_run(job, permit);
            job.clone()
        });
        if let Some(j) = a {
            *job = j;
        }
    }
    fn clear_permit_failure(&mut self) {
        self.step("clear_permit_failure", Value::Null, &mut |io, _| {
            io.clear_permit_failure();
            Value::Null
        });
    }
    fn new_chat_path(&mut self, job: &mut Value) {
        let a = self.step("new_chat_path", Value::Null, &mut |io, _| {
            io.new_chat_path(job);
            job.clone()
        });
        if let Some(j) = a {
            *job = j;
        }
    }
    fn held_title(&mut self, job: &mut Value) {
        let a = self.step("held_title", Value::Null, &mut |io, _| {
            io.held_title(job);
            job.clone()
        });
        if let Some(j) = a {
            *job = j;
        }
    }
    fn permit_log(&mut self, text: &str) {
        self.step("permit_log", json!({"text": text}), &mut |io, _| {
            io.permit_log(text);
            Value::Null
        });
    }
    fn save_permit_failure(&mut self, seq: &Value, why: &str) {
        let args = json!({"seq": seq, "why": why});
        self.step("save_permit_failure", args, &mut |io, _| {
            io.save_permit_failure(seq, why);
            Value::Null
        });
    }
    fn late_window(&mut self, job: &Value, run_start: Instant) -> Result<bool, String> {
        let a = self.step("late_window", Value::Null, &mut |io, _| {
            enc_res(io.late_window(job, run_start).map(|b| json!(b)))
        });
        dec_res(a).map(|v| v.as_bool().unwrap_or(false))
    }
    fn run_took(&mut self, path: &str, from: i64) -> Option<Took> {
        let a = self.step(
            "run_took",
            json!({"path": path, "from": from}),
            &mut |io, _| {
                io.run_took(path, from).map_or(
                    Value::Null,
                    |t| json!({"ultracode": t.ultracode, "effort": t.effort}),
                )
            },
        );
        let v = a?;
        if v.is_null() {
            return None;
        }
        Some(Took {
            ultracode: v.get("ultracode").and_then(Value::as_bool),
            effort: gs_opt(&v, "effort").flatten(),
        })
    }
    fn relist(&mut self, job: &Value) -> Result<Listed, String> {
        let a = self.step("relist", Value::Null, &mut |io, _| {
            enc_res(io.relist(job).map(|l| json!(l.as_str())))
        });
        dec_res(a).map(|v| listed_dec(v.as_str().unwrap_or("")))
    }
    fn idle_seconds(&mut self) -> Option<f64> {
        let a = self.step("idle_seconds", Value::Null, &mut |io, _| {
            json!(io.idle_seconds())
        });
        a.and_then(|v| v.as_f64())
    }
    fn show_fresh(&mut self, job: &Value, args: &ShowArgs) -> Result<Option<String>, String> {
        let a = self.step("show_fresh", json!({"jobId": args.job_id}), &mut |io, _| {
            enc_res(io.show_fresh(job, args).map(|o| json!(o)))
        });
        match a {
            // skipped: the default for "not known", so the alert
            // says to reload the window
            None => Ok(None),
            some => dec_res(some).map(|v| v.as_str().map(str::to_string)),
        }
    }
    fn reload_request(&mut self, title: &str, cwd: &str, kind: &str) {
        let args = json!({"title": title, "cwd": cwd, "kind": kind});
        self.step("reload_request", args, &mut |io, _| {
            io.reload_request(title, cwd, kind);
            Value::Null
        });
    }
    fn worktree_status(&mut self, entry: &Value) -> Status {
        let a = self.step("worktree_status", Value::Null, &mut |io, _| {
            let s = io.worktree_status(entry);
            json!({"exists": s.exists, "changes": s.changes, "ignored": s.ignored,
                   "commits": s.commits, "tip": s.tip, "error": s.error})
        });
        let Some(v) = a else {
            return Status::default();
        };
        Status {
            exists: gb(&v, "exists").unwrap_or(false),
            changes: v
                .get("changes")
                .and_then(Value::as_u64)
                .map_or(0, |n| usize::try_from(n).unwrap_or(0)),
            ignored: v
                .get("ignored")
                .and_then(Value::as_u64)
                .map_or(0, |n| usize::try_from(n).unwrap_or(0)),
            commits: v.get("commits").and_then(Value::as_i64).unwrap_or(0),
            tip: gs_opt(&v, "tip").flatten(),
            error: gs_opt(&v, "error").flatten(),
        }
    }
    fn job_log(&mut self, text: &str) {
        self.step("job_log", json!({"text": text}), &mut |io, _| {
            io.job_log(text);
            Value::Null
        });
    }
    fn write_job(&mut self, job: &Value, took: &str) {
        let args = json!({"job": job, "took": took});
        self.step("write_job", args, &mut |io, _| {
            io.write_job(job, took);
            Value::Null
        });
    }
    fn write_ended(&mut self, job: &Value, run: &Run) {
        let args = json!({"jobId": to_ps_string(get(Some(job), "id")), "state": to_ps_string(get(Some(job), "state"))});
        self.step("write_ended", args, &mut |io, _| {
            io.write_ended(job, run);
            Value::Null
        });
    }
    fn send_alerts(&mut self, alerts: &[Alert], tag: &str) -> bool {
        let args = json!({"tag": tag, "alerts": alerts_json(alerts)});
        let a = self.step("send_alerts", args, &mut |io, _| {
            json!(io.send_alerts(alerts, tag))
        });
        // skipped: the default for "not known"
        a.and_then(|v| v.as_bool()).unwrap_or(false)
    }
}

// ---- the walk, first or again ----------------------------------------------

/// How a post-run came out.
#[derive(Debug, PartialEq)]
pub enum Ended {
    /// finished: its alerts sent, the journal and the spool deleted
    Done(Post),
    /// [runpost::finish] threw: the journal and the spool are deleted, and
    /// the catch path (4.5) is the caller's, with `Post::alerts` (what
    /// had been sent before the throw) not yet sent
    Caught(Post),
    /// the journal could not go on, and was dropped with the reason: the job
    /// is `repair`'s where it is still `running`
    Dropped(String),
}

/// What a walk answers: how it ended and the chatqd.log lines it has for
/// `run #<seq>:`.
#[derive(Debug, PartialEq)]
pub struct Out {
    pub ended: Ended,
    pub lines: Vec<String>,
}

/// A post-run through its journal, from the beginning: the journal is written
/// whole (5.9 item 2), then [runpost::finish] runs through [JournalIo], then
/// the alerts go as one `once` call and the journal and the spool are deleted.
/// `world` is the run's `ran` besides the plan, W and `ran`. Where the lane
/// rule holds ([LaneIo::runs_overlap]) the journal says so, and every walk of
/// it, a resume too, takes the rule's calls: absent is off, as an older
/// chatqd's journal and every vector's.
pub fn post(
    env: &Env,
    inner: &mut dyn PostIo,
    live: &mut WatchState,
    plan: Plan,
    ran: Ran,
    mut world: Map<String, Value>,
) -> Out {
    if inner.runs_overlap() {
        world.insert(OVERLAP.into(), Value::Bool(true));
    }
    let first = Journal::new(env, plan, live, ran, world);
    // what the walk reads is what the file would give back, so a first run
    // and a resume see the same plan
    let j = match Journal::from_json(&first.to_json()) {
        Ok(j) => j,
        Err(e) => {
            return gave_up(
                &first,
                format!("the journal cannot be read back: {}", e.why()),
                Vec::new(),
            );
        }
    };
    if let Err(e) = save(env.files, &file(env.paths, &j.id), &j) {
        return gave_up(
            &j,
            format!("the journal cannot be written: {e}"),
            Vec::new(),
        );
    }
    drive(env, inner, live, j, Vec::new())
}

fn gave_up(j: &Journal, why: String, mut lines: Vec<String>) -> Out {
    lines.push(format!("run #{}: post-run journal dropped: {why}", j.seq));
    Out {
        ended: Ended::Dropped(why),
        lines,
    }
}

/// The walk over `j`, whose file is there: [runpost::finish], the alerts, the
/// deletes.
fn drive(
    env: &Env,
    inner: &mut dyn PostIo,
    live: &mut WatchState,
    j: Journal,
    mut lines: Vec<String>,
) -> Out {
    let path = file(env.paths, &j.id);
    let spool = j.spool();
    let (plan, ran) = (j.ran.plan.clone(), j.ran.ran);
    let tag = format!("#{}", j.seq);
    let seq = j.seq.clone();
    let mut snap = match WatchState::from_w(&j.ran.w) {
        Some(w) => w,
        None => {
            drop_files(env.files, &path, spool.as_deref());
            return gave_up(&j, "W as the journal holds it does not read".into(), lines);
        }
    };
    let base_w = j.ran.w.clone();
    let mut jio = JournalIo::new(inner, live, env.files, path.clone(), j);
    jio.die_at = env.die_at.map(str::to_string);
    let post = runpost::finish(&mut jio, &mut snap, &plan, &ran);
    let mut stopped = jio.stop.clone();
    let mut caught = false;
    if stopped.is_none() {
        if post.caught.is_some() {
            caught = true;
        } else if !post.alerts.is_empty() {
            jio.send_alert_step(&post.alerts, &tag);
            stopped = jio.stop.clone();
        }
    }
    lines.append(&mut jio.notes);
    drop(jio);
    // Where the walk threw, its W had been edited in place all the same,
    // and the catch path goes on with it: the walk's edits go to chatqd's W
    // here, there being no save for them to wait for.
    if caught {
        let _ = w_apply(live, &w_diff(&base_w, &snap.to_w()));
    }
    drop_files(env.files, &path, spool.as_deref());
    let ended = match (stopped, caught) {
        (Some(why), _) => {
            lines.push(format!("run #{seq}: post-run journal dropped: {why}"));
            Ended::Dropped(why)
        }
        (None, true) => Ended::Caught(post),
        (None, false) => Ended::Done(post),
    };
    Out { ended, lines }
}

// ---- the restart path ---------------------------------------------------------

/// What the restart path needs of chatqd.
pub trait Restart {
    /// The job by its exact id, as its file holds it now
    fn job(&mut self, id: &str) -> Option<Value>;
    /// The post-run's [PostIo] over what the run's end left, which the
    /// journal's `ran` holds
    fn post_io<'a>(&'a mut self, j: &Journal) -> Box<dyn PostIo + 'a>;
}

/// A journal the restart path looked at.
#[derive(Debug, PartialEq)]
pub struct Resumed {
    pub id: String,
    pub seq: String,
    pub out: Out,
}

fn last_entry(job: &Value) -> Option<&Value> {
    match get(Some(job), "history")? {
        Value::Array(a) => a.last(),
        other => Some(other),
    }
}

/// Whether the job write of `rec` is in the job as its file holds it: its
/// `startedAt` is the journal's (`started_at`) or the written job's own (a
/// held run's start was put back), its `state` is the write's, and its last
/// history entry has the write's state and `why` (`tookSay` included). Never
/// `at`: until 1.6.41 a `job-write` step stamped its own.
pub fn landed(job: &Value, started_at: &str, rec: &Rec) -> bool {
    let Some(want_job) = rec.args.get("job") else {
        return false;
    };
    let Some(want) = last_entry(want_job) else {
        return false;
    };
    let Some(have) = last_entry(job) else {
        return false;
    };
    let t = |v: &Value, k: &str| to_ps_string(get(Some(v), k));
    let began = to_ps_string(get(Some(job), "startedAt"));
    (began == started_at || began == t(want_job, "startedAt"))
        && ieq(&t(job, "state"), &t(want_job, "state"))
        && ieq(&t(have, "state"), &t(want, "state"))
        && t(have, "why") == t(want, "why")
}

/// `running` with the journal's `startedAt` and `runnerPid`: the job the
/// journal's run still holds.
fn still_running(job: Option<&Value>, j: &Journal) -> bool {
    let Some(job) = job else { return false };
    let t = |k: &str| to_ps_string(get(Some(job), k));
    ieq(&t("state"), "running")
        && t("startedAt") == j.started_at
        && t("runnerPid") == j.pid.to_string()
}

/// The journals a dead chatqd left, finished or dropped (5.9 "The restart
/// path"). Called after the lock is held and W loaded, before the loop's
/// first `repair`. `w` is chatqd's W, which a resumed post-run edits and
/// saves.
pub fn restart(env: &Env, w: &mut WatchState, host: &mut dyn Restart) -> Vec<Resumed> {
    let mut names: Vec<String> = env
        .files
        .list(&env.paths.native_dir())
        .into_iter()
        .filter(|n| n.starts_with("run-") && n.ends_with(".post.json"))
        .collect();
    names.sort();
    let mut done = Vec::new();
    for name in names {
        let path = env.paths.native_file(&name);
        let id = name
            .trim_start_matches("run-")
            .trim_end_matches(".post.json")
            .to_string();
        let left = |why: String| Resumed {
            id: id.clone(),
            seq: String::new(),
            out: Out {
                ended: Ended::Dropped(why.clone()),
                lines: vec![format!("post-run journal {name}: {why}")],
            },
        };
        let parsed = env
            .files
            .read(&path)
            .map_err(|e| Unread::Bad(format!("cannot be read: {e}")))
            .and_then(|t| {
                serde_json::from_str::<Value>(&t).map_err(|_| Unread::Bad("does not parse".into()))
            })
            .and_then(|v| Journal::from_json(&v));
        match parsed {
            Ok(j) => {
                let seq = j.seq.clone();
                let out = resume(env, w, host, &path, j);
                done.push(Resumed { id, seq, out });
            }
            Err(Unread::Version(why)) => done.push(left(format!("left on disk: {why}"))),
            Err(Unread::Bad(why)) => {
                env.files.set_aside(&path);
                done.push(left(format!("{why}, renamed .bad")));
            }
        }
    }
    done
}

fn dropped(
    files: &dyn Files,
    path: &Path,
    spool: Option<&Path>,
    j: &Journal,
    why: String,
    lines: Vec<String>,
) -> Out {
    drop_files(files, path, spool);
    gave_up(j, why, lines)
}

fn resume(
    env: &Env,
    w: &mut WatchState,
    host: &mut dyn Restart,
    path: &Path,
    mut j: Journal,
) -> Out {
    let spool = j.spool();
    let spool = spool.as_deref();
    let job = host.job(&j.id);
    // a job write found `doing` that landed is done: chatqd died between the
    // write and its mark
    let started = j.started_at.clone();
    for r in &mut j.calls {
        if r.class == Class::Guarded
            && r.state == Some(State::Doing)
            && job.as_ref().is_some_and(|job| landed(job, &started, r))
        {
            r.state = Some(State::Done);
            r.answer = Some(Value::Null);
        }
    }
    let guarded_done = j
        .calls
        .iter()
        .any(|r| r.class == Class::Guarded && r.state == Some(State::Done));
    if !guarded_done && !still_running(job.as_ref(), &j) {
        let why = "stale: the job is no longer the run it was written for".to_string();
        return dropped(env.files, path, spool, &j, why, Vec::new());
    }
    if j.chatq_version != env.version {
        let rest = if guarded_done {
            ": the rest is dropped"
        } else {
            ""
        };
        let why = format!(
            "written by chatqd {}, this is {}{rest}",
            j.chatq_version, env.version
        );
        return dropped(env.files, path, spool, &j, why, Vec::new());
    }
    if j.attempts >= MAX_ATTEMPTS {
        let why = format!("{} walks and still not done", j.attempts);
        return dropped(env.files, path, spool, &j, why, Vec::new());
    }
    j.attempts += 1;
    if let Err(e) = save(env.files, path, &j) {
        let why = format!("the journal cannot be written: {e}");
        return dropped(env.files, path, spool, &j, why, Vec::new());
    }
    let at = j
        .calls
        .iter()
        .position(|r| r.class != Class::Read && r.state != Some(State::Done))
        .unwrap_or(j.calls.len());
    let lines = vec![format!(
        "run #{}: post-run resumed at call {at} of {}",
        j.seq,
        j.calls.len()
    )];
    let mut io = host.post_io(&j);
    drive(env, &mut *io, w, j, lines)
}
