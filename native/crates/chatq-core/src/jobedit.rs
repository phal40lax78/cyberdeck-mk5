//! The console's job buttons as writes to the job store, each over what the
//! file holds now ([crate::jobs::update_job]): Cancel,
//! [Stop-ChatqJobRun](src/commands.ps1) ([stop_run]); and the prompt Save of
//! [Invoke-ChatOverlayConsoleJob](src/overlay-host.ps1) ([save_prompt]); and
//! [Set-ChatqJobFirst](src/commands.ps1) ([set_first]), `chatqrun -First`'s.
//! Vector: native/vectors/jobs-update.json. The When dropdown,
//! [Set-ChatqJobWhen](src/commands.ps1) ([set_when]); vector:
//! native/vectors/overlay-consolejob.json. And the run-as chips,
//! [Set-ChatqJobRunAs](src/commands.ps1) ([set_run_as]); vector:
//! native/vectors/jobs-runas.json.
//!
//! What differs from PowerShell, on purpose: a job removed meanwhile is made
//! again there (Set-ChatqJobFirst and Complete-ChatqJob save without
//! `-Existing`) and here is not.

use crate::fsx;
use crate::jobs::{Updated, set_prop, state_in, update_job};
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::paths::{self, Paths};
use crate::provider::Cli;
use crate::time::{Flavour, Instant, Zone, date_of_in, stamp_utc};
use crate::{jobs, log, utf8};
use regex::Regex;
use serde_json::{Value, json};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::LazyLock;

/// [Set-ChatqJobFirst](src/commands.ps1): `first` stamped (Get-ChatqStamp),
/// so the job goes to the front of its lane, the latest one put first
/// ahead. Whatever its state, as PowerShell does.
pub fn set_first(p: &Paths, id: &str, fl: Flavour, now: Instant) -> io::Result<Updated> {
    update_job(p, id, fl, |job| {
        set_prop(job, "first", Value::String(stamp_utc(now)));
        true
    })
}

/// What [stop_run] came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// the caller's copy is not `running`: it ended before the click, and
    /// what it ended with stands
    NotRunning,
    /// a watcher is alive: `<id>.cancel` is written for it to read
    Cancelling,
    /// no watcher is alive: the job is `failed`, `cancelled`
    Failed,
    /// Not decided here, the step answers: the job is no longer there, no
    /// longer running, or has no history
    Step,
}

/// [Stop-ChatqJobRun](src/commands.ps1) of `job`, the caller's copy: its
/// state is the copy's, as there. `alive` is
/// [Test-ChatqWatcherAlive](src/alerts.ps1) (`fsx::lock_held` of
/// data/watcher.lock): the cancel file for the watcher to read within
/// seconds, else the job left running by a watcher that died is ended by
/// [Complete-ChatqJob](src/watcher.ps1) `failed`, `cancelled - its watcher
/// was already gone`, over the file as it is now and only while that
/// still says `running`.
pub fn stop_run(
    p: &Paths,
    job: &Value,
    (fl, zone, now): (Flavour, Zone, Instant),
    alive: bool,
) -> io::Result<Stopped> {
    if !state_in(job, &["running"]) {
        return Ok(Stopped::NotRunning);
    }
    let id = to_ps_string(get(Some(job), "id"));
    if alive {
        let file = PathBuf::from(paths::join(&p.queue, &format!("{id}.cancel")));
        fsx::save_text(&file, "cancel")?;
        return Ok(Stopped::Cancelling);
    }
    // a repeating job cancelled has no next copy ([crate::repeat::add])
    let result = json!({ "kind": "failed", "reason": "cancelled - its watcher was already gone" });
    Ok(
        match jobs::finish_job(
            p,
            &id,
            (&["running"], "failed", "cancelled"),
            result,
            (fl, now, Some(zone)),
        )? {
            jobs::Written::Saved(_) => Stopped::Failed,
            _ => Stopped::Step,
        },
    )
}

/// What [save_prompt] came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prompted {
    /// the prompt file is written
    Saved,
    /// the caller's copy is not `queued`: an edit now changes nothing
    NotQueued,
    /// Not decided here, the step answers: the job names no prompt file
    Step,
}

