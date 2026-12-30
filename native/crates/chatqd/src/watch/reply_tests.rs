//! [Poller] against a fake ntfy on loopback (a `TcpListener` thread), with
//! the acts either recorded or, for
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
use chatq_core::jobstore::CONTINUE_TEXT;
use chatq_core::paths::Paths;
use chatq_core::phonejob::{BoardPlan, ReplyPlan, RequeuePlan};
use chatq_core::time::{Flavour, stamp_utc};
use chatq_core::wire::{Sealed, label_keys};
use chatq_send::seal::{EXPAND_MAX, open_down, seal};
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

/// A board's act that can only be refused: an archive naming no chat.
fn sealed(cid: &str) -> String {
    composed(cid, "archive", &format!("n-{cid}"), json!({}))
}

/// For a poll of which no act is expected.
struct NoAct;

impl Effects for NoAct {
    fn act(&mut self, _: &mut WatchState, _: &Reply) -> Result<(), String> {
        panic!("an act for a batch with no candidate");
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
        p.poll(&ctx, &mut w, 15, &PollArgs::loop_poll(), now, &mut NoAct),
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
        p.poll(&ctx, &mut w, 15, &PollArgs::loop_poll(), soon, &mut NoAct),
        0
    );
    assert_eq!(fake.lines().len(), 1);
    // then from lastId, the handled ids passed over: a save, no line
    let later = now + TimeDelta::seconds(16);
    assert_eq!(
        p.poll(&ctx, &mut w, 15, &PollArgs::loop_poll(), later, &mut NoAct),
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
    Poller::default().poll(&ctx, &mut w, 0, &PollArgs::loop_poll(), now, &mut NoAct);
    // an empty batch writes lastPolledAt alone, once in 5 minutes
    let st = replies(&ctx);
    assert!(
        st["lastPolledAt"].is_string() && st["lastId"].is_null(),
        "{st}"
    );
    fs::write(ctx.p.replies(), r#"{"since": 0}"#).unwrap();
    Poller::default().poll(&ctx, &mut w, 0, &PollArgs::loop_poll(), now, &mut NoAct);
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
                &mut NoAct,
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
        &mut NoAct,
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
        &mut NoAct,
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
        &mut NoAct,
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
        &mut NoAct,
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
        &mut NoAct,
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
        &mut NoAct,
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
        &mut NoAct,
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

/// What blocked.json says, and watcher.log's lines.
fn blocked(ctx: &Ctx) -> (Value, Vec<String>) {
    let why = read_json_raw(&ctx.p.blocked(), ctx.fl).and_then(|(_, t)| t.value);
    (
        why.map_or(Value::Null, |v| v["why"].clone()),
        log(ctx, "watcher.log"),
    )
}

/// A replies.json that does not read is left as it is: nothing is fetched or
/// taken, watcher.log says it once and blocked.json holds it for the panel.
/// Once it reads again, polling goes on and blocked.json goes.
#[test]
fn a_state_that_does_not_read_is_left_alone_and_said_once() {
    for (name, held) in [
        ("unreadable", "{"),
        ("list", r#"[{"lastId": "x"}, {"lastId": "y"}]"#),
    ] {
        let fake = Fake::body(msg("aaa1", &ping("n1")).as_bytes());
        let ctx = ctx(name, Some(&fake.base));
        fs::write(ctx.p.replies(), held).unwrap();
        let (mut w, mut p) = (WatchState::default(), Poller::default());
        let t0 = Utc::now();
        let args = PollArgs::loop_poll();
        for s in [0, 20, 40] {
            let at = t0 + TimeDelta::seconds(s);
            assert_eq!(p.poll(&ctx, &mut w, 0, &args, at, &mut NoAct), 0);
        }
        assert!(fake.lines().is_empty(), "{name}: not fetched");
        assert_eq!(fs::read_to_string(ctx.p.replies()).unwrap(), held, "{name}");
        assert_eq!(
            blocked(&ctx),
            (json!(STATE_LINE), vec![STATE_LINE.to_string()])
        );
        assert!(log(&ctx, "replies.log").is_empty() && !w.reply_seen("n1"));

        alerts(&ctx, json!({}));
        let mut rec = Rec::new(&ctx);
        let at = t0 + TimeDelta::seconds(60);
        assert_eq!(p.poll(&ctx, &mut w, 0, &args, at, &mut rec), 1, "{name}");
        assert!(!ctx.p.blocked().exists(), "{name}");
        no_topic(&ctx);
    }
}

/// Replies switched off: nothing is kept from being read, so blocked.json
/// goes and the panel says nothing of it.
#[test]
fn a_block_is_dropped_once_replies_are_off() {
    let fake = Fake::body(b"");
    let ctx = ctx("off-unblocked", Some(&fake.base));
    fs::create_dir_all(ctx.p.blocked().parent().unwrap()).unwrap();
    fs::write(ctx.p.blocked(), r#"{"why":"w"}"#).unwrap();
    fs::write(ctx.p.config(), "{}").unwrap();
    let mut w = WatchState::default();
    let args = PollArgs::loop_poll();
    Poller::default().poll(&ctx, &mut w, 0, &args, Utc::now(), &mut NoAct);
    assert!(!ctx.p.blocked().exists());
    assert!(fake.lines().is_empty());
}

/// The same where reply.hours is no plain number: nothing is saved by it.
#[test]
fn hours_that_are_no_plain_number_stop_the_replies() {
    let fake = Fake::body(msg("aaa1", &ping("n1")).as_bytes());
    let ctx = ctx("odd-hours", Some(&fake.base));
    alerts(&ctx, json!({}));
    let mut cfg: Value =
        serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
    cfg["reply"]["hours"] = json!("0x10");
    fs::write(ctx.p.config(), cfg.to_string()).unwrap();
    let before = fs::read_to_string(ctx.p.replies()).unwrap();
    let mut w = WatchState::default();
    let args = PollArgs::loop_poll();
    Poller::default().poll(&ctx, &mut w, 0, &args, Utc::now(), &mut NoAct);
    assert!(fake.lines().is_empty());
    assert_eq!(fs::read_to_string(ctx.p.replies()).unwrap(), before);
    assert_eq!(
        blocked(&ctx),
        (json!(HOURS_LINE), vec![HOURS_LINE.to_string()])
    );
    no_topic(&ctx);
}

/// The save comes before the act: a chatqd that dies between them leaves
/// the message saved, and the next one does not do it again.
#[test]
fn a_reply_saved_and_never_acted_on_is_not_taken_again() {
    struct Dies;
    impl Effects for Dies {
        fn act(&mut self, _: &mut WatchState, _: &Reply) -> Result<(), String> {
            panic!("chatqd dies here");
        }
    }
    let line = msg("aaa1", &prompt("n1", TEXT));
    let (_f, ctx) = prompt_ctx("dies-before-act", std::slice::from_ref(&line));
    let died = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let args = PollArgs::loop_poll();
        let mut w = WatchState::default();
        Poller::default().poll(&ctx, &mut w, 0, &args, Utc::now(), &mut Dies)
    }));
    assert!(died.is_err() && queued(&ctx).is_empty());
    // another chatqd, which remembers nothing, is served the same message
    fs::write(ctx.p.replies(), {
        let mut st = replies(&ctx);
        st["lastId"] = Value::Null;
        st.to_string()
    })
    .unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert!(rec.acts.is_empty(), "{:?}", rec.names());
    assert!(queued(&ctx).is_empty());
    assert_eq!(
        log(&ctx, "replies.log").last().unwrap(),
        "reply aaa1 refused - seen before"
    );
    no_text(&ctx);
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
            &mut NoAct,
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
        &mut NoAct,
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
        &mut NoAct,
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
    p.poll(&ctx, &mut w, 0, &args, t0, &mut NoAct);
    assert_eq!(asked()[0], up(""));
    assert_eq!(replies(&ctx)["lastId"], "aaa1");
    // the relay's alone: lastId stays
    RELAYED.with_borrow_mut(|r| {
        r.0 = Ok(msg(K2, "junk") + "\n");
        r.1 = Ok(String::new());
    });
    p.poll(&ctx, &mut w, 0, &args, at(20), &mut NoAct);
    assert_eq!(asked()[0], up(K1));
    assert_eq!(replies(&ctx)["lastId"], "aaa1");
    // ntfy down: the relay's message is still taken, and one that could
    // not be saved is asked for again
    let k3 = "keep0000000000000000000000000003";
    RELAYED.with_borrow_mut(|r| {
        r.0 = Ok(msg(k3, &sealed("abcdefghij")) + "\n");
        r.1 = Err(Fail::Status(429));
    });
    let held = try_lock(&ctx.p.replies_lock()).unwrap();
    let mut rec = Rec::new(&ctx);
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, at(40), &mut rec), 0);
    assert_eq!(asked()[0], up(K2));
    drop(held);
    let n = p.poll(&ctx, &mut w, 0, &args, at(60), &mut rec);
    assert_eq!((n, asked()[0].clone()), (1, up(K2)));
    RELAYED.with_borrow_mut(|r| r.0 = Ok(String::new()));
    p.poll(&ctx, &mut w, 0, &args, at(80), &mut NoAct);
    assert_eq!(asked()[0], up(k3));
    no_topic(&ctx);
}

/// A look at the relay alone, between polls: every 2 s at most, never
/// ntfy.sh. What it finds brings one poll forward, which reads it from the
/// look; the same message, unrecorded, brings no second one.
#[test]
fn a_peek_asks_the_relay_alone_and_brings_one_poll_forward() {
    let ctx = relay_ctx("peek");
    let up = |id: &str| format!("{RELAY}/{TOPIC}/up?since={id}");
    let mut p = Poller::with_fetch(relayed);
    let mut w = WatchState::default();
    let t0 = Utc::now();
    let at = |s| t0 + TimeDelta::seconds(s);
    let args = PollArgs::loop_poll();
    RELAYED.with_borrow_mut(|r| (r.0, r.1) = (Ok(String::new()), Ok(String::new())));
    p.poll(&ctx, &mut w, 6, &args, t0, &mut NoAct);
    asked();
    assert!(!p.peek(&ctx, at(1)));
    assert!(!p.peek(&ctx, at(2)), "1 s after the last");
    assert_eq!(asked(), [up("")]);
    // nothing found: the poll keeps to its 6 s
    p.poll(&ctx, &mut w, 6, &args, at(3), &mut NoAct);
    assert!(asked().is_empty());
    let held = msg(K1, &sealed("abcdefghij")) + "\n";
    RELAYED.with_borrow_mut(|r| r.0 = Ok(held));
    assert!(p.peek(&ctx, at(3)));
    assert!(p.peek(&ctx, at(3)), "still there for the poll");
    assert_eq!(asked(), [up("")]);
    let lock = try_lock(&ctx.p.replies_lock()).unwrap();
    let mut rec = Rec::new(&ctx);
    assert_eq!(p.poll(&ctx, &mut w, 6, &args, at(3), &mut rec), 0);
    let urls = asked();
    assert_eq!(urls.len(), 1, "the relay is not asked again: {urls:?}");
    assert!(!urls[0].starts_with(RELAY));
    let said = log(&ctx, "replies.log");
    assert!(said[0].contains(K1), "what the look read: {said:?}");
    assert_ne!(replies(&ctx)["lastId"], K1, "a relay's id is no cursor");
    drop(lock);
    // it was not recorded: it waits for the next poll
    assert!(!p.peek(&ctx, at(5)));
    p.poll(&ctx, &mut w, 6, &args, at(6), &mut NoAct);
    assert_eq!(asked(), [up("")]);
    no_topic(&ctx);
}

#[test]
fn a_peek_that_fails_rests_a_minute_and_has_a_days_worth() {
    let ctx = relay_ctx("peek-rest");
    let mut p = Poller::with_fetch(relayed);
    let t0 = Utc::now();
    let at = |s| t0 + TimeDelta::seconds(s);
    RELAYED.with_borrow_mut(|r| r.0 = Err(Fail::Timeout));
    let n = |p: &mut Poller, s| {
        p.peek(&ctx, at(s));
        asked().len()
    };
    assert_eq!((n(&mut p, 0), n(&mut p, 59), n(&mut p, 60)), (1, 0, 1));
    assert!(p.kept.rest.is_none(), "the poll still asks the relay");
    RELAYED.with_borrow_mut(|r| r.0 = Ok(String::new()));
    p.kept.peek.day = (at(200).date_naive(), PEEKS_PER_DAY - 1);
    assert_eq!((n(&mut p, 200), n(&mut p, 210)), (1, 0));
    assert_eq!(n(&mut p, 200 + 86400), 1, "the next day");
    // no relay: nothing to look at
    let ctx = self::ctx("peek-none", None);
    p.peek(&ctx, at(2 * 86400));
    assert!(asked().is_empty());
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
            p.poll(&ctx, &mut w, 0, &PollArgs::loop_poll(), now, &mut NoAct);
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
            &mut NoAct,
        );
    }
    let d = fs::read_to_string(ctx.p.log_dir().join("chatqd.log")).unwrap();
    assert_eq!(d.matches("proxy needs authentication").count(), 1, "{d}");
    let line = "poll failed: proxy needs authentication";
    assert_eq!(log(&ctx, "replies.log"), [line, line]);
    no_topic(&ctx);
}

#[test]
fn a_connect_the_system_refuses_is_said_once_and_asked_again_later() {
    let ctx = ctx("forbidden", None);
    let mut seams = Seams::default();
    seams.connect_forbidden = true;
    let mut p = Poller::new(&seams, Rc::default());
    let mut w = WatchState::default();
    let before = Utc::now() - TimeDelta::seconds(30);
    let mut c = w.poll_caches();
    c.polled_at = Some(before);
    w.set_poll_caches(&c);
    assert_eq!(
        p.poll(
            &ctx,
            &mut w,
            15,
            &PollArgs::loop_poll(),
            Utc::now(),
            &mut NoAct
        ),
        0
    );
    assert_eq!(log(&ctx, "watcher.log"), [FORBIDDEN_LINE]);
    assert!(log(&ctx, "replies.log").is_empty(), "no poll failed: line");
    // this poll counts, so the next comes no sooner than any other
    assert!(w.poll_caches().polled_at.is_some_and(|at| at > before));
    let later = Utc::now() + TimeDelta::seconds(30);
    p.poll(&ctx, &mut w, 15, &PollArgs::loop_poll(), later, &mut NoAct);
    assert_eq!(log(&ctx, "watcher.log"), [FORBIDDEN_LINE], "said once");
    assert!(!ctx.p.replies().exists(), "nothing saved");
    let kept = fs::read_to_string(ctx.p.blocked()).expect("blocked.json");
    assert!(kept.contains(FORBIDDEN_LINE), "{kept}");
    no_topic(&ctx);
}

/// One page for a firewall, and none by a chatqd that finds it said.
#[test]
fn a_firewall_is_paged_once() {
    let ctx = ctx("forbidden-page", None);
    let wire = crate::pager::fake::Fake::new();
    let cfg = json!({"ntfy": {"topic": {"value": "t", "protected": false}}});
    let pager = crate::pager::Pager::load(
        &cfg,
        Flavour::Core,
        Culture::invariant(),
        wire.clone(),
        Arc::new(|_: &str| {}),
    );
    let said = |new| {
        note_blocked(
            &ctx,
            Some(&pager),
            FORBIDDEN_LINE,
            "a firewall",
            Utc::now(),
            new,
        )
    };
    said(true);
    // and by a chatqd after this one, which meets it anew
    said(true);
    assert_eq!(wire.seen().len(), 1);
}

/// A page the firewall stops too is tried again, hourly, until one is sent;
/// the toast needs no network and shows once.
#[test]
fn a_block_is_paged_again_until_a_page_gets_out() {
    let mut ctx = ctx("forbidden-retry", None);
    let dir = std::path::Path::new(&ctx.args.root).join("captured");
    fs::create_dir_all(&dir).unwrap();
    ctx.seams.alert_capture = Some(Capture::new(dir.clone()));
    let cfg = json!({"ntfy": {"topic": {"value": "t", "protected": false}}});
    let start = Utc::now();
    let told = |wire: &Arc<crate::pager::fake::Fake>, minutes, new| {
        // a pager of its own each time: its limit is by the real clock
        let pager = crate::pager::Pager::load(
            &cfg,
            Flavour::Core,
            Culture::invariant(),
            wire.clone(),
            Arc::new(|_: &str| {}),
        );
        let now = start + TimeDelta::minutes(minutes);
        note_blocked(&ctx, Some(&pager), FORBIDDEN_LINE, "a firewall", now, new);
        wire.seen().len()
    };
    let down = crate::pager::fake::Fake::failing();
    assert_eq!(told(&down, 0, true), 1);
    let up = crate::pager::fake::Fake::new();
    assert_eq!(told(&up, 30, false), 0);
    assert_eq!(told(&up, 61, false), 1);
    assert_eq!(told(&up, 180, false), 1);
    assert_eq!(records(&dir, "toast").len(), usize::from(cfg!(windows)));
}

/// A reply whose plan could not be made is not saved as spent: the next poll
/// takes it.
#[test]
fn a_reply_that_could_not_be_planned_waits_for_the_next_poll() {
    let read = reply(AID, "read", "n1", json!({}));
    let (_f, ctx) = walk_ctx("walk-no-plan", &[msg("aaa1", &read)]);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    let mut p = Poller {
        no_plan: true,
        ..Poller::default()
    };
    let args = PollArgs::loop_poll();
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, Utc::now(), &mut rec), 0);
    assert!(rec.acts.is_empty());
    assert!(!handled(&w, "aaa1") && !w.reply_seen("n1"));
    p.no_plan = false;
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, Utc::now(), &mut rec), 1);
    assert!(w.reply_seen("n1"));
}

/// What a poll asked for: the steps' args, and each act with the `lastId`
/// replies.json held as it came. A prompt's job is made, as replyact makes
/// it: what a later message is planned over.
struct Rec {
    p: Paths,
    path: std::path::PathBuf,
    acts: Vec<(String, String)>,
}

impl Rec {
    fn new(ctx: &Ctx) -> Rec {
        Rec {
            p: Paths::new(&ctx.args.root),
            path: ctx.p.replies(),
            acts: Vec::new(),
        }
    }

    fn names(&self) -> Vec<&str> {
        self.acts.iter().map(|a| a.0.as_str()).collect()
    }
}

impl Effects for Rec {
    fn act(&mut self, _: &mut WatchState, reply: &Reply) -> Result<(), String> {
        let what = match reply {
            Reply::Refused(say) => format!("refused: {say}"),
            Reply::Turned(t) => format!("turned {}: {}", t.act, t.say.as_deref().unwrap_or("")),
            Reply::Act(t) => t.name.clone(),
            Reply::Push(cid, p) => format!("push {cid}: {}", p["op"].as_str().unwrap_or("")),
            Reply::Prompt(p) => {
                let none = |_: &str, _: &str| false;
                p.1.run(&self.p, Flavour::Desktop, Zone::Local, Utc::now(), none);
                match &p.1 {
                    ReplyPlan::Say { say, .. } => format!("prompt: {say}"),
                    _ => "prompt".to_string(),
                }
            }
            Reply::Requeue(r) => {
                r.1.run(&self.p, &r.0, Flavour::Desktop, Zone::Local, Utc::now())
                    .unwrap();
                match &r.1 {
                    RequeuePlan::Say { say, .. } => format!("requeue: {say}"),
                    _ => "requeue".to_string(),
                }
            }
            Reply::Read(r) => format!("read {}", r.0),
            Reply::Status(_) => "status".to_string(),
            Reply::Trusted => "trusted".to_string(),
            Reply::Board(c) => match &c.plan {
                crate::watch::boardact::Plan::Say(say) => format!("board {}: {say}", c.act),
                _ => format!("board {}", c.act),
            },
            Reply::Send(s) => {
                let none = |_: &str, _: &str| false;
                s.plan
                    .run(&self.p, Flavour::Desktop, Zone::Local, Utc::now(), none);
                match &s.plan {
                    BoardPlan::Refused { say, .. } => format!("send: {say}"),
                    _ => "send".to_string(),
                }
            }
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

/// A compose message `cid` as the phone's page seals one.
fn composed(cid: &str, act: &str, nonce: &str, more: Value) -> String {
    let master: Vec<u8> = (0u8..32).collect();
    let keys = label_keys(&master, Sealed::Compose.label(), cid);
    let mut p = json!({"v": 1, "act": act, "nonce": nonce, "ts": Utc::now().timestamp_millis()});
    for (k, v) in more.as_object().into_iter().flatten() {
        p[k] = v.clone();
    }
    let text = p.to_string();
    seal(
        &keys,
        Sealed::Compose.prefix(),
        cid,
        text.as_bytes(),
        &[7; 16],
    )
}

const CID: &str = "klmnopqrst";

#[test]
fn a_push_act_is_chatqds_and_taken_once() {
    let push = composed(CID, "push", "p1", json!({"op": "key"}));
    let (_f, ctx) = walk_ctx("walk-push", &[msg("aaa1", &push), msg("bbb1", &push)]);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    assert_eq!(
        walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec),
        2,
        "the replay is taken off too"
    );
    assert_eq!(rec.names(), [format!("push {CID}: key")]);
    assert_eq!(log(&ctx, "replies.log"), ["compose aaa1 - push key"]);
    assert!(handled(&w, "aaa1") && handled(&w, "bbb1") && w.reply_seen("p1"));
    no_topic(&ctx);
}

#[test]
fn a_push_act_between_two_refused_messages_is_taken() {
    let (_f, ctx) = walk_ctx(
        "walk-prompt-push",
        &[
            msg("aaa1", &sealed(AID)),
            msg(
                "bbb1",
                &composed(CID, "push", "p2", json!({"op": "off", "endpoint": "e"})),
            ),
            msg("ccc1", &composed(CID, "board", "p3", json!({}))),
        ],
    );
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    let unread = "turned : a message came in that could not be read - nothing done";
    let off = format!("push {CID}: off");
    assert_eq!(rec.names(), [unread, off.as_str(), "turned : "]);
    assert!(w.reply_seen("p2"));
    no_topic(&ctx);
}

#[test]
fn a_push_acts_rate_limit_count_is_logged_once() {
    let said = |n: u32| {
        format!(
            "the phone was rate limited by ntfy.sh {n} time(s) since its last report - it waits a minute and sends again"
        )
    };
    let push = composed(CID, "push", "p4", json!({"op": "key", "rl": 4000}));
    let (_f, ctx) = walk_ctx("walk-push-rl", &[msg("aaa1", &push), msg("bbb1", &push)]);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(
        log(&ctx, "replies.log"),
        [said(999), "compose aaa1 - push key".to_string()]
    );

    // one taken ahead of a step
    let push = composed(CID, "push", "p5", json!({"op": "key", "rl": 2}));
    let (_f, ctx) = walk_ctx(
        "walk-prompt-push-rl",
        &[msg("aaa1", &sealed(AID)), msg("bbb1", &push)],
    );
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    let lines = log(&ctx, "replies.log");
    assert_eq!(
        lines.iter().filter(|l| **l == said(2)).count(),
        1,
        "{lines:?}"
    );
}

#[test]
fn junk_then_a_ping_is_all_chatqds() {
    let (_f, ctx) = walk_ctx(
        "walk-junk-ping",
        &[msg("aaa1", "hello"), msg("bbb1", &ping("n1"))],
    );
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 1);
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
    assert!(rec.acts.is_empty());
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

// ------------------------------------------------------------------ a prompt

const TEXT: &str = "now run the hidden-words tests";

/// The alert [AID] over a chat with a transcript in the sandbox, typed into
/// before it: a prompt for it is chatqd's. `more` goes over the entry.
fn chat_alert(ctx: &Ctx, more: Value) {
    let root = std::path::absolute(&ctx.args.root).unwrap();
    let work = root.join("work");
    fs::create_dir_all(&work).unwrap();
    let at = stamp_utc(Utc::now() - TimeDelta::minutes(10));
    let line = |who: &str, content: Value| {
        json!({"parentUuid": null, "isSidechain": false, "type": who,
            "message": {"role": who, "content": content}, "uuid": format!("u-{who}"),
            "timestamp": at, "cwd": work, "sessionId": "s-1", "permissionMode": "default"})
        .to_string()
    };
    let chat = [
        line("user", json!("start the build")),
        line("assistant", json!([{"type": "text", "text": "built"}])),
    ];
    let path = root.join("s-1.jsonl");
    fs::write(&path, chat.join("\n") + "\n").unwrap();
    let mut e = json!({"path": path, "cwd": work, "home": null});
    for (k, v) in more.as_object().into_iter().flatten() {
        e[k] = v.clone();
    }
    alerts(ctx, e);
}

fn prompt(nonce: &str, text: &str) -> String {
    reply(AID, "prompt", nonce, json!({"text": text}))
}

/// Each job of the queue with its prompt's text.
fn queued(ctx: &Ctx) -> Vec<(Value, String)> {
    let dir = ctx.p.queue_dir();
    chatq_core::jobs::read_jobs(&dir, ctx.fl)
        .into_iter()
        .map(|j| {
            let text = chatq_core::board::read_prompt(&dir.to_string_lossy(), &j);
            (j, text.unwrap().unwrap())
        })
        .collect()
}

fn texts(ctx: &Ctx) -> Vec<String> {
    let mut all: Vec<String> = queued(ctx).into_iter().map(|q| q.1).collect();
    all.sort();
    all
}

/// A ctx whose ntfy answers `lines`, with [chat_alert].
fn prompt_ctx(name: &str, lines: &[String]) -> (Fake, Ctx) {
    let fake = Fake::body(lines.join("\n").as_bytes());
    let ctx = ctx(name, Some(&fake.base));
    chat_alert(&ctx, json!({}));
    (fake, ctx)
}

/// Neither the phone's text nor the topic in any log.
fn no_text(ctx: &Ctx) {
    for e in fs::read_dir(ctx.p.log_dir())
        .into_iter()
        .flatten()
        .flatten()
    {
        if e.path().is_file() {
            let log = fs::read_to_string(e.path()).unwrap();
            assert!(!log.contains("hidden-words"), "{:?}: {log}", e.file_name());
        }
    }
    no_topic(ctx);
}

#[test]
fn a_prompt_is_queued_saved_first_and_answered_with_a_push() {
    let (_f, mut ctx) = prompt_ctx("prompt-queued", &[msg("aaa1", &prompt("n1", TEXT))]);
    let dir = captured(&mut ctx);
    let mut w = WatchState::default();
    let (said, _) = acted(&ctx, &dir, &mut w);
    assert!(said.starts_with("queued #1 for "), "{said}");
    assert_eq!(texts(&ctx), [TEXT]);
    assert_eq!(queued(&ctx)[0].0["rule"], "phone");
    assert_eq!(replies(&ctx)["alerts"][AID]["uses"], 1);
    assert_eq!(replies(&ctx)["lastId"], "aaa1");
    assert!(handled(&w, "aaa1") && w.reply_seen("n1"));
    assert_eq!(log(&ctx, "replies.log")[0], "reply aaa1 to done: prompt");
    no_text(&ctx);
}

#[test]
fn the_same_message_twice_makes_one_job() {
    let one = prompt("n1", TEXT);
    // twice in one batch, then once more in a later poll under another id
    let bodies = [
        [msg("aaa1", &one), msg("bbb1", &one)].join("\n"),
        msg("ccc1", &one),
    ];
    let fake = fake_of(bodies.to_vec());
    let ctx = ctx("prompt-replay", Some(&fake.base));
    chat_alert(&ctx, json!({}));
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    let mut p = Poller::default();
    let t0 = Utc::now();
    let args = PollArgs::loop_poll();
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, t0, &mut rec), 2);
    let later = t0 + TimeDelta::seconds(30);
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, later, &mut rec), 1);
    assert_eq!(rec.names(), ["prompt"]);
    assert_eq!(texts(&ctx), [TEXT]);
    no_text(&ctx);
}

