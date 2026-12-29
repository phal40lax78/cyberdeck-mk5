//! `chatq` through the built exe, on a scratch root: what is queued, refused
//! and said. The editor and the clipboard are stand-ins, every home is
//! scratch, and a watcher that would be started is only written down.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Datelike as _, Local, Timelike as _, Utc};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const CARD: &str = "11111111-1111-4111-8111-111111111111";
const LAYOUT: &str = "22222222-2222-4222-8222-222222222222";
const CODEX: &str = "0a0a0a0a-0a0a-40a0-80a0-0a0a0a0a0009";
const HINT: &str = "-Prompt '<the rest>'";

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

impl Root {
    fn new(name: &str) -> Root {
        let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("chatq-{name}"));
        let _ = fs::remove_dir_all(&base);
        for d in ["proj", "claude", "home", "ed"] {
            fs::create_dir_all(base.join(d)).unwrap();
        }
        fs::create_dir_all(base.join("root").join("data").join("queue")).unwrap();
        let r = Root(base);
        #[cfg(windows)]
        write(
            &r.0.join("ed").join("ed.cmd"),
            "@echo off\r\necho x>>\"%~dp0seen.txt\"\r\ntype \"%~dp0typed.txt\" >\"%~1\"\r\n",
        );
        #[cfg(not(windows))]
        write(
            &r.0.join("ed").join("ed.sh"),
            "echo x >>\"$(dirname \"$0\")/seen.txt\"\ncat \"$(dirname \"$0\")/typed.txt\" >\"$1\"\n",
        );
        r.typed("");
        r
    }

    fn text(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }

    fn data(&self) -> PathBuf {
        self.0.join("root").join("data")
    }

    fn queue(&self) -> PathBuf {
        self.data().join("queue")
    }

    /// What the editor's tab is left holding.
    fn typed(&self, text: &str) {
        write(&self.0.join("ed").join("typed.txt"), text);
    }

    /// How often the editor was opened.
    fn edits(&self) -> usize {
        let seen = fs::read_to_string(self.0.join("ed").join("seen.txt"));
        seen.map_or(0, |t| t.lines().count())
    }

    fn clip(&self, holds: Value) {
        write(&self.0.join("clip.json"), &holds.to_string());
    }

    /// A Claude chat of the project's.
    fn claude(&self, id: &str, title: &str) {
        let cwd = self.text("proj");
        let slug: String = cwd
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let lines = [
            json!({"type": "custom-title", "customTitle": title, "sessionId": id}),
            json!({"type": "user", "cwd": cwd, "sessionId": id, "permissionMode": "default",
                "timestamp": "2026-11-01T01:00:00.000Z",
                "message": {"role": "user", "content": title}}),
        ];
        let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let dir = self.0.join("claude").join("projects").join(slug);
        write(&dir.join(format!("{id}.jsonl")), &body);
    }

    /// A Codex chat of the project's, in `sandbox`.
    fn codex(&self, sandbox: &str) {
        let cwd = self.text("proj");
        let lines = [
            json!({"timestamp": "2026-11-01T00:59:00.000Z", "type": "session_meta",
                "payload": {"id": CODEX, "cwd": cwd}}),
            json!({"timestamp": "2026-11-01T01:00:00.000Z", "type": "response_item",
                "payload": {"type": "message", "role": "user",
                    "content": [{"type": "input_text", "text": "Fix the parser"}]}}),
            json!({"timestamp": "2026-11-01T01:00:01.000Z", "type": "turn_context",
                "payload": {"cwd": cwd, "model": "gpt-5.6",
                    "sandbox_policy": {"type": sandbox, "network_access": true}}}),
        ];
        let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let dir = self.0.join("codex").join("sessions").join("2026");
        let name = format!("rollout-2026-11-01T00-59-00-{CODEX}.jsonl");
        write(&dir.join("11").join("01").join(name), &body);
    }

    fn command(&self, args: &Value) -> Command {
        let request = json!({"v": 1, "cmd": "chatq", "args": args, "cwd": self.text("proj"),
            "root": self.text("root"), "claude": self.text("claude"),
            "loader": env!("CARGO_PKG_VERSION"), "ps": "core"});
        let mut exe = Command::new(env!("CARGO_BIN_EXE_chatq-cli"));
        exe.args(["--req", &URL_SAFE_NO_PAD.encode(request.to_string())]);
        #[cfg(windows)]
        let editor = self.0.join("ed").join("ed.cmd").display().to_string();
        #[cfg(not(windows))]
        let editor = format!("sh {}", self.0.join("ed").join("ed.sh").display());
        exe.env("CHATQ_CLI_TEST_ROOT", &self.0)
            .env("CHATQ_EDITOR", editor)
            .env("CHATQ_CLI_CLIPBOARD", self.0.join("clip.json"))
            .env("CLAUDE_CONFIG_DIR", self.0.join("claude"))
            .env("CODEX_HOME", self.0.join("codex"))
            .env("COPILOT_HOME", self.0.join("copilot"))
            .env("CHAT_CODE_USER", self.0.join("code"))
            .env("GIT_CEILING_DIRECTORIES", &self.0)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.0.join("gitconfig"))
            .env("LC_ALL", "C")
            .env_remove("ANTHROPIC_API_KEY")
            .env_remove("CHATQ_CLAUDE")
            .env_remove("CHATQ_CLI_TEST_STOP")
            .env_remove("CHATQ_CLI_TEST_SPAWN");
        for home in [
            "HOME",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "XDG_CONFIG_HOME",
            "GEMINI_CLI_HOME",
        ] {
            exe.env(home, self.0.join("home"));
        }
        exe
    }

    /// `chatq` with `args`: the exit code and all that was said.
    fn run(&self, args: Value) -> (i32, String) {
        said(self.command(&args))
    }

    /// `run`, the call expected to go through.
    fn ok(&self, args: Value) -> String {
        let (code, said) = self.run(args);
        assert_eq!(code, 0, "{said}");
        said
    }

    /// `run`, the call expected to be refused in `why`, with nothing queued.
    fn refused(&self, args: Value, why: &str) {
        let before = self.jobs().len();
        let (code, said) = self.run(args);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains(why), "{why}: {said}");
        assert_eq!(self.jobs().len(), before, "{said}");
    }

    fn jobs(&self) -> Vec<Value> {
        let mut all: Vec<Value> = fs::read_dir(self.queue())
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .map(|p| serde_json::from_slice(&fs::read(p).unwrap()).unwrap())
            .collect();
        all.sort_by_key(|j| j["seq"].as_i64());
        all
    }

    /// The one job there.
    fn job(&self) -> Value {
        let all = self.jobs();
        assert_eq!(all.len(), 1, "{all:?}");
        all[0].clone()
    }

    fn titled(&self, title: &str) -> Value {
        let found = self.jobs().into_iter().find(|j| j["title"] == title);
        found.unwrap_or_else(|| panic!("no job titled {title}"))
    }

    fn prompt(&self, job: &Value) -> String {
        let file = self.queue().join(job["promptFile"].as_str().unwrap());
        chatq_core::board::remove_prompt_header(&fs::read_to_string(file).unwrap())
    }

    /// The names of a job's files, sorted.
    fn files(&self, job: &Value) -> Vec<String> {
        let dir = self.queue().join(job["id"].as_str().unwrap());
        let mut names: Vec<String> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn folders(&self) -> usize {
        fs::read_dir(self.queue())
            .unwrap()
            .filter(|e| e.as_ref().unwrap().path().is_dir())
            .count()
    }
}

