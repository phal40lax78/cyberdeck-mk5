//! What a queued Claude run carries of its chat's session, and what it took:
//! [Get-ChatqRunCarry]
//! (src/queue.ps1) with the settings rules it reads
//! ([Get-ChatqRunRules](src/queue.ps1)) and the transcript reader under it
//! ([Get-ChatSessionSettings](src/chatrm.ps1), with
//! [Get-ChatSessionRecord](src/chatrm.ps1), [Read-ChatEffortSay]
//! (src/chatrm.ps1) and [ConvertFrom-ChatIsoTime](src/chatrm.ps1)); what the
//! run itself took ([Get-ChatqRunTook](src/queue.ps1)) and the job's fields
//! put right by it ([Confirm-ChatqRunCarry](src/queue.ps1)); and the words
//! for the history and the log ([Format-ChatqRunCarry], [Format-ChatqUltracodeHeld]).
//!
//! A transcript line is read as PowerShell reads it: by the same grammar
//! (`Get-ChatSessionRx`: compact JSON, no white space between tokens, a
//! string never holding a control character), over bytes where PowerShell
//! reads Latin-1 text, one char a byte. [session_settings] walks the lines
//! last first with the same state, the same look-for literals and the same
//! end as the PowerShell's chunked walk, in chunks of 1 MiB with a carry
//! for a line longer than one (the generator proves a 777-byte chunk
//! answers as the default one does). The head and
//! tail shortcuts PowerShell takes for a turn or a tool's result are an
//! optimisation of what [record] answers, and are not ported.
//! Vector: native/vectors/run-carry.json.

use crate::blockscan::home_dir;
use crate::jobs::set_prop;
use crate::json::{eq_str, get, ieq, parse_tolerant_in, to_ps_string, truthy};
use crate::live::background::SDK_ENTRYPOINTS;
use crate::paths::join;
use crate::permitrun;
use crate::time::Flavour;
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

/// `$script:ChatSessionScanBudget`: how much of a transcript
/// [session_settings] reads, from its end.
pub const SESSION_SCAN_BUDGET: i64 = 16_777_216;

/// `$script:ChatEffortLevels`: the levels `claude --effort` takes.
pub const EFFORT_LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// The stretch [session_settings] reads backwards at a time.
const CHUNK: i64 = 1_048_576;

// --- the grammar of a line --------------------------------------------------------

/// A member of a line's object: its key's token and its value's text, as
/// spans of the line.
struct Member {
    key: (usize, usize),
    val: (usize, usize),
}

/// The end of the string token at `i`: `"` then no control character, no
/// bare backslash, only `\" \\ \/ \b \f \n \r \t` and `\uXXXX`, then `"`.
fn string_end(b: &[u8], i: usize) -> Option<usize> {
    if b.get(i) != Some(&b'"') {
        return None;
    }
    let mut j = i + 1;
    loop {
        match *b.get(j)? {
            b'"' => return Some(j + 1),
            b'\\' => match *b.get(j + 1)? {
                b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => j += 2,
                b'u' if b.len() >= j + 6 && b[j + 2..j + 6].iter().all(u8::is_ascii_hexdigit) => {
                    j += 6;
                }
                _ => return None,
            },
            0..=0x1f => return None,
            _ => j += 1,
        }
    }
}

fn digits_end(b: &[u8], mut j: usize) -> usize {
    while b.get(j).is_some_and(u8::is_ascii_digit) {
        j += 1;
    }
    j
}

