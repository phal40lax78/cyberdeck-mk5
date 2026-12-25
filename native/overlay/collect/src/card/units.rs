//! UTF-16 counting on a `&str`. PowerShell's `.Length`, `Substring` and the
//! counted `IndexOf` overloads work in UTF-16 units; the port holds text as
//! UTF-8 and orders by byte offsets (see [crate::tail]), so only a numeric
//! limit needs these.

use std::borrow::Cow;

/// `$s.Length`
pub fn len16(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// The byte index where a window of `n` UTF-16 units from `from` ends, held
/// to `end`: the window `IndexOf(x, from, count)` searches for an ASCII
/// needle. A character the window would split is left out, which is exact
/// for such a search: an ASCII needle never ends inside a surrogate pair.
pub(crate) fn end16(t: &str, from: usize, end: usize, n: usize) -> usize {
    let mut units = 0;
    let mut at = from;
    for c in t[from..end].chars() {
        let u = c.len_utf16();
        if units + u > n {
            break;
        }
        units += u;
        at += c.len_utf8();
    }
    at
}

/// `$s.Substring(0, [Math]::Min($n, $s.Length))`. A character outside the
/// BMP that the cut splits keeps its high surrogate in PowerShell, which
/// Save-ChatqText writes as U+FFFD: so it is one U+FFFD here.
pub fn cut16(s: &str, n: usize) -> Cow<'_, str> {
    if len16(s) <= n {
        return Cow::Borrowed(s);
    }
    let mut units = 0;
    let mut out = String::new();
    for c in s.chars() {
        let u = c.len_utf16();
        if units + u > n {
            if units < n {
                out.push('\u{FFFD}');
            }
            break;
        }
        units += u;
        out.push(c);
    }
    Cow::Owned(out)
}

/// `t.Substring(from, [Math]::Min(n, end - from))` as [cut16] has it, without
/// counting the units of a line that may run to megabytes: a unit is at most
/// three bytes of text, so `3 * n + 4` bytes hold more than `n` of them.
pub(crate) fn cut_from(t: &str, from: usize, end: usize, n: usize) -> Cow<'_, str> {
    let mut hi = end.min(from + 3 * n + 4);
    while !t.is_char_boundary(hi) {
        hi += 1;
    }
    cut16(&t[from..hi], n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_units() {
        assert_eq!(len16("abc"), 3);
        assert_eq!(len16("한글"), 2);
        assert_eq!(len16("a\u{1F600}"), 3);
    }

    #[test]
    fn a_cut_through_an_emoji_is_one_fffd() {
        assert_eq!(cut16("ab\u{1F600}c", 3), "ab\u{FFFD}");
        assert_eq!(cut16("ab\u{1F600}c", 4), "ab\u{1F600}");
        assert_eq!(cut16("abc", 9), "abc");
        assert!(matches!(cut16("abc", 3), Cow::Borrowed(_)));
    }

    #[test]
    fn a_window_rounds_down_to_a_character() {
        let t = "ab\u{1F600}cd";
        assert_eq!(end16(t, 0, t.len(), 3), 2);
        assert_eq!(end16(t, 0, t.len(), 4), 6);
        assert_eq!(end16(t, 2, t.len(), 100), t.len());
        assert_eq!(end16("한글한글", 0, 12, 3), 9);
    }
}
