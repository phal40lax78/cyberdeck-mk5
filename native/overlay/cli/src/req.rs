//! The request [Invoke-ChatCli](src/thin.ps1) sends: UTF-8 JSON, as
//! base64url on the command line or in a file under data/native/req. A key
//! nothing here knows is an error, so a script and an exe that differ say so.
//! The commands' parameters are one table, which validates and `describe`s.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Map, Value, json};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The request's format number; another one is exit code 3.
pub const FORMAT: i64 = 1;

/// The environment variable the tests set: every path of a request must be
/// under it, and the test-only commands are there.
pub const TEST_ROOT: &str = "CHATQ_CLI_TEST_ROOT";

/// A request file older than this is swept.
const STALE: Duration = Duration::from_secs(3600);

#[derive(Debug, PartialEq, Eq)]
pub enum Bad {
    Format,
    Wrong(String),
}

pub struct Request {
    pub cmd: String,
    pub args: Map<String, Value>,
    /// The shell's file system location
    pub cwd: String,
    /// `$script:ChatVersion` of the shell that asked
    pub loader: String,
    /// `$script:ChatRoot`
    pub root: String,
    /// `$script:ChatClaudeHome`
    pub claude: String,
    /// `core` for pwsh 7, else Windows PowerShell
    pub core: bool,
}

