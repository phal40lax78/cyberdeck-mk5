//! What [New-ChatqJob](src/commands.ps1) is given for a chat it is asked to
//! continue, and what it computes for one: the index's row
//! ([Get-ChatIndex](src/core.ps1), [Get-ChatqRowById](src/commands.ps1)),
//! the claude `Describe` of [src/providers.ps1] for a chat the index does
//! not hold yet, [Get-ChatqJobInfo](src/commands.ps1) (with
//! [Get-ChatqClaudeMeta](src/queue.ps1) less its last turn) and
//! [Get-ChatqRestartPrompt](src/queue.ps1). The rows are
//! [chatq_core::jobstore::NewRow]s, which [chatq_core::jobstore::create_job]
//! writes. Vector: native/vectors/overlay-jobrow.json.
//!
//! [Invoke-ChatqContinueChats](src/commands.ps1) ([continue_chats]) and
//! [Request-ChatqWatcher](src/commands.ps1) ([request_watcher]) put them
//! together.
//!
//! A Codex chat's info ([codex_info]) and the pick by provider
//! ([chat_info]) are chatq-core's ([chatq_core::codexinfo]). Vector:
//! native/vectors/overlay-jobrow.json, kind `codexinfo`.
//!
//! Not ported: the First and Last previews of a described row (no job
//! reads them), and the request's `Respawned` and `At`,
//! which only [Test-ChatqWatcherRequest](src/commands.ps1)'s later looks use
//! ([crate::actions::ask_watch] has its own).

use crate::actions::ActEnv;
use crate::tail::{net_trim, squash};
use crate::types::{CutOff, Env, RestartTask};
use chatq_core::jobs::get_jobs;
use chatq_core::jobstore::{CONTINUE_TEXT, Info, Kind, NewJob, NewRow, create_job};
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use chatq_core::paths::Paths;
use regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

// the index and its reads moved to chatq-core ([chatq_core::live::index])
pub use chatq_core::live::index::{IndexRow, index_rows};

// ---------------------------------------------------------------- the row

/// [Get-ChatqRowById](src/commands.ps1): the index's row for a chat known by
/// its id (`provider` empty for any), else a Claude chat described from its
/// transcript. chatq-core's ([chatq_core::autoscan::row::row_by_id]), which
/// chatqd's auto scan reads the chat by too.
pub fn row_by_id(
    p: &Paths,
    env: &Env,
    id: &str,
    provider: &str,
    path: &str,
    cwd: &str,
) -> Option<NewRow> {
    chatq_core::autoscan::row::row_by_id(p, &env.auto(), id, provider, path, cwd)
}

/// The claude provider's `Describe` ([src/providers.ps1]) of the transcript
/// at `path`: chatq-core's ([chatq_core::autoscan::row::describe_claude]).
pub fn describe_claude(path: &Path, env: &Env) -> Option<NewRow> {
    chatq_core::autoscan::row::describe_claude(path, &env.auto())
}

// ---------------------------------------------------------------- the info

/// [Get-ChatqJobInfo](src/commands.ps1) of a Claude chat: where it ran and
/// in which mode, and the model it last ran on. Err is the PowerShell's
/// `Error`. chatq-core's ([chatq_core::autoscan::row::job_info]). A Codex
/// chat's is [codex_info]'s; [chat_info] picks.
pub fn job_info(row: &NewRow, env: &Env) -> Result<Info, String> {
    chatq_core::autoscan::row::job_info(row, &env.auto())
}

// ---------------------------------------------------------------- a Codex chat's info

pub(crate) use chatq_core::codexinfo::convert_codex_sandbox;

/// [chatq_core::codexinfo::codex_info] with the collector's readers.
pub fn codex_info(row: &NewRow, env: &Env) -> Option<Result<Info, String>> {
    chatq_core::codexinfo::codex_info(row, &env.auto())
}

/// [chatq_core::codexinfo::chat_info] with the collector's readers: None
/// where the step is to answer.
pub fn chat_info(p: &Paths, row: &NewRow, env: &Env) -> Option<Result<Info, String>> {
    chatq_core::codexinfo::chat_info(p, row, &env.auto())
}

// ---------------------------------------------------------------- the restart prompt

/// One of a restart's background tasks as the prompt names it: its kind
/// (`command` for a shell, `task` for one it does not know), then its note, or its id,
/// cut to 80 characters. A cut that falls inside a surrogate pair drops the
/// lone half (PowerShell keeps it).
fn task_name(t: &RestartTask) -> String {
    let kind = if ieq(&t.kind, "workflow") || ieq(&t.kind, "agent") {
        t.kind.as_str()
    } else if ieq(&t.kind, "shell") {
        "command"
    } else {
        "task"
    };
    let raw = if t.note.is_empty() { &t.id } else { &t.note };
    let mut note = net_trim(&squash(raw)).to_string();
    let units: Vec<u16> = note.encode_utf16().collect();
    if units.len() > 80 {
        let mut cut = &units[..79];
        if cut.last().is_some_and(|u| (0xD800..0xDC00).contains(u)) {
            cut = &cut[..78];
        }
        note = format!(
            "{}...",
            String::from_utf16_lossy(cut).trim_end_matches(char::is_whitespace)
        );
    }
    format!("{kind} \"{note}\"")
}

