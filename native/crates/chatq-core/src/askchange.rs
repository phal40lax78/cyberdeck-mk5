//! Turning on and off what the plugin chatq-ask holds, for the setup window:
//! in a fixed order. The order is
//! the point: a key that makes a hook act is set only once the hook is
//! installed, and cleared before it is taken out, so a step that fails leaves
//! no chat waiting on a hook that is not there and no hook acting for a
//! setting that reads off. `-Manual` and `-AskWait` are chatnotify's alone
//! ([set_ask_manual], [set_ask_wait]). Claude Code's CLI comes in as a value.
//! Vectors: native/vectors/ask-change.json.

use crate::askhook::config::ask_config;
use crate::askplugin::{self, Cli, Setup, Want};
use crate::config::read_config;
use crate::configfile;
use crate::json::{get, truthy};
use crate::pairing::{key_of, set};
use crate::paths::Paths;
use crate::replyconfig;
use crate::time::Flavour;
use serde_json::{Map, Value, json};
use std::path::Path;

/// One line of what was done, as the window takes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    /// `ok`, `warn` or `dim`: PowerShell's Green, Yellow and DarkGray
    pub tone: &'static str,
    pub code: Option<&'static str>,
}

fn line(text: impl Into<String>, tone: &'static str, code: Option<&'static str>) -> Line {
    Line {
        text: text.into(),
        tone,
        code,
    }
}

/// `$ins.Say` of an install that holds the question hook.
const ASK_INSTALLED: &str = "the question hook is installed as the Claude Code plugin chatq-ask - new chats can be answered from the phone; reload a VS Code window for the chats open in it";

/// Can `name`'s block of config.json take a key: PowerShell adds one to a
/// value that is set and no object in a way of its own.
pub fn block_fits(cfg: &Value, name: &str) -> bool {
    let v = get(Some(cfg), name);
    !truthy(v) || v.is_some_and(Value::is_object)
}

/// `<block>.<key>` set, read and saved under config.json's lock.
fn put(s: &Setup, block: &str, key: &str, v: impl Into<Value>) -> Result<(), String> {
    let v = v.into();
    configfile::change(s.paths, s.fl, |cfg| {
        let mut b = key_of(cfg, block)
            .and_then(|k| cfg.get(&k))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_else(Map::new);
        set(&mut b, key, v);
        set(cfg, block, Value::Object(b));
        Ok(true)
    })
    .map_err(String::from)
}

/// `permit.chats` as it was before a change that could not be finished.
pub fn put_back_permit_chats(p: &Paths, fl: Flavour, was: &Value) -> Result<(), String> {
    configfile::change(p, fl, |cfg| {
        let Some(k) = key_of(cfg, "permit") else {
            return Ok(false);
        };
        let Some(mut b) = cfg.get(&k).and_then(Value::as_object).cloned() else {
            return Ok(false);
        };
        set(&mut b, "chats", was.clone());
        set(cfg, "permit", Value::Object(b));
        Ok(true)
    })
    .map_err(String::from)
}

/// The plugin as the config as it stands wants it, with `change` for what is
/// not saved yet.
fn want(s: &Setup, change: impl FnOnce(&mut Want)) -> Want {
    let cfg = read_config(&s.paths.config(), s.fl);
    let mut w = askplugin::wanted(&cfg, askplugin::saver_on(s.paths), s.fl);
    change(&mut w);
    w.at(&s.site)
}

/// What the config still wants of the plugin and cannot be written, chatqd
/// not being here: a plugin that holds it is neither rewritten nor removed.
fn needs_chatqd(s: &Setup) -> Option<Want> {
    let cfg = read_config(&s.paths.config(), s.fl);
    let w = askplugin::wanted(&cfg, askplugin::saver_on(s.paths), s.fl);
    let there = Path::new(&s.paths.data).join("claude-plugin").is_dir();
    (s.site.exe.is_none() && there && (w.permits || w.checkpoint)).then_some(w)
}

/// The plugin installed or updated to hold `want`; the inner Err is its own
/// words, the outer one a file that could not be written.
fn install(s: &Setup, want: Want, cli: Cli) -> Result<Result<(), String>, String> {
    askplugin::install(&Setup { want, ..*s }, cli).map_err(|e| e.to_string())
}

