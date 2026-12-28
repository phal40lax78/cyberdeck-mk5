//! `chatqd permit-hook` (native/SPEC.md 5.5.9): a permission prompt of a chat
//! the user runs, held for the Queue window, the desk device and the phone
//! beside the PC's own prompt, over the pure core in
//! `chatq_core::permithook`. The first answer wins. A verified answer is the
//! one line it prints; anything else, a fault included, prints nothing and
//! the prompt at the PC is all there is.
//!
//! With `--provider codex|copilotcli` the prompt is that CLI's, read by
//! `chatq_core::permitcli`. Those hooks run before the prompt is drawn, so
//! such a request is held only while the user is away, and let go at the
//! first input.

use super::ask::{config_stamp, random_rid, take_lock, transcript};
use super::{log_text, read_stdin, write_stdout};
use crate::seams::Seams;
use crate::send::{ChatqdEnv, ChatqdTransport};
use crate::settled::Tell;
use chatq_core::askhook::config::ask_config;
use chatq_core::askhook::leftovers::read_requests;
use chatq_core::config::read_config;
use chatq_core::copilot;
use chatq_core::culture::Culture;
use chatq_core::devicekey;
use chatq_core::fsx;
use chatq_core::jobs::read_jobs;
use chatq_core::json::{fix_lone_surrogates, get, ieq, to_ps_string, truthy};
use chatq_core::jsonraw;
use chatq_core::live::procs;
use chatq_core::live::registry::{
    RegistryCache, is_claude_process, is_session_alive, read_registry, registry_dir,
};
use chatq_core::live::types::{Entry, Proc};
use chatq_core::log::add_log_line;
use chatq_core::paths::Paths;
use chatq_core::permit::{Where, network_path, path_under_in};
use chatq_core::permitbridge::digest;
use chatq_core::permitcard::{card_json, permit_excerpt, push_text, shown};
use chatq_core::permitcli;
use chatq_core::permithook::{self, Inputs, PushLook, Waiting};
use chatq_core::permitlive::{self, LIVE};
use chatq_core::provider::Cli;
use chatq_core::replyconfig;
use chatq_core::replystate::{Permit, use_state};
use chatq_core::risk::{self, Risk, risk};
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use chatq_core::title::format_title;
use chatq_core::transcript::claude_title;
use chatq_send::answer::{self, PermitReq, Used, Verdict};
use chatq_send::{Alert, Caller, CallerKind, Carry, Sender, SystemEnv};
use chrono::{TimeDelta, Utc};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

/// How long its own call is looked for in the transcript.
const MATCH_FOR_SECS: i64 = 10;
/// The transcript's tail the call is looked for in.
const TAIL: u64 = 1 << 20;
/// How long the network may keep a request that hides the PC's prompt from
/// ending, at its alert and again at its last word.
const LET_GO: Duration = Duration::from_secs(2);

/// What the hook reads of its surroundings; [Host::from_env] is the real one.
#[derive(Clone)]
pub struct Host {
    pub paths: Paths,
    /// as the question hook's: both run under Windows PowerShell 5.1's rules
    pub fl: Flavour,
    pub zone: Zone,
    /// `$env:CLAUDE_CONFIG_DIR`, "" when unset
    pub config_dir: String,
    /// whose prompt this is: `--provider`, else Claude
    pub cli: Cli,
    /// `$env:CODEX_HOME`, "" when unset
    pub codex_home: String,
    /// `$env:COPILOT_HOME`, "" when unset
    pub copilot_home: String,
    /// `$HOME`
    pub user_home: PathBuf,
    /// `$env:COMPUTERNAME`
    pub machine: String,
    /// `CHATQ_ASK_WAIT_SECONDS`, the test seam both hooks take
    pub wait_secs: Option<i32>,
    /// `CHATQ_ASK_STEP_MS`
    pub step_ms: Option<i32>,
    /// `CHATQ_NATIVE_SEAMS`: idle time, the quiet-hours clock, the alerts
    pub seams: Seams,
    /// starts a watcher for the root after a push
    pub start_watcher: fn(&str),
}

impl Host {
    pub fn from_env(root: &str) -> Host {
        let int = |name: &str| std::env::var(name).ok().and_then(|s| s.parse::<i32>().ok());
        Host {
            paths: Paths::new(root),
            fl: Flavour::Desktop,
            zone: Zone::Local,
            config_dir: std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_default(),
            cli: Cli::Claude,
            codex_home: std::env::var("CODEX_HOME").unwrap_or_default(),
            copilot_home: std::env::var("COPILOT_HOME").unwrap_or_default(),
            user_home: std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .unwrap_or_default(),
            machine: std::env::var("COMPUTERNAME").unwrap_or_default(),
            wait_secs: int("CHATQ_ASK_WAIT_SECONDS"),
            step_ms: int("CHATQ_ASK_STEP_MS"),
            seams: Seams::load(),
            start_watcher: |root| crate::watch::start_watcher(root, Seams::load()),
        }
    }

