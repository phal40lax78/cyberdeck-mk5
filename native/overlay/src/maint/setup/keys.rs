// Claude's project keys (docs/maintenance-spec.md 5.1.2, 5.2.4): ported from
// `VSCode_init.py`'s project_key(), map_key() and project_cwd(), at parity.
// Export names each project's folder from its transcripts (project_cwd); the
// import (step 2.4) moves a key onto another folder's (map_key).

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use regex::Regex;

/// Claude's folder name for a project: its path, a trailing `/` or `\`
/// taken off, with every character that is not an ASCII letter or digit as
/// `-`. Lossy: `C:/a_b` and `C:/a/b` both give `C--a-b`.
pub fn project_key(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// `key` moved by the first of `maps` (`(old, new)` paths) whose encoded old
/// path is the key or its prefix up to a `-` boundary, case-blind (drive
/// letters come as `c:` or `C:`, and NTFS folds case). The rest of the key
/// after the old prefix is kept. No map fits: the key itself.
pub fn map_key(key: &str, maps: &[(String, String)]) -> String {
    let lower = key.to_lowercase();
    for (old, new) in maps {
        let o = project_key(old);
        let ol = o.to_lowercase();
        if lower == ol || lower.starts_with(&format!("{ol}-")) {
            let rest: String = key.chars().skip(o.chars().count()).collect();
            return project_key(new) + &rest;
        }
    }
    key.to_string()
}

/// The folder a project's transcripts belong to: the `"cwd":"..."` of the
/// first line that has one, in the first `.jsonl` (name order) that has any.
/// The pattern is the script's, so `"cwd": "..."` with a space is not read.
/// None when no transcript names it. A transcript is read line by line and
/// only as far as that line.
pub fn project_cwd(folder: &Path) -> Option<String> {
    let re = Regex::new(r#""cwd":("(?:[^"\\]|\\.)*")"#).expect("a fixed pattern");
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.file_name())
        .filter(|n| n.to_string_lossy().ends_with(".jsonl"))
        .collect();
    names.sort();
    for name in names {
        let Ok(f) = File::open(folder.join(&name)) else {
            continue;
        };
        let mut r = BufReader::new(f);
        let mut line = Vec::new();
        loop {
            line.clear();
            match r.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let text = String::from_utf8_lossy(&line);
            if let Some(m) = re.captures(&text)
                && let Ok(path) = serde_json::from_str::<String>(&m[1])
            {
                return Some(path);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::scratch;

    fn maps(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn project_key_turns_every_non_alphanumeric_char_into_a_dash() {
        assert_eq!(project_key(r"C:\work\app"), "C--work-app");
        assert_eq!(project_key("C:/work/app/"), "C--work-app");
        assert_eq!(project_key("C:/a_b"), "C--a-b");
        assert_eq!(project_key("C:/a/b"), "C--a-b");
        // one dash per character, not per byte
        assert_eq!(project_key("C:/한글"), "C----");
        assert_eq!(project_key(r"C:\_Workspace\x y"), "C---Workspace-x-y");
    }

    #[test]
    fn map_key_matches_case_blind_at_a_dash_boundary() {
        let m = maps(&[("Z:/Workspace", "Y:/new")]);
        assert_eq!(map_key("Z--Workspace", &m), "Y--new");
        assert_eq!(map_key("Z--Workspace-app", &m), "Y--new-app");
        assert_eq!(map_key("z--workspace-lower", &m), "Y--new-lower");
        // a longer name that merely starts with the old key is not under it
        assert_eq!(map_key("Z--Workspaces-x", &m), "Z--Workspaces-x");
        assert_eq!(map_key("C--here", &m), "C--here");
    }

    #[test]
    fn map_key_takes_the_first_map_that_fits() {
        let m = maps(&[("D:/a", "E:/one"), ("D:/a/b", "E:/two")]);
        assert_eq!(map_key("D--a-b-c", &m), "E--one-b-c");
        assert_eq!(map_key("D--x", &m), "D--x");
    }

    #[test]
    fn project_cwd_reads_the_first_cwd_of_the_first_transcript_that_has_one() {
        let d = scratch("keys", "cwd");
        std::fs::write(d.join("a-first.jsonl"), "{\"type\":\"summary\"}\n").unwrap();
        std::fs::write(
            d.join("b-second.jsonl"),
            "{\"cwd\":\"C:\\\\work\\\\app\"}\n{\"cwd\":\"C:\\\\other\"}\n",
        )
        .unwrap();
        std::fs::write(d.join("c.txt"), "{\"cwd\":\"C:\\\\nope\"}\n").unwrap();
        assert_eq!(project_cwd(&d).as_deref(), Some(r"C:\work\app"));
    }

    #[test]
    fn project_cwd_is_none_without_a_readable_cwd() {
        let d = scratch("keys", "nocwd");
        assert_eq!(project_cwd(&d), None);
        // a space after the colon is not what the script's pattern reads
        std::fs::write(d.join("s.jsonl"), "{\"cwd\": \"C:\\\\spaced\"}\n").unwrap();
        assert_eq!(project_cwd(&d), None);
        assert_eq!(project_cwd(&d.join("missing")), None);
    }
}
