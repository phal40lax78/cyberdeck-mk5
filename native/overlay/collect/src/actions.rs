//! The panel's settings, the chip's reload answer, the crash and auto-continue
//! switches, the answered-jobs close and the host's start, done by the host
//! itself: the `startup`, `config`, `reload-answer`, `crash-on`/`crash-off`, `auto-on`/`auto-ask`/
//! `auto-off`, `auto-notice` and `answered-jobs` ops of the overlay host's act
//! step, carried out here. "The step" below is the PowerShell one the vector
//! froze. Each answers `{done, say, request}` ([Acted]): the host says it
//! again as it does a step's ([crate::host::act]). Vector:
//! native/vectors/overlay-actions.json; runner: tests/actions.rs.
//!
//! `auto-chip` (a `dont` takes a job, its prompt, log and attach folder
//! away; a `continue` queues a job and starts the watcher) is
//! [crate::autochip]'s, the step only where the jobs folder will not list.
//!
//! What differs from the step, on purpose:
//! - config.json is written as chatqd writes a job ([to_pretty]), and one
//!   that exists but will not read, was repaired or lossy on reading, holds a
//!   date or is no object is left as it is - the verb fails and is logged -
//!   where the step would write `{}` over an unreadable one;
//! - answered-jobs writes Update-only: a job file removed meanwhile stays
//!   removed, where the step's job completion writes it back;
//! - an opacity that is `NaN` is refused (the step would write `NaN`);
//! - the texts of a failure the PowerShell cast or ValidateSet throws are
//!   close, not its own;
//! - a failure's log line is written every time, not once in 5 minutes as
//!   the step's log keeps a line not marked `always`.

use crate::autostate::{AutoConfig, read_auto};
use crate::config::{auto_continue, auto_continue_crash, parse_double, ps_int_round};
use crate::host::act::Acted;
use crate::host::events::{Balloon, cut};
use crate::marks;
use crate::outbox::Outbox;
use crate::respawn::Respawn;
use crate::types::CiMap;
use chatq_core::fsx;
use chatq_core::gates::unroll;
use chatq_core::jobs::{Written, find_exact, finish_job, get_jobs};
use chatq_core::json::{eq_true, get, ieq, to_pretty, to_ps_string, truthy};
use chatq_core::paths::{Paths, join};
use chatq_core::replystate;
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use serde_json::{Map, Value, json};
use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

type Now = Arc<dyn Fn() -> Instant + Send + Sync>;
type Racer = Arc<dyn Fn(&std::path::Path, &str) + Send + Sync>;

/// Where the verbs read and write, the edition and zone the step would run
/// in, and the clock.
#[derive(Clone)]
pub struct ActEnv {
    pub paths: Paths,
    pub fl: Flavour,
    pub zone: Zone,
    pub now: Now,
    /// the wait between two looks of [ask_watch]
    pub nap: Arc<dyn Fn(Duration) + Send + Sync>,
    /// the watcher [ask_watch] starts again
    pub respawn: Respawn,
    /// how the outbox's sender is started ([crate::outbox::kick])
    pub outbox: Outbox,
    /// the `not queued` lines the look-queue step said: `$script:ChatqAutoSaid`,
    /// kept as long as the host
    pub said: crate::lookqueue::Said,
    /// called with the auto folder and a marker's key just before the
    /// exclusive create of it ([crate::lookstep::look_queue]): where a test
    /// has another scan make the marker first
    pub racer: Racer,
}

impl ActEnv {
    /// The machine's clock.
    pub fn new(paths: Paths, fl: Flavour, zone: Zone) -> ActEnv {
        ActEnv {
            paths,
            fl,
            zone,
            now: Arc::new(chrono::Utc::now),
            nap: Arc::new(std::thread::sleep),
            respawn: Respawn::unwired(),
            outbox: Outbox::unwired(),
            said: Default::default(),
            racer: Arc::new(|_, _| {}),
        }
    }

    fn data(&self, name: &str) -> PathBuf {
        PathBuf::from(join(&self.paths.data, name))
    }
}

/// Where the host's log lines go: `always`, kept every time;
/// `quiet`, the ones kept once in 5 minutes. chatq-core's, which the
/// auto scan writes its lines to.
pub use chatq_core::autoscan::Out;

// ------------------------------------------------------------- the pieces

/// `$o.PSObject.Properties[$Name]`: a name in any case.
fn find_ci<'a>(m: &'a Map<String, Value>, name: &str) -> Option<&'a Value> {
    m.get(name)
        .or_else(|| m.iter().find(|(k, _)| ieq(k, name)).map(|(_, v)| v))
}