    fn claude_home(&self) -> PathBuf {
        if self.config_dir.is_empty() {
            self.user_home.join(".claude")
        } else {
            PathBuf::from(&self.config_dir)
        }
    }

    /// Codex's or Copilot CLI's own folder.
    fn cli_home(&self, cli: Cli) -> PathBuf {
        let (set, leaf) = match cli {
            Cli::Codex => (&self.codex_home, ".codex"),
            _ => (&self.copilot_home, ".copilot"),
        };
        if set.is_empty() {
            self.user_home.join(leaf)
        } else {
            PathBuf::from(set)
        }
    }

    fn step(&self) -> u64 {
        match self.step_ms {
            Some(s) if s >= 20 => s as u64,
            _ => 1000,
        }
    }

    fn idle(&self) -> Option<f64> {
        self.seams
            .idle_seconds
            .or_else(|| chatq_core::idle::seconds(self.fl))
    }

    fn registry(&self, cache: &mut RegistryCache) -> Option<Vec<Entry>> {
        let dir = registry_dir(&self.config_dir, &self.user_home);
        read_registry(&dir, cache, self.fl).ok()
    }

    fn log(&self, text: &str) {
        let _ = add_log_line(
            &self.paths.log_dir(),
            "permit.log",
            &log_text(std::process::id(), text),
            Utc::now(),
        );
    }
}

/// The arm: stdin, then the prompt held.
pub fn run(root: &str, cli: Cli) {
    let mut host = Host::from_env(root);
    host.cli = cli;
    let text = read_stdin();
    go(&host, &text);
}

/// The hook over `text`, never failing: a fault is logged as `hook failed`.
/// The word it returns is what became of the prompt.
pub fn go(h: &Host, text: &str) -> String {
    match hook(h, text) {
        Ok(end) => end,
        Err(e) => {
            h.log(&format!("hook failed: {e}"));
            "failed".to_string()
        }
    }
}

fn processes() -> HashMap<u32, Proc> {
    procs::table()
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.pid, p))
        .collect()
}

fn requests(dir: &Path, fl: Flavour) -> Vec<Value> {
    read_requests(dir, fl).into_iter().map(|(_, r)| r).collect()
}

/// One held request: its files and what became of its alert.
struct Held {
    rid: String,
    dir: PathBuf,
    req: Value,
    /// every aid this hook has written: an answer for any of them is its own
    aids: Vec<String>,
    until: Instant,
    hiding: bool,
    /// the config as the request began
    cfg: Value,
    /// the alert under way: its answer comes from a thread of its own, so
    /// that whoever comes back is seen meanwhile
    ringing: Option<Receiver<Result<Rang, String>>>,
    rang: Option<Rang>,
}

/// An alert that went: its aid, and whether a browser's push service took it.
#[derive(Clone)]
struct Rang {
    aid: String,
    pushed: bool,
}

impl Held {
    fn save(&mut self) -> Result<(), String> {
        self.req["changedAt"] = json!(stamp_utc(Utc::now()));
        let path = permitlive::request_file(&self.dir, &self.rid);
        fsx::save_text(&path, &self.req.to_string()).map_err(|e| e.to_string())
    }

    fn write_sent(&mut self, aid: &str, until: Instant) -> Result<(), String> {
        let v = json!({"v": 1, "rid": self.rid, "aid": aid, "until": stamp_utc(until),
            "at": stamp_utc(Utc::now())});
        let path = permitlive::sent_file(&self.dir, &self.rid);
        fsx::save_text(&path, &v.to_string()).map_err(|e| e.to_string())?;
        self.aids.push(aid.to_string());
        Ok(())
    }

    /// What became of the alert under way, where that is known within `wait`.
    fn ring(&mut self, h: &Host, wait: Duration) -> Result<(), String> {
        let Some(rx) = &self.ringing else {
            return Ok(());
        };
        let got = match rx.recv_timeout(wait) {
            Err(RecvTimeoutError::Timeout) => return Ok(()),
            Err(RecvTimeoutError::Disconnected) => Err("it broke off".to_string()),
            Ok(got) => got,
        };
        self.ringing = None;
        match got {
            Ok(rang) => {
                let (aid, until) = (rang.aid.clone(), self.until);
                self.rang = Some(rang);
                self.write_sent(&aid, until)?;
                self.req["pushedAt"] = json!(stamp_utc(Utc::now()));
                h.log(&format!("hook {} - the phone was rung", self.rid));
            }
            Err(e) => {
                h.log(&format!("hook {} - no alert: {e}", self.rid));
                self.req["noPush"] = json!(true);
            }
        }
        self.save()
    }

