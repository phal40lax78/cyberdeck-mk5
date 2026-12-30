//! A finished job queued again: the job as its file holds it now, over
//! [update_job], with the landed-prompt check of a chat's transcript,
//! Claude's, Codex's or Antigravity's ([prompt_landed]). The console's Requeue
//! button (the collector's `requeue`, no mode) is one caller; a phone's retry
//! and allow are the other ([crate::phonejob]), with a mode and a job already
//! judged. Vector: native/vectors/jobs-reset.json.
//!
//! What it does not decide, [Reset::Step], the job left as it is: a prompt
//! file that will not read, a job whose file is gone or twice there, and one
//! that changed since it was judged. What differs from the PowerShell the
//! vectors are of, on purpose: a job with no `history` gets one; a transcript
//! line that is a list of records says nothing, as at a run's end; the job is
//! the file's as it is now, not the caller's copy, which the watcher may have
//! moved on since (a running job is not put back in the queue); and a job
//! removed in the moment between finding it and saving it is not made again
//! (only a job still there is saved).

use crate::jobedit::mode_refusal;
use crate::jobs::{Updated, is_continue, set_prop, state_in, update_job};
use crate::json::{get, to_ps_string, truthy};
use crate::paths::{self, Paths};
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_utc};
use crate::transcript::{net_trim, prompt_landed};
use crate::{log, utf8};
use regex::Regex;
use serde_json::{Value, json};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// The dot between the parts of a line
const DOT: char = '\u{00B7}';

/// The states a job can be queued again from.
const FINISHED: [&str; 4] = ["failed", "needs-input", "done", "skipped"];

/// Where the job is, as which PowerShell reads it, and the clock.
pub struct Env<'a> {
    pub p: &'a Paths,
    pub fl: Flavour,
    pub zone: Zone,
    pub now: Instant,
}

/// What [judge] came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Judged {
    /// it would be queued; whether its prompt had already reached the chat
    Landed(bool),
    /// The requeue's refusal
    Refused(String),
    /// Not decided: the job is left as it is.
    Step,
}

/// What [reset_job] came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Reset {
    /// queued again, `queued` with `requeued`; whether its prompt had
    /// already reached the chat, so that it goes as `continue`
    Queued(bool),
    /// not finished, or a mode its provider does not take: nothing written,
    /// the job as its file has it ([judge] words why)
    Refused(Value),
    /// Not decided: nothing written.
    Step,
}

/// A job a caller has judged already: the job as it read it, and [judge]'s
/// `Landed` of it.
#[derive(Clone, Debug)]
pub struct Known {
    pub job: Value,
    pub landed: bool,
}

/// The refusal for a job that is not finished.
pub fn refusal(job: &Value) -> String {
    format!(
        "#{} is {} - nothing to requeue",
        to_ps_string(get(Some(job), "seq")),
        to_ps_string(get(Some(job), "state"))
    )
}

/// The requeue's two refusals, in order: the state, then `mode` for the job's
/// provider.
fn refused(job: &Value, mode: &str) -> Option<String> {
    if !state_in(job, &FINISHED) {
        return Some(refusal(job));
    }
    let why = mode_refusal(&to_ps_string(get(Some(job), "provider")), mode)?;
    Some(format!("#{}: {why}", to_ps_string(get(Some(job), "seq"))))
}

/// The head the queue wrote, which is taken off the prompt:
/// `^\s*<!--\s*chatq:.*?-->`, one line or many.
static HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)\A\s*<!--\s*chatq:.*?-->").expect("the head pattern is valid")
});

/// The prompt of `job`: the prompt file as it is now, the head and the white
/// space round it gone; empty where the file is not there, or not a file: a job
/// naming no promptFile names the queue folder itself. None where the
/// file will not read.
fn read_prompt(p: &Paths, job: &Value, fl: Flavour) -> Option<String> {
    let name = to_ps_string(get(Some(job), "promptFile"));
    let file = PathBuf::from(paths::join(&p.queue, &name));
    if !file.is_file() {
        return Some(String::new());
    }
    let (text, _) = utf8::read_text(&fs::read(&file).ok()?, fl);
    // the head taken off: TrimStart of the byte order mark, the head, Trim
    let t = text.trim_start_matches('\u{FEFF}');
    Some(net_trim(&HEAD.replace(t, "")).to_string())
}

/// Whether the prompt of `job` reached its chat, as the requeue asks it:
/// never for a job parked behind a question (`result.behindAsk`: it never
/// went in), else yes for one `needs-input` or `done` or already retried as
/// `continue`, else by the transcript, looked for from its start, a job that
/// never started from its end - from nothing, any earlier turn opening with
/// the same words would read as the prompt landed. None where the prompt file
/// will not read.
fn reached(env: &Env, job: &Value) -> Option<bool> {
    if truthy(get(get(Some(job), "result"), "behindAsk")) {
        return Some(false);
    }
    if state_in(job, &["needs-input", "done"]) || is_continue(get(Some(job), "retryAs")) {
        return Some(true);
    }
    let prompt = read_prompt(env.p, job, env.fl)?;
    let from = match get(Some(job), "startedAt") {
        v if truthy(v) => v,
        _ => get(Some(job), "endedAt"),
    };
    let path = to_ps_string(get(Some(job), "path"));
    let since = date_of_in(from, env.fl, env.zone);
    let provider = to_ps_string(get(Some(job), "provider"));
    Some(prompt_landed(
        Path::new(&path),
        &prompt,
        since,
        &provider,
        env.fl,
        env.zone,
    ))
}

/// The requeue's checks of `job` for `mode` (empty for none) and its
/// `Landed`, nothing written.
pub fn judge(env: &Env, job: &Value, mode: &str) -> Judged {
    if let Some(why) = refused(job, mode) {
        return Judged::Refused(why);
    }
    reached(env, job).map_or(Judged::Step, Judged::Landed)
}

