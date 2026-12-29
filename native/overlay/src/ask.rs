// A waiting chat's question in the hover card, and the answer picked there.
// Claude in VS Code: its ask hook (chatqd/src/hooks/ask.rs) holds
// the question and takes the same sealed `answer` the phone sends, so this PC
// seals one with the phone's key it holds and leaves it at
// data/ask/<rid>.ans.json. Everything else is shown only, with why.
//
// The answer is bound to what was shown: the request's id, its digest and the
// call's id, all looked for again before anything is written.
//
// Only the card's own real pointer and keyboard paths may reach [answer]: a
// file in data/ can drive the panel, and a run can write files.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chatq_core::askhook::answers::other_text;
use chatq_core::askhook::config::{ask_config, max_mode};
use chatq_core::askhook::digest;
use chatq_core::askhook::gates::alive_by_lock;
use chatq_core::askhook::leftovers::read_requests;
use chatq_core::askhook::questions::{self, Question};
use chatq_core::askpending;
use chatq_core::json::{get, ieq};
use chatq_core::live::index::read_tail;
use chatq_core::live::transcript::find_transcript_in;
use chatq_core::permitrun::link_channel;
use chatq_core::time::{Flavour, Instant, Zone, date_of};
use chatq_core::wire::b64url_encode;
use chatq_core::{config, fsx, replyacts, replyconfig};
use chatq_overlay_collect::paths::claude_home;
use serde_json::{Value, json};

use crate::device::cards::{age, field, young};
use crate::device::seal::nonce;
use crate::permit::seal_reply;

/// The hook may take 10 s to find its own call before it writes the request:
/// until then no reason is given.
const SETTLE_MS: i64 = 12_000;
/// The end of Copilot's events that is read.
const COPILOT_TAIL: u64 = 1 << 20;

// The phone's words (docs/reply.html whyText), but for where they name its
// screen.
const TERMINAL: &str = "Answer it in the terminal.";
const IN_CHAT: &str = "Answer it in the chat.";
const NO_HOOK: &str = "Answer it in the chat - no chatq hook holds this question (it was asked before the hook was loaded in that chat, or the hook did not start).";
const OFF: &str = "Answer it in the chat. To answer from here: chatnotify -Ask on.";
const UNPAIRED: &str = "Answer it in the chat - no phone is paired here.";
const BUSY: &str = "Answer it in the chat - too many questions wait right now.";
const ENDED: &str = "That chat has ended.";

/// The question a row waits on, as the card shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choice {
    /// the row's key
    pub key: String,
    pub session: String,
    /// "" = show only
    pub rid: String,
    pub qh: String,
    /// Unix milliseconds, 0 when show only
    pub until: i64,
    pub tool_use_id: String,
    pub questions: Vec<Question>,
    /// show-only words, "" when answerable or still unknown
    pub why: String,
    /// `badAnswer` of the open request, "" for none
    pub bad: String,
    /// when it was asked, Unix milliseconds
    pub at: Option<i64>,
}

/// What a held pick came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Sent,
    /// no longer waiting, or not the question that was shown
    Gone,
    /// an answer was left a moment ago
    Answered,
    /// no phone's key opens here
    NoKey,
    Unwritten,
}

/// Copilot's events at one length and write time, and the call open in them.
type Copilot = (PathBuf, u64, Option<SystemTime>, Option<Asked>);

/// Copilot's open call: its id, its question and when it was made.
type Asked = (String, Question, Option<i64>);

/// The files already read: a look at an unchanged one parses nothing.
#[derive(Default)]
pub struct Cache {
    claude: askpending::Cache,
    copilot: Option<Copilot>,
}

/// The question `row` waits on, or None.
pub fn look(
    data: &Path,
    config: &Path,
    row: &Value,
    cache: &mut Cache,
    fl: Flavour,
    now: Instant,
) -> Option<Choice> {
    look_in(&claude_home(), data, config, row, cache, fl, now)
}

/// [look] with Claude's home given.
pub(crate) fn look_in(
    home: &Path,
    data: &Path,
    config: &Path,
    row: &Value,
    cache: &mut Cache,
    fl: Flavour,
    now: Instant,
) -> Option<Choice> {
    if field(row, "status") != "waiting" && field(row, "chat") != "waiting" {
        return None;
    }
    match field(row, "provider").as_str() {
        "claude" => claude(home, data, config, row, cache, fl, now),
        "copilotcli" => copilot(row, cache, fl),
        _ => None,
    }
}

