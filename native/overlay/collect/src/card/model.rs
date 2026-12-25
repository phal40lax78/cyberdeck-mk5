//! Get-ChatOverlayCardModel: what a row's hover card shows, from the row, its
//! transcript's tail and the prompts known for it. A row's own state says
//! whether it works or waits - the transcript cannot tell a call that runs
//! from one that asks you. The object keeps PowerShell's key order.

use super::CardEnv;
use super::secrets::hide_secrets;
use super::source::Source;
use super::tail::{CardTail, Compact, Step, TOO_LONG};
use super::words::{DOT, call_label, card_arg, card_time, limit_text, plain, tool_name, whole};
use crate::tail::{net_trim, squash};
use crate::types::wall_of_ms;
use crate::words::{overlay_ms, text};
use chatq_core::json::{get, truthy};
use serde_json::{Map, Value, json};

/// The prompt shown: `@{ Text; At }`.
struct You {
    text: String,
    at: Option<i64>,
}

/// A tool call as the card says it: `{Tool, What}`.
fn said(s: &Step, cwd: &str, env: &CardEnv) -> Value {
    json!({"Tool": tool_name(&s.name), "What": card_arg(&s.name, &s.arg, cwd, env.fl)})
}

pub fn card_model(
    row: &Value,
    tail: Option<&CardTail>,
    src: Option<&Source>,
    now_ms: i64,
    env: &CardEnv,
) -> Result<Value, String> {
    let fl = env.fl;
    let now = wall_of_ms(now_ms, env.zone).ok_or_else(|| {
        format!("Valid values are between ... (Parameter 'milliseconds'): {now_ms}")
    })?;
    let time = |ms: Option<i64>| card_time(ms, now, env.zone);
    let g = |k: &str| get(Some(row), k);
    let st = text(g("status"));
    let cwd = text(g("cwd"));
    let open = tail.and_then(|t| t.open.as_ref());
    let is = |w: &str| st.eq_ignore_ascii_case(w);
    let mut label = "NOW";
    let mut tone = st.clone();
    let mut tool: Option<String> = None;
    let mut what = String::new();
    let mut from: Option<i64> = None;
    let mut at = String::new();
    let mut shown: Option<&str> = None;
    // the call at work's label (words::call_label), Rust only: the foot
    // says it as the stream's calls say theirs. A wait to allow a call
    // keeps its words: what is allowed is what runs
    let mut call: Option<String> = None;
    if is("busy") || is("running") {
        if is("running") {
            label = "RUNNING";
        }
        if let Some(o) = open {
            shown = Some(&o.id);
            tool = Some(tool_name(&o.name));
            what = card_arg(&o.name, &o.arg, &cwd, fl);
            call = Some(call_label(&o.name, &o.label, &o.arg, &what));
            from = o.at;
        } else if is("busy") {
            what = if truthy(g("detail")) {
                text(g("detail"))
            } else {
                "working".into()
            };
        } else {
            what = text(g("stateWords"));
        }
    } else if is("waiting") || is("needs-input") {
        label = "WAITS";
        tone = "waiting".into();
        match open {
            Some(o) if is("waiting") => {
                shown = Some(&o.id);
                from = o.at;
                if o.name.eq_ignore_ascii_case("AskUserQuestion") {
                    tool = Some("Asks".into());
                    what = hide_secrets(&o.arg, fl);
                } else if o.name.eq_ignore_ascii_case("ExitPlanMode") {
                    tool = Some("Plan to approve".into());
                    what = hide_secrets(&o.arg, fl);
                } else {
                    tool = Some(format!("Allow {}", tool_name(&o.name)));
                    what = card_arg(&o.name, &o.arg, &cwd, fl);
                }
            }
            _ => {
                what = if truthy(g("detail")) {
                    text(g("detail"))
                } else {
                    "needs you".into()
                };
            }
        }
    } else if is("cutoff") {
        label = "CUT OFF";
        let d = text(g("detail"));
        const LEAD: &str = "cut off - ";
        what = match d.get(..LEAD.len()) {
            Some(h) if h.eq_ignore_ascii_case(LEAD) => d[LEAD.len()..].to_string(),
            _ => d,
        };
    } else if is("queued") {
        label = "QUEUED";
        what = text(g("stateWords"));
    } else {
        // idle, or a Recent chat: done for now, or stopped by you
        tone = if is("recent") { "recent" } else { "idle" }.into();
        match tail {
            Some(t) if t.stopped => {
                label = "STOPPED";
                at = time(t.stopped_at)?;
            }
            _ => {
                label = "FINISHED";
                let ms = tail
                    .and_then(|t| t.reply_at)
                    .filter(|&m| m != 0)
                    .or_else(|| overlay_ms(g("since")));
                at = time(ms)?;
            }
        }
    }
    // a todo list's call says nothing TASKS does not
    let steps: Vec<Value> = tail
        .map(|t| t.steps.as_slice())
        .unwrap_or_default()
        .iter()
        .filter(|s| {
            !shown.is_some_and(|id| s.id.eq_ignore_ascii_case(id))
                && !s.name.eq_ignore_ascii_case("TodoWrite")
        })
        .map(|s| said(s, &cwd, env))
        .take(3)
        .collect();
    let mut tasks = Value::Null;
    let mut todos = Value::Null;
    if let Some(td) = tail.and_then(|t| t.todo.as_ref())
        && td.done < td.count
    {
        let mut s = format!("{} of {}", td.done, td.count);
        if let Some(a) = td.active.as_ref().filter(|a| !a.is_empty()) {
            s.push_str(&format!(" {DOT} {a}"));
        }
        tasks = s.into();
        todos = td
            .items
            .iter()
            .take(20)
            .map(|(t, state)| {
                json!({"Text": limit_text(net_trim(&squash(&hide_secrets(t, fl))), 120, true), "State": state})
            })
            .collect::<Vec<_>>()
            .into();
    }
    // a job's own prompt is what it sends; else the newest the tail holds -
    // in no words, a picture alone, it is shown as none, never as an older
    // prompt's - else the one the pass found, else Claude Code's cut copy
    let you = if let Some(p) = src.and_then(|s| s.prompt.as_ref()) {
        Some(You {
            text: p.text.clone(),
            at: p.at,
        })
    } else if let Some(t) =
        tail.filter(|t| t.prompt.is_some() || t.prompt_at.is_some_and(|a| a != 0))
    {
        t.prompt.as_ref().map(|p| You {
            text: p.clone(),
            at: t.prompt_at,
        })
    } else if let Some(k) = src.and_then(|s| s.known.as_ref()) {
        Some(You {
            text: k.text.clone(),
            at: k.at,
        })
    } else {
        tail.and_then(|t| t.last_prompt.as_ref()).map(|p| You {
            text: p.clone(),
            at: None,
        })
    };
    // each turn item with the time it was said, for the calls to sit among
    let mut turns: Vec<(Value, Option<i64>)> = Vec::new();
    if let Some(y) = you.as_ref().filter(|y| !y.text.is_empty()) {
        turns.push((
            json!({"Who": "YOU", "At": time(y.at)?, "Text": plain(&y.text)}),
            y.at,
        ));
    }
    if let Some(r) = tail.and_then(|t| t.reply.as_ref().map(|r| (r, t.reply_at))) {
        let c = (
            json!({"Who": "CLAUDE", "At": time(r.1)?, "Text": whole(r.0)}),
            r.1,
        );
        // a prompt sent after it, not yet answered: the reply came first
        let first = !turns.is_empty()
            && match (you.as_ref().and_then(|y| y.at), r.1) {
                (Some(a), Some(b)) => a != 0 && b != 0 && a > b,
                _ => false,
            };
        if first {
            turns.insert(0, c);
        } else {
            turns.push(c);
        }
    }
    // what the user answered to a question in the newest turn, among its
    // items by time: each after the last said at or before it, an item with
    // no time counting as before
    if let Some(t) = tail.filter(|_| !turns.is_empty()) {
        for a in &t.answers {
            let slot = turns
                .iter()
                .rposition(|(_, ts)| match (ts.filter(|&x| x != 0), a.at) {
                    (Some(x), Some(w)) => x <= w,
                    (None, _) => true,
                    (Some(_), None) => false,
                })
                .map_or(0, |i| i + 1);
            turns.insert(
                slot,
                (
                    json!({"Who": "YOU", "At": time(a.at)?, "Text": plain(&a.text)}),
                    a.at,
                ),
            );
        }
    }
    // the talk before them, as far back as the tail reached
    if let Some(t) = tail.filter(|_| !turns.is_empty()) {
        let mut older = Vec::new();
        for u in &t.talk {
            let words = if u.who == "YOU" {
                plain(&u.text)
            } else {
                whole(&u.text)
            };
            older.push((
                json!({"Who": u.who, "At": time(u.at)?, "Text": words}),
                u.at,
            ));
        }
        older.append(&mut turns);
        turns = older;
    }
    // the calls and the compactions among them, oldest first: each after the
    // last turn item said at or before it, an item with no time counting as
    // before; a call with no time of its own is taken to be at the time of the
    // call before it. A compaction with no time comes first of the items, one
    // with the time of a call after it. The call at the foot (shown) and a
    // todo list's are not in the stream
    let mut at_each: Vec<Vec<Value>> = vec![Vec::new(); turns.len() + 1];
    let mut prev: Option<i64> = None;
    let mut notes = tail
        .map(|t| t.compacts.as_slice())
        .unwrap_or_default()
        .iter()
        .peekable();
    let mut put = |item: Value, when: Option<i64>| {
        let slot = turns
            .iter()
            .rposition(|(_, ts)| match (ts.filter(|&x| x != 0), when) {
                (Some(x), Some(w)) => x <= w,
                (None, _) => true,
                (Some(_), None) => false,
            })
            .map_or(0, |i| i + 1);
        at_each[slot].push(item);
    };
    let note = |c: &Compact| -> Result<(Value, Option<i64>), String> {
        Ok((
            // a left-out line's note keeps its place by `at` but shows no time
            json!({"Who": "NOTE", "At": time(c.at.filter(|_| c.text != TOO_LONG))?, "Text": c.text}),
            c.at.filter(|&a| a != 0),
        ))
    };
    for c in tail
        .map(|t| t.calls.as_slice())
        .unwrap_or_default()
        .iter()
        .filter(|c| {
            !shown.is_some_and(|id| c.id.eq_ignore_ascii_case(id))
                && !c.name.eq_ignore_ascii_case("TodoWrite")
        })
    {
        let when = c.at.filter(|&a| a != 0).or(prev);
        prev = when;
        // the notes before this call: no time of their own, or earlier
        while let Some(n) = notes.next_if(|n| match (n.at.filter(|&a| a != 0), when) {
            (None, _) => true,
            (Some(a), Some(w)) => a < w,
            (Some(_), None) => false,
        }) {
            let (item, w) = note(n)?;
            put(item, w);
        }
        // "Label" and "Id" are Rust only: what the bubble shows after the
        // tool, and the call's id, which keys a folded run
        let what = card_arg(&c.name, &c.arg, &cwd, fl);
        put(
            json!({"Who": "CALL", "At": time(c.at)?, "Tool": tool_name(&c.name),
            "What": what, "Label": call_label(&c.name, &c.label, &c.arg, &what), "Id": c.id}),
            when,
        );
    }
    for n in notes {
        let (item, w) = note(n)?;
        put(item, w);
    }
    let mut stream: Vec<Value> = Vec::new();
    let mut calls = at_each.into_iter();
    stream.extend(calls.next().unwrap_or_default());
    for ((turn, _), after) in turns.into_iter().zip(calls) {
        stream.push(turn);
        stream.extend(after);
    }
    let turns = stream;
    let mut m = Map::new();
    m.insert("Project".into(), text(g("project")).into());
    m.insert("Title".into(), plain(&text(g("title"))).into());
    m.insert("Label".into(), label.into());
    m.insert("Tone".into(), tone.into());
    m.insert("Tool".into(), tool.map_or(Value::Null, Value::from));
    m.insert("What".into(), what.into());
    if let Some(c) = call {
        m.insert("Call".into(), c.into());
    }
    m.insert("From".into(), from.map_or(Value::Null, Value::from));
    m.insert("At".into(), at.into());
    m.insert("Steps".into(), steps.into());
    m.insert("Tasks".into(), tasks);
    m.insert("Todos".into(), todos);
    m.insert("Turns".into(), turns.into());
    Ok(Value::Object(m))
}
