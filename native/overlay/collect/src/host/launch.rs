//! The overlay's launcher: a short process of this exe that starts the host
//! and watches it until it holds `overlay.lock` or ends, as
//! [Watch-ChatOverlayRustStart](src/overlay.ps1) does from a hidden
//! PowerShell. A process of its own at a restart too, not the ending host:
//! the watchdog's host still holds the lock and has a stuck thread, so
//! something must outlive it, and the next version's exe may lack the verb
//! or be blocked, which the old one can see and hand over.
//!
//! Nothing started yet: hand over to PowerShell. Something started and
//! died: log it here. On a Mac, where PowerShell has a host of its own, one
//! that died or hung before it took the lock has that one started in its
//! place, so an opted-in Mac is not left with no overlay.

use super::{HostLog, close, life};
use crate::config::{Plat, overlay_config};
use crate::paths::{OverlayPaths, user_home};
use crate::sys::spawn;
use crate::usage_fetch::proc::cli_version;
use chatq_core::json;
use chatq_core::launch::{TARGET, read_loader_version, runnable};
use chatq_core::paths::{Paths, join};
use chatq_core::time::Flavour;
use chatq_core::{fsx, json::to_ps_string};
use serde_json::Value;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// `$script:ChatOverlayRustWatchMs`
pub const WATCH: Duration = Duration::from_secs(15);
pub const STEP: Duration = Duration::from_millis(100);
/// How long a restart waits for the ending host to go.
pub const PID_WAIT: Duration = Duration::from_secs(10);

/// A good start, or handed over to PowerShell.
pub const DONE: i32 = 0;
/// `--launch` started nothing: Start-ChatOverlayLauncher starts it the old
/// way, which logs Windows' own words.
pub const NOT_SPAWNED: i32 = 1;
/// The host did not start, and the line is in overlay.log. Not 1, which a
/// killed process returns too.
pub const NOT_STARTED: i32 = 4;
/// The launcher failed after it had started the host: PowerShell must not
/// start a second one.
pub const BROKE: i32 = 5;

/// The exe's file name on this system.
pub const LEAF: &str = if cfg!(windows) {
    "chatq-overlay.exe"
} else {
    "chatq-overlay"
};

/// bin/<version>/<TARGET>/[LEAF] under the root, whether there or not. Not
/// `bin/current`, which may hold another version.
pub fn exe_path(p: &Paths, version: &str) -> PathBuf {
    PathBuf::from(join(
        &join(&join(&join(&p.root, "bin"), version), TARGET),
        LEAF,
    ))
}

/// [Get-ChatOverlayPanelExe](src/overlay.ps1) for a restart: the version the
/// loader on disk says, its exe there. None where either is not: PowerShell
/// has a version of its own to fall back on, and says what is missing. On
/// Unix it needs its exec bit too; on a Mac it must also say that version to
/// `--version`, and on one that no longer asks for this host it is None as
/// well, and PowerShell starts its own.
pub fn wanted(paths: &OverlayPaths) -> Option<PathBuf> {
    wanted_on(paths, cfg!(target_os = "macos"), &|exe| {
        cli_version(exe, true)
    })
}

/// [wanted] with the system named, and with what an exe `says` its version
/// is.
fn wanted_on(
    paths: &OverlayPaths,
    mac: bool,
    says: &dyn Fn(&Path) -> Option<String>,
) -> Option<PathBuf> {
    if mac && !opted_in(paths) {
        return None;
    }
    let version = read_loader_version(&paths.script())?;
    let exe = exe_path(&paths.core, &version);
    // a Mac's exe may be put there by hand, and the host one of another
    // version starts restarts on the loader's for ever
    let ok = runnable(&exe) && (!mac || says(&exe).as_deref() == Some(version.as_str()));
    ok.then_some(exe)
}

