//! `chatprompts`, and chatdigest's refusal of a -Since, through the built exe
//! on a scratch root; the editor is a script of the test's.
#![cfg(any(windows, target_os = "macos"))]

use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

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
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("prompts-{name}"));
        let _ = fs::remove_dir_all(&base);
        for d in ["root/data", "home", "claude"] {
            fs::create_dir_all(base.join(d)).unwrap();
        }
        Root(base)
    }

    fn store(&self) -> PathBuf {
        self.0.join("root/data/prompts.json")
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&fs::read(self.store()).unwrap()).unwrap()
    }

    /// CHATQ_EDITOR: a script that runs `windows` or `unix` on its file.
    fn editor(&self, windows: &str, unix: &str) -> String {
        if cfg!(windows) {
            let p = self.0.join("ed.cmd");
            fs::write(&p, format!("@echo off\r\n{windows}\r\n")).unwrap();
            p.display().to_string()
        } else {
            let p = self.0.join("ed.sh");
            fs::write(&p, format!("{unix}\n")).unwrap();
            format!("sh {}", p.display())
        }
    }

    /// The exit code and all that was said.
    fn run(&self, cmd: &str, args: Value, editor: &str) -> (i32, String) {
        let text = |p: &str| self.0.join(p).to_string_lossy().into_owned();
        let request = self.0.join("root/data/native/req/r.json");
        fs::create_dir_all(request.parent().unwrap()).unwrap();
        fs::write(
            &request,
            json!({"v": 1, "cmd": cmd, "args": args, "cwd": text("root"),
                "root": text("root"), "claude": text("claude"),
                "loader": env!("CARGO_PKG_VERSION"), "ps": "core"})
            .to_string(),
        )
        .unwrap();
        let mut exe = Command::new(env!("CARGO_BIN_EXE_chatq-cli"));
        exe.arg("--req-file")
            .arg(&request)
            .env("CHATQ_CLI_TEST_ROOT", &self.0)
            .env("CHATQ_EDITOR", editor)
            .env("CLAUDE_CONFIG_DIR", self.0.join("claude"))
            .env("CHAT_CODE_USER", self.0.join("home"));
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
        let out = exe.output().unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.code().unwrap_or(-1), said)
    }

    fn prompts(&self, args: Value) -> String {
        let (code, said) = self.run("chatprompts", args, "no-editor");
        assert_eq!(code, 0, "{said}");
        said
    }
}

/// One line, and it holds `text`.
#[track_caller]
fn one_line(said: &str, text: &str) {
    let lines: Vec<&str> = said.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "{said}");
    assert!(lines[0].contains(text), "{text}: {said}");
}

#[test]
fn a_prompt_is_saved_listed_shown_and_removed() {
    let t = Root::new("save");
    one_line(
        &t.prompts(json!({})),
        "no saved prompts - chatprompts -Save",
    );
    let said =
        t.prompts(json!({"Save": "Review", "Name": ["Review the diff", "and list the faults"]}));
    one_line(&said, "saved 'Review'");
    assert!(said.contains("chatq -Use Review"), "{said}");
    let v = t.json();
    assert_eq!(v["Review"]["text"], "Review the diff and list the faults");
    let day = v["Review"]["saved"].as_str().unwrap();
    assert!(chrono::DateTime::parse_from_rfc3339(day).is_ok(), "{day}");

    one_line(
        &t.prompts(json!({"Save": "REVIEW", "Name": ["Second try"]})),
        "overwrote 'REVIEW'",
    );
    let v = t.json();
    assert_eq!(
        v.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["REVIEW"]
    );
    assert_eq!(v["REVIEW"]["text"], "Second try");

    t.prompts(json!({"Save": "standup.2-x_y", "Name": ["first line\nsecond line"]}));
    let was = fs::read(t.store()).unwrap();
    for bad in ["", "a b", "x/y", &"n".repeat(41), "caf\u{e9}"] {
        one_line(
            &t.prompts(json!({"Save": bad, "Name": ["x"]})),
            &format!("'{bad}' is not a name"),
        );
    }
    for args in [
        json!({"Remove": "REVIEW", "Name": ["extra", "words"]}),
        json!({"Name": ["review", "extra"]}),
    ] {
        one_line(&t.prompts(args), "one name at a time");
    }
    assert_eq!(fs::read(t.store()).unwrap(), was);

    let list = t.prompts(json!({}));
    for (name, first) in [("REVIEW", "Second try"), ("standup.2-x_y", "first line")] {
        let line = list.lines().find(|l| l.contains(name)).expect(&list);
        assert!(line.contains(first), "{list}");
        let day = line.split_whitespace().last().unwrap();
        assert!(
            chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok(),
            "{list}"
        );
    }
    assert!(!list.contains("second line"), "{list}");

    let shown = t.prompts(json!({"Name": ["standup.2-X_y"]}));
    assert!(
        shown.contains("first line") && shown.contains("second line"),
        "{shown}"
    );
    one_line(
        &t.prompts(json!({"Name": ["nope"]})),
        "no saved prompt 'nope'",
    );

    one_line(&t.prompts(json!({"Remove": "REVIEW"})), "removed 'REVIEW'");
    one_line(
        &t.prompts(json!({"Remove": "review"})),
        "no saved prompt 'review'",
    );
}

#[test]
fn a_blank_entry_is_left_out_of_the_list() {
    let t = Root::new("blank");
    fs::write(
        t.store(),
        r#"{"blank":{"text":"   ","saved":"2026-01-01T00:00:00Z"},"ok":{"text":"fine","saved":"2026-01-01T00:00:00Z"}}"#,
    )
    .unwrap();
    let list = t.prompts(json!({}));
    one_line(&list, "fine");
    assert!(!list.contains("blank"), "{list}");
}

#[test]
fn a_save_with_no_text_takes_the_editors_and_leaves_no_file() {
    let t = Root::new("editor");
    let writes = t.editor(
        "echo written in the editor> %1",
        "echo 'written in the editor' >\"$1\"",
    );
    let (code, said) = t.run("chatprompts", json!({"Save": "edited"}), &writes);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("saved 'edited'"), "{said}");
    assert_eq!(t.json()["edited"]["text"], "written in the editor");

    let empties = t.editor("type nul> %1", ": >\"$1\"");
    let (code, said) = t.run("chatprompts", json!({"Save": "blank"}), &empties);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("nothing saved"), "{said}");
    assert!(t.json().get("blank").is_none());

    let left: Vec<String> = fs::read_dir(t.0.join("root/data"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("prompt-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_since_that_is_no_time_is_one_line_and_lists_nothing() {
    let t = Root::new("since");
    for bad in ["soon", "0", "0h", "-5h", ""] {
        let (code, said) = t.run("chatdigest", json!({"Since": bad}), "no-editor");
        assert_eq!(code, 0, "{said}");
        one_line(&said, &format!("-Since '{bad}': use 1d, 12h, 90m"));
    }
}
