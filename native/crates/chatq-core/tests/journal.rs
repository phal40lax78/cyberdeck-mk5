//! The post-run journal over the cases
//! of native/vectors/run-complete.json: the world of each case is
//! [rcworld::Scripted], the Io a walk is killed in and a restart finishes
//! over.
//!
//! The big test kills the walk of every case at every call of its Io, twice
//! (before the call's effect, and after it but before the journal's mark),
//! then restarts through [journal::restart], the function chatqd's start
//! calls, over the journal as the death left it, with a fresh Io; and checks
//! the union of what the two made against the walk that was never killed. The
//! journal's files are in memory ([rcworld::MemFiles]), which `Disk` is
//! swapped for in the one test that reads them off the real folder.

#![cfg(windows)]

mod common;
#[path = "common/rcworld.rs"]
mod rcworld;

use chatq_core::autostreak::Stepped;
use chatq_core::culture::Culture;
use chatq_core::journal::{
    self, Class, Disk, Ended, Env, Files, Journal, Rec, Restart, State, Unread, class_of,
};
use chatq_core::lane::{Alert, LaneIo, Page};
use chatq_core::paths::Paths;
use chatq_core::probe::Probe;
use chatq_core::run::{PermitPlan, Plan};
use chatq_core::runcarry::Took;
use chatq_core::runlive::{Listed, ShowArgs};
use chatq_core::runpost::{PostIo, Ran};
use chatq_core::runstate::Run;
use chatq_core::state::WatchState;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::transcript::Last;
use chatq_core::worktree::Status;
use common::{Case, load};
use rcworld::{MemFiles, PID, Scripted, seeded, world};
use serde_json::{Map, Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::rc::Rc;

const VERSION: &str = "1.3.31";

/// What a killed walk unwinds with. [panic::resume_unwind] does not run the
/// panic hook, so a death is silent, and nothing runs after it that a dead
/// process would not skip.
struct Died;

#[derive(Clone, Copy)]
struct Target {
    /// the call, counted over every call the inner Io gets
    k: usize,
    /// after the effect, before the journal's mark
    after: bool,
}

type Effects = Rc<RefCell<Vec<(String, String)>>>;
type Ops = Rc<RefCell<Vec<&'static str>>>;

/// An Io that passes every call to a [Scripted], keeps what the calls with an
/// effect made, and dies at its [Target].
struct Tap {
    inner: Scripted,
    n: usize,
    target: Option<Target>,
    /// (op, key) of each effect, in order, shared with every Tap of a run
    effects: Effects,
    /// each call's op, in order
    ops: Ops,
    /// set when the window question threw, shared with every Tap of a run
    threw: Rc<Cell<bool>>,
}

impl Tap {
    fn new(
        inner: Scripted,
        target: Option<Target>,
        effects: &Effects,
        ops: &Ops,
        threw: &Rc<Cell<bool>>,
    ) -> Tap {
        Tap {
            inner,
            n: 0,
            target,
            effects: effects.clone(),
            ops: ops.clone(),
            threw: threw.clone(),
        }
    }

    fn hit<T>(
        &mut self,
        op: &'static str,
        key: impl FnOnce() -> String,
        f: impl FnOnce(&mut Scripted) -> T,
    ) -> T {
        let k = self.n;
        self.n += 1;
        self.ops.borrow_mut().push(op);
        let t = self.target.filter(|t| t.k == k);
        if t.is_some_and(|t| !t.after) {
            panic::resume_unwind(Box::new(Died));
        }
        let r = f(&mut self.inner);
        if class_of(op) != Class::Read {
            self.effects.borrow_mut().push((op.to_string(), key()));
        }
        if t.is_some_and(|t| t.after) {
            panic::resume_unwind(Box::new(Died));
        }
        r
    }
}

impl LaneIo for Tap {
    fn now(&mut self) -> Instant {
        self.hit("now", String::new, |s| s.now())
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
    fn probe(&mut self, job: &Value) -> Result<Probe, String> {
        self.inner.probe(job)
    }
    fn block(&mut self, job: &Value) -> Result<Option<Instant>, String> {
        self.hit("block", String::new, |s| s.block(job))
    }
    fn status(&mut self) -> Page {
        self.hit("status", String::new, |s| s.status())
    }
    fn log(&mut self, line: &str) {
        self.hit("log", || line.to_string(), |s| s.log(line));
    }
}

impl PostIo for Tap {
    fn prompt_landed(&mut self, job: &Value, prompt: &str) -> bool {
        self.hit("prompt_landed", String::new, |s| {
            s.prompt_landed(job, prompt)
        })
    }
    fn last_turn(&mut self, path: &str) -> Result<Option<Last>, String> {
        self.hit("last_turn", String::new, |s| s.last_turn(path))
    }
    fn config(&mut self) -> Value {
        self.hit("config", String::new, |s| s.config())
    }
    fn complete_job(&mut self, job: &mut Value, state: &str, result: &Value, why: &str) {
        self.hit("complete_job", String::new, |s| {
            s.complete_job(job, state, result, why);
        });
    }
    fn set_job_state(&mut self, job: &mut Value, state: &str, why: &str) {
        self.hit("set_job_state", String::new, |s| {
            s.set_job_state(job, state, why);
        });
    }
    fn complete_job_existing(&mut self, job: &mut Value, state: &str, result: &Value, why: &str) {
        self.hit("complete_job", String::new, |s| {
            s.complete_job_existing(job, state, result, why);
        });
    }
    fn set_job_state_existing(&mut self, job: &mut Value, state: &str, why: &str) {
        self.hit("set_job_state", String::new, |s| {
            s.set_job_state_existing(job, state, why);
        });
    }
    fn auto_streak(&mut self, job: &Value) -> Stepped {
        self.hit("auto_streak", String::new, |s| s.auto_streak(job))
    }
    fn save_state(&mut self, w: &WatchState) {
        self.hit("save_state", String::new, |s| s.save_state(w));
    }
    fn board(&mut self) {
        self.hit("board", String::new, |s| s.board());
    }
    fn run_outcome(&mut self, plan: &Plan) -> Result<Value, String> {
        self.hit("run_outcome", String::new, |s| s.run_outcome(plan))
    }
    fn remove_cancel(&mut self, path: &Path) {
        self.hit("remove_cancel", String::new, |s| s.remove_cancel(path));
    }
    fn close_permit_run(&mut self, job: &mut Value, permit: &PermitPlan) {
        self.hit("close_permit_run", String::new, |s| {
            s.close_permit_run(job, permit);
        });
    }
    fn clear_permit_failure(&mut self) {
        self.hit("clear_permit_failure", String::new, |s| {
            s.clear_permit_failure();
        });
    }
    fn new_chat_path(&mut self, job: &mut Value) {
        self.hit("new_chat_path", String::new, |s| s.new_chat_path(job));
    }
    fn held_title(&mut self, job: &mut Value) {
        self.hit("held_title", String::new, |s| s.held_title(job));
    }
    fn permit_log(&mut self, text: &str) {
        self.hit("permit_log", || text.to_string(), |s| s.permit_log(text));
    }
    fn save_permit_failure(&mut self, seq: &Value, why: &str) {
        self.hit("save_permit_failure", String::new, |s| {
            s.save_permit_failure(seq, why);
        });
    }
    fn late_window(&mut self, job: &Value, run_start: Instant) -> Result<bool, String> {
        self.hit("late_window", String::new, |s| {
            s.late_window(job, run_start)
        })
    }
    fn run_took(&mut self, path: &str, from: i64) -> Option<Took> {
        self.hit("run_took", String::new, |s| s.run_took(path, from))
    }
    fn relist(&mut self, job: &Value) -> Result<Listed, String> {
        self.hit("relist", String::new, |s| s.relist(job))
    }
    fn idle_seconds(&mut self) -> Option<f64> {
        self.hit("idle_seconds", String::new, |s| s.idle_seconds())
    }
    fn show_fresh(&mut self, job: &Value, args: &ShowArgs) -> Result<Option<String>, String> {
        let r = self.hit("show_fresh", String::new, |s| s.show_fresh(job, args));
        if r.is_err() {
            self.threw.set(true);
        }
        r
    }
    fn reload_request(&mut self, title: &str, cwd: &str, kind: &str) {
        self.hit("reload_request", String::new, |s| {
            s.reload_request(title, cwd, kind);
        });
    }
    fn worktree_status(&mut self, entry: &Value) -> Status {
        self.hit("worktree_status", String::new, |s| s.worktree_status(entry))
    }
    fn job_log(&mut self, text: &str) {
        self.hit("job_log", || text.to_string(), |s| s.job_log(text));
    }
    fn write_job(&mut self, job: &Value, took: &str) {
        self.hit(
            "write_job",
            || format!("{job}{took}"),
            |s| {
                s.write_job(job, took);
            },
        );
    }
    fn write_ended(&mut self, job: &Value, run: &Run) {
        self.hit("write_ended", String::new, |s| s.write_ended(job, run));
    }
    fn send_alerts(&mut self, alerts: &[Alert], tag: &str) -> bool {
        self.hit(
            "send_alerts",
            || format!("{tag}{alerts:?}"),
            |s| s.send_alerts(alerts, tag),
        )
    }
}

/// chatqd as the restart path sees it: the job's file, and an Io over the
/// world the dead one had, called nothing yet.
struct Host {
    base: Scripted,
    store: Rc<RefCell<Value>>,
    effects: Effects,
    ops: Ops,
    threw: Rc<Cell<bool>>,
}

impl Restart for Host {
    fn job(&mut self, _id: &str) -> Option<Value> {
        Some(self.store.borrow().clone())
    }
    fn post_io<'a>(&'a mut self, _j: &Journal) -> Box<dyn PostIo + 'a> {
        Box::new(Tap::new(
            self.base.again(),
            None,
            &self.effects,
            &self.ops,
            &self.threw,
        ))
    }
}