fn claude(
    home: &Path,
    data: &Path,
    config: &Path,
    row: &Value,
    cache: &mut Cache,
    fl: Flavour,
    now: Instant,
) -> Option<Choice> {
    let sid = field(row, "sessionId");
    if sid.is_empty() {
        return None;
    }
    // a Claude row names no transcript: it is found from the chat's id
    let path = match field(row, "path") {
        p if !p.is_empty() => PathBuf::from(p),
        _ => find_transcript_in(home, &field(row, "cwd"), &sid, fl)?,
    };
    let p = cache.claude.get(&path, fl, Zone::Local)?;
    if p.questions.is_empty() {
        return None;
    }
    let mut c = Choice {
        key: field(row, "key"),
        session: sid,
        tool_use_id: p.tool_use_id.clone(),
        questions: p.questions.clone(),
        at: p.at.map(|a| a.timestamp_millis()),
        ..Choice::default()
    };
    let ask_dir = data.join("ask");
    let cfg = config::read_config(config, fl);
    let phone = replyconfig::read_in(&cfg, now, fl, Zone::Local);
    let paired = phone.paired && phone.master.is_some();
    let on = ask_config(&cfg, fl).on;
    let Some(req) = matching(&ask_dir, &c.session, &p, fl) else {
        if p.at
            .is_some_and(|at| (now - at).num_milliseconds() < SETTLE_MS)
        {
            return Some(c);
        }
        c.why = if field(row, "where") == "terminal" {
            TERMINAL
        } else if !paired {
            UNPAIRED
        } else if !on || !phone.links || !link_channel(&cfg) {
            OFF
        } else {
            NO_HOOK
        }
        .into();
        return Some(c);
    };
    let until = date_of(get(Some(&req), "until"), fl);
    c.why = match field(&req, "state").as_str() {
        "declined" => declined(&req, &cfg),
        "open" if !paired => UNPAIRED.into(),
        "open" if !on => OFF.into(),
        "open" => {
            let rid = field(&req, "rid");
            let qh = digest(&rid, &field(&req, "session"), &field(&req, "questionsRaw"));
            match until {
                Some(u) if u > now && alive_by_lock(&req, &ask_dir) == Some(true) => {
                    if field(&req, "qh") == qh {
                        c.until = u.timestamp_millis();
                        c.bad = field(&req, "badAnswer");
                        c.rid = rid;
                        c.qh = qh;
                        String::new()
                    } else {
                        IN_CHAT.into()
                    }
                }
                // the time is not up, the hook is: no hour to name
                Some(u) if u > now => IN_CHAT.into(),
                _ => late(until),
            }
        }
        // taken: the chat goes on, and the question with it
        "answered" | "pc" => String::new(),
        "gone" => ENDED.into(),
        "off" => OFF.into(),
        _ => late(until),
    };
    Some(c)
}

/// The newest request of this chat whose
/// questions are the call's, with its id, or else made at or after it.
fn matching(ask_dir: &Path, session: &str, p: &askpending::Pending, fl: Flavour) -> Option<Value> {
    let mut best: Option<(Option<Instant>, Value)> = None;
    for (path, req) in read_requests(ask_dir, fl) {
        let rid = field(&req, "rid");
        // the file's name is where the answer goes: the id must be its own
        if !replyacts::ask_rid_ok(&rid)
            || path != ask_dir.join(format!("{rid}.req.json"))
            || !ieq(&field(&req, "session"), session)
        {
            continue;
        }
        let at = date_of(get(Some(&req), "at"), fl);
        let id = field(&req, "toolUseId");
        if !id.is_empty() {
            if !ieq(&id, &p.tool_use_id) {
                continue;
            }
        } else if let (Some(at), Some(called)) = (at, p.at)
            && (called - at).num_milliseconds() > 5000
        {
            continue;
        }
        let asked = questions::of_raw(&field(&req, "questionsRaw"));
        if !questions::same(&asked, &p.questions) {
            continue;
        }
        if best.as_ref().is_none_or(|b| at > b.0) {
            best = Some((at, req));
        }
    }
    best.map(|b| b.1)
}

