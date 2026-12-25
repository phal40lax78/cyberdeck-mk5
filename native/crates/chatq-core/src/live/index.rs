//! The chat index and the reads that go with it, moved out of the overlay
//! collector so chatqd can use them: the CSV's records ([csv_records]), the
//! index's rows ([IndexRow], [index_rows]; [Get-ChatIndex](src/core.ps1)),
//! [to_int] (PowerShell's `[int]` and `[int64]` casts of a value read from
//! JSON), [last_stamp] ([Get-ChatLastStamp](src/core.ps1)) and [read_tail]
//! (`Read-ChatqTail`).

use crate::json::{ieq, to_ps_string};
use crate::live::tail::{get_string, open_read};
use crate::paths::{Paths, join};
use crate::time::{Flavour, Instant, Zone, parse_stamp_in};
use chrono::FixedOffset;
use regex::Regex;
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

/// `$script:ChatIndexSep`: the unit separator between a row's previews.
const SEP: char = '\u{1F}';

static STAMP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^"timestamp"\s*:\s*"([^"]+)""#).expect("stamp regex"));
static OFFSET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([+-])(\d\d):?(\d\d)\s*$").expect("offset regex"));
static HOUR24: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*\d+-\d+-\d+T24:").expect("hour regex"));

// ---------------------------------------------------------------- csv

/// One record of a CSV as it lies in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record<'a> {
    /// its text, line end included, so that the records laid end to end are
    /// the file
    pub raw: &'a str,
    pub fields: Vec<String>,
}

impl Record<'_> {
    /// A line with nothing in it: no row.
    pub fn blank(&self) -> bool {
        self.fields.len() == 1 && self.fields[0].is_empty()
    }
}

/// `text` (no BOM) cut into records the way Import-Csv cuts it: a line end
/// outside quotes ends one (CRLF, LF or a lone CR), a comma outside quotes
/// ends a field, and `""` in quotes is a quote.
pub fn csv_records(text: &str) -> Vec<Record<'_>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' if quoted && matches!(chars.peek(), Some((_, '"'))) => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(std::mem::take(&mut field)),
            '\r' | '\n' if !quoted => {
                let mut end = i + 1;
                if c == '\r' && matches!(chars.peek(), Some((_, '\n'))) {
                    chars.next();
                    end += 1;
                }
                fields.push(std::mem::take(&mut field));
                out.push(Record {
                    raw: &text[start..end],
                    fields: std::mem::take(&mut fields),
                });
                start = end;
            }
            c => field.push(c),
        }
    }
    if start < text.len() {
        fields.push(field);
        out.push(Record {
            raw: &text[start..],
            fields,
        });
    }
    out
}

// ---------------------------------------------------------------- casts

fn cast_err(v: &Value, ty: &str) -> String {
    format!(
        "Cannot convert value \"{}\" to type \"{ty}\".",
        to_ps_string(Some(v))
    )
}

fn round_to(f: f64, lo: i64, hi: i64) -> Option<i64> {
    let r = f.round_ties_even();
    (r.is_finite() && r >= lo as f64 && r <= hi as f64).then_some(r as i64)
}

/// `[int]` / `[int64]` of a value read from JSON: a number rounded to even,
/// a string parsed (a hex one too), true as 1; an object or a list throws.
pub fn to_int(v: &Value, ty: &str, lo: i64, hi: i64, fl: Flavour) -> Result<i64, String> {
    let bad = || cast_err(v, ty);
    let n = match v {
        Value::Bool(b) => i64::from(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => i,
            None if n.as_u64().is_some() => return Err(bad()),
            None => round_to(n.as_f64().unwrap_or(f64::NAN), lo, hi).ok_or_else(bad)?,
        },
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                // Windows PowerShell 5.1 casts spaces alone to nothing
                if fl == Flavour::Desktop && !s.is_empty() {
                    return Err(bad());
                }
                0
            } else if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
                i64::from_str_radix(h, 16).map_err(|_| bad())?
            } else if let Ok(i) = t.parse::<i64>() {
                i
            } else if t.chars().all(|c| c.is_ascii_digit() || ".eE+-".contains(c)) {
                let f = t.parse::<f64>().map_err(|_| bad())?;
                round_to(f, lo, hi).ok_or_else(bad)?
            } else {
                return Err(bad());
            }
        }
        _ => {
            return Err(format!(
                "Cannot convert the \"{}\" value to type \"{ty}\".",
                to_ps_string(Some(v))
            ));
        }
    };
    if n < lo || n > hi { Err(bad()) } else { Ok(n) }
}

