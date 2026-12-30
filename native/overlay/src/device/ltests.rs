// The L checks of M1, M3 and M8 (docs/desk-device-spec.md 13.1), loopback only:
// the real link against the fake device (fake.rs), each test with a fake and a data
// folder of its own. The link runs in-process on a thread, its test address
// given in `Opts` (a test never sets an environment variable of the shared
// process); `Timing::REAL` is used except where a check says otherwise. Each
// test fires the link's `Stop` at its end and joins it.
//
// The process test at the end runs the real `--device` main in a child (this
// test exe again, filtered to `link_child`), because the argv dispatch lives
// in main.rs's `fn main`, which an integration test cannot reach: the bin has
// no lib, and `CARGO_BIN_EXE_*` exists only for integration tests.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chatq_core::time::Flavour;
use chatq_core::wire::b64url_encode;
use chatq_overlay_collect::chip::{ChipIn, Step};
use chatq_overlay_collect::paths::OverlayPaths;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::addr::OtherAddr;
use super::config::{Carrier, DeviceCfg};
use super::fake::{FIRMWARE, Fake, FakeCable, FakeOpts, small_skin};
use super::link::{self, Opts, Timing};
use super::relay::{self, Relay, Why};
use super::update::Ui;
use super::{Stop, ops, pack, req, tcp, testkit, update};

const KEY: [u8; 32] = [7; 32];
const ID: &str = "abcdefghij";

fn cfg(key: [u8; 32]) -> DeviceCfg {
    DeviceCfg {
        on: true,
        id: ID.into(),
        key: Some(Zeroizing::new(key)),
        carrier: Carrier::Auto,
        skin: "follow".into(),
        chatter: None,
        rest: 10,
        addr: Vec::new(),
        logins: HashMap::new(),
    }
}

/// An open that opens nothing and takes half a second over it; its code says
/// whether it was given the chat's folder.
fn slow_open(i: ChipIn) -> Receiver<Step> {
    let (tx, rx) = channel();
    thread::spawn(move || {
        let _ = tx.send(Step::Judged(0));
        thread::sleep(Duration::from_millis(500));
        let _ = tx.send(Step::Done(if i.cwd == "C:/web" { 0 } else { 30 }));
    });
    rx
}

/// A link running on a thread, stopped and joined when dropped.
struct Running {
    stop: Stop,
    handle: Option<JoinHandle<()>>,
}

impl Running {
    fn start(paths: &OverlayPaths, addr: SocketAddr, key: [u8; 32], timing: Timing) -> Running {
        Running::with(paths, addr, cfg(key), None, timing)
    }

    fn with(
        paths: &OverlayPaths,
        addr: SocketAddr,
        cfg: DeviceCfg,
        ssh: Option<relay::Caller>,
        timing: Timing,
    ) -> Running {
        let stop = Stop::default();
        let opts = Opts {
            paths: paths.clone(),
            cfg,
            test_addr: Some(addr),
            ssh,
            timing,
            host: "TESTPC".into(),
            fl: Flavour::Desktop,
            firmware: paths.data().join("fw"),
            open: slow_open,
        };
        let s = stop.clone();
        let handle = thread::spawn(move || {
            link::run(opts, &s);
        });
        Running {
            stop,
            handle: Some(handle),
        }
    }

