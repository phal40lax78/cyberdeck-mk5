// The console's tooltips (K54): the words WPF's `-Tip` and `ToolTip` give each
// element, held in one place so a test can name each by its id and hold it to
// the text of the WPF console. Slint's own `Tooltip` shows them on hover
// (docs/console-slint-spec.md 6.1: the panel's tooltip.rs `Tip` is not
// needed here); the window's `Tips` global holds the ones that belong to a
// control of the window, and a line's own - Continue, Leave them, Open,
// a queue row's bin - come with the line (chats.rs, queue.rs,
// details.rs), because they say what that line would do.
//
// Not here: the choices' of the new chat's form (compose.rs `WHEN_TIPS`,
// which come with the choice) and a recent folder's (its path).

use slint::ComponentHandle;

use super::view::{ConsoleWindow, Tips};

/// the search box's: what a click on a find does is this console's own
pub const SEARCH: &str =
    "Search all chats: every word, in the title or the project. A chat clicked opens its card.";
/// the prompt's: the form's is a new chat's alone
pub const PROMPT: &str = "The new chat's first message. Ctrl+Enter sends; paste files or a screenshot to send them with it";
/// the folder box's `-Tip`
pub const FOLDER: &str = "The folder the new chat works in - or drop a folder here";
/// Send's `-Tip`
pub const SEND: &str = "Ctrl+Enter";
/// the + of a project's heading, and the two its menu has (the task's is the
/// panel's own); on the panel the same + opens a chat in VS Code
pub const PLUS: &str = "Queue a new chat or a VS Code task in this project";
pub const NEWIN: &str = "Queue a prompt into a new Claude chat";
/// the task's, where no window is on the folder
pub const NOTASK: &str = "No VS Code window is open on this folder";
/// the box's bin over a run; [REMOVE] over any other job
pub const CANCEL: &str = "Stop the run - it is marked failed";
/// the box's paper plane: over a waiting job, over any other
pub const PLANE_NOW: &str =
    "Send it now: to the front of the queue, in the words that stand here (Ctrl+Enter)";
pub const PLANE_WRITE: &str = "Send this to the chat (Ctrl+Enter)";
/// the box's pencil
pub const PENCIL: &str = "Save the change - it keeps its place in the queue";
/// Browse's `-Tip`
pub const BROWSE: &str = "Pick the folder the new chat works in";
/// the Name box's `-Tip`
pub const NAME: &str = "What the chat list calls it - the prompt's first line if left empty";
/// the When field's `-Tip`: In's (At is gone, D27)
pub const WHENBOX: &str = "how long from now: 90m, 2h, 1d";
/// the box's text over a waiting job
/// (`Show-ChatConsoleDetails`'s `-Tip`), and over any other
pub const EDIT: &str = "Edits count until it sends";
pub const EDIT_WRITE: &str = "Write to this chat";

/// the bin of a queue row, which comes with the row (queue.rs)
pub const REMOVE: &str = "Drop this queued job - its prompt and its files. The chat itself stays.";

/// a permission request's two buttons (details.rs)
pub const ALLOW: &str = "Let the run make this one call, as it stands below";
pub const DENY: &str = "Refuse this call - the run goes on without it";
/// The same two over a chat the user runs.
pub const ALLOW_LIVE: &str = "Let the chat make this one call, as it stands below";
pub const DENY_LIVE: &str = "Refuse this call - the chat goes on without it";

/// a staged file's x (`Update-ChatConsoleFiles`'s `-Tip`),
/// which comes with the chip (stage.rs) as a recent folder's path does
pub const UNSTAGE: &str = "Leave this file out";

/// A chat line's Open and Watch: the words
/// `Get-ChatOverlayChipActions` gives the same
/// buttons on the panel, which the console's rows use as well.
pub const OPEN: &str =
    "Open this chat as a tab in its VS Code window - or bring forward the tab already showing it.";
pub const WATCH: &str =
    "A queued prompt is running in this chat - watch it live in its VS Code window.";
/// A Codex chat's row, from its ended job's watch tab (model::row_watch_job).
pub const WATCH_ENDED: &str =
    "Bring forward the watch tab of this chat's last job in its VS Code window.";

/// Every tip of the window's own by its id, in the order the `Tips` global
/// holds them: what `text tips` lists.
pub const TABLE: &[(&str, &str)] = &[
    ("search", SEARCH),
    ("prompt", PROMPT),
    ("folder", FOLDER),
    ("send", SEND),
    ("browse", BROWSE),
    ("name", NAME),
    ("whenbox", WHENBOX),
    ("edit", EDIT),
    ("queuetask", crate::model::TASK_QUEUE_TIP),
];

