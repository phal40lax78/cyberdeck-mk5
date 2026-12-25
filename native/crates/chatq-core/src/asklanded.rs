//! Whether each answer the phone sent landed:
//! [Test-ChatqAskLanded](src/ask.ps1) with
//! [Get-ChatqAskResult](src/ask.ps1). 20 s on, the transcript's
//! `tool_result` for the call says it. None yet: the chat did not take it.
//! Its answers the phone's: landed. Other answers: the PC's won. None at
//! all: the chat went on without it. The first and the last are pushed: the
//! undocumented part of this fails loudly, never quietly.
//! Vector: native/vectors/ask-landed.json.

use crate::fsx::{read_json, save_text};
use crate::json::{fix_lone_surrogates, get, ieq, to_pretty, to_ps_string, truthy};
use crate::live::index::read_tail;
use crate::log::write_reply_log;
use crate::paths::Paths;
use crate::state::WatchState;
use crate::time::{Flavour, Instant, Zone, stamp_utc};
use crate::timers::ask_landed_due;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

/// How much of the transcript's end is looked through (`Read-ChatqTail
/// $Path 4MB`).
const TAIL: u64 = 4 * 1024 * 1024;

/// What one answer came to.
#[derive(Clone, Debug, PartialEq)]
pub struct Looked {
    pub rid: String,
    pub outcome: String,
    /// The `reply` alert that says so, priority 1 and loud, and the chat it
    /// is about in a job's shape ([ConvertTo-ChatqLiveJob](src/phone.ps1)).
    /// None where the answer landed or the PC's did.
    pub say: Option<(String, Value)>,
}

/// Looks at each answer sent 20 s ago or more, once: it is out of `w`
/// before it is looked at. What it came to is a line in replies.log, and the
/// CLI's part failing is in `data/ask/missed.json`, for chatnotify's
/// status line, which another process writes.
pub fn look(p: &Paths, w: &mut WatchState, now: Instant, fl: Flavour, zone: Zone) -> Vec<Looked> {
    let due: Vec<String> = w
        .ask_sent()
        .into_iter()
        .filter(|(_, at)| at.is_some_and(|at| ask_landed_due(at, now)))
        .map(|(rid, _)| rid)
        .collect();
    let mut out = Vec::new();
    for rid in due {
        let Some(e) = w.take_ask_sent(&rid) else {
            continue;
        };
        out.push(look_at(p, rid, &e, now, fl, zone));
    }
    out
}

fn look_at(p: &Paths, rid: String, e: &Value, now: Instant, fl: Flavour, zone: Zone) -> Looked {
    let field = |n: &str| Some(to_ps_string(get(Some(e), n))).filter(|s| !s.is_empty());
    let title = field("Title");
    let name = title.as_deref().unwrap_or("the chat");
    let path = field("Transcript");
    let found = path
        .as_deref()
        .zip(field("ToolUseId"))
        .and_then(|(path, id)| result_of(Path::new(path), &id, fl));
    let (outcome, say) = match found {
        None => not_found(p, &rid, name, fl),
        Some(got) => found_as(got.as_ref(), get(Some(e), "Answers"), name),
    };
    write_reply_log(
        &p.log_dir(),
        &format!("ask {rid} {name}: {outcome}"),
        now,
        zone,
    );
    if ["not taken", "dropped"].contains(&outcome.as_str()) {
        let missed = json!({"at": stamp_utc(now), "rid": rid, "what": outcome});
        let _ = fs::create_dir_all(p.ask_dir());
        let _ = save_text(&p.ask_dir().join("missed.json"), &to_pretty(&missed));
    }
    let say = say.map(|text| {
        let chat = json!({"id": null, "seq": null, "sessionId": field("SessionId"),
            "provider": "claude", "title": title, "path": path, "cwd": null, "home": null,
            "state": "live", "live": true});
        (text, chat)
    });
    Looked { rid, outcome, say }
}

/// No `tool_result`: the hook's own word first. One that held the answer
/// back is not the CLI failing, and is said as what it is.
fn not_found(p: &Paths, rid: &str, name: &str, fl: Flavour) -> (String, Option<String>) {
    let req = read_json(&p.ask_dir().join(format!("{rid}.req.json")), fl);
    let word = |n: &str| to_ps_string(get(req.as_ref(), n));
    let (state, bad) = (word("state"), word("badAnswer"));
    if ["declined", "timeout", "gone", "off"]
        .iter()
        .any(|s| ieq(s, &state))
    {
        return (
            format!("held back ({state})"),
            Some(format!(
                "{name} was not answered from the phone ({state}) - answer it at the PC"
            )),
        );
    }
    if ieq(&state, "open") && !bad.is_empty() {
        return (
            "refused by the hook".into(),
            Some(format!(
                "{name} did not take the answer from the phone ({bad}) - answer it at the PC"
            )),
        );
    }
    (
        "not taken".into(),
        Some(format!(
            "{name} did not take the answer from the phone - answer it at the PC"
        )),
    )
}

/// An answer for every question, as the phone sent it: landed. One for every
/// question, not the phone's: the PC's. A question with no answer at all:
/// the chat went on without one, as 2.1.283 does for answers keyed to no
/// question. `sent` is the entry's `{k, v}` pairs.
fn found_as(
    got: Option<&Vec<(String, String)>>,
    sent: Option<&Value>,
    name: &str,
) -> (String, Option<String>) {
    let mut same = true;
    for pair in sent.and_then(Value::as_array).into_iter().flatten() {
        let k = to_ps_string(pair.get("k"));
        let Some((_, v)) = got.and_then(|g| g.iter().find(|(q, _)| *q == k)) else {
            return (
                "dropped".into(),
                Some(format!(
                    "{name} went on without your answer - check it at the PC"
                )),
            );
        };
        same &= *v == to_ps_string(pair.get("v"));
    }
    (if same { "landed" } else { "pc first" }.into(), None)
}

/// [Get-ChatqAskResult](src/ask.ps1): the `tool_result` a transcript holds
/// for one call. None for none; else the answers of the last one that has
/// any, by question.
fn result_of(path: &Path, id: &str, fl: Flavour) -> Option<Option<Vec<(String, String)>>> {
    let tail = read_tail(path, TAIL, fl)?;
    let quoted = format!("\"{id}\"");
    let mut found = None;
    for l in tail.split('\n') {
        if !l.contains("\"tool_result\"") || !l.contains(&quoted) {
            continue;
        }
        let Ok(o) = serde_json::from_str::<Value>(&fix_lone_surrogates(l)) else {
            continue;
        };
        if !ieq(&to_ps_string(get(Some(&o), "type")), "user") {
            continue;
        }
        let answers = get(get(Some(&o), "toolUseResult"), "answers")
            .filter(|a| truthy(Some(a)))
            .map(|a| {
                a.as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, v)| (k.clone(), to_ps_string(Some(v))))
                    .collect()
            });
        found = Some(answers.or(found.flatten()));
    }
    found
}
