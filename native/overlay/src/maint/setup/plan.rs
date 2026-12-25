// Import's plan (docs/maintenance-spec.md 5.2.1, step 2.4): what the source
// holds, where each file would go, which project keys move and which folders
// are missing, whether the old home is rewritten, and every command the
// installs would run. Built without writing anything, so `Mode::Plan` answers
// it and `Mode::Run` builds it again and acts on it only if its id is the
// one the user was shown.
//
// The source is a folder (an extracted export, which is what `Import.cmd`
// hands over) or the zip itself, read alike: [Source]. A zip is read through
// once here for its CRCs (spec 5.1.3), so a damaged one is refused before
// anything is written.
//
// Step 2.5 adds to it: the blockers (VS Code and `claude` running), a
// transcript kept for being longer, the maps of the old home's projects (D15),
// the tools of `winget.json`, plugins and MCP servers (each only when not here
// already), the hooks the settings bring, Chat Manager's settings, the privacy
// items the zip ticks (listed; Import writes the ones that do not stand) and
// the per-group picks.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};

use chatq_core::setupchoices;

use super::backups::{State, iso};
use super::export::{SKIP_DIRS, unix_of};
use super::{cmconfig, keys, merge, plugins, privacy, switches};
use crate::maint::env::{Env, Procs, blockers};
use crate::maint::run::{Cmd, Runner};
use crate::maint::zip::{Limits, Reader};

/// The most a list file or the manifest may be, read into memory.
const SMALL: u64 = 16 * 1024 * 1024;

// ---- the source ------------------------------------------------------------

/// A file of the source, below its top folder.
#[derive(Clone, Debug)]
pub struct SrcFile {
    pub rel: String,
    pub size: u64,
    pub unix: Option<i64>,
    /// the file's path when the source is a folder; the entry's number in the
    /// zip when it is one
    at: At,
}

#[derive(Clone, Debug)]
enum At {
    Path(PathBuf),
    Entry(usize),
}

pub struct Source {
    /// the zip or folder as given
    pub label: String,
    pub is_zip: bool,
    pub files: Vec<SrcFile>,
    reader: Option<Reader>,
}

fn walk(dir: &Path, rel: &str, out: &mut Vec<SrcFile>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut kids: Vec<_> = rd.filter_map(Result::ok).collect();
    kids.sort_by_key(|e| e.file_name());
    for e in kids {
        let name = e.file_name().to_string_lossy().into_owned();
        let child = if rel.is_empty() {
            name
        } else {
            format!("{rel}/{name}")
        };
        let Ok(meta) = fs::symlink_metadata(e.path()) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk(&e.path(), &child, out);
        } else {
            out.push(SrcFile {
                rel: child,
                size: meta.len(),
                unix: unix_of(&meta),
                at: At::Path(e.path()),
            });
        }
    }
}

impl Source {
    /// A folder or a `.zip`. Err is the words for the user: not there, not a
    /// zip, a zip spec 5.1.3 refuses, a damaged one.
    pub fn open(path: &Path) -> Result<Source, String> {
        let meta = fs::metadata(path)
            .map_err(|_| format!("The setup was not found: {}", path.display()))?;
        let label = path.to_string_lossy().into_owned();
        if meta.is_dir() {
            let mut files = Vec::new();
            walk(path, "", &mut files);
            return Ok(Source {
                label,
                is_zip: false,
                files,
                reader: None,
            });
        }
        let mut reader = Reader::open(path, &Limits::new(None)).map_err(|e| e.to_string())?;
        reader.verify().map_err(|e| e.to_string())?;
        let prefix = format!("{}/", reader.top());
        let files = reader
            .entries()
            .iter()
            .enumerate()
            .filter(|(_, e)| !e.dir)
            .filter_map(|(i, e)| {
                Some(SrcFile {
                    rel: e.name.strip_prefix(&prefix)?.to_string(),
                    size: e.size,
                    unix: e.unix,
                    at: At::Entry(i),
                })
            })
            .collect();
        Ok(Source {
            label,
            is_zip: true,
            files,
            reader: Some(reader),
        })
    }

    /// The number of the file `rel`, in [Source::files].
    pub fn find(&self, rel: &str) -> Option<usize> {
        self.files.iter().position(|f| f.rel == rel)
    }

    /// A small file in memory.
    pub fn read(&mut self, i: usize) -> io::Result<Vec<u8>> {
        let f = self.files[i].clone();
        if f.size > SMALL {
            return Err(io::Error::other(format!("{} is over {SMALL} bytes", f.rel)));
        }
        match (&f.at, self.reader.as_mut()) {
            (At::Path(p), _) => fs::read(p),
            (At::Entry(n), Some(r)) => r
                .read_bytes(*n, SMALL)
                .map_err(|e| io::Error::other(e.to_string())),
            (At::Entry(_), None) => Err(io::Error::other("the zip is closed")),
        }
    }

    /// File `i` written to `dst`: a folder's file copied, a zip's inflated
    /// into `<dst>.part` and renamed over it when it is whole.
    pub fn copy_to(&mut self, i: usize, dst: &Path) -> io::Result<()> {
        let f = self.files[i].clone();
        match (&f.at, self.reader.as_mut()) {
            (At::Path(p), _) => fs::copy(p, dst).map(|_| ()),
            (At::Entry(n), Some(r)) => {
                let mut part = dst.as_os_str().to_owned();
                part.push(".part");
                let part = PathBuf::from(part);
                let done = File::create(&part)
                    .and_then(|mut out| {
                        r.read_to(*n, &mut out)
                            .map_err(|e| io::Error::other(e.to_string()))?;
                        out.flush()
                    })
                    .and_then(|()| fs::rename(&part, dst));
                if done.is_err() {
                    let _ = fs::remove_file(&part);
                }
                done
            }
            (At::Entry(_), None) => Err(io::Error::other("the zip is closed")),
        }
    }
}

