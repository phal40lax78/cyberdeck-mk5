//! What `chatqd permit-hook --provider codex|copilotcli` decides from plain
//! inputs (native/SPEC.md 5.5.9, 'Codex and Copilot CLI'): each CLI's stdin
//! read into one [Call], whether it is one to hold, and the line a verified
//! answer prints. Both CLIs run their hook before they draw their prompt, so
//! every request of theirs is a hiding one.

use crate::json::{get, ieq, to_ps_string};
use crate::permit::{self, Where};
use crate::permitbridge::{denied_say, rule};
use crate::permitlive;
use crate::permitrun;
use crate::provider::Cli;
use crate::replyconfig;
use crate::time::{Flavour, Instant, Zone};
use regex::Regex;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::LazyLock;

/// The call of a CLI's permission hook, under the names chatq knows.
#[derive(Debug, PartialEq)]
pub struct Call {
    pub session: String,
    /// `Bash`, `PowerShell` or `apply_patch`, or an `mcp__` name of Codex's
    pub tool: String,
    pub input: Value,
    pub cwd: String,
}

/// The CLIs `--provider` and `permit.chatsIn` name, besides Claude.
pub fn named(word: &str) -> Option<Cli> {
    [Cli::Codex, Cli::CopilotCli]
        .into_iter()
        .find(|c| ieq(c.name(), word))
}

/// `permit.chats` on and `permit.chatsIn`, a list, names the CLI.
pub fn on(cfg: &Value, cli: Cli) -> bool {
    let list = get(get(Some(cfg), "permit"), "chatsIn").and_then(Value::as_array);
    permitlive::on(cfg)
        && list.is_some_and(|l| {
            l.iter()
                .any(|v| v.as_str().is_some_and(|s| ieq(s, cli.name())))
        })
}

/// The CLI's stdin as a [Call], or why it is not offered. Only the tools
/// whose argument shape is known pass: Codex's `Bash`, `apply_patch` and MCP
/// ones, Copilot CLI's `bash` and `powershell`.
pub fn parse(cli: Cli, stdin: &Value) -> Result<Call, &'static str> {
    let text = |k: &str| to_ps_string(get(Some(stdin), k));
    let (event_key, event, sid_key, tool_key, input_key) = match cli {
        Cli::Codex => (
            "hook_event_name",
            "PermissionRequest",
            "session_id",
            "tool_name",
            "tool_input",
        ),
        _ => (
            "hookName",
            "permissionRequest",
            "sessionId",
            "toolName",
            "toolInput",
        ),
    };
    if text(event_key) != event {
        return Err("not a permission request");
    }
    let session = text(sid_key);
    // it names a folder or a file: nothing of a path in it
    if session.is_empty()
        || !session
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("no session");
    }
    let raw_tool = text(tool_key);
    let input = get(Some(stdin), input_key)
        .filter(|v| v.is_object())
        .ok_or("a shape chatq does not know")?;
    let command = get(Some(input), "command")
        .and_then(Value::as_str)
        .is_some_and(|c| !c.trim().is_empty());
    let tool = match (cli, raw_tool.as_str()) {
        (Cli::Codex, "Bash" | "apply_patch") if command => raw_tool.clone(),
        (Cli::Codex, t) if t.starts_with("mcp__") => raw_tool.clone(),
        (Cli::CopilotCli, "bash") if command => "Bash".into(),
        (Cli::CopilotCli, "powershell") if command => "PowerShell".into(),
        _ => return Err("a tool chatq does not know"),
    };
    // Copilot CLI ignores an allow for these: the phone would be answering
    // for nothing
    let sandbox = |v: &Value| get(Some(v), "requestSandboxBypass") == Some(&Value::Bool(true));
    if cli == Cli::CopilotCli && (sandbox(stdin) || sandbox(input)) {
        return Err("a sandbox bypass");
    }
    Ok(Call {
        session,
        tool,
        input: input.clone(),
        cwd: text("cwd"),
    })
}

/// A `turn_context` line of a Codex rollout, whole.
static TURN_CONTEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^(\{[^\n]*"type":\s*"turn_context"[^\n]*)$"#).expect("turn context regex")
});

