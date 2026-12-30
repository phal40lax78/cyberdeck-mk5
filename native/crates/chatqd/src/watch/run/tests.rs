//! run_job over scripted Ios: the real
//! [RunWorld] over a scratch tool folder, a [Host] stub that records what
//! it is asked, and either a scripted [RunProc] or `fake-cli` under the real
//! process. A process start takes seconds on a loaded PC and the tick's
//! first look is [CHECK] (5 s) after a silent start, so no test here
//! assumes a fast one.

use super::*;
use crate::cli::version::Versions;
use crate::fakecli;
use crate::seams::Seams;
use crate::watch::looping::Live;
use crate::watch::runio::RunWorld;
use crate::watch::{Args, Ctx};
use chatq_core::culture::Culture;
use chatq_core::gates::{BlockedLane, UsageSoon};
#[cfg(windows)]
use chatq_core::hooklive::Tool;
use chatq_core::jobs::{self, Written};
use chatq_core::journal::{self, Disk};
use chatq_core::lane::{Gate, Verdict};
use chatq_core::paths::Paths;
use chatq_core::runlaunch::ExeFound;
use chatq_core::runpre::PreAlert;
use chatq_core::time::{Zone, parse_stamp_in};
use chrono::{TimeDelta, Utc};
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

const ID: &str = "j1";
const SEQ: &str = "7";

fn ctx(name: &str) -> Ctx {
    let r = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/chatqd-run")
        .join(name);
    let _ = fs::remove_dir_all(&r);
    fs::create_dir_all(&r).unwrap();
    let root = std::path::absolute(r)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    Ctx {
        p: Paths::new(&root),
        pid: 4242,
        fl: Flavour::Core,
        culture: Culture::invariant(),
        seams: Seams::default(),
        args: Args {
            root,
            script: "x.ps1".into(),
            ps: "pwsh".into(),
            culture: None,
        },
    }
}

/// A queued new Claude chat, its prompt file beside it, working in the
/// tool's own folder.
fn queue_job(c: &Ctx, prompt: &str) {
    queue_job_as(c, (ID, SEQ), prompt);
}

/// [queue_job] for the job `(id, seq)`, one of several.
fn queue_job_as(c: &Ctx, (id, seq): (&str, &str), prompt: &str) {
    let q = c.p.queue_dir();
    fs::create_dir_all(&q).unwrap();
    let job = json!({
        "id": id,
        "seq": seq,
        "title": "the chat",
        "state": "queued",
        "kind": "new",
        "provider": "claude",
        "cwd": c.args.root,
        "promptFile": format!("{id}.md"),
        "created": stamp_utc(Utc::now()),
        "history": [],
    });
    fs::write(q.join(format!("{id}.json")), job.to_string()).unwrap();
    fs::write(q.join(format!("{id}.md")), prompt).unwrap();
}

fn job_file(c: &Ctx) -> Value {
    let b = fs::read(c.p.queue_dir().join(format!("{ID}.json"))).unwrap();
    serde_json::from_slice(&b).unwrap()
}

/// What the stub saw: the permission ticks, the alerts sent (the
/// tag they were sent under, and the id of the job as the file held it), the
/// resets, the `dlog` lines, and the counts of the saves and the boards.
#[derive(Default)]
struct Seen {
    /// how often the answers were asked after
    asks: usize,
    permits: u32,
    /// how many times the CLI was looked for
    finds: u32,
    sent: Vec<(String, PreAlert, Option<String>)>,
    resets: Vec<String>,
    dlog: Vec<String>,
    saves: u32,
    boards: u32,
    /// the minimum seconds of each poll the tick made
    polls: Vec<u32>,
    /// the why of each job whose next copy was asked for
    repeats: Vec<String>,
}

struct StubHost<'a> {
    c: &'a Ctx,
    seen: Seen,
    /// what `find_cli` finds, None for no CLI
    exe: Option<String>,
    /// `stop_waiting` answers this; a panic when `boom`
    stop: bool,
    boom: bool,
    /// the clock's lead, which `stop_waiting` sets to `late`: the tick's
    /// look at the stop file comes just before its look at the deadline
    skew: TimeDelta,
    late: Option<TimeDelta>,
    /// the `runTimeout` seam
    timeout: Option<Duration>,
    /// a scripted clock, where a test wants one; the poll window open, and
    /// the phone asked for the board (a poll every 10 s)
    clock: Option<Instant>,
    replying: bool,
    hot: bool,
}

impl<'a> StubHost<'a> {
    fn new(c: &'a Ctx) -> StubHost<'a> {
        StubHost {
            c,
            seen: Seen::default(),
            exe: Some(fakecli::exe().to_string_lossy().into_owned()),
            stop: false,
            boom: false,
            skew: TimeDelta::zero(),
            late: None,
            timeout: None,
            clock: None,
            replying: false,
            hot: false,
        }
    }

    fn saves_and_boards(&self) -> bool {
        self.seen.saves >= 1 && self.seen.boards >= 1
    }

    fn logged(&self, part: &str) -> bool {
        self.seen.dlog.iter().any(|l| l.contains(part))
    }
}

impl Host for StubHost<'_> {
    fn now(&mut self) -> Instant {
        self.clock.unwrap_or_else(|| Utc::now() + self.skew)
    }
    fn flavour(&self) -> Flavour {
        self.c.fl
    }
    fn take_stop(&mut self) -> bool {
        false
    }
    fn stop_waiting(&mut self) -> bool {
        assert!(!self.boom, "a panic inside the run's tick");
        if let Some(d) = self.late {
            self.skew = d;
        }
        self.stop
    }
    fn take_restart(&mut self) -> bool {
        false
    }
    fn wake_mtime(&mut self) -> Option<std::time::SystemTime> {
        None
    }
    fn wake_word(&mut self) -> String {
        String::new()
    }
    fn wake_seen(&mut self) {}
    fn jobs(&mut self) -> Vec<Value> {
        jobs::get_jobs(
            &self.c.p.queue_dir(),
            self.c.fl,
            chatq_core::time::Zone::Local,
        )
    }
    fn confirm(&mut self, _w: &mut WatchState, _job: &Value) -> Verdict {
        Verdict {
            gate: Gate::Allowed { was: None },
            alerts: Vec::new(),
        }
    }
    fn job_files(&mut self, id: &str) -> Vec<String> {
        jobs::files_with_id(&self.c.p.queue_dir(), id, self.c.fl)
    }
    fn usage_soon(
        &mut self,
        _blocked: &[BlockedLane],
        _queued: &[Value],
        _sent: &[String],
        _tried_at: Option<Instant>,
        _now: Instant,
    ) -> UsageSoon {
        UsageSoon {
            next: None,
            due: Vec::new(),
        }
    }
    fn reply_open(&mut self) -> bool {
        self.replying
    }
    fn poll_seconds(&mut self) -> u32 {
        if self.hot { 10 } else { 30 }
    }
    fn poll(&mut self, _w: &mut WatchState, min: u32, _args: &PollArgs) -> u32 {
        self.seen.polls.push(min);
        0
    }
    fn listen_text(&mut self) -> String {
        String::new()
    }
    fn held_due(&mut self, _tried_at: Option<Instant>) -> bool {
        false
    }
    /// The answers stay in `w`, so each tick asks again.
    fn ask_landed(&mut self, _w: &mut WatchState, _quick: bool, _tag: Option<&str>) {
        self.seen.asks += 1;
    }
    fn auto_wanted(&mut self) -> bool {
        false
    }
    fn auto_scan(&mut self) {}
    fn stray_sweep(&mut self) {}
    fn block_scan(&mut self, _job: &Value, _w: &mut WatchState) -> Result<(), String> {
        Ok(())
    }
    fn usage_alerts(&mut self) -> Option<Value> {
        None
    }
    fn clear_defer(&mut self, id: &str) -> io::Result<Written> {
        jobs::clear_defer(&self.c.p, id, self.c.fl)
    }
    fn finish(&mut self, id: &str, state: &str, why: &str, result: Value) -> io::Result<Written> {
        let from: &[&str] = &["queued", "running"];
        let (fl, now) = (self.c.fl, Utc::now());
        jobs::finish_job(&self.c.p, id, (from, state, why), result, (fl, now, None))
    }
    fn repeat(&mut self, _job: &Value, why: &str) {
        self.seen.repeats.push(why.to_string());
    }
    /// The stub is what [run_job] is given: it is never the loop's.
    fn start_run(&mut self, _w: &mut WatchState, _pick: &Pick) -> Option<RunKey> {
        unreachable!("the stub is run_job's host, not the loop's")
    }
    fn event(&mut self, _wait: Duration) -> Option<Ev> {
        unreachable!("the stub is run_job's host, not the loop's")
    }
    fn took(&mut self, _line: &Line) {
        unreachable!("the stub is run_job's host, not the loop's")
    }
    fn run_line(&mut self, _key: RunKey, _line: &Line) {
        unreachable!("the stub is run_job's host, not the loop's")
    }
    fn run_end(&mut self, _key: RunKey) {
        unreachable!("the stub is run_job's host, not the loop's")
    }
    fn run_look(&mut self, _key: RunKey) -> RunLook {
        unreachable!("the stub is run_job's host, not the loop's")
    }
    fn run_permit(&mut self, _key: RunKey, _w: &mut WatchState, _now: Instant) {
        unreachable!("the stub is run_job's host, not the loop's")
    }
    fn run_by_stop(&mut self, _key: RunKey) {
        unreachable!("the stub is run_job's host, not the loop's")
    }
    fn run_check(&mut self, _key: RunKey, _now: Instant) {
        unreachable!("the stub is run_job's host, not the loop's")
    }
    fn run_finish(&mut self, _key: RunKey, _w: &mut WatchState) {
        unreachable!("the stub is run_job's host, not the loop's")
    }
    fn run_seams(&self) -> RunSeams {
        RunSeams {
            timeout: self.timeout,
            ..RunSeams::default()
        }
    }
    fn find_cli(&mut self, _provider: &str, _versions: &mut Versions) -> ExeFound {
        self.seen.finds += 1;
        ExeFound {
            exe: self.exe.clone(),
            version: self.exe.as_ref().map(|_| "2.1.300".into()),
        }
    }
    fn permit_tick(&mut self, _w: &mut WatchState, ask: PermitAsk) -> bool {
        self.seen.permits += 1;
        !ask.open.is_empty()
    }
    fn send_alerts(&mut self, alerts: &[PreAlert], job: Option<&Value>, tag: &str) -> bool {
        let id = job.map(|j| text_of(j, "id"));
        for a in alerts {
            self.seen
                .sent
                .push((tag.to_string(), a.clone(), id.clone()));
        }
        true
    }
    fn held_summary(&mut self, _w: &mut WatchState) -> bool {
        unreachable!("the stub is run_job's host, not the loop's")
    }
    fn soon_send(
        &mut self,
        _w: &mut WatchState,
        _lane: &BlockedLane,
        _queued: &[Value],
    ) -> Result<bool, String> {
        unreachable!("the stub is run_job's host, not the loop's")
    }
    fn usage_reset(&mut self, _job: &Value, _was: &Blocked, tag: &str) -> bool {
        self.seen.resets.push(tag.to_string());
        true
    }
    fn awake(&mut self, _on: bool) {}
    fn save_state(&mut self, _w: &WatchState) {
        self.seen.saves += 1;
    }
    fn board(&mut self) {
        self.seen.boards += 1;
    }
    fn wait(&mut self, _until: Instant) {}
    fn wlog(&mut self, _text: &str) {}
    fn dlog(&mut self, text: &str) {
        self.seen.dlog.push(text.to_string());
    }
}

/// One run of the job `j1` as the loop would send it.
fn go(c: &Ctx, h: &mut StubHost, spawn: &mut Spawn, alerts: &[Alert], was: Option<&Blocked>) {
    go_on(c, h, &Events::new(), spawn, alerts, was);
}

/// [go] on a channel of the caller's.
fn go_on(
    c: &Ctx,
    h: &mut StubHost,
    events: &Events,
    spawn: &mut Spawn,
    alerts: &[Alert],
    was: Option<&Blocked>,
) {
    let mut w = WatchState::default();
    let mut io = RunWorld::new(h, c);
    let a = Pick {
        id: ID,
        seq: SEQ,
        was,
        alerts,
    };
    run_job(&mut io, events, spawn, &Disk, &mut w, &a);
}

/// What a scripted process saw done to it, in order.
type Log = Arc<Mutex<Vec<String>>>;

