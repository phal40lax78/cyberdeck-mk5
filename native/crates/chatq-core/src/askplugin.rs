//! The plugin chatq-ask: its hook commands, its version and its files
//! (native/SPEC.md 5.5.3), and
//! [sync], which puts it in place as a watcher starts. The root, the data folder, the
//! PowerShell and the native exe come in as values, and so does Claude Code's
//! own CLI, which alone changes the user's Claude settings. Vector:
//! native/vectors/ask-plugin.json.

use crate::askhook::config::ask_config;
use crate::fsx::{read_json, save_text};
use crate::json::{self, get, ieq, to_ps_string};
use crate::launch::join_path;
use crate::paths::{self, Paths};
use crate::permitlive;
use crate::permitrun::json_text;
use crate::replyconfig;
use crate::setupchoices;
use crate::time::{Flavour, Instant, stamp_utc};
use regex::Regex;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// The PermissionRequest hook's timeout: the longest wait plus a minute.
const ASK_TIMEOUT: i32 = 720 * 60 + 60;
/// The live chats' approval hook's: the longest `ask.waitMinutes` plus a
/// minute, as the question hook's.
const PERMIT_TIMEOUT: i32 = ASK_TIMEOUT;
/// The PostToolUse hook's.
const CHECKPOINT_TIMEOUT: i32 = 60;
/// The PreToolUse hook's.
const SAVER_TIMEOUT: i32 = 10;

/// `$script:ChatqAskPluginName`, `$script:ChatqAskMarketName`
const PLUGIN: &str = "chatq-ask";
const MARKET: &str = "chatq-local";
/// The plugin's id in `claude plugin`.
const ID: &str = "chatq-ask@chatq-local";

/// The gate in front of the checkpoint launcher, bash; `@D@` the data folder,
/// `@NATIVE@` chatqd's try.
const CHECKPOINT: &str = r##"g='@D@/checkpoint'; [ -f "$g/gate" ] || exit 0; IFS= read -r -N 4096 h; [[ $h =~ [0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12} ]] || exit 0; s=$BASH_REMATCH; a=0; case $h in *'"agent_id":"'*) a=1;; esac; { read -r t k < "$g/gate"; } 2>/dev/null || exit 0; printf -v n '%(%s)T' -1; d=1; if [ "$n" -lt "$t" ] 2>/dev/null; then d=0; [ "$k" = - ] && exit 0; [ $a = 1 ] && exit 0; [ -e "$g/told/$k/$s" ] && exit 0; fi; if [ $a = 0 ]; then r=$(cat); case $r in *'"agent_id":"'*) a=1;; esac; [ $a = 1 ] && [ $d = 0 ] && exit 0; fi; @NATIVE@exit 0"##;

/// A path as the hook commands carry it: forward slashes, the `'` written as
/// `'\''`, no quotes around it.
fn inner(s: &str) -> String {
    s.replace('\\', "/").replace('\'', "'\\''")
}

pub(crate) fn sq(s: &str) -> String {
    format!("'{}'", inner(s))
}

/// What the plugin's commands point at.
#[derive(Clone, Copy, Debug)]
pub struct Site<'a> {
    /// `$script:ChatRoot`
    pub root: &'a str,
    /// `$script:ChatqData`
    pub data: &'a str,
    /// The native exe of the hooks' decision ([crate::launch::hooks_exe]), if
    /// any.
    pub exe: Option<&'a str>,
}

/// Windows PowerShell's path. `system_root` is `$env:SystemRoot` as it
/// stands, empty when unset.
pub fn windows_ps(system_root: &str) -> String {
    let sys = if system_root.is_empty() {
        "C:\\Windows"
    } else {
        system_root
    };
    join_path(
        sys,
        "System32\\WindowsPowerShell\\v1.0\\powershell.exe",
        '\\',
    )
}

/// The PowerShell hook command's wrapper with no PowerShell behind it: it
/// runs chatqd when that is there, and does nothing when it is not, so the
/// PC's own dialog is all there is.
pub fn ask_command(exe: &str, root: &str) -> String {
    format!(
        "[ -x {x} ] && exec {x} ask-hook --root {r}; exit 0",
        x = sq(exe),
        r = sq(root)
    )
}

/// The command of the live chats' approval hook (native/SPEC.md 5.5.9):
/// native only, so with no exe there it does nothing and the PC's prompt is
/// all there is.
fn permit_command(exe: &str, root: &str) -> String {
    format!(
        "[ -x {x} ] && exec {x} permit-hook --root {r}; exit 0",
        x = sq(exe),
        r = sq(root)
    )
}

/// The PowerShell checkpoint command's gate, then `chatqd checkpoint-hook`,
/// which reads no stdin. A chatqd that is missing, blocked, exits non-zero or
/// is ended by `timeout` leaves the hook saying nothing. The full path, since
/// Windows has a `timeout.exe` of its own.
pub fn checkpoint_command(exe: &str, s: &Site) -> String {
    let native = format!(
        "[ -x {x} ] && /usr/bin/timeout 5 {x} checkpoint-hook --root {r} --session $s --sub $a 2>/dev/null && exit 0; ",
        x = sq(exe),
        r = sq(s.root)
    );
    CHECKPOINT
        .replace("@D@", &inner(s.data))
        .replace("@NATIVE@", &native)
}

/// The token saver's hook command: this root's stable copy of
/// `chatq-overlay.exe`, which no release moves, asked `hook wait`.
/// Deferred: DEFERRED.md "Signing chatq-overlay.exe"
pub fn saver_command(root: &str) -> String {
    let root = root.replace('\\', "/");
    let root = root.trim_end_matches('/');
    format!(
        "\"{root}/bin/current/x86_64-pc-windows-msvc/chatq-overlay.exe\" hook wait --root \"{root}\""
    )
}

/// The checkpoint setting: `usage.checkpoint` when a whole number 50 to 99.
pub fn checkpoint_percent(cfg: &Value) -> Option<i64> {
    let v = json::get(json::get(Some(cfg), "usage"), "checkpoint")?;
    v.as_i64().filter(|n| (50..=99).contains(n))
}

/// What the plugin is to hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Want {
    /// the question hook
    pub ask: bool,
    /// the checkpoint hook, on Windows only
    pub checkpoint: bool,
    /// the token saver's hook, on Windows only
    pub saver: bool,
    /// the approval hook of the user's own chats, on Windows only and only
    /// where there is a native exe ([Want::at])
    pub permits: bool,
}

