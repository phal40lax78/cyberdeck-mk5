// Chat history backup (docs/maintenance-spec.md 6, step 3): a mirror of what
// Claude Code and Codex keep of the chats, in a folder the user picks (or
// `data/backups/history/`). `backup run` is one pass (pass.rs, by the rules
// of mirror.rs); `backup set` and `backup list` are the operations the window
// calls in-process: the program-facing command line is `backup run` alone
// (spec 4.4). Restore (restore.rs, step 3.2) is in-process too, plan first.

pub mod mirror;
pub mod pass;
pub mod restore;

use std::path::{Path, PathBuf};

use chatq_core::setupchoices::{self, Choices};
use serde_json::{Value, json};

use super::env::Env;
use super::out;
use mirror::Manifest;

/// `<data>/setup/choices.json`
fn choices_path(env: &Env) -> PathBuf {
    env.setup_dir().join("choices.json")
}

/// The mirror's folder (spec 6.4): the choice, else `data/backups/history/`.
pub fn mirror_dir(env: &Env, c: &Choices) -> PathBuf {
    let dir = c.history.dir.trim();
    if dir.is_empty() {
        env.backups_dir().join("history")
    } else {
        PathBuf::from(dir)
    }
}

/// What `backup set` changes: each given is set, the rest stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// a full path, or empty for the default folder
    pub dir: Option<String>,
    pub daily: Option<bool>,
    pub file_history: Option<bool>,
}

/// `backup set --dir <dir> | --daily on|off | --file-history on|off`: written
/// to `choices.json` at once, a tick being the user's act (spec 4.3). Nothing
/// is made or moved: the next pass fills a new folder whole and the old one
/// is left as it is.
pub fn set(env: &Env, change: &Change) -> Value {
    if *change == Change::default() {
        return out::refused("backup set wants a folder, daily or file-history");
    }
    if let Some(d) = change.dir.as_deref().map(str::trim)
        && !d.is_empty()
        && !Path::new(d).is_absolute()
    {
        return out::refused(&format!("{d} is not a full path"));
    }
    let r = setupchoices::update(&choices_path(env), |c| {
        if let Some(d) = &change.dir {
            c.history.dir = d.trim().to_string();
        }
        if let Some(b) = change.daily {
            c.history.daily = b;
        }
        if let Some(b) = change.file_history {
            c.history.file_history = b;
        }
    });
    match r {
        Ok(c) => json!({
            "outcome": "changed",
            "dir": mirror_dir(env, &c).to_string_lossy(),
            "daily": c.history.daily,
            "fileHistory": c.history.file_history,
        }),
        Err(e) => out::refused(&format!("choices.json was not written: {e}")),
    }
}

/// `backup list`: the chats and the kept copies the mirror's `backup.json`
/// names, with the folder, the choices and when the last pass ran. A folder
/// with no pass yet lists nothing.
#[cfg(test)]
pub fn list(env: &Env) -> Value {
    let c = setupchoices::read(&choices_path(env));
    let dir = mirror_dir(env, &c);
    match Manifest::read(&dir) {
        Ok(m) => {
            let v = m.to_value();
            json!({
                "outcome": "listed",
                "dir": dir.to_string_lossy(),
                "daily": c.history.daily,
                "fileHistory": c.history.file_history,
                "lastPass": (!m.last_pass.is_empty()).then_some(m.last_pass.as_str()),
                "chats": v["chats"],
                "kept": v["kept"],
            })
        }
        Err(e) => out::refused(&e),
    }
}