/// A [RunProc] that plays lines it was given and ends.
struct Scripted {
    pid: u32,
    key: RunKey,
    lines: Vec<String>,
    /// the stream stays open, so its end is the run's silence, until `kill`
    open: bool,
    /// held while open, to send the `End` with
    tx: Mutex<Option<Sender<Ev>>>,
    events: Log,
    waited: Waited,
    killer: fn(u32),
    /// written while `wait` runs: a cancel that comes in the exit wait
    on_wait: Option<PathBuf>,
    /// what `kill` says of the run's own cancel
    kill_said: Option<String>,
}

fn nobody(_: u32) {}

thread_local! {
    /// a guard's kill and its process's drop, in the order they came
    static ENDED: std::cell::RefCell<Vec<&'static str>> = Default::default();
}

impl Drop for Scripted {
    fn drop(&mut self) {
        ENDED.with_borrow_mut(|e| e.push("drop"));
    }
}

impl Scripted {
    /// `lines` come at once; `open` keeps the stream from ending
    fn new(pid: u32, lines: &[&str], open: bool, events: &Log) -> Scripted {
        Scripted {
            pid,
            key: u64::from(pid),
            lines: lines.iter().map(|l| (*l).to_string()).collect(),
            open,
            tx: Mutex::new(None),
            events: events.clone(),
            waited: Waited::default(),
            killer: nobody,
            on_wait: None,
            kill_said: None,
        }
    }

    /// Plays its lines on the loop's channel, as a spawn's reader does.
    fn attach(&mut self, on: &Events) {
        let tx = on.sender();
        let mut end = 0;
        for t in &self.lines {
            end += t.len() as u64 + 1;
            let line = Line {
                text: t.clone(),
                end,
            };
            tx.send(Ev::Line(self.key, line)).unwrap();
        }
        if self.open {
            *self.tx.lock().unwrap() = Some(tx);
        } else {
            tx.send(Ev::End(self.key)).unwrap();
        }
    }
}

impl RunProc for Scripted {
    fn pid(&self) -> u32 {
        self.pid
    }
    fn key(&self) -> RunKey {
        self.key
    }
    fn took(&self, _line: &Line) {
        self.events.lock().unwrap().push("took".into());
    }
    fn cut(&self) {
        self.events.lock().unwrap().push("cut".into());
    }
    fn kill(&self) -> Option<String> {
        self.events.lock().unwrap().push("kill".into());
        if let Some(tx) = self.tx.lock().unwrap().take() {
            let _ = tx.send(Ev::End(self.key));
        }
        self.kill_said.clone()
    }
    fn wait(&mut self) -> Waited {
        self.events.lock().unwrap().push("wait".into());
        if let Some(p) = &self.on_wait {
            fs::write(p, "").unwrap();
        }
        self.waited.clone()
    }
    fn tree_killer(&self) -> fn(u32) {
        self.killer
    }
}

const INIT: &str = r#"{"type":"system","subtype":"init","session_id":"s-1","model":"m","permissionMode":"default","claude_code_version":"2.1.300"}"#;
/// What Claude Code says every 30 s while a tool runs.
const TOOL_RUNS: &str =
    r#"{"type":"tool_progress","tool_name":"Bash","elapsed_time_seconds":30,"heartbeat":true}"#;
const DONE: &str = r#"{"type":"result","subtype":"success","is_error":false,"result":"all done","session_id":"s-1"}"#;

/// A run that ended in an error of the CLI's own.
const FAILED: &str = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":"it broke","session_id":"s-1"}"#;

/// What a spawn was asked to start: the exe, the stdin file's length, and
/// whether it was there.
type Asked = Rc<RefCell<Vec<(String, u64, bool)>>>;

/// A spawn that hands over `p` once, and records what it was asked to start.
fn once<'a>(
    p: Scripted,
    asked: &'a Asked,
) -> impl FnMut(&SpawnAt) -> io::Result<Box<dyn RunProc>> + 'a {
    let mut p = Some(p);
    move |at: &SpawnAt| {
        // the stdin file is there for the spawn, with the prompt in it
        let bytes = fs::read(at.stdin).map(|b| b.len() as u64).unwrap_or(0);
        asked
            .borrow_mut()
            .push((at.launch.exe.clone(), bytes, at.stdin.exists()));
        let mut p = p.take().expect("one spawn");
        p.attach(at.events);
        Ok(Box::new(p) as Box<dyn RunProc>)
    }
}

// --------------------------------------------------------------- RunGuard

static GUARDED: AtomicU32 = AtomicU32::new(0);

fn note_kill(pid: u32) {
    GUARDED.store(pid, Ordering::SeqCst);
}

#[test]
fn a_guard_kills_the_tree_when_it_drops_armed() {
    drop(RunGuard::arm(901, note_kill));
    assert_eq!(GUARDED.load(Ordering::SeqCst), 901);
}

static KILLED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn record_kill(pid: u32) {
    KILLED.lock().unwrap().push(pid);
}

/// A Mac reaps the child as its `proc` drops, so the kill has to be first.
#[test]
fn a_dropped_run_kills_its_tree_before_its_process_drops() {
    let c = ctx("drop-order");
    queue_job(&c, "say hi");
    let mut p = Scripted::new(7040, &[INIT], true, &Log::default());
    p.killer = |_| ENDED.with_borrow_mut(|e| e.push("kill"));
    let asked = Rc::default();
    let mut spawn = once(p, &asked);
    let mut h = StubHost::new(&c);
    let a = Pick {
        id: ID,
        seq: SEQ,
        was: None,
        alerts: &[],
    };
    let ch = Events::new();
    let mut io = RunWorld::new(&mut h, &c);
    let mut w = WatchState::default();
    let Started::Go(cell) = start(&mut io, &ch, &mut spawn, &Disk, &mut w, &a) else {
        panic!("it goes");
    };
    ENDED.take();
    drop(cell);
    assert_eq!(ENDED.take(), ["kill", "drop"]);
}

/// A panic with two runs going: the host
/// drops the runs it holds before anything hands over, and each run's guard
/// kills its own CLI.
#[test]
fn a_panic_with_two_cells_has_both_guards_kill() {
    let c = ctx("two-guards");
    let jobs = [("j1", "11", 7031), ("j2", "12", 7032)];
    for (id, seq, _) in jobs {
        queue_job_as(&c, (id, seq), "say hi");
    }
    let log = Log::default();
    let mut procs: Vec<Scripted> = (jobs.iter().rev())
        .map(|(_, _, pid)| {
            let mut p = Scripted::new(*pid, &[INIT], true, &log);
            p.killer = record_kill;
            p
        })
        .collect();
    let mut spawn = |at: &SpawnAt| -> io::Result<Box<dyn RunProc>> {
        let mut p = procs.pop().expect("a spawn a run");
        p.attach(at.events);
        Ok(Box::new(p))
    };
    let mut h = StubHost::new(&c);
    let mut live = Live::new(&c);
    let events = Events::new();
    let mut w = WatchState::default();
    for (id, seq, _) in jobs {
        let mut io = RunWorld::new(&mut h, &c);
        io.set_seq(seq);
        let Pre::Go(plan) = runpre::plan(&mut io, &mut w, id) else {
            panic!("{id} goes");
        };
        let a = Pick {
            id,
            seq,
            was: None,
            alerts: &[],
        };
        let Started::Go(cell) = launch(
            &mut io,
            &events,
            &mut spawn,
            &Disk,
            &mut w,
            &a,
            *plan,
            RunSeams::default(),
        ) else {
            panic!("{id} started");
        };
        live.adopt(id, cell);
    }
    assert!(KILLED.lock().unwrap().is_empty(), "alive until dropped");

    live.drop_runs();
    let killed = KILLED.lock().unwrap().clone();
    assert!(
        killed.contains(&7031) && killed.contains(&7032),
        "{killed:?}"
    );
    assert!(live.runs.is_empty());
}

#[test]
fn a_disarmed_guard_kills_nothing() {
    static HIT: AtomicU32 = AtomicU32::new(0);
    fn hit(pid: u32) {
        HIT.store(pid, Ordering::SeqCst);
    }
    let mut g = RunGuard::arm(902, hit);
    g.disarm();
    drop(g);
    assert_eq!(HIT.load(Ordering::SeqCst), 0);
}

// ----------------------------------------------------------------- run_job

#[test]
fn a_run_goes_through_its_steps_in_order() {
    let c = ctx("happy");
    queue_job(&c, "say hi");
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7001, &[INIT, DONE], false, &events), &asked);
    let mut h = StubHost::new(&c);
    go(&c, &mut h, &mut spawn, &[], None);

    // the CLI was looked for once, then started with the prompt on file
    assert_eq!(h.seen.finds, 1);
    let asked = asked.borrow();
    assert_eq!(asked.len(), 1, "{:?}", h.seen.dlog);
    assert!(
        asked[0].1 > 0 && asked[0].2,
        "the stdin file held the prompt"
    );
    // the started alert came with the init line, before the end, about the
    // job as its file held it
    let started: Vec<_> = (h.seen.sent.iter())
        .filter(|(_, a, _)| a.event == "started")
        .collect();
    assert_eq!(started.len(), 1, "{:?}", h.seen.sent);
    assert_eq!(started[0].0, "#7");
    assert_eq!(started[0].2.as_deref(), Some(ID));
    // the log lines of the run
    assert!(h.logged("run #7: started"), "{:?}", h.seen.dlog);
    assert!(h.logged("pid 7001 (stdin"), "{:?}", h.seen.dlog);
    assert!(
        h.logged("run #7: ended 0 after") && h.logged("(2 lines, stopped -, byStop false)"),
        "{:?}",
        h.seen.dlog
    );
    // both lines taken, the process waited for, never killed
    let ev = events.lock().unwrap().clone();
    assert_eq!(ev, ["took", "took", "wait"]);
    // the job ended by the post-run, the stdin file gone, W saved, the board
    let j = job_file(&c);
    assert_eq!(j["state"], "done", "{j}");
    assert!(!c.p.native_file(&format!("run-{ID}.stdin")).exists());
    assert!(h.saves_and_boards());
}

#[test]
fn a_started_alert_names_the_runs_own_mode_when_the_init_names_none() {
    // agy's and Codex's init lines carry no mode; a job queued with no
    // -Mode runs as default, and the alert says so, not an empty slot
    let c = ctx("init-no-mode");
    queue_job(&c, "say hi");
    let events = Log::default();
    let asked = Rc::default();
    let init = r#"{"type":"system","subtype":"init","session_id":"s-1","model":"m"}"#;
    let mut spawn = once(Scripted::new(7002, &[init, DONE], false, &events), &asked);
    let mut h = StubHost::new(&c);
    go(&c, &mut h, &mut spawn, &[], None);
    let started: Vec<_> = (h.seen.sent.iter())
        .filter(|(_, a, _)| a.event == "started")
        .collect();
    assert_eq!(started.len(), 1, "{:?}", h.seen.sent);
    assert!(
        started[0]
            .1
            .text
            .starts_with(&format!("the chat {DOT} default {DOT} ")),
        "{:?}",
        started[0].1.text
    );
}

/// agy's init, one step and result, the way a first run of a new chat says
/// them: no `--conversation` was given, so the id is only in these lines.
const AGY_ID: &str = "6f708192-6666-4f66-8f66-ffffffffff06";
const AGY_INIT: &str = r#"{"event":"init","conversation_id":"6f708192-6666-4f66-8f66-ffffffffff06","init":{"cwd":"C:\\proj","tools":[]}}"#;
const AGY_STEP: &str = r#"{"event":"step_update","step_update":{"conversation_id":"6f708192-6666-4f66-8f66-ffffffffff06","step_index":1,"state":"DONE","step_type":"agent_response","text_delta":"ok"}}"#;
const AGY_DONE: &str = r#"{"event":"result","result":{"conversation_id":"6f708192-6666-4f66-8f66-ffffffffff06","status":"SUCCESS","response":"ok","duration_seconds":1.0,"num_turns":1}}"#;

/// A queued new Antigravity chat: no id, no transcript - agy makes both.
fn queue_agy_new(c: &Ctx) {
    queue_job(c, "say hi");
    edit_job(c, |j| {
        j["provider"] = json!("antigravity");
        j["sessionId"] = Value::Null;
        j["path"] = Value::Null;
    });
}

