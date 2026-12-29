//! native/vectors/timers.json through chatqd's own loop: [run] on a [Fake]
//! host with the case's scripted clock, its jobs and its answers. The fake
//! records what PowerShell's stubs recorded, at the same points: `repair` as
//! the loop starts, `held summary`, `auto` and `stray` where their gates are
//! asked, `soon` at the soon gate, `poll <MinSeconds>` at the reply poll,
//! `block <lane>` and `run #<seq>` at their steps, the keep-awake, state,
//! board and wait calls, and each watcher.log line. So the answer is the one
//! chatq-core/tests/timers_vectors.rs gives.
//!
//! A case with `openPasses` is replayed whole, the poll a stub as the PS
//! case has it: this proves the loop's wiring of the poll, not the poll
//! (watch/reply.rs's tests do).
//!
//! The same fake also holds the loop to what no vector pins: the respawn
//! after `queue empty`, a failed step's recorded attempt, the gate-failure
//! path, the soon pre-gate (SPEC 2.4, 3.6) and a job its own id does not
//! find.

use super::{Exit, Host, listen_after_empty, run};
use crate::cli::run::{Ev, Line, RunKey};
use crate::cli::version::Versions;
use crate::watch::permittick::PermitAsk;
use crate::watch::reply::PollArgs;
use crate::watch::run::{Pick, RunLook};
use chatq_core::gates::{self, BlockedLane, UsageSoon};
use chatq_core::jobs::{self, Written};
use chatq_core::json;
use chatq_core::lane::{Alert, Gate, Verdict};
use chatq_core::runlaunch::ExeFound;
use chatq_core::runpre::PreAlert;
use chatq_core::spare::{self, Spare};
use chatq_core::state::{Blocked, WatchState};
use chatq_core::time::{Flavour, Instant, Zone, parse_stamp_in, stamp_utc};
use chatq_core::timers;
use chrono::{FixedOffset, TimeDelta, TimeZone, Utc};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io;
use std::time::{Duration, SystemTime};

#[path = "../../../chatq-core/tests/common/mod.rs"]
mod common;

/// An input's list, empty when the case has none.
fn list<'a>(input: &'a Value, field: &str) -> &'a [Value] {
    input
        .get(field)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn seconds(input: &Value, field: &str) -> Vec<i64> {
    list(input, field)
        .iter()
        .map(|v| v.as_i64().expect("a whole number"))
        .collect()
}

/// The world the loop sees, scripted, and what it did there.
struct Fake {
    fl: Flavour,
    start: Instant,
    script: Vec<Instant>,
    /// passes begun, 1-based once the first is
    pass: usize,
    now: Instant,
    held: bool,
    /// a fresh `-Now` is waiting in data/wake
    wake: bool,
    /// passes with the reply window open
    open: Vec<i64>,
    /// passes whose poll acted on something, and the poll's cadence
    polled: Vec<i64>,
    poll_seconds: u32,
    /// the respawn case: the window opens from this call on, whatever the pass
    open_from_call: Option<usize>,
    calls: usize,
    strays: usize,
    soon_at: Option<Instant>,
    /// the reping gate holds, and what each look for a reminder answers: the next
    /// time in seconds from the start, or none
    reping_gate: bool,
    reping_next: Vec<Option<i64>>,
    /// what each job for spare quota waits for, by job id
    spare: Vec<(String, Spare)>,
    /// the soon gate's due keys, and data/usage-alerts.json as read
    soon_due: Vec<String>,
    usage_alerts: Option<Value>,
    /// the effects that fail, and what failing a job writes
    fail: Vec<&'static str>,
    failed_as: Option<Written>,
    /// each job, and whether its run is over
    jobs: Vec<(Value, bool)>,
    before: Vec<String>,
    passes: Vec<(i64, Vec<String>)>,
    after: Vec<String>,
    /// past the stop or `queue empty`: what follows is the exit
    leaving: bool,
    /// every record in its order
    trail: Vec<String>,
    /// the block each [Host::start_run] was given as `was`, and its alerts
    given: Vec<(Option<Blocked>, usize)>,
    /// what the lane's gate lets a job through with: the block it had, and
    /// how many alerts it has to send
    lane_was: Option<Blocked>,
    lane_alerts: usize,
    /// how long the trail was at each [Host::resume]
    resumed_at: Vec<usize>,
    /// N, and the runs the look holds: a run
    /// lasts `lasts` seconds of the fake's clock (none: it ends at once), and
    /// what the look does to it is in `notes`, apart from the trail, which
    /// the vector's cases compare
    slots: u32,
    lasts: Vec<(String, i64)>,
    cells: Vec<FakeCell>,
    /// events the runs will send, by the clock's time
    queue: Vec<(Instant, Ev)>,
    next_key: RunKey,
    notes: Vec<String>,
    /// the wait each [Host::event] was asked for
    waits: Vec<Duration>,
    /// `data/stop` and `data/restart` come at these times; a run that ignores
    /// the stop goes on to its end; N is lowered to `lower.1` at `lower.0`
    stop_at: Option<Instant>,
    restart_at: Option<Instant>,
    ignore_stop: bool,
    lower: Option<(Instant, u32)>,
    /// a `data/wake` that changes at this time, and the word in it
    wake_late: Option<Instant>,
    word: &'static str,
    /// jobs queued at these times, with no wake written (a phone reply, the
    /// chatq command): they join `jobs` at the first read from then on
    arrivals: Vec<(Instant, Value)>,
    /// fields set on the job of that id once the clock is at the time
    edits: Vec<(Instant, String, Value)>,
    /// the ids whose cancel file is there
    cancel: HashSet<String>,
    /// how long a run's finish takes on the clock, and whether failing a job
    /// ends it (a replay of one pass leaves it queued, as PowerShell's stub)
    finish_secs: i64,
    closes: bool,
    /// the seqs whose runs find their lane stopped, or ask a permit
    limited: HashSet<String>,
    asking: HashSet<String>,
    /// the seqs whose finish blocks their lane for that long, as a limited
    /// post-run's write does (the real write is chatq-core's lane rule)
    blocks: Vec<(String, TimeDelta)>,
    /// verdicts of the gate for a job by seq in place of Allowed
    verdicts: Vec<(String, Gate)>,
    /// each pick's `confirm` call, by seq
    confirmed: Vec<String>,
    /// what state.json would hold at each [Host::save_state]: W's own writer
    /// given the runs the fake holds and N
    states: Vec<Value>,
    /// seconds a wait with no event leaves the clock short by: a steady
    /// clock and the wall clock part (the look's `timed_out`)
    drift: i64,
}

/// A run the fake holds: what the loop's look did to it.
struct FakeCell {
    key: RunKey,
    seq: String,
    ended: bool,
    stopped: bool,
    by_stop: bool,
}