/// The arguments' names alone: chatnotify's values are secrets.
impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Request")
            .field("cmd", &self.cmd)
            .field("args", &self.args.keys().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl Request {
    pub fn text(&self, name: &str) -> &str {
        self.args.get(name).and_then(Value::as_str).unwrap_or("")
    }

    /// a `string[]`'s strings; none for an argument not given
    pub fn list(&self, name: &str) -> Vec<&str> {
        let all = self.args.get(name).and_then(Value::as_array);
        all.into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect()
    }

    pub fn flag(&self, name: &str) -> bool {
        self.args
            .get(name)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    pub fn flavour(&self) -> chatq_core::time::Flavour {
        if self.core {
            chatq_core::time::Flavour::Core
        } else {
            chatq_core::time::Flavour::Desktop
        }
    }

    pub fn paths(&self) -> chatq_core::paths::Paths {
        chatq_core::paths::Paths::new(&self.root)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// a `[double]`
    Number,
    Text,
    Switch,
    /// strings, any of them
    List,
    /// an int within both ends
    Int(i64, i64),
    /// strings, each one of these, in any case
    Set(&'static [&'static str]),
    /// one string of these, in any case
    One(&'static [&'static str]),
}

pub struct Param {
    pub name: &'static str,
    pub kind: Kind,
    pub position: Option<u32>,
}

const fn p(name: &'static str, kind: Kind) -> Param {
    Param {
        name,
        kind,
        position: None,
    }
}

/// A parameter PowerShell also binds by its place.
const fn at(position: u32, name: &'static str, kind: Kind) -> Param {
    Param {
        name,
        kind,
        position: Some(position),
    }
}

const fn first(name: &'static str) -> Param {
    Param {
        name,
        kind: Kind::Text,
        position: Some(0),
    }
}

const ON_OFF: Kind = Kind::One(&["on", "off"]);
/// an int with no range of its own
const ANY_INT: Kind = Kind::Int(i32::MIN as i64, i32::MAX as i64);

const TARGETS: Param = at(0, "Target", Kind::List);
const MODES: &[&str] = &[
    "default",
    "acceptEdits",
    "auto",
    "bypassPermissions",
    "manual",
    "dontAsk",
    "plan",
];
const SANDBOXES: &[&str] = &["read-only", "workspace-write", "danger-full-access"];
const PROVIDERS: Param = p("Provider", Kind::List);

/// What no user types: the delete's callers. Not described, as no param block
/// declares it.
const HIDDEN: &[(&str, &[Param])] = &[(
    "forget-chat",
    &[
        p("Provider", Kind::Text),
        p("Id", Kind::Text),
        p("Path", Kind::Text),
        p("Title", Kind::Text),
    ],
)];

/// Every command and its parameters, as src/thin.ps1 declares them.
pub const COMMANDS: &[(&str, &[Param])] = &[
    ("chat", &[]),
    (
        "chatarchive",
        &[
            TARGETS,
            PROVIDERS,
            p("Force", Kind::Switch),
            p("AllProjects", Kind::Switch),
            p("NoWait", Kind::Switch),
            p("WaitForIdle", Kind::Switch),
            p("DropJobs", Kind::Switch),
            p("OlderThan", Kind::Int(1, 3650)),
            p("WhatIf", Kind::Switch),
        ],
    ),
    (
        "chatcache",
        &[
            p("AllProjects", Kind::Switch),
            at(0, "Provider", Kind::Set(&["claude", "codex"])),
        ],
    ),
    (
        "chatchanges",
        &[
            at(0, "Target", Kind::List),
            p("Turns", Kind::Int(1, 1000)),
            p("Since", Kind::Text),
            p("AllProjects", Kind::Switch),
        ],
    ),
    (
        "chatclean",
        &[at(0, "Provider", Kind::List), p("Force", Kind::Switch)],
    ),
    ("chatconsole", &[]),
    (
        "chatdigest",
        &[
            first("Since"),
            p("Provider", Kind::List),
            p("AllProjects", Kind::Switch),
        ],
    ),
    (
        "chatfind",
        &[
            at(0, "Text", Kind::List),
            p("Provider", Kind::List),
            p("Deep", Kind::Switch),
            p("All", Kind::Switch),
            p("AllProjects", Kind::Switch),
        ],
    ),
    (
        "chatindex",
        &[at(0, "Provider", Kind::List), p("Force", Kind::Switch)],
    ),
    (
        "chatnotify",
        &[
            at(0, "ApiKey", Kind::Text),
            at(1, "Device", Kind::List),
            p("Test", Kind::Switch),
            p("Off", Kind::Switch),
            at(2, "Ntfy", Kind::Text),
            at(3, "NtfyServer", Kind::Text),
            at(4, "NtfyToken", Kind::Text),
            at(5, "Command", Kind::Text),
            at(6, "CommandLinks", ON_OFF),
            at(7, "Push", Kind::One(&["off"])),
            at(8, "Buttons", ON_OFF),
            at(9, "Toast", ON_OFF),
            at(10, "QuietMinutes", ANY_INT),
            p("Setup", Kind::Switch),
            at(11, "Reply", Kind::One(&["on", "off", "renew"])),
            at(12, "Events", Kind::List),
            p("Devices", Kind::Switch),
            p("Pair", Kind::Switch),
            at(13, "Confirm", Kind::Text),
            at(14, "ReplyPage", Kind::Text),
            at(15, "LiveAlerts", ON_OFF),
            at(16, "WhilePresent", ON_OFF),
            at(17, "TrustJoin", ON_OFF),
            at(18, "UsageAlerts", ON_OFF),
            at(19, "UsageAt", Kind::List),
            at(20, "UsageReset", ON_OFF),
            at(21, "TaskAlerts", ON_OFF),
            at(22, "TaskMinSeconds", Kind::Text),
            at(23, "QuietHours", Kind::Text),
            at(24, "Urgent", Kind::List),
            at(25, "Say", Kind::List),
            at(26, "SayLanguage", Kind::Text),
            at(27, "Permit", ON_OFF),
            at(28, "PermitWait", Kind::Text),
            at(29, "PermitTools", Kind::List),
            at(30, "PermitChats", ON_OFF),
            at(31, "PermitIn", Kind::List),
            at(32, "Ask", ON_OFF),
            at(33, "AskWait", Kind::Text),
            p("Manual", Kind::Switch),
            at(34, "FullText", ON_OFF),
            at(35, "Compose", ON_OFF),
            at(36, "Listen", Kind::One(&["alerts", "always"])),
            at(37, "NewMode", Kind::Text),
            at(38, "ReplyMaxMode", Kind::Text),
            at(39, "Reping", Kind::Text),
            p("Qr", Kind::Switch),
            at(40, "Tunnel", Kind::Text),
            at(41, "Relay", Kind::Text),
            p("Forget", Kind::Switch),
            p("CancelPair", Kind::Switch),
        ],
    ),
    (
        "chatprompts",
        &[
            at(0, "Name", Kind::List),
            p("Save", Kind::Text),
            p("Remove", Kind::Text),
        ],
    ),
    ("chatproviders", &[]),
    (
        "chatq",
        &[
            TARGETS,
            p("Prompt", Kind::Text),
            p("Continue", Kind::Switch),
            p("Mode", Kind::One(MODES)),
            p("Sandbox", Kind::One(SANDBOXES)),
            p("At", Kind::Text),
            p("In", Kind::Text),
            p(
                "Provider",
                Kind::Set(&["claude", "codex", "antigravity", "copilotcli"]),
            ),
            p("AllProjects", Kind::Switch),
            p("WhatIf", Kind::Switch),
            p("Model", Kind::Text),
            p("First", Kind::Switch),
            p("Attach", Kind::List),
            p("Paste", Kind::Switch),
            p(
                "AutoContinue",
                Kind::One(&["on", "ask", "off", "always", "never", "default"]),
            ),
            p("New", Kind::Text),
            p("Reserve", Kind::Text),
            p("Checkpoint", Kind::Text),
            p("LiveIn", Kind::List),
            p("Every", Kind::Text),
            p("Use", Kind::Text),
            p("WhenSpare", Kind::Switch),
            p("Worktree", Kind::Switch),
        ],
    ),
    ("chatdoctor", &[]),
    (
        "chatqlist",
        &[
            p("Board", Kind::Switch),
            p("All", Kind::Switch),
            p("Worktrees", Kind::Switch),
        ],
    ),
    ("chatqlog", &[first("Ref"), p("Raw", Kind::Switch)]),
    ("chatrestore", &[TARGETS]),
    (
        "chatrm",
        &[
            TARGETS,
            PROVIDERS,
            p("Force", Kind::Switch),
            p("AllProjects", Kind::Switch),
            p("NoWait", Kind::Switch),
            p("WaitForIdle", Kind::Switch),
            p("DropJobs", Kind::Switch),
        ],
    ),
    (
        "chatqrm",
        &[
            at(0, "Ref", Kind::List),
            p("Force", Kind::Switch),
            p("Finished", Kind::Switch),
            p("Worktrees", Kind::Switch),
        ],
    ),
    (
        "chatqrun",
        &[
            first("Ref"),
            p("Now", Kind::Switch),
            p("Foreground", Kind::Switch),
            p("Stop", Kind::Switch),
            p("Mode", Kind::One(MODES)),
            p("Sandbox", Kind::One(SANDBOXES)),
            p("First", Kind::Switch),
        ],
    ),
    (
        "chatrun",
        &[
            first("Command"),
            p("Name", Kind::Text),
            p("Cwd", Kind::Text),
            p("Stop", Kind::Text),
            p("Wait", Kind::Text),
            p("Go", Kind::Text),
            p("Refuse", Kind::Text),
        ],
    ),
    (
        "chatruns",
        &[p("All", Kind::Switch), p("Json", Kind::Switch)],
    ),
    (
        "chatusage",
        &[
            at(0, "Days", Kind::Int(1, 3650)),
            p("ByProject", Kind::Switch),
            p("AllProjects", Kind::Switch),
            at(1, "Provider", Kind::Set(&["claude", "codex"])),
        ],
    ),
    (
        "cyberdeck",
        &[
            p("Stop", Kind::Switch),
            p("Unlock", Kind::Switch),
            p("Lock", Kind::Switch),
            p("Reset", Kind::Switch),
            p("Print", Kind::Switch),
            p("Collapse", Kind::Switch),
            p("Expand", Kind::Switch),
            p("Refresh", Kind::Switch),
            p("Console", Kind::Switch),
            at(0, "AutoStart", Kind::One(&["on", "off", "vscode"])),
            at(1, "Hotkey", Kind::Text),
            at(2, "ConsoleHotkey", Kind::Text),
            at(3, "NextHotkey", Kind::Text),
            at(4, "LiveUsage", ON_OFF),
            at(
                5,
                "Theme",
                Kind::One(&["dark", "light", "system", "vscode"]),
            ),
            at(6, "Opacity", Kind::Number),
            at(7, "Width", ANY_INT),
            at(8, "Rows", ANY_INT),
            at(9, "Compact", ON_OFF),
            at(10, "ChipDelay", ANY_INT),
            at(11, "Recent", ANY_INT),
            at(12, "UsageView", Kind::One(&["lines", "bars"])),
            at(13, "CopilotUsage", ON_OFF),
            at(14, "CodexUsage", ON_OFF),
            at(15, "AntigravityUsage", ON_OFF),
            at(16, "ServiceStatus", ON_OFF),
        ],
    ),
];

/// What only the shell knows and hands the exe beside a command's own
/// parameters, or for one switch of a PowerShell command: no param block to
/// hold these to.
pub const BRIDGES: &[(&str, &[Param])] = &[
    // for the watcher as chatqrun's; -WhenSpare as the shell read it off the
    // typed line
    (
        "chatq",
        &[
            p("Ps", Kind::Text),
            p("Culture", Kind::Text),
            p("Width", Kind::Int(0, 100_000)),
            p("SpareMinutes", Kind::Int(0, 100_000)),
            p("SpareError", Kind::Text),
            p("SpareNote", Kind::Text),
        ],
    ),
    // the two checks the shell makes, each its tag, text and hint
    (
        "chatdoctor",
        &[p("ProfileLine", Kind::List), p("CliLine", Kind::List)],
    ),
    // chatinstall's half that is not the shell's (cmd/install.rs)
    ("install-finish", &[p("NoRestart", Kind::Switch)]),
    // chatuninstall's (cmd/uninstall.rs)
    (
        "uninstall-prepare",
        &[p("All", Kind::Switch), p("Preflight", Kind::Switch)],
    ),
    // the console's width
    ("chatqlist", &[p("Width", Kind::Int(0, 100_000))]),
    // the shell's own exe, for the watcher; its culture and width
    (
        "chatqrun",
        &[
            p("Ps", Kind::Text),
            p("Culture", Kind::Text),
            p("Width", Kind::Int(0, 100_000)),
        ],
    ),
];

/// The table as JSON, for the check against `Get-Command` (tests/sections/thin.ps1).
pub fn describe() -> String {
    let mut all = Map::new();
    for (cmd, params) in COMMANDS {
        let list: Vec<Value> = params
            .iter()
            .map(|q| {
                let mut o = Map::new();
                o.insert("name".into(), json!(q.name));
                let ty = match q.kind {
                    Kind::Text | Kind::One(_) => "string",
                    Kind::Switch => "switch",
                    Kind::Int(..) => "int",
                    Kind::Number => "double",
                    Kind::Set(_) | Kind::List => "string[]",
                };
                o.insert("type".into(), json!(ty));
                if let Some(n) = q.position {
                    o.insert("position".into(), json!(n));
                }
                if let Kind::Int(a, b) = q.kind
                    && !matches!(q.kind, ANY_INT)
                {
                    o.insert("range".into(), json!([a, b]));
                }
                if let Kind::Set(values) | Kind::One(values) = q.kind {
                    o.insert("values".into(), json!(values));
                }
                Value::Object(o)
            })
            .collect();
        all.insert((*cmd).to_string(), Value::Array(list));
    }
    Value::Object(all).to_string()
}

pub fn from_argument(text: &str) -> Result<String, Bad> {
    let bytes = URL_SAFE_NO_PAD
        .decode(text)
        .map_err(|_| Bad::Wrong("the request is not base64url".into()))?;
    String::from_utf8(bytes).map_err(|_| Bad::Wrong("the request is not UTF-8".into()))
}

/// The file is read and deleted first thing: it can hold a key. Older ones
/// beside it go too.
pub fn from_file(path: &str) -> Result<String, Bad> {
    let path = Path::new(path);
    let dir = path.parent();
    let ours = dir.is_some_and(|d| d.ends_with(PathBuf::from("data").join("native").join("req")))
        && path.extension().is_some_and(|e| e == "json");
    if !ours {
        return Err(Bad::Wrong(
            "a request file is data/native/req/*.json".into(),
        ));
    }
    let read = std::fs::read_to_string(path);
    let _ = std::fs::remove_file(path);
    if let Some(d) = dir {
        sweep(d, SystemTime::now());
    }
    read.map_err(|e| Bad::Wrong(format!("the request file did not read: {}", e.kind())))
}

fn sweep(dir: &Path, now: SystemTime) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > STALE));
        if old && e.path().extension().is_some_and(|x| x == "json") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The script's version a request names, read even from one [parse] refuses.