/// The value set where the name is, in any case, else added.
fn set_ci(m: &mut Map<String, Value>, name: &str, v: Value) {
    let key = m
        .keys()
        .find(|k| *k == name)
        .or_else(|| m.keys().find(|k| ieq(k, name)))
        .cloned();
    m.insert(key.unwrap_or_else(|| name.to_string()), v);
}

/// The lock of data/`name`: `fsx::lock_for`'s 3 s.
fn lock(env: &ActEnv, name: &str) -> Result<File, String> {
    fsx::lock_for(&env.data(name), Duration::from_secs(3))
        .ok_or_else(|| format!("data/{name} is held by another process"))
}

/// config.json, as a write may rest on it: an object, `{}` where the file
/// is missing or holds nothing. Err for what the step would put `{}` or a
/// changed copy over: a file that will not read, was repaired or lossy, or is
/// no object. A date string (a phone's `reply.pairedAt`) stays the string it
/// was, as 5.1's step keeps it; pwsh 7's step would write it again in its own
/// form, and every reader takes either.
pub(crate) fn read_cfg(env: &ActEnv) -> Result<Map<String, Value>, String> {
    let p = env.paths.config();
    let Some((_, t)) = fsx::read_json_raw(&p, env.fl) else {
        if !p.exists() {
            return Ok(Map::new());
        }
        let blank = std::fs::read(&p).is_ok_and(|b| {
            String::from_utf8_lossy(&b)
                .trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
                .is_empty()
        });
        return if blank {
            Ok(Map::new())
        } else {
            Err("config.json cannot be read - left as it is".into())
        };
    };
    if t.repaired || t.lossy {
        return Err("config.json did not read as written - left as it is".into());
    }
    match t.value {
        Some(Value::Object(m)) => Ok(m),
        Some(v) if !truthy(Some(&v)) => Ok(Map::new()),
        _ => Err("config.json is no object - left as it is".into()),
    }
}

/// config.json locked, read, `change`d and saved. Public for
/// the desk device's ops (chatq-overlay's device/ops.rs).
pub fn with_config(
    env: &ActEnv,
    change: impl FnOnce(&mut Map<String, Value>) -> Result<(), String>,
) -> Result<(), String> {
    let _held = lock(env, "config.lock")?;
    let mut cfg = read_cfg(env)?;
    change(&mut cfg)?;
    fsx::save_private(&env.paths.config(), &to_pretty(&Value::Object(cfg)))
        .map_err(|e| e.to_string())
}

/// data/auto-continue.json read again under its lock, `change`d and written
/// whole.
pub(crate) fn update_auto(
    env: &ActEnv,
    change: impl FnOnce(&mut AutoConfig),
) -> Result<(), String> {
    chatq_core::autoscan::conf::update_auto(&env.paths, env.fl, env.zone, change)
}

pub(crate) fn balloon(text: &str, ms: i32) -> Map<String, Value> {
    let b = Balloon {
        ms,
        ..Balloon::new(text)
    };
    let mut m = Map::new();
    m.insert("kind".into(), json!("balloon"));
    m.insert("click".into(), json!(b.kind));
    m.insert("icon".into(), json!(b.icon));
    m.insert("keys".into(), json!(b.keys));
    m.insert("ms".into(), json!(b.ms));
    m.insert("text".into(), json!(cut(&b.text)));
    m.insert("title".into(), json!(b.title));
    m
}

fn said(word: &str, about: &str, text: &str, tone: &str, keep: i64) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("kind".into(), json!("said"));
    m.insert("about".into(), json!(about));
    m.insert("ms".into(), json!(keep * 1000));
    m.insert("said".into(), json!(word));
    m.insert("text".into(), json!(text));
    m.insert("tone".into(), json!(tone));
    m
}

fn acted(done: bool, say: Vec<Map<String, Value>>) -> Acted {
    Acted {
        done,
        say,
        request: Value::Null,
    }
}

// ------------------------------------------------------------------ verbs

