// `setup check` (docs/maintenance-spec.md 7.1, step 4.3): every row Check
// shows. The chosen privacy items come from privacy.rs ([privacy::check]); the
// rows here are the others, each judged the way its spec line says:
//
//   chatq-ask        the question hook is installed (`claude plugin list
//                    --json`), and not blocked by `allowManagedHooksOnly`
//   your-hooks       each hook command of the user's Claude settings names a
//                    script that is there
//   old-pre-restore  the `*.pre-restore` files the old script left under
//                    `~/.claude` and VS Code's user folder
//   history-backup   daily is chosen and the last pass is over 2 days old
//   token-saver      (step 6) the chosen mode against the hook's state: the
//                    saver's PreToolUse entry in chatq-ask's hooks.json, and
//                    the plugin version Claude Code lists against the one
//                    plugin.json says
//   wait-hook        (step 6, a note) another hook that also checks waits,
//                    while the saver is on
//
// Reading only: nothing here writes. Apply (apply.rs) writes the three rows
// that have an Apply: `old-pre-restore` (moves the files into
// `data/backups/pre-restore-<stamp>/`), `history-backup` (`backup run`) and
// `token-saver` (the saver switch again, hook/saver.rs). The reads go through
// the [Runner] (the plugin list), the clock the caller hands in, and an [Env]
// over a fixture in tests.

use std::path::{Path, PathBuf};
use std::time::Duration;

use chatq_core::setupchoices;
use chrono::{DateTime, NaiveDateTime, TimeDelta, Utc};
use serde_json::{Value, json};

use super::plugins;
use super::privacy::{self, Machine, State};
use super::view;
use crate::maint::backup::pass;
use crate::maint::env::Env;
use crate::maint::hook::wait::Mode;
use crate::maint::out::Sink;
use crate::maint::run::{Cmd, Runner};

pub const CHATQ_ASK: &str = "chatq-ask";
pub const HOOKS: &str = "your-hooks";
pub const PRE_RESTORE: &str = "old-pre-restore";
pub const HISTORY: &str = "history-backup";
pub const TOKEN_SAVER: &str = "token-saver";
pub const WAIT_HOOK: &str = "wait-hook";

/// The rows Apply can write; the others have no Apply.
pub const APPLYING: [&str; 3] = [PRE_RESTORE, HISTORY, TOKEN_SAVER];

/// A last pass older than this is due (spec 7.1: over 2 days).
const STALE: TimeDelta = TimeDelta::days(2);

/// Chat Manager's plugin as `claude plugin list` names it.
const PLUGIN: &str = "chatq-ask";
const PLUGIN_ID: &str = "chatq-ask@chatq-local";

/// One row of Check that is not a privacy item.
#[derive(Clone, Debug, PartialEq)]
pub struct Other {
    pub id: &'static str,
    pub text: &'static str,
    pub state: State,
    pub now: String,
    pub wanted: String,
    /// Apply can write this row when it is not as chosen
    pub apply: bool,
    /// what Apply would move (`old-pre-restore` only), sorted
    pub files: Vec<PathBuf>,
}

impl Other {
    /// `{"id","text","scope","chosen":true,"state","now","wanted","apply"}`:
    /// the shape of a privacy row (spec 7.1), and whether Apply writes it.
    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "text": self.text,
            "scope": "user",
            "chosen": true,
            "state": self.state.word(),
            "now": self.now,
            "wanted": self.wanted,
            "apply": self.apply,
        })
    }
}

fn row(
    id: &'static str,
    text: &'static str,
    state: State,
    now: impl Into<String>,
    wanted: &str,
    apply: bool,
) -> Other {
    Other {
        id,
        text,
        state,
        now: now.into(),
        wanted: wanted.to_string(),
        apply,
        files: Vec::new(),
    }
}

/// Whether `id` is a row of this module.
#[cfg(test)]
pub fn is_other(id: &str) -> bool {
    [
        CHATQ_ASK,
        HOOKS,
        PRE_RESTORE,
        HISTORY,
        TOKEN_SAVER,
        WAIT_HOOK,
    ]
    .contains(&id)
}

fn read_text(path: &Path) -> Option<String> {
    let b = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).into_owned())
}

// ---- chatq-ask --------------------------------------------------------------

/// `claude plugin list --json` as a list, or why there is none.
fn list_plugins(runner: &dyn Runner) -> Result<Vec<Value>, String> {
    if runner.find("claude").is_none() {
        return Err("claude was not found on PATH".to_string());
    }
    match runner
        .run(&Cmd::new("claude", &["plugin", "list", "--json"]).timeout(Duration::from_secs(60)))
    {
        Ok(r) if r.ok() => plugins::list_of(&r.stdout, "plugins")
            .ok_or_else(|| "claude plugin list gave no list".to_string()),
        Ok(r) => Err(format!(
            "claude plugin list failed{}",
            r.code.map(|c| format!(" (exit {c})")).unwrap_or_default()
        )),
        Err(e) => Err(format!("claude plugin list could not run: {e}")),
    }
}

/// The question hook: installed or not by `claude plugin list --json`, and
/// *blocked* when `allowManagedHooksOnly` is true in Claude's settings, as
/// Get-ChatqAskHookState judges (src/ask.ps1). No Apply: the watcher's start
/// puts it in place (Sync-ChatqAskHook).
pub fn chatq_ask(env: &Env, runner: &dyn Runner) -> Other {
    const TEXT: &str = "Chat Manager's question hook (chatq-ask) is installed in Claude Code";
    const WANTED: &str = "installed; the watcher's start puts it in place";
    let blocked =
        read_text(&env.claude.join("settings.json")).is_some_and(|t| blocked_by_policy(&t));
    let listed = list_plugins(runner).map(|l| {
        l.iter()
            .any(|p| matches!(plugins::plugin_id(p), Some(PLUGIN | PLUGIN_ID)))
    });
    let (state, now) = match (listed, blocked) {
        (Ok(true), false) => (State::AsChosen, "installed".to_string()),
        (Ok(true), true) => (
            State::Differs,
            "installed, but blocked: a policy allows managed hooks only".to_string(),
        ),
        (Ok(false), true) => (
            State::Differs,
            "not installed, and blocked: a policy allows managed hooks only".to_string(),
        ),
        (Ok(false), false) => (State::Absent, "not installed".to_string()),
        (Err(why), true) => (
            State::Differs,
            format!("blocked: a policy allows managed hooks only ({why})"),
        ),
        (Err(why), false) => (State::Unknown, why),
    };
    row(CHATQ_ASK, TEXT, state, now, WANTED, false)
}

