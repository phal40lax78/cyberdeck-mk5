//! A queued prompt sent into a Claude chat that is at work, in place of
//! waiting for it: what `chatqd live-run` decides from plain inputs. Rust
//! only, with no PowerShell twin.
//!
//! Claude Code reads a message from another session between two tool calls,
//! or starts a turn on it when only the chat's agents are out
//! (code.claude.com/docs/en/cross-session-messaging). Its inbox takes one
//! from a Claude session alone, so a small `claude -p`, the relay, makes the
//! one SendMessage call. The relay's model is never shown the prompt: it
//! sends a placeholder to [PLACEHOLDER], and a PreToolUse hook puts the
//! chat's name and the prompt in its place ([hook_answer]). Where the hook
//! does not run, the placeholder is a name no session has, and nothing goes.
//!
//! `live-run` stands in claude's place as the run's process. It prints the
//! lines of `claude -p --output-format stream-json` from the chat's own
//! transcript ([Follow]), so the watcher and the post-run read it as any run.
//! What a stream cannot say goes by its exit code ([verdict]).
//!
//! Codex and Copilot CLI take one through a hook of theirs
//! ([crate::hooklive]), Antigravity through its language server
//! ([crate::hubrun]).

use crate::hooklive::Tool;
use crate::json::{eq_str, get, ieq, to_ps_string, truthy};
use crate::live::background::SDK_ENTRYPOINTS;
use crate::live::types::Entry;
use serde_json::{Value, json};
use std::path::Path;

/// Exit code: nothing reached the chat; the job goes back to waiting for it.
pub const NOT_SENT: u8 = 80;
/// Exit code: it may have reached the chat. Never sent again: the user looks.
pub const UNSURE: u8 = 81;
/// Exit code: it reached the chat, whose turn did not end.
pub const CUT: u8 = 82;

/// The way into an open chat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Claude's, through the inbox of the process of this pid
    Claude(i32),
    /// one of agy's in a terminal, through its own server at this port
    /// ([crate::hubrun])
    Server(u32),
    /// another CLI's, through its hook, or typed into Copilot CLI's box
    /// ([crate::hooklive])
    Hook(Tool),
}

/// The name the relay's model is told to send to.
pub const PLACEHOLDER: &str = "chatq-placeholder";

/// Said after the prompt: it reaches the chat as another session's message,
/// which a chat may take for a request to answer that session. After, so the
/// record of it still begins with the prompt, as [crate::transcript]'s
/// landed check reads one.
const HERE: &str = "(Queued for this chat in chatq by its user. Do it here, in this chat: \
the session that passed it on reads no reply.)";

/// The message a prompt goes as.
pub fn body(prompt: &str) -> String {
    format!("{}\n\n{HERE}", prompt.trim_end())
}

fn text(v: &Value, name: &str) -> String {
    to_ps_string(get(Some(v), name))
}

/// Whether a job's prompt can go into a chat at work. Not:
/// - a continue: a chat at work goes on by itself;
/// - a mode, model or effort of the job's own: the chat has its own;
/// - a chat that bypasses permissions: it holds a message from a session
///   that does not until someone lets it in;
/// - a `/command`: a message is plain text there, so it would not run;
/// - a prompt on CLAUDE.md or Claude's settings: Claude Code tells a chat
///   never to change those on another session's word;
/// - a Haiku chat: in the middle of a turn it left the message undone 2
///   times in 4, as not from its user, where Sonnet and Opus did it 6 in 6
///   (2026-12-28);
/// - a job whose one try did not go (`liveOff`).
pub fn takes(job: &Value, prompt: &str) -> bool {
    let set = |n: &str| truthy(get(Some(job), n));
    let low = prompt.to_lowercase();
    eq_str(get(Some(job), "provider"), "claude")
        && !["auto", "mode", "runModel", "effort", "liveOff"]
            .into_iter()
            .any(set)
        && !ieq(&text(job, "kind"), "continue")
        && !ieq(&text(job, "retryAs"), "continue")
        && !ieq(&text(job, "modeAtQueue"), "bypassPermissions")
        && !text(job, "model").to_lowercase().contains("haiku")
        && !low.trim().is_empty()
        && !low.trim_start().starts_with('/')
        && !["claude.md", ".claude", "settings.json"]
            .iter()
            .any(|w| low.contains(w))
}

