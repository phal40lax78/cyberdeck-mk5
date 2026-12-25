// The token saver's hook (docs/maintenance-spec.md 8.1 and 8.2): Claude Code's
// PreToolUse input in, a deny, a warning or nothing out. The rules are the
// user's guard's (tests/setup/guard-wait.py, the frozen copy), ported exactly:
// every wait is a background wait, so Monitor is stopped always, and a
// foreground Bash that polls, follows a file, waits on a process or sleeps ten
// seconds or more is stopped (Deny) or said (Warn). native/vectors/hook-wait.json
// is the guard run over each input; the tests below run every case of it.
//
// The hook must never block a call on its own error: whatever goes wrong here
// (no input, no JSON, no choices.json, a rule that cannot compile) is nothing
// printed and exit 0, as the guard's own raise is. It never answers `allow`
// or `ask`: an allow would skip the user's own permission rules.
//
// Known, kept: a command that names `while` and `sleep` as plain words (a
// commit message, a heredoc) is stopped, as the guard stops it; stripping
// quoted text would also hide `bash -c "while ...; do sleep 5; done"`, a real
// wait (spec 8.1). The cases of the vector pin it.
//
// Differences from Python's `json` and `float` that no input of Claude Code
// meets, and so are not ported: NaN and Infinity as JSON values, an escaped
// lone surrogate, and a non-ASCII digit as a sleep's number.

use std::io::Read;
use std::path::PathBuf;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Value, json};

use crate::maint::env::Env;
use chatq_core::setupchoices;

/// The most of stdin that is read to be parsed; the rest is read and dropped
/// (spec 8.2 step 1). A hook input is a few kilobytes.
pub const MAX_INPUT: u64 = 1 << 20;

/// What the user chose (`tokenSaver` of choices.json, spec 5.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Warn,
    Deny,
}

impl Mode {
    /// `warn` and `deny`; anything else (and the file's default) is off.
    pub fn of(token_saver: &str) -> Mode {
        match token_saver {
            "warn" => Mode::Warn,
            "deny" => Mode::Deny,
            _ => Mode::Off,
        }
    }
}

/// Why a call is stopped.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    /// a Monitor call: always
    Monitor,
    /// a foreground Bash that waits: what it does, as the guard names it
    Waits(&'static str),
    /// a foreground Bash that sleeps this many seconds
    Sleeps(f64),
}

/// The guard's `REASON_TAIL`, after its first words.
const ADVICE: &str = "run the command itself (or `chatqd.exe run wait <id>` for a chatrun, or a script that loops until the condition holds and then exits) as Bash with run_in_background: true. You are notified once, when it exits; meanwhile do other work or end the turn. Never poll, and never use Monitor.";

/// One pattern of the guard, compiled when a command could match it. `needs`
/// is a word (lower case, ASCII) every match holds, so an ASCII command that
/// lacks it never builds the regex (a non-ASCII one goes through the pattern,
/// whose case-blind match is Unicode's): the hook runs once per Bash call, and
/// most calls are `git status`.
struct Rule {
    needs: &'static str,
    pat: &'static str,
    /// what a match of a wait is called (empty for a sleep)
    what: &'static str,
    re: OnceLock<Option<Regex>>,
}

impl Rule {
    const fn new(needs: &'static str, pat: &'static str, what: &'static str) -> Rule {
        Rule {
            needs,
            pat,
            what,
            re: OnceLock::new(),
        }
    }

    /// The regex, case-blind, when `cmd` could match it. A pattern that fails
    /// to compile is None (the hook passes what it cannot judge); the vector's
    /// cases fail then.
    fn regex(&self, cmd: &Cmd) -> Option<&Regex> {
        if cmd.ascii && !cmd.lower.contains(self.needs) {
            return None;
        }
        self.re
            .get_or_init(|| Regex::new(&format!("(?i){}", self.pat)).ok())
            .as_ref()
    }
}

/// The command, and what [Rule::regex]'s quick test asks of it.
struct Cmd<'a> {
    text: &'a str,
    ascii: bool,
    lower: String,
}