/// `"allowManagedHooksOnly": true` in the settings text, as the script reads it.
fn blocked_by_policy(text: &str) -> bool {
    regex::Regex::new(r#""allowManagedHooksOnly"\s*:\s*true"#).is_ok_and(|re| re.is_match(text))
}

// ---- your-hooks -------------------------------------------------------------

/// The script extensions a hook command may name.
const SCRIPTS: [&str; 6] = [".py", ".ps1", ".sh", ".cmd", ".exe", ".js"];

/// A command's words, a quoted run one word with its quotes dropped.
fn words(cmd: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut cur, mut quote, mut any) = (String::new(), None::<char>, false);
    for c in cmd.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                any = true;
            }
            (None, c) if c.is_whitespace() => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The first path-like word of a command: one that ends in a script extension
/// and carries a folder (`/`, `\`) or starts with `~`.
fn path_word(cmd: &str) -> Option<String> {
    words(cmd).into_iter().find(|w| {
        let lower = w.to_ascii_lowercase();
        SCRIPTS.iter().any(|e| lower.ends_with(e))
            && (w.contains(['/', '\\']) || w.starts_with('~'))
    })
}

/// Where a word points: `~` is the home, `/c/Users/..` (Git Bash) is
/// `C:/Users/..`, and a full path is itself (spec 5.2.6's forms; a JSON-escaped
/// path is already plain here). A word with a variable in it, or a relative
/// one, points nowhere that can be told: None.
fn resolve(word: &str, home: &Path) -> Option<PathBuf> {
    if word.contains(['$', '%']) {
        return None;
    }
    if let Some(rest) = word.strip_prefix("~/").or_else(|| word.strip_prefix("~\\")) {
        return Some(home.join(rest));
    }
    let b = word.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b'/' {
        return Some(PathBuf::from(format!(
            "{}:/{}",
            (b[1] as char).to_ascii_uppercase(),
            &word[3..]
        )));
    }
    let p = Path::new(word);
    p.is_absolute().then(|| p.to_path_buf())
}

/// `(event, command)` of every hook of a settings document.
fn hook_commands(doc: &Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(events) = doc.get("hooks").and_then(Value::as_object) else {
        return out;
    };
    for (event, groups) in events {
        for g in groups.as_array().into_iter().flatten() {
            for h in g
                .get("hooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Some(c) = h.get("command").and_then(Value::as_str) {
                    out.push((event.clone(), c.to_string()));
                }
            }
        }
    }
    out
}

/// Each hook command of the user's Claude settings whose first path-like word
/// names a file that is not there is *differs*; no Apply, it is the user's
/// file. A command that names no script, or one whose path cannot be told (a
/// variable in it, a relative path), is not judged.
pub fn your_hooks(env: &Env) -> Other {
    const TEXT: &str = "Every script your Claude hooks name is there";
    const WANTED: &str = "every script a hook names is there";
    let path = env.claude.join("settings.json");
    let Some(text) = read_text(&path) else {
        return row(
            HOOKS,
            TEXT,
            State::AsChosen,
            "no settings.json, no hooks",
            WANTED,
            false,
        );
    };
    let Ok(doc) = serde_json::from_str::<Value>(&text) else {
        return row(
            HOOKS,
            TEXT,
            State::Unknown,
            "settings.json could not be read",
            WANTED,
            false,
        );
    };
    let commands = hook_commands(&doc);
    let missing: Vec<String> = commands
        .iter()
        .filter_map(|(event, cmd)| {
            let word = path_word(cmd)?;
            let at = resolve(&word, &env.home)?;
            (!at.exists()).then(|| format!("{event}: {word} is not there"))
        })
        .collect();
    if missing.is_empty() {
        let n = commands.len();
        let now = match n {
            0 => "no hooks".to_string(),
            1 => "1 hook command, its script is there".to_string(),
            n => format!("{n} hook commands, their scripts are there"),
        };
        row(HOOKS, TEXT, State::AsChosen, now, WANTED, false)
    } else {
        row(
            HOOKS,
            TEXT,
            State::Differs,
            missing.join("; "),
            WANTED,
            false,
        )
    }
}

// ---- token-saver, wait-hook -------------------------------------------------

/// The plugin chatq-ask as Chat Manager writes it: `data/claude-plugin/chatq-ask`.
fn plugin_dir(env: &Env) -> PathBuf {
    env.data().join("claude-plugin").join("chatq-ask")
}

fn json_of(path: &Path) -> Option<Value> {
    serde_json::from_str(&read_text(path)?).ok()
}

/// The mode the choices say (a newer file, or none, reads as off).
fn saver_mode(env: &Env) -> Mode {
    Mode::of(&setupchoices::read(&env.setup_dir().join("choices.json")).token_saver)
}

/// Whether a hooks.json holds the saver's entry: a PreToolUse command that
/// asks `hook wait` (spec 8.3).
fn holds_saver(doc: &Value) -> bool {
    hook_commands(doc)
        .iter()
        .any(|(event, cmd)| event == "PreToolUse" && cmd.contains("hook wait"))
}

/// Whether the plugin Chat Manager wrote holds the saver's entry.
pub fn plugin_holds_saver(env: &Env) -> bool {
    json_of(&plugin_dir(env).join("hooks").join("hooks.json")).is_some_and(|d| holds_saver(&d))
}

/// Whether Chat Manager has written the plugin at all.
pub fn plugin_written(env: &Env) -> bool {
    plugin_dir(env).exists()
}

