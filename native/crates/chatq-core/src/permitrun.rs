//! The permit run of [src/permit.ps1](src/permit.ps1), as far as a run's
//! start and end go: [config] and [ready] (is
//! this run to ask the phone), [new_run] (its folder, its `mcp.json` and
//! `settings.json`, the bridge's launch inside the first), and the close,
//! split for the journal into [close_read] and [close_write]. The asking
//! while it runs is [crate::permittick]'s. `claude` starts the bridge from
//! `mcp.json`, whoever started `claude`.
//!
//! Each function follows its PowerShell original. [new_run] reaches what is
//! not a file of its folder through [PermitIo], named for the function it
//! stands for, so the vector's call to `New-ChatqPermitRun` and this one
//! see the same effects in the same order. Windows only, as chatqd is: the
//! bridge's launch is `Get-ChatqPermitLaunch`'s Windows branch.
//! Vector: native/vectors/permit-run.json.

use crate::clifind::{cmp_version, parse_version};
use crate::fsx::list_dir;
use crate::fsx::read_json;
use crate::jobs::ps_int;
use crate::json::{eq_true, get, ieq, to_ps_string, truthy};
use crate::launch::{encode_command, join_path, ps_quote};
use crate::paths::{NEWLINE, Paths, SEP};
use crate::replyconfig;
use crate::replystate::{self, PermitClosed, PermitMoved};
use crate::runlaunch::{ExeFound, PERMIT_TOOL};
use crate::time::{Flavour, Instant, Zone};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// `$script:ChatqPermitMin`: the oldest Claude Code with
/// `--permission-prompts host|none`.
pub const MIN: &str = "2.1.259";

/// `$script:ChatqPermitDefaultTools`
const DEFAULT_TOOLS: [&str; 7] = [
    "Bash",
    "PowerShell",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
    "WebFetch",
];

/// `$script:ChatqPermitModes`: the modes that prompt at all.
const MODES: [&str; 4] = ["default", "manual", "acceptEdits", "auto"];

/// `$script:ChatqPermitTool`, [PERMIT_TOOL]: what the run's
/// `--permission-prompt-tool` names.
pub const TOOL: &str = PERMIT_TOOL;

/// [Get-ChatqPermitConfig](src/permit.ps1)'s answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// `On`: `permit.on -eq $true`
    pub on: bool,
    /// `WaitMinutes`: 1 to 25, 10 unset
    pub wait_minutes: i32,
    /// `Tools`: the names and `mcp__` patterns the phone may approve
    pub tools: Vec<String>,
    /// `MaxPerRun`, 10 unset
    pub max_per_run: i32,
}

/// [Get-ChatqPermitConfig](src/permit.ps1) of config.json's value `cfg`
/// (`$Cfg`, as [crate::config::read_config] reads it): the `permit` block
/// with its defaults. A field counts only when it is there and not null. A
/// number is read as `-as [int]` reads it (a fraction rounds half to even);
/// `permit` as a list of one is its item, as the `if` hands it on.
/// Deferred: DEFERRED.md "Numbers as a JSON read holds them"
pub fn config(cfg: &Value, fl: Flavour) -> Config {
    let p = crate::gates::unroll(get(Some(cfg), "permit").filter(|v| truthy(Some(v))));
    let has = |n: &str| get(p, n).filter(|v| !v.is_null());
    // `($p.x -as [int]) -ge 1`: a $null (or 0) cast fails it
    let count = |n: &str| has(n).and_then(|v| ps_int(Some(v), fl)).filter(|n| *n >= 1);
    let wait_minutes = count("waitMinutes").map_or(10, |n| n.min(25));
    // `@($p.tools).Count`: a list's items, else the one value
    let tools = match has("tools") {
        Some(Value::Array(a)) if !a.is_empty() => Some(a.iter().collect::<Vec<_>>()),
        Some(Value::Array(_)) | None => None,
        Some(v) => Some(vec![v]),
    }
    .map_or_else(
        || DEFAULT_TOOLS.map(String::from).to_vec(),
        |a| {
            a.into_iter()
                .map(|v| to_ps_string(Some(v)))
                .filter(|s| !s.is_empty())
                .collect()
        },
    );
    Config {
        on: has("on").is_some_and(|v| eq_true(Some(v))),
        wait_minutes,
        tools,
        max_per_run: count("maxPerRun").unwrap_or(10),
    }
}

