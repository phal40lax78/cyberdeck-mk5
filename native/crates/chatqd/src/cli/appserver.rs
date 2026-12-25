//! A codex app-server session that asks the one question the probe has:
//! `account/rateLimits/read`. It follows
//! [Start-ChatqCodexRpc](src/codex-appserver.ps1),
//! [Receive-ChatqCodexRpc](src/codex-appserver.ps1) and
//! [Close-ChatqCodexRpc](src/codex-appserver.ps1) for that one request. Every
//! message it reads or writes is [chatq_core::codexrpc]'s, so the overlay and
//! chatqd read a line the same way; each keeps its own process code.
//!
//! The server exits the moment its stdin ends and drops a reply still being
//! worked out, so stdin stays open until the reply is in.

use super::run::read_lines;
use super::version::Versions;
use crate::sys::{self, Piped};
use chatq_core::clifind::version_ok;
use chatq_core::codexrpc::{self, Heard, INITIALIZE_ID, RATE_LIMITS_ID};
use chatq_core::runenv::{block, child_env};
use chatq_core::time::Flavour;
use serde_json::Value;
use std::io::{self, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

/// `$script:ChatqCodexAppServerMin`: an older codex is never started.
/// Deferred: FUTURE_WORK.md "The Codex app-server floor is a guess"
pub const MIN_VERSION: &str = "0.159.0";

/// How long a session waits, as Start-ChatqCodexRpc's `-TimeoutSec` and
/// Close-ChatqCodexRpc's waits give it.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// from `read`'s start, taken before the exe is found and the version
    /// read: that read spends it
    pub deadline: Duration,
    /// the server's own way out once stdin ends
    pub exit_wait: Duration,
    /// after the tree kill
    pub kill_wait: Duration,
}

impl Limits {
    pub const PROBE: Limits = Limits {
        deadline: Duration::from_secs(10),
        exit_wait: Duration::from_secs(2),
        kill_wait: Duration::from_secs(5),
    };
}

/// What one session came to.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// the reply's `result`, None for no answer or an error
    pub result: Option<Value>,
    /// the reply's own error, where it answered with one
    pub error: Option<String>,
    /// why there was no reply: `no codex CLI`, `no Codex home at <path>`,
    /// `codex <v> is older than 0.159.0`, `did not start: ...`,
    /// `initialize: <error>`, `timed out`, `exited`
    pub why: Option<String>,
    pub ms: u64,
    /// the server's process, once one was started
    pub pid: Option<u32>,
}

impl Answer {
    /// What chatqd.log says of it, never the account's figures.
    pub fn said(&self) -> String {
        match (&self.why, &self.error) {
            (Some(w), _) => w.clone(),
            (None, Some(e)) => format!("error: {e}"),
            (None, None) => "answered".into(),
        }
    }
}

/// What a session is given.
pub struct Session<'a> {
    pub codex_home: &'a str,
    /// The server's working folder: PowerShell gives none, so it inherits
    /// the step's, which is `home(ctx)`.
    pub cwd: &'a str,
    pub fl: Flavour,
    /// chatqd's own environment, which [child_env] lays `CODEX_HOME` over.
    pub parent: &'a [(String, String)],
    /// `clientInfo.version`: chatqd's own, which the build keeps equal to
    /// `ChatVersion`
    pub client_version: &'a str,
    pub limits: Limits,
}

