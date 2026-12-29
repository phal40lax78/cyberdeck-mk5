//! What a job of a Codex or an Antigravity chat is given of the chat, and
//! which reader a chat's info comes from.
//!
//! A Codex chat's info ([codex_info]: the job info, over the rollout's meta
//! and the sandbox words) is read from the rollout as PowerShell read it, and
//! [chat_info] picks by provider. Its row is
//! [row_by_id](crate::autoscan::row::row_by_id)'s: for a Codex chat the
//! index's only, no transcript is looked for. Where Rust cannot be sure it
//! reads what PowerShell reads, [codex_info] answers None, and its caller has
//! another way (the console its step, a repeat its own ended job,
//! [crate::repeat]): a `turn_context` line that begins with a byte-order mark (a string piped to ConvertFrom-Json
//! keeps it); a payload, `sandbox_policy`, `collaboration_mode` or `settings` that
//! is a scalar or a list; a sandbox, model, effort or cwd that is no string,
//! or is one pwsh 7's ConvertFrom-Json turns into a `[datetime]` (`2026-...`,
//! `/Date(`); a sandbox word that is not ASCII (.NET and Rust lower-case
//! differently past it). Vector: native/vectors/overlay-jobrow.json, kind
//! `codexinfo`. An Antigravity chat's is [agy_info], over
//! [crate::agysums]: vector native/vectors/agy-info.json.

use crate::agysums;
use crate::autoscan::{
    Env,
    row::{find_tail_match, job_info},
};
use crate::copilot;
use crate::jobstore::{Info, NewRow};
use crate::json::{get, ieq, parse_tolerant_in, truthy};
use crate::live::tail::read_chunk_in;
use crate::paths::Paths;
use crate::provider::Cli;
use crate::runpre::agy_store;
use crate::time::Flavour;
use crate::transcript::{CWD, json_lines_back, net_trim, unescape_json};
use regex::Regex;
use serde_json::Value;
use std::path::Path;
use std::sync::LazyLock;

/// A sandbox word as codex's
/// sandbox_mode takes it - the three kebab words whatever their case, the
/// app-server's camelCase turned into them - and, for any other word
/// (`managed`, `externalSandbox`), workspace-write with the word kept.
/// None at all is workspace-write too, with no word. None where the word
/// is not ASCII: .NET's `ToLowerInvariant` and Rust's lower-casing part
/// ways past ASCII, so [codex_info] answers None.
pub fn convert_codex_sandbox(value: &str) -> Option<(&'static str, Option<String>)> {
    let v = net_trim(value);
    if v.is_empty() {
        return Some(("workspace-write", None));
    }
    if !v.is_ascii() {
        return None;
    }
    // `-creplace '([a-z])([A-Z])', '$1-$2'`, then `.ToLowerInvariant()`
    let mut kebab = String::with_capacity(v.len() + 2);
    let mut last = '\0';
    for c in v.chars() {
        if last.is_ascii_lowercase() && c.is_ascii_uppercase() {
            kebab.push('-');
        }
        kebab.push(c);
        last = c;
    }
    let k = kebab.to_ascii_lowercase();
    Some(match Cli::Codex.mode(&k) {
        Some(w) => (w, None),
        None => ("workspace-write", Some(v.to_string())),
    })
}

/// How wide a sandbox word is,
/// -1 for anything else. Exact: case and spaces count.
pub fn sandbox_rank(sandbox: &str) -> i32 {
    match sandbox {
        "read-only" => 0,
        "workspace-write" => 1,
        "danger-full-access" => 2,
        _ => -1,
    }
}

/// Whether there are words for a Codex
/// job given `run` as its sandbox in a chat whose own is `chat`: two ranks
/// that differ, both known.
pub fn sandbox_sticks(chat: &str, run: &str) -> bool {
    let (r, c) = (sandbox_rank(run), sandbox_rank(chat));
    r >= 0 && c >= 0 && r != c
}

/// Where Rust cannot be sure it would read what PowerShell reads.
struct Leave;

/// What a `turn_context` payload lets its turn do: `sandbox_policy.type` and
/// `approval_policy`, a word or a granular object.
pub fn turn_rights(payload: Option<&Value>) -> (Option<&str>, Option<&Value>) {
    (
        get(get(payload, "sandbox_policy"), "type").and_then(Value::as_str),
        get(payload, "approval_policy"),
    )
}

