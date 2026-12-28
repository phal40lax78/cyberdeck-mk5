//! The phone steps done by the host itself, each alert handed to
//! data/outbox and its sender ([crate::outbox]) as
//! [Send-ChatqLiveAlert](src/phone.ps1) does:
//! - `phone-extras` ([Update-ChatqPhoneExtras](src/phone-extras.ps1)): the
//!   usage heads-ups, the VS Code tasks' alerts and the held summary's kick.
//!   Vector: native/vectors/overlay-phone-extras.json
//!   (tests/vectors/overlay-phone-extras.ps1); runner: tests/phone_extras.rs.
//! - `ask-phone` ([Send-ChatqResetAskAlert](src/phone.ps1)): the reset ask's
//!   alert. Vector: native/vectors/overlay-ask-phone.json
//!   (tests/vectors/overlay-ask-phone.ps1); runner: tests/ask_phone.rs.
//! - `live-alert` ([Send-ChatqLiveAlertFor](src/phone.ps1)): one alert about
//!   a chat you run yourself, its title and words. Vector:
//!   native/vectors/overlay-live-alert.json
//!   (tests/vectors/overlay-live-alert.ps1); runner: tests/live_alert.rs.
//!
//! What differs from the step, on purpose:
//! - a config.json that will not read, a task's file that read only repaired
//!   or lossy, or a jobs folder that cannot be listed (a queued count, a held
//!   title), is left to the step ([crate::host::act::needs_step]);
//! - the text of a failure is close, not .NET's own.

use crate::actions::{ActEnv, Out, read_cfg};
use crate::host::act::Acted;
use crate::host::extras::weigh;
use crate::notes::{ask_count, ask_head};
use crate::outbox::kick;
use crate::phone;
use crate::restarts::stopped_by_hand;
use crate::words::{clock_time, project_leaf, ps_int};
use chatq_core::gates::{held_summary_due_quiet, unroll};
use chatq_core::jobs::get_jobs;
use chatq_core::jobstore::{NewRow, held_title};
use chatq_core::json::{get, ieq, parse_tolerant_in, to_ps_string, truthy};
use chatq_core::live::{index::read_tail, tail::read_chunk_in, transcript::find_transcript_in};
use chatq_core::outbox::Entry;
use chatq_core::outcome::{asks, excerpt};
use chatq_core::paths::join;
use chatq_core::phonesetup::task_config;
use chatq_core::random::file_name;
use chatq_core::replyconfig::eq_false;
use chatq_core::tailscan::find_tail_records;
use chatq_core::time::{Flavour, date_of_in};
use chatq_core::title::format_title;
use chatq_core::transcript::{Last, last_turn};
use chatq_core::usagealert::{self, Claim};
use chatq_core::{fsx, outbox};
use chrono::DateTime;
use regex::Regex;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::SystemTime;

/// `$script:ChatqDot`
const DOT: char = '\u{b7}';

/// The three, each caught on its own as PowerShell's are. `args` is the
/// step's: the snapshot's `usage` and the `claudeHome` it was read for.
pub fn extras(env: &ActEnv, args: &Value, out: &mut Out) -> Result<Acted, String> {
    let cfg = Value::Object(read_cfg(env)?);
    if let Err(e) = usage_alerts(env, &cfg, args, out) {
        (out.quiet)(format!("phone: usage heads-up: {e}"));
    }
    if let Err(e) = task_alerts(env, &cfg, out) {
        (out.quiet)(format!("phone: VS Code task alerts: {e}"));
    }
    held_kick(env, &cfg, out);
    Ok(Acted {
        done: true,
        say: Vec::new(),
        request: Value::Null,
    })
}

/// [Send-ChatqResetAskAlert](src/phone.ps1) over the job's `keys` and `ask`:
/// `off`, `wait` while you are at the PC, or `sent`. `idleSeconds`, where
/// the job has it, is the idle time the pass measured, as the step takes it.
pub fn ask_phone(env: &ActEnv, args: &Value, out: &mut Out) -> Result<Acted, String> {
    let said = match reset_alert(env, args, out) {
        Ok(s) => s,
        Err(e) => {
            (out.quiet)(format!("phone: reset alert: {e}"));
            "off"
        }
    };
    Ok(Acted {
        done: said == "sent",
        say: Vec::new(),
        request: json!({ "said": said }),
    })
}

