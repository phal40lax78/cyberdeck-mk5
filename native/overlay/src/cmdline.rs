// A line for the host (Send-ChatOverlayCommand): "<utc time> <verb>",
// appended to data/overlay-cmd. The panel's App::cmd and, from the Settings
// window (docs/settings-window-spec.md 4.2), the window send through here.

use std::io::Write as _;
use std::path::Path;

use crate::selflog;

/// The line `verb` is in a command file: the UTC time, a space, the verb,
/// a line feed.
fn line_of(verb: &str) -> String {
    format!(
        "{} {verb}\n",
        chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.6fZ")
    )
}

/// `verb` as a line appended to `path`: the host's overlay-cmd, or a scene's
/// `scene-out` (App::cue_send). Never held open: the host takes the file by
/// renaming it, and a handle kept across that would write into a doomed file.
pub(crate) fn send_to(path: &Path, verb: &str) {
    let done = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .and_then(|mut f| f.write_all(line_of(verb).as_bytes()));
    match done {
        Ok(()) => selflog::line(&format!(
            "ui: sent {}",
            verb.split(' ').next().unwrap_or("")
        )),
        Err(e) => selflog::line(&format!("{} not written: {e}", path.display())),
    }
}

/// `verb` for the host: a line in the data folder's overlay-cmd.
pub(crate) fn send(data: &Path, verb: &str) {
    send_to(&data.join("overlay-cmd"), verb);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each verb is a line of its own after the UTC time, appended to what
    /// is there.
    #[test]
    fn a_verb_is_a_stamped_line_appended() {
        let data = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("data")
            .join(format!("cmdline.{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        send(&data, "config theme light");
        send(&data, "auto-ask");
        let text = std::fs::read_to_string(data.join("overlay-cmd")).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text:?}");
        for (line, verb) in lines.iter().zip(["config theme light", "auto-ask"]) {
            let (at, said) = line.split_once(' ').unwrap();
            assert_eq!(said, verb);
            // 2026-12-22T01:02:03.123456Z
            assert!(
                at.len() == 27 && at.ends_with('Z') && at.as_bytes()[10] == b'T',
                "{at:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&data);
    }
}
