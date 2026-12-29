//! What a run did, read back from its log: the entries of
//! [entries] - `init`, `denied`, `text` (the
//! reply), `tool`, `result` and `error` - in the order the log says them,
//! from `data/logs/<id>.jsonl` (SPEC 2.3). The console's Log and Reply views
//! show them (docs/console-slint-spec.md, K50). Vector:
//! native/vectors/jobs-log.json.
//!
//! The reader is ported as the PowerShell reads, not as a reader would be
//! written, because what it keeps is the contract:
//! - only the tail of a long log: the last `max_bytes` (the console's is
//!   [CAP]), and the first line of a tail is dropped as cut in two, even
//!   when the tail happens to begin on a line start;
//! - a byte-order mark at the very start of the file is stepped over;
//! - the user's own lines (`{"type":"user"`, in any case: the PowerShell
//!   compares with `-eq`), empty lines and lines over 1 MB are passed over as
//!   bytes, the rest decoded as `UTF8.GetString` decodes ([utf8::get_string]);
//! - a line is cut at `\n` only, then loses the `\r`s at its end, and is read
//!   by ConvertFrom-Json as the PowerShell `fl` names ([stream]'s reader).
//!   A line that does not read is skipped.
//!
//! The entries come from `switch ($o.type)` over the value read, as
//! the read of a Claude state line looks into one: the same
//! member enumeration, `-eq`, truth and `[string]` of a value, from stream.rs.
//! Where `FromMilliseconds` throws (a `duration_ms` that is no number, or
//! out of a TimeSpan) the statement ends and `$t` is `$null`: the entry is
//! made with no time.
//!
//! Antigravity's lines have no `type`: a top-level `event` that is a plain
//! string keys them ([agy]). A step's text arrives as fragments over several
//! lines, so an agent_response is one `text` entry when its DONE line comes,
//! and a tool one `tool` entry at DONE or ERROR; the result entry names no
//! time (agy's duration_seconds on a resumed chat counts from the chat's last
//! prompt) and follows the `error` and `denied` entries of the run's end.
//!
//! Not ported, and kept out of the vector: pwsh 7 reads an ISO-date string
//! as a DateTime (a reply that is only such a string comes out as the PC's
//! culture writes the date there); and a `duration_ms` string other than
//! plain decimal digits (`"1,500"`, `"0x10"`), or a list or object, which
//! the two PowerShells convert differently and this reads as none.

use crate::json::{self, PsVal};
use crate::outcome::agy_denied;
use crate::paths::Paths;
use crate::stream::{
    agy_step_text, eq_true, field, get, is_true, parse, pipe, switch_items, word_eq,
};
use crate::time::Flavour;
use crate::utf8;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The console's `-MaxBytes 2MB`: how much of a log's end it reads.
pub const CAP: u64 = 2 * 1024 * 1024;

/// A line longer than this many bytes is passed over (`$n -gt 1MB`).
const LINE_LIMIT: usize = 1_048_576;

/// `'{"type":"user"'`: a user's line, which is the prompt or tool output
/// fed back, begins so.
const USER: &[u8] = b"{\"type\":\"user\"";

/// `$script:ChatqDot`
const DOT: char = '\u{b7}';

/// What kind of thing an entry says: `Type` of the PowerShell's entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Init,
    Denied,
    Text,
    Tool,
    Result,
    Error,
}

impl Kind {
    /// The word the PowerShell's `Type` holds.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Init => "init",
            Kind::Denied => "denied",
            Kind::Text => "text",
            Kind::Tool => "tool",
            Kind::Result => "result",
            Kind::Error => "error",
        }
    }
}

/// One `@{ Type; Text }` entry of a log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub kind: Kind,
    pub text: String,
}

/// The entries of the job `job_id`: its log in
/// `paths`' data/logs. Empty where the log is missing or cannot be opened.
// Deferred: DEFERRED.md "Run reply streamed into the console"
pub fn entries(paths: &Paths, job_id: &str, max_bytes: u64, fl: Flavour) -> Vec<Entry> {
    entries_at(
        &paths.log_dir().join(format!("{job_id}.jsonl")),
        max_bytes,
        fl,
    )
}

