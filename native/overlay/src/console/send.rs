// What Send and the job buttons do (K39, K42 to K47, K29; the data side of
// 4.3 of docs/console-slint-spec.md): the console's writes to the job
// store, all in this process.
//
//   Send           a new chat's from the console's own form; a message to a
//                  chat there is from the hover card's box ([send_whole],
//                  app/compose.rs), by the same code:
//                  [jobstore::create_job_with], for a Claude, Codex,
//                  Antigravity or Copilot CLI chat whose row and info the
//                  index and its transcript (a Codex chat's rollout; for an
//                  Antigravity chat agy's summaries,
//                  [chatq_core::agysums]) give, and
//                  [jobstore::create_new_chat_job] for + New chat (the folder
//                  made absolute against the user's home), each with the
//                  staged files (moved in) and the links of the prompt file
//                  ([chatq_core::attachsync]), on a thread of
//                  its own: it copies files and waits on a lock. A chat the
//                  index has not seen is read from its transcript. What
//                  cannot be written is refused with the reason, and nothing
//                  is queued
//   When (now, first, turn), Cancel, Requeue, the run-as chips, Save the prompt
//                  [consolejob::answer], by the click id
//                  `jobact:<what>[=<value>]:<job id>` (`save`'s value is the
//                  text); a job it cannot decide is left as it is
//   Auto-continue  of one chat, from the card's tray ([auto_whole]):
//                  [autochat::console_auto]; nothing where
//                  [autochat::refusal] says its inputs will not read
//
// The job writes run on a thread of their own, one at a time (4.3): a second
// click while one runs says "a moment". What a write asks of the watcher
// (`wake`) is done here ([request_watcher]). `underWay` is true while one
// runs (4.5).
//
// Test seams: CHATQ_CONSOLE_WATCH=<file> takes the watcher's start instead of
// doing it - a line `<wake> alive=<bool> spawned=<bool>`, and `launch <exe>`
// where one would have started - so a test starts no watcher. A send by a
// drive line is `send <json>` (mod.rs).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use chatq_core::attach;
use chatq_core::attachsync::{Attach, Stop};
use chatq_core::fsx;
use chatq_core::jobs::get_jobs;
use chatq_core::jobstore::{self, Created, Info, Kind, NewChat, NewChatErr, NewJob, NewRow};
use chatq_core::json::ieq;
use chatq_core::paths::Paths;
use chatq_core::provider::Cli;
use chatq_core::time::{Flavour, Zone, stamp_utc};
use chatq_overlay_collect::actions::ActEnv;
use chatq_overlay_collect::autochat;
use chatq_overlay_collect::consolejob;
use chatq_overlay_collect::host::act::Acted;
use chatq_overlay_collect::jobrow::{chat_info, request_watcher, row_by_id};
use chatq_overlay_collect::paths::OverlayPaths;
use chatq_overlay_collect::respawn::Respawn;
use chatq_overlay_collect::types::Env;
use chrono::{DateTime, Local, Utc};
use serde_json::{Value, json};

use super::model::when::convert_from_when;
use super::{Answered, worker};
use super::{Shell, list};
use crate::model::s;
use crate::selflog;

/// What a job button that could not decide says after "Nothing changed".
const UNDECIDED: &str = "the job or its chat cannot be read - data/overlay.log may say why";

/// What Send is given: the chat or the new chat, the words, and the chips.
#[derive(Clone, Debug, Default)]
pub(crate) struct SendReq {
    /// + New chat: a Claude chat its first run makes, in `cwd`, named `title`
    pub new_chat: bool,
    /// the chat picked, as its list line has it
    pub id: String,
    pub provider: String,
    pub path: String,
    pub cwd: String,
    pub title: String,
    pub prompt: String,
    /// the chips' own: "" for the chat's
    pub mode: String,
    pub model: String,
    /// the When choice as the job holds it ([Plan](super::model::when::Plan))
    pub not_before: Option<DateTime<Utc>>,
    pub first: bool,
    pub send_now: bool,
    /// the staged files' paths
    pub files: Vec<String>,
}

/// The providers a new job takes a prompt for (case-blind).
pub(super) fn can_queue(provider: &str) -> bool {
    ["claude", "codex", "antigravity", "copilotcli"]
        .iter()
        .any(|p| provider.eq_ignore_ascii_case(p))
}

/// The config dir a job into a chat of `provider` keeps as its `home`, from
/// the environment as a new job's record takes it:
/// CODEX_HOME for a Codex chat, CLAUDE_CONFIG_DIR for a Claude one,
/// COPILOT_HOME for a Copilot CLI one; None for
/// an Antigravity chat, whose CLI has no such variable, and where the user set
/// none.
fn job_home(provider: &str) -> Option<String> {
    std::env::var(Cli::of(provider).provider().home_env?)
        .ok()
        .filter(|h| !h.is_empty())
}

/// A local wall time (the When choice's [Plan](super::model::when::Plan)) as
/// the instant a job keeps. A time a DST change skips or repeats is read as
/// .NET reads it ([Zone::instant_of], the standard offset), as the WPF
/// console's ToUniversalTime does, not as chrono's `earliest` would: a time
/// the clock skipped must still be a not-before, not none.
pub(crate) fn instant_of(wall: chrono::NaiveDateTime) -> DateTime<Utc> {
    Zone::Local.instant_of(&wall)
}

/// What one act came to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Outcome {
    pub text: String,
    pub tone: &'static str,
    /// the act happened (the job was queued, the button's change was made)
    pub done: bool,
    /// what to ask of the watcher: `now` or `poke`
    pub wake: Option<String>,
    /// the job a Send made (id, seq, sessionId, title, cwd, path,
    /// provider); null for none
    pub job: Value,
}

impl Outcome {
    pub(crate) fn refused(text: String) -> Outcome {
        Outcome {
            text,
            tone: "warn",
            done: false,
            wake: None,
            job: Value::Null,
        }
    }
}

/// What [autochat::console_auto] said, as the host reads it: the `said`
/// event's words and tone, `done`, and the request's `wake` and `job`.
pub(super) fn outcome_of(a: &Acted) -> Outcome {
    let said = a
        .say
        .iter()
        .find(|e| e.get("kind").and_then(Value::as_str) == Some("said"));
    let (text, tone) = match said {
        Some(e) => (
            e.get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            if e.get("tone").and_then(Value::as_str) == Some("warn") {
                "warn"
            } else {
                "dim"
            },
        ),
        None => ("nothing was said".to_string(), "warn"),
    };
    Outcome {
        text,
        tone,
        done: a.done,
        wake: a
            .request
            .get("wake")
            .and_then(Value::as_str)
            .map(str::to_string),
        job: a.request.get("job").cloned().unwrap_or(Value::Null),
    }
}

/// What the native write is given besides the chat and the words.
pub(super) struct Ctx<'a> {
    pub paths: &'a Paths,
    pub fl: Flavour,
    pub zone: Zone,
    /// the one clock: the job's `createdAt` and, for First, its `first`
    pub now: DateTime<Utc>,
    /// the chat's config dir where the user set one: `$env:CODEX_HOME` for a
    /// Codex chat, `$env:CLAUDE_CONFIG_DIR` for a Claude one ([job_home])
    pub home: Option<&'a str>,
}

/// A new job for a picked chat: the When fields go
/// through `set`, which puts them on the record after its 44 keys
/// (spec 4.3), `first` as the stamp the record writes, `notBefore` as UTC
/// ISO `o`, `sendNow` as a bool - the record the `send` cases of
/// native/vectors/jobs-create.json hold. The staged files are its sources,
/// moved in, and the prompt's links are synced:
/// native/vectors/jobs-attach-sync.json.
pub(super) fn write_native(
    c: &Ctx,
    row: &NewRow,
    info: &Info,
    req: &SendReq,
) -> Result<Created, Stop> {
    let set = vec![
        (
            "first".to_string(),
            if req.first {
                json!(stamp_utc(c.now))
            } else {
                Value::Null
            },
        ),
        (
            "notBefore".to_string(),
            req.not_before.map_or(Value::Null, |t| json!(stamp_utc(t))),
        ),
        ("sendNow".to_string(), json!(req.send_now)),
    ];
    fn own(w: &str) -> Option<&str> {
        (!w.is_empty()).then_some(w)
    }
    let job = NewJob {
        row,
        info,
        kind: Kind::Prompt,
        prompt: &req.prompt,
        rule: "picked",
        no_links: false,
        set,
        log_note: None,
        home: c.home,
        mode: own(&req.mode),
        model: own(&req.model),
    };
    let att = Attach {
        files: &req.files,
        moved: true,
        image: &[],
        step: true,
    };
    jobstore::create_job_with(c.paths, &job, &att, c.fl, c.zone, c.now)
}

/// A new job of kind `new` for + New chat: no rule
/// (so `new`), the When fields as [write_native] puts them, the folder and
/// title as typed. A relative folder is made absolute against the user's
/// home (`env.user_home`). The jobs-create vector's `newChat`
/// cases hold the record, the files and links among them.
pub(super) fn write_new_chat(c: &Ctx, env: &Env, req: &SendReq) -> Result<Created, NewChatErr> {
    // the same three keys [write_native] sets, which a new chat's record has
    // in the same places
    let set = vec![
        (
            "first".to_string(),
            if req.first {
                json!(stamp_utc(c.now))
            } else {
                Value::Null
            },
        ),
        (
            "notBefore".to_string(),
            req.not_before.map_or(Value::Null, |t| json!(stamp_utc(t))),
        ),
        ("sendNow".to_string(), json!(req.send_now)),
    ];
    let own = |w: &'_ str| (!w.is_empty()).then_some(w.to_string());
    let (mode, model) = (own(&req.mode), own(&req.model));
    // [create_new_chat_job] makes the row and info from the folder
    let (row, info) = (NewRow::default(), Info::default());
    let job = NewJob {
        row: &row,
        info: &info,
        kind: Kind::Prompt,
        prompt: &req.prompt,
        rule: "",
        no_links: false,
        set,
        log_note: None,
        home: c.home,
        mode: mode.as_deref(),
        model: model.as_deref(),
    };
    let claude_home = env.claude_home.to_string_lossy();
    let nc = NewChat {
        cwd: &req.cwd,
        title: &req.title,
        base: &env.user_home,
        claude_home: &claude_home,
    };
    let att = Attach {
        files: &req.files,
        moved: true,
        image: &[],
        step: true,
    };
    jobstore::create_new_chat_job(c.paths, &nc, &job, &att, c.fl, c.zone, c.now)
}