impl Want {
    pub fn any(self) -> bool {
        self.ask || self.checkpoint || self.saver || self.permits
    }

    /// What of this `s` can hold: every hook but the token saver's is
    /// chatqd's, with nothing to fall back to.
    pub fn at(mut self, s: &Site) -> Want {
        let exe = s.exe.is_some();
        self.ask &= exe;
        self.checkpoint &= exe;
        self.permits &= exe;
        self
    }

    /// Is the approval hook all there is to it.
    fn permits_only(self) -> bool {
        self.permits && !self.ask && !self.checkpoint && !self.saver
    }

    /// What a line of the log calls the plugin by.
    fn what(self) -> &'static str {
        if self.ask {
            "question hook"
        } else if self.permits_only() {
            "approval hook"
        } else if self.saver && !self.checkpoint {
            "token saver hook"
        } else {
            "checkpoint hook"
        }
    }

    /// The plugin's description.
    fn description(self) -> &'static str {
        if self.ask {
            "chatq: answer Claude's questions from your phone"
        } else if self.permits_only() {
            "chatq: approve Claude's tool calls from your phone"
        } else if self.saver && !self.checkpoint {
            "chatq: every wait a background wait"
        } else {
            "chatq: a handoff note before the usage limit"
        }
    }
}

/// What is wanted, of the config, `saver` the setting
/// ([saver_on]). Approvals nobody set are wanted once a phone is paired.
// Deferred: DEFERRED.md "Live-chat approvals on a Mac"
pub fn wanted(cfg: &Value, saver: bool, fl: Flavour) -> Want {
    let a = ask_config(cfg, fl);
    Want {
        ask: a.on && !a.manual,
        checkpoint: cfg!(windows) && checkpoint_percent(cfg).is_some(),
        saver: cfg!(windows) && saver,
        permits: cfg!(windows)
            && permitlive::chosen(cfg)
                .unwrap_or_else(|| replyconfig::read(cfg, chrono::Utc::now(), fl).links),
    }
}

/// Is the token saver on in data/setup/choices.json: `warn` or `deny`. A
/// file missing, unreadable or of a newer format is off, as the hook reads
/// it.
pub fn saver_on(p: &Paths) -> bool {
    setupchoices::read(&p.setup_dir().join("choices.json")).token_saver != "off"
}

/// One hook of the plugin's hooks block.
struct Hook {
    event: &'static str,
    matcher: &'static str,
    command: String,
    timeout: i32,
    /// `statusMessage`: only the question hook has one, since the others
    /// would show on every call
    status: Option<&'static str>,
}

fn hooks(want: Want, s: &Site) -> Vec<Hook> {
    let mut v = Vec::new();
    if want.ask
        && let Some(exe) = s.exe
    {
        v.push(Hook {
            event: "PermissionRequest",
            matcher: "AskUserQuestion",
            command: ask_command(exe, s.root),
            timeout: ASK_TIMEOUT,
            status: Some("chatq: your phone can answer this too"),
        });
    }
    // after the question's, under the same event
    if want.permits
        && let Some(exe) = s.exe
    {
        v.push(Hook {
            event: "PermissionRequest",
            matcher: "*",
            command: permit_command(exe, s.root),
            timeout: PERMIT_TIMEOUT,
            status: None,
        });
    }
    if want.checkpoint
        && let Some(exe) = s.exe
    {
        v.push(Hook {
            event: "PostToolUse",
            matcher: "*",
            command: checkpoint_command(exe, s),
            timeout: CHECKPOINT_TIMEOUT,
            status: None,
        });
    }
    if want.saver {
        v.push(Hook {
            event: "PreToolUse",
            matcher: "Bash|Monitor",
            command: saver_command(s.root),
            timeout: SAVER_TIMEOUT,
            status: None,
        });
    }
    v
}

/// The hooks as the plugin's hooks.json holds them.
fn hooks_block(want: Want, s: &Site) -> Value {
    let mut block = Map::new();
    for h in hooks(want, s) {
        let mut o = json!({"type": "command", "command": h.command, "timeout": h.timeout});
        if let Some(t) = h.status {
            o["statusMessage"] = json!(t);
        }
        // an event's hooks are a list: the question's and the approval's
        // share one
        if let Value::Array(a) = block.entry(h.event).or_insert_with(|| json!([])) {
            a.push(json!({"matcher": h.matcher, "hooks": [o]}));
        }
    }
    Value::Object(block)
}

/// The version of the plugin wanted: chatq's `version`, a
/// dash and the first four bytes of SHA-256 over the hooks' events, matchers,
/// timeouts and commands as plain lines.
pub fn version(version: &str, want: Want, s: &Site) -> String {
    let lines: Vec<String> = hooks(want, s)
        .iter()
        .map(|h| format!("{}|{}|{}|{}", h.event, h.matcher, h.timeout, h.command))
        .collect();
    let h = Sha256::digest(lines.join("\n").as_bytes());
    format!("{version}-{}", hex4(&h))
}

fn hex4(h: &[u8]) -> String {
    h[..4].iter().map(|b| format!("{b:02x}")).collect()
}

/// The plugin's files: the local marketplace and its one
/// plugin, at `ver`, each file by its path under `data/claude-plugin`.
pub fn plugin_files(ver: &str, want: Want, s: &Site) -> [(&'static str, Value); 3] {
    let desc = want.at(s).description();
    [
        (
            ".claude-plugin/marketplace.json",
            json!({"name": MARKET, "owner": {"name": "chatq"},
                "plugins": [{"name": PLUGIN, "source": "./chatq-ask", "description": desc}]}),
        ),
        (
            "chatq-ask/.claude-plugin/plugin.json",
            json!({"name": PLUGIN, "version": ver, "description": desc}),
        ),
        (
            "chatq-ask/hooks/hooks.json",
            json!({"hooks": hooks_block(want, s)}),
        ),
    ]
}

/// One `claude` command: its exit code and what it printed, both streams,
/// trimmed; -1 and why where it did not
/// run.
pub type Cli<'a> = &'a mut dyn FnMut(&[&str]) -> (i32, String);

/// What [sync] works on.
#[derive(Clone, Copy)]
pub struct Setup<'a> {
    pub paths: &'a Paths,
    /// chatq's version
    pub version: &'a str,
    pub want: Want,
    pub site: Site<'a>,
    /// `$script:ChatClaudeHome`
    pub claude_home: &'a Path,
    pub now: Instant,
    pub fl: Flavour,
}