fn said(mut command: Command) -> (i32, String) {
    let out = command.output().unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), said)
}

/// Seconds from now to a job's `notBefore`.
fn waits(job: &Value) -> i64 {
    let at = DateTime::parse_from_rfc3339(job["notBefore"].as_str().unwrap()).unwrap();
    (at.with_timezone(&Utc) - Utc::now()).num_seconds()
}

#[test]
fn a_saved_prompt_is_the_prompt() {
    let t = Root::new("use");
    t.claude(CARD, "card redesign");
    write(
        &t.data().join("prompts.json"),
        r#"{"review":{"text":"Second try","saved":"2026-10-14T08:00:00.0000000Z"}}"#,
    );
    t.ok(json!({"Target": ["card"], "Use": "review"}));
    let job = t.job();
    assert_eq!(t.prompt(&job), "Second try");
    assert!(job["use"].is_null() && job["every"].is_null(), "{job}");

    t.refused(
        json!({"Target": ["card"], "Use": "review", "Prompt": "x"}),
        "-Use is the prompt - not with -Prompt; nothing queued",
    );
    for name in ["nosuch", "a b"] {
        t.refused(
            json!({"Target": ["card"], "Use": name}),
            &format!("no saved prompt '{name}' - chatprompts lists them; nothing queued"),
        );
    }

    t.ok(json!({"New": t.text("proj"), "Target": ["Used new"], "Use": "review"}));
    assert_eq!(t.prompt(&t.titled("Used new")), "Second try");

    t.ok(json!({"Target": ["card"], "Use": "review", "In": "2h"}));
    let later = t.jobs().pop().unwrap();
    assert_eq!(t.prompt(&later), "Second try");
    assert!((waits(&later) - 7200).abs() < 120, "{later}");
}

