//! chatq's switches that set a setting and queue nothing (-Reserve,
//! -Checkpoint, -LiveIn, -AutoContinue) through the built exe, on a scratch root. The
//! `claude` and `chatqd` that -Checkpoint runs are scripts of the test's.
#![cfg(any(windows, target_os = "macos"))]

use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const CARD: &str = "11111111-1111-4111-8111-111111111111";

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
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("switches-{name}"));
        let _ = fs::remove_dir_all(&base);
        for d in [
            "root/data/queue",
            "proj",
            "home",
            "claude",
            "fake",
            "nopath",
        ] {
            fs::create_dir_all(base.join(d)).unwrap();
        }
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
        fs::create_dir_all(request.parent().unwrap()).unwrap();
        fs::write(
            &request,
            json!({"v": 1, "cmd": "chatq", "args": args, "cwd": text("proj"),
                "root": text("root"), "claude": text("claude"),
                "loader": env!("CARGO_PKG_VERSION"), "ps": "core"})
            .to_string(),
        )
        .unwrap();
        let mut exe = Command::new(env!("CARGO_BIN_EXE_chatq-cli"));
        exe.arg("--req-file")
            .arg(&request)
            .env("CHATQ_CLI_TEST_ROOT", &self.0)
            .env("CLAUDE_CONFIG_DIR", self.0.join("claude"))
            .env("CHAT_CODE_USER", self.0.join("home"))
            .env_remove("CHATQ_CLAUDE")
            .env_remove("CHATQ_CHATQD");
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

    fn run(&self, args: Value) -> (i32, String) {
        said(self.command(args))
    }

    /// A Claude chat of the project's.
    fn chat(&self, id: &str, title: &str) {
        let cwd = self.0.join("proj").to_string_lossy().into_owned();
        let slug: String = cwd
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let lines = [
            json!({"type": "custom-title", "customTitle": title, "sessionId": id}),
            json!({"type": "user", "cwd": cwd, "sessionId": id,
                "timestamp": "2026-11-01T01:00:00.000Z",
                "message": {"role": "user", "content": title}}),
        ];
        let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let dir = self.0.join("claude").join("projects").join(slug);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{id}.jsonl")), body).unwrap();
    }

    fn job(&self, seq: u32, provider: &str, title: &str, sid: &str) {
        self.put(
            &format!("queue/j{seq}.json"),
            &json!({"id": format!("j{seq}"), "seq": seq, "title": title, "provider": provider,
                "sessionId": sid, "cwd": "x", "state": "queued", "auto": true,
                "kind": "continue", "createdAt": "2026-10-14T08:00:00.0000000Z"}),
        );
    }
}

fn said(mut c: Command) -> (i32, String) {
    let out = c.output().unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), said)
}

#[track_caller]
fn has(said: &str, text: &str) {
    assert!(said.contains(text), "{text}: {said}");
}

#[test]
fn a_reserve_is_saved_replaced_refused_and_cleared() {
    let t = Root::new("reserve");
    t.put("config.json", &json!({"usage": {"warnAt": 80}}));
    let (code, out) = t.run(json!({"Reserve": "5h=20,week=15"}));
    assert_eq!(code, 0, "{out}");
    has(
        &out,
        "reserve: keeps 20% of 5h and 15% of week free for you",
    );
    assert_eq!(
        t.json("config.json")["usage"],
        json!({"warnAt": 80, "reserve": {"5h": 20, "week": 15}})
    );

    let (code, out) = t.run(json!({"Reserve": "week=5"}));
    assert_eq!(code, 0, "{out}");
    has(&out, "reserve: keeps 5% of week free for you");
    assert_eq!(
        t.json("config.json")["usage"]["reserve"],
        json!({"week": 5})
    );

    let was = t.text("config.json");
    for bad in ["5h=0", "5h=100", "day=3", "20", ""] {
        let (code, out) = t.run(json!({"Reserve": bad}));
        assert_eq!(code, 1, "{bad}: {out}");
        has(&out, "nothing changed");
    }
    let (code, out) = t.run(json!({"Reserve": "5h=20", "Prompt": "go on"}));
    assert_eq!(code, 1, "{out}");
    has(&out, "queues nothing");
    assert_eq!(t.text("config.json"), was);
    assert_eq!(fs::read_dir(t.path("queue")).unwrap().count(), 0);

    let (code, out) = t.run(json!({"Reserve": "off"}));
    assert_eq!(code, 0, "{out}");
    has(&out, "reserve: off");
    assert_eq!(t.json("config.json")["usage"], json!({"warnAt": 80}));
}