/// The plugin as Claude Code has it.
#[derive(Default)]
struct State {
    blocked: bool,
    installed: bool,
    stale: bool,
}

/// Where the question hook stands, for chatnotify's status line. `manual`: the hook is one the
/// user pasted into their settings, which are read and never written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HookState {
    pub blocked: bool,
    pub installed: bool,
    pub stale: bool,
}

pub fn hook_state(s: &Setup, manual: bool, cli: Cli) -> HookState {
    if manual {
        let settings = std::fs::read(s.claude_home.join("settings.json")).unwrap_or_default();
        let text = String::from_utf8_lossy(&settings).to_lowercase();
        return HookState {
            // the policy, read as the plugin's state reads it
            blocked: state(s, "", &mut |_| (1, String::new())).blocked,
            // chatqd's own line, or the PowerShell one a user pasted before
            installed: (text.contains("ask-hook.ps1") || text.contains("ask-hook --root"))
                && text.contains("\"permissionrequest\""),
            stale: false,
        };
    }
    let s = &Setup {
        want: s.want.at(&s.site),
        ..*s
    };
    let st = state(s, &version(s.version, s.want, &s.site), cli);
    HookState {
        blocked: st.blocked,
        installed: st.installed,
        stale: st.stale,
    }
}

/// The plugin put in place as a watcher
/// starts, installed, or updated where it is an older one or holds other
/// hooks. data/ask/hook.json keeps the version last put in place, so a start
/// with nothing to do runs no claude at all. The checkpoint's gate is put
/// back when missing: with none its hook does nothing. What happened as one
/// line for the log, or None for nothing to do.
pub fn sync(s: &Setup, cli: Cli) -> Option<String> {
    let s = &Setup {
        want: s.want.at(&s.site),
        ..*s
    };
    if !s.want.any() {
        return None;
    }
    match place(s, cli) {
        Ok(said) => said.map(|t| format!("{} {t}", s.want.what())),
        Err(e) => Some(format!("question hook not checked: {e}")),
    }
}

fn place(s: &Setup, cli: Cli) -> std::io::Result<Option<String>> {
    let gate = Path::new(&s.paths.data).join("checkpoint").join("gate");
    if s.want.checkpoint && !gate.exists() {
        save_text(&gate, "0 -\n")?;
    }
    let mark = s.paths.ask_dir().join("hook.json");
    let ver = version(s.version, s.want, &s.site);
    let have = read_json(&mark, s.fl);
    if ieq(&to_ps_string(get(have.as_ref(), "version")), &ver) {
        return Ok(None);
    }
    let why = match on_disk(s) {
        OnDisk::Unparsed => Some("its hooks.json does not read as JSON - mend it"),
        OnDisk::Edited { ps: true } => {
            Some("its hooks.json still runs PowerShell and holds edits of your own")
        }
        _ => None,
    };
    if let Some(why) = why {
        return Ok(Some(format!(
            "left as it is: {why}, or delete data/claude-plugin and restart the watcher"
        )));
    }
    let st = state(s, &ver, cli);
    if st.blocked {
        let why = "not installed: the Claude Code policy allows managed hooks only";
        return Ok(Some(why.into()));
    }
    let mut say = "in place".to_string();
    if !st.installed || st.stale {
        if let Err(why) = install(s, cli)? {
            return Ok(Some(format!("not installed: {why}")));
        }
        let how = if st.stale { "updated" } else { "installed" };
        say = format!("{how} - reload a VS Code window for the chats open in it");
    }
    let done = json!({"version": ver, "at": stamp_utc(s.now)});
    save_text(&mark, &json_text(&done, Flavour::Desktop))?;
    Ok(Some(say))
}

/// The plugin's hooks.json as it stands.
enum OnDisk {
    /// none, or no plugin.json to hold it against
    Absent,
    /// there, and not JSON: somebody's hand, for every write here is whole
    Unparsed,
    /// what was written
    Written,
    /// it does not give the hash its plugin.json's version ends in; `ps`
    /// where one of its lines runs a PowerShell script
    Edited { ps: bool },
}

fn hooks_file(s: &Setup) -> PathBuf {
    let root = PathBuf::from(paths::join(&s.paths.data, "claude-plugin")).join(PLUGIN);
    root.join("hooks").join("hooks.json")
}

fn on_disk(s: &Setup) -> OnDisk {
    let root = PathBuf::from(paths::join(&s.paths.data, "claude-plugin")).join(PLUGIN);
    let file = hooks_file(s);
    let plugin = root.join(".claude-plugin").join("plugin.json");
    if !file.is_file() {
        return OnDisk::Absent;
    }
    let Some(hooks) = read_json(&file, s.fl) else {
        return OnDisk::Unparsed;
    };
    let Some(plugin) = read_json(&plugin, s.fl) else {
        return OnDisk::Absent;
    };
    let Some(events) = hooks["hooks"].as_object() else {
        return OnDisk::Edited { ps: false };
    };
    let mut lines = Vec::new();
    let mut ps = false;
    for (event, list) in events {
        for entry in list.as_array().into_iter().flatten() {
            for h in entry["hooks"].as_array().into_iter().flatten() {
                let command = to_ps_string(get(Some(h), "command"));
                ps |= command.to_ascii_lowercase().contains(".ps1");
                lines.push(format!(
                    "{event}|{}|{}|{command}",
                    to_ps_string(get(Some(entry), "matcher")),
                    to_ps_string(get(Some(h), "timeout")),
                ));
            }
        }
    }
    let written = hex4(&Sha256::digest(lines.join("\n").as_bytes()));
    if to_ps_string(get(Some(&plugin), "version")).ends_with(&format!("-{written}")) {
        OnDisk::Written
    } else {
        OnDisk::Edited { ps }
    }
}

/// Is hooks.json one chatq itself writes, whatever is ticked: a write cut
/// short leaves it under the last plugin.json's hash, and it is no edit.
fn ours(s: &Setup) -> bool {
    let Some(have) = read_json(&hooks_file(s), s.fl) else {
        return false;
    };
    (0..16u8).any(|n| {
        let want = Want {
            ask: n & 1 != 0,
            checkpoint: n & 2 != 0,
            saver: n & 4 != 0,
            permits: n & 8 != 0,
        };
        let [_, _, (_, hooks)] = plugin_files("", want.at(&s.site), &s.site);
        have == hooks
    })
}

