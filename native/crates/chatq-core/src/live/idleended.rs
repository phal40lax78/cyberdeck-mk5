//! `data/idle-ended.json`: the note that a window's idle process of a chat
//! was ended, as [Add-ChatIdleEnded](src/host-work.ps1) writes it, with
//! [Read-ChatIdleEnded](src/host-work.ps1)'s filter,
//! [Get-ChatIdleEndedHosts](src/host-work.ps1) (the caller's
//! `host_start_of`) and [Test-ChatIdleEndedHost](src/host-work.ps1).
//! Vector: native/vectors/idle-ended.json.
//!
//! The file is written as Windows PowerShell 5.1 writes it: kept
//! notes are the `Value`s read, so an unknown field and the order of keys
//! survive, and their dates are not re-serialised, which pwsh 7 does.

use crate::fsx;
use crate::json::{self, ieq, to_ps_string, truthy};
use crate::time::{self, Flavour, Instant, Zone, stamp_utc};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;
use std::time::Duration;

/// Notes kept: the newest 200.
const KEEP: usize = 200;

/// Get-ChatIdleEndedHosts's answer: when each pid that runs started, None
/// for a start that cannot be read.
pub type HostStarts = HashMap<i32, Option<Instant>>;

/// Add-ChatIdleEnded: notes that `sid` was ended in the window whose
/// extension host is `host_pid`, started at `host_start` (None where
/// PowerShell has no `[datetime]` or MinValue), at `now`. `host_start_of`
/// answers for pids alone, as a table by pid of when each runs since (None
/// for a start that cannot be read, which lets a note pass by its pid); a pid
/// it leaves out is not running. It is asked only when the file has notes.
///
/// Nothing is written for an empty `sid` or a `host_pid` of 0 or less, nor
/// when `data/idle-ended.lock` is not had in 3 s. Never fails: the note is
/// worth less than the end it follows.
///
/// A note's age is 7 days of 24 hours; PowerShell's `AddDays(-7)` is
/// wall-clock, an hour off across a DST change only. A note kept is written
/// whole, where `ConvertTo-Json -Depth 4` turns a value nested past the
/// depth into text; nothing writes one.
pub fn add_idle_ended(
    data: &Path,
    sid: &str,
    host_pid: i32,
    host_start: Option<Instant>,
    now: Instant,
    host_start_of: &mut dyn FnMut(&[i32]) -> HostStarts,
) {
    if sid.is_empty() || host_pid <= 0 {
        return;
    }
    let mut add = Map::new();
    add.insert("sessionId".into(), Value::from(sid));
    add.insert("hostPid".into(), Value::from(host_pid));
    add.insert(
        "hostStart".into(),
        host_start.map_or(Value::Null, |t| Value::from(stamp_utc(t))),
    );
    add.insert("at".into(), Value::from(stamp_utc(now)));

    let Some(_lock) = fsx::lock_for(&data.join("idle-ended.lock"), Duration::from_secs(3)) else {
        return;
    };
    let path = data.join("idle-ended.json");
    let had = read_notes(&path);
    // the hosts looked up only when there are notes to look at
    let table = if had.is_empty() {
        None
    } else {
        let mut pids: Vec<i32> = Vec::new();
        for n in &had {
            let p = ps_int(json::get(Some(n), "hostPid"));
            if !pids.contains(&p) {
                pids.push(p);
            }
        }
        Some(host_start_of(&pids))
    };
    let cut = now - chrono::Duration::days(7);
    let mut keep: Vec<Value> = Vec::new();
    for n in had {
        // the same chat in the same window: the new note stands for it
        if ieq(&to_ps_string(json::get(Some(&n), "sessionId")), sid)
            && ps_int(json::get(Some(&n), "hostPid")) == host_pid
        {
            continue;
        }
        // Deferred: DEFERRED.md "Dates past the shapes the vectors pin"
        match time::date_of_in(json::get(Some(&n), "at"), Flavour::Desktop, Zone::Local) {
            Some(at) if at >= cut => {}
            _ => continue,
        }
        if table.as_ref().is_some_and(|t| !host_is_here(&n, t)) {
            continue;
        }
        keep.push(n);
    }
    keep.push(Value::Object(add));
    let from = keep.len().saturating_sub(KEEP);
    let mut notes = Map::new();
    notes.insert("notes".into(), Value::Array(keep.split_off(from)));
    let _ = fsx::save_text(&path, &compress(&Value::Object(notes)));
}

