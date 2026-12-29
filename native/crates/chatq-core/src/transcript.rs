//! Reading a Claude transcript as the post-run's leaves read it:
//! the last turn of a job's chat, the prompt that landed, the title Claude
//! gave a chat (rename or AI title) and whether Claude Code lists a chat.
//!
//! This is the one copy of the last turn ([last_turn]), of the prompt that
//! landed ([prompt_landed] and [prompt_landed_judged]) and of the unlisted
//! check ([unlisted_why], [head_tail]): the overlay collector
//! (`native/overlay/collect/src/{cutoff,unlisted,requeue}.rs`), a separate
//! workspace that links this crate, re-exports or wraps them. The text and
//! record readers under them ([Rec], [json_lines_back],
//! [net_trim], [like_has] and the rest) are the one copy too: the
//! collector's `tail.rs` and `recent.rs` re-export them under their own
//! names, and [crate::autoscan]'s `read` module holds the rest of what
//! they share (the noise and prompt readers, the JSON line finders, the
//! sidecar title and `ps_sort`). native/vectors/run-live.json
//! pins these readers under both PowerShells, overlay-cutoff.json and
//! overlay-unlisted.json pin the overlay's use of them, and jobs-reset.json
//! [crate::requeue]'s.
//! DEFERRED.md "The transcript readers' copies kept apart" lists what
//! is still read in two places. Where a
//! case is not ported it is in DEFERRED.md, each with a `Deferred:` comment
//! at its symbol.

use crate::autoscan::read::{is_noise_in, ne_word};
use crate::json::{self, parse_tolerant_in, ps_dates_in, to_ps_string, truthy};
use crate::live::index::{read_tail, to_int};
use crate::live::tail::{open_read, read_chunk_in};
use crate::runenv::Cli;
use crate::stream::{OVERLOAD_RX, stand_in};
use crate::time::{Flavour, Instant, Zone, date_of_in};
use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, Utc};
use regex::Regex;
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

// ---------------------------------------------------------------- .NET text

/// `.Trim()`: `Char.IsWhiteSpace`, which is Rust's White_Space.
pub fn net_trim(s: &str) -> &str {
    s.trim_matches(char::is_whitespace)
}

/// `-replace '\s+', ' '`
pub fn squash(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut run = false;
    for c in s.chars() {
        if c.is_whitespace() {
            if !run {
                out.push(' ');
            }
            run = true;
        } else {
            out.push(c);
            run = false;
        }
    }
    out
}

/// A character `-like` with no case compares by: 5.1's WildcardPattern lowers
/// each side by the invariant culture, pwsh 7's folds no character past ASCII
/// to an ASCII one but the dotted I.
pub(crate) fn like_fold(c: char, fl: Flavour) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    if c == '\u{130}' {
        return 'i';
    }
    if fl == Flavour::Core {
        return c;
    }
    let mut l = c.to_lowercase();
    match (l.next(), l.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

/// `$Text -like "*$needle*"`, for an ASCII needle with no wildcard.
pub fn like_has(hay: &str, needle: &str, fl: Flavour) -> bool {
    if hay.is_ascii() {
        return hay
            .to_ascii_lowercase()
            .contains(&needle.to_ascii_lowercase());
    }
    let folded: String = hay.chars().map(|c| like_fold(c, fl)).collect();
    folded.contains(&needle.to_ascii_lowercase())
}

/// `$Text.IndexOf("`n", $from)`.
pub fn lf_fwd(text: &str, from: usize) -> Option<usize> {
    text.as_bytes()
        .get(from..)?
        .iter()
        .position(|&x| x == b'\n')
        .map(|j| from + j)
}

/// `$Text.LastIndexOf("`n", $at)`: over `[0, at]`.
pub fn lf_back(text: &str, at: usize) -> Option<usize> {
    let b = text.as_bytes();
    b[..(at + 1).min(b.len())].iter().rposition(|&x| x == b'\n')
}

// ---------------------------------------------------------------- JSON lines

/// A line as `$l | ConvertFrom-Json` makes it: None where that throws.
/// pwsh 7 writes a top-level list's items out, so `$o` of a list of one is
/// that item.
pub struct Rec<'a> {
    pub v: Value,
    base: &'static str,
    bytes: &'a [u8],
    fl: Flavour,
    zone: Zone,
    dates: Option<Vec<(String, String)>>,
}

