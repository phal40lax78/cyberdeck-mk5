//! `chatqd ask-hook` (native/SPEC.md 5.5.1): the question hook
//! over the pure core in `chatq_core::askhook`, with the process, file and
//! clock calls. One question, held for the phone beside the dialog: the
//! gates, the request, the lock, a step a second for the phone's answer. A
//! verified answer is the one line it prints. Never anything else on stdout,
//! never a failure to the caller: the arm above exits 0 whatever happens here.

use super::{log_text, read_stdin, write_stdout};
use crate::seams::Seams;
use crate::settled::Tell;
use chatq_core::askhook::config::ask_config;
use chatq_core::askhook::gates::{self, Inputs};
use chatq_core::askhook::leftovers::{alive_by_process, read_requests};
use chatq_core::askhook::questions::{self, Question};
use chatq_core::askhook::request::{self, Fields};
use chatq_core::askhook::{decision, digest};
use chatq_core::askpending::Cache;
use chatq_core::config::read_config;
use chatq_core::devicekey;
use chatq_core::fsx;
use chatq_core::jobs::ps_int;
use chatq_core::json::{fix_lone_surrogates, get, ieq, to_ps_string, truthy};
use chatq_core::jsonraw;
use chatq_core::live::procs;
use chatq_core::live::registry::{
    RegistryCache, is_claude_process, is_session_alive, read_registry, registry_dir,
};
use chatq_core::live::signals::noise;
use chatq_core::live::transcript::{find_transcript_in, slug_in};
use chatq_core::live::types::{Entry, Proc};
use chatq_core::log::add_log_line;
use chatq_core::paths::Paths;
use chatq_core::replyconfig;
use chatq_core::replystate;
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use chatq_send::answer::{self, AskReq, Used};
use chrono::{TimeDelta, Utc};
use serde_json::{Value, json};
use std::collections::HashMap;
#[cfg(windows)]
use std::fs::OpenOptions;
use std::fs::{self, File};
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::{Duration, SystemTime};

/// `FILE_FLAG_DELETE_ON_CLOSE`: `FileOptions.DeleteOnClose`.
#[cfg(windows)]
const DELETE_ON_CLOSE: u32 = 0x0400_0000;
/// How long telling the phone may keep the hook, and so the chat, waiting.
const TELL_FOR: Duration = Duration::from_secs(5);

/// What the hook reads of its surroundings; [Host::from_env] is the real one.
#[derive(Clone)]
pub struct Host {
    pub paths: Paths,
    /// Both hooks run under Windows PowerShell 5.1 (native/SPEC.md 5.5.6 Q10)
    pub fl: Flavour,
    pub zone: Zone,
    /// `$env:CLAUDE_CONFIG_DIR`, "" when unset
    pub config_dir: String,
    /// `$HOME`
    pub user_home: PathBuf,
    /// `$env:COMPUTERNAME`, "" on a Mac, as PowerShell reads it there
    pub machine: String,
    /// `$env:CHATQ_ASK_WAIT_SECONDS -as [int]`
    pub wait_secs: Option<i32>,
    /// `$env:CHATQ_ASK_STEP_MS -as [int]`
    pub step_ms: Option<i32>,
    /// `CHATQ_NATIVE_SEAMS`: where the phone is told
    pub seams: Seams,
}

impl Host {
    pub fn from_env(root: &str) -> Host {
        let int = |name: &str| {
            std::env::var(name)
                .ok()
                .and_then(|s| ps_int(Some(&Value::String(s)), Flavour::Desktop))
        };
        Host {
            paths: Paths::new(root),
            fl: Flavour::Desktop,
            zone: Zone::Local,
            config_dir: std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default(),
            user_home: std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .map(PathBuf::from)
                .unwrap_or_default(),
            machine: std::env::var("COMPUTERNAME").unwrap_or_default(),
            wait_secs: int("CHATQ_ASK_WAIT_SECONDS"),
            step_ms: int("CHATQ_ASK_STEP_MS"),
            seams: Seams::load(),
        }
    }

    /// The config dir of the chat that
    /// ran the hook, which has claude's own environment.
    fn claude_home(&self) -> PathBuf {
        if self.config_dir.is_empty() {
            self.user_home.join(".claude")
        } else {
            PathBuf::from(&self.config_dir)
        }
    }

