//! The panel's delete and archive, done by the host itself: the `delete` and
//! `archive` verbs, with the chat's removal, its archive, its leftovers and
//! the tabs to close under them. The answer, `{done, say, request}`, is
//! [Acted]: the host says it again as it does a step's ([crate::host::act]).
//!
//! This deletes files, so every path it removes or moves is held to the
//! folder it is meant for and asserted so first ([guard]). Vector:
//! native/vectors/overlay-remove.json;
//! runner: tests/remove.rs.
//!
//! What differs from the step, on purpose:
//! - what PowerShell throws (the registry or an open-tabs name that will
//!   not read) is an `Err` here, which the host answers as it answers a step
//!   that failed - the row back, the chat said to be perhaps not deleted -
//!   where the step's own catch only logs;
//! - the tombstone is UTF-8, with a BOM when the file is new; the index's
//!   rows are taken out of the text where they lie, not written out again;
//!   neither's failure fails the delete ([store]);
//! - a chat's files go to the Recycle Bin ([recycle]), as the step's do
//!   where it has this exe to ask;
//! - the ask before the delete, where a window shows the chat's label and
//!   none lists it ([ask_close]).

mod archive;
pub mod binok;
pub mod chatact;
pub mod guard;
pub mod history;
pub mod leftovers;
pub mod putaway;
pub mod recycle;
pub mod shell;
pub mod store;
pub mod take;

use crate::cutoff::describe_title;
use crate::host::act::Acted;
use crate::host::events::{Balloon, cut};
use crate::registry::{RegistryCache, is_session_alive, read_registry};
use crate::tabs::{HostFilesCache, items, read_host_files};
use crate::text::find_transcript_in;
use crate::types::{Entry, Env, Proc, Seams};
use crate::words::{format_title, text};
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::time::{Flavour, Instant, Zone, stamp_in};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant as Mono};
use store::{Reload, there};

/// Where a delete or an archive reads and writes: the Claude home and the
/// data folder's files, as the PowerShell names them.
#[derive(Clone, Debug)]
pub struct RemoveEnv {
    /// the edition and zone the host's steps run in, and the Claude home
    pub env: Env,
    /// where the overlay's open tabs are read from
    pub open_tabs_dir: PathBuf,
    /// the archive folder
    pub archive_dir: PathBuf,
    /// the deleted chats' tombstones
    pub tomb_path: PathBuf,
    /// the chat index
    pub index_path: PathBuf,
    /// the reload request file
    pub reload_path: PathBuf,
    /// the signals' lock
    pub signal_lock: PathBuf,
    /// where the queued jobs are looked for
    pub queue_dir: PathBuf,
    /// the request to close a tab
    pub close_request: PathBuf,
    /// where the answers to it are written
    pub close_ack_dir: PathBuf,
    /// how long [ask_close] waits for one
    pub close_wait: Duration,
    /// how often it looks
    pub close_poll: Duration,
}

impl RemoveEnv {
    /// Every file under the data folder `data`, by the name the PowerShell
    /// gives it, and the Claude home `claude_home`.
    pub fn new(data: &Path, claude_home: PathBuf, fl: Flavour, zone: Zone) -> RemoveEnv {
        RemoveEnv {
            env: Env {
                fl,
                zone,
                culture: chatq_core::culture::Culture::invariant(),
                claude_home,
                codex_home: PathBuf::new(),
                copilot_home: PathBuf::new(),
                user_home: PathBuf::new(),
            },
            open_tabs_dir: data.join("open-tabs"),
            archive_dir: data.join("archive"),
            tomb_path: data.join("rewritten.txt"),
            index_path: data.join("chat-index.csv"),
            reload_path: data.join("reload-request"),
            signal_lock: data.join("signal.lock"),
            queue_dir: data.join("queue"),
            close_request: data.join("close-request"),
            close_ack_dir: data.join("close-ack"),
            close_wait: Duration::from_secs(4),
            close_poll: Duration::from_millis(250),
        }
    }
}

type Procs = Arc<dyn Fn() -> Option<Vec<Proc>> + Send + Sync>;
type Alive = Arc<dyn Fn(&Entry) -> bool + Send + Sync>;
type Now = Arc<dyn Fn() -> Instant + Send + Sync>;
type Asked = Arc<dyn Fn(&Value) + Send + Sync>;
type Bin = Arc<dyn Fn(&Path, &[&Path]) -> io::Result<()> + Send + Sync>;
type Step = Arc<dyn Fn(&str) + Send + Sync>;
type Takes = Arc<dyn Fn(&Path) -> bool + Send + Sync>;

