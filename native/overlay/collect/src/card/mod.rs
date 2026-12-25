//! The card the host answers itself (SPEC 3.10), ported from the PowerShell
//! step's `card <key>`. Each piece is pinned by the `overlay-card` vector
//! (native/vectors/overlay-card.json):
//!
//! | PowerShell | here |
//! |---|---|
//! | Hide-ChatqSecrets (src/permit.ps1) | [secrets::hide_secrets], chatq-core's `redact` |
//! | Get-ChatqPermitExcerpt | [excerpt::permit_excerpt], chatq-core's `permitcard` (vector permit-excerpt) |
//! | Get-ChatqExcerpt, Limit-ChatqText | [words::excerpt], [words::limit_text] |
//! | Get-ChatOverlayCardWhole | [words::whole] |
//! | Format-ChatOverlayCardTime | [words::card_time] |
//! | Get-ChatOverlayJsonText, Get-ChatOverlayToolArg | [words::json_text], [words::tool_arg] |
//! | Format-ChatOverlayCardArg, the `$name` scriptblock | [words::card_arg], [words::tool_name] |
//! | Get-ChatOverlayCardStamp, Get-ChatOverlayCardPrompt | [words::card_stamp], [words::card_prompt] |
//! | Read-ChatOverlayCardTail | [tail::read_card_tail] |
//! | Get-ChatOverlayCardSource | [source::card_source] |
//! | Get-ChatOverlayCardModel | [model::card_model] |
//! | the panel verb's `card` arm | [answer_cached], [card_text] |
//! | the step's read lane, last asked wins | [worker::Worker] |
//! | `.Length`, `Substring`, counted `IndexOf` | [units] |

pub mod cli;
pub mod model;
pub mod source;
pub mod tail;
pub mod units;
pub mod words;
pub mod worker;

pub use chatq_core::{permitcard as excerpt, redact as secrets};

use crate::paths::OverlayPaths;
use chatq_core::time::{Flavour, Zone};
use serde_json::{Value, json};
use source::{SourceIn, card_source, cli_path};
use std::path::PathBuf;
pub use worker::Worker;

/// What a card read needs of the host, all owned: it runs on a thread of
/// its own.
#[derive(Clone, Debug)]
pub struct CardEnv {
    pub fl: Flavour,
    pub zone: Zone,
    pub claude_home: PathBuf,
    pub queue_dir: PathBuf,
}

/// One `card <key> [<more>]` ask: the key as the panel wrote it, the row
/// found for it in the snapshot, what the host holds for that row, and how
/// many pages of earlier talk the card is scrolled back to (0: the tail's).
#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub key: String,
    pub row: Option<Value>,
    pub inp: SourceIn,
    pub more: usize,
}

/// The row data/console-write.json holds: the chat the console last asked
/// the panel to bring a card up for, written there before its bare `write`
/// verb. A chat found by the console's search can be older than any row of
/// the snapshot, so the row is made there, as a Recent one with its `path`.
pub fn written(paths: &OverlayPaths) -> Option<Value> {
    let text = std::fs::read_to_string(paths.console_write()).ok()?;
    serde_json::from_str(&text).ok().filter(Value::is_object)
}

/// What follows `card ` on the verb line, as the key and the pages asked
/// for: `s:1 3` is ("s:1", 3), `s:1` is ("s:1", 0). The verb check
/// (verbs::verb_arg) lets only a key and 1 to 3 digits through.
pub fn ask_words(rest: &str) -> (&str, usize) {
    match rest.split_once(' ') {
        Some((key, n)) => (key, n.trim().parse().unwrap_or(0)),
        None => (rest, 0),
    }
}

/// The card's model, or `Null` where the row is gone. Err where
/// PowerShell's arm throws (`panel card: <message>`). Its tail through
/// `cache`: the card thread's, which serves `env` alone ([tail::TailCache]).
pub fn answer_cached(ask: &Ask, env: &CardEnv, cache: &tail::TailCache) -> Result<Value, String> {
    answer_in(ask, env, None, None, Some(cache))
}

