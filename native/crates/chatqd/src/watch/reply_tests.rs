//! [Poller] against a fake ntfy on loopback (a `TcpListener` thread), with
//! the steps a closure or a recorder, and the acts either recorded or, for
//! [super::super::replyact], run by a [Live] with its alerts captured.
//! Nothing here reaches the network, and every case checks that the topic is
//! in no log.

use super::*;
use crate::seams::Seams;
use crate::send::Capture;
use crate::watch::Args;
use crate::watch::looping::{Host, Live};
use chatq_core::culture::Culture;
use chatq_core::fsx::try_lock;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, stamp_utc};
use chatq_core::wire::{Sealed, label_keys};
use chatq_send::seal::seal;
use chrono::Utc;
use std::cell::RefCell;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const TOPIC: &str = "chatqtest-sekrit-topic";
/// The phone's key D: bytes 0 to 31, in base64url
const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";

/// A fake ntfy: every request's head, and `answer`'s bytes back.
struct Fake {
    base: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Fake {
    fn start(answer: impl Fn(&str) -> Vec<u8> + Send + 'static) -> Fake {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        thread::spawn(move || {
            for c in l.incoming() {
                let Ok(mut c) = c else { break };
                let mut head = Vec::new();
                let mut b = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && c.read(&mut b).is_ok_and(|n| n == 1) {
                    head.push(b[0]);
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                log.lock().unwrap().push(head.clone());
                let _ = c.write_all(&answer(&head));
            }
        });
        Fake { base, seen }
    }

    /// Always `body`, 200.
    fn body(body: &[u8]) -> Fake {
        let body = body.to_vec();
        Fake::start(move |_| ok(&body))
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }

    /// The request line of each request.
    fn lines(&self) -> Vec<String> {
        let s = self.seen();
        s.iter()
            .map(|h| h.lines().next().unwrap_or("").to_string())
            .collect()
    }
}