/// The head the queue wrote, which an edited prompt keeps, as
/// `^\s*<!--\s*chatq:.*?-->\s*` finds it: a prompt without it is no job's.
static HEAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)\A\s*<!--\s*chatq:.*?-->\s*").expect("the head pattern is valid")
});

/// The prompt save of [Invoke-ChatOverlayConsoleJob](src/overlay-host.ps1)
/// `save`, of `job`, the caller's copy: a queued job's prompt file written
/// with the head it already has ([HEAD], read from the file as .NET reads
/// it) and `text`, by [Save-ChatqText](src/queue.ps1). A file not there is
/// an empty one. The job's own file is not touched.
pub fn save_prompt(p: &Paths, job: &Value, text: &str, fl: Flavour) -> io::Result<Prompted> {
    if !state_in(job, &["queued"]) {
        return Ok(Prompted::NotQueued);
    }
    let name = to_ps_string(get(Some(job), "promptFile"));
    if name.is_empty() {
        return Ok(Prompted::Step);
    }
    let file = PathBuf::from(paths::join(&p.queue, &name));
    let old = if file.is_file() {
        utf8::read_text(&fs::read(&file)?, fl).0
    } else {
        String::new()
    };
    let head = HEAD.find(&old).map_or("", |m| m.as_str());
    fsx::save_text(&file, &format!("{head}{text}"))?;
    Ok(Prompted::Saved)
}

/// `$script:ChatqDot`
const DOT: char = '\u{00B7}';

/// The chip of a waiting job that [set_run_as] sets: Set-ChatqJobRunAs'
/// `-What`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chip {
    /// `mode`: the permission mode, a Codex job's sandbox
    Mode,
    /// `model`: the job's `runModel`
    Model,
}

impl Chip {
    /// `-What`, as the words say it.
    fn word(self) -> &'static str {
        match self {
            Chip::Mode => "mode",
            Chip::Model => "model",
        }
    }
}

/// What [set_run_as] came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RanAs {
    /// written over the job's file, and the line in jobs.log made: the
    /// `$null` Set-ChatqJobRunAs returns
    Set,
    /// not done: the words Set-ChatqJobRunAs returns, for the console to say
    Refused(String),
}

/// [Get-ChatqModelRefusal](src/commands.ps1): why `model` cannot name a
/// model, or None - a name with a space, a quote or a `%` in it, which could
/// never reach an npm claude.cmd.
pub fn model_refusal(model: &str) -> Option<String> {
    let m = model.trim();
    m.chars()
        .any(|c| c.is_whitespace() || c == '"' || c == '%')
        .then(|| format!("-Model '{m}': a model's name holds no space, quote or %"))
}

/// [Get-ChatqModeRefusal](src/commands.ps1): why a job of `provider` cannot
/// run in `mode`, or None. A Codex chat's mode is one of the three sandbox
/// words (case counts), a Claude chat's is never one of them; an
/// Antigravity chat takes default, plan or acceptEdits (case counts) and
/// nothing else, bypassPermissions included; a Copilot CLI chat takes default,
/// plan or bypassPermissions; none given is the chat's own.
pub fn mode_refusal(provider: &str, mode: &str) -> Option<String> {
    let m = mode.trim();
    if m.is_empty() {
        return None;
    }
    let sandbox = Cli::Codex.mode(m).is_some();
    if ieq(provider, "codex") && !sandbox {
        return Some(format!(
            "a Codex chat runs in a sandbox - -Sandbox read-only, workspace-write or danger-full-access - not in mode {m}"
        ));
    }
    if ieq(provider, "antigravity") {
        if sandbox {
            return Some(format!(
                "{m} is a Codex sandbox - an Antigravity chat takes -Mode"
            ));
        }
        if Cli::Antigravity.mode(m).is_none() {
            return Some(format!(
                "an Antigravity chat takes -Mode default, plan or acceptEdits - not {m}"
            ));
        }
        return None;
    }
    if ieq(provider, "copilotcli") {
        if sandbox {
            return Some(format!(
                "{m} is a Codex sandbox - a Copilot CLI chat takes -Mode"
            ));
        }
        if Cli::CopilotCli.mode(m).is_none() {
            return Some(format!(
                "a Copilot CLI chat takes -Mode default, plan or bypassPermissions - not {m}"
            ));
        }
        return None;
    }
    if !ieq(provider, "codex") && sandbox {
        return Some(format!(
            "{m} is a Codex sandbox - a Claude chat takes -Mode"
        ));
    }
    None
}

