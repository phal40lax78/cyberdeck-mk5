// Skin packs as .zip files, the pure half (docs/skin-pack.md, "A pack as a
// .zip"): what a pick asks of the child that does the zip work
// (`--skin-import <data> --pick`, packcli.rs), and the words for the answer it
// prints, one JSON line. The Settings window runs the child on a thread
// (settings/shell.rs Shell::pack) and says the words in its status line.

use std::ffi::OsString;
use std::path::Path;

use serde_json::Value;

use crate::packcli::FORMAT_URL;

/// Said to a second pick while a child is out.
pub(crate) const BUSY_WORDS: &str = "Another skin pack job is open already.";
/// An answer's words are cut here, with `...`.
const BALLOON_CHARS: usize = 250;
/// Where the notes of an import are: the panel's own log, in the data
/// folder (selflog.rs).
#[cfg(windows)]
const LOG_FILE: &str = "logs\\overlay-panel.log";
#[cfg(not(windows))]
const LOG_FILE: &str = "logs/overlay-panel.log";

const SEP: char = std::path::MAIN_SEPARATOR;

/// What a pick asks of the child.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Op {
    Import,
    /// the pack's id
    Export(String),
    /// an offered pack's id (crate::packget)
    Get(String),
    /// the pack's id
    Remove(String),
}

impl Op {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Op::Import => "import",
            Op::Export(_) => "export",
            Op::Get(_) => "download",
            Op::Remove(_) => "removal",
        }
    }
}

/// What is done with the child's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Said {
    /// A pack came in: worn as a Skin menu pick wears it, then said.
    Wear { id: String, text: String },
    /// A download replaced the older pack of its id: said, and the packs
    /// read again, with no pick of it.
    Updated { text: String },
    /// A pack is out: said, and the overlay's list read again.
    Gone { text: String },
    /// Words to say, `info` or `warning`.
    Say { text: String, icon: &'static str },
    /// The child told the user itself, or the user cancelled.
    Quiet,
}

/// The child's command line: the pickers and the question before a removal
/// are its to open (`--pick`); a download asks nothing.
pub(crate) fn args(data: &Path, op: &Op) -> Vec<OsString> {
    let mut v: Vec<OsString> = Vec::new();
    match op {
        Op::Import => v.push("--skin-import".into()),
        Op::Export(_) => v.push("--skin-export".into()),
        Op::Get(_) => v.push("--skin-get".into()),
        Op::Remove(_) => v.push("--skin-remove".into()),
    }
    v.push(data.as_os_str().to_os_string());
    match op {
        Op::Import => v.push("--pick".into()),
        Op::Export(id) | Op::Remove(id) => v.extend([id.into(), "--pick".into()]),
        Op::Get(id) => v.push(id.into()),
    }
    v
}

/// `text` cut to BALLOON_CHARS.
pub(crate) fn cut(text: String) -> String {
    if text.chars().count() <= BALLOON_CHARS {
        return text;
    }
    let mut out: String = text.chars().take(BALLOON_CHARS).collect();
    out.push_str("...");
    out
}

fn say(text: String, icon: &'static str) -> Said {
    Said::Say {
        text: cut(text),
        icon,
    }
}

/// A path as the texts show it, the system's own separator between folders.
fn shown(p: &Path) -> String {
    p.display()
        .to_string()
        .replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// The answer's last line that is a JSON object with an `outcome`.
fn answer_of(stdout: &str) -> Option<Value> {
    stdout
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
        .find(|v| v.get("outcome").is_some_and(Value::is_string))
}

fn text<'a>(a: &'a Value, key: &str) -> &'a str {
    a.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The words for the child's answer. A pack that came in is worn;
