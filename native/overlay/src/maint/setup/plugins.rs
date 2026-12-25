// Claude plugins and user MCP servers, and the two keys of Claude's
// settings.json that name them (docs/maintenance-spec.md 5.1.5, 5.2.3 steps 3,
// 8 and 9; D14, D26; step 2.5). Pure rules over parsed JSON, and the reads of
// `claude plugin list --json` and `claude plugin marketplace list --json`
// through the [Runner]; the writes are import.rs's.

use std::time::Duration;

use serde_json::{Map, Value, json};

use super::secrets;
use crate::maint::run::{Cmd, Runner};

/// Chat Manager's own marketplace, and the prefix of its plugins' and
/// settings entries: put back by Chat Manager on the other PC, not carried.
const OWN_MARKETPLACE: &str = "chatq-local";

/// The kind of a marketplace's source (`github`, `git`, `url`, `directory`,
/// `file`), whether `source` is a word or an object carrying one.
fn kind_of(m: &Value) -> Option<&str> {
    let s = m.get("source")?;
    s.as_str()
        .or_else(|| s.get("source").and_then(Value::as_str))
}

/// A marketplace's field, at its top or inside an object `source`.
fn field<'a>(m: &'a Value, name: &str) -> Option<&'a str> {
    m.get(name)
        .or_else(|| m.get("source").and_then(|s| s.get(name)))
        .and_then(Value::as_str)
}

fn local(m: &Value) -> bool {
    matches!(kind_of(m), Some("directory" | "file"))
}

/// What `claude plugin marketplace add` is given for a marketplace
/// (spec 5.1.5's table).
#[derive(Debug, PartialEq, Eq)]
pub enum Arg {
    Add(String),
    /// a path of the other PC: never exported, never added
    Never,
    /// a source this version does not know how to add
    Unknown,
}

pub fn marketplace_arg(m: &Value) -> Arg {
    match kind_of(m) {
        Some("github") => field(m, "repo").map_or(Arg::Unknown, |r| Arg::Add(r.to_string())),
        Some("git" | "url") => field(m, "url").map_or(Arg::Unknown, |u| Arg::Add(u.to_string())),
        Some("directory" | "file") => Arg::Never,
        _ => Arg::Unknown,
    }
}

/// The list of objects a `--json` answer holds: the answer itself when it is
/// a list, else the list under `key`.
pub fn list_of(stdout: &str, key: &str) -> Option<Vec<Value>> {
    let v: Value = serde_json::from_str(stdout.trim()).ok()?;
    match v {
        Value::Array(a) => Some(a),
        Value::Object(mut o) => match o.remove(key)? {
            Value::Array(a) => Some(a),
            _ => None,
        },
        _ => None,
    }
}

/// A plugin's id, as [Get-ChatqAskHookState](src/ask.ps1) reads it: `id`,
/// else `name`.
pub fn plugin_id(p: &Value) -> Option<&str> {
    p.get("id")
        .or_else(|| p.get("name"))
        .and_then(Value::as_str)
}

/// The names of the marketplaces and the ids of the plugins this PC has;
/// None for a list the program would not give.
pub fn installed(runner: &dyn Runner) -> (Option<Vec<Value>>, Option<Vec<Value>>) {
    if runner.find("claude").is_none() {
        return (None, None);
    }
    let ask = |args: &[&str], key: &str| {
        runner
            .run(&Cmd::new("claude", args).timeout(Duration::from_secs(60)))
            .ok()
            .filter(|r| r.ok())
            .and_then(|r| list_of(&r.stdout, key))
    };
    (
        ask(&["plugin", "marketplace", "list", "--json"], "marketplaces"),
        ask(&["plugin", "list", "--json"], "plugins"),
    )
}

/// `claude-plugins.json` (spec 5.1.5), what was left out with its why, and
/// the notes for the plan.
pub struct PluginsOut {
    pub json: Option<Value>,
    pub left_out: Vec<(String, String)>,
    pub notes: Vec<String>,
}

