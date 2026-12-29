//! What the phone alert's footer (chatq-send) and the overlay's collector
//! both read of the usage, once: Claude's utilisation, the block of
//! `.claude.json` that caches it, and the walk back to a Codex rollout's
//! newest snapshot. Pinned by native/vectors/overlay-usage-parse.json and
//! -files.json through the collector, and by the footer's unit tests.

use crate::blockscan::{CODEX_LIMITS, object_at, ps_double, to_minute};
use crate::codexrpc::{self, Window};
use crate::json::{self, ieq, to_ps_string, truthy};
use crate::time::{Flavour, Instant, Zone, date_of_in};
use serde_json::Value;

/// One window as the readers make it: `Label`, `Percent`, `ResetsAt`,
/// `Severity`.
#[derive(Clone, Debug, PartialEq)]
pub struct UsageWindow {
    pub label: String,
    pub percent: f64,
    pub resets_at: Option<Instant>,
    pub severity: String,
}

/// `$obj.name`
fn prop<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    json::get(Some(v), name)
}

/// A resets_at to the nearest minute, in UTC.
pub fn reset_date(v: Option<&Value>, fl: Flavour, zone: Zone) -> Option<Instant> {
    date_of_in(v, fl, zone).map(to_minute)
}

/// The windows of a utilisation block: `limits[]` where there is one, else
/// the older `five_hour` and `seven_day`. Err where `[double]` of a percent
/// throws.
pub fn from_utilization(
    u: Option<&Value>,
    fl: Flavour,
    zone: Zone,
) -> Result<Vec<UsageWindow>, String> {
    let mut out = Vec::new();
    let Some(u) = u.filter(|u| truthy(Some(*u))) else {
        return Ok(out);
    };
    let limits = prop(u, "limits");
    if truthy(limits) {
        let list = match limits {
            Some(Value::Array(a)) => a.iter().collect(),
            Some(v) => vec![v],
            None => Vec::new(),
        };
        for l in list {
            if !truthy(Some(l)) {
                continue;
            }
            let p = ps_double(prop(l, "percent"))?;
            let scope = prop(l, "scope");
            let kind = to_ps_string(prop(l, "kind"));
            let label = if ieq(&kind, "session") || ieq(&kind, "five_hour") {
                "5h".to_string()
            } else if ["weekly_all", "seven_day", "weekly"]
                .iter()
                .any(|k| ieq(k, &kind))
            {
                "week".to_string()
            } else {
                // one model's weekly window - worth a line only once used
                let model = scope.and_then(|s| prop(s, "model"));
                let name = model.and_then(|m| prop(m, "display_name"));
                if truthy(scope) && p > 0.0 && truthy(model) && truthy(name) {
                    format!("{} week", to_ps_string(name))
                } else {
                    continue;
                }
            };
            let severity = prop(l, "severity").map_or_else(String::new, |s| to_ps_string(Some(s)));
            out.push(UsageWindow {
                label,
                percent: p,
                resets_at: reset_date(prop(l, "resets_at"), fl, zone),
                severity,
            });
        }
        return Ok(out);
    }
    for (name, label) in [("five_hour", "5h"), ("seven_day", "week")] {
        let Some(v) = prop(u, name).filter(|v| truthy(Some(*v))) else {
            continue;
        };
        let used = prop(v, "utilization");
        if used.is_none_or(Value::is_null) {
            continue;
        }
        out.push(UsageWindow {
            label: label.into(),
            percent: ps_double(used)?,
            resets_at: reset_date(prop(v, "resets_at"), fl, zone),
            severity: String::new(),
        });
    }
    Ok(out)
}

/// The `cachedUsageUtilization` block of a `.claude.json` already decoded,
/// parsed, or None. Only that block is lifted out: the rest of the file
/// holds the account.
pub fn utilization_block(text: &str) -> Option<Value> {
    text.find("\"cachedUsageUtilization\"")
        .and_then(|i| text[i..].find('{').map(|j| i + j))
        .and_then(|j| object_at(text, j))
        .and_then(|o| serde_json::from_str::<Value>(o).ok())
}

/// The windows of the newest `rate_limits` in `text` that parses and has
/// one, and where its match starts, for the caller to date it. Err where
/// reading the windows throws.
pub fn codex_snapshot(text: &str) -> Result<Option<(Vec<Window>, usize)>, String> {
    let ms: Vec<_> = CODEX_LIMITS.find_iter(text).collect();
    for m in ms.iter().rev() {
        let r = object_at(text, m.end() - 1).and_then(|o| serde_json::from_str::<Value>(o).ok());
        let Some(r) = r.filter(|r| !r.is_null()) else {
            continue;
        };
        let w = codexrpc::windows(&r)?;
        if !w.is_empty() {
            return Ok(Some((w, m.start())));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reply that quotes a rollout holds the words escaped: no snapshot,
    /// nor is a windowless one.
    #[test]
    fn a_codex_snapshot_is_never_a_replys_quoted_mention() {
        let good = r#"{"payload":{"rate_limits":{"primary":{"used_percent":7.0,"window_minutes":10080}}}}"#;
        let mention = r#"{"payload":{"text":"it reads \"rate_limits\":{\"primary\":{\"used_percent\":99}}"}}"#;
        let empty = r#"{"payload":{"rate_limits":{"primary":null,"secondary":null}}}"#;
        let none = format!("{mention}\n{empty}\n");
        assert!(codex_snapshot(&none).unwrap().is_none());
        let (windows, at) = codex_snapshot(&format!("{good}\n{none}")).unwrap().unwrap();
        assert_eq!(windows.len(), 1);
        assert!(at < good.len());
    }
}
