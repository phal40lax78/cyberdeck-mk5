//! `chatqd checkpoint-hook` (native/SPEC.md 5.5.3): the checkpoint's usage
//! look and telling, over [chatq_core::checkpointhook]. It reads no stdin, so
//! the command behind it can still run the PowerShell hook.

use super::{log_line, write_stdout};
use chatq_core::checkpointhook::{Call, run as call};
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Zone};
use chrono::Utc;
use std::path::PathBuf;

/// False when the call is to be done over by PowerShell.
pub fn run(root: &str, session: &str, sub: bool) -> bool {
    let paths = Paths::new(root);
    let config_dir = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default();
    let user_home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
    let end = call(
        &Call {
            paths: &paths,
            // the PowerShell hook is Windows PowerShell's
            fl: Flavour::Desktop,
            zone: Zone::Local,
            now: Utc::now(),
            config_dir: &config_dir,
            user_home: &user_home,
            session,
            sub,
        },
        &mut |line| write_stdout(line.as_bytes()),
    );
    if let Some(l) = end.log {
        log_line(&l);
    }
    !end.fall_back
}