    /// The end: the request without its call, the other files gone, the
    /// alert's entry moved on, and the page told, not only when other than
    /// its own tap ended it: an answer from the Queue window or the device is
    /// sealed for the same aid as the phone's, so every end is told, and the
    /// phone that did answer reads that it took.
    fn end(mut self, h: &Host, state: &str) {
        // one still under way after this may ring with no last word
        let wait = if self.hiding {
            LET_GO
        } else {
            Duration::from_secs(60)
        };
        if let Err(e) = self.ring(h, wait) {
            h.log(&format!("hook {} - the alert was not saved: {e}", self.rid));
        }
        self.req["state"] = json!(state);
        self.req = permitlive::without_call(&self.req);
        if let Err(e) = self.save() {
            h.log(&format!("hook {} - the end was not saved: {e}", self.rid));
        }
        let _ = fs::remove_file(permitlive::sent_file(&self.dir, &self.rid));
        let _ = fs::remove_file(permitlive::answer_file(&self.dir, &self.rid));
        let Some(rang) = self.rang.take() else {
            return;
        };
        let now = Utc::now();
        if let Err(e) = use_state(&h.paths, 0.0, now, h.fl, h.zone, |s| {
            s.set_permit(&self.rid, state, now)
        }) {
            h.log(&format!(
                "hook {} - the alert's entry was not saved: {e}",
                self.rid
            ));
        }
        if !self.hiding {
            settled(h, &self.cfg, &self.rid, &rang, state);
            return;
        }
        let (tx, rx) = channel();
        let (h, state) = (h.clone(), state.to_string());
        std::thread::spawn(move || {
            settled(&h, &self.cfg, &self.rid, &rang, &state);
            let _ = tx.send(());
        });
        let _ = rx.recv_timeout(LET_GO);
    }
}

/// The `settled` message for the alert that went; a failure is logged alone.
fn settled(h: &Host, cfg: &Value, rid: &str, rang: &Rang, state: &str) {
    let log = |t: &str| h.log(&format!("hook {rid} - {t}"));
    let tell = Tell {
        paths: &h.paths,
        fl: h.fl,
        zone: h.zone,
        seams: &h.seams,
        log: &log,
    };
    tell.page(cfg, &rang.aid, state);
    if rang.pushed {
        tell.browser(&format!("chatq-p-{rid}"), settled_text(state));
    }
}

/// What the phone's notification says in place of a request that ended.
fn settled_text(state: &str) -> &'static str {
    match state {
        "pc" => "Answered at the PC",
        "back" => "You are back - the prompt is on the PC",
        "allowed" => "Allowed",
        "refused" => "Denied",
        "timeout" => "Timed out - the PC's prompt is still open",
        "gone" => "That chat has ended",
        _ => "No longer waiting",
    }
}

/// The card's risk labels, of the whole call.
fn labels(cli: Cli, tool: &str, input: &Value, cwd: &str) -> Risk {
    risk(cli, tool, Some(input), cwd, &risk::places(), &network_path)
}

/// What the alert of a request says.
struct Call {
    tool: String,
    input: Value,
    session: String,
    cwd: String,
    title: String,
    path: String,
    home: String,
    hiding: bool,
    tool_use_id: String,
    until: Instant,
}

/// The alert, sent as a run's is but not loud: the PC's prompt is in front of
/// whoever is there. Its reply entry carries `run` `live`, and the send opens
/// the reply window and starts a watcher to read the answer.
fn push(h: &Host, rid: &str, dig: &str, c: &Call) -> Result<Rang, String> {
    let job = json!({"id": null, "seq": null, "sessionId": c.session, "provider": h.cli.name(),
        "title": c.title, "path": c.path, "cwd": c.cwd,
        "home": c.home, "state": LIVE, "live": true});
    let culture = Culture::invariant();
    let excerpt = permit_excerpt(&c.tool, Some(&c.input), &c.cwd, h.fl, &network_path);
    let words = push_text(&c.tool, &job, c.until, h.zone, &culture);
    let alert = Alert {
        job: Some(job.clone()),
        loud: false,
        quick: true,
        tag: Some(format!("chatq-p-{rid}")),
        toast_text: Some(format!(
            "{words} ({})",
            if c.hiding && h.cli != Cli::Claude {
                "answer on the phone or in the Queue window - a key here brings the prompt up"
            } else {
                "answer at the prompt, on the phone or in the Queue window"
            }
        )),
        card: Some(card_json(
            &c.tool,
            &excerpt,
            labels(h.cli, &c.tool, &c.input, &c.cwd),
            &job,
            dig,
            c.until,
            h.fl,
        )),
        permit: Some(Permit {
            run: Some(LIVE.into()),
            rid: Some(rid.to_string()),
            digest: Some(dig.to_string()),
            until: Some(c.until),
            state: Some("open".into()),
            tool: Some(c.tool.clone()),
            tool_use_id: Some(c.tool_use_id.clone()),
            asked: Some(Utc::now()),
            answered_at: None,
        }),
        ..Alert::new("permission", &words, 2)
    };
    let (root, start) = (h.paths.root.clone(), h.start_watcher);
    let capture = h.seams.alert_capture.clone();
    let env = ChatqdEnv::new(
        SystemEnv::new(&h.paths, h.fl),
        Box::new(Utc::now),
        h.seams.clock,
        h.seams.idle_seconds,
        None,
        capture.clone(),
    )
    .with_reply_server(h.seams.ntfy_base.clone())
    .with_starter(Box::new(move || start(&root)));
    let transport = ChatqdTransport::new(capture);
    let caller = Caller {
        kind: CallerKind::Cli,
        ps: PathBuf::from(chatq_core::askplugin::windows_ps(
            &std::env::var("SystemRoot").unwrap_or_default(),
        )),
        job_tag: None,
    };
    let log = |t: &str| h.log(t);
    let sender = Sender {
        paths: &h.paths,
        caller: &caller,
        transport: &transport,
        env: &env,
        fl: h.fl,
        culture: &culture,
        log: &log,
    };
    let out = sender.send(&mut Carry::default(), &alert);
    match (out.sent, out.last_aid) {
        (true, Some(aid)) => Ok(Rang {
            aid,
            pushed: out.pushed,
        }),
        _ => Err(out
            .reply_skipped
            .or(out.last_error)
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| "the push did not go".into())),
    }
}

