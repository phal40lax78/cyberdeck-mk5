//! What a transcript's end says, read backwards: [Find-ChatTailRecords](src/overlay-data.ps1)
//! with [Find-ChatRecordBack](src/overlay-data.ps1), [Get-ChatLineStamp](src/overlay-data.ps1),
//! [Test-ChatPromptAfter](src/overlay-data.ps1), [Get-ChatTypedAt](src/overlay-data.ps1),
//! [Get-ChatLastStamp](src/core.ps1), [Get-ChatLastMode](src/core.ps1) and
//! [Read-ClaudeSlashCommand](src/providers.ps1). Moved out of the overlay
//! collector, which re-exports it, so chatqd can tell a chat typed into
//! ([crate::reping]).
//! Indices are byte offsets into a block's decoded text; they order as
//! PowerShell's UTF-16 ones do. Vector: native/vectors/overlay-text.json.

use crate::autoscan::read::{is_noise_in, ne_word, read_claude_prompt_in};
use crate::json::truthy;
use crate::live::tail::{get_string, open_read};
use crate::time::{Flavour, Instant, Zone, parse_stamp_in};
use crate::transcript::{Rec, lf_back, lf_fwd, like_has, member, net_trim, squash, step};
use chrono::FixedOffset;
use serde::Deserialize;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// The first block's size, and the longest line part a block keeps.
const FIRST_BLOCK: usize = 262144;
/// Every block after the first.
const BLOCK: usize = 1048576;

/// Which line a chat's newest prompt came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PromptKind {
    /// a `last-prompt` record
    Last,
    /// a typed `user` line
    User,
    /// a slash command
    Command,
}

impl PromptKind {
    /// As the row's `promptKind` says it.
    pub fn as_str(self) -> &'static str {
        match self {
            PromptKind::Last => "last",
            PromptKind::User => "user",
            PromptKind::Command => "command",
        }
    }
}

/// What [Find-ChatTailRecords](src/overlay-data.ps1) found reading a
/// transcript backwards. Times are epoch ms.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TailRecords {
    /// `Prompt`
    pub prompt: Option<String>,
    /// `PromptKind`
    pub prompt_kind: Option<PromptKind>,
    /// `Last`: the newest last-prompt's text
    pub last: Option<String>,
    /// `After`: a prompt follows the newest command
    pub after: bool,
    /// `UserAt`
    pub user_at: Option<i64>,
    /// `CommandAt`
    pub command_at: Option<i64>,
    /// `Pending`: when what a dequeue took off started
    pub pending: Option<i64>,
    /// `Settled`: something was said after the newest dequeue
    pub settled: bool,
    /// `ActiveAt`: the newest timestamp
    pub active_at: Option<i64>,
    /// `AiTitle`
    pub ai_title: Option<String>,
    /// `CustomTitle`
    pub custom_title: Option<String>,
    /// `Mode`: the newest permissionMode
    pub mode: Option<String>,
    /// `Length`: the stream's length at open
    pub length: u64,
    /// `LineEnd`: just past the first block's last LF
    pub line_end: u64,
    /// `Scanned`: bytes read
    pub scanned: u64,
}

/// `Char.IsWhiteSpace`, and the members of .NET's regex `\s`
/// (`[\f\n\r\t\v\x85\p{Z}]`): the same set, which is Rust's White_Space.
fn net_ws(c: char) -> bool {
    c.is_whitespace()
}

// ---------------------------------------------------------------- readers

/// Read-ClaudeSlashCommand: `/name args` of a command line, or None.
pub fn read_slash_command(line: &str, fl: Flavour) -> Option<String> {
    read_slash_command_in(line, fl, Zone::Local)
}