/// What a test replaces, as [Seams] does for the passes: the process table
/// (which hosts of the open tabs run, whether Code does), whether a
/// registry entry's process is alive, the clock. Unlike [Seams] it is
/// `Send + Sync`, for the thread a native job runs on.
#[derive(Clone)]
pub struct RemoveSeams {
    pub procs: Procs,
    pub alive: Option<Alive>,
    pub now: Now,
    /// a test hook: called with the close request right after it is written
    pub asked: Option<Asked>,
    /// where a deleted chat's files go: a test's never reach the real
    /// Recycle Bin
    pub bin: Bin,
    /// where the originals go of an archive on another volume: to the bin or
    /// nowhere, never deleted for good
    pub keep: Bin,
    /// a test hook: take the archive to be on another volume
    pub across: bool,
    /// whether the bin or the Trash would take a file or a folder, asked
    /// before anything is changed
    pub takes: Takes,
    /// a test hook: called after each step of an archive or a delete
    pub step: Option<Step>,
}

impl RemoveSeams {
    /// The machine's own.
    pub fn real() -> RemoveSeams {
        RemoveSeams {
            procs: Arc::new(crate::sys::procs::table),
            alive: None,
            now: Arc::new(chrono::Utc::now),
            asked: None,
            bin: Arc::new(recycle::remove),
            keep: Arc::new(recycle::remove_kept),
            across: false,
            takes: real_takes(),
            step: None,
        }
    }

    /// The same as the [Seams] the collectors take.
    fn seams(&self) -> Seams {
        let mut s = Seams::real();
        let (p, n) = (self.procs.clone(), self.now.clone());
        s.procs = Box::new(move || p());
        s.clock = Box::new(move || n());
        if let Some(a) = &self.alive {
            let a = a.clone();
            s.alive = Some(Box::new(move |e| a(e)));
        }
        s
    }
}

fn real_takes() -> Takes {
    // where there is no bin yet, [recycle::remove] takes the file for good
    // and nothing is to be asked (DEFERRED.md)
    if cfg!(any(windows, target_os = "macos")) {
        Arc::new(binok::takes)
    } else {
        Arc::new(|_| true)
    }
}

/// One answer's working: the seams, and the process table taken once.
struct Cx<'a> {
    env: &'a RemoveEnv,
    seams: &'a RemoveSeams,
    procs: Option<Option<Vec<Proc>>>,
}

/// What keeps a chat, inside [by_id], at the places it asks
/// ([chatact]): each Some is
/// what to say while the chat is kept.
trait Gate {
    /// before anything is written: the chat's transcript and id, and its
    /// quoted title
    fn refuse(&self, file: &Path, id: &str, t: &str) -> Option<String>;
    /// the last step before the first write to the chat
    fn before(&self, t: &str) -> Option<String>;
    /// the chat stays after all: what was set aside for its going is back
    fn release(&self);
    /// it is over: what is still set aside goes
    fn commit(&self);
}

impl Cx<'_> {
    fn now(&self) -> Instant {
        (self.seams.now)()
    }

    fn step(&self, name: &str) {
        if let Some(s) = &self.seams.step {
            s(name);
        }
    }

    fn home(&self) -> &Path {
        &self.env.env.claude_home
    }

    fn procs(&mut self) -> Option<&Vec<Proc>> {
        let f = &self.seams.procs;
        self.procs.get_or_insert_with(|| f()).as_ref()
    }

    /// The registry's entries whose process is alive, the registry only.
    /// Err where the registry will not read, or the process table will not.
    fn live(&mut self) -> Result<Vec<Entry>, String> {
        let e = &self.env.env;
        let list = read_registry(
            &e.claude_home.join("sessions"),
            &mut RegistryCache::default(),
            e.fl,
        )?;
        let seams = self.seams.seams();
        let map: HashMap<u32, Proc> = if seams.alive.is_some() {
            HashMap::new()
        } else {
            // no table is no knowledge of what works: never an empty list,
            // which would skip the working, terminal and queued-prompt refusals
            match self.procs() {
                Some(l) => l.iter().map(|p| (p.pid, p.clone())).collect(),
                None => return Err("the process table could not be read".into()),
            }
        };
        let e = &self.env.env;
        Ok(list
            .into_iter()
            .filter(|x| is_session_alive(x, &map, e.zone, &seams, e.fl))
            .collect())
    }
}

