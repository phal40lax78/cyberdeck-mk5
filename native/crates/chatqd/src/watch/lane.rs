//! The lane gate's I/O: the [LaneIo] that runs the native probe, reads the
//! block files and the auto marker, reads the status page and writes
//! watcher.log. [chatq_core::lane]
//! decides; this touches the world.

use super::Ctx;
use super::probe::{LiveProbe, Memo};
use super::spawn::home;
use chatq_core::blockscan::{self, Env};
use chatq_core::culture::Culture;
use chatq_core::gates;
use chatq_core::json::{self, to_ps_string};
use chatq_core::lane::{LaneIo, Page, STATUS_TIMEOUT, STATUS_URL, parse_status};
use chatq_core::probe::Probe;
use chatq_core::reserve;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::Utc;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::Instant as Clock;

/// One confirm's world: the host's context and the probe's memory, which
/// outlives it.
pub struct LiveLane<'a> {
    ctx: &'a Ctx,
    memo: &'a mut Memo,
}

impl<'a> LiveLane<'a> {
    pub fn new(ctx: &'a Ctx, memo: &'a mut Memo) -> LiveLane<'a> {
        LiveLane { ctx, memo }
    }

    /// Get-ChatqClaudeStatus's `$script:ChatqStatusUrl`: the seam's, else the
    /// page's.
    fn url(&self) -> String {
        match &self.ctx.seams.status_url {
            Some(u) => u.clone(),
            None => STATUS_URL.to_string(),
        }
    }
}

/// `-notmatch '^https?://'`, case-blind.
fn is_url(s: &str) -> bool {
    let low = s.get(..8).map(str::to_ascii_lowercase).unwrap_or_default();
    low.starts_with("http://") || low.starts_with("https://")
}

impl LaneIo for LiveLane<'_> {
    fn now(&mut self) -> Instant {
        Utc::now()
    }

    fn culture(&self) -> &Culture {
        &self.ctx.culture
    }

    fn zone(&self) -> Zone {
        Zone::Local
    }

    fn flavour(&self) -> Flavour {
        self.ctx.fl
    }

    fn probe(&mut self, job: &Value) -> Result<Probe, String> {
        let lane = gates::lane(job);
        let label = if lane.is_empty() {
            "(no provider)"
        } else {
            &lane
        };
        LiveProbe::new(self.ctx, self.memo, label).probe(job)
    }

    /// Deferred: DEFERRED.md "The Antigravity block reads the overlay's figure"
    fn block(&mut self, job: &Value) -> Result<Option<Instant>, String> {
        let provider = to_ps_string(json::get(Some(job), "provider"));
        let dir = to_ps_string(json::get(Some(job), "home"));
        let user_home = home(self.ctx);
        let env = Env {
            fl: self.ctx.fl,
            zone: Zone::Local,
            user_home: Path::new(&user_home),
        };
        // a probe never gets here for agy, which it allows unasked
        let usage = || reserve::overlay_usage(&self.ctx.p, self.ctx.fl);
        let block = blockscan::block_of(&provider, &dir, Utc::now(), &env, usage)?;
        Ok(block.map(|b| b.until))
    }

    /// Get-ChatqClaudeStatus: a file the seam names, else the page through
    /// the system's proxy. Each fetch is one chatqd.log line, a failed one
    /// too.
    fn status(&mut self) -> Page {
        let url = self.url();
        if !is_url(&url) && Path::new(&url).exists() {
            return match fs::read(&url) {
                Ok(bytes) => parse_status(&bytes, self.ctx.fl),
                Err(_) => Page::NoAnswer,
            };
        }
        let start = Clock::now();
        let fetched = (self.ctx.seams.status_get())(&url, STATUS_TIMEOUT);
        let ms = start.elapsed().as_millis();
        match fetched {
            Ok(body) => {
                let page = parse_status(body.as_bytes(), self.ctx.fl);
                let line = match &page {
                    Page::Status(s) => format!("status page: {s} after {ms} ms"),
                    _ => format!("status page: no answer (no Claude component) after {ms} ms"),
                };
                self.ctx.dlog(&line);
                page
            }
            Err(fail) => {
                let text = fail.text();
                self.ctx
                    .dlog(&format!("status page: no answer ({text}) after {ms} ms"));
                Page::NoAnswer
            }
        }
    }

    fn log(&mut self, line: &str) {
        self.ctx.wlog(line);
    }
}
