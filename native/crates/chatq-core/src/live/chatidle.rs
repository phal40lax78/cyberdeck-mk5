//! Whether a project's chats are idle, as [Test-ChatIdle](src/chatrm.ps1)
//! says it, with [Get-ChatLastWritten](src/chatrm.ps1),
//! [Test-ChatWrittenSince](src/host-work.ps1) and
//! [Test-ChatTranscriptBusy](src/chatrm.ps1) under it. Vector:
//! native/vectors/chat-idle.json (tests/vectors/chat-idle.ps1).
//!
//! Test-ChatIdle is ported as it stands after the other session's merge:
//! a chat that `live` names whose transcript is not among the project's
//! files is looked for by its cwd (the entry's, else the registry's), so an
//! open chat of this project at work is active whatever its file, and one
//! at work whose cwd cannot be had leaves the answer at "cannot tell".

use super::background::{background_tasks, entry_start, print_live};
use super::index::{last_stamp, read_tail};
use super::registry::{RegistryCache, read_registry};
use super::tail::read_chunk_in;
use super::transcript::{ProjectFile, find_transcript_in, project_files, slug_in};
use super::types::{CiMap, Entry, Proc};
use crate::json::{self, ieq, truthy};
use crate::paths::Paths;
use crate::time::{Flavour, Instant, Zone};
use chrono::{Duration, NaiveDateTime};
use serde_json::Value;
use std::path::Path;

/// `-Seconds`' default, `$script:ChatIdleSeconds`.
pub const IDLE_SECONDS: i64 = 60;

/// A transcript's tail is read to this many bytes for its last record's time
/// (Get-ChatLastWritten's `-Size`).
const LAST_WRITTEN_BYTES: u64 = 65536;
/// The chunk [transcript_busy] reads (`-Size 32768`).
const BUSY_BYTES: u64 = 32768;

