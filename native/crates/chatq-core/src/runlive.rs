//! What the post-run decides of the live chats,
//! each a leaf of Complete-ChatqJobRun that reads or writes a
//! transcript or the machine's idle clock and answers a plain value. They sit
//! under `RunLive` in chatqd, which gives them the registry, the process
//! table, `Paths` and the idle seam.
//!
//! - `late_window`: a window opened the chat while the run went on.
//! - `new_chat_path` and `held_title`: the new chat's transcript and a held
//!   title ([Update-ChatqNewChatPath](src/queue.ps1),
//!   [Update-ChatqHeldTitle](src/queue.ps1)).
//! - `relist`: [Repair-ChatListed](src/live-chats.ps1).
//! - [quiet_minutes], [recent_seconds], [user_away] and [show_kind],
//!   [show_args]: what the run's end asks of [Show-ChatFresh](src/live-chats.ps1)
//!   and when it asks.
//!
//! The transcript readers they use are [crate::transcript]'s. Vector:
//! native/vectors/run-live.json.

use crate::blockscan::ps_double;
use crate::jobs::set_prop;
use crate::jobstore::drop_held_mark;
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::live::background::{SDK_ENTRYPOINTS, print_live};
use crate::live::transcript::find_transcript_in;
use crate::live::types::Entry;
use crate::paths::{Paths, join};
use crate::permitrun::json_compact;
use crate::time::Flavour;
use crate::transcript::{Unlisted, claude_title, head_tail, unlisted_why};
use chrono::{NaiveDateTime, Utc};
use serde_json::{Value, json};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::time::SystemTime;

// ---------------------------------------------------------------- late window

/// The late window of Complete-ChatqJobRun: a Claude run that was not live,
/// not cancelled and not fresh looks at the registry again, and a session of
/// the chat that is interactive (or of no kind), not an SDK's, and started at
/// or after the run's start is a window opened during the run. `live` is
/// `Get-ChatqLiveSessions -RegistryOnly`'s entries; `start_of` is
/// Get-ChatqEntryStart.
pub fn late_window(
    live: &[Entry],
    sid: &str,
    run_start: NaiveDateTime,
    start_of: &mut dyn FnMut(&Entry) -> NaiveDateTime,
) -> bool {
    live.iter().any(|e| {
        ieq(&e.session_id, sid)
            && (e.kind.is_empty() || ieq(&e.kind, "interactive"))
            && !SDK_ENTRYPOINTS.contains(&e.entrypoint.as_str())
            && start_of(e) >= run_start
    })
}

// ---------------------------------------------------------------- the chat's path and title

/// [Update-ChatqNewChatPath](src/queue.ps1): a Claude job whose `path` is not
/// there looks for its transcript by the session's id under its `home` (else
/// `claude_home`), and keeps what it finds as `path` and `group`. True where
/// it did.
pub fn new_chat_path(job: &mut Value, claude_home: &Path, fl: Flavour) -> bool {
    if !ieq(&to_ps_string(get(Some(job), "provider")), "claude")
        || !truthy(get(Some(job), "sessionId"))
    {
        return false;
    }
    let had = to_ps_string(get(Some(job), "path"));
    if truthy(get(Some(job), "path")) && Path::new(&had).exists() {
        return false;
    }
    let base = if truthy(get(Some(job), "home")) {
        to_ps_string(get(Some(job), "home"))
    } else {
        claude_home.to_string_lossy().into_owned()
    };
    let cwd = to_ps_string(get(Some(job), "cwd"));
    let sid = to_ps_string(get(Some(job), "sessionId"));
    let Some(p) = find_transcript_in(Path::new(&base), &cwd, &sid, fl) else {
        return false;
    };
    let group = p
        .parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    set_prop(job, "path", json!(p.to_string_lossy()));
    set_prop(job, "group", json!(group));
    true
}

