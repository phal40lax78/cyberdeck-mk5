//! The card's words, each a pure PowerShell function of overlay-data.ps1:
//! [Get-ChatqExcerpt](src/queue.ps1) as [excerpt], Limit-ChatqText as
//! [limit_text], [Format-ChatOverlayCardTime] as [card_time],
//! [Get-ChatOverlayJsonText] as [json_text], [Get-ChatOverlayToolArg] as
//! [tool_arg], [Format-ChatOverlayCardArg] as [card_arg],
//! [Get-ChatOverlayCardStamp] as [card_stamp] and
//! [Get-ChatOverlayCardPrompt] as [card_prompt].
//!
//! A transcript window is a `&str` and a position in it a byte offset; the
//! limits PowerShell counts in UTF-16 units go through [units].

use super::secrets::{ci, hide_secrets};
use super::units::{cut16, len16};
use crate::recent::{dto_try_parse, unescape_json};
use crate::tail::{is_noise_in, like_starts, net_trim, squash};
use crate::types::wall_of_ms;
use crate::words::clock_time;
use chatq_core::time::{Flavour, Zone};
use chrono::NaiveDateTime;
use regex::Regex;
use std::sync::{LazyLock, OnceLock};

pub use crate::types::{DOT, ELLIPSIS};

/// `-Limit-ChatqText`: at most `max` UTF-16 units, never between an emoji's
/// two halves, `…` in the last place of the cut when asked.
///
/// Copied from the panel's `model::limit_text` (native/overlay/src/model.rs):
/// this crate does not depend on the panel. Its input is always a `String`,
/// so a lone surrogate never reaches it; in PowerShell the only texts it
/// cuts (a prompt, a talk entry, a todo) are whole lines, never a [cut16].
pub fn limit_text(text: &str, max: i64, ellipsis: bool) -> String {
    let u: Vec<u16> = text.encode_utf16().collect();
    if u.len() as i64 <= max {
        return text.to_string();
    }
    let mut n = if ellipsis { max - 1 } else { max };
    if n > 0 && (0xD800..0xDC00).contains(&u[(n - 1) as usize]) {
        n -= 1;
    }
    let cut = String::from_utf16_lossy(&u[..n.max(0) as usize]);
    if ellipsis {
        format!("{}{ELLIPSIS}", cut.trim_end())
    } else {
        cut
    }
}

static FENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"```[\s\S]*?```").expect("fence regex"));
static PARA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\r?\n\s*\r?\n").expect("paragraph regex"));
static HEADER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*#+\s*").expect("header regex"));

/// `$ChatOverlayControlRx`, `[\p{Cc}\p{Cf}-[\s\u200D]]`, as .NET sees it: one
/// UTF-16 unit at a time, so a character past the BMP (a flag's tag
/// characters are `\p{Cf}`) is left whole. The white space of the class stays:
/// a tab or a line feed is the words' own, and the ones that reach the card
/// are squashed already. U+200D joins an emoji's parts.
static CONTROL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[[[\p{Cc}\p{Cf}]--[\s\x{200D}]]&&[\x{0}-\x{FFFF}]]").expect("control regex")
});

/// A card's title or prompt without the control and format characters a
/// transcript can carry: a bidi override would turn its line around.
pub fn plain(s: &str) -> String {
    CONTROL.replace_all(s, "").into_owned()
}

/// Get-ChatqExcerpt: the end of a reply, where the summary or the question
/// is, up to `max` units, fences and headers dropped, cut on a paragraph.
pub fn excerpt(text: &str, max: usize) -> String {
    if text.is_empty() {
        return String::new();
    }
    let t = FENCE.replace_all(text, " ");
    let paras: Vec<String> = PARA
        .split(&t)
        .map(|p| net_trim(&squash(&HEADER.replace_all(p, ""))).to_string())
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
        if len16(&next) > max {
            break;
        }
        out = next;
    }
    if out.is_empty() {
        // no trim here, unlike limit_text: a split pair is one U+FFFD
        out = format!("{}{ELLIPSIS}", cut16(last, max.saturating_sub(1)));
    }
    out
}

