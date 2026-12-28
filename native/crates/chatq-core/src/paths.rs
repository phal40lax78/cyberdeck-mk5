//! The tool root R and its data folder D, and every file in them chatqd names
//! (SPEC 2.4, 4.5). Each name is the one the PS symbol in its comment joins.

use std::path::PathBuf;

/// `Join-Path`'s separator: what the PS side writes into its own paths, and
/// so into the launch command chatqd must reproduce (SPEC 2.7).
#[cfg(windows)]
pub const SEP: char = '\\';
#[cfg(not(windows))]
pub const SEP: char = '/';

/// The newline `Set-Content` and `Environment.NewLine` write.
#[cfg(windows)]
pub const NEWLINE: &str = "\r\n";
#[cfg(not(windows))]
pub const NEWLINE: &str = "\n";

/// The loader's file name, beside src/ in R.
pub const LOADER: &str = "Chat-Session-Agent-Mk5.ps1";

/// `Join-Path $a $b`: one separator between them, none added after one
/// already there (a drive root, `D:\`).
pub fn join(a: &str, b: &str) -> String {
    if a.ends_with(['\\', '/']) {
        format!("{a}{b}")
    } else {
        format!("{a}{SEP}{b}")
    }
}

/// [Get-ChatqFolderKey](src/phone-board.ps1): one folder however it was
/// written, `d:/x` and `D:\x\` alike. `GetFullPath` where it works (it
/// throws on an empty path, which stays as it is), the trailing separators
/// cut, lowercased.
pub fn folder_key(path: &str) -> String {
    let t = path.trim();
    let full = std::path::absolute(t)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| t.to_string());
    full.trim_end_matches(['\\', '/']).to_lowercase()
}

#[derive(Clone, Debug)]
pub struct Paths {
    /// `$script:ChatRoot`, exactly as the launcher passed it.
    pub root: String,
    /// `$script:ChatqData`
    pub data: String,
    /// `$script:ChatqLogDir`
    pub logs: String,
    /// `$script:ChatqQueueDir`
    pub queue: String,
    /// D/native (SPEC 4.5)
    pub native: String,
}

impl Paths {
    pub fn new(root: &str) -> Paths {
        let data = join(root, "data");
        Paths {
            root: root.to_string(),
            logs: join(&data, "logs"),
            queue: join(&data, "queue"),
            native: join(&data, "native"),
            data,
        }
    }

    fn d(&self, name: &str) -> PathBuf {
        PathBuf::from(join(&self.data, name))
    }

    /// `$script:ChatTombPath`, the chats archived or deleted
    pub fn tombstones(&self) -> PathBuf {
        self.d("rewritten.txt")
    }

    /// `$script:ChatConsoleStatePath`
    pub fn console_state(&self) -> PathBuf {
        self.d("console-state.json")
    }

    /// VS Code's theme as extension/theme.js last wrote it
    pub fn vscode_theme(&self) -> PathBuf {
        self.d("vscode-theme.json")
    }

