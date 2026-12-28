//! The host's life, around its passes: the lock, overlay.pid and the
//! commands as the PowerShell host takes them; host-starts.json, the
//! crash-loop guard on the host's starts; the loader's version; and the
//! relaunch, which starts this exe as the launcher ([super::launch]), so
//! that the next host is the exe of whichever version is then on disk -
//! and PowerShell's ([Start-ChatOverlayProcess](src/overlay.ps1)) where
//! that cannot be done.

use super::verbs;
use crate::paths::OverlayPaths;
use chatq_core::fsx;
use chatq_core::json::truthy;
use chatq_core::launch::{encode_command, join_path, ps_quote, read_loader_version};
use chatq_core::time::Flavour;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::File;
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

/// [Lock-ChatOverlay](src/overlay-host.ps1)'s tries and the gap between:
/// an overlay handing over lets go of the lock only as it exits.
pub const LOCK_TRIES: u32 = 5;
pub const LOCK_GAP: Duration = Duration::from_millis(200);
/// Unclean starts of one version in [FUSE_WINDOW_MS] after which the next
/// start gives up ([Starts::fuse_due]).
pub const FUSE_STARTS: usize = 3;
pub const FUSE_WINDOW_MS: i64 = 10 * 60 * 1000;
/// host-starts.json keeps this many.
const STARTS_KEPT: usize = 10;

/// The overlay's lock, as [Lock-ChatOverlay](src/overlay-host.ps1) takes it
/// (FileShare None): `tries` tries `gap` apart. Held while the file lives.
pub fn lock(path: &Path, tries: u32, gap: Duration) -> Option<File> {
    for t in 1..=tries {
        if let Ok(f) = fsx::try_lock(path) {
            return Some(f);
        }
        if t < tries {
            std::thread::sleep(gap);
        }
    }
    None
}

/// One start of the Rust host.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Start {
    pub pid: u32,
    pub version: String,
    /// epoch ms
    pub at: i64,
    /// it ended in order: a stop, a restart, a close
    pub clean: bool,
}

/// data/native/host-starts.json: the host's last starts. A start never
/// marked clean ended some other way - a crash, the watchdog, a kill.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Starts {
    pub starts: Vec<Start>,
    /// The [Starts::retry_at] of the blown fuse whose give-up page went to
    /// the phone ([crate::pager]): every shell, window or launcher that
    /// starts the host while it holds finds it and pages no more. Written
    /// where the drive lets it (a full one pages again, which is the safe
    /// side), and gone with the file, as `cyberdeck` deletes it.
    pub gave_up_paged: i64,
}

impl Starts {
    /// The file as it is; none where it is missing or unreadable.
    pub fn read(path: &Path) -> Starts {
        fsx::read_json(path, Flavour::Desktop)
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        fsx::save_text(path, &serde_json::to_string_pretty(self)?)
    }

    /// Starts of `version` in the last 10 minutes that never ended in order.
    pub fn unclean(&self, version: &str, now_ms: i64) -> usize {
        self.starts
            .iter()
            .filter(|s| {
                !s.clean && s.version == version && (0..FUSE_WINDOW_MS).contains(&(now_ms - s.at))
            })
            .count()
    }

    /// Whether this start is to give up: [FUSE_STARTS] unclean.
    pub fn fuse_due(&self, version: &str, now_ms: i64) -> bool {
        self.unclean(version, now_ms) >= FUSE_STARTS
    }

    /// When a start that gave up ([Starts::fuse_due]) may try again, epoch
    /// ms: once the [FUSE_STARTS]th newest of the unclean ones is past the
    /// 10 minutes. None where it is not due.
    pub fn retry_at(&self, version: &str, now_ms: i64) -> Option<i64> {
        if !self.fuse_due(version, now_ms) {
            return None;
        }
        let mut at: Vec<i64> = self
            .starts
            .iter()
            .filter(|s| {
                !s.clean && s.version == version && (0..FUSE_WINDOW_MS).contains(&(now_ms - s.at))
            })
            .map(|s| s.at)
            .collect();
        at.sort_unstable();
        Some(at[at.len() - FUSE_STARTS] + FUSE_WINDOW_MS)
    }

    /// This start, the last [STARTS_KEPT] kept.
    pub fn add(&mut self, pid: u32, version: &str, at: i64) {
        self.starts.push(Start {
            pid,
            version: version.into(),
            at,
            clean: false,
        });
        let over = self.starts.len().saturating_sub(STARTS_KEPT);
        self.starts.drain(..over);
    }

