// The Mac twin of terminal.rs: the tab of Terminal or iTerm2 a chat runs in,
// found by its tty and brought to the front through AppleScript (mac/osa.rs).
// The first use has macOS ask whether the overlay may control that app; a no
// is logged, and the click then says the chat is open in a terminal, as
// before. Only an app the chat runs under is ever asked, so none is started.

use std::collections::HashMap;
use std::process::Command;

use chatq_core::live::procs;

use crate::termpick::{self, App};
use crate::{open, osa, selflog};

/// Both apps give a tab's tty as `/dev/ttys003`. A window with no tabs (the
/// settings) answers with an error, which `try` passes over.
const TERMINAL: &str = r#"on run argv
    set want to item 1 of argv
    tell application id "com.apple.Terminal"
        repeat with w in windows
            try
                repeat with t in tabs of w
                    if tty of t is want then
                        set selected of t to true
                        set miniaturized of w to false
                        set index of w to 1
                        activate
                        return "shown"
                    end if
                end repeat
            end try
        end repeat
    end tell
    return ""
end run"#;

const ITERM: &str = r#"on run argv
    set want to item 1 of argv
    tell application id "com.googlecode.iterm2"
        repeat with w in windows
            repeat with t in tabs of w
                repeat with s in sessions of t
                    if tty of s is want then
                        select s
                        select t
                        select w
                        activate
                        return "shown"
                    end if
                end repeat
            end repeat
        end repeat
    end tell
    return ""
end run"#;

/// The terminal tab of the first of `pids` that has one, in front. False
/// where none is found: another terminal, tmux, or macOS refused. Called off
/// the UI thread, as the user may be answering macOS's question.
pub fn show(pids: &[i32], _was_front: isize) -> bool {
    if open::nofront() {
        return false;
    }
    let table: HashMap<u32, (u32, String)> = procs::snapshot()
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.pid, (p.parent, p.name)))
        .collect();
    pids.iter()
        .filter_map(|&p| u32::try_from(p).ok())
        .any(|pid| shown(pid, &table))
}

fn shown(pid: u32, table: &HashMap<u32, (u32, String)>) -> bool {
    let Some(app) = termpick::app_of(pid, |at| table.get(&at).cloned()) else {
        return false;
    };
    let Some(tty) = tty_of(pid) else { return false };
    let script = match app {
        App::Terminal => TERMINAL,
        App::ITerm => ITERM,
    };
    let (ok, said) = match osa::run(script, &[&tty]) {
        Ok(Some(t)) if t == "shown" => (true, "in front".to_string()),
        Ok(_) => (false, "no tab of its tty".to_string()),
        // errAEEventNotPermitted
        Err(e) if e.contains("-1743") => (
            false,
            "macOS refused - System Settings, Privacy & Security, Automation allows it".to_string(),
        ),
        Err(e) => (false, e),
    };
    selflog::line(&format!(
        "open: its terminal ({app:?}) to the front: {said}"
    ));
    ok
}

/// `/dev/ttys003` for a process on that terminal; None for one on none,
/// which ps says as `??`.
fn tty_of(pid: u32) -> Option<String> {
    let out = Command::new("/bin/ps")
        .args(["-o", "tty=", "-p", &pid.to_string()])
        .output()
        .ok()?;
    let tty = String::from_utf8(out.stdout).ok()?;
    let tty = tty.trim();
    tty.starts_with("tty").then(|| format!("/dev/{tty}"))
}