#[test]
fn two_seals_of_the_same_words_make_one_job() {
    let lines = [
        msg("aaa1", &prompt("n1", TEXT)),
        msg("bbb1", &prompt("n2", TEXT)),
    ];
    let (_f, ctx) = prompt_ctx("prompt-twice", &lines);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(
        rec.names(),
        [
            "prompt",
            "prompt: the same reply is already queued as #1 - nothing queued"
        ]
    );
    assert!(w.reply_seen("n2"));
    assert_eq!(texts(&ctx), [TEXT]);
    no_text(&ctx);
}

#[test]
fn a_prompt_whose_save_is_locked_out_makes_no_job() {
    let line = msg("aaa1", &prompt("n1", TEXT));
    let (_f, ctx) = prompt_ctx("prompt-locked", std::slice::from_ref(&line));
    let held = try_lock(&ctx.p.replies_lock()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    let mut p = Poller::default();
    let t0 = Utc::now();
    let args = PollArgs::loop_poll();
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, t0, &mut rec), 0);
    assert!(rec.acts.is_empty() && queued(&ctx).is_empty());
    assert!(!handled(&w, "aaa1") && !w.reply_seen("n1"));
    // the message comes again, and is taken then
    drop(held);
    let later = t0 + TimeDelta::seconds(30);
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, later, &mut rec), 1);
    assert_eq!(texts(&ctx), [TEXT]);
    no_text(&ctx);
}

#[test]
fn a_job_that_will_not_write_after_the_save_is_said_and_not_handed_over() {
    let (_f, mut ctx) = prompt_ctx("prompt-no-write", &[msg("aaa1", &prompt("n1", TEXT))]);
    let dir = captured(&mut ctx);
    // a file where the queue folder belongs
    fs::write(ctx.p.queue_dir(), "x").unwrap();
    chat_alert(&ctx, json!({"live": true}));
    let mut w = WatchState::default();
    let (said, url) = acted(&ctx, &dir, &mut w);
    assert!(said.starts_with("nothing queued: "), "{said}");
    // about the chat you run yourself, and it can be answered
    assert!(url.contains("notificationId=chatq-s-1"), "{url}");
    assert!(url.contains("&url="), "{url}");
    assert!(
        handled(&w, "aaa1") && w.reply_seen("n1"),
        "saved all the same"
    );
    // the push of nothing queued may move lastId: a new link opens a window
    assert_eq!(replies(&ctx)["alerts"][AID]["uses"], 1);
    no_text(&ctx);
}

/// [chat_alert] of a job's alert: the job in the session `sid`, `more` over it.
fn chat_job(ctx: &Ctx, state: &str, sid: &str, more: Value) {
    chat_alert(ctx, job_entry());
    job(ctx, state);
    let root = std::path::absolute(&ctx.args.root).unwrap();
    let mut j = job_of(ctx);
    j["sessionId"] = json!(sid);
    j["path"] = json!(root.join("s-1.jsonl"));
    j["cwd"] = json!(root.join("work"));
    for (k, v) in more.as_object().into_iter().flatten() {
        j[k] = v.clone();
    }
    fs::write(ctx.p.queue_dir().join(format!("{JOB}.json")), j.to_string()).unwrap();
}

#[test]
fn a_prompts_push_is_about_the_new_job_unlinked_else_the_old_one_linked() {
    for made in [true, false] {
        let line = msg("aaa1", &prompt("n1", TEXT));
        let (_f, mut ctx) = prompt_ctx(&format!("prompt-push-{made}"), &[line]);
        // the old job's session id is its own, so that the push's
        // notification id says which of the two jobs it is about
        chat_job(&ctx, "needs-input", "s-old", json!({}));
        if !made {
            // the new job's prompt file cannot be written
            let tmp = ctx.p.queue_dir().join("#5 start the build.md.tmp");
            fs::create_dir_all(tmp).unwrap();
        }
        let dir = captured(&mut ctx);
        let (said, url) = acted(&ctx, &dir, &mut WatchState::default());
        assert_eq!(said.starts_with("queued #5 for "), made, "{said}");
        let about = if made { "chatq-s-1" } else { "chatq-s-old" };
        assert!(url.contains(&format!("notificationId={about}")), "{url}");
        assert_eq!(url.contains("&url="), !made, "{url}");
        let alerts = replies(&ctx)["alerts"].as_object().unwrap().len();
        assert_eq!(alerts, if made { 1 } else { 2 });
        let old = if made { "skipped" } else { "needs-input" };
        assert_eq!(job_of(&ctx)["state"], old);
        no_text(&ctx);
    }
}

#[test]
fn a_prompt_for_a_chat_on_a_prompt_at_the_pc_says_it_waits() {
    for question in [false, true] {
        let line = msg("aaa1", &prompt("n1", TEXT));
        let (_f, mut ctx) = prompt_ctx(&format!("prompt-waits-{question}"), &[line]);
        // the chat's config dir: its registry says it is on a prompt
        ctx.seams.alive = Some(true);
        let home = std::path::absolute(&ctx.args.root).unwrap().join("claude");
        fs::create_dir_all(home.join("sessions")).unwrap();
        let entry = json!({"pid": 7, "sessionId": "s-1", "status": "waiting"});
        fs::write(home.join("sessions/7.json"), entry.to_string()).unwrap();
        chat_alert(&ctx, json!({"live": true, "home": home}));
        if question {
            let call = json!({"type": "tool_use", "id": "tu-1", "name": "AskUserQuestion",
                "input": {"questions": [{"question": "Which?", "options": [{"label": "a"}]}]}});
            let asked = json!({"type": "assistant", "uuid": "u-ask",
                "timestamp": stamp_utc(Utc::now() - TimeDelta::minutes(9)),
                "message": {"role": "assistant", "content": [call]}});
            let path = Path::new(&ctx.args.root).join("s-1.jsonl");
            let chat = fs::read_to_string(&path).unwrap();
            fs::write(&path, format!("{chat}{asked}\n")).unwrap();
        }
        let dir = captured(&mut ctx);
        let (said, _) = acted(&ctx, &dir, &mut WatchState::default());
        let (head, tail) = if question {
            (
                "queued #1 as a new prompt, not as the answer - ",
                "it asks before sending",
            )
        } else {
            (
                "queued #1 - it goes once ",
                "it waits on a prompt at the PC",
            )
        };
        assert!(said.starts_with(head) && said.ends_with(tail), "{said}");
        let behind = if question { json!("tu-1") } else { Value::Null };
        assert_eq!(queued(&ctx)[0].0["behindAsk"], behind);
        no_text(&ctx);
    }
}

#[test]
fn a_prompt_chatqd_cannot_judge_is_refused_in_words() {
    // a text that is no string; a job's endLen that is no number, so that
    // whether the chat moved on cannot be told
    for (text, unsure) in [(json!(5), false), (json!(TEXT), true)] {
        let line = msg("aaa1", &reply(AID, "prompt", "n1", json!({"text": text})));
        let name = format!("prompt-unjudged-{unsure}");
        let (_f, ctx) = prompt_ctx(&name, std::slice::from_ref(&line));
        if unsure {
            let ended = stamp_utc(Utc::now() - TimeDelta::minutes(5));
            let more = json!({"endedAt": ended, "endLen": "x"});
            chat_job(&ctx, "done", "s-1", more);
        }
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
        assert!(w.reply_seen("n1"));
        if unsure {
            assert_eq!(
                rec.names(),
                ["prompt: nothing queued: the chat cannot be read"]
            );
        } else {
            assert_eq!(rec.names(), ["prompt"]);
            assert_eq!(texts(&ctx), ["5"], "[string]5");
        }
        let jobs = chatq_core::jobs::read_jobs(&ctx.p.queue_dir(), ctx.fl);
        assert_eq!(jobs.len(), 1);
    }
}

#[test]
fn a_prompts_job_counts_against_max_messages() {
    let lines: Vec<String> = [("aaa1", "one"), ("bbb1", "two"), ("ccc1", "three")]
        .iter()
        .map(|(id, text)| msg(id, &prompt(id, text)))
        .collect();
    let (_f, ctx) = prompt_ctx("prompt-max", &lines);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    assert_eq!(walk(&ctx, &mut w, &tick_args(), &mut rec), 2);
    assert_eq!(texts(&ctx), ["one", "two"]);
    assert_eq!(replies(&ctx)["lastId"], "bbb1");
    no_topic(&ctx);
}

#[test]
fn a_prompt_names_nothing_but_its_text() {
    let more = json!({"text": TEXT, "mode": "bypassPermissions", "model": "opus",
        "cwd": "C:/Windows", "path": "C:/Windows/x.jsonl", "sessionId": "s-2",
        "home": "C:/Windows", "files": [{"name": "a.txt", "data": "aGk="}]});
    let (_f, ctx) = prompt_ctx(
        "prompt-safety",
        &[msg("aaa1", &reply(AID, "prompt", "n1", more))],
    );
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    let all = queued(&ctx);
    assert_eq!(all.len(), 1);
    let (j, text) = &all[0];
    let root = std::path::absolute(&ctx.args.root).unwrap();
    let at = |n: &str| root.join(n).to_string_lossy().into_owned();
    assert_eq!(text, TEXT);
    assert_ne!(j["mode"], "bypassPermissions");
    assert!(j["runModel"].is_null(), "{j}");
    assert_eq!(j["cwd"], at("work"));
    assert_eq!(j["path"], at("s-1.jsonl"));
    assert_eq!(j["sessionId"], "s-1");
    assert!(j["home"].is_null(), "{j}");
    let id = j["id"].as_str().unwrap();
    assert!(!ctx.p.queue_dir().join(id).exists(), "no files");
    no_text(&ctx);
}

#[test]
fn a_link_in_a_prompts_text_stays_text() {
    // a file that is there to copy, were the link followed
    let text = format!("read [this](<{}/Cargo.toml>)", env!("CARGO_MANIFEST_DIR"));
    let (_f, ctx) = prompt_ctx("prompt-link", &[msg("aaa1", &prompt("n1", &text))]);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(texts(&ctx), [text.replace("](", "]\\(")]);
    let id = queued(&ctx)[0].0["id"].as_str().unwrap().to_string();
    assert!(!ctx.p.queue_dir().join(id).exists(), "nothing copied");
}

#[test]
fn a_prompt_with_a_forged_tag_is_refused_and_makes_nothing() {
    let mut forged = prompt("n1", TEXT).into_bytes();
    let at = forged.len() - 12;
    forged[at] = if forged[at] == b'A' { b'B' } else { b'A' };
    let forged = String::from_utf8(forged).unwrap();
    let (_f, ctx) = prompt_ctx("prompt-forged", &[msg("aaa1", &forged)]);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert!(!rec.names().contains(&"prompt"), "{:?}", rec.names());
    assert!(!ctx.p.queue_dir().exists(), "nothing written");
    let lines = log(&ctx, "replies.log");
    assert!(lines[0].starts_with("reply aaa1 refused - "), "{lines:?}");
    no_text(&ctx);
}

// ------------------------------------------------------ a retry and an allow

fn retry(nonce: &str) -> String {
    reply(AID, "retry", nonce, json!({}))
}

/// The alert's job, in [chat_alert]'s chat, `state`, `more` over it; its
/// mode when queued was `default`.
fn finished(ctx: &Ctx, state: &str, more: Value) {
    let mut m = json!({"modeAtQueue": "default"});
    for (k, v) in more.as_object().into_iter().flatten() {
        m[k] = v.clone();
    }
    chat_job(ctx, state, "s-1", m);
}

fn job_text(ctx: &Ctx) -> String {
    fs::read_to_string(ctx.p.queue_dir().join(format!("{JOB}.json"))).unwrap()
}

#[test]
fn a_retry_and_an_allow_are_saved_first_done_and_pushed() {
    for (act, state, want) in [
        ("retry", "failed", "#4 queued again (full prompt)"),
        (
            "Allow",
            "needs-input",
            "#4 queued again in acceptEdits (continue)",
        ),
    ] {
        let line = msg("aaa1", &reply(AID, act, "n1", json!({})));
        let (_f, mut ctx) = prompt_ctx(&format!("requeue-{act}"), &[line]);
        finished(&ctx, state, json!({}));
        let dir = captured(&mut ctx);
        let mut w = WatchState::default();
        let (said, url) = acted(&ctx, &dir, &mut w);
        assert_eq!(said, want);
        // about the job, and it can be answered
        assert!(url.contains("notificationId=chatq-s-1"), "{url}");
        assert!(url.contains("&url="), "{url}");
        assert_eq!(job_of(&ctx)["state"], "queued");
        assert_eq!(job_of(&ctx)["history"][0]["why"], "requeued");
        assert_eq!(job_of(&ctx)["mode"] == "acceptEdits", act == "Allow");
        let lines = log(&ctx, "replies.log");
        assert_eq!(lines[0], format!("reply aaa1 to done #4: {act}"));
        let jobs = log(&ctx, "jobs.log");
        assert!(jobs[0].starts_with("#4 queued - requeued "), "{jobs:?}");
        assert!(handled(&w, "aaa1") && w.reply_seen("n1"));
    }
}

#[test]
fn a_retry_twice_queues_the_job_once() {
    // the same message twice, then another seal of the same act
    let one = retry("n1");
    let lines = [
        msg("aaa1", &one),
        msg("bbb1", &one),
        msg("ccc1", &retry("n2")),
    ];
    let (_f, mut ctx) = prompt_ctx("requeue-twice", &lines);
    finished(&ctx, "failed", json!({}));
    let _dir = captured(&mut ctx);
    let mut live = Live::new(&ctx);
    assert_eq!(
        live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll()),
        3
    );
    assert_eq!(job_of(&ctx)["history"].as_array().unwrap().len(), 1);
    let said: Vec<String> = log(&ctx, "replies.log")
        .into_iter()
        .filter(|l| l.starts_with("-> "))
        .collect();
    assert_eq!(
        said,
        [
            "-> #4 queued again (full prompt)",
            "-> #4 is queued - nothing to retry"
        ]
    );
    no_topic(&ctx);
}

#[test]
fn a_retry_whose_save_is_locked_out_does_nothing_and_comes_again() {
    let line = msg("aaa1", &retry("n1"));
    let (_f, ctx) = prompt_ctx("requeue-locked", std::slice::from_ref(&line));
    finished(&ctx, "failed", json!({}));
    let before = job_text(&ctx);
    let held = try_lock(&ctx.p.replies_lock()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    let mut p = Poller::default();
    let t0 = Utc::now();
    let args = PollArgs::loop_poll();
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, t0, &mut rec), 0);
    assert!(rec.acts.is_empty());
    assert_eq!(job_text(&ctx), before);
    assert!(!handled(&w, "aaa1") && !w.reply_seen("n1"));
    drop(held);
    let later = t0 + TimeDelta::seconds(30);
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, later, &mut rec), 1);
    assert_eq!(rec.names(), ["requeue"]);
    assert_eq!(job_of(&ctx)["state"], "queued");
    no_topic(&ctx);
}

#[test]
fn a_retry_of_a_job_with_no_history_queues_it_and_gives_it_one() {
    let line = msg("aaa1", &retry("n1"));
    let (_f, ctx) = prompt_ctx("requeue-unjudged", std::slice::from_ref(&line));
    finished(&ctx, "failed", json!({}));
    let mut j = job_of(&ctx);
    j.as_object_mut().unwrap().remove("history");
    fs::write(ctx.p.queue_dir().join(format!("{JOB}.json")), j.to_string()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(rec.names(), ["requeue"]);
    let j = job_of(&ctx);
    assert_eq!(j["state"], "queued");
    assert_eq!(j["history"].as_array().unwrap().len(), 1);
    assert!(w.reply_seen("n1"));
    assert_eq!(replies(&ctx)["lastId"], "aaa1");
    no_topic(&ctx);
}

#[test]
fn a_retry_forged_expired_or_used_up_writes_no_job() {
    let mut forged = retry("n1").into_bytes();
    let at = forged.len() - 12;
    forged[at] = if forged[at] == b'A' { b'B' } else { b'A' };
    let forged = String::from_utf8(forged).unwrap();
    let past = stamp_utc(Utc::now() - TimeDelta::hours(1));
    for (name, sent, more) in [
        ("forged", forged, json!({})),
        ("expired", retry("n1"), json!({ "expires": past })),
        ("used", retry("n1"), json!({"uses": 100_000})),
    ] {
        let line = msg("aaa1", &sent);
        let (_f, ctx) = prompt_ctx(&format!("requeue-{name}"), &[line]);
        finished(&ctx, "failed", json!({}));
        let mut st = replies(&ctx);
        for (k, v) in more.as_object().into_iter().flatten() {
            st["alerts"][AID][k] = v.clone();
        }
        fs::write(ctx.p.replies(), st.to_string()).unwrap();
        let before = job_text(&ctx);
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
        assert!(!rec.names().contains(&"requeue"), "{name}");
        assert_eq!(job_text(&ctx), before, "{name}");
        let lines = log(&ctx, "replies.log");
        assert!(lines[0].starts_with("reply aaa1 refused - "), "{lines:?}");
        no_topic(&ctx);
    }
}

#[test]
fn a_retry_takes_nothing_from_the_message_but_its_act() {
    let more = json!({"mode": "bypassPermissions", "sessionId": "s-2",
        "jobId": "20261015-100000-zz99", "path": "C:/Windows/x.jsonl"});
    let line = msg("aaa1", &reply(AID, "retry", "n1", more));
    let (_f, ctx) = prompt_ctx("requeue-safety", &[line]);
    finished(&ctx, "failed", json!({}));
    let was = job_of(&ctx);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(rec.names(), ["requeue"]);
    let now = job_of(&ctx);
    assert_eq!(now["state"], "queued");
    for field in ["mode", "sessionId", "path", "id"] {
        assert_eq!(now[field], was[field], "{field}");
    }
    no_topic(&ctx);
}

/// Changes the job, or its folder, between the plan and its write.
struct Meddled<'c> {
    ctx: &'c Ctx,
    meddle: fn(&Ctx),
    said: Vec<String>,
}

impl Effects for Meddled<'_> {
    fn act(&mut self, _: &mut WatchState, reply: &Reply) -> Result<(), String> {
        let Reply::Requeue(r) = reply else {
            panic!("another act");
        };
        (self.meddle)(self.ctx);
        let (p, zone) = (Paths::new(&self.ctx.args.root), Zone::Local);
        let got = r.1.run(&p, &r.0, Flavour::Desktop, zone, Utc::now());
        self.said.push(match got {
            Ok(got) => got.say,
            Err(_) => "did not write".to_string(),
        });
        Ok(())
    }
}

#[test]
fn a_job_changed_between_the_plan_and_the_write_is_not_written() {
    fn raised(ctx: &Ctx) {
        let mut j = job_of(ctx);
        j["mode"] = json!("bypassPermissions");
        fs::write(ctx.p.queue_dir().join(format!("{JOB}.json")), j.to_string()).unwrap();
    }
    fn removed(ctx: &Ctx) {
        fs::remove_file(ctx.p.queue_dir().join(format!("{JOB}.json"))).unwrap();
    }
    fn twin(ctx: &Ctx) {
        let dir = ctx.p.queue_dir();
        fs::copy(dir.join(format!("{JOB}.json")), dir.join("twin.json")).unwrap();
    }
    // a folder where the save's temporary file goes
    fn stuck(ctx: &Ctx) {
        let tmp = format!("{JOB}.json.tmp");
        fs::create_dir_all(ctx.p.queue_dir().join(tmp)).unwrap();
    }
    for (name, meddle, want) in [
        (
            "raised",
            raised as fn(&Ctx),
            "#4 is failed now, not as that alert saw it - nothing to retry",
        ),
        ("removed", removed, "#4 is gone - nothing to retry"),
        ("twin", twin, "#4 could not be queued again - nothing done"),
        ("stuck", stuck, "did not write"),
    ] {
        let line = msg("aaa1", &retry("n1"));
        let (_f, ctx) = prompt_ctx(&format!("requeue-{name}"), &[line]);
        finished(&ctx, "failed", json!({}));
        let mut fx = Meddled {
            ctx: &ctx,
            meddle,
            said: Vec::new(),
        };
        let mut w = WatchState::default();
        Poller::default().poll(&ctx, &mut w, 0, &PollArgs::loop_poll(), Utc::now(), &mut fx);
        assert_eq!(fx.said, [want], "{name}");
        assert!(w.reply_seen("n1"), "saved, so never handed over");
        assert!(log(&ctx, "jobs.log").is_empty(), "{name}");
        if name != "removed" {
            assert_eq!(job_of(&ctx)["state"], "failed", "{name}");
        }
        no_topic(&ctx);
    }
}

