//! What more than one area of the pass uses: the records one area makes and
//! another reads, the case-blind maps PowerShell's `@{}` is, the clock and
//! the seams tests replace, and [Ctx], the caches
//! [New-ChatOverlayContext](src/overlay-data.ps1) keeps between passes. Each
//! field's doc names the PS property it holds. An area that needs more of a
//! type here adds it in its own file and asks for the change.

use crate::sys;
use chatq_core::culture::Culture;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::{NaiveDateTime, Utc};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// `$script:ChatOverlaySliceMs`: past this much of a pass, chats already
/// read are not read again until the next one.
pub const SLICE_MS: i64 = 250;
/// `$script:ChatOverlayScanBudget`: what one transcript read takes at most.
pub const SCAN_BUDGET: u64 = 16 * 1024 * 1024;
/// `$script:ChatOverlayPendingText`
pub const PENDING_TEXT: &str = "command running";
/// `$script:ChatqDot`
pub const DOT: char = '\u{00B7}';
/// `$script:ChatqEllipsis`
pub const ELLIPSIS: char = '\u{2026}';

// ---------------------------------------------------------------- keys

// Moved to chatq-core's `live::types`, with `Entry` and `Proc` (below), so
// chatqd can use them; each is re-exported here at its old path.
pub use chatq_core::live::types::{CiMap, CiSet, Entry, Proc, fold};

// ---------------------------------------------------------------- time

/// [ConvertTo-ChatOverlayMs](src/overlay-data.ps1) of a local DateTime:
/// `[DateTimeOffset]::new($When).ToUnixTimeMilliseconds()`, the wall time
/// taken at its zone's offset (the standard one in a repeated hour).
pub fn ms_of_wall(wall: &NaiveDateTime, zone: Zone) -> i64 {
    zone.instant_of(wall).timestamp_millis()
}

/// `[DateTimeOffset]::FromUnixTimeMilliseconds($ms).LocalDateTime`. None
/// where chrono has no such instant; .NET throws past year 9999 already.
pub use chatq_core::autoscan::cutoff::wall_of_ms;

/// What a pass reads its words and stamps by: the PowerShell host's edition
/// (its ConvertFrom-Json and date rules), its zone and culture, and the
/// homes ([src/core.ps1](src/core.ps1)).
#[derive(Clone, Debug)]
pub struct Env {
    pub fl: Flavour,
    pub zone: Zone,
    /// `Get-Culture`, for [Format-ChatqProvider](src/watcher.ps1)'s ToTitleCase
    pub culture: Culture,
    /// `$Ctx.ClaudeHome` / `$script:ChatClaudeHome`
    pub claude_home: PathBuf,
    /// `$script:ChatCodexHome`
    pub codex_home: PathBuf,
    /// Copilot CLI's, which [crate::copilot_cli] reads
    pub copilot_home: PathBuf,
    /// `$HOME`, which [Get-ChatqHomeDir](src/queue.ps1) uses whatever the
    /// two above say
    pub user_home: PathBuf,
}

impl Env {
    /// This machine's zone, the invariant culture and the homes the
    /// environment names.
    pub fn real(fl: Flavour) -> Env {
        Env {
            fl,
            zone: Zone::Local,
            culture: Culture::invariant(),
            claude_home: crate::paths::claude_home(),
            codex_home: crate::paths::codex_home(),
            copilot_home: crate::paths::copilot_home(),
            user_home: crate::paths::user_home(),
        }
    }

    /// What chatq-core's auto scan reads the world by.
    pub fn auto(&self) -> chatq_core::autoscan::Env {
        chatq_core::autoscan::Env {
            fl: self.fl,
            zone: self.zone,
            claude_home: self.claude_home.clone(),
        }
    }

    /// What chatq-core's block readers read the world by.
    pub fn scan(&self) -> chatq_core::blockscan::Env<'_> {
        chatq_core::blockscan::Env {
            fl: self.fl,
            zone: self.zone,
            user_home: &self.user_home,
        }
    }
}

/// One pass's clock: `$now = Get-Date` at its top, and `$sw`, the stopwatch
/// the 250 ms slices are measured on.
#[derive(Clone, Debug)]
pub struct Pass {
    pub now: Instant,
    /// `$now` as PowerShell holds it: local wall-clock time
    pub wall: NaiveDateTime,
    /// ms on the monotonic clock since the process's first pass, which the
    /// Rust host's look counts its minute by: a clock set back or forward
    /// (or a DST step) does not move it. PowerShell's own cadence runs on
    /// `Get-Date`, so the shadow's pass, pinned to it, keeps counting by
    /// [Pass::wall].
    pub mono_ms: i64,
    /// `$script:ChatOverlaySliceMs` (tests set -1 or a large one)
    pub slice_ms: i64,
    /// a test's stopwatch reading in place of the real one
    pub fixed_elapsed: Option<i64>,
    started: std::time::Instant,
}

