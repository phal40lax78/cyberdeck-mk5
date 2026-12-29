//! native/vectors/reply-receive.json through [ReplyState::receive],
//! [chatq_core::replyacts] and [chatq_core::phonejob]: each case's replies.json, jobs and requests laid
//! down under a data folder, the reply judged and acted on in the order
//! the order PowerShell had, and the
//! alerts, state, jobs, files and replies.log lines checked against both
//! PowerShells' answers. It lives here for [chatq_send::answer::ts_double]
//! and [chatq_send::reply::job_mark].

#[path = "../../chatq-core/tests/common/mod.rs"]
mod common;

use chatq_core::askhook::questions::of_raw;
use chatq_core::askpending::Pending;
use chatq_core::autoscan;
use chatq_core::autoscan::scan::auto_when;
use chatq_core::board::read_prompt;
use chatq_core::culture::Culture;
use chatq_core::fsx::read_json;
use chatq_core::paths::Paths;
use chatq_core::phonejob::{RequeuePlan, plan_reply, plan_requeue, read_job};
use chatq_core::prelive::auto_marker_path;
use chatq_core::replyacts::{self as acts, Act, AskSaid, Route, Wake};
use chatq_core::replyconfig;
use chatq_core::replystate::{self, AlertEntry, Error, Receive};
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::{jobedit, jobs};
use chatq_send::answer::ts_double;
use chatq_send::down::{Ctx, ReplyText, read_end};
use chatq_send::reply::job_mark;
use chatq_send::transport::{Request, Transport};
use chrono::{DateTime, FixedOffset, Utc};
use common::{Case, Report};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::Path;

fn utc(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

fn put(path: &Path, v: &Value) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, v.to_string()).unwrap();
}

fn text(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

/// Hide-NvReceiveVaries: the seconds counted against the real clock.
fn hide(s: &str) -> String {
    let mut w: Vec<&str> = s.split(' ').collect();
    for i in 0..w.len() {
        let digits = !w[i].is_empty() && w[i].bytes().all(|b| b.is_ascii_digit());
        let s_next = w.get(i + 1) == Some(&"s");
        let counted = (i > 0 && matches!(w[i - 1], "sent" | "after"))
            || w.get(i + 2).is_some_and(|n| n.starts_with("ahead"));
        if digits && s_next && counted {
            w[i] = "#";
        }
    }
    w.join(" ")
}

/// The alert sender's stub.
fn alert(say: &str, no_reply: bool, about: Option<&Value>) -> Value {
    let about = about.map(|j| {
        json!({"id": j["id"], "seq": j["seq"], "state": j["state"], "sessionId": j["sessionId"],
            "provider": j["provider"], "title": j["title"], "live": j["live"] == true})
    });
    json!({"say": hide(say), "noReply": no_reply, "about": about})
}

fn data(p: &Paths) -> std::path::PathBuf {
    Path::new(&p.data).to_path_buf()
}

struct World<'a> {
    input: &'a Value,
    p: Paths,
    fl: Flavour,
    zone: Zone,
    now: Instant,
    log: Vec<String>,
}

