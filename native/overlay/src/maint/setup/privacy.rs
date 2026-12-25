// The catalog of privacy and update items, and the reads of them
// (docs/maintenance-spec.md 7.1, step 2.5). Together they are every value
// `VSCode_init.py`'s `privacy()` sets, plus the update policy; each item is
// an id, its words, its scope and its values. Step 4.1 adds the state of an
// item against what is chosen ([check]) and the writes ([apply]): the old
// values go out as rows for `backup.json` (spec 5.4, Q8), recorded and not
// undone. Who may write, the plan and the UAC child are 4.2's.
//
// What this machine has is read through a [Machine] and written through a
// [Writer], so the rules are tested over a table of values and a PC's
// registry and services are touched only by [System] and [SystemWriter] (a
// Tier 1 check, never a Tier 0 one: no test writes the real registry or
// changes a real service). PlatformIO's own command goes through the
// [Runner] seam.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::maint::run::{Cmd, Runner};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    User,
    Machine,
}

impl Scope {
    pub fn word(self) -> &'static str {
        match self {
            Scope::User => "user",
            Scope::Machine => "machine",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hive {
    Cu,
    Lm,
}

/// A value as wanted: a DWORD, or a string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    D(u32),
    S(&'static str),
}

/// A value as read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Val {
    D(u32),
    S(String),
    /// a value of another registry type (`expand_sz`, `qword`, `binary`...),
    /// its type's name and its data as text: it never stands as wanted, and
    /// it is kept whole when it is written over
    Other(String, String),
}

impl Want {
    fn is(self, v: &Val) -> bool {
        match (self, v) {
            (Want::D(a), Val::D(b)) => a == *b,
            (Want::S(a), Val::S(b)) => a.eq_ignore_ascii_case(b),
            _ => false,
        }
    }
}

pub struct Reg {
    pub hive: Hive,
    pub key: &'static str,
    pub name: &'static str,
    pub want: Want,
}

pub struct Item {
    pub id: &'static str,
    pub words: &'static str,
    pub scope: Scope,
    pub regs: &'static [Reg],
    /// services that are to be disabled and stopped
    pub services: &'static [&'static str],
    /// PlatformIO's telemetry, off
    pub pio: bool,
}

const fn cu(key: &'static str, name: &'static str, want: Want) -> Reg {
    Reg {
        hive: Hive::Cu,
        key,
        name,
        want,
    }
}

const fn lm(key: &'static str, name: &'static str, want: Want) -> Reg {
    Reg {
        hive: Hive::Lm,
        key,
        name,
        want,
    }
}

const CDM: &str = r"Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
const SEARCH: &str = r"Software\Microsoft\Windows\CurrentVersion\SearchSettings";

/// The update item's id: its values are `updatePolicy` in choices.json too.
pub const UPDATE_ITEM: &str = chatq_core::setupchoices::UPDATE_ITEM;

pub static CATALOG: &[Item] = &[
    Item {
        id: "env-dotnet-telemetry",
        words: ".NET CLI sends no telemetry",
        scope: Scope::User,
        regs: &[cu(
            "Environment",
            "DOTNET_CLI_TELEMETRY_OPTOUT",
            Want::S("1"),
        )],
        services: &[],
        pio: false,
    },
    Item {
        id: "env-powershell-telemetry",
        words: "PowerShell 7 sends no telemetry",
        scope: Scope::User,
        regs: &[cu(
            "Environment",
            "POWERSHELL_TELEMETRY_OPTOUT",
            Want::S("1"),
        )],
        services: &[],
        pio: false,
    },
    Item {
        id: "diagnostic-data",
        words: "Diagnostic data at its minimum (Home keeps \"Required\" whatever it says)",
        scope: Scope::Machine,
        regs: &[
            lm(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection",
                "AllowTelemetry",
                Want::D(0),
            ),
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\DataCollection",
                "AllowTelemetry",
                Want::D(0),
            ),
        ],
        services: &[],
        pio: false,
    },
    Item {
        id: "tailored-experiences",
        words: "No tips and ads from your diagnostic data",
        scope: Scope::User,
        regs: &[cu(
            r"Software\Microsoft\Windows\CurrentVersion\Privacy",
            "TailoredExperiencesWithDiagnosticDataEnabled",
            Want::D(0),
        )],
        services: &[],
        pio: false,
    },
    Item {
        id: "advertising-id",
        words: "No advertising ID",
        scope: Scope::User,
        regs: &[cu(
            r"Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo",
            "Enabled",
            Want::D(0),
        )],
        services: &[],
        pio: false,
    },
    Item {
        id: "feedback-prompts",
        words: "Windows never asks for feedback",
        scope: Scope::User,
        regs: &[cu(
            r"Software\Microsoft\Siuf\Rules",
            "NumberOfSIUFInPeriod",
            Want::D(0),
        )],
        services: &[],
        pio: false,
    },
    Item {
        id: "inking-typing",
        words: "Typing and inking are not sent to improve Windows",
        scope: Scope::User,
        regs: &[
            cu(r"Software\Microsoft\Input\TIPC", "Enabled", Want::D(0)),
            cu(
                r"Software\Microsoft\InputPersonalization",
                "RestrictImplicitInkCollection",
                Want::D(1),
            ),
            cu(
                r"Software\Microsoft\InputPersonalization",
                "RestrictImplicitTextCollection",
                Want::D(1),
            ),
        ],
        services: &[],
        pio: false,
    },
    Item {
        id: "app-launch-tracking",
        words: "Start does not track the apps you open",
        scope: Scope::User,
        regs: &[cu(
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced",
            "Start_TrackProgs",
            Want::D(0),
        )],
        services: &[],
        pio: false,
    },
    Item {
        id: "language-list",
        words: "Websites do not see your language list",
        scope: Scope::User,
        regs: &[cu(
            r"Control Panel\International\User Profile",
            "HttpAcceptLanguageOptOut",
            Want::D(1),
        )],
        services: &[],
        pio: false,
    },
    Item {
        id: "suggested-content",
        words: "No suggested content, Start suggestions or silently installed apps",
        scope: Scope::User,
        regs: &[
            cu(CDM, "SubscribedContent-338393Enabled", Want::D(0)),
            cu(CDM, "SubscribedContent-353694Enabled", Want::D(0)),
            cu(CDM, "SubscribedContent-353696Enabled", Want::D(0)),
            cu(CDM, "SubscribedContent-338389Enabled", Want::D(0)),
            cu(CDM, "SystemPaneSuggestionsEnabled", Want::D(0)),
            cu(CDM, "SilentInstalledAppsEnabled", Want::D(0)),
        ],
        services: &[],
        pio: false,
    },
    Item {
        id: "finish-setup-nag",
        words: "No \"finish setting up your device\" screen",
        scope: Scope::User,
        regs: &[cu(
            r"Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement",
            "ScoobeSystemSettingEnabled",
            Want::D(0),
        )],
        services: &[],
        pio: false,
    },
    Item {
        id: "search-cloud",
        words: "Start search stays on this PC (sign out once)",
        scope: Scope::User,
        regs: &[
            cu(SEARCH, "IsDynamicSearchBoxEnabled", Want::D(0)),
            cu(SEARCH, "IsMSACloudSearchEnabled", Want::D(0)),
            cu(SEARCH, "IsAADCloudSearchEnabled", Want::D(0)),
            cu(
                r"Software\Policies\Microsoft\Windows\Explorer",
                "DisableSearchBoxSuggestions",
                Want::D(1),
            ),
        ],
        services: &[],
        pio: false,
    },
    Item {
        id: "activity-history",
        words: "No activity history kept or sent",
        scope: Scope::Machine,
        regs: &[
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\System",
                "PublishUserActivities",
                Want::D(0),
            ),
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\System",
                "UploadUserActivities",
                Want::D(0),
            ),
        ],
        services: &[],
        pio: false,
    },
    Item {
        id: "location",
        words: "Location off for apps, not synced",
        scope: Scope::Machine,
        regs: &[
            lm(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location",
                "Value",
                Want::S("Deny"),
            ),
            lm(
                r"SOFTWARE\Microsoft\MdmCommon\SettingValues",
                "LocationSyncEnabled",
                Want::D(0),
            ),
        ],
        services: &[],
        pio: false,
    },
    Item {
        id: "error-reporting",
        words: "No error reports sent",
        scope: Scope::Machine,
        regs: &[lm(
            r"SOFTWARE\Microsoft\Windows\Windows Error Reporting",
            "Disabled",
            Want::D(1),
        )],
        services: &["WerSvc"],
        pio: false,
    },
    Item {
        id: "telemetry-services",
        words: "The telemetry services off",
        scope: Scope::Machine,
        regs: &[],
        services: &["DiagTrack", "dmwappushservice"],
        pio: false,
    },
    Item {
        id: "platformio-telemetry",
        words: "PlatformIO sends no telemetry",
        scope: Scope::User,
        regs: &[],
        services: &[],
        pio: true,
    },
    Item {
        id: UPDATE_ITEM,
        words: "Windows Update downloads updates but installs them, security updates included, only when you choose to; no restart while you are signed in. Some Windows 11 builds (24H2 and later) are reported to ignore part of this policy",
        scope: Scope::Machine,
        regs: &[
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU",
                "AUOptions",
                Want::D(3),
            ),
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU",
                "NoAutoUpdate",
                Want::D(0),
            ),
            lm(
                r"SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU",
                "NoAutoRebootWithLoggedOnUsers",
                Want::D(1),
            ),
        ],
        services: &[],
        pio: false,
    },
];

