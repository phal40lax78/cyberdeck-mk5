//! What `chatq -At 13:00` and `chatq -In 2h` mean, as
//! [ConvertFrom-ChatqWhen](src/commands.ps1) reads them, over wall-clock
//! times: the function adds to a local time and compares two, so a zone
//! never enters. One port answers the console's When choice
//! (`ConvertFrom-ChatConsoleWhen` of the WPF console, overlay
//! console::model::when) and the vector native/vectors/jobs-when.json.
//!
//! -In: the regex and unit rule, a part of a millisecond rounded the way
//! Windows PowerShell 5.1's `AddMinutes`, `AddHours` and `AddDays` round it
//! (to the nearest ms; Core cuts the part off, so a part over half a ms
//! differs between the editions and has no vector case; the port follows
//! 5.1, which the product runs).
//!
//! -At is the part of `[datetime]::TryParse` a person types in en-US: a
//! time ("13:00", "1:5", "1:00 PM", "13:00:30.5"), a date ("2026-12-01",
//! "12/1/2026") alone or followed by such a time, the two joined by white
//! space. An ISO date also takes a T or t joining an hh:mm[:ss] (no AM or
//! PM, no one digit part); a slash date takes no T. A fraction of a second
//! of any length is read to the 7th digit and the 8th rounds it (so
//! 23:59:59.99999995 is the next midnight). Anything else is refused,
//! which the PowerShell does not do for every form (it also takes dates
//! without a year, month names, a two digit year, other separators and a zone
//! suffix; the vector's generator lists them, and they are refused on
//! purpose, native/SPEC.md 8 risk 3): a bare "24:00" is the
//! next midnight on Core and an error on 5.1, so the vector has no case of
//! it. Culture is en-US, the one the cases are pinned to; a PowerShell on
//! another culture has other date forms.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime};
use regex::Regex;
use std::sync::OnceLock;

/// Why the function gave no time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WhenError {
    /// The function's own `throw`: its text, "-In '...': use 90m, 2h or 1d".
    Use(String),
    /// A .NET call under it threw (a number it cannot read, a time past the
    /// end of 9999): the text is the engine's own, which differs by edition
    /// and language, so none is kept.
    Net,
}

/// The function's answer for `-At` and `-In`: the time, or `None` when neither
/// is given. `-In` wins when both are, as in the PowerShell; an empty string
/// is "not given". `now` is the PC's local time (`Get-Date`).
pub fn convert_from_when(
    at: &str,
    inn: &str,
    now: NaiveDateTime,
) -> Result<Option<NaiveDateTime>, WhenError> {
    if !inn.is_empty() {
        return match parse_in(inn, now) {
            Some(t) => t.map(Some),
            None => Err(WhenError::Use(format!("-In '{inn}': use 90m, 2h or 1d"))),
        };
    }
    if !at.is_empty() {
        return match parse_at(at, now) {
            At::Time(t) => Ok(Some(t)),
            At::Refused => Err(WhenError::Use(format!("-At '{at}': use a time like 13:00"))),
            At::Net => Err(WhenError::Net),
        };
    }
    Ok(None)
}

/// .NET's DateTime ends at the end of 9999; chrono's does not.
fn in_range(t: NaiveDateTime) -> Option<NaiveDateTime> {
    (t.year() <= 9999).then_some(t)
}

fn re_in() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    // \d is any Unicode digit, as .NET's is
    RE.get_or_init(|| Regex::new(r"(?i)^\s*(\d+(?:\.\d+)?)\s*(m|min|h|hr|d)?\s*$").unwrap())
}

/// -In: 90m, 2h, 1d; a bare number is minutes. `None`: the pattern does not
/// match (the function throws its own text). `Some(Err(Net))`: it matches and
/// .NET then throws: a digit that is not 0-9, which `\d` takes and the
/// `[double]` cannot read, or a time past the end of 9999.
fn parse_in(v: &str, now: NaiveDateTime) -> Option<Result<NaiveDateTime, WhenError>> {
    let c = re_in().captures(v)?;
    let Ok(n) = c[1].parse::<f64>() else {
        return Some(Err(WhenError::Net));
    };
    let unit_ms = match c.get(2).map(|u| u.as_str().to_ascii_lowercase()) {
        Some(u) if u == "d" => 86_400_000.0,
        Some(u) if u.starts_with('h') => 3_600_000.0,
        _ => 60_000.0,
    };
    // DateTime.Add rounds to whole ms and refuses past +-MaxMillis
    let ms = (n * unit_ms + 0.5).floor();
    if ms >= 315_537_897_600_000.0 {
        return Some(Err(WhenError::Net));
    }
    Some(
        now.checked_add_signed(Duration::milliseconds(ms as i64))
            .and_then(in_range)
            .ok_or(WhenError::Net),
    )
}

fn re_time() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)^([0-9]{1,2})(?::([0-9]{1,2})(?::([0-9]{1,2})(?:\.([0-9]*))?)?)?(?:\s*(AM|PM))?$",
        )
        .unwrap()
    })
}

fn re_iso() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^([0-9]{4})-([0-9]{1,2})-([0-9]{1,2})").unwrap())
}

/// What follows an ISO date after a T or t, in any white space. A bare "."
/// after the seconds is refused here (`+`, not `*`): TryParse takes it after
/// a space-joined or bare time ("09:00:00." is a time) but not after a T.
fn re_iso_time() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\s*[Tt]\s*([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.([0-9]+))?)?$").unwrap()
    })
}

fn re_us() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^([0-9]{1,2})/([0-9]{1,2})/([0-9]{4})").unwrap())
}

/// The function's `'\d{4}|/'`: the text names a day, so none is added.
fn re_names_a_day() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\d{4}|/").unwrap())
}

