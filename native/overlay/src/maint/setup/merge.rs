// What Import does to the text of a file, at parity with `VSCode_init.py`'s
// restore() (docs/maintenance-spec.md 5.3, 5.2.6): MEMORY.md merged, not
// overwritten, and the old home path rewritten. [rewrite_settings] is the
// script's (two forms, case-sensitive, settings.json alone); [rewrite_home] is
// step 2.5's (D2): four forms, case-blind, at a boundary, in every text file.

/// MEMORY.md as `copy()` merges it: *mine* is this file's lines; *theirs* the
/// source's lines that are not blank and not one of *mine* (exact line
/// equality); written as *mine* then *theirs*, `\n` joined, one `\n` at the
/// end. The script writes in text mode and so ends its lines with CRLF on
/// Windows; this writes `\n` (D1), which Claude reads alike.
pub fn merge_memory(mine: &str, theirs: &str) -> String {
    let mine: Vec<&str> = mine.lines().collect();
    let new: Vec<&str> = theirs
        .lines()
        .filter(|l| !l.trim().is_empty() && !mine.contains(l))
        .collect();
    let mut text = mine.into_iter().chain(new).collect::<Vec<_>>().join("\n");
    text.push('\n');
    text
}

/// `os.path.normcase`: how Windows compares two paths for one folder.
fn normcase(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

/// Whether the two homes are the same folder (the script's `normcase` test).
pub fn same_home(a: &str, b: &str) -> bool {
    normcase(a) == normcase(b)
}

/// The script's rewrite of `settings.json`: the old home with forward
/// slashes for the new one's (hooks use them), then with doubled backslashes
/// (JSON-escaped `additionalDirectories`). Case-sensitive, no boundary.
#[cfg(test)]
pub fn rewrite_settings(text: &str, old_home: &str, new_home: &str) -> String {
    let mut text = text.to_string();
    for (old, new) in [
        (old_home.replace('\\', "/"), new_home.replace('\\', "/")),
        (
            old_home.replace('\\', "\\\\"),
            new_home.replace('\\', "\\\\"),
        ),
    ] {
        if !old.is_empty() {
            text = text.replace(&old, &new);
        }
    }
    text
}

/// The four forms of a home path (spec 5.2.6): backslash, slash, the
/// JSON-escaped backslash, and Git Bash's `/c/...`.
fn home_forms(home: &str) -> Vec<String> {
    let back = home.replace('/', "\\");
    let slash = back.replace('\\', "/");
    let bash = match slash.split_once(':') {
        Some((drive, rest)) if drive.len() == 1 => format!("/{}{}", drive.to_lowercase(), rest),
        _ => slash.clone(),
    };
    let json = back.replace('\\', "\\\\");
    let mut forms = vec![back, slash, json, bash];
    forms.dedup();
    forms
}

/// Every form of `old_home` in `text` replaced by the same form of
/// `new_home`, case-blind, where the next character is not one of
/// `[A-Za-z0-9_.-]` (so `old` never matches inside `old2`); the text and the
/// number of replacements. Spec 5.2.6.
pub fn rewrite_home(text: &str, old_home: &str, new_home: &str) -> (String, usize) {
    let (olds, news) = (home_forms(old_home), home_forms(new_home));
    let lower = text.to_lowercase();
    // lower-casing may change a char's byte length; work on the original text
    // only when the two agree, which is every ASCII path
    if lower.len() != text.len() {
        return (text.to_string(), 0);
    }
    let mut out = String::with_capacity(text.len());
    let mut count = 0;
    let mut i = 0;
    'scan: while i < text.len() {
        for (old, new) in olds.iter().zip(&news) {
            let o = old.to_lowercase();
            if !o.is_empty()
                && lower[i..].starts_with(&o)
                && text.is_char_boundary(i + o.len())
                && !lower[i + o.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
            {
                out.push_str(new);
                i += o.len();
                count += 1;
                continue 'scan;
            }
        }
        let c = text[i..].chars().next().unwrap_or(' ');
        out.push(c);
        i += c.len_utf8();
    }
    (out, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_keeps_mine_first_then_their_new_non_blank_lines() {
        assert_eq!(
            merge_memory("- a\n- b\n", "- b\n\n- c\n- a\n- d\n"),
            "- a\n- b\n- c\n- d\n"
        );
        // a line of theirs twice, new to mine, goes in twice: as the script's
        // `l not in mine` has it
        assert_eq!(merge_memory("- a\n", "- x\n- x\n"), "- a\n- x\n- x\n");
        // CRLF files read as lines; the result ends one \n
        assert_eq!(merge_memory("- a\r\n", "- a\r\n- b\r\n"), "- a\n- b\n");
        assert_eq!(merge_memory("", "- a\n"), "- a\n");
    }

    #[test]
    fn the_script_rewrites_the_slash_and_doubled_backslash_forms_case_sensitively() {
        let text = r#"{"a":"C:/Users/old/x","b":"C:\\Users\\old\\y","c":"/c/Users/old/z","d":"c:/users/OLD/w","e":"C:\Users\old"}"#;
        assert_eq!(
            rewrite_settings(text, r"C:\Users\old", r"C:\Users\new"),
            r#"{"a":"C:/Users/new/x","b":"C:\\Users\\new\\y","c":"/c/Users/old/z","d":"c:/users/OLD/w","e":"C:\Users\old"}"#
        );
    }

    #[test]
    fn homes_compare_as_windows_does() {
        assert!(same_home(r"C:\Users\Me", "c:/users/me"));
        assert!(!same_home(r"C:\Users\me", r"C:\Users\me2"));
    }

    #[test]
    fn the_four_forms_are_rewritten_case_blind_at_a_boundary() {
        let text = r#"a C:\Users\Old\x b c:/users/old/y c "C:\\Users\\old\\z" d /c/Users/old/w e C:\Users\old2\no f C:\Users\old.bak g C:\Users\old"#;
        let (out, n) = rewrite_home(text, r"C:\Users\old", r"D:\New\me");
        assert_eq!(n, 5);
        assert_eq!(
            out,
            r#"a D:\New\me\x b D:/New/me/y c "D:\\New\\me\\z" d /d/New/me/w e C:\Users\old2\no f C:\Users\old.bak g D:\New\me"#
        );
        assert_eq!(rewrite_home("nothing here", r"C:\a", r"C:\b").1, 0);
        // a non-ASCII text goes through whole
        let (out, n) = rewrite_home("안녕 C:\\a\\x", r"C:\a", r"C:\b");
        assert_eq!((out.as_str(), n), ("안녕 C:\\b\\x", 1));
    }
}