impl World<'_> {
    fn job(&self, id: Option<&str>) -> Option<Value> {
        let id = id.filter(|s| !s.is_empty())?;
        let all = jobs::get_jobs(&self.p.queue_dir(), self.fl, self.zone);
        jobs::find_exact(&all, id).cloned()
    }

    /// One native act: the push's words.
    fn act(&mut self, act: Act, name: &str, payload: &Value, entry: &AlertEntry) -> String {
        let (fl, zone, now) = (self.fl, self.zone, self.now);
        let job = self.job(entry.job_id.as_deref());
        let label = acts::job_label(job.as_ref(), entry);
        let culture = Culture::invariant();
        if matches!(act, Act::Skip | Act::Stop) {
            if entry.live {
                return acts::live_refused_say(name);
            }
            if let Some(j) = &job {
                let mark = job_mark(Some(j), fl, zone).unwrap().unwrap_or_default();
                if acts::job_moved(entry.mark.as_deref().unwrap_or(""), &mark) {
                    return acts::moved_say(j, name);
                }
            }
        }
        match act {
            Act::Ping => {
                let ts = ts_double(payload.get("ts"), fl);
                acts::ping_say("%PC%", ts, now).expect("a ts [int] takes")
            }
            Act::Skip => match acts::skip_check(job.as_ref(), &label) {
                Err(say) => say,
                Ok(()) => {
                    let j = job.expect("checked");
                    let when = auto_when(&self.p.auto_dir(), &j, fl);
                    jobs::finish_job(
                        &self.p,
                        &text(&j, "id"),
                        (&acts::SKIP_FROM, "skipped", acts::SKIP_WHY),
                        acts::skip_result(),
                        (fl, now, Some(zone)),
                    )
                    .unwrap();
                    acts::skip_done_say(&j, when)
                }
            },
            Act::Stop => match acts::stop_check(job.as_ref(), &label) {
                Err(say) => say,
                Ok(()) => {
                    let j = job.expect("checked");
                    let alive = self.input["watcher"] == true;
                    let stopped = jobedit::stop_run(&self.p, &j, (fl, zone, now), alive).unwrap();
                    acts::stop_done_say(&j, stopped)
                }
            },
            Act::Wake => {
                let last = self.input["wakeAgo"]
                    .as_f64()
                    .map(|m| now - chrono::TimeDelta::milliseconds((m * 60_000.0) as i64));
                let queued = || {
                    jobs::read_jobs(&self.p.queue_dir(), fl)
                        .iter()
                        .filter(|j| j["state"] == "queued")
                        .count()
                };
                match acts::wake(entry, last, now, queued) {
                    Wake::Say(say) => say,
                    Wake::Send(say) => {
                        fs::write(data(&self.p).join("wake"), "now").unwrap();
                        say
                    }
                }
            }
            Act::Permit | Act::Refuse => {
                if let Some(say) = acts::permit_none(entry, payload) {
                    return say;
                }
                let ask = acts::PermitAsk {
                    aid: "a1",
                    entry,
                    payload,
                    raw: "sealed-as-posted",
                    job: job.as_ref(),
                    now,
                    zone,
                    culture: &culture,
                    fl,
                    live_dir: std::path::Path::new(""),
                };
                let dir = data(&self.p)
                    .join("permit")
                    .join(entry.job_id.as_deref().unwrap_or(""));
                let said = replystate::try_use_state(&self.p, 12.0, now, fl, zone, |st| {
                    acts::permit_reply::<Error>(
                        st,
                        &ask,
                        |rid| read_json(&dir.join(format!("{rid}.req.json")), fl),
                        |rid, file| {
                            put(&dir.join(format!("{rid}.ans.json")), file);
                            Ok(())
                        },
                    )
                })
                .unwrap();
                self.log.extend(said.log);
                said.say
            }
            Act::MovedOn => acts::typed_say(job.as_ref(), entry, name),
            Act::LiveRefused => acts::live_refused_say(name),
            Act::Answer => {
                let rid = text(payload, "rid");
                let dir = data(&self.p).join("ask");
                let req = acts::ask_rid_ok(&rid)
                    .then(|| read_json(&dir.join(format!("{rid}.req.json")), fl))
                    .flatten();
                let config = read_json(&self.p.config(), fl).unwrap_or_else(|| json!({}));
                let source = acts::AskSource {
                    session_id: entry.session_id.as_deref().unwrap_or(""),
                    title: entry.title.as_deref().unwrap_or(""),
                    path: None,
                    cwd: None,
                    home: None,
                };
                let ask = acts::AskAsk {
                    config: &config,
                    payload,
                    source: &source,
                    via: "alert",
                    req: req.as_ref(),
                    now,
                    zone,
                    culture: &culture,
                    fl,
                };
                let alive = self.input["hookAlive"] == true;
                let pending = || {
                    let w = &self.input["pending"];
                    (!w.is_null()).then(|| Pending {
                        tool_use_id: text(w, "toolUseId"),
                        at: None,
                        mode: None,
                        questions: of_raw(&text(w, "raw")),
                        raw: Value::Null,
                    })
                };
                match acts::ask_reply(&ask, |_| alive, pending) {
                    AskSaid::No { say, log, gone } => {
                        self.log.extend(log);
                        if gone {
                            let mut r = req.clone().expect("a request");
                            r["state"] = "gone".into();
                            put(&dir.join(format!("{rid}.req.json")), &r);
                        }
                        say
                    }
                    AskSaid::Send { rid, say, log, .. } => {
                        let file = acts::ask_answer_file(&rid, "alert", "sealed-as-posted", now);
                        put(&dir.join(format!("{rid}.ans.json")), &file);
                        self.log.push(log);
                        say
                    }
                }
            }
        }
    }
}

