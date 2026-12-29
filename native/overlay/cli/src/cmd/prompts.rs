//! chatprompts: data/prompts.json, {name: {text, saved}}; chatq -Use and the
//! completers of the shell read it.

use super::digest::clip;
use super::rows::{self, Ctx};
use crate::out::{self, Colour};
use crate::req::Request;
use chatq_core::clifind;
use chatq_core::fsx::save_text;
use chatq_core::permitrun::json_text;
use chatq_core::time::{Flavour, Instant, parse_text, stamp_utc};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

pub struct Saved {
    pub name: String,
    pub text: String,
    pub saved: Option<Instant>,
}

/// The saved prompts: in the file's order, none where it will not read.
pub fn read(path: &Path, fl: Flavour) -> Vec<Saved> {
    let Some(Value::Object(all)) = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{FEFF}')).ok())
    else {
        return Vec::new();
    };
    all.into_iter()
        .filter_map(|(name, v)| {
            let text = v.get("text")?.as_str()?.to_string();
            let saved = v
                .get("saved")
                .and_then(Value::as_str)
                .and_then(|s| parse_text(s, fl));
            (!text.trim().is_empty()).then_some(Saved { name, text, saved })
        })
        .collect()
}

/// The file's text of the whole list, laid out as Windows PowerShell's JSON.
pub fn file_text(all: &[Saved], now: Instant) -> String {
    let mut store = Map::new();
    for p in all {
        store.insert(
            p.name.clone(),
            json!({ "text": p.text, "saved": stamp_utc(p.saved.unwrap_or(now)) }),
        );
    }
    json_text(&Value::Object(store), Flavour::Desktop)
}

