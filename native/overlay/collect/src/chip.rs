//! The chip's open, run in-process (`-Via chip`), with fixed exit codes,
//! a request file and a `show (chip)` line in watcher.log.
//! Vector: native/vectors/overlay-chip.json;
//! runner: tests/chip.rs.
//!
//! What differs from the PowerShell open the vector froze, on purpose:
//! - a registry or process table that will not read is a [Step::Fallback]
//!   before anything is written, which the overlay answers as not opened
//!   (a transcript not found is 30);
//! - the head check runs before `code -n`, so [Step::Judged] can say 21;
//! - the parent of a chat's process comes from the process table, not CIM;
//! - the log line says `native` where PowerShell's says `start N`;
//! - a chat Claude Code never lists, whose open no window took, is started
//!   in a console of the overlay's own ([crate::resume]): 22 and 23, which
//!   PowerShell has no twin of. Only where a [ChipSeams::console] is given;
//! - a chat a terminal holds has that terminal shown: 28, where PowerShell
//!   only says it is there (20). Only where a [ChipSeams::terminal] is given;
//! - the open of another provider's chat in a terminal is that terminal and
//!   nothing else ([ChipIn::pids]): 28, or 20 where it is not found.
//!   PowerShell has no twin of it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant as Mono};

use chatq_core::json::{get, ieq, to_ps_string};
use chatq_core::live::registry::live_sessions;
use chatq_core::time::{Flavour, Instant, Zone};
use serde_json::Value;

use crate::background::print_live;
use crate::code::{CodeOutcome, CodeRun, open_window};
use crate::judge::{Lookup, Old, judge, lookup_in};
use crate::registry::{RegistryCache, read_registry};
use crate::request::{
    NewChat, Open, Watch, read_run_state_for, run_hosts, running_job, write_new, write_open,
    write_watch,
};
use crate::resume::{self, Folder, Guard, Launch, Started};
use crate::text::find_chat_transcript_path;
use crate::types::{Entry, Env, Proc, Seams};
use crate::unlisted::{Unlisted, head_tail, unlisted_why};
use chatq_core::paths::Paths;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    Held,
    Running,
    Watch,
    Other,
    Unlisted,
    NotRaised,
    UnlistedNotRaised,
    Missing,
    NoCode,
    CodeFailed,
    UnlistedNoCode,
    UnlistedCodeFailed,
    /// 22: the chat was opened in a console, or one of the overlay's runs it
    UnlistedConsole,
    /// 23: no window took it and no console could be started
    UnlistedConsoleFailed,
    /// 24: a new chat's request that no window claimed in time
    NoTaker,
    /// 27: a window claimed a new chat's request but no tab came
    NoTab,
    /// 28: a terminal holds the chat, and its window was shown
    Terminal,
    Bad,
}

impl Outcome {
    /// The child's exit code.
    pub fn code(self) -> i64 {
        match self {
            Outcome::Ok => 0,
            Outcome::Held => 10,
            Outcome::Running => 15,
            Outcome::Watch => 16,
            Outcome::Other => 20,
            Outcome::Unlisted => 21,
            Outcome::NotRaised => 25,
            Outcome::UnlistedNotRaised => 26,
            Outcome::Missing => 30,
            Outcome::NoCode => 40,
            Outcome::CodeFailed => 41,
            Outcome::UnlistedNoCode => 42,
            Outcome::UnlistedCodeFailed => 43,
            Outcome::UnlistedConsole => 22,
            Outcome::UnlistedConsoleFailed => 23,
            Outcome::NoTaker => 24,
            Outcome::NoTab => 27,
            Outcome::Terminal => 28,
            Outcome::Bad => 50,
        }
    }

    /// The outcome's word, as watcher.log says it.
    pub fn word(self) -> &'static str {
        match self {
            Outcome::Ok => "ok",
            Outcome::Held => "held",
            Outcome::Running => "running",
            Outcome::Watch => "watch",
            Outcome::Other => "other",
            Outcome::Unlisted => "unlisted",
            Outcome::NotRaised => "not-raised",
            Outcome::UnlistedNotRaised => "unlisted-not-raised",
            Outcome::Missing => "missing",
            Outcome::NoCode => "no-code",
            Outcome::CodeFailed => "code-failed",
            Outcome::UnlistedNoCode => "unlisted-no-code",
            Outcome::UnlistedCodeFailed => "unlisted-code-failed",
            Outcome::UnlistedConsole => "unlisted-console",
            Outcome::UnlistedConsoleFailed => "unlisted-console-failed",
            Outcome::NoTaker => "no-taker",
            Outcome::NoTab => "no-tab",
            Outcome::Terminal => "terminal",
            Outcome::Bad => "bad",
        }
    }

    /// The head check's promotion: `ok` is `unlisted`, a window not brought
    /// forward is `unlisted-<x>`. Any other outcome is not promoted.
    pub fn unlisted(self) -> Outcome {
        match self {
            Outcome::Ok => Outcome::Unlisted,
            Outcome::NotRaised => Outcome::UnlistedNotRaised,
            Outcome::NoCode => Outcome::UnlistedNoCode,
            Outcome::CodeFailed => Outcome::UnlistedCodeFailed,
            o => o,
        }
    }
}

pub struct ChipIn {
    pub sid: String,
    pub cwd: String,
    pub title: String,
    pub config_dir: String,
    pub data: PathBuf,
    /// a job's id, for a Codex chat's ended job: its watch tab is asked
    /// forward instead of the chat opened ([show_watch]); "" for any other open
    pub watch_job: String,
    /// the row's own processes, for another provider's chat in a terminal: it
    /// is shown, with no Claude transcript or registry asked; empty for any
    /// other
    pub pids: Vec<i32>,
    /// the chat's transcript where the caller knows it (the phone's open);
    /// None searches for it
    pub transcript: Option<PathBuf>,
}

