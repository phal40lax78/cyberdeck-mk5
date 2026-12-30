//! A run through the Antigravity sidebar's hub, or the server of an agy in a
//! terminal, which answers the same calls: what `chatqd hub-run` does. One
//! prompt into a chat the hub has, written as agy -p
//! --output-format stream-json writes a run - init, one step_update per
//! planner reply, result - so the watcher reads it as it reads agy: the run, and
//! its cancel. The hub, the clock, the note
//! and stdout are [HubIo]'s, so a vector scripts all four.
//!
//! A chat at work is not waited for: the hub puts the prompt into the running
//! turn at its next step (language server 2.43.0), or keeps it for the turn's
//! end (2.42.0). Either way the run's part starts where the prompt shows.
//!
//! Never sent twice: the prompt goes in one call, and nothing after it sends
//! again, whatever fails.
//! Vector: native/vectors/agy-hub.json.

use crate::json::{get, ieq, to_ps_string};
use crate::time::Instant;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::time::Duration;

/// `$script:ChatAgyHubPollSec`
pub const POLL: Duration = Duration::from_secs(2);
/// `$script:ChatAgyHubStartSec`: how long a sent turn may take to show.
pub const START: Duration = Duration::from_secs(60);
/// How long a command left in the background is waited for: its end goes on
/// with the turn, but a dev server never ends.
const TASK: Duration = Duration::from_secs(1200);
const CALL: Duration = Duration::from_secs(30);
const CANCEL_CALL: Duration = Duration::from_secs(10);
const IDLE: &str = "CASCADE_RUN_STATUS_IDLE";

/// What a hub run reads and does.
pub trait HubIo {
    /// The port of the home's live hub, None for none; [HubIo::call] then
    /// goes to that hub.
    fn hub(&mut self) -> Option<u32>;
    /// One Connect call. Err is a fixed text, never the body, the URL or
    /// the token.
    fn call(&mut self, method: &str, body: &Value, limit: Duration) -> Result<Value, String>;
    /// One line of stdout.
    fn emit(&mut self, line: &Value);
    /// Waits one poll.
    fn pause(&mut self);
    fn now(&mut self) -> Instant;
    /// Writes the chat's note that a prompt of ours is sent.
    fn note(&mut self) -> Result<(), String>;
    /// Removes the note; whether there was one.
    fn take_note(&mut self) -> bool;
    /// What has the chat, in the words of a failure.
    fn who(&self) -> &'static str {
        "the Antigravity sidebar"
    }
}

/// The note's file name under data/agy-hub-sent: the chat's id with all but
/// word characters and `-` taken out, as Get-ChatAgyHubSentPath names it.
pub fn note_name(id: &str) -> String {
    id.chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .collect()
}

fn fail(io: &mut dyn HubIo, why: &str) -> i32 {
    let units: Vec<u16> = why.encode_utf16().collect();
    let why = if units.len() > 200 {
        format!("{}...", String::from_utf16_lossy(&units[..199]))
    } else {
        why.to_string()
    };
    io.emit(&json!({"event": "result", "result": {"status": "ERROR", "error": why}}));
    1
}

/// `@($t.trajectory.steps) | Where-Object { $null -ne $_ }`
fn steps(t: &Value) -> Vec<Value> {
    match get(get(Some(t), "trajectory"), "steps") {
        Some(Value::Array(a)) => a.iter().filter(|s| !s.is_null()).cloned().collect(),
        Some(Value::Null) | None => Vec::new(),
        Some(one) => vec![one.clone()],
    }
}

/// A status the hub leaves out is the enum's first value, idle.
fn idle(t: &Value) -> bool {
    let s = to_ps_string(get(Some(t), "status"));
    s.is_empty() || ieq(&s, IDLE)
}

/// A text as two sides of the hub may write it.
fn plain(text: &str) -> String {
    text.replace("\r\n", "\n").trim().to_string()
}

/// Whether `step` is the user message `prompt`.
fn says(step: &Value, prompt: &str) -> bool {
    if !ieq(
        &to_ps_string(get(Some(step), "type")),
        "CORTEX_STEP_TYPE_USER_INPUT",
    ) {
        return false;
    }
    let input = set(Some(step), "userInput");
    let items: String = match set(input, "items") {
        Some(Value::Array(a)) => a
            .iter()
            .map(|i| to_ps_string(get(Some(i), "text")))
            .collect(),
        _ => String::new(),
    };
    let prompt = plain(prompt);
    plain(&items) == prompt || plain(&to_ps_string(get(input, "userResponse"))) == prompt
}

fn set<'a>(v: Option<&'a Value>, name: &str) -> Option<&'a Value> {
    get(v, name).filter(|v| !v.is_null())
}