/// What the History page reads (spec 3.4.2): [list]'s answer with each chat's
/// `state` (restore::standing: in Claude, only in the backup, shorter in
/// Claude) and `last`, what `data/setup/backup-last.json` says of the last
/// pass (null when none ran).
pub fn browse(env: &Env) -> Value {
    let c = setupchoices::read(&choices_path(env));
    let dir = mirror_dir(env, &c);
    let m = match Manifest::read(&dir) {
        Ok(m) => m,
        Err(e) => return out::refused(&e),
    };
    let v = m.to_value();
    let chats: Vec<Value> = m
        .chats
        .iter()
        .zip(v["chats"].as_array().into_iter().flatten())
        .map(|(chat, row)| {
            let mut row = row.clone();
            row["state"] = json!(restore::standing(env, &m, chat));
            row
        })
        .collect();
    let last = std::fs::read(env.setup_dir().join("backup-last.json"))
        .ok()
        .and_then(|b| {
            serde_json::from_slice::<Value>(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).ok()
        })
        .filter(Value::is_object);
    json!({
        "outcome": "listed",
        "dir": dir.to_string_lossy(),
        "daily": c.history.daily,
        "fileHistory": c.history.file_history,
        "lastPass": (!m.last_pass.is_empty()).then_some(m.last_pass.as_str()),
        "chats": chats,
        "kept": v["kept"],
        "last": last,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::out::Collect;
    use crate::maint::scratch;

    fn env(name: &str) -> Env {
        let base = scratch("backup-ops", name);
        Env::under(&base.join("home"), &base.join("root"))
    }

    #[test]
    fn the_folder_is_the_choice_or_the_default() {
        let e = env("dir");
        let mut c = Choices::default();
        assert_eq!(mirror_dir(&e, &c), e.backups_dir().join("history"));
        c.history.dir = r"  E:\Backups\chats ".into();
        assert_eq!(mirror_dir(&e, &c), PathBuf::from(r"E:\Backups\chats"));
    }

    #[test]
    fn set_writes_the_choices_and_keeps_the_rest() {
        let e = env("set");
        assert_eq!(set(&e, &Change::default())["outcome"], "refused");
        let o = set(
            &e,
            &Change {
                dir: Some(r"E:\Backups\chats".into()),
                daily: Some(true),
                file_history: None,
            },
        );
        assert_eq!(o["outcome"], "changed");
        assert_eq!(o["dir"], r"E:\Backups\chats");
        let c = setupchoices::read(&choices_path(&e));
        assert_eq!(c.history.dir, r"E:\Backups\chats");
        assert!(c.history.daily && !c.history.file_history);
        // another tick leaves the folder and the daily pass as they are
        let o = set(
            &e,
            &Change {
                file_history: Some(true),
                ..Change::default()
            },
        );
        assert_eq!(
            (o["daily"].as_bool(), o["fileHistory"].as_bool()),
            (Some(true), Some(true))
        );
        assert_eq!(
            setupchoices::read(&choices_path(&e)).history.dir,
            r"E:\Backups\chats"
        );
        // empty is the default folder again
        let o = set(
            &e,
            &Change {
                dir: Some(String::new()),
                ..Change::default()
            },
        );
        assert_eq!(
            o["dir"].as_str().map(PathBuf::from),
            Some(e.backups_dir().join("history"))
        );
        // nothing is made on the disk by a set, and a relative folder is no folder
        assert!(!e.backups_dir().exists());
        let o = set(
            &e,
            &Change {
                dir: Some("backups".into()),
                ..Change::default()
            },
        );
        assert_eq!(o["outcome"], "refused");
        assert!(setupchoices::read(&choices_path(&e)).history.dir.is_empty());
    }

    /// The page's list: each chat with how it stands against Claude's own
    /// copy now, and the last pass's file.
    #[test]
    fn browse_says_how_each_chat_stands_against_claude() {
        let e = env("browse");
        let none = browse(&e);
        assert_eq!(none["outcome"], "listed");
        assert!(none["last"].is_null() && none["chats"].as_array().unwrap().is_empty());
        let put = |id: &str, text: &str| {
            let t = e
                .claude
                .join("projects")
                .join("c---app")
                .join(format!("{id}.jsonl"));
            std::fs::create_dir_all(t.parent().unwrap()).unwrap();
            std::fs::write(&t, text).unwrap();
            t
        };
        let same = put("same", "{\"a\":1}\n{\"a\":2}\n");
        let cut = put("cut", "{\"a\":1}\n{\"a\":2}\n{\"a\":3}\n");
        let gone = put("gone", "{\"a\":1}\n");
        let r = pass::run(&e, &mut Collect::default());
        assert_eq!(r["outcome"], "backedUp", "{r}");
        // Claude cut one short and lost another; the third is as it was
        std::fs::write(&cut, "{\"a\":1}\n").unwrap();
        std::fs::remove_file(&gone).unwrap();
        let o = browse(&e);
        let state = |id: &str| {
            o["chats"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["id"] == id)
                .map(|c| c["state"].as_str().unwrap().to_string())
        };
        assert_eq!(state("same").as_deref(), Some("in Claude"));
        assert_eq!(state("cut").as_deref(), Some("shorter in Claude"));
        assert_eq!(state("gone").as_deref(), Some("only in the backup"));
        assert!(same.is_file());
        // what the pass wrote for the menu, the host and the page
        assert_eq!(o["last"]["outcome"], "backedUp");
        assert_eq!(o["last"]["copied"], 3);
        assert!(o["lastPass"].as_str().unwrap().ends_with('Z'));
        // a manifest of a newer Chat Manager is refused, as list refuses it
        std::fs::write(
            Manifest::path(&e.backups_dir().join("history")),
            r#"{"format":9}"#,
        )
        .unwrap();
        assert_eq!(browse(&e)["outcome"], "refused");
    }

    #[test]
    fn list_answers_the_mirrors_manifest() {
        let e = env("list");
        let o = list(&e);
        assert_eq!(o["outcome"], "listed");
        assert_eq!(o["chats"].as_array().unwrap().len(), 0);
        assert!(o["lastPass"].is_null());
        let key = "c---app";
        let t = e.claude.join("projects").join(key).join("a.jsonl");
        std::fs::create_dir_all(t.parent().unwrap()).unwrap();
        std::fs::write(&t, "{}\n").unwrap();
        let r = pass::run(&e, &mut Collect::default());
        assert_eq!(r["outcome"], "backedUp", "{r}");
        let o = list(&e);
        assert_eq!(o["chats"][0]["id"], "a");
        assert_eq!(o["chats"][0]["key"], key);
        assert!(o["lastPass"].as_str().unwrap().ends_with('Z'));
        assert_eq!(
            o["dir"],
            e.backups_dir().join("history").to_string_lossy().as_ref()
        );
        // a manifest of a newer Chat Manager is refused, and left alone
        std::fs::write(
            Manifest::path(&e.backups_dir().join("history")),
            r#"{"format":9}"#,
        )
        .unwrap();
        assert_eq!(list(&e)["outcome"], "refused");
        assert_eq!(pass::run(&e, &mut Collect::default())["outcome"], "refused");
    }
}
