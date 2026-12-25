// The setup view (docs/maintenance-spec.md 7.2, step 5.1): what Claude Code
// has set up on this PC, section by section, each row with where it came
// from. Reading only: the view never edits a file (the switches are step 7's)
// and runs nothing but `claude plugin list --json` and `claude plugin
// marketplace list --json` through the [Runner] (a row's Details is
// [details]). It does not run `claude mcp list`, which starts the servers.
//
//   plugins      the plugins' enabled state per scope, what `claude plugin
//                list` says is installed, and the marketplaces
//   skills       ~/.claude/skills, the project's .claude/skills, and the
//                skills of each enabled plugin
//   hooks        the `hooks` key of each scope's settings and of each enabled
//                plugin's hooks/hooks.json
//   mcp          ~/.claude.json's `mcpServers` (user), that file's
//                `projects[<project>].mcpServers` (local), <project>/.mcp.json
//   permissions  `permissions.allow`, `deny` and `ask` of each scope
//   vscode       the `claudeCode.*` and `chatManager.*` keys of VS Code's user
//                settings.json (JSONC)
//   files        CLAUDE.md of each scope, and the project's memory files
//
// Scopes, highest first, as Claude Code ranks them: managed, local project,
// shared project, user ([Scope]). A single value (a plugin's enabled state)
// has a row per scope that sets it: the highest is *in effect*, the rest
// *overridden by <scope>*. A list that adds up (rules, hooks, servers) is a row
// per entry, all in effect, except a rule in `allow` and in `deny` (*deny
// wins*, on both rows), every hook not managed under `allowManagedHooksOnly`
// (*silenced by policy*), and a server name in two scopes (the higher is in
// effect). With no project picked the view holds the user and managed scopes
// only, and says so.
//
// A secret is never shown: an MCP server goes through the export's own
// stripping ([secrets::strip_mcp_server]), VS Code's file through
// [secrets::redact_jsonc], and any string with a key's shape is the mark. The
// view is stricter than the export where the export copies a file whole: a
// VS Code key that names a secret, or an object member that does, shows no
// value ([hide_named]), and a hook command or a server's command line has the
// value a name labels in it hidden ([scrub]). A secret no name labels is not
// told from other words and shows. A file over a size cap is said, not read.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use regex::{Captures, Regex};
use serde_json::{Map, Value, json};

use super::jsonc;
use super::keys;
use super::plugins;
use super::secrets;
use super::switches::{self, HookId};
use crate::maint::env::Env;
use crate::maint::out::{self, Sink};
use crate::maint::run::{Cmd, Runner};

/// The sections, in the order of the Setup page (spec 3.4.2).
pub const SECTIONS: [&str; 7] = [
    "plugins",
    "skills",
    "hooks",
    "mcp",
    "permissions",
    "vscode",
    "files",
];

/// Where a setting comes from. The order of the variants is the rank: the
/// lower is the higher scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    Managed,
    Local,
    Project,
    User,
}

impl Scope {
    pub fn word(self) -> &'static str {
        match self {
            Scope::Managed => "managed",
            Scope::Local => "local",
            Scope::Project => "project",
            Scope::User => "user",
        }
    }
}

/// What the view is asked: one section, the project (none: user and managed
/// only) and where the managed policy files are.
#[derive(Clone, Debug)]
pub struct Opts {
    pub section: String,
    pub project: Option<PathBuf>,
    pub managed: PathBuf,
}

/// Where Claude Code's docs put the managed settings on Windows:
/// `C:\Program Files\ClaudeCode` (`managed-settings.json`, the
/// `managed-settings.d` folder beside it, and `CLAUDE.md`). The older
/// `C:\ProgramData\ClaudeCode` is no longer read by Claude Code, and is not
/// looked at here. Only files are read: a policy that reaches Claude Code
/// through the registry or the claude.ai console is not seen.
pub fn managed_dir() -> PathBuf {
    std::env::var_os("ProgramFiles")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"))
        .join("ClaudeCode")
}

/// The most a JSON file of the view (settings, `~/.claude.json`, a plugin
/// list, VS Code's settings) is read at; a larger one is said, not read.
const MAX_JSON: u64 = 32 << 20;
/// The most a SKILL.md is read at (only its front matter is wanted).
const MAX_TEXT: u64 = 1 << 20;
/// The most a CLAUDE.md or memory file is read at to count its lines.
const MAX_LINES: u64 = 8 << 20;

const IN_EFFECT: &str = "in effect";
const SILENCED: &str = "silenced by policy";
const DENY_WINS: &str = "deny wins";

/// One row, before it is given its section.
struct Row {
    name: String,
    detail: String,
    scope: String,
    from: String,
    state: String,
    note: String,
    /// what the Setup page switches it by (step 7): `{"kind","name","on"}`, for
    /// a user-scope plugin, MCP server or hook; a hook is named by its key, so
    /// no command is in the view's answer
    switch: Option<Value>,
}

fn row(name: &str, detail: &str, scope: &str, from: &Path, state: &str, note: &str) -> Row {
    Row {
        name: name.to_string(),
        detail: detail.to_string(),
        scope: scope.to_string(),
        from: from.to_string_lossy().into_owned(),
        state: state.to_string(),
        note: note.to_string(),
        switch: None,
    }
}

impl Row {
    fn json(&self, section: &str) -> Value {
        let mut v = json!({
            "section": section,
            "name": self.name,
            "detail": self.detail,
            "scope": self.scope,
            "from": self.from,
            "state": self.state,
            "note": self.note,
        });
        if let Some(sw) = &self.switch {
            v["switch"] = sw.clone();
        }
        v
    }

    /// The row, switchable as `kind` `name`, now `on` or off.
    fn switchable(mut self, kind: &str, name: &str, on: bool) -> Row {
        self.switch = Some(json!({"kind": kind, "name": name, "on": on}));
        self
    }
}

/// The word of a row that was switched off (no longer in the file it came from).
const OFF: &str = "off";

/// What a section found: its rows, what was said of the whole view, and the
/// files that could not be read.
#[derive(Default)]
struct Found {
    rows: Vec<Row>,
    header: Vec<String>,
    notes: Vec<String>,
}

// ---- reading ------------------------------------------------------------------

/// A JSON(C) file as a value. None when it is not there; a file that is there
/// and is not an object is None too, and `notes` says it, so nothing in it is
/// silently missing.
fn read_value(path: &Path, notes: &mut Vec<String>) -> Option<Value> {
    if too_large(path, MAX_JSON, notes) {
        return None;
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            notes.push(format!(
                "{} could not be read ({e}); nothing in it is listed",
                path.display()
            ));
            return None;
        }
    };
    let text = String::from_utf8_lossy(&bytes);
    match jsonc::parse_value(&text) {
        Some(v @ Value::Object(_)) => Some(v),
        _ => {
            notes.push(format!(
                "{} is not valid JSON; nothing in it is listed",
                path.display()
            ));
            None
        }
    }
}

/// Whether the file is over `max` bytes; `notes` says so when it is. A file
/// that is not there is not too large.
fn too_large(path: &Path, max: u64, notes: &mut Vec<String>) -> bool {
    let Some(len) = std::fs::metadata(path)
        .ok()
        .map(|m| m.len())
        .filter(|&l| l > max)
    else {
        return false;
    };
    let mb = |n: u64| n.div_ceil(1 << 20);
    notes.push(format!(
        "{} is too large ({} MB; the view reads {} MB at most); nothing in it is listed",
        path.display(),
        mb(len),
        mb(max)
    ));
    true
}

/// A text file whole; None when it is not there or is over `max` bytes.
fn read_text(path: &Path, max: u64) -> Option<String> {
    if std::fs::metadata(path).ok()?.len() > max {
        return None;
    }
    let b = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).into_owned())
}

/// A settings file of one scope.
struct Source {
    scope: Scope,
    path: PathBuf,
    doc: Value,
}

fn same_file(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
    n(a) == n(b)
}

/// Every settings file there is, highest first: the managed files (the last
/// of `managed-settings.d` first, `managed-settings.json` last, as they merge),
/// the project's local file, its shared file, the user's.
fn sources(env: &Env, opts: &Opts, notes: &mut Vec<String>) -> Vec<Source> {
    let mut found: Vec<Source> = Vec::new(); // lowest first
    let mut take = |scope: Scope, path: PathBuf, notes: &mut Vec<String>| {
        if let Some(doc) = read_value(&path, notes) {
            found.push(Source { scope, path, doc });
        }
    };
    let user = env.claude.join("settings.json");
    take(Scope::User, user.clone(), notes);
    if let Some(p) = &opts.project {
        let dir = p.join(".claude");
        let shared = dir.join("settings.json");
        // a project that is the home itself holds the user's file
        if !same_file(&shared, &user) {
            take(Scope::Project, shared, notes);
        }
        take(Scope::Local, dir.join("settings.local.json"), notes);
    }
    take(
        Scope::Managed,
        opts.managed.join("managed-settings.json"),
        notes,
    );
    let mut drop_ins: Vec<PathBuf> = std::fs::read_dir(opts.managed.join("managed-settings.d"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                !n.starts_with('.') && n.to_ascii_lowercase().ends_with(".json")
            })
        })
        .collect();
    drop_ins.sort();
    for p in drop_ins {
        take(Scope::Managed, p, notes);
    }
    found.reverse();
    found
}

/// `allowManagedHooksOnly` true in a managed file.
fn managed_hooks_only(src: &[Source]) -> bool {
    src.iter().any(|s| {
        s.scope == Scope::Managed
            && s.doc.get("allowManagedHooksOnly").and_then(Value::as_bool) == Some(true)
    })
}