#[test]
fn a_requeue_counts_against_max_messages() {
    let lines = [
        msg("aaa1", &retry("n1")),
        msg("bbb1", &retry("n2")),
        msg("ccc1", &retry("n3")),
    ];
    let (_f, ctx) = prompt_ctx("requeue-max", &lines);
    finished(&ctx, "failed", json!({}));
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    assert_eq!(walk(&ctx, &mut w, &tick_args(), &mut rec), 2);
    assert_eq!(
        rec.names(),
        ["requeue", "requeue: #4 is queued - nothing to retry"]
    );
    assert_eq!(replies(&ctx)["lastId"], "bbb1");
    no_topic(&ctx);
}

// ------------------------------------------------------------------ a read

fn read(nonce: &str) -> String {
    reply(AID, "read", nonce, json!({}))
}

/// [prompt_ctx] with what is sent captured and `full` as reply.full.
fn read_ctx(name: &str, line: &str, full: bool) -> (Fake, Ctx, std::path::PathBuf) {
    let (fake, mut ctx) = prompt_ctx(name, &[msg("aaa1", line)]);
    let dir = captured(&mut ctx);
    let mut cfg: Value =
        serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
    cfg["reply"]["full"] = json!(full);
    fs::write(ctx.p.config(), cfg.to_string()).unwrap();
    (fake, ctx, dir)
}

#[test]
fn a_read_sends_the_answer_down_or_says_why_and_pushes_nothing() {
    let off = "whole answers are off on the PC - chatnotify -FullText on";
    for (full, said) in [(true, "the whole answer sent again"), (false, off)] {
        let (_f, ctx, dir) = read_ctx(&format!("read-{full}"), &read("n1"), full);
        let mut live = Live::new(&ctx);
        let mut w = WatchState::default();
        assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
        assert!(records(&dir, "join").is_empty(), "no push");
        let down = records(&dir, "down");
        assert_eq!(down.len(), 1);
        let master: Vec<u8> = (0u8..32).collect();
        let sealed = down[0]["body"].as_str().unwrap();
        let body = open_down(sealed, &master, Some(AID), EXPAND_MAX).unwrap();
        let body: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["ref"], AID);
        if full {
            assert_eq!(body["kind"], "reply");
            assert_eq!(body["parts"][0]["s"], "built");
        } else {
            assert_eq!(
                (&body["kind"], &body["act"], &body["ok"], &body["say"]),
                (&json!("ack"), &json!("read"), &json!(false), &json!(said))
            );
        }
        assert_eq!(
            log(&ctx, "replies.log"),
            [
                "reply aaa1 to done: read".to_string(),
                format!("-> read: {said}")
            ]
        );
        assert!(handled(&w, "aaa1") && w.reply_seen("n1"));
        no_topic(&ctx);
    }
}

#[test]
fn a_read_of_a_chat_waiting_on_a_question_sends_the_ask_with_no_step() {
    let asked = json!({"parentUuid": null, "isSidechain": false, "type": "assistant",
        "message": {"role": "assistant", "content": [{"type": "tool_use", "id": "tu-9",
            "name": "AskUserQuestion", "input": {"questions": [{"question": "Which colour?",
            "header": "Colour", "multiSelect": false, "options": [{"label": "Red"},
            {"label": "Blue"}]}]}}]},
        "uuid": "u-ask", "timestamp": stamp_utc(Utc::now()), "sessionId": "s-1"});
    // (a question open, the alert's job): none is the step's
    for (name, open, job) in [
        ("open", true, false),
        ("none", false, false),
        ("job", true, true),
    ] {
        let line = msg("aaa1", &read("n1"));
        let (_f, ctx) = prompt_ctx(&format!("read-ask-{name}"), std::slice::from_ref(&line));
        if job {
            chat_job(&ctx, "needs-input", "s-1", json!({}));
        }
        let mut st = replies(&ctx);
        st["alerts"][AID]["event"] = json!("needs input");
        fs::write(ctx.p.replies(), st.to_string()).unwrap();
        if open {
            let path = Path::new(&ctx.args.root).join("s-1.jsonl");
            let was = fs::read_to_string(&path).unwrap();
            fs::write(&path, format!("{was}{asked}\n")).unwrap();
        }
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
        assert_eq!(rec.names(), [format!("read {AID}")], "{name}");
        no_topic(&ctx);
    }

    // and what goes: whole answers off, so the question alone
    let (_f, ctx, dir) = read_ctx("read-ask-sent", &read("n1"), false);
    let mut st = replies(&ctx);
    st["alerts"][AID]["event"] = json!("needs input");
    fs::write(ctx.p.replies(), st.to_string()).unwrap();
    let path = Path::new(&ctx.args.root).join("s-1.jsonl");
    let was = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("{was}{asked}\n")).unwrap();
    let mut live = Live::new(&ctx);
    assert_eq!(
        live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll()),
        1
    );
    let down = records(&dir, "down");
    assert_eq!(down.len(), 1, "{:?}", log(&ctx, "replies.log"));
    let master: Vec<u8> = (0u8..32).collect();
    let sealed = down[0]["body"].as_str().unwrap();
    let body = open_down(sealed, &master, Some(AID), EXPAND_MAX).unwrap();
    let body: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        (&body["kind"], &body["parts"], &body["ask"]["q"][0]["t"]),
        (&json!("reply"), &json!([]), &json!("Which colour?")),
        "{body}"
    );
    assert!(records(&dir, "join").is_empty(), "no push");
}

#[test]
fn a_read_counts_against_max_messages() {
    let lines = [
        msg("aaa1", &read("n1")),
        msg("bbb1", &read("n2")),
        msg("ccc1", &read("n3")),
    ];
    let (_f, ctx) = prompt_ctx("read-max", &lines);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    assert_eq!(walk(&ctx, &mut w, &tick_args(), &mut rec), 2);
    assert_eq!(rec.names().len(), 2);
    assert_eq!(replies(&ctx)["lastId"], "bbb1");
    no_topic(&ctx);
}

// ---------------------------------------------------------------- a status

#[test]
fn a_status_closes_what_was_answered_and_pushes_the_report() {
    let status = reply(AID, "status", "n1", json!({}));
    let (_f, ctx, dir) = act_ctx("act-status", &status, job_entry());
    job(&ctx, "needs-input");
    let transcript = Path::new(&ctx.args.root).join("s-1.jsonl");
    let typed = json!({"type": "user", "message": {"role": "user", "content": "go on"},
        "uuid": "u-1", "timestamp": stamp_utc(Utc::now())});
    fs::write(&transcript, format!("{typed}\n")).unwrap();
    let mut j = job_of(&ctx);
    j["path"] = json!(transcript.to_str());
    j["endedAt"] = json!(stamp_utc(Utc::now() - TimeDelta::hours(1)));
    fs::write(ctx.p.queue_dir().join(format!("{JOB}.json")), j.to_string()).unwrap();
    let mut live = Live::new(&ctx);
    assert_eq!(
        live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll()),
        1
    );
    assert_eq!(job_of(&ctx)["state"], "skipped");
    assert_eq!(job_of(&ctx)["result"]["reason"], "answered in the chat");
    let said = fs::read_to_string(ctx.p.log_dir().join("replies.log")).unwrap();
    assert!(said.contains("-> chatq \u{00B7} 0 queued"), "{said}");
    assert!(
        !said.contains("#4 "),
        "the closed job is not listed: {said}"
    );
    assert_eq!(records(&dir, "join").len(), 1, "one push");
    let alerts = replies(&ctx)["alerts"].as_object().unwrap().clone();
    let fresh: Vec<&Value> = alerts.iter().filter(|a| a.0 != AID).map(|a| a.1).collect();
    assert_eq!(fresh.len(), 1, "a link about the job");
    assert_eq!(fresh[0]["jobId"], JOB);
    no_topic(&ctx);
}

#[test]
fn a_status_about_a_chat_of_your_own_links_back_to_it() {
    let status = reply(AID, "status", "n1", json!({}));
    let (_f, ctx, dir) = act_ctx("act-status-live", &status, json!({"live": true}));
    let mut live = Live::new(&ctx);
    assert_eq!(
        live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll()),
        1
    );
    assert_eq!(records(&dir, "join").len(), 1);
    let alerts = replies(&ctx)["alerts"].as_object().unwrap().clone();
    let fresh: Vec<&Value> = alerts.iter().filter(|a| a.0 != AID).map(|a| a.1).collect();
    assert_eq!(fresh.len(), 1);
    assert_eq!(fresh[0]["live"], true);
    assert_eq!(fresh[0]["sessionId"], "s-1");
}

#[test]
fn a_status_is_chatqds_with_the_state_only_listening_too() {
    let status = reply(AID, "status", "n1", json!({}));
    let (_f, ctx) = walk_ctx("status-listening", &[msg("aaa1", &status)]);
    fs::write(ctx.p.state(), json!({"listening": true}).to_string()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(rec.names(), ["status"]);
}

#[test]
fn a_status_whose_lane_scan_fails_is_answered_in_words() {
    let line = msg("aaa1", &reply(AID, "status", "n1", json!({})));
    let (_f, ctx) = walk_ctx("status-unscanned", std::slice::from_ref(&line));
    fs::write(ctx.p.state(), json!({"listening": true}).to_string()).unwrap();
    // a queued job's home whose usage cache does not cast, as PowerShell throws
    let home = Path::new(&ctx.args.root).join("home");
    fs::create_dir_all(&home).unwrap();
    let cache = r#"{"cachedUsageUtilization":{"fetchedAtMs":"soon"}}"#;
    fs::write(home.join(".claude.json"), cache).unwrap();
    job(&ctx, "queued");
    let mut j = job_of(&ctx);
    j["home"] = json!(home.to_str());
    fs::write(ctx.p.queue_dir().join(format!("{JOB}.json")), j.to_string()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    let why =
        "cannot status it from here: the queue's limits could not be read in time - ask again";
    assert_eq!(rec.names(), [format!("refused: {why}")]);
    assert!(w.reply_seen("n1"));
}

#[test]
fn a_status_reports_the_saved_lanes_the_usage_and_every_run_going() {
    let status = reply(AID, "status", "n1", json!({}));
    let (_f, mut ctx, _dir) = act_ctx("act-status-full", &status, job_entry());
    ctx.seams.parallel = Some(2);
    job(&ctx, "running");
    let mut j = job_of(&ctx);
    (j["id"], j["seq"]) = (json!("20261015-100001-cd34"), json!(5));
    let second = ctx.p.queue_dir().join("20261015-100001-cd34.json");
    fs::write(second, j.to_string()).unwrap();
    let until = stamp_utc(Utc::now() + TimeDelta::hours(1));
    let lane = json!({"until": until, "type": "five_hour", "source": "probe"});
    fs::write(
        ctx.p.state(),
        json!({"blocked": {"copilot": lane}}).to_string(),
    )
    .unwrap();
    // a provider only overlay.json has a figure for
    let usage = json!({"provider": "Copilot", "source": "live",
        "at": Utc::now().timestamp_millis(), "windows": [{"label": "5h", "percent": 41}]});
    let overlay = json!({"header": {"usage": [usage]}});
    fs::write(ctx.p.overlay(), overlay.to_string()).unwrap();
    let mut live = Live::new(&ctx);
    assert_eq!(
        live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll()),
        1
    );
    let said = fs::read_to_string(ctx.p.log_dir().join("replies.log")).unwrap();
    // the slot count: at 1 the first run alone is named
    assert!(said.contains("running #4 #5"), "{said}");
    // the lanes, in the status line and held against the usage
    assert!(said.to_lowercase().contains("copilot limit"), "{said}");
    assert!(said.contains("Copilot 5h limited"), "{said}");
}

/// The alert [AID] about a job that is gone, its chat typed into since: the
/// act is answered with that, and the push links back to the chat.
#[test]
fn an_act_on_a_gone_job_whose_chat_went_on_links_to_the_chat() {
    for act in ["retry", "moved-on"] {
        let line = msg("aaa1", &reply(AID, act, "n1", json!({})));
        let (_f, mut ctx) = prompt_ctx(&format!("moved-gone-{act}"), &[line]);
        chat_alert(&ctx, json!({"jobId": "20261015-100000-zz99", "seq": 9}));
        let typed = json!({"parentUuid": "u-assistant", "isSidechain": false, "type": "user",
            "message": {"role": "user", "content": "go on"}, "uuid": "u-later",
            "timestamp": stamp_utc(Utc::now() + TimeDelta::seconds(2)), "sessionId": "s-1"});
        let path = Path::new(&ctx.args.root).join("s-1.jsonl");
        let was = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{was}{typed}\n")).unwrap();
        let dir = captured(&mut ctx);
        acted(&ctx, &dir, &mut WatchState::default());
        let alerts = replies(&ctx)["alerts"].as_object().unwrap().clone();
        let fresh: Vec<&Value> = alerts.iter().filter(|a| a.0 != AID).map(|a| a.1).collect();
        assert_eq!(fresh.len(), 1, "{act}: a link");
        assert_eq!(fresh[0]["live"], true, "{act}");
        assert_eq!(fresh[0]["sessionId"], "s-1", "{act}");
    }
}

#[test]
fn a_retry_that_will_not_write_after_the_save_stops_the_walk_with_no_push() {
    let lines = [msg("aaa1", &retry("n1")), msg("bbb1", &retry("n2"))];
    let (_f, mut ctx) = prompt_ctx("requeue-unwritten", &lines);
    finished(&ctx, "failed", json!({}));
    // a folder where the save's temporary file goes
    fs::create_dir_all(ctx.p.queue_dir().join(format!("{JOB}.json.tmp"))).unwrap();
    let dir = captured(&mut ctx);
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    let said = log(&ctx, "replies.log");
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[1].starts_with("reply aaa1: error "), "{said:?}");
    assert!(records(&dir, "join").is_empty(), "no push");
    assert!(w.reply_seen("n1") && !w.reply_seen("n2"));
    assert_eq!(job_of(&ctx)["state"], "failed");
}

/// PowerShell cannot close a job with no `history`, so chatqd says no such
/// thing: it refuses, and the job stays as it is. With one it closes it.
#[test]
fn an_answered_job_with_no_history_is_not_said_closed() {
    for bare in [false, true] {
        let line = msg("aaa1", &reply(AID, "allow", "n1", json!({})));
        let name = format!("requeue-answered-{bare}");
        let (_f, ctx) = prompt_ctx(&name, std::slice::from_ref(&line));
        let ended = stamp_utc(Utc::now() - TimeDelta::hours(1));
        finished(&ctx, "needs-input", json!({ "endedAt": ended }));
        if bare {
            let mut j = job_of(&ctx);
            j.as_object_mut().unwrap().remove("history");
            fs::write(ctx.p.queue_dir().join(format!("{JOB}.json")), j.to_string()).unwrap();
        }
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
        if bare {
            let why = "cannot allow it from here: the job's file has no history";
            assert_eq!(rec.names(), [format!("requeue: {why}")]);
            assert!(w.reply_seen("n1"));
            assert_eq!(job_of(&ctx)["state"], "needs-input");
        } else {
            assert_eq!(rec.names(), ["requeue"]);
            assert_eq!(job_of(&ctx)["state"], "skipped");
        }
    }
}

// ------------------------------------------------------------------ a send

/// The board's handle of [chat_alert]'s chat.
const HANDLE: &str = "abcdef";

/// [chat_alert]'s chat as the board's handle [HANDLE] has it, shown after the
/// chat's last line; `more` goes over the handle's record.
fn board_pick(ctx: &Ctx, more: Value) {
    chat_alert(ctx, json!({}));
    let root = std::path::absolute(&ctx.args.root).unwrap();
    let now = Utc::now();
    let mut p = json!({"kind": "chat", "sessionId": "s-1", "provider": "claude",
        "path": root.join("s-1.jsonl"), "cwd": root.join("work"), "home": null,
        "title": "start the build", "at": stamp_utc(now - TimeDelta::minutes(5)),
        "expires": stamp_utc(now + TimeDelta::hours(1))});
    for (k, v) in more.as_object().into_iter().flatten() {
        p[k] = v.clone();
    }
    let st = json!({"picks": {HANDLE: p}});
    fs::write(ctx.p.replies(), st.to_string()).unwrap();
}

fn send_of(nonce: &str, more: Value) -> String {
    let mut p = json!({"v": 3, "h": HANDLE, "id": "s-1", "text": TEXT});
    for (k, v) in more.as_object().into_iter().flatten() {
        p[k] = v.clone();
    }
    composed(CID, "send", nonce, p)
}

/// A ctx whose ntfy answers `lines`, with [board_pick].
fn send_ctx(name: &str, lines: &[String]) -> (Fake, Ctx) {
    let fake = Fake::body(lines.join("\n").as_bytes());
    let ctx = ctx(name, Some(&fake.base));
    board_pick(&ctx, json!({}));
    (fake, ctx)
}

/// The captured records of one kind, in the order they were made.
fn records(dir: &Path, kind: &str) -> Vec<Value> {
    (1..)
        .map(|n| dir.join(format!("{kind}-{n}.json")))
        .map_while(|p| fs::read_to_string(p).ok())
        .map(|t| serde_json::from_str(&t).unwrap())
        .collect()
}

/// The down topic's messages, opened as the page opens them, without `ts`.
fn downs(dir: &Path) -> Vec<Value> {
    let master: Vec<u8> = (0u8..32).collect();
    records(dir, "down")
        .iter()
        .map(|r| {
            let sealed = r["body"].as_str().unwrap();
            let plain = open_down(sealed, &master, Some(CID), EXPAND_MAX).unwrap();
            let mut body: Value = serde_json::from_str(&plain).unwrap();
            assert!(body.as_object_mut().unwrap().remove("ts").is_some());
            body
        })
        .collect()
}

/// The pushes: Join's, each URL decoded.
fn join_urls(dir: &Path) -> Vec<String> {
    records(dir, "join")
        .iter()
        .map(|r| unescape(r["url"].as_str().unwrap()))
        .collect()
}

#[test]
fn a_send_is_queued_saved_first_then_acked_and_pushed() {
    let (_f, mut ctx) = send_ctx("send-queued", &[msg("aaa1", &send_of("n1", json!({})))]);
    let dir = captured(&mut ctx);
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    assert_eq!(texts(&ctx), [TEXT]);
    assert_eq!(queued(&ctx)[0].0["rule"], "phone");
    let st = replies(&ctx);
    assert_eq!(st["lastId"], "aaa1");
    assert_eq!(st["compose"][0]["act"], "send");
    assert!(st["seen"]["n1"].is_string(), "{st}");
    assert!(handled(&w, "aaa1") && w.reply_seen("n1"));
    let said = "queued #1 for start the build";
    assert_eq!(
        log(&ctx, "replies.log"),
        [
            "compose aaa1 - send abcdef".to_string(),
            format!("-> {said}")
        ]
    );
    assert_eq!(
        downs(&dir),
        [
            json!({"v": 3, "kind": "ack", "ref": CID, "act": "send", "ok": true, "say": said,
            "seq": 1})
        ]
    );
    let push = join_urls(&dir);
    assert_eq!(push.len(), 1, "{push:?}");
    assert!(push[0].contains(said), "{push:?}");
    // about the new job, and with no link to answer it by
    assert!(push[0].contains("notificationId=chatq-s-1"), "{push:?}");
    assert!(!push[0].contains("&url="), "{push:?}");
    no_text(&ctx);
}

#[test]
fn the_same_send_twice_makes_one_job() {
    let one = send_of("n1", json!({}));
    // twice in one batch, then once more in a later poll under another id
    let bodies = [
        [msg("aaa1", &one), msg("bbb1", &one)].join("\n"),
        msg("ccc1", &one),
    ];
    let fake = fake_of(bodies.to_vec());
    let ctx = ctx("send-replay", Some(&fake.base));
    board_pick(&ctx, json!({}));
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    let mut p = Poller::default();
    let t0 = Utc::now();
    let args = PollArgs::loop_poll();
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, t0, &mut rec), 2);
    let later = t0 + TimeDelta::seconds(30);
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, later, &mut rec), 1);
    assert_eq!(rec.names(), ["send"]);
    assert_eq!(texts(&ctx), [TEXT]);
    assert_eq!(replies(&ctx)["compose"].as_array().unwrap().len(), 1);
    no_text(&ctx);
}

#[test]
fn two_seals_of_a_sends_words_make_one_job() {
    let lines = [
        msg("aaa1", &send_of("n1", json!({}))),
        msg("bbb1", &send_of("n2", json!({}))),
    ];
    let (_f, ctx) = send_ctx("send-twice", &lines);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(
        rec.names(),
        [
            "send",
            "send: the same message is already queued as #1 - nothing queued"
        ]
    );
    assert!(w.reply_seen("n2"));
    assert_eq!(texts(&ctx), [TEXT]);
    no_text(&ctx);
}

#[test]
fn a_send_whose_save_is_locked_out_makes_no_job() {
    let line = msg("aaa1", &send_of("n1", json!({})));
    let (_f, ctx) = send_ctx("send-locked", std::slice::from_ref(&line));
    let held = try_lock(&ctx.p.replies_lock()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    let mut p = Poller::default();
    let t0 = Utc::now();
    let args = PollArgs::loop_poll();
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, t0, &mut rec), 0);
    assert!(rec.acts.is_empty() && queued(&ctx).is_empty());
    assert!(!handled(&w, "aaa1") && !w.reply_seen("n1"));
    // the message comes again, and is taken then
    drop(held);
    let later = t0 + TimeDelta::seconds(30);
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, later, &mut rec), 1);
    assert_eq!(texts(&ctx), [TEXT]);
    no_text(&ctx);
}

#[test]
fn a_sends_job_that_will_not_write_after_the_save_is_said_and_not_handed_over() {
    let (_f, mut ctx) = send_ctx("send-no-write", &[msg("aaa1", &send_of("n1", json!({})))]);
    let dir = captured(&mut ctx);
    // a file where the queue folder belongs
    fs::write(ctx.p.queue_dir(), "x").unwrap();
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    assert!(
        handled(&w, "aaa1") && w.reply_seen("n1"),
        "saved all the same"
    );
    let lines = log(&ctx, "replies.log");
    let said = lines.last().unwrap().strip_prefix("-> ").unwrap();
    assert!(said.starts_with("nothing queued: "), "{said}");
    assert_eq!(
        downs(&dir),
        [json!({"v": 3, "kind": "ack", "ref": CID, "act": "send", "ok": false, "say": said})]
    );
    let push = join_urls(&dir);
    assert!(push.len() == 1 && push[0].contains(said), "{push:?}");
    no_text(&ctx);
}

