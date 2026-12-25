//! Deferred: DEFERRED.md "The transcript readers' copies kept apart"
//!
//! Recent chats: ports [Update-ChatOverlayRecent](src/overlay-data.ps1),
//! its listing, [Read-ChatOverlayRecentItem](src/overlay-data.ps1),
//! [Test-ChatOverlayNetworkPath](src/overlay-data.ps1),
//! [Test-ChatOverlayFolder](src/overlay-data.ps1),
//! [Split-ChatOverlayRecent](src/overlay-data.ps1) and the cycle's stateText
//! loop ([Get-ChatAge](src/core.ps1)). Pinned by
//! native/vectors/overlay-recent.json (tests/vectors/overlay-recent.ps1).
//!
//! The transcript readers the item needs (the head chunk, the tail block's
//! ActiveAt and titles, the first prompt) are ported here, private, in the
//! narrow form Recent calls them: one 64 KB head, one 256 KB tail block. They
//! differ from the text area's tail.rs ones (the `-like` without an edition,
//! the noise test, the prompt's dates), which overlay-recent.json pins as
//! they are, so they stay apart. The helpers both read the same way (the
//! ticks, the sort, the sidecar title, the cwd) are the one copy in
//! chatq-core, re-exported below under their own names.

use crate::types::{CiMap, CiSet, Env, Pass, RecentRow, Seams};
use chatq_core::json::{self, ieq, to_ps_string, truthy};
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::title::format_title;
use chatq_core::utf8::{Decoder, Encoding};
use chrono::{Duration, NaiveDateTime};
use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// `$script:ChatOverlayFolderTtlSeconds`: a folder asked once in this long.
pub const FOLDER_TTL_S: i64 = 180;
/// What `$Ctx.RecentPool` builds whatever overlay.recent says.
pub const POOL: i32 = 20;
/// `Format-ChatTitle ... 80`
const TITLE_WIDTH: usize = 80;
/// Read-ChatChunk's -Size, as Read-ChatOverlayRecentItem asks it
const HEAD: u64 = 65536;
/// Find-ChatTailRecords' -Budget, as Read-ChatOverlayRecentItem asks it
const TAIL: u64 = 262144;

/// The settings the recent list reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RecentCfg {
    /// `[int]$Ctx.Config.recent`: how many rows show
    pub count: i32,
    /// `$Ctx.RecentPool`: build [POOL] whatever `count` is, the rest past it
    /// in `more` (every Windows host's)
    pub pool: bool,
    /// `$Ctx.RecentWhole`: no slice (chatoverlay -Print's; the shadow's)
    pub whole: bool,
}

/// One transcript as the listing's FileInfo holds it: Length and
/// LastWriteTimeUtc as the enumeration found them, never stat'ed again.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed {
    /// `FullName`
    pub path: PathBuf,
    /// `BaseName`: the session id, its case kept
    pub sid: String,
    /// `Length`
    pub len: u64,
    /// `LastWriteTimeUtc.Ticks`
    pub ticks: i64,
}

/// What Read-ChatOverlayRecentItem makes of one transcript.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    /// `Id`: the BaseName
    pub id: String,
    /// `Cwd`: the head's first cwd, unescaped
    pub cwd: String,
    /// `Title`: a rename, the sidecar's, Claude's own, the first prompt, or None
    pub title: Option<String>,
    /// `ConvertTo-ChatOverlayMs $Mtime`: LastWriteTime through the local wall clock
    pub mtime_ms: i64,
    /// `ActiveAt`: the tail block's last timestamp, epoch ms
    pub active_at: Option<i64>,
}

/// One `$Ctx.RecentCache` entry: the signature `"len|ticks"` it was read at
/// and what it gave (None is cached too).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecentItem {
    pub len: u64,
    pub ticks: i64,
    pub item: Option<Item>,
}

/// One `$Ctx.Folders` entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Folder {
    /// `There`
    pub there: bool,
    /// `At`: the pass's `$now` it was asked at
    pub at: NaiveDateTime,
}