/// The waits of spec 8.1 (3), in the guard's order, each with its name.
static WAITS: [Rule; 8] = [
    Rule::new(
        "sleep",
        r"(\b(while|until)\b|\bfor\s+\w+\s+in\b|\b(for|foreach|do)\s*[({])[\s\S]*\b(sleep|Start-Sleep)\b",
        "a polling loop",
    ),
    Rule::new(
        "tail",
        r"\btail\b[^|;&\n]*\s(-[a-zA-Z]*[fF]\b|--follow)",
        "tail -f",
    ),
    Rule::new(
        "get-content",
        r"\bGet-Content\b[^|;&\n]*\s-Wait\b",
        "Get-Content -Wait",
    ),
    Rule::new("wait-", r"\bWait-(Process|Job|Event)\b", "a Wait- cmdlet"),
    Rule::new("inotifywait", r"\binotifywait\b", "inotifywait"),
    Rule::new("watch", r"(^|[;&|(\s])watch\s+-?\w", "watch"),
    Rule::new(
        "chatqd",
        r"\bchatqd(\.exe)?\b[^|;&\n]*\brun\s+wait\b",
        "chatqd run wait",
    ),
    Rule::new("chatrun", r"\bchatrun\b[^|;&\n]*\s-Wait\b", "chatrun -Wait"),
];

/// The sleeps of spec 8.1 (4): the number is group 1, the unit group 2.
static SLEEPS: [Rule; 3] = [
    Rule::new("sleep", r"\bsleep\s+([\d.]+)\s*([smhd]?)\b", ""),
    Rule::new(
        "start-sleep",
        r"\bStart-Sleep\b[^|;&\n]*?(?:-Seconds\s+|-s\s+|\s)([\d.]+)()",
        "",
    ),
    Rule::new("timeout", r"\btimeout(?:\.exe)?\s+/t\s+([\d.]+)()", ""),
];

/// A sleep of this many seconds or more is a wait.
const SLEEP_LIMIT: f64 = 10.0;

/// The seconds a unit stands for; None for a unit the pattern cannot give.
fn unit(u: &str) -> Option<f64> {
    match u.to_ascii_lowercase().as_str() {
        "" | "s" => Some(1.0),
        "m" => Some(60.0),
        "h" => Some(3600.0),
        "d" => Some(86400.0),
        _ => None,
    }
}

/// What a foreground command's text waits on: the guard's order, the waits
/// first, then the first sleep of ten seconds or more.
fn wait_in(text: &str) -> Option<Found> {
    let cmd = Cmd {
        text,
        ascii: text.is_ascii(),
        lower: text.to_ascii_lowercase(),
    };
    if let Some(r) = WAITS
        .iter()
        .find(|r| r.regex(&cmd).is_some_and(|re| re.is_match(cmd.text)))
    {
        return Some(Found::Waits(r.what));
    }
    for re in SLEEPS.iter().filter_map(|r| r.regex(&cmd)) {
        for c in re.captures_iter(cmd.text) {
            let n = c.get(1).map_or("", |m| m.as_str());
            let u = c.get(2).map_or("", |m| m.as_str());
            // a number that is none (`1.2.3`) is skipped, as the guard does
            let (Ok(n), Some(u)) = (n.parse::<f64>(), unit(u)) else {
                continue;
            };
            let secs = n * u;
            if secs >= SLEEP_LIMIT {
                return Some(Found::Sleeps(secs));
            }
        }
    }
    None
}

/// The rules of spec 8.1 over one tool call: `tool` is `Monitor` or `Bash`.
pub fn find(tool: &str, input: &Value) -> Option<Found> {
    if tool == "Monitor" {
        return Some(Found::Monitor);
    }
    if tool != "Bash" {
        return None;
    }
    // the guard's `tool_input or {}`: null and an empty value are no input;
    // a string or a list it would call `.get` on, and raise
    let input = input.as_object()?;
    // only the JSON `true`; the string "true" is foreground
    if input.get("run_in_background") == Some(&Value::Bool(true)) {
        return None;
    }
    // a command that is no string is "" (or raises in the guard): nothing
    wait_in(input.get("command")?.as_str()?)
}

