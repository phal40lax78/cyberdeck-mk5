//! What a finished CLI run was, read from its stream state and its process:
//! [Get-ChatqClaudeOutcome](src/queue.ps1) and
//! [Get-ChatqCodexOutcome](src/queue.ps1) with the probe's inputs (no refused,
//! unanswered or hook-denied ids), the three classifier patterns they add to
//! [stream]'s two, [ConvertFrom-ChatqLimitText](src/queue.ps1) on a fixed
//! grammar, and the text helpers they share ([excerpt], [auth_words],
//! [auth_detail]). Vector: native/vectors/probe.json (set run, limittext).
//!
//! [run] is [Get-ChatqRunOutcome](src/queue.ps1): the same outcome, once the
//! run has ended and the process and the files it left are read as well (the
//! hook's denials and the work cut off, [crate::runread]; the phone's answers;
//! the bridge that never came up). Vector: native/vectors/run-outcome.json.
//!
//! Where PowerShell throws a cast (`[int]`, `[int64]`, `FromUnixTimeSeconds`,
//! `AddMinutes`) a function says `Err`, and only where PowerShell's
//! short-circuit evaluation reaches it.
//!
//! A pattern runs as .NET runs it over the text's stand-in ([stream::stand_in]):
//! what each non-ASCII character is to `\s`, `\d` and `\b` is kept, and the
//! match is mapped back to the text's own characters. The stand-ins for a
//! letter and a digit differ from stream's, because these patterns hold the
//! letter `q` and the digits `4`, `0`, `1` and `3`: a letter is `j` and a
//! digit `9`, which no pattern here spells.

use crate::blockscan::{from_secs, ps_int32, ps_int64};
use crate::json::{self, PsVal, ieq, ps_string};
use crate::probe::{ProbeIo, Proc, Stopped};
use crate::replystate::PermitClosed;
use crate::runenv::Cli;
use crate::runread;
use crate::stream::{
    self, LIMIT_RX, OVERLOAD_RX, St, eq_true, field, get, is_true, parse, pipe, word_eq,
};
use crate::time::{Flavour, Instant, Zone};
use chrono::{Datelike, NaiveDate, NaiveTime, TimeDelta};
use regex::Regex;
use serde_json::Value;
use std::path::Path;
use std::sync::LazyLock;

/// `$script:ChatqNetworkRx` (src/queue.ps1): a CLI's words for a network
/// that dropped. tests/rx_sync.rs holds it to queue.ps1.
pub const NETWORK_RX: &str = "(?i)ECONNRESET|ETIMEDOUT|ECONNREFUSED|ENOTFOUND|EAI_AGAIN|socket hang up|Connection error|fetch failed|network error|stream disconnected|error sending request|Premature close|connection reset";

/// `$script:ChatqAuthRx` (src/queue.ps1): a CLI's words for a login it
/// turned down. tests/rx_sync.rs holds it to queue.ps1.
pub const AUTH_RX: &str = "(?i)OAuth token (has )?expired|invalid (api key|x-api-key|bearer token)|authentication_error|not logged in|please (run )?/login|401 Unauthorized|403 Forbidden";

/// `$script:ChatqCodexOverloadRx` (src/queue.ps1): Codex's words for a server
/// that cannot take the turn. tests/rx_sync.rs holds it to queue.ps1.
pub const CODEX_OVERLOAD_RX: &str = r"(?i)at capacity|high demand|Flex capacity unavailable|(unexpected status|last status:?)\s*5\d\d|\boverloaded\b|server_error";

/// `$script:ChatqCodexWriterRx` (src/queue.ps1): Codex's words for a thread
/// VS Code's Codex extension has loaded. tests/rx_sync.rs holds it to
/// queue.ps1.
pub const CODEX_WRITER: &str = "(?i)already has an active writer";

/// `$script:ChatqEllipsis`
const ELLIPSIS: &str = "\u{2026}";

fn rx(p: &str) -> Regex {
    Regex::new(p).expect("a valid pattern")
}

static LIMIT: LazyLock<Regex> = LazyLock::new(|| rx(LIMIT_RX));
static OVERLOAD: LazyLock<Regex> = LazyLock::new(|| rx(OVERLOAD_RX));
static NETWORK: LazyLock<Regex> = LazyLock::new(|| rx(NETWORK_RX));
static AUTH: LazyLock<Regex> = LazyLock::new(|| rx(AUTH_RX));
static CODEX_OVERLOAD: LazyLock<Regex> = LazyLock::new(|| rx(CODEX_OVERLOAD_RX));
/// `limit reached\|(\d{9,})`, which `-match` reads without regard to case.
static LEGACY: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)limit reached\|(\d{9,})"));
static CODEX_WRITER_RE: LazyLock<Regex> = LazyLock::new(|| rx(CODEX_WRITER));
static CODEX_LIMIT: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)usage limit|hit your .*limit"));
static OWN_ERROR: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)^\s*(?:Error|ERROR):\s*\S"));
static OWN_PREFIX: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)^\s*(?:Error|ERROR):\s*"));
static MESSAGE: LazyLock<Regex> =
    LazyLock::new(|| rx(r#"(?i)"message"\s*:\s*("(?:[^"\\]|\\.)*")"#));
static STATUS_CODE: LazyLock<Regex> =
    LazyLock::new(|| rx(r"(?i)(?:API Error|status):?\s*(\d{3})\b"));
static TRY_AGAIN: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)try again (?:at|in) ([^.\n]+)"));
static ORDINAL: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)(\d+)(st|nd|rd|th)"));
static RELATIVE: LazyLock<Regex> = LazyLock::new(|| rx(r"(?i)^(\d+)\s*(minute|min|hour|hr|day)s?"));
static FENCE: LazyLock<Regex> = LazyLock::new(|| rx(r"```[\s\S]*?```"));
static PARAGRAPH: LazyLock<Regex> = LazyLock::new(|| rx(r"\r?\n\s*\r?\n"));
static HEADER: LazyLock<Regex> = LazyLock::new(|| rx(r"(?m)^\s*#+\s*"));
/// `(?m)^AGY_ERROR:\s*(\{.*\})\s*$`: the line agy's stderr ends a failed run
/// on, a JSON `{short_error, status, reason}`.
static AGY_ERROR: LazyLock<Regex> = LazyLock::new(|| rx(r"(?m)^AGY_ERROR:\s*(\{.*\})\s*$"));
static LINE_BREAK: LazyLock<Regex> = LazyLock::new(|| rx(r"\r?\n"));
/// `MMM d, yyyy h:mm tt`, the date Codex prints for another day, ASCII only.
static DATE_TIME: LazyLock<Regex> = LazyLock::new(|| {
    rx(r"^([A-Za-z]{3}) ([0-9]{1,2}), ([0-9]{4}) ([0-9]{1,2}):([0-9]{2}) ([AaPp][Mm])$")
});
/// `h:mm tt`, the time Codex prints for the same day.
static TIME_ONLY: LazyLock<Regex> = LazyLock::new(|| rx(r"^([0-9]{1,2}):([0-9]{2}) ([AaPp][Mm])$"));

/// `$script:ChatqHookDenyRx` (src/queue.ps1): a tool result's text that says
/// a hook denied the call. tests/rx_sync.rs holds it to queue.ps1.
pub const HOOK_DENY_RX: &str = r"(?i)^(Error: )?PreToolUse:\S+ hook error";

/// [Test-ChatqPermitStartFailed](src/permit.ps1)'s pattern, inline there: the
/// words a run that never reached the bridge ends with.
const PERMIT_START_RX: &str = r"(?i)chatqpermit|permission[ -]prompt[ -]tool";

static HOOK_DENY: LazyLock<Regex> = LazyLock::new(|| rx(HOOK_DENY_RX));
static PERMIT_START: LazyLock<Regex> = LazyLock::new(|| rx(PERMIT_START_RX));

/// What the outcome reads of the clock, the zone and the log: the reset
/// Codex says in prose is a wall time in the local zone. Every
/// [ProbeIo](crate::probe::ProbeIo) is one; so is a run's post-run world.
pub trait LimitClock {
    fn now(&mut self) -> Instant;
    fn zone(&self) -> Zone;
    fn flavour(&self) -> Flavour;
    /// One line for chatqd.log.
    fn log(&mut self, line: &str);
}