/// A new chat's Send. A folder or a file that cannot be taken
/// ([NewChatErr::Step], a copy that failed and was taken back) is refused
/// with the reason, nothing queued.
fn native_new_chat(c: &Ctx, env: &Env, req: &SendReq) -> Outcome {
    match write_new_chat(c, env, req) {
        Ok(made) => queued(&made, env),
        // the new job's own refusals ("no such folder: ..." among them)
        Err(NewChatErr::Refused(e)) => Outcome::refused(e),
        Err(NewChatErr::Step(why)) => not_queued(why),
    }
}

fn not_queued(why: &str) -> Outcome {
    selflog::line(&format!("console: send: nothing queued ({why})"));
    Outcome::refused(format!("{why} - nothing queued"))
}

/// The words and request of a Send's job: the files that went in, summed up,
/// and a warning for the links' files that could not be taken in.
fn queued(c: &Created, env: &Env) -> Outcome {
    let t = |k: &str| s(&c.job, k);
    let with = if c.files.is_empty() {
        String::new()
    } else {
        format!(
            " with {}",
            attach::summary(&c.files, &env.culture, ".", env.fl)
        )
    };
    let miss = if c.missed.is_empty() {
        String::new()
    } else {
        format!(" - could not take in {} file(s)", c.missed.len())
    };
    Outcome {
        text: format!("queued #{} for '{}'{with}{miss}", c.seq, t("title")),
        tone: if miss.is_empty() { "dim" } else { "warn" },
        done: true,
        wake: Some("poke".into()),
        job: json!({ "id": c.id, "seq": c.seq, "sessionId": t("sessionId"),
            "title": t("title"), "cwd": t("cwd"), "path": t("path"),
            "provider": t("provider") }),
    }
}

/// What a Send into a chat with no row says: when a new
/// chat of that id is made, or that the index has not seen it. None for a
/// Codex, Antigravity or Copilot CLI chat whose `-Path` is there, which is
/// described from what the request knows ([known_row]).
fn no_row(c: &Ctx, req: &SendReq) -> Option<Outcome> {
    let by_path = ["codex", "antigravity", "copilotcli"]
        .iter()
        .any(|p| ieq(&req.provider, p));
    if by_path && !req.path.is_empty() && Path::new(&req.path).exists() {
        return None;
    }
    let jobs = get_jobs(&c.paths.queue_dir(), c.fl, c.zone);
    let first = jobs.iter().find(|j| {
        !req.id.is_empty()
            && ieq(&s(j, "kind"), "new")
            && ieq(&s(j, "sessionId"), &req.id)
            && ["queued", "running"]
                .iter()
                .any(|st| ieq(&s(j, "state"), st))
    });
    Some(Outcome::refused(match first {
        Some(j) => format!(
            "this chat is made when #{} runs - write to it after that",
            s(j, "seq")
        ),
        None => "that chat is not in the index yet - chatindex in a shell, or wait for the \
                 console's own sync"
            .into(),
    }))
}

/// The row of a chat the index has not seen, from what the request names.
fn known_row(req: &SendReq) -> NewRow {
    NewRow {
        provider: req.provider.to_ascii_lowercase(),
        id: req.id.clone(),
        title: req.title.clone(),
        path: req.path.clone(),
        ..NewRow::default()
    }
}

/// The info of a chat whose own record does not say: an Antigravity or Copilot
/// CLI chat runs in the folder it was listed with, and in no mode. None for a
/// Codex chat, whose sandbox would be a guess, and where no folder is known.
fn known_info(row: &NewRow, req: &SendReq) -> Option<Info> {
    let by_folder = ieq(&row.provider, "antigravity") || ieq(&row.provider, "copilotcli");
    (by_folder && !req.cwd.is_empty()).then(|| Info {
        cwd: req.cwd.clone(),
        mode: Some("default".into()),
        ..Info::default()
    })
}

/// A Send: the chat's row from the index (else, for a Claude chat, its
/// transcript, for an Antigravity one agy's summaries, and for another whose
/// transcript is there, what the request knows) and its info, then the write.
/// A chat with no row ([no_row]), one of a provider no job can go into, one
/// whose info is an error or cannot be told and a file or link that cannot be
/// taken are refused, in the order the job's creation checks them.
pub(super) fn native_send(c: &Ctx, env: &Env, req: &SendReq) -> Outcome {
    if req.new_chat {
        return native_new_chat(c, env, req);
    }
    let row = match row_by_id(c.paths, env, &req.id, &req.provider, &req.path, &req.cwd) {
        Some(row) => row,
        None => match no_row(c, req) {
            Some(o) => return o,
            None => known_row(req),
        },
    };
    // the job's refusals of the chat and the words, which it makes before
    // the one of the info
    let refusal = || {
        jobstore::refusal(&NewJob {
            row: &row,
            info: &Info::default(),
            kind: Kind::Prompt,
            prompt: &req.prompt,
            rule: "picked",
            no_links: false,
            set: Vec::new(),
            log_note: None,
            home: None,
            mode: Some(&req.mode),
            model: Some(&req.model),
        })
    };
    const UNTOLD: &str = "can't tell how this chat ran - nothing queued";
    let refused = |words: String| Outcome::refused(refusal().unwrap_or(words));
    // a row of no provider a job can go into: its info is not asked
    if !can_queue(&row.provider) {
        return refused(UNTOLD.into());
    }
    let info = match chat_info(c.paths, &row, env) {
        Some(Ok(info)) => info,
        Some(Err(words)) => return refused(words),
        None => match known_info(&row, req) {
            Some(info) => info,
            None => return refused(UNTOLD.into()),
        },
    };
    match write_native(c, &row, &info, req) {
        Ok(made) => queued(&made, env),
        // the job's own refusals, and a copy that failed, in its words
        Err(Stop::Said(e)) => Outcome::refused(e),
        Err(Stop::Step(why)) => not_queued(why),
    }
}

/// [native_send] asked of this PC as it is now.
fn send_here(core: &Paths, req: &SendReq) -> Outcome {
    let env = Env::real(Flavour::Desktop);
    let home = job_home(&req.provider);
    let c = Ctx {
        paths: core,
        fl: env.fl,
        zone: env.zone,
        now: Utc::now(),
        home: home.as_deref(),
    };
    native_send(&c, &env, req)
}

/// A Send from start to end, on the thread that asks: the hover card's message
/// box (app/compose.rs), which has no Shell. The watcher is not asked:
/// [wake_watcher], with the Outcome's `wake`.
pub(crate) fn send_whole(paths: &OverlayPaths, req: &SendReq) -> Outcome {
    let o = send_here(&paths.core, req);
    selflog::line("card: send: answered");
    o
}

/// `value` (always, never or default) as auto-continue's choice for the Claude
/// chat `id`, from the card's tray, on the thread that asks
/// ([autochat::console_auto]). Nothing is set where [autochat::refusal] says
/// its inputs will not read.
pub(crate) fn auto_whole(paths: &OverlayPaths, id: &str, title: &str, value: &str) -> Outcome {
    let args = json!({ "id": id, "title": title, "value": value });
    let env = Env::real(Flavour::Desktop);
    let act = ActEnv::new(paths.core.clone(), env.fl, env.zone);
    if let Some(why) = autochat::refusal(&act, value) {
        selflog::line(&format!("card: auto-continue: nothing set ({why})"));
        return Outcome::refused(format!("Nothing set - {why}"));
    }
    selflog::line("card: auto-continue: written here");
    outcome_of(&autochat::console_auto(&act, &args))
}

/// What a Send or a job button asks of the watcher:
/// the wake written and a watcher
/// started where none holds the lock. It does not wait; why, where one cannot
/// be asked or started.
pub(crate) fn wake_watcher(core: &Paths, wake: &str) -> Option<String> {
    let env = Env::real(Flavour::Desktop);
    let mut act = ActEnv::new(core.clone(), Flavour::Desktop, env.zone);
    let seam = std::env::var_os("CHATQ_CONSOLE_WATCH").map(PathBuf::from);
    let real = Respawn::real(list::powershell_51());
    act.respawn = match &seam {
        Some(file) => {
            let file = file.clone();
            Respawn {
                spawn: Arc::new(move |l, _| {
                    if let Err(e) = fsx::append(&file, &format!("launch {}\n", l.exe)) {
                        selflog::line(&format!("console: the watcher's seam not written: {e}"));
                    }
                    Ok(())
                }),
                ..real
            }
        }
        None => real,
    };
    match request_watcher(&act, wake) {
        Ok(r) => {
            selflog::line(&format!(
                "console: watcher asked ({wake}), alive {}, started {}",
                r.alive, r.spawned
            ));
            if let Some(file) = &seam {
                let line = format!("{wake} alive={} spawned={}\n", r.alive, r.spawned);
                if let Err(e) = fsx::append(file, &line) {
                    selflog::line(&format!("console: the watcher's seam not written: {e}"));
                }
                return None;
            }
            (!r.alive && !r.spawned)
                .then(|| "the watcher did not start - data/logs/chatqd.log may say why".into())
        }
        Err(e) => {
            selflog::line(&format!("console: the watcher could not be asked: {e}"));
            Some(format!("the watcher could not be asked: {e}"))
        }
    }
}

/// The choice the chat `id` has now ([auto_choice]), read from
/// data/auto-continue.json, where an `-AutoContinue` of a shell writes too.
pub(crate) fn auto_now(core: &Paths, id: &str) -> &'static str {
    let file = fsx::read_json(&core.auto_state(), Flavour::Desktop);
    auto_choice(file.as_ref().unwrap_or(&Value::Null), id)
}

/// The choice a chat has in data/auto-continue.json's `chats`: `always` or
/// `never` as the file keeps it, else `default`
/// (only those two are kept; the
/// table is case-blind).
fn auto_choice(file: &Value, id: &str) -> &'static str {
    let said = file
        .get("chats")
        .and_then(Value::as_object)
        .and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(id)))
        .and_then(|(_, v)| v.get("auto"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    ["always", "never"]
        .into_iter()
        .find(|c| said.eq_ignore_ascii_case(c))
        .unwrap_or("default")
}

/// `<what>[=<value>]:<job id>`, a job button's click id after `jobact:`: the
/// act, the chip's choice (or `save`'s text) and the job. The id is what
/// follows the last colon, so a text may hold one.
pub(super) fn job_key(key: &str) -> Option<(&str, &str, &str)> {
    let (head, id) = key.rsplit_once(':')?;
    let (what, value) = head.split_once('=').unwrap_or((head, ""));
    (!what.is_empty() && !id.is_empty()).then_some((what, value, id))
}

/// What a running write is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum What {
    Send,
    Job,
}

