// Export, at parity with `VSCode_init.py`'s export() (docs/maintenance-spec.md
// 5.1, step 2.3): ~/.claude's items, each project's memory (or the whole
// project folder with history), VS Code's settings, keybindings and
// snippets, Codex's config.toml, the extension list and the npm globals, a
// manifest, all in one zip whose top folder is the zip's own file name.
//
// Plan first (spec 4.3): the same scan answers `Mode::Plan` with the plan and
// writes nothing, and `Mode::Run` scans again, refuses with `changed` when
// the plan's id is not the one given, and then writes. The scan is what the
// zip will hold, so the plan is never a guess.
//
// What the script does and this does as well, on purpose, because a walk
// meets them anyway: files are read shared (a transcript being written is
// copied as it stands), each file's modified time goes into the zip, a
// junction or symbolic link is not followed but listed under *Left out*, and
// each pruned folder (`SKIP_DIRS`, at any depth) is listed with its size.
//
// Step 2.5 adds to that, by the D-rows and 5.1: agents, commands, rules and
// keybindings of ~/.claude, no `*.pre-restore` leftovers, no extension id of
// Chat Manager itself, `projects` naming every exported project; the secrets
// of 5.1.6 (a named value taken out, a hit redacted in a JSON, JSONC or TOML
// file, any other file with a hit left out unless `--include`d); Claude's
// plugins and MCP servers, Chat Manager's own settings and choices, the tools
// as `winget.json`; and, when the caller gives its exe, the launcher beside
// the setup (`Import.cmd`, the exe, its notices, `README.txt`).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};

use super::{cmconfig, keys, plugins, secrets, switches};
use crate::maint::env::Env;
use crate::maint::out::{self, Sink};
use crate::maint::run::{Cmd, Runner};
use crate::maint::zip::Writer;
use chatq_core::setupchoices::{self, Tool};

/// `~/.claude` items worth moving (the script's `CLAUDE_ITEMS`).
const CLAUDE_ITEMS: [&str; 13] = [
    "CLAUDE.md",
    "settings.json",
    "ollama.md",
    "hooks",
    "skills",
    "output-styles",
    "scripts",
    "memory",
    "plans",
    "agents",
    "commands",
    "rules",
    "keybindings.json",
];
/// VS Code's user files and folders (`VSCODE_ITEMS`).
const VSCODE_ITEMS: [&str; 3] = ["settings.json", "keybindings.json", "snippets"];
/// Folders pruned at any depth of a walk (`SKIP_DIRS`): runtime data, and
/// what an install rebuilds.
pub(super) const SKIP_DIRS: [&str; 5] = ["__pycache__", "data", ".venv", "venv", "node_modules"];
/// FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
const SHARE_ALL: u32 = 7;
/// How many files go by between two progress lines.
const PROGRESS_EVERY: u64 = 50;
/// A text file over this is not scanned for secrets (spec 5.1.6).
const SCAN_MAX: u64 = 4 * 1024 * 1024;
/// Chat Manager's own extension, installed from a VSIX (D27).
const OWN_EXTENSION: &str = "redaechan.chat-session-agent-mk5";
/// The launcher's text (spec 5.1.4); LF here, CRLF in the zip.
const IMPORT_CMD: &str = include_str!("Import.cmd");
const README: &str = include_str!("readme-export.txt");

/// What the manifest says of the moment and the PC.
#[derive(Clone, Debug)]
pub struct Stamp {
    /// UTC, `2026-12-11T10:15:00Z`
    pub made: String,
    /// the same moment, Unix seconds: the modified time of the files made up
    pub unix: i64,
    pub machine: String,
}

impl Stamp {
    pub fn now() -> Stamp {
        let now = chrono::Utc::now();
        Stamp {
            made: now.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
            unix: now.timestamp(),
            machine: std::env::var("COMPUTERNAME").unwrap_or_default(),
        }
    }
}

/// `setup export`'s options (spec 4.3). `out` is the zip's path.
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub out: PathBuf,
    pub history: bool,
    /// the paths (as listed under *Left out*) of flagged files to carry anyway
    pub include: Vec<String>,
    /// the running exe: given, the setup carries the launcher beside it
    pub exe: Option<PathBuf>,
}

pub enum Mode<'a> {
    /// answer the plan, write nothing
    Plan,
    /// write, if the plan now is the one with this id
    Run(&'a str),
}

/// Where an entry's bytes come from.
enum Src {
    File(PathBuf),
    Bytes(Vec<u8>),
}

/// One entry of the zip to be.
struct Item {
    /// below the top folder, `/`
    name: String,
    /// the pick row it belongs to (spec 4.3): `claude/<item>`,
    /// `claude/projects/<key>`, `vscode/<item>`, `home/.codex/config.toml`
    /// or the generated file's own name
    group: String,
    src: Src,
    size: u64,
    unix: Option<i64>,
}

/// Something not in the zip, and why. `path` is where it would have been,
/// below the top folder.
#[derive(Clone, Debug)]
struct LeftOut {
    path: String,
    why: String,
    bytes: Option<u64>,
    /// a file with a hit that `--include` can carry anyway
    flagged: bool,
    /// ... and was carried
    included: bool,
}

impl LeftOut {
    fn json(&self) -> Value {
        let mut v = json!({"path": self.path, "why": self.why});
        if let Some(b) = self.bytes {
            v["bytes"] = json!(b);
        }
        if self.flagged {
            v["flagged"] = json!(true);
        }
        if self.included {
            v["included"] = json!(true);
        }
        v
    }
}

/// What the export would hold.
struct Scan {
    items: Vec<Item>,
    left_out: Vec<LeftOut>,
    notes: Vec<String>,
    /// project key -> the folder its transcripts name, None when they name
    /// none; every exported project (D3)
    projects: BTreeMap<String, Option<String>>,
    /// `(path, what)`: what was taken out of a file that still goes in
    stripped: Vec<(String, String)>,
    /// `*.pre-restore` files met (D5)
    pre_restore: u64,
}

pub(super) fn unix_of(meta: &fs::Metadata) -> Option<i64> {
    let t = meta.modified().ok()?;
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).ok(),
        Err(e) => i64::try_from(e.duration().as_secs()).ok().map(|s| -s),
    }
}