impl Fake {
    fn new(fl: Flavour, start: Instant, script: Vec<Instant>) -> Fake {
        Fake {
            fl,
            start,
            script,
            pass: 0,
            now: start,
            held: false,
            wake: false,
            open: Vec::new(),
            polled: Vec::new(),
            poll_seconds: 20,
            open_from_call: None,
            calls: 0,
            strays: 0,
            soon_at: None,
            reping_gate: false,
            reping_next: Vec::new(),
            spare: Vec::new(),
            soon_due: Vec::new(),
            usage_alerts: None,
            fail: Vec::new(),
            failed_as: None,
            jobs: Vec::new(),
            before: Vec::new(),
            passes: Vec::new(),
            after: Vec::new(),
            leaving: false,
            trail: Vec::new(),
            given: Vec::new(),
            lane_was: None,
            lane_alerts: 0,
            resumed_at: Vec::new(),
            slots: 1,
            lasts: Vec::new(),
            cells: Vec::new(),
            queue: Vec::new(),
            next_key: 1,
            notes: Vec::new(),
            waits: Vec::new(),
            stop_at: None,
            restart_at: None,
            ignore_stop: false,
            lower: None,
            wake_late: None,
            word: "now",
            arrivals: Vec::new(),
            edits: Vec::new(),
            cancel: HashSet::new(),
            finish_secs: 0,
            closes: false,
            limited: HashSet::new(),
            asking: HashSet::new(),
            blocks: Vec::new(),
            verdicts: Vec::new(),
            confirmed: Vec::new(),
            states: Vec::new(),
            drift: 0,
        }
    }

    fn of_case(input: &Value, fl: Flavour) -> Fake {
        // the case's zone, a fixed offset, as timers_vectors.rs reads it
        let m = input["utcOffsetMinutes"]
            .as_i64()
            .expect("utcOffsetMinutes");
        let zone = Zone::Fixed(FixedOffset::east_opt(m as i32 * 60).expect("an offset"));
        let start = parse_stamp_in(input["start"].as_str().expect("a start"), fl, zone)
            .expect("a start stamp");
        let script = seconds(input, "passes")
            .iter()
            .map(|s| start + TimeDelta::seconds(*s))
            .collect();
        let mut h = Fake::new(fl, start, script);
        h.held = input["held"].as_bool().unwrap_or(false);
        h.open = seconds(input, "openPasses");
        h.polled = seconds(input, "polledPasses");
        if let Some(s) = input.get("pollSeconds").and_then(Value::as_u64) {
            h.poll_seconds = u32::try_from(s).expect("a cadence");
        }
        h.strays = list(input, "strayFiles").len();
        h.soon_at = input
            .get("soonSeconds")
            .and_then(Value::as_i64)
            .map(|s| start + TimeDelta::seconds(s));
        h.jobs = list(input, "jobs")
            .iter()
            .map(|j| (j.clone(), false))
            .collect();
        h
    }

    fn cell(&mut self, key: RunKey) -> &mut FakeCell {
        self.cells
            .iter_mut()
            .find(|c| c.key == key)
            .expect("a run of this loop")
    }

    /// The id of the job whose run is `key`
    fn id_of(&mut self, key: RunKey) -> String {
        let seq = self.cell(key).seq.clone();
        let (job, _) = (self.jobs.iter())
            .find(|(j, _)| j["seq"].as_i64().is_some_and(|n| n.to_string() == seq))
            .expect("a job of the case");
        job["id"].as_str().unwrap_or_default().to_string()
    }

    fn rec(&mut self, s: impl Into<String>) {
        let s = s.into();
        self.trail.push(s.clone());
        if self.leaving {
            self.after.push(s);
        } else if let Some((_, fired)) = self.passes.last_mut() {
            fired.push(s);
        } else {
            self.before.push(s);
        }
    }

    fn job(&mut self, id: &str) -> &mut (Value, bool) {
        self.jobs
            .iter_mut()
            .find(|(j, _)| j["id"] == id)
            .expect("a step for a job of the case")
    }

    fn answer(&self) -> Value {
        let passes: Vec<Value> = self
            .passes
            .iter()
            .map(|(at, fired)| json!({"at": at, "fired": fired}))
            .collect();
        json!({"before": self.before, "passes": passes, "after": self.after})
    }
}

