//! The Rust host's cut-off look and the reset ask (SPEC 3.10 "The look"):
//! [Invoke-ChatOverlayCycle](src/overlay-data.ps1)'s look run by the pass
//! ([crate::cycle]) on the cycle's own cadence ([Cadence],
//! [Test-ChatOverlayLookDue](src/overlay-data.ps1)), its scan on a thread of
//! its own ([super::lookscan]) whose result lands before the next pass. What
//! stays here is what the PowerShell host keeps in its context around the
//! look: the ask's timer ([AskTimer],
//! [Update-ChatOverlayAskTimer](src/overlay-data.ps1)), the keys whose phone
//! alert waits for you to be away ([AskPhone]), the ask the pass last made
//! (for a bare `ask-go`, and the answer step's `args.ask`), the news held
//! while a close by hand is on its way, and whether an answer is out.

use super::lookscan::Scanner;
use crate::ask::Ask;
use crate::types::{CiSet, CutOff};
use chatq_core::json::{get, ieq, to_ps_string, truthy};
use serde_json::{Map, Value};
use std::time::{Duration, Instant};

/// The look a minute after the last, as the cycle's.
pub const EVERY_MS: i64 = 60_000;
/// A window still waiting on VS Code's log: looked at again this soon
/// (`$Ctx.CutAgain`).
pub const AGAIN_MS: i64 = 2_000;
/// The reset ask's phone alert tried at most once in this long.
pub const PHONE_EVERY: Duration = Duration::from_secs(60);
/// A scan that took longer than this is said in the log, quiet.
pub const SLOW_SCAN_MS: u128 = 250;

/// What the cadence says at a pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// nothing the look serves is on: what it found is dropped
    Off,
    Wait,
    Look,
}

/// [Test-ChatOverlayLookDue](src/overlay-data.ps1)'s state: `CutSig`,
/// `CutAt` (None for MinValue) and `CutAgain`, ms on one clock the caller
/// keeps to: the host's pass counts by [crate::types::Pass::mono_ms], the
/// shadow's, pinned to PowerShell's `Get-Date`, by the wall's.
#[derive(Clone, Debug, Default)]
pub struct Cadence {
    sig: Option<String>,
    at: Option<i64>,
    again: Option<i64>,
}

impl Cadence {
    /// One pass: `sig` the live chats' states and the queue's sig, `on`
    /// anything the look serves on, `hold` a pass that takes no look.
    pub fn step(&mut self, sig: &str, on: bool, hold: bool, now_ms: i64) -> Due {
        // -ne: case-blind
        if !self
            .sig
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case(sig))
        {
            self.sig = Some(sig.to_string());
            self.at = None;
        }
        if !on {
            return Due::Off;
        }
        let minute = self.at.is_none_or(|a| now_ms - a >= EVERY_MS);
        let again = self.again.is_some_and(|a| now_ms >= a);
        if (minute || again) && !hold {
            self.at = Some(now_ms);
            self.again = None;
            return Due::Look;
        }
        Due::Wait
    }

    /// The look due at the next pass (`CutAt = MinValue`): an answer, the
    /// switch set.
    pub fn now(&mut self) {
        self.at = None;
    }

    /// A look due at `at` before its minute (`CutAgain`).
    pub fn again(&mut self, at: i64) {
        self.again = Some(at);
    }
}

/// `CutSig`: each live chat's `<sid>=<status>`, sorted, `,`-joined, then
/// `|` and the queue's sig. Only ever held against its own last value.
pub fn cut_sig<'a>(live: impl Iterator<Item = (&'a str, &'a str)>, jobs_sig: &str) -> String {
    let mut parts: Vec<String> = live.map(|(s, st)| format!("{s}={st}")).collect();
    parts.sort_by_key(|p| p.to_lowercase());
    format!("{}|{jobs_sig}", parts.join(","))
}

