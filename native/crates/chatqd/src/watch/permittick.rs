//! What a permission tick ([chatq_core::permittick]) does through a [Live]:
//! the push, the registry, the job and the logs.

use super::looping::{Host, Live, text_of};
use super::probe;
use chatq_core::jobs::{self, set_prop};
use chatq_core::json::{get, parse_tolerant_in, to_ps_string, truthy};
use chatq_core::log::write_reply_log;
use chatq_core::permit::network_path;
use chatq_core::permitcard::{card_json, permit_excerpt, push_text};
use chatq_core::permitgate::Listed;
use chatq_core::permitrun::{self, Ready};
use chatq_core::permittick::{TickIo, TickRun};
use chatq_core::provider::Cli;
use chatq_core::replystate::{Permit, use_state};
use chatq_core::risk::{self, risk};
use chatq_core::run::{Open, Seen};
use chatq_core::runlaunch::ExeFound;
use chatq_core::state::WatchState;
use chatq_core::stream::St;
use chatq_core::time::{Instant, Zone, stamp_utc};
use chatq_send::Alert;
use chrono::Utc;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// What the look hands [Host::permit_tick] of one run.
pub struct PermitAsk<'a> {
    /// the job's id
    pub job: &'a str,
    pub run: TickRun<'a>,
    /// the run's folder, as the gate read it
    pub listing: &'a [Listed],
    pub st: &'a St,
    pub seen: &'a mut BTreeMap<String, Seen>,
    pub open: &'a mut BTreeMap<String, Open>,
    pub now: Instant,
}

/// The effects of one run's tick.
pub(super) struct Asks<'h, 'c> {
    pub live: &'h mut Live<'c>,
    pub w: &'h mut WatchState,
    /// the job as its file held it when the tick began
    pub job: Value,
}

impl Asks<'_, '_> {
    fn seq(&self) -> String {
        text_of(&self.job, "seq")
    }

    /// The CLI the run was started with, and its version: the one a probe has
    /// asked already, but never a failure to say it.
    fn cli(&mut self) -> ExeFound {
        let env = probe::find_env(self.live.ctx);
        let versions = &mut self.live.memo.versions;
        let mut found = probe::find_cli(&text_of(&self.job, "provider"), &env, versions);
        if let (Some(exe), None) = (&found.exe, &found.version) {
            found.version = versions.get(exe, true);
        }
        found
    }
}

impl TickIo for Asks<'_, '_> {
    fn ready(&mut self) -> Result<Ready, String> {
        let (cfg, fl) = (self.live.cfg_now(), self.live.ctx.fl);
        let job = self.job.clone();
        permitrun::ready(&cfg, &job, Utc::now(), fl, || Ok(self.cli()))
    }

    /// The "permission" push, priority 2 and loud (a headless run has no
    /// window to ask in), its card sealed into the link under the alert's own
    /// id, the registry entry holding what the answer must match.
    fn push(&mut self, req: &Value, digest: &str, until: Instant) -> Result<String, String> {
        let ctx = self.live.ctx;
        let text = |n: &str| to_ps_string(get(Some(req), n));
        let (rid, tool) = (text("rid"), text("tool"));
        let input = parse_tolerant_in(text("inputRaw").as_bytes(), ctx.fl).value;
        let cwd = text_of(&self.job, "cwd");
        let shown = permit_excerpt(&tool, input.as_ref(), &cwd, ctx.fl, &network_path);
        let words = push_text(&tool, &self.job, until, Zone::Local, &ctx.culture);
        let cli = Cli::of(&text_of(&self.job, "provider"));
        let places = risk::places();
        let labels = risk(cli, &tool, input.as_ref(), &cwd, &places, &network_path);
        let alert = Alert {
            job: Some(self.job.clone()),
            loud: true,
            quick: true,
            tag: Some(format!("chatq-p-{rid}")),
            toast_text: Some(format!(
                "{words} (answer on the phone or in the Queue window)"
            )),
            card: Some(card_json(
                &tool, &shown, labels, &self.job, digest, until, ctx.fl,
            )),
            permit: Some(Permit {
                run: Some(text("run")),
                rid: Some(rid),
                digest: Some(digest.to_string()),
                until: Some(until),
                state: Some("open".into()),
                tool: Some(tool),
                tool_use_id: Some(text("toolUseId")),
                asked: Some(Utc::now()),
                answered_at: None,
            }),
            ..Alert::new("permission", &words, 2)
        };
        let tag = format!("#{}", self.seq());
        let out = self
            .live
            .sending(Some(&tag), Some(self.w), |s, carry| s.send(carry, &alert))?;
        if let Some(why) = out.reply_skipped {
            ctx.dlog(&format!("{tag}: no reply link - {why}"));
        }
        if out.pushed {
            self.live.permits_pushed.insert(text("rid"));
        }
        match (out.sent, out.last_aid) {
            (true, Some(aid)) => Ok(aid),
            (true, None) => Err("the alert could not be registered".into()),
            (false, _) => Err(out
                .last_error
                .filter(|e| !e.is_empty())
                .unwrap_or_else(|| "the push did not go".into())),
        }
    }

    fn entry(&mut self, rid: &str, state: &str) -> bool {
        let (ctx, now) = (self.live.ctx, Utc::now());
        use_state(&ctx.p, 0.0, now, ctx.fl, Zone::Local, |s| {
            s.set_permit(rid, state, now)
        })
        .unwrap_or(false)
    }

    fn line(&mut self, rid: &str, tool: &str, what: &str) {
        let text = permitrun::line(rid, &self.seq(), tool, what);
        write_reply_log(&self.live.ctx.p.log_dir(), &text, Utc::now(), Zone::Local);
    }

    fn settled(&mut self, rid: &str, state: &str) {
        self.live.permit_ended(rid, state);
    }

    fn waiting(&mut self, on: Option<(&str, Instant)>) -> Result<(), String> {
        let ctx = self.live.ctx;
        let v = match on {
            Some((tool, until)) => json!({"tool": tool, "until": stamp_utc(until)}),
            None => Value::Null,
        };
        jobs::update_job(&ctx.p, &text_of(&self.job, "id"), ctx.fl, |j| {
            if v.is_null() && !truthy(get(Some(j), "permitWaiting")) {
                return false;
            }
            set_prop(j, "permitWaiting", v);
            true
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
    }

    fn log(&mut self, text: &str) {
        self.live.wlog(text);
    }
}
