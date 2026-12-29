//! The phone's gates on config.json, as the live alerts ask them:
//! whether there is a channel, live alerts are on, an event is wanted, the
//! quiet minutes, away from the PC and the pass's config.json.
//! Nothing here sends, and no value of the config is logged.
//!
//! The 10 s the config stands are on the monotonic clock, where
//! PowerShell's are on the wall clock (`[Math]::Abs($Now - $pc.At)`): a
//! clock set back does not hold the config for as long as it went back. A
//! deliberate difference (SPEC 3.10).

use crate::config::ps_double;
use chatq_core::fsx::read_json;
use chatq_core::json::{get, to_ps_string, truthy};
pub use chatq_core::phonesetup::{channel, live_alerts_on, while_present};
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
    /// The live alerts' config cache: the parse, looked at every 10 s at most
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

/// config.json, `{}` where it reads as nothing.
pub fn config(path: &Path, fl: Flavour) -> Value {
    read_json(path, fl)
        .filter(|v| truthy(Some(v)))
        .unwrap_or_else(|| json!({}))
}

/// Whether an event is wanted on the phone, chatq-core's.
pub use chatq_core::gates::phone_event as event_on;

/// The quiet minutes: `[double]` of quietMinutes, 5 when unset; Err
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

/// Away from the PC: idle for quietMinutes, known; 0 minutes or an idle
/// clock that cannot be read is never away. `idle` is the PC's idle seconds.
pub fn user_away(cfg: &Value, fl: Flavour, idle: &dyn Fn() -> Option<f64>) -> Result<bool, String> {
    let m = quiet_minutes(cfg, fl)?;
    if m <= 0.0 {
        return Ok(false);
    }
    Ok(idle().is_some_and(|s| s >= m * 60.0))
}

/// Away for the phone: away, or phoneWhilePresent on.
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
        let push = |on: bool| {
            json!({ "push": { "on": on, "key": { "value": "k" },
                "subs": [{ "endpoint": "https://fcm.googleapis.com/fcm/send/x" }] } })
        };
        assert!(channel(&push(true)) && !channel(&push(false)));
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

    /// phoneWhilePresent opens the phone's gate at the PC, never the one a
    /// window's reload and a run's end wait on.
    #[test]
    fn phone_while_present_sends_at_the_pc_but_nobody_is_away() {
        let cfg = json!({ "quietMinutes": 1, "phoneWhilePresent": true });
        let at_the_pc = || Some(30.0);
        assert_eq!(user_away(&cfg, FL, &at_the_pc), Ok(false));
        assert_eq!(phone_away(&cfg, FL, &at_the_pc), Ok(true));
        let off = json!({ "quietMinutes": 1 });
        assert_eq!(phone_away(&off, FL, &at_the_pc), Ok(false));
    }
}