/// [Update-ChatOverlayAskTimer](src/overlay-data.ps1): config
/// overlay.askAutoSeconds, the ask continued by itself that long after
/// this host first had it as it is now (its keys, joined, compared with
/// their case). None with no ask, no seconds, or a restart's chat in it.
#[derive(Clone, Debug, Default)]
pub struct AskTimer {
    due: Option<(String, i64)>,
}

impl AskTimer {
    /// The deadline, epoch ms, for the ask's `keys` and `restart` count.
    pub fn step(&mut self, ask: Option<(&[String], i64)>, secs: i64, now_ms: i64) -> Option<i64> {
        let Some((keys, _)) = ask.filter(|(_, r)| secs > 0 && *r <= 0) else {
            self.due = None;
            return None;
        };
        let sig = keys.join(",");
        if !self.due.as_ref().is_some_and(|(s, _)| *s == sig) {
            self.due = Some((sig, now_ms + secs * 1000));
        }
        self.due.as_ref().map(|d| d.1)
    }

    /// Its answer given (`$Ctx.AskDue = $null`).
    pub fn clear(&mut self) {
        self.due = None;
    }
}

/// An ask's keys and restart count.
pub(crate) fn keys_of(a: &Value) -> Option<(Vec<String>, i64)> {
    let keys = a
        .get("keys")?
        .as_array()?
        .iter()
        .map(|k| to_ps_string(Some(k)))
        .collect();
    Some((keys, a.get("restart").and_then(Value::as_i64).unwrap_or(0)))
}

/// Whether anything the look serves is on, as the cycle's gate: config
/// cutOff, the switch on ask or on, the crash continue, or a chat set to
/// always in data/auto-continue.json (Test-ChatqAutoWanted).
/// `auto_want` is [crate::autostate::wanted] on the cached config.
pub fn on(cfg: &Value, auto_want: bool) -> bool {
    let mode = to_ps_string(get(Some(cfg), "autoContinue"));
    truthy(get(Some(cfg), "cutOff"))
        || ieq(&mode, "ask")
        || ieq(&mode, "on")
        || truthy(get(Some(cfg), "autoContinueCrash"))
        || auto_want
}

/// The switch on ask or on: the reset ask is asked and answered.
pub fn ask_any(cfg: &Value) -> bool {
    let mode = to_ps_string(get(Some(cfg), "autoContinue"));
    ieq(&mode, "ask") || ieq(&mode, "on")
}

/// The reset ask's phone alert (`$Ctx.AskPhone`): the keys announced while
/// the host sends live alerts, until sent, refused or no longer asked;
/// tried at most once in [PHONE_EVERY], and only while you are away.
#[derive(Clone, Debug, Default)]
pub struct AskPhone {
    keys: Vec<String>,
    tried: Option<Instant>,
}

impl AskPhone {
    pub fn add(&mut self, keys: &[String]) {
        for k in keys {
            if !self.keys.contains(k) {
                self.keys.push(k.clone());
            }
        }
    }

    /// The keys to send now: those still in the ask (`asked`), once its
    /// minute is up and `away` says so. The rest dropped.
    pub fn due(
        &mut self,
        asked: &[String],
        mono: Instant,
        away: impl FnOnce() -> bool,
    ) -> Option<Vec<String>> {
        self.keys.retain(|k| asked.contains(k));
        if self.keys.is_empty()
            || self
                .tried
                .is_some_and(|t| mono.duration_since(t) < PHONE_EVERY)
            || !away()
        {
            return None;
        }
        self.tried = Some(mono);
        Some(self.keys.clone())
    }

    /// Its alert is not to go (no channel, live alerts off, `limited` not
    /// let through): the keys done with, as the step's `off`.
    pub fn clear(&mut self) {
        self.keys.clear();
    }

    /// Its step's answer: not `wait`, the keys sent are done with.
    pub fn said(&mut self, sent: &[String], said: &str) {
        if said != "wait" {
            self.keys.retain(|k| !sent.contains(k));
        }
    }
}

