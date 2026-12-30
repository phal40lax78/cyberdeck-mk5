//! `chatqd offer-run`, a queued prompt offered to an Antigravity, Codex or
//! Copilot CLI chat that is open, and `chatqd offer-hook`, the hook in that
//! chat which takes it: the two ends of [chatq_core::hooklive], which says how
//! and why. A Copilot CLI's input box takes it too ([Keys]), whichever is
//! first.
//!
//! `offer-run --tool <cli> --offer <file> --id <chat> --transcript <file>
//! --open <path>` is the run's process: the prompt on stdin, the CLI's stream
//! on stdout, why it gave up on stderr, the exit codes of
//! [chatq_core::livesend]. `--open` is what says that a session has the chat:
//! Antigravity's presence lock, Codex's rollout, Copilot CLI's chat folder.

use crate::USAGE;
use crate::copilotbox::{self, Typed};
use crate::livecli::Tail;
use crate::watch::presence_of;
use chatq_core::fsx;
use chatq_core::hooklive::{self, At, Follow, PASSES, Tool};
use chatq_core::live::procs;
use chatq_core::livesend::{CUT, NOT_SENT, UNSURE};
use chatq_core::paths::Paths;
use chatq_core::runpre::{Presence, copilot_holder, copilot_pid};
use chrono::Utc;
use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
struct Pace {
    look: Duration,
    /// between two looks at the presence lock
    lock: Duration,
    /// after a reply that ends an Antigravity turn: a task's end may start it
    /// again at once
    settle: Duration,
    /// from the end of a Copilot CLI turn to its hooks' take: the hooks of
    /// others may run first
    hooks: Duration,
    /// between two looks at an input box, each a process of its own
    keys: Duration,
    /// from the end of a turn, or the start, to the last look at the box
    idle: Duration,
    /// the settle while a background task of the turn is out, whose end goes on
    /// with it: a dev server never ends
    task: Duration,
    /// an offer is taken back from a chat that wrote nothing this long: a
    /// long command, or a question of its own
    untaken: Duration,
    /// from the hook's take to the prompt in the transcript
    landing: Duration,
    /// a turn that wrote nothing this long is no longer followed, nor waited
    /// for: Esc in the middle of a command may leave no step of its own
    quiet: Duration,
}

const PACE: Pace = Pace {
    look: Duration::from_millis(500),
    lock: Duration::from_secs(2),
    settle: Duration::from_secs(3),
    hooks: Duration::from_secs(20),
    keys: Duration::from_secs(3),
    idle: Duration::from_secs(60),
    task: Duration::from_secs(1200),
    untaken: Duration::from_secs(600),
    landing: Duration::from_secs(120),
    quiet: Duration::from_secs(1800),
};

struct Ask {
    tool: Tool,
    offer: PathBuf,
    id: String,
    transcript: PathBuf,
    open: String,
}

impl Ask {
    fn parse(args: &[String]) -> Option<Ask> {
        let of = |flag: &str| {
            let at = args.iter().step_by(2).position(|a| a == flag)? * 2;
            args.get(at + 1).cloned()
        };
        Some(Ask {
            tool: Tool::of(&of("--tool")?)?,
            offer: of("--offer")?.into(),
            id: of("--id")?,
            transcript: of("--transcript")?.into(),
            open: of("--open")?,
        })
    }
}

/// [Ask::parse]'s other side: the arguments the watcher starts it with.
pub fn args(tool: Tool, offer: &Path, id: &str, transcript: &str, open: &str) -> Vec<String> {
    vec![
        "offer-run".into(),
        "--tool".into(),
        tool.word().into(),
        "--offer".into(),
        offer.to_string_lossy().into_owned(),
        "--id".into(),
        id.into(),
        "--transcript".into(),
        transcript.into(),
        "--open".into(),
        open.into(),
    ]
}

