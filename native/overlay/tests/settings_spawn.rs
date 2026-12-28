// What needs the built exe as a process (docs/settings-window-spec.md 3, 8.1):
// `--settings`'s refusals and exit codes, that the old command lines open
// nothing, and that there is one window, which a second start brings to its
// page. The refusals make no window: the seam CHATQ_SETTINGS_NO_WINDOW ends
// the start before the backend, and the words the exe does not know end it in
// `parse_args`'s panic. The windows the other tests open are cloaked and never
// ask for the front (CHATQ_CLOAK, CHATQ_NOFRONT), are driven by
// CHATQ_SETTINGS_DRIVE, and their phone pages have the fake helper.
//
// The window is Windows's alone, so what needs it is too; that the old command
// lines open nothing holds everywhere.
#![cfg_attr(not(windows), allow(dead_code))]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A sandbox of this run: the exe's copy, a root (only its loader) and a home.
struct Rig {
    exe: PathBuf,
    root: PathBuf,
    home: PathBuf,
}

fn rig(name: &str) -> Rig {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("settings-spawn")
        .join(format!("p{}", std::process::id()))
        .join(name);
    let _ = fs::remove_dir_all(&base);
    let (bin, root, home) = (base.join("bin"), base.join("root"), base.join("home"));
    for d in [&bin, &root, &home] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(root.join(chatq_core::paths::LOADER), "# loader\n").unwrap();
    // a copy, so the exe's own folder (where an early refusal logs) is ours
    let exe = bin.join("chatq-overlay.exe");
    fs::copy(env!("CARGO_BIN_EXE_chatq-overlay"), &exe).unwrap();
    Rig { exe, root, home }
}