// ---- the plan --------------------------------------------------------------

/// What kind of file of a project a row is: a transcript follows the
/// history's rule (spec 5.2.3 step 4), the files beside it (its leftover
/// folder) are only added where absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Plain,
    Transcript,
    Leftover,
}

/// One file to write.
#[derive(Clone, Debug)]
pub struct Row {
    pub rel: String,
    pub target: PathBuf,
    /// the pick row it belongs to: `claude/<item>`, `claude/projects/<key>`,
    /// `vscode/<item>` or `home/<file>`
    pub group: String,
    pub size: u64,
    pub unix: Option<i64>,
    /// its number in [Source::files]
    pub src: usize,
    /// what is at the target now
    pub here: Option<State>,
    pub part: Part,
    /// its group is ticked
    pub pick: bool,
    /// the home path forms found in its text, 0 when it is none
    pub rewrite: usize,
}

impl Row {
    /// `new`, `replace`, `merge` for a MEMORY.md that exists here, or `kept`
    /// for a transcript Claude's copy of which is as long or longer, and a
    /// file beside a transcript that is here already.
    pub fn action(&self) -> &'static str {
        match (&self.here, self.target.file_name().and_then(|n| n.to_str())) {
            (None, _) => "new",
            (Some(h), _) if self.part == Part::Transcript && h.bytes >= self.size => "kept",
            (Some(_), _) if self.part == Part::Leftover => "kept",
            (Some(_), Some("MEMORY.md")) => "merge",
            (Some(_), _) => "replace",
        }
    }
}

/// What the plan says above the tools (spec 5.5).
pub const INSTALLERS_ASK: &str = "Some installers ask Windows for permission themselves.";

/// One command an import would run.
#[derive(Clone, Debug)]
pub struct Install {
    /// `w:<id>`, `e:<id>`, `n:<name>`, `ma:<marketplace>`, `pl:<id>` or `m:<name>`
    pub id: String,
    /// `winget`, `extension`, `npm`, `marketplace`, `plugin` or `mcp`
    pub kind: &'static str,
    pub what: String,
    pub cmd: Cmd,
    /// what a person reads of it when it is not its command line: an MCP
    /// server's `command` and `args`
    pub shown: Option<String>,
    pub url: Option<String>,
    /// `unchecked` (winget does its own "already installed"), or `missing`
    pub state: &'static str,
    pub pick: bool,
    /// a plugin that was disabled where it came from
    pub disable_after: bool,
    /// why it will not be done, when it will not
    pub skip: Option<String>,
}

impl Install {
    fn new(id: String, kind: &'static str, what: String, cmd: Cmd) -> Install {
        Install {
            id,
            kind,
            what,
            cmd,
            shown: None,
            url: None,
            state: "unchecked",
            pick: true,
            disable_after: false,
            skip: None,
        }
    }
}

/// What a plan is built over besides the source: the program runner and the
/// process table, the `--map`s, the ticks, and how the root was found.
pub struct Ctx<'a> {
    pub runner: &'a dyn Runner,
    pub procs: &'a dyn Procs,
    pub maps: &'a [(String, String)],
    /// the ids ticked; None: every row the plan marks `pick:true`
    pub pick: Option<&'a [String]>,
    pub root_by: &'a str,
}

/// Chat Manager's settings in the plan (spec 5.2.1 `chatManager`).
pub struct ChatManager {
    pub installed: bool,
    pub keys: Vec<(cmconfig::Key, bool)>,
    /// the zip's `chat-manager/choices.json`, when it has one
    pub choices: Option<setupchoices::Choices>,
    /// the zip's `chat-manager/hooks-off.json` and `mcp-off.json` as documents
    /// (home rewritten), and what each adds to this PC's (spec 12.7)
    pub hooks_off: Option<Value>,
    pub mcp_off: Option<Value>,
    pub new_hooks: Vec<String>,
    pub new_mcp: Vec<String>,
}

