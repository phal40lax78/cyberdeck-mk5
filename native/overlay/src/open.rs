// What the chip's open (open_native.rs) asks of the system: VS Code's
// processes let bring their window forward at the click
// (Grant-ChatOverlayFront), the chat's VS Code window found and brought to
// the front (Get-ChatCodeWindowList, Get-ChatCodeProfileNames,
// Invoke-ChatOverlayRaise). The one place the panel takes the foreground,
// and only for the user's own click on open. Under CHATQ_NOFRONT (the tests)
// nothing here asks for the front: no leave given, no raise, the window in
// front read as none.
// Here is what both systems share; the windows and the raise are `sys`:
// open/win.rs, or mac/open.rs on a Mac.

use std::path::Path;

#[cfg_attr(windows, path = "open/win.rs")]
#[cfg_attr(not(windows), path = "mac/open.rs")]
mod sys;
pub use sys::*;

/// CHATQ_NOFRONT set: nothing of ours asks for the front.
pub fn nofront() -> bool {
    std::env::var_os("CHATQ_NOFRONT").is_some_and(|v| !v.is_empty())
}

/// The profile names in the storage.json of VS Code and Insiders under
/// `base`, the folder the system keeps applications' settings in.
fn profiles_under(base: &Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for app in ["Code", "Code - Insiders"] {
        let file = base
            .join(app)
            .join("User")
            .join("globalStorage")
            .join("storage.json");
        let Ok(bytes) = std::fs::read(&file) else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            continue;
        };
        for p in v
            .get("userDataProfiles")
            .and_then(|p| p.as_array())
            .into_iter()
            .flatten()
        {
            let n = crate::model::s(p, "name");
            if !n.is_empty() && !names.contains(&n) {
                names.push(n);
            }
        }
    }
    names
}

/// How a raise went (Invoke-ChatOverlayRaise): in front at the end,
/// restored from minimized, the window in front's input joined, and why
/// not in front.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Raised {
    pub front: bool,
    pub restored: bool,
    pub joined: bool,
    pub why: Option<&'static str>,
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn vs_codes_profile_names_are_read_from_both_storage_files() {
        let base = std::env::temp_dir().join(format!("chatq-profiles-{}", std::process::id()));
        for (app, names) in [
            ("Code", ["Work", "Play"]),
            ("Code - Insiders", ["Play", "Try"]),
        ] {
            let dir = base.join(app).join("User").join("globalStorage");
            std::fs::create_dir_all(&dir).unwrap();
            let v = serde_json::json!({"userDataProfiles":
                names.map(|n| serde_json::json!({"name": n, "location": "x"}))});
            std::fs::write(dir.join("storage.json"), v.to_string()).unwrap();
        }
        assert_eq!(profiles_under(&base), ["Work", "Play", "Try"]);
        assert!(profiles_under(&base.join("none")).is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_raise_refused_calls_nothing() {
        // a handle no window has: any call made would fail, none is made
        let r = sys::raise_if(false, 0x7fff_0000, 0);
        assert_eq!(
            r,
            Raised {
                front: false,
                restored: false,
                joined: false,
                why: Some("refused - CHATQ_NOFRONT is set")
            }
        );
    }
}
