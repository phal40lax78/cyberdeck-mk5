//! `phone-setup`, what
//! `chatnotify -Setup` does: the Settings window's Phone alerts pages in a
//! process of its own. `opening`, `starting`, `already` or `failed` with why.

use super::Args;
use serde_json::{Value, json};

/// Where the same settings are, said with each failure that has no other way on.
const SWITCHES: &str = "chatnotify -? lists the same settings as switches";

/// The setup window's arguments.
#[cfg(windows)]
fn window_args(root: &str) -> [String; 4] {
    ["--settings", "phone", "--root", root].map(String::from)
}

#[cfg(not(windows))]
pub(super) fn run(_: &Args) -> Result<Value, String> {
    Ok(
        json!({ "result": "failed", "why": format!("the setup dialog is Windows-only - {SWITCHES}") }),
    )
}

/// What a window that ended before it was up says by its exit code.
#[cfg(windows)]
fn ended(code: i32) -> Value {
    let why = match code {
        // it handed the ask to a window still starting
        0 => return json!({ "result": "already" }),
        69 => format!(
            "phone setup did not open: it could not make its window (exit 69) - data/logs/setup.log says why; {SWITCHES}"
        ),
        n => format!(
            "phone setup did not open - its process ended (exit {n}) - data/logs/setup.log may say why"
        ),
    };
    json!({ "result": "failed", "why": why })
}

#[cfg(windows)]
pub(super) fn run(a: &Args) -> Result<Value, String> {
    use chatq_core::fsx;
    use chatq_overlay_collect::host::launch;
    use chatq_overlay_collect::paths::OverlayPaths;
    use chatq_overlay_collect::sys::spawn;
    use std::time::{Duration, Instant};

    let paths = a.paths();
    let failed = |why: String| Ok(json!({ "result": "failed", "why": why }));
    let lock = std::path::Path::new(&paths.data)
        .join("setup")
        .join("window.up");
    let held = fsx::lock_held(&lock);
    let Some(exe) = launch::wanted(&OverlayPaths::from_data(&paths.data)) else {
        return failed(format!(
            "phone setup did not open: chatq-overlay.exe is missing - {SWITCHES}"
        ));
    };
    let exe = exe.to_string_lossy().into_owned();
    let args = window_args(&paths.root);
    if let Some(r) = super::test_spawn(&paths, &exe, &args) {
        return match r {
            Ok(()) => Ok(json!({ "result": if held { "already" } else { "starting" } })),
            Err(e) => failed(format!("cannot open phone setup: {e} - {SWITCHES}")),
        };
    }
    let home = chatq_overlay_collect::paths::user_home();
    // not hidden: a GUI exe's first ShowWindow honours SW_HIDE
    let child = match spawn::launch_shown(&exe, &args, &home.to_string_lossy()) {
        Ok(child) => child,
        Err(e) => return failed(format!("cannot open phone setup: {e} - {SWITCHES}")),
    };
    if held {
        return Ok(json!({ "result": "already" }));
    }
    let until = Instant::now() + Duration::from_secs(6);
    while Instant::now() < until {
        if fsx::lock_held(&lock) {
            return Ok(json!({ "result": "opening" }));
        }
        if let Some(code) = child.code() {
            return Ok(ended(code));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(json!({ "result": "starting" }))
}

#[cfg(all(test, windows))]
mod tests {
    use chatq_overlay_collect::sys::spawn::command_line;

    #[test]
    fn a_window_that_cannot_be_made_names_the_switches() {
        let why = super::ended(69)["why"].to_string();
        assert!(why.contains("chatnotify -? lists"), "{why}");
        assert_eq!(super::ended(0)["result"], "already");
    }

    #[test]
    fn a_window_that_ended_some_other_way_says_its_exit_code() {
        let v = super::ended(3);
        assert_eq!(v["result"], "failed");
        assert_eq!(
            v["why"],
            "phone setup did not open - its process ended (exit 3) - data/logs/setup.log may say why"
        );
    }

    #[test]
    fn a_root_with_spaces_or_a_final_backslash_reaches_the_window_whole() {
        let line = |root| command_line("o.exe", &super::window_args(root));
        assert_eq!(
            line(r"C:\a b\Mk 5\"),
            r#""o.exe" --settings phone --root "C:\a b\Mk 5\\""#.to_string()
        );
        assert_eq!(
            line(r"C:\Mk5\"),
            r#""o.exe" --settings phone --root C:\Mk5\"#.to_string()
        );
    }
}
