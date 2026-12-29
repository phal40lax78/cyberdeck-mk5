//! A chat Claude Code never lists, whose open no VS Code window took: the
//! answer channel data/open-answer/<request id>.json, the per-chat guard
//! data/open-console/<id>.json, and `claude --resume` in a console of the
//! overlay's own. Windows only; elsewhere the chip says what it said before.
//! Windows sweep the claims (10 min); the overlay removes only its own, after
//! a launch that failed.
//!
//! The window's half is extension/extension.js (the same contract, "answer
//! channel v1"): a window claims an open request it takes by linking a file
//! of its own name into place, and the overlay does the same just before it
//! starts a console, so exactly one of them ever starts the chat. No
//! PowerShell twin: [crate::chip]'s exit codes 22 and 23 are native alone.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant as Mono, SystemTime};

use chatq_core::clifind;
use chatq_core::json::get;
use chatq_core::runenv::{self, Cli};
use chatq_core::time::{Flavour, Instant, Zone, stamp_in};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde_json::{Value, json};

use crate::tabs::{self, HostFilesCache};
use crate::types::Seams;

/// How long a window has to answer the open request after `code -n`.
pub const ANSWER_WAIT: Duration = Duration::from_secs(10);
/// With no `code` only a window already open can answer, and it polls
/// within about 2 s (fs.watch, plus watchFile at 2000 ms).
pub const NO_CODE_WAIT: Duration = Duration::from_secs(3);
/// How long a window has to claim a new-chat request after `code -n`: a cold
/// start, the extension's activation and its `startupOpen` pause can take more
/// than [ANSWER_WAIT]. Under the extension's `newMaxAge` (45 s).
pub const NEW_WAIT: Duration = Duration::from_secs(30);
/// After a window claimed a new-chat request, how long it has to rewrite the
/// answer to `opened` or `failed`: two tries, the tab settle and the recount.
pub const NEW_OPEN_WAIT: Duration = Duration::from_secs(12);
/// How often the answer is looked for.
const POLL: Duration = Duration::from_millis(100);
/// A claim or a temp file older than this is no one's any more.
const SWEEP_AGE: Duration = Duration::from_secs(10 * 60);
/// A guard whose child is not known yet: a launch in progress.
const LAUNCHING: Duration = Duration::from_secs(60);
/// A guard whose child is alive holds this long, the gap before its claude
/// has written sessions/<pid>.json; after that the registry speaks.
const CONSOLE_GAP: Duration = Duration::from_secs(2 * 60);

// ---------------------------------------------------------------- claims

