//! native/vectors/compose-receive.json:
//! the board's `send`, `continue`, `new`, `status`, `list`, `open`,
//! `answer` and job buttons: an open's planned by
//! [chatq_core::phonejob::plan_open] and its words by
//! [chatq_core::openwords::open_answer] (the exe is not run; the list is a
//! stub, as `phone-list` pins it), a button's planned by [chatq_core::phonejob::plan_job_act], a job's
//! planned by [chatq_core::phonejob::plan_send],
//! [chatq_core::phonejob::plan_continue] and
//! [chatq_core::phonejob::plan_new_chat], saved by
//! [ReplyState::receive_compose], an answer judged by [acts::ask_reply], run
//! and answered by [Sender::compose_ack] in the order chatqd's act has
//! ([acts::compose_end]; the status report is stubbed), and the push, the
//! down topic's message, the state, the job, a new chat's title mark and
//! replies.log checked against both PowerShells' answers. It lives here for
//! the sender and [chatq_send::answer::ts_double].
//!
//! Off Windows a `new` job's folder is compared with `/`, as PowerShell
//! writes it there.

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_core::askhook::questions::of_raw;
use chatq_core::askpending::Pending;
use chatq_core::autoscan;
use chatq_core::board::read_prompt;
use chatq_core::culture::Culture;
use chatq_core::fsx::{FOLDER_WAIT, folder_there, read_json};
use chatq_core::jobs::{self, ps_int};
use chatq_core::openwords::open_answer;
use chatq_core::paths::Paths;
use chatq_core::phoneboard::{self, Mark};
use chatq_core::phonejob::{
    BoardPlan, JobActPlan, NewAsk, OpenPlan, plan_continue, plan_job_act, plan_new_chat, plan_open,
    plan_send,
};
use chatq_core::replyacts::{self as acts, AskSaid, AskSource};
use chatq_core::replystate::{self, ComposeMsg, Pick};
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use chatq_send::alert::{Caller, CallerKind};
use chatq_send::answer::ts_double;
use chatq_send::command::CommandPlan;
use chatq_send::seal::{EXPAND_MAX, open_down};
use chatq_send::{Carry, Env, Reply, Request, Sender, Transport};
use chrono::{DateTime, FixedOffset, TimeDelta, Utc};
use common::{Case, Report};
use serde_json::{Map, Value, json};
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The phone's key, 32 bytes.
const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
const HOURS: f64 = 12.0;

fn utc(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

fn now() -> Instant {
    utc("2026-10-15T12:00:00Z")
}

fn put(path: &Path, v: &Value) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, v.to_string()).unwrap();
}

