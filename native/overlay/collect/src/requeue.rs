//! The console's Requeue button: [chatq_core::requeue::reset_job] with no
//! mode, over the collector's [ActEnv]. Vector: native/vectors/jobs-reset.json.

use crate::actions::ActEnv;
use chatq_core::requeue::{self, Env};
pub use chatq_core::requeue::{Reset, refusal};
use std::io;

/// [Reset-ChatqJob](src/commands.ps1) of the job with this id.
pub fn reset_job(act: &ActEnv, id: &str) -> io::Result<Reset> {
    let env = Env {
        p: &act.paths,
        fl: act.fl,
        zone: act.zone,
        now: (act.now)(),
    };
    requeue::reset_job(&env, id, "", None)
}
