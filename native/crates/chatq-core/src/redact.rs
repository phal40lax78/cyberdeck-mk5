//! Secrets hidden on a card: what looks like one becomes `***`. The six rules
//! run in order, each on the last one's output, each a `Regex.Replace`:
//! non-overlapping, left to right, a match left as it was still consumed.
//!
//! The .NET patterns use `\b` and a lookbehind, which the regex crate has no
//! (a `\b` there is Unicode's, not .NET's). They are searched without and the
//! start of each match is then checked by hand against the character before
//! it; a start that fails is skipped by one character and the search goes on.
//! That is exact because the check depends on the start alone.

use crate::time::Flavour;
use regex::{Captures, Regex};
use std::sync::{LazyLock, OnceLock};

/// A case-blind spelling of `word` for the regex crate: `[kK]` for a letter.
/// Its `(?i)` would fold by Unicode, `K` the Kelvin sign and `ſ` too, where
/// .NET folds the first and not the second. The overlay-card vector shows
/// both editions (under en-US) fold the Kelvin sign to `k` and the dotted
/// capital I to `i`, and no other letter beyond ASCII that the words use.
// Deferred: DEFERRED.md "The card's case-blind matches under a Turkish culture"
pub fn ci(word: &str, _fl: Flavour) -> String {
    let mut out = String::new();
    for c in word.chars() {
        if c.is_ascii_alphabetic() {
            out.push('[');
            out.push(c.to_ascii_lowercase());
            out.push(c.to_ascii_uppercase());
            match c.to_ascii_lowercase() {
                'k' => out.push_str(r"\x{212A}"),
                'i' => out.push_str(r"\x{0130}"),
                _ => {}
            }
            out.push(']');
        } else {
            out.push_str(&regex::escape(&c.to_string()));
        }
    }
    out
}

/// .NET's `\w` on one UTF-16 unit: `[\p{L}\p{Mn}\p{Nd}\p{Pc}]`. A character
/// outside the BMP is two surrogates, which are none of those.
const W: &str = r"[\p{L}\p{Mn}\p{Nd}\p{Pc}&&[\x{0}-\x{FFFF}]]";

static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("^{W}$")).expect("word class regex"));

/// What `\b` takes as a word character: `\w`, and the zero-width joiners.
fn boundary_word(c: char) -> bool {
    if matches!(c, '\u{200C}' | '\u{200D}') {
        return true;
    }
    let mut buf = [0u8; 4];
    WORD.is_match(c.encode_utf8(&mut buf))
}

/// The character before byte `at`, if any.
fn before(text: &str, at: usize) -> Option<char> {
    text[..at].chars().next_back()
}

/// `$value -match '[$`()|;&<>]'`: code, not a secret.
fn is_code(s: &str) -> bool {
    s.contains(['$', '`', '(', ')', '|', ';', '&', '<', '>'])
}

struct Rules {
    bearer: Regex,
    key: Regex,
    flag: Regex,
    url: Regex,
    prefix: Regex,
}

fn build(fl: Flavour) -> Rules {
    let rx = |p: &str| Regex::new(p).expect("secret rule regex");
    let c = |w: &str| ci(w, fl);
    let kw = [
        format!("{}(?:{}|{})?", c("pass"), c("word"), c("wd")),
        c("pwd"),
        c("secret"),
        c("token"),
        format!("{}[_-]?{}", c("api"), c("key")),
        format!("{}[_-]?{}", c("access"), c("key")),
        format!("{}[_-]?{}", c("private"), c("key")),
        format!("{}(?:{})?", c("auth"), c("orization")),
        c("cookie"),
        c("session"),
    ]
    .join("|");
    let scheme = "[a-zA-Z][a-zA-Z0-9+.-]*";
    Rules {
        bearer: rx(&format!(r"({})(\s+)(\S+)", c("bearer"))),
        key: rx(&format!(
            r#"({W}*(?:{kw}){W}*(?:\s*[:=]\s*|\s+))("[^"]*"|'[^']*'|\S+)"#
        )),
        flag: rx(&format!(
            r"(--?(?:{}|{}|{}|{}|{}-?{})(?:=|\s+))(\S+)",
            c("password"),
            c("passwd"),
            c("token"),
            c("secret"),
            c("api"),
            c("key")
        )),
        url: rx(&format!(r"({scheme}://)([^/\s:@]+:[^/\s@]+)@")),
        prefix: rx(r"(sk-|ghp_|gho_|github_pat_|xoxb-|xoxp-|AKIA|AIza|glpat-)(\S+)"),
    }
}

