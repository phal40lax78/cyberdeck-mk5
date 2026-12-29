//! A job button of the Slint console's details pane answered by the console
//! itself: the step `console-job`, for the acts whose store write is native -
//! now, first, turn (the When dropdown), cancel and save
//! ([chatq_core::jobedit]). Vector: native/vectors/overlay-consolejob.json.
//! And the run-as chips, mode and model ([jobedit::set_run_as]); vector:
//! native/vectors/overlay-consolejob-runas.json. And requeue
//! ([crate::requeue]); vector: native/vectors/overlay-consolejob-requeue.json.
//!
//! [answer] says None for an act that is no button, and for a job it cannot
//! decide - a job with no history, a requeue whose chat's transcript has a
//! list PowerShell reads member by member ([crate::requeue]'s header), a
//! write that came to nothing - so the step answers them, in the words it
//! has. Adding an act is one arm in [arm] and a function of its own.
//!
//! What differs from the step, on purpose: a job removed in the moment
//! between finding it and writing it is not made again (see
//! [chatq_core::jobedit]); the step, run for it, says it is gone.

use crate::actions::ActEnv;
use crate::jobrow::convert_codex_sandbox;
use crate::requeue::{self, Reset};
use crate::watch;
use crate::words::text;
use chatq_core::codexinfo;
use chatq_core::jobedit::{self, Chip, Place, Placed, Prompted, RanAs, Stopped};
use chatq_core::jobs::{self, ps_int, state_in};
use chatq_core::json::{get, ieq};
use chatq_core::log::add_log_line;
use serde_json::{Value, json};
use std::io;

/// What one job button said and did: the words, their tone (`dim` or
/// `warn`), whether the act happened, and the request the console follows
/// up on - the job, its number, and the watcher's wake (`now` or `poke`).
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub text: String,
    pub tone: &'static str,
    pub done: bool,
    /// `request.job`: the job's id, as it asked for it where there is none
    pub job: String,
    /// `request.seq`: `[int]$j.seq`, none for a job that is gone
    pub seq: Option<i32>,
    pub wake: Option<&'static str>,
}

impl Answer {
    /// `request` as the step carries it: `{job, seq, wake}`.
    pub fn request(&self) -> Value {
        json!({ "job": self.job, "seq": self.seq, "wake": self.wake })
    }
}

/// What an act says of the job it acted on: the step's `$say`, `$tone`,
/// `$done` and `$wake`.
struct Say {
    text: String,
    tone: &'static str,
    done: bool,
    wake: Option<&'static str>,
}

fn said(text: String, wake: Option<&'static str>) -> Say {
    Say {
        text,
        tone: "dim",
        done: true,
        wake,
    }
}

/// An act's arm: the job as the console found it, and the act's args.
type Arm = fn(&ActEnv, &Value, &Value) -> Option<Say>;

/// The act's arm, none for one the step answers.
fn arm(act: &str) -> Option<Arm> {
    // `switch -CaseSensitive`
    Some(match act {
        "now" => now,
        "first" => first,
        "turn" => turn,
        "mode" => mode,
        "model" => model,
        "cancel" => cancel,
        "requeue" => requeue,
        "save" => save,
        _ => return None,
    })
}

/// `j` with an empty `history` written to it, where it has none and the act
/// records its change there (cancel of a running job, requeue of a finished
/// one): the job's state move throws for such a job, and it could be neither
/// cancelled nor queued again. None where nothing was to be written.
fn with_history(act: &ActEnv, j: &Value, args: &Value) -> Option<Value> {
    if get(Some(j), "history").is_some() {
        return None;
    }
    let states: &[&str] = match args.get("act").and_then(Value::as_str)? {
        "cancel" => &["running"],
        "requeue" => &["failed", "needs-input", "done", "skipped"],
        _ => return None,
    };
    if !state_in(j, states) {
        return None;
    }
    let id = text(get(Some(j), "id"));
    let written = jobs::update_job(&act.paths, &id, act.fl, |job| {
        jobs::set_prop(job, "history", json!([]));
        true
    });
    match wrote(act, j, "history", written)? {
        jobs::Updated::Saved(job) => Some(job),
        _ => None,
    }
}