/// A time of day as TryParse reads it: an hour alone needs AM or PM. 12 AM
/// is 0 and an hour past 12 with AM is refused; with PM an hour under 12 goes
/// 12 on and one past it stays (13:00 PM is 13:00); 23 is the last.
fn parse_time(s: &str) -> Option<(NaiveTime, bool)> {
    let c = re_time().captures(s)?;
    let ampm = c.get(5).map(|m| m.as_str().to_ascii_lowercase());
    if c.get(2).is_none() && ampm.is_none() {
        return None;
    }
    let mut hour: u32 = c[1].parse().ok()?;
    match ampm.as_deref() {
        Some("am") if hour > 12 => return None,
        Some("am") if hour == 12 => hour = 0,
        Some("pm") if hour < 12 => hour += 12,
        _ => {}
    }
    let min: u32 = c.get(2).map_or(Some(0), |m| m.as_str().parse().ok())?;
    let sec: u32 = c.get(3).map_or(Some(0), |m| m.as_str().parse().ok())?;
    clock(hour, min, sec, c.get(4).map(|f| f.as_str()))
}

/// A time of day, its fraction of a second of any length: 100 ns ticks to
/// the seventh digit, the eighth rounding the seventh. 23:59:59.99999995
/// rounds into the next day, which the flag says.
fn clock(hour: u32, min: u32, sec: u32, fraction: Option<&str>) -> Option<(NaiveTime, bool)> {
    let ticks: u32 = match fraction {
        Some(f) if !f.is_empty() => {
            let f = f.as_bytes();
            let digit = |i: usize| f.get(i).map_or(0, |b| u32::from(b - b'0'));
            let t = (0..7).fold(0, |a, i| a * 10 + digit(i));
            t + u32::from(digit(7) >= 5)
        }
        _ => 0,
    };
    let (t, wrapped) = NaiveTime::from_hms_opt(hour, min, sec)?
        .overflowing_add_signed(Duration::nanoseconds(i64::from(ticks) * 100));
    Some((t, wrapped != 0))
}

/// A date, its rest, and whether it was the ISO form (which alone takes a T).
fn parse_date(s: &str) -> Option<(NaiveDate, &str, bool)> {
    let (y, m, d, len, iso) = if let Some(c) = re_iso().captures(s) {
        (
            c[1].to_string(),
            c[2].to_string(),
            c[3].to_string(),
            c[0].len(),
            true,
        )
    } else {
        let c = re_us().captures(s)?;
        (
            c[3].to_string(),
            c[1].to_string(),
            c[2].to_string(),
            c[0].len(),
            false,
        )
    };
    let year: i32 = y.parse().ok()?;
    if year < 1 {
        return None;
    }
    let date = NaiveDate::from_ymd_opt(year, m.parse().ok()?, d.parse().ok()?)?;
    Some((date, &s[len..], iso))
}

enum At {
    Time(NaiveDateTime),
    /// TryParse said no.
    Refused,
    /// TryParse said yes and `AddDays(1)` then threw.
    Net,
}

/// -At: 13:00 today, tomorrow once that has passed; a date is taken as it
/// stands. The day is added only when the text names none: no four digits in
/// a row (a year, or a long fraction of a second) and no slash.
fn parse_at(at: &str, now: NaiveDateTime) -> At {
    // TryParse skips white space around the text; the day test reads it whole
    let v = at.trim();
    let parsed = (|| {
        let (date, (time, carry)) = match parse_date(v) {
            Some((date, rest, iso)) => {
                let time = if rest.is_empty() {
                    (NaiveTime::MIN, false)
                } else if let Some(c) = iso.then(|| re_iso_time().captures(rest)).flatten() {
                    let part = |i: usize| c.get(i).map_or(Some(0), |m| m.as_str().parse().ok());
                    clock(part(1)?, part(2)?, part(3)?, c.get(4).map(|f| f.as_str()))?
                } else if rest.starts_with(char::is_whitespace) {
                    parse_time(rest.trim_start())?
                } else {
                    return None;
                };
                (date, time)
            }
            None => (now.date(), parse_time(v)?),
        };
        let mut d = date.and_time(time);
        if carry {
            d = in_range(d.checked_add_signed(Duration::days(1))?)?;
        }
        Some(d)
    })();
    let Some(d) = parsed else {
        return At::Refused;
    };
    if !re_names_a_day().is_match(at) && d < now {
        return match d.checked_add_signed(Duration::days(1)).and_then(in_range) {
            Some(t) => At::Time(t),
            None => At::Net,
        };
    }
    At::Time(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: &str, time: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(&format!("{day} {time}"), "%Y-%m-%d %H:%M:%S%.3f").unwrap()
    }

    #[test]
    fn neither_given_is_none_and_in_wins() {
        let now = at("2026-11-30", "10:00:00.000");
        assert_eq!(convert_from_when("", "", now), Ok(None));
        assert_eq!(
            convert_from_when("13:00", "30m", now),
            Ok(Some(at("2026-11-30", "10:30:00.000")))
        );
    }

    #[test]
    fn a_passed_time_past_the_end_of_9999_is_the_engines_error() {
        let now = at("9999-12-31", "10:00:00.000");
        assert_eq!(convert_from_when("09:00", "", now), Err(WhenError::Net));
    }

    #[test]
    fn errors_say_which_switch() {
        let now = at("2026-11-30", "10:00:00.000");
        assert_eq!(
            convert_from_when("", "abc", now),
            Err(WhenError::Use("-In 'abc': use 90m, 2h or 1d".into()))
        );
        assert_eq!(
            convert_from_when("abc", "", now),
            Err(WhenError::Use("-At 'abc': use a time like 13:00".into()))
        );
    }
}