    /// Fired and joined: the link has said its `bye` by the time this returns.
    fn finish(mut self) {
        self.stop.fire();
        if let Some(h) = self.handle.take() {
            h.join().expect("the link's thread");
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.fire();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn folder(test: &str) -> (PathBuf, OverlayPaths) {
    let data = testkit::data_dir(test);
    let paths = OverlayPaths::from_data(&data.to_string_lossy());
    (data, paths)
}

fn row(title: &str) -> Value {
    json!({"key": "s:abc", "kind": "session", "status": "idle", "title": title,
           "project": "web", "detail": null, "since": 1, "unread": false, "sessionId": "abc"})
}

fn write_overlay(paths: &OverlayPaths, at: i64, title: &str) {
    chatq_core::fsx::save_text(
        &paths.overlay(),
        &testkit::overlay(at, vec![row(title)]).to_string(),
    )
    .expect("overlay.json");
}

fn wait_until(within: Duration, mut ok: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + within;
    loop {
        if ok() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// [wait_until] for a whole pack: its 367 chunks take as long as the machine
/// makes them, so what fails is `so_far` standing still for `stall`, or 5 min
/// in all, which only a pack sent over and over takes.
fn wait_moving(
    stall: Duration,
    mut so_far: impl FnMut() -> usize,
    mut ok: impl FnMut() -> bool,
) -> bool {
    let end = Instant::now() + Duration::from_secs(300);
    let (mut most, mut moved) = (0, Instant::now());
    loop {
        if ok() {
            return true;
        }
        let now = so_far();
        if now > most {
            (most, moved) = (now, Instant::now());
        }
        if moved.elapsed() >= stall || Instant::now() >= end {
            return false;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn device_json(paths: &OverlayPaths) -> Value {
    std::fs::read_to_string(paths.device_json())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null)
}

fn types(f: &Fake) -> Vec<String> {
    f.received()
        .iter()
        .map(|v| v["t"].as_str().unwrap_or_default().to_string())
        .collect()
}

fn s(secs: u64) -> Duration {
    Duration::from_secs(secs)
}

// ---- L1: a session comes up, and a wrong key is turned away without a word

#[test]
fn a_session_comes_up_in_the_specs_order_and_the_state_file_says_so() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (_, paths) = folder("l1-up");
    write_overlay(&paths, 1, "Fix the login");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("cards", s(5)).is_some(), "{:?}", types(&fake));
    assert_eq!(types(&fake)[..4], ["time", "cfg", "snap", "cards"]);
    let got = fake.received();
    assert!(got[0]["utc"].as_i64().unwrap() > 1_700_000_000_000);
    assert!(got[0]["tz"].is_i64());
    assert_eq!(
        (
            got[1]["rest"].clone(),
            got[1]["skin"].clone(),
            got[1]["host"].clone()
        ),
        (json!(10), json!("default"), json!("TESTPC"))
    );
    assert_eq!(got[2]["rows"][0]["t"], "Fix the login");
    assert_eq!(got[3], json!({"t": "cards", "permit": [], "ask": []}));
    // `up` once the first stat is in, within the state file's second
    assert!(
        wait_until(s(4), || device_json(&paths)["link"]["state"] == "up"),
        "{}",
        device_json(&paths)
    );
    let d = device_json(&paths);
    assert_eq!(d["device"]["fw"], "0.1.0");
    assert_eq!(d["link"]["ip"], "192.168.0.31");
    assert_eq!(d["link"]["carrier"], "wifi");
    assert_eq!(d["pid"], json!(std::process::id()));
    assert_eq!(d["why"], "");
    // a stop says `bye` `closing` first
    link.finish();
    assert_eq!(
        fake.wait_for("bye", s(2)).map(|b| b["why"].clone()),
        Some(json!("closing"))
    );
}

#[test]
fn a_wrong_key_is_refused_and_not_a_word_goes_to_the_device() {
    // the device holds another L
    let fake = Fake::start(FakeOpts::new([9; 32]));
    let (_, paths) = folder("l1-wrong");
    write_overlay(&paths, 1, "x");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(
        wait_until(s(4), || {
            let d = device_json(&paths);
            d["link"]["state"] == "refused" && d["why"] == "proof"
        }),
        "{}",
        device_json(&paths)
    );
    // it saw the PC close and nothing before: no `ready`, no byte after the
    // proof
    assert!(
        wait_until(s(2), || fake.silent_closes() == 1),
        "silent {} stray {}",
        fake.silent_closes(),
        fake.stray_ends()
    );
    assert_eq!(fake.stray_ends(), 0);
    assert_eq!(fake.readies(), 0);
    assert!(fake.received().is_empty());
    link.finish();
}

#[test]
fn a_device_that_is_not_paired_leaves_the_link_searching_with_no_reason() {
    let fake = Fake::start(FakeOpts {
        unpaired: true,
        ..FakeOpts::new(KEY)
    });
    let (_, paths) = folder("l1-unpaired");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(wait_until(s(3), || fake.hellos() >= 1));
    assert!(wait_until(s(3), || device_json(&paths)["link"]["state"] == "searching"));
    thread::sleep(Duration::from_millis(300));
    let d = device_json(&paths);
    assert_eq!(
        (d["link"]["state"].as_str(), d["why"].as_str()),
        (Some("searching"), Some(""))
    );
    assert_eq!(fake.readies(), 0);
    link.finish();
}

// ---- through another computer's SSH

/// A port nothing listens on: the direct dial's.
fn closed_port() -> SocketAddr {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.local_addr().unwrap()
}

#[test]
fn a_computer_that_forwards_nothing_is_gone_through_by_ssh() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (_, paths) = folder("ssh-up");
    write_overlay(&paths, 1, "Fix the login");
    let to = fake.addr();
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    // the first takes no sign-in, the second has the device
    let ssh: relay::Caller = Arc::new(move |c| {
        seen.lock().unwrap().push(c.clone());
        if c.computer == "100.64.0.7" {
            return Err(Why::Login);
        }
        Ok(Relay::bare(tcp::dial(to, s(2)).unwrap()))
    });
    let mut c = cfg(KEY);
    c.addr = OtherAddr::list("100.64.0.7, 192.168.0.40, 100.64.0.8").unwrap();
    c.logins.insert("100.64.0.8".into(), "me".into());
    let link = Running::with(&paths, closed_port(), c, Some(ssh), Timing::REAL);
    assert!(
        wait_until(s(6), || device_json(&paths)["link"]["state"] == "up"),
        "{}",
        device_json(&paths)
    );
    let d = device_json(&paths);
    assert_eq!(d["link"]["via"], "100.64.0.8");
    assert_eq!(d["link"].get("tried"), None);
    // the device's address on the other network is not kept
    assert_eq!(d["link"]["ip"], "");
    link.finish();
    // an address of this PC's own network is no computer to sign in to
    let calls = calls.lock().unwrap();
    let of: Vec<_> = calls
        .iter()
        .map(|c| (c.computer.as_str(), c.login.as_deref()))
        .collect();
    assert_eq!(of, [("100.64.0.7", None), ("100.64.0.8", Some("me"))]);
    assert_eq!(calls[1].device, "chatq-abcde.local");
}

#[test]
fn a_refused_sign_in_is_said_and_waits_for_a_change() {
    let (_, paths) = folder("ssh-login");
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = calls.clone();
    let ssh: relay::Caller = Arc::new(move |c| {
        seen.lock().unwrap().push(c.login.clone());
        Err(Why::Login)
    });
    let mut c = cfg(KEY);
    c.addr = OtherAddr::list("100.64.0.7").unwrap();
    let mut timing = Timing::REAL;
    timing.pace.first = Duration::from_millis(100);
    write_config(&paths, true);
    let link = Running::with(&paths, closed_port(), c, Some(ssh), timing);
    let tried = json!([{"at": "100.64.0.7", "why": "login"}]);
    assert!(wait_until(s(5), || device_json(&paths)["link"]["tried"] == tried));
    // some rounds later it is still said, and was not asked again
    thread::sleep(s(1));
    assert_eq!(device_json(&paths)["link"]["tried"], tried);
    assert_eq!(calls.lock().unwrap().len(), 1);
    // a sign-in name saved: tried at once, with it
    let got = op(
        &paths,
        json!({"op": "set", "addr": "100.64.0.7", "login": {"at": "100.64.0.7", "name": "me"}}),
    );
    assert_eq!(got["ok"], true, "{got}");
    req::put(&paths, "set").unwrap();
    assert!(wait_until(s(5), || calls.lock().unwrap().len() == 2));
    assert_eq!(calls.lock().unwrap()[1].as_deref(), Some("me"));
    link.finish();
}

// ---- the ops' requests, taken by a link with a session up

/// One op as `--device-op` runs it, with nothing on the cable: the answer.
fn op(paths: &OverlayPaths, ask: Value) -> Value {
    let cable = FakeCable::default();
    let env = ops::Env {
        paths: paths.clone(),
        fl: Flavour::Desktop,
        ports: &cable,
        waits: ops::Waits::REAL,
        host: "TESTPC".into(),
        firmware: paths.data().join("fw"),
        log: &|_| {},
    };
    ops::handle(&env, &ask.to_string()).0
}

#[test]
fn forget_with_a_session_up_says_bye_before_the_keys_go() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (_, paths) = folder("forget-up");
    write_config(&paths, true);
    write_overlay(&paths, 1, "x");
    // the lock the link's process holds, by which an op knows that one runs
    let _held = chatq_core::fsx::try_lock(&paths.device_lock()).expect("device.lock");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("cards", s(5)).is_some(), "{:?}", types(&fake));
    let answer = op(&paths, json!({"op": "forget"}));
    assert_eq!(
        (&answer["ok"], &answer["told"]),
        (&json!(true), &json!(true)),
        "{answer}"
    );
    assert_eq!(
        fake.wait_for("bye", s(2)).map(|b| b["why"].clone()),
        Some(json!("forgotten"))
    );
    let config: Value =
        serde_json::from_str(&std::fs::read_to_string(paths.core.config()).expect("config.json"))
            .expect("JSON");
    assert_eq!(config["device"], json!({"on": false}));
    assert_eq!(device_json(&paths)["link"]["state"], "off");
    // nothing is dialled after a forget
    thread::sleep(Duration::from_millis(500));
    assert_eq!(fake.sessions(), 1);
    assert!(req::pending(&paths).is_empty());
    link.finish();
}

#[test]
fn set_with_a_session_up_sends_cfg_again() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (_, paths) = folder("set-up");
    write_config(&paths, true);
    write_overlay(&paths, 1, "x");
    let _held = chatq_core::fsx::try_lock(&paths.device_lock()).expect("device.lock");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("cards", s(5)).is_some(), "{:?}", types(&fake));
    let answer = op(&paths, json!({"op": "set", "rest": 33}));
    assert_eq!(answer["linked"], json!(true), "{answer}");
    assert!(
        wait_until(s(3), || fake
            .received()
            .iter()
            .any(|v| v["t"] == "cfg" && v["rest"] == 33)),
        "{:?}",
        types(&fake)
    );
    assert_eq!(fake.sessions(), 1);
    link.finish();
}

// ---- L2: a snapshot change arrives within 1.5 s

#[test]
fn a_snapshot_change_arrives_within_a_second_and_a_half() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (_, paths) = folder("l2-snap");
    write_overlay(&paths, 1, "Old title");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    let first = fake.wait_for("snap", s(5)).expect("the first snap");
    assert_eq!(first["rows"][0]["t"], "Old title");
    // a file that only moved `at` sends nothing: let a read or two pass
    write_overlay(&paths, 2, "Old title");
    thread::sleep(Duration::from_millis(1300));
    // (one per session: a starved machine can end a session and start another,
    // and each opens with its own `snap`)
    let snaps = types(&fake).iter().filter(|t| *t == "snap").count();
    assert_eq!(snaps, fake.readies());
    // a changed title does
    write_overlay(&paths, 3, "New title");
    let t0 = Instant::now();
    let arrived = wait_until(Duration::from_millis(1500), || {
        fake.received()
            .iter()
            .any(|v| v["t"] == "snap" && v["rows"][0]["t"] == "New title")
    });
    assert!(arrived, "no new snap in {:?}", t0.elapsed());
    link.finish();
}

// ---- L3: an act lands in overlay-cmd

/// `2026-12-22T10:00:00.123456Z`
fn stamp_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 27
        && b.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            19 => *c == b'.',
            26 => *c == b'Z',
            _ => c.is_ascii_digit(),
        })
}

#[test]
fn an_act_lands_in_overlay_cmd_and_one_not_offered_does_not() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (_, paths) = folder("l3-act");
    write_overlay(&paths, 1, "A chat");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    let snap = fake.wait_for("snap", s(5)).expect("a snap to act on");
    assert_eq!(
        snap["rows"][0]["acts"],
        json!(["unread", "snooze", "delete"])
    );
    let acks = |n: usize| {
        wait_until(s(3), || {
            types(&fake).iter().filter(|t| *t == "ack").count() >= n
        })
    };

    fake.send(&json!({"t": "act", "n": 1, "verb": "unread", "key": "s:abc"}));
    assert!(acks(1));
    let ack = fake
        .received()
        .into_iter()
        .find(|v| v["t"] == "ack")
        .unwrap();
    assert_eq!(ack, json!({"t": "ack", "n": 1, "ok": true, "say": ""}));
    let text = std::fs::read_to_string(paths.cmd()).expect("overlay-cmd");
    let (stamp, line) = text.split_once(' ').expect("a stamp and a line");
    assert!(stamp_ok(stamp), "{text:?}");
    assert_eq!(line, "unread s:abc\n");

    // `read` is not offered on a chat that is read already
    fake.send(&json!({"t": "act", "n": 2, "verb": "read", "key": "s:abc"}));
    assert!(acks(2));
    let acks_got: Vec<Value> = fake
        .received()
        .into_iter()
        .filter(|v| v["t"] == "ack")
        .collect();
    assert_eq!(
        acks_got[1],
        json!({"t": "ack", "n": 2, "ok": false, "say": "That list is out of date."})
    );
    assert_eq!(
        std::fs::read_to_string(paths.cmd()).unwrap(),
        text,
        "no second line"
    );
    link.finish();
}