pub struct Plan {
    pub source: String,
    pub sha256: Option<String>,
    pub format: u64,
    pub old_home: String,
    pub home: String,
    pub root: String,
    pub root_by: String,
    pub blockers: Vec<(&'static str, Vec<u32>)>,
    pub rows: Vec<Row>,
    /// project key, the key it moves to, and what moved it (`--map`, `home`)
    pub moved: Vec<(String, String, &'static str)>,
    /// project key and the folder its memory names, which is not here
    pub missing: Vec<(String, String)>,
    /// the row of Claude's settings.json, when the home differs and it is written
    pub settings: Option<usize>,
    pub installs: Vec<Install>,
    /// event, matcher and command of each hook the zip's settings bring
    pub hooks: Vec<Value>,
    pub chat_manager: ChatManager,
    /// the privacy items the zip's choices tick: the catalog's, by id
    pub privacy: Vec<(&'static privacy::Item, bool)>,
    pub todo: Vec<String>,
    pub id: String,
}

/// Where a file of the source goes: its target, its pick row, its place in
/// the write order and the part of a project it is; None for a file Import
/// does not take (the manifest, the lists, the script and its `.cmd`) or one
/// in a pruned folder. `key_of` says which key a project's folder is.
fn place_with(
    env: &Env,
    key_of: &dyn Fn(&str) -> String,
    rel: &str,
) -> Option<(PathBuf, String, u8, Part)> {
    let parts: Vec<&str> = rel.split('/').collect();
    let mut part = Part::Plain;
    let (root, target, group, order) = match *parts.first()? {
        "claude" if parts.get(1) == Some(&"projects") && parts.len() >= 3 => {
            let moved = key_of(parts[2]);
            let mut t = env.claude.join("projects").join(moved);
            t.extend(&parts[3..]);
            if parts.len() == 4 && parts[3].ends_with(".jsonl") {
                part = Part::Transcript;
            } else if parts.len() > 4 && parts[3] != "memory" {
                part = Part::Leftover;
            }
            (3, t, format!("claude/projects/{}", parts[2]), 1)
        }
        "claude" if parts.len() >= 2 && parts[1] != "projects" => {
            let mut t = env.claude.clone();
            t.extend(&parts[1..]);
            (2, t, format!("claude/{}", parts[1]), 0)
        }
        "vscode" if parts.len() >= 2 => {
            let mut t = env.vscode_user.clone();
            t.extend(&parts[1..]);
            (1, t, format!("vscode/{}", parts[1]), 2)
        }
        "home" if parts.len() >= 2 => {
            let mut t = env.home.clone();
            t.extend(&parts[1..]);
            (1, t, rel.to_string(), 3)
        }
        _ => return None,
    };
    // the script's walk prunes these below the folder it was given, at any depth
    let dirs = parts.get(root..parts.len() - 1).unwrap_or(&[]);
    if dirs.iter().any(|d| SKIP_DIRS.contains(d)) {
        return None;
    }
    // the script's own leftovers are never imported (D5)
    if rel.to_ascii_lowercase().ends_with(".pre-restore") {
        return None;
    }
    Some((target, group, order, part))
}

/// [place_with] over `maps` alone.
#[cfg(test)]
fn place(env: &Env, maps: &[(String, String)], rel: &str) -> Option<(PathBuf, String, u8)> {
    place_with(env, &|k| keys::map_key(k, maps), rel).map(|(t, g, o, _)| (t, g, o))
}

/// The ids in a list file, as the script's `read().split()`.
fn list_of(src: &mut Source, rel: &str) -> Option<Vec<String>> {
    let i = src.find(rel)?;
    let bytes = src.read(i).ok()?;
    Some(
        String::from_utf8_lossy(&bytes)
            .split_whitespace()
            .map(str::to_string)
            .collect(),
    )
}

/// A small JSON file of the source.
fn json_of(src: &mut Source, rel: &str) -> Option<Value> {
    let i = src.find(rel)?;
    let bytes = src.read(i).ok()?;
    serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)).ok()
}

/// The names of this PC's `~/.claude.json` `mcpServers`; Err when the file
/// is there and is not JSON (spec 5.2.2).
fn mcp_here(env: &Env) -> Result<BTreeSet<String>, String> {
    let path = env.claude_json();
    let Ok(bytes) = fs::read(&path) else {
        return Ok(BTreeSet::new());
    };
    let v: Value = serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes))
        .map_err(|_| {
            format!(
                "{} is not valid JSON, so MCP servers cannot be added to it. Repair it, then import again.",
                path.display()
            )
        })?;
    Ok(v.get("mcpServers")
        .and_then(Value::as_object)
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default())
}

fn winget_install(id: &str, source: &str, args: &[String]) -> Install {
    let mut words: Vec<&str> = vec![
        "install",
        "-e",
        "--id",
        id,
        "--silent",
        "--accept-package-agreements",
        "--accept-source-agreements",
        "--disable-interactivity",
    ];
    if source != "winget" {
        words.extend(["--source", source]);
    }
    words.extend(args.iter().map(String::as_str));
    Install::new(
        format!("w:{id}"),
        "winget",
        id.to_string(),
        Cmd::new("winget", &words).timeout(Duration::from_secs(30 * 60)),
    )
}

/// The tools of `winget.json` (spec 5.1.1): `Sources[].Packages[]`, each
/// `PackageIdentifier` with the `Args` this tool adds, the source named by
/// `SourceDetails.Name`.
fn tools_of(src: &mut Source) -> Vec<Install> {
    let Some(v) = json_of(src, "winget.json") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for s in v
        .get("Sources")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let source = s
            .pointer("/SourceDetails/Name")
            .and_then(Value::as_str)
            .unwrap_or("winget");
        for p in s
            .get("Packages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(id) = p.get("PackageIdentifier").and_then(Value::as_str) else {
                continue;
            };
            let args: Vec<String> = p
                .get("Args")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default();
            out.push(winget_install(id, source, &args));
        }
    }
    out
}

/// The ids of this PC's `extensions.json`, lower-cased.
fn extensions_here(env: &Env) -> BTreeSet<String> {
    let Ok(bytes) = fs::read(env.extensions.join("extensions.json")) else {
        return BTreeSet::new();
    };
    let Ok(v) =
        serde_json::from_slice::<Value>(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes))
    else {
        return BTreeSet::new();
    };
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e.pointer("/identifier/id").and_then(Value::as_str))
        .map(str::to_lowercase)
        .collect()
}