/// `^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$`
/// (`$` of .NET also takes a final `\n`, which agy's id never carries).
fn is_guid(s: &str) -> bool {
    let s = s.strip_suffix('\n').unwrap_or(s);
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12]
            .iter()
            .zip(&parts)
            .all(|(n, p)| p.len() == *n && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// [Set-ChatqAgyChat](src/queue.ps1): a new Antigravity chat has neither id
/// nor transcript when it is queued. The job takes the id agy's init line
/// names (`session`) and the transcript's path where agy keeps it
/// (`<agy_home>\brain\<id>\.system_generated\logs\transcript.jsonl`), whether
/// or not agy has written it yet; each only where the job has none, so a
/// second look at the run's end changes nothing. True where the job changed.
pub fn adopt_agy_chat(job: &mut Value, session: &str, agy_home: &str) -> bool {
    if !ieq(&to_ps_string(get(Some(job), "provider")), "antigravity") {
        return false;
    }
    let mut changed = false;
    if to_ps_string(get(Some(job), "sessionId")).is_empty() && is_guid(session) {
        set_prop(job, "sessionId", json!(session));
        changed = true;
    }
    let sid = to_ps_string(get(Some(job), "sessionId"));
    if !sid.is_empty() && to_ps_string(get(Some(job), "path")).is_empty() {
        let logs = join(
            &join(&join(&join(agy_home, "brain"), &sid), ".system_generated"),
            "logs",
        );
        set_prop(job, "path", json!(join(&logs, "transcript.jsonl")));
        changed = true;
    }
    changed
}

/// [Update-ChatqHeldTitle](src/queue.ps1): a phone-made chat's neutral title
/// (`titleHeld`) gives way to Claude's own, its rename or its AI's title, and
/// the chat's mark in data/held-titles.json is dropped. True where the title
/// changed.
pub fn held_title(job: &mut Value, p: &Paths, fl: Flavour) -> bool {
    if !truthy(get(Some(job), "titleHeld"))
        || !ieq(&to_ps_string(get(Some(job), "provider")), "claude")
        || !truthy(get(Some(job), "path"))
    {
        return false;
    }
    let path = to_ps_string(get(Some(job), "path"));
    let Some(title) = claude_title(Path::new(&path), fl) else {
        return false;
    };
    set_prop(job, "title", json!(title));
    set_prop(job, "titleHeld", json!(false));
    drop_held_mark(
        p,
        &to_ps_string(get(Some(job), "sessionId")),
        fl,
        Utc::now(),
    );
    true
}

// ---------------------------------------------------------------- listed again

/// What [relist] found, Repair-ChatListed's five words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listed {
    Listed,
    Relisted,
    Unlistable,
    Held,
    Unknown,
}

impl Listed {
    pub fn as_str(self) -> &'static str {
        match self {
            Listed::Listed => "listed",
            Listed::Relisted => "relisted",
            Listed::Unlistable => "unlistable",
            Listed::Held => "held",
            Listed::Unknown => "unknown",
        }
    }
}

/// `Get-ChatListedLine`: the record that lists a chat again.
fn listed_line(sid: &str, fl: Flavour) -> String {
    format!(
        "{{\"type\":\"chatq-listed\",\"entrypoint\":\"claude-vscode\",\"sessionId\":{}}}",
        json_compact(&json!(sid), fl)
    )
}

/// [Repair-ChatListed](src/live-chats.ps1): a chat Claude Code leaves out of
/// its lists by its tail alone is listed again by one line at its end, not
/// while a process may be writing to it (`live`: the session's entries).
/// The file keeps its write time unless something else wrote meanwhile.
pub fn relist(path: &Path, sid: &str, live: &[Entry], fl: Flavour) -> Listed {
    if path.as_os_str().is_empty() || !path.is_file() {
        return Listed::Unknown;
    }
    let Some(ht) = head_tail(path) else {
        return Listed::Unknown;
    };
    if ht.len == 0 {
        return Listed::Unknown;
    }
    match unlisted_why(&ht.head, &ht.tail) {
        Unlisted::Listed => return Listed::Listed,
        Unlisted::Head => return Listed::Unlistable,
        Unlisted::Tail => {}
    }
    if print_live(live, sid) {
        return Listed::Held;
    }
    if live
        .iter()
        .any(|e| ieq(&e.session_id, sid) && (ieq(&e.status, "busy") || ieq(&e.status, "waiting")))
    {
        return Listed::Held;
    }
    let mut text = listed_line(sid, fl) + "\n";
    if !ht.tail.ends_with('\n') {
        text.insert(0, '\n');
    }
    match append_keeping_time(path, text.as_bytes()) {
        Ok(()) => Listed::Relisted,
        Err(_) => Listed::Unknown,
    }
}

/// Open-ChatAppend, the write, and the file's write time as it was where
/// nothing else wrote meanwhile (and looked at once more, so a write in that
/// instant keeps a time of now).
fn append_keeping_time(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let meta = std::fs::metadata(path)?;
    let (was, before) = (meta.modified()?, meta.len());
    let mut f = open(path, true)?;
    f.write_all(bytes)?;
    f.flush()?;
    drop(f);
    let want = before + bytes.len() as u64;
    if std::fs::metadata(path)?.len() == want {
        open(path, false)?.set_modified(was)?;
        if std::fs::metadata(path)?.len() != want {
            open(path, false)?.set_modified(SystemTime::now())?;
        }
    }
    Ok(())
}