#[test]
fn a_new_antigravity_run_has_no_conversation_and_the_job_takes_the_id_agy_makes() {
    let c = ctx("agy-new");
    queue_agy_new(&c);
    let events = Log::default();
    let args: Rc<RefCell<Vec<String>>> = Rc::default();
    let mut p = Some(Scripted::new(
        7101,
        &[AGY_INIT, AGY_STEP, AGY_DONE],
        false,
        &events,
    ));
    let seen = args.clone();
    let mut spawn = move |at: &SpawnAt| -> io::Result<Box<dyn RunProc>> {
        *seen.borrow_mut() = at.launch.args.clone();
        let mut p = p.take().expect("one spawn");
        p.attach(at.events);
        Ok(Box::new(p) as Box<dyn RunProc>)
    };
    let mut h = StubHost::new(&c);
    go(&c, &mut h, &mut spawn, &[], None);

    let a = args.borrow();
    assert_eq!(a[0], "-p", "{a:?}");
    assert!(!a.iter().any(|x| x == "--conversation"), "{a:?}");
    let j = job_file(&c);
    assert_eq!(j["state"], "done", "{j} {:?}", h.seen.dlog);
    assert_eq!(j["sessionId"], AGY_ID, "{j}");
    let path = j["path"].as_str().unwrap().replace('\\', "/");
    assert!(
        path.ends_with(&format!(
            "/brain/{AGY_ID}/.system_generated/logs/transcript.jsonl"
        )),
        "{path}"
    );
    // no VS Code window's Claude list to reload for an agy chat
    assert!(j.get("newOffered").is_none_or(Value::is_null), "{j}");

    // asked again it has an id: no longer fresh, a resume with --conversation
    assert!(!chatq_core::runcarry::fresh_chat(&j));
}

#[test]
fn the_antigravity_chat_is_kept_once_and_a_second_look_changes_nothing() {
    let c = ctx("agy-keep");
    queue_agy_new(&c);
    let mut h = StubHost::new(&c);
    let mut io = RunWorld::new(&mut h, &c);
    let mut st = St::new();
    // an init that named no id (a failure before init): the job stays fresh
    keep_agy_chat(&mut io, ID, &st);
    assert!(job_file(&c)["sessionId"].is_null());
    st.session = json!(AGY_ID);
    keep_agy_chat(&mut io, ID, &st);
    let once = job_file(&c);
    assert_eq!(once["sessionId"], AGY_ID, "{once}");
    assert!(
        once["path"].as_str().unwrap().ends_with("transcript.jsonl"),
        "{once}"
    );
    // a job edited meanwhile keeps its edit
    edit_job(&c, |j| j["title"] = json!("renamed"));
    st.session = json!("6c6c6c6c-6c6c-4c6c-8c6c-6c6c6c6c6c6c");
    keep_agy_chat(&mut io, ID, &st);
    let twice = job_file(&c);
    assert_eq!(twice["sessionId"], AGY_ID, "{twice}");
    assert_eq!(twice["path"], once["path"]);
    assert_eq!(twice["title"], "renamed");
    // a Claude job is never touched
    edit_job(&c, |j| {
        j["provider"] = json!("claude");
        j["sessionId"] = Value::Null;
        j["path"] = Value::Null;
    });
    keep_agy_chat(&mut io, ID, &st);
    assert!(job_file(&c)["sessionId"].is_null());
}

/// The init line is what keeps the chat: a run cut after it (no finish yet)
/// has the id on the job file, so its retry resumes the chat and does not
/// make a second one.
#[test]
fn the_init_line_keeps_the_antigravity_chat_before_the_run_ends() {
    let c = ctx("agy-init-keep");
    queue_agy_new(&c);
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7013, &[AGY_INIT], true, &events), &asked);
    let mut h = StubHost::new(&c);
    let mut w = WatchState::default();
    let a = Pick {
        id: ID,
        seq: SEQ,
        was: None,
        alerts: &[],
    };
    let queue = Events::new();
    let started = start(
        &mut RunWorld::new(&mut h, &c),
        &queue,
        &mut spawn,
        &Disk,
        &mut w,
        &a,
    );
    let Started::Go(mut cell) = started else {
        panic!("the run did not start: {:?}", h.seen.dlog);
    };
    assert!(job_file(&c)["sessionId"].is_null());
    while let Some(ev) = queue.wait(Duration::ZERO) {
        if let Ev::Line(_, line) = ev {
            cell.line(&mut RunWorld::new(&mut h, &c), &line);
        }
    }
    let j = job_file(&c);
    assert_eq!(j["sessionId"], AGY_ID, "{j}");
    assert!(
        j["path"].as_str().unwrap().ends_with("transcript.jsonl"),
        "{j}"
    );
    cell.finish(&mut RunWorld::new(&mut h, &c), &Disk, &mut w);
}

/// The job's file with `edit` made to it.
fn edit_job(c: &Ctx, edit: impl FnOnce(&mut Value)) {
    let mut j = job_file(c);
    edit(&mut j);
    fs::write(c.p.queue_dir().join(format!("{ID}.json")), j.to_string()).unwrap();
}

#[test]
fn a_job_the_pre_run_will_not_send_runs_nothing() {
    let c = ctx("nogo");
    queue_job(&c, "");
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7002, &[], false, &events), &asked);
    let mut h = StubHost::new(&c);
    go(&c, &mut h, &mut spawn, &[], None);

    // an empty prompt fails the job, with nothing to tell and nothing run
    assert!(asked.borrow().is_empty(), "nothing was spawned");
    assert!(events.lock().unwrap().is_empty());
    assert_eq!(job_file(&c)["state"], "failed");
    assert!(h.seen.sent.is_empty(), "{:?}", h.seen.sent);
    assert!(h.saves_and_boards());
}

#[test]
fn a_pre_run_alert_goes_natively() {
    let c = ctx("nogo-alert");
    queue_job(&c, "say hi");
    edit_job(&c, |j| j["cwd"] = json!(c.p.queue_dir().join("gone")));
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7006, &[], false, &events), &asked);
    let mut h = StubHost::new(&c);
    go(&c, &mut h, &mut spawn, &[], None);

    assert!(asked.borrow().is_empty());
    assert_eq!(job_file(&c)["state"], "failed");
    let sent = &h.seen.sent;
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].0, "#7");
    assert_eq!(sent[0].1.event, "failed");
    assert_eq!(sent[0].2.as_deref(), Some(ID));
    assert!(h.saves_and_boards());
}

#[test]
fn the_lanes_alerts_and_the_reset_go_before_the_pre_run() {
    let c = ctx("gate");
    queue_job(&c, "say hi");
    edit_job(&c, |j| j["cwd"] = json!(c.p.queue_dir().join("gone")));
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7003, &[], false, &events), &asked);
    let mut h = StubHost::new(&c);
    let lane_alert = Alert {
        event: "usage",
        text: "back".into(),
        priority: 3,
    };
    let was = Blocked {
        until: Utc::now(),
        kind: json!("limit"),
        source: Value::Null,
        at: None,
    };
    go(&c, &mut h, &mut spawn, &[lane_alert], Some(&was));

    // the lane's alert goes first, about the job as it was read, then the
    // reset of the block it had, the job being queued; the pre-run's own
    // alert (the folder is gone) comes after both
    let sent = &h.seen.sent;
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(
        (sent[0].0.as_str(), sent[0].1.text.as_str()),
        ("#7", "back")
    );
    assert_eq!(sent[0].2.as_deref(), Some(ID));
    assert_eq!(sent[1].1.event, "failed");
    assert_eq!(h.seen.resets, ["#7"]);
}

#[test]
fn a_refused_launch_spawns_nothing() {
    let c = ctx("refused");
    queue_job(&c, "say hi");
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7004, &[], false, &events), &asked);
    let mut h = StubHost::new(&c);
    // no CLI is found
    h.exe = None;
    go(&c, &mut h, &mut spawn, &[], None);

    assert!(asked.borrow().is_empty(), "{:?}", h.seen.dlog);
    assert!(!h.logged("run #7: started"));
    assert!(events.lock().unwrap().is_empty());
    let j = job_file(&c);
    assert_ne!(j["state"], "running", "{j}");
    assert!(h.saves_and_boards());
}

#[test]
fn a_process_that_does_not_start_takes_the_catch_path() {
    let c = ctx("nostart");
    queue_job(&c, "say hi");
    let mut spawn =
        |_: &SpawnAt| -> io::Result<Box<dyn RunProc>> { Err(io::Error::other("no such program")) };
    let mut h = StubHost::new(&c);
    go(&c, &mut h, &mut spawn, &[], None);

    assert!(
        h.logged("run #7: did not start: no such program"),
        "{:?}",
        h.seen.dlog
    );
    // the job fails (the catch path) and its stdin file is gone
    let j = job_file(&c);
    assert_eq!(j["state"], "failed", "{j}");
    assert!(!c.p.native_file(&format!("run-{ID}.stdin")).exists());
    assert!(h.saves_and_boards());
}

#[test]
fn a_stop_cuts_the_reader_before_it_kills() {
    let c = ctx("bystop");
    queue_job(&c, "say hi");
    let events = Log::default();
    let asked = Rc::default();
    // init, then silence: the first look at the stop file is 5 s on
    let mut spawn = once(Scripted::new(7005, &[INIT], true, &events), &asked);
    let mut h = StubHost::new(&c);
    h.stop = true;
    go(&c, &mut h, &mut spawn, &[], None);

    let ev = events.lock().unwrap().clone();
    assert_eq!(ev, ["took", "cut", "kill", "wait"], "{:?}", h.seen.dlog);
    assert!(
        h.logged("stopped cancelled, byStop true"),
        "{:?}",
        h.seen.dlog
    );
    assert_ne!(job_file(&c)["state"], "running");
}

#[test]
fn the_deadline_ends_a_run_that_has_run_too_long() {
    let c = ctx("deadline");
    queue_job(&c, "say hi");
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7007, &[INIT], true, &events), &asked);
    let mut h = StubHost::new(&c);
    h.timeout = Some(Duration::from_secs(3600));
    // the tick's clock is past the run's limit by the time it looks
    h.late = Some(TimeDelta::days(30));
    go(&c, &mut h, &mut spawn, &[], None);

    let ev = events.lock().unwrap().clone();
    assert_eq!(ev, ["took", "cut", "kill", "wait"], "{:?}", h.seen.dlog);
    assert!(
        h.logged("stopped timeout, byStop false"),
        "{:?}",
        h.seen.dlog
    );
    assert_ne!(job_file(&c)["state"], "running");
}

/// A run has no deadline: days on it is still going, and said once to be
/// quiet. When the alert is due is the `inrun` vectors'.
#[test]
fn a_run_that_goes_quiet_is_said_once_and_goes_on() {
    let c = ctx("quiet");
    queue_job(&c, "say hi");
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7010, &[INIT], true, &events), &asked);
    let mut h = StubHost::new(&c);
    let mut w = WatchState::default();
    let a = Pick {
        id: ID,
        seq: SEQ,
        was: None,
        alerts: &[],
    };
    let ch = Events::new();
    let mut io = RunWorld::new(&mut h, &c);
    let Started::Go(mut cell) = start(&mut io, &ch, &mut spawn, &Disk, &mut w, &a) else {
        panic!("it goes");
    };
    let mut quiet = |cell: &mut Cell, line: &str, days: i64| {
        let line = Line {
            text: line.into(),
            end: 0,
        };
        let mut io = RunWorld::new(&mut h, &c);
        cell.line(&mut io, &line);
        let now = Utc::now() + TimeDelta::days(days);
        assert_eq!(cell.check(&mut io, now), None);
        assert!(!cell.over());
        (h.seen.sent.iter())
            .filter(|(_, a, _)| a.event == "waiting")
            .map(|(tag, a, id)| (tag.clone(), a.text.clone(), id.clone()))
            .collect::<Vec<_>>()
    };
    assert!(quiet(&mut cell, INIT, 1).is_empty(), "a line just came");
    let said = quiet(&mut cell, TOOL_RUNS, 30);
    let text = format!("the chat {DOT} quiet for 45 min, still running");
    assert_eq!(said, [("#7".to_string(), text, Some(ID.to_string()))]);
    assert_eq!(quiet(&mut cell, TOOL_RUNS, 60).len(), 1, "said once");
    assert!(events.lock().unwrap().is_empty(), "never cut or killed");
}

// ------------------------------------------------------------------- the cell

/// The run of `j1` as its cell's calls, each over an Io of its own (what the
/// loop with runs side by side does).
fn per_call(c: &Ctx, h: &mut StubHost, spawn: &mut Spawn) {
    let mut w = WatchState::default();
    let a = Pick {
        id: ID,
        seq: SEQ,
        was: None,
        alerts: &[],
    };
    let events = Events::new();
    let started = start(&mut RunWorld::new(h, c), &events, spawn, &Disk, &mut w, &a);
    let Started::Go(mut cell) = started else {
        return;
    };
    let mut shared = Shared::new(RunWorld::new(h, c).host());
    while !cell.over() {
        match events.wait(CHECK) {
            Some(Ev::Line(_, line)) => {
                cell.proc.took(&line);
                cell.line(&mut RunWorld::new(h, c), &line);
            }
            None => {
                cell.tick(&mut RunWorld::new(h, c), &mut w, &mut shared);
            }
            Some(Ev::End(_)) => cell.end(),
        }
    }
    cell.finish(&mut RunWorld::new(h, c), &Disk, &mut w);
}

