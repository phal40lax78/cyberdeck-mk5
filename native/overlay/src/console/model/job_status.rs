// A job's words at the right of the console's queue, and their tone:
// `Get-ChatConsoleJobStatus` of the WPF console ported, with what it calls
// that no other file here ports yet: [Format-ChatOverlayWhen](src/overlay-data.ps1),
// [Format-ChatOverlayDeferral](src/overlay-data.ps1) (and
// [Format-ChatqDeferWhy](src/alerts.ps1)) and [Format-ChatqRunCarry](src/queue.ps1).
// They are here, not in a file each, because this is the only reader that
// needs them in the console; the `deferral` and `runCarry` kinds of the spec
// (5.1) are answered through this one.
//
// The job is read as the queue writes it, a JSON object, and every field may
// be missing: PowerShell reads a missing property as null, so here a missing
// key, a null and the empty text are told apart only where the function does.
// Stamps are read as `[datetime]::Parse` does of what the queue writes (an
// ISO 8601 stamp ending Z or an offset) and shown in `zone`, the PC's own at
// run time; the vector pins Korea Standard Time, which has no DST. A stamp
// with neither Z nor an offset is not read here: 5.1 takes it as UTC and Core
// keeps it as it is, so the two PowerShells disagree on it.

use chatq_core::whyheld::WhyHeld;
use chrono::{DateTime, Duration, NaiveDateTime, TimeZone};
use regex::Regex;
use serde_json::Value;
use std::sync::OnceLock;

/// A job's words and the tone they are drawn in: the function's `Text` and
/// `Tone`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub text: String,
    pub tone: &'static str,
}

fn status(text: String, tone: &'static str) -> Status {
    Status { text, tone }
}

/// [Format-ChatOverlayWhen](src/overlay-data.ps1): `14:05` on `now`'s day,
/// `Fri 14:05` under six days back (any time ahead too), `Oct 5` before.
pub fn overlay_when(at: NaiveDateTime, now: NaiveDateTime) -> String {
    let fmt = if at.date() == now.date() {
        "%H:%M"
    } else if now - at < Duration::days(6) {
        "%a %H:%M"
    } else {
        "%b %-d"
    };
    at.format(fmt).to_string()
}

/// PowerShell's truthiness of a value read from JSON: what `-not $x` and
/// `if ($x)` ask. An array is false when empty and as its one element when it
/// has one; text is true unless empty (so "0" is true); an object is true.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => match a.len() {
            0 => false,
            1 => truthy(&a[0]),
            _ => true,
        },
        Value::Object(_) => true,
    }
}

/// `[string]$x`, for the text a queue writes: null is empty, a bool is
/// `True` or `False`, a number as written. Anything else the queue does not
/// write in these fields.
fn string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => (if *b { "True" } else { "False" }).to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn field<'a>(job: &'a Value, name: &str) -> Option<&'a Value> {
    job.get(name)
}

fn is(v: Option<&Value>, word: &str) -> bool {
    string(v).eq_ignore_ascii_case(word)
}

/// [ConvertTo-ChatqDate](src/queue.ps1): a stamp as local time, or none when
/// it is empty or not a date.
pub(in crate::console) fn date<Tz: TimeZone>(
    v: Option<&Value>,
    zone: &Tz,
) -> Option<NaiveDateTime> {
    let s = v?.as_str()?;
    let d = DateTime::parse_from_rfc3339(s).ok()?;
    Some(d.with_timezone(zone).naive_local())
}

/// [Format-ChatqDeferWhy](src/alerts.ps1) behind the
/// [Format-ChatOverlayDeferral](src/overlay-data.ps1) check: what a queued
/// job the watcher put off waits for, while the hold lasts.
pub(in crate::console) fn deferral<Tz: TimeZone>(
    job: &Value,
    now: NaiveDateTime,
    zone: &Tz,
) -> Option<String> {
    let until = date(field(job, "deferUntil"), zone)?;
    if until <= now {
        return None;
    }
    let since = date(field(job, "deferSince"), zone).map(|s| overlay_when(s, now));
    WhyHeld::of_word(&string(field(job, "deferWhy")), since).shown()
}

/// [Format-ChatqRunCarry](src/queue.ps1): what a run carries of its chat's
/// session, as words. A Codex run says the model and effort its chat last ran
/// on, none when the job named a model of its own; an Antigravity or Copilot
/// CLI run says its chat's model, and none on a model of the job's.
fn run_carry(job: &Value) -> String {
    if is(field(job, "provider"), "codex") {
        if field(job, "runModel").is_some_and(truthy) {
            return String::new();
        }
        let model = string(field(job, "model"));
        let effort = string(field(job, "effortAtQueue"));
        let mut parts = Vec::new();
        if !model.is_empty() {
            parts.push(model);
        }
        if !effort.is_empty() {
            parts.push(format!("at effort {effort}"));
        }
        return parts.join(" ");
    }
    // an Antigravity run says only the model its chat had, as Codex does: a
    // -Model of the job's is not what the chat had, so none. No effort:
    // Get-ChatqRunCarry returns none for agy
    if is(field(job, "provider"), "antigravity") || is(field(job, "provider"), "copilotcli") {
        if field(job, "runModel").is_some_and(truthy) {
            return String::new();
        }
        return string(field(job, "model"));
    }
    let mut words = Vec::new();
    if field(job, "ultracode").is_some_and(truthy) {
        words.push("with Ultracode".to_string());
    }
    let effort = string(field(job, "effort"));
    if !effort.is_empty() {
        words.push(format!("at effort {effort}"));
    }
    words.join(", ")
}

