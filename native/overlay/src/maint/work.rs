// The window's worker (docs/maintenance-spec.md 3.4): one thread that calls the
// operations of 4.3 for the pages and hands each line they say to the event
// loop. A job is one operation, planned or run; jobs go through in the order
// they were given, so a tick written to the choices is there before the plan
// that reads them. A window that closes writes the ticks still waiting
// ([Worker::finish]). Nothing here knows Slint: `deliver` is whatever takes an
// [Event] to the UI thread (the window's is `slint::invoke_from_event_loop`;
// a test's collects them).
//
// A job that panics ends with one refusal in the words of spec 3.3 and a line
// in `data/logs/setup.log`; the worker goes on. Each job is one line of that
// log, with its outcome and its time and never a file's content (4.5).

use std::collections::VecDeque;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::backup::{self, pass, restore};
use super::env::{Env, Procs};
use super::hook::saver::{self, Plugin};
use super::out::{self, Collect, Sink};
use super::run::{Cmd, Runner};
use super::setup::apply::{self, Gear};
use super::setup::backups;
use super::setup::elevate::Elevator;
use super::setup::export::{self, Mode, Stamp};
use super::setup::privacy::{Machine, Writer};
use super::setup::{check, choose, import, privacy, switches, view};

/// What the page asked of the machine, one operation each.
#[derive(Clone, Debug)]
pub enum Job {
    /// the packages `winget export` lists on this PC
    Tools,
    ExportPlan(export::Options),
    /// plan again with the zip the user named, and write it when that plan is
    /// the shown one's size (files, bytes); else answer the new plan and
    /// `changed`
    ExportRun {
        opts: export::Options,
        shown: (u64, u64),
    },
    Choose(ChooseOp),
    ImportPlan(import::Options),
    ImportRun {
        opts: import::Options,
        plan_id: String,
    },
    /// the folders of `data/backups/import-*`
    Earlier,
    UndoPlan(String),
    UndoRun {
        id: String,
        plan_id: String,
    },
    /// the History page's list: `backup::browse`
    HistoryList,
    /// the folder or a tick of the History page, written at once
    HistorySet(backup::Change),
    /// one pass of the mirror now
    BackupRun,
    RestorePlan(restore::Options),
    RestoreRun {
        opts: restore::Options,
        plan_id: String,
    },
    /// the Check page's list: `setup check`
    CheckRun,
    /// what Apply would do for these rows (nothing is written)
    ApplyPlan(Vec<String>),
    /// Apply for these rows, when the plan is the shown one's
    ApplyRun {
        ids: Vec<String>,
        plan_id: String,
    },
    /// the Setup page's section: `setup view` (nothing is written)
    SetupView(view::Opts),
    /// the project folders the chats name, for the Setup page's picker
    SetupProjects,
    /// a plugin's `claude plugin details <name>`
    SetupDetails(String),
    /// a file of the Files section: `code <file>`, else the window opens it
    OpenFile(PathBuf),
    /// the token saver's mode (off, warn, deny): the choice written, then the
    /// plugin put as it says (`hook saver <mode>`)
    Saver(String),
    /// what a switch of the Setup page would do (nothing is written)
    SwitchPlan(Pick),
    /// the switch, when its plan is the shown one's (`setup switch`)
    SwitchRun {
        pick: Pick,
        plan_id: String,
    },
}

/// What the Setup page switches: a `kind` (plugin, mcp or hook), its `name` as
/// the view gave it and the state wanted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub kind: String,
    pub name: String,
    pub on: bool,
}

/// What a tick or a field of the Export part writes to `choices.json`.
#[derive(Clone, Debug)]
pub enum ChooseOp {
    Item(String, bool),
    FromThisPc,
    /// the tools as the JSON list `setup choose --tools` takes
    Tools(String),
    Notes(String),
}

/// Which job a line belongs to: the page reads its meaning from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Tools,
    ExportPlan,
    ExportRun,
    Choose,
    ImportPlan,
    ImportRun,
    Earlier,
    UndoPlan,
    UndoRun,
    HistoryList,
    HistorySet,
    BackupRun,
    RestorePlan,
    RestoreRun,
    CheckRun,
    ApplyPlan,
    ApplyRun,
    SetupView,
    SetupProjects,
    SetupDetails,
    SetupOpen,
    Saver,
    SwitchPlan,
    SwitchRun,
}

impl Job {
    pub fn tag(&self) -> Tag {
        match self {
            Job::Tools => Tag::Tools,
            Job::ExportPlan(_) => Tag::ExportPlan,
            Job::ExportRun { .. } => Tag::ExportRun,
            Job::Choose(_) => Tag::Choose,
            Job::ImportPlan(_) => Tag::ImportPlan,
            Job::ImportRun { .. } => Tag::ImportRun,
            Job::Earlier => Tag::Earlier,
            Job::UndoPlan(_) => Tag::UndoPlan,
            Job::UndoRun { .. } => Tag::UndoRun,
            Job::HistoryList => Tag::HistoryList,
            Job::HistorySet(_) => Tag::HistorySet,
            Job::BackupRun => Tag::BackupRun,
            Job::RestorePlan(_) => Tag::RestorePlan,
            Job::RestoreRun { .. } => Tag::RestoreRun,
            Job::CheckRun => Tag::CheckRun,
            Job::ApplyPlan(_) => Tag::ApplyPlan,
            Job::ApplyRun { .. } => Tag::ApplyRun,
            Job::SetupView(_) => Tag::SetupView,
            Job::SetupProjects => Tag::SetupProjects,
            Job::SetupDetails(_) => Tag::SetupDetails,
            Job::OpenFile(_) => Tag::SetupOpen,
            Job::Saver(_) => Tag::Saver,
            Job::SwitchPlan(_) => Tag::SwitchPlan,
            Job::SwitchRun { .. } => Tag::SwitchRun,
        }
    }

    /// A job that writes outside `data/setup/`: while one runs the pages grey
    /// every button of this kind (3.4.2).
    pub fn writes(&self) -> bool {
        matches!(
            self,
            Job::ExportRun { .. }
                | Job::ImportRun { .. }
                | Job::UndoRun { .. }
                | Job::BackupRun
                | Job::RestoreRun { .. }
                | Job::ApplyRun { .. }
                | Job::Saver(_)
                | Job::SwitchRun { .. }
        )
    }

