//! What each chat said last: ports [Update-ChatOverlayText](src/overlay-data.ps1),
//! [Find-ChatOverlayTranscript](src/overlay-data.ps1),
//! [Find-ChatTranscriptPath](src/live-chats.ps1), [Get-ChatSlug](src/core.ps1)
//! and the text part of [Invoke-ChatOverlayCycle](src/overlay-data.ps1)
//! (the read order, the 250 ms slice, the tabs' texts, the prune).
//! Vector: native/vectors/overlay-text.json.

use crate::tail::{self, Rec, find_tail_records, json_lines_in, member, read_chunk_in, step};
use crate::types::{CiSet, Entry, Env, OpenTab, Pass, PromptKind, SCAN_BUDGET, TextState};
use chatq_core::json::ieq;
use chatq_core::paths::join;
use chatq_core::provider::Cli;
use chatq_core::time::{Flavour, Zone};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// What a transcript that grew is read back from at most: 8 MB before its end.
const GROWN_BACK: i64 = 8 * 1024 * 1024;

// moved to chatq-core ([chatq_core::live::transcript]), which chatqd finds transcripts with too
pub use chatq_core::live::transcript::{
    find_chat_transcript_path, find_transcript, find_transcript_in, slug, slug_in,
};

/// The first real prompt of a chat nothing has titled: Read-ChatChunk
/// 262144, Get-ChatJsonLines 4, Read-ClaudePrompt.
pub fn first_prompt(path: &Path, fl: Flavour) -> Option<String> {
    first_prompt_in(path, fl, Zone::Local)
}

/// [first_prompt], with pwsh 7's dates made in `zone`.
pub fn first_prompt_in(path: &Path, fl: Flavour, zone: Zone) -> Option<String> {
    let c = read_chunk_in(path, 262144, fl)?;
    json_lines_in(&c.head, "\"type\":\"user\"", 4, fl)
        .iter()
        .find_map(|l| tail::read_claude_prompt_in(l, fl, zone).filter(|t| !t.is_empty()))
}

/// The chat Update-ChatOverlayText is given: a registry entry's
/// SessionId, Cwd and Status, or a tab's (no Status).
#[derive(Clone, Copy, Debug)]
pub struct Open<'a> {
    pub sid: &'a str,
    pub cwd: &'a str,
    pub status: Option<&'a str>,
}

/// `[string](([IO.File]::ReadAllText($side, UTF8) | ConvertFrom-Json).customTitle)`:
/// None where the read fails, so the old value stays. A sidecar that is
/// empty, white space or no JSON gives '' in both editions (the vectors):
/// the parse error does not reach the catch, and `[string]$null` is set.
fn read_sidecar(side: &Path, env: &Env) -> Option<String> {
    let bytes = std::fs::read(side).ok()?;
    let (text, _) = chatq_core::utf8::read_text(&bytes, env.fl);
    let Some(mut o) = Rec::parse(text.as_bytes(), env.fl, env.zone) else {
        return Some(String::new());
    };
    let v = o.v.clone();
    Some(match member(&v, "customTitle") {
        None | Some((_, Value::Null)) => String::new(),
        Some((k, x)) => o.text_at(&step(k), x),
    })
}

fn truthy_str(s: &Option<String>) -> bool {
    s.as_deref().is_some_and(|x| !x.is_empty())
}