/// A number, as JSON writes it, not followed by a character a longer one
/// could go on with; or `true`, `false`, `null` (with nothing required
/// after, as the pattern has it).
fn literal_end(b: &[u8], i: usize) -> Option<usize> {
    for w in [&b"true"[..], b"false", b"null"] {
        if b[i..].starts_with(w) {
            return Some(i + w.len());
        }
    }
    let mut j = i;
    if b.get(j) == Some(&b'-') {
        j += 1;
    }
    match b.get(j).copied() {
        Some(b'0') => j += 1,
        Some(c) if c.is_ascii_digit() => j = digits_end(b, j),
        _ => return None,
    }
    if b.get(j) == Some(&b'.') && b.get(j + 1).is_some_and(u8::is_ascii_digit) {
        j = digits_end(b, j + 1);
    }
    if matches!(b.get(j), Some(b'e' | b'E')) {
        let mut k = j + 1;
        if matches!(b.get(k), Some(b'+' | b'-')) {
            k += 1;
        }
        if b.get(k).is_some_and(u8::is_ascii_digit) {
            j = digits_end(b, k);
        }
    }
    if matches!(b.get(j), Some(c) if c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-'))
    {
        return None;
    }
    Some(j)
}

/// An object or array to its closing bracket, strings whole, brackets of
/// either kind counted alike.
fn nest_end(b: &[u8], i: usize) -> Option<usize> {
    let mut j = i + 1;
    let mut depth = 0usize;
    loop {
        match b.get(j) {
            Some(b'"') => j = string_end(b, j)?,
            Some(b'{' | b'[') => {
                depth += 1;
                j += 1;
            }
            Some(b'}' | b']') => {
                if depth == 0 {
                    return Some(j + 1);
                }
                depth -= 1;
                j += 1;
            }
            Some(_) => {
                while b.get(j).is_some_and(|c| !b"\"{}[]".contains(c)) {
                    j += 1;
                }
            }
            None => return None,
        }
    }
}

/// A value: a string, an object or array, or a literal.
fn any_end(b: &[u8], i: usize) -> Option<usize> {
    match b.get(i)? {
        b'"' => string_end(b, i),
        b'{' | b'[' => nest_end(b, i),
        _ => literal_end(b, i),
    }
}

fn skip_blank(b: &[u8], mut i: usize) -> usize {
    while matches!(b.get(i), Some(b' ' | b'\t' | b'\r')) {
        i += 1;
    }
    i
}

/// `Obj`: the whole text is one object, with only blanks around it and
/// none between its tokens.
fn parse_obj(b: &[u8]) -> Option<Vec<Member>> {
    let mut i = skip_blank(b, 0);
    if b.get(i) != Some(&b'{') {
        return None;
    }
    i += 1;
    let mut out = Vec::new();
    if b.get(i) != Some(&b'}') {
        loop {
            let ke = string_end(b, i)?;
            if b.get(ke) != Some(&b':') {
                return None;
            }
            let ve = any_end(b, ke + 1)?;
            out.push(Member {
                key: (i, ke),
                val: (ke + 1, ve),
            });
            i = ve;
            if b.get(i) == Some(&b',') {
                i += 1;
            } else {
                break;
            }
        }
    }
    if b.get(i) != Some(&b'}') {
        return None;
    }
    if skip_blank(b, i + 1) != b.len() {
        return None;
    }
    Some(out)
}

/// `Arr`: the whole text is one array, no blank anywhere; its elements.
fn parse_arr(b: &[u8]) -> Option<Vec<&[u8]>> {
    if b.first() != Some(&b'[') {
        return None;
    }
    let mut i = 1;
    let mut out = Vec::new();
    if b.get(i) != Some(&b']') {
        loop {
            let e = any_end(b, i)?;
            out.push(&b[i..e]);
            i = e;
            if b.get(i) == Some(&b',') {
                i += 1;
            } else {
                break;
            }
        }
    }
    if b.get(i) == Some(&b']') && i + 1 == b.len() {
        Some(out)
    } else {
        None
    }
}

/// [Read-ChatJsonText](src/chatrm.ps1): a string token's text, its bytes
/// as UTF-8 and its escapes undone; None for a token that is no string.
pub fn read_json_text(tok: &[u8]) -> Option<String> {
    if tok.len() < 2 || tok[0] != b'"' {
        return None;
    }
    let inner = &tok[1..tok.len() - 1];
    let s: String = if inner.iter().any(|&c| c >= 0x80) {
        String::from_utf8_lossy(inner).into_owned()
    } else {
        inner.iter().map(|&c| c as char).collect()
    };
    if !s.contains('\\') {
        return Some(s);
    }
    let mut units: Vec<u16> = Vec::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            let mut buf = [0u16; 2];
            units.extend_from_slice(c.encode_utf16(&mut buf));
            continue;
        }
        let u = match it.next()? {
            'b' => 0x08,
            'f' => 0x0c,
            'n' => 0x0a,
            'r' => 0x0d,
            't' => 0x09,
            '"' => 0x22,
            '\\' => 0x5c,
            '/' => 0x2f,
            'u' => {
                let h: String = it.by_ref().take(4).collect();
                if h.len() != 4 {
                    return None;
                }
                u16::from_str_radix(&h, 16).ok()?
            }
            _ => return None,
        };
        units.push(u);
    }
    Some(String::from_utf16_lossy(&units))
}

/// [Find-ChatJsonKey](src/chatrm.ps1): one key's value in an object's
/// text, the last where the key repeats.
fn find_key<'a>(json: &'a [u8], key: &str) -> Option<&'a [u8]> {
    if json.len() < 2 || json[0] != b'{' {
        return None;
    }
    let want = format!("\"{key}\"");
    let mut hit = None;
    for m in parse_obj(json)? {
        let kt = &json[m.key.0..m.key.1];
        if kt == want.as_bytes()
            || (kt.contains(&b'\\') && read_json_text(kt).as_deref() == Some(key))
        {
            hit = Some(m.val);
        }
    }
    hit.map(|(s, e)| &json[s..e])
}

fn find(h: &[u8], n: &[u8]) -> bool {
    let Some(&first) = n.first() else {
        return true;
    };
    let mut i = 0;
    while let Some(p) = h[i..].iter().position(|&c| c == first) {
        i += p;
        if h[i..].starts_with(n) {
            return true;
        }
        i += 1;
    }
    false
}

/// The last index of `n` in `h`, the match whole inside it.
fn rfind(h: &[u8], n: &[u8]) -> Option<usize> {
    if h.len() < n.len() {
        return None;
    }
    (0..=h.len() - n.len())
        .rev()
        .find(|&i| h[i..].starts_with(n))
}

// --- time and words ---------------------------------------------------------------

static ISO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\A([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.([0-9]+))?)?(Z|([+-])([0-9]{2}):([0-9]{2}))\z",
    )
    .expect("iso regex")
});

/// [ConvertFrom-ChatIsoTime](src/chatrm.ps1): JavaScript's `Date.parse` of a
/// timestamp as Claude Code writes them: milliseconds since 1970, None
/// where it gives NaN.
pub fn iso_time(text: &str) -> Option<f64> {
    let c = ISO.captures(text)?;
    let n = |i: usize| c.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
    let year = c[1].parse::<i32>().ok()?;
    if year < 1 {
        return None;
    }
    let date = chrono::NaiveDate::from_ymd_opt(year, n(2)?, n(3)?)?;
    let at = date.and_hms_opt(n(4)?, n(5)?, n(6).unwrap_or(0))?;
    let mut ms = at.and_utc().timestamp_millis() as f64;
    if let Some(f) = c.get(7) {
        let frac: String = format!("{}00", f.as_str()).chars().take(3).collect();
        ms += frac.parse::<f64>().ok()?;
    }
    if let Some(sign) = c.get(9) {
        let off = (c[10].parse::<f64>().ok()? * 60.0 + c[11].parse::<f64>().ok()?) * 60000.0;
        if sign.as_str() == "+" {
            ms -= off;
        } else {
            ms += off;
        }
    }
    Some(ms)
}

