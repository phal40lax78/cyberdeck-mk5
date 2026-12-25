//! Test-ChatqPhoneEvent, Test-ChatqUserPresent and the other gates in front
//! of the channels (spec 4.3).

use chatq_core::fsx::read_json;
use chatq_core::json::{eq_true, get, ieq, ps_return, to_ps_string, truthy};
use chatq_core::runlive::quiet_minutes;
use chatq_core::time::Flavour;
use serde_json::Value;
use std::path::Path;

/// [Test-ChatqPhoneEvent](src/phone.ps1): `test`, `reply`, `pair`, `summary`
/// and `permission` always reach the phone; with `phoneEvents` absent or
/// null every event does; else the event must be in the list, case-blind.
pub fn phone_event(cfg: &Value, event: &str) -> bool {
    if ["test", "reply", "pair", "summary", "permission"]
        .iter()
        .any(|e| ieq(event, e))
    {
        return true;
    }
    match get(Some(cfg), "phoneEvents") {
        None | Some(Value::Null) => true,
        Some(Value::Array(a)) => a.iter().any(|x| ieq(&to_ps_string(Some(x)), event)),
        // `@($x)` makes a lone value a list of one
        Some(v) => ieq(&to_ps_string(Some(v)), event),
    }
}

/// [Test-ChatqPhoneWhilePresent](src/alerts.ps1): config `phoneWhilePresent`
/// is truthy, so the phone is sent to at the PC too.
pub fn phone_while_present(cfg: &Value) -> bool {
    truthy(get(Some(cfg), "phoneWhilePresent"))
}

/// [Test-ChatqUserPresent](src/alerts.ps1): at the PC now. `phoneWhilePresent`
/// is never present; `quietMinutes` (5 unset) of 0 or less turns the check
/// off; else present when `idle`, the seconds since the last input, is known
/// and below `quietMinutes * 60`. A `quietMinutes` that is no number makes
/// PowerShell's `[double]` cast throw out of Send-ChatqAlert; the port, which
/// never throws, reads it as not present, so the alert reaches the phone.
pub fn user_present(cfg: &Value, idle: Option<f64>) -> bool {
    if phone_while_present(cfg) {
        return false;
    }
    let Ok(m) = quiet_minutes(cfg) else {
        return false;
    };
    if m <= 0.0 {
        return false;
    }
    idle.is_some_and(|s| s < m * 60.0)
}

/// [Test-ChatqCommandLinks](src/alerts.ps1): `command` is set and
/// `commandLinks` is `$true`, so the command is a phone channel.
pub fn command_links(cfg: &Value) -> bool {
    truthy(get(Some(cfg), "command")) && eq_true(get(Some(cfg), "commandLinks"))
}

/// [Test-ChatqPhoneButtons](src/alerts.ps1): on unless `phoneButtons` is
/// `false` (`-eq $false`: the value converts to a bool).
pub fn phone_buttons(cfg: &Value) -> bool {
    not_false(get(Some(cfg), "phoneButtons"))
}

/// `-not ($x -eq $false)` for a setting that may be absent: true unless the
/// value is `false`, the text `False` in any case or the number 0. (A list
/// is read as not false: `-eq` would filter it, and no setting holds one.)
pub(crate) fn not_false(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        // `$x -eq $false` with $x a string: the right side becomes a string
        // too, "False", so that word in any case turns buttons off, and "" is
        // equal to nothing
        Some(Value::String(s)) => !ieq(s, "false"),
        // a number: 0 equals $false
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        _ => true,
    }
}

/// How long the Character view's `overlay-ui.json` stays good: it is written
/// every 2 s, so an older one is a panel gone.
const CHARACTER_VIEW_MS: i64 = 10_000;