/// [read_slash_command], with pwsh 7's dates made in `zone`.
pub fn read_slash_command_in(line: &str, fl: Flavour, zone: Zone) -> Option<String> {
    if !like_has(line, "<command-name>/", fl) || like_has(line, "\"isMeta\":true", fl) {
        return None;
    }
    let mut o = Rec::parse(line.as_bytes(), fl, zone)?;
    let v = o.v.clone();
    if ne_word(member(&v, "type").map(|(_, t)| t), "user") {
        return None;
    }
    let (mk, msg) = member(&v, "message")?;
    let (ck, c) = member(msg, "content")?;
    let ptr = format!("{}{}", step(mk), step(ck));
    if !o.is_string_at(&ptr, c) {
        return None;
    }
    let c = c.as_str().unwrap_or_default();
    let name = command_name(c)?;
    let rest = command_args(c).map(|a| net_trim(&squash(a)).to_string());
    match rest {
        Some(r) if !r.is_empty() => Some(format!("{name} {r}")),
        _ => Some(name.to_string()),
    }
}

/// Where `tag` starts in `s`, its ASCII letters in any case (`-match`).
fn find_ci(s: &str, tag: &str, from: usize) -> Option<usize> {
    let b = s.as_bytes();
    let t = tag.as_bytes();
    if b.len() < t.len() {
        return None;
    }
    (from..=b.len() - t.len()).find(|&i| b[i..i + t.len()].eq_ignore_ascii_case(t))
}

/// `<command-name>\s*(/[^<\s]+)\s*</command-name>`, case-blind: group 1.
fn command_name(c: &str) -> Option<&str> {
    let open = "<command-name>";
    let mut from = 0;
    while let Some(i) = find_ci(c, open, from) {
        from = i + 1;
        let rest = &c[i + open.len()..];
        let t = rest.trim_start_matches(net_ws);
        let Some(body) = t.strip_prefix('/') else {
            continue;
        };
        let n = body
            .find(|ch: char| ch == '<' || net_ws(ch))
            .unwrap_or(body.len());
        if n == 0 {
            continue;
        }
        let after = body[n..].trim_start_matches(net_ws);
        if find_ci(after, "</command-name>", 0) == Some(0) {
            let start = c.len() - t.len();
            return Some(&c[start..start + 1 + n]);
        }
    }
    None
}

/// `<command-args>([\s\S]*?)</command-args>`, case-blind: group 1.
fn command_args(c: &str) -> Option<&str> {
    let open = "<command-args>";
    let i = find_ci(c, open, 0)?;
    let s = i + open.len();
    let e = find_ci(c, "</command-args>", s)?;
    Some(&c[s..e])
}

/// The `lastPrompt` take of [find_tail_records].
fn take_last(line: &str, fl: Flavour, zone: Zone) -> Option<String> {
    let mut o = Rec::parse(line.as_bytes(), fl, zone)?;
    let v = o.v.clone();
    let (k, lp) = member(&v, "lastPrompt")?;
    if !truthy(Some(lp)) {
        return None;
    }
    let s = o.text_at(&step(k), lp);
    let t = net_trim(&s);
    if t.is_empty() || is_noise_in(t, fl) {
        return None;
    }
    Some(squash(t))
}

/// The `$field` take: `([string]$o.$n -replace '\s+', ' ').Trim()`.
fn take_field(line: &str, name: &str, fl: Flavour, zone: Zone) -> Option<String> {
    let mut o = Rec::parse(line.as_bytes(), fl, zone)?;
    let v = o.v.clone();
    let (k, x) = member(&v, name)?;
    if !truthy(Some(x)) {
        return None;
    }
    let s = o.text_at(&step(k), x);
    let t = net_trim(&squash(&s)).to_string();
    (!t.is_empty()).then_some(t)
}

/// The `userPrompt` take: no compaction summary.
fn take_user(line: &str, fl: Flavour, zone: Zone) -> Option<String> {
    if like_has(line, "\"isCompactSummary\":true", fl) {
        return None;
    }
    read_claude_prompt_in(line, fl, zone)
}

// ---------------------------------------------------------------- search