#[test]
fn a_cell_given_a_new_io_each_call_runs_as_run_job_does() {
    let mut seen = Vec::new();
    for (name, whole) in [("cell-whole", true), ("cell-calls", false)] {
        let c = ctx(name);
        queue_job(&c, "say hi");
        let events = Log::default();
        let asked = Rc::default();
        let mut spawn = once(Scripted::new(7010, &[INIT, DONE], false, &events), &asked);
        let mut h = StubHost::new(&c);
        if whole {
            go(&c, &mut h, &mut spawn, &[], None);
        } else {
            per_call(&c, &mut h, &mut spawn);
        }
        assert_eq!(job_file(&c)["state"], "done", "{name}: {:?}", h.seen.dlog);
        assert!(h.saves_and_boards(), "{name}");
        let ev = events.lock().unwrap().clone();
        seen.push((
            h.seen.permits,
            h.seen.sent.clone(),
            ev,
            h.seen.saves,
            h.seen.boards,
        ));
    }
    assert_eq!(seen[0], seen[1], "the same alerts, the same process calls");
}

#[test]
fn a_cell_stopped_between_calls_is_cut_and_killed_at_its_finish() {
    let c = ctx("cell-stop");
    queue_job(&c, "say hi");
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7011, &[INIT], true, &events), &asked);
    let mut h = StubHost::new(&c);
    h.stop = true;
    per_call(&c, &mut h, &mut spawn);

    let ev = events.lock().unwrap().clone();
    assert_eq!(ev, ["took", "cut", "kill", "wait"], "{:?}", h.seen.dlog);
    assert!(h.logged("stopped cancelled, byStop true"));
    assert_ne!(job_file(&c)["state"], "running");
}

/// The cut and the kill are the look's, once: with other runs' finishes
/// ahead of this one the CLI must not run on to its own, and what
/// was queued before the kill is no part of the run.
#[test]
fn a_stop_is_cut_and_killed_at_the_look_and_a_queued_line_is_dropped() {
    let c = ctx("cell-stop-at-look");
    queue_job(&c, "say hi");
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7012, &[INIT], true, &events), &asked);
    let mut h = StubHost::new(&c);
    h.stop = true;
    let mut w = WatchState::default();
    let a = Pick {
        id: ID,
        seq: SEQ,
        was: None,
        alerts: &[],
    };
    let queue = Events::new();
    let started = start(
        &mut RunWorld::new(&mut h, &c),
        &queue,
        &mut spawn,
        &Disk,
        &mut w,
        &a,
    );
    let Started::Go(mut cell) = started else {
        panic!("the run did not start: {:?}", h.seen.dlog);
    };
    let mut shared = Shared::new(RunWorld::new(&mut h, &c).host());
    cell.tick(&mut RunWorld::new(&mut h, &c), &mut w, &mut shared);
    assert!(cell.over());
    assert_eq!(*events.lock().unwrap(), ["cut", "kill"]);

    // the next look finds the same stop: no second kill
    cell.tick(&mut RunWorld::new(&mut h, &c), &mut w, &mut shared);
    assert_eq!(*events.lock().unwrap(), ["cut", "kill"]);

    // the init line was queued before the kill
    while let Some(ev) = queue.wait(Duration::ZERO) {
        if let Ev::Line(_, line) = ev {
            cell.line(&mut RunWorld::new(&mut h, &c), &line);
        }
    }
    assert_eq!(cell.lines, 0);

    cell.finish(&mut RunWorld::new(&mut h, &c), &Disk, &mut w);
    assert_eq!(*events.lock().unwrap(), ["cut", "kill", "wait"]);
}

/// The runs of `jobs` (id, seq), launched one after the other on `events`.
fn launch_two(
    c: &Ctx,
    h: &mut StubHost,
    w: &mut WatchState,
    events: &Events,
    spawn: &mut Spawn,
    jobs: [(&str, &str, u32); 2],
) -> Vec<Cell> {
    let mut cells = Vec::new();
    for (id, seq, _) in jobs {
        let mut io = RunWorld::new(h, c);
        io.set_seq(seq);
        let Pre::Go(plan) = runpre::plan(&mut io, w, id) else {
            panic!("{id} goes");
        };
        let a = Pick {
            id,
            seq,
            was: None,
            alerts: &[],
        };
        let Started::Go(cell) = launch(
            &mut io,
            events,
            spawn,
            &Disk,
            w,
            &a,
            *plan,
            RunSeams::default(),
        ) else {
            panic!("{id} started");
        };
        cells.push(*cell);
    }
    cells
}

/// A usage limit: a retry kind, which a cancel must keep from being requeued.
const LIMITED: &str = r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":"You've hit your usage limit","session_id":"s-1"}"#;

/// The job file of `id` and the reason of its last history entry.
fn ended_as(c: &Ctx, id: &str) -> (Value, Option<Value>) {
    let bytes = fs::read(c.p.queue_dir().join(format!("{id}.json"))).unwrap();
    let j: Value = serde_json::from_slice(&bytes).unwrap();
    let why = (j["history"].as_array())
        .and_then(|h| h.last())
        .map(|e| e["why"].clone());
    (j, why)
}

/// `$wasCancelled` is read at the run's finish, after its exit wait (spec
/// 3.6), so a cancel written while that finish waits is the run's: at N = 2
/// while another run's finish holds the loop, at N = 1 in its own exit wait.
/// An error result completes failed `cancelled`, and a retry kind is not
/// requeued.
#[test]
fn a_cancel_written_while_a_finish_waits_is_counted_at_its_finish() {
    for (name, last) in [("error", FAILED), ("limit", LIMITED)] {
        // N = 2: both streams end in one turn, A finishes first, and B's
        // cancel is written in the time that takes
        let c = ctx(&format!("late-cancel-{name}"));
        let jobs = [("j1", "11", 7041), ("j2", "12", 7042)];
        for (id, seq, _) in jobs {
            queue_job_as(&c, (id, seq), "say hi");
        }
        let log = Log::default();
        let mut procs: Vec<Scripted> = (jobs.iter().rev())
            .map(|(_, _, pid)| Scripted::new(*pid, &[INIT, last], false, &log))
            .collect();
        let mut spawn = |at: &SpawnAt| -> io::Result<Box<dyn RunProc>> {
            let mut p = procs.pop().expect("a spawn a run");
            p.attach(at.events);
            Ok(Box::new(p))
        };
        let mut h = StubHost::new(&c);
        let events = Events::new();
        let mut w = WatchState::default();
        let mut cells = launch_two(&c, &mut h, &mut w, &events, &mut spawn, jobs);
        while let Some(ev) = events.wait(Duration::ZERO) {
            let mut io = RunWorld::new(&mut h, &c);
            match ev {
                Ev::Line(k, line) => {
                    let cell = cells.iter_mut().find(|c| c.key() == k).unwrap();
                    cell.took(&line);
                    cell.line(&mut io, &line);
                }
                Ev::End(k) => cells.iter_mut().find(|c| c.key() == k).unwrap().end(),
            }
        }
        assert!(cells.iter().all(|c| c.over()));
        Box::new(cells.remove(0)).finish(&mut RunWorld::new(&mut h, &c), &Disk, &mut w);
        fs::write(c.p.queue_dir().join("j2.cancel"), "").unwrap();
        Box::new(cells.remove(0)).finish(&mut RunWorld::new(&mut h, &c), &Disk, &mut w);
        let (j2, why) = ended_as(&c, "j2");
        assert_eq!(j2["state"], "failed", "N = 2 {name}: {j2}");
        assert_eq!(why, Some(json!("cancelled")), "N = 2 {name}: {j2}");

        // N = 1: the cancel comes in the run's own exit wait
        let c = ctx(&format!("late-cancel-one-{name}"));
        queue_job(&c, "say hi");
        let events = Log::default();
        let mut p = Scripted::new(7043, &[INIT, last], false, &events);
        p.on_wait = Some(c.p.queue_dir().join(format!("{ID}.cancel")));
        let asked = Rc::default();
        let mut spawn = once(p, &asked);
        let mut h = StubHost::new(&c);
        go(&c, &mut h, &mut spawn, &[], None);
        let (j, why) = ended_as(&c, ID);
        assert_eq!(j["state"], "failed", "N = 1 {name}: {j}");
        assert_eq!(why, Some(json!("cancelled")), "N = 1 {name}: {j}");
    }
}

/// One run ending while another's permit is open: the
/// close of A's requests rewrites replies.json under its lock and leaves B's
/// open, and B's folder is there until B's own finish.
#[test]
fn a_run_ending_leaves_another_runs_open_permit_alone() {
    let c = ctx("permit-beside");
    let jobs = [("j1", "11", 7051), ("j2", "12", 7052)];
    for (id, seq, _) in jobs {
        queue_job_as(&c, (id, seq), "say hi");
    }
    let log = Log::default();
    let mut procs: Vec<Scripted> = (jobs.iter().rev())
        .map(|(_, _, pid)| Scripted::new(*pid, &[INIT], true, &log))
        .collect();
    let mut spawn = |at: &SpawnAt| -> io::Result<Box<dyn RunProc>> {
        let mut p = procs.pop().expect("a spawn a run");
        p.attach(at.events);
        Ok(Box::new(p))
    };
    let mut h = StubHost::new(&c);
    let events = Events::new();
    let mut w = WatchState::default();
    let mut cells = launch_two(&c, &mut h, &mut w, &events, &mut spawn, jobs);

    // each run has a bridge folder and a request open in replies.json
    let entry = |id: &str, run: &str, rid: &str| {
        json!({"at": "2026-10-15T11:00:00.0000000Z", "expires": "2099-01-01T00:00:00.0000000Z",
            "event": "permission", "jobId": id, "seq": 7, "uses": 0,
            "permit": {"run": run, "rid": rid, "digest": "d", "until": "2099-01-01T00:00:00.0000000Z",
                "state": "open", "tool": "Bash", "toolUseId": rid, "asked": "2026-10-15T11:50:00.0000000Z"}})
    };
    let state = json!({"alerts": {
        "a1": entry("j1", "runA", "rA"),
        "a2": entry("j2", "runB", "rB"),
    }});
    fs::create_dir_all(c.p.permit_dir()).unwrap();
    fs::write(c.p.replies(), state.to_string()).unwrap();
    let dirs = ["j1", "j2"].map(|id| c.p.permit_dir().join(id));
    for (cell, (dir, run)) in cells.iter_mut().zip(dirs.iter().zip(["runA", "runB"])) {
        fs::create_dir_all(dir).unwrap();
        cell.plan.permit = Some(PermitPlan {
            run_id: run.into(),
            dir: dir.clone(),
            mcp_path: dir.join("mcp.json"),
            settings_path: dir.join("settings.json"),
            wait_minutes: 10,
            timeout_ms: 780_000,
        });
    }
    let open = |rid: &str| -> bool {
        let text = fs::read_to_string(c.p.replies()).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        let hit = v["alerts"].as_object().unwrap().values();
        let mut hit = hit.filter(|a| a["permit"]["rid"] == rid);
        hit.next().is_some_and(|a| a["permit"]["state"] == "open")
    };
    assert!(open("rA") && open("rB"));

    // A's stream ends and it finishes while B asks
    let mut a = cells.remove(0);
    a.end();
    Box::new(a).finish(&mut RunWorld::new(&mut h, &c), &Disk, &mut w);
    assert!(!open("rA"), "A's request ended with A");
    assert!(open("rB"), "B's request is B's: {:?}", h.seen.dlog);
    assert!(!dirs[0].exists() && dirs[1].exists());

    // and B's own finish ends it
    let mut b = cells.remove(0);
    b.end();
    Box::new(b).finish(&mut RunWorld::new(&mut h, &c), &Disk, &mut w);
    assert!(!open("rB") && !dirs[1].exists());
}

