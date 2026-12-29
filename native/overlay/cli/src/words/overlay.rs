//! `overlay-auto`, `overlay-open`, `overlay-stop`, `overlay-autostart` and
//! `restart-background`: what `cyberdeck`, `cyberdeck -Stop` and
//! `cyberdeck -AutoStart` do, and a restart of the background processes.

use super::{Args, FL, ZONE, test_spawn};
use chatq_core::json::{get, ieq, to_pretty, to_ps_string, truthy};
use chatq_core::launch::read_loader_version;
use chatq_core::paths::Paths;
use chatq_core::{clifind, fsx, jobs};
use chatq_overlay_collect::actions::{self, ActEnv};
use chatq_overlay_collect::config::{Plat, read_overlay_config};
use chatq_overlay_collect::host::{HostLog, close, launch};
use chatq_overlay_collect::paths::OverlayPaths;
use chatq_overlay_collect::sys::{procs, spawn};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::time::Duration;

/// `$script:ChatOverlayStopWaitMs`
const STOP_WAIT: Duration = Duration::from_millis(8000);
/// `$script:ChatOverlayLauncherMs`
const LAUNCHER_WAIT: Duration = Duration::from_millis(1000);

fn here() -> Plat {
    Plat {
        windows: cfg!(windows),
        mac: cfg!(target_os = "macos"),
    }
}

pub(crate) fn overlay_paths(p: &Paths) -> OverlayPaths {
    OverlayPaths::from_data(&p.data)
}

pub(crate) fn alive(p: &Paths) -> bool {
    fsx::lock_held(&overlay_paths(p).lock())
}

/// A command sent to a running overlay alone.
pub(crate) fn tell(p: &Paths, verb: &str) -> bool {
    if !alive(p) {
        return false;
    }
    let stamp = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.6fZ");
    fsx::append(&overlay_paths(p).cmd(), &format!("{stamp} {verb}\n")).is_ok()
}

/// Whether the overlay starts by itself: on a system with a panel, unless autoStart is
/// off. A config.json that is there and does not read is off.
pub(crate) fn auto_start_on(p: &Paths) -> bool {
    let here = here();
    if !here.windows && !here.mac {
        return false;
    }
    let config = p.config();
    if config.exists() && fsx::read_json(&config, FL).is_none() {
        return false;
    }
    read_overlay_config(&config, here, FL).is_some_and(|c| c.auto_start)
}

/// How a start went.
enum Start {
    Started,
    /// no exe for this version: what to do about it
    NoExe(String),
    Failed(String),
}