// ---- a chat's card, its open, and what happened to it

const SID: &str = "4f0c2a11-0000-4000-8000-000000000001";

/// overlay.json with Claude chats that can be opened and archived, one per
/// `(id, title)`, their transcripts under the data folder's own home.
fn write_chats(data: &std::path::Path, paths: &OverlayPaths, at: i64, chats: &[(&str, &str)]) {
    let rows = chats
        .iter()
        .map(|(sid, title)| {
            let mut r = row(title);
            r["key"] = json!(format!("s:{sid}"));
            r["sessionId"] = json!(sid);
            r["provider"] = json!("claude");
            r["cwd"] = json!("C:/web");
            r
        })
        .collect();
    let mut f = testkit::overlay(at, rows);
    f["ui"] = json!({"claudeHome": data.join("home").to_string_lossy()});
    chatq_core::fsx::save_text(&paths.overlay(), &f.to_string()).expect("overlay.json");
}

/// One more line said in the chat [SID].
fn say(data: &std::path::Path, who: &str, text: &str) {
    say_at(data, who, text, 0);
}

/// At a minute of its own, for a talk whose order counts.
fn say_at(data: &std::path::Path, who: &str, text: &str, minute: usize) {
    let dir = data.join("home/projects/p");
    std::fs::create_dir_all(&dir).expect("the transcript's folder");
    let line = json!({
        "type": who, "timestamp": format!("2025-12-16T00:{minute:02}:00.000Z"), "sessionId": SID,
        "message": {"role": who, "content": [{"type": "text", "text": text}]},
    });
    chatq_core::fsx::append(&dir.join(format!("{SID}.jsonl")), &format!("{line}\n"))
        .expect("the transcript");
}

fn last(f: &Fake, t: &str) -> Value {
    let all = f.received();
    all.into_iter().rfind(|v| v["t"] == t).unwrap_or_default()
}

/// The `ack` to act `n`, sent here.
fn tap(f: &Fake, n: i64, mut act: Value) -> Value {
    act["t"] = json!("act");
    act["n"] = json!(n);
    f.send(&act);
    let mine = |v: &Value| v["t"] == "ack" && v["n"] == n;
    assert!(
        wait_until(s(3), || f.received().iter().any(mine)),
        "no ack to {act}"
    );
    f.received().into_iter().find(mine).expect("the ack")
}

#[test]
fn a_card_comes_when_opened_and_again_only_when_it_changed() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("card");
    write_chats(&data, &paths, 1, &[(SID, "Fix the login")]);
    say(&data, "user", "The login loops");
    say(&data, "assistant", "Found it.");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("snap", s(5)).is_some());
    let key = format!("s:{SID}");
    assert_eq!(count(&fake, "card"), 0, "none before it is asked for");
    assert_eq!(
        tap(&fake, 1, json!({"verb": "card", "key": key}))["ok"],
        true
    );
    let card = fake.wait_for("card", s(5)).expect("the card");
    assert_eq!(card["k"], json!(key));
    let turns = card["turns"].as_array().expect("turns");
    let said: Vec<_> = turns
        .iter()
        .map(|t| (t["w"].as_str().unwrap(), t["t"].as_str().unwrap()))
        .collect();
    assert_eq!(said, [("me", "The login loops"), ("ai", "Found it.")]);
    // read again every 2 s, and not sent again
    thread::sleep(Duration::from_millis(2600));
    assert_eq!(count(&fake, "card"), 1);
    say(&data, "assistant", "Fixed.");
    let fixed = || last(&fake, "card").to_string().contains("Fixed.");
    assert!(wait_until(s(5), fixed), "{}", last(&fake, "card"));
    // closed: nothing more
    assert_eq!(tap(&fake, 2, json!({"verb": "card-end"}))["ok"], true);
    let cards = count(&fake, "card");
    say(&data, "assistant", "And one more.");
    thread::sleep(Duration::from_millis(2600));
    assert_eq!(count(&fake, "card"), cards);
    link.finish();
}

#[test]
fn a_card_goes_back_a_page_at_a_time_to_the_chats_start() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("card-older");
    write_chats(&data, &paths, 1, &[(SID, "A long chat")]);
    for n in 0..26 {
        let who = if n % 2 == 0 { "user" } else { "assistant" };
        say_at(&data, who, &format!("line {n}."), n);
    }
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("snap", s(5)).is_some());
    let key = format!("s:{SID}");
    let page = |n: i64, arg: &str| {
        let ack = tap(&fake, n, json!({"verb": "card", "key": key, "arg": arg}));
        assert_eq!(ack["ok"], true);
        let want = arg.parse::<u64>().unwrap_or(0);
        let came = || count(&fake, "card") > 0 && last(&fake, "card")["old"]["n"] == want;
        assert!(wait_until(s(5), came), "page {arg}");
        let card = last(&fake, "card");
        let turns = card["turns"].as_array().unwrap().clone();
        let first = turns[0]["t"].as_str().unwrap().to_string();
        let state = card["old"]["s"].as_str().unwrap().to_string();
        assert_eq!(turns.last().unwrap()["t"], "line 25.");
        (turns.len(), first, state)
    };
    assert_eq!(page(1, ""), (10, "line 16.".into(), "more".into()));
    assert_eq!(page(2, "1"), (20, "line 6.".into(), "more".into()));
    assert_eq!(page(3, "2"), (26, "line 0.".into(), "start".into()));
    link.finish();
}

#[test]
fn an_open_is_the_links_own_and_one_at_a_time() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("open");
    write_chats(&data, &paths, 1, &[(SID, "A chat")]);
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("snap", s(5)).is_some());
    let act = json!({"verb": "open", "key": format!("s:{SID}")});
    assert_eq!(tap(&fake, 1, act.clone())["ok"], true);
    let busy = tap(&fake, 2, act.clone());
    assert_eq!(
        (&busy["ok"], &busy["say"]),
        (&json!(false), &json!("Another chat is still opening."))
    );
    let cmd = || std::fs::read_to_string(paths.cmd()).unwrap_or_default();
    let line = format!(" opened s:{SID} 0 none\n");
    assert!(wait_until(s(3), || cmd().ends_with(&line)), "{:?}", cmd());
    assert_eq!(cmd().lines().count(), 1);
    // over: another may begin, a moment after the line. A number of its own
    // each try: [tap] answers with the first ack to one.
    let mut tries = 3..;
    let mut again = || tap(&fake, tries.next().unwrap(), act.clone());
    assert!(wait_until(s(2), || again()["ok"] == true));
    link.finish();
}

#[test]
fn a_new_chat_and_one_archived_from_the_device_are_told_once() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("ev");
    write_chats(&data, &paths, 1, &[(SID, "Old")]);
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("snap", s(5)).is_some());
    let other = SID.replace("01", "02");
    write_chats(&data, &paths, 2, &[(SID, "Old"), (&other, "New")]);
    let new = fake.wait_for("ev", s(4)).expect("an ev");
    assert_eq!(
        (&new["kind"], &new["title"], &new["id"]),
        (&json!("new"), &json!("New"), &json!(1))
    );
    let ack = tap(
        &fake,
        1,
        json!({"verb": "archive", "key": format!("s:{SID}")}),
    );
    assert_eq!(ack["ok"], true);
    let cmd = std::fs::read_to_string(paths.cmd()).expect("overlay-cmd");
    assert!(cmd.ends_with(&format!(" archive s:{SID}\n")), "{cmd:?}");
    // the host takes it
    write_chats(&data, &paths, 3, &[(&other, "New")]);
    assert!(wait_until(s(4), || count(&fake, "ev") == 2));
    let gone = last(&fake, "ev");
    assert_eq!(
        (&gone["kind"], &gone["title"], &gone["id"]),
        (&json!("failed"), &json!("Old"), &json!(2))
    );
    // after the snap that has it no more
    let got = fake.received();
    let ev = got.iter().rposition(|v| v["t"] == "ev").unwrap();
    let snap = got[..ev].iter().rfind(|v| v["t"] == "snap").unwrap();
    assert_eq!(snap["rows"].as_array().unwrap().len(), 1);
    link.finish();
}