/// [entries] for a log file given by its path. `max_bytes` 0 reads it all.
pub fn entries_at(log: &Path, max_bytes: u64, fl: Flavour) -> Vec<Entry> {
    let Some((bytes, cut_first)) = read_tail(log, max_bytes) else {
        return Vec::new();
    };
    entries_of_lines(&kept_lines(&bytes, cut_first, fl), fl)
}

/// The file's tail as the entries are read from it - the
/// whole file, or its last `max_bytes` - and whether the tail's first line
/// is cut in two. None where the file is not there or not readable.
fn read_tail(log: &Path, max_bytes: u64) -> Option<(Vec<u8>, bool)> {
    let mut f = File::open(log).ok()?;
    let len = f.metadata().ok()?.len();
    let start = if max_bytes > 0 && len > max_bytes {
        len - max_bytes
    } else {
        0
    };
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    // an error mid-read ends it, with the lines so far, as the catch does
    let _ = f.read_to_end(&mut bytes);
    // a mark is looked for in the first piece of a file read from its start
    if start == 0 && bytes.len() >= 3 && bytes[..3] == [0xEF, 0xBB, 0xBF] {
        bytes.drain(..3);
    }
    Some((bytes, start > 0))
}

/// The lines of the log that are kept, decoded.
fn kept_lines(bytes: &[u8], cut_first: bool, fl: Flavour) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cut = cut_first;
    let mut at = 0;
    while at < bytes.len() {
        let end = bytes[at..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |i| at + i);
        let line = &bytes[at..end];
        at = end + 1;
        if std::mem::take(&mut cut) || line.is_empty() || line.len() > LINE_LIMIT {
            continue;
        }
        // -eq: case-blind (an ASCII prefix, so its bytes are its text)
        if line.len() >= USER.len() && line[..USER.len()].eq_ignore_ascii_case(USER) {
            continue;
        }
        lines.push(utf8::get_string(line, fl));
    }
    lines
}

/// The entries of lines already read: the second half of
/// [entries].
pub fn entries_of_lines(lines: &[String], fl: Flavour) -> Vec<Entry> {
    let mut out = Vec::new();
    // `$agyPending`: step_index to the fragments of an agy step not yet DONE
    let mut pending: Vec<(String, String)> = Vec::new();
    // `$copilotTools`: Copilot CLI's toolCallId to toolName
    let mut tools: Vec<(String, String)> = Vec::new();
    // `$t`: set only by a result, and left $null where its statement threw
    for line in lines {
        let Some(o) = parse(line.trim_end_matches('\r'), fl) else {
            continue;
        };
        for item in switch_items(get(&o, "type")) {
            let ty = json::ps_string(&item, fl);
            if word_eq(&ty, "system") {
                system(&o, fl, &mut out);
            }
            if word_eq(&ty, "assistant") {
                assistant(&o, fl, &mut out);
            }
            // Copilot CLI's closing line: an exit code, and none of the rest
            let exit = get(&o, "exitCode");
            if word_eq(&ty, "result") && exit != PsVal::Null {
                let t = duration(&get(&get(&o, "usage"), "sessionDurationMs"), fl);
                let text = format!("exit {} {DOT} {t}", s(&exit, fl));
                add(&mut out, Kind::Result, text);
            } else if word_eq(&ty, "result") {
                let t = duration(&get(&o, "duration_ms"), fl);
                let text = format!(
                    "{} {DOT} {} turns {DOT} {t}",
                    s(&get(&o, "subtype"), fl),
                    s(&get(&o, "num_turns"), fl)
                );
                add(&mut out, Kind::Result, text);
            }
            if word_eq(&ty, "item.completed") {
                let it = get(&o, "item");
                let kind = get(&it, "type");
                if eq_true(&kind, "agent_message") {
                    add(&mut out, Kind::Text, s(&get(&it, "text"), fl));
                } else if eq_true(&kind, "command_execution") {
                    add(&mut out, Kind::Tool, s(&get(&it, "command"), fl));
                }
            }
            if word_eq(&ty, "turn.failed") {
                add(
                    &mut out,
                    Kind::Error,
                    s(&get(&get(&o, "error"), "message"), fl),
                );
            }
            if word_eq(&ty, "error") {
                add(&mut out, Kind::Error, s(&get(&o, "message"), fl));
            }
            copilot(&o, &ty, fl, &mut tools, &mut out);
        }
        if let PsVal::Str(ev) = field(&o, "event") {
            agy(&o, &ev, fl, &mut pending, &mut out);
        }
    }
    out
}

