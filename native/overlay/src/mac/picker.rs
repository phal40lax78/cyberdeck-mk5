// The Mac twin of picker.rs: the Open and Save windows and the message boxes
// of a `--pick` run (packcli.rs). What differs: they are AppleScript's
// (mac/osa.rs), so there is no owner window and nothing is placed at the
// pointer; `activate` puts each in front, as the user just asked for it.
// This run is a process of its own, so waiting for the answer is fine.

use std::path::PathBuf;
use std::process::Command;

use crate::osa;
use crate::packcli::{self, FORMAT_URL};

const OPEN: &str = r#"on run argv
    activate
    return POSIX path of (choose file with prompt (item 1 of argv) of type {"zip"})
end run"#;

const SAVE: &str = r#"on run argv
    activate
    return POSIX path of (choose file name with prompt (item 1 of argv) default name (item 2 of argv))
end run"#;

/// No is the default and the cancel button, so Return and Esc both say no.
const ASK: &str = r#"on run argv
    activate
    return button returned of (display dialog (item 2 of argv) with title (item 1 of argv) buttons {"No", "Yes"} default button "No" cancel button "No" with icon caution)
end run"#;

const WARN: &str = r#"on run argv
    activate
    display dialog (item 2 of argv) with title (item 1 of argv) buttons {"OK"} default button "OK" with icon caution
end run"#;

pub struct Picker;

impl Picker {
    pub fn new() -> Picker {
        Picker
    }
}

impl packcli::Ui for Picker {
    fn open(&mut self, title: &str) -> Result<Option<PathBuf>, String> {
        Ok(osa::run(OPEN, &[title])?.map(PathBuf::from))
    }

    fn save(&mut self, title: &str, name: &str) -> Result<Option<PathBuf>, String> {
        let Some(picked) = osa::run(SAVE, &[title, name])? else {
            return Ok(None);
        };
        let mut path = PathBuf::from(picked);
        // the Windows Save window adds .zip to a bare name, and asks before it
        // writes over a file; the Mac one asked about the bare name only
        if path.extension().is_none() {
            path.set_extension("zip");
            let text = format!("{} exists already. Replace it?", path.display());
            if path.exists() && !self.ask(title, &text) {
                return Ok(None);
            }
        }
        Ok(Some(path))
    }

    fn ask(&mut self, title: &str, text: &str) -> bool {
        matches!(osa::run(ASK, &[title, text]), Ok(Some(b)) if b == "Yes")
    }

    fn tell(&mut self, title: &str, text: &str, help: bool) {
        if !help {
            let _ = osa::run(WARN, &[title, text]);
            return;
        }
        let text = format!("{text}\n\nOpen the skin pack format page?");
        if self.ask(title, &text) {
            let _ = Command::new("/usr/bin/open").arg(FORMAT_URL).status();
        }
    }
}
