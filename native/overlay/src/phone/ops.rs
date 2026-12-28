// How the window reaches its backend (spec 4): one process per op, JSON in on
// stdin, one JSON line out on stdout - this program as `chatqd pair` for
// pairing's six ops and as `chatqd phone` for read, save and devices, with the
// PowerShell helper where it declines and for `ask`; the fake that answers
// from files for the tests (4.7); the native poll of the files (4.6); and the
// first sketch of the form from config.json (14, "Op start cost").
//
// Nothing here knows Slint. An op's answer is handed to a callback the shell
// wraps in `slint::invoke_from_event_loop`; a test passes a channel.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant as Clock};

use chatq_core::config::read_config;
use chatq_core::replystate::ReplyState;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_overlay_collect::paths::OverlayPaths;
use serde_json::{Value, json};

use super::model::{Answer, Cand, Input, Op, Poll, Was, parse_instant};

/// Names the fake's directory (4.7).
pub const FAKE_ENV: &str = "CHATQ_PHONE_OPS_FAKE";
/// The helper's exit code when the backend would not load (4.1).
const EXIT_LOAD: i32 = 3;
/// After EOF with no answer: how long the exit code is waited for.
const EXIT_WAIT: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------------------
// the kill-on-close job (D12)

/// A Windows Job object that kills what is in it when its last handle goes
/// (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`). The helpers of the ops a close
/// stops ([Op::in_kill_job]) are put in the window's one, which is
/// never closed by hand: Windows closes it when the process ends, however it
/// ends, so such a helper (and what it started) cannot outlive the window
/// even when [Handle::kill]'s wait ran out. The helpers of the ops that go on
/// after a close (a pairing, a save) are never put in it.
#[cfg(windows)]
pub struct KillJob(windows::Win32::Foundation::HANDLE);

// SAFETY: a job handle is a kernel object's, usable from any thread.
#[cfg(windows)]
unsafe impl Send for KillJob {}
// SAFETY: as above; assigning a process is thread-safe.
#[cfg(windows)]
unsafe impl Sync for KillJob {}

#[cfg(windows)]
impl KillJob {
    /// A job that kills on close, or `None` where Windows would not make one.
    pub fn new() -> Option<KillJob> {
        use windows::Win32::System::JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };
        // SAFETY: no attributes, no name; the handle is ours to close.
        let job = unsafe { CreateJobObjectW(None, windows::core::PCWSTR::null()) }.ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: job is the live handle above; info is the struct the class
        // names, of the size given.
        let set = unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        let job = KillJob(job);
        // a job that does not kill on close is of no use: dropped here
        set.ok().map(|()| job)
    }

    /// Puts `child` (and so what it starts) in the job. False when Windows
    /// refused, the child already gone included: the synchronous kill is
    /// then all that stops it.
    pub fn assign(&self, child: &std::process::Child) -> bool {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::AssignProcessToJobObject;
        // SAFETY: both are live handles; std made the child's with all access.
        unsafe { AssignProcessToJobObject(self.0, HANDLE(child.as_raw_handle())) }.is_ok()
    }

    /// The window's own job, made on first use and kept to the process's end.
    pub fn window() -> Option<&'static KillJob> {
        static JOB: std::sync::OnceLock<Option<KillJob>> = std::sync::OnceLock::new();
        JOB.get_or_init(KillJob::new).as_ref()
    }
}

#[cfg(windows)]
impl Drop for KillJob {
    fn drop(&mut self) {
        // SAFETY: the handle CreateJobObjectW gave, closed once; with the last
        // handle closed, Windows ends what is in the job.
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}

// ---------------------------------------------------------------------------
// the runner

/// Runs `cmd` with `input` on stdin. Returns at the first stdout line that
/// parses as a JSON object, without waiting for EOF (a child that holds the
/// pipe open, as a started watcher does, would hold the answer back);
/// `kill` set stops it and answers `None`. No JSON before EOF is `ended`,
/// or `load` for exit code 3; a spawn error is `spawn`. `in_kill_job`
/// puts the child in [KillJob::window]'s job, so it ends with the process.
pub fn exec(cmd: Command, input: &str, kill: &AtomicBool, in_kill_job: bool) -> Option<Answer> {
    Some(match run_child(cmd, input, kill, in_kill_job)? {
        Ran::Line(v) => Answer::from_json(v),
        Ran::Spawn(e) => Answer::failed("spawn", &e),
        Ran::Ended(Some(EXIT_LOAD)) => Answer::failed("load", "the backend would not load"),
        // the window says nothing of this text (wording.rs); the log line of
        // [unanswered_line] carries it
        Ran::Ended(code) => Answer::failed("ended", &exit_text(code)),
    })
}

/// How a child went: its answer's line, or why there is none.
enum Ran {
    Line(Value),
    Spawn(String),
    /// no line: the exit code, `None` where there is none
    Ended(Option<i32>),
}

fn exit_text(code: Option<i32>) -> String {
    code.map_or("no exit code".to_string(), |c| format!("exit {c}"))
}

/// [exec]'s process, before its end is put into words. `None` when `kill`
/// stopped it.
#[cfg_attr(not(windows), allow(unused_variables))]
fn run_child(mut cmd: Command, input: &str, kill: &AtomicBool, in_kill_job: bool) -> Option<Ran> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Some(Ran::Spawn(e.to_string())),
    };
    // after the spawn, not at it: std gives no suspended start, so the helper
    // has run for a moment before it is in; what it starts then is in too
    #[cfg(windows)]
    if in_kill_job && let Some(job) = KillJob::window() {
        let _ = job.assign(&child);
    }
    if let Some(mut si) = child.stdin.take() {
        // a helper that exits before it reads is `ended`, not a fault here
        let _ = si.write_all(input.as_bytes());
        let _ = si.write_all(b"\n");
    }
    let out = child.stdout.take().expect("piped");
    let (tx, rx) = mpsc::channel::<Option<Value>>();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            if let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(line.trim()) {
                let _ = tx.send(Some(v));
                return;
            }
        }
        let _ = tx.send(None);
    });
    loop {
        if kill.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(Some(v)) => {
                // the child may live on (the watcher it started); reap it
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                return Some(Ran::Line(v));
            }
            Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                let at = Clock::now();
                let code = loop {
                    match child.try_wait() {
                        Ok(Some(s)) => break s.code(),
                        Ok(None) if at.elapsed() < EXIT_WAIT => {
                            std::thread::sleep(Duration::from_millis(20))
                        }
                        _ => {
                            let _ = child.kill();
                            let _ = child.wait();
                            break None;
                        }
                    }
                };
                return Some(Ran::Ended(code));
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

/// `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`, as
/// console/list.rs and open.rs find Windows PowerShell 5.1.
pub fn powershell() -> PathBuf {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    PathBuf::from(root).join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
}

/// The helper's entry script, `<R>\src\phone-setup-ops.ps1` (4.1).
pub fn script(root: &Path) -> PathBuf {
    root.join("src").join("phone-setup-ops.ps1")
}

/// 4.1's command line: [script] in the user's home.
pub fn ops_command(root: &Path) -> Command {
    let mut c = Command::new(powershell());
    c.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
    ])
    .arg(script(root));
    if let Some(h) = std::env::var_os("USERPROFILE") {
        c.current_dir(h);
    }
    c
}