// ---------------------------------------------------------------- the registry's words

/// The entrypoints of an SDK session, compared with case.
const SDK: [&str; 3] = ["sdk-cli", "sdk-ts", "sdk-py"];

fn is_sdk(e: &Entry) -> bool {
    SDK.contains(&e.entrypoint.as_str())
}

/// Status `busy` or `waiting`.
fn works(e: &Entry) -> bool {
    ieq(&e.status, "busy") || ieq(&e.status, "waiting")
}

/// An entrypoint that is not the VS Code panel's: a terminal's.
fn in_terminal(e: &Entry) -> bool {
    !e.entrypoint.is_empty() && !ieq(&e.entrypoint, "claude-vscode")
}

/// Over the entries of one chat: a kind
/// that is not interactive, or an SDK's entrypoint.
fn print_live(mine: &[&Entry]) -> bool {
    mine.iter()
        .any(|e| (!e.kind.is_empty() && !ieq(&e.kind, "interactive")) || is_sdk(e))
}

// ---------------------------------------------------------------- the arm

/// Whether the panel may delete a row: not a session at
/// work or waiting on you, nor one a terminal or a queued prompt holds, nor
/// a chat of another provider (chatrm deletes a Claude chat's files only,
/// as the panel's row_deletable turns it away); a row with no provider is
/// the oracle's and is not turned away.
pub fn deletable(row: Option<&Value>) -> bool {
    let f = |k: &str| text(get(row, k));
    // a VS Code task is no chat: its own Delete is another verb
    if ieq(&f("kind"), crate::tasks::KIND) {
        return false;
    }
    if !ieq(&f("kind"), "session") {
        return true;
    }
    let (provider, status, wh) = (f("provider"), f("status"), f("where"));
    (provider.is_empty() || ieq(&provider, "claude"))
        && !(ieq(&status, "busy") || ieq(&status, "waiting"))
        && !(ieq(&wh, "terminal") || ieq(&wh, "run"))
}

/// A said event: the delete's answer, its `id` and
/// `at` left out.
pub fn said(word: &str, about: &str, done: bool, warn: bool, say: &str) -> Map<String, Value> {
    let mut word = word.to_string();
    let (text, tone, keep) = if done && warn {
        // a loud done: the tab may be left open ([ask_close])
        word = format!("{word}-tab");
        (say.to_string(), "warn", 20)
    } else if done {
        (say.to_string(), "dim", 5)
    } else if say.is_empty() {
        let none = if word == "archive" {
            "Nothing archived."
        } else {
            "Nothing deleted."
        };
        (none.to_string(), "warn", 20)
    } else {
        (say.to_string(), "warn", 20)
    };
    let mut m = Map::new();
    m.insert("kind".into(), json!("said"));
    m.insert("about".into(), json!(about));
    m.insert("ms".into(), json!(keep * 1000));
    m.insert("said".into(), json!(&word));
    m.insert("text".into(), json!(text));
    m.insert("tone".into(), json!(tone));
    m
}

/// The balloon's event.
fn balloon(say: &str) -> Map<String, Value> {
    let b = Balloon::new(say);
    let mut m = Map::new();
    m.insert("kind".into(), json!("balloon"));
    m.insert("click".into(), json!(b.kind));
    m.insert("icon".into(), json!(b.icon));
    m.insert("keys".into(), json!(b.keys));
    m.insert("ms".into(), json!(b.ms));
    m.insert("text".into(), json!(cut(&b.text)));
    m.insert("title".into(), json!(b.title));
    m
}