/// `config <name> <value>`: a setting of the panel's box, clamped as the
/// step clamps it and set in config.json's `overlay` section
/// (the chip's and the box's settings). Done: saved.
pub fn config(env: &ActEnv, verb: &str, out: &mut Out) -> Result<Acted, String> {
    let w: Vec<&str> = verb.split(' ').collect();
    let name = w.get(1).copied().unwrap_or("");
    let raw = w.get(2).copied();
    let int = |lo: i32, hi: i32| -> Result<Value, String> {
        let v = raw.map_or(Value::Null, |s| Value::String(s.to_string()));
        let n = ps_int_round(&v, env.fl).ok_or_else(|| {
            format!(
                "Cannot convert value \"{}\" to type \"System.Int32\".",
                raw.unwrap_or("")
            )
        })?;
        Ok(json!(n.max(lo).min(hi)))
    };
    let set = || -> Result<(), String> {
        if name.is_empty() {
            return Err("Cannot index into a hashtable with a null key".into());
        }
        let value = match name {
            "opacity" => {
                let x = parse_double(raw.unwrap_or(""), env.fl).ok_or_else(|| {
                    format!("Exception calling \"Parse\" with \"2\" argument(s): the input \"{}\" is no number", raw.unwrap_or(""))
                })?;
                if x.is_nan() {
                    return Err("opacity is not a number".into());
                }
                // Math.Round(x, 2) is the value times 100 rounded half to even
                let r = (x.clamp(0.3, 1.0) * 100.0).round_ties_even() / 100.0;
                if r.fract() == 0.0 {
                    json!(r as i64)
                } else {
                    json!(r)
                }
            }
            "maxRows" => int(1, 30)?,
            "hudSize" | "characterSize" => int(50, 200)?,
            "recent" => int(0, 20)?,
            _ => raw.map_or(Value::Null, |s| Value::String(s.to_string())),
        };
        with_config(env, |cfg| {
            let mut o = match find_ci(cfg, "overlay") {
                Some(v) if truthy(Some(v)) => match v {
                    Value::Object(m) => m.clone(),
                    _ => return Err("config.json's overlay is no object".into()),
                },
                _ => Map::new(),
            };
            set_ci(&mut o, name, value);
            set_ci(cfg, "overlay", Value::Object(o));
            Ok(())
        })
    };
    match set() {
        Ok(()) => {
            (out.always)(format!("settings: {name} from the panel"));
            Ok(acted(true, Vec::new()))
        }
        Err(e) => {
            (out.quiet)(format!("panel config: {e}"));
            Ok(acted(false, Vec::new()))
        }
    }
}

/// `crash-on` or `crash-off`: config.json's autoContinueCrash set where it
/// says otherwise. Done: set.
pub fn crash(env: &ActEnv, verb: &str, out: &mut Out) -> Result<Acted, String> {
    let on = ieq(verb, "crash-on");
    let cfg = chatq_core::config::read_config(&env.paths.config(), env.fl);
    let now = auto_continue_crash(&cfg, env.fl)
        .ok_or_else(|| "Cannot convert the autoContinueCrash value to a string.".to_string())?;
    if now == on {
        return Ok(acted(false, Vec::new()));
    }
    match with_config(env, |m| {
        set_ci(m, "autoContinueCrash", Value::Bool(on));
        Ok(())
    }) {
        Ok(()) => {
            (out.always)(format!(
                "crash continue {} from the panel",
                if on { "on" } else { "off" }
            ));
            Ok(acted(true, Vec::new()))
        }
        Err(e) => {
            (out.quiet)(format!("settings: {e}"));
            Ok(acted(false, Vec::new()))
        }
    }
}

