//! What [New-ChatqJob](src/commands.ps1) is given for the chat an auto
//! continue is queued for: the index's row ([Get-ChatqRowById](src/commands.ps1)
//! over [Get-ChatIndex](src/core.ps1), else the claude `Describe` of
//! [src/providers.ps1] of the transcript) and [Get-ChatqJobInfo](src/commands.ps1)
//! of a claude chat. The overlay collector's `jobrow` calls it, and keeps the
//! Codex chat's info, the restart prompt and `continue_chats`, which no auto
//! continue reaches.

use super::Env;
use super::read::{
    json_lines_back_in, json_lines_in, read_claude_prompt_in, sidecar_raw, wide_bom_text,
};
use crate::agysums;
use crate::copilot;
use crate::jobstore::{Info, NewRow};
use crate::json::ieq;
use crate::live::index::{index_rows, last_stamp, read_tail};
use crate::live::tail::{get_string, open_read, read_chunk_in};
use crate::live::transcript::{find_transcript_in, slug_in};
use crate::paths::Paths;
use crate::runpre::agy_store;
use crate::time::{Flavour, Instant, parse_stamp_in};
use crate::title::format_title;
use crate::transcript::{CWD, get_json_string, lf_fwd, like_has, unescape_json};
use regex::Regex;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// `$script:ChatPreview`: titles are taken from this many prompts.
const PREVIEW: usize = 3;
/// Read-ChatChunk's default `-Size`.
const CHUNK: u64 = 524_288;

