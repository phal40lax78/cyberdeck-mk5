// The events the skin's lines are said about (docs/skin-pack.md, section
// 2: the engine's triggers), read by comparing each snapshot with the one
// before - the prototype's skSnap and skWatch (the private prototype,
// kept local), ported for what overlay.json can say. The line picker (pick.rs)
// paces them and picks the words.
//
// What a row says: its status, since when (its `since`), a waiting row's
// detail (the registry's waitingFor), a cut-off's stop (limit, overloaded,
// oom, crash, restart, as the row has it) and reset, and a job's seq.
// The header says the usage windows and the reload asks. From those:
//
// - start, queue, resume: a row goes to work - from a queued job (its seq
//   queued at the last look), from a cut-off, else from anything;
// - m5, m20, m30: a row at work that long, each once, the longest only;
// - wait, perm, ques: a row goes waiting (a job to needs-input); perm when
//   the detail says permission, ques when it says question; one re-nag 10
//   minutes on, as wait or perm;
// - done: a row at work goes idle, unless its provider is at a limit (the
//   limit cut it, and the cut-off scan says so a pass later);
// - cut, o529, crash, restart: a row goes cut off, by its stop; a cut once
//   per provider and reset, cuts in one look coalesced; a crash (out of
//   memory too) or a restart once per chat, one restart's chats coalesced;
// - allidle: nothing at work or waiting for 5 minutes, once a stretch (not
//   the one underway as the panel starts);
// - u75, u90, reset: a usage window passes one of the user's thresholds
//   (config usage.at, 90 by default) - u90 the highest, u75 any lower one -
//   each once a window, only the highest crossed in one look, never at a
//   limit; reset when any window seen before rolls over (its reset moves
//   on);
// - weekly: the week window passes a new 5% step (WEEK_STEP), once a step
//   and not at a limit; the dialog's weekly talk, not a line (app.rs);
// - reload: a reload ask comes up; one re-nag 30 minutes on;
// - taskdone, taskfail: a VS Code task ended, by its exit code (the slot
//   {code}), once each; the only thing said of a task, which is no chat;
// - tokfirst, tokheavy, tokday: the host's token sums (header.tokens, new,
//   no PowerShell original; absent under the PowerShell host and until its
//   first sum): the local day's first counted turn; today reaching twice the
//   mean of the week's other days; the day gone, from the last figures held
//   for it. Each once a local day, said in figures the slots carry (Ev.slots)
//   and only when the sums have them. A cost is Anthropic's list price for
//   the same tokens, a comparison and never a bill: the lines say so.
//
// The first snapshot is the baseline: what is on screen as the panel
// starts is not news. Nor is a row new to the panel whose state began over
// 10 minutes ago (STALE_MS): the host's cut-off scan finds old cut-offs
// a minute after it starts. Same-kind events of one look become one with
// a count (COAL). Pure: the time comes in, the clock is never read.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use serde_json::Value;

use crate::clock::{self, ms_of};
use crate::model::{eq, get, is_in, list, n, s, t};
use crate::talk::{Period, Vars, count_words, money, period};

pub const MIN: i64 = 60_000;
/// The week window's talk comes at every this many percent.
pub const WEEK_STEP: i64 = 5;
/// A row new to the panel whose state began longer ago than this is old
/// news.
pub const STALE_MS: i64 = 10 * MIN;
/// Coalesced: the same event from several chats in one look is one line.
pub const COAL: [&str; 7] = [
    "start", "done", "cut", "resume", "del", "restart", "taskdone",
];
const WORK: [&str; 2] = ["busy", "running"];
const WAIT: [&str; 2] = ["waiting", "needs-input"];
const ACTIVE: [&str; 4] = ["busy", "running", "waiting", "needs-input"];

/// A row as the lines read it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub key: String,
    pub provider: String,
    pub project: String,
    pub title: String,
    /// lower case
    pub status: String,
    pub since: Option<i64>,
    pub detail: String,
    pub stop: String,
    pub resets_at: Option<i64>,
    /// you stopped its last turn yourself, so its end is no finish
    pub stopped: bool,
    /// its job's seq and state, a queued prompt's among them
    pub seq: Option<i64>,
    pub job: String,
}

impl Row {
    pub fn working(&self) -> bool {
        is_in(&self.status, &WORK)
    }

    fn queued(&self) -> bool {
        eq(&self.status, "queued") || eq(&self.job, "queued")
    }
}

/// One usage window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub provider: String,
    pub window: String,
    pub percent: i64,
    pub limited: bool,
    pub resets_at: Option<i64>,
}

/// `header.tokens` as the token events read it: today, the week (the last
/// 7x24 hours, today in it) and the tokens of the 7x24 before.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tokens {
    pub today: Period,
    pub week: Period,
    pub last_week: i64,
}

/// The snapshot as the lines read it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub rows: Vec<Row>,
    /// the VS Code tasks that ended and are not read yet, with their exit
    /// codes: no chats, so in no count
    pub tasks: Vec<(Row, i64)>,
    pub usage: Vec<Usage>,
    pub reloads: usize,
    /// the first reload ask's window, "VS Code" where it names none: the
    /// reload line's {window} (a usage window's label otherwise, pick.rs)
    pub reload_window: String,
    /// none under the PowerShell host and until the host's first sum
    pub tokens: Option<Tokens>,
    /// the last time a chat was at work (Watch), for {hours}
    pub last_work: i64,
    /// the usage thresholds the user set (config usage.at, the snapshot's
    /// config.usageAt), ascending; [90] where it says none
    pub usage_at: Vec<i64>,
}

/// `config.usageAt` as the lines read it: whole percents from 1 to 99,
/// sorted and without repeats, from a list or a lone number; anything else
/// (missing, empty, bad) is the default, 90.
fn usage_at_of(snap: &Value) -> Vec<i64> {
    let at = get(snap, "config").and_then(|c| get(c, "usageAt"));
    let items: Vec<&Value> = match at {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v) => vec![v],
        None => Vec::new(),
    };
    let mut out: Vec<i64> = Vec::new();
    for v in items {
        match v.as_i64() {
            Some(p) if (1..=99).contains(&p) => out.push(p),
            _ => return vec![90],
        }
    }
    out.sort_unstable();
    out.dedup();
    if out.is_empty() { vec![90] } else { out }
}

/// The highest threshold in `at` that `pct` has reached, 0 for none.
fn passed(at: &[i64], pct: i64) -> i64 {
    at.iter().copied().rfind(|&t| pct >= t).unwrap_or(0)
}

