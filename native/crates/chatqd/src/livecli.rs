//! `chatqd live-run`, a queued prompt sent into a Claude chat that is at work,
//! and `chatqd live-hook`, which puts the prompt in the relay's one message:
//! the two ends of [chatq_core::livesend], which says how and why.
//!
//! `live-run --sessions <dir> --session <id> --pid <n> --transcript <file>
//! --settings <file> --claude <exe>` is the run's process: the prompt on
//! stdin, `claude`'s stream on stdout, why it gave up on stderr.
//! `CHATQ_LIVE_MSG` names the file the hook's answer waits in, which the
//! relay and its hook inherit.

use crate::USAGE;
use crate::cli::run::{self, Spec};
use chatq_core::json::{eq_str, get, ieq, to_ps_string};
use chatq_core::live::procs;
use chatq_core::livesend::{self, CUT, Follow, NOT_SENT, Sent, Turn, UNSURE};
use chatq_core::time::Flavour;
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// Names the file of the hook's answer.
pub const MSG_ENV: &str = "CHATQ_LIVE_MSG";

/// How long the relay gets for its one call; it takes about 3 s.
const RELAY_TIMEOUT: Duration = Duration::from_secs(90);

/// How often the transcript and the chat's process are looked at, and what
/// each wait is.
#[derive(Clone, Copy)]
struct Pace {
    look: Duration,
    /// between two looks at the process: each lists every process
    alive: Duration,
    /// after a reply that ends the turn: its other parts are records of
    /// their own, and a message of the user's may keep the turn going
    settle: Duration,
    /// a chat idle this long reads nothing more
    idle: Duration,
}

const PACE: Pace = Pace {
    look: Duration::from_millis(500),
    alive: Duration::from_secs(2),
    settle: Duration::from_secs(3),
    idle: Duration::from_secs(30),
};

/// `live-run`'s arguments.
struct Ask {
    sessions: PathBuf,
    session: String,
    pid: i32,
    transcript: PathBuf,
    settings: String,
    claude: String,
}

impl Ask {
    fn parse(args: &[String]) -> Option<Ask> {
        let of = |flag: &str| {
            let at = args.iter().step_by(2).position(|a| a == flag)? * 2;
            args.get(at + 1).cloned()
        };
        Some(Ask {
            sessions: of("--sessions")?.into(),
            session: of("--session")?,
            pid: of("--pid")?.parse().ok()?,
            transcript: of("--transcript")?.into(),
            settings: of("--settings")?,
            claude: of("--claude")?,
        })
    }
}

/// [Ask::parse]'s other side: the arguments the watcher starts it with.
pub fn args(
    sessions: &Path,
    session: &str,
    pid: i32,
    transcript: &str,
    settings: &Path,
    claude: &str,
) -> Vec<String> {
    vec![
        "live-run".into(),
        "--sessions".into(),
        sessions.to_string_lossy().into_owned(),
        "--session".into(),
        session.into(),
        "--pid".into(),
        pid.to_string(),
        "--transcript".into(),
        transcript.into(),
        "--settings".into(),
        settings.to_string_lossy().into_owned(),
        "--claude".into(),
        claude.into(),
    ]
}

/// [livesend::name_of] over the processes there are.
pub fn name_of(sessions: &Path, pid: i32, session: &str) -> Result<String, String> {
    let list = procs::snapshot().ok_or("the processes could not be listed")?;
    livesend::name_of(sessions, pid, session, &|p| list.iter().any(|x| x.pid == p))
}

/// `live-run`.
pub fn live_run(args: &[String]) -> ExitCode {
    let (Some(ask), Some(msg)) = (Ask::parse(args), std::env::var_os(MSG_ENV)) else {
        return ExitCode::from(USAGE);
    };
    let msg = PathBuf::from(msg);
    let mut prompt = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut prompt);
    let body = livesend::body(&String::from_utf8_lossy(&prompt));
    let mut relay = |name: &str| relay(&ask, &msg, name, &body);
    let end = send(&ask, &body, &mut relay, PACE, &mut std::io::stdout());
    let _ = fs::remove_file(&msg);
    match end {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, why)) => {
            let _ = writeln!(std::io::stderr(), "{why}");
            ExitCode::from(code)
        }
    }
}

/// `live-hook`: the relay's PreToolUse hook. The answer's file is taken away
/// first, so no second call can send the prompt again.
pub fn live_hook() -> ExitCode {
    let answer = std::env::var_os(MSG_ENV).and_then(|msg| {
        let msg = PathBuf::from(msg);
        let taken = msg.with_extension("sent");
        fs::rename(&msg, &taken).ok()?;
        let text = fs::read_to_string(&taken).ok();
        let _ = fs::remove_file(&taken);
        text
    });
    let answer = answer.unwrap_or_else(livesend::hook_deny);
    let _ = writeln!(std::io::stdout(), "{answer}");
    ExitCode::SUCCESS
}