/// A string that may hold a key is the mark instead.
fn safe(s: &str) -> String {
    if secrets::first_hit(s).is_some() {
        secrets::MARK.to_string()
    } else {
        s.to_string()
    }
}

/// Every non-empty string of `v` is the mark when `named` (its key names a
/// secret) or when it sits under a member that does.
fn hide_named(v: &mut Value, named: bool) {
    match v {
        Value::String(s) if named && !s.is_empty() => *s = secrets::MARK.to_string(),
        Value::Array(a) => a.iter_mut().for_each(|x| hide_named(x, named)),
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                hide_named(x, named || secrets::secret_name(k));
            }
        }
        _ => {}
    }
}

/// A command line, a prompt or a url as the view shows it: [safe], and the
/// value a name labels in it is the mark too, where the text says so: `NAME=v`
/// (an env entry or a `--flag=v`), `--flag v`, `Name: v` (a header) and
/// `Bearer v`, the name being a secret's ([secrets::secret_name]). A secret
/// that no name labels (a bare argument, `-t v`) cannot be told from any other
/// word and is shown, as the export copies it.
fn scrub(text: &str) -> String {
    static RE: OnceLock<[Regex; 4]> = OnceLock::new();
    let [assign, flag, header, bearer] = RE.get_or_init(|| {
        let re = |p: &str| Regex::new(p).expect("a fixed pattern");
        [
            re(r#"([A-Za-z_][A-Za-z0-9_.-]*)=("[^"]*"|'[^']*'|[^\s"']+)"#),
            re(r#"(--[A-Za-z0-9_-]+)(\s+)("[^"]*"|'[^']*'|[^\s"'-][^\s"']*)"#),
            re(r#"([A-Za-z][A-Za-z0-9_-]*)(\s*:\s*)([^"'\r\n]+)"#),
            re(r#"(?i)\b(Bearer\s+)[^\s"']+"#),
        ]
    });
    let s = safe(text);
    let s = assign.replace_all(&s, |c: &Captures| {
        if secrets::secret_name(&c[1]) {
            format!("{}={}", &c[1], secrets::MARK)
        } else {
            c[0].to_string()
        }
    });
    let s = flag.replace_all(&s, |c: &Captures| {
        if secrets::secret_name(&c[1]) {
            format!("{}{}{}", &c[1], &c[2], secrets::MARK)
        } else {
            c[0].to_string()
        }
    });
    let s = header.replace_all(&s, |c: &Captures| {
        if secrets::secret_name(&c[1]) {
            format!("{}{}{}", &c[1], &c[2], secrets::MARK)
        } else {
            c[0].to_string()
        }
    });
    bearer
        .replace_all(&s, |c: &Captures| format!("{}{}", &c[1], secrets::MARK))
        .into_owned()
}

fn plugin_name(id: &str) -> &str {
    id.split_once('@').map_or(id, |(n, _)| n)
}

// ---- installed plugins (for skills and hooks) ---------------------------------------

/// A plugin of `~/.claude/plugins/installed_plugins.json`: where it is
/// installed, when it is enabled.
struct Installed {
    id: String,
    dir: PathBuf,
}

/// The enabled state of each plugin id as the highest scope that names it says.
fn enabled_by_scope(src: &[Source]) -> HashMap<String, bool> {
    let mut out: HashMap<String, bool> = HashMap::new();
    for s in src {
        for (id, v) in s
            .doc
            .get("enabledPlugins")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            out.entry(id.clone())
                .or_insert_with(|| v.as_bool() == Some(true));
        }
    }
    out
}

/// The enabled plugins that are installed, in the file's order, read tolerant:
/// a version 2 file holds a list of installs per id, an older one an object; a
/// project's or local install counts for the picked project only.
fn enabled_installs(
    env: &Env,
    opts: &Opts,
    src: &[Source],
    notes: &mut Vec<String>,
) -> Vec<Installed> {
    let enabled = enabled_by_scope(src);
    let path = env.claude.join("plugins").join("installed_plugins.json");
    let Some(doc) = read_value(&path, notes) else {
        return Vec::new();
    };
    let mut out: Vec<Installed> = Vec::new();
    for (id, entries) in doc
        .get("plugins")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        if enabled.get(id) != Some(&true) {
            continue;
        }
        let list: Vec<&Value> = match entries {
            Value::Array(a) => a.iter().collect(),
            o @ Value::Object(_) => vec![o],
            _ => Vec::new(),
        };
        for e in list {
            let scope = e.get("scope").and_then(Value::as_str).unwrap_or("user");
            let for_project = e.get("projectPath").and_then(Value::as_str);
            let mine = match (scope, for_project, &opts.project) {
                ("user" | "managed", _, _) => true,
                (_, None, _) => true,
                (_, Some(p), Some(mine)) => same_file(Path::new(p), mine),
                (_, Some(_), None) => false,
            };
            let Some(dir) = e.get("installPath").and_then(Value::as_str) else {
                continue;
            };
            let dir = PathBuf::from(dir);
            if mine && !out.iter().any(|i| i.id == *id && i.dir == dir) {
                out.push(Installed {
                    id: id.clone(),
                    dir,
                });
            }
        }
    }
    out
}

// ---- plugins --------------------------------------------------------------------------

fn plugins_section(env: &Env, runner: &dyn Runner, opts: &Opts, f: &mut Found) {
    let src = sources(env, opts, &mut f.notes);
    let (markets, installed) = if runner.find("claude").is_none() {
        f.notes.push(
            "claude was not found on PATH; the installed plugins and marketplaces are not listed"
                .into(),
        );
        (None, None)
    } else {
        let (m, p) = plugins::installed(runner);
        if m.is_none() || p.is_none() {
            f.notes.push(
                "claude's plugin lists could not be read; what is installed is not listed".into(),
            );
        }
        (m, p)
    };
    let by_id: HashMap<&str, &Value> = installed
        .iter()
        .flatten()
        .filter_map(|p| Some((plugins::plugin_id(p)?, p)))
        .collect();
    // a plugin the user's own `claude plugin enable|disable` reaches (step 7):
    // installed at user scope and not Chat Manager's own
    let switchable = |id: &str| {
        !switches::own_plugin(id)
            && by_id.get(id).is_some_and(|p| {
                p.get("scope")
                    .and_then(Value::as_str)
                    .is_none_or(|s| s == "user")
            })
    };
    let version = |id: &str| -> String {
        match (&installed, by_id.get(id)) {
            (_, Some(p)) => match p.get("version").and_then(Value::as_str) {
                Some(v) => format!("; installed {v}"),
                None => "; installed".to_string(),
            },
            (Some(_), None) => "; not installed".to_string(),
            (None, None) => String::new(),
        }
    };

    // the enabled state, one row per scope that names the plugin
    let mut ids: Vec<String> = Vec::new();
    for s in &src {
        for id in s
            .doc
            .get("enabledPlugins")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(Map::keys)
        {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
    }
    for id in &ids {
        let mut top: Option<Scope> = None;
        for s in &src {
            let Some(v) = s.doc.get("enabledPlugins").and_then(|e| e.get(id.as_str())) else {
                continue;
            };
            let state = match top {
                None => {
                    top = Some(s.scope);
                    IN_EFFECT.to_string()
                }
                Some(t) => format!("overridden by {}", t.word()),
            };
            let on = if v.as_bool() == Some(true) {
                "enabled"
            } else {
                "disabled"
            };
            let mut r = row(
                id,
                &format!("{on}{}", version(id)),
                s.scope.word(),
                &s.path,
                &state,
                "",
            );
            if s.scope == Scope::User && switchable(id) {
                r = r.switchable("plugin", id, v.as_bool() == Some(true));
            }
            f.rows.push(r);
        }
    }

    // installed and named by no scope: what `claude plugin list` says alone
    for p in installed.iter().flatten() {
        let Some(id) = plugins::plugin_id(p) else {
            continue;
        };
        if ids.iter().any(|i| i == id) {
            continue;
        }
        let on = if p.get("enabled").and_then(Value::as_bool) == Some(false) {
            "disabled"
        } else {
            "enabled"
        };
        let scope = p.get("scope").and_then(Value::as_str).unwrap_or("user");
        let from = p.get("installPath").and_then(Value::as_str).unwrap_or("");
        let mut r = row(
            id,
            &format!("{on}{}", version(id)),
            scope,
            Path::new(from),
            IN_EFFECT,
            "",
        );
        if scope == "user" && switchable(id) {
            r = r.switchable("plugin", id, on == "enabled");
        }
        f.rows.push(r);
    }

    for m in markets.iter().flatten() {
        let Some(name) = m.get("name").and_then(Value::as_str) else {
            continue;
        };
        let source = m
            .get("repo")
            .or_else(|| m.get("url"))
            .or_else(|| m.get("path"))
            .or_else(|| m.get("source").and_then(|s| s.get("repo")))
            .or_else(|| m.get("source").and_then(|s| s.get("url")))
            .or_else(|| m.get("source").and_then(|s| s.get("path")))
            .and_then(Value::as_str)
            .unwrap_or("");
        let from = m
            .get("installLocation")
            .and_then(Value::as_str)
            .unwrap_or("");
        f.rows.push(row(
            name,
            &format!("marketplace; {}", safe(source)),
            "user",
            Path::new(from),
            IN_EFFECT,
            "",
        ));
    }
}

/// `claude plugin details <name>`: its text as the program wrote it, its
/// token cost among it, unparsed (spec 7.2).
pub fn details(runner: &dyn Runner, name: &str) -> Value {
    // a name that starts with `-` would be a flag for claude
    if name.is_empty() || name.starts_with('-') {
        return out::refused("that is not a plugin name");
    }
    if runner.find("claude").is_none() {
        return out::refused("claude was not found on PATH");
    }
    match runner
        .run(&Cmd::new("claude", &["plugin", "details", name]).timeout(Duration::from_secs(60)))
    {
        Ok(r) if r.ok() => json!({"outcome": "details", "name": name, "text": r.stdout}),
        Ok(r) => {
            let why = if r.timed_out {
                "it took too long".to_string()
            } else {
                let said = r.stderr.trim();
                let said = if said.is_empty() {
                    r.stdout.trim()
                } else {
                    said
                };
                match r.code {
                    Some(c) if said.is_empty() => format!("it failed (exit {c})"),
                    _ => said.lines().next().unwrap_or("it failed").to_string(),
                }
            };
            out::refused(&format!("claude plugin details {name}: {why}"))
        }
        Err(e) => out::refused(&format!("claude plugin details could not run: {e}")),
    }
}

// ---- skills ---------------------------------------------------------------------------

/// The `name` and `description` of a SKILL.md's front matter. A value that
/// is a block (`>`, `|`, or nothing, with indented lines under it) is those
/// lines joined by a space.
fn front_matter(text: &str) -> (Option<String>, Option<String>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return (None, None);
    }
    let body: Vec<&str> = lines.take_while(|l| l.trim_end() != "---").collect();
    let (mut name, mut desc) = (None, None);
    let mut i = 0;
    while i < body.len() {
        let line = body[i];
        i += 1;
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        if line.starts_with([' ', '\t']) {
            continue;
        }
        let mut val = val.trim().to_string();
        if matches!(val.as_str(), "" | ">" | ">-" | ">+" | "|" | "|-" | "|+") {
            let mut parts: Vec<&str> = Vec::new();
            while i < body.len() && (body[i].starts_with([' ', '\t']) || body[i].trim().is_empty())
            {
                if !body[i].trim().is_empty() {
                    parts.push(body[i].trim());
                }
                i += 1;
            }
            val = parts.join(" ");
        } else if val.len() >= 2
            && ((val.starts_with('"') && val.ends_with('"'))
                || (val.starts_with('\'') && val.ends_with('\'')))
        {
            val = val[1..val.len() - 1].to_string();
        }
        match key.trim() {
            "name" => name = Some(val),
            "description" => desc = Some(val),
            _ => {}
        }
    }
    (name, desc)
}

/// `<dir>/skills/*/SKILL.md`, by folder name.
fn skill_files(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(dir.join("skills"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.path().join("SKILL.md");
            file.is_file()
                .then(|| (e.file_name().to_string_lossy().into_owned(), file))
        })
        .collect();
    v.sort();
    v
}

fn skills_section(env: &Env, opts: &Opts, f: &mut Found) {
    let src = sources(env, opts, &mut f.notes);
    let add = |scope: &str, prefix: &str, dir: &Path, note: &str, f: &mut Found| {
        for (folder, file) in skill_files(dir) {
            let (name, desc) = read_text(&file, MAX_TEXT)
                .map(|t| front_matter(&t))
                .unwrap_or((None, None));
            let name = name.unwrap_or(folder);
            f.rows.push(row(
                &format!("{prefix}{name}"),
                &safe(&desc.unwrap_or_default()),
                scope,
                &file,
                IN_EFFECT,
                note,
            ));
        }
    };
    add("user", "", &env.claude, "", f);
    // a project that is the home holds the user's skills as its own
    if let Some(p) = &opts.project
        && !same_file(&p.join(".claude"), &env.claude)
    {
        add("project", "", &p.join(".claude"), "", f);
    }
    for i in enabled_installs(env, opts, &src, &mut f.notes) {
        add(
            "plugin",
            &format!("{}:", plugin_name(&i.id)),
            &i.dir,
            &format!("plugin {}", i.id),
            f,
        );
    }
}

// ---- hooks ----------------------------------------------------------------------------

/// What a hook runs, without a secret, and its timeout.
fn hook_detail(h: &Value) -> String {
    let kind = h.get("type").and_then(Value::as_str).unwrap_or("command");
    let what = ["command", "prompt", "url", "agent"]
        .iter()
        .find_map(|k| h.get(*k).and_then(Value::as_str));
    let mut detail = match (kind, what) {
        ("command", Some(c)) => scrub(c),
        (k, Some(w)) => format!("{k}: {}", scrub(w)),
        (k, None) => k.to_string(),
    };
    if let Some(t) = h.get("timeout").and_then(Value::as_f64) {
        detail.push_str(&format!(" (timeout {t} s)"));
    }
    detail
}

/// The hooks of a `hooks` object: event, matcher, what runs and its timeout.
/// A user hook can be switched off (step 7), by its key.
fn hook_rows(hooks: &Value, scope: &str, from: &Path, state: &str, note: &str, out: &mut Vec<Row>) {
    for (event, groups) in hooks.as_object().into_iter().flatten() {
        for g in groups.as_array().into_iter().flatten() {
            let matcher = g.get("matcher").and_then(Value::as_str).unwrap_or("");
            let name = if matcher.is_empty() {
                event.clone()
            } else {
                format!("{event} {matcher}")
            };
            for h in g
                .get("hooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let mut r = row(&name, &hook_detail(h), scope, from, state, note);
                if scope == Scope::User.word() && h.is_object() {
                    let id = HookId {
                        event: event.clone(),
                        matcher: matcher.to_string(),
                        hook: h.clone(),
                    };
                    r = r.switchable("hook", &id.key(), true);
                }
                out.push(r);
            }
        }
    }
}

fn hooks_section(env: &Env, opts: &Opts, f: &mut Found) {
    let src = sources(env, opts, &mut f.notes);
    let only = managed_hooks_only(&src);
    if only {
        f.header.push(
            "A managed policy allows managed hooks only: every hook that is not from managed settings is silenced."
                .into(),
        );
    }
    let state_of = |managed: bool| {
        if only && !managed {
            SILENCED
        } else {
            IN_EFFECT
        }
    };
    for s in &src {
        if let Some(h) = s.doc.get("hooks") {
            hook_rows(
                h,
                s.scope.word(),
                &s.path,
                state_of(s.scope == Scope::Managed),
                "",
                &mut f.rows,
            );
        }
    }
    // the user's hooks that were switched off, to switch back on
    match switches::hooks_off(env) {
        Ok(list) => {
            let from = switches::hooks_off_path(env);
            for id in list {
                f.rows.push(
                    row(
                        &id.label(),
                        &hook_detail(&id.hook),
                        Scope::User.word(),
                        &from,
                        OFF,
                        "",
                    )
                    .switchable("hook", &id.key(), false),
                );
            }
        }
        Err(e) => f.notes.push(e),
    }
    for i in enabled_installs(env, opts, &src, &mut f.notes) {
        let file = i.dir.join("hooks").join("hooks.json");
        if let Some(doc) = read_value(&file, &mut f.notes)
            && let Some(h) = doc.get("hooks")
        {
            hook_rows(
                h,
                "plugin",
                &file,
                state_of(false),
                &format!("plugin {}", i.id),
                &mut f.rows,
            );
        }
    }
}

// ---- MCP servers ----------------------------------------------------------------------

/// A path as `~/.claude.json` keys a project: slashes and case are not told
/// apart.
fn path_key(p: &str) -> String {
    p.replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

/// What a server is, without a secret: `type`, then its command line or url.
fn server_detail(name: &str, server: &Value) -> String {
    let mut s = server.clone();
    let mut whats = Vec::new();
    secrets::strip_mcp_server(name, &mut s, &mut whats);
    secrets::redact_strings(&mut s, "", &mut whats);
    let kind = s.get("type").and_then(Value::as_str);
    let what = plugins::server_command(&s)
        .or_else(|| s.get("url").and_then(Value::as_str).map(str::to_string))
        .map(|w| scrub(&w));
    match (kind, what) {
        (Some(k), Some(w)) => format!("{k}: {w}"),
        (None, Some(w)) => w,
        (Some(k), None) => k.to_string(),
        (None, None) => String::new(),
    }
}

fn mcp_section(env: &Env, opts: &Opts, f: &mut Found) {
    let mut listed: Vec<(Scope, PathBuf, Map<String, Value>)> = Vec::new(); // highest first
    let claude_json = env.claude_json();
    let doc = read_value(&claude_json, &mut f.notes);
    if let (Some(p), Some(doc)) = (&opts.project, &doc) {
        let want = path_key(&p.to_string_lossy());
        if let Some(servers) = doc
            .get("projects")
            .and_then(Value::as_object)
            .and_then(|all| all.iter().find(|(k, _)| path_key(k) == want))
            .and_then(|(_, v)| v.get("mcpServers"))
            .and_then(Value::as_object)
        {
            listed.push((Scope::Local, claude_json.clone(), servers.clone()));
        }
    }
    if let Some(p) = &opts.project {
        let file = p.join(".mcp.json");
        if let Some(servers) = read_value(&file, &mut f.notes)
            .as_ref()
            .and_then(|d| d.get("mcpServers"))
            .and_then(Value::as_object)
        {
            listed.push((Scope::Project, file, servers.clone()));
        }
    }
    if let Some(servers) = doc
        .as_ref()
        .and_then(|d| d.get("mcpServers"))
        .and_then(Value::as_object)
    {
        listed.push((Scope::User, claude_json, servers.clone()));
    }
    let mut top: HashMap<String, Scope> = HashMap::new();
    for (scope, file, servers) in &listed {
        for (name, server) in servers {
            let state = match top.get(name) {
                None => {
                    top.insert(name.clone(), *scope);
                    IN_EFFECT.to_string()
                }
                Some(t) => format!("overridden by {}", t.word()),
            };
            let mut r = row(
                name,
                &server_detail(name, server),
                scope.word(),
                file,
                &state,
                "",
            );
            if *scope == Scope::User {
                r = r.switchable("mcp", name, true);
            }
            f.rows.push(r);
        }
    }
    // the user's servers that were switched off, to switch back on
    match switches::servers_off(env) {
        Ok(list) => {
            let from = switches::mcp_off_path(env);
            let live = |n: &str| {
                listed
                    .iter()
                    .any(|(sc, _, servers)| *sc == Scope::User && servers.contains_key(n))
            };
            for (name, server) in list.iter().filter(|(n, _)| !live(n)) {
                f.rows.push(
                    row(
                        name,
                        &server_detail(name, server),
                        Scope::User.word(),
                        &from,
                        OFF,
                        "",
                    )
                    .switchable("mcp", name, false),
                );
            }
        }
        Err(e) => f.notes.push(e),
    }
}

// ---- permissions ----------------------------------------------------------------------

fn permissions_section(env: &Env, opts: &Opts, f: &mut Found) {
    let src = sources(env, opts, &mut f.notes);
    let mut rules: Vec<(&Source, &'static str, String)> = Vec::new();
    for s in &src {
        for kind in ["allow", "deny", "ask"] {
            for r in s
                .doc
                .get("permissions")
                .and_then(|p| p.get(kind))
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                rules.push((s, kind, r.to_string()));
            }
        }
    }
    let denied: Vec<&str> = rules
        .iter()
        .filter(|(_, k, _)| *k == "deny")
        .map(|(_, _, r)| r.as_str())
        .collect();
    let allowed: Vec<&str> = rules
        .iter()
        .filter(|(_, k, _)| *k == "allow")
        .map(|(_, _, r)| r.as_str())
        .collect();
    for (s, kind, rule) in &rules {
        let clash = match *kind {
            "allow" => denied.contains(&rule.as_str()),
            "deny" => allowed.contains(&rule.as_str()),
            _ => false,
        };
        f.rows.push(row(
            &safe(rule),
            kind,
            s.scope.word(),
            &s.path,
            if clash { DENY_WINS } else { IN_EFFECT },
            "",
        ));
    }
}

// ---- VS Code --------------------------------------------------------------------------

fn vscode_section(env: &Env, f: &mut Found) {
    let path = env.vscode_user.join("settings.json");
    if too_large(&path, MAX_JSON, &mut f.notes) {
        return;
    }
    let Some(text) = read_text(&path, MAX_JSON) else {
        return;
    };
    // the file as an export would carry it: the values of secret entries and
    // any string with a key's shape taken out
    let text = secrets::redact_jsonc(&text, &mut Vec::new()).unwrap_or(text);
    let Some(Value::Object(doc)) = jsonc::parse_value(&text) else {
        f.notes.push(format!(
            "{} is not valid JSON; nothing in it is listed",
            path.display()
        ));
        return;
    };
    for (key, v) in &doc {
        if !(key.starts_with("claudeCode.") || key.starts_with("chatManager.")) {
            continue;
        }
        // a key that names a secret (`claudeCode.apiKey`, or `password` inside
        // an object) shows no string of its value, whatever the string looks like
        let mut v = v.clone();
        hide_named(&mut v, secrets::secret_name(key));
        let detail = match &v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        f.rows.push(row(key, &detail, "user", &path, IN_EFFECT, ""));
    }
}

// ---- files ----------------------------------------------------------------------------

fn lines_of(path: &Path) -> String {
    if std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_LINES) {
        return "too large to count".into();
    }
    let n = std::fs::read(path)
        .map(|b| {
            b.iter().filter(|&&c| c == b'\n').count()
                + usize::from(b.last().is_some_and(|&c| c != b'\n'))
        })
        .unwrap_or(0);
    format!("{n} line{}", if n == 1 { "" } else { "s" })
}

fn files_section(env: &Env, opts: &Opts, f: &mut Found) {
    let add = |scope: &str, file: PathBuf, f: &mut Found| {
        if file.is_file() {
            let name = file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            f.rows
                .push(row(&name, &lines_of(&file), scope, &file, IN_EFFECT, ""));
        }
    };
    add("managed", opts.managed.join("CLAUDE.md"), f);
    if let Some(p) = &opts.project {
        add("local", p.join("CLAUDE.local.md"), f);
        add("project", p.join("CLAUDE.md"), f);
        // a project that is the home holds the user's file as its own
        if !same_file(&p.join(".claude"), &env.claude) {
            add("project", p.join(".claude").join("CLAUDE.md"), f);
        }
    }
    add("user", env.claude.join("CLAUDE.md"), f);
    if let Some(p) = &opts.project {
        let dir = env
            .claude
            .join("projects")
            .join(keys::project_key(&p.to_string_lossy()))
            .join("memory");
        let mut md: Vec<PathBuf> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("md")))
            .collect();
        md.sort();
        for file in md {
            add("memory", file, f);
        }
    }
}

