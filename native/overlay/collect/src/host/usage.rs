//! Usage's asks, the Rust host's (SPEC 3.10): what
//! [Update-ChatOverlayUsage](src/overlay-data.ps1) keeps in `$Ctx` for
//! Claude's endpoint, codex app-server, gh and agy - when each is due, its
//! backoffs and holds, its why - with
//! [Request-ChatOverlayUsageRefresh](src/overlay-data.ps1)'s refresh, its
//! 20 s guard and [Get-ChatOverlayRefreshNote](src/overlay-data.ps1)'s
//! note, and [Restore-ChatOverlayUsage](src/overlay-data.ps1) at the start.
//! Pinned by native/vectors/overlay-usage-live.json.
//!
//! The asks themselves are the fetch of [crate::usage_fetch], run on a
//! thread of its own ([Net]): the providers due, asked side by side, each
//! on its own thread and to its own deadline, each answer taken in as
//! Update-ChatOverlayUsage takes its fetch's. A provider that is slow,
//! fails or panics is its own failure alone. One ask at a time: a provider
//! due while another's ask is out waits for it, where PowerShell's four
//! fetches are each their own; a refresh that waits so turns the icon and
//! says "asking..." from the moment it is taken, its 30 s counted from its
//! ask's start. The ask is stopped with the host ([Net::stop]): no ask
//! outlives it. No PowerShell step runs for it.
//!
//! Its figures go to the pass as PowerShell's snapshot would have them
//! ([Shown]): the live entries and each line's status, `usageWhy`,
//! `liveHold`, `ui.spin`. The host never opens `.credentials.json`: after a
//! refusal for the login, its write time alone says Claude Code renewed it
//! ([crate::sys::write_ticks]); only the fetch thread reads the token.

use crate::queue::prop;
use crate::types::CiMap;
use crate::usage::{Adopted, Figure, UsageCache, UsageWindow, status, to_entry};
use crate::usage_fetch::{self, Fetch, Homes, Limits, Want};
use chatq_core::json::{eq_str, to_ps_string, truthy};
use chatq_core::paths::folder_key;
use chatq_core::time::Zone;
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde_json::Value;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

/// A refresh inside this long of the last ask asks nothing.
const GUARD: Duration = Duration::seconds(20);

/// The usage flags and `usageSeconds` the asks run on, from the config.
#[derive(Clone, Copy, Debug)]
pub struct Cfg {
    pub live: bool,
    pub codex: bool,
    pub copilot: bool,
    pub antigravity: bool,
    pub seconds: f64,
}

impl Cfg {
    pub fn of(config: &Value) -> Cfg {
        let flag = |k: &str| truthy(prop(config, k));
        Cfg {
            live: flag("liveUsage"),
            codex: flag("codexUsage"),
            copilot: flag("copilotUsage"),
            antigravity: flag("antigravityUsage"),
            seconds: prop(config, "usageSeconds")
                .and_then(Value::as_f64)
                .unwrap_or(0.0),
        }
    }

    /// None asked: the Mac's, and a host with no steps to ask in.
    pub fn off(self) -> Cfg {
        Cfg {
            live: false,
            codex: false,
            copilot: false,
            antigravity: false,
            ..self
        }
    }
}

/// `$Ctx.HoldKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Backoff,
    Auth,
    /// a wait the endpoint named (Retry-After)
    Server,
}

/// Claude's: `Live`, `LiveWhy`, `LiveFails`, `LiveTriedAt`, `HoldUntil`
/// (None is MinValue), `HoldKind`, `AuthStamp` (0 none), `Fetch` (out), and
/// the login's write time the ask out went with (`sent_stamp`, 0 none).
#[derive(Clone, Debug, Default)]
pub struct Claude {
    pub live: Option<Figure>,
    pub why: Option<String>,
    pub fails: i64,
    pub tried_at: Option<NaiveDateTime>,
    pub hold_until: Option<NaiveDateTime>,
    pub hold_kind: Option<Hold>,
    pub auth_stamp: i64,
    pub sent_stamp: i64,
    pub out: bool,
}

/// The state Codex's asks and Antigravity's share - Codex's `CodexLive`,
/// `CodexWhy`, `CodexFails`, `CodexTriedAt`, `CodexHoldUntil`, `CodexFetch`;
/// Antigravity's `AgyLive`, `AgyWhy`, `AgyFails`, `AgyTriedAt`,
/// `AgyHoldUntil`, `AgyFetch` - and the steps they take alike.
#[derive(Clone, Debug, Default)]
pub struct Lane {
    pub live: Option<Figure>,
    pub why: Option<String>,
    pub fails: i64,
    pub tried_at: Option<NaiveDateTime>,
    pub hold_until: Option<NaiveDateTime>,
    pub out: bool,
}

impl Lane {
    /// The refresh button's: asked again, its backoff lifted, unless asked
    /// in the last 20 s or out now.
    fn request(&mut self, now: NaiveDateTime) {
        if !self.out && !self.tried_at.is_some_and(|t| now - t < GUARD) {
            self.tried_at = None;
            self.hold_until = None;
        }
    }