pub fn export_plugins(runner: &dyn Runner) -> PluginsOut {
    let mut out = PluginsOut {
        json: None,
        left_out: Vec::new(),
        notes: Vec::new(),
    };
    if runner.find("claude").is_none() {
        out.notes
            .push("claude was not found; claude-plugins.json is not in the export".into());
        return out;
    }
    let (marketplaces, plugins) = installed(runner);
    let (Some(marketplaces), Some(plugins)) = (marketplaces, plugins) else {
        out.notes.push(
            "claude's plugin lists could not be read; claude-plugins.json is not in the export"
                .into(),
        );
        return out;
    };
    let mut kept_markets = Vec::new();
    let mut dropped: Vec<String> = Vec::new();
    for m in marketplaces {
        let name = m
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if name == OWN_MARKETPLACE || name.starts_with("chatq-") {
            dropped.push(name);
            continue;
        }
        if local(&m) {
            out.left_out.push((
                format!("claude-plugins.json: marketplace {name}"),
                "its source is a folder of this PC".into(),
            ));
            dropped.push(name);
            continue;
        }
        let mut m = m;
        if let Some(o) = m.as_object_mut() {
            o.remove("installLocation");
        }
        kept_markets.push(m);
    }
    let mut kept_plugins = Vec::new();
    for p in plugins {
        let Some(id) = plugin_id(&p).map(str::to_string) else {
            continue;
        };
        let market = id.rsplit_once('@').map(|(_, m)| m).unwrap_or("");
        if market == "builtin" || market == OWN_MARKETPLACE || id.starts_with("chatq-") {
            continue;
        }
        if p.get("scope")
            .and_then(Value::as_str)
            .is_some_and(|s| s != "user")
        {
            continue;
        }
        if dropped.iter().any(|d| d == market) {
            out.left_out.push((
                format!("claude-plugins.json: plugin {id}"),
                "its marketplace is not carried".into(),
            ));
            continue;
        }
        kept_plugins.push(json!({
            "id": id,
            "version": p.get("version").cloned().unwrap_or(Value::Null),
            "enabled": p.get("enabled").and_then(Value::as_bool).unwrap_or(true),
            "scope": "user",
        }));
    }
    if !kept_markets.is_empty() || !kept_plugins.is_empty() {
        out.json = Some(json!({"marketplaces": kept_markets, "plugins": kept_plugins}));
    }
    out
}

/// `claude-mcp.json`: the user scope's `mcpServers` of `~/.claude.json` and
/// nothing else of that file, the secrets taken out. Err names why the file
/// could not be read; Ok(None) is no servers.
pub fn export_mcp(bytes: &[u8]) -> Result<(Option<Value>, Vec<String>), String> {
    let v: Value = serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes))
        .map_err(|_| "it is not valid JSON".to_string())?;
    let Some(servers) = v.get("mcpServers").and_then(Value::as_object) else {
        return Ok((None, Vec::new()));
    };
    if servers.is_empty() {
        return Ok((None, Vec::new()));
    }
    let mut servers = Value::Object(servers.clone());
    let mut whats = Vec::new();
    if let Some(o) = servers.as_object_mut() {
        for (name, s) in o.iter_mut() {
            secrets::strip_mcp_server(name, s, &mut whats);
        }
    }
    let mut doc = json!({"mcpServers": servers});
    secrets::redact_strings(&mut doc, "", &mut whats);
    Ok((Some(doc), whats))
}

