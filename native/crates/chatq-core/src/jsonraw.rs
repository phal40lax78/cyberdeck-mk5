//! The raw text of one member of a JSON text, as
//! [Get-ChatqJsonRaw](src/permit.ps1) finds it, with its helpers
//! `Get-ChatqJsonStringEnd` and `Skip-ChatqJsonValue`, ported as written and
//! not through `serde_json`'s `RawValue`: the bytes Claude sent are spliced
//! back verbatim (the ask hook's decision line, the bridge's digest), so
//! nothing here parses or re-serializes a value. The first member whose raw
//! key text equals the path segment ordinally wins; a key written with
//! escapes (`"questions"`) is not the segment it spells. White space is
//! .NET's `IsWhiteSpace`, which is `char::is_whitespace`'s set.
//! Vector: native/vectors/ask-hook.json.
//!
//! Positions are byte offsets into the text; every character looked for is
//! ASCII, so they are the same places PowerShell's UTF-16 indexes name.

/// The offset just past the closing quote of the JSON string that opens at
/// `at`, or None: every quote is looked at, and one with an odd run of
/// backslashes before it is inside the string.
pub fn string_end(json: &str, at: usize) -> Option<usize> {
    let b = json.as_bytes();
    let mut j = at + 1;
    loop {
        let k = j + b.get(j..)?.iter().position(|c| *c == b'"')?;
        let mut run = 0;
        let mut x = k;
        while x > at + 1 && b[x - 1] == b'\\' {
            run += 1;
            x -= 1;
        }
        if run % 2 == 0 {
            return Some(k + 1);
        }
        j = k + 1;
    }
}

/// The offset just past the JSON value that starts at `at`, or None. Jumps
/// from one quote or bracket to the next, so a request holding a large
/// file's contents is read in a few steps. A value that starts at a
/// delimiter (`{"a":,}`) is empty: the offset is `at` itself.
pub fn skip_value(json: &str, at: usize) -> Option<usize> {
    let b = json.as_bytes();
    let c = *b.get(at)?;
    if c == b'"' {
        return string_end(json, at);
    }
    if c == b'{' || c == b'[' {
        let mut depth = 0;
        let mut j = at;
        loop {
            let k = j + b[j..]
                .iter()
                .position(|c| matches!(c, b'"' | b'{' | b'}' | b'[' | b']'))?;
            match b[k] {
                b'"' => {
                    j = string_end(json, k)?;
                    continue;
                }
                b'{' | b'[' => depth += 1,
                _ => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(k + 1);
                    }
                }
            }
            j = k + 1;
        }
    }
    Some(
        b[at..]
            .iter()
            .position(|c| matches!(c, b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n'))
            .map_or(b.len(), |k| at + k),
    )
}

/// The offset of the first character at or after `i` that is not white space.
pub fn ws(json: &str, i: usize) -> usize {
    match json.get(i..) {
        Some(rest) => {
            i + rest
                .char_indices()
                .find(|(_, c)| !c.is_whitespace())
                .map_or(rest.len(), |(k, _)| k)
        }
        None => json.len(),
    }
}

/// The raw JSON text of one member, found by its dotted path
/// (`params.arguments.input`), exactly as it came, or None when it is not
/// there. String-aware: braces and quotes inside strings, `\"` and Hangul
/// are passed over as text.
///
/// A key is matched ordinally. PowerShell's `-ceq` is culture-sensitive and
/// reads a key with an ignorable character inside (U+00AD, U+200D, NUL) as
/// the segment; this does not. Real tool calls carry no such key.
pub fn get_raw(json: &str, path: &str) -> Option<String> {
    if json.is_empty() {
        return None;
    }
    let b = json.as_bytes();
    let mut start = ws(json, 0);
    let mut end = None;
    for seg in path.split('.') {
        let mut i = ws(json, start);
        if i >= b.len() || b[i] != b'{' {
            return None;
        }
        i += 1;
        loop {
            i = ws(json, i);
            if i >= b.len() || b[i] != b'"' {
                return None;
            }
            let ke = string_end(json, i)?;
            let key = &json[i + 1..ke - 1];
            i = ws(json, ke);
            if i >= b.len() || b[i] != b':' {
                return None;
            }
            i = ws(json, i + 1);
            let ve = skip_value(json, i)?;
            if key == seg {
                start = i;
                end = Some(ve);
                break;
            }
            i = ws(json, ve);
            if i < b.len() && b[i] == b',' {
                i += 1;
                continue;
            }
            return None;
        }
    }
    Some(json[start..end?].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_member_comes_back_as_it_was_written() {
        let j = " {\"a\": 1, \"tool_input\" :\t{\"questions\": [ {\"q\":\"x\\\"}\"} ] , \"b\":2}}";
        assert_eq!(
            get_raw(j, "tool_input.questions").as_deref(),
            Some("[ {\"q\":\"x\\\"}\"} ]")
        );
        assert_eq!(get_raw(j, "a").as_deref(), Some("1"));
        assert_eq!(get_raw(j, "tool_input.nope"), None);
        assert_eq!(get_raw(j, "a.b"), None);
        assert_eq!(get_raw("", "a"), None);
    }

    #[test]
    fn the_first_of_two_equal_keys_wins_and_an_escaped_key_is_another() {
        assert_eq!(get_raw(r#"{"k":1,"k":2}"#, "k").as_deref(), Some("1"));
        assert_eq!(get_raw("{\"k\\u0065\":1}", "ke"), None);
        assert_eq!(get_raw(r#"{"K":1}"#, "k"), None);
    }

    #[test]
    fn a_truncated_text_gives_none_and_an_empty_value_is_empty() {
        assert_eq!(get_raw(r#"{"a":[1,2"#, "a"), None);
        assert_eq!(get_raw(r#"{"a":"x"#, "a"), None);
        assert_eq!(get_raw(r#"{"a":,"b":1}"#, "a").as_deref(), Some(""));
    }

    #[test]
    fn hangul_and_white_space_beyond_ascii_are_passed_over() {
        let j = "{\u{a0}\"q\u{ac00}\":\u{2028}[\"\u{d55c}\"]}";
        assert_eq!(get_raw(j, "q\u{ac00}").as_deref(), Some("[\"\u{d55c}\"]"));
    }
}
