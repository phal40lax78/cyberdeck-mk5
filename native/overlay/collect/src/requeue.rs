//! A finished job queued again, as the console's Requeue button does it:
//! [Reset-ChatqJob](src/commands.ps1) over [chatq_core::jobs::update_job]
//! (the job as its file holds it now), with [Test-ChatqPromptLanded](src/queue.ps1) for a
//! chat's transcript, Claude's, Codex's or Antigravity's ([prompt_landed]). Vector:
//! native/vectors/jobs-reset.json.
//!
//! What it leaves to the step, [Reset::Step]: a transcript line that is a
//! list of records (read member by member), in a Codex chat also a `payload`
//! that is a list, or a `content` with a list among its parts (PowerShell's
//! member enumeration reads each of them, this does not), a prompt file that
//! will not read, a job with no `history`
//! (Set-ChatqJobState throws there, before the save), and a job whose file is
//! gone or twice there. What differs from PowerShell, on
//! purpose: the job is the file's as it is now, not the caller's copy, which
//! the watcher may have moved on since (a running job is not put back in the
//! queue); and a job removed in the moment between finding it and saving it is
//! not made again (Set-ChatqJobState saves without `-Existing`). `-Mode` is
//! not ported: the console passes none.

use crate::actions::ActEnv;
use crate::tail::net_trim;
use chatq_core::jobs::{Updated, is_continue, set_prop, state_in, update_job};
use chatq_core::json::{get, to_ps_string, truthy};
use chatq_core::paths::{self, Paths};
use chatq_core::runenv::Cli;
use chatq_core::time::{Flavour, Instant, date_of_in, stamp_utc};
use chatq_core::transcript::prompt_landed_judged;
use chatq_core::{log, utf8};
use regex::Regex;
use serde_json::{Value, json};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// `$script:ChatqDot`
const DOT: char = '\u{00B7}';

/// The states a job can be queued again from, Reset-ChatqJob's own list.
const FINISHED: [&str; 4] = ["failed", "needs-input", "done", "skipped"];

/// What [reset_job] came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Reset {
    /// queued again, `queued` with `requeued`; whether its prompt had
    /// already reached the chat, so that it goes as `continue`
    Queued(bool),
    /// not finished, nothing to queue: the job as its file has it
    Refused(Value),
    /// Not decided here, the step answers.
    Step,
}

/// Reset-ChatqJob's `Error` for a job that is not finished, `job` as
/// [Reset::Refused] has it.
pub fn refusal(job: &Value) -> String {
    format!(
        "#{} is {} - nothing to requeue",
        to_ps_string(get(Some(job), "seq")),
        to_ps_string(get(Some(job), "state"))
    )
}

/// The head the queue wrote, which [Remove-ChatqPromptHeader](src/queue.ps1)
/// takes off: `^\s*<!--\s*chatq:.*?-->`, one line or many.
static HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)\A\s*<!--\s*chatq:.*?-->").expect("the head pattern is valid")
});

/// [Read-ChatqPrompt](src/queue.ps1) of `job`: the prompt file as it is now,
/// the head and the white space round it gone; empty where the file is not
/// there, or not a file: a job naming no promptFile names the queue folder
/// itself. None where the step is to read it: the file will not read.
fn read_prompt(p: &Paths, job: &Value, fl: Flavour) -> Option<String> {
    let name = to_ps_string(get(Some(job), "promptFile"));
    let file = PathBuf::from(paths::join(&p.queue, &name));
    if !file.is_file() {
        return Some(String::new());
    }
    let (text, _) = utf8::read_text(&fs::read(&file).ok()?, fl);
    // Remove-ChatqPromptHeader: TrimStart of the byte order mark, the head, Trim
    let t = text.trim_start_matches('\u{FEFF}');
    Some(net_trim(&HEAD.replace(t, "")).to_string())
}