/// `$Ctx.Recent`, `$Ctx.RecentMore` and their caches. A None time is
/// `[datetime]::MinValue`.
#[derive(Clone, Debug, Default)]
pub struct RecentState {
    /// `Recent`
    pub recent: Vec<RecentRow>,
    /// `RecentMore`
    pub more: Vec<RecentRow>,
    /// `RecentCache`, by FullName
    pub items: CiMap<RecentItem>,
    /// `RecentAt`: the last build; None after a slice cut
    pub at: Option<NaiveDateTime>,
    /// `Folders`, by cwd
    pub folders: CiMap<Folder>,
    /// `RecentSig`: `"$want|<sorted skip ids>"`
    pub sig: Option<String>,
    /// `RecentFiles`: the listing, newest first
    pub files: Option<Vec<Listed>>,
    /// `RecentListAt`
    pub list_at: Option<NaiveDateTime>,
    /// `$script:ChatOverlayRecentReads`
    pub reads: u64,
    /// `$script:ChatOverlayRecentLists`
    pub lists: u64,
}

// ---------------------------------------------------------------- listing

/// The listing in [Update-ChatOverlayRecent](src/overlay-data.ps1): every
/// `<36 hex-or-dash>.jsonl` straight under `<claudeHome>/projects/*/`,
/// newest first by `[Array]::Sort` of `-LastWriteTimeUtc.Ticks` (as `fl`'s
/// .NET sorts, so ties come out as it leaves them: [ps_sort]). A folder that
/// cannot be listed is none.
pub fn list_transcripts(claude_home: &Path, fl: Flavour) -> Vec<Listed> {
    let root = claude_home.join("projects");
    let mut all = Vec::new();
    let Ok(dirs) = std::fs::read_dir(&root) else {
        return all;
    };
    for d in dirs.flatten() {
        // EnumerateDirectories: junctions and directory links too
        let Ok(ft) = d.file_type() else { continue };
        if !(ft.is_dir() || (ft.is_symlink() && d.path().is_dir())) {
            continue;
        }
        let Ok(files) = std::fs::read_dir(d.path()) else {
            continue;
        };
        for f in files.flatten() {
            let Ok(ft) = f.file_type() else { continue };
            if ft.is_dir() || (ft.is_symlink() && is_dir_link(&ft)) {
                continue;
            }
            let name = f.file_name().to_string_lossy().into_owned();
            if !is_transcript_name(&name) {
                continue;
            }
            // the enumeration's own data: a link's length is the link's
            let Ok(md) = f.metadata() else { continue };
            all.push(Listed {
                path: f.path(),
                sid: name[..36].to_string(),
                len: md.len(),
                ticks: md.modified().map(ticks_of).unwrap_or(0),
            });
        }
    }
    let mut keyed: Vec<(i64, Listed)> = all.into_iter().map(|l| (-l.ticks, l)).collect();
    if keyed.len() > 1 {
        ps_sort(&mut keyed, fl, &|a, b| a.0.cmp(&b.0));
    }
    keyed.into_iter().map(|(_, l)| l).collect()
}

#[cfg(windows)]
fn is_dir_link(ft: &std::fs::FileType) -> bool {
    use std::os::windows::fs::FileTypeExt;
    ft.is_symlink_dir()
}

#[cfg(not(windows))]
fn is_dir_link(_ft: &std::fs::FileType) -> bool {
    false
}

// `*.jsonl` of a transcript's name, a file time as DateTime ticks and back:
// the one copy is in chatq-core
pub(crate) use chatq_core::autoscan::read::{instant_of_ticks, is_transcript_name, ticks_of};

/// `[DateTimeOffset]::new($local).ToUnixTimeMilliseconds()` of an instant
/// made local by ToLocalTime / LocalDateTime: the instant itself, since such
/// a DateTime keeps its repeated hour's daylight flag (the fall-back vector).
fn local_ms(t: Instant, _zone: Zone) -> i64 {
    t.timestamp_millis()
}

// ---------------------------------------------------------------- the item

