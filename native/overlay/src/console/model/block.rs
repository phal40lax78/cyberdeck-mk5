// The provider's limit the preview says, read from what the collector
// already holds: the WPF console's `Get-ChatConsoleBlockFrom` ported (the pure
// half of Get-ChatConsoleBlock). In the order the PowerShell looks: the
// watcher's blocks while jobs wait, then a usage window marked limited whose
// reset is ahead, then - for Claude only, one account being one limit - the
// latest reset among the chats the limit cut off. Nothing is read here; the
// answer is the preview's `Block`.
//
// The watcher's blocks are a hashtable whose keys come in no fixed order, so
// where two keys match the provider and both hold an until, PowerShell's pick
// is not defined and neither is this one's (no vector case has them). Its
// `-like "$p|*"` is a wildcard match; here it is a prefix, which is the same
// for the providers there are (claude, codex, antigravity).

use super::preview::Block;
use crate::clock::{self, Wall};
use crate::model::{eq, get, s, t};
use serde_json::Value;

/// `@($x)`: a list's items, any other value alone, none as nothing.
fn items(v: Option<&Value>) -> Vec<&Value> {
    match v {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(Value::Null) | None => Vec::new(),
        Some(x) => vec![x],
    }
}

/// `blocks`: the watcher's `{ key: { until, type, source } }`, until in epoch
/// ms; `usage` the snapshot's `header.usage`; `cut_off` the collector's
/// cut-off chats `{ why, resetsAt }`. `now_ms` and `wall` read the instants
/// in the zone the words are said in.
pub fn limit_block(
    blocks: &Value,
    usage: &Value,
    cut_off: &Value,
    provider: &str,
    now_ms: i64,
    wall: Wall,
) -> Option<Block> {
    let p = if provider.is_empty() {
        "claude"
    } else {
        provider
    };
    let now = wall(now_ms);
    if let Some(map) = blocks.as_object() {
        let like = format!("{}|", p.to_lowercase());
        for (k, b) in map {
            let named = eq(k, p) || k.to_lowercase().starts_with(&like);
            if let (true, Some(until)) = (named, clock::ms_of(get(b, "until"))) {
                return Some(Block {
                    kind: Some(s(b, "type")),
                    until: Some(wall(until)),
                    // for a refused login, the CLI's own words
                    why: Some(s(b, "source")),
                });
            }
        }
    }
    let name = if eq(p, "codex") {
        "Codex"
    } else if eq(p, "antigravity") {
        "Antigravity"
    } else if eq(p, "copilotcli") {
        // it has no gauge: never Claude's limit
        "Copilot CLI"
    } else {
        "Claude"
    };
    let first = items(Some(usage))
        .into_iter()
        .find(|u| clock::truthy(Some(u)) && eq(&s(u, "provider"), name));
    for w in first.map_or_else(Vec::new, |u| items(get(u, "windows"))) {
        if !clock::truthy(Some(w)) || !t(w, "limited") || !t(w, "resetsAt") {
            continue;
        }
        let until = wall(clock::ms_of(get(w, "resetsAt")).unwrap_or(0));
        if until > now {
            return Some(Block {
                kind: Some(s(w, "label")),
                until: Some(until),
                why: None,
            });
        }
    }
    if p.eq_ignore_ascii_case("claude") {
        // one account, one limit: the chats it stopped wait for its latest reset
        let latest = items(Some(cut_off))
            .into_iter()
            .filter(|c| clock::truthy(Some(c)) && eq(&s(c, "why"), "limit"))
            .filter_map(|c| clock::ms_of(get(c, "resetsAt")))
            .filter(|&ms| wall(ms) > now)
            .max();
        if let Some(ms) = latest {
            return Some(Block {
                kind: Some("limit".to_string()),
                until: Some(wall(ms)),
                why: None,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use chrono::{DateTime, NaiveDateTime, Utc};
    use serde_json::{Value, json};

    // The vector is written in UTC (Use-NvTimeZone 'UTC').
    fn utc(ms: i64) -> NaiveDateTime {
        DateTime::<Utc>::from_timestamp_millis(ms)
            .unwrap()
            .naive_utc()
    }

    #[test]
    fn every_block_case_says_what_powershell_said() {
        let n = testkit::check("block", |input: &Value| -> Value {
            let provider = input["provider"].as_str().unwrap_or("");
            let got = limit_block(
                &input["blocks"],
                &input["usage"],
                &input["cutOff"],
                provider,
                input["now"].as_i64().unwrap(),
                &utc,
            );
            match got {
                None => Value::Null,
                Some(b) => {
                    let mut o = json!({
                        "until": b.until.unwrap().format("%Y-%m-%dT%H:%M:%S%.3f").to_string(),
                        "type": b.kind.unwrap_or_default(),
                    });
                    if let Some(why) = b.why {
                        o["why"] = json!(why);
                    }
                    o
                }
            }
        });
        assert!(n >= 50, "cases: {n}");
    }
}
