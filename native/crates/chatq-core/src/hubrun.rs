//! A run through the Antigravity sidebar's hub, what `chatqd hub-run` does:
//! one prompt into a chat the hub has, written as agy -p
//! --output-format stream-json writes a run - init, one step_update per
//! planner reply, result - so the watcher reads it as it reads agy: the run, and
//! its cancel. The hub, the clock, the note
//! and stdout are [HubIo]'s, so a vector scripts all four.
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

fn set<'a>(v: Option<&'a Value>, name: &str) -> Option<&'a Value> {
    get(v, name).filter(|v| !v.is_null())
}

/// The bridge: agy's exit code, 0 for a SUCCESS result and 1 for any other.
/// `port` is the one the launch read; `start` is [START].
pub fn run(io: &mut dyn HubIo, port: u32, id: &str, prompt: &str, start: Duration) -> i32 {
    if io.hub() != Some(port) {
        return fail(
            io,
            "the Antigravity sidebar closed before the prompt was sent",
        );
    }
    io.emit(&json!({"event": "init", "conversation_id": id, "init": {}}));
    let ask = json!({ "cascadeId": id });
    io.take_note();
    let sent = (|| -> Result<usize, String> {
        // the user's own turn in the sidebar: waited out (only the run's
        // cancel ends the wait)
        let mut t = io.call("GetCascadeTrajectory", &ask, CALL)?;
        while !idle(&t) {
            io.pause();
            t = io.call("GetCascadeTrajectory", &ask, CALL)?;
        }
        let before = steps(&t).len();
        // noted first: a kill between the note and the send cancels a turn
        // that is idle, which is harmless
        io.note()?;
        let body = json!({"cascadeId": id, "items": [{"text": prompt}]});
        io.call("SendUserCascadeMessage", &body, CALL)?;
        Ok(before)
    })();
    let before = match sent {
        Ok(n) => n,
        Err(why) => return fail(io, &why),
    };
    let sent_at = io.now();
    let (mut busy, mut misses, mut turns) = (false, 0, 0);
    let mut last = String::new();
    let mut error: Option<String> = None;
    let mut done: HashSet<usize> = HashSet::new();
    loop {
        io.pause();
        let t = match io.call("GetCascadeTrajectory", &ask, CALL) {
            Ok(t) => t,
            Err(_) => {
                misses += 1;
                if misses >= 3 {
                    return fail(
                        io,
                        "the Antigravity sidebar stopped answering mid-turn - the turn may still finish there",
                    );
                }
                continue;
            }
        };
        misses = 0;
        let steps = steps(&t);
        let is_idle = idle(&t);
        busy |= !is_idle;
        let mut fresh = false;
        for (i, step) in steps.iter().enumerate().skip(before) {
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
                    "the Antigravity sidebar ended the turn with an error".into()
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
        if is_idle && (busy || fresh) {
            break;
        }
        if is_idle
            && !busy
            && (io.now() - sent_at)
                .to_std()
                .is_ok_and(|waited| waited >= start)
        {
            return fail(io, "the Antigravity sidebar did not start the turn");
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
/// sent into it (its note, taken here): a bridge still waiting out the
/// user's own turn sends nothing. Best effort; whether the hub took it.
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
