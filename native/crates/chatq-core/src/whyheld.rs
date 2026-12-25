//! Why a queued job waits, and the words that say it: a job's `deferWhy` word
//! and the watcher's own passes. No wait goes unsaid: [WhyHeld::words] is one
//! match with no `_` arm, so a new reason does not compile without its words.

use crate::json::{self, ieq};
use crate::provider::{HeldWhy, held_by};
use crate::reserve::Hold;
use crate::spare::Spare;
use crate::time::{Flavour, Instant, Zone, date_of_in};
use chrono::TimeDelta;
use serde_json::Value;
use std::mem::{Discriminant, discriminant};

/// What a waiting job waits for. Two are the same reason whatever time or
/// figure they hold: a time that moves is no new reason.
#[derive(Clone, Debug)]
pub enum WhyHeld {
    // the `deferWhy` words
    /// a background command of its chat, and since when, as shown
    Background(Option<String>),
    InUse,
    Turn,
    Busy,
    VsCode,
    /// a chat held open elsewhere
    Held(&'static HeldWhy),
    /// a word this version does not know, as the file holds it
    Unknown(String),
    // the watcher's own passes
    /// the `seq` of the run going in its chat
    SameChat(String),
    /// a run going found its lane limited or overloaded
    LaneStopped,
    Limit,
    Outage,
    /// the usage reserve's words
    Reserve(String),
    Spare,
    /// its own `-At`/`-In`
    At,
    Retry,
    /// its job file could not be written
    Unwritten,
    /// its id does not find one job
    Lost,
    NoSlot,
    /// the watcher is stopping or handing over
    Leaving,
}

impl WhyHeld {
    /// A `deferWhy` word, case-blind; none yet reads as busy, as a deferral
    /// takes it. `since` is a background command's start, as shown.
    pub fn of_word(word: &str, since: Option<String>) -> WhyHeld {
        if word.is_empty() || ieq(word, "busy") {
            WhyHeld::Busy
        } else if ieq(word, "background") {
            WhyHeld::Background(since)
        } else if ieq(word, "in-use") {
            WhyHeld::InUse
        } else if ieq(word, "turn") {
            WhyHeld::Turn
        } else if ieq(word, "vscode") {
            WhyHeld::VsCode
        } else if let Some(h) = held_by(word) {
            WhyHeld::Held(h)
        } else {
            WhyHeld::Unknown(word.to_string())
        }
    }

    /// [WhyHeld::of_word] of a job's `deferWhy` and `deferSince`.
    pub fn of_defer(job: &Value, now: Instant, fl: Flavour, zone: Zone) -> WhyHeld {
        let text = |name| json::to_ps_string(json::get(Some(job), name));
        let since = date_of_in(json::get(Some(job), "deferSince"), fl, zone)
            .map(|s| crate::board::overlay_when(s, now, zone));
        WhyHeld::of_word(&text("deferWhy"), since)
    }

    /// Why a job [crate::gates::due_time] holds until `due` waits: what that
    /// time is, its deferral's word first. The arguments are `due_time`'s,
    /// with the reserve's and the spare-quota wait apart.
    #[allow(clippy::too_many_arguments)]
    pub fn of_due(
        due: Instant,
        blocked_until: Option<Instant>,
        outage_next: Option<Instant>,
        reserve: Option<&Hold>,
        spare: Option<&Spare>,
        job: &Value,
        now: Instant,
        fl: Flavour,
        zone: Zone,
    ) -> WhyHeld {
        let is = |name| date_of_in(json::get(Some(job), name), fl, zone) == Some(due);
        let after = TimeDelta::seconds(crate::gates::AFTER_RESET_SECONDS);
        if is("deferUntil") {
            WhyHeld::of_defer(job, now, fl, zone)
        } else if blocked_until.map(|u| u + after) == Some(due) {
            WhyHeld::Limit
        } else if outage_next == Some(due) {
            WhyHeld::Outage
        } else if let Some(r) = reserve.filter(|r| r.until == due) {
            WhyHeld::Reserve(r.why.clone())
        } else if spare.is_some_and(|s| s.until == due) {
            WhyHeld::Spare
        } else if is("retryAt") {
            WhyHeld::Retry
        } else {
            WhyHeld::At
        }
    }

