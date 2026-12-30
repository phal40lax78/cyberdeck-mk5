//! What a watcher that stopped mid-run left behind, put right as the loop
//! starts: the CLIs it left running are ended, the interrupted jobs are
//! repaired, then the plugin's ask hook and the other CLIs' live hooks are
//! synced. Every start runs it: with nothing left it reads a few files and
//! starts nothing.

use super::Ctx;
use super::looping::{DOT, Host, text_of};
use super::orphan;
use super::probe::{claude_home, copilot_home, spool};
use super::runio::RunLive;
use super::spawn::home;
use crate::claudecli::Claude;
use chatq_core::askhook::leftovers;
use chatq_core::askplugin;
use chatq_core::board;
use chatq_core::config::read_config;
use chatq_core::hooklive::{self, Homes, Tool};
use chatq_core::jobs::{self, INTERRUPTED, Written, files_with_id};
use chatq_core::jobstore::new_guid;
use chatq_core::json;
use chatq_core::launch;
use chatq_core::permitlive;
use chatq_core::repair::permit_leftovers;
use chatq_core::repeat;
use chatq_core::runpre::PreAlert;
use chatq_core::runstate::{self, Stamp};
use chatq_core::time::{Flavour, Zone, date_of_in};
use chrono::Utc;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// The CLIs a dead watcher left running, then the jobs it left `running`,
/// which can be sent again from here on, then what its runs left for the
/// phone's bridge, the question hook's requests whose hook is gone, and the
/// plugin. None stops the next.
pub fn repair(h: &mut dyn Host, ctx: &Ctx) {
    let (p, fl) = (&ctx.p, ctx.fl);
    orphan::end_left(h, p);
    let mut ids: Vec<String> = Vec::new();
    for j in h.jobs() {
        let id = text_of(&j, "id");
        if jobs::left_running(&j, ctx.pid, fl) && !ids.contains(&id) {
            ids.push(id);
        }
    }
    for id in ids {
        interrupted(h, ctx, &id);
    }
    // an end written with its next copy still to make; one never written is
    // noted again when it is
    for left in repeat::owed(p, fl) {
        if let Some(job) = h.job(&left.id).filter(|j| left.due(j)) {
            h.repeat(&job, &left.why);
        }
        repeat::settled(p, &left.id);
    }
    if let Err(e) = permit_leftovers(p, Utc::now(), fl, Zone::Local) {
        h.dlog(&format!("repair: replies.json was not saved: {e}"));
    }
    leftovers::sweep(&p.ask_dir(), Utc::now(), fl, Zone::Local);
    permitlive::sweep(&p.permit_live_dir(), Utc::now(), fl, Zone::Local);
    if let Some(said) = sync_plugin(ctx) {
        h.wlog(&said);
    }
    for said in live_hooks(ctx) {
        h.wlog(&said);
    }
}

/// chatq's hook for a prompt into a chat at work ([hooklive]) in the hooks
/// file of each CLI that is on and has been used here; the lines for
/// watcher.log. Not for a chatqd named by hand, a build or a test: the user's
/// own files are to name the installed one alone.
fn live_hooks(ctx: &Ctx) -> Vec<String> {
    let named = std::env::var_os("CHATQ_CHATQD").is_some_and(|v| !v.is_empty());
    if cfg!(test) || named {
        return Vec::new();
    }
    let (p, fl) = (&ctx.p, ctx.fl);
    let user = home(ctx);
    let homes = Homes {
        codex: std::env::var_os("CODEX_HOME")
            .filter(|v| !v.is_empty())
            .map_or_else(|| Path::new(&user).join(".codex"), PathBuf::from),
        copilot: copilot_home(std::env::var("COPILOT_HOME").ok(), &user),
        user: user.into(),
    };
    let mut on = hooklive::tools_on(&read_config(&p.config(), fl));
    on.retain(|t| homes.used(*t));
    if on.is_empty() {
        return Vec::new();
    }
    match launch::hooks_exe(p, crate::VERSION, Utc::now()) {
        Some(exe) => put_live_hooks(&on, &homes, &exe, &p.root, fl),
        None => Vec::new(),
    }
}

fn put_live_hooks(on: &[Tool], homes: &Homes, exe: &str, root: &str, fl: Flavour) -> Vec<String> {
    let one = |t: &Tool| {
        let (name, file) = (t.name(), homes.file(*t));
        let file = file.display();
        let trust = if *t == Tool::Codex {
            " - Codex runs it once you trust it: type /hooks in codex"
        } else {
            ""
        };
        match hooklive::sync(*t, homes, Some(exe), root, false, fl) {
            Ok(false) => None,
            Ok(true) => Some(format!(
                "a prompt goes into a {name} chat at work: chatq's hook is in {file}{trust}"
            )),
            Err(why) => Some(format!(
                "no prompt goes into a {name} chat at work: {file} was left alone: {why}"
            )),
        }
    };
    on.iter().filter_map(one).collect()
}