/// The transcript's results for `id` since `from`, whole lines only; `from`
/// moves past what was read.
fn result_since(path: &Path, from: &mut u64, id: &str) -> bool {
    let mut buf = Vec::new();
    let read = fs::File::open(path).and_then(|mut f| {
        f.seek(SeekFrom::Start(*from))?;
        f.read_to_end(&mut buf)
    });
    if read.is_err() {
        return false;
    }
    let Some(end) = buf.iter().rposition(|b| *b == b'\n') else {
        return false;
    };
    *from += end as u64 + 1;
    String::from_utf8_lossy(&buf[..end])
        .lines()
        .any(|l| permithook::has_result(l, id))
}

/// Its own call in the transcript's tail; "" for none yet, or two that fit.
/// `began` is the transcript's length as the request began: a result past it
/// may be this prompt's own, answered at once.
fn call_id(h: &Host, path: &Path, began: u64, tool: &str, input: &Value) -> String {
    let from = began.saturating_sub(TAIL);
    let mut buf = Vec::new();
    let read = fs::File::open(path).and_then(|mut f| {
        f.seek(SeekFrom::Start(from))?;
        f.read_to_end(&mut buf)
    });
    if read.is_err() {
        return String::new();
    }
    let (old, new) = buf.split_at(buf.len().min((began - from) as usize));
    let (old, new) = (String::from_utf8_lossy(old), String::from_utf8_lossy(new));
    // the first line of a tail is cut in two, and reads as no record
    let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    permithook::match_call(&old, &new, tool, input, h.fl).unwrap_or_default()
}

/// Has `secs` gone by since `last`, which then moves to now.
fn due(last: &mut std::time::Instant, secs: u64) -> bool {
    let due = last.elapsed() >= Duration::from_secs(secs);
    if due {
        *last = std::time::Instant::now();
    }
    due
}

/// A prompt that is one to hold, whichever CLI's.
struct Ask {
    sid: String,
    tool: String,
    input: Value,
    /// the call byte for byte as the CLI sent it: what the digest is over
    input_raw: String,
    cwd: String,
    title: String,
    /// the chat's transcript, and the CLI's own folder
    path: PathBuf,
    home: String,
    /// the CLI's process; 0 where none was found
    cli_pid: i64,
    /// its start, for one that is not Claude's
    created: Option<u64>,
    /// the PC does not show the prompt while this is held
    hiding: bool,
    /// Claude's registry entry
    claude: Option<Entry>,
    /// before the look at whether anyone is at the PC
    since: std::time::Instant,
}

/// The config as the request began, and when.
struct Start {
    cfg: Value,
    stamp: Option<std::time::SystemTime>,
    now: Instant,
}

fn hook(h: &Host, text: &str) -> Result<String, String> {
    let since = std::time::Instant::now();
    let stdin: Option<Value> = serde_json::from_str::<Value>(&fix_lone_surrogates(text))
        .ok()
        .filter(|v| truthy(Some(v)));
    // the call byte for byte as the CLI sent it: what the digest is over
    let raw_key = if h.cli == Cli::CopilotCli {
        "toolInput"
    } else {
        "tool_input"
    };
    let input_raw = stdin
        .as_ref()
        .and_then(|_| jsonraw::get_raw(text, raw_key))
        .unwrap_or_default();
    // the write time before the read: a switch turned off while this starts
    // up is seen at the first look
    let config = h.paths.config();
    let stamp = config_stamp(&config);
    let cfg = read_config(&config, h.fl);
    let now = Utc::now();
    let Some(stdin) = stdin else {
        h.log("hook: stdin did not read");
        return Ok("unread".to_string());
    };
    let start = Start { cfg, stamp, now };
    let asked = if h.cli == Cli::Claude {
        claude_ask(h, &start, &stdin, input_raw, since)
    } else {
        cli_ask(h, &start, &stdin, input_raw, since)
    };
    match asked {
        Ok(ask) => hold(h, start, ask),
        Err(why) => Ok(why),
    }
}