/// Python's `%g`: six significant digits, no trailing zeros, an exponent
/// below 1e-4 and from 1e6 (the guard says its sleep so).
fn fmt_g(x: f64) -> String {
    if x.is_infinite() {
        return if x < 0.0 { "-inf" } else { "inf" }.into();
    }
    if x == 0.0 {
        return "0".into();
    }
    fn trim(s: &str) -> &str {
        if s.contains('.') {
            s.trim_end_matches('0').trim_end_matches('.')
        } else {
            s
        }
    }
    let sci = format!("{x:.5e}");
    let Some((mant, exp)) = sci.split_once('e') else {
        return sci;
    };
    let Ok(exp) = exp.parse::<i32>() else {
        return sci;
    };
    if !(-4..6).contains(&exp) {
        let sign = if exp < 0 { '-' } else { '+' };
        format!("{}e{sign}{:02}", trim(mant), exp.abs())
    } else {
        let decimals = (5 - exp).max(0) as usize;
        trim(&format!("{x:.decimals$}")).to_string()
    }
}

impl Found {
    /// The first sentence of the saver's words (spec 8.2).
    fn why(&self) -> String {
        match self {
            Found::Monitor => "Monitor wakes the model on every event, a full turn each (11.9M tokens once, to watch tests pass).".into(),
            Found::Waits(what) => format!("this foreground command waits ({what})."),
            Found::Sleeps(secs) => format!("this foreground command sleeps {} s.", fmt_g(*secs)),
        }
    }
}

/// What the hook prints for `found` in `mode`, or None for off: Deny is a
/// PreToolUse deny; Warn is `additionalContext` with no `permissionDecision`,
/// so the call goes on. Never `allow` or `ask`.
pub fn answer(mode: Mode, found: &Found) -> Option<Value> {
    match mode {
        Mode::Off => None,
        Mode::Deny => Some(json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason":
                format!("Blocked: {} Wait in the background instead: {ADVICE}", found.why()),
        }})),
        Mode::Warn => Some(json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "additionalContext": format!(
                "Chat Manager's token saver: {} This went through. Next time, wait in the background: {ADVICE}",
                found.why()
            ),
        }})),
    }
}

/// stdin as a JSON value: at most [MAX_INPUT] bytes read to be parsed, the
/// rest read and dropped; None for more than that, for a read that fails and
/// for what is no JSON.
fn read_input(stdin: &mut dyn Read) -> Option<Value> {
    let mut buf = Vec::new();
    (&mut *stdin)
        .take(MAX_INPUT + 1)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() as u64 > MAX_INPUT {
        // the writer is let finish; nothing of it is parsed
        let _ = std::io::copy(stdin, &mut std::io::sink());
        return None;
    }
    serde_json::from_slice(&buf).ok()
}

/// `<root>/data/setup/choices.json`'s `tokenSaver`, off for a file that is
/// missing, unreadable or of a newer format ([setupchoices::read] says so).
pub fn mode_in(env: &Env) -> Mode {
    let path: PathBuf = env.setup_dir().join("choices.json");
    Mode::of(&setupchoices::read(&path).token_saver)
}

/// `hook wait` (spec 8.2): what to print for the hook input on `stdin`, or
/// nothing. `mode` is asked only once the call is a Bash or a Monitor call.
pub fn run_with(stdin: &mut dyn Read, mode: &dyn Fn() -> Mode) -> Option<Value> {
    let doc = read_input(stdin)?;
    // no tool_name, or another tool: nothing, and no file is read
    let tool = doc.get("tool_name")?.as_str()?;
    if tool != "Bash" && tool != "Monitor" {
        return None;
    }
    let mode = mode();
    if mode == Mode::Off {
        return None;
    }
    let found = find(tool, doc.get("tool_input").unwrap_or(&Value::Null))?;
    answer(mode, &found)
}

