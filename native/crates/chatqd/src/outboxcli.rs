//! `chatqd outbox --root <R> [--culture <C>]` (native/SPEC.md 2.14): the
//! outbox's sender the overlay's host starts, a process of its own so a send
//! outlasts the host's job and the host itself. The sending is
//! [chatq_send::outbox]'s, over a Sender built as the permit hook builds one,
//! with one [Carry] for the process as the PowerShell sender's `$script:`
//! variables live.
//!
//! What only PowerShell reads its way is left where it is: the PowerShell
//! sender is started once and sends it and all after it. That sender never
//! starts this one, so there is no loop. Exits 0.

use crate::USAGE;
use crate::seams::Seams;
use crate::send::{ChatqdEnv, ChatqdTransport};
use crate::sys::{self, Kind};
use chatq_core::config::read_config;
use chatq_core::culture::Culture;
use chatq_core::launch::{ps_outbox_args, ps_outbox_command};
use chatq_core::log::add_log_line;
use chatq_core::outbox::Read;
use chatq_core::paths::{LOADER, Paths, join};
use chatq_core::replystate::Error;
use chatq_core::time::{Flavour, Zone};
use chatq_core::{fsx, outbox, replyconfig, replystate};
use chatq_send::outbox::{Cx, Outlet, send_all};
use chatq_send::{Alert, Caller, CallerKind, Carry, Outcome, Sender, SystemEnv};
use chrono::Utc;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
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

/// config.json did not read as written: PowerShell's to deal with.
pub(crate) fn config_theirs(paths: &Paths, fl: Flavour) -> bool {
    fsx::read_json_raw(&paths.config(), fl).is_some_and(|(_, t)| t.repaired || t.lossy)
}

/// replies.json, or `cfg`'s reply.hours, is only PowerShell's to read.
pub(crate) fn replies_theirs(paths: &Paths, fl: Flavour, cfg: &Value) -> bool {
    matches!(
        replystate::read(&paths.replies(), fl, Zone::Local),
        Err(Error::PsOnly(_))
    ) || matches!(replystate::reply_hours(cfg), Err(Error::PsOnly(_)))
}

/// Why the alert in `file` (None: the held summary) is PowerShell's to send.
fn theirs(paths: &Paths, file: Option<&Path>) -> Option<&'static str> {
    if config_theirs(paths, FL) {
        return Some("config.json did not read as written");
    }
    if file.map(|f| outbox::read(f, FL)) == Some(Read::PsOnly) {
        return Some("the file did not read as written");
    }
    let cfg = read_config(&paths.config(), FL);
    let rc = replyconfig::read_in(&cfg, Utc::now(), FL, Zone::Local);
    if rc.on && replies_theirs(paths, FL, &cfg) {
        return Some("replies.json or reply.hours is PowerShell's to read");
    }
    None
}

impl Outlet for Native<'_> {
    fn theirs(&mut self, next: Option<&Path>) -> Option<String> {
        theirs(self.paths, next).map(str::to_string)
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
    #[cfg(windows)]
    let env = {
        let (root, seams) = (paths.root.clone(), seams.clone());
        env.with_starter(Box::new(move || {
            crate::watch::start_watcher(&root, seams.clone())
        }))
    };
    let transport = ChatqdTransport::new(capture);
    let ps = chatq_core::askplugin::windows_ps(&std::env::var("SystemRoot").unwrap_or_default());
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
        log(&format!(
            "{}: left to the PowerShell sender - {}",
            left.name, left.why
        ));
        if let Err(e) = start_ps(paths, seams, &ps) {
            line(
                "outbox.log",
                &format!("the sender could not be started: {e}"),
            );
        }
    }
}

/// [Start-ChatqOutboxSender](src/phone.ps1), or its record when the `spawn`
/// seam is on.
fn start_ps(paths: &Paths, seams: &Seams, ps: &str) -> Result<(), String> {
    let env = |n: &str| std::env::var(n).ok().filter(|s| !s.is_empty());
    let command = ps_outbox_command(&join(&paths.root, LOADER), &paths.logs, &env);
    let args = ps_outbox_args(&command);
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    let cwd = env(var).unwrap_or_else(|| paths.root.clone());
    let record = json!({
        "engine": "ps", "exe": ps, "args": args,
        "cmdline": sys::command_line(ps, &args), "command": command, "cwd": cwd,
    });
    if seams.capture(&record) {
        return Ok(());
    }
    sys::launch(Kind::Ps, ps, &args, &cwd, &paths.logs, false, &mut |_| {})
        .map(|_| ())
        .map_err(|e| e.to_string())
}