#[cfg(windows)]
mod checkpoint {
    use super::*;
    use chatq_core::launch::TARGET;

    impl Root {
        /// `claude` writes its arguments down, keeps config.json as it stood
        /// at an install, and fails an install while `fail` is there.
        fn fakes(&self) {
            let claude = [
                "@echo off",
                "echo %*>>\"%~dp0calls.txt\"",
                "if \"%2\"==\"install\" copy /y \"%~dp0..\\root\\data\\config.json\" \"%~dp0at-install.json\" >nul",
                "if \"%2\"==\"install\" if exist \"%~dp0fail\" (echo Error: no network& exit /b 1)",
                "if \"%2\"==\"list\" echo []",
                "if \"%3\"==\"list\" echo []",
                "exit /b 0",
                "",
            ];
            fs::write(self.0.join("fake/claude.cmd"), claude.join("\r\n")).unwrap();
            let version = env!("CARGO_PKG_VERSION");
            fs::write(
                self.0.join("fake/chatqd.cmd"),
                format!("@echo chatqd {version} {TARGET}\r\n"),
            )
            .unwrap();
            fs::write(self.0.join("fake/bash.exe"), "").unwrap();
        }

        fn checkpoint(&self, args: Value) -> (i32, String) {
            let mut c = self.command(args);
            c.env("CHATQ_CLAUDE", self.0.join("fake/claude.cmd"))
                .env("CHATQ_CHATQD", self.0.join("fake/chatqd.cmd"))
                .env("CLAUDE_CODE_GIT_BASH_PATH", self.0.join("fake/bash.exe"));
            said(c)
        }

        fn calls(&self) -> String {
            fs::read_to_string(self.0.join("fake/calls.txt")).unwrap_or_default()
        }

        fn gate(&self) -> PathBuf {
            self.path("checkpoint").join("gate")
        }
    }

    /// The three hooks files of the scratch profile, whose homes are one
    /// folder here, with the CLIs in `used` having chats in it.
    fn hook_files(t: &Root, used: &[&str]) -> [PathBuf; 3] {
        let home = t.0.join("home");
        for u in used {
            fs::create_dir_all(home.join(u)).unwrap();
        }
        [
            home.join(".gemini/config/hooks.json"),
            home.join("hooks.json"),
            home.join("hooks/chatq-live.json"),
        ]
    }

    const USED: [&str; 3] = [".gemini/antigravity-cli", "sessions", "session-state"];