/// How long ago `since` was; none for a clock that went back.
fn waited(io: &mut dyn HubIo, since: Instant) -> Duration {
    (io.now() - since).to_std().unwrap_or_default()
}

/// The bridge: agy's exit code, 0 for a SUCCESS result and 1 for any other.
/// `port` is the one the launch read; `start` is [START].
pub fn run(io: &mut dyn HubIo, port: u32, id: &str, prompt: &str, start: Duration) -> i32 {
    if io.hub() != Some(port) {
        let why = format!("{} closed before the prompt was sent", io.who());
        return fail(io, &why);
    }
    io.emit(&json!({"event": "init", "conversation_id": id, "init": {}}));
    let ask = json!({ "cascadeId": id });
    io.take_note();
    let sent = (|| -> Result<(usize, bool), String> {
        let mut t = io.call("GetCascadeTrajectory", &ask, CALL)?;
        // a command is the chat's, not words for the turn at work: that turn
        // is waited out (only the run's cancel ends the wait)
        while !idle(&t) && prompt.trim_start().starts_with('/') {
            io.pause();
            t = io.call("GetCascadeTrajectory", &ask, CALL)?;
        }
        let joins = !idle(&t);
        // noted first: a kill between the note and the send cancels a turn
        // that is idle, which is harmless. Not noted into a turn at work: a
        // cancel would end the user's own work
        if !joins {
            io.note()?;
        }
        let body = json!({"cascadeId": id, "items": [{"text": prompt}]});
        io.call("SendUserCascadeMessage", &body, CALL)?;
        Ok((steps(&t).len(), joins))
    })();
    let (mut from, joins) = match sent {
        Ok(n) => n,
        Err(why) => return fail(io, &why),
    };
    // the prompt is in the chat: at once in an idle one, where it shows in
    // one at work
    let mut landed = !joins;
    let mut since = io.now();
    let (mut busy, mut misses, mut turns) = (false, 0, 0);
    let mut last = String::new();
    let mut error: Option<String> = None;
    let mut done: HashSet<usize> = HashSet::new();
    // idle with a command in the background, since
    let mut task: Option<Instant> = None;
    loop {
        io.pause();
        let t = match io.call("GetCascadeTrajectory", &ask, CALL) {
            Ok(t) => t,
            Err(_) => {
                misses += 1;
                if misses >= 3 {
                    let why = format!(
                        "{} stopped answering mid-turn - the turn may still finish there",
                        io.who()
                    );
                    return fail(io, &why);
                }
                continue;
            }
        };
        misses = 0;
        let steps = steps(&t);
        let is_idle = idle(&t);
        if !landed {
            // the steps up to the prompt are the user's own turn's
            if let Some(at) = (from..steps.len()).find(|i| says(&steps[*i], prompt)) {
                landed = true;
                from = at + 1;
                since = io.now();
            } else {
                if !is_idle {
                    since = io.now();
                } else if waited(io, since) >= start {
                    return fail(
                        io,
                        "the Antigravity chat has not read the prompt - look there before sending it again",
                    );
                }
                continue;
            }
        }
        busy |= !is_idle;
        let mut fresh = false;
        for (i, step) in steps.iter().enumerate().skip(from) {
            let reply = set(Some(step), "plannerResponse");
            let em = set(Some(step), "errorMessage");
            if em.is_some()
                || ieq(
                    &to_ps_string(get(Some(step), "type")),
                    "CORTEX_STEP_TYPE_ERROR_MESSAGE",
                )
            {
                let short = to_ps_string(get(get(em, "error"), "shortError"));
                error = Some(if short.is_empty() {
                    format!("{} ended the turn with an error", io.who())
                } else {
                    short
                });
                fresh = true;
            } else if let Some(reply) = reply {
                fresh = true;
                // a reply is whole once a later step exists or the chat is idle
                if !done.contains(&i) && (i + 1 < steps.len() || is_idle) {
                    done.insert(i);
                    turns += 1;
                    let text = to_ps_string(get(Some(reply), "response"));
                    if !text.is_empty() {
                        last.clone_from(&text);
                    }
                    io.emit(&json!({"event": "step_update", "step_update": {
                        "step_index": i, "state": "DONE",
                        "step_type": "agent_response", "text_delta": text}}));
                }
            }
        }
        if !is_idle {
            task = None;
        } else if busy || fresh {
            let out = steps[from.min(steps.len())..].iter().any(|s| {
                ieq(
                    &to_ps_string(get(Some(s), "status")),
                    "CORTEX_STEP_STATUS_RUNNING",
                )
            });
            if out {
                let now = io.now();
                if waited(io, *task.get_or_insert(now)) < TASK {
                    continue;
                }
            } else if task.take().is_some() {
                // it ended, which wakes the chat: one more look
                continue;
            }
            break;
        }
        if is_idle && !busy && waited(io, since) >= start {
            let why = format!("{} did not start the turn", io.who());
            return fail(io, &why);
        }
    }
    if let Some(why) = error {
        return fail(io, &why);
    }
    io.emit(&json!({"event": "result",
        "result": {"status": "SUCCESS", "response": last, "num_turns": turns}}));
    0
}