impl<T: ProbeIo + ?Sized> LimitClock for T {
    fn now(&mut self) -> Instant {
        ProbeIo::now(self)
    }
    fn zone(&self) -> Zone {
        ProbeIo::zone(self)
    }
    fn flavour(&self) -> Flavour {
        ProbeIo::flavour(self)
    }
    fn log(&mut self, line: &str) {
        ProbeIo::log(self, line);
    }
}

/// A run's outcome: PowerShell's outcome object, each field as the run's
/// end and the probe read it. `kind` is `done`, `limited`, `overloaded`,
/// `auth`, `network`, `needs-input` or `failed`. The last four fields are
/// the ones PowerShell adds to the object only where it has them
/// (`Set-ChatqProp` or `$o['note']`): None, and false for `permitFailed`,
/// where it has not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub kind: &'static str,
    pub reason: Option<String>,
    /// [excerpt] of the reply, 300 wide
    pub excerpt: String,
    /// The reply ends on a question ([asks])
    pub asks: bool,
    /// What the run was denied: the stream's own tools, or the denial
    /// list's names
    pub denied: Vec<String>,
    /// `turns`, `durationMs`, `costUsd` and `model`, as the result and the
    /// init line hold them (null where the run has no result)
    pub turns: Value,
    pub duration_ms: Value,
    pub cost_usd: Value,
    pub model: Value,
    /// `resetsAt`
    pub resets_at: Option<Instant>,
    /// `limitType`
    pub limit_type: Option<String>,
    /// Replies before it broke: a run that got nowhere counts toward the cap
    pub assistant: i64,
    pub detail: Option<String>,
    /// `note`: background work a deadline cut off, then what the run's
    /// end adds to it ([run])
    pub note: Option<String>,
    /// `youDenied`: the denials every one of which the phone refused
    pub you_denied: Option<Vec<String>>,
    /// `hookDenied`: the denials a hook made
    pub hook_denied: Option<Vec<String>>,
    /// `permitFailed`: the bridge never came up
    pub permit_failed: bool,
    /// `denied` was set from the denials' names (`$o.denied = $names`), not
    /// from the stream's own list: where it holds one name, the job file
    /// has it as that string
    pub denied_named: bool,
}

/// What a PowerShell function returns as a list: one name comes out of its
/// output pipeline as the string, so `$names` is a string in the job file
/// where it holds one.
fn unrolled(names: &[String]) -> Value {
    match names {
        [one] => one.clone().into(),
        _ => names.to_vec().into(),
    }
}

impl Outcome {
    /// The outcome as the post-run reads it (`$out`): the thirteen fields,
    /// and the four PowerShell adds only where it has them.
    pub fn to_json(&self) -> Value {
        let mut m = serde_json::Map::new();
        m.insert("kind".into(), self.kind.into());
        m.insert("reason".into(), self.reason.clone().into());
        m.insert("excerpt".into(), self.excerpt.clone().into());
        m.insert("asks".into(), self.asks.into());
        m.insert(
            "denied".into(),
            if self.denied_named {
                unrolled(&self.denied)
            } else {
                self.denied.clone().into()
            },
        );
        m.insert("turns".into(), self.turns.clone());
        m.insert("durationMs".into(), self.duration_ms.clone());
        m.insert("costUsd".into(), self.cost_usd.clone());
        m.insert("model".into(), self.model.clone());
        m.insert(
            "resetsAt".into(),
            self.resets_at.map(crate::time::stamp_utc).into(),
        );
        m.insert("limitType".into(), self.limit_type.clone().into());
        m.insert("assistant".into(), self.assistant.into());
        m.insert("detail".into(), self.detail.clone().into());
        if let Some(n) = &self.note {
            m.insert("note".into(), n.clone().into());
        }
        if let Some(d) = &self.you_denied {
            m.insert("youDenied".into(), unrolled(d));
        }
        if let Some(d) = &self.hook_denied {
            m.insert("hookDenied".into(), unrolled(d));
        }
        if self.permit_failed {
            m.insert("permitFailed".into(), true.into());
        }
        Value::Object(m)
    }

    /// `[ordered]@{ kind = $null; ... }` of a run's end, before it says what
    /// it was.
    fn new(excerpt: String, assistant: i64) -> Outcome {
        Outcome {
            kind: "",
            reason: None,
            excerpt,
            asks: false,
            denied: Vec::new(),
            turns: Value::Null,
            duration_ms: Value::Null,
            cost_usd: Value::Null,
            model: Value::Null,
            resets_at: None,
            limit_type: None,
            assistant,
            detail: None,
            note: None,
            you_denied: None,
            hook_denied: None,
            permit_failed: false,
            denied_named: false,
        }
    }

    /// The object, ended: `kind` and `reason` set.
    fn end(mut self, kind: &'static str, reason: Option<String>) -> Outcome {
        self.kind = kind;
        self.reason = reason;
        self
    }
}

// --- text as .NET reads it ------------------------------------------------

/// A text and its stand-in, which a pattern runs over; a match is a range of
/// the text's own characters.
struct Net {
    chars: Vec<char>,
    stand: String,
}

/// One match: each group's range, in characters.
struct Caps<'a> {
    net: &'a Net,
    at: Vec<Option<(usize, usize)>>,
}

impl Net {
    fn new(t: &str) -> Net {
        let stand = stream::stand_in(t)
            .chars()
            .zip(t.chars())
            .map(|(s, o)| match (o.is_ascii(), s) {
                (false, 'q') => 'j',
                (false, '0') => '9',
                _ => s,
            })
            .collect();
        Net {
            chars: t.chars().collect(),
            stand,
        }
    }

    fn is_match(&self, re: &Regex) -> bool {
        re.is_match(&self.stand)
    }

    fn caps(&self, re: &Regex) -> Option<Caps<'_>> {
        re.captures(&self.stand).map(|m| self.of(&m))
    }

    fn of(&self, m: &regex::Captures) -> Caps<'_> {
        Caps {
            net: self,
            at: m.iter().map(|g| g.map(|g| (g.start(), g.end()))).collect(),
        }
    }

    /// `-replace`: every match of `re`, each by what `with` makes of it.
    fn sub(&self, re: &Regex, with: impl Fn(&Caps) -> String) -> String {
        let mut out = String::new();
        let mut last = 0;
        for m in re.captures_iter(&self.stand) {
            let c = self.of(&m);
            let (a, b) = c.at[0].expect("group 0");
            out.extend(&self.chars[last..a]);
            out.push_str(&with(&c));
            last = b;
        }
        out.extend(&self.chars[last..]);
        out
    }
}

impl Caps<'_> {
    /// Group `i` as the text spells it; "" for one that did not take part.
    fn text(&self, i: usize) -> String {
        self.at
            .get(i)
            .copied()
            .flatten()
            .map(|(a, b)| self.net.chars[a..b].iter().collect())
            .unwrap_or_default()
    }

    /// Where group `i` begins and ends, in UTF-16 code units, as .NET's
    /// `Index` and `Length` count them.
    fn units(&self, i: usize) -> (usize, usize) {
        let (a, b) = self.at[i].expect("group");
        let u = |cs: &[char]| cs.iter().map(|c| c.len_utf16()).sum::<usize>();
        let start = u(&self.net.chars[..a]);
        (start, u(&self.net.chars[a..b]))
    }
}

/// `.Length` of a .NET string.
fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `.Substring(0, n)` of a .NET string. A cut through a surrogate pair leaves
/// half of it, which a Rust string cannot hold: it is U+FFFD, as writing it
/// out as UTF-8 makes it.
fn head(s: &str, n: usize) -> String {
    String::from_utf16_lossy(&s.encode_utf16().take(n).collect::<Vec<u16>>())
}

/// `.Substring(from)`, with the same cut.
fn tail(s: &str, from: usize) -> String {
    String::from_utf16_lossy(&s.encode_utf16().skip(from).collect::<Vec<u16>>())
}