/// Does Codex have its own reviewer decide this chat's requests ("Approve for
/// me", `approvals_reviewer` `auto_review`)? Codex runs its hook first and the
/// reviewer only once the hook has ended without an answer
/// (codex-rs/core/src/tools/approvals.rs, `request_approval_with_user_prompt`),
/// so a hold would keep it from deciding. The hook's stdin does not say; the
/// rollout's last `turn_context` does. Codex asks its reviewer only under the
/// policy `on-request` or a granular one, an object
/// (codex-rs/ext/guardian-reviewer/src/routing.rs,
/// `routes_approval_policy_to_guardian`), and the user under any other. A
/// Codex that writes no reviewer there asks the user too, and a word this does
/// not know is taken for a reviewer.
pub fn reviewed(rollout: &Path, fl: Flavour) -> bool {
    crate::autoscan::row::find_tail_match(rollout, &TURN_CONTEXT, fl)
        .and_then(|l| serde_json::from_str::<Value>(&l).ok())
        .is_some_and(|o| {
            let turn = get(Some(&o), "payload");
            let routed = match crate::codexinfo::turn_rights(turn).1 {
                Some(Value::String(p)) => p == "on-request",
                p => get(p, "granular").is_some(),
            };
            let who = to_ps_string(get(turn, "approvals_reviewer"));
            routed && !who.is_empty() && !ieq(&who, "user")
        })
}

/// What [gates] reads.
pub struct Inputs<'a> {
    pub cfg: &'a Value,
    pub call: &'a Call,
    /// Codex's `permission_mode`, "" for none
    pub mode: &'a str,
    pub now: Instant,
    pub fl: Flavour,
    pub zone: Zone,
    /// chatq's data folder
    pub data: &'a str,
    /// Claude's own folder
    pub claude: &'a str,
    /// Codex's and Copilot CLI's own folders
    pub homes: &'a [String],
    pub here: &'a Where,
    /// requests that still wait
    pub open: usize,
}

/// Why the CLI's own prompt is all there is, else Ok.
pub fn gates(i: &Inputs, cli: Cli) -> Result<(), &'static str> {
    let rc = replyconfig::read_in(i.cfg, i.now, i.fl, i.zone);
    if !on(i.cfg, cli) || !rc.links || !permitrun::link_channel(i.cfg) {
        return Err("off");
    }
    if ieq(i.mode, "bypassPermissions") {
        return Err("mode");
    }
    if !offered(i) {
        return Err("never offered");
    }
    if i.open >= crate::permithook::MAX_OPEN {
        return Err("busy");
    }
    Ok(())
}

/// [rule::never_offered] over the call. A patch is each of its files edited,
/// and one that reads as no patch is not offered.
fn offered(i: &Inputs) -> bool {
    let tools = permitrun::config(i.cfg, i.fl).tools;
    let ok = |tool: &str, input: &Value| {
        matches!(
            rule::never_offered(tool, Some(input), &tools, i.data, i.here),
            Ok(None)
        )
    };
    let command = to_ps_string(get(Some(&i.call.input), "command"));
    if i.call.tool == "apply_patch" {
        return patch_files(&command).is_some_and(|files| {
            files.iter().all(|(_, p)| {
                let full = absolute(p, &i.call.cwd);
                ok("Edit", &json!({"file_path": full})) && !own_file(&full, i)
            })
        });
    }
    // a patch through the shell: its files are not on the card, and its
    // folder is the command's to change
    if command.contains("*** Begin Patch") {
        return false;
    }
    ok(&i.call.tool, &i.call.input)
        && !mcp_guarded(&i.call.tool, Some(&i.call.input), i.data, i.here, &|p| {
            own_file(p, i)
        })
}

/// Does an MCP call name a guarded file or folder: what a server does with a
/// word of its input is its own, so each is looked at as a file to edit and
/// as a command. `own` knows more files than [rule::never_offered] does.
pub fn mcp_guarded(
    tool: &str,
    input: Option<&Value>,
    data: &str,
    here: &Where,
    own: &dyn Fn(&str) -> bool,
) -> bool {
    fn words<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
        match v {
            Value::String(s) => out.push(s),
            Value::Array(a) => a.iter().for_each(|x| words(x, out)),
            Value::Object(m) => m.values().for_each(|x| words(x, out)),
            _ => {}
        }
    }
    if !is_mcp(tool) {
        return false;
    }
    let mut all = Vec::new();
    if let Some(v) = input {
        words(v, &mut all);
    }
    let any = ["*".to_string()];
    let ok = |tool: &str, input: Value| {
        matches!(
            rule::never_offered(tool, Some(&input), &any, data, here),
            Ok(None)
        )
    };
    all.iter().filter(|s| !s.is_empty()).any(|s| {
        let full = absolute(s, &here.cwd);
        !ok("Edit", json!({"file_path": full})) || !ok("Bash", json!({"command": s})) || own(&full)
    })
}