    /// A job that keeps what the user ticked or typed: one small file of
    /// `data/setup/`, and nothing else is read or run but this PC's own
    /// values.
    fn keeps(&self) -> bool {
        matches!(self, Job::Choose(_) | Job::HistorySet(_))
    }

    fn word(&self) -> &'static str {
        match self {
            Job::Tools => "tools",
            Job::ExportPlan(_) => "export plan",
            Job::ExportRun { .. } => "export",
            Job::Choose(_) => "choose",
            Job::ImportPlan(_) => "import plan",
            Job::ImportRun { .. } => "import",
            Job::Earlier => "earlier",
            Job::UndoPlan(_) => "undo plan",
            Job::UndoRun { .. } => "undo",
            Job::HistoryList => "history list",
            Job::HistorySet(_) => "history set",
            Job::BackupRun => "backup",
            Job::RestorePlan(_) => "restore plan",
            Job::RestoreRun { .. } => "restore",
            Job::CheckRun => "check",
            Job::ApplyPlan(_) => "apply plan",
            Job::ApplyRun { .. } => "apply",
            Job::SetupView(_) => "setup view",
            Job::SetupProjects => "setup projects",
            Job::SetupDetails(_) => "plugin details",
            Job::OpenFile(_) => "open file",
            Job::Saver(_) => "saver",
            Job::SwitchPlan(_) => "switch plan",
            Job::SwitchRun { .. } => "switch",
        }
    }
}

/// One line a job said: progress, or the outcome last.
#[derive(Clone, Debug)]
pub struct Event {
    pub tag: Tag,
    pub line: Value,
}

/// Takes an event to the thread that shows it.
pub type Deliver = Arc<dyn Fn(Event) + Send + Sync>;

/// What reaches the machine's registry, services and UAC: the window's are
/// the real ones, a test's a table and a log that raise no prompt.
pub struct Machinery {
    pub machine: Box<dyn Machine>,
    pub writer: Box<dyn Writer>,
    pub elevator: Box<dyn Elevator>,
    /// the running exe, started again elevated for the machine items
    pub exe: PathBuf,
    /// the token saver's plugin step (spec 8.4)
    pub plugin: Box<dyn Plugin>,
}

impl Machinery {
    fn gear(&self) -> Gear<'_> {
        Gear {
            machine: &*self.machine,
            writer: &*self.writer,
            elevator: &*self.elevator,
            exe: &self.exe,
            plugin: &*self.plugin,
        }
    }
}

/// The runner, the process table and the machine's seams, made on the
/// worker's own thread (a runner need not be `Send`).
pub type Tools = Box<dyn FnOnce() -> (Box<dyn Runner>, Box<dyn Procs>, Machinery) + Send>;

pub struct Worker {
    env: Env,
    queue: Arc<Queue>,
}

/// The jobs not begun yet.
#[derive(Default)]
struct Queue {
    waiting: Mutex<Waiting>,
    more: Condvar,
    /// held while a job that keeps a choice runs, taken before `waiting` is
    /// let go, so such jobs go through in the order they were given
    keeping: Mutex<()>,
}

#[derive(Default)]
struct Waiting {
    jobs: VecDeque<Job>,
    closed: bool,
}

/// A lock whose holder panicked is taken all the same.
fn hold<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Queue {
    /// The next job, with `keeping` held for one that keeps a choice; none
    /// once the window closes.
    fn next(&self) -> Option<(Job, Option<MutexGuard<'_, ()>>)> {
        let mut w = hold(&self.waiting);
        loop {
            if w.closed {
                return None;
            }
            let Some(job) = w.jobs.pop_front() else {
                w = self.more.wait(w).unwrap_or_else(|e| e.into_inner());
                continue;
            };
            // a tick each asks for a plan of the export: one with a newer
            // behind it is not made, so ten ticks are not ten long reads
            let plan = |j: &Job| matches!(j, Job::ExportPlan(_));
            if plan(&job) && w.jobs.iter().any(plan) {
                continue;
            }
            let turn = job.keeps().then(|| hold(&self.keeping));
            return Some((job, turn));
        }
    }
}

impl Worker {
    pub fn start(env: Env, tools: Tools, deliver: Deliver) -> Worker {
        let queue = Arc::new(Queue::default());
        let (its, its_env) = (queue.clone(), env.clone());
        let spawned = std::thread::Builder::new()
            .name("maint-worker".into())
            .spawn(move || {
                let (runner, procs, machinery) = tools();
                while let Some((job, _turn)) = its.next() {
                    work(&its_env, &*runner, &*procs, &machinery, job, &deliver);
                }
            });
        if let Err(e) = spawned {
            log(
                &env,
                "worker",
                &format!("did not start: {e}"),
                Duration::ZERO,
            );
        }
        Worker { env, queue }
    }

    pub fn send(&self, job: Job) {
        hold(&self.queue.waiting).jobs.push_back(job);
        self.queue.more.notify_one();
    }

    /// The window has closed and its process is about to end: the ticks and
    /// words still waiting are written, here, and nothing more is begun. They
    /// wait long behind a plan of the export: `npm ls -g` alone took 14 s the
    /// first time after a while on one PC, and 2 s the next. A read that is
    /// running is left to end with the process.
    pub fn finish(&self) {
        let left = {
            let mut w = hold(&self.queue.waiting);
            w.closed = true;
            std::mem::take(&mut w.jobs)
        };
        self.queue.more.notify_one();
        let _turn = hold(&self.queue.keeping);
        for job in left {
            let (word, began) = (job.word(), Instant::now());
            let line = match job {
                Job::Choose(op) => choose(&self.env, op),
                Job::HistorySet(change) => backup::set(&self.env, &change),
                _ => continue,
            };
            let outcome = line["outcome"].as_str().unwrap_or("no answer");
            log(&self.env, word, outcome, began.elapsed());
        }
    }
}

/// Hands each line to `deliver` under the job's tag and remembers the outcome.
struct Forward<'a> {
    tag: Tag,
    deliver: &'a Deliver,
    outcome: Option<String>,
}

impl Forward<'_> {
    fn to(&self, tag: Tag, line: Value) {
        (self.deliver)(Event { tag, line });
    }
}

