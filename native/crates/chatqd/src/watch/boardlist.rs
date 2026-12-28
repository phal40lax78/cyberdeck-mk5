//! The compose acts that are about the board's own lists: `board`,
//! [Get-ChatqPhoneBoardAnswer](src/phone-board.ps1) out of the running
//! overlay's snapshot ([phoneboard::build]). The plan and the run of each are
//! here, the [Plan](super::boardact::Plan) arms in [super::boardact].

use super::Ctx;
use super::boardact::{Composed, Done, Plan};
use super::looping::{holds_of, lanes_of, parallel_in_force};
use super::probe;
use super::reply::Poller;
use super::replyact::Phone;
use super::runio::machine_name;
use super::spawn::home;
use chatq_core::askhook::gates;
use chatq_core::askhook::leftovers::{self, alive_by_process};
use chatq_core::config::read_config;
use chatq_core::jobs::get_jobs;
use chatq_core::json::{get, to_ps_string};
use chatq_core::live::procs;
use chatq_core::live::types::Proc;
use chatq_core::phoneboard::{self, Board, Build, Header, Mark};
use chatq_core::random::random_name;
use chatq_core::replyconfig::{self, ReplyConfig};
use chatq_core::replystate::{self, Error as StateError};
use chatq_core::state::WatchState;
use chatq_core::time::{Instant, Zone};
use chatq_send::SystemEnv;
use chrono::{TimeDelta, Utc};
use serde_json::Value;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::path::Path;

/// A board built and not yet sent, with what of the reply config its answer
/// takes.
pub struct Listing {
    board: Board,
    new_mode: String,
    compose: bool,
    down_per_day: i32,
    hours: Option<f64>,
}

impl Poller {
    /// `board`, built before the save. None with no fresh snapshot (the scan
    /// is the step's), a failed lane scan, or something in the files only
    /// PowerShell reads as it does.
    pub(super) fn plan_board(&mut self, ctx: &Ctx, now: Instant) -> Option<Plan> {
        let (_, _, env) = self.planning(ctx)?;
        let (fl, zone) = (ctx.fl, Zone::Local);
        let decline = |why: String| ctx.dlog(&format!("board: not built here: {why}"));
        let snap = phoneboard::fresh_overlay(&ctx.p, now, fl)
            .map_err(decline)
            .ok()??;
        let jobs = get_jobs(&ctx.p.queue_dir(), fl, zone);
        let blocks = lanes_of(ctx, &jobs, now)?;
        let (reserve, spare) = holds_of(&ctx.p, &jobs, now, fl);
        let rc: ReplyConfig =
            replyconfig::read_in(&read_config(&ctx.p.config(), fl), now, fl, zone);
        let ask_dir = ctx.p.ask_dir();
        let table = OnceCell::new();
        let alive = |r: &Value| {
            gates::alive_by_lock(r, &ask_dir).unwrap_or_else(|| {
                let table = table.get_or_init(|| {
                    let all = procs::table().unwrap_or_default();
                    all.into_iter()
                        .map(|p| (p.pid, p))
                        .collect::<HashMap<u32, Proc>>()
                });
                alive_by_process(r, table, fl, zone)
            })
        };
        let user_home = home(ctx);
        let board = phoneboard::build(Build {
            paths: &ctx.p,
            snap,
            jobs: &jobs,
            blocks: &blocks,
            reserve: &reserve,
            spare: &spare,
            slots: parallel_in_force(ctx).0,
            claude_home: &env.claude_home,
            user_home: Path::new(&user_home),
            links: rc.links,
            alive: &alive,
            now,
            fl,
            zone,
            culture: &ctx.culture,
        })
        .map_err(decline)
        .ok()?;
        Some(Plan::Board(Box::new(Listing {
            board,
            new_mode: rc.new_mode,
            compose: rc.compose,
            down_per_day: rc.down_per_day,
            hours: rc.hours,
        })))
    }
}

impl Poller {
    /// `seen` and `unseen`, judged now; None where PowerShell would throw.
    pub(super) fn plan_mark(
        &mut self,
        ctx: &Ctx,
        act: &str,
        payload: &Value,
        now: Instant,
    ) -> Option<Plan> {
        let (st, _, _) = self.planning(ctx)?;
        let h = to_ps_string(get(Some(payload), "h"));
        let pick = st.compose_pick(act, &h, now)?;
        let mark = phoneboard::mark(&ctx.p, act, &pick, now, ctx.fl).ok()?;
        Some(Plan::Mark(Box::new(mark)))
    }
}

