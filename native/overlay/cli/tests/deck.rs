//! `cyberdeck` through the built exe, on a scratch root: every start recorded
//! and not made, a "running" overlay only a lock this test holds. What is
//! pinned here: a key this version does not know is kept, a config that will
//! not read is never written, a refusal saves nothing, and each switch tells
//! a running overlay the right verb.
#![cfg(any(windows, target_os = "macos"))]

use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

impl Root {
    fn new(name: &str) -> Root {
        let base = std::env::temp_dir().join(format!("chatq-deck-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        for d in ["root/data/logs", "root/data/native/req", "home", "claude"] {
            fs::create_dir_all(base.join(d)).unwrap();
        }
        fs::write(base.join("seams.json"), json!({"spawn": true}).to_string()).unwrap();
        Root(base)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join("root").join("data").join(name)
    }

    fn put(&self, name: &str, value: &Value) {
        fs::write(self.path(name), value.to_string()).unwrap();
    }

    fn json(&self, name: &str) -> Value {
        serde_json::from_slice(&fs::read(self.path(name)).unwrap()).unwrap()
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap_or_default()
    }

    fn command(&self, args: Value) -> Command {
        let text = |p: &str| self.0.join(p).to_string_lossy().into_owned();
        let request = self.path("native/req/r.json");
        fs::write(
            &request,
            json!({"v": 1, "cmd": "cyberdeck", "args": args, "cwd": text("root"),
                "root": text("root"), "claude": text("claude"),
                "loader": env!("CARGO_PKG_VERSION"), "ps": "core"})
            .to_string(),
        )
        .unwrap();
        let mut exe = Command::new(env!("CARGO_BIN_EXE_chatq-cli"));
        exe.arg("--req-file")
            .arg(&request)
            .env("CHATQ_CLI_TEST_ROOT", &self.0)
            .env("CHATQ_NATIVE_SEAMS", self.0.join("seams.json"))
            .env("CLAUDE_CONFIG_DIR", self.0.join("claude"))
            .env("CHATQ_NOFRONT", "1")
            .env_remove("CHATQ_CLI_TEST_SPAWN")
            .env_remove("CHATQ_RUST_HOST")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for home in [
            "HOME",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "XDG_CONFIG_HOME",
            "CODEX_HOME",
            "COPILOT_HOME",
            "GEMINI_CLI_HOME",
        ] {
            exe.env(home, self.0.join("home"));
        }
        exe
    }

    /// `cyberdeck` with `args`: the exit code and all that was said.
    fn run(&self, args: Value) -> (i32, String) {
        let mut child = self.command(args).spawn().unwrap();
        let until = Instant::now() + Duration::from_secs(60);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() > until {
                child.kill().unwrap();
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let out = child.wait_with_output().unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.code().unwrap_or(-1), said)
    }

    /// overlay.lock held as a running overlay holds it.
    fn running(&self) -> fs::File {
        let mut open = fs::OpenOptions::new();
        open.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut open, 0);
        let lock = open.open(self.path("overlay.lock")).unwrap();
        #[cfg(not(windows))]
        lock.try_lock().unwrap();
        lock
    }

    /// The verbs told since the last look.
    fn told(&self) -> Vec<String> {
        let verbs = self
            .text("overlay-cmd")
            .lines()
            .filter_map(|l| l.split_once(' ').map(|(_, v)| v.to_string()))
            .collect();
        let _ = fs::remove_file(self.path("overlay-cmd"));
        verbs
    }
}

