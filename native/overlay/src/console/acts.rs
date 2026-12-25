// What the buttons of the chat list do (K20, K21, K22, K25, K26), by the id
// the window's `act` callback gives (view.rs): continue:<key>, dont:<key>,
// open:<key>, delete:<key> (<key> is the list line's own, `cutoff:<id>`,
// `session:<id>`, `recent:<id>`), dontjob:<job id>, and the Cut off header's
// continue-all and leave. A drive line `click <id>` presses the same. The
// queue's own buttons (job:<id>, remove:<id>, jobact:...) land here too
// and go on to queue.rs.
//
//   Continue, Continue all  the verb `continue <keys>` to the host, which has
//                           every field of the cut-off chat (D28); its words
//                           come back as a `say` line
//   Leave them              the verb `ask-leave <keys>`; the host's `answer
//                           stale` is mod.rs's `line`
//   Don't continue          in this process, jobstore::remove_job by "the
//                           console" (D18)
//   Open, Watch             in this process: a thread that opens it
//                           (open_native.rs) unless CHATQ_OPEN=ps, else
//                           open::command and open::spawn (D17), which is
//                           also where a native open that cannot answer goes;
//                           `opened <key> <code>` to the host for a snapshot
//                           row, the words on the status line for all
//   Delete                  two clicks, then in this process through
//                           remove::answer (D16), else the `delete` step
//
// Test seams: CHATQ_CONSOLE_OPEN=<file> takes the open's command line instead
// of starting it (its child ends at once, with CHATQ_CONSOLE_OPEN_EXIT, 0 if
// none), so a test sees the line and starts no VS Code.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use chatq_core::fsx;
use chatq_core::jobs::{find_exact, get_jobs};
use chatq_core::jobstore::{Removed, remove_job};
use chatq_core::step::Answer;
use chatq_core::time::Flavour;
use chatq_overlay_collect::actions::ActEnv;
use chatq_overlay_collect::autochip::{auto_when, first_auto_job};
use chatq_overlay_collect::chip::{ChipIn, Step};
use chatq_overlay_collect::host::act::{Acted, AnySpawn, acted_of};
use chatq_overlay_collect::host::events::Say;
use chatq_overlay_collect::host::says::open_say;
use chatq_overlay_collect::ostep::{self, Stepper};
use chatq_overlay_collect::remove::{self, RemoveEnv, RemoveSeams};
use chatq_overlay_collect::types::Env;
use serde_json::{Value, json};
use slint::{Timer, TimerMode};

use super::model::remove_step::{RemoveStep, remove_step};
use super::view::ChatRow;
use super::{Answered, worker};
use super::{Shell, list, sys, wire, with_shell};
use crate::model::{self as nv, auto_title, eq, get, s};
use crate::{open, open_native, selflog};

/// How long a Delete asks "sure?" (Test-ChatOverlayDeleteArmed's 4 s); the
/// step adds its own 2 s of slack for a late timer, and the tick clears the ask
/// at 4.
const ARM_MS: i64 = 4000;
/// How long an open's child is waited for, as the panel waits (opening.rs).
const OPEN_WAIT: Duration = Duration::from_secs(60);
/// How long the host may take to answer a Continue before a second click
/// is let through.
const CONTINUE_WAIT: Duration = Duration::from_secs(20);
/// The `delete` step's time, and its lane: apart from the index sync's, whose
/// files a second stepper in the process would otherwise meet.
const STEP_MAX: Duration = Duration::from_secs(120);
const STEP_LANE: u32 = 1 << 20;
/// How often an open's child and a delete's step are looked at.
const POLL: Duration = Duration::from_millis(100);

/// An open's child: the native worker's steps, PowerShell, or the test's
/// seam, which has ended already.
enum Kid {
    Native(Receiver<Step>),
    Real(open::Child),
    Seam(i64),
}

/// What an open's child has come to, as a look finds it.
#[derive(Debug, PartialEq)]
enum Look {
    Going,
    Ended(i64),
    /// the native open could not answer and wrote nothing: PowerShell may
    Fell(String),
}

impl Kid {
    fn look(&self) -> Look {
        match self {
            Kid::Native(rx) => native_look(rx),
            Kid::Real(c) => c.exited().map_or(Look::Going, Look::Ended),
            Kid::Seam(code) => Look::Ended(*code),
        }
    }
}

/// The native worker's steps taken up: `Judged` is for the panel, which looks
/// for the window from there (the console raises none), `Done` is the exit the
/// PowerShell child would have had, and a worker that went without one ended
/// with 1.
fn native_look(rx: &Receiver<Step>) -> Look {
    loop {
        match rx.try_recv() {
            Ok(Step::Judged(_)) => {}
            Ok(Step::Done(code)) => return Look::Ended(code),
            Ok(Step::Fallback(why)) => return Look::Fell(why),
            Err(TryRecvError::Empty) => return Look::Going,
            Err(TryRecvError::Disconnected) => return Look::Ended(1),
        }
    }
}

/// What a child's end says on the status line, and the word `opened` takes
/// with it: the exit code, where the verb has room for it (five digits).
fn end_words(title: &str, code: i64) -> (Say, Option<String>) {
    let say = open_say(title, "done", i32::try_from(code).unwrap_or(-1));
    let how = (code.abs() < 100_000).then(|| code.to_string());
    (say, how)
}