#[test]
#[cfg_attr(
    feature = "panel-only",
    ignore = "the views' own: a panel-only build has no skins"
)]
fn a_skin_is_chosen_from_the_cfgs_list_and_the_usage_asked_for() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("choose");
    small_skin(&data, "mine");
    wear(&paths, "default");
    write_overlay(&paths, 1, "x");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    let cfg = fake.wait_for("cfg", s(5)).expect("cfg");
    let ids: Vec<_> = cfg["skins"].as_array().expect("skins").iter().collect();
    assert_eq!(
        (&ids[0]["id"], &ids[1]["id"]),
        (&json!("default"), &json!("mine"))
    );
    assert!(fake.wait_for("snap", s(5)).is_some());
    let cmd = || std::fs::read_to_string(paths.cmd()).unwrap_or_default();
    assert_eq!(
        tap(&fake, 1, json!({"verb": "skin", "arg": "mine"}))["ok"],
        true
    );
    assert!(cmd().ends_with(" skin mine\n"), "{:?}", cmd());
    assert_eq!(tap(&fake, 2, json!({"verb": "usage-ask"}))["ok"], true);
    assert!(cmd().ends_with(" refresh\n"), "{:?}", cmd());
    // listed, and the overlay disguised since
    let state = json!({"skin": "default", "disguise": true});
    chatq_core::fsx::save_text(&paths.state(), &state.to_string()).expect("overlay-state.json");
    assert_eq!(
        tap(&fake, 3, json!({"verb": "skin", "arg": "default"}))["ok"],
        false
    );
    wear(&paths, "default");
    // listed, and gone since
    std::fs::remove_file(data.join("skins/mine/skin.json")).expect("skin.json");
    assert_eq!(
        tap(&fake, 4, json!({"verb": "skin", "arg": "mine"}))["ok"],
        false
    );
    assert_eq!(cmd().lines().count(), 2);
    link.finish();
}

// ---- L4: a cut connection is redialled

#[test]
fn a_cut_connection_is_dialled_again_at_once() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (_, paths) = folder("l4-cut");
    write_overlay(&paths, 1, "x");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("cards", s(5)).is_some());
    // a session that was up, not one that never was: it is redialled with no wait
    thread::sleep(Duration::from_millis(700));
    assert_eq!(fake.readies(), 1);
    fake.cut();
    assert!(
        wait_until(s(2), || fake.readies() == 2),
        "readies {}",
        fake.readies()
    );
    // the new session gets the whole opening again
    assert!(wait_until(s(2), || types(&fake)
        .iter()
        .filter(|t| *t == "cards")
        .count()
        == 2));
    link.finish();
}

#[test]
fn a_session_that_goes_silent_is_ended_and_dialled_again() {
    let fake = Fake::start(FakeOpts {
        pong: false,
        ..FakeOpts::new(KEY)
    });
    let (_, paths) = folder("l4-silent");
    let timing = Timing {
        silence: Duration::from_millis(600),
        ..Timing::REAL
    };
    let link = Running::start(&paths, fake.addr(), KEY, timing);
    // nothing heard after the `stat` for 600 ms: the link ends it and dials
    assert!(
        wait_until(s(5), || fake.readies() >= 2),
        "readies {}",
        fake.readies()
    );
    link.finish();
}

#[test]
fn a_quiet_line_is_pinged_and_a_pong_keeps_the_session() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (_, paths) = folder("l4-ping");
    let timing = Timing {
        ping: Duration::from_millis(300),
        silence: Duration::from_millis(1500),
        ..Timing::REAL
    };
    let link = Running::start(&paths, fake.addr(), KEY, timing);
    thread::sleep(Duration::from_millis(3500));
    let pings = types(&fake).iter().filter(|t| *t == "ping").count();
    assert!(pings >= 5, "{pings} pings");
    // the pongs held it: one session, not redialled every 1.5 s
    assert_eq!(fake.readies(), 1);
    link.finish();
}

// ---- L5: a connection that never says hello does not keep a second one out

fn raw(addr: SocketAddr) -> TcpStream {
    let c = TcpStream::connect(addr).expect("the fake's port");
    c.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
    c
}

/// Whether the other side has closed it (EOF or a reset); a quiet read is not.
fn closed(c: &mut TcpStream) -> bool {
    let mut b = [0u8; 1];
    match c.read(&mut b) {
        Ok(0) => true,
        Ok(_) => false,
        Err(e) => !matches!(
            e.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ),
    }
}

#[test]
fn two_squatters_older_than_a_second_do_not_keep_the_link_out() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let mut older = raw(fake.addr());
    let mut newer = raw(fake.addr());
    assert!(wait_until(s(1), || fake.sessions() == 2));
    thread::sleep(Duration::from_millis(1100));
    let (_, paths) = folder("l5-room");
    write_overlay(&paths, 1, "x");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    // the room is full of connections past the second: the oldest makes way
    assert!(
        wait_until(s(2), || fake.readies() == 1),
        "readies {}",
        fake.readies()
    );
    assert!(wait_until(s(1), || closed(&mut older)));
    assert!(!closed(&mut newer), "the newer squatter keeps its place");
    link.finish();
}

#[test]
fn a_squatter_alone_is_shut_at_the_3_s_deadline() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let mut c = raw(fake.addr());
    let t0 = Instant::now();
    assert!(wait_until(s(5), || closed(&mut c)));
    let took = t0.elapsed();
    assert!(
        took >= Duration::from_millis(2900) && took <= Duration::from_millis(3500),
        "shut after {took:?}"
    );
}

#[test]
fn a_third_connection_is_refused_while_two_younger_than_a_second_wait() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let _a = raw(fake.addr());
    let _b = raw(fake.addr());
    assert!(wait_until(s(1), || fake.sessions() == 2));
    let mut third = raw(fake.addr());
    assert!(wait_until(s(1), || closed(&mut third)));
    assert_eq!(fake.refused(), 1);
    assert_eq!(fake.sessions(), 2);
}

// ---- M3: skin packs, and the mood

/// overlay-state.json: the overlay wears `skin`, undisguised.
fn wear(paths: &OverlayPaths, skin: &str) {
    let state = json!({"skin": skin, "disguise": false});
    chatq_core::fsx::save_text(&paths.state(), &state.to_string()).expect("overlay-state.json");
}

/// A data folder whose overlay wears `mine`, a skin the fake has not.
fn skinned(test: &str) -> (PathBuf, OverlayPaths) {
    let (data, paths) = folder(test);
    small_skin(&data, "mine");
    wear(&paths, "mine");
    write_overlay(&paths, 1, "x");
    (data, paths)
}

fn count(f: &Fake, t: &str) -> usize {
    types(f).iter().filter(|v| *v == t).count()
}

fn src(data: &std::path::Path, id: &str) -> String {
    pack::src_of(data, id).expect("its src")
}

/// A small pack's size: it fits where two of the 40 000 byte ones went.
const SMALL: usize = 20_000;

/// A cache file for `mine` of `size` bytes and more, which the link sends as it
/// is: the header, the `src` and the hash, which is all that is looked at.
fn padded_cache(data: &std::path::Path, paths: &OverlayPaths, size: usize) {
    let manifest = json!({"src": src(data, "mine")}).to_string();
    let mut b = b"CQSK\x01\0\0\0".to_vec();
    b.extend((manifest.len() as u32).to_le_bytes());
    b.extend(0u32.to_le_bytes());
    b.extend(manifest.as_bytes());
    b.resize(size, 7);
    let hex = chatq_core::fsx::sha256_hex(&b);
    b.extend((0..32).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hex")));
    std::fs::create_dir_all(paths.device_pack()).expect("data/device-pack");
    std::fs::write(paths.device_pack().join("mine.cqs"), b).expect("the cache");
}

/// A ready cache for `mine` where no pack is encoded (wic is Windows'). On
/// Windows there is none: the link converts the skin itself and keeps it, and
/// the tests that call this are the ones that see it do so.
fn ready_cache(data: &std::path::Path, paths: &OverlayPaths) {
    if !cfg!(windows) {
        padded_cache(data, paths, SMALL);
    }
}

#[test]
#[cfg_attr(
    feature = "panel-only",
    ignore = "the views' own: a panel-only build has no skins"
)]
fn a_pack_is_offered_waits_for_file_go_and_arrives_whole() {
    let fake = Fake::start(FakeOpts {
        hold: true,
        ..FakeOpts::new(KEY)
    });
    let (data, paths) = skinned("m3-send");
    ready_cache(&data, &paths);
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    let offer = fake.wait_for("file", s(10)).expect("an offer");
    let cached = std::fs::read(paths.device_pack().join("mine.cqs")).expect("the cache");
    assert_eq!(
        (&offer["name"], &offer["size"], &offer["sha256"]),
        (
            &json!("skins/mine.cqs"),
            &json!(cached.len()),
            &json!(chatq_core::fsx::sha256_hex(&cached))
        )
    );
    thread::sleep(Duration::from_millis(700));
    assert_eq!(count(&fake, "chunk"), 0, "bytes before file-go");
    let cfgs = count(&fake, "cfg");
    fake.send(&json!({"t": "file-go", "n": offer["n"]}));
    assert!(
        wait_until(s(5), || count(&fake, "cfg") > cfgs),
        "{:?}",
        types(&fake)
    );
    assert_eq!(fake.stored("mine"), Some(cached));
    // `file-end`, then the clock again and the skin to wear
    let got = types(&fake);
    let end = got.iter().position(|t| t == "file-end").expect("file-end");
    let after: Vec<&str> = got[end + 1..]
        .iter()
        .map(String::as_str)
        .filter(|t| ["time", "cfg"].contains(t))
        .collect();
    assert_eq!(after, ["time", "cfg"]);
    assert!(
        wait_until(s(3), || device_json(&paths)["work"]["say"] == "Sent."),
        "{}",
        device_json(&paths)
    );
    link.finish();
}

