//! `phone-setup` through the built exe, on a scratch root: the window's start
//! recorded or refused, never made.
#![cfg(windows)]

use chatq_core::launch::TARGET;
use serde_json::Value;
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

impl Root {
    /// A root with a loader of version 9.9.9, and its exe there if `exe`.
    fn new(name: &str, exe: bool) -> Root {
        let base = std::env::temp_dir().join(format!("chatq-setup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("root").join("data")).unwrap();
        fs::write(
            base.join("root").join(chatq_core::paths::LOADER),
            "$script:ChatVersion = '9.9.9'\r\n",
        )
        .unwrap();
        if exe {
            let bin = base.join("root").join("bin").join("9.9.9").join(TARGET);
            fs::create_dir_all(&bin).unwrap();
            fs::write(bin.join("chatq-overlay.exe"), "").unwrap();
        }
        Root(base)
    }

    /// The word's answer; `fail` makes the start fail with that.
    fn setup(&self, fail: &str) -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_chatq-cli"))
            .args(["phone-setup", "--root"])
            .arg(self.0.join("root"))
            .env("CHATQ_CLI_TEST_ROOT", &self.0)
            .env("CHATQ_CLI_TEST_SPAWN", fail)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

const SWITCHES: &str = "chatnotify -? lists the same settings as switches";

#[test]
fn the_setup_window_is_starting_already_up_or_not_to_be_opened() {
    let none = Root::new("noexe", false);
    let v = none.setup("");
    assert_eq!(v["result"], "failed");
    assert_eq!(
        v["why"],
        format!("phone setup did not open: chatq-overlay.exe is missing - {SWITCHES}")
    );

    let root = Root::new("exe", true);
    assert_eq!(root.setup("")["result"], "starting");
    let v = root.setup("no such thing");
    assert_eq!(v["result"], "failed");
    assert_eq!(
        v["why"],
        format!("cannot open phone setup: no such thing - {SWITCHES}")
    );

    // a window that is up holds its lock
    fs::create_dir_all(root.0.join("root/data/setup")).unwrap();
    let up = chatq_core::fsx::try_lock(&root.0.join("root/data/setup/window.up")).unwrap();
    assert_eq!(root.setup("")["result"], "already");
    drop(up);
    let spawned = fs::read_to_string(root.0.join("root/data/spawned.txt")).unwrap();
    assert!(spawned.contains("--settings phone"), "{spawned}");
}