    /// The start of `pid` at `at` ended in order.
    pub fn clean(&mut self, pid: u32, at: i64) {
        for s in &mut self.starts {
            if s.pid == pid && s.at == at {
                s.clean = true;
            }
        }
    }
}

/// [Get-ChatqStamp](src/queue.ps1): UTC, `o`.
pub fn utc_stamp(t: chrono::DateTime<chrono::Utc>) -> String {
    format!(
        "{}.{:07}Z",
        t.format("%Y-%m-%dT%H:%M:%S"),
        t.timestamp_subsec_nanos() % 1_000_000_000 / 100
    )
}

/// What shells and the panel asked for since the last look, taken as
/// [Receive-ChatOverlayCommands](src/overlay-data.ps1) takes them: the file
/// renamed to `overlay-cmd.<pid>` first, read, deleted; its lines read as
/// [verbs::read] reads them. A file that cannot be taken is left, tried
/// again at each look and said once, and [Commands::waiting] does not wake
/// for it.
#[derive(Debug, Default)]
pub struct Commands {
    pub stuck: bool,
}

impl Commands {
    /// The lines' verbs, each with its words one space apart. `said` takes
    /// the line for the log when the file cannot be taken.
    pub fn take(
        &mut self,
        paths: &OverlayPaths,
        now_ms: i64,
        fl: Flavour,
        said: &mut dyn FnMut(String),
    ) -> Vec<String> {
        let p = paths.cmd();
        if !p.exists() {
            self.stuck = false;
            return Vec::new();
        }
        let mut take = p.clone().into_os_string();
        take.push(format!(".{}", std::process::id()));
        let take = std::path::PathBuf::from(take);
        let _ = std::fs::remove_file(&take);
        if let Err(e) = std::fs::rename(&p, &take) {
            if !self.stuck {
                said(format!(
                    "overlay-cmd cannot be taken - tried again each pass: {e}"
                ));
            }
            self.stuck = true;
            return Vec::new();
        }
        self.stuck = false;
        let text = std::fs::read(&take)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default();
        let _ = std::fs::remove_file(&take);
        verbs::read(&text, now_ms, fl)
    }

    /// A verb in overlay-cmd for the next look, as the waits between passes
    /// look for one ([Test-ChatOverlayCmdWaiting](src/overlay-data.ps1)).
    pub fn waiting(&self, paths: &OverlayPaths) -> bool {
        !self.stuck && paths.cmd().is_file()
    }
}

/// The version the loader on disk says, where it differs from `mine`: the
/// host's one cue to restart onto new code (SPEC 3.10). None where the
/// file cannot be read or holds no version.
pub fn new_version(paths: &OverlayPaths, mine: &str) -> Option<String> {
    read_loader_version(&paths.script()).filter(|v| v != mine)
}

/// [Test-ChatOverlayCodeChanged](src/overlay-data.ps1)'s timing, on the
/// loader's version in place of its code stamp: a look once in `every`,
/// every call once a new version is seen, and due only once that version
/// has held `hold`, as an update part way through copying would restart
/// it on half of each.
#[derive(Clone, Debug)]
pub struct VersionLook {
    every: Duration,
    hold: Duration,
    /// `CodeLookAt`
    at: Instant,
    /// `CodeSeen`, `CodeSeenAt`
    seen: Option<(String, Instant)>,
    /// the next call looks whatever `every` says ([VersionLook::soon])
    soon: bool,
}

impl VersionLook {
    /// As the host starts at `now`: the first look `every` on.
    pub fn new(every: Duration, hold: Duration, now: Instant) -> VersionLook {
        VersionLook {
            every,
            hold,
            at: now,
            seen: None,
            soon: false,
        }
    }

    /// A step refused this host's version ([refused]): the code on disk is
    /// another, so the next call looks at once rather than up to `every`
    /// on - each step meanwhile would be refused the same.
    pub fn soon(&mut self) {
        self.soon = true;
    }