#[test]
fn a_send_powershell_would_refuse_makes_no_job() {
    let line = msg("aaa1", &send_of("n1", json!({})));
    // planned, then refused by the save; then what is never planned
    let mut got = Vec::new();
    for case in ["hour", "off", "expired", "short", "moved"] {
        let (_f, ctx) = send_ctx(&format!("send-refused-{case}"), std::slice::from_ref(&line));
        let mut st = replies(&ctx);
        match case {
            "hour" => {
                let one = json!({"at": stamp_utc(Utc::now()), "act": "send"});
                st["compose"] = vec![one; 20].into();
            }
            "off" => {
                let mut cfg: Value =
                    serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
                cfg["reply"]["compose"] = json!(false);
                fs::write(ctx.p.config(), cfg.to_string()).unwrap();
            }
            "expired" => {
                let past = stamp_utc(Utc::now() - TimeDelta::minutes(1));
                st["picks"][HANDLE]["expires"] = past.into();
            }
            "short" => st["picks"][HANDLE]["sessionId"] = "s-2".into(),
            _ => {
                let past = stamp_utc(Utc::now() - TimeDelta::minutes(30));
                st["picks"][HANDLE]["at"] = past.into();
            }
        }
        fs::write(ctx.p.replies(), st.to_string()).unwrap();
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
        got.push(format!("{case}: {}", rec.names().join(" | ")));
        assert!(queued(&ctx).is_empty(), "{case}");
        no_text(&ctx);
    }
    assert_eq!(
        got,
        [
            "hour: turned send: too many from the phone this hour - nothing done",
            "off: turned send: the PC does not take chats from the phone - chatnotify -Compose on",
            "expired: turned send: that list is out of date - refresh it",
            "short: turned send: that list is out of date - refresh it",
            "moved: send: that chat moved on at the PC - the list is out of date, refresh it"
        ]
    );
}

#[test]
fn a_send_sealed_as_version_1_is_refused() {
    // only a `push` may be `v` 1: the sealed message's opening refuses this
    // one
    let line = msg("aaa1", &send_of("n1", json!({"v": 1})));
    let (_f, ctx) = send_ctx("send-v1", std::slice::from_ref(&line));
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(
        rec.names(),
        ["turned : a message came in that could not be read - nothing done"]
    );
    assert!(queued(&ctx).is_empty());
    no_text(&ctx);
}

// --------------------------------------------------------------- a continue

/// [board_pick]'s chat cut off by the limit, its cut-off record the last one
/// and older than the handle's `at`.
fn cut_off(ctx: &Ctx, extra: Value) {
    let path = std::path::absolute(&ctx.args.root)
        .unwrap()
        .join("s-1.jsonl");
    let mut r = json!({"type": "assistant", "isSidechain": false, "uuid": "lim-1",
        "timestamp": stamp_utc(Utc::now() - TimeDelta::minutes(10)), "sessionId": "s-1",
        "message": {"role": "assistant",
            "content": [{"type": "text", "text": "stopped"}]}});
    for (k, v) in extra.as_object().into_iter().flatten() {
        r[k] = v.clone();
    }
    let mut chat = fs::read_to_string(&path).unwrap();
    chat.push_str(&format!("{r}\n"));
    fs::write(path, chat).unwrap();
}

fn limited() -> Value {
    json!({"isApiErrorMessage": true, "error": "rate_limit",
        "quotaLimits": {"resetsAt": 1_800_000_000}})
}

fn continue_of(nonce: &str) -> String {
    composed(CID, "continue", nonce, json!({"v": 3, "h": HANDLE}))
}

/// [send_ctx] with its chat cut off.
fn continue_ctx(name: &str, lines: &[String]) -> (Fake, Ctx) {
    let (fake, ctx) = send_ctx(name, lines);
    cut_off(&ctx, limited());
    (fake, ctx)
}

const CONTINUED: &str = "continue queued as #1 for start the build - it goes when the limit resets";

#[test]
fn a_continue_is_queued_saved_first_marked_acked_and_pushed() {
    let (_f, mut ctx) = continue_ctx("go-queued", &[msg("aaa1", &continue_of("n1"))]);
    let dir = captured(&mut ctx);
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    assert_eq!(texts(&ctx), [CONTINUE_TEXT]);
    let job = &queued(&ctx)[0].0;
    assert_eq!(job["kind"], "continue");
    assert_eq!(job["rule"], "phone");
    let mark = fs::read_to_string(ctx.p.auto_dir().join("s-1_lim-1.json")).unwrap();
    let mark: Value = serde_json::from_str(&mark).unwrap();
    assert_eq!(mark["answer"], "continue");
    assert_eq!(mark["source"], "phone");
    assert_eq!(mark["sessionId"], "s-1");
    assert_eq!(mark["seq"], json!([1]));
    let st = replies(&ctx);
    assert_eq!(st["compose"][0]["act"], "continue");
    assert!(st["seen"]["n1"].is_string(), "{st}");
    assert!(handled(&w, "aaa1") && w.reply_seen("n1"));
    assert_eq!(
        log(&ctx, "replies.log"),
        [
            "compose aaa1 - continue abcdef".to_string(),
            format!("-> {CONTINUED}")
        ]
    );
    assert_eq!(
        downs(&dir),
        [
            json!({"v": 3, "kind": "ack", "ref": CID, "act": "continue", "ok": true,
            "say": CONTINUED, "seq": 1})
        ]
    );
    let push = join_urls(&dir);
    assert!(push.len() == 1 && push[0].contains(CONTINUED), "{push:?}");
    assert!(!push[0].contains("&url="), "{push:?}");
    no_topic(&ctx);
}

#[test]
fn the_same_continue_twice_makes_one_job() {
    let one = continue_of("n1");
    // twice in one batch, then once more in a later poll under another id
    let bodies = [
        [msg("aaa1", &one), msg("bbb1", &one)].join("\n"),
        msg("ccc1", &one),
    ];
    let fake = fake_of(bodies.to_vec());
    let ctx = ctx("go-replay", Some(&fake.base));
    board_pick(&ctx, json!({}));
    cut_off(&ctx, limited());
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    let mut p = Poller::default();
    let t0 = Utc::now();
    let args = PollArgs::loop_poll();
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, t0, &mut rec), 2);
    let later = t0 + TimeDelta::seconds(30);
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, later, &mut rec), 1);
    // the busy check would hide a broken replay check in the job count alone
    assert_eq!(rec.names(), ["send"]);
    assert_eq!(replies(&ctx)["compose"].as_array().unwrap().len(), 1);
    assert_eq!(texts(&ctx), [CONTINUE_TEXT]);
    no_topic(&ctx);
}

/// A second continue of a chat finds the first one's job, and says so.
#[test]
fn a_second_continue_of_a_chat_is_refused_in_words() {
    let lines = [
        msg("aaa1", &continue_of("n1")),
        msg("bbb1", &continue_of("n2")),
    ];
    let (_f, ctx) = continue_ctx("go-twice", &lines);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(
        rec.names(),
        [
            "send",
            "send: #1 is queued for that chat already - nothing queued"
        ]
    );
    assert!(w.reply_seen("n1") && w.reply_seen("n2"));
    assert_eq!(texts(&ctx), [CONTINUE_TEXT]);
    no_topic(&ctx);
}

#[test]
fn a_continue_whose_save_is_locked_out_makes_no_job() {
    let line = msg("aaa1", &continue_of("n1"));
    let (_f, ctx) = continue_ctx("go-locked", std::slice::from_ref(&line));
    let held = try_lock(&ctx.p.replies_lock()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    let mut p = Poller::default();
    let t0 = Utc::now();
    let args = PollArgs::loop_poll();
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, t0, &mut rec), 0);
    assert!(rec.acts.is_empty() && queued(&ctx).is_empty());
    assert!(!ctx.p.auto_dir().exists() && !w.reply_seen("n1"));
    // the message comes again, and is taken then
    drop(held);
    let later = t0 + TimeDelta::seconds(30);
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, later, &mut rec), 1);
    assert_eq!(texts(&ctx), [CONTINUE_TEXT]);
    no_topic(&ctx);
}

#[test]
fn a_continues_job_that_will_not_write_after_the_save_is_said_and_marks_nothing() {
    let (_f, mut ctx) = continue_ctx("go-no-write", &[msg("aaa1", &continue_of("n1"))]);
    let dir = captured(&mut ctx);
    // a file where the queue folder belongs
    fs::write(ctx.p.queue_dir(), "x").unwrap();
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    assert!(w.reply_seen("n1"), "saved all the same");
    let lines = log(&ctx, "replies.log");
    let said = lines.last().unwrap().strip_prefix("-> ").unwrap();
    assert!(said.starts_with("nothing queued: "), "{said}");
    assert_eq!(downs(&dir)[0]["ok"], false);
    assert!(!ctx.p.auto_dir().exists(), "no job, no mark");
    no_topic(&ctx);
}

#[test]
fn a_cut_off_that_cannot_be_marked_for_its_folder_says_nothing_of_it() {
    let (_f, mut ctx) = continue_ctx("go-no-mark", &[msg("aaa1", &continue_of("n1"))]);
    captured(&mut ctx);
    fs::write(ctx.p.auto_dir(), "x").unwrap();
    Live::new(&ctx).poll(&mut WatchState::default(), 0, &PollArgs::loop_poll());
    assert_eq!(texts(&ctx), [CONTINUE_TEXT]);
    assert_eq!(
        log(&ctx, "replies.log"),
        [
            "compose aaa1 - continue abcdef".to_string(),
            format!("-> {CONTINUED}")
        ]
    );
}

#[test]
fn a_continue_of_a_chat_that_moved_on_is_refused_in_words() {
    let line = msg("aaa1", &continue_of("n1"));
    let (_f, ctx) = continue_ctx("go-moved", std::slice::from_ref(&line));
    let mut st = replies(&ctx);
    st["picks"][HANDLE]["at"] = stamp_utc(Utc::now() - TimeDelta::minutes(30)).into();
    fs::write(ctx.p.replies(), st.to_string()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(
        rec.names(),
        ["send: that chat moved on at the PC - the list is out of date, refresh it"]
    );
    assert!(w.reply_seen("n1"));
    assert!(queued(&ctx).is_empty() && !ctx.p.auto_dir().exists());
    no_topic(&ctx);
}

/// The chat's last record turns into one that cannot be read between the plan
/// and the job: the job stands, and the line about the mark comes before the
/// words.
#[test]
fn a_cut_off_that_will_not_read_is_said_before_the_words() {
    use crate::watch::replyact::Phone;
    struct Turned<'h, 'c, 'x>(Phone<'h, 'c>, &'x Ctx);
    impl Effects for Turned<'_, '_, '_> {
        fn act(&mut self, w: &mut WatchState, reply: &Reply) -> Result<(), String> {
            cut_off(
                self.1,
                json!({"isApiErrorMessage": true, "apiErrorStatus": "abc"}),
            );
            self.0.act(w, reply)
        }
    }
    let (_f, mut ctx) = continue_ctx("go-unread", &[msg("aaa1", &continue_of("n1"))]);
    captured(&mut ctx);
    let mut live = Live::new(&ctx);
    let phone = Phone {
        live: &mut live,
        quick: false,
        job: None,
    };
    let mut fx = Turned(phone, &ctx);
    let args = PollArgs::loop_poll();
    Poller::default().poll(
        &ctx,
        &mut WatchState::default(),
        0,
        &args,
        Utc::now(),
        &mut fx,
    );
    assert_eq!(texts(&ctx), [CONTINUE_TEXT]);
    let lines = log(&ctx, "replies.log");
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(
        lines[1].starts_with("continue #1: its cut-off not marked - "),
        "{lines:?}"
    );
    assert_eq!(lines[2], format!("-> {CONTINUED}"));
}

#[test]
fn a_send_with_a_forged_tag_writes_nothing() {
    let mut forged = send_of("n1", json!({})).into_bytes();
    let at = forged.len() - 12;
    forged[at] = if forged[at] == b'A' { b'B' } else { b'A' };
    let forged = String::from_utf8(forged).unwrap();
    let (_f, ctx) = send_ctx("send-forged", &[msg("aaa1", &forged)]);
    let before = fs::read_to_string(ctx.p.replies()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert!(rec.acts.is_empty(), "{:?}", rec.names());
    assert!(!w.reply_seen("n1"));
    // no more than where polling got to
    let before: Value = serde_json::from_str(&before).unwrap();
    let after = replies(&ctx);
    assert_eq!(after["picks"], before["picks"]);
    assert_eq!(after["seen"], json!({}));
    assert_eq!(after["compose"], json!([]));
    assert!(
        after["down"].is_null() && after["hotUntil"].is_null(),
        "{after}"
    );
    assert!(!ctx.p.queue_dir().exists(), "nothing written");
    // junk, refused at its tag: the line that says so, and no step
    let lines = log(&ctx, "replies.log");
    assert!(
        lines.len() == 1 && lines[0].contains(" aaa1 refused - "),
        "{lines:?}"
    );
    no_text(&ctx);
}

#[test]
fn a_send_with_the_days_down_messages_used_is_pushed_and_not_acked() {
    let (_f, mut ctx) = send_ctx("send-no-budget", &[msg("aaa1", &send_of("n1", json!({})))]);
    let dir = captured(&mut ctx);
    let mut st = replies(&ctx);
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    st["down"] = json!({"day": day, "full": 150, "other": 50});
    fs::write(ctx.p.replies(), st.to_string()).unwrap();
    let mut live = Live::new(&ctx);
    live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll());
    assert!(downs(&dir).is_empty(), "no ack");
    assert_eq!(join_urls(&dir).len(), 1);
    assert_eq!(texts(&ctx), [TEXT]);
    assert_eq!(
        log(&ctx, "replies.log")[1],
        "compose aaa1 - no answer: the day's down messages are used (reply.downPerDay)"
    );
}

#[test]
fn a_sends_rate_limit_count_toasts_once_a_day() {
    let lines = [
        msg("aaa1", &send_of("n1", json!({"rl": 3}))),
        msg(
            "bbb1",
            &send_of("n2", json!({"rl": 2, "text": "and once more"})),
        ),
    ];
    let (_f, mut ctx) = send_ctx("send-rl", &lines);
    let dir = captured(&mut ctx);
    let mut live = Live::new(&ctx);
    let mut w = WatchState::default();
    live.poll(&mut w, 0, &PollArgs::loop_poll());
    assert_eq!(texts(&ctx).len(), 2);
    let ours: Vec<Value> = records(&dir, "toast")
        .into_iter()
        .filter(|t| t["title"] == "Phone replies rate limited")
        .collect();
    assert_eq!(ours.len(), 1, "{ours:?}");
    assert!(
        ours[0]["text"].as_str().unwrap().contains(" 3 time(s) "),
        "{ours:?}"
    );
    let logged = log(&ctx, "replies.log");
    let limited = |l: &&String| l.starts_with("the phone was rate limited");
    assert_eq!(logged.iter().filter(limited).count(), 2, "{logged:?}");
}

// ------------------------------------------------------------------ a new chat

/// The name the phone gives a new chat, and its folder's: neither goes in a
/// push.
const NAME: &str = "Quarterly figures";
const FOLDER: &str = "acme-payroll";

// A new chat's folders are Windows paths: off Windows
// [chatq_core::phonejob::plan_new_chat] plans none and every `new` is the
// step's, so the tests of one chatqd takes are Windows'.

/// The handle [HANDLE] as the board has a folder, [FOLDER] in the sandbox;
/// `more` goes over its record.
fn folder_pick(ctx: &Ctx, more: Value) {
    let root = std::path::absolute(&ctx.args.root).unwrap();
    fs::create_dir_all(root.join(FOLDER)).unwrap();
    let now = Utc::now();
    let mut p = json!({"kind": "folder", "cwd": root.join(FOLDER), "title": FOLDER,
        "at": stamp_utc(now - TimeDelta::minutes(5)),
        "expires": stamp_utc(now + TimeDelta::hours(1))});
    for (k, v) in more.as_object().into_iter().flatten() {
        p[k] = v.clone();
    }
    let st = json!({"picks": {HANDLE: p}});
    fs::write(ctx.p.replies(), st.to_string()).unwrap();
}

/// A `new` as the page sends it; a null in `more` leaves the field out.
fn new_of(nonce: &str, more: Value) -> String {
    let mut p = json!({"v": 3, "h": HANDLE, "name": NAME, "text": TEXT});
    for (k, v) in more.as_object().into_iter().flatten() {
        p[k] = v.clone();
    }
    p.as_object_mut().unwrap().retain(|_, v| !v.is_null());
    composed(CID, "new", nonce, p)
}

/// A ctx whose ntfy answers `lines`, with [folder_pick].
fn new_ctx(name: &str, lines: &[String]) -> (Fake, Ctx) {
    let fake = Fake::body(lines.join("\n").as_bytes());
    let ctx = ctx(name, Some(&fake.base));
    folder_pick(&ctx, json!({}));
    (fake, ctx)
}

/// The one push holds neither the new chat's name nor its folder.
#[cfg(windows)]
fn push_names_nothing(dir: &Path, more: &[&str]) -> String {
    let push = join_urls(dir);
    assert_eq!(push.len(), 1, "{push:?}");
    for word in [NAME, "Quarterly", FOLDER, "payroll"].iter().chain(more) {
        assert!(!push[0].contains(word), "{word}: {push:?}");
    }
    push.into_iter().next().unwrap()
}

#[cfg(windows)]
#[test]
fn a_new_chat_is_queued_saved_first_then_acked_and_pushed() {
    let (_f, mut ctx) = new_ctx("new-queued", &[msg("aaa1", &new_of("n1", json!({})))]);
    let dir = captured(&mut ctx);
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    assert_eq!(texts(&ctx), [TEXT]);
    let j = &queued(&ctx)[0].0;
    assert_eq!((&j["kind"], &j["rule"]), (&json!("new"), &json!("phone")));
    assert_eq!((&j["title"], &j["mode"]), (&json!(NAME), &json!("default")));
    let root = std::path::absolute(&ctx.args.root).unwrap();
    assert_eq!(j["cwd"], root.join(FOLDER).to_string_lossy().as_ref());
    assert!(j["home"].is_null() && j["titleHeld"].is_null(), "{j}");
    let st = replies(&ctx);
    assert_eq!(st["lastId"], "aaa1");
    assert_eq!(st["compose"][0]["act"], "new");
    assert!(st["seen"]["n1"].is_string(), "{st}");
    assert!(handled(&w, "aaa1") && w.reply_seen("n1"));
    let said = format!("new chat \"{NAME}\" queued as #1 in {FOLDER} - runs in default");
    assert_eq!(
        log(&ctx, "replies.log"),
        [
            "compose aaa1 - new abcdef".to_string(),
            format!("-> {said}")
        ]
    );
    assert_eq!(
        downs(&dir),
        [
            json!({"v": 3, "kind": "ack", "ref": CID, "act": "new", "ok": true, "say": said,
            "seq": 1})
        ]
    );
    let push = push_names_nothing(&dir, &[]);
    assert!(
        push.contains("new chat queued as #1 - runs in default"),
        "{push}"
    );
    // about the new job, and with no link to answer it by
    let sid = &j["sessionId"].as_str().unwrap()[..12];
    assert!(
        push.contains(&format!("notificationId=chatq-{sid}")),
        "{push}"
    );
    assert!(!push.contains("&url="), "{push}");
    no_text(&ctx);
}

#[cfg(windows)]
#[test]
fn a_new_chat_takes_its_folder_from_the_handle_and_its_mode_from_config() {
    let more = json!({"cwd": "C:/Windows", "mode": "bypassPermissions", "model": "opus",
        "path": "C:/Windows/x.jsonl", "sessionId": "s-2", "home": "C:/Windows",
        "files": [{"name": "a.txt", "data": "aGk="}]});
    let (_f, ctx) = new_ctx("new-safety", &[msg("aaa1", &new_of("n1", more))]);
    let mut cfg: Value =
        serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
    cfg["reply"]["newMode"] = json!("bypassPermissions");
    cfg["reply"]["maxMode"] = json!("acceptEdits");
    fs::write(ctx.p.config(), cfg.to_string()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(texts(&ctx), [TEXT]);
    let j = &queued(&ctx)[0].0;
    let root = std::path::absolute(&ctx.args.root).unwrap();
    assert_eq!(j["cwd"], root.join(FOLDER).to_string_lossy().as_ref());
    assert_eq!(j["mode"], "acceptEdits");
    assert_ne!(j["sessionId"], "s-2");
    assert!(j["runModel"].is_null() && j["home"].is_null(), "{j}");
    let path = j["path"].as_str().unwrap();
    assert!(!path.contains("Windows\\x.jsonl"), "{path}");
    let id = j["id"].as_str().unwrap();
    assert!(!ctx.p.queue_dir().join(id).exists(), "no files");
    no_text(&ctx);
}

#[cfg(windows)]
#[test]
fn a_new_chat_with_no_name_is_held_under_a_neutral_one() {
    let line = msg("aaa1", &new_of("n1", json!({"name": null})));
    let (_f, mut ctx) = new_ctx("new-held", &[line]);
    let dir = captured(&mut ctx);
    Live::new(&ctx).poll(&mut WatchState::default(), 0, &PollArgs::loop_poll());
    let j = &queued(&ctx)[0].0;
    let title = j["title"].as_str().unwrap();
    assert!(
        title.starts_with("phone chat ") && title.len() == 16,
        "{title}"
    );
    assert_eq!(j["titleHeld"], true);
    let marks: Value =
        serde_json::from_str(&fs::read_to_string(ctx.p.held_titles()).unwrap()).unwrap();
    assert_eq!(marks[j["sessionId"].as_str().unwrap()]["title"], title);
    push_names_nothing(&dir, &["phone chat"]);
}

#[cfg(windows)]
#[test]
fn the_same_new_twice_makes_one_chat() {
    let one = new_of("n1", json!({}));
    let bodies = [
        [msg("aaa1", &one), msg("bbb1", &one)].join("\n"),
        msg("ccc1", &one),
    ];
    let fake = fake_of(bodies.to_vec());
    let ctx = ctx("new-replay", Some(&fake.base));
    folder_pick(&ctx, json!({}));
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    let mut p = Poller::default();
    let t0 = Utc::now();
    let args = PollArgs::loop_poll();
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, t0, &mut rec), 2);
    let later = t0 + TimeDelta::seconds(30);
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, later, &mut rec), 1);
    assert_eq!(rec.names(), ["send"]);
    assert_eq!(texts(&ctx), [TEXT]);
    assert_eq!(replies(&ctx)["compose"].as_array().unwrap().len(), 1);
    no_text(&ctx);
}

#[cfg(windows)]
#[test]
fn a_new_chat_whose_save_is_locked_out_makes_no_job() {
    let line = msg("aaa1", &new_of("n1", json!({})));
    let (_f, ctx) = new_ctx("new-locked", std::slice::from_ref(&line));
    let held = try_lock(&ctx.p.replies_lock()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    let mut p = Poller::default();
    let t0 = Utc::now();
    let args = PollArgs::loop_poll();
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, t0, &mut rec), 0);
    assert!(rec.acts.is_empty() && queued(&ctx).is_empty());
    assert!(!handled(&w, "aaa1") && !w.reply_seen("n1"));
    drop(held);
    let later = t0 + TimeDelta::seconds(30);
    assert_eq!(p.poll(&ctx, &mut w, 0, &args, later, &mut rec), 1);
    assert_eq!(texts(&ctx), [TEXT]);
    no_text(&ctx);
}

#[cfg(windows)]
#[test]
fn a_new_chats_job_that_will_not_write_after_the_save_is_said_and_not_handed_over() {
    let (_f, mut ctx) = new_ctx("new-no-write", &[msg("aaa1", &new_of("n1", json!({})))]);
    let dir = captured(&mut ctx);
    // a file where the queue folder belongs
    fs::write(ctx.p.queue_dir(), "x").unwrap();
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    assert!(
        handled(&w, "aaa1") && w.reply_seen("n1"),
        "saved all the same"
    );
    let lines = log(&ctx, "replies.log");
    let said = lines.last().unwrap().strip_prefix("-> ").unwrap();
    assert!(said.starts_with("nothing queued: "), "{said}");
    assert_eq!(
        downs(&dir),
        [json!({"v": 3, "kind": "ack", "ref": CID, "act": "new", "ok": false, "say": said})]
    );
    // the words can name a path: the push says it in words of its own
    let why = said.strip_prefix("nothing queued: ").unwrap();
    let push = push_names_nothing(&dir, &[why]);
    assert!(
        push.contains("no new chat queued - the folder could not be used"),
        "{push}"
    );
    no_text(&ctx);
}

