//! Which watcher a launch starts, and how (SPEC 2.7, 4.2): the loader's
//! version, the engine decision's inputs and records (pending, last,
//! verified, the fuse), and the PowerShell watcher's launch command exactly
//! as [Get-ChatqWatcherLaunch](src/watcher.ps1) builds it.

use crate::fsx::{self, read_json, save_text};
use crate::json::{self, ieq};
use crate::paths::{Paths, SEP, join};
use crate::provider::Cli;
use crate::time::{Flavour, Instant, date_of, stamp_utc};
use base64::Engine as _;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The `bin/` folder name (SPEC 4.5), not the compiled triple: both Apple
/// slices of the universal binary say `universal-apple-darwin`.
#[cfg(windows)]
pub const TARGET: &str = "x86_64-pc-windows-msvc";
#[cfg(target_os = "macos")]
pub const TARGET: &str = "universal-apple-darwin";
#[cfg(not(any(windows, target_os = "macos")))]
pub const TARGET: &str = "unsupported";

/// The PowerShell the records (pending, last, verified, the fuse) are read
/// as, whoever reads them: [Get-ChatqWatcherEngine](src/watcher.ps1) runs
/// under either, chatqd under its own, and one decision must not turn on
/// which. chatqd and [Save-ChatqNativeFuse](src/watcher.ps1) write them as
/// strict JSON with no name given twice and no `__type`, which both
/// grammars read alike; neither grammar is the narrower (each takes text
/// the other refuses), so a hand-edited record may read differently.
/// Desktop is picked because its stamps are the ones the decision has
/// always read.
/// Deferred: DEFERRED.md "data/native records read as 5.1 reads them"
const RECORDS: Flavour = Flavour::Desktop;

#[cfg(windows)]
const EXE: &str = "chatqd.exe";
#[cfg(not(windows))]
const EXE: &str = "chatqd";

/// [extension/setup.js](extension/setup.js) `readVersion`:
/// `/^\$script:ChatVersion = '(\d+)\.(\d+)\.(\d+)'/m`, first match. `^` in a
/// JS multiline regex follows CR as well as LF.
pub fn loader_version(text: &str) -> Option<String> {
    const HEAD: &str = "$script:ChatVersion = '";
    text.split(['\n', '\r']).find_map(|line| {
        let rest = line.strip_prefix(HEAD)?;
        let mut parts = Vec::with_capacity(3);
        let mut it = rest;
        for k in 0..3 {
            let n = it.bytes().take_while(u8::is_ascii_digit).count();
            if n == 0 {
                return None;
            }
            parts.push(&it[..n]);
            it = &it[n..];
            let want = if k < 2 { '.' } else { '\'' };
            it = it.strip_prefix(want)?;
        }
        Some(parts.join("."))
    })
}

/// The loader read as setup.js reads it, latin1: None when it cannot be
/// read or holds no version line.
pub fn read_loader_version(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let text: String = bytes.iter().map(|&b| b as char).collect();
    loader_version(&text)
}

/// `'…'` with `CodeGeneration.EscapeSingleQuotedStringContent`: each of `'`
/// and the curly quotes U+2018-U+201B doubled, since PowerShell's parser
/// takes all five as a single quote.
pub fn ps_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

/// `Join-Path $Parent $Child` as [Get-ChatqWatcherLaunch](src/watcher.ps1)
/// joins its log file: each `/` and `\` in the parent written as `sep`, and
/// `sep` before the child unless the parent ends with one. Nothing else is
/// changed: doubled separators, `.`, `..`, wildcards and spaces stay. `sep`
/// is `\` on Windows, `/` on a Mac (the Mac's half is unverified).
pub fn join_path(parent: &str, child: &str, sep: char) -> String {
    let mut s: String = parent
        .chars()
        .map(|c| if c == '/' || c == '\\' { sep } else { c })
        .collect();
    if !s.ends_with(sep) {
        s.push(sep);
    }
    s.push_str(child);
    s
}

/// The command [Get-ChatqWatcherLaunch](src/watcher.ps1) encodes. `claude`,
/// `codex`, `antigravity` and `copilotcli` are `CHATQ_CLAUDE`, `CHATQ_CODEX`,
/// `CHATQ_ANTIGRAVITY` and `CHATQ_COPILOTCLI` from the environment, carried
/// into the command only when set.
pub fn ps_watcher_command(
    script: &str,
    log_dir: &str,
    claude: Option<&str>,
    codex: Option<&str>,
    antigravity: Option<&str>,
    copilotcli: Option<&str>,
) -> String {
    ps_watcher_command_sep(script, log_dir, claude, codex, antigravity, copilotcli, SEP)
}

/// [ps_watcher_command] for a system whose separator is `sep`: the command
/// [Get-ChatqWatcherLaunch](src/watcher.ps1) encodes there, its log file
/// [join_path]'s. native/vectors/watcher-launch.json pins it with `\` on
/// every system.
pub fn ps_watcher_command_sep(
    script: &str,
    log_dir: &str,
    claude: Option<&str>,
    codex: Option<&str>,
    antigravity: Option<&str>,
    copilotcli: Option<&str>,
    sep: char,
) -> String {
    let mut pre = String::from("$env:CHATQ_WATCHER='1'; ");
    for (cli, v) in [
        (Cli::Claude, claude),
        (Cli::Codex, codex),
        (Cli::Antigravity, antigravity),
        (Cli::CopilotCli, copilotcli),
    ] {
        if let Some(v) = v.filter(|v| !v.is_empty()) {
            pre.push_str(&format!("$env:{}={}; ", cli.exe_env(), ps_quote(v)));
        }
    }
    let log = join_path(log_dir, "watcher.log", sep);
    format!(
        "{pre}try {{ . {} }} catch {{ try {{ [void][IO.Directory]::CreateDirectory({}); \
         [IO.File]::AppendAllText({}, (Get-Date).ToString('o') + '  the watcher did not load: ' + $_.Exception.Message + [char]10) }} catch {{}}; exit 1 }}; \
         Remove-Item -LiteralPath 'env:PSExecutionPolicyPreference' -EA SilentlyContinue; Invoke-ChatqWatchLoop",
        ps_quote(script),
        ps_quote(log_dir),
        ps_quote(&log)
    )
}