type Procs = Arc<dyn Fn() -> Option<Vec<Proc>> + Send + Sync>;
type Alive = Arc<dyn Fn(&Entry) -> bool + Send + Sync>;
type Looker = Arc<dyn Fn(&Entry) -> Lookup + Send + Sync>;
type Exact = Arc<dyn Fn(&str) -> bool + Send + Sync>;
type Code = Arc<dyn Fn(&str) -> CodeRun + Send + Sync>;
/// The terminal window of one of these processes shown: whether one was.
pub type Terminal = Arc<dyn Fn(&[i32]) -> bool + Send + Sync>;
type Now = Arc<dyn Fn() -> Instant + Send + Sync>;
/// `claude --resume` in a console: [resume::console], or a test's.
pub type Console = Arc<dyn Fn(&Launch<'_>) -> Started + Send + Sync>;

/// What a test replaces, as [crate::remove::RemoveSeams] does: `Send + Sync`
/// for the thread the open runs on. The collectors' [Seams] are built inside
/// [show], since a [Seams] itself is not.
pub struct ChipSeams {
    /// the process table
    pub procs: Procs,
    /// whether a registry entry's process is alive; None asks the table
    pub alive: Option<Alive>,
    /// who owns an entry's process; None reads the table ([lookup_in])
    pub lookup: Option<Looker>,
    /// is a VS Code window open on exactly this folder
    pub window_exact: Exact,
    /// `code -n <folder>`
    pub code: Code,
    pub now: Now,
    /// `claude --resume` in a console, for an unlisted chat no window took;
    /// None does as PowerShell does: says the window offers a terminal, and
    /// waits for nothing
    pub console: Option<Console>,
    /// the terminal a chat runs in, shown; None does as PowerShell does and
    /// only says that one has it
    pub terminal: Option<Terminal>,
    /// how long a window has to answer the open request after `code -n`
    pub answer_wait: Duration,
    /// how long a window has to claim a new chat's request after `code -n`
    pub new_wait: Duration,
    /// how long a window that claimed it has to say `opened` or `failed`
    pub new_open_wait: Duration,
}

impl ChipSeams {
    /// The machine's own, with the overlay's window titles in `window_exact`
    /// and the log folder `code`'s lines go to. No console: the overlay's
    /// open adds the real one ([resume::console]) itself, so nothing else
    /// that builds these seams ever starts one. No terminal either, for the
    /// same reason: showing one takes the foreground.
    pub fn real(window_exact: Exact, log_dir: PathBuf) -> ChipSeams {
        ChipSeams {
            procs: Arc::new(crate::sys::procs::table),
            alive: None,
            lookup: None,
            window_exact,
            code: Arc::new(move |folder| open_window(folder, &log_dir)),
            now: Arc::new(chrono::Utc::now),
            console: None,
            terminal: None,
            answer_wait: resume::ANSWER_WAIT,
            new_wait: resume::NEW_WAIT,
            new_open_wait: resume::NEW_OPEN_WAIT,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// the request is written and the head check done: `code -n` starts now,
    /// and the window can be looked for. The code is the one `Done` has when
    /// `code -n` succeeds.
    Judged(i64),
    /// the exit code of the whole open
    Done(i64),
    /// native cannot answer as PowerShell does, and wrote nothing
    Fallback(String),
}

/// `^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$`, which .NET's `$`
/// lets a final newline follow.
fn sid_ok(sid: &str) -> bool {
    let s = sid.strip_suffix('\n').unwrap_or(sid).as_bytes();
    s.len() == 36
        && s.iter().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                *c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

/// One call's working: the seams, the clock for the laps of the log line.
struct Run<'a> {
    i: &'a ChipIn,
    s: &'a ChipSeams,
    total: Mono,
    lapped: Mono,
    laps: Vec<String>,
}

impl Run<'_> {
    /// `& $lap`: the step's ms since the last one.
    fn lap(&mut self, step: &str) {
        let now = Mono::now();
        self.laps
            .push(format!("{step} {}", (now - self.lapped).as_millis()));
        self.lapped = now;
    }

    /// Whether the transcript's head says an SDK started the chat: one
    /// Claude Code never lists. Asked once, whatever the outcome.
    fn head_says(&mut self, path: Option<&Path>, memo: &mut Option<bool>) -> bool {
        let Some(path) = path else { return false };
        if let Some(v) = *memo {
            return v;
        }
        let v = head_tail(path)
            .is_some_and(|h| h.len > 0 && unlisted_why(&h.head, &h.tail) == Unlisted::Head);
        self.lap("head");
        *memo = Some(v);
        v
    }

    /// `$raise`: the chat's window brought forward, for the outcome `ok` if it
    /// was, else why not. A window holds it but none is on exactly its folder:
    /// the request alone goes, and `code -n` would open a second one. `head`
    /// is the transcript for the head check, which only an open has.
    fn raise(
        &mut self,
        held: &[i32],
        ok: Outcome,
        head: Option<&Path>,
        tell: &dyn Fn(Step),
    ) -> Outcome {
        let mut memo = None;
        let exact = held.is_empty() || {
            let e = (self.s.window_exact)(&self.i.cwd);
            self.lap("windows");
            e
        };
        let out = if !exact {
            Outcome::NotRaised
        } else {
            let pre = if ok == Outcome::Ok && self.head_says(head, &mut memo) {
                ok.unlisted()
            } else {
                ok
            };
            tell(Step::Judged(pre.code()));
            let run = (self.s.code)(&self.i.cwd);
            self.lap("code");
            match run.outcome {
                CodeOutcome::Ok => pre,
                CodeOutcome::NoCode => Outcome::NoCode,
                CodeOutcome::CodeFailed => Outcome::CodeFailed,
            }
        };
        match out {
            Outcome::NotRaised | Outcome::NoCode | Outcome::CodeFailed
                if self.head_says(head, &mut memo) =>
            {
                out.unlisted()
            }
            o => o,
        }
    }

    /// `$done`: the line in watcher.log, then the exit code. ASCII only: the
    /// id is checked, and no title goes in.
    fn end(
        &mut self,
        o: Outcome,
        old: &str,
        busy: Option<bool>,
        hosts: &[i32],
        tell: &dyn Fn(Step),
    ) {
        let busy = match busy {
            None => "unjudged",
            Some(true) => "true",
            Some(false) => "false",
        };
        let hp: Vec<String> = hosts
            .iter()
            .filter(|h| **h != 0)
            .map(i32::to_string)
            .collect();
        let hp = if hp.is_empty() {
            "none".to_string()
        } else {
            hp.join(",")
        };
        let mut laps = vec!["native".to_string()];
        laps.append(&mut self.laps);
        let line = format!(
            "show (chip) {}: {old}, busy {busy}, hosts {hp} -> {} in {} ms ({})",
            self.i.sid.get(..8).unwrap_or(&self.i.sid),
            o.word(),
            self.total.elapsed().as_millis(),
            laps.join(", ")
        );
        // a log that will not write is let go, as PowerShell's catch does
        let _ = chatq_core::log::add_log_line(
            &self.i.data.join("logs"),
            "watcher.log",
            &line,
            (self.s.now)(),
        );
        tell(Step::Done(o.code()));
    }

    /// `end` for a new chat: its own line in watcher.log, which has no chat id,
    /// busy or hosts to say, and no folder. ASCII only: the id is the request's.
    fn end_new(&mut self, o: Outcome, id: &str, tell: &dyn Fn(Step)) {
        let mut laps = vec!["native".to_string()];
        laps.append(&mut self.laps);
        let line = format!(
            "new (chip) {}: -> {} in {} ms ({})",
            id.get(..8).unwrap_or(id),
            o.word(),
            self.total.elapsed().as_millis(),
            laps.join(", ")
        );
        let _ = chatq_core::log::add_log_line(
            &self.i.data.join("logs"),
            "watcher.log",
            &line,
            (self.s.now)(),
        );
        tell(Step::Done(o.code()));
    }

    /// An unlisted chat's open that no terminal, run or window holds, whose
    /// request waits in data/open-request: a window of the extension that
    /// answers claims it ([resume]) within `answer_wait` of `code -n`. When
    /// none does, the overlay starts `claude --resume` in a console of its
    /// own, unless the chip's own judgement, made again after the wait, says
    /// something runs the chat, or a window that cannot answer is on its
    /// folder (an older extension, whose offer then stands). Each way out is
    /// one line in watcher.log.
    fn no_taker(&mut self, o: Outcome, id: &str, console: &Console, home: &Path) -> Outcome {
        let (i, s) = (self.i, self.s);
        let sid = i.sid.trim_end_matches('\n');
        let (fl, zone) = (Flavour::Desktop, Zone::Local);
        let say = |t: &str| {
            let line = format!("open (chip) {}: {t}", sid.get(..8).unwrap_or(sid));
            let _ = chatq_core::log::add_log_line(
                &i.data.join("logs"),
                "watcher.log",
                &line,
                (s.now)(),
            );
        };
        let folder = |table: &Option<Vec<Proc>>| {
            resume::folder_windows(&i.data, &i.cwd, &seams_of(s, table), zone.wall((s.now)()))
        };
        let older = |p: u32| {
            format!(
                "a window on its folder (pid {p}) runs an older extension - its offer stands, no console"
            )
        };

        // before the wait, so that the open's slot is not held for nothing
        if let Folder::Silent(p) = folder(&(s.procs)()) {
            say(&older(p));
            return o;
        }
        let wait = match o {
            Outcome::UnlistedNoCode | Outcome::UnlistedCodeFailed => {
                s.answer_wait.min(resume::NO_CODE_WAIT)
            }
            _ => s.answer_wait,
        };
        let waited = Mono::now();
        let answer = resume::wait_answer(&i.data, id, wait);
        self.lap("answer");
        let ms = waited.elapsed().as_millis();
        if let Some(a) = answer {
            say(&format!("taken by {}", a.who()));
            return o;
        }

        // the judgement again: the wait was long enough for anything
        let Ok((live, table, _)) = live_now(s, home) else {
            say("what runs it could not be read - no console");
            return o;
        };
        let queued = running_job(&i.data.join("queue"), sid, fl, zone).is_some();
        if queued || live.iter().any(|e| ieq(&e.session_id, sid)) || print_live(&live, sid) {
            let what = if queued { "a queued run" } else { "something" };
            say(&format!(
                "no window took it in {ms} ms, and {what} runs it by now - no console"
            ));
            return o;
        }
        let folder = folder(&table);
        if let Folder::Silent(p) = folder {
            say(&older(p));
            return o;
        }
        if (s.window_exact)(&i.cwd) && folder != Folder::Answers {
            say(&format!(
                "no window took it in {ms} ms, and a window on its folder runs an older extension or is still starting - its offer stands, no console"
            ));
            return o;
        }

        let me = std::process::id();
        match resume::claim(&i.data, id, sid, me, (s.now)()) {
            Ok(()) => {}
            Err(resume::Claim::Taken(a)) => {
                say(&format!(
                    "taken by {} as the console was about to start - no console",
                    a.who()
                ));
                return o;
            }
            Err(resume::Claim::Io(e)) => {
                say(&format!(
                    "no window took it in {ms} ms, and its claim was not written ({e}) - no console"
                ));
                return Outcome::UnlistedConsoleFailed;
            }
        }
        let alive = |p: u32| table.as_ref().is_none_or(|t| t.iter().any(|x| x.pid == p));
        match resume::guard(&i.data, sid, me, (s.now)(), &alive) {
            Guard::Mine => {}
            // the claim stays, so a window that comes late does nothing
            Guard::Held(child) => {
                let pid = child.map_or("starting".to_string(), |c| c.to_string());
                say(&format!(
                    "a console of the overlay's already runs it (pid {pid}) - no second one"
                ));
                return Outcome::UnlistedConsole;
            }
            Guard::Io(e) => {
                resume::unclaim(&i.data, id);
                say(&format!(
                    "no window took it in {ms} ms, and its console guard was not written ({e}) - no console"
                ));
                return Outcome::UnlistedConsoleFailed;
            }
        }

        let started = console(&Launch {
            sid,
            cwd: &i.cwd,
            title: &i.title,
            config_dir: &i.config_dir,
        });
        self.lap("console");
        match started {
            Started::Pid(p, from) => {
                resume::guard_child(&i.data, sid, me, p, (s.now)());
                say(&format!(
                    "no window took it in {ms} ms - claude --resume in a console, pid {p} (claude from {from})"
                ));
                Outcome::UnlistedConsole
            }
            failed => {
                // given back, so a later window or click can still offer
                resume::unclaim(&i.data, id);
                resume::unguard(&i.data, sid);
                let why = match failed {
                    Started::Failed(e) => format!("claude not started in a console ({e})"),
                    _ => "no claude found to start in a console".to_string(),
                };
                say(&format!("no window took it in {ms} ms, and {why}"));
                Outcome::UnlistedConsoleFailed
            }
        }
    }
}

fn is_unlisted(o: Outcome) -> bool {
    matches!(
        o,
        Outcome::Unlisted
            | Outcome::UnlistedNotRaised
            | Outcome::UnlistedNoCode
            | Outcome::UnlistedCodeFailed
    )
}

/// The Claude home: the one the overlay passes, else chatq's own.
fn home_of(i: &ChipIn) -> PathBuf {
    if i.config_dir.is_empty() {
        crate::paths::user_home().join(".claude")
    } else {
        PathBuf::from(&i.config_dir)
    }
}

/// The collectors' [Seams] for a pass over `table`: that table and the
/// seams' clock, the entry-alive seam if there is one.
fn seams_of(s: &ChipSeams, table: &Option<Vec<Proc>>) -> Seams {
    let mut seams = Seams::real();
    let (rows, now) = (table.clone(), s.now.clone());
    seams.procs = Box::new(move || rows.clone());
    seams.clock = Box::new(move || now());
    if let Some(a) = &s.alive {
        let a = a.clone();
        seams.alive = Some(Box::new(move |e| a(e)));
    }
    seams
}

/// The live sessions from the registry and the process table, as they are
/// now. The Err is a [Step::Fallback]'s reason.
type Live = (Vec<Entry>, Option<Vec<Proc>>, HashMap<u32, Proc>);

fn live_now(s: &ChipSeams, home: &Path) -> Result<Live, String> {
    let (fl, zone) = (Flavour::Desktop, Zone::Local);
    let table = (s.procs)();
    let registry = read_registry(&home.join("sessions"), &mut RegistryCache::default(), fl)
        .map_err(|e| format!("registry: {e}"))?;
    // no table is no knowledge of what works: never an empty list, which
    // would pass a terminal's chat as one nobody holds
    let map: HashMap<u32, Proc> = match (&table, &s.alive) {
        (Some(t), _) => t.iter().map(|p| (p.pid, p.clone())).collect(),
        (None, Some(_)) => HashMap::new(),
        (None, None) => return Err("process table".into()),
    };
    let seams = seams_of(s, &table);
    let live = live_sessions(
        registry,
        &map,
        zone,
        seams.alive.as_deref(),
        &seams.machine,
        fl,
    );
    Ok((live, table, map))
}

/// The open. `wrote` is set just before the request is written: until then a
/// [Step::Fallback] is safe, after it every failure is a [Step::Done], since a
/// second writer would open the chat twice.
pub fn show(i: &ChipIn, s: &ChipSeams, wrote: &AtomicBool, tell: &dyn Fn(Step)) {
    let (fl, zone) = (Flavour::Desktop, Zone::Local);
    if !i.watch_job.is_empty() {
        return show_watch(i, s, wrote, tell);
    }
    if !i.pids.is_empty() {
        return show_terminal(i, s, wrote, tell);
    }
    // the id and the folder, before anything is logged or written
    if !sid_ok(&i.sid) || i.cwd.is_empty() || !Path::new(&i.cwd).is_dir() {
        tell(Step::Done(Outcome::Bad.code()));
        return;
    }
    let mut r = Run {
        i,
        s,
        total: Mono::now(),
        lapped: Mono::now(),
        laps: Vec::new(),
    };
    let home = home_of(i);
    let found = i.transcript.clone().or_else(|| {
        // the transcript's path: the index's folders, else the project folders
        let mut paths = Paths::new("");
        paths.data = i.data.to_string_lossy().into_owned();
        let f = find_chat_transcript_path(
            &paths,
            &crate::paths::claude_home(),
            &home,
            &i.cwd,
            &i.sid,
            fl,
        );
        r.lap("find");
        f
    });
    let Some(transcript) = found else {
        // the id is no chat's: nothing was judged, so `kept`, as PowerShell says
        r.end(Outcome::Missing, "kept", None, &[], tell);
        return;
    };

    // the live sessions, from the registry alone, as the panel reads it
    let (live, table, map) = match live_now(s, &home) {
        Ok(l) => l,
        Err(e) => {
            tell(Step::Fallback(e));
            return;
        }
    };
    let seams = seams_of(s, &table);
    let env = Env {
        claude_home: home.clone(),
        ..Env::real(fl)
    };
    r.lap("live");

    let (request, lock) = (i.data.join("open-request"), i.data.join("signal.lock"));
    // a queued prompt going into it now, or any print-mode claude
    let job = running_job(&i.data.join("queue"), &i.sid, fl, zone);
    r.lap("jobs");
    if let Some(job) = job {
        // that run's live view, in the window its handover asked
        let job_id = to_ps_string(get(Some(&job), "id"));
        let rs = read_run_state_for(&i.data, &job_id, fl);
        let hp = run_hosts(rs.as_ref(), &job_id);
        let from_job = |k: &str| to_ps_string(get(Some(&job), k));
        let job_home = if i.config_dir.is_empty() {
            from_job("home")
        } else {
            i.config_dir.clone()
        };
        let name = if i.title.is_empty() {
            from_job("title")
        } else {
            i.title.clone()
        };
        let seq = get(Some(&job), "seq").cloned().unwrap_or(Value::Null);
        wrote.store(true, Ordering::SeqCst);
        write_watch(
            &request,
            &lock,
            &Watch {
                sid: &i.sid,
                cwd: &i.cwd,
                title: &name,
                home: &job_home,
                job_id: &job_id,
                seq: &seq,
                host_pids: &hp,
            },
            (s.now)(),
            zone,
            fl,
        );
        let o = r.raise(&hp, Outcome::Watch, None, tell);
        r.end(o, "held", None, &hp, tell);
        return;
    }
    if print_live(&live, &i.sid) {
        // someone's own claude -p has no live view
        r.end(Outcome::Running, "held", Some(true), &[], tell);
        return;
    }

    let by_table = |e: &Entry| lookup_in(e, &map);
    let lookup = |e: &Entry| match &s.lookup {
        Some(l) => l(e),
        None => by_table(e),
    };
    let j = judge(&live, &i.sid, Some(&transcript), &lookup, &seams, &env);
    r.lap("judge");
    // a terminal's chat gets no tab: one beside it would be a second writer
    let mut o = Outcome::Other;
    if j.old == Old::Other {
        if let Some(t) = &s.terminal {
            let pids: Vec<i32> = live
                .iter()
                .filter(|e| ieq(&e.session_id, &i.sid))
                .map(|e| e.pid)
                .collect();
            if t(&pids) {
                o = Outcome::Terminal;
            }
            r.lap("terminal");
        }
    } else {
        wrote.store(true, Ordering::SeqCst);
        let id = write_open(
            &request,
            &lock,
            &Open {
                sid: &i.sid,
                cwd: &i.cwd,
                title: &i.title,
                home: &i.config_dir,
                old: j.old,
                host_pids: &j.host_pids,
                file: Some(&transcript),
            },
            (s.now)(),
            zone,
            fl,
        );
        r.lap("request");
        let ok = if j.old == Old::Held {
            Outcome::Held
        } else {
            Outcome::Ok
        };
        o = r.raise(&j.host_pids, ok, Some(&transcript), tell);
        // a chat Claude Code never lists, no terminal or run has it: a window
        // that does not take it in time is the overlay's to answer
        if j.old == Old::None
            && j.host_pids.is_empty()
            && is_unlisted(o)
            && let Some(c) = &s.console
        {
            o = r.no_taker(o, &id, c, &home);
        }
    }
    r.end(o, j.old.word(), None, &j.host_pids, tell);
}

/// Another provider's chat's open: the terminal of the row's processes
/// brought forward. `wrote` is set first though nothing is written: a panic
/// then ends the open, as no PowerShell twin could take it over.
fn show_terminal(i: &ChipIn, s: &ChipSeams, wrote: &AtomicBool, tell: &dyn Fn(Step)) {
    let mut r = Run {
        i,
        s,
        total: Mono::now(),
        lapped: Mono::now(),
        laps: Vec::new(),
    };
    wrote.store(true, Ordering::SeqCst);
    let shown = s.terminal.as_ref().is_some_and(|t| t(&i.pids));
    r.lap("terminal");
    // 20 is what a Claude chat's terminal that is not found ends with too
    let o = if shown {
        Outcome::Terminal
    } else {
        Outcome::Other
    };
    r.end(o, "other", None, &[], tell);
}

/// The watch tab of a Codex chat's ended job, asked forward: the chip's
/// open of a row that has `watchJob`. A Codex chat has no Claude transcript,
/// so [show]'s lookup would answer `Missing`; and its job is over, so there is
/// no run to hand over from, no window asked by pid and no judging of who
/// holds it. The request is the one a running job's chip writes
/// ([write_watch]), with the job's own `seq` and home where its file says, and
/// the window on exactly the folder takes it (extension.js `checkOpenOne`).
/// `code -n` runs as [show_new]'s does, which brings that window forward.
pub fn show_watch(i: &ChipIn, s: &ChipSeams, wrote: &AtomicBool, tell: &dyn Fn(Step)) {
    let (fl, zone) = (Flavour::Desktop, Zone::Local);
    if !sid_ok(&i.sid) || i.cwd.is_empty() || !Path::new(&i.cwd).is_dir() {
        tell(Step::Done(Outcome::Bad.code()));
        return;
    }
    let mut r = Run {
        i,
        s,
        total: Mono::now(),
        lapped: Mono::now(),
        laps: Vec::new(),
    };
    let job = chatq_core::jobs::get_jobs(&i.data.join("queue"), fl, zone)
        .into_iter()
        .find(|j| ieq(&to_ps_string(get(Some(j), "id")), &i.watch_job));
    r.lap("jobs");
    let from_job = |k: &str| to_ps_string(job.as_ref().and_then(|j| get(Some(j), k)));
    let name = if i.title.is_empty() {
        from_job("title")
    } else {
        i.title.clone()
    };
    let home = if i.config_dir.is_empty() {
        from_job("home")
    } else {
        i.config_dir.clone()
    };
    let seq = job
        .as_ref()
        .and_then(|j| get(Some(j), "seq"))
        .cloned()
        .unwrap_or(Value::Null);
    wrote.store(true, Ordering::SeqCst);
    write_watch(
        &i.data.join("open-request"),
        &i.data.join("signal.lock"),
        &Watch {
            sid: &i.sid,
            cwd: &i.cwd,
            title: &name,
            home: &home,
            job_id: &i.watch_job,
            seq: &seq,
            host_pids: &[],
        },
        (s.now)(),
        zone,
        fl,
    );
    r.lap("request");
    // `Ok`, not `Watch`: 16 says a queued prompt is running, and this job is
    // over; 0 also takes the row's unread dot, as a Claude tab's open does
    let o = r.raise(&[], Outcome::Ok, None, tell);
    r.end(o, "ended", None, &[], tell);
}

/// A new, empty chat tab in the window on `i.cwd` (extension.js
/// `checkNewChat`); PowerShell has no twin of it. `i.sid` is empty and
/// `i.title` unused. `wrote` is set just before the request is written, as in
/// [show]. `code -n` runs whether or not a window is on the folder, since it
/// brings that window forward or opens one, and the extension's own folder
/// rule decides which window takes the request. Then the window's claim is
/// waited for, and after it the window's word on the tab. With no claim in
/// time the overlay gives up on the request, so that a window that starts late
/// opens no stray tab; a window that claimed in that very moment is followed.
pub fn show_new(i: &ChipIn, s: &ChipSeams, wrote: &AtomicBool, tell: &dyn Fn(Step)) {
    let (fl, zone) = (Flavour::Desktop, Zone::Local);
    if i.cwd.is_empty() || !Path::new(&i.cwd).is_dir() {
        tell(Step::Done(Outcome::Bad.code()));
        return;
    }
    let mut r = Run {
        i,
        s,
        total: Mono::now(),
        lapped: Mono::now(),
        laps: Vec::new(),
    };
    wrote.store(true, Ordering::SeqCst);
    let id = write_new(
        &i.data.join("open-request"),
        &i.data.join("signal.lock"),
        &NewChat { cwd: &i.cwd },
        (s.now)(),
        zone,
        fl,
    );
    r.lap("write");
    // no held window to ask about: `window_exact` is skipped, `code -n` runs
    let ran = r.raise(&[], Outcome::Ok, None, tell);
    // with no `code` only a window already open can claim, and it polls
    // within about 2 s
    let no_code = matches!(ran, Outcome::NoCode | Outcome::CodeFailed);
    let wait = if no_code {
        s.new_wait.min(resume::NO_CODE_WAIT)
    } else {
        s.new_wait
    };
    let mut taken = resume::wait_answer(&i.data, &id, wait).is_some();
    if !taken {
        taken = matches!(
            resume::give_up(&i.data, &id, std::process::id(), (s.now)()),
            Err(resume::Claim::Taken(a)) if a.by == resume::By::Window
        );
    }
    let o = if taken {
        match resume::wait_opened(&i.data, &id, s.new_open_wait).as_deref() {
            Some("opened") => Outcome::Ok,
            _ => Outcome::NoTab,
        }
    } else if no_code {
        ran
    } else {
        Outcome::NoTaker
    };
    r.lap("answer");
    r.end_new(o, &id, tell);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text;
    use serde_json::json;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::Mutex;

    #[test]
    fn exit_codes_and_words() {
        use Outcome::*;
        let all = [
            (Ok, 0, "ok"),
            (Held, 10, "held"),
            (Running, 15, "running"),
            (Watch, 16, "watch"),
            (Other, 20, "other"),
            (Unlisted, 21, "unlisted"),
            (NotRaised, 25, "not-raised"),
            (UnlistedNotRaised, 26, "unlisted-not-raised"),
            (Missing, 30, "missing"),
            (NoCode, 40, "no-code"),
            (CodeFailed, 41, "code-failed"),
            (UnlistedNoCode, 42, "unlisted-no-code"),
            (UnlistedCodeFailed, 43, "unlisted-code-failed"),
            (UnlistedConsole, 22, "unlisted-console"),
            (UnlistedConsoleFailed, 23, "unlisted-console-failed"),
            (NoTaker, 24, "no-taker"),
            (NoTab, 27, "no-tab"),
            (Terminal, 28, "terminal"),
            (Bad, 50, "bad"),
        ];
        for (o, c, w) in all {
            assert_eq!((o.code(), o.word()), (c, w));
            assert!(w.is_ascii());
        }
    }

    #[test]
    fn the_head_check_promotes_what_it_does_in_powershell() {
        use Outcome::*;
        assert_eq!(Ok.unlisted(), Unlisted);
        assert_eq!(NotRaised.unlisted(), UnlistedNotRaised);
        assert_eq!(NoCode.unlisted(), UnlistedNoCode);
        assert_eq!(CodeFailed.unlisted(), UnlistedCodeFailed);
        // held, a watch and the rest are left as they are
        for o in [
            Held,
            Running,
            Watch,
            Other,
            Missing,
            Bad,
            Unlisted,
            UnlistedConsole,
            UnlistedConsoleFailed,
            NoTaker,
            NoTab,
            Terminal,
        ] {
            assert_eq!(o.unlisted(), o);
        }
    }

    #[test]
    fn an_id_is_eight_four_four_four_twelve_hex() {
        assert!(sid_ok("aaaaaaaa-0000-4000-8000-000000000001"));
        assert!(sid_ok("AAAAAAAA-0000-4000-8000-00000000000F"));
        // .NET's `$` lets one newline follow
        assert!(sid_ok("aaaaaaaa-0000-4000-8000-000000000001\n"));
        assert!(!sid_ok("aaaaaaaa-0000-4000-8000-000000000001\n\n"));
        assert!(!sid_ok("aaaaaaaa-0000-4000-8000-00000000000g"));
        assert!(!sid_ok("aaaaaaaa00004000800000000000000001"));
        assert!(!sid_ok(""));
    }

    const SID: &str = "aaaaaaaa-0000-4000-8000-000000000001";

    /// A scratch data folder beside the test binary, under the target dir
    /// (CARGO_TARGET_TMPDIR is set for integration tests only), with a
    /// transcript for [SID] under its Claude home and a folder to open.
    fn rig(name: &str) -> ChipIn {
        let d = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("tmp")
            .join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("home").join("projects").join("p")).unwrap();
        std::fs::create_dir_all(d.join("cwd")).unwrap();
        std::fs::write(
            d.join("home")
                .join("projects")
                .join("p")
                .join(format!("{SID}.jsonl")),
            "{\"type\":\"user\"}\n",
        )
        .unwrap();
        ChipIn {
            sid: SID.into(),
            cwd: d.join("cwd").to_string_lossy().into_owned(),
            title: "a chat".into(),
            config_dir: d.join("home").to_string_lossy().into_owned(),
            data: d,
            watch_job: String::new(),
            pids: Vec::new(),
            transcript: None,
        }
    }

    fn seams(code: impl Fn(&str) -> CodeRun + Send + Sync + 'static) -> ChipSeams {
        ChipSeams {
            procs: Arc::new(|| Some(Vec::new())),
            alive: Some(Arc::new(|_| true)),
            lookup: None,
            window_exact: Arc::new(|_| true),
            code: Arc::new(code),
            now: Arc::new(chrono::Utc::now),
            console: None,
            terminal: None,
            answer_wait: Duration::ZERO,
            new_wait: Duration::ZERO,
            new_open_wait: Duration::ZERO,
        }
    }

    fn ran(outcome: CodeOutcome) -> CodeRun {
        CodeRun {
            outcome,
            slow: false,
        }
    }

    /// What the overlay's thread does with a panic: a Fallback while nothing
    /// is written, else the open ends.
    fn run(i: &ChipIn, s: &ChipSeams) -> (Vec<Step>, bool) {
        let wrote = AtomicBool::new(false);
        let steps = Mutex::new(Vec::new());
        let tell = |st: Step| steps.lock().unwrap().push(st);
        if catch_unwind(AssertUnwindSafe(|| show(i, s, &wrote, &tell))).is_err() {
            tell(if wrote.load(Ordering::SeqCst) {
                Step::Done(1)
            } else {
                Step::Fallback("panic".into())
            });
        }
        (steps.into_inner().unwrap(), wrote.load(Ordering::SeqCst))
    }

    #[test]
    fn a_panic_before_the_write_is_a_fallback_with_nothing_written() {
        let i = rig("chip-panic-before");
        let mut s = seams(|_| ran(CodeOutcome::Ok));
        s.procs = Arc::new(|| panic!("the table"));
        let (steps, wrote) = run(&i, &s);
        assert_eq!(steps, [Step::Fallback("panic".into())]);
        assert!(!wrote);
        assert!(!i.data.join("open-request").exists());
    }

    #[test]
    fn a_panic_after_the_write_ends_the_open_and_writes_no_second_request() {
        let i = rig("chip-panic-after");
        let s = seams(|_| panic!("code"));
        let (steps, wrote) = run(&i, &s);
        assert!(wrote);
        // the head check and the judging done, then the code seam fell over
        assert_eq!(steps, [Step::Judged(0), Step::Done(1)]);
        let text = std::fs::read_to_string(i.data.join("open-request")).unwrap();
        assert_eq!(text.matches("\"kind\":\"open\"").count(), 1, "{text}");
        assert!(!text.contains("earlier"), "{text}");
    }

    #[test]
    fn an_unlisted_head_is_judged_21_before_code_runs_and_ends_21() {
        let i = rig("chip-unlisted");
        std::fs::write(
            i.data
                .join("home")
                .join("projects")
                .join("p")
                .join(format!("{SID}.jsonl")),
            "{\"type\":\"user\",\"entrypoint\":\"sdk-cli\"}\n",
        )
        .unwrap();
        let (steps, _) = run(&i, &seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(steps, [Step::Judged(21), Step::Done(21)]);
        let (steps, _) = run(&i, &seams(|_| ran(CodeOutcome::NoCode)));
        assert_eq!(steps, [Step::Judged(21), Step::Done(42)]);
    }

    const SID2: &str = "bbbbbbbb-0000-4000-8000-000000000002";

    #[test]
    fn a_terminals_chat_has_its_terminal_shown_and_is_never_asked_of_a_window() {
        let i = rig("chip-terminal");
        let sessions = i.data.join("home").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        for (pid, sid) in [(41, SID), (42, SID2)] {
            std::fs::write(
                sessions.join(format!("{pid}.json")),
                format!(
                    r#"{{"pid":{pid},"sessionId":"{sid}","cwd":"C:/w","status":"idle","kind":"interactive","entrypoint":"cli"}}"#
                ),
            )
            .unwrap();
        }
        let mut s = seams(|_| panic!("code"));
        s.lookup = Some(Arc::new(|_| Lookup {
            gone: false,
            child_start: None,
            parent: None,
        }));
        // no seam: as PowerShell says it
        assert_eq!(run(&i, &s), (vec![Step::Done(20)], false));
        let asked = Arc::new(Mutex::new(Vec::new()));
        for (found, code) in [(true, 28), (false, 20)] {
            let a = asked.clone();
            s.terminal = Some(Arc::new(move |pids: &[i32]| {
                a.lock().unwrap().push(pids.to_vec());
                found
            }));
            assert_eq!(run(&i, &s), (vec![Step::Done(code)], false));
        }
        // this chat's process alone
        assert_eq!(*asked.lock().unwrap(), [[41], [41]]);
        assert!(!i.data.join("open-request").exists());
    }

    /// A Copilot CLI row has no Claude transcript (SID2 has none): its own
    /// pids' terminal is shown, and one not found is 20, never 30.
    #[test]
    fn a_rows_own_pids_have_their_terminal_shown_without_a_transcript() {
        let mut i = rig("chip-pids");
        i.sid = SID2.into();
        i.pids = vec![51, 52];
        let mut s = seams(|_| panic!("code"));
        let asked = Arc::new(Mutex::new(Vec::new()));
        for (found, code) in [(true, 28), (false, 20)] {
            let a = asked.clone();
            s.terminal = Some(Arc::new(move |pids: &[i32]| {
                a.lock().unwrap().push(pids.to_vec());
                found
            }));
            assert_eq!(run(&i, &s).0, vec![Step::Done(code)]);
        }
        assert_eq!(*asked.lock().unwrap(), [[51, 52], [51, 52]]);
        assert!(!i.data.join("open-request").exists());
    }

    #[test]
    fn a_chat_with_no_transcript_is_answered_30_and_logged_with_nothing_written() {
        let mut i = rig("chip-missing");
        i.sid = SID2.into();
        let (steps, wrote) = run(&i, &seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(steps, [Step::Done(30)]);
        assert!(!wrote);
        assert!(!i.data.join("open-request").exists());
        // PowerShell's `$done 'missing'`: nothing judged, so `kept` and `unjudged`
        let log = std::fs::read_to_string(i.data.join("logs").join("watcher.log")).unwrap();
        assert!(log.is_ascii(), "{log}");
        assert!(
            log.contains("show (chip) bbbbbbbb: kept, busy unjudged, hosts none -> missing in "),
            "{log}"
        );
        assert!(log.contains("(native, find "), "{log}");
        assert!(!log.contains(", live "), "{log}");
    }

    /// A Codex chat's watch row: no Claude transcript is looked for (SID2 has
    /// none, and `show` answers 30 to that), the same watch request a running
    /// job's chip writes goes out for the row's job - with that job's own
    /// seq - and the open ends 0, with `code -n` run for the folder.
    #[test]
    fn a_watch_job_is_asked_forward_without_a_transcript() {
        let mut i = rig("chip-watch-job");
        i.sid = SID2.into();
        i.watch_job = "wd1".into();
        i.title = "Codex job title".into();
        let queue = i.data.join("queue");
        std::fs::create_dir_all(&queue).unwrap();
        std::fs::write(
            queue.join("wd1.json"),
            format!(
                "{{\"id\":\"wd1\",\"seq\":7,\"provider\":\"codex\",\"state\":\"done\",\"sessionId\":\"{SID2}\",\"title\":\"from the file\"}}"
            ),
        )
        .unwrap();
        let (steps, wrote) = run(&i, &seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(steps, [Step::Judged(0), Step::Done(0)]);
        assert!(wrote);
        let req: Value =
            serde_json::from_str(&std::fs::read_to_string(i.data.join("open-request")).unwrap())
                .unwrap();
        assert_eq!(req["kind"], "watch");
        assert_eq!(req["sessionId"], SID2);
        assert_eq!(req["jobId"], "wd1");
        assert_eq!(req["seq"], 7);
        assert_eq!(req["cwd"], i.cwd.as_str());
        assert_eq!(req["title"], "Codex job title");
        assert_eq!(req["hostPids"], json!([]));
        let log = std::fs::read_to_string(i.data.join("logs").join("watcher.log")).unwrap();
        assert!(
            log.contains("show (chip) bbbbbbbb: ended, busy unjudged, hosts none -> ok in "),
            "{log}"
        );
    }

    /// No job file: the request still goes, with a null seq and the row's own
    /// title and home.
    #[test]
    fn a_watch_job_with_no_file_still_goes_and_a_bad_folder_does_not() {
        let mut i = rig("chip-watch-nofile");
        i.sid = SID2.into();
        i.watch_job = "gone1".into();
        let (steps, _) = run(&i, &seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(steps, [Step::Judged(0), Step::Done(0)]);
        let req: Value =
            serde_json::from_str(&std::fs::read_to_string(i.data.join("open-request")).unwrap())
                .unwrap();
        assert_eq!(req["jobId"], "gone1");
        assert_eq!(req["seq"], Value::Null);
        assert_eq!(req["title"], "a chat");
        let _ = std::fs::remove_file(i.data.join("open-request"));
        // the folder gone: 50, nothing written
        i.cwd = i.data.join("not-there").to_string_lossy().into_owned();
        let (steps, wrote) = run(&i, &seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(steps, [Step::Done(50)]);
        assert!(!wrote && !i.data.join("open-request").exists());
        // a code that fails ends 41, as any open's
        i.cwd = i.data.join("cwd").to_string_lossy().into_owned();
        let (steps, _) = run(&i, &seams(|_| ran(CodeOutcome::CodeFailed)));
        assert_eq!(steps, [Step::Judged(0), Step::Done(41)]);
    }

    /// The index's rows as the index reader takes them: (provider, path, id, group).
    fn index(i: &ChipIn, rows: &[(&str, &Path, &str, &str)]) {
        let mut csv = String::from(
            "\"Provider\",\"Path\",\"Size\",\"Mtime\",\"Id\",\"Title\",\"Titled\",\"Group\",\"Hidden\",\"When\",\"First\",\"Last\",\"Cwd\",\"NoCwd\"\r\n",
        );
        for (provider, path, id, group) in rows {
            csv.push_str(&format!(
                "\"{provider}\",\"{}\",\"1\",\"1\",\"{id}\",\"t\",\"t\",\"{group}\",\"False\",\"\",\"\",\"\",\"\",\"False\"\r\n",
                path.display()
            ));
        }
        std::fs::write(i.data.join("chat-index.csv"), csv).unwrap();
    }

    /// A transcript for [SID2] in `dir`, which `rig` made none of.
    fn put(dir: &Path) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let f = dir.join(format!("{SID2}.jsonl"));
        std::fs::write(&f, "{\"type\":\"user\"}\n").unwrap();
        f
    }

    #[test]
    fn a_renamed_project_is_found_by_the_folder_the_index_names() {
        // the transcript is in a folder beside no project folder of the home,
        // so only the index leg can find it
        let mut i = rig("chip-index-only");
        i.sid = SID2.into();
        let old = i.data.join("was-here");
        let f = put(&old);
        index(
            &i,
            &[("claude", &f, SID2, &text::slug_in(&i.cwd, Flavour::Desktop))],
        );
        let (steps, wrote) = run(&i, &seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(steps, [Step::Judged(0), Step::Done(0)]);
        assert!(wrote);
        let req = std::fs::read_to_string(i.data.join("open-request")).unwrap();
        assert!(req.contains("was-here"), "{req}");
        assert!(req.contains(&format!("{SID2}.jsonl")), "{req}");
    }

    #[test]
    fn the_index_names_the_folder_that_holds_it_before_another_that_does_too() {
        // the same id in two folders of the home: the scan would take the
        // first one listed, the index's own is the one this project uses
        let mut i = rig("chip-index-first");
        i.sid = SID2.into();
        let projects = i.data.join("home").join("projects");
        put(&projects.join("aa-other"));
        let f = put(&projects.join("zz-mine"));
        index(
            &i,
            &[("claude", &f, SID2, &text::slug_in(&i.cwd, Flavour::Desktop))],
        );
        let (steps, _) = run(&i, &seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(steps, [Step::Judged(0), Step::Done(0)]);
        let req = std::fs::read_to_string(i.data.join("open-request")).unwrap();
        assert!(req.contains("zz-mine"), "{req}");
        assert!(!req.contains("aa-other"), "{req}");
    }

    #[test]
    fn another_projects_row_is_no_folder_to_look_in_while_this_one_has_rows() {
        let mut i = rig("chip-index-scope");
        i.sid = SID2.into();
        let f = put(&i.data.join("elsewhere"));
        let mine = i.data.join("mine").join("x.jsonl");
        index(
            &i,
            &[
                ("claude", &f, SID2, "C--another-project"),
                (
                    "claude",
                    &mine,
                    "x",
                    &text::slug_in(&i.cwd, Flavour::Desktop),
                ),
            ],
        );
        let (steps, wrote) = run(&i, &seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(steps, [Step::Done(30)]);
        assert!(!wrote);
        // with no row of this project at all, every row is used instead
        index(&i, &[("claude", &f, SID2, "C--another-project")]);
        let (steps, _) = run(&i, &seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(steps, [Step::Judged(0), Step::Done(0)]);
    }

    #[test]
    fn a_bad_id_or_folder_is_answered_50_and_not_logged() {
        let mut i = rig("chip-bad");
        i.sid = "nope".into();
        let (steps, _) = run(&i, &seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(steps, [Step::Done(50)]);
        let mut i = rig("chip-bad-folder");
        i.cwd = i.data.join("not-there").to_string_lossy().into_owned();
        let (steps, _) = run(&i, &seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(steps, [Step::Done(50)]);
        assert!(!i.data.join("logs").exists());
    }

    #[test]
    fn the_log_line_is_ascii_and_says_native() {
        let i = rig("chip-log");
        let (steps, _) = run(&i, &seams(|_| ran(CodeOutcome::Ok)));
        assert_eq!(steps, [Step::Judged(0), Step::Done(0)]);
        let log = std::fs::read_to_string(i.data.join("logs").join("watcher.log")).unwrap();
        assert!(log.is_ascii(), "{log}");
        assert!(
            log.contains("show (chip) aaaaaaaa: none, busy unjudged, hosts none -> ok in "),
            "{log}"
        );
        assert!(log.contains("(native, find "), "{log}");
        assert!(log.contains(", head "), "{log}");
        assert!(log.contains(", code "), "{log}");
    }

    // ---------------------------------------------------- the console

    /// [rig] with a head that says an SDK started the chat.
    fn unlisted(name: &str) -> ChipIn {
        let i = rig(name);
        std::fs::write(
            i.data
                .join("home")
                .join("projects")
                .join("p")
                .join(format!("{SID}.jsonl")),
            "{\"type\":\"user\",\"entrypoint\":\"sdk-cli\"}\n",
        )
        .unwrap();
        i
    }

    /// What the console seam was asked: (id, folder, Claude home).
    type Calls = Arc<Mutex<Vec<(String, String, String)>>>;

    /// A console that records its launches and answers `st`.
    fn recording(calls: &Calls, st: Started) -> Option<Console> {
        let calls = calls.clone();
        Some(Arc::new(move |l: &Launch<'_>| {
            calls
                .lock()
                .unwrap()
                .push((l.sid.into(), l.cwd.into(), l.config_dir.into()));
            st.clone()
        }))
    }

    /// Seams for an unlisted chat with no window on its folder, whose
    /// answer is waited for `ms` ms.
    fn consoling(calls: &Calls, st: Started, ms: u64) -> ChipSeams {
        let mut s = seams(|_| ran(CodeOutcome::Ok));
        s.window_exact = Arc::new(|_| false);
        s.console = recording(calls, st);
        s.answer_wait = Duration::from_millis(ms);
        s
    }

    fn log_of(i: &ChipIn) -> String {
        let log = std::fs::read_to_string(i.data.join("logs").join("watcher.log")).unwrap();
        assert!(log.is_ascii(), "{log}");
        log
    }

    fn request_id(i: &ChipIn) -> String {
        let t = std::fs::read_to_string(i.data.join("open-request")).unwrap();
        let v: Value = serde_json::from_str(&t).unwrap();
        v["id"].as_str().unwrap().to_string()
    }

    /// Calls `then` with the open request's id once it is written.
    fn when_requested(
        data: &Path,
        then: impl FnOnce(&str) + Send + 'static,
    ) -> std::thread::JoinHandle<()> {
        let req = data.join("open-request");
        std::thread::spawn(move || {
            for _ in 0..1000 {
                if let Ok(t) = std::fs::read_to_string(&req)
                    && let Ok(v) = serde_json::from_str::<Value>(&t)
                {
                    return then(v["id"].as_str().unwrap());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        })
    }

    fn host_file(i: &ChipIn, pid: u32, body: Value) {
        let d = i.data.join("open-tabs");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(format!("{pid}.json")), body.to_string()).unwrap();
    }

    fn with_host(s: &mut ChipSeams, pid: u32) {
        s.procs = Arc::new(move || {
            Some(vec![Proc {
                pid,
                ..Default::default()
            }])
        });
    }

    #[test]
    fn no_window_answers_starts_a_console_and_ends_22() {
        let i = unlisted("chip-console-22");
        let calls = Calls::default();
        let s = consoling(&calls, Started::Pid(4242, "PATH"), 200);
        let (steps, _) = run(&i, &s);
        assert_eq!(steps, [Step::Judged(21), Step::Done(22)]);
        assert_eq!(
            *calls.lock().unwrap(),
            [(SID.to_string(), i.cwd.clone(), i.config_dir.clone())]
        );
        // the overlay's claim, and the guard with the console's pid
        let a = resume::read_answer(&i.data, &request_id(&i)).unwrap();
        assert_eq!(
            (a.by, a.pid),
            (resume::By::Overlay, Some(std::process::id()))
        );
        let g = std::fs::read_to_string(i.data.join("open-console").join(format!("{SID}.json")))
            .unwrap();
        assert!(g.contains("\"child\":4242"), "{g}");
        let log = log_of(&i);
        assert!(
            log.contains("claude --resume in a console, pid 4242 (claude from PATH)"),
            "{log}"
        );
        assert!(log.contains("-> unlisted-console in "), "{log}");
        assert!(
            log.contains(", answer ") && log.contains(", console "),
            "{log}"
        );
    }

    #[test]
    fn a_windows_answer_in_the_wait_ends_21_with_no_console() {
        let i = unlisted("chip-console-answered");
        let calls = Calls::default();
        let s = consoling(&calls, Started::Pid(4242, "PATH"), 8_000);
        let data = i.data.clone();
        let h = when_requested(&i.data, move |id| {
            let dir = data.join("open-answer");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join(format!("{id}.json")),
                format!(
                    "{{\"v\":1,\"id\":\"{id}\",\"sessionId\":\"{SID}\",\"by\":\"window\",\"pid\":4100,\"what\":\"taken\",\"at\":\"x\"}}"
                ),
            )
            .unwrap();
        });
        let t = Mono::now();
        let (steps, _) = run(&i, &s);
        h.join().unwrap();
        assert_eq!(steps, [Step::Judged(21), Step::Done(21)]);
        assert!(t.elapsed() < Duration::from_secs(6), "{:?}", t.elapsed());
        assert!(calls.lock().unwrap().is_empty());
        assert!(log_of(&i).contains("taken by window 4100"));
        assert!(!i.data.join("open-console").exists());
    }

    #[test]
    fn an_older_extensions_window_gets_no_console_and_no_wait() {
        let i = unlisted("chip-console-older");
        host_file(&i, 4100, json!({ "v": 1, "pid": 4100, "folders": [i.cwd] }));
        let calls = Calls::default();
        let mut s = consoling(&calls, Started::Pid(4242, "PATH"), 8_000);
        with_host(&mut s, 4100);
        let t = Mono::now();
        let (steps, _) = run(&i, &s);
        assert_eq!(steps, [Step::Judged(21), Step::Done(21)]);
        assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
        assert!(calls.lock().unwrap().is_empty());
        let log = log_of(&i);
        assert!(log.contains("older extension"), "{log}");
        assert!(log.contains("(pid 4100)"), "{log}");
    }

    #[test]
    fn a_window_by_title_alone_gets_no_console() {
        let i = unlisted("chip-console-title");
        let calls = Calls::default();
        let mut s = consoling(&calls, Started::Pid(4242, "PATH"), 100);
        s.window_exact = Arc::new(|_| true);
        let (steps, _) = run(&i, &s);
        assert_eq!(steps, [Step::Judged(21), Step::Done(21)]);
        assert!(calls.lock().unwrap().is_empty());
        let log = log_of(&i);
        assert!(
            log.contains("older extension or is still starting"),
            "{log}"
        );
    }

    #[test]
    fn a_window_that_answers_but_did_not_is_no_bar() {
        let i = unlisted("chip-console-answers");
        // another spelling of the folder: upper case, a trailing separator
        let spelt = format!("{}\\", i.cwd.to_uppercase());
        host_file(
            &i,
            4100,
            json!({ "v": 1, "pid": 4100, "answers": 1, "folders": [spelt] }),
        );
        let calls = Calls::default();
        let mut s = consoling(&calls, Started::Pid(4242, "PATH"), 100);
        s.window_exact = Arc::new(|_| true);
        with_host(&mut s, 4100);
        let (steps, _) = run(&i, &s);
        assert_eq!(steps, [Step::Judged(21), Step::Done(22)]);
        assert_eq!(calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn something_running_it_by_the_end_of_the_wait_gets_no_console() {
        let i = unlisted("chip-console-runs");
        let calls = Calls::default();
        let s = consoling(&calls, Started::Pid(4242, "PATH"), 600);
        let sessions = i.data.join("home").join("sessions");
        let cwd = i.cwd.clone();
        let h = when_requested(&i.data, move |_| {
            std::fs::create_dir_all(&sessions).unwrap();
            std::fs::write(
                sessions.join("777.json"),
                json!({ "pid": 777, "sessionId": SID, "cwd": cwd, "status": "idle", "kind": "interactive", "entrypoint": "cli" })
                    .to_string(),
            )
            .unwrap();
        });
        let (steps, _) = run(&i, &s);
        h.join().unwrap();
        assert_eq!(steps, [Step::Judged(21), Step::Done(21)]);
        assert!(calls.lock().unwrap().is_empty());
        let log = log_of(&i);
        assert!(log.contains("runs it by now - no console"), "{log}");
        // no claim, no guard: nothing was taken
        assert!(!i.data.join("open-console").exists());
    }

    #[test]
    fn a_console_that_will_not_start_is_23_and_leaves_no_claim_or_guard() {
        for (n, st, said) in [
            (
                0,
                Started::NoClaude,
                "no claude found to start in a console",
            ),
            (
                1,
                Started::Failed("error 2".into()),
                "claude not started in a console (error 2)",
            ),
        ] {
            let i = unlisted(&format!("chip-console-fails-{n}"));
            let calls = Calls::default();
            let s = consoling(&calls, st, 100);
            let (steps, _) = run(&i, &s);
            assert_eq!(steps, [Step::Judged(21), Step::Done(23)]);
            assert_eq!(calls.lock().unwrap().len(), 1);
            assert_eq!(resume::read_answer(&i.data, &request_id(&i)), None);
            assert!(
                !i.data
                    .join("open-console")
                    .join(format!("{SID}.json"))
                    .exists()
            );
            let log = log_of(&i);
            assert!(log.contains(said), "{log}");
            assert!(log.contains("-> unlisted-console-failed in "), "{log}");
        }
    }

    #[test]
    fn a_second_click_while_the_first_consoles_claude_has_not_registered_starts_none() {
        let i = unlisted("chip-console-twice");
        let dir = i.data.join("open-console");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{SID}.json")),
            json!({
                "v": 1, "sessionId": SID, "overlay": 1, "child": 5151,
                "at": chatq_core::time::stamp_in(chrono::Utc::now(), Zone::Local)
            })
            .to_string(),
        )
        .unwrap();
        let calls = Calls::default();
        let mut s = consoling(&calls, Started::Pid(4242, "PATH"), 100);
        with_host(&mut s, 5151);
        let (steps, _) = run(&i, &s);
        assert_eq!(steps, [Step::Judged(21), Step::Done(22)]);
        assert!(calls.lock().unwrap().is_empty());
        let log = log_of(&i);
        assert!(log.contains("already runs it (pid 5151)"), "{log}");
    }

    #[test]
    fn console_none_waits_for_nothing() {
        let i = unlisted("chip-console-none");
        let mut s = seams(|_| ran(CodeOutcome::Ok));
        s.window_exact = Arc::new(|_| false);
        s.answer_wait = Duration::from_secs(30);
        let t = Mono::now();
        let (steps, _) = run(&i, &s);
        assert_eq!(steps, [Step::Judged(21), Step::Done(21)]);
        assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
        assert!(!i.data.join("open-answer").exists());
        assert!(!i.data.join("open-console").exists());
        assert!(!log_of(&i).contains("open (chip)"));
    }

    #[test]
    fn no_code_starts_a_console_after_the_short_wait() {
        let i = unlisted("chip-console-nocode");
        let calls = Calls::default();
        let mut s = consoling(&calls, Started::Pid(4242, "PATH"), 10_000);
        s.code = Arc::new(|_| ran(CodeOutcome::NoCode));
        let (steps, _) = run(&i, &s);
        assert_eq!(steps, [Step::Judged(21), Step::Done(22)]);
        assert_eq!(calls.lock().unwrap().len(), 1);
        let log = log_of(&i);
        let ms: u64 = log
            .split(", answer ")
            .nth(1)
            .and_then(|t| t.split([',', ')']).next())
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("{log}"));
        assert!((2_900..5_000).contains(&ms), "{ms} ms: {log}");
    }

    #[test]
    fn a_held_chat_never_waits() {
        let i = unlisted("chip-console-held");
        let sessions = i.data.join("home").join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::write(
            sessions.join("777.json"),
            json!({ "pid": 777, "sessionId": SID, "cwd": i.cwd, "status": "busy", "kind": "interactive", "entrypoint": "claude-vscode" })
                .to_string(),
        )
        .unwrap();
        let calls = Calls::default();
        let mut s = consoling(&calls, Started::Pid(4242, "PATH"), 10_000);
        s.window_exact = Arc::new(|_| true);
        s.lookup = Some(Arc::new(|_| crate::judge::Lookup {
            gone: false,
            child_start: Some(200),
            parent: Some(crate::judge::Parent {
                pid: 13,
                name: "Code".into(),
                start: Some(100),
            }),
        }));
        let t = Mono::now();
        let (steps, _) = run(&i, &s);
        assert_eq!(steps, [Step::Judged(10), Step::Done(10)]);
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
        assert!(calls.lock().unwrap().is_empty());
        assert!(!i.data.join("open-answer").exists());
    }

    // ------------------------------------------------------- a new chat

    /// [run] for [show_new].
    fn run_new(i: &ChipIn, s: &ChipSeams) -> (Vec<Step>, bool) {
        let wrote = AtomicBool::new(false);
        let steps = Mutex::new(Vec::new());
        let tell = |st: Step| steps.lock().unwrap().push(st);
        if catch_unwind(AssertUnwindSafe(|| show_new(i, s, &wrote, &tell))).is_err() {
            tell(if wrote.load(Ordering::SeqCst) {
                Step::Done(1)
            } else {
                Step::Fallback("panic".into())
            });
        }
        (steps.into_inner().unwrap(), wrote.load(Ordering::SeqCst))
    }

    /// A window's answer to request `id`, with `what` as given.
    fn answer(data: &Path, id: &str, what: &str) {
        let dir = data.join("open-answer");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(format!("{id}.json")),
            format!(
                "{{\"v\":1,\"id\":\"{id}\",\"by\":\"window\",\"pid\":4100,\"what\":\"{what}\",\"at\":\"x\"}}"
            ),
        )
        .unwrap();
    }

    /// [seams] with a window's claim and tab waited for `claim_ms` and
    /// `open_ms` ms.
    fn waiting(claim_ms: u64, open_ms: u64) -> ChipSeams {
        let mut s = seams(|_| ran(CodeOutcome::Ok));
        s.new_wait = Duration::from_millis(claim_ms);
        s.new_open_wait = Duration::from_millis(open_ms);
        s
    }

    #[test]
    fn a_new_chat_in_a_folder_that_is_gone_is_50_and_writes_nothing() {
        let mut i = rig("chip-new-bad");
        i.cwd = i.data.join("not-there").to_string_lossy().into_owned();
        let (steps, wrote) = run_new(&i, &waiting(0, 0));
        assert_eq!(steps, [Step::Done(50)]);
        assert!(!wrote);
        assert!(!i.data.join("open-request").exists());
        assert!(!i.data.join("logs").exists());
        i.cwd = String::new();
        assert_eq!(run_new(&i, &waiting(0, 0)).0, [Step::Done(50)]);
    }

    #[test]
    fn a_new_chat_a_window_opened_is_judged_0_and_ends_0() {
        let i = rig("chip-new-opened");
        let s = waiting(8_000, 4_000);
        let data = i.data.clone();
        let h = when_requested(&i.data, move |id| {
            // the claim, then the tab: the window rewrites the file in place
            answer(&data, id, "taken");
            std::thread::sleep(Duration::from_millis(300));
            answer(&data, id, "opened");
        });
        let (steps, wrote) = run_new(&i, &s);
        h.join().unwrap();
        assert_eq!(steps, [Step::Judged(0), Step::Done(0)]);
        assert!(wrote);
        // the request is a new chat's: no chat id, no title
        let t = std::fs::read_to_string(i.data.join("open-request")).unwrap();
        let v: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(v["kind"], "newchat");
        assert_eq!(v["cwd"].as_str(), Some(i.cwd.as_str()));
        assert!(v.get("sessionId").is_none(), "{t}");
        assert!(log_of(&i).contains("-> ok in "));
    }

    #[test]
    fn a_window_that_failed_or_never_said_is_27() {
        for (n, what, open_ms) in [(0, "failed", 2_000), (1, "taken", 300)] {
            let i = rig(&format!("chip-new-notab-{n}"));
            let data = i.data.clone();
            let h = when_requested(&i.data, move |id| answer(&data, id, what));
            let (steps, _) = run_new(&i, &waiting(8_000, open_ms));
            h.join().unwrap();
            assert_eq!(steps, [Step::Judged(0), Step::Done(27)], "{what}");
            assert!(log_of(&i).contains("-> no-tab in "));
        }
    }

    #[test]
    fn no_answer_is_24_and_the_overlay_leaves_a_given_up_claim() {
        let i = rig("chip-new-no-taker");
        let (steps, wrote) = run_new(&i, &waiting(100, 0));
        assert_eq!(steps, [Step::Judged(0), Step::Done(24)]);
        assert!(wrote);
        let id = request_id(&i);
        let a = resume::read_answer(&i.data, &id).unwrap();
        assert_eq!(
            (a.by, a.pid),
            (resume::By::Overlay, Some(std::process::id()))
        );
        assert_eq!(resume::what_of(&i.data, &id).as_deref(), Some("given-up"));
        assert!(log_of(&i).contains("-> no-taker in "));
    }

    #[test]
    fn a_claim_that_lands_just_before_the_given_up_is_followed_to_its_word() {
        let i = rig("chip-new-race");
        let mut s = waiting(0, 2_000);
        // the clock is read for give_up once the wait is over, and the request
        // is written by then: that is the moment the window gets in first
        let data = i.data.clone();
        s.now = Arc::new(move || {
            if let Ok(t) = std::fs::read_to_string(data.join("open-request"))
                && let Ok(v) = serde_json::from_str::<Value>(&t)
                && !data.join("open-answer").exists()
            {
                answer(&data, v["id"].as_str().unwrap(), "opened");
            }
            chrono::Utc::now()
        });
        let (steps, _) = run_new(&i, &s);
        assert_eq!(steps, [Step::Judged(0), Step::Done(0)]);
        let id = request_id(&i);
        let a = resume::read_answer(&i.data, &id).unwrap();
        assert_eq!(a.by, resume::By::Window);
    }

    #[test]
    fn no_code_waits_the_short_wait_and_a_window_in_it_still_opens_the_chat() {
        let i = rig("chip-new-nocode-answered");
        let mut s = waiting(30_000, 4_000);
        s.code = Arc::new(|_| ran(CodeOutcome::NoCode));
        let data = i.data.clone();
        let h = when_requested(&i.data, move |id| answer(&data, id, "opened"));
        let t = Mono::now();
        let (steps, _) = run_new(&i, &s);
        h.join().unwrap();
        assert_eq!(steps, [Step::Judged(0), Step::Done(0)]);
        assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    }

    #[test]
    fn no_code_or_a_failed_one_with_no_window_keeps_its_own_code() {
        for (n, outcome, done) in [
            (0, CodeOutcome::NoCode, 40),
            (1, CodeOutcome::CodeFailed, 41),
        ] {
            let i = rig(&format!("chip-new-code-{n}"));
            let mut s = waiting(30_000, 0);
            s.code = Arc::new(move |_| ran(outcome));
            let t = Mono::now();
            let (steps, _) = run_new(&i, &s);
            assert_eq!(steps, [Step::Judged(0), Step::Done(done)]);
            // NO_CODE_WAIT, not the 30 s
            let ms = t.elapsed();
            assert!(
                ms >= Duration::from_millis(2_900) && ms < Duration::from_secs(10),
                "{ms:?}"
            );
            assert_eq!(
                resume::what_of(&i.data, &request_id(&i)).as_deref(),
                Some("given-up")
            );
        }
    }

    #[test]
    fn a_panic_after_the_new_chats_write_ends_it_with_1() {
        let i = rig("chip-new-panic");
        let s = seams(|_| panic!("code"));
        let (steps, wrote) = run_new(&i, &s);
        assert!(wrote);
        assert_eq!(steps, [Step::Judged(0), Step::Done(1)]);
        let text = std::fs::read_to_string(i.data.join("open-request")).unwrap();
        assert_eq!(text.matches("\"kind\":\"newchat\"").count(), 1, "{text}");
    }

    #[test]
    fn the_new_chats_log_line_is_ascii_says_native_and_names_no_folder() {
        let i = rig("chip-new-log");
        let (steps, _) = run_new(&i, &waiting(0, 0));
        assert_eq!(steps, [Step::Judged(0), Step::Done(24)]);
        let id = request_id(&i);
        let log = log_of(&i);
        assert!(
            log.contains(&format!("new (chip) {}: -> no-taker in ", &id[..8])),
            "{log}"
        );
        for lap in ["(native, write ", ", code ", ", answer "] {
            assert!(log.contains(lap), "{lap}: {log}");
        }
        assert!(!log.contains(&i.cwd), "{log}");
        assert!(!log.contains("cwd"), "{log}");
    }

    /// The extension polls every 2 s: a watch written over an open it has not
    /// read yet takes the open with it.
    #[test]
    fn a_watch_written_inside_one_poll_carries_the_open_whole_under_earlier() {
        let mut i = rig("chip-open-then-watch");
        let s = seams(|_| ran(CodeOutcome::Ok));
        let read = |i: &ChipIn| -> Value {
            serde_json::from_str(&std::fs::read_to_string(i.data.join("open-request")).unwrap())
                .unwrap()
        };
        run(&i, &s);
        let open = read(&i);
        assert_eq!(open["kind"], "open", "{open}");
        assert_eq!(open["sessionId"], SID);
        i.sid = SID2.into();
        i.watch_job = "wd1".into();
        show_watch(&i, &s, &AtomicBool::new(false), &|_| {});
        let req = read(&i);
        assert_eq!(req["kind"], "watch", "{req}");
        assert_eq!(req["earlier"], json!([open]), "{req}");
    }
}
