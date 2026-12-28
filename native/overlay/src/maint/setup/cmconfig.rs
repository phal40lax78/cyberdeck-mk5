// Chat Manager's own settings in an export and an import (docs/maintenance-spec.md
// 5.1.6, 5.2.3 step 10, step 2.5): `data/config.json`, of which only the
// [PORTABLE] keys travel.
//
// A key is portable when it is a preference: never a path, an id, a window
// position, a secret or a per-machine state. `join` and `reply` (the chat
// bridges' tokens and their targets), every `{value, protected}` object (a
// DPAPI blob, which opens only for this user on this PC), `overlay.stepPowerShell`
// (a path of this PC), and the overlay's `panel`, `panelChosen` and `host`
// (a window's place and a host's state) are not, and are not in the list.
// The list is fixed here, from the readers of
// [config](chatq_core::config) and the collector's overlay config; spec 14
// has it.

use serde_json::{Map, Value};

/// The keys that travel, as dotted paths (one level below a table at most).
pub const PORTABLE: &[&str] = &[
    "autoContinue",
    "autoContinueCrash",
    "handover",
    "liveIdle",
    "phoneWhilePresent",
    "quietHours",
    "quietMinutes",
    "repingMinutes",
    "usage.soonMinutes",
    "usage.reserve",
    "usage.checkpoint",
    "permit.on",
    "permit.chats",
    "permit.waitMinutes",
    "permit.tools",
    "permit.maxPerRun",
    "ask.on",
    "ask.waitMinutes",
    "ask.maxOpen",
    "overlay.width",
    "overlay.maxRows",
    "overlay.opacity",
    "overlay.hudSize",
    "overlay.characterSize",
    "overlay.animations",
    "overlay.panelLines",
    "overlay.theme",
    "overlay.prompts",
    "overlay.chipDelayMs",
    "overlay.hotkey",
    "overlay.consoleHotkey",
    "overlay.nextHotkey",
    "overlay.autoStart",
    "overlay.liveUsage",
    "overlay.usageSeconds",
    "overlay.usageView",
    "overlay.copilotUsage",
    "overlay.codexUsage",
    "overlay.antigravityUsage",
    "overlay.cutOff",
    "overlay.recent",
    "overlay.autoContinue",
    "overlay.autoContinueCrash",
    "overlay.askAutoSeconds",
    "overlay.memoryWarn",
    "overlay.leakGB",
    "overlay.restartMB",
];

/// What an export leaves out of the file whole, named for the plan's
/// `stripped`.
const NEVER: &[&str] = &["join", "reply", "device", "overlay.stepPowerShell"];

/// The value at a dotted path.
pub fn get<'a>(cfg: &'a Value, key: &str) -> Option<&'a Value> {
    key.split('.').try_fold(cfg, |v, k| v.get(k))
}

/// `v` put at the dotted path, the tables on the way made.
pub fn set(cfg: &mut Value, key: &str, v: Value) {
    if !cfg.is_object() {
        *cfg = Value::Object(Map::new());
    }
    let mut at = cfg;
    let mut parts = key.split('.').peekable();
    while let Some(k) = parts.next() {
        let Some(o) = at.as_object_mut() else { return };
        if parts.peek().is_none() {
            o.insert(k.to_string(), v);
            return;
        }
        at = o
            .entry(k.to_string())
            .and_modify(|e| {
                if !e.is_object() {
                    *e = Value::Object(Map::new());
                }
            })
            .or_insert_with(|| Value::Object(Map::new()));
    }
}

/// Whether a `{value, protected}` object sits anywhere in `v`.
fn holds_protected(v: &Value) -> bool {
    match v {
        Value::Object(m) => {
            (m.contains_key("value") && m.contains_key("protected"))
                || m.values().any(holds_protected)
        }
        Value::Array(a) => a.iter().any(holds_protected),
        _ => false,
    }
}