fn answer(status: &str, more: &str, body: &[u8]) -> Vec<u8> {
    let mut r = format!(
        "HTTP/1.1 {status}\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    r.extend_from_slice(body);
    r
}

fn ok(body: &[u8]) -> Vec<u8> {
    answer("200 OK", "Content-Type: application/x-ndjson\r\n", body)
}

/// One ntfy line.
fn msg(id: &str, message: &str) -> String {
    serde_json::to_string(
        &json!({"id": id, "event": "message", "topic": TOPIC, "message": message}),
    )
    .unwrap()
}

/// A reply to alert `aid`, sealed under [KEY] as the page seals one.
fn reply(aid: &str, act: &str, nonce: &str, more: Value) -> String {
    let master: Vec<u8> = (0u8..32).collect();
    let keys = label_keys(&master, Sealed::Reply.label(), aid);
    let mut p = json!({"v": 1, "act": act, "nonce": nonce, "ts": Utc::now().timestamp_millis()});
    for (k, v) in more.as_object().into_iter().flatten() {
        p[k] = v.clone();
    }
    let text = p.to_string();
    seal(
        &keys,
        Sealed::Reply.prefix(),
        aid,
        text.as_bytes(),
        &[7; 16],
    )
}

/// A reply chatqd hands over: a prompt.
fn sealed(aid: &str) -> String {
    reply(aid, "prompt", &format!("n-{aid}"), json!({"text": "go on"}))
}

/// Closures stand in for the steps, and no act is expected of them.
impl<F: FnMut(&str, &WatchState, Value) -> Outcome> Effects for F {
    fn step(&mut self, op: &str, w: &WatchState, args: Value) -> Outcome {
        self(op, w, args)
    }

    fn act(&mut self, _: &mut WatchState, _: &Reply) -> Result<(), String> {
        panic!("an act where only steps were expected");
    }
}

fn ctx(name: &str, server: Option<&str>) -> Ctx {
    let r = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-data/chatqd-reply")
        .join(name);
    let _ = fs::remove_dir_all(&r);
    fs::create_dir_all(r.join("data")).unwrap();
    let root = r.to_string_lossy().into_owned();
    let ctx = Ctx {
        p: Paths::new(&root),
        pid: 4242,
        fl: Flavour::Desktop,
        culture: Culture::invariant(),
        seams: Seams::default(),
        args: Args {
            root,
            script: "x.ps1".into(),
            ps: "ps.exe".into(),
            culture: None,
        },
    };
    let mut reply = json!({
        "on": true,
        "topic": {"value": TOPIC, "protected": false},
        "key": {"value": KEY, "protected": false},
    });
    if let Some(s) = server {
        reply["server"] = json!(s);
    }
    fs::write(ctx.p.config(), json!({"reply": reply}).to_string()).unwrap();
    ctx
}

fn log(ctx: &Ctx, name: &str) -> Vec<String> {
    fs::read_to_string(ctx.p.log_dir().join(name))
        .unwrap_or_default()
        .lines()
        .map(|l| l.split_once("  ").unwrap().1.to_string())
        .collect()
}

/// The topic in no log, whatever happened.
fn no_topic(ctx: &Ctx) {
    for e in fs::read_dir(ctx.p.log_dir())
        .into_iter()
        .flatten()
        .flatten()
    {
        let text = fs::read_to_string(e.path()).unwrap();
        assert!(!text.contains(TOPIC), "{:?}: {text}", e.file_name());
    }
}

fn replies(ctx: &Ctx) -> Value {
    serde_json::from_str(&fs::read_to_string(ctx.p.replies()).unwrap()).unwrap()
}

/// A good answer: `w` as it came, `result`.
fn good(w: &WatchState, result: Value) -> Outcome {
    let Value::Object(m) = result else {
        unreachable!()
    };
    Outcome::Ok(Box::new(w.clone()), m)
}

/// A poll whose steps are refused: a batch with no candidate makes none.
fn no_step(op: &str, _: &WatchState, _: Value) -> Outcome {
    panic!("a {op} step for a batch with no candidate");
}

#[test]
fn escaping_is_escape_data_string() {
    assert_eq!(escape_data("AZaz09-._~"), "AZaz09-._~");
    assert_eq!(escape_data("a b/c+é?&="), "a%20b%2Fc%2B%C3%A9%3F%26%3D");
}

#[test]
fn junk_is_logged_and_saved_with_no_step() {
    let body = [
        r#"{"id":"o1","event":"open"}"#.to_string(),
        msg("aaa1", "hello"),
        msg("aaa2", "hello again"),
        msg("bad-id!", "x"),
        String::new(),
    ]
    .join("\n");
    let fake = Fake::body(body.as_bytes());
    let ctx = ctx("junk", Some(&fake.base));
    let mut p = Poller::default();
    let mut w = WatchState::default();
    let now = Utc::now();
    assert_eq!(
        p.poll(&ctx, &mut w, 15, &PollArgs::loop_poll(), now, &mut no_step),
        0
    );
    let lines = log(&ctx, "replies.log");
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(
        lines[0].starts_with("reply aaa1 refused - format: "),
        "{lines:?}"
    );
    assert_eq!(lines[1], "a message whose id is not ntfy's shape - skipped");
    let phone: Vec<String> = lines.iter().map(|l| format!("phone: {l}")).collect();
    assert_eq!(log(&ctx, "watcher.log"), phone);
    assert_eq!(replies(&ctx)["lastId"], "aaa2");
    let c = w.poll_caches();
    assert!(
        c.handled.contains(&format!("{TOPIC}|aaa1"))
            && c.handled.contains(&format!("{TOPIC}|AAA2"))
    );
    assert_eq!(c.junk_log["format"].count, 1, "the second only counted");
    assert_eq!(c.polled_at.map(stamp_utc), Some(stamp_utc(now)));
    assert_eq!(c.saved_at.map(stamp_utc), Some(stamp_utc(now)));
    // the URL: the topic as it is, a minute back, and no Authorization
    let since = now.timestamp() - 60;
    assert_eq!(
        fake.lines(),
        [format!("GET /{TOPIC}/json?poll=1&since={since} HTTP/1.1")]
    );
    assert!(
        !fake.seen()[0]
            .to_ascii_lowercase()
            .contains("authorization")
    );
    // MinSeconds: too soon, nothing fetched
    let soon = now + TimeDelta::seconds(5);
    assert_eq!(
        p.poll(&ctx, &mut w, 15, &PollArgs::loop_poll(), soon, &mut no_step),
        0
    );
    assert_eq!(fake.lines().len(), 1);
    // then from lastId, the handled ids passed over: a save, no line
    let later = now + TimeDelta::seconds(16);
    assert_eq!(
        p.poll(
            &ctx,
            &mut w,
            15,
            &PollArgs::loop_poll(),
            later,
            &mut no_step
        ),
        0
    );
    assert_eq!(
        fake.lines()[1],
        format!("GET /{TOPIC}/json?poll=1&since=aaa2 HTTP/1.1")
    );
    assert_eq!(log(&ctx, "replies.log").len(), 2);
    assert_eq!(replies(&ctx)["lastId"], "aaa2");
    no_topic(&ctx);
}

#[test]
fn since_comes_from_the_state() {
    let fake = Fake::body(b"");
    let ctx = ctx("since", Some(&fake.base));
    let mut w = WatchState::default();
    let now = Utc::now();
    fs::write(ctx.p.replies(), r#"{"since": 1700000000}"#).unwrap();
    Poller::default().poll(&ctx, &mut w, 0, &PollArgs::loop_poll(), now, &mut no_step);
    // an empty batch writes lastPolledAt alone, once in 5 minutes
    let st = replies(&ctx);
    assert!(
        st["lastPolledAt"].is_string() && st["lastId"].is_null(),
        "{st}"
    );
    fs::write(ctx.p.replies(), r#"{"since": 0}"#).unwrap();
    Poller::default().poll(&ctx, &mut w, 0, &PollArgs::loop_poll(), now, &mut no_step);
    let at = now.timestamp() - 60;
    let want = [
        format!("GET /{TOPIC}/json?poll=1&since=1700000000 HTTP/1.1"),
        format!("GET /{TOPIC}/json?poll=1&since={at} HTTP/1.1"),
    ];
    assert_eq!(fake.lines(), want);
    assert_eq!(
        replies(&ctx),
        json!({"since": 0}),
        "not again within 5 minutes"
    );
    no_topic(&ctx);
}

#[test]
fn a_candidate_goes_whole_to_one_reply_step() {
    let body = [
        msg("aaa1", "hello"),
        msg("bbb1", &sealed("abcdefghij")),
        msg("ccc1", "junk"),
    ]
    .join("\n");
    let fake = Fake::body(body.as_bytes());
    let ctx = ctx("candidate", Some(&fake.base));
    let mut p = Poller::default();
    let mut w = WatchState::default();
    let now = Utc::now();
    let calls = RefCell::new(Vec::new());
    let mut step = |op: &str, w: &WatchState, args: Value| {
        calls.borrow_mut().push((op.to_string(), args));
        // the step's own, later PolledAt
        let mut back = w.clone();
        let mut c = back.poll_caches();
        c.polled_at = Some(now + TimeDelta::seconds(3));
        c.handled.add("from|the-step");
        back.set_poll_caches(&c);
        good(&back, json!({"acted": 2}))
    };
    assert_eq!(
        p.poll(&ctx, &mut w, 15, &PollArgs::loop_poll(), now, &mut step),
        2
    );
    let calls = calls.into_inner();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "reply");
    assert_eq!(
        calls[0].1,
        json!({"text": body, "maxMessages": 10, "quick": false, "timeoutSec": 8})
    );
    let c = w.poll_caches();
    assert_eq!(
        c.polled_at.map(stamp_utc),
        Some(stamp_utc(now)),
        "chatqd's wins"
    );
    assert!(c.handled.contains("from|the-step"), "the step's W taken");
    // chatqd wrote nothing of its own: the step logs and saves
    assert!(log(&ctx, "replies.log").is_empty());
    assert!(!ctx.p.replies().exists(), "lastId never moved by chatqd");
    no_topic(&ctx);
}

#[test]
fn a_failed_step_keeps_the_batch_and_backs_off() {
    let fake = Fake::body(msg("bbb1", &sealed("abcdefghij")).as_bytes());
    let ctx = ctx("step-fails", Some(&fake.base));
    let mut p = Poller::default();
    let mut w = WatchState::default();
    let t0 = Utc::now();
    let mut answer: Box<dyn Fn(&WatchState) -> Outcome> = Box::new(|_| Outcome::NoAnswer(5));
    let tries = RefCell::new(0);
    let at =
        |p: &mut Poller, w: &mut WatchState, secs: i64, answer: &dyn Fn(&WatchState) -> Outcome| {
            let mut step = |_: &str, w: &WatchState, _: Value| {
                *tries.borrow_mut() += 1;
                answer(w)
            };
            p.poll(
                &ctx,
                w,
                0,
                &PollArgs::loop_poll(),
                t0 + TimeDelta::seconds(secs),
                &mut step,
            )
        };
    assert_eq!(at(&mut p, &mut w, 0, &*answer), 0);
    assert_eq!(at(&mut p, &mut w, 30, &*answer), 0, "held a minute");
    assert_eq!(*tries.borrow(), 1);
    assert_eq!(
        fake.lines().len(),
        2,
        "fetched each pass, as PowerShell polls"
    );
    at(&mut p, &mut w, 61, &*answer);
    assert_eq!(*tries.borrow(), 2);
    at(&mut p, &mut w, 61 + 119, &*answer);
    assert_eq!(*tries.borrow(), 2, "then two minutes");
    answer = Box::new(|w| good(w, json!({"acted": 1})));
    assert_eq!(at(&mut p, &mut w, 61 + 121, &*answer), 1);
    assert_eq!(
        at(&mut p, &mut w, 61 + 122, &*answer),
        1,
        "reset by a good answer"
    );
    let said = "phone replies wait: a reply step failed - tried again in a minute or more";
    assert_eq!(log(&ctx, "watcher.log"), [said], "once in 10 minutes");
    assert!(
        !ctx.p.replies().exists(),
        "the batch kept: lastId never moved"
    );
    no_topic(&ctx);
}

/// A fake whose `n`th answer (from 0) is `bodies[n]`, the last one after.
fn fake_of(bodies: Vec<String>) -> Fake {
    let n = Arc::new(Mutex::new(0usize));
    Fake::start(move |_| {
        let mut i = n.lock().unwrap();
        let b = &bodies[(*i).min(bodies.len() - 1)];
        *i += 1;
        ok(b.as_bytes())
    })
}

#[test]
fn junk_is_still_saved_while_a_failed_step_holds() {
    let fake = fake_of(vec![
        msg("bbb1", &sealed("abcdefghij")),
        msg("aaa1", "hello"),
    ]);
    let ctx = ctx("held-junk", Some(&fake.base));
    let mut p = Poller::default();
    let mut w = WatchState::default();
    let t0 = Utc::now();
    let mut fails = |_: &str, _: &WatchState, _: Value| Outcome::NoAnswer(5);
    p.poll(&ctx, &mut w, 0, &PollArgs::loop_poll(), t0, &mut fails);
    // held for a minute: the next batch, junk only, is triaged natively
    let t1 = t0 + TimeDelta::seconds(20);
    assert_eq!(
        p.poll(&ctx, &mut w, 0, &PollArgs::loop_poll(), t1, &mut no_step),
        0
    );
    assert_eq!(fake.lines().len(), 2);
    assert_eq!(replies(&ctx)["lastId"], "aaa1");
    let lines = log(&ctx, "replies.log");
    assert!(
        lines.len() == 1 && lines[0].starts_with("reply aaa1 refused - format: "),
        "{lines:?}"
    );
    no_topic(&ctx);
}

#[test]
fn a_save_only_powershell_makes_goes_to_a_text_step() {
    // reply.hours as text 5.1 and 7 read as numbers their own ways: the
    // since read is native, either save is PowerShell's
    let fake = fake_of(vec![String::new(), msg("aaa1", "hello")]);
    let ctx = ctx("ps-only-save", Some(&fake.base));
    let mut cfg: Value =
        serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
    cfg["reply"]["hours"] = json!("0x10");
    fs::write(ctx.p.config(), cfg.to_string()).unwrap();
    let calls = RefCell::new(Vec::new());
    let mut step = |op: &str, w: &WatchState, args: Value| {
        calls.borrow_mut().push((
            op.to_string(),
            args["text"].clone(),
            w.poll_caches().saved_at,
        ));
        good(w, json!({"acted": 0}))
    };
    let mut p = Poller::default();
    let mut w = WatchState::default();
    let t0 = Utc::now();
    // an empty batch: the lastPolledAt save, ChatqReplySavedAt as it was
    p.poll(&ctx, &mut w, 0, &PollArgs::loop_poll(), t0, &mut step);
    // a junk batch: the lastId save
    p.poll(
        &ctx,
        &mut w,
        0,
        &PollArgs::loop_poll(),
        t0 + TimeDelta::seconds(20),
        &mut step,
    );
    let calls = calls.into_inner();
    assert_eq!(fake.lines().len(), 2, "{:?}", fake.seen());
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(
        calls.iter().all(|c| c.0 == "reply" && c.2.is_none()),
        "{calls:?}"
    );
    assert_eq!(calls[0].1, "");
    assert_eq!(calls[1].1, msg("aaa1", "hello"));
    assert!(!ctx.p.replies().exists(), "chatqd wrote nothing");
    assert!(
        log(&ctx, "replies.log").is_empty(),
        "the step logs the junk"
    );
    let said = log(&ctx, "watcher.log");
    assert_eq!(said.len(), 1, "said once: {said:?}");
    assert!(said[0].ends_with(" - PowerShell steps read the phone's replies"));
    no_topic(&ctx);
}

#[test]
fn a_failed_fetch_is_logged_once_in_ten_minutes() {
    for (status, why) in [
        ("500 Internal Server Error", "the server answered 500"),
        ("429 Too Many Requests", "the server answered 429"),
    ] {
        let fake = Fake::start(move |_| answer(status, "", b"{\"error\":\"x\"}"));
        let ctx = ctx("fetch-fails", Some(&fake.base));
        let mut p = Poller::default();
        let mut w = WatchState::default();
        let t0 = Utc::now();
        for s in [0, 60, 601] {
            p.poll(
                &ctx,
                &mut w,
                0,
                &PollArgs::loop_poll(),
                t0 + TimeDelta::seconds(s),
                &mut no_step,
            );
        }
        let line = format!("poll failed: {why}");
        assert_eq!(log(&ctx, "replies.log"), [line.clone(), line]);
        assert_eq!(fake.lines().len(), 3);
        assert!(!ctx.p.replies().exists(), "nothing saved");
        no_topic(&ctx);
    }
}

#[test]
fn a_slow_server_times_out_at_8_s() {
    let fake = Fake::start(|_| {
        thread::sleep(Duration::from_secs(10));
        ok(b"")
    });
    let ctx = ctx("slow", Some(&fake.base));
    let t = std::time::Instant::now();
    Poller::default().poll(
        &ctx,
        &mut WatchState::default(),
        0,
        &PollArgs::loop_poll(),
        Utc::now(),
        &mut no_step,
    );
    let s = t.elapsed().as_secs_f64();
    assert!((7.5..9.5).contains(&s), "{s} s");
    assert_eq!(
        log(&ctx, "replies.log"),
        ["poll failed: the request timed out"]
    );
    no_topic(&ctx);
}

/// A run's tick: two messages, 5 s, quick, inside the run's job.
fn tick_args() -> PollArgs {
    PollArgs {
        max_messages: 2,
        timeout: Duration::from_secs(5),
        quick: true,
        alert_job: Some("#7".into()),
    }
}

#[test]
fn the_loops_args_are_the_defaults_of_the_reply_poll() {
    let a = PollArgs::loop_poll();
    assert_eq!(a.max_messages, 10);
    assert_eq!(a.timeout, http::TIMEOUT);
    assert!(!a.quick);
    assert_eq!(a.alert_job, None);
}

#[test]
fn a_tick_asks_the_reply_step_for_its_own_args() {
    let body = msg("bbb1", &sealed("abcdefghij"));
    let fake = Fake::body(body.as_bytes());
    let ctx = ctx("tick-args", Some(&fake.base));
    let mut w = WatchState::default();
    let calls = RefCell::new(Vec::new());
    let mut step = |op: &str, w: &WatchState, args: Value| {
        calls.borrow_mut().push((op.to_string(), args));
        good(w, json!({"acted": 1}))
    };
    let mut p = Poller::default();
    let polled = p.poll(&ctx, &mut w, 5, &tick_args(), Utc::now(), &mut step);
    assert_eq!(polled, 1);
    let calls = calls.into_inner();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, "reply");
    assert_eq!(
        calls[0].1,
        json!({"text": body, "maxMessages": 2, "quick": true, "timeoutSec": 5})
    );
    no_topic(&ctx);
}

#[test]
fn a_ps_only_fetch_step_takes_the_ticks_args_too() {
    // replies.json in a shape only PowerShell reads: the step fetches itself
    let fake = Fake::body(b"");
    let ctx = ctx("tick-ps-only", Some(&fake.base));
    fs::write(ctx.p.replies(), r#"[{"lastId": "x"}, {"lastId": "y"}]"#).unwrap();
    let calls = RefCell::new(Vec::new());
    let mut step = |op: &str, w: &WatchState, args: Value| {
        calls.borrow_mut().push((op.to_string(), args));
        good(w, json!({"acted": 0}))
    };
    let mut w = WatchState::default();
    Poller::default().poll(&ctx, &mut w, 5, &tick_args(), Utc::now(), &mut step);
    assert_eq!(
        calls.into_inner(),
        [(
            "reply".to_string(),
            json!({"fetch": true, "maxMessages": 2, "quick": true, "timeoutSec": 5})
        )]
    );
    assert!(fake.lines().is_empty(), "the step fetches");
    no_topic(&ctx);
}

#[test]
fn the_fetch_takes_the_args_deadline() {
    let fake = Fake::start(|_| {
        thread::sleep(Duration::from_secs(4));
        ok(b"")
    });
    let ctx = ctx("tick-slow", Some(&fake.base));
    let args = PollArgs {
        timeout: Duration::from_secs(1),
        ..tick_args()
    };
    let t = std::time::Instant::now();
    Poller::default().poll(
        &ctx,
        &mut WatchState::default(),
        0,
        &args,
        Utc::now(),
        &mut no_step,
    );
    let s = t.elapsed().as_secs_f64();
    assert!((0.8..3.0).contains(&s), "{s} s");
    assert_eq!(
        log(&ctx, "replies.log"),
        ["poll failed: the request timed out"]
    );
    no_topic(&ctx);
}

#[test]
fn redirects_are_followed_five_times() {
    // every answer sends the poll on, the topic in the Location
    let fake = Fake::start(|head| {
        let n: u32 = head
            .split_once("hop=")
            .and_then(|(_, r)| r.split(' ').next()?.parse().ok())
            .unwrap_or(0);
        if n == 3 {
            return ok(msg("aaa1", "x").as_bytes());
        }
        let to = format!("Location: /{TOPIC}/json?hop={}\r\n", n + 1);
        answer("302 Found", &to, b"")
    });
    let ctx = ctx("redirects", Some(&fake.base));
    Poller::default().poll(
        &ctx,
        &mut WatchState::default(),
        0,
        &PollArgs::loop_poll(),
        Utc::now(),
        &mut no_step,
    );
    assert_eq!(fake.lines().len(), 4);
    assert_eq!(log(&ctx, "replies.log").len(), 1, "followed to the answer");
    no_topic(&ctx);
    let fake = Fake::start(|_| answer("302 Found", &format!("Location: /{TOPIC}/json\r\n"), b""));
    let ctx = self::ctx("redirects-loop", Some(&fake.base));
    Poller::default().poll(
        &ctx,
        &mut WatchState::default(),
        0,
        &PollArgs::loop_poll(),
        Utc::now(),
        &mut no_step,
    );
    assert_eq!(
        log(&ctx, "replies.log"),
        ["poll failed: too many redirects"]
    );
    assert_eq!(fake.lines().len(), 6, "the first and 5 more");
    no_topic(&ctx);
}

#[test]
fn five_hundred_junk_lines_make_one_line_and_one_save() {
    let body: Vec<String> = (0..500).map(|n| msg(&format!("j{n}"), "flood")).collect();
    let fake = Fake::body(body.join("\n").as_bytes());
    let ctx = ctx("flood", Some(&fake.base));
    let mut w = WatchState::default();
    Poller::default().poll(
        &ctx,
        &mut w,
        0,
        &PollArgs::loop_poll(),
        Utc::now(),
        &mut no_step,
    );
    assert_eq!(log(&ctx, "replies.log").len(), 1);
    assert_eq!(w.poll_caches().junk_log["format"].count, 499);
    assert_eq!(replies(&ctx)["lastId"], "j499");
    assert_eq!(w.poll_caches().handled.tags().len(), 500);
    no_topic(&ctx);
}

#[test]
fn bad_utf8_is_read_with_replacements() {
    let mut body = msg("aaa1", "MARK").into_bytes();
    let at = body.windows(4).position(|x| x == b"MARK").unwrap();
    body.splice(at..at + 4, [0xff, 0xfe, b'x']);
    let fake = Fake::body(&body);
    let ctx = ctx("utf8", Some(&fake.base));
    Poller::default().poll(
        &ctx,
        &mut WatchState::default(),
        0,
        &PollArgs::loop_poll(),
        Utc::now(),
        &mut no_step,
    );
    let lines = log(&ctx, "replies.log");
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].starts_with("reply aaa1 refused - format: "),
        "{lines:?}"
    );
    no_topic(&ctx);
}