impl Phone<'_, '_> {
    /// The verb for the overlay, and the words; only a refusal is pushed.
    pub(super) fn board_mark(&mut self, mark: &Mark) -> Result<Done, String> {
        if let Some(verb) = &mark.verb {
            phoneboard::overlay_command(&self.live.ctx.p, verb, Utc::now())
                .map_err(|e| format!("overlay-cmd: {e}"))?;
        }
        Ok(Done {
            ok: mark.ok,
            say: mark.say.clone(),
            push: None,
            job: None,
        })
    }

    /// The board down under the request's cid: one kept under 10 s ago again,
    /// with no new handles, else the one just built, its handles saved first.
    /// No "-> " line and no ack: the board is the answer.
    pub(super) fn board_list(
        &mut self,
        w: &mut WatchState,
        c: &Composed,
        l: &Listing,
    ) -> Result<(), String> {
        let now = Utc::now();
        let kept = self
            .live
            .board_cache
            .as_ref()
            .filter(|(at, _)| now - *at < TimeDelta::seconds(10));
        let (at, mut body) = match kept {
            Some((at, body)) => (*at, body.clone()),
            None => match self.board_handles(l, now) {
                Ok(body) => (now, body),
                Err(e) => {
                    self.log(&format!("board not built: {e}"));
                    let done = Done {
                        ok: false,
                        say: "the PC could not build its board".into(),
                        push: None,
                        job: None,
                    };
                    return self.compose_done(w, &c.cid, &c.act, c.budget, done);
                }
            },
        };
        let ctx = self.live.ctx;
        let state = replystate::read(&ctx.p.replies(), ctx.fl, Zone::Local).ok();
        let host = machine_name();
        let tag = self.job.as_deref();
        let spent = self.live.sending(tag, None, |sender, carry| {
            sender.compose_body(carry, &c.cid, &mut body, |cfg, body| {
                let head = Header {
                    paths: &ctx.p,
                    cfg,
                    cid: &c.cid,
                    host: &host,
                    new_mode: &l.new_mode,
                    compose: l.compose,
                    down_per_day: l.down_per_day,
                    state: state.as_ref(),
                    now: Utc::now(),
                    fl: ctx.fl,
                    zone: Zone::Local,
                };
                phoneboard::complete_header(body, &head);
            })
        })?;
        // the cut is kept with it, as PowerShell's cached body keeps its own
        self.live.board_cache = Some((at, body));
        if let Some(line) = spent {
            self.log(&line);
        }
        Ok(())
    }

    /// The tidy of `data/ask/` once a minute, the handles registered
    /// ([Register-ChatqPicks](src/phone-board.ps1)) and put into the body.
    fn board_handles(&mut self, l: &Listing, now: Instant) -> Result<Value, StateError> {
        let ctx = self.live.ctx;
        let (fl, zone) = (ctx.fl, Zone::Local);
        let tidy = self
            .live
            .ask_tidied_at
            .is_none_or(|at| now - at > TimeDelta::seconds(60));
        if tidy {
            self.live.ask_tidied_at = Some(now);
            leftovers::sweep(&ctx.p.ask_dir(), now, fl, zone);
        }
        let hours = l.hours.filter(|h| *h != 0.0).unwrap_or(12.0);
        let claude_home = probe::claude_home(ctx);
        let mut items = l.board.items.clone();
        for (_, pick) in &mut items {
            replystate::pick_len(pick, &claude_home, fl);
        }
        let env = SystemEnv::new(&ctx.p, fl);
        let mut name = || {
            let mut bytes = [0u8; 6];
            chatq_send::Env::random(&env, &mut bytes);
            random_name(&bytes)
        };
        let map = replystate::use_state(&ctx.p, hours, now, fl, zone, |s| {
            s.register_picks(&items, now, hours, &mut name)
        })?;
        let mut body = l.board.body.clone();
        phoneboard::set_handles(&mut body, &map);
        Ok(body)
    }
}