fn reset_alert(env: &ActEnv, args: &Value, out: &mut Out) -> Result<&'static str, String> {
    let ask = args.get("ask").filter(|a| truthy(Some(a)));
    let keys = match args.get("keys") {
        Some(Value::Array(k)) => k.iter().any(|k| truthy(Some(k))),
        k => truthy(k),
    };
    let Some(ask) = ask.filter(|_| keys) else {
        return Ok("off");
    };
    let cfg = Value::Object(read_cfg(env)?);
    if !phone::channel(&cfg) || !phone::live_alerts_on(&cfg) || !phone::event_on(&cfg, "limited") {
        return Ok("off");
    }
    let idle = || match args.get("idleSeconds") {
        None | Some(Value::Null) => crate::sys::idle_seconds(),
        Some(v) => v.as_f64(),
    };
    if !phone::phone_away(&cfg, env.fl, &idle)? {
        return Ok("wait");
    }
    // the step's `resetsAt` is ISO text; [crate::notes::ask_head] takes the
    // header's epoch ms
    let mut head = ask.clone();
    let at = date_of_in(get(Some(ask), "resetsAt"), env.fl, env.zone);
    if let Some(o) = head.as_object_mut() {
        o.retain(|k, _| !ieq(k, "resetsAt"));
        o.insert(
            "resetsAt".into(),
            at.map_or(Value::Null, |a| a.timestamp_millis().into()),
        );
    }
    let n = ps_int(get(Some(ask), "count"));
    let text = format!(
        "{} {DOT} {} can continue - answer on the PC",
        ask_head(&head, (env.now)(), env.zone),
        ask_count(&head)
    );
    // event limited for chats a VS Code window's restart cut off too: the
    // same ask, and phoneEvents has no word of its own for it
    hand_over(
        env,
        &Entry {
            event: "limited".into(),
            text,
            ..Entry::default()
        },
    )?;
    (out.always)(format!(
        "phone: reset alert for {n} chat{} handed to the outbox",
        if n == 1 { "" } else { "s" }
    ));
    Ok("sent")
}

/// The `live-alert` step's case over the job's args
/// ([crate::host::act::alert_job]): `stopped` for a done you stopped, `side`
/// for a side chat, else `sent`.
pub fn live_alert(env: &ActEnv, args: &Value, out: &mut Out) -> Result<Acted, String> {
    let outcome = Alert::of(env, args).send(env, out)?;
    Ok(Acted {
        done: outcome == "sent",
        say: Vec::new(),
        request: json!({ "outcome": outcome }),
    })
}

/// A field's text where the value counts as true.
fn given(v: Option<&Value>) -> Option<String> {
    v.filter(|v| truthy(Some(v))).map(|v| to_ps_string(Some(v)))
}

/// What the job says of the chat.
struct Alert<'a> {
    sid: String,
    event: String,
    job_id: Option<String>,
    entries: Vec<&'a Value>,
    /// the pass's text for the chat
    text: Option<&'a Value>,
    /// auto-continue's state for it
    auto: Option<&'a Value>,
    claude_home: String,
    cwd: String,
    /// the transcript: the pass's, else found
    path: Option<PathBuf>,
}