/// The one process that has the chat, of its live entries: a window's or a
/// terminal's, and not one that waits on the user (a permission or a
/// question: a message would sit behind it).
pub fn holder(live: &[Entry]) -> Option<&Entry> {
    match live {
        [e] if (e.kind.is_empty() || ieq(&e.kind, "interactive"))
            && !SDK_ENTRYPOINTS.contains(&e.entrypoint.as_str())
            && !ieq(&e.status, "waiting") =>
        {
            Some(e)
        }
        _ => None,
    }
}

/// The name a message reaches the chat `sid` of process `pid` by, from its
/// registry file under `dir`: Err with why not. A name another live process
/// has too is none, as it says no one chat.
pub fn name_of(
    dir: &Path,
    pid: i32,
    sid: &str,
    alive: &dyn Fn(u32) -> bool,
) -> Result<String, String> {
    let read = |p: &Path| -> Option<Value> { serde_json::from_slice(&std::fs::read(p).ok()?).ok() };
    let own = dir.join(format!("{pid}.json"));
    let e = read(&own).ok_or("the chat's process is gone")?;
    if !ieq(&text(&e, "sessionId"), sid) {
        return Err("its process has another chat now".into());
    }
    let name = text(&e, "name");
    if name.is_empty() || text(&e, "messagingSocketPath").is_empty() {
        return Err("its Claude Code takes no messages".into());
    }
    let twin = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|f| f.path())
        .filter(|p| *p != own)
        .filter_map(|p| read(&p))
        .any(|o| {
            ieq(&text(&o, "name"), &name)
                && get(Some(&o), "pid")
                    .and_then(Value::as_u64)
                    .and_then(|p| u32::try_from(p).ok())
                    .is_some_and(alive)
        });
    if twin {
        return Err("another open chat has the same name".into());
    }
    Ok(name)
}

/// The relay's arguments: no settings, tools or MCP servers but its own, and
/// no transcript left behind.
pub fn relay_args(settings: &str) -> Vec<String> {
    [
        "-p",
        "--model",
        "haiku",
        "--name",
        "chatq",
        "--no-session-persistence",
        "--tools",
        "SendMessage",
        "--setting-sources",
        "",
        "--strict-mcp-config",
        "--settings",
        settings,
        "--output-format",
        "stream-json",
        "--verbose",
        "--system-prompt",
        "You call one tool, once, as told, and then stop.",
    ]
    .map(String::from)
    .into()
}

/// What the relay is asked.
pub fn relay_prompt() -> String {
    format!(
        "Call SendMessage with to \"{PLACEHOLDER}\", summary \"queued prompt\" and message \"x\"."
    )
}

/// The relay's `--settings`: chatqd at `exe` answers for its SendMessage
/// (`live-hook`).
pub fn relay_settings(exe: &str) -> String {
    let command = format!("exec {} live-hook", crate::askplugin::sq(exe));
    json!({"hooks": {"PreToolUse": [{"matcher": "SendMessage", "hooks": [
        {"type": "command", "command": command, "timeout": 20}
    ]}]}})
    .to_string()
}

/// What the hook prints for the one call it lets through: the chat's name and
/// the prompt in place of the relay's own input.
pub fn hook_answer(name: &str, body: &str) -> String {
    json!({"hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": "allow",
        "updatedInput": {"to": name, "summary": "queued prompt", "message": body},
    }})
    .to_string()
}

/// What it prints for any call after: the prompt goes once.
pub fn hook_deny() -> String {
    json!({"hookSpecificOutput": {
        "hookEventName": "PreToolUse",
        "permissionDecision": "deny",
        "permissionDecisionReason": "already sent",
    }})
    .to_string()
}

/// What the relay's stream says of the send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    Yes,
    /// refused, or never asked for
    No(String),
    /// asked for, with no answer read
    Unknown,
}