/// [Read-ChatOverlayRecentItem](src/overlay-data.ps1): None for a side
/// transcript, an empty one (64 KB or less, by the listing's length, with no
/// user or assistant record), one that names no cwd, or one that cannot be
/// opened, or one a /clear started that has no real prompt yet.
pub fn read_item(l: &Listed, env: &Env) -> Option<Item> {
    let fl = env.fl;
    let head = read_head(&l.path, fl)?;
    if head.is_empty() {
        return None;
    }
    // `$c.Head.IndexOf("`n")`: a culture search, which pwsh 7's ICU never
    // matches inside a CRLF
    let first = match nl_from(&head, 0, fl) {
        Some(i) => &head[..i],
        None => &head[..],
    };
    if like_has(first, "\"isSidechain\":true") {
        return None;
    }
    if l.len <= HEAD
        && !like_has(&head, "\"type\":\"user\"")
        && !like_has(&head, "\"type\":\"assistant\"")
    {
        return None;
    }
    let cwd = first_cwd(&head, fl)?;
    let tail = tail_fields(&l.path, env);
    let mut title = tail.custom_title;
    if !is_set(&title) {
        title = sidecar_title(&l.path, &l.sid, env).or(title);
    }
    if !is_set(&title) {
        title = tail.ai_title.or(title);
    }
    if !is_set(&title) {
        let mut cleared = false;
        for line in json_lines(&head, "\"type\":\"user\"", 4, fl) {
            if let Some(t) = claude_prompt(line, env) {
                title = Some(t);
                break;
            }
            cleared = cleared || like_has(line, "<command-name>/clear</command-name>");
        }
        // The session Claude Code's own /clear starts holds only the command
        // and its noise until the user types: no chat yet, so not listed. Only
        // /clear, the one command Claude Code itself opens a session with; once
        // a real prompt follows it is a title and the chat is listed.
        if !is_set(&title) && cleared {
            return None;
        }
    }
    let mtime_ms = instant_of_ticks(l.ticks).map_or(0, |t| local_ms(t, env.zone));
    Some(Item {
        id: l.sid.clone(),
        cwd,
        title,
        mtime_ms,
        active_at: tail.active_at,
    })
}

fn is_set(t: &Option<String>) -> bool {
    t.as_deref().is_some_and(|s| !s.is_empty())
}

/// Read-ChatChunk's Head at -Size 64 KB: the whole file when its fresh
/// length is 128 KB or less, else the first 64 KB; `UTF8.GetString`.
fn read_head(path: &Path, fl: Flavour) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let want = if len <= 2 * HEAD { len } else { HEAD } as usize;
    let mut buf = vec![0u8; want];
    let mut got = 0;
    while got < want {
        match f.read(&mut buf[got..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => got += n,
        }
    }
    Some(get_string(&buf, fl))
}

/// `[System.Text.Encoding]::UTF8.GetString`: a leading BOM kept as U+FEFF,
/// each bad sequence U+FFFD as that edition's .NET counts them, an
/// unfinished one at the end one U+FFFD.
fn get_string(bytes: &[u8], fl: Flavour) -> String {
    let mut out = String::with_capacity(bytes.len());
    let mut d = Decoder::new(Encoding::Utf8, fl);
    d.decode(bytes, &mut out);
    let cut = matches!(std::str::from_utf8(bytes), Err(e) if e.error_len().is_none());
    if fl == Flavour::Desktop {
        if cut {
            out.push('\u{FFFD}');
        }
    } else {
        d.finish(&mut out);
    }
    out
}

/// What Find-ChatTailRecords at -Budget 256 KB gives Recent.
#[derive(Default)]
struct TailFields {
    active_at: Option<i64>,
    ai_title: Option<String>,
    custom_title: Option<String>,
}