#[test]
fn the_prompt_hint_is_for_a_sentence_that_matched_no_title() {
    let t = Root::new("hint");
    t.claude(CARD, "card redesign");
    t.claude(LAYOUT, "rework the card layout of the settings page");
    let sentence = "please go and fix the flaky login test now";
    let said = t.ok(json!({"Target": [sentence], "WhatIf": true}));
    assert!(said.contains(HINT), "{said}");
    for args in [
        json!({"Target": [sentence], "Prompt": "x", "WhatIf": true}),
        json!({"Target": ["zzz"], "WhatIf": true}),
        json!({"Target": ["rework the card layout of the settings page"], "WhatIf": true}),
    ] {
        let said = t.ok(args);
        assert!(said.contains("-WhatIf: nothing queued"), "{said}");
        assert!(!said.contains(HINT), "{said}");
    }
}

#[test]
fn spare_quota_is_refused_where_it_cannot_apply() {
    let t = Root::new("spare");
    t.claude(CARD, "card redesign");
    t.codex("workspace-write");
    // the 5 to 120 is the shell's to read (src/thin.ps1); the exe relays it
    t.refused(
        json!({"Target": ["card"], "Prompt": "x", "WhenSpare": true,
            "SpareError": "-WhenSpare takes 5 to 120 minutes"}),
        "-WhenSpare takes 5 to 120 minutes - nothing queued",
    );
    t.refused(
        json!({"Target": ["parser"], "Prompt": "x", "WhenSpare": true, "SpareMinutes": 30}),
        "-WhenSpare is for a Claude chat",
    );
    t.ok(json!({"Target": ["card"], "Prompt": "x"}));
    t.refused(
        json!({"Target": ["1"], "WhenSpare": true, "SpareMinutes": 30}),
        "-WhenSpare is for a job being queued - chatq 1 only opens one; nothing changed",
    );
}

#[test]
fn the_queue_message_says_where_a_request_that_would_ask_goes() {
    let t = Root::new("permit");
    t.claude(CARD, "card redesign");
    t.codex("workspace-write");
    #[cfg(windows)]
    let claude = {
        let exe = t.0.join("ed").join("claude.cmd");
        write(&exe, "@echo 9.9.9 (Claude Code)\r\n");
        exe
    };
    #[cfg(not(windows))]
    let claude = {
        use std::os::unix::fs::PermissionsExt as _;
        let exe = t.0.join("ed").join("claude");
        write(&exe, "#!/bin/sh\necho '9.9.9 (Claude Code)'\n");
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        exe
    };
    let config = |permit: bool, paired: bool| {
        let mut all = json!({"permit": {"on": permit},
            "join": {"apiKey": "k1", "device": "d1"},
            "reply": {"on": true, "topic": {"value": "topic-one", "protected": false}}});
        if paired {
            all["reply"]["key"] = json!({"value": "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8",
                "protected": false});
        }
        write(&t.data().join("config.json"), &all.to_string());
    };
    let ask = |target: &str, mode: Option<&str>| {
        let mut args = json!({"Target": [target], "Prompt": "x", "WhatIf": true});
        if let Some(mode) = mode {
            args["Mode"] = mode.into();
        }
        let mut command = t.command(&args);
        command.env("CHATQ_CLAUDE", &claude);
        let (code, said) = said(command);
        assert_eq!(code, 0, "{said}");
        said
    };
    let line = |how: &str| {
        format!("anything that would ask {how} - -Mode auto or acceptEdits lets it edit")
    };

    config(false, true);
    let off = ask("card", Some("default"));
    assert!(off.contains(&line("is denied unattended")), "{off}");

    config(true, true);
    let on = ask("card", Some("default"));
    let phone = line("goes to your phone (permissions from the phone on)");
    assert!(on.contains(&phone) && !on.contains("denied"), "{on}");

    config(true, false);
    let unpaired = ask("card", Some("default"));
    let why =
        "is denied unattended (permissions from the phone: no phone is paired, or replies are off)";
    assert!(unpaired.contains(&line(why)), "{unpaired}");

    for said in [ask("card", Some("auto")), ask("parser", None)] {
        assert!(!said.contains("anything that would ask"), "{said}");
    }
}