impl What {
    /// The status line while it runs.
    fn working(self) -> &'static str {
        match self {
            What::Send => "queuing - a moment",
            What::Job => "a moment",
        }
    }

    /// The start of what is said when the write itself never ran.
    fn nothing(self) -> &'static str {
        match self {
            What::Send => "Nothing queued",
            What::Job => "Nothing changed",
        }
    }
}

/// What a job button's or Send's write came to ([Shell::native_run]): its
/// words, or why it never ran.
pub(super) enum Native {
    Said(Outcome),
    /// a Send written here: its end in the window
    Sent(Outcome),
    Failed(worker::Failed),
}

/// What Send and the buttons keep between clicks.
pub(super) struct SendState {
    running: Option<What>,
    /// the last send: whether it queued, its job's id
    last: String,
    /// the words the Send under way was given, so the end of it empties the
    /// form only if nobody has typed since
    took: Option<String>,
    /// when the last Send was queued: the second click of a double-click
    /// finds the box it just emptied (2 s)
    sent_at: Option<Instant>,
    /// a job button's native write is on its thread
    /// ([Shell::native_run])
    writing: bool,
    /// the Send under way is the box's message, of this job
    /// ([Shell::job_message]); the form and its files are not its
    boxed: Option<String>,
    /// the job to send now once its prompt is saved ([Shell::job_save_now])
    then_now: Option<String>,
    /// the job and the words of the save that runs
    saving: Option<(String, String)>,
}

impl SendState {
    pub fn new() -> SendState {
        SendState {
            running: None,
            last: String::new(),
            took: None,
            sent_at: None,
            writing: false,
            boxed: None,
            then_now: None,
            saving: None,
        }
    }

    /// A write runs: the word back says so (4.5).
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// The write that runs is a Send: its end empties the box, drops the
    /// staged files and keeps the new chat's folder, which a console that has
    /// ended would not do.
    pub fn sending(&self) -> bool {
        matches!(self.running, Some(What::Send))
    }

    /// Back and the hotkey wait: for a Send, as [SendState::sending] says,
    /// and for a job button's write, which the console's end would cut off on
    /// its thread.
    pub fn holds_back(&self) -> bool {
        self.sending() || self.writing
    }
}

impl Shell {
    /// Send: written on a thread of its own (it
    /// copies files and can wait 3 s on a lock).
    pub(super) fn send(&self, req: SendReq) -> Answered {
        if self.send.borrow().busy() {
            return self.answer("a moment", "dim");
        }
        self.send.borrow_mut().took = Some(req.prompt.clone());
        let core = self.paths.core.clone();
        self.native_run(What::Send, move || {
            let o = send_here(&core, &req);
            selflog::line("console: send: answered");
            Native::Sent(o)
        })
    }

    /// The Send button: what the new
    /// chat's form holds, as a [SendReq]. Its checks come in WPF's order and
    /// say WPF's words; the job's own refusals (an empty prompt, a mode or a
    /// model that is none) are the new job's, said by [Shell::send].
    pub(super) fn send_button(&self) -> Answered {
        // the second click of a double-click finds the box it just emptied
        if self.ui.get_prompt().trim().is_empty() && self.just_sent() {
            return Answered::Quiet("the second click of a double-click on Send");
        }
        if !self.ui.get_is_new() {
            return self.answer(
                "press a project's + first: Send here starts a new chat",
                "warn",
            );
        }
        if self.send.borrow().busy() {
            return self.answer("a moment", "dim");
        }
        let files = match self.stage_for_send() {
            Ok(f) => f,
            Err(why) => {
                return self.answer(why, "warn");
            }
        };
        let (when, mode, model) = {
            let c = self.compose.borrow();
            (c.when.clone(), c.mode.clone(), c.model.clone())
        };
        let plan = convert_from_when(&when, &self.ui.get_when(), Local::now().naive_local());
        if let Some(e) = plan.error {
            // the staged files were not taken after all
            self.stage_sent(false);
            return self.answer(&e, "warn");
        }
        self.send(SendReq {
            new_chat: true,
            provider: "claude".into(),
            cwd: self.ui.get_folder().to_string(),
            title: self.ui.get_chat_name().trim().to_string(),
            prompt: self.ui.get_prompt().to_string(),
            mode,
            model,
            not_before: plan.not_before.map(instant_of),
            first: plan.first,
            send_now: plan.send_now,
            files,
            ..SendReq::default()
        })
    }

    /// A Send done: its end in the window, the words, the watcher asked, the
    /// queue read again.
    fn sent(&self, o: Outcome) {
        self.send.borrow_mut().last = format!(
            "native\t{}\t{}",
            if o.done { "queued" } else { "refused" },
            s(&o.job, "id")
        );
        let took = self.send.borrow_mut().took.take();
        // the box's message: the form, its files and its folder are not its
        let boxed = self.send.borrow_mut().boxed.take();
        if let Some(id) = boxed {
            if o.done {
                self.send.borrow_mut().sent_at = Some(Instant::now());
                self.box_sent(&id, &took.unwrap_or_default());
                self.queue_read();
            }
            self.said(&o);
            return;
        }
        // the staged files that went with it are in the job, or still here
        self.stage_sent(o.done);
        if o.done {
            self.send_tail(took, &o);
        }
        self.said(&o);
    }

    /// What a queued Send leaves of the window, at its
    /// end: the new chat's folder kept (10), the
    /// form emptied and closed, its job picked in the queue so the details
    /// show it, the draft saved. WPF's Send ends inside the click; this one
    /// ends later, so a form typed in meanwhile stays open as it is.
    fn send_tail(&self, took: Option<String>, o: &Outcome) {
        self.keep_folder(&s(&o.job, "cwd"));
        if self.ui.get_prompt().as_str() == took.unwrap_or_default() {
            self.ui.set_prompt("".into());
            self.ui.set_chat_name("".into());
            self.form_close();
        }
        let id = s(&o.job, "id");
        if id.is_empty() {
            self.queue_read();
        } else {
            self.job_select(&id);
        }
        self.send.borrow_mut().sent_at = Some(Instant::now());
        self.compose_now();
        self.save_state();
    }

    /// An outcome's words on the status line, and the watcher it asks for.
    fn said(&self, o: &Outcome) {
        self.say(&o.text, o.tone);
        if let Some(w) = &o.wake {
            self.ask_watcher(w);
        }
    }

    /// `jobact:<what>[=<value>]:<job id>`: a job button.
    pub(super) fn job_act(&self, key: &str) -> Answered {
        let Some((what, value, id)) = job_key(key) else {
            return self.answer(&format!("no job button {key}"), "warn");
        };
        match what {
            "now" | "first" | "turn" | "cancel" | "requeue" | "mode" | "model" => {
                self.job_write(id, what, value, "")
            }
            "save" => self.job_write(id, what, "", value),
            other => self.answer(&format!("no job button {other}"), "warn"),
        }
    }

    /// A message to the chat of job `j`, from the box: a Send of its own, next
    /// in line, with the chat's own mode and model. The
    /// chat is the job's own - its session, provider, title, folder and
    /// transcript - not one looked up in the list, which may not hold it.
    pub(super) fn job_message(&self, j: &Value, text: String) -> Answered {
        if self.send.borrow().busy() {
            return self.answer("a moment", "dim");
        }
        let plan = convert_from_when("next", "", Local::now().naive_local());
        self.send.borrow_mut().boxed = Some(s(j, "id"));
        self.send(SendReq {
            id: s(j, "sessionId"),
            provider: s(j, "provider"),
            path: s(j, "path"),
            cwd: s(j, "cwd"),
            title: s(j, "title"),
            prompt: text,
            first: plan.first,
            send_now: plan.send_now,
            ..SendReq::default()
        })
    }

    /// A Send, of the form or of the box, was queued under 2 s ago.
    pub(super) fn just_sent(&self) -> bool {
        let at = self.send.borrow().sent_at;
        at.is_some_and(|t| t.elapsed() < Duration::from_secs(2))
    }

    /// The waiting job `id` sent now in the words `text`: saved, then moved to
    /// the front once that is done.
    pub(super) fn job_save_now(&self, id: &str, text: &str) -> Answered {
        if self.send.borrow().busy() {
            return self.answer("a moment", "dim");
        }
        self.send.borrow_mut().then_now = Some(id.to_string());
        self.job_write(id, "save", "", text)
    }

    /// A job button's answer: its words, and what was to follow it.
    fn job_said(&self, o: &Outcome) {
        self.said(o);
        let saved = self.send.borrow_mut().saving.take();
        if let Some((id, text)) = saved.filter(|_| o.done) {
            self.box_saved(&id, &text);
        }
        self.queue_read();
        let next = self.send.borrow_mut().then_now.take();
        if let Some(id) = next.filter(|_| o.done) {
            self.answered("save", self.job_write(&id, "now", "", ""));
        }
    }

    pub(super) fn job_write(&self, id: &str, act: &str, value: &str, text: &str) -> Answered {
        if self.send.borrow().busy() {
            return self.answer("a moment", "dim");
        }
        if act == "save" {
            self.send.borrow_mut().saving = Some((id.to_string(), text.to_string()));
        }
        self.placed(id, act);
        let args = json!({ "id": id, "act": act, "value": value, "text": text });
        // every button is answered here ([chatq_overlay_collect::consolejob]);
        // a job it cannot decide is left as it is
        let (core, act) = (self.paths.core.clone(), act.to_string());
        self.native_run(What::Job, move || {
            let env = Env::real(Flavour::Desktop);
            let acts = ActEnv::new(core, Flavour::Desktop, env.zone);
            Native::Said(match consolejob::answer(&acts, &args) {
                Some(a) => {
                    selflog::line(&format!("console: job {act}: written here"));
                    Outcome {
                        text: a.text,
                        tone: a.tone,
                        done: a.done,
                        wake: a.wake.map(str::to_string),
                        job: json!(a.job),
                    }
                }
                None => {
                    selflog::line(&format!("console: job {act}: left as it is"));
                    Outcome::refused(format!("{} - {UNDECIDED}", What::Job.nothing()))
                }
            })
        })
    }