/// The relay, to its end.
fn relay(ask: &Ask, msg: &Path, name: &str, body: &str) -> Sent {
    if let Err(e) = chatq_core::fsx::save_text(msg, &livesend::hook_answer(name, body)) {
        return Sent::No(format!("its message was not written: {e}"));
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    let ran = run::run(&mut Spec {
        exe: &ask.claude,
        args: &livesend::relay_args(&ask.settings),
        work_dir: &cwd.to_string_lossy(),
        env: None,
        stdin: &livesend::relay_prompt(),
        timeout: RELAY_TIMEOUT,
        fl: Flavour::Core,
        spool: &msg.with_extension("err"),
        log: None,
        stdin_file: None,
        on_line: None,
        tick: None,
    });
    match ran {
        Ok(r) => livesend::sent(&r.lines),
        Err(e) => Sent::No(e),
    }
}

/// The chat's process, as its registry file has it.
enum Chat {
    Gone,
    Idle,
    Busy,
}

fn chat(ask: &Ask) -> Chat {
    let file = ask.sessions.join(format!("{}.json", ask.pid));
    let e: Value = fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let ours = ieq(&to_ps_string(get(Some(&e), "sessionId")), &ask.session);
    if !ours || !u32::try_from(ask.pid).is_ok_and(procs::alive) {
        Chat::Gone
    } else if eq_str(get(Some(&e), "status"), "idle") {
        Chat::Idle
    } else {
        Chat::Busy
    }
}

/// The transcript's whole lines, read on from `pos`.
pub(crate) struct Tail<'a> {
    pub path: &'a Path,
    pub pos: u64,
    pub part: Vec<u8>,
}

impl Tail<'_> {
    pub fn lines(&mut self) -> Vec<String> {
        let mut got = Vec::new();
        if let Ok(mut f) = File::open(self.path)
            && f.seek(SeekFrom::Start(self.pos)).is_ok()
        {
            let _ = f.read_to_end(&mut got);
        }
        self.pos += got.len() as u64;
        self.part.extend(got);
        let Some(end) = self.part.iter().rposition(|b| *b == b'\n') else {
            return Vec::new();
        };
        let rest = self.part.split_off(end + 1);
        let whole = std::mem::replace(&mut self.part, rest);
        String::from_utf8_lossy(&whole)
            .lines()
            .map(String::from)
            .collect()
    }
}