/// [Format-ChatqProvider](src/watcher.ps1) of a job's provider: its name
/// title-cased (`ToTitleCase` leaves an all-capitals word as it is), Claude
/// where it is empty.
fn provider_word(provider: &str) -> String {
    if provider.is_empty() {
        return "Claude".into();
    }
    if ieq(provider, "copilotcli") {
        return "Copilot CLI".into();
    }
    if !provider.chars().any(char::is_lowercase) {
        return provider.into();
    }
    let mut cs = provider.chars();
    let first = cs.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + &cs.as_str().to_lowercase()
}

/// What Set-ChatqJobRunAs checks of a job as its file has it, and then does
/// to it, for `v`, the value trimmed: the words it refuses with.
fn run_as_edit(job: &mut Value, chip: Chip, v: &str) -> Result<(), String> {
    let seq = to_ps_string(get(Some(job), "seq"));
    if !jobs::state_in(job, &["queued"]) {
        let state = to_ps_string(get(Some(job), "state"));
        return Err(format!(
            "#{seq} is {state} - its {} is fixed now",
            chip.word()
        ));
    }
    let own = if v.is_empty() {
        Value::Null
    } else {
        Value::String(v.to_string())
    };
    match chip {
        Chip::Model => {
            if let Some(no) = model_refusal(v) {
                return Err(no);
            }
            set_prop(job, "runModel", own);
        }
        Chip::Mode => {
            let provider = to_ps_string(get(Some(job), "provider"));
            if let Some(no) = mode_refusal(&provider, v) {
                let whose = provider_word(&provider);
                return Err(format!("#{seq} is a {whose} chat's: {no}"));
            }
            set_prop(job, "mode", own);
        }
    }
    Ok(())
}

/// [Set-ChatqJobRunAs](src/commands.ps1) of `job`, the caller's copy: the
/// chip's `value` (trimmed; none puts back the chat's own, the property set
/// to null) set over the job as its file has it now, and only while that
/// says `queued`, the watcher reading both as the run starts. The job is
/// found again by its id ([jobs::update_job]): an id two files hold is
/// refused in its words, and one no file holds is `#<seq> is gone`, after the
/// checks PowerShell makes of the caller's copy then. The jobs.log line is
/// [Write-ChatqJobLog](src/queue.ps1)'s, stamped in `zone`.
pub fn set_run_as(
    p: &Paths,
    job: &Value,
    chip: Chip,
    value: &str,
    (fl, zone, now): (Flavour, Zone, Instant),
) -> io::Result<RanAs> {
    let id = to_ps_string(get(Some(job), "id"));
    let seq = to_ps_string(get(Some(job), "seq"));
    let v = value.trim();
    let mut checked = false;
    let mut no = None;
    let updated = update_job(p, &id, fl, |j| {
        checked = true;
        match run_as_edit(j, chip, v) {
            Ok(()) => true,
            Err(why) => {
                no = Some(why);
                false
            }
        }
    })?;
    Ok(match updated {
        Updated::Twin(n) => RanAs::Refused(format!(
            "#{seq}'s id is in {n} job files - put that right first"
        )),
        // no file holds it: PowerShell goes on with the caller's copy, which
        // may refuse before the save finds the file gone
        Updated::Gone if !checked => RanAs::Refused(
            run_as_edit(&mut job.clone(), chip, v)
                .err()
                .unwrap_or_else(|| format!("#{seq} is gone")),
        ),
        Updated::Gone => RanAs::Refused(format!("#{seq} is gone")),
        Updated::Declined(_) => RanAs::Refused(no.unwrap_or_default()),
        Updated::Saved(saved) => {
            let codex = ieq(&to_ps_string(get(Some(&saved), "provider")), "codex");
            let word = if chip == Chip::Mode && codex {
                "sandbox"
            } else {
                chip.word()
            };
            let line = format!(
                "#{} {word} {} {DOT} {}",
                to_ps_string(get(Some(&saved), "seq")),
                if v.is_empty() {
                    "as the chat has it"
                } else {
                    v
                },
                to_ps_string(get(Some(&saved), "title"))
            );
            // best effort, as Write-ChatqJobLog is
            let _ = log::add_log_line_in(&p.log_dir(), "jobs.log", &line, now, zone);
            RanAs::Set
        }
    })
}