    /// At `now`, `read` giving a version not the host's ([new_version]):
    /// the version to restart on, once due.
    pub fn due(&mut self, now: Instant, read: impl FnOnce() -> Option<String>) -> Option<String> {
        if self.seen.is_none() && !self.soon && now.duration_since(self.at) < self.every {
            return None;
        }
        self.soon = false;
        self.at = now;
        let Some(v) = read() else {
            self.seen = None;
            return None;
        };
        match &self.seen {
            Some((s, t)) if *s == v => (now.duration_since(*t) >= self.hold).then_some(v),
            _ => {
                self.seen = Some((v, now));
                None
            }
        }
    }
}

/// A step's failure, as `helper step <reason>` or its `<reason>`, that is
/// the step refusing this host's version (`version X is not Y`,
/// Invoke-ChatOverlayStep): the code on disk is not the code running.
pub fn refused(why: &str) -> bool {
    why.strip_prefix("helper step ")
        .unwrap_or(why)
        .strip_prefix("failed: version ")
        .is_some_and(|r| r.contains(" is not "))
}

/// A restart onto new code while something is under way: held, said once,
/// and taken anyway once held `max` - a pointer left on the panel, or a
/// flag that never clears, must not keep a host on old code that every
/// step refuses.
#[derive(Clone, Debug, Default)]
pub struct CodeHold {
    /// the version held, and since when
    since: Option<(String, Instant)>,
}

impl CodeHold {
    /// The code on disk due at `v` at `now`, `who` what is under way (empty
    /// for nothing): whether to restart now, and the line to log.
    pub fn due(
        &mut self,
        v: &str,
        who: &[&str],
        now: Instant,
        max: Duration,
    ) -> (bool, Option<String>) {
        if who.is_empty() {
            self.since = None;
            return (
                true,
                Some(format!("the code on disk is {v} - restarting on it")),
            );
        }
        let who = who.join(", ");
        match &self.since {
            Some((s, t)) if s == v => {
                let held = now.duration_since(*t);
                if held < max {
                    return (false, None);
                }
                let line = format!(
                    "the code on disk is {v} - held {} min by {who}, restarting anyway",
                    held.as_secs() / 60
                );
                (true, Some(line))
            }
            _ => {
                self.since = Some((v.to_string(), now));
                (
                    false,
                    Some(format!(
                        "the code on disk is {v} - waiting: {who} under way"
                    )),
                )
            }
        }
    }

    /// No new code due: nothing held.
    pub fn clear(&mut self) {
        self.since = None;
    }
}

/// Test-ChatOverlayUiUnderWay (removed in 0.12.0): the panel says
/// something is under way, in a word under 10 s old.
pub fn under_way(ui: Option<&Value>, now_ms: i64) -> bool {
    let Some(ui) = ui else { return false };
    if !truthy(ui.get("underWay")) {
        return false;
    }
    let Some(at) = ui.get("at").and_then(Value::as_f64) else {
        return false;
    };
    let age = now_ms - at as i64;
    (-2000..10_000).contains(&age)
}

/// The short PowerShell that starts the next host: the loader, then
/// [Start-ChatOverlayProcess](src/overlay.ps1), then it ends. CHATQ_OVERLAY,
/// as [Get-ChatOverlayLaunch](src/overlay.ps1) sets it, keeps the loader
/// from starting anything of its own; a failure goes to overlay.log.
/// `open`: the console asked for (`--open console`) and not yet opened,
/// handed on as `-Open`. It is the loader on disk that finds the exe, so
/// after an update the next host is the new version's.
pub fn relaunch_command(paths: &OverlayPaths, open: bool) -> String {
    let script = paths.script().to_string_lossy().into_owned();
    let logs = paths.core.logs.clone();
    let log = paths.overlay_log().to_string_lossy().into_owned();
    let open = if open { " -Open 'console'" } else { "" };
    format!(
        "$env:CHATQ_OVERLAY='1'; try {{ . {}; [void](Start-ChatOverlayProcess{open}) }} catch {{ try {{ [void][IO.Directory]::CreateDirectory({}); \
         [IO.File]::AppendAllText({}, (Get-Date).ToString('o') + '  overlay failed to start: ' + $_.Exception.Message + [char]10) }} catch {{}} }}",
        ps_quote(&script),
        ps_quote(&logs),
        ps_quote(&log)
    )
}

/// Windows PowerShell, as [Get-ChatOverlayLaunch](src/overlay.ps1) finds it.
pub fn powershell_exe() -> String {
    powershell_exe_of(std::env::var("SystemRoot").ok().as_deref())
}