    /// An answer taken in at `now`, `at` that instant: the figure, or a
    /// backoff - 2 minutes doubling to 30, 30 at once for a quiet one. The
    /// why to log, if any.
    fn take(&mut self, now: NaiveDateTime, res: Res, at: DateTime<Utc>) -> Option<String> {
        if res.ok {
            self.live = Some(Figure {
                windows: res.windows,
                at,
            });
            self.why = None;
            self.fails = 0;
            return None;
        }
        self.fails += 1;
        let wait = if res.quiet {
            1800.0
        } else {
            let n = (self.fails - 1).clamp(0, 4) as i32;
            (120.0 * 2f64.powi(n)).min(1800.0)
        };
        self.hold_until = Some(add(now, wait));
        // quiet: no line to say it on, and nothing to log
        self.why = (!res.quiet).then(|| res.why.clone());
        self.why.clone()
    }

    /// Its line's status words: asking, or the hold's `, retry HH:mm` while
    /// there is a why.
    fn shown(&self, now: NaiveDateTime) -> String {
        if self.out {
            return "asking...".to_string();
        }
        self.hold_until
            .filter(|_| self.why.as_deref().is_some_and(|w| !w.is_empty()))
            .filter(|h| *h > now)
            .map_or_else(String::new, |h| format!(", retry {}", hhmm(h)))
    }
}

/// Codex's: its [Lane], and the live figure's plan and home.
#[derive(Clone, Debug, Default)]
pub struct Codex {
    pub lane: Lane,
    pub plan: Option<String>,
    pub home: String,
}

/// Copilot's: `Copilot`, `CopilotWhy`, `CopilotTriedAt`, `CopilotFetch`.
#[derive(Clone, Debug, Default)]
pub struct Copilot {
    pub live: Option<Figure>,
    pub why: Option<String>,
    pub tried_at: Option<NaiveDateTime>,
    pub out: bool,
}

/// `$Ctx.Refresh`: what the refresh button did - `asked`, `held`,
/// `recent` or `off` - when, and an ask's end and whether it answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Refresh {
    pub kind: &'static str,
    pub at: NaiveDateTime,
    pub done: Option<NaiveDateTime>,
    pub ok: bool,
}

/// Which providers an ask is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ask {
    pub claude: bool,
    pub copilot: bool,
    pub codex: bool,
    pub antigravity: bool,
}

impl Ask {
    pub fn any(self) -> bool {
        self.claude || self.copilot || self.codex || self.antigravity
    }
}

/// The asks' state, as `$Ctx` holds it. Times are local wall clocks, as
/// PowerShell's `Get-Date`.
#[derive(Clone, Debug, Default)]
pub struct UsageAsk {
    pub claude: Claude,
    pub codex: Codex,
    pub copilot: Copilot,
    pub antigravity: Lane,
    pub refresh: Option<Refresh>,
}

/// What the pass shows of the asks: the live entries and each provider's
/// status words ([Adopted]), `header.usageWhy`, `header.liveHold` and
/// `ui.spin`; and, from the host's [crate::service::Poll], `header.service`
/// (Null with no poll: the host sets it after, not [UsageAsk::shown]) and,
/// from the host's [super::tokens::Tokens], `header.tokens` (None with no
/// sum in yet: the host sets it after too).
#[derive(Clone, Debug, Default)]
pub struct Shown {
    pub adopted: Adopted,
    pub why: Value,
    pub hold: Value,
    pub spin: bool,
    pub service: Value,
    pub tokens: Option<Value>,
}

fn secs(d: Duration) -> f64 {
    d.num_microseconds()
        .map_or(f64::MAX.copysign(d.num_seconds() as f64), |u| {
            u as f64 / 1e6
        })
}

/// The longest wait held: a Retry-After of millennia (Get-ChatqRetryAfter
/// passes the header on as it is) would run past chrono's calendar and
/// panic the host's loop, where PowerShell's `AddSeconds` throws.
const WAIT_MAX: f64 = 366.0 * 86_400.0;

/// `.AddSeconds`, to the millisecond, at most a year ([WAIT_MAX]).
fn add(t: NaiveDateTime, s: f64) -> NaiveDateTime {
    t + Duration::milliseconds((s.min(WAIT_MAX) * 1000.0).round() as i64)
}

/// Not before `hold`, MinValue's being always.
fn past(now: NaiveDateTime, hold: Option<NaiveDateTime>) -> bool {
    hold.is_none_or(|h| now >= h)
}

/// Due by its cadence: never asked, or `every` seconds since.
fn every_due(now: NaiveDateTime, tried: Option<NaiveDateTime>, every: f64) -> bool {
    tried.is_none_or(|t| secs(now - t) >= every)
}

/// A figure with a window whose reset passed since it came, 5 s ago.
fn reset_passed(fig: &Figure, now: NaiveDateTime, zone: Zone) -> bool {
    let at = zone.wall(fig.at);
    fig.windows.iter().any(|w| {
        w.resets_at.is_some_and(|r| {
            let r = zone.wall(r);
            r > at && r + Duration::seconds(5) <= now
        })
    })
}

