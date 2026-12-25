// What Continue queues, for the console's Continue and Continue all tooltips:
// [Format-ChatqContinueTip](src/queue.ps1) ported. The words say what the
// click will really send, so a chat a VS Code restart cut off is told apart
// from one the limit did: it gets a prompt that first says what the restart
// ended (Get-ChatqRestartPrompt), not Claude Code's own continue line alone.

/// $script:ChatqContinueText.
const CONTINUE_TEXT: &str = "Continue from where you left off.";

/// `count` chats, `restart` of them cut off by a restart.
pub fn continue_tip(count: i64, restart: i64) -> String {
    if restart <= 0 {
        let who = if count == 1 {
            "this chat"
        } else {
            "each of them"
        };
        return format!("Queue \"{CONTINUE_TEXT}\" for {who}");
    }
    let say =
        format!("a prompt that says what the VS Code restart ended, then \"{CONTINUE_TEXT}\"");
    if count == 1 {
        return format!("Queue {say}, for this chat");
    }
    if restart >= count {
        return format!("Queue, for each of them, {say}");
    }
    format!(
        "Queue \"{CONTINUE_TEXT}\" for each of them - for those a VS Code restart cut off, {say}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::testkit;
    use serde_json::{Value, json};

    #[test]
    fn every_continue_tip_case_says_what_powershell_said() {
        let n = testkit::check("continueTip", |input: &Value| -> Value {
            json!(continue_tip(
                input["count"].as_i64().unwrap(),
                input["restart"].as_i64().unwrap()
            ))
        });
        assert!(n >= 14, "cases: {n}");
    }
}
