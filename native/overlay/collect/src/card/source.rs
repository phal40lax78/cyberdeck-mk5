//! Get-ChatOverlayCardSource: where a row's card reads from, and the prompts
//! known for it already. What the host holds for the row (its text entry,
//! its job) comes in as owned data, so a worker thread can run it.

use super::CardEnv;
use crate::tail::{net_trim, squash};
use crate::text::find_transcript_in;
use crate::types::ms_of_wall;
use crate::words::text;
use chatq_core::board::read_prompt;
use chatq_core::jobs::get_jobs;
use chatq_core::json::{get, ieq, truthy};
use chatq_core::provider::Cli;
use chatq_core::time::date_of_in;
use serde_json::Value;
use std::path::PathBuf;

/// A prompt and when it was typed: `@{ Text; At }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub text: String,
    pub at: Option<i64>,
}

/// `@{ Path; Prompt; Known }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Source {
    pub path: Option<PathBuf>,
    pub prompt: Option<Known>,
    pub known: Option<Known>,
}

/// What `$Ctx` holds for a row: its `Text` entry (path, prompt, typed at)
/// and the job whose `j:<id>` is the row's key.
#[derive(Clone, Debug, Default)]
pub struct SourceIn {
    pub text: Option<(Option<PathBuf>, Option<String>, Option<i64>)>,
    pub job: Option<Value>,
}

/// An open chat's transcript and its newest prompt as the pass found it
/// (Known); a cut-off row's own transcript; a job's chat's, and its prompt
/// file - what it sends, Prompt, which beats anything a transcript says; a
/// Recent chat's, looked for by its id. A Codex job's rollout is no Claude
/// transcript: [cli_path] finds it.
pub fn card_source(row: &Value, inp: &SourceIn, env: &CardEnv) -> Source {
    let mut out = Source::default();
    let g = |k: &str| get(Some(row), k);
    let sid = text(g("sessionId"));
    let kind = text(g("kind"));
    if kind.eq_ignore_ascii_case("session") {
        if !sid.is_empty()
            && let Some((path, prompt, typed_at)) = &inp.text
        {
            out.path = path.clone();
            if let Some(p) = prompt.as_ref().filter(|p| !p.is_empty()) {
                out.known = Some(Known {
                    text: p.clone(),
                    at: *typed_at,
                });
            }
        }
    } else if kind.eq_ignore_ascii_case("cutoff") {
        let p = text(g("path"));
        out.path = (!p.is_empty()).then(|| PathBuf::from(p));
    } else if kind.eq_ignore_ascii_case("recent") {
        if !sid.is_empty() {
            out.path = find_transcript_in(&env.claude_home, &text(g("cwd")), &sid, env.fl);
        }
    } else if kind.eq_ignore_ascii_case("job")
        && let Some(job) = &inp.job
    {
        let j = |k: &str| get(Some(job), k);
        if ieq(&text(j("provider")), "claude") && truthy(j("path")) {
            let p = text(j("path"));
            out.path = Some(PathBuf::from(p));
        }
        let p = read_prompt(&env.queue_dir.to_string_lossy(), job)
            .ok()
            .flatten();
        if let Some(p) = p.filter(|p| !p.is_empty()) {
            // ConvertTo-ChatOverlayMs of the local DateTime ConvertTo-ChatqDate made
            let at = date_of_in(j("createdAt"), env.fl, env.zone)
                .map(|t| ms_of_wall(&env.zone.wall(t), env.zone));
            out.prompt = Some(Known {
                text: net_trim(&squash(&p)).to_string(),
                at,
            });
        }
    }
    // Test-Path: a folder is there too, and opens as nothing
    out.path = out.path.filter(|p| !p.as_os_str().is_empty() && p.exists());
    out
}

/// Another CLI's row's transcript. An open chat's row names its own; else the
/// job behind the row does: its own job, or the ended one whose watch tab
/// made it. None for a Claude row. Rust only, so apart from
/// [card_source], which PowerShell's answers pin.
pub fn cli_path(row: &Value, inp: &SourceIn, env: &CardEnv) -> Option<PathBuf> {
    let r = |k: &str| text(get(Some(row), k));
    let theirs = |v: &Value| Cli::of(&text(get(Some(v), "provider"))) != Cli::Claude;
    if ieq(&r("kind"), "session") && theirs(row) {
        let p = PathBuf::from(r("path"));
        if p.is_file() {
            return Some(p);
        }
    }
    let path = |job: &Value| {
        let p = PathBuf::from(text(get(Some(job), "path")));
        (theirs(job) && p.is_file()).then_some(p)
    };
    if let Some(job) = &inp.job {
        return path(job);
    }
    let watch = text(get(Some(row), "watchJob"));
    if watch.is_empty() || !theirs(row) {
        return None;
    }
    get_jobs(&env.queue_dir, env.fl, env.zone)
        .iter()
        .find(|j| ieq(&text(get(Some(j), "id")), &watch))
        .and_then(path)
}
