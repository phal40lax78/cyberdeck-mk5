//! [PostIo] for chatqd: the post-run's
//! leaves over [RunLive] and the core functions, and its one job write.
//!
//! The job's moves ([PostIo::complete_job], [PostIo::set_job_state]) are in
//! memory; [PostIo::write_job] writes the job once, Update-only, its
//! jobs.log line, and a repeating job's next copy ([Host::repeat]).
//!
//! [Host::repeat]: crate::watch::looping::Host::repeat

use super::world::{Moved, RunWorld};
use crate::watch::Ctx;
use crate::watch::looping::{send_about, sendable};
use chatq_core::autostreak::{self, Stepped};
use chatq_core::fresh::{FreshAsk, Via};
use chatq_core::fsx;
use chatq_core::jobs::{self, Updated, set_prop};
use chatq_core::json::{get, to_ps_string, truthy};
use chatq_core::lane::Alert;
use chatq_core::livesend;
use chatq_core::log::{add_log_line, write_reply_log};
use chatq_core::outcome::{self, Ended, LimitClock, PermitEnd};
use chatq_core::permitrun::{self, json_text};
use chatq_core::repeat;
use chatq_core::run::{PermitPlan, Plan};
use chatq_core::runcarry::{self, SESSION_SCAN_BUDGET, Took};
use chatq_core::runlive::{Listed, ShowArgs};
use chatq_core::runpost::PostIo;
use chatq_core::runpre::move_state;
use chatq_core::runstate::Run;
use chatq_core::time::{Flavour, Instant, Zone, parse_text, stamp_utc};
use chatq_core::transcript::Last;
use chatq_core::worktree::{self, Status, SysGit};
use chrono::Utc;
use serde_json::{Value, json};
use std::path::Path;

fn text(job: &Value, name: &str) -> String {
    to_ps_string(get(Some(job), name))
}

/// What the outcome reads of the clock: this chatqd's, and its log.
struct Clock<'a>(&'a Ctx);

impl LimitClock for Clock<'_> {
    fn now(&mut self) -> Instant {
        Utc::now()
    }
    fn zone(&self) -> Zone {
        Zone::Local
    }
    fn flavour(&self) -> Flavour {
        self.0.fl
    }
    fn log(&mut self, line: &str) {
        self.0.dlog(line);
    }
}

/// A completed job's `endLen`: the length of the file the job's `path` names,
/// or null when it names none.
fn end_len(job: &Value) -> Value {
    let path = text(job, "path");
    if path.is_empty() {
        return Value::Null;
    }
    std::fs::metadata(&path)
        .ok()
        .filter(|m| m.is_file())
        .map_or(Value::Null, |m| Value::from(m.len()))
}

impl RunWorld<'_> {
    /// A permission run's close, the file side: the run's open requests end,
    /// one line each (`phone: ` in watcher.log, and replies.log), and its
    /// folder goes.
    pub(super) fn close_permit_files(&mut self, run_id: &str, dir: &Path) {
        let ctx = self.ctx;
        let now = Utc::now();
        match permitrun::close_write(&ctx.p, ctx.fl, Zone::Local, now, run_id, dir) {
            Ok(moved) => {
                for m in &moved {
                    let line = permitrun::line(&m.rid, &self.seq, &m.tool, &m.state);
                    write_reply_log(&ctx.p.log_dir(), &line, now, Zone::Local);
                }
                for m in &moved {
                    self.h.permit_ended(&m.rid, &m.state);
                }
            }
            Err(e) => self.h.wlog(&format!("#{} permit: {e}", self.seq)),
        }
    }
}

