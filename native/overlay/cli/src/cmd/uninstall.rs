//! `uninstall-prepare`: what [chatuninstall](src/discoverability.ps1) does
//! before the shell's own half (the profiles, the Start menu link, the
//! folder): its hooks out of the CLIs' files, then the watcher and the
//! overlay stopped. Exit code 0 lets the script go on. The refusals for data
//! that is the only copy are the script's, which keeps them with no exe.

use super::chatqset::hook_homes;
use super::queue::Ctx;
use crate::out::{self, Colour};
use crate::req::Request;
use crate::words::overlay;
use chatq_core::askhook::config::ask_config;
use chatq_core::askplugin::{self, Setup, Site, Want};
use chatq_core::config::read_config;
use chatq_core::hooklive::{self, Tool};
use chatq_core::{clifind, fsx, launch, permitclifile};
use chatq_overlay_collect::host::close;
use chatq_overlay_collect::paths;
use chatqd::claudecli::{self, Claude};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A watcher still there this long after a stop is hung.
const WATCHER_WAIT: Duration = Duration::from_secs(600);
const OVERLAY_WAIT: Duration = Duration::from_secs(8);

pub fn run(r: &Request) -> i32 {
    let c = Ctx::new(r);
    let (all, preflight) = (r.flag("All"), r.flag("Preflight"));
    let cfg = read_config(&c.p.config(), c.fl);
    if !plugin(r, &c, &cfg, all, preflight) {
        return 1;
    }
    // -Preflight removes nothing: the -All after it does
    if preflight {
        out::line("preflight ok");
        return 0;
    }
    cli_hooks(r, &c, &cfg, all);
    stop(&c, all)
}

/// The Claude Code plugin chatq-ask: removed with -All, since it runs what is
/// in the folder. False where -All has to stop.
fn plugin(r: &Request, c: &Ctx, cfg: &Value, all: bool, preflight: bool) -> bool {
    let ask = ask_config(cfg, c.fl);
    // the plugin's folder stays until the plugin is gone, whatever ask.on
    // says: an -Ask off whose uninstall failed leaves it, and the plugin
    let plugged = Path::new(&c.p.data).join("claude-plugin").is_dir();
    let saver = cfg!(windows) && askplugin::saver_on(&c.p);
    let chatqd = std::env::var("CHATQ_CHATQD").ok();
    // the approval hook is chatqd's: with none there is none to speak of
    let permits = cfg!(windows)
        && askplugin::wanted(cfg, saver, c.fl).permits
        && launch::binary_path(&c.p, &r.loader, chatqd.as_deref()).is_file();
    let name = if saver || permits {
        "the Claude Code plugin chatq-ask"
    } else {
        "the question hook"
    };
    let mut offs = vec!["chatnotify -Ask off"];
    if permits {
        offs.push("chatnotify -PermitChats off");
    }
    let off = if saver {
        format!(
            "{} and Token saver Off in Settings > Setup view",
            offs.join(", ")
        )
    } else {
        offs.join(" and ")
    };
    let refused = |why: &str| {
        out::say(
            &format!(
                "  {name} could not be removed ({why}) - nothing deleted; {off}, then chatuninstall -All again"
            ),
            Colour::Yellow,
        );
        false
    };
    if (ask.on || plugged) && all {
        if ask.manual && ask.on {
            out::say(
                "  take the PermissionRequest hook naming ask-hook.ps1 out of your Claude settings first - it runs a file in this folder",
                Colour::Yellow,
            );
            return false;
        }
        let home = claudecli::home(&c.p.root);
        let claude_home = PathBuf::from(&r.claude);
        // it refuses here only where the removal cannot run at all, so a
        // -All refused for it has not cost another PowerShell its profile line
        if preflight {
            let env = clifind::Env::process(Path::new(&home), &claude_home);
            let there =
                clifind::exe_pick("claude", &env).is_some_and(|p| Path::new(&p.path).is_file());
            return there || refused("claude is not on PATH");
        }
        let claude = Claude {
            fl: c.fl,
            home,
            claude_home: claude_home.clone(),
            spool: c.p.native_file("uninstall-claude.err"),
        };
        let setup = Setup {
            paths: &c.p,
            version: &r.loader,
            want: Want::default(),
            site: Site {
                root: &c.p.root,
                data: &c.p.data,
                exe: None,
            },
            claude_home: &claude_home,
            now: c.now,
            fl: c.fl,
        };
        if let Err(why) = askplugin::uninstall(&setup, &mut |args| claude.run(args)) {
            return refused(&why);
        }
        let with: Vec<&str> = [
            (saver, "the token saver hook"),
            (permits, "the approval hook"),
        ]
        .into_iter()
        .filter_map(|(on, what)| on.then_some(what))
        .collect();
        let said = if with.is_empty() {
            "  removed the question hook (the Claude Code plugin chatq-ask)".to_string()
        } else {
            format!(
                "  removed the Claude Code plugin chatq-ask, {} with it",
                with.join(" and ")
            )
        };
        out::say(&said, Colour::DarkGray);
    } else if ask.on {
        out::say(
            "  the question hook stays - chatnotify -Ask off removes it",
            Colour::DarkGray,
        );
    }
    if permits && !all {
        out::say(
            "  approvals in your own chats stay - chatnotify -PermitChats off removes them",
            Colour::DarkGray,
        );
    }
    if saver && !all {
        out::say(
            "  the token saver stays - turn it Off in Settings > Setup view to remove it",
            Colour::DarkGray,
        );
    }
    true
}

