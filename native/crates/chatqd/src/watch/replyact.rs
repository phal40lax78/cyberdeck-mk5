//! What a phone reply chatqd saved comes to ([reply::Reply]), through a
//! [Live]: [Invoke-ChatqReply](src/phone.ps1)'s ping, skip, stop and wake,
//! [Invoke-ChatqPermitReply](src/permit.ps1) and
//! [Invoke-ChatqAskReply](src/ask.ps1), and the push that says how it went.
//! The words and the checks are [chatq_core::replyacts]'s. The other acts
//! are a `reply` step's.

use super::looping::Live;
use super::probe;
use super::reply::{Effects, Reply, Taken};
use super::step::{self, Outcome};
use chatq_core::askhook::leftovers::alive_by_process;
use chatq_core::askhook::{gates, request};
use chatq_core::askpending;
use chatq_core::autoscan::scan::auto_when;
use chatq_core::fsx::{read_json, save_text, write_ascii_line};
use chatq_core::jobedit;
use chatq_core::jobs::{self, Written, state_in};
use chatq_core::live::procs;
use chatq_core::live::transcript::{find_transcript_in, slug_in};
use chatq_core::live::types::Proc;
use chatq_core::log::write_reply_log;
use chatq_core::permit::Where;
use chatq_core::replyacts::{self as acts, Act, AskSaid, Wake};
use chatq_core::replystate::{self, AlertEntry, Error as StateError};
use chatq_core::state::WatchState;
use chatq_core::time::{Instant, Zone, stamp_utc};
use chatq_send::Alert;
use chatq_send::answer::ts_double;
use chatq_send::reply::job_mark;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::{fmt, io};

/// The effects of one poll.
pub(super) struct Phone<'h, 'c> {
    pub live: &'h mut Live<'c>,
    /// the loop's pass, which a step's record names
    pub pass: u32,
    /// the poll's `-Quick`
    pub quick: bool,
    /// `"#<seq>"` of the run the poll happens inside
    pub job: Option<String>,
}

impl Effects for Phone<'_, '_> {
    fn step(&mut self, op: &str, w: &WatchState, args: Value) -> Outcome {
        // one Send now throttle for both: the step is told chatqd's last
        // wake, and says its own back
        let mut args = args;
        wake_to_step(self.live.wake_asked, &mut args);
        let out = step::run(self.live.ctx, self.pass, op, self.job.as_deref(), w, args);
        wake_from_step(&out, &mut self.live.wake_asked);
        out
    }

    fn act(&mut self, w: &mut WatchState, reply: &Reply) -> Result<(), String> {
        match reply {
            // a refusal gets no new link
            Reply::Refused(say) => self.push(w, say, None, true),
            Reply::Act(t) => {
                let say = self.run(w, t)?;
                self.log(&format!("-> {say}"));
                // the job as it is now, else the chat the alert was about
                let about = self.find(&t.entry).or_else(|| {
                    acts::about_live(false, &t.entry, false).then(|| acts::live_job(&t.entry))
                });
                self.push(w, &say, about, false);
            }
        }
        Ok(())
    }
}

/// The `reply` step's `wakeAt` arg, PowerShell's `$script:ChatqPhoneWakeAt`.
fn wake_to_step(last: Option<Instant>, args: &mut Value) {
    if let Some(at) = last {
        args["wakeAt"] = stamp_utc(at).into();
    }
}

/// The later of chatqd's last wake and the `wakeAt` a step answered with.
fn wake_from_step(out: &Outcome, last: &mut Option<Instant>) {
    if let Outcome::Ok(_, result) = out
        && let Some(at) = result.get("wakeAt").and_then(Value::as_str)
        && let Ok(at) = DateTime::parse_from_rfc3339(at)
    {
        *last = (*last).max(Some(at.with_timezone(&Utc)));
    }
}

/// Why a permit answer was not saved: the registry, or the answer file.
enum Unsaved {
    State(StateError),
    Answer(PathBuf, io::Error),
}

impl From<StateError> for Unsaved {
    fn from(e: StateError) -> Self {
        Unsaved::State(e)
    }
}