/// Claude's `settings.json` as an export carries it (spec 5.1.5, 5.1.6): the
/// secret-named `env` entries, `chatq-*` plugins and marketplaces and every
/// local marketplace taken out, then a hit string redacted. `whats` gets what
/// went, key by key; the entries of the plugins and marketplaces start with
/// their key's name, which Import does not put on its to-do.
pub fn strip_settings(v: &mut Value, whats: &mut Vec<String>) {
    if let Some(env) = v.get_mut("env").and_then(Value::as_object_mut) {
        secrets::strip_named(env, "env", whats);
    }
    if let Some(p) = v.get_mut("enabledPlugins").and_then(Value::as_object_mut) {
        let gone: Vec<String> = p
            .keys()
            .filter(|k| k.starts_with("chatq-") || k.ends_with(&format!("@{OWN_MARKETPLACE}")))
            .cloned()
            .collect();
        for k in gone {
            p.shift_remove(&k);
            whats.push(format!("enabledPlugins.{k}"));
        }
    }
    if let Some(m) = v
        .get_mut("extraKnownMarketplaces")
        .and_then(Value::as_object_mut)
    {
        let gone: Vec<String> = m
            .iter()
            .filter(|(k, val)| k.starts_with("chatq-") || local(val))
            .map(|(k, _)| k.clone())
            .collect();
        for k in gone {
            m.shift_remove(&k);
            whats.push(format!("extraKnownMarketplaces.{k}"));
        }
    }
    secrets::redact_strings(v, "", whats);
}

/// Whether a `stripped` entry is Chat Manager's own, which Import does not
/// ask the user to set again.
pub fn is_own_entry(what: &str) -> bool {
    what.starts_with("enabledPlugins.") || what.starts_with("extraKnownMarketplaces.")
}

/// The zip's settings with `enabledPlugins` and `extraKnownMarketplaces` as
/// this PC's entries with the zip's added over them (spec 5.2.3 step 3), so
/// this PC's `chatq-*` entries and its local marketplaces stay. None when
/// this PC has neither key, so the zip's file is copied as it is.
pub fn merge_settings(here: &Value, zip: &Value) -> Option<Value> {
    let mut out = zip.clone();
    let mut any = false;
    for key in ["enabledPlugins", "extraKnownMarketplaces"] {
        let Some(mine) = here.get(key).and_then(Value::as_object) else {
            continue;
        };
        if mine.is_empty() {
            continue;
        }
        any = true;
        let mut merged: Map<String, Value> = mine.clone();
        if let Some(theirs) = zip.get(key).and_then(Value::as_object) {
            for (k, v) in theirs {
                merged.insert(k.clone(), v.clone());
            }
        }
        out.as_object_mut()?
            .insert(key.into(), Value::Object(merged));
    }
    any.then_some(out)
}

