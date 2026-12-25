//! What a Claude run left on disk that its outcome is read from after the
//! process ended: [Find-ChatqHookDenials](src/queue.ps1) with
//! [Get-ChatqHookDenials](src/queue.ps1), and
//! [Get-ChatqRunCutOff](src/queue.ps1). [crate::outcome::run] asks both.
//! Vector: native/vectors/run-outcome.json (kinds `hook` and `cutoff`).
//!
//! Files are read as PowerShell's `ReadLines` and `ReadAllText` read them:
//! a BOM dropped, CR, LF and CRLF ending a line. A file that cannot be read
//! is skipped, as PowerShell's `try` skips it.
//!
//! Ids and the `-in` that matches them are case-blind
//! ([json::ieq]), as PowerShell's `-in` and hashtable keys are.
//! Deferred: DEFERRED.md "PowerShell's culture compares, approximated"

use crate::json::{self, PsVal, ieq, ps_string};
use crate::live::background::{
    BackgroundCache, TaskKind, agent_done, file_time, read_lines, read_open, session_dir, wall_of,
};
use crate::outcome::{hook_denies, ne_word, result_of};
use crate::stream::{St, eq_true, get as member, is_true, parse, pipe};
use crate::time::{Flavour, Instant, Zone};
use crate::title::format_title;
use chrono::Duration;
use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// The run's own status in a workflow's record: `"status":"<word>"`, the
/// first, where a step's is `"state"`.
static STATUS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""status":"([a-z_]+)""#).expect("status regex"));

/// Get-ChatField: a property of an object, null of anything else. It is a
/// function, so what it returns is enumerated: a list of one comes back as
/// its item, a list of none as null.
fn field(v: &PsVal, name: &str) -> PsVal {
    let got = match v {
        PsVal::Obj(m) => m
            .iter()
            .find(|(k, _)| json::member_eq(k, name))
            .map_or(PsVal::Null, |(_, x)| x.clone()),
        _ => PsVal::Null,
    };
    match got {
        PsVal::Arr(mut a) if a.len() == 1 => a.remove(0),
        PsVal::Arr(a) if a.is_empty() => PsVal::Null,
        other => other,
    }
}

/// Get-ChatqHookDenials: the tool_use ids in one parsed user record whose
/// result is a hook's deny. Deliberately wider than PowerShell: a hook that
/// answers in JSON gets its bare reason as the result, but the transcript's
/// record says `permissionDecision.source` is `hook`, and that counts too
/// (native/SPEC.md §8 "A hook's JSON deny is a hook's deny").
fn record_denials(o: &PsVal, fl: Flavour) -> Vec<String> {
    let m = field(o, "message");
    if !is_true(&m) {
        return Vec::new();
    }
    let by_source = eq_true(&field(&field(o, "permissionDecision"), "source"), "hook");
    let mut out = Vec::new();
    for c in pipe(field(&m, "content")) {
        if !matches!(c, PsVal::Obj(_))
            || ne_word(&field(&c, "type"), "tool_result")
            || !is_true(&field(&c, "tool_use_id"))
        {
            continue;
        }
        let t = match field(&c, "content") {
            PsVal::Str(s) => s,
            other => pipe(other)
                .into_iter()
                .filter(|x| matches!(x, PsVal::Obj(_)) && eq_true(&field(x, "type"), "text"))
                .flat_map(|x| pipe(field(&x, "text")))
                .map(|v| ps_string(&v, fl))
                .collect::<Vec<_>>()
                .join(" "),
        };
        if by_source || hook_denies(&t) {
            out.push(ps_string(&field(&c, "tool_use_id"), fl));
        }
    }
    out
}