impl<'a> Alert<'a> {
    fn of(env: &ActEnv, args: &'a Value) -> Alert<'a> {
        let entries: Vec<&Value> = match args.get("entries") {
            Some(Value::Array(a)) => a.iter().filter(|e| truthy(Some(e))).collect(),
            e => e.filter(|e| truthy(Some(e))).into_iter().collect(),
        };
        let sid = to_ps_string(args.get("sessionId"));
        let text = args.get("text").filter(|t| truthy(Some(t)));
        let cwd = to_ps_string(get(entries.first().copied(), "Cwd"));
        let mut claude_home = to_ps_string(args.get("claudeHome"));
        if claude_home.is_empty() {
            claude_home = join(&env.respawn.home(&env.paths.root), ".claude");
        }
        let path = given(get(text, "path"))
            .map(PathBuf::from)
            .or_else(|| find_transcript_in(Path::new(&claude_home), &cwd, &sid, env.fl));
        Alert {
            event: to_ps_string(args.get("event")),
            job_id: given(args.get("jobId")),
            auto: args.get("auto").filter(|a| truthy(Some(a))),
            sid,
            entries,
            text,
            claude_home,
            cwd,
            path,
        }
    }

    fn last(&self, env: &ActEnv) -> Result<Option<Last>, String> {
        match &self.path {
            Some(p) => last_turn(p, env.fl, env.zone),
            None => Ok(None),
        }
    }

    /// [Test-ChatqSideTranscript](src/phone.ps1): its first line says so.
    fn side(&self, env: &ActEnv) -> bool {
        let Some(c) = self
            .path
            .as_ref()
            .and_then(|p| read_chunk_in(p, 4096, env.fl))
        else {
            return false;
        };
        let first = c.head.split('\n').next().unwrap_or_default();
        first.to_lowercase().contains(r#""issidechain":true"#)
    }

    /// The title as the chat's row has it: what the pass read, else the
    /// transcript's own records, else a held title, the first prompt or the
    /// registry's name. A phone-made chat Claude has not titled goes by the
    /// title its jobs hold, never its prompt's first line: the alert's text
    /// crosses the push service.
    fn title(&self, env: &ActEnv) -> Result<String, String> {
        let tx = |k: &str| given(get(self.text, k));
        let mut title = tx("customTitle")
            .or_else(|| tx("sidecar"))
            .or_else(|| tx("aiTitle"));
        let first = tx("first");
        if title.is_none()
            && first.is_none()
            && let Some(p) = &self.path
        {
            let r = find_tail_records(p, 0, 1048576, false, env.fl, env.zone)
                .map_err(|e| format!("transcript: {e}"))?;
            title = r
                .custom_title
                .filter(|t| !t.is_empty())
                .or(r.ai_title)
                .filter(|t| !t.is_empty());
        }
        let row = NewRow {
            provider: "claude".into(),
            id: self.sid.clone(),
            ..NewRow::default()
        };
        let title = title
            .or_else(|| held_title(&env.paths, &row, env.fl, env.zone).filter(|t| !t.is_empty()))
            .or(first)
            .or_else(|| given(get(self.entries.first().copied(), "Name")));
        Ok(title.map_or_else(|| "a chat".into(), |t| format_title(&t, 60)))
    }

    /// [Get-ChatqLiveWaitWhat](src/phone.ps1): the registry's `waitingFor`
    /// and the tool the transcript's last tool call names.
    fn waits_for(&self, env: &ActEnv) -> Option<String> {
        let waiting = self
            .entries
            .iter()
            .find_map(|e| match get(Some(e), "WaitingFor") {
                Some(Value::String(w)) if !w.trim().is_empty() => Some(w.trim().to_string()),
                _ => None,
            });
        static CALL: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#""type":"tool_use","id":"[^"]*","name":"([^"]+)""#).unwrap()
        });
        let tool = self
            .path
            .as_ref()
            .and_then(|p| read_tail(p, 262144, env.fl))
            .and_then(|t| CALL.captures_iter(&t).last().map(|c| c[1].to_string()))
            .map(|t| {
                if ieq(&t, "AskUserQuestion") {
                    "a question".into()
                } else if ieq(&t, "ExitPlanMode") {
                    "the plan".into()
                } else {
                    t
                }
            });
        match (waiting, tool) {
            (Some(w), Some(t)) => Some(format!("{w} ({t})")),
            (w, t) => w.or(t),
        }
    }