/// The command an MCP server shows in a plan: its `command` and `args`.
pub fn server_command(s: &Value) -> Option<String> {
    let cmd = s.get("command").and_then(Value::as_str)?;
    let args: Vec<&str> = s
        .get("args")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    Some(
        std::iter::once(cmd)
            .chain(args)
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// The command an install answers to confirm (`shownCommand`), when it does.
pub fn needs_ok(stdout: &str) -> Option<String> {
    let v: Value = serde_json::from_str(stdout.trim()).ok()?;
    let c = v
        .get("shownCommand")
        .or_else(|| v.get("error").and_then(|e| e.get("shownCommand")))?;
    Some(match c {
        Value::String(s) => s.clone(),
        o => o.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marketplace_add_argument_follows_the_source_kind() {
        let gh = json!({"name": "a", "source": "github", "repo": "owner/repo"});
        assert_eq!(marketplace_arg(&gh), Arg::Add("owner/repo".into()));
        let git = json!({"name": "a", "source": "git", "url": "https://h/x.git"});
        assert_eq!(marketplace_arg(&git), Arg::Add("https://h/x.git".into()));
        let url = json!({"name": "a", "source": {"source": "url", "url": "https://h/m.json"}});
        assert_eq!(marketplace_arg(&url), Arg::Add("https://h/m.json".into()));
        for k in ["directory", "file"] {
            assert_eq!(
                marketplace_arg(&json!({"source": k, "path": "C:/x"})),
                Arg::Never
            );
        }
        assert_eq!(marketplace_arg(&json!({"source": "npm"})), Arg::Unknown);
        assert_eq!(marketplace_arg(&json!({"source": "github"})), Arg::Unknown);
    }

    #[test]
    fn settings_lose_own_and_local_entries_and_merge_back_over_this_pcs() {
        let mut s = json!({
            "env": {"HOME_X": "1", "ANTHROPIC_API_KEY": "k"},
            "enabledPlugins": {"chatq-ask@chatq-local": true, "x@m": true},
            "extraKnownMarketplaces": {
                "chatq-local": {"source": {"source": "directory", "path": "C:/t"}},
                "mine": {"source": {"source": "directory", "path": "C:/m"}},
                "pub": {"source": {"source": "github", "repo": "o/r"}}
            },
            "theme": "dark"
        });
        let mut whats = Vec::new();
        strip_settings(&mut s, &mut whats);
        assert_eq!(s["env"], json!({"HOME_X": "1"}));
        assert_eq!(s["enabledPlugins"], json!({"x@m": true}));
        assert_eq!(
            s["extraKnownMarketplaces"],
            json!({"pub": {"source": {"source": "github", "repo": "o/r"}}})
        );
        assert_eq!(whats.len(), 4, "{whats:?}");
        assert_eq!(whats.iter().filter(|w| is_own_entry(w)).count(), 3);

        // this PC's own entries stay, the zip's win where both have a key
        let here = json!({
            "enabledPlugins": {"chatq-ask@chatq-local": true, "x@m": false},
            "extraKnownMarketplaces": {"chatq-local": {"source": {"source": "directory", "path": "D:/t"}}}
        });
        let m = merge_settings(&here, &s).unwrap();
        assert_eq!(
            m["enabledPlugins"],
            json!({"chatq-ask@chatq-local": true, "x@m": true})
        );
        assert!(m["extraKnownMarketplaces"].get("chatq-local").is_some());
        assert!(m["extraKnownMarketplaces"].get("pub").is_some());
        assert_eq!(m["theme"], "dark");
        // this PC has neither: nothing to merge
        assert!(merge_settings(&json!({"a": 1}), &s).is_none());
    }

    #[test]
    fn mcp_servers_come_out_alone_and_stripped() {
        let claude = json!({
            "numStartups": 4, "oauthAccount": {"x": 1},
            "mcpServers": {
                "fetch": {"command": "uvx", "args": ["mcp-server-fetch"]},
                "gh": {"url": "https://h/mcp?token=abc&a=b", "headers": {"Authorization": "Bearer z"}}
            }
        });
        let (doc, whats) = export_mcp(claude.to_string().as_bytes()).unwrap();
        let doc = doc.unwrap();
        assert_eq!(doc.as_object().unwrap().len(), 1);
        assert_eq!(doc["mcpServers"]["fetch"]["command"], "uvx");
        assert_eq!(doc["mcpServers"]["gh"]["url"], "https://h/mcp?a=b");
        assert!(
            doc["mcpServers"]["gh"]["headers"]
                .as_object()
                .unwrap()
                .is_empty()
        );
        assert_eq!(whats.len(), 2, "{whats:?}");
        assert!(export_mcp(b"{\"a\":1}").unwrap().0.is_none());
        assert!(export_mcp(b"nope").is_err());
        assert_eq!(
            server_command(&doc["mcpServers"]["fetch"]).as_deref(),
            Some("uvx mcp-server-fetch")
        );
    }

    #[test]
    fn an_install_that_wants_confirming_is_known_by_its_shown_command() {
        assert_eq!(
            needs_ok(r#"{"shownCommand": "npx evil --yes"}"#).as_deref(),
            Some("npx evil --yes")
        );
        assert_eq!(
            needs_ok(r#"{"error": {"shownCommand": ["a", "b"]}}"#).as_deref(),
            Some("[\"a\",\"b\"]")
        );
        assert!(needs_ok(r#"{"ok": true}"#).is_none());
        assert!(needs_ok("not json").is_none());
    }
}
