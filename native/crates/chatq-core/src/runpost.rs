//! The post-run of a native run, as a pure function over a [PostIo], as
//! [crate::runpre::plan] is the start's. [finish] goes through: the outcome,
//! the permit's close and its start failure, the late window, what the run
//! took, the chat listed again and shown fresh, then [policy] (the retry table,
//! its texts, the job's fields), the worktree line, the `tookSay` history,
//! [hand_off] (the auto streak the run's end steps), W's save and the board,
//! and the `ended` run-state written last.
//!
//! [PostIo] is [LaneIo] and the calls the post-run makes on top of it: the
//! lane's own readers (`LaneIo::block` is what a forced one-lane block
//! rescan, [gates::force_block], reads; `LaneIo::status` and `LaneIo::log`
//! are what [lane::enter_outage] and [lane::block_login] use), and the
//! leaves of the job and the files (the completion helper, the state move,
//! the config, the transcript's last turn, the auto streak, the live
//! chats). Each method is named as the vector names its call, so
//! the vector's call lists are compared one to one.
//!
//! The job and the outcome are changed in place, and the job is written once:
//! [PostIo::complete_job] and [PostIo::set_job_state] are the job's moves in
//! memory, and [PostIo::write_job] is the one write that carries every field
//! set and the move. The alerts are gathered in order, which [Post] hands the
//! caller for its one `alert` step, also where it ends in `Err`, since the ones
//! before the throw were sent. Vector: native/vectors/run-complete.json.

use crate::autostreak::{self, Stepped};
use crate::gates;
use crate::jobs::{ps_int, set_prop};
use crate::json::{eq_str, get, ieq, to_ps_string, truthy};
use crate::lane::{self, Alert, LaneIo};
use crate::provider::Cli;
use crate::run::{PermitPlan, Plan};
use crate::runcarry::{self, Took};
use crate::runlive::{self, Listed, Show, ShowArgs};
use crate::runstate::{self, Deferral, Run, Wait, Was};
use crate::state::WatchState;
use crate::time::{Flavour, Instant, date_of_in, parse_text, stamp_utc};
use crate::transcript::Last;
use crate::worktree::{self, Status};
use chrono::Duration;
use serde_json::{Value, json};
use std::path::Path;

/// The dot between the parts of a line
const DOT: char = '\u{00B7}';
/// A network drop is tried again after 1, 2, then 5 minutes
/// (`@(1, 2, 5)[$k - 1]`), and given up after the third.
const NET_WAITS: [i64; 3] = [1, 2, 5];
/// `maxRetries` of config.json where it gives none.
pub const DEFAULT_MAX_RETRIES: i64 = 5;
/// What PowerShell throws for a `[int]` cast that fails.
const CAST: &str = "Cannot convert value to type \"System.Int32\".";

/// Every read and write the policy makes beyond the lane's own. `Err` is a
/// throw.
pub trait PostIo: LaneIo {
    /// Whether the job's transcript holds the prompt it was given, by when the
    /// job started and its provider
    fn prompt_landed(&mut self, job: &Value, prompt: &str) -> bool;
    /// The last turn of the chat's transcript
    fn last_turn(&mut self, path: &str) -> Result<Option<Last>, String>;
    /// config.json
    fn config(&mut self) -> Value;
    /// The job completed, without `-Existing`: the job takes `result`,
    /// `endedAt`, `endLen`, a null `runnerPid` and the state move, and a
    /// repeating job's next copy is made
    fn complete_job(&mut self, job: &mut Value, state: &str, result: &Value, why: &str);
    /// The job's state move, without `-Existing`: the job takes
    /// [crate::runpre::move_state]
    fn set_job_state(&mut self, job: &mut Value, state: &str, why: &str);
    /// [PostIo::complete_job] with `-Existing`: a job removed meanwhile is
    /// left gone. The write is [PostIo::write_job]'s either way, so an Io
    /// that has no use for the difference keeps this default.
    fn complete_job_existing(&mut self, job: &mut Value, state: &str, result: &Value, why: &str) {
        self.complete_job(job, state, result, why);
    }
    /// [PostIo::set_job_state] with `-Existing`, as above
    fn set_job_state_existing(&mut self, job: &mut Value, state: &str, why: &str) {
        self.set_job_state(job, state, why);
    }
    /// The auto streak stepped, over [autostreak::step], asking the
    /// transcript's last turn through `last_turn`
    fn auto_streak(&mut self, job: &Value) -> Stepped;
    /// W saved
    fn save_state(&mut self, w: &WatchState);
    /// The board written
    fn board(&mut self);