pub fn loader_of(text: &str) -> String {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|v| v.get("loader")?.as_str().map(str::to_string))
        .unwrap_or_default()
}

pub fn parse(text: &str, completing: bool) -> Result<Request, Bad> {
    let wrong = |w: &str| Bad::Wrong(w.to_string());
    let Ok(Value::Object(o)) = serde_json::from_str::<Value>(text) else {
        return Err(wrong("the request is not a JSON object"));
    };
    if o.get("v").and_then(Value::as_i64) != Some(FORMAT) {
        return Err(Bad::Format);
    }
    const KEYS: [&str; 8] = ["v", "cmd", "args", "cwd", "loader", "root", "claude", "ps"];
    if let Some(k) = o.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(Bad::Wrong(format!("unknown key {k}")));
    }
    let text_of = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let cmd = text_of("cmd");
    let args = match o.get("args") {
        Some(Value::Object(a)) => a.clone(),
        None => Map::new(),
        _ => return Err(wrong("args is not an object")),
    };
    if completing {
        // the word, and `titles`' and `cycle`'s switches and console width (cmd/tab.rs)
        const ASKS: [&str; 6] = ["word", "queue", "new", "all", "wide", "width"];
        if let Some(k) = args.keys().find(|k| !ASKS.contains(&k.as_str())) {
            return Err(Bad::Wrong(format!("unknown argument {k}")));
        }
    } else if !(cmd.starts_with("probe-") && std::env::var_os(TEST_ROOT).is_some()) {
        check(&cmd, &args)?;
    }
    let root = text_of("root");
    if root.is_empty() {
        return Err(wrong("no root"));
    }
    Ok(Request {
        cmd,
        args,
        cwd: text_of("cwd"),
        loader: text_of("loader"),
        root,
        claude: text_of("claude"),
        core: text_of("ps") == "core",
    })
}

