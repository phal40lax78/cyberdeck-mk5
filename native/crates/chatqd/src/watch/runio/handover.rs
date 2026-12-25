//! [RunHandover]: [chatq_core::handover::HandoverIo] for chatqd.
//! The registry, the process table, the window's
//! note and the judging again are [RunLive]'s methods; the clock, the sleep,
//! watcher.log and data/run-state are the real ones.

use super::RunLive;
use chatq_core::handover::{self, Handed, HandoverIo, Waits};
use chatq_core::jobstore::new_guid;
use chatq_core::live::stop::Parent;
use chatq_core::live::types::Entry;
use chatq_core::log::add_log_line;
use chatq_core::prelive::LiveAction;
use chatq_core::runstate::{self, Phase, Run, Stamp};
use chatq_core::time::Instant;
use chrono::Utc;
use serde_json::Value;
use std::time::Duration;

pub struct RunHandover<'a> {
    live: &'a RunLive<'a>,
    /// [Get-ChatqJobPath](src/queue.ps1): the file the job was read from
    job_path: String,
    /// the job was read from its file just now, not held since the start
    /// (`Stamp::read`)
    read: bool,
}

impl<'a> RunHandover<'a> {
    pub fn new(live: &'a RunLive<'a>, job_path: &str, read: bool) -> RunHandover<'a> {
        RunHandover {
            live,
            job_path: job_path.to_string(),
            read,
        }
    }

    /// Test-ChatqHandoverOn over the config, and the `handoverOff` seam.
    #[allow(dead_code)] // pre.rs asks the seam itself; its test pins it
    pub fn on(&self, cfg: &Value) -> bool {
        handover::on(cfg, self.live.seams.handover_off)
    }

    /// The waits: the real ones, or the `handoverWait` seam's.
    pub fn waits(&self) -> Waits {
        self.live.seams.handover_waits.unwrap_or_default()
    }

    /// Invoke-ChatqHandover ([handover::handover]).
    pub fn run(&mut self, job: &Value, live: &[Entry], run: &mut Run) -> Result<Handed, String> {
        let (p, fl, w) = (self.live.p, self.live.fl, self.waits());
        handover::handover(self, p, fl, job, live, run, &w)
    }
}

impl HandoverIo for RunHandover<'_> {
    fn now(&mut self) -> Instant {
        Utc::now()
    }

    fn sleep(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn write_run_state(&mut self, job: &Value, run: &Run) -> String {
        let at = Stamp {
            id: new_guid(),
            runner_pid: std::process::id(),
            now: Utc::now(),
            zone: self.live.zone,
            job_path: self.job_path.clone(),
            read: self.read,
        };
        runstate::write(self.live.p, self.live.fl, job, Phase::Handover, run, &at)
    }

    fn parent_of(&mut self, e: &Entry) -> Result<Option<Parent>, String> {
        self.live.parent_of(e)
    }

    fn still_there(&mut self, home: &str, sid: &str, pids: &[i32]) -> Result<Vec<i32>, String> {
        self.live.still_there(home, sid, pids)
    }

    fn idle_ended(&mut self, sid: &str, host_pid: i32, host_start: Option<Instant>) {
        self.live.idle_ended(sid, host_pid, host_start);
    }

    fn live_sessions(&mut self, home: &str) -> Result<Vec<Entry>, String> {
        self.live.live_sessions(home)
    }

    fn live_action(&mut self, job: &Value, live: &[Entry]) -> LiveAction {
        self.live.live_action(job, live, Utc::now())
    }

    fn wlog(&mut self, text: &str) {
        let _ = add_log_line(&self.live.p.log_dir(), "watcher.log", text, Utc::now());
    }
}