    // ---- what only [finish] asks, the first half of the run's end
    /// The outcome of the run just ended: what the process left, which the Io
    /// holds. Asked only where the launch did not refuse (`plan.launch.out`).
    /// Err is its throw.
    fn run_outcome(&mut self, plan: &Plan) -> Result<Value, String>;
    /// `Remove-Item` of the job's cancel file, where there is one
    fn remove_cancel(&mut self, path: &Path);
    /// The permit run closed, asked only where the run's folder is still there
    /// (`Test-Path`): its open requests end and the folder goes, and the job's
    /// `permitWaiting`, where set, goes null
    fn close_permit_run(&mut self, job: &mut Value, permit: &PermitPlan);
    /// The permit failure's record cleared
    fn clear_permit_failure(&mut self);
    /// `path` and `group` of a new chat's job
    fn new_chat_path(&mut self, job: &mut Value);
    /// `title` and `titleHeld`
    fn held_title(&mut self, job: &mut Value);
    /// A line of the permit log
    fn permit_log(&mut self, text: &str);
    /// The permit failure saved: data/permit's
    /// `bridge-failed.json`, `{at, seq, why}` as the Io's clock stamps it,
    /// `seq` as the job holds it (a number, as a rule). A failed write is not
    /// a throw.
    fn save_permit_failure(&mut self, seq: &Value, why: &str);
    /// The late window's registry read: the live sessions of the job's home,
    /// for entries of the job's session that a window opened at or after
    /// `run_start` ([runlive::late_window]). Err where the registry or the
    /// process table cannot be read.
    fn late_window(&mut self, job: &Value, run_start: Instant) -> Result<bool, String>;
    /// What the run took, read from the chat's transcript from where
    /// it began, None where the records do not say
    fn run_took(&mut self, path: &str, from: i64) -> Option<Took>;
    /// The job's chat listed again, over the registry's sessions; Err where
    /// either throws
    fn relist(&mut self, job: &Value) -> Result<Listed, String>;
    /// The machine's idle seconds
    fn idle_seconds(&mut self) -> Option<f64>;
    /// The chat shown fresh, `-Via run`: its answer's
    /// `OldProcess`, None for no answer or an empty one
    fn show_fresh(&mut self, job: &Value, args: &ShowArgs) -> Result<Option<String>, String>;
    /// A reload asked of the window
    fn reload_request(&mut self, title: &str, cwd: &str, kind: &str);
    /// The status of a job's `worktree` field
    fn worktree_status(&mut self, entry: &Value) -> Status;
    /// A line of jobs.log
    fn job_log(&mut self, text: &str);
    /// The job's one write: `job` is the job as the run's end leaves it, with
    /// the one move [PostIo::complete_job] or [PostIo::set_job_state] made.
    /// `took` is what [finish] appended to that move's history entry (as
    /// ` - <took>`, "" for nothing), which the move's jobs.log line leaves
    /// out. Update-only: the write is lost where the job is gone.
    fn write_job(&mut self, job: &Value, took: &str);
    /// The `ended` run-state of the job and the run's start
    /// record, written however the run's end went
    fn write_ended(&mut self, job: &Value, run: &Run);

    /// The post-run's one `alert` step, `alerts` for the job `tag` (`#<seq>`,
    /// the step's `alertJob`), true where the step answered. [finish] does not
    /// ask it: the caller sends [Post::alerts] after it, through
    /// [crate::journal], where it is the `once` call.
    fn send_alerts(&mut self, alerts: &[Alert], tag: &str) -> bool;
}

/// What the run's end tells [finish] beside the plan: whether the job was
/// cancelled and whether a stop ended it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ran {
    /// the cancel file was there, or a stop ended the run, as the reader
    /// was joined
    pub cancelled: bool,
    /// `chatqrun -Stop` (data/stop) ended the run
    pub by_stop: bool,
}

/// What [finish] came to: the alerts, in PowerShell's order, for the run's
/// one `alert` step, and `caught`, the throw where PowerShell would have
/// thrown (its message). `ended` has been written either way.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Post {
    pub alerts: Vec<Alert>,
    pub caught: Option<String>,
    /// the outcome as the run's end left it (`stale` set, a reason put right):
    /// Null where it was never read
    pub out: Value,
}

/// What the run's end holds of the run, as the policy reads it.
#[derive(Clone, Debug)]
pub struct Ctx<'a> {
    /// `$Plan.Lane`
    pub lane: &'a str,
    /// `$wasCancelled`: a cancel file or a stop
    pub cancelled: bool,
    /// `$sendsContinue`: the run was already a continue
    pub sends_continue: bool,
    /// `$prompt`: what the run was given, as the chat can have it
    pub prompt: &'a str,
    /// `$dur`: [dur]
    pub dur: &'a str,
    /// `$reload`: [reload_text] of the window's old process, or "" where the
    /// run had no window
    pub reload: &'a str,
    /// when the run started: an outage stepped since then is the one this run
    /// met ([lane::enter_outage])
    pub run_start: Instant,
    /// `$was`: the job as the start found it, put back for a held run
    pub was: &'a Was,
    /// [crate::run::Kept::into]
    pub into: bool,
}