/// [powershell_exe] under `root`, SystemRoot as given: `C:\Windows` for
/// none, joined as Join-Path joins it.
pub fn powershell_exe_of(root: Option<&str>) -> String {
    let root = root.filter(|s| !s.is_empty()).unwrap_or(r"C:\Windows");
    join_path(
        root,
        r"System32\WindowsPowerShell\v1.0\powershell.exe",
        '\\',
    )
}

/// Whether the launcher is this exe: unless CHATQ_ENGINE_LAUNCH, `engine`,
/// says `ps`.
pub fn launch_native(engine: Option<&str>) -> bool {
    !engine.is_some_and(|e| e.trim().eq_ignore_ascii_case("ps"))
}

/// The launcher's words ([super::launch::relaunch]): `pid` is the host it
/// waits for.
pub fn relaunch_words(data: &str, pid: u32, open: bool) -> Vec<String> {
    let mut w = vec![
        "--relaunch".to_string(),
        data.into(),
        "--pid".into(),
        pid.to_string(),
    ];
    if open {
        w.extend(["--open".into(), "console".into()]);
    }
    w
}

/// Starts the next host and leaves: this exe as `--relaunch`, which waits
/// for this process to go; [relaunch_ps] under CHATQ_ENGINE_LAUNCH=ps, where
/// the launcher cannot be started, and on a system that is neither Windows
/// nor a Mac.
/// CHATQ_OVERLAY goes with it, as the host PowerShell started here had it.
pub fn relaunch(paths: &OverlayPaths, open: bool) -> io::Result<()> {
    use std::process::{Command, Stdio};
    let engine = std::env::var("CHATQ_ENGINE_LAUNCH").ok();
    if cfg!(any(windows, target_os = "macos"))
        && launch_native(engine.as_deref())
        && let Ok(exe) = std::env::current_exe()
        && Command::new(exe)
            .args(relaunch_words(&paths.core.data, std::process::id(), open))
            .env("CHATQ_OVERLAY", "1")
            .current_dir(crate::paths::user_home())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
    {
        return Ok(());
    }
    relaunch_ps(paths, open)
}

/// Starts [relaunch_command] in a PowerShell with no window, in the user's
/// home, and leaves it: it outlives this process.
pub fn relaunch_ps(paths: &OverlayPaths, open: bool) -> io::Result<()> {
    ps_command(paths, open).spawn().map(drop)
}

/// [relaunch_ps] under CHATQ_ENGINE_LAUNCH=ps, so that it cannot choose this
/// exe again: a Mac's way out of a Rust host that did not start. The host it
/// starts inherits it, and so restarts as PowerShell's until a shell starts
/// an overlay afresh.
pub fn relaunch_ps_forced(paths: &OverlayPaths, open: bool) -> io::Result<()> {
    forced_command(paths, open).spawn().map(drop)
}

fn forced_command(paths: &OverlayPaths, open: bool) -> std::process::Command {
    let mut c = ps_command(paths, open);
    c.env("CHATQ_ENGINE_LAUNCH", "ps");
    c
}

