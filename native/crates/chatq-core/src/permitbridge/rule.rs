//! What the phone is never asked: [Get-ChatqPermitRule](src/permit.ps1).
//! An immediate deny's text, or None to ask the phone. Every match on a
//! tool's name is case-blind, as the PowerShell operators are (`-eq`,
//! `-like`, `-in`), so `edit` is path-checked as `Edit` is.
//! Vector: native/vectors/permit-bridge.json.

use super::{RETRY, State, wildcard};
use crate::json::{get, ieq, to_ps_string};
use crate::permit::{self, Where};
use serde_json::Value;

fn never(what: &str) -> String {
    format!("chatq never lets the phone approve {what}{RETRY}")
}

fn busy(what: &str) -> String {
    format!("Nobody can approve this right now: {what}{RETRY}")
}

/// The Claude settings and MCP file endings an edit never reaches.
const SETTINGS: [&str; 4] = [
    "\\.claude\\settings.json",
    "\\.claude\\settings.local.json",
    "\\.claude.json",
    "\\.mcp.json",
];

/// `Get-ChatqPermitRule $Tool $ToolInput $State`, with chatq's data folder
/// `data` and the machine's `w`. Err where `-like` throws on a pattern of
/// `permit.tools`: the call is answered as failed, as PowerShell's catch
/// does.
pub fn rule(
    tool: &str,
    input: Option<&Value>,
    st: &State,
    data: &str,
    w: &Where,
) -> Result<Option<String>, String> {
    if ieq(tool, "AskUserQuestion") {
        return Ok(Some(
            "Nobody can answer questions during this run. Make the most reasonable choice, say which, and go on.".into(),
        ));
    }
    if ieq(tool, "ExitPlanMode") {
        return Ok(Some("The plan waits for approval in VS Code.".into()));
    }
    if let Some(say) = never_offered(tool, input, &st.tools, data, w)? {
        return Ok(Some(say));
    }
    if st.missed {
        return Ok(Some(busy("an earlier request in this run went unanswered")));
    }
    if st.asked >= st.max_per_run {
        return Ok(Some(busy(&format!(
            "{} calls were asked about in this run already",
            st.max_per_run
        ))));
    }
    if st.pending.len() >= 3 {
        return Ok(Some(busy("3 requests are waiting already")));
    }
    Ok(None)
}

/// The part of [rule] that is true of a call whatever a run has asked before:
/// a tool outside `tools` (`permit.tools`), an edit of chatq's own files or of
/// Claude's settings and MCP files, a command naming the data folder. A chat's
/// own prompt held by `permit-hook` goes by these too (native/SPEC.md 5.5.9).
pub fn never_offered(
    tool: &str,
    input: Option<&Value>,
    tools: &[String],
    data: &str,
    w: &Where,
) -> Result<Option<String>, String> {
    let mut listed = false;
    for t in tools {
        if wildcard::like(tool, t)? {
            listed = true;
            break;
        }
    }
    if !listed {
        return Ok(Some(never(tool)));
    }
    if ["Edit", "Write", "MultiEdit", "NotebookEdit"]
        .iter()
        .any(|n| ieq(tool, n))
    {
        let mut p = to_ps_string(get(input, "file_path"));
        if p.is_empty() {
            p = to_ps_string(get(input, "notebook_path"));
        }
        if permit::path_under_in(&p, data, w) {
            return Ok(Some(never("an edit of chatq's own files")));
        }
        // as written, and canonical: a stream (::$DATA), trailing dots, a
        // Git Bash /c/ path or a short name reach the same file
        let mut ns = vec![p.replace('/', "\\").to_lowercase()];
        ns.extend(
            permit::path_forms(&p, w)
                .iter()
                .filter_map(|f| permit::canon(f, w))
                .filter(|c| !c.is_empty()),
        );
        for n in &ns {
            for end in SETTINGS {
                if n.ends_with(end) || *n == end.trim_start_matches('\\') {
                    return Ok(Some(never("an edit of a Claude settings or MCP file")));
                }
            }
        }
    }
    if ["Bash", "PowerShell"].iter().any(|n| ieq(tool, n)) {
        let command = to_ps_string(get(input, "command"));
        if permit::command_names_dir_in(&command, data, w) {
            return Ok(Some(never("a command that names chatq's data folder")));
        }
    }
    Ok(None)
}