/// `hooks.json.bak`, or the first of `.bak.2`, `.bak.3`, ... that is free: a
/// backup is never written over.
fn free_backup(file: &Path) -> PathBuf {
    let first = file.with_extension("json.bak");
    let mut path = first.clone();
    let mut n = 1;
    while path.symlink_metadata().is_ok() {
        n += 1;
        let mut name = first.clone().into_os_string();
        name.push(format!(".{n}"));
        path = name.into();
    }
    path
}

/// [plugin_files] in the order they are written: plugin.json, with the hooks'
/// hash, last. A write cut short then leaves hooks.json new under the old
/// hash, which is repaired at the next start, never old hooks under the new
/// hash, which would read as the user's edit.
fn in_write_order(ver: &str, want: Want, s: &Site) -> [(&'static str, Value); 3] {
    let [market, plugin, hooks] = plugin_files(ver, want, s);
    [market, hooks, plugin]
}

/// What a `claude ... --json` printed, as a list: its one value is a list of
/// one, and text that does not parse is none.
fn list(out: &str, fl: Flavour) -> Vec<Value> {
    match json::parse_tolerant_in(out.as_bytes(), fl).value {
        Some(Value::Array(a)) => a,
        Some(v) => vec![v],
        None => Vec::new(),
    }
}

fn state(s: &Setup, ver: &str, cli: Cli) -> State {
    static MANAGED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)"allowManagedHooksOnly"\s*:\s*true"#).expect("a valid pattern")
    });
    let settings = std::fs::read(s.claude_home.join("settings.json")).unwrap_or_default();
    let mut st = State {
        blocked: MANAGED.is_match(&String::from_utf8_lossy(&settings)),
        ..State::default()
    };
    let (code, out) = cli(&["plugin", "list", "--json"]);
    if code != 0 {
        return st;
    }
    for p in list(&out, s.fl) {
        let text = |n: &str| to_ps_string(get(Some(&p), n));
        let id = Some(text("id"))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| text("name"));
        if !ieq(&id, ID) && !ieq(&id, PLUGIN) {
            continue;
        }
        st.installed = true;
        let v = text("version");
        if !v.is_empty() && !ieq(&v, ver) {
            st.stale = true;
        }
    }
    st
}

/// Install with no `-Manual`: the plugin's files
/// written, then Claude Code's own CLI asked: the marketplace added (removed
/// first when one of that name points elsewhere), the plugin installed, or
/// updated when it is there. The inner Err is what it says of a refusal.
pub fn install(s: &Setup, cli: Cli) -> std::io::Result<Result<(), String>> {
    let s = &Setup {
        want: s.want.at(&s.site),
        ..*s
    };
    let ver = &version(s.version, s.want, &s.site);
    let root = paths::join(&s.paths.data, "claude-plugin");
    // asked for by hand, the plugin is written over an edit: kept beside it
    if matches!(on_disk(s), OnDisk::Unparsed | OnDisk::Edited { .. }) && !ours(s) {
        let file = hooks_file(s);
        std::fs::copy(&file, free_backup(&file))?;
    }
    for (name, v) in in_write_order(ver, s.want, &s.site) {
        let path = name
            .split('/')
            .fold(PathBuf::from(&root), |d, part| d.join(part));
        save_text(&path, &json_text(&v, Flavour::Desktop))?;
    }
    // looked at again, for the other callers
    let st = state(s, ver, cli);
    if st.blocked {
        let why = if s.want.ask {
            "the phone can show questions, not answer them"
        } else {
            "a hook of chatq's would not run"
        };
        return Ok(Err(format!(
            "your Claude Code policy allows only managed hooks - {why}"
        )));
    }
    let (code, out) = cli(&["plugin", "marketplace", "list", "--json"]);
    let markets = if code == 0 {
        list(&out, s.fl)
    } else {
        Vec::new()
    };
    let here = std::path::absolute(&root)?.to_string_lossy().to_lowercase();
    let here = here.trim_end_matches('\\');
    let mine = markets
        .iter()
        .find(|m| ieq(&to_ps_string(get(Some(m), "name")), MARKET))
        .map(|m| m.to_string().replace("\\\\", "\\").to_lowercase());
    let mut ask = |what: &str, args: &[&str]| {
        let mut all = vec!["plugin"];
        all.extend(args);
        match cli(&all) {
            (0, _) => Ok(()),
            (code, out) => Err(format!(
                "claude plugin {what} failed: {}",
                match out.lines().next() {
                    Some(l) if !out.is_empty() => l.to_string(),
                    _ => format!("exit {code}"),
                }
            )),
        }
    };
    let elsewhere = mine.as_ref().is_some_and(|m| !m.contains(here));
    let known = mine.is_some() && !elsewhere;
    let mut steps: Vec<(&str, Vec<&str>)> = Vec::new();
    if elsewhere {
        steps.push(("marketplace remove", vec!["marketplace", "remove", MARKET]));
    }
    if !known {
        steps.push((
            "marketplace add",
            vec!["marketplace", "add", &root, "--scope", "user"],
        ));
    }
    if st.installed {
        steps.push(("marketplace update", vec!["marketplace", "update", MARKET]));
        steps.push(("update", vec!["update", ID]));
    } else {
        steps.push(("install", vec!["install", ID, "--scope", "user"]));
    }
    Ok(steps.iter().try_for_each(|(what, args)| ask(what, args)))
}

/// The plugin and its marketplace
/// removed by Claude Code's CLI, one that is not there counting as removed;
/// then the plugin's files and data/ask/hook.json. The Err is what it says of
/// a refusal, and leaves the files.
pub fn uninstall(s: &Setup, cli: Cli) -> Result<(), String> {
    static NOT_INSTALLED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("(?i)not (installed|found)").expect("a valid pattern"));
    static NOT_KNOWN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new("(?i)not (found|configured)").expect("a valid pattern"));
    let mut ask = |what: &str, gone: &Regex, args: &[&str]| {
        let (code, out) = cli(args);
        if code == 0 || gone.is_match(&out) {
            return Ok(());
        }
        let first = out.split('\n').next().unwrap_or_default();
        Err(format!("claude plugin {what} failed: {first}"))
    };
    ask("uninstall", &NOT_INSTALLED, &["plugin", "uninstall", ID])?;
    ask(
        "marketplace remove",
        &NOT_KNOWN,
        &["plugin", "marketplace", "remove", MARKET],
    )?;
    let _ = std::fs::remove_dir_all(paths::join(&s.paths.data, "claude-plugin"));
    let _ = std::fs::remove_file(s.paths.ask_dir().join("hook.json"));
    Ok(())
}