/// The exe on `args` with the fixture's home, and `env` more, started.
fn start(r: &Rig, args: &[&str], env: &[(&str, &str)]) -> Child {
    Command::new(&r.exe)
        .args(args)
        .current_dir(&r.home)
        .env("USERPROFILE", &r.home)
        .env("HOME", &r.home)
        .env("APPDATA", r.home.join("AppData").join("Roaming"))
        .env("LOCALAPPDATA", r.home.join("AppData").join("Local"))
        .env("CLAUDE_CONFIG_DIR", r.home.join(".claude"))
        .env("CODEX_HOME", r.home.join(".codex"))
        .envs(env.iter().copied())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

/// A started exe's exit code, killed after a minute.
fn ended(child: &mut Child) -> i32 {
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

/// [start] and [ended].
fn run(r: &Rig, args: &[&str], env: &[(&str, &str)]) -> i32 {
    ended(&mut start(r, args, env))
}

/// Waits, a minute at most, for `done`.
fn until(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_secs(60), "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A window up on a rig, with its drive file: the process is killed should a
/// test fail while it runs.
struct Window {
    child: Child,
    drive: PathBuf,
    read: PathBuf,
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Window {
    fn open(r: &Rig, page: &str, more: &[(&str, &str)]) -> Window {
        let base = r.root.parent().unwrap();
        let (drive, ops) = (base.join("drive.txt"), base.join("ops"));
        fs::create_dir_all(&ops).unwrap();
        let root = r.root.to_string_lossy();
        let (drive_env, ops) = (drive.to_string_lossy(), ops.to_string_lossy());
        let mut env = vec![
            ("CHATQ_NOFRONT", "1"),
            ("CHATQ_CLOAK", "1"),
            ("CHATQ_SETTINGS_DRIVE", &*drive_env),
            ("CHATQ_PHONE_OPS_FAKE", &*ops),
        ];
        env.extend_from_slice(more);
        let child = start(r, &["--settings", page, "--root", &root], &env);
        let window = Window {
            child,
            drive: drive.clone(),
            read: r.root.join("data/drive-text"),
        };
        let up = r.root.join("data/setup/window.up");
        until("the window never came up", || {
            chatq_core::fsx::lock_held(&up)
        });
        window
    }

    /// A line for the window, once it has taken the one before.
    fn send(&self, line: &str) {
        until("the drive's last line was not taken", || {
            !self.drive.exists()
        });
        let part = self.drive.with_extension("part");
        fs::write(&part, format!("{line}\n")).unwrap();
        fs::rename(&part, &self.drive).unwrap();
    }

    /// What the window's `id` reads now.
    fn text(&self, id: &str) -> String {
        let file = self.read.join(format!("settings-{id}.txt"));
        let _ = fs::remove_file(&file);
        self.send(&format!("text {id}"));
        let mut said = None;
        until("no readback", || {
            said = fs::read_to_string(&file).ok();
            said.is_some()
        });
        said.unwrap()
    }

    /// The page shown comes to be `page`.
    fn on(&self, page: &str) {
        let mut said = String::new();
        until(&format!("never on {page}"), || {
            said = self.text("page");
            said == page
        });
    }

    /// The window's X: the process ends and both locks are free.
    fn close(mut self, r: &Rig) {
        self.send("close");
        assert_eq!(ended(&mut self.child), 0);
        let setup = r.root.join("data/setup");
        assert!(!chatq_core::fsx::lock_held(&setup.join("window.lock")));
        assert!(!chatq_core::fsx::lock_held(&setup.join("window.up")));
    }
}

/// A second start on `args`: it ends at once, saying the window is open.
fn second(r: &Rig, args: &[&str]) {
    let log = || fs::read_to_string(r.root.join("data/logs/setup.log")).unwrap_or_default();
    let open = |log: &str| log.matches("\twindow\tsettings is already open\t").count();
    let before = open(&log());
    let root = r.root.to_string_lossy().into_owned();
    let mut all = vec!["--settings"];
    all.extend_from_slice(args);
    all.extend_from_slice(&["--root", &root]);
    assert_eq!(run(r, &all, &[("CHATQ_NOFRONT", "1")]), 0);
    assert_eq!(open(&log()), before + 1, "{}", log());
}

#[cfg(windows)]
#[test]
fn general_opens_one_window_and_a_second_start_brings_it_back() {
    let r = rig("one-general");
    // the old phone window's seams say nothing to this one
    let old = r.home.join("phone-drive.txt");
    fs::write(&old, "close\n").unwrap();
    let w = Window::open(
        &r,
        "general",
        &[
            ("CHATQ_PHONE_NO_WINDOW", "1"),
            ("CHATQ_PHONE_DRIVE", &old.to_string_lossy()),
        ],
    );
    w.on("general");
    assert!(w.text("title").ends_with(" - Settings"));
    w.send("page export");
    w.on("export");
    // a start that names no page keeps the one shown; the ask is read every
    // 500 ms
    second(&r, &[]);
    std::thread::sleep(Duration::from_millis(1500));
    w.on("export");
    second(&r, &["general"]);
    w.on("general");
    w.close(&r);
    assert!(old.exists(), "CHATQ_PHONE_DRIVE is not read");
    assert!(!r.root.join("data/logs/phone-setup.log").exists());
}

#[cfg(windows)]
#[test]
fn phone_opens_one_window_and_a_second_start_brings_back_the_tab_last_shown() {
    let r = rig("one-phone");
    let w = Window::open(&r, "phone", &[]);
    w.on("phone:connections");
    w.send("page phone:alerts");
    w.on("phone:alerts");
    w.send("page export");
    w.on("export");
    second(&r, &["phone"]);
    w.on("phone:alerts");
    w.close(&r);
}

#[cfg(windows)]
#[test]
fn check_opens_one_window_and_a_second_start_brings_it_back() {
    let r = rig("one-check");
    let w = Window::open(&r, "check", &[]);
    w.on("check");
    w.send("page general");
    w.on("general");
    second(&r, &["check"]);
    w.on("check");
    w.close(&r);
    assert!(!r.root.join("data/logs/phone-setup.log").exists());
}

#[cfg(windows)]
#[test]
fn a_start_that_can_make_no_window_ends_with_69_and_takes_no_lock() {
    let r = rig("no-window");
    let root = r.root.to_string_lossy().into_owned();
    let code = run(
        &r,
        &["--settings", "export", "--root", &root],
        &[("CHATQ_NOFRONT", "1"), ("CHATQ_SETTINGS_NO_WINDOW", "1")],
    );
    assert_eq!(code, 69);
    let log = fs::read_to_string(r.root.join("data/logs/setup.log")).unwrap();
    assert!(
        log.contains(
            "\twindow\terror: no window could be made: CHATQ_SETTINGS_NO_WINDOW\tin-process\t"
        ),
        "{log}"
    );
    // neither lock was taken: a refused start leaves them untaken
    let setup = r.root.join("data/setup");
    assert!(!setup.join("window.lock").exists());
    assert!(!setup.join("window.up").exists());
    // nothing went to the phone's log
    assert!(!r.root.join("data/logs/phone-setup.log").exists());
}

#[cfg(windows)]
#[test]
fn a_root_with_no_loader_is_refused_with_64_in_the_log_of_the_exes_folder() {
    let r = rig("no-loader");
    let empty = r.home.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let code = run(
        &r,
        &["--settings", "check", "--root", &empty.to_string_lossy()],
        &[("CHATQ_NOFRONT", "1")],
    );
    assert_eq!(code, 64);
    let log = fs::read_to_string(r.exe.parent().unwrap().join("data/logs/setup.log")).unwrap();
    assert!(log.contains("\twindow\trefused: --root "), "{log}");
    assert!(
        !empty.join("data").exists(),
        "the refused root is not written to"
    );
}

#[test]
fn the_old_maintenance_command_line_opens_no_window_and_takes_no_lock() {
    let r = rig("old-word");
    let root = r.root.to_string_lossy().into_owned();
    let code = run(
        &r,
        &["--maintenance", "export", "--root", &root],
        &[("CHATQ_NOFRONT", "1")],
    );
    assert_ne!(code, 0, "an unknown first word ends in parse_args's panic");
    let setup = r.root.join("data/setup");
    assert!(!setup.join("window.lock").exists());
    assert!(!setup.join("window.up").exists());
}

#[test]
fn the_old_phone_command_line_opens_no_window_and_takes_no_lock() {
    let r = rig("old-phone");
    let data = r.root.join("data").to_string_lossy().into_owned();
    let code = run(
        &r,
        &["--phone", &data],
        &[("CHATQ_NOFRONT", "1"), ("CHATQ_PHONE_NO_WINDOW", "")],
    );
    assert_ne!(code, 0, "an unknown first word ends in parse_args's panic");
    let setup = r.root.join("data/setup");
    assert!(!setup.join("window.lock").exists());
    assert!(!setup.join("window.up").exists());
    assert!(!r.root.join("data/phone-setup.lock").exists());
}
