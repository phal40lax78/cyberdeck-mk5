// The console's detail line for an auto job: when the limit cut it off and
// when it resets, or when a 529 did: [Format-ChatqAutoJobNote](src/auto-continue.ps1)
// ported, the part of [Get-ChatqAutoJobNote](src/auto-continue.ps1) after it
// read the job's marker file. The port takes the marker already read, so the
// file stays with the caller; a missing marker is `None`.
//
// Stamps are read as job_status does (Z or an offset) and shown in `zone`,
// by [Format-ChatqClockTime](src/phone-extras.ps1): `HH:mm` on `now`'s day,
// `ddd HH:mm` (English) on another.

use super::job_status::date;
use chrono::{NaiveDateTime, TimeZone};
use serde_json::Value;

fn clock<Tz: TimeZone>(v: Option<&Value>, now: NaiveDateTime, zone: &Tz) -> Option<String> {
    let at = date(v, zone)?;
    let fmt = if at.date() == now.date() {
        "%H:%M"
    } else {
        "%a %H:%M"
    };
    Some(at.format(fmt).to_string())
}

/// The note for an auto job whose marker is `marker` (`None` when it has
/// none), `now` and `zone` the PC's local time and zone.
pub fn auto_job_note<Tz: TimeZone>(
    marker: Option<&Value>,
    now: NaiveDateTime,
    zone: &Tz,
) -> String {
    let cut = marker.and_then(|m| clock(m.get("cutAt"), now, zone));
    let reset = marker.and_then(|m| clock(m.get("resetsAt"), now, zone));
    let mut t = "queued by auto-continue".to_string();
    let overloaded = marker
        .and_then(|m| m.get("why"))
        .and_then(Value::as_str)
        .is_some_and(|w| w.eq_ignore_ascii_case("overloaded"));
    if overloaded {
        let at = cut.map(|c| format!(" at {c}")).unwrap_or_default();
        return format!("{t}: a 529 cut this chat off{at}, and it goes when Claude is back");
    }
    if cut.is_some() || reset.is_some() {
        t.push_str(": the limit cut this chat off");
        if let Some(c) = cut {
            t.push_str(&format!(" at {c}"));
        }
        if let Some(r) = reset {
            t.push_str(&format!(", and it resets at {r}"));
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use chrono::FixedOffset;
    use serde_json::{Value, json};

    #[test]
    fn every_auto_note_case_says_what_powershell_said() {
        // the vector's zone: Korea Standard Time, UTC+9 all year
        let kst = FixedOffset::east_opt(9 * 3600).unwrap();
        let n = testkit::check("autoNote", |input: &Value| -> Value {
            let now =
                NaiveDateTime::parse_from_str(input["now"].as_str().unwrap(), "%Y-%m-%dT%H:%M:%S")
                    .unwrap();
            let marker = Some(&input["marker"]).filter(|m| !m.is_null());
            json!(auto_job_note(marker, now, &kst))
        });
        assert!(n >= 36, "cases: {n}");
    }
}