/// What is read of a rollout's last
/// `turn_context` (less `Approval`, which nothing keeps).
#[derive(Default)]
struct Turn {
    sandbox: Option<String>,
    network: bool,
    model: Option<String>,
    effort: Option<String>,
    cwd: Option<String>,
}

/// `$recv.name` for a value ConvertFrom-Json made: null of null or of a
/// member the object has not. A scalar or a list is no object PowerShell
/// reads the same everywhere (a list's members are its items'; a
/// StrictMode caller throws), so those are [Leave].
fn field<'a>(recv: Option<&'a Value>, name: &str) -> Result<Option<&'a Value>, Leave> {
    match recv {
        None | Some(Value::Null) => Ok(None),
        Some(o @ Value::Object(_)) => Ok(get(Some(o), name)),
        Some(_) => Err(Leave),
    }
}

/// A member's text where it is any: none for null, the string as it is.
/// A number, a bool or a list becomes text by PowerShell's own rules where
/// it is assigned, and a string pwsh 7's ConvertFrom-Json takes for a date
/// (`2026-10-19T...`, `/Date(...)/`) becomes a `[datetime]`: both are
/// [Leave].
fn text_of(v: Option<&Value>) -> Result<Option<String>, Leave> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let at = s.trim_start();
            let b = at.as_bytes();
            let dated = s.contains("/Date(")
                || (b.len() >= 10
                    && b[..4].iter().all(u8::is_ascii_digit)
                    && b[4] == b'-'
                    && b[5..7].iter().all(u8::is_ascii_digit)
                    && b[7] == b'-'
                    && b[8..10].iter().all(u8::is_ascii_digit));
            if dated {
                Err(Leave)
            } else {
                Ok(Some(s.clone()))
            }
        }
        Some(_) => Err(Leave),
    }
}

/// The part of the meta read that takes the
/// `turn_context` line: `$lines[0] | ConvertFrom-Json` (a line that does not
/// parse is `$null`, and all of it null), then the payload's members.
fn read_turn(line: &str, fl: Flavour) -> Result<Turn, Leave> {
    let mut t = Turn::default();
    // a string piped in keeps its mark; the bytes read here would drop it
    if line.starts_with('\u{FEFF}') {
        return Err(Leave);
    }
    let o = match parse_tolerant_in(line.as_bytes(), fl).value {
        None | Some(Value::Null) => return Ok(t),
        Some(o @ Value::Object(_)) => o,
        Some(_) => return Err(Leave),
    };
    let payload = get(Some(&o), "payload");
    if !truthy(payload) {
        return Ok(t);
    }
    let p = payload;
    let sp = field(p, "sandbox_policy")?;
    t.sandbox = text_of(field(sp, "type")?)?;
    t.network = truthy(field(sp, "network_access")?);
    t.model = text_of(field(p, "model")?)?;
    let effort = field(p, "effort")?;
    t.effort = if truthy(effort) {
        text_of(effort)?
    } else {
        let settings = field(field(p, "collaboration_mode")?, "settings")?;
        let level = field(settings, "reasoning_effort")?;
        if truthy(level) { text_of(level)? } else { None }
    };
    let cwd = field(p, "cwd")?;
    if truthy(cwd) {
        t.cwd = text_of(cwd)?;
    }
    Ok(t)
}

