//! `find_chats`: past chats by words in their title
//! or first and last prompts, from `data/chat-index.csv`. Only what the
//! index holds is searched, not the transcripts.
//!
//! The rows are the console's pool ([console::index::pool_of](native/overlay/src/console/index.rs)):
//! titled, newest first by `When`, a chat with no date last, equal dates in
//! the index's own order; here with Copilot's rows and the hidden ones
//! available, and the words as a filter.

use crate::args::Args;
use crate::text::iso;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, parse_text};
use chatq_overlay_collect::jobrow::{IndexRow, index_rows};
use serde_json::{Value, json};
use std::path::Path;

pub const ARGS: &[&str] = &["query", "provider", "limit", "includeHidden"];
pub const PROVIDERS: &[&str] = &[
    "claude",
    "codex",
    "copilot",
    "gemini",
    "antigravity",
    "copilotcli",
];

/// The last segment of a folder, either separator, none for an empty one.
fn last_segment(cwd: &str) -> &str {
    cwd.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
}

/// A chat's project: where it ran, else the index's group (Claude's folder
/// slug of it).
fn project_of(r: &IndexRow) -> &str {
    match r.cwd.as_deref().map(last_segment) {
        Some(p) if !p.is_empty() => p,
        _ => &r.group,
    }
}

/// Every word, lowercase by Unicode, is in the title or one of the previews.
fn matches(r: &IndexRow, words: &[String]) -> bool {
    let fields: Vec<String> = std::iter::once(&r.title)
        .chain(&r.first)
        .chain(&r.last)
        .map(|f| f.to_lowercase())
        .collect();
    words.iter().all(|w| fields.iter().any(|f| f.contains(w)))
}

/// The matching rows, newest first, and how many matched before `limit`.
pub fn find(
    rows: Vec<IndexRow>,
    query: &str,
    provider: Option<&str>,
    include_hidden: bool,
    limit: usize,
) -> (usize, Vec<Value>) {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut hits: Vec<(Option<i64>, IndexRow)> = rows
        .into_iter()
        .filter(|r| provider.is_none_or(|p| r.provider.eq_ignore_ascii_case(p)))
        .filter(|r| include_hidden || !r.hidden)
        .filter(|r| !r.title.is_empty() && r.title != "(empty)")
        .filter(|r| matches(r, &words))
        .map(|r| {
            (
                parse_text(&r.when, Flavour::Desktop).map(|t| t.timestamp_millis()),
                r,
            )
        })
        .collect();
    // stable: equal dates keep the index's order
    hits.sort_by_key(|(when, _)| std::cmp::Reverse(when.unwrap_or(i64::MIN)));
    let total = hits.len();
    let chats = hits
        .into_iter()
        .take(limit)
        .map(|(when, r)| {
            let when = when
                .and_then(chrono::DateTime::from_timestamp_millis)
                .map_or(Value::Null, |t| Value::String(iso(t)));
            json!({
                "id": r.id,
                "provider": r.provider,
                "title": r.title,
                "project": project_of(&r),
                "cwd": r.cwd.as_deref().filter(|c| !c.is_empty()),
                "when": when,
                "path": r.path,
                "hidden": r.hidden,
            })
        })
        .collect();
    (total, chats)
}

/// `find_chats`.
pub fn find_chats(paths: &Paths, args: Option<&Value>) -> Result<Value, String> {
    let a = Args::new(args, ARGS)?;
    let query = a.required_text("query", 200)?;
    let provider = a.one_of("provider", PROVIDERS)?;
    let limit = a.int("limit", 20, 1, 100)? as usize;
    let hidden = a.flag("includeHidden", false)?;
    let file = Path::new(&paths.data).join("chat-index.csv");
    // none yet is an empty list; a file that is there and will not open is not
    let index_at = match std::fs::File::open(&file) {
        Ok(f) => f.metadata().and_then(|m| m.modified()).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("data/chat-index.csv cannot be read: {e}")),
    };
    let (total, chats) = find(
        index_rows(paths, Flavour::Desktop),
        &query,
        provider.as_deref(),
        hidden,
        limit,
    );
    Ok(json!({
        "indexAt": index_at.map_or(Value::Null, |t| Value::String(iso(t.into()))),
        "total": total,
        "chats": chats,
    }))
}