/// `[code, N lines]` for one fenced block (the whole ```...``` match): N the
/// lines between the fences, the info string after the opening ``` not one.
fn code_line(block: &str) -> String {
    let inner = &block[3..block.len() - 3];
    // a block with no line break is one line of code written inline
    let body = inner.split_once('\n').map_or(inner, |(_, rest)| rest);
    let n = if body.is_empty() {
        0
    } else {
        // the line break before the closing fence ends the last line
        let body = body.strip_suffix('\n').unwrap_or(body);
        body.matches('\n').count() + 1
    };
    format!("[code, {n} line{}]", if n == 1 { "" } else { "s" })
}

/// Get-ChatOverlayCardWhole: a reply as the card shows it, all of it. Each
/// paragraph is one line, one blank line between them, a header's `#` marks
/// dropped; a fenced block is one line of its own, `[code, N lines]`, as
/// the phone's chat view draws it. The twin of [excerpt] for a card that
/// scrolls: nothing is cut for length.
pub fn whole(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let t = FENCE.replace_all(text, |c: &regex::Captures| {
        format!("\n\n{}\n\n", code_line(&c[0]))
    });
    PARA.split(&t)
        .map(|p| net_trim(&squash(&HEADER.replace_all(p, ""))).to_string())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Format-ChatOverlayCardTime: `14:05` today, `Tue 14:05` within the week,
/// `Oct 3` before; a date ahead reads as a weekday. An error where the
/// instant is out of .NET's range: the whole card then fails.
pub fn card_time(ms: Option<i64>, now: NaiveDateTime, zone: Zone) -> Result<String, String> {
    let Some(ms) = ms.filter(|&m| m != 0) else {
        return Ok(String::new());
    };
    const LOW: i64 = -62_135_596_800_000;
    const HIGH: i64 = 253_402_300_799_999;
    let at = wall_of_ms(ms, zone)
        .filter(|_| (LOW..=HIGH).contains(&ms))
        .ok_or_else(|| {
            format!(
                "Valid values are between {LOW} and {HIGH}, inclusive. (Parameter 'milliseconds')"
            )
        })?;
    if (now.date() - at.date()).num_days() >= 7 {
        return Ok(at.format("%b %-d").to_string());
    }
    Ok(clock_time(at, now))
}

/// `$s -replace '\s+', ' '` then `.Trim()`
fn flat(s: &str) -> String {
    net_trim(&squash(s)).to_string()
}

/// Whether `s` ends in a hex digit run of at most 3, a `u`, and a `\`: the
/// byte index of that `\`. `(?:u[0-9a-fA-F]{0,3})?$` after the backslash.
fn split_escape(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut e = b.len();
    if b.last() == Some(&b'\\') {
        return Some(e - 1);
    }
    let mut hex = 0;
    while e > 0 && b[e - 1].is_ascii_hexdigit() && hex <= 3 {
        e -= 1;
        hex += 1;
    }
    if hex > 3 {
        // too many digits for the pattern to reach the end
        return None;
    }
    if e >= 2 && matches!(b[e - 1], b'u' | b'U') && b[e - 2] == b'\\' {
        return Some(e - 2);
    }
    None
}

/// Get-ChatOverlayJsonText: the first line of a JSON string as it sits
/// between its quotes, unescaped and its spaces run together. Only `max`
/// units are taken, and an escape the cut split is dropped.
pub fn json_text(raw: &str, max: usize, fl: Flavour) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let raw = cut16(raw, max);
    // `(?<!\\)((?:\\\\)*)\\(?:u[0-9a-fA-F]{0,3})?$` -> `$1`: a backslash
    // that opens an escape (an odd run of them) goes, with what follows it.
    // A line never holds an LF, so `$` before a last one cannot arise.
    let mut raw: &str = &raw;
    if let Some(p) = split_escape(raw) {
        let run = raw.as_bytes()[..=p]
            .iter()
            .rev()
            .take_while(|&&b| b == b'\\')
            .count();
        if run % 2 == 1 {
            raw = &raw[..p];
        }
    }
    let text = unescape_json(raw, fl);
    for l in text.split('\n') {
        let l = flat(l.strip_suffix('\r').unwrap_or(l));
        if !l.is_empty() {
            return l;
        }
    }
    String::new()
}