/// `reload-answer <pid>:<id> reload|later`: the window's ask answered
/// (the reload answer's file), `reloads` the asks the panel has,
/// `[{pid, id, window}]`. Done: answered.
pub fn reload_answer(
    env: &ActEnv,
    verb: &str,
    reloads: &Value,
    out: &mut Out,
) -> Result<Acted, String> {
    let w: Vec<&str> = verb.split(' ').collect();
    let key = w.get(1).copied().unwrap_or("");
    let answer = w.get(2).copied().unwrap_or("");
    let ask = reloads.as_array().and_then(|a| {
        a.iter().find(|r| {
            r.is_object()
                && format!(
                    "{}:{}",
                    to_ps_string(get(Some(r), "pid")),
                    to_ps_string(get(Some(r), "id"))
                ) == key
        })
    });
    let Some(ask) = ask else {
        (out.quiet)(format!("reload: {answer}, for an ask no window has now"));
        return Ok(acted(false, Vec::new()));
    };
    let pid = match ps_int_round(get(Some(ask), "pid").unwrap_or(&Value::Null), env.fl) {
        Some(p) => p,
        None => {
            (out.quiet)(format!(
                "panel reload-answer: Cannot convert value \"{}\" to type \"System.Int32\".",
                to_ps_string(get(Some(ask), "pid"))
            ));
            return Ok(acted(false, Vec::new()));
        }
    };
    if !(ieq(answer, "reload") || ieq(answer, "later")) {
        (out.quiet)(format!(
            "panel reload-answer: Cannot validate argument on parameter 'Answer'. The argument \"{answer}\" does not belong to the set \"reload,later\" specified by the ValidateSet attribute."
        ));
        return Ok(acted(false, Vec::new()));
    }
    // the signal file: one compact object, no BOM, its failure let go
    let at = (env.now)().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string();
    let body = json!({ "id": to_ps_string(get(Some(ask), "id")), "answer": answer, "at": at });
    let dir = env.data("reload-answer");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(format!("{pid}.json")), body.to_string());
    (out.always)(format!("reload: {answer}, to the window of pid {pid}"));
    let window = to_ps_string(get(Some(ask), "window"));
    let w = if window.is_empty() {
        "the VS Code window".to_string()
    } else {
        window
    };
    let text = if ieq(answer, "reload") {
        format!("{w} reloads - within 2 s")
    } else {
        format!("left for later - the notice is still in {w}")
    };
    Ok(acted(
        true,
        vec![said("reload", &format!("reload:{pid}"), &text, "dim", 6)],
    ))
}

/// The one-time notice: said where the switch is on and it was not said
/// before, and then marked said. A failure is logged; what was said stays.
fn notice(env: &ActEnv, say: &mut Vec<Map<String, Value>>, out: &mut Out) {
    let r = (|| -> Result<(), String> {
        let st = read_auto(
            &env.paths.config(),
            &env.paths.auto_state(),
            env.fl,
            env.zone,
        )?;
        if !st.on || st.noticed {
            return Ok(());
        }
        say.push(balloon(
            "chatq now continues chats the usage limit cuts off from here on, a minute after the reset. Settings (the gear) > Cut off > Ask or Leave changes it.",
            10_000,
        ));
        update_auto(env, |s| s.noticed = true)
    })();
    if let Err(e) = r {
        (out.quiet)(format!("auto-continue notice: {e}"));
    }
}

/// `auto-on`, `auto-ask` or `auto-off`, as written: config.json's
/// autoContinue set (to on from another mode, its `since` is now), and, set on
/// and not `closing`, the notice. Done: set.
pub fn auto_verb(env: &ActEnv, verb: &str, closing: bool, out: &mut Out) -> Result<Acted, String> {
    let value = match verb.get(..5) {
        Some(p) if ieq(p, "auto-") => &verb[5..],
        _ => return Ok(acted(false, Vec::new())),
    };
    if !["on", "ask", "off"].iter().any(|w| ieq(value, w)) {
        return Ok(acted(false, Vec::new()));
    }
    let set = with_config(env, |m| {
        let now = auto_continue(&Value::Object(m.clone()), env.fl)
            .ok_or_else(|| "Cannot convert the autoContinue value to a string.".to_string())?;
        // turned on now: only cut-offs from here on are continued; a
        // failure of it is let go
        if ieq(value, "on") && now != "on" {
            let at = env.zone.wall((env.now)());
            let _ = update_auto(env, |s| s.since = Some(at));
        }
        set_ci(m, "autoContinue", Value::String(value.to_string()));
        Ok(())
    });
    let mut say = Vec::new();
    match set {
        Ok(()) => {
            (out.always)(format!("auto-continue {value} from overlay-cmd"));
            if ieq(value, "on") && !closing {
                notice(env, &mut say, out);
            }
            Ok(acted(true, say))
        }
        Err(e) => {
            (out.quiet)(format!("auto-continue: {e}"));
            Ok(acted(false, Vec::new()))
        }
    }
}

/// `auto-notice`: the notice a switch set on while a close by hand was on
/// its way left for later. Never done.
pub fn auto_notice(env: &ActEnv, out: &mut Out) -> Result<Acted, String> {
    let mut say = Vec::new();
    notice(env, &mut say, out);
    Ok(acted(false, say))
}

