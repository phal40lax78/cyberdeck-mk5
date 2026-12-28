// What Send and the job buttons do (K39, K42 to K47, K29; the data side of
// 4.3 of docs/console-slint-spec.md): the console's writes to the job
// store, in this process where they can be and in a PowerShell step where
// they cannot.
//
//   Send           a new chat's from the console's own form; a message to a
//                  chat there is from the hover card's box ([send_whole],
//                  app/compose.rs), by the same route:
//                  native, [jobstore::create_job_with], for a Claude,
//                  Codex, Antigravity or Copilot CLI chat whose row and info
//                  the index and its transcript (a Codex chat's rollout; for
//                  an Antigravity chat agy's summaries,
//                  [chatq_core::agysums]) give, and
//                  [jobstore::create_new_chat_job] for + New chat (the folder
//                  made absolute against the home the step would run in),
//                  each with the staged files (moved in) and the links of the
//                  prompt file ([chatq_core::attachsync],
//                  [Sync-ChatqAttachments](src/queue.ps1)), and the step's
//                  words and job, on a thread of its own: it copies files and
//                  waits on a lock. The refusals it is sure of are said here
//                  too, a chat with no row among them; else the step
//                  `console-send`
//                  ([Invoke-ChatOverlayConsoleSend](src/overlay-host.ps1)): a
//                  chat picked with no provider, a Codex, Antigravity or
//                  Copilot CLI chat not in the index whose transcript is
//                  there and that [row_by_id] does not describe, a Codex rollout [codexinfo::codex_info] leaves to
//                  it, an Antigravity chat whose summaries will not read or
//                  name no folder, a file or link
//                  [chatq_core::attachsync::leave_to_step] does not take
//                  (a folder, a path past 259 characters, a reserved name...),
//                  a copy that fails for a reason with no PowerShell words
//                  pinned, a new chat's folder on a drive that is not fixed
//                  (its test could wait out a network's timeout) or one
//                  Rust does not read as PowerShell does
//                  ([jobstore::NewChatErr::Step]), and any doubt, so
//                  PowerShell gives the words and the order of its refusals
//                  itself
//   When (now, first, turn), Cancel, Requeue, the run-as chips, Save the prompt
//                  native, [consolejob::answer], by the click id
//                  `jobact:<what>[=<value>]:<job id>` (`save`'s value is the
//                  text); the step `console-job` for a job it leaves to
//                  PowerShell
//   Auto-continue  of one chat, from the card's tray ([auto_whole]): native,
//                  [autochat::console_auto]; the step `console-auto` where
//                  [autochat::needs_step] says so
//
// The native job writes run on a thread of their own, busy as a
// step is. One step at a time (4.3): a second click while one runs says "a moment".
// A step's words are said as it answers them - the `said` event the step
// op adds - and what it asks of the watcher (`request.wake`) is done here,
// natively, so no step ever starts one ([Request-ChatqWatcher](src/commands.ps1)
// is [request_watcher]). `underWay` is true while a step runs (4.5).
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
use chatq_core::step::Answer;
use chatq_core::time::{Flavour, Zone, stamp_utc};
use chatq_overlay_collect::actions::ActEnv;
use chatq_overlay_collect::autochat;
use chatq_overlay_collect::consolejob;
use chatq_overlay_collect::host::act::{Acted, AnySpawn, acted_of};
use chatq_overlay_collect::jobrow::{chat_info, request_watcher, row_by_id};
use chatq_overlay_collect::ostep::{self, Stepper};
use chatq_overlay_collect::paths::OverlayPaths;
use chatq_overlay_collect::respawn::Respawn;
use chatq_overlay_collect::types::Env;
use chrono::{DateTime, Local, Utc};
use serde_json::{Value, json};
use slint::{Timer, TimerMode};

use super::model::when::convert_from_when;
use super::{Answered, worker};
use super::{Shell, list, sys, with_shell};
use crate::model::s;
use crate::selflog;

/// How long a step may run, and its lane: apart from the index sync's and the
/// delete's, whose files a second stepper in the process would otherwise meet.
const STEP_MAX: Duration = Duration::from_secs(120);
const STEP_LANE: u32 = 1 << 21;
/// How often a running step is looked at.
const POLL: Duration = Duration::from_millis(100);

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

/// Where a Send is written.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Route {
    Native,
    /// the step, and why
    Step(&'static str),
}

/// The providers New-ChatqJob takes a prompt for (case-blind).
pub(super) fn can_queue(provider: &str) -> bool {
    ["claude", "codex", "antigravity", "copilotcli"]
        .iter()
        .any(|p| provider.eq_ignore_ascii_case(p))
}

/// The config dir a job into a chat of `provider` keeps as its `home`, from
/// the environment as [New-ChatqJobRecord](src/commands.ps1) takes it:
/// CODEX_HOME for a Codex chat, CLAUDE_CONFIG_DIR for a Claude one,
/// COPILOT_HOME for a Copilot CLI one; None for
/// an Antigravity chat, whose CLI has no such variable, and where the user set
/// none.
fn job_home(provider: &str) -> Option<String> {
    std::env::var(Cli::of(provider).provider().home_env?)
        .ok()
        .filter(|h| !h.is_empty())
}