fn hhmm(t: NaiveDateTime) -> String {
    t.format("%H:%M").to_string()
}

/// A window as the step sends it: {label, percent, resetsAt ISO, severity}.
fn windows_of(v: Option<&Value>) -> Vec<UsageWindow> {
    v.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|w| w.is_object())
        .map(|w| UsageWindow {
            label: to_ps_string(w.get("label")),
            percent: w.get("percent").and_then(Value::as_f64).unwrap_or(0.0),
            resets_at: w
                .get("resetsAt")
                .and_then(Value::as_str)
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|t| t.with_timezone(&Utc)),
            severity: to_ps_string(w.get("severity")),
        })
        .collect()
}

/// One provider's answer: its fetch's `Ok`, `Status`, `Windows`, `Why`,
/// `RetryAfter`, `Auth`, `PlanType`, `Quiet`.
struct Res {
    ok: bool,
    status: i64,
    windows: Vec<UsageWindow>,
    why: String,
    retry_after: Option<f64>,
    auth: bool,
    plan: Option<String>,
    quiet: bool,
}

impl Res {
    fn failed(why: &str) -> Res {
        Res {
            ok: false,
            status: 0,
            windows: Vec::new(),
            why: why.to_string(),
            retry_after: None,
            auth: false,
            plan: None,
            quiet: false,
        }
    }

    /// The provider's part of the fetch's answer; a part missing, a
    /// failure in the words of one that gave none.
    fn of(got: &Result<Value, String>, k: &str) -> Res {
        let v = match got {
            Ok(r) => match r.get(k).filter(|v| v.is_object()) {
                Some(v) => v,
                None => return Res::failed("the fetch gave no answer for it"),
            },
            Err(why) => return Res::failed(why),
        };
        let b = |f: &str| v.get(f).and_then(Value::as_bool).unwrap_or(false);
        let s = |f: &str| v.get(f).and_then(Value::as_str).map(str::to_string);
        Res {
            ok: b("ok"),
            status: v.get("status").and_then(Value::as_i64).unwrap_or(0),
            windows: windows_of(v.get("windows")),
            why: s("why").unwrap_or_default(),
            retry_after: v
                .get("retryAfter")
                .and_then(Value::as_f64)
                .filter(|r| *r != 0.0),
            auth: b("auth"),
            plan: s("planType").filter(|p| !p.is_empty()),
            quiet: b("quiet"),
        }
    }
}

impl UsageAsk {
    /// Request-ChatOverlayUsageRefresh: Claude Code's copy and Codex's
    /// read again, gh, codex app-server and agy asked again (their
    /// backoffs lifted) unless asked in the last 20 s, and the endpoint
    /// asked on this pass - not inside a wait it named, nor twice in 20 s.
    pub fn request(&mut self, now: NaiveDateTime, cfg: Cfg, cache: &mut UsageCache) {
        cache.cache_at = None;
        cache.codex_at = None;
        cache.codex_list_at = None;
        let recent = |t: Option<NaiveDateTime>| t.is_some_and(|t| now - t < GUARD);
        if !self.copilot.out && !recent(self.copilot.tried_at) {
            self.copilot.tried_at = None;
        }
        self.codex.lane.request(now);
        self.antigravity.request(now);
        let c = &mut self.claude;
        let kind = if !cfg.live {
            "off"
        } else if c.out {
            "asked"
        } else if c.hold_kind == Some(Hold::Server) && c.hold_until.is_some_and(|h| now < h) {
            "held"
        } else if recent(c.tried_at) {
            "recent"
        } else {
            "ask"
        };
        self.refresh = Some(Refresh {
            kind: if kind == "ask" { "asked" } else { kind },
            at: now,
            done: None,
            ok: false,
        });
        if kind == "ask" {
            c.hold_until = Some(now);
            c.tried_at = None;
            c.auth_stamp = 0;
        }
    }

    /// A refusal for the login lifted once `cred`, the login's write time,
    /// moved: Claude Code renewed it. Every pass, an ask out or not, ahead
    /// of [UsageAsk::due]: with no ask out it also keeps the time the ask
    /// due sends on this pass goes with.
    pub fn relogin(&mut self, now: NaiveDateTime, cfg: Cfg, cred: impl Fn() -> i64) {
        let c = &mut self.claude;
        if cfg.live && c.auth_stamp != 0 && cred() != c.auth_stamp {
            c.auth_stamp = 0;
            c.hold_until = Some(now);
        }
        // not while an ask is out: a renewal during the fetch must still
        // read as one once its refusal is in
        if cfg.live && !c.out {
            c.sent_stamp = cred();
        }
    }