/// Find-ChatRecordBack: the newest line holding `marker` that `take` makes
/// a value of, looking at most `tries` lines back: (value, line start).
pub fn record_back(
    text: &str,
    marker: &str,
    tries: usize,
    take: &dyn Fn(&str) -> Option<String>,
) -> Option<(String, usize)> {
    let mut i = text.rfind(marker);
    let mut tries = tries;
    while let Some(at) = i {
        if tries == 0 {
            break;
        }
        tries -= 1;
        let s = text[..at].rfind('\n').map_or(0, |n| n + 1);
        let e = text[at..].find('\n').map_or(text.len(), |n| at + n);
        if let Some(v) = take(&text[s..e]).filter(|v| !v.is_empty()) {
            return Some((v, s));
        }
        // LastIndexOf($Marker, $s - 2): a match that ends by s - 2
        i = if s >= 2 {
            text[..s - 1].rfind(marker)
        } else {
            None
        };
    }
    None
}

/// Test-ChatPromptAfter: a `"type":"user"` line after the one at `at` that
/// `take` accepts.
pub fn prompt_after(text: &str, at: usize, take: &dyn Fn(&str) -> Option<String>) -> bool {
    let mut i = match text[at.min(text.len())..].find('\n') {
        Some(n) => at + n,
        None => return false,
    };
    loop {
        i = match text[i..].find("\"type\":\"user\"") {
            Some(n) => i + n,
            None => return false,
        };
        let s = text[..i].rfind('\n').map_or(0, |n| n + 1);
        let e = text[i..].find('\n').map_or(text.len(), |n| i + n);
        if take(&text[s..e]).is_some_and(|v| !v.is_empty()) {
            return true;
        }
        i = e;
        if i >= text.len() {
            return false;
        }
    }
}

/// `[datetime]::Parse(s, Invariant, RoundtripKind)` (and, for the shapes
/// Claude writes, `DateTimeOffset.TryParse(..., AssumeUniversal)`): a
/// zoneless time is UTC. [crate::time]'s port of Parse is private; 5.1's is
/// reached through [parse_stamp_in] with no `/Date(` (which Parse refuses).
/// Deferred: pwsh 7's Parse differs past these shapes (a `,` fraction, an
/// offset past 14:00), which this reads as 5.1 does.
fn parse_net(s: &str) -> Option<Instant> {
    if s.contains("/Date(") {
        return None;
    }
    parse_stamp_in(s, Flavour::Desktop, Zone::Fixed(FixedOffset::east_opt(0)?))
}

/// `"timestamp":\s*"([^"]+)"` in `line`, case-blind: the first match.
fn first_stamp_ci(line: &str) -> Option<&str> {
    let tag = "\"timestamp\":";
    let mut from = 0;
    while let Some(i) = find_ci(line, tag, from) {
        from = i + 1;
        if let Some(v) = quoted_after(&line[i + tag.len()..], false) {
            return Some(v);
        }
    }
    None
}

/// After a name's colon (or, with `colon`, before it): `\s*"([^"]+)"`.
fn quoted_after(rest: &str, colon: bool) -> Option<&str> {
    let mut t = rest;
    if colon {
        t = t.trim_start_matches(net_ws).strip_prefix(':')?;
    }
    let t = t.trim_start_matches(net_ws).strip_prefix('"')?;
    let n = t.find('"')?;
    (n > 0).then(|| &t[..n])
}

/// Get-ChatLineStamp: the `"timestamp"` of the line holding `at`, through
/// ConvertTo-ChatqDate, as epoch ms.
/// Deferred: DEFERRED.md "The transcript readers' copies kept apart"
pub fn line_stamp(text: &str, at: usize) -> Option<i64> {
    let s = lf_back(text, at).map_or(0, |n| n + 1);
    let e = lf_fwd(text, at.min(text.len())).unwrap_or(text.len());
    if e < s {
        return None;
    }
    let v = first_stamp_ci(&text[s..e])?;
    parse_net(v).map(|t| t.timestamp_millis())
}

/// The value of the last `"<name>"\s*:\s*"<value>"` in `text` whose value
/// `ok` accepts at its whole (RegexOptions.RightToLeft's one match).
fn last_value<'t>(text: &'t str, name: &str, ok: impl Fn(&str) -> bool) -> Option<&'t str> {
    let mut end = text.len();
    while let Some(i) = text[..end].rfind(name) {
        if let Some(v) = quoted_after(&text[i + name.len()..], true)
            && ok(v)
        {
            return Some(v);
        }
        end = i;
    }
    None
}