impl<'a> Rec<'a> {
    pub fn parse(bytes: &'a [u8], fl: Flavour, zone: Zone) -> Option<Rec<'a>> {
        // a line led by a BOM is not JSON to ConvertFrom-Json, in either
        if bytes.starts_with(b"\xEF\xBB\xBF") {
            return None;
        }
        let mut v = parse_tolerant_in(bytes, fl).value?;
        let mut base = "";
        if fl == Flavour::Core
            && let Value::Array(a) = &mut v
            && a.len() == 1
        {
            v = a.pop().unwrap_or(Value::Null);
            base = "/0";
        }
        Some(Rec {
            v,
            base,
            bytes,
            fl,
            zone,
            dates: None,
        })
    }

    /// `$o` of a list of one record as 5.1 makes it (pwsh 7's [Rec::parse]
    /// has unwrapped it): PowerShell's member enumeration reads `$o.name` as
    /// that record's own member, so the record stands in for the list. False
    /// for any other list, whose members are lists themselves: not ported.
    pub(crate) fn unwrap_one(&mut self) -> bool {
        if let Value::Array(a) = &mut self.v
            && a.len() == 1
            && self.base.is_empty()
        {
            let one = a.pop().unwrap_or(Value::Null);
            self.v = one;
            self.base = "/0";
            return true;
        }
        false
    }

    /// Whether ConvertFrom-Json made a `[datetime]` of the string at `ptr`,
    /// and its `[string]` if so.
    pub(crate) fn date_at(&mut self, ptr: &str, s: &str) -> Option<String> {
        let could = s.contains("/Date(")
            || (self.fl == Flavour::Core && s.len() >= 19 && s.as_bytes()[4] == b'-');
        if !could {
            return None;
        }
        let (fl, zone, bytes) = (self.fl, self.zone, self.bytes);
        let dates = self
            .dates
            .get_or_insert_with(|| zoned_dates(ps_dates_in(bytes, fl, utc()), zone));
        let full = format!("{}{ptr}", self.base);
        dates
            .iter()
            .find(|(p, _)| *p == full)
            .map(|(_, o)| invariant_date(o))
    }

    /// `[string]$value`, the value at `ptr`.
    pub fn text_at(&mut self, ptr: &str, v: &Value) -> String {
        if let Value::String(s) = v {
            return self.date_at(ptr, s).unwrap_or_else(|| s.clone());
        }
        to_ps_string(Some(v))
    }

    /// `$value -is [string]`
    pub fn is_string_at(&mut self, ptr: &str, v: &Value) -> bool {
        match v {
            Value::String(s) => self.date_at(ptr, s).is_none(),
            _ => false,
        }
    }
}

/// The offset [ps_dates_in] is asked with, so that a Local date's 'o' is its
/// UTC time and `+00:00`, for [zoned_dates] to place.
pub fn utc() -> FixedOffset {
    FixedOffset::east_opt(0).expect("zero is an offset")
}

/// [ps_dates_in]'s dates (asked at [utc]) with each Local one at `zone`'s wall
/// time for its own instant, as .NET's ToLocalTime takes the zone's rule at
/// that date.
pub fn zoned_dates(found: Vec<(String, String)>, zone: Zone) -> Vec<(String, String)> {
    found
        .into_iter()
        .map(|(p, o)| {
            let local = o
                .strip_suffix("+00:00")
                .and_then(|u| NaiveDateTime::parse_from_str(u, "%Y-%m-%dT%H:%M:%S%.f").ok())
                .map(|u| {
                    let t = u.and_utc();
                    let off = zone.offset_at(t);
                    let (s, m) = (if off < 0 { '-' } else { '+' }, off.unsigned_abs() / 60);
                    let (lo, hi) = (
                        NaiveDateTime::parse_from_str("0001-01-01T00:00:00", "%Y-%m-%dT%H:%M:%S"),
                        NaiveDateTime::parse_from_str(
                            "9999-12-31T23:59:59.9999999",
                            "%Y-%m-%dT%H:%M:%S%.f",
                        ),
                    );
                    let w = zone.wall(t).clamp(lo.expect("a date"), hi.expect("a date"));
                    format!(
                        "{}.{:07}{s}{:02}:{:02}",
                        w.format("%Y-%m-%dT%H:%M:%S"),
                        w.and_utc().timestamp_subsec_nanos() / 100,
                        m / 60,
                        m % 60
                    )
                });
            (p, local.unwrap_or(o))
        })
        .collect()
}

/// A `[datetime]`'s `[string]` (the invariant `MM/dd/yyyy HH:mm:ss`) from its
/// 'o' form.
pub fn invariant_date(o: &str) -> String {
    if o.len() < 19 {
        return o.to_string();
    }
    format!("{}/{}/{} {}", &o[5..7], &o[8..10], &o[0..4], &o[11..19])
}

/// A JSON pointer's step for a name.
pub fn step(name: &str) -> String {
    format!("/{}", name.replace('~', "~0").replace('/', "~1"))
}

/// `$o.name`: the member and its name as stored, found case-blind.
pub fn member<'v>(v: &'v Value, name: &str) -> Option<(&'v str, &'v Value)> {
    let m = v.as_object()?;
    m.get_key_value(name)
        .or_else(|| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)))
        .map(|(k, x)| (k.as_str(), x))
}

/// `($c | Where-Object { $_.type -eq $word } | ForEach-Object { $_.text }) -join ' '`
pub fn typed_parts(o: &mut Rec, ptr: &str, c: &Value, word: &str) -> String {
    let items: Vec<(String, &Value)> = match c {
        Value::Array(a) => a
            .iter()
            .enumerate()
            .map(|(i, x)| (format!("{ptr}/{i}"), x))
            .collect(),
        Value::Null => Vec::new(),
        x => vec![(ptr.to_string(), x)],
    };
    let mut parts: Vec<String> = Vec::new();
    for (p, x) in items {
        if !x.is_object() || !json::eq_str(member(x, "type").map(|(_, t)| t), word) {
            continue;
        }
        match member(x, "text") {
            None | Some((_, Value::Null)) => parts.push(String::new()),
            Some((k, Value::Array(a))) => {
                let tp = format!("{p}{}", step(k));
                for (i, y) in a.iter().enumerate() {
                    parts.push(o.text_at(&format!("{tp}/{i}"), y));
                }
            }
            Some((k, t)) => parts.push(o.text_at(&format!("{p}{}", step(k)), t)),
        }
    }
    parts.join(" ")
}

/// The lines [json_lines_back] keeps: under 200000 UTF-16 units and none of
/// the skip words.
pub(crate) fn kept(line: &str, skip: &[&str], fl: Flavour) -> bool {
    line.encode_utf16().count() < 200000 && !skip.iter().any(|w| like_has(line, w, fl))
}

