//! The copilot provider of the index, VS Code's Copilot Chat: its `Discover`,
//! `Describe`, `IsEmpty` and the workspace's name, over VS Code's User folder
//! (native/vectors/cli-find.json). The console's sync never asks for it: the
//! commands of chatq-cli do.

use super::Rec;
use super::scan::{self, Found};
use crate::types::Env;
use crate::words::format_title;
use chatq_core::autoscan::read::is_noise_in;
use chatq_core::describe::{distinct_run, read_all_text};
use chatq_core::live::tail::read_chunk_in;
use chatq_core::time::{Flavour, Instant};
use chatq_core::transcript::{get_json_string, like_has, net_trim, squash, unescape_json};
use regex::Regex;
use serde_json::Value;
use std::path::Path;
use std::sync::LazyLock;

const COUNT: usize = 3;
/// The chunk read's default size.
const CHUNK: u64 = 524_288;
/// A session file no bigger than this can be one with no request yet.
const GHOST: i64 = 65_536;

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a copilot pattern")
}

/// What was typed, in a request of the session's JSON.
static PROMPT: LazyLock<Regex> =
    LazyLock::new(|| regex(r#""message":\s*\{\s*"text":\s*"((?:[^"\\]|\\.)*)""#));
/// PowerShell's `-match` takes no case.
static LAST_AT: LazyLock<Regex> = LazyLock::new(|| regex(r#"(?i)"lastMessageDate":\s*(\d+)"#));
static MADE_AT: LazyLock<Regex> = LazyLock::new(|| regex(r#"(?i)"creationDate":\s*(\d+)"#));
static NO_REQUESTS: LazyLock<Regex> = LazyLock::new(|| regex(r#"(?i)"requests":\s*\[\s*\]"#));

/// `workspaceStorage/<hash>/chatSessions/<id>.json`.
pub(super) fn discover(code_user: &Path) -> Vec<Found> {
    let root = code_user.join("workspaceStorage");
    let mut out = Vec::new();
    for (hash, _) in scan::list(&root).dirs {
        let dir = root.join(hash).join("chatSessions");
        for (name, md) in scan::list(&dir).files {
            let Some(at) = name.len().checked_sub(5) else {
                continue;
            };
            if !name.is_char_boundary(at) || !name[at..].eq_ignore_ascii_case(".json") {
                continue;
            }
            let Ok(modified) = md.modified() else {
                continue;
            };
            let mtime = Instant::from(modified);
            out.push(Found {
                path: dir.join(&name),
                base: name[..at].to_string(),
                size: i64::try_from(md.len()).unwrap_or(i64::MAX),
                ticks: crate::cutoff::ticks_of_instant(mtime),
                mtime,
            });
        }
    }
    out
}

/// A session no prompt was ever sent in (the provider's `IsEmpty`).
pub(super) fn is_empty(path: &Path, len: i64, fl: Flavour) -> bool {
    len <= GHOST && read_all_text(path, fl).is_some_and(|t| NO_REQUESTS.is_match(&t))
}

fn prompts(text: &str, fl: Flavour) -> Vec<String> {
    if !like_has(text, "\"message\"", fl) {
        return Vec::new();
    }
    distinct_run(
        PROMPT
            .captures_iter(text)
            .filter_map(|m| {
                let said = unescape_json(&m[1], fl);
                let said = squash(&said);
                let said = net_trim(&said);
                (!said.is_empty() && !is_noise_in(said, fl)).then(|| said.to_string())
            })
            .collect(),
    )
}

/// The folder the chats of a storage folder belong to, by its leaf name; the
/// storage folder's own where none is named.
fn workspace_name(storage: &Path, fl: Flavour) -> String {
    let own = storage
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    read_all_text(&storage.join("workspace.json"), fl)
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("folder")?.as_str().map(unescape_uri))
        .filter(|u| !u.is_empty())
        .map_or(own, |u| scan::split_leaf(&u))
}

/// `[Uri]::UnescapeDataString`: each `%XX` a byte of UTF-8; one that is no
/// hex stays as it lies.
fn unescape_uri(text: &str) -> String {
    let b = text.as_bytes();
    let hex = |i: usize| b.get(i).and_then(|&c| char::from(c).to_digit(16));
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `Describe`: None where the file will not read.
pub(super) fn describe(f: &Found, env: &Env) -> Option<Rec> {
    let fl = env.fl;
    let c = read_chunk_in(&f.path, CHUNK, fl)?;
    let split = c.split;
    let mut head = c.head;
    let mut meta = if split { c.tail } else { head.clone() };
    let first_of = |t: &str| -> Vec<String> { prompts(t, fl).into_iter().take(COUNT).collect() };
    let last_of = |t: &str| -> Vec<String> {
        let all = prompts(t, fl);
        all[all.len().saturating_sub(COUNT)..].to_vec()
    };
    let (mut first, mut last) = (first_of(&head), last_of(&meta));
    if first.is_empty() && split {
        head = read_all_text(&f.path, fl)?;
        meta = head.clone();
        first = first_of(&head);
        last = last_of(&meta);
    }
    let mut title = get_json_string(&meta, "customTitle").unwrap_or_default();
    let titled = if title.is_empty() {
        title = first.first().cloned().unwrap_or_default();
        "first message"
    } else {
        title = unescape_json(&title, fl);
        "renamed"
    };
    let when = [&*LAST_AT, &*MADE_AT]
        .into_iter()
        .find_map(|rx| rx.captures(&meta))
        .and_then(|m| m[1].parse::<i64>().ok())
        .and_then(Instant::from_timestamp_millis)
        .unwrap_or(f.mtime);
    let storage = f.path.parent().and_then(Path::parent)?;
    Some(Rec {
        id: f.base.clone(),
        title: format_title(&title, 60),
        titled,
        group: workspace_name(storage, fl),
        cwd: None,
        hidden: false,
        when,
        first,
        last,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_uri_reads_as_its_path() {
        assert_eq!(
            unescape_uri("file:///c%3A/a/My%20App"),
            "file:///c:/a/My App"
        );
        assert_eq!(unescape_uri("%ED%95%9C 100% %4"), "\u{d55c} 100% %4");
    }
}