/// Sends the message and follows the turn that reads it to its end. Err is an
/// exit code of [livesend] and why.
fn send(
    ask: &Ask,
    body: &str,
    relay: &mut dyn FnMut(&str) -> Sent,
    pace: Pace,
    out: &mut dyn Write,
) -> Result<(), (u8, String)> {
    let not_sent = |why: String| (NOT_SENT, why);
    // looked at again: the chat may have ended since the watcher's look
    let name = name_of(&ask.sessions, ask.pid, &ask.session).map_err(not_sent)?;
    let mut tail = Tail {
        path: &ask.transcript,
        pos: fs::metadata(&ask.transcript).map_or(0, |m| m.len()),
        part: Vec::new(),
    };
    if let Sent::No(why) = relay(&name) {
        return Err(not_sent(why));
    }
    let mut say = |line: &str| {
        // the watcher is gone: nothing reads the rest
        writeln!(out, "{line}")
            .and_then(|()| out.flush())
            .map_err(|e| (CUT, e.to_string()))
    };
    let mut f = Follow::new(body);
    let mut begun = false;
    let mut wrote = Instant::now();
    let mut idle_from: Option<Instant> = None;
    let mut looked: Option<Instant> = None;
    loop {
        // the process before its file: what it wrote last is then read
        let mut gone = false;
        if looked.is_none_or(|t| t.elapsed() >= pace.alive) {
            looked = Some(Instant::now());
            match chat(ask) {
                Chat::Gone => gone = true,
                Chat::Idle => idle_from = idle_from.or(looked),
                Chat::Busy => idle_from = None,
            }
        }
        for line in tail.lines() {
            wrote = Instant::now();
            let line = f.line(&line);
            if !begun && f.turn != Turn::Unread {
                begun = true;
                let init = json!({"type": "system", "subtype": "init", "session_id": ask.session});
                say(&init.to_string())?;
            }
            if let Some(line) = line {
                say(&line)?;
            }
        }
        let idle = idle_from.is_some_and(|t| t.elapsed() >= pace.idle);
        let over = match f.turn {
            Turn::Stopped => return Err((CUT, "stopped in the chat".into())),
            Turn::Ended | Turn::Broke => gone || wrote.elapsed() >= pace.settle,
            Turn::Unread if gone => {
                return Err(not_sent("the chat was closed before it read it".into()));
            }
            Turn::Unread if idle => {
                let why = "sent into the open chat, which has not read it - look there";
                return Err((UNSURE, why.into()));
            }
            Turn::Going if gone => {
                return Err((CUT, "the chat was closed before it answered".into()));
            }
            // a turn ended with no reply that says so
            Turn::Going => idle,
            Turn::Unread => false,
        };
        if over {
            return say(&f.result(&ask.session));
        }
        std::thread::sleep(pace.look);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;

    const FAST: Pace = Pace {
        look: Duration::from_millis(10),
        alive: Duration::ZERO,
        settle: Duration::from_millis(500),
        idle: Duration::from_millis(400),
    };

    /// A chat of this test's own process, open and `status`.
    fn open_chat(name: &str, status: &str) -> Ask {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/chatqd-live")
            .join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let ask = Ask {
            sessions: d.clone(),
            session: "S1".into(),
            pid: i32::try_from(std::process::id()).unwrap(),
            transcript: d.join("t.jsonl"),
            settings: String::new(),
            claude: String::new(),
        };
        fs::write(&ask.transcript, "{\"type\":\"user\"}\n").unwrap();
        set(&ask, "S1", status);
        ask
    }

    fn set(ask: &Ask, sid: &str, status: &str) {
        let e = json!({"pid": ask.pid, "sessionId": sid, "status": status, "name": "Fix it",
            "messagingSocketPath": "p"});
        let file = ask.sessions.join(format!("{}.json", ask.pid));
        fs::write(file, e.to_string()).unwrap();
    }

    fn add(path: &Path, text: &str) {
        let mut f = OpenOptions::new().append(true).open(path).unwrap();
        f.write_all(text.as_bytes()).unwrap();
    }

    fn landed(body: &str) -> String {
        let origin = json!({"kind": "peer", "body": body});
        let r = json!({"type": "attachment", "attachment": {"origin": origin}});
        format!("{r}\n")
    }

    fn reply(text: &str, stop: &str) -> String {
        let r = json!({"type": "assistant", "message": {"stop_reason": stop,
            "content": [{"type": "text", "text": text}]}});
        format!("{r}\n")
    }

    fn go(ask: &Ask, relay: &mut dyn FnMut(&str) -> Sent) -> (Result<(), (u8, String)>, String) {
        let mut out = Vec::new();
        let end = send(ask, "do it\n", relay, FAST, &mut out);
        (end, String::from_utf8(out).unwrap())
    }

    #[test]
    fn a_prompt_is_followed_to_the_end_of_its_turn() {
        let ask = open_chat("ok", "busy");
        let t = ask.transcript.clone();
        let mut writer = None;
        let (end, out) = go(&ask, &mut |name| {
            assert_eq!(name, "Fix it");
            let t = t.clone();
            writer = Some(std::thread::spawn(move || {
                add(&t, &reply("the turn before", "end_turn"));
                std::thread::sleep(Duration::from_millis(700));
                add(&t, &landed("do it"));
                // a line in two writes
                let r = reply("all done", "end_turn");
                add(&t, &r[..20]);
                std::thread::sleep(Duration::from_millis(60));
                add(&t, &r[20..]);
            }));
            Sent::Yes
        });
        writer.unwrap().join().unwrap();
        assert_eq!(end, Ok(()));
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 3, "{out}");
        assert!(lines[0].starts_with(r#"{"type":"system","subtype":"init""#));
        assert!(lines[1].starts_with(r#"{"type":"assistant","#) && lines[1].contains("all done"));
        assert!(lines[2].contains(r#""type":"result""#) && lines[2].contains("all done"));
    }

    #[test]
    fn what_was_not_sent_is_said_so() {
        let ask = open_chat("not-sent", "busy");
        let (end, out) = go(&ask, &mut |_| Sent::No("no agent".into()));
        assert_eq!((end, out.as_str()), (Err((80, "no agent".into())), ""));
        // the process has another chat: the relay is not even started
        set(&ask, "S2", "busy");
        let (end, _) = go(&ask, &mut |_| unreachable!());
        assert_eq!(end.unwrap_err().0, 80);
        // closed between the send and the read
        set(&ask, "S1", "busy");
        let (end, _) = go(&ask, &mut |_| {
            set(&ask, "S2", "busy");
            Sent::Yes
        });
        assert_eq!(end.unwrap_err().0, 80);
    }

    #[test]
    fn an_idle_chat_that_never_read_it_is_left_to_the_user() {
        let ask = open_chat("unsure", "idle");
        let (end, _) = go(&ask, &mut |_| Sent::Unknown);
        assert_eq!(end.unwrap_err().0, 81);
    }

    #[test]
    fn a_chat_closed_mid_turn_is_a_failure_and_no_resend() {
        let ask = open_chat("closed", "busy");
        let (end, _) = go(&ask, &mut |_| {
            add(&ask.transcript, &landed("do it"));
            add(&ask.transcript, &reply("on it", "tool_use"));
            set(&ask, "S2", "busy");
            Sent::Yes
        });
        assert_eq!(end.unwrap_err().0, 82);
    }

    #[test]
    fn the_arguments_come_back_as_given() {
        let a = args(
            Path::new("s d"),
            "S1",
            7,
            "t.jsonl",
            Path::new("set"),
            "c.exe",
        );
        let ask = Ask::parse(&a[1..]).unwrap();
        assert_eq!(ask.sessions, Path::new("s d"));
        assert_eq!((ask.session.as_str(), ask.pid), ("S1", 7));
        assert_eq!(ask.transcript, Path::new("t.jsonl"));
        assert_eq!(
            (ask.settings.as_str(), ask.claude.as_str()),
            ("set", "c.exe")
        );
        assert!(Ask::parse(&a[1..5]).is_none());
    }
}
