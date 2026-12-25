// What the console's When choice means: `ConvertFrom-ChatConsoleWhen` of the WPF console
// ported, less its At branch (D27 of docs/console-slint-spec.md): this console
// has no At choice, so 'at' reads as In, as any unknown chip does. A draft the
// WPF console saved with at opens as In with its text kept, so Send refuses it
// ("is not a time - 90m, 2h or 1d") until changed and never sends early. The
// console's own half is small: next and turn hold no time, in hands the field
// to [ConvertFrom-ChatqWhen](src/commands.ps1) and turns its refusal into a
// sentence. That function is chatq-core's when::convert_from_when (one port,
// answering this vector and jobs-when.json): its rules, and which forms of
// .NET's TryParse it reads, are written there. Its -At path stays for chatq.

use chatq_core::when;
use chrono::NaiveDateTime;

/// What a job holds for the choice: the function's `Error`, `NotBefore`,
/// `First` and `SendNow`.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub error: Option<String>,
    pub not_before: Option<NaiveDateTime>,
    pub first: bool,
    pub send_now: bool,
}

fn plan(not_before: Option<NaiveDateTime>, first: bool, send_now: bool) -> Plan {
    Plan {
        error: None,
        not_before,
        first,
        send_now,
    }
}

fn refusal(error: String) -> Plan {
    Plan {
        error: Some(error),
        not_before: None,
        first: false,
        send_now: false,
    }
}

/// `when` is the chip (next, now, turn, in; anything else, at too, reads as in),
/// `value` the field's text, `now` the PC's local time.
pub fn convert_from_when(when: &str, value: &str, now: NaiveDateTime) -> Plan {
    // -eq and -in are case-insensitive in PowerShell
    if when.eq_ignore_ascii_case("next") || when.eq_ignore_ascii_case("now") {
        return plan(None, true, true);
    }
    if when.eq_ignore_ascii_case("turn") {
        return plan(None, false, false);
    }
    let v = value.trim();
    if v.is_empty() {
        return refusal("give a time - 90m, 2h or 1d".to_string());
    }
    // the PowerShell catches a throw whatever its cause
    match when::convert_from_when("", v, now) {
        Ok(Some(t)) => plan(Some(t), false, false),
        _ => refusal(format!("'{v}' is not a time - 90m, 2h or 1d")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use chrono::{NaiveDate, NaiveTime, Timelike};
    use serde_json::{Value, json};

    #[test]
    fn an_at_draft_reads_as_in() {
        let now = NaiveDate::from_ymd_opt(2026, 11, 30)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap();
        let p = convert_from_when("at", "13:00", now);
        assert_eq!(
            p.error.as_deref(),
            Some("'13:00' is not a time - 90m, 2h or 1d")
        );
        assert_eq!(p.not_before, None);
        assert!(!p.first && !p.send_now);
        let at = convert_from_when("AT", "2h", now);
        assert_eq!(at, convert_from_when("in", "2h", now));
        assert!(at.error.is_none() && at.not_before.is_some());
    }

    #[test]
    fn every_when_case_says_what_powershell_said() {
        let n = testkit::check("when", |input: &Value| -> Value {
            let day = input["date"].as_str().unwrap_or("2026-11-30");
            let date = NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap();
            let time =
                NaiveTime::parse_from_str(input["now"].as_str().unwrap(), "%H:%M:%S%.3f").unwrap();
            let p = convert_from_when(
                input["when"].as_str().unwrap_or(""),
                input["value"].as_str().unwrap_or(""),
                date.and_time(time),
            );
            let not_before = p.not_before.map(|t| {
                json!({
                    "days": (t.date() - date).num_days(),
                    "time": format!(
                        "{:02}:{:02}:{:02}.{:03}",
                        t.hour(), t.minute(), t.second(), t.nanosecond() / 1_000_000
                    ),
                })
            });
            json!({
                "error": p.error,
                "notBefore": not_before,
                "first": p.first,
                "sendNow": p.send_now,
            })
        });
        assert!(n >= 68, "cases: {n}");
    }
}