/// The item with this id.
pub fn find(id: &str) -> Option<&'static Item> {
    CATALOG.iter().find(|i| i.id == id)
}

/// A service as this machine has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Svc {
    /// not on this Windows: counts as as chosen
    Absent,
    Is {
        disabled: bool,
        stopped: bool,
    },
    /// it could not be read
    Unreadable,
}

/// What a machine says of itself.
pub trait Machine {
    fn reg(&self, hive: Hive, key: &str, name: &str) -> Option<Val>;
    fn service(&self, name: &str) -> Svc;
    /// PlatformIO's telemetry is off; None when PlatformIO is not there.
    fn pio_telemetry_off(&self) -> Option<bool>;
}

/// Whether every value of the item stands as wanted here. A service not on
/// this Windows counts as chosen; PlatformIO not there does not stand.
pub fn stands(item: &Item, m: &dyn Machine) -> bool {
    item.regs
        .iter()
        .all(|r| m.reg(r.hive, r.key, r.name).is_some_and(|v| r.want.is(&v)))
        && item.services.iter().all(|s| match m.service(s) {
            Svc::Absent => true,
            Svc::Is { disabled, stopped } => disabled && stopped,
            Svc::Unreadable => false,
        })
        && (!item.pio || m.pio_telemetry_off() == Some(true))
}

/// The ids of the items that stand here, in the catalog's order.
pub fn standing(m: &dyn Machine) -> Vec<&'static str> {
    CATALOG
        .iter()
        .filter(|i| stands(i, m))
        .map(|i| i.id)
        .collect()
}

// ---- state: an item against what is chosen --------------------------------

/// Where an item stands against the values it wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// every value stands (a service not on this Windows counts)
    AsChosen,
    /// a value is there and is another one
    Differs,
    /// nothing differs, but a value is not set yet (or PlatformIO is not there)
    Absent,
    /// it could not be read
    Unknown,
    /// a row that only says something (Check's other-hook note): nothing to
    /// change, nothing to apply
    Note,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::AsChosen => "as chosen",
            State::Differs => "differs",
            State::Absent => "absent",
            State::Unknown => "unknown",
            State::Note => "note",
        }
    }
}

/// One value of an item: how it stands, and the words for what is there
/// and for what is wanted.
struct Part {
    state: State,
    now: String,
    wanted: String,
}

fn val_text(v: &Val) -> String {
    match v {
        Val::D(d) => d.to_string(),
        Val::S(s) => s.clone(),
        Val::Other(kind, data) => format!("({kind}) {data}"),
    }
}

fn want_text(w: Want) -> String {
    match w {
        Want::D(d) => d.to_string(),
        Want::S(s) => s.to_string(),
    }
}

fn svc_text(disabled: bool, stopped: bool) -> String {
    format!(
        "{}, {}",
        if disabled { "disabled" } else { "enabled" },
        if stopped { "stopped" } else { "running" }
    )
}

fn parts(item: &Item, m: &dyn Machine) -> Vec<Part> {
    let mut out = Vec::new();
    for r in item.regs {
        let (state, now) = match m.reg(r.hive, r.key, r.name) {
            None => (State::Absent, format!("{} = (not set)", r.name)),
            Some(v) if r.want.is(&v) => (State::AsChosen, format!("{} = {}", r.name, val_text(&v))),
            Some(v) => (State::Differs, format!("{} = {}", r.name, val_text(&v))),
        };
        out.push(Part {
            state,
            now,
            wanted: format!("{} = {}", r.name, want_text(r.want)),
        });
    }
    for s in item.services {
        let wanted = format!("{s}: {}", svc_text(true, true));
        let (state, now) = match m.service(s) {
            Svc::Absent => (State::AsChosen, format!("{s}: not on this PC")),
            Svc::Is { disabled, stopped } if disabled && stopped => (
                State::AsChosen,
                format!("{s}: {}", svc_text(disabled, stopped)),
            ),
            Svc::Is { disabled, stopped } => (
                State::Differs,
                format!("{s}: {}", svc_text(disabled, stopped)),
            ),
            Svc::Unreadable => (State::Unknown, format!("{s}: could not be read")),
        };
        out.push(Part { state, now, wanted });
    }
    if item.pio {
        let (state, now) = match m.pio_telemetry_off() {
            Some(true) => (State::AsChosen, "telemetry = off".to_string()),
            Some(false) => (State::Differs, "telemetry = on".to_string()),
            None => (State::Absent, "PlatformIO is not installed".to_string()),
        };
        out.push(Part {
            state,
            now,
            wanted: "telemetry = off".to_string(),
        });
    }
    out
}

/// A Windows build from which the update policy may be ignored in part.
const UPDATE_IGNORED_FROM: u32 = 26100;

/// One chosen item as Check shows it: `{"id","text","scope","chosen":true,
/// "state","now","wanted"}` (spec 7.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub id: &'static str,
    pub text: &'static str,
    pub scope: Scope,
    pub state: State,
    pub now: String,
    pub wanted: String,
}

impl Check {
    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "text": self.text,
            "scope": self.scope.word(),
            "chosen": true,
            "state": self.state.word(),
            "now": self.now,
            "wanted": self.wanted,
        })
    }
}

/// The item's state: differs before unknown before absent before as chosen.
/// Only the values that are not as wanted are named in *now* and *wanted*
/// (all of them when none differ). The update policy, set, says on build
/// 26100 and later that the system may ignore part of it: the effect cannot
/// be read back, so Check reads only the registry (spec 7.1).
pub fn check(item: &'static Item, m: &dyn Machine) -> Check {
    let ps = parts(item, m);
    let state = [State::Differs, State::Unknown, State::Absent]
        .into_iter()
        .find(|s| ps.iter().any(|p| p.state == *s))
        .unwrap_or(State::AsChosen);
    let named: Vec<&Part> = ps
        .iter()
        .filter(|p| state == State::AsChosen || p.state != State::AsChosen)
        .collect();
    let join = |f: fn(&Part) -> &String| {
        named
            .iter()
            .map(|p| f(p).as_str())
            .collect::<Vec<_>>()
            .join("; ")
    };
    let mut now = join(|p| &p.now);
    if item.id == UPDATE_ITEM && state == State::AsChosen {
        let build = m
            .reg(
                Hive::Lm,
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
                "CurrentBuildNumber",
            )
            .and_then(|v| val_text(&v).trim().parse::<u32>().ok());
        if build.is_some_and(|b| b >= UPDATE_IGNORED_FROM) {
            now = "set; this Windows build may ignore part of it".to_string();
        }
    }
    Check {
        id: item.id,
        text: item.words,
        scope: item.scope,
        state,
        now,
        wanted: join(|p| &p.wanted),
    }
}

/// Check of the chosen ids, in the catalog's order. Only a chosen item is
/// read; an id the catalog does not hold is left out.
pub fn check_chosen(chosen: &[String], m: &dyn Machine) -> Vec<Check> {
    CATALOG
        .iter()
        .filter(|i| chosen.iter().any(|c| c == i.id))
        .map(|i| check(i, m))
        .collect()
}

// ---- this machine ---------------------------------------------------------

/// The real machine: the registry through `RegGetValueW`, the services
/// through the service manager, PlatformIO's settings file under the home.
pub struct System {
    pub home: PathBuf,
}

impl Machine for System {
    fn reg(&self, hive: Hive, key: &str, name: &str) -> Option<Val> {
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_VALUE_TYPE, RRF_NOEXPAND, RRF_RT_ANY,
            RegGetValueW,
        };
        use windows::core::HSTRING;