/// The panel's `delete` or `archive` verb, `verb` being `<op> <key>` and
/// `row` the panel's row of that key (None where the panel has no such
/// row any more), done as the step does it. The files are the `env`'s; the
/// Always lines of the host's log go to `log`.
///
/// Err where PowerShell throws: the registry or an open-tabs file's name
/// that will not read.
pub fn answer(
    verb: &str,
    row: Option<&Value>,
    env: &RemoveEnv,
    seams: &RemoveSeams,
    log: &mut dyn FnMut(String),
) -> Result<Acted, String> {
    let mut w = verb.split(' ');
    let op = w.next().unwrap_or("");
    let key = w.next().unwrap_or("");
    let archive = op == "archive";
    let word = if archive { "archive" } else { "delete" };
    let none = if archive {
        "Nothing archived"
    } else {
        "Nothing deleted"
    };
    let sid = text(get(row, "sessionId"));
    let acted = |done: bool, warn: bool, say: &str, balloon_too: bool| {
        let mut out = Vec::new();
        if balloon_too && !say.is_empty() {
            out.push(balloon(say));
        }
        out.push(said(word, key, done, warn, say));
        Ok(Acted {
            done,
            say: out,
            request: Value::Null,
        })
    };
    if row.is_none() || text(get(row, "key")) != key || sid.is_empty() {
        return acted(
            false,
            false,
            &format!("{none} - that chat is not on the panel any more."),
            false,
        );
    }
    if ieq(&text(get(row, "kind")), crate::tasks::KIND) {
        return acted(
            false,
            false,
            &format!("{none} - that is a VS Code task, not a chat."),
            false,
        );
    }
    if !deletable(row) {
        return acted(
            false,
            false,
            &format!(
                "{none} - not while the chat works or waits on you, or while a terminal or a queued prompt has it open."
            ),
            false,
        );
    }
    let mut cx = Cx {
        env,
        seams,
        procs: None,
    };
    if !archive
        && ieq(&text(get(row, "kind")), "job")
        && find_transcript_in(cx.home(), &text(get(row, "cwd")), &sid, env.env.fl).is_none()
    {
        // a job row whose chat is gone: its bin removes the job, not the chat
        // again (the delete that went through left it behind)
        if let Some(say) = remove_parked_job(&cx, key, &text(get(row, "title"))) {
            log(format!("delete: job {key} removed"));
            return acted(true, false, &say, false);
        }
    }
    let live = cx.live()?;
    // a queued or running prompt keeps its chat
    let jobs = job_paths(env).map(|paths| chatact::Jobs::new(env, seams, paths, &sid, archive));
    let (done, say, warn) = by_id(
        &mut cx,
        &sid,
        &text(get(row, "cwd")),
        &text(get(row, "title")),
        &live,
        archive,
        jobs.as_ref().map(|j| j as &dyn Gate),
    )?;
    if done && !archive {
        drop_parked_jobs(&cx, &sid);
    }
    let head: String = sid.chars().take(8).collect();
    let end = match (done, archive) {
        (true, true) => "archived",
        (true, false) => "deleted",
        _ => "kept",
    };
    log(format!("{word}: {head} {end}"));
    // a delete is said on the panel alone, no Windows balloon; an archive
    // keeps its balloon
    acted(done, warn, &say, archive)
}

/// The jobs folder's [chatq_core::paths::Paths]: the data folder is the
/// queue folder's parent.
fn job_paths(env: &RemoveEnv) -> Option<chatq_core::paths::Paths> {
    let join = chatq_core::paths::join;
    let data = env.queue_dir.parent()?.to_string_lossy().into_owned();
    Some(chatq_core::paths::Paths {
        root: data
            .rsplit_once(['\\', '/'])
            .map_or_else(String::new, |(r, _)| r.to_string()),
        logs: join(&data, "logs"),
        queue: env.queue_dir.to_string_lossy().into_owned(),
        native: join(&data, "native"),
        data,
    })
}

/// A job that is parked: its prompt ended (`needs-input`, `failed`) and
/// nothing is waiting to run it. A queued or running one holds its chat
/// ([chatact]).
fn parked(j: &Value) -> bool {
    chatq_core::jobs::state_in(j, &["needs-input", "failed"])
}

/// The chat's delete went through: its parked jobs go with it, through
/// [chatq_core::jobstore::remove_job], or the panel keeps a row of the job
/// ("#1 needs you") for a chat that is gone.
fn drop_parked_jobs(cx: &Cx, sid: &str) {
    let Some(p) = job_paths(cx.env) else { return };
    let e = &cx.env.env;
    for j in chatq_core::jobs::read_jobs(&cx.env.queue_dir, e.fl) {
        if parked(&j) && ieq(&text(get(Some(&j), "sessionId")), sid) {
            chatq_core::jobstore::remove_job(
                &p,
                &j,
                "the delete of its chat",
                e.fl,
                e.zone,
                cx.now(),
            );
        }
    }
}