/// The files the acts write, by their path under data/.
fn written(root: &Path, dir: &Path, out: &mut Vec<(String, Value)>) {
    for e in fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            written(root, &path, out);
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        let body = || fs::read_to_string(&path).unwrap().trim().to_string();
        if rel.ends_with(".ans.json") {
            let mut v: Value = serde_json::from_str(&body()).unwrap();
            v["at"] = v["at"].as_str().is_some_and(|s| !s.is_empty()).into();
            out.push((rel, v));
        } else if rel == "wake" || rel.ends_with(".cancel") {
            out.push((rel, body().into()));
        }
    }
}

/// A `read` from where the send is through, as [read_end] ends it: what it
/// says, whether the ack goes, and the lines it logged.
fn read(
    p: &Paths,
    input: &Value,
    done: ReplyText,
    now: Instant,
    zone: Zone,
) -> (String, bool, Vec<String>) {
    let fl = Flavour::Desktop;
    let mut reply = json!({"on": true, "downPerDay": input["downPerDay"]});
    if input["keep"] == true {
        reply["relay"] = json!("https://relay.invalid");
    }
    let rc = replyconfig::read_in(&json!({"reply": reply}), now, fl, zone);
    let culture = Culture::invariant();
    let random = |_: &mut [u8]| panic!("nothing is sealed");
    let ask = |_: &Value| None;
    let log = |_: &str| {};
    let cx = Ctx {
        paths: p,
        rc: &rc,
        transport: &NoNet,
        now,
        fl,
        zone,
        culture: &culture,
        random: &random,
        log: &log,
        ask: &ask,
    };
    let (say, ack) = read_end(&cx, done);
    let written = fs::read_to_string(p.log_dir().join("replies.log")).unwrap_or_default();
    let lines = written
        .lines()
        .map(|l| l.split_once("  ").unwrap().1.to_string())
        .collect();
    (say, ack, lines)
}

struct NoNet;

impl Transport for NoNet {
    fn send(&self, _: &Request) -> Result<chatq_send::transport::Reply, String> {
        panic!("a request");
    }
}

/// The job a prompt made, as the vector's `made`: the queue's one the case
/// did not put there.
fn made(p: &Paths, fl: Flavour, had: &[&Value]) -> Option<Value> {
    let j = jobs::read_jobs(&p.queue_dir(), fl)
        .into_iter()
        .find(|j| !had.iter().any(|h| h["id"] == j["id"]))?;
    let prompt = read_prompt(&p.queue_dir().to_string_lossy(), &j).unwrap();
    Some(json!({
        "seq": j["seq"], "state": j["state"], "kind": j["kind"], "rule": j["rule"],
        "mode": j["mode"], "title": j["title"], "sessionId": j["sessionId"],
        "provider": j["provider"], "home": j["home"], "behindAsk": j["behindAsk"],
        "prompt": prompt,
    }))
}