/// The Copilot CLI clauses, by its dotted types; a denied tool is named by the
/// call that started it.
fn copilot(
    o: &PsVal,
    ty: &str,
    fl: Flavour,
    tools: &mut Vec<(String, String)>,
    out: &mut Vec<Entry>,
) {
    let d = get(o, "data");
    match ty {
        "session.start" | "session.resume" => {
            // a resume names no id
            let head = if ty == "session.start" {
                format!("session {}", s(&get(&d, "sessionId"), fl))
            } else {
                "session resumed".to_string()
            };
            let model = s(&get(&d, "selectedModel"), fl);
            add(
                out,
                Kind::Init,
                format!("{head} {DOT} {model} {DOT} Copilot CLI"),
            );
        }
        "assistant.message" => {
            let c = s(&get(&d, "content"), fl);
            if !c.trim().is_empty() {
                add(out, Kind::Text, c);
            }
        }
        "tool.execution_start" => {
            let args = get(&d, "arguments");
            let cmd = get(&args, "command");
            let arg = s(
                &if is_true(&cmd) {
                    cmd
                } else {
                    get(&args, "path")
                },
                fl,
            );
            let first = arg.split('\n').next().unwrap_or_default();
            let name = s(&get(&d, "toolName"), fl);
            tools.push((s(&get(&d, "toolCallId"), fl), name.clone()));
            let text = if first.is_empty() {
                name
            } else {
                format!("{name} {first}")
            };
            add(out, Kind::Tool, text);
        }
        "tool.execution_complete" => {
            let err = get(&d, "error");
            let why = get(&err, "message");
            if word_eq(&s(&get(&err, "code"), fl), "denied") {
                let id = s(&get(&d, "toolCallId"), fl);
                let name = tools.iter().rev().find(|t| t.0 == id);
                let name = name.map(|t| t.1.clone()).unwrap_or_default();
                add(out, Kind::Denied, name);
            } else if is_true(&why) {
                add(out, Kind::Error, s(&why, fl));
            }
        }
        "session.error" => add(out, Kind::Error, s(&get(&d, "message"), fl)),
        _ => {}
    }
}

/// The agy clauses: `switch ($agyEvent)` over a top-level `event` that is a
/// plain string (Get-ChatField unrolls a one-item list to its item, so
/// `["init"]` is one). Agy's lines have no `type`, and a Claude
/// stream_event line, whose `event` is an object, is not read here.
fn agy(
    o: &PsVal,
    ev: &str,
    fl: Flavour,
    pending: &mut Vec<(String, String)>,
    out: &mut Vec<Entry>,
) {
    if word_eq(ev, "init") {
        pending.clear();
        let cwd = field(&field(o, "init"), "cwd");
        add(
            out,
            Kind::Init,
            format!(
                "session {} {DOT} {} {DOT} Antigravity",
                s(&field(o, "conversation_id"), fl),
                s(&cwd, fl)
            ),
        );
    }
    if word_eq(ev, "step_update") {
        let u = field(o, "step_update");
        let ty = s(&field(&u, "step_type"), fl);
        if word_eq(&ty, "agent_response") {
            if let Some(whole) = agy_step_text(pending, &u, fl)
                && !whole.is_empty()
            {
                add(out, Kind::Text, whole);
            }
        } else if word_eq(&ty, "tool") {
            let state = s(&field(&u, "state"), fl);
            if word_eq(&state, "DONE") || word_eq(&state, "ERROR") {
                let info = field(&u, "tool_info");
                let params = field(&info, "parameters");
                let cmd = field(&params, "CommandLine");
                let arg = if is_true(&cmd) {
                    cmd
                } else {
                    field(&params, "Path")
                };
                // `([string]$arg -split "`n")[0]`
                let arg = s(&arg, fl);
                let first = arg.split('\n').next().unwrap_or_default();
                let name = s(&field(&u, "tool_name"), fl);
                let text = if first.is_empty() {
                    name
                } else {
                    format!("{name} {first}")
                };
                add(out, Kind::Tool, text);
                let why = field(&field(&info, "error"), "message");
                if word_eq(&state, "ERROR") && is_true(&why) {
                    add(out, Kind::Error, s(&why, fl));
                }
            }
        }
    }
    if word_eq(ev, "result") {
        let r = field(o, "result");
        let err = field(&r, "error");
        if word_eq(&s(&field(&r, "finished_reason"), fl), "print_timeout") {
            add(out, Kind::Error, "timed out".into());
        } else if is_true(&err) {
            add(out, Kind::Error, s(&err, fl));
        }
        for name in agy_denied(&r, fl) {
            add(out, Kind::Denied, name);
        }
        add(
            out,
            Kind::Result,
            format!(
                "{} {DOT} {} turns",
                s(&field(&r, "status"), fl),
                s(&field(&r, "num_turns"), fl)
            ),
        );
    }
}

