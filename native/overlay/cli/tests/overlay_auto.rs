//! The words `overlay-auto`, `overlay-open` and `overlay-stop` through the
//! built exe, on a scratch root: whether the overlay is started, and what is
//! said and logged where it is not. Under the tests' root a start is only
//! written down; where the launcher's own answer is what is tested, the root
//! is scratch all the same and the exe started is a stand-in.
#![cfg(any(windows, target_os = "macos"))]

use chatq_core::launch::TARGET;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// How one word is run.
#[derive(Default)]
struct How<'a> {
    /// not under the tests' root: the exe is really started
    real: bool,
    /// the start fails with this
    fail: &'a str,
    /// CHATQ_RUST_HOST
    rust_host: Option<&'a str>,
}

impl Root {
    /// A root with a loader of version 9.9.9 and no exe.
    fn new(name: &str) -> Root {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("auto-{name}"));
        let _ = fs::remove_dir_all(&base);
        for d in ["root/data", "home", "claude"] {
            fs::create_dir_all(base.join(d)).unwrap();
        }
        fs::write(
            base.join("root").join(chatq_core::paths::LOADER),
            "$script:ChatVersion = '9.9.9'\r\n",
        )
        .unwrap();
        Root(base)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join("root").join("data").join(name)
    }

    fn config(&self, overlay: Value) {
        fs::write(
            self.path("config.json"),
            json!({ "overlay": overlay }).to_string(),
        )
        .unwrap();
    }

    fn exe_of(&self, version: &str) -> PathBuf {
        let leaf = if cfg!(windows) {
            "chatq-overlay.exe"
        } else {
            "chatq-overlay"
        };
        let dir = self.0.join("root").join("bin").join(version).join(TARGET);
        fs::create_dir_all(&dir).unwrap();
        dir.join(leaf)
    }

    /// The exe of this version: on a Mac it must say so to `--version`.
    fn exe(&self) {
        let exe = self.exe_of("9.9.9");
        #[cfg(windows)]
        fs::write(exe, "").unwrap();
        #[cfg(not(windows))]
        script(&exe, "echo chatq-overlay 9.9.9", 0o755);
    }

    fn word(&self, words: &[&str], how: &How) -> Value {
        let mut c = Command::new(env!("CARGO_BIN_EXE_chatq-cli"));
        c.args(words)
            .arg("--root")
            .arg(self.0.join("root"))
            .env("CLAUDE_CONFIG_DIR", self.0.join("claude"))
            .env_remove("CHATQ_CLI_TEST_ROOT")
            .env_remove("CHATQ_CLI_TEST_SPAWN")
            .env_remove("CHATQ_RUST_HOST")
            .env_remove("CHATQ_OVERLAY")
            .current_dir(self.0.join("root"))
            .stdin(Stdio::null());
        for home in ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
            c.env(home, self.0.join("home"));
        }
        if !how.real {
            c.env("CHATQ_CLI_TEST_ROOT", &self.0)
                .env("CHATQ_CLI_TEST_SPAWN", how.fail);
        }
        if let Some(v) = how.rust_host {
            c.env("CHATQ_RUST_HOST", v);
        }
        let out = c.output().unwrap();
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)))
    }

    fn auto(&self) -> Value {
        self.word(&["overlay-auto"], &How::default())["result"].clone()
    }

    fn spawned(&self) -> String {
        fs::read_to_string(self.path("spawned.txt")).unwrap_or_default()
    }

    /// overlay.log's lines that hold `text`.
    fn logged(&self, text: &str) -> Vec<String> {
        fs::read_to_string(self.path("logs/overlay.log"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.contains(text))
            .map(str::to_string)
            .collect()
    }
}

