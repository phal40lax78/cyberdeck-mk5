//! The snapshot: ports the `$snap` object of
//! [Invoke-ChatOverlayCycle](src/overlay-data.ps1) (schema, version, pid,
//! at, header, counts, config, commands, rows, recent, recentMore, then the
//! headless host's ui and events), keys in PowerShell's order, not its save.

use crate::recent::row_value;
use crate::types::{RecentRow, Row};
use serde_json::{Map, Value, json};

/// What the snapshot is made of.
pub struct Parts<'a> {
    /// `$header`, its notes in
    pub header: &'a Row,
    /// `$counts`
    pub counts: &'a Value,
    /// `$Ctx.Config`
    pub config: &'a Value,
    pub rows: &'a [Row],
    pub recent: &'a [RecentRow],
    pub recent_more: &'a [RecentRow],
    /// the headless host's `ui`
    pub ui: &'a Value,
    /// `at`: epoch ms of the build
    pub at: i64,
}

/// The snapshot object, keys in PowerShell's order. `commands` and `events`
/// are always empty: the shadow takes no verb and has no news (both masked).
pub fn snapshot(p: &Parts) -> Value {
    let mut m = Map::new();
    m.insert("schema".into(), json!(1));
    m.insert("version".into(), json!(env!("CARGO_PKG_VERSION")));
    m.insert("pid".into(), json!(std::process::id()));
    m.insert("at".into(), json!(p.at));
    m.insert("header".into(), Value::Object(p.header.clone()));
    m.insert("counts".into(), p.counts.clone());
    m.insert("config".into(), p.config.clone());
    m.insert("commands".into(), json!([]));
    m.insert(
        "rows".into(),
        Value::Array(p.rows.iter().cloned().map(Value::Object).collect()),
    );
    m.insert(
        "recent".into(),
        Value::Array(p.recent.iter().map(row_value).collect()),
    );
    m.insert(
        "recentMore".into(),
        Value::Array(p.recent_more.iter().map(row_value).collect()),
    );
    m.insert("ui".into(), p.ui.clone());
    m.insert("events".into(), json!([]));
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_are_in_the_cycles_order() {
        let h = Row::new();
        let s = snapshot(&Parts {
            header: &h,
            counts: &json!({}),
            config: &Value::Null,
            rows: &[],
            recent: &[RecentRow::default()],
            recent_more: &[],
            ui: &json!({}),
            at: 5,
        });
        let keys: Vec<&str> = s.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "schema",
                "version",
                "pid",
                "at",
                "header",
                "counts",
                "config",
                "commands",
                "rows",
                "recent",
                "recentMore",
                "ui",
                "events"
            ]
        );
        assert_eq!(s["recent"][0]["kind"], "recent");
    }
}