/// `offer-run`.
pub fn offer_run(args: &[String]) -> ExitCode {
    let Some(ask) = Ask::parse(args) else {
        return ExitCode::from(USAGE);
    };
    let mut prompt = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut prompt);
    let prompt = String::from_utf8_lossy(&prompt);
    let mut open = || match ask.tool {
        Tool::Antigravity => presence_of(&ask.open) == Ok(Presence::Held),
        Tool::Codex => codex_open(Path::new(&ask.open)),
        // a process table that cannot be read says nothing of the chat
        Tool::Copilot => procs::snapshot().is_none_or(|all| copilot_holder(&ask.open, &all)),
    };
    let mut console = Console { dir: &ask.open };
    let keys = (cfg!(windows) && ask.tool == Tool::Copilot && copilotbox::typable(&prompt))
        .then_some(&mut console as &mut dyn Keys);
    match run(&ask, &prompt, &mut open, keys, PACE, &mut std::io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, why)) => {
            let _ = writeln!(std::io::stderr(), "{why}");
            ExitCode::from(code)
        }
    }
}

/// Whether a Codex has the chat of this rollout open. It keeps the file open
/// for writing; off Windows, where that cannot be asked, any hold of a codex's
/// is taken for it.
pub fn codex_open(rollout: &Path) -> bool {
    if cfg!(windows) {
        return fsx::write_held(rollout);
    }
    let held = fsx::holders(rollout);
    !held.is_empty()
        && procs::snapshot().is_some_and(|all| {
            all.iter()
                .any(|p| held.contains(&p.pid) && p.name.to_lowercase().starts_with("codex"))
        })
}

/// The chat's own input box.
trait Keys {
    /// It is empty, and nobody is typing.
    fn ready(&mut self) -> bool;
    fn type_in(&mut self, prompt: &str) -> Typed;
}

/// The box of the Copilot CLI that has the chat of this folder.
struct Console<'a> {
    dir: &'a str,
}

impl Console<'_> {
    fn pid(&self) -> Option<u32> {
        copilot_pid(self.dir, &procs::snapshot()?)
    }
}

impl Keys for Console<'_> {
    fn ready(&mut self) -> bool {
        self.pid().is_some_and(copilotbox::ready)
    }

    fn type_in(&mut self, prompt: &str) -> Typed {
        self.pid()
            .map_or(Typed::Not, |pid| copilotbox::type_in(pid, prompt))
    }
}

/// `offer-hook --tool <cli> --root R`: the hook in every chat of the user's
/// of that CLI: before each call of Antigravity's model, after each tool of
/// Codex's, as each turn of Copilot CLI's ends. Whatever goes wrong it has
/// nothing to add, and the chat goes on.
pub fn offer_hook(args: &[String]) -> ExitCode {
    let [t, tool, r, root] = args else {
        return ExitCode::from(USAGE);
    };
    let Some(tool) = Tool::of(tool).filter(|_| t == "--tool" && r == "--root") else {
        return ExitCode::from(USAGE);
    };
    let mut input = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut input);
    let input: Value = serde_json::from_slice(&input).unwrap_or_default();
    let file = (tool.chat_of(&input)).map(|id| Paths::new(root).live_offer(tool.word(), &id));
    let start_of = |pid| {
        if procs::exited(pid) {
            None
        } else {
            procs::start_of(pid)
        }
    };
    let prompt = file.and_then(|f| hooklive::take(&f, &start_of));
    let _ = writeln!(
        std::io::stdout(),
        "{}",
        hooklive::hook_answer(tool, prompt.as_deref())
    );
    ExitCode::SUCCESS
}

/// Where the prompt is.
enum Stage {
    Offered,
    Taken(Instant),
    Landed,
}

