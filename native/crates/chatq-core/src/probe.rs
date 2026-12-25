//! The lane's probe: is the limit really over, or the overload? A throwaway
//! "ok" that saves no session, asked before any real chat is touched, as
//! [Invoke-ChatqProbe](src/queue.ps1) asks it, with the Codex account's own
//! figures asked first with no turn ([live_limit], Get-ChatqCodexLiveLimit).
//! Pure: what starts a process, reads a clock or asks the app-server is a
//! [ProbeIo]. Vector: native/vectors/probe.json (set run, livelimit).
//!
//! Where PowerShell's probe throws, `probe` says `Err`: a CLI that does not
//! start, a cast in the classification ([crate::outcome]) or in the live
//! limit's reading ([crate::codexrpc::rate_limits]).

use crate::argline::cmd_arg_refusal;
pub use crate::clifind::Pick;
use crate::codexrpc::{self, Window};
use crate::json::{self, ieq, to_ps_string, truthy};
use crate::outcome;
use crate::runenv::{Cli, probe_delta};
use crate::stream::St;
use crate::time::{Flavour, Instant, Zone};
use serde_json::Value;
use std::time::Duration;

/// What the probe sends the CLI on stdin.
pub const STDIN: &str = "Reply with one word: ok";

/// `-TimeoutSec 180`
pub const TIMEOUT: Duration = Duration::from_secs(180);

/// Invoke-ChatqProbe's result. `refused` and `no_turn` are false where
/// PowerShell's object has no such field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    pub allowed: bool,
    pub limited: bool,
    pub overloaded: bool,
    pub auth: bool,
    pub refused: bool,
    pub no_turn: bool,
    pub until: Option<Instant>,
    /// `Type`
    pub kind: Option<String>,
    pub error: Option<String>,
    pub detail: Option<String>,
}

/// One Invoke-ChatqProcess call, as the probe makes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub exe: String,
    pub args: Vec<String>,
    pub work_dir: String,
    /// `-SetEnv`: [probe_delta], the home variable alone. None or an empty
    /// value takes the variable away.
    pub set_env: Vec<(String, Option<String>)>,
    pub stdin: &'static str,
    pub timeout: Duration,
}

/// Why chatq cut the process off: `$Proc.Stopped`. The probe passes no tick,
/// so never a cancel; a run's tick can.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// `timeout`
    Timeout,
    /// `cancelled`: the run's tick said stop (a cancel, `data/stop`)
    Cancelled,
}

impl Stopped {
    /// The word `$Proc.Stopped` holds, which a failed outcome gives as its
    /// reason.
    pub fn word(self) -> &'static str {
        match self {
            Stopped::Timeout => "timeout",
            Stopped::Cancelled => "cancelled",
        }
    }
}

/// What Invoke-ChatqProcess returns besides the lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proc {
    pub exit_code: i32,
    pub std_err: String,
    pub stopped: Option<Stopped>,
    pub pid: u32,
}

/// A finished process: the lines it wrote to stdout, and how it ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    pub lines: Vec<String>,
    pub proc: Proc,
}

/// What the probe asks of the world.
pub trait ProbeIo {
    fn now(&mut self) -> Instant;
    fn zone(&self) -> Zone;
    fn flavour(&self) -> Flavour;
    /// Get-ChatqExePick: None for no CLI.
    fn find_exe(&mut self, provider: &str) -> Option<Pick>;
    /// Test-Path -LiteralPath: a file or a folder.
    fn exists(&mut self, path: &str) -> bool;
    /// `$script:ChatqData`
    fn data_dir(&self) -> String;
    /// `Get-ChatqHomeDir 'codex' home`
    fn codex_home(&self, home: &str) -> String;
    /// `account/rateLimits/read`: the reply's result, None for no answer.
    fn rate_limits(&mut self, codex_home: &str) -> Option<Value>;
    /// Invoke-ChatqProcess. Err: the process did not start.
    fn run(&mut self, call: &Call) -> Result<Ran, String>;
    /// One line for chatqd.log.
    fn log(&mut self, line: &str);
}

/// Get-ChatqRunModel: the job's `runModel` if it has one, else the chat's
/// own `model`, which a resume keeps by itself and so is only ever named to
/// the probe.
pub fn run_model(job: &Value) -> String {
    let run = json::get(Some(job), "runModel");
    if truthy(run) {
        to_ps_string(run)
    } else {
        to_ps_string(json::get(Some(job), "model"))
    }
}