/// What the edit of [reset_job] decided.
enum Out {
    Queued(bool),
    Refused,
    Step,
}

/// The requeue's changes to `job`, and the state move's.
fn requeue(env: &Env, job: &mut Value, mode: &str, known: Option<&Known>) -> Out {
    // judged on another job than the file has now: the mode and `Landed` of
    // that one are not this one's. The whole job, as a mode or a sandbox
    // raised meanwhile leaves its mark as it was
    if known.is_some_and(|k| k.job != *job) {
        return Out::Step;
    }
    if refused(job, mode).is_some() {
        return Out::Refused;
    }
    if !mode.is_empty() {
        set_prop(job, "mode", json!(mode));
    }
    // a list as it is, none a new one, anything else (null too) a list of one
    let mut history = match get(Some(job), "history") {
        None => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        Some(x) => vec![x.clone()],
    };
    // a known `Landed` is taken: the transcript is not read twice
    let Some(landed) = known.map(|k| k.landed).or_else(|| reached(env, job)) else {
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
    history.push(json!({ "at": stamp_utc(env.now), "state": "queued", "why": "requeued" }));
    set_prop(job, "history", Value::Array(history));
    Out::Queued(landed)
}

/// The job with this id queued again in `mode`: written over the file that
/// holds it, and the line of jobs.log (a failed append let go) after it. With
/// `known`, only the job as it was judged is written, else [Reset::Step].
pub fn reset_job(env: &Env, id: &str, mode: &str, known: Option<&Known>) -> io::Result<Reset> {
    let mut out = Out::Step;
    let updated = update_job(env.p, id, env.fl, |job| {
        out = requeue(env, job, mode, known);
        matches!(out, Out::Queued(_))
    })?;
    Ok(match (updated, out) {
        (Updated::Saved(job), Out::Queued(landed)) => {
            let line = format!(
                "#{} queued - requeued {DOT} {}",
                to_ps_string(get(Some(&job), "seq")),
                to_ps_string(get(Some(&job), "title"))
            );
            let _ = log::add_log_line_in(&env.p.log_dir(), "jobs.log", &line, env.now, env.zone);
            Reset::Queued(landed)
        }
        (Updated::Declined(job), Out::Refused) => Reset::Refused(job),
        _ => Reset::Step,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data/ with one failed job whose transcript is gone.
    fn made(name: &str) -> (PathBuf, Paths, Value) {
        let root =
            std::env::temp_dir().join(format!("chatq-requeue-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let p = Paths::new(root.to_str().unwrap());
        fs::create_dir_all(p.queue_dir()).unwrap();
        let job = json!({
            "id": "j1", "seq": 4, "state": "failed", "title": "T", "provider": "claude",
            "mode": "plan", "promptFile": "none.md", "path": "no-such-transcript",
            "history": []
        });
        fs::write(p.queue_dir().join("j1.json"), job.to_string()).unwrap();
        (root, p, job)
    }

    fn env(p: &Paths) -> Env<'_> {
        Env {
            p,
            fl: Flavour::Core,
            zone: Zone::Local,
            now: Instant::default(),
        }
    }

    #[test]
    fn a_job_judged_already_is_written_with_that_landed() {
        let (root, p, job) = made("known");
        // the transcript is gone: read now, it would not be landed
        assert_eq!(judge(&env(&p), &job, ""), Judged::Landed(false));
        let known = Known { job, landed: true };
        let got = reset_job(&env(&p), "j1", "", Some(&known)).unwrap();
        assert_eq!(got, Reset::Queued(true));
        let jobs = crate::jobs::read_jobs(&p.queue_dir(), Flavour::Core);
        assert_eq!(jobs[0]["retryAs"], "continue");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_job_changed_since_it_was_judged_is_not_written() {
        let (root, p, job) = made("changed");
        // only its mode: attempts, state and endedAt, a job's mark, stay
        let mut raised = job.clone();
        raised["mode"] = json!("bypassPermissions");
        let file = p.queue_dir().join("j1.json");
        fs::write(&file, raised.to_string()).unwrap();
        let known = Known { job, landed: true };
        let got = reset_job(&env(&p), "j1", "", Some(&known)).unwrap();
        assert_eq!(got, Reset::Step);
        assert_eq!(fs::read_to_string(&file).unwrap(), raised.to_string());
        assert!(!p.log_dir().join("jobs.log").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_job_with_no_history_gets_one() {
        let (root, p, mut job) = made("no-history");
        job.as_object_mut().unwrap().remove("history");
        fs::write(p.queue_dir().join("j1.json"), job.to_string()).unwrap();
        assert_eq!(judge(&env(&p), &job, ""), Judged::Landed(false));
        let got = reset_job(&env(&p), "j1", "", None).unwrap();
        assert_eq!(got, Reset::Queued(false));
        let jobs = crate::jobs::read_jobs(&p.queue_dir(), Flavour::Core);
        assert_eq!(jobs[0]["history"][0]["why"], "requeued");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_job_parked_behind_a_question_continues_with_its_whole_prompt() {
        let (root, p, mut job) = made("behind");
        job["state"] = json!("needs-input");
        job["result"] = json!({"kind": "needs-input", "behindAsk": true});
        fs::write(p.queue_dir().join("j1.json"), job.to_string()).unwrap();
        // needs-input alone would be landed: this one never went in
        let got = reset_job(&env(&p), "j1", "", None).unwrap();
        assert_eq!(got, Reset::Queued(false));
        let jobs = crate::jobs::read_jobs(&p.queue_dir(), Flavour::Core);
        assert_eq!(jobs[0]["retryAs"], "full");
        let _ = fs::remove_dir_all(&root);
    }
}
