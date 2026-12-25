// `setup choose` (docs/maintenance-spec.md 4.3, 5.6): the ticks of the
// Export part, written to `data/setup/choices.json`. A tick is the user's
// act, so none of it plans or asks. The operations are called by the window;
// [run] reads the spec's words for them (step 4.2). No command line takes
// `setup choose`: the four verbs for programs are in cli.rs.

use std::path::Path;

use chatq_core::setupchoices::{self, Tool};
use serde_json::{Value, json};

use super::privacy::{self, Machine, UPDATE_ITEM};
use crate::maint::out;

fn done(c: &setupchoices::Choices) -> Value {
    json!({ "outcome": "changed", "privacy": c.privacy, "updatePolicy": c.update_policy })
}

fn failed(e: std::io::Error) -> Value {
    out::refused(&format!("choices.json was not written: {e}"))
}

/// Tick or untick one catalog item. The update item is also the choices'
/// `updatePolicy`.
pub fn item(path: &Path, id: &str, on: bool) -> Value {
    if privacy::find(id).is_none() {
        return out::refused(&format!("{id} is not an item of the privacy catalog"));
    }
    let r = setupchoices::update(path, |c| {
        c.privacy.retain(|p| p != id);
        if on {
            c.privacy.push(id.to_string());
        }
        if id == UPDATE_ITEM {
            c.update_policy = on;
        }
    });
    match r {
        Ok(c) => done(&c),
        Err(e) => failed(e),
    }
}

/// Take this PC's values: tick every item whose values all stand as wanted
/// here. Adds, never removes.
pub fn from_this_pc(path: &Path, m: &dyn Machine) -> Value {
    let standing = privacy::standing(m);
    let r = setupchoices::update(path, |c| {
        for id in &standing {
            if !c.privacy.iter().any(|p| p == id) {
                c.privacy.push(id.to_string());
            }
            if *id == UPDATE_ITEM {
                c.update_policy = true;
            }
        }
    });
    match r {
        Ok(c) => done(&c),
        Err(e) => failed(e),
    }
}

/// The tools to carry: `[{"id","source","args"}]`, replacing the list.
pub fn tools(path: &Path, json_text: &str) -> Value {
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(json_text) else {
        return out::refused("--tools wants a JSON list of {id, source, args}");
    };
    let mut tools = Vec::new();
    for t in &list {
        let Some(id) = t
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            return out::refused("every tool needs an id");
        };
        tools.push(Tool {
            id: id.to_string(),
            source: t
                .get("source")
                .and_then(Value::as_str)
                .unwrap_or("winget")
                .to_string(),
            args: t
                .get("args")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default(),
        });
    }
    match setupchoices::update(path, |c| c.tools = tools) {
        Ok(c) => json!({ "outcome": "changed", "tools": c.tools.len() }),
        Err(e) => failed(e),
    }
}

/// The notes (what is installed by hand), replacing the text.
pub fn notes(path: &Path, text: &str) -> Value {
    match setupchoices::update(path, |c| c.notes = text.to_string()) {
        Ok(_) => json!({ "outcome": "changed" }),
        Err(e) => failed(e),
    }
}

#[cfg(test)]
pub const USAGE: &str =
    "setup choose <item> on|off | --from-this-pc | --tools <json> | --notes <text>";

/// `setup choose` from its words (spec 4.3), for the window and the
/// operations behind it: one of the four forms, or a refusal that says them.
/// In-process only, as the spec's table has it: no command line takes it.
#[cfg(test)]
pub fn run(path: &Path, m: &dyn Machine, words: &[&str]) -> Value {
    match words {
        ["--from-this-pc"] => from_this_pc(path, m),
        ["--tools", json_text] => tools(path, json_text),
        ["--notes", text] => notes(path, text),
        [id, "on"] => item(path, id, true),
        [id, "off"] => item(path, id, false),
        _ => out::refused(&format!("usage: {USAGE}")),
    }
}

#[cfg(test)]
mod tests {
    use super::super::privacy::fake::Table;
    use super::*;
    use crate::maint::scratch;

    fn path(name: &str) -> std::path::PathBuf {
        scratch("choose", name).join("choices.json")
    }