/// Why the hook declined it.
fn declined(req: &Value, cfg: &Value) -> String {
    match field(req, "why").as_str() {
        "term" => TERMINAL.into(),
        "busy" => BUSY.into(),
        "off" => OFF.into(),
        "cli" => {
            let v = field(req, "cli");
            let v = if v.is_empty() { v } else { format!("{v} ") };
            format!("Answer it in the chat - Claude Code {v}is too old for answers from here.")
        }
        "mode" => {
            let m = match field(req, "mode") {
                m if m.is_empty() => "a mode".into(),
                m => m,
            };
            format!(
                "Answer it in the chat - that chat runs in {m}, above the phone's limit ({}).",
                max_mode(cfg)
            )
        }
        _ => IN_CHAT.into(),
    }
}

fn late(until: Option<Instant>) -> String {
    match until {
        Some(u) => format!(
            "Answer it in the chat - it could be answered from here until {}.",
            Zone::Local.wall(u).format("%H:%M")
        ),
        None => IN_CHAT.into(),
    }
}

/// Copilot CLI's `ask_user`: shown only, nothing holds it.
fn copilot(row: &Value, cache: &mut Cache, fl: Flavour) -> Option<Choice> {
    let path = PathBuf::from(field(row, "path"));
    let md = std::fs::metadata(&path).ok().filter(|m| m.is_file())?;
    let (len, mtime) = (md.len(), md.modified().ok());
    let seen = cache
        .copilot
        .as_ref()
        .filter(|c| c.0 == path && c.1 == len && c.2 == mtime);
    let open = match seen {
        Some(c) => c.3.clone(),
        None => {
            let open = copilot_open(&read_tail(&path, COPILOT_TAIL, fl)?);
            cache.copilot = Some((path, len, mtime, open.clone()));
            open
        }
    };
    let (tool_use_id, question, at) = open?;
    Some(Choice {
        key: field(row, "key"),
        session: field(row, "sessionId"),
        tool_use_id,
        questions: vec![question],
        why: TERMINAL.into(),
        at,
        ..Choice::default()
    })
}

/// The last `ask_user` call in `events` still unfinished, cleared by what ends
/// a turn's calls in the collector (collect/src/copilot_cli.rs). `choices` is
/// seen in Copilot's UI code, not in a real log here: a missing or odd value
/// is none.
fn copilot_open(events: &str) -> Option<Asked> {
    let mut open: Vec<Asked> = Vec::new();
    for e in events
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        let data = &e["data"];
        // a subagent's event says nothing of the chat's own turn
        let scoped = [&e["agentId"], &data["agentId"]]
            .iter()
            .any(|a| a.as_str().is_some_and(|a| !a.is_empty()));
        let id = data["toolCallId"].as_str().unwrap_or_default();
        match e["type"].as_str().unwrap_or_default() {
            "tool.execution_start" if data["toolName"] == "ask_user" => {
                let args = &data["arguments"];
                let Some(t) = args["question"].as_str().filter(|t| !t.is_empty()) else {
                    continue;
                };
                let choices: Option<Vec<(String, String)>> =
                    args["choices"].as_array().and_then(|a| {
                        a.iter()
                            .map(|c| c.as_str().map(|s| (s.to_string(), String::new())))
                            .collect()
                    });
                let q = Question {
                    t: t.into(),
                    h: String::new(),
                    m: false,
                    o: choices.unwrap_or_default(),
                };
                let at = e["timestamp"]
                    .as_str()
                    .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
                    .map(|t| t.timestamp_millis());
                open.push((id.into(), q, at));
            }
            "tool.execution_complete" => open.retain(|o| o.0 != id),
            "session.start" | "session.resume" | "session.error" | "session.shutdown" => {
                open.clear()
            }
            "user.message" | "abort" | "assistant.idle" | "session.idle" if !scoped => open.clear(),
            _ => {}
        }
    }
    open.pop()
}

/// The picks of each question, and the typed text where there is one, sent as
/// the phone would send them.
pub fn answer(
    data: &Path,
    config: &Path,
    choice: &Choice,
    picks: &[Vec<usize>],
    other: &[String],
    fl: Flavour,
    now: Instant,
) -> End {
    answer_in(&claude_home(), data, config, choice, picks, other, fl, now)
}