impl Pass {
    pub fn start(now: Instant, zone: Zone) -> Pass {
        static BASE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let started = std::time::Instant::now();
        Pass {
            now,
            wall: zone.wall(now),
            mono_ms: started
                .duration_since(*BASE.get_or_init(|| started))
                .as_millis() as i64,
            slice_ms: SLICE_MS,
            fixed_elapsed: None,
            started,
        }
    }

    /// `$sw.ElapsedMilliseconds`
    pub fn elapsed_ms(&self) -> i64 {
        self.fixed_elapsed
            .unwrap_or_else(|| self.started.elapsed().as_millis() as i64)
    }

    /// `$sw.ElapsedMilliseconds -gt $SliceMs`
    pub fn past_slice(&self) -> bool {
        self.elapsed_ms() > self.slice_ms
    }
}

// ---------------------------------------------------------------- seams

/// A seam's yes/no over one value.
pub type Test<T> = Box<dyn Fn(&T) -> bool>;

/// What tests replace: PowerShell's `$script:Chat*Seam` hooks, and the OS
/// calls they stand for. [Seams::real] is the machine's own.
pub struct Seams {
    /// `Get-Date`
    pub clock: Box<dyn Fn() -> Instant>,
    /// the Toolhelp32 table ([Get-ChatProcessTable](src/overlay-data.ps1);
    /// also what `Get-Process` answers, filtered); None when it failed.
    /// `$script:ChatProcessTableSeam`
    pub procs: Box<dyn Fn() -> Option<Vec<Proc>>>,
    /// [Get-ChatForegroundPid](src/overlay-data.ps1): 0 when unknown.
    /// `$script:ChatForegroundSeam`
    pub foreground: Box<dyn Fn() -> i32>,
    /// `$script:ChatqAliveSeam`: when set, the whole of
    /// [Test-ChatqSessionAlive](src/live-chats.ps1)
    pub alive: Option<Test<Entry>>,
    /// `$script:ChatShellChildSeam`: shells under one pid, None for unknown
    pub shell_child: Option<Box<dyn Fn(i32) -> Option<i32>>>,
    /// `$script:ChatOverlayFolderSeam`
    pub folder: Option<Test<str>>,
    /// `$script:ChatOverlayNetDriveSeam`, by upper-case drive letter
    pub net_drive: Option<Box<dyn Fn(char) -> bool>>,
    /// `[Environment]::MachineName`
    pub machine: String,
    /// `$script:ChatqIsWindows`
    pub is_windows: bool,
    /// [Get-ChatMemoryCommit](src/overlay-data.ps1): `(Limit, Free)`, None
    /// where Windows will not say. `$script:ChatMemorySeam`
    pub commit: Box<dyn Fn() -> Option<(f64, f64)>>,
    /// the processes [Get-ChatMemorySums](src/overlay-data.ps1) adds up:
    /// None off Windows, an error where the walk failed.
    /// `$script:ChatMemoryProcsSeam`
    pub sums: Box<dyn Fn() -> Result<Option<Vec<crate::memory::ProcBytes>>, String>>,
    /// The host's own `header.sys` read ([crate::sysinfo]): physical memory
    /// and the disk under the data folder; None where memory cannot be read.
    /// PowerShell has no such seam
    pub sys: SysSeam,
    /// VS Code's log folders, `<root>/<yyyyMMddTHHmmss>/main.log` in each
    /// ([Get-ChatHostEndCause](src/host-work.ps1)): `$script:ChatHostLogRootsSeam`.
    /// None is the machine's own, `%APPDATA%\Code\logs` and `Code - Insiders`
    /// on Windows, and none elsewhere.
    pub code_logs: Option<Vec<PathBuf>>,
    /// how the outbox's sender is started ([crate::outbox::kick]):
    /// `$script:ChatqLiveSendSeam`
    pub sender: std::sync::Arc<crate::respawn::SpawnFn>,
}