/// Read-ChatIdleEnded: the notes of the file, none when it is missing or
/// cannot be read; a note only with a truthy `sessionId` and a `hostPid`
/// above 0 as `[int]`. A byte-order mark is trimmed.
fn read_notes(path: &Path) -> Vec<Value> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{FEFF}');
    let Some(file @ Value::Object(_)) =
        json::parse_tolerant_in(text.as_bytes(), Flavour::Desktop).value
    else {
        return Vec::new();
    };
    let list = match json::get(Some(&file), "notes") {
        Some(Value::Array(a)) => a.clone(),
        None | Some(Value::Null) => Vec::new(),
        Some(one) => vec![one.clone()],
    };
    list.into_iter()
        .filter(|n| {
            json::get(Some(n), "sessionId").is_some_and(|s| truthy(Some(s)))
                && ps_int(json::get(Some(n), "hostPid")) > 0
        })
        .collect()
}

/// Test-ChatIdleEndedHost: a note's host pid in `table`, started when the
/// note says, to 3 s. A note or a table row with no start goes by the pid
/// alone.
fn host_is_here(note: &Value, table: &HostStarts) -> bool {
    let Some(start) = table.get(&ps_int(json::get(Some(note), "hostPid"))) else {
        return false;
    };
    // Deferred: DEFERRED.md "Dates past the shapes the vectors pin"
    let want = time::date_of_in(
        json::get(Some(note), "hostStart"),
        Flavour::Desktop,
        Zone::Local,
    );
    match (want, start) {
        (Some(w), Some(s)) => (*s - w).abs() <= chrono::Duration::seconds(3),
        _ => true,
    }
}

/// `[int]$x` of a value read from JSON; 0 where PowerShell has no int to
/// make of it (the pid then fails the `-gt 0` test): a double rounds to the
/// even, a string is read as a number.
fn ps_int(v: Option<&Value>) -> i32 {
    fn of_f64(f: f64) -> i32 {
        let r = f.round_ties_even();
        if r.is_finite() && r >= i32::MIN as f64 && r <= i32::MAX as f64 {
            r as i32
        } else {
            0
        }
    }
    match v {
        Some(Value::Number(n)) => match n.as_i64() {
            Some(i) => i32::try_from(i).unwrap_or(0),
            None => n.as_f64().map_or(0, of_f64),
        },
        Some(Value::String(s)) => {
            let t = s.trim();
            match t.parse::<i64>() {
                Ok(i) => i32::try_from(i).unwrap_or(0),
                Err(_) => t.parse::<f64>().map_or(0, of_f64),
            }
        }
        Some(Value::Bool(b)) => i32::from(*b),
        _ => 0,
    }
}

/// `ConvertTo-Json -Compress` as Windows PowerShell 5.1 writes it: a string
/// has `<`, `>`, `&`, `'`, the control characters, U+0085, U+2028 and U+2029
/// as lower-case `\uXXXX` and everything else as is.
fn compress(v: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, v);
    out
}

fn write_value(out: &mut String, v: &Value) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => write_string(out, s),
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(out, x);
            }
            out.push(']');
        }
        Value::Object(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(out, k);
                out.push(':');
                write_value(out, x);
            }
            out.push('}');
        }
    }
}

fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' | '>' | '&' | '\'' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_string_is_escaped_as_windows_powershell_5_1_does() {
        let v = json!({"a": "<b>&'\"\\\u{1}\t\u{85}\u{2028}\u{7f}\u{d55c}"});
        assert_eq!(
            compress(&v),
            "{\"a\":\"\\u003cb\\u003e\\u0026\\u0027\\\"\\\\\\u0001\\t\\u0085\\u2028\u{7f}\u{d55c}\"}"
        );
    }

    #[test]
    fn an_int_cast_is_powershells() {
        assert_eq!(ps_int(Some(&json!(12))), 12);
        assert_eq!(ps_int(Some(&json!(12.5))), 12);
        assert_eq!(ps_int(Some(&json!(13.5))), 14);
        assert_eq!(ps_int(Some(&json!(" 7 "))), 7);
        assert_eq!(ps_int(Some(&json!("x"))), 0);
        assert_eq!(ps_int(Some(&json!(1e12))), 0);
        assert_eq!(ps_int(Some(&json!(null))), 0);
        assert_eq!(ps_int(None), 0);
    }
}