/// Ends the running turn of a chat in the sidebar, when a prompt of ours was
/// sent into it while idle (its note, taken here): one still waiting to send,
/// or sent into the user's own turn, ends nothing. Best effort; whether the
/// hub took it.
pub fn cancel(io: &mut dyn HubIo, port: u32, id: &str) -> bool {
    if !io.take_note() || io.hub() != Some(port) {
        return false;
    }
    io.call(
        "CancelCascadeInvocation",
        &json!({ "cascadeId": id }),
        CANCEL_CALL,
    )
    .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct Fake {
        port: Option<u32>,
        answers: VecDeque<Result<Value, String>>,
        calls: Vec<String>,
        lines: Vec<Value>,
        noted: bool,
        note_fails: bool,
        secs: i64,
    }

    impl HubIo for Fake {
        fn hub(&mut self) -> Option<u32> {
            self.port
        }
        fn call(&mut self, method: &str, _: &Value, _: Duration) -> Result<Value, String> {
            self.calls.push(method.to_string());
            self.answers
                .pop_front()
                .unwrap_or_else(|| Err("no more".into()))
        }
        fn emit(&mut self, line: &Value) {
            self.lines.push(line.clone());
        }
        fn pause(&mut self) {
            self.secs += 2;
        }
        fn now(&mut self) -> Instant {
            chrono::DateTime::UNIX_EPOCH + chrono::TimeDelta::seconds(self.secs)
        }
        fn note(&mut self) -> Result<(), String> {
            if self.note_fails {
                return Err("no note".into());
            }
            self.noted = true;
            Ok(())
        }
        fn take_note(&mut self) -> bool {
            std::mem::take(&mut self.noted)
        }
    }

    fn fake(answers: Vec<Result<Value, String>>) -> Fake {
        Fake {
            port: Some(5),
            answers: answers.into(),
            ..Fake::default()
        }
    }

    #[test]
    fn a_note_that_cannot_be_written_stops_the_prompt() {
        let mut io = fake(vec![Ok(json!({}))]);
        io.note_fails = true;
        assert_eq!(run(&mut io, 5, "c", "p", START), 1);
        assert_eq!(io.calls, ["GetCascadeTrajectory"]);
    }

    fn chat(status: &str, steps: &[Value]) -> Result<Value, String> {
        Ok(json!({"trajectory": {"steps": steps},
            "status": format!("CASCADE_RUN_STATUS_{status}")}))
    }

    fn user(text: &str) -> Value {
        json!({"type": "CORTEX_STEP_TYPE_USER_INPUT", "userInput": {"items": [{"text": text}]}})
    }

    fn reply(text: &str) -> Value {
        json!({"type": "CORTEX_STEP_TYPE_PLANNER_RESPONSE", "plannerResponse": {"response": text}})
    }

    fn said(io: &Fake) -> Vec<&str> {
        io.lines
            .iter()
            .filter_map(|l| l["step_update"]["text_delta"].as_str())
            .collect()
    }

    #[test]
    fn a_prompt_joins_the_turn_at_work_and_only_what_follows_is_ours() {
        let (a, b) = (user("theirs"), reply("working"));
        let failed = json!({"type": "CORTEX_STEP_TYPE_ERROR_MESSAGE"});
        let ours = user("line 1\nline 2\n");
        let mut io = fake(vec![
            chat("RUNNING", std::slice::from_ref(&a)),
            Ok(json!({})),
            chat("RUNNING", &[a.clone(), b.clone(), failed.clone()]),
            chat(
                "RUNNING",
                &[a.clone(), b.clone(), failed.clone(), ours.clone()],
            ),
            chat("IDLE", &[a, b, failed, ours, reply("done")]),
        ]);
        assert_eq!(run(&mut io, 5, "c", "line 1\r\nline 2", START), 0);
        assert_eq!(io.calls[1], "SendUserCascadeMessage");
        assert_eq!(said(&io), ["done"]);
        // a cancel must not end the user's own turn
        assert!(!io.noted);
    }

    #[test]
    fn a_prompt_the_hub_keeps_for_the_turns_end_is_followed_there() {
        let (a, b) = (user("theirs"), reply("their answer"));
        let mut answers = vec![chat("RUNNING", std::slice::from_ref(&a)), Ok(json!({}))];
        // longer than START, all of it the user's own turn
        answers.extend((0..60).map(|_| chat("RUNNING", std::slice::from_ref(&a))));
        answers.push(chat("IDLE", &[a.clone(), b.clone()]));
        answers.push(chat("RUNNING", &[a.clone(), b.clone(), user("p")]));
        answers.push(chat("IDLE", &[a, b, user("p"), reply("ours")]));
        let mut io = fake(answers);
        assert_eq!(run(&mut io, 5, "c", "p", START), 0);
        assert_eq!(said(&io), ["ours"]);
    }

    #[test]
    fn a_prompt_the_chat_never_reads_is_said_and_not_sent_again() {
        let a = [user("p"), reply("their answer")];
        let mut answers = vec![chat("RUNNING", &a[..1]), Ok(json!({}))];
        answers.extend((0..40).map(|_| chat("IDLE", &a)));
        let mut io = fake(answers);
        assert_eq!(run(&mut io, 5, "c", "p", START), 1);
        let sends = io.calls.iter().filter(|c| c.starts_with("Send")).count();
        assert_eq!((sends, said(&io).len()), (1, 0));
        let why = io.lines[1]["result"]["error"].as_str().unwrap();
        assert!(why.contains("has not read the prompt"), "{why}");
    }

    #[test]
    fn a_command_in_the_background_is_waited_for_but_not_for_ever() {
        let command = |status: &str| {
            json!({"type": "CORTEX_STEP_TYPE_RUN_COMMAND",
                "status": format!("CORTEX_STEP_STATUS_{status}")})
        };
        let out = [user("p"), command("RUNNING"), reply("waiting")];
        let over = [user("p"), command("DONE"), reply("waiting")];
        let mut all = over.to_vec();
        all.push(reply("done"));
        let mut io = fake(vec![
            chat("IDLE", &[]),
            Ok(json!({})),
            chat("RUNNING", &out[..2]),
            chat("IDLE", &out),
            chat("IDLE", &out),
            chat("IDLE", &over),
            chat("RUNNING", &over),
            chat("IDLE", &all),
        ]);
        assert_eq!(run(&mut io, 5, "c", "p", START), 0);
        assert_eq!(said(&io), ["waiting", "done"]);
        // a server the turn leaves running
        let mut answers = vec![chat("IDLE", &[]), Ok(json!({}))];
        answers.extend((0..700).map(|_| chat("IDLE", &out)));
        let mut io = fake(answers);
        assert_eq!(run(&mut io, 5, "c", "p", START), 0);
        assert_eq!(io.secs, 1202);
    }

    #[test]
    fn a_command_waits_for_the_turn_at_work_to_end() {
        let a = user("theirs");
        let mut io = fake(vec![
            chat("RUNNING", std::slice::from_ref(&a)),
            chat("IDLE", std::slice::from_ref(&a)),
            Ok(json!({})),
            chat("IDLE", &[a, user("/plan"), reply("ours")]),
        ]);
        assert_eq!(run(&mut io, 5, "c", "/plan", START), 0);
        assert_eq!(io.calls[2], "SendUserCascadeMessage");
        assert_eq!(said(&io), ["ours"]);
        assert!(io.noted);
    }

    #[test]
    fn a_send_in_doubt_is_reported_and_never_sent_again() {
        let mut io = fake(vec![
            Ok(json!({})),
            Err("the Antigravity sidebar did not answer".into()),
        ]);
        assert_eq!(run(&mut io, 5, "c", "p", START), 1);
        assert_eq!(io.calls, ["GetCascadeTrajectory", "SendUserCascadeMessage"]);
        assert_eq!(io.lines[1]["result"]["status"], "ERROR");
        // the note stays: a cancel may still end a turn that began
        assert!(io.noted);
    }

    #[test]
    fn another_port_sends_nothing_and_says_no_init() {
        let mut io = fake(Vec::new());
        assert_eq!(run(&mut io, 6, "c", "p", START), 1);
        assert!(io.calls.is_empty());
        assert_eq!(io.lines.len(), 1);
    }

    #[test]
    fn a_cancel_without_a_note_sends_nothing() {
        let mut io = fake(vec![Ok(json!({}))]);
        assert!(!cancel(&mut io, 5, "c"));
        assert!(io.calls.is_empty());
        io.noted = true;
        assert!(cancel(&mut io, 5, "c"));
        assert_eq!(io.calls, ["CancelCascadeInvocation"]);
        assert!(!io.noted);
    }

    #[test]
    fn a_note_name_drops_what_a_file_name_cannot_hold() {
        assert_eq!(note_name("a-1_b.\\..\\c"), "a-1_bc");
    }
}
