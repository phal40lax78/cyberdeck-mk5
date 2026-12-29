//! The phone board's archive and delete of one Claude chat, for
//! `chatq-overlay --chat-act`, which chatqd starts. Every check comes before
//! the first write, and any doubt keeps the chat and says why. The delete
//! itself is the panel's [super::by_id], the chat's files into the Recycle
//! Bin; where the bin cannot keep them the chat stays.

use super::{Cx, Gate, RemoveEnv, RemoveSeams, archive, by_id, job_paths, store::there};
use crate::background::update_background;
use crate::types::{Entry, Pass, TextEntry, TextState};
use crate::words::text;
use chatq_core::jobs::{Updated, set_prop, update_job};
use chatq_core::json::{get, ieq, truthy};
use chatq_core::movedon::{Shown, moved_on};
use chatq_core::time::Instant;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The act asked for: the chat as the phone's board showed it.
pub struct Ask<'a> {
    pub archive: bool,
    pub sid: &'a str,
    pub cwd: &'a str,
    pub title: &'a str,
    /// the transcript chatqd found for the pick
    pub transcript: &'a Path,
    /// when the board was made, and the transcript's length then
    pub since: Option<Instant>,
    pub since_len: Option<i64>,
}

/// How it ended: whether the chat went, the line for the phone, and, for a
/// doubt, a fixed reason for replies.log.
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    pub ok: bool,
    pub say: String,
    pub why: Option<&'static str>,
}

fn kept(say: String) -> Outcome {
    Outcome {
        ok: false,
        say,
        why: None,
    }
}

/// A check that failed: the chat is kept, and replies.log gets the reason.
fn doubt(archive: bool, why: &'static str) -> Outcome {
    let done = if archive { "archived" } else { "deleted" };
    Outcome {
        ok: false,
        say: format!("that chat could not be {done} - replies.log at the PC says why"),
        why: Some(why),
    }
}

/// `bin` is [super::binok::takes]: a test's own says what it likes.
pub fn run(
    ask: &Ask,
    env: &RemoveEnv,
    seams: &RemoveSeams,
    bin: Arc<dyn Fn(&Path) -> bool + Send + Sync>,
) -> Outcome {
    let act = if ask.archive { "archive" } else { "delete" };
    if !there(ask.transcript) {
        return kept("that chat is gone".into());
    }
    let Some(paths) = job_paths(env) else {
        return doubt(ask.archive, "no data folder");
    };
    let e = &env.env;
    let shown = Shown {
        since: ask.since,
        since_len: ask.since_len,
        path: &ask.transcript.to_string_lossy(),
        provider: "claude",
        session_id: ask.sid,
        ..Shown::default()
    };
    match moved_on(&paths, &shown, e.fl, e.zone, (seams.now)()) {
        Some(m) if m.why.is_none() => {}
        Some(_) => {
            return kept(
                "that chat moved on at the PC - the list is out of date, refresh it".into(),
            );
        }
        None => return doubt(ask.archive, "whether the chat moved on cannot be told"),
    }
    // nothing the bin will not take is ever removed, whatever finds it later
    let checked = |real: super::Bin| -> super::Bin {
        let takes = bin.clone();
        Arc::new(move |p, roots| {
            if takes(p) {
                real(p, roots)
            } else {
                Err(std::io::ErrorKind::Unsupported.into())
            }
        })
    };
    let mut strict = seams.clone();
    strict.takes = bin.clone();
    strict.bin = checked(seams.bin.clone());
    strict.keep = checked(seams.keep.clone());
    let mut cx = Cx {
        env,
        seams: &strict,
        procs: None,
    };
    if !registry_reads(env) {
        return doubt(ask.archive, "the registry of open chats cannot be read");
    }
    let Ok(live) = cx.live() else {
        return doubt(ask.archive, "the open chats cannot be told");
    };
    if working_in_background(&cx, ask.sid, ask.transcript, &live) {
        return kept(format!(
            "that chat still has work running in the background - {act} it once that ends"
        ));
    }
    let gate = Holds {
        env,
        jobs: Jobs::new(env, &strict, paths, ask.sid, ask.archive),
        archive: ask.archive,
        transcript: ask.transcript,
        doubt: Cell::new(None),
    };
    let done = by_id(
        &mut cx,
        ask.sid,
        ask.cwd,
        ask.title,
        &live,
        ask.archive,
        Some(&gate),
    );
    if let Some(why) = gate.doubt.get() {
        return doubt(ask.archive, why);
    }
    match done {
        Ok((ok, say, _)) => Outcome { ok, say, why: None },
        Err(_) => doubt(
            ask.archive,
            "a file of the overlay or of the chat would not do",
        ),
    }
}