    fn ask_dir(&self) -> PathBuf {
        self.paths.ask_dir()
    }

    /// `CHATQ_ASK_STEP_MS`, a value below 20 or none read being 1000.
    fn step(&self) -> u64 {
        match self.step_ms {
            Some(s) if s >= 20 => s as u64,
            _ => 1000,
        }
    }

    /// data/logs/ask.log, never failing.
    fn log(&self, text: &str) {
        let _ = add_log_line(
            &self.paths.log_dir(),
            "ask.log",
            &log_text(std::process::id(), text),
            Utc::now(),
        );
    }
}

/// The arm: stdin, then the question held. What became of it goes to the log
/// alone.
pub fn run(root: &str) {
    let host = Host::from_env(root);
    let text = read_stdin();
    go(&host, &text);
}

/// The hook over `text`, never failing: a fault is
/// logged as `hook failed`. The word it returns is what became of the
/// question.
pub fn go(h: &Host, text: &str) -> String {
    match hook(h, text) {
        Ok(end) => end,
        Err(e) => {
            h.log(&format!("hook failed: {e}"));
            "failed".to_string()
        }
    }
}

/// `[IO.File]::GetLastWriteTimeUtc` of config.json: what the wait compares to
/// see the file changed.
pub(super) fn config_stamp(config: &Path) -> Option<SystemTime> {
    fs::metadata(config).and_then(|m| m.modified()).ok()
}

/// The hook's own lock: `<rid>.lock` opened with no sharing and deleted when
/// its handle closes, held to the end. The OS lets go of it if the process
/// dies, which is what tells whether the hook is alive.
#[cfg(windows)]
pub(super) type Lock = File;

#[cfg(windows)]
pub(super) fn take_lock(path: &Path) -> std::io::Result<Lock> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .share_mode(0)
        .custom_flags(DELETE_ON_CLOSE)
        .open(path)
}

/// The same lock off Windows: an `flock` ([fsx::try_lock], which
/// [fsx::lock_held] asks) on a file removed when this is dropped. The OS lets
/// go of the lock if the process dies; the file then stays, held by no one.
#[cfg(not(windows))]
pub(super) struct Lock {
    _held: File,
    path: PathBuf,
}

#[cfg(not(windows))]
impl Drop for Lock {
    // removed while still held: no one can take it in between
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(not(windows))]
pub(super) fn take_lock(path: &Path) -> std::io::Result<Lock> {
    Ok(Lock {
        _held: fsx::try_lock(path)?,
        path: path.to_path_buf(),
    })
}

/// Where Claude Code keeps the chat's
/// transcript, from its folder and id; None for either missing or no file.
pub(super) fn transcript(home: &Path, sid: &str, cwd: &str, fl: Flavour) -> Option<PathBuf> {
    if sid.is_empty() || cwd.is_empty() {
        return None;
    }
    let direct = home
        .join("projects")
        .join(slug_in(cwd, fl))
        .join(format!("{sid}.jsonl"));
    if direct.exists() {
        return Some(direct);
    }
    find_transcript_in(home, cwd, sid, fl)
}

/// The request as the file holds it now,
/// moved on and written back; nothing where it does not read.
fn set_state(h: &Host, rid: &str, state: &str, more: &[(&str, Value)]) {
    let path = h.ask_dir().join(format!("{rid}.req.json"));
    let Some(o) = fsx::read_json(&path, h.fl) else {
        return;
    };
    let Some(w) = request::set_state(&o, state, more, &stamp_utc(Utc::now()), None) else {
        return;
    };
    let _ = fsx::save_text(&path, &request::text(&w));
}