#[test]
fn a_codex_sandbox_given_is_the_jobs_mode_and_one_that_sticks_is_said() {
    let t = Root::new("sandbox");
    for (chat, run, sticks) in [
        ("workspace-write", "danger-full-access", true),
        ("workspace-write", "read-only", true),
        ("danger-full-access", "workspace-write", true),
        ("read-only", "read-only", false),
        ("workspace-write", "", false),
    ] {
        t.codex(chat);
        let mut args = json!({"Target": ["parser"], "Prompt": "x", "WhatIf": true});
        if !run.is_empty() {
            args["Sandbox"] = run.into();
        }
        let said = t.ok(args);
        let line = format!(
            "a sandbox picked sticks: the chat keeps {run} after this run, not its {chat},"
        );
        assert_eq!(said.contains(&line), sticks, "{chat} {run}: {said}");
        assert_eq!(said.contains("sticks"), sticks, "{chat} {run}: {said}");
    }

    t.codex("workspace-write");
    let said = t.ok(json!({"Target": ["parser"], "Prompt": "only read", "Sandbox": "read-only"}));
    assert!(said.contains("read-only (given)"), "{said}");
    assert!(said.contains("gpt-5.6 (as the chat last ran)"), "{said}");
    let job = t.job();
    assert_eq!(
        (&job["mode"], &job["sandbox"], &job["network"]),
        (&json!("read-only"), &json!("workspace-write"), &json!(true))
    );
}

#[test]
fn every_queues_a_series_and_says_how_to_stop_it() {
    let t = Root::new("every");
    t.claude(CARD, "card redesign");
    let said = t.ok(json!({"Target": ["card"], "Prompt": "weekly", "Every": "Weekdays 09:00"}));
    let job = t.job();
    assert_eq!(job["every"], "weekdays 09:00");
    let keys: Vec<&String> = job.as_object().unwrap().keys().collect();
    assert_eq!(keys[keys.len() - 2..], ["sandboxUnknown", "every"]);
    let at = DateTime::parse_from_rfc3339(job["notBefore"].as_str().unwrap())
        .unwrap()
        .with_timezone(&Local);
    assert!(waits(&job) > 0, "{job}");
    assert!(at.weekday().num_days_from_monday() < 5, "{at}");
    assert_eq!((at.hour(), at.minute()), (9, 0));
    assert!(said.contains("queued #1 "), "{said}");
    assert!(
        said.contains("repeats weekdays 09:00 - chatqrm 1 or chatqrun -Stop ends the series"),
        "{said}"
    );

    // an interval first runs one interval from now; -In puts the first run
    t.ok(json!({"Target": ["card"], "Prompt": "two", "Every": "2h"}));
    let two = t.jobs().pop().unwrap();
    assert!((waits(&two) - 7200).abs() < 120, "{two}");
    t.ok(json!({"Target": ["card"], "Prompt": "half", "Every": "daily 09:00", "In": "30m"}));
    let half = t.jobs().pop().unwrap();
    assert!((waits(&half) - 1800).abs() < 120, "{half}");

    let plain = json!({"Target": ["card"], "Prompt": "x", "Every": "2h"});
    let not_with = "-Every repeats a prompt for an existing chat - not with -New, -Continue, -Attach or -Paste; nothing queued";
    for (key, value) in [
        ("New", json!(t.text("proj"))),
        ("Continue", json!(true)),
        ("Attach", json!(["a.txt"])),
        ("Paste", json!(true)),
    ] {
        let mut args = plain.clone();
        args[key] = value;
        t.refused(args, not_with);
    }
    t.refused(
        json!({"Target": ["card"], "Prompt": "x", "Every": "sometimes"}),
        "-Every 'sometimes': use 2h or 90m",
    );
    t.refused(
        json!({"Target": ["card"], "Prompt": "x", "Every": "5m"}),
        "-Every '5m': 15 minutes is the shortest - nothing queued",
    );
    t.refused(
        json!({"Target": ["1"], "Every": "2h"}),
        "-Every is for a job being queued - chatq 1 only opens one; nothing changed",
    );
    assert_eq!(t.edits(), 0);
    assert_eq!(t.jobs()[0]["every"], "weekdays 09:00");
}