impl Sink for Forward<'_> {
    fn emit(&mut self, line: Value) {
        if let Some(o) = line.get("outcome").and_then(Value::as_str) {
            self.outcome = Some(o.to_string());
        }
        self.to(self.tag, line);
    }
}

fn work(
    env: &Env,
    runner: &dyn Runner,
    procs: &dyn Procs,
    mach: &Machinery,
    job: Job,
    deliver: &Deliver,
) {
    let (tag, word) = (job.tag(), job.word());
    let began = Instant::now();
    let mut sink = Forward {
        tag,
        deliver,
        outcome: None,
    };
    let ran = catch_unwind(AssertUnwindSafe(|| {
        run_job(env, runner, procs, mach, job, &mut sink)
    }));
    if ran.is_err() {
        sink.outcome = Some("panicked".into());
        sink.emit(out::refused(
            r"The Maintenance task ended with no answer; see data\logs\setup.log.",
        ));
    }
    if tag != Tag::Earlier {
        let outcome = sink.outcome.unwrap_or_else(|| "no answer".into());
        log(env, word, &outcome, began.elapsed());
    }
}

fn run_job(
    env: &Env,
    runner: &dyn Runner,
    procs: &dyn Procs,
    mach: &Machinery,
    job: Job,
    sink: &mut Forward,
) {
    let stamp = Stamp::now();
    match job {
        Job::Tools => tools(env, runner, sink),
        Job::ExportPlan(opts) => export::export(env, runner, &stamp, &opts, Mode::Plan, sink),
        Job::ExportRun { opts, shown } => {
            let mut c = Collect::default();
            export::export(env, runner, &stamp, &opts, Mode::Plan, &mut c);
            match c.outcome() {
                Some(p) if p["outcome"] == "plan" => {
                    if found_size(p) == shown {
                        let id = p["planId"].as_str().unwrap_or_default().to_string();
                        export::export(env, runner, &stamp, &opts, Mode::Run(&id), sink);
                    } else {
                        // the new plan first, so the page shows what changed
                        sink.to(Tag::ExportPlan, p.clone());
                        sink.emit(out::changed());
                    }
                }
                Some(o) => sink.emit(o.clone()),
                None => sink.emit(out::refused("The export gave no answer.")),
            }
        }
        Job::Choose(op) => sink.emit(choose(env, op)),
        Job::ImportPlan(opts) => import::import(
            env,
            runner,
            procs,
            &stamp,
            &opts,
            &import::real_refresh,
            &mach.gear(),
            Mode::Plan,
            sink,
        ),
        Job::ImportRun { opts, plan_id } => import::import(
            env,
            runner,
            procs,
            &stamp,
            &opts,
            &import::real_refresh,
            &mach.gear(),
            Mode::Run(&plan_id),
            sink,
        ),
        Job::Earlier => sink.emit(json!({"outcome": "earlier", "list": earlier(env)})),
        Job::UndoPlan(id) => backups::undo(env, procs, &stamp, Some(&id), Mode::Plan, sink),
        Job::UndoRun { id, plan_id } => {
            backups::undo(env, procs, &stamp, Some(&id), Mode::Run(&plan_id), sink)
        }
        Job::HistoryList => sink.emit(backup::browse(env)),
        Job::HistorySet(change) => sink.emit(backup::set(env, &change)),
        Job::BackupRun => {
            // the pass answers with its outcome as well as saying it
            let o = pass::run(env, sink);
            sink.emit(o);
        }
        Job::RestorePlan(opts) => restore::restore(env, runner, &stamp, &opts, Mode::Plan, sink),
        Job::RestoreRun { opts, plan_id } => {
            restore::restore(env, runner, &stamp, &opts, Mode::Run(&plan_id), sink)
        }
        Job::CheckRun => check::run(env, &*mach.machine, runner, chrono::Utc::now(), sink),
        Job::ApplyPlan(ids) => {
            let hands = mach.gear().hands(runner, chrono::Utc::now());
            apply::apply(env, &hands, &stamp, &ids, Mode::Plan, sink)
        }
        Job::ApplyRun { ids, plan_id } => {
            let hands = mach.gear().hands(runner, chrono::Utc::now());
            apply::apply(env, &hands, &stamp, &ids, Mode::Run(&plan_id), sink)
        }
        Job::SetupView(opts) => view::run(env, runner, &opts, sink),
        Job::SetupProjects => view::projects(env, sink),
        Job::SetupDetails(name) => sink.emit(view::details(runner, &name)),
        Job::OpenFile(file) => open_file(runner, &file, sink),
        Job::Saver(mode) => {
            let o = saver::set(env, &mode, &*mach.plugin, sink);
            sink.emit(o);
        }
        Job::SwitchPlan(p) => {
            let want = switches::Want {
                kind: &p.kind,
                name: &p.name,
                on: p.on,
            };
            switches::switch(env, runner, &stamp, &want, Mode::Plan, sink)
        }
        Job::SwitchRun { pick, plan_id } => {
            let want = switches::Want {
                kind: &pick.kind,
                name: &pick.name,
                on: pick.on,
            };
            switches::switch(env, runner, &stamp, &want, Mode::Run(&plan_id), sink)
        }
    }
}

/// A tick or a field of the Export part, written to `choices.json`.
fn choose(env: &Env, op: ChooseOp) -> Value {
    let path = env.setup_dir().join("choices.json");
    match op {
        ChooseOp::Item(id, on) => choose::item(&path, &id, on),
        ChooseOp::FromThisPc => choose::from_this_pc(
            &path,
            &privacy::System {
                home: env.home.clone(),
            },
        ),
        ChooseOp::Tools(text) => choose::tools(&path, &text),
        ChooseOp::Notes(text) => choose::notes(&path, &text),
    }
}

/// A file of the Files section opens in VS Code (`code <file>`) when `code`
/// is found and takes it; else the outcome `shell` asks the window to give
/// it to the shell's own open, which the worker has no window to do.
fn open_file(runner: &dyn Runner, file: &Path, sink: &mut dyn Sink) {
    if !file.is_file() {
        sink.emit(out::refused("that file is not there any more"));
        return;
    }
    let path = file.to_string_lossy().into_owned();
    if runner.find("code").is_some() {
        let cmd = Cmd::new("code", &[&path]).timeout(Duration::from_secs(30));
        if runner.run(&cmd).is_ok_and(|r| r.ok()) {
            sink.emit(json!({"outcome": "opened", "how": "code", "file": path}));
            return;
        }
    }
    sink.emit(json!({"outcome": "shell", "file": path}));
}