impl Seams {
    pub fn real() -> Seams {
        Seams {
            clock: Box::new(Utc::now),
            procs: Box::new(sys::procs::table),
            foreground: Box::new(sys::front::foreground_pid),
            alive: None,
            shell_child: None,
            folder: None,
            net_drive: None,
            machine: sys::machine_name(),
            is_windows: cfg!(windows),
            commit: Box::new(sys::mem::commit),
            sums: Box::new(sys::mem::walk),
            sys: Box::new(sys::mem::read_sys),
            code_logs: None,
            sender: crate::respawn::Respawn::real(String::new()).spawn,
        }
    }
}

/// [Seams::sys]: the data folder in, the machine's figures out.
pub type SysSeam = Box<dyn Fn(&Path) -> Option<SysRead>>;

/// What [Seams::sys] reads, in bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct SysRead {
    /// `dwMemoryLoad`: percent of physical memory in use
    pub pct: u32,
    /// `ullAvailPhys`
    pub avail: f64,
    /// `ullTotalPhys`
    pub total: f64,
    /// `(free, total)` of the data folder's drive; None where it cannot be read
    pub disk: Option<(f64, f64)>,
}

// ---------------------------------------------------------------- records

// moved to chatq-core, which chatqd reads with too
pub use chatq_core::tailscan::{PromptKind, TailRecords};

/// One chat's `$Ctx.Text[$sid]`, kept by
/// [Update-ChatOverlayText](src/overlay-data.ps1).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TextEntry {
    /// `Path`: the transcript, once found
    pub path: Option<PathBuf>,
    /// `Len`: its length at the last read, -1 for none yet
    pub len: i64,
    /// `LineEnd`
    pub line_end: u64,
    /// `Prompt`
    pub prompt: Option<String>,
    /// `PromptKind`
    pub prompt_kind: Option<PromptKind>,
    /// `Last`
    pub last: Option<String>,
    /// `CommandAt`
    pub command_at: Option<i64>,
    /// `Pending`
    pub pending: Option<i64>,
    /// `AiTitle`
    pub ai_title: Option<String>,
    /// `CustomTitle`
    pub custom_title: Option<String>,
    /// `Sidecar`: `<sid>/custom-title.json`'s customTitle
    pub sidecar: Option<String>,
    /// `First`: the first real prompt, while nothing titles the chat
    pub first: Option<String>,
    /// `Mtime`: FileInfo.LastWriteTime, as its instant: a local DateTime
    /// keeps which of a repeated hour it is, so its ms are the instant's
    pub mtime: Option<Instant>,
    /// `TypedAt`: the newest typed prompt or command, a running max
    pub typed_at: Option<i64>,
    /// `Mode`
    pub mode: Option<String>,
    /// `ActiveAt`
    pub active_at: Option<i64>,
}

impl Default for TextEntry {
    fn default() -> Self {
        TextEntry {
            path: None,
            len: -1,
            line_end: 0,
            prompt: None,
            prompt_kind: None,
            last: None,
            command_at: None,
            pending: None,
            ai_title: None,
            custom_title: None,
            sidecar: None,
            first: None,
            mtime: None,
            typed_at: None,
            mode: None,
            active_at: None,
        }
    }
}

/// `$Ctx.Text` and `$Ctx.Missing`, by session id.
#[derive(Clone, Debug, Default)]
pub struct TextState {
    /// `$Ctx.Text`
    pub text: CiMap<TextEntry>,
    /// `$Ctx.Missing`: when a transcript was last looked for in vain;
    /// never pruned
    pub missing: CiMap<NaiveDateTime>,
}

/// One chat's background work, as
/// [Update-ChatOverlayBackground](src/overlay-data.ps1) returns it per sid.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BgInfo {
    /// `Count`: every open item, tasks too
    #[serde(alias = "Count")]
    pub count: i32,
    /// `Workflows`
    #[serde(alias = "Workflows")]
    pub workflows: i32,
    /// `Agents`
    #[serde(alias = "Agents")]
    pub agents: i32,
    /// `Shells`
    #[serde(alias = "Shells")]
    pub shells: i32,
    /// `Since`: the oldest open item's start, epoch ms
    #[serde(alias = "Since")]
    pub since: Option<i64>,
}

/// One of `$Ctx.Jobs`: `[pscustomobject]@{ Job; First }`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct JobView {
    /// `Job`: the job file as read
    #[serde(alias = "Job")]
    pub job: Value,
    /// `First`: the prompt's first line, `continue` for a continue
    #[serde(alias = "First")]
    pub first: String,
}