#[cfg(not(windows))]
fn script(path: &std::path::Path, body: &str, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn off_or_unreadable_or_running_starts_nothing() {
    let t = Root::new("off");
    t.exe();
    t.config(json!({"autoStart": false}));
    assert_eq!(t.auto(), "off");
    fs::write(t.path("config.json"), "{ not json").unwrap();
    assert_eq!(t.auto(), "off");

    t.config(json!({"autoStart": true}));
    let mut open = fs::OpenOptions::new();
    open.read(true).write(true).create(true).truncate(false);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut open, 0);
    let _lock = open.open(t.path("overlay.lock")).unwrap();
    #[cfg(not(windows))]
    _lock.try_lock().unwrap();
    assert_eq!(t.auto(), "running");
    assert_eq!(t.spawned(), "");
}

#[test]
fn vscode_reads_as_on_and_the_launcher_is_given_the_data_folder() {
    let t = Root::new("vscode");
    t.exe();
    t.config(json!({"autoStart": "vscode"}));
    assert_eq!(t.auto(), "started");
    let spawned = t.spawned();
    let data = chatq_core::paths::Paths::new(&t.0.join("root").to_string_lossy()).data;
    assert_eq!(spawned.lines().count(), 1, "{spawned}");
    assert!(
        spawned.trim_end().ends_with(&format!(" --launch {data}")),
        "{spawned}"
    );

    t.word(&["overlay-autostart", "on"], &How::default());
    let cfg: Value = serde_json::from_slice(&fs::read(t.path("config.json")).unwrap()).unwrap();
    assert_eq!(cfg["overlay"]["autoStart"], true);
}