impl fmt::Display for Unsaved {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Unsaved::State(e) => e.fmt(f),
            Unsaved::Answer(path, e) => write!(f, "{}: {e}", path.display()),
        }
    }
}

impl Phone<'_, '_> {
    fn log(&self, line: &str) {
        let logs = self.live.ctx.p.log_dir();
        write_reply_log(&logs, line, Utc::now(), Zone::Local);
    }

    /// The `reply` alert: priority 1, loud.
    fn push(&mut self, w: &mut WatchState, say: &str, job: Option<Value>, no_reply: bool) {
        let alert = Alert {
            job,
            loud: true,
            quick: self.quick,
            no_reply,
            ..Alert::new("reply", say, 1)
        };
        self.live.alert(self.job.as_deref(), w, &alert);
    }

    /// [Find-ChatqJob](src/queue.ps1) `-Exact` of the alert's job.
    fn find(&self, entry: &AlertEntry) -> Option<Value> {
        let id = entry.job_id.as_deref().filter(|s| !s.is_empty())?;
        let ctx = self.live.ctx;
        let all = jobs::get_jobs(&ctx.p.queue_dir(), ctx.fl, Zone::Local);
        jobs::find_exact(&all, id).cloned()
    }

    /// One act: what the push says. Err is where PowerShell's would throw.
    fn run(&mut self, w: &mut WatchState, t: &Taken) -> Result<String, String> {
        let (fl, zone, now) = (self.live.ctx.fl, Zone::Local, Utc::now());
        let entry = &t.entry;
        match t.act {
            Act::Ping => {
                let ts = ts_double(chatq_core::json::get(Some(&t.payload), "ts"), fl);
                acts::ping_say(&Where::from_os().machine, ts, now)
                    .ok_or_else(|| "its time does not fit an [int] of seconds".to_string())
            }
            Act::Skip | Act::Stop => {
                if entry.live {
                    return Ok(acts::live_refused_say(&t.name));
                }
                let job = self.find(entry);
                if let Some(j) = &job {
                    let mark = job_mark(Some(j), fl, zone)?.unwrap_or_default();
                    if acts::job_moved(entry.mark.as_deref().unwrap_or(""), &mark) {
                        return Ok(acts::moved_say(j, &t.name));
                    }
                }
                let label = acts::job_label(job.as_ref(), entry);
                if t.act == Act::Skip {
                    self.skip(entry, job, &label, now)
                } else {
                    self.stop(job, &label, now)
                }
            }
            Act::Wake => Ok(self.wake(entry, now)),
            Act::Permit | Act::Refuse => Ok(self.permit(t, now)),
            Act::Answer => self.answer(w, t, now),
        }
    }

    fn skip(
        &self,
        entry: &AlertEntry,
        job: Option<Value>,
        label: &str,
        now: Instant,
    ) -> Result<String, String> {
        if let Err(say) = acts::skip_check(job.as_ref(), label) {
            return Ok(say);
        }
        let Some(job) = job else {
            return Ok(format!("{label} is gone - nothing to skip"));
        };
        let ctx = self.live.ctx;
        let when = auto_when(&ctx.p.auto_dir(), &job, ctx.fl);
        let id = chatq_core::json::to_ps_string(chatq_core::json::get(Some(&job), "id"));
        let written = jobs::finish_job(
            &ctx.p,
            &id,
            (&acts::SKIP_FROM, "skipped", acts::SKIP_WHY),
            acts::skip_result(),
            (ctx.fl, now, Some(Zone::Local)),
        )
        .map_err(|e| e.to_string())?;
        Ok(match written {
            Written::Saved(_) => acts::skip_done_say(&job, when),
            // it changed under us: what a fresh read shows
            Written::Left => {
                let fresh = self.find(entry);
                let label = acts::job_label(fresh.as_ref(), entry);
                acts::skip_check(fresh.as_ref(), &label)
                    .err()
                    .unwrap_or_else(|| {
                        let state = fresh
                            .as_ref()
                            .and_then(|j| j["state"].as_str())
                            .unwrap_or("gone");
                        format!("{label} is {state} - nothing to skip")
                    })
            }
        })
    }

