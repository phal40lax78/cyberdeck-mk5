//! The words the VS Code extension calls instead of a PowerShell function:
//! `chatq-cli <word> --root <folder> [...]`. Each prints one JSON line, ASCII
//! alone, and exits 0; a failure is exit 1 with the reason on stderr, a word
//! or switch this exe does not know exit 64 (an older exe answers so, which
//! the extension reads). The words are no requests of the chat* commands
//! (no `--req`): they take no text of a user's, so plain arguments do.
//! `shell-start` is the shell's, not the extension's, and prints nothing.

mod hostwork;
mod jobs;
pub(crate) mod overlay;
mod phone;
mod procs;
mod shell;

use crate::out;
use crate::req;
use chatq_core::live::types::Proc;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Zone};
use serde_json::Value;
use std::collections::HashMap;

/// The PowerShell edition whose JSON and date rules a word follows: the
/// extension's calls went through Windows PowerShell.
pub(crate) const FL: Flavour = Flavour::Desktop;
pub(crate) const ZONE: Zone = Zone::Local;

/// The words, each with the switches it takes a value for.
const WORDS: &[(&str, &[&str])] = &[
    ("hand-over", &["job"]),
    ("job-stop", &["job"]),
    ("procs", &["pids"]),
    ("overlay-auto", &[]),
    ("overlay-open", &[]),
    ("overlay-stop", &[]),
    ("overlay-autostart", &[]),
    ("phone-setup", &[]),
    ("auto-continue", &[]),
    ("restart-background", &[]),
    ("host-work", &["claude", "host-pid", "host-start"]),
    ("shell-start", &["ps"]),
];

pub fn is_word(w: &str) -> bool {
    WORDS.iter().any(|(n, _)| *n == w)
}

/// A word's arguments.
pub(crate) struct Args {
    pub root: String,
    named: HashMap<String, String>,
    pub value: String,
}

impl Args {
    pub fn get(&self, name: &str) -> &str {
        self.named.get(name).map_or("", String::as_str)
    }

    pub fn paths(&self) -> Paths {
        Paths::new(&self.root)
    }
}

/// `--root`, the word's own switches and one value at most; `--json` is taken
/// and does nothing, as every word answers in JSON. None for anything else.
fn parse(word: &str, rest: &[&str]) -> Option<Args> {
    let own = WORDS.iter().find(|(n, _)| *n == word)?.1;
    let mut a = Args {
        root: String::new(),
        named: HashMap::new(),
        value: String::new(),
    };
    let mut it = rest.iter();
    while let Some(w) = it.next() {
        match w.strip_prefix("--") {
            Some("json") => {}
            Some("root") => a.root = it.next()?.to_string(),
            Some(n) if own.contains(&n) => {
                a.named.insert(n.to_string(), it.next()?.to_string());
            }
            Some(_) => return None,
            None if a.value.is_empty() => a.value = w.to_string(),
            None => return None,
        }
    }
    (!a.root.is_empty()).then_some(a)
}