/// `-replace '\s+', ' '` then `.Trim()`.
fn collapse(s: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in s.chars() {
        if c.is_whitespace() {
            if !gap {
                out.push(' ');
            }
            gap = true;
        } else {
            out.push(c);
            gap = false;
        }
    }
    out.trim().to_string()
}

/// `$St.Failed`, `$St.TurnFailed` and the like as `if ($x)` takes them.
fn said(s: &Option<String>) -> bool {
    s.as_deref().is_some_and(|s| !s.is_empty())
}

/// Get-ChatqExcerpt: the end of a reply, where the summary or the question
/// is, up to `max` characters, fences and headers dropped, cut on a paragraph.
pub fn excerpt(text: &str, max: usize) -> String {
    if text.is_empty() {
        return String::new();
    }
    let t = FENCE.replace_all(text, " ");
    let paras: Vec<String> = PARAGRAPH
        .split(&t)
        .map(|p| collapse(&HEADER.replace_all(p, "")))
        .filter(|p| !p.is_empty())
        .collect();
    let Some(last) = paras.last() else {
        return String::new();
    };
    let mut out = String::new();
    for p in paras.iter().rev() {
        let next = if out.is_empty() {
            p.clone()
        } else {
            format!("{p} / {out}")
        };
        if units(&next) > max {
            break;
        }
        out = next;
    }
    if out.is_empty() {
        out = format!(
            "{}{ELLIPSIS}",
            head(last, max.saturating_sub(1).min(units(last)))
        );
    }
    out
}

/// Get-ChatqAuthWords: what the CLI said when it turned the login down, the
/// API's own message when the error carries one, else the text itself, cut
/// short. `status` is the error's code, None where PowerShell's is false.
/// `fl` reads the message's JSON string as its PowerShell does.
pub fn auth_words(text: &str, status: Option<&str>, fl: Flavour) -> String {
    let t = collapse(text);
    let net = Net::new(&t);
    let mut msg = net
        .caps(&MESSAGE)
        .and_then(|c| parse(&c.text(1), fl))
        .map(|v| ps_string(&v, fl))
        .unwrap_or_default();
    if !msg.is_empty() {
        // Claude prints "API Error: 401", Codex "unexpected status 401"
        let code = match status {
            Some(s) => Some(s.to_string()),
            None => net.caps(&STATUS_CODE).map(|c| c.text(1)),
        };
        if let Some(code) = code {
            msg = format!("{msg} ({code})");
        }
    } else {
        // log noise ahead of the refusal would crowd it out of the cut below
        msg = match net.caps(&AUTH) {
            Some(c) => {
                let (index, length) = c.units(0);
                if index + length > 159 {
                    format!("{ELLIPSIS}{}", tail(&t, index))
                } else {
                    t.clone()
                }
            }
            None => t.clone(),
        };
    }
    if msg.is_empty() {
        msg = match status {
            Some(s) => format!("API Error {s}"),
            None => "no reason given".into(),
        };
    }
    if units(&msg) > 160 {
        msg = format!("{}{ELLIPSIS}", head(&msg, 159));
    }
    msg
}

/// Get-ChatqAuthDetail: the error text whole, on one line, for the log.
pub fn auth_detail(text: &str) -> String {
    let t = collapse(text);
    if units(&t) > 1000 {
        format!("{}{ELLIPSIS}", head(&t, 999))
    } else {
        t
    }
}

// --- Claude ---------------------------------------------------------------

/// `$St.Result`: the last result line, read as the PowerShell `fl` reads it.
pub(crate) fn result_of(st: &St, fl: Flavour) -> Option<PsVal> {
    st.result.as_deref().and_then(|l| parse(l, fl))
}

/// `$st.Result -and -not $st.Result.is_error`: the run ended in a result,
/// and a good one.
pub fn good_result(st: &St, fl: Flavour) -> bool {
    result_of(st, fl).is_some_and(|r| is_true(&r) && !is_true(&get(&r, "is_error")))
}

/// `$v -ne 'word'` in an `if`: a list keeps the items that differ, and is
/// true when it kept any.
pub(crate) fn ne_word(v: &PsVal, word: &str) -> bool {
    match v {
        PsVal::Arr(a) => a
            .iter()
            .any(|x| matches!(x, PsVal::Arr(_)) || !eq_true(x, word)),
        x => !eq_true(x, word),
    }
}

/// `[int64]` of a value the stream's JSON gave.
fn int64(v: &PsVal) -> Result<i64, String> {
    ps_int64(Some(&stream::to_value(v)))
}

/// `[int]` of the same.
fn int32(v: &PsVal) -> Result<i64, String> {
    ps_int32(&stream::to_value(v))
}

/// A tool's name with its file or command, as the denial list shows it:
/// the file's last part (`Split-Path -Leaf`: the folder a path ends on, past
/// its trailing separators; a drive's root and a `.` or `..` it would
/// resolve are not read as it does), or the command's first line, cut at 40.
/// The first three denials, the names among them each once.
fn denial_names(den: &[PsVal], fl: Flavour) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // Select-Object -Unique -First 3 takes three before it drops a repeat
    for d in den.iter().take(3) {
        let name = ps_string(&get(d, "tool_name"), fl);
        let input = get(d, "tool_input");
        let (file, command) = (get(&input, "file_path"), get(&input, "command"));
        let arg = if is_true(&file) {
            let f = ps_string(&file, fl);
            let f = f.trim_end_matches(['/', '\\']);
            f.rsplit(['/', '\\']).next().unwrap_or("").to_string()
        } else if is_true(&command) {
            ps_string(&command, fl)
                .split('\n')
                .next()
                .unwrap_or("")
                .to_string()
        } else {
            String::new()
        };
        let item = if arg.is_empty() {
            name
        } else if units(&arg) > 40 {
            format!("{name}({}{ELLIPSIS})", head(&arg, 40))
        } else {
            format!("{name}({arg})")
        };
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

/// What Get-ChatqClaudeOutcome is given besides the stream and the process:
/// the tool_use ids the phone refused and the ones nobody answered
/// ([Close-ChatqPermitRun](src/permit.ps1)'s), and the ones a hook denied
/// ([Find-ChatqHookDenials](src/queue.ps1)'s). A hook's deny asks nobody
/// anything: the turn reads the hook's words and goes on without the call.
#[derive(Clone, Copy, Debug, Default)]
pub struct Said<'a> {
    /// `-Refused`
    pub refused: &'a [String],
    /// `-NoAnswer`
    pub no_answer: &'a [String],
    /// `-HookDenied`
    pub hook_denied: &'a [String],
}

/// `$x -in $list` over strings: case-blind.
fn is_in(id: &str, list: &[String]) -> bool {
    list.iter().any(|x| ieq(x, id))
}

/// Get-ChatqClaudeOutcome as the probe asks it: no id of the phone's or a
/// hook's. See [claude_said].
pub fn claude(st: &St, proc: &Proc, fl: Flavour) -> Result<Outcome, String> {
    claude_said(st, proc, fl, Said::default())
}