    /// The asks due now, each marked out and its try's time set, as
    /// Update-ChatOverlayUsage starts its fetches: Claude every
    /// usageSeconds while a chat works (`busy`), three times less often
    /// idle, past any hold, and once a window's reset is 5 s gone. Codex
    /// the same, busy with a Codex job (`cx_busy`) or a rollout written
    /// that recently (`newest`); Copilot every 3 x usageSeconds; so is
    /// Antigravity, past any hold and once a bucket's reset is 5 s gone.
    pub fn due(
        &mut self,
        now: NaiveDateTime,
        cfg: Cfg,
        busy: bool,
        cx_busy: bool,
        newest: Option<NaiveDateTime>,
        zone: Zone,
    ) -> Ask {
        let mut ask = Ask::default();
        if cfg.live {
            let c = &mut self.claude;
            if !c.out && past(now, c.hold_until) {
                let every = if busy { cfg.seconds } else { 3.0 * cfg.seconds };
                let due = every_due(now, c.tried_at, every)
                    || c.live.as_ref().is_some_and(|l| reset_passed(l, now, zone));
                if due {
                    c.tried_at = Some(now);
                    c.out = true;
                    ask.claude = true;
                    // a refresh that waited for the lane: its 30 s of
                    // "asking..." from the ask's start, as PowerShell's ask
                    // starts on the refresh's own pass
                    if let Some(r) = self
                        .refresh
                        .as_mut()
                        .filter(|r| r.kind == "asked" && r.done.is_none())
                    {
                        r.at = now;
                    }
                }
            }
        }
        if cfg.codex {
            let x = &mut self.codex.lane;
            if !x.out && past(now, x.hold_until) {
                let worked = cx_busy || newest.is_some_and(|n| secs(now - n) < cfg.seconds);
                let every = if worked {
                    cfg.seconds
                } else {
                    3.0 * cfg.seconds
                };
                let due = every_due(now, x.tried_at, every)
                    || x.live.as_ref().is_some_and(|l| reset_passed(l, now, zone));
                if due {
                    x.tried_at = Some(now);
                    x.out = true;
                    ask.codex = true;
                }
            }
        }
        if cfg.copilot {
            let g = &mut self.copilot;
            if !g.out && every_due(now, g.tried_at, 3.0 * cfg.seconds) {
                g.tried_at = Some(now);
                g.out = true;
                ask.copilot = true;
            }
        }
        if cfg.antigravity {
            let a = &mut self.antigravity;
            if !a.out && past(now, a.hold_until) {
                let due = every_due(now, a.tried_at, 3.0 * cfg.seconds)
                    || a.live.as_ref().is_some_and(|l| reset_passed(l, now, zone));
                if due {
                    a.tried_at = Some(now);
                    a.out = true;
                    ask.antigravity = true;
                }
            }
        }
        ask
    }

    /// The answers to `ask` taken in at `now`, as Update-ChatOverlayUsage
    /// takes each fetch's: `got` the step's result, or why it gave none.
    /// A provider turned off meanwhile has its answer dropped. `cx_home`
    /// the home Codex was asked under; a refusal for the login keeps the
    /// write time the ask went with ([UsageAsk::relogin]'s), `cred`'s only
    /// where none was seen; `zone` the walls'. The log's lines.
    #[allow(clippy::too_many_arguments)]
    pub fn take(
        &mut self,
        now: NaiveDateTime,
        cfg: Cfg,
        ask: Ask,
        got: &Result<Value, String>,
        cx_home: &str,
        cred: impl Fn() -> i64,
        zone: Zone,
    ) -> Vec<String> {
        let mut logs = Vec::new();
        if ask.claude {
            self.claude.out = false;
            if cfg.live {
                let res = Res::of(got, "claude");
                if let Some(r) = self
                    .refresh
                    .as_mut()
                    .filter(|r| r.kind == "asked" && r.done.is_none())
                {
                    r.done = Some(now);
                    r.ok = res.ok;
                }
                let c = &mut self.claude;
                if res.ok {
                    c.live = Some(Figure {
                        windows: res.windows,
                        at: zone.instant_of(&now),
                    });
                    c.why = None;
                    c.fails = 0;
                    c.hold_kind = None;
                } else {
                    c.why = Some(res.why.clone());
                    c.fails += 1;
                    let mut wait = 120.0;
                    c.hold_kind = Some(Hold::Backoff);
                    if res.auth {
                        // the login that was refused, not the one on disk
                        // now: stamped now, a renewal during the fetch
                        // left the 600 s hold standing
                        c.auth_stamp = match c.sent_stamp {
                            0 => cred(),
                            sent => sent,
                        };
                        wait = 600.0;
                        c.hold_kind = Some(Hold::Auth);
                    } else if res.status == 429 {
                        match res.retry_after {
                            Some(ra) => {
                                wait = ra.max(60.0);
                                c.hold_kind = Some(Hold::Server);
                            }
                            None => {
                                let n = (c.fails - 1).clamp(0, 3) as i32;
                                wait = (300.0 * 2f64.powi(n)).min(1800.0);
                            }
                        }
                    }
                    let until = add(now, wait);
                    c.hold_until = Some(until);
                    if res.status == 429 {
                        c.why = Some(if c.hold_kind == Some(Hold::Server) {
                            format!("rate-limited until {}", hhmm(until))
                        } else {
                            format!("rate-limited - asking again at {}", hhmm(until))
                        });
                    }
                    let ra = res
                        .retry_after
                        .map(|r| format!(" - Retry-After {} s", r.round_ties_even() as i64))
                        .unwrap_or_default();
                    logs.push(format!("usage: {}{ra}", res.why));
                }
            }
        }
        if ask.codex {
            self.codex.lane.out = false;
            if cfg.codex {
                let res = Res::of(got, "codex");
                let x = &mut self.codex;
                if res.ok {
                    x.plan = res.plan.clone();
                    x.home = cx_home.to_string();
                }
                let why = x.lane.take(now, res, zone.instant_of(&now));
                logs.extend(why.map(|w| format!("codex usage: {w}")));
            }
        }
        if ask.copilot {
            self.copilot.out = false;
            if cfg.copilot {
                let res = Res::of(got, "copilot");
                let g = &mut self.copilot;
                if res.ok {
                    g.live = Some(Figure {
                        windows: res.windows,
                        at: zone.instant_of(&now),
                    });
                    g.why = None;
                } else {
                    g.why = Some(res.why.clone());
                    if res.quiet {
                        g.live = None;
                    } else {
                        logs.push(format!("copilot usage: {}", res.why));
                    }
                }
            }
        }
        if ask.antigravity {
            self.antigravity.out = false;
            if cfg.antigravity {
                let res = Res::of(got, "antigravity");
                let why = self.antigravity.take(now, res, zone.instant_of(&now));
                logs.extend(why.map(|w| format!("antigravity usage: {w}")));
            }
        }
        logs
    }

