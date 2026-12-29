//! Dying pages from the watcher: a push to the phone when chatqd panics or
//! cannot start its successor, by a path that writes no file and starts no
//! process (the 2026-12-18 full-disk incident: every alert went through a
//! step file, the alert log and `replies.json`, so none went out).
//!
//! The channel is read from config.json once, at the start of `watch`, and
//! its secrets are opened there and held in memory ([Pager::load]), so a page
//! needs neither the disk nor DPAPI. It goes through chatq-send's own
//! [ntfy_push] and [send_join] over chatqd's [Transport], never
//! [Sender](chatq_send::Sender), which writes the alert log, `replies.json`
//! and `held.jsonl`. A page checks no quiet hours, no away gate, no
//! `liveAlerts` and no `phoneEvents`: it needs only a configured ntfy topic
//! or Join key and device.
//!
//! One page per kind per [EVERY], kept in memory; a page that failed frees
//! its kind after [RETRY]. The send runs on its own thread and the caller
//! waits at most `wait` for it, so a hook on a panicking thread never hangs
//! on the network.

use chatq_core::culture::Culture;
use chatq_core::json::{get, truthy};
use chatq_core::secret;
use chatq_core::time::Flavour;
use chatq_send::Transport;
use chatq_send::join::{JoinPush, send_join};
use chatq_send::ntfy::{ntfy_push, post_ntfy};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// How long a caller waits for a page: the transport's 8 s (`quick`) and a
/// second for the connect to give up.
pub const WAIT: Duration = Duration::from_secs(9);

/// One page per kind this often.
const EVERY: Duration = Duration::from_secs(30 * 60);

/// A kind whose page failed may be tried again after this.
const RETRY: Duration = Duration::from_secs(60);

/// chatq's priority 2: ntfy's 5 (urgent) and Join's 2.
const URGENT: i32 = 2;

/// What a Join page's title starts with, as an alert's starts with its
/// event's mark; the overlay host's pager has the same.
const JOIN_MARK: &str = "\u{1F6A8} ";

/// What a page says. `kind` is the rate-limit key and Join's notification id,
/// so a repeat replaces the one on the phone. Neither `title` nor `text` may
/// carry a secret.
pub struct Page {
    pub kind: &'static str,
    pub title: String,
    pub text: String,
}

/// What became of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// at least one channel took it
    Sent,
    /// every channel failed: the fixed text of the failures
    Failed(String),
    /// this kind went less than [EVERY] ago
    Limited,
    /// no ntfy topic and no Join key and device: nothing to send through
    NoChannel,
    /// the send was still going when the caller's wait ran out
    Pending,
}

type Log = Arc<dyn Fn(&str) + Send + Sync>;

struct Inner {
    /// a config of plain `{value, protected: false}` secrets: only the
    /// channels that opened, and `join.icon` as config.json has it
    cfg: Value,
    ntfy: bool,
    join: bool,
    culture: Culture,
    fl: Flavour,
    wire: Arc<dyn Transport + Send + Sync>,
    log: Log,
    /// per kind, the first moment it may page again
    next: Mutex<HashMap<&'static str, Instant>>,
}

/// A cheap, clonable handle on the loaded channel.
#[derive(Clone)]
pub struct Pager(Arc<Inner>);

