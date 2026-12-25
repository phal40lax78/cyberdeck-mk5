//! The dying pages: the phone told the overlay or the disk is going, by a
//! path that writes no file and starts no PowerShell. Every ordinary alert
//! goes through a PowerShell step ([crate::ostep]) and data/outbox, and a
//! full drive stops both (the 2026-12-18 incident: `os error 112`, and a
//! hung panel nobody was told of).
//!
//! The channel is read from config.json (reads still work on a full drive)
//! as the host starts and each time the file changes, its secrets opened
//! here with [chatq_core::secret::unprotect] and kept in memory, zeroed on
//! drop. A page is one request through [crate::sys::http] (System32's
//! curl.exe, its request on stdin): a POST of ntfy's JSON as chatq-send's
//! `ntfy_push` builds it, or Join's GET as its `join_url` does, Join with
//! the three fields a page needs and chatq's icon. The send is on its own thread and the
//! caller waits for it at most [WAIT]; a caller that must not stall (a pass
//! of the host) waits no time at all, and a page whose every channel failed
//! is tried again by its own thread, [RETRIES] times [RETRY] apart.
//!
//! A dying page ignores quiet hours, the away gate, `liveAlerts` and
//! `phoneEvents`: it needs a configured ntfy topic or Join key and device,
//! nothing else. Per kind, at most one page in [EVERY]; one that failed may
//! be tried again after [RETRY]. Nothing here is sent by a test: [Wire] is
//! the seam, and [Pager::offline] the one the host's tests run on.

use crate::phone::CfgCache;
use crate::sys::http::{self, Reply};
use chatq_core::json::{get, to_ps_string, truthy};
use chatq_core::secret;
use chatq_core::time::Flavour;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// curl's `--max-time` for one request. Under [WAIT] by more than the two
/// seconds [crate::sys::http] gives a curl that hangs before it kills it,
/// so a request that times out is a [Outcome::Failed] to a caller that
/// waits, never a [Outcome::Pending].
pub const SEND_LIMIT: Duration = Duration::from_secs(5);
/// The longest a caller waits for its page to go: what a panic hook or a
/// host about to end can spare.
pub const WAIT: Duration = Duration::from_secs(8);
const _: () = assert!(SEND_LIMIT.as_secs() + 2 < WAIT.as_secs());
/// What a pass of the host waits for a page: nothing. The send goes on its
/// own thread, and is tried again there if it fails.
pub const NO_WAIT: Duration = Duration::ZERO;
/// One page per kind this often.
pub const EVERY: Duration = Duration::from_secs(30 * 60);
/// A page that failed is tried again this long after.
pub const RETRY: Duration = Duration::from_secs(60);
/// How many times the host's pager tries a failed page again by itself
/// ([Pager::real]): a network that was down for a minute is not the end of
/// a page nobody waited for.
pub const RETRIES: u32 = 5;
/// ntfy's urgent, and Join's 2.
pub const URGENT: u8 = 5;
/// ntfy's high, and Join's 1: the disk warning.
pub const HIGH: u8 = 4;

/// The longest a page's text goes, in characters: Join's URL has its limit.
const TEXT_MAX: usize = 600;

const JOIN_BASE: &str = "https://joinjoaomgcd.appspot.com/_ah/api/messaging/v1/sendPush?";

/// chatq-send's `JOIN_ICON`: the icon a Join page carries unless
/// `join.icon` says otherwise. Without one the phone shows Join's own.
const JOIN_ICON: &str = "https://raw.githubusercontent.com/phal40lax78/cyberdeck-mk5/main/extension/icon.png?v=00d8423a";

/// What a Join page's title starts with, as an alert's starts with its
/// event's mark: the emoji of ntfy's `rotating_light` tag, which ntfy puts
/// before its own title.
const JOIN_MARK: &str = "\u{1F6A8} ";

/// chatq-send's `URL_MAX`: a Join URL the icon would take past this goes
/// without it. Nothing else is shrunk here (chatq-send's `join_url` cuts
/// the text first): a page keeps its words before its icon.
const URL_MAX: usize = 1900;

/// One page: `kind` is what [EVERY] counts by, `priority` ntfy's 1 to 5.
#[derive(Clone, Debug)]
pub struct Page {
    pub kind: &'static str,
    pub title: String,
    pub text: String,
    pub priority: u8,
}

impl Page {
    pub fn new(kind: &'static str, title: &str, text: &str, priority: u8) -> Page {
        Page {
            kind,
            title: title.to_string(),
            text: text.chars().take(TEXT_MAX).collect(),
            priority: priority.clamp(1, 5),
        }
    }
}

/// How a page went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// at least one channel took it
    Sent,
    /// every channel failed: the last's words
    Failed(String),
    /// this kind went in the last [EVERY] (or failed in the last [RETRY])
    Limited,
    /// no ntfy topic and no Join key and device is set
    NoChannel,
    /// the send is still on its thread after the wait
    Pending,
}