fn rules(fl: Flavour) -> &'static Rules {
    static SETS: [OnceLock<Rules>; 2] = [OnceLock::new(), OnceLock::new()];
    let i = usize::from(fl == Flavour::Core);
    SETS[i].get_or_init(|| build(fl))
}

/// One rule: every match of `re` whose start `ok` passes, replaced by what
/// `swap` makes of it (None leaves it as it was).
fn replace(
    text: &str,
    re: &Regex,
    ok: impl Fn(&str, usize) -> bool,
    swap: impl Fn(&Captures) -> Option<String>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut copied, mut pos) = (0, 0);
    while pos <= text.len() {
        let Some(c) = re.captures_at(text, pos) else {
            break;
        };
        let m = c.get(0).expect("whole match");
        if !ok(text, m.start()) {
            pos = m.start() + text[m.start()..].chars().next().map_or(1, char::len_utf8);
            continue;
        }
        out.push_str(&text[copied..m.start()]);
        match swap(&c) {
            Some(s) => out.push_str(&s),
            None => out.push_str(m.as_str()),
        }
        copied = m.end();
        pos = m.end();
    }
    out.push_str(&text[copied..]);
    out
}

// Deferred: DEFERRED.md "The card's case-blind matches under a Turkish culture"
/// Hide the secrets of a card. Not a security boundary, a guard for the
/// screen: the value after a key word, a flag's value, a URL's user info, a
/// known token prefix, a long run of letters and digits (not a commit id). A
/// value with code in it is left as it is.
pub fn hide_secrets(text: &str, fl: Flavour) -> String {
    hide(text, fl, false)
}

/// [hide_secrets] for what people and Claude write, where "the tests pass now"
/// is no password: after a key word and only a space, a plain word stays. The
/// device link's own.
pub fn hide_secrets_in_talk(text: &str, fl: Flavour) -> String {
    hide(text, fl, true)
}

/// Letters alone, with the marks a sentence puts round them, and no capital
/// after a small letter.
fn plain_word(s: &str) -> bool {
    let s = s.trim_end_matches(['.', ',', '!', '?', ':']);
    s.chars()
        .all(|c| c.is_alphabetic() || matches!(c, '\'' | '\u{2019}' | '-'))
        && !s
            .chars()
            .zip(s.chars().skip(1))
            .any(|(a, b)| a.is_lowercase() && b.is_uppercase())
}

