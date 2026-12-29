//! [start]'s choice to pair the first answer with no code: on only where
//! reply.trustJoin is on and the alert was tried through Join alone.

use super::*;
use crate::alert::{Caller, CallerKind};
use crate::testing::{Fake, Scripted};
use chatq_core::culture::Culture;
use chatq_core::paths::Paths;
use chatq_core::time::Flavour;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

struct Fix {
    root: PathBuf,
    paths: Paths,
    env: Fake,
    tr: Scripted,
    logged: RefCell<Vec<String>>,
}

impl Fix {
    fn new(name: &str) -> Fix {
        let root =
            std::env::temp_dir().join(format!("chatq-send-pair-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data")).unwrap();
        let paths = Paths::new(root.to_str().unwrap());
        let cfg = json!({
            "toast": false,
            "join": { "apiKey": { "value": "KEY", "protected": false }, "device": "Pixel" },
            "reply": { "trustJoin": true },
        });
        fs::write(paths.config(), cfg.to_string()).unwrap();
        Fix {
            root,
            paths,
            env: Fake::default(),
            tr: Scripted::default(),
            logged: RefCell::default(),
        }
    }

    fn start(&self, qr: bool) -> Done {
        self.with(|s| start(s, &mut Carry::default(), qr, true).unwrap())
    }

    fn with<R>(&self, f: impl FnOnce(&Sender) -> R) -> R {
        let culture = Culture::invariant();
        let caller = Caller {
            kind: CallerKind::Cli,
            ps: PathBuf::from("pwsh.exe"),
            job_tag: None,
        };
        let log = |s: &str| self.logged.borrow_mut().push(s.to_string());
        let s = Sender {
            paths: &self.paths,
            caller: &caller,
            transport: &self.tr,
            env: &self.env,
            fl: Flavour::Core,
            culture: &culture,
            log: &log,
        };
        f(&s)
    }

    fn config(&self) -> Value {
        config_of(&self.paths)
    }

    fn marked(&self) -> bool {
        self.config()["reply"]["pairing"]["joinOnly"] == json!(true)
    }
}