/// data/open-answer/<id>.json.
pub fn answer_file(data: &Path, id: &str) -> PathBuf {
    data.join("open-answer").join(format!("{id}.json"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    Window,
    Overlay,
    /// a file that is there but does not read: whoever holds it, it is held
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub by: By,
    pub pid: Option<u32>,
}

impl Answer {
    /// Who holds the claim, in a log line: ASCII only.
    pub fn who(&self) -> String {
        match (self.by, self.pid) {
            (By::Window, Some(p)) => format!("window {p}"),
            (By::Window, None) => "a window".into(),
            (By::Overlay, _) => "the overlay".into(),
            (By::Unknown, _) => "a file that does not read".into(),
        }
    }
}

fn parse_answer(bytes: &[u8]) -> Answer {
    let mut b = bytes;
    while let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        b = rest;
    }
    let unknown = Answer {
        by: By::Unknown,
        pid: None,
    };
    let Ok(v) = serde_json::from_slice::<Value>(b) else {
        return unknown;
    };
    let by = match get(Some(&v), "by").and_then(Value::as_str) {
        Some("window") => By::Window,
        Some("overlay") => By::Overlay,
        _ => return unknown,
    };
    let pid = get(Some(&v), "pid")
        .and_then(Value::as_u64)
        .and_then(|p| u32::try_from(p).ok());
    Answer { by, pid }
}

/// Who holds the request: None only where there is no claim. A claim that
/// will not read is [By::Unknown], never None: a reader that cannot tell who
/// holds a request behaves as if someone does.
pub fn read_answer(data: &Path, id: &str) -> Option<Answer> {
    match fs::read(answer_file(data, id)) {
        Ok(b) => Some(parse_answer(&b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(_) => Some(Answer {
            by: By::Unknown,
            pid: None,
        }),
    }
}

/// The claim, looked for once and then every [POLL] until `wait` is up; a
/// zero wait looks once.
pub fn wait_answer(data: &Path, id: &str, wait: Duration) -> Option<Answer> {
    let end = Mono::now() + wait;
    loop {
        if let Some(a) = read_answer(data, id) {
            return Some(a);
        }
        let now = Mono::now();
        if now >= end {
            return None;
        }
        std::thread::sleep(POLL.min(end - now));
    }
}

/// `error N` of an OS error, else its kind: never the localized message.
fn io_text(e: &io::Error) -> String {
    e.raw_os_error()
        .map_or_else(|| format!("{:?}", e.kind()), |n| format!("error {n}"))
}

/// The writer of the contract, the same one the window has: the whole body to
/// `<name>.<pid>.tmp`, hard-linked to `f` (atomic, and refused where `f` is
/// there), the tmp removed; where a link cannot be made, an exclusive
/// create. Ok(true) is written, Ok(false) is `f` already there.
fn excl_write(f: &Path, body: &str) -> io::Result<bool> {
    let (Some(dir), Some(name)) = (f.parent(), f.file_name()) else {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    };
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(
        "{}.{}.tmp",
        name.to_string_lossy(),
        std::process::id()
    ));
    fs::write(&tmp, body)?;
    let linked = fs::hard_link(&tmp, f);
    let _ = fs::remove_file(&tmp);
    match linked {
        Ok(()) => return Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        Err(_) => {}
    }
    match fs::OpenOptions::new().write(true).create_new(true).open(f) {
        Ok(mut h) => {
            if let Err(e) = h.write_all(body.as_bytes()) {
                drop(h);
                let _ = fs::remove_file(f);
                return Err(e);
            }
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

/// Removes the `.json` and `.tmp` files of `dir` older than [SWEEP_AGE].
fn sweep(dir: &Path) {
    let Ok(list) = fs::read_dir(dir) else { return };
    for ent in list.flatten() {
        let path = ent.path();
        let ours = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json") || e.eq_ignore_ascii_case("tmp"));
        let old = ent
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| SystemTime::now().duration_since(m).ok())
            .is_some_and(|age| age > SWEEP_AGE);
        if ours && old {
            let _ = fs::remove_file(&path);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Claim {
    /// someone holds the request already
    Taken(Answer),
    Io(String),
}

/// The overlay's claim on request `id` of chat `sid`, just before it starts
/// a console. The claims older than [SWEEP_AGE] are swept first.
pub fn claim(data: &Path, id: &str, sid: &str, pid: u32, now: Instant) -> Result<(), Claim> {
    sweep(&data.join("open-answer"));
    let body = json!({
        "v": 1,
        "id": id,
        "sessionId": sid,
        "by": "overlay",
        "pid": pid,
        "what": "console",
        "at": stamp_in(now, Zone::Local),
    })
    .to_string();
    match excl_write(&answer_file(data, id), &body) {
        Ok(true) => Ok(()),
        // the file went between the link and the read: held, by no one we know
        Ok(false) => Err(Claim::Taken(read_answer(data, id).unwrap_or(Answer {
            by: By::Unknown,
            pid: None,
        }))),
        Err(e) => Err(Claim::Io(io_text(&e))),
    }
}

/// The overlay's word on a new-chat request (`kind:"newchat"`) no window took:
/// the same claim as [claim], with no `sessionId` and `what:"given-up"`. A
/// window that starts late finds it held and opens no tab. Taken(window) means
/// a window won the race just before: the caller follows its `what`.
pub fn give_up(data: &Path, id: &str, pid: u32, now: Instant) -> Result<(), Claim> {
    sweep(&data.join("open-answer"));
    let body = json!({
        "v": 1,
        "id": id,
        "by": "overlay",
        "pid": pid,
        "what": "given-up",
        "at": stamp_in(now, Zone::Local),
    })
    .to_string();
    match excl_write(&answer_file(data, id), &body) {
        Ok(true) => Ok(()),
        Ok(false) => Err(Claim::Taken(read_answer(data, id).unwrap_or(Answer {
            by: By::Unknown,
            pid: None,
        }))),
        Err(e) => Err(Claim::Io(io_text(&e))),
    }
}

/// The `what` of the answer file: `taken` at a window's claim, then `opened`
/// or `failed` once it has tried the tab (the window rewrites the file in
/// place). None where there is no file, it does not read, or it has no `what`.
pub fn what_of(data: &Path, id: &str) -> Option<String> {
    let bytes = fs::read(answer_file(data, id)).ok()?;
    let mut b = bytes.as_slice();
    while let Some(rest) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        b = rest;
    }
    let v = serde_json::from_slice::<Value>(b).ok()?;
    get(Some(&v), "what")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// After a window's claim: its `what` once it is no longer `taken`, looked for
/// every [POLL] until `wait` is up. None is a `what` that never changed (or a
/// file that never read), which the caller counts as no tab.
pub fn wait_opened(data: &Path, id: &str, wait: Duration) -> Option<String> {
    let end = Mono::now() + wait;
    loop {
        match what_of(data, id) {
            Some(w) if w != "taken" => return Some(w),
            _ => {}
        }
        let now = Mono::now();
        if now >= end {
            return None;
        }
        std::thread::sleep(POLL.min(end - now));
    }
}

/// The overlay's own claim, given back after a launch that failed so that a
/// later window can still offer.
pub fn unclaim(data: &Path, id: &str) {
    let _ = fs::remove_file(answer_file(data, id));
}

// ----------------------------------------------------------------- guard

fn guard_file(data: &Path, sid: &str) -> PathBuf {
    data.join("open-console")
        .join(format!("{}.json", sid.to_ascii_lowercase()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Guard {
    /// taken: the caller starts the console
    Mine,
    /// another click's console runs it, or is starting: its pid, if known yet
    Held(Option<u32>),
    Io(String),
}

fn guard_body(sid: &str, overlay: u32, child: Option<u32>, now: Instant) -> String {
    json!({
        "v": 1,
        "sessionId": sid,
        "overlay": overlay,
        "child": child,
        "at": stamp_in(now, Zone::Local),
    })
    .to_string()
}

/// Whether the guard `f` still holds: the child, if there is one, and
/// whether it does.
fn held(f: &Path, now: Instant, alive: &dyn Fn(u32) -> bool) -> Option<Option<u32>> {
    let age = |at: DateTime<Utc>| (now - at).to_std().unwrap_or(Duration::ZERO);
    let read: Option<(Option<u32>, DateTime<Utc>)> = fs::read(f).ok().and_then(|b| {
        let v: Value = serde_json::from_slice(&b).ok()?;
        let at = DateTime::parse_from_rfc3339(get(Some(&v), "at")?.as_str()?).ok()?;
        let child = get(Some(&v), "child")
            .and_then(Value::as_u64)
            .and_then(|c| u32::try_from(c).ok());
        Some((child, at.with_timezone(&Utc)))
    });
    match read {
        Some((None, at)) => (age(at) < LAUNCHING).then_some(None),
        Some((Some(c), at)) => (alive(c) && age(at) < CONSOLE_GAP).then_some(Some(c)),
        // a file that does not read is held for as long as a launch takes,
        // by when it was written
        None => {
            let at = fs::metadata(f).and_then(|m| m.modified()).ok()?;
            (age(DateTime::<Utc>::from(at)) < LAUNCHING).then_some(None)
        }
    }
}

/// Takes the guard of chat `sid`: two clicks can never start two consoles
/// while the first console's claude has not yet written its
/// sessions/<pid>.json. A guard that no longer holds is removed and taken
/// again, once.
pub fn guard(
    data: &Path,
    sid: &str,
    overlay_pid: u32,
    now: Instant,
    alive: &dyn Fn(u32) -> bool,
) -> Guard {
    let f = guard_file(data, sid);
    let body = guard_body(sid, overlay_pid, None, now);
    for round in 0..2 {
        match excl_write(&f, &body) {
            Ok(true) => return Guard::Mine,
            Ok(false) => {}
            Err(e) => return Guard::Io(io_text(&e)),
        }
        match held(&f, now, alive) {
            Some(child) => return Guard::Held(child),
            // the second look found the file there again: another click
            // took it between the two
            None if round == 1 => return Guard::Held(None),
            None => {
                let _ = fs::remove_file(&f);
            }
        }
    }
    Guard::Held(None)
}

/// The guard with its child's pid, once the launch gave one: the whole file
/// replaced, tmp then rename.
pub fn guard_child(data: &Path, sid: &str, overlay_pid: u32, child: u32, now: Instant) {
    let f = guard_file(data, sid);
    let tmp = f.with_extension(format!("json.{}.tmp", std::process::id()));
    let body = guard_body(sid, overlay_pid, Some(child), now);
    if fs::write(&tmp, body).is_err() || fs::rename(&tmp, &f).is_err() {
        let _ = fs::remove_file(&tmp);
    }
}

pub fn unguard(data: &Path, sid: &str) {
    let _ = fs::remove_file(guard_file(data, sid));
}

// --------------------------------------------------------------- windows

/// What the windows on a chat's folder say of themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    /// none known by data/open-tabs
    None,
    /// every one on it answers the channel
    Answers,
    /// one that does not (an older extension, or one still starting): its
    /// host's pid
    Silent(u32),
}

/// The windows data/open-tabs names on `cwd`. A host file whose `folders`
/// holds the folder counts; one without `answers` of 1 or more is
/// [Folder::Silent], and that comes first, so an old window beside a new one
/// still bars a console.
pub fn folder_windows(data: &Path, cwd: &str, seams: &Seams, wall_now: NaiveDateTime) -> Folder {
    let read = tabs::read_host_files(
        &data.join("open-tabs"),
        &mut HostFilesCache::default(),
        wall_now,
        Flavour::Desktop,
        Zone::Local,
        seams,
    );
    let key = tabs::folder_key(cwd);
    let mut answers = false;
    for h in &read.files {
        let on = matches!(get(Some(&h.data), "folders"), Some(Value::Array(a))
            if a.iter().any(|f| f.as_str().is_some_and(|f| tabs::folder_key(f) == key)));
        if !on {
            continue;
        }
        let says = get(Some(&h.data), "answers")
            .and_then(Value::as_f64)
            .is_some_and(|n| n >= 1.0);
        if !says {
            return Folder::Silent(h.host_pid);
        }
        answers = true;
    }
    if answers {
        Folder::Answers
    } else {
        Folder::None
    }
}

// --------------------------------------------------------------- console

/// What a console is started for.
pub struct Launch<'a> {
    pub sid: &'a str,
    pub cwd: &'a str,
    pub title: &'a str,
    /// the Claude home the chat lives in; empty for the default
    pub config_dir: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Started {
    /// the console's process, and where its claude came from
    Pid(u32, &'static str),
    NoClaude,
    Failed(String),
}

/// The claude a console runs: chatq's own pick, so it is the CLI that made
/// the chat. A `CHATQ_CLAUDE` override and a `.exe` are kept as they are; an
/// npm `.cmd` shim gives way to Claude Code's own `claude.exe`, then an
/// editor extension's, which start with no `cmd.exe` to quote for.
pub fn pick_claude(env: &clifind::Env) -> Option<(String, &'static str)> {
    let p = clifind::exe_pick("claude", env)?;
    if p.from == "CHATQ_CLAUDE" || p.path.to_ascii_lowercase().ends_with(".exe") {
        return Some((p.path, p.from));
    }
    let local = [
        env.home.join(".local").join("bin").join("claude.exe"),
        env.claude_home.join("local").join("claude.exe"),
    ];
    if let Some(l) = local.iter().find(|l| l.is_file()) {
        return Some((l.to_string_lossy().into_owned(), "local"));
    }
    if let Some(b) = clifind::bundled("claude", env) {
        return Some((b.to_string_lossy().into_owned(), "bundled"));
    }
    Some((p.path, p.from))
}

/// The command line of the console's process. An `.exe` is started as it is;
/// a shim through `cmd.exe /s /c`, whose quoting a `"` or a `%` in the path
/// would break, so such a path is refused. `/v:off` keeps a `!` in the path
/// literal.
pub fn console_line(exe: &str, sid: &str, comspec: &str) -> Result<String, &'static str> {
    if !sid.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err("session id");
    }
    if exe.to_ascii_lowercase().ends_with(".exe") {
        return Ok(crate::sys::spawn::command_line(
            exe,
            &["--resume".into(), sid.into()],
        ));
    }
    if exe.contains(['"', '%']) {
        return Err("shim path");
    }
    Ok(format!(
        "\"{comspec}\" /d /v:off /s /c \"\"{exe}\" --resume {sid}\""
    ))
}

/// The environment block of the console's claude, UTF-16, as a chatq run
/// has it: `parent` without [runenv::ENV_DROP] (the Claude Code session this
/// overlay may run inside, the API keys), `CLAUDE_CONFIG_DIR` set to the
/// chat's home, sorted as .NET sorts it, each entry NUL-ended and a NUL
/// after the last.
pub fn env_block(parent: &[(String, String)], config_dir: &str) -> Vec<u16> {
    let delta = if config_dir.is_empty() {
        Vec::new()
    } else {
        runenv::probe_delta(Cli::Claude, Some(config_dir))
    };
    // a console of Windows' own, whatever system a test runs on
    let sys = runenv::System::Windows;
    let env = runenv::child_env(parent, &delta, Flavour::Desktop, sys);
    let mut out: Vec<u16> = Vec::new();
    for e in runenv::block(&env, Flavour::Desktop, sys) {
        out.extend(e.encode_utf16());
        out.push(0);
    }
    if out.is_empty() {
        out.push(0);
    }
    out.push(0);
    out
}

/// `claude --resume <id>` in a console window of its own, in the chat's folder.
#[cfg(windows)]
pub fn console(l: &Launch<'_>) -> Started {
    use crate::paths;
    let home = if l.config_dir.is_empty() {
        paths::claude_home()
    } else {
        PathBuf::from(l.config_dir)
    };
    let env = clifind::Env::process(&paths::user_home(), &home);
    let Some((exe, from)) = pick_claude(&env) else {
        return Started::NoClaude;
    };
    let comspec =
        std::env::var("ComSpec").unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".into());
    let line = match console_line(&exe, l.sid, &comspec) {
        Ok(line) => line,
        Err(e) => return Started::Failed(e.into()),
    };
    // vars() would panic on a variable that is not Unicode, with the request
    // written already
    let parent: Vec<(String, String)> = std::env::vars_os()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.to_string_lossy().into_owned(),
            )
        })
        .collect();
    let title = if l.title.is_empty() {
        l.sid.get(..8).unwrap_or(l.sid).to_string()
    } else {
        crate::words::format_title(l.title, 30)
    };
    match os::create(
        &line,
        &env_block(&parent, l.config_dir),
        l.cwd,
        &format!("Claude: {title}"),
    ) {
        Ok(pid) => {
            // the launch comes about 10 s after the click, so the overlay may
            // no longer hold the foreground right; the console window is
            // conhost's or Windows Terminal's, not the process's own
            let _ = crate::sys::front::allow_set_foreground(pid);
            Started::Pid(pid, from)
        }
        Err(n) => Started::Failed(format!("error {n}")),
    }
}

#[cfg(not(windows))]
pub fn console(_l: &Launch<'_>) -> Started {
    Started::Failed("not on Windows".into())
}

/// The one `CreateProcessW`, which the crate's `deny(unsafe_code)` is let
/// past for here alone.
#[cfg(windows)]
#[allow(unsafe_code)]
mod os {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_CONSOLE, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
        PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTF_USESHOWWINDOW, STARTUPINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, PWSTR};

    const ERROR_ACCESS_DENIED: i32 = 5;

    /// The process's pid, or the Windows error. A job of the overlay's that
    /// allows no breakaway refuses the first try with access denied: it is
    /// made again inside the job, as chatqd's launch does - a kill-on-close
    /// job of the overlay's must not end the user's claude, but a console
    /// that did not start is worse.
    pub fn create(line: &str, env: &[u16], cwd: &str, title: &str) -> Result<u32, i32> {
        let flags = CREATE_NEW_CONSOLE | CREATE_UNICODE_ENVIRONMENT;
        match start(line, env, cwd, title, flags | CREATE_BREAKAWAY_FROM_JOB) {
            Err(ERROR_ACCESS_DENIED) => start(line, env, cwd, title, flags),
            r => r,
        }
    }

    fn start(
        line: &str,
        env: &[u16],
        cwd: &str,
        title: &str,
        flags: PROCESS_CREATION_FLAGS,
    ) -> Result<u32, i32> {
        let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
        let mut title: Vec<u16> = title.encode_utf16().chain([0]).collect();
        let cwd = HSTRING::from(cwd);
        // No STARTF_USESTDHANDLES: claude takes its new console's own
        // handles, where std::process::Command would always hand it the
        // overlay's NUL ones.
        let si = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            dwFlags: STARTF_USESHOWWINDOW,
            wShowWindow: SW_SHOWNORMAL.0 as u16,
            lpTitle: PWSTR(title.as_mut_ptr()),
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        // SAFETY: line and title are mutable NUL-terminated buffers, env a
        // UTF-16 block ending in two NULs, cwd a NUL-terminated string, all
        // outliving the call; pi is a valid out pointer. No handle is
        // inherited.
        unsafe {
            CreateProcessW(
                PCWSTR::null(),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                flags,
                Some(env.as_ptr().cast()),
                &cwd,
                &si,
                &mut pi,
            )
        }
        .map_err(|e| e.code().0 & 0xFFFF)?;
        // SAFETY: both handles came from CreateProcessW and are closed once.
        unsafe {
            let _ = CloseHandle(pi.hThread);
            let _ = CloseHandle(pi.hProcess);
        }
        Ok(pi.dwProcessId)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::live::types::Proc;
    use std::ffi::OsString;
    use std::fs::File;

    /// A scratch folder beside the test binary, under the target dir.
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("tmp")
            .join(format!("resume-{name}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    const ID: &str = "11111111-2222-4333-8444-555555555555";
    const SID: &str = "AAAAAAAA-0000-4000-8000-000000000001";

    fn old(f: &Path, mins: u64) {
        let t = SystemTime::now() - Duration::from_secs(mins * 60);
        File::options()
            .write(true)
            .open(f)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    #[test]
    fn a_claim_is_exclusive_and_says_who_holds_it() {
        let d = scratch("claim");
        let now = chrono::Utc::now();
        assert_eq!(read_answer(&d, ID), None);
        assert_eq!(claim(&d, ID, SID, 77, now), Ok(()));
        let text = fs::read_to_string(answer_file(&d, ID)).unwrap();
        assert!(
            text.starts_with(&format!(
                "{{\"v\":1,\"id\":\"{ID}\",\"sessionId\":\"{SID}\",\"by\":\"overlay\",\"pid\":77,\"what\":\"console\",\"at\":\""
            )),
            "{text}"
        );
        let want = Answer {
            by: By::Overlay,
            pid: Some(77),
        };
        assert_eq!(read_answer(&d, ID), Some(want.clone()));
        assert_eq!(claim(&d, ID, SID, 88, now), Err(Claim::Taken(want)));
        // the tmp files are gone
        let left: Vec<_> = fs::read_dir(d.join("open-answer"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left, [OsString::from(format!("{ID}.json"))]);
    }

    #[test]
    fn a_windows_claim_blocks_the_overlay() {
        let d = scratch("window");
        fs::create_dir_all(d.join("open-answer")).unwrap();
        fs::write(
            answer_file(&d, ID),
            format!(
                "{{\"v\":1,\"id\":\"{ID}\",\"sessionId\":\"{SID}\",\"by\":\"window\",\"pid\":4100,\"what\":\"taken\",\"at\":\"x\"}}"
            ),
        )
        .unwrap();
        let got = claim(&d, ID, SID, 1, chrono::Utc::now());
        let Err(Claim::Taken(a)) = got else {
            panic!("{got:?}")
        };
        assert_eq!(a.who(), "window 4100");
        assert!(a.who().is_ascii());
    }

    #[test]
    fn a_claim_that_does_not_read_is_held_by_unknown() {
        let d = scratch("garbage");
        fs::create_dir_all(d.join("open-answer")).unwrap();
        for body in ["", "{not json", "[]", "{\"by\":\"someone\"}", "{\"by\":3}"] {
            fs::write(answer_file(&d, ID), body).unwrap();
            let a = read_answer(&d, ID).unwrap();
            assert_eq!(a.by, By::Unknown, "{body:?}");
            assert_eq!(a.who(), "a file that does not read");
            assert!(matches!(
                claim(&d, ID, SID, 1, chrono::Utc::now()),
                Err(Claim::Taken(_))
            ));
        }
        // a BOM is skipped, as the window's own readers skip it
        fs::write(
            answer_file(&d, ID),
            b"\xEF\xBB\xBF{\"by\":\"window\",\"pid\":5}",
        )
        .unwrap();
        assert_eq!(read_answer(&d, ID).unwrap().pid, Some(5));
    }

    #[test]
    fn give_up_is_a_claim_with_no_session_and_loses_to_a_window() {
        let d = scratch("giveup");
        let now = chrono::Utc::now();
        assert_eq!(give_up(&d, ID, 77, now), Ok(()));
        let text = fs::read_to_string(answer_file(&d, ID)).unwrap();
        assert!(
            text.starts_with(&format!(
                "{{\"v\":1,\"id\":\"{ID}\",\"by\":\"overlay\",\"pid\":77,\"what\":\"given-up\",\"at\":\""
            )),
            "{text}"
        );
        assert!(!text.contains("sessionId"), "{text}");
        assert_eq!(what_of(&d, ID).as_deref(), Some("given-up"));
        // a window that starts late finds it held; the overlay's is held too
        assert!(matches!(
            give_up(&d, ID, 88, now),
            Err(Claim::Taken(Answer {
                by: By::Overlay,
                ..
            }))
        ));

        // a window's claim that landed first: Taken by that window, untouched
        let id2 = "22222222-2222-4333-8444-555555555555";
        fs::write(
            answer_file(&d, id2),
            format!(
                "{{\"v\":1,\"id\":\"{id2}\",\"by\":\"window\",\"pid\":4100,\"what\":\"taken\",\"at\":\"x\"}}"
            ),
        )
        .unwrap();
        let got = give_up(&d, id2, 1, now);
        let Err(Claim::Taken(a)) = got else {
            panic!("{got:?}")
        };
        assert_eq!(a.who(), "window 4100");
        assert_eq!(what_of(&d, id2).as_deref(), Some("taken"));
    }

    #[test]
    fn what_of_reads_the_word_a_window_rewrites() {
        let d = scratch("whatof");
        assert_eq!(what_of(&d, ID), None);
        fs::create_dir_all(d.join("open-answer")).unwrap();
        let put = |b: &[u8]| fs::write(answer_file(&d, ID), b).unwrap();
        put(br#"{"v":1,"id":"x","by":"window","pid":5,"what":"taken","at":"x"}"#);
        assert_eq!(what_of(&d, ID).as_deref(), Some("taken"));
        // the window's in-place rewrite, with a BOM as its writer may add
        put(b"\xEF\xBB\xBF{\"v\":1,\"by\":\"window\",\"pid\":5,\"what\":\"opened\"}");
        assert_eq!(what_of(&d, ID).as_deref(), Some("opened"));
        put(br#"{"by":"window","what":"failed"}"#);
        assert_eq!(what_of(&d, ID).as_deref(), Some("failed"));
        for body in [
            &b""[..],
            b"{not json",
            b"[]",
            br#"{"by":"window"}"#,
            br#"{"what":3}"#,
        ] {
            put(body);
            assert_eq!(what_of(&d, ID), None, "{body:?}");
        }
    }

    #[test]
    fn the_new_chat_waits_leave_the_extension_its_room() {
        // newMaxAge is 45 s in extension.js: the claim wait stays under it, and
        // the open wait is long enough for two tries, the settle and recount.
        assert_eq!(NEW_WAIT, Duration::from_secs(30));
        assert_eq!(NEW_OPEN_WAIT, Duration::from_secs(12));
        assert!(NEW_WAIT > ANSWER_WAIT);
    }

    #[test]
    fn unclaim_removes_the_file() {
        let d = scratch("unclaim");
        claim(&d, ID, SID, 1, chrono::Utc::now()).unwrap();
        unclaim(&d, ID);
        assert_eq!(read_answer(&d, ID), None);
        // none there is no harm
        unclaim(&d, ID);
    }

    #[test]
    fn the_sweep_removes_what_is_older_than_ten_minutes_and_keeps_the_rest() {
        let d = scratch("sweep");
        let dir = d.join("open-answer");
        fs::create_dir_all(&dir).unwrap();
        let put = |n: &str| {
            fs::write(dir.join(n), "{}").unwrap();
            dir.join(n)
        };
        let (a, b, c) = (put("old.json"), put("old.json.5.tmp"), put("young.json"));
        let keep = put("note.txt");
        old(&a, 11);
        old(&b, 11);
        old(&keep, 11);
        old(&c, 9);
        claim(&d, ID, SID, 1, chrono::Utc::now()).unwrap();
        assert!(!a.exists() && !b.exists());
        assert!(c.exists() && keep.exists() && answer_file(&d, ID).exists());
    }

    #[test]
    fn wait_answer_looks_once_for_a_zero_wait_and_sees_a_claim_that_comes() {
        let d = scratch("wait");
        let t = Mono::now();
        assert_eq!(wait_answer(&d, ID, Duration::ZERO), None);
        assert!(t.elapsed() < Duration::from_millis(500));
        let dd = d.clone();
        let h = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            claim(&dd, ID, SID, 9, chrono::Utc::now()).unwrap();
        });
        let t = Mono::now();
        let a = wait_answer(&d, ID, Duration::from_secs(20)).unwrap();
        assert_eq!(a.by, By::Overlay);
        assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
        h.join().unwrap();
        // a wait that runs out
        let t = Mono::now();
        assert_eq!(wait_answer(&d, "none", Duration::from_millis(300)), None);
        assert!(t.elapsed() >= Duration::from_millis(300));
    }

    fn dead(_: u32) -> bool {
        false
    }

    #[test]
    fn the_guard_holds_while_its_child_is_alive_and_young() {
        let d = scratch("guard-alive");
        let now = chrono::Utc::now();
        assert_eq!(guard(&d, SID, 1, now, &dead), Guard::Mine);
        // the file is named by the id in lower case
        assert!(
            d.join("open-console")
                .join(format!("{}.json", SID.to_lowercase()))
                .exists()
        );
        guard_child(&d, SID, 1, 4242, now);
        let text = fs::read_to_string(
            d.join("open-console")
                .join(format!("{}.json", SID.to_lowercase())),
        )
        .unwrap();
        assert!(text.contains("\"child\":4242"), "{text}");
        assert_eq!(
            guard(&d, SID, 2, now, &|p| p == 4242),
            Guard::Held(Some(4242))
        );
        // as the registry has not yet got it, a minute on it still holds
        let later = now + chrono::Duration::seconds(100);
        assert_eq!(
            guard(&d, SID, 2, later, &|p| p == 4242),
            Guard::Held(Some(4242))
        );
        // the child gone: taken again
        assert_eq!(guard(&d, SID, 2, now, &dead), Guard::Mine);
        // older than the gap: the registry speaks, so taken again
        guard_child(&d, SID, 2, 4242, now);
        let past = now + chrono::Duration::seconds(121);
        assert_eq!(guard(&d, SID, 3, past, &|p| p == 4242), Guard::Mine);
        // the taker's file has no child yet
        let text = fs::read_to_string(
            d.join("open-console")
                .join(format!("{}.json", SID.to_lowercase())),
        )
        .unwrap();
        assert!(text.contains("\"child\":null"), "{text}");
    }

    #[test]
    fn the_guard_holds_while_a_launch_is_in_progress() {
        let d = scratch("guard-launching");
        let now = chrono::Utc::now();
        assert_eq!(guard(&d, SID, 1, now, &dead), Guard::Mine);
        let soon = now + chrono::Duration::seconds(59);
        assert_eq!(guard(&d, SID, 2, soon, &dead), Guard::Held(None));
        let late = now + chrono::Duration::seconds(61);
        assert_eq!(guard(&d, SID, 2, late, &dead), Guard::Mine);
        unguard(&d, SID);
        assert_eq!(guard(&d, SID, 2, soon, &dead), Guard::Mine);
        unguard(&d, SID);
        unguard(&d, SID);
        assert!(
            !d.join("open-console")
                .join(format!("{}.json", SID.to_lowercase()))
                .exists()
        );
    }

    #[test]
    fn a_guard_that_does_not_read_holds_for_a_minute_by_its_mtime() {
        let d = scratch("guard-garbage");
        let f = d
            .join("open-console")
            .join(format!("{}.json", SID.to_lowercase()));
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, "{not json").unwrap();
        let now = chrono::Utc::now();
        assert_eq!(guard(&d, SID, 1, now, &dead), Guard::Held(None));
        old(&f, 2);
        assert_eq!(guard(&d, SID, 1, now, &dead), Guard::Mine);
    }

    fn table(pids: &[u32]) -> Seams {
        let rows: Vec<Proc> = pids
            .iter()
            .map(|p| Proc {
                pid: *p,
                ..Default::default()
            })
            .collect();
        let mut s = Seams::real();
        s.procs = Box::new(move || Some(rows.clone()));
        s
    }

    fn host(d: &Path, pid: u32, body: &str) {
        fs::create_dir_all(d.join("open-tabs")).unwrap();
        fs::write(d.join("open-tabs").join(format!("{pid}.json")), body).unwrap();
    }

    #[test]
    fn a_window_without_answers_bars_a_console_even_beside_one_that_has_them() {
        let d = scratch("folders");
        let wall = chrono::Utc::now().naive_utc();
        let cwd = r"C:\Work\Proj";
        assert_eq!(folder_windows(&d, cwd, &table(&[]), wall), Folder::None);
        host(
            &d,
            4100,
            r#"{"v":1,"pid":4100,"answers":1,"folders":["c:/work/proj/"]}"#,
        );
        let s = table(&[4100, 4200, 4300]);
        assert_eq!(folder_windows(&d, cwd, &s, wall), Folder::Answers);
        host(
            &d,
            4200,
            r#"{"v":1,"pid":4200,"folders":["C:\\WORK\\PROJ\\"]}"#,
        );
        assert_eq!(folder_windows(&d, cwd, &s, wall), Folder::Silent(4200));
        // another folder's window is no one's here
        host(
            &d,
            4300,
            r#"{"v":1,"pid":4300,"folders":["C:\\Elsewhere"]}"#,
        );
        fs::remove_file(d.join("open-tabs").join("4200.json")).unwrap();
        assert_eq!(folder_windows(&d, cwd, &s, wall), Folder::Answers);
        // a host that is gone is ignored
        assert_eq!(folder_windows(&d, cwd, &table(&[4300]), wall), Folder::None);
        // answers 0 is none
        host(
            &d,
            4100,
            r#"{"v":1,"pid":4100,"answers":0,"folders":["C:\\Work\\Proj"]}"#,
        );
        assert_eq!(folder_windows(&d, cwd, &s, wall), Folder::Silent(4100));
    }

    fn fake_env(root: &Path, windows: bool) -> clifind::Env {
        clifind::Env {
            chatq_claude: String::new(),
            chatq_codex: String::new(),
            chatq_antigravity: String::new(),
            chatq_copilotcli: String::new(),
            home: root.join("home"),
            claude_home: root.join("home").join(".claude"),
            path: root.join("npm").into_os_string(),
            pathext: ".COM;.EXE;.BAT;.CMD".into(),
            windows,
        }
    }

    #[test]
    fn a_shim_gives_way_to_a_real_exe_and_an_override_is_kept() {
        let d = scratch("pick");
        fs::create_dir_all(d.join("npm")).unwrap();
        let shim = d.join("npm").join("claude.cmd");
        fs::write(&shim, "@echo off").unwrap();
        let mut env = fake_env(&d, true);
        // nothing else: the shim itself
        assert_eq!(
            pick_claude(&env),
            Some((shim.to_string_lossy().into_owned(), "PATH"))
        );
        // an editor extension's copy
        let b = d
            .join("home")
            .join(".vscode")
            .join("extensions")
            .join("anthropic.claude-code-2.0.1-win32-x64")
            .join("resources")
            .join("native-binary");
        fs::create_dir_all(&b).unwrap();
        fs::write(b.join("claude.exe"), "").unwrap();
        assert_eq!(
            pick_claude(&env),
            Some((
                b.join("claude.exe").to_string_lossy().into_owned(),
                "bundled"
            ))
        );
        // then Claude Code's own
        let l = d.join("home").join(".local").join("bin");
        fs::create_dir_all(&l).unwrap();
        fs::write(l.join("claude.exe"), "").unwrap();
        assert_eq!(
            pick_claude(&env),
            Some((l.join("claude.exe").to_string_lossy().into_owned(), "local"))
        );
        // an override is honoured, shim or not
        env.chatq_claude = r"C:\tools\claude.cmd".into();
        assert_eq!(
            pick_claude(&env),
            Some((r"C:\tools\claude.cmd".to_string(), "CHATQ_CLAUDE"))
        );
        // an .exe on PATH is kept as it is
        let mut env = fake_env(&d, true);
        fs::remove_file(&shim).unwrap();
        fs::write(d.join("npm").join("claude.exe"), "").unwrap();
        assert_eq!(
            pick_claude(&env),
            Some((
                d.join("npm")
                    .join("claude.exe")
                    .to_string_lossy()
                    .into_owned(),
                "PATH"
            ))
        );
        env.path = OsString::new();
        env.home = d.join("nowhere");
        env.claude_home = d.join("nowhere").join(".claude");
        assert_eq!(pick_claude(&env), None);
    }

    #[test]
    fn the_console_line_quotes_an_exe_and_a_shim_and_refuses_what_it_cannot_quote() {
        assert_eq!(
            console_line(r"C:\a b\claude.exe", SID, "cmd.exe").unwrap(),
            format!("\"C:\\a b\\claude.exe\" --resume {SID}")
        );
        assert_eq!(
            console_line(r"C:\x\claude.CMD", SID, r"C:\Windows\System32\cmd.exe").unwrap(),
            format!(
                "\"C:\\Windows\\System32\\cmd.exe\" /d /v:off /s /c \"\"C:\\x\\claude.CMD\" --resume {SID}\""
            )
        );
        assert_eq!(
            console_line(r"C:\x\a%b\claude.cmd", SID, "cmd"),
            Err("shim path")
        );
        assert_eq!(
            console_line("C:\\x\\a\"b\\claude.cmd", SID, "cmd"),
            Err("shim path")
        );
        // an id that is no id never reaches a command line
        assert_eq!(
            console_line(r"C:\x\claude.exe", "a b", "cmd"),
            Err("session id")
        );
        assert_eq!(
            console_line(r"C:\x\claude.exe", "a\n", "cmd"),
            Err("session id")
        );
    }

    #[test]
    fn the_env_block_has_the_chats_home_and_none_of_the_sessions_variables() {
        let parent: Vec<(String, String)> = [
            ("Path", "C:\\bin"),
            ("CLAUDE_CODE_ENTRYPOINT", "sdk-cli"),
            ("ANTHROPIC_API_KEY", "k"),
            ("CLAUDECODE", "1"),
            ("CLAUDE_CODE_SSE_PORT", "9"),
            ("CLAUDE_CONFIG_DIR", "C:\\other"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        let b = env_block(&parent, r"C:\h\.claude");
        assert_eq!(&b[b.len() - 2..], [0, 0]);
        let text = String::from_utf16(&b[..b.len() - 1]).unwrap();
        let entries: Vec<&str> = text.split('\0').filter(|e| !e.is_empty()).collect();
        assert_eq!(
            entries,
            ["CLAUDE_CONFIG_DIR=C:\\h\\.claude", "Path=C:\\bin"]
        );
        // no home given: the parent's stays
        let b = env_block(&parent, "");
        let text = String::from_utf16(&b[..b.len() - 1]).unwrap();
        assert!(text.contains("CLAUDE_CONFIG_DIR=C:\\other\0"), "{text:?}");
        // nothing at all is still a block
        assert_eq!(env_block(&[], ""), [0, 0]);
    }

    #[cfg(not(windows))]
    #[test]
    fn off_windows_a_console_does_not_start() {
        let l = Launch {
            sid: SID,
            cwd: ".",
            title: "t",
            config_dir: "",
        };
        assert_eq!(console(&l), Started::Failed("not on Windows".into()));
    }
}
