//! `chatqd outbox --root <R> [--culture <C>]` (native/SPEC.md 2.14): the
//! outbox's sender the overlay's host starts, a process of its own so a send
//! outlasts the host's job and the host itself. The sending is
//! [chatq_send::outbox]'s, over a Sender built as the permit hook builds one,
//! with one [Carry] for the process as the PowerShell sender's `$script:`
//! variables live.
//!
//! A file with a byte or a character that does not decode is used with U+FFFD
//! in its place. A config.json or reply state of no use keeps the alerts
//! where they are, said in watcher.log. Exits 0.

use crate::USAGE;
use crate::seams::Seams;
use crate::send::{ChatqdEnv, ChatqdTransport};
use crate::sys;
use chatq_core::culture::Culture;
use chatq_core::log::add_log_line;
use chatq_core::paths::Paths;
use chatq_core::replystate::Error;
use chatq_core::time::{Flavour, Zone};
use chatq_core::{fsx, replystate};
use chatq_send::outbox::{Cx, Outlet, send_all};
use chatq_send::{Alert, Caller, CallerKind, Carry, Outcome, Sender, SystemEnv};
use chrono::Utc;
use serde_json::Value;
use std::path::PathBuf;
use std::process::ExitCode;

/// The PowerShell sender is Windows PowerShell, and reads as it does.
const FL: Flavour = Flavour::Desktop;

pub fn run(args: &[String]) -> ExitCode {
    let (root, culture) = match args {
        [flag, root] if flag == "--root" => (root, None),
        [flag, root, c, culture] if flag == "--root" && c == "--culture" => {
            (root, Culture::from_arg(culture))
        }
        _ => return ExitCode::from(USAGE),
    };
    // first, so a watcher started from here inherits neither, as the
    // PowerShell sender drops both
    sys::set_env("CHATQ_OVERLAY", None);
    sys::set_env("PSExecutionPolicyPreference", None);
    send(
        &Paths::new(root),
        &Seams::load(),
        &culture.unwrap_or_else(Culture::invariant),
    );
    ExitCode::SUCCESS
}

struct Native<'a> {
    paths: &'a Paths,
    sender: &'a Sender<'a>,
    carry: Carry,
}

/// config.json did not read as written.
pub(crate) fn config_theirs(paths: &Paths, fl: Flavour) -> bool {
    fsx::read_json_raw(&paths.config(), fl).is_some_and(|(_, t)| t.repaired || t.lossy)
}

/// `cfg`'s reply.hours does not read as written.
pub(crate) fn hours_theirs(cfg: &Value) -> bool {
    matches!(replystate::reply_hours(cfg), Err(Error::PsOnly(_)))
}

/// Why no alert is sent: config.json cannot be read. A reply state or a
/// reply.hours that cannot be used holds nothing back - an alert kept here
/// would age out unsent, so it goes without its reply link.
fn theirs(paths: &Paths) -> Option<&'static str> {
    // None is no file, and a file that does not parse
    let file = paths.config();
    if file.exists() && fsx::read_json_raw(&file, FL).is_none() {
        return Some("config.json cannot be read - mend it or run chatnotify again");
    }
    None
}

impl Outlet for Native<'_> {
    fn theirs(&mut self) -> Option<String> {
        theirs(self.paths).map(str::to_string)
    }

    fn summary(&mut self) {
        self.sender.held_summary(&mut self.carry, false);
    }

    fn send(&mut self, alert: &Alert) -> Outcome {
        self.sender.send(&mut self.carry, alert)
    }
}

fn send(paths: &Paths, seams: &Seams, culture: &Culture) {
    let logs = paths.log_dir();
    let line = |name: &str, t: &str| {
        let one = t
            .split(['\r', '\n'])
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let _ = add_log_line(&logs, name, &one, Utc::now());
    };
    let capture = seams.alert_capture.clone();
    let env = ChatqdEnv::new(
        SystemEnv::new(paths, FL),
        Box::new(Utc::now),
        seams.clock,
        seams.idle_seconds,
        seams.alive,
        capture.clone(),
    )
    .with_reply_server(seams.ntfy_base.clone());
    #[cfg(any(windows, target_os = "macos"))]
    let env = {
        let (root, seams) = (paths.root.clone(), seams.clone());
        env.with_starter(Box::new(move || {
            crate::watch::start_watcher(&root, seams.clone())
        }))
    };
    let transport = ChatqdTransport::new(capture);
    let ps = crate::watch::host_ps();
    let caller = Caller {
        kind: CallerKind::Host,
        ps: PathBuf::from(&ps),
        job_tag: None,
    };
    let log = |t: &str| line("chatqd.log", t);
    let sender = Sender {
        paths,
        caller: &caller,
        transport: &transport,
        env: &env,
        fl: FL,
        culture,
        log: &log,
    };
    let cx = Cx {
        paths,
        fl: FL,
        zone: Zone::Local,
        now: &Utc::now,
        log: &|t| line("outbox.log", t),
    };
    let mut outlet = Native {
        paths,
        sender: &sender,
        carry: Carry::default(),
    };
    if let Err(left) = send_all(&cx, &mut outlet) {
        // they stay, and go once the file is put right
        let said = format!(
            "{}: not sent, and left in the outbox - {}",
            left.name, left.why
        );
        log(&said);
        line("watcher.log", &said);
    }
}