/// a refusal the child's own box showed (`shown`) and a cancel are not said
/// again; no answer, or one with no use here (`exists`, `usage`,
/// `listed`), says the exit code.
// Deferred: DEFERRED.md "Skin pack zips: no Show in folder from the overlay"
pub(crate) fn said(op: &Op, code: Option<i32>, stdout: &str, data: &Path) -> Said {
    let skins = shown(&data.join("skins"));
    let no_answer = || {
        let code = code.map_or("?".to_string(), |c| c.to_string());
        say(
            format!(
                "The skin pack {} ended with no answer (exit {code}); see {LOG_FILE}.",
                op.name()
            ),
            "warning",
        )
    };
    let Some(a) = answer_of(stdout) else {
        return no_answer();
    };
    match text(&a, "outcome") {
        "imported" if matches!(op, Op::Get(_)) && !text(&a, "replaced").is_empty() => {
            let (name, version) = (text(&a, "name"), text(&a, "version"));
            Said::Updated {
                text: cut(format!("Updated {name} to {version}.")),
            }
        }
        "imported" => {
            let (id, name, version) = (text(&a, "id"), text(&a, "name"), text(&a, "version"));
            let mut t = format!("Wearing {name}");
            if !version.is_empty() {
                t.push(' ');
                t.push_str(version);
            }
            t.push('.');
            let left: Vec<&str> = a
                .get("skipped")
                .and_then(Value::as_array)
                .map(|v| v.iter().filter_map(Value::as_str).take(3).collect())
                .unwrap_or_default();
            if !left.is_empty() {
                let count = a.get("skippedCount").and_then(Value::as_u64).unwrap_or(0) as usize;
                t.push_str(&format!(" Left out: {}", left.join(", ")));
                if count > left.len() {
                    t.push_str(&format!(" and {} more", count - left.len()));
                }
                t.push('.');
            }
            if !text(&a, "replaced").is_empty() {
                t.push_str(&format!(
                    " The old one is kept in {skins}{SEP}.replaced{SEP}."
                ));
            }
            let notes = a
                .get("notesCount")
                .and_then(Value::as_u64)
                .or_else(|| {
                    a.get("notes")
                        .and_then(Value::as_array)
                        .map(|v| v.len() as u64)
                })
                .unwrap_or(0);
            if notes > 0 {
                t.push_str(&format!(" {notes} note(s) in {LOG_FILE}."));
            }
            Said::Wear {
                id: id.to_string(),
                text: cut(t),
            }
        }
        "exported" => {
            let zip = text(&a, "zip");
            if a.get("starter").and_then(Value::as_bool) == Some(true) {
                // the link first, so no long name or path cuts it
                let file = Path::new(zip)
                    .file_name()
                    .map_or(zip.into(), |f| f.to_string_lossy());
                say(
                    format!(
                        "Saved a new pack; its format: {FORMAT_URL} Import {file} (Skin > Import pack...) to wear {}, then edit it in {skins}{SEP}{}{SEP}.",
                        text(&a, "name"),
                        text(&a, "id")
                    ),
                    "info",
                )
            } else {
                say(format!("Saved {zip}."), "info")
            }
        }
        "removed" => Said::Gone {
            text: cut(format!(
                "Removed {}. It is kept in {skins}{SEP}{}.",
                text(&a, "name"),
                text(&a, "kept").replace('/', std::path::MAIN_SEPARATOR_STR)
            )),
        },
        "cancelled" => Said::Quiet,
        "refused" if a.get("shown").and_then(Value::as_bool) == Some(true) => Said::Quiet,
        "refused" => {
            let done = match op {
                Op::Import => "imported",
                Op::Export(_) => "exported",
                Op::Get(_) => "downloaded",
                Op::Remove(_) => "removed",
            };
            say(format!("Not {done}: {}", text(&a, "error")), "warning")
        }
        _ => no_answer(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::*;

    /// A path, or a text holding one, written as Windows's, in this
    /// system's separators.
    fn os(windows: &str) -> String {
        windows.replace('\\', std::path::MAIN_SEPARATOR_STR)
    }

    fn data() -> PathBuf {
        PathBuf::from(os("C:\\Mk5\\data"))
    }

    fn say_of(op: &Op, code: Option<i32>, stdout: &str) -> Said {
        said(op, code, stdout, &data())
    }

    /// The child is told to open its own pickers, on the data folder.
    #[test]
    fn the_child_is_asked_to_pick_with_the_data_folder() {
        let d = data();
        assert_eq!(
            args(&d, &Op::Import),
            ["--skin-import", &os("C:\\Mk5\\data"), "--pick"]
        );
        assert_eq!(
            args(&d, &Op::Export("zed".into())),
            ["--skin-export", &os("C:\\Mk5\\data"), "zed", "--pick"]
        );
        assert_eq!(
            args(&d, &Op::Get("ferris".into())),
            ["--skin-get", &os("C:\\Mk5\\data"), "ferris"]
        );
        assert_eq!(
            args(&d, &Op::Remove("zed".into())),
            ["--skin-remove", &os("C:\\Mk5\\data"), "zed", "--pick"]
        );
    }

    /// An import is worn and says what it is, the first three left out and
    /// how many more, where the old one is kept, and the notes.
    #[test]
    fn an_import_wears_the_pack_and_says_what_was_left_out() {
        let out = json!({
            "ok": true, "op": "import", "outcome": "imported", "id": "zed",
            "name": "Zed & Co", "version": "1.2.0",
            "replaced": ".replaced/zed-20261102T010203Z",
            "skipped": ["README.md", "drafts/a.txt", "moods/idle.webm", "x"],
            "skippedCount": 5, "notes": ["n"], "notesCount": 2, "overlay": "none"
        })
        .to_string();
        assert_eq!(
            say_of(&Op::Import, Some(0), &format!("{out}\n")),
            Said::Wear {
                id: "zed".into(),
                text: os(
                    "Wearing Zed & Co 1.2.0. Left out: README.md, drafts/a.txt, moods/idle.webm and 2 more. The old one is kept in C:\\Mk5\\data\\skins\\.replaced\\. 2 note(s) in logs\\overlay-panel.log."
                )
            }
        );
        // a plain one: nothing left out, nothing replaced, no version
        let plain = json!({
            "outcome": "imported", "id": "zed", "name": "Zed", "version": "",
            "replaced": "", "skipped": [], "skippedCount": 0, "notes": [], "notesCount": 0
        })
        .to_string();
        assert_eq!(
            say_of(&Op::Import, Some(0), &plain),
            Said::Wear {
                id: "zed".into(),
                text: "Wearing Zed.".into()
            }
        );
        // three left out fit with no "and"
        let three = json!({
            "outcome": "imported", "id": "zed", "name": "Zed", "version": "1",
            "replaced": "", "skipped": ["a", "b", "c"], "skippedCount": 3
        })
        .to_string();
        assert_eq!(
            say_of(&Op::Import, Some(0), &three),
            Said::Wear {
                id: "zed".into(),
                text: "Wearing Zed 1. Left out: a, b, c.".into()
            }
        );
    }

    /// A refusal the child's box showed is not said again; one it did not
    /// show is, as a warning.
    #[test]
    fn a_refusal_the_child_showed_is_not_said_again() {
        let refused = |shown: bool| {
            json!({"ok": false, "op": "import", "outcome": "refused",
                "error": "No skin.json in this .zip.", "help": true, "shown": shown})
            .to_string()
        };
        assert_eq!(say_of(&Op::Import, Some(1), &refused(true)), Said::Quiet);
        assert_eq!(
            say_of(&Op::Import, Some(1), &refused(false)),
            Said::Say {
                text: "Not imported: No skin.json in this .zip.".into(),
                icon: "warning"
            }
        );
        assert_eq!(
            say_of(&Op::Export("zed".into()), Some(1), &refused(false)),
            Said::Say {
                text: "Not exported: No skin.json in this .zip.".into(),
                icon: "warning"
            }
        );
        assert_eq!(
            say_of(&Op::Get("ferris".into()), Some(1), &refused(false)),
            Said::Say {
                text: "Not downloaded: No skin.json in this .zip.".into(),
                icon: "warning"
            }
        );
    }

    /// A download that replaced a pack is an update; an import that did is
    /// worn.
    #[test]
    fn a_download_over_an_older_pack_is_an_update() {
        let out = json!({"outcome": "imported", "id": "ferris", "name": "Ferris",
            "version": "1.1.0", "replaced": ".replaced/ferris-20261102T010203Z"})
        .to_string();
        assert_eq!(
            say_of(&Op::Get("ferris".into()), Some(0), &out),
            Said::Updated {
                text: "Updated Ferris to 1.1.0.".into()
            }
        );
        assert!(matches!(
            say_of(&Op::Import, Some(0), &out),
            Said::Wear { .. }
        ));
    }

    #[test]
    fn a_removal_says_where_the_pack_is_kept() {
        let out = json!({"ok": true, "op": "remove", "outcome": "removed", "id": "zed",
            "name": "Zed", "kept": ".replaced/zed-20261102T010203Z"})
        .to_string();
        assert_eq!(
            say_of(&Op::Remove("zed".into()), Some(0), &out),
            Said::Gone {
                text: os(
                    "Removed Zed. It is kept in C:\\Mk5\\data\\skins\\.replaced\\zed-20261102T010203Z."
                )
            }
        );
    }

    #[test]
    fn a_cancel_says_nothing() {
        let c = json!({"ok": false, "op": "export", "outcome": "cancelled"}).to_string();
        assert_eq!(say_of(&Op::Export("zed".into()), Some(4), &c), Said::Quiet);
        assert_eq!(say_of(&Op::Import, Some(4), &c), Said::Quiet);
    }

    /// No JSON, and an outcome this panel has no use for, say the exit code
    /// and where the log is.
    #[test]
    fn a_child_with_no_answer_is_said_with_its_exit_code() {
        let no_answer = |op: &str, code: &str| Said::Say {
            text: format!("The skin pack {op} ended with no answer (exit {code}); see {LOG_FILE}."),
            icon: "warning",
        };
        assert_eq!(
            say_of(&Op::Import, Some(101), ""),
            no_answer("import", "101")
        );
        assert_eq!(
            say_of(&Op::Export("zed".into()), None, "not json\n"),
            no_answer("export", "?")
        );
        // JSON that is not an answer: no outcome
        assert_eq!(
            say_of(&Op::Import, Some(0), "{\"ok\":true}"),
            no_answer("import", "0")
        );
        for outcome in ["exists", "usage", "listed"] {
            let o = json!({"ok": false, "outcome": outcome}).to_string();
            assert_eq!(
                say_of(&Op::Import, Some(3), &o),
                no_answer("import", "3"),
                "{outcome}"
            );
        }
        // the answer is the last line that is one
        let two = "noise\n{\"outcome\":\"cancelled\"}\n";
        assert_eq!(say_of(&Op::Import, Some(4), two), Said::Quiet);
    }

    /// An export says where it saved; a starter says its new name and where
    /// to edit it.
    #[test]
    fn an_export_says_the_full_path_and_a_starter_its_new_name() {
        let saved = json!({"ok": true, "op": "export", "outcome": "exported", "from": "zed",
            "id": "zed", "name": "Zed", "version": "1.2.0",
            "zip": os("C:\\Users\\me\\Desktop\\zed-1.2.0.zip"), "files": 20, "starter": false})
        .to_string();
        assert_eq!(
            say_of(&Op::Export("zed".into()), Some(0), &saved),
            Said::Say {
                text: os("Saved C:\\Users\\me\\Desktop\\zed-1.2.0.zip."),
                icon: "info"
            }
        );
        let starter = json!({"ok": true, "op": "export", "outcome": "exported", "from": "default",
            "id": "my-fox", "name": "My Fox", "version": "0.1.0",
            "zip": os("C:\\Users\\me\\Desktop\\My Fox.zip"), "files": 20, "starter": true})
        .to_string();
        let said = say_of(&Op::Export("default".into()), Some(0), &starter);
        assert_eq!(
            said,
            Said::Say {
                text: format!(
                    "Saved a new pack; its format: {FORMAT_URL} Import My Fox.zip (Skin > Import pack...) to wear My Fox, then edit it in {}",
                    os("C:\\Mk5\\data\\skins\\my-fox\\.")
                ),
                icon: "info"
            }
        );
        // the format page's link is whole inside the cut, however long the
        // name and the paths
        let long = "x".repeat(200);
        let starter = json!({"ok": true, "op": "export", "outcome": "exported", "from": "default",
            "id": "x", "name": long, "version": "0.1.0",
            "zip": format!("C:\\{long}\\{long}.zip"), "files": 20, "starter": true})
        .to_string();
        let Said::Say { text, .. } = say_of(&Op::Export("default".into()), Some(0), &starter)
        else {
            panic!("a starter is said");
        };
        assert!(text.chars().count() <= BALLOON_CHARS + 3 && text.contains(FORMAT_URL));
    }

    /// A balloon is cut to 250 characters and `...`, not in the middle of
    /// a character.
    #[test]
    fn a_long_balloon_is_cut_to_250() {
        let long = "é".repeat(400);
        let o = json!({"outcome": "refused", "error": long, "shown": false}).to_string();
        let Said::Say { text, .. } = say_of(&Op::Import, Some(1), &o) else {
            panic!("a refusal not shown is said");
        };
        assert_eq!(text.chars().count(), 253);
        assert!(text.starts_with("Not imported: éé") && text.ends_with("é..."));
        assert_eq!(cut("short".into()), "short");
        assert_eq!(cut("x".repeat(250)).chars().count(), 250);
    }
}