/// The window's tips set, once, before it is shown.
pub fn apply(ui: &ConsoleWindow) {
    let t = ui.global::<Tips>();
    t.set_search(SEARCH.into());
    t.set_prompt(PROMPT.into());
    t.set_folder(FOLDER.into());
    t.set_send(SEND.into());
    t.set_plus(PLUS.into());
    t.set_newin(NEWIN.into());
    t.set_notask(NOTASK.into());
    t.set_plane_now(PLANE_NOW.into());
    t.set_plane_write(PLANE_WRITE.into());
    t.set_pencil(PENCIL.into());
    t.set_edit_write(EDIT_WRITE.into());
    t.set_browse(BROWSE.into());
    t.set_name(NAME.into());
    t.set_whenbox(WHENBOX.into());
    t.set_edit(EDIT.into());
    t.set_queuetask(crate::model::TASK_QUEUE_TIP.into());
}

/// What the window holds for tip `id`, as Slint has it: what a hover would
/// show. None for an id it has not.
pub fn held(ui: &ConsoleWindow, id: &str) -> Option<String> {
    let t = ui.global::<Tips>();
    Some(
        match id {
            "search" => t.get_search(),
            "prompt" => t.get_prompt(),
            "folder" => t.get_folder(),
            "send" => t.get_send(),
            "browse" => t.get_browse(),
            "name" => t.get_name(),
            "whenbox" => t.get_whenbox(),
            "edit" => t.get_edit(),
            "queuetask" => t.get_queuetask(),
            _ => return None,
        }
        .to_string(),
    )
}

/// Don't continue's tip (`New-ChatConsoleChatItem`): what
/// the auto-continue says it will do (`long`), and why it is not sent: after
/// a 529 there is no reset to wait for.
pub fn dont_continue(long: &str, overloaded: bool) -> String {
    if overloaded {
        format!(
            "{long}. Don't send \"continue\" to this chat for this 529; the next time it is cut off, it is continued again."
        )
    } else {
        format!(
            "{long}. Don't send \"continue\" to this chat after this reset; the next time the limit cuts it off, it is continued again."
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::chip_actions;
    use serde_json::json;

    /// Each tip by its id: one added, dropped or worded anew is seen here.
    #[test]
    fn each_tip_id_has_its_text() {
        let want = [
            (
                "search",
                "Search all chats: every word, in the title or the project. A chat clicked opens its card.",
            ),
            (
                "prompt",
                "The new chat's first message. Ctrl+Enter sends; paste files or a screenshot to send them with it",
            ),
            (
                "folder",
                "The folder the new chat works in - or drop a folder here",
            ),
            ("send", "Ctrl+Enter"),
            ("browse", "Pick the folder the new chat works in"),
            (
                "name",
                "What the chat list calls it - the prompt's first line if left empty",
            ),
            ("whenbox", "how long from now: 90m, 2h, 1d"),
            ("edit", "Edits count until it sends"),
            (
                "queuetask",
                "Bring the VS Code window to the front with its list of tasks, to pick what runs next.",
            ),
        ];
        assert_eq!(TABLE.len(), want.len());
        // no header, so no tip for what it had; and no theme chips: the
        // console follows the panel's theme
        for gone in ["max", "theme", "drag", "back", "opacity", "settings"] {
            assert!(TABLE.iter().all(|(i, _)| *i != gone), "tip {gone}");
        }
        for (id, text) in want {
            let got = TABLE.iter().find(|(i, _)| *i == id).map(|(_, t)| *t);
            assert_eq!(got, Some(text), "tip {id}");
        }
    }

    /// The x of a staged file says what the WPF chip's does.
    #[test]
    fn a_staged_files_x_says_leave_it_out() {
        assert_eq!(UNSTAGE, "Leave this file out");
    }

    #[test]
    fn the_windows_global_holds_each_tip_of_the_table() {
        let ui = crate::scene::golden::component(|| ConsoleWindow::new().unwrap()).0;
        apply(&ui);
        for (id, text) in TABLE {
            assert_eq!(held(&ui, id).as_deref(), Some(*text), "tip {id}");
        }
        assert_eq!(held(&ui, "no-such"), None);
    }

    /// Open and Watch are the panel's, word for word: one source in
    /// the panel's model says them, and a change there shows here.
    #[test]
    fn a_lines_open_and_watch_are_the_panels_words() {
        let tip = |row: serde_json::Value, id: &str| {
            chip_actions(&row)
                .into_iter()
                .find(|a| a.id == id)
                .map(|a| a.tip)
        };
        let idle = json!({ "kind": "session", "status": "idle", "chat": "vscode",
            "where": "vscode", "provider": "claude", "cwd": "C:/work",
            "sessionId": "11111111-2222-3333-4444-555555555555" });
        let running = json!({ "kind": "session", "status": "idle", "chat": "vscode",
            "where": "vscode", "provider": "claude", "cwd": "C:/work",
            "sessionId": "11111111-2222-3333-4444-555555555555",
            "job": { "state": "running" } });
        assert_eq!(tip(idle, "open").as_deref(), Some(OPEN));
        assert_eq!(tip(running, "open").as_deref(), Some(WATCH));
    }

    #[test]
    fn dont_continue_tells_a_529_from_a_limit() {
        assert!(dont_continue("resets 14:30", false).contains("after this reset"));
        assert!(dont_continue("Claude is back", true).contains("for this 529"));
        assert!(dont_continue("x", true).starts_with("x. Don't send \"continue\""));
    }
}