        let hive = match hive {
            Hive::Cu => HKEY_CURRENT_USER,
            Hive::Lm => HKEY_LOCAL_MACHINE,
        };
        let (key, name) = (HSTRING::from(key), HSTRING::from(name));
        // any type, a REG_EXPAND_SZ as it is stored: a value of another type
        // is a value that is there, not one that is not
        let flags = RRF_RT_ANY | RRF_NOEXPAND;
        let mut kind = REG_VALUE_TYPE(0);
        let mut bytes = 0u32;
        // SAFETY: the sizes are the buffers' own; nothing is kept past the call.
        let r = unsafe {
            RegGetValueW(
                hive,
                &key,
                &name,
                flags,
                Some(&mut kind),
                None,
                Some(&mut bytes),
            )
        };
        if r != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u8; bytes as usize + 2];
        let mut size = bytes;
        // SAFETY: as above; `buf` holds `size` bytes and two more.
        let r = unsafe {
            RegGetValueW(
                hive,
                &key,
                &name,
                flags,
                Some(&mut kind),
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if r != ERROR_SUCCESS {
            return None;
        }
        Some(val_of(kind.0, &buf[..(size as usize).min(buf.len())]))
    }

    fn service(&self, name: &str) -> Svc {
        use windows::Win32::Foundation::ERROR_SERVICE_DOES_NOT_EXIST;
        use windows::Win32::System::Services::{
            CloseServiceHandle, OpenSCManagerW, OpenServiceW, QUERY_SERVICE_CONFIGW,
            QueryServiceConfigW, QueryServiceStatus, SC_MANAGER_CONNECT, SERVICE_DISABLED,
            SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS, SERVICE_STATUS, SERVICE_STOPPED,
        };
        use windows::core::HSTRING;

        // SAFETY: each handle opened is closed before return; the buffers are
        // the calls' own and sized as they ask.
        unsafe {
            let Ok(scm) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else {
                return Svc::Unreadable;
            };
            let svc = match OpenServiceW(
                scm,
                &HSTRING::from(name),
                SERVICE_QUERY_CONFIG | SERVICE_QUERY_STATUS,
            ) {
                Ok(s) => s,
                Err(e) => {
                    let _ = CloseServiceHandle(scm);
                    return if e.code() == ERROR_SERVICE_DOES_NOT_EXIST.to_hresult() {
                        Svc::Absent
                    } else {
                        Svc::Unreadable
                    };
                }
            };
            let mut need = 0u32;
            let _ = QueryServiceConfigW(svc, None, 0, &mut need);
            let mut buf = vec![0u64; (need as usize).div_ceil(8) + 1];
            let cfg = buf.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
            let disabled = QueryServiceConfigW(svc, Some(cfg), (buf.len() * 8) as u32, &mut need)
                .ok()
                .map(|()| (*cfg).dwStartType == SERVICE_DISABLED);
            let mut st = SERVICE_STATUS::default();
            let stopped = QueryServiceStatus(svc, &mut st)
                .ok()
                .map(|()| st.dwCurrentState == SERVICE_STOPPED);
            let _ = CloseServiceHandle(svc);
            let _ = CloseServiceHandle(scm);
            match (disabled, stopped) {
                (Some(disabled), Some(stopped)) => Svc::Is { disabled, stopped },
                _ => Svc::Unreadable,
            }
        }
    }

    fn pio_telemetry_off(&self) -> Option<bool> {
        let pio = pio_exe(&self.home);
        if !pio.is_file() {
            return None;
        }
        // PlatformIO stores a setting only once it was changed, and its
        // telemetry is on until then: no file or no key is on
        let off = std::fs::read(self.home.join(".platformio").join("appstate.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| {
                v.pointer("/settings/enable_telemetry")
                    .map(|t| t == &serde_json::Value::Bool(false) || t == "No")
            });
        Some(off.unwrap_or(false))
    }
}

/// A value read from its registry type (`REG_*`) and its bytes: a DWORD and a
/// string as `Val::D` and `Val::S`, any other type as `Val::Other` (a
/// REG_EXPAND_SZ's text as stored, the rest as hex).
fn val_of(kind: u32, data: &[u8]) -> Val {
    let text = || {
        let wide: Vec<u16> = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&c| c != 0)
            .collect();
        String::from_utf16_lossy(&wide)
    };
    let hex = || data.iter().map(|b| format!("{b:02x}")).collect::<String>();
    match kind {
        4 => match data.get(..4).and_then(|b| <[u8; 4]>::try_from(b).ok()) {
            Some(b) => Val::D(u32::from_le_bytes(b)),
            None => Val::Other("dword".into(), hex()),
        },
        1 => Val::S(text()),
        2 => Val::Other("expand_sz".into(), text()),
        3 => Val::Other("binary".into(), hex()),
        7 => Val::Other("multi_sz".into(), hex()),
        11 => Val::Other("qword".into(), hex()),
        0 => Val::Other("none".into(), hex()),
        k => Val::Other(format!("type {k}"), hex()),
    }
}

// ---- the writes -----------------------------------------------------------

/// PlatformIO's own `pio.exe` under a home.
pub fn pio_exe(home: &Path) -> PathBuf {
    home.join(".platformio")
        .join("penv")
        .join("Scripts")
        .join("pio.exe")
}

/// What a machine is told to change. The registry and the services are the
/// real machine's only through [SystemWriter]; PlatformIO is a child run
/// through the [Runner].
pub trait Writer {
    /// Creates the key if it is not there and sets the value (a DWORD, or a
    /// REG_SZ string, as the script's `SetValueEx` kinds).
    fn set_reg(&self, hive: Hive, key: &str, name: &str, want: Want) -> Result<(), String>;
    /// The service disabled and stopped.
    fn disable_service(&self, name: &str) -> Result<(), String>;
    /// After a user variable was written: the "Environment" broadcast
    /// `setx` makes, so programs started later see it.
    fn broadcast_env(&self);
}

/// A value as it was, before Apply wrote over it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Old {
    Reg {
        hive: Hive,
        key: String,
        name: String,
        /// None: the value was not there
        before: Option<Val>,
    },
    Service {
        name: String,
        before: Svc,
    },
    /// PlatformIO's telemetry: `Some(true)` was off
    Pio {
        before: Option<bool>,
    },
}

impl Old {
    /// The row of `backup.json`. A registry value is the `registry` shape
    /// of spec 5.4: `{"key","name","before":{"type","data"}|null}`; a
    /// service or PlatformIO is a row of `others`, for the user to read.
    pub fn json(&self) -> Value {
        match self {
            Old::Reg {
                hive,
                key,
                name,
                before,
            } => json!({
                "key": format!("{}\\{key}", match hive { Hive::Cu => "HKCU", Hive::Lm => "HKLM" }),
                "name": name,
                "before": before.as_ref().map(|v| match v {
                    Val::D(d) => json!({"type": "dword", "data": d}),
                    Val::S(s) => json!({"type": "sz", "data": s}),
                    Val::Other(kind, data) => json!({"type": kind, "data": data}),
                }),
            }),
            Old::Service { name, before } => json!({
                "service": name,
                "before": match before {
                    Svc::Is { disabled, stopped } => json!(svc_text(*disabled, *stopped)),
                    Svc::Absent => json!("not on this PC"),
                    Svc::Unreadable => json!("could not be read"),
                },
            }),
            Old::Pio { before } => json!({
                "platformio": "enable_telemetry",
                "before": match before {
                    Some(true) => json!("off"),
                    Some(false) => json!("on"),
                    None => Value::Null,
                },
            }),
        }
    }
}

/// What writing one item did: whether every value went in, why not, and the
/// old values of what was written over (the item's `elevated-result.json`
/// entry, spec 5.5, is `json()`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    pub id: &'static str,
    pub ok: bool,
    pub why: Option<String>,
    pub before: Vec<Old>,
}

impl Applied {
    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "ok": self.ok,
            "why": self.why,
            "before": self.before.iter().map(Old::json).collect::<Vec<_>>(),
        })
    }
}

/// A user variable lives in `HKCU\Environment`.
fn is_env(r: &Reg) -> bool {
    r.hive == Hive::Cu && r.key == "Environment"
}

/// `pio settings set enable_telemetry No`, as the script runs it.
fn pio_off(runner: &dyn Runner, home: &Path) -> Result<(), String> {
    let exe = pio_exe(home).to_string_lossy().into_owned();
    if runner.find(&exe).is_none() {
        return Err("PlatformIO is not installed yet; apply again after installing it".into());
    }
    let cmd = Cmd::new(&exe, &["settings", "set", "enable_telemetry", "No"])
        .timeout(std::time::Duration::from_secs(60));
    match runner.run(&cmd) {
        Ok(ran) if ran.ok() => Ok(()),
        Ok(ran) if ran.timed_out => Err("pio did not answer in time".into()),
        Ok(ran) => Err(format!(
            "pio exited with code {}: {}",
            ran.code.map_or("none".to_string(), |c| c.to_string()),
            ran.stderr.trim()
        )),
        Err(e) => Err(format!("pio could not be run: {e}")),
    }
}

/// The old value of a registry value that is to be written over; None when it
/// stands as wanted.
fn reg_old(r: &Reg, m: &dyn Machine) -> Option<Old> {
    let now = m.reg(r.hive, r.key, r.name);
    if now.as_ref().is_some_and(|v| r.want.is(v)) {
        return None;
    }
    Some(Old::Reg {
        hive: r.hive,
        key: r.key.to_string(),
        name: r.name.to_string(),
        before: now,
    })
}

/// The old state of a service that is to be disabled and stopped; None when
/// it is not on this Windows or is so already.
fn svc_old(name: &str, m: &dyn Machine) -> Option<Old> {
    match m.service(name) {
        Svc::Absent
        | Svc::Is {
            disabled: true,
            stopped: true,
        } => None,
        now => Some(Old::Service {
            name: name.to_string(),
            before: now,
        }),
    }
}

/// PlatformIO's old setting when its telemetry is on; None when it is off, or
/// PlatformIO is not there (it has nothing to write).
fn pio_old(m: &dyn Machine) -> Option<Old> {
    (m.pio_telemetry_off() == Some(false)).then_some(Old::Pio {
        before: Some(false),
    })
}

/// What writing the item would write over, in the order it is written: the
/// old values that go into `backup.json` before the first write.
pub fn olds(item: &Item, m: &dyn Machine) -> Vec<Old> {
    let mut v: Vec<Old> = item.regs.iter().filter_map(|r| reg_old(r, m)).collect();
    v.extend(item.services.iter().filter_map(|s| svc_old(s, m)));
    if item.pio {
        v.extend(pio_old(m));
    }
    v
}

/// Whether writing the item changes anything: a value that does not stand, a
/// service not disabled and stopped (or one that could not be read), PlatformIO
/// there with its telemetry on. PlatformIO not being there is nothing to
/// write (it is *absent* in Check, and applies when it is installed).
pub fn to_write(item: &Item, m: &dyn Machine) -> bool {
    !olds(item, m).is_empty()
}

