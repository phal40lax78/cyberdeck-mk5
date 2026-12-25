// What the reset ask is about and how many chats it holds:
// [Format-ChatqAskHead](src/queue.ps1) and [Format-ChatqAskCount](src/queue.ps1)
// ported. The panel and the tray already say both from the same snapshot ask
// (crate::model::ask_head, ask_count), so the console reuses those ports and
// pins them again from its own vector instead of keeping a second copy. The
// clock time's day and weekday come from `wall`, the caller's zone.

use crate::clock::Wall;
use serde_json::Value;

/// The header's words for the ask, then the count after it.
pub fn ask_words(ask: &Value, now_ms: i64, wall: Wall) -> (String, String) {
    (
        crate::model::ask_head(ask, now_ms, wall),
        crate::model::ask_count(ask),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use chrono::{DateTime, NaiveDateTime, Utc};
    use serde_json::{Value, json};

    // The vector is written in UTC (Use-NvTimeZone 'UTC'): a zone's rules are
    // overlay-clock's to prove.
    fn utc(ms: i64) -> NaiveDateTime {
        DateTime::<Utc>::from_timestamp_millis(ms)
            .unwrap()
            .naive_utc()
    }

    #[test]
    fn every_ask_head_case_says_what_powershell_said() {
        let n = testkit::check("askHead", |input: &Value| -> Value {
            let (head, count) = ask_words(&input["ask"], input["now"].as_i64().unwrap(), &utc);
            json!({ "head": head, "count": count })
        });
        assert!(n >= 25, "cases: {n}");
    }
}