/// A run's settings file is the CLI's `--settings`, which it reads as it
/// starts: it outlives [start] and goes at the run's end, or with the cell.
#[test]
fn the_runs_own_settings_file_is_there_until_its_finish() {
    for finish in [true, false] {
        let c = ctx(&format!("ownset-{finish}"));
        queue_job(&c, "say hi");
        let events = Log::default();
        let asked = Rc::default();
        let mut spawn = once(Scripted::new(7012, &[INIT, DONE], false, &events), &asked);
        let mut h = StubHost::new(&c);
        let mut w = WatchState::default();
        let mut io = RunWorld::new(&mut h, &c);
        io.set_seq(SEQ);
        let Pre::Go(plan) = runpre::plan(&mut io, &mut w, ID) else {
            panic!("the job goes");
        };
        // the pre-run writes it only for an Ultracode run, so it is made here
        let mut plan = *plan;
        let own = Path::new(&c.p.data)
            .join("run-settings")
            .join(format!("{ID}.json"));
        fs::create_dir_all(own.parent().unwrap()).unwrap();
        fs::write(&own, "{}").unwrap();
        plan.launch.own_set = Some(own.clone());
        let a = Pick {
            id: ID,
            seq: SEQ,
            was: None,
            alerts: &[],
        };
        let events = Events::new();
        let Started::Go(mut cell) = launch(
            &mut io,
            &events,
            &mut spawn,
            &Disk,
            &mut w,
            &a,
            plan,
            RunSeams::default(),
        ) else {
            panic!("the process started");
        };
        assert!(own.exists(), "start is over, the CLI is reading it");
        let Some(Ev::Line(_, line)) = events.wait(Duration::from_secs(5)) else {
            panic!("the first line comes");
        };
        cell.line(&mut io, &line);
        assert!(own.exists(), "a line did not take it");
        if finish {
            cell.end();
            cell.finish(&mut io, &Disk, &mut w);
        } else {
            drop(cell);
        }
        assert!(!own.exists(), "finish {finish}: it is gone");
    }
}

/// What a left reader may still send after its run ended: lines and an `End`
/// no cell owns. The run that follows on the same channel goes on as if
/// they were not there, and their room is free.
#[test]
fn an_event_of_no_cell_is_dropped_and_its_room_freed() {
    let c = ctx("stray");
    queue_job(&c, "say hi");
    let log = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7020, &[INIT, DONE], false, &log), &asked);
    let mut h = StubHost::new(&c);
    let events = Events::new();
    let tx = events.sender();
    for i in 0..3 {
        let text = "x".repeat(100 + i);
        events.hold(text.capacity());
        tx.send(Ev::Line(900 + i as u64, Line { text, end: 1 }))
            .unwrap();
    }
    tx.send(Ev::End(900)).unwrap();
    assert!(events.held() > 0);
    go_on(&c, &mut h, &events, &mut spawn, &[], None);

    assert_eq!(events.held(), 0, "the strays were taken");
    assert_eq!(log.lock().unwrap().clone(), ["took", "took", "wait"]);
    assert!(
        h.logged("(2 lines, stopped -, byStop false)"),
        "{:?}",
        h.seen.dlog
    );
    assert_eq!(job_file(&c)["state"], "done");
}

// -------------------------------------------- the real process (fake-cli)

/// A spawn over the real [spawn_live] that has the program at `launch.exe`
/// play `script` and records into `<root>/rec`.
fn fake(c: &Ctx, script: &str) -> impl FnMut(&SpawnAt) -> io::Result<Box<dyn RunProc>> + use<> {
    let dir = Path::new(&c.args.root).join("fake");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("script.txt");
    fs::write(&path, script).unwrap();
    let rec = dir.join("rec");
    move |at: &SpawnAt| {
        let mut l = at.launch.clone();
        l.set_env.push((
            "FAKE_SCRIPT".into(),
            Some(path.to_string_lossy().into_owned()),
        ));
        l.set_env.push((
            "FAKE_RECORD".into(),
            Some(rec.to_string_lossy().into_owned()),
        ));
        spawn_live(&SpawnAt {
            launch: &l,
            events: at.events,
            stdin: at.stdin,
            spool: at.spool,
            fl: at.fl,
        })
    }
}

/// The run's `.jsonl` (lines ended as the system ends them) holds the one line the CLI wrote before
/// it was cut, whole.
fn assert_jsonl(c: &Ctx) {
    let log = fs::read_to_string(c.p.log_dir().join(format!("{ID}.jsonl"))).unwrap();
    assert_eq!(log, format!("{INIT}{}", chatq_core::paths::NEWLINE));
}

fn pid_of(h: &StubHost) -> u32 {
    let l = h
        .seen
        .dlog
        .iter()
        .find(|l| l.contains(" pid "))
        .expect("a started line");
    let after = l.split(" pid ").nth(1).unwrap();
    after.split(' ').next().unwrap().parse().unwrap()
}

#[test]
fn a_real_run_ends_with_its_exit() {
    let c = ctx("real-ok");
    queue_job(&c, "say hi");
    let script = format!("wait-stdin\nout-text {INIT}\\n\nout-text {DONE}\\n\nexit 0\n");
    let mut spawn = fake(&c, &script);
    let mut h = StubHost::new(&c);
    go(&c, &mut h, &mut spawn, &[], None);

    assert!(h.logged("run #7: ended 0 after"), "{:?}", h.seen.dlog);
    assert_eq!(job_file(&c)["state"], "done");
    // the prompt reached its stdin
    let seen_in = fs::read(Path::new(&c.args.root).join("fake/rec/stdin.bin")).unwrap();
    assert!(String::from_utf8_lossy(&seen_in).contains("say hi"));
}

const CHAT: &str = "11111111-2222-4333-8444-555555555555";

/// `j1` as a prompt for a chat that is at work in this test's own process,
/// under a config dir of its own.
fn queue_for_open_chat(c: &mut Ctx) {
    // not a process named claude
    c.seams.alive = Some(true);
    queue_job(c, "do it");
    let home = Path::new(&c.args.root).join("home");
    let pid = std::process::id();
    let entry = json!({"pid": pid, "sessionId": CHAT, "status": "busy", "kind": "interactive",
        "entrypoint": "claude-vscode", "name": "the chat", "messagingSocketPath": "p"});
    fs::create_dir_all(home.join("sessions")).unwrap();
    fs::write(
        home.join("sessions").join(format!("{pid}.json")),
        entry.to_string(),
    )
    .unwrap();
    let chat = home.join("chat.jsonl");
    fs::write(&chat, "").unwrap();
    edit_job(c, |j| {
        j["kind"] = json!("resume");
        j["sessionId"] = json!(CHAT);
        j["home"] = json!(home.to_string_lossy());
        j["path"] = json!(chat.to_string_lossy());
    });
}

/// The run of `j1` with `script` played in place of `chatqd live-run`; the
/// arguments it was to start with.
fn live_go(c: &Ctx, h: &mut StubHost, script: &str) -> Vec<String> {
    let mut start = fake(c, script);
    let seen = RefCell::new(Vec::new());
    let mut spawn = |at: &SpawnAt| {
        let mut l = at.launch.clone();
        seen.borrow_mut().clone_from(&l.args);
        l.exe = fakecli::exe().to_string_lossy().into_owned();
        l.cmd_line = format!("\"{}\"", l.exe);
        start(&SpawnAt { launch: &l, ..*at })
    };
    go(c, h, &mut spawn, &[], None);
    seen.into_inner()
}

#[test]
fn a_prompt_for_a_chat_at_work_goes_into_it() {
    let mut c = ctx("live-ok");
    queue_for_open_chat(&mut c);
    let mut h = StubHost::new(&c);
    let script = format!("wait-stdin\nout-text {INIT}\\n\nout-text {DONE}\\n\nexit 0\n");
    let args = live_go(&c, &mut h, &script);
    assert_eq!(args[0], "live-run", "{args:?}");
    let j = job_file(&c);
    assert_eq!(j["state"], "done", "{j}");
    assert_eq!(j["liveOff"], Value::Null);
    let why = j["history"][0]["why"].as_str().unwrap();
    assert_eq!(why, "attempt 1 - sent into the open chat");
    assert!(
        (h.seen.sent.iter()).any(|(_, a, _)| a.event == "done"
            && a.text.contains("Claude may not take an approval from it")),
        "{:?}",
        h.seen.sent
    );
    let seen_in = fs::read(Path::new(&c.args.root).join("fake/rec/stdin.bin")).unwrap();
    assert_eq!(seen_in, b"do it");
}

/// One try: the job is back as it was, and the next look waits for the chat.
#[test]
fn a_prompt_that_did_not_get_in_waits_for_the_chat() {
    let mut c = ctx("live-not-sent");
    queue_for_open_chat(&mut c);
    let mut h = StubHost::new(&c);
    live_go(
        &c,
        &mut h,
        "wait-stdin\nerr-text no agent of that name\\n\nexit 80\n",
    );
    let j = job_file(&c);
    assert_eq!((&j["state"], &j["attempts"]), (&json!("queued"), &json!(0)));
    assert_eq!(j["liveOff"], true, "{j}");
    assert_eq!(
        j["history"][1]["why"],
        "not sent into the open chat (no agent of that name) - waits for it"
    );
    assert!(
        !h.seen.sent.iter().any(|(_, a, _)| a.event == "failed"),
        "no alert of it"
    );

    let args = live_go(&c, &mut h, "exit 0\n");
    assert!(args.is_empty(), "it is not tried again: {args:?}");
    let j = job_file(&c);
    assert_eq!(j["state"], "queued");
    assert!(j["deferUntil"].is_string(), "{j}");
}

#[test]
fn a_prompt_that_may_have_got_in_is_never_sent_again() {
    for (code, state) in [(81, "needs-input"), (82, "failed")] {
        let mut c = ctx(&format!("live-{code}"));
        queue_for_open_chat(&mut c);
        let mut h = StubHost::new(&c);
        live_go(
            &c,
            &mut h,
            &format!("err-text look there\\n\nexit {code}\n"),
        );
        let j = job_file(&c);
        assert_eq!(j["state"], state, "{j}");
        assert_eq!(j["result"]["reason"], "look there");
    }
}

/// What says that a CLI has the chat open, while it is kept.
#[cfg(windows)]
struct ChatOpen {
    _file: Option<fs::File>,
}

/// `j1` as a prompt for an open chat of `tool`'s, at work or idle, with
/// `live.chatsIn` as given.
#[cfg(windows)]
fn queue_for_hook_chat(c: &Ctx, tool: Tool, work: bool, on: &Value) -> ChatOpen {
    use std::os::windows::fs::OpenOptionsExt;
    queue_job(c, "do it");
    let root = Path::new(&c.args.root);
    let made = |p: PathBuf| {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        p
    };
    let now = Utc::now().to_rfc3339();
    let (chat, last) = match tool {
        Tool::Antigravity => (
            made(root.join(format!(
                "antigravity-cli/brain/{AGY_ID}/.system_generated/logs/transcript.jsonl"
            ))),
            if work {
                json!({"type": "GENERIC", "status": "RUNNING"})
            } else {
                json!({"type": "PLANNER_RESPONSE", "status": "DONE", "content": "done"})
            },
        ),
        Tool::Codex => (
            made(root.join(format!("codex/sessions/2026/rollout-{AGY_ID}.jsonl"))),
            json!({"timestamp": now, "type": "event_msg", "payload": {
                "type": if work { "task_started" } else { "task_complete" }, "turn_id": "t"}}),
        ),
        Tool::Copilot => (
            made(root.join(format!("copilot/session-state/{AGY_ID}/events.jsonl"))),
            json!({"type": if work { "user.message" } else { "assistant.idle" }, "data": {}}),
        ),
    };
    fs::write(&chat, format!("{last}\n")).unwrap();
    fs::write(c.p.config(), json!({"live": {"chatsIn": on}}).to_string()).unwrap();
    edit_job(c, |j| {
        j["kind"] = json!("resume");
        j["provider"] = json!(tool.word());
        j["sessionId"] = json!(AGY_ID);
        j["path"] = json!(chat.to_string_lossy());
    });
    let mut how = fs::OpenOptions::new();
    how.write(true).create(true);
    let file = match tool {
        Tool::Antigravity => {
            let lock = made(root.join(format!("antigravity-cli/presence/{AGY_ID}.lock")));
            how.truncate(true).share_mode(0).open(lock)
        }
        // as Codex holds its rollout: read by all, written by itself
        Tool::Codex => how.truncate(false).share_mode(1).open(&chat),
        Tool::Copilot => return ChatOpen { _file: None },
    };
    ChatOpen {
        _file: Some(file.unwrap()),
    }
}

/// The two whose hold a test can play; Copilot CLI's is a process of its
/// name, which chatq-core's `runpre` and the live check have.
#[cfg(windows)]
const HELD: [Tool; 2] = [Tool::Antigravity, Tool::Codex];