/// Writes what an item wants and does not have yet, one value after another:
/// a failure is kept and the rest still go in. The old value of each thing
/// written over is in `before` (the caller has kept them already: [olds]).
/// `wrote_env` is set when a user variable went in.
fn write_item(
    item: &'static Item,
    m: &dyn Machine,
    w: &dyn Writer,
    runner: &dyn Runner,
    home: &Path,
    wrote_env: &mut bool,
) -> Applied {
    let mut before = Vec::new();
    let mut why: Vec<String> = Vec::new();
    for r in item.regs {
        let Some(old) = reg_old(r, m) else { continue };
        before.push(old);
        match w.set_reg(r.hive, r.key, r.name, r.want) {
            Ok(()) => *wrote_env |= is_env(r),
            Err(e) => why.push(format!("{}: {e}", r.name)),
        }
    }
    for s in item.services {
        let Some(old) = svc_old(s, m) else { continue };
        before.push(old);
        if let Err(e) = w.disable_service(s) {
            why.push(format!("{s}: {e}"));
        }
    }
    if item.pio
        && let Some(old) = pio_old(m)
    {
        before.push(old);
        if let Err(e) = pio_off(runner, home) {
            why.push(format!("PlatformIO: {e}"));
        }
    }
    Applied {
        id: item.id,
        ok: why.is_empty(),
        why: (!why.is_empty()).then(|| why.join("; ")),
        before,
    }
}

/// Writes each item, then broadcasts the environment once if a user variable
/// went in. Who may write (a machine item needs an administrator) and the
/// plan before it are the caller's (4.2): a machine write refused here is
/// that item's `why`.
pub fn apply(
    items: &[&'static Item],
    m: &dyn Machine,
    w: &dyn Writer,
    runner: &dyn Runner,
    home: &Path,
) -> Vec<Applied> {
    let mut wrote_env = false;
    let done = items
        .iter()
        .map(|i| write_item(i, m, w, runner, home, &mut wrote_env))
        .collect();
    if wrote_env {
        w.broadcast_env();
    }
    done
}

// ---- the real writer ------------------------------------------------------

/// The real machine's registry and services. Nothing but the tool's own run
/// ever builds one: no test does (they write through a fake).
pub struct SystemWriter;

fn win_message(code: u32) -> String {
    windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(code))
        .message()
        .trim()
        .to_string()
}

impl Writer for SystemWriter {
    fn set_reg(&self, hive: Hive, key: &str, name: &str, want: Want) -> Result<(), String> {
        use windows::Win32::Foundation::ERROR_SUCCESS;
        use windows::Win32::System::Registry::{
            HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_DWORD,
            REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW, RegSetValueExW,
        };
        use windows::core::{HSTRING, PCWSTR};

        let root = match hive {
            Hive::Cu => HKEY_CURRENT_USER,
            Hive::Lm => HKEY_LOCAL_MACHINE,
        };
        let (kind, bytes): (_, Vec<u8>) = match want {
            Want::D(d) => (REG_DWORD, d.to_le_bytes().to_vec()),
            Want::S(s) => (
                REG_SZ,
                s.encode_utf16()
                    .chain(std::iter::once(0))
                    .flat_map(u16::to_le_bytes)
                    .collect(),
            ),
        };
        let mut h = HKEY::default();
        // SAFETY: `h` is this call's own; it is closed below once opened, and
        // `bytes` outlives the set.
        unsafe {
            let r = RegCreateKeyExW(
                root,
                &HSTRING::from(key),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut h,
                None,
            );
            if r != ERROR_SUCCESS {
                return Err(win_message(r.0));
            }
            let r = RegSetValueExW(h, &HSTRING::from(name), None, kind, Some(&bytes));
            let _ = RegCloseKey(h);
            if r != ERROR_SUCCESS {
                return Err(win_message(r.0));
            }
        }
        Ok(())
    }

    fn disable_service(&self, name: &str) -> Result<(), String> {
        use windows::Win32::System::Services::{
            CloseServiceHandle, OpenSCManagerW, OpenServiceW, SC_MANAGER_CONNECT,
            SERVICE_CHANGE_CONFIG, SERVICE_QUERY_STATUS, SERVICE_STOP,
        };
        use windows::core::HSTRING;

        // SAFETY: each handle opened is closed before return.
        unsafe {
            let scm = OpenSCManagerW(None, None, SC_MANAGER_CONNECT).map_err(|e| e.message())?;
            let svc = match OpenServiceW(
                scm,
                &HSTRING::from(name),
                SERVICE_CHANGE_CONFIG | SERVICE_STOP | SERVICE_QUERY_STATUS,
            ) {
                Ok(s) => s,
                Err(e) => {
                    let _ = CloseServiceHandle(scm);
                    return Err(e.message());
                }
            };
            let r = disable_and_stop(svc);
            let _ = CloseServiceHandle(svc);
            let _ = CloseServiceHandle(scm);
            r
        }
    }

    fn broadcast_env(&self) {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{
            HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
        };
        use windows::core::w;

        // SAFETY: the string is a static; a window that does not answer in
        // two seconds is skipped.
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(w!("Environment").as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                2000,
                None,
            );
        }
    }
}