#[test]
fn files_go_with_a_job_or_nothing_is_queued() {
    let t = Root::new("attach");
    t.claude(CARD, "card redesign");
    let src = t.0.join("proj").join("src");
    write(&src.join("a.png"), "a");
    write(&src.join("b.png"), "b");
    write(&src.join("notes.txt"), "the notes");
    let base = |prompt: &str| json!({"Target": ["card"], "Prompt": prompt});
    let with = |prompt: &str, key: &str, value: Value| {
        let mut args = base(prompt);
        args[key] = value;
        args
    };

    t.refused(
        with("x", "Attach", json!(["nope.png"])),
        "no such file: nope.png",
    );
    t.refused(
        json!({"Target": ["card"], "Continue": true, "Attach": ["src/notes.txt"]}),
        "-Continue sends \"continue\" and nothing else",
    );
    let mut what_if = with("x", "Attach", json!(["src/a.png", "src/notes.txt"]));
    what_if["WhatIf"] = true.into();
    let said = t.ok(what_if);
    assert!(said.contains("2 files"), "{said}");
    assert!(t.jobs().is_empty() && t.folders() == 0);

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(src.join("b.png"))
            .unwrap();
        t.refused(
            with("locked", "Attach", json!(["src/a.png", "src/b.png"])),
            "could not be copied",
        );
        assert_eq!(t.folders(), 0);
        drop(held);
    }

    t.ok(with("all the shots", "Attach", json!(["src/*.png"])));
    let job = t.job();
    assert_eq!(t.files(&job), ["a.png", "b.png"]);

    let said = t.ok(json!({"Target": ["1"], "Attach": ["src/notes.txt"]}));
    assert!(said.contains("now has 3 files"), "{said}");
    assert_eq!(t.files(&job), ["a.png", "b.png", "notes.txt"]);
    t.clip(json!({"text": "words"}));
    let (code, said) = t.run(json!({"Target": ["1"], "Paste": true}));
    assert!(code == 1 && said.contains("opens the prompt"), "{said}");
    assert_eq!(t.files(&job).len(), 3);

    let file = t
        .queue()
        .join(format!("{}.json", job["id"].as_str().unwrap()));
    let mut done = job.clone();
    done["state"] = "done".into();
    write(&file, &done.to_string());
    let (code, said) = t.run(json!({"Target": ["1"], "Attach": ["src/notes.txt"]}));
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("#1 is done - files added now would go nowhere"),
        "{said}"
    );
    assert_eq!(t.files(&job).len(), 3);
}