    fn stop(&self, job: Option<Value>, label: &str, now: Instant) -> Result<String, String> {
        if let Err(say) = acts::stop_check(job.as_ref(), label) {
            return Ok(say);
        }
        let Some(job) = job else {
            return Ok(format!("{label} is gone - nothing to stop"));
        };
        let ctx = self.live.ctx;
        // chatqd is the watcher, so it is alive: the run is asked to stop
        let stopped = jobedit::stop_run(&ctx.p, &job, (ctx.fl, Zone::Local, now), true)
            .map_err(|e| e.to_string())?;
        Ok(acts::stop_done_say(&job, stopped))
    }

    /// [Invoke-ChatqReplyWake](src/phone-extras.ps1)
    fn wake(&mut self, entry: &AlertEntry, now: Instant) -> String {
        let ctx = self.live.ctx;
        let queued = || {
            jobs::get_jobs(&ctx.p.queue_dir(), ctx.fl, Zone::Local)
                .iter()
                .filter(|j| state_in(j, &["queued"]))
                .count()
        };
        match acts::wake(entry, self.live.wake_asked, now, queued) {
            Wake::Say(say) => say,
            Wake::Send(say) => {
                // [Send-ChatqWake](src/watcher.ps1): the loop's look sees it
                if let Err(e) = write_ascii_line(&ctx.p.wake(), "now") {
                    ctx.dlog(&format!("data/wake not written: {e}"));
                }
                self.live.wake_asked = Some(now);
                say
            }
        }
    }

    /// [Invoke-ChatqPermitReply](src/permit.ps1): the answer file is on disk
    /// before the entry says answered, both under replies.lock.
    fn permit(&self, t: &Taken, now: Instant) -> String {
        if let Some(say) = acts::permit_none(&t.entry, &t.payload) {
            return say;
        }
        let ctx = self.live.ctx;
        let zone = Zone::Local;
        let job = self.find(&t.entry);
        let ask = acts::PermitAsk {
            aid: &t.aid,
            entry: &t.entry,
            payload: &t.payload,
            raw: &t.raw,
            job: job.as_ref(),
            now,
            zone,
            culture: &ctx.culture,
            fl: ctx.fl,
        };
        let dir = ctx
            .p
            .permit_dir()
            .join(t.entry.job_id.as_deref().unwrap_or(""));
        let said = replystate::try_use_state(&ctx.p, 0.0, now, ctx.fl, zone, |st| {
            acts::permit_reply::<Unsaved>(
                st,
                &ask,
                |rid| read_json(&dir.join(format!("{rid}.req.json")), ctx.fl),
                |rid, file| {
                    let path = dir.join(format!("{rid}.ans.json"));
                    save_text(&path, &file.to_string()).map_err(|e| Unsaved::Answer(path, e))
                },
            )
        });
        match said {
            Ok(said) => {
                if let Some(line) = &said.log {
                    self.log(line);
                }
                said.say
            }
            Err(e) => {
                self.log(&format!("permit: the answer could not be saved - {e}"));
                acts::PERMIT_UNSAVED.to_string()
            }
        }
    }

    /// [Get-ChatqAskTranscript](src/ask.ps1): the alert's own transcript,
    /// else where Claude Code keeps the chat's.
    fn transcript(&self, entry: &AlertEntry) -> Option<PathBuf> {
        let own = entry.path.as_deref().filter(|s| !s.is_empty());
        if let Some(p) = own.map(PathBuf::from).filter(|p| p.is_file()) {
            return Some(p);
        }
        let sid = entry.session_id.as_deref().filter(|s| !s.is_empty())?;
        let cwd = entry.cwd.as_deref().filter(|s| !s.is_empty())?;
        let ctx = self.live.ctx;
        let home = entry
            .home
            .as_ref()
            .and_then(Option::as_deref)
            .filter(|s| !s.is_empty())
            .map_or_else(|| probe::claude_home(ctx), PathBuf::from);
        let direct = home
            .join("projects")
            .join(slug_in(cwd, ctx.fl))
            .join(format!("{sid}.jsonl"));
        if direct.exists() {
            return Some(direct);
        }
        find_transcript_in(&home, cwd, sid, ctx.fl)
    }