    /// Each hook in its CLI's file, beside the user's own.
    #[test]
    fn live_in_puts_the_hooks_in_and_takes_them_out() {
        let t = Root::new("live-in");
        t.fakes();
        t.put("config.json", &json!({"usage": {"warnAt": 80}}));
        let [agy, codex, copilot] = hook_files(&t, &USED);
        fs::create_dir_all(agy.parent().unwrap()).unwrap();
        let theirs = "{\n  \"mine\": {\"PreToolUse\": []}\n}\n";
        fs::write(&agy, theirs).unwrap();

        for (args, says) in [
            (
                json!({"LiveIn": ["all"], "Prompt": "go on"}),
                "queues nothing",
            ),
            (json!({"LiveIn": ["claude"]}), "not 'claude'"),
            (json!({"LiveIn": ["none", "codex"]}), "not 'none,codex'"),
        ] {
            let (code, out) = t.checkpoint(args);
            assert_eq!(code, 1, "{out}");
            has(&out, says);
        }
        assert_eq!(fs::read_to_string(&agy).unwrap(), theirs);
        assert!(!codex.exists() && !copilot.exists());

        let (code, out) = t.checkpoint(json!({"LiveIn": ["all"]}));
        assert_eq!(code, 0, "{out}");
        has(&out, "an open chat: Antigravity, Codex, Copilot CLI");
        has(&out, "Codex runs no new hook until you trust it");
        assert_eq!(t.json("config.json"), json!({"usage": {"warnAt": 80}}));
        for (file, word) in [
            (&agy, "antigravity"),
            (&codex, "codex"),
            (&copilot, "copilotcli"),
        ] {
            let text = fs::read_to_string(file).unwrap();
            has(&text, "offer-hook");
            has(&text, word);
        }
        has(&fs::read_to_string(&agy).unwrap(), "mine");

        let (code, out) = t.checkpoint(json!({"LiveIn": ["copilotcli,Codex"]}));
        assert_eq!(code, 0, "{out}");
        has(&out, "or the chat to be closed: Antigravity");
        assert_eq!(
            t.json("config.json")["live"],
            json!({"chatsIn": ["codex", "copilotcli"]})
        );
        assert_eq!(fs::read_to_string(&agy).unwrap(), theirs);
        assert!(codex.exists() && copilot.exists());

        let (code, out) = t.checkpoint(json!({"LiveIn": ["none"]}));
        assert_eq!(code, 0, "{out}");
        assert_eq!(t.json("config.json")["live"], json!({"chatsIn": []}));
        assert!(!codex.exists() && !copilot.exists());
    }

    /// A file that cannot be edited stays, and a CLI not used here gets none.
    #[test]
    fn live_in_says_where_no_hook_went_in() {
        let t = Root::new("live-in-refused");
        t.fakes();
        let [agy, codex, copilot] = hook_files(&t, &USED[..2]);
        fs::create_dir_all(agy.parent().unwrap()).unwrap();
        fs::write(&agy, "{\"a\": 1,}").unwrap();
        let (code, out) = t.checkpoint(json!({"LiveIn": ["all"]}));
        assert_eq!(code, 1, "{out}");
        has(&out, "Antigravity: no hook");
        has(&out, "Copilot CLI has no chats here yet");
        assert_eq!(fs::read_to_string(&agy).unwrap(), "{\"a\": 1,}");
        assert!(codex.exists() && !copilot.exists());
    }

    #[test]
    fn a_percent_installs_the_hook_first_then_saves_and_says_so() {
        let t = Root::new("on");
        t.fakes();
        t.put("config.json", &json!({"usage": {"warnAt": 80}}));
        let (code, out) = t.checkpoint(json!({"Checkpoint": "90"}));
        assert_eq!(code, 0, "{out}");
        has(&out, "checkpoint: at 90% of the 5h or weekly window");
        has(&out, "its hook is in the Claude Code plugin chatq-ask");
        has(&out, "start cyberdeck, or no chat is asked");
        assert_eq!(
            t.json("config.json")["usage"],
            json!({"warnAt": 80, "checkpoint": 90})
        );
        has(&t.calls(), "plugin install");
        let then = fs::read_to_string(t.0.join("fake/at-install.json")).unwrap();
        assert!(
            !then.contains("checkpoint"),
            "saved before the install: {then}"
        );
        assert_eq!(fs::read(t.gate()).unwrap(), b"0 -\n");

        for (given, want) in [("90%", 90), ("50", 50), ("99", 99), (" 75 ", 75)] {
            let (code, out) = t.checkpoint(json!({"Checkpoint": given}));
            assert_eq!(code, 0, "{given}: {out}");
            assert_eq!(t.json("config.json")["usage"]["checkpoint"], want);
        }
    }

