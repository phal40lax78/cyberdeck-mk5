//! A Claude chat's leftovers: everything on disk that
//! belongs to one chat and nothing else, in the order they are listed.

use super::guard;
use crate::cutoff::get_json_string;
use crate::tail::read_chunk_in;
use chatq_core::fsx;
use chatq_core::fsx::list_dir;
use chatq_core::json::{get, ieq};
use chatq_core::time::Flavour;
use std::path::{Path, PathBuf};

/// The chat's own folder (subagents, tool results) and its files in the
/// Claude home `home`, whether they are there or not; then what is found
/// by the id (telemetry, todos, a background job's folder) or by the slug
/// (plans). `file` the transcript.
pub fn of(file: &Path, home: &Path, fl: Flavour) -> Vec<PathBuf> {
    let id = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    // it names files and folders: a stray `..jsonl` has the stem `.`, which
    // would be every chat's
    if !id_shaped(&id) {
        return Vec::new();
    }
    let dir = file.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut out = vec![
        // subagents/, tool-results/
        dir.join(&id),
        home.join("file-history").join(&id),
        home.join("session-env").join(&id),
        home.join("tasks").join(&id),
        home.join("debug").join(format!("{id}.txt")),
        home.join("security")
            .join(format!("security_warnings_state_{id}.json")),
        home.join("security")
            .join(format!("security_warnings_state_{id}.lock")),
        // older layout
        home.join(format!("security_warnings_state_{id}.json")),
    ];
    let lid = id.to_lowercase();
    // `-like "*$id*.json"` and `-like "$id*.json"`, case-blind: the `*`
    // before `.json` may be empty
    for (name, like) in [
        (
            "telemetry",
            Box::new(|n: &str| n.ends_with(".json") && n[..n.len() - 5].contains(&lid))
                as Box<dyn Fn(&str) -> bool>,
        ),
        (
            "todos",
            Box::new(|n: &str| {
                n.ends_with(".json") && n.len() >= lid.len() + 5 && n.starts_with(&lid)
            }),
        ),
    ] {
        for f in files_in(&home.join(name)) {
            let n = f.file_name().map(|n| n.to_string_lossy().to_lowercase());
            if n.as_deref().is_some_and(&like) {
                out.push(f);
            }
        }
    }
    // a background job's folder is named by an 8-character prefix, so its
    // own state.json says whose it is
    if let Ok(list) = list_dir(&home.join("jobs")) {
        for d in list {
            if !d.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let st = d.path().join("state.json");
            if !st.exists() {
                continue;
            }
            let v = fsx::read_json(&st, fl);
            if let Some(s) = get(v.as_ref(), "sessionId").and_then(|s| s.as_str())
                && ieq(s, &id)
            {
                out.push(d.path());
            }
        }
    }
    out.extend(plans(file, &dir, home, fl));
    // one reached through a link is not this home's ([guard::unlinked])
    out.retain(|p| guard::unlinked(p, &[home]));
    out
}

/// Letters, digits, `-` and `_` alone, as a session's id is.
pub fn id_shaped(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The regular files of a folder, in Get-ChildItem's order ([list_dir]).
fn files_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(list) = list_dir(dir) else {
        return Vec::new();
    };
    list.into_iter()
        .filter(|e| e.path().is_file())
        .map(|e| e.path())
        .collect()
}

/// A plan file is named by the chat's slug, and a resumed or forked chat can
/// share that slug with another: only when no other chat in the same project
/// folder has it at the head or the tail of its file (the 512 KB each end
/// the transcripts are read by, never the whole of a huge file) does the plan
/// go with this one.
fn plans(file: &Path, dir: &Path, home: &Path, fl: Flavour) -> Vec<PathBuf> {
    let plans = home.join("plans");
    if !plans.is_dir() {
        return Vec::new();
    }
    let Some(c) = read_chunk_in(file, 524_288, fl) else {
        return Vec::new();
    };
    let Some(slug) = get_json_string(&format!("{}\n{}", c.head, c.tail), "slug") else {
        return Vec::new();
    };
    if slug.is_empty() || !slug.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return Vec::new();
    }
    let ls = slug.to_lowercase();
    let plan_files: Vec<PathBuf> = files_in(&plans)
        .into_iter()
        .filter(|f| {
            let n = f
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            n == format!("{ls}.md")
                || (n.starts_with(&format!("{ls}-agent-"))
                    && n.ends_with(".md")
                    && n.len() >= ls.len() + 11)
        })
        .collect();
    if plan_files.is_empty() {
        return Vec::new();
    }
    let needle = format!("\"slug\":\"{slug}\"");
    for o in files_in(dir) {
        let jsonl = o
            .file_name()
            .is_some_and(|n| n.to_string_lossy().to_lowercase().ends_with(".jsonl"));
        if !jsonl || ieq(&o.to_string_lossy(), &file.to_string_lossy()) {
            continue;
        }
        if let Some(oc) = read_chunk_in(&o, 524_288, fl)
            && (oc.head.contains(&needle) || oc.tail.contains(&needle))
        {
            return Vec::new();
        }
    }
    plan_files
}