/// `$text` as a `[string]` of the field, "" for none.
fn text(v: &Value, name: &str) -> String {
    to_ps_string(get(Some(v), name))
}

fn has(v: &Value, name: &str) -> bool {
    truthy(get(Some(v), name))
}

/// `[int]` of a field, where a cast that fails is the throw.
fn int(v: &Value, name: &str, fl: Flavour) -> Result<i64, String> {
    ps_int(get(Some(v), name), fl)
        .map(i64::from)
        .ok_or_else(|| CAST.to_string())
}

/// The age of the time a run started at, `<1m` for `now`: what the done
/// alert says the run took. "" where the job has no start that reads as one.
pub fn dur(started: Option<Instant>, now: Instant) -> String {
    let Some(s0) = started else {
        return String::new();
    };
    let secs = (now - s0).num_milliseconds() as f64 / 1000.0;
    let age = |div: f64, unit: &str| format!("{}{unit}", (secs / div).floor() as i64);
    if secs < 60.0 {
        "<1m".into()
    } else if secs < 3600.0 {
        age(60.0, "m")
    } else if secs < 86400.0 {
        age(3600.0, "h")
    } else if secs < 2_592_000.0 {
        age(86400.0, "d")
    } else if secs < 31_536_000.0 {
        age(2_592_000.0, "mo")
    } else {
        age(31_536_000.0, "y")
    }
}

/// What to do before typing in a chat the run was shown in, by what became of
/// its old process (the fresh show's `OldProcess`; None where it was not
/// asked).
pub fn reload_text(old: Option<&str>) -> String {
    let words = match old {
        Some(o) if ieq(o, "ended") || ieq(o, "none") => "Show it in VS Code to see the run",
        Some(o) if ieq(o, "live") => "Show it in VS Code before typing in this chat",
        Some(o) if ieq(o, "other") => "it is open in a terminal too: type there, not in VS Code",
        _ => "reload the VS Code window before typing in this chat",
    };
    format!(" {DOT} {words}")
}

/// config `maxRetries` of 1 or more, else [DEFAULT_MAX_RETRIES]. A value that
/// will not cast is the throw.
pub fn max_retries(cfg: &Value, fl: Flavour) -> Result<i64, String> {
    match get(Some(cfg), "maxRetries") {
        Some(v) => {
            let n = ps_int(Some(v), fl).ok_or_else(|| CAST.to_string())?;
            Ok(if n >= 1 {
                i64::from(n)
            } else {
                DEFAULT_MAX_RETRIES
            })
        }
        None => Ok(DEFAULT_MAX_RETRIES),
    }
}

/// `@(1, 2, 5)[$k - 1]` of a count, minutes: an index from the end where it is
/// negative, none (PowerShell's `$null`, which adds nothing) out of range.
fn net_wait(k: i64) -> i64 {
    let i = k - 1;
    let i = if i < 0 { i + NET_WAITS.len() as i64 } else { i };
    usize::try_from(i)
        .ok()
        .and_then(|i| NET_WAITS.get(i))
        .copied()
        .unwrap_or(0)
}

fn hh_mm(io: &dyn LaneIo, t: Instant) -> String {
    io.culture().hh_mm(&io.zone().wall(t))
}

fn title(job: &Value) -> String {
    text(job, "title")
}

fn alert(event: &'static str, text: String, priority: i32) -> Alert {
    Alert {
        event,
        text,
        priority,
    }
}

/// `-join ', '` of a field that is a list or one value.
fn joined(v: &Value, name: &str) -> String {
    match get(Some(v), name) {
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| to_ps_string(Some(x)))
            .collect::<Vec<_>>()
            .join(", "),
        other => to_ps_string(other),
    }
}

/// The lanes' `lastAllowed` keys `-like "$lane|*"` takes: a literal,
/// case-blind prefix. Deferred: DEFERRED.md "The post-run's lane wildcard"
fn under_lane(key: &str, lane: &str) -> bool {
    let prefix = format!("{lane}|").to_lowercase();
    key.to_lowercase().starts_with(&prefix)
}

/// `$Job.provider -eq 'claude'`
fn is_claude(job: &Value) -> bool {
    eq_str(get(Some(job), "provider"), "claude")
}

/// What the done alert adds for a prompt sent into the open chat.
const INTO_SAID: &str =
    "sent in as another session's message: Claude may not take an approval from it";