/// The line a word prints: every character past ASCII as `\uXXXX`, since the
/// output passes through a console's code page.
pub(crate) fn ascii(v: &Value) -> String {
    let mut s = String::new();
    for c in v.to_string().chars() {
        if c.is_ascii() {
            s.push(c);
        } else {
            let mut units = [0u16; 2];
            for u in c.encode_utf16(&mut units) {
                s.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    s
}

pub fn run(word: &str, rest: &[&str]) -> i32 {
    let Some(a) = parse(word, rest) else {
        out::error(&format!("usage: chatq-cli {word} --root <folder> [...]"));
        return crate::EXIT_WRONG;
    };
    if let Some(why) = req::outside(&[&a.root, a.get("claude")]) {
        out::error(&format!("chatq-cli test guard: {why}"));
        return crate::EXIT_FAILED;
    }
    let said = match word {
        "hand-over" => jobs::hand_over(&a),
        "job-stop" => jobs::stop(&a),
        "auto-continue" => jobs::auto_continue(&a),
        "procs" => procs::run(&a),
        "overlay-auto" => overlay::auto(&a),
        "overlay-open" => overlay::open(&a),
        "overlay-stop" => overlay::stop(&a),
        "overlay-autostart" => overlay::autostart(&a),
        "restart-background" => overlay::restart_background(&a),
        "phone-setup" => phone::run(&a),
        "shell-start" => shell::start(&a),
        _ => hostwork::run(&a),
    };
    match said {
        Ok(v) => {
            // shell-start says nothing: nothing reads it
            if !v.is_null() {
                out::line(&ascii(&v));
            }
            0
        }
        Err(e) => {
            out::error(&format!("  chatq-cli {word}: {e}"));
            crate::EXIT_FAILED
        }
    }
}

/// What a word takes, for a command that does a word's work.
pub(crate) fn args(root: &str, value: &str) -> Args {
    Args {
        root: root.to_string(),
        named: HashMap::new(),
        value: value.to_string(),
    }
}

/// `chatnotify -Setup`: the same as the word `phone-setup`.
pub(crate) fn phone_setup(root: &str) -> Result<Value, String> {
    phone::run(&args(root, ""))
}

/// The processes `list` gives. None where they could not be looked at, which
/// an empty list means too (no system runs none): never "nothing runs".
/// Under the tests' root CHATQ_CLI_TEST_PROCS stands for a snapshot that
/// failed (`none`) or gave nothing (`empty`).
pub(crate) fn processes(list: fn() -> Option<Vec<Proc>>) -> Option<Vec<Proc>> {
    let seam = std::env::var_os(req::TEST_ROOT)
        .filter(|v| !v.is_empty())
        .and_then(|_| std::env::var("CHATQ_CLI_TEST_PROCS").ok());
    match seam.as_deref() {
        Some("none") => None,
        Some("empty") => Some(Vec::new()),
        _ => list(),
    }
    .filter(|l| !l.is_empty())
}

/// Under the tests' root nothing is started: the command goes to
/// data/spawned.txt under it instead. None outside the tests.
pub(crate) fn test_spawn(paths: &Paths, exe: &str, args: &[String]) -> Option<std::io::Result<()>> {
    std::env::var_os(req::TEST_ROOT).filter(|v| !v.is_empty())?;
    if let Ok(why) = std::env::var("CHATQ_CLI_TEST_SPAWN")
        && !why.is_empty()
    {
        return Some(Err(std::io::Error::other(why)));
    }
    let _ = std::fs::create_dir_all(&paths.data);
    let file = std::path::Path::new(&paths.data).join("spawned.txt");
    Some(chatq_core::fsx::append(
        &file,
        &format!("{exe} {}\n", args.join(" ")),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_word_takes_its_own_switches_alone() {
        let a = parse("job-stop", &["--root", "r", "--job", "7", "--json"]).unwrap();
        assert_eq!((a.root.as_str(), a.get("job")), ("r", "7"));
        assert_eq!(
            parse("auto-continue", &["on", "--root", "r"])
                .unwrap()
                .value,
            "on"
        );
        assert!(parse("job-stop", &["--job", "7"]).is_none());
        assert!(parse("job-stop", &["--root", "r", "--pids", "1"]).is_none());
        assert!(parse("job-stop", &["--root", "r", "--job"]).is_none());
        assert!(parse("overlay-stop", &["--root", "r", "a", "b"]).is_none());
        assert!(!is_word("complete"));
    }

    #[test]
    fn an_empty_process_list_is_a_look_that_failed() {
        assert!(processes(|| Some(Vec::new())).is_none());
        assert!(processes(|| None).is_none());
    }

    #[test]
    fn a_line_is_ascii() {
        let v = json!({ "cwd": "C:\\\u{d55c}\u{1f600}" });
        let line = ascii(&v);
        assert!(line.is_ascii(), "{line}");
        assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), v);
    }
}