#[test]
fn paste_takes_a_picture_files_or_text() {
    let t = Root::new("paste");
    t.claude(CARD, "card redesign");
    let notes = t.0.join("proj").join("notes.txt");
    write(&notes, "the notes");
    let shot = t.0.join("shot.png");
    write(&shot, "\u{1}PNG!!");
    let paste = |prompt: Option<&str>| {
        let mut args = json!({"Target": ["card"], "Paste": true});
        if let Some(p) = prompt {
            args["Prompt"] = p.into();
        }
        t.ok(args);
        t.jobs().pop().unwrap()
    };

    t.clip(json!({"png": shot, "text": "a caption that came along"}));
    let job = paste(Some("what is wrong here"));
    assert_eq!(t.files(&job), ["clip.png"]);
    let copy = t.queue().join(job["id"].as_str().unwrap()).join("clip.png");
    assert_eq!(fs::metadata(copy).unwrap().len(), 6);
    assert_eq!(t.prompt(&job), "what is wrong here");

    t.clip(json!({"files": [notes, t.0.join("proj")]}));
    let job = paste(Some("files from explorer"));
    assert_eq!(t.files(&job), ["notes.txt"]);

    let text = "a prompt with 'quotes', \"more\" and $vars";
    t.clip(json!({"text": text}));
    let job = paste(None);
    assert_eq!(t.prompt(&job), text);
    assert!(t.files(&job).is_empty());
    let job = paste(Some("fix this:"));
    assert_eq!(t.prompt(&job), format!("fix this:\n\n{text}"));

    t.clip(json!({"text": ""}));
    t.refused(
        json!({"Target": ["card"], "Prompt": "x", "Paste": true}),
        "nothing on the clipboard to paste",
    );
}

#[test]
fn a_new_chats_job_holds_what_was_given_and_says_how_to_reach_it() {
    let t = Root::new("new");
    let dir = t.text("proj");
    write(&t.0.join("proj").join("mock.png"), "png");
    let said = t.ok(
        json!({"New": dir, "Target": ["Docs pass"], "Prompt": "write the docs\nall of them",
        "Attach": ["mock.png"], "Mode": "acceptEdits", "In": "2h", "First": true}),
    );
    let job = t.job();
    assert_eq!(
        (&job["kind"], &job["rule"], &job["cwd"], &job["mode"]),
        (
            &json!("new"),
            &json!("new"),
            &json!(dir),
            &json!("acceptEdits")
        )
    );
    assert_eq!(t.prompt(&job), "write the docs\nall of them");
    assert_eq!(t.files(&job), ["mock.png"]);
    assert!(
        job["notBefore"].is_string() && job["first"].is_string(),
        "{job}"
    );
    let id = job["sessionId"].as_str().unwrap();
    assert_eq!(id.len(), 36, "{id}");
    assert!(said.contains("a new chat 'Docs pass'"), "{said}");
    assert!(
        said.contains(&format!("chatq {} writes to it", &id[..8])),
        "{said}"
    );

    t.clip(json!({"text": "from the clipboard"}));
    t.ok(json!({"New": dir, "Paste": true}));
    assert_eq!(
        t.prompt(&t.titled("from the clipboard")),
        "from the clipboard"
    );
    t.ok(json!({"New": dir, "Target": ["Pasted under"], "Prompt": "look:", "Paste": true}));
    assert_eq!(
        t.prompt(&t.titled("Pasted under")),
        "look:\n\nfrom the clipboard"
    );
    assert_eq!(t.edits(), 0);

    let said = t.ok(json!({"New": dir, "Prompt": "x", "WhatIf": true}));
    assert!(said.contains("-WhatIf: nothing queued"), "{said}");
    assert_eq!(t.jobs().len(), 3);
    for (args, why) in [
        (
            json!({"New": t.text("nowhere"), "Prompt": "x"}),
            "no such folder",
        ),
        (json!({"New": dir, "Continue": true}), "nothing to continue"),
        (
            json!({"New": dir, "Prompt": "x", "Provider": ["codex"]}),
            "a Claude chat",
        ),
        (json!({"New": dir, "Prompt": " "}), "empty prompt"),
        (
            json!({"New": "", "Prompt": "x"}),
            "takes the new chat's folder",
        ),
    ] {
        t.refused(args, why);
    }
}