impl Pager {
    /// Opens `cfg`'s secrets now: `ntfy.topic` (with `ntfy.server` and
    /// `ntfy.token`) makes the ntfy channel, `join.apiKey` with a truthy
    /// `join.device` the Join channel. A secret that does not open here is no
    /// channel. Logs which channels are ready.
    pub fn load(
        cfg: &Value,
        fl: Flavour,
        culture: Culture,
        wire: Arc<dyn Transport + Send + Sync>,
        log: Log,
    ) -> Pager {
        let plain = |s: &str| json!({ "value": s, "protected": false });
        let mut out = Map::new();

        let ntfy_cfg = get(Some(cfg), "ntfy");
        let mut ntfy = Map::new();
        if let Some(topic) = secret::unprotect(get(ntfy_cfg, "topic")).filter(|t| !t.is_empty()) {
            ntfy.insert("topic".into(), plain(&topic));
            if let Some(server) = get(ntfy_cfg, "server").filter(|s| truthy(Some(*s))) {
                ntfy.insert("server".into(), server.clone());
            }
            if let Some(token) = secret::unprotect(get(ntfy_cfg, "token")).filter(|t| !t.is_empty())
            {
                ntfy.insert("token".into(), plain(&token));
            }
        }
        let has_ntfy = !ntfy.is_empty();
        if has_ntfy {
            out.insert("ntfy".into(), Value::Object(ntfy));
        }

        let join_cfg = get(Some(cfg), "join");
        let device = get(join_cfg, "device").filter(|d| truthy(Some(*d)));
        let key = secret::unprotect(get(join_cfg, "apiKey")).filter(|k| !k.is_empty());
        let has_join = device.is_some() && key.is_some();
        if let (Some(device), Some(key)) = (device, key) {
            let mut join = Map::new();
            join.insert("apiKey".into(), plain(&key));
            join.insert("device".into(), device.clone());
            // absent, chatq-send's `push_url` sends its own `JOIN_ICON`
            if let Some(icon) = get(join_cfg, "icon") {
                join.insert("icon".into(), icon.clone());
            }
            out.insert("join".into(), Value::Object(join));
        }

        let ready: Vec<&str> = [(has_ntfy, "ntfy"), (has_join, "join")]
            .into_iter()
            .filter(|(on, _)| *on)
            .map(|(_, n)| n)
            .collect();
        if ready.is_empty() {
            (*log)("pager: no ntfy topic or Join key set - a dying page cannot go out");
        } else {
            (*log)(&format!("pager: ready ({})", ready.join(", ")));
        }
        Pager(Arc::new(Inner {
            cfg: Value::Object(out),
            ntfy: has_ntfy,
            join: has_join,
            culture,
            fl,
            wire,
            log,
            next: Mutex::new(HashMap::new()),
        }))
    }

    /// [Pager::page_at] now.
    pub fn page(&self, page: Page, wait: Duration) -> Outcome {
        self.page_at(Instant::now(), page, wait)
    }

    /// Sends `page` on a thread of its own and waits at most `wait` for it:
    /// [Outcome::Pending] when it is still going. Nothing here blocks on a
    /// lock the caller may hold, or panics.
    pub fn page_at(&self, now: Instant, page: Page, wait: Duration) -> Outcome {
        let (tx, rx) = mpsc::channel();
        let me = self.clone();
        let spawned = std::thread::Builder::new()
            .name("pager".into())
            .spawn(move || {
                let _ = tx.send(me.deliver(now, &page));
            });
        if spawned.is_err() {
            return Outcome::Failed("no thread to send on".into());
        }
        rx.recv_timeout(wait).unwrap_or(Outcome::Pending)
    }

    fn deliver(&self, now: Instant, page: &Page) -> Outcome {
        let me = &*self.0;
        if !me.ntfy && !me.join {
            return Outcome::NoChannel;
        }
        {
            let mut next = me.next.lock().unwrap_or_else(|e| e.into_inner());
            if next.get(page.kind).is_some_and(|t| *t > now) {
                return Outcome::Limited;
            }
            next.insert(page.kind, now + EVERY);
        }
        // the channels at once: the wait is one timeout, not two
        let (ntfy, join) = std::thread::scope(|s| {
            let a = me.ntfy.then(|| s.spawn(|| self.send_ntfy(page)));
            let b = me.join.then(|| s.spawn(|| self.send_join(page)));
            let a = a.map(|h| h.join().unwrap_or_else(|_| Some("send panicked".into())));
            let b = b.map(|h| h.join().unwrap_or_else(|_| Some("send panicked".into())));
            (a, b)
        });
        let outcomes: Vec<(&str, Option<String>)> = [("ntfy", ntfy), ("join", join)]
            .into_iter()
            .filter_map(|(n, r)| r.map(|r| (n, r)))
            .collect();
        for (name, r) in &outcomes {
            match r {
                None => (*me.log)(&format!("pager: {} sent ({name})", page.kind)),
                Some(e) => (*me.log)(&format!("pager: {} failed ({name}): {e}", page.kind)),
            }
        }
        if outcomes.iter().any(|(_, r)| r.is_none()) {
            return Outcome::Sent;
        }
        me.next
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(page.kind, now + RETRY);
        let why: Vec<String> = outcomes
            .into_iter()
            .map(|(n, r)| format!("{n}: {}", r.unwrap_or_default()))
            .collect();
        Outcome::Failed(why.join("; "))
    }

    /// ntfy: None when sent, else why not. One try of 8 s.
    fn send_ntfy(&self, page: &Page) -> Option<String> {
        let me = &*self.0;
        let push = match ntfy_push(&me.cfg, &page.title, &page.text, URGENT, "", &[]) {
            Ok(p) => p,
            Err(e) => return Some(e),
        };
        post_ntfy(&push, true, &*me.wire, &|_| {})
    }