#[test]
fn a_new_chat_powershell_would_refuse_makes_no_job() {
    let line = msg("aaa1", &new_of("n1", json!({})));
    // planned, then refused by the save; then what is never planned
    let mut got = Vec::new();
    for case in [
        "sixth", "changes", "off", "expired", "kind", "gone", "share", "held", "empty",
    ] {
        let line = match case {
            "empty" => msg("aaa1", &new_of("n1", json!({"text": "  "}))),
            "held" => msg("aaa1", &new_of("n1", json!({"name": null}))),
            _ => line.clone(),
        };
        let (_f, ctx) = new_ctx(&format!("new-refused-{case}"), std::slice::from_ref(&line));
        let mut st = replies(&ctx);
        let counted = |act: &str, n: usize| {
            let one = json!({"at": stamp_utc(Utc::now()), "act": act});
            Value::from(vec![one; n])
        };
        match case {
            "sixth" => st["compose"] = counted("new", 5),
            "changes" => st["compose"] = counted("send", 20),
            "off" => {
                let mut cfg: Value =
                    serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
                cfg["reply"]["compose"] = json!(false);
                fs::write(ctx.p.config(), cfg.to_string()).unwrap();
            }
            "expired" => {
                let past = stamp_utc(Utc::now() - TimeDelta::minutes(1));
                st["picks"][HANDLE]["expires"] = past.into();
            }
            "kind" => st["picks"][HANDLE]["kind"] = "chat".into(),
            "gone" => {
                let gone = if cfg!(windows) {
                    "C:\\no\\such\\folder-of-chatq"
                } else {
                    "/no/such/folder-of-chatq"
                };
                st["picks"][HANDLE]["cwd"] = gone.into();
            }
            // a share is a path on Windows alone
            "share" if !cfg!(windows) => continue,
            "share" => st["picks"][HANDLE]["cwd"] = "\\\\localhost\\nowhere".into(),
            // the neutral title's mark could not be written
            "held" => fs::write(ctx.p.held_titles(), "[1]").unwrap(),
            _ => {}
        }
        fs::write(ctx.p.replies(), st.to_string()).unwrap();
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
        got.push(format!("{case}: {}", rec.names().join(" | ")));
        assert!(queued(&ctx).is_empty(), "{case}");
        no_text(&ctx);
    }
    let want: Vec<&str> = [
        "sixth: turned new: too many from the phone this hour - nothing done",
        "changes: turned new: too many from the phone this hour - nothing done",
        "off: turned new: the PC does not take chats from the phone - chatnotify -Compose on",
        "expired: turned new: that list is out of date - refresh it",
        "kind: turned new: that list is out of date - refresh it",
        "gone: send: that folder is gone - nothing queued",
        "share: send: that folder is gone - nothing queued",
        "held: send: nothing queued: a held-titles.json it cannot rewrite",
        "empty: send: an empty message - nothing queued",
    ]
    .into_iter()
    .filter(|l| cfg!(windows) || !l.starts_with("share:"))
    .collect();
    assert_eq!(got, want);
}

#[test]
fn a_new_chat_with_a_forged_tag_writes_nothing() {
    let mut forged = new_of("n1", json!({})).into_bytes();
    let at = forged.len() - 12;
    forged[at] = if forged[at] == b'A' { b'B' } else { b'A' };
    let forged = String::from_utf8(forged).unwrap();
    let (_f, ctx) = new_ctx("new-forged", &[msg("aaa1", &forged)]);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert!(rec.acts.is_empty(), "{:?}", rec.names());
    assert!(!w.reply_seen("n1"));
    let after = replies(&ctx);
    assert_eq!(after["seen"], json!({}));
    assert_eq!(after["compose"], json!([]));
    assert!(!ctx.p.queue_dir().exists(), "nothing written");
    no_text(&ctx);
}

#[cfg(windows)]
#[test]
fn a_new_chat_with_the_days_down_messages_used_is_pushed_and_not_acked() {
    let (_f, mut ctx) = new_ctx("new-no-budget", &[msg("aaa1", &new_of("n1", json!({})))]);
    let dir = captured(&mut ctx);
    let mut st = replies(&ctx);
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    st["down"] = json!({"day": day, "full": 150, "other": 50});
    fs::write(ctx.p.replies(), st.to_string()).unwrap();
    let mut live = Live::new(&ctx);
    live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll());
    assert!(downs(&dir).is_empty(), "no ack");
    push_names_nothing(&dir, &[]);
    assert_eq!(texts(&ctx), [TEXT]);
    assert_eq!(
        log(&ctx, "replies.log")[1],
        "compose aaa1 - no answer: the day's down messages are used (reply.downPerDay)"
    );
}

// ------------------------------------------ the board's status and answer

fn board_status(nonce: &str, more: Value) -> String {
    let mut p = json!({"v": 3});
    for (k, v) in more.as_object().into_iter().flatten() {
        p[k] = v.clone();
    }
    composed(CID, "status", nonce, p)
}

/// The one ack sent down, whose words must be replies.log's last (there on one
/// line: a status has a second one where this PC has a usage to tell).
fn one_ack(ctx: &Ctx, dir: &Path, act: &str, ok: bool) -> String {
    let lines = log(ctx, "replies.log");
    let said = lines.last().unwrap().strip_prefix("-> ");
    let said = said.unwrap_or_else(|| panic!("{lines:?}")).to_string();
    let mut acks = downs(dir);
    for a in &mut acks {
        a["say"] = json!(a["say"].as_str().unwrap().replace('\n', " "));
    }
    assert_eq!(
        acks,
        [json!({"v": 3, "kind": "ack", "ref": CID, "act": act, "ok": ok, "say": said})]
    );
    said
}

/// `status` closes nothing of the board's and pushes nothing: the report is
/// the ack's words, with replies to compose off too.
#[test]
fn a_boards_status_is_acked_with_the_report_and_never_pushed() {
    for (name, compose) in [("board-status", true), ("board-status-off", false)] {
        let line = msg("aaa1", &board_status("n1", json!({})));
        let (_f, mut ctx) = send_ctx(name, &[line]);
        let dir = captured(&mut ctx);
        let mut cfg: Value =
            serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
        cfg["reply"]["compose"] = json!(compose);
        fs::write(ctx.p.config(), cfg.to_string()).unwrap();
        let mut w = WatchState::default();
        let mut live = Live::new(&ctx);
        assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
        let said = one_ack(&ctx, &dir, "status", true);
        assert!(said.starts_with("chatq \u{00B7} 0 queued"), "{said}");
        assert_eq!(log(&ctx, "replies.log")[0], "compose aaa1 - status");
        assert!(join_urls(&dir).is_empty(), "no push");
        assert_eq!(replies(&ctx)["compose"][0]["act"], "status");
        assert!(w.reply_seen("n1"));
    }
}

#[test]
fn a_boards_status_with_the_days_down_messages_used_does_nothing() {
    let line = msg("aaa1", &board_status("n1", json!({})));
    let (_f, mut ctx) = send_ctx("board-status-spent", &[line]);
    let dir = captured(&mut ctx);
    let mut st = replies(&ctx);
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    st["down"] = json!({"day": day, "full": 150, "other": 50});
    fs::write(ctx.p.replies(), st.to_string()).unwrap();
    let mut live = Live::new(&ctx);
    let mut w = WatchState::default();
    live.poll(&mut w, 0, &PollArgs::loop_poll());
    assert!(downs(&dir).is_empty() && join_urls(&dir).is_empty());
    assert_eq!(
        log(&ctx, "replies.log"),
        [
            "compose aaa1 - status",
            "compose aaa1 - no answer: the day's down messages are used (reply.downPerDay)"
        ]
    );
    assert!(w.reply_seen("n1"), "saved all the same");
}

#[test]
fn a_boards_status_whose_lane_scan_fails_is_answered_in_words() {
    let line = msg("aaa1", &board_status("n1", json!({})));
    let (_f, ctx) = send_ctx("board-status-unscanned", std::slice::from_ref(&line));
    fs::write(ctx.p.state(), json!({"listening": true}).to_string()).unwrap();
    // as for an alert's: a usage cache that does not cast
    let home = Path::new(&ctx.args.root).join("home");
    fs::create_dir_all(&home).unwrap();
    let cache = r#"{"cachedUsageUtilization":{"fetchedAtMs":"soon"}}"#;
    fs::write(home.join(".claude.json"), cache).unwrap();
    job(&ctx, "queued");
    let mut j = job_of(&ctx);
    j["home"] = json!(home.to_str());
    fs::write(ctx.p.queue_dir().join(format!("{JOB}.json")), j.to_string()).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    let why =
        "cannot status it from here: the queue's limits could not be read in time - ask again";
    assert_eq!(rec.names(), [format!("board status: {why}")]);
    assert!(w.reply_seen("n1"));
}

#[test]
fn a_boards_status_sent_twice_is_answered_once() {
    let one = board_status("n1", json!({}));
    let lines = [msg("aaa1", &one), msg("bbb1", &one)];
    let (_f, mut ctx) = send_ctx("board-status-twice", &lines);
    let dir = captured(&mut ctx);
    let mut live = Live::new(&ctx);
    live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll());
    assert_eq!(downs(&dir).len(), 1);
    assert_eq!(replies(&ctx)["compose"].as_array().unwrap().len(), 1);
}

/// The acts' names are matched in any case, as PowerShell's `switch` does,
/// and a send after one is still chatqd's.
#[test]
fn a_send_after_a_status_and_a_push_in_capitals_starts_no_step() {
    let lines = [
        msg("aaa1", &composed(CID, "STATUS", "n1", json!({"v": 3}))),
        msg(
            "bbb1",
            &composed(CID, "PUSH", "n2", json!({"v": 3, "op": "nope"})),
        ),
        msg("ccc1", &send_of("n3", json!({}))),
    ];
    let (_f, ctx) = send_ctx("board-status-then-send", &lines);
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(
        rec.names(),
        ["board STATUS", &format!("push {CID}: nope"), "send"]
    );
}

// ------------------------------------------------ the board's job buttons

/// [board_pick] as the handle of job #4 in `state`, and the board's button
/// `act` on it.
fn board_job(
    name: &str,
    act: &str,
    state: &str,
    n: Value,
) -> (Fake, Ctx, std::path::PathBuf, String) {
    let message = composed(CID, act, "n1", json!({"v": 3, "h": HANDLE, "n": n}));
    let fake = Fake::body(msg("aaa1", &message).as_bytes());
    let mut ctx = ctx(name, Some(&fake.base));
    board_pick(
        &ctx,
        json!({"kind": "job", "jobId": JOB, "seq": 4, "mark": format!("1|{state}|")}),
    );
    job(&ctx, state);
    let mut j = job_of(&ctx);
    j["seq"] = json!(4);
    j["attempts"] = json!(1);
    j["endedAt"] = Value::Null;
    j["history"] = json!([]);
    fs::write(ctx.p.queue_dir().join(format!("{JOB}.json")), j.to_string()).unwrap();
    let dir = captured(&mut ctx);
    (fake, ctx, dir, message)
}

#[test]
fn a_boards_skip_is_acked_by_its_number_and_pushed_with_a_link() {
    let (_f, ctx, dir, _) = board_job("board-skip", "skip", "queued", json!(4));
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    assert_eq!(job_of(&ctx)["state"], "skipped");
    assert_eq!(
        downs(&dir),
        [
            json!({"v": 3, "kind": "ack", "ref": CID, "act": "skip", "ok": true,
            "say": "#4 skipped", "seq": 4})
        ]
    );
    let push = join_urls(&dir);
    assert_eq!(push.len(), 1, "{push:?}");
    assert!(push[0].contains("&url="), "{push:?}");
}

#[test]
fn a_boards_button_naming_a_fraction_reads_it_as_powershells_int() {
    let (_f, ctx, _dir, _) = board_job("board-skip-n", "skip", "queued", json!(4.5));
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(rec.names(), ["board skip"]);
    assert!(w.reply_seen("n1"));
}

#[test]
fn a_boards_stop_that_will_not_write_after_the_save_is_not_handed_over() {
    let (_f, ctx, dir, _) = board_job("board-stop-stuck", "stop", "running", json!(4));
    // a folder where the save's temporary file goes
    fs::create_dir_all(ctx.p.queue_dir().join(format!("{JOB}.cancel.tmp"))).unwrap();
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    let said = log(&ctx, "replies.log");
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[1].starts_with("reply aaa1: error "), "{said:?}");
    assert!(downs(&dir).is_empty() && join_urls(&dir).is_empty());
    assert!(w.reply_seen("n1") && handled(&w, "aaa1"));
}

/// The job changes, or goes, between the plan and its write.
#[test]
fn a_boards_button_on_a_job_changed_since_the_plan_writes_nothing() {
    use crate::watch::replyact::Phone;
    struct Turned<'h, 'c, 'x>(Phone<'h, 'c>, &'x Ctx, Option<&'static str>);
    impl Effects for Turned<'_, '_, '_> {
        fn act(&mut self, w: &mut WatchState, reply: &Reply) -> Result<(), String> {
            let file = self.1.p.queue_dir().join(format!("{JOB}.json"));
            match self.2 {
                Some(state) => {
                    let mut j = job_of(self.1);
                    j["state"] = json!(state);
                    fs::write(file, j.to_string()).unwrap();
                }
                None => fs::remove_file(file).unwrap(),
            }
            self.0.act(w, reply)
        }
    }
    for (act, was, is, want) in [
        (
            "now",
            "queued",
            Some("running"),
            "#4 is running - send now is for a queued job",
        ),
        ("now", "queued", None, "#4 is gone - nothing to now"),
        (
            "skip",
            "queued",
            Some("running"),
            "#4 is running now - the list is out of date, refresh it",
        ),
        ("skip", "queued", None, "#4 is gone - nothing to skip"),
        ("stop", "running", Some("done"), "#4 had already ended"),
        ("stop", "running", None, "#4 is gone - nothing to stop"),
    ] {
        let name = format!("board-turned-{act}-{}", is.unwrap_or("gone"));
        let (_f, ctx, dir, _) = board_job(&name, act, was, json!(4));
        let mut live = Live::new(&ctx);
        let phone = Phone {
            live: &mut live,
            quick: false,
            job: None,
        };
        let mut fx = Turned(phone, &ctx, is);
        let mut w = WatchState::default();
        let args = PollArgs::loop_poll();
        Poller::default().poll(&ctx, &mut w, 0, &args, Utc::now(), &mut fx);
        let ack = downs(&dir);
        assert_eq!(ack.len(), 1, "{name}: {ack:?}");
        assert_eq!(ack[0]["ok"], false, "{name}");
        assert_eq!(ack[0]["say"], want, "{name}");
        assert!(w.reply_seen("n1"), "{name}: saved, so never handed over");
        let left = fs::read_dir(ctx.p.queue_dir()).unwrap().count();
        assert_eq!(left, usize::from(is.is_some()), "{name}: no other file");
        if let Some(state) = is {
            assert_eq!(job_of(&ctx)["state"], state, "{name}");
        }
        assert!(!ctx.p.wake().exists(), "{name}");
    }
}

const ASKED: &str = "abcdefgh23";

/// [board_pick] over a chat with a question up, its hook alive as long as the
/// lock is held; and the answer the board sends, `more` over it.
fn board_ask(name: &str, more: Value) -> (Fake, Ctx, std::path::PathBuf, fs::File, String) {
    let questions = r#"[{"question":"Which colour?","header":"Colour","multiSelect":false,"options":[{"label":"Red","description":"warm"},{"label":"Blue","description":"cool"}]}]"#;
    let qh = chatq_core::askhook::digest(ASKED, "s-1", questions);
    let mut p = json!({"v": 3, "h": HANDLE, "id": "s-1", "rid": ASKED, "qh": qh,
        "a": [[1]], "o": [""]});
    for (k, v) in more.as_object().into_iter().flatten() {
        p[k] = v.clone();
    }
    let message = composed(CID, "answer", "n1", p);
    let fake = Fake::body(msg("aaa1", &message).as_bytes());
    let mut ctx = ctx(name, Some(&fake.base));
    let transcript = Path::new(&ctx.args.root).join("asked.jsonl");
    board_pick(
        &ctx,
        json!({"path": std::path::absolute(&transcript).unwrap()}),
    );
    let call = format!(
        r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"tu-1","name":"AskUserQuestion","input":{{"questions":{questions}}}}}]}}}}"#
    );
    fs::write(&transcript, call + "\n").unwrap();
    let dir = captured(&mut ctx);
    let asked = ctx.p.ask_dir();
    fs::create_dir_all(&asked).unwrap();
    let req = json!({"rid": ASKED, "session": "s-1", "state": "open", "lock": true,
        "until": stamp_utc(Utc::now() + TimeDelta::minutes(30)), "questionsRaw": questions,
        "toolUseId": "tu-1"});
    fs::write(asked.join(format!("{ASKED}.req.json")), req.to_string()).unwrap();
    let hook = try_lock(&asked.join(format!("{ASKED}.lock"))).unwrap();
    (fake, ctx, dir, hook, message)
}

#[test]
fn a_boards_answer_goes_to_the_hook_and_is_acked_with_no_push() {
    let (_f, ctx, dir, _hook, message) = board_ask("board-answer", json!({}));
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    let ans = ctx.p.ask_dir().join(format!("{ASKED}.ans.json"));
    let ans: Value = serde_json::from_str(&fs::read_to_string(ans).unwrap()).unwrap();
    assert_eq!(ans["via"], "board");
    assert_eq!(ans["raw"], message.as_str());
    let said = one_ack(&ctx, &dir, "answer", true);
    assert!(
        said.starts_with("sent your answer to start the build"),
        "{said}"
    );
    assert!(join_urls(&dir).is_empty(), "no push");
    assert_eq!(w.take_ask_sent(ASKED).unwrap()["Title"], "start the build");
}

#[test]
fn a_boards_answer_refused_is_acked_and_pushed_with_no_link() {
    let (_f, ctx, dir, _hook, _) = board_ask("board-answer-no", json!({"qh": "x"}));
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    assert!(!ctx.p.ask_dir().join(format!("{ASKED}.ans.json")).exists());
    let said = one_ack(&ctx, &dir, "answer", false);
    let push = join_urls(&dir);
    assert_eq!(push.len(), 1, "{push:?}");
    assert!(push[0].contains(&said), "{push:?}");
    assert!(!push[0].contains("&url="), "{push:?}");
    assert!(w.ask_sent().is_empty());
}

#[test]
fn a_boards_answer_naming_another_chat_is_refused_and_answers_nothing() {
    let (_f, ctx, _dir, _hook, _) = board_ask("board-answer-id", json!({"id": "other"}));
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(
        rec.names(),
        ["turned answer: that list is out of date - refresh it"]
    );
    assert!(w.reply_seen("n1"));
    assert!(!ctx.p.ask_dir().join(format!("{ASKED}.ans.json")).exists());
}

#[test]
fn a_boards_answer_that_will_not_write_after_the_save_is_not_handed_over() {
    let (_f, ctx, dir, _hook, _) = board_ask("board-answer-stuck", json!({}));
    // a folder where the save's temporary file goes
    let tmp = format!("{ASKED}.ans.json.tmp");
    fs::create_dir_all(ctx.p.ask_dir().join(tmp)).unwrap();
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    let said = log(&ctx, "replies.log");
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[1].starts_with("reply aaa1: error "), "{said:?}");
    assert!(downs(&dir).is_empty() && join_urls(&dir).is_empty());
    assert!(w.reply_seen("n1") && handled(&w, "aaa1"));
}

/// The board's `read` or `earlier` of [board_pick]'s chat.
fn board_look(act: &str, nonce: &str, more: Value) -> String {
    let mut p = json!({"v": 3, "h": HANDLE});
    for (k, v) in more.as_object().into_iter().flatten() {
        p[k] = v.clone();
    }
    composed(CID, act, nonce, p)
}

/// The one poll of `line` over [board_pick], `config` over the reply block,
/// and what went down.
fn looked(name: &str, line: &str, config: Value) -> (Ctx, Vec<Value>, Vec<String>) {
    let (_f, mut ctx) = send_ctx(name, &[msg("aaa1", line)]);
    let dir = captured(&mut ctx);
    let mut cfg: Value =
        serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
    for (k, v) in config.as_object().into_iter().flatten() {
        cfg["reply"][k] = v.clone();
    }
    fs::write(ctx.p.config(), cfg.to_string()).unwrap();
    let mut w = WatchState::default();
    let mut live = Live::new(&ctx);
    assert_eq!(live.poll(&mut w, 0, &PollArgs::loop_poll()), 1);
    assert!(w.reply_seen("n1"));
    (ctx, downs(&dir), join_urls(&dir))
}

#[test]
fn a_boards_read_sends_the_answer_and_the_handle_keeps_what_it_read() {
    let before = Utc::now();
    let line = board_look("read", "n1", json!({}));
    let (ctx, down, push) = looked("board-read", &line, json!({}));
    let chat = Path::new(&ctx.args.root).join("s-1.jsonl");
    let text = fs::read_to_string(&chat).unwrap();
    assert_eq!(down.len(), 1, "no ack: {down:?}");
    assert_eq!(down[0]["kind"], "reply");
    assert_eq!(down[0]["ref"], CID);
    assert_eq!(down[0]["parts"], json!([{"t": "text", "s": "built"}]));
    assert_eq!(down[0]["from"], 0);
    assert!(push.is_empty(), "{push:?}");
    assert_eq!(log(&ctx, "replies.log"), ["compose aaa1 - read abcdef"]);
    let pick = replies(&ctx)["picks"][HANDLE].clone();
    assert_eq!(pick["len"], text.len());
    let at = chrono::DateTime::parse_from_rfc3339(pick["at"].as_str().unwrap()).unwrap();
    assert!(at >= before - TimeDelta::seconds(1), "{at}");
}

#[test]
fn a_boards_read_refused_is_an_ack_and_no_push() {
    let line = board_look("read", "n1", json!({}));
    let (ctx, down, push) = looked("board-read-off", &line, json!({"full": false}));
    let said = "whole answers are off on the PC - chatnotify -FullText on";
    assert_eq!(
        down,
        [json!({"v": 3, "kind": "ack", "ref": CID, "act": "read", "ok": false, "say": said})]
    );
    assert!(push.is_empty(), "{push:?}");
    assert_eq!(replies(&ctx)["picks"][HANDLE].get("len"), None);
}

/// A handle of the board's pages back from a line start; an alert's id starts
/// from the alert's own turn, here the chat's first, so the page is empty.
#[test]
fn a_boards_earlier_pages_back_and_leaves_the_handle() {
    let line = board_look("earlier", "n1", json!({"from": -1, "h": AID}));
    let (_f, mut ctx) = send_ctx("board-earlier-alert", &[msg("aaa1", &line)]);
    chat_alert(&ctx, json!({}));
    let dir = captured(&mut ctx);
    let before = replies(&ctx)["alerts"][AID].clone();
    let mut w = WatchState::default();
    Live::new(&ctx).poll(&mut w, 0, &PollArgs::loop_poll());
    let page = json!({"v": 3, "kind": "earlier", "ref": CID, "from": 0, "top": true,
        "cut": 0, "parts": []});
    assert_eq!(downs(&dir), [page]);
    assert!(join_urls(&dir).is_empty());
    assert_eq!(replies(&ctx)["alerts"][AID]["uses"], before["uses"]);

    let chat = fs::read_to_string(Path::new(&ctx.args.root).join("s-1.jsonl")).unwrap();
    let from = chat.find('\n').unwrap() + 1;
    let line = board_look("earlier", "n1", json!({"from": from}));
    // As long a name as the chat above: its lines start at the same bytes.
    let (ctx, down, _) = looked("board-earlier-pages", &line, json!({}));
    assert_eq!(down[0]["kind"], "earlier");
    assert_eq!(
        down[0]["parts"],
        json!([{"t": "you", "s": "start the build"}])
    );
    assert_eq!(replies(&ctx)["picks"][HANDLE].get("len"), None);
}

