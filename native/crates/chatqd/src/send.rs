//! chatqd's half of chatq-send: the
//! ureq [Transport], the [Env] over [SystemEnv] with the seams' values as
//! plain parameters, and the capture writer. Nothing here reads a seam file
//! or a held file; the watch loop fills the parameters from what
//! [Seams](crate::seams::Seams) already parsed, so no seam is parsed twice.

use crate::http;
use chatq_core::askhook::gates;
use chatq_core::askhook::leftovers::{alive_by_process, read_requests};
use chatq_core::askview;
use chatq_core::config::read_config;
use chatq_core::json::{get, to_ps_string};
use chatq_core::live::procs;
use chatq_core::live::types::Proc;
use chatq_core::replyconfig;
use chatq_core::time::{Instant, Zone};
use chatq_core::wire::b64url_encode;
use chatq_send::command::CommandPlan;
use chatq_send::{Env, Method, Reply, Request, SystemEnv, Transport};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// What the PowerShell steps' `Save-StepCapture` (native-step.ps1) does,
/// done by chatqd itself: a record is `<dir>/<kind>-<n>.json`, `n` the first
/// free number and the file created with create-new, so the steps that
/// still alert from PowerShell and chatqd share one folder without ever
/// taking the same name.
#[derive(Clone, Debug)]
pub struct Capture {
    dir: PathBuf,
}

impl Capture {
    pub fn new(dir: PathBuf) -> Capture {
        Capture { dir }
    }

    /// Writes `record` as the next `<kind>-<n>.json`. The folder is the
    /// harness's, as it is for the step: a missing one is an Err, not made.
    pub fn save(&self, kind: &str, record: &Value) -> Result<(), String> {
        let text = serde_json::to_string_pretty(record).map_err(|e| e.to_string())?;
        let mut n = 1u32;
        loop {
            let path = self.dir.join(format!("{kind}-{n}.json"));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    return f
                        .write_all(text.as_bytes())
                        .map_err(|e| format!("capture: {e}"));
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => n += 1,
                Err(e) => return Err(format!("capture: {e}")),
            }
        }
    }

    /// A request recorded and answered without the network, as the step's
    /// seams answer it: GET is Join's push (`join`, answered `success`),
    /// a POST of JSON is ntfy's publish (`ntfy`), and the rest is the down
    /// topic (`down`), both answered as a success with nothing in it. A
    /// POST of bytes is Web Push (`push`), its body in base64url.
    fn answer(&self, r: &Request) -> Result<Reply, String> {
        let headers: Map<String, Value> = r
            .headers
            .iter()
            .map(|(k, v)| ((*k).to_string(), json!(v)))
            .collect();
        let body = String::from_utf8_lossy(r.body).into_owned();
        let json_post = r.method == Method::Post
            && r.content_type
                .is_some_and(|c| c.to_ascii_lowercase().starts_with("application/json"));
        let bytes = r.content_type == Some("application/octet-stream");
        let (kind, record, answer) = match r.method {
            Method::Get => ("join", json!({ "url": r.url }), r#"{"success": true}"#),
            _ if bytes => (
                "push",
                json!({ "url": r.url, "headers": headers, "body": b64url_encode(r.body) }),
                "",
            ),
            _ if json_post => (
                "ntfy",
                json!({ "server": r.url, "body": body, "headers": headers }),
                "",
            ),
            m => (
                "down",
                json!({ "method": m.as_str(), "url": r.url, "headers": headers, "body": body }),
                "",
            ),
        };
        self.save(kind, &record)?;
        Ok(Reply {
            status: 200,
            body: answer.to_string(),
        })
    }
}

/// The [Transport] chatq-send sends through in chatqd: [http::send], or with
/// `capture` set a record and an answer, never the network.
pub struct ChatqdTransport {
    capture: Option<Capture>,
}

impl ChatqdTransport {
    pub fn new(capture: Option<Capture>) -> ChatqdTransport {
        ChatqdTransport { capture }
    }
}

impl Transport for ChatqdTransport {
    /// The failure's text is [http::Fail::text], never ureq's own, which may
    /// carry the URL and so a topic.
    fn send(&self, r: &Request) -> Result<Reply, String> {
        if let Some(c) = &self.capture {
            return c.answer(r);
        }
        http::send(
            r.method,
            r.url,
            r.headers,
            r.content_type,
            r.body,
            r.timeout,
        )
        .map(|(status, body)| Reply { status, body })
        .map_err(http::Fail::text)
    }

    fn send_direct(&self, r: &Request) -> Result<Reply, String> {
        if let Some(c) = &self.capture {
            return c.answer(r);
        }
        http::send_following(
            r.method,
            r.url,
            r.headers,
            r.content_type,
            r.body,
            r.timeout,
            0,
        )
        .map(|(status, body)| Reply { status, body })
        .map_err(http::Fail::text)
    }
}