/// [Find-ChatTailRecords](src/overlay-data.ps1) at -Budget 262144: one
/// block of the last 256 KB, the part up to its first LF dropped unless it
/// starts the file, nothing at all when it holds no LF.
fn tail_fields(path: &Path, env: &Env) -> TailFields {
    let mut out = TailFields::default();
    let Ok(mut f) = File::open(path) else {
        return out;
    };
    let Ok(md) = f.metadata() else { return out };
    let len = md.len();
    let n = TAIL.min(len);
    if n == 0 {
        return out;
    }
    let pos = len - n;
    if f.seek(SeekFrom::Start(pos)).is_err() {
        return out;
    }
    let mut buf = vec![0u8; n as usize];
    let mut got = 0;
    while got < buf.len() {
        match f.read(&mut buf[got..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => got += k,
        }
    }
    let start = if pos == 0 {
        0
    } else {
        match buf.iter().position(|&b| b == b'\n') {
            Some(i) => i + 1,
            // the whole block is the middle of one line
            None => return out,
        }
    };
    let text = get_string(&buf[start..], env.fl);
    out.active_at = last_stamp(&text, env.fl).map(|t| local_ms(t, env.zone));
    out.ai_title = record_back(&text, "\"type\":\"ai-title\"", 2, &|l| {
        field(l, "aiTitle", env)
    });
    out.custom_title = record_back(&text, "\"type\":\"custom-title\"", 2, &|l| {
        field(l, "customTitle", env)
    });
    out
}

/// [Find-ChatRecordBack](src/overlay-data.ps1): the newest line holding
/// `marker` (ordinal) that `take` makes a value of, `tries` lines back at most.
fn record_back(
    text: &str,
    marker: &str,
    mut tries: usize,
    take: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let mut i = text.rfind(marker);
    while let Some(at) = i {
        if tries == 0 {
            break;
        }
        tries -= 1;
        let s = text[..at].rfind('\n').map_or(0, |k| k + 1);
        let e = text[at..].find('\n').map_or(text.len(), |k| at + k);
        if let Some(v) = take(&text[s..e]) {
            return Some(v);
        }
        // LastIndexOf(marker, s - 2): a match that ends before the LF at s-1
        i = if s >= 2 {
            text[..s - 1].rfind(marker)
        } else {
            None
        };
    }
    None
}

// `"cwd":"..."` and [Convert-ChatJsonEscaped](src/core.ps1): the one copy is
// in chatq-core
pub(crate) use chatq_core::transcript::{CWD, unescape_json};

// [Get-ChatLastStamp](src/core.ps1) and its DateTimeOffset.TryParse live
// in chatq_core::live::index (the one copy; chatqd uses it too).
pub(crate) use chatq_core::live::index::dto_try_parse;
use chatq_core::live::index::last_stamp;

/// The first of [Get-ChatCwds](src/core.ps1): each `"cwd":"..."` match in
/// order, unescaped by [Convert-ChatJsonEscaped](src/core.ps1), an empty one
/// skipped.
fn first_cwd(head: &str, fl: Flavour) -> Option<String> {
    for c in CWD.captures_iter(head) {
        let v = unescape_json(&c[1], fl);
        if !v.is_empty() {
            return Some(v);
        }
    }
    None
}

/// [Get-ChatJsonLines](src/core.ps1) forward: up to `count` whole lines
/// holding `marker` (ordinal), past the long ones and the tool results,
/// meta lines and reminders. Its line ends are found with the string
/// overloads, a culture search: on pwsh 7 (ICU) an LF of a CRLF never
/// matches, so a CRLF file is one line.
fn json_lines<'a>(text: &'a str, marker: &str, count: usize, fl: Flavour) -> Vec<&'a str> {
    let mut out = Vec::new();
    if text.is_empty() || !text.contains(marker) {
        return out;
    }
    let mut pos = 0;
    while out.len() < count {
        let Some(j) = text[pos..].find(marker).map(|k| k + pos) else {
            break;
        };
        let s = nl_back(text, j, fl).map_or(0, |k| k + 1);
        let e = nl_from(text, j, fl).unwrap_or(text.len());
        let line = &text[s..e];
        let keep = !(line.len() >= 200_000 && line.encode_utf16().count() >= 200_000)
            && !like_has(line, "\"tool_result\"")
            && !like_has(line, "\"isMeta\":true")
            && !like_has(line, "system-reminder");
        if keep {
            out.push(line);
        }
        pos = e + 1;
        if pos >= text.len() {
            break;
        }
    }
    out
}

/// `$Text.IndexOf("`n", $from)`, a culture search, which finds the LF of a
/// CRLF in both editions (the vectors' pwsh 7.6 too; .NET 5's ICU did not).
fn nl_from(text: &str, from: usize, _fl: Flavour) -> Option<usize> {
    text.as_bytes()[from..]
        .iter()
        .position(|&b| b == b'\n')
        .map(|k| k + from)
}