// ---- the operation --------------------------------------------------------------------

/// `setup view --section <s> [--project <dir>]`: one section's rows as
/// `{"outcome":"view","section","project","header":[...],"notes":[...],"rows":[...]}`.
/// `header` is what holds for the whole view (no project picked; a policy that
/// silences hooks), `notes` the files that could not be read. Nothing is
/// written.
pub fn run(env: &Env, runner: &dyn Runner, opts: &Opts, sink: &mut dyn Sink) {
    let section = opts.section.as_str();
    if !SECTIONS.contains(&section) {
        sink.emit(out::refused(&format!(
            "{section} is not a section of the setup view ({})",
            SECTIONS.join(", ")
        )));
        return;
    }
    let mut f = Found::default();
    if opts.project.is_none() {
        f.header
            .push("No project is picked: only the user and managed scopes are shown.".into());
    }
    match section {
        "plugins" => plugins_section(env, runner, opts, &mut f),
        "skills" => skills_section(env, opts, &mut f),
        "hooks" => hooks_section(env, opts, &mut f),
        "mcp" => mcp_section(env, opts, &mut f),
        "permissions" => permissions_section(env, opts, &mut f),
        "vscode" => vscode_section(env, &mut f),
        _ => files_section(env, opts, &mut f),
    }
    sink.emit(json!({
        "outcome": "view",
        "section": section,
        "project": opts.project.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "header": f.header,
        "notes": f.notes,
        "rows": f.rows.iter().map(|r| r.json(section)).collect::<Vec<_>>(),
    }));
}