impl Look {
    pub fn of(snap: &Value) -> Look {
        let row = |r: &Value| {
            let job = get(r, "job").filter(|j| j.is_object());
            Row {
                key: s(r, "key"),
                provider: s(r, "provider"),
                project: s(r, "project"),
                title: s(r, "title"),
                status: s(r, "status").to_lowercase(),
                since: ms_of(get(r, "since")),
                detail: s(r, "detail"),
                stop: s(r, "stop").to_lowercase(),
                resets_at: ms_of(get(r, "resetsAt")),
                stopped: t(r, "stoppedByHand"),
                seq: job.and_then(|j| ms_of(get(j, "seq"))),
                job: job.map_or(String::new(), |j| s(j, "state").to_lowercase()),
            }
        };
        // a VS Code task is no chat: only its end is spoken of
        let (tasks, chats): (Vec<&Value>, Vec<&Value>) = list(snap, "rows")
            .into_iter()
            .partition(|r| crate::model::row_task(r));
        let rows = chats.into_iter().map(row).collect();
        let tasks = tasks
            .into_iter()
            .filter(|r| crate::model::task_ended(r))
            .map(|r| (row(r), n(r, "exitCode")))
            .collect();
        let usage = get(snap, "header").map_or_else(Vec::new, |h| {
            list(h, "usage")
                .iter()
                .flat_map(|u| {
                    let p = s(u, "provider");
                    list(u, "windows").into_iter().map(move |w| Usage {
                        provider: p.clone(),
                        window: s(w, "label"),
                        percent: n(w, "percent"),
                        limited: t(w, "limited"),
                        resets_at: ms_of(get(w, "resetsAt")),
                    })
                })
                .collect()
        });
        let asks = get(snap, "header").map_or_else(Vec::new, |h| list(h, "reload"));
        let reloads = asks.len();
        let reload_window = asks
            .first()
            .map(|a| s(a, "window"))
            .filter(|w| !w.is_empty())
            .unwrap_or_else(|| "VS Code".into());
        let tokens = get(snap, "header")
            .and_then(|h| get(h, "tokens"))
            .filter(|t| t.is_object())
            .and_then(|t| {
                Some(Tokens {
                    today: period(t, "today")?,
                    week: period(t, "week")?,
                    last_week: period(t, "lastWeek").map_or(0, |l| l.tokens),
                })
            });
        Look {
            rows,
            tasks,
            usage,
            reloads,
            reload_window,
            tokens,
            last_work: 0,
            usage_at: usage_at_of(snap),
        }
    }

    pub fn working(&self) -> usize {
        self.rows.iter().filter(|r| r.working()).count()
    }

    /// A row at work or waiting on the user: not all idle.
    fn active(&self) -> bool {
        self.rows.iter().any(|r| is_in(&r.status, &ACTIVE))
    }

    /// Rows neither at work nor waiting on the user: the morning line's
    /// {count}.
    pub fn idle(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| !is_in(&r.status, &ACTIVE))
            .count()
    }

    pub fn waiting(&self) -> usize {
        self.rows.iter().filter(|r| is_in(&r.status, &WAIT)).count()
    }

    /// A provider's window at its limit, else its first: the one a cut-off
    /// is about.
    pub fn usage_of(&self, provider: &str) -> Option<&Usage> {
        let of = || self.usage.iter().filter(|u| eq(&u.provider, provider));
        of().find(|u| u.limited).or_else(|| of().next())
    }

    fn limited(&self, provider: &str) -> bool {
        self.usage
            .iter()
            .any(|u| u.limited && eq(&u.provider, provider))
    }

    /// Whether the chat of `r`, whose status was `was`, has finished: not
    /// stopped by you, nor cut by its provider's limit.
    pub fn finished(&self, was: Option<&str>, r: &Row) -> bool {
        r.status == "idle"
            && was.is_some_and(|s| is_in(s, &ACTIVE))
            && !r.stopped
            && !self.limited(&r.provider)
    }
}

/// An event: its id, the chat or usage window it is about, how many it
/// stands for (COAL), and the slots it fills itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ev {
    pub id: &'static str,
    pub chat: Option<Row>,
    pub usage: Option<Usage>,
    pub count: u32,
    /// {count} where it is not the coalesced count: chats queued
    pub n: Option<i64>,
    pub minutes: Option<i64>,
    pub hours: Option<i64>,
    pub renag: bool,
    /// the user's own doing - a poke, a drag, a return - not the desk's:
    /// no 45 s gap before it (pick::Engine::pump)
    pub user: bool,
    /// said now, past the gates: three quick pokes (app/pointer.rs Pokes)
    pub force: bool,
    /// a demo's `fire` (app/demo.rs): forced, and past the day cap too,
    /// which it leaves as it was, so a take spends none of the real day's
    pub demo: bool,
    /// the figures a token event says (token_slots); a slot is here only
    /// where the sums have it
    pub slots: Vars,
}

/// The back line's hours: the user's input now at `last` after none since
/// `prev` (epoch ms; 0 for never looked) - 2 hours away or more, rounded,
/// with no chat at work to have kept the desk busy. None otherwise.
pub fn away_hours(prev: i64, last: i64, working: usize) -> Option<i64> {
    let gap = last - prev;
    (prev > 0 && working == 0 && gap >= 120 * MIN)
        .then(|| (gap as f64 / (60 * MIN) as f64).round() as i64)
}

fn ev(id: &'static str) -> Ev {
    Ev {
        id,
        count: 1,
        ..Ev::default()
    }
}

fn about(id: &'static str, r: &Row) -> Ev {
    Ev {
        chat: Some(r.clone()),
        ..ev(id)
    }
}

/// A chat deleted from the panel, about the row of the snapshot as it stood
/// at the click. The user's own doing (no 45 s gap before it), said from the
/// click, not from the host's answer: a delete the host refuses or does not
/// finish comes back as its warn, which replaces the line on the slot.
pub fn deleted(r: &Value) -> Ev {
    Ev {
        chat: Some(Row {
            key: s(r, "key"),
            provider: s(r, "provider"),
            project: s(r, "project"),
            title: s(r, "title"),
            ..Row::default()
        }),
        user: true,
        ..ev("del")
    }
}

/// A VS Code task's end, about its row: how it went by its exit code.
pub fn task_ended(r: &Row, code: i64) -> Ev {
    Ev {
        slots: Vars::from([("code", code.to_string())]),
        ..about(if code == 0 { "taskdone" } else { "taskfail" }, r)
    }
}

#[derive(Clone, Debug)]
struct Seen {
    status: String,
    since: Option<i64>,
}

#[derive(Clone, Debug, Default)]
struct Win {
    win: Option<i64>,
    /// the highest threshold passed this window, 0 for none
    top: i64,
    /// the week's last step said, percent / WEEK_STEP
    step: i64,
}

/// What skWatch remembers between looks.
#[derive(Debug, Default)]
pub struct Watch {
    seen: Option<BTreeMap<String, Seen>>,
    /// the ended VS Code tasks of the last look, by key
    ended: BTreeSet<String>,
    /// the queued seqs at the last look
    queued: BTreeSet<i64>,
    /// per row at work, by key@since: m5, m20, m30 said
    jobs: BTreeMap<String, [bool; 3]>,
    /// per row waiting, by key@since: since when, re-nagged
    waits: BTreeMap<String, (i64, bool)>,
    uw: BTreeMap<String, Win>,
    cut_key: BTreeMap<String, i64>,
    crashed: BTreeSet<String>,
    reload_at: Option<i64>,
    reload_nag: bool,
    idle_since: Option<i64>,
    idle_said: bool,
    last_work: i64,
    /// the token events' memory, none until a look has header.tokens
    tok: Option<TokDay>,
}

/// The token events' memory of one local day.
#[derive(Debug)]
struct TokDay {
    day: NaiveDate,
    /// the last figures held for the day
    today: Period,
    /// tokfirst and tokheavy said, or no longer news
    first: bool,
    heavy: bool,
}

/// `times` of tokheavy: today against the mean day of the rest of the
/// week, `(week - today) / 6`; none under twice it, or with no rest (base 0).
/// In whole tokens: today >= 2 * rest / 6 is today * 3 >= rest.
fn heavy_times(t: &Tokens) -> Option<f64> {
    let rest = t.week.tokens - t.today.tokens;
    (rest > 0 && t.today.tokens * 3 >= rest).then(|| t.today.tokens as f64 * 6.0 / rest as f64)
}