/// [Get-ChatqPermitMode](src/permit.ps1): the mode a run goes in as
/// Invoke-ChatqRun picks it.
pub fn mode(job: &Value) -> String {
    let m = to_ps_string(get(Some(job), "mode"));
    if !m.is_empty() {
        return m;
    }
    let m = to_ps_string(get(Some(job), "modeAtQueue"));
    if m.is_empty() { "default".into() } else { m }
}

/// [Test-ChatqCommandLinks](src/alerts.ps1): your command is set and carries
/// the reply link.
pub fn command_links(cfg: &Value) -> bool {
    truthy(get(Some(cfg), "command")) && eq_true(get(Some(cfg), "commandLinks"))
}

/// [Test-ChatqLinkChannel](src/phone.ps1): can any phone channel carry a
/// link a tap opens. Join and Web Push always can; your command when it is
/// given the link; ntfy only over https (`-match` reads the scheme in any case).
pub fn link_channel(cfg: &Value) -> bool {
    crate::pushconf::ready(cfg) || crate::pairing::link_channel(cfg)
}

/// [Test-ChatqPermitReady](src/permit.ps1)'s answer: `why` is None when
/// `ok`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    pub ok: bool,
    pub why: Option<String>,
}

/// `(Compare-ChatVersion $v $floor) -lt 0` negated: `Compare-ChatVersion`
/// gives `$null` for a version that will not parse, and `$null -lt 0` is
/// true there, so a version such as `weird` or `2.1.283-beta` is refused
/// (where [crate::clifind::version_ok] lets such a version pass).
fn at_least(version: &str, floor: &str) -> bool {
    match (parse_version(version), parse_version(floor)) {
        (Some(v), Some(f)) => cmp_version(&v, &f).is_ge(),
        _ => false,
    }
}

/// [Test-ChatqPermitReady](src/permit.ps1): does this run ask the phone.
/// Every one of the checks, or the run goes as before
/// (`--permission-prompts none`); the CLI is asked only when the others
/// pass, as `Find-ChatqExe` is, through `exe`. `Err` is `exe`'s: a throw in
/// PowerShell. chatqd's own finder has none.
pub fn ready(
    cfg: &Value,
    job: &Value,
    now: Instant,
    fl: Flavour,
    exe: impl FnOnce() -> Result<ExeFound, String>,
) -> Result<Ready, String> {
    let no = |w: &str| {
        Ok(Ready {
            ok: false,
            why: Some(w.to_string()),
        })
    };
    if !config(cfg, fl).on {
        return no("permissions from the phone are off");
    }
    let rc = replyconfig::read(cfg, now, fl);
    if !(rc.on && rc.paired) {
        return no("no phone is paired, or replies are off");
    }
    if !link_channel(cfg) {
        return no("no phone channel carries a link");
    }
    if !ieq(&to_ps_string(get(Some(job), "provider")), "claude") {
        return no("only Claude can ask mid-run");
    }
    if truthy(get(Some(job), "permitOff")) {
        return no("the bridge failed on this job before");
    }
    let m = mode(job);
    if !MODES.iter().any(|x| ieq(x, &m)) {
        return no(&format!("mode {m} never asks"));
    }
    let v = exe()?.version.filter(|v| !v.is_empty());
    match v {
        Some(v) if at_least(&v, MIN) => Ok(Ready {
            ok: true,
            why: None,
        }),
        Some(v) => no(&format!("Claude Code {v} is older than {MIN}")),
        None => no(&format!(
            "Claude Code (version unknown) is older than {MIN}"
        )),
    }
}

/// [Get-ChatqPermitDataRule](src/permit.ps1): chatq's data folder as a
/// Claude Code permission rule path: an absolute path is `//c/Users/...`
/// there, forward slashes, the drive letter lower case.
pub fn data_rule(path: &str) -> String {
    let p = path.replace('\\', "/");
    let p = p.trim_end_matches('/');
    let b = p.as_bytes();
    let drive = b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':';
    let p = if drive && (b.len() == 2 || b[2] == b'/') {
        format!("//{}{}", char::from(b[0].to_ascii_lowercase()), &p[2..])
    } else {
        p.to_string()
    };
    format!("{p}/**")
}

