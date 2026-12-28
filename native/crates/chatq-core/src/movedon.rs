//! Whether a chat, or the job an act from the phone is about, went on at the
//! PC after the phone was shown it: [Get-ChatqMovedOn](src/phone.ps1) with
//! [Get-ChatqTypedAfter], [Get-ChatqLineRecord], [Get-ChatqJobRuns] and
//! [Get-ChatqJobMark]. Vector: native/vectors/phone-moved-on.json.
//!
//! The callers are a reply's prompt, retry and allow, and a board's send and
//! continue ([crate::phonejob]), which hand over where this answers None: the
//! transcript would not read, or a job field is not what its cast takes. Times
//! are epoch ms.
//!
//! Deferred: DEFERRED.md "The board's handle moves on with a board the chat
//! view was not drawn from"

use crate::autoscan::read::read_claude_prompt_in;
use crate::jobs::{ps_int, read_jobs};
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::paths::Paths;
use crate::tailscan::read_slash_command_in;
use crate::time::{Flavour, Instant, Zone, date_of_in, parse_text};
use crate::transcript::{Rec, codex_prompt};
use regex::Regex;
use serde_json::Value;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

/// `$script:ChatOverlayScanBudget`: the most one look reads.
pub const BUDGET: u64 = 16 * 1024 * 1024;
/// A line past this is not read whole.
const KEEP_LINE: usize = 262_144;
/// What is read of each end of such a line.
const ENDS: usize = 8192;

