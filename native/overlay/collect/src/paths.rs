//! The files the overlay's collector reads, from the data folder the host
//! passes (`"<ChatqData>"`, as Start-ChatOverlayUi (removed in 0.12.0)
//! gave the panel): the root is data/.. and every name is the one the PS
//! symbol in its comment joins ([src/overlay-data.ps1](src/overlay-data.ps1)
//! lines 15-31, [src/overlay-host.ps1](src/overlay-host.ps1), [src/core.ps1](src/core.ps1)).
//! And the Claude and Codex homes, as [src/core.ps1](src/core.ps1) finds them.

use chatq_core::paths::{LOADER, Paths, join};
use std::env;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct OverlayPaths {
    /// `$script:ChatRoot` and the files chatq-core already names under it
    pub core: Paths,
}

impl OverlayPaths {
    /// From the data folder as the host passed it; its parent is the root.
    pub fn from_data(data: &str) -> OverlayPaths {
        let d = data.trim_end_matches(['\\', '/']);
        let root = match d.rfind(['\\', '/']) {
            // a data folder at a drive's root, `D:\data`: the root is `D:\`
            Some(i) if d[..i].ends_with(':') => &d[..=i],
            Some(i) => &d[..i],
            None => "",
        };
        OverlayPaths {
            core: Paths::new(root),
        }
    }

    fn d(&self, name: &str) -> PathBuf {
        PathBuf::from(join(&self.core.data, name))
    }