/// The token saver: the chosen mode against the hook's state. Off: the plugin
/// holds no saver entry. Warn or Deny: it holds the entry, and `claude plugin
/// list --json` lists chatq-ask at the version plugin.json says. Apply is the
/// switch again with the chosen mode (spec 8.4).
pub fn token_saver(env: &Env, runner: &dyn Runner) -> Other {
    const TEXT: &str = "The token saver's hook is in Claude Code as you chose";
    let mode = saver_mode(env);
    let dir = plugin_dir(env);
    let held = plugin_holds_saver(env);
    let word = match mode {
        Mode::Off => {
            let (state, now) = if held {
                (State::Differs, "off, but the plugin still holds the hook")
            } else {
                (State::AsChosen, "off, no hook in the plugin")
            };
            let wanted = "off: no hook in the plugin; Apply takes it out";
            return row(TOKEN_SAVER, TEXT, state, now, wanted, true);
        }
        Mode::Warn => "Warn",
        Mode::Deny => "Deny",
    };
    let wanted = format!("{word}: the hook is in the plugin and Claude Code lists it");
    let differs = |now: String| row(TOKEN_SAVER, TEXT, State::Differs, now, &wanted, true);
    if !held {
        return differs(format!("{word} is chosen, but the plugin has no hook"));
    }
    if read_text(&env.claude.join("settings.json")).is_some_and(|t| blocked_by_policy(&t)) {
        return differs("blocked: a policy allows managed hooks only".to_string());
    }
    let written = json_of(&dir.join(".claude-plugin").join("plugin.json"))
        .and_then(|d| d["version"].as_str().map(str::to_string));
    let listed = list_plugins(runner).map(|l| {
        l.iter()
            .find(|p| matches!(plugins::plugin_id(p), Some(PLUGIN | PLUGIN_ID)))
            .map(|p| p["version"].as_str().unwrap_or("").to_string())
    });
    match (listed, written) {
        (Err(why), _) => row(TOKEN_SAVER, TEXT, State::Unknown, why, &wanted, true),
        (Ok(None), _) => row(
            TOKEN_SAVER,
            TEXT,
            State::Absent,
            "the plugin has the hook, but Claude Code does not list it",
            &wanted,
            true,
        ),
        (Ok(Some(have)), Some(want)) if have == want => row(
            TOKEN_SAVER,
            TEXT,
            State::AsChosen,
            format!("{word}: in the plugin, installed (version {have})"),
            &wanted,
            true,
        ),
        (Ok(Some(have)), Some(want)) => differs(format!(
            "Claude Code has version {have}; the plugin file says {want}"
        )),
        (Ok(Some(_)), None) => differs("the plugin's plugin.json cannot be read".to_string()),
    }
}

/// Whether a PreToolUse matcher (a regex, as Claude Code reads it) takes Bash
/// or Monitor; none, or `*`, takes every tool.
fn covers_waits(matcher: &str) -> bool {
    let m = matcher.trim();
    m.is_empty()
        || m == "*"
        || regex::Regex::new(&format!("^(?:{m})$"))
            .is_ok_and(|re| re.is_match("Bash") || re.is_match("Monitor"))
}

/// The scripts a PreToolUse hook of this settings or hooks document names
/// whose file name has `wait` in it, for a matcher that covers Bash or
/// Monitor.
fn wait_scripts(doc: &Value, out: &mut Vec<String>) {
    let groups = doc
        .get("hooks")
        .and_then(|h| h.get("PreToolUse"))
        .and_then(Value::as_array);
    for g in groups.into_iter().flatten() {
        if !covers_waits(g.get("matcher").and_then(Value::as_str).unwrap_or("")) {
            continue;
        }
        for h in g
            .get("hooks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(cmd) = h.get("command").and_then(Value::as_str) else {
                continue;
            };
            for w in words(cmd) {
                let lower = w.to_ascii_lowercase();
                let name = lower.rsplit(['/', '\\']).next().unwrap_or("");
                if SCRIPTS.iter().any(|e| lower.ends_with(e))
                    && name.contains("wait")
                    && !out.contains(&w)
                {
                    out.push(w);
                }
            }
        }
    }
}

/// The wait-checking scripts of the hooks a chat may run: every scope's
/// settings (the user's, the managed policy's, and the shared and local file
/// of each project folder the chats name), and each enabled plugin but
/// chatq-ask.
fn other_wait_hooks(env: &Env) -> Vec<String> {
    let mut found = Vec::new();
    for doc in view::settings_docs(env) {
        wait_scripts(&doc, &mut found);
    }
    let settings = json_of(&env.claude.join("settings.json")).unwrap_or(Value::Null);
    let installed = json_of(&env.claude.join("plugins").join("installed_plugins.json"));
    let plugins = installed
        .as_ref()
        .and_then(|d| d.get("plugins"))
        .and_then(Value::as_object);
    for (id, entries) in plugins.into_iter().flatten() {
        let name = id.split_once('@').map_or(id.as_str(), |(n, _)| n);
        let on = settings["enabledPlugins"][id.as_str()].as_bool() == Some(true);
        if name == PLUGIN || !on {
            continue;
        }
        let list: Vec<&Value> = match entries {
            Value::Array(a) => a.iter().collect(),
            o @ Value::Object(_) => vec![o],
            _ => Vec::new(),
        };
        for e in list {
            if let Some(dir) = e.get("installPath").and_then(Value::as_str)
                && let Some(doc) = json_of(&Path::new(dir).join("hooks").join("hooks.json"))
            {
                wait_scripts(&doc, &mut found);
            }
        }
    }
    found
}

/// While the saver is on: a note when another hook also checks waits, which
/// would deny what Warn only says. No Apply, it is the user's hook.
pub fn wait_hook(env: &Env) -> Option<Other> {
    if saver_mode(env) == Mode::Off {
        return None;
    }
    let script = other_wait_hooks(env).into_iter().next()?;
    Some(row(
        WAIT_HOOK,
        "No other hook checks waits beside the token saver",
        State::Note,
        format!(
            "Another hook also checks waits ({script}). With both on, its deny wins, so Warn here changes nothing; keep one."
        ),
        "one hook that checks waits",
        false,
    ))
}

// ---- old-pre-restore --------------------------------------------------------

/// The `*.pre-restore` files under `~/.claude` and VS Code's user folder, links
/// not followed, sorted. A folder that lies in the other is walked once.
pub fn pre_restore_files(env: &Env) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for root in [&env.claude, &env.vscode_user] {
        let mut files = Vec::new();
        pass::walk(root, "", &mut files);
        found.extend(files.into_iter().map(|(_, p)| p).filter(|p| {
            p.file_name().is_some_and(|n| {
                n.to_string_lossy()
                    .to_ascii_lowercase()
                    .ends_with(".pre-restore")
            })
        }));
    }
    found.sort();
    found.dedup();
    found
}

/// The count of `*.pre-restore` files. Apply moves them into
/// `data/backups/pre-restore-<stamp>/` under their relative paths.
pub fn pre_restore(env: &Env) -> Other {
    const TEXT: &str = "No old .pre-restore copies are left beside your files";
    let files = pre_restore_files(env);
    let (state, now, wanted) = if files.is_empty() {
        (State::AsChosen, "none".to_string(), "none".to_string())
    } else {
        (
            State::Differs,
            format!(
                "{} file{}",
                files.len(),
                if files.len() == 1 { "" } else { "s" }
            ),
            "none; Apply moves them into data\\backups\\pre-restore-<stamp>".to_string(),
        )
    };
    Other {
        files,
        ..row(PRE_RESTORE, TEXT, state, now, &wanted, true)
    }
}

