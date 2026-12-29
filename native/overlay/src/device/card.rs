// One chat's card for the device (docs/desk-device-spec.md 6.4, `card`): the
// panel's hover card (collect's card::answer_cached) made short, with secrets
// hidden in the talk too, which the panel shows as it is. The host answers one card at a time, the panel's, so the link reads
// the transcript itself, on the card worker's thread, while the device has a
// card open: at once, and every RE_ASK after. It goes out only when it changed.
// A question the chat waits on that only the PC can answer goes with it
// (ask.rs), looked for on the same thread at the same times.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use chatq_core::time::{Flavour, Zone};
use chatq_overlay_collect::card::secrets::hide_secrets_in_talk;
use chatq_overlay_collect::card::source::SourceIn;
use chatq_overlay_collect::card::tail::TailCache;
use chatq_overlay_collect::card::{Ask, CardEnv, Worker, answer_cached};
use chatq_overlay_collect::text::find_transcript_in;
use chrono::Utc;
use serde_json::{Value, json};

use super::act::Offer;
use super::cards::questions_json;
use super::link::Opts;
use super::snap::{self, cut, cut_but};
use crate::{ask, model};

const RE_ASK: Duration = Duration::from_secs(2);

const TODOS: usize = 12;
const TODO: usize = 60;
/// Turns of the first card, and as many more for each page of earlier talk.
const TURNS: usize = 10;
/// Pages of earlier talk at most: the device holds TURNS * (1 + PAGES) turns.
pub const PAGES: usize = 5;
/// All turns' JSON at most, so a card fits a frame.
const TALK_MAX: usize = 56_000;
const TURN: usize = 400;
const LABEL: usize = 12;
const TOOL: usize = 16;
const WHAT: usize = 40;
/// Why a question is shown only: the device holds 200, and the longest of
/// ask.rs's words goes whole.
const WHY: usize = 200;
/// A turn's time as the panel words it: the spec gives it no cap.
const AT: usize = 16;

/// The Claude folder the host says it reads, `""` where the file has none.
pub fn claude_home(file: &Value) -> String {
    model::get(file, "ui").map_or(String::new(), |ui| model::s(ui, "claudeHome"))
}

/// A card open on the device.
struct Open {
    key: String,
    /// pages of earlier talk asked for
    more: usize,
    asked: Option<Instant>,
    sent: String,
}

struct Reader {
    home: String,
    worker: Worker,
    /// what a card read came to
    read: Receiver<Read>,
}

/// A card read: its key, the model (null for a row that is gone) and the
/// question shown only.
type Read = (String, Value, Option<Value>);

/// Where a question and what holds it are read.
struct AskAt {
    data: PathBuf,
    config: PathBuf,
}

/// A session's: the card worker's thread starts with the first card and goes
/// with the session.
#[derive(Default)]
pub struct Cards {
    open: Option<Open>,
    reader: Option<Reader>,
    /// the last trouble logged, so one that stays is one line
    said: String,
}