    /// Join: None when sent, else why not. One try of 8 s, no spoken line.
    /// The title goes after [JOIN_MARK].
    fn send_join(&self, page: &Page) -> Option<String> {
        let me = &*self.0;
        let title = format!("{JOIN_MARK}{}", page.title);
        let push = JoinPush {
            title: &title,
            text: &page.text,
            priority: URGENT,
            quick: true,
            no_say: true,
            tag: page.kind,
            ..Default::default()
        };
        send_join(&me.cfg, &push, &me.culture, me.fl, &*me.wire, &|_| {})
    }
}

/// The pager of this process, set once by `watch`.
static SHARED: OnceLock<Pager> = OnceLock::new();

/// Keeps `pager` for [shared]; a second call changes nothing.
pub fn install(pager: Pager) {
    let _ = SHARED.set(pager);
}

/// The page of a panic: what the hook sends. `msg` and `at` are the panic's
/// own text and ` @ file:line`.
pub fn panic_page(pager: Option<&Pager>, msg: &str, at: &str) -> Outcome {
    let Some(pager) = pager else {
        return Outcome::NoChannel;
    };
    let text: String = format!("chatqd panicked: {msg}{at}")
        .chars()
        .take(300)
        .collect();
    pager.page(
        Page {
            kind: "chatqd-panic",
            title: "chatq: the watcher panicked".into(),
            text,
        },
        WAIT,
    )
}

/// The page when the fuse is blown: chatqd will not be started again for
/// this version. Queued prompts are kept.
pub fn fuse_page(pager: Option<&Pager>, version: &str) -> Outcome {
    let Some(pager) = pager else {
        return Outcome::NoChannel;
    };
    pager.page(
        Page {
            kind: "chatqd-fuse",
            title: "chatq: the native watcher gave up".into(),
            text: format!(
                "The native watcher failed 3 times for {version} and will not be started again. Queued prompts are kept. Run chatdoctor at the PC, or update chatq."
            ),
        },
        WAIT,
    )
}

/// The page when the next chatqd did not start.
pub fn start_failed_page(pager: Option<&Pager>, version: &str) -> Outcome {
    let Some(pager) = pager else {
        return Outcome::NoChannel;
    };
    pager.page(
        Page {
            kind: "chatqd-start",
            title: "chatq: the watcher did not restart".into(),
            text: format!(
                "chatqd {version} could not be started again. Queued prompts are kept; run chatdoctor at the PC."
            ),
        },
        WAIT,
    )
}

/// The page, tried once, when phone replies cannot be read: `text` says why
/// and what mends it.
pub fn blocked_page(pager: Option<&Pager>, text: &str) -> Outcome {
    let Some(pager) = pager else {
        return Outcome::NoChannel;
    };
    pager.page(
        Page {
            kind: "chatqd-blocked",
            title: "chatq: phone replies cannot be read".into(),
            text: text.into(),
        },
        WAIT,
    )
}