/// The 4.3 decision, before the index is asked: what no native write takes.
/// Files and links go native: the kinds PowerShell and Rust might not agree
/// on are told by [native_send], which looks at the disk
/// ([chatq_core::attachsync::leave_to_step]) and leaves them to the step. A
/// new chat is Claude's by its kind. A chat picked with no provider is one
/// the step finds the row of; one of another provider [native_send] refuses.
pub(super) fn route(req: &SendReq) -> Route {
    if !req.new_chat && req.provider.is_empty() {
        Route::Step("not a chat a job can go into")
    } else {
        Route::Native
    }
}

/// A local wall time (the When choice's [Plan](super::model::when::Plan)) as
/// the instant a job keeps. A time a DST change skips or repeats is read as
/// .NET reads it ([Zone::instant_of], the standard offset), as the WPF
/// console's ToUniversalTime does, not as chrono's `earliest` would: a time
/// the clock skipped must still be a not-before, not none.
pub(crate) fn instant_of(wall: chrono::NaiveDateTime) -> DateTime<Utc> {
    Zone::Local.instant_of(&wall)
}

/// What one act came to, native or from a step's answer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Outcome {
    pub text: String,
    pub tone: &'static str,
    /// the act happened (the job was queued, the button's change was made)
    pub done: bool,
    /// what to ask of the watcher: `now` or `poke`
    pub wake: Option<String>,
    /// the job a Send made, as the step's `request.job` has it (id, seq,
    /// sessionId, title, cwd, path, provider); null for none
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

/// What a step said, as the host reads it: the `said` event's words and tone
/// ([Add-ChatOverlayEvent](src/overlay-host.ps1) in the op), `done`, and the
/// request's `wake` and `job`.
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
        None => ("the helper step said nothing".to_string(), "warn"),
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

/// [New-ChatqJob](src/commands.ps1) for a picked chat: the When fields go
/// through `set`, as its `-Set` puts them on the record after its 44 keys
/// (spec 4.3), `first` as the stamp [New-ChatqJobRecord](src/commands.ps1)
/// writes, `notBefore` as UTC ISO `o`, `sendNow` as a bool - the record the
/// `send` cases of native/vectors/jobs-create.json hold. The staged files go
/// in as `-Sources` with `-MoveSources`, as [Invoke-ChatOverlayConsoleSend]
/// (src/overlay-host.ps1) gives them, and the prompt's links are synced
/// (no `-NoLinks`): native/vectors/jobs-attach-sync.json.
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
        step: true,
    };
    jobstore::create_job_with(c.paths, &job, &att, c.fl, c.zone, c.now)
}

/// [New-ChatqJob](src/commands.ps1) `-Kind new` for + New chat, as
/// [Invoke-ChatOverlayConsoleSend](src/overlay-host.ps1) calls it: no `-Rule`
/// (so `new`), the When fields as [write_native] puts them, `-Cwd` and
/// `-Title` as typed. A relative folder is made absolute against the home
/// the step runs in (`env.user_home`). The jobs-create vector's `newChat`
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
        step: true,
    };
    jobstore::create_new_chat_job(c.paths, &nc, &job, &att, c.fl, c.zone, c.now)
}

/// The drive letter a new chat's `cwd` is on once made absolute: its own
/// (`D:\x`), else the one of the folder a relative or rooted path is made
/// absolute against. None for no folder, or one with no letter (a UNC path,
/// which [create_new_chat_job] leaves to the step itself).
fn folder_drive(cwd: &str, base: &Path) -> Option<char> {
    let letter = |s: &str| {
        let mut cs = s.chars();
        match (cs.next(), cs.next()) {
            (Some(l), Some(':')) if l.is_ascii_alphabetic() => Some(l),
            _ => None,
        }
    };
    if cwd.is_empty() || cwd.starts_with(['\\', '/']) && cwd[1..].starts_with(['\\', '/']) {
        return None;
    }
    letter(cwd).or_else(|| letter(&base.to_string_lossy()))
}

/// A new chat's Send: its words are the step's. None where the step is to
/// answer instead - a folder on a drive that is not fixed, a folder or first
/// line [NewChatErr::Step] names, a file or link
/// [chatq_core::attachsync::leave_to_step] does not take, a copy that failed
/// for no reason pinned (taken back first).
///
/// Deferred: DEFERRED.md "What the console still leaves to steps"
fn native_new_chat(c: &Ctx, env: &Env, req: &SendReq) -> Option<Outcome> {
    // the folder is free text and its test (`is_dir`) waits out the network's
    // timeout on a drive that is not fixed (a mapped one whose server is
    // gone): this thread would hold the console's Back and hotkey with no
    // bound, where the step has its 120 s
    if let Some(d) = folder_drive(&req.cwd, &env.user_home)
        && !chatq_overlay_collect::sys::is_fixed_drive(d)
    {
        selflog::line(&format!(
            "console: send: a new chat, left to the step (drive {d}: is not a fixed disk)"
        ));
        return None;
    }
    match write_new_chat(c, env, req) {
        Ok(made) => Some(queued(&made, env)),
        // New-ChatqJob's own refusals ("no such folder: ..." among them)
        Err(NewChatErr::Refused(e)) => Some(Outcome::refused(e)),
        Err(NewChatErr::Step(why)) => {
            selflog::line(&format!(
                "console: send: a new chat, left to the step ({why})"
            ));
            None
        }
    }
}