/// Asks the server of `find_exe`'s codex `account/rateLimits/read` on
/// `session.codex_home`. Never throws: every failure is a `why`.
pub fn read(
    session: &Session,
    find_exe: &mut dyn FnMut() -> Option<String>,
    versions: &mut Versions,
) -> Answer {
    let start = Instant::now();
    let deadline = start + session.limits.deadline;
    let ended = |result: Option<Value>,
                 error: Option<String>,
                 why: Option<String>,
                 pid: Option<u32>| Answer {
        result,
        error,
        why,
        ms: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
        pid,
    };
    let failed = |why: String| ended(None, None, Some(why), None);

    let Some(exe) = find_exe() else {
        return failed("no codex CLI".into());
    };
    // started on a home that is not there, codex makes one: never handed one
    if !Path::new(session.codex_home).is_dir() {
        return failed(format!("no Codex home at {}", session.codex_home));
    }
    // older than the floor: not asked at all. Read again before refusing: the
    // cached version outlives an upgrade in place
    let mut version = versions.get(&exe, false);
    if version
        .as_deref()
        .is_some_and(|v| !version_ok(v, MIN_VERSION))
    {
        version = versions.get(&exe, true);
    }
    if let Some(v) = version.filter(|v| !version_ok(v, MIN_VERSION)) {
        return failed(format!("codex {v} is older than {MIN_VERSION}"));
    }
    // the version read spent it: no server is started to be dropped at once
    if Instant::now() >= deadline {
        return failed("timed out".into());
    }

    let env = block(
        &child_env(
            session.parent,
            &[(
                "CODEX_HOME".to_string(),
                Some(session.codex_home.to_string()),
            )],
            session.fl,
        ),
        session.fl,
    );
    let args = ["app-server".to_string()];
    let Piped {
        mut child,
        mut stdin,
        stdout,
        stderr,
    } = match sys::spawn_piped(&exe, &args, session.cwd, Some(&env), session.fl) {
        Ok(p) => p,
        Err(e) => return failed(format!("did not start: {e}")),
    };
    // read to its end and dropped: a full pipe would stall the server
    thread::spawn(move || {
        let mut e = stderr;
        let _ = io::copy(&mut e, &mut io::sink());
    });
    let lines = read_lines(stdout, session.fl);
    let said = converse(&mut stdin, &lines, deadline, session.client_version);
    // End of stdin is the server's own way out; one that is still there a
    // moment later is ended with all it started.
    drop(stdin);
    if child.wait(session.limits.exit_wait).is_none() {
        sys::kill_tree(child.pid());
        let _ = child.wait(session.limits.kill_wait);
    }
    let pid = Some(child.pid());
    match said {
        Ok(Ok(result)) => ended(result, None, None, pid),
        Ok(Err(error)) => ended(None, Some(error), None, pid),
        Err(why) => ended(None, None, Some(why), pid),
    }
}

/// What a reply to one request holds: its result, or its error's words.
type Reply = Result<Option<Value>, String>;

/// `initialize`, `initialized`, then the one request, each reply waited for
/// until `deadline`. The outer Err is why there was none.
fn converse(
    stdin: &mut dyn Write,
    lines: &Receiver<String>,
    deadline: Instant,
    client_version: &str,
) -> Result<Reply, String> {
    if !send(stdin, &codexrpc::initialize(client_version)) {
        return Err("exited".into());
    }
    if let Err(e) = receive(stdin, lines, deadline, INITIALIZE_ID)? {
        return Err(format!("initialize: {e}"));
    }
    if !send(stdin, &codexrpc::initialized()) || !send(stdin, &codexrpc::rate_limits_read()) {
        return Err("exited".into());
    }
    receive(stdin, lines, deadline, RATE_LIMITS_ID)
}

/// One message, one line, UTF-8 with no BOM. False when it cannot be
/// written: the server has gone, and its pipe with it.
fn send(stdin: &mut dyn Write, line: &str) -> bool {
    stdin
        .write_all(line.as_bytes())
        .and_then(|()| stdin.flush())
        .is_ok()
}

