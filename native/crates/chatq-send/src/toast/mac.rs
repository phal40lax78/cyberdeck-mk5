//! The macOS toast (spec 3.6): `osascript -e 'display notification ...'`, as
//! [Show-ChatqToast](src/alerts.ps1) runs it.

use super::cut;

/// The AppleScript: `display notification "<text>" with title "<title>"`,
/// each with `\` doubled and `"` escaped, the text cut as the Windows toast's
/// is.
pub fn script(title: &str, text: &str) -> String {
    let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    format!(
        "display notification \"{}\" with title \"{}\"",
        q(&cut(text)),
        q(title)
    )
}

/// `osascript -e <script>`, its output and errors dropped and its exit code
/// ignored. Err when `osascript` cannot start.
#[cfg(target_os = "macos")]
pub fn show(title: &str, text: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};
    Command::new("osascript")
        .args(["-e", &script(title, text)])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_escapes_backslashes_then_quotes() {
        assert_eq!(
            script(r#"a "b" \c"#, r#"x\y "z""#),
            r#"display notification "x\\y \"z\"" with title "a \"b\" \\c""#
        );
    }

    #[test]
    fn the_text_is_cut_at_300_units_and_the_title_is_not() {
        let s = script(&"t".repeat(400), &"x".repeat(301));
        assert!(s.contains(&format!("\"{}\u{2026}\"", "x".repeat(299))));
        assert!(s.ends_with(&format!("with title \"{}\"", "t".repeat(400))));
    }
}