    /// Get-ChatOverlayRefreshNote: what the refresh button just did, for
    /// 10 s once there is an outcome.
    pub fn note(&self, now: NaiveDateTime, zone: Zone) -> Option<String> {
        let r = self.refresh.as_ref()?;
        if r.kind == "asked" && r.done.is_none() {
            // an ask ends in 15 s at most, answered or not
            return (now - r.at < Duration::seconds(30)).then(|| "asking...".into());
        }
        if now - r.done.unwrap_or(r.at) >= Duration::seconds(10) {
            return None;
        }
        match r.kind {
            "asked" => self
                .claude
                .live
                .as_ref()
                .filter(|_| r.ok)
                .map(|l| format!("checked {}", zone.wall(l.at).format("%H:%M:%S"))),
            "recent" => Some("just asked".into()),
            "held" => Some("not asked - wait".into()),
            "off" => Some("live usage off".into()),
            _ => None,
        }
    }

    /// An ask is out, or a refresh's waits for the lane, as long as its
    /// note says "asking...": the refresh icon turns (`ui.spin`).
    /// PowerShell's refresh asks on its own pass, so there the two are one.
    pub fn spin(&self, now: NaiveDateTime) -> bool {
        let waits = self.refresh.as_ref().is_some_and(|r| {
            r.kind == "asked" && r.done.is_none() && now - r.at < Duration::seconds(30)
        });
        self.claude.out || self.copilot.out || self.codex.lane.out || self.antigravity.out || waits
    }

    /// The live entries as Update-ChatOverlayUsage makes them, each with
    /// its status as the cycle sets it, the status words for a line made
    /// from a file, `usageWhy` and `liveHold`.
    pub fn shown(&self, now: NaiveDateTime, cfg: Cfg, zone: Zone) -> Shown {
        let stale = (3.0 * cfg.seconds / 60.0 + 5.0).max(15.0);
        let held = |h: Option<NaiveDateTime>| h.filter(|h| *h > now).map(hhmm);
        let c = &self.claude;
        let claude_ps = if c.out {
            "asking...".to_string()
        } else if let Some(n) = self.note(now, zone) {
            n
        } else {
            held(c.hold_until.filter(|_| c.hold_kind.is_some()))
                .map_or_else(String::new, |t| format!(", retry {t}"))
        };
        let x = &self.codex;
        let codex_ps = x.lane.shown(now);
        let copilot_ps = if self.copilot.out { "asking..." } else { "" }.to_string();
        let g = &self.antigravity;
        let agy_ps = g.shown(now);
        let mut a = Adopted {
            why: c.why.clone().map_or(Value::Null, Value::from),
            status: CiMap::new(),
            live: Vec::new(),
        };
        let add_live = |provider: &str, fig: &Figure, why: Option<&str>, ps: &str| {
            if let Ok(mut e) = to_entry(provider, "live", fig, now, why, &[], stale, zone) {
                e["status"] = Value::from(status(&e, Some(ps), now, zone));
                Some(e)
            } else {
                None
            }
        };
        let why = c.why.as_deref().filter(|_| cfg.live);
        let mut live = Vec::new();
        if let Some(l) = c.live.as_ref().filter(|_| cfg.live) {
            live.extend(add_live("Claude", l, why, &claude_ps));
        }
        if let Some(l) = x.lane.live.as_ref().filter(|_| cfg.codex)
            && let Some(mut e) = add_live("Codex", l, x.lane.why.as_deref(), &codex_ps)
        {
            e["plan"] = x.plan.clone().map_or(Value::Null, Value::from);
            e["home"] = Some(x.home.clone())
                .filter(|h| !h.is_empty())
                .map_or(Value::Null, Value::from);
            live.push(e);
        }
        if let Some(l) = self.copilot.live.as_ref().filter(|_| cfg.copilot) {
            live.extend(add_live(
                "Copilot",
                l,
                self.copilot.why.as_deref(),
                &copilot_ps,
            ));
        }
        if let Some(l) = g.live.as_ref().filter(|_| cfg.antigravity) {
            live.extend(add_live("Antigravity", l, g.why.as_deref(), &agy_ps));
        }
        a.live = live;
        a.status.insert("Claude", claude_ps);
        a.status.insert("Codex", codex_ps);
        a.status.insert("Copilot", copilot_ps);
        a.status.insert("Antigravity", agy_ps);
        let hold = c
            .hold_until
            .filter(|h| c.hold_kind == Some(Hold::Server) && *h > now)
            .map_or(Value::Null, |h| {
                Value::from(zone.instant_of(&h).timestamp_millis())
            });
        Shown {
            adopted: a,
            why: why.map_or(Value::Null, Value::from),
            hold,
            spin: self.spin(now),
            service: Value::Null,
            tokens: None,
        }
    }

