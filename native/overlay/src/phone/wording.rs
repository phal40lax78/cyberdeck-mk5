// What the phone setup window says for each error code of an op
// (docs/phone-setup-slint-spec.md 4.5, 7.5): the backend's own text keeps its
// switch names for the console, and this table is the one place the window
// turns a code into words with none. A code with no row shows the backend's
// text as it came.
//
// Which codes the backend has is read from its Rust sources by a test below
// (`every_backend_code_has_wording`), so a code added there without a row here
// fails a build instead of reaching the window as `chatnotify -...` text.

/// The window's words for `code`, given the backend's `text` for it (its
/// `error`, or a message's `text`). An unknown code gives `text` unchanged.
pub fn say(code: &str, text: &str) -> String {
    let after = |prefix: &str| text.strip_prefix(prefix).unwrap_or(text).to_string();
    match code {
        // the codes the window makes itself (4.5)
        "spawn" => format!("chatq's program did not start: {text}"),
        "load" => "chatq's scripts did not load - data/logs/phone-setup.log says why".into(),
        "ended" => "it ended without saying how it went".into(),
        // chatqd wrote and sent nothing: ops.rs says which file or why
        "declined" => text.to_string(),
        "fault" => format!("something went wrong: {text}"),
        // `chatqd pair` or `phone` ended with no word on what it did: ops.rs words it
        // for the op
        "doubt" => text.to_string(),
        "read-timeout" => {
            "the settings could not be read - no answer in 30 s".into()
        }
        // the change set's refusals: the texts the WPF window had
        "need-device" => "Tick at least one device.".into(),
        "need-event" => "Tick at least one event.".into(),
        // the backend says "Quiet minutes", a box this window does not have
        "bad-quiet" => "At this PC: the saved time is not 0 to 1440 minutes - pick one.".into(),
        "ntfy-no-topic" => "ntfy: a server or token needs the topic too.".into(),
        "ntfy-https" => "ntfy server: https only, like https://ntfy.sh".into(),
        "bad-usage" => "Usage: up to three whole percents from 1 to 99.".into(),
        "bad-task-min" => "VS Code tasks: a whole number of seconds from 0 to 86400.".into(),
        "bad-quiet-hours" => "Quiet hours: times like 07:00, and not the same twice.".into(),
        // the rest of the backend's codes
        "no-way" => "Pairing needs Join or an ntfy topic first.".into(),
        "config-busy" => "config.json is busy - nothing saved, try again".into(),
        "refused" => format!("not saved: {text}"),
        "no-link-channel" => "nothing can carry a reply link to the phone yet - paste a Join key, set ntfy on an https server, or tick \"Give it the reply link too\" on the Connections tab".into(),
        "keypair" | "replies-reset" | "replies-write" | "replies-read" | "qr" | "not-sent"
        | "bad-code" | "replaced" => text.to_string(),
        // names no switch as it is
        "ask-no-chatqd" => text.to_string(),
        "config-save" => match text.strip_prefix("could not save config.json: ") {
            Some(x) => format!("config.json could not be saved - {x}"),
            None => text.to_string(),
        },
        "qr-too-long" => {
            "the pairing link is too long for a QR code - Pair phone sends it as an alert instead"
                .into()
        }
        "no-channel" => "no phone channel yet - paste the Join key first".into(),
        "no-pairing" => "no pairing is waiting - Pair phone starts one".into(),
        "no-answer" => "that answer is no longer waiting - confirm one of those listed now".into(),
        "same-code" => {
            // "<n> answers have that code - pair again (chatnotify -Pair)"
            let n: String = text.chars().take_while(|c| c.is_ascii_digit()).collect();
            if n.is_empty() {
                "more than one answer has that code - press Pair phone to start again".into()
            } else {
                format!("{n} answers have that code - press Pair phone to start again")
            }
        }
        "key-unreadable" => {
            "that answer's key cannot be read here - press Pair phone to start again".into()
        }
        "no-key" => "Paste the API key first.".into(),
        "join-timeout" => "Join did not answer in 15 s - try again".into(),
        "join-unreachable" => format!("Could not reach Join: {}", after("could not reach Join: ")),
        "join-refused" => "Join refused the API key".into(),
        "join-error" => format!("Join: {text}"),
        // messages that name a switch (4.5, last table)
        "reply-no-channel" => "a reply needs an alert to tap - paste a Join key first".into(),
        "links-no-command" => {
            "the command will get the reply link - no command is set yet".into()
        }
        "ask-no-pair" => {
            "no phone is paired - the questions only show at the PC until Pair phone pairs one"
                .into()
        }
        "ask-hook-kept" | "ask-plugin-kept" => {
            // "... - <say>; chatnotify -Ask off again": the detail stays, the
            // advice is the window's
            let body = text
                .strip_suffix("; chatnotify -Ask off again")
                .unwrap_or(text);
            format!("{body}; tick and untick it, then Save again")
        }
        "permit-no-pair" => {
            "no phone is paired, so runs deny as before - Pair phone pairs one".into()
        }
        "permit-reply-off" => {
            "replies from the phone are off, so runs deny as before - tick Reply from the phone"
                .into()
        }
        "permit-chats-no-chatqd" => {
            "approvals in your own chats need the native engine, which is not in use here - not switched on"
                .into()
        }
        "permit-chats-no-pair" => {
            "no phone is paired, so your chats' prompts only show at the PC - Pair phone pairs one"
                .into()
        }
        "permit-chats-reply-off" => {
            "replies from the phone are off, so your chats' prompts only show at the PC - tick Reply from the phone"
                .into()
        }
        "permit-hook-kept" | "permit-plugin-kept" => {
            let body = text
                .strip_suffix("; chatnotify -PermitChats off again")
                .unwrap_or(text);
            format!("{body}; tick and untick it, then Save again")
        }
        "permit-in-off" => {
            let body = text.split_once(" start with ").map_or(text, |(b, _)| b);
            format!("{body} start once Approve tool calls in your own chats is ticked")
        }
        "say-no-join" => "reading aloud is Join's - paste a Join key first".into(),
        _ => text.to_string(),
    }
}