    /// [Get-ChatqLiveAlertText](src/phone.ps1)
    fn words(&self, env: &ActEnv, event: &str, title: &str) -> Result<String, String> {
        if ieq(event, "needs input") {
            let what = self
                .waits_for(env)
                .map_or_else(String::new, |w| format!(": {w}"));
            let mut t = format!("{title} {DOT} waiting on you{what}");
            let project = project_leaf(&self.cwd, env.fl);
            if !project.is_empty() {
                t.push_str(&format!(" {DOT} {project}"));
            }
            return Ok(t);
        }
        let turn = self.last(env)?;
        let state = to_ps_string(get(self.auto, "state"));
        let will = ieq(&state, "armed") || ieq(&state, "due");
        let at = to_ps_string(get(self.auto, "at"));
        let Some(t) = turn else {
            return Ok(format!("{title} {DOT} finished"));
        };
        if t.limit {
            let mut s = format!("{title} {DOT} stopped by the usage limit");
            if will {
                s.push_str(&format!(" {DOT} auto-continues {at}"));
                return Ok(s);
            }
            if let Some(r) = t.resets_at {
                s.push_str(&format!(" until {}", env.zone.wall(r).format("%H:%M")));
            }
            if let Some(tag) = given(get(self.auto, "tag")) {
                s.push_str(&format!(" {DOT} {tag}"));
            }
            return Ok(s);
        }
        if t.overloaded {
            let mut s = format!("{title} {DOT} stopped - Claude was overloaded");
            if will {
                s.push_str(&format!(" {DOT} auto-continues {at}"));
            }
            return Ok(s);
        }
        let mut x = String::new();
        if ieq(&t.kind, "assistant") {
            let ex = excerpt(&t.text, 200);
            if !ex.is_empty() {
                let asked = if asks(&t.text, env.fl) { "asks: " } else { "" };
                x = format!(" {DOT} {asked}\"{ex}\"");
            }
        }
        Ok(format!("{title} {DOT} finished{x}"))
    }

    fn send(&self, env: &ActEnv, out: &mut Out) -> Result<&'static str, String> {
        let sid = &self.sid;
        if ieq(&self.event, "done") && self.last(env)?.is_some_and(|l| stopped_by_hand(&l)) {
            (out.quiet)(format!("phone: no done alert for {sid} - you stopped it"));
            return Ok("stopped");
        }
        if self.side(env) {
            return Ok("side");
        }
        let title = self.title(env)?;
        // a turn the usage limit ended did not finish: it alerts as the limit
        // it is, where phoneEvents lets limited through - else a list with
        // done alone would swallow it
        let mut event = self.event.clone();
        if ieq(&event, "done")
            && self.path.is_some()
            && phone::event_on(&Value::Object(read_cfg(env)?), "limited")
            && self.last(env)?.is_some_and(|l| l.limit)
        {
            event = "limited".into();
        }
        let text = self.words(env, &event, &title)?;
        // 0 only for a limited with a continue waiting: nothing to do but see it
        let priority = if ieq(&event, "needs input") {
            2
        } else if ieq(&event, "limited") && self.job_id.is_some() {
            0
        } else {
            1
        };
        let home = account(env, &self.claude_home);
        hand_over(
            env,
            &Entry {
                event: event.clone(),
                text,
                priority,
                session_id: sid.clone(),
                title: title.clone(),
                cwd: self.cwd.clone(),
                path: self
                    .path
                    .as_ref()
                    .map_or_else(String::new, |p| p.to_string_lossy().into_owned()),
                home: Some(home).filter(|h| !h.is_empty()),
                job_id: self.job_id.clone().unwrap_or_default(),
                ..Entry::default()
            },
        )?;
        (out.always)(format!(
            "phone: {event} alert for {sid} ({title}) handed to the outbox"
        ));
        Ok("sent")
    }
}

/// [Send-ChatqLiveAlert](src/phone.ps1): the file written and a sender
/// started for it.
fn hand_over(env: &ActEnv, e: &Entry) -> Result<(), String> {
    outbox::write(&env.paths, e, &file_name(16), (env.now)()).map_err(|e| e.to_string())?;
    kick(env);
    Ok(())
}

/// The account a Claude figure is for, empty for the default one.
fn account(env: &ActEnv, claude_home: &str) -> String {
    let cut = |s: &str| s.trim_end_matches(['\\', '/']).to_string();
    let default = join(&env.respawn.home(&env.paths.root), ".claude");
    if claude_home.is_empty() || ieq(&cut(claude_home), &cut(&default)) {
        String::new()
    } else {
        claude_home.to_string()
    }
}