    /// `$script:ChatqData`
    pub fn data(&self) -> PathBuf {
        PathBuf::from(&self.core.data)
    }
    /// `$script:ChatOverlayPath`: the PowerShell host's snapshot
    pub fn overlay(&self) -> PathBuf {
        self.core.overlay()
    }
    /// `$script:ChatOverlayStatePath`
    pub fn state(&self) -> PathBuf {
        self.d("overlay-state.json")
    }
    /// `$script:ChatOverlayLockPath`: never opened by the shadow; the host
    /// ([crate::host]) takes it as PowerShell's does
    pub fn lock(&self) -> PathBuf {
        self.d("overlay.lock")
    }
    /// `$script:ChatOverlayPidPath`
    pub fn pid(&self) -> PathBuf {
        self.d("overlay.pid")
    }
    /// `$script:ChatOverlayCmdPath`: never read or renamed by the shadow;
    /// the host takes it as [Receive-ChatOverlayCommands](src/overlay-data.ps1)
    pub fn cmd(&self) -> PathBuf {
        self.d("overlay-cmd")
    }
    /// `$script:ChatOverlayOpenTabsDir`
    pub fn open_tabs(&self) -> PathBuf {
        self.d("open-tabs")
    }
    /// D/tasks: a file for each VS Code window with a task running or
    /// queued, written by the extension ([crate::tasks])
    pub fn tasks(&self) -> PathBuf {
        self.d("tasks")
    }
    /// `$script:ChatReloadPendingDir`
    pub fn reload_pending(&self) -> PathBuf {
        self.d("reload-pending")
    }
    /// `$script:ChatqTaskAlertDir`: a file for each VS Code task that ended,
    /// written by the extension, taken by Update-ChatqTaskAlerts
    pub fn task_alerts(&self) -> PathBuf {
        self.d("task-alerts")
    }
    /// `$script:ChatOverlayUiPath`
    pub fn ui(&self) -> PathBuf {
        self.core.overlay_ui()
    }
    /// `$script:ChatOverlayEventsPath`
    pub fn events(&self) -> PathBuf {
        self.d("overlay-events.json")
    }
    /// D/overlay-snooze.json: the chats snoozed from the panel's row menu,
    /// the Rust host's own ([crate::snooze])
    pub fn snooze(&self) -> PathBuf {
        self.d("overlay-snooze.json")
    }
    /// D/background-scan.json: how far each transcript was read for the
    /// chats' background work, the Rust host's own ([crate::bgstore])
    pub fn background_scan(&self) -> PathBuf {
        self.d("background-scan.json")
    }
    /// `$script:ChatOverlayCardPath`
    pub fn card(&self) -> PathBuf {
        self.d("card.json")
    }
    /// `$script:ChatConsoleUiPath`
    pub fn console_ui(&self) -> PathBuf {
        self.d("console-ui.json")
    }
    /// The row of the chat the console last asked a card for
    /// ([crate::card::written])
    pub fn console_write(&self) -> PathBuf {
        self.d("console-write.json")
    }
    /// `$script:ChatConsoleLockPath`
    pub fn console_lock(&self) -> PathBuf {
        self.d("console.lock")
    }
    /// D/native/host-starts.json: the Rust host's last starts, each marked
    /// clean once it ended in order ([crate::host::life::Starts]): the
    /// crash-loop guard
    pub fn host_starts(&self) -> PathBuf {
        self.core.native_file("host-starts.json")
    }
    /// D/logs/overlay.log ([Write-ChatOverlayLog](src/overlay-data.ps1)):
    /// the host's log, whichever host it is
    pub fn overlay_log(&self) -> PathBuf {
        PathBuf::from(join(&self.core.logs, "overlay.log"))
    }
    /// D/native/overlay-shadow.json: the shadow's own snapshot, one of the
    /// two files it writes
    pub fn shadow_json(&self) -> PathBuf {
        self.core.native_file("overlay-shadow.json")
    }
    /// D/logs/overlay-shadow.log: the shadow's log, the other one
    pub fn shadow_log(&self) -> PathBuf {
        PathBuf::from(join(&self.core.logs, "overlay-shadow.log"))
    }
    /// D/native/overlay-ps-check.json: the snapshot of the PowerShell
    /// checker on a check day ([Start-ChatOverlayCheckHost](src/overlay-host.ps1))
    pub fn check_json(&self) -> PathBuf {
        self.core.native_file("overlay-ps-check.json")
    }
    /// D/logs/overlay-check.log: the Rust host's lines on a check day
    pub fn check_log(&self) -> PathBuf {
        PathBuf::from(join(&self.core.logs, "overlay-check.log"))
    }
    /// `$script:ChatHostWorkDir`: each extension host's note of its chats
    /// at work ([crate::hostwork]), which the Rust host writes
    pub fn host_work(&self) -> PathBuf {
        self.d("host-work")
    }
    /// `$script:ChatqAutoDir`: the ask's markers ([crate::restarts])
    pub fn auto_dir(&self) -> PathBuf {
        self.d("auto")
    }
    /// D/native/host-work-shadow: the shadow's own notes, held against
    /// [OverlayPaths::host_work]
    pub fn host_work_shadow(&self) -> PathBuf {
        self.core.native_file("host-work-shadow")
    }
    /// D/device.json: the desk device link's state, swapped in whole by
    /// `--device` (docs/desk-device-spec.md 5.6)
    pub fn device_json(&self) -> PathBuf {
        self.d("device.json")
    }
    /// D/device.lock: held open by the one `--device` process
    pub fn device_lock(&self) -> PathBuf {
        self.d("device.lock")
    }
    /// D/device-req: the device ops' requests (M2)
    pub fn device_req(&self) -> PathBuf {
        self.d("device-req")
    }
    /// D/device-pack: the skin pack staged for the device (M3)
    pub fn device_pack(&self) -> PathBuf {
        self.d("device-pack")
    }
    /// D/device-skin-state.json: what the device wears (M3)
    pub fn device_skin_state(&self) -> PathBuf {
        self.d("device-skin-state.json")
    }
    /// D/logs/device.log: the link's log
    pub fn device_log(&self) -> PathBuf {
        PathBuf::from(join(&self.core.logs, "device.log"))
    }
    /// `$script:ChatqScriptPath`: R/Chat-Session-Agent-Mk5.ps1, which
    /// the snapshot's `ui.script` echoes
    pub fn script(&self) -> PathBuf {
        PathBuf::from(join(&self.core.root, LOADER))
    }
}