/// One tab [Read-ChatOpenTabs](src/overlay-data.ps1) lists.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OpenTab {
    /// `SessionId`
    #[serde(alias = "SessionId")]
    pub session_id: String,
    /// `Cwd`
    #[serde(alias = "Cwd")]
    pub cwd: String,
    /// `Label`
    #[serde(alias = "Label")]
    pub label: String,
    /// `Window`
    #[serde(alias = "Window")]
    pub window: String,
    /// `HostPid`: the extension host the file is named for
    #[serde(alias = "HostPid")]
    pub host_pid: u32,
    /// `Front`: some window's tab of the chat is in front, held a second
    /// in a focused window (extension.js lookFront)
    #[serde(alias = "Front")]
    pub front: bool,
    /// `Shared`: another open chat's tab has the label too, so which tab is
    /// this chat's is not known, nor whether it is in front
    #[serde(alias = "Shared")]
    pub shared: bool,
    /// `Provider`: a job's watch tab says `codex`, `antigravity` or
    /// `claude`; a Claude tab, empty
    #[serde(alias = "Provider")]
    pub provider: String,
    /// `Job`: the watch tab's job id, empty for a Claude tab
    #[serde(alias = "Job")]
    pub job: String,
    /// `State`: the job's state word
    #[serde(alias = "State")]
    pub state: String,
    /// `Title`: the job's title
    #[serde(alias = "Title")]
    pub title: String,
    /// `EndedAt`: epoch ms; None when the job has none or it is no whole
    /// number
    #[serde(alias = "EndedAt")]
    pub ended_at: Option<i64>,
}

/// One workspace folder a VS Code window has open, chat or no chat:
/// [Read-ChatOpenWindows](src/overlay-data.ps1)'s `@{ Window; Cwd }`. Kept
/// apart from [OpenTab]: it is no row, only a project's name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenWindow {
    /// `Window`: the window's title, as its host file says it
    pub window: String,
    /// `Cwd`: the folder's path, as the extension wrote it
    pub cwd: String,
}

/// One window's reload ask, as [Read-ChatReloadPending](src/chatrm.ps1)
/// gives it and `header.reload` carries it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ReloadAsk {
    /// `pid`
    pub pid: i32,
    /// `window`
    pub window: String,
    /// `id`: the newest ask's
    pub id: String,
    /// `state`
    pub state: String,
    /// `say`
    pub say: String,
    /// `text`
    pub text: String,
    /// `count`: open asks
    pub count: i32,
}

// A chat a limit cut off (`$Ctx.CutOff`), its background tasks, and one of
// `$Ctx.AutoStates`: moved to chatq-core's `autoscan`, which chatqd's auto scan
// uses too, and re-exported here at their old path.
pub use chatq_core::autoscan::cutoff::{CutOff, RestartTask};
pub use chatq_core::autoscan::state::AutoState;

/// A row as the snapshot carries it: [Get-ChatOverlayRows](src/overlay-data.ps1)'s
/// pscustomobject, its keys in their written order.
pub type Row = Map<String, Value>;

/// One of `recent` / `recentMore`, as
/// [Update-ChatOverlayRecent](src/overlay-data.ps1) builds it. `kind`,
/// `provider` and `status` are always `recent`, `claude`, `recent`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RecentRow {
    /// `key`: `recent:<id>`
    pub key: String,
    /// `project`
    pub project: String,
    /// `title`
    pub title: String,
    /// `sessionId`
    pub session_id: String,
    /// `cwd`
    pub cwd: String,
    /// `stateText`: the age, rewritten every pass
    pub state_text: String,
    /// `since`: epoch ms
    pub since: i64,
}

// ---------------------------------------------------------------- Ctx