fn check(cmd: &str, args: &Map<String, Value>) -> Result<(), Bad> {
    let tables = COMMANDS
        .iter()
        .chain(BRIDGES)
        .chain(HIDDEN)
        .filter(|(n, _)| *n == cmd);
    let params: Vec<&Param> = tables.clone().flat_map(|(_, p)| p.iter()).collect();
    if tables.count() == 0 {
        return Err(Bad::Wrong(format!("unknown command {cmd}")));
    }
    for (name, v) in args {
        let Some(q) = params.iter().find(|q| q.name == name) else {
            return Err(Bad::Wrong(format!("{cmd} has no argument {name}")));
        };
        let ok = match q.kind {
            Kind::Text => v.is_string(),
            Kind::Switch => v.is_boolean(),
            Kind::Int(a, b) => v.as_i64().is_some_and(|n| (a..=b).contains(&n)),
            Kind::Number => v.is_number(),
            Kind::List => v
                .as_array()
                .is_some_and(|list| list.iter().all(Value::is_string)),
            Kind::One(values) => v
                .as_str()
                .is_some_and(|x| values.iter().any(|v| v.eq_ignore_ascii_case(x))),
            Kind::Set(values) => v.as_array().is_some_and(|list| {
                list.iter().all(|x| {
                    x.as_str()
                        .is_some_and(|x| values.iter().any(|v| v.eq_ignore_ascii_case(x)))
                })
            }),
        };
        if !ok {
            return Err(Bad::Wrong(format!("{cmd}: a wrong value for {name}")));
        }
    }
    Ok(())
}