/// What one `/effort` printed, in Claude Code's words ([effort_say]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EffortSay {
    pub ultracode: Option<bool>,
    /// it set the level
    pub level: bool,
    /// that level, when for this session only
    pub effort: Option<String>,
}

/// JavaScript's white space, what its `trim` takes off and its `\s`
/// matches.
const JS_SPACE: &str = r"\x{9}\x{a}\x{b}\x{c}\x{d}\x{20}\x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}";

fn is_js_space(c: char) -> bool {
    matches!(c as u32, 9..=13 | 0x20 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000 | 0xfeff)
}

struct SayRx {
    set: Regex,
    cap: Regex,
    env: Regex,
    on_end: Regex,
    off_end: Regex,
    version: Regex,
}

static SAY: LazyLock<SayRx> = LazyLock::new(|| {
    SayRx {
    set: Regex::new(r"\ASet effort level to ([A-Za-z0-9_]+)( \(this session only\))?").unwrap(),
    cap: Regex::new(
        r"\AEffort '[^']*' exceeds the cap for [^;]*; set to '([A-Za-z0-9_]+)' instead( \(this session only\))?",
    )
    .unwrap(),
    env: Regex::new(&format!(
        r"\A(?:Effort set to auto|Cleared effort from settings|CLAUDE_CODE_EFFORT_LEVEL=[^{JS_SPACE}]* overrides|Not applied: CLAUDE_CODE_EFFORT_LEVEL=)"
    ))
    .unwrap(),
    on_end: Regex::new(&format!(r"Ultracode on[{JS_SPACE}]*\z")).unwrap(),
    off_end: Regex::new(&format!(r"Ultracode off[{JS_SPACE}]*\z")).unwrap(),
    version: Regex::new(r"\A([0-9]+)\.([0-9]+)\.([0-9]+)").unwrap(),
}
});

/// `word` at the start of `t`, with no word character after it
/// (`(?![A-Za-z0-9_])`).
fn word_at_start(t: &str, word: &str) -> bool {
    t.strip_prefix(word)
        .is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_'))
}

/// A version number's part as `[double]('0' + digits-without-leading-zeros)`
/// reads it: infinite past 300 digits.
fn version_part(d: &str) -> f64 {
    let d = d.trim_start_matches('0');
    if d.len() > 300 {
        f64::INFINITY
    } else {
        format!("0{d}").parse().unwrap_or(0.0)
    }
}

/// [Read-ChatEffortSay](src/chatrm.ps1): what one `/effort` printed.
/// `version` is the record's: what goes unsaid depends on it, and one that
/// is not x.y.z is on neither side of 2.1.284.
pub fn effort_say(text: &str, version: &str) -> EffortSay {
    let x = &*SAY;
    let mut r = EffortSay::default();
    let newer = x.version.captures(version).map(|m| {
        let v = [
            version_part(&m[1]),
            version_part(&m[2]),
            version_part(&m[3]),
        ];
        if v[0] != 2.0 {
            v[0] > 2.0
        } else if v[1] != 1.0 {
            v[1] > 1.0
        } else {
            v[2] >= 284.0
        }
    });
    let t = text.trim_matches(is_js_space);
    if word_at_start(t, "Ultracode on") {
        r.ultracode = Some(true);
        return r;
    }
    if word_at_start(t, "Ultracode off") {
        r.ultracode = Some(false);
        return r;
    }
    if word_at_start(t, "Set effort level to ultracode") {
        r.ultracode = Some(true);
        r.level = true;
        return r;
    }
    let mut implied = false;
    let m = x.set.captures(t).or_else(|| x.cap.captures(t));
    if let Some(m) = m {
        let mut lvl = m[1].to_ascii_lowercase();
        if lvl == "med" {
            lvl = "medium".into();
        }
        r.level = true;
        if m.get(2).is_some() && EFFORT_LEVELS.contains(&lvl.as_str()) {
            r.effort = Some(lvl);
        }
        implied = true;
    } else if word_at_start(t, "Effort level set to auto") {
        r.level = true;
        implied = true;
    } else if x.env.is_match(t) {
        r.level = true;
    } else if t.starts_with("Current effort level: ") || word_at_start(t, "Effort level: auto") {
        if x.on_end.is_match(t) || word_at_start(t, "Current effort level: ultracode") {
            r.ultracode = Some(true);
        } else if newer == Some(true) {
            r.ultracode = Some(false);
        }
        return r;
    } else {
        return r;
    }
    if x.off_end.is_match(t) || (implied && newer == Some(false)) {
        r.ultracode = Some(false);
    }
    r
}

// --- one line ---------------------------------------------------------------------

/// One transcript line as [session_settings] counts it.
#[derive(Clone, Debug, PartialEq)]
pub enum Rec {
    /// `N`: an Ultracode notice, any process's; `own`: not a print-mode
    /// entrypoint's
    Notice { own: bool, on: bool },
    /// `B`: a compact_boundary
    Boundary { ts: Option<f64> },
    /// `S`: the chat's `/effort` that said something
    Say(EffortSay),
    /// `H`: a prompt the user typed or pasted
    Human { ts: Option<f64> },
    /// `F`: another user record of the chat's
    User,
    /// `A`: a turn of the chat's
    Turn { effort: String },
}