/// A case's world with the journal's files and the Io's logs around it.
struct Rig {
    plan: Plan,
    ran: Ran,
    live: WatchState,
    paths: Paths,
    files: MemFiles,
    host: Host,
    tap: Option<Tap>,
    effects: Effects,
    ops: Ops,
    threw: Rc<Cell<bool>>,
    input: Value,
}

fn rig(dir: &Path, fl: Flavour, case: &Case, target: Option<Target>) -> Rig {
    let sep = case.expect(fl)["timeSep"].as_str().unwrap().to_string();
    let wd = world(dir, fl, &case.input, &sep);
    let effects: Effects = Rc::default();
    let ops: Ops = Rc::default();
    let threw: Rc<Cell<bool>> = Rc::default();
    let host = Host {
        base: wd.io.again(),
        store: wd.io.store.clone(),
        effects: effects.clone(),
        ops: ops.clone(),
        threw: threw.clone(),
    };
    Rig {
        paths: wd.io.paths.clone(),
        tap: Some(Tap::new(wd.io, target, &effects, &ops, &threw)),
        plan: wd.plan,
        ran: wd.ran,
        live: wd.w,
        files: MemFiles::default(),
        host,
        effects,
        ops,
        threw,
        input: case.input.clone(),
    }
}

impl Rig {
    fn env(&self) -> Env<'_> {
        Env {
            paths: &self.paths,
            version: VERSION,
            pid: PID,
            files: &self.files,
            die_at: None,
        }
    }

    /// The first walk, until it ends or dies.
    fn walk(&mut self) -> Result<journal::Out, ()> {
        let mut tap = self.tap.take().expect("one walk");
        let (plan, ran) = (self.plan.clone(), self.ran);
        let mut live = self.live.clone();
        let env = Env {
            paths: &self.paths,
            version: VERSION,
            pid: PID,
            files: &self.files,
            die_at: None,
        };
        let r = panic::catch_unwind(AssertUnwindSafe(|| {
            journal::post(&env, &mut tap, &mut live, plan, ran, Map::new())
        }));
        match r {
            Ok(out) => {
                self.live = live;
                self.tap = Some(tap);
                Ok(out)
            }
            Err(p) if p.is::<Died>() => Err(()),
            Err(p) => panic::resume_unwind(p),
        }
    }

    /// chatqd starts again: W as the file left it, then the restart path.
    fn restart(&self) -> (Vec<journal::Resumed>, WatchState) {
        let mut w = match self.host.base.disk_w.borrow().as_ref() {
            Some(d) => WatchState::from_w(d).expect("the W the dead one saved"),
            None => seeded(self.input.get("w")),
        };
        let mut host = Host {
            base: self.host.base.again(),
            store: self.host.store.clone(),
            effects: self.effects.clone(),
            ops: self.ops.clone(),
            threw: self.threw.clone(),
        };
        let done = journal::restart(&self.env(), &mut w, &mut host);
        (done, w)
    }
}

