//! The background scans kept over a restart, in D/background-scan.json: the
//! Rust host's own (the PowerShell host has no such file). Without it a
//! fresh host reads each idle chat's transcript from its start, 8 MB a pass
//! ([crate::background::update_background]), and a chat with work out stands
//! as idle until that ends: about 40 s for 160 MB.
//!
//! A scan is taken back only where its transcript still holds, right before
//! the offset, the bytes it held then: one that shrank or was written anew is
//! read from its start. What was appended since is read at the load, so that
//! the first pass finds the scans done: past its slice it takes one chat only.

use crate::background::{ScanState, Start, TaskKind, scan};
use crate::types::{CiMap, Env};
use chatq_core::fsx;
use chatq_core::time::Instant;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What [chatq_core::live::background::step_line] makes of a line, by number:
/// raised with any change to it, or to what a scan looks for and keeps, so
/// that scans made by the old rules are dropped. Not the app's version, which
/// nearly every install changes.
const RULES: u32 = 3;
/// How far apart the saves are.
const EVERY: Duration = Duration::from_secs(60);
/// The bytes before the offset a transcript is known again by.
const TAIL: u64 = 64;
/// At the load, what one transcript has appended is read up to this, and all
/// of them for this long; the passes read the rest.
const CATCH_UP: u64 = 1024 * 1024;
const CATCH_UP_FOR: Duration = Duration::from_millis(250);

#[derive(Serialize, Deserialize)]
struct Kept {
    rules: u32,
    scans: Vec<KeptScan>,
}

#[derive(Serialize, Deserialize)]
struct KeptScan {
    path: String,
    offset: u64,
    tail: Vec<u8>,
    /// in the scan's order, which [crate::background::select_open] goes by
    open: Vec<KeptStart>,
    /// the ids the notices named, the agent transcripts' offsets and the
    /// commands they started ([ScanState]): no agent transcript is read again
    ended: Vec<String>,
    logs: Vec<(String, u64)>,
    ran: Vec<KeptStart>,
}

/// A [Start] less its note: a command's text, which no row shows, stays out
/// of the file.
#[derive(Serialize, Deserialize)]
struct KeptStart {
    id: String,
    at: Option<Instant>,
    print: bool,
    kind: String,
    run: Option<String>,
}

fn kind_of(word: &str) -> Option<TaskKind> {
    use TaskKind::*;
    [Workflow, Agent, Shell, Task]
        .into_iter()
        .find(|k| k.as_str() == word)
}

/// The [TAIL] bytes before `offset`, fewer at the file's start; None where
/// the file does not reach that far.
fn tail_of(path: &Path, offset: u64) -> Option<Vec<u8>> {
    let from = offset.saturating_sub(TAIL);
    let mut f = File::open(path).ok()?;
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut buf = vec![0u8; (offset - from) as usize];
    f.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn back(k: KeptScan) -> Option<ScanState> {
    let path = PathBuf::from(&k.path);
    if tail_of(&path, k.offset)? != k.tail {
        return None;
    }
    let open = starts_of(k.open)?;
    let mut ended = CiMap::new();
    for id in k.ended {
        ended.insert(id, ());
    }
    let mut logs = CiMap::new();
    for (name, at) in k.logs {
        logs.insert(name, at);
    }
    Some(ScanState {
        path,
        offset: k.offset,
        open,
        done: false,
        cut: false,
        ended,
        logs,
        ran: starts_of(k.ran)?,
    })
}

fn starts_of(kept: Vec<KeptStart>) -> Option<CiMap<Start>> {
    let mut open = CiMap::new();
    for s in kept {
        let start = Start {
            kind: kind_of(&s.kind)?,
            id: s.id.clone(),
            at: s.at,
            print: s.print,
            run: s.run,
            note: None,
        };
        open.insert(s.id, start);
    }
    Some(open)
}

fn kept_starts(open: &CiMap<Start>) -> Vec<KeptStart> {
    open.values()
        .map(|s| KeptStart {
            id: s.id.clone(),
            at: s.at,
            print: s.print,
            kind: s.kind.as_str().to_string(),
            run: s.run.clone(),
        })
        .collect()
}

/// How far a scan is, the main transcript and each agent's.
type Mark = (String, u64, Vec<(String, u64)>);

/// The file, and what it was last given.
pub struct Keeper {
    path: PathBuf,
    /// each transcript and its offsets: what is open changes only with them
    saved: Vec<Mark>,
    at: Option<std::time::Instant>,
}

impl Keeper {
    /// The scans kept in `path`, those that still hold; none from a missing
    /// or a bad file, or one of other [RULES].
    pub fn load(path: PathBuf, env: &Env) -> (Keeper, CiMap<ScanState>) {
        let kept = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Kept>(&b).ok())
            .filter(|k| k.rules == RULES);
        let began = std::time::Instant::now();
        let mut scans = CiMap::new();
        for k in kept.into_iter().flat_map(|k| k.scans) {
            let key = k.path.clone();
            let Some(mut st) = back(k) else { continue };
            if began.elapsed() < CATCH_UP_FOR {
                let file = st.path.clone();
                scan(&mut st, &file, CATCH_UP, env);
            }
            scans.insert(key, st);
        }
        let keeper = Keeper {
            path,
            saved: Vec::new(),
            at: None,
        };
        (keeper, scans)
    }

    /// After a pass at `now`: `scans` saved where one moved, [EVERY] apart,
    /// or at once where the host is `ending`. A failed save's words come
    /// back, and it is tried again [EVERY] later.
    pub fn step(
        &mut self,
        scans: &CiMap<ScanState>,
        now: std::time::Instant,
        ending: bool,
    ) -> Option<String> {
        let soon = self.at.is_some_and(|a| now.duration_since(a) < EVERY);
        if soon && !ending {
            return None;
        }
        self.at = Some(now);
        let marks: Vec<Mark> = scans
            .iter()
            .map(|(k, s)| {
                let logs = s.logs.iter().map(|(n, &at)| (n.to_string(), at));
                (k.to_string(), s.offset, logs.collect())
            })
            .collect();
        if marks == self.saved {
            return None;
        }
        let kept = Kept {
            rules: RULES,
            scans: scans.values().filter_map(kept_of).collect(),
        };
        let r = serde_json::to_string(&kept)
            .map_err(|e| e.to_string())
            .and_then(|t| fsx::save_text(&self.path, &t).map_err(|e| e.to_string()));
        match r {
            Ok(()) => {
                self.saved = marks;
                None
            }
            Err(e) => Some(format!("background scans: {e}")),
        }
    }
}

fn kept_of(st: &ScanState) -> Option<KeptScan> {
    // a path that is no Unicode would name another file
    let path = st.path.to_str()?.to_string();
    if st.offset == 0 {
        return None;
    }
    Some(KeptScan {
        path,
        offset: st.offset,
        tail: tail_of(&st.path, st.offset)?,
        open: kept_starts(&st.open),
        ended: st.ended.keys().map(str::to_string).collect(),
        logs: st.logs.iter().map(|(n, &at)| (n.to_string(), at)).collect(),
        ran: kept_starts(&st.ran),
    })
}