static FALSY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\A(?:false|null|""|-?0(?:\.0+)?(?:[eE][+-]?[0-9]+)?)\z"#).unwrap()
});

/// A value's text is what JavaScript takes as not there: false, null, 0,
/// "".
fn falsy(v: &[u8]) -> bool {
    std::str::from_utf8(v).is_ok_and(|s| FALSY.is_match(s))
}

/// [Get-ChatSessionRecord](src/chatrm.ps1): one line as the session
/// settings count it, or None.
pub fn record(line: &[u8]) -> Option<Rec> {
    let ms = parse_obj(line)?;
    // its keys, the last of a repeat, as JSON.parse keeps it
    let mut f: HashMap<Vec<u8>, &[u8]> = HashMap::new();
    for m in &ms {
        let tok = &line[m.key.0..m.key.1];
        let key = if tok.contains(&b'\\') {
            read_json_text(tok).map(String::into_bytes)?
        } else {
            tok[1..tok.len() - 1].to_vec()
        };
        f.insert(key, &line[m.val.0..m.val.1]);
    }
    let val = |k: &str| f.get(k.as_bytes()).copied();
    if val("isSidechain") == Some(b"true") {
        return None;
    }
    let ep = val("entrypoint").and_then(read_json_text);
    let own = !ep.as_deref().is_some_and(|e| SDK_ENTRYPOINTS.contains(&e));
    let ty = val("type").and_then(read_json_text);
    let sub = val("subtype").and_then(read_json_text);
    let ty = ty.as_deref();
    let ts_of = || {
        val("timestamp")
            .map(|v| read_json_text(v).unwrap_or_default())
            .and_then(|t| iso_time(&t))
    };
    if ty == Some("attachment")
        && let Some(a) = val("attachment")
    {
        let at = find_key(a, "type").and_then(read_json_text);
        match at.as_deref() {
            Some("ultra_effort_enter") => return Some(Rec::Notice { own, on: true }),
            Some("ultra_effort_exit") => return Some(Rec::Notice { own, on: false }),
            _ => {}
        }
    }
    if ty == Some("system") && sub.as_deref() == Some("compact_boundary") {
        return Some(Rec::Boundary { ts: ts_of() });
    }
    if !own {
        return None;
    }
    if ty == Some("system")
        && sub.as_deref() == Some("local_command")
        && val("content").is_some_and(|c| c.first() == Some(&b'"'))
    {
        // /effort's output; a version that names no command, by the words alone
        if let Some(cr) = val("commandRun")
            && !falsy(cr)
        {
            let cmd = find_key(cr, "command").and_then(read_json_text);
            if cmd.as_deref() != Some("effort") {
                return None;
            }
        }
        let content = read_json_text(val("content")?).unwrap_or_default();
        static OUT: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?s)<local-command-stdout>(.*?)</local-command-stdout>").unwrap()
        });
        let out = OUT.captures(&content)?;
        let ver = val("version").and_then(read_json_text).unwrap_or_default();
        let say = effort_say(&out[1], &ver);
        if say.ultracode.is_none() && !say.level {
            return None;
        }
        return Some(Rec::Say(say));
    }
    if ty == Some("assistant") {
        return val("effort")
            .and_then(read_json_text)
            .filter(|e| !e.is_empty())
            .map(|effort| Rec::Turn { effort });
    }
    if ty == Some("user") {
        if let Some(msg) = val("message")
            && let Some(c) = find_key(msg, "content")
            && c.first() == Some(&b'[')
            && find(c, b"\"type\":\"tool_result\"")
        {
            for b in parse_arr(c).unwrap_or_default() {
                let bt = find_key(b, "type").and_then(read_json_text);
                if bt.as_deref() == Some("tool_result") {
                    return None;
                }
            }
        }
        let meta = val("isMeta").is_some_and(|v| !falsy(v));
        if let Some(o) = val("origin")
            && !meta
            && !val("isCompactSummary").is_some_and(|v| !falsy(v))
        {
            let kind = find_key(o, "kind").and_then(read_json_text);
            if kind.as_deref() == Some("human") {
                return Some(Rec::Human { ts: ts_of() });
            }
        }
        if meta {
            return None;
        }
        return Some(Rec::User);
    }
    None
}

// --- what a chat set for its session ----------------------------------------------

/// [Get-ChatSessionSettings](src/chatrm.ps1)'s answer: None where nothing
/// says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionSettings {
    pub ultracode: Option<bool>,
    pub effort: Option<String>,
}

/// The walk's state: Ultracode settled, the last prompt and its time, a
/// boundary passed over; the level settled, the level after the prompt
/// being come to (`pend`), the latest turn's (`turn`).
#[derive(Default)]
struct Walk {
    uc: Option<bool>,
    uc_done: bool,
    h_found: bool,
    h_ts: Option<f64>,
    passed_b: bool,
    ef: Option<String>,
    ef_done: bool,
    pend: Option<String>,
    turn: Option<String>,
}

