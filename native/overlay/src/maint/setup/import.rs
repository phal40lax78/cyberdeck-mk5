// Import, at parity with `VSCode_init.py`'s restore() (docs/maintenance-spec.md
// 5.2): the plan (plan.rs) answers `Mode::Plan` and writes nothing;
// `Mode::Run` builds it again, refuses while VS Code or `claude` runs, refuses
// with `changed` when its id is not the one given, and then does the work in
// the spec's order (5.2.3), each step's failure a line of the outcome and
// never the end of the import (D7, D8):
//
//   1. the backup folder (backups.rs)       2. tools, through the runner
//   3. Claude's items                       4. each project, its key mapped
//   5. VS Code's files, the home's files    6. the home path rewritten
//   7. extensions, npm globals              8. marketplaces and plugins
//   9. MCP servers                          10. Chat Manager's settings
//   11. privacy and update values           12. what is left for the user
//
// Step 11 (apply.rs `write_ticked`, step 4.4): each ticked item that does not
// stand yet is written, the user items here and the machine items in one
// elevated child, the old values going into this import's own backup.json.
// Every write goes through the [Gear] the caller hands in; a test's is a table
// and a log. A saver mode the zip carries is saved in `choices.json` with
// step 10's choices and switched on after them (saver.rs `set`, in this
// process, through the Gear's plugin step): the mode kept and the plugin put
// as it says, or a line of `failed`, step `saver`, when the step is refused.
// Not wired to a command line either: the verb and its `--map` words come with the window (2.6) that
// calls it.
//
// A file is never written through a junction or a symbolic link, and a
// read-only target has its flag cleared for the write and set back (D25).

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use chatq_core::setupchoices;
use serde_json::{Value, json};

use super::apply::{self, Gear};
use super::backups::{Backup, Was, set_mtime};
use super::export::{Mode, Stamp};
use super::plan::{self, Ctx, Install, Plan, Source};
use super::{cmconfig, merge, plugins, switches};
use crate::maint::env::{Env, Procs, blocked_words, refreshed_path};
use crate::maint::hook::saver;
use crate::maint::out::{self, Sink};
use crate::maint::run::{Cmd, Ran, Runner};

/// How many files go by between two progress lines.
const PROGRESS_EVERY: u64 = 50;

/// The words of a `--map` that is not `OLD=NEW`, the script's.
pub const MAP_USAGE: &str = "--map needs OLD=NEW, e.g. --map=D:/Workspace=C:/_Workspace";

/// `setup import`'s options. `src` is the zip or the extracted folder; `maps`
/// are the `--map`s in the order given; `pick` the ids ticked (None: the
/// plan's own ticks) and `root_by` how the root was found (spec 4.2).
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub src: PathBuf,
    pub maps: Vec<(String, String)>,
    pub pick: Option<Vec<String>>,
    pub root_by: String,
}

/// One `--map`'s value: exactly one `=`, else usage (spec 5.2.4).
pub fn parse_map(value: &str) -> Result<(String, String), String> {
    let mut parts = value.split('=');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(old), Some(new), None) => Ok((old.to_string(), new.to_string())),
        _ => Err(MAP_USAGE.to_string()),
    }
}

/// Every map of a command line: `--map=OLD=NEW` and `--map OLD=NEW` alike.
#[cfg(test)]
pub fn parse_maps(args: &[String]) -> Result<Vec<(String, String)>, String> {
    let mut maps = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if let Some(v) = a.strip_prefix("--map=") {
            maps.push(parse_map(v)?);
        } else if a == "--map" {
            maps.push(parse_map(it.next().ok_or(MAP_USAGE)?)?);
        }
    }
    Ok(maps)
}

/// The PATH the installers just changed, for [Runner::set_path]: what
/// `refresh_path()` of the script reads from the registry.
pub fn real_refresh() -> Option<OsString> {
    Some(refreshed_path(
        &std::env::var_os("PATH").unwrap_or_default(),
    ))
}

/// What the steps say that is no progress: lines for the user, the things
/// that failed (each `{step, what, why}`), the installs not done and their
/// to-do lines, and the files kept for being newer.
#[derive(Default)]
struct Acc {
    notes: Vec<String>,
    failed: Vec<Value>,
    not_done: Vec<Value>,
    todo: Vec<String>,
    kept: u64,
    /// each privacy item Import wrote, as an Apply's outcome says it
    privacy: Vec<Value>,
}

fn failure(step: &str, what: &str, why: &str) -> Value {
    json!({"step": step, "what": what, "why": why})
}

/// What a command that did not succeed says, for `failed`.
fn why_not(r: &Ran, timed_out: &str, failed: &str) -> String {
    if r.timed_out {
        timed_out.to_string()
    } else {
        format!(
            "{failed} (exit {})",
            r.code.map_or("none".to_string(), |c| c.to_string())
        )
    }
}

/// The installs of a kind that are ticked and that can be done.
fn ticked<'a>(plan: &'a Plan, kind: &str) -> Vec<&'a Install> {
    plan.installs
        .iter()
        .filter(|i| i.kind == kind && i.pick && i.skip.is_none())
        .collect()
}

/// Step 2: the tools. `Err` of the runner (no winget) skips the step with a
/// line; between packages `data/setup/stop` ends it.
fn tools(
    env: &Env,
    runner: &dyn Runner,
    refresh: &dyn Fn() -> Option<OsString>,
    plan: &Plan,
    backup: &mut Backup,
    sink: &mut dyn Sink,
    acc: &mut Acc,
) {
    let winget = ticked(plan, "winget");
    if winget.is_empty() {
        return;
    }
    if runner.find("winget").is_none() {
        acc.notes.push("winget was not found, so no tool was installed. Update 'App Installer' from the Microsoft Store, then import again for the tools.".into());
        return;
    }
    let stop = env.setup_dir().join("stop");
    let of = winget.len() as u64;
    for (n, ins) in winget.iter().enumerate() {
        if stop.exists() {
            acc.notes.push(format!(
                "The installs were stopped at your request before {}.",
                ins.what
            ));
            break;
        }
        sink.emit(out::step_item("winget", &ins.what, n as u64 + 1, of));
        match runner.run(&ins.cmd) {
            // an installed package is upgraded, or skipped when current
            Ok(r) if r.ok() || r.stdout.to_lowercase().contains("already installed") => {
                backup.installs.push(ins.id.clone());
            }
            Ok(r) => acc.failed.push(failure(
                "winget",
                &ins.what,
                &format!(
                    "{}; install it by hand.",
                    why_not(&r, "timed out", "failed")
                ),
            )),
            Err(e) => acc
                .failed
                .push(failure("winget", &ins.what, &e.to_string())),
        }
    }
    if let Some(path) = refresh() {
        runner.set_path(path);
    }
}

/// Step 7, one kind: the extensions or the npm globals, each install by its
/// own command. No program: a line, as the script prints.
fn list_installs(
    runner: &dyn Runner,
    plan: &Plan,
    kind: &str,
    program: &str,
    missing: &str,
    sink: &mut dyn Sink,
    acc: &mut Acc,
) {
    let wanted = ticked(plan, kind);
    if wanted.is_empty() {
        return;
    }
    if runner.find(program).is_none() {
        acc.notes.push(missing.to_string());
        return;
    }
    let of = wanted.len() as u64;
    for (n, ins) in wanted.iter().enumerate() {
        sink.emit(out::step_item(kind, &ins.what, n as u64 + 1, of));
        match runner.run(&ins.cmd) {
            Ok(r) if r.ok() => {}
            Ok(r) => acc.failed.push(failure(
                kind,
                &ins.what,
                &why_not(&r, "timed out", "failed"),
            )),
            Err(e) => acc.failed.push(failure(kind, &ins.what, &e.to_string())),
        }
    }
}

/// Whether `target`, or a folder of it below `home`, is a symbolic link or a
/// junction (D25).
pub(super) fn link_in_way(home: &Path, target: &Path) -> bool {
    let is_link = |p: &Path| fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
    if !target.starts_with(home) {
        return is_link(target);
    }
    target.ancestors().take_while(|p| *p != home).any(is_link)
}

/// A read-only file made writable (D25); true when it was read-only.
///
/// `set_readonly(false)` clears the one read-only attribute of a Windows
/// file, which is all this product runs on; the Unix meaning (everyone may
/// write) does not apply.
#[allow(clippy::permissions_set_readonly_false)]
pub(super) fn clear_read_only(path: &Path) -> io::Result<bool> {
    let Ok(m) = fs::metadata(path) else {
        return Ok(false);
    };
    if !m.permissions().readonly() {
        return Ok(false);
    }
    let mut p = m.permissions();
    p.set_readonly(false);
    fs::set_permissions(path, p)?;
    Ok(true)
}

pub(super) fn set_read_only(path: &Path) -> io::Result<()> {
    let mut p = fs::metadata(path)?.permissions();
    p.set_readonly(true);
    fs::set_permissions(path, p)
}

/// JSON of a file's bytes, a BOM allowed.
fn json_bytes(bytes: &[u8]) -> Option<Value> {
    serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)).ok()
}

/// One file written (steps 3 to 5): the file already there copied into the
/// backup folder first, a MEMORY.md merged, Claude's settings.json merged with
/// this PC's plugin entries, the rest copied over; the home path rewritten in
/// its text when the plan counted it (step 6); the zip's modified time on it.
fn write_row(
    env: &Env,
    src: &mut Source,
    backup: &mut Backup,
    row: &plan::Row,
    plan: &Plan,
) -> io::Result<Was> {
    if link_in_way(&env.home, &row.target) {
        return Err(io::Error::other(
            "it is a link, or in one; not written through",
        ));
    }
    if let Some(dir) = row.target.parent() {
        fs::create_dir_all(dir)?;
    }
    let existing = row.target.exists();
    let copy = if existing {
        Some(backup.keep(&row.target)?)
    } else {
        None
    };
    let read_only = existing && clear_read_only(&row.target)?;
    let mut was = if existing { Was::Replace } else { Was::New };

    let written = (|| -> io::Result<()> {
        let mut merged: Option<String> = None;
        if existing {
            let name = row.target.file_name().and_then(|n| n.to_str());
            let is_settings = row.target == env.claude.join("settings.json");
            if name == Some("MEMORY.md") || is_settings {
                let theirs = src.read(row.src)?;
                let mine = fs::read(&row.target)?;
                if name == Some("MEMORY.md") {
                    if let (Ok(t), Ok(m)) =
                        (std::str::from_utf8(&theirs), std::str::from_utf8(&mine))
                    {
                        merged = Some(merge::merge_memory(m, t));
                        was = Was::Merge;
                    }
                } else if let (Some(t), Some(m)) = (json_bytes(&theirs), json_bytes(&mine))
                    && let Some(v) = plugins::merge_settings(&m, &t)
                {
                    merged = Some(chatq_core::json::to_pretty(&v) + "\n");
                    was = Was::Merge;
                }
            }
        }
        match merged {
            Some(text) => fs::write(&row.target, text)?,
            None => src.copy_to(row.src, &row.target)?,
        }
        if row.rewrite > 0
            && let Some(text) = fs::read(&row.target)
                .ok()
                .and_then(|b| String::from_utf8(b).ok())
        {
            let (new, n) = merge::rewrite_home(&text, &plan.old_home, &plan.home);
            if n > 0 {
                fs::write(&row.target, new)?;
            }
        }
        if let Some(t) = row.unix {
            let _ = set_mtime(&row.target, t);
        }
        Ok(())
    })();
    if read_only {
        let _ = set_read_only(&row.target);
    }
    written?;
    backup.record(&row.target, was, copy);
    Ok(was)
}

/// Steps 8 and 9: the marketplaces, the plugins and the MCP servers, each by
/// its own `claude` command. A plugin whose install asks to be confirmed is
/// not installed and is listed with its command.
fn claude_installs(
    runner: &dyn Runner,
    plan: &Plan,
    backup: &mut Backup,
    sink: &mut dyn Sink,
    acc: &mut Acc,
) {
    let wanted: Vec<&Install> = plan
        .installs
        .iter()
        .filter(|i| i.pick && matches!(i.kind, "marketplace" | "plugin" | "mcp"))
        .collect();
    if wanted.is_empty() {
        return;
    }
    if runner.find("claude").is_none() {
        acc.notes.push("claude was not found, so no marketplace, plugin or MCP server was added. Install Claude Code, then import again for them.".into());
        return;
    }
    let of = wanted.len() as u64;
    for (n, ins) in wanted.iter().enumerate() {
        if let Some(why) = &ins.skip {
            acc.not_done.push(json!({"id": ins.id, "why": why}));
            continue;
        }
        sink.emit(out::step_item(ins.kind, &ins.what, n as u64 + 1, of));
        let r = match runner.run(&ins.cmd) {
            Ok(r) => r,
            Err(e) => {
                acc.failed
                    .push(failure(ins.kind, &ins.what, &e.to_string()));
                continue;
            }
        };
        let shown = if ins.kind == "plugin" {
            plugins::needs_ok(&r.stdout).or_else(|| plugins::needs_ok(&r.stderr))
        } else {
            None
        };
        if let Some(cmd) = shown {
            acc.not_done
                .push(json!({"id": ins.id, "why": "needs your OK", "command": cmd}));
            acc.todo.push(format!(
                "Install {} in Claude Code by hand: it asks you to confirm `{cmd}`.",
                ins.what
            ));
        } else if r.ok() {
            backup.installs.push(ins.id.clone());
            if ins.disable_after {
                let off = Cmd::new("claude", &["plugin", "disable", &ins.what])
                    .timeout(std::time::Duration::from_secs(60));
                if !runner.run(&off).is_ok_and(|r| r.ok()) {
                    acc.notes.push(format!(
                        "{} was installed but could not be disabled again; disable it in Claude Code.",
                        ins.what
                    ));
                }
            }
        } else {
            acc.failed.push(failure(
                ins.kind,
                &ins.what,
                &why_not(&r, "timed out", "failed"),
            ));
        }
    }
}