/// A Codex chat's job info: the folder (the first `cwd` of the
/// rollout's first 256 KB, else the last turn's own), the sandbox as codex
/// takes it with the word it could not (`sandbox_unknown`) kept, the
/// network, the model and the effort, as the rollout's last `turn_context`
/// has them - from the tail of a file over 512 KB, the whole of a smaller
/// one. The mode is the sandbox. Err is the PowerShell's `Error`, said in
/// its words: no folder is named, or the rollout is gone (unlike a Claude
/// chat's, the folder need not exist).
///
/// None where only PowerShell can say: a sandbox word that is not ASCII, a
/// line PowerShell would read as something [read_turn] does not (a leading
/// mark, a payload or member that is no object, a text member that is no
/// string or that PowerShell takes for a date).
///
/// Deferred: DEFERRED.md "What the console still leaves to steps"
pub fn codex_info(row: &NewRow, env: &Env) -> Option<Result<Info, String>> {
    let fl = env.fl;
    let path = Path::new(&row.path);
    let mut head_cwd = None;
    let mut turn = Turn::default();
    // a path that is a folder opens as nothing, as for PowerShell's
    // chunk read
    let chunk = if path.is_file() {
        read_chunk_in(path, 262_144, fl)
    } else {
        None
    };
    if let Some(c) = chunk {
        head_cwd = CWD
            .captures_iter(&c.head)
            .map(|m| unescape_json(&m[1], fl))
            .find(|v| !v.is_empty());
        let text = if c.split { &c.tail } else { &c.head };
        // the first marker present wins, writers that pad after the colon
        // being the second
        let marker = ["\"type\":\"turn_context\"", "\"type\": \"turn_context\""]
            .into_iter()
            .find(|m| text.contains(m));
        if let Some(m) = marker
            && let Some(line) = json_lines_back(text, &[m], 1, &[], fl).first()
        {
            turn = read_turn(line, fl).ok()?;
        }
    }
    let cwd = turn.cwd.or(head_cwd);
    let (sandbox, unknown) = convert_codex_sandbox(turn.sandbox.as_deref().unwrap_or_default())?;
    let Some(cwd) = cwd else {
        return Some(Err("can't tell which folder this Codex chat ran in".into()));
    };
    Some(Ok(Info {
        cwd,
        mode: Some(sandbox.into()),
        model: turn.model,
        sandbox: Some(sandbox.into()),
        network: turn.network,
        effort: turn.effort,
        sandbox_unknown: unknown,
    }))
}