/// [Sent] of the relay's `stream-json` lines: the first SendMessage result's
/// `success`.
pub fn sent(lines: &[String]) -> Sent {
    let mut asked = false;
    for line in lines {
        let Ok(o) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let parts = o["message"]["content"].as_array();
        let has = |kind: &str| parts.is_some_and(|a| a.iter().any(|c| c["type"] == kind));
        asked |= o["type"] == "assistant" && has("tool_use");
        if o["type"] == "user" && has("tool_result") {
            let r = &o["tool_use_result"];
            return match r["success"].as_bool() {
                Some(true) => Sent::Yes,
                Some(false) => Sent::No(one_line(r["message"].as_str().unwrap_or("refused"))),
                // an error, such as a denied call, is a string
                None => match r.as_str() {
                    Some(s) => Sent::No(one_line(s)),
                    None => Sent::Unknown,
                },
            };
        }
    }
    if asked {
        Sent::Unknown
    } else {
        Sent::No("the relay did not send it".into())
    }
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The outcome of a `live-run` that ended by one of its own codes, its reason
/// on stderr; None for any other, which its stream tells.
pub fn verdict(exit_code: i32, std_err: &str) -> Option<Value> {
    let kind = match u8::try_from(exit_code).ok()? {
        NOT_SENT => "held",
        UNSURE => "needs-input",
        CUT => "failed",
        _ => return None,
    };
    Some(json!({"kind": kind, "reason": one_line(std_err)}))
}

/// The text a message from another session brought: `origin.body` of a `user`
/// record (it started a turn) or of an `attachment` one (read mid-turn).
/// None for any other record, the inbox's own (`queue-operation`) among them:
/// it stands there before the chat reads it.
pub fn peer_body(rec: &Value) -> Option<&str> {
    if rec["type"] != "user" && rec["type"] != "attachment" {
        return None;
    }
    [&rec["origin"], &rec["attachment"]["origin"]]
        .into_iter()
        .find(|o| o["kind"] == "peer")?["body"]
        .as_str()
}

/// How the turn that read the prompt stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// the prompt is not in the transcript yet
    Unread,
    Going,
    /// its last reply ended it, unless more follows at once
    Ended,
    /// an API error or a limit ended it
    Broke,
    /// the user stopped it
    Stopped,
}

/// The chat's transcript, read on from where it was before the send.
pub struct Follow {
    want: String,
    pub turn: Turn,
    last: String,
    status: Value,
}

fn same(s: &str) -> String {
    s.replace("\r\n", "\n").trim().to_string()
}

impl Follow {
    pub fn new(prompt: &str) -> Follow {
        Follow {
            want: same(prompt),
            turn: Turn::Unread,
            last: String::new(),
            status: Value::Null,
        }
    }

    /// One whole line of the transcript: the stream line it makes, if any.
    pub fn line(&mut self, line: &str) -> Option<String> {
        let rec: Value = serde_json::from_str(line).ok()?;
        if self.turn == Turn::Unread {
            if peer_body(&rec).is_some_and(|b| same(b) == self.want) {
                self.turn = Turn::Going;
            }
            return None;
        }
        if rec["isSidechain"] == true {
            return None;
        }
        let said = said(&rec);
        if rec["type"] == "user" {
            self.turn = if said.starts_with("[Request interrupted by user") {
                Turn::Stopped
            } else {
                Turn::Going
            };
            return None;
        }
        if rec["type"] != "assistant" {
            return None;
        }
        if !said.is_empty() {
            self.last = said;
        }
        let broke = rec["isApiErrorMessage"] == true;
        self.status = if broke {
            rec["apiErrorStatus"].clone()
        } else {
            Value::Null
        };
        let over = ["end_turn", "stop_sequence", "max_tokens", "refusal"]
            .iter()
            .any(|w| rec["message"]["stop_reason"] == *w);
        self.turn = match (broke, over) {
            (true, _) => Turn::Broke,
            (_, true) => Turn::Ended,
            _ => Turn::Going,
        };
        // the stream's readers want `type` first
        let mut rest = rec;
        rest.as_object_mut()?.shift_remove("type");
        let rest = rest.to_string();
        Some(format!("{{\"type\":\"assistant\",{}", &rest[1..]))
    }