fn is_name(n: &str) -> bool {
    (1..=40).contains(&n.len())
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

/// The editor: CHATQ_EDITOR, else `code --wait`, VISUAL, EDITOR,
/// notepad or nano; waited for.
pub(crate) fn edit(file: &Path, ctx: &Ctx) -> Result<(), String> {
    let env = clifind::Env::process(
        &chatq_overlay_collect::paths::user_home(),
        &ctx.homes.claude,
    );
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
    // the tests never open an editor of the machine's
    if var(crate::req::TEST_ROOT).is_some() && var("CHATQ_EDITOR").is_none() {
        return Err("chatq-cli test guard: no CHATQ_EDITOR".into());
    }
    let spec = var("CHATQ_EDITOR")
        .or_else(|| env.on_path("code").map(|_| "code --wait".to_string()))
        .or_else(|| var("VISUAL"))
        .or_else(|| var("EDITOR"))
        .unwrap_or_else(|| if cfg!(windows) { "notepad" } else { "nano" }.to_string());
    let mut words = spec.split_whitespace();
    let name = words.next().ok_or("no editor")?;
    // `code` is code.cmd on Windows, which only the PATH search finds
    let exe = env.on_path(name).unwrap_or_else(|| PathBuf::from(name));
    std::process::Command::new(exe)
        .args(words)
        .arg(file)
        .status()
        .map(|_| ())
        .map_err(|e| format!("{name} did not start: {e}"))
}

/// The text written in the editor over `old`; the file goes after.
fn from_editor(ctx: &Ctx, old: &str) -> Result<String, String> {
    let id = chatq_core::random::file_name(8);
    let file = ctx.data.join(format!("prompt-{id}.md"));
    save_text(&file, old).map_err(|e| e.to_string())?;
    out::say(
        "     write the prompt in the editor tab, then save and close it (empty = cancel)",
        Colour::DarkGray,
    );
    let text = edit(&file, ctx).and_then(|()| {
        std::fs::read(&file)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .map_err(|e| e.to_string())
    });
    let _ = std::fs::remove_file(&file);
    Ok(text?.trim_matches('\u{FEFF}').trim().to_string())
}

pub fn run(r: &Request) -> i32 {
    let Some(ctx) = Ctx::of(r) else { return 1 };
    let names = r.list("Name");
    let word = names.join(" ");
    let word = word.trim();
    let save = r.args.contains_key("Save").then(|| r.text("Save"));
    let remove = r.args.contains_key("Remove").then(|| r.text("Remove"));
    let path = ctx.data.join("prompts.json");
    let mut all = read(&path, ctx.fl);
    let said = |text: &str| {
        out::say(text, Colour::Yellow);
        0
    };
    let bad = |n: &str| {
        said(&format!(
            "  '{n}' is not a name - 1 to 40 letters, digits, . _ or -; nothing changed"
        ))
    };
    let write = |all: &[Saved]| match save_text(&path, &file_text(all, ctx.now)) {
        Ok(()) => true,
        Err(e) => {
            out::error(&format!("  prompts.json could not be written: {e}"));
            false
        }
    };
    if names.len() > 1 && save.is_none() {
        return said(&format!(
            "  one name at a time - '{word}' is more than one; nothing changed"
        ));
    }
    if save.is_some() && remove.is_some() {
        return said("  -Save and -Remove do not go together; nothing changed");
    }
    if let Some(name) = remove {
        if !is_name(name) {
            return bad(name);
        }
        let Some(had) = all.iter().find(|p| rows::same(&p.name, name)) else {
            return said(&format!(
                "  no saved prompt '{name}' - chatprompts lists them"
            ));
        };
        let had = had.name.clone();
        all.retain(|p| !rows::same(&p.name, name));
        if !write(&all) {
            return 1;
        }
        out::say(&format!("  removed '{had}'"), Colour::Green);
        return 0;
    }
    if let Some(name) = save {
        if !is_name(name) {
            return bad(name);
        }
        let old = all.iter().find(|p| rows::same(&p.name, name));
        let had = old.is_some();
        let text = if word.is_empty() {
            match from_editor(&ctx, old.map_or("", |p| &p.text)) {
                Ok(text) => text,
                Err(why) => {
                    out::error(&format!("  {why}"));
                    return 1;
                }
            }
        } else {
            word.to_string()
        };
        if text.is_empty() {
            return said("  an empty prompt - nothing saved");
        }
        all.retain(|p| !rows::same(&p.name, name));
        all.push(Saved {
            name: name.to_string(),
            text,
            saved: Some(ctx.now),
        });
        if !write(&all) {
            return 1;
        }
        let did = if had { "overwrote" } else { "saved" };
        out::say(
            &format!("  {did} '{name}' · use it with chatq -Use {name}"),
            Colour::Green,
        );
        return 0;
    }
    if !word.is_empty() {
        let Some(p) = all.iter().find(|p| rows::same(&p.name, word)) else {
            return said(&format!(
                "  no saved prompt '{word}' - chatprompts lists them"
            ));
        };
        out::say(&format!("  {}", p.name), Colour::Cyan);
        out::line(&p.text);
        return 0;
    }
    if all.is_empty() {
        out::say(
            "  no saved prompts - chatprompts -Save <name> <text> keeps one",
            Colour::DarkGray,
        );
        return 0;
    }
    let width = out::width();
    let name_w = all.iter().map(|p| p.name.len()).max().unwrap_or(0).min(40);
    // 2 + name + 2 + first line + 2 + date 10
    let room = width.saturating_sub(name_w + 16);
    all.sort_by_key(|p| p.name.to_lowercase());
    for p in &all {
        let first = p
            .text
            .split('\n')
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("");
        let day = p.saved.map_or(String::new(), |s| ctx.clock(s, "%Y-%m-%d"));
        out::part(&format!("  {}  ", out::cell(&p.name, name_w)), Colour::Cyan);
        let first = clip(first, room);
        let pad = " ".repeat(room.saturating_sub(out::cells(&first)));
        out::say(&format!("{first}{pad}  {day}"), Colour::DarkGray);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file's layout, under each PowerShell; its line ends
    /// are the machine's (CRLF on Windows, LF on a Mac).
    #[test]
    fn the_file_is_laid_out_as_powershell_writes_it() {
        let at = parse_text("2026-01-02T03:04:05Z", Flavour::Core);
        let one = [Saved {
            name: "a".into(),
            text: "x\ny".into(),
            saved: at,
        }];
        let nl = if cfg!(windows) { "\r\n" } else { "\n" };
        let now = chrono::Utc::now();
        let desktop = [
            "{",
            "    \"a\":  {",
            "              \"text\":  \"x\\ny\",",
            "              \"saved\":  \"2026-01-02T03:04:05.0000000Z\"",
            "          }",
            "}",
        ];
        assert_eq!(file_text(&one, now), desktop.join(nl));
        assert_eq!(file_text(&[], now), format!("{{{nl}{nl}}}"));
    }

    #[test]
    fn saving_a_prompt_again_changes_no_job_already_queued() {
        let exe = std::env::current_exe().unwrap();
        let root = exe.parent().unwrap().join("tmp").join("prompts-again");
        let _ = std::fs::remove_dir_all(&root);
        let queued = root.join("data").join("queue").join("j.md");
        std::fs::create_dir_all(queued.parent().unwrap()).unwrap();
        std::fs::write(&queued, "Second try").unwrap();
        let save = |text: &str| {
            let args = serde_json::json!({"Name": [text], "Save": "review"});
            run(&Request {
                cmd: "chatprompts".into(),
                args: args.as_object().unwrap().clone(),
                cwd: root.display().to_string(),
                loader: "1.0.0".into(),
                root: root.display().to_string(),
                claude: root.join("claude").display().to_string(),
                core: true,
            })
        };
        assert_eq!((save("Second try"), save("Third try")), (0, 0));
        let saved = read(&root.join("data").join("prompts.json"), Flavour::Core);
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].text, "Third try");
        assert_eq!(std::fs::read_to_string(&queued).unwrap(), "Second try");
    }

    #[test]
    fn a_name_is_letters_digits_dot_bar_and_hyphen() {
        assert!(is_name("a.b_c-1") && is_name(&"x".repeat(40)));
        assert!(!is_name("") && !is_name("a b") && !is_name(&"x".repeat(41)));
    }
}
