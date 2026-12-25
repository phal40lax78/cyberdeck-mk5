//! `queue_list` and `job_log`: the prompts
//! chatq queued to send when a usage limit resets, and what a run of one did.
//! The jobs are [chatq_core::jobs::get_jobs]'s, in its order; a log is read
//! as the console's Log view reads it ([chatq_core::joblog]).

use crate::args::Args;
use crate::text::{cut, cut_of, from_stamp, pick, string_of};
use chatq_core::board::remove_prompt_header;
use chatq_core::joblog;
use chatq_core::jobs::{get_jobs, ps_int, state_in};
use chatq_core::json::{get, to_ps_string};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Zone, date_of_in};
use serde_json::{Value, json};
use std::ffi::OsStr;
use std::io::Read;
use std::path::Path;

const QUEUE_ARGS: &[&str] = &["all", "limit"];
const LOG_ARGS: &[&str] = &["job", "last"];

/// The states the panel lists a job in (`$open` in
/// [Write-ChatqList](src/alerts.ps1)): the ones a job still has to do
/// something in, and `failed`, which is the one that needs a look.
const OPEN: &[&str] = &["queued", "running", "needs-input", "failed"];

/// A prompt and a result's excerpt are cut to this many characters.
const PROMPT_CHARS: usize = 300;
/// A log entry's text is cut to this many.
const ENTRY_CHARS: usize = 2000;
/// How much of a prompt file is read: room for the header comment that opens
/// it, which is not the prompt, and the prompt's own first characters.
const PROMPT_BYTES: u64 = 16 * 1024;

/// The queue's jobs. No queue folder is no jobs; a folder that is there and
/// will not list is an error (4: `isError` for a source that exists but cannot
/// be read), where [get_jobs] alone would answer an empty queue. A single job
/// file that will not read is still passed over by it, as the panel does.
fn jobs_of(paths: &Paths) -> Result<Vec<Value>, String> {
    let dir = paths.queue_dir();
    match std::fs::read_dir(&dir) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("data/queue cannot be read: {e}")),
    }
    Ok(get_jobs(&dir, Flavour::Desktop, Zone::Local))
}

/// A job's prompt, as it is sent: its file in the queue folder, UTF-8 with a
/// byte-order mark stepped over, less the `<!-- chatq: ... -->` comment that
/// opens it ([remove_prompt_header]). Null where it has none, or where the
/// file's name is a path (a job file names a file beside it, nothing else is
/// read).
fn prompt_of(paths: &Paths, job: &Value) -> Value {
    let Some(name) = get(Some(job), "promptFile").and_then(Value::as_str) else {
        return Value::Null;
    };
    if Path::new(name).file_name() != Some(OsStr::new(name)) {
        return Value::Null;
    }
    let Ok(file) = std::fs::File::open(paths.queue_dir().join(name)) else {
        return Value::Null;
    };
    let mut bytes = Vec::new();
    if file.take(PROMPT_BYTES).read_to_end(&mut bytes).is_err() {
        return Value::Null;
    }
    let text = String::from_utf8_lossy(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes));
    Value::String(cut(&remove_prompt_header(&text), PROMPT_CHARS))
}

/// A job's `result` as it holds it, cut to what 4.4 lists.
fn result_of(job: &Value) -> Value {
    match get(Some(job), "result") {
        Some(r) if r.is_object() => json!({
            "kind": pick(Some(r), "kind"),
            "reason": pick(Some(r), "reason"),
            "excerpt": cut_of(get(Some(r), "excerpt"), PROMPT_CHARS),
        }),
        _ => Value::Null,
    }
}

fn number_of(job: &Value) -> Value {
    match ps_int(get(Some(job), "seq"), Flavour::Desktop) {
        Some(n) => json!(n),
        None => Value::Null,
    }
}

fn job_of(paths: &Paths, job: &Value) -> Value {
    let j = Some(job);
    json!({
        "number": number_of(job),
        "id": pick(j, "id"),
        "state": pick(j, "state"),
        "provider": pick(j, "provider"),
        "title": pick(j, "title"),
        "cwd": pick(j, "cwd"),
        "kind": pick(j, "kind"),
        "prompt": prompt_of(paths, job),
        "notBefore": from_stamp(get(j, "notBefore")),
        "deferUntil": from_stamp(get(j, "deferUntil")),
        "deferWhy": pick(j, "deferWhy"),
        "createdAt": from_stamp(get(j, "createdAt")),
        "startedAt": from_stamp(get(j, "startedAt")),
        "endedAt": from_stamp(get(j, "endedAt")),
        "result": result_of(job),
    })
}

/// `queue_list`.
pub fn queue_list(paths: &Paths, args: Option<&Value>) -> Result<Value, String> {
    let a = Args::new(args, QUEUE_ARGS)?;
    let all = a.flag("all", false)?;
    let limit = a.int("limit", 50, 1, 200)? as usize;
    let jobs: Vec<Value> = jobs_of(paths)?
        .into_iter()
        .filter(|j| all || state_in(j, OPEN))
        .collect();
    Ok(json!({
        "total": jobs.len(),
        "jobs": jobs.iter().take(limit).map(|j| job_of(paths, j)).collect::<Vec<_>>(),
    }))
}

/// The job a `job_log` call names: the id exactly, else the number (`seq`,
/// which a finished job's is not kept apart from a newer one's: an [OPEN] one
/// first, a failed job with it, else the newest).
fn find_job<'a>(jobs: &'a [Value], key: &str) -> Option<&'a Value> {
    if let Some(j) = jobs
        .iter()
        .find(|j| to_ps_string(get(Some(j), "id")) == key)
    {
        return Some(j);
    }
    // "#3" is how the panel writes a number
    let digits = key.strip_prefix('#').unwrap_or(key);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: i32 = digits.parse().ok()?;
    jobs.iter()
        .filter(|j| ps_int(get(Some(j), "seq"), Flavour::Desktop) == Some(n))
        .max_by_key(|j| {
            let made = date_of_in(get(Some(j), "createdAt"), Flavour::Desktop, Zone::Local);
            (state_in(j, OPEN), made.map(|t| t.timestamp_millis()))
        })
}

/// `job_log`.
pub fn job_log(paths: &Paths, args: Option<&Value>) -> Result<Value, String> {
    let a = Args::new(args, LOG_ARGS)?;
    let key = a.required_text("job", 200)?;
    let last = a.int("last", 30, 1, 200)? as usize;
    let jobs = jobs_of(paths)?;
    let Some(job) = find_job(&jobs, &key) else {
        return Err(format!("No queued job {key}. queue_list lists them."));
    };
    let id = to_ps_string(get(Some(job), "id"));
    let entries = joblog::entries(paths, &id, joblog::CAP, Flavour::Desktop);
    let more = entries.len().saturating_sub(last);
    let kept: Vec<Value> = entries
        .iter()
        .skip(more)
        .map(|e| json!({ "type": e.kind.as_str(), "text": cut(&e.text, ENTRY_CHARS) }))
        .collect();
    Ok(json!({
        "id": id,
        "number": number_of(job),
        "state": string_of(get(Some(job), "state")),
        "entries": kept,
        "more": more,
    }))
}