impl Cards {
    pub fn open(&mut self, key: String, more: usize) {
        self.open = Some(Open {
            key,
            more,
            asked: None,
            sent: String::new(),
        });
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    /// Asks for the open card when that is due, and gives the body to send
    /// when one came that is not what was sent last. A chat the last `snap`
    /// does not list has no card on the device any more. `answered` says
    /// whether `cards` holds that chat's question: it is then not sent here.
    pub fn step(
        &mut self,
        opts: &Opts,
        file: &Value,
        offer: &Offer,
        answered: impl Fn(&str) -> bool,
        now: Instant,
    ) -> Option<String> {
        let open = self.open.as_mut()?;
        if !offer.lists(&open.key) {
            self.open = None;
            return None;
        }
        let home = claude_home(file);
        let reader = match &mut self.reader {
            Some(r) if r.home == home => r,
            slot => slot.insert(Reader::new(opts, home)),
        };
        for line in reader.worker.logs() {
            if line != self.said {
                crate::selflog::line(&format!("device: {line}"));
                self.said = line;
            }
        }
        if open.asked.is_none_or(|t| now.duration_since(t) >= RE_ASK) {
            open.asked = Some(now);
            let mut rows = model::list(file, "rows").into_iter();
            reader.worker.ask(Ask {
                row: rows.find(|r| model::s(r, "key") == open.key).cloned(),
                key: open.key.clone(),
                more: open.more,
                ..Ask::default()
            });
        }
        // the newest: an older one is of no use by now
        let (_, model, ask) = reader
            .read
            .try_iter()
            .filter(|(key, model, _)| *key == open.key && !model.is_null())
            .last()?;
        // as the panel does: a page not read is not asked for every RE_ASK
        if older(&model).is_some_and(|(_, _, failed)| failed) {
            open.more = 0;
        }
        let ask = ask.filter(|_| !answered(&open.key));
        // gone quiet is the row's to say, at the file's own time
        let quiet = model::list(file, "rows")
            .into_iter()
            .find(|r| model::s(r, "key") == open.key)
            .and_then(model::quiet)
            .map(|q| (model::quiet_words(&q, model::n(file, "at")), q.call));
        let body = body(&open.key, &model, ask, opts.fl, quiet);
        if body == open.sent {
            return None;
        }
        open.sent.clone_from(&body);
        Some(body)
    }
}

impl Reader {
    fn new(opts: &Opts, home: String) -> Reader {
        let (tx, read) = channel();
        let env = CardEnv {
            fl: opts.fl,
            zone: Zone::Local,
            claude_home: PathBuf::from(&home),
            queue_dir: opts.paths.core.queue_dir(),
        };
        let tails = TailCache::default();
        let at = AskAt {
            data: opts.paths.data(),
            config: opts.paths.core.config(),
        };
        let seen = Mutex::new(ask::Cache::default());
        let worker = Worker::with(move |a| {
            // a read that panicked left no half-made cache worth keeping out
            let mut seen = seen.lock().unwrap_or_else(|p| p.into_inner());
            read_card(a, &env, &tails, &at, &mut seen, &tx)
        });
        Reader { home, worker, read }
    }
}

/// On the worker's thread: what the host holds for a row (its transcript, its
/// job) is looked for here, and then the panel's card is made of it.
fn read_card(
    ask: &Ask,
    env: &CardEnv,
    tails: &TailCache,
    at: &AskAt,
    seen: &mut ask::Cache,
    tx: &Sender<Read>,
) -> Result<(), String> {
    let mut ask = ask.clone();
    if let Some(row) = &ask.row {
        ask.inp = source(row, env);
    }
    let model = answer_cached(&ask, env, tails)?;
    let shown = ask.row.as_ref().and_then(|row| shown(row, env, at, seen));
    let _ = tx.send((ask.key, model, shown));
    Ok(())
}

/// The `ask` of a chat that waits on a question the PC shows only: one with a
/// request to answer goes in `cards`, and one with no reason yet (the hook may
/// still be writing, or it was just answered) is not said.
fn shown(row: &Value, env: &CardEnv, at: &AskAt, seen: &mut ask::Cache) -> Option<Value> {
    let (data, config) = (&at.data, &at.config);
    let now = Utc::now();
    let c = ask::look_in(&env.claude_home, data, config, row, seen, env.fl, now)?;
    (c.rid.is_empty() && !c.why.is_empty()).then(|| {
        let mut ask = json!({ "why": cut(&c.why, WHY), "q": questions_json(&c.questions) });
        if let Some(at) = c.at {
            ask["at"] = json!(at);
        }
        ask
    })
}

fn source(row: &Value, env: &CardEnv) -> SourceIn {
    let kind = model::s(row, "kind");
    let mut inp = SourceIn::default();
    if model::eq(&kind, "session") {
        let (cwd, sid) = (model::s(row, "cwd"), model::s(row, "sessionId"));
        // with no Claude folder known there is nowhere to look
        if !sid.is_empty() && env.claude_home != Path::new("") {
            let path = find_transcript_in(&env.claude_home, &cwd, &sid, env.fl);
            inp.text = Some((path, None, None));
        }
    } else if model::eq(&kind, "job") {
        let key = model::s(row, "key");
        inp.job = chatq_core::jobs::get_jobs(&env.queue_dir, env.fl, env.zone)
            .into_iter()
            .find(|j| model::eq(&format!("j:{}", model::s(j, "id")), &key));
    }
    inp
}

/// What the model says of its earlier talk: the pages it has, whether they
/// reach the chat's start, and whether they could not be read. None for a chat
/// with no transcript.
fn older(m: &Value) -> Option<(usize, bool, bool)> {
    let o = m.get("Older").filter(|o| o.is_object())?;
    let asked = o["Asked"].as_u64().unwrap_or(0) as usize;
    Some((asked, o["Start"] == true, o["Failed"] == true))
}

/// The `card` body of a card's model. `quiet`: for a chat at work gone
/// quiet, the panel's words, in the label's place with no clock under way,
/// and the call the row's quiet block names ("" for none), as `tool what`.
fn body(
    key: &str,
    m: &Value,
    ask: Option<Value>,
    fl: Flavour,
    quiet: Option<(String, String)>,
) -> String {
    let word = |v: &Value, k: &str, max: usize| cut(&model::s(v, k), max);
    let mut todos = model::list(m, "Todos");
    // of a list too long, what is done and first says least
    while todos.len() > TODOS && model::eq(&model::s(todos[0], "State"), "done") {
        todos.remove(0);
    }
    todos.truncate(TODOS);
    let todos: Vec<Value> = todos
        .into_iter()
        .map(|t| {
            let state = model::s(t, "State").to_ascii_lowercase();
            let s = match state.as_str() {
                "done" | "doing" => state.as_str(),
                _ => "todo",
            };
            json!({ "s": s, "t": word(t, "Text", TODO) })
        })
        .collect();
    let turns: Vec<Value> = runs(&model::list(m, "Turns"))
        .into_iter()
        .filter_map(|run| {
            let t = run[0];
            let (w, said) = match model::s(t, "Who").as_str() {
                "YOU" => ("me", model::s(t, "Text")),
                "CLAUDE" => ("ai", model::s(t, "Text")),
                "CALL" => ("tool", calls(run)),
                _ => ("note", model::s(t, "Text")),
            };
            // before the cut: half a secret may look like none
            let said = cut_but(&hide_secrets_in_talk(&said, fl), TURN, "\n");
            (!said.trim().is_empty()).then(|| json!({ "w": w, "at": word(t, "At", AT), "t": said }))
        })
        .collect();
    let older = older(m);
    let pages = older.map_or(0, |(asked, _, _)| asked.min(PAGES));
    let mut from = turns.len().saturating_sub(TURNS * (1 + pages));
    // the question takes its room from the talk, so the card still fits
    let asked = ask.as_ref().map_or(0, |a| a.to_string().len());
    let mut room = TALK_MAX.saturating_sub(asked);
    let mut full = pages == PAGES;
    for (i, t) in turns.iter().enumerate().skip(from).rev() {
        let size = t.to_string().len() + 1;
        if size > room {
            from = i + 1;
            full = true;
            break;
        }
        room -= size;
    }
    let old = older.map(|(_, start, failed)| {
        let s = match () {
            () if failed => "failed",
            () if start && from == 0 => "start",
            () if full => "full",
            () => "more",
        };
        json!({ "n": pages, "s": s })
    });
    let turns = &turns[from..];
    let mut what = word(m, "What", WHAT);
    if what.is_empty() {
        what = word(m, "At", WHAT);
    }
    let tone = match model::s(m, "Tone").to_ascii_lowercase().as_str() {
        "busy" | "running" => "busy",
        "waiting" | "needs-input" => "wait",
        "cutoff" => "cut",
        "queued" => "queued",
        _ => "idle",
    };
    let mut card = json!({
        "t": "card",
        "k": key,
        "todos": todos,
        "turns": turns,
        "now": {
            "label": word(m, "Label", LABEL),
            "tone": tone,
            "tool": word(m, "Tool", TOOL),
            "what": what,
            "from": snap::ms(m, "From"),
        },
    });
    if let Some((words, call)) = quiet.filter(|_| tone == "busy") {
        card["now"]["label"] = json!(cut(&words, LABEL));
        card["now"]["tone"] = json!("wait");
        // not the model's: between calls it says "working"
        let (tool, what) = call.split_once(' ').unwrap_or((&call, ""));
        card["now"]["tool"] = json!(cut(tool, TOOL));
        card["now"]["what"] = json!(cut(what, WHAT));
        card["now"]["from"] = Value::Null;
    }
    if let Some(old) = old {
        card["old"] = old;
    }
    if let Some(ask) = ask {
        card["ask"] = ask;
    }
    card.to_string()
}

/// The turns, calls in a row together: the panel folds such a run too.
fn runs<'a, 'v>(turns: &'a [&'v Value]) -> Vec<&'a [&'v Value]> {
    let is_call = |t: &Value| model::s(t, "Who") == "CALL";
    turns.chunk_by(|a, b| is_call(a) && is_call(b)).collect()
}