/// Get-ChatqClaudeOutcome. Limited and overloaded come before failed, failed
/// before needs-input. `fl` is the PowerShell the stream's lines were read as
/// (the plan's `mode` is a parameter PowerShell's function never reads, and
/// is left out). A run whose every denial was the user's own Deny is done,
/// not waiting on them.
pub fn claude_said(st: &St, proc: &Proc, fl: Flavour, said_by: Said) -> Result<Outcome, String> {
    let res = result_of(st, fl);
    let has_res = res.as_ref().is_some_and(is_true);
    let field = |name: &str| res.as_ref().map_or(PsVal::Null, |r| get(r, name));
    let result_text = field("result");
    let text = if has_res && is_true(&result_text) {
        ps_string(&result_text, fl)
    } else {
        json::to_ps_string(Some(&st.last_text))
    };
    let mut o = Outcome::new(excerpt(&text, 300), st.assistant);
    // Select-Object -Unique: strings differing in case are two
    for d in &st.denied {
        if !o.denied.contains(d) {
            o.denied.push(d.clone());
        }
    }
    o.turns = stream::to_value(&field("num_turns"));
    o.duration_ms = stream::to_value(&field("duration_ms"));
    o.cost_usd = stream::to_value(&field("total_cost_usd"));
    o.model = st.model.clone();
    let is_error = is_true(&field("is_error"));
    let stderr = proc.std_err.as_str();
    let synthetic = st.synthetic_limit.as_deref().unwrap_or("");
    // A turn that ended well is not limited, whatever was said on the way: a
    // 'rejected' rate_limit_event also goes out when extra usage carries the
    // request, and the run then completes normally.
    let broke = !has_res || is_error;
    let legacy = legacy_digits(&format!("{text} {synthetic}"));
    let info = st
        .limit
        .as_deref()
        .and_then(|l| parse(l, fl))
        .map(|o| get(&o, "rate_limit_info"))
        .filter(is_true);
    let limited = broke
        && (info.is_some()
            || !synthetic.is_empty()
            || legacy.is_some()
            || (has_res && Net::new(&text).is_match(&LIMIT)));
    let status = field("api_error_status");
    let has_status = has_res && is_true(&status);
    let overloaded = broke && !limited && {
        said(&st.overloaded)
            || (has_status && int32(&status)? >= 500)
            || (has_res && Net::new(&text).is_match(&OVERLOAD))
            || (!has_res && Net::new(stderr).is_match(&OVERLOAD))
    };
    let stopped = proc.stopped.is_some();
    if overloaded && !stopped {
        let why = if said(&st.overloaded) {
            st.overloaded.clone().unwrap_or_default()
        } else if has_status {
            format!("API Error: {}", ps_string(&status, fl))
        } else {
            "API Error: overloaded".into()
        };
        return Ok(o.end("overloaded", Some(why)));
    }
    if limited {
        let why = if synthetic.is_empty() {
            "usage limit"
        } else {
            synthetic
        };
        let resets = info.as_ref().map(|i| get(i, "resetsAt"));
        if let Some(rs) = resets.filter(is_true) {
            o.resets_at = Some(from_secs(int64(&rs)?)?);
            let t = get(info.as_ref().expect("info"), "rateLimitType");
            o.limit_type = (t != PsVal::Null).then(|| ps_string(&t, fl));
        } else if let Some(l) = &legacy {
            o.resets_at = Some(from_secs(ps_int64(Some(&Value::String(l.clone())))?)?);
        }
        return Ok(o.end("limited", Some(why.into())));
    }
    // Not chatq's own stop (a deadline, a cancel): that is no network
    // trouble, and a job that ran for hours must not quietly run three
    // times more.
    if broke && !stopped {
        let err = format!("{text} {stderr}");
        let net = Net::new(&err);
        let refused = (has_status && matches!(int32(&status)?, 401 | 403)) || net.is_match(&AUTH);
        if refused {
            // $text may be the last reply, which is no part of the refusal
            let said = format!(
                "{} {stderr}",
                if has_res && is_error {
                    ps_string(&result_text, fl)
                } else {
                    String::new()
                }
            );
            let code = has_status.then(|| ps_string(&status, fl));
            o.detail = Some(auth_detail(&said));
            let why = format!("login refused: {}", auth_words(&said, code.as_deref(), fl));
            return Ok(o.end("auth", Some(why)));
        }
        if let Some(c) = net.caps(&NETWORK) {
            return Ok(o.end("network", Some(format!("network: {}", c.text(0)))));
        }
    }
    // The deadline after the turn itself had ended well: what print mode was
    // still waiting on was cut off, and the turn is done all the same. Only a
    // test's runTimeout gives a run one now; the note keeps the words of the
    // 4 h every run once had.
    let cut = proc.stopped == Some(Stopped::Timeout)
        && has_res
        && !is_error
        && eq_true(&field("subtype"), "success");
    if cut {
        o.note = Some("background work it started was cut off at the 4 h deadline".into());
    } else if let Some(s) = proc.stopped {
        return Ok(o.end("failed", Some(s.word().into())));
    }
    if !has_res {
        let err = collapse(stderr);
        let n = units(&err);
        let err = if n > 200 { tail(&err, n - 200) } else { err };
        let why = format!("no result (exit {}) {err}", proc.exit_code)
            .trim()
            .to_string();
        return Ok(o.end("failed", Some(why)));
    }
    let subtype = field("subtype");
    if eq_true(&subtype, "error_max_turns") {
        return Ok(o.end("needs-input", Some("stopped at the turn limit".into())));
    }
    if is_error || ne_word(&subtype, "success") {
        let why = format!("{}: {}", ps_string(&subtype, fl), excerpt(&text, 160));
        return Ok(o.end("failed", Some(why)));
    }
    // a result with no permission_denials at all is none, not one $null
    let mut den: Vec<PsVal> = pipe(field("permission_denials"))
        .into_iter()
        .filter(|d| *d != PsVal::Null)
        .collect();
    let id_of = |d: &PsVal| ps_string(&get(d, "tool_use_id"), fl);
    let hook: Vec<String> = said_by
        .hook_denied
        .iter()
        .filter(|h| !h.is_empty())
        .cloned()
        .collect();
    let by_hook = |d: &PsVal| is_true(&get(d, "tool_use_id")) && is_in(&id_of(d), &hook);
    let blocked: Vec<PsVal> = den.iter().filter(|d| by_hook(d)).cloned().collect();
    if !blocked.is_empty() {
        o.hook_denied = Some(denial_names(&blocked, fl));
        den.retain(|d| !by_hook(d));
    }
    if !den.is_empty() {
        let names = denial_names(&den, fl);
        // the phone said no to every one of them: that was the answer, the
        // run went on without them, and nothing waits on the user
        let ids: Vec<String> = den.iter().map(id_of).collect();
        if !said_by.refused.is_empty()
            && ids
                .iter()
                .all(|id| !id.is_empty() && is_in(id, said_by.refused))
        {
            o.asks = asks(&text, fl);
            o.denied = names.clone();
            o.denied_named = true;
            o.you_denied = Some(names);
            return Ok(o.end("done", None));
        }
        let mut why = format!("denied {}", names.join(", "));
        o.denied = names;
        o.denied_named = true;
        if !said_by.no_answer.is_empty()
            && ids
                .iter()
                .any(|id| !id.is_empty() && is_in(id, said_by.no_answer))
        {
            why.push_str(" - no answer from the phone");
        }
        return Ok(o.end("needs-input", Some(why)));
    }
    // A plan-mode run is done like any other: with --permission-prompts none
    // the CLI gives it no ExitPlanMode (nor AskUserQuestion), so there is no
    // plan card to approve - it replied, and the chat waits on a prompt as
    // after any turn.
    o.asks = asks(&text, fl);
    Ok(o.end("done", None))
}

/// The nine digits or more after `limit reached|`, in `text`.
fn legacy_digits(text: &str) -> Option<String> {
    Net::new(text).caps(&LEGACY).map(|c| c.text(1))
}

// --- Codex ----------------------------------------------------------------

