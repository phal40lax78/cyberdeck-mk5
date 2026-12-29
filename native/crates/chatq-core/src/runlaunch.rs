//! Everything a run's CLI is started with, and nothing of it started. The CLI,
//! its argv, the environment delta, the prompt with its attachment footer, the
//! settings file an Ultracode run writes, the four refusals, and Codex's
//! sandbox word with the jobs.log line for one it does not take.
//!
//! [launch] makes each read or write beyond the job's own fields through a
//! method of [LaunchIo], so the vector's inputs and calls are compared on the
//! same footing. Where a step fails, a method returns `Err` and [launch]
//! returns it: the orchestration takes the catch path. Vector:
//! native/vectors/run-launch.json.

use crate::argline::{arg_line_for, cmd_arg_refusal, cmd_title, is_cmd_exe};
use crate::clifind::version_ok;
use crate::json::{get, ieq, to_ps_string, truthy};
use crate::paths::{NEWLINE, Paths, join};
use crate::run::{Launch, RUN_TIMEOUT};
use crate::runenv::{Cli, System, run_delta};
use crate::runpre::{AgyHub, agy_store, app_data_dir};
use crate::time::{Flavour, Instant};
use serde_json::{Value, json};
use std::path::Path;

/// The oldest Claude Code a run's `--permission-prompts` is known to be in.
pub const CLAUDE_MIN: &str = "2.1.259";

/// The MCP tool that decides.
pub const PERMIT_TOOL: &str = "mcp__chatqpermit__decide";

/// The image attachments' extensions
const IMAGE_EXT: [&str; 5] = [".png", ".jpg", ".jpeg", ".gif", ".webp"];

/// The dot between the parts of a line
const DOT: char = '\u{00B7}';

/// Whether an attachment is an image, which Codex takes with `-i`: a job with
/// one runs headless, never in VS Code's sidebar.
pub fn is_image(path: &str) -> bool {
    IMAGE_EXT.contains(&extension(path).as_str())
}

/// A run's CLI and, for Claude, its version. `exe` is None for no CLI
/// (PowerShell's `-not $exe`, so an empty one too).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExeFound {
    pub exe: Option<String>,
    pub version: Option<String>,
}

/// What a run's launch reads of the carry: Ultracode held by the chat, and its
/// effort level. `runcarry.rs` makes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Carry {
    pub ultracode: bool,
    pub effort: Option<String>,
}

/// What a run's launch reads of the permit run: the two files `claude` is
/// pointed at and the tool timeout. The run itself (its folder, its id, its
/// settings) stays with whoever made it; the launch reaches it through
/// [LaunchIo::permit_ultracode] and [LaunchIo::close_permit].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermitArgs {
    pub mcp_path: String,
    pub settings_path: String,
    /// `TimeoutMs`: `(wait + 3) * 60000`
    pub timeout_ms: u64,
}

/// What [launch] needs besides the job: the tool's folders, the PowerShell
/// flavour the step's files are written as, and the parent environment
/// ([crate::runenv::run_delta]).
pub struct Ctx<'a> {
    pub paths: &'a Paths,
    pub fl: Flavour,
    pub parent: &'a [(String, String)],
}

/// Every read and write [launch] makes.
pub trait LaunchIo {
    /// The CLI of the job's `provider`, found and its version read.
    fn exe(&mut self, provider: &str) -> Result<ExeFound, String>;
    /// The live Antigravity hub of a sidebar-store home: the hub a
    /// run goes through, None for none
    fn agy_hub(&mut self, home: &str) -> Option<AgyHub>;
    /// This program's own path: what a hub run and a Codex sidebar run are
    /// started as, with `hub-run` or `sidebar-run`
    fn own_exe(&mut self) -> String;
    /// Whether the Codex sidebar holds a rollout: held open for writing, and an
    /// extension's app-server runs
    fn codex_sidebar(&mut self, rollout: &str) -> bool;
    /// A new chat's job whose chat does not exist yet.
    fn fresh_chat(&mut self, job: &Value) -> bool;
    /// One line of jobs.log.
    fn jobs_log(&mut self, text: &str);
    /// The run's own settings file saved, `text` as
    /// [own_set_text] gives it.
    fn save_own_set(&mut self, path: &Path, text: &str) -> Result<(), String>;
    /// `Remove-Item $ownSet -Force -EA SilentlyContinue`.
    fn remove_own_set(&mut self, path: &Path);
    /// `$Permit.Settings['ultracode'] = $true`, saved: the rules the permit's
    /// file was written from, saved whole with Ultracode added.
    fn permit_ultracode(&mut self) -> Result<(), String>;
    /// The permit run closed.
    fn close_permit(&mut self);
    /// `Get-Date`.
    fn now(&mut self) -> Instant;
}

/// The run's own settings file, `[ordered]@{ ultracode = $true }` as
/// `ConvertTo-Json -Depth 8` lays it out under `fl`'s PowerShell, 5.1 with
/// four spaces and two after the colon, pwsh 7 with two and one, both in the
/// platform's newline.
pub fn own_set_text(fl: Flavour) -> String {
    let (indent, gap) = match fl {
        Flavour::Desktop => ("    ", "  "),
        Flavour::Core => ("  ", " "),
    };
    format!("{{{NEWLINE}{indent}\"ultracode\":{gap}true{NEWLINE}}}")
}

