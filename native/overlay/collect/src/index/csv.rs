//! The index as [Save-ChatIndex](src/core.ps1) writes it under Windows
//! PowerShell 5.1: `Export-Csv -NoTypeInformation -Encoding UTF8`.
//!
//! A byte-order mark (5.1 reads a file with none in the ANSI code page, which
//! garbles Hangul), a header, every field in quotes with `"` doubled, CRLF
//! after every line, the last included. `Hidden` and `NoCwd` are `True` and
//! `False`. A null `Cwd` is the one field Export-Csv leaves bare (`,,`): an
//! empty string is `""`, which is [IndexRow]'s `Some("")` against its
//! `None`. No row at all is the mark alone, as 5.1 writes it.

use chatq_core::live::index::IndexRow;

/// `$script:ChatIndexSep`: the unit separator between a row's previews.
const SEP: &str = "\u{1F}";

/// Save-ChatIndex's columns, in its order.
const HEADER: [&str; 14] = [
    "Provider", "Path", "Size", "Mtime", "Id", "Title", "Titled", "Group", "Hidden", "When",
    "First", "Last", "Cwd", "NoCwd",
];

/// `"` and the text with its quotes doubled.
fn quoted(out: &mut String, v: &str) {
    out.push('"');
    out.push_str(&v.replace('"', "\"\""));
    out.push('"');
}

fn line(out: &mut String, fields: &[Option<&str>]) {
    for (i, f) in fields.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        if let Some(v) = f {
            quoted(out, v);
        }
    }
    out.push_str("\r\n");
}

fn truth(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

/// The file's text, mark included, for `rows` in order.
pub(super) fn to_csv(rows: &[IndexRow]) -> String {
    let mut out = String::from('\u{FEFF}');
    if rows.is_empty() {
        return out;
    }
    line(&mut out, &HEADER.map(Some));
    for r in rows {
        let (size, mtime) = (r.size.to_string(), r.mtime.to_string());
        let (first, last) = (r.first.join(SEP), r.last.join(SEP));
        line(
            &mut out,
            &[
                Some(&r.provider),
                Some(&r.path),
                Some(&size),
                Some(&mtime),
                Some(&r.id),
                Some(&r.title),
                Some(&r.titled),
                Some(&r.group),
                Some(truth(r.hidden)),
                Some(&r.when),
                Some(&first),
                Some(&last),
                r.cwd.as_deref(),
                Some(truth(r.no_cwd)),
            ],
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chatq_core::live::index::read_index;
    use chatq_core::time::Flavour;

    fn rows() -> Vec<IndexRow> {
        vec![
            IndexRow {
                provider: "claude".into(),
                path: r"C:\h\.claude\projects\p-1\aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa.jsonl"
                    .into(),
                size: 1234,
                mtime: 639000000012345678,
                id: "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa".into(),
                title: "Say \"hi\", then go".into(),
                titled: "renamed".into(),
                group: "p-1".into(),
                when: "2026-12-06T14:03:11.1234567+09:00".into(),
                first: vec!["one".into(), "two".into()],
                last: vec!["x".into()],
                ..IndexRow::default()
            },
            IndexRow {
                provider: "codex".into(),
                path: r"C:\h\.codex\sessions\r.jsonl".into(),
                size: 5,
                mtime: 639000000000000000,
                id: "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb".into(),
                title: "\u{AC00}\u{B098} a".into(),
                titled: "thread name".into(),
                group: "repo".into(),
                hidden: true,
                when: "2026-12-06T14:03:11.0000000+09:00".into(),
                cwd: Some(r"D:\work\repo".into()),
                no_cwd: true,
                ..IndexRow::default()
            },
        ]
    }

    /// What Windows PowerShell 5.1's Save-ChatIndex pipeline wrote for these
    /// two rows (the claude one with a null Cwd, the codex one with none of
    /// either preview).
    fn written_by_5_1() -> String {
        [
            "\u{FEFF}\"Provider\",\"Path\",\"Size\",\"Mtime\",\"Id\",\"Title\",\"Titled\",\"Group\",\"Hidden\",\"When\",\"First\",\"Last\",\"Cwd\",\"NoCwd\"\r\n",
            "\"claude\",\"C:\\h\\.claude\\projects\\p-1\\aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa.jsonl\",\"1234\",\"639000000012345678\",\"aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa\",\"Say \"\"hi\"\", then go\",\"renamed\",\"p-1\",\"False\",\"2026-12-06T14:03:11.1234567+09:00\",\"one\u{1F}two\",\"x\",,\"False\"\r\n",
            "\"codex\",\"C:\\h\\.codex\\sessions\\r.jsonl\",\"5\",\"639000000000000000\",\"bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb\",\"\u{AC00}\u{B098} a\",\"thread name\",\"repo\",\"True\",\"2026-12-06T14:03:11.0000000+09:00\",\"\",\"\",\"D:\\work\\repo\",\"True\"\r\n",
        ]
        .concat()
    }

    #[test]
    fn the_text_is_what_5_1_writes() {
        assert_eq!(to_csv(&rows()), written_by_5_1());
    }

    #[test]
    fn a_bare_and_an_empty_cwd_differ_as_they_do_in_5_1() {
        let mut r = rows();
        r.truncate(1);
        r[0].cwd = Some(String::new());
        assert!(to_csv(&r).ends_with("\"x\",\"\",\"False\"\r\n"));
    }

    #[test]
    fn no_rows_is_the_mark_alone() {
        assert_eq!(to_csv(&[]).as_bytes(), b"\xEF\xBB\xBF");
    }

    #[test]
    fn what_is_written_reads_back_as_it_was() {
        let back = read_index(to_csv(&rows()).as_bytes(), Flavour::Desktop).expect("rows");
        let mut want = rows();
        // a bare Cwd reads as an empty one
        want[0].cwd = Some(String::new());
        assert_eq!(back, want);
    }
}
