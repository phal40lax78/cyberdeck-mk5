// What a click on a job's Remove does: `Get-ChatConsoleRemoveStep` of the WPF console
// ported, with `Get-ChatConsoleSince` for the ms between two
// mouse timestamps. The step is the console's whole "sure?" protocol: the Slint
// side hands it the ms since the ask and does what the word says, so the 0.4 s
// double-click guard and the stale ask live in one place. Timestamps are 32-bit
// tick counts that wrap every 49.7 days (and go negative after 24.9), which is
// why the difference is taken modulo 2^32 and not just subtracted.

/// How a click on Remove is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoveStep {
    Ask,
    Double,
    Stale,
    Remove,
}

impl RemoveStep {
    /// The word the PowerShell answers with.
    pub fn word(self) -> &'static str {
        match self {
            RemoveStep::Ask => "ask",
            RemoveStep::Double => "double",
            RemoveStep::Stale => "stale",
            RemoveStep::Remove => "remove",
        }
    }
}

/// How long "sure?" shows when the caller gives no -Keep.
pub const KEEP_MS: i64 = 5000;

/// ms from one tick count to a later one across the wrap.
pub fn since(from: i64, to: i64) -> i64 {
    let d = to - from;
    if d < 0 { d + 4_294_967_296 } else { d }
}

/// `since` is -1 for no ask; `keep` is how long "sure?" shows.
pub fn remove_step(since: i64, keep: i64) -> RemoveStep {
    if since < 0 {
        RemoveStep::Ask
    } else if since < 400 {
        RemoveStep::Double
    } else if since > keep + 2000 {
        RemoveStep::Stale
    } else {
        RemoveStep::Remove
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use serde_json::{Value, json};

    #[test]
    fn every_remove_step_case_says_what_powershell_said() {
        let n = testkit::check("removeStep", |input: &Value| -> Value {
            let int = |k: &str| input[k].as_i64().unwrap();
            if input["fn"] == "since" {
                return json!(since(int("from"), int("to")));
            }
            let keep = input.get("keep").map_or(KEEP_MS, |k| k.as_i64().unwrap());
            json!(remove_step(int("since"), keep).word())
        });
        assert!(n >= 26, "cases: {n}");
    }
}
