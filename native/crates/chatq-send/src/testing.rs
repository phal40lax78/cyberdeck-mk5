//! Test doubles for the sender: a transport that answers from a script and
//! records every request, and an Env whose clock, idle time, toast, command
//! and sleeps are the test's. Nothing here shows a toast, starts a process or
//! reaches the network.

use crate::command::CommandPlan;
use crate::env::Env;
use crate::transport::{Method, Reply, Request, Transport};
use chatq_core::time::{Instant, Zone};
use chrono::{DateTime, FixedOffset, Utc};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::time::Duration;

pub fn utc(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
}

/// Seoul, so the tests' times are KST as the user's are.
pub fn kst() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

/// One request as the transport saw it.
#[derive(Clone, Debug)]
pub struct Call {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub content_type: Option<String>,
    pub body: Vec<u8>,
    pub timeout: Duration,
}

impl Call {
    pub fn text(&self) -> String {
        String::from_utf8(self.body.clone()).unwrap()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// One scripted answer and the URL part it is for.
type Scripted1 = (Option<String>, Result<Reply, String>);

/// Answers each request with the first scripted answer whose URL filter it
/// matches (a filter of None matches any), or with an empty 200. Every request
/// is recorded.
#[derive(Default)]
pub struct Scripted {
    script: RefCell<VecDeque<Scripted1>>,
    calls: RefCell<Vec<Call>>,
    /// run with each request's URL, for what happens while a send is out
    pub on_send: RefCell<Option<Hook>>,
}

/// What a test does in the middle of a flow.
pub type Hook = Box<dyn Fn(&str)>;

impl Scripted {
    /// The next request whose URL contains `filter` is answered with `body`.
    pub fn reply(&self, filter: Option<&str>, body: &str) -> &Self {
        self.script.borrow_mut().push_back((
            filter.map(str::to_string),
            Ok(Reply {
                status: 200,
                body: body.to_string(),
            }),
        ));
        self
    }

    /// The next request whose URL contains `filter` fails with `why`.
    pub fn fail(&self, filter: Option<&str>, why: &str) -> &Self {
        self.script
            .borrow_mut()
            .push_back((filter.map(str::to_string), Err(why.to_string())));
        self
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls.borrow().clone()
    }

    /// The calls whose URL contains `part`.
    pub fn to(&self, part: &str) -> Vec<Call> {
        self.calls()
            .into_iter()
            .filter(|c| c.url.contains(part))
            .collect()
    }
}

impl Transport for Scripted {
    fn send(&self, r: &Request) -> Result<Reply, String> {
        self.calls.borrow_mut().push(Call {
            method: r.method,
            url: r.url.to_string(),
            headers: r
                .headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            content_type: r.content_type.map(str::to_string),
            body: r.body.to_vec(),
            timeout: r.timeout,
        });
        if let Some(f) = self.on_send.borrow().as_ref() {
            f(r.url);
        }
        let mut s = self.script.borrow_mut();
        let at = s
            .iter()
            .position(|(f, _)| f.as_ref().is_none_or(|f| r.url.contains(f.as_str())));
        match at {
            Some(i) => s.remove(i).unwrap().1,
            None => Ok(Reply {
                status: 200,
                body: String::new(),
            }),
        }
    }
}

/// A world the test sets and reads back.
pub struct Fake {
    pub now: Cell<Instant>,
    pub idle: Cell<Option<f64>>,
    pub character_view: Cell<Option<bool>>,
    pub footer: RefCell<Option<Option<String>>>,
    pub toast_result: RefCell<Result<(), String>>,
    pub command_result: RefCell<Result<i32, String>>,
    pub watcher_alive: Cell<bool>,
    pub sleeps: RefCell<Vec<Duration>>,
    pub toasts: RefCell<Vec<(String, String)>>,
    pub commands: RefCell<Vec<CommandPlan>>,
    pub starts: Cell<u32>,
    pub ask: RefCell<Option<Value>>,
    pub reply_server: RefCell<Option<String>>,
    /// run once, at the next random bytes asked
    pub on_random: RefCell<Option<Box<dyn FnOnce()>>>,
    /// run once, at the next look at the clock
    pub on_now: RefCell<Option<Box<dyn FnOnce()>>>,
    counter: Cell<u8>,
}

impl Default for Fake {
    fn default() -> Fake {
        Fake {
            // 23:00 in Seoul
            now: Cell::new(utc("2026-10-15T14:00:00Z")),
            idle: Cell::new(Some(3600.0)),
            // no footer, no character view: nothing reads the real machine
            character_view: Cell::new(Some(false)),
            footer: RefCell::new(Some(None)),
            toast_result: RefCell::new(Ok(())),
            command_result: RefCell::new(Ok(0)),
            watcher_alive: Cell::new(true),
            sleeps: RefCell::default(),
            toasts: RefCell::default(),
            commands: RefCell::default(),
            starts: Cell::new(0),
            ask: RefCell::default(),
            reply_server: RefCell::default(),
            on_random: RefCell::default(),
            on_now: RefCell::default(),
            counter: Cell::new(1),
        }
    }
}

impl Env for Fake {
    fn now(&self) -> Instant {
        let once = self.on_now.borrow_mut().take();
        if let Some(f) = once {
            f();
        }
        self.now.get()
    }

    fn quiet_now(&self) -> Instant {
        self.now.get()
    }

    fn zone(&self) -> Zone {
        kst()
    }

    fn idle_seconds(&self) -> Option<f64> {
        self.idle.get()
    }

    fn random(&self, buf: &mut [u8]) {
        let once = self.on_random.borrow_mut().take();
        if let Some(f) = once {
            f();
        }
        for b in buf {
            *b = self.counter.get();
            self.counter.set(self.counter.get().wrapping_add(1));
        }
    }

    fn sleep(&self, d: Duration) {
        self.sleeps.borrow_mut().push(d);
    }

    fn toast(&self, title: &str, text: &str) -> Result<(), String> {
        self.toasts
            .borrow_mut()
            .push((title.to_string(), text.to_string()));
        self.toast_result.borrow().clone()
    }

    fn run_command(&self, plan: &CommandPlan) -> Result<i32, String> {
        self.commands.borrow_mut().push(plan.clone());
        self.command_result.borrow().clone()
    }

    fn watcher_alive(&self) -> bool {
        self.watcher_alive.get()
    }

    fn start_watcher(&self) {
        self.starts.set(self.starts.get() + 1);
    }

    fn character_view(&self) -> Option<bool> {
        self.character_view.get()
    }

    fn footer(&self) -> Option<Option<String>> {
        self.footer.borrow().clone()
    }

    fn reply_server(&self) -> Option<String> {
        self.reply_server.borrow().clone()
    }

    fn ask_view(&self, _job: &Value) -> Option<Value> {
        self.ask.borrow().clone()
    }
}