/// `$Text.LastIndexOf("`n", $at)`, the same search backwards.
fn nl_back(text: &str, at: usize, _fl: Flavour) -> Option<usize> {
    let b = text.as_bytes();
    (0..=at.min(b.len().saturating_sub(1)))
        .rev()
        .find(|&k| b[k] == b'\n')
}

/// `$Text -like "*$needle*"` for an ASCII needle: case-blind.
fn like_has(text: &str, needle: &str) -> bool {
    let (t, n) = (text.as_bytes(), needle.as_bytes());
    n.is_empty() || t.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

/// `-replace '\s+', ' '`
fn one_space(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut gap = false;
    for c in t.chars() {
        if c.is_whitespace() {
            gap = true;
        } else {
            if gap {
                out.push(' ');
                gap = false;
            }
            out.push(c);
        }
    }
    if gap {
        out.push(' ');
    }
    out
}

/// [Test-ChatNoise](src/core.ps1)
fn is_noise(t: &str) -> bool {
    t.starts_with('<')
        || t.starts_with("Caveat")
        || like_has(t, "system-reminder")
        || t.len() >= 20 && t.as_bytes()[..20].eq_ignore_ascii_case(b"[Request interrupted")
}

// A line as `$l | ConvertFrom-Json` gives it with its `[datetime]`s, and the
// JSON pointer's member and step: the one copy is in chatq-core
pub(crate) use chatq_core::autoscan::read::PsLine;
pub(crate) use chatq_core::transcript::{member as get_kv, step as ptr_key};

/// Find-ChatTailRecords' `$field`: a line's `$n`, when truthy, as
/// `([string]$o.$n -replace '\s+', ' ').Trim()`; an empty result is none.
fn field(line: &str, name: &str, env: &Env) -> Option<String> {
    let p = PsLine::parse(line, env.fl, env.zone)?;
    let (k, v) = get_kv(&p.v, name)?;
    let ptr = ptr_key(k);
    if p.date(&ptr).is_none() && !truthy(Some(v)) {
        return None;
    }
    let t = one_space(&p.text(&ptr, v)).trim().to_string();
    (!t.is_empty()).then_some(t)
}

/// The rename the panel writes beside the transcript,
/// `<dir>/<id>/custom-title.json`: `[string](... | ConvertFrom-Json).customTitle`,
/// any error none.
fn sidecar_title(path: &Path, sid: &str, env: &Env) -> Option<String> {
    sidecar_raw(path, sid, env).map(|(s, _)| s)
}

/// [sidecar_title], and whether `if ($title)` takes what it read (a `0`, a
/// `false` or an empty list is none).
pub(crate) fn sidecar_raw(path: &Path, sid: &str, env: &Env) -> Option<(String, bool)> {
    chatq_core::autoscan::read::sidecar_raw_in(path, sid, env.fl, env.zone)
}

/// [Read-ClaudePrompt](src/providers.ps1): a typed prompt's text, or None
/// for a tool result, a meta line, a reminder, noise, or a line not a user
/// record.
fn claude_prompt(line: &str, env: &Env) -> Option<String> {
    if like_has(line, "\"tool_result\"")
        || like_has(line, "\"isMeta\":true")
        || like_has(line, "system-reminder")
    {
        return None;
    }
    let p = PsLine::parse(line, env.fl, env.zone)?;
    // `$o.type -ne 'user'`
    let user = match json::get(Some(&p.v), "type") {
        Some(Value::String(s)) => ieq(s, "user"),
        Some(Value::Array(a)) => a.iter().all(|x| json::eq_str(Some(x), "user")),
        Some(Value::Bool(b)) => *b,
        _ => false,
    };
    if !user {
        return None;
    }
    let (mk, msg) = get_kv(&p.v, "message")?;
    let content = get_kv(msg, "content");
    let cptr = content.map(|(k, _)| format!("{}{}", ptr_key(mk), ptr_key(k)));
    let text = match content {
        Some((_, Value::String(s))) if cptr.as_deref().and_then(|c| p.date(c)).is_none() => {
            s.clone()
        }
        Some((_, Value::String(_))) => String::new(),
        c => {
            let items: Vec<&Value> = match c.map(|(_, v)| v) {
                Some(Value::Array(a)) => a.iter().collect(),
                Some(v) => vec![v],
                None => vec![&Value::Null],
            };
            let mut parts: Vec<String> = Vec::new();
            for it in items {
                if !json::eq_str(json::get(Some(it), "type"), "text") {
                    continue;
                }
                match json::get(Some(it), "text") {
                    Some(Value::Array(a)) => parts.extend(a.iter().map(|x| to_ps_string(Some(x)))),
                    t => parts.push(to_ps_string(t)),
                }
            }
            parts.join(" ")
        }
    };
    if text.is_empty() {
        return None;
    }
    let t = text.trim();
    if is_noise(t) {
        return None;
    }
    Some(one_space(t))
}

// ---------------------------------------------------------------- folders

/// [Test-ChatOverlayNetworkPath](src/overlay-data.ps1): a UNC path, or one
/// on a mapped network drive.
pub fn is_network_path(path: &str, seams: &Seams) -> bool {
    let b = path.as_bytes();
    if b.len() >= 2 && matches!(b[0], b'\\' | b'/') && matches!(b[1], b'\\' | b'/') {
        return true;
    }
    if !(b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':') {
        return false;
    }
    let letter = (b[0] as char).to_ascii_uppercase();
    if let Some(seam) = &seams.net_drive {
        return seam(letter);
    }
    if !seams.is_windows {
        return false;
    }
    crate::sys::is_network_drive(letter)
}

/// [Test-ChatOverlayFolder](src/overlay-data.ps1): whether a Recent chat's
/// folder is there; one on another machine is never asked, and is.
pub fn folder_there(path: &str, seams: &Seams) -> bool {
    if path.is_empty() {
        return false;
    }
    if is_network_path(path, seams) {
        return true;
    }
    if let Some(seam) = &seams.folder {
        return seam(path);
    }
    Path::new(path).is_dir()
}

// ---------------------------------------------------------------- the build

/// [Update-ChatOverlayRecent](src/overlay-data.ps1): `skip` are the chats
/// with a row of their own. Some(message) where PowerShell would throw
/// (`header.error = "recent: <message>"`), the lists then left as they were.
pub fn update_recent(
    st: &mut RecentState,
    cfg: RecentCfg,
    claude_home: &Path,
    skip: &CiSet,
    pass: &Pass,
    seams: &Seams,
    env: &Env,
) -> Option<String> {
    let now = pass.wall;
    let n = cfg.count;
    let want = if cfg.pool { POOL } else { n };
    if want <= 0 {
        st.recent.clear();
        st.more.clear();
        st.items.clear();
        st.sig = None;
        st.files = None;
        st.folders.clear();
        return None;
    }
    let mut keys: Vec<&str> = skip.keys().filter(|k| !k.is_empty()).collect();
    keys.sort_by(|a, b| {
        crate::types::fold(a)
            .cmp(&crate::types::fold(b))
            .then(a.cmp(b))
    });
    let sig = format!("{want}|{}", keys.join(","));
    let same = st.sig.as_deref().is_some_and(|s| ieq(s, &sig));
    if same && !older(now, st.at, 60) {
        if cfg.pool {
            let all: Vec<RecentRow> = st.recent.drain(..).chain(st.more.drain(..)).collect();
            (st.recent, st.more) = split_recent(&all, n);
        }
        return None;
    }
    st.sig = Some(sig);
    st.at = Some(now);
    if !same || st.files.is_none() || older(now, st.list_at, 60) {
        st.lists += 1;
        let files = list_transcripts(claude_home, env.fl);
        let seen: CiSet = files
            .iter()
            .map(|f| (f.path.to_string_lossy().into_owned(), ()))
            .collect();
        st.items.retain(|k, _| seen.contains_key(k));
        st.files = Some(files);
        st.list_at = Some(now);
    }
    let started = std::time::Instant::now();
    let sw = || {
        pass.fixed_elapsed
            .unwrap_or_else(|| started.elapsed().as_millis() as i64)
    };
    let slice = if cfg.whole { i64::MAX } else { pass.slice_ms };
    let mut work = 0;
    let mut out: Vec<Item> = Vec::new();
    let files = st.files.clone().unwrap_or_default();
    for f in &files {
        if out.len() >= want as usize {
            break;
        }
        if skip.contains_key(&f.sid) {
            continue;
        }
        let key = f.path.to_string_lossy().into_owned();
        let mut fresh = false;
        let hit = st
            .items
            .get(&key)
            .filter(|h| h.len == f.len && h.ticks == f.ticks)
            .cloned();
        let hit = match hit {
            Some(h) => h,
            None => {
                if work > 0 && sw() > slice {
                    st.at = None;
                    break;
                }
                work += 1;
                fresh = true;
                st.reads += 1;
                let h = RecentItem {
                    len: f.len,
                    ticks: f.ticks,
                    item: read_item(f, env),
                };
                st.items.insert(key, h.clone());
                h
            }
        };
        let Some(item) = hit.item else { continue };
        let known = st.folders.get(&item.cwd).copied();
        let there = match known {
            Some(k) if !older(now, Some(k.at), FOLDER_TTL_S) && k.at <= now => k.there,
            _ => {
                if !fresh && work > 0 && sw() > slice {
                    st.at = None;
                    break;
                }
                work += 1;
                let there = folder_there(&item.cwd, seams);
                st.folders
                    .insert(item.cwd.clone(), Folder { there, at: now });
                there
            }
        };
        if there {
            out.push(item);
        }
    }
    st.folders
        .retain(|_, f| !older(now, Some(f.at), 2 * FOLDER_TTL_S));
    let mut built = Vec::with_capacity(out.len());
    for i in &out {
        match row_of(i, env.fl) {
            Ok(r) => built.push(r),
            Err(e) => return Some(e),
        }
    }
    // Sort-Object { [int64]$_.since } -Descending: List.Sort
    ps_sort(&mut built, env.fl, &|a: &RecentRow, b: &RecentRow| {
        b.since.cmp(&a.since)
    });
    (st.recent, st.more) = split_recent(&built, n);
    None
}

/// `($Now - $At).TotalSeconds -ge $secs`, `$At` None for MinValue.
fn older(now: NaiveDateTime, at: Option<NaiveDateTime>, secs: i64) -> bool {
    match at {
        None => true,
        Some(at) => now - at >= Duration::seconds(secs),
    }
}

/// One built row: `[pscustomobject]@{ key; kind; provider; status; project;
/// title; sessionId; cwd; stateText; since }`.
pub fn row_of(i: &Item, fl: Flavour) -> Result<RecentRow, String> {
    Ok(RecentRow {
        key: format!("recent:{}", i.id),
        project: project_leaf(&i.cwd, fl)?,
        title: format_title(i.title.as_deref().unwrap_or(""), TITLE_WIDTH),
        session_id: i.id.clone(),
        cwd: i.cwd.clone(),
        state_text: String::new(),
        since: match i.active_at {
            Some(a) if a != 0 => a,
            _ => i.mtime_ms,
        },
    })
}

/// A row as the snapshot writes it, its keys in order.
pub fn row_value(r: &RecentRow) -> Value {
    serde_json::json!({
        "key": r.key, "kind": "recent", "provider": "claude", "status": "recent",
        "project": r.project, "title": r.title, "sessionId": r.session_id, "cwd": r.cwd,
        "stateText": r.state_text, "since": r.since,
    })
}

/// `Split-Path ($cwd.TrimEnd('\', '/')) -Leaf`, as the FileSystem provider
/// answers for the shapes a cwd takes: the last name; a drive's root itself
/// (`C:\`, the letter upper-cased as a drive there names it); `..` and `.`
/// taken out of a drive's path; a UNC share's root `''` on 5.1 and the
/// share's name on pwsh 7. An empty path is a binding error, which fails
/// the whole build. Known, left as is: the root of a drive that exists
/// (`D:\`) is `D:\` here, where Split-Path resolves the bare `D:` to the
/// host's current folder on that drive and gives its leaf.
// Deferred: DEFERRED.md "A chat open in a bare root, and the overlay's rows"
pub fn project_leaf(cwd: &str, fl: Flavour) -> Result<String, String> {
    let p = cwd.trim_end_matches(['\\', '/']).replace('/', "\\");
    if p.is_empty() {
        return Err(
            "Cannot bind argument to parameter 'Path' because it is an empty string.".into(),
        );
    }
    let b = p.as_bytes();
    if p.starts_with("\\\\") {
        let segs: Vec<&str> = p.split('\\').filter(|s| !s.is_empty()).collect();
        return Ok(match segs.as_slice() {
            [_, _] if fl == Flavour::Desktop => String::new(),
            [.., last] => (*last).to_string(),
            [] => String::new(),
        });
    }
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        let mut segs: Vec<&str> = Vec::new();
        for s in p[2..].split('\\').filter(|s| !s.is_empty()) {
            match s {
                "." => {}
                ".." => {
                    segs.pop();
                }
                s => segs.push(s),
            }
        }
        return Ok(match segs.last() {
            Some(last) => (*last).to_string(),
            None => format!("{}:\\", (b[0] as char).to_ascii_uppercase()),
        });
    }
    Ok(p.rsplit('\\').next().unwrap_or("").to_string())
}