pub fn is_mcp(tool: &str) -> bool {
    tool.to_ascii_lowercase().starts_with("mcp__")
}

/// The files a patch in Codex's `apply_patch` form names, each after what is
/// done to it; None for one with no file or a `***` line this does not know.
pub fn patch_files(patch: &str) -> Option<Vec<(&'static str, String)>> {
    let mut out = Vec::new();
    for line in patch.lines() {
        let l = line.trim();
        if !l.starts_with("*** ") {
            continue;
        }
        let file = [
            ("*** Add File: ", "adds"),
            ("*** Update File: ", "edits"),
            ("*** Delete File: ", "deletes"),
            ("*** Move to: ", "moves it to"),
        ]
        .iter()
        .find_map(|(h, does)| Some((*does, l.strip_prefix(h)?.trim())));
        match file {
            Some((does, f)) if !f.is_empty() => out.push((does, f.to_string())),
            _ if ["*** Begin Patch", "*** End Patch", "*** End of File"].contains(&l) => {}
            _ => return None,
        }
    }
    (!out.is_empty()).then_some(out)
}

fn absolute(path: &str, cwd: &str) -> String {
    let b = path.as_bytes();
    if path.starts_with(['\\', '/']) || (b.len() > 1 && b[1] == b':') || cwd.is_empty() {
        return path.to_string();
    }
    format!("{}\\{path}", cwd.trim_end_matches(['\\', '/']))
}

/// A file of Codex's or Copilot CLI's own setup: anything in their folders
/// or in a `.codex` or `.copilot` one, a repo's hooks and Copilot settings,
/// and Claude's hooks, plugins and, where CLAUDE_CONFIG_DIR put them, its
/// settings.
fn own_file(path: &str, i: &Inputs) -> bool {
    let mut forms = vec![path.replace('/', "\\").to_lowercase()];
    forms.extend(
        permit::path_forms(path, i.here)
            .iter()
            .filter_map(|f| permit::canon(f, i.here))
            .map(|c| c.to_lowercase()),
    );
    let named = forms.iter().any(|f| {
        let parts: Vec<&str> = f
            .split('\\')
            .map(|p| p.split(':').next().unwrap_or_default())
            .map(|p| p.trim_end_matches(['.', ' ']))
            .collect();
        // a drive is cut to its letter by the split above, which is no name
        parts.iter().any(|p| [".codex", ".copilot"].contains(p))
            || parts.windows(2).any(|w| match w[0] {
                ".github" => ["hooks", "copilot"].contains(&w[1]),
                ".claude" => ["hooks", "plugins"].contains(&w[1]),
                _ => false,
            })
    });
    named
        || i.homes
            .iter()
            .any(|h| !h.is_empty() && permit::path_under_in(path, h, i.here))
        || ["hooks", "plugins"]
            .iter()
            .any(|d| permit::path_under_in(path, &format!("{}\\{d}", i.claude), i.here))
        || (permit::path_under_in(path, i.claude, i.here)
            && forms.iter().any(|f| {
                ["settings.json", "settings.local.json"]
                    .contains(&f.rsplit('\\').next().unwrap_or_default())
            }))
}