/// Step 10: the ticked keys of the zip's config merged into `data/config.json`
/// (read again just before the write), and the zip's choices into
/// `data/setup/choices.json`; each file copied into the backup folder first.
fn chat_manager(
    env: &Env,
    gear: &Gear,
    plan: &Plan,
    backup: &mut Backup,
    sink: &mut dyn Sink,
    acc: &mut Acc,
) {
    let cm = &plan.chat_manager;
    if !cm.installed {
        return;
    }
    let keys: Vec<_> = cm.keys.iter().filter(|(_, on)| *on).collect();
    if !keys.is_empty() {
        let path = env.paths().config();
        let existing = path.is_file();
        let mut cfg = if existing {
            fs::read(&path).ok().and_then(|b| json_bytes(&b))
        } else {
            Some(json!({}))
        };
        match cfg.as_mut() {
            None => acc.failed.push(failure(
                "config",
                &path.to_string_lossy(),
                "it is not valid JSON, so its settings were not merged",
            )),
            Some(cfg) => {
                for (k, _) in &keys {
                    cmconfig::set(cfg, &k.key, k.zip.clone());
                }
                let result = (|| -> io::Result<()> {
                    let copy = if existing {
                        Some(backup.keep(&path)?)
                    } else {
                        None
                    };
                    chatq_core::fsx::save_private(
                        &path,
                        &(chatq_core::json::to_pretty(cfg) + "\n"),
                    )?;
                    backup.record(&path, if existing { Was::Merge } else { Was::New }, copy);
                    Ok(())
                })();
                if let Err(e) = result {
                    acc.failed
                        .push(failure("config", &path.to_string_lossy(), &e.to_string()));
                }
            }
        }
    }
    let Some(theirs) = &cm.choices else { return };
    let path = env.setup_dir().join("choices.json");
    let existing = path.is_file();
    let ids: Vec<&str> = plan
        .privacy
        .iter()
        .filter(|(_, on)| *on)
        .map(|(i, _)| i.id)
        .collect();
    let result = (|| -> io::Result<()> {
        let copy = if existing {
            Some(backup.keep(&path)?)
        } else {
            None
        };
        setupchoices::update(&path, |mine| {
            for id in &ids {
                if !mine.privacy.iter().any(|p| p == id) {
                    mine.privacy.push((*id).to_string());
                }
            }
            for t in &theirs.tools {
                if !mine.tools.iter().any(|m| m.id == t.id) {
                    mine.tools.push(t.clone());
                }
            }
            if !theirs.notes.is_empty() && !mine.notes.contains(&theirs.notes) {
                if !mine.notes.is_empty() {
                    mine.notes.push('\n');
                }
                mine.notes.push_str(&theirs.notes);
            }
            if theirs.token_saver != "off" {
                mine.token_saver = theirs.token_saver.clone();
            }
            mine.update_policy |= theirs.update_policy;
        })?;
        backup.record(&path, if existing { Was::Merge } else { Was::New }, copy);
        Ok(())
    })();
    match result {
        Ok(()) if theirs.token_saver != "off" => {
            // spec 5.2.3 step 10: the switch, in this process, after the choice
            let o = saver::set(env, &theirs.token_saver, gear.plugin, sink);
            if o["outcome"] == "saver" {
                acc.notes.push(saver::words(&o));
            } else {
                acc.failed.push(failure(
                    "saver",
                    "tokenSaver",
                    o["error"].as_str().unwrap_or("the switch was refused"),
                ));
            }
        }
        Ok(()) => {}
        Err(e) => acc
            .failed
            .push(failure("choices", &path.to_string_lossy(), &e.to_string())),
    }
}

/// Step 10, the off-files (spec 12.7): the hooks and MCP servers the zip
/// switched off, merged into this root's `data/setup/` by entry, this PC's
/// kept; each file copied into the backup folder first. Read again just before
/// the write; a file here that is not valid is a failure, never overwritten.
fn off_files(env: &Env, plan: &Plan, backup: &mut Backup, acc: &mut Acc) {
    let cm = &plan.chat_manager;
    if !cm.installed {
        return;
    }
    let files = [
        (
            "hooks",
            &cm.hooks_off,
            switches::hooks_off_path(env),
            &cm.new_hooks,
        ),
        (
            "servers",
            &cm.mcp_off,
            switches::mcp_off_path(env),
            &cm.new_mcp,
        ),
    ];
    for (key, theirs, path, added) in files {
        let Some(theirs) = theirs else { continue };
        if added.is_empty() {
            continue;
        }
        let mine = match switches::read_off(&path, key) {
            Ok(m) => m,
            Err(why) => {
                acc.failed
                    .push(failure("off-files", &path.to_string_lossy(), &why));
                continue;
            }
        };
        let (merged, now) = switches::merge_off(&mine.doc, theirs, key);
        let result = (|| -> io::Result<()> {
            let existing = mine.text.is_some();
            let copy = if existing {
                Some(backup.keep(&path)?)
            } else {
                None
            };
            chatq_core::fsx::save_text(&path, &switches::off_text(&merged))?;
            backup.record(&path, if existing { Was::Merge } else { Was::New }, copy);
            Ok(())
        })();
        match result {
            Ok(()) => acc.notes.push(format!(
                "Switched off, as on the other PC: {} ({}).",
                now.join(", "),
                if key == "hooks" {
                    "hooks"
                } else {
                    "MCP servers"
                }
            )),
            Err(e) => acc.failed.push(failure(
                "off-files",
                &path.to_string_lossy(),
                &e.to_string(),
            )),
        }
    }
}

/// Step 11: the ticked privacy and update items that do not stand yet. A
/// failed item is a line of `failed`, step `privacy`; a declined UAC leaves each
/// machine item so.
#[allow(clippy::too_many_arguments)]
fn privacy_step(
    env: &Env,
    runner: &dyn Runner,
    gear: &Gear,
    stamp: &Stamp,
    plan: &Plan,
    backup: &mut Backup,
    sink: &mut dyn Sink,
    acc: &mut Acc,
) {
    let ticked: Vec<_> = plan
        .privacy
        .iter()
        .filter(|(_, on)| *on)
        .map(|(i, _)| *i)
        .collect();
    if ticked.is_empty() {
        return;
    }
    let now = chrono::DateTime::from_timestamp(stamp.unix, 0).unwrap_or_default();
    let (items, failed) = apply::write_ticked(env, &gear.hands(runner, now), backup, &ticked, sink);
    for f in &failed {
        acc.failed.push(failure(
            "privacy",
            f["id"].as_str().unwrap_or(""),
            f["why"].as_str().unwrap_or(""),
        ));
    }
    acc.privacy = items;
}

#[allow(clippy::too_many_arguments)]
fn run(
    env: &Env,
    runner: &dyn Runner,
    gear: &Gear,
    stamp: &Stamp,
    refresh: &dyn Fn() -> Option<OsString>,
    plan: &Plan,
    src: &mut Source,
    sink: &mut dyn Sink,
) {
    let mut backup = match Backup::begin(env, stamp, &plan.source) {
        Ok(b) => b,
        Err(e) => {
            sink.emit(out::refused(&format!(
                "The backup folder could not be made, so nothing was imported: {e}"
            )));
            return;
        }
    };
    let mut acc = Acc::default();
    // a Stop left over from an import before this one
    let _ = fs::remove_file(env.setup_dir().join("stop"));

    tools(env, runner, refresh, plan, &mut backup, sink, &mut acc);

    let of = plan.rows.len() as u64;
    let mut written = Vec::new();
    let mut counts = [0u64; 3];
    for (n, row) in plan.rows.iter().enumerate() {
        if !row.pick {
            // its group is not ticked
        } else if row.action() == "kept" {
            acc.kept += 1;
        } else {
            match write_row(env, src, &mut backup, row, plan) {
                Ok(was) => {
                    written.push(n);
                    counts[match was {
                        Was::New => 0,
                        Was::Replace => 1,
                        Was::Merge => 2,
                    }] += 1;
                }
                Err(e) => acc.failed.push(failure(
                    "files",
                    &row.target.to_string_lossy(),
                    &e.to_string(),
                )),
            }
        }
        let done = n as u64 + 1;
        if done.is_multiple_of(PROGRESS_EVERY) || done == of {
            sink.emit(out::step("files", done, of));
        }
    }
    let rewrote = plan.settings.is_some_and(|i| written.contains(&i));

    list_installs(
        runner,
        plan,
        "extension",
        "code",
        "VS Code CLI not found; install extensions from vscode-extensions.txt by hand.",
        sink,
        &mut acc,
    );
    list_installs(
        runner,
        plan,
        "npm",
        "npm",
        "npm not found; install the packages in npm-globals.txt by hand.",
        sink,
        &mut acc,
    );
    claude_installs(runner, plan, &mut backup, sink, &mut acc);
    chat_manager(env, gear, plan, &mut backup, sink, &mut acc);
    off_files(env, plan, &mut backup, &mut acc);
    privacy_step(env, runner, gear, stamp, plan, &mut backup, sink, &mut acc);

    // after every write, so Undo does not see Import's own as changes since
    if let Err(e) = backup.write() {
        acc.failed
            .push(failure("backup", "backup.json", &e.to_string()));
    }
    let mut todo = plan.todo.clone();
    todo.append(&mut acc.todo);
    todo.push(format!(
        "The files this import replaced are copied in {}; Undo import puts them back.",
        backup.dir.display()
    ));
    sink.emit(json!({
        "outcome": if acc.failed.is_empty() { "imported" } else { "partly" },
        "source": plan.source,
        "backup": backup.dir.to_string_lossy(),
        "said": plan.said(rewrote),
        "files": {"new": counts[0], "replace": counts[1], "merge": counts[2], "kept": acc.kept},
        "rewrote": rewrote,
        "failed": acc.failed,
        "installsNotDone": acc.not_done,
        "privacy": acc.privacy,
        "notes": acc.notes,
        "todo": todo,
    }));
}