/// `-AskWait`, its range checked by the caller.
pub fn set_ask_wait(s: &Setup, minutes: u32) -> Result<Vec<Line>, String> {
    put(s, "ask", "waitMinutes", minutes)?;
    Ok(vec![line(
        format!(
            "a question is held for the phone {minutes} min - the dialog stays open either way"
        ),
        "ok",
        None,
    )])
}

/// The hooks block `-Manual` prints for the user's own Claude settings:
/// `command` is the PowerShell hook's line, which is what reading the ask
/// hook's state for `-Manual` looks for.
pub fn manual_block(command: &str) -> Value {
    json!({"hooks": {"PermissionRequest": [{"matcher": "AskUserQuestion", "hooks": [{
        "type": "command",
        "command": command,
        "timeout": 720 * 60 + 60,
        "statusMessage": "chatq: your phone can answer this too",
    }]}]}})
}

/// `-Ask on -Manual`: nothing is run for the question's hook. The other hooks
/// of the plugin, which have no settings to be pasted into, are installed
/// without it; then the keys, and `command`'s block to paste.
pub fn set_ask_manual(s: &Setup, cli: Cli, command: &str) -> Result<Vec<Line>, String> {
    let w = want(s, |w| w.ask = false);
    let say = if w.any() {
        if let Err(say) = install(s, w, cli)? {
            let text = format!("questions from the phone stay off - {say}");
            return Ok(vec![line(text, "warn", None)]);
        }
        format!(
            "add this to your Claude settings (~/.claude/settings.json), merged into any hooks already there - {} in the Claude Code plugin chatq-ask:",
            holds_verb(&w)
        )
    } else {
        "add this to your Claude settings (~/.claude/settings.json), merged into any hooks already there:"
            .to_string()
    };
    put(s, "ask", "on", true)?;
    put(s, "ask", "manual", true)?;
    let mut out = on_lines(s, say);
    let block = serde_json::to_string_pretty(&manual_block(command)).map_err(|e| e.to_string())?;
    out.insert(2, line(block, "code", None));
    Ok(out)
}

/// The plugin verb those holds read as in the message.
fn holds_verb(w: &Want) -> String {
    let t = askplugin::holds_text(w);
    let verb = if t.ends_with("hooks") { "are" } else { "is" };
    format!("{t} {verb}")
}

/// What `-Ask on` says once it is.
fn on_lines(s: &Setup, say: String) -> Vec<Line> {
    let mut out = vec![
        line(
            "questions from the phone on - a chat you run yourself that asks a question can be answered from the board or its alert; the PC's dialog stays open too",
            "ok",
            None,
        ),
        line(say, "dim", None),
    ];
    let cfg = read_config(&s.paths.config(), s.fl);
    if !replyconfig::read(&cfg, s.now, s.fl).links {
        out.push(line(
            "no phone is paired - the questions only show at the PC (chatnotify -Pair)",
            "warn",
            Some("ask-no-pair"),
        ));
    }
    out
}