/// The pages of the alerts that went for this question since `at` told that it
/// ended as `state`, other than by the phone's own answer: they then stop
/// offering to answer it. Under `cfg`, the config as the question began. No
/// alert went, nothing to tell.
fn tell(h: &Host, cfg: &Value, rid: &str, sid: &str, at: Instant, state: &str) {
    let aids = match replystate::read(&h.paths.replies(), h.fl, h.zone) {
        Ok(st) => st.asked_alerts(sid, at),
        Err(e) => return h.log(&format!("hook {rid} - the page was not told: {e}")),
    };
    if aids.is_empty() {
        return;
    }
    let (tx, rx) = channel();
    let (h2, cfg, id, state) = (h.clone(), cfg.clone(), rid.to_string(), state.to_string());
    std::thread::spawn(move || {
        let log = |t: &str| h2.log(&format!("hook {id} - {t}"));
        let to = Tell {
            paths: &h2.paths,
            fl: h2.fl,
            zone: h2.zone,
            seams: &h2.seams,
            log: &log,
        };
        for aid in &aids {
            to.page(&cfg, aid, &state);
        }
        let _ = tx.send(());
    });
    if rx.recv_timeout(TELL_FOR).is_err() {
        h.log(&format!(
            "hook {rid} - the page may not have been told in time"
        ));
    }
}

/// A random name: ten letters of `[a-z2-7]`.
pub(super) fn random_rid() -> String {
    const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
    (0..10)
        .map(|_| char::from(LETTERS[(noise() % 32) as usize]))
        .collect()
}

/// `$p.ToolUseId -eq $toolUseId`, or the call's questions the same when this
/// request has no id.
fn still_pending(
    cache: &mut Cache,
    h: &Host,
    tp: &Path,
    tool_use_id: Option<&str>,
    qs: &[Question],
) -> bool {
    let p = cache.get(tp, h.fl, h.zone);
    match tool_use_id.filter(|t| !t.is_empty()) {
        Some(id) => p.is_some_and(|p| ieq(&p.tool_use_id, id)),
        None => p.is_some_and(|p| questions::same(&p.questions, qs)),
    }
}