/// [exec] on the real helper of root `root`: no process is started when its
/// script is not there (a copy that lacks it), and the answer is
/// `no-script` with the path, for [unanswered_line].
pub fn run_real(root: &Path, input: &str, kill: &AtomicBool, in_kill_job: bool) -> Option<Answer> {
    let script = script(root);
    if !script.is_file() {
        return Some(Answer::failed("no-script", &script.display().to_string()));
    }
    exec(ops_command(root), input, kill, in_kill_job)
}

/// Names the engine of the window's ops: `ps` leaves every one to the helper.
pub const PAIR_ENGINE_ENV: &str = "CHATQ_ENGINE_PAIR";

/// The program that takes the ops: the running one, which is chatqd too
/// (feature `watcher`), unless [PAIR_ENGINE_ENV] is `ps`.
fn pair_exe(engine: Option<&str>, current: Option<PathBuf>) -> Option<PathBuf> {
    let ps = engine.is_some_and(|e| e.trim().eq_ignore_ascii_case("ps"));
    if !cfg!(all(windows, feature = "watcher")) || ps {
        return None;
    }
    current
}

/// The verb and sub-verb of the exe an op is; `ask` is none, the helper's.
fn exe_verb(op: Op) -> Option<(&'static str, &'static str)> {
    Some(match op {
        Op::Read => ("phone", "read"),
        Op::Save => ("phone", "save"),
        Op::Devices => ("phone", "devices"),
        Op::Pair => ("pair", "start"),
        Op::Pairqr => ("pair", "qr"),
        Op::Confirm => ("pair", "confirm"),
        Op::Forget => ("pair", "forget"),
        Op::Cancel => ("pair", "cancel"),
        Op::Test => ("pair", "test"),
        Op::Ask => return None,
    })
}

/// What the exe reads on stdin for `op`. The helper is Windows PowerShell, so
/// the files are read its way. `phone` refuses a key it does not know, so the
/// window's `op` and `quiet` stay behind.
fn exe_request(op: Op, body: &Value) -> Value {
    let field = |k: &str| body.get(k).cloned().unwrap_or(Value::Null);
    match op {
        Op::Read => json!({"ps": "desktop"}),
        Op::Save => json!({
            "ps": "desktop", "form": field("form"), "was": field("was"), "pair": field("pair"),
        }),
        Op::Devices => json!({"ps": "desktop", "key": field("key")}),
        _ => {
            let id = (op == Op::Confirm).then(|| body["id"].as_str().unwrap_or_default());
            json!({"ps": "desktop", "from": "window", "id": id, "code": null})
        }
    }
}

/// `<exe> <verb> <sub> --format 1 --root <R> --culture <C>`, in the user's home
/// as the helper is (native/SPEC.md, "The pair verb"); `phone` is started the same
/// way. No secret is an argument: the request goes on stdin.
fn pair_command(exe: &Path, root: &Path, verb: &str, sub: &str) -> Command {
    let mut c = Command::new(exe);
    c.args([verb, sub, "--format", "1", "--root"]).arg(root);
    // the user's HH:mm, as the watcher is started with
    let culture = chatq_overlay_collect::sys::current_culture().to_arg();
    c.args(["--culture", &culture]);
    if let Some(h) = std::env::var_os("USERPROFILE") {
        c.current_dir(h);
    }
    c
}

/// The answer where the exe ended with no line and may have acted. A start, a
/// test and a save are never made again by themselves, and say so; the others
/// answer `ended`, as a helper that died, and the window reads again.
fn exe_unanswered(op: Op, code: Option<i32>) -> Answer {
    let text = match op {
        Op::Pair | Op::Pairqr => Some(
            "it ended without saying how it went - a phone paired before may be cut off; press Pair phone again",
        ),
        Op::Test => Some(
            "it ended without saying how it went - the test may have been sent; check your phone",
        ),
        Op::Save => Some(
            "it ended without saying how it went - the settings may be saved; look, then Save again",
        ),
        _ => None,
    };
    let mut a = match text {
        Some(t) => Answer::failed("doubt", t),
        None => Answer::failed("ended", &exit_text(code)),
    };
    // for [unanswered_line]: it was the exe, and how it ended
    a.body["exe"] = json!(exit_text(code));
    a
}