fn text(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

fn lines(v: &Value) -> Vec<&str> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// The world of a Sender: the case's clock and nothing else it needs.
struct Still;

impl Env for Still {
    fn now(&self) -> Instant {
        now()
    }
    fn quiet_now(&self) -> Instant {
        now()
    }
    fn zone(&self) -> Zone {
        zone()
    }
    fn idle_seconds(&self) -> Option<f64> {
        None
    }
    fn random(&self, buf: &mut [u8]) {
        buf.fill(7);
    }
    fn sleep(&self, _: Duration) {}
    fn toast(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn run_command(&self, _: &CommandPlan) -> Result<i32, String> {
        Err("no command here".into())
    }
    fn watcher_alive(&self) -> bool {
        false
    }
    fn start_watcher(&self) {}
}

/// Keeps every request's address and sealed body; `refuse` fails a relay's
/// keep route.
#[derive(Default)]
struct Seam {
    calls: RefCell<Vec<(String, String)>>,
    refuse: Cell<bool>,
}

impl Transport for Seam {
    fn send(&self, r: &Request) -> Result<Reply, String> {
        if self.refuse.get() && r.url.contains("/keep?title=") {
            return Err("no store".into());
        }
        let body = String::from_utf8(r.body.to_vec()).unwrap();
        self.calls.borrow_mut().push((r.url.to_string(), body));
        Ok(Reply {
            status: 200,
            body: String::new(),
        })
    }
}

/// `send` by the sender chatqd has.
fn sending<R>(p: &Paths, fl: Flavour, seam: &Seam, send: impl FnOnce(&Sender) -> R) -> R {
    let culture = Culture::invariant();
    let caller = Caller {
        kind: CallerKind::Watcher,
        ps: PathBuf::from("pwsh.exe"),
        job_tag: None,
    };
    let log = |_: &str| {};
    let sender = Sender {
        paths: p,
        caller: &caller,
        transport: seam,
        env: &Still,
        fl,
        culture: &culture,
        log: &log,
    };
    send(&sender)
}

/// The seconds counted against the real clock, masked as the generator
/// masks them (`Hide-NvComposeVaries`).
fn hide_varies(line: &str) -> String {
    let mut out = line.to_string();
    for word in ["sent ", "after "] {
        let mut from = 0;
        while let Some(at) = out[from..].find(word).map(|i| from + i + word.len()) {
            let rest = &out[at..];
            let sign = usize::from(rest.starts_with('-'));
            let digits = rest[sign..].bytes().take_while(u8::is_ascii_digit).count();
            if digits > 0 && rest[sign + digits..].starts_with(" s") {
                out.replace_range(at..at + sign + digits, "#");
            }
            from = at;
        }
    }
    out
}

/// The ack as `chatqd` sends it; its line for replies.log, if any.
fn ack(p: &Paths, fl: Flavour, seam: &Seam, got: (&str, &str, bool, &str, i64)) -> Option<String> {
    let (cid, act, ok, say, seq) = got;
    sending(p, fl, seam, |sender| {
        sender.compose_ack(&mut Carry::default(), cid, act, ok, say, seq)
    })
}

/// The files of data/auto as the generator answers them: one the case put
/// there and left is its own text, byte for byte; else the body, its `at`
/// checked as a stamp and masked.
fn marks(p: &Paths, put: &Value) -> Value {
    let mut all = Map::new();
    for e in fs::read_dir(p.auto_dir()).into_iter().flatten().flatten() {
        let name = e.file_name().into_string().unwrap();
        let body = fs::read_to_string(e.path()).unwrap();
        let had = put.as_array().into_iter().flatten();
        if { had }.any(|m| m["name"] == name.as_str() && m["text"] == body.as_str()) {
            all.insert(name, body.into());
            continue;
        }
        let mut v: Value = serde_json::from_str(&body).unwrap();
        let at = v["at"].as_str().unwrap_or("");
        assert!(at.len() == 28 && at.ends_with('Z'), "{name}: at {at:?}");
        v["at"] = "<at>".into();
        all.insert(name, v);
    }
    all.into()
}

/// A new chat's session id is random: it must be a version 4 guid.
fn is_guid(s: &str) -> bool {
    let at = |i: usize, c: char| match i {
        8 | 13 | 18 | 23 => c == '-',
        14 => c == '4',
        19 => "89ab".contains(c),
        _ => c.is_ascii_digit() || ('a'..='f').contains(&c),
    };
    s.len() == 36 && s.chars().enumerate().all(|(i, c)| at(i, c))
}

/// The job the act made: the queue's one the case did not put there.
fn made(p: &Paths, fl: Flavour, had: &[&Value], back: impl Fn(&Value) -> Value) -> Value {
    let Some(j) = jobs::read_jobs(&p.queue_dir(), fl)
        .into_iter()
        .find(|j| !had.iter().any(|h| h["id"] == j["id"]))
    else {
        return Value::Null;
    };
    let prompt = read_prompt(&p.queue_dir().to_string_lossy(), &j).unwrap();
    json!({
        "seq": j["seq"], "state": j["state"], "kind": j["kind"], "rule": j["rule"],
        "mode": j["mode"], "runModel": j["runModel"], "title": j["title"],
        "sessionId": j["sessionId"], "provider": j["provider"], "home": back(&j["home"]),
        "cwd": back(&j["cwd"]), "behindAsk": j["behindAsk"], "prompt": prompt,
        "files": p.queue_dir().join(text(&j, "id")).exists(),
    })
}

/// What a case plans before the save.
enum Planned {
    Job(BoardPlan),
    Status,
    Answer(Box<Pick>),
    Mark(Box<Mark>),
    Act(Box<JobActPlan>),
    Open(OpenPlan),
    List,
}

fn is_button(act: &str) -> bool {
    ["now", "skip", "stop", "retry", "allow"]
        .iter()
        .any(|a| act.eq_ignore_ascii_case(a))
}

/// What a job button left, as the generator answers it: each job file, the
/// wake file's text and the cancel files.
fn left(p: &Paths, fl: Flavour, got: &mut Value) {
    let mut files: Vec<PathBuf> = fs::read_dir(p.queue_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    let named = |ext: &'static str| {
        files
            .iter()
            .filter(move |f| f.extension().is_some_and(|x| x == ext))
    };
    let queue: Vec<Value> = named("json")
        .map(|f| {
            let j = read_json(f, fl).unwrap();
            let last = j["history"].as_array().and_then(|h| h.last());
            json!({"seq": j["seq"], "state": j["state"],
                "first": j["first"].as_str().is_some_and(|s| !s.is_empty()),
                "mode": j["mode"], "retryAs": j["retryAs"], "result": j["result"],
                "why": last.map(|h| h["why"].clone())})
        })
        .collect();
    let cancel: Vec<String> = named("cancel")
        .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    got["queue"] = queue.into();
    got["wake"] = fs::read_to_string(p.wake()).map_or(Value::Null, |s| s.trim().into());
    got["cancel"] = cancel.into();
}

/// The act's words and whether it did what was asked, the push's words where
/// they differ, and the job it is about.
struct Outcome {
    ok: bool,
    say: String,
    push: Option<String>,
    job: Option<Value>,
}

/// An answer as chatqd's act judges it: the file for the hook and what is
/// looked at later, where it goes there.
fn answer(
    p: &Paths,
    fl: Flavour,
    input: &Value,
    pick: &Pick,
    payload: &Value,
    log: &mut Vec<String>,
    sent: &mut Vec<Value>,
) -> Outcome {
    let dir = PathBuf::from(&p.data).join("ask");
    let rid = payload["rid"].as_str().unwrap_or("").to_string();
    let path = dir.join(format!("{rid}.req.json"));
    let req = acts::ask_rid_ok(&rid)
        .then(|| read_json(&path, fl))
        .flatten();
    let config = read_json(&p.config(), fl).unwrap_or_else(|| json!({}));
    let culture = Culture::invariant();
    let held = |v: &Option<String>| v.clone().unwrap_or_default();
    let (session, title) = (held(&pick.session_id), held(&pick.title));
    let source = AskSource {
        session_id: &session,
        title: &title,
        path: pick.path.as_deref(),
        cwd: pick.cwd.as_deref(),
        home: pick.home.as_ref().and_then(Option::as_deref),
    };
    let ask = acts::AskAsk {
        config: &config,
        payload,
        source: &source,
        via: "board",
        req: req.as_ref(),
        now: now(),
        zone: zone(),
        culture: &culture,
        fl,
    };
    let pending = || {
        let w = &input["pending"];
        (!w.is_null()).then(|| Pending {
            tool_use_id: text(w, "toolUseId"),
            at: None,
            mode: None,
            questions: of_raw(&text(w, "raw")),
            raw: Value::Null,
        })
    };
    let alive = input["hookAlive"] == true;
    let (ok, say) = match acts::ask_reply(&ask, |_| alive, pending) {
        AskSaid::No {
            say,
            log: line,
            gone,
        } => {
            log.extend(line);
            if gone {
                let mut r = req.clone().expect("a request");
                r["state"] = "gone".into();
                put(&path, &r);
            }
            (false, say)
        }
        AskSaid::Send {
            rid,
            tool_use_id,
            say,
            log: line,
            ..
        } => {
            let file = acts::ask_answer_file(&rid, "board", "sealed-as-posted", now());
            put(&dir.join(format!("{rid}.ans.json")), &file);
            sent.push(json!({"rid": rid, "sessionId": session, "title": title,
                "toolUseId": tool_use_id}));
            log.push(line);
            (true, say)
        }
    };
    Outcome {
        ok,
        say,
        push: None,
        job: None,
    }
}

fn run(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    let root = dir.to_str().unwrap().replace('\\', "/");
    let input: Value =
        serde_json::from_str(&case.input.to_string().replace("%ROOT%", &root)).unwrap();
    let input = &input;
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir.join("work")).unwrap();
    let p = Paths::new(dir.to_str().unwrap());
    fs::create_dir_all(p.queue_dir()).unwrap();
    let data = PathBuf::from(&p.data);
    let (now, zone) = (now(), zone());
    let minutes = |m: i64| stamp_utc(now + TimeDelta::minutes(m));

    let write = |name: &str, body: String| {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, body).unwrap();
        path
    };
    let chat = format!("{}\n", lines(&input["chat"]).join("\n"));
    let chat_file = write(&text(input, "chatFile"), chat);
    for f in input["files"].as_array().into_iter().flatten() {
        write(&text(f, "name"), text(f, "text"));
    }
    if input["index"].is_array() {
        let rows = lines(&input["index"]).join("\r\n");
        fs::write(data.join("chat-index.csv"), format!("{rows}\r\n")).unwrap();
    }
    let jobs_in: Vec<&Value> = input["jobs"].as_array().into_iter().flatten().collect();
    for j in &jobs_in {
        put(&p.queue_dir().join(format!("{}.json", text(j, "id"))), j);
    }
    if let Some(twin) = input["twin"].as_str() {
        fs::write(p.queue_dir().join("twin.md"), twin).unwrap();
    }
    for m in input["marks"].as_array().into_iter().flatten() {
        fs::create_dir_all(p.auto_dir()).unwrap();
        fs::write(p.auto_dir().join(text(m, "name")), text(m, "text")).unwrap();
    }

    let mut state = json!({"lastId": "MsG0", "alerts": {}, "seen": {}, "picks": {}, "compose": []});
    if !input["pick"].is_null() {
        let mut pick = input["pick"].clone();
        if input["lenOfChat"] == true {
            pick["len"] = fs::metadata(&chat_file).unwrap().len().into();
        }
        state["picks"]["abcdef"] = pick;
    }
    if input["seen"] == true {
        state["seen"]["n-1"] = minutes(-1).into();
    }
    let hour: Vec<Value> = input["hour"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|h| h.is_array())
        .flat_map(|h| {
            let at = minutes(-h[0].as_i64().unwrap());
            let one = json!({"at": at, "act": h[1]});
            std::iter::repeat_n(one, h[2].as_u64().unwrap() as usize)
        })
        .collect();
    state["compose"] = hour.into();
    if !input["down"].is_null() {
        state["down"] = input["down"].clone();
    }
    put(&p.replies(), &state);
    let mut rp = json!({"on": true, "topic": {"value": "nv-topic", "protected": false},
        "key": {"value": KEY, "protected": false}, "downPerDay": input["downPerDay"]});
    if !input["keep"].is_null() {
        rp["relay"] = input["keep"].clone();
    }
    let mut config = json!({ "reply": rp });
    for (k, v) in input["config"].as_object().into_iter().flatten() {
        config[k] = v.clone();
    }
    put(&p.config(), &config);
    if !input["overlay"].is_null() {
        put(&p.overlay(), &input["overlay"]);
    }
    let asked = data.join("ask");
    if !input["ask"].is_null() {
        let rid = text(&input["ask"], "rid");
        put(&asked.join(format!("{rid}.req.json")), &input["ask"]);
    }

    let mut payload = Map::new();
    payload.insert("v".into(), 3.into());
    payload.insert("act".into(), input["act"].clone());
    if !text(input, "nonce").is_empty() {
        payload.insert("nonce".into(), input["nonce"].clone());
    }
    if let Some(age) = input["tsAge"].as_i64() {
        payload.insert("ts".into(), (now.timestamp_millis() - age * 1000).into());
    }
    payload.insert("h".into(), input["handle"].clone());
    payload.insert("id".into(), input["shortId"].clone());
    for (k, v) in input["fields"].as_object().into_iter().flatten() {
        payload.insert(k.clone(), v.clone());
    }
    let payload = Value::Object(payload);
    let (id, cid) = (text(input, "id"), text(input, "cid"));
    let (nonce, act) = (text(input, "nonce"), text(input, "act"));
    let (handle, short_id) = (text(input, "handle"), text(input, "shortId"));

    // planned before the save, as chatqd plans it
    let st = replystate::read(&p.replies(), fl, zone).unwrap();
    let env = autoscan::Env {
        fl,
        zone,
        claude_home: dir.join("claude"),
    };
    let cap = input["maxMode"].as_str().unwrap_or("keep");
    // the environment's, for a job whose pick names no config dir
    let var = |n: &str| {
        let dir = input["configDir"].as_str().map(String::from);
        dir.filter(|_| n == "CLAUDE_CONFIG_DIR")
    };
    let new = act.eq_ignore_ascii_case("new");
    let culture = Culture::invariant();
    let job_plan = |pick: &Pick| {
        let got = if new {
            let ask = NewAsk {
                mode: input["newMode"].as_str().unwrap_or("default"),
                cap,
                culture: &culture,
                there: |dir| folder_there(dir, FOLDER_WAIT),
            };
            plan_new_chat(&p, pick, &payload, &ask, &env, now).map(BoardPlan::New)
        } else if act.eq_ignore_ascii_case("continue") {
            plan_continue(&p, pick, cap, &env, &var, now)
                .map(|go| BoardPlan::Continue(Box::new(go)))
        } else {
            plan_send(&p, pick, &payload, cap, &env, &var, now)
                .map(|send| BoardPlan::Send(Box::new(send)))
        };
        got.unwrap_or_else(|say| BoardPlan::Refused { say, new })
    };
    let plan = match act.to_ascii_lowercase().as_str() {
        "status" => Some(Planned::Status),
        "list" => Some(Planned::List),
        "open" => st
            .compose_pick(&act, &handle, now)
            .map(|pick| Planned::Open(plan_open(&p, &act, &pick, &env))),
        "answer" => st
            .compose_pick(&act, &handle, now)
            .map(|pick| Planned::Answer(Box::new(pick))),
        _ if is_button(&act) => st
            .compose_pick(&act, &handle, now)
            .map(|pick| plan_job_act(&p, &pick, &act, cap, &env, now))
            .map(|plan| Planned::Act(Box::new(plan))),
        "seen" | "unseen" => st
            .compose_pick(&act, &handle, now)
            .and_then(|pick| phoneboard::mark(&p, &act, &pick, now, fl).ok())
            .map(|mark| Planned::Mark(Box::new(mark))),
        _ => st.pick(&handle).map(job_plan).map(Planned::Job),
    };
    let m = ComposeMsg {
        id: &id,
        nonce: &nonce,
        act: &act,
        handle: &handle,
        short_id: &short_id,
        n: ps_int(payload.get("n"), fl).map(i64::from),
        sent: ts_double(payload.get("ts"), fl),
        on: input["on"] == true,
        kept: !input["keep"].is_null(),
        down_per_day: input["downPerDay"].as_i64().unwrap() as i32,
        zone,
        unread: None,
    };
    // saved whatever it comes to, as chatqd saves it
    let got = replystate::try_use_state(&p, HOURS, now, fl, zone, |s| {
        Ok::<_, replystate::Error>(s.receive_compose(&m, now))
    })
    .unwrap();
    let budget = got.budget;
    let taken = got.fail.is_none();

    let mut log = Vec::new();
    let mut toasts = Vec::new();
    let seen = got.fail.as_deref() == Some("seen before");
    if let Some(n) = acts::limited_count(&payload, fl).filter(|_| !seen) {
        log.push(acts::limited_line(n));
        toasts.push(json!({"title": acts::LIMITED_TITLE, "text": acts::limited_toast(n)}));
    }
    match &got.fail {
        Some(fail) if !seen => log.push(format!("compose {id} refused - {act} - {fail}")),
        Some(_) => {}
        None => {
            log.push(acts::compose_line(&id, &act, payload.get("h")));
            if !budget {
                log.push(acts::compose_unanswered(&id));
            }
        }
    }
    let waits = |_: &str, sid: &str| {
        input["sessions"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|s| s["sessionId"] == sid && s["status"] == "waiting")
    };
    let mut asked_sent = Vec::new();
    let seam = Seam::default();
    // what the open was asked for, and whether a list went
    let mut opened = Vec::new();
    let mut listed = false;
    // with the day's down messages used, an act that is only an answer stops
    // here
    let runs = taken && (budget || !acts::needs_budget(&act));
    let done = runs.then(
        || match plan.as_ref().expect("a plan for a message taken") {
            Planned::Job(plan) => {
                let done = plan.run(&p, fl, zone, now, waits);
                log.extend(done.trouble);
                Outcome {
                    ok: done.about.is_some(),
                    say: done.say,
                    push: done.push,
                    job: done.about,
                }
            }
            Planned::Status => Outcome {
                ok: true,
                say: text(input, "report"),
                push: None,
                job: None,
            },
            Planned::Answer(pick) => {
                answer(&p, fl, input, pick, &payload, &mut log, &mut asked_sent)
            }
            Planned::Act(plan) => {
                let done = plan.run(&p, fl, zone, now).unwrap();
                log.extend(done.trouble);
                Outcome {
                    ok: done.ok,
                    say: done.say,
                    push: None,
                    job: done.job,
                }
            }
            Planned::Open(plan) => {
                let (ok, say) = match plan {
                    OpenPlan::Refused(say) => (false, say.clone()),
                    OpenPlan::Chat(c) => {
                        opened.push(
                            [&c.sid, &c.cwd, &c.title, &c.home, &c.transcript].map(Clone::clone),
                        );
                        open_answer(input["exit"].as_i64().map(|n| n as i32))
                    }
                };
                Outcome {
                    ok,
                    say,
                    push: None,
                    job: None,
                }
            }
            Planned::List => {
                if let Some(why) = input["listError"].as_str() {
                    log.push(format!("list not built: {why}"));
                    return Outcome {
                        ok: false,
                        say: "the PC could not list its chats".into(),
                        push: None,
                        job: None,
                    };
                }
                let mut body = json!({"v": 3, "kind": "list", "ref": cid});
                let line = sending(&p, fl, &seam, |sender| {
                    sender.compose_body(&mut Carry::default(), &cid, &mut body, |_, body| {
                        body["ts"] = now.timestamp_millis().into();
                    })
                });
                log.extend(line);
                listed = true;
                Outcome {
                    ok: true,
                    say: String::new(),
                    push: None,
                    job: None,
                }
            }
            Planned::Mark(mark) => {
                if let Some(verb) = &mark.verb {
                    phoneboard::overlay_command(&p, verb, now).unwrap();
                }
                Outcome {
                    ok: mark.ok,
                    say: mark.say.clone(),
                    push: None,
                    job: None,
                }
            }
        },
    );
    let ok = done.as_ref().is_some_and(|d| d.ok);
    // a list that went is its own answer: no line, no ack, no push
    let answered = done.as_ref().filter(|_| !listed);
    let end = answered.map(|d| acts::compose_end(&act, d.ok, &d.say));
    if let Some(d) = answered {
        // the log writer makes one line of the report's
        log.push(format!("-> {}", d.say.replace('\n', " ")));
        if budget {
            let seq = d.job.as_ref().and_then(|j| j["seq"].as_i64()).unwrap_or(0);
            let got = (cid.as_str(), act.as_str(), d.ok, d.say.as_str(), seq);
            log.extend(ack(&p, fl, &seam, got));
        }
    }

    if let Some(say) = got.say.as_ref().filter(|_| budget) {
        log.extend(ack(
            &p,
            fl,
            &seam,
            (cid.as_str(), act.as_str(), false, say, 0),
        ));
    }
    let saved: Value = serde_json::from_str(&fs::read_to_string(p.replies()).unwrap()).unwrap();
    let master = chatq_core::wire::b64url_decode(KEY).unwrap();
    let down: Vec<Value> = seam
        .calls
        .borrow()
        .iter()
        .map(|(url, sealed)| {
            let did = sealed.split('.').nth(1).unwrap_or_default().to_string();
            assert!(url.contains("chatq-"), "{url}");
            let plain = open_down(sealed, &master, Some(&did), EXPAND_MAX).unwrap();
            let mut body: Value = serde_json::from_str(&plain).unwrap();
            let ts = body.as_object_mut().unwrap().remove("ts");
            let timed = ts.and_then(|t| t.as_i64()) == Some(now.timestamp_millis());
            // count: which of the day's two, checked below
            json!({"did": did, "count": "other", "timed": timed, "body": body})
        })
        .collect();
    let about = done.as_ref().and_then(|d| d.job.as_ref()).map(|j| {
        json!({"seq": j["seq"], "state": j["state"], "sessionId": j["sessionId"],
            "provider": j["provider"], "title": j["title"], "live": j["live"] == true})
    });
    let names: Vec<&String> = saved["seen"]
        .as_object()
        .into_iter()
        .flat_map(Map::keys)
        .collect();
    let counted: Vec<&Value> = saved["compose"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| &c["act"])
        .collect();
    let day = &saved["down"];
    let budget_now = (!day.is_null())
        .then(|| json!({"day": day["day"], "full": day["full"], "other": day["other"]}));
    // a new chat's folder comes back as Windows writes a full path
    // (off Windows `absolute` keeps the `..` the chat's folder has lost)
    let full = if cfg!(windows) {
        std::path::absolute(dir).unwrap()
    } else {
        dir.canonicalize().unwrap()
    };
    let back = |v: &Value| match v.as_str() {
        Some(s) => s
            .replace(full.to_str().unwrap(), "%ROOT%")
            .replace(dir.to_str().unwrap(), "%ROOT%")
            .replace(&root, "%ROOT%")
            .into(),
        None => v.clone(),
    };
    let mut job = made(&p, fl, &jobs_in, back);
    let mut about = json!(about);
    // the new chat's session id, masked as the generator masks it
    let mut held = Value::Null;
    if new && !job.is_null() {
        let sid = text(&job, "sessionId");
        assert!(is_guid(&sid), "{}: {sid}", case.name);
        let queued = jobs::read_jobs(&p.queue_dir(), fl);
        let title_held = queued.iter().any(|j| j["titleHeld"] == true);
        job["sessionId"] = "<sid>".into();
        job["titleHeld"] = title_held.into();
        if about["sessionId"] == sid.as_str() {
            about["sessionId"] = "<sid>".into();
        }
        if let Ok(marks) = fs::read_to_string(p.held_titles()) {
            let marks: Map<String, Value> = serde_json::from_str(&marks).unwrap();
            let list = marks.iter().map(|(k, v)| {
                let k = if *k == sid { "<sid>" } else { k };
                json!({"sid": k, "title": v["title"], "at": v["at"]})
            });
            held = list.collect::<Vec<_>>().into();
        }
    }
    let pushed: Vec<Value> = answered
        .zip(end.as_ref().and_then(|e| e.no_link))
        .map(|(d, no_link)| {
            let words = d.push.as_deref().unwrap_or(&d.say);
            json!({"say": words, "noReply": no_link, "about": about})
        })
        .into_iter()
        .chain(
            got.say
                .as_ref()
                .filter(|_| !replystate::compose_row(&act).is_some_and(|r| r.quiet))
                .map(|say| json!({"say": say, "noReply": true, "about": Value::Null})),
        )
        .collect();
    let dropped = got
        .fail
        .as_deref()
        .is_some_and(|f| f.starts_with("handle "));
    let result = if taken {
        json!({"act": act, "ok": ok})
    } else {
        Value::Null
    };
    let mut got = json!({
        "result": result,
        "sent": pushed,
        "down": down,
        "toasts": toasts,
        "lastId": saved["lastId"],
        "seen": names,
        "compose": counted,
        "hot": !saved["hotUntil"].is_null(),
        "budget": budget_now,
        "boardDropped": dropped || end.as_ref().is_some_and(|e| e.drop_board),
        "log": log.iter().map(|l| hide_varies(l)).collect::<Vec<_>>(),
        "made": job,
    });
    // the vector's folder is written as Windows writes one
    if !cfg!(windows)
        && new
        && let Some(cwd) = got["made"]["cwd"].as_str()
    {
        got["made"]["cwd"] = cwd.replace('/', "\\").into();
    }
    if new {
        got["held"] = held;
    }
    if act.eq_ignore_ascii_case("open") {
        // what the act itself joins under the root has this system's separator,
        // the answers Windows'
        let shown = |s: &String| match back(&Value::from(s.as_str())) {
            Value::String(t) if t == "%ROOT%/claude" || t == "%ROOT%/s-1.jsonl" => {
                t.replace('/', "\\").into()
            }
            v => v,
        };
        got["opened"] = opened
            .iter()
            .map(|[sid, cwd, title, home, transcript]| {
                json!({"sid": sid, "cwd": shown(cwd), "title": title, "home": shown(home),
                    "transcript": shown(transcript)})
            })
            .collect::<Vec<_>>()
            .into();
    }
    if is_button(&act) {
        left(&p, fl, &mut got);
    }
    if act.eq_ignore_ascii_case("seen") || act.eq_ignore_ascii_case("unseen") {
        // the line's time, masked as the generator masks it
        let lines = fs::read_to_string(p.overlay_cmd()).unwrap_or_default();
        got["cmd"] = lines
            .lines()
            .map(|l| format!("<at> {}\n", l.split_once(' ').unwrap().1))
            .collect::<String>()
            .into();
    }
    if act.eq_ignore_ascii_case("continue") {
        got["marks"] = marks(&p, &input["marks"]);
    }
    if act.eq_ignore_ascii_case("answer") {
        let rid = text(&input["ask"], "rid");
        got["ans"] = read_json(&asked.join(format!("{rid}.ans.json")), fl)
            .map(|a| json!({"v": a["v"], "rid": a["rid"], "via": a["via"], "raw": a["raw"]}))
            .unwrap_or(Value::Null);
        let req = read_json(&asked.join(format!("{rid}.req.json")), fl);
        got["state"] = req.map_or(Value::Null, |r| r["state"].clone());
        got["askSent"] = asked_sent.into();
    }
    report.check(case, fl, &got);

    // the down message goes by the day's `other`: with a relay that will not
    // keep it, that is where it is counted
    if !input["keep"].is_null() && budget {
        let count = || {
            let st: Value =
                serde_json::from_str(&fs::read_to_string(p.replies()).unwrap()).unwrap();
            (st["down"]["full"].as_i64(), st["down"]["other"].as_i64())
        };
        put(
            &p.replies(),
            &json!({"lastId": "MsG1", "down": {"day": "2026-10-15", "full": 0, "other": 0}}),
        );
        seam.refuse.set(true);
        let line = ack(&p, fl, &seam, (&cid, &act, true, "again", 0));
        if line.is_some() || count() != (Some(0), Some(1)) {
            report.fail(case, fl, format!("a fallback counted {:?}", count()));
        }
    }
}

#[test]
fn every_act_is_taken_as_powershell_does() {
    let cases = common::load("compose-receive");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/compose_receive_vectors");
    let mut report = Report::new("compose-receive.json");
    for (i, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            run(
                &mut report,
                case,
                fl,
                &root.join(format!("{i:03}-{}", common::edition(fl))),
            );
        }
    }
    report.finish();
}