struct Opening {
    kid: Kid,
    at: Instant,
    /// the PowerShell child's script and command line, for a Fallback
    script: String,
    cmd: String,
    /// the snapshot row's key, "" for a pool row: `opened` is for the first
    row_key: String,
    sid8: String,
    title: String,
}

struct Deleting {
    /// a `delete` step is running, not the host's own code on a thread
    stepped: bool,
}

/// What the buttons keep between clicks.
pub(super) struct ActState {
    /// the line whose Delete asked "sure?", and when
    arm: Option<(String, Instant)>,
    opening: Option<Opening>,
    deleting: Option<Deleting>,
    step: Option<Stepper<AnySpawn, Acted>>,
    /// a Continue sent, the host not yet heard from
    continuing: Option<Instant>,
    timer: Timer,
}

impl ActState {
    pub fn new() -> ActState {
        ActState {
            arm: None,
            opening: None,
            deleting: None,
            step: None,
            continuing: None,
            timer: Timer::default(),
        }
    }

    /// The host has said something: a Continue's wait is over.
    pub fn heard(&mut self) {
        self.continuing = None;
    }
}

/// A line of the list as a button finds it.
struct Found {
    id: String,
    title: String,
    row: Value,
    /// the snapshot row's own key, "" for a made row
    row_key: String,
}

