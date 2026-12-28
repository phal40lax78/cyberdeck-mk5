// The console header's line: `Get-ChatConsoleHeaderText` of the WPF console
// ported. Each provider's usage windows ("Claude 5h 42% · 7d 13%"), then what
// the queue holds ("1 queued, 2 running, 3 cut off"), the parts joined by
// the middle dot with four spaces either side.
//
// PowerShell's own ways are kept where they show: `@($x)` of a null is one
// null (a provider whose windows are null says " %" for it), an empty
// object is still a truth, `[int]` rounds half to even, and a number goes
// into the string as it reads (clock::text).

use crate::clock;
use crate::model::{DOT, get, n, s};
use serde_json::Value;

static NULL: Value = Value::Null;

/// `@($x)`: a list's items, any other value alone, none (or null) as the one
/// null a pipeline would carry.
fn items(v: Option<&Value>) -> Vec<&Value> {
    match v {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(x) => vec![x],
        None => vec![&NULL],
    }
}

/// The queue's counts as the window draws them, a mark each: queued, running,
/// cut off.
pub fn queue_counts(counts: &Value) -> [i32; 3] {
    ["queued", "running", "cutOff"].map(|key| n(counts, key) as i32)
}

/// The line for the snapshot's `header.usage` and `counts`.
pub fn header_text(usage: &Value, counts: &Value) -> String {
    let mut bits: Vec<String> = Vec::new();
    for u in items(Some(usage)) {
        if !clock::truthy(Some(u)) {
            continue;
        }
        let windows: Vec<String> = items(get(u, "windows"))
            .into_iter()
            .map(|w| format!("{} {}%", s(w, "label"), clock::text(get(w, "percent"))))
            .collect();
        bits.push(format!(
            "{} {}",
            s(u, "provider"),
            windows.join(&format!(" {DOT} "))
        ));
    }
    if clock::truthy(Some(counts)) {
        let mut q: Vec<String> = Vec::new();
        for (key, word) in [
            ("queued", "queued"),
            ("running", "running"),
            ("cutOff", "cut off"),
        ] {
            let c = n(counts, key);
            if c != 0 {
                q.push(format!("{c} {word}"));
            }
        }
        if !q.is_empty() {
            bits.push(q.join(", "));
        }
    }
    bits.join(&format!("    {DOT}    "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use serde_json::{Value, json};

    #[test]
    fn the_bottom_lines_counts_are_queued_running_and_cut_off() {
        let counts = json!({ "queued": 1, "running": 2, "cutOff": 3, "done": 9 });
        assert_eq!(queue_counts(&counts), [1, 2, 3]);
        assert_eq!(queue_counts(&Value::Null), [0, 0, 0]);
    }

    #[test]
    fn every_header_case_says_what_powershell_said() {
        let n = testkit::check("header", |input: &Value| -> Value {
            json!(header_text(&input["usage"], &input["counts"]))
        });
        assert!(n >= 30, "cases: {n}");
    }
}