/// The command [Get-ChatqOutboxLaunch](src/phone.ps1) encodes for Windows
/// PowerShell: `script` dot-sourced and Send-ChatqOutbox run. `env` reads the
/// variables that go along. Unlike PowerShell's, which only a pwsh host gives
/// one, the command always begins with Windows PowerShell's own module path:
/// the process inherits this one's, which may list pwsh 7's modules first.
/// native/vectors/watcher-launch.json pins it.
pub fn ps_outbox_command(
    script: &str,
    log_dir: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> String {
    ps_outbox_command_sep(script, log_dir, env, SEP)
}

/// [ps_outbox_command] for a system whose separator is `sep`, as
/// [ps_watcher_command_sep] is.
pub fn ps_outbox_command_sep(
    script: &str,
    log_dir: &str,
    env: &dyn Fn(&str) -> Option<String>,
    sep: char,
) -> String {
    let mut pre = String::from(
        "$env:PSModulePath = [Environment]::GetFolderPath('MyDocuments') + '\\WindowsPowerShell\\Modules;' + \
         $env:ProgramFiles + '\\WindowsPowerShell\\Modules;' + $PSHOME + '\\Modules;' + \
         [Environment]::GetEnvironmentVariable('PSModulePath', 'Machine'); $env:CHATQ_OVERLAY='1'; ",
    );
    for n in [
        "CLAUDE_CONFIG_DIR",
        "CODEX_HOME",
        "CHATQ_CLAUDE",
        "CHATQ_CODEX",
        "CHATQ_GH",
    ] {
        if let Some(v) = env(n).filter(|v| !v.is_empty()) {
            pre.push_str(&format!("$env:{n}={}; ", ps_quote(&v)));
        }
    }
    format!(
        "{pre}try {{ . {}; Remove-Item -LiteralPath 'env:PSExecutionPolicyPreference', 'env:CHATQ_OVERLAY' -EA SilentlyContinue; \
         $null = Send-ChatqOutbox }} catch {{ try {{ [void][IO.Directory]::CreateDirectory({}); \
         [IO.File]::AppendAllText({}, (Get-Date).ToString('o') + '  the sender failed: ' + $_.Exception.Message + [char]10) }} catch {{}} }}",
        ps_quote(script),
        ps_quote(log_dir),
        ps_quote(&join_path(log_dir, "outbox.log", sep))
    )
}

/// The outbox sender's arguments after its exe, [ps_watcher_args]'s with a
/// hidden window asked for on Windows.
pub fn ps_outbox_args(cmd: &str) -> Vec<String> {
    let mut args = ps_watcher_args(cmd);
    if cfg!(windows) {
        args.splice(4..4, ["-WindowStyle".to_string(), "Hidden".to_string()]);
    }
    args
}

/// `[Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($cmd))`
pub fn encode_command(cmd: &str) -> String {
    let bytes: Vec<u8> = cmd.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The PowerShell watcher's arguments after its exe.
pub fn ps_watcher_args(cmd: &str) -> Vec<String> {
    [
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-EncodedCommand",
    ]
    .iter()
    .map(|s| s.to_string())
    .chain([encode_command(cmd)])
    .collect()
}

/// How long preflight's `chatqd version` may take.
const PREFLIGHT: std::time::Duration = std::time::Duration::from_secs(5);

/// `chatqd version --root R`, at most 5 s, must exit 0 printing exactly
/// `chatqd <version> <target>` ([Invoke-ChatqNativePreflight](src/watcher.ps1)).
/// No console window, whoever asks.
pub fn preflight(bin: &Path, root: &str, version: &str) -> Result<(), String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(bin);
    cmd.args(["version", "--root", root])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| format!("did not start: {e}"))?;
    let t0 = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if t0.elapsed() < PREFLIGHT => {
                std::thread::sleep(std::time::Duration::from_millis(50))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("no answer within 5 s".into());
            }
        }
    };
    let mut out = String::new();
    if let Some(mut s) = child.stdout.take() {
        let _ = s.read_to_string(&mut out);
    }
    let out = out.trim_end_matches(['\r', '\n']);
    let want = format!("chatqd {version} {TARGET}");
    if status.success() && out == want {
        Ok(())
    } else {
        Err(format!("exit {:?}, said '{out}'", status.code()))
    }
}

/// Is the binary there to run? On Unix, the owner exec bit too.
pub fn runnable(bin: &Path) -> bool {
    let Ok(m) = fs::metadata(bin) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        m.is_file() && m.permissions().mode() & 0o100 != 0
    }
    #[cfg(not(unix))]
    m.is_file()
}

/// A native watcher's arguments (SPEC 4.1). The culture block goes on
/// unchanged, so a respawn renders times as its starter did.
pub fn native_args(root: &str, script: &str, ps: &str, culture: Option<&str>) -> Vec<String> {
    let mut a: Vec<String> = ["watch", "--root", root, "--script", script, "--ps", ps]
        .iter()
        .map(|s| s.to_string())
        .collect();
    if let Some(c) = culture {
        a.extend(["--culture".to_string(), c.to_string()]);
    }
    a
}

/// `R/bin/<version>/<target>/chatqd(.exe)`, or `CHATQ_CHATQD` when set.
pub fn binary_path(p: &Paths, version: &str, chatqd_env: Option<&str>) -> PathBuf {
    match chatqd_env.filter(|s| !s.is_empty()) {
        Some(s) => PathBuf::from(s),
        None => PathBuf::from(join(
            &join(&join(&join(&p.root, "bin"), version), TARGET),
            EXE,
        )),
    }
}