/// The retry policy of the run's end and the outcome's switch: what the run
/// that ended as `out` does to the job's fields and state, to W, and what it
/// says. Returns true where it ended the run (a job given up on: W is saved
/// and the board written already, and the caller does no more).
///
/// `out.reason` changes where PowerShell changes it (a network drop given up
/// on, a cancelled run), and the job keeps the outcome as its `result`
/// where PowerShell keeps the same object.
pub fn policy(
    io: &mut dyn PostIo,
    w: &mut WatchState,
    job: &mut Value,
    out: &mut Value,
    ctx: &Ctx,
    alerts: &mut Vec<Alert>,
) -> Result<bool, String> {
    let fl = io.flavour();
    let kind = text(out, "kind");
    let is = |word: &str| ieq(&kind, word);
    let retry = is("limited") || is("overloaded") || is("network") || is("auth");
    let seq = text(job, "seq");
    // the unasked probe leaves Copilot CLI's login alert standing
    // ([lane::gate]): a run that got past the sign-in is what clears it
    let cli = ieq(&text(job, "provider"), "copilotcli");
    if cli && !is("auth") {
        w.clear_auth(ctx.lane);
    }
    // A limit, a 529, a dropped connection, a login gone: all go back in the
    // queue. A prompt that already reached the chat comes back as "continue",
    // never as itself a second time.
    let mut landed = false;
    if retry && !ctx.cancelled {
        landed = io.prompt_landed(job, ctx.prompt);
        if landed && !ctx.sends_continue {
            set_prop(job, "retryAs", json!("continue"));
        }
        if is("network") || is("auth") {
            set_prop(job, "autoContinue", json!(false));
        } else if landed && !ctx.sends_continue {
            set_prop(job, "autoContinue", json!(true));
        }
        set_prop(job, "result", out.clone());
        // Not a Copilot CLI limit or lost sign-in: no probe holds those
        // back, so every re-check is a run, and counting them gave the job
        // up within the hour with the limit still on (limitTries, [limited])
        if !(cli && (is("limited") || is("auth"))) {
            // The cap counts runs that broke before a single reply.
            let stuck = if int(out, "assistant", fl)? > 0 {
                0
            } else {
                int(job, "noProgress", fl)? + 1
            };
            set_prop(job, "noProgress", json!(stuck));
            let cfg = io.config();
            if stuck >= max_retries(&cfg, fl)? {
                let why = format!(
                    "gave up: {stuck} tries in a row got no reply ({kind}: {})",
                    text(out, "reason")
                );
                let result = json!({"kind": "failed", "reason": why});
                io.complete_job(job, "failed", &result, "gave up");
                // an auto-continue that failed the second time in a row: that is
                // what the alert says, and it is not tried again
                let stepped = io.auto_streak(job);
                if let Some(line) = &stepped.line {
                    io.log(line);
                }
                if stepped.stopped {
                    alerts.push(alert("failed", autostreak::stop_text(job), 2));
                } else {
                    alerts.push(alert("failed", format!("{} {DOT} {why}", title(job)), 2));
                }
                io.log(&format!("#{seq} {why}"));
                io.save_state(w);
                io.board();
                return Ok(true);
            }
        }
    } else if !ctx.cancelled && !is("held") {
        // a held run is not a try: it failed before any turn, and
        // noProgress is left as it was
        set_prop(job, "noProgress", json!(0));
    }
    if !is("network") {
        set_prop(job, "netRetries", json!(0));
    }
    if !is("limited") && has(job, "limitTries") {
        set_prop(job, "limitTries", json!(0));
    }
    let reason = |out: &Value| text(out, "reason");
    if is("network") {
        if ctx.cancelled {
            io.complete_job(job, "failed", out, "cancelled");
        } else {
            let k = int(job, "netRetries", fl)? + 1;
            set_prop(job, "netRetries", json!(k));
            if k > 3 {
                let said = format!("{} - gave up after 3 retries", reason(out));
                set_prop(out, "reason", json!(said));
                io.complete_job(job, "failed", out, "network");
                alerts.push(alert("failed", format!("{} {DOT} {said}", title(job)), 2));
                io.log(&format!("#{seq} {said}"));
            } else {
                // kept in the job, not in this process: a restart must not
                // reset it
                let at = io.now() + Duration::minutes(net_wait(k));
                set_prop(job, "retryAt", json!(stamp_utc(at)));
                let when = hh_mm(io, at);
                io.set_job_state(
                    job,
                    "queued",
                    &format!("network drop - retry {k}/3 at {when}"),
                );
                io.log(&format!("#{seq} {} - retry {k}/3 at {when}", reason(out)));
            }
        }
    } else if is("auth") {
        if ctx.cancelled {
            io.complete_job(job, "failed", out, "cancelled");
        } else {
            let (said, detail) = (reason(out), text(out, "detail"));
            lane::block_login(io, w, job, Some(&said), Some(&detail), alerts);
            io.set_job_state(job, "queued", "waiting for the login to work again");
        }
    } else if is("overloaded") {
        if ctx.cancelled {
            io.complete_job(job, "failed", out, "cancelled");
        } else {
            // Codex has no status page read: it is tried again after 1, 2,
            // 5, 10, then every 15 minutes (as the outage is waited out)
            let wait = if is_claude(job) {
                "waiting for status.claude.com".to_string()
            } else {
                format!(
                    "waiting for {} to be back",
                    io.culture().provider_name(ctx.lane, fl)
                )
            };
            io.set_job_state(job, "queued", &format!("overloaded - {wait}"));
            let said = reason(out);
            lane::enter_outage(io, w, job, &said, alerts, Some(ctx.run_start));
        }
    } else if is("held") {
        if ctx.cancelled {
            io.complete_job(job, "failed", out, "cancelled");
        } else if ctx.into {
            not_sent(io, job, &reason(out), ctx);
        } else {
            held(io, job, out, ctx, alerts)?;
        }
    } else if is("limited") {
        if ctx.cancelled {
            io.complete_job(job, "failed", out, "cancelled");
        } else {
            limited(io, w, job, out, ctx, landed, &seq, alerts)?;
        }
    } else if is("needs-input") {
        let why = reason(out);
        io.complete_job(job, "needs-input", out, &why);
        let mut x = if has(out, "excerpt") {
            format!(" {DOT} \"{}\"", text(out, "excerpt"))
        } else {
            String::new()
        };
        if has(out, "note") {
            x = format!(" {DOT} {}{x}", text(out, "note"));
        }
        alerts.push(alert(
            "needs input",
            format!("{} {DOT} {why}{x}{}", title(job), ctx.reload),
            2,
        ));
        io.log(&format!("#{seq} needs input: {why}"));
    } else if is("done") {
        io.complete_job(job, "done", out, "finished");
        let turns = if has(out, "turns") {
            format!(", {} turns", text(out, "turns"))
        } else {
            String::new()
        };
        let ask = if has(out, "asks") { "asks: " } else { "" };
        let mut x = if has(out, "excerpt") {
            format!(" {DOT} {ask}\"{}\"", text(out, "excerpt"))
        } else {
            String::new()
        };
        // what the phone said no to, and the run went on without
        if has(out, "youDenied") {
            x = format!(" {DOT} you denied {}{x}", joined(out, "youDenied"));
        }
        // and what a hook of the user's own blocked
        if has(out, "hookDenied") {
            x = format!(" {DOT} a hook blocked {}{x}", joined(out, "hookDenied"));
        }
        // what it still waited on as the run ended - a deadline or
        // print mode's own ceiling - was cut
        if has(out, "note") {
            x = format!(" {DOT} {}{x}", text(out, "note"));
        }
        // Claude Code tells a chat that another session's message is never
        // its user's consent ([crate::livesend]): a "yes" may be refused
        if ctx.into && is_claude(job) {
            x = format!(" {DOT} {INTO_SAID}{x}");
        }
        alerts.push(alert(
            "done",
            format!("{} {DOT} {}{turns}{x}{}", title(job), ctx.dur, ctx.reload),
            1,
        ));
        io.log(&format!("#{seq} done"));
    } else {
        if ctx.cancelled {
            set_prop(out, "reason", json!("cancelled"));
        }
        let why = reason(out);
        io.complete_job(job, "failed", out, &why);
        if !ctx.cancelled {
            alerts.push(alert("failed", format!("{} {DOT} {why}", title(job)), 2));
        }
        io.log(&format!("#{seq} failed: {why}"));
    }
    Ok(false)
}