#[test]
fn a_failed_save_is_logged_and_marks_nothing() {
    let fake = Fake::body(msg("aaa1", "hello").as_bytes());
    let ctx = ctx("save-fails", Some(&fake.base));
    let _held = try_lock(&ctx.p.replies_lock()).unwrap();
    let mut w = WatchState::default();
    Poller::default().poll(
        &ctx,
        &mut w,
        0,
        &PollArgs::loop_poll(),
        Utc::now(),
        &mut no_step,
    );
    let lines = log(&ctx, "replies.log");
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("reply aaa1 refused - "));
    assert_eq!(
        lines[1],
        "could not save where polling got to: data/replies.lock is held by another process"
    );
    let c = w.poll_caches();
    assert!(c.handled.tags().is_empty() && c.saved_at.is_none());
    no_topic(&ctx);
}

#[test]
fn a_state_only_powershell_reads_goes_to_a_fetch_step() {
    let fake = Fake::body(b"");
    let ctx = ctx("ps-only", Some(&fake.base));
    fs::write(ctx.p.replies(), r#"[{"lastId": "x"}, {"lastId": "y"}]"#).unwrap();
    let calls = RefCell::new(Vec::new());
    let mut step = |op: &str, w: &WatchState, args: Value| {
        calls.borrow_mut().push((op.to_string(), args));
        good(w, json!({"acted": 0}))
    };
    let mut p = Poller::default();
    let mut w = WatchState::default();
    let t0 = Utc::now();
    p.poll(&ctx, &mut w, 0, &PollArgs::loop_poll(), t0, &mut step);
    p.poll(
        &ctx,
        &mut w,
        0,
        &PollArgs::loop_poll(),
        t0 + TimeDelta::seconds(20),
        &mut step,
    );
    let want = json!({"fetch": true, "maxMessages": 10, "quick": false, "timeoutSec": 8});
    assert_eq!(
        calls.into_inner(),
        [
            ("reply".to_string(), want.clone()),
            ("reply".to_string(), want)
        ]
    );
    assert!(fake.lines().is_empty(), "the step fetches");
    let said = log(&ctx, "watcher.log");
    assert_eq!(said.len(), 1, "said once: {said:?}");
    assert!(said[0].ends_with(" - PowerShell steps read the phone's replies"));
    no_topic(&ctx);
}

#[test]
fn a_state_that_does_not_read_is_a_poll_error() {
    let fake = Fake::body(b"");
    let ctx = ctx("unreadable", Some(&fake.base));
    fs::write(ctx.p.replies(), "{").unwrap();
    let mut w = WatchState::default();
    Poller::default().poll(
        &ctx,
        &mut w,
        0,
        &PollArgs::loop_poll(),
        Utc::now(),
        &mut no_step,
    );
    let lines = log(&ctx, "replies.log");
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].starts_with("poll error: data/replies.json could not be read: "),
        "{lines:?}"
    );
    assert!(fake.lines().is_empty());
    assert!(
        w.poll_caches().polled_at.is_some(),
        "after PolledAt, as PowerShell's catch"
    );
    no_topic(&ctx);
}

