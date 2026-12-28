//! A Copilot CLI chat's files, only ever read: nothing under its home is
//! written but by the CLI. A chat is `session-state/<id>/events.jsonl` with a
//! flat `workspace.yaml` beside it
//! ([Read-CopilotCliWorkspace](src/providers.ps1)).

use crate::autoscan::read::{is_noise_in, json_lines_in};
use crate::live::tail::read_chunk_in;
use crate::time::Flavour;
use crate::transcript::{squash, unescape_json};
use crate::utf8::read_text;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// [Read-CopilotCliWorkspace](src/providers.ps1): the `key: value` lines of the
/// workspace.yaml beside `events`, a value's quotes taken off. Read by line,
/// with no YAML reader; empty where there is no file. The file is read as
/// `[IO.File]::ReadAllLines` under `fl` reads it: a mark dropped, a lone CR
/// ending a line, bytes that are not UTF-8 replaced. The keys are in lower
/// case, as PowerShell's map is case-blind: the last of two spellings wins
/// (native/vectors/index-describe.json).
pub fn workspace(events: &Path, fl: Flavour) -> HashMap<String, String> {
    let file = events.with_file_name("workspace.yaml");
    let (text, _) = read_text(&std::fs::read(file).unwrap_or_default(), fl);
    let mut map = HashMap::new();
    for line in text.split(['\r', '\n']) {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphabetic() || c == '_') {
            continue;
        }
        map.insert(key.to_ascii_lowercase(), unquoted(value.trim(), fl));
    }
    map
}

fn unquoted(v: &str, fl: Flavour) -> String {
    let inner = |q: char| v.strip_prefix(q).and_then(|v| v.strip_suffix(q));
    if let Some(s) = inner('"') {
        unescape_json(s, fl)
    } else if let Some(s) = inner('\'') {
        s.replace("''", "'")
    } else {
        v.to_string()
    }
}

/// The first thing the user typed into the chat: a user.message's
/// `data.content`, white space as one space, machinery passed over.
pub fn first_prompt(events: &Path, fl: Flavour) -> Option<String> {
    let chunk = read_chunk_in(events, 524_288, fl)?;
    json_lines_in(&chunk.head, "\"type\":\"user.message\"", 12, fl)
        .iter()
        .find_map(|l| {
            let v: Value = serde_json::from_str(l).ok()?;
            if v["type"] != "user.message" {
                return None;
            }
            let c = v["data"]["content"].as_str()?.trim();
            (!c.is_empty() && !is_noise_in(c, fl)).then(|| squash(c))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chats_name_folder_and_first_prompt_are_read() {
        let d = std::env::temp_dir().join(format!("core-copilot-files-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let events = d.join("events.jsonl");
        std::fs::write(
            &events,
            concat!(
                r#"{"type":"user.message","data":{"content":"PLAIN from stdin\nline two","transformedContent":"<current_datetime>x</current_datetime>"},"timestamp":"2026-12-24T15:31:48.208Z"}"#,
                "\n"
            ),
        )
        .unwrap();
        assert!(workspace(&events, Flavour::Core).is_empty());
        std::fs::write(
            d.join("workspace.yaml"),
            "id: a6171c72-fd75-4010-955e-f96f12b1b7c5\ncwd: C:\\_Workspace\\work\nname: \"Say: \\\"hi\\\"\"\nuser_named: false\ncreated_at: 2026-12-24T15:31:47.659Z\n",
        )
        .unwrap();
        let w = workspace(&events, Flavour::Core);
        assert_eq!(w["cwd"], "C:\\_Workspace\\work");
        assert_eq!(w["name"], "Say: \"hi\"");
        assert_eq!(w["created_at"], "2026-12-24T15:31:47.659Z");
        assert_eq!(
            first_prompt(&events, Flavour::Core).as_deref(),
            Some("PLAIN from stdin line two")
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