/// The last `max` whole lines holding one of `markers` (the first one the
/// text holds is the one looked for) and none of the `skip` words, kept in
/// file order, found back from the end.
pub fn json_lines_back(
    text: &str,
    markers: &[&str],
    max: usize,
    skip: &[&str],
    fl: Flavour,
) -> Vec<String> {
    let mut out = Vec::new();
    let Some(marker) = markers.iter().find(|m| text.contains(**m)) else {
        return out;
    };
    if text.is_empty() {
        return out;
    }
    let mut pos = text.len() - 1;
    while out.len() < max {
        // LastIndexOf(marker, pos): a match ending at or before pos
        let Some(j) = text[..(pos + 1).min(text.len())].rfind(marker) else {
            break;
        };
        let s = lf_back(text, j).map_or(0, |n| n + 1);
        let e = lf_fwd(text, j).unwrap_or(text.len());
        let line = &text[s..e];
        if kept(line, skip, fl) {
            out.insert(0, line.to_string());
        }
        if s == 0 {
            break;
        }
        pos = s - 1;
    }
    out
}

// ---------------------------------------------------------------- landed

/// `[string]$o.message.content` as a Claude record's text: the string, or the
/// `text` parts joined by a space.
fn claude_text(rec: &mut Rec) -> String {
    let v = rec.v.clone();
    let Some((mk, msg)) = member(&v, "message") else {
        return String::new();
    };
    let Some((ck, c)) = member(msg, "content") else {
        return String::new();
    };
    let ptr = format!("{}{}", step(mk), step(ck));
    match c {
        Value::String(s) if rec.is_string_at(&ptr, c) => s.clone(),
        _ => typed_parts(rec, &ptr, c, "text"),
    }
}

/// `<USER_REQUEST>` to `</USER_REQUEST>`, the longest stretch of it.
static AGY_REQUEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<USER_REQUEST>(.*)</USER_REQUEST>").expect("user-request regex")
});
/// `-replace '^/plan(\s+|$)', ''`, which reads without regard to case.
pub(crate) static AGY_PLAN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^/plan(?:\s+|$)").expect("plan regex"));

/// The prompt of an Antigravity record: a
/// USER_INPUT step's content, the prompt inside `<USER_REQUEST>` (else what
/// comes before `<ADDITIONAL_METADATA>`) with a plan run's `/plan ` taken off
/// and white space as one space; empty where it is no prompt (another step,
/// a content that is no string, machinery, or nothing left).
pub fn agy_text(rec: &mut Rec, fl: Flavour) -> String {
    let v = rec.v.clone();
    if ne_word(member(&v, "type").map(|m| m.1), "USER_INPUT") {
        return String::new();
    }
    let Some((ck, c @ Value::String(s))) = member(&v, "content") else {
        return String::new();
    };
    if !rec.is_string_at(&step(ck), c) {
        return String::new();
    }
    let c = s;
    let c = match AGY_REQUEST.captures(c) {
        Some(m) => m[1].to_string(),
        None => match c.find("<ADDITIONAL_METADATA>") {
            Some(i) => c[..i].to_string(),
            None => c.clone(),
        },
    };
    let c = c.trim_matches(char::is_whitespace);
    let c = AGY_PLAN.replace(c, "");
    let c = c.trim_matches(char::is_whitespace);
    if c.is_empty() || is_noise_in(c, fl) {
        return String::new();
    }
    squash(c)
}

/// A Copilot CLI record's prompt: a user.message's `data.content`, empty for
/// any other record. `transformedContent` has the CLI's own date line in
/// front, so it is never read.
fn copilot_text(rec: &mut Rec) -> String {
    let v = rec.v.clone();
    if ne_word(member(&v, "type").map(|m| m.1), "user.message") {
        return String::new();
    }
    let Some((dk, data)) = member(&v, "data") else {
        return String::new();
    };
    let Some((ck, c @ Value::String(s))) = member(data, "content") else {
        return String::new();
    };
    if !rec.is_string_at(&format!("{}{}", step(dk), step(ck)), c) {
        return String::new();
    }
    s.clone()
}

/// Whether one of the last 40 user
/// records of the transcript, written at or after `since` less 5 s, begins
/// with the prompt's first 60 characters (a Codex one only holds them). `since`
/// None is no time to hold it to. A record that is a list is read as far as
/// [Rec::unwrap_one] takes it (a list of one as 5.1 reads it) and otherwise
/// passed on as a record with nothing in it; [prompt_landed_judged] is the
/// reader that will not guess at those. The `since` floor is compared on wall
/// times, as PowerShell compares two `DateTime`s.
pub fn prompt_landed(
    path: &Path,
    prompt: &str,
    since: Option<Instant>,
    provider: &str,
    fl: Flavour,
    zone: Zone,
) -> bool {
    landed(
        path,
        prompt,
        since,
        Cli::of(provider),
        fl,
        zone,
        Lists::Skip,
    )
    .unwrap_or(false)
}

/// [prompt_landed] as the overlay's requeue asks it, the CLI named already:
/// None where a record is one this port cannot judge, which PowerShell reads
/// member by member - a list of two or more, and in a Codex chat a `payload`
/// that is a list or a `content` with a list among its parts - for the caller
/// to leave to the step. The `since` floor is compared on wall times, as
/// PowerShell compares two `DateTime`s.
pub fn prompt_landed_judged(
    path: &Path,
    prompt: &str,
    since: Option<Instant>,
    cli: Cli,
    fl: Flavour,
    zone: Zone,
) -> Option<bool> {
    landed(path, prompt, since, cli, fl, zone, Lists::Stop)
}

/// What [landed] does at a record that is a list PowerShell would read member
/// by member and this does not ([Rec::unwrap_one] takes a list of one).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lists {
    /// the answer is None, for the caller's step to give
    Stop,
    /// the record is read as it stands (its members are none) and the walk
    /// goes on, as [prompt_landed] always read it
    Skip,
}