/// Approvals in Codex's and Copilot CLI's chats, and prompts into theirs
/// and Antigravity's: a hook in their own files, taken out with -All. What is
/// off is never put back on.
fn cli_hooks(r: &Request, c: &Ctx, cfg: &Value, all: bool) {
    if !all {
        for tool in permitclifile::chats_in(cfg) {
            out::say(
                &format!(
                    "  approvals in {} chats stay - chatnotify -PermitIn none removes them",
                    tool.name()
                ),
                Colour::DarkGray,
            );
        }
        let homes = hook_homes();
        let there = |t: &Tool| homes.file(*t).exists();
        if hooklive::tools_on(cfg).iter().any(there) {
            out::say(
                "  the hooks for prompts into open chats stay - chatq -LiveIn none removes them",
                Colour::DarkGray,
            );
        }
        return;
    }
    let homes = hook_homes();
    for tool in Tool::ALL {
        let file = homes.file(tool);
        let file = file.display();
        match hooklive::sync(tool, &homes, None, &r.root, false, c.fl) {
            Ok(true) => out::say(
                &format!("  removed chatq's hook from {file}"),
                Colour::DarkGray,
            ),
            Ok(false) => {}
            Err(why) => out::say(
                &format!("  chatq's hook is still in {file}: {why}"),
                Colour::Yellow,
            ),
        }
    }
    let (codex, copilot) = (paths::codex_home(), paths::copilot_home());
    let ctx = permitclifile::Ctx {
        codex_home: &codex,
        copilot_home: &copilot,
        root: &r.root,
        exe: None,
        fl: c.fl,
    };
    // as a config with neither wants it: chatq's own entries alone go
    let none = json!({ "permit": { "chats": false, "chatsIn": [] } });
    for line in permitclifile::sync(&ctx, &none, None, &mut Vec::new()).lines {
        let colour = if line.tone == "warn" {
            Colour::Yellow
        } else {
            Colour::DarkGray
        };
        out::say(&format!("  {}", line.text), colour);
    }
}

/// Whether `held` turned false within `wait`.
fn let_go(held: impl Fn() -> bool, wait: Duration) -> bool {
    let until = Instant::now() + wait;
    while held() {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    true
}

fn stop(c: &Ctx, all: bool) -> i32 {
    let pending = c
        .jobs()
        .iter()
        .filter(|j| {
            matches!(
                j.get("state").and_then(Value::as_str),
                Some("queued" | "running")
            )
        })
        .count();
    if pending > 0 {
        let s = if pending == 1 { "" } else { "s" };
        out::say(
            &format!("  {pending} job{s} still queued - they will not be sent"),
            Colour::Yellow,
        );
    }
    let watcher = || fsx::lock_held(&c.p.lock());
    if watcher() {
        if let Err(e) = fsx::save_text(&c.p.stop(), "stop") {
            out::say(
                &format!("  the watcher could not be told to stop - {}", e.kind()),
                Colour::Yellow,
            );
            return i32::from(all);
        }
        // chatqd lets go of its lock as it exits, after every run it holds
        // has ended and finished, so the lock is what is waited on
        if let_go(watcher, WATCHER_WAIT) {
            out::say("  stopped the watcher", Colour::DarkGray);
        } else {
            let kept = if all { " - nothing deleted" } else { "" };
            out::say(
                &format!("  the watcher is still running 10 minutes after the stop{kept}"),
                Colour::Yellow,
            );
            if all {
                return 1;
            }
        }
    }
    // the overlay's open lock file would keep -All from deleting data/
    if overlay::alive(&c.p)
        && overlay::tell(&c.p, "stop")
        && let_go(|| overlay::alive(&c.p), OVERLAY_WAIT)
    {
        out::say("  stopped the overlay", Colour::DarkGray);
    }
    // the overlay keeps a stop as a close by hand, held until the next
    // sign-in: an uninstall is none, and a chatinstall after it in this
    // sign-in must not be left closed
    let _ = close::clear(&overlay::overlay_paths(&c.p).state(), c.fl);
    0
}