impl Host for Fake {
    fn now(&mut self) -> Instant {
        self.now
    }
    fn flavour(&self) -> Flavour {
        self.fl
    }
    /// The pass marker, as the vector's held-waiting stub is:
    /// it moves the clock, and the last scripted pass leaves a stop.
    fn take_stop(&mut self) -> bool {
        if self.pass == self.script.len() || self.stop_at.is_some_and(|t| self.now >= t) {
            return true;
        }
        self.pass += 1;
        self.now = self.script[self.pass - 1];
        let at = (self.now - self.start).num_seconds();
        self.passes.push((at, Vec::new()));
        false
    }
    fn stop_waiting(&mut self) -> bool {
        self.stop_at.is_some_and(|t| self.now >= t)
    }
    fn take_restart(&mut self) -> bool {
        self.restart_waiting()
    }
    fn restart_waiting(&mut self) -> bool {
        self.restart_at.is_some_and(|t| self.now >= t)
    }
    fn parallel(&mut self) -> u32 {
        self.slots
    }
    /// A fill is a pass of its own: its own bucket of what fired.
    fn count_pass(&mut self) {
        let at = (self.now - self.start).num_seconds();
        self.passes.push((at, Vec::new()));
    }
    /// A timers case has no wake; the wake case has a fresh `now` in it.
    fn wake_mtime(&mut self) -> Option<SystemTime> {
        if self.wake {
            return Some(SystemTime::from(self.start));
        }
        let late = self.wake_late.filter(|t| self.now >= *t);
        late.map(SystemTime::from)
    }
    fn wake_word(&mut self) -> String {
        self.word.into()
    }
    fn wake_seen(&mut self) {}
    fn jobs(&mut self) -> Vec<Value> {
        let now = self.now;
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.arrivals)
            .into_iter()
            .partition(|(at, _)| now >= *at);
        self.arrivals = later;
        self.jobs.extend(due.into_iter().map(|(_, j)| (j, false)));
        let (edit, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.edits)
            .into_iter()
            .partition(|(at, _, _)| now >= *at);
        self.edits = later;
        for (_, id, fields) in edit {
            for (j, _) in self.jobs.iter_mut().filter(|(j, _)| j["id"] == id) {
                for (k, v) in fields.as_object().into_iter().flatten() {
                    j[k] = v.clone();
                }
            }
        }
        let open = self.jobs.iter().filter(|(_, done)| !done);
        open.map(|(j, _)| j.clone()).collect()
    }
    /// each job of that id's `file`, else `<id>.json`
    fn job_files(&mut self, id: &str) -> Vec<String> {
        let of_id = self
            .jobs
            .iter()
            .filter(|(j, _)| json::ieq(&json::to_ps_string(json::get(Some(j), "id")), id));
        of_id
            .map(|(j, _)| {
                j["file"]
                    .as_str()
                    .map_or(format!("{id}.json"), str::to_string)
            })
            .collect()
    }
    /// The timers vector stubs the confirmation to `$true`: allowed, no
    /// reset to tell of, no alert, and nothing logged.
    fn confirm(&mut self, _w: &mut WatchState, job: &Value) -> Verdict {
        let seq = job["seq"].to_string();
        self.confirmed.push(seq.clone());
        let given = self.verdicts.iter().position(|(s, _)| *s == seq);
        let gate = match given {
            Some(i) => self.verdicts.remove(i).1,
            None => Gate::Allowed {
                was: self.lane_was.clone(),
            },
        };
        let alert = || Alert {
            event: "limited",
            text: "the lane's".into(),
            priority: 1,
        };
        Verdict {
            gate,
            alerts: (0..self.lane_alerts).map(|_| alert()).collect(),
        }
    }
    fn resume(&mut self, _w: &mut WatchState) {
        self.resumed_at.push(self.trail.len());
    }
    /// What a run records. It ends after `lasts` seconds, or at once, and its
    /// own end is W saved and the board written, which the loop does itself
    /// after any other pass ([Host::run_finish]).
    fn start_run(&mut self, _w: &mut WatchState, pick: &Pick) -> Option<RunKey> {
        let job = self.job(pick.id);
        job.1 = true;
        let seq = job.0["seq"].clone();
        assert_eq!(pick.seq, seq.to_string());
        self.given.push((pick.was.cloned(), pick.alerts.len()));
        self.rec(format!("run #{seq}"));
        let key = self.next_key;
        self.next_key += 1;
        let secs = self
            .lasts
            .iter()
            .find(|(i, _)| i == pick.id)
            .map_or(0, |l| l.1);
        let end = self.now + TimeDelta::seconds(secs);
        self.queue.push((end, Ev::End(key)));
        self.queue.sort_by_key(|(at, _)| *at);
        self.notes.push(format!("start #{seq}"));
        self.cells.push(FakeCell {
            key,
            seq: seq.to_string(),
            ended: false,
            stopped: false,
            by_stop: false,
        });
        Some(key)
    }
    /// The first event due within `wait`: the clock moves to it. None: the
    /// clock moves by the wait.
    fn event(&mut self, wait: Duration) -> Option<Ev> {
        self.waits.push(wait);
        self.notes.push(format!("turn {}", wait.as_secs()));
        let by = self.now + TimeDelta::from_std(wait).expect("a wait");
        let got = if self.queue.first().is_some_and(|(at, _)| *at <= by) {
            let (at, ev) = self.queue.remove(0);
            self.now = self.now.max(at);
            Some(ev)
        } else {
            // a clock that counts a whole CHECK short (time sync): only a full CHECK wait loses time
            let lost = if wait >= crate::cli::run::CHECK {
                self.drift
            } else {
                0
            };
            self.now = by - TimeDelta::seconds(lost);
            None
        };
        if let Some((at, n)) = self.lower
            && self.now >= at
        {
            self.slots = n;
            self.lower = None;
        }
        got
    }
    fn took(&mut self, _line: &Line) {
        self.notes.push("dropped a line".into());
    }
    fn run_line(&mut self, key: RunKey, _line: &Line) {
        let seq = self.cell(key).seq.clone();
        self.notes.push(format!("line #{seq}"));
    }
    fn run_end(&mut self, key: RunKey) {
        self.cell(key).ended = true;
    }
    fn run_look(&mut self, key: RunKey) -> RunLook {
        let (limited, asking) = (self.limited.clone(), self.asking.clone());
        let c = self.cell(key);
        RunLook {
            over: c.ended || c.stopped,
            asking: asking.contains(&c.seq),
            lane_stopped: c.ended || limited.contains(&c.seq),
        }
    }
    fn run_permit(&mut self, key: RunKey, _w: &mut WatchState, _now: Instant) {
        let c = self.cell(key);
        assert!(
            !c.ended && !c.stopped,
            "a look at run #{} that is over",
            c.seq
        );
        let seq = c.seq.clone();
        self.notes.push(format!("permit #{seq}"));
    }
    fn run_by_stop(&mut self, key: RunKey) {
        let c = self.cell(key);
        assert!(
            !c.ended && !c.stopped,
            "a stop of run #{} that is over",
            c.seq
        );
        let (seq, first) = (c.seq.clone(), !c.by_stop);
        c.by_stop = true;
        if first {
            self.notes.push(format!("by_stop #{seq}"));
        }
    }
    fn run_check(&mut self, key: RunKey, _now: Instant) {
        let id = self.id_of(key);
        let cancelled = self.cancel.contains(&id);
        let ignore = self.ignore_stop;
        let c = self.cell(key);
        assert!(
            !c.ended && !c.stopped,
            "a check of run #{} that is over",
            c.seq
        );
        if cancelled || (c.by_stop && !ignore) {
            c.stopped = true;
            let seq = c.seq.clone();
            self.notes.push(format!("stopped #{seq}"));
        }
    }
    fn run_finish(&mut self, key: RunKey, w: &mut WatchState) {
        let i = self.cells.iter().position(|c| c.key == key).expect("a run");
        let seq = self.cells.remove(i).seq;
        if let Some((_, span)) = self.blocks.iter().find(|(s, _)| *s == seq) {
            let n: i64 = seq.parse().expect("a number seq");
            let job = (self.jobs.iter().map(|(j, _)| j))
                .find(|j| j["seq"] == n)
                .expect("the run's job");
            let until = self.now + *span;
            let lane = gates::lane(job);
            let kind = json!("five_hour");
            let at = Some(self.now);
            let source = json!("run");
            w.set_blocked(
                &lane,
                Blocked {
                    until,
                    kind,
                    source,
                    at,
                },
            );
        }
        self.notes.push(format!("finish #{seq}"));
        self.now += TimeDelta::seconds(self.finish_secs);
        self.rec("state");
        self.rec("board");
    }
    fn usage_soon(
        &mut self,
        _blocked: &[BlockedLane],
        _queued: &[Value],
        _sent: &[String],
        tried_at: Option<Instant>,
        now: Instant,
    ) -> UsageSoon {
        self.rec("soon");
        // the gate's retry wait, which the real gate holds a due key to
        let held = tried_at.filter(|t| now - *t < TimeDelta::minutes(gates::HELD_RETRY_MINUTES));
        let (next, due) = match held {
            Some(t) if !self.soon_due.is_empty() => (
                Some(t + TimeDelta::minutes(gates::HELD_RETRY_MINUTES)),
                Vec::new(),
            ),
            _ => (self.soon_at, self.soon_due.clone()),
        };
        UsageSoon { next, due }
    }
    fn spare(&mut self, _queued: &[Value], _now: Instant) -> Vec<(String, Spare)> {
        self.spare.clone()
    }
    fn reply_open(&mut self) -> bool {
        let Some(from) = self.open_from_call else {
            return self.open.contains(&(self.pass as i64));
        };
        self.calls += 1;
        let o = self.calls >= from;
        // as PowerShell prints a bool
        self.rec(format!("reply open: {}", if o { "True" } else { "False" }));
        o
    }
    fn poll_seconds(&mut self) -> u32 {
        self.poll_seconds
    }
    /// The stub's record, and 1 on a pass that acted
    fn poll(&mut self, _w: &mut WatchState, min_seconds: u32, args: &PollArgs) -> u32 {
        // a run's look's poll is the runs' one, tagged with the one run's `#<seq>`, none with several
        if args.quick {
            let tag = args.alert_job.as_deref().unwrap_or("-");
            self.notes.push(format!("poll {min_seconds} {tag}"));
            return 0;
        }
        // the loop's own poll, whose record is `poll <min_seconds>`
        assert_eq!(*args, PollArgs::loop_poll());
        self.rec(format!("poll {min_seconds}"));
        u32::from(self.polled.contains(&(self.pass as i64)))
    }
    /// What the vector's case was given for the listen text: no window time
    fn listen_text(&mut self) -> String {
        "until".into()
    }
    fn repair(&mut self) {
        self.rec("repair");
    }
    fn held_due(&mut self, tried_at: Option<Instant>) -> bool {
        if self.held {
            self.rec("held summary");
        }
        // the gate's 5-minute wait after a failed try
        self.held && tried_at.is_none_or(|t| self.now - t >= TimeDelta::minutes(5))
    }
    fn reping_due(&mut self) -> bool {
        self.reping_gate
    }
    fn reping(&mut self, _w: &mut WatchState) -> Option<Instant> {
        self.rec("reping");
        (!self.reping_next.is_empty())
            .then(|| self.reping_next.remove(0))
            .flatten()
            .map(|s| self.start + TimeDelta::seconds(s))
    }
    /// The line written for each answer that landed.
    fn ask_landed(&mut self, w: &mut WatchState, _quick: bool, _tag: Option<&str>) {
        for (rid, at) in w.ask_sent() {
            if at.is_some_and(|a| timers::ask_landed_due(a, self.now)) {
                let sent = w.take_ask_sent(&rid);
                let name = sent.as_ref().and_then(|e| e["Title"].as_str());
                let name = name.unwrap_or("the chat");
                self.rec(format!("reply log: ask {rid} {name}: landed"));
            }
        }
    }
    fn auto_wanted(&mut self) -> bool {
        self.rec("auto");
        true
    }
    /// No record: `auto_wanted` has recorded the gate, as the scan's stub did.
    fn auto_scan(&mut self) {}
    /// The gate's record, then the loop's own line, as the old stray gate
    /// and step recorded them (kept so the replay trail stays byte-identical).
    fn stray_sweep(&mut self) {
        self.rec("stray");
        if self.strays > 0 {
            let n = self.strays;
            self.rec(format!(
                "log: removed {n} stray file(s) and folder(s) from data/queue"
            ));
        }
    }
    /// `block <lane>`, and the lane stamped as scanned; a scan in `fail` is
    /// a read that threw, which leaves `scanned_at` for the loop to stamp.
    fn block_scan(&mut self, job: &Value, w: &mut WatchState) -> Result<(), String> {
        if self.fail.contains(&"block") {
            self.rec("block step failed");
            return Err("the read threw".into());
        }
        let lane = gates::lane(job);
        self.rec(format!("block {lane}"));
        w.scanned_at.set(&lane, stamp_utc(self.now).into());
        Ok(())
    }
    fn usage_alerts(&mut self) -> Option<Value> {
        assert!(!self.soon_due.is_empty(), "no soon key is due in a replay");
        self.usage_alerts.clone()
    }
    fn clear_defer(&mut self, id: &str) -> io::Result<Written> {
        self.rec(format!("clear deferUntil {id}"));
        Ok(Written::Left)
    }
    /// A failure as [jobs::fail_complete] writes it is recorded by its
    /// reason, any other end by its state.
    fn finish(&mut self, id: &str, state: &str, why: &str, result: Value) -> io::Result<Written> {
        let Some(written) = self.failed_as.clone() else {
            unreachable!("a gate of {id} failed")
        };
        if self.closes {
            self.job(id).1 = true;
        }
        let reason = result["reason"]
            .as_str()
            .and_then(|r| r.strip_prefix("chatq error: "));
        match reason {
            Some(r) if state == "failed" && why == jobs::FAIL_WHY => {
                self.rec(format!("fail {id}: {r}"));
            }
            _ => self.rec(format!("end {id}: {state} - {why}")),
        }
        Ok(written)
    }
    /// Recorded for a repeating job: the real one looks at `every` itself.
    fn repeat(&mut self, job: &Value, why: &str) {
        if json::truthy(job.get("every")) {
            let id = job["id"].as_str().unwrap_or_default();
            self.rec(format!("repeat {id} - {why}"));
        }
    }
    fn find_cli(&mut self, _provider: &str, _versions: &mut Versions) -> ExeFound {
        unreachable!("the replay starts no run")
    }
    fn permit_tick(&mut self, _w: &mut WatchState, _ask: PermitAsk) -> bool {
        unreachable!("a replay's runs are the fake's own: no gate opens")
    }
    /// What the alert steps' stubs recorded, now per alert and under the
    /// job's `#<seq>`: `alert` in `fail` is a send that did not run.
    fn send_alerts(&mut self, alerts: &[PreAlert], _job: Option<&Value>, tag: &str) -> bool {
        if self.fail.contains(&"alert") {
            self.rec("alert failed");
            return false;
        }
        for a in alerts {
            self.rec(format!("alert {tag} {}", a.text));
        }
        true
    }
    fn held_summary(&mut self, _w: &mut WatchState) -> bool {
        if self.fail.contains(&"held") {
            self.rec("held failed");
            return false;
        }
        true
    }
    /// The send a due key not on file asks for: a failed one is a claim that
    /// threw, which sets the retry's time as the real one does.
    fn soon_send(
        &mut self,
        w: &mut WatchState,
        _lane: &BlockedLane,
        _queued: &[Value],
    ) -> Result<bool, String> {
        if self.fail.contains(&"soon") {
            self.rec("soon failed");
            w.set_soon_tried_at(self.now);
            return Err("the lock is held".into());
        }
        self.rec("soon send");
        Ok(true)
    }
    fn usage_reset(&mut self, _job: &Value, _was: &Blocked, tag: &str) -> bool {
        self.rec(format!("reset {tag}"));
        true
    }
    fn awake(&mut self, on: bool) {
        self.rec(if on { "awake on" } else { "awake off" });
    }
    fn save_state(&mut self, w: &WatchState) {
        self.rec("state");
        // the set in start order, by the job each cell was started for
        let id_of = |c: &FakeCell| {
            let seq: Value = serde_json::from_str(&c.seq).unwrap_or_default();
            let job = self.jobs.iter().find(|(j, _)| j["seq"] == seq);
            job.and_then(|(j, _)| j["id"].as_str()).map(str::to_string)
        };
        let runs: Vec<String> = self.cells.iter().filter_map(id_of).collect();
        let state = w.to_json(1, "v", self.now, &runs, self.slots);
        self.states.push(state);
    }
    fn board(&mut self) {
        self.rec("board");
    }
    fn wait(&mut self, until: Instant) {
        let s = (until - self.now).num_seconds();
        self.rec(format!("wait {s}"));
    }
    fn wlog(&mut self, text: &str) {
        // the stop is the way out: what follows it is the exit
        if text == "stop requested" {
            self.leaving = true;
        }
        self.rec(format!("log: {text}"));
        if text == "queue empty" {
            // never while a run goes
            assert!(self.cells.is_empty(), "queue empty beside a run");
            self.leaving = true;
        }
    }
    /// A timers case writes none, so a line here fails its comparison.
    fn dlog(&mut self, text: &str) {
        self.rec(format!("chatqd.log: {text}"));
    }
}