impl Drop for Fix {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn config_of(p: &Paths) -> Value {
    serde_json::from_str(&fs::read_to_string(p.config()).unwrap()).unwrap()
}

#[test]
fn join_alone_and_trusted_marks_the_pairing() {
    let f = Fix::new("alone");
    let done = f.start(false);
    assert!(done.sent && done.trusted);
    assert!(f.marked(), "{}", f.config()["reply"]["pairing"]["id"]);
    let log = fs::read_to_string(f.paths.log_dir().join("replies.log")).unwrap();
    assert!(
        log.contains("the first answer pairs (reply.trustJoin)"),
        "{log}"
    );
}

#[test]
fn an_answer_that_came_while_join_was_out_is_paired_by_the_start() {
    let f = Fix::new("waiting");
    let paths = Rc::new(f.paths.clone());
    let once = RefCell::new(false);
    *f.tr.on_send.borrow_mut() = Some(Box::new(move |_| {
        if once.replace(true) {
            return;
        }
        let pid = config_of(&paths)["reply"]["pairing"]["id"].clone();
        let mut st: Value =
            serde_json::from_str(&fs::read_to_string(paths.replies()).unwrap()).unwrap();
        st["pairCandidates"] = json!([{"id": "zzzzzz", "pid": pid, "label": "Early phone",
            "code": "123 456",
            "d": {"value": "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc", "protected": false},
            "at": "2026-10-15T14:00:00Z", "expires": "2999-01-01T00:00:00Z"}]);
        fs::write(paths.replies(), st.to_string()).unwrap();
    }));
    let done = f.start(false);
    assert!(done.trusted);
    let cfg = f.config();
    assert_eq!(cfg["reply"]["phone"], "Early phone", "{:?}", f.logged);
    assert!(cfg["reply"]["pairing"].is_null());
}

#[test]
fn a_link_that_went_over_ntfy_too_is_not_trusted() {
    // Join alone when the start looked, ntfy as well by the time it sent
    let f = Fix::new("guess");
    let paths = f.paths.clone();
    *f.env.on_random.borrow_mut() = Some(Box::new(move || {
        let mut cfg = config_of(&paths);
        cfg["ntfy"] = json!({"topic": {"value": "t", "protected": false},
            "server": "https://n.example"});
        fs::write(paths.config(), cfg.to_string()).unwrap();
    }));
    let done = f.start(false);
    assert_eq!(f.tr.to("n.example").len(), 1);
    assert!(done.sent && !done.trusted);
    assert!(!f.marked());
}

#[test]
fn a_qr_code_is_never_trusted() {
    let f = Fix::new("qr");
    let done = f.start(true);
    assert!(done.shown && !done.trusted);
    assert!(!f.marked());
}

/// A query parameter of a sent URL, percent-decoded.
fn param(url: &str, name: &str) -> Option<String> {
    let (_, query) = url.split_once('?')?;
    let raw = query
        .split('&')
        .find_map(|p| p.strip_prefix(name)?.strip_prefix('='))?;
    let mut out = Vec::new();
    let mut b = raw.bytes();
    while let Some(c) = b.next() {
        if c == b'%' {
            let hex = [b.next()?, b.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(c);
        }
    }
    String::from_utf8(out).ok()
}

#[test]
fn the_pairing_push_carries_a_topic_and_no_key_and_neither_is_printed() {
    let f = Fix::new("push");
    let done = f.start(false);
    assert!(done.sent);
    let push = f.tr.to("sendPush");
    assert_eq!(push.len(), 1);
    let url = &push[0].url;
    let title = "\u{1F517} Mk.5 \u{B7} pair";
    assert_eq!(param(url, "title").as_deref(), Some(title));
    assert_eq!(param(url, "dismissOnTouch").as_deref(), Some("true"));
    assert_eq!(param(url, "notificationId"), None);
    let link = param(url, "url").unwrap();
    let rc = replyconfig::read(&f.config(), f.env.now.get(), Flavour::Core);
    let topic = rc.topic.as_ref().map(|t| t.to_string()).unwrap();
    let tail = topic.strip_prefix("chatq-").unwrap();
    assert!(
        tail.len() == 24
            && tail
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    );
    assert!(link.contains(&format!("&t={topic}&")));
    assert!(!link.contains("&k="));
    let replies = fs::read_to_string(f.paths.log_dir().join("replies.log")).unwrap();
    let said = format!("{:?} {:?} {replies}", done.lines, f.logged.borrow());
    assert!(!said.contains(&topic), "the topic was printed");
}

#[test]
fn a_pairing_replaced_between_the_confirms_read_and_its_lock_saves_no_key() {
    let f = Fix::new("replaced");
    f.start(true);
    let pid = f.config()["reply"]["pairing"]["id"].clone();
    let mut st: Value =
        serde_json::from_str(&fs::read_to_string(f.paths.replies()).unwrap()).unwrap();
    st["pairCandidates"] = json!([{"id": "zzzzzz", "pid": pid, "label": "Late phone",
        "code": "123 456",
        "d": {"value": "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc", "protected": false},
        "at": "2026-10-15T14:00:00Z", "expires": "2999-01-01T00:00:00Z"}]);
    fs::write(f.paths.replies(), st.to_string()).unwrap();
    let paths = f.paths.clone();
    *f.env.on_now.borrow_mut() = Some(Box::new(move || {
        let mut cfg = config_of(&paths);
        cfg["reply"]["pairing"]["id"] = json!("replacedpp");
        fs::write(paths.config(), cfg.to_string()).unwrap();
    }));
    let Err(got) = f.with(|s| confirm(s, &mut Carry::default(), By::Id("zzzzzz"), true)) else {
        panic!("confirmed");
    };
    assert_eq!(got.code, "replaced");
    assert!(got.error.starts_with("that pairing was replaced meanwhile"));
    let cfg = f.config();
    assert!(cfg["reply"]["key"].is_null());
    assert_eq!(cfg["reply"]["pairing"]["id"], "replacedpp");
    let after: Value =
        serde_json::from_str(&fs::read_to_string(f.paths.replies()).unwrap()).unwrap();
    assert_eq!(after["pairCandidates"], st["pairCandidates"]);
}

#[test]
fn a_save_that_lands_after_the_first_read_of_config_json_stays() {
    let f = Fix::new("kept");
    let paths = f.paths.clone();
    *f.env.on_random.borrow_mut() = Some(Box::new(move || {
        let mut cfg = config_of(&paths);
        cfg["pairProbe"] = json!("kept");
        fs::write(paths.config(), cfg.to_string()).unwrap();
    }));
    let done = f.start(false);
    assert!(done.sent);
    let cfg = f.config();
    assert_eq!(cfg["pairProbe"], "kept");
    assert!(cfg["reply"]["pairing"]["id"].is_string());
}

#[test]
fn the_log_says_the_link_was_shown_as_a_qr_code_in_the_planned_version() {
    let f = Fix::new("qrlog");
    f.start(true);
    let plan = pairing::qr_plan(
        &f.config(),
        &Where::from_os().machine,
        f.env.now.get(),
        Flavour::Core,
    );
    let log = fs::read_to_string(f.paths.log_dir().join("replies.log")).unwrap();
    assert!(plan.version >= 1);
    assert!(log.contains("pairing started (until 23:15)"), "{log}");
    let line = format!("pairing link shown as a QR code (version {})", plan.version);
    assert!(log.contains(&line), "{log}");
}

#[test]
fn a_new_qr_pairing_replaces_the_open_one_and_refuses_its_answer() {
    let f = Fix::new("again");
    let id = |f: &Fix| {
        f.config()["reply"]["pairing"]["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    for first_is_qr in [true, false] {
        f.start(first_is_qr);
        let old = id(&f);
        f.start(true);
        let new = id(&f);
        assert_ne!(old, new);
        let now = f.env.now.get();
        let rc = replyconfig::read(&f.config(), now, Flavour::Core).triage();
        let ct = chatq_core::wire::b64url_encode(&[1; 64]);
        let got = chatq_core::wire::triage(&format!("chatq2p.{old}.{ct}"), &rc, Flavour::Core);
        assert!(
            format!("{got:?}").contains("for no pairing in progress"),
            "{got:?}"
        );
    }
}

#[test]
fn a_start_begins_the_all_the_time_listen_again_only_with_a_phone_paired() {
    let f = Fix::new("standing");
    let mut cfg = f.config();
    cfg["reply"] = json!({"on": true, "listen": "always",
        "topic": {"value": "tt", "protected": false},
        "key": {"value": "A".repeat(43), "protected": false}});
    fs::write(f.paths.config(), cfg.to_string()).unwrap();
    let standing = |f: &Fix| {
        chatq_core::replystate::read(
            &f.paths.replies(),
            Flavour::Core,
            chatq_core::time::Zone::Local,
        )
        .unwrap()
        .standing
    };
    assert!(f.with(start_standing));
    assert!(standing(&f));
    // switched off since, as -Listen alerts leaves it: a start marks it again
    fs::write(f.paths.replies(), json!({"standing": false}).to_string()).unwrap();
    assert!(f.with(start_standing));
    assert!(standing(&f));
    // no phone paired: nothing to listen for
    cfg["reply"].as_object_mut().unwrap().remove("key");
    fs::write(f.paths.config(), cfg.to_string()).unwrap();
    fs::remove_file(f.paths.replies()).unwrap();
    assert!(!f.with(start_standing));
    assert!(!f.paths.replies().exists());
}

#[test]
fn a_qr_code_that_cannot_be_made_returns_its_error_and_leaves_no_pairing_open() {
    let f = Fix::new("qr-cannot");
    let mut cfg = f.config();
    // more than any QR code holds
    cfg["reply"]["page"] = json!(format!("https://page.invalid/{}", "a".repeat(4000)));
    cfg["reply"]["key"] = json!({"value": "A".repeat(43), "protected": false});
    fs::write(f.paths.config(), cfg.to_string()).unwrap();
    let got = f.with(|s| start(s, &mut Carry::default(), true, true));
    let Err(r) = got else {
        panic!("no code holds that link");
    };
    assert_eq!(r.code, "qr");
    let why = "could not make the QR code: ";
    assert!(r.error.starts_with(why), "{}", r.error);
    let after = f.config();
    assert!(after["reply"]["pairing"].is_null(), "no pairing left open");
    assert!(after["reply"]["key"].is_null(), "the old key stays gone");
    let logged = f.logged.borrow().join("\n");
    let replies = fs::read_to_string(f.paths.log_dir().join("replies.log")).unwrap_or_default();
    assert!(
        format!("{logged}\n{replies}").contains("pairing QR code not made - could not make"),
        "it is logged"
    );
}

#[test]
fn a_pairing_that_cannot_save_config_json_says_config_save_and_sends_nothing() {
    let f = Fix::new("save-locked");
    let lock = f.paths.config().with_file_name("config.lock");
    let held = chatq_core::fsx::try_lock(&lock).unwrap();
    let got = f.with(|s| start(s, &mut Carry::default(), false, true));
    drop(held);
    let Err(r) = got else {
        panic!("config.json is locked");
    };
    assert_eq!(r.code, "config-save");
    assert!(f.config()["reply"]["pairing"].is_null());
}

/// Runs `act` with data/replies.lock held elsewhere until config.json's
/// pairing is gone: whether config.json's lock was free then.
fn config_lock_free_while_replies_wait<R>(f: &Fix, act: impl FnOnce(&Sender) -> R) -> (bool, R) {
    let held = chatq_core::fsx::try_lock(&f.paths.replies_lock()).unwrap();
    let config = f.paths.config();
    let lock = config.with_file_name("config.lock");
    let look = std::thread::spawn(move || {
        let pause = std::time::Duration::from_millis(10);
        let gone = || {
            let text = fs::read_to_string(&config).unwrap_or_default();
            serde_json::from_str::<Value>(&text).is_ok_and(|c| c["reply"]["pairing"].is_null())
        };
        let written = (0..500).any(|_| {
            std::thread::sleep(pause);
            gone()
        });
        let free = written
            && (0..50).any(|_| {
                std::thread::sleep(pause);
                chatq_core::fsx::try_lock(&lock).is_ok()
            });
        drop(held);
        free
    });
    let done = f.with(act);
    (look.join().unwrap(), done)
}

#[test]
fn forget_and_cancel_let_config_json_go_before_they_wait_for_replies_json() {
    let f = Fix::new("one-lock");
    f.start(false);
    let (free, done) = config_lock_free_while_replies_wait(&f, |s| cancel(s).unwrap());
    assert!(free && done.was, "cancel");
    f.start(false);
    let mut cfg = f.config();
    cfg["reply"]["key"] = json!({"value": "AAAA", "protected": false});
    fs::write(f.paths.config(), cfg.to_string()).unwrap();
    let (free, done) = config_lock_free_while_replies_wait(&f, |s| forget(s).unwrap());
    assert!(free && done.was, "forget");
}