/// [answer] with Claude's home given.
#[allow(clippy::too_many_arguments)]
fn answer_in(
    home: &Path,
    data: &Path,
    config: &Path,
    choice: &Choice,
    picks: &[Vec<usize>],
    other: &[String],
    fl: Flavour,
    now: Instant,
) -> End {
    let cfg = config::read_config(config, fl);
    let phone = replyconfig::read_in(&cfg, now, fl, Zone::Local);
    let Some(master) = phone.master.filter(|_| phone.paired) else {
        return End::NoKey;
    };
    if !replyacts::ask_rid_ok(&choice.rid) {
        return End::Gone;
    }
    let dir = data.join("ask");
    let Some(req) = fsx::read_json(&dir.join(format!("{}.req.json", choice.rid)), fl) else {
        return End::Gone;
    };
    // it may have been answered, or asked anew, since it was drawn
    let row = json!({
        "key": choice.key, "provider": "claude", "status": "waiting",
        "sessionId": choice.session, "cwd": field(&req, "cwd"),
    });
    let still =
        look_in(home, data, config, &row, &mut Cache::default(), fl, now).is_some_and(|c| {
            c.rid == choice.rid
                && c.qh == choice.qh
                && c.tool_use_id == choice.tool_use_id
                && c.questions == choice.questions
        });
    if !still {
        return End::Gone;
    }
    let path = dir.join(format!("{}.ans.json", choice.rid));
    if young(age(&path)) {
        return End::Answered;
    }
    let n = choice.questions.len();
    let a: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            let mut v = picks.get(i).cloned().unwrap_or_default();
            v.sort_unstable();
            v.dedup();
            v
        })
        .collect();
    let o: Vec<String> = (0..n)
        .map(|i| other_text(other.get(i).map(|t| Value::from(t.as_str())).as_ref()))
        .collect();
    let payload = json!({
        "v": 1, "act": "answer", "rid": choice.rid, "qh": choice.qh, "a": a, "o": o,
        "nonce": b64url_encode(&nonce()), "ts": now.timestamp_millis(),
    });
    // no alert carried it: the request's own id stands where an alert's would
    let raw = seal_reply(&payload, &choice.rid, &master);
    let file = replyacts::ask_answer_file(&choice.rid, "overlay", &raw, now);
    match fsx::save_text(&path, &file.to_string()) {
        Ok(()) => {
            crate::selflog::line(&format!("ask: answer for {} written", choice.rid));
            End::Sent
        }
        Err(e) => {
            crate::selflog::line(&format!("ask: answer for {} not written: {e}", choice.rid));
            End::Unwritten
        }
    }
}