    /// [Invoke-ChatqAskReply](src/ask.ps1) of an answer to an alert.
    fn answer(&mut self, w: &mut WatchState, t: &Taken, now: Instant) -> Result<String, String> {
        let ctx = self.live.ctx;
        let (fl, zone) = (ctx.fl, Zone::Local);
        let tp = self.transcript(&t.entry);
        let dir = ctx.p.ask_dir();
        let rid = chatq_core::json::to_ps_string(chatq_core::json::get(Some(&t.payload), "rid"));
        let req_path = dir.join(format!("{rid}.req.json"));
        let req = acts::ask_rid_ok(&rid)
            .then(|| read_json(&req_path, fl))
            .flatten();
        let config = read_json(&ctx.p.config(), fl).unwrap_or_else(|| json!({}));
        let session = t.entry.session_id.as_deref().unwrap_or("");
        let title = t.entry.title.as_deref().unwrap_or("");
        let ask = acts::AskAsk {
            config: &config,
            payload: &t.payload,
            session_id: session,
            title,
            req: req.as_ref(),
            now,
            zone,
            culture: &ctx.culture,
            fl,
        };
        // [Test-ChatqAskHookAlive](src/ask.ps1)
        let alive = |r: &Value| {
            gates::alive_by_lock(r, &dir).unwrap_or_else(|| {
                let table: HashMap<u32, Proc> = procs::table()
                    .unwrap_or_default()
                    .into_iter()
                    .map(|p| (p.pid, p))
                    .collect();
                alive_by_process(r, &table, fl, zone)
            })
        };
        let pending = || {
            let tp = tp.as_deref();
            tp.and_then(|p| askpending::pending_ask(p, fl, zone))
        };
        Ok(match acts::ask_reply(&ask, alive, pending) {
            AskSaid::No { say, log, gone } => {
                if let Some(line) = &log {
                    self.log(line);
                }
                if gone
                    && let Some(o) = read_json(&req_path, fl)
                    && let Some(moved) =
                        request::set_state(&o, "gone", &[], &stamp_utc(now), Some("open"))
                {
                    let _ = save_text(&req_path, &request::text(&moved));
                }
                say
            }
            AskSaid::Send {
                rid,
                tool_use_id,
                answers,
                say,
                log,
            } => {
                let file = acts::ask_answer_file(&rid, "alert", &t.raw, now);
                save_text(&dir.join(format!("{rid}.ans.json")), &file.to_string())
                    .map_err(|e| e.to_string())?;
                let answers: Vec<Value> = answers
                    .iter()
                    .map(|(k, v)| json!({"k": k, "v": v}))
                    .collect();
                w.add_ask_sent(
                    &rid,
                    json!({
                        "Rid": rid,
                        "At": stamp_utc(now),
                        "ToolUseId": tool_use_id,
                        "Answers": answers,
                        "Transcript": tp.as_deref().map(|p| p.to_string_lossy()),
                        "SessionId": session,
                        "Title": title,
                    }),
                );
                self.log(&log);
                say
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_is_told_the_last_wake_and_says_its_own_back() {
        let at = |s: &str| DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc);
        let (first, second) = (at("2026-10-18T10:00:00Z"), at("2026-10-18T10:01:00Z"));
        let mut args = json!({});
        wake_to_step(None, &mut args);
        assert_eq!(args, json!({}));
        wake_to_step(Some(first), &mut args);
        assert_eq!(args["wakeAt"], stamp_utc(first));

        let ok = |result: Value| {
            let Value::Object(m) = result else {
                panic!("{result}")
            };
            Outcome::Ok(Box::default(), m)
        };
        let mut last = None;
        wake_from_step(&ok(json!({"acted": 1})), &mut last);
        assert_eq!(last, None);
        wake_from_step(&ok(json!({"wakeAt": stamp_utc(second)})), &mut last);
        assert_eq!(last, Some(second));
        // an older one does not turn the throttle back
        wake_from_step(&ok(json!({"wakeAt": stamp_utc(first)})), &mut last);
        wake_from_step(&Outcome::NoAnswer(5), &mut last);
        assert_eq!(last, Some(second));
    }
}