#[test]
fn replies_off_or_a_key_that_will_not_open_polls_nothing() {
    let fake = Fake::body(b"");
    for (name, cfg) in [
        (
            "off",
            json!({"reply": {"on": false, "topic": {"value": TOPIC, "protected": false}}}),
        ),
        (
            "no-key",
            json!({"reply": {"on": true, "topic": {"value": TOPIC, "protected": false},
                                    "key": {"value": "AQID", "protected": true}}}),
        ),
    ] {
        let ctx = ctx(name, Some(&fake.base));
        fs::write(ctx.p.config(), cfg.to_string()).unwrap();
        let mut w = WatchState::default();
        Poller::default().poll(
            &ctx,
            &mut w,
            0,
            &PollArgs::loop_poll(),
            Utc::now(),
            &mut no_step,
        );
        assert!(w.poll_caches().polled_at.is_none(), "{name}");
    }
    assert!(fake.lines().is_empty());
}

#[test]
fn the_ntfy_base_seam_stands_in_for_the_default_server_only() {
    let seam = Fake::body(b"");
    let named = Fake::body(b"");
    let mut ctx = ctx("seam", None);
    ctx.seams.ntfy_base = Some(seam.base.clone());
    let t0 = Utc::now();
    Poller::default().poll(
        &ctx,
        &mut WatchState::default(),
        0,
        &PollArgs::loop_poll(),
        t0,
        &mut no_step,
    );
    assert_eq!(seam.lines().len(), 1, "no server named: the seam's");
    let cfg = json!({"reply": {"on": true, "server": format!("{}/", named.base),
        "topic": {"value": TOPIC, "protected": false}, "key": {"value": KEY, "protected": false}}});
    fs::write(ctx.p.config(), cfg.to_string()).unwrap();
    Poller::default().poll(
        &ctx,
        &mut WatchState::default(),
        0,
        &PollArgs::loop_poll(),
        t0,
        &mut no_step,
    );
    assert_eq!(seam.lines().len(), 1);
    assert_eq!(named.lines().len(), 1, "config's server, its / trimmed");
    assert!(named.lines()[0].starts_with(&format!("GET /{TOPIC}/json?")));
    no_topic(&ctx);
}

const RELAY: &str = "https://relay.example";
const K1: &str = "keep0000000000000000000000000001";
const K2: &str = "keep0000000000000000000000000002";

type Got = Result<String, Fail>;

thread_local! {
    /// The relay's answer, ntfy's, and the URLs asked for: a [Fetch] is a
    /// plain fn, and the relay's address has to be https.
    static RELAYED: RefCell<(Got, Got, Vec<String>)> =
        const { RefCell::new((Ok(String::new()), Ok(String::new()), Vec::new())) };
}

fn relayed(url: &str, _: Duration) -> Result<String, Fail> {
    RELAYED.with_borrow_mut(|r| {
        r.2.push(url.to_string());
        if url.starts_with(RELAY) {
            r.0.clone()
        } else {
            r.1.clone()
        }
    })
}

/// The URLs asked for since the last call.
fn asked() -> Vec<String> {
    RELAYED.with_borrow_mut(|r| std::mem::take(&mut r.2))
}

fn relay_ctx(name: &str) -> Ctx {
    let ctx = ctx(name, None);
    let cfg = json!({"reply": {"on": true, "relay": RELAY,
        "topic": {"value": TOPIC, "protected": false}, "key": {"value": KEY, "protected": false}}});
    fs::write(ctx.p.config(), cfg.to_string()).unwrap();
    ctx
}