/// chatqd's [Env]: [SystemEnv] for everything a seam does not replace. The
/// replacements are constructor parameters, so a test or the watch loop hands them in:
/// `clock` is `now` (`Get-Date`), `quiet` the clock seam's frozen time that
/// only quiet hours go by (`Get-ChatqNow`, which `Get-Date` ignores),
/// `idle` and `alive` the `idleSeconds` and `alive` seams, `capture` the
/// folder that takes the toast instead of showing it.
pub struct ChatqdEnv {
    inner: SystemEnv,
    clock: Box<dyn Fn() -> Instant + Send + Sync>,
    quiet: Option<Instant>,
    idle: Option<f64>,
    alive: Option<bool>,
    capture: Option<Capture>,
    reply_server: Option<String>,
    starter: Option<Starter>,
}

/// How a one-shot that is no watcher starts one: [SystemEnv] starts none.
type Starter = Box<dyn Fn() + Send + Sync>;

impl ChatqdEnv {
    pub fn new(
        inner: SystemEnv,
        clock: Box<dyn Fn() -> Instant + Send + Sync>,
        quiet: Option<Instant>,
        idle: Option<f64>,
        alive: Option<bool>,
        capture: Option<Capture>,
    ) -> ChatqdEnv {
        ChatqdEnv {
            inner,
            clock,
            quiet,
            idle,
            alive,
            capture,
            reply_server: None,
            starter: None,
        }
    }

    /// The `ntfyBase` seam, already refused for a host that is not loopback
    /// ([Seams::ntfy_base](crate::seams::Seams)): the down topic's server
    /// when config names none.
    pub fn with_reply_server(mut self, server: Option<String>) -> ChatqdEnv {
        self.reply_server = server;
        self
    }

    /// What `start_watcher` does: the permit hook's ([crate::watch]), whose
    /// answer needs a watcher to read it.
    #[cfg(windows)]
    pub fn with_starter(mut self, starter: Starter) -> ChatqdEnv {
        self.starter = Some(starter);
        self
    }
}

impl Env for ChatqdEnv {
    fn now(&self) -> Instant {
        (self.clock)()
    }

    fn quiet_now(&self) -> Instant {
        self.quiet.unwrap_or_else(|| (self.clock)())
    }

    fn zone(&self) -> Zone {
        self.inner.zone()
    }