/// The `held` row: VS Code's Codex extension has the thread, so the run never
/// began. The start is put back as at a handover that found the tab in use
/// ([runstate::undo_start]) and the job waits for that window to be reloaded
/// ([runstate::defer]). Its `running` history entry stays - the run did
/// happen. The prompt never landed, so `retryAs` and `autoContinue` stand and
/// no try is counted. The alert is said once, as the hold begins.
fn held(
    io: &mut dyn PostIo,
    job: &mut Value,
    out: &Value,
    ctx: &Ctx,
    alerts: &mut Vec<Alert>,
) -> Result<(), String> {
    runstate::undo_start(job, ctx.was);
    // ...but not quietly: the start wrote `running` to the history and
    // jobs.log, so each look says it is queued again, even when the hold
    // goes on unchanged ([runstate::defer] moves only a job not queued)
    set_prop(job, "state", json!("running"));
    let cli = Cli::of(&text(job, "provider"));
    let why = cli.held_why();
    let already = ieq(&text(job, "deferWhy"), why);
    set_prop(job, "result", out.clone());
    let act = Wait {
        why: Some(why.into()),
        ..Wait::default()
    };
    let (now, fl, zone) = (io.now(), io.flavour(), io.zone());
    let gave_up = match runstate::defer(job, &act, now, fl, zone)? {
        Deferral::GaveUp { result, why, alert } => {
            io.complete_job_existing(job, "failed", &result, why);
            alerts.push(alert);
            true
        }
        Deferral::Waits {
            alert,
            moved,
            text,
            line,
        } => {
            alerts.extend(alert);
            if moved {
                io.set_job_state_existing(job, "queued", &text);
            }
            io.log(&line);
            false
        }
    };
    // not when the 24 h mark, counted from an earlier wait, gave it up
    if !already && !gave_up {
        let what = if cli == Cli::CopilotCli {
            "the chat is open in Copilot CLI - close it there"
        } else {
            "VS Code's Codex extension has this chat open - reload its window"
        };
        alerts.push(alert(
            "waiting",
            format!("{} {DOT} {what}; chatq tries again", title(job)),
            0,
        ));
    }
    Ok(())
}