    /// The reason in words; the deferral's are [Format-ChatqDeferWhy](src/alerts.ps1)'s.
    pub fn words(&self) -> String {
        match self {
            WhyHeld::Background(since) => match since {
                Some(s) => format!("waits for a background command (since {s})"),
                None => "waits for a background command".to_string(),
            },
            WhyHeld::InUse => "waits for you to leave its tab".to_string(),
            WhyHeld::Turn => "waits for its chat's turn to end".to_string(),
            WhyHeld::Busy => "waits for its chat, which is busy".to_string(),
            WhyHeld::VsCode => "waits while its chat is open in VS Code".to_string(),
            WhyHeld::Held(h) => h.said.to_string(),
            WhyHeld::Unknown(w) => format!("waits for a reason this version does not know: {w}"),
            WhyHeld::SameChat(seq) => format!("waits for #{seq}, which is running in this chat"),
            WhyHeld::LaneStopped => {
                "waits for the limit or overload a run going has found".to_string()
            }
            WhyHeld::Limit => "waits for its limit to reset".to_string(),
            WhyHeld::Outage => "waits for an overload to pass".to_string(),
            WhyHeld::Reserve(why) => format!("waits while chatq {why}"),
            WhyHeld::Spare => "waits for spare quota".to_string(),
            WhyHeld::At => "waits for the time it was set for".to_string(),
            WhyHeld::Retry => "waits to try again".to_string(),
            WhyHeld::Unwritten => "waits because its job file could not be written".to_string(),
            WhyHeld::Lost => "waits because its id does not find one job".to_string(),
            WhyHeld::NoSlot => "waits for a free run slot".to_string(),
            WhyHeld::Leaving => "waits for the watcher to stop or hand over".to_string(),
        }
    }

    /// The words the lists show: none for busy and auto-continue's hold, whose
    /// next look's time, or a word of the list's own, says it.
    pub fn shown(&self) -> Option<String> {
        (!matches!(self, WhyHeld::Busy | WhyHeld::VsCode)).then(|| self.words())
    }

    /// watcher.log's `#<seq> waits: <words>`.
    pub fn line(&self, seq: &str) -> String {
        let words = self.words();
        let what = words.strip_prefix("waits ").unwrap_or(&words);
        format!("#{seq} waits: {what}")
    }

    /// What makes it this reason and no other.
    fn identity(&self) -> (Discriminant<WhyHeld>, &str) {
        let which = match self {
            WhyHeld::Unknown(s) | WhyHeld::SameChat(s) => s,
            WhyHeld::Held(h) => h.why,
            _ => "",
        };
        (discriminant(self), which)
    }
}

impl PartialEq for WhyHeld {
    fn eq(&self, other: &WhyHeld) -> bool {
        self.identity() == other.identity()
    }
}

#[cfg(test)]
mod tests {
    use super::WhyHeld;

    #[test]
    fn an_unknown_word_is_shown_and_busy_and_vscode_are_not() {
        let w = WhyHeld::of_word("Frozen", None);
        let said = "waits for a reason this version does not know: Frozen";
        assert_eq!(w.shown().as_deref(), Some(said));
        assert_eq!(w.line("3"), format!("#3 waits: {}", &said[6..]));
        for word in ["", "busy", "VSCode"] {
            assert_eq!(WhyHeld::of_word(word, None).shown(), None, "{word}");
        }
    }

    #[test]
    fn a_time_that_moved_is_no_new_reason() {
        let since = |s: &str| WhyHeld::Background(Some(s.into()));
        assert_eq!(since("09:00"), since("09:01"));
        assert_ne!(WhyHeld::SameChat("2".into()), WhyHeld::SameChat("4".into()));
        assert_ne!(WhyHeld::Limit, WhyHeld::Outage);
    }
}