    /// Restore-ChatOverlayUsage, at the host's start: the last snapshot's
    /// live figures - Codex's only where asked under `cx_home` - each as
    /// if asked then, and a wait the endpoint named that is still ahead
    /// of `now_ms` (the real clock's), with its why.
    /// Deferred: DEFERRED.md "An Antigravity usage figure after a restart"
    pub fn restore(
        &mut self,
        snap: Option<&Value>,
        cfg: Cfg,
        cx_home: &str,
        now_ms: i64,
        zone: Zone,
    ) {
        if !cfg.live && !cfg.codex {
            return;
        }
        let Some(h) = snap
            .and_then(|s| prop(s, "header"))
            .filter(|h| truthy(Some(*h)))
        else {
            return;
        };
        let live_of = |provider: &str| {
            prop(h, "usage")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .find(|u| {
                    truthy(Some(*u))
                        && eq_str(prop(u, "provider"), provider)
                        && eq_str(prop(u, "source"), "live")
                        && truthy(prop(u, "at"))
                })
        };
        let at_of = |v: Option<&Value>| {
            v.and_then(Value::as_f64)
                .and_then(|ms| DateTime::from_timestamp_millis(ms as i64))
        };
        let figure = |u: &Value, sev: bool| {
            let ws: Vec<UsageWindow> = prop(u, "windows")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|w| truthy(Some(*w)))
                .map(|w| UsageWindow {
                    label: to_ps_string(prop(w, "label")),
                    percent: prop(w, "percent").and_then(Value::as_f64).unwrap_or(0.0),
                    resets_at: at_of(prop(w, "resetsAt").filter(|r| truthy(Some(*r)))),
                    severity: if sev {
                        to_ps_string(prop(w, "severity"))
                    } else {
                        String::new()
                    },
                })
                .collect();
            let at = at_of(prop(u, "at"))?;
            (!ws.is_empty()).then_some(Figure { windows: ws, at })
        };
        if cfg.codex
            && let Some(cx) = live_of("Codex")
        {
            let was = to_ps_string(prop(cx, "home"));
            if !was.is_empty()
                && folder_key(&was) == folder_key(cx_home)
                && let Some(f) = figure(cx, false)
            {
                self.codex.lane.tried_at = Some(zone.wall(f.at));
                self.codex.plan = Some(to_ps_string(prop(cx, "plan"))).filter(|p| !p.is_empty());
                self.codex.home = cx_home.to_string();
                self.codex.lane.live = Some(f);
            }
        }
        if !cfg.live {
            return;
        }
        if let Some(f) = live_of("Claude").and_then(|u| figure(u, true)) {
            self.claude.tried_at = Some(zone.wall(f.at));
            self.claude.live = Some(f);
        }
        if let Some(ms) = prop(h, "liveHold")
            .filter(|v| truthy(Some(*v)))
            .and_then(Value::as_f64)
            && (ms as i64) > now_ms
            && let Some(t) = DateTime::from_timestamp_millis(ms as i64)
        {
            self.claude.hold_until = Some(zone.wall(t));
            self.claude.hold_kind = Some(Hold::Server);
            self.claude.why = Some(to_ps_string(prop(h, "usageWhy")));
        }
    }
}

/// [Get-ChatOverlayCredStamp](src/overlay-data.ps1): when the saved login
/// last changed, its write time's ticks, or 0 - never the file opened.
pub fn cred_stamp(claude_home: &Path) -> i64 {
    crate::sys::write_ticks(&claude_home.join(".credentials.json"))
}

/// What the host asks usage's providers through: the fetch and the time
/// each is given. The real one asks the network ([usage_fetch::Real]); the
/// tests' a fake.
#[derive(Clone)]
pub struct NetKit {
    pub fetch: Arc<dyn Fetch>,
    pub limits: Limits,
}

/// The net lane: one ask at a time, on a thread of its own, so the loop
/// never waits on a network or a child process. Its answer is the fetch's
/// ([usage_fetch::ask]), each asked provider on its own thread to its own
/// deadline.
pub struct Net {
    kit: NetKit,
    asked: Ask,
    out: Option<mpsc::Receiver<Value>>,
    stop: Arc<AtomicBool>,
}

