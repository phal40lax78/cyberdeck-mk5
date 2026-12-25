// The one runner of AppleScript for the Mac twins that show a system window
// (mac/picker.rs, mac/kit_sys.rs): their place of the Win32 common dialogs.
// A script takes its texts as argv (`on run argv`), so no title, name or
// path is ever read as code. It blocks until the window is answered: never
// called on the UI thread.

use std::process::Command;

/// `script` run with `args`: what it returned, or None where the user
/// cancelled (AppleScript's error -128), or why it could not run.
pub fn run(script: &str, args: &[&str]) -> Result<Option<String>, String> {
    let out = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        // a title may start with a dash
        .arg("--")
        .args(args)
        .output()
        .map_err(|e| format!("osascript: {e}"))?;
    if out.status.success() {
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        // osascript ends what it prints with one newline of its own
        if text.ends_with('\n') {
            text.pop();
        }
        return Ok(Some(text));
    }
    let why = String::from_utf8_lossy(&out.stderr);
    if why.contains("(-128)") {
        return Ok(None);
    }
    Err(why.trim().to_string())
}