    #[test]
    fn a_refusal_changes_nothing_and_runs_no_claude() {
        let t = Root::new("refused");
        t.fakes();
        t.put("config.json", &json!({"usage": {"warnAt": 80}}));
        let was = t.text("config.json");
        for bad in ["49", "100", "9", "90.5", "x", "", "5h=90"] {
            let (code, out) = t.checkpoint(json!({"Checkpoint": bad}));
            assert_eq!(code, 1, "{bad}: {out}");
            has(&out, "-Checkpoint takes 50 to 99");
        }
        let (code, out) = t.checkpoint(json!({"Checkpoint": "90", "Prompt": "go on"}));
        assert_eq!(code, 1, "{out}");
        has(&out, "queues nothing");
        let mut c = t.command(json!({"Checkpoint": "90"}));
        c.env("CHATQ_CLAUDE", t.0.join("fake/claude.cmd"))
            .env("CLAUDE_CODE_GIT_BASH_PATH", t.0.join("fake/no-bash.exe"))
            .env("PATH", t.0.join("nopath"));
        let (code, out) = said(c);
        assert_eq!(code, 1, "{out}");
        has(&out, "needs Git Bash");
        assert_eq!(t.text("config.json"), was);
        assert_eq!(t.calls(), "");
        assert!(!t.gate().exists());
    }

    #[test]
    fn an_install_that_fails_leaves_it_off() {
        let t = Root::new("fails");
        t.fakes();
        fs::write(t.0.join("fake/fail"), "").unwrap();
        t.put("config.json", &json!({"usage": {"warnAt": 80}}));
        let was = t.text("config.json");
        let (code, out) = t.checkpoint(json!({"Checkpoint": "90"}));
        assert_eq!(code, 1, "{out}");
        has(
            &out,
            "checkpoint stays off - claude plugin install failed: Error: no network",
        );
        assert_eq!(t.text("config.json"), was);
        assert!(!t.gate().exists());
    }

    #[test]
    fn off_takes_the_key_and_the_gate_even_where_the_plugin_will_not_update() {
        for fail in [false, true] {
            let t = Root::new(if fail { "off-fails" } else { "off" });
            t.fakes();
            if fail {
                fs::write(t.0.join("fake/fail"), "").unwrap();
            }
            t.put(
                "config.json",
                &json!({"usage": {"warnAt": 80, "checkpoint": 90}}),
            );
            let told = t.path("checkpoint").join("told").join("5h-100");
            fs::create_dir_all(&told).unwrap();
            fs::write(told.join("window"), "").unwrap();
            fs::write(t.gate(), "0 -\n").unwrap();
            let (code, out) = t.checkpoint(json!({"Checkpoint": "off"}));
            assert_eq!(code, 0, "{out}");
            has(&out, "checkpoint: off");
            assert_eq!(t.json("config.json")["usage"], json!({"warnAt": 80}));
            assert!(!t.gate().exists());
            assert!(told.join("window").exists());
            has(&t.calls(), "plugin install");
            if fail {
                has(
                    &out,
                    "the hook is still in the plugin chatq-ask - claude plugin install failed: Error: no network; run it again",
                );
            } else {
                assert!(!out.contains("still in the plugin"), "{out}");
            }
        }
    }
}

#[test]
fn auto_continue_on_is_top_level_and_stamped_as_it_turns_on() {
    let t = Root::new("auto-on");
    t.put("config.json", &json!({"overlay": {"theme": "dark"}}));
    let (code, out) = t.run(json!({"AutoContinue": "on"}));
    assert_eq!(code, 0, "{out}");
    has(
        &out,
        "auto-continue: on - a chat the limit cuts off gets \"continue\"",
    );
    has(&out, "-AutoContinue never keeps one out");
    let cfg = t.json("config.json");
    assert_eq!(cfg["autoContinue"], "on");
    assert_eq!(cfg["overlay"], json!({"theme": "dark"}));
    assert!(t.json("auto-continue.json")["since"].is_string());

    // on already: not stamped again
    t.put(
        "auto-continue.json",
        &json!({"since": "2026-01-01T00:00:00+00:00"}),
    );
    let was = t.text("auto-continue.json");
    let (code, out) = t.run(json!({"AutoContinue": "on"}));
    assert_eq!(code, 0, "{out}");
    assert_eq!(t.text("auto-continue.json"), was);
}