/// [answer_cached] uncached, with the window and the clock given: the
/// vectors' seam.
pub fn answer_at(
    ask: &Ask,
    env: &CardEnv,
    size: Option<usize>,
    now_ms: Option<i64>,
) -> Result<Value, String> {
    answer_in(ask, env, size, now_ms, None)
}

fn answer_in(
    ask: &Ask,
    env: &CardEnv,
    size: Option<usize>,
    now_ms: Option<i64>,
    cache: Option<&tail::TailCache>,
) -> Result<Value, String> {
    let Some(row) = &ask.row else {
        return Ok(Value::Null);
    };
    let mut src = card_source(row, &ask.inp, env);
    if src.path.is_none() {
        src.path = cli_path(row, &ask.inp, env);
    }
    let mut tail = match &src.path {
        Some(p) => Some(
            match cache {
                Some(c) => c.read(p, size, env.fl, env.zone),
                None => tail::read_card_tail(p, size, env.fl, env.zone),
            }
            .map_err(|e| e.to_string())?,
        ),
        None => None,
    };
    // `more` pages of talk back from where the tail's stopped, before it
    let mut start = false;
    let mut asked = ask.more;
    let mut failed = false;
    if let (Some(p), Some(t)) = (&src.path, tail.as_mut()) {
        start = t.edge.at == 0;
        if ask.more > 0 && !start {
            let from = t.edge;
            let page = match cache {
                Some(c) => c.older(p, from, ask.more, env.fl, env.zone),
                None => {
                    tail::older_pages(from, ask.more, |e| tail::read_older(p, e, env.fl, env.zone))
                }
            };
            match page {
                Ok(mut page) => {
                    start = page.edge.at == 0;
                    tail::pin_notes(&mut page.compacts, &t.talk);
                    page.join(t);
                }
                // a page that cannot be read (the transcript shorter than
                // the edge, or no line start at it) must not freeze the
                // card: it is answered with the tail alone and `Asked` 0,
                // so the panel sees the ask unmet and fails it. `Failed`
                // says it was this read, not an older ask's answer in
                // flight, so the panel drops its depth to 0 at once
                // instead of re-asking the deep page every 2 s
                Err(_) => {
                    asked = 0;
                    failed = true;
                }
            }
        }
    }
    // taken after the read, as the arm takes it
    let now = now_ms.unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
    let mut m = model::card_model(row, tail.as_ref(), Some(&src), now, env)?;
    // where the talk reaches, whenever there is a transcript to page (Rust only)
    if let (Some(o), Some(_)) = (m.as_object_mut(), &tail) {
        let mut older = json!({"Asked": asked, "Start": start});
        if failed {
            older["Failed"] = true.into();
        }
        o.insert("Older".into(), older);
    }
    // what the chat has out, one by one (Rust only)
    if let (Some(o), Some(p)) = (m.as_object_mut(), &src.path)
        && let Some(d) = crate::daemons::card(row, p, env.fl)
    {
        o.insert("Daemons".into(), d);
    }
    Ok(m)
}

/// What data/card.json holds: `{"key","at","model"}`.
pub fn card_text(key: &str, at_ms: i64, model: Value) -> String {
    json!({"key": key, "at": at_ms, "model": model}).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_ask_carries_how_many_older_pages() {
        assert_eq!(ask_words("s:1"), ("s:1", 0));
        assert_eq!(ask_words("s:1 3"), ("s:1", 3));
        assert_eq!(ask_words("j:x.y 999"), ("j:x.y", 999));
        // what the verb check lets through is a key and 1 to 3 digits
        assert_eq!(ask_words("s:1 x"), ("s:1", 0));
        assert_eq!(Ask::default().more, 0);
    }
}
