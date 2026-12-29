//! `procs --pids 1,2`: each pid's start (a FILETIME), its parent, the
//! parent's start and name, from one process snapshot - what the extension
//! asked CIM for. Windows alone: elsewhere nothing is known, as the
//! extension has it.

use super::Args;
use chatq_core::live::procs;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub(super) fn run(a: &Args) -> Result<Value, String> {
    let pids: Vec<u32> = a
        .get("pids")
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .filter(|p| *p > 0)
        .collect();
    let mut out = Map::new();
    if cfg!(windows) {
        let list = super::processes(procs::snapshot).ok_or("the processes cannot be listed")?;
        let by: HashMap<u32, _> = list.iter().map(|p| (p.pid, p)).collect();
        let start = |pid: u32| procs::start_of(pid).unwrap_or(0).to_string();
        for pid in pids {
            let Some(p) = by.get(&pid) else { continue };
            // a parent gone, or not this user's to read, starts at 0
            let parent = by.get(&p.parent);
            out.insert(
                pid.to_string(),
                json!({
                    "start": start(pid),
                    "ppid": p.parent,
                    "parentStart": parent.map_or_else(|| "0".into(), |_| start(p.parent)),
                    "name": p.name,
                    "parentName": parent.map_or("", |q| q.name.as_str()),
                }),
            );
        }
    }
    Ok(json!({ "procs": out }))
}