    #[test]
    fn from_this_pc_ticks_only_items_that_stand() {
        let p = path("stand");
        let m = Table::default()
            .with(privacy::find("advertising-id").unwrap())
            .with(privacy::find(UPDATE_ITEM).unwrap())
            // half an item: one of its two values only
            .with(privacy::find("diagnostic-data").unwrap());
        let mut m = m;
        m.regs.retain(|(_, k, _), _| {
            !k.starts_with(r"SOFTWARE\Policies\Microsoft\Windows\DataCollection")
        });
        let o = from_this_pc(&p, &m);
        assert_eq!(o["outcome"], "changed");
        let c = setupchoices::read(&p);
        // the services are absent from this machine, so they count as chosen
        assert!(c.privacy.contains(&"advertising-id".to_string()));
        assert!(c.privacy.contains(&UPDATE_ITEM.to_string()));
        assert!(c.privacy.contains(&"telemetry-services".to_string()));
        assert!(!c.privacy.contains(&"diagnostic-data".to_string()));
        assert!(!c.privacy.contains(&"location".to_string()));
        assert!(!c.privacy.contains(&"platformio-telemetry".to_string()));
        assert!(c.update_policy);
    }

    #[test]
    fn from_this_pc_adds_never_removes() {
        let p = path("adds");
        item(&p, "location", true);
        notes(&p, "IAR\nSEGGER");
        // a machine that has nothing set
        from_this_pc(&p, &Table::default());
        let c = setupchoices::read(&p);
        assert!(c.privacy.contains(&"location".to_string()), "kept");
        assert_eq!(c.notes, "IAR\nSEGGER");
        // and a second run adds each item once
        from_this_pc(&p, &Table::default());
        let again = setupchoices::read(&p);
        assert_eq!(again.privacy, c.privacy);
    }

    #[test]
    fn the_words_of_setup_choose_reach_each_form() {
        let p = path("words");
        let m = Table::default().with(privacy::find("advertising-id").unwrap());
        assert_eq!(run(&p, &m, &["location", "on"])["outcome"], "changed");
        assert_eq!(setupchoices::read(&p).privacy, ["location"]);
        run(&p, &m, &["location", "off"]);
        assert!(setupchoices::read(&p).privacy.is_empty());
        run(&p, &m, &["--from-this-pc"]);
        assert!(
            setupchoices::read(&p)
                .privacy
                .contains(&"advertising-id".to_string())
        );
        run(&p, &m, &["--notes", "IAR"]);
        assert_eq!(setupchoices::read(&p).notes, "IAR");
        run(&p, &m, &["--tools", r#"[{"id":"Git.Git"}]"#]);
        assert_eq!(setupchoices::read(&p).tools[0].id, "Git.Git");
        // any other words say the forms, and write nothing
        let before = setupchoices::read(&p);
        for words in [
            vec![],
            vec!["location"],
            vec!["location", "maybe"],
            vec!["--from-this-pc", "location"],
            vec!["--notes"],
            vec!["--tools", "[]", "x"],
        ] {
            let o = run(&p, &m, &words);
            assert_eq!(o["outcome"], "refused", "{words:?}");
            assert!(o["error"].as_str().unwrap().starts_with("usage:"));
        }
        assert_eq!(setupchoices::read(&p), before);
    }

    #[test]
    fn an_item_ticks_off_and_on_and_an_unknown_one_is_refused() {
        let p = path("tick");
        assert_eq!(item(&p, UPDATE_ITEM, true)["outcome"], "changed");
        assert!(setupchoices::read(&p).update_policy);
        item(&p, UPDATE_ITEM, false);
        let c = setupchoices::read(&p);
        assert!(!c.update_policy && c.privacy.is_empty());
        assert_eq!(item(&p, "no-such-item", true)["outcome"], "refused");
        assert_eq!(tools(&p, "nonsense")["outcome"], "refused");
        assert_eq!(tools(&p, r#"[{"source":"winget"}]"#)["outcome"], "refused");
        tools(
            &p,
            r#"[{"id":"Microsoft.PowerShell","args":["--location","C:\\pwsh7"]}]"#,
        );
        let c = setupchoices::read(&p);
        assert_eq!(c.tools[0].source, "winget");
        assert_eq!(c.tools[0].args, ["--location", r"C:\pwsh7"]);
    }
}