/// The delete of a job row (`j:<id>`) whose chat is gone: the parked job is
/// removed, and what to say; None where the row's job is not one to remove
/// here (no such job, not parked, the file in use), left to [by_id].
fn remove_parked_job(cx: &Cx, key: &str, title: &str) -> Option<String> {
    let id = key.strip_prefix("j:")?;
    let p = job_paths(cx.env)?;
    let e = &cx.env.env;
    let jobs = chatq_core::jobs::read_jobs(&cx.env.queue_dir, e.fl);
    let j = jobs
        .iter()
        .find(|j| ieq(&text(get(Some(j), "id")), id) && parked(j))?;
    let seq = text(get(Some(j), "seq"));
    let by = "the delete of its gone chat";
    match chatq_core::jobstore::remove_job(&p, j, by, e.fl, e.zone, cx.now()) {
        chatq_core::jobstore::Removed::Ok => Some(format!(
            "Removed #{seq} \"{}\" - its chat was gone already.",
            format_title(title, 40)
        )),
        _ => None,
    }
}

/// Removes one chat by its id: done, and what to say. The
/// `gate`'s set-aside jobs are put back where it ends in an error, and go
/// otherwise ([Gate::release], [Gate::commit]).
fn by_id(
    cx: &mut Cx,
    sid: &str,
    cwd: &str,
    title: &str,
    live: &[Entry],
    archive: bool,
    gate: Option<&dyn Gate>,
) -> Result<(bool, String, bool), String> {
    let done = go(cx, sid, cwd, title, live, archive, gate);
    if let Some(g) = gate {
        if done.is_err() {
            g.release();
        }
        g.commit();
    }
    done
}

/// [by_id]'s work.
fn go(
    cx: &mut Cx,
    sid: &str,
    cwd: &str,
    title: &str,
    live: &[Entry],
    archive: bool,
    gate: Option<&dyn Gate>,
) -> Result<(bool, String, bool), String> {
    let t = format!("\"{}\"", format_title(title, 40));
    let verb = if archive { "archive" } else { "delete" };
    let mine: Vec<&Entry> = live.iter().filter(|e| ieq(&e.session_id, sid)).collect();
    let kept = |s: String| Ok((false, s, false));
    if mine.iter().any(|e| is_sdk(e)) {
        return kept(format!(
            "{t} has a queued prompt running in it - {verb} it once that ends."
        ));
    }
    if mine.iter().any(|e| works(e)) || print_live(&mine) {
        return kept(format!("{t} is working - {verb} it once it finishes."));
    }
    if mine.iter().any(|e| in_terminal(e)) {
        return kept(format!("{t} is open in a terminal - end it there first."));
    }
    // its folder's slug first, then any project: a chat moved with its folder
    let Some(file) = find_transcript_in(cx.home(), cwd, sid, cx.env.env.fl) else {
        return kept(format!("{t} is not on disk any more."));
    };
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let group = file
        .parent()
        .and_then(Path::file_name)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    // a chat with no prompt in it yet has nothing to describe, and goes all
    // the same
    let (id, rec_title) = match describe_title(&file, &stem, &cx.env.env) {
        Some(t) => (stem, t),
        None => (sid.to_string(), format_title(title, 60)),
    };
    if !guard::unlinked(&file, &[cx.home()]) {
        return kept(format!(
            "{t} is reached through a link out of its Claude folder - kept."
        ));
    }
    // the bin is asked before anything is changed: no job set aside and no
    // tab asked to close for a chat that is then kept
    if !bin_takes(cx, &file, archive) {
        return kept(if archive {
            no_bin(&t).replace("nothing deleted", "nothing archived")
        } else {
            no_bin(&t)
        });
    }
    let release = || {
        if let Some(g) = gate {
            g.release();
        }
    };
    if let Some(say) = gate.and_then(|g| g.refuse(&file, &id, &t)) {
        return kept(say);
    }
    let tabs = close_tabs(cx.env, cx.seams, &id, &rec_title)?;
    let left;
    let mut stayed = None;
    let mut notes = Vec::new();
    if archive {
        // an open chat in a window that names no tab: its tab cannot be asked
        // to close, and the window would write the chat back
        if !mine.is_empty() && tabs.is_empty() {
            release();
            return kept(format!(
                "{t} is open in a VS Code window where its tab cannot be told apart - close it there, then archive it."
            ));
        }
        if let Some(say) = gate.and_then(|g| g.before(&t)) {
            return kept(say);
        }
        left = ask_when_none(cx, &tabs, &id, &rec_title, true)?;
        match save_archive(cx, &file, &id, &rec_title, &group, live, !tabs.is_empty()) {
            archive::Saved::Yes => {}
            archive::Saved::No => {
                release();
                return kept(format!(
                    "{t} could not be archived - another process holds it, or it is archived already."
                ));
            }
            archive::Saved::NoBin => {
                release();
                return kept(no_bin(&t).replace("nothing deleted", "nothing archived"));
            }
        }
    } else {
        if let Some(say) = gate.and_then(|g| g.before(&t)) {
            return kept(say);
        }
        left = ask_when_none(cx, &tabs, &id, &rec_title, false)?;
        match remove_session(cx, &file) {
            Gone::Yes(why, said) => (stayed, notes) = (why, said),
            Gone::Held => {
                release();
                return kept(format!(
                    "{t} is held open by another process - nothing deleted."
                ));
            }
            Gone::NoBin => {
                release();
                return kept(no_bin(&t));
            }
        }
    }
    let code = cx
        .procs()
        .is_some_and(|l| l.iter().any(|p| p.name.eq_ignore_ascii_case("Code")));
    if code {
        // The live list has no cwd of its own, so the PowerShell compares
        // each entry's '' with the row's folder: busy is true only for a
        // row with none, while another chat works
        let key = cwd.trim_end_matches(['\\', '/']);
        let busy = key.is_empty() && live.iter().any(|e| !ieq(&e.session_id, sid) && works(e));
        let r = Reload {
            kind: if archive { "archived" } else { "deleted" },
            cwd,
            title: &rec_title,
            busy,
            close_tabs: tabs,
        };
        let e = &cx.env;
        store::write_reload(
            &e.reload_path,
            &e.signal_lock,
            &r,
            cx.now(),
            e.env.zone,
            e.env.fl,
        );
    }
    let did = if archive { "Archived" } else { "Deleted" };
    let mut say = if left.is_empty() {
        format!("{did} {t}.")
    } else {
        let names = left.join(" and ");
        format!(
            "{did} {t} - its tab in {names} may still be open (its label is shared with another chat). Close it there."
        )
    };
    if let Some(why) = stayed {
        say.push_str(&format!(" Some of its files stayed on disk: {why}."));
    }
    for n in &notes {
        say.push_str(&format!(" Left behind: {n}."));
    }
    let warn = !left.is_empty() || stayed.is_some() || !notes.is_empty();
    Ok((true, say, warn))
}