// ---------------------------------------------------------------- the index

/// One row of chat-index.csv as `$script:ChatIndexRead` makes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexRow {
    pub provider: String,
    pub path: String,
    pub size: i64,
    pub mtime: i64,
    pub id: String,
    pub title: String,
    pub titled: String,
    pub group: String,
    /// `Cwd`: None where the index (an older build's) has no such column, or
    /// a short row has no such field
    pub cwd: Option<String>,
    pub no_cwd: bool,
    /// `Hidden -eq 'True'`
    pub hidden: bool,
    /// `When`, the string as the index holds it
    pub when: String,
    pub first: Vec<String>,
    pub last: Vec<String>,
}

pub fn previews(s: &str) -> Vec<String> {
    s.split(SEP)
        .filter(|x| !x.is_empty())
        .map(str::to_string)
        .collect()
}

/// `[int64]$_.Size`: 0 for none; Err where PowerShell's cast throws.
pub fn cast_int64(s: Option<&str>, fl: Flavour) -> Result<i64, String> {
    match s {
        None => Ok(0),
        Some(s) => to_int(
            &Value::String(s.to_string()),
            "System.Int64",
            i64::MIN,
            i64::MAX,
            fl,
        ),
    }
}

/// `Import-Csv`'s rows made into [IndexRow]s. None where a Size or an Mtime
/// is no number: that throws out of the whole read, which Get-ChatIndex
/// takes for no rows.
pub fn read_index(bytes: &[u8], fl: Flavour) -> Option<Vec<IndexRow>> {
    let (text, _) = crate::utf8::read_text(bytes, fl);
    let recs = csv_records(&text);
    let mut it = recs.iter().filter(|r| !r.blank());
    let head = it.next()?;
    let col = |name: &str| head.fields.iter().position(|f| ieq(f, name));
    fn at<'r>(r: &'r Record, c: Option<usize>) -> Option<&'r str> {
        c.and_then(|i| r.fields.get(i)).map(String::as_str)
    }
    let (provider, path, size, mtime) = (col("Provider"), col("Path"), col("Size"), col("Mtime"));
    let (id, title, titled, group) = (col("Id"), col("Title"), col("Titled"), col("Group"));
    let (cwd, no_cwd, hidden, when) = (col("Cwd"), col("NoCwd"), col("Hidden"), col("When"));
    let (first, last) = (col("First"), col("Last"));
    let s = |r: &Record, c| at(r, c).unwrap_or_default().to_string();
    let mut out = Vec::new();
    for r in it {
        out.push(IndexRow {
            provider: s(r, provider),
            path: s(r, path),
            size: cast_int64(at(r, size), fl).ok()?,
            mtime: cast_int64(at(r, mtime), fl).ok()?,
            id: s(r, id),
            title: s(r, title),
            titled: s(r, titled),
            group: s(r, group),
            cwd: at(r, cwd).map(str::to_string),
            no_cwd: at(r, no_cwd).is_some_and(|v| ieq(v, "True")),
            hidden: at(r, hidden).is_some_and(|v| ieq(v, "True")),
            when: s(r, when),
            first: previews(at(r, first).unwrap_or_default()),
            last: previews(at(r, last).unwrap_or_default()),
        });
    }
    Some(out)
}

/// [Get-ChatIndex](src/core.ps1) without its cache: the rows of
/// data/chat-index.csv, none where there is no file or it cannot be read.
pub fn index_rows(p: &Paths, fl: Flavour) -> Vec<IndexRow> {
    let Ok(bytes) = std::fs::read(join(&p.data, "chat-index.csv")) else {
        return Vec::new();
    };
    read_index(&bytes, fl).unwrap_or_default()
}

// ---------------------------------------------------------------- the tail