/// The project folders the chats name, for the Setup page's picker (spec
/// 3.4.2): the folder each `~/.claude/projects/<key>` holds transcripts for
/// ([keys::project_cwd]), those still there, sorted. `{"outcome":"projects",
/// "list":[...]}`. Reads transcripts as far as their first `cwd`; writes
/// nothing.
pub fn projects(env: &Env, sink: &mut dyn Sink) {
    sink.emit(json!({"outcome": "projects", "list": project_folders(env)}));
}

/// The folders the chats name that are still there, sorted, once each.
fn project_folders(env: &Env) -> Vec<String> {
    let mut list: Vec<String> = std::fs::read_dir(env.claude.join("projects"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter_map(|p| keys::project_cwd(&p))
        .filter(|p| Path::new(p).is_dir())
        .collect();
    list.sort_by_key(|p| p.to_lowercase());
    list.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    list
}

/// Every settings document a chat may run under: the user's and the managed
/// ones, and the shared and the local file of each project folder the chats
/// name. For Check's note of another wait hook, which has no project of its
/// own to ask about.
pub fn settings_docs(env: &Env) -> Vec<Value> {
    let mut notes = Vec::new();
    let opts = |project: Option<PathBuf>| Opts {
        section: String::new(),
        project,
        managed: env.managed.clone(),
    };
    let mut docs: Vec<Value> = sources(env, &opts(None), &mut notes)
        .into_iter()
        .map(|s| s.doc)
        .collect();
    for dir in project_folders(env) {
        let found = sources(env, &opts(Some(PathBuf::from(dir))), &mut notes);
        docs.extend(
            found
                .into_iter()
                .filter(|s| matches!(s.scope, Scope::Project | Scope::Local))
                .map(|s| s.doc),
        );
    }
    docs
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::maint::out::Collect;
    use crate::maint::run::{Fake as FakeRunner, Ran};
    use crate::maint::scratch;

    struct Fx {
        env: Env,
        project: PathBuf,
        managed: PathBuf,
    }

    fn fx(name: &str) -> Fx {
        let d = scratch("view", name);
        Fx {
            env: Env::under(&d.join("home"), &d.join("root")),
            project: d.join("proj"),
            managed: d.join("managed"),
        }
    }

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    impl Fx {
        fn opts(&self, section: &str, project: bool) -> Opts {
            Opts {
                section: section.into(),
                project: project.then(|| self.project.clone()),
                managed: self.managed.clone(),
            }
        }

        fn user(&self, text: &str) {
            put(&self.env.claude.join("settings.json"), text);
        }

        fn shared(&self, text: &str) {
            put(&self.project.join(".claude").join("settings.json"), text);
        }

        fn local(&self, text: &str) {
            put(
                &self.project.join(".claude").join("settings.local.json"),
                text,
            );
        }

        fn managed(&self, text: &str) {
            put(&self.managed.join("managed-settings.json"), text);
        }

        /// The view of a section with a runner that has no claude.
        fn view(&self, section: &str, project: bool) -> Value {
            self.view_with(section, project, &FakeRunner::new(&[]))
        }

        fn view_with(&self, section: &str, project: bool, runner: &FakeRunner) -> Value {
            let mut c = Collect::default();
            run(&self.env, runner, &self.opts(section, project), &mut c);
            c.outcome().expect("an outcome").clone()
        }
    }

    fn rows(v: &Value) -> Vec<&Value> {
        v["rows"].as_array().unwrap().iter().collect()
    }

    /// `(name, scope, state)` of each row.
    fn trio(v: &Value) -> Vec<(String, String, String)> {
        rows(v)
            .iter()
            .map(|r| {
                (
                    r["name"].as_str().unwrap().to_string(),
                    r["scope"].as_str().unwrap().to_string(),
                    r["state"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    fn t(a: &str, b: &str, c: &str) -> (String, String, String) {
        (a.to_string(), b.to_string(), c.to_string())
    }

    #[test]
    fn scopes_rank_managed_local_project_user() {
        let mut v = [Scope::User, Scope::Project, Scope::Managed, Scope::Local];
        v.sort();
        assert_eq!(
            v.iter().map(|s| s.word()).collect::<Vec<_>>(),
            ["managed", "local", "project", "user"]
        );
        // the sources come highest first, a managed drop-in above the managed file
        let f = fx("rank");
        f.user(r#"{"a": 1}"#);
        f.shared(r#"{"a": 1}"#);
        f.local(r#"{"a": 1}"#);
        f.managed(r#"{"a": 1}"#);
        put(
            &f.managed.join("managed-settings.d").join("20-b.json"),
            r#"{"a": 1}"#,
        );
        put(
            &f.managed.join("managed-settings.d").join("10-a.json"),
            r#"{"a": 1}"#,
        );
        put(&f.managed.join("managed-settings.d").join("x.txt"), "{}");
        put(&f.managed.join("managed-settings.d").join(".h.json"), "{}");
        let mut notes = Vec::new();
        let s = sources(&f.env, &f.opts("hooks", true), &mut notes);
        let order: Vec<String> = s
            .iter()
            .map(|s| {
                format!(
                    "{}:{}",
                    s.scope.word(),
                    s.path.file_name().unwrap().to_string_lossy()
                )
            })
            .collect();
        assert_eq!(
            order,
            [
                "managed:20-b.json",
                "managed:10-a.json",
                "managed:managed-settings.json",
                "local:settings.local.json",
                "project:settings.json",
                "user:settings.json",
            ]
        );
        assert!(notes.is_empty(), "{notes:?}");
        // no project: user and managed only, and the header says so
        let v = f.view("hooks", false);
        assert!(
            v["header"][0].as_str().unwrap().contains("No project"),
            "{v}"
        );
        assert!(v["project"].is_null());
        assert!(
            f.view("hooks", true)["header"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let mut notes = Vec::new();
        let s = sources(&f.env, &f.opts("hooks", false), &mut notes);
        assert_eq!(s.len(), 4, "no project, no project files");
        assert!(
            s.iter()
                .all(|s| matches!(s.scope, Scope::Managed | Scope::User))
        );
    }

    #[test]
    fn a_single_value_overridden_names_the_scope() {
        let f = fx("single");
        f.user(r#"{"enabledPlugins": {"x@m": true, "only-user@m": true}}"#);
        f.shared(r#"{"enabledPlugins": {"x@m": false}}"#);
        f.local(r#"{"enabledPlugins": {"x@m": true}}"#);
        let v = f.view("plugins", true);
        assert_eq!(
            trio(&v),
            [
                t("x@m", "local", "in effect"),
                t("x@m", "project", "overridden by local"),
                t("x@m", "user", "overridden by local"),
                t("only-user@m", "user", "in effect"),
            ]
        );
        assert_eq!(rows(&v)[1]["detail"], "disabled");
        // a managed value is above all of them, and each row says where it is
        f.managed(r#"{"enabledPlugins": {"x@m": false}}"#);
        let v = f.view("plugins", true);
        assert_eq!(
            trio(&v)[..4],
            [
                t("x@m", "managed", "in effect"),
                t("x@m", "local", "overridden by managed"),
                t("x@m", "project", "overridden by managed"),
                t("x@m", "user", "overridden by managed"),
            ]
        );
        assert!(
            rows(&v)[0]["from"]
                .as_str()
                .unwrap()
                .ends_with("managed-settings.json")
        );
        // without the project, only the user's and the managed
        let v = f.view("plugins", false);
        assert_eq!(
            trio(&v)[..2],
            [
                t("x@m", "managed", "in effect"),
                t("x@m", "user", "overridden by managed"),
            ]
        );
    }

    #[test]
    fn plugins_list_what_claude_says_beside_the_scopes() {
        let f = fx("plugins");
        f.user(r#"{"enabledPlugins": {"a@m": true, "gone@m": true}}"#);
        let r = FakeRunner::new(&["claude"])
            .reply(
                "claude",
                Ran {
                    code: Some(0),
                    stdout: r#"{"marketplaces":[{"name":"m","source":{"source":"github","repo":"o/r"},"installLocation":"C:/mk/m"}]}"#
                        .into(),
                    ..Ran::default()
                },
            )
            .reply(
                "claude",
                Ran {
                    code: Some(0),
                    stdout: r#"[{"id":"a@m","version":"1.2.0","scope":"user","enabled":true},
                               {"id":"b@m","version":"0.1","scope":"project","enabled":false,"installPath":"C:/p/b"}]"#
                        .into(),
                    ..Ran::default()
                },
            );
        let v = f.view_with("plugins", false, &r);
        assert_eq!(
            r.lines(),
            [
                "claude plugin marketplace list --json",
                "claude plugin list --json"
            ]
        );
        let got = trio(&v);
        assert_eq!(
            got,
            [
                t("a@m", "user", "in effect"),
                t("gone@m", "user", "in effect"),
                t("b@m", "project", "in effect"),
                t("m", "user", "in effect"),
            ]
        );
        let r = rows(&v);
        assert_eq!(r[0]["detail"], "enabled; installed 1.2.0");
        assert_eq!(r[1]["detail"], "enabled; not installed");
        assert_eq!(r[2]["detail"], "disabled; installed 0.1");
        assert_eq!(r[2]["from"], "C:/p/b");
        assert_eq!(r[3]["detail"], "marketplace; o/r");
        // no claude: the scopes still show, and the notes say what is missing
        let v = f.view("plugins", false);
        assert_eq!(trio(&v).len(), 2);
        assert!(
            v["notes"][0]
                .as_str()
                .unwrap()
                .contains("claude was not found")
        );
    }

    #[test]
    fn plugin_details_run_claude_and_give_its_text() {
        let r = FakeRunner::new(&["claude"]).reply(
            "claude",
            Ran {
                code: Some(0),
                stdout: "skills: 3\ntoken cost: ~1200\n".into(),
                ..Ran::default()
            },
        );
        let v = details(&r, "a@m");
        assert_eq!(v["outcome"], "details");
        assert_eq!(v["text"], "skills: 3\ntoken cost: ~1200\n");
        assert_eq!(r.lines(), ["claude plugin details a@m"]);
        // a flag is not a name, and no claude, or a failure, is a refusal
        let r = FakeRunner::new(&["claude"]);
        assert_eq!(details(&r, "--help")["outcome"], "refused");
        assert_eq!(details(&r, "")["outcome"], "refused");
        assert!(r.lines().is_empty());
        assert_eq!(details(&FakeRunner::new(&[]), "a")["outcome"], "refused");
        let r = FakeRunner::new(&["claude"]).reply(
            "claude",
            Ran {
                code: Some(1),
                stderr: "no such plugin: z\nmore".into(),
                ..Ran::default()
            },
        );
        let v = details(&r, "z");
        assert_eq!(v["outcome"], "refused");
        assert!(v["error"].as_str().unwrap().ends_with("no such plugin: z"));
    }

    #[test]
    fn allow_and_deny_of_one_rule_flag_deny_wins() {
        let f = fx("rules");
        f.user(
            r#"{"permissions": {"allow": ["Bash(git *)", "Read(./x)"], "ask": ["Bash(rm *)"]}}"#,
        );
        f.shared(r#"{"permissions": {"deny": ["Bash(git *)", "Read(./.env)"]}}"#);
        let v = f.view("permissions", true);
        assert_eq!(
            trio(&v),
            [
                t("Bash(git *)", "project", "deny wins"),
                t("Read(./.env)", "project", "in effect"),
                t("Bash(git *)", "user", "deny wins"),
                t("Read(./x)", "user", "in effect"),
                t("Bash(rm *)", "user", "in effect"),
            ]
        );
        let r = rows(&v);
        assert_eq!(r[0]["detail"], "deny");
        assert_eq!(r[2]["detail"], "allow");
        assert_eq!(r[4]["detail"], "ask");
        assert!(r[0]["from"].as_str().unwrap().contains("proj"));
        // without the project's file the user's allow stands alone
        let v = f.view("permissions", false);
        assert!(trio(&v).iter().all(|(_, _, s)| s == "in effect"));
    }

    #[test]
    fn hooks_list_each_scope_and_plugin_with_where() {
        let f = fx("hooks");
        f.user(
            r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [
                {"type": "command", "command": "python ~/.claude/hooks/g.py", "timeout": 10}]}],
                "Stop": [{"hooks": [{"type": "command", "command": "echo done"}]}]}}"#,
        );
        f.shared(
            r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "echo shared"}]}]}}"#,
        );
        f.local(
            r#"{"hooks": {"PostToolUse": [{"matcher": "Edit|Write", "hooks": [{"type": "command", "command": "echo local"}]}]}}"#,
        );
        // an enabled plugin's, a disabled one's, and one not installed
        f.user(
            &fs::read_to_string(f.env.claude.join("settings.json"))
                .unwrap()
                .replacen(
                    "{\"hooks\"",
                    "{\"enabledPlugins\": {\"on@m\": true, \"off@m\": false}, \"hooks\"",
                    1,
                ),
        );
        let on = f.env.claude.join("plugins").join("cache").join("on");
        let off = f.env.claude.join("plugins").join("cache").join("off");
        put(
            &on.join("hooks").join("hooks.json"),
            r#"{"description": "d", "hooks": {"PreToolUse": [{"matcher": "Monitor", "hooks": [{"type": "command", "command": "${CLAUDE_PLUGIN_ROOT}/w.exe"}]}]}}"#,
        );
        put(
            &off.join("hooks").join("hooks.json"),
            r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "echo off"}]}]}}"#,
        );
        put(
            &f.env.claude.join("plugins").join("installed_plugins.json"),
            &json!({"version": 2, "plugins": {
                "on@m": [{"scope": "user", "installPath": on.to_string_lossy(), "version": "1"}],
                "off@m": [{"scope": "user", "installPath": off.to_string_lossy()}],
            }})
            .to_string(),
        );
        let v = f.view("hooks", true);
        assert_eq!(
            trio(&v),
            [
                t("PostToolUse Edit|Write", "local", "in effect"),
                t("SessionStart", "project", "in effect"),
                t("PreToolUse Bash", "user", "in effect"),
                t("Stop", "user", "in effect"),
                t("PreToolUse Monitor", "plugin", "in effect"),
            ]
        );
        let r = rows(&v);
        assert_eq!(r[2]["detail"], "python ~/.claude/hooks/g.py (timeout 10 s)");
        assert_eq!(r[3]["detail"], "echo done");
        assert!(
            r[0]["from"]
                .as_str()
                .unwrap()
                .ends_with("settings.local.json")
        );
        assert!(r[1]["from"].as_str().unwrap().ends_with("settings.json"));
        assert!(r[4]["from"].as_str().unwrap().ends_with("hooks.json"));
        assert_eq!(r[4]["note"], "plugin on@m");
        assert_eq!(r[0]["section"], "hooks");
        assert!(v["header"].as_array().unwrap().is_empty());
        // no project: the user's and the plugin's only
        let v = f.view("hooks", false);
        assert_eq!(trio(&v).len(), 3);
    }

    #[test]
    fn managed_only_silences_the_other_hooks() {
        let f = fx("managed-only");
        f.user(r#"{"enabledPlugins": {"on@m": true}, "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "echo user"}]}]}}"#);
        f.local(
            r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "echo local"}]}]}}"#,
        );
        f.managed(
            r#"{"allowManagedHooksOnly": true, "hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "C:/policy/check.exe"}]}]}}"#,
        );
        let on = f.env.claude.join("plugins").join("cache").join("on");
        put(
            &on.join("hooks").join("hooks.json"),
            r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "echo plugin"}]}]}}"#,
        );
        put(
            &f.env.claude.join("plugins").join("installed_plugins.json"),
            &json!({"plugins": {"on@m": {"installPath": on.to_string_lossy()}}}).to_string(),
        );
        let v = f.view("hooks", true);
        assert_eq!(
            trio(&v),
            [
                t("PreToolUse Bash", "managed", "in effect"),
                t("Stop", "local", "silenced by policy"),
                t("Stop", "user", "silenced by policy"),
                t("Stop", "plugin", "silenced by policy"),
            ]
        );
        assert!(
            v["header"]
                .as_array()
                .unwrap()
                .iter()
                .any(|h| h.as_str().unwrap().contains("allows managed hooks only")),
            "{v}"
        );
        // false, or in a scope that is not managed, silences nothing
        f.managed(r#"{"allowManagedHooksOnly": false}"#);
        f.user(r#"{"allowManagedHooksOnly": true, "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "echo user"}]}]}}"#);
        let v = f.view("hooks", true);
        assert!(trio(&v).iter().all(|(_, _, s)| s == "in effect"), "{v}");
        assert!(v["header"].as_array().unwrap().is_empty());
    }

    #[test]
    fn mcp_from_the_key_alone_local_and_mcp_json() {
        let f = fx("mcp");
        let key = f
            .project
            .to_string_lossy()
            .replace('\\', "/")
            .to_uppercase();
        put(
            &f.env.claude_json(),
            &json!({
                "numStartups": 4,
                "oauthAccount": {"emailAddress": "me@example.com"},
                "mcpServers": {
                    "fetch": {"command": "uvx", "args": ["mcp-server-fetch"]},
                    "shared": {"command": "user-copy"},
                    "gh": {"type": "http", "url": "https://h/mcp?token=tok-9f3k&a=b",
                           "headers": {"Authorization": "Bearer z"}}
                },
                "projects": {
                    key: {"mcpServers": {"mine": {"command": "node", "args": ["m.js", "--api-key", "sk-ant-zzz"]}}},
                    "C:/other": {"mcpServers": {"not-mine": {"command": "x"}}}
                }
            })
            .to_string(),
        );
        put(
            &f.project.join(".mcp.json"),
            r#"{"mcpServers": {"shared": {"command": "proj-copy"}, "p": {"type": "sse", "url": "https://p/sse"}}}"#,
        );
        let runner = FakeRunner::new(&["claude"]);
        let v = f.view_with("mcp", true, &runner);
        // claude mcp list starts the servers: it is never asked
        assert!(runner.lines().is_empty(), "{:?}", runner.lines());
        assert_eq!(
            trio(&v),
            [
                t("mine", "local", "in effect"),
                t("shared", "project", "in effect"),
                t("p", "project", "in effect"),
                t("fetch", "user", "in effect"),
                t("shared", "user", "overridden by project"),
                t("gh", "user", "in effect"),
            ]
        );
        let r = rows(&v);
        assert_eq!(r[0]["detail"], "node m.js");
        assert_eq!(r[2]["detail"], "sse: https://p/sse");
        assert_eq!(r[3]["detail"], "uvx mcp-server-fetch");
        // the secrets are not shown, and no other key of the file is
        assert_eq!(r[5]["detail"], "http: https://h/mcp?a=b");
        let all = v.to_string();
        for secret in ["tok-9f3k", "Bearer", "sk-ant", "me@example.com", "not-mine"] {
            assert!(!all.contains(secret), "{secret} in {all}");
        }
        assert!(r[0]["from"].as_str().unwrap().ends_with(".claude.json"));
        assert!(r[1]["from"].as_str().unwrap().ends_with(".mcp.json"));
        // no project: the user's servers only
        let v = f.view("mcp", false);
        assert_eq!(trio(&v).len(), 3);
        // a file that is not JSON is said, not guessed at
        put(&f.env.claude_json(), "{nope");
        let v = f.view("mcp", false);
        assert!(trio(&v).is_empty());
        assert!(v["notes"][0].as_str().unwrap().contains("not valid JSON"));
    }

    #[test]
    fn vscode_settings_with_comments_and_trailing_commas_read() {
        let f = fx("vscode");
        put(
            &f.env.vscode_user.join("settings.json"),
            "// my settings\n{\n  \"editor.fontSize\": 14, // not ours\n  \"claudeCode.preferredLocation\": \"panel\",\n  /* a block */\n  \"claudeCode.useCtrlEnterToSend\": true,\n  \"claudeCode.environmentVariables\": [{\"name\": \"ANTHROPIC_API_KEY\", \"value\": \"hush\"}, {\"name\": \"A\", \"value\": \"1\"},],\n  \"chatManager.folder\": \"C:\\\\Tools\\\\chat\",\n  \"files.exclude\": {\"x\": true,},\n}\n",
        );
        let v = f.view("vscode", false);
        assert_eq!(
            trio(&v),
            [
                t("claudeCode.preferredLocation", "user", "in effect"),
                t("claudeCode.useCtrlEnterToSend", "user", "in effect"),
                t("claudeCode.environmentVariables", "user", "in effect"),
                t("chatManager.folder", "user", "in effect"),
            ]
        );
        let r = rows(&v);
        assert_eq!(r[0]["detail"], "panel");
        assert_eq!(r[1]["detail"], "true");
        assert_eq!(r[3]["detail"], r"C:\Tools\chat");
        assert!(r[0]["from"].as_str().unwrap().ends_with("settings.json"));
        // the value of a secret's entry is not shown
        assert!(!v.to_string().contains("hush"), "{v}");
        assert!(r[2]["detail"].as_str().unwrap().contains("\"name\":\"A\""));
        // not JSONC at all: said, no rows
        put(&f.env.vscode_user.join("settings.json"), "{ \"a\": ");
        let v = f.view("vscode", false);
        assert!(trio(&v).is_empty());
        assert!(v["notes"][0].as_str().unwrap().contains("not valid JSON"));
        // no file: nothing, and nothing said
        fs::remove_file(f.env.vscode_user.join("settings.json")).unwrap();
        let v = f.view("vscode", false);
        assert!(trio(&v).is_empty() && v["notes"].as_array().unwrap().is_empty());
    }

    #[test]
    fn skills_from_user_project_and_plugins() {
        let f = fx("skills");
        put(
            &f.env.claude.join("skills").join("zeta").join("SKILL.md"),
            "---\nname: zeta-skill\ndescription: \"Does zeta\"\n---\nbody\n",
        );
        put(
            &f.env.claude.join("skills").join("alpha").join("SKILL.md"),
            "\u{feff}---\nname: alpha\ndescription: >-\n  First line\n  second line\nlicense: x\n---\n",
        );
        // a folder with no SKILL.md, and a skill with no front matter
        fs::create_dir_all(f.env.claude.join("skills").join("empty")).unwrap();
        put(
            &f.env.claude.join("skills").join("plain").join("SKILL.md"),
            "no front matter\n",
        );
        put(
            &f.project
                .join(".claude")
                .join("skills")
                .join("p1")
                .join("SKILL.md"),
            "---\nname: p1\ndescription: a project skill\n---\n",
        );
        let plug = f.env.claude.join("plugins").join("cache").join("pl");
        put(
            &plug.join("skills").join("s").join("SKILL.md"),
            "---\nname: s\ndescription: from a plugin\n---\n",
        );
        let off = f.env.claude.join("plugins").join("cache").join("off");
        put(
            &off.join("skills").join("t").join("SKILL.md"),
            "---\nname: t\ndescription: disabled\n---\n",
        );
        f.user(r#"{"enabledPlugins": {"pl@m": true, "off@m": false}}"#);
        put(
            &f.env.claude.join("plugins").join("installed_plugins.json"),
            &json!({"version": 2, "plugins": {
                "pl@m": [{"scope": "user", "installPath": plug.to_string_lossy()}],
                "off@m": [{"scope": "user", "installPath": off.to_string_lossy()}],
            }})
            .to_string(),
        );
        let v = f.view("skills", true);
        assert_eq!(
            trio(&v),
            [
                t("alpha", "user", "in effect"),
                t("plain", "user", "in effect"),
                t("zeta-skill", "user", "in effect"),
                t("p1", "project", "in effect"),
                t("pl:s", "plugin", "in effect"),
            ]
        );
        let r = rows(&v);
        assert_eq!(r[0]["detail"], "First line second line");
        assert_eq!(r[1]["detail"], "");
        assert_eq!(r[2]["detail"], "Does zeta");
        assert!(r[2]["from"].as_str().unwrap().ends_with("SKILL.md"));
        assert_eq!(r[4]["note"], "plugin pl@m");
        // no project: not the project's skills
        let v = f.view("skills", false);
        assert_eq!(trio(&v).len(), 4);
        // a plugin installed for another project is not this one's
        put(
            &f.env.claude.join("plugins").join("installed_plugins.json"),
            &json!({"version": 2, "plugins": {
                "pl@m": [{"scope": "project", "projectPath": "C:/elsewhere", "installPath": plug.to_string_lossy()}],
            }})
            .to_string(),
        );
        let v = f.view("skills", true);
        assert!(!trio(&v).iter().any(|(_, s, _)| s == "plugin"), "{v}");
    }

    #[test]
    fn files_list_the_claude_md_of_each_scope_and_the_memory() {
        let f = fx("files");
        put(&f.managed.join("CLAUDE.md"), "managed\n");
        put(&f.env.claude.join("CLAUDE.md"), "a\nb\nc");
        put(&f.project.join("CLAUDE.md"), "p\n");
        put(&f.project.join("CLAUDE.local.md"), "l\n");
        let mem = f
            .env
            .claude
            .join("projects")
            .join(keys::project_key(&f.project.to_string_lossy()))
            .join("memory");
        put(&mem.join("MEMORY.md"), "- one\n- two\n");
        put(&mem.join("note.md"), "x\n");
        put(&mem.join("data.json"), "{}");
        let v = f.view("files", true);
        assert_eq!(
            trio(&v),
            [
                t("CLAUDE.md", "managed", "in effect"),
                t("CLAUDE.local.md", "local", "in effect"),
                t("CLAUDE.md", "project", "in effect"),
                t("CLAUDE.md", "user", "in effect"),
                t("MEMORY.md", "memory", "in effect"),
                t("note.md", "memory", "in effect"),
            ]
        );
        let r = rows(&v);
        assert_eq!(r[3]["detail"], "3 lines");
        assert_eq!(r[4]["detail"], "2 lines");
        assert_eq!(r[5]["detail"], "1 line");
        // no project: the managed and the user's
        let v = f.view("files", false);
        assert_eq!(trio(&v).len(), 2);
    }

    #[test]
    fn a_file_that_is_not_json_is_said_and_the_rest_still_shows() {
        let f = fx("broken");
        f.user("{ not json");
        f.shared(r#"{"permissions": {"deny": ["Bash(x)"]}}"#);
        f.local("[1, 2]");
        let v = f.view("permissions", true);
        assert_eq!(trio(&v), [t("Bash(x)", "project", "in effect")]);
        assert_eq!(v["notes"].as_array().unwrap().len(), 2, "{v}");
        // a section that is not one is refused
        let v = f.view("nope", true);
        assert_eq!(v["outcome"], "refused");
        assert!(v["error"].as_str().unwrap().contains("plugins, skills"));
    }

    #[test]
    fn a_hook_command_with_a_key_in_it_is_not_shown() {
        let f = fx("hook-secret");
        f.user(
            r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "curl -H sk-ant-api03-abc123 x"}]}]}}"#,
        );
        let v = f.view("hooks", false);
        assert_eq!(rows(&v)[0]["detail"], secrets::MARK);
    }

    #[test]
    fn a_vscode_key_that_names_a_secret_shows_no_value() {
        let f = fx("vscode-secret-key");
        put(
            &f.env.vscode_user.join("settings.json"),
            r#"{"claudeCode.apiKey": "abcd1234efgh", "chatManager.authToken": "plainvalue", "claudeCode.proxy": {"password": "pw", "host": "h"}, "chatManager.keepSessionSettings": true, "claudeCode.preferredLocation": "panel"}"#,
        );
        let v = f.view("vscode", false);
        let all = v.to_string();
        for hidden in ["abcd1234efgh", "plainvalue", "\"pw\""] {
            assert!(!all.contains(hidden), "{hidden} shown: {v}");
        }
        let r = rows(&v);
        assert_eq!(r.len(), 5);
        assert_eq!(r[0]["detail"], secrets::MARK);
        assert_eq!(r[1]["detail"], secrets::MARK);
        // a switch is no secret whatever its name says; a plain key shows its value
        assert_eq!(r[3]["detail"], "true");
        assert_eq!(r[4]["detail"], "panel");
    }

    #[test]
    fn a_project_that_is_the_home_is_not_listed_twice() {
        let f = fx("project-is-home");
        let home = f.env.home.clone();
        put(
            &f.env.claude.join("skills").join("s").join("SKILL.md"),
            "---\nname: s\ndescription: d\n---\n",
        );
        put(&f.env.claude.join("CLAUDE.md"), "a\n");
        put(&home.join("CLAUDE.md"), "b\n");
        let opts = |section: &str| Opts {
            section: section.into(),
            project: Some(home.clone()),
            managed: f.managed.clone(),
        };
        let view = |section: &str| {
            let mut c = Collect::default();
            run(&f.env, &FakeRunner::new(&[]), &opts(section), &mut c);
            c.outcome().expect("an outcome").clone()
        };
        // the skill is the user's, once; the home's own CLAUDE.md is the
        // project's, ~/.claude/CLAUDE.md the user's, once
        assert_eq!(trio(&view("skills")), [t("s", "user", "in effect")]);
        assert_eq!(
            trio(&view("files")),
            [
                t("CLAUDE.md", "project", "in effect"),
                t("CLAUDE.md", "user", "in effect"),
            ]
        );
    }

    #[test]
    fn a_command_does_not_show_a_secret_that_a_name_labels() {
        let f = fx("command-secret");
        f.user(
            &json!({"hooks": {"Stop": [{"hooks": [
                {"type": "command", "command": "API_KEY=hunter2 python x.py"},
                {"type": "command", "command": "curl -H \"Authorization: Bearer abc789\" https://h/x"},
                {"type": "command", "command": "run --api-key s3cr3t --keep x"},
                {"type": "command", "command": "run --token=t0ken1 --name n"},
                {"type": "command", "command": "python C:\\hooks\\guard.py --mode warn"},
            ]}]}})
            .to_string(),
        );
        let v = f.view("hooks", false);
        let all = v.to_string();
        for hidden in ["hunter2", "abc789", "s3cr3t", "t0ken1"] {
            assert!(!all.contains(hidden), "{hidden} shown: {v}");
        }
        let r = rows(&v);
        assert_eq!(
            r[0]["detail"],
            format!("API_KEY={} python x.py", secrets::MARK)
        );
        assert!(r[1]["detail"].as_str().unwrap().ends_with("https://h/x"));
        assert!(r[2]["detail"].as_str().unwrap().ends_with("--keep x"));
        assert!(r[3]["detail"].as_str().unwrap().ends_with("--name n"));
        // a command that holds no such name is shown as it is
        assert_eq!(r[4]["detail"], "python C:\\hooks\\guard.py --mode warn");
        // an MCP server's args, a header written as one word
        put(
            &f.env.claude_json(),
            &json!({"mcpServers": {"m": {"command": "npx", "args": ["x", "--header", "X-Api-Key: abc456", "API_TOKEN=zz9"]}}})
                .to_string(),
        );
        let v = f.view("mcp", false);
        let all = v.to_string();
        assert!(!all.contains("abc456") && !all.contains("zz9"), "{v}");
        assert!(
            rows(&v)[0]["detail"]
                .as_str()
                .unwrap()
                .contains("npx x --header")
        );
    }

    #[test]
    fn a_user_plugin_hook_or_server_carries_its_switch_and_what_is_off_is_listed() {
        use crate::maint::setup::export::{Mode, Stamp};
        let f = fx("switchable");
        f.user(
            &json!({"enabledPlugins": {"a@m": true, "off@m": false, "p@m": true,
                                       "chatq-ask@chatq-local": true, "gone@m": true},
                    "hooks": {"Stop": [{"hooks": [
                        {"type": "command", "command": "API_KEY=hunter2 run"}]}]}})
            .to_string(),
        );
        let said = |stdout: &str| Ran {
            code: Some(0),
            stdout: stdout.into(),
            ..Ran::default()
        };
        let r = FakeRunner::new(&["claude"])
            .reply("claude", said(r#"{"marketplaces":[]}"#))
            .reply(
                "claude",
                said(
                    r#"[{"id":"a@m","scope":"user","enabled":true},
                        {"id":"off@m","scope":"user","enabled":false},
                        {"id":"p@m","scope":"project","enabled":true},
                        {"id":"chatq-ask@chatq-local","scope":"user","enabled":true}]"#,
                ),
            );
        let v = f.view_with("plugins", false, &r);
        let sw: Vec<(String, Value)> = rows(&v)
            .iter()
            .map(|r| (r["name"].as_str().unwrap().to_string(), r["switch"].clone()))
            .collect();
        assert_eq!(
            sw,
            [
                (
                    "a@m".to_string(),
                    json!({"kind": "plugin", "name": "a@m", "on": true})
                ),
                (
                    "off@m".to_string(),
                    json!({"kind": "plugin", "name": "off@m", "on": false})
                ),
                // a project install, Chat Manager's own and one not installed have none
                ("p@m".to_string(), Value::Null),
                ("chatq-ask@chatq-local".to_string(), Value::Null),
                ("gone@m".to_string(), Value::Null),
            ]
        );

        // hooks: named by a key, no command in the answer; an off one is listed
        put(
            &switches::hooks_off_path(&f.env),
            r#"{"format":1,"hooks":[{"scope":"user","event":"Stop","matcher":"","hook":{"type":"command","command":"echo off"}}]}"#,
        );
        let v = f.view("hooks", false);
        assert!(!v.to_string().contains("hunter2"), "{v}");
        let r = rows(&v);
        assert_eq!(r.len(), 2);
        let key = r[0]["switch"]["name"].as_str().unwrap();
        assert!(key.starts_with("key:") && r[0]["switch"]["on"] == true);
        assert_eq!(
            (r[1]["state"].as_str(), r[1]["scope"].as_str()),
            (Some("off"), Some("user"))
        );
        assert_eq!(
            (r[1]["name"].as_str(), r[1]["detail"].as_str()),
            (Some("Stop"), Some("echo off"))
        );
        assert_eq!(r[1]["switch"]["on"], false);
        // the key is a name a switch takes
        let mut c = Collect::default();
        let stamp = Stamp {
            made: "2026-12-16T10:15:00Z".into(),
            unix: 1_797_000_000,
            machine: "PC".into(),
        };
        let want = switches::Want {
            kind: "hook",
            name: key,
            on: false,
        };
        switches::switch(
            &f.env,
            &FakeRunner::new(&[]),
            &stamp,
            &want,
            Mode::Plan,
            &mut c,
        );
        assert_eq!(c.outcome().unwrap()["outcome"], "plan");

        // servers: the user's carry one, a project's do not, an off one is listed
        // and a name that is live is not listed twice
        put(
            &f.env.claude_json(),
            r#"{"mcpServers": {"live": {"command": "npx"}}}"#,
        );
        put(
            &f.project.join(".mcp.json"),
            r#"{"mcpServers": {"proj": {"url": "https://h"}}}"#,
        );
        put(
            &switches::mcp_off_path(&f.env),
            r#"{"format":1,"servers":{"live":{"scope":"user","json":{"command":"old"}},
                                      "gone":{"scope":"user","json":{"command":"x"}}}}"#,
        );
        let v = f.view("mcp", true);
        let got: Vec<(String, String, Value)> = rows(&v)
            .iter()
            .map(|r| {
                (
                    r["name"].as_str().unwrap().to_string(),
                    r["state"].as_str().unwrap().to_string(),
                    r["switch"]["on"].clone(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("proj".to_string(), "in effect".to_string(), Value::Null),
                ("live".to_string(), "in effect".to_string(), json!(true)),
                ("gone".to_string(), "off".to_string(), json!(false)),
            ]
        );

        // an off-file that is not JSON is said, and the live rows still show
        put(&switches::mcp_off_path(&f.env), "not json");
        let v = f.view("mcp", false);
        assert_eq!(rows(&v).len(), 1);
        assert!(
            v["notes"][0].as_str().unwrap().contains("mcp-off.json"),
            "{v}"
        );
    }

    #[test]
    fn a_file_over_the_cap_is_said_and_not_read() {
        let f = fx("too-big");
        let big = |p: &Path, n: u64| {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::File::create(p).unwrap().set_len(n).unwrap();
        };
        big(&f.env.claude.join("settings.json"), MAX_JSON + 1);
        let v = f.view("permissions", false);
        assert!(trio(&v).is_empty());
        let note = v["notes"][0].as_str().unwrap();
        assert!(note.contains("too large"), "{note}");
        // CLAUDE.md: listed, its lines not counted
        big(&f.env.claude.join("CLAUDE.md"), MAX_LINES + 1);
        let v = f.view("files", false);
        assert_eq!(rows(&v)[0]["detail"], "too large to count");
        // a SKILL.md over the cap: the folder names it, no description
        big(
            &f.env.claude.join("skills").join("huge").join("SKILL.md"),
            MAX_TEXT + 1,
        );
        let v = f.view("skills", false);
        assert_eq!(trio(&v), [t("huge", "user", "in effect")]);
        // VS Code's settings: said
        big(&f.env.vscode_user.join("settings.json"), MAX_JSON + 1);
        let v = f.view("vscode", false);
        assert!(trio(&v).is_empty());
        assert!(v["notes"][0].as_str().unwrap().contains("too large"));
    }

    #[test]
    fn the_view_writes_nothing() {
        let f = fx("writes-nothing");
        f.user(r#"{"enabledPlugins": {"a@m": true}, "permissions": {"allow": ["Bash(ls)"]}}"#);
        f.shared(r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "echo"}]}]}}"#);
        f.managed(r#"{"allowManagedHooksOnly": true}"#);
        put(
            &f.env.claude_json(),
            r#"{"mcpServers": {"a": {"command": "x"}}}"#,
        );
        put(
            &f.env.vscode_user.join("settings.json"),
            "{\"claudeCode.a\": 1,}",
        );
        put(&f.env.claude.join("CLAUDE.md"), "x");
        put(
            &f.env.claude.join("skills").join("s").join("SKILL.md"),
            "---\nname: s\n---\n",
        );
        let all = |dir: &Path| {
            fn walk(d: &Path, out: &mut Vec<(PathBuf, Vec<u8>, std::time::SystemTime)>) {
                for e in fs::read_dir(d).into_iter().flatten().flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(&p, out);
                    } else {
                        let m = fs::metadata(&p).and_then(|m| m.modified()).unwrap();
                        out.push((p.clone(), fs::read(&p).unwrap(), m));
                    }
                }
            }
            let mut v = Vec::new();
            walk(dir, &mut v);
            v.sort_by(|a, b| a.0.cmp(&b.0));
            v
        };
        let base = f.env.home.parent().unwrap().to_path_buf();
        let before = all(&base);
        assert!(before.len() >= 7);
        let runner = FakeRunner::new(&["claude"]);
        for s in SECTIONS {
            for project in [true, false] {
                let v = f.view_with(s, project, &runner);
                assert_eq!(v["outcome"], "view", "{s}: {v}");
            }
        }
        assert_eq!(all(&base), before, "nothing was written, touched or made");
        assert!(!f.env.root.exists(), "no data folder was made");
        // only the two listings were asked of claude, never mcp list or details
        assert!(
            runner
                .lines()
                .iter()
                .all(|l| l == "claude plugin list --json"
                    || l == "claude plugin marketplace list --json"),
            "{:?}",
            runner.lines()
        );
    }

    #[test]
    fn the_projects_are_the_folders_the_chats_name_that_are_still_there() {
        let f = fx("projects");
        let (a, b) = (f.project.join("a"), f.project.join("B"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let chat = |key: &str, cwd: &Path| {
            let line = format!(
                "{{\"type\":\"user\",\"cwd\":{}}}\n",
                json!(cwd.to_string_lossy())
            );
            put(
                &f.env.claude.join("projects").join(key).join("s.jsonl"),
                &line,
            );
        };
        chat("k-a", &a);
        chat("k-b", &b);
        // the same folder under another key, a folder that is gone, and a
        // project of transcripts that name none
        chat("k-a2", &a);
        chat("k-gone", &f.project.join("gone"));
        put(
            &f.env.claude.join("projects").join("k-none").join("s.jsonl"),
            "{\"type\":\"summary\"}\n",
        );
        let mut c = Collect::default();
        projects(&f.env, &mut c);
        let o = c.outcome().expect("an outcome");
        assert_eq!(o["outcome"], "projects");
        assert_eq!(
            o["list"],
            json!([a.to_string_lossy(), b.to_string_lossy()]),
            "sorted without regard to case, once each, only those that exist"
        );
        // no projects folder: an empty list, not a refusal
        let none = fx("projects-none");
        let mut c = Collect::default();
        projects(&none.env, &mut c);
        assert_eq!(c.outcome().unwrap()["list"], json!([]));
    }
}