/// Claude's prompt as one to hold, or what became of it, logged.
fn claude_ask(
    h: &Host,
    start: &Start,
    stdin: &Value,
    input_raw: String,
    since: std::time::Instant,
) -> Result<Ask, String> {
    let (cfg, now) = (&start.cfg, start.now);
    let text_of = |name: &str| to_ps_string(get(Some(stdin), name));
    let (sid, tool) = (text_of("session_id"), text_of("tool_name"));
    let input = get(Some(stdin), "tool_input")
        .cloned()
        .unwrap_or(Value::Null);

    let dir = h.paths.permit_live_dir();
    let mut cache = RegistryCache::default();
    let entries = h.registry(&mut cache).unwrap_or_default();
    let table = processes();
    let held_before = requests(&dir, h.fl);
    let mut here = Where::from_os();
    here.cwd = text_of("cwd");
    let gate = permithook::gates(
        &Inputs {
            stdin,
            cfg,
            entries: &entries,
            requests: &held_before,
            now,
            fl: h.fl,
            zone: h.zone,
            data: &h.paths.data,
            claude: &h.claude_home().to_string_lossy(),
            here: &here,
        },
        &|e| is_session_alive(e, &table, h.zone, None, &h.machine, h.fl),
        &|r| permitlive::is_open(r, &dir, now, h.fl, h.zone),
    );
    let entry = match gate {
        Ok(e) if !input_raw.is_empty() => e,
        other => {
            let why = other.err().unwrap_or("no call");
            h.log(&format!("hook {sid} {tool} - {why}: the prompt alone"));
            return Err(why.to_string());
        }
    };
    // a background agent's prompt is not drawn until this returns: held only
    // while nobody is there to see it
    let hiding = !text_of("agent_id").is_empty();
    if hiding && !permithook::away(cfg, h.idle()) {
        h.log(&format!(
            "hook {sid} {tool} - an agent's, and you are at the PC: the prompt alone"
        ));
        return Err("at the PC".to_string());
    }

    let cwd = Some(text_of("cwd"))
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| entry.cwd.clone());
    // the chat's own transcript, from its id; the one stdin names else
    let tp = transcript(&h.claude_home(), &sid, &entry.cwd, h.fl)
        .unwrap_or_else(|| PathBuf::from(text_of("transcript_path")));
    let named = claude_title(&tp, h.fl).unwrap_or_else(|| entry.name.clone());
    let title = format_title(&named, 60);
    Ok(Ask {
        sid,
        tool,
        input,
        input_raw,
        cwd,
        title,
        path: tp,
        home: h.claude_home().to_string_lossy().into_owned(),
        cli_pid: entry.pid.into(),
        created: None,
        hiding,
        claude: Some(entry),
        since,
    })
}

/// The chat of Codex or Copilot CLI that `sid` names: its transcript, its
/// title and its process. None for no such chat.
fn cli_chat(
    h: &Host,
    sid: &str,
    stdin: &Value,
    cwd: &str,
    table: &HashMap<u32, Proc>,
    here: &Where,
) -> Option<(PathBuf, String, u32)> {
    let home = h.cli_home(h.cli);
    let (path, named, pid) = if h.cli == Cli::Codex {
        let path = PathBuf::from(to_ps_string(get(Some(stdin), "transcript_path")));
        let sessions = home.join("sessions");
        let own = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().ends_with(&format!("{sid}.jsonl")));
        if !own
            || !path.is_file()
            || !path_under_in(&path.to_string_lossy(), &sessions.to_string_lossy(), here)
        {
            return None;
        }
        let names = fs::read_to_string(home.join("session_index.jsonl")).unwrap_or_default();
        let named = names
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|o| ieq(&to_ps_string(get(Some(o), "id")), sid))
            .map(|o| to_ps_string(get(Some(&o), "thread_name")))
            .rfind(|n| !n.is_empty());
        (path, named, ancestor(table, "codex"))
    } else {
        let folder = home.join("session-state").join(sid);
        let pid = fs::read_dir(&folder)
            .ok()?
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.strip_prefix("inuse.")?
                    .strip_suffix(".lock")?
                    .parse::<u32>()
                    .ok()
            })
            .find(|pid| {
                table
                    .get(pid)
                    .is_some_and(|p| ieq(&p.name, "copilot") || ieq(&p.name, "node"))
            })?;
        let path = folder.join("events.jsonl");
        let named = copilot::workspace(&path, h.fl).remove("name");
        (path, named.filter(|n| !n.is_empty()), pid)
    };
    let leaf = Path::new(cwd)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let title = named
        .or(leaf)
        .unwrap_or_else(|| format!("a {} chat", h.cli.name()));
    Some((path, format_title(&title, 60), pid))
}

/// The pid of the nearest process above this one whose name starts `name`;
/// 0 for none.
fn ancestor(table: &HashMap<u32, Proc>, name: &str) -> u32 {
    let mut pid = std::process::id();
    for _ in 0..8 {
        let Some(p) = table.get(&pid).and_then(|p| table.get(&p.parent)) else {
            break;
        };
        if p.name.to_ascii_lowercase().starts_with(name) {
            return p.pid;
        }
        pid = p.pid;
    }
    0
}