/// The slots of a token event, the figures worded as talk.rs words them,
/// each only where the sums have it: tokfirst the week's tokens and cost and,
/// with a week before, `last`, `change` (whole percent, cut) and `trend`
/// (`up 12%`, `down 8%`, `level` under 5%); tokheavy today's tokens and cost
/// and `times`; tokday the day's tokens, turns and cost, from `t.today`.
pub fn token_slots(id: &str, t: &Tokens) -> Vars {
    let mut v = Vars::new();
    let (name, period, cost) = match id {
        "tokfirst" => ("tokens_week", &t.week, "cost_week"),
        "tokheavy" => ("tokens_today", &t.today, "cost_today"),
        "tokday" => ("tokens_day", &t.today, "cost_day"),
        _ => return v,
    };
    // a zero is no figure: a period of no tokens or of cost 0 (a free or
    // unpriced model) has no slot, and the line that names it is out of the draw
    if period.tokens > 0 {
        v.insert(name, count_words(period.tokens));
    }
    if let Some(c) = period.cost.filter(|c| *c > 0.0) {
        v.insert(cost, money(c));
    }
    match id {
        "tokfirst" if t.last_week > 0 => {
            let last = t.last_week as u64;
            let diff = t.week.tokens.abs_diff(t.last_week);
            let change = diff * 100 / last;
            v.insert("last", count_words(t.last_week));
            v.insert("change", change.to_string());
            let trend = match (diff * 20 >= last, t.week.tokens > t.last_week) {
                (true, true) => format!("up {change}%"),
                (true, false) => format!("down {change}%"),
                (false, _) => "level".into(),
            };
            v.insert("trend", trend);
        }
        "tokheavy" => {
            if let Some(x) = heavy_times(t) {
                v.insert("times", format!("{x:.1}"));
            }
        }
        "tokday" => {
            v.insert("turns_day", t.today.turns.to_string());
        }
        _ => {}
    }
    v
}

fn token_ev(id: &'static str, t: &Tokens) -> Ev {
    Ev {
        slots: token_slots(id, t),
        ..ev(id)
    }
}

fn job_key(r: &Row) -> String {
    format!(
        "{}@{}",
        r.key,
        r.since.map_or(String::new(), |s| s.to_string())
    )
}

fn flags(el: i64) -> [bool; 3] {
    [el >= 5 * MIN, el >= 20 * MIN, el >= 30 * MIN]
}

/// The hours of a window by its label ("5h"), for {hours}.
fn hours_of(label: &str) -> Option<i64> {
    label.strip_suffix('h')?.parse().ok()
}

impl Watch {
    /// The last time a chat was at work.
    pub fn last_work(&self) -> i64 {
        self.last_work
    }

    /// The events from the last look to `look` at `now`, epoch ms. The
    /// first look is the baseline, and says none.
    pub fn diff(&mut self, look: &Look, now: i64) -> Vec<Ev> {
        let Some(seen) = self.seen.take() else {
            self.baseline(look, now);
            return Vec::new();
        };
        let mut evs: Vec<Ev> = Vec::new();
        for r in &look.rows {
            let p = seen.get(&r.key);
            let ps = p.map(|p| p.status.as_str());
            let fresh = p.is_some() || r.since.is_none_or(|s| now - s <= STALE_MS);
            let jk = job_key(r);
            if ps != Some(r.status.as_str()) {
                if r.working() {
                    if fresh {
                        let queued = r.seq.is_some_and(|q| self.queued.contains(&q));
                        if queued {
                            let n = look.rows.iter().filter(|x| x.queued()).count() as i64;
                            evs.push(Ev {
                                n: Some(n),
                                ..about("queue", r)
                            });
                        } else if ps == Some("cutoff") {
                            evs.push(about("resume", r));
                        } else {
                            evs.push(about("start", r));
                        }
                        self.jobs.insert(jk.clone(), [false; 3]);
                    }
                } else if is_in(&r.status, &WAIT) {
                    self.waits.insert(jk.clone(), (now, false));
                    if fresh {
                        evs.push(about(wait_kind(r), r));
                    }
                } else if r.status == "idle" && ps.is_some_and(|s| is_in(s, &ACTIVE)) {
                    if look.finished(ps, r) {
                        let was = p.and_then(|p| p.since);
                        evs.push(Ev {
                            minutes: was
                                .map(|w| ((now - w) as f64 / MIN as f64).round().max(1.0) as i64),
                            ..about("done", r)
                        });
                    }
                } else if r.status == "cutoff" && fresh {
                    match r.stop.as_str() {
                        "overloaded" => evs.push(about("o529", r)),
                        // VS Code going away is no fault of the chat's: its own
                        // lines, not a crash's guesses at a cause
                        stop @ ("oom" | "crash" | "restart") => {
                            if self.crashed.insert(r.key.clone()) {
                                let id = if stop == "restart" {
                                    "restart"
                                } else {
                                    "crash"
                                };
                                evs.push(about(id, r));
                            }
                        }
                        _ => {
                            let k = format!(
                                "{}@{}",
                                r.provider.to_lowercase(),
                                r.resets_at.unwrap_or(0)
                            );
                            if self.cut_key.get(&k).is_none_or(|at| *at == now) {
                                self.cut_key.insert(k, now);
                                evs.push(Ev {
                                    usage: look.usage_of(&r.provider).cloned(),
                                    ..about("cut", r)
                                });
                            }
                        }
                    }
                }
            }
            if r.working() {
                let el = r.since.map_or(0, |s| now - s);
                let f = self.jobs.entry(jk.clone()).or_insert_with(|| flags(el));
                if el >= 30 * MIN && !f[2] {
                    *f = [true; 3];
                    evs.push(Ev {
                        minutes: Some(30),
                        ..about("m30", r)
                    });
                } else if el >= 20 * MIN && !f[1] {
                    f[0] = true;
                    f[1] = true;
                    evs.push(Ev {
                        minutes: Some(20),
                        ..about("m20", r)
                    });
                } else if el >= 5 * MIN && !f[0] {
                    f[0] = true;
                    evs.push(Ev {
                        minutes: Some(5),
                        ..about("m5", r)
                    });
                }
            }
            if is_in(&r.status, &WAIT) {
                let w = self.waits.entry(jk).or_insert((now, false));
                if !w.1 && now - w.0 >= 10 * MIN {
                    w.1 = true;
                    let id = if wait_kind(r) == "perm" {
                        "perm"
                    } else {
                        "wait"
                    };
                    evs.push(Ev {
                        renag: true,
                        minutes: r
                            .since
                            .map(|s| ((now - s) as f64 / MIN as f64).round() as i64),
                        ..about(id, r)
                    });
                }
            }
        }
        for (r, code) in &look.tasks {
            let fresh = r.since.is_none_or(|s| now - s <= STALE_MS);
            if fresh && !self.ended.contains(&r.key) {
                evs.push(task_ended(r, *code));
            }
        }
        self.remember(look);
        for u in &look.usage {
            let f = self.uw.entry(win_key(u)).or_default();
            if f.win != u.resets_at {
                // a window first seen now is not a rollover; nor is a reset
                // that moved later before it came: an unused window (Codex's
                // free month at 0%) reads now + its length at every ask
                if matches!((f.win, u.resets_at), (Some(o), Some(n)) if n > o && now >= o) {
                    evs.push(Ev {
                        usage: Some(u.clone()),
                        hours: hours_of(&u.window),
                        ..ev("reset")
                    });
                }
                *f = Win {
                    win: u.resets_at,
                    top: passed(&look.usage_at, u.percent),
                    step: u.percent / WEEK_STEP,
                };
            }
            // only the highest threshold crossed speaks, as the alert does
            let h = passed(&look.usage_at, u.percent);
            if h > f.top {
                f.top = h;
                if !u.limited {
                    let id = if Some(&h) == look.usage_at.last() {
                        "u90"
                    } else {
                        "u75"
                    };
                    evs.push(Ev {
                        usage: Some(u.clone()),
                        ..ev(id)
                    });
                }
            }
            if u.window == "week" && u.percent / WEEK_STEP > f.step {
                f.step = u.percent / WEEK_STEP;
                if !u.limited {
                    evs.push(Ev {
                        usage: Some(u.clone()),
                        ..ev("weekly")
                    });
                }
            }
        }
        if look.reloads > 0 {
            // {window} the VS Code window asking, not a usage window's label
            let slots = Vars::from([("window", look.reload_window.clone())]);
            match self.reload_at {
                None => {
                    self.reload_at = Some(now);
                    self.reload_nag = false;
                    evs.push(Ev {
                        minutes: Some(1),
                        slots,
                        ..ev("reload")
                    });
                }
                Some(at) if !self.reload_nag && now - at >= 30 * MIN => {
                    self.reload_nag = true;
                    evs.push(Ev {
                        minutes: Some(30),
                        renag: true,
                        slots,
                        ..ev("reload")
                    });
                }
                _ => {}
            }
        } else {
            self.reload_at = None;
        }
        self.token_events(look, now, &mut evs);
        if look.active() {
            self.idle_since = None;
            self.idle_said = false;
            self.last_work = now;
        } else {
            let since = *self.idle_since.get_or_insert(now);
            if !self.idle_said && now - since >= 5 * MIN {
                self.idle_said = true;
                evs.push(ev("allidle"));
            }
        }
        // same-kind events of one look, across chats, become one with a count
        let mut out: Vec<Ev> = Vec::new();
        for e in evs {
            match out
                .iter_mut()
                .find(|x| x.id == e.id && COAL.contains(&e.id))
            {
                Some(g) => g.count += 1,
                None => out.push(e),
            }
        }
        out
    }

