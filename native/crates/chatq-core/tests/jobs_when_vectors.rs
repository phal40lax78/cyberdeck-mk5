//! native/vectors/jobs-when.json: [ConvertFrom-ChatqWhen](src/commands.ps1)
//! called directly, answered by chatq_core::when. A case gives the clock
//! (`now`, and `date` or, left out, a day the answer only counts from) and
//! the function's `at` and `in`; the answer is what it returned or threw.

mod common;

use chatq_core::when::{WhenError, convert_from_when};
use chrono::{NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use common::Report;
use serde_json::{Value, json};

/// Any day does when the case names none: it counts days from it, and a bare
/// time takes it as its own today, as the PowerShell takes the PC's.
const DAY: &str = "2026-11-30";

fn answer(input: &Value) -> Result<Value, String> {
    let day = input["date"].as_str().unwrap_or(DAY);
    let date = NaiveDate::parse_from_str(day, "%Y-%m-%d").map_err(|e| format!("date: {e}"))?;
    let time = NaiveTime::parse_from_str(input["now"].as_str().unwrap_or_default(), "%H:%M:%S%.3f")
        .map_err(|e| format!("now: {e}"))?;
    let now: NaiveDateTime = date.and_time(time);
    let at = input["at"].as_str().unwrap_or_default();
    let inn = input["in"].as_str().unwrap_or_default();
    Ok(match convert_from_when(at, inn, now) {
        Ok(None) => json!({"kind": "none", "error": null, "days": null, "time": null}),
        Ok(Some(t)) => json!({
            "kind": "time",
            "error": null,
            "days": (t.date() - date).num_days(),
            "time": format!(
                "{:02}:{:02}:{:02}.{:03}",
                t.hour(), t.minute(), t.second(), t.nanosecond() / 1_000_000
            ),
        }),
        Err(WhenError::Use(e)) => json!({"kind": "use", "error": e, "days": null, "time": null}),
        Err(WhenError::Net) => json!({"kind": "net", "error": null, "days": null, "time": null}),
    })
}

#[test]
fn every_case_says_what_powershell_said() {
    let cases = common::load("jobs-when");
    assert!(cases.len() >= 150, "cases: {}", cases.len());
    let mut report = Report::new("jobs-when.json");
    for case in &cases {
        let got = match answer(&case.input) {
            Ok(g) => g,
            Err(why) => {
                for fl in case.flavours() {
                    report.fail(case, fl, why.clone());
                }
                continue;
            }
        };
        for fl in case.flavours() {
            report.check(case, fl, &got);
        }
    }
    report.finish();
}