#[test]
fn the_relays_messages_are_asked_for_too_and_never_move_last_id() {
    let ctx = relay_ctx("relay");
    let up = |id: &str| format!("{RELAY}/{TOPIC}/up?since={id}");
    let mut p = Poller::with_fetch(relayed);
    let mut w = WatchState::default();
    let t0 = Utc::now();
    let at = |s| t0 + TimeDelta::seconds(s);
    let args = PollArgs::loop_poll();
    // junk from both: lastId is ntfy's, and the relay is asked on from its own
    RELAYED.with_borrow_mut(|r| {
        r.0 = Ok(msg(K1, "junk") + "\n");
        r.1 = Ok(msg("aaa1", "junk"));
    });
    p.poll(&ctx, &mut w, 0, &args, t0, &mut no_step);
    assert_eq!(asked()[0], up(""));
    assert_eq!(replies(&ctx)["lastId"], "aaa1");
    // the relay's alone: lastId stays
    RELAYED.with_borrow_mut(|r| {
        r.0 = Ok(msg(K2, "junk") + "\n");
        r.1 = Ok(String::new());
    });
    p.poll(&ctx, &mut w, 0, &args, at(20), &mut no_step);
    assert_eq!(asked()[0], up(K1));
    assert_eq!(replies(&ctx)["lastId"], "aaa1");
    // ntfy down: the relay's message still goes to a step, and one the step
    // did not record is asked for again
    let k3 = "keep0000000000000000000000000003";
    RELAYED.with_borrow_mut(|r| {
        r.0 = Ok(msg(k3, &sealed("abcdefghij")) + "\n");
        r.1 = Err(Fail::Status(429));
    });
    let texts = RefCell::new(Vec::new());
    p.poll(
        &ctx,
        &mut w,
        0,
        &args,
        at(40),
        &mut |_: &str, w: &WatchState, a: Value| {
            texts
                .borrow_mut()
                .push(a["text"].as_str().unwrap().to_string());
            good(w, json!({"acted": 0}))
        },
    );
    assert_eq!(asked()[0], up(K2));
    assert!(texts.borrow()[0].contains(k3), "{texts:?}");
    let n = p.poll(
        &ctx,
        &mut w,
        0,
        &args,
        at(60),
        &mut |_: &str, w: &WatchState, _: Value| {
            let mut w = w.clone();
            let mut c = w.poll_caches();
            c.handled.add(&format!("{TOPIC}|{k3}"));
            w.set_poll_caches(&c);
            good(&w, json!({"acted": 1}))
        },
    );
    assert_eq!((n, asked()[0].clone()), (1, up(K2)));
    RELAYED.with_borrow_mut(|r| r.0 = Ok(String::new()));
    p.poll(&ctx, &mut w, 0, &args, at(80), &mut no_step);
    assert_eq!(asked()[0], up(k3));
    no_topic(&ctx);
}

#[test]
fn a_relay_that_fails_is_left_alone_for_a_while_and_ntfy_still_asked() {
    for (fail, rest, said) in [(Fail::Status(404), 600, 0), (Fail::Timeout, 60, 1)] {
        let ctx = relay_ctx(&format!("relay-fail-{rest}"));
        let mut p = Poller::with_fetch(relayed);
        let mut w = WatchState::default();
        let t0 = Utc::now();
        RELAYED.with_borrow_mut(|r| {
            r.0 = Err(fail);
            r.1 = Ok(msg("aaa1", "junk"));
        });
        let mut both = |s| {
            let now = t0 + TimeDelta::seconds(s);
            p.poll(&ctx, &mut w, 0, &PollArgs::loop_poll(), now, &mut no_step);
            asked().len()
        };
        assert_eq!((both(0), both(rest - 1), both(rest)), (2, 1, 2), "{fail:?}");
        assert_eq!(replies(&ctx)["lastId"], "aaa1");
        let lines = log(&ctx, "replies.log");
        let relay = lines.iter().filter(|l| l.contains("the relay")).count();
        assert_eq!(relay, said, "{lines:?}");
        no_topic(&ctx);
    }
}

#[test]
fn a_proxy_asking_for_credentials_is_said_once() {
    let ctx = ctx("proxy-auth", None);
    let mut p = Poller::with_fetch(|_, _| Err(Fail::ProxyAuth));
    let mut w = WatchState::default();
    let t0 = Utc::now();
    for s in [0, 20, 700] {
        p.poll(
            &ctx,
            &mut w,
            0,
            &PollArgs::loop_poll(),
            t0 + TimeDelta::seconds(s),
            &mut no_step,
        );
    }
    let d = fs::read_to_string(ctx.p.log_dir().join("chatqd.log")).unwrap();
    assert_eq!(d.matches("proxy needs authentication").count(), 1, "{d}");
    let line = "poll failed: proxy needs authentication";
    assert_eq!(log(&ctx, "replies.log"), [line, line]);
    no_topic(&ctx);
}

#[test]
fn a_connect_the_system_refuses_is_left_to_the_ps_watcher() {
    let ctx = ctx("forbidden", None);
    let mut seams = Seams::default();
    seams.connect_forbidden = true;
    let mut p = Poller::new(&seams);
    let mut w = WatchState::default();
    let before = Utc::now() - TimeDelta::seconds(30);
    let mut c = w.poll_caches();
    c.polled_at = Some(before);
    w.set_poll_caches(&c);
    assert!(!p.forbidden());
    assert_eq!(
        p.poll(
            &ctx,
            &mut w,
            15,
            &PollArgs::loop_poll(),
            Utc::now(),
            &mut no_step
        ),
        0
    );
    assert!(p.forbidden());
    assert_eq!(log(&ctx, "watcher.log"), [FORBIDDEN_LINE]);
    assert!(log(&ctx, "replies.log").is_empty(), "no poll failed: line");
    // the PS watcher's first poll is not held back by this one
    let c = w.poll_caches();
    assert_eq!(c.polled_at.map(stamp_utc), Some(stamp_utc(before)));
    assert!(!ctx.p.replies().exists(), "nothing saved");
    no_topic(&ctx);
}

/// What a poll asked for: the steps' args, and each act with the `lastId`
/// replies.json held as it came.
struct Rec {
    path: std::path::PathBuf,
    steps: Vec<Value>,
    seen: Vec<WatchState>,
    acts: Vec<(String, String)>,
    fail: bool,
}

impl Rec {
    fn new(ctx: &Ctx) -> Rec {
        Rec {
            path: ctx.p.replies(),
            steps: Vec::new(),
            seen: Vec::new(),
            acts: Vec::new(),
            fail: false,
        }
    }

    fn names(&self) -> Vec<&str> {
        self.acts.iter().map(|a| a.0.as_str()).collect()
    }
}

impl Effects for Rec {
    fn step(&mut self, op: &str, w: &WatchState, args: Value) -> Outcome {
        assert_eq!(op, "reply");
        self.steps.push(args);
        self.seen.push(w.clone());
        if self.fail {
            Outcome::NoAnswer(5)
        } else {
            good(w, json!({"acted": 1}))
        }
    }

    fn act(&mut self, _: &mut WatchState, reply: &Reply) -> Result<(), String> {
        let what = match reply {
            Reply::Refused(say) => format!("refused: {say}"),
            Reply::Act(t) => t.name.clone(),
        };
        let st: Value = serde_json::from_str(&fs::read_to_string(&self.path).unwrap()).unwrap();
        self.acts
            .push((what, st["lastId"].as_str().unwrap_or("").to_string()));
        Ok(())
    }
}

const AID: &str = "abcdefghij";

/// replies.json with the one alert [AID], live for an hour, `more` over it.
fn alerts(ctx: &Ctx, more: Value) {
    let now = Utc::now();
    let mut e = json!({"at": stamp_utc(now), "expires": stamp_utc(now + TimeDelta::hours(1)),
        "event": "done", "uses": 0, "sessionId": "s-1", "provider": "claude",
        "title": "Fix the build"});
    for (k, v) in more.as_object().into_iter().flatten() {
        e[k] = v.clone();
    }
    fs::write(ctx.p.replies(), json!({"alerts": {AID: e}}).to_string()).unwrap();
}