/// The `.jsonl` files under `dir`, a folder's own first and its folders
/// after, those written since `since` only.
fn jsonl_under(dir: &Path, since: Option<Instant>, zone: Zone) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    let mut i = 0;
    while i < pending.len() {
        let here = pending[i].clone();
        i += 1;
        let Ok(rd) = fs::read_dir(&here) else {
            continue;
        };
        let mut entries: Vec<_> = rd.filter_map(Result::ok).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let (p, Ok(kind)) = (e.path(), e.file_type()) else {
                continue;
            };
            if kind.is_dir() {
                pending.push(p);
            } else if kind.is_file()
                && e.file_name()
                    .to_string_lossy()
                    .to_ascii_lowercase()
                    .ends_with(".jsonl")
            {
                let old = since.is_some_and(|s| {
                    file_time(&p).is_some_and(|(_, m)| wall_of(m, zone) < zone.wall(s))
                });
                if !old {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// Find-ChatqHookDenials: the denials in a run's result (`st`'s) that a hook
/// made, read after the run: the turn's own in the
/// run's log (`log`), and a workflow's or an agent's in the transcripts under
/// the chat's `subagents/` folder (`path` is the chat's transcript), the only
/// place their results are written, and the chat's own transcript, the only
/// place a JSON deny's `permissionDecision.source` is written (the run's log
/// has none). Only subagent files written since `since`, and only lines
/// that name both an id and a hook (`PreToolUse:` or `"source":"hook"`).
/// The ids found, in the order they were found.
pub fn hook_denials(
    st: &St,
    log: &Path,
    path: Option<&Path>,
    since: Option<Instant>,
    fl: Flavour,
    zone: Zone,
) -> Vec<String> {
    let res = result_of(st, fl).unwrap_or(PsVal::Null);
    let want: Vec<String> = pipe(member(&res, "permission_denials"))
        .into_iter()
        .filter(|d| is_true(d) && is_true(&member(d, "tool_use_id")))
        .map(|d| ps_string(&member(&d, "tool_use_id"), fl))
        .collect();
    if want.is_empty() {
        return Vec::new();
    }
    let mut files = Vec::new();
    if !log.as_os_str().is_empty() && log.exists() {
        files.push(log.to_path_buf());
    }
    if let Some(p) = path.filter(|p| !p.as_os_str().is_empty()) {
        if p.is_file() {
            files.push(p.to_path_buf());
        }
        files.extend(jsonl_under(&session_dir(p).join("subagents"), since, zone));
    }
    let mut found: Vec<String> = Vec::new();
    let has = |found: &[String], id: &str| found.iter().any(|f| ieq(f, id));
    for f in files {
        let Ok(bytes) = fs::read(&f) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        for l in read_lines(&text) {
            if !l.contains("PreToolUse:") && !l.contains(r#""source":"hook""#) {
                continue;
            }
            if !want
                .iter()
                .any(|w| !has(&found, w) && l.contains(w.as_str()))
            {
                continue;
            }
            let Some(o) = parse(l.trim_start_matches('\u{FEFF}'), fl) else {
                continue;
            };
            for id in record_denials(&o, fl) {
                if want.iter().any(|w| ieq(w, &id)) && !has(&found, &id) {
                    found.push(id);
                }
            }
        }
        if found.len() >= want.len() {
            break;
        }
    }
    found
}

/// Get-ChatqRunCutOff: the workflows and agents a print run started that
/// were still at work as it ended, and so cut off: print mode waits for them
/// only up to its ceiling, then exits and kills them, with no word in its
/// result. A workflow's run record (`workflows/<run id>.json`) says "killed"
/// then; one with no record is cut off as well. An agent is cut off when its
/// transcript does not end on its last word. In words, oldest first:
/// `workflow away-run (run wf_...)`, the run id being what resumes it.
/// `path` is the chat's transcript, `since` when the run began.
pub fn cut_off(path: &Path, since: Option<Instant>, fl: Flavour, zone: Zone) -> Vec<String> {
    if path.as_os_str().is_empty() || !path.exists() {
        return Vec::new();
    }
    let Some(open) = read_open(path, fl, zone) else {
        return Vec::new();
    };
    let dir = session_dir(path);
    let mut cache = BackgroundCache::default();
    let mut out = Vec::new();
    for t in open.values() {
        if !t.print || !matches!(t.kind, TaskKind::Workflow | TaskKind::Agent) {
            continue;
        }
        if let (Some(s), Some(a)) = (since, t.at)
            && zone.wall(a) < zone.wall(s)
        {
            continue;
        }
        let name = match t.note.as_deref().filter(|n| !n.is_empty()) {
            Some(n) => format!(" {}", format_title(n, 60)),
            None => String::new(),
        };
        if t.kind == TaskKind::Workflow {
            let run = t.run.as_deref().filter(|r| !r.is_empty());
            let rec = run.map(|r| dir.join("workflows").join(format!("{r}.json")));
            // a resumed run keeps its run id: a record from before this
            // start is the run it resumed, and says nothing of this one
            let fresh = rec.as_ref().filter(|r| {
                file_time(r).is_some_and(|(_, m)| {
                    t.at.is_none_or(|a| wall_of(m, zone) >= zone.wall(a) - Duration::seconds(1))
                })
            });
            // the run's own status is the record's one "status"
            let status = fresh
                .and_then(|r| fs::read(r).ok())
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .and_then(|txt| STATUS.captures(&txt).map(|c| c[1].to_string()));
            if status.is_some_and(|s| !ieq(&s, "killed")) {
                continue;
            }
            let run = run.map_or(String::new(), |r| format!(" (run {r})"));
            out.push(format!("workflow{name}{run}"));
        } else {
            let af = dir.join("subagents").join(format!("agent-{}.jsonl", t.id));
            if agent_done(&mut cache, &af, t.at, zone) == Some(true) {
                continue;
            }
            let name = if name.is_empty() {
                format!(" {}", t.id)
            } else {
                name
            };
            out.push(format!("agent{name}"));
        }
    }
    out
}