/// Get-ChatLastStamp then ConvertTo-ChatOverlayMs: the last `"timestamp"`
/// by `DateTimeOffset.TryParse(AssumeUniversal)`.
pub fn last_stamp(text: &str, zone: Zone) -> Option<i64> {
    let _ = zone; // the local round trip keeps the instant
    let v = last_value(text, "\"timestamp\"", |_| true)?;
    parse_net(v).map(|t| t.timestamp_millis())
}

/// Get-ChatLastMode: the last `"permissionMode":"<letters>"`.
pub fn last_mode(text: &str) -> Option<String> {
    last_value(text, "\"permissionMode\"", |v| {
        v.bytes().all(|b| b.is_ascii_alphabetic())
    })
    .map(str::to_string)
}

/// Get-ChatTypedAt: the later of UserAt and CommandAt (0 counts as none).
pub fn typed_at(r: &TailRecords) -> Option<i64> {
    let mut at: Option<i64> = None;
    for v in [r.user_at, r.command_at].into_iter().flatten() {
        if v != 0 && at.is_none_or(|a| v > a) {
            at = Some(v);
        }
    }
    at
}

// ---------------------------------------------------------------- files

/// Find-ChatTailRecords: backwards from the end, 256 KB then 1 MB blocks,
/// down to `from`, at most `budget` bytes. A file that will not open gives
/// the empty record (Length 0); a read error is Err (`transcript: ...`).
pub fn find_tail_records(
    path: &Path,
    from: u64,
    budget: u64,
    want_mode: bool,
    fl: Flavour,
    zone: Zone,
) -> io::Result<TailRecords> {
    let mut out = TailRecords::default();
    let Ok(mut fs) = open_read(path) else {
        return Ok(out);
    };
    let last_prompt = |l: &str| take_last(l, fl, zone);
    let user_prompt = |l: &str| take_user(l, fl, zone);
    let slash = |l: &str| read_slash_command_in(l, fl, zone);
    let ai = |l: &str| take_field(l, "aiTitle", fl, zone);
    let custom = |l: &str| take_field(l, "customTitle", fl, zone);

    let len = fs.metadata()?.len();
    out.length = len;
    let mut pos = len;
    let mut carry: Option<Vec<u8>> = None;
    let mut skip = false;
    let mut block = FIRST_BLOCK as u64;
    let mut newest = true;
    while pos > from && out.scanned < budget {
        let n = block.min(pos - from) as usize;
        pos -= n as u64;
        block = BLOCK as u64;
        let mut buf = vec![0u8; n];
        fs.seek(SeekFrom::Start(pos))?;
        let mut got = 0;
        while got < n {
            let r = fs.read(&mut buf[got..])?;
            if r == 0 {
                break;
            }
            got += r;
        }
        out.scanned += got as u64;
        if pos + n as u64 == len {
            out.line_end = match buf.iter().rposition(|&b| b == b'\n') {
                Some(nl) => pos + nl as u64 + 1,
                None => pos,
            };
        }
        let at_start = pos <= from;
        let mut end = n;
        let mut tail = carry.take();
        if skip {
            match buf.iter().rposition(|&b| b == b'\n') {
                None => continue,
                Some(last) => {
                    end = last + 1;
                    tail = None;
                    skip = false;
                }
            }
        }
        let first = if at_start {
            None
        } else {
            buf[..end].iter().position(|&b| b == b'\n')
        };
        // `if ($tail)`: a byte[] of one is its byte's truth
        let tail_len = match &tail {
            Some(t) if t.len() > 1 || (t.len() == 1 && t[0] != 0) => t.len(),
            _ => 0,
        };
        let Some(first_or_start) = first.or(at_start.then_some(0)) else {
            // the whole block is the middle of one line
            if end + tail_len > FIRST_BLOCK {
                skip = true;
                carry = None;
                continue;
            }
            let mut joined = buf[..end].to_vec();
            if tail_len > 0 {
                joined.extend_from_slice(tail.as_deref().unwrap_or_default());
            }
            carry = Some(joined);
            continue;
        };
        let start = if at_start { 0 } else { first_or_start + 1 };
        if !at_start {
            if first_or_start > FIRST_BLOCK {
                skip = true;
                carry = None;
            } else {
                carry = Some(buf[..first_or_start].to_vec());
            }
        }
        let mut bytes = buf[start..end].to_vec();
        if tail_len > 0 {
            bytes.extend_from_slice(tail.as_deref().unwrap_or_default());
        }
        let text = get_string(&bytes, fl);
        drop(bytes);
        if newest {
            newest = false;
            let idx = |m: &str| text.rfind(m).map_or(-1, |i| i as i64);
            let dq = idx("\"operation\":\"dequeue\"");
            let said = idx("\"type\":\"user\"").max(idx("\"type\":\"assistant\""));
            if dq > said {
                let at = text[..dq as usize].rfind('\n').map_or(0, |i| i + 1);
                out.pending = line_stamp(&text, at);
            }
            out.settled = said > dq;
            if let Some(a) = last_stamp(&text, zone) {
                out.active_at = Some(a);
            }
        }
        if out.prompt.is_none() {
            let lp = record_back(&text, "\"type\":\"last-prompt\"", 8, &last_prompt);
            let up = record_back(&text, "\"type\":\"user\"", 64, &user_prompt);
            // the newer of that and one led by its message tag, as 2.1.334
            // writes a command typed; a skill the model loads is led by it
            // too, so that look goes further back
            let cr = [
                record_back(&text, "\"content\":\"<command-name>/", 4, &slash),
                record_back(&text, "\"content\":\"<command-message>", 16, &slash),
            ]
            .into_iter()
            .flatten()
            .max_by_key(|(_, at)| *at);
            if let Some((v, _)) = &lp {
                out.last = Some(v.clone());
            }
            if let Some((_, at)) = &up {
                out.user_at = line_stamp(&text, *at);
            }
            if let Some((_, at)) = &cr {
                out.command_at = line_stamp(&text, *at);
            }
            if let Some((v, _)) = cr
                .as_ref()
                .filter(|(_, at)| !prompt_after(&text, *at, &user_prompt))
            {
                out.prompt = Some(v.clone());
                out.prompt_kind = Some(PromptKind::Command);
            } else if let Some((v, _)) = lp
                .as_ref()
                .filter(|(_, la)| up.as_ref().is_none_or(|(_, ua)| la >= ua))
            {
                out.prompt = Some(v.clone());
                out.prompt_kind = Some(PromptKind::Last);
            } else if let Some((v, _)) = &up {
                out.prompt = Some(v.clone());
                out.prompt_kind = Some(PromptKind::User);
            }
            if cr.is_some() && out.prompt_kind != Some(PromptKind::Command) {
                out.after = true;
            }
        }
        if out.mode.is_none() {
            out.mode = last_mode(&text);
        }
        if out.ai_title.is_none()
            && let Some((v, _)) = record_back(&text, "\"type\":\"ai-title\"", 2, &ai)
        {
            out.ai_title = Some(v);
        }
        if out.custom_title.is_none()
            && let Some((v, _)) = record_back(&text, "\"type\":\"custom-title\"", 2, &custom)
        {
            out.custom_title = Some(v);
        }
        if out.prompt.is_some()
            && (out.ai_title.is_some() || out.custom_title.is_some())
            && (out.mode.is_some() || !want_mode)
        {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_back_walks_lines_and_counts_tries() {
        let t = "a M1\nb M2\nc M3";
        let take = |l: &str| l.starts_with('a').then(|| l.to_string());
        assert_eq!(record_back(t, "M", 3, &take), Some(("a M1".into(), 0)));
        assert_eq!(record_back(t, "M", 2, &take), None);
    }
}