/// Whether the bin takes what the act would send there: of a delete the
/// transcript and what it leaves, of an archive the transcript where the
/// archive is on another volume.
fn bin_takes(cx: &Cx, file: &Path, archive: bool) -> bool {
    let takes = &cx.seams.takes;
    if archive {
        return !archive::crosses(cx, file) || takes(file);
    }
    let mut all = leftovers::of(file, cx.home(), cx.env.env.fl);
    all.push(file.to_path_buf());
    all.iter().all(|p| !there(p) || takes(p))
}

/// The ask of [by_id], only where [close_tabs] found no entry.
fn ask_when_none(
    cx: &Cx,
    tabs: &[Value],
    id: &str,
    title: &str,
    archive: bool,
) -> Result<Vec<String>, String> {
    if tabs.is_empty() {
        ask_close(cx.env, cx.seams, id, title, archive)
    } else {
        Ok(vec![])
    }
}

/// `claudeTabLabel` of extension/extension.js: the label Claude Code gives a
/// chat's tab - the title, or its first 24 UTF-16 units and `…` past 25.
pub fn claude_tab_label(title: &str) -> String {
    if title.is_empty() {
        return "Claude Code".into();
    }
    let u: Vec<u16> = title.encode_utf16().collect();
    if u.len() > 25 {
        format!("{}\u{2026}", String::from_utf16_lossy(&u[..24]))
    } else {
        title.to_string()
    }
}