/// `-match '^(\d|[A-Z][a-z]{2} \d)'`: an ETA that is a time, which "sends"
/// goes before. PowerShell matches without case, so "abc 5" is one; `\d` is
/// any Unicode digit in both engines.
fn eta_is_a_time(eta: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(\d|[A-Za-z]{3} \d)").unwrap())
        .is_match(eta)
}

/// The words for `job` at `now` (local), its `eta` the queue's own ("" for
/// none), stamps shown in `zone`.
pub fn job_status<Tz: TimeZone>(job: &Value, eta: &str, now: NaiveDateTime, zone: &Tz) -> Status {
    let at = |v: Option<&Value>| date(v, zone).map_or(String::new(), |d| overlay_when(d, now));
    let reason = job
        .get("result")
        .filter(|r| truthy(r))
        .and_then(|r| r.get("reason"))
        .filter(|r| truthy(r));
    let why = reason.map_or(String::new(), |r| format!(" - {}", string(Some(r))));
    let state = string(field(job, "state"));
    match state.to_ascii_lowercase().as_str() {
        "queued" => {
            let mut text = if eta.is_empty() {
                "queued".to_string()
            } else if eta_is_a_time(eta) {
                format!("sends {eta}")
            } else {
                eta.to_string()
            };
            // the continue auto-continue queued says so
            if field(job, "auto").is_some_and(truthy) {
                let when = if eta.is_empty() {
                    "after the reset"
                } else {
                    eta
                };
                text = format!("auto-continues {when}");
            }
            if let Some(wait) = deferral(job, now, zone) {
                text = wait;
            }
            status(text, "queued")
        }
        "running" => {
            let carry = run_carry(job);
            let uc = if carry.is_empty() {
                String::new()
            } else {
                format!(", {carry}")
            };
            status(
                format!("running since {}{uc}", at(field(job, "startedAt"))),
                "running",
            )
        }
        "needs-input" => status(format!("needs you{why}"), "waiting"),
        "done" => status(format!("done {}", at(field(job, "endedAt"))), "busy"),
        "failed" => status(format!("failed{why}"), "error"),
        "skipped" => status(format!("skipped{why}"), "faint"),
        _ => status(state, "dim"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use chrono::FixedOffset;
    use serde_json::json;

    fn parse_local(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").unwrap()
    }

    #[test]
    fn every_job_status_case_says_what_powershell_said() {
        // the vector's zone: Korea Standard Time, UTC+9 all year
        let kst = FixedOffset::east_opt(9 * 3600).unwrap();
        let n = testkit::check("jobStatus", |input: &Value| -> Value {
            let eta = input.get("eta").and_then(Value::as_str).unwrap_or("");
            let s = job_status(
                &input["job"],
                eta,
                parse_local(input["now"].as_str().unwrap()),
                &kst,
            );
            json!({ "text": s.text, "tone": s.tone })
        });
        assert!(n >= 100, "cases: {n}");
    }

    #[test]
    fn a_codex_held_job_says_whose_window_to_reload() {
        let now = parse_local("2026-11-30T10:00:00");
        let zone = FixedOffset::east_opt(0).unwrap();
        for why in ["codex-held", "Codex-Held"] {
            let job = json!({ "deferUntil": "2026-11-30T12:00:00Z", "deferWhy": why });
            assert_eq!(
                deferral(&job, now, &zone).as_deref(),
                Some("held by VS Code's Codex extension - reload its window")
            );
        }
    }

    #[test]
    fn an_antigravity_held_job_says_to_close_the_other_session() {
        let now = parse_local("2026-11-30T10:00:00");
        let zone = FixedOffset::east_opt(0).unwrap();
        for why in ["antigravity-held", "Antigravity-Held"] {
            let job = json!({ "deferUntil": "2026-11-30T12:00:00Z", "deferWhy": why });
            assert_eq!(
                deferral(&job, now, &zone).as_deref(),
                Some("open in another Antigravity session - close it there")
            );
        }
    }

    #[test]
    fn a_copilot_cli_run_says_its_chats_model_alone() {
        let mut job = json!({ "provider": "copilotcli", "model": "gpt-4.1", "effort": "high" });
        assert_eq!(run_carry(&job), "gpt-4.1");
        job["runModel"] = json!("other");
        assert_eq!(run_carry(&job), "");
    }

    #[test]
    fn a_week_back_is_a_date_and_a_time_ahead_is_a_weekday() {
        let now = parse_local("2026-11-30T10:00:00");
        assert_eq!(
            overlay_when(parse_local("2026-11-24T10:00:00"), now),
            "Nov 24"
        );
        assert_eq!(
            overlay_when(parse_local("2026-12-20T09:00:00"), now),
            "Sun 09:00"
        );
    }
}