/// A Mac's `overlay.host` is `rust`. An unreadable config is no.
fn opted_in(paths: &OverlayPaths) -> bool {
    let mac = Plat {
        windows: false,
        mac: true,
    };
    fsx::read_json(&paths.core.config(), Flavour::Core)
        .and_then(|cfg| overlay_config(&cfg, mac, Flavour::Core))
        .is_some_and(|c| c.host == "rust")
}

/// [Get-ChatOverlayRustArgs](src/overlay.ps1) as words.
pub fn host_words(data: &str, open: bool) -> Vec<String> {
    let mut w = vec!["--host".to_string(), data.trim_end_matches('\\').into()];
    if open {
        w.extend(["--open".into(), "console".into()]);
    }
    w
}

/// What a started host is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Running,
    Exited(i32),
}

/// The started host as [wait] sees it.
pub trait Started {
    fn pid(&self) -> u32;
    fn look(&mut self) -> Look;
    fn kill(&mut self);
}

impl Started for spawn::Kept {
    fn pid(&self) -> u32 {
        spawn::Kept::pid(self)
    }
    fn look(&mut self) -> Look {
        self.code().map_or(Look::Running, Look::Exited)
    }
    fn kill(&mut self) {
        spawn::Kept::kill(self)
    }
}

/// Whether host-starts.json has a start of `pid`. Each pid is compared as
/// text, as PowerShell does; [life::Starts::read] would drop the whole list
/// for one bad field.
fn counted(starts: &Path, pid: u32) -> bool {
    let v = fsx::read_json(starts, Flavour::Desktop);
    let rows = match json::get(v.as_ref(), "starts") {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(one) => vec![one],
        None => Vec::new(),
    };
    let pid = pid.to_string();
    rows.iter()
        .any(|r| to_ps_string(json::get(Some(r), "pid")) == pid)
}

/// [Wait-ChatOverlayRustStart](src/overlay.ps1): None where the start is
/// good, else why not. Good: the lock is held (by it, or by a host already
/// running), it exited 0, or it exited otherwise after writing its start to
/// host-starts.json, which its own count has. One that takes no lock within
/// `limit` is killed.
pub fn wait(
    c: &mut dyn Started,
    held: &dyn Fn() -> bool,
    starts: &Path,
    limit: Duration,
) -> Option<String> {
    let until = Instant::now() + limit;
    loop {
        if held() {
            return None;
        }
        if let Look::Exited(code) = c.look() {
            if code == 0 || counted(starts, c.pid()) {
                return None;
            }
            return Some(format!("it exited ({code}) before it took the lock"));
        }
        if Instant::now() >= until {
            break;
        }
        std::thread::sleep(STEP);
    }
    c.kill();
    // [Math]::Round($Ms / 1000, 1)
    let s = (limit.as_millis() as f64 / 100.0).round_ties_even() / 10.0;
    Some(format!("it took no lock in {s} s"))
}

/// The line [Watch-ChatOverlayRustStart](src/overlay.ps1) logs.
pub fn failed_line(why: &str) -> String {
    format!("the Rust host did not start ({why}) - cyberdeck tries again")
}

/// The same where PowerShell's overlay follows at once, a Mac's.
fn instead_line(why: &str) -> String {
    format!("the Rust host did not start ({why}) - PowerShell's overlay is started instead")
}

/// The host started from `exe`, hidden, in your home folder. Without
/// PSModulePath: a pwsh 7 caller's would reach every Windows PowerShell the
/// host starts, which builds its own where it has none.
fn start(exe: &Path, data: &str, open: bool) -> io::Result<spawn::Kept> {
    spawn::launch_kept(
        &exe.to_string_lossy(),
        &host_words(data, open),
        &user_home().to_string_lossy(),
        &["PSModulePath"],
    )
}

/// The watch of a host already started: nothing past here may send the
/// caller back to the old way, a panic included.
fn watch(paths: &OverlayPaths, child: &mut dyn Started, open: bool) -> i32 {
    watch_on(paths, child, cfg!(target_os = "macos"), &|| {
        life::relaunch_ps_forced(paths, open)
    })
}

