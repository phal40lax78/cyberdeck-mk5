//! The words for an open's end, by its exit code, said by the overlay's tray
//! and by chatqd's answer to the phone's open. Pure; pinned by
//! native/vectors/overlay-says.json.
//!
//! Codes 22 and 23 are the native chip's alone (a console of the overlay's
//! own), and so is 28 (the chat's terminal shown): the frozen vector has
//! none.

/// What the phone is told when the open could not be run, or ended with a
/// code that is none of an open's own.
pub const COULD_NOT_OPEN: &str = "could not open it - data/logs/watcher.log at the PC may say why";

/// The phone's answer for `open`, by the exit code of
/// `chatq-overlay.exe --open-chat` (None: not started, or not ended in
/// time): whether it opened, and the words ([open_balloon]'s). 1, 2, 64 and
/// 101 are the exe's alone and say it could not be opened.
pub fn open_answer(code: Option<i32>) -> (bool, String) {
    match code {
        None | Some(1 | 2 | 64 | 101) => (false, COULD_NOT_OPEN.into()),
        Some(c) => (
            matches!(c, 0 | 10 | 16 | 21 | 25 | 26),
            open_balloon(c).unwrap_or_else(|| "opened at the PC".into()),
        ),
    }
}

/// Whether `code` is one an open ends with itself, so its words are known;
/// any other, a crash's too, is worth a line in watcher.log.
pub fn is_open_end(code: i32) -> bool {
    matches!(code, 0 | 10 | 15 | 16 | 20..=23 | 25 | 26 | 28 | 30 | 40..=43 | 50)
}

/// What the tray says when an open ends, by its child's exit code; None for
/// 0, and for 28, whose terminal is in front of the user.
pub fn open_balloon(code: i32) -> Option<String> {
    let t = match code {
        0 | 28 => return None,
        15 => "A queued prompt is running in that chat - open it once it finishes.",
        16 => "A queued prompt is running in that chat - its live view opens in VS Code.",
        20 => "That chat is open in a terminal - not opened in VS Code as well.",
        21 => {
            "Claude Code does not list that chat, so its window offers to open it in a terminal instead of a tab."
        }
        22 => {
            "Claude Code does not list that chat, and no VS Code window took it, so it was opened in a console window instead (claude --resume)."
        }
        23 => {
            "Claude Code does not list that chat, and no VS Code window took it - and it could not be opened in a console either; see data/logs/watcher.log."
        }
        25 => "Shown in its window, which also has other folders open - bring it forward yourself.",
        26 => {
            "Claude Code does not list that chat, so its window offers to open it in a terminal - that window also has other folders open, so bring it forward yourself."
        }
        30 => "That chat has not started yet.",
        40 => {
            "Asked its window to show it, but VS Code's code command was not found, so the window was not brought forward."
        }
        41 => "code failed - see data/logs/watcher.log.",
        42 => {
            "Claude Code does not list that chat, so its window offers to open it in a terminal - but VS Code's code command was not found, so the window was not brought forward."
        }
        43 => {
            "Claude Code does not list that chat, so its window offers to open it in a terminal - but code failed, so the window was not brought forward; see data/logs/watcher.log."
        }
        10 => {
            "Asked its window to open it - the chat is at work, so VS Code may hold it until the turn ends."
        }
        50 => "Not opened - its id or its folder is not right any more.",
        c => {
            return Some(format!(
                "Not opened - the open ended with code {c}; see data/logs/watcher.log."
            ));
        }
    };
    Some(t.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_end_of_the_open_says_whether_it_opened() {
        let could_not = (false, COULD_NOT_OPEN.to_string());
        for code in [None, Some(1), Some(2), Some(64), Some(101)] {
            assert_eq!(open_answer(code), could_not, "{code:?}");
        }
        assert_eq!(open_answer(Some(0)), (true, "opened at the PC".into()));
        for code in [10, 16, 21, 25, 26] {
            let (ok, say) = open_answer(Some(code));
            assert_eq!((ok, Some(say)), (true, open_balloon(code)), "{code}");
        }
        for code in [15, 20, 30, 40, 41, 42, 43, 50, 3, -1] {
            let (ok, say) = open_answer(Some(code));
            assert_eq!((ok, Some(say)), (false, open_balloon(code)), "{code}");
        }
    }

    #[test]
    fn an_end_with_no_words_of_its_own_is_no_open_end() {
        for code in -2..=130 {
            let unknown = open_balloon(code).is_some_and(|t| t.contains("ended with code"));
            assert_eq!(is_open_end(code), !unknown, "{code}");
        }
    }
}