    /// A job button's write, on a thread of its own: it
    /// can wait 3 s on a lock, or read 4 MB of a transcript for a requeue.
    /// Busy meanwhile, so another click is told to wait; a Back waits for
    /// it ([SendState::holds_back]).
    pub(super) fn native_run(
        &self,
        what: What,
        work: impl FnOnce() -> Native + Send + 'static,
    ) -> Answered {
        {
            let mut st = self.send.borrow_mut();
            st.running = Some(what);
            st.writing = true;
        }
        self.under_way_now();
        self.say(what.working(), "dim");
        worker::then("console-write", work, move |s, r| {
            s.native_said(what, r.unwrap_or_else(Native::Failed));
        });
        Answered::Begun
    }

    /// The write done: what it said. A Back held for it goes now.
    fn native_said(&self, what: What, n: Native) {
        {
            let mut st = self.send.borrow_mut();
            st.running = None;
            st.writing = false;
        }
        self.under_way_now();
        match n {
            Native::Said(o) => self.job_said(&o),
            Native::Sent(o) => self.sent(o),
            // part of it may be written: not "Nothing queued"
            Native::Failed(f) => {
                let o = Outcome::refused(f.said(what.nothing()));
                match what {
                    What::Send => self.sent(o),
                    What::Job => self.job_said(&o),
                }
                self.queue_read();
            }
        }
        self.run_waiting();
    }

    /// `send <json>`, the drive line: a new chat's Send composed as the Send
    /// button composes it - `cwd` and `title` else the form's folder and name,
    /// `prompt` else its prompt, the When choice from `when` and `value` (next
    /// by default) - with the staged files only if `staged`.
    pub(super) fn send_drive(&self, text: &str) {
        let Ok(v) = serde_json::from_str::<Value>(text) else {
            self.say("send: the json is not json", "warn");
            return;
        };
        let word = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let plan = convert_from_when(
            &word("when").unwrap_or_else(|| "next".into()),
            &word("value").unwrap_or_default(),
            Local::now().naive_local(),
        );
        if let Some(e) = plan.error {
            self.say(&e, "warn");
            return;
        }
        let mut req = SendReq {
            new_chat: true,
            provider: "claude".into(),
            cwd: word("cwd").unwrap_or_else(|| self.ui.get_folder().to_string()),
            title: word("title").unwrap_or_else(|| self.ui.get_chat_name().trim().to_string()),
            prompt: word("prompt").unwrap_or_else(|| self.ui.get_prompt().to_string()),
            mode: word("mode").unwrap_or_default(),
            model: word("model").unwrap_or_default(),
            not_before: plan.not_before.map(instant_of),
            first: plan.first,
            send_now: plan.send_now,
            files: v
                .get("files")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|f| f.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            ..SendReq::default()
        };
        // `"staged": true`: the files staged with the prompt go too, as the
        // Send button takes them (stage.rs)
        if v.get("staged").and_then(Value::as_bool).unwrap_or(false) {
            if self.send.borrow().busy() {
                self.say("a moment", "dim");
                return;
            }
            match self.stage_for_send() {
                Ok(paths) => req.files.extend(paths),
                Err(why) => {
                    self.say(why, "warn");
                    return;
                }
            }
        }
        self.answered("send", self.send(req));
    }

    /// What a write asked of the watcher ([wake_watcher]); one that cannot be
    /// started is said at once.
    fn ask_watcher(&self, wake: &str) {
        if let Some(why) = wake_watcher(&self.paths.core, wake) {
            self.say(&why, "warn");
        }
    }

    /// What `text send` says: `native`, whether the last send queued or was
    /// refused, and its job's id, tab-separated.
    pub(super) fn send_text(&self, id: &str) -> Option<String> {
        (id == "send").then(|| self.send.borrow().last.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use std::path::{Path, PathBuf};

    /// A folder of its own for one test, beside the test exe, emptied first.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join("send-test")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn req() -> SendReq {
        SendReq {
            id: "0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001".into(),
            provider: "claude".into(),
            prompt: "Please fix the build.".into(),
            ..SendReq::default()
        }
    }

    #[test]
    fn a_job_buttons_click_id_is_the_act_its_choice_and_the_job() {
        assert_eq!(
            job_key("now:20261020-053015-0c0c"),
            Some(("now", "", "20261020-053015-0c0c"))
        );
        assert_eq!(job_key("mode=plan:j1"), Some(("mode", "plan", "j1")));
        assert_eq!(job_key("model=:j1"), Some(("model", "", "j1")));
        // a saved text may hold a colon and an equals sign: the job is the last
        assert_eq!(job_key("save=a: b=c:j1"), Some(("save", "a: b=c", "j1")));
        assert_eq!(job_key("now"), None);
        assert_eq!(job_key("now:"), None);
        assert_eq!(job_key(":j1"), None);
    }

    #[test]
    fn a_chats_auto_choice_is_always_or_never_as_the_file_keeps_it_else_default() {
        let file = json!({ "chats": {
            "AAA": { "auto": "Always", "title": "x" },
            "bbb": { "auto": "never" },
            "ccc": { "auto": "sometimes" },
            "ddd": {}
        } });
        // the table is case-blind, as `$cfg.Chats[$id]` is
        assert_eq!(auto_choice(&file, "aaa"), "always");
        assert_eq!(auto_choice(&file, "BBB"), "never");
        for none in ["ccc", "ddd", "zzz", ""] {
            assert_eq!(auto_choice(&file, none), "default", "{none}");
        }
        assert_eq!(auto_choice(&Value::Null, "aaa"), "default");
        assert_eq!(auto_choice(&json!({ "chats": [1] }), "aaa"), "default");
    }

    fn acted(done: bool, say: Value, request: Value) -> Acted {
        Acted {
            done,
            say: say
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|e| e.as_object().cloned())
                .collect(),
            request,
        }
    }

    #[test]
    fn auto_continues_answer_is_its_said_words_its_wake_and_its_job() {
        let a = acted(
            true,
            json!([{ "kind": "said", "text": "queued #3 for 'x'", "tone": "dim" }]),
            json!({ "error": null, "wake": "poke", "job": { "id": "j3", "seq": 3 } }),
        );
        let o = outcome_of(&a);
        assert_eq!(o.text, "queued #3 for 'x'");
        assert_eq!(o.tone, "dim");
        assert!(o.done);
        assert_eq!(o.wake.as_deref(), Some("poke"));
        assert_eq!(o.job["id"], "j3");
        let warn = outcome_of(&acted(
            false,
            json!([{ "kind": "balloon", "text": "x" }, { "kind": "said", "text": "that job is gone", "tone": "warn" }]),
            json!({ "job": "j9", "seq": null, "wake": null }),
        ));
        assert_eq!(
            (warn.text.as_str(), warn.tone, warn.done),
            ("that job is gone", "warn", false)
        );
        assert_eq!(warn.wake, None);
        // a request that is null (auto-continue's with no id) asks for nothing
        let bare = outcome_of(&acted(false, json!([]), Value::Null));
        assert_eq!(bare.tone, "warn");
        assert_eq!((bare.wake, bare.job), (None, Value::Null));
    }

    // ---- the record the native write makes: jobs-create's send cases --------

    fn vectors() -> Value {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/jobs-create.json");
        let bytes = std::fs::read(path).expect("native/vectors/jobs-create.json");
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        serde_json::from_slice(bytes).unwrap()
    }

    fn stamp(v: &Value) -> Option<DateTime<Utc>> {
        v.as_str().map(|t| {
            DateTime::parse_from_rfc3339(t)
                .unwrap_or_else(|e| panic!("{t}: {e}"))
                .with_timezone(&Utc)
        })
    }