/// A ctx whose ntfy answers `lines`, with the alert [AID].
fn walk_ctx(name: &str, lines: &[String]) -> (Fake, Ctx) {
    let fake = Fake::body(lines.join("\n").as_bytes());
    let ctx = ctx(name, Some(&fake.base));
    alerts(&ctx, json!({}));
    (fake, ctx)
}

fn ping(nonce: &str) -> String {
    reply(AID, "ping", nonce, json!({}))
}

fn walk(ctx: &Ctx, w: &mut WatchState, args: &PollArgs, rec: &mut Rec) -> u32 {
    Poller::default().poll(ctx, w, 0, args, Utc::now(), rec)
}

fn handled(w: &WatchState, id: &str) -> bool {
    w.poll_caches().handled.contains(&format!("{TOPIC}|{id}"))
}

#[test]
fn junk_then_a_ping_is_all_chatqds() {
    let (_f, ctx) = walk_ctx(
        "walk-junk-ping",
        &[msg("aaa1", "hello"), msg("bbb1", &ping("n1"))],
    );
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 1);
    assert!(rec.steps.is_empty());
    assert_eq!(
        rec.acts,
        [("ping".to_string(), "bbb1".to_string())],
        "saved first"
    );
    let lines = log(&ctx, "replies.log");
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("reply aaa1 refused - format: "));
    assert_eq!(lines[1], "reply bbb1 to done: ping");
    assert!(handled(&w, "aaa1") && handled(&w, "bbb1") && w.reply_seen("N1"));
    assert_eq!(replies(&ctx)["alerts"][AID]["uses"], 1);
    no_topic(&ctx);
}

#[test]
fn a_prompt_after_a_ping_goes_to_the_step_alone() {
    let prompt = msg("bbb1", &sealed(AID));
    let (_f, ctx) = walk_ctx(
        "walk-ping-prompt",
        &[msg("aaa1", &ping("n1")), prompt.clone()],
    );
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 2);
    assert_eq!(rec.names(), ["ping"]);
    let want = json!({"text": prompt, "maxMessages": 9, "quick": false, "timeoutSec": 8});
    assert_eq!(rec.steps, [want]);
    assert!(handled(&rec.seen[0], "aaa1") && rec.seen[0].reply_seen("n1"));
    assert_eq!(replies(&ctx)["lastId"], "aaa1", "not past the prompt");
    no_topic(&ctx);
}

#[test]
fn what_stands_before_a_handed_over_message_goes_with_it() {
    for (name, lines) in [
        (
            "walk-junk-prompt",
            [msg("aaa1", "hello"), msg("bbb1", &sealed(AID))],
        ),
        (
            "walk-prompt-ping",
            [msg("aaa1", &sealed(AID)), msg("bbb1", &ping("n1"))],
        ),
    ] {
        let (_f, ctx) = walk_ctx(name, &lines);
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 1);
        assert!(rec.acts.is_empty(), "{name}");
        assert_eq!(rec.steps.len(), 1);
        assert_eq!(rec.steps[0]["text"], lines.join("\n"), "{name}");
        assert_eq!(rec.steps[0]["maxMessages"], 10);
        assert!(log(&ctx, "replies.log").is_empty(), "the step's to log");
        assert!(replies(&ctx)["lastId"].is_null(), "{name}");
        assert!(w.poll_caches().handled.tags().is_empty());
        no_topic(&ctx);
    }
}

#[test]
fn a_replay_is_dropped_silently_and_counts() {
    let one = ping("n1");
    let (_f, ctx) = walk_ctx("walk-replay", &[msg("aaa1", &one), msg("bbb1", &one)]);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 2);
    assert_eq!(rec.names(), ["ping"]);
    assert_eq!(log(&ctx, "replies.log"), ["reply aaa1 to done: ping"]);
    assert_eq!(replies(&ctx)["lastId"], "bbb1");
    assert!(handled(&w, "bbb1"));
    // a chatqd that has not seen it: the file has, and says so in the log
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert!(rec.acts.is_empty());
    assert_eq!(
        log(&ctx, "replies.log")[1],
        "reply aaa1 refused - seen before"
    );
    no_topic(&ctx);
}

#[test]
fn the_rest_past_max_messages_waits() {
    let lines = [
        msg("aaa1", &ping("n1")),
        msg("bbb1", &ping("n2")),
        msg("ccc1", "hello"),
        msg("ddd1", &ping("n3")),
    ];
    let (_f, ctx) = walk_ctx("walk-max", &lines);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    assert_eq!(walk(&ctx, &mut w, &tick_args(), &mut rec), 2);
    assert_eq!(rec.names(), ["ping", "ping"]);
    assert_eq!(
        replies(&ctx)["lastId"],
        "ccc1",
        "the junk before it, not it"
    );
    assert!(handled(&w, "ccc1") && !handled(&w, "ddd1"));
    no_topic(&ctx);
}

#[test]
fn a_reply_whose_save_is_locked_out_is_not_acted_on() {
    let (_f, ctx) = walk_ctx(
        "walk-locked",
        &[msg("aaa1", &ping("n1")), msg("bbb1", &ping("n2"))],
    );
    let _held = try_lock(&ctx.p.replies_lock()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 0);
    assert!(rec.acts.is_empty() && rec.steps.is_empty());
    assert_eq!(
        log(&ctx, "replies.log"),
        [
            "reply aaa1 not acted on - the reply state could not be saved: \
          data/replies.lock is held by another process"
        ]
    );
    assert!(!handled(&w, "aaa1") && !w.reply_seen("n1"));
    no_topic(&ctx);
}

#[test]
fn a_save_only_powershell_makes_hands_the_ping_over() {
    let line = msg("aaa1", &ping("n1"));
    let (_f, ctx) = walk_ctx("walk-ps-only", std::slice::from_ref(&line));
    let mut cfg: Value =
        serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
    cfg["reply"]["hours"] = json!("0x10");
    fs::write(ctx.p.config(), cfg.to_string()).unwrap();
    let before = fs::read_to_string(ctx.p.replies()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 1);
    assert!(rec.acts.is_empty());
    assert_eq!(rec.steps[0]["text"], line);
    assert_eq!(fs::read_to_string(ctx.p.replies()).unwrap(), before);
    assert!(!w.reply_seen("n1") && !handled(&w, "aaa1"));
    no_topic(&ctx);
}

#[test]
fn a_step_that_fails_keeps_the_rest_and_the_ping_is_not_repeated() {
    let lines = [msg("aaa1", &ping("n1")), msg("bbb1", &sealed(AID))];
    let (_f, ctx) = walk_ctx("walk-step-fails", &lines);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    rec.fail = true;
    let mut p = Poller::default();
    let t0 = Utc::now();
    let args = PollArgs::loop_poll();
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, t0, &mut rec), 1);
    assert_eq!(replies(&ctx)["lastId"], "aaa1");
    // held: the ping is passed over, the prompt waits
    let at = |s| t0 + TimeDelta::seconds(s);
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, at(30), &mut rec), 0);
    assert_eq!(rec.steps.len(), 1);
    rec.fail = false;
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, at(61), &mut rec), 1);
    assert_eq!(rec.names(), ["ping"], "once");
    assert!(handled(&rec.seen[1], "aaa1"), "the step passes it over too");
    assert_eq!(replies(&ctx)["alerts"][AID]["uses"], 1);
    no_topic(&ctx);
}

#[test]
fn a_reply_the_relay_kept_never_moves_last_id() {
    let ctx = relay_ctx("walk-kept");
    alerts(&ctx, json!({}));
    let mut st = replies(&ctx);
    st["lastId"] = json!("aaa0");
    fs::write(ctx.p.replies(), st.to_string()).unwrap();
    RELAYED.with_borrow_mut(|r| {
        r.0 = Ok(msg(K1, &ping("n1")) + "\n");
        r.1 = Ok(String::new());
    });
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    let mut p = Poller::with_fetch(relayed);
    let got = p.poll(
        &ctx,
        &mut w,
        0,
        &PollArgs::loop_poll(),
        Utc::now(),
        &mut rec,
    );
    assert_eq!((got, rec.names()), (1, vec!["ping"]));
    assert_eq!(replies(&ctx)["lastId"], "aaa0");
    assert!(handled(&w, K1));
    asked();
    no_topic(&ctx);
}