#[test]
fn a_boards_read_with_the_days_down_messages_used_does_nothing() {
    let line = board_look("read", "n1", json!({}));
    let (_f, mut ctx) = send_ctx("board-read-spent", &[msg("aaa1", &line)]);
    let dir = captured(&mut ctx);
    let mut st = replies(&ctx);
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    st["down"] = json!({"day": day, "full": 150, "other": 50});
    fs::write(ctx.p.replies(), st.to_string()).unwrap();
    let mut w = WatchState::default();
    Live::new(&ctx).poll(&mut w, 0, &PollArgs::loop_poll());
    assert!(downs(&dir).is_empty() && join_urls(&dir).is_empty());
    assert_eq!(replies(&ctx)["picks"][HANDLE].get("len"), None);
    // the day's are used before the act runs, under the message's id
    let used = chatq_core::replyacts::compose_unanswered("aaa1");
    assert_eq!(log(&ctx, "replies.log").last(), Some(&used));
}

/// pwsh 7 makes a DateTime of a date-shaped text; here it is text like any
/// other, and the chat is read.
#[test]
fn a_boards_read_of_a_date_shaped_text_under_pwsh_is_taken() {
    let message = board_look("read", "n1", json!({}));
    let (_f, mut ctx) = send_ctx("board-read-dated", &[msg("aaa1", &message)]);
    ctx.fl = Flavour::Core;
    let chat = Path::new(&ctx.args.root).join("s-1.jsonl");
    let said = json!({"type": "assistant", "message": {"content":
        [{"type": "text", "text": "2026-10-15T10:00:00Z"}]}});
    let text = fs::read_to_string(&chat).unwrap() + &said.to_string() + "\n";
    fs::write(&chat, text).unwrap();
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(rec.names(), ["board read"]);
    assert!(w.reply_seen("n1"));
}

/// Pairing answers, sealed to a key of the test's own as the phone's
/// WebCrypto seals one. Windows' RSA alone.
#[cfg(windows)]
#[allow(unsafe_code)]
mod pairing_answers {
    use super::*;
    use chatq_core::rsa::{self, PairKey};
    use chatq_core::wire::b64url_encode;
    use windows::Win32::Security::Cryptography::{
        BCRYPT_KEY_HANDLE, BCRYPT_OAEP_PADDING_INFO, BCRYPT_PAD_OAEP, BCRYPT_RSA_ALG_HANDLE,
        BCRYPT_RSAPUBLIC_BLOB, BCRYPT_RSAPUBLIC_MAGIC, BCRYPT_SHA256_ALGORITHM, BCryptDestroyKey,
        BCryptEncrypt, BCryptImportKeyPair,
    };

    const PID: &str = "abcdefghij";

    fn rsa_seal(key: &PairKey, plain: &[u8]) -> Vec<u8> {
        let mut blob = Vec::new();
        for word in [
            BCRYPT_RSAPUBLIC_MAGIC.0,
            2048,
            key.exponent.len() as u32,
            key.modulus.len() as u32,
            0,
            0,
        ] {
            blob.extend(word.to_le_bytes());
        }
        blob.extend(&key.exponent);
        blob.extend(&key.modulus);
        let mut handle = BCRYPT_KEY_HANDLE::default();
        let info = BCRYPT_OAEP_PADDING_INFO {
            pszAlgId: BCRYPT_SHA256_ALGORITHM,
            pbLabel: std::ptr::null_mut(),
            cbLabel: 0,
        };
        let mut out = vec![0u8; key.modulus.len()];
        let mut len = 0u32;
        // SAFETY: the blob is a whole public key; the handle is used while
        // it lives and destroyed once; plain, out and info outlive the calls.
        unsafe {
            BCryptImportKeyPair(
                BCRYPT_RSA_ALG_HANDLE,
                None,
                BCRYPT_RSAPUBLIC_BLOB,
                &mut handle,
                &blob,
                0,
            )
            .ok()
            .unwrap();
            let sealed = BCryptEncrypt(
                handle,
                Some(plain),
                Some((&raw const info).cast()),
                None,
                Some(out.as_mut_slice()),
                &mut len,
                BCRYPT_PAD_OAEP,
            );
            let _ = BCryptDestroyKey(handle);
            sealed.ok().unwrap();
        }
        out
    }

    /// The phone's answer: its key is 32 bytes of `n`, sent `age_s` ago.
    fn answer_of(key: &PairKey, n: u8, age_s: i64) -> String {
        let p = json!({"v": "2", "d": b64url_encode(&[n; 32]), "label": format!("phone {n}"),
            "ts": Utc::now().timestamp_millis() - age_s * 1000});
        let ct = rsa_seal(key, p.to_string().as_bytes());
        format!("chatq2p.{PID}.{}", b64url_encode(&ct))
    }

    /// Of the right shape, sealed to nothing.
    fn junk_answer() -> String {
        format!("chatq2p.{PID}.{}", b64url_encode(&[9; 256]))
    }

    fn good_answer(key: &PairKey, n: u8) -> String {
        answer_of(key, n, 0)
    }

    /// A pairing waiting on `ctx` beside the phone paired there.
    fn pairing_waits(ctx: &Ctx, key: &PairKey, trust: bool) {
        let mut cfg: Value =
            serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
        cfg["reply"]["pairing"] = json!({"id": PID, "relay": "",
            "key": {"value": key.json.as_str(), "protected": false},
            "expires": stamp_utc(Utc::now() + TimeDelta::minutes(10))});
        if trust {
            cfg["reply"]["trustJoin"] = json!(true);
            cfg["reply"]["pairing"]["joinOnly"] = json!(true);
        }
        fs::write(ctx.p.config(), cfg.to_string()).unwrap();
    }

    fn pair_ctx(name: &str, key: &PairKey, lines: &[String], trust: bool) -> (Fake, Ctx) {
        let (fake, ctx) = walk_ctx(name, lines);
        pairing_waits(&ctx, key, trust);
        (fake, ctx)
    }

    fn labels(ctx: &Ctx) -> Vec<String> {
        let st = replies(ctx);
        let all = st["pairCandidates"].as_array().cloned().unwrap_or_default();
        all.iter()
            .map(|c| c["label"].as_str().unwrap().to_string())
            .collect()
    }

    /// Neither the phones' keys nor the PC's in a log.
    fn no_key(ctx: &Ctx, key: &PairKey) {
        no_topic(ctx);
        let d = key.json.split('"').nth(11).expect("D's text");
        for name in ["replies.log", "watcher.log"] {
            let text = log(ctx, name).join("\n");
            assert!(!text.contains(d), "{name}");
            for n in 0..12u8 {
                assert!(!text.contains(&b64url_encode(&[n; 32])), "{name}");
            }
        }
    }

    fn code_of(n: u8) -> String {
        chatq_core::wire::pair_code_spaced(&[n; 32])
    }

    #[test]
    fn an_answer_is_taken_here_with_no_step_and_waits_for_its_code() {
        let key = rsa::generate().unwrap();
        let lines = [msg("aaa1", &good_answer(&key, 1))];
        let (_f, ctx) = pair_ctx("pair-taken", &key, &lines, false);
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 1);
        // no step; the trusted pairing is tried after the save, and does
        // nothing where the alert did not go through Join alone
        assert_eq!(rec.names(), ["trusted"]);
        assert_eq!(rec.acts[0].1, "aaa1");
        let st = replies(&ctx);
        let c = &st["pairCandidates"][0];
        assert_eq!(
            (&c["pid"], &c["label"], &c["code"]),
            (&json!(PID), &json!("phone 1"), &json!(code_of(1)))
        );
        assert_eq!(c["d"]["protected"], true);
        assert_eq!(c["id"].as_str().unwrap().len(), 6);
        assert!(st["lastPolledAt"].is_string());
        assert!(handled(&w, "aaa1"));
        assert_eq!(
            log(&ctx, "replies.log"),
            [format!("pairing answer from phone 1, code {}", code_of(1))]
        );
        no_key(&ctx, &key);
    }

    #[test]
    fn a_sixth_answer_is_refused_and_the_same_one_again_is_not_a_second() {
        let key = rsa::generate().unwrap();
        let mut lines: Vec<String> = (1..=5u8)
            .map(|n| msg(&format!("a{n}"), &good_answer(&key, n)))
            .collect();
        lines.push(msg("a6", &good_answer(&key, 1)));
        lines.push(msg("a7", &good_answer(&key, 7)));
        let (_f, ctx) = pair_ctx("pair-five", &key, &lines, false);
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 7);
        assert_eq!(rec.names(), ["trusted"]);
        assert_eq!(
            labels(&ctx),
            ["phone 1", "phone 2", "phone 3", "phone 4", "phone 5"]
        );
        let said = log(&ctx, "replies.log");
        assert_eq!(
            said[5],
            format!(
                "pairing answer from phone 1 again, code {} - already waiting to be confirmed",
                code_of(1)
            )
        );
        assert_eq!(
            said[6],
            format!(
                "pairing answer from phone 7, code {}, refused - five answers are already \
                 waiting to be confirmed (chatnotify -Pair starts a new pairing)",
                code_of(7)
            )
        );
        no_key(&ctx, &key);
    }

    #[test]
    fn a_full_pairing_alone_tries_no_trusted_pairing() {
        let key = rsa::generate().unwrap();
        let mut lines: Vec<String> = (1..=5u8)
            .map(|n| msg(&format!("a{n}"), &good_answer(&key, n)))
            .collect();
        let (_f, ctx) = pair_ctx("pair-full-first", &key, &lines, false);
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
        lines = vec![msg("a6", &good_answer(&key, 6))];
        let fake = Fake::body(lines.join("\n").as_bytes());
        let mut cfg: Value =
            serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
        cfg["reply"]["server"] = json!(fake.base);
        fs::write(ctx.p.config(), cfg.to_string()).unwrap();
        let mut rec = Rec::new(&ctx);
        assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 1);
        assert!(rec.acts.is_empty());
    }

    #[test]
    fn what_does_not_open_is_junk_not_counted_and_said_once() {
        let key = rsa::generate().unwrap();
        // 20 that open to nothing among 12 that do, ten of which are taken
        let mut lines: Vec<String> = (0..20)
            .map(|i| msg(&format!("j{i}"), &junk_answer()))
            .collect();
        lines.extend((0..12).map(|i| msg(&format!("a{i}"), &good_answer(&key, 1))));
        let (_f, ctx) = pair_ctx("pair-junk", &key, &lines, false);
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 10);
        let said = log(&ctx, "replies.log");
        assert_eq!(
            said[0],
            "pairing j0 refused - could not be read: it does not open with this pairing's key"
        );
        assert_eq!(said.len(), 11, "{said:?}");
        assert!(handled(&w, "j19") && handled(&w, "a9") && !handled(&w, "a10"));
        assert_eq!(replies(&ctx)["lastId"], "a9");
        no_key(&ctx, &key);
    }

    #[test]
    fn junk_alone_moves_polling_past_it_and_counts_for_nothing() {
        let key = rsa::generate().unwrap();
        let lines = [msg("j1", &junk_answer()), msg("j2", &junk_answer())];
        let (_f, ctx) = pair_ctx("pair-junk-alone", &key, &lines, false);
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 0);
        assert!(rec.acts.is_empty());
        assert_eq!(replies(&ctx)["lastId"], "j2");
        assert!(handled(&w, "j1") && handled(&w, "j2"));
        assert_eq!(log(&ctx, "replies.log").len(), 1);
    }

    #[test]
    fn an_old_answer_is_refused_saved_and_counted() {
        let key = rsa::generate().unwrap();
        let lines = [
            msg("aaa1", &answer_of(&key, 1, 1300)),
            msg("bbb1", &answer_of(&key, 2, -1300)),
        ];
        let (_f, ctx) = pair_ctx("pair-old", &key, &lines, true);
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 2);
        assert!(rec.acts.is_empty());
        let st = replies(&ctx);
        assert_eq!(st["lastId"], "bbb1");
        assert!(labels(&ctx).is_empty());
        let said = log(&ctx, "replies.log");
        assert_eq!(said.len(), 1, "the stage's throttle: {said:?}");
        assert!(
            said[0].starts_with("pairing aaa1 refused - sent 13") && said[0].ends_with(" s ago"),
            "{said:?}"
        );
        assert!(handled(&w, "aaa1") && handled(&w, "bbb1"));
    }

    #[test]
    fn an_answer_that_cannot_be_saved_ends_the_poll_and_comes_back() {
        let key = rsa::generate().unwrap();
        let lines = [
            msg("aaa1", &good_answer(&key, 1)),
            msg("bbb1", &good_answer(&key, 2)),
        ];
        let (_f, ctx) = pair_ctx("pair-locked", &key, &lines, true);
        let held = try_lock(&ctx.p.replies_lock()).unwrap();
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 0);
        assert!(rec.acts.is_empty());
        assert_eq!(
            log(&ctx, "replies.log"),
            [
                "pairing aaa1 not taken - the reply state could not be saved: \
              data/replies.lock is held by another process"
            ]
        );
        assert!(!handled(&w, "aaa1"));
        drop(held);
        assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 2);
        assert_eq!(labels(&ctx), ["phone 1", "phone 2"]);
        assert_eq!(rec.names(), ["trusted"]);
    }

    #[test]
    fn a_refused_answer_that_cannot_be_saved_comes_back_too() {
        let key = rsa::generate().unwrap();
        let lines = [msg("aaa1", &answer_of(&key, 1, 1300))];
        let (_f, ctx) = pair_ctx("pair-locked-old", &key, &lines, false);
        let _held = try_lock(&ctx.p.replies_lock()).unwrap();
        let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
        assert_eq!(walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec), 0);
        let said = log(&ctx, "replies.log");
        assert!(
            said[0].starts_with("pairing aaa1 refused - sent "),
            "{said:?}"
        );
        assert_eq!(
            said[1],
            "could not save where polling got to: data/replies.lock is held by another process"
        );
        assert!(!handled(&w, "aaa1"));
    }

    #[test]
    fn a_trusted_pairing_pairs_the_first_answer_and_says_so() {
        let key = rsa::generate().unwrap();
        let lines = [
            msg("aaa1", &good_answer(&key, 1)),
            msg("bbb1", &good_answer(&key, 2)),
        ];
        let fake = Fake::body(lines.join("\n").as_bytes());
        let mut ctx = ctx("pair-trusted", Some(&fake.base));
        alerts(&ctx, json!({}));
        let dir = captured(&mut ctx);
        pairing_waits(&ctx, &key, true);
        let mut w = WatchState::default();
        assert_eq!(Live::new(&ctx).poll(&mut w, 0, &PollArgs::loop_poll()), 2);
        let cfg: Value =
            serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
        let rp = &cfg["reply"];
        assert_eq!(rp["phone"], "phone 1");
        assert!(rp.get("pairing").is_none());
        assert_eq!(
            chatq_core::secret::unprotect(Some(&rp["key"]))
                .unwrap()
                .as_str(),
            b64url_encode(&[1; 32])
        );
        assert!(labels(&ctx).is_empty());
        let said = log(&ctx, "replies.log");
        assert_eq!(
            said[2..],
            [
                "pairing answer from phone 1 taken at once - the pairing alert went through \
                 Join alone"
                    .to_string(),
                format!("paired with phone 1, code {}", code_of(1)),
            ]
        );
        let push = fs::read_to_string(dir.join("join-1.json")).unwrap();
        let push: Value = serde_json::from_str(&push).unwrap();
        let url = unescape(push["url"].as_str().unwrap());
        assert!(
            url.contains("paired - phone 1. Tap an alert to answer it."),
            "{url}"
        );
        no_key(&ctx, &key);
    }

    #[test]
    fn a_trusted_pairing_that_fails_goes_back_to_the_code() {
        let key = rsa::generate().unwrap();
        let lines = [msg("aaa1", &good_answer(&key, 1))];
        let fake = Fake::body(lines.join("\n").as_bytes());
        let mut ctx = ctx("pair-trusted-fails", Some(&fake.base));
        alerts(&ctx, json!({}));
        let dir = captured(&mut ctx);
        pairing_waits(&ctx, &key, true);
        // an older answer whose key cannot be opened here is the first one
        let st = json!({"pairCandidates": [{"id": "zzzzzz", "pid": PID, "label": "other",
            "code": code_of(2), "d": {"value": "00ff", "protected": true},
            "at": stamp_utc(Utc::now()),
            "expires": stamp_utc(Utc::now() + TimeDelta::minutes(10))}]});
        fs::write(ctx.p.replies(), st.to_string()).unwrap();
        let mut w = WatchState::default();
        assert_eq!(Live::new(&ctx).poll(&mut w, 0, &PollArgs::loop_poll()), 1);
        let cfg: Value =
            serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
        assert!(cfg["reply"]["pairing"].get("joinOnly").is_none(), "{cfg}");
        assert_eq!(cfg["reply"]["pairing"]["id"], PID);
        let said = log(&ctx, "replies.log");
        assert_eq!(
            said.last().unwrap(),
            &format!(
                "pairing answer from other not taken at once - that answer's key cannot be read \
                 here - pair again; confirm its code instead (chatnotify -Confirm {})",
                code_of(2).replace(' ', "")
            )
        );
        assert!(!dir.join("join-1.json").exists());
    }

    #[test]
    fn an_answer_after_a_trusted_pairing_is_refused_and_changes_nothing() {
        let key = rsa::generate().unwrap();
        let feed = Arc::new(Mutex::new(msg("aaa1", &good_answer(&key, 1))));
        let body = feed.clone();
        let fake = Fake::start(move |_| ok(body.lock().unwrap().as_bytes()));
        let mut ctx = ctx("pair-trusted-late", Some(&fake.base));
        alerts(&ctx, json!({}));
        let dir = captured(&mut ctx);
        pairing_waits(&ctx, &key, true);
        let mut w = WatchState::default();
        assert_eq!(Live::new(&ctx).poll(&mut w, 0, &PollArgs::loop_poll()), 1);
        let paired = fs::read_to_string(ctx.p.config()).unwrap();
        assert!(dir.join("join-1.json").exists());

        *feed.lock().unwrap() = msg("ccc1", &good_answer(&key, 3));
        assert_eq!(Live::new(&ctx).poll(&mut w, 0, &PollArgs::loop_poll()), 0);
        assert_eq!(fs::read_to_string(ctx.p.config()).unwrap(), paired);
        assert!(labels(&ctx).is_empty());
        let said = log(&ctx, "replies.log");
        assert!(
            said.last().unwrap().contains("for no pairing in progress"),
            "{said:?}"
        );
        assert!(!dir.join("join-2.json").exists(), "no push");
        no_key(&ctx, &key);
    }
}

// ------------------------------------------------------------ the board

fn board_msg(id: &str, nonce: &str) -> String {
    msg(id, &composed(CID, "board", nonce, json!({"v": 3})))
}

/// An overlay.json written `ago` seconds back, one open chat titled `title`.
fn overlay(ctx: &Ctx, schema: u32, ago: i64, rows: Value) {
    let at = Utc::now().timestamp_millis() - ago * 1000;
    let snap = json!({"schema": schema, "at": at, "rows": rows, "recent": []});
    fs::create_dir_all(&ctx.p.data).unwrap();
    fs::write(ctx.p.overlay(), snap.to_string()).unwrap();
}

fn open_chat(sid: &str, title: &str) -> Value {
    json!({"kind": "session", "key": format!("s:{sid}"), "sessionId": sid, "chat": "idle",
        "status": "idle", "title": title, "cwd": "", "where": "vscode"})
}

/// `seen` writes the verb for the overlay, acks, drops the kept board and
/// pushes nothing.
#[test]
fn a_seen_is_one_line_for_the_overlay_and_drops_the_kept_board() {
    let line = msg(
        "aaa1",
        &composed(CID, "seen", "n1", json!({"v": 3, "h": HANDLE, "id": "s-1"})),
    );
    let (_f, mut ctx) = send_ctx("board-seen", std::slice::from_ref(&line));
    let dir = captured(&mut ctx);
    board_pick(&ctx, json!({}));
    overlay(&ctx, 1, 0, json!([open_chat("s-1", "fix it")]));
    let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
    live.board_cache = Some((Utc::now(), json!({})));
    live.poll(&mut w, 0, &PollArgs::loop_poll());
    let cmd = fs::read_to_string(ctx.p.overlay_cmd()).unwrap();
    assert!(cmd.ends_with("Z read s:s-1\n"), "{cmd:?}");
    assert_eq!(cmd.matches('\n').count(), 1, "{cmd:?}");
    let sent = downs(&dir);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["say"], "marked read at the PC");
    assert!(join_urls(&dir).is_empty(), "no push");
    assert!(w.reply_seen("n1"));
    assert!(live.board_cache.is_none());
}

/// With the overlay stopped nothing is marked: the refusal is chatqd's.
#[test]
fn an_unseen_with_no_fresh_overlay_marks_nothing() {
    let line = msg(
        "aaa1",
        &composed(
            CID,
            "unseen",
            "n1",
            json!({"v": 3, "h": HANDLE, "id": "s-1"}),
        ),
    );
    let (_f, mut ctx) = send_ctx("board-unseen-stale", std::slice::from_ref(&line));
    let dir = captured(&mut ctx);
    board_pick(&ctx, json!({}));
    overlay(&ctx, 1, 180, json!([open_chat("s-1", "fix it")]));
    let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
    live.poll(&mut w, 0, &PollArgs::loop_poll());
    assert!(!ctx.p.overlay_cmd().exists());
    assert_eq!(
        downs(&dir)[0]["say"],
        "the overlay is not running at the PC - it keeps the unread dots, so nothing was marked"
    );
    assert!(w.reply_seen("n1"));
}

#[test]
fn a_board_is_built_from_the_overlay_and_sent_under_the_cid() {
    let (_f, mut ctx) = send_ctx("board-built", &[board_msg("aaa1", "n1")]);
    let dir = captured(&mut ctx);
    overlay(&ctx, 1, 0, json!([open_chat("s-9", "fix it")]));
    let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
    live.poll(&mut w, 0, &PollArgs::loop_poll());
    let sent = downs(&dir);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["kind"], "board");
    assert_eq!(sent[0]["ref"], CID);
    assert_eq!(sent[0]["open"][0]["t"], "fix it");
    let handle = sent[0]["open"][0]["h"].as_str().unwrap();
    assert_eq!(handle.len(), 6);
    assert_eq!(replies(&ctx)["picks"][handle]["sessionId"], "s-9");
    assert_eq!(log(&ctx, "replies.log"), ["compose aaa1 - board"]);
    assert!(join_urls(&dir).is_empty(), "no push");
    assert!(w.reply_seen("n1"));
    assert!(live.board_cache.is_some());
}

/// The one ack of a board that could not be built: the message is taken and
/// nothing is handed on.
fn board_refused(ctx: &mut Ctx, name: &str) {
    let dir = captured(ctx);
    let (mut w, mut live) = (WatchState::default(), Live::new(ctx));
    live.poll(&mut w, 0, &PollArgs::loop_poll());
    let sent = downs(&dir);
    assert_eq!(sent.len(), 1, "{name} {sent:?}");
    assert_eq!(sent[0]["kind"], "ack", "{name}");
    assert_eq!(sent[0]["ok"], false, "{name}");
    assert_eq!(sent[0]["say"], "the PC could not build its board", "{name}");
    assert!(w.reply_seen("n1"), "{name}");
}

/// No overlay, one that stopped writing, and one of another schema, with no
/// exe to scan with: the phone is told.
#[test]
fn a_board_with_no_fresh_overlay_and_no_exe_is_refused() {
    for (name, snap) in [
        ("board-no-overlay", None),
        ("board-stale-overlay", Some((1, 180))),
        ("board-other-schema", Some((2, 0))),
    ] {
        let (_f, mut ctx) = send_ctx(name, &[board_msg("aaa1", "n1")]);
        if let Some((schema, ago)) = snap {
            overlay(&ctx, schema, ago, json!([]));
        }
        board_refused(&mut ctx, name);
    }
}