/// [Split-ChatOverlayRecent](src/overlay-data.ps1): the first `count`, and
/// the rest.
pub fn split_recent(rows: &[RecentRow], count: i32) -> (Vec<RecentRow>, Vec<RecentRow>) {
    let k = (count.max(0) as usize).min(rows.len());
    (rows[..k].to_vec(), rows[k..].to_vec())
}

/// The cycle's loop after the build: every row with a `since` gets
/// `stateText = Get-ChatAge (FromUnixTimeMilliseconds(since).LocalDateTime)`,
/// against `now_ms` - also as local time, as `[datetime]::Now` is.
pub fn age_recent(rows: &mut [RecentRow], now_ms: i64, zone: Zone) {
    let Some(now) = crate::types::wall_of_ms(now_ms, zone) else {
        return;
    };
    for r in rows.iter_mut().filter(|r| r.since != 0) {
        if let Some(when) = crate::types::wall_of_ms(r.since, zone) {
            let s = (now - when).num_milliseconds() as f64 / 1000.0;
            r.state_text = chat_age(s);
        }
    }
}

/// [Get-ChatAge](src/core.ps1) of an age in seconds.
pub fn chat_age(s: f64) -> String {
    let f = |d: f64| (s / d).floor() as i64;
    if s < 60.0 {
        "now".into()
    } else if s < 3600.0 {
        format!("{}m", f(60.0))
    } else if s < 86400.0 {
        format!("{}h", f(3600.0))
    } else if s < 2_592_000.0 {
        format!("{}d", f(86400.0))
    } else if s < 31_536_000.0 {
        format!("{}mo", f(2_592_000.0))
    } else {
        format!("{}y", f(31_536_000.0))
    }
}