#[test]
fn a_refusal_and_an_unknown_act_are_chatqds_too() {
    let lines = [
        msg("aaa1", &reply("zzzzzzzzzz", "prompt", "", json!({}))),
        msg("bbb1", &reply(AID, "dance", "n2", json!({}))),
    ];
    let (_f, ctx) = walk_ctx("walk-refused", &lines);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 2);
    assert!(rec.steps.is_empty());
    let said = "refused: a reply came in that could not be read - nothing done";
    assert_eq!(rec.names(), [said]);
    assert_eq!(
        log(&ctx, "replies.log"),
        [
            "reply aaa1 refused - no nonce",
            "reply bbb1 to done: dance",
            "unknown act - ignored"
        ]
    );
    no_topic(&ctx);
}

/// A [Live] over `ctx`, its alerts captured: Join's pushes are
/// `join-<n>.json` in the folder returned.
fn captured(ctx: &mut Ctx) -> std::path::PathBuf {
    let dir = Path::new(&ctx.args.root).join("capture");
    fs::create_dir_all(&dir).unwrap();
    ctx.seams.alert_capture = Some(Capture::new(dir.clone()));
    let mut cfg: Value =
        serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
    cfg["join"] = json!({"apiKey": {"value": "k1", "protected": false}, "device": "d1"});
    cfg["ask"] = json!({"on": true});
    fs::write(ctx.p.config(), cfg.to_string()).unwrap();
    dir
}

/// `%XX` decoded, to read a push's words out of its URL.
fn unescape(s: &str) -> String {
    let mut out = Vec::new();
    let mut i = 0;
    let b = s.as_bytes();
    while i < b.len() {
        let hex = s.get(i + 1..i + 3);
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(x) if b[i] == b'%' => {
                out.push(x);
                i += 3;
            }
            _ => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// One act run by a [Live]: `body` polled once over `ctx` as it stands.
/// Gives the `-> ` line's words and the push's URL.
fn acted(ctx: &Ctx, dir: &Path, w: &mut WatchState) -> (String, String) {
    // Join's alone: a loud push records its toast too
    let pushes = || {
        let all = fs::read_dir(dir).unwrap().flatten();
        all.filter(|e| e.file_name().to_string_lossy().starts_with("join-"))
            .count()
    };
    let before = pushes();
    let mut live = Live::new(ctx);
    assert_eq!(live.poll(w, 0, &PollArgs::loop_poll()), 1);
    assert_eq!(pushes(), before + 1, "one push");
    let push = fs::read_to_string(dir.join(format!("join-{}.json", before + 1))).unwrap();
    let push: Value = serde_json::from_str(&push).unwrap();
    let url = unescape(push["url"].as_str().unwrap());
    let lines = log(ctx, "replies.log");
    let said = lines.last().unwrap().strip_prefix("-> ");
    let said = said.unwrap_or_else(|| panic!("{lines:?}")).to_string();
    assert!(url.contains(&said), "{url}");
    no_topic(ctx);
    (said, url)
}

fn act_ctx(name: &str, message: &str, entry: Value) -> (Fake, Ctx, std::path::PathBuf) {
    let fake = Fake::body(msg("aaa1", message).as_bytes());
    let mut ctx = ctx(name, Some(&fake.base));
    alerts(&ctx, entry);
    let dir = captured(&mut ctx);
    (fake, ctx, dir)
}

const JOB: &str = "20261015-100000-ab12";

/// The alert's job in the queue, and its entry's fields.
fn job(ctx: &Ctx, state: &str) {
    fs::create_dir_all(ctx.p.queue_dir()).unwrap();
    let j = json!({"id": JOB, "seq": 4, "state": state, "kind": "prompt", "provider": "claude",
        "title": "Fix the build", "sessionId": "s-1", "createdAt": "2026-10-15T10:30:00.0000000Z",
        "attempts": 1, "endedAt": null, "runId": "run-1", "history": []});
    fs::write(ctx.p.queue_dir().join(format!("{JOB}.json")), j.to_string()).unwrap();
}

fn job_of(ctx: &Ctx) -> Value {
    let text = fs::read_to_string(ctx.p.queue_dir().join(format!("{JOB}.json"))).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn job_entry() -> Value {
    json!({"jobId": JOB, "seq": 4})
}

#[test]
fn a_ping_is_answered_with_a_push() {
    let (_f, ctx, dir) = act_ctx("act-ping", &ping("n1"), json!({}));
    let mut w = WatchState::default();
    let (said, _) = acted(&ctx, &dir, &mut w);
    let machine = chatq_core::permit::Where::from_os().machine;
    assert!(
        said.starts_with(&format!("reply reached {machine} after ")),
        "{said}"
    );
}

#[test]
fn a_refusal_is_pushed_with_no_link() {
    let gone = json!({"expires": "2020-01-01T00:00:00.0000000Z"});
    let (_f, ctx, dir) = act_ctx("act-expired", &ping("n1"), gone);
    let mut live = Live::new(&ctx);
    live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll());
    let push = unescape(&fs::read_to_string(dir.join("join-1.json")).unwrap());
    assert!(
        push.contains("that alert expired - reply to a newer one"),
        "{push}"
    );
    assert_eq!(log(&ctx, "replies.log"), ["reply aaa1 refused - expired"]);
    // the expired one is pruned by the save, and no new one is made
    let left = replies(&ctx)["alerts"].as_object().map_or(0, |a| a.len());
    assert_eq!(left, 0, "no new link");
    no_topic(&ctx);
}

#[test]
fn skip_finishes_a_queued_job() {
    let (_f, ctx, dir) = act_ctx(
        "act-skip",
        &reply(AID, "skip", "n1", json!({})),
        job_entry(),
    );
    job(&ctx, "queued");
    let (said, _) = acted(&ctx, &dir, &mut WatchState::default());
    assert_eq!(said, "#4 skipped");
    assert_eq!(job_of(&ctx)["state"], "skipped");
    assert_eq!(job_of(&ctx)["result"]["reason"], "skipped from the phone");
}

#[test]
fn stop_asks_the_run_to_stop() {
    let (_f, ctx, dir) = act_ctx(
        "act-stop",
        &reply(AID, "stop", "n1", json!({})),
        job_entry(),
    );
    job(&ctx, "running");
    let (said, _) = acted(&ctx, &dir, &mut WatchState::default());
    assert_eq!(said, "#4 stopping");
    let cancel = ctx.p.queue_dir().join(format!("{JOB}.cancel"));
    assert_eq!(fs::read_to_string(cancel).unwrap().trim(), "cancel");
}

#[test]
fn skip_of_a_job_that_moved_or_a_chat_of_your_own_does_nothing() {
    let skip = reply(AID, "skip", "n1", json!({}));
    let moved = json!({"jobId": JOB, "seq": 4, "mark": "1|needs-input|"});
    let (_f, ctx, dir) = act_ctx("act-moved", &skip, moved);
    job(&ctx, "done");
    let (said, _) = acted(&ctx, &dir, &mut WatchState::default());
    assert_eq!(
        said,
        "#4 is done now, not as that alert saw it - nothing to skip"
    );
    let (_f, ctx, dir) = act_ctx("act-live", &skip, json!({"live": true}));
    let (said, _) = acted(&ctx, &dir, &mut WatchState::default());
    assert!(
        said.starts_with("that chat is one you run yourself"),
        "{said}"
    );
}

#[test]
fn a_wake_writes_the_file_once_in_two_minutes() {
    let lines = [
        msg("aaa1", &reply(AID, "wake", "n1", json!({}))),
        msg("bbb1", &reply(AID, "wake", "n2", json!({}))),
    ];
    let fake = Fake::body(lines.join("\n").as_bytes());
    let mut ctx = ctx("act-wake", Some(&fake.base));
    alerts(&ctx, json!({"event": "usage", "usage": "soon"}));
    captured(&mut ctx);
    job(&ctx, "queued");
    let mut live = Live::new(&ctx);
    assert_eq!(
        live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll()),
        2
    );
    assert_eq!(fs::read_to_string(ctx.p.wake()).unwrap().trim(), "now");
    let said: Vec<String> = log(&ctx, "replies.log")
        .into_iter()
        .filter(|l| l.starts_with("-> "))
        .collect();
    assert!(
        said[0].starts_with("-> trying the queue now - 1 queued"),
        "{said:?}"
    );
    assert_eq!(said[1], "-> asked 1 min ago - the watcher is on it");
    no_topic(&ctx);
}

#[test]
fn a_permit_writes_the_answer_then_the_entry() {
    let permit = json!({"jobId": JOB, "seq": 4, "event": "permit",
        "permit": {"run": "run-1", "rid": "r-1", "digest": "DiGeSt", "tool": "Bash",
            "until": stamp_utc(Utc::now() + TimeDelta::minutes(5)), "state": "open"}});
    let message = reply(AID, "permit", "n1", json!({"h": "DiGeSt"}));
    let (_f, ctx, dir) = act_ctx("act-permit", &message, permit);
    job(&ctx, "running");
    let asked = ctx.p.permit_dir().join(JOB);
    fs::create_dir_all(&asked).unwrap();
    fs::write(
        asked.join("r-1.req.json"),
        r#"{"rid": "r-1", "tool": "Bash"}"#,
    )
    .unwrap();
    let (said, _) = acted(&ctx, &dir, &mut WatchState::default());
    assert_eq!(said, "allowed - Bash for #4, the run goes on");
    let ans = fs::read_to_string(asked.join("r-1.ans.json")).unwrap();
    let ans: Value = serde_json::from_str(&ans).unwrap();
    assert_eq!(
        (&ans["act"], &ans["raw"]),
        (&json!("permit"), &json!(message))
    );
    assert_eq!(replies(&ctx)["alerts"][AID]["permit"]["state"], "allowed");
}

/// A permit alert with its running job and open request; gives the request's
/// folder and the message.
fn permit_ctx(name: &str, h: &str) -> (Fake, Ctx, std::path::PathBuf, std::path::PathBuf) {
    let permit = json!({"jobId": JOB, "seq": 4, "event": "permit",
        "permit": {"run": "run-1", "rid": "r-1", "digest": "DiGeSt", "tool": "Bash",
            "until": stamp_utc(Utc::now() + TimeDelta::minutes(5)), "state": "open"}});
    let message = reply(AID, "permit", "n1", json!({"h": h}));
    let (fake, ctx, dir) = act_ctx(name, &message, permit);
    job(&ctx, "running");
    let asked = ctx.p.permit_dir().join(JOB);
    fs::create_dir_all(&asked).unwrap();
    fs::write(
        asked.join("r-1.req.json"),
        r#"{"rid": "r-1", "tool": "Bash"}"#,
    )
    .unwrap();
    (fake, ctx, dir, asked)
}

#[test]
fn a_permit_answer_that_cannot_be_written_leaves_the_entry_open() {
    let (_f, ctx, dir, asked) = permit_ctx("act-permit-unwritable", "DiGeSt");
    // a folder where the answer goes: the write fails
    fs::create_dir_all(asked.join("r-1.ans.json").join("in-the-way")).unwrap();
    let mut live = Live::new(&ctx);
    live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll());
    let said = unescape(&fs::read_to_string(dir.join("join-1.json")).unwrap());
    assert!(
        said.contains("that answer could not be handed on - try again"),
        "{said}"
    );
    assert_eq!(replies(&ctx)["alerts"][AID]["permit"]["state"], "open");
    assert!(asked.join("r-1.ans.json").is_dir());
    let lines = log(&ctx, "replies.log");
    let failed = lines
        .iter()
        .find(|l| l.starts_with("permit: the answer could not be saved - "))
        .unwrap_or_else(|| panic!("{lines:?}"));
    assert!(failed.contains("r-1.ans.json"), "{failed}");
    assert!(!failed.contains("replies.json"), "{failed}");
    no_topic(&ctx);
}