/// [New-ChatOverlayContext](src/overlay-data.ps1)'s caches, one per area;
/// each area's type is in its own file.
#[derive(Default)]
pub struct Ctx {
    /// `Registry`
    pub registry: crate::registry::RegistryCache,
    /// `Alive`, `PidSig`, `AliveAt`
    pub live: crate::registry::LiveState,
    /// `Text`, `Missing`
    pub text: TextState,
    /// `Tabs`, `TabsAt`, and the open-tabs `ChatHostFilesSeen`
    pub tabs: crate::tabs::TabsCache,
    /// the windows' VS Code tasks, the Rust host's own ([crate::tasks])
    pub tasks: crate::tasks::TaskState,
    /// Copilot CLI's open chats, the Rust host's own ([crate::copilot_cli])
    pub copilot: crate::copilot_cli::CopilotState,
    /// VS Code's local Copilot chats, the Rust host's own
    /// ([crate::copilot_chat])
    pub copilot_chat: crate::copilot_chat::CopilotChatState,
    /// `Background`, and the process-wide agent and shell caches
    pub background: crate::background::BackgroundCache,
    /// the foreground agents, the Rust host's own ([crate::daemons])
    pub foreground: crate::daemons::Foreground,
    /// Codex's open chats, the Rust host's own ([crate::codex_live])
    pub codex: crate::codex_live::CodexState,
    /// Antigravity's open chats, the Rust host's own ([crate::agy_live])
    pub agy: crate::agy_live::AgyState,
    /// each chat's context and branch, the Rust host's own
    /// ([crate::context])
    pub context: crate::context::ContextCache,
    /// which chats at work have gone quiet, the Rust host's own
    /// ([crate::quiet])
    pub quiet: crate::quiet::QuietState,
    /// the pickup log and the same-file mark's reader, the Rust host's own
    /// ([crate::actions_feed])
    pub feed: crate::actions_feed::Feed,
    /// `Jobs`, `JobsSig`, `Blocks`, `BlocksAt`, `Answered`
    pub queue: crate::queue::QueueCache,
    /// `Cache`, `CacheStamp`, `CacheAt`, `Codex`, `CodexFiles`,
    /// `CodexListAt`, `CodexStamp`, `CodexAt`: usage's file side
    pub usage: crate::usage::UsageCache,
    /// `Unread`, `LastStatus`, `Chains`
    pub unread: crate::unread::UnreadState,
    /// the chats snoozed from the row menu, and their file: set only by the
    /// host ([crate::snooze])
    pub snooze: crate::snooze::SnoozeState,
    /// the chats whose last turn you stopped, the Rust host's own
    /// ([crate::stops])
    pub stops: crate::stops::StopState,
    /// `Reloads`, `ReloadsAt`, `ReloadAnswered`, `ReloadSeen`, and the
    /// reload-pending `ChatHostFilesSeen`
    pub reloads: crate::reloads::ReloadState,
    /// `SumsAt`, `Sums`: the process listing leaks and memory share
    pub sums: crate::memory::SumsState,
    /// `LeakAt`, `LeakSamples`, `Leaks`, `LeakToldAt`, `LeakNews`
    pub leaks: crate::leaks::LeakState,
    /// `MemLow`, `MemAt`, `MemTopAt`, `MemSaid`, `MemToldAt`, `MemNews`
    pub mem: crate::memory::MemState,
    /// the host's own `header.sys` and its read cadence ([crate::sysinfo])
    pub sys: crate::sysinfo::SysState,
    /// `Recent`, `RecentMore` and their caches
    pub recent: crate::recent::RecentState,
    /// `CutScan`, `CutCache` and the look's cadence: the native look's
    /// ([crate::cutoff]), which only the shadow turns on
    pub cut: crate::cutoff::CutState,
    /// `RestartScan`, `RestartCache` and the fields PowerShell keeps in the
    /// notes it reads ([crate::restarts])
    pub restart: crate::restarts::RestartState,
    /// `Config`, as the shadow follows PowerShell's
    pub config: crate::cycle::ConfigWatch,
    /// `AutoMarkers`, `AutoEnded`, `AutoStates` and Get-ChatqAutoConfig's
    /// cache: the native look's ([crate::autostate]), which only the shadow
    /// turns on
    pub auto: crate::autostate::AutoCtx,
    /// `Watcher`, `WatcherAt`
    pub watcher: crate::watch::Word,
    /// `AskState`, `AskDue`: the reset ask's answered marks and timer
    /// ([crate::ask]), the native look's
    pub ask: crate::ask::AskCtx,
    /// `HostWork`, and where its notes go
    pub hostwork: crate::hostwork::State,
    /// `WantPhone`, `PhoneCfg`, `PhoneSeen`
    pub alerts: crate::alerts::State,
    /// what was last sent to PowerShell's look-queue step, and the
    /// `not queued` lines said ([crate::lookqueue])
    pub lookq: crate::lookqueue::Guard,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passs_monotonic_ms_does_not_follow_the_clock_it_was_given() {
        let now = chrono::Utc::now();
        let a = Pass::start(now, Zone::Local);
        let b = Pass::start(now - chrono::TimeDelta::days(1), Zone::Local);
        let c = Pass::start(now + chrono::TimeDelta::days(1), Zone::Local);
        assert!(a.mono_ms >= 0 && a.mono_ms <= b.mono_ms && b.mono_ms <= c.mono_ms);
        assert!(c.mono_ms - a.mono_ms < 60_000);
    }
}