/// A store write's answer. One that failed is None, so the step answers in
/// the words it has, and its error goes to overlay.log first: the step may
/// then work, and nothing else would say why the native write did not.
fn wrote<T>(act: &ActEnv, j: &Value, what: &str, r: io::Result<T>) -> Option<T> {
    r.map_err(|e| {
        let line = format!(
            "console-job {what} #{}: {e} - left to the step",
            seq_text(j)
        );
        // a log that will not write is let go, as PowerShell's catch does
        let _ = add_log_line(&act.paths.log_dir(), "overlay.log", &line, (act.now)());
    })
    .ok()
}

/// `#$($j.seq)`
fn seq_text(j: &Value) -> String {
    text(get(Some(j), "seq"))
}

/// Now: the front of its lane, and the watcher told to send it if nothing
/// holds it: [place].
fn now(act: &ActEnv, j: &Value, _: &Value) -> Option<Say> {
    place(act, j, Place::Now)
}

/// Next in line: the front of its lane: [place].
fn first(act: &ActEnv, j: &Value, _: &Value) -> Option<Say> {
    place(act, j, Place::First)
}

/// In turn: behind what is queued: [place].
fn turn(act: &ActEnv, j: &Value, _: &Value) -> Option<Say> {
    place(act, j, Place::Turn)
}

/// The When dropdown: [jobedit::set_when], said as the step says it, a set
/// time it dropped named. A refusal is said as it was given, as a warning,
/// the act not done.
fn place(act: &ActEnv, j: &Value, at: Place) -> Option<Say> {
    let set = jobedit::set_when(&act.paths, j, at, (act.fl, act.zone, (act.now)()));
    let placed = wrote(act, j, "when", set)?;
    let dropped = match placed {
        Placed::Set { dropped } => dropped,
        Placed::Refused(why) => {
            return Some(Say {
                text: why,
                tone: "warn",
                done: false,
                wake: None,
            });
        }
    };
    let (what, wake) = match at {
        Place::Now => ("tried now - it sends if nothing holds it", "now"),
        Place::First => ("is next in line", "poke"),
        Place::Turn => ("waits its turn", "poke"),
    };
    let mut say = format!("#{} {what}", seq_text(j));
    if dropped {
        say.push_str(" - its set time is dropped");
    }
    Some(said(say, Some(wake)))
}

/// The mode chip (a Codex job's sandbox): [run_as].
fn mode(act: &ActEnv, j: &Value, args: &Value) -> Option<Say> {
    run_as(act, j, args, Chip::Mode)
}

/// The model chip: [run_as].
fn model(act: &ActEnv, j: &Value, args: &Value) -> Option<Say> {
    run_as(act, j, args, Chip::Model)
}

/// Whether the sandbox-sticks line has words for a Codex job given `run` as
/// its sandbox: the chat's own, as its job file holds it (`sandbox`, the word
/// the chat last ran in), is a rank other than `run`'s, both known. Pure: the
/// job and the value are all it reads.
fn sandbox_sticks(j: &Value, run: &str) -> bool {
    // The sandbox word's rank. A word past ASCII (None) is workspace-write
    // too: the only ones .NET lower-cases into ASCII are the Kelvin sign and
    // the dotted I, and of the three words only workspace-write holds a k or
    // an i.
    let chat =
        convert_codex_sandbox(&text(get(Some(j), "sandbox"))).map_or("workspace-write", |(w, _)| w);
    codexinfo::sandbox_sticks(chat, run)
}

/// A run-as chip: [jobedit::set_run_as] of the chip's value, said as the
/// step says it - what the job now runs in or on, and for a Codex job's
/// sandbox that differs from the chat's that the chat keeps it. A refusal is
/// said as it was given, as a warning, the act not done.
fn run_as(act: &ActEnv, j: &Value, args: &Value, chip: Chip) -> Option<Say> {
    // `[string]$A.value`, as the console typed it: the step's words use it
    // untrimmed
    let value = text(args.get("value"));
    let ran = jobedit::set_run_as(&act.paths, j, chip, &value, (act.fl, act.zone, (act.now)()));
    let ran = wrote(act, j, "run-as", ran)?;
    match ran {
        RanAs::Set => {}
        RanAs::Refused(why) => {
            return Some(Say {
                text: why,
                tone: "warn",
                done: false,
                wake: None,
            });
        }
    }
    let codex = ieq(&text(get(Some(j), "provider")), "codex");
    let (on, kind) = match chip {
        Chip::Mode => ("in", if codex { "sandbox" } else { "mode" }),
        Chip::Model => ("on", "model"),
    };
    let mut say = format!("#{} runs ", seq_text(j));
    if value.is_empty() {
        say.push_str(&format!("{on} the {kind} its chat has"));
    } else {
        say.push_str(&format!("{on} {value}"));
    }
    // a sandbox other than the chat's stays with it after the run
    if codex && chip == Chip::Mode && sandbox_sticks(j, &value) {
        say.push_str(" - and the chat keeps it for later jobs");
    }
    Some(said(say, None))
}