/// `setup import <src>` (spec 5.2): the plan, or the import. `refresh` gives
/// the PATH after the tool installs ([real_refresh]; a test's gives none);
/// `procs` is the process table the refusals read.
#[allow(clippy::too_many_arguments)]
pub fn import(
    env: &Env,
    runner: &dyn Runner,
    procs: &dyn Procs,
    stamp: &Stamp,
    opts: &Options,
    refresh: &dyn Fn() -> Option<OsString>,
    gear: &Gear,
    mode: Mode,
    sink: &mut dyn Sink,
) {
    let mut src = match Source::open(&opts.src) {
        Ok(s) => s,
        Err(e) => {
            sink.emit(out::refused(&e));
            return;
        }
    };
    let ctx = Ctx {
        runner,
        procs,
        maps: &opts.maps,
        pick: opts.pick.as_deref(),
        root_by: &opts.root_by,
    };
    let plan = match plan::build(env, &mut src, &ctx) {
        Ok(p) => p,
        Err(e) => {
            sink.emit(out::refused(&e));
            return;
        }
    };
    match mode {
        Mode::Plan => sink.emit(plan.json()),
        Mode::Run(_) if !plan.blockers.is_empty() => {
            sink.emit(out::refused(&blocked_words(&plan.blockers, "Importing")))
        }
        Mode::Run(given) if given != plan.id => sink.emit(out::changed()),
        Mode::Run(_) => run(env, runner, gear, stamp, refresh, &plan, &mut src, sink),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::env::Table;
    use crate::maint::out::Collect;
    use crate::maint::run::{Fake, Ran};
    use crate::maint::scratch;
    use crate::maint::setup::apply::kit::kit;
    use crate::maint::setup::export::{self, Options as ExportOptions};
    use crate::maint::setup::privacy;
    use std::collections::BTreeMap;
    use std::path::Path;

    fn stamp() -> Stamp {
        Stamp {
            made: "2026-12-11T10:15:00Z".into(),
            unix: 1_796_984_100,
            machine: "NEWPC".into(),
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

    fn put(dir: &Path, rel: &str, text: &str) {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    fn no_refresh() -> Option<OsString> {
        None
    }

    /// Every file under `dir`, `/`-named: path -> text.
    fn tree(dir: &Path) -> BTreeMap<String, String> {
        fn go(dir: &Path, rel: &str, out: &mut BTreeMap<String, String>) {
            let Ok(rd) = fs::read_dir(dir) else { return };
            for e in rd.filter_map(Result::ok) {
                let name = e.file_name().to_string_lossy().into_owned();
                let r = if rel.is_empty() {
                    name
                } else {
                    format!("{rel}/{name}")
                };
                if e.path().is_dir() {
                    go(&e.path(), &r, out);
                } else {
                    out.insert(r, fs::read_to_string(e.path()).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        go(dir, "", &mut out);
        out
    }

    /// (path, size, modified) of every file under `dir`.
    fn stats(dir: &Path) -> Vec<(String, u64, Option<i64>)> {
        fn go(dir: &Path, out: &mut Vec<(String, u64, Option<i64>)>) {
            let Ok(rd) = fs::read_dir(dir) else { return };
            for e in rd.filter_map(Result::ok) {
                // not e.metadata(): a folder listing can hold a stale time on NTFS
                let m = fs::metadata(e.path()).unwrap();
                out.push((
                    e.path().to_string_lossy().into_owned(),
                    m.len(),
                    export::unix_of(&m),
                ));
                if m.is_dir() {
                    go(&e.path(), out);
                }
            }
        }
        let mut out = Vec::new();
        go(dir, &mut out);
        out.sort();
        out
    }

    struct Went {
        plan: Value,
        outcome: Value,
    }

    /// Plan, then run with the plan's id.
    fn go(env: &Env, runner: &dyn Runner, src: &Path, maps: &[(&str, &str)]) -> Went {
        let opts = Options {
            src: src.to_path_buf(),
            maps: maps
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
            ..Options::default()
        };
        go_with(env, runner, &Table(vec![]), &opts)
    }

    /// [go] over a process table and options of the test's own.
    fn go_with(env: &Env, runner: &dyn Runner, procs: &dyn Procs, opts: &Options) -> Went {
        go_kit(env, runner, procs, opts, &kit())
    }

    /// [go_with] over a machine of the test's own (an [apply::kit]).
    fn go_kit(
        env: &Env,
        runner: &dyn Runner,
        procs: &dyn Procs,
        opts: &Options,
        k: &apply::kit::Kit,
    ) -> Went {
        let mut c = Collect::default();
        import(
            env,
            runner,
            procs,
            &stamp(),
            opts,
            &no_refresh,
            &k.gear(),
            Mode::Plan,
            &mut c,
        );
        let plan = c.outcome().unwrap().clone();
        let Some(id) = plan["planId"].as_str() else {
            return Went {
                outcome: plan.clone(),
                plan,
            };
        };
        let mut c = Collect::default();
        import(
            env,
            runner,
            procs,
            &stamp(),
            opts,
            &no_refresh,
            &k.gear(),
            Mode::Run(id),
            &mut c,
        );
        Went {
            plan,
            outcome: c.outcome().unwrap().clone(),
        }
    }

    fn nothing() -> Fake {
        Fake::new(&[])
    }

    // ---- the vector ------------------------------------------------------

    /// Every case of setup-import.json: those without a `by`, D1's (the
    /// backup folder this work keeps where the script leaves `.pre-restore`,
    /// which Undo needs) and D2's (the four-form rewrite): the tree below the
    /// home when it is done, and the facts the script prints.
    #[test]
    fn every_case_of_setup_import() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../vectors/setup-import.json");
        let file: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        let mut checked = 0;
        for (i, case) in file["cases"].as_array().unwrap().iter().enumerate() {
            let by = case.get("by").and_then(Value::as_str);
            if !matches!(by, None | Some("D1" | "D2")) {
                continue;
            }
            checked += 1;
            let label = case["name"].as_str().unwrap();
            let d = scratch("import", &format!("vector{i}"));
            let home_dir = d.join("home");
            let home = home_dir.to_string_lossy().into_owned();
            fs::create_dir_all(&home_dir).unwrap();
            let input = &case["input"];
            let files_of = |v: &Value| -> Vec<(String, String)> {
                v.as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| (expand(k, &home), expand(v.as_str().unwrap(), &home)))
                    .collect()
            };
            let src_dir = d.join("src");
            fs::create_dir_all(&src_dir).unwrap();
            for (rel, text) in files_of(&input["source"]) {
                put(&src_dir, &rel, &text);
            }
            // the manifest, its tokens put back in the same form (in the
            // parsed strings: JSON text would have escaped their backslashes)
            fn walk(v: &Value, home: &str) -> Value {
                match v {
                    Value::String(s) => json!(expand(s, home)),
                    Value::Object(m) => {
                        Value::Object(m.iter().map(|(k, v)| (k.clone(), walk(v, home))).collect())
                    }
                    o => o.clone(),
                }
            }
            let manifest = walk(&input["manifest"], &home);
            put(&src_dir, "manifest.json", &manifest.to_string());
            for (rel, text) in files_of(&input["target"]) {
                put(&home_dir, &rel, &text);
            }
            for dir in input["dirs"].as_array().unwrap() {
                fs::create_dir_all(home_dir.join(dir.as_str().unwrap())).unwrap();
            }
            let maps: Vec<(String, String)> = input["maps"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| {
                    (
                        m[0].as_str().unwrap().to_string(),
                        m[1].as_str().unwrap().to_string(),
                    )
                })
                .collect();
            let maps: Vec<(&str, &str)> = maps.iter().map(|(a, b)| (&a[..], &b[..])).collect();

            let env = Env::under(&home_dir, &d.join("root"));
            let r = go(&env, &nothing(), &src_dir, &maps);
            assert_eq!(r.outcome["outcome"], "imported", "{label}: {}", r.outcome);

            let want = &case["expect"];
            let mut said: Vec<String> = r.outcome["said"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap().to_string())
                .collect();
            said.sort();
            // D2's case names the tree alone
            if let Some(want_said) = want.get("said").and_then(Value::as_array) {
                let mut want_said: Vec<String> = want_said
                    .iter()
                    .map(|s| expand(s.as_str().unwrap(), &home))
                    .collect();
                want_said.sort();
                assert_eq!(said, want_said, "{label}: the printed facts");
            }

            let want_tree: BTreeMap<String, String> =
                files_of(&want["target"]).into_iter().collect();
            assert_eq!(tree(&home_dir), want_tree, "{label}: the tree after");

            if let Some(backed) = want.get("backedUp") {
                let folder = env.backups_dir().join("import-20261211-101500");
                let got = tree(&folder.join("files").join("home"));
                let want_backed: BTreeMap<String, String> = files_of(backed).into_iter().collect();
                assert_eq!(got, want_backed, "{label}: the backup folder's copies");
            }
            // no .pre-restore beside anything
            assert!(
                !tree(&home_dir).keys().any(|k| k.ends_with(".pre-restore")),
                "{label}"
            );
        }
        assert_eq!(checked, 5, "the cases without a by, D1's and D2's");
    }

    // ---- fixtures for the rest ------------------------------------------

    /// An exporting PC (old home) and the zip it makes, in a sandbox.
    struct Pair {
        d: PathBuf,
        old: Env,
        new: Env,
        zip: PathBuf,
    }

    fn pair(name: &str, extra: &[(&str, &str)]) -> Pair {
        let d = scratch("import", name);
        let old_home = d.join("old");
        let new_home = d.join("new");
        fs::create_dir_all(&new_home).unwrap();
        let files = [
            (".claude/CLAUDE.md", "# Rules\n"),
            (".claude/settings.json", "{\n  \"a\": 1\n}\n"),
            (".claude/hooks/g.py", "print('g')\n"),
            (".claude/skills/s/SKILL.md", "a skill\n"),
            (
                ".claude/projects/C--k/memory/MEMORY.md",
                "- [A](a.md) - note\n",
            ),
            (".claude/projects/C--k/memory/a.md", "a\n"),
            ("AppData/Roaming/Code/User/settings.json", "{\"x\": 1}\n"),
            (".codex/config.toml", "telemetry = false\n"),
            (
                ".vscode/extensions/extensions.json",
                "[{\"identifier\":{\"id\":\"a.b\"}},{\"identifier\":{\"id\":\"c.d\"}}]\n",
            ),
        ];
        // `<OLDHOME>` in a file is the exporting PC's home, with slashes
        let old_slash = old_home.to_string_lossy().replace('\\', "/");
        for (rel, text) in files.iter().chain(extra) {
            put(&old_home, rel, &text.replace("<OLDHOME>", &old_slash));
        }
        // a modified time that is no "now": it must come back
        set_mtime(&old_home.join(".claude/hooks/g.py"), 1_700_000_000).unwrap();
        let old = Env::under(&old_home, &d.join("oldroot"));
        // the ten tools the script used to install, now this PC's own choice
        chatq_core::setupchoices::update(&old.setup_dir().join("choices.json"), |c| {
            for id in [
                "Git.Git",
                "GitHub.cli",
                "Microsoft.VisualStudioCode",
                "OpenJS.NodeJS.LTS",
                "Tailscale.Tailscale",
                "Rustlang.Rustup",
                "Microsoft.DotNet.SDK.10",
                "Microsoft.DotNet.SDK.9",
                "Microsoft.DotNet.DesktopRuntime.8",
                "Microsoft.PowerShell",
            ] {
                c.tools.push(chatq_core::setupchoices::Tool {
                    id: id.into(),
                    source: "winget".into(),
                    args: if id == "Microsoft.PowerShell" {
                        vec!["--location".into(), r"C:\pwsh7".into()]
                    } else {
                        vec![]
                    },
                });
            }
        })
        .unwrap();
        let zip = d.join("Setup.zip");
        let opts = ExportOptions {
            out: zip.clone(),
            history: false,
            ..ExportOptions::default()
        };
        let st = export::Stamp {
            made: "2026-12-10T09:00:00Z".into(),
            unix: 1_796_893_200,
            machine: "OLDPC".into(),
        };
        let mut c = Collect::default();
        export::export(&old, &nothing(), &st, &opts, export::Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        let mut c = Collect::default();
        export::export(&old, &nothing(), &st, &opts, export::Mode::Run(&id), &mut c);
        assert_eq!(c.outcome().unwrap()["outcome"], "exported");
        let new = Env::under(&new_home, &d.join("newroot"));
        Pair { d, old, new, zip }
    }

    fn cmd_lines(f: &Fake) -> Vec<String> {
        f.lines()
    }

    // ---- the round trip ---------------------------------------------------

    #[test]
    fn import_round_trip_brings_the_tree_over() {
        let p = pair("round-trip", &[]);
        let tools = Fake::new(&["winget", "code", "npm"]);
        let r = go(&p.new, &tools, &p.zip, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);

        let mut want = tree(&p.old.home);
        // the list of extensions is not a file of the target: it is installed
        want.remove(".vscode/extensions/extensions.json");
        assert_eq!(tree(&p.new.home), want);
        // the zip's modified time on each file
        let t = p.new.claude.join("hooks").join("g.py");
        assert_eq!(
            export::unix_of(&fs::metadata(&t).unwrap()),
            Some(1_700_000_000)
        );

        // the tools in the script's order, then the extensions
        let lines = cmd_lines(&tools);
        assert_eq!(lines.len(), 10 + 2, "{lines:?}");
        assert!(lines[0].starts_with("winget install -e --id Git.Git --silent"));
        assert!(lines[9].contains("Microsoft.PowerShell") && lines[9].contains(r"C:\pwsh7"));
        assert_eq!(lines[10], "code --install-extension a.b");
        assert_eq!(lines[11], "code --install-extension c.d");
        // the home differs: settings.json had none of it, so nothing to say
        assert!(
            r.outcome["said"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| { s.as_str().unwrap().starts_with("Rewrote") })
        );
    }

    #[test]
    fn import_reads_a_zip_and_a_folder_alike() {
        let p = pair("alike", &[]);
        // the folder is the zip extracted
        let dir = p.d.join("extracted");
        let mut z =
            crate::maint::zip::Reader::open(&p.zip, &crate::maint::zip::Limits::new(None)).unwrap();
        let top = format!("{}/", z.top());
        for i in 0..z.entries().len() {
            let e = z.entries()[i].clone();
            if e.dir {
                continue;
            }
            let rel = e.name.strip_prefix(&top).unwrap().to_string();
            let bytes = z.read_bytes(i, 1 << 24).unwrap();
            let t = dir.join(&rel);
            fs::create_dir_all(t.parent().unwrap()).unwrap();
            fs::write(t, bytes).unwrap();
        }
        let mut a = Collect::default();
        let mut b = Collect::default();
        let opts = |s: &Path| Options {
            src: s.to_path_buf(),
            maps: vec![],
            ..Options::default()
        };
        import(
            &p.new,
            &nothing(),
            &Table(vec![]),
            &stamp(),
            &opts(&p.zip),
            &no_refresh,
            &kit().gear(),
            Mode::Plan,
            &mut a,
        );
        import(
            &p.new,
            &nothing(),
            &Table(vec![]),
            &stamp(),
            &opts(&dir),
            &no_refresh,
            &kit().gear(),
            Mode::Plan,
            &mut b,
        );
        let (mut a, mut b) = (a.outcome().unwrap().clone(), b.outcome().unwrap().clone());
        // the zip says its SHA-256; a folder has none
        assert!(a["sha256"].as_str().unwrap().len() == 64);
        assert!(b.get("sha256").is_none());
        for v in [&mut a, &mut b] {
            let o = v.as_object_mut().unwrap();
            for k in ["source", "sha256", "planId"] {
                o.remove(k);
            }
            // the zip's times are the files', the folder's the extraction's
            for f in o["files"].as_array_mut().unwrap() {
                f.as_object_mut().unwrap().remove("zip");
            }
        }
        assert_eq!(a, b);
    }

    #[test]
    fn import_reads_a_vscode_init_export() {
        // format 0: no format, no projects; the script and its .cmd on top
        let d = scratch("import", "format0");
        let home = d.join("home");
        let src = d.join("VSCode_setup");
        put(
            &src,
            "manifest.json",
            "{\"home\": \"C:\\\\Users\\\\old\", \"history\": false}",
        );
        put(&src, "VSCode_init.py", "print('x')");
        put(&src, "VSCode_init.cmd", "@echo off");
        put(&src, "claude/CLAUDE.md", "# R\n");
        put(&src, "claude/projects/Z--w-app/memory/MEMORY.md", "- a\n");
        fs::create_dir_all(&home).unwrap();
        let env = Env::under(&home, &d.join("root"));
        let r = go(&env, &nothing(), &src, &[("Z:/w", "Y:/n")]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        assert_eq!(r.plan["format"], 0);
        let t = tree(&home);
        assert_eq!(
            t.keys().cloned().collect::<Vec<_>>(),
            [
                ".claude/CLAUDE.md",
                ".claude/projects/Y--n-app/memory/MEMORY.md"
            ]
        );
        // no projects in the manifest, so no missing-folder line, only the move
        assert_eq!(r.outcome["said"][0], "Moved project Z--w-app -> Y--n-app");
        assert_eq!(r.outcome["said"].as_array().unwrap().len(), 1);
    }

    // ---- the plan, and what it never does ---------------------------------

    #[test]
    fn import_plan_writes_nothing() {
        let p = pair("plan-writes-nothing", &[]);
        put(&p.new.home, ".claude/CLAUDE.md", "# Mine\n");
        let before = (stats(&p.new.home), stats(&p.new.root));
        let mut c = Collect::default();
        let opts = Options {
            src: p.zip.clone(),
            maps: vec![],
            ..Options::default()
        };
        import(
            &p.new,
            &nothing(),
            &Table(vec![]),
            &stamp(),
            &opts,
            &no_refresh,
            &kit().gear(),
            Mode::Plan,
            &mut c,
        );
        let plan = c.outcome().unwrap();
        assert_eq!(plan["outcome"], "plan");
        assert_eq!(
            (stats(&p.new.home), stats(&p.new.root)),
            before,
            "the target tree and the root are as they were"
        );
        assert!(!p.new.backups_dir().exists());
        // the row for the file that is there says so, with both sizes
        let row = plan["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["target"].as_str().unwrap().ends_with("CLAUDE.md"))
            .unwrap();
        assert_eq!(row["action"], "replace");
        assert_eq!(row["here"]["bytes"], 7);
        assert_eq!(row["zip"]["bytes"], 8);
        assert!(plan["backupBytes"].as_u64().unwrap() >= 7);
    }

    #[test]
    fn import_refuses_a_changed_plan() {
        let p = pair("changed-plan", &[]);
        let opts = Options {
            src: p.zip.clone(),
            maps: vec![],
            ..Options::default()
        };
        let mut c = Collect::default();
        import(
            &p.new,
            &nothing(),
            &Table(vec![]),
            &stamp(),
            &opts,
            &no_refresh,
            &kit().gear(),
            Mode::Plan,
            &mut c,
        );
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        // a file the plan said was new is there now
        put(&p.new.home, ".claude/CLAUDE.md", "# Appeared\n");
        let mut c = Collect::default();
        import(
            &p.new,
            &nothing(),
            &Table(vec![]),
            &stamp(),
            &opts,
            &no_refresh,
            &kit().gear(),
            Mode::Run(&id),
            &mut c,
        );
        assert_eq!(c.outcome().unwrap()["outcome"], "changed");
        assert_eq!(
            fs::read_to_string(p.new.claude.join("CLAUDE.md")).unwrap(),
            "# Appeared\n"
        );
        assert!(!p.new.backups_dir().exists());
    }

    #[test]
    fn import_refuses_a_newer_format_and_a_damaged_zip_before_writing() {
        let d = scratch("import", "refusals");
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        let env = Env::under(&home, &d.join("root"));
        let src = d.join("src");
        put(&src, "manifest.json", "{\"format\":2,\"home\":\"C:\\\\x\"}");
        put(&src, "claude/CLAUDE.md", "x");
        let r = go(&env, &nothing(), &src, &[]);
        assert_eq!(r.outcome["outcome"], "refused");
        assert!(
            r.outcome["error"]
                .as_str()
                .unwrap()
                .contains("newer Chat Manager")
        );

        // a zip with one byte of an entry's data changed fails its CRC at plan time
        let p = pair("damaged", &[]);
        let mut bytes = fs::read(&p.zip).unwrap();
        // the first entry's data starts after its local header, name and extra
        let first_data = 30
            + usize::from(u16::from_le_bytes([bytes[26], bytes[27]]))
            + usize::from(u16::from_le_bytes([bytes[28], bytes[29]]));
        bytes[first_data] ^= 0xFF;
        fs::write(&p.zip, bytes).unwrap();
        let r = go(&p.new, &nothing(), &p.zip, &[]);
        assert_eq!(r.outcome["outcome"], "refused", "{}", r.outcome);
        assert!(!p.new.backups_dir().exists());
        assert!(tree(&p.new.home).is_empty());
    }

    #[test]
    fn import_bad_map_is_usage() {
        assert_eq!(
            parse_map("D:/Workspace=C:/_Workspace"),
            Ok(("D:/Workspace".into(), "C:/_Workspace".into()))
        );
        for bad in ["D:/Workspace", "", "a=b=c", "=="] {
            assert_eq!(
                parse_map(bad),
                Err("--map needs OLD=NEW, e.g. --map=D:/Workspace=C:/_Workspace".to_string()),
                "{bad}"
            );
        }
        let args = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // both forms parse, in the order given
        assert_eq!(
            parse_maps(&args(&["--map=A=B", "x", "--map", "C=D"])).unwrap(),
            [("A".into(), "B".into()), ("C".into(), "D".into())]
        );
        assert!(parse_maps(&args(&["--map"])).is_err());
        assert!(parse_maps(&args(&["--map=A"])).is_err());
    }

    #[test]
    fn import_map_moves_keys_and_names_projects_whose_folder_is_missing() {
        let p = pair("maps", &[]);
        let r = go(&p.new, &nothing(), &p.zip, &[("C:/", "D:/")]);
        assert_eq!(r.plan["maps"][0]["key"], "C--k");
        assert_eq!(r.plan["maps"][0]["to"], "D--k");
        assert_eq!(r.plan["maps"][0]["by"], "--map");
        assert!(p.new.claude.join("projects/D--k/memory/a.md").is_file());
        assert_eq!(r.outcome["said"][0], "Moved project C--k -> D--k");

        // a project whose transcripts name a folder this PC has not (no PC
        // has a Z: of this name): said, with the hint for --map
        let q = pair(
            "maps-missing",
            &[
                (".claude/projects/Z--nope/memory/MEMORY.md", "- x\n"),
                (
                    ".claude/projects/Z--nope/s.jsonl",
                    "{\"cwd\":\"Z:\\\\nope\\\\app\"}\n",
                ),
            ],
        );
        let r = go(&q.new, &nothing(), &q.zip, &[]);
        assert_eq!(r.plan["missing"][0]["key"], "Z--nope");
        assert_eq!(r.plan["missing"][0]["path"], r"Z:\nope\app");
        let said: Vec<_> = r.outcome["said"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            said[0],
            "Memory kept under paths not on this PC, so it won't load:"
        );
        assert_eq!(said[1], r"  Z:\nope\app");
        assert!(
            said[2].starts_with("If those repos live elsewhere here, rerun with --map=OLD=NEW")
        );
        // the memory is kept all the same
        assert!(
            q.new
                .claude
                .join("projects/Z--nope/memory/MEMORY.md")
                .is_file()
        );
    }

    // ---- backups ----------------------------------------------------------

    #[test]
    fn import_backs_up_each_replaced_file_in_one_folder_and_leaves_no_pre_restore() {
        let p = pair("backs-up", &[]);
        put(&p.new.home, ".claude/CLAUDE.md", "# Mine\n");
        put(&p.new.home, ".claude/notes.md", "stays\n");
        put(
            &p.new.home,
            "AppData/Roaming/Code/User/settings.json",
            "{\"mine\":1}\n",
        );
        let r = go(&p.new, &nothing(), &p.zip, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let folder = p.new.backups_dir().join("import-20261211-101500");
        assert_eq!(r.outcome["backup"], folder.to_string_lossy().as_ref());
        let held = tree(&folder.join("files"));
        assert_eq!(held["home/.claude/CLAUDE.md"], "# Mine\n");
        assert_eq!(
            held["home/AppData/Roaming/Code/User/settings.json"],
            "{\"mine\":1}\n"
        );
        assert_eq!(held.len(), 2, "only the replaced files: {held:?}");
        assert_eq!(
            fs::read_to_string(p.new.claude.join("notes.md")).unwrap(),
            "stays\n"
        );
        assert!(
            !tree(&p.new.home)
                .keys()
                .any(|k| k.ends_with(".pre-restore"))
        );
        assert!(folder.join("backup.json").is_file());
    }

    #[test]
    fn import_merges_memory_md_mine_first_then_new_lines() {
        let p = pair("memory", &[]);
        put(
            &p.new.home,
            ".claude/projects/C--k/memory/MEMORY.md",
            "- mine\n- [A](a.md) - note\n",
        );
        let r = go(&p.new, &nothing(), &p.zip, &[]);
        assert_eq!(r.outcome["outcome"], "imported");
        assert_eq!(r.outcome["files"]["merge"], 1);
        assert_eq!(
            fs::read_to_string(p.new.claude.join("projects/C--k/memory/MEMORY.md")).unwrap(),
            "- mine\n- [A](a.md) - note\n"
        );
        // and the file before the merge is in the backup folder
        let held = tree(&p.new.backups_dir().join("import-20261211-101500/files"));
        assert_eq!(
            held["home/.claude/projects/C--k/memory/MEMORY.md"],
            "- mine\n- [A](a.md) - note\n"
        );
    }

    #[test]
    fn import_records_after_at_the_end_and_undo_puts_the_tree_back() {
        // the home differs, so settings.json is rewritten after it was copied:
        // `after` is the file as the rewrite left it
        let p = pair(
            "after",
            &[(".claude/settings.json", "{\"h\": \"<OLDHOME>/x\"}\n")],
        );

        put(&p.new.home, ".claude/CLAUDE.md", "# Mine\n");
        let before = tree(&p.new.home);
        let r = go(&p.new, &nothing(), &p.zip, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let new_slash = p.new.home.to_string_lossy().replace('\\', "/");
        assert_eq!(
            fs::read_to_string(p.new.claude.join("settings.json")).unwrap(),
            format!("{{\"h\": \"{new_slash}/x\"}}\n")
        );
        let said = r.outcome["said"].as_array().unwrap();
        assert_eq!(said.len(), 1);
        assert!(said[0].as_str().unwrap().starts_with("Rewrote "));

        let doc: Value = serde_json::from_slice(
            &fs::read(
                p.new
                    .backups_dir()
                    .join("import-20261211-101500")
                    .join("backup.json"),
            )
            .unwrap(),
        )
        .unwrap();
        let s = doc["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| {
                f["target"].as_str().unwrap().ends_with("settings.json")
                    && f["target"].as_str().unwrap().contains(".claude")
            })
            .unwrap();
        assert_eq!(s["was"], "new");
        let now = fs::metadata(p.new.claude.join("settings.json"))
            .unwrap()
            .len();
        assert_eq!(s["after"]["bytes"], now);

        // Undo import: the tree is as it was; what was new is aside, not deleted
        let st2 = Stamp {
            made: "2026-12-12T08:00:00Z".into(),
            unix: 1_797_062_400,
            machine: "NEWPC".into(),
        };
        let mut c = Collect::default();
        super::super::backups::undo(&p.new, &Table(vec![]), &st2, None, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        // nothing was changed since the import
        assert!(
            c.outcome().unwrap()["files"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["changedSince"] == false)
        );
        let mut c = Collect::default();
        super::super::backups::undo(&p.new, &Table(vec![]), &st2, None, Mode::Run(&id), &mut c);
        assert_eq!(
            c.outcome().unwrap()["outcome"],
            "undone",
            "{}",
            c.outcome().unwrap()
        );
        assert_eq!(tree(&p.new.home), before);
        let aside = p
            .new
            .backups_dir()
            .join("undo-20261212-080000/files/home/.claude/settings.json");
        assert!(aside.is_file());
    }

    // ---- the installs -----------------------------------------------------

    #[test]
    fn import_runs_installs_in_order_and_reports_each_failure() {
        let p = pair("installs", &[]);
        let f = Fake::new(&["winget", "code", "npm"])
            .reply(
                "winget",
                Ran {
                    code: Some(0),
                    ..Ran::default()
                },
            )
            .reply(
                "winget",
                Ran {
                    code: Some(1603),
                    ..Ran::default()
                },
            )
            .reply(
                "winget",
                Ran {
                    code: Some(-1978335189),
                    stdout: "Already Installed".into(),
                    ..Ran::default()
                },
            )
            .reply(
                "code",
                Ran {
                    code: Some(1),
                    ..Ran::default()
                },
            );
        let r = go(&p.new, &f, &p.zip, &[]);
        assert_eq!(r.outcome["outcome"], "partly", "{}", r.outcome);
        let failed = r.outcome["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 2, "{failed:?}");
        assert_eq!(failed[0]["step"], "winget");
        assert_eq!(failed[0]["what"], "GitHub.cli");
        assert!(failed[0]["why"].as_str().unwrap().contains("1603"));
        assert_eq!(failed[1]["what"], "a.b");
        // the files are there whatever the installs did
        assert!(p.new.claude.join("CLAUDE.md").is_file());
        let lines = f.lines();
        assert_eq!(lines.len(), 12);
        assert!(lines[1].contains("GitHub.cli"));
        // done ones are in backup.json's installs: the two that passed and the 7 after
        let doc: Value = serde_json::from_slice(
            &fs::read(
                p.new
                    .backups_dir()
                    .join("import-20261211-101500/backup.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(doc["installs"].as_array().unwrap().len(), 9);
    }

    #[test]
    fn import_refreshes_the_path_after_the_tools_only() {
        let p = pair("refresh", &[]);
        let f = Fake::new(&["winget"]);
        let opts = Options {
            src: p.zip.clone(),
            maps: vec![],
            ..Options::default()
        };
        let mut c = Collect::default();
        import(
            &p.new,
            &f,
            &Table(vec![]),
            &stamp(),
            &opts,
            &no_refresh,
            &kit().gear(),
            Mode::Plan,
            &mut c,
        );
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        let mut c = Collect::default();
        import(
            &p.new,
            &f,
            &Table(vec![]),
            &stamp(),
            &opts,
            &|| Some(OsString::from("C:\\new\\bin")),
            &kit().gear(),
            Mode::Run(&id),
            &mut c,
        );
        assert_eq!(*f.paths.borrow(), [OsString::from("C:\\new\\bin")]);
        // no code, no npm: lines, not failures
        let o = c.outcome().unwrap();
        assert_eq!(o["outcome"], "imported", "{o}");
        let notes: Vec<_> = o["notes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_str().unwrap())
            .collect();
        assert!(
            notes.iter().any(|n| n.starts_with("VS Code CLI not found")),
            "{notes:?}"
        );
    }

    #[test]
    fn import_without_winget_still_copies_the_files() {
        let p = pair("no-winget", &[]);
        let r = go(&p.new, &nothing(), &p.zip, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let notes = r.outcome["notes"].as_array().unwrap();
        assert!(
            notes[0]
                .as_str()
                .unwrap()
                .starts_with("winget was not found")
        );
        assert!(p.new.claude.join("hooks").join("g.py").is_file());
        // and the extension and npm lines the script prints
        assert!(
            notes
                .iter()
                .any(|n| n.as_str().unwrap().contains("vscode-extensions.txt"))
        );
    }

    #[test]
    fn import_stop_file_ends_the_installs() {
        /// a runner that raises Stop after its `n`th run
        struct StopAfter {
            inner: Fake,
            stop: PathBuf,
            n: usize,
        }
        impl Runner for StopAfter {
            fn find(&self, p: &str) -> Option<PathBuf> {
                self.inner.find(p)
            }
            fn run(&self, c: &crate::maint::run::Cmd) -> io::Result<Ran> {
                let r = self.inner.run(c);
                if self.inner.calls.borrow().len() == self.n {
                    fs::create_dir_all(self.stop.parent().unwrap()).unwrap();
                    fs::write(&self.stop, "").unwrap();
                }
                r
            }
        }
        let p = pair("stop", &[]);
        // a Stop left from before is not this import's
        put(&p.new.root, "data/setup/stop", "");
        let r = StopAfter {
            inner: Fake::new(&["winget"]),
            stop: p.new.setup_dir().join("stop"),
            n: 3,
        };
        let out = go(&p.new, &r, &p.zip, &[]);
        assert_eq!(out.outcome["outcome"], "imported", "{}", out.outcome);
        let winget_runs = r
            .inner
            .lines()
            .iter()
            .filter(|l| l.starts_with("winget"))
            .count();
        assert_eq!(winget_runs, 3);
        assert!(
            out.outcome["notes"][0]
                .as_str()
                .unwrap()
                .contains("stopped")
        );
        // the files were copied all the same
        assert!(p.new.claude.join("CLAUDE.md").is_file());
    }

    #[test]
    fn a_file_that_cannot_be_written_is_a_failure_of_its_own_and_the_rest_goes_on() {
        let p = pair("one-fails", &[]);
        // `.claude\hooks` is a file here, so hooks/g.py has nowhere to go
        put(&p.new.home, ".claude/hooks", "i am a file");
        let r = go(&p.new, &nothing(), &p.zip, &[]);
        assert_eq!(r.outcome["outcome"], "partly", "{}", r.outcome);
        let failed = r.outcome["failed"].as_array().unwrap();
        assert_eq!(failed.len(), 1, "{failed:?}");
        assert_eq!(failed[0]["step"], "files");
        assert!(failed[0]["what"].as_str().unwrap().ends_with("g.py"));
        assert!(p.new.claude.join("CLAUDE.md").is_file());
        assert!(p.new.claude.join("skills/s/SKILL.md").is_file());
    }

    // ---- step 2.5: the refusals, the rewrite, the picks, the installs ------

    /// A setup folder of the given files and a PC with an empty home to
    /// import it to: the sandbox, the PC, the folder.
    fn folder(name: &str, files: &[(&str, &str)]) -> (PathBuf, Env, PathBuf) {
        let d = scratch("import", name);
        let src = d.join("src");
        let home = d.join("home");
        fs::create_dir_all(&home).unwrap();
        put(
            &src,
            "manifest.json",
            "{\"format\":1,\"home\":\"C:\\\\Users\\\\old\"}",
        );
        for (rel, text) in files {
            put(&src, rel, text);
        }
        let env = Env::under(&home, &d.join("root"));
        (d, env, src)
    }

    fn opts_of(src: &Path) -> Options {
        Options {
            src: src.to_path_buf(),
            ..Options::default()
        }
    }

    /// A Chat Manager is installed at the PC's root.
    fn install_loader(env: &Env) {
        let l = env.paths().loader();
        fs::create_dir_all(l.parent().unwrap()).unwrap();
        fs::write(l, "").unwrap();
    }

    fn install<'a>(plan: &'a Value, id: &str) -> &'a Value {
        plan["installs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap_or_else(|| panic!("no install {id} in {plan}"))
    }

    /// A runner that answers the commands that start with a given text and
    /// answers the rest as [Fake] does.
    struct Says {
        inner: Fake,
        says: Vec<(&'static str, String)>,
    }

    impl Runner for Says {
        fn find(&self, p: &str) -> Option<PathBuf> {
            self.inner.find(p)
        }
        fn run(&self, c: &crate::maint::run::Cmd) -> io::Result<Ran> {
            let line = c.line();
            if let Some((_, out)) = self.says.iter().find(|(k, _)| line.starts_with(k)) {
                self.inner.calls.borrow_mut().push(c.clone());
                return Ok(Ran {
                    code: Some(0),
                    stdout: out.clone(),
                    ..Ran::default()
                });
            }
            self.inner.run(c)
        }
    }

    #[test]
    fn import_refuses_while_vscode_runs() {
        let p = pair("blocked-code", &[]);
        let o = opts_of(&p.zip);
        let r = go_with(
            &p.new,
            &nothing(),
            &Table(vec![("Code", 11), ("Code", 12)]),
            &o,
        );
        // the plan says so, and the run refuses before it writes anything
        assert_eq!(r.plan["blockers"][0]["what"], "Code");
        assert_eq!(r.plan["blockers"][0]["pids"], json!([11, 12]));
        assert_eq!(r.outcome["outcome"], "refused", "{}", r.outcome);
        assert!(
            r.outcome["error"]
                .as_str()
                .unwrap()
                .contains("VS Code (pid 11, 12)")
        );
        assert!(tree(&p.new.home).is_empty());
        assert!(!p.new.backups_dir().exists());
    }

    #[test]
    fn import_refuses_while_claude_runs() {
        let p = pair("blocked-claude", &[]);
        let o = opts_of(&p.zip);
        let r = go_with(&p.new, &nothing(), &Table(vec![("claude", 5)]), &o);
        assert_eq!(r.plan["blockers"][0]["what"], "claude");
        assert_eq!(r.outcome["outcome"], "refused", "{}", r.outcome);
        assert!(
            r.outcome["error"]
                .as_str()
                .unwrap()
                .contains("Claude Code (pid 5)")
        );
        assert!(tree(&p.new.home).is_empty());
    }

    #[test]
    fn import_rewrites_the_four_forms_case_blind_with_a_boundary() {
        let (_d, env, src) = folder(
            "four-forms",
            &[(
                "claude/CLAUDE.md",
                "a C:\\Users\\old\\x b C:/Users/old/y c C:\\\\Users\\\\old\\\\z d /c/Users/old/w \
                 e c:\\USERS\\OLD\\v f C:\\Users\\older\\keep g C:\\Users\\old\n",
            )],
        );
        let r = go(&env, &nothing(), &src, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let home = env.home.to_string_lossy().into_owned();
        assert_eq!(
            fs::read_to_string(env.claude.join("CLAUDE.md")).unwrap(),
            expand(
                "a <HOME>\\x b <HOME:slash>/y c <HOME:json>\\\\z d <HOME:bash>/w \
                 e <HOME>\\v f C:\\Users\\older\\keep g <HOME>\n",
                &home
            )
        );
        // each changed file is listed with its count
        let rw = r.plan["rewrite"].as_array().unwrap();
        assert_eq!(rw.len(), 1);
        assert_eq!(rw[0]["forms"], 4);
        assert_eq!(rw[0]["count"], 6, "{rw:?}");
    }

    #[test]
    fn import_rewrite_leaves_transcripts_binaries_and_big_files() {
        let big = "line of text with C:\\Users\\old inside\n".repeat(120_000);
        let files = [
            (
                "claude/projects/C--k/s.jsonl",
                "{\"cwd\":\"C:\\\\Users\\\\old\\\\k\"}\n",
            ),
            ("claude/projects/C--k/s/x.txt", "C:\\Users\\old\n"),
            ("claude/skills/s/big.txt", big.as_str()),
            ("claude/skills/s/b.bin", "C:\\Users\\old\0\n"),
            ("claude/skills/s/ok.md", "C:\\Users\\old\n"),
        ];
        let (_d, env, src) = folder("rewrite-leaves", &files);
        let r = go(&env, &nothing(), &src, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let got = tree(&env.home);
        for &(rel, text) in &files[..4] {
            let key = format!(".claude/{}", &rel["claude/".len()..]);
            assert_eq!(got[&key], text, "{rel}");
        }
        let home = env.home.to_string_lossy().into_owned();
        assert_eq!(
            got[".claude/skills/s/ok.md"],
            expand("<HOME>\n", &home),
            "the plain text file is rewritten"
        );
        assert_eq!(r.plan["rewrite"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn import_map_moves_keys_case_blind_at_a_dash_boundary() {
        let (_d, env, src) = folder(
            "map-boundary",
            &[
                ("claude/projects/C--Work/memory/a.md", "1\n"),
                ("claude/projects/C--Work-app/memory/a.md", "2\n"),
                ("claude/projects/C--Workshop/memory/a.md", "3\n"),
            ],
        );
        let r = go(&env, &nothing(), &src, &[("c:/work", "D:/w")]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let t = tree(&env.claude.join("projects"));
        assert_eq!(
            t.keys().cloned().collect::<Vec<_>>(),
            [
                "C--Workshop/memory/a.md",
                "D--w-app/memory/a.md",
                "D--w/memory/a.md"
            ]
        );
        assert_eq!(r.plan["maps"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn import_maps_projects_under_the_old_home_when_there() {
        let (_d, env, src) = folder(
            "home-maps",
            &[
                ("claude/projects/C--Users-old-proj/memory/a.md", "1\n"),
                ("claude/projects/C--Users-old-gone/memory/a.md", "2\n"),
                ("claude/projects/C--Users-old-mapped/memory/a.md", "3\n"),
            ],
        );
        put(
            &src,
            "manifest.json",
            "{\"format\":1,\"home\":\"C:\\\\Users\\\\old\",\"projects\":{\
             \"C--Users-old-proj\":\"C:\\\\Users\\\\old\\\\proj\",\
             \"C--Users-old-gone\":\"C:\\\\Users\\\\old\\\\gone\",\
             \"C--Users-old-mapped\":\"C:\\\\Users\\\\old\\\\mapped\"}}",
        );
        fs::create_dir_all(env.home.join("proj")).unwrap();
        fs::create_dir_all(env.home.join("mapped")).unwrap();
        let r = go(&env, &nothing(), &src, &[("C:/Users/old/mapped", "D:/m")]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let by = |key: &str| {
            r.plan["maps"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m["key"] == key)
                .cloned()
        };
        let proj = by("C--Users-old-proj").unwrap();
        assert_eq!(proj["by"], "home");
        let new_key = super::super::keys::project_key(&env.home.join("proj").to_string_lossy());
        assert_eq!(proj["to"], new_key.as_str());
        assert!(
            env.claude
                .join("projects")
                .join(&new_key)
                .join("memory/a.md")
                .is_file()
        );
        // a --map is the user's word and comes first
        assert_eq!(by("C--Users-old-mapped").unwrap()["by"], "--map");
        // a folder that is not here either way is named, not moved
        assert!(by("C--Users-old-gone").is_none());
        assert_eq!(r.plan["missing"][0]["key"], "C--Users-old-gone");
    }

    fn transcripts(name: &str) -> (PathBuf, Env, PathBuf) {
        let (d, env, src) = folder(
            name,
            &[
                ("claude/projects/C--k/a.jsonl", "x\n"),
                ("claude/projects/C--k/b.jsonl", "xx\n"),
                ("claude/projects/C--k/c.jsonl", "long long long\n"),
                ("claude/projects/C--k/a/n1.txt", "theirs 1\n"),
                ("claude/projects/C--k/a/n2.txt", "theirs 2\n"),
            ],
        );
        put(
            &env.home,
            ".claude/projects/C--k/a.jsonl",
            "longer than the zip's\n",
        );
        put(&env.home, ".claude/projects/C--k/b.jsonl", "xx\n");
        put(&env.home, ".claude/projects/C--k/a/n1.txt", "live 1\n");
        (d, env, src)
    }

    #[test]
    fn import_history_never_replaces_a_longer_live_transcript() {
        let (_d, env, src) = transcripts("transcripts-kept");
        let r = go(&env, &nothing(), &src, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let live = tree(&env.claude.join("projects/C--k"));
        // longer, and as long: Claude's copy stays; its leftover folder gets
        // only what it lacks
        assert_eq!(live["a.jsonl"], "longer than the zip's\n");
        assert_eq!(live["b.jsonl"], "xx\n");
        assert_eq!(live["a/n1.txt"], "live 1\n");
        assert_eq!(live["a/n2.txt"], "theirs 2\n");
        let action = |name: &str| {
            r.plan["files"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["target"].as_str().unwrap().ends_with(name))
                .unwrap()["action"]
                .clone()
        };
        assert_eq!(action("a.jsonl"), "kept");
        assert_eq!(action("b.jsonl"), "kept");
        assert_eq!(action("n1.txt"), "kept");
        assert_eq!(action("n2.txt"), "new");
        assert_eq!(r.outcome["files"]["kept"], 3);
    }

    #[test]
    fn import_history_backs_up_a_shorter_live_one_first() {
        let (_d, env, src) = transcripts("transcripts-shorter");
        put(&env.home, ".claude/projects/C--k/c.jsonl", "s\n");
        let r = go(&env, &nothing(), &src, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        assert_eq!(
            fs::read_to_string(env.claude.join("projects/C--k/c.jsonl")).unwrap(),
            "long long long\n"
        );
        let held = tree(&env.backups_dir().join("import-20261211-101500/files"));
        assert_eq!(held["home/.claude/projects/C--k/c.jsonl"], "s\n");
    }

    #[test]
    fn import_keeps_modified_times() {
        let (_d, env, src) = folder("mtime", &[("claude/CLAUDE.md", "# R\n")]);
        set_mtime(&src.join("claude/CLAUDE.md"), 1_650_000_000).unwrap();
        let r = go(&env, &nothing(), &src, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        assert_eq!(
            export::unix_of(&fs::metadata(env.claude.join("CLAUDE.md")).unwrap()),
            Some(1_650_000_000)
        );
    }

    #[test]
    fn import_merges_enabled_plugins_and_marketplaces_keeping_this_pcs_chatq() {
        let (_d, env, src) = folder(
            "settings-merge",
            &[(
                "claude/settings.json",
                "{\"enabledPlugins\":{\"x@m\":true,\"y@m\":true},\"theme\":\"dark\"}",
            )],
        );
        put(
            &env.home,
            ".claude/settings.json",
            "{\"enabledPlugins\":{\"chatq-ask@chatq-local\":true,\"x@m\":false},\
             \"extraKnownMarketplaces\":{\"chatq-local\":{\"source\":{\"source\":\"directory\",\"path\":\"C:/t\"}}},\
             \"other\":1}",
        );
        let r = go(&env, &nothing(), &src, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let now: Value =
            serde_json::from_slice(&fs::read(env.claude.join("settings.json")).unwrap()).unwrap();
        assert_eq!(
            now["enabledPlugins"],
            json!({"chatq-ask@chatq-local": true, "x@m": true, "y@m": true})
        );
        assert!(now["extraKnownMarketplaces"]["chatq-local"].is_object());
        assert_eq!(now["theme"], "dark");
        assert!(now.get("other").is_none(), "the zip's file is the base");
        assert_eq!(r.outcome["files"]["merge"], 1);
        let held = tree(&env.backups_dir().join("import-20261211-101500/files"));
        assert!(held["home/.claude/settings.json"].contains("\"other\":1"));
    }

    #[test]
    fn import_pick_leaves_out_an_unticked_file_group() {
        let p = pair("pick", &[]);
        let f = Fake::new(&["winget", "code"]);
        // the plan's own groups, but for the skills
        let first = go_with(&p.new, &nothing(), &Table(vec![]), &opts_of(&p.zip));
        let groups: Vec<String> = first.plan["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["id"].as_str().unwrap().to_string())
            .collect();
        assert!(groups.contains(&"claude/skills".to_string()), "{groups:?}");
        // that import ran: start again on an empty PC
        let q = pair("pick-2", &[]);
        let o = Options {
            pick: Some(
                groups
                    .iter()
                    .filter(|g| *g != "claude/skills")
                    .cloned()
                    .collect(),
            ),
            ..opts_of(&q.zip)
        };
        let r = go_with(&q.new, &f, &Table(vec![]), &o);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        assert!(!q.new.claude.join("skills").exists());
        assert!(q.new.claude.join("CLAUDE.md").is_file());
        // the installs were not in the list, so none ran
        assert!(f.lines().is_empty(), "{:?}", f.lines());
        let skills = r.plan["groups"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["id"] == "claude/skills")
            .unwrap();
        assert_eq!(skills["pick"], false);
    }

    #[test]
    fn the_plan_says_some_installers_ask_windows_when_a_winget_tool_is_to_be_installed() {
        let plan_of = |name: &str, files: &[(&str, &str)]| {
            let (_d, env, src) = folder(name, files);
            let mut c = Collect::default();
            import(
                &env,
                &Fake::new(&["claude"]),
                &Table(vec![]),
                &stamp(),
                &opts_of(&src),
                &no_refresh,
                &kit().gear(),
                Mode::Plan,
                &mut c,
            );
            c.outcome().unwrap().clone()
        };
        let with_tool = plan_of(
            "plan-ask-winget",
            &[(
                "winget.json",
                "{\"Sources\":[{\"Packages\":[{\"PackageIdentifier\":\"Git.Git\"}],\
                 \"SourceDetails\":{\"Name\":\"winget\"}}]}",
            )],
        );
        assert_eq!(
            with_tool["installersAsk"],
            "Some installers ask Windows for permission themselves."
        );
        // no winget tool, no line
        let without = plan_of("plan-ask-none", &[("vscode-extensions.txt", "a.b\n")]);
        assert!(without.get("installersAsk").is_none(), "{without}");
    }

    #[test]
    fn import_plan_shows_each_install_command_mcp_command_url_and_hook() {
        let (_d, env, src) = folder(
            "plan-installs",
            &[
                (
                    "winget.json",
                    "{\"Sources\":[{\"Packages\":[{\"PackageIdentifier\":\"Git.Git\"},\
                     {\"PackageIdentifier\":\"Microsoft.PowerShell\",\"Args\":[\"--location\",\"C:\\\\pwsh7\"]}],\
                     \"SourceDetails\":{\"Name\":\"winget\"}},\
                     {\"Packages\":[{\"PackageIdentifier\":\"9NBLGGH4NNS1\"}],\
                     \"SourceDetails\":{\"Name\":\"msstore\"}}]}",
                ),
                ("vscode-extensions.txt", "a.b\n"),
                (
                    "claude-plugins.json",
                    "{\"marketplaces\":[{\"name\":\"mk\",\"source\":\"github\",\"repo\":\"o/r\"}],\
                     \"plugins\":[{\"id\":\"p@mk\"}]}",
                ),
                (
                    "claude-mcp.json",
                    "{\"mcpServers\":{\"fs\":{\"command\":\"npx\",\"args\":[\"-y\",\"srv\"]},\
                     \"web\":{\"type\":\"http\",\"url\":\"https://h/mcp\"}}}",
                ),
                (
                    "claude/settings.json",
                    "{\"hooks\":{\"PreToolUse\":[{\"matcher\":\"Bash\",\
                     \"hooks\":[{\"type\":\"command\",\"command\":\"python x.py\"}]}]}}",
                ),
            ],
        );
        let mut c = Collect::default();
        import(
            &env,
            &Fake::new(&["claude"]),
            &Table(vec![]),
            &stamp(),
            &opts_of(&src),
            &no_refresh,
            &kit().gear(),
            Mode::Plan,
            &mut c,
        );
        let plan = c.outcome().unwrap();
        let cmd = |id: &str| install(plan, id)["command"].as_str().unwrap().to_string();
        assert!(cmd("w:Git.Git").starts_with("winget install -e --id Git.Git --silent"));
        assert!(cmd("w:Microsoft.PowerShell").ends_with("--location C:\\pwsh7"));
        assert!(cmd("w:9NBLGGH4NNS1").contains("--source msstore"));
        assert_eq!(cmd("e:a.b"), "code --install-extension a.b");
        assert_eq!(cmd("ma:mk"), "claude plugin marketplace add o/r --json");
        assert_eq!(
            cmd("pl:p@mk"),
            "claude plugin install p@mk --scope user --json"
        );
        // an MCP server shows what it runs, or the url it talks to
        assert_eq!(cmd("m:fs"), "npx -y srv");
        assert_eq!(install(plan, "m:web")["url"], "https://h/mcp");
        let hook = &plan["hooks"][0];
        assert_eq!(
            (&hook["event"], &hook["matcher"], &hook["command"]),
            (&json!("PreToolUse"), &json!("Bash"), &json!("python x.py"))
        );
        assert!(
            plan["installs"]
                .as_array()
                .unwrap()
                .iter()
                .all(|i| i["pick"] == true)
        );
    }

    #[test]
    fn import_plan_shows_the_zip_sha256_and_backup_bytes() {
        let p = pair("sha-bytes", &[]);
        put(&p.new.home, ".claude/CLAUDE.md", "# Mine\n");
        put(&p.new.home, ".claude/hooks/g.py", "0123456789");
        let r = go(&p.new, &nothing(), &p.zip, &[]);
        assert_eq!(
            r.plan["sha256"],
            chatq_core::fsx::sha256_file(&p.zip).unwrap().as_str()
        );
        assert_eq!(r.plan["backupBytes"], 7 + 10);
    }

    #[test]
    fn import_marketplace_add_argument_per_source_kind() {
        let (_d, env, src) = folder(
            "marketplaces",
            &[(
                "claude-plugins.json",
                "{\"marketplaces\":[\
                 {\"name\":\"a\",\"source\":\"github\",\"repo\":\"o/r\"},\
                 {\"name\":\"b\",\"source\":\"git\",\"url\":\"https://h/x.git\"},\
                 {\"name\":\"c\",\"source\":{\"source\":\"url\",\"url\":\"https://h/m.json\"}},\
                 {\"name\":\"d\",\"source\":\"directory\",\"path\":\"C:/x\"},\
                 {\"name\":\"e\",\"source\":\"npm\"}],\"plugins\":[]}",
            )],
        );
        let f = Fake::new(&["claude"]);
        let r = go(&env, &f, &src, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        assert_eq!(
            f.lines()
                .into_iter()
                .filter(|l| l.contains("marketplace add"))
                .collect::<Vec<_>>(),
            [
                "claude plugin marketplace add o/r --json",
                "claude plugin marketplace add https://h/x.git --json",
                "claude plugin marketplace add https://h/m.json --json",
            ]
        );
        // a folder of the other PC is never added; a source this version
        // cannot add is listed, not run
        assert!(
            r.plan["installs"]
                .as_array()
                .unwrap()
                .iter()
                .all(|i| i["id"] != "ma:d")
        );
        assert_eq!(r.outcome["installsNotDone"][0]["id"], "ma:e");
    }

    #[test]
    fn import_mcp_json_goes_on_stdin() {
        let server = json!({"command": "npx", "args": ["-y", "srv"], "env": {"A": "b c"}});
        let (_d, env, src) = folder(
            "mcp-stdin",
            &[(
                "claude-mcp.json",
                &json!({"mcpServers": {"fs": server}}).to_string(),
            )],
        );
        let f = Fake::new(&["claude"]);
        let r = go(&env, &f, &src, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let calls = f.calls.borrow();
        let add = calls
            .iter()
            .find(|c| c.args.get(1).map(String::as_str) == Some("add-json"))
            .unwrap();
        assert_eq!(add.args, ["mcp", "add-json", "fs", "-", "--scope", "user"]);
        let sent: Value = serde_json::from_str(add.stdin.as_deref().unwrap()).unwrap();
        assert_eq!(sent, server);
    }

    #[test]
    fn import_plugin_needing_accept_command_is_skipped_and_listed() {
        let (_d, env, src) = folder(
            "plugin-ok",
            &[(
                "claude-plugins.json",
                "{\"marketplaces\":[],\"plugins\":[{\"id\":\"ok@mk\",\"enabled\":false},{\"id\":\"bad@mk\"}]}",
            )],
        );
        let r = Says {
            inner: Fake::new(&["claude"]),
            says: vec![(
                "claude plugin install bad@mk",
                "{\"shownCommand\":\"npx do-thing\"}".into(),
            )],
        };
        let out = go(&env, &r, &src, &[]);
        assert_eq!(out.outcome["outcome"], "imported", "{}", out.outcome);
        let lines = r.inner.lines();
        assert!(lines.contains(&"claude plugin install ok@mk --scope user --json".to_string()));
        // the disabled one is switched off again
        assert!(
            lines.contains(&"claude plugin disable ok@mk".to_string()),
            "{lines:?}"
        );
        let n = &out.outcome["installsNotDone"][0];
        assert_eq!(n["id"], "pl:bad@mk");
        assert_eq!(n["why"], "needs your OK");
        assert_eq!(n["command"], "npx do-thing");
        let todo = out.outcome["todo"].to_string();
        assert!(
            todo.contains("bad@mk") && todo.contains("npx do-thing"),
            "{todo}"
        );
        let doc: Value = serde_json::from_slice(
            &fs::read(env.backups_dir().join("import-20261211-101500/backup.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(doc["installs"], json!(["pl:ok@mk"]));
    }

    #[test]
    fn import_config_merge_keeps_this_pcs_set_value_unless_ticked() {
        let zip_cfg = "{\"quietMinutes\":30,\"overlay\":{\"width\":400,\"theme\":\"dark\"}}";
        let here_cfg = "{\"quietMinutes\":5}";
        let read = |env: &Env| -> Value {
            serde_json::from_slice(&fs::read(env.paths().config()).unwrap()).unwrap()
        };
        // not ticked: this PC's value wins; what it lacks comes
        let (_d, env, src) = folder("config-keep", &[("chat-manager/config.json", zip_cfg)]);
        install_loader(&env);
        put(&env.root, "data/config.json", here_cfg);
        let r = go(&env, &nothing(), &src, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let key = |k: &str| {
            r.plan["chatManager"]["keys"]
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["key"] == k)
                .unwrap()
                .clone()
        };
        assert_eq!(key("quietMinutes")["here"], 5);
        assert_eq!(key("quietMinutes")["zip"], 30);
        assert_eq!(key("quietMinutes")["pick"], false);
        assert_eq!(key("overlay.width")["pick"], true);
        let now = read(&env);
        assert_eq!(now["quietMinutes"], 5);
        assert_eq!(now["overlay"], json!({"width": 400, "theme": "dark"}));

        // ticked by name: the zip's wins
        let (_d2, env2, src2) = folder("config-tick", &[("chat-manager/config.json", zip_cfg)]);
        install_loader(&env2);
        put(&env2.root, "data/config.json", here_cfg);
        let o = Options {
            pick: Some(vec!["c:quietMinutes".into()]),
            ..opts_of(&src2)
        };
        let r2 = go_with(&env2, &nothing(), &Table(vec![]), &o);
        assert_eq!(r2.outcome["outcome"], "imported", "{}", r2.outcome);
        let now = read(&env2);
        assert_eq!(now["quietMinutes"], 30);
        assert!(now.get("overlay").is_none(), "the unticked keys stay out");
    }

    #[test]
    fn import_merges_chat_manager_config_never_join_or_reply() {
        let (_d, env, src) = folder(
            "config-join",
            &[
                (
                    "chat-manager/config.json",
                    "{\"quietMinutes\":30,\"join\":{\"x\":1},\"reply\":{\"y\":2}}",
                ),
                (
                    "chat-manager/choices.json",
                    "{\"format\":1,\"tokenSaver\":\"warn\",\"privacy\":[\"update-no-auto-restart\"],\
                     \"updatePolicy\":true,\"tools\":[{\"id\":\"Git.Git\",\"source\":\"winget\",\"args\":[]}],\
                     \"notes\":\"IAR EWARM\"}",
                ),
            ],
        );
        install_loader(&env);
        put(
            &env.root,
            "data/config.json",
            "{\"join\":{\"keep\":1},\"reply\":{\"keep\":2}}",
        );
        let k = kit();
        let opts = Options {
            src: src.clone(),
            ..Options::default()
        };
        let r = go_kit(&env, &nothing(), &Table(vec![]), &opts, &k);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let cfg: Value = serde_json::from_slice(&fs::read(env.paths().config()).unwrap()).unwrap();
        assert_eq!(cfg["join"], json!({"keep": 1}));
        assert_eq!(cfg["reply"], json!({"keep": 2}));
        assert_eq!(cfg["quietMinutes"], 30);
        // the config was copied before it was merged
        let held = tree(&env.backups_dir().join("import-20261211-101500/files"));
        assert!(
            held.values()
                .any(|t| t.contains("\"keep\": 1") || t.contains("\"keep\":1"))
        );
        // the choices come over; the saver is saved and then switched on
        let c = chatq_core::setupchoices::read(&env.setup_dir().join("choices.json"));
        assert_eq!(c.token_saver, "warn");
        assert_eq!(c.privacy, ["update-no-auto-restart"]);
        assert!(c.update_policy);
        assert_eq!(c.tools[0].id, "Git.Git");
        assert_eq!(c.notes, "IAR EWARM");
        assert!(
            r.outcome["notes"].to_string().contains(
                "Token saver: Warn. New chats have it; chats open now after Reload Window."
            )
        );
        assert_eq!(k.plug.calls(), 1);
        // the privacy item is listed, and written (on the test's own machine)
        assert_eq!(r.plan["privacy"][0]["id"], "p:update-no-auto-restart");
        assert_eq!(r.outcome["privacy"][0]["id"], "update-no-auto-restart");
        assert_eq!(r.outcome["privacy"][0]["ok"], true);
        assert!(!r.outcome["todo"].to_string().contains("not applied yet"));
    }

    /// A zip that carries this saver mode (and nothing else of the choices).
    fn with_saver(name: &str, mode: &str) -> (PathBuf, Env, PathBuf) {
        let (d, env, src) = folder(
            name,
            &[(
                "chat-manager/choices.json",
                &format!("{{\"format\":1,\"tokenSaver\":\"{mode}\"}}"),
            )],
        );
        install_loader(&env);
        (d, env, src)
    }

    fn import_with(env: &Env, src: &Path, k: &apply::kit::Kit) -> Went {
        let opts = Options {
            src: src.to_path_buf(),
            ..Options::default()
        };
        go_kit(env, &nothing(), &Table(vec![]), &opts, k)
    }

    #[test]
    fn import_switches_the_saver_on_after_the_choices_with_the_choice_already_saved() {
        let (_d, env, src) = with_saver("saver-on", "deny");
        let k = kit();
        let r = import_with(&env, &src, &k);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        // the plugin step ran once, and saw the mode in choices.json
        assert_eq!(k.plug.calls(), 1);
        assert!(k.plug.saw.borrow()[0].contains("\"deny\""));
        let c = chatq_core::setupchoices::read(&env.setup_dir().join("choices.json"));
        assert_eq!(c.token_saver, "deny");
        assert!(
            r.outcome["notes"].to_string().contains(
                "Token saver: Deny. New chats have it; chats open now after Reload Window."
            ),
            "{}",
            r.outcome["notes"]
        );
        assert_eq!(r.outcome["failed"], json!([]));
    }

    #[test]
    fn import_with_the_saver_off_runs_no_plugin_step() {
        let (_d, env, src) = with_saver("saver-off", "off");
        let k = kit();
        let r = import_with(&env, &src, &k);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        assert_eq!(k.plug.calls(), 0);
        assert!(!r.outcome["notes"].to_string().contains("Token saver"));
    }

    #[test]
    fn a_refused_saver_switch_is_a_failed_line_and_the_choice_stays_saved() {
        let (_d, env, src) = with_saver("saver-refused", "warn");
        let mut k = kit();
        k.plug = saver::Fake::new(Err("claude is not on PATH".into()));
        let r = import_with(&env, &src, &k);
        assert_eq!(r.outcome["outcome"], "partly", "{}", r.outcome);
        let f = &r.outcome["failed"][0];
        assert_eq!(
            (f["step"].as_str(), f["what"].as_str()),
            (Some("saver"), Some("tokenSaver"))
        );
        assert!(
            f["why"].to_string().contains("claude is not on PATH"),
            "{f}"
        );
        // the mode is kept, and Check shows the difference
        let c = chatq_core::setupchoices::read(&env.setup_dir().join("choices.json"));
        assert_eq!(c.token_saver, "warn");
        assert!(!r.outcome["notes"].to_string().contains("Token saver:"));
    }

    // ---- step 4.4: the privacy step ---------------------------------------

    /// A zip that carries these privacy choices.
    fn with_privacy(name: &str, ids: &[&str]) -> (PathBuf, Env, PathBuf) {
        let list = ids
            .iter()
            .map(|i| format!("\"{i}\""))
            .collect::<Vec<_>>()
            .join(",");
        let (d, env, src) = folder(
            name,
            &[(
                "chat-manager/choices.json",
                &format!("{{\"format\":1,\"privacy\":[{list}]}}"),
            )],
        );
        install_loader(&env);
        (d, env, src)
    }

    fn backup_doc(o: &Value) -> Value {
        let p = PathBuf::from(o["backup"].as_str().unwrap()).join("backup.json");
        serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
    }

    #[test]
    fn import_writes_the_ticked_user_items_and_keeps_their_old_values() {
        let (_d, env, src) = with_privacy("priv-user", &["advertising-id", "env-dotnet-telemetry"]);
        let k = kit();
        // one already stands: it is not written again
        k.rig.t.borrow_mut().regs.insert(
            (
                privacy::Hive::Cu,
                privacy::find("advertising-id").unwrap().regs[0]
                    .key
                    .to_string(),
                "Enabled".to_string(),
            ),
            privacy::Val::D(1),
        );
        let r = go_kit(&env, &nothing(), &Table(vec![]), &opts_of(&src), &k);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        // the plan says what Import does with each
        assert_eq!(r.plan["privacy"][0]["id"], "p:advertising-id");
        assert!(
            r.plan["privacy"][0]["state"]
                .as_str()
                .unwrap()
                .contains("Import writes it")
        );
        let items = r.outcome["privacy"].as_array().unwrap();
        assert_eq!(items.len(), 2, "{items:?}");
        assert!(
            items
                .iter()
                .all(|i| i["ok"] == true && i["elevated"] == false)
        );
        // each stands now, on the test's table, and the variable was announced once
        for id in ["advertising-id", "env-dotnet-telemetry"] {
            assert_eq!(
                privacy::check(privacy::find(id).unwrap(), &*k.rig).state,
                privacy::State::AsChosen,
                "{id}"
            );
        }
        let log = k.rig.log.borrow();
        assert_eq!(log.iter().filter(|l| *l == "broadcast").count(), 1);
        drop(log);
        // the old values are in this import's own backup.json
        let doc = backup_doc(&r.outcome);
        assert_eq!(doc["kind"], "import");
        let reg = doc["registry"].as_array().unwrap();
        let old = |name: &str| {
            reg.iter()
                .find(|r| r["name"] == name)
                .unwrap_or_else(|| panic!("{name} in {reg:?}"))
        };
        assert_eq!(
            old("Enabled")["before"],
            json!({"type": "dword", "data": 1})
        );
        assert_eq!(old("DOTNET_CLI_TELEMETRY_OPTOUT")["before"], Value::Null);
        // no UAC was asked: a user item needs none (the test's process is the administrator)
        assert!(k.el.asked.borrow().is_empty());
    }

    #[test]
    fn import_sends_the_machine_items_in_one_elevated_child_with_the_imports_folder() {
        let (_d, env, src) = with_privacy(
            "priv-machine",
            &[
                "location",
                "error-reporting",
                "telemetry-services",
                "advertising-id",
            ],
        );
        let k = apply::kit::Kit::asking(&env);
        let r = go_kit(&env, &nothing(), &Table(vec![]), &opts_of(&src), &k);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        // one prompt, the exe it was given, the import's own folder, the machine items alone
        let asked = k.el.asked.borrow();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].0, Path::new(r"C:\fake\chatq-overlay.exe"));
        assert_eq!(
            asked[0].1,
            [
                "setup",
                "elevated",
                "--root",
                &*env.root.to_string_lossy(),
                "--backup",
                "import-20261211-101500",
                "location",
                "error-reporting",
                "telemetry-services",
            ]
        );
        drop(asked);
        let items = r.outcome["privacy"].as_array().unwrap();
        assert_eq!(items.len(), 4);
        assert_eq!(items[0]["id"], "advertising-id");
        assert!(
            items[1..]
                .iter()
                .all(|i| i["ok"] == true && i["elevated"] == true)
        );
        // the child's answer is in the import's folder, its old values in backup.json
        let dir = PathBuf::from(r.outcome["backup"].as_str().unwrap());
        assert!(dir.join(crate::maint::setup::elevate::RESULT).is_file());
        let doc = backup_doc(&r.outcome);
        let keys: Vec<&str> = doc["registry"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["key"].as_str().unwrap())
            .collect();
        assert!(keys.iter().any(|k| k.starts_with("HKCU\\")));
        assert!(keys.iter().any(|k| k.starts_with("HKLM\\")));
        assert!(
            doc["others"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["service"] == "WerSvc")
        );
        // Undo does not undo them, and says so
        let mut c = Collect::default();
        super::super::backups::undo(&env, &Table(vec![]), &stamp(), None, Mode::Plan, &mut c);
        let plan = c.outcome().unwrap();
        let others = plan["notUndone"]["others"].as_array().unwrap();
        assert!(
            others.iter().any(|r| r["service"] == "DiagTrack"),
            "{others:?}"
        );
    }

    #[test]
    fn import_with_the_uac_declined_is_partly_and_the_rest_goes_in() {
        let (_d, env, src) = with_privacy("priv-declined", &["advertising-id", "location"]);
        put(&src, "claude/CLAUDE.md", "# memory\n");
        let k = apply::kit::Kit::declining();
        let r = go_kit(&env, &nothing(), &Table(vec![]), &opts_of(&src), &k);
        assert_eq!(r.outcome["outcome"], "partly", "{}", r.outcome);
        // the files and the user item are in; the machine item is not
        assert!(env.claude.join("CLAUDE.md").is_file());
        assert_eq!(
            privacy::check(privacy::find("advertising-id").unwrap(), &*k.rig).state,
            privacy::State::AsChosen
        );
        assert_eq!(
            privacy::check(privacy::find("location").unwrap(), &*k.rig).state,
            privacy::State::Absent
        );
        let f = r.outcome["failed"].as_array().unwrap();
        assert_eq!(f.len(), 1, "{f:?}");
        assert_eq!(
            (f[0]["step"].as_str(), f[0]["what"].as_str()),
            (Some("privacy"), Some("location"))
        );
        assert!(f[0]["why"].as_str().unwrap().contains("UAC declined"));
        assert_eq!(out::exit_code(&r.outcome), 6);
        // nothing was written to the machine's HKLM
        assert!(k.rig.log.borrow().iter().all(|l| !l.contains("HKLM")));
    }

    #[test]
    fn import_leaves_alone_what_stands_and_what_is_not_ticked() {
        let (_d, env, src) = with_privacy("priv-none", &["advertising-id", "location"]);
        // advertising-id stands already; location is unticked in the plan
        let k = kit();
        *k.rig.t.borrow_mut() =
            privacy::fake::Table::default().with(privacy::find("advertising-id").unwrap());
        let o = Options {
            pick: Some(vec![]),
            ..opts_of(&src)
        };
        let r = go_kit(&env, &nothing(), &Table(vec![]), &o, &k);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        assert!(k.rig.log.borrow().is_empty(), "{:?}", k.rig.log.borrow());
        assert_eq!(r.outcome["privacy"], json!([]));
        // ticked but standing: nothing written, no UAC, the same
        let k = kit();
        *k.rig.t.borrow_mut() =
            privacy::fake::Table::default().with(privacy::find("advertising-id").unwrap());
        let (_d2, env2, src2) = with_privacy("priv-none2", &["advertising-id"]);
        let r = go_kit(&env2, &nothing(), &Table(vec![]), &opts_of(&src2), &k);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        assert!(k.rig.log.borrow().is_empty());
        assert_eq!(r.outcome["privacy"], json!([]));
        let _ = env;
    }

    #[test]
    fn import_skips_chat_manager_settings_when_not_installed() {
        let (_d, env, src) = folder(
            "no-cm",
            &[("chat-manager/config.json", "{\"quietMinutes\":30}")],
        );
        let r = go(&env, &nothing(), &src, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        assert_eq!(r.plan["chatManager"]["installed"], false);
        assert!(!env.paths().config().exists());
        assert!(
            r.outcome["todo"]
                .to_string()
                .contains("Import again from Maintenance once Chat Manager is installed")
        );
    }

    #[test]
    fn import_on_a_bare_pc_keeps_backups_beside_the_exe() {
        let (_d, env, src) = folder("bare", &[("claude/CLAUDE.md", "# R\n")]);
        let o = Options {
            root_by: "bare".into(),
            ..opts_of(&src)
        };
        let r = go_with(&env, &nothing(), &Table(vec![]), &o);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        assert_eq!(r.plan["root"], env.root.to_string_lossy().as_ref());
        assert_eq!(r.plan["chatManager"]["by"], "bare");
        let backup = PathBuf::from(r.outcome["backup"].as_str().unwrap());
        assert!(backup.starts_with(env.root.join("data").join("backups")));
        assert!(backup.join("backup.json").is_file());
    }

    #[test]
    fn import_from_the_zips_exe_finds_the_installed_root() {
        let d = scratch("import", "zip-exe-root");
        let home = d.join("home");
        let user = home.join("AppData/Roaming/Code/User");
        let installed = home.join("Tools/Chat-Session-Agent-Mk5");
        let env_there = Env::under(&home, &installed);
        install_loader(&env_there);
        // the zip's exe, extracted beside nothing: no root of its own
        let exe = d.join("Setup").join("chatq-overlay.exe");
        let found = crate::maint::root::find(None, &exe, &home, &user).unwrap();
        assert_eq!(found.by, "default folder");
        assert_eq!(found.dir, installed);
        assert!(found.installed());
        // an import in that root sees Chat Manager as installed
        let src = d.join("src");
        put(
            &src,
            "manifest.json",
            "{\"format\":1,\"home\":\"C:\\\\Users\\\\old\"}",
        );
        put(&src, "chat-manager/config.json", "{\"quietMinutes\":30}");
        let env = Env::under(&home, &found.dir);
        let o = Options {
            root_by: found.by.into(),
            ..opts_of(&src)
        };
        let r = go_with(&env, &nothing(), &Table(vec![]), &o);
        assert_eq!(r.plan["chatManager"]["installed"], true);
        assert_eq!(r.plan["chatManager"]["by"], "default folder");
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(env.paths().config()).unwrap()).unwrap()["quietMinutes"],
            30
        );
    }

    #[test]
    fn import_todo_keeps_the_scripts_login_sync_and_account_lines() {
        let (_d, env, src) = folder("todo", &[("claude/CLAUDE.md", "# R\n")]);
        let r = go(&env, &nothing(), &src, &[]);
        let todo: Vec<&str> = r.outcome["todo"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap())
            .collect();
        assert!(todo[0].starts_with("Logins stay behind: sign in again to Claude Code"));
        assert!(todo[1].starts_with("Don't sign in to VS Code Settings Sync"));
        assert!(todo[2].starts_with("Account-side privacy stays with each account"));
    }

    #[test]
    fn import_does_not_write_through_a_junction() {
        let (d, env, src) = folder("junction", &[("claude/skills/linked/x.md", "x\n")]);
        let elsewhere = d.join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::create_dir_all(env.claude.join("skills")).unwrap();
        let linked = env.claude.join("skills").join("linked");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&linked)
            .arg(&elsewhere)
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
        let r = go(&env, &nothing(), &src, &[]);
        assert_eq!(r.outcome["outcome"], "partly", "{}", r.outcome);
        assert!(
            !elsewhere.join("x.md").exists(),
            "written through the junction"
        );
        let why = r.outcome["failed"][0]["why"].as_str().unwrap();
        assert!(why.contains("link"), "{why}");
        // remove the junction itself, never what it points at
        fs::remove_dir(&linked).unwrap();
        assert!(elsewhere.exists());
    }

    #[test]
    fn import_clears_and_restores_read_only() {
        let (_d, env, src) = folder("read-only", &[("claude/CLAUDE.md", "# Theirs\n")]);
        set_mtime(&src.join("claude/CLAUDE.md"), 1_650_000_000).unwrap();
        put(&env.home, ".claude/CLAUDE.md", "# Mine\n");
        let target = env.claude.join("CLAUDE.md");
        let mut perm = fs::metadata(&target).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(&target, perm).unwrap();
        let r = go(&env, &nothing(), &src, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        assert_eq!(fs::read_to_string(&target).unwrap(), "# Theirs\n");
        let m = fs::metadata(&target).unwrap();
        assert!(m.permissions().readonly(), "the flag is set back");
        assert_eq!(export::unix_of(&m), Some(1_650_000_000));
        let held = tree(&env.backups_dir().join("import-20261211-101500/files"));
        assert_eq!(held["home/.claude/CLAUDE.md"], "# Mine\n");
        // let the sandbox be cleaned
        clear_read_only(&target).unwrap();
    }

    #[test]
    fn undo_refuses_while_vscode_runs() {
        let p = pair("undo-code", &[]);
        let r = go(&p.new, &nothing(), &p.zip, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let st2 = Stamp {
            made: "2026-12-12T08:00:00Z".into(),
            unix: 1_797_062_400,
            machine: "NEWPC".into(),
        };
        let busy = Table(vec![("Code", 21)]);
        let mut c = Collect::default();
        super::super::backups::undo(&p.new, &busy, &st2, None, Mode::Plan, &mut c);
        let plan = c.outcome().unwrap().clone();
        assert_eq!(plan["blockers"][0]["what"], "Code");
        let id = plan["planId"].as_str().unwrap().to_string();
        let before = tree(&p.new.home);
        let mut c = Collect::default();
        super::super::backups::undo(&p.new, &busy, &st2, None, Mode::Run(&id), &mut c);
        assert_eq!(c.outcome().unwrap()["outcome"], "refused");
        assert!(
            c.outcome().unwrap()["error"]
                .as_str()
                .unwrap()
                .contains("VS Code (pid 21)")
        );
        assert_eq!(tree(&p.new.home), before);
    }

    #[test]
    fn undo_refuses_while_claude_runs() {
        let p = pair("undo-claude", &[]);
        let r = go(&p.new, &nothing(), &p.zip, &[]);
        assert_eq!(r.outcome["outcome"], "imported", "{}", r.outcome);
        let st2 = Stamp {
            made: "2026-12-12T08:00:00Z".into(),
            unix: 1_797_062_400,
            machine: "NEWPC".into(),
        };
        let busy = Table(vec![("claude", 22)]);
        let mut c = Collect::default();
        super::super::backups::undo(&p.new, &busy, &st2, None, Mode::Plan, &mut c);
        let id = c.outcome().unwrap()["planId"].as_str().unwrap().to_string();
        let mut c = Collect::default();
        super::super::backups::undo(&p.new, &busy, &st2, None, Mode::Run(&id), &mut c);
        assert_eq!(c.outcome().unwrap()["outcome"], "refused");
        assert!(
            c.outcome().unwrap()["error"]
                .as_str()
                .unwrap()
                .contains("Claude Code (pid 22)")
        );
    }

    #[test]
    fn undo_after_plugin_and_mcp_adds_sees_no_change_since() {
        /// a `claude` that changes the settings file when it installs, as the
        /// real one does
        struct Touches {
            inner: Fake,
            file: PathBuf,
        }
        impl Runner for Touches {
            fn find(&self, p: &str) -> Option<PathBuf> {
                self.inner.find(p)
            }
            fn run(&self, c: &crate::maint::run::Cmd) -> io::Result<Ran> {
                if c.program == "claude" && c.args.iter().any(|a| a == "install" || a == "add-json")
                {
                    let mut t = fs::read_to_string(&self.file).unwrap_or_default();
                    t.push('\n');
                    fs::write(&self.file, t).unwrap();
                }
                self.inner.run(c)
            }
        }
        let (_d, env, src) = folder(
            "undo-adds",
            &[
                ("claude/settings.json", "{\"a\":1}"),
                (
                    "claude-plugins.json",
                    "{\"marketplaces\":[],\"plugins\":[{\"id\":\"p@mk\"}]}",
                ),
                (
                    "claude-mcp.json",
                    "{\"mcpServers\":{\"fs\":{\"command\":\"npx\"}}}",
                ),
            ],
        );
        let r = Touches {
            inner: Fake::new(&["claude"]),
            file: env.claude.join("settings.json"),
        };
        let out = go(&env, &r, &src, &[]);
        assert_eq!(out.outcome["outcome"], "imported", "{}", out.outcome);
        assert!(
            fs::read_to_string(env.claude.join("settings.json"))
                .unwrap()
                .ends_with("\n\n"),
            "the fake claude changed the file after Import wrote it"
        );
        let st2 = Stamp {
            made: "2026-12-12T08:00:00Z".into(),
            unix: 1_797_062_400,
            machine: "NEWPC".into(),
        };
        let mut c = Collect::default();
        super::super::backups::undo(&env, &Table(vec![]), &st2, None, Mode::Plan, &mut c);
        let plan = c.outcome().unwrap();
        assert!(
            plan["files"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["changedSince"] == false),
            "{plan}"
        );
        assert_eq!(plan["notUndone"]["installs"], json!(["pl:p@mk", "m:fs"]));
    }
}