/// What `$o.payload.content` says on a Codex record: the `text` of each part
/// of type `input_text`, joined by a space. A `content` that is a string has
/// no part, so no text. [Lists::Stop]: None where the record has a list for
/// PowerShell's member enumeration to read through, a `payload` that is one
/// or a part that is one; [Lists::Skip] reads those as they stand (a list
/// has no `content`, a part that is a list is no object).
pub fn codex_text(rec: &mut Rec, lists: Lists) -> Option<String> {
    let v = rec.v.clone();
    let Some((pk, payload)) = member(&v, "payload") else {
        return Some(String::new());
    };
    if lists == Lists::Stop && payload.is_array() {
        return None;
    }
    let Some((ck, c)) = member(payload, "content") else {
        return Some(String::new());
    };
    if lists == Lists::Stop && c.as_array().is_some_and(|a| a.iter().any(Value::is_array)) {
        return None;
    }
    let ptr = format!("{}{}", step(pk), step(ck));
    Some(typed_parts(rec, &ptr, c, "input_text"))
}

/// What the IDE puts before the prompt it wraps in a context block.
const CODEX_WRAPPER: &str = "## My request for Codex:";

/// A Codex record's prompt: what the user
/// typed, the IDE's context block taken off, white space as one space; None
/// for another role, no text, or a message the harness wrote (AGENTS.md,
/// the IDE's context, noise, which a tag first is). Text of white space
/// alone is `Some("")`: the caller drops empties. Its culture compares
/// (`IndexOf`, `StartsWith`) are ordinal here.
pub fn codex_prompt(rec: &mut Rec, fl: Flavour) -> Option<String> {
    let v = rec.v.clone();
    let (_, payload) = member(&v, "payload")?;
    if ne_word(member(payload, "role").map(|(_, r)| r), "user") {
        return None;
    }
    let t = codex_text(rec, Lists::Skip)?;
    if t.is_empty() {
        return None;
    }
    let mut t = net_trim(&t);
    // the IDE wraps the real prompt in a context block
    if let Some(i) = t.find(CODEX_WRAPPER) {
        t = net_trim(&t[i + CODEX_WRAPPER.len()..]);
    }
    // AGENTS.md preambles and environment blocks are not prompts
    if t.starts_with("# AGENTS.md") || t.starts_with("# Context from my IDE") || is_noise_in(t, fl)
    {
        return None;
    }
    Some(squash(t))
}

/// The one body of [prompt_landed] and [prompt_landed_judged]. The `since`
/// floor is compared on wall times, as PowerShell compares two `DateTime`s
/// (their ticks), which differs from instants only across a DST change.
fn landed(
    path: &Path,
    prompt: &str,
    since: Option<Instant>,
    cli: Cli,
    fl: Flavour,
    zone: Zone,
    lists: Lists,
) -> Option<bool> {
    let codex = cli == Cli::Codex;
    if path.as_os_str().is_empty() || !path.exists() || prompt.is_empty() {
        return Some(false);
    }
    let want: Vec<u16> = squash(prompt)
        .trim_matches(char::is_whitespace)
        .encode_utf16()
        .take(60)
        .collect();
    let Some(text) = read_tail(path, 4_194_304, fl) else {
        return Some(false);
    };
    let markers: &[&str] = match cli {
        Cli::Codex => &["\"role\":\"user\"", "\"role\": \"user\""],
        Cli::Antigravity => &["\"type\":\"USER_INPUT\"", "\"type\": \"USER_INPUT\""],
        Cli::CopilotCli => &["\"type\":\"user.message\""],
        Cli::Claude => &["\"type\":\"user\""],
    };
    for line in json_lines_back(&text, markers, 40, &["\"tool_result\""], fl) {
        let Some(mut rec) = Rec::parse(line.as_bytes(), fl, zone) else {
            continue;
        };
        if matches!(rec.v, Value::Array(_)) && !rec.unwrap_one() && lists == Lists::Stop {
            return None;
        }
        if let Some(s) = since {
            // agy stamps a step `created_at`, the others `timestamp`
            let key = if cli == Cli::Antigravity {
                "created_at"
            } else {
                "timestamp"
            };
            let at = date_of_in(member(&rec.v, key).map(|m| m.1), fl, zone);
            // `$null -lt $date` is $true: a record with no time is passed over
            let before = |a: Instant| zone.wall(a) < zone.wall(s) - chrono::Duration::seconds(5);
            if at.is_none_or(before) {
                continue;
            }
        }
        let t = match cli {
            Cli::Codex => codex_text(&mut rec, lists)?,
            Cli::Antigravity => agy_text(&mut rec, fl),
            Cli::CopilotCli => copilot_text(&mut rec),
            Cli::Claude => claude_text(&mut rec),
        };
        let t: Vec<u16> = squash(&t)
            .trim_matches(char::is_whitespace)
            .encode_utf16()
            .collect();
        let starts = t.starts_with(&want);
        let has = codex && (want.is_empty() || t.windows(want.len()).any(|w| w == want.as_slice()));
        if starts || has {
            return Some(true);
        }
        // Claude Code records a slash command not as the words sent but as
        // <command-message>/<command-name>/<command-args> tags (either
        // order): rebuild "/name args" and compare that
        if cli == Cli::Claude {
            let t = String::from_utf16_lossy(&t);
            if let Some(c) = CMD_NAME.captures(&t) {
                let mut sent = c[1].to_string();
                if let Some(a) = CMD_ARGS.captures(&t) {
                    let a = squash(&a[1]);
                    let a = a.trim_matches(char::is_whitespace);
                    if !a.is_empty() {
                        sent.push(' ');
                        sent.push_str(a);
                    }
                }
                if sent.encode_utf16().collect::<Vec<u16>>().starts_with(&want) {
                    return Some(true);
                }
            }
        }
    }
    // A prompt chatqd sent into the open chat is a message from another
    // session there, whose record holds it as `origin.body` (Rust only:
    // PowerShell sends none, [crate::livesend])
    if cli == Cli::Claude {
        for line in json_lines_back(&text, &["\"kind\":\"peer\""], 40, &[], fl) {
            let Some(rec) = Rec::parse(line.as_bytes(), fl, zone) else {
                continue;
            };
            let at = date_of_in(member(&rec.v, "timestamp").map(|m| m.1), fl, zone);
            let late = since.is_none_or(|s| {
                at.is_some_and(|a| zone.wall(a) >= zone.wall(s) - chrono::Duration::seconds(5))
            });
            let body = crate::livesend::peer_body(&rec.v).map(squash);
            if late
                && body.is_some_and(|b| {
                    let b: Vec<u16> = net_trim(&b).encode_utf16().collect();
                    b.starts_with(&want)
                })
            {
                return Some(true);
            }
        }
    }
    Some(false)
}