/// `[int64]` of the `at` a JSON read holds; 0 for a missing one (PowerShell's
/// `[int64]$null`) and for one that is no number, where PowerShell would
/// throw. A value outside the `i64` range (or NaN) is the same case:
/// PowerShell's `[int64]` throws out of `Send-ChatqAlert`; here it reads as 0,
/// "long ago", so the toast shows instead of a saturated `i64::MAX` reading
/// as a future write that suppresses it.
fn at_ms(v: Option<&Value>) -> i64 {
    let f = match v {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        Some(Value::Bool(b)) => Some(f64::from(u8::from(*b))),
        _ => None,
    };
    // 2^63 is exactly representable; i64 holds [-2^63, 2^63).
    f.map(f64::round_ties_even)
        .filter(|f| (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(f))
        .map_or(0, |f| f as i64)
}

/// [Test-ChatqCharacterView](src/alerts.ps1) over what `overlay-ui.json`
/// held: `hud` is `$true` and `at` is within 10 s of `now_ms`. That view
/// shows no Windows popups.
pub fn character_view(ui: Option<&Value>, now_ms: i64) -> bool {
    let Some(ui) = ui.filter(|u| truthy(Some(u))) else {
        return false;
    };
    if !eq_true(get(Some(ui), "hud")) {
        return false;
    }
    now_ms.saturating_sub(at_ms(get(Some(ui), "at"))) < CHARACTER_VIEW_MS
}

/// [character_view] over `<data>/overlay-ui.json`, read as `Read-ChatqJson`
/// does; a missing file is no view.
pub fn character_view_file(data: &Path, now_ms: i64, fl: Flavour) -> bool {
    let ui = ps_return(read_json(&data.join("overlay-ui.json"), fl), fl);
    character_view(ui.as_ref(), now_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn five_events_always_reach_the_phone() {
        let only_done = json!({ "phoneEvents": ["done"] });
        for ev in ["test", "reply", "pair", "summary", "permission", "TEST"] {
            assert!(phone_event(&only_done, ev), "{ev}");
        }
        assert!(phone_event(&only_done, "done"));
        assert!(phone_event(&only_done, "DONE"));
        assert!(!phone_event(&only_done, "failed"));
    }

    #[test]
    fn phone_events_absent_or_null_lets_everything_by() {
        assert!(phone_event(&json!({}), "failed"));
        assert!(phone_event(&json!({ "phoneEvents": null }), "failed"));
        // an empty list is no event at all
        assert!(!phone_event(&json!({ "phoneEvents": [] }), "failed"));
        // a lone string is a list of one
        assert!(phone_event(&json!({ "phoneEvents": "failed" }), "failed"));
        assert!(!phone_event(&json!({ "phoneEvents": "failed" }), "done"));
    }

    #[test]
    fn a_user_is_present_while_idle_is_under_the_quiet_minutes() {
        let cfg = json!({});
        // five minutes unset
        assert!(user_present(&cfg, Some(299.0)));
        assert!(!user_present(&cfg, Some(300.0)));
        // idle unknown: not present
        assert!(!user_present(&cfg, None));
        assert!(user_present(&json!({ "quietMinutes": 1 }), Some(59.0)));
        assert!(!user_present(&json!({ "quietMinutes": 1 }), Some(60.0)));
        // 0 turns presence off, and so does a negative
        assert!(!user_present(&json!({ "quietMinutes": 0 }), Some(0.0)));
        assert!(!user_present(&json!({ "quietMinutes": -2 }), Some(0.0)));
        // a numeric string is cast
        assert!(user_present(&json!({ "quietMinutes": "2" }), Some(100.0)));
    }

    #[test]
    fn phone_while_present_is_never_present() {
        let cfg = json!({ "phoneWhilePresent": true });
        assert!(phone_while_present(&cfg));
        assert!(!user_present(&cfg, Some(0.0)));
        assert!(!phone_while_present(&json!({ "phoneWhilePresent": false })));
        assert!(!phone_while_present(&json!({})));
    }

    #[test]
    fn a_quiet_minutes_that_is_no_number_is_not_present() {
        assert!(!user_present(&json!({ "quietMinutes": "soon" }), Some(0.0)));
    }

    #[test]
    fn command_links_need_a_command_and_the_switch_on() {
        assert!(command_links(
            &json!({ "command": "x", "commandLinks": true })
        ));
        assert!(!command_links(&json!({ "command": "x" })));
        assert!(!command_links(
            &json!({ "command": "", "commandLinks": true })
        ));
        assert!(!command_links(
            &json!({ "command": "x", "commandLinks": false })
        ));
        assert!(!command_links(&json!({ "commandLinks": true })));
    }

    #[test]
    fn buttons_are_on_unless_phone_buttons_is_false() {
        assert!(phone_buttons(&json!({})));
        assert!(phone_buttons(&json!({ "phoneButtons": true })));
        assert!(phone_buttons(&json!({ "phoneButtons": null })));
        assert!(!phone_buttons(&json!({ "phoneButtons": false })));
    }

    #[test]
    fn the_character_view_is_a_hud_written_in_the_last_ten_seconds() {
        let ui = json!({ "hud": true, "at": 100_000 });
        assert!(character_view(Some(&ui), 100_000));
        assert!(character_view(Some(&ui), 109_999));
        assert!(!character_view(Some(&ui), 110_000));
        assert!(!character_view(
            Some(&json!({ "hud": false, "at": 100_000 })),
            100_000
        ));
        assert!(!character_view(Some(&json!({ "at": 100_000 })), 100_000));
        // no at is 0: long ago
        assert!(!character_view(Some(&json!({ "hud": true })), 100_000));
        assert!(!character_view(None, 100_000));
    }

    #[test]
    fn an_out_of_range_at_neither_panics_nor_suppresses_the_toast() {
        // PowerShell's [int64] throws on these; an i64::MIN saturation made
        // `now - at` overflow, an i64::MAX one read as a future write.
        for at in [json!(-1e30), json!(1e30), json!(9.3e18), json!("1e30")] {
            let ui = json!({ "hud": true, "at": at });
            assert!(!character_view(Some(&ui), 100_000), "{at}");
        }
        // the subtraction itself saturates rather than overflows
        let ui = json!({ "hud": true, "at": -1e18 });
        assert!(!character_view(Some(&ui), i64::MAX));
    }

    #[test]
    fn the_character_view_file_is_read_from_data() {
        let dir = std::env::temp_dir().join(format!("chatq-send-gate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!character_view_file(&dir, 5, Flavour::Desktop));
        std::fs::write(dir.join("overlay-ui.json"), r#"{"hud":true,"at":1000}"#).unwrap();
        assert!(character_view_file(&dir, 5000, Flavour::Desktop));
        assert!(!character_view_file(&dir, 11_000, Flavour::Core));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