/// What the plugin holds besides the question
/// hook, for a line to the user.
pub fn holds_text(want: &Want) -> String {
    let mut names: Vec<&str> = [
        (want.checkpoint, "checkpoint"),
        (want.saver, "token saver"),
        (want.permits, "approval"),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect();
    if names.is_empty() {
        names.push("checkpoint");
    }
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => {
            format!("the {} and {last} hooks", rest.join(", "))
        }
        _ => format!("the {} hook", names[0]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use std::fs;

    fn site<'a>(root: &'a str, exe: Option<&'a str>) -> Site<'a> {
        Site {
            root,
            data: "C:\\r\\data",
            exe,
        }
    }

    #[test]
    fn the_wrapper_runs_chatqd_or_nothing() {
        let c = ask_command("C:\\x'y\\chatqd.exe", "C:\\a b\\Chat");
        assert_eq!(
            c,
            "[ -x 'C:/x'\\''y/chatqd.exe' ] && exec 'C:/x'\\''y/chatqd.exe' ask-hook --root 'C:/a b/Chat'; exit 0"
        );
        let s = site("C:\\r", Some("C:\\r\\chatqd.exe"));
        assert!(checkpoint_command("C:\\r\\chatqd.exe", &s).ends_with(" && exit 0; exit 0"));
        // with no chatqd there is no hook of its own
        let all = Want {
            ask: true,
            checkpoint: true,
            saver: false,
            permits: true,
        };
        assert!(!all.at(&site("C:\\r", None)).any());
    }

    #[test]
    fn the_version_names_the_exe_and_the_wants() {
        let fl = Flavour::Desktop;
        const EXE: Option<&str> = Some("C:\\r\\bin\\chatqd.exe");
        let v = |cfg: Value, saver: bool, exe: Option<&str>| {
            version("1.5.0", wanted(&cfg, saver, fl), &site("C:\\r", exe))
        };
        let on = v(json!({}), false, EXE);
        assert!(on.starts_with("1.5.0-"));
        assert_ne!(on, v(json!({}), false, Some("C:\\x")));
        // the manual setting and an off one want no question hook: the same
        // empty hash, a checkpoint and a saver apart
        let off = json!({"ask": {"on": false}});
        assert_eq!(
            v(off.clone(), false, EXE),
            v(json!({"ask": {"manual": true}}), false, EXE),
        );
        if cfg!(windows) {
            let cp = json!({"ask": {"on": false}, "usage": {"checkpoint": 90}});
            assert_ne!(v(off.clone(), false, EXE), v(cp, false, EXE));
            assert_ne!(v(off, false, EXE), v(json!({}), true, EXE));
            assert_ne!(on, v(json!({}), true, EXE));
        }
    }

    /// A Claude Code of the test's own: what it lists, the commands it was
    /// given, and one that fails.
    #[derive(Default)]
    struct Fake {
        plugins: String,
        markets: String,
        fail: Option<(&'static str, i32, &'static str)>,
        ran: Vec<String>,
    }

    impl Fake {
        fn cli(&mut self, args: &[&str]) -> (i32, String) {
            let line = args.join(" ");
            self.ran.push(line.clone());
            if let Some((cmd, code, out)) = self.fail
                && line.starts_with(cmd)
            {
                return (code, out.into());
            }
            match line.as_str() {
                "plugin list --json" => (0, self.plugins.clone()),
                "plugin marketplace list --json" => (0, self.markets.clone()),
                _ => (0, String::new()),
            }
        }
    }

    /// A fresh root under native/target/test-data (never %TEMP%).
    fn root(name: &str) -> Paths {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("askplugin-{name}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Paths::new(&std::path::absolute(d).unwrap().to_string_lossy())
    }

    const ASK: Want = Want {
        ask: true,
        checkpoint: false,
        saver: false,
        permits: false,
    };

    #[test]
    fn the_approval_hook_shares_the_questions_event_and_needs_an_exe() {
        let p = root("permits");
        let site = |exe| Site {
            root: "C:\\chatq",
            data: &p.data,
            exe,
        };
        let s = site(Some("C:\\chatq\\bin\\chatqd.exe"));
        let both = Want {
            permits: true,
            ..ASK
        };
        let block = hooks_block(both, &s);
        let list = &block["PermissionRequest"];
        assert_eq!(list[0]["matcher"], "AskUserQuestion");
        assert_eq!(
            list[1],
            json!({"matcher": "*", "hooks": [{"type": "command", "timeout": 43260,
                "command": "[ -x 'C:/chatq/bin/chatqd.exe' ] && exec 'C:/chatq/bin/chatqd.exe' permit-hook --root 'C:/chatq'; exit 0"}]})
        );
        assert_ne!(version("1", both, &s), version("1", ASK, &s));
        assert_eq!(both.what(), "question hook");

        let alone = Want {
            permits: true,
            ..Want::default()
        };
        let files = plugin_files("1", alone, &s);
        assert_eq!(
            files[1].1["description"],
            "chatq: approve Claude's tool calls from your phone"
        );
        assert_eq!(alone.what(), "approval hook");

        // with no native exe there is nothing to run it
        let none = site(None);
        assert!(!alone.at(&none).any());
        assert_eq!(version("1", both, &none), version("1", ASK, &none));
        assert!(hooks_block(alone, &none).as_object().unwrap().is_empty());
    }

    fn go(p: &Paths, want: Want, f: &mut Fake) -> Option<String> {
        let s = Setup {
            paths: p,
            version: "1.5.0",
            want,
            site: Site {
                root: &p.root,
                data: &p.data,
                exe: Some("C:\\r\\bin\\chatqd.exe"),
            },
            claude_home: Path::new(&p.root),
            now: Utc::now(),
            fl: Flavour::Desktop,
        };
        sync(&s, &mut |a: &[&str]| f.cli(a))
    }

    #[test]
    fn a_first_start_installs_the_plugin_and_the_next_runs_no_claude() {
        let p = root("install");
        let mut f = Fake {
            plugins: "[]".into(),
            markets: "[]".into(),
            ..Fake::default()
        };
        assert_eq!(go(&p, Want::default(), &mut f), None);
        assert!(f.ran.is_empty(), "nothing is wanted");
        let said = go(&p, ASK, &mut f);
        assert_eq!(
            said.as_deref(),
            Some("question hook installed - reload a VS Code window for the chats open in it")
        );
        let dir = paths::join(&p.data, "claude-plugin");
        let want = [
            "plugin list --json".to_string(),
            "plugin list --json".into(),
            "plugin marketplace list --json".into(),
            format!("plugin marketplace add {dir} --scope user"),
            "plugin install chatq-ask@chatq-local --scope user".into(),
        ];
        assert_eq!(f.ran, want);
        let read = |n: &str| read_json(&Path::new(&dir).join(n), Flavour::Desktop).unwrap();
        let mark = read_json(&p.ask_dir().join("hook.json"), Flavour::Desktop).unwrap();
        assert_eq!(
            read("chatq-ask/.claude-plugin/plugin.json")["version"],
            mark["version"]
        );
        assert_eq!(
            read(".claude-plugin/marketplace.json")["plugins"][0]["name"],
            "chatq-ask"
        );
        let hooks = &read("chatq-ask/hooks/hooks.json")["hooks"];
        assert_eq!(hooks["PermissionRequest"][0]["hooks"][0]["timeout"], 43260);
        assert!(hooks.get("PreToolUse").is_none());

        f.ran.clear();
        assert_eq!(go(&p, ASK, &mut f), None);
        assert!(f.ran.is_empty(), "{:?}", f.ran);

        // the token saver turned on is another version: an update
        f.plugins = json!([{"id": ID, "version": mark["version"], "scope": "user"}]).to_string();
        f.markets = json!([{"name": MARKET, "source": "directory", "path": dir}]).to_string();
        let both = Want { saver: true, ..ASK };
        let said = go(&p, both, &mut f).unwrap();
        assert!(said.starts_with("question hook updated - reload"), "{said}");
        assert_eq!(
            f.ran[3..],
            [
                "plugin marketplace update chatq-local",
                "plugin update chatq-ask@chatq-local"
            ]
        );
        let hooks = &read("chatq-ask/hooks/hooks.json")["hooks"];
        assert_eq!(hooks["PreToolUse"][0]["matcher"], "Bash|Monitor");
        assert_eq!(hooks["PreToolUse"][0]["hooks"][0]["timeout"], 10);
    }

    #[test]
    fn what_is_there_already_is_marked_and_a_stranger_market_replaced() {
        let p = root("there");
        let s = Site {
            root: &p.root,
            data: &p.data,
            exe: Some("C:\\r\\bin\\chatqd.exe"),
        };
        let ver = version("1.5.0", ASK, &s);
        let mut f = Fake {
            plugins: json!([{"name": "chatq-ask", "version": ver}]).to_string(),
            ..Fake::default()
        };
        assert_eq!(
            go(&p, ASK, &mut f).as_deref(),
            Some("question hook in place")
        );
        assert_eq!(f.ran, ["plugin list --json"]);

        fs::remove_file(p.ask_dir().join("hook.json")).unwrap();
        f = Fake {
            markets: json!([{"name": MARKET, "path": "C:\\another\\claude-plugin"}]).to_string(),
            fail: Some(("plugin install", 3, "no net\nmore")),
            ..Fake::default()
        };
        let saver = Want {
            saver: true,
            ..Want::default()
        };
        assert_eq!(
            go(&p, saver, &mut f).as_deref(),
            Some("token saver hook not installed: claude plugin install failed: no net")
        );
        assert_eq!(f.ran[3], "plugin marketplace remove chatq-local");
        assert!(
            f.ran[4].starts_with("plugin marketplace add "),
            "{:?}",
            f.ran
        );
        assert!(
            !p.ask_dir().join("hook.json").exists(),
            "not marked, so the next start tries again"
        );
        f.fail = Some(("plugin marketplace add", 2, ""));
        f.markets.clear();
        assert_eq!(
            go(&p, saver, &mut f).as_deref(),
            Some("token saver hook not installed: claude plugin marketplace add failed: exit 2")
        );
    }

    #[test]
    fn a_managed_policy_blocks_and_the_checkpoints_gate_is_put_back() {
        let p = root("policy");
        let mut f = Fake::default();
        fs::write(
            Path::new(&p.root).join("settings.json"),
            "{\"AllowManagedHooksOnly\" : true}",
        )
        .unwrap();
        let want = Want {
            checkpoint: true,
            ..Want::default()
        };
        assert_eq!(
            go(&p, want, &mut f).as_deref(),
            Some("checkpoint hook not installed: the Claude Code policy allows managed hooks only")
        );
        let gate = Path::new(&p.data).join("checkpoint").join("gate");
        assert_eq!(fs::read_to_string(gate).unwrap(), "0 -\n");
        assert_eq!(f.ran, ["plugin list --json"]);
    }

    #[test]
    fn an_old_powershell_plugin_is_rewritten_and_an_edited_one_is_left() {
        let old = "\"C:/ps.exe\" -File \"C:/r/src/ask-hook.ps1\"";
        let lines = format!("PermissionRequest|AskUserQuestion|43260|{old}");
        let hash = hex4(&Sha256::digest(lines.as_bytes()));
        for (name, command, left) in [
            ("old-ours", old.to_string(), false),
            ("old-edited", format!("{old} -Mine"), true),
        ] {
            let p = root(name);
            let dir = Path::new(&p.data).join("claude-plugin").join(PLUGIN);
            let hooks = json!({"hooks": {"PermissionRequest": [{"matcher": "AskUserQuestion",
                "hooks": [{"type": "command", "command": command, "timeout": 43260}]}]}});
            let plugin = json!({"name": PLUGIN, "version": format!("1.4.0-{hash}")});
            for (at, v) in [
                ("hooks/hooks.json", &hooks),
                (".claude-plugin/plugin.json", &plugin),
            ] {
                save_text(&dir.join(at), &v.to_string()).unwrap();
            }
            let mut f = Fake {
                plugins: "[]".into(),
                markets: "[]".into(),
                ..Fake::default()
            };
            let said = go(&p, ASK, &mut f).unwrap();
            let after = fs::read_to_string(dir.join("hooks/hooks.json")).unwrap();
            assert_eq!(said.contains("left as it is"), left, "{name} {said}");
            assert_eq!(after.contains(".ps1"), left, "{name} {after}");
            assert_eq!(f.ran.is_empty(), left, "{name} {:?}", f.ran);
        }
    }

    /// An update rewrites the PowerShell hook. Off Windows it adds nothing a
    /// Mac never had: no approval, checkpoint or saver hook, and with the
    /// questions switched off no hook at all.
    #[test]
    fn an_update_switches_no_approval_on_and_keeps_an_off_off() {
        let old = "\"C:/ps.exe\" -File \"C:/r/src/ask-hook.ps1\"";
        let lines = format!("PermissionRequest|AskUserQuestion|43260|{old}");
        let hash = hex4(&Sha256::digest(lines.as_bytes()));
        let hooks = json!({"hooks": {"PermissionRequest": [{"matcher": "AskUserQuestion",
            "hooks": [{"type": "command", "command": old, "timeout": 43260}]}]}});
        let plugin = json!({"name": PLUGIN, "version": format!("1.4.0-{hash}")});
        // a paired phone, which turns approvals on where nobody chose
        let paired = json!({"reply": {"on": true, "topic": {"value": "tt"},
            "key": {"value": "A".repeat(43)}}, "usage": {"checkpoint": 90}});
        let mut off = paired.clone();
        off["ask"] = json!({"on": false});
        off["permit"] = json!({"chats": false});
        off["usage"] = json!({"checkpoint": 0});
        for (name, cfg, saver) in [
            ("update-paired", &paired, true),
            ("update-off", &off, false),
        ] {
            let p = root(name);
            let dir = Path::new(&p.data).join("claude-plugin").join(PLUGIN);
            for (at, v) in [
                ("hooks/hooks.json", &hooks),
                (".claude-plugin/plugin.json", &plugin),
            ] {
                save_text(&dir.join(at), &v.to_string()).unwrap();
            }
            let mut f = Fake {
                plugins: "[]".into(),
                markets: "[]".into(),
                ..Fake::default()
            };
            let want = wanted(cfg, saver, Flavour::Desktop);
            go(&p, want, &mut f);
            let after = fs::read_to_string(dir.join("hooks/hooks.json")).unwrap();
            if name == "update-paired" {
                assert!(want.ask);
                assert_eq!(
                    [want.checkpoint, want.saver, want.permits],
                    [cfg!(windows); 3]
                );
                assert!(after.contains("ask-hook --root"), "{after}");
                for hook in ["permit-hook", "checkpoint-hook", "PreToolUse"] {
                    assert_eq!(after.contains(hook), cfg!(windows), "{hook}: {after}");
                }
            } else {
                assert!(!want.ask && !want.permits && !want.checkpoint && !want.saver);
                assert_eq!(after, hooks.to_string(), "left as it was");
                assert!(f.ran.is_empty(), "{:?}", f.ran);
            }
        }
    }

    #[test]
    fn a_write_cut_short_is_repaired_and_a_broken_hand_edit_is_left() {
        let old = "\"C:/ps.exe\" -File \"C:/r/src/ask-hook.ps1\"";
        let lines = format!("PermissionRequest|AskUserQuestion|43260|{old}");
        let hash = hex4(&Sha256::digest(lines.as_bytes()));
        let hooks = json!({"hooks": {"PermissionRequest": [{"matcher": "AskUserQuestion",
            "hooks": [{"type": "command", "command": old, "timeout": 43260}]}]}});
        let plugin = json!({"name": PLUGIN, "version": format!("1.4.0-{hash}")});
        let fake = || Fake {
            plugins: "[]".into(),
            markets: "[]".into(),
            ..Fake::default()
        };
        // stopped after each number of writes
        for cut in 0..=3 {
            let p = root(&format!("cut-{cut}"));
            let market = Path::new(&p.data).join("claude-plugin");
            let dir = market.join(PLUGIN);
            save_text(&dir.join("hooks/hooks.json"), &hooks.to_string()).unwrap();
            save_text(&dir.join(".claude-plugin/plugin.json"), &plugin.to_string()).unwrap();
            let mut f = fake();
            // what a whole run writes here, then only the first `cut` of it
            let site = Site {
                root: &p.root,
                data: &p.data,
                exe: Some("C:\\r\\bin\\chatqd.exe"),
            };
            let ver = version("1.5.0", ASK, &site);
            let order = in_write_order(&ver, ASK, &site);
            assert_eq!(
                order.each_ref().map(|f| f.0),
                [
                    ".claude-plugin/marketplace.json",
                    "chatq-ask/hooks/hooks.json",
                    "chatq-ask/.claude-plugin/plugin.json",
                ]
            );
            for (name, v) in &order[..cut] {
                save_text(&market.join(name), &json_text(v, Flavour::Desktop)).unwrap();
            }
            let said = go(&p, ASK, &mut f).unwrap();
            let after = fs::read_to_string(dir.join("hooks/hooks.json")).unwrap();
            assert!(!said.contains("left as it is"), "{cut} {said}");
            assert!(!after.contains(".ps1"), "{cut} {after}");
            // what chatq wrote itself is no edit to keep
            let bak = dir.join("hooks/hooks.json.bak");
            assert!(!bak.exists(), "{cut}");
        }
        let p = root("broken");
        let dir = Path::new(&p.data).join("claude-plugin").join(PLUGIN);
        save_text(&dir.join("hooks/hooks.json"), "{ mine").unwrap();
        save_text(&dir.join(".claude-plugin/plugin.json"), &plugin.to_string()).unwrap();
        let mut f = fake();
        let said = go(&p, ASK, &mut f).unwrap();
        assert!(said.contains("does not read as JSON"), "{said}");
        assert!(f.ran.is_empty(), "{:?}", f.ran);
        let file = dir.join("hooks/hooks.json");
        assert_eq!(fs::read_to_string(&file).unwrap(), "{ mine");
        // asked for by hand, it is written over and the edit kept beside it
        let site = Site {
            root: &p.root,
            data: &p.data,
            exe: Some("C:/r/chatqd.exe"),
        };
        let setup = Setup {
            paths: &p,
            version: "1.5.0",
            want: ASK,
            site,
            claude_home: Path::new(&p.root),
            now: Utc::now(),
            fl: Flavour::Desktop,
        };
        install(&setup, &mut |a: &[&str]| f.cli(a))
            .unwrap()
            .unwrap();
        let kept = file.with_extension("json.bak");
        assert_eq!(fs::read_to_string(&kept).unwrap(), "{ mine");
        // a second edit is kept beside the first, not over it
        save_text(&file, "{ mine too").unwrap();
        install(&setup, &mut |a: &[&str]| f.cli(a))
            .unwrap()
            .unwrap();
        assert_eq!(fs::read_to_string(&kept).unwrap(), "{ mine");
        let second = dir.join("hooks/hooks.json.bak.2");
        assert_eq!(fs::read_to_string(second).unwrap(), "{ mine too");
    }

    /// The watcher's start with the questions off and the checkpoint on puts
    /// the plugin in with the checkpoint hook alone and makes its gate; the
    /// next start runs no claude, and a gate gone is made again.
    #[cfg(windows)]
    #[test]
    fn the_checkpoint_alone_is_installed_once_and_its_gate_made_again() {
        let p = root("ck-alone");
        let mut f = Fake {
            plugins: "[]".into(),
            markets: "[]".into(),
            ..Fake::default()
        };
        let want = Want {
            checkpoint: true,
            ..Want::default()
        };
        let said = go(&p, want, &mut f).unwrap();
        assert!(said.contains("installed"), "{said}");
        let file = Path::new(&p.data).join("claude-plugin/chatq-ask/hooks/hooks.json");
        let hooks = read_json(&file, Flavour::Desktop).unwrap();
        let text = hooks.to_string();
        assert_eq!(hooks["hooks"].as_object().unwrap().len(), 1, "{text}");
        assert!(text.contains("checkpoint-hook"), "{text}");
        assert!(!text.contains("ask-hook"), "{text}");
        let gate = Path::new(&p.data).join("checkpoint").join("gate");
        assert_eq!(fs::read_to_string(&gate).unwrap(), "0 -\n");
        f.ran.clear();
        assert_eq!(go(&p, want, &mut f), None);
        assert!(f.ran.is_empty(), "{:?}", f.ran);
        fs::remove_file(&gate).unwrap();
        assert_eq!(go(&p, want, &mut f), None);
        assert_eq!(fs::read_to_string(&gate).unwrap(), "0 -\n");
        assert!(f.ran.is_empty(), "{:?}", f.ran);
    }

    /// `-Ask on -Manual` through [crate::askchange::set_ask_manual], with a
    /// claude of the test's own: the lines' texts, and the commands run.
    fn manual(p: &Paths, f: &mut Fake) -> String {
        let s = Setup {
            paths: p,
            version: "1.5.0",
            want: Want::default(),
            site: Site {
                root: &p.root,
                data: &p.data,
                exe: Some("C:\\r\\bin\\chatqd.exe"),
            },
            claude_home: Path::new(&p.root),
            now: Utc::now(),
            fl: Flavour::Desktop,
        };
        let lines =
            crate::askchange::set_ask_manual(&s, &mut |a: &[&str]| f.cli(a), "my-ask-hook-line")
                .unwrap();
        lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Nothing is run for the question's hook: the block to paste is said and
    /// ask.on is set. With only the token saver wanting the plugin, the line
    /// names its hook, not the checkpoint's.
    #[test]
    fn manual_questions_print_the_block_and_name_the_hooks_installed() {
        for saver in [false, true] {
            let p = root(&format!("manual-{saver}"));
            fs::create_dir_all(p.setup_dir()).unwrap();
            let choice = if saver { "warn" } else { "off" };
            let choices = json!({"tokenSaver": choice}).to_string();
            fs::write(p.setup_dir().join("choices.json"), choices).unwrap();
            assert_eq!(saver_on(&p), saver);
            let mut f = Fake {
                plugins: "[]".into(),
                markets: "[]".into(),
                ..Fake::default()
            };
            let said = manual(&p, &mut f);
            assert!(said.contains("\"PermissionRequest\""), "{said}");
            assert!(said.contains("my-ask-hook-line"), "{said}");
            let cfg = read_json(&p.config(), Flavour::Desktop).unwrap();
            assert_eq!(cfg["ask"]["on"], true);
            assert_eq!(cfg["ask"]["manual"], true);
            if saver && cfg!(windows) {
                assert!(said.contains("the token saver hook is"), "{said}");
                assert!(!said.contains("checkpoint"), "{said}");
            } else if !saver {
                assert!(f.ran.is_empty(), "{:?}", f.ran);
            }
        }
    }

    /// With approvals on too, their hook is the plugin's and no part of the
    /// block to paste.
    #[cfg(windows)]
    #[test]
    fn the_manual_block_holds_no_approval_hook() {
        let p = root("manual-permits");
        fs::create_dir_all(p.config().parent().unwrap()).unwrap();
        fs::write(p.config(), r#"{"permit":{"chats":true}}"#).unwrap();
        let mut f = Fake {
            plugins: "[]".into(),
            markets: "[]".into(),
            ..Fake::default()
        };
        let said = manual(&p, &mut f);
        assert!(said.contains("my-ask-hook-line"), "{said}");
        assert!(!said.contains("permit-hook"), "{said}");
    }

    /// The pasted block in the user's settings reads as the hook installed.
    #[test]
    fn a_pasted_manual_block_reads_as_installed() {
        let p = root("manual-pasted");
        let home = Path::new(&p.root);
        let s = Setup {
            paths: &p,
            version: "1.5.0",
            want: Want::default(),
            site: Site {
                root: &p.root,
                data: &p.data,
                exe: None,
            },
            claude_home: home,
            now: Utc::now(),
            fl: Flavour::Desktop,
        };
        let mut f = Fake::default();
        let mut installed = || hook_state(&s, true, &mut |a: &[&str]| f.cli(a)).installed;
        assert!(!installed());
        let line = ask_command("C:/x/chatqd.exe", "C:/chat");
        let block = crate::askchange::manual_block(&line);
        fs::write(home.join("settings.json"), block.to_string()).unwrap();
        assert!(installed());
    }
}