fn cases() -> Vec<Case> {
    load("run-complete")
}

fn count(effects: &[(String, String)]) -> BTreeMap<(String, String), usize> {
    let mut m = BTreeMap::new();
    for e in effects {
        *m.entry(e.clone()).or_insert(0) += 1;
    }
    m
}

/// What a walk that was never killed made, for the dead walks to be held to.
struct Whole {
    effects: Vec<(String, String)>,
    calls: usize,
    kind: &'static str,
    caught: Option<String>,
    store: Value,
    w: Value,
    sent: Vec<Value>,
    /// the window question threw: a restart answers it with its default
    threw: bool,
}

fn kind_of(e: &Ended) -> &'static str {
    match e {
        Ended::Done(_) => "done",
        Ended::Caught(_) => "caught",
        Ended::Dropped(_) => "dropped",
    }
}

fn whole(dir: &Path, fl: Flavour, case: &Case) -> Whole {
    let mut r = rig(dir, fl, case, None);
    let out = r.walk().expect("a walk nobody kills");
    assert!(
        r.files.0.borrow().is_empty(),
        "{}: the journal is gone when the post-run is done",
        case.name
    );
    let caught = match &out.ended {
        Ended::Done(p) | Ended::Caught(p) => p.caught.clone(),
        Ended::Dropped(why) => panic!("{}: dropped: {why}", case.name),
    };
    Whole {
        effects: r.effects.borrow().clone(),
        calls: r.ops.borrow().len(),
        kind: kind_of(&out.ended),
        caught,
        store: r.host.store.borrow().clone(),
        w: r.live.to_w(),
        sent: r.host.base.sent.borrow().clone(),
        threw: r.threw.get(),
    }
}