/// Update-ChatOverlayText for one chat. Err is the message of a read that
/// failed; the cycle says it as `transcript: <msg>`.
pub fn update_text(
    st: &mut TextState,
    claude_home: &Path,
    s: &Open,
    wall_now: NaiveDateTime,
    env: &Env,
) -> Result<(), String> {
    let sid = s.sid;
    if !st.text.contains_key(sid) {
        st.text.insert(sid, Default::default());
    }
    let Some(e) = st.text.get_mut(sid) else {
        return Ok(());
    };
    if !e.path.as_ref().is_some_and(|p| p.exists()) {
        let every = if s
            .status
            .is_some_and(|x| ieq(x, "busy") || ieq(x, "waiting"))
        {
            2
        } else {
            30
        };
        if let Some(miss) = st.missing.get(sid)
            && wall_now - *miss < Duration::seconds(every)
        {
            return Ok(());
        }
        e.path = find_transcript_in(claude_home, s.cwd, sid, env.fl);
        e.len = -1;
        if e.path.is_none() {
            st.missing.insert(sid, wall_now);
            return Ok(());
        }
        st.missing.remove(sid);
    }
    let Some(path) = e.path.clone() else {
        return Ok(());
    };
    // FileInfo: its length and write time as they were before the read
    let md = match std::fs::metadata(&path) {
        Ok(m) if m.is_file() => m,
        _ => return Ok(()),
    };
    let flen = md.len() as i64;
    if flen == e.len {
        return Ok(());
    }
    let mtime = md.modified().ok().map(DateTime::<Utc>::from);
    let from = if e.len > 0 && flen > e.len {
        (e.line_end as i64).max(flen - GROWN_BACK)
    } else {
        e.prompt = None;
        e.prompt_kind = None;
        e.last = None;
        e.command_at = None;
        e.pending = None;
        e.ai_title = None;
        e.custom_title = None;
        e.first = None;
        e.typed_at = None;
        e.mode = None;
        e.active_at = None;
        0
    };
    let r = find_tail_records(&path, from as u64, SCAN_BUDGET, e.mode.is_none(), env)
        .map_err(|x| x.to_string())?;
    if r.mode.is_some() {
        e.mode = r.mode.clone();
    }
    if let Some(t) = tail::typed_at(&r)
        && e.typed_at.is_none_or(|was| was == 0 || t > was)
    {
        e.typed_at = Some(t);
    }
    if truthy_str(&r.custom_title) {
        e.custom_title = r.custom_title.clone();
    }
    if truthy_str(&r.ai_title) {
        e.ai_title = r.ai_title.clone();
    }
    let nz = |v: Option<i64>| v.filter(|&x| x != 0);
    let typed = matches!((nz(r.user_at), nz(e.command_at)), (Some(u), Some(c)) if u > c);
    let same_last = match (&r.last, &e.last) {
        (None, None) => true,
        (Some(a), Some(b)) => ieq(a, b),
        _ => false,
    };
    let keep = e.prompt_kind == Some(PromptKind::Command)
        && r.prompt_kind == Some(PromptKind::Last)
        && !r.after
        && same_last
        && !typed;
    if truthy_str(&r.prompt) && !keep {
        e.prompt = r.prompt.clone();
        e.prompt_kind = r.prompt_kind;
        e.command_at = r.command_at;
    }
    if truthy_str(&r.last) {
        e.last = r.last.clone();
    }
    if nz(r.pending).is_some() || r.settled {
        e.pending = r.pending;
    }
    if nz(r.active_at).is_some() {
        e.active_at = r.active_at;
    }
    e.len = r.length as i64;
    e.line_end = r.line_end;
    e.mtime = mtime;
    if let Some(dir) = path.parent() {
        let side = PathBuf::from(join(
            &join(&dir.to_string_lossy(), sid),
            "custom-title.json",
        ));
        if side.exists()
            && let Some(t) = read_sidecar(&side, env)
        {
            e.sidecar = Some(t);
        }
    }
    if !truthy_str(&e.custom_title)
        && !truthy_str(&e.sidecar)
        && !truthy_str(&e.ai_title)
        && !truthy_str(&e.first)
        && let Some(t) = first_prompt_in(&path, env.fl, env.zone)
    {
        e.first = Some(t);
    }
    Ok(())
}

/// The pass's text errors: the last from the registry's chats and the
/// last from the tabs', which the cycle puts around `open tabs:`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextErrors {
    pub sessions: Option<String>,
    pub tabs: Option<String>,
}

/// `[double]$_.UpdatedAt` where it is truthy, else 0.
fn updated_key(e: &Entry) -> f64 {
    match &e.updated_at {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0.0),
        Some(Value::Bool(true)) => 1.0,
        _ => 0.0,
    }
}

/// The cycle's text part, given `$live`: sorted into `$order` (the ones
/// at work first, then UpdatedAt newest first; first entry per session
/// wins), then the tabs not already open, each past the slice only if
/// never read; then `$Ctx.Text` pruned to the chats opened (Missing never
/// is). Returns the opened sids and the errors.
pub fn refresh_texts(
    st: &mut TextState,
    order: &[Entry],
    tabs: &[OpenTab],
    pass: &Pass,
    env: &Env,
) -> (CiSet, TextErrors) {
    let (reads, open) = plan_texts(st, order, tabs, pass.past_slice());
    let mut errs = TextErrors::default();
    for (o, tab) in reads {
        if let Err(m) = update_text(st, &env.claude_home, &o, pass.wall, env) {
            let e = Some(format!("transcript: {m}"));
            if tab {
                errs.tabs = e
            } else {
                errs.sessions = e
            }
        }
    }
    prune_texts(st, &open);
    (open, errs)
}