/// [Update-ChatqUsageAlerts](src/phone-extras.ps1)
fn usage_alerts(env: &ActEnv, cfg: &Value, args: &Value, out: &mut Out) -> Result<(), String> {
    let toast = !get(Some(cfg), "toast").is_some_and(eq_false);
    if (!phone::channel(cfg) && !toast) || (!toast && !phone::event_on(cfg, "usage")) {
        return Ok(());
    }
    let now = (env.now)();
    let usage = args.get("usage");
    let claude_home = to_ps_string(args.get("claudeHome"));
    let acct = account(env, &claude_home);
    // what each says, worked out before anything is claimed: a reset no
    // date can hold claims nothing
    let mut said = Vec::new();
    let mut claims = Vec::new();
    for w in weigh(usage, cfg, now.timestamp_millis()) {
        let who = if ieq(&w.provider, "claude") {
            acct.as_str()
        } else {
            ""
        };
        let rk = w.reset_key();
        let keys: Vec<String> = w
            .crossed
            .iter()
            .map(|t| format!("t|{}|{who}|{}|{t}|{rk}", w.provider, w.label))
            .collect();
        let reset = match w.resets_at {
            Some(ms) => Some(
                DateTime::from_timestamp_millis(ms.round_ties_even() as i64)
                    // [DateTimeOffset]'s own span, years 1 to 9999
                    .filter(|_| (-62_135_596_800_000.0..=253_402_300_799_999.0).contains(&ms))
                    .ok_or_else(|| format!("a reset out of range: {ms}"))?,
            ),
            None => None,
        };
        let Some(top) = keys.last().cloned() else {
            continue;
        };
        claims.push(Claim { top, keys });
        said.push((w, reset));
    }
    if claims.is_empty() {
        return Ok(());
    }
    let store = usagealert::Ctx {
        paths: &env.paths,
        now,
        fl: env.fl,
        zone: env.zone,
    };
    let go = usagealert::claim_all(&store, &claims)?;
    let jobs = get_jobs(&env.paths.queue_dir(), env.fl, env.zone);
    for ((w, reset), _) in said.into_iter().zip(go).filter(|(_, go)| *go) {
        let n = jobs
            .iter()
            .filter(|j| {
                ieq(&to_ps_string(get(Some(j), "state")), "queued")
                    && ieq(&to_ps_string(get(Some(j), "provider")), &w.provider)
            })
            .count();
        let mut text = format!("{} {} at {}%", w.provider, w.label, w.percent);
        if let Some(at) = reset {
            let at = clock_time(env.zone.wall(at), env.zone.wall(now));
            text.push_str(&format!(" {DOT} resets {at}"));
        }
        if n > 0 {
            text.push_str(&format!(" {DOT} {n} queued"));
        }
        hand_over(
            env,
            &Entry {
                event: "usage".into(),
                text: text.clone(),
                kind: "threshold".into(),
                ..Entry::default()
            },
        )?;
        (out.always)(format!(
            "phone: usage heads-up handed to the outbox - {text}"
        ));
    }
    Ok(())
}

/// The `*.json` files in data/task-alerts, by name ordinally.
pub fn task_files(env: &ActEnv) -> Vec<(String, std::path::PathBuf)> {
    let Ok(rd) = fs::read_dir(env.paths.task_alerts()) else {
        return Vec::new();
    };
    let mut files: Vec<_> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(n, _)| n.to_ascii_lowercase().ends_with(".json"))
        .collect();
    files.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    files
}

/// `$isInt`: an int, a long, or a whole double. Windows PowerShell reads a
/// number with a point as a decimal, which is none of them.
fn whole(v: Option<&Value>, fl: Flavour) -> Option<f64> {
    let Some(Value::Number(n)) = v else {
        return None;
    };
    if let Some(i) = n.as_i64() {
        return Some(i as f64);
    }
    n.as_f64()
        .filter(|f| fl == Flavour::Core && n.is_f64() && f.fract() == 0.0)
}

/// `[int64]$x` of a whole number.
fn int64(f: f64) -> Result<i64, String> {
    if f >= i64::MIN as f64 && f < i64::MAX as f64 {
        Ok(f as i64)
    } else {
        Err(format!("{f} is out of range"))
    }
}

/// `-replace '\s+', ' '` and `.Trim()`
fn squeezed(v: Option<&Value>) -> String {
    let s = to_ps_string(v);
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// [Format-ChatqTaskTime](src/phone-extras.ps1): 41s, 2m 14s, 1h 5m
fn task_time(s: i64) -> String {
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m {}s", s / 60, s % 60)
    } else {
        format!("{}h {}m", s / 3600, (s % 3600) / 60)
    }
}