/// A queued run of chatq's own: nobody's to hold, as Claude's `sdk-cli` runs
/// are not. One that has no chat id yet counts for every chat of its CLI.
fn queued_run(h: &Host, sid: &str) -> bool {
    read_jobs(&h.paths.queue_dir(), h.fl).iter().any(|j| {
        let text = |k: &str| to_ps_string(get(Some(j), k));
        let chat = text("sessionId");
        ieq(&text("state"), "running")
            && Cli::of(&text("provider")) == h.cli
            && (chat.is_empty() || ieq(&chat, sid))
    })
}

/// A prompt of Codex's or Copilot CLI's as one to hold, or what became of it,
/// logged.
fn cli_ask(
    h: &Host,
    start: &Start,
    stdin: &Value,
    input_raw: String,
    since: std::time::Instant,
) -> Result<Ask, String> {
    let alone = |who: &str, why: &str| {
        h.log(&format!("hook {who} - {why}: the prompt alone"));
        why.to_string()
    };
    let call = permitcli::parse(h.cli, stdin).map_err(|why| alone(h.cli.name(), why))?;
    let who = format!("{} {}", call.session, call.tool);
    if input_raw.is_empty() {
        return Err(alone(&who, "no call"));
    }
    let table = processes();
    let dir = h.paths.permit_live_dir();
    let open = requests(&dir, h.fl)
        .iter()
        .filter(|r| permitlive::is_open(r, &dir, start.now, h.fl, h.zone))
        .count();
    let mut here = Where::from_os();
    here.cwd = call.cwd.clone();
    let homes = [Cli::Codex, Cli::CopilotCli].map(|c| h.cli_home(c).to_string_lossy().into_owned());
    permitcli::gates(
        &permitcli::Inputs {
            cfg: &start.cfg,
            call: &call,
            mode: &to_ps_string(get(Some(stdin), "permission_mode")),
            now: start.now,
            fl: h.fl,
            zone: h.zone,
            data: &h.paths.data,
            claude: &h.claude_home().to_string_lossy(),
            homes: &homes,
            here: &here,
            open,
        },
        h.cli,
    )
    .map_err(|why| alone(&who, why))?;
    let (path, title, pid) = cli_chat(h, &call.session, stdin, &call.cwd, &table, &here)
        .ok_or_else(|| alone(&who, "no such chat"))?;
    if queued_run(h, &call.session) {
        return Err(alone(&who, "a queued run"));
    }
    if h.cli == Cli::Codex && permitcli::reviewed(&path, h.fl) {
        return Err(alone(&who, "Codex's own reviewer decides"));
    }
    // the CLI draws no prompt until this returns
    if !permithook::away(&start.cfg, h.idle()) {
        h.log(&format!("hook {who} - you are at the PC: the prompt alone"));
        return Err("at the PC".to_string());
    }
    Ok(Ask {
        sid: call.session,
        tool: call.tool,
        input: call.input,
        input_raw,
        cwd: call.cwd,
        title,
        path,
        home: h.cli_home(h.cli).to_string_lossy().into_owned(),
        cli_pid: pid.into(),
        created: table.get(&pid).and_then(|p| p.created),
        hiding: true,
        claude: None,
        since,
    })
}