/// Offers the prompt and follows the turn that takes it to its end. `open`
/// says whether a session has the chat; `keys` is the chat's input box, which
/// one at rest takes the prompt by. Err is an exit code and why.
fn run(
    ask: &Ask,
    prompt: &str,
    open: &mut dyn FnMut() -> bool,
    mut keys: Option<&mut dyn Keys>,
    pace: Pace,
    out: &mut dyn Write,
) -> Result<(), (u8, String)> {
    let not_sent = |why: &str| Err((NOT_SENT, why.to_string()));
    let mut tail = Tail {
        path: &ask.transcript,
        pos: fs::metadata(&ask.transcript).map_or(0, |m| m.len()),
        part: Vec::new(),
    };
    // looked at again: the turn may have ended since the watcher's look
    let at = hooklive::at(ask.tool, &ask.transcript, Utc::now()).unwrap_or(At::Ended);
    if at != At::Work && keys.is_none() {
        return not_sent("its turn ended first");
    }
    // the files named under it count too
    if !hooklive::fits(ask.tool, prompt) {
        return not_sent("it is too long for the chat's hook");
    }
    let me = std::process::id();
    if let Err(e) = hooklive::offer(&ask.offer, prompt, me, procs::start_of(me)) {
        return not_sent(&format!("its prompt was not left for the hook: {e}"));
    }
    let mut say = |line: &str| {
        // the watcher is gone: nothing reads the rest
        writeln!(out, "{line}")
            .and_then(|()| out.flush())
            .map_err(|e| (CUT, e.to_string()))
    };
    let mut f = Follow::new(ask.tool, &ask.id, prompt, at);
    let mut stage = Stage::Offered;
    let mut wrote = Instant::now();
    let mut looked: Option<Instant> = None;
    let mut tried: Option<Instant> = None;
    let mut typed = false;
    loop {
        // the lock before the transcript: what the chat wrote last is then read
        let mut gone = false;
        if looked.is_none_or(|t| t.elapsed() >= pace.lock) {
            looked = Some(Instant::now());
            gone = !open();
        }
        if matches!(stage, Stage::Offered) && !ask.offer.exists() {
            stage = Stage::Taken(Instant::now());
        }
        for line in tail.lines() {
            wrote = Instant::now();
            for line in f.line(&line) {
                say(&line)?;
            }
            if f.over() {
                break;
            }
        }
        if f.landed {
            stage = Stage::Landed;
        }
        let still = wrote.elapsed();
        if let Some(k) = keys.as_deref_mut()
            && matches!(stage, Stage::Offered)
            && !gone
            && tried.is_none_or(|t| t.elapsed() >= pace.keys)
            && match f.at() {
                At::Work => hooklive::steerable(&ask.transcript, Utc::now()),
                _ => still >= pace.settle,
            }
        {
            tried = Some(Instant::now());
            // the offer is taken back before a key is sent: one way in, once
            if k.ready() {
                if hooklive::withdraw(&ask.offer) {
                    match k.type_in(prompt) {
                        Typed::Sent => {
                            typed = true;
                            wrote = Instant::now();
                            stage = Stage::Taken(wrote);
                        }
                        Typed::Not => {
                            let start = procs::start_of(me);
                            if let Err(e) = hooklive::offer(&ask.offer, prompt, me, start) {
                                let why = format!("its prompt was not left for the hook: {e}");
                                return not_sent(&why);
                            }
                        }
                        Typed::Left => {
                            let why = "it is in the chat's input box, not sent - look there";
                            return Err((UNSURE, why.into()));
                        }
                    }
                } else {
                    stage = Stage::Taken(Instant::now());
                }
                // what the chat wrote meanwhile is read before it is judged
                continue;
            }
        }
        // a turn of it that ended is where its hook runs, once it is written
        let at_end = ask.tool == Tool::Copilot
            && !f.landed
            && (f.at() == At::Ended || (keys.is_some() && f.at() != At::Work));
        let over = if at_end && keys.is_some() {
            pace.idle
        } else if at_end {
            pace.hooks
        } else if ask.tool != Tool::Antigravity {
            // these write a turn's end as one
            Duration::ZERO
        } else if f.at() == At::Ended && f.waits() {
            pace.task
        } else {
            pace.settle
        };
        let ended = f.at() != At::Work && (gone || still >= over);
        let passed = f.passed >= PASSES || (ended && at_end);
        let untaken = if ask.tool == Tool::Copilot {
            pace.quiet
        } else {
            pace.untaken
        };
        match stage {
            Stage::Offered if gone || ended || passed || still >= untaken => {
                if !hooklive::withdraw(&ask.offer) {
                    // the hook had it first
                    stage = Stage::Taken(Instant::now());
                } else if gone {
                    return not_sent("the chat was closed first");
                } else if ended && !passed {
                    return not_sent("its turn ended first");
                } else if passed && keys.is_some() {
                    return not_sent("its input box was in use, and chatq's hook did not take it");
                } else if passed {
                    let trust = if ask.tool == Tool::Codex {
                        "trust it under /hooks in codex, then "
                    } else {
                        ""
                    };
                    return not_sent(&format!(
                        "chatq's hook does not run in it - {trust}open the chat again"
                    ));
                } else {
                    return not_sent("the chat did not take it");
                }
            }
            // typed as its command runs, it is read when that ends
            Stage::Taken(_) if typed && !gone && f.at() == At::Work && still < pace.quiet => {}
            Stage::Taken(at)
                if gone || (if typed { still } else { at.elapsed() }) >= pace.landing =>
            {
                let why = "given to the open chat, which does not show it - look there";
                return Err((UNSURE, why.into()));
            }
            Stage::Landed if ended && f.at() == At::Stopped => {
                return Err((CUT, "stopped in the chat".into()));
            }
            Stage::Landed if ended => return say(&f.result()),
            Stage::Landed if gone => {
                return Err((CUT, "the chat was closed before it answered".into()));
            }
            Stage::Landed if still >= pace.quiet => {
                let why = "the chat took it and has written nothing for a while - look there";
                return Err((CUT, why.into()));
            }
            _ => {}
        }
        std::thread::sleep(pace.look);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs::OpenOptions;
    use std::thread::{sleep, spawn};

    const FAST: Pace = Pace {
        look: Duration::from_millis(10),
        lock: Duration::ZERO,
        settle: Duration::from_millis(400),
        hooks: Duration::from_millis(400),
        keys: Duration::from_millis(50),
        idle: Duration::from_millis(900),
        task: Duration::from_millis(1200),
        untaken: Duration::from_millis(1500),
        landing: Duration::from_millis(600),
        quiet: Duration::from_millis(1500),
    };

    /// An Antigravity chat whose last step is `last`.
    fn chat(name: &str, last: &str) -> Ask {
        chat_of(Tool::Antigravity, name, last)
    }

    fn chat_of(tool: Tool, name: &str, last: &str) -> Ask {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/chatqd-hook-live")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let ask = Ask {
            tool,
            offer: d.join("c1.json"),
            id: "c1".into(),
            transcript: d.join("transcript.jsonl"),
            open: String::new(),
        };
        fs::write(&ask.transcript, last).unwrap();
        ask
    }

    fn user(text: &str) -> String {
        let said = format!("<USER_REQUEST>\n{text}\n</USER_REQUEST>");
        format!("{}\n", json!({"type": "USER_INPUT", "content": said}))
    }

    fn reply(text: &str, calls: bool) -> String {
        let calls = if calls {
            json!([{"name": "x"}])
        } else {
            json!([])
        };
        let r = json!({"step_index": 3, "type": "PLANNER_RESPONSE", "status": "DONE",
            "content": text, "tool_calls": calls});
        format!("{r}\n")
    }

    fn add(path: &Path, text: &str) {
        let mut f = OpenOptions::new().append(true).open(path).unwrap();
        f.write_all(text.as_bytes()).unwrap();
    }

    /// The run of "do it", with `chat` played beside it once the offer is
    /// there; its end, and what it printed.
    fn go(
        ask: &Ask,
        open: &mut dyn FnMut() -> bool,
        chat: impl FnOnce(&Path, &Path) + Send + 'static,
    ) -> (Result<(), (u8, String)>, String) {
        let (offer, t) = (ask.offer.clone(), ask.transcript.clone());
        let beside = spawn(move || {
            let until = Instant::now() + Duration::from_secs(30);
            while !offer.exists() && Instant::now() < until {
                sleep(Duration::from_millis(5));
            }
            chat(&offer, &t);
        });
        let mut out = Vec::new();
        let end = run(ask, "do it", open, None, FAST, &mut out);
        beside.join().unwrap();
        assert!(!ask.offer.exists(), "no offer is left");
        (end, String::from_utf8(out).unwrap())
    }

    fn take(offer: &Path) -> Option<String> {
        hooklive::take(offer, &procs::start_of)
    }

    #[test]
    fn a_prompt_is_taken_and_followed_to_the_end_of_its_turn() {
        let ask = chat("ok", &user("theirs"));
        let (end, out) = go(&ask, &mut || true, |offer, t| {
            add(t, &reply("before", true));
            assert_eq!(take(offer).as_deref(), Some("do it"));
            add(t, &user("do it"));
            add(t, &reply("on it", true));
            // a line in two writes
            let r = reply("all done", false);
            add(t, &r[..20]);
            sleep(Duration::from_millis(60));
            add(t, &r[20..]);
        });
        assert_eq!(end, Ok(()));
        let lines: Vec<Value> = out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 4, "{out}");
        assert_eq!(lines[0]["event"], "init");
        assert_eq!(lines[1]["step_update"]["text_delta"], "on it");
        assert_eq!(lines[3]["result"]["response"], "all done");
    }

    #[test]
    fn a_reply_while_a_background_task_is_out_does_not_end_the_run() {
        let began = json!({"type": "GENERIC", "status": "RUNNING",
            "content": "a background task with task id: c1/t2"});
        let ended = json!({"type": "SYSTEM_MESSAGE", "content": "Task id \"c1/t2\" finished"});
        for ends in [true, false] {
            let ask = chat(&format!("task-{ends}"), &user("theirs"));
            let (began, ended) = (format!("{began}\n"), format!("{ended}\n"));
            let (end, out) = go(&ask, &mut || true, move |offer, t| {
                take(offer);
                add(t, &user("do it"));
                add(t, &began);
                add(t, &reply("waiting", false));
                if ends {
                    // past the settle, short of the task's own bound
                    sleep(Duration::from_millis(700));
                    add(t, &ended);
                    add(t, &reply("all done", false));
                }
            });
            assert_eq!(end, Ok(()));
            let last: Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
            let want = if ends { "all done" } else { "waiting" };
            assert_eq!(last["result"]["response"], want);
        }
    }

    #[test]
    fn a_turn_that_ends_first_gets_nothing() {
        // before the offer
        let ask = chat("ended", &reply("bye", false));
        let mut out = Vec::new();
        let end = run(&ask, "do it", &mut || true, None, FAST, &mut out);
        assert_eq!(end.unwrap_err().0, NOT_SENT);
        assert!(!ask.offer.exists());
        // while it stands
        let ask = chat("ends", &user("theirs"));
        let (end, out) = go(&ask, &mut || true, |_, t| add(t, &reply("bye", false)));
        assert_eq!(end.unwrap_err(), (NOT_SENT, "its turn ended first".into()));
        assert_eq!(out, "");
    }

    #[test]
    fn an_offer_nobody_takes_is_taken_back() {
        let ask = chat("untaken", &user("theirs"));
        let (end, _) = go(&ask, &mut || true, |_, _| {});
        assert_eq!(end.unwrap_err().0, NOT_SENT);
        let ask = chat("closed-first", &user("theirs"));
        let since = Instant::now();
        let mut open = || since.elapsed() < Duration::from_millis(300);
        let (end, _) = go(&ask, &mut open, |_, _| {});
        assert_eq!(
            end.unwrap_err(),
            (NOT_SENT, "the chat was closed first".into())
        );
    }

    #[test]
    fn a_prompt_taken_and_not_shown_is_left_to_the_user() {
        let ask = chat("unsure", &user("theirs"));
        let (end, _) = go(&ask, &mut || true, |offer, _| {
            take(offer);
        });
        assert_eq!(end.unwrap_err().0, UNSURE);
    }

    #[test]
    fn a_chat_stopped_closed_or_silent_mid_turn_is_a_failure_and_no_resend() {
        for (name, last) in [
            (
                "stopped",
                "{\"type\":\"PLANNER_RESPONSE\",\"status\":\"CANCELED\"}\n",
            ),
            ("silent", "{\"type\":\"GENERIC\",\"status\":\"RUNNING\"}\n"),
        ] {
            let ask = chat(name, &user("theirs"));
            let (end, _) = go(&ask, &mut || true, move |offer, t| {
                take(offer);
                add(t, &user("do it"));
                add(t, last);
            });
            assert_eq!(end.unwrap_err().0, CUT, "{name}");
        }
        let ask = chat("closed", &user("theirs"));
        let t = ask.transcript.clone();
        // closed once the prompt is in
        let mut open = || !fs::read_to_string(&t).unwrap().contains("do it");
        let (end, _) = go(&ask, &mut open, |offer, t| {
            take(offer);
            add(t, &user("do it"));
        });
        assert_eq!(end.unwrap_err().0, CUT);
    }

    /// A Codex record of now, and a Copilot CLI event.
    fn codex(ty: &str, payload: &Value) -> String {
        let at = Utc::now().to_rfc3339();
        format!(
            "{}\n",
            json!({"timestamp": at, "type": ty, "payload": payload})
        )
    }

    fn copilot(ty: &str, data: &Value) -> String {
        format!("{}\n", json!({"type": ty, "data": data}))
    }

    fn tool_end(tool: Tool) -> String {
        match tool {
            Tool::Codex => codex("response_item", &json!({"type": "custom_tool_call_output"})),
            _ => copilot("tool.execution_complete", &json!({"success": true})),
        }
    }

    fn at_work(tool: Tool) -> String {
        match tool {
            Tool::Codex => codex(
                "event_msg",
                &json!({"type": "task_started", "turn_id": "t"}),
            ),
            _ => copilot("user.message", &json!({})),
        }
    }

    fn turn_end(tool: Tool) -> String {
        match tool {
            Tool::Codex => codex(
                "event_msg",
                &json!({"type": "task_complete", "turn_id": "t", "last_agent_message": "did it"}),
            ),
            _ => {
                copilot("assistant.turn_start", &json!({}))
                    + &copilot("assistant.message", &json!({"content": "did it"}))
                    + &copilot("assistant.turn_end", &json!({}))
            }
        }
    }

    /// What the CLI writes of the prompt its hook answered with.
    fn given(tool: Tool, prompt: &str) -> String {
        let v: Value = serde_json::from_str(&hooklive::hook_answer(tool, Some(prompt))).unwrap();
        if tool == Tool::Copilot {
            return copilot("user.message", &json!({"content": v["reason"]}));
        }
        let text = &v["hookSpecificOutput"]["additionalContext"];
        let m = json!({"type": "message", "role": "developer",
            "content": [{"type": "input_text", "text": text}]});
        codex("response_item", &m) + &tool_end(tool)
    }

    /// Their end is written as one, so nothing after it is read.
    #[test]
    fn a_codex_or_copilot_chat_takes_it_and_its_turns_end_is_the_runs() {
        for tool in [Tool::Codex, Tool::Copilot] {
            let ask = chat_of(tool, &format!("ok-{}", tool.word()), &at_work(tool));
            let since = Instant::now();
            let (end, out) = go(&ask, &mut || true, move |offer, t| {
                add(t, &tool_end(tool));
                if tool == Tool::Copilot {
                    // its hook runs as the turn ends, a while after that is
                    // written
                    add(t, &turn_end(tool));
                    sleep(Duration::from_millis(100));
                }
                let prompt = take(offer).unwrap();
                add(t, &given(tool, &prompt));
                // the user's next turn, written with the end of this one
                add(t, &(turn_end(tool) + &at_work(tool)));
            });
            assert_eq!(end, Ok(()), "{out}");
            assert!(since.elapsed() < FAST.quiet, "{tool:?}");
            let last: Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
            let want = if tool == Tool::Codex {
                "turn.completed"
            } else {
                "result"
            };
            assert_eq!(last["type"], want);
        }
    }

    /// Codex runs no hook its user has not trusted, and an open chat has the
    /// hooks it was opened with.
    #[test]
    fn a_chat_that_passes_the_offer_by_has_no_hook() {
        for tool in [Tool::Codex, Tool::Copilot] {
            let ask = chat_of(tool, &format!("passed-{}", tool.word()), &at_work(tool));
            let (end, _) = go(&ask, &mut || true, move |_, t| {
                for _ in 0..PASSES {
                    add(t, &tool_end(tool));
                }
                if tool == Tool::Copilot {
                    add(t, &turn_end(tool));
                }
            });
            let (code, why) = end.unwrap_err();
            assert_eq!(code, NOT_SENT);
            assert!(why.contains("hook does not run"), "{why}");
            assert_eq!(why.contains("/hooks"), tool == Tool::Codex, "{why}");
        }
    }

    /// Copilot CLI runs no hook as a turn is stopped, and its tools say
    /// nothing of one.
    #[test]
    fn a_copilot_turn_stopped_first_leaves_the_prompt_waiting() {
        let tool = Tool::Copilot;
        let ask = chat_of(tool, "copilot-stopped", &at_work(tool));
        let (end, _) = go(&ask, &mut || true, move |_, t| {
            for _ in 0..=PASSES {
                add(t, &tool_end(tool));
            }
            sleep(Duration::from_millis(60));
            add(t, &copilot("abort", &json!({})));
        });
        assert_eq!(end.unwrap_err(), (NOT_SENT, "its turn ended first".into()));
    }

    /// An input box that is free from the look `free` on, and what a key press
    /// in it does.
    struct Fake<'a> {
        ask: &'a Ask,
        free: usize,
        looks: usize,
        does: Typed,
    }

    impl Keys for Fake<'_> {
        fn ready(&mut self) -> bool {
            self.looks += 1;
            self.looks > self.free
        }

        fn type_in(&mut self, prompt: &str) -> Typed {
            assert!(!self.ask.offer.exists(), "no hook can take it as well");
            if self.does == Typed::Sent {
                let said = copilot("user.message", &json!({"content": prompt}));
                add(&self.ask.transcript, &(said + &turn_end(Tool::Copilot)));
            }
            self.does
        }
    }

    fn typed(ask: &Ask, free: usize, does: Typed) -> (Result<(), (u8, String)>, usize) {
        let mut keys = Fake {
            ask,
            free,
            looks: 0,
            does,
        };
        let mut out = Vec::new();
        let end = run(ask, "do it", &mut || true, Some(&mut keys), FAST, &mut out);
        assert!(!ask.offer.exists(), "no offer is left");
        if end.is_ok() {
            let out = String::from_utf8(out).unwrap();
            assert!(out.contains("did it"), "{out}");
        }
        (end, keys.looks)
    }

    /// A chat at rest runs no hook: the prompt is typed, once its box is free.
    #[test]
    fn an_idle_copilot_chat_is_typed_into() {
        let idle = turn_end(Tool::Copilot);
        for free in [0, 3] {
            let ask = chat_of(Tool::Copilot, &format!("typed-{free}"), &idle);
            assert_eq!(typed(&ask, free, Typed::Sent), (Ok(()), free + 1));
        }
        let ask = chat_of(Tool::Copilot, "typed-busy", &idle);
        let (end, looks) = typed(&ask, usize::MAX, Typed::Sent);
        let (code, why) = end.unwrap_err();
        assert_eq!(code, NOT_SENT);
        assert!(why.contains("input box was in use"), "{why}");
        assert!(looks > 1);
        // no key went in: tried again until the time is up
        let ask = chat_of(Tool::Copilot, "typed-not", &idle);
        let (end, looks) = typed(&ask, 0, Typed::Not);
        assert_eq!(end.unwrap_err().0, NOT_SENT);
        assert!(looks > 1);
        // half done is the user's to look at, never tried again
        let ask = chat_of(Tool::Copilot, "typed-left", &idle);
        let (end, looks) = typed(&ask, 0, Typed::Left);
        assert_eq!((end.unwrap_err().0, looks), (UNSURE, 1));
    }

    /// At work it is typed only as a shell command of the chat's own runs;
    /// until then the hook has the offer.
    #[test]
    fn a_copilot_chat_at_work_is_typed_into_as_its_command_runs() {
        let at = "2026-12-29T17:21:52.232Z";
        let begun = |name: &str| {
            let e = json!({"type": "tool.execution_start", "timestamp": at,
                "data": {"toolCallId": "a", "toolName": name}});
            format!("{}{e}\n", at_work(Tool::Copilot))
        };
        let ask = chat_of(Tool::Copilot, "typed-steer", &begun("powershell"));
        assert_eq!(typed(&ask, 0, Typed::Sent), (Ok(()), 1));
        let ask = chat_of(Tool::Copilot, "typed-other", &begun("ask_user"));
        let (end, looks) = typed(&ask, 0, Typed::Sent);
        assert_eq!((end.unwrap_err().0, looks), (NOT_SENT, 0));
    }

    #[test]
    fn a_prompt_the_hook_would_cut_is_not_offered() {
        let ask = chat_of(Tool::Codex, "long", &at_work(Tool::Codex));
        let long = "x".repeat(20_000);
        let end = run(&ask, &long, &mut || true, None, FAST, &mut Vec::new());
        assert_eq!(end.unwrap_err().0, NOT_SENT);
        assert!(!ask.offer.exists());
    }

    #[test]
    fn the_arguments_come_back_as_given() {
        for tool in Tool::ALL {
            let a = args(tool, Path::new("o f"), "c1", "t.jsonl", "l.lock");
            let ask = Ask::parse(&a[1..]).unwrap();
            assert_eq!((ask.tool, ask.offer.as_path()), (tool, Path::new("o f")));
            assert_eq!((ask.id.as_str(), ask.open.as_str()), ("c1", "l.lock"));
            assert_eq!(ask.transcript, Path::new("t.jsonl"));
            assert!(Ask::parse(&a[1..7]).is_none());
        }
    }
}