#[test]
#[cfg_attr(
    feature = "panel-only",
    ignore = "the views' own: a panel-only build has no skins"
)]
fn a_snap_goes_while_a_pack_does() {
    let fake = Fake::start(FakeOpts {
        slow: Duration::from_millis(15),
        ..FakeOpts::new(KEY)
    });
    let (data, paths) = skinned("m3-snap");
    padded_cache(&data, &paths, 1_500_000);
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    let began = Instant::now();
    assert!(wait_until(s(10), || count(&fake, "chunk") > 0));
    write_overlay(&paths, 2, "Meanwhile");
    assert!(
        wait_moving(
            s(10),
            || count(&fake, "chunk"),
            || count(&fake, "file-end") == 1
        ),
        "{} chunks",
        count(&fake, "chunk")
    );
    let got = fake.received();
    let snap = got
        .iter()
        .position(|v| v["t"] == "snap" && v["rows"][0]["t"] == "Meanwhile");
    let end = got.iter().position(|v| v["t"] == "file-end");
    assert!(snap.is_some() && snap < end, "snap {snap:?}, end {end:?}");
    // a Mac has had 6 here: the chunks and the time say how fast they went
    assert_eq!(
        fake.readies(),
        1,
        "{} chunks in {:?}",
        count(&fake, "chunk"),
        began.elapsed()
    );
    link.finish();
}

/// A device that reads nothing for 8 s, over the 5 s a write once had, and
/// goes on: a Mac's loopback did so to a slow fake, a slow Wi-Fi may.
#[test]
#[cfg_attr(
    feature = "panel-only",
    ignore = "the views' own: a panel-only build has no skins"
)]
fn a_device_that_stops_reading_for_a_while_keeps_its_session() {
    let fake = Fake::start(FakeOpts {
        nap: Some((20, s(8))),
        ..FakeOpts::new(KEY)
    });
    let (data, paths) = skinned("m3-nap");
    padded_cache(&data, &paths, 6_000_000);
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(
        wait_until(s(60), || count(&fake, "file-end") == 1),
        "{} chunks, {} readies",
        count(&fake, "chunk"),
        fake.readies()
    );
    assert_eq!(fake.readies(), 1);
    link.finish();
}

/// A device that stops reading for good is let go of, and dialled again.
#[test]
#[cfg_attr(
    feature = "panel-only",
    ignore = "the views' own: a panel-only build has no skins"
)]
fn a_device_that_stops_reading_is_dropped() {
    let fake = Fake::start(FakeOpts {
        nap: Some((20, s(120))),
        ..FakeOpts::new(KEY)
    });
    let (data, paths) = skinned("m3-stuck");
    padded_cache(&data, &paths, 6_000_000);
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(wait_until(s(10), || count(&fake, "chunk") >= 20));
    let stuck = Instant::now();
    assert!(wait_until(s(40), || fake.readies() == 2), "still held");
    // the write's limit and the dial after it
    assert!(stuck.elapsed() > s(10), "{:?}", stuck.elapsed());
    link.finish();
}

#[test]
#[cfg_attr(
    feature = "panel-only",
    ignore = "the views' own: a panel-only build has no skins"
)]
fn a_sync_request_is_taken_shown_in_device_json_and_removed() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = skinned("m3-sync");
    ready_cache(&data, &paths);
    let _held = chatq_core::fsx::try_lock(&paths.device_lock()).expect("device.lock");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(wait_until(s(10), || fake.stored("mine").is_some()));
    // the device has it now: only a sync sends it again
    let answer = op(&paths, json!({"op": "sync", "id": "mine"}));
    assert_eq!(answer["outcome"], "queued", "{answer}");
    assert!(
        wait_until(s(10), || count(&fake, "file-end") == 2
            && req::pending(&paths).is_empty()),
        "{:?}",
        types(&fake)
    );
    let work = device_json(&paths)["work"].clone();
    let size = fake.stored("mine").expect("stored").len();
    assert_eq!(
        work,
        json!({"what": "sync", "id": "mine", "sent": size, "total": size, "say": "Sent."})
    );
    link.finish();
}

#[test]
#[cfg_attr(
    feature = "panel-only",
    ignore = "the views' own: a panel-only build has no skins"
)]
fn a_pack_goes_by_itself_once_an_hour_and_sync_forces_it() {
    let fake = Fake::start(FakeOpts {
        spoil: true,
        ..FakeOpts::new(KEY)
    });
    let (data, paths) = skinned("m3-hour");
    ready_cache(&data, &paths);
    let _held = chatq_core::fsx::try_lock(&paths.device_lock()).expect("device.lock");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    let said = |paths: &OverlayPaths| device_json(paths)["work"]["say"].clone();
    assert!(
        wait_until(s(10), || said(&paths) == "The skin did not arrive whole."),
        "{}",
        device_json(&paths)
    );
    // the device still has not got it, and says so again
    for _ in 0..3 {
        fake.send_stat();
        thread::sleep(Duration::from_millis(300));
    }
    assert_eq!(count(&fake, "file"), 1);
    op(&paths, json!({"op": "sync"}));
    assert!(
        wait_until(s(10), || count(&fake, "file") == 2
            && req::pending(&paths).is_empty()),
        "{:?}",
        types(&fake)
    );
    link.finish();
}

#[test]
#[cfg_attr(
    feature = "panel-only",
    ignore = "the views' own: a panel-only build has no skins"
)]
fn a_session_cut_in_a_transfer_sends_the_pack_again_in_the_next() {
    let fake = Fake::start(FakeOpts {
        slow: Duration::from_millis(5),
        ..FakeOpts::new(KEY)
    });
    let (data, paths) = skinned("m3-cut");
    padded_cache(&data, &paths, 1_500_000);
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(wait_until(s(10), || count(&fake, "chunk") > 0));
    fake.cut();
    assert!(
        wait_until(s(20), || fake.stored("mine").is_some()),
        "readies {}, offers {}",
        fake.readies(),
        count(&fake, "file")
    );
    assert_eq!((fake.readies(), count(&fake, "file")), (2, 2));
    link.finish();
}

#[test]
#[cfg_attr(
    feature = "panel-only",
    ignore = "the views' own: a panel-only build has no skins"
)]
fn room_is_made_oldest_first_and_never_of_the_pack_on_show() {
    let (data, paths) = folder("m3-room");
    small_skin(&data, "old");
    small_skin(&data, "mine");
    wear(&paths, "old");
    ready_cache(&data, &paths);
    write_overlay(&paths, 1, "x");
    let held = |id: &str, src: &str| (id.to_string(), src.to_string(), 40_000);
    let fake = Fake::start(FakeOpts {
        packs: vec![
            held("old", &src(&data, "old")),
            held("a", "0000000000000000"),
            held("b", "0000000000000000"),
            held("c", "0000000000000000"),
        ],
        free: 10_000,
        // a `stat` and a `pong` from before the first `rm` reach the PC after
        // it: neither is its answer, and no third pack goes
        crossed: true,
        ..FakeOpts::new(KEY)
    });
    let timing = Timing {
        ping: Duration::from_millis(100),
        ..Timing::REAL
    };
    let link = Running::start(&paths, fake.addr(), KEY, timing);
    assert!(wait_until(s(5), || device_json(&paths)["link"]["state"] == "up"));
    assert_eq!(count(&fake, "file"), 0, "it has what it wears");
    assert!(wait_until(s(5), || count(&fake, "ping") > 0));
    wear(&paths, "mine");
    assert!(
        wait_until(s(10), || fake.stored("mine").is_some()),
        "{:?}",
        types(&fake)
    );
    let removed: Vec<Value> = fake
        .received()
        .into_iter()
        .filter(|v| v["t"] == "rm")
        .map(|v| v["name"].clone())
        .collect();
    assert_eq!(removed, [json!("skins/a.cqs"), json!("skins/b.cqs")]);
    link.finish();
}