/// Why there is no overlay for `version` and what to do (the panel missing):
/// overlay.log's line and the fix alone.
pub(crate) fn missing(p: &Paths, version: &str) -> (String, String) {
    let want = launch::exe_path(p, version);
    let shown = want.display();
    let root = Path::new(&p.root);
    let repo = root.join("native/overlay/Cargo.toml").is_file();
    if cfg!(target_os = "macos") {
        let again = if repo {
            format!("Build it again from {}: sh native/stage-mac.sh", p.root)
        } else {
            "Reinstall the extension, or run install.ps1 again.".to_string()
        };
        let fix = if !want.is_file() {
            format!("The overlay's program is missing: {shown}. {again}")
        } else if !chatq_core::launch::runnable(&want) {
            format!("{shown} is not executable. Run: chmod 755 {shown}")
        } else {
            match chatq_overlay_collect::usage_fetch::proc::cli_version(&want, true) {
                None => format!(
                    "macOS did not run {shown}. If it was downloaded in a browser, run: xattr -d com.apple.quarantine {shown}"
                ),
                Some(says) => {
                    format!("{shown} is version {says}, this copy is {version}. {again}")
                }
            }
        };
        return (format!("no overlay for {version} - {fix}"), fix);
    }
    let others: Vec<String> = std::fs::read_dir(root.join("bin"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n != version && launch::exe_path(p, n).is_file())
        .collect();
    let fix = if repo {
        format!(
            "build and stage it from {}: powershell -File native\\stage.ps1",
            p.root
        )
    } else {
        format!("install the VS Code extension, or put chatq-overlay.exe at {shown}")
    };
    let had = if others.is_empty() {
        String::new()
    } else {
        format!(" and bin has {}", others.join(", "))
    };
    (
        format!("no overlay for {version} - {shown} is not there{had} - {fix}"),
        fix,
    )
}

/// A file of data/native written once a version, the time added.
fn note(path: &Path, mut fields: Map<String, Value>) {
    fields.insert(
        "at".into(),
        chatq_core::time::stamp_utc(chrono::Utc::now()).into(),
    );
    let _ = path.parent().map(std::fs::create_dir_all);
    let _ = fsx::save_text(path, &to_pretty(&Value::Object(fields)));
}

/// Written once a version and reason (data/native/panel-missing.json).
fn note_missing(p: &Paths, version: &str, why: &str) {
    let path = p.native_file("panel-missing.json");
    let was = fsx::read_json(&path, FL);
    if to_ps_string(get(was.as_ref(), "version")) == version
        && to_ps_string(get(was.as_ref(), "why")) == why
    {
        return;
    }
    let mut m = Map::new();
    m.insert("version".into(), version.into());
    m.insert("why".into(), why.into());
    note(&path, m);
    log(p, why);
}

fn log(p: &Paths, line: &str) {
    HostLog::new(overlay_paths(p).overlay_log()).line(line);
}

/// Once a version, config.json's ask for PowerShell's host or panel, which are
/// gone, is said.
fn ps_host_note(p: &Paths, version: &str) {
    let cfg = fsx::read_json(&p.config(), FL);
    let o = get(cfg.as_ref(), "overlay");
    let mut ask = Vec::new();
    let host = to_ps_string(get(o, "host")).to_lowercase();
    if host == "ps" || host == "shadow" {
        ask.push(format!("overlay.host {host}"));
    }
    if ieq(&to_ps_string(get(o, "panel")), "ps") {
        ask.push("overlay.panel ps".into());
    }
    if std::env::var("CHATQ_RUST_HOST").is_ok_and(|v| v == "0") {
        ask.push("CHATQ_RUST_HOST=0".into());
    }
    if ask.is_empty() {
        return;
    }
    let path = p.native_file("host-ps-said.json");
    let was = fsx::read_json(&path, FL);
    if to_ps_string(get(was.as_ref(), "version")) == version {
        return;
    }
    let mut m = Map::new();
    m.insert("version".into(), version.into());
    note(&path, m);
    let system = if cfg!(windows) {
        "on Windows since 0.12.0 - the Rust host, chatq-overlay.exe,"
    } else {
        "on a Mac - the Rust host, chatq-overlay,"
    };
    log(
        p,
        &format!(
            "{} is ignored {system} is the only host and panel here",
            ask.join(", ")
        ),
    );
}

fn version_of(p: &Paths) -> String {
    read_loader_version(&p.loader()).unwrap_or_else(|| crate::VERSION.to_string())
}

/// The start: the loader's version of the exe, given `--launch`, watched for a
/// second; its own launcher watches it after that.
fn start(p: &Paths) -> Start {
    let version = version_of(p);
    ps_host_note(p, &version);
    let Some(exe) = launch::wanted(&overlay_paths(p)) else {
        let (line, fix) = missing(p, &version);
        note_missing(p, &version, &line);
        return Start::NoExe(if cfg!(windows) {
            format!("cannot start the overlay: no chatq-overlay.exe for {version} - {fix}")
        } else {
            fix
        });
    };
    let exe = exe.to_string_lossy().into_owned();
    let args = ["--launch".to_string(), p.data.clone()];
    // Windows' own words are in `why`, which the extension looks for in
    // overlay.log
    let failed = |why: String| {
        let say = format!("The overlay did not start ({why}). See data/logs/overlay.log");
        log(p, &say);
        Start::Failed(say)
    };
    if let Some(r) = test_spawn(p, &exe, &args) {
        return match r {
            Ok(()) => Start::Started,
            Err(e) => failed(e.to_string()),
        };
    }
    let home = chatq_overlay_collect::paths::user_home();
    let child = match spawn::launch_kept(&exe, &args, &home.to_string_lossy(), &[]) {
        Ok(child) => child,
        Err(e) => return failed(e.to_string()),
    };
    spawn::wait_pid(child.pid(), LAUNCHER_WAIT);
    match child.code() {
        None | Some(0 | 5) => Start::Started,
        Some(4) if cfg!(windows) => Start::Started,
        Some(n) => failed(format!("its launcher ended with {n}")),
    }
}

pub(crate) fn closed_by_hand(p: &Paths) -> bool {
    let state = fsx::read_json(&overlay_paths(p).state(), FL);
    close::closed_by_hand(state.as_ref(), procs::sign_in_at())
}

/// The auto start: `started`, `running`, `off` or `failed`.
pub(super) fn auto(a: &Args) -> Result<Value, String> {
    let p = a.paths();
    let word = if !auto_start_on(&p) {
        "off"
    } else if alive(&p) {
        "running"
    } else if closed_by_hand(&p) {
        "off"
    } else {
        match start(&p) {
            Start::Started => "started",
            Start::NoExe(_) => "off",
            Start::Failed(why) => {
                log(&p, &format!("auto-start failed: {why}"));
                "failed"
            }
        }
    };
    Ok(json!({ "result": word }))
}

/// A close by hand and a hide lifted, the panel's other keys kept.
fn lift_close(p: &Paths) {
    let path = overlay_paths(p).state();
    let Some(Value::Object(mut s)) = fsx::read_json(&path, FL) else {
        return;
    };
    let hidden = s.get("hidden").is_some_and(|v| truthy(Some(v)));
    let closed = s.get("closedSignIn").is_some_and(|v| !v.is_null());
    if !hidden && !closed {
        return;
    }
    s.insert("hidden".into(), false.into());
    s.insert("closedSignIn".into(), Value::Null);
    let _ = fsx::save_text(&path, &to_pretty(&Value::Object(s)));
}

/// The lock waited for after a start: None once held, else what to say. A
/// Mac's launcher watches for longer than 10 s and then logs why it failed.
fn came_up(p: &Paths, log_was: u64) -> Option<String> {
    if std::env::var_os(crate::req::TEST_ROOT).is_some() {
        return None;
    }
    let tries = if cfg!(target_os = "macos") { 68 } else { 40 };
    for _ in 0..tries {
        std::thread::sleep(Duration::from_millis(250));
        if alive(p) {
            return None;
        }
        if cfg!(target_os = "macos")
            && let Some(why) = start_why(p, log_was)
        {
            return Some(format!(
                "the overlay did not start ({why}) - see data/logs/overlay.log"
            ));
        }
    }
    Some("the overlay did not start - data/logs/overlay.log may say why".into())
}

/// Why the start failed: the launcher's line past `from` bytes of
/// overlay.log.
fn start_why(p: &Paths, from: u64) -> Option<String> {
    let bytes = std::fs::read(overlay_paths(p).overlay_log()).ok()?;
    let from = usize::try_from(from).ok().filter(|f| *f <= bytes.len());
    let text = String::from_utf8_lossy(&bytes[from.unwrap_or(0)..]).into_owned();
    text.lines().rev().find_map(|l| {
        let l = l.trim_end().strip_suffix(") - cyberdeck tries again")?;
        let (_, why) = l.split_once("the Rust host did not start (")?;
        Some(why.to_string())
    })
}

/// `cyberdeck` with no switch: shown where it runs, else started.
pub(crate) fn open(a: &Args) -> Result<Value, String> {
    let p = a.paths();
    if tell(&p, "show") {
        return Ok(json!({ "result": "shown" }));
    }
    lift_close(&p);
    // asked for by name: the count of unclean starts goes (the host fuse)
    let _ = std::fs::remove_file(overlay_paths(&p).host_starts());
    let log_was = std::fs::metadata(overlay_paths(&p).overlay_log()).map_or(0, |m| m.len());
    let why = match start(&p) {
        Start::NoExe(why) | Start::Failed(why) => Some(why),
        Start::Started => came_up(&p, log_was),
    };
    Ok(match why {
        None => json!({ "result": "started" }),
        Some(why) => json!({ "result": "failed", "why": why }),
    })
}

/// `cyberdeck -Stop`: `closed`, `not yet` or `not running`.
pub(crate) fn stop(a: &Args) -> Result<Value, String> {
    let p = a.paths();
    if !alive(&p) {
        // not up: still closed by hand, so no auto start brings it back
        let kept = procs::sign_in_at()
            .is_some_and(|at| close::mark(&overlay_paths(&p).state(), at, FL).is_ok());
        return Ok(json!({ "result": "not running", "kept": kept }));
    }
    tell(&p, "stop");
    let until = std::time::Instant::now() + STOP_WAIT;
    while std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
        if !alive(&p) {
            return Ok(json!({ "result": "closed" }));
        }
    }
    Ok(json!({ "result": "not yet" }))
}