/// The request written, and held until something ends it.
fn hold(h: &Host, start: Start, ask: Ask) -> Result<String, String> {
    let Start {
        cfg,
        stamp: mut cfg_stamp,
        now,
    } = start;
    let Ask {
        sid,
        tool,
        input,
        input_raw,
        cwd,
        title,
        path: tp,
        home,
        cli_pid,
        created,
        hiding,
        claude,
        since,
    } = ask;
    let config = h.paths.config();
    let dir = h.paths.permit_live_dir();
    let mut cache = RegistryCache::default();
    let tp_began = fs::metadata(&tp).map(|m| m.len()).unwrap_or(0);
    let mut read_from = tp_began;

    let key = replyconfig::read_in(&cfg, now, h.fl, h.zone).master;
    let mut device = devicekey::read(&cfg);
    let until = match h.wait_secs.filter(|s| *s > 0) {
        Some(s) => now + TimeDelta::seconds(s.into()),
        None => now + TimeDelta::minutes(ask_config(&cfg, h.fl).wait_minutes.into()),
    };
    let rid = random_rid();
    let dig = digest(&rid, &tool, &input_raw);
    // the card the phone would get
    let job = json!({"title": permithook::title_of(&json!({"title": title})), "cwd": cwd});
    let excerpt = permit_excerpt(&tool, Some(&input), &cwd, h.fl, &network_path);
    let risk = labels(h.cli, &tool, &input, &cwd);
    let card = card_json(&tool, &excerpt, risk, &job, &dig, until, h.fl);
    if !shown(&tool, &input, &cwd, &card) {
        h.log(&format!(
            "hook {sid} {tool} - too long for the card, or part of it hidden: the prompt alone"
        ));
        return Ok("not shown whole".to_string());
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // one whose chat closed on it still has its command on disk
    permitlive::sweep(&dir, now, h.fl, h.zone);
    // the lock first: a request that says `lock` is never seen before it.
    // Held to the end, and the OS lets go of it when this process dies
    let _lock = take_lock(&dir.join(format!("{rid}.lock"))).map_err(|e| e.to_string())?;
    let mut held = Held {
        rid: rid.clone(),
        dir: dir.clone(),
        req: json!({"v": 1, "rid": rid, "state": "open", "session": sid, "cwd": cwd,
            "title": title, "provider": h.cli.name(), "tool": tool, "inputRaw": input_raw,
            "toolUseId": "", "digest": dig, "at": stamp_utc(now), "until": stamp_utc(until),
            "hookPid": std::process::id(), "cliPid": cli_pid, "lock": true,
            "deviceKey": device.is_some()}),
        aids: Vec::new(),
        until,
        hiding,
        cfg,
        ringing: None,
        rang: None,
    };
    held.write_sent(&random_rid(), until)?;
    held.save()?;
    h.log(&format!(
        "hook {rid} {sid} - holding {tool} until {}",
        h.zone.wall(until).format("%H:%M")
    ));

    let ans_path = permitlive::answer_file(&dir, &rid);
    let mut used = Used::default();
    let mut bad_seen: Vec<String> = Vec::new();
    let (at_ms, until_ms) = (now.timestamp_millis(), until.timestamp_millis());
    let began = std::time::Instant::now();
    let step = Duration::from_millis(h.step());
    let (mut pc_look, mut cli_look) = (began, began);
    let mut cfg_look: Option<std::time::Instant> = None;
    let mut waiting = Waiting::default();
    // the prompt may be answered before the first look: what the registry said
    // as the request began counts as one
    if let Some(e) = &claude {
        waiting.look(Some(&e.status));
    }
    let mut tool_use_id = String::new();
    let mut tried = false;
    loop {
        std::thread::sleep(step);
        let t = Utc::now();
        // another CLI's prompt comes up only once this returns: whoever is
        // back gets it before any answer is looked at. Idle time that cannot
        // be read is somebody there
        if claude.is_none() && h.idle().is_none_or(|s| s < since.elapsed().as_secs_f64()) {
            h.log(&format!("hook {rid} - you are back at the PC"));
            held.end(h, "back");
            return Ok("back".to_string());
        }
        held.ring(h, Duration::ZERO)?;
        // an answer may be sealed for the alert under way, whose aid is not
        // known yet
        let ans = if held.ringing.is_none() {
            fsx::read_json(&ans_path, h.fl)
        } else {
            None
        };
        // looked at before every answer too: the key of a phone unpaired a
        // moment ago allows nothing
        if ans.is_some() || cfg_look.is_none_or(|l| l.elapsed() >= Duration::from_secs(10)) {
            cfg_look = Some(std::time::Instant::now());
            let stamp = config_stamp(&config);
            if stamp != cfg_stamp {
                cfg_stamp = stamp;
                let c2 = read_config(&config, h.fl);
                let rc2 = replyconfig::read_in(&c2, t, h.fl, h.zone);
                // a device key that changed or went is only dropped: the
                // request stays, for the phone
                if devicekey::read(&c2) != device {
                    device = None;
                }
                if !permitlive::on(&c2) || !rc2.links || rc2.master != key {
                    h.log(&format!(
                        "hook {rid} - switched off, or the phone paired again"
                    ));
                    held.end(h, "off");
                    return Ok("off".to_string());
                }
            }
        }
        if let Some(ans) = ans {
            let sig = to_ps_string(get(Some(&ans), "raw"));
            if !bad_seen.contains(&sig) {
                let by_key = answer::key_for(
                    &ans,
                    key.as_deref().map(Vec::as_slice),
                    device.as_deref().map(Vec::as_slice),
                    h.fl,
                );
                let mut why = None;
                let mut got = None;
                for aid in &held.aids {
                    let req = PermitReq {
                        aid: Some(aid),
                        digest: &dig,
                        at_ms,
                        until_ms,
                    };
                    let v = answer::permit(&req, &ans, by_key, &mut used, h.fl);
                    match v.verdict {
                        Verdict::Allow => got = Some((true, None)),
                        Verdict::Refuse => got = Some((false, v.note)),
                        // unlike a run, nothing is waiting on a no: the
                        // prompt is in front of the user
                        Verdict::Wait | Verdict::RefuseUnverified => why = v.why,
                    }
                    if got.is_some() {
                        break;
                    }
                }
                if let Some((allow, note)) = got {
                    let line = if h.cli == Cli::Claude {
                        permithook::decision(allow, note.as_deref())
                    } else {
                        permitcli::decision(h.cli, allow, note.as_deref())
                    };
                    write_stdout(line.as_bytes()).map_err(|e| e.to_string())?;
                    let state = if allow { "allowed" } else { "refused" };
                    h.log(&format!("hook {rid} - {state} by an answer"));
                    held.end(h, state);
                    return Ok(state.to_string());
                }
                bad_seen.push(sig);
                h.log(&format!(
                    "hook {rid} - an answer not taken: {}",
                    why.unwrap_or_default()
                ));
            }
        }

        if claude.is_some() && tool_use_id.is_empty() && (t - now).num_seconds() < MATCH_FOR_SECS {
            tool_use_id = call_id(h, &tp, tp_began, &tool, &input);
            if !tool_use_id.is_empty() {
                held.req["toolUseId"] = json!(tool_use_id);
                held.save()?;
            }
        }

        let mut end: Option<(&str, &str)> = None;
        if t >= until {
            end = Some(("timeout", "the wait is over; the prompt stays"));
        }
        // input since the request began is someone come back, who must see
        // the agent's prompt
        if end.is_none() && hiding && h.idle().is_some_and(|s| s < since.elapsed().as_secs_f64()) {
            end = Some(("back", "you are back at the PC"));
        }
        if let Some(entry) = &claude
            && end.is_none()
            && due(&mut pc_look, 2)
        {
            let answered =
                !tool_use_id.is_empty() && result_since(&tp, &mut read_from, &tool_use_id);
            let status = h.registry(&mut cache).and_then(|l| {
                l.into_iter()
                    .find(|e| e.pid == entry.pid && ieq(&e.session_id, &sid))
                    .map(|e| e.status)
            });
            if waiting.look(status.as_deref()) || answered {
                end = Some(("pc", "answered at the PC"));
            }
        }
        if end.is_none() && due(&mut cli_look, 5) {
            let table = processes();
            let found = u32::try_from(cli_pid).ok().and_then(|p| table.get(&p));
            let gone = match &claude {
                Some(e) => !is_claude_process(found, e.proc_start.as_ref()),
                // no process found above the hook is none to lose
                None => cli_pid != 0 && found.is_none_or(|p| p.created != created),
            };
            if gone {
                end = Some(("gone", "its CLI is gone"));
            }
        }
        if let Some((state, said)) = end {
            h.log(&format!("hook {rid} - {said}"));
            held.end(h, state);
            return Ok(state.to_string());
        }

        if !tried {
            let cfg = read_config(&config, h.fl);
            let look = PushLook {
                elapsed: (t - now).num_seconds(),
                hiding,
                user_present: chatq_send::gate::user_present(&cfg, h.idle()),
                quiet_holds: permithook::quiet_holds(&cfg, h.seams.clock.unwrap_or(t), h.zone),
                pushed_last_hour: permithook::pushed_since(&requests(&dir, h.fl), t, h.fl, h.zone),
            };
            let due = permithook::push_due(&look);
            // rung late or not at all: the chat's own `needs input` alert is
            // no longer held back for it
            if permithook::push_held(&look) && held.req.get("noPush").is_none() {
                held.req["noPush"] = json!(true);
                held.save()?;
            }
            if due {
                tried = true;
                let call = Call {
                    tool: tool.clone(),
                    input: input.clone(),
                    session: sid.clone(),
                    cwd: cwd.clone(),
                    title: permithook::title_of(&held.req),
                    path: tp.to_string_lossy().into_owned(),
                    home: home.clone(),
                    hiding,
                    tool_use_id: tool_use_id.clone(),
                    until,
                };
                let (tx, rx) = channel();
                let (host, rid, dig) = (h.clone(), rid.clone(), dig.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(push(&host, &rid, &dig, &call));
                });
                held.ringing = Some(rx);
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
            .join(format!("chatqd-permitlive-{name}"));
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
            cli: Cli::Claude,
            codex_home: String::new(),
            copilot_home: String::new(),
            user_home: root.to_path_buf(),
            machine: "TESTPC".into(),
            wait_secs: Some(5),
            step_ms: Some(20),
            seams: Seams::default(),
            start_watcher: |_| {},
        }
    }

    #[test]
    fn what_is_not_held_is_logged_and_leaves_no_file() {
        let r = root("silent");
        let h = host(&r);
        assert_eq!(go(&h, "not json"), "unread");
        let line = r#"{"hook_event_name":"PermissionRequest","tool_name":"AskUserQuestion","session_id":"s1","tool_input":{}}"#;
        assert_eq!(go(&h, line), "a question or a plan");
        // no config: the switch is off
        let line = r#"{"hook_event_name":"PermissionRequest","tool_name":"Bash","session_id":"s1","tool_input":{"command":"ls"}}"#;
        assert_eq!(go(&h, line), "off");
        let log = fs::read_to_string(h.paths.log_dir().join("permit.log")).unwrap();
        assert!(
            log.contains("] hook s1 Bash - off: the prompt alone"),
            "{log}"
        );
        assert!(!h.paths.permit_live_dir().exists());
    }

    #[test]
    fn only_whole_new_lines_count_as_the_calls_result() {
        let r = root("result");
        let p = r.join("t.jsonl");
        let line =
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1"}]}}"#;
        fs::write(&p, format!("old\n{line}")).unwrap();
        let mut from = 4;
        assert!(!result_since(&p, &mut from, "t1"), "cut in two");
        assert_eq!(from, 4);
        fs::write(&p, format!("old\n{line}\n")).unwrap();
        assert!(result_since(&p, &mut from, "t1"));
        assert!(!result_since(&p, &mut from, "t1"), "read once");
    }
}