/// The version-stable copy `R/bin/current/<target>/chatqd(.exe)` that
/// native/stage.ps1 (on a Mac stage-mac.sh --watcher) keeps beside each
/// `bin/<version>/` (SPEC 4.2, 4.7): one path for every release, so one
/// firewall rule by path lasts across them.
/// Taken only when it says the loader's version ([decide]).
pub fn stable_path(p: &Paths) -> PathBuf {
    PathBuf::from(join(
        &join(&join(&join(&p.root, "bin"), "current"), TARGET),
        EXE,
    ))
}

/// Whether native may run at all: `CHATQ_ENGINE` wins over config's
/// `watcher`; only "ps" says no. Absent means native whenever the binary is
/// there (decided 2026-10-15).
pub fn native_wanted(engine_env: Option<&str>, cfg: &Value) -> bool {
    let env = engine_env.map(str::trim).filter(|s| !s.is_empty());
    match env {
        Some(e) => !ieq(e, "ps"),
        None => !ieq(
            json::to_ps_string(json::get(Some(cfg), "watcher")).trim(),
            "ps",
        ),
    }
}

/// The lock holder's record, written atomically: `holding` once it has the
/// lock, then `empty`, `stopped` or `handed-over` as it lets go. Only the
/// lock holder writes it, so a crash after `holding` is never overwritten.
pub fn write_last(
    p: &Paths,
    pid: u32,
    version: &str,
    state: &str,
    now: Instant,
) -> std::io::Result<()> {
    let v = json!({"pid": pid, "version": version, "engine": "native", "state": state, "at": stamp_utc(now)});
    save_text(&p.last(), &pretty(&v))
}

/// Every native launch says so before the child can run (SPEC 4.2).
pub fn write_pending(p: &Paths, pid: u32, version: &str, now: Instant) -> std::io::Result<()> {
    save_text(
        &p.pending(),
        &pretty(&json!({"pid": pid, "version": version, "at": stamp_utc(now)})),
    )
}

/// The ack: pending.json deleted, only when it names this process, so a
/// launch still in flight for another one keeps its record.
pub fn ack_pending(p: &Paths, pid: u32) -> bool {
    let named = read_json(&p.pending(), RECORDS)
        .and_then(|v| json::get(Some(&v), "pid").and_then(Value::as_u64))
        .is_some_and(|n| n == pid as u64);
    named && fs::remove_file(p.pending()).is_ok()
}

/// How long a writer waits for `D/native/launch.lock`, as
/// [Open-ChatqLock](src/queue.ps1) does by default.
const LAUNCH_LOCK_WAIT: Duration = Duration::from_secs(3);

/// `D/native/launch.lock`, held while pending.json or fuse.json is read,
/// changed and written. A lock not got in time is not held: the write goes
/// on, as every other lock in the crate does.
fn launch_lock(p: &Paths) -> Option<std::fs::File> {
    fsx::lock_for(&p.native_file("launch.lock"), LAUNCH_LOCK_WAIT)
}

/// The record a launcher writes before it starts the child (§6.1 of
/// docs/m7-spec.md): `{id, version, at}`, and `pid` when the starter already
/// has one (chatqd's own respawn writes it between `CREATE_SUSPENDED` and
/// `ResumeThread`). The child acks by `id`, given as `--launch-id`.
pub fn write_pending_id(
    p: &Paths,
    id: &str,
    pid: Option<u32>,
    version: &str,
    now: Instant,
) -> std::io::Result<()> {
    let _held = launch_lock(p);
    let mut v = json!({"id": id, "version": version, "at": stamp_utc(now)});
    if let Some(n) = pid {
        v["pid"] = json!(n);
    }
    save_text(&p.pending(), &pretty(&v))
}

/// The launcher's second write, once `Start-Process` gives it a pid: `pid`
/// added to the record, only if it is still there with this `id`. A child
/// that acked first has deleted it, and nothing is written.
pub fn add_pending_pid(p: &Paths, id: &str, pid: u32) -> std::io::Result<bool> {
    let _held = launch_lock(p);
    let Some(mut v) = read_json(&p.pending(), RECORDS) else {
        return Ok(false);
    };
    if json::get(Some(&v), "id").and_then(Value::as_str) != Some(id) {
        return Ok(false);
    }
    v["pid"] = json!(pid);
    save_text(&p.pending(), &pretty(&v))?;
    Ok(true)
}

