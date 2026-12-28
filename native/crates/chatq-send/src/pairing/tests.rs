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
        start(&s, &mut Carry::default(), qr, true).unwrap()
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