/// Every entry of the registry there to be read: one that is not would be a
/// chat at work taken for a closed one.
pub(super) fn registry_reads(env: &RemoveEnv) -> bool {
    let dir = env.env.claude_home.join("sessions");
    let files = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) => return e.kind() == std::io::ErrorKind::NotFound,
    };
    files.into_iter().all(|f| {
        let Ok(f) = f else { return false };
        let name = f.file_name().to_string_lossy().into_owned();
        let entry = name
            .to_ascii_lowercase()
            .strip_suffix(".json")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        !entry || chatq_core::fsx::read_json(&f.path(), env.env.fl).is_some() || !there(&f.path())
    })
}

/// An idle chat's workflow, agent or shell dies with it, and the registry
/// says nothing of them: the overlay's own reading, whole.
pub(super) fn working_in_background(cx: &Cx, sid: &str, transcript: &Path, live: &[Entry]) -> bool {
    let own: Vec<Entry> = live
        .iter()
        .filter(|e| ieq(&e.session_id, sid) && (e.kind.is_empty() || ieq(&e.kind, "interactive")))
        .cloned()
        .collect();
    if own.is_empty() {
        return false;
    }
    let mut texts = TextState::default();
    let entry = TextEntry {
        path: Some(transcript.to_path_buf()),
        ..TextEntry::default()
    };
    texts.text.insert(sid.to_string(), entry);
    let e = &cx.env.env;
    let seams = cx.seams.seams();
    let mut pass = Pass::start(cx.now(), e.zone);
    pass.slice_ms = i64::MAX;
    let out = update_background(
        &mut Default::default(),
        &own,
        live,
        &texts,
        &pass,
        true,
        &seams,
        e,
    );
    out.contains_key(sid)
}

/// The job holds of one chat: the
/// phone's gate has them, and the panel's delete and archive too.
pub(super) struct Jobs<'a> {
    pub(super) env: &'a RemoveEnv,
    pub(super) seams: &'a RemoveSeams,
    pub(super) paths: chatq_core::paths::Paths,
    pub(super) sid: &'a str,
    pub(super) archive: bool,
    /// the thread a Codex chat's row is a rollout of: its jobs too
    also: Option<String>,
    /// `-DropJobs`: every job of the chat goes with it
    drop_all: bool,
    /// the jobs set aside while the chat goes, by id; given back where
    /// nothing has taken them when this is dropped
    aside: RefCell<Vec<String>>,
}

impl Drop for Jobs<'_> {
    fn drop(&mut self) {
        self.give_back();
    }
}

/// What a job set aside says, and who set it, on the job.
const ASIDE: &str = "its chat is being deleted or archived";
const BY: &str = "chatrm";

impl<'a> Jobs<'a> {
    pub(super) fn new(
        env: &'a RemoveEnv,
        seams: &'a RemoveSeams,
        paths: chatq_core::paths::Paths,
        sid: &'a str,
        archive: bool,
    ) -> Jobs<'a> {
        Jobs {
            env,
            seams,
            paths,
            sid,
            archive,
            also: None,
            drop_all: false,
            aside: RefCell::default(),
        }
    }

    pub(super) fn of_thread(mut self, thread: Option<String>) -> Jobs<'a> {
        self.also = thread;
        self
    }

    pub(super) fn dropping(mut self, all: bool) -> Jobs<'a> {
        self.drop_all = all;
        self
    }
}