/// [watch] with the system named. On a `mac` a host that did not start -
/// gone by now, [wait] having ended one that hung - has `fallback` start
/// PowerShell's, unless someone holds the lock. The exit stays
/// [NOT_STARTED]: PowerShell must not start one as well.
fn watch_on(
    paths: &OverlayPaths,
    child: &mut dyn Started,
    mac: bool,
    fallback: &dyn Fn() -> io::Result<()>,
) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let held = || fsx::lock_held(&paths.lock());
        match wait(child, &held, &paths.host_starts(), WATCH) {
            None => DONE,
            Some(why) => {
                let log = HostLog::new(paths.overlay_log());
                let instead = mac && !held();
                log.line(&if instead {
                    instead_line(&why)
                } else {
                    failed_line(&why)
                });
                if instead && let Err(e) = fallback() {
                    log.line(&format!("the next overlay did not start: {e}"));
                }
                NOT_STARTED
            }
        }
    }))
    .unwrap_or(BROKE)
}

/// The restart through PowerShell, where this exe cannot do it.
fn hand_over(paths: &OverlayPaths, open: bool) -> i32 {
    match life::relaunch_ps(paths, open) {
        Ok(()) => DONE,
        Err(e) => {
            HostLog::new(paths.overlay_log()).line(&format!("the next overlay did not start: {e}"));
            NOT_STARTED
        }
    }
}

/// `--launch`: starts this exe as the host and watches it. The shell picked
/// the exe it runs, so that is the one to start.
pub fn launch(data: &str, open: bool) -> i32 {
    let paths = OverlayPaths::from_data(data);
    let child = std::env::current_exe().and_then(|exe| start(&exe, data, open));
    match child {
        Ok(mut child) => watch(&paths, &mut child, open),
        Err(_) => NOT_SPAWNED,
    }
}

/// `--relaunch`: waits for the ending host `pid` to go, then starts the exe
/// of the version the loader names and watches it.
pub fn relaunch(data: &str, pid: u32, open: bool) -> i32 {
    let paths = OverlayPaths::from_data(data);
    spawn::wait_pid(pid, PID_WAIT);
    start_wanted(&paths, data, open)
}

/// The exe of the version the loader names, started and watched.
fn start_wanted(paths: &OverlayPaths, data: &str, open: bool) -> i32 {
    let Some(exe) = wanted(paths) else {
        return hand_over(paths, open);
    };
    match start(&exe, data, open) {
        Ok(mut child) => watch(paths, &mut child, open),
        // PowerShell tries once more, and logs Windows' own words
        Err(_) => hand_over(paths, open),
    }
}