/// The ack by launch id: pending.json deleted, under the lock, when its `id`
/// is this one. A record with no `id`, written by an older launcher, is
/// acked by `pid` as [ack_pending] does.
pub fn ack_pending_id(p: &Paths, id: &str, pid: u32) -> bool {
    let _held = launch_lock(p);
    let Some(v) = read_json(&p.pending(), RECORDS) else {
        return false;
    };
    let named = match json::get(Some(&v), "id") {
        Some(rid) => rid.as_str() == Some(id),
        None => json::get(Some(&v), "pid").and_then(Value::as_u64) == Some(pid as u64),
    };
    named && fs::remove_file(p.pending()).is_ok()
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

/// fuse.json's strikes and alert flag for `version`; another version's
/// record counts for nothing, as a version change clears the fuse.
fn fuse_for(p: &Paths, version: &str) -> (Vec<Value>, bool) {
    match read_json(&p.fuse(), RECORDS) {
        Some(f) if json::to_ps_string(json::get(Some(&f), "version")) == version => (
            json::get(Some(&f), "strikes")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
            json::truthy(json::get(Some(&f), "alerted")),
        ),
        _ => (Vec::new(), false),
    }
}

/// One strike against `version`, kept with the ones before it. fuse.json is
/// read, changed and written under launch.lock, so two strikes do not
/// overwrite each other.
pub fn record_strike(
    p: &Paths,
    version: &str,
    why: &str,
    pid: Option<u32>,
    now: Instant,
) -> std::io::Result<()> {
    let _held = launch_lock(p);
    strike(p, version, why, pid, now)
}

/// [record_strike] by a caller already holding launch.lock, which is not
/// re-entrant.
fn strike(
    p: &Paths,
    version: &str,
    why: &str,
    pid: Option<u32>,
    now: Instant,
) -> std::io::Result<()> {
    let (mut strikes, alerted) = fuse_for(p, version);
    strikes.push(json!({"at": stamp_utc(now), "why": why, "pid": pid}));
    save_text(
        &p.fuse(),
        &pretty(&json!({"version": version, "strikes": strikes, "alerted": alerted})),
    )
}

/// 3 strikes within 24 h for the same version: PowerShell until the version
/// changes or fuse.json is deleted.
pub fn fuse_blown(p: &Paths, version: &str, now: Instant) -> bool {
    let day = now - chrono::Duration::hours(24);
    let (strikes, _) = fuse_for(p, version);
    strikes
        .iter()
        .filter(|s| date_of(json::get(Some(s), "at"), RECORDS).is_some_and(|t| t > day))
        .count()
        >= 3
}

/// What a decision call asks of the OS, so the rules here stay testable.
pub struct Probes<'a> {
    /// a live process at that pid that is a chatqd
    pub live_chatqd: &'a dyn Fn(u32) -> bool,
    /// any live process at that pid
    pub alive: &'a dyn Fn(u32) -> bool,
}

/// The strikes any decision call records when it finds them (SPEC 4.2): a
/// pending launch older than 15 s whose pid is no live chatqd, and a crash -
/// last.json `holding` for a dead pid, the lock free, watcher.pid left (a
/// clean exit deletes it) - once per pid. Returns what it recorded for
/// `version`; a stale record of another version is only cleared.
// Deferred: DEFERRED.md "An unreadable record in data/native"
pub fn find_strikes(p: &Paths, version: &str, now: Instant, probes: &Probes) -> Vec<String> {
    let mut found = Vec::new();
    let _held = launch_lock(p);
    if let Some(v) = read_json(&p.pending(), RECORDS) {
        let v = Some(&v);
        let pid = json::get(v, "pid")
            .and_then(Value::as_u64)
            .map(|n| n as u32);
        let at = date_of(json::get(v, "at"), RECORDS);
        let old = at.is_none_or(|t| (now - t).num_milliseconds() > 15_000);
        if old && !pid.is_some_and(|n| (probes.live_chatqd)(n)) {
            if json::to_ps_string(json::get(v, "version")) == version {
                let _ = strike(p, version, "no ack", pid, now);
                found.push(format!(
                    "a launch was never acked (pid {})",
                    pid.unwrap_or(0)
                ));
            }
            let _ = fs::remove_file(p.pending());
        }
    }
    if let Some(v) = read_json(&p.last(), RECORDS) {
        let v = Some(&v);
        let pid = json::get(v, "pid")
            .and_then(Value::as_u64)
            .map(|n| n as u32);
        if let Some(pid) = pid
            && json::eq_str(json::get(v, "engine"), "native")
            && json::eq_str(json::get(v, "state"), "holding")
            && json::to_ps_string(json::get(v, "version")) == version
            && !(probes.alive)(pid)
            && !fsx::lock_held(&p.lock())
            && p.pid().exists()
        {
            let (strikes, _) = fuse_for(p, version);
            let counted = strikes.iter().any(|s| {
                json::eq_str(json::get(Some(s), "why"), "crash")
                    && json::get(Some(s), "pid").and_then(Value::as_u64) == Some(pid as u64)
            });
            if !counted {
                let _ = strike(p, version, "crash", Some(pid), now);
                found.push(format!("the native watcher {pid} died holding the lock"));
            }
        }
    }
    found
}

/// A binary as preflight knows it: full path, size, and LastWriteTimeUtc.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub path: String,
    pub size: u64,
    pub mtime: String,
}

impl Identity {
    /// The path as `Get-Item`'s FullName gives it: made absolute, separators
    /// and `..` resolved (GetFullPathNameW on Windows, as .NET calls it), so
    /// a root passed with forward slashes is the same binary to PS and Rust.
    /// Off Windows `std::path::absolute` keeps `..`, so it is dropped here
    /// ([fsx::drop_dots]).
    /// 8.3 short names are expanded where the path is there, as FullName
    /// does ([fsx::long_form]).
    // Deferred: DEFERRED.md "A relative CHATQ_CHATQD"
    pub fn of(path: &Path) -> Option<Identity> {
        let full = std::path::absolute(path).ok()?;
        #[cfg(windows)]
        let full = PathBuf::from(fsx::long_form(&full.to_string_lossy()));
        #[cfg(not(windows))]
        let full = fsx::drop_dots(&full);
        let m = fs::metadata(&full).ok()?;
        let t: chrono::DateTime<chrono::Utc> = m.modified().ok()?.into();
        Some(Identity {
            path: full.to_string_lossy().into_owned(),
            size: m.len(),
            mtime: stamp_utc(t),
        })
    }
}

/// Has this exact binary passed preflight before, for scripts of `version`?
/// The path is compared case-blind, as PowerShell's `-eq` compares it. The
/// version is part of the key: an unchanged binary at one path - the stable
/// copy, or a `CHATQ_CHATQD` build - is asked again after a version bump,
/// and an entry written before entries carried one is asked again once.
pub fn verified(p: &Paths, id: &Identity, version: &str) -> bool {
    let Some(v) = read_json(&p.verified(), RECORDS) else {
        return false;
    };
    json::get(Some(&v), "passed")
        .and_then(Value::as_array)
        .is_some_and(|a| a.iter().any(|e| is_entry(e, id, version)))
}