/// config.json's overlay keys set, as follows: an `overlay` that reads as
/// false (null, "", 0, false, an empty list) is replaced by an object; a list
/// of one is that one; any other value that is no object is left as it is, and
/// nothing is stored in it.
pub(crate) fn set_overlay(cfg: &mut Map<String, Value>, set: Vec<(&str, Value)>) {
    let mut all = Value::Object(std::mem::take(cfg));
    let mut o = match get(Some(&all), "overlay") {
        Some(v) if truthy(Some(v)) => v.clone(),
        _ => Value::Object(Map::new()),
    };
    if let Value::Array(a) = &mut o
        && a.len() == 1
    {
        o = a.remove(0);
    }
    if o.is_object() {
        for (key, value) in set {
            jobs::set_prop(&mut o, key, value);
        }
    }
    jobs::set_prop(&mut all, "overlay", o);
    if let Value::Object(all) = all {
        *cfg = all;
    }
}

/// `cyberdeck -AutoStart on|off|vscode`: the word vscode is kept as itself,
/// which every reader but a shell takes as on.
pub(super) fn autostart(a: &Args) -> Result<Value, String> {
    let value = a.value.to_lowercase();
    let set = match value.as_str() {
        "on" => Value::Bool(true),
        "off" => Value::Bool(false),
        "vscode" => Value::String("vscode".into()),
        _ => return Err("on, off or vscode".into()),
    };
    let p = a.paths();
    let act = ActEnv::new(p.clone(), FL, ZONE);
    actions::with_config(&act, |cfg| {
        set_overlay(cfg, vec![("autoStart", set)]);
        Ok(())
    })?;
    if value != "off" {
        let _ = close::clear(&overlay_paths(&p).state(), FL);
    }
    tell(&p, "reload");
    Ok(json!({ "result": value }))
}