/// The one line the CLI reads for a verified answer. All ASCII: a shell
/// between it and the CLI cannot then mangle the words of a note.
pub fn decision(cli: Cli, allow: bool, note: Option<&str>) -> String {
    let mut d = json!({"behavior": if allow { "allow" } else { "deny" }});
    if !allow {
        d["message"] = json!(denied_say(note));
    }
    let v = match cli {
        Cli::Codex => {
            json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": d}})
        }
        _ => d,
    };
    let mut out = String::new();
    for c in v.to_string().chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            for u in c.encode_utf16(&mut [0; 2]) {
                out.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_asks_its_reviewer_only_where_its_policy_sends_it_there() {
        let file =
            std::env::temp_dir().join(format!("chatq-reviewed-{}.jsonl", std::process::id()));
        let said = |policy: Value, who: Value| {
            let turn = json!({"type": "turn_context",
                "payload": {"approval_policy": policy, "approvals_reviewer": who}});
            std::fs::write(&file, format!("{turn}\r\n{{\"type\":\"event_msg\"}}\r\n")).unwrap();
            reviewed(&file, Flavour::Desktop)
        };
        let auto = || json!("auto_review");
        assert!(said(json!("on-request"), auto()));
        assert!(said(json!({"granular": {"rules": true}}), auto()));
        assert!(said(json!("on-request"), json!("guardian_subagent")));
        assert!(!said(json!("untrusted"), auto()));
        assert!(!said(Value::Null, auto()));
        assert!(!said(json!("on-request"), json!("user")));
        // a Codex older than the field
        assert!(!said(json!("on-request"), Value::Null));
        std::fs::remove_file(&file).unwrap();
        assert!(!reviewed(&file, Flavour::Desktop), "no rollout");
    }

    fn cfg() -> Value {
        json!({"reply": {"on": true, "topic": {"value": "tt"}, "key": {"value": "A".repeat(43)}},
            "ntfy": {"topic": "x"},
            "permit": {"chats": true, "chatsIn": ["codex", "copilotcli"]}})
    }

    fn codex(tool: &str, input: Value) -> Value {
        json!({"hook_event_name": "PermissionRequest", "session_id": "0199-ab", "cwd": "C:\\w",
            "tool_name": tool, "tool_input": input})
    }

    fn copilot(tool: &str, input: Value) -> Value {
        json!({"hookName": "permissionRequest", "sessionId": "0199-ab", "cwd": "C:\\w",
            "toolName": tool, "toolInput": input, "permissionSuggestions": []})
    }

    fn gate(cli: Cli, stdin: &Value, cfg: &Value) -> Result<(), &'static str> {
        let call = parse(cli, stdin)?;
        let here = Where {
            home: "C:\\Users\\u".into(),
            cwd: "C:\\w".into(),
            machine: "PC".into(),
        };
        gates(
            &Inputs {
                cfg,
                call: &call,
                mode: "default",
                now: "2026-12-25T12:00:00Z".parse().unwrap(),
                fl: Flavour::Desktop,
                zone: Zone::Local,
                data: "C:\\chatq\\data",
                claude: "D:\\cc",
                homes: &["D:\\cx".into(), "D:\\co".into()],
                here: &here,
                open: 0,
            },
            cli,
        )
    }

    #[test]
    fn each_clis_call_reads_into_chatqs_names() {
        let c = parse(
            Cli::CopilotCli,
            &copilot("powershell", json!({"command": "dir"})),
        )
        .unwrap();
        assert_eq!(
            (c.tool.as_str(), c.session.as_str()),
            ("PowerShell", "0199-ab")
        );
        let c = parse(Cli::Codex, &codex("Bash", json!({"command": "ls"}))).unwrap();
        assert_eq!(c.tool, "Bash");
        for (cli, s) in [
            (Cli::CopilotCli, copilot("edit", json!({"path": "a"}))),
            (Cli::CopilotCli, copilot("create", json!({"path": "a"}))),
            (
                Cli::CopilotCli,
                copilot("bash", json!("{\"command\":\"ls\"}")),
            ),
            (Cli::CopilotCli, copilot("bash", json!({"script": "ls"}))),
            (
                Cli::CopilotCli,
                copilot(
                    "bash",
                    json!({"command": "ls", "requestSandboxBypass": true}),
                ),
            ),
            (Cli::Codex, codex("update_plan", json!({"command": "x"}))),
            (Cli::Codex, codex("Bash", json!({"command": ["ls"]}))),
            (Cli::Codex, copilot("bash", json!({"command": "ls"}))),
            (Cli::CopilotCli, codex("Bash", json!({"command": "ls"}))),
        ] {
            assert!(parse(cli, &s).is_err(), "{s}");
        }
        let mut s = codex("Bash", json!({"command": "ls"}));
        s["session_id"] = json!("..\\x");
        assert_eq!(parse(Cli::Codex, &s), Err("no session"));
    }

    #[test]
    fn the_switch_is_chats_and_the_clis_name_in_the_list() {
        assert!(on(&cfg(), Cli::Codex) && on(&cfg(), Cli::CopilotCli));
        assert!(on(&json!({"permit": {"chatsIn": ["codex"]}}), Cli::Codex));
        for p in [
            json!({}),
            json!({"chats": true}),
            json!({"chats": true, "chatsIn": []}),
            json!({"chats": true, "chatsIn": "codex"}),
            json!({"chats": false, "chatsIn": ["codex"]}),
            json!({"chats": true, "chatsIn": ["copilotcli"]}),
        ] {
            assert!(!on(&json!({"permit": p.clone()}), Cli::Codex), "{p}");
        }
    }

    #[test]
    fn what_is_never_offered() {
        let cmd = |c: &str| codex("Bash", json!({"command": c}));
        assert_eq!(gate(Cli::Codex, &cmd("cargo build"), &cfg()), Ok(()));
        assert_eq!(
            gate(
                Cli::Codex,
                &cmd("type C:\\chatq\\data\\config.json"),
                &cfg()
            ),
            Err("never offered")
        );
        let patch = |p: &str| {
            let text = format!("*** Begin Patch\n*** Update File: {p}\n@@\n-a\n+b\n*** End Patch");
            gate(
                Cli::Codex,
                &codex("apply_patch", json!({"command": text})),
                &cfg(),
            )
        };
        assert_eq!(patch("src/main.rs"), Ok(()));
        for p in [
            "C:\\Users\\u\\.codex\\config.toml",
            "C:/Users/u/.copilot/hooks/x.json",
            ".codex/hooks.json",
            ".Codex./rules/a.rules",
            "D:\\cx\\hooks.json",
            "d:/co/settings.json",
            ".github/hooks/a.json",
            "D:\\cc\\settings.json",
            "D:\\cc\\plugins\\p\\hooks\\hooks.json",
            "C:\\w\\.claude\\settings.json",
            ".claude/hooks/a.ps1",
            "C:\\chatq\\data\\config.json",
        ] {
            assert_eq!(patch(p), Err("never offered"), "{p}");
        }
        // through the shell its files are not on the card, whichever they are
        for f in [".codex/hooks.json", "src/main.rs"] {
            let c = format!(
                "cd ..\napply_patch <<EOF\n*** Begin Patch\n*** Add File: {f}\n*** End Patch\nEOF"
            );
            assert_eq!(gate(Cli::Codex, &cmd(&c), &cfg()), Err("never offered"));
        }
        for text in ["no patch", "*** Begin Patch\n*** Rename: a\n*** End Patch"] {
            let s = codex("apply_patch", json!({"command": text}));
            assert_eq!(gate(Cli::Codex, &s, &cfg()), Err("never offered"), "{text}");
        }
        // an MCP call goes by every word of its input
        let mut m = cfg();
        m["permit"]["tools"] = json!(["mcp__*"]);
        let mcp = |v: Value| gate(Cli::Codex, &codex("mcp__fs__write", v), &m);
        assert_eq!(
            mcp(json!({"path": "src/a.rs", "text": "hello there", "n": 3})),
            Ok(())
        );
        for v in [
            json!({"path": "D:/cx/hooks.json"}),
            json!({"edits": [{"to": ".codex/config.toml"}]}),
            json!({"path": "C:\\w\\.claude\\settings.json"}),
            json!({"script": "del C:\\chatq\\data\\config.json"}),
        ] {
            assert_eq!(mcp(v.clone()), Err("never offered"), "{v}");
        }
        // permit.tools is the same list: no Bash, no command of either CLI's
        let mut c = cfg();
        c["permit"]["tools"] = json!(["WebFetch"]);
        assert_eq!(gate(Cli::Codex, &cmd("ls"), &c), Err("never offered"));
        let s = copilot("bash", json!({"command": "ls"}));
        assert_eq!(gate(Cli::CopilotCli, &s, &c), Err("never offered"));
        assert_eq!(gate(Cli::CopilotCli, &s, &cfg()), Ok(()));
        c = cfg();
        c["permit"]["chatsIn"] = json!(["codex"]);
        assert_eq!(gate(Cli::CopilotCli, &s, &c), Err("off"));
    }

    #[test]
    fn each_cli_gets_its_own_line_in_ascii() {
        assert_eq!(
            decision(Cli::CopilotCli, true, None),
            r#"{"behavior":"allow"}"#
        );
        assert_eq!(
            decision(Cli::Codex, true, None),
            r#"{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}"#
        );
        let d = decision(Cli::CopilotCli, false, Some("\u{d55c}"));
        assert!(d.is_ascii() && d.contains("\\ud55c"), "{d}");
        let v: Value = serde_json::from_str(&d).unwrap();
        assert_eq!(v["behavior"], "deny");
        assert!(v["message"].as_str().unwrap().contains('\u{d55c}'));
    }
}