/// An entry of verified.json or missed.json for this identity and version.
fn is_entry(e: &Value, id: &Identity, version: &str) -> bool {
    let e = Some(e);
    ieq(&json::to_ps_string(json::get(e, "path")), &id.path)
        && json::get(e, "size").and_then(Value::as_u64) == Some(id.size)
        && json::to_ps_string(json::get(e, "mtime")) == id.mtime
        && json::get(e, "version").and_then(Value::as_str) == Some(version)
}

/// Has the stable copy, as it is now, already been asked for `version` and
/// not said it? missed.json holds that one look, so a stale copy - the
/// state between a bump and the next stage - or one that hangs costs one
/// process start (up to the 5 s timeout) per identity and version, not one
/// per launch. A changed file or a bump asks again.
pub fn missed(p: &Paths, id: &Identity, version: &str) -> bool {
    read_json(&p.missed(), RECORDS).is_some_and(|v| is_entry(&v, id, version))
}

/// The stable copy's look that did not say `version`, in place of any
/// earlier one: one entry, for the one stable path.
pub fn add_missed(p: &Paths, id: &Identity, version: &str, now: Instant) -> std::io::Result<()> {
    let e = json!({"path": id.path, "size": id.size, "mtime": id.mtime, "version": version, "at": stamp_utc(now)});
    save_text(&p.missed(), &pretty(&e))
}

/// A pass for scripts of `version`, cached in verified.json so the next
/// launch skips the run. It replaces any earlier pass for the same path, a
/// binary since rebuilt or replaced or a version since bumped, so the file
/// holds one entry per path and never grows.
pub fn add_verified(p: &Paths, id: &Identity, version: &str, now: Instant) -> std::io::Result<()> {
    let mut passed = read_json(&p.verified(), RECORDS)
        .and_then(|v| {
            json::get(Some(&v), "passed")
                .and_then(Value::as_array)
                .cloned()
        })
        .unwrap_or_default();
    passed.retain(|e| !ieq(&json::to_ps_string(json::get(Some(e), "path")), &id.path));
    passed.push(json!({"path": id.path, "size": id.size, "mtime": id.mtime, "version": version, "at": stamp_utc(now)}));
    save_text(&p.verified(), &pretty(&json!({"passed": passed})))
}

/// What a decision asks besides data/ and the [Probes], so the rules in
/// [decide] stay testable: native/vectors/launch.json drives them here
/// (tests/launch_vectors.rs) and in [Get-ChatqWatcherEngine](src/watcher.ps1).
pub struct Ask<'a> {
    /// `CHATQ_ENGINE`; empty or spaces is unset
    pub engine_env: Option<&'a str>,
    /// config.json as read
    pub cfg: &'a Value,
    /// a Windows PC or a Mac, the systems a native build exists for
    pub native_os: bool,
    /// [binary_path]'s answer
    pub bin: &'a Path,
    /// [stable_path]'s answer, or None when `CHATQ_CHATQD` names the binary
    pub stable: Option<&'a Path>,
    /// is the binary there to run
    pub runnable: &'a dyn Fn(&Path) -> bool,
    /// `chatqd version --root R`, asked only of a build not yet verified
    /// for this version: the stable copy's look, or the binary's preflight
    pub preflight: &'a mut dyn FnMut(&Path) -> Result<(), String>,
    /// does a failed preflight of `bin` record a strike: the watcher's does,
    /// a hook's never does (native/SPEC.md 5.5.4), so a hook's preflight
    /// cannot blow the watcher's fuse
    pub strike: bool,
}

/// A decision: the strikes it recorded, and the binary's full path to
/// start, or why the PowerShell watcher instead.
pub struct Decision {
    pub strikes: Vec<String>,
    pub native: Result<String, String>,
}

/// The decision (SPEC 4.2), the same table as
/// [Get-ChatqWatcherEngine](src/watcher.ps1): strikes are looked for first,
/// by every call, and one found makes this launch the PowerShell watcher's.
/// The PS side looks for the binary before config, which changes no answer.
/// The binary is the stable copy when it says `version`, else
/// [binary_path]'s; only the latter's preflight strikes.
pub fn decide(p: &Paths, version: &str, now: Instant, probes: &Probes, ask: Ask) -> Decision {
    let strikes = find_strikes(p, version, now, probes);
    let native = pick(p, version, now, &strikes, ask);
    Decision { strikes, native }
}

fn pick(
    p: &Paths,
    version: &str,
    now: Instant,
    strikes: &[String],
    ask: Ask,
) -> Result<String, String> {
    if !native_wanted(ask.engine_env, ask.cfg) {
        return Err("the engine is set to ps".into());
    }
    if !ask.native_os {
        return Err("no native build for this system".into());
    }
    let stable = ask.stable.filter(|s| (ask.runnable)(s));
    if stable.is_none() && !(ask.runnable)(ask.bin) {
        return Err(format!("no runnable chatqd at {}", ask.bin.display()));
    }
    if !strikes.is_empty() {
        return Err("a strike was just recorded".into());
    }
    if fuse_blown(p, version, now) {
        return Err(format!("the native watcher failed 3 times for {version}"));
    }
    choose(p, version, now, ask)
}