#[test]
fn a_new_chat_with_no_prompt_is_written_in_the_editor() {
    let t = Root::new("editor");
    let dir = t.text("proj");
    t.typed("plan the release\nstep by step");
    let said = t.ok(json!({"New": dir, "Mode": "plan"}));
    let job = t.job();
    assert_eq!(job["title"], "plan the release");
    assert_eq!(job["mode"], "plan");
    assert_eq!(job["promptFile"], "#1 plan the release.md");
    assert_eq!(t.prompt(&job), "plan the release\nstep by step");
    assert!(
        said.contains("named 'plan the release', its first line"),
        "{said}"
    );
    assert!(said.contains("queued #1 "), "{said}");
    assert!(!said.contains("could not take in"), "{said}");
    assert_eq!((t.folders(), t.edits()), (0, 1));

    // left empty: the slot's file and folder go, and so does its number
    t.typed("");
    let (code, said) = t.run(json!({"New": dir, "Target": ["Never queued"]}));
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("cancelled - nothing queued"), "{said}");
    assert!(!t.queue().join("#2 Never queued.md").exists());
    assert_eq!((t.jobs().len(), t.folders(), t.edits()), (1, 0, 2));
    t.ok(json!({"New": dir, "Target": ["Next"], "Prompt": "x"}));
    assert_eq!(t.titled("Next")["seq"], 2);
}

#[test]
fn a_new_antigravity_or_copilot_chat() {
    let t = Root::new("agy");
    let dir = t.text("proj");
    let said = t.ok(
        json!({"New": dir, "Target": ["Agy rewrite"], "Prompt": "plan it",
        "Mode": "plan", "Provider": ["antigravity"]}),
    );
    assert!(said.contains("its first run makes the chat"), "{said}");
    assert!(said.contains("antigravity"), "{said}");
    t.typed("agy written in the tab");
    t.ok(
        json!({"New": dir, "Target": ["Agy editor"], "Mode": "acceptEdits",
        "Provider": ["antigravity"]}),
    );
    t.ok(json!({"New": dir, "Prompt": "in capitals", "Provider": ["ANTIGRAVITY"]}));
    for (title, mode, prompt) in [
        ("Agy rewrite", "plan", "plan it"),
        ("Agy editor", "acceptEdits", "agy written in the tab"),
        ("in capitals", "", "in capitals"),
    ] {
        let job = t.titled(title);
        assert_eq!(
            (&job["kind"], &job["provider"], &job["cwd"], &job["mode"]),
            (
                &json!("new"),
                &json!("antigravity"),
                &json!(dir),
                &if mode.is_empty() {
                    Value::Null
                } else {
                    json!(mode)
                }
            )
        );
        assert_eq!(job["sessionId"].as_str().unwrap_or(""), "", "{job}");
        assert_eq!(job["path"].as_str().unwrap_or(""), "", "{job}");
        assert_eq!(t.prompt(&job), prompt);
    }

    let agy = |key: &str, value: Value| {
        let mut args = json!({"New": dir, "Prompt": "x", "Provider": ["antigravity"]});
        args[key] = value;
        args
    };
    t.refused(
        agy("Worktree", json!(true)),
        "-Worktree is for a Claude chat - nothing queued",
    );
    t.refused(
        agy("Mode", json!("bypassPermissions")),
        "not bypassPermissions",
    );
    t.refused(
        agy("Sandbox", json!("read-only")),
        "-Sandbox is for a Codex chat",
    );
    t.refused(
        agy("Provider", json!(["claude", "antigravity"])),
        "a new chat is one provider's",
    );
    let mut spare = agy("WhenSpare", json!(true));
    spare["SpareMinutes"] = 30.into();
    t.refused(
        spare,
        "-WhenSpare is for a Claude chat - Antigravity has its own limit; nothing queued",
    );

    t.ok(json!({"New": dir, "Target": ["Copilot new"], "Prompt": "x", "Provider": ["copilotcli"]}));
    let job = t.titled("Copilot new");
    let id = job["sessionId"].as_str().unwrap();
    assert_eq!(id.len(), 36, "{id}");
    let events = t.0.join("copilot").join("session-state").join(id);
    let events = events.join("events.jsonl");
    assert_eq!(job["path"], events.to_string_lossy().as_ref());
    assert!(!events.exists());
}

