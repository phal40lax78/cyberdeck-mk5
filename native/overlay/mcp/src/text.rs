//! How the answers write text and times: long text cut at a stated length
//! with `…`, and a time as ISO 8601 with the local offset
//! (`2026-12-04T10:42:00+09:00`).

use chatq_core::time::{Flavour, Instant, Zone, date_of_in};
use chrono::{DateTime, Local, SecondsFormat};
use serde_json::Value;

/// `s` cut to `max` characters, with `…` after a cut.
pub fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s.to_string(),
    }
}

/// A time as the answers write it: local, to the second, with its offset.
pub fn iso(t: Instant) -> String {
    t.with_timezone(&Local)
        .to_rfc3339_opts(SecondsFormat::Secs, false)
}

/// An epoch-millisecond field of overlay.json as [iso] writes it; null for
/// anything that is no time.
pub fn from_ms(v: Option<&Value>) -> Value {
    let ms = v.and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)));
    match ms.and_then(DateTime::from_timestamp_millis) {
        Some(t) => Value::String(iso(t)),
        None => Value::Null,
    }
}

/// A date string of a job file as [iso] writes it, read as Windows
/// PowerShell 5.1 reads it. A string that names no time stays as it is, so
/// nothing a file holds is lost; no string is null.
pub fn from_stamp(v: Option<&Value>) -> Value {
    match date_of_in(v, Flavour::Desktop, Zone::Local) {
        Some(t) => Value::String(iso(t)),
        None => match v {
            Some(Value::String(s)) if !s.is_empty() => Value::String(s.clone()),
            _ => Value::Null,
        },
    }
}

/// A string field, or null.
pub fn string_of(v: Option<&Value>) -> Value {
    match v {
        Some(Value::String(s)) => Value::String(s.clone()),
        _ => Value::Null,
    }
}

/// A string field cut at `max`, or null.
pub fn cut_of(v: Option<&Value>, max: usize) -> Value {
    match v {
        Some(Value::String(s)) => Value::String(cut(s, max)),
        _ => Value::Null,
    }
}

/// A field as it is, or null where it is absent.
pub fn pick(v: Option<&Value>, key: &str) -> Value {
    chatq_core::json::get(v, key)
        .cloned()
        .unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_counts_characters_and_marks_itself() {
        assert_eq!(cut("abc", 3), "abc");
        assert_eq!(cut("abcd", 3), "abc…");
        assert_eq!(cut("한글한글", 2), "한글…");
        assert_eq!(cut("", 0), "");
    }

    #[test]
    fn a_time_is_local_to_the_second_with_its_offset() {
        let t = DateTime::from_timestamp_millis(1_796_349_058_719).unwrap();
        let s = iso(t);
        assert_eq!(s.len(), "2026-12-04T10:42:00+09:00".len(), "{s}");
        assert_eq!(
            DateTime::parse_from_rfc3339(&s).unwrap().timestamp(),
            1_796_349_058
        );
    }

    #[test]
    fn no_time_is_null_and_an_unreadable_stamp_is_kept() {
        assert_eq!(from_ms(None), Value::Null);
        assert_eq!(from_ms(Some(&Value::String("x".into()))), Value::Null);
        assert_eq!(from_stamp(None), Value::Null);
        let junk = Value::String("soon".into());
        assert_eq!(from_stamp(Some(&junk)), junk);
    }
}