/// The binary choice the watcher and the hooks share: the stable copy when
/// it says `version`, else [binary_path]'s, whose failed preflight strikes
/// when `ask.strike` says so.
fn choose(p: &Paths, version: &str, now: Instant, ask: Ask) -> Result<String, String> {
    // The stable copy first, taken only when it says this version: a plain
    // look, so one of another version, or one that does not answer, is no
    // strike - bin/<version>/ is next, then PowerShell.
    let stable = ask.stable.filter(|s| (ask.runnable)(s));
    let mut not = String::new();
    if let Some(s) = stable
        && let Some(id) = Identity::of(s)
    {
        if verified(p, &id, version) {
            return Ok(id.path);
        }
        if missed(p, &id, version) {
            not = format!(" (the one at {} is not {version})", s.display());
        } else {
            match (ask.preflight)(s) {
                Ok(()) => {
                    let _ = add_verified(p, &id, version, now);
                    return Ok(id.path);
                }
                Err(e) => {
                    let _ = add_missed(p, &id, version, now);
                    not = format!(" (the one at {} is not {version}: {e})", s.display());
                }
            }
        }
    }
    if !(ask.runnable)(ask.bin) {
        return Err(format!("no runnable chatqd at {}{not}", ask.bin.display()));
    }
    let Some(id) = Identity::of(ask.bin) else {
        return Err(format!("cannot read {}", ask.bin.display()));
    };
    if !verified(p, &id, version) {
        if let Err(e) = (ask.preflight)(ask.bin) {
            if ask.strike {
                let _ = record_strike(p, version, "preflight", None, now);
            }
            return Err(format!("preflight failed: {e}"));
        }
        let _ = add_verified(p, &id, version, now);
    }
    Ok(id.path)
}

/// The hooks' engine word (native/SPEC.md 5.5.4): `CHATQ_ENGINE_HOOKS`, then
/// config.json's `hooks`, each `native` or `ps` (any case, spaces forgiven)
/// and anything else ignored; with neither, native. Names no binary.
pub fn hooks_wanted(hooks_env: Option<&str>, cfg: &Value) -> bool {
    let word = |s: &str| {
        let s = s.trim();
        if ieq(s, "native") {
            Some(true)
        } else if ieq(s, "ps") {
            Some(false)
        } else {
            None
        }
    };
    hooks_env
        .and_then(word)
        .or_else(|| word(&json::to_ps_string(json::get(Some(cfg), "hooks"))))
        .unwrap_or(true)
}

/// The hooks' decision (native/SPEC.md 5.5.4), the same table as
/// [Get-ChatqHookEngine](src/watcher.ps1): the binary the question hook's
/// wrapper and the permit bridge's mcp.json name, or why the PowerShell
/// hooks. The watcher's binary choice with no strike and no fuse: no
/// [find_strikes], no [fuse_blown], and a failed preflight records nothing.
/// `ask.native_os` is true on Windows only, where the two hooks exist.
pub fn hooks_native(
    p: &Paths,
    version: &str,
    now: Instant,
    hooks_env: Option<&str>,
    cfg: &Value,
    mut ask: Ask,
) -> Result<String, String> {
    if !hooks_wanted(hooks_env, cfg) {
        return Err("the hooks' engine is set to ps".into());
    }
    if !ask.native_os {
        return Err("no native hooks for this system".into());
    }
    ask.strike = false;
    choose(p, version, now, ask)
}

/// [hooks_native] over this machine: the environment, the files and the
/// real preflight. `cfg` is config.json as read. The binary's full path, or
/// None for the PowerShell hooks.
pub fn hooks_exe(p: &Paths, version: &str, now: Instant, cfg: &Value) -> Option<String> {
    let env = |n: &str| std::env::var(n).ok();
    let chatqd = env("CHATQ_CHATQD");
    let bin = binary_path(p, version, chatqd.as_deref());
    let stable = stable_path(p);
    let named = chatqd.as_deref().is_some_and(|s| !s.is_empty());
    let mut pre = |b: &Path| preflight(b, &p.root, version);
    hooks_native(
        p,
        version,
        now,
        env("CHATQ_ENGINE_HOOKS").as_deref(),
        cfg,
        Ask {
            engine_env: None,
            cfg,
            native_os: cfg!(windows),
            bin: &bin,
            stable: (!named).then_some(stable.as_path()),
            runnable: &runnable,
            preflight: &mut pre,
            strike: false,
        },
    )
    .ok()
}