#[test]
fn a_permit_naming_another_request_writes_no_answer() {
    let (_f, ctx, dir, asked) = permit_ctx("act-permit-other", "another");
    let (said, _) = acted(&ctx, &dir, &mut WatchState::default());
    assert_eq!(
        said,
        "the request changed after it was shown - nothing allowed"
    );
    assert!(!asked.join("r-1.ans.json").exists());
    assert_eq!(replies(&ctx)["alerts"][AID]["permit"]["state"], "open");
}

#[test]
fn an_answer_to_a_dead_hook_marks_the_request_gone() {
    const RID: &str = "abcdefgh23";
    let message = reply(
        AID,
        "answer",
        "n1",
        json!({"rid": RID, "qh": "x", "a": [[1]], "o": [""]}),
    );
    let (_f, ctx, dir) = act_ctx("act-answer-dead", &message, json!({"live": true}));
    let asked = ctx.p.ask_dir();
    fs::create_dir_all(&asked).unwrap();
    // a lock nobody holds: the hook has ended
    let req = json!({"rid": RID, "session": "s-1", "state": "open", "lock": true,
        "until": stamp_utc(Utc::now() + TimeDelta::minutes(30)), "questionsRaw": "[]",
        "toolUseId": "tu-1"});
    fs::write(asked.join(format!("{RID}.req.json")), req.to_string()).unwrap();
    fs::write(asked.join(format!("{RID}.lock")), "").unwrap();
    let mut w = WatchState::default();
    let (said, _) = acted(&ctx, &dir, &mut w);
    let after = fs::read_to_string(asked.join(format!("{RID}.req.json"))).unwrap();
    let after: Value = serde_json::from_str(&after).unwrap();
    assert_eq!(after["state"], "gone", "{said}");
    assert!(!asked.join(format!("{RID}.ans.json")).exists());
    assert!(w.ask_sent().is_empty());
}

#[test]
fn an_answer_goes_to_the_hook_and_is_kept_to_look_at() {
    const RID: &str = "abcdefgh23";
    let questions = r#"[{"question":"Which colour?","header":"Colour","multiSelect":false,"options":[{"label":"Red","description":"warm"},{"label":"Blue","description":"cool"}]}]"#;
    let qh = chatq_core::askhook::digest(RID, "s-1", questions);
    let message = reply(
        AID,
        "answer",
        "n1",
        json!({"rid": RID, "qh": qh, "a": [[1]], "o": [""]}),
    );
    let fake = Fake::body(msg("aaa1", &message).as_bytes());
    let mut ctx = ctx("act-answer", Some(&fake.base));
    let transcript = Path::new(&ctx.args.root).join("chat.jsonl");
    let call = format!(
        r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"tu-1","name":"AskUserQuestion","input":{{"questions":{questions}}}}}]}}}}"#
    );
    fs::write(&transcript, call + "\n").unwrap();
    alerts(
        &ctx,
        json!({"live": true, "path": transcript.to_string_lossy()}),
    );
    let dir = captured(&mut ctx);
    let asked = ctx.p.ask_dir();
    fs::create_dir_all(&asked).unwrap();
    let req = json!({"rid": RID, "session": "s-1", "state": "open", "lock": true,
        "until": stamp_utc(Utc::now() + TimeDelta::minutes(30)), "questionsRaw": questions,
        "toolUseId": "tu-1"});
    fs::write(asked.join(format!("{RID}.req.json")), req.to_string()).unwrap();
    let _hook = try_lock(&asked.join(format!("{RID}.lock"))).unwrap();
    let mut w = WatchState::default();
    let (said, _) = acted(&ctx, &dir, &mut w);
    assert!(
        said.starts_with("sent your answer to Fix the build - it goes on"),
        "{said}"
    );
    assert!(asked.join(format!("{RID}.ans.json")).exists());
    assert_eq!(w.ask_sent().len(), 1);
    let sent = w.take_ask_sent(RID).unwrap();
    assert_eq!(
        sent["Answers"],
        json!([{"k": "Which colour?", "v": "Blue"}])
    );
    assert_eq!(sent["ToolUseId"], "tu-1");
}