/// One op on the real backend: all but `ask` through `exe` where there is
/// one, else (and where it did not start, or said by exit 2, 3 or 64 that it
/// wrote nothing) the helper. Never the helper after a doubt: that could send
/// a second push, or save twice.
fn run_op(
    root: &Path,
    exe: Option<&Path>,
    op: Op,
    body: &Value,
    kill: &AtomicBool,
) -> Option<Answer> {
    if let Some(exe) = exe
        && let Some((verb, sub)) = exe_verb(op)
    {
        let cmd = pair_command(exe, root, verb, sub);
        let request = exe_request(op, body).to_string();
        match run_child(cmd, &request, kill, op.in_kill_job())? {
            Ran::Line(v) => return Some(Answer::from_json(v)),
            Ran::Spawn(_) | Ran::Ended(Some(2 | 3 | 64)) => {}
            Ran::Ended(code) => return Some(exe_unanswered(op, code)),
        }
    }
    run_real(root, &body.to_string(), kill, op.in_kill_job())
}

/// The line `data/logs/phone-setup.log` gets for an op the real helper did
/// not answer: which op, what happened, the script's path and the exit code
/// or the error. `None` for any other answer: a `load` is logged by the
/// helper itself, the rest answered. Never a secret: the input is not here.
#[cfg_attr(not(windows), allow(dead_code))] // the Windows shell logs it
pub fn unanswered_line(op: Op, script: &Path, a: &Answer) -> Option<String> {
    let name = op.name();
    let at = script.display();
    let detail = a.error.as_deref().unwrap_or("");
    let code = a.code.as_deref()?;
    if let Some(exit) = a.body.get("exe").and_then(Value::as_str) {
        return Some(format!(
            "{name}: {code} - chatq's program gave no answer - {exit}"
        ));
    }
    match code {
        "spawn" => Some(format!(
            "{name}: spawn - the helper could not be started - {at} - {detail}"
        )),
        "no-script" => Some(format!(
            "{name}: no-script - the helper script is not there - {at}"
        )),
        "ended" => Some(format!(
            "{name}: ended - the helper gave no answer - {at} - {detail}"
        )),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// the fake (4.7)

/// Every secret the window can send, and the command, as the fake's log
/// shows them: `"<filled>"`, or empty when empty. Nothing else is touched.
pub fn mask(v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| {
                    let secret = matches!(k.as_str(), "key" | "topic" | "token" | "command");
                    let x = match (secret, x) {
                        (true, Value::String(s)) => {
                            Value::String(if s.is_empty() { "" } else { "<filled>" }.into())
                        }
                        _ => mask(x),
                    };
                    (k.clone(), x)
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.iter().map(mask).collect()),
        o => o.clone(),
    }
}

/// Answers from `<dir>/<op>.json`, or `<op>-<n>.json` for the n-th call of
/// the op (from 1) when that file is there, after its `"delayMs"`; appends
/// the masked input to `<dir>/calls.jsonl`.
#[derive(Clone, Debug)]
pub struct Fake {
    pub dir: PathBuf,
    counts: Arc<Mutex<HashMap<&'static str, usize>>>,
}

impl Fake {
    pub fn new(dir: impl Into<PathBuf>) -> Fake {
        Fake {
            dir: dir.into(),
            counts: Arc::default(),
        }
    }

    pub fn answer(&self, op: Op, input: &Value, kill: &AtomicBool) -> Option<Answer> {
        let n = {
            let mut c = self.counts.lock().unwrap();
            let n = c.entry(op.name()).or_insert(0);
            *n += 1;
            *n
        };
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join("calls.jsonl"))
        {
            let _ = writeln!(f, "{}", mask(input));
        }
        let nth = self.dir.join(format!("{}-{n}.json", op.name()));
        let path = if nth.is_file() {
            nth
        } else {
            self.dir.join(format!("{}.json", op.name()))
        };
        let Ok(bytes) = std::fs::read(&path) else {
            return Some(Answer::failed(
                "ended",
                &format!("no fake answer {}", path.display()),
            ));
        };
        let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
        let Ok(v) = serde_json::from_slice::<Value>(bytes) else {
            return Some(Answer::failed("ended", "the fake answer is not JSON"));
        };
        let wait = v.get("delayMs").and_then(Value::as_u64).unwrap_or(0);
        let at = Clock::now();
        while at.elapsed() < Duration::from_millis(wait) {
            if kill.load(Ordering::SeqCst) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Some(Answer::from_json(v))
    }
}

// ---------------------------------------------------------------------------
// what the shell calls

#[derive(Clone, Debug)]
pub enum Backend {
    /// the tool root R, and the program that takes the ops; `exe` is `None`
    /// for the helper alone, and in every test but one with a stand-in
    Real {
        root: PathBuf,
        exe: Option<PathBuf>,
    },
    Fake(Fake),
}

impl Backend {
    /// The fake when `CHATQ_PHONE_OPS_FAKE` names a directory and
    /// `CHATQ_NOFRONT` is set too (every test run sets it, a user's
    /// environment does not), else the real helper of root `root`.
    pub fn from_env(root: &Path) -> Backend {
        let fake = std::env::var_os(FAKE_ENV).filter(|v| !v.is_empty());
        match fake {
            Some(d) if crate::open::nofront() => Backend::Fake(Fake::new(d)),
            _ => Backend::Real {
                root: root.to_path_buf(),
                exe: pair_exe(
                    std::env::var(PAIR_ENGINE_ENV).ok().as_deref(),
                    std::env::current_exe().ok(),
                ),
            },
        }
    }

    /// The real helper's script, for [unanswered_line]; the fake has none.
    #[cfg_attr(not(windows), allow(dead_code))] // the Windows shell logs with it
    pub fn script(&self) -> Option<PathBuf> {
        match self {
            Backend::Real { root, .. } => Some(script(root)),
            Backend::Fake(_) => None,
        }
    }
}

/// How long `Handle::kill` waits for the op's thread to have killed its child.
const KILL_WAIT: Duration = Duration::from_millis(1500);

/// A running op: `kill` stops it, and then it answers nothing. The helper of
/// an op a close stops is also in [KillJob]'s job, the backstop for a kill
/// that ran out of time.
#[derive(Clone, Debug)]
pub struct Handle {
    killed: Arc<AtomicBool>,
    done: Arc<(Mutex<bool>, Condvar)>,
}

impl Handle {
    /// Stops the op and returns once its helper is killed (or the op had
    /// ended, or `KILL_WAIT` ran out), so a window that closes right after
    /// does not leave the helper running past the process.
    pub fn kill(&self) {
        self.killed.store(true, Ordering::SeqCst);
        let (m, cv) = &*self.done;
        let g = m.lock().unwrap();
        let _ = cv.wait_timeout_while(g, KILL_WAIT, |d| !*d);
    }
}

/// Sets the op's `done` flag when the op's thread ends, however it ends.
struct DoneOnDrop(Arc<(Mutex<bool>, Condvar)>);

impl Drop for DoneOnDrop {
    fn drop(&mut self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }
}

/// Starts `op` on its own thread. `deliver` gets the answer once, unless the
/// op was killed. The input carries the op's name, as the helper reads it.
pub fn start(
    backend: &Backend,
    op: Op,
    input: &Input,
    deliver: impl FnOnce(Answer) + Send + 'static,
) -> Handle {
    let killed = Arc::new(AtomicBool::new(false));
    let done = Arc::new((Mutex::new(false), Condvar::new()));
    let handle = Handle {
        killed: killed.clone(),
        done: done.clone(),
    };
    let mut body = input.0.clone();
    if let Value::Object(m) = &mut body {
        m.entry("op").or_insert(json!(op.name()));
    }
    let backend = backend.clone();
    std::thread::spawn(move || {
        let _done = DoneOnDrop(done);
        let a = match &backend {
            Backend::Fake(f) => f.answer(op, &body, &killed),
            Backend::Real { root, exe } => run_op(root, exe.as_deref(), op, &body, &killed),
        };
        if let Some(a) = a
            && !killed.load(Ordering::SeqCst)
        {
            deliver(a);
        }
    });
    handle
}

// ---------------------------------------------------------------------------
// the native poll and the first sketch (4.6, 14)

/// [Get-ChatqPhoneSetupCandidates](src/phone-setup.ps1) over config's pairing
/// and the replies state: none when there is no pairing or it ran out (as
/// Get-ChatqPairCandidates checks first), else
/// [ReplyState::pair_candidates](chatq_core::replystate::ReplyState::pair_candidates),
/// which already makes the code `123 456` and the label `a phone`.
pub fn candidates(
    pairing_id: Option<&str>,
    pairing_until: Option<Instant>,
    replies: Option<&ReplyState>,
    now: Instant,
) -> Vec<Cand> {
    match (pairing_id, pairing_until, replies) {
        (Some(id), Some(until), Some(s)) if until > now => s
            .pair_candidates(id, now)
            .into_iter()
            .map(|c| Cand {
                id: c.id,
                label: c.label,
                code: c.code,
                at: c.at,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// What the timer's poll reads of the files; never `replyconfig::read`
/// (it opens DPAPI secrets). A file that cannot be read is the empty answer.
pub fn poll(data: &str, now: Instant) -> Poll {
    let paths = OverlayPaths::from_data(data);
    let cfg = read_config(&paths.core.config(), Flavour::Desktop);
    let reply = cfg.get("reply").cloned().unwrap_or(Value::Null);
    let pairing = reply.get("pairing").cloned().unwrap_or(Value::Null);
    let id = pairing
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let until = pairing
        .get("expires")
        .and_then(Value::as_str)
        .and_then(parse_instant);
    // a pairing that ran out is no pairing (Get-ChatqReplyConfig)
    let live = id.is_some() && until.is_some_and(|u| u > now);
    let read = live.then(|| {
        chatq_core::replystate::read(&paths.core.replies(), Flavour::Desktop, Zone::Local)
    });
    let replies_unreadable = matches!(read, Some(Err(_)));
    let replies = read.and_then(Result::ok);
    Poll {
        wanted: reply.get("on").and_then(Value::as_bool) == Some(true),
        key_present: reply
            .get("key")
            .is_some_and(|k| !k.is_null() && k.as_str() != Some("")),
        pair_id: if live { id.clone() } else { None },
        pair_until: if live { until } else { None },
        candidates: candidates(id.as_deref(), until, replies.as_ref(), now),
        replies_unreadable,
        watcher_alive: chatq_core::fsx::lock_held(&paths.core.lock()),
    }
}

/// config tasks.minSeconds as Get-ChatqTaskAlertConfig reads it
/// (ConvertTo-ChatqTaskSeconds): a whole number 0 to 86400, a JSON number or
/// digits text; else the default, 30.
fn task_min_text(tasks: &Value) -> String {
    let n = match tasks.get("minSeconds") {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64)),
        Some(Value::String(t)) => {
            let t = t.trim();
            if (1..=5).contains(&t.len()) && t.bytes().all(|b| b.is_ascii_digit()) {
                t.parse().ok()
            } else {
                None
            }
        }
        _ => None,
    };
    n.filter(|n| (0..=86400).contains(n))
        .unwrap_or(30)
        .to_string()
}

/// The form from config.json's non-secret scalar fields, with the defaults
/// the PowerShell readers give (Get-ChatqPhoneSetupRead), to be shown while
/// the first `read` runs. The lists that come from the backend's tables
/// (`allEvents`, `sayEvents`) are not known here and stay empty; the read
/// answer replaces all of it.
pub fn native_sketch(data: &str) -> Option<Was> {
    let paths = OverlayPaths::from_data(data);
    let p = paths.core.config();
    if !p.is_file() {
        return None;
    }
    let cfg = read_config(&p, Flavour::Desktop);
    if !cfg.is_object() {
        return None;
    }
    let g = |o: &Value, k: &str| o.get(k).filter(|v| !v.is_null()).cloned();
    let s = |o: &Value, k: &str| match g(o, k) {
        Some(Value::String(t)) => t,
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    let obj = |k: &str| g(&cfg, k).filter(Value::is_object).unwrap_or(Value::Null);
    let (join, reply, permit, ask, ntfy, usage, tasks, qh) = (
        obj("join"),
        obj("reply"),
        obj("permit"),
        obj("ask"),
        obj("ntfy"),
        obj("usage"),
        obj("tasks"),
        obj("quietHours"),
    );
    let flag = |o: &Value, k: &str, d: bool| o.get(k).and_then(Value::as_bool).unwrap_or(d);
    let has_secret = |o: &Value, k: &str| {
        o.get(k)
            .and_then(|v| v.get("value"))
            .is_some_and(|v| v.as_str().is_none_or(|t| !t.is_empty()) && !v.is_null())
    };
    let quiet = cfg
        .get("quietMinutes")
        .and_then(Value::as_f64)
        .map(|n| (n as i64).to_string())
        .unwrap_or_else(|| "5".into());
    let wait = permit
        .get("waitMinutes")
        .and_then(Value::as_i64)
        .filter(|n| *n >= 1)
        .map(|n| n.min(25))
        .unwrap_or(10);
    // as Get-ChatqUsageAlertConfig reads it: a bad or old value shows 90
    let usage_at = chatq_overlay_collect::host::extras::thresholds(&cfg)
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let hhmm = |k: &str, d: &str| {
        let t = s(&qh, k);
        if t.is_empty() { d.to_string() } else { t }
    };
    let list = |o: &Value, k: &str| -> Option<Vec<String>> {
        match o.get(k) {
            Some(Value::Array(a)) => Some(
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect(),
            ),
            _ => None,
        }
    };
    Some(Was {
        has_key: has_secret(&join, "apiKey"),
        device: s(&join, "device"),
        device_name: s(&join, "deviceName"),
        all_events: Vec::new(),
        events: list(&cfg, "phoneEvents").unwrap_or_default(),
        quiet,
        present: flag(&cfg, "phoneWhilePresent", false),
        live: flag(&cfg, "liveAlerts", true),
        toast: flag(&cfg, "toast", true),
        reply_on: reply.get("on").and_then(Value::as_bool) == Some(true),
        reply_fresh: reply.get("on").and_then(Value::as_bool).is_none(),
        trust_join: flag(&reply, "trustJoin", false),
        permit: permit.get("on").and_then(Value::as_bool) == Some(true),
        permit_wait: wait,
        permit_chats: permit
            .get("chats")
            .is_none_or(|v| v.is_null() || *v == Value::Bool(true)),
        ask: ask.get("on").and_then(Value::as_bool) != Some(false),
        full: flag(&reply, "full", true),
        compose: flag(&reply, "compose", true),
        listen: s(&reply, "listen") == "always",
        tunnel: s(&reply, "tunnel"),
        relay: s(&reply, "relay").trim_end_matches('/').to_string(),
        has_topic: has_secret(&ntfy, "topic"),
        has_token: has_secret(&ntfy, "token"),
        server: s(&ntfy, "server").trim_end_matches('/').to_string(),
        command: s(&cfg, "command"),
        command_links: cfg.get("commandLinks").and_then(Value::as_bool) == Some(true),
        usage: flag(&usage, "alerts", true),
        usage_at,
        reset: flag(&usage, "reset", true),
        tasks: flag(&tasks, "alerts", true),
        task_min: task_min_text(&tasks),
        quiet_hours: !qh.is_null() && hhmm("from", "") != hhmm("to", ""),
        from: hhmm("from", "00:00"),
        to: hhmm("to", "07:00"),
        urgent: list(&qh, "urgent").unwrap_or_else(|| vec!["failed".into()]),
        say: list(&join, "say").unwrap_or_default(),
        say_events: Vec::new(),
    })
}

// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("chatq-phone-ops-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[cfg(windows)]
    fn shell(script: &str) -> Command {
        use std::os::windows::process::CommandExt;
        // raw: Rust's quoting would put a backslash before each quote
        let mut c = Command::new("cmd");
        c.arg("/C").raw_arg(script);
        c
    }

    #[cfg(windows)]
    #[test]
    fn ops_runner_reads_one_json_line() {
        let a = exec(
            shell(r#"echo {"ok":true,"x":1}"#),
            "{}",
            &AtomicBool::new(false),
            false,
        )
        .unwrap();
        assert!(a.ok);
        assert_eq!(a.body["x"], 1);
    }

    #[cfg(windows)]
    #[test]
    fn ops_runner_skips_lines_that_are_not_json() {
        let a = exec(
            shell(r#"echo warning: noise& echo [1,2]& echo {"ok":false,"code":"refused"}"#),
            "{}",
            &AtomicBool::new(false),
            false,
        )
        .unwrap();
        assert_eq!(a.code.as_deref(), Some("refused"));
    }

    #[cfg(windows)]
    #[test]
    fn ops_runner_returns_while_a_child_holds_the_pipe() {
        let at = Clock::now();
        let a = exec(
            shell(r#"echo {"ok":true}& ping -n 20 127.0.0.1 >nul"#),
            "{}",
            &AtomicBool::new(false),
            false,
        )
        .unwrap();
        assert!(a.ok);
        assert!(at.elapsed() < Duration::from_secs(10), "waited for EOF");
    }

    #[cfg(windows)]
    #[test]
    fn ops_runner_ended_without_json_is_ended() {
        let a = exec(
            shell("echo nothing useful"),
            "{}",
            &AtomicBool::new(false),
            false,
        )
        .unwrap();
        assert_eq!(a.code.as_deref(), Some("ended"));
        assert!(!a.ok);
    }

    #[cfg(windows)]
    #[test]
    fn ops_runner_ended_carries_the_exit_code() {
        let a = exec(shell("exit 7"), "{}", &AtomicBool::new(false), false).unwrap();
        assert_eq!(a.code.as_deref(), Some("ended"));
        assert_eq!(a.error.as_deref(), Some("exit 7"));
    }

    #[test]
    fn a_missing_script_is_no_script_and_starts_nothing() {
        let d = scratch("noscript");
        let a = run_real(&d, "{}", &AtomicBool::new(false), false).unwrap();
        assert_eq!(a.code.as_deref(), Some("no-script"));
        assert!(!a.ok);
        let want = script(&d);
        assert_eq!(a.error.as_deref(), Some(want.to_str().unwrap()));
        // through start, as the window runs it
        let (tx, rx) = channel();
        let b = Backend::Real {
            root: d.clone(),
            exe: None,
        };
        let _ = start(&b, Op::Read, &Input(json!({})), move |a| {
            tx.send(a).unwrap()
        });
        let a = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(a.code.as_deref(), Some("no-script"));
        assert_eq!(b.script(), Some(want));
        assert!(Backend::Fake(Fake::new(&d)).script().is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A stand-in exe: it keeps its arguments and stdin beside itself, says
    /// `line` and exits `exit`.
    #[cfg(all(windows, feature = "watcher"))]
    fn stand_in(dir: &Path, line: &str, exit: i32) -> PathBuf {
        let p = dir.join("stand-in.cmd");
        let say = if line.is_empty() {
            String::new()
        } else {
            format!("echo {line}\r\n")
        };
        let text = format!(
            "@echo off\r\necho %*>\"%~dp0args.txt\"\r\nfindstr \"^\" >\"%~dp0stdin.txt\"\r\n{say}exit /b {exit}\r\n"
        );
        std::fs::write(&p, text).unwrap();
        p
    }

    #[cfg(all(windows, feature = "watcher"))]
    #[test]
    fn nine_ops_go_to_the_exe_and_ask_to_the_helper() {
        // no helper script in this root: what reaches the helper answers
        // `no-script`, and no PowerShell is started
        let d = scratch("pairexe");
        let exe = stand_in(&d, r#"{"ok":true,"code":null,"label":"x"}"#, 0);
        let kill = AtomicBool::new(false);
        // what the window hands over: more than `phone` takes
        let body = json!({
            "op": "x", "id": "abc123", "quiet": true,
            "form": {"quiet": "5"}, "was": {"quiet": "4"}, "pair": false, "key": "k1",
        });
        for op in Op::ALL {
            let _ = std::fs::remove_file(d.join("args.txt"));
            let a = run_op(&d, Some(&exe), op, &body, &kill).unwrap();
            let args = std::fs::read_to_string(d.join("args.txt")).unwrap_or_default();
            // with no exe the helper takes it
            let b = run_op(&d, None, op, &body, &kill).unwrap();
            assert_eq!(b.code.as_deref(), Some("no-script"), "{op:?}");
            if op == Op::Ask {
                assert_eq!(a.code.as_deref(), Some("no-script"), "{op:?}");
                assert_eq!(args, "", "{op:?}");
                continue;
            }
            assert!(a.ok, "{op:?}: {a:?}");
            let verb = match op {
                Op::Read => "phone read",
                Op::Save => "phone save",
                Op::Devices => "phone devices",
                Op::Pair => "pair start",
                Op::Pairqr => "pair qr",
                Op::Confirm => "pair confirm",
                Op::Forget => "pair forget",
                Op::Cancel => "pair cancel",
                Op::Test => "pair test",
                Op::Ask => unreachable!(),
            };
            assert!(
                args.starts_with(&format!("{verb} --format 1 --root ")),
                "{args}"
            );
            assert!(args.contains(" --culture "), "{args}");
            assert!(!args.contains("k1"), "{args}");
            let said: Value =
                serde_json::from_str(&std::fs::read_to_string(d.join("stdin.txt")).unwrap())
                    .unwrap();
            let id = if op == Op::Confirm {
                json!("abc123")
            } else {
                Value::Null
            };
            let want = match op {
                Op::Read => json!({"ps": "desktop"}),
                Op::Save => json!({
                    "ps": "desktop", "form": {"quiet": "5"}, "was": {"quiet": "4"},
                    "pair": false,
                }),
                Op::Devices => json!({"ps": "desktop", "key": "k1"}),
                _ => json!({"ps": "desktop", "from": "window", "id": id, "code": null}),
            };
            assert_eq!(said, want, "{op:?}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(all(windows, feature = "watcher"))]
    #[test]
    fn an_exe_that_wrote_nothing_falls_back_and_a_doubt_does_not() {
        let d = scratch("pairexit");
        let kill = AtomicBool::new(false);
        let body = json!({});
        let run = |exe: &Path, op| run_op(&d, Some(exe), op, &body, &kill).unwrap();
        // 2: PowerShell's to do; 3: another format; 64: not read
        for exit in [2, 3, 64] {
            let exe = stand_in(&d, "", exit);
            for op in [Op::Pair, Op::Read, Op::Save, Op::Devices] {
                let a = run(&exe, op);
                assert_eq!(a.code.as_deref(), Some("no-script"), "{op:?} exit {exit}");
            }
        }
        for op in [Op::Pair, Op::Save] {
            let a = run(&d.join("no-such.exe"), op);
            assert_eq!(a.code.as_deref(), Some("no-script"), "a spawn error");
        }
        for exit in [0, 1, 101] {
            let exe = stand_in(&d, "", exit);
            for (op, code, says) in [
                (Op::Pair, "doubt", "may be cut off"),
                (Op::Pairqr, "doubt", "may be cut off"),
                (Op::Test, "doubt", "may have been sent"),
                (Op::Save, "doubt", "may be saved"),
                (Op::Read, "ended", "exit"),
                (Op::Devices, "ended", "exit"),
                (Op::Confirm, "ended", "exit"),
                (Op::Forget, "ended", "exit"),
                (Op::Cancel, "ended", "exit"),
            ] {
                let a = run(&exe, op);
                assert_eq!(a.code.as_deref(), Some(code), "{op:?} exit {exit}");
                assert!(
                    a.error.as_deref().unwrap_or_default().contains(says) || code == "ended",
                    "{op:?}: {a:?}"
                );
                let line = unanswered_line(op, Path::new("s.ps1"), &a).unwrap();
                let name = op.name();
                assert_eq!(
                    line,
                    format!("{name}: {code} - chatq's program gave no answer - exit {exit}")
                );
            }
        }
        // a refusal with its line is the answer, whatever the exit
        let exe = stand_in(&d, r#"{"ok":false,"code":"not-sent","error":"no"}"#, 1);
        assert_eq!(run(&exe, Op::Pair).code.as_deref(), Some("not-sent"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_engine_switch_leaves_every_op_to_the_helper() {
        let exe = || Some(PathBuf::from("x.exe"));
        assert_eq!(pair_exe(Some(" PS "), exe()), None);
        assert_eq!(pair_exe(Some("ps"), exe()), None);
        let want = if cfg!(all(windows, feature = "watcher")) {
            exe()
        } else {
            None
        };
        assert_eq!(pair_exe(None, exe()), want);
        assert_eq!(pair_exe(Some(""), exe()), want);
    }

    #[test]
    fn the_log_line_for_a_helper_that_did_not_answer() {
        let s = Path::new(r"C:\Tools\Mk5\src\phone-setup-ops.ps1");
        let line = |op, a| unanswered_line(op, s, &a);
        assert_eq!(
            line(
                Op::Save,
                Answer::failed("spawn", "Access is denied. (os error 5)")
            )
            .unwrap(),
            r"save: spawn - the helper could not be started - C:\Tools\Mk5\src\phone-setup-ops.ps1 - Access is denied. (os error 5)"
        );
        assert_eq!(
            line(Op::Read, Answer::failed("no-script", "x")).unwrap(),
            r"read: no-script - the helper script is not there - C:\Tools\Mk5\src\phone-setup-ops.ps1"
        );
        assert_eq!(
            line(Op::Pair, Answer::failed("ended", "exit 64")).unwrap(),
            r"pair: ended - the helper gave no answer - C:\Tools\Mk5\src\phone-setup-ops.ps1 - exit 64"
        );
        // the helper logs a `load` itself; an answer, good or no, is not ours to log
        assert!(line(Op::Read, Answer::failed("load", "x")).is_none());
        assert!(line(Op::Read, Answer::failed("refused", "x")).is_none());
        assert!(line(Op::Read, Answer::good(json!({}))).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn ops_exit_3_is_load() {
        let a = exec(shell("exit 3"), "{}", &AtomicBool::new(false), false).unwrap();
        assert_eq!(a.code.as_deref(), Some("load"));
    }

    #[test]
    fn ops_spawn_error_is_spawn() {
        let a = exec(
            Command::new("chatq-no-such-program-0"),
            "{}",
            &AtomicBool::new(false),
            false,
        )
        .unwrap();
        assert_eq!(a.code.as_deref(), Some("spawn"));
    }

    #[cfg(windows)]
    #[test]
    fn ops_kill_stops_a_running_helper() {
        let kill = AtomicBool::new(true);
        assert!(exec(shell("ping -n 20 127.0.0.1 >nul"), "{}", &kill, false).is_none());
    }

    /// A process that runs for about half a minute and writes nothing.
    #[cfg(windows)]
    fn sleeper() -> std::process::Child {
        Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    /// Whether `child` ended within `within` (it is reaped when it did).
    #[cfg(windows)]
    fn ended(child: &mut std::process::Child, within: Duration) -> bool {
        let at = Clock::now();
        while at.elapsed() < within {
            if child.try_wait().unwrap().is_some() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    /// D12: a helper in the job ends when the job's handle is closed, one
    /// that is not in it (a pairing, a save) goes on.
    #[cfg(windows)]
    #[test]
    fn a_helper_in_the_job_ends_with_it_and_one_outside_goes_on() {
        let job = KillJob::new().expect("a job");
        let mut inside = sleeper();
        let mut outside = sleeper();
        assert!(job.assign(&inside), "the child joins the job");
        assert!(!ended(&mut inside, Duration::from_millis(300)), "alive");
        drop(job);
        assert!(
            ended(&mut inside, Duration::from_secs(5)),
            "the job's close ended the helper in it"
        );
        assert!(
            outside.try_wait().unwrap().is_none(),
            "the one outside the job goes on"
        );
        let _ = outside.kill();
        let _ = outside.wait();
    }

    /// What the helper started is in the job too, so it ends with it.
    #[cfg(windows)]
    #[test]
    fn what_a_helper_in_the_job_started_ends_with_it() {
        let job = KillJob::new().expect("a job");
        // cmd runs ping as its child and waits for it
        let mut parent = Command::new("cmd")
            .args(["/C", "ping -n 30 127.0.0.1 >nul"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        assert!(job.assign(&parent));
        std::thread::sleep(Duration::from_millis(500));
        drop(job);
        assert!(ended(&mut parent, Duration::from_secs(5)));
    }

    /// `exec` for an op a close stops runs and answers as before; its helper
    /// is in the window's job, which only the process's end closes, so what
    /// is checked here is that the answer comes and the job is the one
    /// kept (the same on every call).
    #[cfg(windows)]
    #[test]
    fn ops_runner_in_the_window_job_still_answers() {
        let a = exec(
            shell(r#"echo {"ok":true,"x":2}"#),
            "{}",
            &AtomicBool::new(false),
            true,
        )
        .unwrap();
        assert_eq!(a.body["x"], 2);
        let (j1, j2) = (KillJob::window().unwrap(), KillJob::window().unwrap());
        assert!(std::ptr::eq(j1, j2));
    }

    #[test]
    fn fake_ops_answer_from_files_in_order_and_log_masked_calls() {
        let d = scratch("fake");
        std::fs::write(d.join("test.json"), r#"{"ok":true,"sent":true}"#).unwrap();
        std::fs::write(d.join("test-2.json"), r#"{"ok":false,"code":"not-sent"}"#).unwrap();
        let b = Backend::Fake(Fake::new(&d));
        let (tx, rx) = channel();
        for _ in 0..2 {
            let tx = tx.clone();
            start(
                &b,
                Op::Test,
                &Input(
                    json!({"op":"test","key":"abcdef","form":{"topic":"t0pic","token":"","command":"run it"},"was":{"command":"old"}}),
                ),
                move |a| tx.send(a).unwrap(),
            );
            // one at a time, so the numbering is the order
            std::thread::sleep(Duration::from_millis(150));
        }
        let first = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(first.ok);
        assert_eq!(second.code.as_deref(), Some("not-sent"));
        let log = std::fs::read_to_string(d.join("calls.jsonl")).unwrap();
        assert_eq!(log.lines().count(), 2);
        for secret in ["abcdef", "t0pic", "run it", "old"] {
            assert!(!log.contains(secret), "{secret} leaked into calls.jsonl");
        }
        assert!(log.contains("<filled>"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn fake_ops_wait_their_delay_and_a_kill_answers_nothing() {
        let d = scratch("delay");
        std::fs::write(d.join("read.json"), r#"{"ok":true,"delayMs":3000}"#).unwrap();
        let b = Backend::Fake(Fake::new(&d));
        let (tx, rx) = channel();
        let h = start(&b, Op::Read, &Input(json!({"op":"read"})), move |a| {
            tx.send(a).unwrap()
        });
        std::thread::sleep(Duration::from_millis(100));
        h.kill();
        assert!(
            *h.done.0.lock().unwrap(),
            "kill returns once the op's thread has ended"
        );
        assert!(rx.recv_timeout(Duration::from_millis(800)).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn fake_without_a_file_is_ended() {
        let d = scratch("nofile");
        let a = Fake::new(&d)
            .answer(Op::Pair, &json!({"op":"pair"}), &AtomicBool::new(false))
            .unwrap();
        assert_eq!(a.code.as_deref(), Some("ended"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn mask_hides_only_the_secrets() {
        let m = mask(
            &json!({"key":"k","hasKey":true,"form":{"topic":"x","server":"https://a"},"list":[{"token":"t"}]}),
        );
        assert_eq!(m["key"], "<filled>");
        assert_eq!(m["hasKey"], true);
        assert_eq!(m["form"]["topic"], "<filled>");
        assert_eq!(m["form"]["server"], "https://a");
        assert_eq!(m["list"][0]["token"], "<filled>");
    }

    #[test]
    fn native_sketch_reads_the_non_secret_fields_with_the_defaults() {
        let root = scratch("sketch");
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        // no config: no sketch
        assert!(native_sketch(data.to_str().unwrap()).is_none());
        std::fs::write(
            data.join("config.json"),
            r#"{"quietMinutes":0,"liveAlerts":false,"join":{"device":"aaaa1111","deviceName":"Pixel 8","apiKey":{"value":"SECRET"}},"reply":{"on":true,"listen":"always","tunnel":"x"},"ntfy":{"server":"https://ntfy.sh/"},"commandLinks":true,"usage":{"at":[80,95]}}"#,
        )
        .unwrap();
        let w = native_sketch(data.to_str().unwrap()).unwrap();
        assert!(w.has_key && !w.has_topic);
        assert_eq!(
            (w.device.as_str(), w.device_name.as_str()),
            ("aaaa1111", "Pixel 8")
        );
        assert_eq!(w.quiet, "0");
        assert!(!w.live && w.toast && w.compose && w.full && w.ask);
        assert!(w.reply_on && !w.reply_fresh && w.listen);
        assert_eq!(w.server, "https://ntfy.sh");
        assert!(w.command_links);
        assert_eq!(w.usage_at, "80, 95");
        // on unless the file says otherwise
        assert!(w.permit_chats);
        std::fs::write(data.join("config.json"), r#"{"permit":{"chats":false}}"#).unwrap();
        assert!(!native_sketch(data.to_str().unwrap()).unwrap().permit_chats);
        // a bad value reads 90, as PowerShell reads it
        std::fs::write(
            data.join("config.json"),
            r#"{"usage":{"at":[100, 5, 5, 5]}}"#,
        )
        .unwrap();
        assert_eq!(
            native_sketch(data.to_str().unwrap()).unwrap().usage_at,
            "90"
        );
        std::fs::write(data.join("config.json"), r#"{"usage":{"at":"95, 60"}}"#).unwrap();
        assert_eq!(
            native_sketch(data.to_str().unwrap()).unwrap().usage_at,
            "60, 95"
        );
        // no tasks block: VS Code tasks' alerts on, 30 s
        assert!(w.tasks);
        assert_eq!(w.task_min, "30");
        assert_eq!((w.from.as_str(), w.to.as_str()), ("00:00", "07:00"));
        assert_eq!(w.urgent, vec!["failed".to_string()]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn native_sketch_reads_the_task_alerts_as_powershell_does() {
        let root = scratch("sketch-tasks");
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        for (tasks, on, min) in [
            (r#"{"alerts":false,"minSeconds":90}"#, false, "90"),
            (r#"{"minSeconds":"0"}"#, true, "0"),
            (r#"{"alerts":true,"minSeconds":86400}"#, true, "86400"),
            (r#"{"alerts":"no","minSeconds":86401}"#, true, "30"),
            (r#"{"minSeconds":-1}"#, true, "30"),
            (r#"{"minSeconds":"x"}"#, true, "30"),
            (r#"{"minSeconds":1.5}"#, true, "30"),
            (r#"{"minSeconds":"123456"}"#, true, "30"),
            (r#"{}"#, true, "30"),
        ] {
            std::fs::write(
                data.join("config.json"),
                format!(r#"{{"quietMinutes":5,"tasks":{tasks}}}"#),
            )
            .unwrap();
            let w = native_sketch(data.to_str().unwrap()).unwrap();
            assert_eq!((w.tasks, w.task_min.as_str()), (on, min), "{tasks}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn poll_of_nothing_is_empty() {
        let root = scratch("poll");
        let data = root.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let now = parse_instant("2026-10-15T09:00:00Z").unwrap();
        let p = poll(data.to_str().unwrap(), now);
        assert_eq!(p, Poll::default());
        let _ = std::fs::remove_dir_all(&root);
    }
}