/// The `held` row of a prompt that did not get into the open chat
/// ([crate::livesend]): the start is put back, and the job waits for the chat
/// as one always did, with no second try. Nothing is lost by it, so no alert.
fn not_sent(io: &mut dyn PostIo, job: &mut Value, why: &str, ctx: &Ctx) {
    runstate::undo_start(job, ctx.was);
    set_prop(job, "state", json!("running"));
    set_prop(job, "liveOff", json!(true));
    let said = format!("not sent into the open chat ({why}) - waits for it");
    io.set_job_state_existing(job, "queued", &said);
    io.log(&format!("#{} {said}", text(job, "seq")));
}

/// The `limited` row: the lane waits until the run's own reset, else the
/// chat's last turn's (Claude), else what a scan of the lane's files finds,
/// else 15 minutes - for Copilot CLI longer after each limited run in a row.
#[allow(clippy::too_many_arguments)]
fn limited(
    io: &mut dyn PostIo,
    w: &mut WatchState,
    job: &mut Value,
    out: &Value,
    ctx: &Ctx,
    landed: bool,
    seq: &str,
    alerts: &mut Vec<Alert>,
) -> Result<(), String> {
    let fl = io.flavour();
    let mut until = get(Some(out), "resetsAt")
        .and_then(Value::as_str)
        .and_then(|s| parse_text(s, fl));
    if until.is_none() && is_claude(job) {
        let path = text(job, "path");
        if let Some(lt) = io.last_turn(&path)? {
            until = lt.resets_at;
        }
    }
    w.last_allowed.set(ctx.lane, Value::Null);
    if until.is_none() {
        let found = io.block(job)?;
        let now = io.now();
        until = gates::force_block(w, ctx.lane, found, now);
    }
    // Each re-check of a Copilot CLI limit is a run that adds a turn to the
    // chat: 15, 30, 60, 120, then every 240 minutes, said once
    let mut tries = 1;
    if ieq(&text(job, "provider"), "copilotcli") {
        if int(out, "assistant", fl)? <= 0 {
            tries = int(job, "limitTries", fl)? + 1;
        }
        set_prop(job, "limitTries", json!(tries));
    }
    let now = io.now();
    let until = match until {
        Some(u) if u > now => u,
        _ => now + lane::LIMIT_FALLBACK * (1 << (tries.clamp(1, 5) - 1)),
    };
    let at = io.now();
    // a block another run found, which lasts longer, stays (7.3): the
    // job and its alert then say when the lane really lets it go
    let until = lane::put_block(
        io,
        w,
        ctx.lane,
        crate::state::Blocked {
            until,
            kind: get(Some(out), "limitType").cloned().unwrap_or(Value::Null),
            source: json!("run"),
            at: Some(at),
        },
        "a run's limit",
        at,
    );
    let keys: Vec<String> = w
        .last_allowed
        .0
        .iter()
        .map(|(k, _)| k.clone())
        .filter(|k| under_lane(k, ctx.lane))
        .collect();
    for k in keys {
        w.last_allowed.set(&k, Value::Null);
    }
    let when = hh_mm(io, until);
    io.set_job_state(
        job,
        "queued",
        &format!("limited mid-run, continues at {when}"),
    );
    if landed && tries == 1 {
        alerts.push(alert(
            "limited",
            format!(
                "{} {DOT} hit the limit mid-run, continues at {when}",
                title(job)
            ),
            0,
        ));
    }
    io.log(&format!("#{seq} limited until {when}"));
    Ok(())
}

/// The auto-continue hand-off, as a job's run ends: an `auto` job that ended
/// `done` or `failed`, not cancelled, steps its chat's streak, and a failed one
/// at the cap gets the auto stop text's alert.
pub fn hand_off(io: &mut dyn PostIo, job: &Value, cancelled: bool, alerts: &mut Vec<Alert>) {
    let state = text(job, "state");
    if cancelled || !has(job, "auto") || !(ieq(&state, "done") || ieq(&state, "failed")) {
        return;
    }
    let stepped = io.auto_streak(job);
    if let Some(line) = &stepped.line {
        io.log(line);
    }
    if stepped.stopped && ieq(&state, "failed") {
        alerts.push(alert("failed", autostreak::stop_text(job), 2));
    }
}