/// W as a case starts it: each of its `asks` sent `ageSeconds` before the
/// start, as the PowerShell case fills `$script:ChatqAskSent`.
fn w_of_case(input: &Value, start: Instant) -> WatchState {
    let mut w = WatchState::default();
    let asks: Vec<Value> = list(input, "asks")
        .iter()
        .map(|a| {
            let at = start - TimeDelta::seconds(a["ageSeconds"].as_i64().expect("an age"));
            json!({"k": a["rid"], "v": {
                "_type": "hashtable", "Rid": a["rid"], "At": stamp_utc(at), "ToolUseId": "tu1",
                "Answers": [], "Transcript": "chat.jsonl", "SessionId": "s1", "Title": a.get("title"),
            }})
        })
        .collect();
    w.caches.insert("ChatqAskSent".into(), Value::Array(asks));
    w
}

/// [super::super::run]'s finally, as far as the fake sees it: keep-awake
/// off and the state saved; then, after `queue empty`, its look for a
/// window opened as it left.
fn finish(h: &mut Fake, w: &WatchState, exit: &Exit) -> bool {
    h.awake(false);
    h.save_state(w);
    matches!(exit, Exit::Empty) && listen_after_empty(h)
}

#[test]
fn timers() {
    let mut r = common::Report::new("timers");
    let (mut replayed, mut open) = (0, 0);
    for case in common::load("timers") {
        // the run's tick is not the loop's: chatq-core's timers_vectors.rs
        // replays it, and chatqd's own tick (run/tests.rs) replays it where
        // [Cell::tick] has it
        if case.input["kind"] == "inrun" {
            continue;
        }
        for fl in case.flavours() {
            // a run is [Host::start_run], and it ends at once
            let mut h = Fake::of_case(&case.input, fl);
            let mut w = w_of_case(&case.input, h.start);
            let exit = run(&mut h, &mut w);
            // the journals of a dead run are looked at once, before the repair
            if h.resumed_at != [0] {
                r.fail(
                    &case,
                    fl,
                    "the journal resume is not once, before the repair",
                );
            }
            let respawn = finish(&mut h, &w, &exit);
            if matches!(exit, Exit::Restart) || respawn || w.handoff {
                r.fail(&case, fl, "the loop did not end as it does in PS");
                continue;
            }
            r.check(&case, fl, &h.answer());
            replayed += 1;
            open += usize::from(!h.open.is_empty());
        }
    }
    eprintln!("timers: {replayed} replayed, {open} of them with the reply window open");
    r.finish();
}