/// PowerShell's `$HOME`: the user's profile folder.
pub fn user_home() -> PathBuf {
    let h = env::var("USERPROFILE")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| env::var("HOME").ok())
        .unwrap_or_default();
    PathBuf::from(h)
}

fn home_of(var: &str, dot: &str) -> PathBuf {
    match env::var(var) {
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from(join(&user_home().to_string_lossy(), dot)),
    }
}

/// `$script:ChatClaudeHome`: `CLAUDE_CONFIG_DIR` when set, else `~/.claude`.
// Deferred: DEFERRED.md "More than one Claude account"
pub fn claude_home() -> PathBuf {
    home_of("CLAUDE_CONFIG_DIR", ".claude")
}

/// `$script:ChatCodexHome`: `CODEX_HOME` when set, else `~/.codex`.
pub fn codex_home() -> PathBuf {
    home_of("CODEX_HOME", ".codex")
}

/// `$script:ChatCodeUser`: VS Code's user folder, `CHAT_CODE_USER` when
/// set, else where the system keeps it.
pub fn code_user() -> PathBuf {
    let var = |k| env::var(k).ok().filter(|v| !v.is_empty());
    if let Some(v) = var("CHAT_CODE_USER") {
        return PathBuf::from(v);
    }
    if let Some(v) = var("APPDATA") {
        return PathBuf::from(v).join("Code").join("User");
    }
    user_home().join(if cfg!(target_os = "macos") {
        "Library/Application Support/Code/User"
    } else {
        ".config/Code/User"
    })
}

/// `$script:ChatGeminiHome`: `.gemini` in `GEMINI_CLI_HOME`, which names the
/// folder that holds it, when set, else in the user's home.
pub fn gemini_home() -> PathBuf {
    match env::var("GEMINI_CLI_HOME") {
        Ok(v) if !v.is_empty() => PathBuf::from(v).join(".gemini"),
        _ => PathBuf::from(join(&user_home().to_string_lossy(), ".gemini")),
    }
}

/// Copilot CLI's: `COPILOT_HOME` when set, else `~/.copilot`.
pub fn copilot_home() -> PathBuf {
    home_of("COPILOT_HOME", ".copilot")
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn the_root_is_the_data_folders_parent() {
        let p = OverlayPaths::from_data(r"C:\Users\me\chatq\data");
        assert_eq!(p.core.root, r"C:\Users\me\chatq");
        assert_eq!(p.core.data, r"C:\Users\me\chatq\data");
        assert_eq!(
            p.overlay(),
            PathBuf::from(r"C:\Users\me\chatq\data\overlay.json")
        );
        assert_eq!(
            p.shadow_json(),
            PathBuf::from(r"C:\Users\me\chatq\data\native\overlay-shadow.json")
        );
        assert_eq!(
            p.shadow_log(),
            PathBuf::from(r"C:\Users\me\chatq\data\logs\overlay-shadow.log")
        );
        assert_eq!(
            p.script(),
            PathBuf::from(r"C:\Users\me\chatq\Chat-Session-Agent-Mk5.ps1")
        );
        let t = OverlayPaths::from_data(r"C:\Users\me\chatq\data\");
        assert_eq!(t.core.root, r"C:\Users\me\chatq");
        let r = OverlayPaths::from_data(r"D:\data");
        assert_eq!(r.core.data, r"D:\data");
    }

    #[test]
    fn the_device_links_files_are_in_the_data_folder() {
        let p = OverlayPaths::from_data(r"C:\x\data");
        let at = |name: &str| PathBuf::from(format!(r"C:\x\data\{name}"));
        assert_eq!(p.device_json(), at("device.json"));
        assert_eq!(p.device_lock(), at("device.lock"));
        assert_eq!(p.device_req(), at("device-req"));
        assert_eq!(p.device_pack(), at("device-pack"));
        assert_eq!(p.device_skin_state(), at("device-skin-state.json"));
        assert_eq!(p.device_log(), at(r"logs\device.log"));
    }
}