/// `answered-jobs`: each id looked up again and, still `needs-input`,
/// skipped. Done: any skipped. Err where a job could not be written, after the
/// rest were: the host asks for the ids again.
pub fn answered(env: &ActEnv, ids: &[String], out: &mut Out) -> Result<Acted, String> {
    let mut done = false;
    let mut failed: Option<String> = None;
    for id in ids.iter().filter(|i| !i.is_empty()) {
        // a reply may have requeued it since the pass looked
        let jobs = get_jobs(&env.paths.queue_dir(), env.fl, env.zone);
        let Some(cur) = find_exact(&jobs, id) else {
            continue;
        };
        if !ieq(&to_ps_string(get(Some(cur), "state")), "needs-input") {
            continue;
        }
        let jid = to_ps_string(get(Some(cur), "id"));
        let result = json!({ "kind": "skipped", "reason": "answered in the chat" });
        match finish_job(
            &env.paths,
            &jid,
            (&["needs-input"], "skipped", "answered in the chat"),
            result,
            (env.fl, (env.now)(), Some(env.zone)),
        ) {
            Ok(Written::Saved(_)) => {
                (out.quiet)(format!("job {id} skipped: answered in the chat"));
                done = true;
            }
            Ok(Written::Left) => {}
            Err(e) => {
                failed.get_or_insert_with(|| format!("job {id}: {e}"));
            }
        }
    }
    match failed {
        Some(e) => Err(e),
        None => Ok(acted(done, Vec::new())),
    }
}

// -------------------------------------------------- the reset ask, startup

/// Whether any job in the store is `queued`. Err where the folder cannot be
/// listed, which reads as no jobs.
fn queued_now(env: &ActEnv) -> Result<bool, ()> {
    if crate::host::act::queue_unlistable(env) {
        return Err(());
    }
    Ok(get_jobs(&env.paths.queue_dir(), env.fl, env.zone)
        .iter()
        .any(|j| ieq(&to_ps_string(get(Some(j), "state")), "queued")))
}

/// `ask-watch`: the wait for the watcher over a request that started nothing:
/// the request checked every half second until `up` (a watcher holds the lock,
/// or nothing is queued), or `failed` 10 s after the request - said in a
/// balloon - or 12 s are over, `waiting`. A watcher that was up (`alive`) and
/// is gone with a job queued is started again, once
/// ([crate::respawn::start_process]), and its 10 s begin there. Done: always.
/// request {watcher}. A jobs folder that cannot be listed says so and is
/// `failed`: whether a job waits is not guessed.
pub fn ask_watch(env: &ActEnv, alive: bool) -> Result<Acted, String> {
    let began = (env.now)();
    let mut at = began;
    let mut respawned = false;
    let mut say = Vec::new();
    loop {
        let now = (env.now)();
        let queued = if crate::watch::alive(&env.paths.lock()) {
            Ok(false)
        } else {
            queued_now(env)
        };
        let Ok(queued) = queued else {
            let t = "the queue folder cannot be listed - the watcher was not checked.";
            say.push(balloon(t, Balloon::new(t).ms));
            return Ok(Acted {
                done: true,
                say,
                request: json!({ "watcher": "failed" }),
            });
        };
        let w = if !queued {
            "up"
        } else if alive && !respawned {
            respawned = true;
            crate::respawn::start_process(env);
            at = (env.now)();
            "waiting"
        } else if (now - at).num_milliseconds() < 10_000 {
            "waiting"
        } else {
            "failed"
        };
        if w == "failed" {
            let t = "the watcher did not start - data/logs/chatqd.log may say why";
            say.push(balloon(t, Balloon::new(t).ms));
        }
        if w != "waiting" || (env.now)() >= began + chrono::Duration::seconds(12) {
            return Ok(Acted {
                done: true,
                say,
                request: json!({ "watcher": w }),
            });
        }
        (env.nap)(Duration::from_millis(500));
    }
}

/// The standing reply window's gate: replies on, a topic and key, and
/// `reply.listen` always.
fn standing_wanted(cfg: &Map<String, Value>) -> bool {
    // `$rp = if (...) { $Cfg.reply }`: a list of one is its item
    let Some(Value::Object(rp)) = unroll(find_ci(cfg, "reply")) else {
        return false;
    };
    eq_true(find_ci(rp, "on"))
        && truthy(find_ci(rp, "topic"))
        && truthy(find_ci(rp, "key"))
        && ieq(&to_ps_string(find_ci(rp, "listen")), "always")
}

/// The standing reply window: replies.json marked as standing where the config
/// wants it. A lock not had, a file that will not read and a save that fails
/// are false.
pub fn reply_standing(env: &ActEnv, cfg: &Map<String, Value>) -> bool {
    if !standing_wanted(cfg) {
        return false;
    }
    let path = env.paths.replies();
    // standing already is one read, with no lock
    if fsx::read_json(&path, env.fl).is_some_and(|j| eq_true(get(Some(&j), "standing"))) {
        return true;
    }
    let now = (env.now)();
    replystate::use_state(&env.paths, 0.0, now, env.fl, env.zone, |s| {
        // polling that was not going on starts a minute back, as a window
        // that opens does
        if !s.standing && s.open_until.is_none_or(|u| u <= now) {
            s.since = Some(now.timestamp() - 60);
            s.last_id = None;
        }
        s.standing = true;
    })
    .is_ok()
}