#[test]
fn settings_are_saved_and_keys_it_does_not_know_are_kept() {
    let t = Root::new("settings");
    t.put(
        "config.json",
        &json!({"other": {"a": 1}, "overlay": {"zzz": 7, "theme": "dark"}}),
    );
    let (code, said) = t.run(json!({"Theme": "VSCode", "Opacity": 85, "Width": 460,
        "Rows": 12, "Compact": "on", "ChipDelay": 250, "Recent": 0, "UsageView": "bars",
        "CopilotUsage": "off", "CodexUsage": "off", "AntigravityUsage": "off",
        "LiveUsage": "off", "Hotkey": "none", "AutoStart": "vscode"}));
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        t.json("config.json"),
        json!({"other": {"a": 1}, "overlay": {"zzz": 7, "theme": "vscode",
            "autoStart": "vscode", "liveUsage": false, "hotkey": "none",
            "opacity": 0.85, "width": 460, "maxRows": 12, "prompts": false,
            "chipDelayMs": 250, "recent": 0, "usageView": "bars",
            "copilotUsage": false, "codexUsage": false, "antigravityUsage": false}})
    );
    for line in [
        "theme: vscode",
        "opacity: 85%",
        "width: 460 - kept; the panel is as wide as a tile",
        "rows: 12 at most",
        "recent chats: off",
        "open chip: after a 250 ms rest",
    ] {
        assert!(said.contains(line), "{line}: {said}");
    }
    // not running: nothing to tell, nothing started
    assert!(t.told().is_empty());
    assert!(!t.path("spawned.txt").exists());

    let (code, said) = t.run(json!({"ServiceStatus": "off"}));
    assert_eq!(code, 0, "{said}");
    assert_eq!(t.json("config.json")["overlay"]["serviceStatus"], false);
    assert!(
        said.contains("service status: off - nothing asked"),
        "{said}"
    );
}

#[test]
fn a_refused_value_saves_nothing() {
    let t = Root::new("refused");
    t.put("config.json", &json!({"overlay": {"width": 380}}));
    let was = t.text("config.json");
    for args in [
        json!({"Rows": 31, "Width": 500}),
        json!({"ChipDelay": 3001, "Compact": "off"}),
        json!({"Hotkey": "Ctrl+Hyper+Q", "Theme": "light"}),
    ] {
        let (code, said) = t.run(args);
        assert_eq!(code, 1, "{said}");
        assert_eq!(t.text("config.json"), was);
    }
    assert!(!t.path("spawned.txt").exists());
}

#[test]
fn a_config_that_will_not_read_is_never_written() {
    let t = Root::new("unreadable");
    fs::write(t.path("config.json"), "{ not json").unwrap();
    for args in [json!({"Theme": "light"}), json!({"AutoStart": "on"})] {
        let (code, said) = t.run(args);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains("config.json was not saved"), "{said}");
        assert_eq!(t.text("config.json"), "{ not json");
    }
}

#[test]
fn a_running_overlay_is_shown_and_told_never_started() {
    let t = Root::new("running");
    let lock = t.running();
    let (code, said) = t.run(json!({}));
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("the overlay is running - shown"), "{said}");
    assert_eq!(t.told(), ["show"]);

    let (code, said) = t.run(json!({"Rows": 6}));
    assert_eq!(code, 0, "{said}");
    assert_eq!(t.told(), ["reload"]);

    let (code, said) = t.run(json!({"Unlock": true, "Collapse": true}));
    assert_eq!(code, 0, "{said}");
    assert_eq!(t.told(), ["unlock", "collapse"]);
    assert!(!said.contains("applies when"), "{said}");
    assert!(!t.path("overlay-state.json").exists());

    let (code, said) = t.run(json!({"Refresh": true}));
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("asked Claude for usage now"), "{said}");
    assert_eq!(t.told(), ["refresh"]);

    assert!(!t.path("spawned.txt").exists());
    drop(lock);
}

#[test]
fn stop_tells_a_running_overlay_and_waits_for_it_to_go() {
    let t = Root::new("stop");
    let lock = t.running();
    let cmd = t.path("overlay-cmd");
    // the overlay's part: gone once it reads the verb
    let host = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(60);
        while !fs::read_to_string(&cmd).is_ok_and(|c| c.contains(" stop\n")) {
            assert!(Instant::now() < until, "no stop told");
            std::thread::sleep(Duration::from_millis(50));
        }
        drop(lock);
    });
    let (code, said) = t.run(json!({"Stop": true}));
    host.join().unwrap();
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("overlay closed"), "{said}");
}

