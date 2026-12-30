//! The tool root R and its data folder D, and every file in them chatqd names
//! (SPEC 2.4, 4.5).

use std::path::PathBuf;

/// `Join-Path`'s separator: what goes into the tool's own paths, and so into
/// the launch command (SPEC 2.7).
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

/// One key for a folder however it was written, `d:/x` and `D:\x\` alike.
/// Made absolute where that works (an empty path stays as it is), the
/// trailing separators cut, lowercased.
pub fn folder_key(path: &str) -> String {
    let t = path.trim();
    let full = std::path::absolute(t)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| t.to_string());
    full.trim_end_matches(['\\', '/']).to_lowercase()
}

#[derive(Clone, Debug)]
pub struct Paths {
    /// the tool root, exactly as the launcher passed it
    pub root: String,
    /// D, R/data
    pub data: String,
    /// D/logs
    pub logs: String,
    /// D/queue: the jobs and their prompts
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

    /// the chats archived or deleted
    pub fn tombstones(&self) -> PathBuf {
        self.d("rewritten.txt")
    }

    /// the console's state
    pub fn console_state(&self) -> PathBuf {
        self.d("console-state.json")
    }

    /// VS Code's theme as extension/theme.js last wrote it
    pub fn vscode_theme(&self) -> PathBuf {
        self.d("vscode-theme.json")
    }

    /// the watcher's lock
    pub fn lock(&self) -> PathBuf {
        self.d("watcher.lock")
    }
    /// the watcher's pid
    pub fn pid(&self) -> PathBuf {
        self.d("watcher.pid")
    }
    /// asks the watcher to stop
    pub fn stop(&self) -> PathBuf {
        self.d("stop")
    }
    /// asks the watcher to restart
    pub fn restart(&self) -> PathBuf {
        self.d("restart")
    }
    /// wakes the watcher
    pub fn wake(&self) -> PathBuf {
        self.d("wake")
    }
    /// the watcher's state
    pub fn state(&self) -> PathBuf {
        self.d("state.json")
    }
    /// the queue's board
    pub fn board(&self) -> PathBuf {
        self.d("queue.md")
    }
    /// the tool's config
    pub fn config(&self) -> PathBuf {
        self.d("config.json")
    }
    /// the overlay's own file, read for the usage reserve
    pub fn overlay(&self) -> PathBuf {
        self.d("overlay.json")
    }
    /// overlay-cmd, the verbs the running overlay takes
    pub fn overlay_cmd(&self) -> PathBuf {
        self.d("overlay-cmd")
    }
    /// what the panel last drew
    pub fn overlay_ui(&self) -> PathBuf {
        self.d("overlay-ui.json")
    }
    /// the phone replies' state
    pub fn replies(&self) -> PathBuf {
        self.d("replies.json")
    }
    /// the saved prompts
    pub fn prompts(&self) -> PathBuf {
        self.d("prompts.json")
    }
    /// the alerts held back
    pub fn held(&self) -> PathBuf {
        self.d("held.jsonl")
    }
    /// held while held.jsonl changes
    pub fn held_lock(&self) -> PathBuf {
        self.d("held.lock")
    }
    /// the usage heads-ups already sent
    pub fn usage_alerts(&self) -> PathBuf {
        self.d("usage-alerts.json")
    }
    /// held while usage-alerts.json changes
    pub fn usage_alerts_lock(&self) -> PathBuf {
        self.d("usage-alerts.lock")
    }
    /// auto-continue's state
    pub fn auto_state(&self) -> PathBuf {
        self.d("auto-continue.json")
    }
    /// held while auto-continue's state is read, changed and saved
    pub fn auto_lock(&self) -> PathBuf {
        self.d("auto-continue.lock")
    }
    /// the alerts on their way, one file each
    pub fn outbox_dir(&self) -> PathBuf {
        self.d("outbox")
    }
    /// held by the outbox's sender while it works
    pub fn outbox_lock(&self) -> PathBuf {
        self.d("outbox.lock")
    }
    /// the task alerts' notes
    pub fn task_alerts(&self) -> PathBuf {
        self.d("task-alerts")
    }
    /// the permit bridge's requests of a run
    pub fn permit_dir(&self) -> PathBuf {
        self.d("permit")
    }
    /// The requests of the user's own chats ([crate::permitlive])
    pub fn permit_live_dir(&self) -> PathBuf {
        self.d("permit-live")
    }
    /// the question hook's requests
    pub fn ask_dir(&self) -> PathBuf {
        self.d("ask")
    }
    pub fn queue_dir(&self) -> PathBuf {
        PathBuf::from(&self.queue)
    }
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
    /// `D/native/step-<n>.in.json`: a name a starting chatqd removes (SPEC 3.6)
    pub fn step_in(&self, n: u32) -> PathBuf {
        self.native_file(&format!("step-{n}.in.json"))
    }
    /// `D/native/step-<n>.out.json`: the same, the answer's name
    pub fn step_out(&self, n: u32) -> PathBuf {
        self.native_file(&format!("step-{n}.out.json"))
    }
    /// D/native/down.json: why no watcher could be started, until one holds
    /// the lock again
    pub fn down(&self) -> PathBuf {
        self.native_file("down.json")
    }

    /// D/native/blocked.json: the system refuses chatqd its connect, so
    /// phone replies are not read; gone at the next poll that gets through
    pub fn blocked(&self) -> PathBuf {
        self.native_file("blocked.json")
    }
    /// D/native/handoff.json: W and its caches handed over (SPEC 4.4)
    pub fn handoff(&self) -> PathBuf {
        self.native_file("handoff.json")
    }
    /// R/data/agy-hub-sent, the notes of the hub runs that sent their prompt
    pub fn agy_hub_sent_dir(&self) -> PathBuf {
        PathBuf::from(join(&self.data, "agy-hub-sent"))
    }
    /// D/live-offer/<tool>-<chat>.json: a prompt left for the hook of a chat
    /// at work ([crate::hooklive]); `tool` is its `word`
    pub fn live_offer(&self, tool: &str, chat: &str) -> PathBuf {
        PathBuf::from(join(
            &join(&self.data, "live-offer"),
            &format!("{tool}-{}.json", crate::hubrun::note_name(chat)),
        ))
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
    /// held while replies.json changes
    pub fn replies_lock(&self) -> PathBuf {
        self.d("replies.lock")
    }
    /// held while a job takes its number and id
    pub fn seq_lock(&self) -> PathBuf {
        self.d("job-numbers.lock")
    }
    /// the neutral titles of phone-made chats Claude has not titled yet
    pub fn held_titles(&self) -> PathBuf {
        self.d("held-titles.json")
    }
    /// one entry for each worktree chatq made, which outlives its job
    pub fn worktrees(&self) -> PathBuf {
        self.d("worktrees.json")
    }
    /// held while the worktree registry is read, changed and written
    pub fn worktrees_lock(&self) -> PathBuf {
        self.d("worktrees.lock")
    }
    /// the markers of the cut-offs auto-continue queued a job for
    pub fn auto_dir(&self) -> PathBuf {
        self.d("auto")
    }
    /// the queued run going on now, for the extension
    pub fn run_state(&self) -> PathBuf {
        self.d("run-state")
    }
    /// one run-state file per job, `<jobId>.json`, beside the slot
    pub fn run_states_dir(&self) -> PathBuf {
        self.d("run-states")
    }
    /// a window's answer to a handover, `<its extension host's pid>.json`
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
