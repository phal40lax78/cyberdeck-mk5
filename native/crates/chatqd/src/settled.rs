//! The phone told that what an alert asked is over (`settled`,
//! native/SPEC.md 5.5.9): the alert's page over the down topic, and the
//! browser's own notification by Web Push. The permission hook, the question
//! hook and the watcher each end requests of their own and say so here.

use crate::seams::Seams;
use crate::send::ChatqdTransport;
use chatq_core::config::read_config;
use chatq_core::culture::Culture;
use chatq_core::paths::Paths;
use chatq_core::replyconfig;
use chatq_core::time::{Flavour, Zone};
use chatq_send::{Env, SystemEnv, down, push};
use chrono::Utc;
use serde_json::Value;

pub struct Tell<'a> {
    pub paths: &'a Paths,
    pub fl: Flavour,
    pub zone: Zone,
    pub seams: &'a Seams,
    pub log: &'a dyn Fn(&str),
}

impl Tell<'_> {
    /// The page of the alert `aid`, under the key of `cfg`. A failure is
    /// logged alone.
    pub fn page(&self, cfg: &Value, aid: &str, state: &str) {
        let now = Utc::now();
        let mut rc = replyconfig::read_in(cfg, now, self.fl, self.zone);
        if rc.server_default
            && let Some(s) = self.seams.ntfy_base.clone()
        {
            rc.server = s;
        }
        let env = SystemEnv::new(self.paths, self.fl);
        let transport = ChatqdTransport::new(self.seams.alert_capture.clone());
        let culture = Culture::invariant();
        let random = |b: &mut [u8]| env.random(b);
        let cx = down::Ctx {
            paths: self.paths,
            rc: &rc,
            transport: &transport,
            now,
            fl: self.fl,
            zone: self.zone,
            culture: &culture,
            random: &random,
            log: self.log,
            ask: &|_| None,
        };
        let sent = down::send_settled(&cx, aid, state);
        if !sent.ok {
            (self.log)(&format!(
                "the page was not told: {}",
                sent.error.unwrap_or_default()
            ));
        }
    }

    /// The browser's notification under `tag` says `text` instead, for an
    /// alert that went by Web Push. The config is read as it is now, so a
    /// phone dropped since the alert is not pushed to.
    pub fn browser(&self, tag: &str, text: &str) {
        let env = SystemEnv::new(self.paths, self.fl);
        let transport = ChatqdTransport::new(self.seams.alert_capture.clone());
        let random = |b: &mut [u8]| env.random(b);
        let sleep = |d| env.sleep(d);
        let cx = push::Cx {
            paths: self.paths,
            fl: self.fl,
            transport: &transport,
            now: Utc::now(),
            random: &random,
            sleep: &sleep,
            log: self.log,
        };
        let cfg = read_config(&self.paths.config(), self.fl);
        if let Some(e) = push::send_settled(&cx, &cfg, tag, text) {
            (self.log)(&format!("the notification was not replaced: {e}"));
        }
    }
}