// ---- history-backup ---------------------------------------------------------

/// When the last pass ran, from `data/setup/backup-last.json`'s `at`; None
/// when there is none or it will not read.
fn last_pass(env: &Env) -> Option<DateTime<Utc>> {
    let text = read_text(&env.setup_dir().join("backup-last.json"))?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let at = NaiveDateTime::parse_from_str(v["at"].as_str()?, "%Y-%m-%dT%H:%M:%SZ").ok()?;
    Some(at.and_utc())
}

fn ago(d: TimeDelta) -> String {
    let hours = d.num_hours();
    match hours {
        ..1 => "less than an hour ago".to_string(),
        1 => "1 hour ago".to_string(),
        2..48 => format!("{hours} hours ago"),
        _ => format!("{} days ago", hours / 24),
    }
}

/// The row as it stands, daily chosen or not: the last pass against `now`.
/// Apply: `backup run`.
pub fn history_row(env: &Env, now: DateTime<Utc>) -> Other {
    const TEXT: &str = "Chat history was backed up in the last 2 days";
    const WANTED: &str = "a pass in the last 2 days";
    match last_pass(env) {
        None => row(
            HISTORY,
            TEXT,
            State::Absent,
            "no pass has run",
            WANTED,
            true,
        ),
        Some(at) => {
            let age = now.signed_duration_since(at);
            let state = if age > STALE {
                State::Differs
            } else {
                State::AsChosen
            };
            row(
                HISTORY,
                TEXT,
                state,
                format!("last pass {}", ago(age)),
                WANTED,
                true,
            )
        }
    }
}

// ---- the whole of Check ------------------------------------------------------

/// The other rows Check shows, in order: the question hook, the token saver
/// (while it is on, or its hook is left in the plugin) and the note of another
/// wait hook, the user's hooks, the old copies, and the history backup when
/// daily is chosen.
pub fn others(env: &Env, runner: &dyn Runner, now: DateTime<Utc>) -> Vec<Other> {
    let mut v = vec![chatq_ask(env, runner)];
    let saver = token_saver(env, runner);
    if saver_mode(env) != Mode::Off || saver.state != State::AsChosen {
        v.push(saver);
    }
    v.extend(wait_hook(env));
    v.extend([your_hooks(env), pre_restore(env)]);
    if setupchoices::read(&env.setup_dir().join("choices.json"))
        .history
        .daily
    {
        v.push(history_row(env, now));
    }
    v
}

/// The other row named `id`, as Apply asks for it (the history row whether
/// daily is chosen or not: the user named it).
pub fn other(id: &str, env: &Env, runner: &dyn Runner, now: DateTime<Utc>) -> Option<Other> {
    match id {
        CHATQ_ASK => Some(chatq_ask(env, runner)),
        HOOKS => Some(your_hooks(env)),
        PRE_RESTORE => Some(pre_restore(env)),
        HISTORY => Some(history_row(env, now)),
        TOKEN_SAVER => Some(token_saver(env, runner)),
        _ => None,
    }
}

/// `setup check`: the chosen privacy items, then the other rows, as
/// `{"outcome":"checked","items":[...]}`. Each row says whether Apply writes
/// it. Only a chosen privacy item is read (choices.json); nothing is written.
pub fn run(
    env: &Env,
    m: &dyn Machine,
    runner: &dyn Runner,
    now: DateTime<Utc>,
    sink: &mut dyn Sink,
) {
    let choices = setupchoices::read(&env.setup_dir().join("choices.json"));
    let mut items: Vec<Value> = privacy::check_chosen(&choices.privacy, m)
        .iter()
        .map(|c| {
            let mut v = c.json();
            // Apply writes a row that is not as chosen, except PlatformIO not
            // installed yet (it applies once it is there)
            v["apply"] = json!(
                c.state == State::AsChosen
                    || privacy::find(c.id).is_some_and(|i| privacy::to_write(i, m))
            );
            v
        })
        .collect();
    items.extend(others(env, runner, now).iter().map(Other::json));
    sink.emit(json!({"outcome": "checked", "items": items}));
}

