//! The phone's gates on config.json, as the live alerts ask them:
//! [Test-ChatqPhoneChannel](src/phone.ps1), [Test-ChatqLiveAlertsOn](src/phone.ps1),
//! [Test-ChatqPhoneEvent](src/phone.ps1), [Get-ChatqQuietMinutes](src/alerts.ps1),
//! [Test-ChatqPhoneAway](src/alerts.ps1) and [Test-ChatqUserAway](src/alerts.ps1),
//! and the pass's config.json, read as [Get-ChatqLiveAlertConfig](src/phone.ps1)
//! reads it. Nothing here sends, and no value of the config is logged.
//!
//! The 10 s the config stands are on the monotonic clock, where
//! PowerShell's are on the wall clock (`[Math]::Abs($Now - $pc.At)`): a
//! clock set back does not hold the config for as long as it went back. A
//! deliberate difference (SPEC 3.10).

use crate::config::ps_double;
use chatq_core::fsx::read_json;
use chatq_core::json::{eq_true, get, ieq, to_ps_string, truthy};
use chatq_core::time::Flavour;
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant, UNIX_EPOCH};

/// How long a config read stands before config.json's write time is
/// looked at again.
pub const EVERY: Duration = Duration::from_secs(10);

/// `$Ctx.PhoneCfg`: config.json's stamp, its parse, and when it was looked at.
#[derive(Clone, Debug, Default)]
pub struct CfgCache {
    stamp: u64,
    cfg: Value,
    at: Option<Instant>,
}

impl CfgCache {
    /// Get-ChatqLiveAlertConfig: the parse, looked at every 10 s at most
    /// and read again only once the file's write time moved.
    pub fn get(&mut self, path: &Path, mono: Instant, fl: Flavour) -> &Value {
        let fresh = self.at.is_some_and(|at| {
            mono.checked_duration_since(at)
                .or_else(|| at.checked_duration_since(mono))
                .is_some_and(|d| d < EVERY)
        });
        if !fresh {
            let stamp = std::fs::metadata(path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| (d.as_nanos() / 100) as u64);
            if self.at.is_none() || self.stamp != stamp {
                self.stamp = stamp;
                self.cfg = config(path, fl);
            }
            self.at = Some(mono);
        }
        &self.cfg
    }
}

/// Get-ChatqConfig: config.json, `{}` where it reads as nothing.
pub fn config(path: &Path, fl: Flavour) -> Value {
    read_json(path, fl)
        .filter(|v| truthy(Some(v)))
        .unwrap_or_else(|| json!({}))
}

/// `$x -eq $false` as an `if` takes it: the right side converted to the
/// left side's type; of a list, the items equal to it (an item that is a
/// list never is), true where they are two or more, else the one's truth.
fn eq_false(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => !*b,
        Some(Value::String(s)) => ieq(s, "false"),
        Some(Value::Number(n)) => n.as_f64() == Some(0.0),
        Some(Value::Array(a)) => {
            let m: Vec<&Value> = a
                .iter()
                .filter(|x| !x.is_array() && eq_false(Some(x)))
                .collect();
            match m.as_slice() {
                [] => false,
                [one] => truthy(Some(one)),
                _ => true,
            }
        }
        _ => false,
    }
}

/// Test-ChatqPhoneChannel: Join, ntfy, or a command carrying the reply
/// link (Test-ChatqCommandLinks).
pub fn channel(cfg: &Value) -> bool {
    let c = Some(cfg);
    truthy(get(c, "join"))
        || truthy(get(c, "ntfy"))
        || (truthy(get(c, "command")) && eq_true(get(c, "commandLinks")))
}

/// Test-ChatqLiveAlertsOn: on unless liveAlerts is set to false.
pub fn live_alerts_on(cfg: &Value) -> bool {
    !get(Some(cfg), "liveAlerts").is_some_and(|v| eq_false(Some(v)))
}

/// Test-ChatqPhoneEvent: phoneEvents absent or null lets every event
/// through; else `$Event -in @($Cfg.phoneEvents)`, which compares each item
/// `-eq` the event, the item's type first.
pub fn event_on(cfg: &Value, ev: &str) -> bool {
    if ["test", "reply", "pair", "summary", "permission"]
        .iter()
        .any(|e| ieq(e, ev))
    {
        return true;
    }
    let list = match get(Some(cfg), "phoneEvents") {
        None | Some(Value::Null) => return true,
        Some(Value::Array(a)) => a.clone(),
        Some(v) => vec![v.clone()],
    };
    list.iter().any(|x| match x {
        Value::String(s) => ieq(s, ev),
        // a non-empty string is $true
        Value::Bool(b) => *b == !ev.is_empty(),
        _ => false,
    })
}

