// What leaving the cut-off chats does, for the ask's Leave tooltip:
// [Format-ChatqAskLeaveTip](src/queue.ps1). The panel's chip and tray already
// say it from the same snapshot ask, so the console reuses that port
// (crate::model::ask_leave_tip) rather than a second copy that could drift;
// this kind pins it again from the console's own vector.

use serde_json::Value;

/// The Leave tooltip for the header's ask (count, restart).
pub fn leave_tip(ask: &Value) -> &'static str {
    crate::model::ask_leave_tip(ask)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use serde_json::{Value, json};

    #[test]
    fn every_leave_tip_case_says_what_powershell_said() {
        let n = testkit::check("leaveTip", |input: &Value| -> Value {
            json!(leave_tip(&input["ask"]))
        });
        assert!(n >= 13, "cases: {n}");
    }
}