/// `ChatOverlayToolKeys`: the input keys that say what a call works on, in
/// the order tried.
const TOOL_KEYS: [&str; 16] = [
    "command",
    "file_path",
    "notebook_path",
    "pattern",
    "url",
    "query",
    "question",
    "plan",
    "skill",
    "subject",
    "description",
    "summary",
    "reason",
    "task_id",
    "to",
    "label",
];

static JSON_STRING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^[^"\\]*(?:\\.[^"\\]*)*"#).expect("json string regex"));
static FIRST_STRING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\{"[^"]+":"([^"\\]*(?:\\.[^"\\]*)*)"#).expect("first string regex")
});

fn workflow_name(fl: Flavour) -> &'static Regex {
    static SETS: [OnceLock<Regex>; 2] = [OnceLock::new(), OnceLock::new()];
    SETS[usize::from(fl == Flavour::Core)].get_or_init(|| {
        Regex::new(&format!(
            r#"{}:\s*(?:'([^']+)'|\\"([^"\\]+)\\")"#,
            ci("name", fl)
        ))
        .expect("workflow name regex")
    })
}

/// Get-ChatOverlayToolArg: what one tool call works on, in a line: the value
/// of the first telling key of its input, else its first string. A workflow
/// run from a script says its name in it.
pub fn tool_arg(name: &str, json: &str, fl: Flavour) -> String {
    if json.is_empty() {
        return String::new();
    }
    if name.eq_ignore_ascii_case("Workflow")
        && !json.contains("\"description\":\"")
        && let Some(c) = workflow_name(fl).captures(json)
    {
        let g = |i| c.get(i).map_or("", |m| m.as_str());
        return format!("{}{}", g(1), g(2));
    }
    for k in TOOL_KEYS {
        let Some(i) = json.find(&format!("\"{k}\":\"")) else {
            continue;
        };
        let rest = &json[i + k.len() + 4..];
        let v = json_text(JSON_STRING.find(rest).map_or("", |m| m.as_str()), 600, fl);
        if !v.is_empty() {
            return v;
        }
    }
    match FIRST_STRING.captures(json) {
        Some(c) => json_text(&c[1], 600, fl),
        None => String::new(),
    }
}

/// What a call says about itself: the `description` of its input, whatever
/// the tool, in a line with what looks like a secret hidden. Empty if it
/// gave none. Rust only; the PowerShell twin has no label.
pub fn tool_label(json: &str, fl: Flavour) -> String {
    let Some(i) = json.find("\"description\":\"") else {
        return String::new();
    };
    let rest = &json[i + 15..];
    let v = json_text(JSON_STRING.find(rest).map_or("", |m| m.as_str()), 600, fl);
    hide_secrets(&v, fl)
}

/// The words a call's bubble shows after its tool: its own label, else the
/// name of the file a file tool works on, else `what` (its [card_arg]).
pub fn call_label(name: &str, label: &str, arg: &str, what: &str) -> String {
    const FILES: [&str; 5] = ["Read", "Write", "Edit", "MultiEdit", "NotebookEdit"];
    if !label.is_empty() {
        return label.to_string();
    }
    if FILES.iter().any(|f| f.eq_ignore_ascii_case(name)) {
        let file = arg.rsplit(['/', '\\']).next().unwrap_or_default();
        if !file.is_empty() {
            return file.to_string();
        }
    }
    what.to_string()
}