/// Get-ChatqQuietMinutes: `[double]` of quietMinutes, 5 when unset; Err
/// with the cast's first sentence where it cannot take it.
pub fn quiet_minutes(cfg: &Value, fl: Flavour) -> Result<f64, String> {
    match get(Some(cfg), "quietMinutes") {
        None => Ok(5.0),
        Some(v) => ps_double(v, fl).ok_or_else(|| {
            format!(
                "Cannot convert value \"{}\" to type \"System.Double\".",
                to_ps_string(Some(v))
            )
        }),
    }
}

/// Test-ChatqPhoneWhilePresent
pub fn while_present(cfg: &Value) -> bool {
    truthy(get(Some(cfg), "phoneWhilePresent"))
}

/// Test-ChatqUserAway: idle for quietMinutes, known; 0 minutes or an idle
/// clock that cannot be read is never away. `idle` is Get-ChatqIdleSeconds.
pub fn user_away(cfg: &Value, fl: Flavour, idle: &dyn Fn() -> Option<f64>) -> Result<bool, String> {
    let m = quiet_minutes(cfg, fl)?;
    if m <= 0.0 {
        return Ok(false);
    }
    Ok(idle().is_some_and(|s| s >= m * 60.0))
}

/// Test-ChatqPhoneAway: away, or phoneWhilePresent on.
pub fn phone_away(
    cfg: &Value,
    fl: Flavour,
    idle: &dyn Fn() -> Option<f64>,
) -> Result<bool, String> {
    if while_present(cfg) {
        return Ok(true);
    }
    user_away(cfg, fl, idle)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FL: Flavour = Flavour::Desktop;

    #[test]
    fn a_channel_is_join_ntfy_or_a_command_with_links() {
        assert!(!channel(&json!({})));
        assert!(channel(&json!({ "join": { "key": "k" } })));
        assert!(channel(&json!({ "ntfy": "t" })));
        assert!(!channel(&json!({ "ntfy": "" })));
        assert!(!channel(&json!({ "command": "x" })));
        assert!(channel(&json!({ "command": "x", "commandLinks": "TRUE" })));
        assert!(!channel(&json!({ "command": "x", "commandLinks": 2 })));
    }

    #[test]
    fn live_alerts_are_off_only_when_set_false() {
        assert!(live_alerts_on(&json!({})));
        assert!(live_alerts_on(&json!({ "liveAlerts": null })));
        assert!(live_alerts_on(&json!({ "liveAlerts": "" })));
        assert!(!live_alerts_on(&json!({ "liveAlerts": false })));
        assert!(!live_alerts_on(&json!({ "liveAlerts": "False" })));
        assert!(!live_alerts_on(&json!({ "liveAlerts": 0 })));
        // a list, as both PowerShells take it: the items -eq $false, then
        // their truth
        for (v, on) in [
            (json!(["false"]), false),
            (json!([0]), true),
            (json!([false]), true),
            (json!([false, 0]), false),
            (json!([[false]]), true),
        ] {
            assert_eq!(live_alerts_on(&json!({ "liveAlerts": v })), on, "{v}");
        }
    }

    #[test]
    fn phone_events_filter_but_what_answers_something() {
        assert!(event_on(&json!({}), "done"));
        assert!(event_on(&json!({ "phoneEvents": null }), "done"));
        assert!(!event_on(&json!({ "phoneEvents": [] }), "done"));
        assert!(event_on(&json!({ "phoneEvents": "DONE" }), "done"));
        assert!(!event_on(
            &json!({ "phoneEvents": ["needs input"] }),
            "done"
        ));
        assert!(event_on(&json!({ "phoneEvents": [] }), "reply"));
    }

    #[test]
    fn away_takes_quiet_minutes_and_the_idle_clock() {
        let idle = |s: Option<f64>| move || s;
        assert_eq!(quiet_minutes(&json!({}), FL), Ok(5.0));
        assert_eq!(quiet_minutes(&json!({ "quietMinutes": null }), FL), Ok(0.0));
        assert!(quiet_minutes(&json!({ "quietMinutes": "abc" }), FL).is_err());
        assert_eq!(user_away(&json!({}), FL, &idle(Some(300.0))), Ok(true));
        assert_eq!(user_away(&json!({}), FL, &idle(Some(299.9))), Ok(false));
        assert_eq!(user_away(&json!({}), FL, &idle(None)), Ok(false));
        assert_eq!(
            user_away(&json!({ "quietMinutes": 0 }), FL, &idle(Some(1e9))),
            Ok(false)
        );
        assert_eq!(
            phone_away(
                &json!({ "phoneWhilePresent": 1, "quietMinutes": "x" }),
                FL,
                &idle(None)
            ),
            Ok(true)
        );
    }
}
