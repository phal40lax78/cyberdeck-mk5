//! The ask hook's pure core (native/SPEC.md 5.5.1): what
//! [Start-ChatqAskHook](src/ask.ps1) computes between its reads and writes,
//! over plain inputs. The digest that binds an answer to one question, the
//! JSON string and the decision line Claude reads, the questions and their
//! comparison ([questions]), the answers ([answers]), the config and the mode
//! ladder ([config]), the gates ([gates]) and the request file's text
//! ([request]). The process, the clock and the files are chatqd's
//! (`hooks/ask.rs`), but for the requests on disk, which the hook and the
//! watcher's start both read ([leftovers]). Vector: native/vectors/ask-hook.json.

pub mod answers;
pub mod config;
pub mod gates;
pub mod leftovers;
pub mod questions;
pub mod request;

use crate::wire::b64url_encode;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

/// [Get-ChatqAskDigest](src/ask.ps1): what binds an answer to one question,
/// the base64url of the first 16 bytes of SHA-256 over the request id, the
/// chat and the questions as Claude sent them (`questions_raw`: raw, never
/// re-serialized).
pub fn digest(rid: &str, session_id: &str, questions_raw: &str) -> String {
    let h = Sha256::digest(format!("chatq-ask\n{rid}\n{session_id}\n{questions_raw}").as_bytes());
    b64url_encode(&h[..16])
}

/// [ConvertTo-ChatqJsonString](src/ask.ps1): one JSON string with only the
/// quote, the backslash and the control characters escaped. Hangul, `<`,
/// `>`, `&` and `'` stay as they are, which `ConvertTo-Json` in 5.1 does not
/// do.
pub fn json_string(text: &str) -> String {
    let mut s = String::with_capacity(text.len() + 2);
    s.push('"');
    for c in text.chars() {
        match c {
            '"' => s.push_str("\\\""),
            '\\' => s.push_str("\\\\"),
            '\n' => s.push_str("\\n"),
            '\r' => s.push_str("\\r"),
            '\t' => s.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(s, "\\u{:04x}", c as u32);
            }
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

/// [New-ChatqAskDecision](src/ask.ps1): the one line the hook prints. Allow,
/// with the questions spliced back in byte for byte as Claude sent them and
/// the answers (question text, answer) beside them. Never a deny, never a
/// permission added.
pub fn decision(questions_raw: &str, answers: &[(String, String)]) -> String {
    let pairs: Vec<String> = answers
        .iter()
        .map(|(k, v)| format!("{}:{}", json_string(k), json_string(v)))
        .collect();
    format!(
        "{{\"hookSpecificOutput\":{{\"hookEventName\":\"PermissionRequest\",\"decision\":{{\"behavior\":\"allow\",\"updatedInput\":{{\"questions\":{questions_raw},\"answers\":{{{}}}}}}}}}}}",
        pairs.join(",")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_digest_is_sixteen_bytes_of_the_hash_in_base64url() {
        let d = digest("rid", "sid", "[]");
        assert_eq!(d.len(), 22);
        assert!(!d.contains(['+', '/', '=']));
        assert_ne!(d, digest("rid", "sid", "[ ]"));
    }

    #[test]
    fn a_string_escapes_only_what_json_demands() {
        assert_eq!(
            json_string("a\"b\\c\n\r\t\u{1}<>&'\u{d55c}\u{7f}"),
            "\"a\\\"b\\\\c\\n\\r\\t\\u0001<>&'\u{d55c}\u{7f}\""
        );
    }

    #[test]
    fn the_decision_holds_the_questions_as_given() {
        let raw = "[ {\"q\" : 1} ]";
        let d = decision(raw, &[("Q?".into(), "a, b".into())]);
        assert_eq!(
            d,
            "{\"hookSpecificOutput\":{\"hookEventName\":\"PermissionRequest\",\"decision\":{\"behavior\":\"allow\",\"updatedInput\":{\"questions\":[ {\"q\" : 1} ],\"answers\":{\"Q?\":\"a, b\"}}}}}"
        );
    }
}