/// How many files and bytes an export's plan found, without the two made of the
/// page's own choices: a note or an install option typed since the plan was
/// shown goes with the export, and is no change to look at again.
pub fn found_size(plan: &Value) -> (u64, u64) {
    let n = |g: &Value, key: &str| g[key].as_u64().unwrap_or(0);
    plan["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|g| g["id"] != "winget.json" && g["id"] != "chat-manager/choices.json")
        .fold((0, 0), |sum, g| {
            (sum.0 + n(g, "files"), sum.1 + n(g, "bytes"))
        })
}

/// The packages `winget export` lists: `{"outcome":"tools","list":[{"id",
/// "source"}]}`. The list is written to a file of `data/setup/` and deleted
/// again; with no winget, or none answered, a refusal the page shows as a note.
fn tools(env: &Env, runner: &dyn Runner, sink: &mut dyn Sink) {
    if runner.find("winget").is_none() {
        sink.emit(out::refused(
            "winget was not found on this PC, so there is no list to tick from.",
        ));
        return;
    }
    let file = env.setup_dir().join("winget-now.json");
    let _ = fs::create_dir_all(env.setup_dir());
    let _ = fs::remove_file(&file);
    let path = file.to_string_lossy().into_owned();
    let cmd = Cmd::new(
        "winget",
        &[
            "export",
            "-o",
            &path,
            "--accept-source-agreements",
            "--disable-interactivity",
        ],
    )
    .timeout(Duration::from_secs(120));
    // winget exits non-zero when a package is not in a source but still writes the file
    let ran = runner.run(&cmd);
    let doc = fs::read(&file).ok().and_then(|b| {
        serde_json::from_slice::<Value>(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).ok()
    });
    let _ = fs::remove_file(&file);
    match (doc, ran) {
        (Some(doc), _) => {
            let list: Vec<Value> = winget_list(&doc)
                .into_iter()
                .map(|(id, source)| json!({"id": id, "source": source}))
                .collect();
            sink.emit(json!({"outcome": "tools", "list": list}));
        }
        (None, Ok(r)) => sink.emit(out::refused(&format!(
            "winget export wrote no list (exit {}).",
            r.code.map_or("none".to_string(), |c| c.to_string())
        ))),
        (None, Err(e)) => sink.emit(out::refused(&format!("winget could not be started: {e}"))),
    }
}

/// `(id, source)` of every package of a `winget export` file, in its order.
pub fn winget_list(doc: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for s in doc["Sources"].as_array().into_iter().flatten() {
        let source = s["SourceDetails"]["Name"].as_str().unwrap_or("winget");
        for p in s["Packages"].as_array().into_iter().flatten() {
            if let Some(id) = p["PackageIdentifier"].as_str() {
                out.push((id.to_string(), source.to_string()));
            }
        }
    }
    out
}

/// The imports in `data/backups/`, newest first: `{name, made, source,
/// undone}`. A folder with no readable `backup.json` is not listed.
pub fn earlier(env: &Env) -> Vec<Value> {
    let mut names: Vec<String> = fs::read_dir(env.backups_dir())
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| is_import_folder(n))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.reverse();
    names
        .into_iter()
        .filter_map(|name| {
            let bytes = fs::read(env.backups_dir().join(&name).join("backup.json")).ok()?;
            let doc: Value =
                serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes))
                    .ok()?;
            Some(json!({
                "name": name,
                "made": doc["made"],
                "source": doc["source"],
                "undone": !doc["undone"].is_null(),
            }))
        })
        .collect()
}

/// `import-yyyymmdd-HHMMSS`, which is all a folder of ours is named.
fn is_import_folder(name: &str) -> bool {
    name.strip_prefix("import-").is_some_and(|d| {
        d.len() == 15
            && d.chars()
                .enumerate()
                .all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() })
    })
}

/// One line of `data/logs/setup.log`: when, what, how it ended, in-process,
/// and the time it took. Never a file's content or a transcript line.
pub(crate) fn log(env: &Env, what: &str, outcome: &str, took: Duration) {
    let line = format!(
        "{}\t{what}\t{outcome}\tin-process\t{:.1}s\n",
        chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ"),
        took.as_secs_f64()
    );
    let path = env.data().join("logs").join("setup.log");
    append(&path, &line);
}

