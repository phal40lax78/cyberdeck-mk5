//! `chatqd push --root <R>` (native/SPEC.md 2.13): an alert PowerShell made,
//! read as JSON from stdin, sent to the phone's browser. The encryption is
//! here only, so PowerShell hands its alerts over. 0 when sent; else 1, with
//! why on stdout for the caller's log.

use crate::USAGE;
use crate::seams::Seams;
use crate::send::ChatqdTransport;
use chatq_core::config::read_config;
use chatq_core::log::add_log_line;
use chatq_core::paths::Paths;
use chatq_core::time::Flavour;
use chatq_send::{Env, SystemEnv, push};
use chrono::Utc;
use serde_json::Value;
use std::io::Read;
use std::process::ExitCode;

pub fn run(args: &[String]) -> ExitCode {
    let [flag, root] = args else {
        return ExitCode::from(USAGE);
    };
    if flag != "--root" {
        return ExitCode::from(USAGE);
    }
    let mut text = String::new();
    let _ = std::io::stdin().read_to_string(&mut text);
    match send(&Paths::new(root), &Seams::load(), &text) {
        None => {
            println!("sent");
            ExitCode::SUCCESS
        }
        Some(why) => {
            println!("{why}");
            ExitCode::FAILURE
        }
    }
}

/// None when sent.
fn send(paths: &Paths, seams: &Seams, text: &str) -> Option<String> {
    let Ok(alert) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else {
        return Some("the alert did not read".into());
    };
    // as the hooks: the PowerShell beside it may be Windows PowerShell
    let fl = Flavour::Desktop;
    let env = SystemEnv::new(paths, fl);
    let transport = ChatqdTransport::new(seams.alert_capture.clone());
    let logs = paths.log_dir();
    let cfg = read_config(&paths.config(), fl);
    let random = |b: &mut [u8]| env.random(b);
    let sleep = |d| env.sleep(d);
    let log = |t: &str| {
        let _ = add_log_line(&logs, "chatqd.log", t, Utc::now());
    };
    let cx = push::Cx {
        paths,
        fl,
        transport: &transport,
        now: Utc::now(),
        random: &random,
        sleep: &sleep,
        log: &log,
    };
    push::send_finished(&cx, &cfg, &alert)
}