/// Every code with a row in [say].
#[allow(dead_code)] // the tests use it
pub const CODES: &[&str] = &[
    "spawn",
    "load",
    "ended",
    "declined",
    "fault",
    "doubt",
    "read-timeout",
    "need-device",
    "need-event",
    "bad-quiet",
    "ntfy-no-topic",
    "ntfy-https",
    "bad-usage",
    "bad-task-min",
    "bad-quiet-hours",
    "no-way",
    "config-busy",
    "refused",
    "no-link-channel",
    "keypair",
    "replies-reset",
    "replies-write",
    "replies-read",
    "config-save",
    "qr",
    "qr-too-long",
    "not-sent",
    "no-channel",
    "bad-code",
    "no-pairing",
    "no-answer",
    "same-code",
    "key-unreadable",
    "replaced",
    "no-key",
    "join-timeout",
    "join-unreachable",
    "join-refused",
    "join-error",
    "reply-no-channel",
    "links-no-command",
    "ask-no-pair",
    "ask-no-chatqd",
    "ask-hook-kept",
    "ask-plugin-kept",
    "permit-no-pair",
    "permit-reply-off",
    "permit-chats-no-chatqd",
    "permit-chats-no-pair",
    "permit-chats-reply-off",
    "permit-hook-kept",
    "permit-plugin-kept",
    "permit-in-off",
    "permit-in-no-chatqd",
    "permit-in-kept",
    "permit-in-copilot",
    "say-no-join",
];

/// Does `code` have a row?
#[allow(dead_code)] // the tests use it
pub fn known(code: &str) -> bool {
    CODES.contains(&code)
}