/// The bytes under a folder, links not followed; what a pruned folder is
/// listed with.
fn dir_size(dir: &Path) -> u64 {
    let Ok(rd) = fs::read_dir(dir) else { return 0 };
    rd.filter_map(Result::ok)
        .map(|e| match fs::symlink_metadata(e.path()) {
            Ok(m) if m.file_type().is_symlink() => 0,
            Ok(m) if m.is_dir() => dir_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

fn lossy(name: &OsStr) -> String {
    name.to_string_lossy().into_owned()
}

impl Scan {
    fn left_out(&mut self, path: &str, why: String, bytes: Option<u64>) {
        self.left_out.push(LeftOut {
            path: path.to_string(),
            why,
            bytes,
            flagged: false,
            included: false,
        });
    }

    /// `src` into the plan as `name`, a file as one entry and a folder by its
    /// files. `group` is the pick row. With `skip`, a folder (below the top
    /// one) named in [SKIP_DIRS] is pruned and listed; a link is never
    /// followed. A missing `src` is nothing, as in the script.
    fn add_tree(&mut self, src: &Path, name: &str, group: &str, skip: bool, top: bool) {
        let meta = match fs::symlink_metadata(src) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return,
            Err(e) => {
                self.left_out(name, format!("could not be read: {e}"), None);
                return;
            }
        };
        if meta.file_type().is_symlink() {
            let target = fs::read_link(src)
                .map(|t| t.display().to_string())
                .unwrap_or_else(|_| "somewhere".into());
            self.left_out(
                name,
                format!("a link to {target}; carry what it points at yourself"),
                None,
            );
            return;
        }
        if !meta.is_dir() {
            if name.to_ascii_lowercase().ends_with(".pre-restore") {
                self.pre_restore += 1;
                return;
            }
            self.items.push(Item {
                name: name.to_string(),
                group: group.to_string(),
                src: Src::File(src.to_path_buf()),
                size: meta.len(),
                unix: unix_of(&meta),
            });
            return;
        }
        let last = name.rsplit('/').next().unwrap_or(name);
        if skip && !top && SKIP_DIRS.contains(&last) {
            self.left_out(
                name,
                format!("a {last} folder holds runtime files or what an install rebuilds"),
                Some(dir_size(src)),
            );
            return;
        }
        let mut kids: Vec<OsString> = match fs::read_dir(src) {
            Ok(rd) => rd.filter_map(Result::ok).map(|e| e.file_name()).collect(),
            Err(e) => {
                self.left_out(name, format!("could not be read: {e}"), None);
                return;
            }
        };
        kids.sort();
        for kid in kids {
            let child = format!("{name}/{}", lossy(&kid));
            self.add_tree(&src.join(&kid), &child, group, skip, false);
        }
    }

    /// A generated JSON file, a hit in any of its strings redacted first (spec
    /// 5.1.6: the generated files are scanned like the rest).
    fn add_value(&mut self, name: &str, mut v: Value, stamp: &Stamp) {
        let mut whats = Vec::new();
        secrets::redact_strings(&mut v, "", &mut whats);
        for w in whats {
            self.stripped.push((name.to_string(), w));
        }
        self.add_bytes(name, pretty_file(&v), stamp);
    }

    fn add_bytes(&mut self, name: &str, bytes: Vec<u8>, stamp: &Stamp) {
        self.items.push(Item {
            name: name.to_string(),
            group: name.to_string(),
            size: bytes.len() as u64,
            src: Src::Bytes(bytes),
            unix: Some(stamp.unix),
        });
    }
}

/// A list as a text file the script's way: one id a line, written in text
/// mode on Windows, so every line ends CRLF and an empty list is one empty
/// line.
fn lines_file(lines: &[String]) -> Vec<u8> {
    let mut text = lines.join("\n");
    text.push('\n');
    text.replace('\n', "\r\n").into_bytes()
}

/// The ids of `extensions.json`, sorted and unique (case-sensitive, as the
/// script's `sorted(set)`).
fn extension_ids(json: &[u8]) -> Result<Vec<String>, String> {
    let json = json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(json);
    let v: Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let list = v.as_array().ok_or("it is not a list")?;
    let ids: BTreeSet<String> = list
        .iter()
        .filter_map(|e| e.pointer("/identifier/id").and_then(Value::as_str))
        .filter(|id| !id.eq_ignore_ascii_case(OWN_EXTENSION))
        .map(str::to_string)
        .collect();
    Ok(ids.into_iter().collect())
}

/// The names under `dependencies` of `npm ls -g --depth=0 --json`, sorted.
fn npm_names(stdout: &str) -> Result<Vec<String>, String> {
    let v: Value = serde_json::from_str(stdout).map_err(|e| e.to_string())?;
    let mut names: Vec<String> = v
        .get("dependencies")
        .and_then(Value::as_object)
        .map(|d| d.keys().cloned().collect())
        .unwrap_or_default();
    names.sort();
    Ok(names)
}

fn scan(env: &Env, runner: &dyn Runner, stamp: &Stamp, opts: &Options) -> Scan {
    let history = opts.history;
    let mut s = Scan {
        items: Vec::new(),
        left_out: Vec::new(),
        notes: Vec::new(),
        projects: BTreeMap::new(),
        stripped: Vec::new(),
        pre_restore: 0,
    };

    for item in CLAUDE_ITEMS {
        let name = format!("claude/{item}");
        s.add_tree(&env.claude.join(item), &name, &name, true, true);
    }

    let mut keys_found: Vec<OsString> = fs::read_dir(env.claude.join("projects"))
        .map(|rd| rd.filter_map(Result::ok).map(|e| e.file_name()).collect())
        .unwrap_or_default();
    keys_found.sort();
    for key in keys_found {
        let dir = env.claude.join("projects").join(&key);
        let name = format!("claude/projects/{}", lossy(&key));
        match fs::symlink_metadata(&dir) {
            Ok(m) if m.file_type().is_symlink() => {
                s.add_tree(&dir, &name, &name, false, true);
                continue;
            }
            Ok(m) if m.is_dir() => {}
            _ => continue,
        }
        if history {
            // the whole folder, unfiltered, as the script's copytree takes it
            s.add_tree(&dir, &name, &name, false, true);
        } else {
            s.add_tree(
                &dir.join("memory"),
                &format!("{name}/memory"),
                &name,
                true,
                true,
            );
        }
        if history || dir.join("memory").is_dir() {
            s.projects.insert(lossy(&key), keys::project_cwd(&dir));
        }
    }

    for item in VSCODE_ITEMS {
        let name = format!("vscode/{item}");
        s.add_tree(&env.vscode_user.join(item), &name, &name, true, true);
    }
    s.add_tree(
        &env.codex.join("config.toml"),
        "home/.codex/config.toml",
        "home/.codex/config.toml",
        true,
        true,
    );

    // read from disk: `code --list-extensions` fails inside VS Code's own
    // terminal environment
    let ext = env.extensions.join("extensions.json");
    match fs::read(&ext) {
        Ok(bytes) => match extension_ids(&bytes) {
            Ok(ids) => s.add_bytes("vscode-extensions.txt", lines_file(&ids), stamp),
            Err(e) => s.notes.push(format!(
                "VS Code's extension list ({}) could not be read ({e}); vscode-extensions.txt is not in the export",
                ext.display()
            )),
        },
        Err(e) => s.notes.push(format!(
            "VS Code's extension list was not found ({}: {e}); vscode-extensions.txt is not in the export",
            ext.display()
        )),
    }

    if runner.find("npm").is_some() {
        let ran = runner.run(
            &Cmd::new("npm", &["ls", "-g", "--depth=0", "--json"]).timeout(Duration::from_secs(60)),
        );
        match ran {
            // npm ls exits 1 for an extraneous package and still answers
            Ok(r) => match npm_names(&r.stdout) {
                Ok(names) => s.add_bytes("npm-globals.txt", lines_file(&names), stamp),
                Err(_) => s.notes.push(
                    "npm's list of global packages was not JSON; npm-globals.txt is not in the export"
                        .into(),
                ),
            },
            Err(e) => s.notes.push(format!(
                "npm could not be run ({e}); npm-globals.txt is not in the export"
            )),
        }
    } else {
        s.notes
            .push("npm was not found; npm-globals.txt is not in the export".into());
    }

    generated(env, runner, stamp, &mut s);
    screen(&mut s, &opts.include);
    if s.pre_restore > 0 {
        s.notes.push(format!(
            "{} file(s) named *.pre-restore were left out: they are the old script's leftovers",
            s.pre_restore
        ));
    }
    if let Some(exe) = &opts.exe {
        launcher(&mut s, stamp, exe, opts.history);
    }
    s
}

fn pretty_file(v: &Value) -> Vec<u8> {
    let mut text = chatq_core::json::to_pretty(v);
    text.push('\n');
    text.into_bytes()
}

/// What Chat Manager makes of its own and Claude's lists: `winget.json`,
/// `claude-plugins.json`, `claude-mcp.json` and `chat-manager/*` (spec 5.1.1).
fn generated(env: &Env, runner: &dyn Runner, stamp: &Stamp, s: &mut Scan) {
    // the tools ticked, and the choices
    let choices_path = env.setup_dir().join("choices.json");
    if choices_path.is_file() {
        let c = setupchoices::read(&choices_path);
        if c.is_newer() {
            s.notes.push(
                "choices.json was written by a newer Chat Manager; neither it nor winget.json is in the export"
                    .into(),
            );
        } else {
            if !c.tools.is_empty() {
                s.add_bytes(
                    "winget.json",
                    pretty_file(&winget_json(&c.tools, stamp)),
                    stamp,
                );
            }
            s.add_value("chat-manager/choices.json", c.for_export(), stamp);
        }
    }

    // Chat Manager's own settings: the portable keys only
    match fs::read(env.paths().config()) {
        Ok(bytes) => match serde_json::from_slice::<Value>(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes)) {
            Ok(cfg) => {
                let (out, taken) = cmconfig::export(&cfg);
                for k in taken {
                    s.stripped.push(("chat-manager/config.json".into(), k));
                }
                if let Some(v) = out {
                    s.add_value("chat-manager/config.json", v, stamp);
                }
            }
            Err(_) => s.notes.push(
                "Chat Manager's config.json is not valid JSON; chat-manager/config.json is not in the export"
                    .into(),
            ),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => s.notes.push(format!(
            "Chat Manager's config.json could not be read ({e}); chat-manager/config.json is not in the export"
        )),
    }

    // Claude's plugins, and its MCP servers
    let p = plugins::export_plugins(runner);
    s.notes.extend(p.notes);
    for (path, why) in p.left_out {
        s.left_out(&path, why, None);
    }
    if let Some(v) = p.json {
        s.add_value("claude-plugins.json", v, stamp);
    }
    match fs::read(env.claude_json()) {
        Ok(bytes) => match plugins::export_mcp(&bytes) {
            Ok((Some(v), whats)) => {
                for w in whats {
                    s.stripped.push(("claude-mcp.json".into(), w));
                }
                s.add_value("claude-mcp.json", v, stamp);
            }
            Ok((None, _)) => {}
            Err(e) => s.notes.push(format!(
                "{} could not be read ({e}); claude-mcp.json is not in the export",
                env.claude_json().display()
            )),
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => s.notes.push(format!(
            "{} could not be read ({e}); claude-mcp.json is not in the export",
            env.claude_json().display()
        )),
    }

    // the hooks and servers switched off (spec 12.7), as Chat Manager's own files
    let off = switches::export_off(env);
    s.stripped.extend(off.stripped);
    s.notes.extend(off.notes);
    if let Some(v) = off.hooks {
        s.add_value("chat-manager/hooks-off.json", v, stamp);
    }
    if let Some(v) = off.mcp {
        s.add_value("chat-manager/mcp-off.json", v, stamp);
    }
}

/// `winget.json`, in the shape of `winget export` plus an `Args` key per
/// package (the install's extra arguments), one source per `source`.
pub(super) fn winget_json(tools: &[Tool], stamp: &Stamp) -> Value {
    let mut sources: Vec<(String, Vec<Value>)> = Vec::new();
    for t in tools {
        let mut pkg = json!({"PackageIdentifier": t.id});
        if !t.args.is_empty() {
            pkg["Args"] = json!(t.args);
        }
        match sources.iter_mut().find(|(n, _)| *n == t.source) {
            Some((_, list)) => list.push(pkg),
            None => sources.push((t.source.clone(), vec![pkg])),
        }
    }
    json!({
        "$schema": "https://aka.ms/winget-packages.schema.2.0.json",
        "CreationDate": stamp.made,
        "Sources": sources
            .into_iter()
            .map(|(name, pkgs)| json!({"Packages": pkgs, "SourceDetails": {"Name": name}}))
            .collect::<Vec<_>>(),
    })
}

/// Whether a file is read for secrets: not a transcript or what sits beside
/// one (a history project's files that are not its memory).
fn is_scanned(name: &str) -> bool {
    match name.strip_prefix("claude/projects/") {
        Some(rest) => rest.split('/').nth(1) == Some("memory"),
        None => true,
    }
}

/// Files whose text a hit is redacted in, by kind of file.
enum Kind {
    Json,
    Jsonc,
    Toml,
    Plain,
}

fn kind_of(name: &str) -> Kind {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "json" if name.starts_with("vscode/") => Kind::Jsonc,
        "json" => Kind::Json,
        "jsonc" | "code-snippets" | "code-workspace" => Kind::Jsonc,
        "toml" => Kind::Toml,
        _ => Kind::Plain,
    }
}

/// Spec 5.1.6 over the files going in: a name that is secret's value taken
/// out, a hit redacted in a JSON, JSONC or TOML file; any other file with a
/// hit (or one that still has one) left out, listed with the kind of hit and
/// its line, unless its path is in `include`.
fn screen(s: &mut Scan, include: &[String]) {
    let items = std::mem::take(&mut s.items);
    for mut item in items {
        let Src::File(path) = &item.src else {
            s.items.push(item);
            continue;
        };
        if item.size > SCAN_MAX || !is_scanned(&item.name) {
            s.items.push(item);
            continue;
        }
        let Ok(bytes) = fs::read(path) else {
            s.items.push(item);
            continue;
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            s.items.push(item);
            continue;
        };
        if bytes.contains(&0) {
            s.items.push(item);
            continue;
        }
        let body = text.strip_prefix('\u{FEFF}').unwrap_or(text);
        let mut whats = Vec::new();
        let mut changed: Option<Vec<u8>> = None;
        let mut now = body.to_string();
        match kind_of(&item.name) {
            Kind::Json => {
                if let Ok(mut v) = serde_json::from_str::<Value>(body) {
                    if item.name == "claude/settings.json" {
                        plugins::strip_settings(&mut v, &mut whats);
                    } else {
                        secrets::redact_strings(&mut v, "", &mut whats);
                    }
                    if !whats.is_empty() {
                        now = chatq_core::json::to_pretty(&v) + "\n";
                        changed = Some(now.clone().into_bytes());
                    }
                }
            }
            Kind::Jsonc => {
                if let Some(t) = secrets::redact_jsonc(body, &mut whats)
                    && t != body
                {
                    now = t;
                    changed = Some(now.clone().into_bytes());
                }
            }
            Kind::Toml => {
                let t = secrets::redact_toml(body, &mut whats);
                if t != body {
                    now = t;
                    changed = Some(now.clone().into_bytes());
                }
            }
            Kind::Plain => {}
        }
        if let Some((line, kind)) = secrets::first_hit_line(&now) {
            let included = include.iter().any(|p| p == &item.name);
            s.left_out.push(LeftOut {
                path: item.name.clone(),
                why: format!("holds what looks like {kind}, on line {line}"),
                bytes: Some(item.size),
                flagged: true,
                included,
            });
            if included {
                s.items.push(item);
            }
            continue;
        }
        if let Some(new) = changed {
            for w in whats {
                s.stripped.push((item.name.clone(), w));
            }
            item.size = new.len() as u64;
            item.src = Src::Bytes(new);
        }
        s.items.push(item);
    }
}

/// The launcher beside the setup (spec 5.1.1, 5.1.4): `Import.cmd`, the exe
/// that runs it, its notices when they sit beside it, and `README.txt`.
fn launcher(s: &mut Scan, stamp: &Stamp, exe: &Path, history: bool) {
    let crlf = |t: &str| t.replace("\r\n", "\n").replace('\n', "\r\n").into_bytes();
    s.add_bytes("Import.cmd", crlf(IMPORT_CMD), stamp);
    if let Ok(m) = fs::metadata(exe) {
        s.items.push(Item {
            name: "chatq-overlay.exe".into(),
            group: "chatq-overlay.exe".into(),
            src: Src::File(exe.to_path_buf()),
            size: m.len(),
            unix: unix_of(&m),
        });
    }
    if let Some(notices) = exe.parent().map(|d| d.join("THIRD-PARTY-NOTICES.html"))
        && let Ok(m) = fs::metadata(&notices)
    {
        s.items.push(Item {
            name: "THIRD-PARTY-NOTICES.html".into(),
            group: "THIRD-PARTY-NOTICES.html".into(),
            src: Src::File(notices),
            size: m.len(),
            unix: unix_of(&m),
        });
    }
    let line = if history {
        "\nThis export holds chat history: the conversations of every project, which can\ncontain anything you typed or pasted. Keep it private, as you keep the chats.\n"
    } else {
        "\nThis export holds no chat history.\n"
    };
    s.add_bytes("README.txt", crlf(&format!("{README}{line}")), stamp);
}

/// The zip's top folder: its file name, without a trailing `.zip`.
fn top_folder(out: &Path) -> Option<String> {
    let name = out.file_name()?.to_string_lossy().into_owned();
    let stem = match name.len().checked_sub(4) {
        Some(at) if name.is_char_boundary(at) && name[at..].eq_ignore_ascii_case(".zip") => {
            &name[..at]
        }
        _ => &name,
    };
    (!stem.is_empty()).then(|| stem.to_string())
}

/// The first 16 hex of SHA-256 over what the plan holds (spec 4.3): the
/// zip's path and what is at it now, whether history is in, and every
/// entry's name, size and modified time.
fn plan_id(s: &Scan, opts: &Options) -> String {
    let now = fs::metadata(&opts.out)
        .ok()
        .map(|m| json!([m.len(), unix_of(&m)]));
    let rows: Vec<Value> = s
        .items
        .iter()
        .map(|i| json!([i.name, i.size, i.unix]))
        .collect();
    let mut include = opts.include.clone();
    include.sort();
    let canonical = json!({
        "out": opts.out.to_string_lossy(),
        "outNow": now,
        "history": opts.history,
        "include": include,
        "rows": rows,
    });
    let mut id = chatq_core::fsx::sha256_hex(canonical.to_string().as_bytes());
    id.truncate(16);
    id
}

fn plan_outcome(s: &Scan, opts: &Options, id: &str) -> Value {
    let mut groups: Vec<(String, u64, u64)> = Vec::new();
    for i in &s.items {
        match groups.iter_mut().find(|g| g.0 == i.group) {
            Some(g) => {
                g.1 += 1;
                g.2 += i.size;
            }
            None => groups.push((i.group.clone(), 1, i.size)),
        }
    }
    json!({
        "outcome": "plan",
        "op": "export",
        "planId": id,
        "out": opts.out.to_string_lossy(),
        "history": opts.history,
        "groups": groups
            .iter()
            .map(|(id, files, bytes)| json!({"id": id, "files": files, "bytes": bytes}))
            .collect::<Vec<_>>(),
        "files": s.items.len(),
        "bytes": s.items.iter().map(|i| i.size).sum::<u64>(),
        "leftOut": s.left_out.iter().map(LeftOut::json).collect::<Vec<_>>(),
        "stripped": stripped_json(&s.stripped),
        "notes": s.notes,
    })
}

fn stripped_json(stripped: &[(String, String)]) -> Vec<Value> {
    stripped
        .iter()
        .map(|(path, what)| json!({"path": path, "what": what}))
        .collect()
}

fn manifest(env: &Env, stamp: &Stamp, opts: &Options, s: &Scan, left_out: &[LeftOut]) -> Value {
    json!({
        "format": 1,
        "madeBy": format!("chatq-overlay {}", env!("CARGO_PKG_VERSION")),
        "made": stamp.made,
        "machine": stamp.machine,
        "home": env.home.to_string_lossy(),
        "history": opts.history,
        "projects": s.projects,
        "leftOut": left_out.iter().map(LeftOut::json).collect::<Vec<_>>(),
        "stripped": stripped_json(&s.stripped),
    })
}

fn open_shared(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(SHARE_ALL)
        .open(path)
}

/// Writes the zip. The files that cannot be opened now (held exclusively,
/// gone since the scan) are left out and returned; a read or write that
/// fails part-way fails the export.
fn write_zip(
    env: &Env,
    stamp: &Stamp,
    opts: &Options,
    s: &Scan,
    top: &str,
    sink: &mut dyn Sink,
) -> io::Result<(crate::maint::zip::Done, Vec<LeftOut>)> {
    let mut w = Writer::create(&opts.out)?;
    let of = s.items.len() as u64 + 1;
    let mut left_out = s.left_out.clone();
    for (i, item) in s.items.iter().enumerate() {
        let name = format!("{top}/{}", item.name);
        match &item.src {
            Src::Bytes(b) => {
                w.add_bytes(&name, b, item.unix)?;
            }
            Src::File(p) => match open_shared(p) {
                Ok(mut f) => {
                    w.add(&name, &mut f, item.size, item.unix)?;
                }
                Err(e) => left_out.push(LeftOut {
                    path: item.name.clone(),
                    why: format!("could not be opened: {e}"),
                    bytes: Some(item.size),
                    flagged: false,
                    included: false,
                }),
            },
        }
        let done = i as u64 + 1;
        if done.is_multiple_of(PROGRESS_EVERY) {
            sink.emit(out::step("files", done, of));
        }
    }
    let m = manifest(env, stamp, opts, s, &left_out);
    let text = serde_json::to_string_pretty(&m).map_err(io::Error::other)? + "\n";
    w.add_bytes(
        &format!("{top}/manifest.json"),
        text.as_bytes(),
        Some(stamp.unix),
    )?;
    sink.emit(out::step("files", of, of));
    let done = w.finish()?;
    Ok((done, left_out))
}

/// `setup export` (spec 4.3): the plan, or the zip.
pub fn export(
    env: &Env,
    runner: &dyn Runner,
    stamp: &Stamp,
    opts: &Options,
    mode: Mode,
    sink: &mut dyn Sink,
) {
    let Some(top) = top_folder(&opts.out) else {
        sink.emit(out::refused("The export needs a name for its .zip."));
        return;
    };
    let s = scan(env, runner, stamp, opts);
    let id = plan_id(&s, opts);
    match mode {
        Mode::Plan => sink.emit(plan_outcome(&s, opts, &id)),
        Mode::Run(given) if given != id => sink.emit(out::changed()),
        Mode::Run(_) => match write_zip(env, stamp, opts, &s, &top, sink) {
            Ok((done, left_out)) => sink.emit(json!({
                "outcome": "exported",
                "zip": opts.out.to_string_lossy(),
                "sha256": done.sha256,
                "bytes": done.bytes,
                "files": done.entries,
                "leftOut": left_out.iter().map(LeftOut::json).collect::<Vec<_>>(),
                "stripped": stripped_json(&s.stripped),
            })),
            Err(e) => sink.emit(out::refused(&format!(
                "The export could not be written: {e}"
            ))),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::out::Collect;
    use crate::maint::run::{Fake, Ran};
    use crate::maint::scratch;
    use crate::maint::zip::{Limits, Reader};
    use serde_json::Value;

    fn stamp() -> Stamp {
        Stamp {
            made: "2026-12-11T10:15:00Z".into(),
            unix: 1_796_984_100,
            machine: "OLDPC".into(),
        }
    }

    /// The fixture home's tokens (the vector's `about`), turned into this
    /// sandbox's home in the same form.
    fn expand(text: &str, home: &str) -> String {
        let drive = home[..1].to_lowercase();
        let tail = home[2..].replace('\\', "/");
        text.replace("<HOME:json>", &home.replace('\\', "\\\\"))
            .replace("<HOME:slash>", &home.replace('\\', "/"))
            .replace("<HOME:bash>", &format!("/{drive}{tail}"))
            .replace("<HOME>", home)
    }

    fn lay_out(files: &[(String, String)], home: &Path) {
        for (rel, text) in files {
            let p = home.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        fs::create_dir_all(home.join(".claude").join("projects")).unwrap();
    }

    struct Made {
        home: PathBuf,
        zip: PathBuf,
        out: Collect,
    }

    fn files_of(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    /// Plan, then run with the plan's id, over a home laid out from `files`.
    fn run_over(
        name: &str,
        files: &[(String, String)],
        history: bool,
        runner: &dyn Runner,
    ) -> Made {
        let d = scratch("export", name);
        let home = d.join("home");
        lay_out(files, &home);
        let zip = d.join("Setup.zip");
        let env = Env::under(&home, &d.join("root"));
        let opts = Options {
            out: zip.clone(),
            history,
            ..Options::default()
        };
        let mut c = Collect::default();
        export(&env, runner, &stamp(), &opts, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        let mut out = Collect::default();
        export(&env, runner, &stamp(), &opts, Mode::Run(&id), &mut out);
        Made { home, zip, out }
    }

    fn nonpm() -> Fake {
        Fake::new(&[])
    }

    fn exported(m: &Made) -> &Value {
        let o = m.out.outcome().unwrap();
        assert_eq!(o["outcome"], "exported", "{o}");
        o
    }

    /// The zip's files, below the top folder: name -> bytes.
    fn read_zip(zip: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut r = Reader::open(zip, &Limits::new(None)).unwrap();
        let top = format!("{}/", r.top());
        let mut map = BTreeMap::new();
        for i in 0..r.entries().len() {
            let e = r.entries()[i].clone();
            if e.dir {
                continue;
            }
            let bytes = r.read_bytes(i, 1 << 30).unwrap();
            map.insert(e.name.strip_prefix(&top).unwrap().to_string(), bytes);
        }
        map
    }

    fn text(zip: &BTreeMap<String, Vec<u8>>, name: &str) -> String {
        String::from_utf8(zip[name].clone()).unwrap()
    }

    fn manifest_of(zip: &BTreeMap<String, Vec<u8>>) -> Value {
        serde_json::from_slice(&zip["manifest.json"]).unwrap()
    }

    const EXT_EMPTY: (&str, &str) = (".vscode/extensions/extensions.json", "[]\n");

    // ---- the vector ------------------------------------------------------

    /// Every case of setup-export.json: what the script made, entry for
    /// entry and byte for byte, and for a case with a `by` what the port
    /// makes by that D-row.
    #[test]
    fn every_case_of_setup_export() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/setup-export.json");
        let file: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        let cases = file["cases"].as_array().unwrap();
        let mut checked = 0;
        for (i, case) in cases.iter().enumerate() {
            checked += 1;
            let label = case["name"].as_str().unwrap();
            let d = scratch("export", &format!("vector{i}"));
            let home_dir = d.join("home");
            let home = home_dir.to_string_lossy().into_owned();
            let files: Vec<(String, String)> = case["input"]["home"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), expand(v.as_str().unwrap(), &home)))
                .collect();
            lay_out(&files, &home_dir);
            let history = case["input"]["history"].as_bool().unwrap();
            let zip = d.join("Setup.zip");
            let env = Env::under(&home_dir, &d.join("root"));
            let opts = Options {
                out: zip.clone(),
                history,
                ..Options::default()
            };
            let fake = nonpm();
            let mut c = Collect::default();
            export(&env, &fake, &stamp(), &opts, Mode::Plan, &mut c);
            let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
            let mut o = Collect::default();
            export(&env, &fake, &stamp(), &opts, Mode::Run(&id), &mut o);
            assert_eq!(o.outcome().unwrap()["outcome"], "exported", "{label}");

            let mut got = read_zip(&zip);
            let manifest: Value =
                serde_json::from_slice(&got.remove("manifest.json").unwrap()).unwrap();
            let want = &case["expect"];
            let want_entries: BTreeMap<String, String> = want["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| {
                    (
                        e["name"].as_str().unwrap().to_string(),
                        expand(e["text"].as_str().unwrap(), &home),
                    )
                })
                .collect();
            let got_entries: BTreeMap<String, String> = got
                .into_iter()
                .map(|(k, v)| (k, String::from_utf8(v).unwrap()))
                .collect();
            assert_eq!(
                got_entries.keys().collect::<Vec<_>>(),
                want_entries.keys().collect::<Vec<_>>(),
                "{label}: entries"
            );
            for (name, want_text) in &want_entries {
                assert_eq!(&got_entries[name], want_text, "{label}: {name}");
            }
            // the script's three keys
            assert_eq!(
                manifest["home"],
                expand(want["manifest"]["home"].as_str().unwrap(), &home),
                "{label}"
            );
            assert_eq!(manifest["history"], want["manifest"]["history"], "{label}");
            let want_projects: BTreeMap<String, Value> = want["manifest"]["projects"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| {
                    let v = match v.as_str() {
                        Some(s) => json!(expand(s, &home)),
                        None => Value::Null,
                    };
                    (k.clone(), v)
                })
                .collect();
            let got_projects: BTreeMap<String, Value> = manifest["projects"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            assert_eq!(got_projects, want_projects, "{label}: projects");
        }
        assert_eq!(checked, cases.len());
        assert!(
            cases
                .iter()
                .filter_map(|c| c["by"].as_str())
                .eq(["D3", "D3", "D4", "D5", "D27"]),
            "the D-rows the vector names"
        );
    }

    // ---- what goes in ----------------------------------------------------

    #[test]
    fn export_prunes_the_skip_dirs_at_any_depth() {
        let m = run_over(
            "prune",
            &files_of(&[
                (".claude/hooks/guard.py", "g\n"),
                (".claude/hooks/data/x.log", "log\n"),
                (".claude/hooks/__pycache__/g.pyc", "b\n"),
                (".claude/skills/s/SKILL.md", "s\n"),
                (".claude/skills/s/sub/node_modules/n/i.js", "n\n"),
                (".claude/skills/s/sub/.venv/pyvenv.cfg", "v\n"),
                (".claude/skills/s/venv/pyvenv.cfg", "v\n"),
                (".claude/skills/s/data/c.txt", "c\n"),
                // a file named like a skipped folder stays
                (".claude/skills/s/data.txt", "kept\n"),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        exported(&m);
        let z = read_zip(&m.zip);
        let names: Vec<&str> = z.keys().map(String::as_str).collect();
        assert!(names.contains(&"claude/hooks/guard.py"));
        assert!(names.contains(&"claude/skills/s/SKILL.md"));
        assert!(names.contains(&"claude/skills/s/data.txt"));
        for gone in ["data", "__pycache__", "node_modules", ".venv", "venv"] {
            assert!(
                !names.iter().any(|n| n.split('/').any(|s| s == gone)),
                "{gone}: {names:?}"
            );
        }
    }

    #[test]
    fn export_lists_each_pruned_folder_as_left_out() {
        let m = run_over(
            "prunelist",
            &files_of(&[
                (".claude/hooks/data/x.log", "12345"),
                (".claude/hooks/data/deep/y.log", "123"),
                (".claude/skills/s/node_modules/n/i.js", "12"),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        let left = exported(&m)["leftOut"].as_array().unwrap().clone();
        let by_path: BTreeMap<&str, u64> = left
            .iter()
            .map(|l| (l["path"].as_str().unwrap(), l["bytes"].as_u64().unwrap()))
            .collect();
        assert_eq!(by_path["claude/hooks/data"], 8, "{left:?}");
        assert_eq!(by_path["claude/skills/s/node_modules"], 2, "{left:?}");
        // and the manifest says the same
        let man = manifest_of(&read_zip(&m.zip));
        assert_eq!(man["leftOut"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn export_without_history_takes_memory_only() {
        let m = run_over(
            "memonly",
            &files_of(&[
                (".claude/projects/C--a/memory/MEMORY.md", "- m\n"),
                (".claude/projects/C--a/t.jsonl", "{\"cwd\":\"C:\\\\a\"}\n"),
                (".claude/projects/C--b/t.jsonl", "{}\n"),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        exported(&m);
        let z = read_zip(&m.zip);
        assert!(z.contains_key("claude/projects/C--a/memory/MEMORY.md"));
        assert!(!z.contains_key("claude/projects/C--a/t.jsonl"));
        assert!(!z.keys().any(|k| k.starts_with("claude/projects/C--b")));
    }

    #[test]
    fn export_with_history_takes_project_folders_unfiltered() {
        let m = run_over(
            "hist",
            &files_of(&[
                (".claude/projects/C--a/memory/node_modules/n.txt", "kept\n"),
                (".claude/projects/C--a/t.jsonl", "{}\n"),
                (".claude/projects/C--b/sub/t.jsonl", "{}\n"),
                EXT_EMPTY,
            ]),
            true,
            &nonpm(),
        );
        exported(&m);
        let z = read_zip(&m.zip);
        for n in [
            "claude/projects/C--a/memory/node_modules/n.txt",
            "claude/projects/C--a/t.jsonl",
            "claude/projects/C--b/sub/t.jsonl",
        ] {
            assert!(z.contains_key(n), "{n}");
        }
    }

    #[test]
    fn export_keeps_credentials_ssh_and_auth_out() {
        let m = run_over(
            "nologins",
            &files_of(&[
                (".claude/CLAUDE.md", "x\n"),
                (".claude/.credentials.json", "{}\n"),
                (".claude/sessions/s.json", "{}\n"),
                (".claude/plugins/p.json", "{}\n"),
                (".claude/file-history/f", "f\n"),
                (".claude/shell-snapshots/s", "s\n"),
                (".claude.json", "{\"mcpServers\":{}}\n"),
                (".ssh/id_ed25519", "k\n"),
                (".codex/auth.json", "{}\n"),
                (".codex/config.toml", "t = 1\n"),
                (".gemini/oauth.json", "{}\n"),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        exported(&m);
        let z = read_zip(&m.zip);
        let names: Vec<&str> = z.keys().map(String::as_str).collect();
        assert_eq!(
            names,
            [
                "claude/CLAUDE.md",
                "home/.codex/config.toml",
                "manifest.json",
                "vscode-extensions.txt"
            ]
        );
    }

    // ---- extensions and npm ----------------------------------------------

    #[test]
    fn export_lists_extensions_sorted_unique() {
        let m = run_over(
            "ext",
            &files_of(&[(
                ".vscode/extensions/extensions.json",
                "[{\"identifier\":{\"id\":\"b.b\"}},{\"identifier\":{\"id\":\"B.a\"}},{\"identifier\":{\"id\":\"b.b\"}},{\"nope\":1}]",
            )]),
            false,
            &nonpm(),
        );
        exported(&m);
        assert_eq!(
            text(&read_zip(&m.zip), "vscode-extensions.txt"),
            "B.a\r\nb.b\r\n"
        );
    }

    #[test]
    fn export_without_extensions_json_says_so() {
        let m = run_over(
            "noext",
            &files_of(&[(".claude/CLAUDE.md", "x\n")]),
            false,
            &nonpm(),
        );
        exported(&m);
        assert!(!read_zip(&m.zip).contains_key("vscode-extensions.txt"));
        // the plan said so before the run did
        let d = m.zip.parent().unwrap().to_path_buf();
        let env = Env::under(&m.home, &d.join("root"));
        let mut c = Collect::default();
        export(
            &env,
            &nonpm(),
            &stamp(),
            &Options {
                out: m.zip.clone(),
                history: false,
                ..Options::default()
            },
            Mode::Plan,
            &mut c,
        );
        let notes = c.outcome().unwrap()["notes"].to_string();
        assert!(notes.contains("extension list was not found"), "{notes}");
    }

    #[test]
    fn export_npm_globals_from_the_runner() {
        // npm exits 1 for an extraneous package and still answers; asked
        // twice, by the plan and by the run
        let said = || Ran {
            code: Some(1),
            stdout: r#"{"dependencies":{"typescript":{},"@anthropic-ai/claude-code":{},"npm":{}}}"#
                .into(),
            ..Ran::default()
        };
        let npm = Fake::new(&["npm"])
            .reply("npm", said())
            .reply("npm", said());
        let m = run_over("npm", &files_of(&[EXT_EMPTY]), false, &npm);
        exported(&m);
        assert_eq!(
            text(&read_zip(&m.zip), "npm-globals.txt"),
            "@anthropic-ai/claude-code\r\nnpm\r\ntypescript\r\n"
        );
        assert_eq!(npm.lines(), ["npm ls -g --depth=0 --json"; 2]);
    }

    #[test]
    fn export_npm_output_that_is_not_json_is_a_note_not_a_crash() {
        // not JSON, and a run that cannot be started: neither is a crash
        let npm = Fake::new(&["npm"])
            .reply(
                "npm",
                Ran {
                    code: Some(0),
                    stdout: "npm WARN something".into(),
                    ..Ran::default()
                },
            )
            .fail("npm", io::ErrorKind::PermissionDenied);
        let m = run_over("npmbad", &files_of(&[EXT_EMPTY]), false, &npm);
        exported(&m);
        assert!(!read_zip(&m.zip).contains_key("npm-globals.txt"));
    }

    // ---- the manifest, the zip, the plan ---------------------------------

    #[test]
    fn export_manifest_names_format_maker_home_history_and_projects() {
        let m = run_over(
            "manifest",
            &files_of(&[
                (".claude/projects/C--w/memory/MEMORY.md", "- m\n"),
                (
                    ".claude/projects/C--w/t.jsonl",
                    "{\"cwd\":\"C:\\\\Users\\\\x\\\\w\"}\n",
                ),
                (".claude/projects/C--n/memory/MEMORY.md", "- m\n"),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        exported(&m);
        let man = manifest_of(&read_zip(&m.zip));
        assert_eq!(man["format"], 1);
        assert_eq!(
            man["madeBy"],
            format!("chatq-overlay {}", env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(man["made"], "2026-12-11T10:15:00Z");
        assert_eq!(man["machine"], "OLDPC");
        assert_eq!(man["home"], m.home.to_string_lossy().as_ref());
        assert_eq!(man["history"], false);
        assert_eq!(man["projects"]["C--w"], r"C:\Users\x\w");
        assert!(man["projects"]["C--n"].is_null());
        assert_eq!(man["leftOut"], json!([]));
        assert_eq!(man["stripped"], json!([]));
        // the order of its keys is the spec's
        let keys: Vec<&str> = man
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "format", "madeBy", "made", "machine", "home", "history", "projects", "leftOut",
                "stripped"
            ]
        );
    }

    #[test]
    fn export_top_folder_is_the_zip_name() {
        let d = scratch("export", "top");
        let home = d.join("home");
        lay_out(&files_of(&[(".claude/CLAUDE.md", "x\n"), EXT_EMPTY]), &home);
        let env = Env::under(&home, &d.join("root"));
        for (file, top) in [
            (
                "Chat-Manager-setup-2026-12-11.zip",
                "Chat-Manager-setup-2026-12-11",
            ),
            ("My Setup.ZIP", "My Setup"),
            ("noext", "noext"),
        ] {
            let out_path = d.join(file);
            let opts = Options {
                out: out_path.clone(),
                history: false,
                ..Options::default()
            };
            let mut c = Collect::default();
            export(&env, &nonpm(), &stamp(), &opts, Mode::Plan, &mut c);
            let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
            let mut o = Collect::default();
            export(&env, &nonpm(), &stamp(), &opts, Mode::Run(&id), &mut o);
            assert_eq!(o.outcome().unwrap()["outcome"], "exported");
            let r = Reader::open(&out_path, &Limits::new(None)).unwrap();
            assert_eq!(r.top(), top, "{file}");
        }
        // no name at all
        let mut c = Collect::default();
        let opts = Options {
            out: PathBuf::from(".zip"),
            history: false,
            ..Options::default()
        };
        export(&env, &nonpm(), &stamp(), &opts, Mode::Plan, &mut c);
        assert_eq!(c.outcome().unwrap()["outcome"], "refused");
    }

    #[test]
    fn export_plan_writes_nothing() {
        let d = scratch("export", "planonly");
        let home = d.join("home");
        lay_out(
            &files_of(&[
                (".claude/CLAUDE.md", "x\n"),
                (".claude/hooks/data/a.log", "12345"),
                EXT_EMPTY,
            ]),
            &home,
        );
        let before = tree(&d);
        let env = Env::under(&home, &d.join("root"));
        let opts = Options {
            out: d.join("out").join("Setup.zip"),
            history: false,
            ..Options::default()
        };
        let mut c = Collect::default();
        export(&env, &nonpm(), &stamp(), &opts, Mode::Plan, &mut c);
        let plan = c.outcome().unwrap();
        assert_eq!(plan["outcome"], "plan");
        assert_eq!(plan["op"], "export");
        assert_eq!(plan["history"], false);
        // claude/CLAUDE.md and the extension list
        assert_eq!(plan["files"], 2);
        let groups: Vec<&str> = plan["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["id"].as_str().unwrap())
            .collect();
        assert_eq!(groups, ["claude/CLAUDE.md", "vscode-extensions.txt"]);
        assert_eq!(plan["leftOut"][0]["path"], "claude/hooks/data");
        assert_eq!(plan["planId"].as_str().unwrap().len(), 16);
        assert_eq!(tree(&d), before, "the plan wrote something");
        assert!(!opts.out.exists() && !d.join("out").exists());
    }

    /// Every file and folder under `dir` with its size and modified time.
    fn tree(dir: &Path) -> Vec<(String, u64, Option<i64>)> {
        let mut v = Vec::new();
        fn go(dir: &Path, base: &Path, v: &mut Vec<(String, u64, Option<i64>)>) {
            for e in fs::read_dir(dir).unwrap().filter_map(Result::ok) {
                // not e.metadata(): a folder listing can hold a stale time on NTFS
                let m = fs::metadata(e.path()).unwrap();
                let rel = e.path().strip_prefix(base).unwrap().display().to_string();
                v.push((rel, m.len(), unix_of(&m)));
                if m.is_dir() {
                    go(&e.path(), base, v);
                }
            }
        }
        go(dir, dir, &mut v);
        v.sort();
        v
    }

    #[test]
    fn export_refuses_a_changed_plan() {
        let d = scratch("export", "changed");
        let home = d.join("home");
        lay_out(&files_of(&[(".claude/CLAUDE.md", "x\n"), EXT_EMPTY]), &home);
        let env = Env::under(&home, &d.join("root"));
        let opts = Options {
            out: d.join("Setup.zip"),
            history: false,
            ..Options::default()
        };
        let mut c = Collect::default();
        export(&env, &nonpm(), &stamp(), &opts, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        // the same plan again has the same id
        let mut again = Collect::default();
        export(&env, &nonpm(), &stamp(), &opts, Mode::Plan, &mut again);
        assert_eq!(again.outcome().unwrap()["planId"], id.as_str());
        // a file grows: another plan
        fs::write(home.join(".claude").join("CLAUDE.md"), "x\nand more\n").unwrap();
        let mut o = Collect::default();
        export(&env, &nonpm(), &stamp(), &opts, Mode::Run(&id), &mut o);
        assert_eq!(o.outcome().unwrap()["outcome"], "changed");
        assert!(!opts.out.exists(), "a changed plan wrote a zip");
        // history in or out is another plan too
        let mut h = Collect::default();
        let with = Options {
            history: true,
            ..opts.clone()
        };
        export(&env, &nonpm(), &stamp(), &with, Mode::Plan, &mut h);
        assert_ne!(h.outcome().unwrap()["planId"], id.as_str());
    }

    #[test]
    fn export_reports_the_zip_sha256_and_leaves_no_part_file() {
        let m = run_over(
            "sha",
            &files_of(&[(".claude/CLAUDE.md", "x\n"), EXT_EMPTY]),
            false,
            &nonpm(),
        );
        let o = exported(&m);
        assert_eq!(o["zip"], m.zip.to_string_lossy().as_ref());
        assert_eq!(
            o["sha256"],
            chatq_core::fsx::sha256_file(&m.zip).unwrap().as_str()
        );
        assert_eq!(o["bytes"], fs::metadata(&m.zip).unwrap().len());
        // CLAUDE.md, the extension list and the manifest
        assert_eq!(o["files"], 3);
        let mut part = m.zip.as_os_str().to_owned();
        part.push(".part");
        assert!(!PathBuf::from(part).exists());
        // progress came first, the outcome last
        assert!(m.out.0.len() >= 2 && m.out.0[0]["kind"] == "step");
    }

    #[test]
    fn export_keeps_modified_times() {
        let d = scratch("export", "times");
        let home = d.join("home");
        lay_out(&files_of(&[(".claude/CLAUDE.md", "x\n"), EXT_EMPTY]), &home);
        // 2025-01-02 03:04:05 UTC: odd seconds, which DOS time alone would round
        let when = 1_735_787_045u64;
        let f = fs::File::options()
            .write(true)
            .open(home.join(".claude").join("CLAUDE.md"))
            .unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(when))
            .unwrap();
        drop(f);
        let env = Env::under(&home, &d.join("root"));
        let opts = Options {
            out: d.join("Setup.zip"),
            history: false,
            ..Options::default()
        };
        let mut c = Collect::default();
        export(&env, &nonpm(), &stamp(), &opts, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        let mut o = Collect::default();
        export(&env, &nonpm(), &stamp(), &opts, Mode::Run(&id), &mut o);
        let r = Reader::open(&opts.out, &Limits::new(None)).unwrap();
        let e = r
            .entries()
            .iter()
            .find(|e| e.name.ends_with("/claude/CLAUDE.md"))
            .unwrap();
        assert_eq!(e.unix, Some(when as i64));
    }

    #[test]
    fn export_copies_a_file_another_program_holds_open_for_writing() {
        use std::io::Write;
        let d = scratch("export", "held");
        let home = d.join("home");
        lay_out(&files_of(&[EXT_EMPTY]), &home);
        let t = home
            .join(".claude")
            .join("projects")
            .join("C--a")
            .join("t.jsonl");
        fs::create_dir_all(t.parent().unwrap()).unwrap();
        // held with write access and no sharing of delete: a plain open fails
        // on some of these, the shared one does not
        let mut held = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(3)
            .open(&t)
            .unwrap();
        held.write_all(b"{\"cwd\":\"C:\\\\a\"}\nline\n").unwrap();
        held.flush().unwrap();
        fs::create_dir_all(t.parent().unwrap().join("memory")).unwrap();
        fs::write(t.parent().unwrap().join("memory").join("m.md"), "m\n").unwrap();
        let env = Env::under(&home, &d.join("root"));
        let opts = Options {
            out: d.join("Setup.zip"),
            history: true,
            ..Options::default()
        };
        let mut c = Collect::default();
        export(&env, &nonpm(), &stamp(), &opts, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        let mut o = Collect::default();
        export(&env, &nonpm(), &stamp(), &opts, Mode::Run(&id), &mut o);
        assert_eq!(o.outcome().unwrap()["outcome"], "exported", "{:?}", o.0);
        let z = read_zip(&opts.out);
        assert_eq!(
            text(&z, "claude/projects/C--a/t.jsonl"),
            "{\"cwd\":\"C:\\\\a\"}\nline\n"
        );
        drop(held);
    }

    #[test]
    fn export_does_not_follow_a_junction_or_link() {
        let d = scratch("export", "junction");
        let home = d.join("home");
        lay_out(&files_of(&[EXT_EMPTY]), &home);
        let elsewhere = d.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::write(elsewhere.join("secret.txt"), "not for the zip\n").unwrap();
        let skills = home.join(".claude").join("skills");
        fs::create_dir_all(&skills).unwrap();
        fs::write(skills.join("real.md"), "r\n").unwrap();
        let linked = skills.join("linked");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&linked)
            .arg(&elsewhere)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let env = Env::under(&home, &d.join("root"));
        let opts = Options {
            out: d.join("Setup.zip"),
            history: false,
            ..Options::default()
        };
        let mut c = Collect::default();
        export(&env, &nonpm(), &stamp(), &opts, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        let mut o = Collect::default();
        export(&env, &nonpm(), &stamp(), &opts, Mode::Run(&id), &mut o);
        assert_eq!(o.outcome().unwrap()["outcome"], "exported", "{:?}", o.0);
        let z = read_zip(&opts.out);
        assert!(z.contains_key("claude/skills/real.md"));
        assert!(
            !z.keys()
                .any(|k| k.contains("secret") || k.contains("linked")),
            "{:?}",
            z.keys()
        );
        let left = o.outcome().unwrap()["leftOut"].to_string();
        assert!(
            left.contains("claude/skills/linked") && left.contains("a link to"),
            "{left}"
        );
        // remove the junction itself, never what it points at
        fs::remove_dir(&linked).unwrap();
        assert!(elsewhere.join("secret.txt").exists());
    }

    #[test]
    fn export_refuses_when_the_zip_cannot_be_written() {
        let d = scratch("export", "nodir");
        let home = d.join("home");
        lay_out(&files_of(&[EXT_EMPTY]), &home);
        let env = Env::under(&home, &d.join("root"));
        let opts = Options {
            out: d.join("no-such-folder").join("Setup.zip"),
            history: false,
            ..Options::default()
        };
        let mut c = Collect::default();
        export(&env, &nonpm(), &stamp(), &opts, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        let mut o = Collect::default();
        export(&env, &nonpm(), &stamp(), &opts, Mode::Run(&id), &mut o);
        assert_eq!(o.outcome().unwrap()["outcome"], "refused");
        assert!(
            o.outcome().unwrap()["error"]
                .as_str()
                .unwrap()
                .contains("could not be written")
        );
    }

    #[test]
    fn the_top_folder_comes_off_a_trailing_zip_only() {
        assert_eq!(top_folder(Path::new(r"E:\a\x.zip")).as_deref(), Some("x"));
        assert_eq!(top_folder(Path::new(r"E:\a\x.ZIP")).as_deref(), Some("x"));
        assert_eq!(
            top_folder(Path::new(r"E:\a\x.zip.bak")).as_deref(),
            Some("x.zip.bak")
        );
        assert_eq!(top_folder(Path::new(r"E:\a\.zip")), None);
        assert_eq!(top_folder(Path::new(r"E:\")), None);
    }

    // ---- step 2.5: the D-rows, secrets, plugins and the launcher -----------

    /// Like [run_over], with files under the root and the options set by
    /// the test; the claude.json, the config and the choices go where the
    /// tool looks for them.
    fn run_full(
        name: &str,
        files: &[(String, String)],
        root_files: &[(&str, &str)],
        set: impl Fn(&mut Options),
        runner: &dyn Runner,
    ) -> Made {
        let d = scratch("export", name);
        let home = d.join("home");
        lay_out(files, &home);
        for (rel, text) in root_files {
            let p = d.join("root").join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        let zip = d.join("Setup.zip");
        let env = Env::under(&home, &d.join("root"));
        let mut opts = Options {
            out: zip.clone(),
            ..Options::default()
        };
        set(&mut opts);
        let mut c = Collect::default();
        export(&env, runner, &stamp(), &opts, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        let mut out = Collect::default();
        export(&env, runner, &stamp(), &opts, Mode::Run(&id), &mut out);
        Made { home, zip, out }
    }

    fn json_of(zip: &BTreeMap<String, Vec<u8>>, name: &str) -> Value {
        serde_json::from_slice(&zip[name]).unwrap()
    }

    fn stripped_of(m: &Made) -> Vec<(String, String)> {
        exported(m)["stripped"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                (
                    s["path"].as_str().unwrap().to_string(),
                    s["what"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    #[test]
    fn export_adds_agents_commands_and_keybindings() {
        let m = run_over(
            "d4",
            &files_of(&[
                (".claude/agents/a.md", "a\n"),
                (".claude/commands/c.md", "c\n"),
                (".claude/keybindings.json", "{}\n"),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        exported(&m);
        let z = read_zip(&m.zip);
        for n in [
            "claude/agents/a.md",
            "claude/commands/c.md",
            "claude/keybindings.json",
        ] {
            assert!(z.contains_key(n), "{n}");
        }
    }

    #[test]
    fn export_carries_the_claude_items_vscode_and_codex() {
        let m = run_over(
            "items",
            &files_of(&[
                (".claude/CLAUDE.md", "c\n"),
                (".claude/settings.json", "{}\n"),
                (".claude/ollama.md", "o\n"),
                (".claude/hooks/h.py", "h\n"),
                (".claude/skills/s/SKILL.md", "s\n"),
                (".claude/output-styles/o.md", "o\n"),
                (".claude/scripts/s.py", "s\n"),
                (".claude/memory/m.md", "m\n"),
                (".claude/plans/p.md", "p\n"),
                (".claude/agents/a.md", "a\n"),
                (".claude/commands/c.md", "c\n"),
                (".claude/rules/r.md", "r\n"),
                (".claude/keybindings.json", "{}\n"),
                ("AppData/Roaming/Code/User/settings.json", "{}\n"),
                ("AppData/Roaming/Code/User/keybindings.json", "[]\n"),
                ("AppData/Roaming/Code/User/snippets/x.json", "{}\n"),
                (".codex/config.toml", "t = 1\n"),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        exported(&m);
        let z = read_zip(&m.zip);
        for n in [
            "claude/CLAUDE.md",
            "claude/settings.json",
            "claude/ollama.md",
            "claude/hooks/h.py",
            "claude/skills/s/SKILL.md",
            "claude/output-styles/o.md",
            "claude/scripts/s.py",
            "claude/memory/m.md",
            "claude/plans/p.md",
            "claude/agents/a.md",
            "claude/commands/c.md",
            "claude/rules/r.md",
            "claude/keybindings.json",
            "vscode/settings.json",
            "vscode/keybindings.json",
            "vscode/snippets/x.json",
            "home/.codex/config.toml",
        ] {
            assert!(z.contains_key(n), "{n}");
        }
    }

    #[test]
    fn export_carries_rules_when_present() {
        let with = run_over(
            "rules",
            &files_of(&[(".claude/rules/style.md", "Tabs.\n"), EXT_EMPTY]),
            false,
            &nonpm(),
        );
        assert!(read_zip(&with.zip).contains_key("claude/rules/style.md"));
        let without = run_over("norules", &files_of(&[EXT_EMPTY]), false, &nonpm());
        assert!(!read_zip(&without.zip).keys().any(|k| k.contains("rules")));
    }

    #[test]
    fn export_manifest_names_old_home_history_and_every_project_cwd() {
        let m = run_over(
            "cwds",
            &files_of(&[
                (".claude/projects/C--h/t.jsonl", "{\"cwd\":\"C:\\\\h\"}\n"),
                (".claude/projects/C--m/memory/MEMORY.md", "- m\n"),
                EXT_EMPTY,
            ]),
            true,
            &nonpm(),
        );
        exported(&m);
        let man = manifest_of(&read_zip(&m.zip));
        assert_eq!(man["history"], true);
        assert_eq!(man["projects"]["C--h"], r"C:\h");
        assert!(man["projects"]["C--m"].is_null());
        // without history the history-only project is not exported, nor named
        let m = run_over(
            "cwds2",
            &files_of(&[
                (".claude/projects/C--h/t.jsonl", "{\"cwd\":\"C:\\\\h\"}\n"),
                (".claude/projects/C--m/memory/MEMORY.md", "- m\n"),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        let man = manifest_of(&read_zip(&m.zip));
        assert!(man["projects"].get("C--h").is_none());
    }

    #[test]
    fn export_leaves_out_pre_restore_copies() {
        let m = run_over(
            "prerestore",
            &files_of(&[
                (".claude/CLAUDE.md", "new\n"),
                (".claude/CLAUDE.md.pre-restore", "old\n"),
                (".claude/skills/s/a.md.PRE-RESTORE", "old\n"),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        exported(&m);
        let z = read_zip(&m.zip);
        assert!(!z.keys().any(|k| k.contains("pre-restore")));
        assert!(z.contains_key("claude/CLAUDE.md"));
        // one note in the plan, not a left-out line each
        assert!(exported(&m)["leftOut"].as_array().unwrap().is_empty());
        let d = m.zip.parent().unwrap().to_path_buf();
        let mut c = Collect::default();
        let opts = Options {
            out: m.zip.clone(),
            ..Options::default()
        };
        export(
            &Env::under(&m.home, &d.join("root")),
            &nonpm(),
            &stamp(),
            &opts,
            Mode::Plan,
            &mut c,
        );
        let notes = c.outcome().unwrap()["notes"].to_string();
        assert!(notes.contains("1 file(s) named *.pre-restore"), "{notes}");
    }

    #[test]
    fn export_leaves_own_extension_id_out() {
        let m = run_over(
            "ownext",
            &files_of(&[(
                ".vscode/extensions/extensions.json",
                r#"[{"identifier":{"id":"Redaechan.Chat-Session-Agent-Mk5"}},{"identifier":{"id":"a.b"}}]"#,
            )]),
            false,
            &nonpm(),
        );
        exported(&m);
        assert_eq!(text(&read_zip(&m.zip), "vscode-extensions.txt"), "a.b\r\n");
    }

    #[test]
    fn export_strips_secret_named_env_from_settings_keeping_key_order() {
        let m = run_over(
            "settingsenv",
            &files_of(&[
                (
                    ".claude/settings.json",
                    r#"{"model":"opus","env":{"ANTHROPIC_API_KEY":"abc","KEEP_ME":"1","Gh_Token":"x"},"apiKeyHelper":"python key.py","theme":"dark"}"#,
                ),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        let stripped = stripped_of(&m);
        let z = read_zip(&m.zip);
        let v = json_of(&z, "claude/settings.json");
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["model", "env", "apiKeyHelper", "theme"]);
        assert_eq!(v["env"], json!({"KEEP_ME": "1"}));
        assert_eq!(v["apiKeyHelper"], "python key.py", "a command is no secret");
        assert!(stripped.contains(&(
            "claude/settings.json".into(),
            "env.ANTHROPIC_API_KEY".into()
        )));
        assert!(stripped.contains(&("claude/settings.json".into(), "env.Gh_Token".into())));
        // the manifest says the same
        let man = manifest_of(&z);
        assert_eq!(man["stripped"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn export_keeps_api_key_helper() {
        let m = run_over(
            "helper",
            &files_of(&[
                (
                    ".claude/settings.json",
                    r#"{"apiKeyHelper":"python key.py"}"#,
                ),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        exported(&m);
        // untouched: the same bytes, not a re-serialised copy
        assert_eq!(
            text(&read_zip(&m.zip), "claude/settings.json"),
            r#"{"apiKeyHelper":"python key.py"}"#
        );
        assert!(stripped_of(&m).is_empty());
    }

    #[test]
    fn export_redacts_a_token_inside_settings_json_and_keeps_the_file() {
        let m = run_over(
            "hooktoken",
            &files_of(&[
                (
                    ".claude/settings.json",
                    r#"{"hooks":{"x":[{"command":"curl -H ghp_abcdefghijklmnopqrstuvwxyz0123456789 u"}]},"theme":"dark"}"#,
                ),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        let stripped = stripped_of(&m);
        let v = json_of(&read_zip(&m.zip), "claude/settings.json");
        assert_eq!(v["hooks"]["x"][0]["command"], secrets::MARK);
        assert_eq!(v["theme"], "dark");
        assert_eq!(stripped.len(), 1);
        assert_eq!(stripped[0].1, "hooks.x[0].command");
        // and the plan said so before the run
        let o = exported(&m);
        assert!(o["leftOut"].as_array().unwrap().is_empty());
    }

    #[test]
    fn export_leaves_out_a_file_with_a_token_and_says_which_kind() {
        let m = run_over(
            "tokenfile",
            &files_of(&[
                (
                    ".claude/scripts/deploy.sh",
                    "echo hi\nexport T=ghp_abcdefghijklmnopqrstuvwxyz0123456789\n",
                ),
                (".claude/CLAUDE.md", "keys: AKIAABCDEFGHIJKLMNOP\n"),
                (".claude/memory/m.md", "a clean note\n"),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        let left = exported(&m)["leftOut"].as_array().unwrap().clone();
        let z = read_zip(&m.zip);
        assert!(!z.contains_key("claude/scripts/deploy.sh"));
        assert!(!z.contains_key("claude/CLAUDE.md"));
        assert!(z.contains_key("claude/memory/m.md"));
        let deploy = left
            .iter()
            .find(|l| l["path"] == "claude/scripts/deploy.sh")
            .unwrap();
        let why = deploy["why"].as_str().unwrap();
        assert!(
            why.contains("GitHub token (ghp_)") && why.contains("line 2"),
            "{why}"
        );
        assert_eq!(deploy["flagged"], true);
        // never the hit itself, anywhere in what the export says
        assert!(!m.out.0.iter().any(|l| l.to_string().contains("abcdefghij")));
        let man = manifest_of(&z);
        assert_eq!(man["leftOut"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn export_flagged_file_included_only_when_ticked() {
        let files = files_of(&[
            (
                ".claude/scripts/deploy.sh",
                "T=ghp_abcdefghijklmnopqrstuvwxyz0123456789\n",
            ),
            EXT_EMPTY,
        ]);
        let ticked = run_full(
            "included",
            &files,
            &[],
            |o| o.include = vec!["claude/scripts/deploy.sh".into()],
            &nonpm(),
        );
        let z = read_zip(&ticked.zip);
        assert_eq!(
            text(&z, "claude/scripts/deploy.sh"),
            "T=ghp_abcdefghijklmnopqrstuvwxyz0123456789\n"
        );
        let man = manifest_of(&z);
        assert_eq!(man["leftOut"][0]["path"], "claude/scripts/deploy.sh");
        assert_eq!(man["leftOut"][0]["included"], true);
        // a tick of another path changes nothing, and is another plan
        let other = run_full(
            "notincluded",
            &files,
            &[],
            |o| o.include = vec!["claude/scripts/other.sh".into()],
            &nonpm(),
        );
        assert!(!read_zip(&other.zip).contains_key("claude/scripts/deploy.sh"));
    }

    #[test]
    fn export_sk_pattern_needs_a_boundary_and_a_digit() {
        let m = run_over(
            "skpattern",
            &files_of(&[
                (".claude/scripts/ok.sh", "name=disk-cleanup_scheduler_job\n"),
                (".claude/scripts/bad.sh", "k=sk-abcdefghij0123456789abcd\n"),
                (
                    ".claude/scripts/word.sh",
                    "k=desk-abcdefghij0123456789abcd\n",
                ),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        exported(&m);
        let z = read_zip(&m.zip);
        assert!(z.contains_key("claude/scripts/ok.sh"));
        assert!(z.contains_key("claude/scripts/word.sh"));
        assert!(!z.contains_key("claude/scripts/bad.sh"));
    }

    #[test]
    fn export_takes_mcp_servers_alone_from_claude_json() {
        let m = run_full(
            "mcp",
            &files_of(&[
                (
                    ".claude.json",
                    r#"{"userID":"u","projects":{"C:/x":{}},"mcpServers":{"fs":{"command":"npx","args":["-y","fs-server"]}}}"#,
                ),
                EXT_EMPTY,
            ]),
            &[],
            |_| {},
            &nonpm(),
        );
        exported(&m);
        let z = read_zip(&m.zip);
        let v = json_of(&z, "claude-mcp.json");
        assert_eq!(
            v,
            json!({"mcpServers":{"fs":{"command":"npx","args":["-y","fs-server"]}}})
        );
        assert!(
            !z.values()
                .any(|b| String::from_utf8_lossy(b).contains("userID"))
        );
    }

    #[test]
    fn export_strips_secret_in_mcp_args_url_and_marketplace_source() {
        let claude = Fake::new(&["claude"])
            .reply(
                "claude",
                Ran {
                    code: Some(0),
                    stdout: r#"[{"name":"m","source":"git","url":"https://u:pw@host/x.git"}]"#
                        .into(),
                    ..Ran::default()
                },
            )
            .reply(
                "claude",
                Ran {
                    code: Some(0),
                    stdout: "[]".into(),
                    ..Ran::default()
                },
            )
            .reply(
                "claude",
                Ran {
                    code: Some(0),
                    stdout: r#"[{"name":"m","source":"git","url":"https://u:pw@host/x.git"}]"#
                        .into(),
                    ..Ran::default()
                },
            )
            .reply(
                "claude",
                Ran {
                    code: Some(0),
                    stdout: "[]".into(),
                    ..Ran::default()
                },
            );
        let m = run_full(
            "mcpsecrets",
            &files_of(&[
                (
                    ".claude.json",
                    r#"{"mcpServers":{"s":{"command":"x","args":["--api-key=abc","--token","def","--name","keep"],"url":"https://h/p?api_key=zzz&q=1","env":{"MY_SECRET":"s","OK":"1"},"headers":{"Authorization":"Bearer b"}}}}"#,
                ),
                EXT_EMPTY,
            ]),
            &[],
            |_| {},
            &claude,
        );
        let stripped = stripped_of(&m);
        let z = read_zip(&m.zip);
        let s = &json_of(&z, "claude-mcp.json")["mcpServers"]["s"];
        assert_eq!(s["env"], json!({"OK": "1"}));
        assert_eq!(s["headers"], json!({}));
        assert_eq!(s["args"], json!(["--name", "keep"]));
        assert_eq!(s["url"], "https://h/p?q=1");
        assert!(stripped.iter().any(|(p, _)| p == "claude-mcp.json"));
        // the marketplace whose url holds a password: redacted in the list
        let p = json_of(&z, "claude-plugins.json");
        assert_eq!(p["marketplaces"][0]["url"], secrets::MARK);
        assert!(stripped.contains(&("claude-plugins.json".into(), "marketplaces[0].url".into())));
    }

    #[test]
    fn export_scans_the_generated_json() {
        let m = run_full(
            "genscan",
            &files_of(&[
                (
                    ".claude.json",
                    r#"{"mcpServers":{"s":{"command":"x ghp_abcdefghijklmnopqrstuvwxyz0123456789"}}}"#,
                ),
                EXT_EMPTY,
            ]),
            &[(
                "data/setup/choices.json",
                r#"{"format":1,"notes":"token xoxb-1234-abcd"}"#,
            )],
            |_| {},
            &nonpm(),
        );
        let stripped = stripped_of(&m);
        let z = read_zip(&m.zip);
        assert_eq!(
            json_of(&z, "claude-mcp.json")["mcpServers"]["s"]["command"],
            secrets::MARK
        );
        assert_eq!(
            json_of(&z, "chat-manager/choices.json")["notes"],
            secrets::MARK
        );
        assert!(
            stripped
                .iter()
                .any(|(p, _)| p == "chat-manager/choices.json")
        );
    }

    #[test]
    fn export_config_takes_only_portable_keys() {
        let m = run_full(
            "cfgportable",
            &files_of(&[EXT_EMPTY]),
            &[(
                "data/config.json",
                r#"{"autoContinue":true,"quietHours":"22-7","overlay":{"width":400,"panel":"x"},"permit":{"on":true,"private":1},"unknownThing":5}"#,
            )],
            |_| {},
            &nonpm(),
        );
        exported(&m);
        let v = json_of(&read_zip(&m.zip), "chat-manager/config.json");
        assert_eq!(
            v,
            json!({"autoContinue":true,"quietHours":"22-7","permit":{"on":true},"overlay":{"width":400}})
        );
    }

    #[test]
    fn export_config_drops_join_reply_protected_and_step_powershell() {
        let m = run_full(
            "cfgdrop",
            &files_of(&[EXT_EMPTY]),
            &[(
                "data/config.json",
                r#"{"join":{"url":"u"},"reply":{"x":1},"autoContinue":{"value":"blob","protected":true},"overlay":{"stepPowerShell":"C:\\p\\pwsh.exe","width":300}}"#,
            )],
            |_| {},
            &nonpm(),
        );
        let stripped = stripped_of(&m);
        let v = json_of(&read_zip(&m.zip), "chat-manager/config.json");
        assert_eq!(v, json!({"overlay":{"width":300}}));
        for k in ["join", "reply", "overlay.stepPowerShell", "autoContinue"] {
            assert!(
                stripped.contains(&("chat-manager/config.json".into(), k.into())),
                "{k}: {stripped:?}"
            );
        }
    }

    #[test]
    fn export_carries_choices_without_the_history_folder_and_the_tools_as_winget_json() {
        let m = run_full(
            "choices",
            &files_of(&[EXT_EMPTY]),
            &[(
                "data/setup/choices.json",
                r#"{"format":1,"tokenSaver":"warn","privacy":["location"],"tools":[{"id":"Microsoft.PowerShell","source":"winget","args":["--location","C:\\pwsh7"]},{"id":"9NBLGGH4NNS1","source":"msstore","args":[]}],"history":{"dir":"E:\\bk","daily":true,"fileHistory":false}}"#,
            )],
            |_| {},
            &nonpm(),
        );
        exported(&m);
        let z = read_zip(&m.zip);
        let c = json_of(&z, "chat-manager/choices.json");
        assert_eq!(c["tokenSaver"], "warn");
        assert_eq!(c["privacy"], json!(["location"]));
        assert_eq!(c["history"]["daily"], true);
        assert!(!c["history"].as_object().unwrap().contains_key("dir"));
        let w = json_of(&z, "winget.json");
        let sources = w["Sources"].as_array().unwrap();
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0]["SourceDetails"]["Name"], "winget");
        assert_eq!(
            sources[0]["Packages"][0]["PackageIdentifier"],
            "Microsoft.PowerShell"
        );
        assert_eq!(
            sources[0]["Packages"][0]["Args"],
            json!(["--location", r"C:\pwsh7"])
        );
        assert_eq!(sources[1]["SourceDetails"]["Name"], "msstore");
    }

    #[test]
    fn export_plugins_skip_builtins_own_and_local_marketplaces() {
        let list = || {
            Ran {
                code: Some(0),
                stdout: r#"[{"name":"keep","source":"github","repo":"o/r","installLocation":"C:\\x"},{"name":"chatq-local","source":"directory","path":"C:\\t"},{"name":"mine","source":"directory","path":"C:\\m"}]"#.into(),
                ..Ran::default()
            }
        };
        let plugs = || {
            Ran {
                code: Some(0),
                stdout: r#"[{"id":"a@keep","version":"1.0","enabled":false,"scope":"user"},{"id":"chatq-ask@chatq-local","enabled":true,"scope":"user"},{"id":"x@builtin"},{"id":"b@mine","scope":"user"},{"id":"c@keep","scope":"project"}]"#.into(),
                ..Ran::default()
            }
        };
        let claude = Fake::new(&["claude"])
            .reply("claude", list())
            .reply("claude", plugs())
            .reply("claude", list())
            .reply("claude", plugs());
        let m = run_over("plugins", &files_of(&[EXT_EMPTY]), false, &claude);
        let left = exported(&m)["leftOut"].to_string();
        let v = json_of(&read_zip(&m.zip), "claude-plugins.json");
        assert_eq!(
            v,
            json!({
                "marketplaces": [{"name":"keep","source":"github","repo":"o/r"}],
                "plugins": [{"id":"a@keep","version":"1.0","enabled":false,"scope":"user"}]
            })
        );
        assert!(
            left.contains("marketplace mine") && left.contains("plugin b@mine"),
            "{left}"
        );
        assert_eq!(
            claude.lines()[..2],
            [
                "claude plugin marketplace list --json",
                "claude plugin list --json"
            ]
        );
    }

    #[test]
    fn export_without_claude_says_so_and_writes_no_plugin_list() {
        let m = run_over("noclaude", &files_of(&[EXT_EMPTY]), false, &nonpm());
        exported(&m);
        assert!(!read_zip(&m.zip).contains_key("claude-plugins.json"));
    }

    #[test]
    fn export_strips_chatq_and_local_marketplaces_from_settings() {
        let m = run_over(
            "settingsplugins",
            &files_of(&[
                (
                    ".claude/settings.json",
                    r#"{"enabledPlugins":{"chatq-ask@chatq-local":true,"a@keep":true},"extraKnownMarketplaces":{"chatq-local":{"source":{"source":"directory","path":"C:\\t"}},"keep":{"source":{"source":"github","repo":"o/r"}},"mine":{"source":{"source":"directory","path":"C:\\m"}}}}"#,
                ),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        let stripped = stripped_of(&m);
        let v = json_of(&read_zip(&m.zip), "claude/settings.json");
        assert_eq!(v["enabledPlugins"], json!({"a@keep": true}));
        let k: Vec<&str> = v["extraKnownMarketplaces"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(k, ["keep"]);
        assert_eq!(stripped.len(), 3);
    }

    #[test]
    fn export_strips_vscode_claude_code_environment_variables() {
        let m = run_over(
            "vscodeenv",
            &files_of(&[
                (".vscode/extensions/extensions.json", "[]\n"),
                (
                    "AppData/Roaming/Code/User/settings.json",
                    "{\n  // keep this comment\n  \"claudeCode.environmentVariables\": [\n    {\"name\": \"ANTHROPIC_AUTH_TOKEN\", \"value\": \"abc\"},\n    {\"name\": \"EDITOR\", \"value\": \"code\"}\n  ],\n  \"terminal.integrated.env.windows\": {\"MY_PASSWORD\": \"p\", \"X\": \"1\"},\n  \"editor.fontSize\": 14,\n}\n",
                ),
            ]),
            false,
            &nonpm(),
        );
        let stripped = stripped_of(&m);
        let t = text(&read_zip(&m.zip), "vscode/settings.json");
        assert!(t.contains("// keep this comment"));
        assert!(t.contains("\"name\": \"ANTHROPIC_AUTH_TOKEN\""));
        assert!(!t.contains("abc") && !t.contains("\"p\""), "{t}");
        assert!(t.contains("\"value\": \"code\"") && t.contains("\"X\": \"1\""));
        assert!(t.contains("\"editor.fontSize\": 14,\n}"), "{t}");
        assert!(stripped.iter().all(|(p, _)| p == "vscode/settings.json"));
        assert_eq!(stripped.len(), 2);
    }

    #[test]
    fn export_strips_codex_toml_env_and_bearer_token() {
        let m = run_over(
            "codextoml",
            &files_of(&[
                (
                    ".codex/config.toml",
                    "model = \"o3\"\n# a comment\n[mcp_servers.x]\ncommand = \"npx\"\nbearer_token = \"abc\"\n[mcp_servers.x.env]\nAPI_KEY = \"k\"\nPLAIN = \"1\"\n",
                ),
                EXT_EMPTY,
            ]),
            false,
            &nonpm(),
        );
        let stripped = stripped_of(&m);
        let t = text(&read_zip(&m.zip), "home/.codex/config.toml");
        assert!(
            t.contains("# a comment")
                && t.contains("PLAIN = \"1\"")
                && t.contains("command = \"npx\"")
        );
        assert!(!t.contains("\"abc\"") && !t.contains("\"k\""), "{t}");
        assert_eq!(stripped.len(), 2);
    }

    #[test]
    fn export_writes_import_cmd_crlf_the_exe_and_its_notices() {
        let d = scratch("export", "launcher-exe");
        fs::write(d.join("chatq-overlay.exe"), b"MZ not a real exe").unwrap();
        fs::write(d.join("THIRD-PARTY-NOTICES.html"), b"<html>notices</html>").unwrap();
        let exe = d.join("chatq-overlay.exe");
        let m = run_full(
            "launcher",
            &files_of(&[EXT_EMPTY]),
            &[],
            |o| o.exe = Some(exe.clone()),
            &nonpm(),
        );
        exported(&m);
        let z = read_zip(&m.zip);
        let cmd = text(&z, "Import.cmd");
        assert!(cmd.starts_with("@echo off\r\n"));
        assert!(!cmd.replace("\r\n", "").contains('\n'), "a bare LF");
        assert!(cmd.contains("--settings import \"%~dp0.\" %*"));
        assert_eq!(z["chatq-overlay.exe"], b"MZ not a real exe");
        assert_eq!(z["THIRD-PARTY-NOTICES.html"], b"<html>notices</html>");
        let readme = text(&z, "README.txt");
        assert!(readme.contains("Import.cmd") && readme.contains("no chat history"));
        // nothing of it without an exe: the script's layout stays what it was
        let bare = run_over("nolauncher", &files_of(&[EXT_EMPTY]), false, &nonpm());
        let names: Vec<_> = read_zip(&bare.zip).into_keys().collect();
        assert!(!names.iter().any(|n| n == "Import.cmd" || n == "README.txt"));
    }

    #[test]
    fn export_does_not_scan_transcripts_or_big_or_binary_files() {
        // varied lines: a run of one letter would be refused as a zip bomb
        let mut big: String = (0..300_000u64)
            .map(|i| format!("line {i} {}\n", i.wrapping_mul(2_654_435_761) % 1_000_003))
            .collect();
        assert!(big.len() > 4 * 1024 * 1024);
        big.push_str("ghp_abcdefghijklmnopqrstuvwxyz0123456789\n");
        let m = run_over(
            "unscanned",
            &files_of(&[
                (
                    ".claude/projects/C--a/t.jsonl",
                    "{\"cwd\":\"C:\\\\a\",\"text\":\"ghp_abcdefghijklmnopqrstuvwxyz0123456789\"}\n",
                ),
                (".claude/projects/C--a/memory/m.md", "clean\n"),
                (".claude/scripts/big.txt", &big),
                EXT_EMPTY,
            ]),
            true,
            &nonpm(),
        );
        let o = exported(&m);
        let z = read_zip(&m.zip);
        assert!(z.contains_key("claude/projects/C--a/t.jsonl"));
        assert!(z.contains_key("claude/scripts/big.txt"));
        assert!(o["leftOut"].as_array().unwrap().is_empty());
    }
}