#[test]
#[cfg_attr(
    feature = "panel-only",
    ignore = "the views' own: a panel-only build has no skins"
)]
fn a_pack_with_no_room_left_for_it_is_not_sent() {
    let fake = Fake::start(FakeOpts {
        free: 30_000,
        ..FakeOpts::new(KEY)
    });
    let (data, paths) = skinned("m3-full");
    ready_cache(&data, &paths);
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(
        wait_until(s(10), || device_json(&paths)["work"]["say"]
            == "No room on the device for this skin."),
        "{}",
        device_json(&paths)
    );
    assert_eq!(count(&fake, "file"), 0);
    // the stat does not say what is on show, so the built-in is asked for too,
    // and the device keeps it
    assert_eq!(count(&fake, "rm"), 1);
    fake.send_stat();
    let kept = || device_json(&paths)["device"]["packs"][0]["id"] == "default";
    assert!(wait_until(s(3), kept), "{}", device_json(&paths));
    link.finish();
}

// ---- M8: a firmware, and the report of a crash

/// A paired data folder with firmware 0.2.0 shipped, linked to a fake; the
/// lock is the link's, by which the op knows that one runs.
fn updating(test: &str, o: FakeOpts) -> (OverlayPaths, Fake, Running, impl Sized + use<>) {
    asked(test, o, json!({"op": "update"}))
}

/// The same, with the `ask` it begins with.
fn asked(test: &str, o: FakeOpts, ask: Value) -> (OverlayPaths, Fake, Running, impl Sized + use<>) {
    let fake = Fake::start(o);
    let (_, paths) = folder(test);
    write_config(&paths, true);
    write_overlay(&paths, 1, "x");
    update::put(&paths.data().join("fw"), Ui::Character, "0.2.0", 10_000);
    let held = chatq_core::fsx::try_lock(&paths.device_lock()).expect("device.lock");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("cards", s(5)).is_some(), "{:?}", types(&fake));
    let answer = op(&paths, ask);
    assert_eq!(answer["outcome"], "queued", "{answer}");
    (paths, fake, link, held)
}

fn says(paths: &OverlayPaths, words: &str) -> bool {
    let work = || device_json(paths)["work"].clone();
    wait_until(s(10), || {
        work()["what"] == "update" && work()["say"].as_str().is_some_and(|t| t.contains(words))
    })
}

#[test]
fn a_firmware_goes_only_after_install_and_the_next_session_says_it_runs() {
    let hold = FakeOpts {
        hold: true,
        ..FakeOpts::new(KEY)
    };
    let (paths, fake, link, _held) = updating("m8-send", hold);
    let offer = fake.wait_for("file", s(10)).expect("an offer");
    assert_eq!(
        (&offer["name"], &offer["fw"], &offer["size"]),
        (&json!(FIRMWARE), &json!("0.2.0"), &json!(10_000))
    );
    thread::sleep(Duration::from_millis(500));
    assert_eq!(count(&fake, "chunk"), 0, "bytes before Install");
    fake.send(&json!({"t": "file-go", "n": offer["n"]}));
    assert!(says(&paths, "Installed."), "{}", device_json(&paths));
    assert_eq!(fake.stored(FIRMWARE), Some(vec![0xE9; 10_000]));
    assert!(req::pending(&paths).is_empty());
    fake.cut();
    assert!(
        says(&paths, "The device runs it."),
        "{}",
        device_json(&paths)
    );
    assert_eq!(device_json(&paths)["device"]["fw"], "0.2.0");
    // asked for again: nothing to send
    op(&paths, json!({"op": "update"}));
    assert!(wait_until(s(5), || req::pending(&paths).is_empty()));
    assert_eq!(count(&fake, "file"), 1);
    link.finish();
}

#[test]
fn the_other_firmware_of_the_same_number_goes_both_ways() {
    let (paths, fake, link, _held) = updating("m8-switch", FakeOpts::new(KEY));
    update::put(&paths.data().join("fw"), Ui::Panel, "0.2.0", 12_000);
    assert!(says(&paths, "Installed."), "{}", device_json(&paths));
    fake.cut();
    assert!(says(&paths, "The device runs it."), "the first");
    for (files, ui) in [(2, "panel"), (3, "character")] {
        op(&paths, json!({"op": "update", "ui": ui}));
        assert!(wait_until(s(10), || count(&fake, "file") == files), "{ui}");
        assert!(says(&paths, "Installed."), "{ui}");
        fake.cut();
        let runs = || device_json(&paths)["device"].clone();
        assert!(wait_until(s(10), || runs()["ui"] == ui), "{ui}");
        assert_eq!(runs()["fw"], "0.2.0");
        assert!(says(&paths, "The device runs it."), "{ui}");
    }
    // the one it runs already: nothing to send
    op(&paths, json!({"op": "update", "ui": "character"}));
    assert!(wait_until(s(5), || req::pending(&paths).is_empty()));
    assert_eq!(count(&fake, "file"), 3);
    link.finish();
}

#[test]
fn a_switch_gone_back_from_is_said() {
    let mut o = FakeOpts {
        back: true,
        ..FakeOpts::new(KEY)
    };
    o.stat["fw"] = json!("0.2.0");
    o.stat["ui"] = json!("panel");
    let ask = json!({"op": "update", "ui": "character"});
    let (paths, fake, link, _held) = asked("m8-switch-back", o, ask);
    assert!(says(&paths, "Installed."), "{}", device_json(&paths));
    fake.cut();
    assert!(says(&paths, "went back"), "{}", device_json(&paths));
    link.finish();
}

/// A forward that takes in all the PC sends at once and hands it on as fast as
/// the device reads, as another PC's Tailscale does.
fn greedy(to: SocketAddr) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let addr = listener.local_addr().expect("its address");
    thread::spawn(move || {
        for pc in listener.incoming() {
            let (Ok(mut pc), Ok(mut dev)) = (pc, TcpStream::connect(to)) else {
                return;
            };
            let (mut from_pc, mut from_dev) = (
                pc.try_clone().expect("the PC's side"),
                dev.try_clone().expect("the device's side"),
            );
            let (tx, rx) = channel::<Vec<u8>>();
            thread::spawn(move || {
                let mut buf = [0; 16 * 1024];
                while let Ok(n @ 1..) = from_pc.read(&mut buf) {
                    let _ = tx.send(buf[..n].to_vec());
                }
            });
            thread::spawn(move || {
                for bytes in rx {
                    if dev.write_all(&bytes).is_err() {
                        return;
                    }
                }
                let _ = dev.shutdown(Shutdown::Both);
            });
            thread::spawn(move || {
                let mut buf = [0; 16 * 1024];
                while let Ok(n @ 1..) = from_dev.read(&mut buf) {
                    if pc.write_all(&buf[..n]).is_err() {
                        return;
                    }
                }
                let _ = pc.shutdown(Shutdown::Both);
            });
        }
    });
    addr
}

#[test]
fn a_firmware_through_a_greedy_forward_does_not_end_in_silence() {
    // 2 MB in 512 frames of 10 ms: 5 s and more at the device's pace, against
    // 1.5 s of silence allowed
    const SIZE: usize = 2 * 1024 * 1024;
    let fake = Fake::start(FakeOpts {
        slow: Duration::from_millis(10),
        ..FakeOpts::new(KEY)
    });
    let (_, paths) = folder("m8-greedy");
    write_config(&paths, true);
    write_overlay(&paths, 1, "x");
    update::put(&paths.data().join("fw"), Ui::Character, "0.2.0", SIZE);
    let _held = chatq_core::fsx::try_lock(&paths.device_lock()).expect("device.lock");
    let timing = Timing {
        silence: Duration::from_millis(1500),
        ping: Duration::from_millis(500),
        ..Timing::REAL
    };
    let link = Running::start(&paths, greedy(fake.addr()), KEY, timing);
    assert!(fake.wait_for("cards", s(5)).is_some(), "{:?}", types(&fake));
    op(&paths, json!({"op": "update"}));
    assert!(
        wait_until(s(40), || fake.stored(FIRMWARE).is_some()
            || fake.readies() > 1),
        "{}",
        device_json(&paths)
    );
    assert_eq!(fake.readies(), 1, "the session ended on the way");
    assert_eq!(fake.stored(FIRMWARE).map(|b| b.len()), Some(SIZE));
    link.finish();
}