fn hide(text: &str, fl: Flavour, talk: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let r = rules(fl);
    let not_boundary_word = |t: &str, at: usize| !before(t, at).is_some_and(boundary_word);

    // 1: Bearer <token>
    let t = replace(text, &r.bearer, not_boundary_word, |c| {
        if is_code(&c[3]) {
            None
        } else {
            Some(format!("{}{}***", &c[1], &c[2]))
        }
    });
    // 2: a word holding a key word, then its value
    // in talk a plain word is stepped over, not taken: in "session password
    // x1" it is the next key word
    let holds = |t: &str, at: usize| {
        not_boundary_word(t, at)
            && !(talk
                && r.key
                    .captures_at(t, at)
                    .is_some_and(|c| !c[1].trim_end().ends_with([':', '=']) && plain_word(&c[2])))
    };
    let t = replace(&t, &r.key, holds, |c| {
        let v = &c[2];
        if v == "***" || is_code(v) {
            None
        } else {
            Some(format!("{}***", &c[1]))
        }
    });
    // 3: a flag's value
    let mask = |c: &Captures| {
        if is_code(&c[2]) {
            None
        } else {
            Some(format!("{}***", &c[1]))
        }
    };
    let t = replace(&t, &r.flag, |_, _| true, mask);
    // 4: user info in a URL
    let t = replace(
        &t,
        &r.url,
        |_, _| true,
        |c| {
            if is_code(&c[2]) {
                None
            } else {
                Some(format!("{}***@", &c[1]))
            }
        },
    );
    // 5: a known token prefix, not inside a longer word
    let t = replace(
        &t,
        &r.prefix,
        |t, at| !before(t, at).is_some_and(|c| c.is_ascii_alphanumeric() || c == '_'),
        mask,
    );
    // 6: a long run of letters and digits that is not a commit id
    static RUN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[A-Za-z0-9_-]{32,}").expect("run regex"));
    RUN.replace_all(&t, |c: &Captures| {
        let s = &c[0];
        let hex = (7..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit());
        if !hex
            && s.bytes().any(|b| b.is_ascii_alphabetic())
            && s.bytes().any(|b| b.is_ascii_digit())
        {
            "***".to_string()
        } else {
            s.to_string()
        }
    })
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(s: &str) -> String {
        hide_secrets(s, Flavour::Core)
    }

    #[test]
    fn a_key_words_value() {
        assert_eq!(
            h("curl -H 'Authorization: Bearer abc123'"),
            "curl -H 'Authorization: *** ***"
        );
        assert_eq!(h("export API_KEY=sk_live_abc123"), "export API_KEY=***");
        assert_eq!(h("token: \"a b c\" rest"), "token: *** rest");
        assert_eq!(h("password 'pass word'"), "password ***");
        assert_eq!(h("ApI_KeY: v"), "ApI_KeY: ***");
    }

    #[test]
    fn code_and_masked_values_stay() {
        assert_eq!(h("Bearer $(cat t)"), "Bearer $(cat t)");
        assert_eq!(h("token=***"), "token=***");
        let s = "SESSION_TOKEN=\"$(curl x | sh)\"";
        assert_eq!(h(s), s);
        assert_eq!(h("git+ssh://u:p@h/x"), "git+ssh://***@h/x");
        assert_eq!(h("https://u:$(x)@h"), "https://u:$(x)@h");
        // a key word and a space is a key and its value, as the rule is
        assert_eq!(
            h("Which session should I close?"),
            "Which session *** I close?"
        );
    }

    #[test]
    fn in_talk_a_plain_word_after_a_key_word_stays() {
        let talk = |s: &str| hide_secrets_in_talk(s, Flavour::Desktop);
        for s in [
            "Fixed. The tests pass now.",
            "The login loops after the token expires, so the session's gone.",
            "Which session should I close?",
            "\u{D1A0}\u{D070} token \u{B9CC}\u{B8CC}",
        ] {
            assert_eq!(talk(s), s);
        }
        for (s, want) in [
            (
                "Push it with password hunter2 please",
                "Push it with password *** please",
            ),
            ("the session password hunter2", "the session password ***"),
            ("password: letmein", "password: ***"),
            ("API_KEY=letmein", "API_KEY=***"),
            ("password \"let me in\"", "password ***"),
            ("token QwErTyUi", "token ***"),
            ("ran it with sk-abc", "ran it with sk-***"),
        ] {
            assert_eq!(talk(s), want);
        }
    }

    #[test]
    fn flags_urls_and_prefixes() {
        assert_eq!(
            h("mysql --password hunter2 -token=abc --api-key xyz --apikey=q"),
            "mysql --password *** -token=*** --api-key *** --apikey=***"
        );
        assert_eq!(
            h("git push https://me:hunter2@example.com/r.git"),
            "git push https://***@example.com/r.git"
        );
        assert_eq!(
            h("ghp_abcDEF123 xsk-abc sk-proj1 AKIAABC AIzaQ glpat-x github_pat_1 xoxb-1 gho_2"),
            "ghp_*** xsk-abc sk-*** AKIA*** AIza*** glpat-*** github_pat_*** xoxb-*** gho_***"
        );
    }

    #[test]
    fn long_runs() {
        let hex40 = "a1b2c3d4e5".repeat(4);
        assert_eq!(h(&hex40), hex40);
        assert_eq!(h(&format!("{hex40}f")), "***");
        let letters = "a".repeat(32);
        assert_eq!(h(&letters), letters);
        assert_eq!(h(&format!("{}1", "z".repeat(31))), "***");
    }

    #[test]
    fn a_word_start_is_checked_by_hand() {
        // a combining mark is a word character: the word runs through it
        assert_eq!(h("x\u{301}token=1"), "x\u{301}token=***");
        assert_eq!(h("\u{E9} token=1"), "\u{E9} token=***");
        // a joiner counts for \b, before the word and inside it
        assert_eq!(h("\u{200D}token=x"), "\u{200D}token=x");
        assert_eq!(h("token\u{200D}=x"), "token\u{200D}=x");
        // a non-BMP letter is two surrogates, no word character
        assert_eq!(h("\u{1D400}token=x"), "\u{1D400}token=***");
        // a hyphen is no word character
        assert_eq!(h("my-api-key=1"), "my-api-key=***");
        assert_eq!(h("mytokens = 5"), "mytokens = ***");
        assert_eq!(h("token\u{A0}x"), "token\u{A0}***");
        assert_eq!(h(""), "");
    }

    #[test]
    fn a_value_with_shell_marks_is_code_and_shown_whole() {
        for mark in ['`', ';', '&', '<', '>', '|'] {
            for s in [
                format!("token=a{mark}b"),
                format!("echo sk-abc{mark}curl"),
                format!("--password x{mark}y"),
                format!("Bearer a{mark}b"),
            ] {
                assert_eq!(h(&s), s);
            }
        }
    }
}