fn add(out: &mut Vec<Entry>, kind: Kind, text: String) {
    out.push(Entry { kind, text });
}

/// `[string]` of a value, as `$add` and a `"$(...)"` make it.
fn s(v: &PsVal, fl: Flavour) -> String {
    json::ps_string(v, fl)
}

/// The `'system'` clause.
fn system(o: &PsVal, fl: Flavour, out: &mut Vec<Entry>) {
    let sub = get(o, "subtype");
    if eq_true(&sub, "init") {
        let text = format!(
            "session {} {DOT} {} {DOT} {} {DOT} Claude Code {}",
            s(&get(o, "session_id"), fl),
            s(&get(o, "model"), fl),
            s(&get(o, "permissionMode"), fl),
            s(&get(o, "claude_code_version"), fl)
        );
        add(out, Kind::Init, text);
    } else if eq_true(&sub, "permission_denied") {
        add(out, Kind::Denied, s(&get(o, "tool_name"), fl));
    }
}

/// The `'assistant'` clause: `foreach ($c in @($o.message.content))`.
fn assistant(o: &PsVal, fl: Flavour, out: &mut Vec<Entry>) {
    for c in pipe(get(&get(o, "message"), "content")) {
        let ty = get(&c, "type");
        let text = get(&c, "text");
        if eq_true(&ty, "text") && is_true(&text) {
            add(out, Kind::Text, s(&text, fl));
        } else if eq_true(&ty, "tool_use") {
            let input = get(&c, "input");
            let arg = ["command", "file_path", "pattern"]
                .iter()
                .map(|k| get(&input, k))
                .find(is_true)
                .unwrap_or(PsVal::Null);
            // `([string]$arg -split "`n")[0]`
            let arg = s(&arg, fl);
            let first = arg.split('\n').next().unwrap_or_default();
            add(
                out,
                Kind::Tool,
                format!("{} {first}", s(&get(&c, "name"), fl)),
            );
        }
    }
}

/// `if ($o.duration_ms) { [TimeSpan]::FromMilliseconds(...).ToString('hh\:mm\:ss') }
/// else { '' }`: empty where it is false, and where `FromMilliseconds`
/// threw. 5.1 rounds the milliseconds to the nearest (half away from zero)
/// and takes `true` for 1; pwsh 7 cuts the ticks off and has no overload for
/// a bool. A TimeSpan's `ToString` with a custom format writes no sign, and
/// `hh` is the hours of the day.
fn duration(v: &PsVal, fl: Flavour) -> String {
    if !is_true(v) {
        return String::new();
    }
    let ms = match v {
        PsVal::Int(n) => *n as f64,
        PsVal::Dec { neg, mant, scale } => {
            let d = format!("{}{mant}e-{scale}", if *neg { "-" } else { "" });
            d.parse().unwrap_or(f64::NAN)
        }
        PsVal::Big(b) => b.parse().unwrap_or(f64::NAN),
        PsVal::Dbl(d) => *d,
        PsVal::Str(t) => match plain_number(t) {
            Some(d) => d,
            None => return String::new(),
        },
        PsVal::Bool(true) if fl == Flavour::Desktop => 1.0,
        _ => return String::new(),
    };
    let max = (i64::MAX / 10_000) as f64;
    let ticks = if ms.is_nan() {
        return String::new();
    } else if fl == Flavour::Desktop {
        let millis = ms + if ms >= 0.0 { 0.5 } else { -0.5 };
        // .NET Framework's TimeSpan.Interval tests against Int64.MinValue /
        // TicksPerMillisecond, which C# truncates to -max, not -max - 1
        if millis > max || millis < -max {
            return String::new();
        }
        (millis as i64) * 10_000
    } else {
        let ticks = ms * 10_000.0;
        if ticks >= i64::MAX as f64 || ticks < i64::MIN as f64 {
            return String::new();
        }
        ticks as i64
    };
    let t = ticks.unsigned_abs();
    format!(
        "{:02}:{:02}:{:02}",
        t / 36_000_000_000 % 24,
        t / 600_000_000 % 60,
        t / 10_000_000 % 60
    )
}