/// The commands whose reads and writes reach every AI's folders.
const TAKES: [&str; 5] = [
    "chatarchive",
    "chatclean",
    "chatrestore",
    "chatrm",
    "forget-chat",
];

/// [TEST_ROOT]'s folder, under a test.
pub fn test_root() -> Option<String> {
    std::env::var(TEST_ROOT).ok().filter(|s| !s.is_empty())
}

/// Under [TEST_ROOT], why a path of the request lies outside it, or None.
pub fn outside_test_root(r: &Request) -> Option<String> {
    let base = test_root()?;
    // a command that can take a chat reads every AI's folder: one that is
    // not known is refused too
    if TAKES.contains(&r.cmd.as_str()) {
        use chatq_overlay_collect::paths;
        let homes = [
            paths::codex_home(),
            paths::copilot_home(),
            paths::gemini_home(),
            paths::code_user(),
            paths::claude_home(),
        ];
        if let Some(p) = homes.iter().find(|p| !under(p, Path::new(&base))) {
            return Some(format!("{} is outside {base}", p.display()));
        }
    }
    outside(&[&r.root, &r.claude])
}

/// [outside_test_root] of the paths a word was given, an empty one passed by.
pub fn outside(paths: &[&str]) -> Option<String> {
    let base = test_root()?;
    paths
        .iter()
        .filter(|p| !p.is_empty())
        .find(|p| !under(Path::new(p), Path::new(&base)))
        .map(|p| format!("{p} is outside {base}"))
}