    /// `$script:ChatqLockPath`
    pub fn lock(&self) -> PathBuf {
        self.d("watcher.lock")
    }
    /// `$script:ChatqPidPath`
    pub fn pid(&self) -> PathBuf {
        self.d("watcher.pid")
    }
    /// `$script:ChatqStopPath`
    pub fn stop(&self) -> PathBuf {
        self.d("stop")
    }
    /// `$script:ChatqRestartPath`
    pub fn restart(&self) -> PathBuf {
        self.d("restart")
    }
    /// `$script:ChatqWakePath`
    pub fn wake(&self) -> PathBuf {
        self.d("wake")
    }
    /// `$script:ChatqStatePath`
    pub fn state(&self) -> PathBuf {
        self.d("state.json")
    }
    /// `$script:ChatqBoardPath`
    pub fn board(&self) -> PathBuf {
        self.d("queue.md")
    }
    /// `$script:ChatqConfigPath`
    pub fn config(&self) -> PathBuf {
        self.d("config.json")
    }
    /// `$script:ChatOverlayPath` ([src/overlay-data.ps1](src/overlay-data.ps1)):
    /// the overlay's own file, read for the usage reserve
    pub fn overlay(&self) -> PathBuf {
        self.d("overlay.json")
    }
    /// overlay-cmd, the verbs the running overlay takes
    pub fn overlay_cmd(&self) -> PathBuf {
        self.d("overlay-cmd")
    }
    /// `$script:ChatOverlayUiPath` ([src/overlay-host.ps1](src/overlay-host.ps1)):
    /// what the panel last drew
    pub fn overlay_ui(&self) -> PathBuf {
        self.d("overlay-ui.json")
    }
    /// `$script:ChatqReplyPath` ([src/phone.ps1](src/phone.ps1))
    pub fn replies(&self) -> PathBuf {
        self.d("replies.json")
    }
    /// [Get-ChatqPromptsPath](src/commands.ps1): the saved prompts
    pub fn prompts(&self) -> PathBuf {
        self.d("prompts.json")
    }
    /// `$script:ChatqHeldPath` ([src/phone-extras.ps1](src/phone-extras.ps1))
    pub fn held(&self) -> PathBuf {
        self.d("held.jsonl")
    }
    /// `$script:ChatqHeldLockPath` ([src/phone-extras.ps1](src/phone-extras.ps1))
    pub fn held_lock(&self) -> PathBuf {
        self.d("held.lock")
    }
    /// `$script:ChatqUsageAlertPath` ([src/phone-extras.ps1](src/phone-extras.ps1)):
    /// the usage heads-ups already sent
    pub fn usage_alerts(&self) -> PathBuf {
        self.d("usage-alerts.json")
    }
    /// `$script:ChatqUsageAlertLockPath` ([src/phone-extras.ps1](src/phone-extras.ps1))
    pub fn usage_alerts_lock(&self) -> PathBuf {
        self.d("usage-alerts.lock")
    }
    /// `$script:ChatqAutoPath` ([src/auto-continue.ps1](src/auto-continue.ps1))
    pub fn auto_state(&self) -> PathBuf {
        self.d("auto-continue.json")
    }
    /// `$script:ChatqAutoLockPath` ([src/auto-continue.ps1](src/auto-continue.ps1)):
    /// held while Update-ChatqAutoState reads, changes and saves the file
    pub fn auto_lock(&self) -> PathBuf {
        self.d("auto-continue.lock")
    }
    /// `$script:ChatqOutboxDir` ([src/phone.ps1](src/phone.ps1))
    pub fn outbox_dir(&self) -> PathBuf {
        self.d("outbox")
    }
    /// `$script:ChatqOutboxLockPath` ([src/phone.ps1](src/phone.ps1)): held
    /// by the outbox's sender while it works
    pub fn outbox_lock(&self) -> PathBuf {
        self.d("outbox.lock")
    }
    /// `$script:ChatqTaskAlertDir` ([src/phone-extras.ps1](src/phone-extras.ps1))
    pub fn task_alerts(&self) -> PathBuf {
        self.d("task-alerts")
    }
    /// `$script:ChatqPermitDir` ([src/permit.ps1](src/permit.ps1))
    pub fn permit_dir(&self) -> PathBuf {
        self.d("permit")
    }
    /// The requests of the user's own chats ([crate::permitlive])
    pub fn permit_live_dir(&self) -> PathBuf {
        self.d("permit-live")
    }
    /// `$script:ChatqAskDir` ([src/ask.ps1](src/ask.ps1))
    pub fn ask_dir(&self) -> PathBuf {
        self.d("ask")
    }
    pub fn queue_dir(&self) -> PathBuf {
        PathBuf::from(&self.queue)
    }
    /// `Join-Path $script:ChatqRunSettingsDir "<id>.json"` (src/queue.ps1):
    /// the settings file a run without a permit writes for Ultracode
    pub fn run_settings_file(&self, id: &str) -> PathBuf {
        PathBuf::from(join(
            &join(&self.data, "run-settings"),
            &format!("{id}.json"),
        ))
    }
    pub fn log_dir(&self) -> PathBuf {
        PathBuf::from(&self.logs)
    }
    pub fn native_dir(&self) -> PathBuf {
        PathBuf::from(&self.native)
    }
    pub fn native_file(&self, name: &str) -> PathBuf {
        PathBuf::from(join(&self.native, name))
    }
    /// D/native/pending.json: the last native launch not yet acked
    pub fn pending(&self) -> PathBuf {
        self.native_file("pending.json")
    }
    /// D/native/last.json: the lock holder's record
    pub fn last(&self) -> PathBuf {
        self.native_file("last.json")
    }
    /// D/native/verified.json: preflight passes
    pub fn verified(&self) -> PathBuf {
        self.native_file("verified.json")
    }
    /// D/native/missed.json: the stable copy's last look that did not say
    /// the loader's version
    pub fn missed(&self) -> PathBuf {
        self.native_file("missed.json")
    }
    /// D/native/fuse.json
    pub fn fuse(&self) -> PathBuf {
        self.native_file("fuse.json")
    }
    /// `D/native/step-<n>.in.json`: what helper step `n` is to do (SPEC 3.6)
    pub fn step_in(&self, n: u32) -> PathBuf {
        self.native_file(&format!("step-{n}.in.json"))
    }
    /// `D/native/step-<n>.out.json`: what helper step `n` answered
    pub fn step_out(&self, n: u32) -> PathBuf {
        self.native_file(&format!("step-{n}.out.json"))
    }
    /// D/native/handoff.json: W and its caches for the PS watcher (SPEC 4.4)
    pub fn handoff(&self) -> PathBuf {
        self.native_file("handoff.json")
    }
    /// R/src/native-step.ps1, the helper steps' entry (SPEC 3.6)
    pub fn native_step(&self) -> PathBuf {
        PathBuf::from(join(&join(&self.root, "src"), "native-step.ps1"))
    }
    /// R/src/agy-hub-run.ps1, the bridge a hub run is started as in agy's place
    pub fn agy_hub_run(&self) -> PathBuf {
        PathBuf::from(join(&join(&self.root, "src"), "agy-hub-run.ps1"))
    }
    /// R/src/codex-sidebar-run.ps1, the bridge a Codex sidebar run is started as in codex's place
    pub fn codex_sidebar_run(&self) -> PathBuf {
        PathBuf::from(join(&join(&self.root, "src"), "codex-sidebar-run.ps1"))
    }
    /// R/Chat-Session-Agent-Mk5.ps1, where `chatqd version` reads the
    /// loader's version
    pub fn loader(&self) -> PathBuf {
        PathBuf::from(join(&self.root, LOADER))
    }
    /// D/runs: a run's record, log, lock and stop request ([runs](crate::runs))
    pub fn runs_dir(&self) -> PathBuf {
        self.d("runs")
    }
    /// D/runs.lock: held while a run takes its number and id
    pub fn runs_lock(&self) -> PathBuf {
        self.d("runs.lock")
    }
    /// `$script:ChatqReplyLockPath` ([src/phone.ps1](src/phone.ps1))
    pub fn replies_lock(&self) -> PathBuf {
        self.d("replies.lock")
    }
    /// `$script:ChatqSeqLockPath` ([src/queue.ps1](src/queue.ps1)): held
    /// while a job takes its number and id
    pub fn seq_lock(&self) -> PathBuf {
        self.d("job-numbers.lock")
    }
    /// `$script:ChatqHeldTitlesPath` ([src/queue.ps1](src/queue.ps1)): the
    /// neutral titles of phone-made chats Claude has not titled yet
    pub fn held_titles(&self) -> PathBuf {
        self.d("held-titles.json")
    }
    /// `$script:ChatqWorktreesPath` ([src/queue.ps1](src/queue.ps1)): one entry
    /// for each worktree chatq made, which outlives its job
    pub fn worktrees(&self) -> PathBuf {
        self.d("worktrees.json")
    }
    /// `data/worktrees.lock` ([Set-ChatqWorktreeEntry](src/queue.ps1)): held
    /// while the registry is read, changed and written
    pub fn worktrees_lock(&self) -> PathBuf {
        self.d("worktrees.lock")
    }
    /// `$script:ChatqAutoDir` ([src/queue.ps1](src/queue.ps1)): the markers
    /// of the cut-offs auto-continue queued a job for
    pub fn auto_dir(&self) -> PathBuf {
        self.d("auto")
    }
    /// `$script:ChatRunStatePath` ([src/core.ps1](src/core.ps1)): the queued
    /// run going on now, for the extension
    /// ([Write-ChatRunState](src/chatrm.ps1))
    pub fn run_state(&self) -> PathBuf {
        self.d("run-state")
    }
    /// `$script:ChatRunStatesDir` ([src/core.ps1](src/core.ps1)): one
    /// run-state file per job, `<jobId>.json`, beside the slot
    pub fn run_states_dir(&self) -> PathBuf {
        self.d("run-states")
    }
    /// `$script:ChatRunAckDir` ([src/core.ps1](src/core.ps1)): a window's
    /// answer to a handover, `<its extension host's pid>.json`
    /// ([Read-ChatRunAck](src/chatrm.ps1))
    pub fn run_ack_dir(&self) -> PathBuf {
        self.d("run-ack")
    }
    /// `data/setup`: Maintenance's choices, locks and last-pass records
    /// (docs/maintenance-spec.md 1.3)
    pub fn setup_dir(&self) -> PathBuf {
        self.d("setup")
    }
    /// `data/backups`: what an import, an undo, an apply or a restore
    /// replaced or moved aside (docs/maintenance-spec.md 5.4)
    pub fn backups_dir(&self) -> PathBuf {
        self.d("backups")
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn joins_as_join_path() {
        assert_eq!(join(r"D:\tool", "data"), r"D:\tool\data");
        assert_eq!(join(r"D:\", "data"), r"D:\data");
        let p = Paths::new(r"C:\Users\me\chatq");
        assert_eq!(p.logs, r"C:\Users\me\chatq\data\logs");
        assert_eq!(
            p.step_in(3),
            PathBuf::from(r"C:\Users\me\chatq\data\native\step-3.in.json")
        );
        assert_eq!(
            p.native_step(),
            PathBuf::from(r"C:\Users\me\chatq\src\native-step.ps1")
        );
        assert_eq!(
            p.agy_hub_run(),
            PathBuf::from(r"C:\Users\me\chatq\src\agy-hub-run.ps1")
        );
        assert_eq!(
            p.codex_sidebar_run(),
            PathBuf::from(r"C:\Users\me\chatq\src\codex-sidebar-run.ps1")
        );
    }

    #[test]
    fn the_senders_and_the_panels_files_are_under_data() {
        let p = Paths::new(r"C:\Users\me\chatq");
        let at = |name: &str| PathBuf::from(format!(r"C:\Users\me\chatq\data\{name}"));
        assert_eq!(p.held_lock(), at("held.lock"));
        assert_eq!(p.usage_alerts(), at("usage-alerts.json"));
        assert_eq!(p.usage_alerts_lock(), at("usage-alerts.lock"));
        assert_eq!(p.overlay_ui(), at("overlay-ui.json"));
    }

    #[test]
    fn maintenance_folders_are_under_data() {
        let p = Paths::new(r"C:\Users\me\chatq");
        assert_eq!(
            p.setup_dir(),
            PathBuf::from(r"C:\Users\me\chatq\data\setup")
        );
        assert_eq!(
            p.backups_dir(),
            PathBuf::from(r"C:\Users\me\chatq\data\backups")
        );
    }
}

#[cfg(test)]
mod folder_key_tests {
    use super::folder_key;

    #[test]
    fn a_folder_key_ignores_case_and_trailing_separators() {
        assert_eq!(folder_key("  "), "");
        assert_eq!(folder_key(""), "");
        if cfg!(windows) {
            assert_eq!(folder_key("d:/x"), "d:\\x");
            assert_eq!(folder_key("D:\\X\\"), folder_key("d:/x"));
            assert_eq!(folder_key("D:\\x\\y\\..\\"), "d:\\x");
            assert_ne!(folder_key("d:/x"), folder_key("d:/y"));
        } else {
            assert_eq!(folder_key("/A/B/"), folder_key("/a/b"));
        }
    }
}