    fn text<'a>(v: &'a Value, k: &str) -> &'a str {
        v[k].as_str().unwrap_or_default()
    }

    /// The case's starting queue and held titles, as the vector runner makes them.
    fn state(p: &Paths, input: &Value) {
        let q = p.queue_dir();
        for d in input["dirs"].as_array().into_iter().flatten() {
            std::fs::create_dir_all(q.join(d.as_str().unwrap())).unwrap();
        }
        for f in input["files"].as_array().into_iter().flatten() {
            std::fs::create_dir_all(&q).unwrap();
            std::fs::write(q.join(text(f, "name")), text(f, "text")).unwrap();
        }
        if let Some(h) = input["heldTitles"].as_str() {
            std::fs::create_dir_all(p.held_titles().parent().unwrap()).unwrap();
            std::fs::write(p.held_titles(), h).unwrap();
        }
    }

    fn names(q: &Path) -> Vec<String> {
        let mut n: Vec<String> = std::fs::read_dir(q)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        n.sort();
        n
    }

    #[test]
    fn the_record_the_native_send_writes_is_the_one_jobs_create_holds_for_a_send() {
        let file = vectors();
        let mut native = 0;
        for case in file["cases"].as_array().unwrap() {
            let (name, input) = (case["name"].as_str().unwrap(), &case["input"]);
            // a new chat's cases are replayed by their own test
            if !input["send"].is_object() || input["newChat"].is_object() {
                continue;
            }
            let r = &input["row"];
            let mut sr = SendReq {
                id: text(r, "id").into(),
                provider: text(r, "provider").into(),
                prompt: text(input, "prompt").into(),
                mode: text(input, "mode").into(),
                model: text(input, "model").into(),
                not_before: stamp(&input["send"]["notBefore"]),
                first: input["send"]["first"] == true,
                send_now: input["send"]["sendNow"] == true,
                ..SendReq::default()
            };
            sr.path = text(r, "path").into();
            let want = &case["expect"];
            assert!(want["err"].is_null(), "{name}");
            let row = NewRow {
                provider: sr.provider.clone(),
                id: sr.id.clone(),
                title: text(r, "title").into(),
                titled: text(r, "titled").into(),
                group: text(r, "group").into(),
                path: sr.path.clone(),
                when: stamp(&r["when"]),
            };
            let i = &input["info"];
            let word = |k: &str| i[k].as_str().map(str::to_string);
            let info = Info {
                cwd: text(i, "cwd").into(),
                mode: word("mode"),
                model: word("model"),
                sandbox: word("sandbox"),
                network: i["network"] == true,
                effort: word("effort"),
                sandbox_unknown: word("sandboxUnknown"),
            };
            let zone = Zone::Fixed(
                FixedOffset::east_opt(input["utcOffsetMinutes"].as_i64().unwrap() as i32 * 60)
                    .unwrap(),
            );
            for fl in [Flavour::Desktop, Flavour::Core] {
                let root = scratch(&format!("vec-{native}-{fl:?}"));
                let p = Paths::new(root.to_str().unwrap());
                state(&p, input);
                let c = Ctx {
                    paths: &p,
                    fl,
                    zone,
                    now: stamp(&input["now"]).unwrap(),
                    home: input["home"].as_str(),
                };
                let made = write_native(&c, &row, &info, &sr)
                    .unwrap_or_else(|e| panic!("{name}: refused: {e:?}"));
                let q = p.queue_dir();
                let read: Value = serde_json::from_str(
                    &std::fs::read_to_string(q.join(format!("{}.json", made.id))).unwrap(),
                )
                .unwrap();
                assert_eq!(read, made.job, "{name}: the value returned is the file's");
                assert_eq!(read, want["job"], "{name} ({fl:?})");
                let prompt = std::fs::read_to_string(q.join(text(&read, "promptFile"))).unwrap();
                assert_eq!(prompt, want["prompt"].as_str().unwrap(), "{name}");
                let mut queue: Vec<String> = want["queue"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| n.as_str().unwrap().to_string())
                    .collect();
                queue.sort();
                // what the case's own state put there is in `want` too
                assert_eq!(names(&q), queue, "{name}");
            }
            native += 1;
        }
        assert!(native >= 19, "send cases written here: {native}");
    }

    // ---- the whole native path, on a transcript of its own ------------------

    /// A Claude home and a data root of their own, one chat in its project's
    /// folder whose transcript names `work` as where it ran.
    struct Stage {
        root: PathBuf,
        env: Env,
        work: PathBuf,
        transcript: PathBuf,
    }

    const CHAT: &str = "0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001";

    fn stage(name: &str) -> Stage {
        let root = scratch(name);
        let home = root.join("claude");
        let work = root.join("work");
        let proj = home.join("projects").join("stage-work");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::create_dir_all(&work).unwrap();
        let transcript = proj.join(format!("{CHAT}.jsonl"));
        let line = json!({ "type": "user", "sessionId": CHAT, "cwd": work.to_string_lossy(),
            "timestamp": "2026-10-19T09:00:00.000Z",
            "message": { "role": "user", "content": "a prompt of the chat" } });
        std::fs::write(&transcript, format!("{line}\n")).unwrap();
        let env = Env {
            claude_home: home,
            ..Env::real(Flavour::Desktop)
        };
        Stage {
            root,
            env,
            work,
            transcript,
        }
    }

    fn ctx<'a>(p: &'a Paths, env: &Env) -> Ctx<'a> {
        Ctx {
            paths: p,
            fl: env.fl,
            zone: env.zone,
            now: Utc::now(),
            home: None,
        }
    }

    #[test]
    fn a_picked_chat_is_queued_here_with_the_words_the_step_says() {
        let st = stage("native-ok");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let r = SendReq {
            id: CHAT.into(),
            provider: "claude".into(),
            path: st.transcript.to_string_lossy().into_owned(),
            cwd: st.work.to_string_lossy().into_owned(),
            prompt: "Do the thing.".into(),
            first: true,
            send_now: true,
            ..SendReq::default()
        };
        let o = native_send(&ctx(&p, &st.env), &st.env, &r);
        assert!(o.done, "{}", o.text);
        assert_eq!(o.tone, "dim");
        assert_eq!(o.wake.as_deref(), Some("poke"));
        assert_eq!(o.text, "queued #1 for 'a prompt of the chat'");
        assert_eq!(o.job["seq"], 1);
        assert_eq!(o.job["sessionId"], CHAT);
        assert_eq!(o.job["provider"], "claude");
        let file = p
            .queue_dir()
            .join(format!("{}.json", o.job["id"].as_str().unwrap()));
        let job: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        assert_eq!(job["state"], "queued");
        assert_eq!(job["rule"], "picked");
        assert_eq!(job["sendNow"], true);
        assert!(job["first"].is_string());
        assert!(job["notBefore"].is_null());
        assert_eq!(job["modeAtQueue"], "default");
    }

    const CODEX_CHAT: &str = "0c0c1234-0c0c-40c0-80c0-0c0c0c0c0002";

    /// A Codex chat as the index holds it, and its rollout - `lines`, one
    /// each - in the stage's own folder; the request that picks it.
    fn codex_stage(name: &str, lines: impl Fn(&Path) -> Vec<Value>) -> (Stage, Paths, SendReq) {
        let st = stage(name);
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let rollout = st.root.join("rollout-codex.jsonl");
        let text: String = lines(&st.work).iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(&rollout, text).unwrap();
        std::fs::create_dir_all(&p.data).unwrap();
        let q = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
        let row = [
            "codex",
            &rollout.to_string_lossy(),
            "10",
            "1",
            CODEX_CHAT,
            "a codex chat",
            "False",
            "cx",
            "False",
            "2026-10-19T18:00:00.0000000+09:00",
        ]
        .map(q)
        .join(",");
        let head = "Provider,Path,Size,Mtime,Id,Title,Titled,Group,Hidden,When"
            .split(',')
            .map(q)
            .collect::<Vec<_>>()
            .join(",");
        std::fs::write(
            std::path::Path::new(&p.data).join("chat-index.csv"),
            format!("{head}\n{row}\n"),
        )
        .unwrap();
        let req = SendReq {
            id: CODEX_CHAT.into(),
            provider: "codex".into(),
            path: rollout.to_string_lossy().into_owned(),
            prompt: "Do the thing.".into(),
            ..SendReq::default()
        };
        (st, p, req)
    }

    fn rollout(work: &Path, sandbox: Value) -> Vec<Value> {
        vec![
            json!({ "type": "session_meta", "payload": { "id": CODEX_CHAT,
                "cwd": work.to_string_lossy() } }),
            json!({ "type": "turn_context", "payload": { "cwd": work.to_string_lossy(),
                "sandbox_policy": sandbox, "model": "gpt-5-codex", "effort": "high" } }),
        ]
    }

    #[test]
    fn a_codex_chat_is_queued_here_with_the_sandbox_network_and_effort_it_last_ran_with() {
        let (st, p, r) = codex_stage("native-codex", |w| {
            rollout(
                w,
                json!({ "type": "workspaceWrite", "network_access": true }),
            )
        });
        let work = st.work.clone();
        let home = Some("C:\\codex-home");
        let c = Ctx {
            home,
            ..ctx(&p, &st.env)
        };
        let o = native_send(&c, &st.env, &r);
        assert!(o.done, "{}", o.text);
        assert_eq!(o.text, "queued #1 for 'a codex chat'");
        assert_eq!(o.job["provider"], "codex");
        let file = p
            .queue_dir()
            .join(format!("{}.json", o.job["id"].as_str().unwrap()));
        let job: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        assert_eq!(job["cwd"], work.to_string_lossy().as_ref());
        assert_eq!(job["home"], "C:\\codex-home");
        assert_eq!(job["sandbox"], "workspace-write");
        assert_eq!(job["modeAtQueue"], "workspace-write");
        assert_eq!(job["network"], true);
        assert_eq!(job["model"], "gpt-5-codex");
        assert_eq!(job["effortAtQueue"], "high");
        assert!(job["sandboxUnknown"].is_null());
        // the job's own pick is its mode; the chat's stays in `sandbox`
        assert!(job["mode"].is_null());
        let picked = SendReq {
            mode: "read-only".into(),
            ..r
        };
        let o = native_send(&ctx(&p, &st.env), &st.env, &picked);
        let file = p
            .queue_dir()
            .join(format!("{}.json", o.job["id"].as_str().unwrap()));
        let job: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        assert_eq!(
            (job["mode"].as_str(), job["sandbox"].as_str()),
            (Some("read-only"), Some("workspace-write"))
        );
        assert!(job["home"].is_null());
    }

    #[test]
    fn a_codex_sandbox_codex_does_not_take_runs_workspace_write_and_is_kept() {
        let (st, p, r) = codex_stage("native-codex-managed", |w| {
            rollout(w, json!({ "type": "managed" }))
        });
        let o = native_send(&ctx(&p, &st.env), &st.env, &r);
        let file = p
            .queue_dir()
            .join(format!("{}.json", o.job["id"].as_str().unwrap()));
        let job: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        assert_eq!(job["sandbox"], "workspace-write");
        assert_eq!(job["sandboxUnknown"], "managed");
        assert_eq!(job["network"], false);
    }

    #[test]
    fn a_codex_chat_whose_rollout_names_no_folder_is_refused_in_get_chatqjobinfos_words() {
        let (st, p, r) = codex_stage("native-codex-nowhere", |_| {
            vec![json!({ "type": "turn_context", "payload": { "model": "m" } })]
        });
        let o = native_send(&ctx(&p, &st.env), &st.env, &r);
        assert_eq!(
            (o.text.as_str(), o.tone, o.done),
            (
                "can't tell which folder this Codex chat ran in",
                "warn",
                false
            )
        );
        assert!(names(&p.queue_dir()).is_empty());
        // a Codex chat's mode is a sandbox word: a Claude mode is
        // the new job's refusal, said here once the folder is known
        let (st, p, r) = codex_stage("native-codex-refused", |w| {
            rollout(w, json!({ "type": "read-only" }))
        });
        let bad = SendReq {
            mode: "plan".into(),
            ..r
        };
        let o = native_send(&ctx(&p, &st.env), &st.env, &bad);
        assert!(
            o.text.starts_with("a Codex chat runs in a sandbox"),
            "{}",
            o.text
        );
        assert!(!o.done);
        assert!(names(&p.queue_dir()).is_empty());
    }

    #[test]
    fn a_refusal_is_new_chatq_jobs_own_words_and_queues_nothing() {
        let st = stage("native-refused");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let mk = |prompt: &str, model: &str, mode: &str| SendReq {
            id: CHAT.into(),
            provider: "claude".into(),
            path: st.transcript.to_string_lossy().into_owned(),
            cwd: st.work.to_string_lossy().into_owned(),
            prompt: prompt.into(),
            model: model.into(),
            mode: mode.into(),
            ..SendReq::default()
        };
        let e = native_send(&ctx(&p, &st.env), &st.env, &mk("  ", "", ""));
        assert_eq!(
            (e.text.as_str(), e.tone, e.done),
            ("empty prompt - nothing queued", "warn", false)
        );
        assert_eq!(e.wake, None);
        let m = native_send(&ctx(&p, &st.env), &st.env, &mk("x", "a b", ""));
        assert!(m.text.starts_with("-Model 'a b': "), "{}", m.text);
        let d = native_send(&ctx(&p, &st.env), &st.env, &mk("x", "", "read-only"));
        assert!(
            d.text.starts_with("read-only is a Codex sandbox"),
            "{}",
            d.text
        );
        assert!(names(&p.queue_dir()).is_empty());
    }

    const NO_ROW: &str = "that chat is not in the index yet - chatindex in a shell, or wait for \
                          the console's own sync";
    const UNSEEN: &str = "ffffffff-0000-4000-8000-000000000000";

    /// The index with one row, of `provider` at `path`, for [UNSEEN].
    fn index_of(p: &Paths, provider: &str, path: &Path) {
        put(
            &Path::new(&p.data).join("chat-index.csv"),
            &format!(
                "\"Provider\",\"Path\",\"Id\",\"Title\",\"Group\"\n\"{provider}\",\"{}\",\"{UNSEEN}\",\"A chat\",\"work\"\n",
                path.display()
            ),
        );
    }

    #[test]
    fn a_chat_with_no_row_is_answered_with_the_steps_two_sentences() {
        let st = stage("native-no-row");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let none = st.root.join("none.jsonl").to_string_lossy().into_owned();
        let unseen = |provider: &str, id: &str| SendReq {
            id: id.into(),
            provider: provider.into(),
            path: none.clone(),
            cwd: st.work.to_string_lossy().into_owned(),
            prompt: "x".into(),
            ..SendReq::default()
        };
        let go = |r: &SendReq| native_send(&ctx(&p, &st.env), &st.env, r);
        // no transcript to read it from, whatever its provider
        for provider in ["claude", "codex", "antigravity", "copilotcli", "gemini"] {
            let o = go(&unseen(provider, UNSEEN));
            assert_eq!(
                (o.text.as_str(), o.tone, o.done),
                (NO_ROW, "warn", false),
                "{provider}"
            );
            assert_eq!((o.wake, o.job), (None, Value::Null));
        }
        // a new chat queued and not run yet
        let new = go(&SendReq {
            prompt: "Start here.".into(),
            ..new_req(&st.work.to_string_lossy(), "")
        });
        let sid = new.job["sessionId"].as_str().unwrap().to_string();
        assert_eq!(
            go(&unseen("claude", &sid)).text,
            "this chat is made when #1 runs - write to it after that"
        );
        assert_eq!(go(&unseen("claude", UNSEEN)).text, NO_ROW);
    }

    /// Such a chat is read off its `-Path`: a Codex chat's
    /// folder and sandbox from its rollout, an Antigravity or Copilot CLI
    /// chat's folder from what it was listed with; with neither, nothing is
    /// queued on a guess.
    #[test]
    fn a_chat_the_index_has_not_seen_is_queued_from_what_its_transcript_and_row_say() {
        let (st, p, r) = codex_stage("native-codex-unseen", |w| {
            rollout(w, json!({ "type": "read-only" }))
        });
        let unseen = SendReq {
            id: UNSEEN.into(),
            title: "Its title".into(),
            ..r
        };
        let o = native_send(&ctx(&p, &st.env), &st.env, &unseen);
        assert_eq!(o.text, "queued #1 for 'Its title'");
        assert_eq!(o.job["cwd"], json!(st.work.to_string_lossy()));
        for (n, provider) in [(2, "Antigravity"), (3, "copilotcli")] {
            let there = SendReq {
                provider: provider.into(),
                cwd: st.work.to_string_lossy().into_owned(),
                ..unseen.clone()
            };
            let o = native_send(&ctx(&p, &st.env), &st.env, &there);
            assert_eq!(o.text, format!("queued #{n} for 'Its title'"), "{provider}");
            assert_eq!(o.job["provider"], provider.to_ascii_lowercase());
            let nowhere = SendReq {
                cwd: String::new(),
                ..there
            };
            let o = native_send(&ctx(&p, &st.env), &st.env, &nowhere);
            assert_eq!(
                (o.text.as_str(), o.done),
                ("can't tell how this chat ran - nothing queued", false),
                "{provider}"
            );
        }
        std::fs::remove_file(&unseen.path).unwrap();
        let o = native_send(&ctx(&p, &st.env), &st.env, &unseen);
        assert_eq!(o.text, NO_ROW);
    }

    /// The job's creation refuses the provider and the words before it gives the
    /// error of the chat's info.
    #[test]
    fn a_chat_whose_folder_or_transcript_is_gone_is_refused_in_powershells_order() {
        let st = stage("native-gone");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let of = |id: &str, provider: &str, prompt: &str| SendReq {
            id: id.into(),
            provider: provider.into(),
            cwd: st.work.to_string_lossy().into_owned(),
            prompt: prompt.into(),
            ..SendReq::default()
        };
        let say = |r: SendReq| {
            let o = native_send(&ctx(&p, &st.env), &st.env, &r);
            assert_eq!(
                (o.tone, o.done, o.wake, o.job),
                ("warn", false, None, Value::Null)
            );
            o.text
        };
        // the index's row, its transcript gone and none found by folder and id
        index_of(&p, "claude", &st.root.join("moved.jsonl"));
        assert_eq!(
            say(of(UNSEEN, "claude", "x")),
            "that chat's transcript is gone"
        );
        assert_eq!(
            say(of(UNSEEN, "claude", "  ")),
            "empty prompt - nothing queued"
        );
        // a row of a provider no job can go into
        index_of(&p, "gemini", &st.transcript);
        assert_eq!(
            say(of(UNSEEN, "gemini", "x")),
            "only a Claude, Codex, Antigravity or Copilot CLI chat can take a prompt - nothing can resume a gemini chat"
        );
        // the folder the chat ran in gone
        std::fs::remove_dir_all(&st.work).unwrap();
        let nowhere = |prompt: &str| SendReq {
            path: st.transcript.to_string_lossy().into_owned(),
            ..of(CHAT, "claude", prompt)
        };
        assert_eq!(
            say(nowhere("x")),
            "can't tell which folder this chat ran in - its recorded folder no longer exists"
        );
        assert_eq!(say(nowhere(" ")), "empty prompt - nothing queued");
        assert!(names(&p.queue_dir()).is_empty());
    }

    /// The hover card's box, which has no Shell.
    #[test]
    fn a_send_with_a_file_from_the_hover_card_is_written_here() {
        let st = stage("card-file");
        let data = st.root.join("data-root").join("data");
        let staged = st.root.join("staged").join("a.png");
        put(&staged, "one");
        let paths = OverlayPaths::from_data(data.to_str().unwrap());
        let o = send_whole(&paths, &picked(&st, "Look.", vec![&staged]));
        assert_eq!(
            o.text,
            "queued #1 for 'a prompt of the chat' with 1 file (1 KB): a.png"
        );
        assert!(o.done && !staged.exists());
    }

    // ---- files and links: native/vectors/jobs-attach-sync.json holds the rest

    fn picked(st: &Stage, prompt: &str, files: Vec<&Path>) -> SendReq {
        SendReq {
            id: CHAT.into(),
            provider: "claude".into(),
            path: st.transcript.to_string_lossy().into_owned(),
            cwd: st.work.to_string_lossy().into_owned(),
            prompt: prompt.into(),
            files: files
                .iter()
                .map(|f| f.to_string_lossy().into_owned())
                .collect(),
            ..SendReq::default()
        }
    }

    fn put(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn job_dir(p: &Paths, o: &Outcome) -> PathBuf {
        p.queue_dir().join(o.job["id"].as_str().unwrap())
    }

    #[test]
    fn staged_files_move_in_and_the_words_name_them_as_the_step_does() {
        let st = stage("native-files");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let staged = st.root.join("staged");
        let (a, b) = (staged.join("a.png"), staged.join("my shot.png"));
        put(&a, "one");
        put(&b, "two!");
        let r = picked(&st, "Look at these.", vec![&a, &b]);
        let o = native_send(&ctx(&p, &st.env), &st.env, &r);
        assert!(o.done, "{}", o.text);
        assert_eq!(o.tone, "dim");
        assert_eq!(o.wake.as_deref(), Some("poke"));
        assert_eq!(
            o.text,
            "queued #1 for 'a prompt of the chat' with 2 files (1 KB): a.png, my-shot.png"
        );
        // the console's own copies move in; no space in the name they take
        assert!(!a.exists() && !b.exists());
        let dir = job_dir(&p, &o);
        assert_eq!(std::fs::read_to_string(dir.join("a.png")).unwrap(), "one");
        assert_eq!(
            std::fs::read_to_string(dir.join("my-shot.png")).unwrap(),
            "two!"
        );
    }

    /// The index gives the row, agy's own files the folder; no home is kept.
    #[test]
    fn a_send_to_an_antigravity_chat_is_written_here_and_one_with_no_folder_is_refused() {
        const ID: &str = "0a0a1234-0a0a-40a0-80a0-0a0a0a0a0001";
        let st = stage("native-agy");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let home = st.root.join("antigravity-cli");
        let path = home
            .join("brain")
            .join(ID)
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        put(&path, "{\"model\":\"gemini-3-pro\"}\n");
        put(
            &Path::new(&p.data).join("chat-index.csv"),
            &format!(
                "\"Provider\",\"Path\",\"Id\",\"Title\",\"Group\"\n\"antigravity\",\"{}\",\"{ID}\",\"An agy chat\",\"work\"\n",
                path.display()
            ),
        );
        let r = SendReq {
            id: ID.into(),
            provider: "antigravity".into(),
            path: path.to_string_lossy().into_owned(),
            prompt: "Go on.".into(),
            ..SendReq::default()
        };
        let o = native_send(&ctx(&p, &st.env), &st.env, &r);
        assert_eq!(o.text, "can't tell how this chat ran - nothing queued");
        put(
            &home.join("cache").join("last_conversations.json"),
            &json!({ st.work.to_string_lossy(): ID }).to_string(),
        );
        let o = native_send(&ctx(&p, &st.env), &st.env, &r);
        assert_eq!(o.text, "queued #1 for 'An agy chat'");
        assert_eq!(o.job["cwd"], json!(st.work.to_string_lossy()));
        assert_eq!(o.job["provider"], "antigravity");
        assert_eq!(job_home("antigravity"), None);
    }

    #[test]
    fn a_link_to_a_file_in_the_queue_comes_in_and_the_link_follows_it() {
        let st = stage("native-link");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        put(&p.queue_dir().join("shot.png"), "pic");
        let r = picked(&st, "see ![shot](shot.png) now", vec![]);
        let o = native_send(&ctx(&p, &st.env), &st.env, &r);
        assert_eq!(
            o.text,
            "queued #1 for 'a prompt of the chat' with 1 file (1 KB): shot.png"
        );
        let id = o.job["id"].as_str().unwrap();
        assert!(!p.queue_dir().join("shot.png").exists());
        assert!(job_dir(&p, &o).join("shot.png").is_file());
        let prompt =
            std::fs::read_to_string(p.queue_dir().join("#1 a prompt of the chat.md")).unwrap();
        assert!(
            prompt.ends_with(&format!("see ![shot]({id}/shot.png) now")),
            "{prompt}"
        );
    }

    // ---- + New chat, native ---------------------------------------------------

    /// `ConvertTo-NvJobsCreateMasked`: every string of `v`, names too, put
    /// through the masks in order.
    fn masked(v: &Value, masks: &[(String, String)]) -> Value {
        let mask = |s: &str| {
            masks
                .iter()
                .fold(s.to_string(), |s, (a, b)| s.replace(a.as_str(), b))
        };
        match v {
            Value::String(s) => Value::String(mask(s)),
            Value::Array(a) => Value::Array(a.iter().map(|x| masked(x, masks)).collect()),
            Value::Object(o) => {
                Value::Object(o.iter().map(|(k, x)| (mask(k), masked(x, masks))).collect())
            }
            _ => v.clone(),
        }
    }

    /// The id with its session id's first four characters as `-<hex4>` (an
    /// id is `yyyyMMdd-HHmmss-<hex4>`, then `-<n>` where a second was taken).
    fn id_masked(id: &str, sid: &str) -> String {
        let key = format!("-{}", &sid[..4]);
        // the last: the time before it can be the same four digits
        match id.rfind(&key) {
            Some(i) => format!("{}-<hex4>{}", &id[..i], &id[i + key.len()..]),
            None => id.to_string(),
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_new_chat_is_written_here_as_the_jobs_create_vectors_new_chat_cases_hold() {
        let file = vectors();
        let (mut made, mut refused, mut with_files) = (0, 0, 0);
        for (n, case) in file["cases"].as_array().unwrap().iter().enumerate() {
            let (name, input) = (case["name"].as_str().unwrap(), &case["input"]);
            let nc = &input["newChat"];
            // what a Send cannot say: a rule, keys set, a log note, no links
            let own = input["set"].is_null()
                && input["logNote"].is_null()
                && input["noLinks"] != true
                && matches!(input["rule"].as_str(), None | Some("new"));
            if !nc.is_object() || !own {
                continue;
            }
            let send = &input["send"];
            let mut sr = SendReq {
                new_chat: true,
                provider: "claude".into(),
                prompt: text(input, "prompt").into(),
                title: text(nc, "title").into(),
                mode: text(input, "mode").into(),
                model: text(input, "model").into(),
                not_before: stamp(&send["notBefore"]),
                first: send["first"] == true,
                send_now: send["sendNow"] == true,
                ..SendReq::default()
            };
            let zone = Zone::Fixed(
                FixedOffset::east_opt(input["utcOffsetMinutes"].as_i64().unwrap() as i32 * 60)
                    .unwrap(),
            );
            for fl in [Flavour::Desktop, Flavour::Core] {
                let root = std::path::absolute(scratch(&format!("new-{n}-{fl:?}"))).unwrap();
                let r = root.to_str().unwrap();
                let p = Paths::new(r);
                state(&p, input);
                for d in nc["folders"].as_array().into_iter().flatten() {
                    std::fs::create_dir_all(root.join(d.as_str().unwrap())).unwrap();
                }
                for f in nc["files"].as_array().into_iter().flatten() {
                    std::fs::write(root.join(f.as_str().unwrap()), "x").unwrap();
                }
                let base = PathBuf::from(text(nc, "base").replace("<root>", r));
                std::fs::create_dir_all(&base).unwrap();
                sr.cwd = text(nc, "cwd").replace("<root>", r);
                // the console's staged files, where the case made them
                let sources: Vec<PathBuf> = nc["sources"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|s| root.join(s.as_str().unwrap()))
                    .collect();
                sr.files = sources
                    .iter()
                    .map(|s| s.to_string_lossy().into_owned())
                    .collect();
                let env = Env {
                    fl,
                    zone,
                    claude_home: root.join("claude"),
                    user_home: base,
                    ..Env::real(fl)
                };
                let c = Ctx {
                    paths: &p,
                    fl,
                    zone,
                    now: stamp(&input["now"]).unwrap(),
                    home: input["home"].as_str(),
                };
                let o = native_send(&c, &env, &sr);
                let want = case.get("expect").unwrap_or(
                    &case["expectByEdition"][if fl == Flavour::Core {
                        "Core"
                    } else {
                        "Desktop"
                    }],
                );
                let q = p.queue_dir();
                let mut masks = vec![
                    (r.to_string(), "<root>".to_string()),
                    (
                        chatq_core::live::transcript::slug(r),
                        "<rootslug>".to_string(),
                    ),
                ];
                // a job's folder with a "/" after it, as the vector has it
                let mut queue: Vec<String> = names(&q)
                    .into_iter()
                    .map(|n| if q.join(&n).is_dir() { n + "/" } else { n })
                    .collect();
                // every staged file is where the case says: moved, or left
                for (at, s) in sources
                    .iter()
                    .zip(nc["sources"].as_array().into_iter().flatten())
                {
                    let left = want["left"].as_array().unwrap().contains(s);
                    assert_eq!(at.is_file(), left, "{name} ({fl:?}): {s}");
                }
                if want["err"].is_null() {
                    assert!(o.done, "{name} ({fl:?}): {}", o.text);
                    let id = text(&o.job, "id");
                    let sid = text(&o.job, "sessionId").to_string();
                    masks.insert(0, (sid.clone(), "<sid>".into()));
                    masks.insert(1, (id.to_string(), id_masked(id, &sid)));
                    let read: Value = serde_json::from_str(
                        &std::fs::read_to_string(q.join(format!("{id}.json"))).unwrap(),
                    )
                    .unwrap();
                    assert_eq!(
                        masked(&read, &masks),
                        want["job"],
                        "{name} ({fl:?}): the job"
                    );
                    let prompt =
                        std::fs::read_to_string(q.join(text(&read, "promptFile"))).unwrap();
                    assert_eq!(
                        masked(&json!(prompt), &masks),
                        want["prompt"],
                        "{name} ({fl:?}): the prompt"
                    );
                    // the words and the job the vector answers with
                    let files: Vec<&str> = want["files"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|f| text(f, "name"))
                        .collect();
                    with_files += usize::from(!files.is_empty());
                    let with = match files.len() {
                        0 => String::new(),
                        1 => format!(" with 1 file (1 KB): {}", files[0]),
                        n => format!(" with {n} files (1 KB): {}", files.join(", ")),
                    };
                    assert_eq!(
                        o.text,
                        format!(
                            "queued #{} for '{}'{with}",
                            read["seq"],
                            text(&read, "title")
                        ),
                        "{name} ({fl:?})"
                    );
                    assert_eq!(o.wake.as_deref(), Some("poke"), "{name}");
                    assert_eq!(o.job["cwd"], read["cwd"], "{name}");
                    assert_eq!(o.job["path"], read["path"], "{name}");
                    assert_eq!(o.job["seq"], read["seq"], "{name}");
                    made += 1;
                } else {
                    assert!(!o.done && o.job.is_null() && o.wake.is_none(), "{name}");
                    assert_eq!(
                        masked(&json!(o.text), &masks),
                        want["err"]["text"],
                        "{name} ({fl:?})"
                    );
                    refused += 1;
                }
                queue = queue
                    .iter()
                    .map(|n| masked(&json!(n), &masks).as_str().unwrap().to_string())
                    .collect();
                queue.sort();
                let mut held: Vec<String> = want["queue"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| n.as_str().unwrap().to_string())
                    .collect();
                held.sort();
                assert_eq!(queue, held, "{name} ({fl:?}): the queue folder");
            }
        }
        assert!(made >= 40, "new chats written here: {made}");
        assert!(refused >= 8, "new chats refused here: {refused}");
        assert!(
            with_files >= 7,
            "new chats with files written here: {with_files}"
        );
    }

    /// A stage whose home is the folder a relative path is made absolute
    /// against.
    fn new_stage(name: &str) -> (Stage, Env) {
        let st = stage(name);
        let env = Env {
            user_home: st.root.clone(),
            ..st.env.clone()
        };
        (st, env)
    }

    fn new_req(cwd: &str, prompt: &str) -> SendReq {
        SendReq {
            new_chat: true,
            provider: "claude".into(),
            cwd: cwd.into(),
            prompt: prompt.into(),
            ..SendReq::default()
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_new_chat_is_queued_here_with_the_words_and_job_the_step_answers() {
        let (st, env) = new_stage("new-ok");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let work = st.work.to_string_lossy().into_owned();
        let r = SendReq {
            title: "A name".into(),
            mode: "plan".into(),
            first: true,
            send_now: true,
            ..new_req(&format!("{work}\\"), "Start here.\nsecond line")
        };
        let o = native_send(&ctx(&p, &env), &env, &r);
        assert!(o.done, "{}", o.text);
        assert_eq!((o.tone, o.wake.as_deref()), ("dim", Some("poke")));
        assert_eq!(o.text, "queued #1 for 'A name'");
        // the job the console follows up on: the folder kept, the chat picked
        let sid = o.job["sessionId"].as_str().unwrap();
        assert_eq!(sid.len(), 36);
        assert_eq!(o.job["cwd"], work, "trailing separator cut");
        assert_eq!(o.job["provider"], "claude");
        assert_eq!(o.job["title"], "A name");
        assert_eq!(o.job["seq"], 1);
        let home = st.env.claude_home.to_string_lossy().into_owned();
        let slug = chatq_core::live::transcript::slug(&work);
        assert_eq!(
            o.job["path"],
            format!("{home}\\projects\\{slug}\\{sid}.jsonl")
        );
        let file = p
            .queue_dir()
            .join(format!("{}.json", o.job["id"].as_str().unwrap()));
        let job: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        assert_eq!(
            (job["kind"].as_str(), job["rule"].as_str()),
            (Some("new"), Some("new"))
        );
        assert_eq!(job["sessionId"], sid);
        assert_eq!(job["modeAtQueue"], "default");
        assert_eq!(job["mode"], "plan");
        assert_eq!(
            (job["sendNow"].clone(), job["notBefore"].clone()),
            (json!(true), Value::Null)
        );
        assert!(job["first"].is_string());
        // a name left empty is the prompt's first line
        let o = native_send(&ctx(&p, &env), &env, &new_req(&work, "Start here.\nsecond"));
        assert_eq!(o.text, "queued #2 for 'Start here.'");
        // the home the user set goes on the job
        let mut c = ctx(&p, &env);
        c.home = Some("D:\\other-claude");
        let o = native_send(&c, &env, &new_req(&work, "again"));
        let file = p
            .queue_dir()
            .join(format!("{}.json", o.job["id"].as_str().unwrap()));
        let job: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        assert_eq!(job["home"], "D:\\other-claude");
    }

    #[cfg(windows)]
    #[test]
    fn a_new_chat_takes_its_files_and_the_links_of_its_name_and_prompt() {
        let (st, env) = new_stage("new-files");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let staged = st.root.join("staged").join("a.png");
        put(&staged, "one");
        put(&p.queue_dir().join("b.png"), "named");
        put(&p.queue_dir().join("c.png"), "linked");
        let r = SendReq {
            title: "see [b](b.png)".into(),
            files: vec![staged.to_string_lossy().into_owned()],
            ..new_req(&st.work.to_string_lossy(), "and ![c](c.png)")
        };
        let o = native_send(&ctx(&p, &env), &env, &r);
        assert_eq!(
            o.text,
            "queued #1 for 'see [b](b.png)' with 3 files (1 KB): a.png, b.png, c.png"
        );
        let dir = job_dir(&p, &o);
        for name in ["a.png", "b.png", "c.png"] {
            assert!(dir.join(name).is_file(), "{name}");
        }
        assert!(!staged.exists() && !p.queue_dir().join("c.png").exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_new_chats_staged_file_that_is_gone_refuses_and_puts_back_what_went_in() {
        let (st, env) = new_stage("new-copy-fails");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let (a, gone) = (st.root.join("a.png"), st.root.join("gone.png"));
        put(&a, "one");
        let r = SendReq {
            files: [&a, &gone]
                .map(|f| f.to_string_lossy().into_owned())
                .to_vec(),
            ..new_req(&st.work.to_string_lossy(), "x")
        };
        let o = native_send(&ctx(&p, &env), &env, &r);
        assert_eq!((o.tone, o.done, o.wake.clone()), ("warn", false, None));
        assert_eq!(
            o.text,
            format!(
                "a file could not be copied - nothing queued: Cannot move item because the item at '{}' does not exist.",
                gone.display()
            )
        );
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "one");
        assert!(names(&p.queue_dir()).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn a_new_chats_hidden_file_is_refused_and_stays_where_it_is() {
        use std::io::Write;
        use std::os::windows::fs::OpenOptionsExt;
        const HIDDEN: u32 = 2;
        let (st, env) = new_stage("new-hidden");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let shown = st.root.join("a.png");
        put(&shown, "one");
        let hidden = st.root.join("h.png");
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .attributes(HIDDEN)
            .open(&hidden)
            .unwrap()
            .write_all(b"two")
            .unwrap();
        let r = SendReq {
            files: [&shown, &hidden]
                .map(|f| f.to_string_lossy().into_owned())
                .to_vec(),
            ..new_req(&st.work.to_string_lossy(), "x")
        };
        let o = native_send(&ctx(&p, &env), &env, &r);
        assert_eq!(o.text, "a source that is hidden - nothing queued");
        assert!(!o.done && shown.is_file() && hidden.is_file());
        assert!(names(&p.queue_dir()).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn a_relative_folder_is_the_homes_as_the_steps_working_folder_is() {
        let (st, env) = new_stage("new-relative");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let work = st.work.to_string_lossy().into_owned();
        let o = native_send(&ctx(&p, &env), &env, &new_req("work", "x"));
        assert!(o.done, "{}", o.text);
        assert_eq!(o.job["cwd"], work);
        // another home is another folder
        let other = Env {
            user_home: st.work.clone(),
            ..env
        };
        let o = native_send(&ctx(&p, &other), &other, &new_req("work", "x"));
        assert_eq!((o.done, o.text.as_str()), (false, "no such folder: work"));
    }

    #[cfg(windows)]
    #[test]
    fn a_linked_file_open_elsewhere_is_said_as_not_taken_in_with_a_warning() {
        use std::os::windows::fs::OpenOptionsExt;
        let st = stage("native-missed");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let shot = p.queue_dir().join("shot.png");
        put(&shot, "pic");
        let _held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&shot)
            .unwrap();
        let r = picked(&st, "see ![shot](shot.png)", vec![]);
        let o = native_send(&ctx(&p, &st.env), &st.env, &r);
        assert!(o.done, "{}", o.text);
        assert_eq!(o.tone, "warn");
        assert_eq!(
            o.text,
            "queued #1 for 'a prompt of the chat' - could not take in 1 file(s)"
        );
        assert_eq!(o.wake.as_deref(), Some("poke"));
    }

    #[test]
    fn a_staged_file_that_is_gone_refuses_in_powershells_words_and_puts_back_what_went_in() {
        let st = stage("native-copy-fails");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let staged = st.root.join("staged");
        let (a, gone) = (staged.join("a.png"), staged.join("gone.png"));
        put(&a, "one");
        let r = picked(&st, "x", vec![&a, &gone]);
        let o = native_send(&ctx(&p, &st.env), &st.env, &r);
        assert_eq!((o.tone, o.done, o.wake.clone()), ("warn", false, None));
        assert_eq!(
            o.text,
            format!(
                "a file could not be copied - nothing queued: Cannot move item because the item at '{}' does not exist.",
                gone.display()
            )
        );
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "one");
        assert!(names(&p.queue_dir()).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn a_new_chats_refusals_are_new_chatq_jobs_own_words_and_queue_nothing() {
        let (st, env) = new_stage("new-refused");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let work = st.work.to_string_lossy().into_owned();
        let gone = format!("{work}\\gone");
        let go = |req: SendReq| native_send(&ctx(&p, &env), &env, &req);
        let o = go(new_req(&gone, "x"));
        assert_eq!(
            (o.text.as_str(), o.tone, o.done),
            (format!("no such folder: {gone}").as_str(), "warn", false)
        );
        assert_eq!((o.wake, o.job), (None, Value::Null));
        // the model before the folder, the folder before the prompt
        let m = go(SendReq {
            model: "a b".into(),
            ..new_req(&gone, "")
        });
        assert!(m.text.starts_with("-Model 'a b': "), "{}", m.text);
        assert_eq!(
            go(new_req(&gone, "")).text,
            format!("no such folder: {gone}")
        );
        assert_eq!(
            go(new_req(&work, "  ")).text,
            "empty prompt - nothing queued"
        );
        let d = go(SendReq {
            mode: "read-only".into(),
            ..new_req(&work, "x")
        });
        assert!(
            d.text.starts_with("read-only is a Codex sandbox"),
            "{}",
            d.text
        );
        assert!(names(&p.queue_dir()).is_empty());
    }

    /// A folder that is not there is refused like any, however it is written;
    /// a first line 5.1 may read otherwise than this crate does is refused too.
    #[cfg(windows)]
    #[test]
    fn a_new_chat_that_cannot_be_made_is_refused_with_the_reason() {
        let (st, env) = new_stage("new-step");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        for odd in [r"\\no-such-host.invalid\x", "C:proj-none", r"C:\a:b"] {
            let o = native_send(&ctx(&p, &env), &env, &new_req(odd, "x"));
            assert_eq!(o.text, format!("no such folder: {odd}"), "{odd}");
        }
        assert_eq!(env.fl, Flavour::Desktop);
        let r = new_req(&st.work.to_string_lossy(), "a\u{600}b");
        let o = native_send(&ctx(&p, &env), &env, &r);
        assert!(
            o.text.ends_with(" - nothing queued") && !o.done,
            "{}",
            o.text
        );
        assert!(names(&p.queue_dir()).is_empty());
    }

    #[test]
    fn a_source_it_cannot_be_sure_of_is_refused_and_nothing_is_written() {
        let st = stage("native-leave");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        // a folder: Move-Item and Copy-Item do other things with it
        let folder = st.root.join("staged").join("a-folder");
        std::fs::create_dir_all(&folder).unwrap();
        let r = picked(&st, "x", vec![&folder]);
        let o = native_send(&ctx(&p, &st.env), &st.env, &r);
        assert_eq!(o.text, "a source that is not a file - nothing queued");
        // a link to a name Windows keeps for a device
        let r = picked(&st, "![x](nul)", vec![]);
        let o = native_send(&ctx(&p, &st.env), &st.env, &r);
        assert!(
            o.text.ends_with(" - nothing queued") && !o.done,
            "{}",
            o.text
        );
        assert!(folder.is_dir());
        assert!(names(&p.queue_dir()).is_empty());
    }

    #[test]
    fn a_when_wall_time_is_the_instant_the_job_keeps() {
        let wall = chrono::NaiveDate::from_ymd_opt(2030, 6, 15)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let t = instant_of(wall);
        assert_eq!(t.with_timezone(&Local).naive_local(), wall);
    }

    /// A write that panics leaves nothing waiting: the words said, the next
    /// click taken and Back free to go.
    #[test]
    fn a_write_that_panics_leaves_the_next_click_and_back_working() {
        let data = scratch("write-panics").join("data");
        std::fs::create_dir_all(data.join("queue")).unwrap();
        let args = crate::console::Args {
            data,
            host_pid: 0,
            open: crate::console::Open::Show,
        };
        let (ui, _win) =
            crate::scene::golden::component(|| crate::console::view::ConsoleWindow::new().unwrap());
        let sh = Shell::new(ui, &args);
        let ends = worker::inbox();
        let wait = std::time::Duration::from_secs(30);
        // a save with a "send now" behind it
        sh.send.borrow_mut().saving = Some(("j1".into(), "words".into()));
        sh.send.borrow_mut().then_now = Some("j1".into());
        assert_eq!(
            sh.native_run(What::Job, || panic!("on purpose")),
            Answered::Begun
        );
        assert!(sh.send.borrow().busy() && sh.send.borrow().holds_back());
        // the write's end; the queue reads it asks for come by the same way
        let end = || {
            while sh.send.borrow().busy() {
                ends.recv_timeout(wait).unwrap()(&sh);
            }
        };
        end();
        {
            let st = sh.send.borrow();
            assert!(!st.busy() && !st.holds_back());
            assert!(st.saving.is_none() && st.then_now.is_none());
        }
        assert!(sh.ui.get_status().contains("it failed partway"));
        // the next click is not told to wait
        assert_eq!(
            sh.native_run(What::Job, || Native::Failed(worker::Failed::NotStarted)),
            Answered::Begun
        );
        end();
        assert_eq!(
            sh.ui.get_status(),
            "Nothing changed - its thread did not start"
        );
    }
}