/// All the look's state in the loop.
#[derive(Debug, Default)]
pub struct Look {
    pub phone: AskPhone,
    /// the scan thread, and the caches the notes' look keeps between scans
    pub scanner: Scanner,
    /// the errors the last landed scan raised, held to the next landing
    /// (the cycle's `$err` of a look pass, which the host's passes carry)
    pub errors: Vec<String>,
    /// the keys the last pass's ask carried (`AskSavedKeys`)
    pub saved_keys: Vec<String>,
    /// the last pass's ask in the shape the answer steps take
    /// ([crate::ask::Ask::to_step_json]), null with none
    pub ask_step: Value,
    /// a look's and an answer's news held while a close by hand is on its
    /// way, said once it is taken back - the PowerShell host says the ask
    /// only once no close is (Update-ChatOverlayAsk after its pass)
    pub held_say: Vec<Map<String, Value>>,
    /// an answer's step ended, whether the ask had changed under it: for
    /// the loop to follow as the headless host follows `$ctx.AskAnswer`
    pub answered: Option<bool>,
    /// an answer's step is out: the ask kept out of `header.ask` meanwhile,
    /// so a second click finds nothing to answer
    pub answering: bool,
    /// an answer was given and the scan after it has not landed: the ask
    /// stays out, or the rows it was asked on would show it again
    pub settle: bool,
    /// the clock when the last answer ended: a scan that began before it
    /// looked at the chats before the answer, and is thrown away
    pub answered_at: Option<chatq_core::time::Instant>,
    /// the `.shown` marks as read, to announce an ask once; read again at
    /// each landing
    pub shown: Option<CiSet>,
    /// the balloons a pass's announce made, for the loop to say once the
    /// pass is saved ([super::events::Events::balloon])
    pub balloons: Vec<super::events::Balloon>,
    /// the last pass's cut-off rows and its ask, typed: what the console's
    /// `continue` names its chats from ([Look::choose]) - the ask's items
    /// reach the chats the rows leave out
    pub cut: Vec<CutOff>,
    pub ask: Option<Ask>,
    /// what the console's Continue is to say once its job has ended: whether
    /// it warns, and the words (`say <dim|warn> <text>` on its stdin)
    pub said: Option<(bool, String)>,
}

/// The chats a console's `continue <keys>` names ([Look::choose]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chosen {
    /// each chat once
    pub items: Vec<CutOff>,
    /// the reset ask's keys of those of them the ask holds
    pub keys: Vec<String>,
    /// every one is a chat a window's restart cut off
    pub restart: bool,
    /// keys of no chat the pass has
    pub missing: usize,
}

impl Look {
    /// The chats `wanted` names, as the host's pass has them: `c:<id>` a
    /// cut-off row's key, else one of the ask's keys; a chat the rows leave
    /// out (the rows are off) is found among the ask's items. The console's
    /// own list may be a pass behind, so a key the pass no longer has is
    /// counted, not guessed.
    pub fn choose(&self, wanted: &[String]) -> Chosen {
        let asked = || {
            self.ask
                .iter()
                .flat_map(|a| a.keys.iter().zip(a.items.iter()))
        };
        let mut c = Chosen::default();
        for w in wanted {
            let found = match w.strip_prefix("c:") {
                Some(id) => self
                    .cut
                    .iter()
                    .chain(asked().map(|(_, i)| i))
                    .find(|i| ieq(&i.id, id)),
                None => asked().find(|(k, _)| ieq(k, w)).map(|(_, i)| i),
            };
            match found {
                Some(i) if c.items.iter().any(|x| ieq(&x.id, &i.id)) => {}
                Some(i) => c.items.push(i.clone()),
                None => c.missing += 1,
            }
        }
        c.keys = c
            .items
            .iter()
            .filter_map(|i| {
                asked()
                    .find(|(_, a)| ieq(&a.id, &i.id))
                    .map(|(k, _)| k.clone())
            })
            .collect();
        c.restart = !c.items.is_empty() && c.items.iter().all(|i| ieq(&i.why, "restart"));
        c
    }

