// The phone's alerts, native (docs/phone-setup-slint-spec.md): three pages of
// the Settings window (docs/settings-window-spec.md), Connections, Replies and
// Alerts. model.rs decides everything, wording.rs says it, ops.rs runs the
// backend's ops; view.rs sets what the model says on the window, page.rs is
// what carries a press to the model and the model's answers (effects) out, and
// settings/shell.rs is the window they are in. There is no process of the
// phone's own (docs/settings-window-spec.md U4).
//
// Test seams, none of them real input: CHATQ_NOFRONT (the window never asks
// for the front), CHATQ_CLOAK (it is drawn and never seen),
// CHATQ_PHONE_OPS_FAKE (ops.rs: a directory of canned answers) and
// CHATQ_SETTINGS_DRIVE=<file> (drive.rs: lines acted on through Slint's own
// `dispatch_event`, setters and callbacks, and the `text <id>` readback in
// <data>/drive-text/phone-<id>.txt; its grammar is in drive.rs).

pub mod model;
pub mod ops;
pub mod qr;
pub mod wording;

#[cfg(windows)]
pub mod drive;
#[cfg(windows)]
pub mod page;
#[cfg(windows)]
pub mod view;

#[cfg(test)]
mod flow_tests;
#[cfg(test)]
pub(crate) mod testkit;

use std::path::Path;

/// One line of `data/logs/phone-setup.log` (D14): the local time as .NET's
/// "o" format writes it, two spaces, the text. Never a secret: what is passed
/// here is the model's own `Effect::Log` and fixed words.
pub fn log_line(at: chrono::DateTime<chrono::Local>, text: &str) -> String {
    use chrono::Timelike;
    format!(
        "{}.{:07}{}  {text}\n",
        at.format("%Y-%m-%dT%H:%M:%S"),
        at.nanosecond() / 100,
        at.format("%:z")
    )
}

/// The line appended to `<data>/logs/phone-setup.log`, UTF-8 without a BOM,
/// in one write. A log that cannot be written is not a reason to stop.
pub fn log(data: &Path, text: &str) {
    let dir = data.join("logs");
    let _ = std::fs::create_dir_all(&dir);
    let _ = chatq_core::fsx::append(
        &dir.join("phone-setup.log"),
        &log_line(chrono::Local::now(), text),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_line_is_o_format_two_spaces_and_the_text() {
        use chrono::TimeZone;
        let at = chrono::Local
            .with_ymd_and_hms(2026, 12, 15, 9, 8, 7)
            .unwrap();
        let line = log_line(at, "error: x");
        let re =
            regex::Regex::new(r"^2026-12-15T09:08:07\.0000000[+-]\d\d:\d\d  error: x\n$").unwrap();
        assert!(re.is_match(&line), "{line:?}");
    }
}
