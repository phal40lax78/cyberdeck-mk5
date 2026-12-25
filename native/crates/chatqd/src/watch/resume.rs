//! The restart path of the post-run journal: what a chatqd that died inside
//! a post-run left in `data/native/run-<id>.post.json` is finished or dropped here, before the
//! start's [repair](super::repair), by [chatq_core::journal::restart] over a
//! [RunWorld] made from each journal's `world`.

use super::Ctx;
use super::looping::{Host, pick_failed};
use super::runio::RunWorld;
use chatq_core::journal::{self, Disk, Ended, Env, Journal, Restart};
use chatq_core::runpost::PostIo;
use chatq_core::state::WatchState;
use serde_json::Value;

/// What [journal::restart] asks of chatqd: the job as its file holds it, and
/// the post-run's Io over what the run's end left.
struct Resumer<'a> {
    h: &'a mut dyn Host,
    ctx: &'a Ctx,
}

impl Restart for Resumer<'_> {
    fn job(&mut self, id: &str) -> Option<Value> {
        self.h.job(id)
    }

    fn post_io<'a>(&'a mut self, j: &Journal) -> Box<dyn PostIo + 'a> {
        let io = RunWorld::new(&mut *self.h, self.ctx);
        Box::new(io.resumed(j))
    }
}

/// Resumes every post-run journal there is, over `files`. Each walk's chatqd.log
/// lines are written; one that threw (`Ended::Caught`) goes to the catch path
/// of 4.5, as a run's own does; W is saved and the board written once, if any
/// journal was there.
// Deferred: DEFERRED.md "What a dead chatqd leaves of a run"
pub fn resume(h: &mut dyn Host, ctx: &Ctx, w: &mut WatchState, files: &dyn journal::Files) {
    let env = Env {
        paths: &ctx.p,
        version: crate::VERSION,
        pid: std::process::id(),
        files,
        die_at: ctx.seams.die_at.as_deref(),
    };
    let resumed = {
        let mut host = Resumer { h: &mut *h, ctx };
        journal::restart(&env, w, &mut host)
    };
    if resumed.is_empty() {
        return;
    }
    for r in resumed {
        for line in &r.out.lines {
            h.dlog(line);
        }
        if let Ended::Caught(post) = r.out.ended {
            let why = post.caught.clone().unwrap_or_default();
            pick_failed(h, w, &r.id, &r.seq, &why, &post.alerts);
        }
    }
    h.save_state(w);
    h.board();
}

/// [resume] over the real files.
pub fn resume_disk(h: &mut dyn Host, ctx: &Ctx, w: &mut WatchState) {
    resume(h, ctx, w, &Disk);
}