/// `OrdinalIgnoreCase` for one character: the simple invariant uppercase.
fn upper(c: char) -> char {
    let mut u = c.to_uppercase();
    match (u.next(), u.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

/// Format-ChatOverlayCardArg: a tool call's words on a card. A file by its
/// path from the chat's folder, a long one by its end, where its name is;
/// anything else with what looks like a secret hidden.
pub fn card_arg(name: &str, arg: &str, cwd: &str, fl: Flavour) -> String {
    if arg.is_empty() {
        return String::new();
    }
    const FILES: [&str; 5] = ["Read", "Write", "Edit", "MultiEdit", "NotebookEdit"];
    if !FILES.iter().any(|f| f.eq_ignore_ascii_case(name)) {
        return hide_secrets(arg, fl);
    }
    let mut arg = arg.replace('\\', "/");
    let c = format!("{}/", cwd.replace('\\', "/").trim_end_matches('/'));
    if !cwd.is_empty() {
        let n = c.chars().count();
        let mut a = arg.chars();
        let same = c
            .chars()
            .all(|x| a.next().is_some_and(|y| upper(x) == upper(y)));
        if same {
            let cut: usize = arg.chars().take(n).map(char::len_utf8).sum();
            arg.drain(..cut);
        }
    }
    let parts: Vec<&str> = arg.split('/').collect();
    if len16(&arg) > 28 && parts.len() > 1 {
        let mut keep = parts[parts.len() - 1].to_string();
        for p in parts[..parts.len() - 1].iter().rev() {
            if len16(&keep) + len16(p) + 3 > 28 {
                break;
            }
            keep = format!("{p}/{keep}");
        }
        return format!("{ELLIPSIS}/{keep}");
    }
    arg
}

/// Get-ChatOverlayCardStamp: the `"timestamp"` of the line at
/// `[start, end)` of `t` as epoch ms. `last` takes the last one in the
/// line, else the first.
pub fn card_stamp(t: &str, start: usize, end: usize, last: bool, fl: Flavour) -> Option<i64> {
    if end <= start {
        return None;
    }
    const KEY: &str = "\"timestamp\":\"";
    let line = &t[start..end];
    let i = start
        + if last {
            line.rfind(KEY)?
        } else {
            line.find(KEY)?
        };
    let v = i + KEY.len();
    let j = v + t[v..end].find('"')?;
    dto_try_parse(&t[v..j], fl).map(|i| i.timestamp_millis())
}

static STRING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^"([^"\\]*(?:\\.[^"\\]*)*)""#).expect("string regex"));
static TEXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""text":"([^"\\]*(?:\\.[^"\\]*)*)""#).expect("text regex"));

/// What VS Code sends ahead of what was typed: `^\s*<(?:ide_[a-z_]+|system-reminder)>`.
fn editor_words(fl: Flavour) -> &'static Regex {
    static SETS: [OnceLock<Regex>; 2] = [OnceLock::new(), OnceLock::new()];
    SETS[usize::from(fl == Flavour::Core)].get_or_init(|| {
        Regex::new(&format!(
            r"^\s*<(?:{}[a-zA-Z_]+|{})>",
            ci("ide_", fl),
            ci("system-reminder", fl)
        ))
        .expect("editor words regex")
    })
}

/// Get-ChatOverlayCardPrompt: what the user line at `[start, end)` says, its
/// string or its text blocks joined, past the ones VS Code sends. None for
/// no words (a picture alone) and, unless `typed`, for words that read as
/// Claude Code's own.
pub fn card_prompt(t: &str, start: usize, end: usize, typed: bool, fl: Flavour) -> Option<String> {
    let c = start + t[start..end].find("\"content\":")? + 10;
    let mut words: Vec<String> = Vec::new();
    if let Some(m) = STRING.captures(&t[c..end]) {
        words.push(unescape_json(&m[1], fl));
    } else {
        // the line's own keys follow its message, its uuid first
        let u = t[c..end].find("\"uuid\":\"").map_or(end, |i| c + i);
        for m in TEXT.captures_iter(&t[c..u]) {
            let w = unescape_json(&m[1], fl);
            if !editor_words(fl).is_match(&w) {
                words.push(w);
            }
        }
    }
    let p = flat(&words.join(" "));
    if p.is_empty() || (!typed && is_noise_in(&p, fl)) {
        return None;
    }
    Some(p)
}

/// The `$name` scriptblock of Get-ChatOverlayCardModel: a tool's name, an
/// MCP one by its last part.
pub fn tool_name(n: &str) -> String {
    // `-like 'mcp__*'`
    if like_starts(n, "mcp__", Flavour::Core) {
        // `($n -split '__')[-1]`: split from the left, so `a___b` ends `_b`
        return n.split("__").last().unwrap_or("").to_string();
    }
    n.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    const FL: Flavour = Flavour::Core;

    fn at(d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 10, d)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    #[test]
    fn json_text_drops_a_split_escape() {
        assert_eq!(json_text("abc\\", 600, FL), "abc");
        assert_eq!(json_text("abc\\u12", 600, FL), "abc");
        assert_eq!(json_text("abc\\U12", 600, FL), "abc");
        assert_eq!(json_text("a\\\\", 600, FL), "a\\");
        assert_eq!(json_text("abc\\\\\\", 600, FL), "abc\\");
        assert_eq!(json_text(&"x".repeat(700), 600, FL), "x".repeat(600));
        assert_eq!(json_text("\\n\\n  two  words ", 600, FL), "two words");
        assert_eq!(json_text("", 600, FL), "");
    }

    #[test]
    fn tool_args() {
        fn a(n: &str, j: &str) -> String {
            tool_arg(n, j, FL)
        }
        assert_eq!(
            a("Bash", r#"{"command":"ls \"x\"","description":"d"}"#),
            "ls \"x\""
        );
        assert_eq!(
            a("Ask", r#"{"questions":[{"question":"Which one?"}]}"#),
            "Which one?"
        );
        assert_eq!(a("Workflow", r#"{"script":"name: 'daily', x"}"#), "daily");
        assert_eq!(a("workflow", r#"{"script":"NAME: 'y'"}"#), "y");
        assert_eq!(a("Workflow", r#"{"script":"name: \"x\""}"#), "x");
        assert_eq!(
            a(
                "Workflow",
                r#"{"description":"does it","script":"name: 'daily'"}"#
            ),
            "does it"
        );
        assert_eq!(
            a("Mystery", r#"{"zzz":"first string","b":"c"}"#),
            "first string"
        );
        assert_eq!(
            a("Bash", r#"{"command":"","description":"fallback"}"#),
            "fallback"
        );
        assert_eq!(a("X", "{}"), "");
        assert_eq!(a("X", ""), "");
    }

    #[test]
    fn call_labels() {
        fn l(n: &str, j: &str, a: &str, w: &str) -> String {
            call_label(n, &tool_label(j, FL), a, w)
        }
        // its own description wins, for any tool
        assert_eq!(
            l(
                "Bash",
                r#"{"command":"ls","description":"List the files"}"#,
                "ls",
                "ls"
            ),
            "List the files"
        );
        assert_eq!(
            l(
                "Read",
                r#"{"file_path":"a/b.rs","description":"Look"}"#,
                "a/b.rs",
                "a/b.rs"
            ),
            "Look"
        );
        assert_eq!(
            l(
                "Agent",
                r#"{"description":"Find the bug","prompt":"p"}"#,
                "Find the bug",
                "Find the bug"
            ),
            "Find the bug"
        );
        // a file tool says its file's name, from either kind of slash
        assert_eq!(
            l(
                "Edit",
                r#"{"file_path":"C:\\p\\src\\card.rs"}"#,
                "C:\\p\\src\\card.rs",
                "src/card.rs"
            ),
            "card.rs"
        );
        assert_eq!(l("read", "{}", "/p/src/main.rs", "src/main.rs"), "main.rs");
        assert_eq!(l("NotebookEdit", "{}", "n.ipynb", "n.ipynb"), "n.ipynb");
        // anything else: what it works on
        assert_eq!(
            l(
                "Bash",
                r#"{"command":"git status"}"#,
                "git status",
                "git status"
            ),
            "git status"
        );
        assert_eq!(l("Read", "{}", "", ""), "");
        // an empty description says nothing
        assert_eq!(tool_label(r#"{"description":""}"#, FL), "");
        // a secret in a description is hidden
        assert_eq!(
            tool_label(
                r#"{"command":"x","description":"curl -H 'x-token: abc'"}"#,
                FL
            ),
            "curl -H 'x-token: ***"
        );
    }

    #[test]
    fn card_args() {
        fn a(n: &str, p: &str, c: &str) -> String {
            card_arg(n, p, c, FL)
        }
        assert_eq!(
            a("Read", "C:\\proj\\src\\main.rs", "C:\\proj"),
            "src/main.rs"
        );
        assert_eq!(
            a("read", "c:\\PROJ\\src\\main.rs", "C:\\proj\\"),
            "src/main.rs"
        );
        assert_eq!(
            a(
                "Edit",
                "C:\\proj\\src\\deep\\er\\than\\this\\file.rs",
                "C:\\proj"
            ),
            "\u{2026}/deep/er/than/this/file.rs"
        );
        assert_eq!(a("Read", "/\u{DC}ber/x.rs", "/\u{FC}ber"), "x.rs");
        let s28 = format!("{}/b", "a".repeat(26));
        assert_eq!(len16(&s28), 28);
        assert_eq!(a("Read", &s28, ""), s28);
        assert_eq!(a("Read", &format!("{s28}c"), ""), "\u{2026}/bc");
        assert_eq!(
            a("Bash", "curl -H 'x-token: abc'", ""),
            "curl -H 'x-token: ***"
        );
        assert_eq!(a("Read", "", "C:\\proj"), "");
    }

    #[test]
    fn tool_names() {
        assert_eq!(tool_name("mcp__x__y"), "y");
        assert_eq!(tool_name("MCP__x__"), "");
        assert_eq!(tool_name("Bash"), "Bash");
        assert_eq!(tool_name("mcp__a___b"), "_b");
        assert_eq!(tool_name("mcp__x___"), "_");
    }

    #[test]
    fn card_times() {
        let now = at(15, 14, 0);
        let z = Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap());
        let ms = |d, h, m| at(d, h, m).and_utc().timestamp_millis();
        assert_eq!(card_time(Some(ms(15, 9, 5)), now, z).unwrap(), "09:05");
        assert_eq!(card_time(Some(ms(13, 9, 5)), now, z).unwrap(), "Tue 09:05");
        assert_eq!(card_time(Some(ms(3, 9, 5)), now, z).unwrap(), "Oct 3");
        // exactly seven calendar days back is a date, at any hour
        assert_eq!(card_time(Some(ms(8, 23, 59)), now, z).unwrap(), "Oct 8");
        assert_eq!(card_time(Some(ms(9, 0, 1)), now, z).unwrap(), "Fri 00:01");
        assert_eq!(card_time(Some(ms(17, 9, 5)), now, z).unwrap(), "Sat 09:05");
        assert_eq!(card_time(None, now, z).unwrap(), "");
        assert_eq!(card_time(Some(0), now, z).unwrap(), "");
        assert!(card_time(Some(253_402_300_800_000), now, z).is_err());
    }

    #[test]
    fn excerpts() {
        assert_eq!(
            excerpt("# Head\n\nfirst\n\n```\ncode\n```\n\nsecond", 280),
            "Head / first / second"
        );
        assert_eq!(excerpt("a\r\n\r\nb", 280), "a / b");
        assert_eq!(excerpt("```x```", 280), "");
        assert_eq!(excerpt("", 280), "");
        let long = "w".repeat(400);
        assert_eq!(excerpt(&long, 280), format!("{}\u{2026}", "w".repeat(279)));
        let emoji = format!("{}\u{1F600}{}", "w".repeat(278), "w".repeat(50));
        assert_eq!(
            excerpt(&emoji, 280),
            format!("{}\u{FFFD}\u{2026}", "w".repeat(278))
        );
    }

    #[test]
    fn wholes() {
        // paragraphs kept, one blank line between, `#` marks dropped, a
        // fence one line of its own
        assert_eq!(
            whole("# Head\n\nfirst\nline two\r\n\r\n\r\n```rust\na\nb\n```\n\nsecond"),
            "Head\n\nfirst line two\n\n[code, 2 lines]\n\nsecond"
        );
        // a fence in the middle of a paragraph stands apart
        assert_eq!(
            whole("Run:\n```\nx\n```\nDone"),
            "Run:\n\n[code, 1 line]\n\nDone"
        );
        assert_eq!(whole("```\r\na\r\nb\r\nc\r\n```"), "[code, 3 lines]");
        assert_eq!(whole("```\n```"), "[code, 0 lines]");
        assert_eq!(whole("```\n\n```"), "[code, 1 line]");
        assert_eq!(whole("```x```"), "[code, 1 line]");
        // an unclosed fence is only text, as in excerpt
        assert_eq!(whole("a\n```\nb"), "a ``` b");
        assert_eq!(whole(""), "");
        assert_eq!(whole(" \n\n "), "");
        // no length cap
        let long = "w".repeat(2000);
        assert_eq!(whole(&long), long);
    }

    #[test]
    fn limits() {
        let s = format!("{}\u{1F600}tail", "a".repeat(8));
        assert_eq!(
            limit_text(&s, 10, true),
            format!("{}\u{2026}", "a".repeat(8))
        );
        assert_eq!(limit_text(&s, 9, false), "a".repeat(8));
        assert_eq!(limit_text("ab   cd", 5, true), "ab\u{2026}");
    }

    #[test]
    fn stamps() {
        let t = r#"{"timestamp":"2026-10-15T01:00:00Z","x":{"timestamp":"2026-10-15T02:00:00Z"}}"#;
        let first = card_stamp(t, 0, t.len(), false, FL);
        let last = card_stamp(t, 0, t.len(), true, FL);
        assert_eq!(first, Some(at(15, 1, 0).and_utc().timestamp_millis()));
        assert_eq!(last.unwrap() - first.unwrap(), 3_600_000);
        let nope = r#""timestamp":"nope""#;
        assert_eq!(card_stamp(nope, 0, nope.len(), false, FL), None);
        let open = r#""timestamp":"2026-10-15T01:00:00"#;
        assert_eq!(card_stamp(open, 0, open.len(), false, FL), None);
        assert_eq!(card_stamp(t, 5, 5, false, FL), None);
        // an offset past 14:00 is refused
        let off = r#""timestamp":"2026-10-15T01:00:00+15:00""#;
        assert_eq!(card_stamp(off, 0, off.len(), false, FL), None);
    }

    #[test]
    fn prompts() {
        let p = |t: &str, typed| card_prompt(t, 0, t.len(), typed, FL);
        assert_eq!(
            p(r#"{"message":{"content":"hi \"you\""}}"#, false).as_deref(),
            Some("hi \"you\"")
        );
        let list = r#"{"message":{"content":[{"type":"text","text":"<ide_opened_file>x</ide_opened_file>"},{"type":"text","text":"<system-reminder>r"},{"type":"text","text":"real  words"}]},"uuid":"u","x":{"text":"late"}}"#;
        assert_eq!(p(list, false).as_deref(), Some("real words"));
        let sel = r#"{"message":{"content":[{"type":"text","text":"<IDE_SELECTION>x"},{"type":"text","text":"ok"}]}}"#;
        assert_eq!(p(sel, false).as_deref(), Some("ok"));
        let pic = r#"{"message":{"content":[{"type":"image","source":{}}]}}"#;
        assert_eq!(p(pic, false), None);
        assert_eq!(
            p(r#"{"message":{"content":"<b>"}}"#, true).as_deref(),
            Some("<b>")
        );
        assert_eq!(
            p(
                r#"{"message":{"content":"Caveat: The messages below"}}"#,
                false
            ),
            None
        );
        assert_eq!(p(r#"{"a":1}"#, false), None);
    }
}