/// The respawn after the queue empties, the window asked per call: shut at the
/// pass's look and at the empty recheck, open by the look after the lock is
/// let go.
#[test]
fn the_respawn_after_queue_empty_asks_the_window_per_call() {
    let start = Utc.with_ymd_and_hms(2026, 10, 15, 9, 0, 0).unwrap();
    let mut h = Fake::new(Flavour::Desktop, start, vec![start]);
    h.open_from_call = Some(3);
    let mut w = WatchState::default();
    let exit = run(&mut h, &mut w);
    assert!(matches!(exit, Exit::Empty));
    let respawn = finish(&mut h, &w, &exit);
    let got: Vec<&str> = h
        .trail
        .iter()
        .filter(|s| s.starts_with("reply open: ") || s.starts_with("log: "))
        .map(String::as_str)
        .collect();
    // the PS check's sequence, less what watch::run does itself: its
    // `started` line, its `stopped` line just before the last look, and the
    // one watcher it starts when finish says so
    let want = [
        "reply open: False",
        "reply open: False",
        "log: queue empty",
        "reply open: True",
        "log: a phone alert went out as this watcher left - starting another to listen",
    ];
    assert_eq!(got, want);
    assert!(respawn, "one watcher started");
}

/// A case's input with one Claude job, `more` merged in.
fn input_with(job: Value, more: Value) -> Value {
    let mut input = json!({
        "start": "2026-10-15T09:00:00.0000000Z", "utcOffsetMinutes": 0, "passes": [0], "jobs": [job],
    });
    for (k, v) in more.as_object().into_iter().flatten() {
        input[k] = v.clone();
    }
    input
}

/// A job that waits till evening, so no pass picks it.
fn waiting_job() -> Value {
    json!({"id": "j1", "seq": 1, "state": "queued", "title": "chat 1", "provider": "claude",
           "notBefore": "2026-10-15T21:00:00.0000000Z"})
}

/// SPEC 3.6 "Failure", decision 3 of 2026-10-18: a block scan or a held
/// summary that failed counts as tried, so the next pass does not run it
/// again.
#[test]
fn a_failed_step_records_its_attempt() {
    let more = json!({"passes": [0, 10], "held": true});
    let input = input_with(waiting_job(), more);
    let mut h = Fake::of_case(&input, Flavour::Desktop);
    h.fail = vec!["block", "held"];
    let mut w = w_of_case(&input, h.start);
    assert!(matches!(run(&mut h, &mut w), Exit::Stopped));
    let tried = |line: &str| h.trail.iter().filter(|s| *s == line).count();
    let runs = [tried("block step failed"), tried("held failed")];
    assert_eq!(runs, [1, 1], "{:?}", h.trail);
    assert_eq!(w.scanned_at.date("claude"), Some(h.start));
    assert_eq!(w.summary_tried_at(), Some(h.start));
}