    /// tokfirst, tokheavy and tokday from the token sums. The local day is
    /// the wall clock's date at `now` (clock::local_wall, as pick.rs's
    /// day caps take it). The first sums seen only set the memory: what the
    /// day already holds as the panel starts is not news. No sums, no events,
    /// and the memory is kept.
    fn token_events(&mut self, look: &Look, now: i64, evs: &mut Vec<Ev>) {
        let Some(t) = &look.tokens else {
            return;
        };
        let day = clock::local_wall(now).date();
        let heavy = heavy_times(t).is_some();
        let Some(mut m) = self.tok.take() else {
            self.tok = Some(TokDay {
                day,
                today: t.today.clone(),
                first: t.today.turns > 0,
                heavy,
            });
            return;
        };
        if m.day != day {
            // the day gone, from the last figures held for it, when it was
            // the day before and had turns; a longer gap was not watched
            if m.day.succ_opt() == Some(day) && m.today.turns > 0 {
                let gone = Tokens {
                    today: m.today.clone(),
                    ..Tokens::default()
                };
                evs.push(token_ev("tokday", &gone));
            }
            m = TokDay {
                day,
                today: Period::default(),
                first: false,
                heavy: false,
            };
        }
        if t.today.turns > 0 && !m.first {
            m.first = true;
            evs.push(token_ev("tokfirst", t));
        }
        if heavy && !m.heavy {
            m.heavy = true;
            evs.push(token_ev("tokheavy", t));
        }
        m.today = t.today.clone();
        self.tok = Some(m);
    }

    /// skSnap: what is on screen now is not news.
    fn baseline(&mut self, look: &Look, now: i64) {
        self.token_events(look, now, &mut Vec::new());
        for r in &look.rows {
            let el = r.since.map_or(0, |s| now - s);
            if r.working() {
                self.jobs.insert(job_key(r), flags(el));
            }
            if is_in(&r.status, &WAIT) {
                self.waits.insert(job_key(r), (now, false));
            }
        }
        for u in &look.usage {
            self.uw.insert(
                win_key(u),
                Win {
                    win: u.resets_at,
                    top: if u.limited {
                        look.usage_at.last().copied().unwrap_or(0)
                    } else {
                        passed(&look.usage_at, u.percent)
                    },
                    step: u.percent / WEEK_STEP,
                },
            );
        }
        self.reload_at = (look.reloads > 0).then_some(now);
        self.idle_since = (!look.active()).then_some(now);
        // a stretch underway as the panel starts is not news
        self.idle_said = !look.active();
        self.last_work = now;
        self.remember(look);
    }

    fn remember(&mut self, look: &Look) {
        self.seen = Some(
            look.rows
                .iter()
                .map(|r| {
                    (
                        r.key.clone(),
                        Seen {
                            status: r.status.clone(),
                            since: r.since,
                        },
                    )
                })
                .collect(),
        );
        self.ended = look.tasks.iter().map(|(r, _)| r.key.clone()).collect();
        self.queued = look
            .rows
            .iter()
            .filter(|r| r.queued())
            .filter_map(|r| r.seq)
            .collect();
    }
}

fn win_key(u: &Usage) -> String {
    format!("{}/{}", u.provider.to_lowercase(), u.window)
}