/// The model of a Claude turn. Claude's own error turns carry `<synthetic>`,
/// which is no match.
static MODEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""message":\{"model":"(claude-[^"]+)""#).expect("model regex"));
// ---------------------------------------------------------------- the row

/// [Get-ChatqRowById](src/commands.ps1): the index's row for a chat known by
/// its id (`provider` empty for any), else a Claude chat described from its
/// transcript: `path`, or found by `cwd` and id. A hidden chat is none.
/// A Claude row whose file is gone is described from the transcript too:
/// Claude Code moves a chat's transcript when its project folder is renamed,
/// and the index keeps the old path until it is synced again. Only when no
/// transcript is found is that row returned, for its caller to say so. An
/// Antigravity chat the index does not hold is described from `path` alone
/// ([describe_agy]), a Copilot CLI one likewise ([describe_copilot]).
pub fn row_by_id(
    p: &Paths,
    env: &Env,
    id: &str,
    provider: &str,
    path: &str,
    cwd: &str,
) -> Option<NewRow> {
    if id.is_empty() {
        return None;
    }
    let mut stale = None;
    for r in index_rows(p, env.fl) {
        if !r.id.is_empty() && ieq(&r.id, id) && (provider.is_empty() || ieq(&r.provider, provider))
        {
            if r.hidden {
                return None;
            }
            let gone =
                ieq(&r.provider, "claude") && (r.path.is_empty() || !Path::new(&r.path).exists());
            let row = NewRow {
                when: parse_stamp_in(&r.when, env.fl, env.zone),
                provider: r.provider,
                id: r.id,
                title: r.title,
                titled: r.titled,
                group: r.group,
                path: r.path,
            };
            if !gone {
                return Some(row);
            }
            stale = Some(row);
            break;
        }
    }
    if ieq(provider, "antigravity") {
        return describe_agy(p, path, id, env.fl);
    }
    if ieq(provider, "copilotcli") {
        return describe_copilot(path, id, env.fl);
    }
    if !provider.is_empty() && !ieq(provider, "claude") {
        return None;
    }
    let found = if !path.is_empty() && Path::new(path).exists() {
        PathBuf::from(path)
    } else {
        match find_transcript_in(&env.claude_home, cwd, id, env.fl) {
            Some(f) => f,
            None => return stale,
        }
    };
    describe_claude(&found, env).or(stale)
}

/// The copilotcli provider's `Describe` ([src/providers.ps1]) of the
/// events.jsonl at `path`, when its folder is the chat `id`'s: the name
/// workspace.yaml has, else the first prompt. None where nothing was typed.
fn describe_copilot(path: &str, id: &str, fl: Flavour) -> Option<NewRow> {
    let file = Path::new(path);
    let folder = file.parent()?.file_name()?.to_string_lossy().into_owned();
    if !ieq(&folder, id) {
        return None;
    }
    let md = std::fs::metadata(file).ok().filter(|m| m.is_file())?;
    let first = copilot::first_prompt(file, fl)?;
    let w = copilot::workspace(file);
    let named = w.get("name").filter(|n| !n.is_empty());
    let titled = match named {
        None => "first message",
        Some(_) if w.get("user_named").is_some_and(|v| v == "true") => "renamed",
        Some(_) => "auto",
    };
    let group = w
        .get("cwd")
        .and_then(|c| c.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next())
        .filter(|l| !l.is_empty())
        .unwrap_or("copilotcli")
        .to_string();
    let mtime = Instant::from(md.modified().ok()?);
    let when = read_chunk_in(file, CHUNK, fl)
        .and_then(|c| last_stamp(if c.split { &c.tail } else { &c.head }, fl))
        .map_or(mtime, |t| t.min(mtime));
    Some(NewRow {
        provider: "copilotcli".into(),
        id: folder,
        title: format_title(named.map_or(first.as_str(), String::as_str), 60),
        titled: titled.into(),
        group,
        path: path.to_string(),
        when: Some(when),
    })
}

/// The antigravity provider's `Describe` ([src/providers.ps1]) of the
/// transcript at `path`, when it is the chat `id`'s: its title and time are
/// agy's own ([agysums::summary]). None where agy names the chat killed, and
/// where only the transcript's prompts could title or date it, which
/// PowerShell reads.
fn describe_agy(p: &Paths, path: &str, id: &str, fl: Flavour) -> Option<NewRow> {
    let store = agy_store(path).filter(|s| ieq(&s.id, id))?;
    if !Path::new(path).is_file() {
        return None;
    }
    let sum = agysums::summary(Path::new(&p.data), Path::new(&store.home), id, fl)?;
    if sum.killed || sum.title.is_empty() {
        return None;
    }
    let group = match sum.cwd.as_deref() {
        // a drive's root has no leaf to split off alike everywhere
        Some(c) => c
            .trim_end_matches(['\\', '/'])
            .rsplit(['\\', '/'])
            .next()
            .filter(|l| !l.is_empty() && !l.contains(':'))?
            .to_string(),
        None => "antigravity".to_string(),
    };
    Some(NewRow {
        provider: "antigravity".into(),
        id: store.id,
        title: format_title(&sum.title, 60),
        titled: "auto".into(),
        group,
        path: path.to_string(),
        when: Some(sum.modified?),
    })
}

/// The claude provider's `Describe` ([src/providers.ps1]) of the transcript
/// at `path`, as the row [Get-ChatqRowById] makes of it. None for a file
/// that will not read and for a hidden (sidechain) chat. The title is read
/// here, with its source.
pub fn describe_claude(path: &Path, env: &Env) -> Option<NewRow> {
    const MARK: &str = "\"type\":\"user\"";
    let (fl, zone) = (env.fl, env.zone);
    let md = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let base = path.file_stem()?.to_string_lossy().into_owned();
    let chunk = read_chunk_in(path, CHUNK, fl)?;
    let mut split = chunk.split;
    let mut head_text = chunk.head;
    let mut tail_text = chunk.tail;
    let mut tail = if split {
        tail_text.clone()
    } else {
        head_text.clone()
    };
    let mut head = head_text.clone();
    let scan = PREVIEW * 4;
    let mut first: Option<String> = None;
    for pass in 1..=2 {
        let prompts = |lines: Vec<String>| -> Vec<String> {
            lines
                .iter()
                .filter_map(|l| read_claude_prompt_in(l, fl, zone))
                .collect()
        };
        let heads = prompts(json_lines_in(&head, MARK, scan, fl));
        let tails = prompts(json_lines_back_in(&tail, MARK, scan, fl));
        first = heads.into_iter().next();
        if !split || (first.is_some() && !tails.is_empty()) {
            break;
        }
        if pass == 1 {
            let mut bytes = Vec::new();
            open_read(path).ok()?.read_to_end(&mut bytes).ok()?;
            if let Some(t) = wide_bom_text(&bytes, fl) {
                head = t;
            } else {
                if bytes.starts_with(b"\xEF\xBB\xBF") {
                    bytes.drain(..3);
                }
                head = get_string(&bytes, fl);
            }
            tail = head.clone();
            head_text = head.clone();
            tail_text = String::new();
            split = false;
        }
    }
    // subagent transcripts are flagged on line 1
    let line1 = match lf_fwd(&head_text, 0) {
        Some(i) => &head_text[..i],
        None => &head_text,
    };
    if like_has(line1, "\"isSidechain\":true", fl) {
        return None;
    }
    let mut title = String::new();
    let mut source = "first message";
    for (key, how) in [("customTitle", "renamed"), ("aiTitle", "auto")] {
        for t in [&tail_text, &head_text] {
            if title.is_empty() {
                title = get_json_string(t, key).unwrap_or_default();
                if !title.is_empty() {
                    source = how;
                }
            }
        }
    }
    if !title.is_empty() {
        title = unescape_json(&title, fl);
    }
    if title.is_empty()
        && let Some((s, true)) = sidecar_raw(path, &base, env)
    {
        title = s;
        source = "renamed";
    }
    if title.is_empty() {
        title = first.unwrap_or_default();
    }
    let mtime = Instant::from(md.modified().ok()?);
    // when it last did anything: the last stamp at the tail, else the head,
    // never later than the file's write time; the write time itself else
    let when = [&tail_text, &head_text]
        .into_iter()
        .find_map(|t| last_stamp(t, fl))
        .map_or(mtime, |t| t.min(mtime));
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    Some(NewRow {
        provider: "claude".into(),
        id: base,
        title: format_title(&title, 60),
        titled: source.into(),
        group: path
            .parent()?
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        path: full.to_string_lossy().into_owned(),
        when: Some(when),
    })
}

// ---------------------------------------------------------------- the info

/// [Find-ChatqTailString](src/queue.ps1): the last value of a JSON string
/// key, looked for back from the end in growing windows.
fn find_tail_string(path: &Path, key: &str, fl: Flavour) -> Option<String> {
    let len = std::fs::metadata(path).map_or(0, |m| m.len());
    for size in [65_536u64, 1_048_576, 8_388_608, 67_108_864] {
        if let Some(v) = read_tail(path, size, fl).and_then(|t| get_json_string(&t, key))
            && !v.is_empty()
        {
            return Some(v);
        }
        if size >= len {
            break;
        }
    }
    None
}

/// [Find-ChatqTailMatch](src/queue.ps1): the last match of `re`'s first
/// group, looked for back from the end in growing windows.
pub(crate) fn find_tail_match(path: &Path, re: &Regex, fl: Flavour) -> Option<String> {
    let len = std::fs::metadata(path).map_or(0, |m| m.len());
    for size in [262_144u64, 4_194_304, 67_108_864] {
        if let Some(t) = read_tail(path, size, fl)
            && let Some(m) = re.captures_iter(&t).last()
        {
            return Some(m[1].to_string());
        }
        if size >= len {
            break;
        }
    }
    None
}

/// The folder a chat ran in, from the transcript's ends: of the `cwd`s
/// named, `d:\` and `D:\` both turn up for one folder, the first whose slug
/// is the project's folder name and that exists, else the first that
/// exists.
fn chat_cwd(path: &Path, group: &str, fl: Flavour) -> Option<String> {
    let c = read_chunk_in(path, 262_144, fl)?;
    let text = format!("{}\n{}", c.head, c.tail);
    let mut seen: Vec<String> = Vec::new();
    for m in CWD.captures_iter(&text) {
        let v = unescape_json(&m[1], fl);
        // Select-Object -Unique keeps case
        if !v.is_empty() && !seen.contains(&v) {
            seen.push(v);
        }
    }
    seen.iter()
        .find(|c| ieq(&slug_in(c, fl), group) && Path::new(c.as_str()).exists())
        .or_else(|| seen.iter().find(|c| Path::new(c.as_str()).exists()))
        .cloned()
}

/// [Get-ChatqJobInfo](src/commands.ps1) of a Claude chat: where it ran and
/// in which mode (`default` where it has none), and the model it last ran
/// on. Err is the PowerShell's `Error`, which its callers throw or show:
/// the transcript is gone, or no folder it names exists any more. A Codex
/// chat's is [codex_info](crate::codexinfo::codex_info)'s;
/// [chat_info](crate::codexinfo::chat_info) picks.
pub fn job_info(row: &NewRow, env: &Env) -> Result<Info, String> {
    let fl = env.fl;
    let path = Path::new(&row.path);
    if row.path.is_empty() || !path.exists() {
        return Err("that chat's transcript is gone".into());
    }
    let cwd = chat_cwd(path, &row.group, fl);
    let mode = find_tail_string(path, "permissionMode", fl);
    let model = find_tail_match(path, &MODEL, fl);
    let Some(cwd) = cwd else {
        return Err(
            "can't tell which folder this chat ran in - its recorded folder no longer exists"
                .into(),
        );
    };
    Ok(Info {
        cwd,
        mode: Some(mode.unwrap_or_else(|| "default".into())),
        model,
        ..Info::default()
    })
}