impl Walk {
    /// What a line must hold to matter now, by what is still open.
    fn lits(&self) -> Vec<&'static [u8]> {
        let mut l: Vec<&'static [u8]> = Vec::new();
        if !self.uc_done {
            l.push(b"\"ultra_effort_e");
            l.push(if self.h_found {
                b"\"compact_boundary\""
            } else {
                b"\"local_command\""
            });
        }
        if !self.ef_done {
            if !l.contains(&&b"\"local_command\""[..]) {
                l.push(b"\"local_command\"");
            }
            if self.turn.is_none() {
                l.push(b"\"effort\":\"");
                l.push(b"\"type\":\"user\"");
            }
        }
        if !self.uc_done && !self.h_found && !l.contains(&&b"\"type\":\"user\""[..]) {
            l.push(b"\"kind\":\"human\"");
        }
        l
    }

    /// One line, last first; true when both are settled.
    fn feed(&mut self, line: &[u8]) -> bool {
        if line.is_empty() || !self.lits().iter().any(|w| find(line, w)) {
            return false;
        }
        let Some(k) = record(line) else {
            return false;
        };
        if !self.uc_done {
            if !self.h_found {
                match &k {
                    Rec::Notice { own: true, on } => {
                        self.uc = Some(*on);
                        self.uc_done = true;
                    }
                    Rec::Say(s) if s.ultracode.is_some() => {
                        self.uc = s.ultracode;
                        self.uc_done = true;
                    }
                    Rec::Human { ts } => {
                        self.h_found = true;
                        self.h_ts = *ts;
                    }
                    _ => {}
                }
            } else {
                match &k {
                    Rec::Notice { on, .. } => {
                        self.uc = Some(*on);
                        self.uc_done = true;
                    }
                    Rec::Boundary { ts } => {
                        let d = match (self.h_ts, *ts) {
                            (Some(h), Some(b)) => Some(h - b),
                            _ => None,
                        };
                        if !self.passed_b && d.is_some_and(|d| (0.0..5000.0).contains(&d)) {
                            self.passed_b = true;
                        } else {
                            self.uc = Some(false);
                            self.uc_done = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        if !self.ef_done {
            match &k {
                Rec::Turn { effort } => self.pend = Some(effort.clone()),
                Rec::User => self.pend = None,
                Rec::Human { .. } => {
                    if self.pend.is_some() && self.turn.is_none() {
                        self.turn = self.pend.clone();
                        if self.pend.as_deref() == Some("max") {
                            self.ef = Some("max".into());
                            self.ef_done = true;
                        }
                    }
                    self.pend = None;
                }
                Rec::Say(s) if s.level => {
                    if self.turn.is_none() {
                        self.ef = s.effort.clone();
                    } else if s.effort.is_some() && s.effort == self.turn {
                        self.ef = self.turn.clone();
                    }
                    self.ef_done = true;
                }
                _ => {}
            }
        }
        self.uc_done && self.ef_done
    }
}

/// [Get-ChatSessionSettings](src/chatrm.ps1): what a Claude chat set for its
/// session only, which a new process for it - a tab closed and opened
/// again, a queued run - starts without. Read from the end, as far as each
/// answer needs: every line that begins in the last `budget` bytes (0: all),
/// and what is not found by then is None. Never fails: a file that does not
/// read says nothing.
pub fn session_settings(path: &Path, budget: i64) -> SessionSettings {
    let none = SessionSettings::default();
    if path.as_os_str().is_empty() || budget < 0 {
        return none;
    }
    let Ok(mut f) = File::open(path) else {
        return none;
    };
    let Ok(meta) = f.metadata() else {
        return none;
    };
    let size = meta.len() as i64;
    let from = if budget > 0 && size > budget {
        size - budget
    } else {
        0
    };
    // nothing before the byte ahead of `from`, which shows whether a line
    // begins at it
    let floor = if from > 0 { from - 1 } else { 0 };
    let mut w = Walk::default();
    let mut pos = size;
    // the unfinished line's end, in file order, and whether that line is
    // the file's last piece (maybe half written)
    let mut carry: Vec<u8> = Vec::new();
    while pos > floor {
        let n = CHUNK.min(pos - floor);
        let start = pos - n;
        let mut buf = vec![0u8; n as usize];
        if f.seek(SeekFrom::Start(start as u64)).is_err() || f.read_exact(&mut buf).is_err() {
            return none;
        }
        pos = start;
        buf.extend_from_slice(&carry);
        let cuts: Vec<usize> = buf
            .iter()
            .enumerate()
            .filter(|(_, c)| **c == b'\n')
            .map(|(i, _)| i)
            .collect();
        for (j, &c) in cuts.iter().enumerate().rev() {
            let end = cuts.get(j + 1).copied().unwrap_or(buf.len());
            if w.feed(&buf[c + 1..end]) {
                return SessionSettings {
                    ultracode: w.uc,
                    effort: w.ef,
                };
            }
        }
        let head = cuts.first().copied().unwrap_or(buf.len());
        if start == floor {
            // the first line of the file, unless it begun before the budget
            if from == 0 && w.feed(&buf[..head]) {
                return SessionSettings {
                    ultracode: w.uc,
                    effort: w.ef,
                };
            }
        } else {
            carry = buf[..head].to_vec();
        }
    }
    if !w.uc_done && from == 0 && w.h_found {
        w.uc = Some(false);
    }
    SessionSettings {
        ultracode: w.uc,
        effort: w.ef,
    }
}

// --- what a run carries -----------------------------------------------------------

/// What the settings a queued Claude run loads say beyond the flags chatq
/// gives it ([Get-ChatqRunRules](src/queue.ps1)).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    /// the strongest rule any of them has for Workflow: deny, ask, allow
    pub workflow: Option<&'static str>,
    /// the first file that has it: user, project, local
    pub workflow_in: Option<&'static str>,
    /// the first that sets CLAUDE_CODE_EFFORT_LEVEL in its env
    pub effort_env: Option<&'static str>,
}

/// What a function (`Get-ChatField`) returns, as the pipeline enumerates it:
/// a list is its items, anything else one.
fn enumerated(v: Option<&Value>) -> Vec<Value> {
    match v {
        None => Vec::new(),
        Some(Value::Array(a)) => a.clone(),
        Some(x) => vec![x.clone()],
    }
}

/// `Get-ChatField`'s answer as the caller holds it: a list of one comes
/// back as its item, a list of none as null.
fn field(v: &Value, name: &str) -> Option<Value> {
    let mut items = enumerated(get(Some(v), name));
    match items.len() {
        0 => None,
        1 => items.pop(),
        _ => Some(Value::Array(items)),
    }
}

/// `-clike 'Workflow(*)'`
fn workflow_with_args(t: &str) -> bool {
    t.len() >= "Workflow()".len() && t.starts_with("Workflow(") && t.ends_with(')')
}

/// [Get-ChatqRunRules](src/queue.ps1): the user's settings.json in the job's
/// config dir (`~/.claude` when it names none), the project's and the local
/// one in the job's folder. A file missing or spoilt says nothing.
pub fn rules(job: &Value, user_home: &Path, fl: Flavour) -> Rules {
    let mut r = Rules::default();
    let home0 = home_dir("claude", &to_ps_string(get(Some(job), "home")), user_home);
    let mut files = vec![("user", join(&home0, "settings.json"))];
    if truthy(get(Some(job), "cwd")) {
        let cwd = to_ps_string(get(Some(job), "cwd"));
        let dot = join(&cwd, ".claude");
        files.push(("project", join(&dot, "settings.json")));
        files.push(("local", join(&dot, "settings.local.json")));
    }
    let rank = |k: &str| match k {
        "allow" => 1,
        "ask" => 2,
        _ => 3,
    };
    for (scope, file) in files {
        let p = Path::new(&file);
        if !p.is_file() {
            continue;
        }
        let Ok(bytes) = fs::read(p) else {
            continue;
        };
        let Some(s) = parse_tolerant_in(&bytes, fl).value else {
            continue;
        };
        // `$s = ... | ConvertFrom-Json`: pwsh 7 writes a top-level list item
        // by item, so a list of one is its item; 5.1 writes it whole
        let s = match s {
            Value::Array(mut a) if fl == Flavour::Core && a.len() == 1 => a.remove(0),
            s => s,
        };
        if !s.is_object() {
            continue;
        }
        let env0 = field(&s, "env");
        if r.effort_env.is_none()
            && env0.as_ref().is_some_and(Value::is_object)
            && !to_ps_string(field(env0.as_ref().unwrap(), "CLAUDE_CODE_EFFORT_LEVEL").as_ref())
                .is_empty()
        {
            r.effort_env = Some(scope);
        }
        let Some(perm) = field(&s, "permissions").filter(Value::is_object) else {
            continue;
        };
        for kind in ["deny", "ask", "allow"] {
            for rule in enumerated(get(Some(&perm), kind)) {
                let Value::String(rule) = rule else {
                    continue;
                };
                let t = rule.trim();
                let hit = if kind == "allow" {
                    t == "Workflow" || t == "Workflow(*)"
                } else {
                    t == "Workflow" || workflow_with_args(t)
                };
                if hit && r.workflow.is_none_or(|w| rank(kind) > rank(w)) {
                    r.workflow = Some(kind);
                    r.workflow_in = Some(scope);
                }
            }
        }
    }
    r
}

/// [Get-ChatqRunCarry](src/queue.ps1)'s answer: what a queued Claude run
/// carries of the chat's session-only settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunCarry {
    pub ultracode: bool,
    /// a level `--effort` takes
    pub effort: Option<String>,
    /// the run's mode when the chat had Ultracode and the run goes without
    pub ultracode_held: Option<String>,
    /// `mode`, or `deny` / `ask` for a settings rule on Workflow, or
    /// `allow` for the rule a mode that would ask was carried by
    pub held_by: Option<String>,
    /// the file with the rule
    pub rule_in: Option<String>,
}

impl From<&RunCarry> for crate::runlaunch::Carry {
    fn from(c: &RunCarry) -> Self {
        crate::runlaunch::Carry {
            ultracode: c.ultracode,
            effort: c.effort.clone(),
        }
    }
}

/// What [carry] reads of the world beyond the job.
pub struct CarryCx<'a> {
    /// `$HOME`
    pub user_home: &'a Path,
    pub fl: Flavour,
    /// `CLAUDE_CODE_EFFORT_LEVEL` is set (not empty) in the watcher's
    /// environment
    pub effort_env_set: bool,
}

/// [Test-ChatqFreshChat](src/queue.ps1): a new chat's job whose chat does
/// not exist yet. An Antigravity chat has no id until agy's init line gives
/// one ([crate::runlive::adopt_agy_chat] keeps it on the job at once): fresh
/// is an empty `sessionId`, not a missing transcript.
pub fn fresh_chat(job: &Value) -> bool {
    if eq_str(get(Some(job), "provider"), "antigravity") {
        return eq_str(get(Some(job), "kind"), "new")
            && to_ps_string(get(Some(job), "sessionId")).is_empty();
    }
    eq_str(get(Some(job), "kind"), "new")
        && !(truthy(get(Some(job), "path"))
            && Path::new(&to_ps_string(get(Some(job), "path"))).exists())
}

/// [Get-ChatqRunCarry](src/queue.ps1): what a queued Claude run carries of
/// the chat's session-only settings (Ultracode, an effort level), which a
/// new process for the chat starts without. Only into the chat as it is, on
/// its own model; Codex has neither. A level only where nothing sets one
/// already (the environment's or a settings file's `CLAUDE_CODE_EFFORT_LEVEL`
/// overrides `--effort`); Ultracode where nothing asks before a Workflow.
pub fn carry(job: &Value, cx: &CarryCx) -> RunCarry {
    let none = RunCarry::default();
    if !eq_str(get(Some(job), "provider"), "claude")
        || truthy(get(Some(job), "runModel"))
        || fresh_chat(job)
        || !truthy(get(Some(job), "path"))
    {
        return none;
    }
    let s = session_settings(
        Path::new(&to_ps_string(get(Some(job), "path"))),
        SESSION_SCAN_BUDGET,
    );
    let mut uc = s.ultracode == Some(true);
    let mut lvl = None;
    if s.effort
        .as_deref()
        .is_some_and(|e| EFFORT_LEVELS.iter().any(|l| ieq(l, e)))
        && !cx.effort_env_set
    {
        lvl = s.effort.clone();
    }
    // the settings only for something to carry: most runs carry nothing
    let rules = if uc || lvl.is_some() {
        rules(job, cx.user_home, cx.fl)
    } else {
        Rules::default()
    };
    if lvl.is_some() && rules.effort_env.is_some() {
        lvl = None;
    }
    let (mut held, mut by, mut rule_in) = (None, None, None);
    if uc {
        let mode = permitrun::mode(job);
        let s = |x: &str| Some(x.to_string());
        if matches!(rules.workflow, Some("deny" | "ask")) {
            uc = false;
            held = Some(mode);
            by = rules.workflow.map(str::to_string);
            rule_in = rules.workflow_in.map(str::to_string);
        } else if ieq(&mode, "plan") {
            uc = false;
            held = Some(mode);
            by = s("mode");
        } else if !ieq(&mode, "auto") && !ieq(&mode, "bypassPermissions") {
            if rules.workflow == Some("allow") {
                by = s("allow");
                rule_in = rules.workflow_in.map(str::to_string);
            } else {
                uc = false;
                held = Some(mode);
                by = s("mode");
            }
        }
    }
    RunCarry {
        ultracode: uc,
        effort: lvl,
        ultracode_held: held,
        held_by: by,
        rule_in,
    }
}

/// [Format-ChatqUltracodeHeld](src/queue.ps1): why a run goes without the
/// Ultracode its chat had, in words for its history; `""` when it did not.
pub fn held_words(c: &RunCarry) -> String {
    let held = c.ultracode_held.clone().unwrap_or_default();
    if held.is_empty() {
        return String::new();
    }
    let rule_in = c.rule_in.clone().unwrap_or_default();
    let by = c.held_by.clone().unwrap_or_default();
    if ieq(&by, "deny") {
        format!("the {rule_in} settings deny Workflow")
    } else if ieq(&by, "ask") {
        format!("the {rule_in} settings ask before a Workflow")
    } else if ieq(&held, "plan") {
        "plan mode changes nothing, and a workflow's agents would".to_string()
    } else {
        format!("{held} mode asks before each Workflow")
    }
}

/// [Format-ChatqRunCarry](src/queue.ps1): what a run carries of the chat's
/// session, in words, from the job's own fields the watcher set at its
/// start: `with Ultracode`, `at effort max`, both, or `""`. A Codex run's
/// are the model and effort its chat last ran on, `""` on a `-Model` of the
/// job's; an Antigravity run's are its chat's model, `""` on a `-Model`.
pub fn carry_words(job: &Value) -> String {
    let text = |name: &str| to_ps_string(get(Some(job), name));
    if eq_str(get(Some(job), "provider"), "codex") {
        if truthy(get(Some(job), "runModel")) {
            return String::new();
        }
        let ef = text("effortAtQueue");
        return [
            text("model"),
            if ef.is_empty() {
                String::new()
            } else {
                format!("at effort {ef}")
            },
        ]
        .iter()
        .filter(|w| !w.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    }
    // an Antigravity run says only the model its chat had, as Codex does: a
    // -Model of the job's is not what the chat had, so "". No effort:
    // [carry] returns none for agy
    // a Copilot CLI run's likewise
    if eq_str(get(Some(job), "provider"), "antigravity")
        || eq_str(get(Some(job), "provider"), "copilotcli")
    {
        if truthy(get(Some(job), "runModel")) {
            return String::new();
        }
        return text("model");
    }
    let mut w = Vec::new();
    if truthy(get(Some(job), "ultracode")) {
        w.push("with Ultracode".to_string());
    }
    let e = text("effort");
    if !e.is_empty() {
        w.push(format!("at effort {e}"));
    }
    w.join(", ")
}

// --- what the run took ------------------------------------------------------------

/// [Get-ChatqRunTook](src/queue.ps1)'s answer: None where the records do
/// not say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Took {
    pub ultracode: Option<bool>,
    pub effort: Option<String>,
}

/// A stretch of a file, `n` bytes from `at` (fewer at its end).
fn read_at(f: &mut File, at: i64, n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    if f.seek(SeekFrom::Start(at.max(0) as u64)).is_err() {
        return Vec::new();
    }
    let mut got = 0;
    while got < n {
        match f.read(&mut b[got..]) {
            Ok(0) | Err(_) => break,
            Ok(r) => got += r,
        }
    }
    b.truncate(got);
    b
}

/// [Get-ChatqRunTook](src/queue.ps1): what a queued run into a Claude chat
/// took, from its own records - the ones after `from`, the transcript's
/// length as it began. Effort: the level on the run's first turn, an
/// assistant record of a print-mode entrypoint's with an effort. Ultracode:
/// a notice of the run's before that turn says it; with none the run saw no
/// change, so it had what the last notice before it says (a compact_boundary
/// after it, or no notice at all, is off). Both only once the turn is
/// there: a run cut off before its first turn says nothing. At most
/// `budget` bytes read each way. Never fails.
pub fn took(path: &Path, from: i64, budget: i64) -> Took {
    let none = Took::default();
    if path.as_os_str().is_empty() || from < 0 || budget <= 0 {
        return none;
    }
    let Ok(mut f) = File::open(path) else {
        return none;
    };
    let Ok(size) = f.metadata().map(|m| m.len() as i64) else {
        return none;
    };
    if size <= from {
        return none;
    }
    // the run's records, from its start to its first turn: whole lines, in
    // stretches that double from 1 MB - the turn is near the start
    let mut uc: Option<bool> = None;
    let mut ef: Option<String> = None;
    let mut pos = from;
    let end = size.min(from + budget);
    let mut win = CHUNK;
    while pos < end && ef.is_none() {
        let n = win.min(end - pos);
        let t = read_at(&mut f, pos, n as usize);
        if t.is_empty() {
            break;
        }
        win *= 2;
        let last = if pos + n >= end {
            t.len()
        } else {
            t.iter().rposition(|&c| c == b'\n').map_or(0, |p| p + 1)
        };
        // one record longer than the stretch: read a longer one
        if last == 0 {
            continue;
        }
        let mut at = 0;
        while at < last {
            let le = t[at..last]
                .iter()
                .position(|&c| c == b'\n')
                .map_or(last, |p| at + p);
            let ls = at;
            at = le + 1;
            if le <= ls {
                continue;
            }
            let line = &t[ls..le];
            // a notice's attachment; any other line that names one - a turn
            // that talks of it - goes on to the turn's check
            if find(line, b"\"ultra_effort_e")
                && let Some(Rec::Notice { own, on }) = record(line)
            {
                if !own {
                    uc = Some(on);
                }
                continue;
            }
            if !find(line, b"\"type\":\"assistant\"") || !find(line, b"\"effort\":") {
                continue;
            }
            let Some(ms) = parse_obj(line) else {
                continue;
            };
            // `@{}`: keys as their tokens, case-blind, the last of a repeat
            let get_f = |k: &str| {
                let want = format!("\"{k}\"");
                ms.iter()
                    .rev()
                    .find(|m| line[m.key.0..m.key.1].eq_ignore_ascii_case(want.as_bytes()))
                    .map(|m| &line[m.val.0..m.val.1])
            };
            if get_f("type") != Some(b"\"assistant\"") || get_f("isSidechain") == Some(b"true") {
                continue;
            }
            let ep = get_f("entrypoint").and_then(read_json_text);
            if !ep.as_deref().is_some_and(|e| SDK_ENTRYPOINTS.contains(&e)) {
                continue;
            }
            if let Some(e) = get_f("effort")
                .and_then(read_json_text)
                .filter(|e| !e.is_empty())
            {
                ef = Some(e);
                break;
            }
        }
        pos += last as i64;
    }
    if ef.is_none() {
        return none;
    }
    if uc.is_some() {
        return Took {
            ultracode: uc,
            effort: ef,
        };
    }
    // no notice of the run's: the last one before it, or a compaction since,
    // read back in a stretch that doubles until a whole record is found, the
    // file's start or `budget`
    let mut win = CHUNK;
    loop {
        let w = win.min(from.min(budget));
        if w <= 0 {
            uc = Some(false);
            break;
        }
        let b = read_at(&mut f, from - w, w as usize);
        let mut hi = b.len();
        let mut cut = false;
        while hi > 0 {
            let p = [
                rfind(&b[..hi], b"\"ultra_effort_e"),
                rfind(&b[..hi], b"\"compact_boundary\""),
            ]
            .into_iter()
            .flatten()
            .max();
            let Some(p) = p else {
                break;
            };
            let ls = b[..p]
                .iter()
                .rposition(|&c| c == b'\n')
                .map_or(0, |x| x + 1);
            // begun before this stretch: read a longer one
            if ls == 0 && from - w > 0 {
                cut = true;
                break;
            }
            let le = b[p..]
                .iter()
                .position(|&c| c == b'\n')
                .map_or(b.len(), |x| p + x);
            match record(&b[ls..le]) {
                Some(Rec::Notice { on, .. }) => {
                    uc = Some(on);
                    break;
                }
                Some(Rec::Boundary { .. }) => {
                    uc = Some(false);
                    break;
                }
                _ => {}
            }
            hi = ls;
        }
        if uc.is_some() {
            break;
        }
        if !cut && from - w <= 0 {
            uc = Some(false);
            break;
        }
        if w >= budget {
            break;
        }
        win *= 2;
    }
    Took {
        ultracode: uc,
        effort: ef,
    }
}

/// [Confirm-ChatqRunCarry](src/queue.ps1): a run's carry as it ends - the
/// job's `ultracode` and `effort` (set at its start, [carry]) put right by
/// what the run took - and what differed in words for its history:
/// `Ultracode not taken`, `ran at effort high, not max`, both, or `""`.
/// What the records do not say leaves the job as its start set it.
pub fn confirm(job: &mut Value, took: Option<&Took>) -> String {
    let Some(t) = took else {
        return String::new();
    };
    let mut w = Vec::new();
    if truthy(get(Some(job), "ultracode")) && t.ultracode == Some(false) {
        set_prop(job, "ultracode", Value::Null);
        w.push("Ultracode not taken".to_string());
    }
    let e = to_ps_string(get(Some(job), "effort"));
    if !e.is_empty()
        && let Some(te) = t.effort.as_deref().filter(|x| !x.is_empty())
        && te != e
    {
        set_prop(job, "effort", Value::String(te.to_string()));
        w.push(format!("ran at effort {te}, not {e}"));
    }
    w.join(", ")
}