/// Before the chat goes, ask the
/// windows that show its label (and list it in no `tabs`) to close the tab
/// it has there (`onCloseRequest` in extension/extension.js). Returns the
/// names of the windows that did not answer `closed` or `none`; empty where
/// nothing was asked. The delete goes ahead whatever they answer.
pub fn ask_close(
    env: &RemoveEnv,
    seams: &RemoveSeams,
    id: &str,
    title: &str,
    archive: bool,
) -> Result<Vec<String>, String> {
    if title.is_empty() {
        return Ok(vec![]);
    }
    let label = claude_tab_label(title);
    let e = &env.env;
    let wall = e.zone.wall((seams.now)());
    let r = read_host_files(
        &env.open_tabs_dir,
        &mut HostFilesCache::default(),
        wall,
        e.fl,
        e.zone,
        &seams.seams(),
    );
    for p in &r.would_remove {
        let _ = guard::remove(p, &[&env.open_tabs_dir]);
    }
    if let Some(m) = r.error {
        return Err(m);
    }
    // (host pid, window name), in the order the files were read
    let mut asked: Vec<(u32, String)> = Vec::new();
    for h in &r.files {
        let has = items(get(Some(&h.data), "labels"))
            .iter()
            .any(|l| l.as_str() == Some(label.as_str()));
        if has {
            let mut w = text(get(Some(&h.data), "window"));
            if w.is_empty() {
                w = "a VS Code window".into();
            }
            asked.push((h.host_pid, w));
        }
    }
    if asked.is_empty() {
        return Ok(vec![]);
    }
    let ack_of = |pid: u32| env.close_ack_dir.join(format!("{pid}.json"));
    let tidy_acks = || {
        for (pid, _) in &asked {
            let p = ack_of(*pid);
            if there(&p) {
                let _ = guard::remove(&p, &[&env.close_ack_dir]);
            }
        }
    };
    tidy_acks();
    let rid = store::guid();
    let req = json!({
        "v": 1,
        "id": rid,
        "kind": if archive { "archived" } else { "deleted" },
        "sessionId": id,
        "title": title,
        "label": label,
        "home": e.claude_home.to_string_lossy(),
        "hostPids": asked.iter().map(|(p, _)| *p).collect::<Vec<_>>(),
        "at": stamp_in((seams.now)(), e.zone),
    });
    let names = |keep: &dyn Fn(u32) -> bool| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (pid, w) in &asked {
            if keep(*pid) && !out.contains(w) {
                out.push(w.clone());
            }
        }
        out
    };
    if chatq_core::fsx::save_text(&env.close_request, &req.to_string()).is_err() {
        return Ok(names(&|_| true));
    }
    if let Some(a) = &seams.asked {
        a(&req);
    }
    // the real clock, never seams.now: a pinned one would never end the loop
    let start = Mono::now();
    let answer_of = |pid: u32| -> Option<String> {
        let v = read_json(&ack_of(pid))?;
        let same = v.get("id").and_then(Value::as_str) == Some(rid.as_str());
        let a = v.get("answer").and_then(Value::as_str).unwrap_or("");
        (same && !a.is_empty()).then(|| a.to_string())
    };
    while !asked.iter().all(|(p, _)| answer_of(*p).is_some()) && start.elapsed() < env.close_wait {
        std::thread::sleep(env.close_poll);
    }
    let left = names(&|pid| !matches!(answer_of(pid).as_deref(), Some("closed" | "none")));
    // another delete may have replaced the request since
    let mine = read_json(&env.close_request)
        .is_some_and(|v| v.get("id").and_then(Value::as_str) == Some(rid.as_str()));
    if mine && let Some(d) = env.close_request.parent() {
        let _ = guard::remove(&env.close_request, &[d]);
    }
    tidy_acks();
    Ok(left)
}

/// A JSON file, a leading BOM allowed; None where it is missing or torn.
fn read_json(p: &Path) -> Option<Value> {
    let b = std::fs::read(p).ok()?;
    let t = String::from_utf8_lossy(&b).into_owned();
    serde_json::from_str(t.trim_start_matches('\u{FEFF}')).ok()
}