/// A task's file that is one: its name, seconds, exit code, when it ended
/// and its folder.
struct Task {
    name: String,
    seconds: i32,
    exit: i64,
    ended: i64,
    folder: String,
}

/// None for a file that is not a task's.
fn task_of(bytes: &[u8], fl: Flavour) -> Result<Option<Task>, String> {
    let v = parse_tolerant_in(bytes, fl).value;
    // `$a = $raw | ConvertFrom-Json`: pwsh 7 hands on a list of one as its item
    let a = match fl {
        Flavour::Core => unroll(v.as_ref()),
        Flavour::Desktop => v.as_ref(),
    };
    let Some(a) = a.filter(|a| a.is_object()) else {
        return Ok(None);
    };
    let field = |k: &str| get(Some(a), k);
    if !ieq(&to_ps_string(field("kind")), "task") || to_ps_string(field("name")).is_empty() {
        return Ok(None);
    }
    let (Some(seconds), Some(exit), Some(ended)) = (
        whole(field("seconds"), fl).filter(|s| *s >= 0.0),
        whole(field("exitCode"), fl),
        whole(field("endedAt"), fl),
    ) else {
        return Ok(None);
    };
    Ok(Some(Task {
        name: squeezed(field("name")),
        seconds: i32::try_from(int64(seconds)?)
            .map_err(|_| format!("{seconds} is out of range"))?,
        exit: int64(exit)?,
        ended: int64(ended)?,
        folder: squeezed(field("folder")),
    }))
}

impl Task {
    /// [Format-ChatqTaskAlertText](src/phone-extras.ps1)
    fn text(&self) -> String {
        let Task { name, exit, .. } = self;
        let when = task_time(i64::from(self.seconds));
        let mut text = if *exit == 0 {
            format!("{name} {DOT} finished, {when}")
        } else {
            format!("{name} {DOT} failed, exit {exit}, {when}")
        };
        if !self.folder.is_empty() {
            text.push_str(&format!(" {DOT} {}", self.folder));
        }
        text
    }
}

/// [Update-ChatqTaskAlerts](src/phone-extras.ps1): each file taken by
/// deleting it, so of two hosts only the one whose delete went through
/// goes on.
fn task_alerts(env: &ActEnv, cfg: &Value, out: &mut Out) -> Result<(), String> {
    let (alerts, min) = task_config(cfg);
    let now_ms = (env.now)().timestamp_millis();
    for (file, path) in task_files(env) {
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        if fs::remove_file(&path).is_err() {
            continue;
        }
        let Some(t) = task_of(&bytes, env.fl)? else {
            (out.always)(format!(
                "phone: a VS Code task's file did not read - dropped ({file})"
            ));
            continue;
        };
        let text = t.text();
        if now_ms.saturating_sub(t.ended) > 30 * 60000 {
            (out.always)(format!(
                "phone: a VS Code task's alert over 30 min old - dropped - {text}"
            ));
            continue;
        }
        if !alerts || i64::from(t.seconds) < min {
            continue;
        }
        hand_over(
            env,
            &Entry {
                event: if t.exit == 0 { "done" } else { "failed" }.into(),
                text: text.clone(),
                priority: 1,
                title: t.name.clone(),
                kind: "task".into(),
                ..Entry::default()
            },
        )?;
        (out.always)(format!("phone: VS Code task handed to the outbox - {text}"));
    }
    Ok(())
}

/// [Update-ChatqHeldKick](src/phone-extras.ps1), its gates asked again here:
/// the pass that queued this asked them a moment ago.
fn held_kick(env: &ActEnv, cfg: &Value, out: &mut Out) {
    let now = (env.now)();
    let due = held_summary_due_quiet(
        &env.paths,
        cfg,
        None,
        SystemTime::from(now),
        now,
        now,
        env.zone,
    );
    if due && !fsx::lock_held(&env.paths.outbox_lock()) {
        kick(env);
        (out.always)(
            "phone: quiet hours over with alerts held - the sender started for the summary".into(),
        );
    }
}