/// A run of calls as the panel's folded chip words it ("5 calls \u{B7} Read
/// \u{B7} Edit \u{D7}3"); one alone is said in full.
fn calls(run: &[&Value]) -> String {
    if let [one] = run {
        return call(one);
    }
    let mut tools: Vec<(String, usize)> = Vec::new();
    for t in run {
        let tool = model::s(t, "Tool");
        match tools.iter_mut().find(|x| x.0 == tool) {
            Some(x) => x.1 += 1,
            None => tools.push((tool, 1)),
        }
    }
    let mut said = format!("{} calls", run.len());
    for (tool, n) in tools {
        said += &format!(" \u{B7} {tool}");
        if n > 1 {
            said += &format!(" \u{D7}{n}");
        }
    }
    said
}

/// A call as the panel's stream says it: the tool, and its label or argument.
fn call(t: &Value) -> String {
    let label = model::s(t, "Label");
    let what = if label.is_empty() {
        model::s(t, "What")
    } else {
        label
    };
    format!("{} {what}", model::s(t, "Tool")).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::testkit;
    use chatq_core::askhook::questions::Question;
    use chatq_core::fsx;

    fn made(m: Value) -> Value {
        serde_json::from_str(&body("s:1", &m, None, Flavour::Desktop, None)).unwrap()
    }

    #[test]
    fn a_model_is_made_short() {
        let got = made(json!({
            "Label": "NOW", "Tone": "running", "Tool": "Bash", "What": "w".repeat(60), "From": 5,
            "At": "",
            "Todos": [{"Text": "a", "State": "done"}, {"Text": "b", "State": "doing"},
                      {"Text": "c", "State": "todo"}],
            "Turns": [
                {"Who": "YOU", "At": "10:41", "Text": "one\r\ntwo\u{7}"},
                {"Who": "CALL", "At": "10:42", "Tool": "Edit", "What": "x", "Label": "login.ts"},
                {"Who": "CALL", "At": "", "Tool": "Bash", "What": "npm test", "Label": ""},
                {"Who": "CLAUDE", "At": "10:43", "Text": "z".repeat(500)},
                {"Who": "NOTE", "At": "", "Text": "compacted"},
                {"Who": "YOU", "At": "", "Text": ""},
            ],
        }));
        assert_eq!(got["k"], "s:1");
        assert_eq!(got["todos"][1], json!({"s": "doing", "t": "b"}));
        let turns = got["turns"].as_array().unwrap();
        assert_eq!(turns[0], json!({"w": "me", "at": "10:41", "t": "one\ntwo"}));
        // calls in a row are one line; one alone is said in full, below
        assert_eq!(
            turns[1],
            json!({"w": "tool", "at": "10:42", "t": "2 calls \u{B7} Edit \u{B7} Bash"})
        );
        assert_eq!(turns[2]["t"].as_str().unwrap().chars().count(), TURN);
        assert_eq!((turns.len(), &turns[3]["w"]), (4, &json!("note")));
        assert!(got.get("old").is_none(), "no transcript to page");
        let now = &got["now"];
        assert_eq!(now["tone"], "busy");
        assert_eq!(now["what"].as_str().unwrap().chars().count(), WHAT);
        assert_eq!(now["from"], 5);
    }

    #[test]
    fn a_quiet_chats_foot_says_so_in_the_waiting_tone() {
        let now = |tone: &str, call: Option<&str>| {
            let m = json!({"Tone": tone, "Label": "NOW", "Tool": "", "What": "working", "From": 5});
            let quiet = call.map(|c| ("QUIET 14m".to_string(), c.to_string()));
            let body = body("s:1", &m, None, Flavour::Desktop, quiet);
            serde_json::from_str::<Value>(&body).unwrap()["now"].clone()
        };
        assert_eq!(
            now("busy", Some("Bash cargo test")),
            json!({"label": "QUIET 14m", "tone": "wait", "tool": "Bash", "what": "cargo test", "from": null})
        );
        // no call open: nothing said of one, and no "working" beside QUIET
        assert_eq!(
            now("busy", Some("")),
            json!({"label": "QUIET 14m", "tone": "wait", "tool": "", "what": "", "from": null})
        );
        assert_eq!(now("busy", None)["label"], "NOW");
        // a card already past work says its own
        assert_eq!(now("waiting", Some("Bash cargo test"))["label"], "NOW");
    }

    #[test]
    fn the_tones_and_a_finished_chats_time() {
        for (tone, want) in [
            ("busy", "busy"),
            ("waiting", "wait"),
            ("needs-input", "wait"),
            ("cutoff", "cut"),
            ("queued", "queued"),
            ("idle", "idle"),
            ("recent", "idle"),
        ] {
            assert_eq!(made(json!({"Tone": tone}))["now"]["tone"], want, "{tone}");
        }
        let got = made(
            json!({"Label": "FINISHED", "Tone": "idle", "Tool": null, "What": "",
            "From": null, "At": "10:43", "Todos": null, "Turns": []}),
        );
        assert_eq!(
            got["now"],
            json!({"label": "FINISHED", "tone": "idle", "tool": "", "what": "10:43", "from": null})
        );
        assert_eq!((&got["todos"], &got["turns"]), (&json!([]), &json!([])));
    }

    #[test]
    fn the_talk_goes_with_its_secrets_hidden() {
        let turn = |who: &str, text: String| json!({"Who": who, "At": "", "Text": text});
        let got = made(json!({"Turns": [
            turn("YOU", "use sk-abc123 for it".into()),
            turn("CLAUDE", "I set API_KEY=hunter2\nand ran it".into()),
            // the cut falls inside the secret
            turn("CLAUDE", format!("{} ghp_abcDEF123", "z ".repeat(195))),
        ]}));
        assert_eq!(got["turns"][0]["t"], "use sk-*** for it");
        assert_eq!(got["turns"][1]["t"], "I set API_KEY=***\nand ran it");
        let last = got["turns"][2]["t"].as_str().unwrap();
        assert!(!last.contains("abc"), "{last}");
    }

    #[test]
    fn a_long_list_keeps_what_is_left_to_do_and_the_last_turns() {
        let todo = |n: usize, s: &str| json!({"Text": format!("{s}{n}"), "State": s});
        let mut todos: Vec<Value> = (0..6).map(|n| todo(n, "done")).collect();
        todos.extend((0..9).map(|n| todo(n, "todo")));
        let turns: Vec<Value> = (0..14)
            .map(|n| json!({"Who": "YOU", "At": "", "Text": format!("t{n}")}))
            .collect();
        let got = made(json!({"Todos": todos, "Turns": turns}));
        let todos = got["todos"].as_array().unwrap();
        assert_eq!((todos.len(), &todos[0]["t"]), (TODOS, &json!("done3")));
        assert_eq!(todos[11]["t"], "todo8");
        let turns = got["turns"].as_array().unwrap();
        assert_eq!((turns.len(), &turns[0]["t"]), (TURNS, &json!("t4")));
    }

    #[test]
    fn calls_in_a_row_are_one_line_and_one_alone_is_said() {
        let call = |tool: &str| json!({"Who": "CALL", "At": "", "Tool": tool, "What": "x"});
        let you = json!({"Who": "YOU", "At": "", "Text": "go"});
        let got = made(json!({"Turns": [
            call("Read"), call("Edit"), call("Edit"), you, call("Bash"),
        ]}));
        let said: Vec<_> = got["turns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| &t["t"])
            .collect();
        assert_eq!(
            said,
            ["3 calls \u{B7} Read \u{B7} Edit \u{D7}2", "go", "Bash x"]
        );
    }

    #[test]
    fn earlier_pages_bring_ten_more_each_and_say_where_the_talk_ends() {
        let talk = |n: usize| -> Vec<Value> {
            (0..n)
                .map(|n| json!({"Who": "YOU", "At": "", "Text": format!("t{n}")}))
                .collect()
        };
        let got = |turns: usize, asked: usize, start: bool| {
            let v = made(json!({"Turns": talk(turns), "Older": {"Asked": asked, "Start": start}}));
            let n = v["turns"].as_array().unwrap().len();
            (
                n,
                v["old"]["n"].as_u64().unwrap(),
                v["old"]["s"].as_str().unwrap().to_string(),
            )
        };
        assert_eq!(got(10, 0, false), (10, 0, "more".into()));
        assert_eq!(
            got(14, 0, true),
            (10, 0, "more".into()),
            "some are left out"
        );
        assert_eq!(got(25, 1, false), (20, 1, "more".into()));
        assert_eq!(got(25, 2, true), (25, 2, "start".into()));
        assert_eq!(got(90, PAGES, false), (60, 5, "full".into()));
        let v =
            made(json!({"Turns": talk(3), "Older": {"Asked": 0, "Start": false, "Failed": true}}));
        assert_eq!(v["old"], json!({"n": 0, "s": "failed"}));
    }

    /// The most a card can be fits a frame: every character four bytes long.
    #[test]
    fn the_largest_card_fits_a_frame() {
        let wide = "\u{1F600}".repeat(500);
        let todo = json!({"Text": wide, "State": "todo"});
        let turn = json!({"Who": "YOU", "At": wide, "Text": wide});
        let m = json!({"What": wide, "Todos": vec![todo; 20], "Turns": vec![turn; 80],
            "Older": {"Asked": PAGES - 1, "Start": true}});
        let card = body(&"k".repeat(400), &m, None, Flavour::Desktop, None);
        assert!(
            card.len() < super::super::frame::BODY_PC_MAX,
            "{}",
            card.len()
        );
        // cut for room, it is not the start
        assert!(card.contains(r#""s":"full""#));

        // and with the largest question beside it
        let q = Question {
            t: wide.clone(),
            h: wide.clone(),
            m: true,
            o: vec![(wide.clone(), wide.clone()); 9],
        };
        let ask = json!({"why": cut(&wide, WHY), "q": questions_json(&vec![q; 9])});
        let card = body(
            &"k".repeat(400),
            &m,
            Some(ask.clone()),
            Flavour::Desktop,
            None,
        );
        assert!(
            card.len() < super::super::frame::BODY_PC_MAX,
            "{}",
            card.len()
        );
        let got: Value = serde_json::from_str(&card).unwrap();
        assert_eq!(got["ask"], ask);
        assert_eq!(got["ask"]["q"].as_array().unwrap().len(), 4);
        assert!(!got["turns"].as_array().unwrap().is_empty());
    }

    #[test]
    fn a_question_shown_only_goes_with_the_card() {
        let data = testkit::data_dir("card-ask");
        let path = data.join("events.jsonl");
        let start = json!({"type": "tool.execution_start", "data": {"toolCallId": "t1",
            "toolName": "ask_user", "arguments": {"question": "Go on?", "choices": ["Yes", "No"]}}});
        fsx::save_text(&path, &format!("{start}\n")).unwrap();
        let env = CardEnv {
            fl: Flavour::Desktop,
            zone: Zone::Local,
            claude_home: data.join("claude"),
            queue_dir: data.join("queue"),
        };
        let at = AskAt {
            data: data.clone(),
            config: data.join("config.json"),
        };
        let mut seen = ask::Cache::default();
        let mut row = json!({"key": "s:c1", "provider": "copilotcli", "status": "waiting",
            "sessionId": "c1", "path": path.to_string_lossy()});
        assert_eq!(
            shown(&row, &env, &at, &mut seen).expect("shown only"),
            json!({"why": "Answer it in the terminal.", "q": [{"head": "", "text": "Go on?",
                "multi": false, "o": [{"l": "Yes", "d": ""}, {"l": "No", "d": ""}]}]})
        );
        row["status"] = json!("busy");
        assert_eq!(shown(&row, &env, &at, &mut seen), None);
    }
}