/// One death and the restart after it: what is wrong with the end it came to,
/// if anything. None where the walk did not reach call `k`.
fn die_at(
    dir: &Path,
    fl: Flavour,
    case: &Case,
    k: usize,
    after: bool,
    whole: &Whole,
) -> Option<Vec<String>> {
    let mut r = rig(dir, fl, case, Some(Target { k, after }));
    if r.walk().is_ok() {
        return None;
    }
    let died_op = *r.ops.borrow().last().unwrap();
    let mut bad = Vec::new();
    let (done, w) = r.restart();
    let [one] = done.as_slice() else {
        return Some(vec![format!("{} journals found, not one", done.len())]);
    };
    // A call answered by its default: where the
    // whole walk's answer was a throw, the restart's walk goes on and ends
    // another way, so only that it ends once, with the journal gone, holds.
    if died_op == "show_fresh" && whole.threw {
        if !r.files.0.borrow().is_empty() {
            bad.push("the journal is left on disk".into());
        }
        for (e, n) in count(&r.effects.borrow()) {
            if matches!(class_of(&e.0), Class::Guarded | Class::Once) && n > 1 {
                bad.push(format!("{} made {n} times", e.0));
            }
        }
        return Some(bad);
    }
    let kind = kind_of(&one.out.ended);
    if kind != whole.kind {
        bad.push(format!(
            "ended {kind} ({:?}), not {}",
            one.out.ended, whole.kind
        ));
    }
    if let Ended::Done(p) | Ended::Caught(p) = &one.out.ended
        && p.caught != whole.caught
    {
        bad.push(format!("caught {:?}, not {:?}", p.caught, whole.caught));
    }
    if !r.files.0.borrow().is_empty() {
        bad.push("the journal is left on disk".into());
    }
    if *r.host.store.borrow() != whole.store {
        bad.push("the job's file is not as the whole walk leaves it".into());
    }
    if w.to_w() != whole.w {
        bad.push("W is not as the whole walk leaves it".into());
    }

    // what the two walks made, against what the whole one did
    let skipped = matches!(died_op, "show_fresh" | "auto_streak");
    let keep = |e: &&(String, String)| !(skipped && matches!(e.0.as_str(), "send_alerts" | "log"));
    let got: Vec<_> = r.effects.borrow().iter().filter(keep).cloned().collect();
    let want: Vec<_> = whole.effects.iter().filter(keep).cloned().collect();
    let (got, want) = (count(&got), count(&want));
    let mut missing = 0;
    for (e, n) in &want {
        let have = got.get(e).copied().unwrap_or(0);
        match class_of(&e.0) {
            Class::Guarded | Class::Once => {
                if have > *n {
                    bad.push(format!("{} made {have} times, once in the whole walk", e.0));
                }
                missing += n.saturating_sub(have);
                if have < *n && !(e.0 == died_op && !after) {
                    bad.push(format!("{} {:?} is missing", e.0, e.1));
                }
            }
            _ => {
                if have == 0 {
                    bad.push(format!("{} {:?} is missing", e.0, e.1));
                }
            }
        }
    }
    if missing > 1 {
        bad.push(format!("{missing} calls with an effect are missing"));
    }
    for e in got.keys() {
        if !want.contains_key(e) {
            bad.push(format!("{} {:?} is not in the whole walk", e.0, e.1));
        }
    }
    let sent = r.host.base.sent.borrow().len();
    if !skipped && sent > whole.sent.len() {
        bad.push(format!(
            "{sent} alert steps, {} in the whole walk",
            whole.sent.len()
        ));
    }
    Some(bad)
}