#[test]
fn a_board_whose_lane_scan_fails_is_refused() {
    let (_f, mut ctx) = send_ctx("board-unscanned", &[board_msg("aaa1", "n1")]);
    overlay(&ctx, 1, 0, json!([]));
    fs::write(ctx.p.state(), json!({"listening": true}).to_string()).unwrap();
    let home = Path::new(&ctx.args.root).join("home");
    fs::create_dir_all(&home).unwrap();
    let cache = r#"{"cachedUsageUtilization":{"fetchedAtMs":"soon"}}"#;
    fs::write(home.join(".claude.json"), cache).unwrap();
    job(&ctx, "queued");
    let mut j = job_of(&ctx);
    j["home"] = json!(home.to_str());
    fs::write(ctx.p.queue_dir().join(format!("{JOB}.json")), j.to_string()).unwrap();
    board_refused(&mut ctx, "board-unscanned");
}

/// A second ask within 10 s gets the kept board, rows a cut took and all,
/// with no new handles, though the overlay has moved on.
#[test]
fn a_board_asked_again_at_once_is_the_kept_one_resent_with_its_cut() {
    let (_f, mut ctx) = send_ctx("board-kept", &[board_msg("aaa1", "n1")]);
    let dir = captured(&mut ctx);
    // too long for an attachment, so the second row is cut off
    let mut x = 1u64;
    let long: String = (0..400_000)
        .map(|_| {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            format!("{x:016x}")
        })
        .collect();
    let mut big = open_chat("s-8", "too long");
    big["chat"] = json!("waiting");
    big["detail"] = json!(long);
    overlay(&ctx, 1, 0, json!([open_chat("s-9", "first"), big]));
    let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
    live.poll(&mut w, 0, &PollArgs::loop_poll());
    let first = downs(&dir);
    assert_eq!(first[0]["open"].as_array().unwrap().len(), 1);
    assert_eq!(first[0]["more"], 1);
    let handles = |ctx: &Ctx| {
        let st = replies(ctx);
        let picks = st["picks"].as_object().unwrap();
        picks.keys().cloned().collect::<Vec<_>>()
    };
    let had = handles(&ctx);

    overlay(&ctx, 1, 0, json!([open_chat("s-7", "later")]));
    let again = Fake::body(board_msg("bbb1", "n2").as_bytes());
    let mut cfg: Value =
        serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
    cfg["reply"]["server"] = json!(again.base);
    fs::write(ctx.p.config(), cfg.to_string()).unwrap();
    live.poll(&mut w, 0, &PollArgs::loop_poll());
    let sent = downs(&dir);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1]["open"], first[0]["open"]);
    assert_eq!(sent[1]["more"], 1);
    assert_eq!(handles(&ctx), had, "no handle anew");
}

/// An act that changes the queue drops the kept board, and a send after a
/// board in one batch starts no PowerShell.
#[test]
fn a_send_after_a_board_drops_the_kept_board_and_starts_no_step() {
    let lines = [
        board_msg("aaa1", "n1"),
        msg("bbb1", &send_of("n2", json!({}))),
    ];
    let (_f, mut ctx) = send_ctx("board-then-send", &lines);
    captured(&mut ctx);
    overlay(&ctx, 1, 0, json!([]));
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(rec.names(), ["board board", "send"]);

    let (_f, mut ctx) = send_ctx("board-then-send-live", &lines);
    let dir = captured(&mut ctx);
    overlay(&ctx, 1, 0, json!([]));
    let mut live = Live::new(&ctx);
    live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll());
    assert_eq!(downs(&dir)[0]["kind"], "board");
    assert!(live.board_cache.is_none(), "the send queued a job");
}

// ------------------------------------------------------------ list and open

/// The board's `list` and `open`, which start the overlay's exe: fake-cli
/// stands at its path, scripted by a `fake-script` beside it, and every home
/// is under the test's root.
#[cfg(any(windows, target_os = "macos"))]
mod panel_exe {
    use super::*;
    use crate::fakecli;
    use crate::watch::panelexe::Panel;
    use chatq_core::launch::overlay_path;
    use chatq_core::openwords::{COULD_NOT_OPEN, open_balloon};
    use std::path::PathBuf;
    use std::rc::Rc;

    /// `panel` reading an environment that names the sandbox's user folder.
    fn sandbox(ctx: &Ctx, panel: &Panel) {
        let home = std::path::absolute(&ctx.args.root).unwrap().join("home");
        fs::create_dir_all(&home).unwrap();
        let home = home.to_string_lossy().into_owned();
        panel.set_env(Box::new(move |name| match name {
            "USERPROFILE" | "HOME" => Some(home.clone()),
            _ => None,
        }));
    }

    fn exe_of(ctx: &Ctx) -> PathBuf {
        overlay_path(&ctx.p, crate::VERSION)
    }

    /// fake-cli at the overlay exe's path, to run `script`.
    fn fake_exe(ctx: &Ctx, script: &str) {
        let exe = exe_of(ctx);
        let dir = exe.parent().unwrap();
        fs::create_dir_all(dir).unwrap();
        fs::copy(fakecli::exe(), &exe).unwrap();
        fs::write(dir.join("fake-script"), script).unwrap();
    }

    /// The arguments of each start of the fake, tab separated.
    fn calls(ctx: &Ctx) -> Vec<String> {
        fs::read_to_string(exe_of(ctx).with_file_name("fake-calls.txt"))
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    fn list_msg(id: &str, nonce: &str) -> String {
        msg(id, &composed(CID, "list", nonce, json!({"v": 3})))
    }

    fn open_msg(id: &str, nonce: &str) -> String {
        let more = json!({"v": 3, "h": HANDLE, "id": "s-1"});
        msg(id, &composed(CID, "open", nonce, more))
    }

    /// A poll by a poller of its own that plans by `panel`.
    fn walk_by(ctx: &Ctx, w: &mut WatchState, panel: &Rc<Panel>, rec: &mut Rec) {
        let mut poller = Poller {
            panel: panel.clone(),
            ..Poller::default()
        };
        poller.poll(ctx, w, 0, &PollArgs::loop_poll(), Utc::now(), rec);
    }

    fn scanned() -> Value {
        json!({"schema": 1, "at": 1, "rows": [open_chat("s-9", "from the scan")],
            "recent": [], "header": {"usage": []}, "ui": {"windows": []}, "cutInfo": {}})
    }

    /// fake-cli as an exe whose `--board-scan` writes `snap` and ends by
    /// `end`.
    fn scan_exe(ctx: &Ctx, snap: &str, end: &str) {
        // the exe makes the out file's folder itself; the fake does not
        fs::create_dir_all(scan_file(ctx).parent().unwrap()).unwrap();
        fake_exe(ctx, &format!("write-arg --out scan.json\n{end}"));
        fs::write(exe_of(ctx).with_file_name("scan.json"), snap).unwrap();
    }

    fn scan_file(ctx: &Ctx) -> PathBuf {
        Path::new(&ctx.p.data)
            .join("native")
            .join("board-scan.json")
    }

    /// A ctx with [board_pick] whose ntfy answers `lines`, and `panel` set.
    fn scan_ctx(name: &str, lines: &[String]) -> (Fake, Ctx) {
        let (fake, ctx) = send_ctx(name, lines);
        scan_exe(&ctx, &scanned().to_string(), "exit 0");
        (fake, ctx)
    }

    #[test]
    fn a_board_with_no_fresh_overlay_is_built_of_the_exes_scan() {
        let (_f, mut ctx) = scan_ctx("scan-built", &[board_msg("aaa1", "n1")]);
        let dir = captured(&mut ctx);
        overlay(&ctx, 1, 180, json!([open_chat("s-1", "stale")]));
        let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
        sandbox(&ctx, &live.panel);
        live.poll(&mut w, 0, &PollArgs::loop_poll());
        let started = calls(&ctx);
        assert_eq!(started.len(), 1, "{started:?}");
        assert!(
            started[0].starts_with("--board-scan\t--format\t1\t--data\t"),
            "{started:?}"
        );
        assert!(started[0].contains("\t--out\t"), "{started:?}");
        let sent = downs(&dir);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0]["kind"], "board", "{sent:?}");
        assert_eq!(sent[0]["from"], "scan");
        assert_eq!(sent[0]["open"][0]["t"], "from the scan");
        let acts = sent[0]["open"][0]["acts"].to_string();
        assert!(!acts.contains("seen"), "{acts}");
        let handle = sent[0]["open"][0]["h"].as_str().unwrap();
        assert_eq!(replies(&ctx)["picks"][handle]["sessionId"], "s-9");
        assert!(!scan_file(&ctx).exists(), "read and removed");
        assert!(w.reply_seen("n1"));
    }

    #[test]
    fn a_board_is_refused_or_sent_with_what_can_be_read() {
        for (name, exe, kind) in [
            ("scan-no-exe", false, "ack"),
            ("scan-lanes", true, "ack"),
            ("scan-tombstone", true, "ack"),
            ("scan-drive-job", true, "board"),
            ("scan-drive-console", true, "board"),
            ("scan-dated-job", true, "ack"),
        ] {
            let line = board_msg("aaa1", "n1");
            let (_f, mut ctx) = send_ctx(name, std::slice::from_ref(&line));
            if exe {
                scan_exe(&ctx, &scanned().to_string(), "exit 0");
            }
            match name {
                "scan-tombstone" => ctx.fl = Flavour::Desktop,
                "scan-dated-job" => ctx.fl = Flavour::Core,
                _ => {}
            }
            let queue = ctx.p.queue_dir();
            let queued = |more: Value| {
                job(&ctx, "queued");
                let mut j = job_of(&ctx);
                for (k, v) in more.as_object().unwrap() {
                    j[k] = v.clone();
                }
                fs::write(queue.join(format!("{JOB}.json")), j.to_string()).unwrap();
            };
            match name {
                "scan-lanes" => {
                    fs::write(ctx.p.state(), json!({"listening": true}).to_string()).unwrap();
                    let home = Path::new(&ctx.args.root).join("home");
                    fs::create_dir_all(&home).unwrap();
                    let cache = r#"{"cachedUsageUtilization":{"fetchedAtMs":"soon"}}"#;
                    fs::write(home.join(".claude.json"), cache).unwrap();
                    queued(json!({"home": home.to_str()}));
                }
                "scan-tombstone" => {
                    let top = if cfg!(windows) { "C:\\x\\" } else { "/x/" };
                    let line = format!("{}\t{top}\u{d55c}.jsonl\r\n", stamp_utc(Utc::now()));
                    fs::write(ctx.p.tombstones(), line).unwrap();
                }
                "scan-drive-job" => queued(json!({"cwd": if cfg!(windows) { "C:" } else { "/" }})),
                "scan-drive-console" => {
                    let top = if cfg!(windows) { "C:\\" } else { "/" };
                    let state = json!({"folders": [top]});
                    fs::write(ctx.p.console_state(), state.to_string()).unwrap();
                }
                "scan-dated-job" => queued(json!({"title": "2026-10-15T10:00:00Z"})),
                _ => {}
            }
            let dir = captured(&mut ctx);
            let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
            sandbox(&ctx, &live.panel);
            live.poll(&mut w, 0, &PollArgs::loop_poll());
            let sent = downs(&dir);
            assert_eq!(sent.len(), 1, "{name} {sent:?}");
            assert_eq!(sent[0]["kind"], kind, "{name} {sent:?}");
            assert!(w.reply_seen("n1"), "{name}");
        }
    }

    /// A scan that fails, a hung one too, is answered as a failed board, and
    /// the next request scans again.
    #[test]
    fn a_scan_that_fails_is_answered_and_the_next_scans_again() {
        let good = scanned().to_string();
        for (name, snap, end) in [
            ("scan-exit-101", good.as_str(), "exit 101"),
            ("scan-exit-3", good.as_str(), "exit 3"),
            ("scan-hangs", good.as_str(), "hang"),
            ("scan-unwritten", good.as_str(), "exit 1"),
            ("scan-broken", "{ not json", "exit 0"),
            ("scan-other", "{}", "exit 0"),
        ] {
            let fake = fake_of(vec![board_msg("aaa1", "n1"), board_msg("aaa2", "n2")]);
            let mut ctx = ctx(name, Some(&fake.base));
            board_pick(&ctx, json!({}));
            let dir = captured(&mut ctx);
            scan_exe(&ctx, snap, end);
            let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
            sandbox(&ctx, &live.panel);
            if end == "hang" {
                live.panel.scan_wait.set(Duration::from_secs(2));
            }
            live.poll(&mut w, 0, &PollArgs::loop_poll());
            let sent = downs(&dir);
            assert_eq!(sent.len(), 1, "{name} {sent:?}");
            assert_eq!(sent[0]["kind"], "ack", "{name}");
            assert_eq!(sent[0]["ok"], false, "{name}");
            assert_eq!(sent[0]["say"], "the PC could not build its board", "{name}");
            assert!(w.reply_seen("n1"), "{name}");
            assert!(!scan_file(&ctx).exists(), "{name}");
            let mut rec = Rec::new(&ctx);
            walk_by(&ctx, &mut w, &live.panel, &mut rec);
            assert_eq!(rec.names(), ["board board"], "{name}");
        }
    }

    /// A board within 10 s is sent again with no scan; past that and within
    /// 40 s of the scan it is built on the kept one, the queue read anew.
    #[test]
    fn a_scan_is_kept_40_s_and_the_board_built_of_it_10_s() {
        let (_f, mut ctx) = scan_ctx("scan-kept", &[board_msg("aaa1", "n1")]);
        let dir = captured(&mut ctx);
        let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
        sandbox(&ctx, &live.panel);
        let mut ask = |live: &mut Live, id: &str, nonce: &str| {
            let again = Fake::body(board_msg(id, nonce).as_bytes());
            let mut cfg: Value =
                serde_json::from_str(&fs::read_to_string(ctx.p.config()).unwrap()).unwrap();
            cfg["reply"]["server"] = json!(again.base);
            fs::write(ctx.p.config(), cfg.to_string()).unwrap();
            live.poll(&mut w, 0, &PollArgs::loop_poll());
            (again, downs(&dir).pop().unwrap())
        };
        let (_a, first) = ask(&mut live, "bbb1", "m1");
        assert_eq!(first["from"], "scan", "{first}");
        job(&ctx, "queued");
        let (_b, again) = ask(&mut live, "bbb2", "m2");
        assert_eq!(again["queue"], first["queue"]);
        assert_eq!(calls(&ctx).len(), 1);
        // the board aged past 10 s, its scan 20 s old
        let ago = |s| Utc::now() - TimeDelta::seconds(s);
        live.board_cache.as_mut().unwrap().0 = ago(11);
        live.board_scan.as_mut().unwrap().0 = ago(20);
        let (_c, later) = ask(&mut live, "bbb3", "m3");
        assert_eq!(later["queue"].as_array().unwrap().len(), 1, "{later}");
        assert_eq!(calls(&ctx).len(), 1, "the kept scan");
        assert!(
            live.board_scan.as_ref().unwrap().0 < ago(19),
            "no longer kept"
        );
        live.board_cache.as_mut().unwrap().0 = ago(11);
        live.board_scan.as_mut().unwrap().0 = ago(41);
        ask(&mut live, "bbb4", "m4");
        assert_eq!(calls(&ctx).len(), 2, "scanned again");
    }

    #[test]
    fn an_act_that_changes_the_queue_drops_the_kept_scan() {
        let lines = [
            board_msg("aaa1", "n1"),
            msg("bbb1", &send_of("n2", json!({}))),
        ];
        let (_f, mut ctx) = scan_ctx("scan-then-send", &lines);
        let dir = captured(&mut ctx);
        let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
        sandbox(&ctx, &live.panel);
        live.poll(&mut w, 0, &PollArgs::loop_poll());
        assert_eq!(downs(&dir)[0]["from"], "scan");
        assert!(live.board_cache.is_none() && live.board_scan.is_none());
    }

    #[test]
    fn a_list_that_cannot_be_synced_here_is_sent_as_the_index_stands() {
        for (name, exe, refused) in [("list-no-exe", false, false), ("list-refused", true, true)] {
            let (_f, mut ctx) = send_ctx(name, &[list_msg("aaa1", "n1")]);
            let dir = captured(&mut ctx);
            if exe {
                fake_exe(&ctx, "exit 0");
            }
            let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
            sandbox(&ctx, &live.panel);
            let until = std::time::Instant::now() + Duration::from_secs(60);
            live.panel.index_hung_until.set(refused.then_some(until));
            live.poll(&mut w, 0, &PollArgs::loop_poll());
            assert!(calls(&ctx).is_empty(), "{name}");
            let sent = downs(&dir);
            assert_eq!(sent.len(), 1, "{name} {sent:?}");
            assert_eq!(sent[0]["kind"], "list", "{name}");
            assert!(w.reply_seen("n1"), "{name}");
            let said = log(&ctx, "chatqd.log");
            assert!(sent[0]["note"].is_string(), "{name} {sent:?}");
            let may = "the list may be incomplete";
            assert!(said.iter().any(|l| l.contains(may)), "{name} {said:?}");
        }
    }

    #[test]
    fn an_open_with_no_exe_is_answered_with_why() {
        let (_f, mut ctx) = send_ctx("open-no-exe", &[open_msg("aaa1", "n1")]);
        fs::write(chat_file(&ctx), "{}\n").unwrap();
        let dir = captured(&mut ctx);
        let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
        sandbox(&ctx, &live.panel);
        live.poll(&mut w, 0, &PollArgs::loop_poll());
        let sent = downs(&dir);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0]["ok"], false, "{sent:?}");
        assert_eq!(
            sent[0]["say"],
            "cannot open it from here: the overlay's exe is not there"
        );
        assert!(w.reply_seen("n1"));
    }

    #[test]
    fn a_list_is_synced_once_and_sent_and_the_same_again_does_nothing() {
        let line = list_msg("aaa1", "n1");
        let again = line.replace("aaa1", "aaa2");
        let (_f, mut ctx) = send_ctx("list-sent", &[line, again]);
        let dir = captured(&mut ctx);
        fake_exe(&ctx, "exit 0");
        let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
        sandbox(&ctx, &live.panel);
        live.board_cache = Some((Utc::now(), json!({})));
        live.poll(&mut w, 0, &PollArgs::loop_poll());
        let started = calls(&ctx);
        assert_eq!(started.len(), 1, "{started:?}");
        assert!(started[0].starts_with("--index-sync\t"), "{started:?}");
        assert!(started[0].ends_with("\t--provider\tclaude,codex,antigravity,copilotcli"));
        let sent = downs(&dir);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0]["kind"], "list", "{sent:?}");
        assert_eq!(sent[0]["ref"], CID);
        assert!(join_urls(&dir).is_empty(), "no push");
        let said = log(&ctx, "replies.log");
        assert!(!said.iter().any(|l| l.starts_with("-> ")), "{said:?}");
        assert!(w.reply_seen("n1"));
        assert!(live.board_cache.is_some(), "a list leaves the board");
        assert_eq!(live.panel.index_hung_until.get(), None);
        assert!(sent[0].get("note").is_none(), "{sent:?}");
    }

    #[test]
    fn a_quick_list_starts_no_program() {
        let (_f, mut ctx) = send_ctx("list-quick", &[list_msg("aaa1", "n1")]);
        let dir = captured(&mut ctx);
        fake_exe(&ctx, "exit 0");
        let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
        sandbox(&ctx, &live.panel);
        let args = PollArgs {
            quick: true,
            ..PollArgs::loop_poll()
        };
        live.poll(&mut w, 0, &args);
        assert!(calls(&ctx).is_empty(), "{:?}", calls(&ctx));
        assert_eq!(downs(&dir).len(), 1);
        assert!(w.reply_seen("n1"));
    }

    /// The list goes as the index stands and says so; only a hang keeps the
    /// next request from trying a sync.
    #[test]
    fn a_failed_sync_still_sends_the_list_and_only_a_hang_pauses_the_next() {
        for (name, script, pauses) in [
            ("sync-hangs", Some("hang"), true),
            ("sync-exit-3", Some("exit 3"), false),
            ("sync-exit-101", Some("exit 101"), false),
            ("sync-no-start", None, false),
            ("sync-exit-1", Some("exit 1"), false),
        ] {
            let fake = fake_of(vec![list_msg("aaa1", "n1"), list_msg("aaa2", "n2")]);
            let mut ctx = ctx(name, Some(&fake.base));
            board_pick(&ctx, json!({}));
            let dir = captured(&mut ctx);
            match script {
                Some(s) => fake_exe(&ctx, s),
                None => {
                    fs::create_dir_all(exe_of(&ctx).parent().unwrap()).unwrap();
                    fs::write(exe_of(&ctx), "no program").unwrap();
                }
            }
            let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
            sandbox(&ctx, &live.panel);
            if script == Some("hang") {
                live.panel.sync_wait.set(Duration::from_secs(2));
            }
            live.poll(&mut w, 0, &PollArgs::loop_poll());
            assert_eq!(downs(&dir).len(), 1, "{name}");
            assert_eq!(downs(&dir)[0]["kind"], "list", "{name}");
            assert!(downs(&dir)[0]["note"].is_string(), "{name}");
            let paused = live.panel.index_hung_until.get().is_some();
            assert_eq!(paused, pauses, "{name}");
            let mut rec = Rec::new(&ctx);
            walk_by(&ctx, &mut w, &live.panel, &mut rec);
            assert_eq!(rec.names(), ["board list"], "{name}");
        }
    }

    /// The `open` of `line` run by a [Live] against a fake ending as `script`
    /// says: what the ack said, the fake's starts and watcher.log.
    fn opened(name: &str, script: Option<&str>) -> (bool, String, Vec<String>, Vec<String>) {
        let line = open_msg("aaa1", "n1");
        let again = line.replace("aaa1", "aaa2");
        let (_f, mut ctx) = send_ctx(name, &[line, again]);
        let dir = captured(&mut ctx);
        match script {
            Some(s) => fake_exe(&ctx, s),
            None => {
                fs::create_dir_all(exe_of(&ctx).parent().unwrap()).unwrap();
                fs::write(exe_of(&ctx), "no program").unwrap();
            }
        }
        let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
        sandbox(&ctx, &live.panel);
        if script == Some("hang") {
            live.panel.open_wait.set(Duration::from_secs(2));
        }
        live.poll(&mut w, 0, &PollArgs::loop_poll());
        let sent = downs(&dir);
        assert_eq!(sent.len(), 1, "{name} {sent:?}");
        assert_eq!(sent[0]["kind"], "ack", "{name}");
        assert_eq!(sent[0]["act"], "open", "{name}");
        assert!(join_urls(&dir).is_empty(), "{name}: no push");
        assert!(w.reply_seen("n1"), "{name}");
        (
            sent[0]["ok"].as_bool().unwrap(),
            sent[0]["say"].as_str().unwrap().to_string(),
            calls(&ctx),
            log(&ctx, "watcher.log"),
        )
    }

    #[test]
    fn every_end_of_an_open_is_answered_and_a_failure_logged_with_no_path() {
        for code in [
            0, 10, 15, 16, 20, 21, 25, 26, 30, 40, 41, 42, 43, 50, 7, 1, 2, 64, 101,
        ] {
            let name = format!("open-exit-{code}");
            let (ok, say, started, lines) = opened(&name, Some(&format!("exit {code}")));
            let failed = [1, 2, 64, 101].contains(&code);
            let logged = failed || code == 7;
            assert_eq!(ok, [0, 10, 16, 21, 25, 26].contains(&code), "{code}");
            let words = if failed {
                COULD_NOT_OPEN.to_string()
            } else {
                open_balloon(code).unwrap_or_else(|| "opened at the PC".into())
            };
            assert_eq!(say, words, "{code}");
            assert_eq!(started.len(), 1, "{code} {started:?}");
            let ours: Vec<_> = lines
                .iter()
                .filter(|l| l.contains("open (phone)"))
                .collect();
            assert_eq!(ours.len(), usize::from(logged), "{code} {lines:?}");
            for l in ours {
                assert!(l.contains(&format!("exit {code}")), "{l}");
                assert!(
                    !l.contains("s-1.jsonl") && !l.contains("start the build"),
                    "{l}"
                );
            }
        }
        for (name, script) in [("open-hangs", Some("hang")), ("open-no-start", None)] {
            let (ok, say, _, lines) = opened(name, script);
            assert!(!ok, "{name}");
            assert_eq!(say, COULD_NOT_OPEN, "{name}");
            let ours = lines.iter().filter(|l| l.contains("open (phone) s-1: "));
            assert_eq!(ours.count(), 1, "{name} {lines:?}");
        }
    }

    #[test]
    fn an_open_names_the_chat_and_a_home() {
        let (ok, _, started, _) = opened("open-args", Some("exit 0"));
        assert!(ok);
        let args: Vec<&str> = started[0].split('\t').collect();
        assert_eq!(args[0], "--open-chat", "{args:?}");
        let value = |flag: &str| args[args.iter().position(|a| *a == flag).unwrap() + 1];
        assert_eq!(value("--sid"), "s-1");
        let root = Path::new(value("--root"));
        assert!(root.join("home").is_dir(), "{args:?}");
        assert!(root.is_absolute(), "{args:?}");
        assert!(value("--home").ends_with(".claude"), "{args:?}");
        assert!(value("--transcript").ends_with("s-1.jsonl"), "{args:?}");
        assert!(value("--cwd").ends_with("work"), "{args:?}");
        assert_eq!(value("--title"), "start the build");
    }

    /// The wait is for the exe alone: what it started, as a VS Code, lives on.
    #[test]
    fn what_an_open_started_outlives_the_wait() {
        let (_f, mut ctx) = send_ctx("open-child", &[open_msg("aaa1", "n1")]);
        let dir = captured(&mut ctx);
        fake_exe(&ctx, "grandchild child.pid\nhang");
        let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
        sandbox(&ctx, &live.panel);
        // long enough for the fake to start its child
        live.panel.open_wait.set(Duration::from_secs(5));
        let began = std::time::Instant::now();
        live.poll(&mut w, 0, &PollArgs::loop_poll());
        let took = began.elapsed();
        let pid = fs::read_to_string(exe_of(&ctx).with_file_name("child.pid")).unwrap();
        let pid: u32 = pid.parse().unwrap();
        let alive = chatq_core::live::procs::table()
            .unwrap()
            .iter()
            .any(|p| p.pid == pid);
        // this test's own grandchild, by its id
        let (kill, args): (&str, &[&str]) = if cfg!(windows) {
            ("taskkill", &["/F", "/PID"])
        } else {
            ("kill", &["-9"])
        };
        let _ = std::process::Command::new(kill)
            .args(args)
            .arg(pid.to_string())
            .output();
        assert!(alive, "the child was ended with the wait");
        assert!(took < Duration::from_secs(60), "{took:?}");
        assert_eq!(downs(&dir)[0]["say"], COULD_NOT_OPEN);
    }

    /// The chat index with one row.
    fn index(ctx: &Ctx, provider: &str, path: &Path, id: &str) {
        let path = path.to_string_lossy();
        let text = format!("Provider,Path,Size,Mtime,Id\r\n{provider},{path},1,1,{id}\r\n");
        fs::write(Path::new(&ctx.p.data).join("chat-index.csv"), text).unwrap();
    }

    /// A transcript in the CLI's agy store of [sandbox]'s home, and the store.
    fn agy_chat(ctx: &Ctx, id: &str) -> (PathBuf, PathBuf) {
        let root = std::path::absolute(&ctx.args.root).unwrap();
        let store = root.join("home").join(".gemini").join("antigravity-cli");
        let mut file = store.join("brain").join(id);
        file.extend([".system_generated", "logs", "transcript.jsonl"]);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "{\"type\":\"USER_INPUT\",\"content\":\"hi\"}\n").unwrap();
        (file, store)
    }

    #[test]
    fn a_list_with_an_agy_chat_the_index_lacks_is_chatqds() {
        let (_f, mut ctx) = send_ctx("list-agy-new", &[list_msg("aaa1", "n1")]);
        let dir = captured(&mut ctx);
        fake_exe(&ctx, "exit 0");
        agy_chat(&ctx, "0b1f7c1e-1111-4222-8333-444455556666");
        let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
        sandbox(&ctx, &live.panel);
        live.poll(&mut w, 0, &PollArgs::loop_poll());
        assert_eq!(calls(&ctx).len(), 1);
        let sent = downs(&dir);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert_eq!(sent[0]["kind"], "list", "{sent:?}");
    }

    /// An agy database that does not read, or a rollout that names no folder,
    /// shows as less and the list still goes.
    #[test]
    fn a_list_in_doubt_is_sent_with_what_can_be_read() {
        for (name, provider) in [("list-agy", "antigravity"), ("list-doubt", "codex")] {
            let (_f, mut ctx) = send_ctx(name, &[list_msg("aaa1", "n1")]);
            let dir = captured(&mut ctx);
            fake_exe(&ctx, "exit 0");
            let root = std::path::absolute(&ctx.args.root).unwrap();
            let mut file = root.join("rollout.jsonl");
            fs::write(&file, "{}\n").unwrap();
            if provider == "antigravity" {
                let (chat, store) = agy_chat(&ctx, "cx");
                file = chat;
                let db = store.join("conversation_summaries.db");
                fs::write(db, "not a database, and longer than its header").unwrap();
            }
            index(&ctx, provider, &file, "cx");
            let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
            sandbox(&ctx, &live.panel);
            live.poll(&mut w, 0, &PollArgs::loop_poll());
            let sent = downs(&dir);
            assert_eq!(sent.len(), 1, "{name} {sent:?}");
            assert_eq!(sent[0]["kind"], "list", "{name}");
        }
    }

    #[test]
    fn a_list_is_sent_with_the_handles_it_saved() {
        let (_f, mut ctx) = send_ctx("list-handles", &[list_msg("aaa1", "n1")]);
        let dir = captured(&mut ctx);
        fake_exe(&ctx, "exit 0");
        let root = std::path::absolute(&ctx.args.root).unwrap();
        let file = root.join("rollout.jsonl");
        let meta = json!({"type": "session_meta", "payload": {"cwd": root.join("work")}});
        fs::write(&file, format!("{meta}\n")).unwrap();
        index(&ctx, "codex", &file, "cx");
        let (mut w, mut live) = (WatchState::default(), Live::new(&ctx));
        sandbox(&ctx, &live.panel);
        live.poll(&mut w, 0, &PollArgs::loop_poll());
        let sent = downs(&dir);
        let h = sent[0]["chats"][0]["h"].as_str().unwrap();
        assert!(!h.is_empty(), "{sent:?}");
        assert_eq!(replies(&ctx)["picks"][h]["sessionId"], "cx", "{h}");
    }

    fn act_msg(id: &str, nonce: &str, act: &str) -> String {
        let more = json!({"v": 3, "h": HANDLE, "id": "s-1"});
        msg(id, &composed(CID, act, nonce, more))
    }

    /// A ctx whose ntfy answers `lines`, s-1's transcript on disk and
    /// fake-cli as an exe that runs `script`, its answer file `answer`.
    fn act_ctx(name: &str, lines: &[String], script: &str, answer: &str) -> (Fake, Ctx) {
        let (fake, ctx) = send_ctx(name, lines);
        fs::write(chat_file(&ctx), "{}\n").unwrap();
        fake_exe(&ctx, script);
        fs::write(exe_of(&ctx).with_file_name("act.json"), answer).unwrap();
        // the exe makes the out file's folder itself; the fake does not
        fs::create_dir_all(Path::new(&ctx.p.data).join("native")).unwrap();
        (fake, ctx)
    }

    fn chat_file(ctx: &Ctx) -> PathBuf {
        std::path::absolute(&ctx.args.root)
            .unwrap()
            .join("s-1.jsonl")
    }

    /// One poll; the ack's `ok` and words, which one push says too.
    /// `short` shortens the exe's wait.
    fn acted(ctx: &mut Ctx, name: &str, act: &str, short: bool) -> (bool, String) {
        let dir = captured(ctx);
        let (mut w, mut live) = (WatchState::default(), Live::new(ctx));
        sandbox(ctx, &live.panel);
        if short {
            live.panel.act_wait.set(Duration::from_secs(2));
        }
        live.poll(&mut w, 0, &PollArgs::loop_poll());
        let sent = downs(&dir);
        assert_eq!(sent.len(), 1, "{name} {sent:?}");
        assert_eq!(sent[0]["kind"], "ack", "{name}");
        assert_eq!(sent[0]["act"], act, "{name}");
        assert!(w.reply_seen("n1"), "{name}");
        let left = fs::read_dir(Path::new(&ctx.p.data).join("native"))
            .unwrap()
            .count();
        assert_eq!(left, 0, "{name}: no answer file stays");
        let say = sent[0]["say"].as_str().unwrap().to_string();
        let pushed = join_urls(&dir);
        assert_eq!(pushed.len(), 1, "{name} {pushed:?}");
        assert!(pushed[0].contains(&say), "{name} {pushed:?}");
        (sent[0]["ok"].as_bool().unwrap(), say)
    }

    const ANSWER: &str = "write-arg --out act.json\n";

    /// What the exe says is the ack's, its `why` goes to replies.log, and the
    /// message sent twice starts it once.
    #[test]
    fn an_archive_and_a_delete_are_the_exes_and_its_answer_the_acks() {
        for (name, act, exit, ok, say, why) in [
            (
                "act-delete",
                "delete",
                0,
                true,
                "Deleted \"start the build\".",
                None,
            ),
            (
                "act-archive-kept",
                "archive",
                1,
                false,
                "that chat could not be archived - replies.log at the PC says why",
                Some("the registry could not be read"),
            ),
        ] {
            let line = act_msg("aaa1", "n1", act);
            let answer = json!({"ok": ok, "say": say, "why": why}).to_string();
            let script = format!("{ANSWER}exit {exit}");
            let lines = [line.clone(), line.replace("aaa1", "aaa2")];
            let (_f, mut ctx) = act_ctx(name, &lines, &script, &answer);
            let got = acted(&mut ctx, name, act, false);
            assert_eq!(got, (ok, say.into()), "{name}");
            let started = calls(&ctx);
            assert_eq!(started.len(), 1, "{name} {started:?}");
            let args: Vec<&str> = started[0].split('\t').collect();
            assert_eq!(args[..5], ["--chat-act", "--format", "1", "--act", act]);
            let value = |flag: &str| args[args.iter().position(|a| *a == flag).unwrap() + 1];
            assert_eq!(value("--sid"), "s-1");
            assert_eq!(value("--title"), "start the build");
            assert!(value("--transcript").ends_with("s-1.jsonl"), "{args:?}");
            assert!(value("--cwd").ends_with("work"), "{args:?}");
            assert!(value("--home").ends_with(".claude"), "{args:?}");
            assert!(Path::new(value("--data")).is_absolute(), "{args:?}");
            assert!(value("--at").parse::<i64>().unwrap() > 0, "{args:?}");
            assert!(!args.contains(&"--len"), "{args:?}");
            let prefix = format!("{act}: ");
            let said: Vec<_> = log(&ctx, "replies.log")
                .into_iter()
                .filter(|l| l.starts_with(&prefix))
                .collect();
            let want: Vec<_> = why.iter().map(|w| format!("{act}: {w}")).collect();
            assert_eq!(said, want, "{name}");
        }
    }

    /// An exe that ends with no answer is not tried again: the ack says what
    /// is on disk. An answer beside an end that is not 0 or 1 is no answer.
    #[test]
    fn an_exe_that_dies_over_an_act_is_answered_from_the_disk() {
        let lie = json!({"ok": true, "say": "Deleted."}).to_string();
        let kept = |done: &str| format!("not {done}, look at the PC");
        for (name, act, end, gone, manifest, ok, say) in [
            (
                "act-dies-kept",
                "delete",
                "exit 101",
                false,
                false,
                false,
                kept("deleted"),
            ),
            (
                "act-hangs-kept",
                "archive",
                "hang",
                false,
                false,
                false,
                kept("archived"),
            ),
            (
                "act-dies-gone",
                "delete",
                "exit 101",
                true,
                false,
                true,
                "Deleted \"start the build\".".into(),
            ),
            (
                "act-dies-part",
                "archive",
                "exit 101",
                true,
                false,
                false,
                "moved to the archive only in part - look at the PC".into(),
            ),
            (
                "act-dies-archived",
                "archive",
                "exit 101",
                true,
                true,
                true,
                "Archived \"start the build\".".into(),
            ),
        ] {
            let line = act_msg("aaa1", "n1", act);
            let lines = [line.clone(), line.replace("aaa1", "aaa2")];
            // the chat goes while the exe runs, as the exe's own work
            let gate = if gone { "wait-line gate 1\n" } else { "" };
            let script = format!("{ANSWER}{gate}{end}");
            let (_f, mut ctx) = act_ctx(name, &lines, &script, &lie);
            if manifest {
                let dir = Path::new(&ctx.p.data).join("archive/claude/s-1");
                fs::create_dir_all(&dir).unwrap();
                fs::write(dir.join("manifest.json"), "{}").unwrap();
            }
            let going = gone.then(|| {
                let chat = chat_file(&ctx);
                let calls = exe_of(&ctx).with_file_name("fake-calls.txt");
                let gate = exe_of(&ctx).with_file_name("gate");
                thread::spawn(move || {
                    for _ in 0..6000 {
                        if calls.exists() {
                            fs::remove_file(chat).unwrap();
                            fs::write(gate, "go\n").unwrap();
                            return;
                        }
                        thread::sleep(Duration::from_millis(10));
                    }
                })
            });
            let got = acted(&mut ctx, name, act, end == "hang");
            assert_eq!(got, (ok, say), "{name}");
            if let Some(t) = going {
                t.join().unwrap();
            }
            assert_eq!(calls(&ctx).len(), 1, "{name}");
            let lines = log(&ctx, "watcher.log");
            let ours = format!("{act} (phone) s-1: ");
            assert_eq!(
                lines.iter().filter(|l| l.contains(&ours)).count(),
                1,
                "{name} {lines:?}"
            );
        }
    }

    #[test]
    fn an_act_refused_here_starts_nothing() {
        for (name, say, more) in [
            ("act-gone", "that chat is gone", json!({})),
            (
                "act-codex",
                "delete is for Claude chats only",
                json!({"provider": "codex"}),
            ),
        ] {
            let line = act_msg("aaa1", "n1", "delete");
            let (_f, mut ctx) = send_ctx(name, &[line]);
            board_pick(&ctx, more);
            if name == "act-gone" {
                // the alert of [board_pick] wrote it
                let _ = fs::remove_file(chat_file(&ctx));
            }
            fake_exe(&ctx, "exit 0");
            fs::create_dir_all(Path::new(&ctx.p.data).join("native")).unwrap();
            let got = acted(&mut ctx, name, "delete", false);
            assert_eq!(got, (false, say.into()), "{name}");
            assert!(calls(&ctx).is_empty(), "{name}");
        }
        let line = act_msg("aaa1", "n1", "delete");
        let (_f, mut ctx) = send_ctx("act-no-exe", &[line]);
        fs::write(chat_file(&ctx), "{}\n").unwrap();
        fs::create_dir_all(Path::new(&ctx.p.data).join("native")).unwrap();
        let got = acted(&mut ctx, "act-no-exe", "delete", false);
        let why = "cannot delete it from here: the overlay's exe is not there";
        assert_eq!(got, (false, why.into()));
        assert!(chat_file(&ctx).exists());
    }
}