/// Where a page goes, its secrets in memory only.
enum Channel {
    Ntfy {
        server: String,
        topic: Zeroizing<String>,
        token: Option<Zeroizing<String>>,
    },
    Join {
        key: Zeroizing<String>,
        device: String,
        /// the icon's URL, empty for none
        icon: String,
    },
}

impl Channel {
    fn name(&self) -> &'static str {
        match self {
            Channel::Ntfy { .. } => "ntfy",
            Channel::Join { .. } => "join",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// One request, as [Wire] is asked to make it. Everything in it that
/// names the phone is zeroed on drop.
pub struct Request {
    pub method: Method,
    pub url: Zeroizing<String>,
    pub headers: Vec<(&'static str, Zeroizing<String>)>,
    pub body: Option<Zeroizing<String>>,
}

/// What sends a [Request]: curl.exe in the host, a fake in the tests.
pub trait Wire: Send + Sync {
    fn send(&self, req: &Request, limit: Duration) -> Result<Reply, String>;
}

/// curl.exe from System32, its request on stdin ([crate::sys::http]).
struct Curl;

impl Wire for Curl {
    fn send(&self, req: &Request, limit: Duration) -> Result<Reply, String> {
        let headers: Vec<(&str, &str)> =
            req.headers.iter().map(|(k, v)| (*k, v.as_str())).collect();
        match (req.method, &req.body) {
            (Method::Post, Some(b)) => http::post(&req.url, &headers, b, limit),
            _ => http::get_url(&req.url, &headers, limit),
        }
    }
}

/// For the tests that are not about the pager: it sends nothing.
struct Dead;

impl Wire for Dead {
    fn send(&self, _: &Request, _: Duration) -> Result<Reply, String> {
        Err("no network here".into())
    }
}

/// `[Uri]::EscapeDataString` as pwsh 7 does it: all but `A-Za-z0-9-._~`
/// as UTF-8 `%XX`.
fn uri_part(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `^[0-9a-fA-F]{32}$` or `^group\.`, case-blind: a Join device id, as
/// chatq-send's `join_url` tells it from a name.
fn is_join_id(p: &str) -> bool {
    (p.len() == 32 && p.bytes().all(|b| b.is_ascii_hexdigit()))
        || p.get(..6).is_some_and(|h| h.eq_ignore_ascii_case("group."))
}

/// chatq-send's `join_url` for a page: the key, the devices (ids as
/// `deviceId` or `deviceIds`, names as `deviceNames`), title (after
/// [JOIN_MARK]), text, priority, group, and the icon where there is one and the URL stays
/// within [URL_MAX]. Join's priority is 0, 1 or 2 where ntfy's is 3, 4, 5.
fn join_url(key: &str, device: &str, icon: &str, page: &Page) -> String {
    let parts: Vec<&str> = device
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let ids: Vec<&str> = parts.iter().copied().filter(|s| is_join_id(s)).collect();
    let names: Vec<&str> = parts.iter().copied().filter(|s| !is_join_id(s)).collect();
    let mut url = format!("{JOIN_BASE}apikey={}", uri_part(key));
    match ids.len() {
        0 => {}
        1 => url.push_str(&format!("&deviceId={}", uri_part(ids[0]))),
        _ => url.push_str(&format!("&deviceIds={}", uri_part(&ids.join(",")))),
    }
    if !names.is_empty() {
        url.push_str(&format!("&deviceNames={}", uri_part(&names.join(","))));
    }
    let priority = match page.priority {
        5.. => 2,
        4 => 1,
        _ => 0,
    };
    url.push_str(&format!(
        "&title={}&text={}&priority={priority}&group=chatq",
        uri_part(&format!("{JOIN_MARK}{}", page.title)),
        uri_part(&page.text)
    ));
    if !icon.is_empty() {
        let part = format!("&icon={}", uri_part(icon));
        if url.len() + part.len() <= URL_MAX {
            url.push_str(&part);
        }
    }
    url
}

/// The request a channel makes of a page. ntfy: the JSON of chatq-send's
/// `ntfy_push` (topic, title, message, tags, priority) to the server root,
/// its bearer token if one opened. Join: the GET.
fn request(ch: &Channel, page: &Page) -> Request {
    match ch {
        Channel::Ntfy {
            server,
            topic,
            token,
        } => {
            let body = json!({
                "topic": topic.as_str(),
                "title": page.title,
                "message": page.text,
                "tags": ["rotating_light"],
                "priority": page.priority,
            })
            .to_string();
            let mut headers = vec![(
                "Content-Type",
                Zeroizing::new("application/json; charset=utf-8".to_string()),
            )];
            if let Some(t) = token {
                headers.push((
                    "Authorization",
                    Zeroizing::new(format!("Bearer {}", t.as_str())),
                ));
            }
            Request {
                method: Method::Post,
                url: Zeroizing::new(server.clone()),
                headers,
                body: Some(Zeroizing::new(body)),
            }
        }
        Channel::Join { key, device, icon } => Request {
            method: Method::Get,
            url: Zeroizing::new(join_url(key, device, icon, page)),
            headers: Vec::new(),
            body: None,
        },
    }
}

/// What a reply means: ntfy took a 2xx; Join a 2xx whose JSON says
/// `success` (a reply that is not JSON reads as sent, as chatq-send's does).
fn judge(ch: &Channel, r: &Reply) -> Result<(), String> {
    if !(200..300).contains(&r.status) {
        return Err(format!("{} answered {}", ch.name(), r.status));
    }
    if matches!(ch, Channel::Join { .. })
        && let Ok(v) = serde_json::from_slice::<Value>(&r.body)
        && !truthy(get(Some(&v), "success"))
    {
        let why = to_ps_string(get(Some(&v), "errorMessage"));
        return Err(format!(
            "join refused it: {}",
            if why.is_empty() {
                "no reason given"
            } else {
                &why
            }
        ));
    }
    Ok(())
}

/// The channels config.json sets: ntfy where a topic opens, Join where a
/// key opens and a device is set, both when both are. Join's icon is
/// `join.icon` when that property exists (even empty), else [JOIN_ICON],
/// as chatq-send's `push_url` reads it.
fn channels_of(cfg: &Value) -> Vec<Channel> {
    let mut out = Vec::new();
    let ntfy = get(Some(cfg), "ntfy");
    if let Some(topic) = secret::unprotect(get(ntfy, "topic")).filter(|t| !t.is_empty()) {
        let server = match get(ntfy, "server") {
            v if truthy(v) => to_ps_string(v).trim_end_matches('/').to_string(),
            _ => "https://ntfy.sh".to_string(),
        };
        let token = secret::unprotect(get(ntfy, "token")).filter(|t| !t.is_empty());
        out.push(Channel::Ntfy {
            server,
            topic,
            token,
        });
    }
    let join = get(Some(cfg), "join");
    let device = get(join, "device");
    if let Some(key) = secret::unprotect(get(join, "apiKey")).filter(|k| !k.is_empty())
        && truthy(device)
    {
        out.push(Channel::Join {
            key,
            device: to_ps_string(device),
            icon: match get(join, "icon") {
                None => JOIN_ICON.to_string(),
                v => to_ps_string(v),
            },
        });
    }
    out
}

/// Where the pager's lines go: the host log, best effort.
pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

struct State {
    /// the config the channels were made from
    seen: Option<Value>,
    channels: Arc<Vec<Channel>>,
    /// the earliest a kind may page again
    next: HashMap<&'static str, Instant>,
}

/// The pager: cheap to clone, every clone the same channels and the same
/// limits. `log` is the host log, best effort and never with a secret.
#[derive(Clone)]
pub struct Pager {
    state: Arc<Mutex<State>>,
    /// config.json's read, apart from `state`: a page never waits for the
    /// disk, which may be what is wrong
    cache: Arc<Mutex<CfgCache>>,
    wire: Arc<dyn Wire>,
    log: Log,
    /// how many times, and how far apart, a failed page is tried again
    retries: u32,
    gap: Duration,
    /// the sends on their threads right now
    flight: Arc<AtomicUsize>,
}

/// One send on its thread, counted while it lasts.
struct InFlight(Arc<AtomicUsize>);

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Pager {
    /// Over curl.exe, a failed page tried again [RETRIES] times.
    pub fn real(log: Log) -> Pager {
        Pager::new(Arc::new(Curl), log).retrying(RETRIES, RETRY)
    }

    /// Over a [Wire] of the caller's, a failed page not tried again.
    pub fn new(wire: Arc<dyn Wire>, log: Log) -> Pager {
        Pager {
            state: Arc::new(Mutex::new(State {
                seen: None,
                channels: Arc::new(Vec::new()),
                next: HashMap::new(),
            })),
            cache: Arc::new(Mutex::new(CfgCache::default())),
            wire,
            log,
            retries: 0,
            gap: RETRY,
            flight: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// A page that failed on every channel is tried again `retries` times,
    /// `gap` apart, on its own thread; the kind counts as paged meanwhile.
    pub fn retrying(mut self, retries: u32, gap: Duration) -> Pager {
        self.retries = retries;
        self.gap = gap;
        self
    }

    /// The count of sends on their threads, for a test that waits for them.
    #[cfg(test)]
    pub(crate) fn flight(&self) -> Arc<AtomicUsize> {
        self.flight.clone()
    }

    /// A pager whose every send fails and whose log is nowhere.
    pub fn offline() -> Pager {
        Pager::new(Arc::new(Dead), Arc::new(|_| {}))
    }

    /// Never poisoned for good: the sections under it do not panic, and a
    /// panic hook may be what is calling.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The channels from config.json, read again only as its write time
    /// moves ([CfgCache], at most every 10 s) and opened again only as its
    /// content does. A config that reads as nothing keeps the channels it
    /// had: a read that failed is no reason to stop being able to page.
    pub fn refresh(&self, path: &Path, mono: Instant, fl: Flavour) {
        // the read (the disk) under the cache's lock only, never the state's
        let cfg = self
            .cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(path, mono, fl)
            .clone();
        let (keep, first, was) = {
            let mut st = self.lock();
            if st.seen.as_ref() == Some(&cfg) {
                return;
            }
            let keep = cfg.as_object().is_some_and(|o| o.is_empty()) && !st.channels.is_empty();
            let first = st.seen.is_none();
            st.seen = Some(cfg.clone());
            let was: Vec<&'static str> = st.channels.iter().map(Channel::name).collect();
            (keep, first, was)
        };
        if keep {
            return;
        }
        let channels = channels_of(&cfg);
        let now: Vec<&str> = channels.iter().map(Channel::name).collect();
        let said = if now.is_empty() {
            "pager: no ntfy topic or Join key set - a dying page cannot go out".to_string()
        } else {
            format!("pager: ready ({})", now.join(", "))
        };
        let changed = first || was != now;
        self.lock().channels = Arc::new(channels);
        if changed {
            (self.log)(&said);
        }
    }

    /// [Pager::page_at] now.
    pub fn page(&self, page: Page, wait: Duration) -> Outcome {
        self.page_at(Instant::now(), page, wait)
    }

    /// Pages the phone, `now` the time the limits are told by. The send is
    /// on its own thread; this returns when it has, or after `wait`
    /// ([Outcome::Pending], the thread going on).
    pub fn page_at(&self, now: Instant, page: Page, wait: Duration) -> Outcome {
        let channels = {
            let mut st = self.lock();
            if st.next.get(page.kind).is_some_and(|t| now < *t) {
                return Outcome::Limited;
            }
            if st.channels.is_empty() {
                return Outcome::NoChannel;
            }
            // taken as it starts, so a second caller does not page too
            st.next.insert(page.kind, now + EVERY);
            st.channels.clone()
        };
        let (tx, rx) = mpsc::channel();
        let me = self.clone();
        let kind = page.kind;
        self.flight.fetch_add(1, Ordering::SeqCst);
        let counted = InFlight(self.flight.clone());
        let spawned = std::thread::Builder::new()
            .name("pager".into())
            .spawn(move || {
                let _counted = counted;
                let first = me.deliver(&channels, &page);
                // the caller gets the first try's outcome whatever follows
                let _ = tx.send(first.clone());
                let mut out = first;
                let mut left = me.retries;
                // the kind stays counted as paged while it is tried again
                while left > 0 && matches!(out, Outcome::Failed(_)) {
                    std::thread::sleep(me.gap);
                    left -= 1;
                    out = me.deliver(&channels, &page);
                }
                if matches!(out, Outcome::Failed(_)) {
                    me.lock().next.insert(page.kind, now + RETRY);
                }
            });
        if let Err(e) = spawned {
            self.lock().next.insert(kind, now + RETRY);
            let why = format!("no thread to send it on: {e}");
            (self.log)(&format!("page {kind}: {why}"));
            return Outcome::Failed(why);
        }
        rx.recv_timeout(wait).unwrap_or(Outcome::Pending)
    }

    /// [Pager::page] called from a thread of its own, for a caller that must
    /// get on whatever the pager is doing: a panic hook, whose thread may hold
    /// the pager's own lock, and the watchdog, whose host may be stuck inside
    /// it. Gives up after `wait` and a half second over ([Outcome::Pending]).
    pub fn page_apart(&self, page: Page, wait: Duration) -> Outcome {
        let (tx, rx) = mpsc::channel();
        let me = self.clone();
        let spawned = std::thread::Builder::new()
            .name("pager-call".into())
            .spawn(move || {
                let _ = tx.send(me.page(page, wait));
            });
        if spawned.is_err() {
            return Outcome::Pending;
        }
        rx.recv_timeout(wait + Duration::from_millis(500))
            .unwrap_or(Outcome::Pending)
    }

    /// Each channel in turn, each outcome logged.
    fn deliver(&self, channels: &[Channel], page: &Page) -> Outcome {
        let mut sent = false;
        let mut last = String::new();
        for ch in channels {
            let r = self
                .wire
                .send(&request(ch, page), SEND_LIMIT)
                .and_then(|r| judge(ch, &r));
            match r {
                Ok(()) => {
                    sent = true;
                    (self.log)(&format!("page {}: sent by {}", page.kind, ch.name()));
                }
                Err(e) => {
                    (self.log)(&format!("page {}: {} failed: {e}", page.kind, ch.name()));
                    last = e;
                }
            }
        }
        if sent {
            Outcome::Sent
        } else {
            Outcome::Failed(last)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FL: Flavour = Flavour::Core;

    /// method, URL, headers, body
    type Asked = (Method, String, Vec<(String, String)>, Option<String>);

    /// A wire that answers as told and keeps what it was asked.
    struct Fake {
        seen: Mutex<Vec<Asked>>,
        answer: Mutex<Result<Reply, String>>,
        slow: Duration,
        /// the next this many sends fail, whatever `answer` is
        down: Mutex<u32>,
    }

    impl Fake {
        fn new(answer: Result<Reply, String>) -> Arc<Fake> {
            Arc::new(Fake {
                seen: Mutex::new(Vec::new()),
                answer: Mutex::new(answer),
                slow: Duration::ZERO,
                down: Mutex::new(0),
            })
        }
    }

    impl Wire for Fake {
        fn send(&self, req: &Request, limit: Duration) -> Result<Reply, String> {
            assert_eq!(limit, SEND_LIMIT);
            std::thread::sleep(self.slow);
            self.seen.lock().unwrap().push((
                req.method,
                req.url.to_string(),
                req.headers
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
                req.body.as_ref().map(|b| b.to_string()),
            ));
            let mut down = self.down.lock().unwrap();
            if *down > 0 {
                *down -= 1;
                return Err("network down".into());
            }
            self.answer.lock().unwrap().clone()
        }
    }

    /// Waits for the sends on their threads to end.
    fn settle(p: &Pager) {
        let flight = p.flight();
        let until = Instant::now() + Duration::from_secs(5);
        while flight.load(Ordering::SeqCst) > 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn ok(status: u16, body: &str) -> Result<Reply, String> {
        Ok(Reply {
            status,
            retry_after: None,
            body: body.as_bytes().to_vec(),
        })
    }

    fn good() -> Result<Reply, String> {
        ok(200, "{\"success\":true}")
    }

    fn plain(v: &str) -> Value {
        json!({ "value": v, "protected": false })
    }

    fn ntfy_cfg() -> Value {
        json!({ "ntfy": { "topic": plain("my-topic") } })
    }

    fn logged() -> (Log, Arc<Mutex<Vec<String>>>) {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let l = lines.clone();
        (
            Arc::new(move |s: &str| l.lock().unwrap().push(s.into())),
            lines,
        )
    }

    /// A pager over `fake` with the channels of `cfg`, written to a config
    /// file of its own and read as the host reads it.
    fn pager(name: &str, cfg: &Value, fake: &Arc<Fake>) -> (Pager, Arc<Mutex<Vec<String>>>) {
        let (log, lines) = logged();
        let p = Pager::new(fake.clone(), log);
        let dir = crate::host::test_data().join(format!("pager-{name}"));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(&path, cfg.to_string()).unwrap();
        p.refresh(&path, Instant::now(), FL);
        (p, lines)
    }

    fn page(kind: &'static str) -> Page {
        Page::new(kind, "T", "body", URGENT)
    }

    const WAIT_TEST: Duration = Duration::from_secs(10);

    #[test]
    fn ntfy_is_a_topic_that_opens_and_a_server_that_defaults() {
        let ch = channels_of(&ntfy_cfg());
        let [
            Channel::Ntfy {
                server,
                topic,
                token,
            },
        ] = &ch[..]
        else {
            panic!("one ntfy channel");
        };
        assert_eq!(
            (server.as_str(), topic.as_str(), token.is_none()),
            ("https://ntfy.sh", "my-topic", true)
        );
        let ch = channels_of(&json!({ "ntfy": {
            "server": "http://box.lan:8080//", "topic": plain("t"), "token": plain("tk_1") } }));
        let [Channel::Ntfy { server, token, .. }] = &ch[..] else {
            panic!("one ntfy channel");
        };
        assert_eq!(server, "http://box.lan:8080");
        assert_eq!(token.as_ref().unwrap().as_str(), "tk_1");
    }

    #[test]
    fn a_secret_that_does_not_open_is_no_channel() {
        for cfg in [
            json!({}),
            json!({ "ntfy": "t" }),
            json!({ "ntfy": {} }),
            json!({ "ntfy": { "topic": "bare" } }),
            json!({ "ntfy": { "topic": plain("") } }),
            // protected, and not DPAPI's hex
            json!({ "ntfy": { "topic": { "value": "zz", "protected": true } } }),
            json!({ "join": { "device": "d" } }),
            json!({ "join": { "apiKey": plain("k") } }),
            json!({ "join": { "apiKey": { "value": "00", "protected": true }, "device": "d" } }),
            json!({ "command": "x", "commandLinks": true }),
        ] {
            assert!(channels_of(&cfg).is_empty(), "{cfg}");
        }
    }

    #[test]
    fn join_is_a_key_and_a_device_and_both_channels_page_when_both_are_set() {
        let ch = channels_of(&json!({
            "ntfy": { "topic": plain("t") },
            "join": { "apiKey": plain("K"), "device": "Pixel" } }));
        assert_eq!(
            ch.iter().map(Channel::name).collect::<Vec<_>>(),
            ["ntfy", "join"]
        );
    }

    #[test]
    fn joins_icon_is_chatqs_unless_the_property_exists() {
        let icon = |join: Value| {
            let mut cfg = json!({ "join": { "apiKey": plain("K"), "device": "Pixel" } });
            if !join.is_null() {
                cfg["join"]["icon"] = join["icon"].clone();
            }
            match channels_of(&cfg).pop() {
                Some(Channel::Join { icon, .. }) => icon,
                _ => panic!("no Join channel"),
            }
        };
        assert_eq!(icon(Value::Null), JOIN_ICON);
        assert_eq!(
            icon(json!({ "icon": "https://e/i.png" })),
            "https://e/i.png"
        );
        // an empty or null icon is no icon, not the default
        assert_eq!(icon(json!({ "icon": "" })), "");
        assert_eq!(icon(json!({ "icon": null })), "");
    }

    #[test]
    fn the_ntfy_request_is_chatq_sends_body_with_the_urgent_priority() {
        let ch = Channel::Ntfy {
            server: "https://ntfy.sh".into(),
            topic: Zeroizing::new("my-topic".into()),
            token: Some(Zeroizing::new("tk".into())),
        };
        let r = request(
            &ch,
            &Page::new("k", "disk low \u{D55C}", "C: has 3 GB", HIGH),
        );
        assert_eq!(
            (r.method, r.url.as_str()),
            (Method::Post, "https://ntfy.sh")
        );
        assert_eq!(
            r.body.as_ref().unwrap().as_str(),
            "{\"topic\":\"my-topic\",\"title\":\"disk low \u{D55C}\",\"message\":\"C: has 3 GB\",\"tags\":[\"rotating_light\"],\"priority\":4}"
        );
        let h: Vec<(&str, &str)> = r.headers.iter().map(|(k, v)| (*k, v.as_str())).collect();
        assert_eq!(
            h,
            [
                ("Content-Type", "application/json; charset=utf-8"),
                ("Authorization", "Bearer tk")
            ]
        );
        // a newline in the text is JSON's own escape, which curl's config keeps
        let r = request(&ch, &Page::new("k", "t", "a\nb", URGENT));
        assert!(r.body.unwrap().contains("a\\nb"));
        // no token, no Authorization
        let ch = Channel::Ntfy {
            server: "https://ntfy.sh".into(),
            topic: Zeroizing::new("t".into()),
            token: None,
        };
        assert_eq!(request(&ch, &page("k")).headers.len(), 1);
    }

    #[test]
    fn the_join_request_is_a_get_in_chatq_sends_order() {
        let id = "0123456789abcdef0123456789ABCDEF";
        let ch_icon = |d: &str, icon: &str| Channel::Join {
            key: Zeroizing::new("K/1".into()),
            device: d.into(),
            icon: icon.into(),
        };
        let ch = |d: &str| ch_icon(d, "");
        let url = |d: &str, p: &Page| request(&ch(d), p).url.to_string();
        let p = Page::new("k", "disk low", "C: has 3 GB & 1", URGENT);
        // the title after the mark, U+1F6A8 and a space
        let plain = format!(
            "{JOIN_BASE}apikey=K%2F1&deviceId={id}&title=%F0%9F%9A%A8%20disk%20low&text=C%3A%20has%203%20GB%20%26%201&priority=2&group=chatq"
        );
        assert_eq!(url(id, &p), plain);
        // the icon last, as chatq-send puts it after the group
        assert_eq!(
            request(&ch_icon(id, "https://i/c.png"), &p).url.to_string(),
            format!("{plain}&icon=https%3A%2F%2Fi%2Fc.png")
        );
        // an icon that would take the URL past the limit is left out
        let long = Page::new("k", "t", &"x".repeat(TEXT_MAX), URGENT);
        let with = request(&ch_icon(id, &"i".repeat(URL_MAX)), &long).url;
        assert!(!with.contains("&icon="), "{}", with.as_str());
        let fits = request(&ch_icon(id, JOIN_ICON), &long).url;
        assert!(fits.contains("&icon=") && fits.len() <= URL_MAX);
        let r = request(&ch(id), &p);
        assert_eq!(r.method, Method::Get);
        assert!(r.body.is_none() && r.headers.is_empty());
        // two ids, a name; ntfy's 4 is Join's 1, the rest 0
        assert_eq!(
            url(
                &format!("{id}, group.all ,Pixel 7"),
                &Page::new("k", "t", "x", HIGH)
            ),
            format!(
                "{JOIN_BASE}apikey=K%2F1&deviceIds={id}%2Cgroup.all&deviceNames=Pixel%207&title=%F0%9F%9A%A8%20t&text=x&priority=1&group=chatq"
            )
        );
        assert!(url("Pixel", &Page::new("k", "t", "x", 3)).ends_with("&priority=0&group=chatq"));
        // UTF-8 as %XX
        assert!(url("Pixel", &Page::new("k", "\u{D55C}", "x", 3)).contains("%20%ED%95%9C&text="));
    }

    #[test]
    fn a_reply_means_what_each_service_says() {
        let n = Channel::Ntfy {
            server: String::new(),
            topic: Zeroizing::new(String::new()),
            token: None,
        };
        let j = Channel::Join {
            key: Zeroizing::new(String::new()),
            device: String::new(),
            icon: String::new(),
        };
        let r = |s, b: &str| Reply {
            status: s,
            retry_after: None,
            body: b.as_bytes().to_vec(),
        };
        assert_eq!(judge(&n, &r(200, "{}")), Ok(()));
        assert_eq!(judge(&n, &r(403, "")), Err("ntfy answered 403".into()));
        assert_eq!(judge(&j, &r(200, "{\"success\":true}")), Ok(()));
        assert_eq!(judge(&j, &r(200, "not json")), Ok(()));
        assert_eq!(
            judge(
                &j,
                &r(200, "{\"success\":false,\"errorMessage\":\"bad key\"}")
            ),
            Err("join refused it: bad key".into())
        );
        assert_eq!(judge(&j, &r(500, "")), Err("join answered 500".into()));
    }

    #[test]
    fn a_page_goes_whatever_the_alert_gates_say() {
        // quiet hours, the away gate, liveAlerts and phoneEvents all say no
        let mut cfg = ntfy_cfg();
        cfg["liveAlerts"] = json!(false);
        cfg["phoneEvents"] = json!([]);
        cfg["quietMinutes"] = json!(100000);
        cfg["phoneWhilePresent"] = json!(false);
        assert!(!crate::phone::live_alerts_on(&cfg));
        assert!(!crate::phone::event_on(&cfg, "done"));
        let fake = Fake::new(good());
        let (p, lines) = pager("gates", &cfg, &fake);
        assert_eq!(p.page(page("disk-urgent"), WAIT_TEST), Outcome::Sent);
        let seen = fake.seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert!(seen[0].3.as_ref().unwrap().contains("\"priority\":5"));
        let lines = lines.lock().unwrap();
        assert!(
            lines.iter().any(|l| l == "page disk-urgent: sent by ntfy"),
            "{lines:?}"
        );
    }

    #[test]
    fn a_page_with_no_channel_sends_nothing_and_says_so_once() {
        let fake = Fake::new(good());
        let (p, lines) = pager("none", &json!({ "liveAlerts": true }), &fake);
        assert_eq!(p.page(page("k"), WAIT_TEST), Outcome::NoChannel);
        assert!(fake.seen.lock().unwrap().is_empty());
        assert_eq!(lines.lock().unwrap().len(), 1);
        // not counted against the kind: a channel set later pages at once
        let path = crate::host::test_data()
            .join("pager-none")
            .join("config.json");
        std::thread::sleep(Duration::from_millis(50));
        std::fs::write(&path, ntfy_cfg().to_string()).unwrap();
        p.refresh(&path, Instant::now() + Duration::from_secs(11), FL);
        assert_eq!(p.page(page("k"), WAIT_TEST), Outcome::Sent);
    }

    #[test]
    fn one_page_per_kind_in_half_an_hour_and_a_failed_one_tries_again_in_a_minute() {
        let fake = Fake::new(good());
        let (p, _) = pager("limit", &ntfy_cfg(), &fake);
        let t = Instant::now();
        let go = |k, at: u64| {
            let out = p.page_at(t + Duration::from_secs(at), page(k), WAIT_TEST);
            // the outcome comes before a failed page's RETRY is set, which
            // the send's thread does as it ends
            while p.flight().load(Ordering::SeqCst) > 0 {
                std::thread::yield_now();
            }
            out
        };
        assert_eq!(go("a", 0), Outcome::Sent);
        assert_eq!(go("a", 29 * 60), Outcome::Limited);
        assert_eq!(go("b", 29 * 60), Outcome::Sent);
        assert_eq!(go("a", 30 * 60), Outcome::Sent);
        assert_eq!(fake.seen.lock().unwrap().len(), 3);
        // a failure frees the kind after RETRY, not before
        *fake.answer.lock().unwrap() = ok(503, "");
        assert_eq!(go("c", 0), Outcome::Failed("ntfy answered 503".into()));
        assert_eq!(go("c", 59), Outcome::Limited);
        *fake.answer.lock().unwrap() = Err("curl did not start".into());
        assert_eq!(go("c", 60), Outcome::Failed("curl did not start".into()));
        *fake.answer.lock().unwrap() = good();
        assert_eq!(go("c", 121), Outcome::Sent);
    }

    #[test]
    fn a_caller_waits_only_so_long_for_a_slow_send() {
        let fake = Arc::new(Fake {
            seen: Mutex::new(Vec::new()),
            answer: Mutex::new(good()),
            slow: Duration::from_millis(300),
            down: Mutex::new(0),
        });
        let (p, _) = pager("slow", &ntfy_cfg(), &fake);
        let t = Instant::now();
        assert_eq!(
            p.page(page("k"), Duration::from_millis(10)),
            Outcome::Pending
        );
        assert!(t.elapsed() < Duration::from_millis(250));
        // the send went on, and the kind counts as paged
        assert_eq!(p.page(page("k"), WAIT_TEST), Outcome::Limited);
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(fake.seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_channels_follow_config_json_and_an_empty_read_keeps_them() {
        let fake = Fake::new(good());
        let (p, lines) = pager("follow", &ntfy_cfg(), &fake);
        let path = crate::host::test_data()
            .join("pager-follow")
            .join("config.json");
        let t = Instant::now();
        // within the 10 s a change is not looked for
        std::thread::sleep(Duration::from_millis(50));
        std::fs::write(
            &path,
            json!({ "join": { "apiKey": plain("K"), "device": "P" } }).to_string(),
        )
        .unwrap();
        p.refresh(&path, t + Duration::from_secs(1), FL);
        assert_eq!(p.page_at(t, page("a"), WAIT_TEST), Outcome::Sent);
        assert_eq!(fake.seen.lock().unwrap()[0].0, Method::Post);
        // after it, the Join channel replaces ntfy
        p.refresh(&path, t + Duration::from_secs(12), FL);
        assert_eq!(p.page_at(t, page("b"), WAIT_TEST), Outcome::Sent);
        assert_eq!(fake.seen.lock().unwrap()[1].0, Method::Get);
        // a config that reads as nothing keeps the channel
        std::thread::sleep(Duration::from_millis(50));
        std::fs::write(&path, "{}").unwrap();
        p.refresh(&path, t + Duration::from_secs(24), FL);
        assert_eq!(p.page_at(t, page("c"), WAIT_TEST), Outcome::Sent);
        let lines = lines.lock().unwrap();
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.starts_with("pager:"))
                .collect::<Vec<_>>(),
            ["pager: ready (ntfy)", "pager: ready (join)"]
        );
    }

    #[test]
    fn a_page_from_apart_gets_on_when_the_pagers_lock_is_held() {
        let fake = Fake::new(good());
        let (p, _) = pager("apart", &ntfy_cfg(), &fake);
        assert_eq!(
            p.page_apart(page("a"), Duration::from_secs(5)),
            Outcome::Sent
        );
        // the lock held, as a thread that panicked inside the pager holds it
        let held = p.state.lock().unwrap();
        let t = Instant::now();
        assert_eq!(
            p.page_apart(page("b"), Duration::from_millis(100)),
            Outcome::Pending
        );
        assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
        // the thread left behind goes on once the lock is let go
        drop(held);
    }

    #[test]
    fn a_page_from_apart_gets_on_while_config_json_is_being_read() {
        // the read that never ends, on a drive that is dying: it holds the
        // cache's lock, and no page waits for it
        let fake = Fake::new(good());
        let (p, _) = pager("reading", &ntfy_cfg(), &fake);
        let reading = p.cache.lock().unwrap();
        let t = Instant::now();
        assert_eq!(
            p.page_apart(page("a"), Duration::from_secs(5)),
            Outcome::Sent
        );
        assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
        drop(reading);
    }

    #[test]
    fn a_page_nobody_waits_for_is_tried_again_by_its_own_thread() {
        let fake = Fake::new(good());
        *fake.down.lock().unwrap() = 2;
        let (p, lines) = pager("retry", &ntfy_cfg(), &fake);
        let p = p.retrying(3, Duration::from_millis(20));
        // the caller waits no time: it is Pending, or the first try's outcome
        let first = p.page(page("k"), NO_WAIT);
        assert!(
            matches!(first, Outcome::Pending | Outcome::Failed(_)),
            "{first:?}"
        );
        settle(&p);
        // two sends failed, the third went
        assert_eq!(fake.seen.lock().unwrap().len(), 3);
        // and the kind counts as paged: no fourth
        assert_eq!(p.page(page("k"), WAIT_TEST), Outcome::Limited);
        let lines = lines.lock().unwrap();
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.as_str() == "page k: ntfy failed: network down")
                .count(),
            2,
            "{lines:?}"
        );
        assert!(lines.iter().any(|l| l == "page k: sent by ntfy"));
    }

    #[test]
    fn a_page_that_keeps_failing_is_tried_a_fixed_number_of_times_then_may_be_asked_again() {
        let fake = Fake::new(good());
        *fake.down.lock().unwrap() = 100;
        let (p, _) = pager("retry-end", &ntfy_cfg(), &fake);
        let p = p.retrying(2, Duration::from_millis(10));
        let t = Instant::now();
        let _ = p.page_at(t, page("k"), NO_WAIT);
        settle(&p);
        // the first try and two more
        assert_eq!(fake.seen.lock().unwrap().len(), 3);
        // a minute after it was asked, it may be asked again
        assert_eq!(
            p.page_at(t + Duration::from_secs(59), page("k"), WAIT_TEST),
            Outcome::Limited
        );
        assert!(matches!(
            p.page_at(t + Duration::from_secs(60), page("k"), WAIT_TEST),
            Outcome::Failed(_)
        ));
    }

    #[test]
    fn a_pager_over_the_default_wire_tries_again_and_the_limits_leave_room() {
        let p = Pager::real(Arc::new(|_| {}));
        assert_eq!((p.retries, p.gap), (RETRIES, RETRY));
        // curl's own limit and its kill both end before a caller gives up
        assert!(SEND_LIMIT + Duration::from_secs(2) < WAIT);
        assert_eq!(NO_WAIT, Duration::ZERO);
    }

    #[test]
    fn the_hosts_offline_pager_never_sends() {
        let p = Pager::offline();
        assert_eq!(p.page(page("k"), WAIT_TEST), Outcome::NoChannel);
    }

    #[test]
    fn a_pages_text_is_cut_and_its_priority_held_to_ntfys_range() {
        let p = Page::new("k", "t", &"x".repeat(5000), 9);
        assert_eq!((p.text.len(), p.priority), (TEXT_MAX, 5));
        assert_eq!(Page::new("k", "t", "x", 0).priority, 1);
    }
}