/// The names of the global npm packages this PC has; empty when npm does
/// not answer.
fn npm_here(runner: &dyn Runner) -> BTreeSet<String> {
    if runner.find("npm").is_none() {
        return BTreeSet::new();
    }
    let ran = runner.run(
        &Cmd::new("npm", &["ls", "-g", "--depth=0", "--json"]).timeout(Duration::from_secs(60)),
    );
    let Ok(r) = ran else { return BTreeSet::new() };
    serde_json::from_str::<Value>(&r.stdout)
        .ok()
        .and_then(|v| {
            v.get("dependencies")
                .and_then(Value::as_object)
                .map(|d| d.keys().cloned().collect())
        })
        .unwrap_or_default()
}

fn missing_install(id: String, kind: &'static str, what: &str, cmd: Cmd) -> Install {
    let mut i = Install::new(id, kind, what.to_string(), cmd);
    i.state = "missing";
    i
}

fn installs_of(env: &Env, runner: &dyn Runner, src: &mut Source) -> Result<Vec<Install>, String> {
    let mut out = tools_of(src);
    let here = extensions_here(env);
    for ext in list_of(src, "vscode-extensions.txt").unwrap_or_default() {
        if here.contains(&ext.to_lowercase()) {
            continue;
        }
        let cmd =
            Cmd::new("code", &["--install-extension", &ext]).timeout(Duration::from_secs(300));
        out.push(missing_install(format!("e:{ext}"), "extension", &ext, cmd));
    }
    let wanted = list_of(src, "npm-globals.txt").unwrap_or_default();
    let have = if wanted.is_empty() {
        BTreeSet::new()
    } else {
        npm_here(runner)
    };
    for pkg in wanted {
        if have.contains(&pkg) {
            continue;
        }
        let cmd = Cmd::new("npm", &["install", "-g", &pkg]).timeout(Duration::from_secs(600));
        out.push(missing_install(format!("n:{pkg}"), "npm", &pkg, cmd));
    }

    // Claude's plugins and marketplaces, against what `claude` lists
    if let Some(v) = json_of(src, "claude-plugins.json") {
        let (have_m, have_p) = plugins::installed(runner);
        let have_m: BTreeSet<String> = have_m
            .iter()
            .flatten()
            .filter_map(|m| m.get("name").and_then(Value::as_str).map(String::from))
            .collect();
        let have_p: BTreeSet<String> = have_p
            .iter()
            .flatten()
            .filter_map(|p| plugins::plugin_id(p).map(String::from))
            .collect();
        for m in v
            .get("marketplaces")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(name) = m.get("name").and_then(Value::as_str) else {
                continue;
            };
            if have_m.contains(name) {
                continue;
            }
            match plugins::marketplace_arg(m) {
                plugins::Arg::Add(arg) => {
                    let cmd = Cmd::new("claude", &["plugin", "marketplace", "add", &arg, "--json"])
                        .timeout(Duration::from_secs(120));
                    out.push(missing_install(
                        format!("ma:{name}"),
                        "marketplace",
                        name,
                        cmd,
                    ));
                }
                plugins::Arg::Never => {}
                plugins::Arg::Unknown => {
                    let cmd = Cmd::new("claude", &["plugin", "marketplace", "add", name]);
                    let mut i = missing_install(format!("ma:{name}"), "marketplace", name, cmd);
                    i.skip = Some("a marketplace source this version cannot add".into());
                    out.push(i);
                }
            }
        }
        for p in v
            .get("plugins")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(id) = plugins::plugin_id(p) else {
                continue;
            };
            if have_p.contains(id) {
                continue;
            }
            let cmd = Cmd::new(
                "claude",
                &["plugin", "install", id, "--scope", "user", "--json"],
            )
            .timeout(Duration::from_secs(300));
            let mut i = missing_install(format!("pl:{id}"), "plugin", id, cmd);
            i.disable_after = p.get("enabled").and_then(Value::as_bool) == Some(false);
            out.push(i);
        }
    }

    // MCP servers, against `~/.claude.json`
    if let Some(v) = json_of(src, "claude-mcp.json") {
        let servers = v.get("mcpServers").and_then(Value::as_object);
        if servers.is_some_and(|s| !s.is_empty()) {
            let have = mcp_here(env)?;
            for (name, s) in servers.into_iter().flatten() {
                if have.contains(name) {
                    continue;
                }
                let cmd = Cmd::new("claude", &["mcp", "add-json", name, "-", "--scope", "user"])
                    .stdin(&s.to_string())
                    .timeout(Duration::from_secs(120));
                let mut i = missing_install(format!("m:{name}"), "mcp", name, cmd);
                i.shown = plugins::server_command(s);
                i.url = s.get("url").and_then(Value::as_str).map(String::from);
                out.push(i);
            }
        }
    }
    Ok(out)
}

/// The hooks the zip's Claude `settings.json` brings: event, matcher and
/// command of each.
fn hooks_of(src: &mut Source) -> Vec<Value> {
    let Some(v) = json_of(src, "claude/settings.json") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (event, groups) in v
        .get("hooks")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        for g in groups.as_array().into_iter().flatten() {
            let matcher = g.get("matcher").and_then(Value::as_str).unwrap_or("");
            for h in g
                .get("hooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(c) = h.get("command").and_then(Value::as_str) {
                    out.push(json!({"event": event, "matcher": matcher, "command": c}));
                }
            }
        }
    }
    out
}