impl Jobs<'_> {
    /// The chat's jobs, or None where the queue will not all read.
    pub(super) fn all(&self) -> Option<Vec<Value>> {
        let e = &self.env.env;
        match std::fs::read_dir(&self.env.queue_dir) {
            Ok(rd) => {
                for f in rd {
                    let p: PathBuf = f.ok()?.path();
                    let json = p
                        .extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("json"));
                    if json && p.is_file() && chatq_core::fsx::read_json(&p, e.fl).is_none() {
                        return None;
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return None,
        }
        let all = chatq_core::jobs::get_jobs(&self.env.queue_dir, e.fl, e.zone);
        Some(
            all.into_iter()
                .filter(|j| {
                    let of = text(get(Some(j), "sessionId"));
                    ieq(&of, self.sid) || self.also.as_deref().is_some_and(|a| ieq(&of, a))
                })
                .collect(),
        )
    }

    fn held(&self, t: &str, held: &[&Value]) -> Option<String> {
        if held.is_empty() {
            return None;
        }
        let nums: Vec<String> = held
            .iter()
            .map(|j| format!("#{}", text(get(Some(j), "seq"))))
            .collect();
        let drop = if self.archive {
            "chatarchive"
        } else {
            "chatrm"
        };
        if self.drop_all {
            return Some(format!("{t} is kept - a job queued for it would not go."));
        }
        Some(format!(
            "{t} has {} queued for it - kept. {drop} -DropJobs drops them first.",
            nums.join(" ")
        ))
    }

    /// A queued job that goes with the chat, the auto-continue's or under
    /// `-DropJobs` any, set aside: `failed`, which nothing runs, so that no
    /// watcher starts it while the chat goes, and whole, so that a chat kept
    /// after all has it back.
    fn set_aside(&self, job: &Value) {
        let id = text(get(Some(job), "id"));
        let done = update_job(&self.paths, &id, self.env.env.fl, |j| {
            if !self.goes(j) {
                return false;
            }
            let why = get(Some(j), "why").cloned().unwrap_or(Value::Null);
            set_prop(j, "heldWhy", why);
            set_prop(j, "heldBy", BY.into());
            set_prop(j, "why", ASIDE.into());
            set_prop(j, "state", "failed".into());
            true
        });
        // one not written stays queued, and keeps the chat
        if matches!(done, Ok(Updated::Saved(_))) {
            self.aside.borrow_mut().push(id);
        }
    }

    fn goes(&self, j: &Value) -> bool {
        parked_continue(j) || (self.drop_all && state(j, "queued"))
    }

    /// A job set aside as it was, where nothing has changed it since.
    fn put_back(&self, id: &str) {
        let _ = update_job(&self.paths, id, self.env.env.fl, |j| {
            if !(state(j, "failed") && text(get(Some(j), "heldBy")) == BY) {
                return false;
            }
            let why = get(Some(j), "heldWhy").cloned().unwrap_or(Value::Null);
            set_prop(j, "why", why);
            set_prop(j, "state", "queued".into());
            if let Some(m) = j.as_object_mut() {
                m.retain(|k, v| k != "heldBy" && k != "heldWhy" && !(k == "why" && v.is_null()));
            }
            true
        });
    }

    fn give_back(&self) {
        for id in self.aside.take() {
            self.put_back(&id);
        }
    }

    /// The chat is gone: the jobs set aside go for good, each as it was
    /// queued, and under `-DropJobs` every other job of the chat.
    fn let_go(&self) {
        let e = &self.env.env;
        let remove = |j: &Value| {
            chatq_core::jobstore::remove_job(&self.paths, j, BY, e.fl, e.zone, (self.seams.now)());
        };
        for id in self.aside.take() {
            self.put_back(&id);
            let jobs = chatq_core::jobs::read_jobs(&self.env.queue_dir, e.fl);
            if let Some(j) = jobs.iter().find(|j| text(get(Some(j), "id")) == id) {
                remove(j);
            }
        }
        if self.drop_all {
            for j in self.all().unwrap_or_default() {
                remove(&j);
            }
        }
    }

    /// `-DropJobs`: a running job of the chat is stopped and waited for.
    /// False where its run does not end; Err where the queue will not read.
    fn stop_runs(&self) -> Result<bool, ()> {
        let e = &self.env.env;
        let alive = chatq_core::fsx::lock_held(&self.paths.lock());
        for j in self.all().ok_or(())? {
            if state(&j, "running") {
                let at = (e.fl, e.zone, (self.seams.now)());
                let _ = chatq_core::jobedit::stop_run(&self.paths, &j, at, alive);
            }
        }
        let start = std::time::Instant::now();
        while self.all().ok_or(())?.iter().any(|j| state(j, "running")) {
            if start.elapsed() > std::time::Duration::from_secs(20) {
                return Ok(false);
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        Ok(true)
    }

    /// The queued jobs that go with the chat are set aside, then what else
    /// is queued or running keeps it: what to say then. Err where the queue
    /// will not all read; nothing is left set aside.
    fn drop_and_check(&self, t: &str) -> Result<Option<String>, ()> {
        let aside = |jobs: &[Value]| {
            for j in jobs.iter().filter(|j| self.goes(j)) {
                self.set_aside(j);
            }
        };
        aside(&self.all().ok_or(())?);
        if self.drop_all {
            match self.stop_runs() {
                Ok(true) => aside(&self.all().ok_or(())?),
                Ok(false) => {
                    self.give_back();
                    return Ok(Some(format!(
                        "{t}: its run has not stopped yet - try again in a moment."
                    )));
                }
                Err(()) => {
                    self.give_back();
                    return Err(());
                }
            }
        }
        let Some(jobs) = self.all() else {
            self.give_back();
            return Err(());
        };
        let held: Vec<&Value> = jobs
            .iter()
            .filter(|j| state(j, "running") || state(j, "queued"))
            .collect();
        Ok(self.held(t, &held))
    }

    fn unreadable(&self, t: &str) -> String {
        format!("{t} is kept - the queue cannot be read.")
    }
}

/// The panel's: the removal by id asks the job holds
/// where the gate refuses, the auto-continue's job dropped first.
impl Gate for Jobs<'_> {
    fn refuse(&self, _: &Path, _: &str, t: &str) -> Option<String> {
        self.drop_and_check(t)
            .unwrap_or_else(|()| Some(self.unreadable(t)))
    }

    fn before(&self, t: &str) -> Option<String> {
        self.refuse(Path::new(""), "", t)
    }

    fn release(&self) {
        self.give_back();
    }

    fn commit(&self) {
        self.let_go();
    }
}

/// The job holds and the archive's place, inside [by_id].
struct Holds<'a> {
    env: &'a RemoveEnv,
    jobs: Jobs<'a>,
    archive: bool,
    transcript: &'a Path,
    doubt: Cell<Option<&'static str>>,
}

impl Holds<'_> {
    fn unreadable(&self) -> Option<String> {
        self.doubt.set(Some("the queue cannot be read"));
        Some(String::new())
    }
}