/// What [Get-ChatqPermitLaunch](src/permit.ps1) reads of the process: the
/// environment variables it names, and the Documents folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BridgeEnv {
    /// `$env:SystemRoot`; None or empty is `C:\Windows`
    pub system_root: Option<String>,
    pub user_profile: Option<String>,
    pub app_data: Option<String>,
    pub local_app_data: Option<String>,
    /// `$env:ProgramFiles`; None or empty is `C:\Program Files`
    pub program_files: Option<String>,
    /// `[Environment]::GetFolderPath('MyDocuments')`
    pub documents: String,
    /// Off Windows, the PowerShell the bridge starts: this process's own, as
    /// `(Get-Process -Id $PID).Path` names it there. None is the Windows
    /// shape, which the vectors ask for on any system.
    pub host: Option<String>,
}

impl BridgeEnv {
    /// This process's, as chatqd runs in the user's session. `_ps` is the
    /// PowerShell the watcher was started with.
    #[cfg(windows)]
    pub fn process(_ps: &str) -> BridgeEnv {
        let var = |n: &str| std::env::var(n).ok();
        BridgeEnv {
            system_root: var("SystemRoot"),
            user_profile: var("USERPROFILE"),
            app_data: var("APPDATA"),
            local_app_data: var("LOCALAPPDATA"),
            program_files: var("ProgramFiles"),
            documents: documents_folder().unwrap_or_default(),
            host: None,
        }
    }

    /// None of these folders is a Mac's, so the bridge gets none, and runs
    /// under `ps`.
    #[cfg(not(windows))]
    pub fn process(ps: &str) -> BridgeEnv {
        BridgeEnv {
            host: Some(ps.to_string()),
            ..BridgeEnv::default()
        }
    }
}

/// The known folder `FOLDERID_Documents`, as `GetFolderPath('MyDocuments')`
/// reads it: a redirected or OneDrive Documents folder is where it says,
/// never `%USERPROFILE%\Documents`.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn documents_folder() -> Option<String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    // SAFETY: the folder id is a valid static, the token is null (the
    // current user); a success hands back a CoTaskMem string, read once
    // and freed once.
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.as_ptr().cast()));
        s.filter(|s| !s.is_empty())
    }
}

/// [Get-ChatqPermitLaunch](src/permit.ps1)'s answer: how `claude` starts
/// the bridge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bridge {
    pub exe: String,
    pub args: Vec<String>,
    /// mcp.json's `env`, in its order
    pub env: Vec<(String, String)>,
    /// The command `-EncodedCommand` carries (`Command`)
    pub command: String,
}