/// Get-ChatqCodexOutcome. `io` gives the clock and the zone [limit_text]
/// reads a reset in, and takes its log line.
pub fn codex<I: LimitClock + ?Sized>(st: &St, proc: &Proc, io: &mut I) -> Result<Outcome, String> {
    let fl = io.flavour();
    let stopped = proc.stopped.is_some();
    let stderr = proc.std_err.as_str();
    let last = json::to_ps_string(Some(&st.last_text));
    let o = Outcome::new(excerpt(&last, 300), st.assistant);
    // a turn that completed is done, whatever retry notices came before it
    if st.turn_done && !said(&st.turn_failed) && !stopped {
        let mut o = o.end("done", None);
        o.asks = asks(&last, fl);
        return Ok(o);
    }
    let failed = st.failed.as_deref().unwrap_or("");
    let fail = format!("{failed} {stderr}");
    let net = Net::new(&fail);
    if net.is_match(&CODEX_LIMIT) {
        let mut o = o.end("limited", Some(collapse(failed)));
        o.resets_at = limit_text(&fail, io)?;
        return Ok(o);
    }
    if !stopped {
        // VS Code's Codex extension has this thread loaded: codex exits 1 at
        // once, before any turn. Held, and tried again - not a failed job.
        if net.is_match(&CODEX_WRITER_RE) {
            return Ok(o.end(
                "held",
                Some("VS Code's Codex extension has this chat open".into()),
            ));
        }
        if net.is_match(&AUTH) {
            let mut o = o.end(
                "auth",
                Some(format!("login refused: {}", auth_words(&fail, None, fl))),
            );
            o.detail = Some(auth_detail(&fail));
            return Ok(o);
        }
        // A 5xx or a model at capacity: the server's trouble. Read from what
        // the turn failed with, and from stderr only when it said nothing -
        // and then only from the lines that are the run's own fatal error
        // ("Error: ...", as codex exec ends on one). The rest of stderr is
        // codex's own log noise, which must never turn a run that failed
        // for another reason into a retry and its lane into an outage.
        let own = if said(&st.failed) {
            failed.to_string()
        } else {
            LINE_BREAK
                .split(stderr)
                .map(Net::new)
                .find(|l| l.is_match(&OWN_ERROR) && l.is_match(&CODEX_OVERLOAD))
                .map(|l| l.sub(&OWN_PREFIX, |_| String::new()))
                .unwrap_or_default()
        };
        if !own.is_empty() && Net::new(&own).is_match(&CODEX_OVERLOAD) {
            let why = collapse(&own);
            let why = if units(&why) > 200 {
                format!("{}{ELLIPSIS}", head(&why, 199))
            } else {
                why
            };
            return Ok(o.end("overloaded", Some(why)));
        }
        if let Some(c) = net.caps(&NETWORK) {
            return Ok(o.end("network", Some(format!("network: {}", c.text(0)))));
        }
    }
    if let Some(s) = proc.stopped {
        return Ok(o.end("failed", Some(s.word().into())));
    }
    if said(&st.failed) || !st.turn_done {
        let why = if said(&st.failed) {
            failed.to_string()
        } else {
            format!("no turn.completed (exit {})", proc.exit_code)
        };
        return Ok(o.end("failed", Some(collapse(&why))));
    }
    let mut o = o.end("done", None);
    o.asks = asks(&last, fl);
    Ok(o)
}

// --- Antigravity ----------------------------------------------------------

/// Get-ChatqAgyOutcome: what an `agy -p` run left. Done is a result of
/// SUCCESS and exit 0, both, needs-input where that result lists
/// `denied_actions`; anything else is failed, or a network drop,
/// with the result's error for the reason, else the stderr's `AGY_ERROR`
/// line, else its first line, else the exit code. A `--print-timeout` is its
/// own "timed out". No limited, auth or overloaded kind: agy's words for
/// those have not been seen (docs/antigravity-spec.md).
pub fn agy(st: &St, proc: &Proc, fl: Flavour) -> Result<Outcome, String> {
    // `$St.Result` is the line's `result` member (the stream keeps the line)
    let res = result_of(st, fl)
        .map(|l| field(&l, "result"))
        .filter(is_true);
    let response = res.as_ref().map(|r| field(r, "response"));
    let text = match response.filter(is_true) {
        Some(r) => ps_string(&r, fl),
        None => json::to_ps_string(Some(&st.last_text)),
    };
    let mut o = Outcome::new(excerpt(&text, 300), st.assistant);
    // duration_ms stays null: agy's duration_seconds on a resumed chat counts
    // from the chat's previous turn (45209 s for a 12 s run, seen 2026-12-18)
    if let Some(r) = &res {
        let n = field(r, "num_turns");
        if n != PsVal::Null {
            o.turns = int32(&n)?.into();
        }
    }
    let stopped = proc.stopped;
    if res
        .as_ref()
        .is_some_and(|r| word_eq(&ps_string(&field(r, "status"), fl), "SUCCESS"))
        && proc.exit_code == 0
        && stopped.is_none()
    {
        // what agy refused itself ({action, display_name}): the work was not
        // done, as a Claude run's permission_denials - seen 2026-12-18, agy
        // 1.6.0, a SUCCESS with an empty response
        let names = res.as_ref().map(|r| agy_denied(r, fl)).unwrap_or_default();
        if !names.is_empty() {
            let why = format!("denied {}", names.join(", "));
            o.denied = names;
            return Ok(o.end("needs-input", Some(why)));
        }
        let mut o = o.end("done", None);
        o.asks = asks(&text, fl);
        return Ok(o);
    }
    if let Some(s) = stopped {
        return Ok(o.end("failed", Some(s.word().into())));
    }
    let mut short = String::new();
    let mut why = String::new();
    if let Some(c) = Net::new(&proc.std_err).caps(&AGY_ERROR)
        && let Some(ae) = parse(&c.text(1), fl)
    {
        short = ps_string(&field(&ae, "short_error"), fl);
        if word_eq(&ps_string(&field(&ae, "reason"), fl), "print_timeout") {
            why = "timed out".into();
        }
    }
    if let Some(r) = &res
        && word_eq(
            &ps_string(&field(r, "finished_reason"), fl),
            "print_timeout",
        )
    {
        why = "timed out".into();
    }
    if why.is_empty() {
        let raw = if said(&st.failed) {
            st.failed.clone().unwrap_or_default()
        } else if !short.is_empty() {
            short
        } else {
            match LINE_BREAK
                .split(&proc.std_err)
                .find(|l| !l.trim_matches(trim_ws).is_empty())
            {
                Some(l) => l.trim_matches(trim_ws).to_string(),
                None => format!("no result (exit {})", proc.exit_code),
            }
        };
        let w = collapse(&raw);
        let w = if units(&w) > 200 {
            format!("{}{ELLIPSIS}", head(&w, 199))
        } else {
            w
        };
        if let Some(c) = Net::new(&w).caps(&NETWORK) {
            return Ok(o.end("network", Some(format!("network: {}", c.text(0)))));
        }
        why = w;
    }
    Ok(o.end("failed", Some(why)))
}

/// What a `copilot --output-format json` run left, the first that fits: held
/// (another process has the chat), limited (no reset time: the CLI names
/// none), auth, network, then done where the closing line and the process
/// both say exit 0 - needs-input where a tool was denied, but not in plan
/// mode, whose denials are the mode working - else failed, with the
/// session.error's message, else stderr's first line. `mode` is the run's.
pub fn copilot(st: &St, proc: &Proc, mode: &str, fl: Flavour) -> Result<Outcome, String> {
    let text = json::to_ps_string(Some(&st.last_text));
    let mut o = Outcome::new(excerpt(&text, 300), st.assistant);
    o.model = st.model.clone();
    if st.assistant != 0 {
        o.turns = st.assistant.into();
    }
    if let Some(r) = result_of(st, fl) {
        o.duration_ms = stream::to_value(&get(&field(&r, "usage"), "sessionDurationMs"));
    }
    let stopped = proc.stopped;
    let stderr = proc.std_err.as_str();
    let failed = st.failed.as_deref().unwrap_or("");
    let first = LINE_BREAK
        .split(stderr)
        .map(|l| l.trim_matches(trim_ws))
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    let short = |raw: &str| {
        let w = collapse(raw);
        if units(&w) > 200 {
            format!("{}{ELLIPSIS}", head(&w, 199))
        } else {
            w
        }
    };
    if stderr.contains("SessionInUseError")
        || stderr.contains("is in use by another Copilot process")
    {
        return Ok(o.end("held", Some("the chat is open in Copilot CLI".into())));
    }
    if st.limit.is_some() {
        return Ok(o.end("limited", Some(short(failed))));
    }
    let ok = result_of(st, fl).is_some_and(|r| ps_string(&field(&r, "exitCode"), fl) == "0")
        && proc.exit_code == 0
        && stopped.is_none();
    // stderr noise of a run that ended well is not the run's trouble
    if !ok && stopped.is_none() {
        if stderr.contains("No authentication information found")
            || st.turn_failed.as_deref() == Some("authentication")
        {
            let said = if failed.is_empty() { stderr } else { failed };
            let why = format!("login refused: {}", auth_words(said, None, fl));
            let mut o = o.end("auth", Some(why));
            o.detail = Some(auth_detail(&format!("{failed} {stderr}")));
            return Ok(o);
        }
        if let Some(c) = Net::new(&format!("{failed} {stderr}")).caps(&NETWORK) {
            return Ok(o.end("network", Some(format!("network: {}", c.text(0)))));
        }
    }
    if let Some(s) = stopped {
        return Ok(o.end("failed", Some(s.word().into())));
    }
    if ok {
        let mut names: Vec<String> = Vec::new();
        for n in &st.denied {
            if !names.contains(n) {
                names.push(n.clone());
            }
        }
        if !names.is_empty() && !mode.eq_ignore_ascii_case("plan") {
            let why = format!("denied {}", names.join(", "));
            o.denied = names;
            o.denied_named = true;
            return Ok(o.end("needs-input", Some(why)));
        }
        let mut o = o.end("done", None);
        o.asks = asks(&text, fl);
        return Ok(o);
    }
    let why = if !failed.is_empty() {
        short(failed)
    } else if !first.is_empty() {
        short(first)
    } else {
        format!("no result (exit {})", proc.exit_code)
    };
    Ok(o.end("failed", Some(why)))
}