/// The model a step of an Antigravity transcript names.
static AGY_MODEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""model"\s*:\s*"([^"]+)""#).expect("agy model regex"));

/// An Antigravity chat's job info: the folder agy's
/// summaries name for the chat ([agysums::summary]) and the model of the last
/// step that names one. No mode is recorded, so it is `default`. None where
/// they name no folder: the console's step says so in its words, and a repeat
/// has its ended job's own.
fn agy_info(p: &Paths, row: &NewRow, fl: Flavour) -> Option<Info> {
    let store = agy_store(&row.path)?;
    let (data, home) = (Path::new(&p.data), Path::new(&store.home));
    let cwd = agysums::summary(data, home, &row.id, fl)?.cwd?;
    Some(Info {
        cwd,
        mode: Some("default".into()),
        model: find_tail_match(Path::new(&row.path), &AGY_MODEL, fl),
        ..Info::default()
    })
}

/// The model a Copilot CLI record names.
static COPILOT_MODEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""(?:selectedModel|model)"\s*:\s*"([^"]+)""#).expect("copilot model regex")
});

/// A Copilot CLI chat's info: the folder workspace.yaml names and the model of
/// the last record that names one. No mode is recorded, so it is `default`.
/// None where no folder is named: a repeat has its ended job's own.
fn copilot_info(row: &NewRow, fl: Flavour) -> Option<Info> {
    let events = Path::new(&row.path);
    let cwd = copilot::workspace(events, fl)
        .remove("cwd")
        .filter(|c| !c.is_empty())?;
    Some(Info {
        cwd,
        mode: Some("default".into()),
        model: find_tail_match(events, &COPILOT_MODEL, fl),
        ..Info::default()
    })
}

/// The job info of an Antigravity or Copilot CLI
/// chat whose own store names no folder: the index row's `cwd` then, and the
/// model its record at `row.path` names. Err in words for the user where
/// neither names a folder.
pub fn row_folder_info(row: &NewRow, cwd: &str, fl: Flavour) -> Result<Info, String> {
    let (model, name) = if ieq(&row.provider, "antigravity") {
        (&AGY_MODEL, "Antigravity")
    } else {
        (&COPILOT_MODEL, "Copilot CLI")
    };
    if cwd.is_empty() {
        return Err(format!("can't tell which folder this {name} chat ran in"));
    }
    Ok(Info {
        cwd: cwd.into(),
        mode: Some("default".into()),
        model: find_tail_match(Path::new(&row.path), model, fl),
        ..Info::default()
    })
}

/// The job info of a chat of any provider; None
/// where only PowerShell can say ([codex_info], [agy_info]). A Claude chat's
/// is always answered.
pub fn chat_info(p: &Paths, row: &NewRow, env: &Env) -> Option<Result<Info, String>> {
    if ieq(&row.provider, "codex") {
        codex_info(row, env)
    } else if ieq(&row.provider, "antigravity") {
        agy_info(p, row, env.fl).map(Ok)
    } else if ieq(&row.provider, "copilotcli") {
        copilot_info(row, env.fl).map(Ok)
    } else {
        Some(job_info(row, env))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sandbox_sticks_only_between_two_known_words_that_differ() {
        assert!(sandbox_sticks("read-only", "danger-full-access"));
        assert!(sandbox_sticks("danger-full-access", "read-only"));
        assert!(!sandbox_sticks("read-only", "read-only"));
        // a chat whose own is not known, or none picked
        assert!(!sandbox_sticks("", "workspace-write"));
        assert!(!sandbox_sticks("read-only", ""));
        // a word that is no sandbox
        assert!(!sandbox_sticks("read-only", "gpt-5.6"));
        assert!(!sandbox_sticks("gpt-5.6", "read-only"));
    }

    #[test]
    fn a_sandbox_word_is_one_codex_takes_or_workspace_write_with_the_word_kept() {
        let word =
            |v: &str| convert_codex_sandbox(v).map(|(s, u)| (s, u.as_deref().map(str::to_string)));
        for (held, want) in [
            ("read-only", "read-only"),
            ("readOnly", "read-only"),
            ("Read-Only", "read-only"),
            (" workspaceWrite ", "workspace-write"),
            ("dangerFullAccess", "danger-full-access"),
            ("danger-full-access", "danger-full-access"),
        ] {
            assert_eq!(word(held), Some((want, None)), "{held}");
        }
        // none at all is workspace-write and no unknown word; any other
        // word is workspace-write and kept (trimmed, as it was written)
        assert_eq!(word(""), Some(("workspace-write", None)));
        assert_eq!(word("  "), Some(("workspace-write", None)));
        assert_eq!(
            word("managed"),
            Some(("workspace-write", Some("managed".into())))
        );
        assert_eq!(
            word(" externalSandbox "),
            Some(("workspace-write", Some("externalSandbox".into())))
        );
        // `-cin`: a word with a capital that no hyphen undoes is no word
        assert_eq!(
            word("readonly"),
            Some(("workspace-write", Some("readonly".into())))
        );
        // not ASCII: the step lower-cases it
        assert_eq!(word("workspace-wr\u{130}te"), None);
    }

    #[test]
    fn a_turn_reads_as_convertfrom_json_reads_it() {
        let turn = |l: &str| read_turn(l, Flavour::Core).ok();
        let t = turn(
            r#"{"type":"turn_context","payload":{"cwd":"C:\\p","sandbox_policy":{"type":"readOnly","network_access":true},"model":"m","collaboration_mode":{"settings":{"reasoning_effort":"low"}}}}"#,
        )
        .expect("read");
        assert_eq!(t.cwd.as_deref(), Some("C:\\p"));
        assert_eq!(t.sandbox.as_deref(), Some("readOnly"));
        assert!(t.network);
        assert_eq!(t.model.as_deref(), Some("m"));
        assert_eq!(t.effort.as_deref(), Some("low"));
        // the turn's own effort comes before its collaboration mode's, an
        // empty one does not
        let t = turn(r#"{"payload":{"effort":"high","collaboration_mode":{"settings":{"reasoning_effort":"low"}}}}"#).expect("read");
        assert_eq!(t.effort.as_deref(), Some("high"));
        let t = turn(r#"{"payload":{"effort":"","collaboration_mode":{"settings":{"reasoning_effort":"low"}}}}"#).expect("read");
        assert_eq!(t.effort.as_deref(), Some("low"));
        // a line that does not parse, or has no payload, is all null
        for none in [
            "{\"payload\":",
            "{}",
            "null",
            r#"{"payload":null}"#,
            r#"{"payload":""}"#,
        ] {
            let t = turn(none).expect(none);
            assert!(
                t.sandbox.is_none() && t.cwd.is_none() && !t.network,
                "{none}"
            );
        }
        // what PowerShell would read as something else is the step's
        for step in [
            "\u{FEFF}{}",
            r#"{"payload":"x"}"#,
            r#"{"payload":[1]}"#,
            r#"{"payload":{"sandbox_policy":"read-only"}}"#,
            r#"{"payload":{"model":5}}"#,
            r#"{"payload":{"model":"2026-10-19T09:00:00Z"}}"#,
            r#"{"payload":{"cwd":"\/Date(1)\/"}}"#,
            "[1]",
        ] {
            assert!(turn(step).is_none(), "{step}");
        }
    }
}