/// Reads the server's lines until the reply to `want`, as
/// Receive-ChatqCodexRpc does: a request of the server's is refused at once,
/// anything else not the reply is skipped, and a second at a time is waited
/// so the deadline is looked at while the server says nothing.
fn receive(
    stdin: &mut dyn Write,
    lines: &Receiver<String>,
    deadline: Instant,
    want: &str,
) -> Result<Reply, String> {
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err("timed out".into());
        }
        let wait = (deadline - now).min(Duration::from_secs(1));
        match lines.recv_timeout(wait) {
            Ok(line) => match codexrpc::hear(&line, want) {
                Heard::Nothing => {}
                Heard::Request(id) => {
                    let _ = send(stdin, &codexrpc::refusal(&id));
                }
                Heard::Reply(r) => return Ok(r),
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err("exited".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn fed(lines: &[&str]) -> Receiver<String> {
        let (tx, rx) = mpsc::channel();
        for l in lines {
            tx.send(l.to_string()).unwrap();
        }
        // the sender drops here: the server's stdout ends after them
        rx
    }

    fn written(sent: &[u8]) -> Vec<String> {
        String::from_utf8_lossy(sent)
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(5)
    }

    #[test]
    fn a_reply_comes_after_initialize_initialized_and_the_request() {
        let mut sent = Vec::new();
        let rx = fed(&[
            r#"{"id":0,"result":{"userAgent":"x"}}"#,
            r#"{"method":"remoteControl/status/changed","params":{}}"#,
            r#"{"id":1,"result":{"rateLimits":{}}}"#,
        ]);
        let got = converse(&mut sent, &rx, soon(), "1.2.3").unwrap();
        assert_eq!(got, Ok(Some(serde_json::json!({"rateLimits": {}}))));
        assert_eq!(
            written(&sent),
            [
                r#"{"id":0,"method":"initialize","params":{"clientInfo":{"name":"chatq","version":"1.2.3"}}}"#,
                r#"{"method":"initialized"}"#,
                r#"{"id":1,"method":"account/rateLimits/read"}"#,
            ]
        );
    }

    #[test]
    fn a_request_of_the_servers_own_is_refused() {
        let mut sent = Vec::new();
        let rx = fed(&[
            r#"{"id":0,"result":{}}"#,
            r#"{"id":"srv-7","method":"item/tool/requestUserInput","params":{}}"#,
            r#"{"id":1,"result":{"ok":true}}"#,
        ]);
        let got = converse(&mut sent, &rx, soon(), "1").unwrap();
        assert_eq!(got, Ok(Some(serde_json::json!({"ok": true}))));
        let said = written(&sent);
        assert_eq!(
            said.last().unwrap(),
            r#"{"id":"srv-7","error":{"code":-32601,"message":"chatq answers no requests"}}"#
        );
    }

    #[test]
    fn an_unreadable_reply_with_an_id_is_an_answer_with_an_error() {
        let mut sent = Vec::new();
        let rx = fed(&[
            r#"{"id":0,"result":{}}"#,
            r#"{"id":1,"result":{"cut"#,
            r#"{"id":1,"result":{"late":1}}"#,
        ]);
        let got = converse(&mut sent, &rx, soon(), "1").unwrap();
        assert_eq!(got, Err("a reply that could not be read".into()));
        // the same unreadable line under another id is skipped
        let rx = fed(&[r#"{"id":0,"result":{}}"#, r#"{"id":2,"result":{"cut"#]);
        assert_eq!(
            converse(&mut Vec::new(), &rx, soon(), "1"),
            Err("exited".into())
        );
    }

    #[test]
    fn an_initialize_error_ends_it_before_the_request() {
        let mut sent = Vec::new();
        let rx = fed(&[r#"{"id":0,"error":{"code":-1,"message":"nope"}}"#]);
        assert_eq!(
            converse(&mut sent, &rx, soon(), "1"),
            Err("initialize: nope".into())
        );
        assert_eq!(written(&sent).len(), 1);
    }

    #[test]
    fn a_server_that_says_nothing_times_out_on_the_deadline() {
        let (tx, rx) = mpsc::channel::<String>();
        let t = Instant::now();
        let got = converse(
            &mut Vec::new(),
            &rx,
            Instant::now() + Duration::from_millis(300),
            "1",
        );
        assert_eq!(got, Err("timed out".into()));
        assert!(t.elapsed() < Duration::from_secs(3));
        drop(tx);
    }

    #[test]
    fn a_server_that_ends_is_exited() {
        let rx = fed(&[r#"{"id":0,"result":{}}"#]);
        assert_eq!(
            converse(&mut Vec::new(), &rx, soon(), "1"),
            Err("exited".into())
        );
    }

    #[test]
    fn a_stdin_that_cannot_be_written_is_exited() {
        struct Gone;
        impl Write for Gone {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let rx = fed(&[]);
        assert_eq!(converse(&mut Gone, &rx, soon(), "1"), Err("exited".into()));
    }

    #[test]
    fn what_it_says_in_the_log_holds_no_figures() {
        let a = |result, error, why: Option<&str>| Answer {
            result,
            error,
            why: why.map(Into::into),
            ms: 1,
            pid: None,
        };
        let r = Some(serde_json::json!({"rateLimits": {"primary": {"used_percent": 100}}}));
        assert_eq!(a(r, None, None).said(), "answered");
        assert_eq!(a(None, Some("boom".into()), None).said(), "error: boom");
        assert_eq!(a(None, None, Some("timed out")).said(), "timed out");
    }
}

/// Against `tests/fake-agent.ps1`'s app-server, behind `tests/fake-claude.cmd`
/// as the twin starts it: Windows with a PowerShell.
#[cfg(all(test, windows))]
mod fake_tests {
    use super::super::run::tests::{root, script};
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn fake() -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/fake-claude.cmd")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_string()
    }

    /// Fixtures for the fake, under `r/server`, with the one answer
    /// `account/rateLimits/read` gives, and the folder it records into.
    fn server(r: &Path) -> (PathBuf, PathBuf) {
        let dir = r.join("server");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("account_rateLimits_read.json"),
            r#"{"result":{"rateLimits":{"primary":{"usedPercent":42,"windowDurationMins":300,"resetsAt":1900000000}}}}"#,
        )
        .unwrap();
        (dir, r.join("record"))
    }

    fn parent(extra: &[(&str, &str)]) -> Vec<(String, String)> {
        let mut p: Vec<(String, String)> = std::env::vars().collect();
        p.retain(|(k, _)| !k.starts_with("FAKE_"));
        p.extend(extra.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        p
    }

    fn versions(r: &Path) -> Versions {
        let mut v = Versions::new(
            r.to_str().unwrap().into(),
            Flavour::Core,
            r.join("probe.err"),
        );
        // on a loaded PC a .cmd can take longer than the real bound
        v.cap = ROOMY.deadline;
        v
    }

    fn ask(
        r: &Path,
        home: &Path,
        env: &[(&str, &str)],
        limits: Limits,
        v: &mut Versions,
    ) -> Answer {
        let parent = parent(env);
        let exe = fake();
        read(
            &Session {
                codex_home: home.to_str().unwrap(),
                cwd: r.to_str().unwrap(),
                fl: Flavour::Core,
                parent: &parent,
                client_version: "9.9.9",
                limits,
            },
            &mut || Some(exe.clone()),
            v,
        )
    }

    const ROOMY: Limits = Limits {
        deadline: Duration::from_secs(60),
        exit_wait: Duration::from_secs(10),
        kill_wait: Duration::from_secs(10),
    };

    fn recorded(rec: &Path, name: &str) -> String {
        fs::read_to_string(rec.join(name)).unwrap_or_default()
    }

    #[test]
    fn a_reply_comes_back_with_the_server_started_as_asked() {
        let r = root("as-asked");
        let home = r.join("codex-home");
        fs::create_dir_all(&home).unwrap();
        let (dir, rec) = server(&r);
        let a = ask(
            &r,
            &home,
            &[
                ("FAKE_APPSERVER", dir.to_str().unwrap()),
                ("FAKE_RECORD", rec.to_str().unwrap()),
                ("OPENAI_API_KEY", "sk-test"),
                ("CODEX_HOME", "elsewhere"),
            ],
            ROOMY,
            &mut versions(&r),
        );
        assert_eq!(a.why, None, "{a:?}");
        let result = a.result.unwrap();
        assert_eq!(result["rateLimits"]["primary"]["usedPercent"], 42);
        assert_eq!(recorded(&rec, "argv.txt").trim(), "app-server");
        let env = recorded(&rec, "env.txt");
        assert!(
            env.contains(&format!("CODEX_HOME={}", home.display())),
            "{env}"
        );
        assert!(env.contains("OPENAI_API_KEY=\n") || env.trim_end().ends_with("OPENAI_API_KEY="));
        // initialize, initialized, then the one request
        let got = recorded(&rec, "appserver.jsonl");
        assert!(
            got.contains(r#""clientInfo":{"name":"chatq","version":"9.9.9"}"#),
            "{got}"
        );
        assert!(got.contains(r#""method":"initialized""#), "{got}");
        assert!(
            got.contains(r#""method":"account/rateLimits/read""#),
            "{got}"
        );
        // the server was started in the working folder it was given
        let cwd = recorded(&rec, "cwd.txt");
        assert_eq!(
            fs::canonicalize(cwd.trim()).unwrap(),
            fs::canonicalize(&r).unwrap()
        );
    }

    #[test]
    fn a_server_request_before_the_reply_does_not_stop_it() {
        let r = root("server-request");
        let home = r.join("codex-home");
        fs::create_dir_all(&home).unwrap();
        let (dir, rec) = server(&r);
        fs::write(
            dir.join("account_rateLimits_read.before.jsonl"),
            "{\"id\":\"srv-1\",\"method\":\"item/tool/requestUserInput\",\"params\":{}}\n",
        )
        .unwrap();
        let a = ask(
            &r,
            &home,
            &[
                ("FAKE_APPSERVER", dir.to_str().unwrap()),
                ("FAKE_RECORD", rec.to_str().unwrap()),
            ],
            ROOMY,
            &mut versions(&r),
        );
        assert_eq!(a.why, None, "{a:?}");
        assert!(a.result.is_some());
    }

    #[test]
    fn an_unreadable_reply_with_its_id_is_an_error_not_a_wait() {
        let r = root("unreadable");
        let home = r.join("codex-home");
        fs::create_dir_all(&home).unwrap();
        let (dir, rec) = server(&r);
        fs::write(
            dir.join("account_rateLimits_read.before.jsonl"),
            "{\"id\":1,\"result\":{\"cut\n",
        )
        .unwrap();
        let a = ask(
            &r,
            &home,
            &[
                ("FAKE_APPSERVER", dir.to_str().unwrap()),
                ("FAKE_RECORD", rec.to_str().unwrap()),
            ],
            ROOMY,
            &mut versions(&r),
        );
        assert_eq!(a.why, None, "{a:?}");
        assert_eq!(a.result, None);
        assert_eq!(a.error.as_deref(), Some("a reply that could not be read"));
    }

    #[test]
    fn stderr_noise_larger_than_a_pipe_still_gives_the_reply() {
        let r = root("noise");
        let home = r.join("codex-home");
        fs::create_dir_all(&home).unwrap();
        let (dir, rec) = server(&r);
        let a = ask(
            &r,
            &home,
            &[
                ("FAKE_APPSERVER", dir.to_str().unwrap()),
                ("FAKE_RECORD", rec.to_str().unwrap()),
                ("FAKE_STDERR", "400000"),
            ],
            ROOMY,
            &mut versions(&r),
        );
        assert_eq!(a.why, None, "{a:?}");
        assert!(a.result.is_some());
    }

    #[test]
    fn a_server_that_never_answers_times_out_and_is_ended() {
        let r = root("timeout");
        let home = r.join("codex-home");
        fs::create_dir_all(&home).unwrap();
        // says its version, then as a server says nothing for 60 s; the
        // deadline leaves a loaded PC time to read the version first
        let exe = script(
            &r,
            "if \"%1\"==\"--version\" goto ver\nping -n 61 127.0.0.1 >nul\nexit /b 0\n:ver\necho codex-cli 0.159.2",
            "",
        );
        let parent = parent(&[]);
        let limits = Limits {
            deadline: Duration::from_secs(10),
            exit_wait: Duration::from_secs(1),
            kill_wait: Duration::from_secs(10),
        };
        let t = Instant::now();
        let a = read(
            &Session {
                codex_home: home.to_str().unwrap(),
                cwd: r.to_str().unwrap(),
                fl: Flavour::Core,
                parent: &parent,
                client_version: "9.9.9",
                limits,
            },
            &mut || Some(exe.clone()),
            &mut versions(&r),
        );
        assert_eq!(a.why.as_deref(), Some("timed out"), "{a:?}");
        assert!(t.elapsed() >= Duration::from_secs(10));
        // ended with all it started, not left to run its 60 s
        assert!(t.elapsed() < Duration::from_secs(50), "{:?}", t.elapsed());
        assert!(
            !crate::sys::alive(a.pid.unwrap()),
            "the server outlived the session"
        );
    }

    #[test]
    fn a_reply_that_is_held_back_is_waited_for_with_stdin_open() {
        // FAKE_SLEEP holds the answer to the request, and drops it if stdin
        // ends meanwhile: the reply comes only if stdin stayed open
        let r = root("held");
        let home = r.join("codex-home");
        fs::create_dir_all(&home).unwrap();
        let (dir, rec) = server(&r);
        let a = ask(
            &r,
            &home,
            &[
                ("FAKE_APPSERVER", dir.to_str().unwrap()),
                ("FAKE_RECORD", rec.to_str().unwrap()),
                ("FAKE_SLEEP", "3"),
            ],
            ROOMY,
            &mut versions(&r),
        );
        assert_eq!(a.why, None, "{a:?}");
        assert!(a.result.is_some());
    }

    #[test]
    fn a_codex_older_than_the_floor_is_not_started() {
        let r = root("old");
        let home = r.join("codex-home");
        fs::create_dir_all(&home).unwrap();
        let marker = r.join("started.txt");
        let exe = script(
            &r,
            &format!(
                "if \"%1\"==\"app-server\" echo x>\"{}\"\nif \"%1\"==\"--version\" echo codex-cli 0.150.0",
                marker.display()
            ),
            "",
        );
        let parent = parent(&[]);
        let a = read(
            &Session {
                codex_home: home.to_str().unwrap(),
                cwd: r.to_str().unwrap(),
                fl: Flavour::Core,
                parent: &parent,
                client_version: "9.9.9",
                limits: ROOMY,
            },
            &mut || Some(exe.clone()),
            &mut versions(&r),
        );
        assert_eq!(
            a.why.as_deref(),
            Some("codex 0.150.0 is older than 0.159.0")
        );
        assert!(!marker.exists(), "a server was started");
    }

    #[test]
    fn no_cli_and_no_home_are_said() {
        let r = root("gates");
        let home = r.join("codex-home");
        let parent = parent(&[]);
        fn s<'a>(r: &'a Path, home: &'a Path, parent: &'a [(String, String)]) -> Session<'a> {
            Session {
                codex_home: home.to_str().unwrap(),
                cwd: r.to_str().unwrap(),
                fl: Flavour::Core,
                parent,
                client_version: "9.9.9",
                limits: ROOMY,
            }
        }
        let a = read(&s(&r, &home, &parent), &mut || None, &mut versions(&r));
        assert_eq!(a.why.as_deref(), Some("no codex CLI"));
        let exe = fake();
        let a = read(
            &s(&r, &home, &parent),
            &mut || Some(exe.clone()),
            &mut versions(&r),
        );
        assert_eq!(a.why, Some(format!("no Codex home at {}", home.display())));
        // a home that is a file is no home, and none is made
        fs::write(&home, "").unwrap();
        let a = read(
            &s(&r, &home, &parent),
            &mut || Some(exe.clone()),
            &mut versions(&r),
        );
        assert!(a.why.unwrap().starts_with("no Codex home at "));
        assert!(home.is_file());
    }

    #[test]
    fn a_version_read_that_spends_the_deadline_starts_no_server() {
        let r = root("spent");
        let home = r.join("codex-home");
        fs::create_dir_all(&home).unwrap();
        let marker = r.join("started.txt");
        let exe = script(
            &r,
            &format!(
                "if \"%1\"==\"app-server\" echo x>\"{}\"\nif \"%1\"==\"--version\" ping -n 5 127.0.0.1 >nul\necho codex-cli 0.159.2",
                marker.display()
            ),
            "",
        );
        let parent = parent(&[]);
        let limits = Limits {
            deadline: Duration::from_secs(2),
            exit_wait: Duration::from_secs(2),
            kill_wait: Duration::from_secs(2),
        };
        let a = read(
            &Session {
                codex_home: home.to_str().unwrap(),
                cwd: r.to_str().unwrap(),
                fl: Flavour::Core,
                parent: &parent,
                client_version: "9.9.9",
                limits,
            },
            &mut || Some(exe.clone()),
            &mut versions(&r),
        );
        assert_eq!(a.why.as_deref(), Some("timed out"));
        assert!(!marker.exists(), "a server was started");
    }
}