// ---------------------------------------------------------------- sorting

// `[Array]::Sort` and `List.Sort` as each edition's .NET runs them: the one
// copy is in chatq-core
pub(crate) use chatq_core::autoscan::read::ps_sort;

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, FixedOffset, Utc};

    #[test]
    fn ages_as_get_chat_age_says_them() {
        assert_eq!(chat_age(-5.0), "now");
        assert_eq!(chat_age(59.9), "now");
        assert_eq!(chat_age(60.0), "1m");
        assert_eq!(chat_age(3599.0), "59m");
        assert_eq!(chat_age(7300.0), "2h");
        assert_eq!(chat_age(86400.0 * 3.0 + 50.0), "3d");
        assert_eq!(chat_age(86400.0 * 65.0), "2mo");
        assert_eq!(chat_age(86400.0 * 400.0), "1y");
    }

    #[test]
    fn an_age_subtracts_local_wall_clock_times() {
        // Pacific's fall back, 2026-11-01 09:00Z: an hour before and after
        // read 01:30 PDT and 01:30 PST, the same wall time
        let at = DateTime::parse_from_rfc3339("2026-11-01T09:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let zone = Zone::Change {
            at,
            before: FixedOffset::west_opt(7 * 3600).unwrap(),
            after: FixedOffset::west_opt(8 * 3600).unwrap(),
        };
        let since = at.timestamp_millis() - 30 * 60_000;
        let mut rows = vec![RecentRow {
            since,
            ..RecentRow::default()
        }];
        age_recent(&mut rows, at.timestamp_millis() + 30 * 60_000, zone);
        assert_eq!(rows[0].state_text, "now");
    }
}