#[test]
fn a_firmware_gone_back_from_is_said() {
    let back = FakeOpts {
        back: true,
        ..FakeOpts::new(KEY)
    };
    let (paths, fake, link, _held) = updating("m8-back", back);
    assert!(says(&paths, "Installed."), "{}", device_json(&paths));
    fake.cut();
    assert!(
        says(&paths, "went back to firmware 0.1.0"),
        "{}",
        device_json(&paths)
    );
    link.finish();
}

#[test]
fn a_firmware_refused_sends_no_byte() {
    for (why, words) in [
        ("declined", "Not now"),
        ("timeout", "nobody"),
        ("name", "over USB"),
    ] {
        let no = FakeOpts {
            refuse: Some(why),
            ..FakeOpts::new(KEY)
        };
        let (paths, fake, link, _held) = updating(&format!("m8-{why}"), no);
        assert!(says(&paths, words), "{}", device_json(&paths));
        assert_eq!(count(&fake, "chunk"), 0);
        assert!(req::pending(&paths).is_empty());
        link.finish();
    }
}

#[test]
fn a_firmware_that_came_broken_is_said() {
    let spoil = FakeOpts {
        spoil: true,
        ..FakeOpts::new(KEY)
    };
    let (paths, fake, link, _held) = updating("m8-hash", spoil);
    assert!(
        says(&paths, "did not arrive whole"),
        "{}",
        device_json(&paths)
    );
    assert_eq!(fake.stored(FIRMWARE), None);
    link.finish();
}

#[test]
fn a_crash_report_is_answered() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (_, paths) = folder("m8-crash");
    write_overlay(&paths, 1, "x");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("cards", s(5)).is_some(), "{:?}", types(&fake));
    fake.send(&json!({"t": "crash", "why": "panic", "fw": "0.1.0"}));
    assert!(fake.wait_for("crash-ok", s(3)).is_some());
    link.finish();
}

#[test]
#[cfg_attr(
    feature = "panel-only",
    ignore = "the views' own: a panel-only build has no skins"
)]
fn a_skin_that_follows_notices_the_overlays_change() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("m3-follow");
    small_skin(&data, "mine");
    ready_cache(&data, &paths);
    write_overlay(&paths, 1, "x");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert_eq!(fake.wait_for("cfg", s(5)).expect("cfg")["skin"], "default");
    let worn = |id: &str| {
        fake.received()
            .iter()
            .any(|v| v["t"] == "cfg" && v["skin"] == id)
    };
    wear(&paths, "mine");
    assert!(wait_until(s(3), || worn("mine")), "{:?}", types(&fake));
    assert!(wait_until(s(10), || fake.stored("mine").is_some()));
    // a skin nobody has: the built-in
    wear(&paths, "nope");
    // the last one: a late cfg for "mine" may still come first
    let last = || fake.received().into_iter().rfind(|v| v["t"] == "cfg");
    let back = || last().expect("cfg")["skin"] == "default";
    assert!(wait_until(s(3), back), "{:?}", last());
    link.finish();
}

#[test]
fn a_theme_picked_on_the_pc_reaches_the_device() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (_, paths) = folder("look");
    write_overlay(&paths, 1, "x");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    let first = fake.wait_for("cfg", s(5)).expect("cfg");
    let look = first["look"].as_object().expect("look");
    assert_eq!(look.len(), 20);
    assert_eq!(first["look"]["accent"], "ff5ef6ff");
    assert_eq!(first["look"]["edge"], "555ef6ff");
    assert_eq!(first["look"]["washNeed"], 56);
    assert_eq!(first["look"]["washWork"], 26);
    let theme = json!({"overlay": {"theme": "light"}}).to_string();
    chatq_core::fsx::save_text(&paths.core.config(), &theme).expect("config.json");
    let light = || {
        let last = fake.received().into_iter().rfind(|v| v["t"] == "cfg");
        last.is_some_and(|v| v["look"]["accent"] == "ff0969da" && v["look"]["washNeed"] == 38)
    };
    assert!(wait_until(s(3), light), "{:?}", types(&fake));
    link.finish();
}

#[test]
fn a_finished_chat_pleases_the_mascot_and_it_passes() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (_, paths) = folder("m3-mood");
    let put = |at: i64, status: &str| {
        let mut r = row("A chat");
        r["status"] = json!(status);
        let snap = testkit::overlay(at, vec![r]).to_string();
        chatq_core::fsx::save_text(&paths.overlay(), &snap).expect("overlay.json");
    };
    let mood = |m: &str| {
        fake.received()
            .iter()
            .rfind(|v| v["t"] == "snap")
            .is_some_and(|v| v["mood"] == m)
    };
    put(1, "busy");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(wait_until(s(5), || mood("ready")), "{:?}", fake.received());
    put(2, "idle");
    assert!(
        wait_until(s(3), || mood("pleased")),
        "{:?}",
        fake.received()
    );
    // no new file: time alone ends it
    assert!(wait_until(s(10), || mood("idle")), "{:?}", fake.received());
    link.finish();
}

// ---- M5: lines and the question menu

/// The bodies of type `t` so far.
fn bodies(f: &Fake, t: &str) -> Vec<Value> {
    f.received().into_iter().filter(|v| v["t"] == t).collect()
}

#[test]
fn a_line_is_sent_and_ended() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("m5-line");
    testkit::quiet_clock(&data, chrono::Utc::now().timestamp_millis());
    let put = |at: i64, status: &str| {
        let mut r = row("A chat");
        r["status"] = json!(status);
        let snap = testkit::overlay(at, vec![r]).to_string();
        chatq_core::fsx::save_text(&paths.overlay(), &snap).expect("overlay.json");
    };
    put(1, "busy");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("snap", s(5)).is_some(), "{:?}", types(&fake));
    // the lines' first look is at the first second
    thread::sleep(Duration::from_millis(1500));
    put(2, "waiting");
    let say = fake.wait_for("say", s(5)).expect("a say");
    assert_eq!(say["pri"], "P1", "{say}");
    put(3, "busy");
    let end = fake.wait_for("say-end", s(5)).expect("its end");
    assert_eq!(end["id"], say["id"]);
    link.finish();
}

/// The overlay's Demo mode, told as app/cue.rs tells it: its rows, box and
/// mood on the device, a made-up row's delete back as a patch, all gone with
/// the scene and nothing said of it.
#[test]
fn a_demo_on_the_pc_is_a_demo_on_the_device() {
    use super::demo::{Say, Scene, Share, over};
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("m5-demo");
    testkit::quiet_clock(&data, chrono::Utc::now().timestamp_millis());
    write_overlay(&paths, 1, "Real");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("cards", s(5)).is_some(), "{:?}", types(&fake));
    assert!(wait_until(s(5), || paths.device_json().exists()));
    let mut share = Share::default();
    let scene = Scene {
        began: 1,
        mood: Some("smug".into()),
        say: Some(Say {
            n: 1,
            name: "Ada".into(),
            text: "Hi.".into(),
        }),
        ..Scene::default()
    };
    let patch = json!({"only": true, "rows": [{
        "key": "demo:1", "title": "Ship it", "provider": "claude", "status": "idle",
        "sessionId": "x", "since": 5}]});
    let now = chrono::Utc::now().timestamp_millis();
    share.put(&data, scene, &[patch], now);
    let last = || bodies(&fake, "snap").pop().expect("a snap");
    let titles = |v: &Value| -> Vec<String> {
        let rows = v["rows"].as_array().unwrap();
        rows.iter()
            .map(|r| r["t"].as_str().unwrap().into())
            .collect()
    };
    assert!(
        wait_until(s(2), || titles(&last()) == ["Ship it"]),
        "{}",
        last()
    );
    assert_eq!(last()["mood"], "smug");
    let say = fake.wait_for("say", s(2)).expect("the scene's box");
    assert_eq!(
        (&say["name"], &say["boxes"]),
        (&json!("Ada"), &json!(["Hi."]))
    );

    fake.send(&json!({"t": "act", "n": 1, "verb": "delete", "key": "demo:1"}));
    assert_eq!(fake.wait_for("ack", s(3)).expect("an ack")["ok"], true);
    let sent = std::fs::read_to_string(data.join("scene-in")).expect("scene-in");
    assert!(sent.contains(r#""remove":true"#), "{sent}");
    assert!(!paths.cmd().exists(), "the host is not asked");

    over(&data);
    assert!(fake.wait_for("say-end", s(2)).is_some());
    assert!(
        wait_until(s(2), || titles(&last()) == ["Real"]),
        "{}",
        last()
    );
    link.finish();
}

#[test]
fn the_question_menu_opens_is_picked_from_and_closed() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("m5-menu");
    testkit::quiet_clock(&data, chrono::Utc::now().timestamp_millis());
    write_overlay(&paths, 1, "x");
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(fake.wait_for("cards", s(5)).is_some(), "{:?}", types(&fake));
    fake.send(&json!({"t": "talk", "do": "open"}));
    let rows = || {
        bodies(&fake, "talk")
            .into_iter()
            .find(|b| !b["rows"].as_array().unwrap().is_empty())
    };
    assert!(wait_until(s(20), || rows().is_some()), "{:?}", types(&fake));
    let n = rows().unwrap()["n"].as_u64().unwrap();
    // a stale pick is ignored
    fake.send(&json!({"t": "talk", "do": "pick", "n": n - 1, "row": 0}));
    thread::sleep(Duration::from_millis(500));
    assert_eq!(bodies(&fake, "talk").last().unwrap()["n"], n);
    fake.send(&json!({"t": "talk", "do": "pick", "n": n, "row": 0}));
    // lit, cut, then the node's words by the talk's own clock
    let answered = || {
        bodies(&fake, "talk")
            .iter()
            .any(|b| b["n"].as_u64() > Some(n) && b["lit"] == -1 && b["text"] != "")
    };
    assert!(wait_until(s(5), answered), "{:?}", bodies(&fake, "talk"));
    fake.send(&json!({"t": "talk", "do": "close"}));
    thread::sleep(Duration::from_millis(500));
    let had = count(&fake, "talk");
    thread::sleep(s(3));
    assert_eq!(count(&fake, "talk"), had);
    assert_eq!(count(&fake, "talk-end"), 0);
    link.finish();
}