static CODEX_AT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^\{"timestamp":"([^"]+)""#).expect("the pattern is valid"));
static CODEX_TEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""type":"input_text","text":"((?:[^"\\]|\\.){0,40})"#)
        .expect("the pattern is valid")
});
static CODEX_LEAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:\s|\\[nrt])+").expect("the pattern is valid"));
static UUID_AT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""uuid":"[^"]*","timestamp":"([^"]+)""#).expect("the pattern is valid")
});
static ANY_AT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""timestamp":"([^"]+)""#).expect("the pattern is valid"));

/// What one transcript line says ([Get-ChatqLineRecord](src/phone.ps1)).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// the record's own time
    pub at: Option<i64>,
    /// its time says how far back a reader has come
    pub dated: bool,
    /// something went into the chat
    pub typed: bool,
    /// Claude Code's origin says a person typed it
    pub human: bool,
}

/// [Get-ChatqLineRecord](src/phone.ps1). `long`: only the line's two ends are
/// here, so its fields are read, not its text. `codex`: a rollout's line.
pub fn line_record(line: &str, long: bool, codex: bool, fl: Flavour, zone: Zone) -> Line {
    let mut r = Line::default();
    let ms = |s: &str| parse_text(s, fl).map(|t| t.timestamp_millis());
    let has = |s: &str| line.contains(s);
    if codex {
        let Some(m) = CODEX_AT.captures(line) else {
            return r;
        };
        r.at = ms(&m[1]);
        if r.at.is_none() {
            return r;
        }
        r.dated = true;
        if !has(r#""type":"response_item""#) || !has(r#""role":"user""#) {
            return r;
        }
        if !long {
            r.typed = Rec::parse(line.as_bytes(), fl, zone)
                .and_then(|mut rec| codex_prompt(&mut rec, fl))
                .is_some_and(|t| !t.is_empty());
            return r;
        }
        // the text's start says enough of a line this long
        let Some(m) = CODEX_TEXT.captures(line) else {
            return r;
        };
        let t = CODEX_LEAD.replace(&m[1], "");
        r.typed = if t.starts_with("# Context from my IDE") {
            has("## My request for Codex:")
        } else {
            !(t.starts_with("# AGENTS.md") || t.starts_with('<') || t.starts_with("\\u003c"))
        };
        return r;
    }
    let user = has(r#""type":"user""#);
    let queued = !user && has(r#""type":"attachment""#) && has(r#""queued_command""#);
    if !user && !queued && !has(r#""type":"assistant""#) {
        return r;
    }
    r.at = UUID_AT
        .captures(line)
        .or_else(|| ANY_AT.captures(line))
        .and_then(|m| ms(&m[1]));
    if r.at.is_none() {
        return r;
    }
    r.dated = !queued;
    r.human = has(r#""origin":{"kind":"human""#);
    if queued {
        r.typed = r.human && has(r#""commandMode":"prompt""#);
        return r;
    }
    if !user
        || [
            r#""isSidechain":true"#,
            r#""isCompactSummary":true"#,
            r#""isMeta":true"#,
            r#""promptSource":"system""#,
            r#""tool_result""#,
        ]
        .iter()
        .any(|no| has(no))
    {
        return r;
    }
    let said = |t: Option<String>| t.is_some_and(|t| !t.is_empty());
    r.typed = long
        || said(read_claude_prompt_in(line, fl, zone))
        || said(read_slash_command_in(line, fl, zone));
    r
}

/// What [Get-ChatqTypedAfter](src/phone.ps1) answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct After {
    /// the newest prompt past `after`
    pub at: Option<i64>,
    /// the oldest time read, going back
    pub reached: Option<i64>,
    /// false where the budget ran out first
    pub done: bool,
}

/// The reader's fixed inputs.
struct Look<'a> {
    after: i64,
    skip: &'a [(i64, i64)],
    codex: bool,
    fl: Flavour,
    zone: Zone,
}

impl Look<'_> {
    fn record(&self, bytes: &[u8]) -> Line {
        let text = String::from_utf8_lossy(bytes);
        line_record(&text, false, self.codex, self.fl, self.zone)
    }

    /// Its time where it counts: typed past `after`, and a person's or
    /// outside every window a job ran in.
    fn counts(&self, r: &Line) -> Option<i64> {
        let at = r.at.filter(|&at| r.typed && at > self.after)?;
        (r.human || !self.skip.iter().any(|&(a, b)| at >= a && at <= b)).then_some(at)
    }
}

fn read_at(f: &mut File, at: u64, n: usize) -> io::Result<Vec<u8>> {
    f.seek(SeekFrom::Start(at))?;
    let mut buf = Vec::with_capacity(n);
    f.by_ref().take(n as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

/// [Get-ChatqTypedAfter](src/phone.ps1): the newest prompt typed into the
/// transcript at `path` past `after`. `from`, its length when the phone was
/// shown the chat: only what was written since is read; without it, back from
/// the end. `skip`: the windows jobs ran in. Err where the file would not
/// read, which PowerShell takes for nothing typed.
#[allow(clippy::too_many_arguments)]
pub fn typed_after(
    path: &Path,
    after: i64,
    skip: &[(i64, i64)],
    from: Option<i64>,
    budget: u64,
    codex: bool,
    fl: Flavour,
    zone: Zone,
) -> io::Result<After> {
    let look = Look {
        after,
        skip,
        codex,
        fl,
        zone,
    };
    let mut out = After::default();
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    if let Some(from) = from
        .and_then(|v| u64::try_from(v).ok())
        .filter(|&v| v <= len)
    {
        if len - from > budget {
            return Ok(out);
        }
        // a byte before, to know whether `from` is the start of a line
        let at = from.saturating_sub(1);
        let buf = read_at(&mut f, at, (len - at) as usize)?;
        // a line being written as the length was taken began before it
        let start = match (from, buf.first()) {
            (0, _) => 0,
            (_, Some(&b'\n')) => 1,
            _ => buf
                .iter()
                .position(|&b| b == b'\n')
                .map_or(buf.len(), |i| i + 1),
        };
        for line in buf[start..].split(|&b| b == b'\n') {
            if line.is_empty() {
                continue;
            }
            let r = if line.len() > KEEP_LINE {
                let mut ends = String::from_utf8_lossy(&line[..ENDS]).into_owned();
                ends.push_str(&String::from_utf8_lossy(&line[line.len() - ENDS..]));
                line_record(&ends, true, codex, fl, zone)
            } else {
                look.record(line)
            };
            out.at = out.at.max(look.counts(&r));
        }
        out.done = true;
        return Ok(out);
    }
    let mut pos = len;
    // the start of the block after: the rest of the line this one ends in
    let mut carry: Vec<u8> = Vec::new();
    // inside a line too long to keep
    let mut long = false;
    let mut block = 262_144u64;
    let mut read = 0u64;
    while pos > 0 {
        if read >= budget {
            return Ok(out);
        }
        let n = block.min(pos);
        pos -= n;
        block = 1_048_576;
        let buf = read_at(&mut f, pos, n as usize)?;
        read += buf.len() as u64;
        let at_start = pos == 0;
        let mut end = buf.len();
        let mut tail = std::mem::take(&mut carry);
        if long {
            // this block ends inside the long line: drop that part
            let Some(last) = buf.iter().rposition(|&b| b == b'\n') else {
                continue;
            };
            end = last + 1;
            tail.clear();
            long = false;
        }
        let first = if at_start {
            None
        } else {
            buf[..end].iter().position(|&b| b == b'\n')
        };
        if !at_start && first.is_none() {
            // the whole block is the middle of one line
            if end + tail.len() > KEEP_LINE {
                long = true;
                continue;
            }
            carry = buf[..end].to_vec();
            carry.append(&mut tail);
            continue;
        }
        let start = first.map_or(0, |i| i + 1);
        if let Some(first) = first {
            if first > KEEP_LINE {
                long = true;
            } else {
                carry = buf[..first].to_vec();
            }
        }
        let mut bytes = buf[start..end].to_vec();
        bytes.append(&mut tail);
        for line in bytes.split(|&b| b == b'\n').rev() {
            // `$l.Length`, in UTF-16 units
            if line.is_empty()
                || (line.len() > KEEP_LINE
                    && String::from_utf8_lossy(line).encode_utf16().count() > KEEP_LINE)
            {
                continue;
            }
            let r = look.record(line);
            let Some(at) = r.at else {
                continue;
            };
            if r.dated {
                out.reached = Some(at);
                if at <= after {
                    out.done = true;
                    return Ok(out);
                }
            }
            if let Some(at) = look.counts(&r) {
                out.at = Some(at);
                out.done = true;
                return Ok(out);
            }
        }
    }
    out.done = true;
    Ok(out)
}

/// [Get-ChatqJobMark](src/phone.ps1): "attempts|state|ended as epoch ms" of a
/// job as an alert showed it, None for no job or a chat's stand-in for one
/// (no id). Err where `[int]` of its attempts throws.
pub fn job_mark(job: Option<&Value>, fl: Flavour, zone: Zone) -> Result<Option<String>, String> {
    let job = job.filter(|j| !j.is_null());
    if !truthy(get(job, "id")) {
        return Ok(None);
    }
    let attempts = ps_int(get(job, "attempts"), fl).ok_or("the job's attempts is no number")?;
    let state = to_ps_string(get(job, "state"));
    let end = ms_of(get(job, "endedAt"), fl, zone)
        .map(|t| t.to_string())
        .unwrap_or_default();
    Ok(Some(format!("{attempts}|{state}|{end}")))
}

/// ConvertTo-ChatOverlayMs of ConvertTo-ChatqDate: a time as epoch ms.
pub fn ms_of(v: Option<&Value>, fl: Flavour, zone: Zone) -> Option<i64> {
    date_of_in(v, fl, zone).map(|t| t.timestamp_millis())
}

/// [Get-ChatqJobRuns](src/phone.ps1): when a job's runs went on, from its
/// history, a run still going to `now`.
pub fn job_runs(job: &Value, now: i64, fl: Flavour, zone: Zone) -> Vec<(i64, i64)> {
    let history: Vec<&Value> = match get(Some(job), "history") {
        Some(Value::Array(a)) => a.iter().filter(|v| truthy(Some(v))).collect(),
        v => v.filter(|v| truthy(Some(v))).into_iter().collect(),
    };
    let at = |v: &Value| ms_of(get(Some(v), "at"), fl, zone).filter(|&t| t != 0);
    history
        .iter()
        .enumerate()
        .filter(|(_, h)| ieq(&to_ps_string(get(Some(h), "state")), "running"))
        .filter_map(|(i, h)| {
            let from = at(h)?;
            Some((from, history.get(i + 1).and_then(|n| at(n)).unwrap_or(now)))
        })
        .collect()
}

/// Why a chat or its job went on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// the job is not as it was
    Job,
    /// the job waits on input, and its chat was typed into after it stopped
    Answered,
    /// a prompt went into the chat
    Typed,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::Job => "job",
            Why::Answered => "answered",
            Why::Typed => "typed",
        }
    }
}

/// What [Get-ChatqMovedOn](src/phone.ps1) answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moved {
    pub why: Option<Why>,
    /// the newest prompt after the job's end where that matters, else after
    /// `since`
    pub typed_at: Option<i64>,
}