#[cfg(windows)]
#[test]
fn on_windows_auto_start_is_on_until_it_is_said() {
    let t = Root::new("default");
    t.exe();
    assert_eq!(t.auto(), "started");
    fs::write(t.path("config.json"), r#"{"other":1}"#).unwrap();
    assert_eq!(t.auto(), "started");
    assert_eq!(t.spawned().lines().count(), 2);
}

#[test]
fn a_failed_start_says_failed_and_logs_why() {
    let t = Root::new("failed");
    t.exe();
    t.config(json!({"autoStart": true}));
    let how = How {
        fail: "no such thing",
        ..How::default()
    };
    assert_eq!(t.word(&["overlay-auto"], &how)["result"], "failed");
    let why =
        "auto-start failed: The overlay did not start (no such thing). See data/logs/overlay.log";
    assert_eq!(t.logged(why).len(), 1);
}

#[test]
fn closed_by_hand_is_off_until_the_next_sign_in() {
    // a session with no desktop has no sign-in for a close to hold to
    if chatq_overlay_collect::sys::procs::sign_in_at().is_none() {
        eprintln!("skipped: no sign-in in this session");
        return;
    }
    let t = Root::new("closed");
    t.exe();
    t.config(json!({"autoStart": true}));
    let v = t.word(&["overlay-stop"], &How::default());
    assert_eq!(
        (&v["result"], &v["kept"]),
        (&json!("not running"), &json!(true))
    );
    assert_eq!(t.auto(), "off");
    assert_eq!(t.spawned(), "");
    fs::write(
        t.path("overlay-state.json"),
        r#"{"closedSignIn":1700000000000}"#,
    )
    .unwrap();
    assert_eq!(t.auto(), "started");
}

#[test]
fn no_exe_is_off_and_logged_once_a_version() {
    let t = Root::new("noexe");
    t.config(json!({"autoStart": true}));
    assert_eq!(t.auto(), "off");
    assert_eq!(t.auto(), "off");
    assert_eq!(t.spawned(), "");
    assert_eq!(t.logged("no overlay for 9.9.9").len(), 1);
    assert!(t.logged("auto-start failed").is_empty());
}

/// A zip root, then one with another version's bin/ alone: no checkout.
#[cfg(windows)]
#[test]
fn with_no_checkout_the_fix_says_where_to_put_the_exe() {
    let t = Root::new("zip");
    let fix = "cannot start the overlay: no chatq-overlay.exe for 9.9.9 - install the VS Code extension, or put chatq-overlay.exe at ";
    let why = |t: &Root| {
        let v = t.word(&["overlay-open"], &How::default());
        assert_eq!(v["result"], "failed", "{v}");
        v["why"].as_str().unwrap().to_string()
    };
    let said = why(&t);
    assert!(
        said.starts_with(fix) && said.ends_with("chatq-overlay.exe"),
        "{said}"
    );
    assert_eq!(
        t.logged("is not there - install the VS Code extension")
            .len(),
        1
    );
    assert!(t.logged("bin has").is_empty());

    fs::write(t.exe_of("0.0.1"), "").unwrap();
    assert!(why(&t).starts_with(fix));
    assert_eq!(
        t.logged("is not there and bin has 0.0.1 - install the VS Code extension")
            .len(),
        1
    );
}

#[test]
fn an_ask_for_the_powershell_host_is_said_ignored_once_a_version() {
    let system = if cfg!(windows) {
        "on Windows since 0.12.0"
    } else {
        "on a Mac"
    };
    let t = Root::new("pshost");
    t.config(json!({"autoStart": true, "host": "ps", "panel": "ps"}));
    let how = How {
        rust_host: Some("0"),
        ..How::default()
    };
    t.word(&["overlay-auto"], &how);
    t.word(&["overlay-auto"], &how);
    let said = t.logged("is ignored");
    assert_eq!(said.len(), 1, "{said:?}");
    let want = format!("overlay.host ps, overlay.panel ps, CHATQ_RUST_HOST=0 is ignored {system}");
    assert!(said[0].contains(&want), "{said:?}");

    let t = Root::new("shadow");
    t.config(json!({"autoStart": true, "host": "shadow"}));
    t.auto();
    assert_eq!(t.logged("overlay.host shadow is ignored").len(), 1);

    let t = Root::new("plain");
    t.config(json!({"autoStart": true}));
    t.auto();
    assert!(t.logged("is ignored").is_empty());
    assert!(!t.path("native/host-ps-said.json").exists());
}

/// Any other code of the launcher's: the stand-in is chatq-cli itself, which
/// ends with 64 on `--launch`.
#[cfg(windows)]
#[test]
fn a_launcher_that_ends_with_another_code_is_a_failed_start() {
    let t = Root::new("code");
    t.config(json!({"autoStart": true}));
    fs::copy(env!("CARGO_BIN_EXE_chatq-cli"), t.exe_of("9.9.9")).unwrap();
    let how = How {
        real: true,
        ..How::default()
    };
    assert_eq!(t.word(&["overlay-auto"], &how)["result"], "failed");
    assert_eq!(
        t.logged("auto-start failed: The overlay did not start (its launcher ended with 64)")
            .len(),
        1
    );
}

#[cfg(target_os = "macos")]
#[test]
fn a_macs_launcher_starts_at_home_and_only_0_and_5_are_a_start() {
    let t = Root::new("launcher");
    t.config(json!({"autoStart": true}));
    let body = [
        "if [ \"$1\" = --version ]; then echo chatq-overlay 9.9.9; exit 0; fi",
        "echo \"$*\" >\"$HOME/args\"",
        "pwd -P >\"$HOME/cwd\"",
        "echo \"${CHATQ_OVERLAY-unset}\" >\"$HOME/mark\"",
        "echo noise of its own",
        "code=$(cat \"$HOME/code\")",
        "[ \"$code\" = stay ] && { sleep 3; exit 0; }",
        "exit \"$code\"",
    ];
    script(&t.exe_of("9.9.9"), &body.join("\n"), 0o755);
    let how = How {
        real: true,
        ..How::default()
    };
    let home = t.0.join("home");
    for (code, want) in [
        ("0", "started"),
        ("5", "started"),
        ("stay", "started"),
        ("4", "failed"),
        ("3", "failed"),
    ] {
        fs::write(home.join("code"), code).unwrap();
        // the word's own output parses: none of the launcher's is in it
        assert_eq!(t.word(&["overlay-auto"], &how)["result"], want, "{code}");
    }
    let read = |n: &str| {
        fs::read_to_string(home.join(n))
            .unwrap()
            .trim_end()
            .to_string()
    };
    let data = chatq_core::paths::Paths::new(&t.0.join("root").to_string_lossy()).data;
    assert_eq!(read("args"), format!("--launch {data}"));
    assert_eq!(PathBuf::from(read("cwd")), home.canonicalize().unwrap());
    assert_eq!(read("mark"), "unset");
    let why = "auto-start failed: The overlay did not start (its launcher ended with 4)";
    assert_eq!(t.logged(why).len(), 1);
}

#[cfg(target_os = "macos")]
#[test]
fn a_mac_says_which_exe_and_what_mends_it() {
    let t = Root::new("macexe");
    let exe = t.exe_of("9.9.9");
    let shown = exe.display();
    let again = "Reinstall the extension, or run install.ps1 again.";
    let why = |t: &Root| {
        let v = t.word(&["overlay-open"], &How::default());
        assert_eq!(v["result"], "failed", "{v}");
        v["why"].as_str().unwrap().to_string()
    };
    let missing = format!("The overlay's program is missing: {shown}. {again}");
    assert_eq!(why(&t), missing);
    assert_eq!(why(&t), missing);
    assert_eq!(t.logged("no overlay for 9.9.9").len(), 1);

    // a second reason under one version is one more line, once
    script(&exe, "echo chatq-overlay 9.9.9", 0o644);
    let no_bit = format!("{shown} is not executable. Run: chmod 755 {shown}");
    assert_eq!(why(&t), no_bit);
    assert_eq!(why(&t), no_bit);
    assert_eq!(t.logged("no overlay for 9.9.9").len(), 2);

    script(&exe, "echo chatq-overlay 0.0.1", 0o755);
    assert_eq!(
        why(&t),
        format!("{shown} is version 0.0.1, this copy is 9.9.9. {again}")
    );
    script(&exe, "exit 1", 0o755);
    assert_eq!(
        why(&t),
        format!(
            "macOS did not run {shown}. If it was downloaded in a browser, run: xattr -d com.apple.quarantine {shown}"
        )
    );

    fs::remove_file(&exe).unwrap();
    let checkout = t.0.join("root/native/overlay");
    fs::create_dir_all(&checkout).unwrap();
    fs::write(checkout.join("Cargo.toml"), "").unwrap();
    assert_eq!(
        why(&t),
        format!(
            "The overlay's program is missing: {shown}. Build it again from {}: sh native/stage-mac.sh",
            t.0.join("root").display()
        )
    );
    assert_eq!(t.spawned(), "");
}

/// The three codes a launcher of Windows ends with: 0 a good start, 4 a host
/// that did not start (its line is the launcher's, in overlay.log), 5 a
/// launcher that failed past its start. None is a failed start here. The
/// stand-in is built for the case: it ends with the code beside it.
#[cfg(windows)]
#[test]
fn a_launcher_that_ends_with_0_4_or_5_is_a_start() {
    let t = Root::new("codes");
    t.config(json!({"autoStart": true}));
    let exe = t.exe_of("9.9.9");
    let source = t.0.join("stand-in.rs");
    fs::write(
        &source,
        "fn main() { let me = std::env::current_exe().unwrap(); \
         std::fs::write(me.with_extension(\"args\"), \
         std::env::args().skip(1).collect::<Vec<_>>().join(\" \")).unwrap(); \
         let code = std::fs::read_to_string(me.with_extension(\"code\")).unwrap(); \
         std::process::exit(code.trim().parse().unwrap()) }",
    )
    .unwrap();
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let built = Command::new(rustc)
        .arg(&source)
        .arg("-o")
        .arg(&exe)
        .status()
        .unwrap();
    assert!(built.success());
    let how = How {
        real: true,
        ..How::default()
    };
    let data = chatq_core::paths::Paths::new(&t.0.join("root").to_string_lossy()).data;
    for code in ["0", "4", "5"] {
        fs::write(exe.with_extension("code"), code).unwrap();
        let _ = fs::remove_file(exe.with_extension("args"));
        assert_eq!(
            t.word(&["overlay-auto"], &how)["result"],
            "started",
            "{code}"
        );
        let args = fs::read_to_string(exe.with_extension("args")).unwrap();
        assert_eq!(args, format!("--launch {data}"), "{code}");
    }
    assert!(t.logged("auto-start failed").is_empty());
}