/// Whether what runs, as it writes its version to `file`, is newer than the
/// copy asking. A version that cannot be read is not.
fn newer(file: &Path, ours: &str) -> bool {
    let said = to_ps_string(get(fsx::read_json(file, FL).as_ref(), "version"));
    match (clifind::parse_version(&said), clifind::parse_version(ours)) {
        (Some(a), Some(b)) => clifind::cmp_version(&a, &b).is_gt(),
        _ => false,
    }
}

/// A watcher running is still the old code: it hands over to one of this copy
/// after its current job, never in the middle of one. The overlay has no job
/// to finish and starts again now. Neither is asked onto an older version.
pub(super) fn restart_background(a: &Args) -> Result<Value, String> {
    let p = a.paths();
    let ours = version_of(&p);
    let (watcher, overlay) = restart_to(&p, &ours)?;
    Ok(json!({ "watcher": watcher, "overlay": overlay }))
}

/// [restart_background] for a copy of version `ours`: what each was told,
/// "asked", "newer" or "not running".
pub(crate) fn restart_to(p: &Paths, ours: &str) -> Result<(&'static str, &'static str), String> {
    let watcher = if !fsx::lock_held(&p.lock()) {
        "not running"
    } else if newer(&p.state(), ours) {
        "newer"
    } else {
        fsx::save_text(&p.restart(), "restart").map_err(|e| e.to_string())?;
        "asked"
    };
    let overlay = if !alive(p) {
        "not running"
    } else if newer(&p.overlay(), ours) {
        "newer"
    } else if tell(p, "restart") {
        "asked"
    } else {
        return Err("overlay-cmd cannot be written".into());
    };
    Ok((watcher, overlay))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Mac's `cyberdeck` says the reason its launcher logged since the
    /// start, never an older line's.
    #[test]
    fn the_launchers_reason_is_read_from_past_the_start() {
        let root = std::env::temp_dir().join(format!("chatq-why-{}", std::process::id()));
        let p = Paths::new(&root.to_string_lossy());
        let log = overlay_paths(&p).overlay_log();
        std::fs::create_dir_all(log.parent().unwrap()).unwrap();
        let line =
            |why: &str| format!("x  the Rust host did not start ({why}) - cyberdeck tries again\n");
        let old = line("a while ago");
        std::fs::write(&log, &old).unwrap();
        assert_eq!(start_why(&p, old.len() as u64), None);
        std::fs::write(&log, old.clone() + &line("it took no lock in 15 s")).unwrap();
        let why = start_why(&p, old.len() as u64);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(why.as_deref(), Some("it took no lock in 15 s"));
    }
}
