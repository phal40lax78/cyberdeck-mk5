//! The phone's board scan while the overlay is closed, as one
//! [cycle::pass](crate::cycle::pass) on a fresh context, for
//! `chatq-overlay --board-scan`, which chatqd runs. Unlike the host it starts
//! no panel, takes no lock, sends nothing and saves nothing: the caller writes
//! the one file it asked for.
//!
//! The snapshot is the host's shape, plus `cutInfo` (session id -> reset,
//! epoch ms), the oracle's CutInfo.

use crate::config::{Plat, config_value, read_overlay_config};
use crate::cycle::{PsInputs, pass};
use crate::paths::OverlayPaths;
use crate::types::{Ctx, Env, Pass, Seams};
use chatq_core::time::Flavour;
use serde_json::{Map, Value, json};
use std::path::PathBuf;

/// The config the scan's pass runs on: config.json's, with the cut-off rows
/// on, the restart rows none (autoContinueCrash on makes them PowerShell's,
/// and there is none to borrow), no reset ask, and the memory and leak looks
/// off. Auto-continue's states read config.json themselves, so they stand.
fn config(paths: &OverlayPaths, plat: Plat, fl: Flavour) -> Value {
    let mut c = match read_overlay_config(&paths.core.config(), plat, fl) {
        Some(c) => config_value(&c),
        None => Value::Null,
    };
    if !c.is_object() {
        c = Value::Object(Map::new());
    }
    c["cutOff"] = true.into();
    c["autoContinueCrash"] = true.into();
    c["autoContinue"] = "off".into();
    c["leakGB"] = 0.into();
    c["memoryWarn"] = 0.into();
    c
}

/// One pass over `data` and the homes of `env`, on `seams`.
pub fn scan(data: &str, env: &Env, seams: &Seams) -> Value {
    let paths = OverlayPaths::from_data(data);
    let plat = Plat {
        windows: seams.is_windows,
        mac: cfg!(target_os = "macos"),
    };
    let mut ctx = Ctx::default();
    ctx.config.mine = config(&paths, plat, env.fl);
    let ps = PsInputs {
        native_look: true,
        whole: true,
        ..PsInputs::default()
    };
    let mut p = Pass::start((seams.clock)(), env.zone);
    p.slice_ms = i64::MAX;
    let out = pass(&mut ctx, &ps, &paths, &p, seams, env);
    let resets: Map<String, Value> = out
        .cutoff
        .iter()
        .filter_map(|c| Some((c.id.clone(), json!(c.resets_at?))))
        .collect();
    let mut snap = out.snap;
    snap["cutInfo"] = Value::Object(resets);
    snap
}

/// [scan] on this machine: the homes the caller names, in place of the
/// environment's. Desktop's date and number rules, as chatqd's child has no
/// PowerShell over it. `user` is the user's home, where Antigravity's stores
/// are: of one with a chat open, the pass copies the database into `data` for
/// as long as it reads it.
pub fn real(data: &str, claude: PathBuf, codex: PathBuf, copilot: PathBuf, user: PathBuf) -> Value {
    let env = Env {
        claude_home: claude,
        codex_home: codex,
        copilot_home: copilot,
        user_home: user,
        ..Env::real(Flavour::Desktop)
    };
    let mut seams = Seams::real();
    // nothing is sent; the machine's own figures are not on the board
    seams.sender = std::sync::Arc::new(|_, _| Ok(()));
    seams.commit = Box::new(|| None);
    seams.sys = Box::new(|_| None);
    seams.sums = Box::new(|| Ok(None));
    scan(data, &env, &seams)
}