/// A transcript opened shared as its writer allows: appending only, or for
/// writing its times.
fn open(path: &Path, append: bool) -> std::io::Result<std::fs::File> {
    let mut o = OpenOptions::new();
    if append {
        o.append(true);
    } else {
        o.write(true);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
        o.share_mode(7);
    }
    o.open(path)
}

// ---------------------------------------------------------------- away, show fresh

/// [Get-ChatqQuietMinutes](src/alerts.ps1): `[double]` of config
/// `quietMinutes`, 5 where it is not there. Err where the cast throws.
// Deferred: DEFERRED.md "The post-run's transcript readers"
pub fn quiet_minutes(cfg: &Value) -> Result<f64, String> {
    match get(Some(cfg), "quietMinutes") {
        None => Ok(5.0),
        Some(v) => ps_double(Some(v)),
    }
}

/// `[int][Math]::Max(60, $quiet * 60)`: the seconds a chat written that
/// recently is someone's (`-Seconds` of Show-ChatFresh). Err where the cast
/// is out of range.
pub fn recent_seconds(quiet: f64) -> Result<i64, String> {
    let s = quiet * 60.0;
    if s.is_nan() {
        return Err("Cannot convert NaN to Int32".into());
    }
    let r = s.max(60.0).round_ties_even();
    if r < f64::from(i32::MIN) || r > f64::from(i32::MAX) {
        return Err("Value was either too large or too small for an Int32.".into());
    }
    Ok(r as i64)
}

/// [Test-ChatqUserAway](src/alerts.ps1): nobody at the PC for the quiet
/// minutes, known: 0 minutes, or an idle clock that cannot be read, is never
/// away.
pub fn user_away(quiet: f64, idle: Option<f64>) -> bool {
    quiet > 0.0 && idle.is_some_and(|s| s >= quiet * 60.0)
}

/// What the run's end does about showing the chat fresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Show-ChatFresh `-Via run`
    Fresh,
    /// a new chat that finished: Write-ChatReloadRequest and `newOffered`
    Offer,
    Neither,
}

/// Complete-ChatqJobRun's choice: the window still holding the chat is shown
/// it fresh unless the run goes back in the queue (`limited`, `overloaded`, `held`)
/// or was cancelled but for a `chatqrun -Stop`; else a new chat that
/// finished, not offered before, not cancelled, whose transcript is there, is
/// offered to the windows on its folder.
// Deferred: DEFERRED.md "A chat no process holds gets no request"
pub fn show_kind(
    was_live: bool,
    by_stop: bool,
    was_cancelled: bool,
    out_kind: &str,
    job: &Value,
) -> Show {
    let kind_in = |words: &[&str]| words.iter().any(|w| ieq(out_kind, w));
    if was_live && (by_stop || !was_cancelled) && !kind_in(&["limited", "overloaded", "held"]) {
        return Show::Fresh;
    }
    let path = to_ps_string(get(Some(job), "path"));
    // not an Antigravity or Copilot CLI chat: the reload is for a VS Code
    // window's Claude list
    if ieq(&to_ps_string(get(Some(job), "kind")), "new")
        && !ieq(&to_ps_string(get(Some(job), "provider")), "antigravity")
        && !ieq(&to_ps_string(get(Some(job), "provider")), "copilotcli")
        && !truthy(get(Some(job), "newOffered"))
        && !was_cancelled
        && !kind_in(&["limited", "overloaded", "held", "network", "auth"])
        && truthy(get(Some(job), "path"))
        && Path::new(&path).exists()
    {
        return Show::Offer;
    }
    Show::Neither
}

/// What a run's Show-ChatFresh call is given besides the job's own fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowArgs {
    /// `-Seconds`
    pub seconds: i64,
    /// `-Away`
    pub away: bool,
    /// `-Auto`
    pub auto: bool,
    /// `-HandoverPids`: the windows the handover asked, none without one
    pub handover_pids: Vec<i32>,
    /// `-JobId`
    pub job_id: String,
}

/// The `-Seconds`, `-Away`, `-Auto`, `-HandoverPids` and `-JobId` of that
/// call, from the config, the idle clock (`idle`: Get-ChatqIdleSeconds), the
/// job and the run (`host_pids`, and whether it handed over). Err where the
/// quiet minutes cannot be cast.
pub fn show_args(
    job: &Value,
    cfg: &Value,
    idle: Option<f64>,
    handover: bool,
    host_pids: &[i32],
) -> Result<ShowArgs, String> {
    let quiet = quiet_minutes(cfg)?;
    Ok(ShowArgs {
        seconds: recent_seconds(quiet)?,
        away: user_away(quiet, idle),
        auto: truthy(get(Some(job), "auto")),
        handover_pids: if handover {
            host_pids.to_vec()
        } else {
            Vec::new()
        },
        job_id: to_ps_string(get(Some(job), "id")),
    })
}