/// The installed pager, for the paths that page without a handle of their own.
pub fn shared() -> Option<&'static Pager> {
    SHARED.get()
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use chatq_send::{Method, Reply, Request};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// What a fake wire saw, by request.
    #[derive(Clone, Debug)]
    pub(crate) struct Seen {
        pub method: Method,
        pub url: String,
        pub auth: Option<String>,
        pub body: String,
    }

    /// A transport that records and answers; never the network. `delay` holds
    /// each send, `answer` is the reply (Err is the failure's text).
    pub(crate) struct Fake {
        seen: Mutex<Vec<Seen>>,
        answer: Mutex<Result<String, String>>,
        delay: Duration,
        pub calls: AtomicUsize,
    }

    impl Fake {
        pub fn new() -> Arc<Fake> {
            Arc::new(Fake {
                seen: Mutex::new(Vec::new()),
                answer: Mutex::new(Ok(r#"{"success":true}"#.into())),
                delay: Duration::ZERO,
                calls: AtomicUsize::new(0),
            })
        }
        pub fn failing() -> Arc<Fake> {
            let f = Fake::new();
            *f.answer.lock().unwrap() = Err("the server did not answer".into());
            f
        }
        pub fn slow(delay: Duration) -> Arc<Fake> {
            Arc::new(Fake {
                seen: Mutex::new(Vec::new()),
                answer: Mutex::new(Ok(String::new())),
                delay,
                calls: AtomicUsize::new(0),
            })
        }
        pub fn seen(&self) -> Vec<Seen> {
            self.seen.lock().unwrap().clone()
        }
    }

    impl Transport for Fake {
        fn send(&self, r: &Request) -> Result<Reply, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(self.delay);
            self.seen.lock().unwrap().push(Seen {
                method: r.method,
                url: r.url.to_string(),
                auth: r
                    .headers
                    .iter()
                    .find(|(k, _)| *k == "Authorization")
                    .map(|(_, v)| v.to_string()),
                body: String::from_utf8_lossy(r.body).into_owned(),
            });
            self.answer
                .lock()
                .unwrap()
                .clone()
                .map(|body| Reply { status: 200, body })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::Fake;
    use super::*;
    use chatq_send::Method;
    use std::sync::atomic::Ordering;

    type Lines = Arc<Mutex<Vec<String>>>;

    fn lines() -> (Lines, Log) {
        let l: Lines = Arc::new(Mutex::new(Vec::new()));
        let l2 = l.clone();
        (
            l,
            Arc::new(move |t: &str| l2.lock().unwrap().push(t.into())),
        )
    }

    fn ntfy_cfg() -> Value {
        json!({ "ntfy": {
            "topic": { "value": "my-topic", "protected": false },
            "token": { "value": "tok", "protected": false },
        }})
    }

    fn join_cfg() -> Value {
        json!({ "join": {
            "apiKey": { "value": "KEY", "protected": false },
            "device": "dev1",
        }})
    }

    fn load(cfg: &Value, wire: &Arc<Fake>) -> (Pager, Lines) {
        let (l, log) = lines();
        let p = Pager::load(cfg, Flavour::Core, Culture::invariant(), wire.clone(), log);
        (p, l)
    }

    fn a_page(kind: &'static str) -> Page {
        Page {
            kind,
            title: "T".into(),
            text: "body".into(),
        }
    }

    const FAST: Duration = Duration::from_secs(5);

    #[test]
    fn an_ntfy_page_is_one_urgent_post_with_the_bearer_and_no_file() {
        let wire = Fake::new();
        let (p, _) = load(&ntfy_cfg(), &wire);
        assert_eq!(p.page(a_page("k"), FAST), Outcome::Sent);
        let seen = wire.seen();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].method, Method::Post);
        assert_eq!(seen[0].url, "https://ntfy.sh");
        assert_eq!(seen[0].auth.as_deref(), Some("Bearer tok"));
        let body: Value = serde_json::from_str(&seen[0].body).unwrap();
        assert_eq!(body["topic"], "my-topic");
        assert_eq!(body["priority"], 5);
        assert_eq!(body["title"], "T");
    }

    #[test]
    fn a_join_page_is_one_get_with_the_key_and_device() {
        let wire = Fake::new();
        let (p, _) = load(&join_cfg(), &wire);
        assert_eq!(p.page(a_page("k"), FAST), Outcome::Sent);
        let seen = wire.seen();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].method, Method::Get);
        let u = &seen[0].url;
        assert!(
            u.contains("apikey=KEY") && u.contains("deviceNames=dev1"),
            "{u}"
        );
        // the title after the mark, U+1F6A8 and a space
        assert!(
            u.contains("priority=2") && u.contains("title=%F0%9F%9A%A8%20T&"),
            "{u}"
        );
        // chatq's icon unless `join.icon` says otherwise, "" being none
        assert!(
            u.contains("&icon=https%3A%2F%2Fraw.githubusercontent.com"),
            "{u}"
        );
        for (icon, want) in [
            (
                json!("https://e/i.png"),
                Some("&icon=https%3A%2F%2Fe%2Fi.png"),
            ),
            (json!(""), None),
        ] {
            let wire = Fake::new();
            let mut cfg = join_cfg();
            cfg["join"]["icon"] = icon;
            let (p, _) = load(&cfg, &wire);
            assert_eq!(p.page(a_page("k"), FAST), Outcome::Sent);
            let u = &wire.seen()[0].url;
            match want {
                Some(w) => assert!(u.contains(w), "{u}"),
                None => assert!(!u.contains("icon="), "{u}"),
            }
        }
    }

    #[test]
    fn both_channels_are_paged_when_both_are_set() {
        let wire = Fake::new();
        let mut cfg = ntfy_cfg();
        cfg["join"] = join_cfg()["join"].clone();
        let (p, l) = load(&cfg, &wire);
        assert_eq!(l.lock().unwrap()[0], "pager: ready (ntfy, join)");
        assert_eq!(p.page(a_page("k"), FAST), Outcome::Sent);
        let mut methods: Vec<_> = wire.seen().iter().map(|s| s.method.as_str()).collect();
        methods.sort();
        assert_eq!(methods, ["GET", "POST"]);
    }

    #[test]
    fn quiet_hours_away_and_the_event_list_do_not_stop_a_page() {
        let wire = Fake::new();
        let mut cfg = ntfy_cfg();
        cfg["quietMinutes"] = json!(0);
        cfg["liveAlerts"] = json!(false);
        cfg["phoneEvents"] = json!([]);
        cfg["away"] = json!(true);
        let (p, _) = load(&cfg, &wire);
        assert_eq!(p.page(a_page("k"), FAST), Outcome::Sent);
        assert_eq!(wire.seen().len(), 1);
    }

    #[test]
    fn a_kind_pages_once_in_half_an_hour_and_each_kind_on_its_own() {
        let wire = Fake::new();
        let (p, _) = load(&ntfy_cfg(), &wire);
        let t0 = Instant::now();
        assert_eq!(p.page_at(t0, a_page("a"), FAST), Outcome::Sent);
        let soon = t0 + Duration::from_secs(29 * 60);
        assert_eq!(p.page_at(soon, a_page("a"), FAST), Outcome::Limited);
        assert_eq!(p.page_at(soon, a_page("b"), FAST), Outcome::Sent);
        let later = t0 + Duration::from_secs(30 * 60 + 1);
        assert_eq!(p.page_at(later, a_page("a"), FAST), Outcome::Sent);
        assert_eq!(wire.calls.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn a_failed_page_is_logged_and_may_try_again_after_a_minute() {
        let wire = Fake::failing();
        let (p, l) = load(&ntfy_cfg(), &wire);
        let t0 = Instant::now();
        let r = p.page_at(t0, a_page("a"), FAST);
        assert!(
            matches!(&r, Outcome::Failed(e) if e.contains("did not answer")),
            "{r:?}"
        );
        assert_eq!(
            p.page_at(t0 + Duration::from_secs(30), a_page("a"), FAST),
            Outcome::Limited
        );
        let r = p.page_at(t0 + Duration::from_secs(61), a_page("a"), FAST);
        assert!(matches!(r, Outcome::Failed(_)));
        let log = l.lock().unwrap().join("\n");
        assert!(log.contains("pager: a failed (ntfy)"), "{log}");
        assert!(!log.contains("my-topic") && !log.contains("tok"), "{log}");
    }

    #[test]
    fn no_channel_is_no_page_and_does_not_use_up_the_slot() {
        let wire = Fake::new();
        // a topic that is protected and cannot open here, a key with no device
        let cfg = json!({
            "ntfy": { "topic": { "value": "00", "protected": true } },
            "join": { "apiKey": { "value": "KEY", "protected": false } },
        });
        let (p, l) = load(&cfg, &wire);
        assert_eq!(p.page(a_page("k"), FAST), Outcome::NoChannel);
        assert_eq!(wire.calls.load(Ordering::SeqCst), 0);
        assert!(l.lock().unwrap()[0].starts_with("pager: no ntfy topic or Join key set"));
    }

    #[test]
    fn a_page_that_is_still_going_returns_pending_to_the_caller() {
        let wire = Fake::slow(Duration::from_millis(400));
        let (p, _) = load(&ntfy_cfg(), &wire);
        let t = Instant::now();
        let r = p.page(a_page("k"), Duration::from_millis(50));
        assert_eq!(r, Outcome::Pending);
        assert!(t.elapsed() < Duration::from_millis(350));
        // the send finishes in the background, and the kind stays used
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(wire.calls.load(Ordering::SeqCst), 1);
        assert_eq!(p.page(a_page("k"), FAST), Outcome::Limited);
    }

    #[test]
    fn a_panic_page_says_what_panicked_and_pages_once() {
        let wire = Fake::new();
        let (p, _) = load(&ntfy_cfg(), &wire);
        assert_eq!(panic_page(Some(&p), "boom", " @ a.rs:1"), Outcome::Sent);
        assert_eq!(panic_page(Some(&p), "boom", " @ a.rs:1"), Outcome::Limited);
        let seen = wire.seen();
        assert_eq!(seen.len(), 1);
        let body: Value = serde_json::from_str(&seen[0].body).unwrap();
        assert_eq!(body["message"], "chatqd panicked: boom @ a.rs:1");
        assert_eq!(panic_page(None, "x", ""), Outcome::NoChannel);
    }
}