/// [Get-ChatqPermitLaunch](src/permit.ps1): Windows PowerShell, no profile,
/// `-ExecutionPolicy Bypass` for that process alone, dot-sourcing `script`
/// (`$script:ChatqScriptPath`) with `CHATQ_OVERLAY` and `CHATQ_ROLE=permit`
/// set and calling `Start-ChatqPermitBridge`. `wait_seconds` above 0 is the
/// bridge's deadline in place of `permit.waitMinutes` (a test seam);
/// `exe_seam` names the exe in place of Windows PowerShell
/// (`$script:ChatqPermitExeSeam`). `native` is the exe the hooks' decision
/// picked (native/SPEC.md 5.5.4), and with no seam makes the launch
/// `chatqd permit` (native/SPEC.md 5.5.3). With `env.host`, the launch off
/// Windows: that PowerShell, and no variables. `Err` is a throw: no Documents
/// folder.
#[allow(clippy::too_many_arguments)]
pub fn bridge(
    paths: &Paths,
    script: &str,
    job_id: &str,
    run_id: &str,
    wait_seconds: u32,
    exe_seam: Option<&str>,
    native: Option<&str>,
    env: &BridgeEnv,
) -> Result<Bridge, String> {
    let pick = |v: &Option<String>| v.clone().filter(|v| !v.is_empty());
    let root = pick(&env.system_root).unwrap_or_else(|| r"C:\Windows".into());
    if let (None, Some(exe)) = (exe_seam.filter(|s| !s.is_empty()), native) {
        // `permit --root R --job J --run N [--wait S]`, and the env names
        // the PowerShell launch has but PSModulePath: the profile variables
        // serve DPAPI, and only PSModulePath served PowerShell's module load
        let mut args: Vec<String> = [
            "permit",
            "--root",
            &paths.root,
            "--job",
            job_id,
            "--run",
            run_id,
        ]
        .map(String::from)
        .into();
        if wait_seconds > 0 {
            args.extend(["--wait".to_string(), wait_seconds.to_string()]);
        }
        let mut vars = vec![("SystemRoot".to_string(), root)];
        for (n, v) in [
            ("USERPROFILE", &env.user_profile),
            ("APPDATA", &env.app_data),
            ("LOCALAPPDATA", &env.local_app_data),
        ] {
            if let Some(v) = pick(v) {
                vars.push((n.to_string(), v));
            }
        }
        return Ok(Bridge {
            exe: exe.to_string(),
            args,
            env: vars,
            command: String::new(),
        });
    }
    let host = pick(&env.host);
    let exe = match exe_seam.filter(|s| !s.is_empty()) {
        Some(s) => s.to_string(),
        None => host.clone().unwrap_or_else(|| {
            join_path(
                &root,
                r"System32\WindowsPowerShell\v1.0\powershell.exe",
                SEP,
            )
        }),
    };
    let log = join_path(&paths.logs, "permit.log", SEP);
    let wait = if wait_seconds > 0 {
        format!(" -WaitSeconds {wait_seconds}")
    } else {
        String::new()
    };
    let command = format!(
        "$ProgressPreference = 'SilentlyContinue'; $env:CHATQ_OVERLAY = '1'; $env:CHATQ_ROLE = 'permit'; \
         try {{ . {} *> $null }} catch {{ try {{ [void][IO.Directory]::CreateDirectory({}); \
         [IO.File]::AppendAllText({}, (Get-Date).ToString('o') + '  bridge: the script did not load: ' + $_.Exception.Message + [char]10) }} catch {{}}; exit 1 }}; \
         Remove-Item -LiteralPath 'env:PSExecutionPolicyPreference', 'env:CHATQ_OVERLAY' -EA SilentlyContinue; \
         exit (Start-ChatqPermitBridge -JobId {} -RunId {}{wait})",
        ps_quote(script),
        ps_quote(&paths.logs),
        ps_quote(&log),
        ps_quote(job_id),
        ps_quote(run_id),
    );
    let args = [
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-OutputFormat",
        "Text",
        "-EncodedCommand",
    ]
    .map(String::from)
    .into_iter()
    .chain([encode_command(&command)])
    .collect();
    // the variables below are Windows'; a Mac has no Documents folder to
    // refuse the launch over
    if host.is_some() {
        return Ok(Bridge {
            exe,
            args,
            env: Vec::new(),
            command,
        });
    }
    let mut vars = vec![("SystemRoot".to_string(), root.clone())];
    for (n, v) in [
        ("USERPROFILE", &env.user_profile),
        ("APPDATA", &env.app_data),
        ("LOCALAPPDATA", &env.local_app_data),
    ] {
        if let Some(v) = pick(v) {
            vars.push((n.to_string(), v));
        }
    }
    // `Join-Path ''` throws, as a Documents folder this account lacks does
    if env.documents.is_empty() {
        return Err(
            "Cannot bind argument to parameter 'Path' because it is an empty string.".into(),
        );
    }
    let pf = pick(&env.program_files).unwrap_or_else(|| r"C:\Program Files".into());
    let mods = [
        join_path(&env.documents, r"WindowsPowerShell\Modules", SEP),
        join_path(&pf, r"WindowsPowerShell\Modules", SEP),
        join_path(&root, r"System32\WindowsPowerShell\v1.0\Modules", SEP),
    ];
    vars.push(("PSModulePath".to_string(), mods.join(";")));
    Ok(Bridge {
        exe,
        args,
        env: vars,
        command,
    })
}