/// Test-ChatIdle: `Some(true)` idle, `Some(false)` active, None when it
/// cannot be told. None stays distinct, because "safe to reload" guessed
/// wrong costs someone an answer.
///
/// `p`, `env_home` and `cwd` find the project's files ([project_files]);
/// `env_home` is `$script:ChatClaudeHome` (`CLAUDE_CONFIG_DIR`), and
/// `claude_dir` the Claude home whose registry and projects the chats of
/// `live` are asked about (`Get-ChatqHomeDir 'claude' $ConfigDir`, which
/// never reads `CLAUDE_CONFIG_DIR`). `except` leaves one
/// transcript out of what the files alone say: the chat a queued run just
/// wrote to. What `live` says of that chat's own open process still counts.
/// `live` is the list already asked for, so one judgement never asks twice;
/// `procs` is asked, once, for an entry that gives no start of its own.
/// Background work a print-mode run started is left out once no such run of
/// that chat is in `live`. An unreadable registry gives None.
// Deferred: DEFERRED.md "A cheaper look at a window's chats"
#[allow(clippy::too_many_arguments)]
pub fn chat_idle(
    p: &Paths,
    env_home: &Path,
    claude_dir: &Path,
    cwd: &str,
    except: Option<&str>,
    seconds: i64,
    live: &[Entry],
    procs: &mut dyn FnMut() -> Option<Vec<Proc>>,
    now: Instant,
    fl: Flavour,
    zone: Zone,
) -> Option<bool> {
    let mut files = project_files(p, env_home, cwd, fl);
    if files.is_empty() {
        return None;
    }

    // first, what Claude says of the chats it has open: busy is a turn in
    // flight, waiting a permission prompt. A turn that started a workflow or
    // a background agent has ended, though, and reads idle there - so those
    // chats are also searched for work that has not reported back.
    let mut by_id: CiMap<usize> = CiMap::new();
    for (i, f) in files.iter().enumerate() {
        if ieq(&f.ext, ".jsonl") {
            by_id.insert(f.base.clone(), i);
        }
    }
    let slug = slug_in(cwd, fl);
    let mut cwd_of: Option<CiMap<String>> = None;
    let mut unsure = false;
    let mut start_cache: Option<Option<Vec<Proc>>> = None;
    for s in live {
        let at_work = ieq(&s.status, "busy") || ieq(&s.status, "waiting");
        let found: ProjectFile;
        let f: &ProjectFile = if let Some(&i) = by_id.get(&s.session_id) {
            &files[i]
        } else {
            // A chat open here whose transcript is not among the files - the
            // index still names a renamed project's old folder, say - is
            // told ours by its cwd: the entry's, else the registry's
            // (claude agents gives none). Ours and at work is active
            // whatever its file; idle, its file is looked for where Claude
            // Code put it, and none anywhere has started nothing. One at
            // work whose cwd cannot be had leaves the answer at "cannot
            // tell": never idle on a guess.
            let mut sc = s.cwd.clone();
            if sc.is_empty() {
                if cwd_of.is_none() {
                    let reg = read_registry(
                        &claude_dir.join("sessions"),
                        &mut RegistryCache::default(),
                        fl,
                    )
                    .ok()?;
                    let mut m = CiMap::new();
                    for e in reg {
                        m.insert(e.session_id.clone(), e.cwd);
                    }
                    cwd_of = Some(m);
                }
                sc = cwd_of
                    .as_ref()
                    .and_then(|m| m.get(&s.session_id))
                    .cloned()
                    .unwrap_or_default();
            }
            if sc.is_empty() {
                if at_work {
                    unsure = true;
                }
                continue;
            }
            if !ieq(&slug_in(&sc, fl), &slug) {
                continue;
            }
            if at_work {
                return Some(false);
            }
            let Some(path) = find_transcript_in(claude_dir, &sc, &s.session_id, fl) else {
                continue;
            };
            let Some(wrote) = std::fs::metadata(&path)
                .ok()
                .and_then(|md| md.modified().ok())
                .map(Instant::from)
            else {
                continue;
            };
            found = ProjectFile {
                base: String::new(),
                ext: String::new(),
                path,
                wrote,
            };
            &found
        };
        if at_work {
            return Some(false);
        }
        let since = entry_start(s, &mut start_cache, &mut *procs, zone);
        // untouched since this process started: it has started nothing
        if zone.wall(f.wrote) < since {
            continue;
        }
        let skip = !print_live(live, &s.session_id);
        if !background_tasks(&f.path, since, skip, fl, zone).is_empty() {
            return Some(false);
        }
    }

    // then the transcripts themselves - all there is to go on for Codex, or
    // a Claude too old to keep that list. Anything written just now is live -
    // by a record of a turn: a tab a reload brought back touches its file
    // with none ([last_written])
    if let Some(ex) = except.filter(|e| !e.is_empty()) {
        // Deferred: DEFERRED.md "PowerShell's culture compares, approximated"
        files.retain(|f| !ieq(&f.path.to_string_lossy(), ex));
    }
    let now_wall = zone.wall(now);
    let cut = now_wall
        .checked_sub_signed(Duration::seconds(seconds))
        .unwrap_or(NaiveDateTime::MIN);
    for f in &files {
        if written_since(f, cut, fl, zone) {
            return Some(false);
        }
    }

    // quiet on disk is not the same as finished, though. Only a recently
    // touched transcript can still be live, so the rest are not worth opening.
    let since = now_wall
        .checked_sub_signed(Duration::hours(12))
        .unwrap_or(NaiveDateTime::MIN);
    for f in &files {
        if zone.wall(f.wrote) < since {
            continue;
        }
        if transcript_busy(&f.path, fl) == Some(true) {
            return Some(false);
        }
    }
    if unsure {
        return None;
    }
    Some(true)
}

/// Test-ChatWrittenSince: whether a transcript was written after `cut` by a
/// chat at work: the file's time first, which costs nothing, then its
/// records' own ([last_written]) - only for a file touched since.
fn written_since(f: &ProjectFile, cut: NaiveDateTime, fl: Flavour, zone: Zone) -> bool {
    let wrote = zone.wall(f.wrote);
    if wrote <= cut {
        return false;
    }
    last_written(&f.path, wrote, fl, zone) > cut
}

/// Get-ChatLastWritten: when a transcript was last written by a chat at
/// work: its tail's newest record's timestamp (the last 64 KB, through
/// [last_stamp]), not the file's time. Claude writes an idle chat's file
/// with no turn in it as its process starts or ends, so every tab a reload
/// brought back read as written for a minute. `wrote` (local wall time) is
/// also the answer when the tail holds no time (an old format, a file that
/// could not be read), and is never exceeded: a clock set back makes no
/// record newer than the file.
fn last_written(path: &Path, wrote: NaiveDateTime, fl: Flavour, zone: Zone) -> NaiveDateTime {
    let stamp = read_tail(path, LAST_WRITTEN_BYTES, fl).and_then(|t| last_stamp(&t, fl));
    match stamp {
        Some(t) => zone.wall(t).min(wrote),
        None => wrote,
    }
}

