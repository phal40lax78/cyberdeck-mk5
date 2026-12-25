// The watcher line's word: `Get-ChatConsoleWatchWord` of the WPF console
// ported. Update-ChatConsoleWatcher gathers three truths (a start was asked
// for, a watcher holds the lock, jobs are queued) and this says which word
// they make; the first that holds speaks, so a start asked for outranks a
// watcher already up.

/// The word under the queue: what the watcher is doing about the jobs.
pub fn watch_word(requesting: bool, watcher: bool, queued: bool) -> &'static str {
    if requesting {
        "starting the watcher..."
    } else if watcher {
        "watcher running"
    } else if queued {
        "watcher stopped - jobs wait"
    } else {
        "watcher idle"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use serde_json::{Value, json};

    #[test]
    fn every_watcher_case_says_what_powershell_said() {
        let n = testkit::check("watcher", |input: &Value| -> Value {
            let b = |k: &str| input[k].as_bool().unwrap();
            json!(watch_word(b("requesting"), b("watcher"), b("queued")))
        });
        assert!(n >= 8, "cases: {n}");
    }
}