/// The words and request a step answers a Send with, for a job made here
/// ([Invoke-ChatOverlayConsoleSend](src/overlay-host.ps1)): the files that
/// went in as [Format-ChatqAttachSummary](src/queue.ps1) says them, and a
/// warning for the links' files that could not be taken in.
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

/// What a Send into a chat with no row says, as
/// [Invoke-ChatOverlayConsoleSend](src/overlay-host.ps1) says it: when a new
/// chat of that id is made, or that the index has not seen it. None for a
/// Codex, Antigravity or Copilot CLI chat whose `-Path` is there:
/// [Get-ChatqRowById](src/commands.ps1) describes it from that file, which
/// [row_by_id] does not for each of them.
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

/// A Send [route] says is native: the chat's row from the index (else, for a
/// Claude chat, its transcript, and for an Antigravity one agy's summaries)
/// and its info, then the write. A chat with no row ([no_row]), one of a
/// provider no job can go into and one whose info is an error are refused
/// here, in New-ChatqJob's order. None where the step is to answer instead -
/// a Codex rollout or an Antigravity store [chat_info] leaves to it, a file or
/// link [chatq_core::attachsync::leave_to_step] names, a copy that failed for
/// no reason pinned (taken back first) - so it gives the words.
///
/// Deferred: DEFERRED.md "What the console still leaves to steps"
pub(super) fn native_send(c: &Ctx, env: &Env, req: &SendReq) -> Option<Outcome> {
    if req.new_chat {
        return native_new_chat(c, env, req);
    }
    let Some(row) = row_by_id(c.paths, env, &req.id, &req.provider, &req.path, &req.cwd) else {
        return no_row(c, req);
    };
    // New-ChatqJob's refusals of the chat and the words, which it makes before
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
    // a row of no provider a job can go into: its info is not asked
    if !can_queue(&row.provider) {
        return refusal().map(Outcome::refused);
    }
    let info = match chat_info(c.paths, &row, env)? {
        Ok(info) => info,
        Err(words) => return Some(Outcome::refused(refusal().unwrap_or(words))),
    };
    match write_native(c, &row, &info, req) {
        Ok(made) => Some(queued(&made, env)),
        // New-ChatqJob's own refusals, and a copy that failed, in its words
        Err(Stop::Said(e)) => Some(Outcome::refused(e)),
        Err(Stop::Step(_)) => None,
    }
}