pub(crate) fn append(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = chatq_core::fsx::append(path, text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::env::Table;
    use crate::maint::run::{Fake, Ran};
    use crate::maint::scratch;
    use std::sync::mpsc;

    /// A PC of tests: a table and a log for the registry and the services, a
    /// process that already is the administrator, and no real UAC.
    fn machinery() -> Machinery {
        use crate::maint::setup::elevate::fake::Fake as FakeElevator;
        use crate::maint::setup::privacy::fake::{Rig, Table};
        let rig = std::rc::Rc::new(Rig::new(Table::default()));
        Machinery {
            machine: Box::new(rig.clone()),
            writer: Box::new(rig),
            elevator: Box::new(FakeElevator::new(true, |_| {
                panic!("no child when elevated")
            })),
            exe: PathBuf::from(r"C:\fake\chatq-overlay.exe"),
            plugin: Box::new(saver::Fake::ok("installed")),
        }
    }

    /// The events a worker delivers, in order, and a way to wait for the
    /// outcome of the next job.
    fn collecting() -> (Deliver, mpsc::Receiver<Event>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let d: Deliver = Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        });
        (d, rx)
    }

    /// Lines up to and with the first outcome.
    fn answer(rx: &mpsc::Receiver<Event>) -> Vec<Event> {
        let mut got = Vec::new();
        loop {
            let e = rx.recv_timeout(Duration::from_secs(30)).expect("an answer");
            let done = out::is_outcome(&e.line);
            got.push(e);
            if done {
                return got;
            }
        }
    }

    /// setup.log with every answered job's line in it. A job's line is written
    /// after its answer is delivered: Earlier, which leaves no line, is
    /// answered once the lines before it are written.
    fn logged(w: &Worker, rx: &mpsc::Receiver<Event>, env: &Env) -> String {
        w.send(Job::Earlier);
        assert_eq!(answer(rx)[0].tag, Tag::Earlier, "an answer was left unread");
        fs::read_to_string(env.data().join("logs").join("setup.log")).unwrap()
    }

    #[test]
    fn the_worker_answers_each_job_in_order_under_its_tag() {
        let d = scratch("work", "order");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let (deliver, rx) = collecting();
        let w = Worker::start(
            env.clone(),
            Box::new(|| {
                (
                    Box::new(Fake::new(&[])),
                    Box::new(Table(vec![])),
                    machinery(),
                )
            }),
            deliver,
        );
        w.send(Job::Choose(ChooseOp::Notes("by hand".into())));
        w.send(Job::Earlier);
        w.send(Job::Tools);
        let a = answer(&rx);
        assert_eq!(
            (a[0].tag, a[0].line["outcome"].as_str()),
            (Tag::Choose, Some("changed"))
        );
        let b = answer(&rx);
        assert_eq!(b[0].tag, Tag::Earlier);
        assert_eq!(b[0].line["list"], json!([]));
        // no winget on this fake PC's path
        let c = answer(&rx);
        assert_eq!(
            (c[0].tag, c[0].line["outcome"].as_str()),
            (Tag::Tools, Some("refused"))
        );
        // the notes were written where the plan reads them
        let choices = fs::read_to_string(env.setup_dir().join("choices.json")).unwrap();
        assert!(choices.contains("by hand"), "{choices}");
        // and the jobs but Earlier left a line each
        let log = logged(&w, &rx, &env);
        assert_eq!(log.lines().count(), 2, "{log}");
        assert!(log.lines().all(|l| l.contains("in-process")));
    }

    /// What the user typed after the plan was shown goes into the zip at the
    /// first Export; a file that changed since is shown again first.
    #[test]
    fn an_export_runs_with_the_choices_typed_since_its_plan() {
        let d = scratch("work", "typed-since");
        let env = Env::under(&d.join("home"), &d.join("root"));
        fs::create_dir_all(&env.claude).unwrap();
        fs::write(env.claude.join("CLAUDE.md"), "# memory\n").unwrap();
        let (deliver, rx) = collecting();
        let w = Worker::start(
            env.clone(),
            Box::new(|| {
                (
                    Box::new(Fake::new(&[])),
                    Box::new(Table(vec![])),
                    machinery(),
                )
            }),
            deliver,
        );
        let opts = export::Options {
            out: d.join("x.zip"),
            history: false,
            include: Vec::new(),
            exe: None,
        };
        w.send(Job::ExportPlan(opts.clone()));
        let plan = answer(&rx).pop().unwrap().line;
        let shown = found_size(&plan);
        assert!(shown.0 > 0, "{plan}");
        let tools = r#"[{"id":"Git.Git","source":"winget","args":["--location","C:\\x"]}]"#;
        w.send(Job::Choose(ChooseOp::Tools(tools.into())));
        w.send(Job::Choose(ChooseOp::Notes("by hand".into())));
        answer(&rx);
        answer(&rx);
        let run = Job::ExportRun { opts, shown };
        w.send(run.clone());
        let done = answer(&rx).pop().unwrap();
        assert_eq!(
            (done.tag, done.line["outcome"].as_str()),
            (Tag::ExportRun, Some("exported")),
            "{}",
            done.line
        );
        fs::write(env.claude.join("CLAUDE.md"), "# memory, and more\n").unwrap();
        w.send(run);
        assert_eq!(answer(&rx)[0].tag, Tag::ExportPlan);
        assert_eq!(answer(&rx)[0].line["outcome"], "changed");
    }

    /// A plan of the export with a newer one behind it is not made: the run
    /// of a tick's jobs that waited makes one plan, the last, and every other
    /// job of it is done in its turn.
    #[test]
    fn a_waiting_export_plan_gives_way_to_a_newer_one() {
        let d = scratch("work", "newer-plan");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let (deliver, rx) = collecting();
        let (go, held) = mpsc::channel::<()>();
        let w = Worker::start(
            env.clone(),
            Box::new(move || {
                // every job below is waiting before the first is looked at
                held.recv().unwrap();
                (
                    Box::new(Fake::new(&[])),
                    Box::new(Table(vec![])),
                    machinery(),
                )
            }),
            deliver,
        );
        let plan = |name: &str| {
            Job::ExportPlan(export::Options {
                out: d.join(name),
                history: false,
                include: Vec::new(),
                exe: None,
            })
        };
        for (n, name) in ["a.zip", "b.zip", "c.zip"].into_iter().enumerate() {
            w.send(Job::Choose(ChooseOp::Notes(format!("note {n}"))));
            w.send(plan(name));
        }
        w.send(Job::Earlier);
        go.send(()).unwrap();
        let mut tags = Vec::new();
        while tags.last() != Some(&Tag::Earlier) {
            tags.push(answer(&rx)[0].tag);
        }
        let choose = Tag::Choose;
        assert_eq!(
            tags,
            [choose, choose, choose, Tag::ExportPlan, Tag::Earlier]
        );
        // one asked for later, with none behind it, is made
        w.send(plan("d.zip"));
        assert_eq!(answer(&rx)[0].tag, Tag::ExportPlan);
    }

    /// A runner whose `npm` answers only when told to: a plan that is long.
    struct SlowNpm {
        begun: mpsc::Sender<()>,
        go: mpsc::Receiver<()>,
    }

    impl Runner for SlowNpm {
        fn find(&self, program: &str) -> Option<PathBuf> {
            (program == "npm").then(|| PathBuf::from("npm"))
        }

        fn run(&self, _: &Cmd) -> std::io::Result<Ran> {
            let _ = self.begun.send(());
            let _ = self.go.recv();
            Err(std::io::ErrorKind::NotFound.into())
        }
    }

    /// Ticks made while a plan is read, and the window closed before it ends:
    /// they are written in their order, and no job after them is begun.
    #[test]
    fn a_window_that_closes_writes_the_ticks_still_waiting() {
        let d = scratch("work", "closing");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let (deliver, rx) = collecting();
        let (begun, first) = mpsc::channel();
        let (go, held) = mpsc::channel();
        let w = Worker::start(
            env.clone(),
            Box::new(move || {
                (
                    Box::new(SlowNpm { begun, go: held }),
                    Box::new(Table(vec![])),
                    machinery(),
                )
            }),
            deliver,
        );
        let plan = Job::ExportPlan(export::Options {
            out: d.join("x.zip"),
            history: false,
            include: Vec::new(),
            exe: None,
        });
        w.send(plan.clone());
        first.recv_timeout(Duration::from_secs(30)).unwrap();
        w.send(Job::Choose(ChooseOp::Notes("the first words".into())));
        w.send(Job::Choose(ChooseOp::Notes("the last words".into())));
        w.send(Job::Choose(ChooseOp::Item("location".into(), true)));
        w.send(plan);
        w.send(Job::HistorySet(backup::Change {
            daily: Some(true),
            ..backup::Change::default()
        }));
        w.finish();
        let choices = fs::read_to_string(env.setup_dir().join("choices.json")).unwrap();
        for has in ["the last words", "location"] {
            assert!(choices.contains(has), "{has}: {choices}");
        }
        let kept = chatq_core::setupchoices::read(&env.setup_dir().join("choices.json"));
        assert!(kept.history.daily, "{choices}");
        // the plan that ran ends; the one behind the ticks is not begun
        go.send(()).unwrap();
        assert_eq!(answer(&rx)[0].tag, Tag::ExportPlan);
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_err());
        assert!(first.try_recv().is_err());
    }

    #[test]
    fn the_history_jobs_answer_under_their_tags_and_leave_a_line_each() {
        let d = scratch("work", "history");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let t = env
            .claude
            .join("projects")
            .join("c---app")
            .join("1d4d530f-0000-4000-8000-000000000001.jsonl");
        fs::create_dir_all(t.parent().unwrap()).unwrap();
        fs::write(&t, "{\"a\":1}\n").unwrap();
        let (deliver, rx) = collecting();
        let w = Worker::start(
            env.clone(),
            Box::new(|| {
                (
                    Box::new(Fake::new(&[])),
                    Box::new(Table(vec![])),
                    machinery(),
                )
            }),
            deliver,
        );
        let all = restore::Options {
            all: true,
            ..restore::Options::default()
        };
        w.send(Job::HistorySet(backup::Change {
            daily: Some(true),
            ..backup::Change::default()
        }));
        w.send(Job::RestorePlan(all.clone()));
        w.send(Job::BackupRun);
        w.send(Job::HistoryList);
        w.send(Job::RestorePlan(all.clone()));
        w.send(Job::RestoreRun {
            opts: all,
            plan_id: "not-the-plan".into(),
        });
        let last = |a: &[Event]| (a.last().unwrap().tag, a.last().unwrap().line.clone());
        let (tag, o) = last(&answer(&rx));
        assert_eq!(
            (tag, o["outcome"].as_str(), o["daily"].as_bool()),
            (Tag::HistorySet, Some("changed"), Some(true))
        );
        // no pass yet: nothing to restore from
        let (tag, o) = last(&answer(&rx));
        assert_eq!(
            (tag, o["outcome"].as_str()),
            (Tag::RestorePlan, Some("refused"))
        );
        // the pass says its steps under its tag, then the outcome
        let a = answer(&rx);
        assert!(a.iter().all(|e| e.tag == Tag::BackupRun));
        assert!(a.len() >= 2, "a step line, then the outcome");
        let (tag, o) = last(&a);
        assert_eq!(
            (tag, o["outcome"].as_str(), o["copied"].as_u64()),
            (Tag::BackupRun, Some("backedUp"), Some(1))
        );
        let (tag, o) = last(&answer(&rx));
        assert_eq!(
            (tag, o["outcome"].as_str()),
            (Tag::HistoryList, Some("listed"))
        );
        assert_eq!(o["chats"][0]["state"], "in Claude");
        assert_eq!(o["last"]["copied"], 1);
        let (tag, o) = last(&answer(&rx));
        assert_eq!(
            (tag, o["outcome"].as_str()),
            (Tag::RestorePlan, Some("plan"))
        );
        // a plan that is not the one shown is `changed`, and nothing is written
        let (tag, o) = last(&answer(&rx));
        assert_eq!(
            (tag, o["outcome"].as_str()),
            (Tag::RestoreRun, Some("changed"))
        );
        let log = logged(&w, &rx, &env);
        let words: Vec<&str> = log.lines().filter_map(|l| l.split('\t').nth(1)).collect();
        assert_eq!(
            words,
            [
                "history set",
                "restore plan",
                "backup",
                "history list",
                "restore plan",
                "restore"
            ]
        );
        assert!(Job::BackupRun.writes() && !Job::HistoryList.writes());
    }

    #[test]
    fn check_and_apply_run_over_the_machinerys_table_and_leave_a_line_each() {
        let d = scratch("work", "apply");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let (deliver, rx) = collecting();
        let w = Worker::start(
            env.clone(),
            Box::new(|| {
                (
                    Box::new(Fake::new(&[])),
                    Box::new(Table(vec![])),
                    machinery(),
                )
            }),
            deliver,
        );
        let last = |a: &[Event]| (a.last().unwrap().tag, a.last().unwrap().line.clone());
        w.send(Job::Choose(ChooseOp::Item("advertising-id".into(), true)));
        w.send(Job::CheckRun);
        w.send(Job::ApplyPlan(vec!["advertising-id".into()]));
        let (tag, _) = last(&answer(&rx));
        assert_eq!(tag, Tag::Choose);
        let (tag, o) = last(&answer(&rx));
        assert_eq!(
            (tag, o["outcome"].as_str()),
            (Tag::CheckRun, Some("checked"))
        );
        assert_eq!(o["items"][0]["id"], "advertising-id");
        assert_eq!(o["items"][0]["state"], "absent");
        let (tag, plan) = last(&answer(&rx));
        assert_eq!(
            (tag, plan["outcome"].as_str()),
            (Tag::ApplyPlan, Some("plan"))
        );
        // a plan that is not the shown one writes nothing
        w.send(Job::ApplyRun {
            ids: vec!["advertising-id".into()],
            plan_id: "not-the-plan".into(),
        });
        let (tag, o) = last(&answer(&rx));
        assert_eq!(
            (tag, o["outcome"].as_str()),
            (Tag::ApplyRun, Some("changed"))
        );
        w.send(Job::ApplyRun {
            ids: vec!["advertising-id".into()],
            plan_id: plan["planId"].as_str().unwrap().into(),
        });
        let (tag, o) = last(&answer(&rx));
        assert_eq!(
            (tag, o["outcome"].as_str()),
            (Tag::ApplyRun, Some("applied"))
        );
        w.send(Job::CheckRun);
        let (_, o) = last(&answer(&rx));
        assert_eq!(o["items"][0]["state"], "as chosen");
        let log = logged(&w, &rx, &env);
        let words: Vec<&str> = log.lines().filter_map(|l| l.split('\t').nth(1)).collect();
        assert_eq!(
            words,
            ["choose", "check", "apply plan", "apply", "apply", "check"]
        );
        assert!(
            Job::ApplyRun {
                ids: vec![],
                plan_id: String::new()
            }
            .writes()
        );
        assert!(!Job::ApplyPlan(vec![]).writes() && !Job::CheckRun.writes());
    }

    #[test]
    fn the_setup_jobs_read_and_answer_under_their_tags_and_write_nothing() {
        let d = scratch("work", "setup-view");
        let env = Env::under(&d.join("home"), &d.join("root"));
        fs::create_dir_all(&env.claude).unwrap();
        fs::write(
            env.claude.join("settings.json"),
            r#"{"permissions": {"allow": ["Bash(ls)"]}}"#,
        )
        .unwrap();
        let (deliver, rx) = collecting();
        let w = Worker::start(
            env.clone(),
            Box::new(|| {
                (
                    Box::new(Fake::new(&[])),
                    Box::new(Table(vec![])),
                    machinery(),
                )
            }),
            deliver,
        );
        let last = |a: &[Event]| (a.last().unwrap().tag, a.last().unwrap().line.clone());
        w.send(Job::SetupView(view::Opts {
            section: "permissions".into(),
            project: None,
            managed: d.join("managed"),
        }));
        let (tag, o) = last(&answer(&rx));
        assert_eq!((tag, o["outcome"].as_str()), (Tag::SetupView, Some("view")));
        assert_eq!(o["rows"][0]["name"], "Bash(ls)");
        assert_eq!(o["rows"][0]["scope"], "user");
        w.send(Job::SetupProjects);
        let (tag, o) = last(&answer(&rx));
        assert_eq!(
            (
                tag,
                o["outcome"].as_str(),
                o["list"].as_array().map(Vec::len)
            ),
            (Tag::SetupProjects, Some("projects"), Some(0))
        );
        // no claude here, and no file there: each says so and nothing more
        w.send(Job::SetupDetails("a@m".into()));
        let (tag, o) = last(&answer(&rx));
        assert_eq!(
            (tag, o["outcome"].as_str()),
            (Tag::SetupDetails, Some("refused"))
        );
        w.send(Job::OpenFile(d.join("nope.md")));
        let (tag, o) = last(&answer(&rx));
        assert_eq!(
            (tag, o["outcome"].as_str()),
            (Tag::SetupOpen, Some("refused"))
        );
        let log = logged(&w, &rx, &env);
        let words: Vec<&str> = log.lines().filter_map(|l| l.split('\t').nth(1)).collect();
        assert_eq!(
            words,
            [
                "setup view",
                "setup projects",
                "plugin details",
                "open file"
            ]
        );
        assert!(
            !Job::SetupView(view::Opts {
                section: String::new(),
                project: None,
                managed: PathBuf::new()
            })
            .writes()
                && !Job::SetupProjects.writes()
                && !Job::SetupDetails(String::new()).writes()
                && !Job::OpenFile(PathBuf::new()).writes()
        );
    }

    #[test]
    fn the_saver_job_writes_the_choice_and_answers_under_its_tag() {
        let d = scratch("work", "saver");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let (deliver, rx) = collecting();
        let w = Worker::start(
            env.clone(),
            Box::new(|| {
                (
                    Box::new(Fake::new(&[])),
                    Box::new(Table(vec![])),
                    machinery(),
                )
            }),
            deliver,
        );
        w.send(Job::Saver("warn".into()));
        let a = answer(&rx);
        let last = a.last().unwrap();
        assert_eq!(
            (last.tag, last.line["outcome"].as_str()),
            (Tag::Saver, Some("saver"))
        );
        assert_eq!(
            (last.line["mode"].as_str(), last.line["plugin"].as_str()),
            (Some("warn"), Some("installed"))
        );
        // the plugin step is told as it runs, under the same tag
        assert!(a.iter().all(|e| e.tag == Tag::Saver));
        let choices = chatq_core::setupchoices::read(&env.setup_dir().join("choices.json"));
        assert_eq!(choices.token_saver, "warn");
        w.send(Job::Saver("loud".into()));
        let a = answer(&rx);
        assert_eq!(a.last().unwrap().line["outcome"], "refused");
        assert!(
            Job::Saver(String::new()).writes() && Job::Saver(String::new()).tag() == Tag::Saver
        );
        let log = logged(&w, &rx, &env);
        let words: Vec<&str> = log.lines().filter_map(|l| l.split('\t').nth(1)).collect();
        assert_eq!(words, ["saver", "saver"]);
    }

    #[test]
    fn the_switch_jobs_plan_first_then_run_that_plan_under_their_tags() {
        let d = scratch("work", "switch");
        let env = Env::under(&d.join("home"), &d.join("root"));
        fs::create_dir_all(&env.claude).unwrap();
        let hook = json!({"type": "command", "command": "echo hi"});
        fs::write(
            env.claude.join("settings.json"),
            json!({"model": "x", "hooks": {"Stop": [{"hooks": [hook]}]}}).to_string(),
        )
        .unwrap();
        let key = switches::HookId {
            event: "Stop".into(),
            matcher: String::new(),
            hook,
        }
        .key();
        let (deliver, rx) = collecting();
        let w = Worker::start(
            env.clone(),
            Box::new(|| {
                (
                    Box::new(Fake::new(&[])),
                    Box::new(Table(vec![])),
                    machinery(),
                )
            }),
            deliver,
        );
        let pick = Pick {
            kind: "hook".into(),
            name: key,
            on: false,
        };
        w.send(Job::SwitchPlan(pick.clone()));
        let a = answer(&rx);
        let last = a.last().unwrap();
        assert_eq!(
            (last.tag, last.line["outcome"].as_str()),
            (Tag::SwitchPlan, Some("plan"))
        );
        let id = last.line["planId"].as_str().unwrap().to_string();
        // a plan writes nothing
        assert!(
            fs::read_to_string(env.claude.join("settings.json"))
                .unwrap()
                .contains("echo hi")
        );
        // an id that is not the plan's: changed, nothing written
        w.send(Job::SwitchRun {
            pick: pick.clone(),
            plan_id: "0000000000000000".into(),
        });
        let a = answer(&rx);
        let last = a.last().unwrap();
        assert_eq!(
            (last.tag, last.line["outcome"].as_str()),
            (Tag::SwitchRun, Some("changed"))
        );
        assert!(
            fs::read_to_string(env.claude.join("settings.json"))
                .unwrap()
                .contains("echo hi")
        );
        w.send(Job::SwitchRun { pick, plan_id: id });
        let a = answer(&rx);
        let last = a.last().unwrap();
        assert_eq!(
            (last.tag, last.line["outcome"].as_str()),
            (Tag::SwitchRun, Some("switched"))
        );
        let text = fs::read_to_string(env.claude.join("settings.json")).unwrap();
        assert!(
            !text.contains("echo hi") && text.contains("\"model\""),
            "{text}"
        );
        let pick = || Pick {
            kind: "hook".into(),
            name: String::new(),
            on: true,
        };
        assert!(
            Job::SwitchRun {
                pick: pick(),
                plan_id: String::new()
            }
            .writes()
                && !Job::SwitchPlan(pick()).writes()
        );
        let log = logged(&w, &rx, &env);
        let words: Vec<&str> = log.lines().filter_map(|l| l.split('\t').nth(1)).collect();
        assert_eq!(words, ["switch plan", "switch", "switch"]);
    }

    #[test]
    fn a_file_opens_in_code_when_it_is_found_else_the_window_is_asked() {
        let d = scratch("work", "open-file");
        let file = d.join("CLAUDE.md");
        fs::write(&file, "x").unwrap();
        let path = file.to_string_lossy().into_owned();
        let outcome = |runner: &Fake| {
            let mut c = Collect::default();
            open_file(runner, &file, &mut c);
            c.outcome().expect("an outcome").clone()
        };
        let code = Fake::new(&["code"]);
        let o = outcome(&code);
        assert_eq!(
            (o["outcome"].as_str(), o["how"].as_str()),
            (Some("opened"), Some("code"))
        );
        assert_eq!(code.lines(), [Cmd::new("code", &[&path]).line()]);
        // no code on PATH: nothing is run, the window opens it
        let none = Fake::new(&[]);
        let o = outcome(&none);
        assert_eq!(
            (o["outcome"].as_str(), o["file"].as_str()),
            (Some("shell"), Some(path.as_str()))
        );
        assert!(none.lines().is_empty());
        // code that does not take it
        let failing = Fake::new(&["code"]).reply(
            "code",
            Ran {
                code: Some(1),
                ..Ran::default()
            },
        );
        assert_eq!(outcome(&failing)["outcome"], "shell");
    }

    #[test]
    fn a_panicking_job_ends_with_one_refusal_and_the_worker_goes_on() {
        struct Boom;
        impl Runner for Boom {
            fn find(&self, _: &str) -> Option<std::path::PathBuf> {
                panic!("the runner broke");
            }
            fn run(&self, _: &Cmd) -> std::io::Result<Ran> {
                panic!("the runner broke");
            }
        }
        let d = scratch("work", "panic");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let (deliver, rx) = collecting();
        let w = Worker::start(
            env.clone(),
            Box::new(|| (Box::new(Boom), Box::new(Table(vec![])), machinery())),
            deliver,
        );
        w.send(Job::Tools);
        w.send(Job::Earlier);
        let a = answer(&rx);
        assert_eq!(a.last().unwrap().line["outcome"], "refused");
        assert!(
            a.last().unwrap().line["error"]
                .as_str()
                .unwrap()
                .starts_with("The Maintenance task ended with no answer")
        );
        assert_eq!(answer(&rx)[0].tag, Tag::Earlier);
    }

    #[test]
    fn winget_lists_read_by_source() {
        let doc = json!({"Sources": [
            {"SourceDetails": {"Name": "winget"}, "Packages": [
                {"PackageIdentifier": "Git.Git"}, {"PackageIdentifier": "Microsoft.PowerShell"}]},
            {"SourceDetails": {"Name": "msstore"}, "Packages": [{"PackageIdentifier": "9NBLGGH4NNS1"}]},
        ]});
        assert_eq!(
            winget_list(&doc),
            [
                ("Git.Git".to_string(), "winget".to_string()),
                ("Microsoft.PowerShell".to_string(), "winget".to_string()),
                ("9NBLGGH4NNS1".to_string(), "msstore".to_string()),
            ]
        );
        assert!(winget_list(&json!({})).is_empty());
    }

    #[test]
    fn earlier_imports_are_listed_newest_first_with_their_state() {
        let d = scratch("work", "earlier");
        let env = Env::under(&d.join("home"), &d.join("root"));
        for (name, undone) in [
            ("import-20261210-090000", true),
            ("import-20261211-101500", false),
        ] {
            let dir = env.backups_dir().join(name);
            fs::create_dir_all(&dir).unwrap();
            let doc = json!({"made": "m", "source": "S", "undone": if undone { json!({"made": "x"}) } else { Value::Null }});
            fs::write(dir.join("backup.json"), doc.to_string()).unwrap();
        }
        // not an import's folder, and one with no backup.json
        fs::create_dir_all(env.backups_dir().join("apply-20261211-101500")).unwrap();
        fs::create_dir_all(env.backups_dir().join("import-20261212-000000")).unwrap();
        let list = earlier(&env);
        let names: Vec<&str> = list.iter().map(|v| v["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["import-20261211-101500", "import-20261210-090000"]);
        assert_eq!(list[0]["undone"], false);
        assert_eq!(list[1]["undone"], true);
    }
}