// ------------------------------------------------------- the board, refusals

#[test]
fn a_board_is_recorded_for_the_hour_polls_faster_and_counts_for_the_day() {
    let (_f, mut ctx) = send_ctx("board-recorded", &[board_msg("aaa1", "n1")]);
    captured(&mut ctx);
    overlay(&ctx, 1, 0, json!([]));
    Live::new(&ctx).poll(&mut WatchState::default(), 0, &PollArgs::loop_poll());
    let st = replies(&ctx);
    let boards = st["compose"].as_array().unwrap();
    assert_eq!(boards.len(), 1, "{st}");
    assert_eq!(boards[0]["act"], "board");
    let hot = chrono::DateTime::parse_from_rfc3339(st["hotUntil"].as_str().unwrap()).unwrap();
    assert!(hot > Utc::now() + TimeDelta::seconds(90), "{hot}");
    assert!(st["down"]["other"].as_i64().unwrap() >= 1, "{st}");
    for (in_run, want) in [(false, 6), (true, 10)] {
        let got = chatq_core::gates::reply_poll_seconds(
            Some(&st),
            in_run,
            Utc::now(),
            ctx.fl,
            Zone::Local,
        );
        assert_eq!(got, want, "in a run: {in_run}");
    }
}

#[test]
fn a_second_refusal_within_a_minute_is_not_said() {
    let lines = [
        msg("aaa1", &composed(CID, "bogus", "n1", json!({"v": 3}))),
        msg("bbb1", &composed(CID, "bogus2", "n2", json!({"v": 3}))),
    ];
    let (_f, mut ctx) = send_ctx("refused-twice", &lines);
    let dir = captured(&mut ctx);
    let mut w = WatchState::default();
    Live::new(&ctx).poll(&mut w, 0, &PollArgs::loop_poll());
    assert!(w.reply_seen("n1"));
    assert_eq!(downs(&dir).len(), 1, "{:?}", downs(&dir));
    assert_eq!(join_urls(&dir).len(), 1);
}

#[test]
fn a_delete_naming_another_chat_than_the_handles_is_out_of_date_and_keeps_it() {
    let line = msg(
        "aaa1",
        &composed(
            CID,
            "delete",
            "n1",
            json!({"v": 3, "h": HANDLE, "id": "zzzzzzzz"}),
        ),
    );
    let (_f, ctx) = send_ctx("delete-other-id", std::slice::from_ref(&line));
    let (mut w, mut rec) = (WatchState::default(), Rec::new(&ctx));
    walk(&ctx, &mut w, &PollArgs::loop_poll(), &mut rec);
    assert_eq!(
        rec.names(),
        ["turned delete: that list is out of date - refresh it"]
    );
    assert!(Path::new(&ctx.args.root).join("s-1.jsonl").exists());
}

#[test]
fn earlier_of_an_unknown_or_expired_alert_is_an_ack_and_no_push() {
    for (name, id, expired) in [
        ("earlier-unknown", "zzzzzzzzzz", false),
        ("earlier-expired", AID, true),
    ] {
        let line = board_look("earlier", "n1", json!({"from": -1, "h": id}));
        let (_f, mut ctx) = send_ctx(name, &[msg("aaa1", &line)]);
        let dir = captured(&mut ctx);
        if expired {
            let past = -TimeDelta::minutes(1);
            alerts(&ctx, json!({"expires": stamp_utc(Utc::now() + past)}));
        }
        let mut w = WatchState::default();
        Live::new(&ctx).poll(&mut w, 0, &PollArgs::loop_poll());
        let sent = downs(&dir);
        assert_eq!(sent.len(), 1, "{name} {sent:?}");
        assert_eq!(sent[0]["kind"], "ack", "{name}");
        assert_eq!(sent[0]["ok"], false, "{name}");
        assert_eq!(
            sent[0]["say"], "that alert expired - open the chat from the board",
            "{name}"
        );
        assert!(join_urls(&dir).is_empty(), "{name}: no push");
    }
}

/// [send_ctx] whose board showed the chat before its last records.
fn moved_ctx(name: &str, lines: &[String]) -> (Fake, Ctx) {
    let (fake, ctx) = send_ctx(name, lines);
    let mut st = replies(&ctx);
    st["picks"][HANDLE]["at"] = stamp_utc(Utc::now() - TimeDelta::minutes(30)).into();
    fs::write(ctx.p.replies(), st.to_string()).unwrap();
    (fake, ctx)
}

const MOVED: &str = "that chat moved on at the PC - the list is out of date, refresh it";

#[test]
fn a_moved_on_refusal_with_the_days_messages_used_is_pushed_with_no_link() {
    let line = msg("aaa1", &send_of("n1", json!({})));
    let (_f, mut ctx) = moved_ctx("moved-no-budget", std::slice::from_ref(&line));
    let dir = captured(&mut ctx);
    let mut st = replies(&ctx);
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    st["down"] = json!({"day": day, "full": 0, "other": 200});
    fs::write(ctx.p.replies(), st.to_string()).unwrap();
    Live::new(&ctx).poll(&mut WatchState::default(), 0, &PollArgs::loop_poll());
    assert!(downs(&dir).is_empty(), "no ack");
    assert!(queued(&ctx).is_empty());
    let push = join_urls(&dir);
    assert_eq!(push.len(), 1, "{push:?}");
    assert!(push[0].contains(MOVED), "{push:?}");
    assert!(!push[0].contains("&url="), "{push:?}");
}

#[test]
fn a_send_after_the_last_answer_was_read_is_judged_from_that_read() {
    let lines = [
        msg("aaa1", &board_look("read", "n1", json!({}))),
        msg("bbb1", &send_of("n2", json!({}))),
    ];
    let (_f, mut ctx) = moved_ctx("read-then-send", &lines);
    let dir = captured(&mut ctx);
    Live::new(&ctx).poll(&mut WatchState::default(), 0, &PollArgs::loop_poll());
    let sent = downs(&dir);
    assert_eq!(sent[0]["kind"], "reply", "{sent:?}");
    assert_eq!(sent[1]["ok"], true, "{sent:?}");
    assert_eq!(texts(&ctx), [TEXT]);
}

#[test]
fn a_moved_on_refusal_drops_the_kept_board() {
    let line = msg("aaa1", &send_of("n1", json!({})));
    let (_f, mut ctx) = moved_ctx("moved-drops-board", std::slice::from_ref(&line));
    let dir = captured(&mut ctx);
    let mut live = Live::new(&ctx);
    live.board_cache = Some((Utc::now(), json!({})));
    live.poll(&mut WatchState::default(), 0, &PollArgs::loop_poll());
    assert_eq!(downs(&dir)[0]["say"], MOVED);
    assert!(queued(&ctx).is_empty());
    assert!(live.board_cache.is_none());
}

/// An id that is no ntfy id is passed over: not logged, never lastId.
#[test]
fn a_message_id_with_a_line_break_is_neither_logged_nor_the_cursor() {
    let lines = [msg("aaa1", "junk"), msg("zz\nbad", "junk")];
    let (_f, ctx) = walk_ctx("bad-id", &lines);
    let mut w = WatchState::default();
    Poller::default().poll(
        &ctx,
        &mut w,
        0,
        &PollArgs::loop_poll(),
        Utc::now(),
        &mut NoAct,
    );
    assert_eq!(replies(&ctx)["lastId"], "aaa1");
    let said = log(&ctx, "replies.log").join("\n");
    assert!(!said.contains("zz") && !handled(&w, "zz\nbad"), "{said}");
}

#[test]
fn a_send_refused_as_moved_on_goes_once_the_board_is_read_again() {
    let feed = Arc::new(Mutex::new(msg("aaa1", &send_of("n1", json!({})))));
    let body = feed.clone();
    let fake = Fake::start(move |_| ok(body.lock().unwrap().as_bytes()));
    let mut ctx = ctx("moved-then-again", Some(&fake.base));
    board_pick(&ctx, json!({}));
    let mut st = replies(&ctx);
    st["picks"][HANDLE]["at"] = stamp_utc(Utc::now() - TimeDelta::minutes(30)).into();
    fs::write(ctx.p.replies(), st.to_string()).unwrap();
    let dir = captured(&mut ctx);
    let mut w = WatchState::default();
    Live::new(&ctx).poll(&mut w, 0, &PollArgs::loop_poll());
    assert!(queued(&ctx).is_empty());
    // the pick as the next board records it, then the send on it
    board_pick(&ctx, json!({}));
    *feed.lock().unwrap() = msg("bbb1", &send_of("n2", json!({})));
    Live::new(&ctx).poll(&mut w, 0, &PollArgs::loop_poll());
    assert_eq!(texts(&ctx), [TEXT]);
    assert_eq!(downs(&dir).last().unwrap()["ok"], true);
}