/// A probe that found nothing to ask, or was not allowed to.
fn flat(error: String) -> Probe {
    Probe {
        error: Some(error),
        ..Probe::default()
    }
}

/// Invoke-ChatqProbe for `job`'s provider (`claude` or `codex`, case-blind).
/// Asked with the chat's own model, since a weekly limit can be one model's
/// alone and haiku would sail through it; `no_model` asks again without it.
/// `antigravity` is allowed unasked, with no CLI looked for: agy has no
/// cheaper question than a turn and no limit chatq can read, and a run that
/// fails says why itself. `copilotcli` is allowed unasked too: asking it
/// costs a request of the plan. Any other provider has no probe and is refused as
/// "no CLI found", never asked as Claude.
pub fn probe(io: &mut dyn ProbeIo, job: &Value, no_model: bool) -> Result<Probe, String> {
    let provider = to_ps_string(json::get(Some(job), "provider"));
    if ieq(&provider, "antigravity") || ieq(&provider, "copilotcli") {
        return Ok(Probe {
            allowed: true,
            ..Probe::default()
        });
    }
    let codex = ieq(&provider, "codex");
    let pick = io.find_exe(&provider);
    let Some(pick) = pick.filter(|_| codex || ieq(&provider, "claude")) else {
        return Ok(flat(format!("no {provider} CLI found")));
    };
    let exe = pick.path;
    let cwd = json::get(Some(job), "cwd").filter(|c| truthy(Some(*c)));
    let work_dir = match cwd.map(|c| to_ps_string(Some(c))) {
        Some(c) if io.exists(&c) => c,
        _ => io.data_dir(),
    };
    let fl = io.flavour();
    // the model the run will use: a runModel, else the chat's own
    let model = run_model(job);
    let has_run_model = truthy(json::get(Some(job), "runModel"));
    let home = json::get(Some(job), "home").filter(|h| !h.is_null());
    let home = home.map(|h| to_ps_string(Some(h)));
    if codex && !no_model {
        // First the turn-free answer: still limited by the account's own
        // figures spends nothing. Asked once, not again on the ask below,
        // which only drops the model.
        let ch = io.codex_home(home.as_deref().unwrap_or(""));
        let reply = io.rate_limits(&ch);
        if let Some(p) = live_limit(reply.as_ref(), io.now(), fl)? {
            return Ok(p);
        }
    }
    let with_model = !model.is_empty() && !no_model;
    let args: Vec<String> = if codex {
        // Low effort and the chat's model: with none named, codex takes both
        // from config.toml, xhigh on whatever model is set there.
        let mut a: Vec<String> = [
            "exec",
            "--ephemeral",
            "--skip-git-repo-check",
            "--json",
            "-s",
            "read-only",
            "-c",
            "model_reasoning_effort=low",
        ]
        .map(String::from)
        .into();
        if with_model {
            a.extend(["-m".to_string(), model.clone()]);
        }
        a.push("-".into());
        a
    } else {
        // default mode: the probe asks nothing, and a settings defaultMode of
        // plan must not read as "needs input" here
        let mut a: Vec<String> = [
            "-p",
            "--no-session-persistence",
            "--safe-mode",
            "--tools",
            "",
            "--permission-mode",
            "default",
            "--output-format",
            "stream-json",
            "--verbose",
        ]
        .map(String::from)
        .into();
        if with_model {
            a.extend(["--model".to_string(), model.clone()]);
        }
        a
    };
    // A model cmd.exe cannot carry: the chat's own is only ever named to the
    // probe, so it is asked without one; a runModel the run would use is this
    // job's own failure, not its lane's: Refused.
    if let Some(no) = cmd_arg_refusal(&exe, &args) {
        if with_model && !has_run_model {
            return probe(io, job, true);
        }
        return Ok(Probe {
            refused: true,
            ..flat(String::from_utf16_lossy(&no))
        });
    }
    let cli = if codex { Cli::Codex } else { Cli::Claude };
    let ran = io.run(&Call {
        exe,
        args,
        work_dir,
        set_env: probe_delta(cli, home.as_deref()),
        stdin: STDIN,
        timeout: TIMEOUT,
    })?;
    let mut st = St::new();
    for l in &ran.lines {
        if codex {
            st.update_codex(l, fl);
        } else {
            st.update_claude(l, fl);
        }
    }
    let (out, ok) = if codex {
        let o = outcome::codex(&st, &ran.proc, io)?;
        let ok = o.kind == "done";
        (o, ok)
    } else {
        let o = outcome::claude(&st, &ran.proc, fl)?;
        let ok = o.kind != "limited" && o.kind != "overloaded" && outcome::good_result(&st, fl);
        (o, ok)
    };
    // The chat's model as it last named it may be one the account has since
    // lost, or an id from months ago since retired; the run never names one,
    // so ask again without it. Not for a runModel: the run will use exactly
    // that, so the probe must.
    if !ok && out.kind == "failed" && with_model && !has_run_model {
        return probe(io, job, true);
    }
    let error = (!ok && out.kind != "limited" && out.kind != "overloaded").then(|| {
        out.reason
            .clone()
            .filter(|r| !r.is_empty())
            .unwrap_or_else(|| out.kind.to_string())
    });
    Ok(Probe {
        allowed: ok,
        limited: out.kind == "limited",
        overloaded: out.kind == "overloaded",
        auth: out.kind == "auth",
        until: out.resets_at,
        kind: out.limit_type,
        error,
        detail: out.detail,
        ..Probe::default()
    })
}