/// The export's `chat-manager/config.json`: only the portable keys of
/// `config`, as the object they came in. `taken_out` names what was left out
/// whole (for the manifest's `stripped`). None when no portable key is set.
pub fn export(config: &Value) -> (Option<Value>, Vec<String>) {
    let mut taken_out: Vec<String> = NEVER
        .iter()
        .filter(|k| get(config, k).is_some())
        .map(|k| k.to_string())
        .collect();
    let mut out = Value::Object(Map::new());
    let mut any = false;
    for key in PORTABLE {
        let Some(v) = get(config, key) else { continue };
        if holds_protected(v) {
            taken_out.push((*key).to_string());
            continue;
        }
        set(&mut out, key, v.clone());
        any = true;
    }
    (any.then_some(out), taken_out)
}

/// One portable key of an exported config, against this PC's.
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub key: String,
    /// this PC's value, None when it has not set the key
    pub here: Option<Value>,
    pub zip: Value,
}

impl Key {
    /// A key this PC has not set is ticked; one it has set to another value
    /// is not, so this PC's value wins unless the user ticks it.
    pub fn pick(&self) -> bool {
        self.here.is_none()
    }
}

/// The portable keys of `zip` that are not already this PC's value.
pub fn diff(here: &Value, zip: &Value) -> Vec<Key> {
    PORTABLE
        .iter()
        .filter_map(|key| {
            let z = get(zip, key)?;
            let h = get(here, key);
            (h != Some(z)).then(|| Key {
                key: (*key).to_string(),
                here: h.cloned(),
                zip: z.clone(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn export_config_takes_only_portable_keys() {
        let cfg = json!({
            "join": {"token": {"value": "AAA", "protected": true}},
            "reply": {"to": "x"},
            "device": {"on": true, "key": {"value": "ab", "protected": true}},
            "quietMinutes": 10,
            "folder": "D:/x",
            "usage": {"soonMinutes": 30, "lastFetch": 5},
            "overlay": {"theme": "dark", "stepPowerShell": "C:/p/pwsh.exe", "panel": {"x": 1}, "host": {"pid": 4}, "hudSize": 120}
        });
        let (out, taken) = export(&cfg);
        assert_eq!(
            out.unwrap(),
            json!({"quietMinutes": 10, "usage": {"soonMinutes": 30}, "overlay": {"hudSize": 120, "theme": "dark"}})
        );
        assert_eq!(taken, ["join", "reply", "device", "overlay.stepPowerShell"]);
        // nothing portable: no file
        assert!(export(&json!({"join": {}})).0.is_none());
    }

    #[test]
    fn a_protected_object_inside_a_portable_key_is_left_out_whole() {
        let cfg = json!({"permit": {"tools": {"value": "x", "protected": true}, "on": true}});
        let (out, taken) = export(&cfg);
        assert_eq!(out.unwrap(), json!({"permit": {"on": true}}));
        assert_eq!(taken, ["permit.tools"]);
    }

    #[test]
    fn the_own_chats_switch_travels() {
        let (out, _) = export(&json!({"permit": {"chats": true}}));
        assert_eq!(out.unwrap(), json!({"permit": {"chats": true}}));
    }

    #[test]
    fn diff_ticks_the_unset_and_leaves_the_set_unticked() {
        let here = json!({"overlay": {"theme": "dark"}, "quietMinutes": 5});
        let zip = json!({"overlay": {"theme": "light", "hudSize": 100}, "quietMinutes": 5});
        let d = diff(&here, &zip);
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].key, "overlay.hudSize");
        assert!(d[0].pick() && d[0].here.is_none());
        assert_eq!(d[1].key, "overlay.theme");
        assert!(!d[1].pick());
        assert_eq!(d[1].here, Some(json!("dark")));
        assert_eq!(d[1].zip, json!("light"));
    }

    #[test]
    fn set_makes_the_tables_on_the_way() {
        let mut c = json!({"overlay": 3});
        set(&mut c, "overlay.theme", json!("x"));
        set(&mut c, "usage.reserve", json!(1));
        assert_eq!(
            c,
            json!({"overlay": {"theme": "x"}, "usage": {"reserve": 1}})
        );
    }
}