#[test]
fn not_running_the_verbs_wait_in_the_state_file_beside_the_panels_keys() {
    let t = Root::new("verbs");
    let kept = json!({"skin": "mini", "disguise": true, "disguiseAt": 1800000000000_i64,
        "unmask": "zed", "x": 10, "y": 20});
    t.put("overlay-state.json", &kept);
    let (code, said) = t.run(json!({"Unlock": true, "Reset": true, "Collapse": true}));
    assert_eq!(code, 0, "{said}");
    assert!(
        said.contains("unlock, reset, collapse - applies when it next starts"),
        "{said}"
    );
    let mut want = kept;
    want["locked"] = false.into();
    want["x"] = Value::Null;
    want["y"] = Value::Null;
    want["collapsed"] = true.into();
    assert_eq!(t.json("overlay-state.json"), want);

    let (code, said) = t.run(json!({"Lock": true, "Expand": true}));
    assert_eq!(code, 0, "{said}");
    want["locked"] = true.into();
    want["collapsed"] = false.into();
    assert_eq!(t.json("overlay-state.json"), want);

    let (code, said) = t.run(json!({"Stop": true}));
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("the overlay is not running"), "{said}");
}

#[test]
fn autostart_on_lifts_a_close_by_hand() {
    let t = Root::new("autostart");
    t.put(
        "overlay-state.json",
        &json!({"closedSignIn": 1700000000000_i64, "skin": "mini"}),
    );
    let (code, said) = t.run(json!({"AutoStart": "off"}));
    assert_eq!(code, 0, "{said}");
    assert_eq!(
        t.json("overlay-state.json")["closedSignIn"],
        1700000000000_i64
    );
    let (code, said) = t.run(json!({"AutoStart": "on"}));
    assert_eq!(code, 0, "{said}");
    let state = t.json("overlay-state.json");
    assert_eq!(
        (&state["closedSignIn"], &state["skin"]),
        (&Value::Null, &json!("mini"))
    );
    assert_eq!(t.json("config.json")["overlay"]["autoStart"], true);
}

#[cfg(windows)]
#[test]
fn not_running_it_is_started_and_a_close_and_a_hide_are_lifted() {
    let t = Root::new("open");
    // no exe for this version: said, with what to do, and nothing started
    fs::write(
        t.0.join("root/Chat-Session-Agent-Mk5.ps1"),
        "$script:ChatVersion = '9.8.7'\r\n",
    )
    .unwrap();
    // a checkout: its own build command; another version's folder is named
    let other = t.0.join("root/bin/0.0.1/x86_64-pc-windows-msvc");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("chatq-overlay.exe"), "").unwrap();
    fs::create_dir_all(t.0.join("root/native/overlay")).unwrap();
    fs::write(t.0.join("root/native/overlay/Cargo.toml"), "").unwrap();
    let (code, said) = t.run(json!({}));
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("build and stage it from"), "{said}");
    assert!(t.text("logs/overlay.log").contains("bin has 0.0.1"));
    assert!(
        said.contains("cannot start the overlay: no chatq-overlay.exe for 9.8.7"),
        "{said}"
    );
    assert!(!t.path("spawned.txt").exists());

    let dir = t.0.join("root/bin/9.8.7/x86_64-pc-windows-msvc");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("chatq-overlay.exe"), "").unwrap();
    t.put(
        "overlay-state.json",
        &json!({"hidden": true, "closedSignIn": 1700000000000_i64, "skin": "mini"}),
    );
    // asked for by name: the count of unclean starts goes
    fs::create_dir_all(t.path("native")).unwrap();
    t.put("native/host-starts.json", &json!({"starts": []}));
    let (code, said) = t.run(json!({}));
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("overlay started"), "{said}");
    assert!(!t.path("native/host-starts.json").exists());
    assert!(t.text("spawned.txt").contains("--launch"));
    assert_eq!(
        t.json("overlay-state.json"),
        json!({"hidden": false, "closedSignIn": null, "skin": "mini"})
    );
}

#[test]
fn a_state_file_that_will_not_read_is_left_as_it_is() {
    let t = Root::new("torn");
    let torn = "{\"skin\": \"mini\", \"x\": 10";
    fs::write(t.path("overlay-state.json"), torn).unwrap();
    let (code, said) = t.run(json!({"Lock": true}));
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("overlay-state.json was not saved"), "{said}");
    assert_eq!(t.text("overlay-state.json"), torn);
}