/// SPEC 2.4: a gate that fails (a CLI that does not start). The line; the
/// job failed only while still open; then, only for a job so failed, its next
/// copy where it repeats and its alert under `#<seq>`; and an alert that does
/// not go is the host's to say in chatqd.log, not the loop's.
#[test]
fn a_gate_that_fails_fails_its_job_once() {
    let job =
        json!({"id": "j1", "seq": 1, "state": "queued", "title": "chat 1", "provider": "claude"});
    let why = "claude did not start: gone";
    let alert = format!("alert #1 chat 1 \u{00B7} chatq error: {why}");
    let mut repeats = job.clone();
    repeats["every"] = json!("2h");
    let cases: [(Written, Vec<&'static str>, Vec<String>); 4] = [
        // still queued as it was: held
        (
            Written::Left,
            vec![],
            vec![
                "chatqd.log: #1: its job file could not be written - left queued, tried again every minute"
                    .into(),
            ],
        ),
        (
            Written::Saved(repeats),
            vec![],
            vec!["repeat j1 - chatq error".into(), alert.clone()],
        ),
        (Written::Saved(job.clone()), vec![], vec![alert]),
        (
            Written::Saved(job.clone()),
            vec!["alert"],
            vec!["alert failed".into()],
        ),
    ];
    for (written, fail, tail) in cases {
        let mut h = Fake::of_case(&input_with(job.clone(), json!({})), Flavour::Desktop);
        h.fail = fail;
        h.verdicts = vec![("1".into(), Gate::Failed(why.into()))];
        h.closes = matches!(written, Written::Saved(_));
        h.failed_as = Some(written);
        let mut w = WatchState {
            current: Some("j1".into()),
            ..Default::default()
        };
        run(&mut h, &mut w);
        let from = h
            .trail
            .iter()
            .position(|s| s.starts_with("log: #1 error"))
            .expect("a gate");
        let to = from
            + h.trail[from..]
                .iter()
                .position(|s| s == "state")
                .expect("a save");
        let mut want = vec![format!("log: #1 error: {why}"), format!("fail j1: {why}")];
        want.extend(tail);
        assert_eq!(h.trail[from..to], want[..]);
        assert_eq!(w.current, None);
    }
}

/// A lane blocked until the epoch minute `min`, as [gates::soon_key] names it
/// `s|<lane>|<min>`: what a due key is looked up by.
fn block(w: &mut WatchState, lane: &str, min: i64) {
    let until = Utc.timestamp_opt(min * 60, 0).unwrap();
    let kind = json!("usage");
    let at = None;
    let source = Value::Null;
    w.set_blocked(
        lane,
        Blocked {
            until,
            kind,
            source,
            at,
        },
    );
}

/// SPEC 3.6 "Pre-gates", soon: a due key data/usage-alerts.json already
/// holds, in any case, is recorded as sent with no send; any other due key
/// is [Host::soon_send]'s, once each.
#[test]
fn a_heads_up_already_on_file_is_sent_no_more() {
    for (due, steps) in [
        (vec!["s|claude|1"], 0),
        (vec!["s|claude|1", "s|codex|2"], 1),
    ] {
        let mut h = Fake::of_case(&input_with(waiting_job(), json!({})), Flavour::Desktop);
        h.soon_due = due.iter().map(|k| k.to_string()).collect();
        h.usage_alerts = Some(json!({"S|CLAUDE|1": "2026-10-15T08:00:00.0000000Z"}));
        let mut w = WatchState::default();
        block(&mut w, "claude", 1);
        block(&mut w, "codex", 2);
        run(&mut h, &mut w);
        let n = h.trail.iter().filter(|s| *s == "soon send").count();
        assert_eq!(n, steps, "{due:?}: {:?}", h.trail);
        assert_eq!(w.usage_sent(), ["s|claude|1"], "{due:?}");
    }
}

/// SPEC 3.6 "Pre-gates", soon: a send that threw is not tried again for the
/// retry wait the held summary has, and the loop wakes for the end of it, not
/// the 15 minutes' cap; then it is tried again.
#[test]
fn a_failed_soon_send_waits_to_be_tried_again() {
    let more = json!({"passes": [0, 120, 301]});
    let mut h = Fake::of_case(&input_with(waiting_job(), more), Flavour::Desktop);
    h.soon_due = vec!["s|claude|1".into()];
    h.fail = vec!["soon"];
    let mut w = WatchState::default();
    block(&mut w, "claude", 1);
    assert!(matches!(run(&mut h, &mut w), Exit::Stopped));
    let got: Vec<&str> = h
        .trail
        .iter()
        .map(String::as_str)
        .filter(|s| s.starts_with("soon failed") || s.starts_with("wait "))
        .collect();
    // pass 1 sends it and waits for the retry; pass 2 is held to it, and
    // waits out the rest; pass 3 is 301 s on, so it goes again
    let want = [
        "soon failed",
        "wait 300",
        "wait 180",
        "soon failed",
        "wait 300",
    ];
    assert_eq!(got, want, "{:?}", h.trail);
    assert_eq!(w.soon_tried_at(), Some(h.start + TimeDelta::seconds(301)));
}

/// A queued job its own id does not find: two files holding one id, and a
/// blank id. Each is passed over with no step, said once in watcher.log with
/// its files, while the job after it runs and the passes after wait. Before,
/// the pick found nothing and the next pass picked the same job at once: a
/// step a pass, every pass.
#[test]
fn a_job_its_own_id_does_not_find_is_passed_over() {
    let job = |id: &str, seq: u32, file: &str| {
        json!({"id": id, "seq": seq, "state": "queued", "title": format!("chat {seq}"),
               "provider": "claude", "file": file})
    };
    let input = json!({
        "start": "2026-10-15T09:00:00.0000000Z", "utcOffsetMinutes": 0, "passes": [0, 60, 120],
        "jobs": [job("d", 1, "a.json"), job("d", 2, "b.json"), job(" ", 3, "blank.json"), job("g", 4, "g.json")],
    });
    let mut h = Fake::of_case(&input, Flavour::Desktop);
    let mut w = WatchState::default();
    assert!(matches!(run(&mut h, &mut w), Exit::Stopped));
    let got: Vec<&str> = h
        .trail
        .iter()
        .map(String::as_str)
        .filter(|s| {
            s.starts_with("log: ")
                || s.starts_with("block ")
                || s.starts_with("run ")
                || s.starts_with("wait ")
        })
        .collect();
    let lost = "does not find one job - left queued, not run, until that is put right";
    let want = [
        format!("log: a.json, b.json: the id 'd' {lost}"),
        format!("log: blank.json: the id ' ' {lost}"),
        "block claude".into(),
        "run #4".into(),
        "wait 900".into(),
        "wait 900".into(),
        "log: stop requested".into(),
    ];
    assert_eq!(got, want);
    // the three are left queued, not failed, not written
    assert_eq!(h.jobs.iter().filter(|(_, done)| !done).count(), 3);
}

/// The `-Now` wake clears a deferral only of a job its own id finds, and by
/// that id: two files sharing an id are both left, as the loop leaves them,
/// while a job in a file not named for it is found, and so cleared.
#[test]
fn the_now_wake_leaves_a_job_its_own_id_does_not_find() {
    let job = |id: &str, seq: u32, file: &str| {
        json!({"id": id, "seq": seq, "state": "queued", "title": format!("chat {seq}"),
               "provider": "claude", "file": file, "deferUntil": "2026-10-15T21:00:00.0000000Z"})
    };
    let input = json!({
        "start": "2026-10-15T09:00:00.0000000Z", "utcOffsetMinutes": 0, "passes": [0],
        "jobs": [job("d", 1, "a.json"), job("d", 2, "b.json"), job("m", 3, "copy-of-m.json"), job("g", 4, "g.json")],
    });
    let mut h = Fake::of_case(&input, Flavour::Desktop);
    h.wake = true;
    let mut w = WatchState::default();
    assert!(matches!(run(&mut h, &mut w), Exit::Stopped));
    let got: Vec<&str> = h
        .trail
        .iter()
        .map(String::as_str)
        .filter(|s| s.starts_with("clear ") || s.starts_with("log: woken"))
        .collect();
    assert_eq!(
        got,
        [
            "clear deferUntil m",
            "clear deferUntil g",
            "log: woken: -Now"
        ]
    );
}

/// What a run did that the reping tests look at.
fn reping_trail(h: &Fake) -> Vec<&str> {
    let keep =
        |s: &&str| s.starts_with("reping") || s.starts_with("wait ") || s.starts_with("log: queue");
    h.trail.iter().map(String::as_str).filter(keep).collect()
}

/// A time the look for a reminder gives keeps the watcher up with no job
/// queued, for the idle wait (15 minutes at most), and it looks again when
/// that time has come; with none given it leaves.
#[test]
fn a_reminder_to_come_keeps_the_watcher_up() {
    let input = json!({"start": "2026-10-15T09:00:00.0000000Z", "utcOffsetMinutes": 0, "passes": [0, 600, 1500]});
    let mut h = Fake::of_case(&input, Flavour::Desktop);
    h.reping_gate = true;
    h.reping_next = vec![Some(600), Some(4000), None];
    let mut w = WatchState::default();
    assert!(matches!(run(&mut h, &mut w), Exit::Empty));
    let want = [
        "reping",
        "wait 600",
        "reping",
        "wait 900",
        "reping",
        "log: queue empty",
    ];
    assert_eq!(reping_trail(&h), want, "{:?}", h.trail);
}

/// No gate, no look: the loop leaves as it always did. A look that gives no
/// time lets it leave too.
#[test]
fn no_reminder_to_come_lets_the_watcher_leave() {
    let input =
        json!({"start": "2026-10-15T09:00:00.0000000Z", "utcOffsetMinutes": 0, "passes": [0]});
    let mut h = Fake::of_case(&input, Flavour::Desktop);
    assert!(matches!(
        run(&mut h, &mut WatchState::default()),
        Exit::Empty
    ));
    assert_eq!(reping_trail(&h), ["log: queue empty"]);
    let mut h = Fake::of_case(&input, Flavour::Desktop);
    h.reping_gate = true;
    assert!(matches!(
        run(&mut h, &mut WatchState::default()),
        Exit::Empty
    ));
    assert_eq!(reping_trail(&h), ["reping", "log: queue empty"]);
}

/// With jobs waiting, a reminder due sooner than the 15 minutes caps the
/// wait; a pass inside a minute of the last look, before its time, asks
/// nothing and keeps the time.
#[test]
fn a_reminder_caps_the_wait_and_the_look_is_not_every_pass() {
    let more = json!({"passes": [0, 30, 90]});
    let mut h = Fake::of_case(&input_with(waiting_job(), more), Flavour::Desktop);
    h.reping_gate = true;
    h.reping_next = vec![Some(200), None];
    let mut w = WatchState::default();
    assert!(matches!(run(&mut h, &mut w), Exit::Stopped));
    let want = ["reping", "wait 200", "wait 170", "reping", "wait 900"];
    assert_eq!(reping_trail(&h), want, "{:?}", h.trail);
}

/// What a run did that the spare-quota tests look at.
fn spare_trail(h: &Fake) -> Vec<&str> {
    let keep =
        |s: &&str| s.starts_with("wait ") || s.starts_with("awake ") || s.starts_with("run ");
    h.trail.iter().map(String::as_str).filter(keep).collect()
}

/// A queued job for spare quota, `whenSpare` on it.
fn spare_job() -> Value {
    json!({"id": "j1", "seq": 1, "state": "queued", "title": "chat 1", "provider": "claude",
           "whenSpare": 30})
}

/// `-WhenSpare`: a job waiting for the start of its spare minutes is not
/// picked, the loop wakes for that time (not the 15 minutes' cap when it is
/// sooner), the machine is kept awake for it as for a reset, and the pass at
/// the time picks it.
#[test]
fn a_spare_quota_job_waits_for_its_start_and_runs_then() {
    let input = input_with(spare_job(), json!({"passes": [0, 600]}));
    let mut h = Fake::of_case(&input, Flavour::Desktop);
    let start = h.start + TimeDelta::seconds(600);
    h.spare = vec![(
        "j1".into(),
        Spare {
            until: start,
            kind: spare::Kind::Starts,
        },
    )];
    let mut w = WatchState::default();
    assert!(matches!(run(&mut h, &mut w), Exit::Stopped));
    let want = ["awake on", "wait 600", "awake on", "run #1"];
    assert_eq!(&spare_trail(&h)[..4], want, "{:?}", h.trail);
}

/// A start far off is waited for in the loop's 15 minutes' steps, kept awake
/// for only within 6 hours, as any wait is.
#[test]
fn a_far_spare_start_waits_in_steps_and_a_very_far_one_lets_the_machine_sleep() {
    for (hours, awake) in [(3, "awake on"), (7, "awake off")] {
        let input = input_with(spare_job(), json!({"passes": [0]}));
        let mut h = Fake::of_case(&input, Flavour::Desktop);
        let until = h.start + TimeDelta::hours(hours);
        h.spare = vec![(
            "j1".into(),
            Spare {
                until,
                kind: spare::Kind::Starts,
            },
        )];
        run(&mut h, &mut WatchState::default());
        assert_eq!(
            spare_trail(&h)[..2],
            [awake, "wait 900"],
            "{hours} h: {:?}",
            h.trail
        );
    }
}

/// With no usage figure the job only looks again: the wake is its recheck,
/// and the machine is not held awake for a figure that may never come.
#[test]
fn a_spare_quota_job_with_no_figure_looks_again_and_holds_nothing_awake() {
    let input = input_with(spare_job(), json!({"passes": [0]}));
    let mut h = Fake::of_case(&input, Flavour::Desktop);
    let until = h.start + TimeDelta::minutes(spare::RECHECK_MINUTES);
    h.spare = vec![(
        "j1".into(),
        Spare {
            until,
            kind: spare::Kind::NoFigure,
        },
    )];
    run(&mut h, &mut WatchState::default());
    assert_eq!(
        spare_trail(&h)[..2],
        ["awake off", "wait 300"],
        "{:?}",
        h.trail
    );
    assert!(!h.trail.iter().any(|s| s.starts_with("run ")));
}

/// A recheck is only the job's own wait: a later -At of the job still wins
/// and is held awake for, and a job sent now ignores the wait altogether.
#[test]
fn a_spare_wait_gives_way_to_a_later_time_and_to_send_now() {
    let until = |h: &Fake| h.start + TimeDelta::minutes(5);
    let mut h = Fake::of_case(
        &input_with(waiting_job(), json!({"passes": [0]})),
        Flavour::Desktop,
    );
    let late = json!({"id": "j1", "seq": 1, "state": "queued", "title": "chat 1",
        "provider": "claude", "whenSpare": 30, "notBefore": "2026-10-15T09:10:00.0000000Z"});
    h.jobs = vec![(late, false)];
    h.spare = vec![(
        "j1".into(),
        Spare {
            until: until(&h),
            kind: spare::Kind::NoWindow,
        },
    )];
    run(&mut h, &mut WatchState::default());
    assert_eq!(
        spare_trail(&h)[..2],
        ["awake on", "wait 600"],
        "{:?}",
        h.trail
    );

    let now_job = json!({"id": "j1", "seq": 1, "state": "queued", "title": "chat 1",
        "provider": "claude", "whenSpare": 30, "sendNow": true});
    let mut h = Fake::of_case(
        &input_with(now_job, json!({"passes": [0]})),
        Flavour::Desktop,
    );
    h.spare = vec![(
        "j1".into(),
        Spare {
            until: until(&h),
            kind: spare::Kind::Starts,
        },
    )];
    run(&mut h, &mut WatchState::default());
    assert!(h.trail.iter().any(|s| s == "run #1"), "{:?}", h.trail);
}

/// A job that is sent at the first pass.
fn runnable_job() -> Value {
    json!({"id": "j1", "seq": 1, "state": "queued", "title": "chat 1", "provider": "claude"})
}

fn the_block() -> Blocked {
    let until = Utc.with_ymd_and_hms(2026, 10, 15, 8, 0, 0).unwrap();
    Blocked {
        until,
        kind: json!("limit"),
        source: json!("probe"),
        at: Some(until - TimeDelta::hours(1)),
    }
}

/// A job the lane let through is [Host::start_run]'s,
/// with the block the lane had and the gate's alerts, and no step runs
/// it; the run's own end saves W and writes the board, so the loop does not
/// again.
#[test]
fn a_run_is_given_the_lanes_block_and_alerts() {
    let mut h = Fake::of_case(&input_with(runnable_job(), json!({})), Flavour::Desktop);
    h.lane_was = Some(the_block());
    h.lane_alerts = 2;
    run(&mut h, &mut WatchState::default());
    assert_eq!(h.given, [(Some(the_block()), 2)], "{:?}", h.trail);
    let from = h.trail.iter().position(|s| s == "run #1").expect("a run");
    assert_eq!(h.trail[from..from + 3], ["run #1", "state", "board"]);
    assert_eq!(
        h.trail.iter().filter(|s| *s == "board").count(),
        1,
        "the run's board and no other: {:?}",
        h.trail
    );
}

// the loop with runs side by side
#[path = "timers_replay/cells.rs"]
mod cells;

#[test]
fn a_stop_written_as_the_watcher_left_starts_no_other_one() {
    let start = Utc.with_ymd_and_hms(2026, 10, 15, 9, 0, 0).unwrap();
    let mut h = Fake::new(Flavour::Desktop, start, vec![start]);
    h.open_from_call = Some(3);
    let mut w = WatchState::default();
    let exit = run(&mut h, &mut w);
    assert!(matches!(exit, Exit::Empty));
    h.stop_at = Some(h.now);
    assert!(!finish(&mut h, &w, &exit));
    assert!(h.stop_waiting(), "the stop stays");
}

#[test]
fn listening_only_marks_the_state_and_writes_the_board_coming_in() {
    let start = Utc.with_ymd_and_hms(2026, 10, 15, 9, 0, 0).unwrap();
    let script = (0..4).map(|i| start + TimeDelta::seconds(20 * i)).collect();
    let mut h = Fake::new(Flavour::Desktop, start, script);
    h.open = vec![1, 2, 3];
    let mut w = WatchState::default();
    run(&mut h, &mut w);
    let count = |line: &str| h.trail.iter().filter(|s| *s == line).count();
    assert_eq!(count("awake on"), 0, "{:?}", h.trail);
    assert_eq!(count("log: listening for phone replies until"), 1);
    assert_eq!(count("poll 20"), 3);
    // once coming in, once going out
    assert_eq!(count("board"), 2, "{:?}", h.trail);
    let first = h.states.first().expect("a state");
    assert_eq!(first["listening"], json!(true));
    assert!(!w.listening);
}

#[test]
fn a_reply_window_already_past_is_not_listened_on() {
    let start = Utc.with_ymd_and_hms(2026, 10, 15, 9, 0, 0).unwrap();
    let mut h = Fake::new(Flavour::Desktop, start, vec![start]);
    let mut w = WatchState::default();
    assert!(matches!(run(&mut h, &mut w), Exit::Empty));
    let waited = h.trail.iter().any(|s| s.starts_with("wait "));
    let listened = h.trail.iter().any(|s| s.contains("listening"));
    assert!(!waited && !listened, "{:?}", h.trail);
    assert!(h.trail.iter().any(|s| s == "log: queue empty"));
}

#[test]
fn another_jobs_spare_wait_or_one_already_over_holds_nothing() {
    let job = json!({"id": "j1", "seq": 1, "state": "queued", "title": "chat 1",
        "provider": "claude", "whenSpare": 30});
    for (id, secs) in [("j2", 300), ("j1", -60)] {
        let input = input_with(job.clone(), json!({"passes": [0]}));
        let mut h = Fake::of_case(&input, Flavour::Desktop);
        let until = h.start + TimeDelta::seconds(secs);
        let kind = spare::Kind::Starts;
        h.spare = vec![(id.into(), Spare { until, kind })];
        run(&mut h, &mut WatchState::default());
        assert!(h.trail.iter().any(|s| s == "run #1"), "{id}: {:?}", h.trail);
    }
}
