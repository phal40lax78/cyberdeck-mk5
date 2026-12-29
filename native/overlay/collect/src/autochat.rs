//! A chat's own auto-continue choice, written by the host itself: the
//! Slint console's `console-auto` step (the vector's "step"), which sets it as
//! "the console" and says what that did. Always, never or default for one
//! chat: its entry in data/auto-continue.json written under
//! data/auto-continue.lock ([crate::actions::update_auto], read by
//! [crate::autostate::read_auto]); never also takes away the continues
//! auto-continue queued for it, each through
//! [chatq_core::jobstore::remove_job].
//! Vector: native/vectors/overlay-autochat.json;
//! runner: tests/autochat.rs.
//!
//! What differs from the step, on purpose:
//! - what the port will not write over is refused ([refusal]): a config.json
//!   or a streak that will not cast, an auto-continue.json that read repaired
//!   or lossy (it would be written back as PowerShell read it, SPEC 2.2), a
//!   jobs folder that will not list;
//! - a state file that stays in use through the write's 5 tries is said in
//!   the operating system's words, not .NET's (the vector keeps the cases
//!   apart by what they say before the colon);
//! - the colors of the switch's messages are left: the console says
//!   their text alone.

use crate::actions::{ActEnv, update_auto};
use crate::autochip::auto_jobs;
use crate::autostate::{ChatPref, read_auto};
use crate::host::act::{Acted, queue_unlistable};
use crate::words::text;
use chatq_core::fsx::read_json_raw;
use chatq_core::jobs::get_jobs;
use chatq_core::jobstore::{Removed, remove_job};
use chatq_core::time::stamp_utc;
use serde_json::{Map, Value, json};

/// The switch's inputs read as the write needs them, and the jobs folder where
/// `value` takes jobs away: why nothing is to be set, where one of them will
/// not read.
pub fn refusal(act: &ActEnv, value: &str) -> Option<&'static str> {
    if read_auto(
        &act.paths.config(),
        &act.paths.auto_state(),
        act.fl,
        act.zone,
    )
    .is_err()
        || read_json_raw(&act.paths.auto_state(), act.fl)
            .is_some_and(|(_, t)| t.repaired || t.lossy)
    {
        return Some("config.json or data/auto-continue.json cannot be read.");
    }
    (value == "never" && queue_unlistable(act)).then_some("the queue folder cannot be listed.")
}

/// What setting a chat's choice returns: `Messages`' text and the jobs
/// `Removed`.
#[derive(Debug)]
pub struct Set {
    pub messages: Vec<String>,
    pub removed: Vec<Value>,
}

/// The chat's choice set: `value` (`always`, `never` or `default`, which drops
/// the entry) for the chat `id`, `title` kept with it, `by` the name the
/// removed jobs' log lines carry. always starts its streak over; never removes
/// the continues auto-continue queued for it, where a job you queued stays.
/// Err where the state could not be written: the lock held
/// (`data/auto-continue.lock is held by another process`) or the file in use,
/// and then nothing is removed.
pub fn set_chat(act: &ActEnv, id: &str, title: &str, value: &str, by: &str) -> Result<Set, String> {
    let at = stamp_utc((act.now)());
    update_auto(act, |v| {
        if value == "default" {
            v.chats.remove(id);
        } else {
            v.chats.insert(
                id,
                ChatPref {
                    auto: value.to_string(),
                    at,
                    title: title.to_string(),
                },
            );
        }
        if value == "always" {
            v.streak.remove(id);
        }
    })?;
    let mut removed = Vec::new();
    if value == "never" {
        // read after the write
        let jobs = get_jobs(&act.paths.queue_dir(), act.fl, act.zone);
        for j in auto_jobs(&jobs, id) {
            if remove_job(&act.paths, j, by, act.fl, act.zone, (act.now)()) == Removed::Ok {
                removed.push(j.clone());
            }
        }
    }
    let mut messages = vec![match value {
        "never" => format!("'{title}': never auto-continued"),
        "always" => format!("'{title}': always auto-continued, even with the switch on ask or off"),
        _ => {
            let st = read_auto(
                &act.paths.config(),
                &act.paths.auto_state(),
                act.fl,
                act.zone,
            )?;
            format!(
                "'{title}': follows the switch - auto-continue is {}",
                st.mode
            )
        }
    }];
    for j in &removed {
        messages.push(format!(
            "  dropped #{}, its auto-continue",
            text(j.get("seq"))
        ));
    }
    Ok(Set { messages, removed })
}

/// One said event.
fn said(text: &str, tone: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("kind".into(), json!("said"));
    m.insert("text".into(), json!(text));
    m.insert("tone".into(), json!(tone));
    m
}

/// The `console-auto` step's answer, as the host's act step takes it: `args`
/// are `{id, title, value}`, `value` default, always or never, said by the one
/// `said` event. Done: set; request `{id, value, removed}` (how many continues
/// went). No chat or a choice that is none is said and not done, a state that
/// would not write said as `auto-continue: <why>`.
pub fn console_auto(act: &ActEnv, args: &Value) -> Acted {
    let refused = |t: &str| Acted {
        done: false,
        say: vec![said(t, "warn")],
        request: Value::Null,
    };
    let id = text(args.get("id"));
    let value = text(args.get("value"));
    if id.is_empty() {
        return refused("pick a Claude chat first");
    }
    // -cnotin: the case counts
    if !["default", "always", "never"].contains(&value.as_str()) {
        return refused(&format!("no such choice: {value}"));
    }
    match set_chat(act, &id, &text(args.get("title")), &value, "the console") {
        Ok(r) => {
            let say = r
                .messages
                .iter()
                .map(|m| m.trim())
                .collect::<Vec<_>>()
                .join(" - ");
            Acted {
                done: true,
                say: vec![said(&say, "dim")],
                request: json!({ "id": id, "value": value, "removed": r.removed.len() }),
            }
        }
        Err(e) => refused(&format!("auto-continue: {e}")),
    }
}