/// Get-ChatqAgyDenied: what agy refused itself in a result (`res`, the
/// `result` member), each name once, the first three.
pub(crate) fn agy_denied(res: &PsVal, fl: Flavour) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    // Select-Object -Unique -First 3 takes three before it drops a repeat
    for d in pipe(field(res, "denied_actions"))
        .into_iter()
        .filter(|d| *d != PsVal::Null)
        .map(|d| {
            let n = ps_string(&get(&d, "display_name"), fl);
            if n.is_empty() {
                ps_string(&get(&d, "action"), fl)
            } else {
                n
            }
        })
        .filter(|n| !n.is_empty())
        .take(3)
    {
        if !names.contains(&d) {
            names.push(d);
        }
    }
    names
}

/// Test-ChatqAsks: a reply ending on a question - the alert says so, but it
/// is not treated as needs-input: most replies end on an offer ("want me to
/// also ...?"). The last line that is not blank, trailing `*`, `_` and `)`
/// off, ends on `?`, or on the full-width one.
/// Deferred: DEFERRED.md "PowerShell's culture compares, approximated"
pub fn asks(text: &str, fl: Flavour) -> bool {
    if text.is_empty() {
        return false;
    }
    // `-split '\r?\n'` and `.Trim()`: white space as .NET trims it
    let Some(last) = LINE_BREAK
        .split(text)
        .filter(|l| !l.trim_matches(trim_ws).is_empty())
        .last()
    else {
        return false;
    };
    let t = last.trim_end_matches(trim_ws);
    // EndsWith(string) compares by culture under en-US, which skips the
    // characters it ignores
    let q = |t: &str, end: char| t.chars().rev().find(|&c| !ignored(c, fl)) == Some(end);
    q(t.trim_end_matches(['*', '_', ')']), '?') || q(t, '\u{FF1F}')
}

/// `[char]::IsWhiteSpace`, which `Trim()` and `TrimEnd()` cut.
fn trim_ws(c: char) -> bool {
    c.is_whitespace()
}

/// What a culture compare skips as it reads a string from its end, in en-US:
/// pwsh 7's (ICU) controls, format characters and combining marks of the
/// scripts that join or shape text, and Windows PowerShell 5.1's (NLS) format
/// characters. As both answer for the characters the vectors name
/// (tests/vectors/run-outcome.ps1, "asks:"): NLS also skips every code point
/// its Unicode table has no character at, which is not listed here.
/// Deferred: DEFERRED.md "PowerShell's culture compares, approximated"
fn ignored(c: char, fl: Flavour) -> bool {
    let c = c as u32;
    let table = match fl {
        Flavour::Core => CORE_IGNORED,
        Flavour::Desktop => DESKTOP_IGNORED,
    };
    table.iter().any(|&(lo, hi)| (lo..=hi).contains(&c))
}

/// pwsh 7's: every code point `"Done?" + c` still ends with `?` for, in en-US
/// on this PC's ICU, but `?` itself.
#[rustfmt::skip]
const CORE_IGNORED: &[(u32, u32)] = &[
    (0x0000, 0x0008), (0x000E, 0x001F), (0x007F, 0x0084), (0x0086, 0x009F), (0x00AD, 0x00AD),
    (0x034F, 0x034F), (0x0488, 0x0489), (0x0591, 0x05AF), (0x05BD, 0x05BD), (0x05C4, 0x05C5),
    (0x0600, 0x0605), (0x0610, 0x061A), (0x061C, 0x061C), (0x0640, 0x0640), (0x06D6, 0x06DD),
    (0x06DF, 0x06E4), (0x06E7, 0x06E8), (0x06EA, 0x06ED), (0x070F, 0x070F), (0x0740, 0x0740),
    (0x0743, 0x0744), (0x0747, 0x074A), (0x07FA, 0x07FA), (0x0890, 0x0891), (0x0898, 0x089D),
    (0x08CA, 0x08E2), (0x08EA, 0x08EF), (0x08F3, 0x08F3), (0x0951, 0x0952), (0x0F18, 0x0F19),
    (0x0F35, 0x0F35), (0x0F37, 0x0F37), (0x0F3E, 0x0F3F), (0x0F86, 0x0F87), (0x0FC6, 0x0FC6),
    (0x17B4, 0x17B5), (0x17D3, 0x17D3), (0x180A, 0x180F), (0x1A7F, 0x1A7F), (0x1B6B, 0x1B73),
    (0x1CD0, 0x1CE8), (0x1CF4, 0x1CF4), (0x1CF7, 0x1CF9), (0x200B, 0x200F), (0x202A, 0x202E),
    (0x2060, 0x2064), (0x2066, 0x206F), (0x2D7F, 0x2D7F), (0xA670, 0xA672), (0xA8E0, 0xA8F1),
    (0xFE00, 0xFE0F), (0xFE21, 0xFE21), (0xFE23, 0xFE26), (0xFE28, 0xFE28), (0xFE2A, 0xFE2D),
    (0xFE2F, 0xFE2F), (0xFE73, 0xFE73), (0xFEFF, 0xFEFF), (0xFFF9, 0xFFFB), (0x102E0, 0x102E0),
    (0x10EFD, 0x10EFF), (0x110BD, 0x110BD), (0x110CD, 0x110CD), (0x11366, 0x1136C),
    (0x11370, 0x11374), (0x13430, 0x13440), (0x13447, 0x13455), (0x16FE4, 0x16FE4),
    (0x1BCA0, 0x1BCA3), (0x1CF00, 0x1CF2D), (0x1CF30, 0x1CF46), (0x1D165, 0x1D169),
    (0x1D16D, 0x1D182), (0x1D185, 0x1D18B), (0x1D1AA, 0x1D1AD), (0x1D242, 0x1D244),
    (0x1DA00, 0x1DA36), (0x1DA3B, 0x1DA6C), (0x1DA75, 0x1DA75), (0x1DA84, 0x1DA84),
    (0x1DA9B, 0x1DA9F), (0x1DAA1, 0x1DAAF), (0x1E8D0, 0x1E8D6), (0xE0001, 0xE0001),
    (0xE0020, 0xE007F), (0xE0100, 0xE01EF),
];

/// Windows PowerShell 5.1's: the characters its tables hold that a compare
/// skips, `?` and the code points no character is assigned at left out.
#[rustfmt::skip]
const DESKTOP_IGNORED: &[(u32, u32)] = &[
    (0x00AD, 0x00AD), (0x034F, 0x034F), (0x061C, 0x061C), (0x0640, 0x0640), (0x1806, 0x1806),
    (0x180B, 0x180D), (0x180F, 0x180F), (0x200C, 0x200F), (0x202A, 0x202E), (0x2060, 0x206F),
    (0xFE00, 0xFE0F), (0xFEFF, 0xFEFF), (0xFFF9, 0xFFFB), (0xE0100, 0xE01EF),
];

/// `$t -match $script:ChatqHookDenyRx`: a tool result's text that says a
/// hook denied the call.
pub(crate) fn hook_denies(t: &str) -> bool {
    Net::new(t).is_match(&HOOK_DENY)
}

// --- the run's end --------------------------------------------------------

/// What a run's permit says at its end: the close's read, and how many
/// requests the bridge was ever asked (`Seen`).
#[derive(Clone, Copy, Debug)]
pub struct PermitEnd<'a> {
    pub closed: &'a PermitClosed,
    pub seen: usize,
}