/// Cancel: [jobedit::stop_run], with the watcher alive as the watcher lock
/// says.
fn cancel(act: &ActEnv, j: &Value, _: &Value) -> Option<Say> {
    let seq = seq_text(j);
    let alive = watch::alive(&act.paths.lock());
    let stopped = jobedit::stop_run(&act.paths, j, (act.fl, act.zone, (act.now)()), alive);
    let stopped = wrote(act, j, "cancel", stopped)?;
    Some(match stopped {
        Stopped::Cancelling => said(
            format!("#{seq} cancelling - stopped within a few seconds"),
            None,
        ),
        Stopped::NotRunning => Say {
            text: format!("#{seq} had already ended - {}", text(get(Some(j), "state"))),
            tone: "dim",
            done: false,
            wake: None,
        },
        Stopped::Failed => said(
            format!("#{seq} was left running by a watcher that stopped - marked failed"),
            None,
        ),
        Stopped::Step => return None,
    })
}

/// Requeue: a finished job queued again by [requeue::reset_job], as
/// `continue` where its prompt had already reached the chat.
fn requeue(act: &ActEnv, j: &Value, _: &Value) -> Option<Say> {
    let id = text(get(Some(j), "id"));
    Some(
        match wrote(act, j, "requeue", requeue::reset_job(act, &id))? {
            Reset::Queued(landed) => said(
                format!(
                    "#{} queued again{}",
                    seq_text(j),
                    if landed {
                        ", as \"continue\" - the prompt already reached the chat"
                    } else {
                        ""
                    }
                ),
                Some("poke"),
            ),
            // the job as its file has it now, which may have moved on since the
            // console read it
            Reset::Refused(now) => Say {
                text: requeue::refusal(&now),
                tone: "dim",
                done: false,
                wake: None,
            },
            Reset::Step => return None,
        },
    )
}

/// Save: the edited prompt of a job still queued, its head kept.
fn save(act: &ActEnv, j: &Value, args: &Value) -> Option<Say> {
    let seq = seq_text(j);
    let words = text(args.get("text"));
    let saved = jobedit::save_prompt(&act.paths, j, &words, act.fl);
    Some(match wrote(act, j, "save", saved)? {
        Prompted::Saved => said(format!("#{seq} prompt saved"), None),
        Prompted::NotQueued => Say {
            text: format!(
                "#{seq} is {} - an edit now changes nothing",
                text(get(Some(j), "state"))
            ),
            tone: "dim",
            done: false,
            wake: None,
        },
        Prompted::Step => return None,
    })
}

/// The console's `console-job` step, `args` `{id, act, value, text}` as
/// [crate::host::act]'s step sends them: the job found as by its exact id -
/// `that job is gone` where none is, or the id is in two files - then the
/// act's arm. None where the step is to answer.
pub fn answer(act: &ActEnv, args: &Value) -> Option<Answer> {
    let arm = arm(args.get("act").and_then(Value::as_str)?)?;
    let id = text(args.get("id"));
    let all = jobs::get_jobs(&act.paths.queue_dir(), act.fl, act.zone);
    let Some(j) = jobs::find_exact(&all, &id) else {
        return Some(Answer {
            text: "that job is gone".into(),
            tone: "warn",
            done: false,
            job: id,
            seq: None,
            wake: None,
        });
    };
    // `[int]$j.seq` throws for a seq that is no number: the step says so
    let seq = ps_int(get(Some(j), "seq"), act.fl)?;
    let filled = with_history(act, j, args);
    let j = filled.as_ref().unwrap_or(j);
    let say = arm(act, j, args)?;
    Some(Answer {
        text: say.text,
        tone: say.tone,
        done: say.done,
        job: text(get(Some(j), "id")),
        seq: Some(seq),
        wake: say.wake,
    })
}