fn under(path: &Path, base: &Path) -> bool {
    let parts = |p: &Path| -> Option<Vec<String>> {
        let full = std::path::absolute(p).ok()?;
        if full.components().any(|c| c == Component::ParentDir) {
            return None;
        }
        Some(
            full.components()
                .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
                .collect(),
        )
    };
    matches!((parts(path), parts(base)), (Some(p), Some(b)) if p.starts_with(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(args: &str) -> String {
        format!(r#"{{"v":1,"cmd":"chatusage","args":{args},"root":"r"}}"#)
    }

    #[test]
    fn a_long_korean_request_comes_back_whole() {
        let name = format!("{}\"q\" tail\\", "\u{d55c}".repeat(40_000));
        let text = json!({"v":1,"cmd":"chatrun","args":{"Command": name},"root":"r","ps":"core"})
            .to_string();
        let back = from_argument(&URL_SAFE_NO_PAD.encode(&text)).unwrap();
        let r = parse(&back, false).unwrap();
        assert_eq!(r.text("Command"), name);
        assert!(r.core);
    }

    #[test]
    fn what_is_not_known_is_refused() {
        assert!(parse(&request(r#"{"Days":7}"#), false).is_ok());
        for bad in [
            r#"{"Daze":7}"#,
            r#"{"Days":0}"#,
            r#"{"Days":3651}"#,
            r#"{"Days":"7"}"#,
            r#"{"ByProject":1}"#,
            r#"{"Provider":["gemini"]}"#,
        ] {
            assert!(
                matches!(parse(&request(bad), false), Err(Bad::Wrong(_))),
                "{bad}"
            );
        }
        assert!(matches!(
            parse(r#"{"v":2,"cmd":"chatusage","root":"r"}"#, false),
            Err(Bad::Format)
        ));
        assert!(matches!(
            parse(r#"{"v":1,"cmd":"chatusage","root":"r","extra":1}"#, false),
            Err(Bad::Wrong(_))
        ));
    }

    #[test]
    fn a_completion_takes_the_word_and_tabs_switches_alone() {
        let ask = |args: &str| {
            parse(
                &format!(r#"{{"v":1,"cmd":"complete","root":"r","args":{args}}}"#),
                true,
            )
        };
        let titles = r#"{"word":"a","queue":true,"new":false,"all":false,"wide":false,"width":80}"#;
        assert!(ask(titles).is_ok());
        assert!(matches!(ask(r#"{"Days":7}"#), Err(Bad::Wrong(_))));
    }

    #[test]
    fn a_request_file_is_read_once_and_only_from_its_folder() {
        let base = std::env::temp_dir().join(format!("chatq-cli-req-{}", std::process::id()));
        let dir = base.join("data").join("native").join("req");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.json");
        std::fs::write(&file, "{}").unwrap();
        assert_eq!(from_file(file.to_str().unwrap()).unwrap(), "{}");
        assert!(!file.exists());
        let elsewhere = base.join("b.json");
        std::fs::write(&elsewhere, "{}").unwrap();
        assert!(from_file(elsewhere.to_str().unwrap()).is_err());
        assert!(elsewhere.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_path_beside_the_test_root_is_outside_it() {
        let base = Path::new("C:/scratch/run");
        assert!(under(Path::new("C:/scratch/run/a"), base));
        assert!(under(base, base));
        assert!(!under(Path::new("C:/scratch/run2"), base));
        assert!(!under(Path::new("C:/scratch"), base));
    }
}