/// Every case of the vector, killed at every call both ways: the failures.
fn sweep(root: &Path, fl: Flavour, only: impl Fn(usize) -> bool + Sync) -> Vec<String> {
    let all = cases();
    let threads = 4;
    let mut failures = Vec::new();
    std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let (all, only) = (&all, &only);
                s.spawn(move || {
                    let mut out = Vec::new();
                    for (i, case) in all
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| i % threads == t && only(*i))
                    {
                        let dir = root.join(format!("{i:03}-{t}"));
                        let w = whole(&dir, fl, case);
                        for k in 0..w.calls {
                            for after in [false, true] {
                                let Some(bad) = die_at(&dir, fl, case, k, after, &w) else {
                                    out.push(format!("{}: no death at call {k}", case.name));
                                    continue;
                                };
                                for b in bad {
                                    out.push(format!(
                                        "{}: killed {} call {k}: {b}",
                                        case.name,
                                        if after { "after" } else { "before" }
                                    ));
                                }
                            }
                        }
                        let _ = std::fs::remove_dir_all(&dir);
                    }
                    out
                })
            })
            .collect();
        for h in handles {
            failures.extend(h.join().expect("a sweep thread"));
        }
    });
    failures
}

fn test_root(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data")
        .join(name)
}

#[test]
fn a_death_at_every_call_is_finished_by_the_next_chatqd() {
    let mut failures = sweep(&test_root("journal_death"), Flavour::Core, |_| true);
    failures.extend(sweep(
        &test_root("journal_death_5"),
        Flavour::Desktop,
        |i| i % 19 == 0,
    ));
    assert!(
        failures.is_empty(),
        "{} failures, the first {}:\n{}",
        failures.len(),
        failures.len().min(20),
        failures
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

// ---- the rules, one case at a time --------------------------------------------

/// The case of the vector that is called `name`'s first words: 0 is a plain
/// done, 52 a post-run that throws, 192 a permit run that ends queued.
const DONE: usize = 0;
const THROWS: usize = 52;
const QUEUED: usize = 192;

fn rules(name: &str) -> PathBuf {
    test_root("journal_rules").join(name)
}

/// A walk of case `i` killed at the first call of `op`, before it or after.
fn dead(name: &str, i: usize, op: &str, after: bool) -> Rig {
    let case = &cases()[i];
    let dir = rules(name);
    let mut probe = rig(&dir, Flavour::Core, case, None);
    probe.walk().expect("a walk nobody kills");
    let k = probe
        .ops
        .borrow()
        .iter()
        .position(|o| *o == op)
        .unwrap_or_else(|| panic!("case {i} makes no {op} call"));
    let mut r = rig(&dir, Flavour::Core, case, Some(Target { k, after }));
    assert!(r.walk().is_err(), "the walk lives past call {k}");
    r
}

/// The one journal file the dead walk left.
fn left(r: &Rig) -> PathBuf {
    let m = r.files.0.borrow();
    assert_eq!(
        m.len(),
        1,
        "one journal file: {:?}",
        m.keys().collect::<Vec<_>>()
    );
    m.keys().next().unwrap().clone()
}

/// The journal's text edited as a Value, and put back.
fn edit(r: &Rig, f: impl FnOnce(&mut Value)) {
    let path = left(r);
    let mut v: Value = serde_json::from_str(&r.files.read(&path).unwrap()).unwrap();
    f(&mut v);
    r.files.save(&path, &v.to_string()).unwrap();
}

fn only(done: Vec<journal::Resumed>) -> journal::Resumed {
    let mut it = done.into_iter();
    let one = it.next().expect("one journal looked at");
    assert!(it.next().is_none(), "one journal looked at, not two");
    one
}

fn dropped_why(done: Vec<journal::Resumed>) -> String {
    match only(done).out.ended {
        Ended::Dropped(why) => why,
        other => panic!("not dropped: {other:?}"),
    }
}

#[test]
fn the_classes_are_the_calls_the_io_has() {
    let mut seen = std::collections::BTreeSet::new();
    for (op, c) in journal::CLASSES {
        assert_eq!(class_of(op), c);
        assert!(seen.insert(op), "{op} twice");
    }
    // the guarded call is the job's one write, the once calls the ones that
    // tell the world something
    let of = |c: Class| {
        journal::CLASSES
            .iter()
            .filter(|(_, k)| *k == c)
            .map(|(o, _)| *o)
            .collect::<Vec<_>>()
    };
    assert_eq!(of(Class::Guarded), ["write_job"]);
    assert_eq!(
        of(Class::Once),
        [
            "log",
            "auto_streak",
            "permit_log",
            "show_fresh",
            "reload_request",
            "job_log",
            "send_alerts"
        ]
    );
}

#[test]
fn a_journal_reads_back_as_it_was_written() {
    let r = dead("round", QUEUED, "save_state", false);
    let text = r.files.read(&left(&r)).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["v"], journal::V);
    let j = Journal::from_json(&v).expect("a journal reads");
    assert_eq!(j.to_json(), v);
    let guarded: Vec<&Rec> = j
        .calls
        .iter()
        .filter(|c| c.class == Class::Guarded)
        .collect();
    assert_eq!(guarded.len(), 1);
    assert_eq!(guarded[0].state, Some(State::Done));
    assert!(
        j.calls
            .iter()
            .filter(|c| c.class == Class::Read)
            .all(|c| c.state.is_none() && c.answer.is_some())
    );
}

#[test]
fn a_journal_of_a_version_it_does_not_know_is_left_where_it_is() {
    let r = dead("version-v", DONE, "write_job", false);
    edit(&r, |v| v["v"] = json!(2));
    let path = left(&r);
    let (done, _) = r.restart();
    let why = dropped_why(done);
    assert!(why.starts_with("left on disk"), "{why}");
    assert!(r.files.0.borrow().contains_key(&path), "the file stays");
    assert_eq!(r.files.0.borrow().len(), 1);
    assert!(matches!(
        Journal::from_json(&json!({"v": "x"})),
        Err(Unread::Version(_))
    ));
    assert!(matches!(
        Journal::from_json(&json!({})),
        Err(Unread::Version(_))
    ));
}

#[test]
fn a_journal_that_does_not_read_is_renamed_bad() {
    for (n, text) in [
        ("garbage", "{not json".to_string()),
        ("shape", json!({"v": 1, "calls": 3}).to_string()),
    ] {
        let r = dead(&format!("bad-{n}"), DONE, "write_job", false);
        let path = left(&r);
        r.files.save(&path, &text).unwrap();
        let (done, _) = r.restart();
        let why = dropped_why(done);
        assert!(why.ends_with("renamed .bad"), "{n}: {why}");
        let m = r.files.0.borrow();
        let keys: Vec<_> = m.keys().map(|k| k.to_string_lossy().into_owned()).collect();
        assert_eq!(keys.len(), 1, "{keys:?}");
        assert!(keys[0].ends_with(".post.json.bad"), "{keys:?}");
    }
}

#[test]
fn a_journal_of_another_chatqd_is_dropped_but_not_with_its_write_undone() {
    // before the job write: the job is the run's still, and it is dropped
    // for repair to find
    let r = dead("other-before", DONE, "write_job", false);
    edit(&r, |v| v["chatqVersion"] = json!("0.0.1"));
    let (done, _) = r.restart();
    let why = dropped_why(done);
    assert!(why.contains("written by chatqd 0.0.1, this is"), "{why}");
    assert!(!why.contains("the rest is dropped"), "{why}");
    assert!(r.files.0.borrow().is_empty());
    assert_eq!(
        r.host.store.borrow()["state"],
        "running",
        "nothing of the post-run is made"
    );

    // after it: the write is in, and the rest is what is dropped
    let r = dead("other-after", DONE, "write_job", true);
    edit(&r, |v| v["chatqVersion"] = json!("0.0.1"));
    let (done, _) = r.restart();
    let why = dropped_why(done);
    assert!(why.ends_with("the rest is dropped"), "{why}");
    assert!(r.files.0.borrow().is_empty());
    assert_eq!(r.host.store.borrow()["state"], "done");
}

#[test]
fn a_journal_for_a_job_that_moved_on_is_stale() {
    for (n, f) in [
        (
            "state",
            Box::new(|j: &mut Value| j["state"] = json!("queued")) as Box<dyn Fn(&mut Value)>,
        ),
        (
            "started",
            Box::new(|j: &mut Value| j["startedAt"] = json!("2026-10-15T09:00:00.0000000Z")),
        ),
        ("pid", Box::new(|j: &mut Value| j["runnerPid"] = json!(1))),
    ] {
        let r = dead(&format!("stale-{n}"), DONE, "write_job", false);
        f(&mut r.host.store.borrow_mut());
        let (done, _) = r.restart();
        let why = dropped_why(done);
        assert!(why.starts_with("stale"), "{n}: {why}");
        assert!(r.files.0.borrow().is_empty(), "{n}");
        assert_eq!(
            r.effects
                .borrow()
                .iter()
                .filter(|e| e.0 == "write_job")
                .count(),
            0,
            "{n}"
        );
    }
}

#[test]
fn a_write_that_landed_is_done_and_one_that_did_not_is_made() {
    for (n, after) in [("landed", true), ("not-landed", false)] {
        let r = dead(&format!("landed-{n}"), DONE, "write_job", after);
        let writes = |r: &Rig| {
            r.effects
                .borrow()
                .iter()
                .filter(|e| e.0 == "write_job")
                .count()
        };
        assert_eq!(writes(&r), usize::from(after), "{n}: the dead walk");
        let rec: Rec = {
            let j = Journal::from_json(
                &serde_json::from_str(&r.files.read(&left(&r)).unwrap()).unwrap(),
            )
            .unwrap();
            j.calls
                .iter()
                .find(|c| c.class == Class::Guarded)
                .unwrap()
                .clone()
        };
        assert_eq!(
            rec.state,
            Some(State::Doing),
            "{n}: the mark the death left"
        );
        let job = r.host.store.borrow().clone();
        let started = job["startedAt"].as_str().unwrap().to_string();
        assert_eq!(journal::landed(&job, &started, &rec), after, "{n}");
        let (done, _) = r.restart();
        assert!(matches!(only(done).out.ended, Ended::Done(_)), "{n}");
        assert_eq!(writes(&r), 1, "{n}: once, whichever way the death went");
        assert_eq!(r.host.store.borrow()["state"], "done", "{n}");
    }
}

#[test]
fn a_write_of_a_queued_end_lands_by_its_state() {
    let r = dead("landed-queued", QUEUED, "write_job", true);
    assert_eq!(r.host.store.borrow()["state"], "queued");
    let (done, _) = r.restart();
    assert!(matches!(only(done).out.ended, Ended::Done(_)));
    assert_eq!(
        r.effects
            .borrow()
            .iter()
            .filter(|e| e.0 == "write_job")
            .count(),
        1
    );
}

/// The move the journal serves (`complete_job`, `set_job_state`) is not made
/// again, but the Io is told of it before the write that follows: the write's
/// jobs.log line and why a repeating job ended are the Io's memory of it, and
/// died with the chatqd that made it.
#[test]
fn a_move_served_from_the_journal_is_told_to_the_io_before_its_write() {
    for (n, case) in [("done", DONE), ("queued", QUEUED)] {
        let r = dead(&format!("moved-{n}"), case, "write_job", false);
        let before = r.ops.borrow().len();
        let (done, _) = r.restart();
        assert!(matches!(only(done).out.ended, Ended::Done(_)), "{n}");
        let ops: Vec<_> = r.ops.borrow()[before..].to_vec();
        let moved = ops
            .iter()
            .position(|o| *o == "complete_job" || *o == "set_job_state")
            .unwrap_or_else(|| panic!("{n}: the Io was not told of the move: {ops:?}"));
        let write = ops.iter().position(|o| *o == "write_job").unwrap();
        assert!(moved < write, "{n}: {ops:?}");
    }
}

#[test]
fn a_call_that_does_not_match_the_journal_stops_the_walk() {
    let r = dead("op-mismatch", DONE, "write_job", false);
    edit(&r, |v| {
        let calls = v["calls"].as_array_mut().unwrap();
        calls[0]["op"] = json!("board");
        calls[0]["class"] = json!("idem");
    });
    let (done, _) = r.restart();
    let why = dropped_why(done);
    assert!(why.contains("the post-run asks for"), "{why}");
    assert!(r.files.0.borrow().is_empty());
    assert_eq!(
        r.effects
            .borrow()
            .iter()
            .filter(|e| e.0 == "write_job")
            .count(),
        0
    );
}

#[test]
fn a_journal_walked_three_times_is_dropped() {
    let r = dead("attempts", DONE, "write_job", false);
    edit(&r, |v| v["attempts"] = json!(journal::MAX_ATTEMPTS));
    let (done, _) = r.restart();
    let why = dropped_why(done);
    assert!(why.ends_with("walks and still not done"), "{why}");
    assert!(r.files.0.borrow().is_empty());

    // a resume counts itself: the file a second death leaves says 2
    let r = dead("attempts-count", DONE, "write_job", false);
    let before =
        serde_json::from_str::<Value>(&r.files.read(&left(&r)).unwrap()).unwrap()["attempts"]
            .clone();
    assert_eq!(before, 1);
    let (done, _) = r.restart();
    assert!(matches!(only(done).out.ended, Ended::Done(_)));
}

#[test]
fn a_post_run_that_throws_is_caught_and_leaves_no_journal() {
    let case = &cases()[THROWS];
    let mut r = rig(&rules("throws"), Flavour::Core, case, None);
    let out = r.walk().unwrap();
    let Ended::Caught(p) = &out.ended else {
        panic!("not caught: {:?}", out.ended)
    };
    assert!(p.caught.is_some());
    assert!(r.files.0.borrow().is_empty());
    let (done, _) = r.restart();
    assert!(done.is_empty(), "nothing for a restart to find");
}

#[test]
fn the_w_key_sets_apply_the_same_whichever_time() {
    let mut base = seeded(None);
    let b = base.to_w();
    let mut now = base.clone();
    now.last_allowed.set(
        "20261015-120000-ab12",
        json!("2026-10-15T03:00:00.0000000Z"),
    );
    let diff = journal::w_diff(&b, &now.to_w());
    assert!(
        diff["maps"]["lastAllowed"]["set"]
            .as_array()
            .is_some_and(|a| a.len() == 1),
        "{diff}"
    );
    journal::w_apply(&mut base, &diff).unwrap();
    assert_eq!(base.to_w(), now.to_w());
    let once = base.to_w();
    journal::w_apply(&mut base, &diff).unwrap();
    assert_eq!(base.to_w(), once, "applied again it is the same");
    // a key another edit made meanwhile is not the key set's to drop
    let mut other = base.clone();
    other
        .last_allowed
        .set("other", json!("2026-10-15T04:00:00.0000000Z"));
    journal::w_apply(&mut other, &diff).unwrap();
    assert!(other.last_allowed.get("other").is_some());
    // an empty diff changes nothing
    let same = journal::w_diff(&b, &b);
    let mut w = base.clone();
    journal::w_apply(&mut w, &same).unwrap();
    assert_eq!(w.to_w(), base.to_w());
}

#[test]
fn the_journal_is_a_file_on_the_disk_and_gone_at_the_end() {
    let case = &cases()[DONE];
    let dir = rules("disk");
    let r = rig(&dir, Flavour::Core, case, None);
    let Rig {
        plan,
        ran,
        mut live,
        paths,
        tap,
        ..
    } = r;
    let mut tap = tap.unwrap();
    let env = Env {
        paths: &paths,
        version: VERSION,
        pid: PID,
        files: &Disk,
        die_at: None,
    };
    let path = journal::file(&paths, &plan.id);
    let out = journal::post(&env, &mut tap, &mut live, plan, ran, Map::new());
    assert!(matches!(out.ended, Ended::Done(_)), "{:?}", out.ended);
    assert!(!path.exists(), "the journal is deleted");
    assert!(path.parent().unwrap().exists());
    // and a restart over the folder finds none
    struct None_;
    impl Restart for None_ {
        fn job(&mut self, _: &str) -> Option<Value> {
            unreachable!("no journal")
        }
        fn post_io<'a>(&'a mut self, _: &Journal) -> Box<dyn PostIo + 'a> {
            unreachable!("no journal")
        }
    }
    assert!(journal::restart(&env, &mut live, &mut None_).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