/// The chatqd the outbox's sender is started from ([chatqd's `outbox`]):
/// the watcher's engine word and binary choice, as [hooks_exe] takes it,
/// with no strike and no fuse - those belong to a watcher's launch. None for
/// the PowerShell sender. `env` is `$env:NAME`.
pub fn sender_exe(
    p: &Paths,
    version: &str,
    now: Instant,
    cfg: &Value,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    if !native_wanted(env("CHATQ_ENGINE").as_deref(), cfg)
        || !cfg!(any(windows, target_os = "macos"))
    {
        return None;
    }
    let chatqd = env("CHATQ_CHATQD").filter(|s| !s.is_empty());
    let bin = binary_path(p, version, chatqd.as_deref());
    let stable = stable_path(p);
    let mut pre = |b: &Path| preflight(b, &p.root, version);
    choose(
        p,
        version,
        now,
        Ask {
            engine_env: None,
            cfg,
            native_os: true,
            bin: &bin,
            stable: chatqd.is_none().then_some(stable.as_path()),
            runnable: &runnable,
            preflight: &mut pre,
            strike: false,
        },
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Utc};

    #[test]
    fn version_as_setup_js_reads_it() {
        assert_eq!(
            loader_version("x\r\n$script:ChatVersion = '0.10.12'\r\n"),
            Some("0.10.12".into())
        );
        assert_eq!(
            loader_version("x\r$script:ChatVersion = '1.2.3' # note"),
            Some("1.2.3".into())
        );
        assert_eq!(loader_version("  $script:ChatVersion = '1.2.3'"), None);
        assert_eq!(loader_version("$script:ChatVersion = '1.2'"), None);
        assert_eq!(
            loader_version("$script:ChatVersion = '1.2.3.4'\n$script:ChatVersion = '5.6.7'"),
            Some("5.6.7".into())
        );
        assert_eq!(loader_version("$script:ChatVersion = \"1.2.3\""), None);
    }

    #[test]
    fn single_quotes_doubled_with_the_curly_ones() {
        assert_eq!(ps_quote("it's"), "'it''s'");
        assert_eq!(
            ps_quote("a\u{2018}b\u{201B}"),
            "'a\u{2018}\u{2018}b\u{201B}\u{201B}'"
        );
        assert_eq!(ps_quote("a\u{201C}b"), "'a\u{201C}b'");
    }

    #[test]
    fn the_ps_launch_command() {
        let cmd = ps_watcher_command_sep(
            r"C:\t\Chat-Session-Agent-Mk5.ps1",
            r"C:\t\data\logs",
            None,
            None,
            None,
            None,
            '\\',
        );
        assert_eq!(
            cmd,
            "$env:CHATQ_WATCHER='1'; try { . 'C:\\t\\Chat-Session-Agent-Mk5.ps1' } catch { try { \
             [void][IO.Directory]::CreateDirectory('C:\\t\\data\\logs'); [IO.File]::AppendAllText('C:\\t\\data\\logs\\watcher.log', \
             (Get-Date).ToString('o') + '  the watcher did not load: ' + $_.Exception.Message + [char]10) } catch {}; exit 1 }; \
             Remove-Item -LiteralPath 'env:PSExecutionPolicyPreference' -EA SilentlyContinue; Invoke-ChatqWatchLoop"
        );
        let with = ps_watcher_command(
            "s",
            "l",
            Some("C:\\c'x"),
            Some(""),
            Some("C:\\a.cmd"),
            Some("C:\\p.cmd"),
        );
        assert!(
            with.starts_with("$env:CHATQ_WATCHER='1'; $env:CHATQ_CLAUDE='C:\\c''x'; $env:CHATQ_ANTIGRAVITY='C:\\a.cmd'; $env:CHATQ_COPILOTCLI='C:\\p.cmd'; try { . 's' }")
        );
        assert_eq!(encode_command("ab"), "YQBiAA==");
        let args = ps_watcher_args("ab");
        assert_eq!(
            args,
            [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-EncodedCommand",
                "YQBiAA=="
            ]
        );
    }

    #[test]
    fn log_file_joined_as_join_path() {
        assert_eq!(join_path("a/b", "w", '\\'), r"a\b\w");
        assert_eq!(join_path(r"C:\a\\", "w", '\\'), r"C:\a\\w");
        assert_eq!(join_path("C:", "w", '\\'), r"C:\w");
        assert_eq!(join_path(r"a\b/", "w", '/'), "a/b/w");
    }

    #[test]
    fn engine_switches() {
        assert!(native_wanted(None, &json!({})));
        assert!(!native_wanted(None, &json!({"watcher": "PS"})));
        assert!(native_wanted(Some("native"), &json!({"watcher": "ps"})));
        assert!(!native_wanted(Some("ps"), &json!({"watcher": "native"})));
    }

    fn root(name: &str) -> Paths {
        let r = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/core-launch")
            .join(name);
        let _ = fs::remove_dir_all(&r);
        fs::create_dir_all(r.join("data").join("native")).unwrap();
        Paths::new(r.to_str().unwrap())
    }

    #[test]
    fn fuse_counts_a_day_of_one_version() {
        let p = root("fuse");
        let now = Utc::now();
        record_strike(&p, "1.0.0", "crash", Some(1), now - Duration::hours(30)).unwrap();
        record_strike(&p, "1.0.0", "crash", Some(2), now).unwrap();
        record_strike(&p, "1.0.0", "no ack", Some(3), now).unwrap();
        assert!(!fuse_blown(&p, "1.0.0", now), "one is a day old");
        record_strike(&p, "1.0.0", "preflight", None, now).unwrap();
        assert!(fuse_blown(&p, "1.0.0", now));
        assert!(!fuse_blown(&p, "1.0.1", now), "a new version starts clean");
        record_strike(&p, "1.0.1", "crash", Some(4), now).unwrap();
        assert!(!fuse_blown(&p, "1.0.0", now), "and the old record is gone");
    }

    #[test]
    fn strikes_from_pending_and_crash() {
        let p = root("strikes");
        let now = Utc::now();
        let dead = |_: u32| false;
        let live = |_: u32| true;
        write_pending(&p, 11, "1.0.0", now - Duration::seconds(5)).unwrap();
        let probes = Probes {
            live_chatqd: &dead,
            alive: &dead,
        };
        assert!(
            find_strikes(&p, "1.0.0", now, &probes).is_empty(),
            "under 15 s"
        );
        write_pending(&p, 11, "1.0.0", now - Duration::seconds(20)).unwrap();
        let busy = Probes {
            live_chatqd: &live,
            alive: &live,
        };
        assert!(
            find_strikes(&p, "1.0.0", now, &busy).is_empty(),
            "still running"
        );
        assert_eq!(find_strikes(&p, "1.0.0", now, &probes).len(), 1);
        assert!(!p.pending().exists());
        assert!(!ack_pending(&p, 5), "nothing to ack");
        write_pending(&p, 5, "1.0.0", now).unwrap();
        assert!(!ack_pending(&p, 6));
        assert!(ack_pending(&p, 5));

        write_last(&p, 77, "1.0.0", "holding", now).unwrap();
        assert!(
            find_strikes(&p, "1.0.0", now, &probes).is_empty(),
            "a clean exit left no pid file"
        );
        fs::write(p.pid(), "77\r\n").unwrap();
        assert_eq!(find_strikes(&p, "1.0.0", now, &probes).len(), 1);
        assert!(
            find_strikes(&p, "1.0.0", now, &probes).is_empty(),
            "once per pid"
        );
        write_last(&p, 77, "1.0.0", "empty", now).unwrap();
        assert!(find_strikes(&p, "1.0.0", now, &probes).is_empty());
    }

    #[test]
    fn preflight_cache() {
        let p = root("verified");
        let bin = Path::new(&p.native).join("chatqd.exe");
        fs::write(&bin, "x").unwrap();
        let id = Identity::of(&bin).unwrap();
        assert!(!verified(&p, &id, "1.0.0"));
        add_verified(&p, &id, "1.0.0", Utc::now()).unwrap();
        assert!(verified(&p, &id, "1.0.0"));
        assert!(
            !verified(&p, &id, "1.0.1"),
            "the same binary is asked again for another version"
        );
        // the same binary named another way is the same identity
        let other = format!("{}/../native/chatqd.exe", p.native.replace('\\', "/"));
        assert_eq!(Identity::of(Path::new(&other)), Some(id.clone()));
        fs::write(&bin, "xy").unwrap();
        let id2 = Identity::of(&bin).unwrap();
        assert!(
            !verified(&p, &id2, "1.0.0"),
            "a new binary is checked again"
        );
        add_verified(&p, &id2, "1.0.0", Utc::now()).unwrap();
        let v = read_json(&p.verified(), RECORDS).unwrap();
        assert_eq!(v["passed"].as_array().unwrap().len(), 1, "one per path");
        assert!(verified(&p, &id2, "1.0.0") && !verified(&p, &id, "1.0.0"));
        assert_eq!(v["passed"][0]["version"], "1.0.0");
    }

    /// GetShortPathNameW, for the test that makes a short name.
    #[cfg(windows)]
    #[allow(unsafe_code)]
    fn short_name(path: &Path) -> Option<PathBuf> {
        use windows::Win32::Storage::FileSystem::GetShortPathNameW;
        use windows::core::HSTRING;
        let h = HSTRING::from(path.as_os_str());
        let mut buf = vec![0u16; 1024];
        // SAFETY: `h` is NUL-terminated and `buf` is valid for the call.
        let n = unsafe { GetShortPathNameW(&h, Some(&mut buf)) } as usize;
        (n > 0 && n <= buf.len()).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n])))
    }

    /// A binary named by its short path is the identity of the same binary
    /// named long.
    #[cfg(windows)]
    #[test]
    fn a_short_name_is_the_same_identity_as_the_long_one() {
        let p = root("short");
        let bin = Path::new(&p.native).join("a-binary-with-a-long-name.exe");
        fs::write(&bin, "x").unwrap();
        let long = Identity::of(&bin).unwrap();
        let Some(short) = short_name(&bin).filter(|s| s.to_string_lossy().contains('~')) else {
            eprintln!("8.3 names are off for this volume: skipped");
            return;
        };
        assert_eq!(Identity::of(&short), Some(long));
    }

    #[test]
    fn an_ack_before_the_pid_write_leaves_no_record_and_no_strike() {
        let p = root("race");
        let now = Utc::now();
        let dead = |_: u32| false;
        let probes = Probes {
            live_chatqd: &dead,
            alive: &dead,
        };
        write_pending_id(&p, "abc", None, "1.0.0", now - Duration::seconds(30)).unwrap();
        // the child found the lock busy and acked before the launcher had a pid
        assert!(ack_pending_id(&p, "abc", 900));
        assert!(
            !add_pending_pid(&p, "abc", 900).unwrap(),
            "nothing to add to"
        );
        assert!(!p.pending().exists());
        assert!(find_strikes(&p, "1.0.0", now, &probes).is_empty());
        assert!(!p.fuse().exists());
    }

    #[test]
    fn a_record_by_id_is_acked_by_its_id_and_a_record_without_one_by_pid() {
        let p = root("ackid");
        let now = Utc::now();
        write_pending_id(&p, "abc", None, "1.0.0", now).unwrap();
        assert!(!ack_pending_id(&p, "other", 5), "another launch's id");
        assert!(add_pending_pid(&p, "abc", 5).unwrap());
        assert!(!add_pending_pid(&p, "other", 6).unwrap());
        let v = read_json(&p.pending(), RECORDS).unwrap();
        assert_eq!(
            (v["id"].as_str(), v["pid"].as_u64()),
            (Some("abc"), Some(5))
        );
        assert!(
            !ack_pending_id(&p, "other", 5),
            "the pid does not ack an id"
        );
        assert!(
            ack_pending_id(&p, "abc", 7),
            "the id acks, whatever the pid"
        );
        assert!(!p.pending().exists());

        write_pending(&p, 5, "1.0.0", now).unwrap();
        assert!(!ack_pending_id(&p, "abc", 6));
        assert!(ack_pending_id(&p, "abc", 5), "no id in the record: by pid");
    }

    #[test]
    fn a_launch_that_died_between_its_two_writes_is_a_strike() {
        let p = root("nopid");
        let now = Utc::now();
        let dead = |_: u32| false;
        let probes = Probes {
            live_chatqd: &dead,
            alive: &dead,
        };
        write_pending_id(&p, "abc", None, "1.0.0", now - Duration::seconds(5)).unwrap();
        assert!(find_strikes(&p, "1.0.0", now, &probes).is_empty(), "young");
        write_pending_id(&p, "abc", None, "1.0.0", now - Duration::seconds(20)).unwrap();
        assert_eq!(find_strikes(&p, "1.0.0", now, &probes).len(), 1);
        assert!(!p.pending().exists());
    }

    #[test]
    fn strikes_made_together_are_all_kept() {
        let p = root("together");
        let now = Utc::now();
        std::thread::scope(|s| {
            for n in 0..8 {
                let p = &p;
                s.spawn(move || record_strike(p, "1.0.0", "crash", Some(n), now).unwrap());
            }
        });
        let (strikes, _) = fuse_for(&p, "1.0.0");
        assert_eq!(strikes.len(), 8);
    }
}