/// `<command-name>\s*(/[^<\s]+)\s*</command-name>` as `-match` reads it
/// (case-blind), and `(?s)<command-args>(.*?)</command-args>`.
static CMD_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<command-name>\s*(/[^<\s]+)\s*</command-name>").expect("command-name regex")
});
static CMD_ARGS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)<command-args>(.*?)</command-args>").expect("command-args regex")
});

// ---------------------------------------------------------------- last turn

/// The last turn of a transcript, as [last_turn] answers it. The overlay
/// collector's `cutoff::Last` is this type.
#[derive(Clone, Debug, PartialEq)]
pub struct Last {
    /// `Uuid`
    pub uuid: String,
    pub limit: bool,
    pub overloaded: bool,
    /// `ResetsAt`
    pub resets_at: Option<Instant>,
    /// `At`
    pub at: Option<Instant>,
    /// `Cwd`
    pub cwd: Option<String>,
    /// `Type`, `[string]`
    pub kind: String,
    /// `Text`: the string content, or the `text` parts joined by a space
    pub text: String,
    /// `StopReason`, `[string]`
    pub stop_reason: String,
}

/// What the auto streak takes of a last turn: the caller's closure gives it.
impl From<&Last> for crate::autostreak::Last {
    fn from(l: &Last) -> Self {
        crate::autostreak::Last {
            limit: l.limit,
            overloaded: l.overloaded,
            uuid: l.uuid.clone(),
            at: l.at,
        }
    }
}

static LIMIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)hit your .*limit|usage limit").expect("limit regex"));
static OVERLOAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(OVERLOAD_RX).expect("overload regex"));
/// `"cwd":"..."` of a transcript line: group 1 is the escaped value.
pub static CWD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""cwd"\s*:\s*"((?:[^"\\]|\\.)*)""#).expect("cwd regex"));
static JSON_STR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^((?:[^"\\]|\\.)*)""#).expect("json string regex"));

/// `$o.error -eq 'rate_limit'` as an `if` sees it.
fn rate_limit(v: Option<&Value>) -> bool {
    match v {
        Some(Value::String(s)) => json::ieq(s, "rate_limit"),
        Some(Value::Bool(b)) => *b,
        Some(Value::Array(a)) => a.iter().any(|x| rate_limit(Some(x))),
        _ => false,
    }
}

/// The text as the patterns see it: .NET's character classes made ASCII
/// ([stand_in]), but for the line feed, which `.` does not match.
fn rx_text(t: &str) -> String {
    t.split('\n').map(stand_in).collect::<Vec<_>>().join("\n")
}

/// The text of a JSON string taken from a file, unescaped; the text itself
/// where it holds no backslash or does not parse.
pub fn unescape_json(raw: &str, fl: Flavour) -> String {
    if !raw.contains('\\') {
        return raw.to_string();
    }
    match parse_tolerant_in(format!("\"{raw}\"").as_bytes(), fl).value {
        Some(Value::String(s)) => s,
        Some(other) => to_ps_string(Some(&other)),
        None => raw.to_string(),
    }
}

/// Every `"cwd"` in `text`, unescaped, in file order, the empty ones left
/// out.
pub fn cwds(text: &str, fl: Flavour) -> Vec<String> {
    CWD.captures_iter(text)
        .map(|c| unescape_json(&c[1], fl))
        .filter(|v| !v.is_empty())
        .collect()
}

/// The last of [cwds] in `text`.
fn last_cwd(text: &str, fl: Flavour) -> Option<String> {
    CWD.captures_iter(text)
        .map(|c| unescape_json(&c[1], fl))
        .filter(|v| !v.is_empty())
        .last()
}

/// `FromUnixTimeSeconds(..).LocalDateTime` as epoch ms again: a local time
/// past .NET's year 1 or 9999 is held at that end, which shifts the instant by
/// the zone's offset.
fn local_ms(ms: i64, zone: Zone) -> i64 {
    let max = NaiveDate::from_ymd_opt(9999, 12, 31)
        .and_then(|d| d.and_hms_milli_opt(23, 59, 59, 999))
        .expect("the last day of year 9999");
    let min = NaiveDate::from_ymd_opt(1, 1, 1)
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .expect("the first day of year 1");
    let wall = DateTime::<Utc>::from_timestamp_millis(ms).map(|t| zone.wall(t));
    match wall {
        Some(w) if w > max => zone.instant_of(&max).timestamp_millis(),
        Some(w) if w < min => zone.instant_of(&min).timestamp_millis(),
        _ => ms,
    }
}

/// The last record carrying a message,
/// looked for in a 64 KB, a 256 KB and a 4 MB window from the end. None where
/// there is none or the file will not open; Err where a value in the record
/// cannot be cast (which PowerShell lets throw).
// Deferred: DEFERRED.md "The post-run's transcript readers"
pub fn last_turn(path: &Path, fl: Flavour, zone: Zone) -> Result<Option<Last>, String> {
    let Ok(md) = std::fs::metadata(path) else {
        return Ok(None);
    };
    let len = md.len();
    for size in [65536u64, 262144, 4194304] {
        let Some(t) = read_tail(path, size, fl) else {
            return Ok(None);
        };
        if t.is_empty() {
            return Ok(None);
        }
        let cut = size < len;
        let mut end = t.len() as isize;
        while end >= 0 {
            let nl = if end > 0 {
                lf_back(&t, end as usize - 1).map(|i| i as isize)
            } else {
                None
            };
            if nl.is_none() && cut {
                break;
            }
            let s = nl.map_or(0, |i| i as usize + 1);
            let e = end as usize;
            end = nl.unwrap_or(-1);
            if !t[s..e].contains("\"message\":") {
                continue;
            }
            // the request Claude Code is waiting on, its messages written again
            // after the turn's own records: no turn, and long (600 KB seen)
            if t[s..e].starts_with("{\"type\":\"api-request-blob\"") {
                continue;
            }
            let line = net_trim(t[s..e].trim_start_matches('\u{FEFF}'));
            if let Some(last) = turn_of(line, &t, cut, size, path, fl, zone)? {
                return Ok(Some(last));
            }
        }
        if size >= len {
            break;
        }
    }
    Ok(None)
}

/// One line as a turn: None where the walk goes on past it.
fn turn_of(
    line: &str,
    window: &str,
    cut: bool,
    size: u64,
    path: &Path,
    fl: Flavour,
    zone: Zone,
) -> Result<Option<Last>, String> {
    let Some(mut rec) = Rec::parse(line.as_bytes(), fl, zone) else {
        return Ok(None);
    };
    let v = rec.v.clone();
    let Some((mk, msg)) = member(&v, "message") else {
        return Ok(None);
    };
    if !truthy(Some(msg)) || truthy(member(&v, "isSidechain").map(|m| m.1)) {
        return Ok(None);
    }
    // a line Claude Code writes itself when a tab opens or a background task
    // ends (origin.kind task-notification): not the chat going on
    if let Some((_, o)) = member(&v, "origin")
        && let Some((_, Value::String(k))) = member(o, "kind")
        && json::ieq(k, "task-notification")
    {
        return Ok(None);
    }
    let text = match member(msg, "content") {
        Some((ck, c)) => {
            let ptr = format!("{}{}", step(mk), step(ck));
            match c {
                Value::String(s) if rec.is_string_at(&ptr, c) => s.clone(),
                _ => typed_parts(&mut rec, &ptr, c, "text"),
            }
        }
        None => String::new(),
    };
    let api = truthy(member(&v, "isApiErrorMessage").map(|m| m.1));
    let rx = rx_text(&text);
    let limit = rate_limit(member(&v, "error").map(|m| m.1)) || (api && LIMIT.is_match(&rx));
    let mut over = false;
    if !limit && api {
        let status = member(&v, "apiErrorStatus").map(|m| m.1);
        over = match status.filter(|s| truthy(Some(s))) {
            Some(s) => to_int(s, "System.Int32", i32::MIN as i64, i32::MAX as i64, fl)? >= 500,
            None => false,
        } || OVERLOAD.is_match(&rx);
    }
    let mut resets_at = None;
    if let Some((_, q)) = member(&v, "quotaLimits")
        && truthy(Some(q))
        && let Some((_, r)) = member(q, "resetsAt")
        && truthy(Some(r))
    {
        let secs = to_int(r, "System.Int64", i64::MIN, i64::MAX, fl)?;
        if !(-62_135_596_800..=253_402_300_799).contains(&secs) {
            return Err(
                "Exception calling \"FromUnixTimeSeconds\" with \"1\" argument(s): \
                \"Valid values are between -62135596800 and 253402300799, inclusive.\""
                    .into(),
            );
        }
        resets_at = DateTime::<Utc>::from_timestamp_millis(local_ms(secs * 1000, zone));
    }
    let cwd = match member(&v, "cwd") {
        Some((_, c)) if truthy(Some(c)) => Some(to_ps_string(Some(c))),
        _ => {
            let mut found = last_cwd(window, fl);
            if found.is_none() && cut && size < 262144 {
                found = read_tail(path, 262144, fl).and_then(|w| last_cwd(&w, fl));
            }
            found
        }
    };
    Ok(Some(Last {
        uuid: to_ps_string(member(&v, "uuid").map(|m| m.1)),
        limit,
        overloaded: over,
        resets_at,
        at: date_of_in(member(&v, "timestamp").map(|m| m.1), fl, zone),
        cwd,
        kind: to_ps_string(member(&v, "type").map(|m| m.1)),
        text,
        stop_reason: to_ps_string(member(msg, "stop_reason").map(|m| m.1)),
    }))
}

// ---------------------------------------------------------------- title

/// The raw text of the last `"key":"` (either spacing) up to its closing
/// quote.
pub fn get_json_string(text: &str, key: &str) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let mut best: Option<(usize, usize)> = None;
    for anchor in [format!("\"{key}\":\""), format!("\"{key}\": \"")] {
        if let Some(i) = text.rfind(&anchor)
            && best.is_none_or(|(b, _)| i > b)
        {
            best = Some((i, anchor.len()));
        }
    }
    let (i, n) = best?;
    JSON_STR.captures(&text[i + n..]).map(|c| c[1].to_string())
}

/// The title the claude `Describe` gives a chat when it is Claude's own - the
/// rename (`customTitle`) or the AI's (`aiTitle`) in the tail or head of the
/// transcript, else the panel's sidecar `<id>/custom-title.json` - as
/// one line, cut to width. None where there is none (the
/// first prompt is no title of Claude's) or the file will not read.
// Deferred: DEFERRED.md "The post-run's transcript readers"
pub fn claude_title(path: &Path, fl: Flavour) -> Option<String> {
    let chunk = read_chunk_in(path, 524_288, fl)?;
    let mut title = String::new();
    for key in ["customTitle", "aiTitle"] {
        for t in [&chunk.tail, &chunk.head] {
            if title.is_empty() {
                title = get_json_string(t, key).unwrap_or_default();
            }
        }
    }
    if !title.is_empty() {
        title = unescape_json(&title, fl);
    }
    if title.is_empty() {
        let id = path.file_stem()?.to_string_lossy().into_owned();
        let side = path.parent()?.join(id).join("custom-title.json");
        if let Ok(bytes) = std::fs::read(side)
            && let Some(Value::Object(o)) = parse_tolerant_in(&bytes, fl).value
            && let Some((_, Value::String(s))) = member(&Value::Object(o), "customTitle")
        {
            title = s.clone();
        }
    }
    if title.is_empty() {
        return None;
    }
    let t = crate::title::format_title(&title, 60);
    (!t.is_empty()).then_some(t)
}

// ---------------------------------------------------------------- unlisted

/// How much of a transcript's head and tail the listed check reads.
pub const SPAN: u64 = 65536;

/// The entrypoints Claude Code leaves out of its chat list.
pub use crate::live::background::SDK_ENTRYPOINTS;

/// The text of the JSON string that starts at byte `at`, just past its opening
/// quote, up to the closing one, and the index of that quote: decoded as JSON
/// where it holds a `\`, raw otherwise (and raw where the decoding fails).
/// None where the text ends first.
fn string_at(text: &str, at: usize) -> Option<(String, usize)> {
    let b = text.as_bytes();
    let mut i = at;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'"' => {
                let raw = &text[at..i];
                let v = if raw.contains('\\') {
                    let quoted = format!("\"{raw}\"");
                    match parse_tolerant_in(quoted.as_bytes(), Flavour::Desktop).value {
                        Some(Value::String(s)) => s,
                        _ => raw.to_string(),
                    }
                } else {
                    raw.to_string()
                };
                return Some((v, i));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// [string_at] without the closing quote's index, for the overlay
/// collector's vector of it.
pub fn json_string_at(text: &str, at: usize) -> Option<String> {
    string_at(text, at).map(|(v, _)| v)
}

/// The first `"entrypoint"` value in the text, or with `last` the last one,
/// found by its key with or without a space after the colon. None for none,
/// Some("") for an empty one.
pub fn entrypoint_in(text: &str, last: bool) -> Option<String> {
    let mut found = None;
    let mut at: Option<usize> = None;
    for key in ["\"entrypoint\":\"", "\"entrypoint\": \""] {
        let mut from = 0;
        while let Some(i) = text[from..].find(key).map(|n| n + from) {
            // a truncated value ends this form's search
            let Some((v, end)) = string_at(text, i + key.len()) else {
                break;
            };
            if !last {
                return Some(v);
            }
            if at.is_none_or(|a| i > a) {
                found = Some(v);
                at = Some(i);
            }
            from = end + 1;
        }
    }
    found
}

/// Why Claude Code leaves a chat out of its lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unlisted {
    Listed,
    /// the head's entrypoint is an SDK's, which nothing added at the end changes
    Head,
    /// the head names none and the tail's last is an SDK's, which one line
    /// more mends
    Tail,
}

/// Whether Claude Code lists a chat, by its first and last 64 KB. The match
/// is case-sensitive.
// Deferred: DEFERRED.md "New chats Claude Code never lists"
pub fn unlisted_why(head: &str, tail: &str) -> Unlisted {
    let sdk = |e: &str| SDK_ENTRYPOINTS.contains(&e);
    if let Some(h) = entrypoint_in(head, false) {
        return if sdk(&h) {
            Unlisted::Head
        } else {
            Unlisted::Listed
        };
    }
    match entrypoint_in(tail, true) {
        Some(t) if sdk(&t) => Unlisted::Tail,
        _ => Unlisted::Listed,
    }
}

/// A transcript's first and last 64 KB.
pub struct HeadTail {
    pub head: String,
    pub tail: String,
    pub len: u64,
}

/// A transcript's first and last 64 KB as Claude Code reads them (the tail is
/// the head where the file is no bigger), with its length. None where it
/// cannot be read. The file is opened as its writer allows ([open_read]).
pub fn head_tail(path: &Path) -> Option<HeadTail> {
    let mut f = open_read(path).ok()?;
    let len = f.metadata().ok()?.len();
    let read_at = |f: &mut std::fs::File, at: u64| -> Option<String> {
        f.seek(SeekFrom::Start(at)).ok()?;
        let mut buf = Vec::new();
        f.take(SPAN).read_to_end(&mut buf).ok()?;
        Some(String::from_utf8_lossy(&buf).into_owned())
    };
    let head = read_at(&mut f, 0)?;
    let tail = if len > SPAN {
        read_at(&mut f, len - SPAN)?
    } else {
        head.clone()
    };
    Some(HeadTail { head, tail, len })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc() -> Zone {
        Zone::Fixed(chrono::FixedOffset::east_opt(0).expect("an offset"))
    }

    #[test]
    fn a_codex_prompt_is_the_users_own_text() {
        let prompt = |role: &str, text: &str| {
            let line = serde_json::json!({ "payload": { "role": role,
                "content": [{ "type": "input_text", "text": text }] } })
            .to_string();
            codex_prompt(
                &mut Rec::parse(line.as_bytes(), Flavour::Desktop, utc()).expect("a record"),
                Flavour::Desktop,
            )
        };
        assert_eq!(
            prompt("User", "  two\n words ").as_deref(),
            Some("two words")
        );
        assert_eq!(
            prompt(
                "user",
                "# Context from my IDE setup:\n## My request for Codex:\nfix"
            )
            .as_deref(),
            Some("fix")
        );
        assert_eq!(prompt("assistant", "hi"), None);
        assert_eq!(prompt("user", "<environment_context>"), None);
        assert_eq!(prompt("user", "# AGENTS.md instructions"), None);
        assert_eq!(prompt("user", ""), None);
        // the two answers its callers treat their own way
        assert_eq!(prompt("user", "   ").as_deref(), Some(""));
        assert_eq!(prompt("user", "<\u{301}x").as_deref(), Some("<\u{301}x"));
    }

    #[test]
    fn a_timestamp_that_is_a_number_is_no_time() {
        // PowerShell casts it to a string and [datetime]::Parse throws on a
        // whole number (an epoch in s or ms, 20261019, 0, true), on both
        // editions: no time. (A 1.5 it reads as 5 January of this year;
        // nothing writes one: DEFERRED.md "Dates past the shapes the vectors pin".)
        for fl in [Flavour::Core, Flavour::Desktop] {
            let at = |ts: &str| {
                let line = format!(
                    r#"{{"type":"assistant","uuid":"u","timestamp":{ts},"message":{{"content":"x"}}}}"#
                );
                turn_of(&line, "", false, 0, Path::new(""), fl, utc())
                    .expect("a turn")
                    .expect("a record")
                    .at
            };
            assert!(at(r#""2026-10-19T10:00:00Z""#).is_some());
            for n in ["1760000000", "1760000000000", "20261019", "0", "true"] {
                assert_eq!(at(n), None, "{n}");
            }
        }
    }

    /// A transcript of `lines` in a sandbox of its own.
    fn transcript_of(name: &str, lines: &[&str]) -> std::path::PathBuf {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/core-transcript");
        std::fs::create_dir_all(&dir).expect("a sandbox");
        let f = dir.join(format!("{name}.jsonl"));
        std::fs::write(&f, lines.join("\n") + "\n").expect("a transcript");
        f
    }

    const ONE: &str = r#"{"type":"user","timestamp":"2026-10-19T10:00:00Z","message":{"content":"fix the build"}}"#;

    #[test]
    fn a_copilot_prompt_lands_by_its_content_and_not_by_the_date_line_before_it() {
        let f = transcript_of(
            "copilot",
            &[
                r#"{"type":"user.message","data":{"content":"PLAIN hello","transformedContent":"<current_datetime>2026-12-25T00:31:48.207+09:00</current_datetime>\n\nPLAIN hello"},"id":"bdc97be2","timestamp":"2026-12-24T15:31:48.208Z"}"#,
                r#"{"type":"assistant.message","data":{"content":"stub says PLAIN"},"timestamp":"2026-12-24T15:31:48.547Z"}"#,
            ],
        );
        let landed = |p: &str| prompt_landed(&f, p, None, "copilotcli", Flavour::Core, utc());
        assert!(landed("PLAIN hello"));
        assert!(!landed("stub says"));
        assert!(!landed("<current_datetime>"));
    }

    #[test]
    fn a_prompt_sent_into_the_open_chat_has_landed() {
        let f = transcript_of(
            "peer-landed",
            &[
                r#"{"type":"queue-operation","origin":{"kind":"peer","body":"not read yet"},"timestamp":"2026-12-24T15:31:40.000Z"}"#,
                r#"{"type":"user","message":{"content":"typed"},"timestamp":"2026-12-24T15:31:40.000Z"}"#,
                r#"{"type":"attachment","attachment":{"origin":{"kind":"peer","body":"fix  the\nbuild"}},"timestamp":"2026-12-24T15:31:48.000Z"}"#,
            ],
        );
        let at = |s: &str| {
            let t = DateTime::parse_from_rfc3339(s).unwrap();
            Some(t.with_timezone(&Utc))
        };
        let landed = |p: &str, since| prompt_landed(&f, p, since, "claude", Flavour::Core, utc());
        assert!(landed("fix the build", None));
        assert!(landed("fix the build", at("2026-12-24T15:31:30Z")));
        assert!(!landed("fix the build", at("2026-12-24T15:32:30Z")));
        assert!(!landed("not read yet", None));
    }

    #[test]
    fn a_list_of_one_is_its_record_in_either_edition_and_a_list_of_two_is_none() {
        let one = format!("[{ONE}]");
        let two = format!("[{ONE},{ONE}]");
        let f_one = transcript_of("list-of-one", &[&one]);
        let f_two = transcript_of("list-of-two", &[&two]);
        for fl in [Flavour::Core, Flavour::Desktop] {
            let judged =
                |f: &Path| prompt_landed_judged(f, "fix the build", None, Cli::Claude, fl, utc());
            let plain =
                |f: &Path, since| prompt_landed(f, "fix the build", since, "claude", fl, utc());
            let at = DateTime::parse_from_rfc3339("2026-10-19T10:00:00Z")
                .ok()
                .map(|t| t.with_timezone(&Utc));
            assert_eq!(judged(&f_one), Some(true), "{fl:?}");
            assert!(plain(&f_one, None), "{fl:?}");
            assert!(plain(&f_one, at), "{fl:?}");
            // a list of two: not judged by the step's reader, read as a
            // record with nothing in it by the other (no time, no words)
            assert_eq!(judged(&f_two), None, "{fl:?}");
            assert!(!plain(&f_two, None), "{fl:?}");
            assert!(!plain(&f_two, at), "{fl:?}");
        }
    }

    #[test]
    fn a_codex_payload_that_is_a_list_is_none_to_the_judge_and_empty_to_the_other() {
        let line = r#"{"role":"user","payload":[{"content":[{"type":"input_text","text":"fix the build"}]}]}"#;
        let f = transcript_of("codex-list-payload", &[line]);
        let (fl, z) = (Flavour::Core, utc());
        assert_eq!(
            prompt_landed_judged(&f, "fix the build", None, Cli::Codex, fl, z),
            None
        );
        assert!(!prompt_landed(&f, "fix the build", None, "codex", fl, z));
    }
}