/// Why the start does nothing: a config that will not read, or, where a
/// standing is wanted, a replies.json that is a list or a reply.hours that is
/// no plain number. The host runs on with its defaults and writes neither.
pub fn startup_unreadable(env: &ActEnv) -> Option<&'static str> {
    let Ok(cfg) = read_cfg(env) else {
        return Some("config.json cannot be read - the overlay runs on its defaults.");
    };
    if !standing_wanted(&cfg) {
        return None;
    }
    // one that does not parse is only not taken as standing ([reply_standing]):
    // the watcher says that it does not read
    let list = matches!(
        fsx::read_json(&env.paths.replies(), env.fl),
        Some(Value::Array(_))
    );
    (list || replystate::reply_hours(&Value::Object(cfg)).is_err())
        .then_some("replies.json or reply.hours cannot be read - phone replies are not started.")
}

/// `startup`: the reply standing, the watcher asked for when it stands (its
/// failure let go), and the switch's notice. Err where it cannot
/// ([startup_unreadable]).
pub fn startup(env: &ActEnv, out: &mut Out) -> Result<Acted, String> {
    if let Some(why) = startup_unreadable(env) {
        return Err(why.into());
    }
    let standing = reply_standing(env, &read_cfg(env)?);
    if standing {
        let _ = crate::jobrow::request_watcher(env, "poke");
    }
    let mut say = Vec::new();
    notice(env, &mut say, out);
    Ok(Acted {
        done: true,
        say,
        request: json!({ "standing": standing }),
    })
}

/// `ask-answer` leave: the chats of `ask` named by `keys` marked answered in
/// data/auto (created new - one answered before is left as it is) and logged.
/// None of `keys` in the ask, or no ask: stale, nothing done. A continue is
/// [crate::lookstep::ask_go]'s. Done: not stale. request {stale, queued,
/// watcher}.
pub fn ask_leave(
    env: &ActEnv,
    keys: &[String],
    source: &str,
    ask: &Value,
    out: &mut Out,
) -> Result<Acted, String> {
    let empty = Vec::new();
    let items = ask.get("items").and_then(Value::as_array).unwrap_or(&empty);
    let aks = ask.get("keys").and_then(Value::as_array).unwrap_or(&empty);
    let picked: Vec<(String, &Value)> = items
        .iter()
        .zip(aks)
        .filter_map(|(it, k)| {
            let k = to_ps_string(Some(k));
            (!k.is_empty() && keys.iter().any(|w| ieq(w, &k))).then_some((k, it))
        })
        .collect();
    if picked.is_empty() {
        return Ok(Acted {
            done: false,
            say: Vec::new(),
            request: json!({ "stale": true, "queued": 0, "watcher": "none" }),
        });
    }
    let source = if source.is_empty() { "overlay" } else { source };
    let dir = env.data("auto");
    let mut extra = CiMap::new();
    for (k, it) in &picked {
        let resets = it
            .get("resetsAt")
            .and_then(Value::as_str)
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map_or(Value::Null, |t| {
                stamp_utc(t.with_timezone(&chrono::Utc)).into()
            });
        let mut x = Map::new();
        x.insert("sessionId".into(), to_ps_string(it.get("id")).into());
        x.insert("resetsAt".into(), resets);
        if ieq(&to_ps_string(it.get("why")), "restart") {
            x.insert("why".into(), "restart".into());
        }
        extra.insert(k.clone(), x);
    }
    let names: Vec<String> = picked.iter().map(|(k, _)| k.clone()).collect();
    let saved = marks::save_answer(
        &dir,
        &names,
        "leave",
        source,
        &CiMap::new(),
        &extra,
        (env.now)(),
    )
    .len();
    (out.always)(format!("ask: left {} as they are", picked.len()));
    if saved < picked.len() {
        (out.always)(format!(
            "ask: {} to mark answered, {saved} marked - data/auto",
            picked.len()
        ));
    }
    Ok(Acted {
        done: true,
        say: Vec::new(),
        request: json!({ "stale": false, "queued": 0, "watcher": "none" }),
    })
}