/// One job left `running`: failed, never sent again on its own, since it may
/// have done half its work; then a repeating one's next copy, unless
/// `chatqrun -Stop` had asked it to stop, its alert and its run-state's end.
fn interrupted(h: &mut dyn Host, ctx: &Ctx, id: &str) {
    let (p, fl) = (&ctx.p, ctx.fl);
    let live = RunLive::from_ctx(ctx);
    let cancel = p.queue_dir().join(format!("{id}.cancel"));
    let stopped = cancel.exists();
    if stopped {
        let _ = fs::remove_file(&cancel);
        repeat::settled(p, id);
    } else if let Some(job) = h.job(id) {
        repeat::owe(p, &job, INTERRUPTED);
    }
    let landed = |job: &Value| {
        let path = text_of(job, "path");
        let prompt = board::read_prompt(&p.queue_dir().to_string_lossy(), job);
        !path.is_empty()
            && live.prompt_landed(
                Path::new(&path),
                &prompt.ok().flatten().unwrap_or_default(),
                date_of_in(json::get(Some(job), "startedAt"), fl, Zone::Local),
                &text_of(job, "provider"),
            )
    };
    for done in jobs::interrupt(p, id, ctx.pid, &landed, fl, Utc::now()) {
        match done {
            Ok(Written::Saved(job)) => {
                if !stopped {
                    h.repeat(&job, INTERRUPTED);
                }
                told(h, ctx, &live, &job);
            }
            Ok(Written::Left) => {}
            Err(e) => h.dlog(&format!("{id}.json could not be failed: {e}")),
        }
    }
}

/// The alert of a job just failed, and its run-state ended.
fn told(h: &mut dyn Host, ctx: &Ctx, live: &RunLive, job: &Value) {
    let alert = PreAlert {
        event: "failed",
        text: format!("{} {DOT} interrupted mid-run", text_of(job, "title")),
        priority: 2,
        loud: false,
    };
    let tag = format!("#{}", text_of(job, "seq"));
    h.send_alerts(&[alert], Some(job), &tag);
    let (p, fl) = (&ctx.p, ctx.fl);
    let file = files_with_id(&p.queue_dir(), &text_of(job, "id"), fl);
    let at = Stamp {
        id: new_guid(),
        runner_pid: ctx.pid,
        now: Utc::now(),
        zone: Zone::Local,
        job_path: file
            .first()
            .map(|n| p.queue_dir().join(n).to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    runstate::end_left(p, fl, job, live.user_away(&live.config()), &at);
}

/// A question hook the user put in Claude's settings themselves, which
/// still runs PowerShell: theirs, so only said.
fn own_ask_hook(claude_home: &Path) -> Option<&'static str> {
    let settings = std::fs::read(claude_home.join("settings.json")).ok()?;
    String::from_utf8_lossy(&settings)
        .contains("ask-hook.ps1")
        .then_some(
            "your Claude settings have a hook of your own naming ask-hook.ps1, which is gone - it does nothing",
        )
}

/// [askplugin::sync] with the real `claude`, and the line for watcher.log.
fn sync_plugin(ctx: &Ctx) -> Option<String> {
    let (p, fl, now) = (&ctx.p, ctx.fl, Utc::now());
    let cfg = read_config(&p.config(), fl);
    if let Some(line) = own_ask_hook(&claude_home(ctx)) {
        ctx.wlog(line);
    }
    let want = askplugin::wanted(&cfg, askplugin::saver_on(p), fl);
    if !want.any() {
        return None;
    }
    let claude = Claude {
        fl,
        home: home(ctx),
        claude_home: claude_home(ctx),
        spool: spool(ctx),
    };
    claude.with_setup(p, now, want, askplugin::sync)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_puts_each_hook_in_once_and_says_so() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join("chatqd-live-hooks");
        let _ = fs::remove_dir_all(&d);
        let homes = Homes {
            user: d.clone(),
            codex: d.join(".codex"),
            copilot: d.join(".copilot"),
        };
        let go = |on: &[Tool]| put_live_hooks(on, &homes, "C:/c.exe", "C:/r", Flavour::Core);
        let said = go(&[Tool::Codex, Tool::Copilot]);
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].contains("/hooks in codex"), "{said:?}");
        assert!(!said[1].contains("trust"), "{said:?}");
        assert!(homes.file(Tool::Codex).exists() && homes.file(Tool::Copilot).exists());
        assert!(!homes.file(Tool::Antigravity).exists());
        assert!(go(&[Tool::Codex, Tool::Copilot]).is_empty());
        fs::write(homes.file(Tool::Codex), "[]").unwrap();
        let said = go(&[Tool::Codex]);
        assert!(said[0].contains("left alone"), "{said:?}");
        assert_eq!(fs::read(homes.file(Tool::Codex)).unwrap(), b"[]");
    }
}