/// `ConvertTo-Json -Depth 8` of `v` as `fl`'s PowerShell lays it out, for the
/// shapes the permit's files hold (objects, lists, text, booleans). 5.1
/// writes 4-space steps, aligns what a property opens to where its brace
/// stands, puts two spaces after each colon and escapes `'`, `<`, `>` and
/// `&`; pwsh 7 writes 2-space steps, one space and none of those. Both
/// escape `"`, `\`, the control characters and U+0085, U+2028 and U+2029.
pub fn json_text(v: &Value, fl: Flavour) -> String {
    let mut out = String::new();
    write_json(v, fl, 0, 0, &mut out);
    out
}

/// `ConvertTo-Json -Compress` of `v` as `fl`'s PowerShell writes it: no
/// white space, the strings escaped as [json_text] escapes them.
pub fn json_compact(v: &Value, fl: Flavour) -> String {
    fn go(v: &Value, fl: Flavour, out: &mut String) {
        match v {
            Value::String(s) => json_str(s, fl, out),
            Value::Array(a) => {
                out.push('[');
                for (i, x) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    go(x, fl, out);
                }
                out.push(']');
            }
            Value::Object(m) => {
                out.push('{');
                for (i, (k, x)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    json_str(k, fl, out);
                    out.push(':');
                    go(x, fl, out);
                }
                out.push('}');
            }
            v => out.push_str(&v.to_string()),
        }
    }
    let mut out = String::new();
    go(v, fl, &mut out);
    out
}