fn git(t: &Root, dir: &str, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(t.0.join(dir))
        .args([
            "-c",
            "user.email=wt@example.invalid",
            "-c",
            "user.name=wt",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", t.0.join("gitconfig"))
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?} in {dir}");
}

#[test]
fn a_worktree_is_refused_or_said_with_where_it_starts() {
    let t = Root::new("worktree");
    for repo in ["app", "empty"] {
        fs::create_dir_all(t.0.join(repo)).unwrap();
        git(&t, repo, &["init", "-q"]);
        git(&t, repo, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        git(&t, repo, &["config", "core.autocrlf", "false"]);
    }
    let app = t.0.join("app");
    write(&app.join("a.txt"), "one\n");
    git(&t, "app", &["add", "-A"]);
    git(&t, "app", &["commit", "-q", "-m", "seed"]);
    fs::create_dir_all(app.join("scratch")).unwrap();
    let new = |dir: &Path| json!({"New": dir, "Prompt": "x", "Worktree": true});

    t.refused(
        new(&t.0.join("proj")),
        "is not in a git repository - -Worktree needs one; nothing queued",
    );
    t.refused(
        new(&t.0.join("empty")),
        "has no commit yet - a worktree starts from one; nothing queued",
    );
    t.refused(new(&app.join("scratch")), "is not in HEAD");
    for args in [
        json!({"Target": ["card"], "Prompt": "x", "Worktree": true}),
        json!({"Worktree": true}),
        json!({"Target": ["3"], "Worktree": true}),
    ] {
        t.refused(
            args,
            "-Worktree is for a new chat - chatq -New <folder> -Worktree.",
        );
    }
    let mut every = new(&app);
    every["Every"] = "2h".into();
    t.refused(every, "-Every repeats a prompt for an existing chat");

    write(&app.join("a.txt"), "two\n");
    write(&app.join("untracked.txt"), "u\n");
    let mut what_if = new(&app);
    what_if["WhatIf"] = true.into();
    let said = t.ok(what_if);
    assert!(
        said.contains(
            "in a worktree of its own: a new branch chatq/<n>-<name> from HEAD of main ("
        ),
        "{said}"
    );
    assert!(said.contains("-WhatIf: nothing queued"), "{said}");
    assert!(t.jobs().is_empty());

    let said = t.ok(new(&app));
    assert!(
        said.contains("its 2 uncommitted changes here stay out of it - it starts from HEAD"),
        "{said}"
    );
    assert!(
        said.contains(
            "it runs in a worktree of its own - chatqlist names the branch once it is made"
        ),
        "{said}"
    );
    let job = t.job();
    assert_eq!(job["cwd"], app.to_string_lossy().as_ref());
    assert_eq!(job["worktree"]["from"], job["cwd"]);
    let repo = job["worktree"]["repo"].as_str().unwrap();
    assert!(repo.ends_with("app"), "{repo}");
    assert_eq!(job["worktree"]["sub"], "");
    assert!(job["worktree"]["branch"].is_null(), "{job}");

    git(&t, "app", &["checkout", "-q", "--detach"]);
    let said = t.ok(new(&app));
    assert!(said.contains("from a detached HEAD ("), "{said}");
}

#[test]
fn a_file_named_twice_goes_in_once() {
    let t = Root::new("twice");
    t.claude(CARD, "card redesign");
    write(&t.0.join("proj").join("a.png"), "a");
    t.ok(json!({"Target": ["card"], "Prompt": "x", "Attach": ["a.png", "a.png"]}));
    assert_eq!(t.files(&t.job()), ["a.png"]);
}

#[test]
fn a_new_chat_that_has_run_is_picked_by_its_ids_first_8() {
    let t = Root::new("new-run");
    t.ok(json!({"New": t.text("proj"), "Target": ["Docs pass"], "Prompt": "write the docs"}));
    let mut job = t.job();
    let id = job["sessionId"].as_str().unwrap().to_string();
    // the transcript as its first run leaves it, and the job done
    t.claude(&id, "Docs pass");
    job["state"] = "done".into();
    let file = t
        .queue()
        .join(format!("{}.json", job["id"].as_str().unwrap()));
    write(&file, &job.to_string());
    let said = t.ok(json!({"Target": [&id[..8]], "Prompt": "and the rest", "WhatIf": true}));
    assert!(
        said.contains("Docs pass") && said.contains("-WhatIf: nothing queued"),
        "{said}"
    );
}