fn run(report: &mut Report, case: &Case, fl: Flavour, dir: &Path) {
    // %ROOT%: a prompt's case has a real transcript under the case's folder
    let root = dir.to_str().unwrap().replace('\\', "/");
    let input: Value =
        serde_json::from_str(&case.input.to_string().replace("%ROOT%", &root)).unwrap();
    let input = &input;
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let p = Paths::new(dir.to_str().unwrap());
    fs::create_dir_all(p.queue_dir()).unwrap();
    let zone = Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap());
    let now = utc("2026-10-15T12:00:00Z");
    let minutes = |m: i64| chatq_core::time::stamp_utc(now + chrono::TimeDelta::minutes(m));

    let mut state = json!({"lastId": "MsG0", "alerts": {}, "seen": {}, "refused": {}});
    if !input["entry"].is_null() {
        state["alerts"]["a1"] = input["entry"].clone();
    }
    // the written transcript's length: each line and its newline
    if input["lenOfChat"] == true {
        let lines = input["chat"].as_array().expect("a chat");
        let len: usize = lines.iter().map(|l| l.as_str().unwrap().len() + 1).sum();
        state["alerts"]["a1"]["len"] = len.into();
    }
    if input["seen"] == true {
        state["seen"]["n-1"] = minutes(-1).into();
    }
    if let Some(m) = input["refusedAgo"].as_i64() {
        state["refused"]["a1"] = minutes(-m).into();
    }
    if input["used"] == true {
        let day = zone.wall(now).format("%Y-%m-%d").to_string();
        state["down"] = json!({"day": day, "full": 0, "other": 500});
    }
    put(&p.replies(), &state);
    let jobs_in: Vec<&Value> = input["jobs"].as_array().into_iter().flatten().collect();
    for j in &jobs_in {
        put(&p.queue_dir().join(format!("{}.json", text(j, "id"))), j);
    }
    for (name, prompt) in input["prompts"].as_object().into_iter().flatten() {
        fs::write(p.queue_dir().join(name), prompt.as_str().unwrap()).unwrap();
    }
    if input["twin"] == true {
        put(&p.queue_dir().join("twin.json"), jobs_in[0]);
    }
    if !input["marker"].is_null() {
        let path = auto_marker_path(&p.auto_dir(), jobs_in[0]).expect("a marker path");
        put(&path, &input["marker"]);
    }
    if !input["config"].is_null() {
        put(&p.config(), &input["config"]);
    }
    let request = &input["request"];
    if !request.is_null() {
        let name = format!("{}.req.json", text(request, "rid"));
        put(
            &data(&p).join("permit/20261015-100000-ab12").join(name),
            request,
        );
    }
    let ask_path = data(&p)
        .join("ask")
        .join(format!("{}.req.json", text(&input["ask"], "rid")));
    if !input["ask"].is_null() {
        put(&ask_path, &input["ask"]);
    }

    if let Some(chat) = input["chat"].as_array() {
        fs::create_dir_all(dir.join("work")).unwrap();
        let lines: Vec<&str> = chat.iter().filter_map(Value::as_str).collect();
        fs::write(
            dir.join(text(input, "chatFile")),
            format!("{}\n", lines.join("\n")),
        )
        .unwrap();
    }
    if let Some(rows) = input["index"].as_array() {
        let lines: Vec<&str> = rows.iter().filter_map(Value::as_str).collect();
        fs::create_dir_all(data(&p)).unwrap();
        fs::write(
            data(&p).join("chat-index.csv"),
            format!("{}\r\n", lines.join("\r\n")),
        )
        .unwrap();
    }

    let mut payload = Map::new();
    payload.insert("v".into(), 1.into());
    payload.insert("act".into(), input["act"].clone());
    if !text(input, "nonce").is_empty() {
        payload.insert("nonce".into(), input["nonce"].clone());
    }
    if let Some(age) = input["tsAge"].as_i64() {
        payload.insert("ts".into(), (now.timestamp_millis() - age * 1000).into());
    } else if let Some(ts) = input.get("tsRaw") {
        payload.insert("ts".into(), ts.clone());
    }
    for (k, v) in input["fields"].as_object().into_iter().flatten() {
        payload.insert(k.clone(), v.clone());
    }
    let payload = Value::Object(payload);
    let unreadable = &input["unreadable"];
    let (stage, error) = (text(unreadable, "stage"), text(unreadable, "error"));
    let id = text(input, "id");
    let hours = input["hours"].as_f64().unwrap();
    let m = Receive {
        id: &id,
        aid: "a1",
        payload: if unreadable.is_null() {
            Ok(&payload)
        } else {
            Err((&stage, &error))
        },
        ts: if unreadable.is_null() {
            ts_double(payload.get("ts"), fl)
        } else {
            None
        },
        hours,
        zone,
    };
    // a prompt, a retry and an allow are planned before the save, as chatqd
    // plans them
    let name = text(&payload, "act");
    let env = autoscan::Env {
        fl,
        zone,
        claude_home: dir.join("claude"),
    };
    let cap = input["maxMode"].as_str().unwrap_or("keep");
    let requeue = match acts::route(&name) {
        Route::Requeue(a) => {
            let st = replystate::read(&p.replies(), fl, zone).unwrap();
            let entry = st.alert("a1").expect("the alert");
            Some(plan_requeue(&p, entry, a, &name, cap, &env, now))
        }
        _ => None,
    };
    let plan = (acts::route(&name) == Route::Prompt).then(|| {
        let st = replystate::read(&p.replies(), fl, zone).unwrap();
        let entry = st.alert("a1").expect("the alert");
        // the environment's, for a job whose alert names no config dir
        let var = |n: &str| {
            let dir = input["configDir"].as_str().map(String::from);
            dir.filter(|_| n == "CLAUDE_CONFIG_DIR")
        };
        plan_reply(&p, entry, &payload, cap, &env, &var, now)
    });
    // what PowerShell reads and this PC cannot judge: refused in words, the
    // rest of the case PowerShell's own
    if input["handed"] == true {
        return match &requeue {
            Some(RequeuePlan::Say { say, moved: false }) if say.starts_with("cannot ") => {
                report.pass()
            }
            _ => report.fail(case, fl, "an act this PC cannot judge was not refused"),
        };
    }
    let got = replystate::use_state(&p, hours, now, fl, zone, |s| s.receive(&m, now));

    let mut w = World {
        input,
        p,
        fl,
        zone,
        now,
        log: Vec::new(),
    };
    let mut sent = Vec::new();
    // what a read's send was told, and the acks it left
    let (mut asked, mut acks) = (Vec::new(), Vec::new());
    let result = match got {
        Err(_) => Some("unsaved"),
        Ok(rec) => {
            if let Some(fail) = &rec.fail {
                w.log.push(format!("reply {id} refused - {fail}"));
                sent.extend(rec.say.as_deref().map(|s| alert(s, true, None)));
                None
            } else {
                let entry = rec.entry.expect("an alert taken has its entry");
                w.log.push(acts::reply_line(&id, &entry, &name));
                match acts::route(&name) {
                    // chatqd scans the lanes and builds the report
                    // (phone_status_vectors.rs); here what follows it
                    Route::Status => {
                        let say = input["report"].as_str().expect("a report").to_string();
                        w.log.push(format!("-> {say}").replace('\n', " "));
                        let job = w.job(entry.job_id.as_deref());
                        let about = job.or_else(|| {
                            acts::about_live(false, &entry, false).then(|| acts::live_job(&entry))
                        });
                        sent.push(alert(&say, false, about.as_ref()));
                        Some("acted")
                    }
                    Route::Prompt => {
                        let Some(plan) = plan else {
                            return report.fail(case, fl, "no plan for the prompt");
                        };
                        let waits = |_: &str, sid: &str| {
                            input["sessions"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .any(|s| s["sessionId"] == sid && s["status"] == "waiting")
                        };
                        let done = plan.run(&w.p, fl, zone, now, waits);
                        w.log.extend(done.trouble);
                        w.log.push(format!("-> {}", done.say));
                        let queued = done.about.is_some();
                        let about = done
                            .about
                            .or_else(|| w.job(entry.job_id.as_deref()))
                            .or_else(|| {
                                acts::about_live(false, &entry, plan.moved())
                                    .then(|| acts::live_job(&entry))
                            });
                        sent.push(alert(&done.say, queued, about.as_ref()));
                        Some("acted")
                    }
                    Route::Requeue(_) => {
                        let Some(plan) = requeue else {
                            return report.fail(case, fl, "no plan for the requeue");
                        };
                        let done = plan.run(&w.p, &entry, fl, zone, now).unwrap();
                        w.log.push(format!("-> {}", done.say));
                        let about = w.job(entry.job_id.as_deref()).or_else(|| {
                            acts::about_live(false, &entry, done.moved)
                                .then(|| acts::live_job(&entry))
                        });
                        sent.push(alert(&done.say, false, about.as_ref()));
                        Some("acted")
                    }
                    Route::Read => {
                        let job = read_job(&w.p, &entry, fl, zone);
                        asked.push(json!({"event": entry.event, "again": true,
                            "job": alert("", false, job.as_ref())["about"]}));
                        let done = ReplyText {
                            sent: input["read"]["sent"] == true,
                            why: input["read"]["why"].as_str().map(String::from),
                        };
                        let (say, ack, lines) = read(&w.p, input, done, now, zone);
                        w.log.extend(lines);
                        if ack {
                            acks.push(json!({"ref": "a1", "act": "read", "ok": false, "say": say}));
                        }
                        Some("acted")
                    }
                    Route::Unknown => {
                        w.log.push(acts::UNKNOWN_ACT.into());
                        None
                    }
                    Route::Native(a) => {
                        let say = w.act(a, &name, &payload, &entry);
                        w.log.push(format!("-> {say}"));
                        let job = w.job(entry.job_id.as_deref());
                        let moved = a == Act::MovedOn;
                        let about = job.or_else(|| {
                            acts::about_live(false, &entry, moved).then(|| acts::live_job(&entry))
                        });
                        sent.push(alert(&say, false, about.as_ref()));
                        Some("acted")
                    }
                }
            }
        }
    };

    let saved: Value = serde_json::from_str(&fs::read_to_string(w.p.replies()).unwrap()).unwrap();
    let names = |k: &str| {
        let mut v: Vec<&String> = saved[k]
            .as_object()
            .into_iter()
            .flat_map(Map::keys)
            .collect();
        v.sort();
        json!(v)
    };
    let a1 = saved["alerts"].get("a1");
    let permit = a1
        .map(|a| &a["permit"])
        .filter(|p| !p.is_null())
        .map(|p| json!({"state": p["state"], "answered": !p["answeredAt"].is_null()}));
    let after: Vec<Value> = jobs_in
        .iter()
        .map(|j| {
            let file = w.p.queue_dir().join(format!("{}.json", text(j, "id")));
            let j = read_json(&file, fl).expect("the job stays");
            let why = j["history"]
                .as_array()
                .and_then(|h| h.last())
                .map(|h| h["why"].clone());
            json!({"state": j["state"], "result": j["result"], "why": why})
        })
        .collect();
    let mut files = Vec::new();
    written(&data(&w.p), &data(&w.p), &mut files);
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let files: Map<String, Value> = files.into_iter().collect();
    let ask_state = (!input["ask"].is_null())
        .then(|| read_json(&ask_path, fl).expect("the request")["state"].clone());
    let mut got = json!({
        "result": result,
        "sent": sent,
        "lastId": saved["lastId"],
        "lastReplyAt": !saved["lastReplyAt"].is_null(),
        "seen": names("seen"),
        "refused": names("refused"),
        "uses": a1.map(|a| a["uses"].clone()),
        "permit": permit,
        "jobs": after,
        "files": files,
        "askState": ask_state,
        "log": w.log.iter().map(|l| hide(l)).collect::<Vec<_>>(),
    });
    if !input["read"].is_null() {
        got["asked"] = json!(asked);
        got["acks"] = json!(acks);
        got["counted"] = saved["down"]["other"].clone();
    }
    if input["chat"].is_array() {
        got["made"] = json!(made(&w.p, fl, &jobs_in));
    }
    if ["retry", "allow"]
        .iter()
        .any(|a| name.eq_ignore_ascii_case(a))
    {
        let fields = [
            "mode",
            "retryAs",
            "autoContinue",
            "deferUntil",
            "retryAt",
            "limitTries",
        ];
        let requeued: Vec<Value> = jobs_in
            .iter()
            .map(|j| {
                let file = w.p.queue_dir().join(format!("{}.json", text(j, "id")));
                let j = read_json(&file, fl).expect("the job stays");
                let pairs = fields.map(|f| (f.to_string(), j[f].clone()));
                Value::Object(pairs.into_iter().collect())
            })
            .collect();
        got["requeued"] = requeued.into();
        let jobs_log = fs::read_to_string(w.p.log_dir().join("jobs.log")).unwrap_or_default();
        got["jobsLog"] = jobs_log
            .lines()
            .map(|l| l.split_once("  ").map_or(l, |x| x.1))
            .collect::<Vec<_>>()
            .into();
    }
    report.check(case, fl, &got);
}

#[test]
fn every_case_is_taken_as_powershell_does() {
    let cases = common::load("reply-receive");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/reply_receive_vectors");
    let mut report = Report::new("reply-receive.json");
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