/// The lines the script ends with, as the spec keeps them for every user
/// (5.2.3 step 12).
fn todo() -> Vec<String> {
    vec![
        "Logins stay behind: sign in again to Claude Code (`claude`, then /login), Codex, `gh auth login`, `tailscale login`, and copy your SSH keys by hand.".into(),
        "Don't sign in to VS Code Settings Sync: it would sync over what was just imported.".into(),
        "Account-side privacy stays with each account: claude.ai data privacy, ChatGPT data controls and Codex \"Include environments\", Antigravity \"Enable Telemetry\".".into(),
    ]
}

/// What follows `old_home` in `p` when `p` is under it (case-blind, at a
/// folder boundary, `/` and `\` alike).
pub fn under_old_home<'a>(p: &'a str, old_home: &str) -> Option<&'a str> {
    let n = |s: &str| s.replace('/', "\\").to_lowercase();
    let old = n(old_home);
    let old = old.trim_end_matches('\\');
    let np = n(p);
    if np.len() != p.len() || !np.starts_with(old) {
        return None;
    }
    let rest = p.get(old.len()..)?;
    (rest.is_empty() || rest.starts_with(['\\', '/'])).then_some(rest)
}

/// The text of a file Import rewrites the home path in (spec 5.2.6): valid
/// UTF-8, no NUL, at most 4 MB.
pub fn rewritable(bytes: &[u8]) -> Option<&str> {
    if bytes.len() > 4 * 1024 * 1024 || bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// The plan for `src` over `env` (spec 5.2.1). Err is a refusal in words: no
/// manifest, one that is not JSON, one made by a newer Chat Manager, a
/// `~/.claude.json` that is not JSON.
pub fn build(env: &Env, src: &mut Source, ctx: &Ctx) -> Result<Plan, String> {
    let maps = ctx.maps;
    let Some(mi) = src.find("manifest.json") else {
        return Err("The setup has no manifest.json; it is not a Chat Manager export.".into());
    };
    let bytes = src
        .read(mi)
        .map_err(|e| format!("manifest.json could not be read: {e}"))?;
    let manifest: Value =
        serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes))
            .map_err(|_| "manifest.json is not valid JSON.".to_string())?;
    // a manifest with no format is the script's (spec 5.2.5)
    let format = manifest.get("format").and_then(Value::as_u64).unwrap_or(0);
    if format > 1 {
        return Err(format!(
            "This setup was made by a newer Chat Manager (format {format}); update Chat Manager to import it."
        ));
    }
    let old_home = manifest
        .get("home")
        .and_then(Value::as_str)
        .ok_or("manifest.json has no home.")?
        .to_string();
    let home = env.home.to_string_lossy().into_owned();
    let same = merge::same_home(&old_home, &home);

    // the project keys: the user's maps first, then (D15) a project under the
    // old home whose place under this home is a folder here
    let mut keys_seen = BTreeSet::new();
    for f in &src.files {
        let parts: Vec<&str> = f.rel.split('/').collect();
        if parts.len() >= 3 && parts[0] == "claude" && parts[1] == "projects" {
            keys_seen.insert(parts[2].to_string());
        }
    }
    let paths = manifest.get("projects").and_then(Value::as_object);
    let mut moved = Vec::new();
    let mut missing = Vec::new();
    let mut keymap: BTreeMap<String, String> = BTreeMap::new();
    for key in keys_seen {
        let path = paths
            .and_then(|m| m.get(&key))
            .and_then(Value::as_str)
            .filter(|p| !p.is_empty());
        let new_key = keys::map_key(&key, maps);
        if new_key != key {
            keymap.insert(key.clone(), new_key.clone());
            moved.push((key, new_key, "--map"));
            continue;
        }
        if !same && let Some(rest) = path.and_then(|p| under_old_home(p, &old_home)) {
            let here = format!("{}{}", home.trim_end_matches(['\\', '/']), rest);
            if Path::new(&here).is_dir() {
                let nk = keys::project_key(&here);
                if nk != key {
                    keymap.insert(key.clone(), nk.clone());
                    moved.push((key, nk, "home"));
                    continue;
                }
                continue;
            }
        }
        if let Some(p) = path
            && !Path::new(p).is_dir()
        {
            missing.push((key, p.to_string()));
        }
    }
    let key_of = |k: &str| keymap.get(k).cloned().unwrap_or_else(|| k.to_string());

    let pick = ctx.pick.map(<[String]>::to_vec);
    let picked = |id: &str, default: bool| match &pick {
        Some(l) => l.iter().any(|x| x == id),
        None => default,
    };

    let mut rows = Vec::new();
    let mut order = Vec::new();
    for (i, f) in src.files.clone().iter().enumerate() {
        if let Some((target, group, o, part)) = place_with(env, &key_of, &f.rel) {
            order.push(o);
            let rewrite = if same || part != Part::Plain {
                0
            } else {
                src.read(i)
                    .ok()
                    .as_deref()
                    .and_then(rewritable)
                    .map_or(0, |t| merge::rewrite_home(t, &old_home, &home).1)
            };
            rows.push(Row {
                rel: f.rel.clone(),
                here: State::of(&target),
                target,
                pick: picked(&group, true),
                group,
                size: f.size,
                unix: f.unix,
                src: i,
                part,
                rewrite,
            });
        }
    }
    let mut keyed: Vec<(u8, Row)> = order.into_iter().zip(rows).collect();
    keyed.sort_by(|a, b| (a.0, &a.1.rel).cmp(&(b.0, &b.1.rel)));
    let rows: Vec<Row> = keyed.into_iter().map(|(_, r)| r).collect();

    let settings_path = env.claude.join("settings.json");
    let settings = if same {
        None
    } else {
        rows.iter().position(|r| r.target == settings_path)
    };

    let mut installs = installs_of(env, ctx.runner, src)?;
    for i in &mut installs {
        i.pick = picked(&i.id, true);
    }
    let sha256 = if src.is_zip {
        chatq_core::fsx::sha256_file(Path::new(&src.label)).ok()
    } else {
        None
    };

    // Chat Manager's own settings, when it is installed here
    let installed = env.paths().loader().is_file();
    let choices = src
        .find("chat-manager/choices.json")
        .and_then(|i| src.read(i).ok())
        .map(|b| setupchoices::Choices::from_export(&b));
    let mut keys_plan = Vec::new();
    if installed && let Some(zip_cfg) = json_of(src, "chat-manager/config.json") {
        let here_cfg = fs::read(env.paths().config())
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .unwrap_or_else(|| json!({}));
        for k in cmconfig::diff(&here_cfg, &zip_cfg) {
            let on = picked(&format!("c:{}", k.key), k.pick());
            keys_plan.push((k, on));
        }
    }
    // the hooks and servers the zip switched off, merged in by entry when Chat
    // Manager is installed here; a file that is not valid is a line to do by hand
    let mut off_todo = Vec::new();
    let mut off_of = |name: &str, key: &str| -> (Option<Value>, Vec<String>) {
        if !installed {
            return (None, Vec::new());
        }
        let Some(i) = src.find(name) else {
            return (None, Vec::new());
        };
        let theirs = src.read(i).map_err(|e| e.to_string()).and_then(|b| {
            let homes = (!same).then_some((old_home.as_str(), home.as_str()));
            switches::from_zip(&b, key, homes)
        });
        let path = if key == "hooks" {
            switches::hooks_off_path(env)
        } else {
            switches::mcp_off_path(env)
        };
        match (theirs, switches::read_off(&path, key)) {
            (Ok(t), Ok(mine)) => {
                let (_, added) = switches::merge_off(&mine.doc, &t, key);
                (Some(t), added)
            }
            (Err(why), _) => {
                off_todo.push(format!("{name} {why}, so it was not merged."));
                (None, Vec::new())
            }
            (_, Err(why)) => {
                off_todo.push(format!("{why}; {name} was not merged."));
                (None, Vec::new())
            }
        }
    };
    let (hooks_off, new_hooks) = off_of("chat-manager/hooks-off.json", "hooks");
    let (mcp_off, new_mcp) = off_of("chat-manager/mcp-off.json", "servers");
    let privacy_items: Vec<_> = choices
        .iter()
        .flat_map(|c| c.privacy.iter())
        .filter_map(|id| privacy::find(id))
        .map(|item| (item, picked(&format!("p:{}", item.id), true)))
        .collect();

    // what is left for the user (spec 5.2.3 step 12)
    let mut todo = todo();
    for s in manifest
        .get("stripped")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let what = s.get("what").and_then(Value::as_str).unwrap_or("");
        let path = s.get("path").and_then(Value::as_str).unwrap_or("");
        if !what.is_empty() && !plugins::is_own_entry(what) {
            todo.push(format!(
                "Set {what} in {path} again: it was taken out of the export."
            ));
        }
    }
    for line in choices
        .iter()
        .flat_map(|c| c.notes.lines())
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        todo.push(format!("Install by hand: {line}"));
    }
    todo.extend(off_todo);
    if !installed {
        todo.push(
            "Import again from Maintenance once Chat Manager is installed, for its settings."
                .into(),
        );
    }

    let mut plan = Plan {
        source: src.label.clone(),
        sha256,
        format,
        old_home,
        home,
        root: env.root.to_string_lossy().into_owned(),
        root_by: ctx.root_by.to_string(),
        blockers: blockers(ctx.procs),
        rows,
        moved,
        missing,
        settings,
        installs,
        hooks: hooks_of(src),
        chat_manager: ChatManager {
            installed,
            keys: keys_plan,
            choices,
            hooks_off,
            mcp_off,
            new_hooks,
            new_mcp,
        },
        privacy: privacy_items,
        todo,
        id: String::new(),
    };
    plan.id = plan.make_id(maps);
    Ok(plan)
}

