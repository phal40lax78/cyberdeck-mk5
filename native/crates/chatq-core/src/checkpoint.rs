//! The checkpoint note a chat wrote before a usage limit cut it off, read
//! back from its transcript, and the text a continue sends with it:
//! [Get-ChatqCheckpointNote](src/queue.ps1) and
//! [Get-ChatqContinuePrompt](src/queue.ps1).
//! The pre-run's `PreIo::continue_prompt` is [continue_prompt]. Vector:
//! native/vectors/checkpoint.json.

use crate::board::clock_time;
use crate::jobstore::CONTINUE_TEXT;
use crate::json::{eq_true, get, ieq, parse_tolerant_in, to_ps_string, truthy};
use crate::live::index::read_tail;
use crate::runpre::ContinuePrompt;
use crate::time::{Flavour, Instant, Zone, date_of_in};
use serde_json::Value;
use std::path::Path;

/// `$script:ChatqCheckpointMark`: the first line of a note.
pub const MARK: &str = "[chatq checkpoint]";
/// `$script:ChatqCheckpointNoteMax`: the note's length, in UTF-16 units.
pub const NOTE_MAX: usize = 2000;
/// How far back the note is looked for.
const TAIL: u64 = 4 * 1024 * 1024;
/// `$script:ChatqEllipsis`
const ELLIPSIS: char = '\u{2026}';

/// The note: its text, and when its record says it was written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub at: Option<Instant>,
}

/// `Limit-ChatqText $t $max -Ellipsis`: at most `max` UTF-16 units, never
/// between the halves of an emoji, a cut marked by an ellipsis.
pub fn limit_text(t: &str, max: usize) -> String {
    let u: Vec<u16> = t.encode_utf16().collect();
    if u.len() <= max {
        return t.to_string();
    }
    let mut n = max.saturating_sub(1);
    if n > 0 && (0xD800..0xDC00).contains(&u[n - 1]) {
        n -= 1;
    }
    let mut cut = String::from_utf16_lossy(&u[..n]);
    cut.truncate(cut.trim_end().len());
    cut.push(ELLIPSIS);
    cut
}

fn parse(line: &str, fl: Flavour) -> Option<Value> {
    parse_tolerant_in(line.as_bytes(), fl)
        .value
        .filter(|v| truthy(Some(v)))
}

/// `[string]$v -eq 'x'` of a field.
fn is_word(v: &Value, name: &str, word: &str) -> bool {
    ieq(&to_ps_string(get(Some(v), name)), word)
}

/// [Test-ChatqRealPrompt](src/phone-down.ps1): a transcript line that is
/// something typed, a user record that is not a side chat's, not Claude
/// Code's own (`isMeta`), whose content is text: a string, or blocks with
/// text in them and no tool result.
pub fn real_prompt(line: &str, fl: Flavour) -> bool {
    if !line.contains("\"type\":\"user\"") || line.contains("\"type\":\"tool_result\"") {
        return false;
    }
    let Some(o) = parse(line, fl) else {
        return false;
    };
    if !is_word(&o, "type", "user")
        || eq_true(get(Some(&o), "isSidechain"))
        || eq_true(get(Some(&o), "isMeta"))
    {
        return false;
    }
    let Some(msg) = get(Some(&o), "message").filter(|m| truthy(Some(m))) else {
        return false;
    };
    match get(Some(msg), "content") {
        Some(Value::String(c)) => !c.trim().is_empty(),
        Some(Value::Array(blocks)) => {
            let live: Vec<&Value> = blocks.iter().filter(|b| truthy(Some(b))).collect();
            if live.iter().any(|b| is_word(b, "type", "tool_result")) {
                return false;
            }
            live.iter()
                .any(|b| is_word(b, "type", "text") && truthy(get(Some(b), "text")))
        }
        Some(b @ Value::Object(_)) => {
            !is_word(b, "type", "tool_result")
                && is_word(b, "type", "text")
                && truthy(get(Some(b), "text"))
        }
        _ => false,
    }
}

/// The note in the text of a transcript's tail (`size` of `len` bytes
/// read), walking its lines backwards: the first assistant message, not a
/// side chat's, whose text starts with the mark; a typed prompt first ends
/// the walk with none.
fn note_in(text: &str, partial: bool, fl: Flavour, zone: Zone) -> Option<Note> {
    let lines: Vec<&str> = text.split('\n').collect();
    // the first line of a tail is cut in two
    let start = usize::from(partial);
    for i in (start..lines.len()).rev() {
        let l = lines[i];
        // a record that holds the mark may be an assistant's, or a user's
        // that quotes one (a tool result): the parsed type says which
        if l.contains(MARK)
            && l.contains("\"type\":\"assistant\"")
            && let Some(o) = parse(l, fl).filter(|o| is_word(o, "type", "assistant"))
        {
            let msg = get(Some(&o), "message").filter(|m| truthy(Some(m)));
            if eq_true(get(Some(&o), "isSidechain")) || msg.is_none() {
                continue;
            }
            let blocks: Vec<&Value> = match get(msg, "content") {
                Some(Value::Array(a)) => a.iter().collect(),
                Some(Value::Null) | None => Vec::new(),
                Some(one) => vec![one],
            };
            for b in blocks {
                if !truthy(Some(b)) || !is_word(b, "type", "text") {
                    continue;
                }
                let x = to_ps_string(get(Some(b), "text"));
                let Some(rest) = x.trim_start().strip_prefix(MARK) else {
                    continue;
                };
                let note = rest.trim();
                if note.is_empty() {
                    continue;
                }
                return Some(Note {
                    text: limit_text(note, NOTE_MAX),
                    at: date_of_in(get(Some(&o), "timestamp"), fl, zone),
                });
            }
            continue;
        }
        if l.contains("\"type\":\"user\"") && real_prompt(l, fl) {
            return None;
        }
    }
    None
}

/// [Get-ChatqCheckpointNote](src/queue.ps1) of a transcript: None for no
/// file, no note, or a read that fails (it never throws).
pub fn note(path: &Path, fl: Flavour, zone: Zone) -> Option<Note> {
    if path.as_os_str().is_empty() || !path.exists() {
        return None;
    }
    let len = std::fs::metadata(path).ok()?.len();
    let t = read_tail(path, TAIL, fl).filter(|t| !t.is_empty())?;
    note_in(&t, TAIL < len, fl, zone)
}

/// [Get-ChatqContinuePrompt](src/queue.ps1) of a job: for a Claude chat that
/// wrote a note before it was cut off, the continue text and the note,
/// quoted; else the plain text. `at` is the note's time as the text says it
/// (`Format-ChatqClockTime`, against `now`), `note_at` as the start's log
/// line has it (`HH:mm`).
pub fn continue_prompt(job: &Value, fl: Flavour, zone: Zone, now: Instant) -> ContinuePrompt {
    let plain = || ContinuePrompt {
        text: CONTINUE_TEXT.to_string(),
        note_at: None,
    };
    if !is_word(job, "provider", "claude") {
        return plain();
    }
    let path = to_ps_string(get(Some(job), "path"));
    let Some(n) = note(Path::new(&path), fl, zone) else {
        return plain();
    };
    let when =
        n.at.map(|at| format!(" at {}", clock_time(at, now, zone)))
            .unwrap_or_default();
    ContinuePrompt {
        text: format!(
            "{CONTINUE_TEXT} The usage limit cut you off; this is the checkpoint note you wrote{when}, before the cut-off:\n\n{}\n\nWork after the note may be half done - check the files and commands it names before you go on.",
            n.text
        ),
        note_at: n.at.map(|at| zone.wall(at).format("%H:%M").to_string()),
    }
}