/// [Test-ChatqPromptLanded](src/queue.ps1): whether the chat at `path` holds
/// a turn of the user's that opens with the first 60 characters of `prompt`
/// (white space made one space), or, for a Codex chat (`codex`), holds them
/// anywhere (the IDE wraps its prompts in context), among the last 40 of the
/// last 4 MB with no tool result, and none stamped more than 5 seconds
/// before `since` where there is one. Where there is none, the turn is any
/// one in that stretch. A Codex turn is a line holding `"role":"user"`, else
/// `"role": "user"` (the first of the two the text has at all, as
/// Get-ChatJsonLines takes it), its words the `input_text` parts of
/// `payload.content`; a Claude turn a `"type":"user"` line. None where a
/// line is a list of records, which PowerShell reads member by member (a
/// list of one on 5.1 is read as its record) and this does not. The reading
/// is chatq-core's ([prompt_landed_judged]), the one body chatqd's post-run
/// reads too (it goes on past such a line).
fn prompt_landed(
    path: &str,
    prompt: &str,
    since: Option<Instant>,
    cli: Cli,
    act: &ActEnv,
) -> Option<bool> {
    prompt_landed_judged(Path::new(path), prompt, since, cli, act.fl, act.zone)
}

/// Whether the prompt of `job` reached its chat, as Reset-ChatqJob asks it:
/// never for a job parked behind a question (`result.behindAsk`: it never
/// went in), else yes for one `needs-input` or `done` or already retried as
/// `continue`, else by the transcript, looked for from its start, a job that
/// never started from its end - from nothing, any earlier turn opening with
/// the same words would read as the prompt landed. None where the step
/// decides.
fn reached(act: &ActEnv, job: &Value) -> Option<bool> {
    if truthy(get(get(Some(job), "result"), "behindAsk")) {
        return Some(false);
    }
    if state_in(job, &["needs-input", "done"]) || is_continue(get(Some(job), "retryAs")) {
        return Some(true);
    }
    let prompt = read_prompt(&act.paths, job, act.fl)?;
    let cli = Cli::of(&to_ps_string(get(Some(job), "provider")));
    let from = match get(Some(job), "startedAt") {
        v if truthy(v) => v,
        _ => get(Some(job), "endedAt"),
    };
    let path = to_ps_string(get(Some(job), "path"));
    prompt_landed(&path, &prompt, date_of_in(from, act.fl, act.zone), cli, act)
}

/// What the edit of [reset_job] decided.
enum Out {
    Queued(bool),
    Refused,
    Step,
}

/// Reset-ChatqJob's changes to `job`, and Set-ChatqJobState's.
fn requeue(act: &ActEnv, job: &mut Value, now: Instant) -> Out {
    if !state_in(job, &FINISHED) {
        return Out::Refused;
    }
    // @($Job.history): a list as it is, anything else (null too) a list of one
    let mut history = match get(Some(job), "history") {
        None => return Out::Step,
        Some(Value::Array(a)) => a.clone(),
        Some(x) => vec![x.clone()],
    };
    let Some(landed) = reached(act, job) else {
        return Out::Step;
    };
    set_prop(
        job,
        "retryAs",
        json!(if landed { "continue" } else { "full" }),
    );
    // asked for by you: sent even if the chat has moved on since
    set_prop(job, "autoContinue", json!(false));
    set_prop(job, "deferUntil", Value::Null);
    set_prop(job, "deferredSince", Value::Null);
    // asked for by hand: the retry counts start over
    set_prop(job, "retryAt", Value::Null);
    set_prop(job, "noProgress", json!(0));
    set_prop(job, "netRetries", json!(0));
    if truthy(get(Some(job), "limitTries")) {
        set_prop(job, "limitTries", json!(0));
    }
    set_prop(job, "state", json!("queued"));
    history.push(json!({ "at": stamp_utc(now), "state": "queued", "why": "requeued" }));
    set_prop(job, "history", Value::Array(history));
    Out::Queued(landed)
}

/// [Reset-ChatqJob](src/commands.ps1) of the job with this id: written over
/// the file that holds it, and the line of jobs.log
/// ([Set-ChatqJobState](src/queue.ps1)'s, a failed append let go) after it.
pub fn reset_job(act: &ActEnv, id: &str) -> io::Result<Reset> {
    let now = (act.now)();
    let mut out = Out::Step;
    let updated = update_job(&act.paths, id, act.fl, |job| {
        out = requeue(act, job, now);
        matches!(out, Out::Queued(_))
    })?;
    Ok(match (updated, out) {
        (Updated::Saved(job), Out::Queued(landed)) => {
            let line = format!(
                "#{} queued - requeued {DOT} {}",
                to_ps_string(get(Some(&job), "seq")),
                to_ps_string(get(Some(&job), "title"))
            );
            let _ = log::add_log_line_in(&act.paths.log_dir(), "jobs.log", &line, now, act.zone);
            Reset::Queued(landed)
        }
        (Updated::Declined(job), Out::Refused) => Reset::Refused(job),
        _ => Reset::Step,
    })
}