    /// The chat's own transcript and `data/ask/`
    /// ([chatq_core::askview::view]); the requests and the process list are
    /// read only for an alert that asks.
    fn ask_view(&self, job: &Value) -> Option<Value> {
        let text = |n: &str| to_ps_string(get(Some(job), n));
        let (paths, fl, zone) = (self.inner.paths(), self.inner.flavour(), self.zone());
        let (sid, path) = (text("sessionId"), text("path"));
        let cfg = read_config(&paths.config(), fl);
        let now = self.now();
        let ask_dir = paths.ask_dir();
        let requests: Vec<Value> = read_requests(&ask_dir, fl)
            .into_iter()
            .map(|(_, r)| r)
            .collect();
        let inputs = askview::Inputs {
            session_id: &sid,
            path: Path::new(&path),
            links: replyconfig::read_in(&cfg, now, fl, zone).links,
            cfg: &cfg,
            requests: &requests,
            now,
            fl,
            zone,
        };
        askview::view(&inputs, &|r: &Value| {
            gates::alive_by_lock(r, &ask_dir).unwrap_or_else(|| {
                let table: HashMap<u32, Proc> = procs::table()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|p| (p.pid, p))
                    .collect();
                alive_by_process(r, &table, fl, zone)
            })
        })
    }

    fn idle_seconds(&self) -> Option<f64> {
        self.idle.or_else(|| self.inner.idle_seconds())
    }

    fn random(&self, buf: &mut [u8]) {
        self.inner.random(buf);
    }

    fn sleep(&self, d: std::time::Duration) {
        self.inner.sleep(d);
    }

    /// With `capture`, the text as asked for, before Show-ChatqToast's cut:
    /// the step's toast seam records it so.
    fn toast(&self, title: &str, text: &str) -> Result<(), String> {
        match &self.capture {
            Some(c) => c.save("toast", &json!({ "title": title, "text": text })),
            None => self.inner.toast(title, text),
        }
    }

    /// No capture seam: the harness checks the command channel at Tier 1.
    fn run_command(&self, plan: &CommandPlan) -> Result<i32, String> {
        self.inner.run_command(plan)
    }

    fn watcher_alive(&self) -> bool {
        self.alive.unwrap_or_else(|| self.inner.watcher_alive())
    }

    fn start_watcher(&self) {
        match &self.starter {
            Some(s) => s(),
            None => self.inner.start_watcher(),
        }
    }

    fn reply_server(&self) -> Option<String> {
        self.reply_server.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::paths::Paths;
    use chatq_core::time::Flavour;
    use chrono::TimeZone;
    use std::time::Duration;

    /// A fresh empty folder under native/target/test-data (never %TEMP%).
    fn scratch(name: &str) -> PathBuf {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("chatqd-send-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn read(dir: &std::path::Path, file: &str) -> Value {
        let text = std::fs::read_to_string(dir.join(file)).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn at(secs: i64) -> Instant {
        chrono::Utc.timestamp_opt(secs, 0).unwrap()
    }

    fn req<'a>(
        method: Method,
        url: &'a str,
        headers: &'a [(&'a str, &'a str)],
        ct: Option<&'a str>,
        body: &'a [u8],
    ) -> Request<'a> {
        Request {
            method,
            url,
            headers,
            content_type: ct,
            body,
            timeout: Duration::from_secs(5),
        }
    }

    #[test]
    fn a_capture_takes_the_first_free_number_and_never_overwrites() {
        let dir = scratch("numbers");
        let c = Capture::new(dir.clone());
        std::fs::write(dir.join("toast-2.json"), "{}").unwrap();
        c.save("toast", &json!({"n": "first"})).unwrap();
        c.save("toast", &json!({"n": "second"})).unwrap();
        // 1 was free, 2 was the harness's, so the next is 3
        assert_eq!(read(&dir, "toast-1.json"), json!({"n": "first"}));
        assert_eq!(read(&dir, "toast-2.json"), json!({}));
        assert_eq!(read(&dir, "toast-3.json"), json!({"n": "second"}));
        // a kind counts on its own
        c.save("join", &json!({"url": "u"})).unwrap();
        assert!(dir.join("join-1.json").exists());
    }

    #[test]
    fn a_capture_folder_that_is_not_there_is_an_error_not_a_hang() {
        let dir = scratch("missing").join("nope");
        let r = Capture::new(dir).save("toast", &json!({}));
        assert!(r.unwrap_err().starts_with("capture: "));
    }

    #[test]
    fn the_transport_records_each_channel_as_the_steps_seams_do() {
        let dir = scratch("channels");
        let t = ChatqdTransport::new(Some(Capture::new(dir.clone())));

        let join = t
            .send(&req(
                Method::Get,
                "https://j.example/push?x=1",
                &[],
                None,
                b"",
            ))
            .unwrap();
        assert_eq!(join.status, 200);
        assert_eq!(
            serde_json::from_str::<Value>(&join.body).unwrap(),
            json!({"success": true})
        );
        assert_eq!(
            read(&dir, "join-1.json"),
            json!({"url": "https://j.example/push?x=1"})
        );

        let auth = [("Authorization", "Bearer k")];
        let body = "{\"topic\":\"t\",\"message\":\"h\u{e9}\"}".as_bytes();
        let ntfy = t
            .send(&req(
                Method::Post,
                "https://n.example",
                &auth,
                Some("application/json; charset=utf-8"),
                body,
            ))
            .unwrap();
        assert_eq!((ntfy.status, ntfy.body.as_str()), (200, ""));
        assert_eq!(
            read(&dir, "ntfy-1.json"),
            json!({
                "server": "https://n.example",
                "body": String::from_utf8_lossy(body),
                "headers": {"Authorization": "Bearer k"},
            })
        );
        // no token: PowerShell's empty hashtable is an empty object
        t.send(&req(
            Method::Post,
            "https://n.example",
            &[],
            Some("application/json; charset=utf-8"),
            b"{}",
        ))
        .unwrap();
        assert_eq!(read(&dir, "ntfy-2.json")["headers"], json!({}));

        let hd = [("X-A", "1"), ("X-B", "2")];
        for (i, m) in [Method::Post, Method::Put].into_iter().enumerate() {
            t.send(&req(
                m,
                "https://d.example/t",
                &hd,
                Some("text/plain"),
                "h\u{e9}".as_bytes(),
            ))
            .unwrap();
            assert_eq!(
                read(&dir, &format!("down-{}.json", i + 1)),
                json!({
                    "method": m.as_str(),
                    "url": "https://d.example/t",
                    "headers": {"X-A": "1", "X-B": "2"},
                    "body": "h\u{e9}",
                })
            );
        }
    }

    #[test]
    fn the_transport_without_a_capture_reaches_a_server_and_reports_fixed_texts() {
        // a server that is not there: the text is Fail's, with no URL in it
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        drop(l);
        let url = format!("http://{addr}/secret-topic");
        let e = ChatqdTransport::new(None)
            .send(&req(Method::Get, &url, &[], None, b""))
            .err()
            .expect("nothing listens there");
        assert!(
            !e.contains("secret-topic") && !e.contains("127.0.0.1"),
            "{e}"
        );
        assert_eq!(e, http::Fail::Connect.text());
    }

    fn env(
        clock: Instant,
        quiet: Option<Instant>,
        idle: Option<f64>,
        alive: Option<bool>,
        capture: Option<Capture>,
    ) -> ChatqdEnv {
        let paths = Paths::new(scratch("env").to_str().unwrap());
        ChatqdEnv::new(
            SystemEnv::new(&paths, Flavour::Core),
            Box::new(move || clock),
            quiet,
            idle,
            alive,
            capture,
        )
    }

    #[test]
    fn the_env_answers_its_parameters_and_asks_the_machine_for_the_rest() {
        let e = env(at(1_000), Some(at(2_000)), Some(7.5), Some(true), None);
        assert_eq!(e.now(), at(1_000));
        assert_eq!(e.quiet_now(), at(2_000));
        assert_eq!(e.idle_seconds(), Some(7.5));
        assert!(e.watcher_alive());
        let e = env(at(1_000), None, None, Some(false), None);
        assert_eq!(
            e.quiet_now(),
            at(1_000),
            "no clock seam: quiet hours go by now"
        );
        assert!(!e.watcher_alive());
        // no override: the machine's own, which here has no watcher lock
        let e = env(at(1_000), None, None, None, None);
        assert!(!e.watcher_alive());
        let mut buf = [0u8; 16];
        e.random(&mut buf);
        assert_ne!(buf, [0u8; 16]);
    }

    #[test]
    fn the_env_hands_on_the_ntfy_base_seam_as_the_reply_server() {
        let e = env(at(1), None, None, None, None);
        assert_eq!(e.reply_server(), None);
        let e = e.with_reply_server(Some("http://127.0.0.1:9".into()));
        assert_eq!(e.reply_server().as_deref(), Some("http://127.0.0.1:9"));
    }

    /// [ChatqdEnv::ask_view] itself: the requests of `data/ask/`, the reply
    /// config and the hook's lock are what let the phone answer.
    #[test]
    fn the_ask_view_reads_the_requests_and_whether_the_hook_is_there() {
        let dir = scratch("ask-view");
        let paths = Paths::new(dir.to_str().unwrap());
        std::fs::create_dir_all(paths.ask_dir()).unwrap();
        let paired = json!({"ntfy": {"topic": {"value": "t", "protected": false}}, "reply": {"on": true,
            "topic": {"value": "r", "protected": false}, "key": {"value": "A".repeat(43), "protected": false}}});
        std::fs::write(paths.config(), paired.to_string()).unwrap();
        let sid = "11111111-2222-3333-4444-555555555555";
        let questions = json!([{"question": "q?", "header": "h", "multiSelect": false,
            "options": [{"label": "a", "description": "b"}]}]);
        let asked = json!({"type": "assistant", "sessionId": sid, "timestamp": "2026-10-15T04:00:00.000Z",
            "message": {"role": "assistant", "content": [{"type": "tool_use", "id": "toolu_1",
                "name": "AskUserQuestion", "input": {"questions": questions}}]}});
        let transcript = dir.join("asked.jsonl");
        std::fs::write(&transcript, format!("{asked}\n")).unwrap();
        let req = json!({"rid": "r1", "session": sid, "state": "open", "toolUseId": "toolu_1",
            "at": "2026-10-15T04:00:01.000Z", "until": "2026-10-15T06:00:00.000Z", "lock": true,
            "questionsRaw": questions.to_string()});
        std::fs::write(paths.ask_dir().join("r1.req.json"), req.to_string()).unwrap();
        // 2026-10-15T05:00:00Z
        let now = at(1_792_040_400);
        let e = ChatqdEnv::new(
            SystemEnv::new(&paths, Flavour::Core),
            Box::new(move || now),
            None,
            None,
            None,
            None,
        );
        let job = json!({"sessionId": sid, "path": transcript});
        let lock =
            chatq_core::fsx::try_lock(&paths.ask_dir().join("r1.lock")).expect("the hook's lock");
        let view = e.ask_view(&job).expect("a question is open");
        assert_eq!(view["can"], true, "{view}");
        assert_eq!(view["rid"], "r1", "{view}");
        drop(lock);
        let view = e.ask_view(&job).expect("still open");
        assert_eq!(
            (&view["can"], &view["why"]),
            (&json!(false), &json!("late")),
            "{view}"
        );
    }

    #[test]
    fn a_captured_toast_is_recorded_whole_and_shown_nowhere() {
        let dir = scratch("toast");
        let e = env(at(1), None, None, None, Some(Capture::new(dir.clone())));
        // past the 300-unit cut: the record is before it
        let long = "x".repeat(400);
        e.toast("Title", &long).unwrap();
        let r = read(&dir, "toast-1.json");
        assert_eq!(r["title"], "Title");
        assert_eq!(r["text"].as_str().unwrap().len(), 400);
    }
}
