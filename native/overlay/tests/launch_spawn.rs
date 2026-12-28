// `--launch` needs the built exe as processes: a launcher, the host it starts
// and that host's panel. All on a sandbox's data folder and home, the panel
// cloaked, never in front, with no tray icon (CHATQ_CLOAK, CHATQ_NOFRONT,
// CHATQ_NOTRAY), and nothing of the machine's asked (config.json).
#![cfg(windows)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use chatq_core::fsx::{lock_held, try_lock};

struct Rig {
    exe: PathBuf,
    home: PathBuf,
    data: PathBuf,
}

fn rig(name: &str) -> Rig {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("launch-spawn")
        .join(format!("p{}", std::process::id()))
        .join(name);
    let _ = fs::remove_dir_all(&base);
    let (bin, root, home) = (base.join("bin"), base.join("root"), base.join("home"));
    let data = root.join("data");
    for d in [&bin, &data, &home] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(root.join(chatq_core::paths::LOADER), "# loader\n").unwrap();
    fs::write(
        data.join("config.json"),
        r#"{"overlay":{"hotkey":"none","liveUsage":false,"codexUsage":false,"antigravityUsage":false,"copilotUsage":false,"serviceStatus":false,"leakGB":0}}"#,
    )
    .unwrap();
    let exe = bin.join("chatq-overlay.exe");
    fs::copy(env!("CARGO_BIN_EXE_chatq-overlay"), &exe).unwrap();
    Rig { exe, home, data }
}

impl Rig {
    /// `--launch` on the sandbox's data, run to its end: its exit code.
    fn launch(&self) -> i32 {
        self.run("--launch")
    }

    /// The exe given `verb` and the sandbox's data, run to its end.
    fn run(&self, verb: &str) -> i32 {
        let none = self.home.join("none.exe");
        let mut child = Command::new(&self.exe)
            .arg(verb)
            .arg(&self.data)
            .current_dir(&self.home)
            .env("USERPROFILE", &self.home)
            .env("HOME", &self.home)
            .env("APPDATA", self.home.join("AppData").join("Roaming"))
            .env("LOCALAPPDATA", self.home.join("AppData").join("Local"))
            .env("CLAUDE_CONFIG_DIR", self.home.join(".claude"))
            .env("CODEX_HOME", self.home.join(".codex"))
            .env("CHATQ_CLOAK", "1")
            .env("CHATQ_NOFRONT", "1")
            .env("CHATQ_NOTRAY", "1")
            .env("CHATQ_CLAUDE", &none)
            .env("CHATQ_CODEX", &none)
            .env("CHATQ_ANTIGRAVITY", &none)
            .env("CHATQ_GH", &none)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                return status.code().unwrap_or(-1);
            }
            if started.elapsed() > Duration::from_secs(60) {
                let _ = child.kill();
                return -2;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn lock(&self) -> PathBuf {
        self.data.join("overlay.lock")
    }

    fn log(&self) -> String {
        fs::read_to_string(self.data.join("logs").join("overlay.log")).unwrap_or_default()
    }

    fn stop(&self) {
        let now = chatq_core::time::stamp_utc(std::time::SystemTime::now().into());
        let _ = fs::write(self.data.join("overlay-cmd"), format!("{now} stop\n"));
    }
}

/// Waits, a minute at most, for `done`.
fn until(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_launch_beside_a_held_lock_is_good_and_its_host_leaves() {
    let r = rig("held");
    let held = try_lock(&r.lock()).unwrap();
    assert_eq!(r.launch(), 0);
    // held until the host has said so: the launcher does not wait for it
    until("the host never found the one running", || {
        r.log().contains("found one already running")
    });
    assert!(!r.data.join("overlay.pid").exists());
    assert!(!r.data.join("host-starts.json").exists());
    drop(held);
}

/// The host of the second test: asked to stop, and ended by its own pid
/// should the test fail while it runs.
struct Host<'a> {
    r: &'a Rig,
    pid: String,
}

impl Drop for Host<'_> {
    fn drop(&mut self) {
        if !lock_held(&self.r.lock()) {
            return;
        }
        self.r.stop();
        let started = Instant::now();
        while lock_held(&self.r.lock()) && started.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(100));
        }
        if lock_held(&self.r.lock()) && !self.pid.is_empty() {
            let _ = Command::new("taskkill")
                .args(["/PID", &self.pid, "/T", "/F"])
                .status();
        }
    }
}

#[test]
fn a_launch_with_the_lock_free_ends_with_the_new_host_holding_it() {
    let r = rig("free");
    let mut host = Host {
        r: &r,
        pid: String::new(),
    };
    assert_eq!(r.launch(), 0, "{}", r.log());
    assert!(lock_held(&r.lock()), "{}", r.log());
    until("the host never said it started", || {
        r.log().contains(" started (")
    });
    host.pid = fs::read_to_string(r.data.join("overlay.pid"))
        .unwrap()
        .trim()
        .to_string();
    assert!(
        r.log().contains(&format!("overlay {} started (", host.pid)),
        "{}",
        r.log()
    );
    assert!(lock_held(&r.lock()));
    r.stop();
    until("the host never stopped", || !lock_held(&r.lock()));
    assert!(
        r.log()
            .contains(&format!("overlay {} stopped (stop)", host.pid)),
        "{}",
        r.log()
    );
}

/// The Start menu's shortcut: a close by hand and the count of unclean
/// starts do not hold it off, and one running is asked to show itself.
#[test]
fn a_start_by_name_lifts_a_close_and_shows_one_running() {
    let r = rig("start");
    let version = env!("CARGO_PKG_VERSION");
    let root = r.data.parent().unwrap();
    fs::write(
        root.join(chatq_core::paths::LOADER),
        format!("$script:ChatVersion = '{version}'\n"),
    )
    .unwrap();
    let bin = root
        .join("bin")
        .join(version)
        .join(chatq_core::launch::TARGET);
    fs::create_dir_all(&bin).unwrap();
    fs::copy(&r.exe, bin.join("chatq-overlay.exe")).unwrap();
    fs::write(r.data.join("overlay-state.json"), r#"{"closedSignIn":42}"#).unwrap();
    let mut host = Host {
        r: &r,
        pid: String::new(),
    };
    assert_eq!(r.run("--start"), 0, "{}", r.log());
    assert!(lock_held(&r.lock()), "{}", r.log());
    until("the host never said its pid", || {
        r.data.join("overlay.pid").exists() && r.log().contains(" started (")
    });
    host.pid = fs::read_to_string(r.data.join("overlay.pid"))
        .unwrap()
        .trim()
        .to_string();
    let state = fs::read_to_string(r.data.join("overlay-state.json")).unwrap();
    assert!(!state.contains("42"), "{state}");
    // again, with that one up: the same host stays
    assert_eq!(r.run("--start"), 0);
    assert_eq!(
        fs::read_to_string(r.data.join("overlay.pid"))
            .unwrap()
            .trim(),
        host.pid
    );
    r.stop();
    until("the host never stopped", || !lock_held(&r.lock()));
}