/// [Get-ChatqRunOutcome](src/queue.ps1)'s inputs, besides the clock: what the
/// run's process left. `log` is the run's `data/logs/<id>.jsonl`, `path` the
/// job's chat transcript (None for none), `run_at` the launch's `RunAt`.
#[derive(Clone, Copy, Debug)]
pub struct Ended<'a> {
    pub cli: Cli,
    /// the launch's mode word, which only [copilot] reads
    pub mode: &'a str,
    pub st: &'a St,
    pub proc: &'a Proc,
    pub permit: Option<PermitEnd<'a>>,
    pub log: &'a Path,
    pub path: Option<&'a Path>,
    pub run_at: Option<Instant>,
}

/// Test-ChatqPermitStartFailed: did the run fail because the bridge never
/// came up? As S35 saw it, the run starts all the same - init lists the
/// bridge as "failed" - and the first prompt ends it, exit 1 and no result,
/// with "MCP tool mcp__chatqpermit__decide (passed via
/// --permission-prompt-tool) not found" on stderr. So: a failed run, nothing
/// ever asked of the bridge (`seen`), and init's word or that error.
pub fn permit_start_failed(o: &Outcome, std_err: &str, st: &St, seen: usize) -> bool {
    if o.kind != "failed" || seen > 0 {
        return false;
    }
    if st
        .permit_server
        .as_deref()
        .is_some_and(|s| word_eq(s, "failed"))
    {
        return true;
    }
    let t = format!("{} {std_err}", o.reason.as_deref().unwrap_or(""));
    Net::new(&t).is_match(&PERMIT_START)
}

/// Get-ChatqRunOutcome: what a run's process left, read as an outcome.
/// Codex's is [codex] alone, Antigravity's [agy], Copilot CLI's [copilot].
/// Claude's reads the hook's denials first (only
/// when the run had a result), then [claude_said] with what the phone
/// answered and the hook denied, and says `permitFailed` where the bridge
/// never came up; a turn that ended well (`done`, `needs-input`) then says
/// what it started that was cut off as print mode stopped waiting, with the
/// run id that resumes it. `clock` is the world's time, zone and log.
pub fn run<C: LimitClock + ?Sized>(e: &Ended, clock: &mut C) -> Result<Outcome, String> {
    match e.cli {
        Cli::Codex => return codex(e.st, e.proc, clock),
        Cli::Antigravity => return agy(e.st, e.proc, clock.flavour()),
        Cli::CopilotCli => return copilot(e.st, e.proc, e.mode, clock.flavour()),
        Cli::Claude => {}
    }
    let (fl, zone) = (clock.flavour(), clock.zone());
    let hook = if result_of(e.st, fl).is_some_and(|r| is_true(&r)) {
        runread::hook_denials(e.st, e.log, e.path, e.run_at, fl, zone)
    } else {
        Vec::new()
    };
    let mut o = match e.permit {
        Some(p) => {
            // what the phone answered decides what the denials mean; a run
            // the bridge never came up for says so, for one retry without it
            let said_by = Said {
                refused: &p.closed.refused,
                no_answer: &p.closed.no_answer,
                hook_denied: &hook,
            };
            let mut o = claude_said(e.st, e.proc, fl, said_by)?;
            o.permit_failed = permit_start_failed(&o, &e.proc.std_err, e.st, p.seen);
            o
        }
        None => claude_said(
            e.st,
            e.proc,
            fl,
            Said {
                hook_denied: &hook,
                ..Said::default()
            },
        )?,
    };
    if matches!(o.kind, "done" | "needs-input")
        && let Some(path) = e.path
    {
        let cut = runread::cut_off(path, e.run_at, fl, zone);
        if !cut.is_empty() {
            let list = cut.join(", ");
            o.note = Some(match o.note.take().filter(|n| !n.is_empty()) {
                Some(was) => format!("{was}: {list}"),
                None => format!("cut off as the run ended: {list}"),
            });
        }
    }
    Ok(o)
}

// --- the reset in prose ---------------------------------------------------

/// ConvertFrom-ChatqLimitText: the time Codex says to try again, which it
/// writes in prose only.
///
/// `try again in N minute|min|hour|hr|day` is PowerShell's own branch, ported
/// whole, its throws included (`N` past Int32, a sum past year 9999). An
/// absolute time is read in the two shapes codex-rs prints, `MMM d, yyyy h:mm
/// tt` and `h:mm tt`, as a wall time in the zone of `io` (the second on
/// today's date, past or not), and nothing else: not .NET's `TryParse`, so
/// that its leniency stays out of chatqd (native/SPEC.md 8 risk 3). Any other clause is None and
/// one log line; no clause is None.
/// Deferred: DEFERRED.md "Dates past the shapes the vectors pin"
pub fn limit_text<I: LimitClock + ?Sized>(
    text: &str,
    io: &mut I,
) -> Result<Option<Instant>, String> {
    let net = Net::new(text);
    let Some(c) = net.caps(&TRY_AGAIN) else {
        return Ok(None);
    };
    let clause = c.text(0);
    let s = Net::new(&c.text(1))
        .sub(&ORDINAL, |o| o.text(1))
        .trim()
        .to_string();
    let (now, zone) = (io.now(), io.zone());
    let rel = Net::new(&s);
    if let Some(m) = rel.caps(&RELATIVE) {
        let n = ps_int32(&Value::String(m.text(1)))?;
        // the unit as .NET's switch -Wildcard sees it: min*, h* and day
        let by = match rel.stand.as_bytes()[m.at[2].expect("unit").0].to_ascii_lowercase() {
            b'm' => TimeDelta::try_minutes(n),
            b'h' => TimeDelta::try_hours(n),
            _ => TimeDelta::try_days(n),
        };
        // Get-Date is a local time, and AddMinutes moves its clock
        let at = by
            .and_then(|d| zone.wall(now).checked_add_signed(d))
            .filter(|w| w.year() <= 9999)
            .ok_or_else(|| format!("{n} {} is out of range", m.text(2)))?;
        return Ok(Some(zone.instant_of(&at)));
    }
    let wall = if let Some(m) = DATE_TIME.captures(&s) {
        let year: i32 = m[3].parse().unwrap_or(0);
        let day = NaiveDate::from_ymd_opt(
            year.max(1),
            month(&m[1]).unwrap_or(0),
            m[2].parse().unwrap_or(0),
        )
        .filter(|_| year >= 1);
        day.zip(clock(&m[4], &m[5], &m[6]))
            .map(|(d, t)| d.and_time(t))
    } else if let Some(m) = TIME_ONLY.captures(&s) {
        clock(&m[1], &m[2], &m[3]).map(|t| zone.wall(now).date().and_time(t))
    } else {
        None
    };
    match wall.filter(|w| w.year() <= 9999) {
        Some(w) => Ok(Some(zone.instant_of(&w))),
        None => {
            io.log(&format!("codex limit text not read: {}", clause.trim()));
            Ok(None)
        }
    }
}

/// An English month's three-letter name as its number.
fn month(name: &str) -> Option<u32> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let n = name.to_ascii_lowercase();
    MONTHS.iter().position(|m| *m == n).map(|i| i as u32 + 1)
}