/// `[DateTimeOffset]::TryParse($s, Invariant, AssumeUniversal)`, by the
/// crate's `DateTime.Parse` port with a zoneless time taken as UTC; what a
/// DateTimeOffset refuses and that port takes (an offset past 14:00, hour
/// 24, a `/Date(ms)/`) refused here. The overlay collector's `recent` module
/// re-exports this one.
pub fn dto_try_parse(s: &str, fl: Flavour) -> Option<Instant> {
    if s.contains("Date(") || HOUR24.is_match(s) {
        return None;
    }
    if let Some(c) = OFFSET.captures(s) {
        let h: i64 = c[2].parse().ok()?;
        let m: i64 = c[3].parse().ok()?;
        if h * 60 + m > 14 * 60 {
            return None;
        }
    }
    let utc = Zone::Fixed(FixedOffset::east_opt(0)?);
    parse_stamp_in(s, fl, utc)
}

/// The last `"timestamp"` of `text` that is a time ([Get-ChatLastStamp](src/core.ps1)
/// with no cap): None where the last one is not.
pub fn last_stamp(text: &str, fl: Flavour) -> Option<Instant> {
    let mut end = text.len();
    while let Some(at) = text[..end].rfind("\"timestamp\"") {
        if let Some(c) = STAMP.captures(&text[at..]) {
            return dto_try_parse(&c[1], fl);
        }
        end = at;
    }
    None
}

/// `Read-ChatqTail`: the last `size` bytes as text; None where the file will
/// not open.
pub fn read_tail(path: &Path, size: u64, fl: Flavour) -> Option<String> {
    let mut f = open_read(path).ok()?;
    let len = f.metadata().ok()?.len();
    let n = size.min(len) as usize;
    if n == 0 {
        return Some(String::new());
    }
    f.seek(SeekFrom::End(-(n as i64))).ok()?;
    let mut buf = vec![0u8; n];
    let mut got = 0;
    while got < n {
        match f.read(&mut buf[got..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => got += k,
        }
    }
    Some(get_string(&buf[..got], fl))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn csv(rows: &[&str]) -> Vec<u8> {
        rows.join("\r\n").into_bytes()
    }

    #[test]
    fn records_split_on_unquoted_line_ends_and_keep_quoted_ones() {
        let t = "a,\"b\nc\",\"d\"\"e\"\r\n\r\nx,y";
        let r = csv_records(t);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].fields, ["a", "b\nc", "d\"e"]);
        assert!(r[1].blank());
        assert_eq!(r[2].fields, ["x", "y"]);
        let whole: String = r.iter().map(|x| x.raw).collect();
        assert_eq!(whole, t);
    }

    #[test]
    fn an_index_reads_by_column_name_and_a_bad_size_is_no_rows() {
        let ok = csv(&[
            "Provider,Path,Size,Mtime,Id,Hidden,First",
            "claude,C:\\p\\a.jsonl,10,20,a,True,x\u{1F}y",
        ]);
        let rows = read_index(&ok, Flavour::Desktop).expect("rows");
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].size, rows[0].mtime), (10, 20));
        assert!(rows[0].hidden);
        assert_eq!(rows[0].first, ["x", "y"]);
        assert_eq!(rows[0].cwd, None);
        let bad = csv(&["Provider,Path,Size,Mtime", "claude,p,ten,20"]);
        assert_eq!(read_index(&bad, Flavour::Desktop), None);
    }

    #[test]
    fn casts_follow_powershell() {
        let int = |v: Value| to_int(&v, "System.Int64", i64::MIN, i64::MAX, Flavour::Desktop);
        assert_eq!(int(Value::from(2.5)), Ok(2));
        assert_eq!(int(Value::from("0x10")), Ok(16));
        assert_eq!(int(Value::from(true)), Ok(1));
        assert!(int(Value::from("ten")).is_err());
        assert!(int(Value::Array(vec![])).is_err());
    }

    #[test]
    fn the_last_stamp_that_is_a_time_is_the_one() {
        let t =
            "{\"timestamp\":\"2026-01-02T03:04:05Z\"}\n{\"timestamp\":\"2026-01-02T03:04:06Z\"}";
        let at = last_stamp(t, Flavour::Desktop).expect("a time");
        assert_eq!(at.timestamp() % 60, 6);
        // the last one is no time: none, not the one before it
        let t = "{\"timestamp\":\"2026-01-02T03:04:05Z\"}\n{\"timestamp\":\"soon\"}";
        assert_eq!(last_stamp(t, Flavour::Desktop), None);
    }
}