impl Net {
    pub fn new(kit: &NetKit) -> Net {
        Net {
            kit: kit.clone(),
            asked: Ask::default(),
            out: None,
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    /// No ask out.
    pub fn idle(&self) -> bool {
        self.out.is_none()
    }

    /// `ask` started, the homes it runs under: Err with why it did not
    /// start, as each asked provider's failure.
    pub fn start(&mut self, ask: Ask, claude_home: &str, cx_home: &str) -> Result<(), String> {
        let (tx, rx) = mpsc::channel();
        let (kit, stop) = (self.kit.clone(), self.stop.clone());
        let want = Want {
            claude: ask.claude,
            copilot: ask.copilot,
            codex: ask.codex,
            antigravity: ask.antigravity,
        };
        let homes = Homes {
            claude: claude_home.to_string(),
            codex: cx_home.to_string(),
        };
        std::thread::Builder::new()
            .name("usage".into())
            .spawn(move || {
                let _ = tx.send(usage_fetch::ask(
                    &kit.fetch, want, &homes, kit.limits, &stop,
                ));
            })
            .map_err(|e| format!("the usage fetch did not start: {e}"))?;
        self.asked = ask;
        self.out = Some(rx);
        Ok(())
    }

    /// The ask that ended since the last look: what it was for and its
    /// answer, or why it gave none.
    pub fn poll(&mut self) -> Option<(Ask, Result<Value, String>)> {
        let got = match self.out.as_ref()?.try_recv() {
            Ok(v) => Ok(v),
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("the usage fetch ended without an answer".to_string())
            }
        };
        self.out = None;
        Some((std::mem::take(&mut self.asked), got))
    }

    /// The host's end: an ask still out told to stop - a `gh` or codex
    /// app-server it started is ended with its tree - and its answer
    /// dropped: no state outlives the host but overlay.json.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.out = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;
    use serde_json::json;

    fn kst() -> Zone {
        Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
    }

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap()
    }

    const ON: Cfg = Cfg {
        live: true,
        codex: true,
        copilot: true,
        antigravity: true,
        seconds: 300.0,
    };

    fn answer(p: f64) -> Value {
        json!({ "claude": { "ok": true, "status": 200, "why": null, "auth": false,
                "windows": [{ "label": "5h", "percent": p, "resetsAt": null, "severity": "" }] },
                "copilot": null, "codex": null, "antigravity": null })
    }

    #[test]
    fn a_refresh_while_an_ask_is_out_waits_for_it() {
        let mut u = UsageAsk::default();
        let now = at("2026-10-20 12:00:00");
        let ask = u.due(now, ON, false, false, None, kst());
        assert!(ask.claude && ask.copilot && ask.codex && ask.antigravity);
        assert!(u.shown(now, ON, kst()).spin);
        let later = at("2026-10-20 12:00:05");
        u.request(later, ON, &mut UsageCache::default());
        assert_eq!(u.refresh.as_ref().unwrap().kind, "asked");
        assert_eq!(u.note(later, kst()).as_deref(), Some("asking..."));
        // the ask's answer is the refresh's
        let done = at("2026-10-20 12:00:07");
        let only = Ask {
            claude: true,
            ..Ask::default()
        };
        u.take(done, ON, only, &Ok(answer(40.0)), "C:/x", || 0, kst());
        assert_eq!(u.note(done, kst()).as_deref(), Some("checked 12:00:07"));
        assert!(u.shown(done, ON, kst()).spin, "the other three still out");
    }

    #[test]
    fn a_step_that_gave_no_answer_is_each_asked_providers_failure() {
        let mut u = UsageAsk::default();
        let now = at("2026-10-20 12:00:00");
        let claude_only = Cfg {
            codex: false,
            copilot: false,
            antigravity: false,
            ..ON
        };
        let first = u.due(now, claude_only, false, false, None, kst());
        u.take(
            now,
            claude_only,
            first,
            &Ok(answer(40.0)),
            "C:/x",
            || 0,
            kst(),
        );
        let later = at("2026-10-20 12:15:00");
        let again = u.due(later, ON, false, false, None, kst());
        assert!(
            again.claude && again.copilot && again.codex && again.antigravity,
            "{again:?}"
        );
        let logs = u.take(
            later,
            ON,
            again,
            &Err("helper step ran past 30000 ms".into()),
            "C:/x",
            || 0,
            kst(),
        );
        assert_eq!(
            logs,
            [
                "usage: helper step ran past 30000 ms",
                "codex usage: helper step ran past 30000 ms",
                "copilot usage: helper step ran past 30000 ms",
                "antigravity usage: helper step ran past 30000 ms"
            ]
        );
        assert!(!u.spin(later));
        // Codex backs off 2 minutes, its first failure; Copilot says why
        assert_eq!(u.codex.lane.fails, 1);
        assert_eq!(u.codex.lane.hold_until, Some(at("2026-10-20 12:17:00")));
        assert_eq!(u.antigravity.fails, 1);
        assert_eq!(u.antigravity.hold_until, Some(at("2026-10-20 12:17:00")));
        assert_eq!(
            u.copilot.why.as_deref(),
            Some("helper step ran past 30000 ms")
        );
        // Claude's last figure kept, held 2 minutes as any failure
        assert!(u.claude.live.is_some());
        assert_eq!(u.claude.hold_kind, Some(Hold::Backoff));
        assert_eq!(u.claude.hold_until, Some(at("2026-10-20 12:17:00")));
        let s = u.shown(later, ON, kst());
        assert_eq!(s.adopted.live[0]["status"], "12:00, retry 12:17");
        assert_eq!(s.why, "helper step ran past 30000 ms");
    }