/// `--start` with none running: a start asked for by name, as
/// [cyberdeck](src/overlay.ps1) makes one. It always tries, so the count of
/// unclean starts goes first (Clear-ChatOverlayHostFuse), and so does a
/// close by hand, which a start that fails should not leave.
pub fn by_name(data: &str) -> i32 {
    let paths = OverlayPaths::from_data(data);
    let _ = std::fs::remove_file(paths.host_starts());
    let _ = close::clear(&paths.state(), Flavour::Desktop);
    start_wanted(&paths, data, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        look: Look,
        killed: u32,
    }

    impl Started for Fake {
        fn pid(&self) -> u32 {
            4242
        }
        fn look(&mut self) -> Look {
            self.look
        }
        fn kill(&mut self) {
            self.killed += 1;
        }
    }

    fn dir(name: &str) -> PathBuf {
        let d = super::super::test_data().join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn only_a_start_that_takes_no_lock_in_time_is_killed() {
        let starts = dir("collect-launch-wait").join("host-starts.json");
        let short = Duration::from_millis(300);
        let fake = |look| Fake { look, killed: 0 };
        for (look, held) in [
            (Look::Running, true),
            (Look::Exited(0), false),
            (Look::Exited(3), false),
        ] {
            let mut c = fake(look);
            wait(&mut c, &|| held, &starts, short);
            assert_eq!(c.killed, 0, "{look:?} {held}");
        }
        let mut c = fake(Look::Running);
        let t = Instant::now();
        let why = wait(&mut c, &|| false, &starts, short);
        assert_eq!(why.as_deref(), Some("it took no lock in 0.3 s"));
        assert_eq!(c.killed, 1);
        assert!(t.elapsed() >= short);
    }

    #[test]
    fn a_watch_that_panics_after_the_start_does_not_hand_back() {
        struct Bad;
        impl Started for Bad {
            fn pid(&self) -> u32 {
                1
            }
            fn look(&mut self) -> Look {
                panic!("the look failed")
            }
            fn kill(&mut self) {}
        }
        let d = dir("collect-launch-broke");
        let paths = OverlayPaths::from_data(&d.join("data").to_string_lossy());
        assert_eq!(watch(&paths, &mut Bad, false), BROKE);
    }

    #[test]
    fn a_macs_host_that_did_not_start_has_powershells_started() {
        let d = dir("collect-launch-fallback");
        let paths = OverlayPaths::from_data(&d.join("data").to_string_lossy());
        std::fs::create_dir_all(paths.data()).unwrap();
        let started = std::cell::Cell::new(0);
        let ps = || {
            started.set(started.get() + 1);
            Ok(())
        };
        let exited = |code| Fake {
            look: Look::Exited(code),
            killed: 0,
        };
        // not on Windows, which has no other host
        assert_eq!(watch_on(&paths, &mut exited(2), false, &ps), NOT_STARTED);
        assert_eq!(started.get(), 0);
        assert_eq!(watch_on(&paths, &mut exited(2), true, &ps), NOT_STARTED);
        assert_eq!(started.get(), 1);
        // a good start is not doubled
        assert_eq!(watch_on(&paths, &mut exited(0), true, &ps), DONE);
        assert_eq!(started.get(), 1);
        let none = || Err(io::Error::other("no pwsh"));
        assert_eq!(watch_on(&paths, &mut exited(2), true, &none), NOT_STARTED);
        let log = std::fs::read_to_string(paths.overlay_log()).unwrap();
        let lines: Vec<&str> = log.lines().collect();
        assert!(lines[0].ends_with("- cyberdeck tries again"), "{log}");
        assert!(
            lines[1].ends_with(
                "(it exited (2) before it took the lock) - PowerShell's overlay is started instead"
            ),
            "{log}"
        );
        assert!(
            lines[3].ends_with("the next overlay did not start: no pwsh"),
            "{log}"
        );
    }

    #[test]
    fn only_overlay_host_rust_opts_a_mac_in_and_the_exe_is_this_systems() {
        let d = dir("collect-launch-optin");
        let paths = OverlayPaths::from_data(&d.join("data").to_string_lossy());
        std::fs::create_dir_all(paths.data()).unwrap();
        assert!(!opted_in(&paths), "no config");
        for (text, want) in [
            (r#"{"overlay":{"host":"rust"}}"#, true),
            (r#"{"overlay":{"host":"RUST"}}"#, true),
            (r#"{"overlay":{"host":"ps"}}"#, false),
            (r#"{"overlay":{"host":"shadow"}}"#, false),
            (r#"{"overlay":{}}"#, false),
            ("{", false),
        ] {
            std::fs::write(paths.core.config(), text).unwrap();
            assert_eq!(opted_in(&paths), want, "{text}");
        }
        let at = exe_path(&paths.core, "2.0.0");
        assert_eq!(at.file_name().unwrap(), LEAF);
        assert_eq!(at.parent().unwrap().file_name().unwrap(), TARGET);
    }

    #[test]
    fn a_macs_exe_of_another_version_is_not_wanted() {
        let d = dir("collect-launch-version");
        let paths = OverlayPaths::from_data(&d.join("data").to_string_lossy());
        std::fs::create_dir_all(paths.data()).unwrap();
        std::fs::write(paths.script(), "$script:ChatVersion = '2.0.0'\n").unwrap();
        std::fs::write(paths.core.config(), r#"{"overlay":{"host":"rust"}}"#).unwrap();
        let at = exe_path(&paths.core, "2.0.0");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let says = |v: Option<&'static str>| move |_: &Path| v.map(String::from);
        assert_eq!(
            wanted_on(&paths, true, &says(Some("2.0.0"))),
            Some(at.clone())
        );
        // the host it would be restarts on the loader's version for ever
        assert_eq!(wanted_on(&paths, true, &says(Some("1.9.9"))), None);
        assert_eq!(wanted_on(&paths, true, &says(None)), None);
        // Windows' comes from stage.ps1 or the VSIX, which have asked it
        assert_eq!(wanted_on(&paths, false, &says(None)), Some(at));
    }

    #[cfg(windows)]
    #[test]
    fn the_host_is_started_without_the_callers_psmodulepath() {
        let d = dir("collect-launch-env");
        // every Windows has one, so the absence below is the start's doing
        assert!(std::env::var_os("PSModulePath").is_some());
        let stand_in = d.join("host.cmd");
        std::fs::write(&stand_in, "@set > \"%~dp0env.txt\"\r\n").unwrap();
        let mut c = start(&stand_in, &d.to_string_lossy(), false).unwrap();
        let until = Instant::now() + WATCH;
        while c.look() == Look::Running {
            assert!(Instant::now() < until, "the stand-in did not end");
            std::thread::sleep(STEP);
        }
        let env = std::fs::read_to_string(d.join("env.txt"))
            .unwrap()
            .to_ascii_lowercase();
        assert!(env.contains("\nsystemroot="), "{env}");
        assert!(!env.contains("\npsmodulepath="), "{env}");
    }

    #[cfg(windows)]
    #[test]
    fn a_relaunch_waits_for_the_ending_host_to_go() {
        let d = dir("collect-launch-waits");
        let data = d.join("data").to_string_lossy().into_owned();
        let paths = OverlayPaths::from_data(&data);
        std::fs::write(paths.script(), "$script:ChatVersion = '2.0.0'\r\n").unwrap();
        let sys = std::env::var("SystemRoot").unwrap() + r"\System32\";
        let at = exe_path(&paths.core, "2.0.0");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::copy(format!("{sys}where.exe"), at).unwrap();
        // the ending host: about 2 s more to live
        let mut ending = std::process::Command::new(format!("{sys}ping.exe"))
            .args(["-n", "3", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        assert_eq!(relaunch(&data, ending.id(), false), NOT_STARTED);
        assert!(
            ending.try_wait().unwrap().is_some(),
            "the next host was started while the last still ran"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_relaunch_starts_the_loaders_version_and_logs_one_that_dies() {
        let d = dir("collect-launch-relaunch");
        let data = d.join("data").to_string_lossy().into_owned();
        let paths = OverlayPaths::from_data(&data);
        std::fs::write(paths.script(), "$script:ChatVersion = '2.0.0'\r\n").unwrap();
        let sys = std::env::var("SystemRoot").unwrap() + r"\System32\";
        // where.exe answers `--host <data>` with 2, whoami.exe with 1: the
        // line says which one ran
        for (version, exe) in [("1.0.0", "whoami.exe"), ("2.0.0", "where.exe")] {
            let at = exe_path(&paths.core, version);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::copy(format!("{sys}{exe}"), at).unwrap();
        }
        assert_eq!(wanted(&paths), Some(exe_path(&paths.core, "2.0.0")));
        // a pid already gone is not waited for
        let mut gone = std::process::Command::new(format!("{sys}where.exe"))
            .arg("/?")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = gone.id();
        gone.wait().unwrap();
        drop(gone);
        let t = Instant::now();
        assert_eq!(relaunch(&data, pid, false), NOT_STARTED);
        assert!(t.elapsed() < PID_WAIT, "{:?}", t.elapsed());
        let log = std::fs::read_to_string(paths.overlay_log()).unwrap();
        assert!(
            log.ends_with(
                "  the Rust host did not start (it exited (2) before it took the lock) - cyberdeck tries again\n"
            ),
            "{log}"
        );
    }

    /// A shell script at `at`, run by its `#!` line.
    #[cfg(target_os = "macos")]
    fn script(at: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(at, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A stand-in's body: `version` to `--version`, else an exit of `code`.
    #[cfg(target_os = "macos")]
    fn says(version: &str, code: i32) -> String {
        format!("[ \"$1\" = --version ] && exec echo 'chatq-overlay {version}'\nexit {code}")
    }

    /// A Mac root asking for this host, its step PowerShell a stand-in that
    /// writes what it was told of CHATQ_ENGINE_LAUNCH to `ps.txt`.
    #[cfg(target_os = "macos")]
    fn mac_root(name: &str) -> (PathBuf, String, OverlayPaths) {
        let d = std::path::absolute(dir(name)).unwrap();
        let data = d.join("data").to_string_lossy().into_owned();
        let paths = OverlayPaths::from_data(&data);
        std::fs::create_dir_all(paths.data()).unwrap();
        std::fs::write(paths.script(), "$script:ChatVersion = '2.0.0'\n").unwrap();
        let ps = d.join("pwsh-stand-in");
        script(
            &ps,
            &format!(
                "echo \"$CHATQ_ENGINE_LAUNCH\" > '{}'",
                d.join("ps.txt").display()
            ),
        );
        let cfg = serde_json::json!({
            "overlay": { "host": "rust", "stepPowerShell": ps.to_string_lossy() }
        });
        std::fs::write(paths.core.config(), cfg.to_string()).unwrap();
        (d, data, paths)
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_macs_relaunch_waits_then_hands_a_dead_start_to_powershell() {
        let (d, data, paths) = mac_root("collect-launch-mac");
        script(&exe_path(&paths.core, "2.0.0"), &says("2.0.0", 2));
        assert_eq!(wanted(&paths), Some(exe_path(&paths.core, "2.0.0")));
        let ending = spawn::launch_kept("/bin/sleep", &["2".into()], "/", &[]).unwrap();
        assert_eq!(relaunch(&data, ending.pid(), false), NOT_STARTED);
        assert!(
            ending.code().is_some(),
            "the next host was started while the last still ran"
        );
        let until = Instant::now() + WATCH;
        let said = loop {
            let said = std::fs::read_to_string(d.join("ps.txt")).unwrap_or_default();
            if said.ends_with('\n') {
                break said;
            }
            assert!(Instant::now() < until, "PowerShell was not started");
            std::thread::sleep(STEP);
        };
        assert_eq!(said, "ps\n");
        let log = std::fs::read_to_string(paths.overlay_log()).unwrap();
        assert!(
            log.contains("(it exited (2) before it took the lock) - PowerShell's overlay"),
            "{log}"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_wants_no_exe_without_the_exec_bit_or_the_opt_in() {
        use std::os::unix::fs::PermissionsExt;
        let (_, _, paths) = mac_root("collect-launch-mac-wanted");
        let at = exe_path(&paths.core, "2.0.0");
        script(&at, &says("1.9.9", 0));
        assert_eq!(wanted(&paths), None);
        script(&at, &says("2.0.0", 0));
        assert!(wanted(&paths).is_some());
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(wanted(&paths), None);
        std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(paths.core.config(), r#"{"overlay":{"host":"ps"}}"#).unwrap();
        assert_eq!(wanted(&paths), None);
    }
}