    /// The ask kept out of the pass's header: an answer is out, or the
    /// scan that follows it has not landed.
    pub fn ask_out(&self) -> bool {
        self.answering || self.settle
    }

    /// An answer's step queued: the ask kept out of the header meanwhile.
    /// The ask in the step's shape is spent.
    pub fn answer_out(&mut self) -> Value {
        self.answering = true;
        std::mem::take(&mut self.ask_step)
    }

    /// An answer's step ended: a stale one leaves the ask as it is, its
    /// timer still counting - but the timer's own, which would come due
    /// again at once, starts it again; one not stale is done with it, and
    /// the ask stays out until a scan that began after `at` has landed.
    pub fn answer_back(
        &mut self,
        stale: bool,
        timer: bool,
        ask_timer: &mut AskTimer,
        at: chatq_core::time::Instant,
    ) {
        self.answering = false;
        if !stale {
            self.settle = true;
            self.answered_at = Some(at);
        }
        if !stale || timer {
            ask_timer.clear();
        }
    }

    /// A scan that began at `started` landed: whether its rows are to be
    /// taken - not when it began before the last answer ended. A good one
    /// ends the settling.
    pub fn takes(&mut self, started: chatq_core::time::Instant) -> bool {
        if self.answered_at.is_some_and(|a| started < a) {
            return false;
        }
        self.settle = false;
        self.answered_at = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_consoles_keys_name_the_rows_chats_or_the_asks_and_a_missing_one_is_counted() {
        let cut = |id: &str, why: &str| CutOff {
            id: id.into(),
            why: why.into(),
            ..CutOff::default()
        };
        let l = Look {
            cut: vec![cut("a", "limit"), cut("b", "restart")],
            ask: Some(Ask {
                resets_at: None,
                items: vec![cut("a", "limit"), cut("c", "restart")],
                keys: vec!["a_u1".into(), "c_h9".into()],
                restart: 1,
                cause: String::new(),
                left: Vec::new(),
            }),
            ..Look::default()
        };
        let keys = |k: &[&str]| k.iter().map(|k| k.to_string()).collect::<Vec<_>>();
        // a row's key, an ask's key, and a chat only the ask has (the rows
        // off): c twice is one chat; zz is not there
        let got = l.choose(&keys(&["c:a", "c:b", "c_h9", "c:c", "c:zz", "nope"]));
        let ids: Vec<&str> = got.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
        assert_eq!(got.keys, ["a_u1", "c_h9"]);
        assert_eq!(got.missing, 2);
        assert!(!got.restart);
        // all restarts: its words leave the limit out
        let r = l.choose(&keys(&["c:b", "c:c"]));
        assert!(r.restart && r.missing == 0);
        assert_eq!(r.keys, ["c_h9"]);
        // none named, or none of them there
        assert_eq!(l.choose(&[]), Chosen::default());
        assert!(!l.choose(&keys(&["c:zz"])).restart);
        // no ask: the rows alone, and the ask's key is no key
        let rows = Look {
            cut: l.cut.clone(),
            ..Look::default()
        };
        assert_eq!(rows.choose(&keys(&["c:a"])).items.len(), 1);
        assert_eq!(rows.choose(&keys(&["a_u1"])).missing, 1);
    }

    #[test]
    fn the_cadence_looks_a_minute_apart_at_once_on_a_new_sig_and_at_its_again() {
        let mut c = Cadence::default();
        assert_eq!(c.step("a", true, false, 0), Due::Look);
        assert_eq!(c.step("a", true, false, 59_999), Due::Wait);
        assert_eq!(c.step("a", true, false, 60_000), Due::Look);
        // case-blind, as -ne
        assert_eq!(c.step("A", true, false, 61_000), Due::Wait);
        assert_eq!(c.step("b", true, false, 62_000), Due::Look);
        c.again(63_000);
        assert_eq!(c.step("b", true, false, 62_500), Due::Wait);
        assert_eq!(c.step("b", true, false, 63_000), Due::Look);
        c.now();
        assert_eq!(c.step("b", true, true, 64_000), Due::Wait);
        assert_eq!(c.step("b", false, false, 64_000), Due::Off);
        assert_eq!(c.step("b", true, false, 64_000), Due::Look);
    }

    #[test]
    fn the_timer_counts_from_the_ask_as_it_is_and_never_for_a_restart() {
        let mut t = AskTimer::default();
        let k = vec!["a_1".to_string()];
        assert_eq!(t.step(Some((&k, 0)), 30, 1000), Some(31_000));
        assert_eq!(t.step(Some((&k, 0)), 30, 5000), Some(31_000));
        let k2 = vec!["a_1".to_string(), "b_2".to_string()];
        assert_eq!(t.step(Some((&k2, 0)), 30, 6000), Some(36_000));
        assert_eq!(t.step(Some((&k2, 1)), 30, 7000), None);
        assert_eq!(t.step(Some((&k2, 0)), 30, 8000), Some(38_000));
        assert_eq!(t.step(Some((&k2, 0)), 0, 9000), None);
        assert_eq!(t.step(None, 30, 9000), None);
    }

    #[test]
    fn the_phone_waits_for_you_away_a_minute_apart_and_drops_what_is_no_longer_asked() {
        let mut p = AskPhone::default();
        let t0 = Instant::now();
        p.add(&["a".into(), "b".into()]);
        let asked = vec!["a".to_string(), "b".to_string()];
        assert_eq!(p.due(&asked, t0, || false), None);
        assert_eq!(p.due(&asked, t0, || true), Some(asked.clone()));
        assert_eq!(p.due(&asked, t0 + Duration::from_secs(59), || true), None);
        p.said(&asked, "wait");
        let only_a = vec!["a".to_string()];
        assert_eq!(
            p.due(&only_a, t0 + PHONE_EVERY, || true),
            Some(only_a.clone())
        );
        p.said(&only_a, "sent");
        assert_eq!(p.due(&asked, t0 + PHONE_EVERY * 3, || true), None);
    }

    #[test]
    fn an_answer_out_keeps_the_ask_out_and_a_scan_after_it_ends_the_wait() {
        let at = chrono::Utc::now();
        let before = at - chrono::Duration::seconds(1);
        let after = at + chrono::Duration::seconds(1);
        let mut l = Look {
            ask_step: json!({ "keys": ["k1"] }),
            ..Look::default()
        };
        let mut t = AskTimer::default();
        let k = vec!["k1".to_string()];
        assert_eq!(t.step(Some((&k, 0)), 30, 1000), Some(31_000));
        // the answer's step out: the ask spent, kept out
        assert_eq!(l.answer_out()["keys"], json!(["k1"]));
        assert!(l.ask_out() && l.ask_step.is_null());
        // a stale answer: nothing to wait for, the timer's own starts again
        l.answer_back(true, true, &mut t, at);
        assert!(!l.ask_out());
        assert_eq!(t.step(Some((&k, 0)), 30, 7000), Some(37_000));
        // an answer not stale: out until a scan that began after it lands
        l.answer_out();
        l.answer_back(false, false, &mut t, at);
        assert!(l.ask_out());
        assert_eq!(t.step(None, 30, 8000), None);
        assert!(
            !l.takes(before),
            "a scan from before the answer is thrown away"
        );
        assert!(l.ask_out());
        assert!(l.takes(after));
        assert!(!l.ask_out());
        // no answer given: every scan is taken
        assert!(l.takes(before));
    }
}