/// A word the host's verbs take whole: a chat's id or an ask's key.
fn word_ok(w: &str) -> bool {
    !w.is_empty()
        && w.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

/// The most a verb's words may be, as verbs::verb_arg holds it.
const VERB_MAX: usize = 8000;

/// `continue c:<id>,c:<id>`: the chats' snapshot keys, as many as the verb
/// takes; none for no chat whose id the host could read.
pub(super) fn continue_verb(ids: &[String]) -> Option<String> {
    let mut keys: Vec<String> = Vec::new();
    let mut len = 0;
    for id in ids.iter().filter(|i| word_ok(i)) {
        let k = format!("c:{id}");
        let add = k.len() + usize::from(!keys.is_empty());
        if len + add > VERB_MAX {
            break;
        }
        len += add;
        keys.push(k);
    }
    (!keys.is_empty()).then(|| format!("continue {}", keys.join(",")))
}

/// `ask-leave <keys>`: the keys the ask carries, as drawn
/// (`Invoke-ChatOverlayAskAnswer` of the WPF overlay, 'leave' on the
/// header button's tag).
pub(super) fn leave_verb(ask: &Value) -> Option<String> {
    let keys: Vec<&str> = get(ask, "keys")?
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .filter(|k| word_ok(k))
        .collect();
    let joined = keys.join(",");
    (!joined.is_empty() && joined.len() <= VERB_MAX).then(|| format!("ask-leave {joined}"))
}

/// What a delete says: the `said` event [remove::answer] made of it
/// ([Get-ChatOverlayDeleteSay](src/overlay-host.ps1)), its words and tone.
pub(super) fn deleted_words(a: &Acted) -> (String, &'static str) {
    let said = a
        .say
        .iter()
        .find(|e| e.get("kind").and_then(Value::as_str) == Some("said"));
    match said {
        Some(e) => (
            e.get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            if e.get("tone").and_then(Value::as_str) == Some("warn") {
                "warn"
            } else {
                "dim"
            },
        ),
        None if a.done => ("Deleted.".into(), "dim"),
        None => ("Nothing deleted.".into(), "warn"),
    }
}

impl Shell {
    /// Wired once, with the list.
    pub(super) fn wire_acts(&self) {
        self.ui.on_act(|id| {
            let id = id.to_string();
            with_shell(move |s| s.act(&id));
        });
        self.ui.on_chat_delete(|| with_shell(|s| s.chat_delete()));
    }

    /// The line whose Delete asks "sure?", for the list to draw.
    pub(super) fn armed_key(&self) -> Option<String> {
        self.acts.borrow().arm.as_ref().map(|(k, _)| k.clone())
    }

    /// An ask not answered in time goes back to its face, once a second;
    /// the list drawn right after shows it.
    pub(super) fn arm_expire(&self) {
        let mut st = self.acts.borrow_mut();
        if st
            .arm
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed().as_millis() as i64 >= ARM_MS)
        {
            st.arm = None;
        }
    }

    pub(super) fn act(&self, id: &str) {
        let (what, key) = id.split_once(':').unwrap_or((id, ""));
        selflog::line(&format!("console: act {what}"));
        let answered = match what {
            "continue" => self.continue_row(key),
            "continue-all" => self.continue_all(),
            "leave" => self.leave_them(),
            "dont" => self.dont_row(key),
            // a queued job, by its id: the queue pane's own button and a
            // drive line reach the same entry as a row's
            "dontjob" => self.dont_continue(key, ""),
            // the queue's buttons (queue.rs)
            "job" => self.job_pick(key),
            "remove" => self.job_remove(key),
            "cancel" => self.job_cancel(key),
            "sheetclose" => self.sheet_close(),
            // VS Code's tasks in the same pane (tasks.rs)
            "taskact" => self.task_act(key),
            "queuein" => self.task_queue_in(key),
            "jobopen" => self.job_open(key),
            "permit" => self.permit_act(key),
            // the details pane's job buttons (send.rs)
            "jobact" => self.job_act(key),
            "editsave" => self.job_save(),
            "boxsend" => self.box_send(),
            "open" => self.open_row(key),
            "delete" => self.delete_click(key),
            // the new chat's form: a heading's +, Browse, its choices, Send
            // (compose.rs)
            // (a staged file's x is stage.rs's)
            _ => self
                .compose_act(what, key)
                .or_else(|| self.stage_act(what, key))
                .unwrap_or_else(|| self.answer(&format!("no button {id}"), "warn")),
        };
        self.answered(what, answered);
    }

    /// The line `key` names, as the list was last made.
    fn line_of(&self, key: &str) -> Option<Found> {
        let st = self.list.borrow();
        let b = &st.built;
        let at = b.items.iter().position(|i| i.key == key)?;
        let i = &b.items[at];
        Some(Found {
            id: i.id.clone(),
            title: i.title.clone(),
            row: b.rows[at].clone(),
            row_key: b.row_keys[at].clone(),
        })
    }

    fn found(&self, key: &str) -> Result<Found, Answered> {
        self.line_of(key).ok_or_else(|| {
            selflog::line(&format!("console: no chat {key} in the list"));
            self.answer(&format!("no chat {key} in the list"), "warn")
        })
    }

    // ---- K20, K21: the host's verbs ----------------------------------------

    fn continue_row(&self, key: &str) -> Answered {
        match self.found(key) {
            Ok(f) => self.continue_send(vec![f.id]),
            Err(a) => a,
        }
    }

    /// Continue all: every chat of the Cut off list as drawn, the search's
    /// pick of them (`Invoke-ChatConsoleContinue` on
    /// `Con.ChatItems` of kind cutoff).
    fn continue_all(&self) -> Answered {
        let ids: Vec<String> = {
            let st = self.list.borrow();
            st.built
                .items
                .iter()
                .filter(|i| i.kind == "cutoff")
                .map(|i| i.id.clone())
                .collect()
        };
        self.continue_send(ids)
    }

    /// `continue <keys>` to the host, which queues them and answers with its
    /// words (D28). The host's answer takes a pass, so the status line says
    /// a moment, and a second click while it waits says so.
    fn continue_send(&self, ids: Vec<String>) -> Answered {
        let Some(verb) = continue_verb(&ids) else {
            return self.answer("nothing to continue", "dim");
        };
        if self.host_acts_held() {
            return self.answer("not kept: the overlay has not updated", "warn");
        }
        let waiting = self
            .acts
            .borrow()
            .continuing
            .is_some_and(|t| t.elapsed() < CONTINUE_WAIT);
        if waiting {
            return self.answer("a moment", "dim");
        }
        if !wire::send_verb(&verb) {
            self.answer("not sent - the overlay could not be told", "warn")
        } else {
            self.acts.borrow_mut().continuing = Some(Instant::now());
            selflog::line(&format!("console: {verb}"));
            self.answer(
                &format!(
                    "a moment - the overlay is queuing {}",
                    if ids.len() == 1 {
                        "the continue"
                    } else {
                        "the continues"
                    }
                ),
                "dim",
            )
        }
    }

    /// Leave them: `ask-leave` on the ask's own keys.
    fn leave_them(&self) -> Answered {
        let verb = {
            let feed = self.feed.borrow();
            feed.raw()
                .and_then(|r| get(r, "header"))
                .and_then(|h| get(h, "ask"))
                .filter(|a| !a.is_null())
                .and_then(leave_verb)
        };
        let Some(verb) = verb else {
            return self.answer("no question to leave", "dim");
        };
        if self.host_acts_held() {
            return self.answer("not kept: the overlay has not updated", "warn");
        }
        if !wire::send_verb(&verb) {
            return self.answer("not sent - the overlay could not be told", "warn");
        }
        selflog::line(&format!("console: {verb}"));
        self.answer("leaving them as they are", "dim")
    }

    // ---- K22: Don't continue -----------------------------------------------

    fn dont_row(&self, key: &str) -> Answered {
        let f = match self.found(key) {
            Ok(f) => f,
            Err(a) => return a,
        };
        let job = get(&f.row, "auto")
            .map(|a| s(a, "jobId"))
            .unwrap_or_default();
        self.dont_continue(&job, &f.id)
    }

    /// [Invoke-ChatConsoleDontContinue](src/auto-continue.ps1): the continue
    /// auto-continue queued, by its job id, else the chat's first one, taken
    /// out of the queue by "the console" - its marker stays, so the cut-off is
    /// not queued again. The one entry for a row and for a queued job
    /// (`session_id` may be empty then).
    pub(super) fn dont_continue(&self, job_id: &str, session_id: &str) -> Answered {
        let env = Env::real(Flavour::Desktop);
        let act = ActEnv::new(self.paths.core.clone(), Flavour::Desktop, env.zone);
        let jobs = get_jobs(&act.paths.queue_dir(), act.fl, act.zone);
        let found = if job_id.is_empty() {
            None
        } else {
            find_exact(&jobs, job_id)
        };
        let found = found.or_else(|| {
            if session_id.is_empty() {
                None
            } else {
                first_auto_job(&jobs, session_id)
            }
        });
        let Some(j) = found else {
            return self.answer("that continue is gone already", "warn");
        };
        let seq = s(j, "seq");
        let when = auto_when(&act, j);
        let by = remove_job(&act.paths, j, "the console", act.fl, act.zone, (act.now)());
        if by == Removed::Ok {
            selflog::line(&format!("console: #{seq} removed, not continued {when}"));
            let said = self.answer(
                &format!(
                    "#{seq} removed - {} will not be continued {when}",
                    auto_title(&s(j, "title"), 24)
                ),
                "dim",
            );
            self.chats_now();
            self.queue_read();
            return said;
        }
        // looked at again: a job that began to run meanwhile is not one to be
        // told "its file is in use" of
        let now = get_jobs(&act.paths.queue_dir(), act.fl, act.zone);
        let running = find_exact(&now, &s(j, "id")).is_some_and(|n| eq(&s(n, "state"), "running"));
        self.answer(
            &if running {
                format!("#{seq} is running - cancel it instead")
            } else {
                format!("#{seq} could not be removed - its file is in use; try again")
            },
            "warn",
        )
    }

    // ---- K25: Open, Watch --------------------------------------------------

    /// The row's open (`Invoke-ChatOverlayOpen`):
    /// the open on a thread of this process (open_native.rs), or with
    /// CHATQ_OPEN=ps the hidden PowerShell that runs Show-ChatFresh; waited
    /// for 60 s at most. The window is not brought forward as the panel's
    /// raise does: the console is the window the user works in, so a native
    /// open's `Judged` is let go by.
    fn open_row(&self, key: &str) -> Answered {
        match self.found(key) {
            Ok(f) => self.open_chat(f.row, f.title, f.row_key),
            Err(a) => a,
        }
    }

    /// The open of a chat's row: a list line's, or a job's own
    /// (`Get-ChatConsoleJobRow`: provider, session, folder and
    /// title). `row_key` is the snapshot row's, "" where there is none. Native
    /// unless CHATQ_OPEN=ps or the CHATQ_CONSOLE_OPEN seam is set; a native open
    /// that falls back starts the PowerShell child (open_poll).
    pub(super) fn open_chat(&self, row: Value, title: String, row_key: String) -> Answered {
        let f = Found {
            id: s(&row, "sessionId"),
            title,
            row,
            row_key,
        };
        if !nv::row_openable(&f.row) {
            let why = if nv::row_in_vscode(&f.row) {
                "that chat is open in VS Code"
            } else if eq(&s(&f.row, "provider"), "copilotcli") {
                "that chat is not open in a terminal"
            } else {
                "that chat has no folder to open in VS Code"
            };
            return self.answer(why, "warn");
        }
        if self.acts.borrow().opening.is_some() {
            return self.answer("a moment - an open is running", "dim");
        }
        let (script, home) = {
            let feed = self.feed.borrow();
            let ui = feed.raw().and_then(|r| get(r, "ui"));
            (
                ui.map(|u| s(u, "script")).unwrap_or_default(),
                ui.map(|u| s(u, "claudeHome")).unwrap_or_default(),
            )
        };
        let home = if home.is_empty() {
            self.claude_home().to_string_lossy().into_owned()
        } else {
            home
        };
        let sid = s(&f.row, "sessionId");
        let pids = nv::row_terminal_pids(&f.row);
        // "" for a terminal's open: PowerShell has no such chat (open_fell)
        let cmd = if pids.is_empty() {
            open::command(
                &script,
                &sid,
                &s(&f.row, "cwd"),
                &f.title,
                &home,
                &open::env_now(),
            )
        } else {
            String::new()
        };
        let sid8: String = sid.chars().take(8).collect();
        let kid = match std::env::var_os("CHATQ_CONSOLE_OPEN") {
            Some(file) => {
                if let Err(e) = fsx::append(Path::new(&file), &format!("{cmd}\n")) {
                    selflog::line(&format!("console: the open's seam not written: {e}"));
                }
                let code = std::env::var("CHATQ_CONSOLE_OPEN_EXIT")
                    .ok()
                    .and_then(|c| c.trim().parse().ok())
                    .unwrap_or(0);
                Some(Kid::Seam(code))
            }
            None if open_native::wanted_for(&nv::row_watch_job(&f.row), &pids) => {
                open::grant(&open::code_pids());
                selflog::line(&format!("console: open: {sid8} native"));
                Some(Kid::Native(open_native::start(ChipIn {
                    sid: sid.clone(),
                    cwd: s(&f.row, "cwd"),
                    title: f.title.clone(),
                    config_dir: home.clone(),
                    data: self.paths.data(),
                    watch_job: nv::row_watch_job(&f.row),
                    pids,
                })))
            }
            None => {
                open::grant(&open::code_pids());
                open::spawn(&script, &cmd).map(Kid::Real)
            }
        };
        let Some(kid) = kid else {
            selflog::line("console: open: its child did not start");
            let say = open_say(&f.title, "nostart", 0);
            let said = self.answer(&say.text, say.tone);
            self.opened(&f.row_key, "nostart");
            return said;
        };
        selflog::line(&format!("console: open: {sid8}"));
        self.say(
            &format!("opening '{}'", nv::auto_title(&f.title, 40)),
            "dim",
        );
        let mut st = self.acts.borrow_mut();
        st.opening = Some(Opening {
            kid,
            at: Instant::now(),
            script,
            cmd,
            row_key: f.row_key,
            sid8,
            title: f.title,
        });
        st.timer
            .start(TimerMode::Repeated, POLL, || with_shell(|s| s.acts_poll()));
        Answered::Begun
    }

    /// `opened <key> <how>` to the host, for a snapshot row alone: the host
    /// finds the row by its key, and a pool row has none there.
    fn opened(&self, row_key: &str, how: &str) {
        if row_key.is_empty() {
            return;
        }
        if self.host_acts_held() {
            selflog::line("console: opened not sent - the overlay has not updated");
            return;
        }
        wire::send_verb(&format!("opened {row_key} {how}"));
    }

    /// Every POLL while an open's child or a delete's step runs.
    fn acts_poll(&self) {
        self.open_poll();
        self.step_poll();
        let st = self.acts.borrow();
        if st.opening.is_none() && !st.deleting.as_ref().is_some_and(|d| d.stepped) {
            st.timer.stop();
        }
    }

    /// Update-ChatOverlayOpen: the child's end taken at once, or 60 s of
    /// waiting given up. A native open that fell back goes on as the
    /// PowerShell child, under the same 60 s.
    fn open_poll(&self) {
        let look = {
            let st = self.acts.borrow();
            let Some(o) = &st.opening else { return };
            match o.kid.look() {
                Look::Going if o.at.elapsed() < OPEN_WAIT => return,
                look => look,
            }
        };
        if let Look::Fell(why) = &look {
            self.open_fell(why);
            return;
        }
        let Some(o) = self.acts.borrow_mut().opening.take() else {
            return;
        };
        match look {
            Look::Ended(code) => {
                selflog::line(&format!("console: open: {} ended {code}", o.sid8));
                let (say, how) = end_words(&o.title, code);
                self.say(&say.text, say.tone);
                if let Some(how) = how {
                    self.opened(&o.row_key, &how);
                }
            }
            _ => {
                selflog::line(&format!(
                    "console: open: {} no answer after 60 s - stopped waiting",
                    o.sid8
                ));
                let say = open_say(&o.title, "late", 0);
                self.say(&say.text, say.tone);
                self.opened(&o.row_key, "late");
            }
        }
    }

    /// Native cannot answer, and wrote nothing: the PowerShell child opens it.
    fn open_fell(&self, why: &str) {
        let Some(mut o) = self.acts.borrow_mut().opening.take() else {
            return;
        };
        selflog::line(&format!(
            "console: open: {} native fell back - {why}",
            o.sid8
        ));
        let child = (!o.cmd.is_empty())
            .then(|| open::spawn(&o.script, &o.cmd))
            .flatten();
        match child {
            Some(child) => {
                o.kid = Kid::Real(child);
                self.acts.borrow_mut().opening = Some(o);
            }
            None => {
                selflog::line("console: open: its child did not start");
                let say = open_say(&o.title, "nostart", 0);
                self.say(&say.text, say.tone);
                self.opened(&o.row_key, "nostart");
            }
        }
    }

    // ---- K26: Delete -------------------------------------------------------

    /// `Invoke-ChatOverlayDeleteChip`: the first click
    /// asks, a second within 4 s deletes, and the second half of a
    /// double-click is no answer ([model::remove_step](remove_step)).
    fn delete_click(&self, key: &str) -> Answered {
        let f = match self.found(key) {
            Ok(f) => f,
            Err(a) => return a,
        };
        // the line offers Delete as the list drew it: Claude's, and not one
        // that works or waits (a click by a drive line is not held to the hover)
        if !self.delete_offered(key) {
            return self.answer(
                "not while this chat works or waits on you, or while a terminal or a queued prompt has it open",
                "warn",
            );
        }
        let since = {
            let st = self.acts.borrow();
            st.arm
                .as_ref()
                .filter(|(k, _)| k == key)
                .map_or(-1, |(_, t)| t.elapsed().as_millis() as i64)
        };
        match remove_step(since, ARM_MS) {
            RemoveStep::Ask | RemoveStep::Stale => {
                self.acts.borrow_mut().arm = Some((key.to_string(), Instant::now()));
                selflog::line(&format!("console: delete {key} asks"));
                self.chats_now();
                Answered::Shown
            }
            RemoveStep::Double => Answered::Quiet("the second half of a double-click"),
            RemoveStep::Remove => {
                self.acts.borrow_mut().arm = None;
                self.chats_now();
                self.delete_run(&f)
            }
        }
    }

    /// Delete in the chat list: what a click on the bin of the line the
    /// cursor stands on does, through the same act, so the ask, its 4 s and
    /// its words are the click's. A line with no bin takes no key.
    pub(super) fn chat_delete(&self) {
        let key = self.list.borrow().cursor.clone();
        if !key.is_empty() && self.delete_offered(&key) {
            self.act(&format!("delete:{key}"));
        }
    }

    /// Whether the list drew a Delete on the line `key`.
    fn delete_offered(&self, key: &str) -> bool {
        let st = self.list.borrow();
        st.built
            .entries
            .iter()
            .any(|e| e.key == key && !e.del.is_empty())
    }

    fn claude_home(&self) -> PathBuf {
        let feed = self.feed.borrow();
        feed.raw()
            .and_then(|r| get(r, "ui"))
            .map(|u| s(u, "claudeHome"))
            .filter(|h| !h.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| Env::real(Flavour::Desktop).claude_home)
    }

    /// Whether something is under way that the host must not restart over,
    /// said in the word back (4.5): a delete (its step or its thread), the
    /// index's sync, or a send's, or a job button's step
    /// (send.rs), or the folder dialog being up (compose.rs, 4.6).
    pub(super) fn under_way_now(&self) {
        let on = self.acts.borrow().deleting.is_some()
            || self.list.borrow().syncing()
            || self.send.borrow().busy()
            || self.dialog_up();
        wire::set_under_way(on);
    }

    /// The delete done: by the host's own code on a thread of its own
    /// ([remove::answer] can wait 4 s for a window's tab to close), or by the
    /// step where a queued prompt holds the chat ([remove::needs_step]).
    fn delete_run(&self, f: &Found) -> Answered {
        if self.acts.borrow().deleting.is_some() {
            return self.answer("a moment", "dim");
        }
        let env = Env::real(Flavour::Desktop);
        let home = self.claude_home();
        let verb = format!("delete {}", s(&f.row, "key"));
        let queue_dir = self.paths.core.queue_dir();
        let stepped = remove::needs_step(&queue_dir, Flavour::Desktop, &f.id);
        self.acts.borrow_mut().deleting = Some(Deleting { stepped });
        self.under_way_now();
        self.say(
            &format!("deleting '{}' - a moment", nv::auto_title(&f.title, 40)),
            "dim",
        );
        if stepped {
            self.delete_step(&verb, &f.row, &home);
            return Answered::Begun;
        }
        let data = self.paths.data();
        let (row, zone) = (f.row.clone(), env.zone);
        worker::then(
            "console-delete",
            move || {
                let renv = RemoveEnv {
                    queue_dir,
                    ..RemoveEnv::new(&data, home, Flavour::Desktop, zone)
                };
                remove::answer(&verb, Some(&row), &renv, &RemoveSeams::real(), &mut |l| {
                    selflog::line(&format!("console: {l}"))
                })
            },
            |s, r| s.delete_ended(r),
        );
        Answered::Begun
    }

    /// The step `delete`, as the host runs it where its own code may not: in
    /// Windows PowerShell 5.1.
    fn delete_step(&self, verb: &str, row: &Value, home: &Path) {
        let started = {
            let mut st = self.acts.borrow_mut();
            if st.step.is_none() {
                let pid = std::process::id();
                for gone in ostep::sweep(&self.paths, pid, sys::process_alive) {
                    selflog::line(&format!("console: swept {}", gone.display()));
                }
                st.step = Some(
                    Stepper::with(
                        AnySpawn::os(),
                        &list::powershell_51(),
                        env!("CARGO_PKG_VERSION"),
                        pid,
                        STEP_MAX,
                        acted_of,
                    )
                    .lane(STEP_LANE, 1),
                );
            }
            let args = json!({ "verb": verb, "row": row, "claudeHome": home.to_string_lossy() });
            st.step
                .as_mut()
                .map(|s| s.start(&self.paths, "delete", args, Instant::now()))
        };
        match started {
            Some(Ok(())) => {
                selflog::line("console: delete: a step (a queued prompt holds the chat)");
                self.acts
                    .borrow()
                    .timer
                    .start(TimerMode::Repeated, POLL, || with_shell(|s| s.acts_poll()));
            }
            Some(Err(e)) => self.delete_said(Err(e)),
            None => self.delete_said(Err("no step".into())),
        }
    }

    /// The delete's step, once it has ended.
    fn step_poll(&self) {
        let done = {
            let mut st = self.acts.borrow_mut();
            if !st.deleting.as_ref().is_some_and(|d| d.stepped) {
                return;
            }
            st.step.as_mut().and_then(|s| s.poll(Flavour::Desktop))
        };
        let Some(d) = done else { return };
        selflog::line(&format!(
            "console: delete step ended after {} ms, exit {}",
            d.ms, d.code
        ));
        let r = match (d.killed, d.answer) {
            (None, Answer::Ok(a)) => Ok(a),
            (Some(why), _) => Err(format!("the helper step was killed ({why})")),
            (None, a) => Err(format!(
                "the helper step {}",
                a.reason().unwrap_or_default()
            )),
        };
        self.delete_said(r);
    }

    /// The delete's thread ended.
    fn delete_ended(&self, r: Result<Result<Acted, String>, worker::Failed>) {
        match r {
            Ok(r) => self.delete_said(r),
            Err(f) => self.delete_over(&f.said("Nothing deleted"), "warn"),
        }
    }

    /// No delete is under way any more, and these are its words.
    fn delete_over(&self, text: &str, tone: &str) {
        self.acts.borrow_mut().deleting = None;
        self.under_way_now();
        self.say(text, tone);
        self.chats_now();
    }

    /// What the delete came to, on the status line; the list made again (the
    /// chat leaves it with the snapshot's next pass and the index's next read).
    fn delete_said(&self, r: Result<Acted, String>) {
        let (text, tone) = match r {
            Ok(a) => deleted_words(&a),
            Err(e) => (format!("Nothing deleted - {e}"), "warn"),
        };
        self.delete_over(&text, tone);
    }

    /// What `text row-acts`, `text head-acts` and `text delete-arm` say: the
    /// buttons of each line by their words and the tip Continue has (K54),
    /// tab-separated; the Cut off header's two tips; the line asking "sure?".
    pub(super) fn acts_text(&self, id: &str) -> Option<String> {
        let st = self.list.borrow();
        Some(match id {
            "row-acts" => st
                .built
                .entries
                .iter()
                .filter(|e| !e.go.is_empty() || !e.open.is_empty() || !e.del.is_empty())
                .map(|e| format!("{}\t{}\t{}\t{}\t{}", e.key, e.go, e.open, e.del, e.tip))
                .collect::<Vec<_>>()
                .join("\n"),
            "head-acts" => st
                .built
                .entries
                .iter()
                .filter(|e| !e.tip.is_empty() && e.go.is_empty() && e.key.starts_with("head:"))
                .map(|e| format!("{}\t{}\t{}", e.key, e.tip, e.leave))
                .collect::<Vec<_>>()
                .join("\n"),
            // what the window holds as each line's tooltips, not what the
            // list made, the chats cut off in the queue's rows and heading: key, Continue's or Don't continue's, Open's,
            // Delete's, a header's Continue all and Leave them
            "row-tips" => {
                use slint::Model;
                let cuts = self.queue.borrow().rows_model.clone();
                let head = ChatRow {
                    key: "head:cutoff".into(),
                    all_tip: self.ui.get_cut_all_tip(),
                    leave_tip: self.ui.get_cut_leave_tip(),
                    ..ChatRow::default()
                };
                let cuts = cuts.iter().filter(|r| r.cut).map(|r| ChatRow {
                    key: r.id,
                    go_tip: r.go_tip,
                    open_tip: r.open_tip,
                    del_tip: r.del_tip,
                    ..ChatRow::default()
                });
                let queue = std::iter::once(head).chain(cuts);
                let queue = queue.filter(|_| self.ui.get_search().is_empty());
                queue
                    .chain(st.model.iter())
                    .filter(|r| {
                        [&r.go_tip, &r.open_tip, &r.del_tip, &r.all_tip, &r.leave_tip]
                            .iter()
                            .any(|t| !t.is_empty())
                    })
                    .map(|r| {
                        format!(
                            "{}\t{}\t{}\t{}\t{}\t{}",
                            r.key, r.go_tip, r.open_tip, r.del_tip, r.all_tip, r.leave_tip
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            "delete-arm" => {
                drop(st);
                self.armed_key().unwrap_or_default()
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_overlay_collect::host::verbs::verb_arg;

    fn ids(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn continue_names_each_chat_by_its_snapshot_key_in_words_the_host_takes() {
        let v = continue_verb(&ids(&["a1", "11111111-2222-3333-4444-555555555555"])).unwrap();
        assert_eq!(v, "continue c:a1,c:11111111-2222-3333-4444-555555555555");
        let arg = v.strip_prefix("continue ").unwrap();
        assert!(verb_arg("continue", arg));
        // an id the verb could not carry is left out, and none left is no verb
        assert_eq!(
            continue_verb(&ids(&["a b", "ok_1"])).unwrap(),
            "continue c:ok_1"
        );
        assert_eq!(continue_verb(&ids(&["a\"b", ""])), None);
        assert_eq!(continue_verb(&[]), None);
    }

    #[test]
    fn continue_all_stops_where_the_verb_would_be_too_long() {
        let many: Vec<String> = (0..400).map(|i| format!("{i:0>36}")).collect();
        let v = continue_verb(&many).unwrap();
        let arg = v.strip_prefix("continue ").unwrap();
        assert!(arg.len() <= 8000 && verb_arg("continue", arg));
        assert!(arg.split(',').count() < 400);
    }

    #[test]
    fn leave_carries_the_asks_own_keys_as_ask_go_does() {
        let ask = json!({ "count": 2, "keys": ["a1_u1", "b2_12345"] });
        let v = leave_verb(&ask).unwrap();
        assert_eq!(v, "ask-leave a1_u1,b2_12345");
        assert!(verb_arg("ask-leave", v.strip_prefix("ask-leave ").unwrap()));
        assert_eq!(leave_verb(&json!({ "keys": [] })), None);
        assert_eq!(leave_verb(&json!({ "count": 1 })), None);
        assert_eq!(leave_verb(&json!({ "keys": ["a b"] })), None);
    }

    /// A native open's channel, handed in as app/opening.rs's tests do. The
    /// sender stays with the caller: the worker's end is up while it runs.
    fn native(steps: &[Step]) -> (std::sync::mpsc::Sender<Step>, Kid) {
        let (tx, rx) = std::sync::mpsc::channel();
        for s in steps {
            tx.send(s.clone()).unwrap();
        }
        (tx, Kid::Native(rx))
    }

    #[test]
    fn a_native_done_ends_as_the_childs_exit_of_that_code_does() {
        for code in [0, 3, 40, 41, 50, 99_999, 100_000] {
            let (_tx, kid) = native(&[Step::Judged(0), Step::Done(code)]);
            assert_eq!(kid.look(), Look::Ended(code));
            assert_eq!(Kid::Seam(code).look(), Look::Ended(code));
            let (say, how) = end_words("a chat", code);
            assert_eq!(say, open_say("a chat", "done", code as i32));
            // the verb takes five digits at most
            assert_eq!(how, (code < 100_000).then(|| code.to_string()));
        }
    }

    #[test]
    fn a_judged_alone_is_let_go_by_and_the_open_goes_on() {
        let (_tx, kid) = native(&[Step::Judged(0)]);
        assert_eq!(kid.look(), Look::Going);
        assert_eq!(native(&[]).1.look(), Look::Going);
    }

    #[test]
    fn a_native_fallback_asks_for_the_powershell_child() {
        let (_tx, kid) = native(&[Step::Fallback("no transcript".into())]);
        assert_eq!(kid.look(), Look::Fell("no transcript".into()));
    }

    #[test]
    fn a_worker_that_went_without_a_done_ended_with_1() {
        let (tx, rx) = std::sync::mpsc::channel::<Step>();
        drop(tx);
        assert_eq!(Kid::Native(rx).look(), Look::Ended(1));
        // a Done sent before the thread went is not lost to the hang-up
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Step::Done(41)).unwrap();
        drop(tx);
        assert_eq!(Kid::Native(rx).look(), Look::Ended(41));
    }

    /// Delete on the chat list is a click on the bin of the line the cursor
    /// stands on: the same ask, and none at all on a line with no bin.
    #[test]
    fn the_delete_key_asks_as_the_bins_click_does_and_a_line_without_one_takes_none() {
        use crate::console::chats::{self, Ctx};
        const GUID: &str = "11111111-2222-3333-4444-555555555555";
        let dir = crate::scratch::scratch("console", "act-delete-key");
        let args = crate::console::Args {
            data: dir.join("data"),
            host_pid: 0,
            open: crate::console::Open::Show,
        };
        let (ui, _win) =
            crate::scene::golden::component(|| crate::console::view::ConsoleWindow::new().unwrap());
        let shell = Shell::new(ui, &args);
        let utc = |ms: i64| {
            chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms)
                .unwrap()
                .naive_utc()
        };
        let now = 1_800_000_000_000_i64;
        let row = |id: &str, status: &str| {
            json!({ "key": format!("s:{id}"), "kind": "session", "sessionId": id,
                "provider": "claude", "status": status, "title": "t", "project": "p",
                "stateText": "", "stateWords": "", "since": now - 754_000,
                "cwd": "C:\\work", "chat": "vscode", "where": "vscode",
                "unread": false, "resetsAt": now + 5_400_000 })
        };
        let rows = [row("o1", "busy"), row(GUID, "idle")];
        let hold = |cursor: &str| {
            let built = chats::build(
                &Ctx {
                    rows: &rows,
                    ask: None,
                    rows_off: false,
                    pool: &[],
                    search: "",
                    now_ms: now,
                    loading: false,
                    cut_only: false,
                    armed: None,
                    slots: 1,
                },
                &utc,
            );
            let mut st = shell.list.borrow_mut();
            st.built = built;
            st.cursor = cursor.to_string();
        };
        let busy = "session:o1";
        let idle = format!("session:{GUID}");
        // no cursor, or a line that offers no Delete: nothing, not even a word
        shell.chat_delete();
        hold(busy);
        shell.chat_delete();
        assert_eq!(
            (shell.armed_key(), shell.ui.get_status().as_str()),
            (None, "")
        );
        // the line that offers one: asked, as its bin's click asks
        hold(&idle);
        shell.chat_delete();
        assert_eq!(shell.armed_key().as_deref(), Some(idle.as_str()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_delete_says_the_words_remove_made_of_it() {
        let said = |text: &str, tone: &str| {
            let mut m = serde_json::Map::new();
            m.insert("kind".into(), json!("said"));
            m.insert("text".into(), json!(text));
            m.insert("tone".into(), json!(tone));
            m
        };
        let done = Acted {
            done: true,
            say: vec![said("Deleted \"x\".", "dim")],
            request: Value::Null,
        };
        assert_eq!(deleted_words(&done), ("Deleted \"x\".".into(), "dim"));
        let kept = Acted {
            done: false,
            say: vec![said(
                "\"x\" is working - delete it once it finishes.",
                "warn",
            )],
            request: Value::Null,
        };
        assert_eq!(deleted_words(&kept).1, "warn");
        let bare = |done| Acted {
            done,
            say: vec![],
            request: Value::Null,
        };
        assert_eq!(deleted_words(&bare(true)), ("Deleted.".into(), "dim"));
        assert_eq!(deleted_words(&bare(false)).1, "warn");
    }
}