/// Windows PowerShell on Windows; elsewhere the steps' own
/// ([super::act::step_ps]), pwsh 7 being all a Mac has.
fn ps_command(paths: &OverlayPaths, open: bool) -> std::process::Command {
    use std::process::{Command, Stdio};
    let exe = if cfg!(windows) {
        powershell_exe()
    } else {
        super::act::step_ps(&paths.core.config(), chatq_core::time::Flavour::Core)
    };
    let mut c = Command::new(exe);
    c.args(["-NoProfile", "-NonInteractive", "-EncodedCommand"])
        .arg(encode_command(&relaunch_command(paths, open)))
        .current_dir(crate::paths::user_home())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = super::super::test_data().join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn three_unclean_starts_of_one_version_in_10_minutes_make_the_start_give_up() {
        let min = 60_000;
        let now = 100 * min;
        let mut s = Starts::default();
        s.add(1, "0.11.22", now - 9 * min);
        s.add(2, "0.11.22", now - 5 * min);
        assert!(!s.fuse_due("0.11.22", now));
        s.add(3, "0.11.22", now - min);
        assert!(s.fuse_due("0.11.22", now));
        // another version's count for nothing: the guard is the version's
        assert!(!s.fuse_due("0.11.23", now));
        // it may try again once the oldest of the three is 10 minutes old
        assert_eq!(s.retry_at("0.11.22", now), Some(now + min));
        assert_eq!(s.retry_at("0.11.23", now), None);
        // a clean end is no strike
        s.clean(2, now - 5 * min);
        assert!(!s.fuse_due("0.11.22", now));
        assert_eq!(s.retry_at("0.11.22", now), None);
        // nor a start past the 10 minutes
        s.add(4, "0.11.22", now - 11 * min);
        assert_eq!(s.unclean("0.11.22", now), 2);
    }

    #[test]
    fn the_starts_keep_their_last_ten_and_round_trip() {
        let d = dir("collect-host-starts");
        let p = d.join("native").join("host-starts.json");
        assert_eq!(Starts::read(&p), Starts::default());
        let mut s = Starts::default();
        for i in 0..12 {
            s.add(i, "v", i64::from(i));
        }
        assert_eq!(s.starts.len(), 10);
        assert_eq!(s.starts[0].pid, 2);
        s.clean(11, 11);
        s.save(&p).unwrap();
        let back = Starts::read(&p);
        assert_eq!(back, s);
        assert!(back.starts[9].clean);
        // a file in no shape is none
        std::fs::write(&p, "[1,2").unwrap();
        assert_eq!(Starts::read(&p), Starts::default());
    }

    #[test]
    fn commands_are_taken_once_and_the_file_goes() {
        let d = dir("collect-host-cmd");
        let paths = OverlayPaths::from_data(&d.join("data").to_string_lossy());
        std::fs::create_dir_all(paths.data()).unwrap();
        let mut c = Commands::default();
        let mut said = Vec::new();
        let now = chrono::Utc::now();
        assert!(
            c.take(&paths, now.timestamp_millis(), Flavour::Desktop, &mut |l| {
                said.push(l)
            })
            .is_empty()
        );
        assert!(!c.waiting(&paths));
        let stamp = utc_stamp(now);
        std::fs::write(paths.cmd(), format!("{stamp} reload\n{stamp} stop\n")).unwrap();
        assert!(c.waiting(&paths));
        assert_eq!(
            c.take(&paths, now.timestamp_millis(), Flavour::Desktop, &mut |l| {
                said.push(l)
            }),
            vec!["reload".to_string(), "stop".into()]
        );
        assert!(!paths.cmd().exists());
        assert!(!c.waiting(&paths));
        assert!(said.is_empty());
        let left = std::fs::read_dir(paths.data()).unwrap().count();
        assert_eq!(left, 0, "overlay-cmd.<pid> is deleted once read");
    }

    #[test]
    fn a_version_on_disk_not_the_hosts_is_new() {
        let d = dir("collect-host-version");
        let paths = OverlayPaths::from_data(&d.join("data").to_string_lossy());
        assert_eq!(new_version(&paths, "0.11.22"), None);
        std::fs::write(paths.script(), "# x\r\n$script:ChatVersion = '0.11.22'\r\n").unwrap();
        assert_eq!(new_version(&paths, "0.11.22"), None);
        std::fs::write(paths.script(), "$script:ChatVersion = '0.11.23'\n").unwrap();
        assert_eq!(new_version(&paths, "0.11.22"), Some("0.11.23".into()));
    }

    #[test]
    fn a_new_version_is_due_once_it_has_held_still_and_looked_at_a_minute_apart() {
        let t0 = Instant::now();
        let s = |n: u64| t0 + Duration::from_secs(n);
        let mut l = VersionLook::new(Duration::from_secs(60), Duration::from_secs(5), t0);
        let mut reads = 0;
        let mut look = |l: &mut VersionLook, at, v: Option<&str>| {
            l.due(at, || {
                reads += 1;
                v.map(String::from)
            })
        };
        // none before the minute; then once a minute while nothing is new
        assert_eq!(look(&mut l, s(59), Some("1")), None);
        assert_eq!(look(&mut l, s(60), None), None);
        assert_eq!(look(&mut l, s(100), Some("1")), None);
        // seen at 120: looked at every call, due 5 s on
        assert_eq!(look(&mut l, s(120), Some("1")), None);
        assert_eq!(look(&mut l, s(122), Some("1")), None);
        // a change again starts the 5 s afresh
        assert_eq!(look(&mut l, s(124), Some("2")), None);
        assert_eq!(look(&mut l, s(128), Some("2")), None);
        assert_eq!(look(&mut l, s(129), Some("2")), Some("2".into()));
        drop(look);
        assert_eq!(reads, 6);
        // back to the host's own: the sighting is gone, a minute's wait again
        let mut l = VersionLook::new(Duration::from_secs(60), Duration::from_secs(5), t0);
        assert_eq!(l.due(s(60), || Some("1".into())), None);
        assert_eq!(l.due(s(61), || None), None);
        assert_eq!(l.due(s(70), || panic!("not looked at")), None);
    }

    #[test]
    fn a_refused_version_has_the_next_call_look_at_once() {
        let t0 = Instant::now();
        let s = |n: u64| t0 + Duration::from_secs(n);
        let mut l = VersionLook::new(Duration::from_secs(60), Duration::from_secs(5), t0);
        assert_eq!(l.due(s(10), || panic!("not looked at")), None);
        l.soon();
        // looked at once, then the minute's wait again with nothing new
        assert_eq!(l.due(s(11), || None), None);
        assert_eq!(l.due(s(12), || panic!("not looked at")), None);
        // a version seen on the refusal's look is due 5 s on, as any
        l.soon();
        assert_eq!(l.due(s(13), || Some("2".into())), None);
        assert_eq!(l.due(s(18), || Some("2".into())), Some("2".into()));
    }

    #[test]
    fn a_refusal_is_a_version_step_failure_alone() {
        assert!(refused(
            "helper step failed: version 0.11.36 is not 0.11.35"
        ));
        assert!(refused("failed: version 0.1 is not 0.2"));
        assert!(!refused("helper step failed: boom"));
        assert!(!refused("helper step did not load (exit 3)"));
        assert!(!refused("failed: version 2 of the file"));
    }

    #[test]
    fn a_code_restart_held_is_said_once_and_taken_after_the_bound() {
        let t0 = Instant::now();
        let m = |n: u64| t0 + Duration::from_secs(n * 60);
        let max = Duration::from_secs(600);
        let mut h = CodeHold::default();
        // nothing under way: at once
        assert_eq!(
            h.due("2", &[], t0, max),
            (
                true,
                Some("the code on disk is 2 - restarting on it".into())
            )
        );
        // held: said once, then quiet until the 10 minutes are up
        assert_eq!(
            h.due("2", &["the panel"], m(0), max),
            (
                false,
                Some("the code on disk is 2 - waiting: the panel under way".into())
            )
        );
        assert_eq!(h.due("2", &["the panel"], m(5), max), (false, None));
        assert_eq!(h.due("2", &["the console"], m(9), max), (false, None));
        assert_eq!(
            h.due("2", &["the panel", "the console"], m(10), max),
            (
                true,
                Some(
                    "the code on disk is 2 - held 10 min by the panel, the console, restarting anyway"
                        .into()
                )
            )
        );
        // a newer version starts the hold afresh; cleared, so does the same
        let mut h = CodeHold::default();
        assert!(h.due("2", &["the panel"], m(0), max).1.is_some());
        assert!(h.due("3", &["the panel"], m(9), max).1.is_some());
        assert!(!h.due("3", &["the panel"], m(18), max).0);
        h.clear();
        assert!(h.due("3", &["the panel"], m(19), max).1.is_some());
        // no longer under way: the restart is the plain one
        assert!(h.due("3", &[], m(20), max).0);
    }

    #[test]
    fn under_way_is_a_fresh_word_alone() {
        let now = 1_000_000;
        assert!(under_way(
            Some(&json!({ "underWay": true, "at": now - 9_000 })),
            now
        ));
        assert!(!under_way(
            Some(&json!({ "underWay": true, "at": now - 10_000 })),
            now
        ));
        assert!(!under_way(
            Some(&json!({ "underWay": false, "at": now })),
            now
        ));
        assert!(!under_way(Some(&json!({ "underWay": true })), now));
        assert!(!under_way(None, now));
    }

    #[test]
    fn the_relaunch_starts_this_exe_as_the_launcher_unless_ps_is_asked() {
        assert!(launch_native(None));
        assert!(launch_native(Some("")));
        assert!(launch_native(Some("native")));
        assert!(!launch_native(Some("ps")));
        assert!(!launch_native(Some(" PS ")));
        assert_eq!(
            relaunch_words(r"C:\t\data", 7, false),
            ["--relaunch", r"C:\t\data", "--pid", "7"]
        );
        assert_eq!(
            relaunch_words(r"C:\t\data", 7, true)[4..],
            ["--open", "console"]
        );
    }

    #[test]
    fn the_relaunch_loads_the_loader_and_runs_the_launcher() {
        let paths = OverlayPaths::from_data(r"C:\it's\data");
        let c = relaunch_command(&paths, false);
        assert!(c.starts_with("$env:CHATQ_OVERLAY='1'; try { . 'C:"), "{c}");
        assert!(c.contains("it''s"), "{c}");
        assert!(
            c.contains("; [void](Start-ChatOverlayProcess) } catch {"),
            "{c}"
        );
        assert!(c.contains("'  overlay failed to start: '"), "{c}");
        // no PowerShell host to hand over to, no WPF panel to ask for
        assert!(!c.contains("CHATQ_RUST_HOST") && !c.contains("-Wpf"), "{c}");
        // the console asked for and not yet opened, handed on
        let o = relaunch_command(&paths, true);
        assert!(
            o.contains("[void](Start-ChatOverlayProcess -Open 'console') }"),
            "{o}"
        );
        assert!(powershell_exe().ends_with(r"\System32\WindowsPowerShell\v1.0\powershell.exe"));
    }

    #[test]
    fn the_forced_relaunch_alone_cannot_choose_this_exe() {
        let paths = OverlayPaths::from_data(r"C:\t\data");
        let engine = |c: &std::process::Command| {
            c.get_envs()
                .find(|(k, _)| *k == "CHATQ_ENGINE_LAUNCH")
                .and_then(|(_, v)| v.map(|v| v.to_os_string()))
        };
        assert_eq!(engine(&ps_command(&paths, false)), None);
        let c = forced_command(&paths, false);
        assert_eq!(engine(&c), Some("ps".into()));
        assert!(!launch_native(Some("ps")));
        assert_eq!(c.get_args().count(), 4);
    }

    #[test]
    fn a_held_lock_is_not_taken() {
        let d = dir("collect-host-lock");
        let p = d.join("overlay.lock");
        let held = lock(&p, 1, LOCK_GAP).unwrap();
        let t = std::time::Instant::now();
        assert!(lock(&p, 2, Duration::from_millis(50)).is_none());
        assert!(t.elapsed() >= Duration::from_millis(50));
        drop(held);
        assert!(lock(&p, 1, LOCK_GAP).is_some());
    }

    /// The lock against PowerShell's own: a Windows PowerShell that holds it
    /// as Lock-ChatOverlay does keeps the host out, and the host's keeps
    /// that PowerShell's open from taking it.
    #[cfg(windows)]
    #[test]
    fn the_lock_excludes_powershells_and_powershells_excludes_it() {
        use std::process::{Command, Stdio};
        let d = dir("collect-host-lock-ps");
        let p = d.join("overlay.lock");
        let q = ps_quote(&p.to_string_lossy());
        let ready = d.join("ready");
        let rq = ps_quote(&ready.to_string_lossy());
        let hold = format!(
            "$l = [System.IO.File]::Open({q}, 'OpenOrCreate', 'ReadWrite', 'None'); \
             [IO.File]::WriteAllText({rq}, 'x'); Start-Sleep -Seconds 4; $l.Dispose()"
        );
        let mut ps = Command::new(powershell_exe())
            .args(["-NoProfile", "-NonInteractive", "-Command", &hold])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let until = std::time::Instant::now() + Duration::from_secs(30);
        while !ready.exists() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(ready.exists(), "PowerShell never took the lock");
        assert!(lock(&p, 2, Duration::from_millis(100)).is_none());
        assert!(fsx::lock_held(&p));
        let _ = ps.wait();
        let held = lock(&p, LOCK_TRIES, LOCK_GAP).expect("free once PowerShell let go");
        let probe = format!(
            "try {{ $l = [System.IO.File]::Open({q}, 'OpenOrCreate', 'ReadWrite', 'None'); $l.Dispose(); exit 0 }} catch {{ exit 9 }}"
        );
        let code = Command::new(powershell_exe())
            .args(["-NoProfile", "-NonInteractive", "-Command", &probe])
            .stdin(Stdio::null())
            .status()
            .unwrap()
            .code();
        assert_eq!(code, Some(9), "PowerShell took the lock the host holds");
        drop(held);
    }
}