/// Test-ChatTranscriptBusy: whether a transcript is parked mid-turn.
/// `Some(true)` mid-turn, `Some(false)` finished, None cannot tell.
///
/// Mtime is blind to the two states that matter most: a session waiting on
/// a permission prompt, and one sitting inside a long tool call. Neither
/// writes anything, so both look finished after a minute - and reloading
/// either one throws away the pending prompt or the answer. The last record
/// carrying a message says where the turn actually got to.
///
/// A line that is not a JSON object is skipped with those that carry no
/// message (PowerShell's member lookup on a list or a scalar is not ported).
fn transcript_busy(path: &Path, fl: Flavour) -> Option<bool> {
    // `-notlike '*.jsonl'`: Claude's format only
    if !path.to_string_lossy().to_lowercase().ends_with(".jsonl") {
        return None;
    }
    let c = read_chunk_in(path, BUSY_BYTES, fl)?;
    let text = if c.split { &c.tail } else { &c.head };
    // TrimStart the BOM: a chunk taken from the head of a file carries it
    // into the first line, and U+FEFF is not white space, so Trim leaves it
    // there and ConvertFrom-Json rejects the line
    let lines: Vec<&str> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .map(|l| l.trim_start_matches('\u{FEFF}').trim())
        .filter(|l| !l.is_empty())
        .collect();
    for line in lines.iter().rev() {
        let o = json::parse_tolerant_in(line.as_bytes(), fl).value;
        let Some(o) = o.filter(Value::is_object) else {
            continue;
        };
        // ai-title, mode and atis-latch trail a turn and say nothing about
        // it, so walk back past them to the last real message
        let message = json::get(Some(&o), "message");
        if !truthy(message) {
            continue;
        }
        let ty = match json::get(Some(&o), "type") {
            Some(Value::String(t)) => t.as_str(),
            _ => "",
        };
        if ieq(ty, "assistant") {
            // tool_use is the agent waiting on a tool - which includes
            // waiting on you to allow one, or to answer a question it asked
            return Some(matches!(
                json::get(message, "stop_reason"),
                Some(Value::String(r)) if ieq(r, "tool_use")
            ));
        }
        if ieq(ty, "user") {
            return Some(true); // a reply is owed
        }
        return None;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> std::path::PathBuf {
        let exe = std::env::current_exe().expect("exe");
        let d = exe.parent().expect("dir").join("tmp").join(name);
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).expect("scratch");
        d
    }

    fn busy(name: &str, text: &str) -> Option<bool> {
        let d = scratch(name);
        let f = d.join("t.jsonl");
        fs::write(&f, text).expect("transcript");
        transcript_busy(&f, Flavour::Desktop)
    }

    #[test]
    fn the_last_message_says_where_the_turn_got_to() {
        let tool = r#"{"type":"assistant","message":{"stop_reason":"tool_use"}}"#;
        let done = r#"{"type":"assistant","message":{"stop_reason":"end_turn"}}"#;
        let user = r#"{"type":"user","message":{"content":"hi"}}"#;
        let tail = r#"{"type":"ai-title","title":"t"}"#;
        assert_eq!(
            busy("busy-tool", &format!("{done}\n{tool}\n{tail}\n")),
            Some(true)
        );
        assert_eq!(
            busy("busy-done", &format!("{tool}\n{done}\r\n")),
            Some(false)
        );
        assert_eq!(busy("busy-user", &format!("{done}\n{user}\n")), Some(true));
        // an unknown type with a message ends the walk: cannot tell
        let odd = r#"{"type":"mode","message":{"x":1}}"#;
        assert_eq!(busy("busy-odd", &format!("{tool}\n{odd}\n")), None);
        // a falsy message is walked past
        let empty = r#"{"type":"assistant","message":""}"#;
        assert_eq!(
            busy("busy-empty", &format!("{tool}\n{empty}\n")),
            Some(true)
        );
        assert_eq!(busy("busy-none", "not json\n"), None);
    }

    #[test]
    fn a_file_that_is_not_jsonl_is_not_read() {
        let d = scratch("busy-ext");
        let f = d.join("t.json");
        fs::write(&f, r#"{"type":"user","message":{"x":1}}"#).expect("file");
        assert_eq!(transcript_busy(&f, Flavour::Desktop), None);
        let upper = d.join("T.JSONL");
        fs::write(&upper, r#"{"type":"user","message":{"x":1}}"#).expect("file");
        assert_eq!(transcript_busy(&upper, Flavour::Desktop), Some(true));
    }
}