/// What a waiting row waits for, as the registry's waitingFor says it:
/// permission, a question, else input.
fn wait_kind(r: &Row) -> &'static str {
    let d = r.detail.to_lowercase();
    if d.contains("permission") {
        "perm"
    } else if d.contains("question") {
        "ques"
    } else {
        "wait"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const T0: i64 = 1_800_000_000_000;

    fn row(key: &str, status: &str, since: i64) -> Value {
        json!({ "key": key, "provider": "claude", "project": "proj", "title": key, "status": status, "since": since })
    }

    fn snap(rows: Vec<Value>) -> Value {
        json!({ "schema": 1, "header": { "usage": [], "reload": [] }, "rows": rows })
    }

    fn ids(evs: &[Ev]) -> Vec<String> {
        evs.iter()
            .map(|e| {
                if e.count > 1 {
                    format!("{}*{}", e.id, e.count)
                } else {
                    e.id.to_string()
                }
            })
            .collect()
    }

    fn look(v: &Value) -> Look {
        Look::of(v)
    }

    /// A VS Code task is no chat of a look's; its end is an event, once,
    /// and no news at the first look or 10 minutes on.
    #[test]
    fn a_vscode_task_speaks_only_as_it_ends() {
        let task = |id: i64, status: &str, code: Option<i64>| {
            let mut t = row(&format!("t:7:{id}"), status, T0);
            t["kind"] = json!("task");
            t["exitCode"] = json!(code);
            t
        };
        let l = look(&snap(vec![task(1, "running", None)]));
        assert!(l.rows.is_empty() && l.tasks.is_empty());
        assert_eq!(look(&snap(vec![row("s:1", "busy", T0)])).rows.len(), 1);

        let runs = snap(vec![task(1, "running", None), task(2, "running", None)]);
        let done = snap(vec![task(1, "idle", Some(0)), task(2, "running", None)]);
        let both = snap(vec![task(1, "idle", Some(0)), task(2, "cutoff", Some(3))]);
        let mut w = Watch::default();
        assert!(w.diff(&look(&runs), T0).is_empty());
        assert_eq!(ids(&w.diff(&look(&done), T0 + 1000)), ["taskdone"]);
        let e = w.diff(&look(&both), T0 + 2000);
        assert_eq!(ids(&e), ["taskfail"]);
        assert_eq!(e[0].slots["code"], "3");
        assert_eq!(e[0].chat.as_ref().unwrap().title, "t:7:2");
        assert!(w.diff(&look(&both), T0 + 3000).is_empty());
        assert!(Watch::default().diff(&look(&both), T0).is_empty());
        let mut w = Watch::default();
        w.diff(&look(&runs), T0);
        assert!(w.diff(&look(&both), T0 + STALE_MS + 1).is_empty());
        let mut w = Watch::default();
        w.diff(&look(&runs), T0);
        let two = snap(vec![task(1, "idle", Some(0)), task(2, "idle", Some(0))]);
        assert_eq!(ids(&w.diff(&look(&two), T0 + 1000)), ["taskdone*2"]);
    }

    /// Every case of overlay-events.json: the rows PowerShell made for the
    /// two passes, the first
    /// a baseline that says nothing, the second the events the file says.
    #[test]
    fn every_events_vector_says_its_events() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../vectors/overlay-events.json"
        );
        let file: Value =
            serde_json::from_str(&std::fs::read_to_string(path).expect("overlay-events.json"))
                .unwrap();
        let cases = file["cases"].as_array().unwrap();
        assert!(cases.len() >= 13, "cases: {}", cases.len());
        let mut bad = Vec::new();
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let rows = |side: &str| {
                let rs: Vec<Value> = c["expect"][side]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| {
                        let mut r = r.clone();
                        r["provider"] = json!("claude");
                        if let Some(q) = r["seq"].as_i64() {
                            r["job"] = json!({ "seq": q, "state": if r["status"] == "queued" { "queued" } else { "running" } });
                        }
                        r
                    })
                    .collect();
                snap(rs)
            };
            let mut w = Watch::default();
            let at = |side: &str| c["input"][side]["now"].as_i64().unwrap();
            let first = w.diff(&look(&rows("before")), at("before"));
            let got = ids(&w.diff(&look(&rows("after")), at("after")));
            let want: Vec<String> = c["expect"]["events"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_str().unwrap().to_string())
                .collect();
            if !first.is_empty() || got != want {
                bad.push(format!("{name}: {first:?} then {got:?}, want {want:?}"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// The morning line's {count}: the rows neither at work nor waiting.
    #[test]
    fn idle_counts_the_rows_not_at_work_or_waiting() {
        let l = look(&snap(vec![
            row("s:1", "idle", T0),
            row("s:2", "busy", T0),
            row("s:3", "waiting", T0),
            row("s:4", "done", T0),
        ]));
        assert_eq!(l.idle(), 2);
    }

    /// A job at work 5, 20 and 30 minutes: each said once, the longest due
    /// only; a job the panel met at 25 minutes says only m30.
    #[test]
    fn a_long_job_is_told_at_5_20_and_30_minutes() {
        let mut w = Watch::default();
        w.diff(&look(&snap(vec![row("s:1", "idle", T0 - MIN)])), T0);
        let busy = snap(vec![row("s:1", "busy", T0)]);
        assert_eq!(ids(&w.diff(&look(&busy), T0)), ["start"]);
        assert!(w.diff(&look(&busy), T0 + 5 * MIN - 1).is_empty());
        assert_eq!(ids(&w.diff(&look(&busy), T0 + 5 * MIN)), ["m5"]);
        assert!(w.diff(&look(&busy), T0 + 6 * MIN).is_empty());
        let e = w.diff(&look(&busy), T0 + 31 * MIN);
        assert_eq!(ids(&e), ["m30"], "past 20 and 30 at once: 30 alone");
        assert_eq!(e[0].minutes, Some(30));
        assert!(w.diff(&look(&busy), T0 + 40 * MIN).is_empty());
        let mut w = Watch::default();
        w.diff(&look(&snap(vec![row("s:2", "busy", T0 - 25 * MIN)])), T0);
        assert!(
            w.diff(
                &look(&snap(vec![row("s:2", "busy", T0 - 25 * MIN)])),
                T0 + 1000
            )
            .is_empty()
        );
        assert_eq!(
            ids(&w.diff(
                &look(&snap(vec![row("s:2", "busy", T0 - 25 * MIN)])),
                T0 + 5 * MIN
            )),
            ["m30"]
        );
    }

    /// A wait re-nags once, 10 minutes on: a permission as perm, the rest
    /// as wait.
    #[test]
    fn a_wait_renags_once_after_10_minutes() {
        let mut w = Watch::default();
        w.diff(&look(&snap(vec![row("s:1", "busy", T0)])), T0);
        let mut r = row("s:1", "waiting", T0 + 1000);
        r["detail"] = json!("permission");
        let s1 = snap(vec![r]);
        assert_eq!(ids(&w.diff(&look(&s1), T0 + 1000)), ["perm"]);
        assert!(w.diff(&look(&s1), T0 + 1000 + 10 * MIN - 1).is_empty());
        let e = w.diff(&look(&s1), T0 + 1000 + 10 * MIN);
        assert_eq!(ids(&e), ["perm"]);
        assert!(e[0].renag);
        assert_eq!(e[0].minutes, Some(10));
        assert!(w.diff(&look(&s1), T0 + 30 * MIN).is_empty(), "once");
        let mut q = row("s:2", "waiting", T0 + 2000);
        q["detail"] = json!("a question");
        let mut w = Watch::default();
        w.diff(&look(&snap(vec![])), T0);
        assert_eq!(ids(&w.diff(&look(&snap(vec![q])), T0 + 2000)), ["ques"]);
    }

    /// A finish at a limit is not done: the limit cut it. Two at once are
    /// one done of two.
    #[test]
    fn a_finish_at_a_limit_is_not_done() {
        let mut w = Watch::default();
        let busy = snap(vec![row("s:1", "busy", T0), row("s:2", "busy", T0)]);
        w.diff(&look(&busy), T0);
        let mut idle = snap(vec![
            row("s:1", "idle", T0 + 1000),
            row("s:2", "idle", T0 + 1000),
        ]);
        assert_eq!(ids(&w.diff(&look(&idle), T0 + 2 * MIN)), ["done*2"]);
        let mut w = Watch::default();
        w.diff(&look(&busy), T0);
        idle["header"]["usage"] = json!([{ "provider": "Claude", "windows": [{ "label": "5h", "percent": 100, "limited": true, "resetsAt": T0 + 60 * MIN }] }]);
        assert!(!ids(&w.diff(&look(&idle), T0 + 2 * MIN)).contains(&"done".to_string()));
    }

    /// A turn you stopped yourself is not done; one beside it that finished
    /// is, alone.
    #[test]
    fn a_turn_you_stopped_is_not_done() {
        let busy = snap(vec![row("s:1", "busy", T0), row("s:2", "busy", T0)]);
        let mut cut = row("s:1", "idle", T0 + MIN);
        cut["stoppedByHand"] = json!(true);
        let mut w = Watch::default();
        w.diff(&look(&busy), T0);
        let one = snap(vec![cut.clone(), row("s:2", "busy", T0)]);
        assert!(ids(&w.diff(&look(&one), T0 + MIN)).is_empty());
        let mut w = Watch::default();
        w.diff(&look(&busy), T0);
        let both = snap(vec![cut, row("s:2", "idle", T0 + MIN)]);
        let e = w.diff(&look(&both), T0 + MIN);
        assert_eq!(ids(&e), ["done"]);
        assert_eq!(e[0].chat.as_ref().unwrap().title, "s:2");
    }

    /// Two chats cut at one reset, in two looks: one cut, of the first; a
    /// cut at the next reset is said again.
    #[test]
    fn a_cut_is_said_once_a_reset() {
        let mut w = Watch::default();
        w.diff(
            &look(&snap(vec![row("s:1", "busy", T0), row("s:2", "busy", T0)])),
            T0,
        );
        let cut = |key: &str, at: i64, reset: i64| {
            let mut r = row(key, "cutoff", at);
            r["stop"] = json!("limit");
            r["resetsAt"] = json!(reset);
            r
        };
        let r1 = T0 + 60 * MIN;
        let e = w.diff(
            &look(&snap(vec![
                cut("s:1", T0 + 1000, r1),
                row("s:2", "busy", T0),
            ])),
            T0 + 1000,
        );
        assert_eq!(ids(&e), ["cut"]);
        assert_eq!(e[0].chat.as_ref().unwrap().key, "s:1");
        let e = w.diff(
            &look(&snap(vec![
                cut("s:1", T0 + 1000, r1),
                cut("s:2", T0 + 2000, r1),
            ])),
            T0 + 2000,
        );
        assert!(e.is_empty(), "{e:?}");
        let mut w = Watch::default();
        w.diff(
            &look(&snap(vec![row("s:1", "busy", T0), row("s:2", "busy", T0)])),
            T0,
        );
        let e = w.diff(
            &look(&snap(vec![
                cut("s:1", T0 + 1000, r1),
                cut("s:2", T0 + 1000, r1),
            ])),
            T0 + 1000,
        );
        assert_eq!(ids(&e), ["cut*2"], "one look: coalesced");
    }

    /// One VS Code restart under two chats is one restart line, not two and
    /// not a crash; a crash and a restart in one look stay apart.
    #[test]
    fn a_restart_is_one_line_and_no_crash() {
        let stopped = |key: &str, stop: &str| {
            let mut r = row(key, "cutoff", T0 + 1000);
            r["stop"] = json!(stop);
            r
        };
        let after = |a: &str, b: &str| {
            let mut w = Watch::default();
            let busy = snap(vec![row("s:1", "busy", T0), row("s:2", "busy", T0)]);
            w.diff(&look(&busy), T0);
            let cut = snap(vec![stopped("s:1", a), stopped("s:2", b)]);
            ids(&w.diff(&look(&cut), T0 + 1000))
        };
        assert_eq!(after("restart", "restart"), ["restart*2"]);
        assert_eq!(after("crash", "restart"), ["crash", "restart"]);
    }

    /// Usage: 75 then 90 said once a window; at a limit no u90; every
    /// window says reset as it rolls over, with its hours, however full it
    /// got; a window first seen after the baseline, nothing.
    #[test]
    fn usage_says_75_90_and_the_reset() {
        let u = |pct: i64, limited: bool, reset: i64| {
            let mut v = snap(vec![]);
            v["header"]["usage"] = json!([{ "provider": "Claude", "windows": [{ "label": "5h", "percent": pct, "limited": limited, "resetsAt": reset }] }]);
            // the thresholds the lines followed before they followed the config
            v["config"] = json!({ "usageAt": [75, 90] });
            v
        };
        let r1 = T0 + 60 * MIN;
        let mut w = Watch::default();
        w.diff(&look(&u(10, false, r1)), T0);
        assert_eq!(ids(&w.diff(&look(&u(76, false, r1)), T0 + 1)), ["u75"]);
        assert!(w.diff(&look(&u(80, false, r1)), T0 + 2).is_empty());
        let e = w.diff(&look(&u(91, false, r1)), T0 + 3);
        assert_eq!(ids(&e), ["u90"]);
        assert_eq!(e[0].usage.as_ref().unwrap().percent, 91);
        assert!(w.diff(&look(&u(100, true, r1)), T0 + 4).is_empty());
        let e = w.diff(&look(&u(2, false, r1 + 5 * 60 * MIN)), r1 + 1);
        assert_eq!(ids(&e), ["reset"]);
        assert_eq!(e[0].hours, Some(5));
        let mut w = Watch::default();
        w.diff(&look(&u(10, false, r1)), T0);
        assert_eq!(ids(&w.diff(&look(&u(80, false, r1)), T0 + 1)), ["u75"]);
        assert_eq!(
            ids(&w.diff(&look(&u(1, false, r1 + MIN)), r1 + 1)),
            ["reset"],
            "never past 90"
        );
        let mut w = Watch::default();
        w.diff(&look(&snap(vec![])), T0);
        assert!(
            w.diff(&look(&u(10, false, r1)), T0 + 1).is_empty(),
            "a window first seen"
        );
        let mut w = Watch::default();
        w.diff(&look(&u(100, true, r1)), T0);
        assert!(
            w.diff(&look(&u(100, true, r1)), T0 + 1).is_empty(),
            "the baseline's limit"
        );
        assert_eq!(
            ids(&w.diff(&look(&u(0, false, r1 + MIN)), r1 + 1)),
            ["reset"]
        );
        let mut w = Watch::default();
        w.diff(&look(&u(0, false, r1)), T0);
        assert!(
            w.diff(&look(&u(0, false, r1 + 15 * MIN)), T0 + 15 * MIN)
                .is_empty(),
            "a reset that rolls on before it comes"
        );
        assert_eq!(
            ids(&w.diff(&look(&u(0, false, r1 + 6 * 60 * MIN)), r1 + 15 * MIN + 1)),
            ["reset"]
        );
    }

    /// The thresholds are the user's (usage.at): u90 for the highest one,
    /// u75 for any below it; only the highest crossed in one look, once a
    /// window each, nothing at a limit.
    #[test]
    fn usage_lines_follow_the_thresholds_set() {
        let u = |at: Value, pct: i64, limited: bool| {
            let mut v = snap(vec![]);
            v["header"]["usage"] = json!([{ "provider": "Claude", "windows": [{ "label": "5h", "percent": pct, "limited": limited, "resetsAt": T0 + 60 * MIN }] }]);
            v["config"] = json!({ "usageAt": at });
            v
        };
        let at = json!([60, 80, 95]);
        let mut w = Watch::default();
        w.diff(&look(&u(at.clone(), 10, false)), T0);
        assert_eq!(
            ids(&w.diff(&look(&u(at.clone(), 61, false)), T0 + 1)),
            ["u75"]
        );
        assert!(w.diff(&look(&u(at.clone(), 70, false)), T0 + 2).is_empty());
        let e = w.diff(&look(&u(at.clone(), 85, false)), T0 + 3);
        assert_eq!(ids(&e), ["u75"]);
        assert_eq!(e[0].usage.as_ref().unwrap().percent, 85);
        assert!(w.diff(&look(&u(at.clone(), 90, false)), T0 + 4).is_empty());
        assert_eq!(
            ids(&w.diff(&look(&u(at.clone(), 96, false)), T0 + 5)),
            ["u90"]
        );
        assert!(w.diff(&look(&u(at.clone(), 99, false)), T0 + 6).is_empty());
        // a jump past several is the highest one only
        let mut w = Watch::default();
        w.diff(&look(&u(at.clone(), 10, false)), T0);
        assert_eq!(
            ids(&w.diff(&look(&u(at.clone(), 96, false)), T0 + 1)),
            ["u90"]
        );
        // at a limit nothing, and the limit's crossing is not owed after
        let mut w = Watch::default();
        w.diff(&look(&u(at.clone(), 10, false)), T0);
        assert!(w.diff(&look(&u(at.clone(), 100, true)), T0 + 1).is_empty());
        assert!(w.diff(&look(&u(at.clone(), 97, false)), T0 + 2).is_empty());
        // one threshold: the one is the top
        let mut w = Watch::default();
        w.diff(&look(&u(json!([50]), 10, false)), T0);
        assert_eq!(
            ids(&w.diff(&look(&u(json!([50]), 51, false)), T0 + 1)),
            ["u90"]
        );
        // a lone number, as the snapshot may carry one
        let mut w = Watch::default();
        w.diff(&look(&u(json!(50), 10, false)), T0);
        assert_eq!(
            ids(&w.diff(&look(&u(json!(50), 51, false)), T0 + 1)),
            ["u90"]
        );
    }

    /// With no usageAt in the snapshot (the PowerShell host before, a bad
    /// value) the one threshold is 90: 76% is silent.
    #[test]
    fn usage_lines_default_to_90() {
        let u = |pct: i64| {
            let mut v = snap(vec![]);
            v["header"]["usage"] = json!([{ "provider": "Claude", "windows": [{ "label": "5h", "percent": pct, "limited": false, "resetsAt": T0 + 60 * MIN }] }]);
            v
        };
        let mut w = Watch::default();
        w.diff(&look(&u(10)), T0);
        assert!(w.diff(&look(&u(76)), T0 + 1).is_empty());
        assert_eq!(ids(&w.diff(&look(&u(91)), T0 + 2)), ["u90"]);
        for bad in [
            json!([]),
            json!("x"),
            json!([0]),
            json!([100]),
            json!([75, "x"]),
        ] {
            let mut v = u(10);
            v["config"] = json!({ "usageAt": bad });
            assert_eq!(look(&v).usage_at, [90], "{bad}");
        }
        let mut v = u(10);
        v["config"] = json!({ "usageAt": [90, 75, 75] });
        assert_eq!(look(&v).usage_at, [75, 90]);
    }

    /// The week window: weekly at each new 5% step, once a step, several
    /// steps in one look one event; none from the step it is first seen at,
    /// at a limit, after a rollover's own step, or for the 5h window.
    #[test]
    fn the_week_says_weekly_every_5_percent() {
        let u = |label: &str, pct: i64, limited: bool, reset: i64| {
            let mut v = snap(vec![]);
            v["header"]["usage"] = json!([{ "provider": "Claude", "windows": [{ "label": label, "percent": pct, "limited": limited, "resetsAt": reset }] }]);
            v
        };
        let weekly = |e: &[Ev]| e.iter().filter(|e| e.id == "weekly").count();
        let r1 = T0 + 100 * 60 * MIN;
        let mut w = Watch::default();
        w.diff(&look(&u("week", 12, false, r1)), T0);
        assert_eq!(weekly(&w.diff(&look(&u("week", 14, false, r1)), T0 + 1)), 0);
        let e = w.diff(&look(&u("week", 15, false, r1)), T0 + 2);
        assert_eq!(ids(&e), ["weekly"]);
        assert_eq!(e[0].usage.as_ref().unwrap().percent, 15);
        assert_eq!(weekly(&w.diff(&look(&u("week", 19, false, r1)), T0 + 3)), 0);
        assert_eq!(
            weekly(&w.diff(&look(&u("week", 31, false, r1)), T0 + 4)),
            1,
            "two steps, one"
        );
        assert_eq!(weekly(&w.diff(&look(&u("week", 34, false, r1)), T0 + 5)), 0);
        assert_eq!(
            weekly(&w.diff(&look(&u("week", 100, true, r1)), T0 + 6)),
            0,
            "a limit"
        );
        let r2 = r1 + 168 * 60 * MIN;
        assert_eq!(
            weekly(&w.diff(&look(&u("week", 3, false, r2)), r1 + 1)),
            0,
            "a rollover"
        );
        assert_eq!(weekly(&w.diff(&look(&u("week", 5, false, r2)), r1 + 2)), 1);
        let mut w = Watch::default();
        w.diff(&look(&u("5h", 12, false, r1)), T0);
        assert_eq!(
            weekly(&w.diff(&look(&u("5h", 40, false, r1)), T0 + 1)),
            0,
            "not the week"
        );
    }

    /// A reload ask: said as it comes, once more 30 minutes on, then not;
    /// gone and back, said again. Nothing at work 5 minutes: allidle,
    /// once a stretch.
    #[test]
    fn reload_and_allidle() {
        let mut v = snap(vec![row("s:1", "busy", T0)]);
        let mut w = Watch::default();
        w.diff(&look(&v), T0);
        v["header"]["reload"] = json!([{ "pid": 1, "window": "w" }]);
        assert_eq!(ids(&w.diff(&look(&v), T0 + 1)), ["reload"]);
        let e = w.diff(&look(&v), T0 + 1 + 30 * MIN);
        assert!(e.iter().any(|e| e.id == "reload" && e.renag), "{e:?}");
        assert!(!ids(&w.diff(&look(&v), T0 + 90 * MIN)).contains(&"reload".to_string()));
        v["header"]["reload"] = json!([]);
        assert!(w.diff(&look(&v), T0 + 91 * MIN).is_empty());
        v["header"]["reload"] = json!([{ "pid": 1, "window": "w" }]);
        assert_eq!(
            ids(&w.diff(&look(&v), T0 + 92 * MIN)),
            ["reload"],
            "back: again"
        );
        let mut w = Watch::default();
        let idle = snap(vec![row("s:1", "idle", T0)]);
        w.diff(&look(&idle), T0);
        assert!(
            w.diff(&look(&idle), T0 + 60 * MIN).is_empty(),
            "underway at the start"
        );
        let busy = snap(vec![row("s:1", "busy", T0 + 60 * MIN)]);
        assert_eq!(ids(&w.diff(&look(&busy), T0 + 60 * MIN)), ["start"]);
        let idle = snap(vec![row("s:1", "idle", T0 + 61 * MIN)]);
        assert_eq!(ids(&w.diff(&look(&idle), T0 + 61 * MIN)), ["done"]);
        assert!(w.diff(&look(&idle), T0 + 66 * MIN - 1).is_empty());
        assert_eq!(ids(&w.diff(&look(&idle), T0 + 66 * MIN)), ["allidle"]);
        assert!(
            w.diff(&look(&idle), T0 + 120 * MIN).is_empty(),
            "once a stretch"
        );
        assert_eq!(w.last_work(), T0 + 60 * MIN);
    }

    /// Back: input again after 2 hours or more with nothing at work, the
    /// hours rounded; not on the first look, a shorter gap, or a chat at
    /// work.
    #[test]
    fn back_after_two_hours_away() {
        assert_eq!(away_hours(T0, T0 + 120 * MIN, 0), Some(2));
        assert_eq!(away_hours(T0, T0 + 210 * MIN, 0), Some(4));
        assert_eq!(away_hours(T0, T0 + 120 * MIN - 1, 0), None);
        assert_eq!(away_hours(T0, T0 + 180 * MIN, 1), None);
        assert_eq!(away_hours(0, T0, 0), None);
    }

    /// A local noon near T0: an hour on is the same local day, a day on the
    /// next, in whatever zone the test runs.
    fn noon() -> i64 {
        use chrono::Timelike;
        let w = clock::local_wall(T0);
        T0 - i64::from(w.time().num_seconds_from_midnight()) * 1000 + 12 * 60 * MIN
    }

    const DAY: i64 = 24 * 60 * MIN;

    /// header.tokens: today's tokens, turns and cost, the week's tokens
    /// (50 turns, no price) and the week before's tokens.
    fn toks(today: i64, turns: i64, cost: Option<f64>, week: i64, last: i64) -> Look {
        look(&json!({ "header": { "usage": [], "reload": [], "tokens": {
            "today": { "tokens": today, "turns": turns, "cost": cost },
            "week": { "tokens": week, "turns": 50, "cost": null },
            "lastWeek": { "tokens": last, "turns": 40, "cost": null },
        } }, "rows": [] }))
    }

    /// Nothing is said on the first look, and none without header.tokens;
    /// sums that appear later only set the memory.
    #[test]
    fn the_token_events_are_silent_at_the_start() {
        let t = noon();
        let mut w = Watch::default();
        assert!(w.diff(&toks(300_000, 9, None, 800_000, 0), t).is_empty());
        assert!(
            w.diff(&toks(300_000, 9, None, 800_000, 0), t + MIN)
                .is_empty()
        );
        let mut w = Watch::default();
        assert!(w.diff(&look(&snap(vec![])), t).is_empty());
        assert!(w.diff(&look(&snap(vec![])), t + MIN).is_empty());
        assert!(
            w.diff(&toks(300_000, 9, None, 800_000, 0), t + 2 * MIN)
                .is_empty()
        );
        assert!(
            w.diff(&toks(310_000, 10, None, 810_000, 0), t + 3 * MIN)
                .is_empty()
        );
    }

    /// tokfirst: the day's first counted turn, once a day, the next day
    /// again; the day gone is said on the roll.
    #[test]
    fn tokfirst_is_said_once_a_local_day() {
        let t = noon();
        let mut w = Watch::default();
        w.diff(&toks(0, 0, None, 500_000, 0), t);
        let e = w.diff(&toks(1_000, 1, Some(0.5), 501_000, 0), t + MIN);
        assert_eq!(ids(&e), ["tokfirst"]);
        assert_eq!(e[0].slots["tokens_week"], "501k");
        assert!(
            !e[0].slots.contains_key("cost_week"),
            "the week had no price"
        );
        assert!(
            w.diff(&toks(2_000, 2, None, 502_000, 0), t + 2 * MIN)
                .is_empty()
        );
        assert!(
            w.diff(&toks(0, 0, None, 502_000, 0), t + 3 * MIN)
                .is_empty()
        );
        assert!(
            w.diff(&toks(3_000, 3, None, 503_000, 0), t + 4 * MIN)
                .is_empty()
        );
        // the day rolls: the day gone (tokday), then the new day's first turn
        let e = w.diff(&toks(0, 0, None, 503_000, 0), t + DAY);
        assert_eq!(ids(&e), ["tokday"]);
        let e = w.diff(&toks(500, 1, None, 503_500, 0), t + DAY + MIN);
        assert_eq!(ids(&e), ["tokfirst"]);
        // a roll that lands on a turn says both, the day gone first
        let e = w.diff(&toks(700, 2, None, 503_700, 0), t + 2 * DAY);
        assert_eq!(ids(&e), ["tokday", "tokfirst"]);
    }

    /// tokheavy: today at twice the mean day of the rest of the week, the
    /// rest 6 days: 600k of the rest makes 200k the line. Once a day; no
    /// rest, no event.
    #[test]
    fn tokheavy_is_twice_the_mean_day_once_a_day() {
        let t = noon();
        let mut w = Watch::default();
        w.diff(&toks(10_000, 1, None, 610_000, 0), t);
        assert!(
            w.diff(&toks(199_999, 5, None, 799_999, 0), t + MIN)
                .is_empty()
        );
        let e = w.diff(&toks(200_000, 6, Some(14.0), 800_000, 0), t + 2 * MIN);
        assert_eq!(ids(&e), ["tokheavy"]);
        assert_eq!(e[0].slots["tokens_today"], "200k");
        assert_eq!(e[0].slots["cost_today"], "$14");
        assert_eq!(e[0].slots["times"], "2.0");
        assert!(
            w.diff(&toks(300_000, 7, None, 900_000, 0), t + 3 * MIN)
                .is_empty()
        );
        // the next day it can be said again, with no price the slot is absent
        let e = w.diff(&toks(250_000, 3, None, 850_000, 0), t + DAY);
        assert_eq!(ids(&e), ["tokday", "tokfirst", "tokheavy"]);
        assert!(!e[2].slots.contains_key("cost_today"));
        assert_eq!(e[2].slots["times"], "2.5");
        // a week that is all today has no rest to compare with
        let mut w = Watch::default();
        w.diff(&toks(0, 0, None, 0, 0), t);
        let e = w.diff(&toks(5_000, 1, None, 5_000, 0), t + MIN);
        assert_eq!(ids(&e), ["tokfirst"]);
    }

    /// tokday: the day gone, from the last figures held for it; not a day
    /// without turns, nor one the panel did not watch.
    #[test]
    fn tokday_says_the_day_gone_from_the_last_figures() {
        let t = noon();
        let mut w = Watch::default();
        w.diff(&toks(40_000, 3, Some(1.5), 90_000, 0), t);
        w.diff(&toks(50_000, 4, Some(2.0), 100_000, 0), t + MIN);
        let e = w.diff(&toks(0, 0, None, 100_000, 0), t + DAY);
        assert_eq!(ids(&e), ["tokday"]);
        assert_eq!(e[0].slots["tokens_day"], "50k");
        assert_eq!(e[0].slots["turns_day"], "4");
        assert_eq!(e[0].slots["cost_day"], "$2.00");
        // a day with no turn is not said
        let mut w = Watch::default();
        w.diff(&toks(0, 0, None, 100_000, 0), t);
        assert!(w.diff(&toks(0, 0, None, 100_000, 0), t + DAY).is_empty());
        // a day the panel did not see: the last look was two days back
        let mut w = Watch::default();
        w.diff(&toks(50_000, 4, None, 100_000, 0), t);
        let e = w.diff(&toks(1_000, 1, None, 101_000, 0), t + 2 * DAY);
        assert_eq!(ids(&e), ["tokfirst"]);
    }

    /// tokfirst's trend: `up` or `down` from 5% in whole percent cut, else
    /// `level`; with no week before, no trend, last or change.
    #[test]
    fn the_trend_is_worded_about_5_percent() {
        let slots = |week, last| token_slots("tokfirst", &look_tokens(week, last));
        let s = slots(1_049, 1_000);
        assert_eq!((s["trend"].as_str(), s["change"].as_str()), ("level", "4"));
        assert_eq!(slots(1_050, 1_000)["trend"], "up 5%");
        assert_eq!(slots(1_120, 1_000)["trend"], "up 12%");
        assert_eq!(slots(920, 1_000)["trend"], "down 8%");
        assert_eq!(slots(951, 1_000)["trend"], "level");
        assert_eq!(slots(950, 1_000)["trend"], "down 5%");
        assert_eq!(slots(1_120, 1_000)["last"], "1k");
        let s = slots(1_120, 0);
        assert!(
            ["trend", "last", "change"]
                .iter()
                .all(|k| !s.contains_key(k))
        );
        assert_eq!(s["tokens_week"], "1.1k");
    }

    /// A zero is no figure: a cost of 0 and a period of no tokens leave
    /// their slots out, so no line says "$0.00" or "0 in 3 turns".
    #[test]
    fn a_zero_figure_is_no_slot() {
        let t = noon();
        let mut w = Watch::default();
        w.diff(&toks(0, 3, Some(0.0), 100_000, 0), t);
        let e = w.diff(&toks(0, 0, None, 100_000, 0), t + DAY);
        assert_eq!(ids(&e), ["tokday"]);
        assert_eq!(e[0].slots["turns_day"], "3");
        assert!(!e[0].slots.contains_key("tokens_day"));
        assert!(!e[0].slots.contains_key("cost_day"));
        let mut tk = look_tokens(0, 0);
        tk.week.cost = Some(0.0);
        let s = token_slots("tokfirst", &tk);
        assert!(!s.contains_key("tokens_week") && !s.contains_key("cost_week"));
        tk.week.tokens = 5;
        tk.week.cost = Some(0.0004);
        assert_eq!(token_slots("tokfirst", &tk)["cost_week"], "under $0.01");
    }

    /// A chat deleted from the panel is the user's own `del`, about the row
    /// as the click found it: no 45 s gap before it, and the title and
    /// project the line's slots read.
    #[test]
    fn a_deleted_chat_is_the_users_del_about_its_row() {
        let e = deleted(&row("c:1", "idle", T0));
        assert_eq!(ids(std::slice::from_ref(&e)), ["del"]);
        assert!(e.user && !e.force && !e.demo);
        let c = e.chat.unwrap();
        assert_eq!(
            (c.key.as_str(), c.provider.as_str(), c.project.as_str()),
            ("c:1", "claude", "proj")
        );
        assert_eq!(c.title, "c:1");
    }

    fn look_tokens(week: i64, last: i64) -> Tokens {
        let mut p = Period::default();
        p.tokens = week;
        p.turns = 9;
        Tokens {
            today: p.clone(),
            week: p,
            last_week: last,
        }
    }
}