/// A string PowerShell converts to a double alike in both editions: white
/// space around an optional sign, digits, a fraction and an exponent.
fn plain_number(t: &str) -> Option<f64> {
    let t = t.trim();
    let body = t.strip_prefix(['+', '-']).unwrap_or(t);
    let digits = body.split(['e', 'E']).next().unwrap_or_default();
    let ok = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && digits.bytes().any(|b| b.is_ascii_digit())
        && body
            .bytes()
            .all(|b| b.is_ascii_digit() || b".eE+-".contains(&b));
    if ok { t.parse().ok() } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Flavour::{Core, Desktop};

    fn lines(text: &str) -> Vec<Entry> {
        let v: Vec<String> = text.lines().map(str::to_string).collect();
        entries_of_lines(&v, Desktop)
    }

    #[test]
    fn a_tail_drops_its_first_line_and_a_user_line_goes() {
        let bytes = b"{\"type\":\"error\",\"message\":\"cut\"}\n{\"TYPE\":\"USER\"}\n{\"type\":\"error\",\"message\":\"kept\"}\n";
        let kept = kept_lines(bytes, true, Desktop);
        assert_eq!(kept, ["{\"type\":\"error\",\"message\":\"kept\"}"]);
        assert_eq!(kept_lines(bytes, false, Desktop).len(), 2);
    }

    #[test]
    fn a_log_held_open_for_writing_is_still_read() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/core-joblog");
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("held.jsonl");
        std::fs::write(&log, "{\"type\":\"error\",\"message\":\"kept\"}\n").unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&log)
            .unwrap();
        assert_eq!(entries_at(&log, 0, Desktop).len(), 1);
        drop(held);
    }

    #[test]
    fn a_copilot_log_reads_as_its_turns_and_its_exit() {
        let lines: Vec<String> = [
            r#"{"type":"session.start","data":{"sessionId":"a6171c72","selectedModel":"gpt-4.1","context":{"cwd":"C:\\w"}}}"#,
            r#"{"type":"session.resume","data":{"selectedModel":"gpt-4.1"}}"#,
            r#"{"type":"assistant.message","data":{"content":"stub says PLAIN"}}"#,
            r#"{"type":"tool.execution_start","data":{"toolCallId":"call_1","toolName":"powershell","arguments":{"command":"New-Item -ItemType File made-by-tool.txt"}}}"#,
            r#"{"type":"tool.execution_complete","data":{"toolCallId":"call_1","success":false,"error":{"message":"Permission denied","code":"denied"}}}"#,
            r#"{"type":"result","sessionId":"a6171c72","exitCode":0,"usage":{"sessionDurationMs":5000}}"#,
            r#"{"type":"result","sessionId":"a6171c72","exitCode":1,"usage":{}}"#,
        ]
        .map(String::from)
        .into();
        let got: Vec<String> = entries_of_lines(&lines, Desktop)
            .into_iter()
            .map(|e| e.text)
            .collect();
        assert_eq!(
            got,
            [
                "session a6171c72 \u{b7} gpt-4.1 \u{b7} Copilot CLI",
                "session resumed \u{b7} gpt-4.1 \u{b7} Copilot CLI",
                "stub says PLAIN",
                "powershell New-Item -ItemType File made-by-tool.txt",
                "powershell",
                "exit 0 \u{b7} 00:00:05",
                "exit 1 \u{b7} "
            ]
        );
    }

    #[test]
    fn a_result_says_its_time() {
        let e = lines(
            "{\"type\":\"result\",\"subtype\":\"success\",\"num_turns\":3,\"duration_ms\":3723000}",
        );
        assert_eq!(
            e,
            [Entry {
                kind: Kind::Result,
                text: "success \u{b7} 3 turns \u{b7} 01:02:03".into()
            }]
        );
    }

    fn e(kind: Kind, text: &str) -> Entry {
        Entry {
            kind,
            text: text.into(),
        }
    }

    #[test]
    fn an_agy_step_is_one_text_entry_when_it_is_done() {
        let step = |state: &str, d: &str| {
            format!(
                "{{\"event\":\"step_update\",\"step_update\":{{\"step_index\":16,\"state\":\"{state}\",\"step_type\":\"agent_response\",\"text_delta\":\"{d}\"}}}}"
            )
        };
        let got = lines(
            &[
                step("ACTIVE", "Wrote"),
                step("ACTIVE", " ok"),
                step("DONE", "\\n"),
            ]
            .join("\n"),
        );
        assert_eq!(got, [e(Kind::Text, "Wrote ok\n")]);
        assert_eq!(lines(&step("ACTIVE", "cut")), []);
    }

    #[test]
    fn an_agy_run_ends_with_what_it_named_and_no_time() {
        let got = lines(
            "{\"event\":\"result\",\"result\":{\"status\":\"ERROR\",\"finished_reason\":\"print_timeout\",\"duration_seconds\":45209,\"num_turns\":2,\"denied_actions\":[{\"action\":\"write_file\",\"display_name\":\"Edit\"}]}}",
        );
        assert_eq!(
            got,
            [
                e(Kind::Error, "timed out"),
                e(Kind::Denied, "Edit"),
                e(Kind::Result, "ERROR \u{b7} 2 turns")
            ]
        );
    }

    #[test]
    fn a_claude_stream_event_is_not_agys() {
        // `event` is an object there
        let got = lines("{\"type\":\"stream_event\",\"event\":{\"type\":\"message_start\"}}");
        assert_eq!(got, []);
    }

    #[test]
    fn the_editions_round_a_part_of_a_millisecond_apart() {
        assert_eq!(duration(&PsVal::Dbl(999.6), Desktop), "00:00:01");
        assert_eq!(duration(&PsVal::Dbl(999.6), Core), "00:00:00");
        assert_eq!(duration(&PsVal::Dbl(-1500.0), Desktop), "00:00:01");
        assert_eq!(duration(&PsVal::Str("abc".into()), Desktop), "");
    }

    /// What a `duration_ms` FromMilliseconds refuses gives no time: the
    /// vector leaves these out (its harness has a try, which the throw
    /// reaches), and they were probed in a caller with none.
    #[test]
    fn a_duration_that_is_refused_gives_no_time() {
        for fl in [Desktop, Core] {
            assert_eq!(duration(&PsVal::Dbl(1e20), fl), "");
            assert_eq!(duration(&PsVal::Big("99999999999999999999".into()), fl), "");
            assert_eq!(duration(&PsVal::Str("soon".into()), fl), "");
            assert_eq!(duration(&PsVal::Dbl(f64::NAN), fl), "");
            assert_eq!(
                duration(&PsVal::Arr(vec![PsVal::Int(1), PsVal::Int(2)]), fl),
                ""
            );
            assert_eq!(duration(&PsVal::Obj(Vec::new()), fl), "");
        }
        // 5.1's negative edge is -922337203685477 ms (probed:
        // FromMilliseconds throws there, and for -922337203685476.6, and
        // takes -922337203685476.5); pwsh 7 takes -922337203685477
        assert_eq!(duration(&PsVal::Int(-922_337_203_685_477), Desktop), "");
        assert_eq!(duration(&PsVal::Dbl(-922_337_203_685_476.6), Desktop), "");
        assert_eq!(
            duration(&PsVal::Dbl(-922_337_203_685_476.5), Desktop),
            "02:48:05"
        );
        assert_eq!(
            duration(&PsVal::Int(-922_337_203_685_477), Core),
            "02:48:05"
        );
        // true is 1 ms in 5.1, and pwsh 7 finds no overload for it
        assert_eq!(duration(&PsVal::Bool(true), Desktop), "00:00:00");
        assert_eq!(duration(&PsVal::Bool(true), Core), "");
        assert_eq!(duration(&PsVal::Bool(false), Desktop), "");
    }
}