/// A Send [route] says is native, asked of this PC as it is now
/// ([native_send]); None where the step is to answer.
fn send_here(core: &Paths, req: &SendReq) -> Option<Outcome> {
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

/// A Send from start to end, by the route the console's takes, on the thread
/// that asks: the hover card's message box (app/compose.rs), which has no
/// Shell. The watcher is not asked: [wake_watcher], with the Outcome's `wake`.
pub(crate) fn send_whole(paths: &OverlayPaths, req: &SendReq) -> Outcome {
    if route(req) == Route::Native
        && let Some(o) = send_here(&paths.core, req)
    {
        selflog::line("card: send: written here");
        return o;
    }
    selflog::line("card: send: a step");
    step_whole(paths, "console-send", step_args(req), What::Send.nothing())
}

/// `value` (always, never or default) as auto-continue's choice for the Claude
/// chat `id`, from the card's tray, on the thread that asks: written here
/// ([autochat::console_auto], [Set-ChatqAutoChat](src/auto-continue.ps1)'s
/// port), else by the step `console-auto` where [autochat::needs_step] says
/// its inputs will not read, so PowerShell gives the words.
///
/// Deferred: DEFERRED.md "What the console still leaves to steps"
pub(crate) fn auto_whole(paths: &OverlayPaths, id: &str, title: &str, value: &str) -> Outcome {
    let args = json!({ "id": id, "title": title, "value": value });
    let env = Env::real(Flavour::Desktop);
    let act = ActEnv::new(paths.core.clone(), env.fl, env.zone);
    if autochat::needs_step(&act, value) {
        selflog::line("card: auto-continue: a step (an input that will not read)");
        return step_whole(paths, "console-auto", args, "Nothing set");
    }
    selflog::line("card: auto-continue: written here");
    outcome_of(&autochat::console_auto(&act, &args))
}

/// The step `op` run to its end on the thread that asks; `nothing` starts
/// what is said when the step itself failed.
fn step_whole(paths: &OverlayPaths, op: &str, args: Value, nothing: &str) -> Outcome {
    let failed = |e: String| Outcome::refused(format!("{nothing} - {e}"));
    let mut step = stepper(std::process::id());
    if let Err(e) = step.start(paths, op, args, Instant::now()) {
        return failed(e);
    }
    loop {
        if let Some(d) = step.poll(Flavour::Desktop) {
            return match ended(d) {
                Ok(a) => outcome_of(&a),
                Err(e) => failed(e),
            };
        }
        std::thread::sleep(POLL);
    }
}

/// The stepper of a Send, a job button or auto-continue's choice.
fn stepper(pid: u32) -> Stepper<AnySpawn, Acted> {
    Stepper::with(
        AnySpawn::os(),
        &list::powershell_51(),
        env!("CARGO_PKG_VERSION"),
        pid,
        STEP_MAX,
        acted_of,
    )
    .lane(STEP_LANE, 1)
}

/// What an ended step answered, or why it did not.
fn ended(d: ostep::Done<Acted>) -> Result<Acted, String> {
    match (d.killed, d.answer) {
        (None, Answer::Ok(a)) => Ok(a),
        (Some(why), _) => Err(format!("the helper step was killed ({why})")),
        (None, a) => Err(format!(
            "the helper step {}",
            a.reason().unwrap_or_default()
        )),
    }
}

/// The step `console-send`'s args ([Invoke-ChatOverlayConsoleSend](src/overlay-host.ps1)).
pub(super) fn step_args(req: &SendReq) -> Value {
    json!({
        "kind": if req.new_chat { "new" } else { "chat" },
        "id": req.id, "provider": req.provider, "path": req.path, "cwd": req.cwd,
        "title": req.title, "prompt": req.prompt, "mode": req.mode, "model": req.model,
        "notBefore": req.not_before.map(stamp_utc),
        "first": req.first, "sendNow": req.send_now, "files": req.files,
    })
}

/// What a Send, a job button or a step asks of the watcher
/// ([Request-ChatqWatcher](src/commands.ps1)): the wake written and a watcher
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
            (!r.alive && !r.spawned).then(|| {
                "the watcher did not start - chatqrun -Foreground in a shell shows why".into()
            })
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
/// ([Get-ChatqAutoConfig](src/auto-continue.ps1) keeps only those two; its
/// table is case-blind, as `$cfg.Chats[$id]` is).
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

/// What a running step is for.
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

    /// The start of what is said when the step itself failed.
    fn nothing(self) -> &'static str {
        match self {
            What::Send => "Nothing queued",
            What::Job => "Nothing changed",
        }
    }
}

/// What a job button's or Send's native write came to
/// ([Shell::native_run]): its words, the step to run instead, or why it
/// never ran.
pub(super) enum Native {
    Said(Outcome),
    /// a Send written here: its end in the window as a step's is
    Sent(Outcome),
    Step(&'static str, Value),
    Failed(worker::Failed),
}

/// What Send and the buttons keep between clicks.
pub(super) struct SendState {
    step: Option<Stepper<AnySpawn, Acted>>,
    running: Option<What>,
    timer: Timer,
    /// the last send: its route, whether it queued, its job's id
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
            step: None,
            running: None,
            timer: Timer::default(),
            last: String::new(),
            took: None,
            sent_at: None,
            writing: false,
            boxed: None,
            then_now: None,
            saving: None,
        }
    }

    /// A step runs: the word back says so (4.5).
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// The step that runs is a Send: its end empties the box, drops the
    /// staged files and keeps the new chat's folder, which a console that has
    /// ended would not do.
    pub fn sending(&self) -> bool {
        matches!(self.running, Some(What::Send))
    }

    /// Back and the hotkey wait: for a Send step, as [SendState::sending]
    /// says, and for a native write, which the console's end would cut off
    /// on its thread, losing the step it may leave the act to.
    pub fn holds_back(&self) -> bool {
        self.sending() || self.writing
    }
}

impl Shell {
    /// Send (`Invoke-ChatConsoleSend`): written here where
    /// [route] and the index allow, on a thread of its own (it copies files
    /// and can wait 3 s on a lock), else by the step.
    pub(super) fn send(&self, req: SendReq) -> Answered {
        if self.send.borrow().busy() {
            return self.answer("a moment", "dim");
        }
        self.send.borrow_mut().took = Some(req.prompt.clone());
        match route(&req) {
            Route::Native => {
                let core = self.paths.core.clone();
                self.native_run(What::Send, move || {
                    match send_here(&core, &req) {
                        Some(o) => {
                            selflog::line("console: send: written here");
                            Native::Sent(o)
                        }
                        None => {
                            selflog::line(
                                "console: send: a step (the index, the transcript, a file or a new chat's folder does not say)",
                            );
                            Native::Step("console-send", step_args(&req))
                        }
                    }
                })
            }
            Route::Step(why) => {
                selflog::line(&format!("console: send: a step ({why})"));
                self.step_start(What::Send, "console-send", step_args(&req))
            }
        }
    }

    /// The Send button (`Invoke-ChatConsoleSend`): what the new
    /// chat's form holds, as a [SendReq]. Its checks come in WPF's order and
    /// say WPF's words; the job's own refusals (an empty prompt, a mode or a
    /// model that is none) are New-ChatqJob's, said by [Shell::send].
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