fn hook(h: &Host, text: &str) -> Result<String, String> {
    let input: Option<Value> = serde_json::from_str::<Value>(&fix_lone_surrogates(text))
        .ok()
        .filter(|v| truthy(Some(v)));
    let q_raw = input
        .as_ref()
        .and_then(|_| jsonraw::get_raw(text, "tool_input.questions"))
        .unwrap_or_default();
    // the write time before the read: a pairing or a switch changed while
    // this starts up is seen at the first look
    let mut cfg_stamp = config_stamp(&h.paths.config());
    let cfg = read_config(&h.paths.config(), h.fl);
    let now = Utc::now();
    let rid = random_rid();
    let Some(input) = input else {
        h.log("hook: stdin did not read");
        return Ok("unread".to_string());
    };
    let text_of = |name: &str| to_ps_string(get(Some(&input), name));
    let sid = text_of("session_id");

    // the gates. A registry that will not read is no entry here, where
    // PowerShell's gate throws only once it reaches that read
    let entries = read_registry(
        &registry_dir(&h.config_dir, &h.user_home),
        &mut RegistryCache::default(),
        h.fl,
    )
    .unwrap_or_default();
    let table: HashMap<u32, Proc> = procs::table()
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.pid, p))
        .collect();
    let ask_dir = h.ask_dir();
    let requests: Vec<Value> = read_requests(&ask_dir, h.fl)
        .into_iter()
        .map(|(_, r)| r)
        .collect();
    let session_alive = |e: &Entry| is_session_alive(e, &table, h.zone, None, &h.machine, h.fl);
    let hook_alive = |r: &Value| {
        gates::alive_by_lock(r, &ask_dir)
            .unwrap_or_else(|| alive_by_process(r, &table, h.fl, h.zone))
    };
    let gate = gates::check(
        &Inputs {
            stdin: &input,
            questions_raw: &q_raw,
            cfg: &cfg,
            entries: &entries,
            requests: &requests,
            now,
            fl: h.fl,
            zone: h.zone,
        },
        &session_alive,
        &hook_alive,
    );
    let why = gate.why.clone().unwrap_or_default();
    if gate.silent {
        h.log(&format!("hook {sid} - {why}: the dialog alone"));
        return Ok(why);
    }
    let entry = gate.entry.clone().ok_or("the gates named no session")?;

    let qs = questions::of_raw(&q_raw);
    let ac = ask_config(&cfg, h.fl);
    let until = match h.wait_secs.filter(|s| *s > 0) {
        Some(s) => now + TimeDelta::seconds(s.into()),
        None => now + TimeDelta::minutes(ac.wait_minutes.into()),
    };
    let dig = digest(&rid, &sid, &q_raw);
    fs::create_dir_all(&ask_dir).map_err(|e| e.to_string())?;
    let path = ask_dir.join(format!("{rid}.req.json"));
    let (at_s, until_s, built) = (stamp_utc(now), stamp_utc(until), stamp_utc(Utc::now()));
    let mode = text_of("permission_mode");
    let mut device = devicekey::read(&cfg);
    let device_key = device.is_some();
    let fields = |state: &str,
                  why: Option<&str>,
                  tool_use_id: Option<&str>,
                  lock: bool,
                  extra: &[(&str, String)]| {
        request::build(&Fields {
            rid: &rid,
            state,
            why,
            session: &sid,
            cwd: &entry.cwd,
            mode: &mode,
            questions_raw: &q_raw,
            tool_use_id,
            qh: &dig,
            at: &at_s,
            until: &until_s,
            hook_pid: std::process::id(),
            cli_pid: entry.pid,
            cli_start: entry.proc_start.clone().unwrap_or(Value::Null),
            lock,
            device_key,
            changed_at: &built,
            extra,
        })
    };
    if !gate.ok {
        let declined = fields("declined", Some(&why), None, false, &gate.extra);
        fsx::save_text(&path, &request::text(&declined)).map_err(|e| e.to_string())?;
        h.log(&format!("hook {rid} {sid} - declined: {why}"));
        return Ok(format!("declined {why}"));
    }

    // the chat's own transcript, from its id: the one stdin names only when
    // they agree
    let own = transcript(&h.claude_home(), &sid, &entry.cwd, h.fl);
    let given = text_of("transcript_path");
    if !given.is_empty()
        && let Some(own) = &own
    {
        let full = |p: &str| std::path::absolute(p).map(|a| a.to_string_lossy().into_owned());
        if let (Ok(g), Ok(o)) = (full(&given), full(&own.to_string_lossy()))
            && !ieq(&g, &o)
        {
            h.log(&format!(
                "hook {rid} - stdin names {given}, the chat's own is {} - that one is read",
                own.display()
            ));
        }
    }
    let tp = own.unwrap_or_else(|| PathBuf::from(&given));
    let step = h.step();
    let mut cache = Cache::default();

    // its own call in the transcript: it may land just after the hook starts
    let mut tool_use_id: Option<String> = None;
    let find_until = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(p) = cache.get(&tp, h.fl, h.zone)
            && questions::same(&p.questions, &qs)
        {
            tool_use_id = Some(p.tool_use_id);
            break;
        }
        if std::time::Instant::now() >= find_until {
            break;
        }
        std::thread::sleep(Duration::from_millis(step.min(500)));
    }

    // the lock first, the field after it: a reader that sees `lock` never
    // sees it before the file is held. Held to the end (`_lock` drops with
    // this function), and the OS lets go of it when this process dies
    let (lock, lock_err) = match take_lock(&ask_dir.join(format!("{rid}.lock"))) {
        Ok(f) => (Some(f), None),
        Err(e) => (None, Some(e.to_string())),
    };
    if let Some(e) = lock_err {
        // no field, no lock: the request is then read by its process
        h.log(&format!("hook {rid} - no lock: {e}"));
    }
    let req = fields("open", None, tool_use_id.as_deref(), lock.is_some(), &[]);
    let _lock = lock;
    fsx::save_text(&path, &request::text(&req)).map_err(|e| e.to_string())?;
    let found = tool_use_id.as_deref().filter(|t| !t.is_empty());
    h.log(&format!(
        "hook {rid} {sid} - holding {} question(s){} until {}",
        qs.len(),
        match found {
            Some(id) => format!(" ({id})"),
            None => ", its call not found in the transcript".to_string(),
        },
        h.zone.wall(until).format("%H:%M")
    ));

    let mut used = Used::default();
    let ans_path = ask_dir.join(format!("{rid}.ans.json"));
    let key = replyconfig::read_in(&cfg, now, h.fl, h.zone).master;
    let key_bytes: Option<&[u8]> = key.as_deref().map(Vec::as_slice);
    let mut last_look = Utc::now();
    let mut last_cfg: Option<Instant> = None;
    let mut bad_seen: Vec<String> = Vec::new();
    let at_ms = now.timestamp_millis();
    let until_ms = until.timestamp_millis();
    // Deferred: DEFERRED.md "IPC between the hooks and chatqd"
    loop {
        std::thread::sleep(Duration::from_millis(step));
        let t = Utc::now();
        if ans_path.exists()
            && let Some(ans) = fsx::read_json(&ans_path, h.fl)
        {
            let sig = to_ps_string(get(Some(&ans), "raw"));
            if truthy(Some(&ans)) && !bad_seen.iter().any(|s| ieq(s, &sig)) {
                let v = answer::ask(
                    &AskReq {
                        rid: &rid,
                        digest: &dig,
                        at_ms,
                        until_ms,
                        questions: &qs,
                    },
                    &ans,
                    answer::key_for(&ans, key_bytes, device.as_deref().map(Vec::as_slice), h.fl),
                    &mut used,
                    h.fl,
                );
                if v.ok {
                    // the mode is the one stdin gave as the question came:
                    // nothing written while it waits says the mode, so a
                    // change at the PC meanwhile is not seen (DEFERRED.md
                    // "A mode switched at the PC while a question waits")
                    write_stdout(decision(&q_raw, &v.answers).as_bytes())
                        .map_err(|e| e.to_string())?;
                    let via = to_ps_string(get(Some(&ans), "via"));
                    let mut more = vec![("answeredAt", json!(stamp_utc(Utc::now())))];
                    // a phone's later tap is told it was not the phone's
                    if ieq(&via, "overlay") {
                        more.push(("answeredVia", json!("overlay")));
                    }
                    set_state(h, &rid, "answered", &more);
                    // the phone's own page says it was sent
                    if ieq(&via, "device") {
                        h.log(&format!("hook {rid} - answered from the desk device"));
                        tell(h, &cfg, &rid, &sid, now, "answered");
                    } else if ieq(&via, "overlay") {
                        h.log(&format!("hook {rid} - answered from the overlay"));
                        // the page's words for an answer at the PC
                        tell(h, &cfg, &rid, &sid, now, "pc");
                    } else {
                        h.log(&format!("hook {rid} - answered from the phone"));
                    }
                    return Ok("answered".to_string());
                }
                let why = v.why.unwrap_or_default();
                bad_seen.push(sig);
                set_state(h, &rid, "open", &[("badAnswer", json!(why))]);
                h.log(&format!("hook {rid} - an answer not taken: {why}"));
            }
        }
        if t >= until {
            set_state(h, &rid, "timeout", &[]);
            h.log(&format!(
                "hook {rid} - the phone's time is up; the dialog stays"
            ));
            tell(h, &cfg, &rid, &sid, now, "timeout");
            return Ok("timeout".to_string());
        }
        if (t - last_look).num_milliseconds() >= 5000 {
            last_look = t;
            let procs_now: HashMap<u32, Proc> = procs::table()
                .unwrap_or_default()
                .into_iter()
                .map(|p| (p.pid, p))
                .collect();
            let claude = u32::try_from(entry.pid)
                .ok()
                .and_then(|p| procs_now.get(&p));
            if !is_claude_process(claude, entry.proc_start.as_ref()) {
                set_state(h, &rid, "gone", &[]);
                h.log(&format!("hook {rid} - claude is gone"));
                tell(h, &cfg, &rid, &sid, now, "gone");
                return Ok("gone".to_string());
            }
            if !still_pending(&mut cache, h, &tp, tool_use_id.as_deref(), &qs) {
                set_state(h, &rid, "pc", &[]);
                h.log(&format!("hook {rid} - answered at the PC"));
                tell(h, &cfg, &rid, &sid, now, "pc");
                return Ok("pc".to_string());
            }
        }
        if last_cfg.is_none_or(|l| (t - l).num_milliseconds() >= 10_000) {
            last_cfg = Some(t);
            let stamp = config_stamp(&h.paths.config());
            if stamp != cfg_stamp {
                cfg_stamp = stamp;
                let c2 = read_config(&h.paths.config(), h.fl);
                let rc2 = replyconfig::read_in(&c2, Utc::now(), h.fl, h.zone);
                // a device key that changed or went is only dropped: the
                // question stays, for the phone
                if devicekey::read(&c2) != device {
                    device = None;
                }
                let same_key = matches!(
                    (rc2.master.as_deref(), key.as_deref()),
                    (Some(a), Some(b)) if a == b
                );
                if !ask_config(&c2, h.fl).on || !rc2.links || !same_key {
                    set_state(h, &rid, "off", &[]);
                    h.log(&format!(
                        "hook {rid} - answers from the phone switched off, or the phone paired again"
                    ));
                    tell(h, &cfg, &rid, &sid, now, "off");
                    return Ok("off".to_string());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh root under native/target/test-data (never %TEMP%).
    fn root(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join(format!("chatqd-askhook-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn host(root: &Path) -> Host {
        Host {
            paths: Paths::new(&root.to_string_lossy()),
            fl: Flavour::Desktop,
            zone: Zone::Local,
            config_dir: root.join("claude").to_string_lossy().into_owned(),
            user_home: root.to_path_buf(),
            machine: "TESTPC".into(),
            wait_secs: Some(5),
            step_ms: Some(20),
            seams: Seams::default(),
        }
    }

    fn log_of(h: &Host) -> String {
        fs::read_to_string(h.paths.log_dir().join("ask.log")).unwrap_or_default()
    }

    #[test]
    fn stdin_that_does_not_parse_is_unread_and_logged() {
        let r = root("unread");
        let h = host(&r);
        assert_eq!(go(&h, "not json"), "unread");
        assert!(log_of(&h).contains("] hook: stdin did not read"));
        assert!(!h.ask_dir().exists());
    }

    #[test]
    fn a_gate_that_says_nothing_still_logs_and_writes_no_request() {
        let r = root("silent");
        let h = host(&r);
        // no config: answers from the phone are off
        let line = r#"{"hook_event_name":"PermissionRequest","tool_name":"AskUserQuestion","session_id":"s1","tool_input":{"questions":[]}}"#;
        assert_eq!(go(&h, line), "off");
        assert!(log_of(&h).contains("] hook s1 - off: the dialog alone"));
        assert!(!h.ask_dir().exists());
        // not a question at all
        assert_eq!(go(&h, r#"{"session_id":"s2"}"#), "not a question");
        assert!(log_of(&h).contains("] hook s2 - not a question: the dialog alone"));
    }

    #[test]
    fn the_step_is_a_thousand_below_twenty() {
        let r = root("step");
        let mut h = host(&r);
        for (given, want) in [
            (None, 1000),
            (Some(19), 1000),
            (Some(20), 20),
            (Some(250), 250),
        ] {
            h.step_ms = given;
            assert_eq!(h.step(), want);
        }
    }

    #[test]
    fn the_lock_is_held_then_gone_with_its_handle() {
        let r = root("lock");
        let p = r.join("x.lock");
        let f = take_lock(&p).unwrap();
        assert!(fsx::lock_held(&p));
        assert!(take_lock(&p).is_err());
        drop(f);
        assert!(!p.exists());
        assert!(!fsx::lock_held(&p));
    }

    #[test]
    fn a_rid_is_ten_letters_of_the_alphabet() {
        let a = random_rid();
        assert_eq!(a.len(), 10);
        assert!(
            a.bytes()
                .all(|b| b"abcdefghijklmnopqrstuvwxyz234567".contains(&b))
        );
    }

    #[test]
    fn the_claude_home_is_the_env_or_dot_claude() {
        let r = root("home");
        let mut h = host(&r);
        assert_eq!(h.claude_home(), r.join("claude"));
        h.config_dir.clear();
        assert_eq!(h.claude_home(), r.join(".claude"));
    }

    #[test]
    fn the_lock_field_decides_by_the_lock_file() {
        let r = root("bylock");
        let dir = r.join("ask");
        fs::create_dir_all(&dir).unwrap();
        let req = json!({"rid": "abc", "lock": true});
        assert_eq!(gates::alive_by_lock(&req, &dir), Some(false));
        let f = take_lock(&dir.join("abc.lock")).unwrap();
        assert_eq!(gates::alive_by_lock(&req, &dir), Some(true));
        drop(f);
        assert_eq!(gates::alive_by_lock(&json!({"rid": "abc"}), &dir), None);
    }
}
