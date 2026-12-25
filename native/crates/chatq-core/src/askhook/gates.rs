//! Whether the phone may answer this question:
//! [Test-ChatqAskGates](src/ask.ps1) over plain inputs (the hook's stdin,
//! the config, the registry's entries, the requests on disk, a liveness
//! function and the time), and the lock half of
//! [Test-ChatqAskHookAlive](src/ask.ps1). Vector: native/vectors/ask-hook.json.

use super::config::{ask_config, max_mode, mode_rank};
use crate::clifind::{cmp_version, parse_version};
use crate::fsx::lock_held;
use crate::json::{eq_true, get, ieq, to_ps_string, truthy};
use crate::live::types::Entry;
use crate::permitrun::link_channel;
use crate::replyconfig;
use crate::time::{Flavour, Instant, Zone, date_of_in};
use chrono::TimeDelta;
use serde_json::Value;
use std::path::Path;

/// `$script:ChatqAskMin` ([src/ask.ps1](src/ask.ps1)): the CLI answers were
/// first seen taken on; an older one is declined as `cli`.
pub const MIN_CLI: &str = "2.1.283";

/// The most questions asked in the last hour, past which a new one is
/// declined as `busy`.
const PER_HOUR: usize = 30;

/// What [check] reads.
pub struct Inputs<'a> {
    /// the hook's stdin, parsed
    pub stdin: &'a Value,
    /// `tool_input.questions` as [crate::jsonraw::get_raw] cut it
    pub questions_raw: &'a str,
    /// config.json's value
    pub cfg: &'a Value,
    /// the registry's entries, as read
    pub entries: &'a [Entry],
    /// every request in `data/ask/`, as read
    pub requests: &'a [Value],
    pub now: Instant,
    pub fl: Flavour,
    /// the zone a zoneless stamp is read in
    pub zone: Zone,
}

/// [Test-ChatqAskGates](src/ask.ps1)'s answer. `silent`: nothing is written,
/// the dialog is all there is (off, a session chatq cannot see). Else `why`
/// is None when `ok`, and a declined request's reason when not. `extra` are
/// the fields a declined request carries beside it: `cli` (the CLI's version)
/// or `mode` (stdin's).
#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    pub ok: bool,
    pub silent: bool,
    pub why: Option<String>,
    pub entry: Option<Entry>,
    pub extra: Vec<(&'static str, String)>,
}

/// The first gate that fails decides, in PowerShell's order. `session_alive`
/// is [Test-ChatqSessionAlive](src/live-chats.ps1) for a registry entry and
/// `hook_alive` [Test-ChatqAskHookAlive](src/ask.ps1) for a request.
pub fn check(
    i: &Inputs,
    session_alive: &dyn Fn(&Entry) -> bool,
    hook_alive: &dyn Fn(&Value) -> bool,
) -> Gate {
    let no =
        |why: &str, silent: bool, entry: Option<Entry>, extra: Vec<(&'static str, String)>| Gate {
            ok: false,
            silent,
            why: Some(why.to_string()),
            entry,
            extra,
        };
    let field = |name: &str| to_ps_string(get(Some(i.stdin), name));
    if !ieq(&field("hook_event_name"), "PermissionRequest")
        || !ieq(&field("tool_name"), "AskUserQuestion")
        || i.questions_raw.is_empty()
    {
        return no("not a question", true, None, vec![]);
    }
    let ac = ask_config(i.cfg, i.fl);
    let rc = replyconfig::read_in(i.cfg, i.now, i.fl, i.zone);
    if !ac.on || !rc.links || !link_channel(i.cfg) {
        return no("off", true, None, vec![]);
    }
    let sid = field("session_id");
    let Some(entry) = i
        .entries
        .iter()
        .find(|e| ieq(&e.session_id, &sid) && session_alive(e))
    else {
        return no("no registered session", true, None, vec![]);
    };
    let entry = Some(entry.clone());
    if !ieq(
        entry.as_ref().map_or("", |e| e.entrypoint.as_str()),
        "claude-vscode",
    ) {
        return no("term", false, entry, vec![]);
    }
    let version = entry.as_ref().map_or(String::new(), |e| e.version.clone());
    let new_enough = !version.is_empty()
        && matches!(
            (parse_version(&version), parse_version(MIN_CLI)),
            (Some(v), Some(f)) if cmp_version(&v, &f).is_ge()
        );
    if !new_enough {
        return no("cli", false, entry, vec![("cli", version)]);
    }
    let mode = field("permission_mode");
    if mode_rank(&mode) > mode_rank(&max_mode(i.cfg)) {
        return no("mode", false, entry, vec![("mode", mode)]);
    }
    let reqs: Vec<&Value> = i
        .requests
        .iter()
        .filter(|r| truthy(get(Some(r), "rid")))
        .collect();
    let date = |r: &Value, name: &str| date_of_in(get(Some(r), name), i.fl, i.zone);
    let open = reqs
        .iter()
        .filter(|r| {
            ieq(&to_ps_string(get(Some(r), "state")), "open")
                && date(r, "until").is_some_and(|u| u > i.now)
                && hook_alive(r)
        })
        .count();
    let hour = reqs
        .iter()
        .filter(|r| date(r, "at").is_some_and(|a| a > i.now - TimeDelta::hours(1)))
        .count();
    if open >= ac.max_open as usize || hour >= PER_HOUR {
        return no("busy", false, entry, vec![]);
    }
    Gate {
        ok: true,
        silent: false,
        why: None,
        entry,
        extra: vec![],
    }
}

/// [Test-ChatqAskHookAlive](src/ask.ps1) for a request that says `lock`: its
/// hook holds `<rid>.lock` in `ask_dir`, and the OS lets go of it when the
/// hook ends or dies, so held is alive and a missing file is a hook that
/// ended. None for a request without the field (a hook from before the
/// lock), which only its process can answer.
pub fn alive_by_lock(req: &Value, ask_dir: &Path) -> Option<bool> {
    if !eq_true(get(Some(req), "lock")) {
        return None;
    }
    let rid = to_ps_string(get(Some(req), "rid"));
    Some(lock_held(&ask_dir.join(format!("{rid}.lock"))))
}