/// The refusal for an id that has no Apply.
pub fn no_apply(id: &str) -> Option<String> {
    match id {
        CHATQ_ASK => Some(format!(
            "{id} has no Apply: the watcher's start puts the hook in place"
        )),
        HOOKS => Some(format!("{id} has no Apply: the scripts are yours to fix")),
        WAIT_HOOK => Some(format!(
            "{id} has no Apply: the other hook is yours to keep or remove"
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use chrono::TimeZone;

    use super::*;
    use crate::maint::out::{self, Collect};
    use crate::maint::run::{Fake as FakeRunner, Ran};
    use crate::maint::scratch;
    use privacy::fake::Table;

    fn fx(name: &str) -> Env {
        let d = scratch("check", name);
        Env::under(&d.join("home"), &d.join("root"))
    }

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 16, 10, 0, 0).unwrap()
    }

    fn listing(json: &str) -> FakeRunner {
        FakeRunner::new(&["claude"]).reply(
            "claude",
            Ran {
                code: Some(0),
                stdout: json.into(),
                ..Ran::default()
            },
        )
    }

    // ---- chatq-ask

    #[test]
    fn chatq_ask_installed_absent_and_unknown() {
        let env = fx("ask");
        let installed =
            listing(r#"[{"id":"other@x"},{"id":"chatq-ask@chatq-local","version":"1"}]"#);
        let o = chatq_ask(&env, &installed);
        assert_eq!((o.state, o.now.as_str()), (State::AsChosen, "installed"));
        assert_eq!(installed.lines(), ["claude plugin list --json"]);
        // the list as an object, a plugin by its name
        let o = chatq_ask(&env, &listing(r#"{"plugins":[{"name":"chatq-ask"}]}"#));
        assert_eq!(o.state, State::AsChosen);
        // not in the list
        let o = chatq_ask(&env, &listing(r#"[{"id":"other@x"}]"#));
        assert_eq!((o.state, o.now.as_str()), (State::Absent, "not installed"));
        // the wanted words say who puts it in place, and there is no Apply
        assert!(o.wanted.contains("watcher's start"));
        assert!(!o.apply);
        // claude is not there, will not start, fails, or answers nonsense
        for r in [
            FakeRunner::new(&[]),
            FakeRunner::new(&["claude"]).fail("claude", std::io::ErrorKind::PermissionDenied),
            FakeRunner::new(&["claude"]).reply(
                "claude",
                Ran {
                    code: Some(1),
                    ..Ran::default()
                },
            ),
            listing("not json"),
        ] {
            assert_eq!(chatq_ask(&env, &r).state, State::Unknown);
        }
    }

    #[test]
    fn chatq_ask_blocked_by_managed_only() {
        let env = fx("blocked");
        put(
            &env.claude.join("settings.json"),
            "{\n  \"allowManagedHooksOnly\" :  true\n}",
        );
        let o = chatq_ask(&env, &listing(r#"[{"id":"chatq-ask@chatq-local"}]"#));
        assert_eq!(o.state, State::Differs);
        assert!(
            o.now.contains("blocked") && o.now.contains("installed"),
            "{}",
            o.now
        );
        let o = chatq_ask(&env, &listing("[]"));
        assert_eq!(o.state, State::Differs);
        assert!(o.now.contains("not installed"), "{}", o.now);
        // the policy shows even when the list could not be read
        assert_eq!(chatq_ask(&env, &FakeRunner::new(&[])).state, State::Differs);
        // false is not a block
        put(
            &env.claude.join("settings.json"),
            r#"{"allowManagedHooksOnly": false}"#,
        );
        assert_eq!(
            chatq_ask(&env, &listing(r#"[{"id":"chatq-ask"}]"#)).state,
            State::AsChosen
        );
    }

    // ---- your-hooks

    #[test]
    fn a_hook_naming_a_missing_script_differs() {
        let env = fx("hooks");
        let there = env.claude.join("hooks").join("guard-bash.py");
        put(&there, "# a guard\n");
        let gone = env.claude.join("hooks").join("guard-wait.py");
        let settings = serde_json::json!({
            "hooks": {
                "PreToolUse": [
                    {"matcher": "Bash", "hooks": [
                        {"type": "command", "command": "python ~/.claude/hooks/guard-bash.py"},
                        {"type": "command",
                         "command": format!("python \"{}\"", gone.to_string_lossy().replace('\\', "/"))},
                    ]},
                ],
                "Stop": [
                    {"hooks": [{"type": "command", "command": "\"~/.claude/hooks/old stop.cmd\" now"}]},
                    {"hooks": [{"type": "command", "command": "echo done"}]},
                ],
            }
        });
        put(&env.claude.join("settings.json"), &settings.to_string());
        let o = your_hooks(&env);
        assert_eq!(o.state, State::Differs, "{}", o.now);
        assert!(!o.apply);
        // the missing one is named under its event; the one that is there, and
        // the command with no script, are not
        assert!(
            o.now.contains("PreToolUse: ") && o.now.contains("guard-wait.py is not there"),
            "{}",
            o.now
        );
        assert!(!o.now.contains("guard-bash"), "{}", o.now);
        assert!(
            o.now
                .contains("Stop: ~/.claude/hooks/old stop.cmd is not there"),
            "{}",
            o.now
        );
        assert_eq!(o.now.matches(" is not there").count(), 2, "{}", o.now);
        // put the scripts there, and it is as chosen
        put(&gone, "# a guard\n");
        put(&env.claude.join("hooks").join("old stop.cmd"), "rem\n");
        let o = your_hooks(&env);
        assert_eq!(o.state, State::AsChosen, "{}", o.now);
        assert_eq!(o.now, "4 hook commands, their scripts are there");
    }

    #[test]
    fn a_hook_script_is_found_by_each_form_of_the_path() {
        let env = fx("forms");
        let one = env.claude.join("hooks").join("a.py");
        put(&one, "");
        let git_bash = format!(
            "/{}/{}",
            env.claude
                .to_string_lossy()
                .chars()
                .next()
                .unwrap()
                .to_ascii_lowercase(),
            env.claude.to_string_lossy()[3..].replace('\\', "/")
        );
        for cmd in [
            "python ~/.claude/hooks/a.py".to_string(),
            "python ~\\.claude\\hooks\\a.py".to_string(),
            format!("python {}", one.to_string_lossy()),
            format!("python {}", one.to_string_lossy().replace('\\', "/")),
            format!("python {git_bash}/hooks/a.py"),
            // a command that names no folder, a variable, a relative path: not judged
            "python a.py".to_string(),
            "python $HOME/missing.py".to_string(),
            "%USERPROFILE%\\missing.cmd".to_string(),
            "python ./missing.py".to_string(),
            "node".to_string(),
        ] {
            let doc = serde_json::json!({"hooks": {"Stop": [{"hooks": [{"command": cmd}]}]}});
            put(&env.claude.join("settings.json"), &doc.to_string());
            let o = your_hooks(&env);
            assert_eq!(o.state, State::AsChosen, "{cmd}: {}", o.now);
        }
        // and a miss is a miss in every form
        for cmd in [
            "python ~/.claude/hooks/none.py",
            "python ~\\.claude\\hooks\\none.py",
            &format!("python {git_bash}/hooks/none.py"),
        ] {
            let doc = serde_json::json!({"hooks": {"Stop": [{"hooks": [{"command": cmd}]}]}});
            put(&env.claude.join("settings.json"), &doc.to_string());
            assert_eq!(your_hooks(&env).state, State::Differs, "{cmd}");
        }
    }

    #[test]
    fn hooks_with_no_settings_or_unreadable_settings() {
        let env = fx("nosettings");
        let o = your_hooks(&env);
        assert_eq!(o.state, State::AsChosen);
        assert_eq!(o.now, "no settings.json, no hooks");
        put(&env.claude.join("settings.json"), "{ not json");
        assert_eq!(your_hooks(&env).state, State::Unknown);
        put(&env.claude.join("settings.json"), r#"{"model":"x"}"#);
        assert_eq!(your_hooks(&env).now, "no hooks");
        // a settings file with a BOM reads
        put(
            &env.claude.join("settings.json"),
            "\u{feff}{\"hooks\":{\"Stop\":[{\"hooks\":[{\"command\":\"python ~/x/none.py\"}]}]}}",
        );
        assert_eq!(your_hooks(&env).state, State::Differs);
    }

    #[test]
    fn words_keep_a_quoted_run_whole() {
        assert_eq!(
            words(r#"python "C:\a b\c.py" 'x y' z"#),
            ["python", r"C:\a b\c.py", "x y", "z"]
        );
        assert_eq!(words("  a   b "), ["a", "b"]);
        assert_eq!(words(r#"a "" b"#), ["a", "", "b"]);
        assert!(words("").is_empty());
    }

    // ---- old-pre-restore

    #[test]
    fn pre_restore_copies_are_counted_under_claude_and_vscode() {
        let env = fx("prerestore");
        let o = pre_restore(&env);
        assert_eq!((o.state, o.now.as_str()), (State::AsChosen, "none"));
        put(&env.claude.join("settings.json"), "{}");
        put(&env.claude.join("settings.json.pre-restore"), "old");
        put(&env.claude.join("agents").join("a.md.PRE-RESTORE"), "old");
        put(&env.vscode_user.join("settings.json.pre-restore"), "old");
        // not a copy: another name, or somewhere else
        put(&env.claude.join("pre-restore.txt"), "x");
        put(&env.home.join("Documents").join("x.pre-restore"), "x");
        let o = pre_restore(&env);
        assert_eq!(o.state, State::Differs);
        assert_eq!(o.now, "3 files");
        assert_eq!(o.files.len(), 3);
        assert!(o.apply && o.wanted.contains("pre-restore-<stamp>"));
        // one is one file
        fs::remove_file(env.claude.join("agents").join("a.md.PRE-RESTORE")).unwrap();
        fs::remove_file(env.vscode_user.join("settings.json.pre-restore")).unwrap();
        assert_eq!(pre_restore(&env).now, "1 file");
    }

    #[test]
    fn a_pre_restore_folder_that_holds_the_other_is_walked_once() {
        let mut env = fx("nested");
        // the VS Code folder inside the Claude folder
        env.vscode_user = env.claude.join("Code").join("User");
        put(&env.vscode_user.join("keybindings.json.pre-restore"), "old");
        assert_eq!(pre_restore_files(&env).len(), 1);
    }

    // ---- history-backup

    fn last(env: &Env, at: &str) {
        put(
            &env.setup_dir().join("backup-last.json"),
            &format!(r#"{{"at":"{at}","outcome":"backedUp"}}"#),
        );
    }

    #[test]
    fn the_history_row_is_due_after_two_days_or_with_no_pass() {
        let env = fx("history");
        let o = history_row(&env, now());
        assert_eq!(
            (o.state, o.now.as_str()),
            (State::Absent, "no pass has run")
        );
        assert!(o.apply);
        for (at, state, words) in [
            (
                "2026-12-16T09:30:00Z",
                State::AsChosen,
                "last pass less than an hour ago",
            ),
            (
                "2026-12-16T07:00:00Z",
                State::AsChosen,
                "last pass 3 hours ago",
            ),
            (
                "2026-12-14T11:00:00Z",
                State::AsChosen,
                "last pass 47 hours ago",
            ),
            // over 2 days: due
            (
                "2026-12-14T09:00:00Z",
                State::Differs,
                "last pass 2 days ago",
            ),
            (
                "2026-12-10T10:00:00Z",
                State::Differs,
                "last pass 6 days ago",
            ),
        ] {
            last(&env, at);
            let o = history_row(&env, now());
            assert_eq!((o.state, o.now.as_str()), (state, words), "{at}");
        }
        // a file that will not read is no pass
        put(&env.setup_dir().join("backup-last.json"), "nonsense");
        assert_eq!(history_row(&env, now()).state, State::Absent);
        // a pass dated after now (a clock moved back) is not due
        last(&env, "2026-12-17T10:00:00Z");
        assert_eq!(history_row(&env, now()).state, State::AsChosen);
    }

    #[test]
    fn the_history_row_shows_only_when_daily_is_chosen() {
        let env = fx("daily");
        let r = listing("[]");
        let ids = |env: &Env| -> Vec<&'static str> {
            others(env, &r, now()).iter().map(|o| o.id).collect()
        };
        assert_eq!(ids(&env), [CHATQ_ASK, HOOKS, PRE_RESTORE]);
        setupchoices::update(&env.setup_dir().join("choices.json"), |c| {
            c.history.daily = true
        })
        .unwrap();
        assert_eq!(ids(&env), [CHATQ_ASK, HOOKS, PRE_RESTORE, HISTORY]);
        // Apply may name it all the same
        let off = fx("daily-off");
        assert_eq!(other(HISTORY, &off, &r, now()).unwrap().id, HISTORY);
        assert!(other("location", &off, &r, now()).is_none());
    }

    // ---- the whole of Check

    #[test]
    fn check_reads_the_chosen_privacy_items_then_the_other_rows() {
        let env = fx("run");
        setupchoices::update(&env.setup_dir().join("choices.json"), |c| {
            c.privacy = vec!["advertising-id".into(), "location".into()]
        })
        .unwrap();
        put(&env.claude.join("settings.json.pre-restore"), "old");
        // advertising-id stands; location does not
        let m = Table::default().with(privacy::find("advertising-id").unwrap());
        let mut c = Collect::default();
        run(&env, &m, &listing("[]"), now(), &mut c);
        assert_eq!(c.0.len(), 1);
        let o = c.outcome().unwrap();
        assert_eq!(o["outcome"], "checked");
        assert_eq!(out::exit_code(o), 0);
        let items = o["items"].as_array().unwrap();
        let rows: Vec<(&str, &str)> = items
            .iter()
            .map(|i| (i["id"].as_str().unwrap(), i["state"].as_str().unwrap()))
            .collect();
        assert_eq!(
            rows,
            [
                ("advertising-id", "as chosen"),
                ("location", "absent"),
                ("chatq-ask", "absent"),
                ("your-hooks", "as chosen"),
                ("old-pre-restore", "differs"),
            ]
        );
        // each row has the spec's fields, and says whether Apply writes it
        for i in items {
            for k in [
                "id", "text", "scope", "chosen", "state", "now", "wanted", "apply",
            ] {
                assert!(i.get(k).is_some(), "{k} in {i}");
            }
            assert_eq!(i["chosen"], true);
        }
        let apply: Vec<bool> = items
            .iter()
            .map(|i| i["apply"].as_bool().unwrap())
            .collect();
        assert_eq!(apply, [true, true, false, false, true]);
        // nothing was written
        assert!(!env.backups_dir().exists());
    }

    #[test]
    fn a_choices_file_in_the_specs_shape_checks_the_update_policy_too() {
        // `updatePolicy` alone (spec 5.6), with the item not in `privacy`
        let env = fx("update-policy");
        put(
            &env.setup_dir().join("choices.json"),
            r#"{"format":1,"privacy":[],"updatePolicy":true}"#,
        );
        let mut c = Collect::default();
        run(&env, &Table::default(), &listing("[]"), now(), &mut c);
        let items = c.outcome().unwrap()["items"].as_array().unwrap().clone();
        assert_eq!(items[0]["id"], privacy::UPDATE_ITEM, "{items:?}");
        assert_eq!(items[0]["state"], "absent");
        assert_eq!(items[0]["apply"], true);
    }

    #[test]
    fn platformio_not_installed_yet_is_listed_absent_but_has_no_apply() {
        let env = fx("pio-apply");
        setupchoices::update(&env.setup_dir().join("choices.json"), |c| {
            c.privacy = vec!["platformio-telemetry".into()]
        })
        .unwrap();
        let apply_of = |m: Table| {
            let mut c = Collect::default();
            run(&env, &m, &listing("[]"), now(), &mut c);
            let i = c.outcome().unwrap()["items"][0].clone();
            (
                i["state"].as_str().unwrap().to_string(),
                i["apply"].clone(),
                i["now"].clone(),
            )
        };
        // not installed: absent, and Apply has nothing to write for it
        assert_eq!(
            apply_of(Table::default()),
            (
                "absent".to_string(),
                json!(false),
                json!("PlatformIO is not installed")
            )
        );
        // installed with its telemetry on (no key in appstate.json): differs
        let (state, apply, now_text) = apply_of(Table {
            pio: Some(false),
            ..Table::default()
        });
        assert_eq!(
            (state.as_str(), apply, now_text),
            ("differs", json!(true), json!("telemetry = on"))
        );
        // off: as chosen
        let m = Table::default().with(privacy::find("platformio-telemetry").unwrap());
        assert_eq!(apply_of(m).0, "as chosen");
    }

    #[test]
    fn check_writes_nothing_and_moves_nothing() {
        let env = fx("readonly");
        let f = env.claude.join("settings.json.pre-restore");
        put(&f, "old");
        let before = fs::metadata(&f).unwrap().modified().unwrap();
        run(
            &env,
            &Table::default(),
            &listing("[]"),
            now(),
            &mut Collect::default(),
        );
        assert!(f.is_file());
        assert_eq!(fs::metadata(&f).unwrap().modified().unwrap(), before);
        assert!(!env.data().exists());
    }

    // ---- token-saver, wait-hook (step 6)

    const SAVER_HOOK: &str = r#"{"hooks":{"PreToolUse":[{"matcher":"Bash|Monitor","hooks":[{"type":"command","command":"\"C:/t/chatq-overlay.exe\" hook wait"}]}]}}"#;

    /// The plugin as 6.2 leaves it: the saver's hook, at this version.
    fn plugin_with(env: &Env, hooks: &str, version: &str) {
        let dir = plugin_dir(env);
        put(&dir.join("hooks").join("hooks.json"), hooks);
        put(
            &dir.join(".claude-plugin").join("plugin.json"),
            &format!(r#"{{"name":"chatq-ask","version":"{version}"}}"#),
        );
    }

    fn choose(env: &Env, mode: &str) {
        setupchoices::update(&env.setup_dir().join("choices.json"), |c| {
            c.token_saver = mode.into()
        })
        .unwrap();
    }

    #[test]
    fn the_saver_row_reads_hooks_json_and_the_plugin_version() {
        let env = fx("saver-row");
        let listed = |v: &str| {
            listing(&format!(
                r#"[{{"id":"chatq-ask@chatq-local","version":"{v}"}}]"#
            ))
        };
        let row_of = |r: &FakeRunner| token_saver(&env, r);

        // off, and no hook in the plugin: as chosen, and not shown in the list
        let o = row_of(&listed("1.0.0"));
        assert_eq!((o.state, o.apply), (State::AsChosen, true));
        assert!(
            !others(&env, &listed("1.0.0"), now())
                .iter()
                .any(|r| r.id == TOKEN_SAVER)
        );
        // off, the plugin still holds the hook: differs, and it is shown
        plugin_with(&env, SAVER_HOOK, "1.0.0");
        let o = row_of(&listed("1.0.0"));
        assert_eq!(o.state, State::Differs);
        assert!(o.now.contains("still holds the hook"), "{}", o.now);
        assert!(
            others(&env, &listed("1.0.0"), now())
                .iter()
                .any(|r| r.id == TOKEN_SAVER)
        );

        // warn: the hook in the plugin file and the listed version agree
        choose(&env, "warn");
        let o = row_of(&listed("1.0.0"));
        assert_eq!(o.state, State::AsChosen, "{}", o.now);
        assert!(o.now.contains("version 1.0.0"), "{}", o.now);
        // Claude Code has another version than the file
        let o = row_of(&listed("0.9.0"));
        assert_eq!(o.state, State::Differs);
        assert!(
            o.now.contains("0.9.0") && o.now.contains("1.0.0"),
            "{}",
            o.now
        );
        // Claude Code does not list it
        let o = row_of(&listing(r#"[{"id":"other@x"}]"#));
        assert_eq!(o.state, State::Absent);
        // claude cannot be asked: unknown, and the row still has its Apply
        let o = row_of(&FakeRunner::new(&[]));
        assert_eq!((o.state, o.apply), (State::Unknown, true));
        // the hook was never written: warn is chosen, the plugin has none
        plugin_with(&env, r#"{"hooks":{"PreToolUse":[]}}"#, "1.0.0");
        let o = row_of(&listed("1.0.0"));
        assert_eq!(o.state, State::Differs);
        assert!(o.now.contains("no hook"), "{}", o.now);
        // a hook that is not `hook wait` is not the saver's
        plugin_with(
            &env,
            r#"{"hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"python x.py"}]}]}}"#,
            "1.0.0",
        );
        assert_eq!(row_of(&listed("1.0.0")).state, State::Differs);

        // deny reads the same; a policy that allows managed hooks only blocks it
        plugin_with(&env, SAVER_HOOK, "1.0.0");
        choose(&env, "deny");
        assert_eq!(row_of(&listed("1.0.0")).state, State::AsChosen);
        put(
            &env.claude.join("settings.json"),
            r#"{"allowManagedHooksOnly": true}"#,
        );
        let o = row_of(&listed("1.0.0"));
        assert_eq!(o.state, State::Differs);
        assert!(o.now.contains("blocked"), "{}", o.now);

        // the row is in the whole of Check, and Apply names it
        let mut c = Collect::default();
        run(&env, &Table::default(), &listed("1.0.0"), now(), &mut c);
        let items = c.outcome().unwrap()["items"].as_array().unwrap().clone();
        let at = items
            .iter()
            .position(|i| i["id"] == TOKEN_SAVER)
            .expect("the row");
        assert_eq!(items[at]["apply"], true);
        assert_eq!(
            other(TOKEN_SAVER, &env, &listed("1.0.0"), now())
                .unwrap()
                .id,
            TOKEN_SAVER
        );
    }

    #[test]
    fn another_wait_hook_is_noted_while_the_saver_is_on() {
        let env = fx("wait-note");
        let guard = env.claude.join("hooks").join("guard-wait.py");
        put(&guard, "# a guard\n");
        let settings = format!(
            r#"{{"hooks":{{"PreToolUse":[{{"matcher":"Bash","hooks":[{{"type":"command","command":"python \"{}\""}}]}}]}}}}"#,
            guard.to_string_lossy().replace('\\', "/")
        );
        put(&env.claude.join("settings.json"), &settings);
        // the saver off: nothing to say
        assert!(wait_hook(&env).is_none());
        // on: a note, no Apply, and the other hook named by its script
        choose(&env, "warn");
        let o = wait_hook(&env).expect("a note");
        assert_eq!((o.id, o.state, o.apply), (WAIT_HOOK, State::Note, false));
        assert!(
            o.now.contains("guard-wait.py") && o.now.contains("keep one"),
            "{}",
            o.now
        );
        assert_eq!(State::Note.word(), "note");
        assert!(no_apply(WAIT_HOOK).unwrap().contains("no Apply"));
        // it comes after the saver's row and before your-hooks, in Check
        let mut c = Collect::default();
        run(&env, &Table::default(), &listing("[]"), now(), &mut c);
        let ids: Vec<String> = c.outcome().unwrap()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(ids, [CHATQ_ASK, TOKEN_SAVER, WAIT_HOOK, HOOKS, PRE_RESTORE]);
        let items = c.outcome().unwrap()["items"].as_array().unwrap().clone();
        assert_eq!(items[2]["state"], "note");
        assert_eq!(items[2]["apply"], false);

        // a matcher that takes neither Bash nor Monitor is no wait hook
        put(
            &env.claude.join("settings.json"),
            &settings.replace("\"Bash\"", "\"Edit\""),
        );
        assert!(wait_hook(&env).is_none());
        // a script that has nothing of waiting in its name is not one either
        put(
            &env.claude.join("settings.json"),
            &settings.replace("guard-wait.py", "guard-bash.py"),
        );
        assert!(wait_hook(&env).is_none());

        // an enabled plugin's hooks count; chatq-ask's own and a disabled one's do not
        put(
            &env.claude.join("settings.json"),
            r#"{"enabledPlugins":{"mine@m":true,"off@m":false,"chatq-ask@chatq-local":true}}"#,
        );
        let mut paths = Vec::new();
        for (name, script) in [
            ("mine", "wait-less.js"),
            ("off", "no-wait.js"),
            ("chatq-ask", "wait.js"),
        ] {
            let dir = env.claude.join("plugins").join("cache").join(name);
            put(
                &dir.join("hooks").join("hooks.json"),
                &format!(
                    r#"{{"hooks":{{"PreToolUse":[{{"matcher":"Bash|Monitor","hooks":[{{"type":"command","command":"node {script}"}}]}}]}}}}"#
                ),
            );
            paths.push((
                format!(
                    "{name}@{}",
                    if name == "chatq-ask" {
                        "chatq-local"
                    } else {
                        "m"
                    }
                ),
                dir,
            ));
        }
        let listed: serde_json::Map<String, Value> = paths
            .iter()
            .map(|(id, dir)| (id.clone(), json!([{"installPath": dir.to_string_lossy()}])))
            .collect();
        put(
            &env.claude.join("plugins").join("installed_plugins.json"),
            &json!({"version": 2, "plugins": listed}).to_string(),
        );
        let o = wait_hook(&env).expect("the enabled plugin's");
        assert!(o.now.contains("wait-less.js"), "{}", o.now);
        assert!(
            !o.now.contains("no-wait.js") && !o.now.contains("(wait.js"),
            "{}",
            o.now
        );
    }

    /// The user's guard may sit in any scope: a project folder a chat names
    /// (its shared or its local file), or a managed policy.
    #[test]
    fn another_wait_hook_is_found_in_a_projects_or_managed_settings() {
        let hook = |script: &str| {
            format!(
                r#"{{"hooks":{{"PreToolUse":[{{"matcher":"Bash","hooks":[{{"type":"command","command":"python {script}"}}]}}]}}}}"#
            )
        };
        let named = |env: &Env, key: &str, folder: &Path| {
            std::fs::create_dir_all(folder).unwrap();
            put(
                &env.claude.join("projects").join(key).join("a.jsonl"),
                &format!(
                    "{{\"cwd\":{}}}\n",
                    serde_json::to_string(&folder.to_string_lossy()).unwrap()
                ),
            );
        };
        for (name, file) in [
            ("shared", ".claude/settings.json"),
            ("local", ".claude/settings.local.json"),
        ] {
            let env = fx(&format!("wait-project-{name}"));
            choose(&env, "warn");
            let folder = env.home.join("work").join("app");
            named(&env, "C--work-app", &folder);
            assert!(wait_hook(&env).is_none(), "{name}: nothing yet");
            put(&folder.join(file), &hook("guard-wait.py"));
            let o = wait_hook(&env).unwrap_or_else(|| panic!("{name}: a note"));
            assert!(o.now.contains("guard-wait.py"), "{name}: {}", o.now);
        }
        // a project no chat names is not looked at
        let env = fx("wait-project-unnamed");
        choose(&env, "warn");
        let folder = env.home.join("work").join("other");
        std::fs::create_dir_all(&folder).unwrap();
        put(
            &folder.join(".claude").join("settings.json"),
            &hook("guard-wait.py"),
        );
        assert!(wait_hook(&env).is_none());
        // a managed policy, the file and its drop-in folder
        for file in ["managed-settings.json", "managed-settings.d/10-a.json"] {
            let env = fx(&format!("wait-managed-{}", file.len()));
            choose(&env, "deny");
            assert!(wait_hook(&env).is_none());
            put(&env.managed.join(file), &hook("guard-wait.py"));
            let o = wait_hook(&env).unwrap_or_else(|| panic!("{file}: a note"));
            assert!(o.now.contains("guard-wait.py"), "{file}: {}", o.now);
        }
    }

    #[test]
    fn rows_without_an_apply_say_why() {
        assert!(no_apply(CHATQ_ASK).unwrap().contains("watcher"));
        assert!(no_apply(HOOKS).is_some());
        assert!(no_apply(PRE_RESTORE).is_none() && no_apply(HISTORY).is_none());
        assert!(
            APPLYING
                .iter()
                .all(|id| is_other(id) && no_apply(id).is_none())
        );
    }
}