#[test]
fn auto_continue_off_and_ask_say_what_still_runs_and_tell_an_overlay() {
    let t = Root::new("auto-off");
    t.job(3, "claude", "Card layout", CARD);
    t.put(
        "auto-continue.json",
        &json!({"chats": {CARD: {"auto": "always", "at": "2026-01-01T00:00:00Z", "title": "Layout"}}}),
    );
    let (code, out) = t.run(json!({"AutoContinue": "off"}));
    assert_eq!(code, 0, "{out}");
    has(
        &out,
        "auto-continue: off - chats the limit cuts off are only marked; chatq '<title>' -Continue queues one",
    );
    has(
        &out,
        "1 already queued is kept: #3 Card layout (chatqrm 3 drops it)",
    );
    has(&out, "1 chat set to always is still continued: Layout");
    assert!(!out.contains("nothing asks"), "{out}");
    assert_eq!(t.json("config.json")["autoContinue"], "off");

    let (code, out) = t.run(json!({"AutoContinue": "ask"}));
    assert_eq!(code, 0, "{out}");
    has(&out, "auto-continue: ask - once the limit is over");
    has(&out, "nothing asks while no overlay runs");
    assert_eq!(t.json("config.json")["autoContinue"], "ask");
    assert_eq!(t.text("overlay-cmd"), "");

    let mut open = fs::OpenOptions::new();
    open.read(true).write(true).create(true).truncate(false);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut open, 0);
    let _lock = open.open(t.path("overlay.lock")).unwrap();
    #[cfg(not(windows))]
    _lock.try_lock().unwrap();
    let (code, out) = t.run(json!({"AutoContinue": "ask"}));
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("nothing asks"), "{out}");
    assert!(t.text("overlay-cmd").ends_with(" reload\n"));
}

#[test]
fn auto_continue_refused_or_what_if_saves_nothing() {
    let t = Root::new("auto-refused");
    t.chat(CARD, "Card layout");
    for value in ["on", "ask", "off"] {
        let (code, out) = t.run(json!({"AutoContinue": value, "Target": ["Card"]}));
        assert_eq!(code, 1, "{out}");
        has(&out, "is the switch for every chat");
    }
    for value in ["always", "never"] {
        let (code, out) = t.run(json!({"AutoContinue": value}));
        assert_eq!(code, 1, "{out}");
        has(&out, "is for one chat");
    }
    let (code, out) = t.run(json!({"AutoContinue": "on", "Prompt": "go on"}));
    assert_eq!(code, 1, "{out}");
    has(&out, "queues nothing");
    let (code, out) = t.run(json!({"AutoContinue": "off", "WhatIf": true}));
    assert_eq!(code, 0, "{out}");
    has(&out, "-WhatIf: auto-continue: off");
    let (code, out) =
        t.run(json!({"AutoContinue": "never", "Target": ["Card layout"], "WhatIf": true}));
    assert_eq!(code, 0, "{out}");
    has(&out, "-> 'Card layout'");
    has(&out, "-WhatIf: nothing changed");
    assert!(!t.path("config.json").exists());
    assert!(!t.path("auto-continue.json").exists());
    assert_eq!(fs::read_dir(t.path("queue")).unwrap().count(), 0);

    let (code, out) = t.run(json!({"AutoContinue": "never", "Target": ["Card layout"]}));
    assert_eq!(code, 0, "{out}");
    has(&out, "'Card layout': never auto-continued");
    assert_eq!(t.json("auto-continue.json")["chats"][CARD]["auto"], "never");
}

#[test]
fn a_job_number_names_its_chat_and_a_codex_job_is_refused() {
    let t = Root::new("auto-job");
    t.chat(CARD, "Card layout");
    t.job(3, "claude", "Card layout", CARD);
    t.job(4, "codex", "Parser", "0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0009");
    let (code, out) = t.run(json!({"AutoContinue": "always", "Target": ["4"]}));
    assert_eq!(code, 1, "{out}");
    has(&out, "auto-continue is for Claude chats");
    assert!(!t.path("auto-continue.json").exists());

    let (code, out) = t.run(json!({"AutoContinue": "always", "Target": ["3"]}));
    assert_eq!(code, 0, "{out}");
    has(&out, "-> 'Card layout'");
    has(&out, "the chat of #3");
    has(&out, "'Card layout': always auto-continued");
    assert_eq!(
        t.json("auto-continue.json")["chats"][CARD]["auto"],
        "always"
    );
}
