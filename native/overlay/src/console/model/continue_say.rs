// What a Continue said it did, in the console and for the reset ask:
// [Format-ChatqContinueSay](src/commands.ps1) ported. How many it queued,
// that they go ahead of the prompts waiting and one at a time (the watcher
// runs one job, then the next; up to N at once, one per chat, when the
// watcher has N slots), and how many already had one. A restart's chats have
// no limit to wait for, so their words leave that part out.

// The words are the host's too, which says them to the console as a `say`
// line after its Continue: one source, in the collector's words. Nothing in
// the console calls it before the wire reads `say` (like the model's other
// files, it is reached by its vector test until then), so an unused import
// is expected here.
#[allow(unused_imports)]
pub use chatq_overlay_collect::words::continue_say;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use serde_json::{Value, json};

    #[test]
    fn every_continue_say_case_says_what_powershell_said() {
        let n = testkit::check("continueSay", |input: &Value| -> Value {
            json!(continue_say(
                input["queued"].as_i64().unwrap(),
                input["had"].as_i64().unwrap(),
                input["restart"].as_bool().unwrap(),
                input["slots"].as_u64().map_or(1, |n| n as u32)
            ))
        });
        assert!(n >= 41, "cases: {n}");
    }
}