// the key is sealed by DPAPI and the hook's lock is a Windows share mode
#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::device::testkit;
    use chatq_core::live::transcript::slug_in;
    use chatq_core::time::stamp_utc;
    use chatq_send::answer::{AskReq, Used, ask};
    use chrono::{Duration, Utc};

    const FL: Flavour = Flavour::Desktop;
    const KEY: [u8; 32] = [5; 32];
    const RID: &str = "uvwxyz2345";
    const SID: &str = "sessionaaaa";
    const CWD: &str = "C:\\work\\api";
    const RAW: &str = r#"[{"question":"Which?","header":"H","options":[{"label":"a"},{"label":"b"}]},{"question":"And?","multiSelect":true,"options":[{"label":"x"},{"label":"y"}]}]"#;

    /// A chat that asks, with its transcript, its request held by a hook's
    /// lock, and a paired config.
    struct World {
        data: PathBuf,
        home: PathBuf,
        config: PathBuf,
        row: Value,
        lock: Option<std::fs::File>,
    }

    fn transcript(w: &World, raw: &str, id: &str, at: Instant) {
        let call = format!(
            r#"{{"type":"assistant","timestamp":"{}","message":{{"content":[{{"type":"tool_use","id":"{id}","name":"AskUserQuestion","input":{{"questions":{raw}}}}}]}}}}"#,
            stamp_utc(at)
        );
        let path = w
            .home
            .join("projects")
            .join(slug_in(CWD, FL))
            .join(format!("{SID}.jsonl"));
        fsx::save_text(&path, &(call + "\n")).unwrap();
    }

    fn paired(w: &World, ask_on: bool) {
        let key = json!({"value": testkit::protect(&b64url_encode(&KEY)), "protected": true});
        let cfg = json!({
            "reply": {"on": true, "topic": {"value": "tt"}, "key": key},
            "ntfy": {"topic": "x"}, "ask": {"on": ask_on},
        });
        fsx::save_text(&w.config, &cfg.to_string()).unwrap();
    }

    fn req_path(w: &World) -> PathBuf {
        w.data.join("ask").join(format!("{RID}.req.json"))
    }

    fn ans_path(w: &World) -> PathBuf {
        w.data.join("ask").join(format!("{RID}.ans.json"))
    }

    fn edit(w: &World, key: &str, value: Value) {
        let mut req = fsx::read_json(&req_path(w), FL).unwrap();
        req[key] = value;
        fsx::save_text(&req_path(w), &req.to_string()).unwrap();
    }

    fn world(test: &str) -> World {
        let data = testkit::data_dir(test);
        let home = data.parent().unwrap().join("claude");
        let config = data.join("config.json");
        let row = json!({
            "key": format!("s:{SID}"), "provider": "claude", "status": "waiting",
            "sessionId": SID, "cwd": CWD, "where": "vscode",
        });
        let mut w = World {
            data,
            home,
            config,
            row,
            lock: None,
        };
        let asked = Utc::now() - Duration::minutes(1);
        paired(&w, true);
        transcript(&w, RAW, "toolu_1", asked);
        let req = json!({
            "v": 1, "rid": RID, "state": "open", "session": SID, "cwd": CWD,
            "questionsRaw": RAW, "toolUseId": "toolu_1", "qh": digest(RID, SID, RAW),
            "at": stamp_utc(asked), "until": stamp_utc(asked + Duration::hours(1)),
            "lock": true,
        });
        fsx::save_text(&req_path(&w), &req.to_string()).unwrap();
        w.lock = Some(fsx::try_lock(&w.data.join("ask").join(format!("{RID}.lock"))).unwrap());
        w
    }

    fn seen(w: &World, now: Instant) -> Choice {
        let mut cache = Cache::default();
        look_in(&w.home, &w.data, &w.config, &w.row, &mut cache, FL, now).expect("a question")
    }

    fn send(w: &World, c: &Choice, now: Instant) -> End {
        let picks = [vec![1], vec![1, 0]];
        let other = [String::new(), "and z".to_string()];
        answer_in(&w.home, &w.data, &w.config, c, &picks, &other, FL, now)
    }

    #[test]
    fn the_hook_takes_the_answer_picked_here() {
        let w = world("ask-round");
        let now = Utc::now();
        let c = seen(&w, now);
        assert_eq!((c.rid.as_str(), c.why.as_str()), (RID, ""));
        assert_eq!(c.qh, digest(RID, SID, RAW));
        assert_eq!(c.tool_use_id, "toolu_1");
        assert!(c.at.is_some_and(|at| at < now.timestamp_millis()));
        assert!(c.until > now.timestamp_millis());
        assert_eq!(send(&w, &c, now), End::Sent);
        let file = fsx::read_json(&ans_path(&w), FL).expect("an answer file");
        assert_eq!(field(&file, "via"), "overlay");
        let qs = questions::of_raw(RAW);
        let ms = now.timestamp_millis();
        let req = AskReq {
            rid: RID,
            digest: &c.qh,
            at_ms: ms - 60_000,
            until_ms: c.until,
            questions: &qs,
        };
        let got = ask(&req, &file, Some(&KEY), &mut Used::default(), FL);
        assert!(got.ok, "{:?}", got.why);
        assert_eq!(
            got.answers,
            [
                ("Which?".to_string(), "b".to_string()),
                ("And?".to_string(), "x, y, and z".to_string())
            ]
        );
        // held twice
        assert_eq!(send(&w, &c, now), End::Answered);
    }

    #[test]
    fn a_bad_answer_is_passed_on() {
        let w = world("ask-bad");
        edit(&w, "badAnswer", json!("question 1 takes one answer"));
        assert_eq!(seen(&w, Utc::now()).bad, "question 1 takes one answer");
    }

    #[test]
    fn nothing_is_written_when_late_unpaired_or_off() {
        let w = world("ask-refused");
        let c = seen(&w, Utc::now());
        let later = Utc::now() + Duration::hours(2);
        let late = seen(&w, later);
        assert!(
            late.rid.is_empty() && late.why.contains("until "),
            "{}",
            late.why
        );
        assert_eq!(send(&w, &c, later), End::Gone);
        paired(&w, false);
        assert_eq!(seen(&w, Utc::now()).why, OFF);
        assert_eq!(send(&w, &c, Utc::now()), End::Gone);
        fsx::save_text(&w.config, "{}").unwrap();
        assert_eq!(seen(&w, Utc::now()).why, UNPAIRED);
        assert_eq!(send(&w, &c, Utc::now()), End::NoKey);
        assert!(!ans_path(&w).exists());
    }

    #[test]
    fn a_swapped_question_is_not_answered() {
        let w = world("ask-swapped");
        let c = seen(&w, Utc::now());
        // the request alone changed: it is not the call's
        let other = RAW.replace("Which?", "Delete?");
        edit(&w, "questionsRaw", json!(other));
        assert_eq!(seen(&w, Utc::now()).why, NO_HOOK);
        assert_eq!(send(&w, &c, Utc::now()), End::Gone);
        // the chat asks something else now
        edit(&w, "questionsRaw", json!(RAW));
        transcript(&w, &other, "toolu_22", Utc::now() - Duration::minutes(1));
        assert_eq!(send(&w, &c, Utc::now()), End::Gone);
        assert!(!ans_path(&w).exists());
    }

    #[test]
    fn a_hook_that_ended_holds_nothing() {
        let mut w = world("ask-ended");
        let c = seen(&w, Utc::now());
        w.lock = None;
        let ended = seen(&w, Utc::now());
        // its time is not up: no hour it "could be answered until"
        assert_eq!((ended.rid.as_str(), ended.why.as_str()), ("", IN_CHAT));
        assert_eq!(send(&w, &c, Utc::now()), End::Gone);
    }

    #[test]
    fn a_declined_one_and_a_terminals_say_why() {
        let mut w = world("ask-term");
        edit(&w, "state", json!("declined"));
        edit(&w, "why", json!("term"));
        assert_eq!(seen(&w, Utc::now()).why, TERMINAL);
        std::fs::remove_file(req_path(&w)).unwrap();
        assert_eq!(seen(&w, Utc::now()).why, NO_HOOK);
        w.row["where"] = json!("terminal");
        let c = seen(&w, Utc::now());
        assert_eq!((c.rid.as_str(), c.until, c.why.as_str()), ("", 0, TERMINAL));
    }

    #[test]
    fn nothing_is_said_of_a_call_just_made() {
        let w = world("ask-new");
        std::fs::remove_file(req_path(&w)).unwrap();
        transcript(&w, RAW, "toolu_new", Utc::now());
        let c = seen(&w, Utc::now());
        assert_eq!((c.rid.as_str(), c.why.as_str()), ("", ""));
        assert_eq!(seen(&w, Utc::now() + Duration::seconds(13)).why, NO_HOOK);
    }

    #[test]
    fn copilots_question_is_shown_only() {
        let w = world("ask-copilot");
        let path = w.data.join("events.jsonl");
        let row = json!({
            "key": "s:c1", "provider": "copilotcli", "status": "waiting",
            "sessionId": "c1", "path": path.to_string_lossy(),
        });
        let mut cache = Cache::default();
        let mut of = |lines: &[Value]| {
            let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
            fsx::save_text(&path, &text).unwrap();
            look_in(
                &w.home,
                &w.data,
                &w.config,
                &row,
                &mut cache,
                FL,
                Utc::now(),
            )
        };
        let start = |id: &str, args: Value| {
            json!({"type": "tool.execution_start", "timestamp": "2026-10-20T09:00:00.000Z",
                "data": {"toolCallId": id, "toolName": "ask_user", "arguments": args}})
        };
        let done = json!({"type": "tool.execution_complete", "data": {"toolCallId": "t1"}});
        let first = start(
            "t1",
            json!({"question": "Go on?", "choices": ["Yes", "No"]}),
        );
        let c = of(std::slice::from_ref(&first)).expect("asked");
        assert_eq!((c.rid.as_str(), c.why.as_str()), ("", TERMINAL));
        assert_eq!(c.questions[0].t, "Go on?");
        assert_eq!(c.questions[0].o.len(), 2);
        assert!(c.at.is_some());
        assert!(of(&[first.clone(), done.clone()]).is_none());
        // no choices, or odd ones: the question alone
        let odd = start("t2", json!({"question": "Name?", "choices": [1]}));
        let c = of(&[first, done, odd]).expect("asked");
        assert_eq!(c.tool_use_id, "t2");
        assert!(c.questions[0].o.is_empty());
    }
}