impl Plan {
    /// The first 16 hex of SHA-256 over what the plan holds: the source, each
    /// file's target, action and sizes (the source's and what is there now),
    /// the maps, the installs and the picks.
    fn make_id(&self, maps: &[(String, String)]) -> String {
        let rows: Vec<Value> = self
            .rows
            .iter()
            .map(|r| {
                json!([
                    r.target.to_string_lossy(),
                    r.action(),
                    r.size,
                    r.unix,
                    r.here.map(|h| h.json()),
                    r.pick,
                ])
            })
            .collect();
        let mut canonical = json!({
            "source": self.source,
            "oldHome": self.old_home,
            "home": self.home,
            "rows": rows,
            "maps": maps,
            "moved": self.moved,
            "installs": self.installs.iter().map(|i| json!([i.id, i.pick])).collect::<Vec<_>>(),
            "keys": self.chat_manager.keys.iter().map(|(k, on)| json!([k.key, on])).collect::<Vec<_>>(),
            "privacy": self.privacy.iter().map(|(i, on)| json!([i.id, on])).collect::<Vec<_>>(),
        });
        // the entries the off-files add (only when there are some, so a plan of
        // a zip without them keeps its id)
        let cm = &self.chat_manager;
        if !cm.new_hooks.is_empty() || !cm.new_mcp.is_empty() {
            canonical["off"] = json!([cm.new_hooks, cm.new_mcp]);
        }
        let mut id = chatq_core::fsx::sha256_hex(canonical.to_string().as_bytes());
        id.truncate(16);
        id
    }