impl PostIo for RunWorld<'_> {
    fn prompt_landed(&mut self, job: &Value, prompt: &str) -> bool {
        let since = parse_text(&text(job, "startedAt"), self.ctx.fl);
        self.live.prompt_landed(
            Path::new(&text(job, "path")),
            prompt,
            since,
            &text(job, "provider"),
        )
    }

    fn last_turn(&mut self, path: &str) -> Result<Option<Last>, String> {
        self.live.last_turn(Path::new(path))
    }

    fn config(&mut self) -> Value {
        self.live.config()
    }

    fn complete_job(&mut self, job: &mut Value, state: &str, result: &Value, why: &str) {
        let now = Utc::now();
        set_prop(job, "result", result.clone());
        set_prop(job, "endedAt", json!(stamp_utc(now)));
        let len = end_len(job);
        set_prop(job, "endLen", len);
        set_prop(job, "runnerPid", Value::Null);
        move_state(job, state, why, now);
        self.moved = Some(Moved {
            state: state.to_string(),
            why: why.to_string(),
            result: Some(result.clone()),
        });
    }

    fn set_job_state(&mut self, job: &mut Value, state: &str, why: &str) {
        move_state(job, state, why, Utc::now());
        self.moved = Some(Moved {
            state: state.to_string(),
            why: why.to_string(),
            result: None,
        });
    }

    fn auto_streak(&mut self, job: &Value) -> Stepped {
        let ctx = self.ctx;
        let live = &self.live;
        autostreak::step(&ctx.p, ctx.fl, Zone::Local, job, &mut |path| {
            live.last_turn(Path::new(path))
                .ok()
                .flatten()
                .map(|l| (&l).into())
        })
    }

    fn save_state(&mut self, w: &chatq_core::state::WatchState) {
        self.h.save_state(w);
    }

    fn board(&mut self) {
        self.h.board();
    }

    fn run_outcome(&mut self, plan: &Plan) -> Result<Value, String> {
        let ctx = self.ctx;
        let end = self
            .run_end()
            .cloned()
            .ok_or("the run left no end to read")?;
        let proc = end.proc.clone().ok_or("the run left no process to read")?;
        if plan.kept.into
            && proc.stopped.is_none()
            && let Some(v) = livesend::verdict(proc.exit_code, &proc.std_err)
        {
            return Ok(v);
        }
        let closed = plan.permit.as_ref().and_then(|pp| {
            permitrun::close_read(&ctx.p, ctx.fl, Zone::Local, Utc::now(), &pp.run_id, &pp.dir)
                .map_err(|e| ctx.dlog(&format!("run #{}: the permit's close read: {e}", plan.seq)))
                .ok()
        });
        let path = text(&plan.job, "path");
        let ended = Ended {
            cli: plan.provider,
            mode: plan.launch.mode.as_deref().unwrap_or(""),
            st: &end.st,
            proc: &proc,
            permit: closed.as_ref().map(|c| PermitEnd {
                closed: c,
                seen: end.seen.len(),
            }),
            log: &plan.launch.log,
            path: Some(Path::new(&path)).filter(|p| !p.as_os_str().is_empty()),
            run_at: end.run_at,
        };
        outcome::run(&ended, &mut Clock(ctx)).map(|o| o.to_json())
    }

    fn remove_cancel(&mut self, path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    fn close_permit_run(&mut self, job: &mut Value, permit: &PermitPlan) {
        self.close_permit_files(&permit.run_id, &permit.dir);
        if truthy(get(Some(job), "permitWaiting")) {
            set_prop(job, "permitWaiting", Value::Null);
        }
    }

    fn clear_permit_failure(&mut self) {
        let _ = std::fs::remove_file(self.ctx.p.permit_dir().join("bridge-failed.json"));
    }

    fn new_chat_path(&mut self, job: &mut Value) {
        self.live.new_chat_path(job);
    }

    fn held_title(&mut self, job: &mut Value) {
        self.live.held_title(job);
    }

    fn permit_log(&mut self, line: &str) {
        let one = line.replace(['\r', '\n'], " ");
        let _ = add_log_line(
            &self.ctx.p.log_dir(),
            "permit.log",
            &format!("[{}] {one}", std::process::id()),
            Utc::now(),
        );
    }

    fn save_permit_failure(&mut self, seq: &Value, why: &str) {
        let ctx = self.ctx;
        let body = json!({"at": stamp_utc(Utc::now()), "seq": seq, "why": why});
        let _ = fsx::save_text(
            &ctx.p.permit_dir().join("bridge-failed.json"),
            &json_text(&body, Flavour::Desktop),
        );
    }

    fn late_window(&mut self, job: &Value, run_start: Instant) -> Result<bool, String> {
        self.live.late_window(
            &text(job, "home"),
            &text(job, "sessionId"),
            Zone::Local.wall(run_start),
        )
    }

    fn run_took(&mut self, path: &str, from: i64) -> Option<Took> {
        Some(runcarry::took(Path::new(path), from, SESSION_SCAN_BUDGET))
    }

    fn relist(&mut self, job: &Value) -> Result<Listed, String> {
        self.live.relist(
            Path::new(&text(job, "path")),
            &text(job, "sessionId"),
            &text(job, "home"),
        )
    }

    fn idle_seconds(&mut self) -> Option<f64> {
        self.live.idle_seconds()
    }

    fn show_fresh(&mut self, job: &Value, args: &ShowArgs) -> Result<Option<String>, String> {
        let home = text(job, "home");
        let live = self.live.live_sessions(&home)?;
        let (sid, cwd, title) = (text(job, "sessionId"), text(job, "cwd"), text(job, "title"));
        let path = text(job, "path");
        let ask = FreshAsk {
            via: Via::Run,
            sid: &sid,
            cwd: &cwd,
            title: &title,
            config_dir: &home,
            transcript: Some(path.as_str()).filter(|p| !p.is_empty()),
            seconds: args.seconds,
            away: Some(args.away),
            auto: args.auto,
            handover_pids: &args.handover_pids,
            job_id: &args.job_id,
            judge_only: false,
            grace_seconds: 0,
            host_pid: 0,
            started_before: None,
        };
        let fresh = self.live.show_fresh_run(&ask, &live)?;
        Ok(Some(fresh.old_process.word().to_string()).filter(|w| !w.is_empty()))
    }

    fn reload_request(&mut self, title: &str, cwd: &str, kind: &str) {
        self.live
            .reload_request(&chatq_core::live::signals::Request {
                kind,
                cwd,
                title,
                ..Default::default()
            });
    }

    fn worktree_status(&mut self, entry: &Value) -> Status {
        worktree::status(&mut SysGit, entry)
    }

    fn job_log(&mut self, line: &str) {
        self.jobs_log(line);
    }

    // `_took` is in the job's history already, and the jobs.log line below is
    // the move's own words, so nothing is left to do with it
    fn write_job(&mut self, job: &Value, _took: &str) {
        let (ctx, id) = (self.ctx, text(job, "id"));
        let moved = self.moved.take();
        // a move that is not a completion ends no job
        let ended = moved.as_ref().filter(|m| m.result.is_some());
        if let Some(m) = ended {
            repeat::owe(&ctx.p, job, &m.why);
        }
        let whole = job.clone();
        let saved = match jobs::update_job(&ctx.p, &id, ctx.fl, |f| {
            *f = whole;
            true
        }) {
            Ok(Updated::Saved(now)) => {
                if let Some(m) = &moved {
                    // the move's line, as a completion writes it: no took
                    self.jobs_log(&Self::move_line(job, &m.state, &m.why));
                }
                if let Some(m) = ended {
                    self.h.repeat(&now, &m.why);
                }
                true
            }
            Ok(Updated::Gone | Updated::Declined(_)) => false,
            Ok(Updated::Twin(n)) => {
                self.h
                    .dlog(&format!("{id} is in {n} job files - not written"));
                false
            }
            Err(e) => {
                self.h.dlog(&format!("{id} could not be written: {e}"));
                false
            }
        };
        if !saved {
            repeat::settled(&ctx.p, &id);
            self.h.dlog(&format!(
                "#{}: the job was not written at the run's end",
                self.seq
            ));
        }
    }

    fn write_ended(&mut self, job: &Value, run: &Run) {
        self.write_ended_state(job, run);
    }

    /// Sent natively, about the job as its file holds it now (the `alert`
    /// step's `jobId` lookup); the host logs one that did not go.
    fn send_alerts(&mut self, alerts: &[Alert], _tag: &str) -> bool {
        send_about(&mut *self.h, &self.id, &self.seq, &sendable(alerts))
    }
}
