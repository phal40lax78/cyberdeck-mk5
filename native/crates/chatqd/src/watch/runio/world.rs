//! [RunWorld]: the one Io of a native run, which
//! [super::pre]'s `PreIo`, [super::post]'s `PostIo` and the gate's `LaneIo`
//! are all implemented on. It holds the host, and no W: nothing it does is a
//! step, so W stays with the run's callers.

use super::RunLive;
use crate::watch::Ctx;
use crate::watch::lane::LiveLane;
use crate::watch::looping::{Host, n_in_force};
use crate::watch::probe::Memo;
use crate::watch::run::{RunEnd, RunIo, open_json, seen_json};
use chatq_core::culture::Culture;
use chatq_core::journal;
use chatq_core::lane::{LaneIo, Page};
use chatq_core::probe::{Probe, Stopped};
use chatq_core::runlaunch::ExeFound;
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use chrono::Utc;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

/// What the post-run's one job write has to say of the move it made in
/// memory ([chatq_core::runpost::PostIo::complete_job] or `set_job_state`):
/// its jobs.log line, and why a repeating job ended.
#[derive(Clone, Debug)]
pub struct Moved {
    pub state: String,
    pub why: String,
    /// Some for Complete-ChatqJob, None for Set-ChatqJobState
    pub result: Option<Value>,
}

/// What a [RunWorld] keeps for one run's life, which the run's cell carries
/// from call to call while each call is given a new Io.
pub struct Kept {
    memo: Memo,
    exes: HashMap<String, ExeFound>,
    ended: Option<RunEnd>,
    fresh: bool,
    moved: Option<Moved>,
    id: String,
}

pub struct RunWorld<'a> {
    pub(super) h: &'a mut dyn Host,
    pub(super) ctx: &'a Ctx,
    pub(super) live: RunLive<'a>,
    memo: Memo,
    /// the job's `#<seq>` and id, which its log lines and alerts name
    pub(super) seq: String,
    pub(super) id: String,
    /// the CLIs the run was found, one a provider
    exes: HashMap<String, ExeFound>,
    ended: Option<RunEnd>,
    /// the job was read from its file just now, not held since a write of it
    /// (`Stamp::read`)
    pub(super) fresh: bool,
    pub(super) moved: Option<Moved>,
}

impl<'a> RunWorld<'a> {
    pub fn new(h: &'a mut dyn Host, ctx: &'a Ctx) -> RunWorld<'a> {
        RunWorld {
            h,
            ctx,
            live: RunLive::from_ctx(ctx),
            memo: Memo::new(ctx),
            seq: String::new(),
            id: String::new(),
            exes: HashMap::new(),
            ended: None,
            fresh: false,
            moved: None,
        }
    }

    /// The Io of a post-run that resumes after chatqd died: the run's end as
    /// the journal's `world` holds it.
    pub fn resumed(mut self, j: &journal::Journal) -> RunWorld<'a> {
        self.seq = j.seq.clone();
        self.id = j.id.clone();
        self.ended = RunEnd::from_world(&j.ran.world);
        self
    }

    /// `provider`'s CLI and its version ([Host::find_cli]), looked for once a
    /// run. The version is read into the run's own [Memo], not chatqd's: a
    /// CLI upgraded in place keeps its path, and the next run must see it.
    pub(super) fn exe_for(&mut self, provider: &str) -> ExeFound {
        if let Some(found) = self.exes.get(provider) {
            return found.clone();
        }
        let found = self.h.find_cli(provider, &mut self.memo.versions);
        self.exes.insert(provider.to_string(), found.clone());
        found
    }

    /// [Get-ChatqJobPath](src/queue.ps1): the file the job is in, "" for none.
    pub(super) fn job_path(&self, id: &str) -> String {
        let p = &self.ctx.p;
        chatq_core::jobs::files_with_id(&p.queue_dir(), id, self.ctx.fl)
            .first()
            .map(|n| p.queue_dir().join(n).to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// `$script:ChatClaudeHome`
    pub(super) fn claude_home(&self) -> String {
        self.live.env_home.to_string_lossy().into_owned()
    }
}

impl RunIo for RunWorld<'_> {
    fn host(&mut self) -> &mut dyn Host {
        &mut *self.h
    }

    fn set_seq(&mut self, seq: &str) {
        self.seq = seq.to_string();
    }

    fn ended(&mut self, end: RunEnd) {
        self.ended = Some(end);
    }

    fn keep(&mut self) -> Kept {
        Kept {
            memo: std::mem::replace(&mut self.memo, Memo::new(self.ctx)),
            exes: std::mem::take(&mut self.exes),
            ended: self.ended.take(),
            fresh: std::mem::take(&mut self.fresh),
            moved: self.moved.take(),
            id: std::mem::take(&mut self.id),
        }
    }

    fn restore(&mut self, k: Kept) {
        self.memo = k.memo;
        self.exes = k.exes;
        self.ended = k.ended;
        self.fresh = k.fresh;
        self.moved = k.moved;
        self.id = k.id;
    }

    fn world(&self) -> Map<String, Value> {
        let mut m = Map::new();
        let Some(e) = &self.ended else {
            return m;
        };
        m.insert("st".into(), e.st.to_json());
        m.insert(
            "proc".into(),
            e.proc.as_ref().map_or(Value::Null, |p| {
                json!({
                    "exitCode": p.exit_code,
                    "stdErr": p.std_err,
                    "stopped": p.stopped.map(Stopped::word),
                    "pid": p.pid,
                    "stderrPath": e.spool.as_ref().map(|s| s.to_string_lossy().into_owned()),
                })
            }),
        );
        m.insert("runAt".into(), json!(e.run_at.map(stamp_utc)));
        m.insert("jsonlFrom".into(), json!(e.jsonl_from));
        m.insert("jsonlTo".into(), json!(e.jsonl_to));
        m.insert("seen".into(), seen_json(&e.seen));
        m.insert("open".into(), open_json(&e.open));
        m
    }
}

impl RunWorld<'_> {
    /// What [super::post]'s `run_outcome` reads of the run's end.
    pub(super) fn run_end(&self) -> Option<&RunEnd> {
        self.ended.as_ref()
    }
}

impl LaneIo for RunWorld<'_> {
    fn now(&mut self) -> Instant {
        Utc::now()
    }

    fn culture(&self) -> &Culture {
        &self.ctx.culture
    }

    fn zone(&self) -> Zone {
        Zone::Local
    }

    fn flavour(&self) -> Flavour {
        self.ctx.fl
    }

    fn probe(&mut self, job: &Value) -> Result<Probe, String> {
        LiveLane::new(self.ctx, &mut self.memo).probe(job)
    }

    fn block(&mut self, job: &Value) -> Result<Option<Instant>, String> {
        LiveLane::new(self.ctx, &mut self.memo).block(job)
    }

    fn status(&mut self) -> Page {
        LiveLane::new(self.ctx, &mut self.memo).status()
    }

    fn log(&mut self, line: &str) {
        self.ctx.wlog(line);
    }

    /// Runs side by side end into one lane: its rule holds.
    /// At N = 1 it is off, so the sequential post-run is the same by construction,
    /// not by the argument that it finds nothing to keep. N is the one the
    /// loop picks by ([n_in_force]); a `parallel` lowered to 1 while runs go
    /// switches the rule off for their post-runs.
    fn runs_overlap(&self) -> bool {
        n_in_force(self.ctx) > 1
    }
}