/// `sc config <svc> start= disabled`, then `sc stop <svc>` and a wait of a
/// few seconds for it to be stopped (Check reads the state straight after).
///
/// # Safety
/// `svc` is an open service handle with the change-config, stop and
/// query-status rights.
unsafe fn disable_and_stop(svc: windows::Win32::System::Services::SC_HANDLE) -> Result<(), String> {
    use windows::Win32::Foundation::ERROR_SERVICE_NOT_ACTIVE;
    use windows::Win32::System::Services::{
        ChangeServiceConfigW, ControlService, ENUM_SERVICE_TYPE, QueryServiceStatus,
        SERVICE_CONTROL_STOP, SERVICE_DISABLED, SERVICE_ERROR, SERVICE_NO_CHANGE, SERVICE_STATUS,
        SERVICE_STOPPED,
    };
    use windows::core::PCWSTR;

    // SAFETY: as the function's own contract says.
    unsafe {
        ChangeServiceConfigW(
            svc,
            ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE),
            SERVICE_DISABLED,
            SERVICE_ERROR(SERVICE_NO_CHANGE),
            PCWSTR::null(),
            PCWSTR::null(),
            None,
            PCWSTR::null(),
            PCWSTR::null(),
            PCWSTR::null(),
            PCWSTR::null(),
        )
        .map_err(|e| e.message())?;
        let mut st = SERVICE_STATUS::default();
        let mut stop_err = None;
        if let Err(e) = ControlService(svc, SERVICE_CONTROL_STOP, &mut st) {
            if e.code() == ERROR_SERVICE_NOT_ACTIVE.to_hresult() {
                return Ok(());
            }
            stop_err = Some(e.message());
        }
        // a stop is asked, not done: wait for it (up to 5 s)
        for _ in 0..20 {
            if QueryServiceStatus(svc, &mut st).is_ok() && st.dwCurrentState == SERVICE_STOPPED {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        Err(stop_err.unwrap_or_else(|| "it did not stop in time".to_string()))
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A machine of tests: the registry values, the services and PlatformIO
    /// it has.
    #[derive(Default)]
    pub struct Table {
        pub regs: HashMap<(Hive, String, String), Val>,
        pub services: HashMap<String, Svc>,
        pub pio: Option<bool>,
    }

    impl Table {
        /// Every value of the item set as wanted (services disabled and
        /// stopped).
        pub fn with(mut self, item: &Item) -> Table {
            for r in item.regs {
                let v = match r.want {
                    Want::D(d) => Val::D(d),
                    Want::S(s) => Val::S(s.to_string()),
                };
                self.regs
                    .insert((r.hive, r.key.to_string(), r.name.to_string()), v);
            }
            for s in item.services {
                self.services.insert(
                    s.to_string(),
                    Svc::Is {
                        disabled: true,
                        stopped: true,
                    },
                );
            }
            if item.pio {
                self.pio = Some(true);
            }
            self
        }
    }

    impl Machine for Table {
        fn reg(&self, hive: Hive, key: &str, name: &str) -> Option<Val> {
            self.regs
                .get(&(hive, key.to_string(), name.to_string()))
                .cloned()
        }
        fn service(&self, name: &str) -> Svc {
            self.services.get(name).copied().unwrap_or(Svc::Absent)
        }
        fn pio_telemetry_off(&self) -> Option<bool> {
            self.pio
        }
    }

    /// A machine that can be written to: every write goes into its table and
    /// its log, never to a real registry or service. A name in `deny` (a
    /// value's or a service's) is refused as access denied.
    pub struct Rig {
        pub t: RefCell<Table>,
        pub log: RefCell<Vec<String>>,
        pub deny: RefCell<Vec<String>>,
    }

    impl Rig {
        pub fn new(t: Table) -> Rig {
            Rig {
                t: RefCell::new(t),
                log: Default::default(),
                deny: Default::default(),
            }
        }
    }

    impl Machine for Rig {
        fn reg(&self, hive: Hive, key: &str, name: &str) -> Option<Val> {
            self.t.borrow().reg(hive, key, name)
        }
        fn service(&self, name: &str) -> Svc {
            self.t.borrow().service(name)
        }
        fn pio_telemetry_off(&self) -> Option<bool> {
            self.t.borrow().pio_telemetry_off()
        }
    }

    /// One rig as the machine and the writer both (a worker's test hands each
    /// its own box over the same rig).
    impl Machine for std::rc::Rc<Rig> {
        fn reg(&self, hive: Hive, key: &str, name: &str) -> Option<Val> {
            (**self).reg(hive, key, name)
        }
        fn service(&self, name: &str) -> Svc {
            (**self).service(name)
        }
        fn pio_telemetry_off(&self) -> Option<bool> {
            (**self).pio_telemetry_off()
        }
    }

    impl Writer for std::rc::Rc<Rig> {
        fn set_reg(&self, hive: Hive, key: &str, name: &str, want: Want) -> Result<(), String> {
            (**self).set_reg(hive, key, name, want)
        }
        fn disable_service(&self, name: &str) -> Result<(), String> {
            (**self).disable_service(name)
        }
        fn broadcast_env(&self) {
            (**self).broadcast_env()
        }
    }

    impl Writer for Rig {
        fn set_reg(&self, hive: Hive, key: &str, name: &str, want: Want) -> Result<(), String> {
            let h = match hive {
                Hive::Cu => "HKCU",
                Hive::Lm => "HKLM",
            };
            self.log
                .borrow_mut()
                .push(format!("set {h}\\{key} {name}={}", want_text(want)));
            if self.deny.borrow().iter().any(|d| d == name) {
                return Err("Access is denied.".into());
            }
            let v = match want {
                Want::D(d) => Val::D(d),
                Want::S(s) => Val::S(s.to_string()),
            };
            self.t
                .borrow_mut()
                .regs
                .insert((hive, key.to_string(), name.to_string()), v);
            Ok(())
        }
        fn disable_service(&self, name: &str) -> Result<(), String> {
            self.log.borrow_mut().push(format!("disable {name}"));
            if self.deny.borrow().iter().any(|d| d == name) {
                return Err("Access is denied.".into());
            }
            self.t.borrow_mut().services.insert(
                name.to_string(),
                Svc::Is {
                    disabled: true,
                    stopped: true,
                },
            );
            Ok(())
        }
        fn broadcast_env(&self) {
            self.log.borrow_mut().push("broadcast".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{Rig, Table};
    use super::*;
    use crate::maint::run::{Fake, Ran};

    #[test]
    fn the_catalog_has_the_eighteen_items_each_with_something_to_read() {
        assert_eq!(CATALOG.len(), 18);
        let mut ids: Vec<_> = CATALOG.iter().map(|i| i.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 18);
        for i in CATALOG {
            assert!(
                !i.regs.is_empty() || !i.services.is_empty() || i.pio,
                "{}",
                i.id
            );
        }
        // every value the script sets is in some item: 26 values and the two env
        // ones, and the update policy's three
        let regs: usize = CATALOG.iter().map(|i| i.regs.len()).sum();
        assert_eq!(regs, 26 + 2 + 3);
        let svcs: Vec<&str> = CATALOG
            .iter()
            .flat_map(|i| i.services.iter().copied())
            .collect();
        assert_eq!(svcs, ["WerSvc", "DiagTrack", "dmwappushservice"]);
        assert_eq!(find("location").unwrap().scope, Scope::Machine);
        assert_eq!(find("advertising-id").unwrap().scope, Scope::User);
    }

    #[test]
    fn an_item_stands_when_all_its_values_do_and_a_missing_service_counts() {
        let adv = find("advertising-id").unwrap();
        assert!(!stands(adv, &Table::default()));
        assert!(stands(adv, &Table::default().with(adv)));
        // a value of another number
        let mut t = Table::default().with(adv);
        t.regs.insert(
            (Hive::Cu, adv.regs[0].key.into(), "Enabled".into()),
            Val::D(1),
        );
        assert!(!stands(adv, &t));
        // services: absent counts, running or enabled does not
        let tel = find("telemetry-services").unwrap();
        assert!(stands(tel, &Table::default()));
        let mut t = Table::default().with(tel);
        t.services.insert(
            "DiagTrack".into(),
            Svc::Is {
                disabled: true,
                stopped: false,
            },
        );
        assert!(!stands(tel, &t));
        t.services.insert("DiagTrack".into(), Svc::Unreadable);
        assert!(!stands(tel, &t));
        // PlatformIO: not there is not standing
        let pio = find("platformio-telemetry").unwrap();
        assert!(!stands(pio, &Table::default()));
        assert!(stands(pio, &Table::default().with(pio)));
        // a string value is compared without case
        let loc = find("location").unwrap();
        let mut t = Table::default().with(loc);
        t.regs.insert(
            (Hive::Lm, loc.regs[0].key.into(), "Value".into()),
            Val::S("deny".into()),
        );
        assert!(stands(loc, &t));
        t.regs.insert(
            (Hive::Lm, loc.regs[0].key.into(), "Value".into()),
            Val::S("Allow".into()),
        );
        assert!(!stands(loc, &t));
        // a value of another kind is not the wanted one
        t.regs.insert(
            (Hive::Lm, loc.regs[0].key.into(), "Value".into()),
            Val::D(0),
        );
        assert!(!stands(loc, &t));
    }

    #[test]
    fn the_real_machine_reads_a_value_every_windows_has_and_one_it_has_not() {
        let m = System {
            home: PathBuf::from(r"C:\no\such\home"),
        };
        match m.reg(
            Hive::Lm,
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
            "ProgramFilesDir",
        ) {
            Some(Val::S(s)) => assert!(!s.is_empty()),
            // a registry view that has no such value is no failure of the read
            other => assert!(other.is_none(), "{other:?}"),
        }
        assert!(m.reg(Hive::Cu, r"Software\No\Such\Key", "x").is_none());
        assert_eq!(m.service("NoSuchServiceOfChatManager"), Svc::Absent);
        assert_eq!(m.pio_telemetry_off(), None);
    }

    // ---- the oracle: the frozen script's tables -----------------------------

    /// What `tests/setup/VSCode_init.py` sets, read from its text (the script
    /// is never run).
    struct Oracle {
        /// (hive, key, name, is a string, the value's text)
        regs: Vec<(Hive, String, String, bool, String)>,
        env: Vec<(String, String)>,
        services: Vec<String>,
        pio_args: bool,
    }

    fn oracle() -> Oracle {
        use std::collections::HashMap;
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/setup/VSCode_init.py"
        );
        let src = std::fs::read_to_string(path).unwrap();
        let consts: HashMap<String, String> =
            regex::Regex::new(r#"(?m)^(CDM|SEARCH) = r"([^"]*)"\s*$"#)
                .unwrap()
                .captures_iter(&src)
                .map(|c| (c[1].to_string(), c[2].to_string()))
                .collect();
        let row = regex::Regex::new(
            r#"(?m)^\s*\((HKCU|HKLM), (r"[^"]*"|CDM|SEARCH), "([^"]+)", (\d+|"[^"]*")\),\s*$"#,
        )
        .unwrap();
        let regs = row
            .captures_iter(&src)
            .map(|c| {
                let hive = if &c[1] == "HKCU" { Hive::Cu } else { Hive::Lm };
                let key = consts
                    .get(&c[2])
                    .cloned()
                    .unwrap_or_else(|| c[2].trim_start_matches('r').trim_matches('"').into());
                let is_str = c[4].starts_with('"');
                (
                    hive,
                    key,
                    c[3].to_string(),
                    is_str,
                    c[4].trim_matches('"').to_string(),
                )
            })
            .collect();
        let env_block = regex::Regex::new(r"TELEMETRY_ENV = \{([^}]*)\}").unwrap();
        let pair = regex::Regex::new(r#""(\w+)": "(\w+)""#).unwrap();
        let env = pair
            .captures_iter(&env_block.captures(&src).unwrap()[1])
            .map(|c| (c[1].to_string(), c[2].to_string()))
            .collect();
        let svc_block = regex::Regex::new(r"TELEMETRY_SERVICES = \[([^\]]*)\]").unwrap();
        let word = regex::Regex::new(r#""(\w+)""#).unwrap();
        let services = word
            .captures_iter(&svc_block.captures(&src).unwrap()[1])
            .map(|c| c[1].to_string())
            .collect();
        Oracle {
            regs,
            env,
            services,
            pio_args: src.contains(r#""settings", "set", "enable_telemetry", "No""#),
        }
    }

    fn is_str(w: Want) -> bool {
        matches!(w, Want::S(_))
    }

    #[test]
    fn the_catalog_holds_every_vscode_init_value() {
        let o = oracle();
        // the script's tables, as the spec counts them
        assert_eq!(o.regs.len(), 26);
        assert_eq!(o.services, ["DiagTrack", "dmwappushservice", "WerSvc"]);
        assert_eq!(o.env.len(), 2);
        assert!(o.pio_args);

        let all: Vec<(&Item, &Reg)> = CATALOG
            .iter()
            .flat_map(|i| i.regs.iter().map(move |r| (i, r)))
            .collect();
        // a case per registry row: the same value, of the same kind, in an item
        // of the scope its hive says
        for (hive, key, name, string, text) in &o.regs {
            let hit = all
                .iter()
                .find(|(_, r)| r.hive == *hive && r.key == key && r.name == name)
                .unwrap_or_else(|| panic!("the catalog lacks {key} {name}"));
            assert_eq!(is_str(hit.1.want), *string, "{key} {name}");
            assert_eq!(want_text(hit.1.want), *text, "{key} {name}");
            let scope = if *hive == Hive::Lm {
                Scope::Machine
            } else {
                Scope::User
            };
            assert_eq!(hit.0.scope, scope, "{key} {name}");
        }
        // a case per variable: a user item, a string under HKCU\Environment
        for (name, value) in &o.env {
            let hit = all
                .iter()
                .find(|(_, r)| r.hive == Hive::Cu && r.key == "Environment" && r.name == name)
                .unwrap_or_else(|| panic!("the catalog lacks {name}"));
            assert_eq!(hit.0.scope, Scope::User, "{name}");
            assert!(is_str(hit.1.want), "{name}");
            assert_eq!(want_text(hit.1.want), *value, "{name}");
        }
        // a case per service: in a machine item
        for s in &o.services {
            let hit = CATALOG
                .iter()
                .find(|i| i.services.contains(&s.as_str()))
                .unwrap_or_else(|| panic!("the catalog lacks service {s}"));
            assert_eq!(hit.scope, Scope::Machine, "{s}");
        }
        // PlatformIO, as the script runs it, is a user item and runs these words
        assert!(CATALOG.iter().any(|i| i.pio && i.scope == Scope::User));
        // and nothing else but the update policy is in the catalog
        let others = all.iter().filter(|(i, _)| i.id != UPDATE_ITEM).count();
        assert_eq!(others, o.regs.len() + o.env.len());
        let svcs: usize = CATALOG.iter().map(|i| i.services.len()).sum();
        assert_eq!(svcs, o.services.len());
    }

    // ---- state --------------------------------------------------------------

    fn id(id: &str) -> &'static Item {
        find(id).unwrap()
    }

    fn put(t: &mut Table, hive: Hive, key: &str, name: &str, v: Val) {
        t.regs.insert((hive, key.into(), name.into()), v);
    }

    #[test]
    fn check_states_as_chosen_differs_absent_and_unknown() {
        let adv = id("advertising-id");
        let key = adv.regs[0].key;
        // nothing set: absent
        let c = check(adv, &Table::default());
        assert_eq!(c.state, State::Absent);
        assert_eq!(
            (c.now.as_str(), c.wanted.as_str()),
            ("Enabled = (not set)", "Enabled = 0")
        );
        // set as wanted
        let c = check(adv, &Table::default().with(adv));
        assert_eq!(c.state, State::AsChosen);
        assert_eq!(
            (c.now.as_str(), c.wanted.as_str()),
            ("Enabled = 0", "Enabled = 0")
        );
        // another value: differs, and the row is the spec's
        let mut t = Table::default().with(adv);
        put(&mut t, Hive::Cu, key, "Enabled", Val::D(1));
        let c = check(adv, &t);
        assert_eq!(c.state, State::Differs);
        assert_eq!(
            c.json(),
            json!({"id": "advertising-id", "text": "No advertising ID", "scope": "user",
                   "chosen": true, "state": "differs", "now": "Enabled = 1",
                   "wanted": "Enabled = 0"})
        );
        // a string where a number is wanted differs
        put(&mut t, Hive::Cu, key, "Enabled", Val::S("0".into()));
        assert_eq!(check(adv, &t).state, State::Differs);

        // several values: only those not as wanted are named
        let sug = id("suggested-content");
        let cdm = sug.regs[0].key;
        let mut t = Table::default().with(sug);
        put(
            &mut t,
            Hive::Cu,
            cdm,
            "SystemPaneSuggestionsEnabled",
            Val::D(1),
        );
        t.regs
            .remove(&(Hive::Cu, cdm.into(), "SilentInstalledAppsEnabled".into()));
        let c = check(sug, &t);
        assert_eq!(c.state, State::Differs);
        assert_eq!(
            c.now,
            "SystemPaneSuggestionsEnabled = 1; SilentInstalledAppsEnabled = (not set)"
        );
        assert_eq!(
            c.wanted,
            "SystemPaneSuggestionsEnabled = 0; SilentInstalledAppsEnabled = 0"
        );
        // absent alone (nothing wrong, one value missing)
        t.regs.insert(
            (Hive::Cu, cdm.into(), "SystemPaneSuggestionsEnabled".into()),
            Val::D(0),
        );
        assert_eq!(check(sug, &t).state, State::Absent);

        // a service that could not be read is unknown; a difference outranks it
        let tel = id("telemetry-services");
        let mut t = Table::default().with(tel);
        t.services.insert("DiagTrack".into(), Svc::Unreadable);
        let c = check(tel, &t);
        assert_eq!(c.state, State::Unknown);
        assert_eq!(c.now, "DiagTrack: could not be read");
        t.services.insert(
            "dmwappushservice".into(),
            Svc::Is {
                disabled: false,
                stopped: false,
            },
        );
        let c = check(tel, &t);
        assert_eq!(c.state, State::Differs);
        assert_eq!(
            c.now,
            "DiagTrack: could not be read; dmwappushservice: enabled, running"
        );

        // PlatformIO: not there is absent, on is a difference
        let pio = id("platformio-telemetry");
        let c = check(pio, &Table::default());
        assert_eq!(c.state, State::Absent);
        assert_eq!(c.now, "PlatformIO is not installed");
        let t = Table {
            pio: Some(false),
            ..Table::default()
        };
        assert_eq!(check(pio, &t).state, State::Differs);

        // every item set as wanted is as chosen, as stands() says, and a
        // state of as chosen is exactly standing
        for i in CATALOG {
            let t = Table::default().with(i);
            assert_eq!(check(i, &t).state, State::AsChosen, "{}", i.id);
            assert!(stands(i, &t), "{}", i.id);
            let empty = Table::default();
            assert_eq!(
                check(i, &empty).state == State::AsChosen,
                stands(i, &empty),
                "{}",
                i.id
            );
        }
    }

    #[test]
    fn a_missing_service_counts_as_chosen() {
        let tel = id("telemetry-services");
        let c = check(tel, &Table::default());
        assert_eq!(c.state, State::AsChosen);
        assert_eq!(
            c.now,
            "DiagTrack: not on this PC; dmwappushservice: not on this PC"
        );
        // WerSvc absent, its registry value set: the item stands
        let err = id("error-reporting");
        let mut t = Table::default();
        put(&mut t, Hive::Lm, err.regs[0].key, "Disabled", Val::D(1));
        assert_eq!(check(err, &t).state, State::AsChosen);
        // present and running, it does not
        t.services.insert(
            "WerSvc".into(),
            Svc::Is {
                disabled: true,
                stopped: false,
            },
        );
        assert_eq!(check(err, &t).state, State::Differs);
    }

    /// A machine that says what was read of it.
    struct Spy {
        t: Table,
        seen: std::cell::RefCell<Vec<String>>,
    }

    impl Machine for Spy {
        fn reg(&self, hive: Hive, key: &str, name: &str) -> Option<Val> {
            self.seen.borrow_mut().push(format!("reg {key} {name}"));
            self.t.reg(hive, key, name)
        }
        fn service(&self, name: &str) -> Svc {
            self.seen.borrow_mut().push(format!("service {name}"));
            self.t.service(name)
        }
        fn pio_telemetry_off(&self) -> Option<bool> {
            self.seen.borrow_mut().push("pio".into());
            self.t.pio_telemetry_off()
        }
    }

    #[test]
    fn check_reads_only_chosen_items() {
        let spy = Spy {
            t: Table::default(),
            seen: Default::default(),
        };
        let chosen = ["advertising-id".to_string(), "not-an-item".to_string()];
        let rows = check_chosen(&chosen, &spy);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "advertising-id");
        assert_eq!(
            *spy.seen.borrow(),
            [format!("reg {} Enabled", id("advertising-id").regs[0].key)]
        );
        // none chosen: nothing read
        spy.seen.borrow_mut().clear();
        assert!(check_chosen(&[], &spy).is_empty());
        assert!(spy.seen.borrow().is_empty());
        // in the catalog's order, whatever the order chosen
        let rows = check_chosen(
            &[
                "telemetry-services".to_string(),
                "advertising-id".to_string(),
            ],
            &spy,
        );
        let ids: Vec<_> = rows.iter().map(|r| r.id).collect();
        assert_eq!(ids, ["advertising-id", "telemetry-services"]);
    }

    #[test]
    fn update_policy_as_chosen_says_it_may_be_ignored() {
        let upd = id(UPDATE_ITEM);
        let build = |n: &str| {
            let mut t = Table::default().with(upd);
            put(
                &mut t,
                Hive::Lm,
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
                "CurrentBuildNumber",
                Val::S(n.into()),
            );
            t
        };
        for n in ["26100", "26300"] {
            let c = check(upd, &build(n));
            assert_eq!(c.state, State::AsChosen);
            assert_eq!(
                c.now, "set; this Windows build may ignore part of it",
                "{n}"
            );
        }
        // an older build, or none to read: the values as they stand
        for t in [build("22631"), Table::default().with(upd)] {
            let c = check(upd, &t);
            assert_eq!(c.state, State::AsChosen);
            assert_eq!(
                c.now,
                "AUOptions = 3; NoAutoUpdate = 0; NoAutoRebootWithLoggedOnUsers = 1"
            );
        }
        // not as chosen: the difference, never the note
        let mut t = build("26100");
        put(&mut t, Hive::Lm, upd.regs[0].key, "AUOptions", Val::D(4));
        let c = check(upd, &t);
        assert_eq!(c.state, State::Differs);
        assert_eq!(c.now, "AUOptions = 4");
        // other items never read the build
        let spy = Spy {
            t: Table::default(),
            seen: Default::default(),
        };
        check(id("advertising-id"), &spy);
        assert!(
            !spy.seen
                .borrow()
                .iter()
                .any(|s| s.contains("CurrentBuildNumber"))
        );
    }

    // ---- the writes ---------------------------------------------------------

    const HOME: &str = r"C:\h";

    fn none() -> Fake {
        Fake::new(&[])
    }

    fn go(items: &[&str], rig: &Rig, runner: &dyn Runner) -> Vec<Applied> {
        let items: Vec<&'static Item> = items.iter().map(|i| id(i)).collect();
        apply(&items, rig, rig, runner, Path::new(HOME))
    }

    #[test]
    fn update_policy_sets_its_three_values() {
        let rig = Rig::new(Table::default());
        let done = go(&[UPDATE_ITEM], &rig, &none());
        assert_eq!(done.len(), 1);
        assert!(done[0].ok && done[0].why.is_none());
        let au = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU";
        assert_eq!(
            *rig.log.borrow(),
            [
                format!("set {au} AUOptions=3"),
                format!("set {au} NoAutoUpdate=0"),
                format!("set {au} NoAutoRebootWithLoggedOnUsers=1"),
            ]
        );
        assert_eq!(check(id(UPDATE_ITEM), &rig).state, State::AsChosen);
    }

    #[test]
    fn apply_writes_only_what_differs_and_keeps_the_old_values() {
        let sug = id("suggested-content");
        let cdm = sug.regs[0].key;
        let mut t = Table::default().with(sug);
        put(
            &mut t,
            Hive::Cu,
            cdm,
            "SystemPaneSuggestionsEnabled",
            Val::D(1),
        );
        t.regs
            .remove(&(Hive::Cu, cdm.into(), "SilentInstalledAppsEnabled".into()));
        let rig = Rig::new(t);
        let done = go(&["suggested-content"], &rig, &none());
        assert!(done[0].ok);
        assert_eq!(
            *rig.log.borrow(),
            [
                format!(r"set HKCU\{cdm} SystemPaneSuggestionsEnabled=0"),
                format!(r"set HKCU\{cdm} SilentInstalledAppsEnabled=0"),
            ]
        );
        assert_eq!(
            done[0].json(),
            json!({"id": "suggested-content", "ok": true, "why": null, "before": [
                {"key": format!(r"HKCU\{cdm}"), "name": "SystemPaneSuggestionsEnabled",
                 "before": {"type": "dword", "data": 1}},
                {"key": format!(r"HKCU\{cdm}"), "name": "SilentInstalledAppsEnabled",
                 "before": null},
            ]})
        );
        assert_eq!(check(sug, &rig).state, State::AsChosen);
        // a second apply finds nothing to write
        rig.log.borrow_mut().clear();
        let again = go(&["suggested-content"], &rig, &none());
        assert!(again[0].ok && again[0].before.is_empty());
        assert!(rig.log.borrow().is_empty());
    }

    #[test]
    fn a_string_value_is_written_as_a_string_and_read_back_as_chosen() {
        let loc = id("location");
        let rig = Rig::new(Table::default());
        let done = go(&["location"], &rig, &none());
        assert!(done[0].ok);
        let key = loc.regs[0].key;
        assert_eq!(rig.log.borrow()[0], format!(r"set HKLM\{key} Value=Deny"));
        assert_eq!(rig.reg(Hive::Lm, key, "Value"), Some(Val::S("Deny".into())));
        // the old string goes out as "sz"
        let mut t = Table::default();
        put(&mut t, Hive::Lm, key, "Value", Val::S("Allow".into()));
        let rig = Rig::new(t);
        let done = go(&["location"], &rig, &none());
        assert_eq!(
            done[0].json()["before"][0],
            json!({"key": format!(r"HKLM\{key}"), "name": "Value",
                   "before": {"type": "sz", "data": "Allow"}})
        );
    }

    #[test]
    fn env_items_broadcast_the_change() {
        let rig = Rig::new(Table::default());
        let done = go(
            &["env-dotnet-telemetry", "env-powershell-telemetry"],
            &rig,
            &none(),
        );
        assert!(done.iter().all(|d| d.ok));
        // strings, the way setx writes them, and one broadcast after both
        assert_eq!(
            *rig.log.borrow(),
            [
                r"set HKCU\Environment DOTNET_CLI_TELEMETRY_OPTOUT=1",
                r"set HKCU\Environment POWERSHELL_TELEMETRY_OPTOUT=1",
                "broadcast",
            ]
        );
        // already so: nothing written, nothing broadcast
        rig.log.borrow_mut().clear();
        go(&["env-dotnet-telemetry"], &rig, &none());
        assert!(rig.log.borrow().is_empty());
        // a registry item alone broadcasts nothing
        let rig = Rig::new(Table::default());
        go(&["advertising-id"], &rig, &none());
        assert!(!rig.log.borrow().iter().any(|l| l == "broadcast"));
        // a write that failed changed nothing to announce
        let rig = Rig::new(Table::default());
        rig.deny
            .borrow_mut()
            .push("DOTNET_CLI_TELEMETRY_OPTOUT".into());
        let done = go(&["env-dotnet-telemetry"], &rig, &none());
        assert!(!done[0].ok);
        assert!(!rig.log.borrow().iter().any(|l| l == "broadcast"));
    }

    #[test]
    fn services_are_disabled_when_present_and_not_so_already() {
        let tel = id("telemetry-services");
        // DiagTrack there and running, dmwappushservice not on this Windows
        let mut t = Table::default();
        t.services.insert(
            "DiagTrack".into(),
            Svc::Is {
                disabled: false,
                stopped: false,
            },
        );
        let rig = Rig::new(t);
        let done = go(&["telemetry-services"], &rig, &none());
        assert!(done[0].ok);
        assert_eq!(*rig.log.borrow(), ["disable DiagTrack"]);
        assert_eq!(
            done[0].json()["before"],
            json!([{"service": "DiagTrack", "before": "enabled, running"}])
        );
        assert_eq!(check(tel, &rig).state, State::AsChosen);
        // already disabled and stopped: not touched again
        rig.log.borrow_mut().clear();
        let again = go(&["telemetry-services"], &rig, &none());
        assert!(again[0].before.is_empty() && rig.log.borrow().is_empty());
        // error reporting: the value and the service, a service half done is written
        let mut t = Table::default();
        t.services.insert(
            "WerSvc".into(),
            Svc::Is {
                disabled: true,
                stopped: false,
            },
        );
        let rig = Rig::new(t);
        go(&["error-reporting"], &rig, &none());
        assert_eq!(
            *rig.log.borrow(),
            [
                format!(r"set HKLM\{} Disabled=1", id("error-reporting").regs[0].key),
                "disable WerSvc".to_string(),
            ]
        );
    }

    #[test]
    fn a_failed_write_is_reported_and_the_rest_go_on() {
        let ink = id("inking-typing");
        let rig = Rig::new(Table::default());
        rig.deny
            .borrow_mut()
            .push("RestrictImplicitInkCollection".into());
        let done = go(&["inking-typing", "advertising-id"], &rig, &none());
        assert!(!done[0].ok);
        assert_eq!(
            done[0].why.as_deref(),
            Some("RestrictImplicitInkCollection: Access is denied.")
        );
        // the other two values of the item went in, and every old value is kept
        assert_eq!(rig.log.borrow().len(), 3 + 1);
        assert_eq!(done[0].before.len(), ink.regs.len());
        assert_eq!(check(ink, &rig).state, State::Absent);
        // the next item is not held up
        assert!(done[1].ok);
        assert_eq!(check(id("advertising-id"), &rig).state, State::AsChosen);
        // a machine item refused (no administrator): its own why
        let rig = Rig::new(Table::default());
        rig.deny.borrow_mut().push("AllowTelemetry".into());
        let done = go(&["diagnostic-data"], &rig, &none());
        assert!(!done[0].ok);
        assert_eq!(
            done[0].why.as_deref(),
            Some("AllowTelemetry: Access is denied.; AllowTelemetry: Access is denied.")
        );
    }

    #[test]
    fn platformio_runs_its_command_through_the_runner() {
        let exe = pio_exe(Path::new(HOME)).to_string_lossy().into_owned();
        assert_eq!(exe, r"C:\h\.platformio\penv\Scripts\pio.exe");
        // installed, telemetry on (the default: no key in appstate.json)
        let rig = Rig::new(Table {
            pio: Some(false),
            ..Table::default()
        });
        let runner = Fake::new(&[exe.as_str()]);
        let done = go(&["platformio-telemetry"], &rig, &runner);
        assert!(done[0].ok);
        assert_eq!(
            runner.lines(),
            [format!("{exe} settings set enable_telemetry No")]
        );
        assert_eq!(
            done[0].json()["before"],
            json!([{"platformio": "enable_telemetry", "before": "on"}])
        );

        // already off: not run
        let rig = Rig::new(Table {
            pio: Some(true),
            ..Table::default()
        });
        let runner = Fake::new(&[exe.as_str()]);
        let done = go(&["platformio-telemetry"], &rig, &runner);
        assert!(done[0].ok && done[0].before.is_empty());
        assert!(runner.lines().is_empty());

        // on, and the command fails: the old value is kept, the why says
        let rig = Rig::new(Table {
            pio: Some(false),
            ..Table::default()
        });
        let runner = Fake::new(&[exe.as_str()]).reply(
            &exe,
            Ran {
                code: Some(2),
                stderr: "boom\n".into(),
                ..Ran::default()
            },
        );
        let done = go(&["platformio-telemetry"], &rig, &runner);
        assert!(!done[0].ok);
        assert_eq!(
            done[0].why.as_deref(),
            Some("PlatformIO: pio exited with code 2: boom")
        );
        assert_eq!(done[0].json()["before"][0]["before"], "on");

        // not installed: nothing is run, nothing is recorded, and nothing is
        // wrong: it applies once PlatformIO is there
        let rig = Rig::new(Table::default());
        let runner = none();
        let done = go(&["platformio-telemetry"], &rig, &runner);
        assert!(done[0].ok && done[0].why.is_none() && done[0].before.is_empty());
        assert!(runner.lines().is_empty());
        // installed as far as the machine can tell, but the runner cannot find
        // it: that is a failure, with its words
        let rig = Rig::new(Table {
            pio: Some(false),
            ..Table::default()
        });
        let done = go(&["platformio-telemetry"], &rig, &none());
        assert!(!done[0].ok);
        assert!(done[0].why.as_deref().unwrap().contains("not installed"));
    }

    #[test]
    fn platformio_not_installed_is_nothing_to_write_but_installed_with_telemetry_on_is() {
        let pio = id("platformio-telemetry");
        let rig = Rig::new(Table::default());
        assert_eq!(check(pio, &rig).state, State::Absent, "Check still says so");
        assert!(!to_write(pio, &rig));
        assert!(olds(pio, &rig).is_empty());
        let on = Rig::new(Table {
            pio: Some(false),
            ..Table::default()
        });
        assert!(to_write(pio, &on));
        assert_eq!(
            olds(pio, &on),
            [Old::Pio {
                before: Some(false)
            }]
        );
        let off = Rig::new(Table::default().with(pio));
        assert!(!to_write(pio, &off));
        // a value that does not stand, and a service not disabled, are to write
        assert!(to_write(id("advertising-id"), &Rig::new(Table::default())));
        assert!(!to_write(
            id("advertising-id"),
            &Rig::new(Table::default().with(id("advertising-id")))
        ));
    }

    #[test]
    fn the_olds_are_exactly_what_a_write_records() {
        // kept before the write, they are the rows the write would record
        let mut t = Table::default();
        put(
            &mut t,
            Hive::Cu,
            id("advertising-id").regs[0].key,
            "Enabled",
            Val::D(1),
        );
        t.services.insert(
            "DiagTrack".into(),
            Svc::Is {
                disabled: false,
                stopped: false,
            },
        );
        let rig = Rig::new(t);
        for item in [
            "advertising-id",
            "telemetry-services",
            "location",
            "env-dotnet-telemetry",
        ] {
            let item = id(item);
            let before = olds(item, &rig);
            let done = go(
                &[item.id],
                &Rig::new(Table {
                    regs: rig.t.borrow().regs.clone(),
                    services: rig.t.borrow().services.clone(),
                    pio: None,
                }),
                &none(),
            );
            assert_eq!(done[0].before, before, "{}", item.id);
        }
    }

    #[test]
    fn a_value_of_another_registry_type_differs_and_is_kept_whole() {
        // an expandable string where a plain one is wanted: it is there, so it
        // differs, and the old data is recorded, not "was not there"
        let item = id("env-dotnet-telemetry");
        let r = &item.regs[0];
        let mut t = Table::default();
        put(
            &mut t,
            r.hive,
            r.key,
            r.name,
            Val::Other("expand_sz".into(), "%X%".into()),
        );
        let rig = Rig::new(t);
        let c = check(item, &rig);
        assert_eq!(c.state, State::Differs);
        assert!(c.now.contains("(expand_sz) %X%"), "{}", c.now);
        let done = go(&[item.id], &rig, &none());
        assert!(done[0].ok);
        assert_eq!(
            done[0].json()["before"][0]["before"],
            json!({"type": "expand_sz", "data": "%X%"})
        );
        assert_eq!(check(item, &rig).state, State::AsChosen);
    }

    #[test]
    fn registry_data_is_read_by_its_type() {
        let wide = |s: &str| -> Vec<u8> {
            s.encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect()
        };
        assert_eq!(val_of(4, &7u32.to_le_bytes()), Val::D(7));
        assert_eq!(val_of(1, &wide("Deny")), Val::S("Deny".into()));
        assert_eq!(
            val_of(2, &wide("%USERPROFILE%\\x")),
            Val::Other("expand_sz".into(), "%USERPROFILE%\\x".into())
        );
        assert_eq!(
            val_of(11, &[1, 0, 0, 0, 0, 0, 0, 0]),
            Val::Other("qword".into(), "0100000000000000".into())
        );
        assert_eq!(
            val_of(3, &[0xab, 0x01]),
            Val::Other("binary".into(), "ab01".into())
        );
        assert_eq!(
            val_of(7, &[0x61, 0, 0, 0]),
            Val::Other("multi_sz".into(), "61000000".into())
        );
        // a DWORD too short to be one is not read as zero
        assert!(matches!(val_of(4, &[1, 2]), Val::Other(..)));
        assert!(matches!(val_of(99, &[]), Val::Other(k, _) if k == "type 99"));
    }

    #[test]
    fn platformio_telemetry_is_on_until_it_is_changed() {
        use crate::maint::scratch;
        let home = scratch("privacy", "pio-home");
        let sys = System {
            home: home.join("h"),
        };
        // no pio.exe: not installed
        assert_eq!(sys.pio_telemetry_off(), None);
        let exe = pio_exe(&sys.home);
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "").unwrap();
        // installed, no settings file yet: on
        assert_eq!(sys.pio_telemetry_off(), Some(false));
        let state = sys.home.join(".platformio").join("appstate.json");
        // a file with no such key: on
        std::fs::write(&state, r#"{"settings":{"auto_update_libraries":true}}"#).unwrap();
        assert_eq!(sys.pio_telemetry_off(), Some(false));
        // a file that is not JSON: on
        std::fs::write(&state, "not json").unwrap();
        assert_eq!(sys.pio_telemetry_off(), Some(false));
        for (text, off) in [
            (r#"{"settings":{"enable_telemetry":false}}"#, true),
            (r#"{"settings":{"enable_telemetry":"No"}}"#, true),
            (r#"{"settings":{"enable_telemetry":true}}"#, false),
        ] {
            std::fs::write(&state, text).unwrap();
            assert_eq!(sys.pio_telemetry_off(), Some(off), "{text}");
        }
    }

    #[test]
    fn what_apply_wrote_over_is_recorded_in_backup_json() {
        use crate::maint::env::Env;
        use crate::maint::scratch;
        use crate::maint::setup::backups::Backup;
        use crate::maint::setup::export::Stamp;

        let d = scratch("privacy", "old-values");
        let env = Env::under(&d.join("home"), &d.join("root"));
        let st = Stamp {
            made: "2026-12-11T10:15:00Z".into(),
            unix: 1_796_984_100,
            machine: "PC".into(),
        };
        let adv = id("advertising-id");
        let mut t = Table::default();
        put(&mut t, Hive::Cu, adv.regs[0].key, "Enabled", Val::D(1));
        t.services.insert(
            "DiagTrack".into(),
            Svc::Is {
                disabled: false,
                stopped: false,
            },
        );
        let rig = Rig::new(t);
        let done = go(&["advertising-id", "telemetry-services"], &rig, &none());
        let mut b = Backup::begin(&env, &st, "apply").unwrap();
        for a in &done {
            b.record_before(a.json()["before"].as_array().unwrap());
        }
        b.write().unwrap();
        let doc: Value =
            serde_json::from_slice(&std::fs::read(b.dir.join("backup.json")).unwrap()).unwrap();
        assert_eq!(
            doc["registry"],
            json!([{"key": format!(r"HKCU\{}", adv.regs[0].key), "name": "Enabled",
                    "before": {"type": "dword", "data": 1}}])
        );
        assert_eq!(
            doc["others"],
            json!([{"service": "DiagTrack", "before": "enabled, running"}])
        );
    }

    #[test]
    fn the_old_value_rows_have_the_shape_of_backup_json() {
        let r = Old::Reg {
            hive: Hive::Lm,
            key: r"SOFTWARE\X".into(),
            name: "V".into(),
            before: Some(Val::D(7)),
        };
        assert_eq!(
            r.json(),
            json!({"key": r"HKLM\SOFTWARE\X", "name": "V",
                   "before": {"type": "dword", "data": 7}})
        );
        assert_eq!(
            Old::Service {
                name: "S".into(),
                before: Svc::Unreadable
            }
            .json(),
            json!({"service": "S", "before": "could not be read"})
        );
        assert_eq!(
            Old::Pio { before: Some(true) }.json(),
            json!({"platformio": "enable_telemetry", "before": "off"})
        );
    }
}