/// `-Ask on|off`. The Err is what PowerShell would have thrown: the lock held
/// by another, or a file that could not be written.
pub fn set_ask(s: &Setup, cli: Cli, on: bool) -> Result<Vec<Line>, String> {
    let mut out = Vec::new();
    if on {
        let w = want(s, |w| w.ask = true);
        if !w.ask {
            return Ok(vec![line(
                "questions from the phone need chatqd, which is not in use here - not switched on",
                "warn",
                Some("ask-no-chatqd"),
            )]);
        }
        if let Err(say) = install(s, w, &mut *cli)? {
            let text = format!("questions from the phone stay off - {say}");
            return Ok(vec![line(text, "warn", None)]);
        }
        put(s, "ask", "on", true)?;
        put(s, "ask", "manual", false)?;
        return Ok(on_lines(s, ASK_INSTALLED.to_string()));
    }
    let manual = ask_config(&read_config(&s.paths.config(), s.fl), s.fl).manual;
    put(s, "ask", "on", false)?;
    if manual {
        out.push(line(
            "questions from the phone off - take the PermissionRequest hook naming ask-hook out of your Claude settings",
            "dim",
            None,
        ));
        return Ok(out);
    }
    if let Some(left) = needs_chatqd(s) {
        out.push(line(
            format!(
                "questions from the phone off - the plugin chatq-ask is left as it is for {}: chatqd is not here to write it again",
                askplugin::holds_text(&left)
            ),
            "dim",
            None,
        ));
        return Ok(out);
    }
    let left = want(s, |_| {});
    out.push(if left.any() {
        // the plugin stays for the other hooks, without the question's
        match install(s, left, cli)? {
            Ok(()) => line(
                format!(
                    "questions from the phone off - the plugin chatq-ask stays for {}",
                    askplugin::holds_text(&left)
                ),
                "dim",
                None,
            ),
            Err(say) => line(
                format!(
                    "questions from the phone off, but the plugin still holds the question hook - {say}; chatnotify -Ask off again"
                ),
                "warn",
                Some("ask-hook-kept"),
            ),
        }
    } else {
        match askplugin::uninstall(s, cli) {
            Ok(()) => line(
                "questions from the phone off - the question hook is removed",
                "dim",
                None,
            ),
            Err(say) => line(
                format!(
                    "questions from the phone off, but the plugin is still installed - {say}; chatnotify -Ask off again"
                ),
                "warn",
                Some("ask-plugin-kept"),
            ),
        }
    });
    Ok(out)
}

/// `-PermitChats on|off`: approvals in the user's own chats. The Err as
/// [set_ask]'s.
pub fn set_permit_chats(s: &Setup, cli: Cli, on: bool) -> Result<Vec<Line>, String> {
    if on {
        // there is no PowerShell approval hook, so no chatqd means no hook
        let w = want(s, |w| w.permits = cfg!(windows));
        if !w.permits {
            return Ok(vec![line(
                "approvals in your own chats need chatqd, which is not in use here - not switched on",
                "warn",
                Some("permit-chats-no-chatqd"),
            )]);
        }
        if let Err(say) = install(s, w, cli)? {
            let text = format!("approvals in your own chats stay off - {say}");
            return Ok(vec![line(text, "warn", None)]);
        }
        put(s, "permit", "chats", true)?;
        let mut out = vec![line(
            "approvals in your own chats on - open chats pick it up after the VS Code window reloads or the terminal chat restarts; an Allow on the phone runs a command on this PC",
            "ok",
            None,
        )];
        let rc = replyconfig::read(&read_config(&s.paths.config(), s.fl), s.now, s.fl);
        if !rc.paired {
            out.push(line(
                "no phone is paired, so the prompts only show at the PC - chatnotify -Pair",
                "warn",
                Some("permit-chats-no-pair"),
            ));
        } else if !rc.on {
            out.push(line(
                "replies from the phone are off, so the prompts only show at the PC - chatnotify -Reply on",
                "warn",
                Some("permit-chats-reply-off"),
            ));
        }
        return Ok(out);
    }
    put(s, "permit", "chats", false)?;
    if let Some(left) = needs_chatqd(s) {
        return Ok(vec![line(
            format!(
                "approvals in your own chats off - the plugin chatq-ask is left as it is for {}: chatqd is not here to write it again",
                askplugin::holds_text(&left)
            ),
            "dim",
            None,
        )]);
    }
    let left = want(s, |_| {});
    let said = if left.any() {
        match install(s, left, cli)? {
            Ok(()) => line("approvals in your own chats off", "dim", None),
            Err(say) => line(
                format!(
                    "approvals in your own chats off, but the plugin still holds their hook - {say}; chatnotify -PermitChats off again"
                ),
                "warn",
                Some("permit-hook-kept"),
            ),
        }
    } else {
        match askplugin::uninstall(s, cli) {
            Ok(()) => line(
                "approvals in your own chats off - the plugin chatq-ask is removed",
                "dim",
                None,
            ),
            Err(say) => line(
                format!(
                    "approvals in your own chats off, but the plugin is still installed - {say}; chatnotify -PermitChats off again"
                ),
                "warn",
                Some("permit-plugin-kept"),
            ),
        }
    };
    Ok(vec![said])
}