#[cfg(windows)]
#[test]
fn a_prompt_for_another_clis_chat_at_work_goes_into_it() {
    // the stand-in reads a backslash as an escape
    let init = AGY_INIT.replace('\\', "\\\\");
    let codex = [
        r#"{"type":"thread.started","thread_id":"x"}"#,
        r#"{"type":"turn.started"}"#,
        r#"{"type":"turn.completed"}"#,
    ];
    for tool in HELD {
        let c = ctx(&format!("hook-live-ok-{}", tool.word()));
        // on until the user says otherwise
        let _open = queue_for_hook_chat(&c, tool, true, &Value::Null);
        let mut h = StubHost::new(&c);
        let lines = match tool {
            Tool::Codex => codex,
            _ => [init.as_str(), AGY_STEP, AGY_DONE],
        };
        let said: String = (lines.iter().map(|l| format!("out-text {l}\\n\n"))).collect();
        let args = live_go(&c, &mut h, &format!("wait-stdin\n{said}exit 0\n"));
        let offer = c.p.live_offer(tool.word(), AGY_ID);
        let offer = offer.to_string_lossy().into_owned();
        assert_eq!(
            args[..5],
            ["offer-run", "--tool", tool.word(), "--offer", &offer]
        );
        let j = job_file(&c);
        assert_eq!(j["state"], "done", "{j} {:?}", h.seen.dlog);
        let why = j["history"][0]["why"].as_str().unwrap();
        assert_eq!(why, "attempt 1 - sent into the open chat");
        assert!(
            !(h.seen.sent.iter()).any(|(_, a, _)| a.text.contains("Claude")),
            "{:?}",
            h.seen.sent
        );
        let seen_in = fs::read(Path::new(&c.args.root).join("fake/rec/stdin.bin")).unwrap();
        assert_eq!(seen_in, b"do it");
    }
}

/// Idle, or with the CLI switched off, it is waited for as ever: Antigravity's
/// job is put off, and Codex's is a run of codex's own.
#[cfg(windows)]
#[test]
fn another_clis_chat_idle_or_switched_off_is_not_offered_a_prompt() {
    for tool in HELD {
        for (name, work, on) in [("idle", false, Value::Null), ("off", true, json!([]))] {
            let c = ctx(&format!("hook-live-{name}-{}", tool.word()));
            let _open = queue_for_hook_chat(&c, tool, work, &on);
            let mut h = StubHost::new(&c);
            let args = live_go(&c, &mut h, "exit 0\n");
            assert_ne!(args.first().map(String::as_str), Some("offer-run"));
            if tool == Tool::Antigravity {
                assert!(args.is_empty(), "{name}: {args:?}");
                let j = job_file(&c);
                assert_eq!(j["state"], "queued", "{name}: {j}");
                assert!(j["deferUntil"].is_string(), "{name}: {j}");
            }
        }
    }
}

/// An agy open in a terminal has a server of its own, which takes a prompt as
/// it works and at rest. A stand-in for it holds the chat's lock.
#[cfg(any(windows, target_os = "macos"))]
#[test]
fn a_prompt_for_an_antigravity_chat_in_a_terminal_goes_by_its_server() {
    let init = AGY_INIT.replace('\\', "\\\\");
    for (name, work, kind, goes) in [
        ("work", true, "resume", true),
        ("idle", false, "resume", true),
        ("idle-continue", false, "continue", true),
        // it goes on by itself
        ("work-continue", true, "continue", false),
    ] {
        let c = ctx(&format!("agy-terminal-{name}"));
        queue_job(&c, "do it");
        let home = Path::new(&c.args.root).join("antigravity-cli");
        let chat = home.join(format!(
            "brain/{AGY_ID}/.system_generated/logs/transcript.jsonl"
        ));
        let lock = home.join(format!("presence/{AGY_ID}.lock"));
        for f in [&chat, &lock, &home.join("daemon/x")] {
            fs::create_dir_all(f.parent().unwrap()).unwrap();
        }
        let last = if work {
            json!({"type": "GENERIC", "status": "RUNNING"})
        } else {
            json!({"type": "PLANNER_RESPONSE", "status": "DONE", "content": "done"})
        };
        fs::write(&chat, format!("{last}\n")).unwrap();
        edit_job(&c, |j| {
            j["kind"] = json!(kind);
            j["provider"] = json!("antigravity");
            j["sessionId"] = json!(AGY_ID);
            j["path"] = json!(chat.to_string_lossy());
        });
        let mut how = fs::OpenOptions::new();
        how.write(true).create(true).truncate(true);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut how, 0);
        let (exe, args): (_, &[&str]) = if cfg!(windows) {
            ("ping", &["-n", "60", "127.0.0.1"])
        } else {
            ("sleep", &["60"])
        };
        let mut agy = std::process::Command::new(exe)
            .args(args)
            .stdin(how.open(&lock).unwrap())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let server = json!({"subclientType": "cli", "pid": agy.id(), "httpPort": 4321,
            "csrfToken": "never-shown"});
        fs::write(home.join("daemon/cli_4321.json"), server.to_string()).unwrap();

        let mut h = StubHost::new(&c);
        let said: String = [init.as_str(), AGY_STEP, AGY_DONE]
            .map(|l| format!("out-text {l}\\n\n"))
            .concat();
        let args = live_go(&c, &mut h, &format!("wait-stdin\n{said}exit 0\n"));
        let _ = agy.kill();
        let _ = agy.wait();
        let j = job_file(&c);
        if !goes {
            assert!(args.is_empty(), "{name}: {args:?}");
            assert_eq!(j["state"], "queued", "{name}: {j}");
            continue;
        }
        let store = home.to_string_lossy().into_owned();
        assert_eq!(args[..3], ["hub-run", "--root", &c.args.root], "{name}");
        assert_eq!(args[3], "--home");
        assert_eq!(Path::new(&args[4]), Path::new(&store));
        assert_eq!(args[5..], ["--port", "4321", "--id", AGY_ID]);
        assert_eq!(j["state"], "done", "{name}: {j} {:?}", h.seen.dlog);
        let seen_in = fs::read(Path::new(&c.args.root).join("fake/rec/stdin.bin")).unwrap();
        assert_eq!(seen_in == b"do it", kind == "resume", "{name}");
        assert!(!seen_in.is_empty(), "{name}");
    }
}

/// One try: then it is waited for. An offer left by a killed run goes with
/// the run.
#[cfg(windows)]
#[test]
fn a_prompt_another_clis_chat_did_not_take_waits_for_it() {
    for tool in HELD {
        let c = ctx(&format!("hook-live-not-sent-{}", tool.word()));
        let _open = queue_for_hook_chat(&c, tool, true, &Value::Null);
        let offer = c.p.live_offer(tool.word(), AGY_ID);
        fs::create_dir_all(offer.parent().unwrap()).unwrap();
        fs::write(&offer, "{}").unwrap();
        let mut h = StubHost::new(&c);
        let script = "wait-stdin\nerr-text its turn ended first\\n\nexit 80\n";
        live_go(&c, &mut h, script);
        assert!(!offer.exists());
        let j = job_file(&c);
        assert_eq!((&j["state"], &j["attempts"]), (&json!("queued"), &json!(0)));
        assert_eq!(j["liveOff"], true, "{j}");
        let args = live_go(&c, &mut h, "exit 0\n");
        assert_ne!(args.first().map(String::as_str), Some("offer-run"));
    }
}

#[test]
fn the_cancel_file_ends_a_real_run() {
    let c = ctx("real-cancel");
    queue_job(&c, "say hi");
    let mut start = fake(&c, &format!("out-text {INIT}\\n\nhang\n"));
    let cancel = c.p.queue_dir().join(format!("{ID}.cancel"));
    // the pre-run removes a stale cancel file, so it is made at the spawn
    let mut spawn = |at: &SpawnAt| {
        fs::write(&cancel, "").unwrap();
        start(at)
    };
    let mut h = StubHost::new(&c);
    go(&c, &mut h, &mut spawn, &[], None);

    assert!(
        h.logged("stopped cancelled, byStop false"),
        "{:?}",
        h.seen.dlog
    );
    let j = job_file(&c);
    assert_ne!(j["state"], "running", "{j}");
    assert!(!sys::alive(pid_of(&h)), "the CLI outlived its cancel");
    assert_jsonl(&c);
}

#[test]
fn a_stop_while_a_real_run_goes_ends_it_by_stop() {
    let c = ctx("real-stop");
    queue_job(&c, "say hi");
    let mut spawn = fake(&c, &format!("out-text {INIT}\\n\nhang\n"));
    let mut h = StubHost::new(&c);
    h.stop = true;
    go(&c, &mut h, &mut spawn, &[], None);

    assert!(
        h.logged("stopped cancelled, byStop true"),
        "{:?}",
        h.seen.dlog
    );
    assert!(!sys::alive(pid_of(&h)), "the CLI outlived the stop");
    assert_jsonl(&c);
}