    #[test]
    fn none_is_asked_with_the_flags_off() {
        let mut u = UsageAsk::default();
        let now = at("2026-10-20 12:00:00");
        assert!(!u.due(now, ON.off(), true, true, None, kst()).any());
        u.request(now, ON.off(), &mut UsageCache::default());
        assert_eq!(u.note(now, kst()).as_deref(), Some("live usage off"));
    }

    #[test]
    fn a_refresh_that_waits_for_the_lane_says_asking_from_its_ask() {
        let mut u = UsageAsk::default();
        let claude_only = Cfg {
            codex: false,
            copilot: false,
            antigravity: false,
            ..ON
        };
        let now = at("2026-10-20 12:00:00");
        let first = u.due(now, claude_only, false, false, None, kst());
        u.take(
            now,
            claude_only,
            first,
            &Ok(answer(40.0)),
            "C:/x",
            || 0,
            kst(),
        );
        // taken while another provider's ask holds the lane: no Claude ask
        // yet, but the icon turns and the line says so
        let click = at("2026-10-20 12:01:00");
        u.request(click, claude_only, &mut UsageCache::default());
        assert!(!u.claude.out);
        assert!(u.spin(click));
        assert_eq!(u.note(click, kst()).as_deref(), Some("asking..."));
        // the lane free 25 s on: asked then, its 30 s from there
        let free = at("2026-10-20 12:01:25");
        assert!(u.due(free, claude_only, false, false, None, kst()).claude);
        let late = at("2026-10-20 12:01:40");
        assert_eq!(u.note(late, kst()).as_deref(), Some("asking..."));
        let ask = Ask {
            claude: true,
            ..Ask::default()
        };
        u.take(
            late,
            claude_only,
            ask,
            &Ok(answer(41.0)),
            "C:/x",
            || 0,
            kst(),
        );
        assert_eq!(u.note(late, kst()).as_deref(), Some("checked 12:01:40"));
        assert!(!u.spin(late));
    }

    #[test]
    fn a_login_renewed_while_the_ask_is_out_lifts_its_refusal() {
        let mut u = UsageAsk::default();
        let claude_only = Cfg {
            codex: false,
            copilot: false,
            antigravity: false,
            ..ON
        };
        // the pass that asks, with the login as it is
        let now = at("2026-10-20 12:00:00");
        u.relogin(now, claude_only, || 1);
        let ask = u.due(now, claude_only, false, false, None, kst());
        assert!(ask.claude);
        // Claude Code renews it while the ask is out
        u.relogin(at("2026-10-20 12:00:05"), claude_only, || 2);
        let done = at("2026-10-20 12:00:10");
        let got = Ok(
            json!({ "claude": { "ok": false, "status": 401, "windows": [],
            "why": "refused", "retryAfter": null, "auth": true },
            "copilot": null, "codex": null, "antigravity": null }),
        );
        u.take(done, claude_only, ask, &got, "C:/x", || 2, kst());
        assert_eq!(u.claude.hold_kind, Some(Hold::Auth));
        // the next pass lifts the hold, and the ask comes at its own
        // interval (a chat working), not in 600 s
        let next = at("2026-10-20 12:00:11");
        u.relogin(next, claude_only, || 2);
        assert_eq!(u.claude.hold_until, Some(next));
        let again = at("2026-10-20 12:05:00");
        u.relogin(again, claude_only, || 2);
        assert!(u.due(again, claude_only, true, false, None, kst()).claude);
        // refused again with the renewed one: that hold stands
        u.take(again, claude_only, ask, &got, "C:/x", || 2, kst());
        let later = at("2026-10-20 12:10:00");
        u.relogin(later, claude_only, || 2);
        assert!(!u.due(later, claude_only, true, false, None, kst()).claude);
    }

    #[test]
    fn a_retry_after_of_millennia_holds_a_year() {
        let mut u = UsageAsk::default();
        let now = at("2026-10-20 12:00:00");
        let ask = u.due(now, ON, false, false, None, kst());
        let got = Ok(
            json!({ "claude": { "ok": false, "status": 429, "windows": [],
            "why": "the usage endpoint answered 429", "retryAfter": 9.2e11, "auth": false },
            "copilot": null, "codex": null, "antigravity": null }),
        );
        u.take(now, ON, ask, &got, "C:/x", || 0, kst());
        assert_eq!(u.claude.hold_kind, Some(Hold::Server));
        assert_eq!(u.claude.hold_until, Some(add(now, WAIT_MAX)));
        assert!(u.shown(now, ON, kst()).hold.is_i64());
    }
}