/// [Get-ChatqRestartPrompt](src/queue.ps1): the prompt that continues a chat
/// a window's restart cut off: how the window went (its `cause`), whether
/// that was mid-turn, the background work it took with it, and the words
/// Claude Code's own continue uses.
pub fn restart_prompt(row: &CutOff) -> String {
    let end = format!(
        "which ended its process{}.",
        if row.mid { " mid-turn" } else { "" }
    );
    let mut say = if ieq(&row.cause, "oom") {
        format!("VS Code ran out of memory while this chat worked, {end}")
    } else if ieq(&row.cause, "crash") {
        format!("VS Code crashed while this chat worked, {end}")
    } else {
        format!("The VS Code window this chat ran in restarted while it worked, {end}")
    };
    let names: Vec<String> = row.tasks.iter().map(task_name).collect();
    if let Some((last, rest)) = names.split_last() {
        let list = if rest.is_empty() {
            last.clone()
        } else {
            format!("{} and {last}", rest.join(", "))
        };
        say.push_str(&format!(
            " Your background {list} did not finish: resuming the chat does not bring background work back, so start again whatever of it is still needed."
        ));
    }
    format!("{say} {CONTINUE_TEXT}")
}

// ---------------------------------------------------------------- the jobs

/// What [Invoke-ChatqContinueChats](src/commands.ps1) answers.
#[derive(Clone, Debug, Default)]
pub struct Continued {
    /// the job records, in the items' order
    pub queued: Vec<Value>,
    /// the session ids that had a job queued or running already
    pub had: Vec<String>,
    /// `"<title>: <why>"`
    pub fails: Vec<String>,
}

/// `$u -notmatch '^h\d+$'`: "h<host pid>" stands in for a message with no
/// uuid, which nothing can be compared with.
static NO_UUID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^h\d+\n?$").expect("no-uuid regex"));

/// [Invoke-ChatqContinueChats](src/commands.ps1): one job for each chat a
/// limit, a 529 or a window's restart stopped - `items`' `id`, `title`,
/// `path` and `cwd`, and for a restart (`why`) its `limit_uuid`, `cause`,
/// `mid` and `tasks`. A chat that has a job queued or running is left alone
/// and named in `had`, one that is not found, or whose job is refused, in
/// `fails`. A restart's job is a prompt that says what the restart took
/// ([restart_prompt]) with the cut-off's message uuid, a continue is the bare
/// one. The watcher is not asked: a caller does that once, with
/// [request_watcher], when `queued` is not empty.
pub fn continue_chats(act: &ActEnv, env: &Env, items: &[CutOff]) -> Continued {
    let mut out = Continued::default();
    let mut taken: HashSet<String> = HashSet::new();
    for j in get_jobs(&act.paths.queue_dir(), act.fl, act.zone) {
        let state = to_ps_string(get(Some(&j), "state"));
        let sid = get(Some(&j), "sessionId");
        if (ieq(&state, "queued") || ieq(&state, "running")) && truthy(sid) {
            taken.insert(to_ps_string(sid).to_lowercase());
        }
    }
    // `$env:CLAUDE_CONFIG_DIR`: only when the user set one
    let home = (act.respawn.env)("CLAUDE_CONFIG_DIR").filter(|h| !h.is_empty());
    for i in items {
        let key = i.id.to_lowercase();
        if !i.id.is_empty() && taken.contains(&key) {
            out.had.push(i.id.clone());
            continue;
        }
        let Some(row) = row_by_id(&act.paths, env, &i.id, "claude", &i.path, &i.cwd) else {
            out.fails.push(format!("{}: not found", i.title));
            continue;
        };
        let restart = ieq(&i.why, "restart");
        let mut set = Vec::new();
        if restart && !i.limit_uuid.is_empty() && !NO_UUID.is_match(&i.limit_uuid) {
            set.push((
                "restartUuid".to_string(),
                Value::String(i.limit_uuid.clone()),
            ));
        }
        let made = job_info(&row, env).and_then(|info| {
            let prompt = if restart {
                restart_prompt(i)
            } else {
                String::new()
            };
            let job = NewJob {
                row: &row,
                info: &info,
                kind: if restart {
                    Kind::Prompt
                } else {
                    Kind::Continue
                },
                prompt: &prompt,
                rule: if restart { "restart" } else { "continue" },
                no_links: restart,
                set,
                log_note: restart.then_some("after a restart"),
                home: home.as_deref(),
                mode: None,
                model: None,
            };
            create_job(&act.paths, &job, act.fl, act.zone, (act.now)())
        });
        match made {
            Ok(c) => {
                out.queued.push(c.job);
                taken.insert(key);
            }
            Err(e) => out.fails.push(format!("{}: {e}", i.title)),
        }
    }
    out
}

/// What [Request-ChatqWatcher](src/commands.ps1) found and did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Requested {
    /// a watcher held the lock when asked
    pub alive: bool,
    /// a watcher was started (not that one came up)
    pub spawned: bool,
}

/// [Request-ChatqWatcher](src/commands.ps1): the wake (`poke`, or `now`) is
/// written, one write, and a watcher is started
/// ([crate::respawn::start_process]) only when none held the lock. It never
/// waits. A test's [crate::respawn::Respawn] `spawn` records the launch where
/// a watcher would have started. Err where the wake cannot be written, as
/// PowerShell's throws, before anything is started.
pub fn request_watcher(act: &ActEnv, wake: &str) -> Result<Requested, String> {
    let alive = crate::watch::alive(&act.paths.lock());
    std::fs::create_dir_all(&act.paths.data).map_err(|e| e.to_string())?;
    chatq_core::fsx::write_ascii_line(&act.paths.wake(), wake).map_err(|e| e.to_string())?;
    let spawned = !alive && crate::respawn::start_process(act);
    Ok(Requested { alive, spawned })
}