/// Where [set_when] puts a waiting job: Set-ChatqJobWhen's `-When`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// `now`: the front of its lane, the watcher then asked to try it
    Now,
    /// `first`: next in line, the front of its lane
    First,
    /// `turn`: behind what is queued
    Turn,
}

/// What [set_when] came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placed {
    /// written over the job's file; `dropped`, a notBefore still ahead was
    /// cleared with it
    Set { dropped: bool },
    /// not done: the words Set-ChatqJobWhen returns, for the console to say
    Refused(String),
}

/// What Set-ChatqJobWhen checks of a job as its file has it, and then does to
/// it: whether it dropped a set time, or the words it refuses with.
fn when_edit(
    job: &mut Value,
    at: Place,
    (fl, zone, now): (Flavour, Zone, Instant),
) -> Result<bool, String> {
    if !jobs::state_in(job, &["queued"]) {
        let seq = to_ps_string(get(Some(job), "seq"));
        let state = to_ps_string(get(Some(job), "state"));
        return Err(format!("#{seq} is {state} - its place is fixed now"));
    }
    let ahead = date_of_in(get(Some(job), "notBefore"), fl, zone).filter(|t| *t > now);
    // a repeating job's slot is kept for its next copy, so one run early is
    // not sent again at that slot
    if let Some(slot) = ahead.filter(|_| truthy(get(Some(job), "every"))) {
        set_prop(job, "repeatFrom", Value::String(stamp_utc(slot)));
    }
    let first = match at {
        Place::Now | Place::First => Value::String(stamp_utc(now)),
        Place::Turn => Value::Null,
    };
    set_prop(job, "first", first);
    set_prop(job, "notBefore", Value::Null);
    // only a job back in its turn gives up a send past the usage reserve
    if at == Place::Turn {
        set_prop(job, "sendNow", Value::Bool(false));
    }
    Ok(ahead.is_some())
}

/// [Set-ChatqJobWhen](src/commands.ps1) of `job`, the caller's copy: its
/// place in the queue set over the job as its file has it now, and only while
/// that says `queued`. `whenSpare` is never touched. An id two files hold,
/// and a job gone, are refused as [set_run_as] refuses them.
pub fn set_when(
    p: &Paths,
    job: &Value,
    at: Place,
    clock: (Flavour, Zone, Instant),
) -> io::Result<Placed> {
    let id = to_ps_string(get(Some(job), "id"));
    let seq = to_ps_string(get(Some(job), "seq"));
    let mut said = None;
    let updated = update_job(p, &id, clock.0, |j| {
        let done = when_edit(j, at, clock);
        let ok = done.is_ok();
        said = Some(done);
        ok
    })?;
    Ok(match updated {
        Updated::Twin(n) => Placed::Refused(format!(
            "#{seq}'s id is in {n} job files - put that right first"
        )),
        // no file holds it: PowerShell goes on with the caller's copy, which
        // may refuse before the save finds the file gone
        Updated::Gone => Placed::Refused(
            said.unwrap_or_else(|| when_edit(&mut job.clone(), at, clock))
                .err()
                .unwrap_or_else(|| format!("#{seq} is gone")),
        ),
        Updated::Declined(_) => Placed::Refused(said.and_then(Result::err).unwrap_or_default()),
        Updated::Saved(_) => Placed::Set {
            dropped: said.and_then(Result::ok).unwrap_or_default(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(t: &str) -> &str {
        HEAD.find(t).map_or("", |m| m.as_str())
    }

    #[test]
    fn the_head_is_the_queues_comment_and_the_space_after_it() {
        assert_eq!(
            head("<!-- chatq: x -->\n\nFix it."),
            "<!-- chatq: x -->\n\n"
        );
        assert_eq!(
            head("  \n<!--chatq:a\nb-->  Fix"),
            "  \n<!--chatq:a\nb-->  "
        );
        // the first close ends it
        assert_eq!(head("<!-- chatq: a --> b -->c"), "<!-- chatq: a --> ");
        assert_eq!(head("Fix it.\n<!-- chatq: x -->"), "");
        assert_eq!(head("<!-- other: x -->"), "");
        assert_eq!(head(""), "");
    }
}
