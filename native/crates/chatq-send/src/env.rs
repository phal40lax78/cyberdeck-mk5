//! The Env trait and SystemEnv (spec 3.5): everything Send-ChatqAlert asks
//! of the machine that a test or a seam replaces, so the sender is one
//! function over a scripted world. SystemEnv is the real one.

use crate::command::{self, CommandPlan};
use crate::toast;
use chatq_core::fsx;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, Zone};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

/// What the sender reads of the world and does to it. The defaults are the
/// seams' "unset": the sender then reads the file or asks the machine.
pub trait Env {
    /// `Get-Date`, and `[DateTimeOffset]::UtcNow`
    fn now(&self) -> Instant;
    /// [Get-ChatqNow](src/phone-extras.ps1): the clock seam's time, which
    /// quiet hours go by
    fn quiet_now(&self) -> Instant;
    /// The PC's wall clock
    fn zone(&self) -> Zone;
    /// [Get-ChatqIdleSeconds](src/alerts.ps1); None when it cannot be told
    fn idle_seconds(&self) -> Option<f64>;
    /// `New-ChatqRandomBytes`
    fn random(&self, buf: &mut [u8]);
    /// `Start-Sleep` between a channel's tries
    fn sleep(&self, d: Duration);
    /// [Show-ChatqToast](src/alerts.ps1) after its seam
    fn toast(&self, title: &str, text: &str) -> Result<(), String>;
    /// The spawn of [Invoke-ChatqAlertCommand](src/alerts.ps1): the exit code
    /// of a command that ran, or the words after `command: ` for one that
    /// did not (`stopped after N s`, or the system's message).
    fn run_command(&self, plan: &CommandPlan) -> Result<i32, String>;
    /// [Test-ChatqWatcherAlive](src/alerts.ps1)
    fn watcher_alive(&self) -> bool;
    /// [Start-ChatqWatcherProcess](src/watcher.ps1)
    fn start_watcher(&self);
    /// `ChatqCharacterViewSeam`; None reads `data/overlay-ui.json`
    fn character_view(&self) -> Option<bool> {
        None
    }
    /// `ChatqFooterSeam`: Some is the footer, whatever it is (None inside
    /// Some is no footer); None reads the world
    fn footer(&self) -> Option<Option<String>> {
        None
    }
    /// `$script:ChatqReplyServer` as the `ntfyBase` seam sets it: the down
    /// topic's server when config names none (a loopback host, which the
    /// caller has checked); None is ntfy.sh
    fn reply_server(&self) -> Option<String> {
        None
    }
    /// [Get-ChatqAskView](src/ask.ps1) of a needs input alert's own chat
    /// (D9): chatqd's reads it; None for a sender that has no such alert
    fn ask_view(&self, _job: &Value) -> Option<Value> {
        None
    }
}

/// The machine: chrono's clock, the PC's zone, GetLastInputInfo, the OS's
/// random bytes, a real sleep, the platform's toast, a real spawn, the
/// watcher's lock for `watcher_alive`, and nothing for `start_watcher` (the
/// CLI and the host give theirs).
pub struct SystemEnv {
    paths: Paths,
    lock: PathBuf,
    fl: Flavour,
}

impl SystemEnv {
    /// `fl` is the PowerShell the caller is, which reads the idle parse and
    /// the command's environment names as it does.
    pub fn new(paths: &Paths, fl: Flavour) -> SystemEnv {
        SystemEnv {
            paths: paths.clone(),
            lock: paths.lock(),
            fl,
        }
    }

    /// The data folder and the PowerShell the caller is, for a wrapper that
    /// reads more than this does.
    pub fn paths(&self) -> &Paths {
        &self.paths
    }

    pub fn flavour(&self) -> Flavour {
        self.fl
    }
}

impl Env for SystemEnv {
    fn now(&self) -> Instant {
        chrono::Utc::now()
    }

    fn quiet_now(&self) -> Instant {
        chrono::Utc::now()
    }

    fn zone(&self) -> Zone {
        Zone::Local
    }

    fn idle_seconds(&self) -> Option<f64> {
        chatq_core::idle::seconds(self.fl)
    }

    fn random(&self, buf: &mut [u8]) {
        getrandom::fill(buf).expect("the operating system's random bytes");
    }

    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }

    fn toast(&self, title: &str, text: &str) -> Result<(), String> {
        toast::show(title, text)
    }

    fn run_command(&self, plan: &CommandPlan) -> Result<i32, String> {
        command::run(plan, self.fl)
    }

    fn watcher_alive(&self) -> bool {
        fsx::lock_held(&self.lock)
    }

    fn start_watcher(&self) {}
}