    /// A Send done, by either route: its end in the window, the words, the
    /// watcher asked, the queue read again.
    fn sent(&self, route: &str, o: Outcome) {
        self.send.borrow_mut().last = format!(
            "{route}\t{}\t{}",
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

    /// What a queued Send leaves of the window, as the end of
    /// `Invoke-ChatConsoleSend` does: the new chat's folder kept (10), the
    /// form emptied and closed, its job picked in the queue so the details
    /// show it, the draft saved. WPF's Send ends inside the click; a step's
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

    /// `jobact:<what>[=<value>]:<job id>`: a job button, by the step
    /// `console-job` ([Invoke-ChatOverlayConsoleJob](src/overlay-host.ps1)).
    pub(super) fn job_act(&self, key: &str) -> Answered {
        let Some((what, value, id)) = job_key(key) else {
            return self.answer(&format!("no job button {key}"), "warn");
        };
        match what {
            "now" | "first" | "turn" | "cancel" | "requeue" | "mode" | "model" => {
                self.job_step(id, what, value, "")
            }
            "save" => self.job_step(id, what, "", value),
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
        self.job_step(id, "save", "", text)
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
            self.answered("save", self.job_step(&id, "now", "", ""));
        }
    }

    /// Deferred: DEFERRED.md "What the console still leaves to steps"
    pub(super) fn job_step(&self, id: &str, act: &str, value: &str, text: &str) -> Answered {
        if self.send.borrow().busy() {
            return self.answer("a moment", "dim");
        }
        if act == "save" {
            self.send.borrow_mut().saving = Some((id.to_string(), text.to_string()));
        }
        self.placed(id, act);
        let args = json!({ "id": id, "act": act, "value": value, "text": text });
        // native first: every button is answered here
        // ([chatq_overlay_collect::consolejob]); the step answers only a job
        // it leaves to PowerShell (a job with no history, a requeue whose
        // chat's transcript holds a list PowerShell reads member by member)
        let (core, act) = (self.paths.core.clone(), act.to_string());
        self.native_run(What::Job, move || {
            let env = Env::real(Flavour::Desktop);
            let acts = ActEnv::new(core, Flavour::Desktop, env.zone);
            match consolejob::answer(&acts, &args) {
                Some(a) => {
                    selflog::line(&format!("console: job {act}: written here"));
                    Native::Said(Outcome {
                        text: a.text,
                        tone: a.tone,
                        done: a.done,
                        wake: a.wake.map(str::to_string),
                        job: json!(a.job),
                    })
                }
                None => Native::Step("console-job", args),
            }
        })
    }

    /// A job button's write, on a thread of its own: it
    /// can wait 3 s on a lock, or read 4 MB of a transcript for a requeue.
    /// Busy meanwhile, as a step is, so another click is told to wait; a
    /// Back waits for it ([SendState::holds_back]).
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

    /// The write done: what it said, or the step it leaves the act to. A
    /// Back held for it goes now, or once that step has answered.
    fn native_said(&self, what: What, n: Native) {
        {
            let mut st = self.send.borrow_mut();
            st.running = None;
            st.writing = false;
        }
        self.under_way_now();
        match n {
            Native::Said(o) => {
                self.job_said(&o);
                self.run_waiting();
            }
            Native::Sent(o) => {
                self.sent("native", o);
                self.run_waiting();
            }
            Native::Failed(worker::Failed::NotStarted) => {
                self.step_said(what, Err(worker::Failed::NotStarted.why().into()));
            }
            // part of it may be written: not "Nothing queued"
            Native::Failed(f) => {
                self.outcome_said(what, Outcome::refused(f.said(what.nothing())));
                self.queue_read();
            }
            Native::Step(op, args) => self.answered("write", self.step_start(what, op, args)),
        }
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

    /// The step `op` started with `args`; one at a time.
    fn step_start(&self, what: What, op: &str, args: Value) -> Answered {
        let started = {
            let mut st = self.send.borrow_mut();
            if st.step.is_none() {
                let pid = std::process::id();
                // a console that was killed left its step files
                for gone in ostep::sweep(&self.paths, pid, sys::process_alive) {
                    selflog::line(&format!("console: swept {}", gone.display()));
                }
                st.step = Some(stepper(pid));
            }
            st.step
                .as_mut()
                .map(|s| s.start(&self.paths, op, args, Instant::now()))
        };
        match started {
            Some(Ok(())) => {
                selflog::line(&format!("console: step {op} started"));
                {
                    let mut st = self.send.borrow_mut();
                    st.running = Some(what);
                    st.timer
                        .start(TimerMode::Repeated, POLL, || with_shell(|s| s.send_poll()));
                }
                self.under_way_now();
                self.say(what.working(), "dim");
                Answered::Begun
            }
            Some(Err(e)) => {
                self.step_said(what, Err(e));
                Answered::Said
            }
            None => {
                self.step_said(what, Err("no step".into()));
                Answered::Said
            }
        }
    }

    /// The running step, once it has ended.
    fn send_poll(&self) {
        let (what, done) = {
            let mut st = self.send.borrow_mut();
            let Some(what) = st.running else {
                st.timer.stop();
                return;
            };
            (
                what,
                st.step.as_mut().and_then(|s| s.poll(Flavour::Desktop)),
            )
        };
        let Some(d) = done else { return };
        selflog::line(&format!(
            "console: step {} ended after {} ms, exit {}",
            d.op, d.ms, d.code
        ));
        let r = ended(d);
        {
            let mut st = self.send.borrow_mut();
            st.running = None;
            st.timer.stop();
        }
        self.under_way_now();
        self.step_said(what, r);
    }

    /// What a step came to: its words, the watcher it asked for, and what is
    /// drawn from the files it changed read again.
    fn step_said(&self, what: What, r: Result<Acted, String>) {
        let o = match r {
            Ok(a) => outcome_of(&a),
            Err(e) => Outcome::refused(format!("{} - {e}", what.nothing())),
        };
        self.outcome_said(what, o);
    }

    fn outcome_said(&self, what: What, o: Outcome) {
        match what {
            What::Send => self.sent("step", o),
            What::Job => self.job_said(&o),
        }
        // a Back that came while a Send step ran goes now ([Shell::back_request])
        self.run_waiting();
    }

    /// What a step asked of the watcher ([wake_watcher]); one that cannot be
    /// started is said at once.
    fn ask_watcher(&self, wake: &str) {
        if let Some(why) = wake_watcher(&self.paths.core, wake) {
            self.say(&why, "warn");
        }
    }

    /// What `text send` says: the last send's route (native or step), whether
    /// it queued or was refused, and its job's id, tab-separated.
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
    fn send_is_native_for_a_picked_chat_of_each_provider_with_or_without_files_and_links() {
        assert_eq!(route(&req()), Route::Native);
        for provider in ["Claude", "codex", "Codex", "antigravity", "copilotcli"] {
            let r = SendReq {
                provider: provider.into(),
                ..req()
            };
            assert_eq!(route(&r), Route::Native, "{provider}");
            // files and links are told apart on the disk, by [native_send]
            let files = SendReq {
                files: vec![r"C:\stage\a.png".into()],
                ..r.clone()
            };
            assert_eq!(route(&files), Route::Native, "{provider}");
            let link = SendReq {
                prompt: "see [the doc](a.md)".into(),
                ..r
            };
            assert_eq!(route(&link), Route::Native, "{provider}");
        }
    }

    #[test]
    fn a_new_chat_is_native_too_with_files_and_links() {
        let new = SendReq {
            new_chat: true,
            provider: "claude".into(),
            cwd: r"C:\work".into(),
            prompt: "Start here.".into(),
            ..SendReq::default()
        };
        assert_eq!(route(&new), Route::Native);
        let files = SendReq {
            files: vec![r"C:\stage\a.png".into()],
            ..new.clone()
        };
        assert_eq!(route(&files), Route::Native);
        let link = SendReq {
            prompt: "see [the doc](a.md)".into(),
            ..new.clone()
        };
        assert_eq!(route(&link), Route::Native);
        let named = SendReq {
            title: "see [the doc](a.md)".into(),
            ..new.clone()
        };
        assert_eq!(route(&named), Route::Native);
        // the new chat is Claude's whatever the list line says
        let blank = SendReq {
            provider: String::new(),
            ..new
        };
        assert_eq!(route(&blank), Route::Native);
    }

    #[test]
    fn send_is_a_step_for_each_thing_the_native_write_does_not_take() {
        // a chat of no provider is one the step finds the row of; of another,
        // one [native_send] refuses
        let of = |provider: &str| SendReq {
            provider: provider.into(),
            ..req()
        };
        assert_eq!(route(&of("")), Route::Step("not a chat a job can go into"));
        assert_eq!(route(&of("gemini")), Route::Native);
        // a bracket and a paren apart are no link
        let apart = SendReq {
            prompt: "a [b] (c)".into(),
            ..req()
        };
        assert_eq!(route(&apart), Route::Native);
    }

    #[test]
    fn the_step_is_given_what_the_native_write_would_have() {
        let at = DateTime::parse_from_rfc3339("2030-01-02T03:04:05Z")
            .unwrap()
            .with_timezone(&Utc);
        let r = SendReq {
            path: r"C:\x\a.jsonl".into(),
            cwd: r"D:\work".into(),
            mode: "plan".into(),
            model: "opus".into(),
            not_before: Some(at),
            first: true,
            files: vec!["a".into(), "b".into()],
            ..req()
        };
        let a = step_args(&r);
        assert_eq!(a["kind"], "chat");
        assert_eq!(a["id"], "0c0c1234-0c0c-40c0-80c0-0c0c0c0c0001");
        assert_eq!(a["notBefore"], "2030-01-02T03:04:05.0000000Z");
        assert_eq!(a["first"], true);
        assert_eq!(a["sendNow"], false);
        assert_eq!(a["files"], json!(["a", "b"]));
        assert_eq!(a["mode"], "plan");
        let new = step_args(&SendReq {
            new_chat: true,
            title: "a name".into(),
            ..SendReq::default()
        });
        assert_eq!(new["kind"], "new");
        assert_eq!(new["notBefore"], Value::Null);
        assert_eq!(new["title"], "a name");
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
    fn a_steps_answer_is_its_said_words_its_wake_and_its_job() {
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
            // a Claude or Codex row, files and links included, is written here
            assert_eq!(route(&sr), Route::Native, "{name}");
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
        assert_eq!(route(&r), Route::Native);
        let o = native_send(&ctx(&p, &st.env), &st.env, &r).expect("written here");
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
        assert_eq!(route(&r), Route::Native);
        let home = Some("C:\\codex-home");
        let c = Ctx {
            home,
            ..ctx(&p, &st.env)
        };
        let o = native_send(&c, &st.env, &r).expect("written here");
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
        let o = native_send(&ctx(&p, &st.env), &st.env, &picked).expect("written here");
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
        let o = native_send(&ctx(&p, &st.env), &st.env, &r).expect("written here");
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
        let o = native_send(&ctx(&p, &st.env), &st.env, &r).expect("refused here");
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
        // New-ChatqJob's refusal, said here once the folder is known
        let (st, p, r) = codex_stage("native-codex-refused", |w| {
            rollout(w, json!({ "type": "read-only" }))
        });
        let bad = SendReq {
            mode: "plan".into(),
            ..r
        };
        let o = native_send(&ctx(&p, &st.env), &st.env, &bad).expect("refused here");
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
        let e = native_send(&ctx(&p, &st.env), &st.env, &mk("  ", "", "")).unwrap();
        assert_eq!(
            (e.text.as_str(), e.tone, e.done),
            ("empty prompt - nothing queued", "warn", false)
        );
        assert_eq!(e.wake, None);
        let m = native_send(&ctx(&p, &st.env), &st.env, &mk("x", "a b", "")).unwrap();
        assert!(m.text.starts_with("-Model 'a b': "), "{}", m.text);
        let d = native_send(&ctx(&p, &st.env), &st.env, &mk("x", "", "read-only")).unwrap();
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
            let o = go(&unseen(provider, UNSEEN)).expect("said here");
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
        // a new chat is written here only under a lettered drive: a Mac's
        // folder is the step's
        if !cfg!(windows) {
            assert!(new.is_none());
            return;
        }
        let new = new.expect("written here");
        let sid = new.job["sessionId"].as_str().unwrap().to_string();
        assert_eq!(
            go(&unseen("claude", &sid)).unwrap().text,
            "this chat is made when #1 runs - write to it after that"
        );
        assert_eq!(go(&unseen("claude", UNSEEN)).unwrap().text, NO_ROW);
    }

    /// Get-ChatqRowById reads such a chat off its `-Path`, which the step does.
    #[test]
    fn a_codex_chat_the_index_has_not_seen_is_the_steps_while_its_rollout_is_there() {
        let (st, p, r) = codex_stage("native-codex-unseen", |w| {
            rollout(w, json!({ "type": "read-only" }))
        });
        let unseen = SendReq {
            id: UNSEEN.into(),
            ..r
        };
        for provider in ["codex", "Antigravity", "copilotcli"] {
            let there = SendReq {
                provider: provider.into(),
                ..unseen.clone()
            };
            assert!(
                native_send(&ctx(&p, &st.env), &st.env, &there).is_none(),
                "{provider}"
            );
        }
        std::fs::remove_file(&unseen.path).unwrap();
        let o = native_send(&ctx(&p, &st.env), &st.env, &unseen).expect("said here");
        assert_eq!(o.text, NO_ROW);
        assert!(names(&p.queue_dir()).is_empty());
    }

    /// New-ChatqJob refuses the provider and the words before it gives the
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
            let o = native_send(&ctx(&p, &st.env), &st.env, &r).expect("said here");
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
        let o = native_send(&ctx(&p, &st.env), &st.env, &r).expect("written here");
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
    fn a_send_to_an_antigravity_chat_is_written_here_and_one_with_no_folder_is_the_steps() {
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
        assert!(native_send(&ctx(&p, &st.env), &st.env, &r).is_none());
        put(
            &home.join("cache").join("last_conversations.json"),
            &json!({ st.work.to_string_lossy(): ID }).to_string(),
        );
        let o = native_send(&ctx(&p, &st.env), &st.env, &r).expect("written here");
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
        let o = native_send(&ctx(&p, &st.env), &st.env, &r).expect("written here");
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
                assert_eq!(route(&sr), Route::Native, "{name}");
                let o = native_send(&c, &env, &sr)
                    .unwrap_or_else(|| panic!("{name} ({fl:?}): left to the step"));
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
                    // the words and the job the step answers with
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
    /// against, as the step's is the user's home.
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
        assert_eq!(route(&r), Route::Native);
        let o = native_send(&ctx(&p, &env), &env, &r).expect("written here");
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
        let o = native_send(&ctx(&p, &env), &env, &new_req(&work, "Start here.\nsecond"))
            .expect("written here");
        assert_eq!(o.text, "queued #2 for 'Start here.'");
        // the home the user set goes on the job
        let mut c = ctx(&p, &env);
        c.home = Some("D:\\other-claude");
        let o = native_send(&c, &env, &new_req(&work, "again")).unwrap();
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
        let o = native_send(&ctx(&p, &env), &env, &r).expect("written here");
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
        let o = native_send(&ctx(&p, &env), &env, &r).expect("said here");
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
    fn a_new_chats_hidden_file_is_left_to_the_step_and_stays_where_it_is() {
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
        assert!(native_send(&ctx(&p, &env), &env, &r).is_none());
        assert!(shown.is_file() && hidden.is_file());
        assert!(names(&p.queue_dir()).is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn a_relative_folder_is_the_homes_as_the_steps_working_folder_is() {
        let (st, env) = new_stage("new-relative");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let work = st.work.to_string_lossy().into_owned();
        let o = native_send(&ctx(&p, &env), &env, &new_req("work", "x")).expect("written here");
        assert!(o.done, "{}", o.text);
        assert_eq!(o.job["cwd"], work);
        // another home is another folder
        let other = Env {
            user_home: st.work.clone(),
            ..env
        };
        let o = native_send(&ctx(&p, &other), &other, &new_req("work", "x")).unwrap();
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
        let o = native_send(&ctx(&p, &st.env), &st.env, &r).expect("written here");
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
        let o = native_send(&ctx(&p, &st.env), &st.env, &r).expect("said here");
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
        let go = |req: SendReq| native_send(&ctx(&p, &env), &env, &req).unwrap();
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

    #[test]
    fn a_new_chat_in_a_folder_rust_does_not_read_as_powershell_does_is_the_steps() {
        let (st, env) = new_stage("new-step");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        for odd in [r"\\server\share\x", "C:proj", r"C:\a:b"] {
            let r = new_req(odd, "x");
            assert_eq!(route(&r), Route::Native);
            assert!(native_send(&ctx(&p, &env), &env, &r).is_none(), "{odd}");
        }
        // a first line 5.1 (the step's PowerShell) may read otherwise than
        // this crate does: the console is Desktop, as [Shell::send] has it
        assert_eq!(env.fl, Flavour::Desktop);
        let r = new_req(&st.work.to_string_lossy(), "a\u{600}b");
        assert!(native_send(&ctx(&p, &env), &env, &r).is_none());
        assert!(names(&p.queue_dir()).is_empty());
    }

    #[test]
    fn a_source_it_cannot_be_sure_of_is_left_to_the_step_and_nothing_is_written() {
        let st = stage("native-leave");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        // a folder: Move-Item and Copy-Item do other things with it
        let folder = st.root.join("staged").join("a-folder");
        std::fs::create_dir_all(&folder).unwrap();
        let r = picked(&st, "x", vec![&folder]);
        assert!(native_send(&ctx(&p, &st.env), &st.env, &r).is_none());
        // a link to a name Windows keeps for a device
        let r = picked(&st, "![x](nul)", vec![]);
        assert!(native_send(&ctx(&p, &st.env), &st.env, &r).is_none());
        assert!(folder.is_dir());
        assert!(names(&p.queue_dir()).is_empty());
    }

    #[test]
    fn a_new_chats_folder_is_tested_here_only_on_a_fixed_drive() {
        let home = Path::new(r"E:\Users\me");
        // its own letter, else the one it is made absolute against
        assert_eq!(folder_drive(r"D:\work", home), Some('D'));
        assert_eq!(folder_drive("d:/work", home), Some('d'));
        assert_eq!(folder_drive("proj", home), Some('E'));
        assert_eq!(folder_drive(r"\proj", home), Some('E'));
        assert_eq!(folder_drive(r"C:proj", home), Some('C'));
        // no folder, a UNC or device path: the core's own answer
        assert_eq!(folder_drive("", home), None);
        assert_eq!(folder_drive(r"\\server\share", home), None);
        assert_eq!(folder_drive(r"\\?\C:\x", home), None);
        assert_eq!(folder_drive("proj", Path::new(r"\\server\home")), None);
        // the rest is drive letters, which Windows alone has
        #[cfg(windows)]
        not_tested_on_a_drive_that_is_not_there();
    }

    /// A drive that is not there is not fixed, so a new chat's folder on it
    /// is not tested on the write thread.
    #[cfg(windows)]
    fn not_tested_on_a_drive_that_is_not_there() {
        let free = ('D'..='Z')
            .find(|l| !Path::new(&format!("{l}:\\")).exists())
            .expect("a drive letter is free");
        let (st, env) = new_stage("new-drive");
        let p = Paths::new(st.root.join("data-root").to_str().unwrap());
        let r = new_req(&format!("{free}:\\x"), "x");
        assert!(!chatq_overlay_collect::sys::is_fixed_drive(free));
        assert!(native_send(&ctx(&p, &env), &env, &r).is_none());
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