fn json_str(s: &str, fl: Flavour, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || matches!(c, '\u{85}' | '\u{2028}' | '\u{2029}') => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            '\'' | '<' | '>' | '&' if fl == Flavour::Desktop => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// `col` is where the container being written opens (5.1 indents by it),
/// `depth` how deep it is (pwsh 7 indents by it).
fn write_json(v: &Value, fl: Flavour, col: usize, depth: usize, out: &mut String) {
    let (open, close, items): (char, char, Vec<(Option<&str>, &Value)>) = match v {
        Value::Object(m) => (
            '{',
            '}',
            m.iter().map(|(k, v)| (Some(k.as_str()), v)).collect(),
        ),
        Value::Array(a) => ('[', ']', a.iter().map(|v| (None, v)).collect()),
        Value::String(s) => return json_str(s, fl, out),
        v => return out.push_str(&v.to_string()),
    };
    let (step, gap) = match fl {
        Flavour::Desktop => (4, "  "),
        Flavour::Core => (2, " "),
    };
    let pad = |n: usize| " ".repeat(n);
    let here = |col: usize, depth: usize| match fl {
        Flavour::Desktop => col,
        Flavour::Core => depth * step,
    };
    out.push(open);
    if items.is_empty() {
        match fl {
            Flavour::Desktop => {
                out.push_str(NEWLINE);
                out.push_str(NEWLINE);
                out.push_str(&pad(col));
            }
            Flavour::Core => {}
        }
        out.push(close);
        return;
    }
    out.push_str(NEWLINE);
    let inner = here(col, depth) + step;
    for (i, (k, item)) in items.iter().enumerate() {
        out.push_str(&pad(inner));
        let mut at = inner;
        if let Some(k) = k {
            let mut key = String::new();
            json_str(k, fl, &mut key);
            key.push(':');
            key.push_str(gap);
            at += key.chars().count();
            out.push_str(&key);
        }
        write_json(item, fl, at, depth + 1, out);
        if i + 1 < items.len() {
            out.push(',');
        }
        out.push_str(NEWLINE);
    }
    out.push_str(&pad(here(col, depth)));
    out.push(close);
}

/// A permit run: [New-ChatqPermitRun](src/permit.ps1)'s object, as far as a
/// run and its end read it (`St`, `Seen` and `Open` are the run's own and
/// come with the permission gate).
#[derive(Clone, Debug)]
pub struct PermitRun {
    pub job_id: String,
    pub run_id: String,
    /// `data/permit/<jobId>`
    pub dir: PathBuf,
    pub mcp_path: PathBuf,
    pub settings_path: PathBuf,
    /// The rules as written, for a run that adds to them to save whole
    /// again: `permissions.deny`
    pub settings: Value,
    pub wait_minutes: i32,
    /// `--mcp-config`'s `MCP_TOOL_TIMEOUT`: `(wait + 3) * 60000`
    pub timeout_ms: u64,
    pub bridge: Bridge,
}

impl PermitRun {
    /// What `$Permit.Settings['ultracode'] = $true; Save-ChatqJson
    /// $Permit.SettingsPath $Permit.Settings` writes: the rules, and
    /// Ultracode on.
    pub fn settings_with_ultracode(&self, fl: Flavour) -> String {
        let mut s = self.settings.clone();
        s["ultracode"] = Value::Bool(true);
        json_text(&s, fl)
    }
}

/// Every effect of [new_run] besides its folder's files.
pub trait PermitIo {
    /// [New-ChatqRandomName](src/phone.ps1): `len` letters of `[a-z2-7]`.
    fn random_name(&mut self, len: usize) -> String;
    /// `Set-ChatqProp $Job 'runId' $runId; Set-ChatqProp $Job 'permitWaiting'
    /// $null; Save-ChatqJob $Job`: natively the job's own write, whichever
    /// way the pre-run makes it.
    fn save_run_id(&mut self, run_id: &str) -> Result<(), String>;
    /// [Write-ChatqWatchLog](src/watcher.ps1).
    fn watch_log(&mut self, text: &str);
}

/// [New-ChatqPermitRun](src/permit.ps1): a run id kept on the job, and
/// `data/permit/<jobId>/` made afresh with `mcp.json` (the bridge) and
/// `settings.json` (the run's own rules over the user's: `AskUserQuestion`
/// denied, no edit of chatq's data folder without a prompt). `job` gives
/// `id` and `seq`; `script`, `wait_seconds`, `exe_seam` and `native` are
/// [bridge]'s. `Err` is a throw: the caller logs it as PowerShell's `try`
/// does and the run goes without a permit.
#[allow(clippy::too_many_arguments)]
pub fn new_run<I: PermitIo>(
    io: &mut I,
    paths: &Paths,
    fl: Flavour,
    cfg: &Value,
    job: &Value,
    script: &str,
    wait_seconds: u32,
    exe_seam: Option<&str>,
    native: Option<&str>,
    env: &BridgeEnv,
) -> Result<PermitRun, String> {
    let pc = config(cfg, fl);
    let run_id = io.random_name(10);
    io.save_run_id(&run_id)?;
    let job_id = to_ps_string(get(Some(job), "id"));
    let dir = paths.permit_dir().join(&job_id);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let b = bridge(
        paths,
        script,
        &job_id,
        &run_id,
        wait_seconds,
        exe_seam,
        native,
        env,
    )?;
    let env_map: Map<String, Value> = b.env.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    let mcp = json!({"mcpServers": {"chatqpermit": {
        "type": "stdio", "command": b.exe, "args": b.args, "env": env_map,
    }}});
    let mcp_path = dir.join("mcp.json");
    save(&mcp_path, &json_text(&mcp, fl))?;
    let rule = data_rule(&paths.data);
    let settings = json!({"permissions": {"deny": [
        "AskUserQuestion", format!("Edit({rule})"), format!("Write({rule})"), format!("NotebookEdit({rule})"),
    ]}});
    let settings_path = dir.join("settings.json");
    save(&settings_path, &json_text(&settings, fl))?;
    io.watch_log(&format!(
        "#{} asks the phone for permissions (run {run_id}, {} min each)",
        to_ps_string(get(Some(job), "seq")),
        pc.wait_minutes
    ));
    Ok(PermitRun {
        job_id,
        run_id,
        dir,
        mcp_path,
        settings_path,
        settings,
        wait_minutes: pc.wait_minutes,
        timeout_ms: (u64::try_from(pc.wait_minutes).unwrap_or(0) + 3) * 60_000,
        bridge: b,
    })
}

fn save(path: &Path, text: &str) -> Result<(), String> {
    crate::fsx::save_text(path, text).map_err(|e| e.to_string())
}

/// [Close-ChatqPermitRun](src/permit.ps1)'s answer, and the entries it
/// moved: `refused` and `no_answer` are the tool_use ids the phone refused
/// and the ones nobody answered, which the outcome reads the run's denials
/// by.
pub type Closed = PermitClosed;

/// The answers the bridge wrote into run folder `dir`'s request files, as
/// (rid, `allowed` or `refused`).
fn answered(dir: &Path, fl: Flavour) -> Vec<(String, String)> {
    let Ok(files) = list_dir(dir) else {
        return Vec::new();
    };
    files
        .into_iter()
        .filter(|f| {
            let name = f.file_name().to_string_lossy().to_ascii_lowercase();
            name.ends_with(".req.json")
        })
        .filter_map(|f| {
            let req = read_json(&f.path(), fl)?;
            let field = |name| to_ps_string(get(Some(&req), name));
            let answer = field("answer");
            (ieq(&answer, "allowed") || ieq(&answer, "refused")).then(|| (field("rid"), answer))
        })
        .collect()
}

/// The close's read, for post-run's journal: what [close_write] would
/// leave of run `run_id`'s entries at `now`, without writing. Idempotent,
/// and the same answer before and after the write. `Err` is
/// Use-ChatqReplyState's throw, which the close logs and carries on from
/// with nothing refused.
pub fn close_read(
    paths: &Paths,
    fl: Flavour,
    zone: Zone,
    now: Instant,
    run_id: &str,
    dir: &Path,
) -> Result<Closed, replystate::Error> {
    let mut st = replystate::read(&paths.replies(), fl, zone)?;
    Ok(st.close_permit_run(run_id, &answered(dir, fl), now))
}

/// The close's write: run `run_id`'s `open` entries of replies.json set to
/// their request's answer, `timeout` or `gone` under replies.lock, and the
/// run's folder `dir` deleted, whether or not the state could be written (as PowerShell's
/// `try` is followed by the delete). Returns what moved, for the
/// replies.log lines ([line]); a second call moves nothing. The job's
/// `permitWaiting` is a field of post-run's one job write, not
/// this function's.
pub fn close_write(
    paths: &Paths,
    fl: Flavour,
    zone: Zone,
    now: Instant,
    run_id: &str,
    dir: &Path,
) -> Result<Vec<PermitMoved>, replystate::Error> {
    // read before the folder goes
    let answers = answered(dir, fl);
    let moved = replystate::use_state(paths, 0.0, now, fl, zone, |st| {
        st.close_permit_run(run_id, &answers, now).moved
    });
    let _ = fs::remove_dir_all(dir);
    moved
}

/// [Write-ChatqPermitLine](src/permit.ps1)'s text: one answer or decline,
/// as replies.log holds it.
pub fn line(rid: &str, seq: &str, tool: &str, what: &str) -> String {
    format!("permit {rid} #{seq} {tool}: {what}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, FixedOffset, Utc};

    fn utc(s: &str) -> Instant {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn json_text_lays_out_as_each_powershell_does() {
        let v = json!({"a": {"b": ["x", "it's"]}, "e": []});
        let nl = NEWLINE;
        let core = format!(
            "{{{nl}  \"a\": {{{nl}    \"b\": [{nl}      \"x\",{nl}      \"it's\"{nl}    ]{nl}  }},{nl}  \"e\": []{nl}}}"
        );
        assert_eq!(json_text(&v, Flavour::Core), core);
        let desk = json_text(&v, Flavour::Desktop);
        // 5.1 opens a property's container at the column of its colon,
        // doubles the space after it and escapes the apostrophe
        assert!(desk.starts_with(&format!("{{{nl}    \"a\":  {{")), "{desk}");
        assert!(!desk.contains("it's"), "{desk}");
        assert!(desk.contains(&format!("\"e\":  [{nl}{nl}")), "{desk}");
    }

    #[test]
    fn off_windows_the_bridge_is_the_watchers_powershell_with_no_variables() {
        let p = Paths::new("root");
        let env = BridgeEnv {
            host: Some("/usr/local/bin/pwsh".into()),
            ..BridgeEnv::default()
        };
        let make = |seam, env: &BridgeEnv| bridge(&p, "s.ps1", "j", "r", 0, seam, None, env);
        let b = make(None, &env).unwrap();
        assert_eq!(b.exe, "/usr/local/bin/pwsh");
        assert_eq!(b.env, Vec::new());
        assert_eq!(b.args.last(), Some(&encode_command(&b.command)));
        assert_eq!(make(Some("seam"), &env).unwrap().exe, "seam");
        // without a host it is Windows', which needs its Documents folder
        assert!(make(None, &BridgeEnv::default()).is_err());
    }

    #[test]
    fn the_data_rule_is_a_claude_code_path() {
        assert_eq!(data_rule(r"C:\Users\a\data"), "//c/Users/a/data/**");
        assert_eq!(data_rule(r"D:\"), "//d/**");
        assert_eq!(data_rule("data/sub/"), "data/sub/**");
        assert_eq!(data_rule("C:x"), "C:x/**");
    }

    #[test]
    fn a_config_with_no_permit_block_is_off_with_the_defaults() {
        let c = config(&json!({}), Flavour::Core);
        assert!(!c.on);
        assert_eq!((c.wait_minutes, c.max_per_run), (10, 10));
        assert!(c.tools.iter().any(|t| t == "Bash"));
        let c = config(
            &json!({"permit": {"on": true, "waitMinutes": 99}}),
            Flavour::Desktop,
        );
        assert!(c.on);
        assert_eq!(c.wait_minutes, 25);
    }

    #[test]
    fn a_close_moves_each_open_entry_once() {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/permitrun_unit");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let p = Paths::new(&root.to_string_lossy().replace('/', "\\"));
        fs::create_dir_all(&p.data).unwrap();
        let entry = |run: &str, rid: &str, until: &str, tool_use: &str| {
            json!({"at": "2026-10-15T11:00:00.0000000Z", "expires": "2026-10-15T20:00:00.0000000Z",
                "event": "permission", "jobId": "j1", "seq": 7, "uses": 0,
                "permit": {"run": run, "rid": rid, "digest": "d", "until": until, "state": "open",
                    "tool": "Bash", "toolUseId": tool_use, "asked": "2026-10-15T11:50:00.0000000Z"}})
        };
        let state = json!({"alerts": {
            "a1": entry("run1", "r1", "2026-10-15T12:10:00.0000000Z", "tu1"),
            "a2": entry("run1", "r2", "2026-10-15T11:55:00.0000000Z", "tu2"),
            "a3": entry("run2", "r3", "2026-10-15T11:55:00.0000000Z", "tu3"),
        }});
        fs::write(p.replies(), state.to_string()).unwrap();
        let dir = p.permit_dir().join("j1");
        fs::create_dir_all(&dir).unwrap();
        let zone = Zone::Fixed(FixedOffset::east_opt(0).unwrap());
        let now = utc("2026-10-15T12:00:00Z");
        let fl = Flavour::Core;

        let read = close_read(&p, fl, zone, now, "run1", &dir).expect("reads");
        assert_eq!(read.no_answer, vec!["tu2".to_string()]);
        assert!(read.refused.is_empty());
        let moved = close_write(&p, fl, zone, now, "run1", &dir).expect("writes");
        let mut got: Vec<_> = moved
            .iter()
            .map(|m| line(&m.rid, "7", &m.tool, &m.state))
            .collect();
        got.sort();
        assert_eq!(
            got,
            ["permit r1 #7 Bash: gone", "permit r2 #7 Bash: timeout"]
        );
        assert!(!dir.exists());
        // a second close moves nothing, and lists what the first did
        let again = close_read(&p, fl, zone, now, "run1", &dir).expect("reads");
        assert!(again.moved.is_empty());
        assert_eq!(again.no_answer, read.no_answer);
        assert!(
            close_write(&p, fl, zone, now, "run1", &dir)
                .expect("writes")
                .is_empty()
        );
        // another run's entry stayed open
        let left = close_read(&p, fl, zone, now, "run2", &dir).expect("reads");
        assert_eq!(left.moved.len(), 1);
    }
}