/// The VS Code windows that have the
/// chat `id` as a tab, one entry each, from every window's open-tabs file.
/// A window whose host is gone has its file taken away, as
/// the host files' read does. An entry marked shared is none: its label is
/// another open chat's too, so [ask_close] asks. Err where that read throws.
/// Deferred: DEFERRED.md "A deleted chat's tab: the ones left open" (the
/// side bar's copy and the tabs the file leaves out are still left open;
/// a tab whose label another chat shares is [ask_close]'s).
pub fn close_tabs(
    env: &RemoveEnv,
    seams: &RemoveSeams,
    id: &str,
    title: &str,
) -> Result<Vec<Value>, String> {
    let e = &env.env;
    let wall = e.zone.wall((seams.now)());
    let r = read_host_files(
        &env.open_tabs_dir,
        &mut HostFilesCache::default(),
        wall,
        e.fl,
        e.zone,
        &seams.seams(),
    );
    for p in &r.would_remove {
        let _ = guard::remove(p, &[&env.open_tabs_dir]);
    }
    if let Some(m) = r.error {
        return Err(m);
    }
    let home = e.claude_home.to_string_lossy().into_owned();
    let mut out = Vec::new();
    for h in &r.files {
        let tab = items(get(Some(&h.data), "tabs")).into_iter().find(|t| {
            truthy(Some(t))
                && ieq(&to_ps_string(get(Some(t), "sessionId")), id)
                && !truthy(get(Some(t), "shared"))
        });
        if let Some(t) = tab {
            out.push(json!({
                "sessionId": id,
                "label": to_ps_string(get(Some(t), "label")),
                "title": title,
                "hostPid": h.host_pid,
                "cwd": to_ps_string(get(Some(t), "cwd")),
                "home": home,
            }));
        }
    }
    Ok(out)
}

/// What [remove_session] did with the transcript.
enum Gone {
    /// gone; why some of what it left beside it stayed, and what of its
    /// history did
    Yes(Option<&'static str>, Vec<String>),
    /// still there: another process holds it
    Held,
    /// still there: the Recycle Bin will not keep it
    NoBin,
}

fn no_bin(t: &str) -> String {
    if cfg!(target_os = "macos") {
        return format!(
            "{t} cannot go to the Trash (its volume has none, or macOS would not move it there) - nothing deleted."
        );
    }
    format!(
        "{t} cannot go to the Recycle Bin (a network drive, the bin off, or a file too large or too deep for it) - nothing deleted."
    )
}

/// Removes a chat's files. What the chat leaves beside it is
/// worked out while the transcript is still there to read, and removed only
/// once it is really gone: a chat another process holds keeps its leftovers
/// with itself. The tombstone comes first, and goes again if the chat stays.
fn remove_session(cx: &mut Cx, file: &Path) -> Gone {
    let home = cx.home().to_path_buf();
    let extras = leftovers::of(file, &home, cx.env.env.fl);
    let e = &cx.env;
    let line = store::add_tombstone(&e.tomb_path, file, cx.now(), e.env.zone);
    cx.step("tombstone");
    let bin = &cx.seams.bin;
    let binned = bin(file, &[&home]);
    // a bin that answered took it: a file there now was written since
    if binned.is_err() && there(file) {
        store::drop_tombstone(&e.tomb_path, &line);
        return match binned {
            Err(err) if err.kind() == io::ErrorKind::Unsupported => Gone::NoBin,
            _ => Gone::Held,
        };
    }
    cx.step("binned");
    let mut stayed = None;
    for p in &extras {
        // one the bin will not take stays: nothing is removed another way
        if there(p) {
            let binned = bin(p, &[&home]);
            if binned.is_err() && there(p) {
                stayed = Some(match binned {
                    Err(err) if err.kind() == io::ErrorKind::Unsupported => {
                        if cfg!(target_os = "macos") {
                            "the Trash would not take them"
                        } else {
                            "the Recycle Bin would not take them"
                        }
                    }
                    _ => "they are held open or could not be moved",
                });
            }
        }
        cx.step("removed");
    }
    store::drop_index_row(&e.index_path, file);
    let notes = take::claude_history(cx, file);
    Gone::Yes(stayed, notes)
}

/// The archive of a Claude chat: not saved where it is
/// kept - open in a window and not closing it, or as [archive::save] has it.
fn save_archive(
    cx: &mut Cx,
    file: &Path,
    id: &str,
    title: &str,
    group: &str,
    live: &[Entry],
    closing: bool,
) -> archive::Saved {
    // A chat still open in a window goes on writing to the path it came
    // from, which would leave half of it here and half in the archive.
    let open: Vec<&Entry> = live.iter().filter(|e| ieq(&e.session_id, id)).collect();
    let idle = !open.iter().any(|e| works(e) || in_terminal(e)) && !print_live(&open);
    if (!open.is_empty() && !(closing && idle)) || !leftovers::id_shaped(id) {
        return archive::Saved::No;
    }
    archive::save(cx, file, id, title, group)
}