// ---- the process: --device's own main, in a child

/// The child's side of the process test: this test exe, run as
/// `link_child --exact`, becomes `--device`'s main when the parent has set the
/// variable, and is no test at all (it returns) when it has not.
#[test]
fn link_child() {
    let Ok(data) = std::env::var("CHATQ_DEVICE_TEST_CHILD") else {
        return;
    };
    std::process::exit(super::main(data));
}

struct Kill(Child);

impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_link(data: &std::path::Path, addr: SocketAddr) -> Kill {
    let mut c = Command::new(std::env::current_exe().expect("the test exe"));
    c.args(["device::ltests::link_child", "--exact", "--test-threads=1"])
        .env("CHATQ_DEVICE_TEST_CHILD", data)
        .env("CHATQ_DEVICE_ADDR", addr.to_string())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    no_window(&mut c);
    Kill(c.spawn().expect("the child"))
}

/// CREATE_NO_WINDOW: without it each child got a Windows Terminal tab (main.rs
/// says why the exe has no console of its own).
#[cfg(windows)]
fn no_window(c: &mut Command) {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn no_window(_: &mut Command) {}

fn exit_within(c: &mut Kill, within: Duration) -> Option<i32> {
    let until = Instant::now() + within;
    loop {
        if let Ok(Some(st)) = c.0.try_wait() {
            return st.code();
        }
        if Instant::now() >= until {
            return None;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn write_config(paths: &OverlayPaths, on: bool) {
    let key = testkit::protect(&b64url_encode(&KEY));
    let c = json!({"device": {"on": on, "id": ID, "key": {"value": key, "protected": true}}});
    std::fs::write(paths.core.config(), c.to_string()).expect("config.json");
}

#[test]
fn the_link_process_stops_within_5_s() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("process");
    write_config(&paths, true);
    write_overlay(&paths, 1, "x");
    let mut first = spawn_link(&data, fake.addr());
    assert!(
        wait_until(s(10), || fake.readies() == 1),
        "no session came up"
    );
    assert!(wait_until(s(4), || device_json(&paths)["link"]["state"] == "up"));
    assert!(paths.device_log().exists(), "data/logs/device.log");

    // a second on the same data folder finds the lock held: 1
    let mut second = spawn_link(&data, fake.addr());
    assert_eq!(exit_within(&mut second, s(10)), Some(1));

    // the host's pipe closing: a `bye` `closing`, and an exit 0 well inside
    // the host's 5 s
    let closed_at = Instant::now();
    drop(first.0.stdin.take());
    assert_eq!(exit_within(&mut first, s(5)), Some(0));
    let took = closed_at.elapsed();
    assert!(took < s(5), "{took:?}");
    assert_eq!(
        fake.wait_for("bye", s(1)).map(|b| b["why"].clone()),
        Some(json!("closing"))
    );
    let d = device_json(&paths);
    assert_eq!(d["link"]["state"], "off", "{d}");
    let log = std::fs::read_to_string(paths.device_log()).unwrap();
    assert!(log.contains("start pid="), "{log}");
    assert!(log.contains("device: stopped"), "{log}");
}

#[test]
fn a_config_that_is_off_exits_0_at_once_and_says_off() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("process-off");
    write_config(&paths, false);
    let mut c = spawn_link(&data, fake.addr());
    assert_eq!(exit_within(&mut c, s(10)), Some(0));
    assert_eq!(device_json(&paths)["link"]["state"], "off");
    assert_eq!(fake.sessions(), 0, "it dialled nothing");
}

#[test]
fn a_test_address_outside_loopback_is_not_dialled_and_exits_1() {
    let (data, paths) = folder("process-addr");
    write_config(&paths, true);
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["device::ltests::link_child", "--exact", "--test-threads=1"])
        .env("CHATQ_DEVICE_TEST_CHILD", &data)
        .env("CHATQ_DEVICE_ADDR", "192.168.0.2:47216")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    no_window(&mut c);
    let mut child = Kill(c.spawn().expect("the child"));
    assert_eq!(exit_within(&mut child, s(10)), Some(1));
}

// ---- M6: the cards, and an answer to one

#[test]
fn an_ans_lands_in_its_answer_file_unopened() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("m6-ans");
    testkit::permit(&data);
    let _hook = testkit::ask(&data);
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    let cards = fake.wait_for("cards", s(5)).expect("cards");
    assert_eq!(cards["permit"][0]["rid"], testkit::PERMIT_RID);
    assert_eq!(cards["ask"][0]["rid"], testkit::ASK_RID);
    // `raw` is no sealed message at all: the link does not look
    fake.send(
        &json!({"t": "ans", "n": 1, "kind": "ask", "rid": testkit::ASK_RID, "raw": "no.seal"}),
    );
    let ack = fake.wait_for("ack", s(3)).expect("an ack");
    assert_eq!((&ack["n"], &ack["ok"]), (&json!(1), &json!(true)), "{ack}");
    let file = data
        .join("ask")
        .join(format!("{}.ans.json", testkit::ASK_RID));
    let wrote: Value =
        serde_json::from_str(&std::fs::read_to_string(file).expect("the answer")).expect("JSON");
    assert_eq!(
        (&wrote["v"], &wrote["rid"], &wrote["via"], &wrote["raw"]),
        (
            &json!(1),
            &json!(testkit::ASK_RID),
            &json!("device"),
            &json!("no.seal")
        )
    );
    link.finish();
}

#[test]
fn a_card_whose_hook_is_dead_is_not_sent() {
    let fake = Fake::start(FakeOpts::new(KEY));
    let (data, paths) = folder("m6-dead");
    drop(testkit::ask(&data));
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    let cards = fake.wait_for("cards", s(5)).expect("cards");
    assert_eq!(cards, json!({"t": "cards", "permit": [], "ask": []}));
    link.finish();
}

#[test]
#[cfg_attr(
    feature = "panel-only",
    ignore = "the views' own: a panel-only build has no skins"
)]
fn cards_go_while_a_pack_does() {
    let fake = Fake::start(FakeOpts {
        slow: Duration::from_millis(15),
        ..FakeOpts::new(KEY)
    });
    let (data, paths) = skinned("m6-pack");
    padded_cache(&data, &paths, 1_500_000);
    let link = Running::start(&paths, fake.addr(), KEY, Timing::REAL);
    assert!(wait_until(s(10), || count(&fake, "chunk") > 0));
    testkit::permit(&data);
    assert!(
        wait_moving(
            s(10),
            || count(&fake, "chunk"),
            || count(&fake, "file-end") == 1
        ),
        "{} chunks",
        count(&fake, "chunk")
    );
    let got = fake.received();
    let card = got
        .iter()
        .position(|v| v["t"] == "cards" && v["permit"][0]["rid"] == testkit::PERMIT_RID);
    let end = got.iter().position(|v| v["t"] == "file-end");
    assert!(card.is_some() && card < end, "cards {card:?}, end {end:?}");
    link.finish();
}