/// A Codex run's sandbox.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunSandbox {
    pub sandbox: &'static str,
    /// the job's own pick, a mode that is a sandbox word
    pub picked: bool,
    /// the word codex does not take, when there was one
    pub unknown: Option<String>,
}

/// A character as `ToLowerInvariant` writes it: one for one. Rust's
/// `to_lowercase` would write `İ` (U+0130) as two characters, where .NET's
/// simple mapping gives `i`; the Kelvin sign is `k` in both.
fn lower_invariant(c: char) -> char {
    if c == '\u{0130}' {
        return 'i';
    }
    let mut l = c.to_lowercase();
    match (l.next(), l.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

/// A sandbox word as codex's `sandbox_mode` takes it, the three kebab words
/// whatever their case and the app-server's camelCase turned into them, else
/// workspace-write with the word kept. `Trim()`, then
/// `-creplace '([a-z])([A-Z])', '$1-$2'`, then `ToLowerInvariant()`, then
/// `-cin`.
pub fn convert_codex_sandbox(value: &str) -> (&'static str, Option<String>) {
    let v = value.trim();
    if v.is_empty() {
        return ("workspace-write", None);
    }
    let mut kebab = String::with_capacity(v.len() + 2);
    let mut last = '\0';
    for c in v.chars() {
        if last.is_ascii_lowercase() && c.is_ascii_uppercase() {
            kebab.push('-');
        }
        kebab.push(c);
        last = c;
    }
    let k: String = kebab.chars().map(lower_invariant).collect();
    match Cli::Codex.mode(&k) {
        Some(w) => (w, None),
        None => ("workspace-write", Some(v.to_string())),
    }
}

/// The sandbox a Codex job runs in: its own pick in `mode`, else the chat's
/// (`sandbox`), as the job read it when queued. Pure over the job.
pub fn codex_run_sandbox(job: &Value) -> RunSandbox {
    let mode = field(job, "mode");
    if let Some(w) = Cli::Codex.mode(&mode) {
        return RunSandbox {
            sandbox: w,
            picked: true,
            unknown: None,
        };
    }
    let (sandbox, unknown) = convert_codex_sandbox(&field(job, "sandbox"));
    let u = unknown.unwrap_or_else(|| field(job, "sandboxUnknown"));
    RunSandbox {
        sandbox,
        picked: false,
        unknown: if u.is_empty() { None } else { Some(u) },
    }
}

/// `[string]$Job.<name>`, "" for a field the job lacks.
fn field(job: &Value, name: &str) -> String {
    to_ps_string(get(Some(job), name))
}

/// A field as a hashtable value: None for what is absent or null, else its
/// string.
fn opt(job: &Value, name: &str) -> Option<String> {
    match get(Some(job), name) {
        None | Some(Value::Null) => None,
        v => Some(to_ps_string(v)),
    }
}

/// `FileInfo.Extension` of a full name, lower-cased: `Path.GetExtension`'s
/// rule (the last `.` after the last separator, none when it ends the name),
/// then `ToLowerInvariant()`.
fn extension(full: &str) -> String {
    let mut at = None;
    for (i, c) in full.char_indices().rev() {
        if c == '.' {
            at = Some(i);
            break;
        }
        if matches!(c, '\\' | '/' | ':') {
            break;
        }
    }
    match at {
        Some(i) if i + 1 < full.len() => full[i..].chars().map(lower_invariant).collect(),
        _ => String::new(),
    }
}

/// The attachment footer.
fn footer(files: &[&str]) -> String {
    if files.is_empty() {
        return String::new();
    }
    let list: Vec<String> = files.iter().map(|f| format!("- {f}")).collect();
    format!("\n\nAttached files - read each one:\n{}", list.join("\n"))
}

/// A refusal: the outcome a run ends with before any process.
fn failed(reason: &str) -> Value {
    json!({"kind": "failed", "reason": reason})
}

/// A provider with no CLI to run, or one chatq has no run for.
fn no_cli(provider: &str) -> Value {
    failed(&format!(
        "no {provider} CLI found - install it or set CHATQ_{}",
        provider.to_uppercase()
    ))
}

/// The longest command line [launch] hands an agy run, whose prompt rides in
/// it: Windows ends one at 32767 characters.
const AGY_CMD_MAX: usize = 32000;

/// The job's run, made ready. `files` are the attachments' full names in their
/// order, `permit` the run's permit and `carry` what [crate::runcarry::carry]
/// judged. The run's St, and the permit's, are the caller's.
pub fn launch<I: LaunchIo>(
    io: &mut I,
    cx: &Ctx,
    job: &Value,
    prompt: &str,
    files: &[String],
    permit: Option<&PermitArgs>,
    carry: &Carry,
) -> Result<Launch, String> {
    let provider = field(job, "provider");
    let id = field(job, "id");
    let mut l = Launch {
        timeout: RUN_TIMEOUT,
        ..Launch::default()
    };
    let found = io.exe(&provider)?;
    let agy = ieq(&provider, "antigravity");
    // A chat of the sidebar's store, while its hub runs, is run through the
    // hub: agy's own run would fork the chat's disk from the sidebar's view
    let hub = if agy {
        match agy_store(&field(job, "path")).filter(|s| app_data_dir(s).is_some()) {
            Some(s) => io.agy_hub(&s.home).map(|h| (s, h)),
            None => None,
        }
    } else {
        None
    };
    let exe = found.exe.filter(|e| !e.is_empty());
    if exe.is_none() && hub.is_none() {
        l.out = Some(no_cli(&provider));
        return Ok(l);
    }
    let mut exe = exe.unwrap_or_default();
    l.exe = exe.clone();
    l.log = join(&cx.paths.logs, &format!("{id}.jsonl")).into();
    let mode = if truthy(get(Some(job), "mode")) {
        field(job, "mode")
    } else if truthy(get(Some(job), "modeAtQueue")) {
        field(job, "modeAtQueue")
    } else {
        "default".to_string()
    };
    l.mode = Some(mode.clone());
    l.cwd = field(job, "cwd");
    // Files named under the prompt: all of them for Claude, which opens each
    // itself; for Codex the ones that are not images, which go with -i
    // instead
    let images: Vec<&str> = files
        .iter()
        .map(String::as_str)
        .filter(|f| is_image(f))
        .collect();
    let codex = ieq(&provider, "codex");
    let mut text = prompt.to_string();
    if codex {
        let others: Vec<&str> = files
            .iter()
            .map(String::as_str)
            .filter(|f| !images.contains(f))
            .collect();
        text.push_str(&footer(&others));
        if !images.is_empty() {
            let n = images.len();
            let are = if n != 1 { "s are" } else { " is" };
            text.push_str(&format!("\n\n({n} image{are} attached to this message.)"));
        }
    } else {
        let all: Vec<&str> = files.iter().map(String::as_str).collect();
        text.push_str(&footer(&all));
    }
    // agy's prompt rides in its arguments, with nothing on stdin; a hub run's
    // words read it there
    if agy && !cfg!(windows) {
        l.out = Some(failed("Antigravity runs are Windows-only for now"));
        return Ok(l);
    }
    l.stdin = if agy && hub.is_none() {
        Vec::new()
    } else {
        text.clone().into_bytes()
    };
    let home = opt(job, "home");
    let a: Vec<String> = if codex {
        // the job's own pick, else the chat's - never a word codex refuses
        let sb = codex_run_sandbox(job);
        if let Some(u) = &sb.unknown {
            io.jobs_log(&format!(
                "#{} its chat's sandbox '{u}' is no word codex takes - runs in workspace-write {DOT} {}",
                field(job, "seq"),
                field(job, "title")
            ));
        }
        let mut c: Vec<String> = ["exec", "resume", "--json", "--skip-git-repo-check", "-c"]
            .map(String::from)
            .into();
        c.push(format!("sandbox_mode={}", sb.sandbox));
        // the chat's network setting is workspace-write's alone: read-only
        // has none, and full access has it anyway
        if truthy(get(Some(job), "network")) && sb.sandbox == "workspace-write" {
            c.extend(["-c", "sandbox_workspace_write.network_access=true"].map(String::from));
        }
        if truthy(get(Some(job), "runModel")) {
            c.extend(["-m".to_string(), field(job, "runModel")]);
        }
        for i in &images {
            c.extend(["-i".to_string(), (*i).to_string()]);
        }
        // -i can take several values, so -- keeps the thread id from being
        // read as one more image
        if !images.is_empty() {
            c.push("--".into());
        }
        c.extend([field(job, "sessionId"), "-".into()]);
        // an npm codex.cmd: an image path holding a quote or a %, refused
        // here as the run's own failure rather than thrown from its start
        if let Some(no) = cmd_arg_refusal(&exe, &c) {
            l.out = Some(failed(&String::from_utf16_lossy(&no)));
            return Ok(l);
        }
        l.set_env = run_delta(Cli::Codex, home.as_deref(), None, cx.parent, System::HERE);
        // A thread the VS Code Codex sidebar has loaded takes the prompt as a
        // queued item ([crate::sidebarrun]); the sidebar-run starts the
        // headless line above itself when the sidebar does not. The queue
        // carries text alone, and the sidebar runs the thread on its own
        // settings.
        // Deferred: DEFERRED.md "Images, a run model or a sandbox pick go headless"
        if images.is_empty()
            && !sb.picked
            && !truthy(get(Some(job), "runModel"))
            && io.codex_sidebar(&field(job, "path"))
        {
            use base64::{Engine, engine::general_purpose::STANDARD};
            let line = arg_line_for(&c, &exe, cx.fl).map_err(|no| String::from_utf16_lossy(&no))?;
            let attempts = crate::jobs::ps_int(get(Some(job), "attempts"), cx.fl).unwrap_or(0);
            let codex_exe = std::mem::replace(&mut exe, io.own_exe());
            l.exe = exe.clone();
            c = [
                "sidebar-run",
                "--root",
                &cx.paths.root,
                "--thread",
                &field(job, "sessionId"),
                "--rollout",
                &field(job, "path"),
                "--msg-id",
                &format!("chatq-{id}-{attempts}"),
                "--exe",
                &codex_exe,
                "--arg-line",
                &STANDARD.encode(line),
            ]
            .map(String::from)
            .into();
        }
        c
    } else if let Some((store, h)) = &hub {
        // The sidebar takes no mode, model or effort through chatq.
        // Deferred: DEFERRED.md "No mode, model or effort through the hub"
        let word = Cli::Antigravity
            .mode_blind(&mode)
            .or(mode.is_empty().then_some(""));
        if word != Some("")
            || truthy(get(Some(job), "runModel"))
            || truthy(get(Some(job), "effort"))
        {
            l.out = Some(failed(
                "the Antigravity sidebar runs this chat - chatq sends it no mode, model or effort",
            ));
            return Ok(l);
        }
        exe = io.own_exe();
        l.exe = exe.clone();
        let c: Vec<String> = [
            "hub-run",
            "--root",
            &cx.paths.root,
            "--home",
            &store.home,
            "--port",
            &h.port.to_string(),
            "--id",
            &store.id,
        ]
        .map(String::from)
        .into();
        c
    } else if agy {
        // No --mode for a chat left on default: the user's own preset decides
        // then, as it does for a run from their shell. plan and accept-edits
        // are agy's words for plan and acceptEdits; any other is not a mode
        // agy has, so it fails here rather than run unattended with more
        // than was asked. Case-blind, as PowerShell's switch is.
        let word = Cli::Antigravity
            .mode_blind(&mode)
            .or(mode.is_empty().then_some(""));
        let Some(word) = word else {
            l.out = Some(failed(&format!(
                "Antigravity has no {mode} mode - it runs in default, plan or acceptEdits"
            )));
            return Ok(l);
        };
        let mut c: Vec<String> = ["-p"].map(String::from).into();
        c.push(text);
        c.extend(["--output-format", "stream-json"].map(String::from));
        // a new chat's first run has no id yet: agy makes the chat and names
        // it in its init line
        let session = field(job, "sessionId");
        if !session.is_empty() {
            c.extend(["--conversation".to_string(), session]);
        }
        // the store's own folder, which agy would not look in for itself
        if let Some(d) = agy_store(&field(job, "path")).and_then(|s| app_data_dir(&s)) {
            c.push(format!("--app_data_dir={d}"));
        }
        if !word.is_empty() {
            c.extend(["--mode".to_string(), word.to_string()]);
        }
        // only a -Model that was asked for: a resume keeps the chat's own
        if truthy(get(Some(job), "runModel")) {
            c.extend(["--model".to_string(), field(job, "runModel")]);
        }
        if truthy(get(Some(job), "effort")) {
            c.extend(["--effort".to_string(), field(job, "effort")]);
        }
        if let Some(no) = cmd_arg_refusal(&exe, &c) {
            l.out = Some(failed(&String::from_utf16_lossy(&no)));
            return Ok(l);
        }
        // agy reads these two as a login of its own: an API key the watcher
        // inherited must not stand in for the account the chat was made under
        l.set_env = run_delta(Cli::Antigravity, None, None, cx.parent, System::HERE);
        c
    } else if ieq(&provider, "copilotcli") {
        // three words, each a flag or none; any other fails here rather than
        // run unattended with more than was asked
        let word = Cli::CopilotCli
            .mode_blind(&mode)
            .or(mode.is_empty().then_some(""));
        let Some(word) = word else {
            l.out = Some(failed(&format!(
                "Copilot CLI has no {mode} mode - it runs in default, plan or bypassPermissions"
            )));
            return Ok(l);
        };
        // the prompt goes on stdin, so there is no -p
        let mut c: Vec<String> = [
            "--output-format",
            "json",
            "--no-ask-user",
            "--no-color",
            "--no-auto-update",
        ]
        .map(String::from)
        .into();
        // a new chat takes the id chatq made for it, so its file is known now
        let session = field(job, "sessionId");
        if io.fresh_chat(job) {
            c.extend(["--session-id".to_string(), session]);
            let title = field(job, "title");
            // an npm copilot.cmd runs through cmd.exe, as claude.cmd does
            let name = if is_cmd_exe(&exe) {
                cmd_title(&title)
            } else {
                title
            };
            if !name.is_empty() {
                c.extend(["-n".to_string(), name]);
            }
        } else {
            c.push(format!("--resume={session}"));
        }
        if !word.is_empty() {
            c.push(word.to_string());
        }
        if truthy(get(Some(job), "runModel")) {
            c.extend(["--model".to_string(), field(job, "runModel")]);
        }
        if truthy(get(Some(job), "effort")) {
            c.extend(["--reasoning-effort".to_string(), field(job, "effort")]);
        }
        // Copilot reads the working folder and temp alone, and --no-ask-user
        // denies the rest: the job's own folder is named, as for claude below
        if !files.is_empty() {
            c.extend(["--add-dir".to_string(), join(&cx.paths.queue, &id)]);
        }
        if let Some(no) = cmd_arg_refusal(&exe, &c) {
            l.out = Some(failed(&String::from_utf16_lossy(&no)));
            return Ok(l);
        }
        l.set_env = run_delta(
            Cli::CopilotCli,
            home.as_deref(),
            None,
            cx.parent,
            System::HERE,
        );
        c
    } else if ieq(&provider, "claude") {
        if let Some(v) = found.version.filter(|v| !v.is_empty())
            && !version_ok(&v, CLAUDE_MIN)
        {
            l.out = Some(failed(&format!(
                "Claude Code {v} is too old for unattended runs - needs {CLAUDE_MIN}+"
            )));
            return Ok(l);
        }
        // A claude.cmd from npm runs through cmd.exe, which reads \" as no
        // escape at all: the title is scrubbed of what it would act on
        let name = if is_cmd_exe(&exe) {
            cmd_title(&field(job, "title"))
        } else {
            field(job, "title")
        };
        let mut c: Vec<String> = vec!["-p".into()];
        if io.fresh_chat(job) {
            c.extend(["--session-id".to_string(), field(job, "sessionId")]);
            c.extend(["--name".to_string(), name]);
        } else {
            c.extend(["--resume".to_string(), field(job, "sessionId")]);
        }
        c.extend(
            [
                "--output-format",
                "stream-json",
                "--verbose",
                "--permission-mode",
            ]
            .map(String::from),
        );
        c.push(mode);
        c.push("--permission-prompts".into());
        // A prompt goes to the phone's bridge rather than being denied
        // outright: its MCP server, the tool that decides, and the run's own
        // rules beside the user's
        if let Some(p) = permit {
            c.push("host".into());
            c.extend(["--mcp-config".to_string(), p.mcp_path.clone()]);
            c.extend([
                "--permission-prompt-tool".to_string(),
                PERMIT_TOOL.to_string(),
            ]);
            c.extend(["--settings".to_string(), p.settings_path.clone()]);
        } else {
            c.push("none".into());
        }
        // only when -Model asked for one: a resume keeps the chat's own model
        if truthy(get(Some(job), "runModel")) {
            c.extend(["--model".to_string(), field(job, "runModel")]);
        }
        if let Some(e) = carry.effort.as_ref().filter(|e| !e.is_empty()) {
            c.extend(["--effort".to_string(), e.clone()]);
        }
        // Ultracode lives only in the chat's own process: by a settings key,
        // in the one --settings claude reads, the last one given - the
        // permit's own file when the run has one, else a file of the job's
        let mut own = None;
        if carry.ultracode {
            if permit.is_some() {
                io.permit_ultracode()?;
            } else {
                let path = cx.paths.run_settings_file(&id);
                io.save_own_set(&path, &own_set_text(cx.fl))?;
                c.extend([
                    "--settings".to_string(),
                    path.to_string_lossy().into_owned(),
                ]);
                own = Some(path);
            }
        }
        // naming the job's folder keeps attachments readable under a
        // stricter version or a settings file that limits reads
        if !files.is_empty() {
            c.extend(["--add-dir".to_string(), join(&cx.paths.queue, &id)]);
        }
        let bridge = permit.map(|p| p.timeout_ms);
        l.set_env = run_delta(
            Cli::Claude,
            home.as_deref(),
            bridge,
            cx.parent,
            System::HERE,
        );
        // every argument through an npm claude.cmd is quoted where cmd.exe
        // would act on it; one it cannot carry fails the run with that said,
        // and nothing it wrote for the run is left behind
        if let Some(no) = cmd_arg_refusal(&exe, &c) {
            if let Some(p) = &own {
                io.remove_own_set(p);
            }
            if permit.is_some() {
                io.close_permit();
            }
            l.out = Some(failed(&String::from_utf16_lossy(&no)));
            return Ok(l);
        }
        l.own_set = own;
        c
    } else {
        // a provider chatq has no run for: never claude's
        l.out = Some(no_cli(&provider));
        return Ok(l);
    };
    l.arg_line = arg_line_for(&a, &exe, cx.fl).map_err(|no| String::from_utf16_lossy(&no))?;
    l.cmd_line = if l.arg_line.is_empty() {
        format!("\"{exe}\"")
    } else {
        format!("\"{exe}\" {}", l.arg_line)
    };
    // the prompt is on the command line, and Windows ends one at 32767
    let too_long = agy && hub.is_none() && l.cmd_line.encode_utf16().count() > AGY_CMD_MAX;
    l.args = a;
    if too_long {
        l.out = Some(failed("prompt too long for one Windows command line"));
        return Ok(l);
    }
    l.run_at = Some(io.now());
    Ok(l)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Fake {
        found: ExeFound,
        exe_err: Option<String>,
        fresh: bool,
        log: Vec<String>,
        saved: BTreeMap<String, String>,
        closed: bool,
        ultracode: bool,
        hub: Option<AgyHub>,
        sidebar: bool,
    }

    impl LaunchIo for Fake {
        fn agy_hub(&mut self, _: &str) -> Option<AgyHub> {
            self.hub.clone()
        }
        fn own_exe(&mut self) -> String {
            "chatqd.exe".into()
        }
        fn codex_sidebar(&mut self, _: &str) -> bool {
            self.sidebar
        }
        fn exe(&mut self, _: &str) -> Result<ExeFound, String> {
            match &self.exe_err {
                Some(e) => Err(e.clone()),
                None => Ok(self.found.clone()),
            }
        }
        fn fresh_chat(&mut self, _: &Value) -> bool {
            self.fresh
        }
        fn jobs_log(&mut self, text: &str) {
            self.log.push(text.to_string());
        }
        fn save_own_set(&mut self, path: &Path, text: &str) -> Result<(), String> {
            self.saved
                .insert(path.to_string_lossy().into_owned(), text.to_string());
            Ok(())
        }
        fn remove_own_set(&mut self, path: &Path) {
            self.saved.remove(path.to_string_lossy().as_ref());
        }
        fn permit_ultracode(&mut self) -> Result<(), String> {
            self.ultracode = true;
            Ok(())
        }
        fn close_permit(&mut self) {
            self.closed = true;
        }
        fn now(&mut self) -> Instant {
            chrono::DateTime::UNIX_EPOCH
        }
    }

    fn paths() -> Paths {
        Paths::new("R")
    }

    fn run(io: &mut Fake, job: &Value, prompt: &str, files: &[&str]) -> Result<Launch, String> {
        let files: Vec<String> = files.iter().map(|f| f.to_string()).collect();
        let p = paths();
        let cx = Ctx {
            paths: &p,
            fl: Flavour::Desktop,
            parent: &[],
        };
        launch(io, &cx, job, prompt, &files, None, &Carry::default())
    }

    fn claude() -> Fake {
        Fake {
            found: ExeFound {
                exe: Some("claude.exe".into()),
                version: Some("2.1.283".into()),
            },
            ..Fake::default()
        }
    }

    #[test]
    fn a_sandbox_word_is_one_codex_takes_or_workspace_write_with_the_word_kept() {
        let c = |v: &str| convert_codex_sandbox(v);
        assert_eq!(c("read-only"), ("read-only", None));
        assert_eq!(c("  READ-ONLY "), ("read-only", None));
        assert_eq!(c("readOnly"), ("read-only", None));
        assert_eq!(c("workspaceWrite"), ("workspace-write", None));
        assert_eq!(c("dangerFullAccess"), ("danger-full-access", None));
        assert_eq!(c(""), ("workspace-write", None));
        assert_eq!(c("managed"), ("workspace-write", Some("managed".into())));
        assert_eq!(c(" Foo "), ("workspace-write", Some("Foo".into())));
        // the Kelvin sign and the dotted capital I lower to k and i
        assert_eq!(c("wor\u{212A}space-write"), ("workspace-write", None));
        assert_eq!(c("workspace-wr\u{0130}te"), ("workspace-write", None));
    }

    #[test]
    fn a_jobs_own_sandbox_pick_beats_the_chats() {
        let j = json!({"mode": "read-only", "sandbox": "dangerFullAccess"});
        let s = codex_run_sandbox(&j);
        assert_eq!((s.sandbox, s.picked, s.unknown), ("read-only", true, None));
        // a Claude mode is no pick, and is exact: case counts
        for m in ["default", "Read-Only"] {
            let j = json!({"mode": m, "sandbox": "dangerFullAccess"});
            let s = codex_run_sandbox(&j);
            assert_eq!((s.sandbox, s.picked), ("danger-full-access", false), "{m}");
        }
        let j = json!({"sandbox": "workspace-write", "sandboxUnknown": "externalSandbox"});
        assert_eq!(
            codex_run_sandbox(&j).unknown.as_deref(),
            Some("externalSandbox")
        );
        let j = json!({"sandbox": "managed", "sandboxUnknown": "other"});
        assert_eq!(codex_run_sandbox(&j).unknown.as_deref(), Some("managed"));
    }

    #[test]
    fn the_ultracode_file_is_what_each_powershell_writes() {
        assert_eq!(
            own_set_text(Flavour::Desktop),
            format!("{{{NEWLINE}    \"ultracode\":  true{NEWLINE}}}")
        );
        assert_eq!(
            own_set_text(Flavour::Core),
            format!("{{{NEWLINE}  \"ultracode\": true{NEWLINE}}}")
        );
    }

    #[test]
    fn an_extension_is_what_a_file_info_says_in_lower_case() {
        assert_eq!(extension("C:\\a\\Shot.PNG"), ".png");
        assert_eq!(extension("C:\\a.b\\noext"), "");
        assert_eq!(extension("C:\\a\\.webp"), ".webp");
        assert_eq!(extension("C:\\a\\dot."), "");
        assert_eq!(extension("a.tar.gz"), ".gz");
    }

    #[test]
    fn no_cli_is_a_refusal_with_nothing_else_made() {
        let mut io = Fake::default();
        let l = run(&mut io, &json!({"provider": "gemini", "id": "j"}), "p", &[]).unwrap();
        assert_eq!(
            l.out,
            Some(failed(
                "no gemini CLI found - install it or set CHATQ_GEMINI"
            ))
        );
        assert!(l.exe.is_empty() && l.stdin.is_empty() && l.args.is_empty() && l.run_at.is_none());
    }

    #[test]
    fn a_copilot_run_takes_its_prompt_on_stdin_and_names_only_a_new_chat() {
        let job = json!({"provider": "copilotcli", "id": "j", "title": "Fix it",
            "sessionId": "a6171c72-fd75-4010-955e-f96f12b1b7c5", "mode": "plan",
            "runModel": "gpt-4.1", "effort": "high"});
        let mut io = Fake {
            found: ExeFound {
                exe: Some("C:\\x\\copilot.exe".into()),
                version: None,
            },
            ..Fake::default()
        };
        let l = run(&mut io, &job, "PLAIN hello", &[]).unwrap();
        assert_eq!(l.out, None);
        assert_eq!(l.stdin, b"PLAIN hello");
        assert_eq!(
            l.args[5..],
            [
                "--resume=a6171c72-fd75-4010-955e-f96f12b1b7c5",
                "--plan",
                "--model",
                "gpt-4.1",
                "--reasoning-effort",
                "high"
            ]
        );
        io.fresh = true;
        let l = run(&mut io, &job, "p", &[]).unwrap();
        assert_eq!(
            l.args[5..9],
            [
                "--session-id",
                "a6171c72-fd75-4010-955e-f96f12b1b7c5",
                "-n",
                "Fix it"
            ]
        );
        let mut job = job;
        job["mode"] = json!("acceptEdits");
        let l = run(&mut io, &job, "p", &[]).unwrap();
        assert_eq!(
            l.out,
            Some(failed(
                "Copilot CLI has no acceptEdits mode - it runs in default, plan or bypassPermissions"
            ))
        );
    }

    #[test]
    fn a_codex_thread_the_sidebar_holds_runs_through_the_bridge_unless_headless_is_forced() {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let job = json!({"provider": "codex", "id": "j", "seq": 1, "sessionId": "t1",
            "path": "C:\\c\\rollout-t1.jsonl", "attempts": 2});
        let mut io = Fake {
            sidebar: true,
            found: ExeFound {
                exe: Some("C:\\x\\codex.exe".into()),
                version: None,
            },
            ..Fake::default()
        };
        let l = run(&mut io, &job, "hello", &[]).unwrap();
        assert_eq!(l.out, None);
        assert_eq!(l.exe, "chatqd.exe");
        assert_eq!(l.args[..3], ["sidebar-run", "--root", "R"]);
        assert_eq!(l.stdin, b"hello");
        let at = |k: &str| {
            l.args
                .iter()
                .position(|a| a == k)
                .map(|i| l.args[i + 1].as_str())
        };
        assert_eq!(at("--thread"), Some("t1"));
        assert_eq!(at("--rollout"), Some("C:\\c\\rollout-t1.jsonl"));
        assert_eq!(at("--msg-id"), Some("chatq-j-2"));
        assert_eq!(at("--exe"), Some("C:\\x\\codex.exe"));
        let line = String::from_utf8(STANDARD.decode(at("--arg-line").unwrap()).unwrap()).unwrap();
        assert!(line.starts_with("exec resume --json --skip-git-repo-check -c sandbox_mode="));
        assert!(line.ends_with(" t1 -"));
        // headless: a run model, a sandbox pick, an image
        for over in [json!({"runModel": "m1"}), json!({"mode": "read-only"})] {
            let mut j = job.clone();
            j.as_object_mut()
                .unwrap()
                .extend(over.as_object().unwrap().clone());
            let l = run(&mut io, &j, "hello", &[]).unwrap();
            assert_eq!(l.args[0], "exec");
        }
        let l = run(&mut io, &job, "hello", &["C:\\x\\a.png"]).unwrap();
        assert_eq!(l.args[0], "exec");
        io.sidebar = false;
        assert_eq!(run(&mut io, &job, "hello", &[]).unwrap().args[0], "exec");
    }

    #[cfg(not(windows))]
    #[test]
    fn an_antigravity_run_is_refused_off_windows() {
        let job = json!({"provider": "antigravity", "id": "j", "seq": 1, "sessionId": "c1",
            "path": "/g/antigravity/brain/c1/.system_generated/logs/transcript.jsonl"});
        let mut io = Fake {
            hub: Some(AgyHub { port: 4321, pid: 9 }),
            ..Fake::default()
        };
        let out = run(&mut io, &job, "hello", &[]).unwrap().out.unwrap();
        assert_eq!(out["kind"], "failed");
        assert!(
            out["reason"]
                .as_str()
                .unwrap()
                .contains("Windows-only for now")
        );
    }

    // its launch is Windows' alone
    #[cfg(windows)]
    #[test]
    fn a_sidebar_chat_with_a_hub_runs_through_the_bridge_with_no_cli_needed() {
        let job = json!({"provider": "antigravity", "id": "j", "seq": 1, "sessionId": "c1",
            "path": "C:\\g\\antigravity\\brain\\c1\\.system_generated\\logs\\transcript.jsonl"});
        let mut io = Fake {
            hub: Some(AgyHub { port: 4321, pid: 9 }),
            ..Fake::default()
        };
        let l = run(&mut io, &job, "hello", &[]).unwrap();
        assert_eq!(l.out, None);
        assert_eq!(l.exe, "chatqd.exe");
        assert_eq!(l.stdin, b"hello");
        assert_eq!(
            l.args,
            [
                "hub-run",
                "--root",
                "R",
                "--home",
                "C:\\g\\antigravity",
                "--port",
                "4321",
                "--id",
                "c1"
            ]
        );
        // a mode, a model or an effort is refused, as is a CLI run's too-long prompt let through
        let plan = json!({"provider": "antigravity", "id": "j", "mode": "plan",
            "path": "C:\\g\\antigravity\\brain\\c1\\.system_generated\\logs\\transcript.jsonl"});
        let l = run(&mut io, &plan, "x", &[]).unwrap();
        assert!(l.out.is_some_and(|o| {
            o["reason"]
                .as_str()
                .unwrap()
                .contains("sidebar runs this chat")
        }));
        // no hub, no CLI: the refusal as before
        io.hub = None;
        let l = run(&mut io, &job, "hello", &[]).unwrap();
        assert!(l.out.is_some_and(|o| {
            o["reason"]
                .as_str()
                .unwrap()
                .starts_with("no antigravity CLI")
        }));
    }

    #[test]
    fn a_failed_exe_lookup_is_the_launchs_error() {
        let mut io = Fake {
            exe_err: Some("exe: gone".into()),
            ..Fake::default()
        };
        let e = run(&mut io, &json!({"provider": "claude"}), "p", &[]).unwrap_err();
        assert_eq!(e, "exe: gone");
    }

    #[test]
    fn a_claude_run_the_footer_and_the_command_line() {
        let mut io = claude();
        io.fresh = true;
        let job = json!({"provider": "claude", "id": "j1", "title": "T t", "sessionId": "s1",
                         "seq": 3, "mode": "plan"});
        let l = run(&mut io, &job, "Hi", &["C:\\q\\a b.pdf"]).unwrap();
        let mut want: Vec<String> = [
            "-p",
            "--session-id",
            "s1",
            "--name",
            "T t",
            "--output-format",
            "stream-json",
            "--verbose",
            "--permission-mode",
            "plan",
            "--permission-prompts",
            "none",
            "--add-dir",
        ]
        .map(String::from)
        .into();
        want.push(join(&paths().queue, "j1"));
        assert_eq!(l.args, want);
        assert_eq!(
            l.stdin,
            b"Hi\n\nAttached files - read each one:\n- C:\\q\\a b.pdf".to_vec()
        );
        assert!(
            l.cmd_line
                .starts_with("\"claude.exe\" -p --session-id s1 --name \"T t\"")
        );
        assert!(l.run_at.is_some());
        assert_eq!(l.timeout, RUN_TIMEOUT);
    }

    #[test]
    fn an_ultracode_run_writes_its_settings_and_a_refusal_takes_them_back() {
        let mut io = claude();
        io.found.exe = Some("C:\\npm\\claude.cmd".into());
        let job = json!({"provider": "claude", "id": "j1", "runModel": "a\"b"});
        let p = paths();
        let cx = Ctx {
            paths: &p,
            fl: Flavour::Core,
            parent: &[],
        };
        let carry = Carry {
            ultracode: true,
            effort: None,
        };
        let l = launch(&mut io, &cx, &job, "x", &[], None, &carry).unwrap();
        assert!(l.out.is_some() && l.own_set.is_none());
        assert!(io.saved.is_empty(), "the file went with the refusal");
        // and without the quote it stays, named after --settings
        let job = json!({"provider": "claude", "id": "j1"});
        let l = launch(&mut io, &cx, &job, "x", &[], None, &carry).unwrap();
        let file = p.run_settings_file("j1");
        let path = file.to_string_lossy().into_owned();
        assert_eq!(l.own_set.as_deref(), Some(file.as_path()));
        assert_eq!(io.saved[&path], own_set_text(Flavour::Core));
        assert!(
            l.args
                .windows(2)
                .any(|w| w == ["--settings", path.as_str()])
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_new_antigravity_chat_with_a_hub_up_is_still_agys_own_run() {
        let job = json!({"provider": "antigravity", "id": "j", "seq": 1, "kind": "new"});
        let mut io = Fake {
            found: ExeFound {
                exe: Some("agy.exe".into()),
                version: Some("1.0.0".into()),
            },
            hub: Some(AgyHub { port: 4321, pid: 9 }),
            ..Fake::default()
        };
        let l = run(&mut io, &job, "a new chat with a hub up", &[]).unwrap();
        assert_eq!(l.out, None);
        assert_eq!(l.exe, "agy.exe");
        assert!(
            !l.args
                .iter()
                .any(|a| a == "hub-run" || a == "--conversation"),
            "{:?}",
            l.args
        );
    }

    /// The started alert names a prompt by its first line as it is sent: a
    /// prompt with none of its own gets one from what a run puts after it.
    #[test]
    fn a_blank_prompts_first_line_is_what_the_attachments_add() {
        let claude_job = json!({"provider": "claude", "id": "j1", "sessionId": "s1", "seq": 3});
        let codex_job = json!({"provider": "codex", "id": "j", "seq": 1, "sessionId": "t1",
            "path": "C:\\c\\rollout-t1.jsonl"});
        let first = |job: &Value, files: &[&str]| {
            let mut io = if job["provider"] == "codex" {
                Fake {
                    found: ExeFound {
                        exe: Some("C:\\x\\codex.exe".into()),
                        version: None,
                    },
                    ..Fake::default()
                }
            } else {
                claude()
            };
            let l = run(&mut io, job, " \r\n ", files).unwrap();
            crate::board::prompt_stats(&String::from_utf8_lossy(&l.stdin)).first
        };
        let footer = "Attached files - read each one:";
        let note = "(1 image is attached to this message.)";
        let both = ["C:\\q\\a.png", "C:\\q\\b.pdf"];
        assert_eq!(first(&claude_job, &both), footer);
        assert_eq!(first(&claude_job, &[]), "");
        assert_eq!(first(&codex_job, &both[..1]), note);
        assert_eq!(first(&codex_job, &both[1..]), footer);
    }
}