/// Get-ChatqCodexLiveLimit's decision: whether a Codex account is still
/// limited, from what `account/rateLimits/read` answered (None: no answer).
/// A probe-shaped answer when it clearly is, else None and the exec probe
/// asks. Clearly is a window at 100% whose reset is ahead, a limit the server
/// says is reached (`rateLimitReachedType`), or included use it says is not
/// allowed (`ordinaryUsageAllowed` false), each on the whole account, so
/// whatever the chat's model. Never when credits could carry a turn past them,
/// and never "allowed": a window under 100% says nothing of an overload, the
/// login, or a limit that is one model's alone, which only a turn finds.
/// `until` is the latest full window's reset; with none, None, and Confirm
/// falls back to the rollout's. A window that does not read is an Err, as
/// PowerShell's cast throws.
///
/// `Sort-Object ResetsAt` orders two windows with one reset by edition: the
/// later of them wins in pwsh 7, the earlier in Windows PowerShell 5.1.
/// Deferred: DEFERRED.md "A Codex all-clear still spends a turn"
pub fn live_limit(
    result: Option<&Value>,
    now: Instant,
    fl: Flavour,
) -> Result<Option<Probe>, String> {
    let Some(a) = result.map(codexrpc::rate_limits).transpose()?.flatten() else {
        return Ok(None);
    };
    if a.credits {
        return Ok(None);
    }
    let full: Vec<&Window> = a
        .windows
        .iter()
        .filter(|w| w.percent >= 100.0 && w.resets_at.is_some_and(|t| t > now))
        .collect();
    if full.is_empty() && a.reached.is_none() && a.allowed != Some(false) {
        return Ok(None);
    }
    let last = match fl {
        Flavour::Core => full.iter().max_by_key(|w| w.resets_at),
        Flavour::Desktop => full.iter().rev().max_by_key(|w| w.resets_at),
    };
    let why = match (last, &a.reached) {
        (Some(w), _) => format!("{} window at 100%", w.label),
        (None, Some(r)) => r.clone(),
        (None, None) => "included use not allowed".into(),
    };
    Ok(Some(Probe {
        limited: true,
        no_turn: true,
        until: last.and_then(|w| w.resets_at),
        kind: last.map(|w| w.kind.to_string()).or(a.reached),
        // said where the watcher logs the probe: no turn was spent on it
        detail: Some(format!("account/rateLimits/read: {why}")),
        ..Probe::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn t0() -> Instant {
        "2026-10-15T09:00:00Z".parse().unwrap()
    }

    fn reply(primary: Value, secondary: Value) -> Value {
        json!({ "rateLimits": { "primary": primary, "secondary": secondary,
            "planType": "plus", "rateLimitReachedType": null } })
    }

    #[test]
    fn a_run_model_beats_the_chats_own() {
        assert_eq!(run_model(&json!({ "model": "opus" })), "opus");
        assert_eq!(
            run_model(&json!({ "model": "opus", "runModel": "" })),
            "opus"
        );
        assert_eq!(
            run_model(&json!({ "model": "opus", "runModel": "haiku" })),
            "haiku"
        );
        assert_eq!(run_model(&json!({})), "");
        assert_eq!(run_model(&json!({ "model": null })), "");
    }

    #[test]
    fn a_full_window_ahead_is_a_limit_and_room_in_every_window_is_no_answer() {
        let full = json!({ "usedPercent": 100, "windowDurationMins": 300, "resetsAt": 1792058400 });
        let p = live_limit(Some(&reply(full.clone(), Value::Null)), t0(), Flavour::Core)
            .unwrap()
            .unwrap();
        assert!(p.limited && p.no_turn && !p.allowed && !p.refused);
        assert_eq!(p.until, Some("2026-10-15T10:00:00Z".parse().unwrap()));
        assert_eq!(p.kind.as_deref(), Some("five_hour"));
        assert_eq!(
            p.detail.as_deref(),
            Some("account/rateLimits/read: 5h window at 100%")
        );
        let room = json!({ "usedPercent": 40, "windowDurationMins": 300, "resetsAt": 1792058400 });
        for r in [Some(reply(room, Value::Null)), Some(json!({})), None] {
            assert_eq!(live_limit(r.as_ref(), t0(), Flavour::Core), Ok(None));
        }
        // a reset already past is not a block
        let past = json!({ "usedPercent": 100, "windowDurationMins": 300, "resetsAt": 1700000000 });
        assert_eq!(
            live_limit(Some(&reply(past, Value::Null)), t0(), Flavour::Core),
            Ok(None)
        );
    }

    #[test]
    fn a_reached_type_or_a_no_alone_is_a_limit_with_no_reset() {
        let room = json!({ "usedPercent": 1, "resetsAt": 1792058400 });
        let mut r = reply(room.clone(), Value::Null);
        r["rateLimits"]["rateLimitReachedType"] = json!("workspace_member_usage_limit_reached");
        let p = live_limit(Some(&r), t0(), Flavour::Desktop)
            .unwrap()
            .unwrap();
        assert_eq!(p.until, None);
        assert_eq!(
            p.kind.as_deref(),
            Some("workspace_member_usage_limit_reached")
        );
        let mut r = reply(room, Value::Null);
        r["ordinaryUsageAllowed"] = json!(false);
        let p = live_limit(Some(&r), t0(), Flavour::Desktop)
            .unwrap()
            .unwrap();
        assert_eq!(p.kind, None);
        assert_eq!(
            p.detail.as_deref(),
            Some("account/rateLimits/read: included use not allowed")
        );
        // credits can carry a turn past a full window
        let full = json!({ "usedPercent": 100, "resetsAt": 1792058400 });
        let mut r = reply(full, Value::Null);
        r["rateLimits"]["credits"] = json!({ "hasCredits": true });
        assert_eq!(live_limit(Some(&r), t0(), Flavour::Core), Ok(None));
        // a window that does not read throws, as the cast does
        let bad = reply(json!({ "usedPercent": "x" }), Value::Null);
        assert!(live_limit(Some(&bad), t0(), Flavour::Core).is_err());
    }

    #[test]
    fn the_later_reset_wins_and_a_tie_goes_by_edition() {
        let week =
            |at: i64| json!({ "usedPercent": 100, "windowDurationMins": 10080, "resetsAt": at });
        let five =
            |at: i64| json!({ "usedPercent": 100, "windowDurationMins": 300, "resetsAt": at });
        let later = reply(five(1792058400), week(1792141200));
        let p = live_limit(Some(&later), t0(), Flavour::Core)
            .unwrap()
            .unwrap();
        assert_eq!(p.kind.as_deref(), Some("weekly"));
        let tie = reply(five(1792058400), week(1792058400));
        let core = live_limit(Some(&tie), t0(), Flavour::Core)
            .unwrap()
            .unwrap();
        let desktop = live_limit(Some(&tie), t0(), Flavour::Desktop)
            .unwrap()
            .unwrap();
        assert_eq!(core.kind.as_deref(), Some("weekly"));
        assert_eq!(desktop.kind.as_deref(), Some("five_hour"));
    }
}