    /// The `result` line of a turn that ended or broke.
    pub fn result(&self, sid: &str) -> String {
        json!({
            "type": "result",
            "subtype": "success",
            "is_error": self.turn == Turn::Broke,
            "api_error_status": self.status,
            "result": self.last,
            "session_id": sid,
        })
        .to_string()
    }
}

/// A record's text: its `content` where that is a string, else its `text`
/// parts.
fn said(rec: &Value) -> String {
    match &rec["message"]["content"] {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome;
    use crate::probe::Proc;
    use crate::stream::St;
    use crate::time::Flavour;

    #[test]
    fn only_a_plain_prompt_with_the_chats_own_settings_goes_in() {
        let job = json!({"provider": "claude", "kind": "resume", "modeAtQueue": "acceptEdits"});
        assert!(takes(&job, "fix the build\n"));
        for p in [
            "",
            " \n",
            "/compact",
            "  /clear",
            "add it to CLAUDE.md",
            "edit .claude/x",
        ] {
            assert!(!takes(&job, p), "{p:?}");
        }
        for (k, v) in [
            ("provider", json!("codex")),
            ("kind", json!("continue")),
            ("retryAs", json!("continue")),
            ("auto", json!(true)),
            ("mode", json!("plan")),
            ("runModel", json!("opus")),
            ("model", json!("claude-haiku-5-5")),
            ("effort", json!("high")),
            ("liveOff", json!(true)),
            ("modeAtQueue", json!("bypassPermissions")),
        ] {
            let mut j = job.clone();
            j[k] = v;
            assert!(!takes(&j, "fix the build"), "{k}");
        }
    }

    #[test]
    fn the_message_begins_with_the_prompt() {
        let b = body("fix it\n");
        assert!(b.starts_with("fix it\n\n(Queued for this chat"), "{b}");
        assert!(!b.contains("  "), "{b}");
    }

    #[test]
    fn the_holder_is_one_window_or_terminal_that_asks_nothing() {
        let e = |status: &str, kind: &str, from: &str| Entry {
            status: status.into(),
            kind: kind.into(),
            entrypoint: from.into(),
            ..Entry::default()
        };
        let busy = e("busy", "interactive", "claude-vscode");
        assert!(holder(std::slice::from_ref(&busy)).is_some());
        assert!(holder(&[e("shell", "", "cli")]).is_some());
        assert!(holder(&[]).is_none());
        assert!(holder(&[busy.clone(), busy]).is_none(), "two have it open");
        assert!(holder(&[e("waiting", "interactive", "claude-vscode")]).is_none());
        assert!(holder(&[e("busy", "print", "cli")]).is_none());
        assert!(holder(&[e("busy", "interactive", "sdk-cli")]).is_none());
    }

    #[test]
    fn a_name_is_the_chats_own_and_no_other_live_ones() {
        let d = std::env::temp_dir().join(format!("core-livesend-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let put = |pid: i32, sid: &str, name: &str, pipe: &str| {
            let v =
                json!({"pid": pid, "sessionId": sid, "name": name, "messagingSocketPath": pipe});
            std::fs::write(d.join(format!("{pid}.json")), v.to_string()).unwrap();
        };
        put(7, "S", "Fix it", "p");
        put(8, "T", "fix it", "p");
        let ask = |pid, sid: &str, other: bool| name_of(&d, pid, sid, &|_| other);
        assert_eq!(ask(7, "s", false).unwrap(), "Fix it", "8 is a dead one's");
        assert!(ask(7, "S", true).unwrap_err().contains("same name"));
        assert!(ask(7, "X", false).unwrap_err().contains("another chat"));
        assert!(ask(9, "S", false).unwrap_err().contains("gone"));
        put(7, "S", "Fix it", "");
        assert!(ask(7, "S", false).unwrap_err().contains("no messages"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_send_is_read_from_the_tools_own_answer() {
        let used = json!({"type": "assistant", "message": {"content": [{"type": "tool_use"}]}});
        let got = |r: Value| {
            json!({"type": "user", "message": {"content": [{"type": "tool_result"}]},
                "tool_use_result": r})
        };
        let ask = |v: &[Value]| sent(&v.iter().map(Value::to_string).collect::<Vec<_>>());
        assert_eq!(
            ask(&[used.clone(), got(json!({"success": true}))]),
            Sent::Yes
        );
        assert_eq!(
            ask(&[
                used.clone(),
                got(json!({"success": false, "message": "No agent\nnamed x"}))
            ]),
            Sent::No("No agent named x".into())
        );
        assert_eq!(
            ask(&[used.clone(), got(json!("Error: denied"))]),
            Sent::No("Error: denied".into())
        );
        assert_eq!(ask(&[used]), Sent::Unknown);
        assert!(matches!(ask(&[]), Sent::No(_)));
    }

    fn reply(text: &str, stop: &str) -> String {
        json!({"parentUuid": "u", "type": "assistant", "message": {"model": "claude-x",
            "content": [{"type": "text", "text": text}], "stop_reason": stop}})
        .to_string()
    }

    fn outcome_of(lines: &[String]) -> Value {
        let mut st = St::new();
        for l in lines {
            st.update_claude(l, Flavour::Core);
        }
        let p = Proc {
            exit_code: 0,
            std_err: String::new(),
            stopped: None,
            pid: 1,
        };
        outcome::claude(&st, &p, Flavour::Core).unwrap().to_json()
    }

    #[test]
    fn a_turn_is_followed_from_the_prompt_to_its_last_reply() {
        let mut f = Follow::new("fix it\r\nnow\n");
        assert!(f.line(&reply("the turn before", "end_turn")).is_none());
        let other = json!({"type": "user", "origin": {"kind": "peer", "body": "else"}});
        f.line(&other.to_string());
        assert_eq!(f.turn, Turn::Unread);
        let mid = json!({"type": "attachment", "attachment": {"type": "queued_command",
            "origin": {"kind": "peer", "body": "fix it\nnow"}}});
        f.line(&mid.to_string());
        assert_eq!(f.turn, Turn::Going);
        let mut out = Vec::new();
        out.extend(f.line(&reply("on it", "tool_use")));
        assert_eq!(f.turn, Turn::Going);
        let side = json!({"type": "assistant", "isSidechain": true,
            "message": {"stop_reason": "end_turn"}});
        assert!(f.line(&side.to_string()).is_none());
        assert_eq!(f.turn, Turn::Going, "an agent's end is not the chat's");
        out.extend(f.line(&reply("fixed", "end_turn")));
        assert_eq!(f.turn, Turn::Ended);
        out.push(f.result("S"));
        let o = outcome_of(&out);
        assert_eq!(o["kind"], "done", "{o}");
        assert_eq!(o["excerpt"], "fixed");
    }

    #[test]
    fn a_limit_and_a_stop_end_the_turn() {
        let start = json!({"type": "user", "origin": {"kind": "peer", "body": "go"}}).to_string();
        let mut f = Follow::new("go");
        f.line(&start);
        let limit = json!({"type": "assistant", "isApiErrorMessage": true, "error": "rate_limit",
            "message": {"model": "<synthetic>", "stop_reason": "stop_sequence",
                "content": [{"type": "text", "text": "You've hit your session limit"}]}});
        let line = f.line(&limit.to_string()).unwrap();
        assert_eq!(f.turn, Turn::Broke);
        assert_eq!(outcome_of(&[line, f.result("S")])["kind"], "limited");

        let mut f = Follow::new("go");
        f.line(&start);
        let stop = json!({"type": "user", "message": {"content": [
            {"type": "text", "text": "[Request interrupted by user for tool use]"}]}});
        f.line(&stop.to_string());
        assert_eq!(f.turn, Turn::Stopped);
    }

    #[test]
    fn its_own_codes_are_outcomes_and_no_other_is() {
        let v = |c| verdict(c, " why\nnot ");
        assert_eq!(v(80), Some(json!({"kind": "held", "reason": "why not"})));
        assert_eq!(v(81).unwrap()["kind"], "needs-input");
        assert_eq!(v(82).unwrap()["kind"], "failed");
        assert!(v(0).is_none() && v(1).is_none() && v(-1).is_none());
    }
}