/// [refresh_texts]'s reads in order, each with whether it is a tab's, and
/// the sids opened: the plan alone, without reading (overlay-text vectors).
pub fn plan_texts<'a>(
    st: &TextState,
    order: &'a [Entry],
    tabs: &'a [OpenTab],
    past_slice: bool,
) -> (Vec<(Open<'a>, bool)>, CiSet) {
    let mut sorted: Vec<&Entry> = order.iter().collect();
    let busy = |e: &Entry| !(ieq(&e.status, "waiting") || ieq(&e.status, "busy")) as u8;
    sorted.sort_by(|a, b| {
        busy(a).cmp(&busy(b)).then(
            updated_key(b)
                .partial_cmp(&updated_key(a))
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    let mut open = CiSet::new();
    let mut reads = Vec::new();
    let opens = sorted
        .into_iter()
        .map(|e| (&e.session_id, &e.cwd, Some(e.status.as_str()), false))
        // a Codex or Antigravity job's watch tab has no Claude transcript to
        // look for, nor to report missing, nor to keep
        .chain(
            tabs.iter()
                .filter(|t| Cli::of(&t.provider) == Cli::Claude)
                .map(|t| (&t.session_id, &t.cwd, None, true)),
        );
    for (sid, cwd, status, tab) in opens {
        if open.contains_key(sid) {
            continue;
        }
        open.insert(sid.clone(), ());
        // past the slice, only a chat never read yet
        if past_slice && st.text.contains_key(sid) {
            continue;
        }
        reads.push((Open { sid, cwd, status }, tab));
    }
    (reads, open)
}

/// `$Ctx.Text` kept to the chats `open`; `$Ctx.Missing` never pruned.
pub fn prune_texts(st: &mut TextState, open: &CiSet) {
    st.text.retain(|k, _| open.contains_key(k));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::TextEntry;
    use chatq_core::culture::Culture;

    fn env(home: &Path) -> Env {
        Env {
            fl: Flavour::Desktop,
            zone: Zone::Fixed(chrono::FixedOffset::east_opt(9 * 3600).unwrap()),
            culture: Culture::invariant(),
            claude_home: home.to_path_buf(),
            codex_home: home.to_path_buf(),
            copilot_home: PathBuf::new(),
            user_home: home.to_path_buf(),
        }
    }

    fn entry(sid: &str, status: &str, at: i64) -> Entry {
        Entry {
            session_id: sid.into(),
            status: status.into(),
            updated_at: Some(Value::from(at)),
            ..Entry::default()
        }
    }

    #[test]
    fn the_slice_reads_only_chats_never_read_and_the_prune_keeps_missing() {
        // beside the test binary, under the target dir (CARGO_TARGET_TMPDIR
        // is set for integration tests only)
        let exe = std::env::current_exe().unwrap();
        let home = exe.parent().unwrap().join("tmp").join("text-refresh");
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        let env = env(&home);
        let mut st = TextState::default();
        st.text.insert("old", TextEntry::default());
        st.text.insert("A", TextEntry::default());
        let mut pass = Pass::start(Utc::now(), env.zone);
        pass.fixed_elapsed = Some(400);
        let live = [
            entry("a", "idle", 5),
            entry("b", "busy", 1),
            entry("a", "busy", 0),
        ];
        let tabs = [OpenTab {
            session_id: "c".into(),
            ..OpenTab::default()
        }];
        let (open, errs) = refresh_texts(&mut st, &live, &tabs, &pass, &env);
        assert_eq!(open.keys().collect::<Vec<_>>(), ["b", "a", "c"]);
        assert_eq!(errs, TextErrors::default());
        // past the slice: "A" was read before, so not again; b and c were
        // looked for, found nothing, and are missing
        assert_eq!(st.text.keys().collect::<Vec<_>>(), ["A", "b", "c"]);
        assert!(st.missing.contains_key("b") && st.missing.contains_key("c"));
        assert!(!st.missing.contains_key("a"));
    }
}