/// `h:mm tt`: hour 1 to 12, minute 0 to 59.
fn clock(h: &str, m: &str, tt: &str) -> Option<NaiveTime> {
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    if !(1..=12).contains(&h) {
        return None;
    }
    let pm = tt.eq_ignore_ascii_case("pm");
    NaiveTime::from_hms_opt(h % 12 + if pm { 12 } else { 0 }, m, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clifind::Pick;
    use crate::probe::{Call, Ran};
    use crate::time::Zone;
    use chrono::FixedOffset;

    /// A clock and a zone, and a log to read back; the rest of the probe's
    /// world is not what the reset in prose asks.
    struct Clock {
        zone: Zone,
        log: Vec<String>,
    }

    impl ProbeIo for Clock {
        fn now(&mut self) -> Instant {
            t0()
        }
        fn zone(&self) -> Zone {
            self.zone
        }
        fn flavour(&self) -> Flavour {
            Flavour::Core
        }
        fn find_exe(&mut self, _: &str) -> Option<Pick> {
            unreachable!()
        }
        fn exists(&mut self, _: &str) -> bool {
            unreachable!()
        }
        fn data_dir(&self) -> String {
            unreachable!()
        }
        fn codex_home(&self, _: &str) -> String {
            unreachable!()
        }
        fn rate_limits(&mut self, _: &str) -> Option<Value> {
            unreachable!()
        }
        fn run(&mut self, _: &Call) -> Result<Ran, String> {
            unreachable!()
        }
        fn log(&mut self, line: &str) {
            self.log.push(line.to_string());
        }
    }

    fn t0() -> Instant {
        "2026-10-15T09:00:00Z".parse().unwrap()
    }

    fn at(offset_minutes: i32, text: &str) -> (Result<Option<Instant>, String>, Vec<String>) {
        let zone = Zone::Fixed(FixedOffset::east_opt(offset_minutes * 60).unwrap());
        let mut io = Clock {
            zone,
            log: Vec::new(),
        };
        (limit_text(text, &mut io), io.log)
    }

    #[test]
    fn a_copilot_run_is_read_from_its_lines_and_its_stderr() {
        let proc = |code: i32, err: &str| Proc {
            exit_code: code,
            std_err: err.into(),
            stopped: None,
            pid: 1,
        };
        let st = |lines: &[&str]| {
            let mut st = St::new();
            for l in lines {
                st.update_copilot(l, Flavour::Core);
            }
            st
        };
        let end = |st: &St, p: Proc, mode: &str| {
            let o = copilot(st, &p, mode, Flavour::Core).unwrap();
            (o.kind, o.reason)
        };
        let denied = st(&[
            r#"{"type":"tool.execution_start","data":{"toolCallId":"call_9195faf7","toolName":"powershell"}}"#,
            r#"{"type":"tool.execution_complete","data":{"toolCallId":"call_9195faf7","success":false,"error":{"message":"Permission denied","code":"denied"}}}"#,
            r#"{"type":"result","sessionId":"08d4f635-d837-4152-b9d6-ea9a7012185b","exitCode":0}"#,
        ]);
        assert_eq!(
            end(&denied, proc(0, ""), "default"),
            ("needs-input", Some("denied powershell".into()))
        );
        assert_eq!(end(&denied, proc(0, ""), "plan"), ("done", None));
        let limit = st(&[
            r#"{"type":"session.error","data":{"errorType":"rate_limit","message":"429 You have reached your limit (stub)","statusCode":429}}"#,
            r#"{"type":"result","sessionId":"6d3dcafe-afa6-4809-bf53-76cf4b396819","exitCode":1}"#,
        ]);
        let o = copilot(&limit, &proc(1, ""), "default", Flavour::Core).unwrap();
        assert_eq!((o.kind, o.resets_at), ("limited", None));
        let none = St::new();
        let busy = "Error: Session 'x' was found but could not be loaded.\nSessionInUseError: Session x is in use by another Copilot process.";
        assert_eq!(end(&none, proc(1, busy), "default").0, "held");
        let gone = "Error: No session, task, or name matched '46bb369b-3915-4a5b-8329-38aec41e2c10'.\n\nTo resume";
        assert_eq!(
            end(&none, proc(1, gone), "default"),
            (
                "failed",
                Some(
                    "Error: No session, task, or name matched '46bb369b-3915-4a5b-8329-38aec41e2c10'."
                        .into()
                )
            )
        );
        assert_eq!(
            end(
                &none,
                proc(1, "Error: No authentication information found."),
                "default"
            )
            .0,
            "auth"
        );
    }

    #[test]
    fn the_classifier_patterns_spell_neither_stand_in() {
        for p in [NETWORK_RX, AUTH_RX, CODEX_OVERLOAD_RX] {
            assert!(!p.contains(['j', '9']), "{p}");
        }
    }

    #[test]
    fn an_excerpt_is_the_end_of_the_reply_cut_on_a_paragraph() {
        assert_eq!(excerpt("", 10), "");
        assert_eq!(excerpt("one\n\ntwo", 100), "one / two");
        assert_eq!(
            excerpt("# Title\n\nthe  body\nhere", 100),
            "Title / the body here"
        );
        assert_eq!(excerpt("a\n\n```x\ny```\n\nb", 100), "a / b");
        assert_eq!(excerpt("aaaa\n\nbbbb", 5), "bbbb");
        assert_eq!(excerpt("aaaaaaaaaaaaaaaaaaaa", 10), "aaaaaaaaa\u{2026}");
        assert_eq!(excerpt("```\nonly a fence\n```", 10), "");
    }

    #[test]
    fn a_refused_login_is_said_in_the_apis_words_or_the_clis() {
        let api = r#"API Error: 401 {"type":"error","error":{"message":"Invalid bearer token"}}"#;
        assert_eq!(
            auth_words(api, None, Flavour::Core),
            "Invalid bearer token (401)"
        );
        assert_eq!(
            auth_words(api, Some("403"), Flavour::Desktop),
            "Invalid bearer token (403)"
        );
        assert_eq!(auth_words("", None, Flavour::Core), "no reason given");
        assert_eq!(auth_words("", Some("401"), Flavour::Core), "API Error 401");
        assert_eq!(
            auth_words("  not  logged\nin ", None, Flavour::Core),
            "not logged in"
        );
        // the refusal is kept in view when noise comes before it
        let noisy = format!("{} please run /login", "x".repeat(200));
        assert_eq!(
            auth_words(&noisy, None, Flavour::Core),
            "\u{2026}please run /login"
        );
        let long = "y".repeat(300);
        let said = auth_words(&long, None, Flavour::Core);
        assert_eq!(units(&said), 160);
        assert!(said.ends_with(ELLIPSIS));
        let detail = auth_detail(&"z".repeat(1500));
        assert_eq!((units(&detail), detail.ends_with(ELLIPSIS)), (1000, true));
        assert_eq!(auth_detail("a\n b"), "a b");
    }

    #[test]
    fn a_reset_in_n_units_counts_on_the_local_clock() {
        for off in [0, 330, -300] {
            let (got, log) = at(off, "try again in 5 minutes.");
            assert_eq!(got, Ok(Some(t0() + TimeDelta::minutes(5))), "{off}");
            assert!(log.is_empty());
        }
        let (got, _) = at(0, "You hit a limit, try again in 2 hrs.");
        assert_eq!(got, Ok(Some(t0() + TimeDelta::hours(2))));
        let (got, _) = at(0, "try again in 3 days");
        assert_eq!(got, Ok(Some(t0() + TimeDelta::days(3))));
        // PowerShell's casts and AddMinutes throw, and so does this
        assert!(at(0, "try again in 99999999999 minutes.").0.is_err());
        assert!(at(0, "try again in 2000000000 days.").0.is_err());
    }

    #[test]
    fn a_reset_at_a_time_is_read_in_two_shapes_only() {
        let (got, log) = at(330, "try again at Sep 21st, 2026 8:37 AM.");
        assert_eq!(got, Ok(Some("2026-09-21T03:07:00Z".parse().unwrap())));
        assert!(log.is_empty());
        // today's date, the hour being past or not
        let (got, _) = at(0, "try again at 8:37 AM.");
        assert_eq!(got, Ok(Some("2026-10-15T08:37:00Z".parse().unwrap())));
        let (got, _) = at(-300, "try again at 12:05 am.");
        assert_eq!(got, Ok(Some("2026-10-15T05:05:00Z".parse().unwrap())));
        // what .NET would read and this does not: none, said once
        for text in [
            "try again at 2026-10-16 10:00.",
            "try again at Sept 3, 2026 1:00 PM.",
            "try again at September 3, 2026 1:00 PM.",
            "try again at Feb 30, 2026 1:00 AM.",
            "try again at 13:00 PM.",
            "try again at tomorrow.",
        ] {
            let (got, log) = at(0, text);
            assert_eq!(got, Ok(None), "{text}");
            assert_eq!(log.len(), 1, "{text}");
            assert!(log[0].starts_with("codex limit text not read: try again at "));
        }
        // no clause: nothing to say
        let (got, log) = at(0, "You've hit your usage limit.");
        assert_eq!((got, log.len()), (Ok(None), 0));
    }
}