    /// What the script prints of the plan's facts, a line each, in the order
    /// it prints them (the vector's `said`): the projects moved, the folders
    /// not here with the hint for `--map`, and the home rewritten.
    pub fn said(&self, rewrote: bool) -> Vec<String> {
        let mut said: Vec<String> = self
            .moved
            .iter()
            .map(|(a, b, _)| format!("Moved project {a} -> {b}"))
            .collect();
        if !self.missing.is_empty() {
            said.push("Memory kept under paths not on this PC, so it won't load:".into());
            said.extend(self.missing.iter().map(|(_, p)| format!("  {p}")));
            said.push("If those repos live elsewhere here, rerun with --map=OLD=NEW, e.g. --map=D:/Workspace=C:/_Workspace".into());
        }
        if rewrote {
            said.push(format!(
                "Rewrote {} -> {} in settings.json",
                self.old_home, self.home
            ));
        }
        said
    }

    /// Bytes the backup folder will hold: the files this import replaces.
    pub fn backup_bytes(&self) -> u64 {
        self.rows
            .iter()
            .filter(|r| r.pick && r.action() != "kept")
            .filter_map(|r| r.here.map(|h| h.bytes))
            .sum()
    }

    pub fn json(&self) -> Value {
        let files: Vec<Value> = self
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mut row = json!({
                    "id": format!("f{}", i + 1),
                    "target": r.target.to_string_lossy(),
                    "action": r.action(),
                    "group": r.group,
                    "pick": r.pick,
                    "bytes": r.size,
                    "zip": {"bytes": r.size, "modified": r.unix.map(iso)},
                });
                if let Some(h) = r.here {
                    row["here"] = h.json();
                }
                row
            })
            .collect();
        let mut groups: Vec<(String, bool)> = Vec::new();
        for r in &self.rows {
            if !groups.iter().any(|g| g.0 == r.group) {
                groups.push((r.group.clone(), r.pick));
            }
        }
        let mut head = json!({
            "outcome": "plan",
            "op": "import",
            "planId": self.id,
            "source": self.source,
            "format": self.format,
            "oldHome": self.old_home,
            "home": self.home,
            "root": self.root,
            "blockers": self
                .blockers
                .iter()
                .map(|(what, pids)| json!({"what": what, "pids": pids}))
                .collect::<Vec<_>>(),
            "groups": groups
                .iter()
                .map(|(id, pick)| json!({"id": id, "pick": pick}))
                .collect::<Vec<_>>(),
            "files": files,
            "maps": self
                .moved
                .iter()
                .map(|(k, to, by)| json!({"key": k, "to": to, "by": by}))
                .collect::<Vec<_>>(),
            "missing": self
                .missing
                .iter()
                .map(|(k, p)| json!({"key": k, "path": p}))
                .collect::<Vec<_>>(),
            "rewrite": self
                .rows
                .iter()
                .filter(|r| r.pick && r.rewrite > 0)
                .map(|r| json!({"target": r.target.to_string_lossy(), "forms": 4, "count": r.rewrite}))
                .collect::<Vec<_>>(),
            "hooks": self.hooks,
            "installs": self
                .installs
                .iter()
                .map(|i| json!({
                    "id": i.id,
                    "kind": i.kind,
                    "what": i.what,
                    "command": i.shown.clone().unwrap_or_else(|| i.cmd.line()),
                    "url": i.url,
                    "state": i.state,
                    "pick": i.pick,
                    "skip": i.skip,
                }))
                .collect::<Vec<_>>(),
            "chatManager": {
                "installed": self.chat_manager.installed,
                "root": self.root,
                "by": self.root_by,
                "keys": self
                    .chat_manager
                    .keys
                    .iter()
                    .map(|(k, on)| json!({
                        "key": k.key,
                        "here": k.here,
                        "zip": k.zip,
                        "pick": on,
                    }))
                    .collect::<Vec<_>>(),
                "hooksOff": self.chat_manager.new_hooks,
                "mcpOff": self.chat_manager.new_mcp,
            },
            "privacy": self
                .privacy
                .iter()
                .map(|(i, on)| json!({
                    "id": format!("p:{}", i.id),
                    "text": i.words,
                    "scope": i.scope.word(),
                    "pick": on,
                    "state": match i.scope {
                        privacy::Scope::User => "Import writes it if it does not stand",
                        privacy::Scope::Machine => {
                            "Import writes it if it does not stand; Windows asks once"
                        }
                    },
                }))
                .collect::<Vec<_>>(),
            "backupBytes": self.backup_bytes(),
            "todo": self.todo,
        });
        if let Some(s) = &self.sha256 {
            head["sha256"] = json!(s);
        }
        // a machine-scope winget package (Git, Tailscale, the .NET SDK) asks
        // its own UAC, once each, apart from the one for the privacy items
        if self
            .installs
            .iter()
            .any(|i| i.kind == "winget" && i.pick && i.skip.is_none())
        {
            head["installersAsk"] = json!(INSTALLERS_ASK);
        }
        head
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::scratch;

    fn env_in(d: &Path) -> Env {
        Env::under(&d.join("home"), &d.join("root"))
    }

    /// A plan over nothing running, no programs and the given maps.
    fn build_with(env: &Env, src: &mut Source, maps: &[(String, String)]) -> Result<Plan, String> {
        let runner = crate::maint::run::Fake::new(&[]);
        let procs = crate::maint::env::Table(vec![]);
        let ctx = Ctx {
            runner: &runner,
            procs: &procs,
            maps,
            pick: None,
            root_by: "test",
        };
        build(env, src, &ctx)
    }

    fn put(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    #[test]
    fn a_file_goes_where_the_script_puts_it_and_pruned_folders_do_not() {
        let d = scratch("plan", "place");
        let env = env_in(&d);
        let t = |rel: &str| place(&env, &[], rel).map(|(p, g, _)| (p, g));
        assert_eq!(
            t("claude/hooks/g.py"),
            Some((env.claude.join("hooks").join("g.py"), "claude/hooks".into()))
        );
        assert_eq!(
            t("claude/projects/C--k/memory/MEMORY.md").unwrap().0,
            env.claude
                .join("projects")
                .join("C--k")
                .join("memory")
                .join("MEMORY.md")
        );
        assert_eq!(
            t("vscode/snippets/p.json").unwrap().0,
            env.vscode_user.join("snippets").join("p.json")
        );
        assert_eq!(
            t("home/.codex/config.toml").unwrap().0,
            env.home.join(".codex").join("config.toml")
        );
        // pruned at any depth below the folder the script copies
        assert_eq!(t("claude/hooks/__pycache__/g.pyc"), None);
        assert_eq!(t("claude/skills/s/data/x.txt"), None);
        assert_eq!(t("claude/projects/C--k/data/x"), None);
        assert_eq!(t("vscode/snippets/node_modules/x"), None);
        // but a top-level `data` of claude/ is the root of its own copy
        assert!(t("claude/data/x.txt").is_some());
        // what is no setup file
        for rel in [
            "manifest.json",
            "vscode-extensions.txt",
            "VSCode_init.py",
            "claude",
            "vscode",
        ] {
            assert_eq!(t(rel), None, "{rel}");
        }
        // a project key moved by a map
        let maps = vec![("C:/k".to_string(), "D:/new".to_string())];
        assert_eq!(
            place(&env, &maps, "claude/projects/C--k-sub/memory/a.md")
                .unwrap()
                .0,
            env.claude
                .join("projects")
                .join("D--new-sub")
                .join("memory")
                .join("a.md")
        );
    }

    #[test]
    fn a_folder_and_a_zip_of_the_same_files_read_alike() {
        use crate::maint::zip::Writer;
        let d = scratch("plan", "alike");
        let files = [
            ("manifest.json", "{\"home\":\"C:\\\\Users\\\\old\"}"),
            ("claude/CLAUDE.md", "# Rules\n"),
            ("claude/skills/s/SKILL.md", "a skill\n"),
        ];
        let dir = d.join("Setup");
        let mut w = Writer::create(&d.join("Setup.zip")).unwrap();
        for (rel, text) in files {
            put(&dir, rel, text);
            w.add_bytes(
                &format!("Setup/{rel}"),
                text.as_bytes(),
                Some(1_700_000_000),
            )
            .unwrap();
        }
        w.finish().unwrap();

        let mut a = Source::open(&dir).unwrap();
        let mut b = Source::open(&d.join("Setup.zip")).unwrap();
        assert!(!a.is_zip && b.is_zip);
        let names = |s: &Source| {
            let mut n: Vec<_> = s.files.iter().map(|f| f.rel.clone()).collect();
            n.sort();
            n
        };
        assert_eq!(names(&a), names(&b));
        for rel in ["manifest.json", "claude/CLAUDE.md"] {
            let (i, j) = (a.find(rel).unwrap(), b.find(rel).unwrap());
            assert_eq!(a.read(i).unwrap(), b.read(j).unwrap());
        }
        // and written out alike
        let (i, j) = (
            a.find("claude/skills/s/SKILL.md").unwrap(),
            b.find("claude/skills/s/SKILL.md").unwrap(),
        );
        a.copy_to(i, &d.join("a.out")).unwrap();
        b.copy_to(j, &d.join("b.out")).unwrap();
        assert_eq!(
            fs::read(d.join("a.out")).unwrap(),
            fs::read(d.join("b.out")).unwrap()
        );
        assert!(!d.join("b.out.part").exists());
    }

    #[test]
    fn a_setup_that_is_not_one_is_refused_in_words() {
        let d = scratch("plan", "refuse");
        let env = env_in(&d);
        let no = |name: &str, text: Option<&str>| {
            let dir = d.join(name);
            fs::create_dir_all(&dir).unwrap();
            if let Some(t) = text {
                put(&dir, "manifest.json", t);
            }
            let mut s = Source::open(&dir).unwrap();
            build_with(&env, &mut s, &[]).err().unwrap()
        };
        assert!(no("none", None).contains("no manifest.json"));
        assert!(no("junk", Some("{not json")).contains("manifest.json is not valid JSON"));
        assert!(no("nohome", Some("{}")).contains("no home"));
        assert!(
            no("newer", Some("{\"format\":2,\"home\":\"C:\\\\x\"}")).contains("newer Chat Manager")
        );
        assert!(Source::open(&d.join("absent")).is_err());
        // a file that is no zip
        fs::write(d.join("x.zip"), "text").unwrap();
        assert!(Source::open(&d.join("x.zip")).is_err());
    }
}