/// The codes the window itself makes: an op that did not answer, as opposed
/// to one that answered no. Notes treat the two differently (B17, B19: error
/// against warn).
pub fn is_unanswered(code: &str) -> bool {
    matches!(
        code,
        "spawn" | "load" | "ended" | "fault" | "read-timeout" | "doubt"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;

    /// The Rust that answers the window's ops (4.5's tables), under
    /// native/crates/. A new file that hands a code goes here.
    const SOURCES: &[&str] = &[
        "chatq-core/src/askchange.rs",
        "chatq-core/src/joindevices.rs",
        "chatq-core/src/pairing.rs",
        "chatq-core/src/permitclifile.rs",
        "chatq-core/src/phonechange.rs",
        "chatq-core/src/phonesave.rs",
        "chatq-send/src/pairing.rs",
        "chatqd/src/paircli.rs",
        "chatqd/src/phonecli.rs",
    ];

    /// Every code a source can hand an op's `code` or a message's: the first
    /// argument of `refused(` or `.refuse(`, a `Some("x")`, and every quoted
    /// word of a `let code = ...;` (the codes chosen by an `if`). A superset
    /// on purpose: a word this finds that is no code is a row to add or a
    /// word to [NOT_CODES].
    fn codes_in(text: &str) -> Vec<String> {
        let kebab = r#""([a-z]+(?:-[a-z]+)*)""#;
        let word = Regex::new(kebab).unwrap();
        let mut out = Vec::new();
        for re in [
            format!(r"\brefused?\(\s*{kebab}"),
            format!(r"\bSome\(\s*{kebab},?\s*\)"),
        ] {
            for c in Regex::new(&re).unwrap().captures_iter(text) {
                out.push(c[1].to_string());
            }
        }
        for stmt in Regex::new(r"\blet code\b[^;]*;").unwrap().find_iter(text) {
            for c in word.captures_iter(stmt.as_str()) {
                out.push(c[1].to_string());
            }
        }
        out.retain(|c| !NOT_CODES.contains(&c.as_str()));
        out
    }

    /// Words the scan above finds that are no code: a switch's value and the
    /// name of a settings key.
    const NOT_CODES: &[&str] = &["off", "hooks"];

    fn backend_codes() -> Vec<String> {
        let mut out = Vec::new();
        for f in SOURCES {
            let path = format!("{}/../crates/{f}", env!("CARGO_MANIFEST_DIR"));
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
            // without the file's own tests
            let text = text.split("#[cfg(test)]").next().unwrap_or_default();
            out.extend(codes_in(text));
        }
        out.sort();
        out.dedup();
        out
    }

    #[test]
    fn the_scan_finds_a_code_chosen_by_an_if() {
        let l = "let code = if x {\n    \"qr\"\n} else {\n    \"not-sent\"\n};";
        assert_eq!(codes_in(l), vec!["qr", "not-sent"]);
        let l = "return Err(refused(\n    \"bad-code\",\n    why));\nSome(\"say-no-join\")";
        assert_eq!(codes_in(l), vec!["bad-code", "say-no-join"]);
        assert!(codes_in("let x = \"some-word\";").is_empty());
    }

    #[test]
    fn every_backend_code_has_wording() {
        let codes = backend_codes();
        assert!(
            codes.len() >= 45,
            "the scan found only {}: {codes:?}",
            codes.len()
        );
        let missing: Vec<_> = codes.iter().filter(|c| !known(c)).collect();
        assert!(missing.is_empty(), "no wording for {missing:?}");
    }

    #[test]
    fn every_row_of_the_table_is_in_codes() {
        // the other direction: a code in say() but not in CODES is invisible
        // to the test above
        for c in CODES {
            let unknown = say(c, "\u{1}");
            assert!(
                known(c) && (unknown != "\u{1}" || passes_text_through(c)),
                "{c}"
            );
        }
    }

    /// Codes whose window wording is the backend's text as it is.
    fn passes_text_through(code: &str) -> bool {
        matches!(
            code,
            "keypair"
                | "replies-reset"
                | "replies-write"
                | "replies-read"
                | "qr"
                | "not-sent"
                | "bad-code"
                | "replaced"
                | "config-save"
                | "doubt"
                | "declined"
                | "ask-no-chatqd"
                | "permit-in-no-chatqd"
                | "permit-in-kept"
                | "permit-in-copilot"
        )
    }

    #[test]
    fn no_switch_names_in_wording() {
        let switch = Regex::new(r" -[A-Z]").unwrap();
        let samples = [
            "x",
            "it failed",
            "3 answers have that code - pair again (chatnotify -Pair)",
            "could not reach Join: boom",
            "could not save config.json: disk",
        ];
        for c in CODES {
            for t in samples {
                let w = say(c, t);
                // a code that shows the backend's text as it is (a passthrough,
                // a refusal, the window's own) shows the sample's switch too:
                // the backend's own text for those carries none (checked by L)
                if t.contains("chatnotify") && w.contains(t) {
                    continue;
                }
                assert!(!w.contains("chatnotify"), "{c}: {w}");
                assert!(!switch.is_match(&w), "{c}: {w}");
            }
        }
    }

    #[test]
    fn unknown_codes_show_the_backends_text() {
        assert_eq!(say("brand-new", "the backend said"), "the backend said");
        assert!(!known("brand-new"));
    }

    #[test]
    fn wording_of_the_codes_the_window_makes() {
        assert_eq!(
            say("spawn", "denied"),
            "chatq's program did not start: denied"
        );
        assert_eq!(say("fault", "x"), "something went wrong: x");
        assert_eq!(say("ended", ""), "it ended without saying how it went");
        assert!(is_unanswered("ended") && !is_unanswered("not-sent"));
        // chatqd's own refusal is said as it is, and is an answer
        assert_eq!(
            say("declined", "config.json cannot be read - left as it is"),
            "config.json cannot be read - left as it is"
        );
        assert!(!is_unanswered("declined"));
    }

    #[test]
    fn wording_takes_the_detail_out_of_the_backends_text() {
        assert_eq!(
            say(
                "same-code",
                "3 answers have that code - pair again (chatnotify -Pair)"
            ),
            "3 answers have that code - press Pair phone to start again"
        );
        assert_eq!(
            say("config-save", "could not save config.json: disk full"),
            "config.json could not be saved - disk full"
        );
        assert_eq!(
            say("join-unreachable", "could not reach Join: boom"),
            "Could not reach Join: boom"
        );
        assert_eq!(
            say(
                "ask-hook-kept",
                "questions from the phone off, but the plugin still holds the question hook - busy; chatnotify -Ask off again"
            ),
            "questions from the phone off, but the plugin still holds the question hook - busy; tick and untick it, then Save again"
        );
    }
}