fn state(j: &Value, s: &str) -> bool {
    ieq(&text(get(Some(j), "state")), s)
}

/// A continue auto-continue queued is no reason to keep a chat.
fn parked_continue(j: &Value) -> bool {
    state(j, "queued") && truthy(get(Some(j), "auto"))
}

impl Gate for Holds<'_> {
    fn refuse(&self, file: &Path, id: &str, t: &str) -> Option<String> {
        let Some(jobs) = self.jobs.all() else {
            return self.unreadable();
        };
        let held: Vec<&Value> = jobs
            .iter()
            .filter(|j| state(j, "running") || (state(j, "queued") && !parked_continue(j)))
            .collect();
        if let Some(say) = self.jobs.held(t, &held) {
            return Some(say);
        }
        // the file the checks above read, and no other
        let real = |p: &Path| std::fs::canonicalize(p).ok();
        let same = real(file).is_some_and(|f| Some(f) == real(self.transcript));
        if !same {
            self.doubt
                .set(Some("the chat has another transcript beside this one"));
            return Some(String::new());
        }
        if self.archive {
            // one this chat's own archive left half way is finished
            let dest = self.env.archive_dir.join("claude").join(id);
            let found = archive::standing(&dest, id, file, self.env.env.fl);
            if matches!(found, archive::Standing::Taken) {
                return Some(format!(
                    "{t} could not be archived - another process holds it, or it is archived already."
                ));
            }
        }
        None
    }

    fn before(&self, t: &str) -> Option<String> {
        match self.jobs.drop_and_check(t) {
            Ok(say) => say,
            Err(()) => self.unreadable(),
        }
    }

    fn release(&self) {
        self.jobs.give_back();
    }

    fn commit(&self) {
        self.jobs.let_go();
    }
}