#[test]
fn a_panic_in_the_run_kills_the_process_tree_it_unwinds_through() {
    let c = ctx("real-panic");
    queue_job(&c, "say hi");
    let pidfile = Path::new(&c.args.root).join("grandchild.pid");
    let script = format!(
        "out-text {INIT}\\n\ngrandchild {}\nhang\n",
        pidfile.display()
    );
    let mut spawn = fake(&c, &script);
    let mut h = StubHost::new(&c);
    h.boom = true;
    let r = catch_unwind(AssertUnwindSafe(|| {
        go(&c, &mut h, &mut spawn, &[], None);
    }));
    assert!(r.is_err(), "the tick panicked");

    // the guard's drop killed the CLI and what it started
    let pid = pid_of(&h);
    let until = std::time::Instant::now() + Duration::from_secs(30);
    while sys::alive(pid) {
        assert!(
            std::time::Instant::now() < until,
            "the CLI outlived the panic"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let grand: u32 = fs::read_to_string(&pidfile)
        .expect("the grandchild's pid file")
        .trim()
        .parse()
        .unwrap();
    while sys::alive(grand) {
        assert!(
            std::time::Instant::now() < until,
            "the grandchild outlived the panic"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

// the vector loader of the integration tests, as timers_replay.rs has it
#[allow(clippy::duplicate_mod)]
#[path = "../../../../chatq-core/tests/common/mod.rs"]
mod common;

/// One `inrun` case of native/vectors/timers.json through chatqd's own
/// [Tick], tick by tick on the case's clock. What the case says is what the
/// run's world says: `askingTicks` are the ticks a request is open (a tick's
/// `open` holds one, its folder holding none), `hotTicks` the ticks the
/// phone has asked for the board (the host's poll cadence is 10 s), `asks` an
/// answer sent long ago ([Host::ask_landed] is asked every tick), `stopTick`
/// the stop file and `cancelTick` the cancel file; `lineTicks` and
/// `heartbeatTicks` are the ticks just before which the CLI said a line of
/// progress, or `tool_progress`. The function the permit
/// plan makes a call of is the gate itself: its only trace is the poll it
/// sets to 5 s.
fn tick_answer(c: &Ctx, input: &Value, fl: Flavour) -> Value {
    let m = input["utcOffsetMinutes"].as_i64().expect("an offset");
    let zone = Zone::Fixed(chrono::FixedOffset::east_opt(m as i32 * 60).expect("an offset"));
    let start =
        parse_stamp_in(input["start"].as_str().expect("a start"), fl, zone).expect("a start stamp");
    let list = |f: &str| -> Vec<i64> {
        input
            .get(f)
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .map(|v| v.as_i64().expect("a whole number"))
            .collect()
    };
    let from = |f: &str| input.get(f).and_then(Value::as_i64);
    let (asking_on, hot_on) = (list("askingTicks"), list("hotTicks"));
    let (lines_on, beats_on) = (list("lineTicks"), list("heartbeatTicks"));
    let (stop_tick, cancel_tick) = (from("stopTick"), from("cancelTick"));
    let permit = input["permit"].as_bool().unwrap_or(false);

    let dir = Path::new(&c.p.data).join("permit-inrun");
    fs::create_dir_all(&dir).unwrap();
    let cancel = Path::new(&c.p.data).join("inrun.cancel");
    let _ = fs::remove_file(&cancel);
    let pp = PermitPlan {
        run_id: "r1".into(),
        dir,
        mcp_path: PathBuf::new(),
        settings_path: PathBuf::new(),
        wait_minutes: 5,
        timeout_ms: 0,
    };
    let job = json!({"title": "the chat"});
    let plan = TickPlan {
        job: &job,
        permit: permit.then_some(&pp),
        cancel: &cancel,
        timeout: Duration::ZERO,
    };

    let mut w = WatchState::default();
    if input["asks"].as_bool().unwrap_or(false) {
        let at = stamp_utc(start - TimeDelta::hours(1));
        w.caches.insert(
            "ChatqAskSent".into(),
            json!([{"k": "q1", "v": {"_type": "hashtable", "Rid": "q1", "At": at}}]),
        );
    }
    let mut h = StubHost::new(c);
    h.clock = Some(start);
    h.replying = true;
    let a = Pick {
        id: ID,
        seq: SEQ,
        was: None,
        alerts: &[],
    };
    let st = St::new();
    let mut shared = Shared::new(&mut h);
    let mut tick = Tick::new(start);
    let mut out = Vec::new();
    for (i, s) in list("ticks").iter().enumerate() {
        let n = i as i64 + 1;
        h.clock = Some(start + TimeDelta::seconds(*s));
        h.hot = hot_on.contains(&n);
        h.stop = stop_tick.is_some_and(|t| n >= t);
        h.seen = Seen::default();
        tick.open = BTreeMap::new();
        if asking_on.contains(&n) {
            let o = Open {
                until: start + TimeDelta::hours(24),
                tool: "Bash".into(),
                mtime: None,
            };
            tick.open.insert("q".into(), o);
        }
        if cancel_tick.is_some_and(|t| n >= t) {
            fs::write(&cancel, "").unwrap();
        }
        if lines_on.contains(&n) {
            tick.line(r#"{"type":"user"}"#);
        }
        if beats_on.contains(&n) {
            tick.line(TOOL_RUNS);
        }
        let end = tick
            .run(&mut h, &mut w, &a, &plan, &st, fl, &mut shared)
            .is_some();
        let mut fired: Vec<String> = Vec::new();
        if h.seen.saves > 0 {
            fired.push("state".into());
        }
        if permit {
            fired.push("permit".into());
        }
        fired.extend(h.seen.polls.iter().map(|p| format!("poll {p}")));
        if h.seen.asks > 0 {
            fired.push("ask".into());
        }
        fired.extend(h.seen.sent.iter().map(|(_, a, _)| {
            assert_eq!(a.event, "waiting", "the tick's one alert");
            "quiet".to_string()
        }));
        out.push(json!({"at": *s, "fired": fired, "end": end}));
        if end {
            break;
        }
    }
    json!({ "ticks": out })
}

#[test]
fn the_tick_is_the_vectors_in_run_tick() {
    let c = ctx("inrun");
    let mut r = common::Report::new("timers");
    let mut n = 0;
    for case in common::load("timers") {
        if case.input["kind"] != "inrun" {
            continue;
        }
        for fl in case.flavours() {
            r.check(&case, fl, &tick_answer(&c, &case.input, fl));
            n += 1;
        }
    }
    assert!(n > 0, "the vectors have in-run cases");
    r.finish();
}

/// What the journal keeps as `world` reads back as the end it was made from,
/// so a resumed post-run sees what the run's own did; a `world` that is not
/// one reads as nothing.
#[test]
fn a_runs_end_reads_back_from_the_journals_world() {
    let c = ctx("runend");
    let mut h = StubHost::new(&c);
    let now = Utc::now();
    let end = RunEnd {
        st: St::new(),
        proc: Some(Proc {
            exit_code: 1,
            std_err: "boom".into(),
            stopped: Some(Stopped::Timeout),
            pid: 321,
        }),
        spool: Some(PathBuf::from("run-j1.err")),
        run_at: Some(now),
        jsonl_from: 10,
        jsonl_to: 99,
        seen: BTreeMap::from([(
            "a".to_string(),
            chatq_core::run::Seen {
                first: now,
                done: true,
            },
        )]),
        open: BTreeMap::from([(
            "b".to_string(),
            Open {
                until: now,
                tool: "Bash".into(),
                mtime: None,
            },
        )]),
    };
    let mut io = RunWorld::new(&mut h, &c);
    io.ended(end);
    let world = io.world();
    let back = RunEnd::from_world(&world).expect("a world reads back");
    let p = back.proc.clone().expect("the process");
    assert_eq!((p.exit_code, p.pid, p.std_err.as_str()), (1, 321, "boom"));
    assert!(matches!(p.stopped, Some(Stopped::Timeout)));
    assert_eq!(back.spool, Some(PathBuf::from("run-j1.err")));
    assert_eq!((back.jsonl_from, back.jsonl_to), (10, 99));
    assert!(back.seen["a"].done && back.open["b"].tool == "Bash");
    io.ended(back);
    assert_eq!(io.world(), world, "one more round changes nothing");

    // a run that spawned nothing
    let mut refused = RunWorld::new(&mut h, &c);
    refused.ended(RunEnd {
        st: St::new(),
        proc: None,
        spool: None,
        run_at: None,
        jsonl_from: 0,
        jsonl_to: 0,
        seen: BTreeMap::new(),
        open: BTreeMap::new(),
    });
    let none = RunEnd::from_world(&refused.world()).expect("a refusal reads back");
    assert!(none.proc.is_none() && none.run_at.is_none());

    // not a world
    assert!(RunEnd::from_world(&Map::new()).is_none());
    let mut bad = world.clone();
    bad["proc"]["stopped"] = json!("sulking");
    assert!(RunEnd::from_world(&bad).is_none());
}

/// The lane rule is on where the loop runs
/// side by side and off at `parallel` 1, so N = 1 is the sequential run path by construction.
#[test]
fn the_lane_rule_is_on_at_two_runs_and_more_and_off_at_one() {
    use chatq_core::lane::LaneIo;
    let mut c = ctx("overlap");
    let mut h = StubHost::new(&c);
    assert!(RunWorld::new(&mut h, &c).runs_overlap(), "no seam: 4");
    for (parallel, on) in [
        (1, false),
        (2, true),
        (4, true),
        (8, true),
        (0, false),
        (99, true),
    ] {
        c.seams.parallel = Some(parallel);
        let mut h = StubHost::new(&c);
        let io = RunWorld::new(&mut h, &c);
        assert_eq!(io.runs_overlap(), on, "parallel {parallel}");
    }
}

/// N from config.json's `parallel`: absent
/// it is no limit; a whole number is at least 1; anything else is no limit and
/// the loop says so once; the seam outranks the key; the lane rule reads the
/// same value, and a change is seen at the next read, with no restart.
#[test]
fn n_is_the_config_key_parallel_read_at_each_pick() {
    use crate::watch::looping::{Host, parallel_in_force};
    use chatq_core::board::NO_CAP;
    use chatq_core::lane::LaneIo;
    let mut c = ctx("parallel-config");
    let put = |c: &Ctx, text: &str| {
        fs::create_dir_all(&c.p.data).unwrap();
        fs::write(c.p.config(), text).unwrap();
    };
    assert_eq!(parallel_in_force(&c), (NO_CAP, false), "no config.json");
    put(&c, "{}");
    assert_eq!(parallel_in_force(&c), (NO_CAP, false), "absent");
    let all = [
        ("1", 1, false),
        ("2", 2, false),
        ("8", 8, false),
        ("0", 1, false),
        ("-3", 1, false),
        ("9", 9, false),
        ("1000000", NO_CAP, false),
        ("3.0", 3, false),
        ("2.5", NO_CAP, true),
        ("\"2\"", NO_CAP, true),
        ("true", NO_CAP, true),
        ("null", NO_CAP, true),
        ("[2]", NO_CAP, true),
    ];
    for (v, n, bad) in all {
        put(&c, &format!("{{\"parallel\": {v}}}"));
        assert_eq!(parallel_in_force(&c), (n, bad), "parallel {v}");
        let mut h = StubHost::new(&c);
        assert_eq!(
            RunWorld::new(&mut h, &c).runs_overlap(),
            n > 1,
            "rule at {v}"
        );
    }
    // the key's name is read as PowerShell reads a member's
    put(&c, r#"{"Parallel": 3}"#);
    assert_eq!(parallel_in_force(&c), (3, false));
    // the seam outranks the key
    put(&c, r#"{"parallel": 2}"#);
    c.seams.parallel = Some(6);
    assert_eq!(parallel_in_force(&c), (6, false));
    c.seams.parallel = None;

    // the loop reads it at each pick, and says a bad value once
    put(&c, r#"{"parallel": 3}"#);
    let mut live = Live::new(&c);
    assert_eq!(live.parallel(), 3);
    put(&c, r#"{"parallel": "many"}"#);
    assert_eq!(live.parallel(), NO_CAP);
    assert_eq!(live.parallel(), NO_CAP);
    put(&c, r#"{"parallel": 1}"#);
    assert_eq!(live.parallel(), 1);
    assert_eq!(live.slots(), 1);
    let said = fs::read_to_string(c.p.log_dir().join("chatqd.log")).unwrap_or_default();
    assert_eq!(
        said.matches("config parallel is not a whole number")
            .count(),
        1,
        "{said}"
    );
}

// ------------------------------------------------------------------ resume

/// [Disk] that dies, as chatqd's process would, at its `at`-th save.
struct Dying {
    at: u32,
    saves: std::cell::Cell<u32>,
}

impl journal::Files for Dying {
    fn save(&self, path: &Path, text: &str) -> io::Result<()> {
        self.saves.set(self.saves.get() + 1);
        assert!(self.saves.get() != self.at, "chatqd died at a save");
        Disk.save(path, text)
    }
    fn read(&self, path: &Path) -> io::Result<String> {
        Disk.read(path)
    }
    fn remove(&self, path: &Path) {
        Disk.remove(path);
    }
    fn set_aside(&self, path: &Path) {
        Disk.set_aside(path);
    }
    fn list(&self, dir: &Path) -> Vec<String> {
        Disk.list(dir)
    }
}

/// A run that dies at one of its journal's saves leaves the journal, and the
/// next chatqd's [resume] finishes the job and takes the journal away: the
/// job is `done` and the journal gone wherever the death was.
#[test]
fn a_death_in_the_post_run_is_finished_by_the_resume() {
    let (mut died, mut resumed) = (0, 0);
    for at in 2..60 {
        let c = ctx(&format!("resume{at}"));
        queue_job(&c, "say hi");
        let events = Log::default();
        let asked = Rc::default();
        let mut spawn = once(Scripted::new(7001, &[INIT, DONE], false, &events), &asked);
        let mut h = StubHost::new(&c);
        let files = Dying {
            at,
            saves: std::cell::Cell::new(0),
        };
        let ran = catch_unwind(AssertUnwindSafe(|| {
            let mut w = WatchState::default();
            let mut io = RunWorld::new(&mut h, &c);
            let a = Pick {
                id: ID,
                seq: SEQ,
                was: None,
                alerts: &[],
            };
            run_job(&mut io, &Events::new(), &mut spawn, &files, &mut w, &a);
        }));
        if ran.is_ok() {
            break;
        }
        died += 1;
        let journal = journal::file(&c.p, ID);
        if !journal.exists() {
            continue;
        }
        resumed += 1;
        let mut h = StubHost::new(&c);
        let mut w = WatchState::default();
        crate::watch::resume::resume(&mut h, &c, &mut w, &Disk);
        assert!(!journal.exists(), "death {at}: the journal is gone");
        assert_eq!(
            job_file(&c)["state"],
            "done",
            "death {at}: {:?}",
            h.seen.dlog
        );
        assert!(h.saves_and_boards(), "death {at}: W saved and the board");
    }
    assert!(
        died > 2 && resumed > 2,
        "the post-run saves its journal more than twice ({died} deaths, {resumed} journals)"
    );
}

/// What the run took is on the written history once, as the post-run put it
/// there: a restart compares that text with the journal's ([journal::landed]).
#[test]
fn what_the_run_took_is_written_once() {
    use chatq_core::runpost::PostIo;
    let c = ctx("took");
    queue_job(&c, "say hi");
    let mut h = StubHost::new(&c);
    let mut io = RunWorld::new(&mut h, &c);
    let mut job = job_file(&c);
    let result = json!({"kind": "done"});
    PostIo::complete_job(&mut io, &mut job, "done", &result, "finished");
    job["history"][0]["why"] = json!("finished - took high");
    io.write_job(&job, "took high");
    assert_eq!(job_file(&c)["history"][0]["why"], "finished - took high");
}

/// A run's end asks for a repeating job's next copy, once its job is written;
/// a move that ends no job, or a job that is gone, asks for none. The copy is
/// noted as owed before the write, for a chatqd that dies in between.
#[test]
fn only_a_job_that_ended_asks_for_its_next_copy() {
    use chatq_core::repeat;
    use chatq_core::runpost::PostIo;
    let c = ctx("repeats");
    queue_job(&c, "say hi");
    let mut h = StubHost::new(&c);
    let mut io = RunWorld::new(&mut h, &c);
    let mut job = job_file(&c);
    job["every"] = json!("2h");
    PostIo::set_job_state(&mut io, &mut job, "queued", "limited");
    io.write_job(&job, "");
    assert!(repeat::owed(&c.p, c.fl).is_empty());
    let result = json!({"kind": "done"});
    PostIo::complete_job(&mut io, &mut job, "done", &result, "finished");
    io.write_job(&job, "");
    let noted = repeat::owed(&c.p, c.fl);
    assert_eq!(noted.len(), 1);
    assert_eq!((&*noted[0].id, &*noted[0].why), (ID, "finished"));
    fs::remove_file(c.p.queue_dir().join(format!("{ID}.json"))).unwrap();
    PostIo::complete_job(&mut io, &mut job, "done", &result, "gone");
    io.write_job(&job, "");
    assert_eq!(h.seen.repeats, ["finished"]);
    assert!(repeat::owed(&c.p, c.fl).is_empty(), "nothing ended");
}

/// A run's end keeps how long its chat's transcript was then.
#[test]
fn a_jobs_end_keeps_its_transcripts_length() {
    use chatq_core::runpost::PostIo;
    let c = ctx("endlen");
    queue_job(&c, "say hi");
    let chat = c.p.queue_dir().join("chat.jsonl");
    fs::write(&chat, "0123456789").unwrap();
    let mut h = StubHost::new(&c);
    let mut io = RunWorld::new(&mut h, &c);
    let mut job = job_file(&c);
    job["path"] = json!(chat.to_str().unwrap());
    let result = json!({"kind": "done"});
    PostIo::complete_job(&mut io, &mut job, "done", &result, "finished");
    assert_eq!(job["endLen"], json!(10));
}

#[test]
fn a_resume_with_no_journal_does_nothing() {
    let c = ctx("resume-none");
    let mut h = StubHost::new(&c);
    let mut w = WatchState::default();
    crate::watch::resume::resume(&mut h, &c, &mut w, &Disk);
    assert!(h.seen.saves == 0 && h.seen.boards == 0);
}

#[test]
fn only_a_hub_or_sidebar_run_has_a_cancel_of_its_own() {
    let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    for word in ["hub-run", "sidebar-run"] {
        let l = Launch {
            exe: "chatqd.exe".into(),
            args: args(&[word, "--root", "R", "--id", "c1"]),
            ..Launch::default()
        };
        let (exe, a) = hub_cancel_of(&l).expect(word);
        assert_eq!(exe, "chatqd.exe");
        assert_eq!(a.last().map(String::as_str), Some("--cancel"));
        assert_eq!(a[..a.len() - 1], l.args[..]);
    }
    // a CLI's own line, one that only holds the word, and no line
    for other in [
        &["-p", "hub-run"][..],
        &["exec", "resume", "sidebar-run", "-"],
        &[],
    ] {
        let l = Launch {
            exe: "agy.exe".into(),
            args: args(other),
            ..Launch::default()
        };
        assert!(hub_cancel_of(&l).is_none(), "{other:?}");
    }
}

/// [LiveProc::kill] of a hub or sidebar run starts its `--cancel`: a copy of
/// fake-cli stands for the exe, and the script beside it records the call.
#[test]
fn a_killed_runs_own_cancel_is_started() {
    let c = ctx("hub-cancel");
    let root = Path::new(&c.args.root);
    let dir = root.join("cancel");
    fs::create_dir_all(&dir).unwrap();
    let exe = dir.join(format!("canceller{}", std::env::consts::EXE_SUFFIX));
    fs::copy(fakecli::exe(), &exe).unwrap();
    fs::write(dir.join("fake-script"), "exit 0\n").unwrap();
    // the run itself hangs until it is killed
    let hang = dir.join("hang.txt");
    fs::write(&hang, "hang\n").unwrap();
    let exe_text = exe.to_string_lossy().into_owned();
    let launch = Launch {
        exe: exe_text.clone(),
        args: ["hub-run", "--id", "c1"].map(String::from).into(),
        cmd_line: format!("\"{exe_text}\" hub-run --id c1"),
        cwd: c.args.root.clone(),
        set_env: vec![(
            "FAKE_SCRIPT".into(),
            Some(hang.to_string_lossy().into_owned()),
        )],
        log: root.join("run.jsonl"),
        ..Launch::default()
    };
    let events = Events::new();
    let mut proc = spawn_live(&SpawnAt {
        launch: &launch,
        events: &events,
        stdin: &dir.join("run.stdin"),
        spool: &dir.join("run.err"),
        fl: c.fl,
    })
    .unwrap();
    proc.cut();
    proc.kill();
    proc.wait();
    let calls = fs::read_to_string(dir.join("fake-calls.txt")).unwrap_or_default();
    assert_eq!(
        calls.lines().collect::<Vec<_>>(),
        ["hub-run\t--id\tc1\t--cancel"]
    );
}

/// A cancel that fails says so, and nothing of its arguments is in the words.
#[test]
fn a_cancel_that_fails_is_told_without_its_arguments() {
    let c = ctx("hub-cancel-fails");
    let dir = Path::new(&c.args.root).join("cancel");
    fs::create_dir_all(&dir).unwrap();
    let exe = dir.join(format!("canceller{}", std::env::consts::EXE_SUFFIX));
    let exe_text = exe.to_string_lossy().into_owned();
    let args = ["hub-run", "--cancel"].map(String::from);
    let wait = Duration::from_secs(30);

    // no such program
    let none = dir.join("gone").to_string_lossy().into_owned();
    assert_eq!(
        send_cancel(&none, &args, wait),
        Some("did not start".into())
    );

    fs::copy(fakecli::exe(), &exe).unwrap();
    fs::write(dir.join("fake-script"), "exit 3\n").unwrap();
    assert_eq!(send_cancel(&exe_text, &args, wait), Some("ended 3".into()));

    // it ends by itself after the wait has given up
    fs::write(dir.join("fake-script"), "sleep 2000\nexit 0\n").unwrap();
    assert_eq!(
        send_cancel(&exe_text, &args, Duration::from_millis(100)),
        Some("has not ended after 0 s".into())
    );
}

#[test]
fn a_failed_cancel_is_one_line_of_the_log() {
    let c = ctx("hub-cancel-logged");
    queue_job(&c, "say hi");
    let events = Log::default();
    let mut p = Scripted::new(7061, &[INIT], true, &events);
    p.kill_said = Some("did not start".into());
    let asked = Rc::default();
    let mut start = once(p, &asked);
    let cancel = c.p.queue_dir().join(format!("{ID}.cancel"));
    // the pre-run removes a stale cancel file, so it is made at the spawn
    let mut spawn = |at: &SpawnAt| {
        fs::write(&cancel, "").unwrap();
        start(at)
    };
    let mut h = StubHost::new(&c);
    go(&c, &mut h, &mut spawn, &[], None);

    let said: Vec<_> = h
        .seen
        .dlog
        .iter()
        .filter(|l| l.contains("its cancel"))
        .collect();
    assert_eq!(said, [&format!("run #{SEQ}: its cancel did not start")]);
}

/// The end of a run as its windows read it: a job still running is said
/// failed, the handover's id stays only where a window closed the chat's tab,
/// and the run's own record is left as it was.
#[test]
fn the_ended_state_says_failed_and_keeps_the_handover_id_only_for_a_closed_tab() {
    let c = ctx("ended");
    let mut h = StubHost::new(&c);
    let mut io = RunWorld::new(&mut h, &c);
    let job = json!({"id": "j1", "seq": 7, "state": "running", "sessionId": "s1"});
    let mut run = chatq_core::runstate::Run {
        host_pids: vec![4242],
        handover_id: Some("h-13".into()),
        ..Default::default()
    };
    let ended = || chatq_core::runstate::read(&c.p, c.fl, "j1").expect("a run-state");
    chatq_core::runpost::PostIo::write_ended(&mut io, &job, &run);
    let a = ended();
    assert_eq!(a["phase"], "ended");
    assert_eq!(a["state"], "failed");
    assert!(a["handoverId"].is_null(), "no tab closed: {a}");
    run.tab_closed = true;
    chatq_core::runpost::PostIo::write_ended(&mut io, &job, &run);
    assert_eq!(ended()["handoverId"], "h-13");
    assert!(run.tab_closed && run.handover_id.as_deref() == Some("h-13"));
    assert_eq!(job["state"], "running", "the caller's job is left to it");
    let queued = json!({"id": "j1", "seq": 7, "state": "queued", "sessionId": "s1"});
    chatq_core::runpost::PostIo::write_ended(&mut io, &queued, &run);
    assert_eq!(ended()["state"], "queued");
}

#[test]
fn no_reset_alert_for_a_job_no_longer_queued_as_its_run_starts() {
    let c = ctx("gate-gone");
    queue_job(&c, "say hi");
    edit_job(&c, |j| j["state"] = json!("removed"));
    queue_job_as(&c, ("j2", "8"), "one");
    queue_job_as(&c, ("j3", "9"), "two");
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7030, &[], false, &events), &asked);
    let mut h = StubHost::new(&c);
    let was = Blocked {
        until: Utc::now(),
        kind: json!("limit"),
        source: Value::Null,
        at: None,
    };
    go(&c, &mut h, &mut spawn, &[], Some(&was));
    assert!(h.seen.resets.is_empty(), "{:?}", h.seen.resets);
}

#[test]
fn a_refused_launch_leaves_no_permit_folder() {
    let c = ctx("refused-permit");
    queue_job(&c, "say hi");
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7031, &[], false, &events), &asked);
    let mut h = StubHost::new(&c);
    let mut w = WatchState::default();
    let mut io = RunWorld::new(&mut h, &c);
    io.set_seq(SEQ);
    let Pre::Go(plan) = runpre::plan(&mut io, &mut w, ID) else {
        panic!("the job goes");
    };
    let mut plan = *plan;
    let dir = c.p.permit_dir().join(ID);
    fs::create_dir_all(&dir).unwrap();
    plan.permit = Some(PermitPlan {
        run_id: "runR".into(),
        dir: dir.clone(),
        mcp_path: dir.join("mcp.json"),
        settings_path: dir.join("settings.json"),
        wait_minutes: 10,
        timeout_ms: 780_000,
    });
    plan.launch.out = Some(json!({"kind": "failed", "reason": "cannot be handed a quote"}));
    let a = Pick {
        id: ID,
        seq: SEQ,
        was: None,
        alerts: &[],
    };
    let got = launch(
        &mut io,
        &Events::new(),
        &mut spawn,
        &Disk,
        &mut w,
        &a,
        plan,
        RunSeams::default(),
    );
    assert!(matches!(got, Started::Done));
    assert!(asked.borrow().is_empty(), "no process");
    assert!(!dir.exists(), "the permit's folder is gone");
}

#[test]
fn a_run_whose_process_does_not_start_takes_its_settings_file_with_it() {
    let c = ctx("ownset-nostart");
    queue_job(&c, "say hi");
    let mut h = StubHost::new(&c);
    let mut w = WatchState::default();
    let mut io = RunWorld::new(&mut h, &c);
    io.set_seq(SEQ);
    let Pre::Go(plan) = runpre::plan(&mut io, &mut w, ID) else {
        panic!("the job goes");
    };
    let mut plan = *plan;
    let own = Path::new(&c.p.data)
        .join("run-settings")
        .join(format!("{ID}.json"));
    fs::create_dir_all(own.parent().unwrap()).unwrap();
    fs::write(&own, "{}").unwrap();
    plan.launch.own_set = Some(own.clone());
    let there = own.clone();
    let mut spawn = move |_: &SpawnAt| -> io::Result<Box<dyn RunProc>> {
        assert!(there.exists(), "it was there for the process");
        Err(io::Error::other("no such program"))
    };
    let a = Pick {
        id: ID,
        seq: SEQ,
        was: None,
        alerts: &[],
    };
    launch(
        &mut io,
        &Events::new(),
        &mut spawn,
        &Disk,
        &mut w,
        &a,
        plan,
        RunSeams::default(),
    );
    assert!(!own.exists());
}

#[test]
fn the_deadline_ends_a_codex_run_too() {
    let c = ctx("deadline-codex");
    queue_job(&c, "say hi");
    edit_job(&c, |j| j["provider"] = json!("codex"));
    let events = Log::default();
    let asked = Rc::default();
    let mut spawn = once(Scripted::new(7032, &[], true, &events), &asked);
    let mut h = StubHost::new(&c);
    h.timeout = Some(Duration::from_secs(3600));
    h.late = Some(TimeDelta::days(30));
    go(&c, &mut h, &mut spawn, &[], None);
    assert!(
        h.logged("stopped timeout, byStop false"),
        "{:?}",
        h.seen.dlog
    );
    assert_ne!(job_file(&c)["state"], "running");
}