/// What [Get-ChatqMovedOn](src/phone.ps1) is given.
#[derive(Clone, Copy, Default)]
pub struct Shown<'a> {
    pub job: Option<&'a Value>,
    /// [job_mark] as the phone saw it
    pub mark: &'a str,
    pub since: Option<Instant>,
    /// the transcript's length then
    pub since_len: Option<i64>,
    pub path: &'a str,
    pub provider: &'a str,
    pub session_id: &'a str,
    /// for a prompt, which waits for the job anyway
    pub loose: bool,
    /// no transcript is read: skip, stop and now send nothing into the chat
    pub job_only: bool,
}

/// [Get-ChatqMovedOn](src/phone.ps1). None where this cannot be sure.
pub fn moved_on(p: &Paths, s: &Shown, fl: Flavour, zone: Zone, now: Instant) -> Option<Moved> {
    let mut r = Moved::default();
    let job = s.job.filter(|j| !j.is_null());
    let field = |n: &str| to_ps_string(get(job, n));
    let state = field("state");
    let end_ms = job.and_then(|j| ms_of(get(Some(j), "endedAt"), fl, zone));
    if job.is_some()
        && !s.mark.is_empty()
        && job_mark(job, fl, zone).ok()?.as_deref() != Some(s.mark)
    {
        let was: Vec<&str> = s.mark.split('|').collect();
        let was_state = was.get(1).copied().unwrap_or("");
        let was_end = was.get(2).copied().unwrap_or("");
        let among = |v: &str, list: [&str; 2]| list.iter().any(|w| ieq(v, w));
        let going = among(was_state, ["queued", "running"]);
        let by_itself = going
            && among(&state, ["queued", "running"])
            && end_ms.map(|t| t.to_string()).unwrap_or_default() == was_end;
        let ran_on = s.loose && going && among(&state, ["done", "failed"]);
        if !(by_itself || ran_on) {
            r.why = Some(Why::Job);
            return Some(r);
        }
    }
    if s.job_only
        || (!s.provider.is_empty() && !ieq(s.provider, "claude") && !ieq(s.provider, "codex"))
    {
        return Some(r);
    }
    let provider = if s.provider.is_empty() {
        field("provider")
    } else {
        s.provider.to_string()
    };
    let codex = ieq(&provider, "codex");
    let path = Path::new(s.path);
    if s.path.is_empty() || !path.is_file() {
        return Some(r);
    }
    let from = s.since.map(|t| t.timestamp_millis()).filter(|&t| t != 0);
    let now = now.timestamp_millis();
    let mut skip = job.map_or_else(Vec::new, |j| job_runs(j, now, fl, zone));
    let sid = if s.session_id.is_empty() {
        field("sessionId")
    } else {
        s.session_id.to_string()
    };
    if !sid.is_empty() {
        let own = field("id");
        for other in read_jobs(&p.queue_dir(), fl) {
            let get = |n: &str| to_ps_string(get(Some(&other), n));
            if ieq(&get("sessionId"), &sid)
                && ieq(&get("rule"), "phone")
                && (job.is_none() || !ieq(&get("id"), &own))
            {
                skip.extend(job_runs(&other, now, fl, zone));
            }
        }
    }
    let look = |after: i64, from: Option<i64>| {
        typed_after(path, after, &skip, from, BUDGET, codex, fl, zone).ok()
    };
    if let Some(end) = end_ms.filter(|&t| t != 0)
        && (s.loose || ieq(&state, "needs-input"))
    {
        // `[int64]$From` of what is no number throws there
        let end_len = match get(job, "endLen") {
            None | Some(Value::Null) => None,
            Some(Value::String(t)) if t.is_empty() => None,
            Some(v) => Some(v.as_i64()?),
        };
        let te = look(end, end_len)?;
        r.typed_at = te.at;
        if ieq(&state, "needs-input") && te.at.is_some() {
            r.why = Some(Why::Answered);
            return Some(r);
        }
    }
    let Some(from) = from else {
        return Some(r);
    };
    let t = look(from, s.since_len)?;
    r.typed_at = r.typed_at.or(t.at);
    if t.at.is_some() || (!t.done && t.reached.is_none_or(|at| at > from)) {
        r.why = Some(Why::Typed);
    }
    Some(r)
}