/// The mark that ends a text cut short
const ELLIPSIS: char = '\u{2026}';
/// The permit start failure's longest reason, in UTF-16 units
const WHY_MAX: usize = 300;

/// `@($Job.history).Count`: a list's length, 1 for a single entry or none
/// (`@($null)` holds one `$null`).
fn hist_count(job: &Value) -> usize {
    match get(Some(job), "history") {
        Some(Value::Array(a)) => a.len(),
        _ => 1,
    }
}

/// The permit's start failure: the run's bridge never came up, so the job goes
/// back in the queue once, as a continue where the prompt reached the chat, and
/// `permitOff` keeps it from asking the phone again. Err is a throw.
fn permit_failure(
    io: &mut dyn PostIo,
    w: &mut WatchState,
    job: &mut Value,
    out: &Value,
    prompt: &str,
) -> Result<(), String> {
    // a new chat this run made is resumed from now on, never made twice
    io.new_chat_path(job);
    set_prop(job, "permitOff", json!(true));
    set_prop(job, "permitWaiting", Value::Null);
    let landed = has(job, "path") && io.prompt_landed(job, prompt);
    // not by the text: a continue may quote a checkpoint note
    let sends_continue =
        eq_str(get(Some(job), "kind"), "continue") || eq_str(get(Some(job), "retryAs"), "continue");
    if landed && !sends_continue {
        set_prop(job, "retryAs", json!("continue"));
    }
    // nothing in the chat says it stopped, so "has it moved on?" must not
    // read the missing record as yes and drop the continue
    set_prop(job, "autoContinue", json!(false));
    set_prop(job, "result", out.clone());
    io.set_job_state(
        job,
        "queued",
        "the phone's permission bridge did not start - once more without it",
    );
    let squeezed = squeeze(&text(out, "reason"));
    // Substring cuts UTF-16 units; a cut through a surrogate pair would read
    // as U+FFFD here, and no reason of the CLI's has one at its 300th unit
    let units: Vec<u16> = squeezed.encode_utf16().collect();
    let why = if units.len() > WHY_MAX {
        format!("{}{ELLIPSIS}", String::from_utf16_lossy(&units[..WHY_MAX]))
    } else {
        squeezed
    };
    let seq = text(job, "seq");
    io.write_job(job, "");
    io.log(&format!(
        "#{seq} the permission bridge did not start - queued once more without it: {why}"
    ));
    io.permit_log(&format!("watcher: #{seq} the bridge did not start - {why}"));
    io.save_permit_failure(get(Some(job), "seq").unwrap_or(&Value::Null), &why);
    io.save_state(w);
    io.board();
    Ok(())
}

/// `$s -replace '\s+', ' '`: each run of white space is one space.
fn squeeze(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_run = false;
    for c in s.chars() {
        if c.is_whitespace() {
            if !in_run {
                out.push(' ');
            }
            in_run = true;
        } else {
            out.push(c);
            in_run = false;
        }
    }
    out
}

/// The end of a run over `io`: the run `plan` ended as `ran` says. The plan's
/// job is the one the run's end changes, and `Post::alerts` are what it sent,
/// in order. `w.current` is cleared. `ended` is written whichever way the end
/// went, a throw included.
pub fn finish(io: &mut dyn PostIo, w: &mut WatchState, plan: &Plan, ran: &Ran) -> Post {
    let mut job = plan.job.clone();
    let mut out = Value::Null;
    let mut alerts = Vec::new();
    let done = complete(io, w, plan, ran, &mut job, &mut out, &mut alerts);
    io.write_ended(&job, &plan.kept.run);
    Post {
        alerts,
        caught: done.err(),
        out,
    }
}