/// [run_with] for the root `env` names.
pub fn run(env: &Env, stdin: &mut dyn Read) -> Option<Value> {
    run_with(stdin, &|| mode_in(env))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::scratch;
    use std::cell::Cell;
    use std::fs;
    use std::io;

    /// The text of a hook input.
    fn stdin_of(case: &Value) -> Vec<u8> {
        match case.get("raw").and_then(Value::as_str) {
            Some(raw) => raw.as_bytes().to_vec(),
            None => serde_json::to_vec(&case["input"]).unwrap(),
        }
    }

    fn go(bytes: &[u8], mode: Mode) -> Option<Value> {
        run_with(&mut &bytes[..], &|| mode)
    }

    fn bash(command: &str) -> Vec<u8> {
        serde_json::to_vec(&json!({"tool_name": "Bash", "tool_input": {"command": command}}))
            .unwrap()
    }

    fn reason(v: &Value) -> &str {
        v["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap()
    }

    fn vector() -> Vec<Value> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/hook-wait.json");
        let file: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        file["cases"].as_array().unwrap().clone()
    }

    /// Every case of hook-wait.json, in both modes: the guard's deny reason
    /// word for word under Deny, the warning under Warn, nothing where the
    /// guard prints nothing or raises.
    #[test]
    fn every_case_of_hook_wait() {
        let cases = vector();
        assert!(cases.len() >= 90, "{} cases", cases.len());
        for case in &cases {
            let name = case["name"].as_str().unwrap();
            let bytes = stdin_of(case);
            let deny = go(&bytes, Mode::Deny);
            let warn = go(&bytes, Mode::Warn);
            assert_eq!(go(&bytes, Mode::Off), None, "{name}: off");
            match case["expect"].as_object() {
                None => {
                    assert_eq!(deny, None, "{name}: deny");
                    assert_eq!(warn, None, "{name}: warn");
                }
                Some(e) => {
                    let want = json!({"hookSpecificOutput": {
                        "hookEventName": "PreToolUse",
                        "permissionDecision": "deny",
                        "permissionDecisionReason": e["deny"],
                    }});
                    assert_eq!(deny, Some(want), "{name}: deny");
                    let want = json!({"hookSpecificOutput": {
                        "hookEventName": "PreToolUse",
                        "additionalContext": e["warn"],
                    }});
                    assert_eq!(warn, Some(want), "{name}: warn");
                }
            }
        }
    }

    /// The cases the spec 10.1 names are all in the vector.
    #[test]
    fn the_vector_holds_the_named_cases() {
        let names: Vec<String> = vector()
            .iter()
            .map(|c| c["name"].as_str().unwrap().to_string())
            .collect();
        for want in [
            "monitor_denied",
            "monitor_warned",
            "background_bash_passes",
            "while_sleep_loop",
            "until_loop",
            "for_in_loop_with_sleep",
            "foreach_brace_start_sleep",
            "do_block_sleep",
            "tail_f",
            "tail_capital_F",
            "tail_follow",
            "tail_n_without_f_passes",
            "get_content_wait",
            "wait_process",
            "wait_job",
            "wait_event",
            "inotifywait",
            "watch_n",
            "watch_as_a_word_in_text_passes",
            "chatqd_run_wait",
            "chatqd_exe_run_wait",
            "chatrun_wait",
            "sleep_9_passes",
            "sleep_10_denied",
            "sleep_1m",
            "sleep_0_5h",
            "start_sleep_seconds_12",
            "start_sleep_s_30",
            "timeout_t_15",
            "timeout_exe_t_5_passes",
            "while_and_sleep_as_words_denied",
            "other_tool_nothing",
            "bad_json_nothing",
            "run_in_background_string_true_is_foreground",
            "command_missing_nothing",
            "command_not_a_string_nothing",
            "tool_input_null_nothing",
        ] {
            assert!(names.iter().any(|n| n == want), "{want}");
        }
        // a case where the guard raises says so
        let by: Vec<_> = vector()
            .into_iter()
            .filter(|c| c.get("by").is_some())
            .collect();
        assert!(by.iter().all(|c| c["expect"].is_null()));
        assert!(!by.is_empty());
    }

    #[test]
    fn warn_never_carries_a_permission_decision() {
        for bytes in [
            bash("tail -f x.log"),
            bash("sleep 30"),
            serde_json::to_vec(&json!({"tool_name": "Monitor", "tool_input": {}})).unwrap(),
        ] {
            let v = go(&bytes, Mode::Warn).unwrap();
            let out = v["hookSpecificOutput"].as_object().unwrap();
            assert!(!out.contains_key("permissionDecision"));
            assert!(!out.contains_key("permissionDecisionReason"));
            assert_eq!(out["hookEventName"], "PreToolUse");
            assert!(
                out["additionalContext"]
                    .as_str()
                    .unwrap()
                    .starts_with("Chat Manager's token saver: ")
            );
            assert_eq!(out.len(), 2);
        }
        // and a deny is never an allow or an ask
        let v = go(&bash("tail -f x.log"), Mode::Deny).unwrap();
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
    }

    #[test]
    fn the_words_are_the_guards() {
        let v = go(&bash("sleep 12"), Mode::Deny).unwrap();
        assert!(reason(&v).starts_with("Blocked: this foreground command sleeps 12 s. Wait in the background instead: run the command itself (or `chatqd.exe run wait <id>`"));
        assert!(reason(&v).ends_with("Never poll, and never use Monitor."));
        let v = go(&bash("sleep 12"), Mode::Warn).unwrap();
        let said = v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap();
        assert!(said.starts_with("Chat Manager's token saver: this foreground command sleeps 12 s. This went through. Next time, wait in the background: run the command itself"));
    }

    #[test]
    fn off_prints_nothing_and_a_mode_is_read_once_per_call() {
        let asked = Cell::new(0);
        let count = || {
            asked.set(asked.get() + 1);
            Mode::Off
        };
        let b = bash("tail -f x.log");
        assert_eq!(run_with(&mut &b[..], &count), None);
        assert_eq!(asked.get(), 1);
    }

    /// Another tool, a missing tool_name and no JSON ask for no mode at all:
    /// no file is read (spec 8.2 step 2).
    #[test]
    fn other_tools_read_no_file() {
        let asked = Cell::new(false);
        let count = || {
            asked.set(true);
            Mode::Deny
        };
        for text in [
            r#"{"tool_name":"Read","tool_input":{"file_path":"x"}}"#,
            r#"{"tool_name":"bash","tool_input":{"command":"tail -f x"}}"#,
            r#"{"tool_name":5}"#,
            r#"{"tool_name":null}"#,
            r#"{"tool_input":{"command":"tail -f x"}}"#,
            r#"[1,2]"#,
            "not json",
            "",
        ] {
            assert_eq!(run_with(&mut text.as_bytes(), &count), None, "{text}");
        }
        assert!(!asked.get());
        // a Bash or Monitor call asks
        let b = bash("ls");
        assert_eq!(run_with(&mut &b[..], &count), None);
        assert!(asked.get());
    }

    /// A reader that counts what is taken from it.
    struct Counting<'a> {
        left: &'a [u8],
        taken: usize,
    }

    impl Read for Counting<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.left.len().min(buf.len()).min(64 * 1024);
            buf[..n].copy_from_slice(&self.left[..n]);
            self.left = &self.left[n..];
            self.taken += n;
            Ok(n)
        }
    }

    #[test]
    fn stdin_past_1mb_is_dropped_not_parsed() {
        // a Monitor call that would be denied, padded past the cap
        let pad = "x".repeat(MAX_INPUT as usize);
        let big = format!(r#"{{"tool_name":"Monitor","tool_input":{{"d":"{pad}"}}}}"#);
        assert!(big.len() as u64 > MAX_INPUT);
        let mut r = Counting {
            left: big.as_bytes(),
            taken: 0,
        };
        assert_eq!(run_with(&mut r, &|| Mode::Deny), None);
        // all of it was read, so the writer is not left blocked on a pipe
        assert_eq!(r.taken, big.len());
        // just under the cap is parsed
        let pad = "x".repeat(MAX_INPUT as usize - 200);
        let ok = format!(r#"{{"tool_name":"Monitor","tool_input":{{"d":"{pad}"}}}}"#);
        assert!((ok.len() as u64) <= MAX_INPUT);
        assert!(go(ok.as_bytes(), Mode::Deny).is_some());
    }

    #[test]
    fn a_read_that_fails_passes_the_call() {
        struct Broken;
        impl Read for Broken {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("the pipe broke"))
            }
        }
        assert_eq!(run_with(&mut Broken, &|| Mode::Deny), None);
    }

    #[test]
    fn invalid_utf8_passes_the_call() {
        let mut b = br#"{"tool_name":"Monitor","x":""#.to_vec();
        b.extend([0xff, 0xfe]);
        b.extend(br#""}"#);
        assert_eq!(go(&b, Mode::Deny), None);
    }

    #[test]
    fn a_sleep_is_said_as_pythons_g() {
        for (x, want) in [
            (10.0, "10"),
            (10.5, "10.5"),
            (90.0, "90"),
            (1800.0, "1800"),
            (123456.789, "123457"),
            (999999.4, "999999"),
            (999999.6, "1e+06"),
            (1234567.0, "1.23457e+06"),
            (172800.0, "172800"),
            (1e20, "1e+20"),
            (0.5, "0.5"),
            (0.0001, "0.0001"),
            (0.00001234, "1.234e-05"),
            (0.0, "0"),
            (f64::INFINITY, "inf"),
        ] {
            assert_eq!(fmt_g(x), want, "{x}");
        }
    }

    #[test]
    fn a_sleep_below_the_limit_or_with_no_number_is_nothing() {
        for c in [
            "sleep 9",
            "sleep 9.99",
            "sleep 1.2.3",
            "sleep .",
            "Start-Sleep 9",
            "timeout.exe /t 5",
            "sleep",
            "sleep abc",
            "asleep 30",
        ] {
            assert_eq!(wait_in(c), None, "{c}");
        }
        assert_eq!(wait_in("sleep 5; sleep 20"), Some(Found::Sleeps(20.0)));
        assert_eq!(wait_in("sleep 1.5M"), Some(Found::Sleeps(90.0)));
    }

    /// The saver reads choices.json: warn and deny turn it on; off, a file
    /// that is missing, unreadable, a mode that is none and a newer format
    /// leave it off (spec 8.2 step 3).
    #[test]
    fn the_mode_is_read_from_choices_json() {
        let base = scratch("hook-wait", "mode");
        let env = Env::under(&base.join("home"), &base.join("root"));
        let monitor = br#"{"tool_name":"Monitor","tool_input":{}}"#;
        let say = |env: &Env| run(env, &mut &monitor[..]);
        // no file at all, not even the folder
        assert_eq!(mode_in(&env), Mode::Off);
        assert_eq!(say(&env), None);
        let dir = env.setup_dir();
        fs::create_dir_all(&dir).unwrap();
        let put = |text: &str| fs::write(dir.join("choices.json"), text).unwrap();
        for (text, want) in [
            (r#"{"format":1,"tokenSaver":"deny"}"#, Mode::Deny),
            (r#"{"format":1,"tokenSaver":"warn"}"#, Mode::Warn),
            (r#"{"format":1,"tokenSaver":"off"}"#, Mode::Off),
            (r#"{"format":1,"tokenSaver":"loud"}"#, Mode::Off),
            (r#"{"format":1,"tokenSaver":5}"#, Mode::Off),
            (r#"{"format":1}"#, Mode::Off),
            (r#"{"format":2,"tokenSaver":"deny"}"#, Mode::Off),
            ("not json", Mode::Off),
            ("", Mode::Off),
        ] {
            put(text);
            assert_eq!(mode_in(&env), want, "{text}");
            assert_eq!(say(&env).is_some(), want != Mode::Off, "{text}");
        }
        put(r#"{"format":1,"tokenSaver":"deny"}"#);
        let v = say(&env).unwrap();
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
        put(r#"{"format":1,"tokenSaver":"warn"}"#);
        let v = say(&env).unwrap();
        assert!(v["hookSpecificOutput"].get("permissionDecision").is_none());
        // a folder where the file should be is a file that cannot be read
        fs::remove_file(dir.join("choices.json")).unwrap();
        fs::create_dir(dir.join("choices.json")).unwrap();
        assert_eq!(say(&env), None);
    }

    /// The hook reads and writes nothing but choices.json (and not that for
    /// another tool): the root's data holds what the test put there.
    #[test]
    fn the_hook_writes_nothing() {
        let base = scratch("hook-wait", "writes-nothing");
        let env = Env::under(&base.join("home"), &base.join("root"));
        let dir = env.setup_dir();
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("choices.json"),
            r#"{"format":1,"tokenSaver":"deny"}"#,
        )
        .unwrap();
        for c in ["tail -f x", "sleep 60", "ls"] {
            let b = bash(c);
            let _ = run(&env, &mut &b[..]);
        }
        let mut names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["choices.json"]);
        assert!(!env.data().join("logs").exists());
    }
}