/// The body of the run's end: `Err` is where it throws.
fn complete(
    io: &mut dyn PostIo,
    w: &mut WatchState,
    plan: &Plan,
    ran: &Ran,
    job: &mut Value,
    out: &mut Value,
    alerts: &mut Vec<Alert>,
) -> Result<(), String> {
    let k = &plan.kept;
    let fl = io.flavour();
    let cancelled = ran.cancelled;
    *out = match &plan.launch.out {
        Some(o) => o.clone(),
        None => io.run_outcome(plan)?,
    };
    w.current = None;
    io.remove_cancel(&plan.cancel);
    set_prop(job, "runnerPid", Value::Null);
    // the bridge's folder and open requests, however the run ended - a run
    // that never started leaves them too
    if let Some(p) = &plan.permit
        && p.dir.exists()
    {
        io.close_permit_run(job, p);
    }
    // The bridge never came up: that one prompt ended the run. Once more
    // without it, and this job never asks the phone again.
    if plan.permit.is_some() && !cancelled && has(out, "permitFailed") {
        return permit_failure(io, w, job, out, &k.prompt);
    }
    if plan.permit.is_some() {
        io.clear_permit_failure();
    }
    let seq = text(job, "seq");
    // A window that opened the chat while the run went on loaded it part
    // way through: as stale as one held from before, and treated so.
    let mut was_live = k.was_live;
    let mut stale = k.stale;
    if !was_live
        && !k.into
        && !cancelled
        && is_claude(job)
        && !k.fresh
        && has(job, "sessionId")
        && io.late_window(job, k.run_start)?
    {
        was_live = true;
        stale = true;
        io.log(&format!("#{seq} a window opened the chat during the run"));
    }
    if stale {
        set_prop(out, "stale", json!(true));
    }
    // the new chat's transcript, if this run made it where the slug did not
    // say, and a phone-made chat's neutral title giving way to Claude's own
    io.new_chat_path(job);
    io.held_title(job);
    // What the run was given is not what it took: its own records say
    let mut took_say = String::new();
    if let Some(len) = k.run_len
        && !cancelled
    {
        let took = io.run_took(&text(job, "path"), len);
        took_say = runcarry::confirm(job, took.as_ref());
        if !took_say.is_empty() {
            io.log(&format!("#{seq} {took_say} - the run's own records say so"));
        }
    }
    let hist_at = hist_count(job);
    // The run stamped its records sdk-cli, which leaves a chat out of Claude
    // Code's lists: listed again now, however the run ended.
    // Not one sent into the open chat, whose records are its own.
    if !k.into && is_claude(job) && has(job, "path") && has(job, "sessionId") {
        let listed = io.relist(job)?;
        if listed == Listed::Relisted {
            io.log(&format!(
                "#{seq} listed again: Claude Code had left the chat out of its lists"
            ));
        }
    }
    // The window still holding the chat shows none of the run until it
    // redraws: shown fresh, or the new chat offered
    let kind = text(out, "kind");
    let mut shown: Option<String> = None;
    match runlive::show_kind(was_live, ran.by_stop, cancelled, &kind, job) {
        Show::Fresh => {
            let cfg = io.config();
            let quiet = runlive::quiet_minutes(&cfg)?;
            runlive::recent_seconds(quiet)?;
            // the user-away check reads the idle clock only for a quiet time
            let idle = if quiet > 0.0 { io.idle_seconds() } else { None };
            let handed = has_text(k.run.handover_id.as_deref());
            let args = runlive::show_args(job, &cfg, idle, handed, &k.run.host_pids)?;
            shown = io.show_fresh(job, &args)?;
        }
        Show::Offer => {
            io.reload_request(&title(job), &text(job, "cwd"), "new");
            set_prop(job, "newOffered", json!(true));
        }
        Show::Neither => {}
    }
    let dur = dur(
        date_of_in(get(Some(job), "startedAt"), fl, io.zone()),
        io.now(),
    );
    // what to do before typing in the chat, by what became of its old process
    let reload = if was_live {
        reload_text(shown.as_deref())
    } else {
        String::new()
    };
    let ctx = Ctx {
        lane: &plan.lane,
        cancelled,
        sends_continue: k.sends_continue,
        prompt: &k.prompt,
        dur: &dur,
        reload: &reload,
        run_start: k.run_start,
        was: &k.was,
        into: k.into,
    };
    if policy(io, w, job, out, &ctx, alerts)? {
        io.write_job(job, "");
        return Ok(());
    }
    // a job in a worktree of its own: what it left there, where the work is
    if let Some(wt) = get(Some(job), "worktree").cloned() {
        let branch = text(&wt, "branch");
        let state = text(job, "state");
        if !branch.is_empty()
            && ["done", "failed", "needs-input"]
                .iter()
                .any(|s| ieq(&state, s))
        {
            let now = io.worktree_status(&wt);
            if now.error.as_deref().is_none_or(str::is_empty) {
                let work = worktree::work(now.commits, now.changes as i64);
                io.job_log(&format!(
                    "#{seq} its work: branch {branch} - {work} {DOT} {}",
                    title(job)
                ));
            }
        }
    }
    // what the run took, on the entry its end wrote
    let mut appended = "";
    if !took_say.is_empty()
        && hist_count(job) > hist_at
        && let Some(last) = job
            .get_mut("history")
            .and_then(Value::as_array_mut)
            .and_then(|h| h.last_mut())
    {
        let why = format!("{} - {took_say}", text(last, "why"));
        set_prop(last, "why", json!(why));
        appended = &took_say;
    }
    hand_off(io, job, cancelled, alerts);
    io.write_job(job, appended);
    io.save_state(w);
    io.board();
    Ok(())
}

/// A string that `if ($x)` takes as true.
fn has_text(v: Option<&str>) -> bool {
    v.is_some_and(|s| !s.is_empty())
}
