//! The world of one run's end that run_complete_vectors.rs and journal.rs
//! both run [chatq_core::runpost::finish] over: the case's data folder, the
//! plan, and [Scripted], the Io that answers the case's `ans` and keeps what
//! was called. Included with
//! `#[path = "common/rcworld.rs"] mod rcworld;`.

#![allow(dead_code)]

use chatq_core::autostreak::Stepped;
use chatq_core::culture::Culture;
use chatq_core::gates;
use chatq_core::jobs::set_prop;
use chatq_core::journal::Files;
use chatq_core::json::{eq_str, get, to_ps_string, truthy};
use chatq_core::lane::{Alert, LaneIo, Page};
use chatq_core::live::types::Entry;
use chatq_core::paths::Paths;
use chatq_core::prelive::Act;
use chatq_core::probe::Probe;
use chatq_core::run::{Kept, KeptAct, Launch, PermitPlan, Plan, Started};
use chatq_core::runcarry::{RunCarry, Took};
use chatq_core::runenv::Cli;
use chatq_core::runlive::{self, Listed, ShowArgs};
use chatq_core::runpost::{PostIo, Ran};
use chatq_core::runpre::move_state;
use chatq_core::runstate::{Run, Was};
use chatq_core::state::WatchState;
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use chatq_core::transcript::Last;
use chatq_core::worktree::Status;
use chrono::{DateTime, FixedOffset, Utc};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

const NOW: &str = "2026-10-15T03:00:00.0000000Z";

pub fn utc(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

pub fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

pub fn text(v: &Value, name: &str) -> String {
    to_ps_string(get(Some(v), name))
}

/// The generator's `Expand-NvRcData`: `%DJ%` is the data folder as JSON text
/// holds it inside a string, `%D%` the folder.
pub fn expand(v: &Value, data: &str) -> Value {
    match v {
        Value::String(s) => Value::String(
            s.replace("%DJ%", &data.replace('\\', "\\\\"))
                .replace("%D%", data),
        ),
        Value::Array(a) => Value::Array(a.iter().map(|x| expand(x, data)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| (k.clone(), expand(x, data)))
                .collect::<Map<_, _>>(),
        ),
        other => other.clone(),
    }
}

/// The generator's `Hide-NvRcData`: the folder as `%D%`.
pub fn hide(v: &Value, data: &str) -> Value {
    match v {
        Value::String(s) => Value::String(s.replace(data, "%D%")),
        Value::Array(a) => Value::Array(a.iter().map(|x| hide(x, data)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| (k.clone(), hide(x, data)))
                .collect::<Map<_, _>>(),
        ),
        other => other.clone(),
    }
}

/// The generator's `Get-NvRcRunView`.
pub fn run_view(r: &Run) -> Value {
    json!({
        "hostPids": r.host_pids,
        "oldProcess": r.old_process,
        "away": r.away,
        "beside": r.beside,
        "handoverId": r.handover_id,
        "tabClosed": r.tab_closed,
    })
}

/// The world of one run's end: the clock stands still, as the generator's
/// does, and each leaf answers the case's `ans`.
pub struct Scripted {
    pub paths: Paths,
    pub now: Instant,
    pub culture: Culture,
    pub fl: Flavour,
    pub input: Value,
    pub calls: Vec<Value>,
    /// the job as each [PostIo::write_job] was given it, with its `took`
    pub writes: Vec<(Value, String)>,
    /// the job as [PostIo::write_ended] was given it
    pub ended: Option<Value>,
    /// the job's file: what [PostIo::write_job] last wrote, which a restart
    /// reads as Find-ChatqJob does. Shared with the Io a restart makes.
    pub store: Rc<RefCell<Value>>,
    /// every [PostIo::send_alerts], as the step takes it
    pub sent: Rc<RefCell<Vec<Value>>>,
    /// W as [PostIo::save_state] last saved it: what the next chatqd loads
    pub disk_w: Rc<RefCell<Option<Value>>>,
    /// runs overlap here, as chatqd's worlds say (the lane rule of
    /// `lane::put_block`): off for the vectors, which
    /// PowerShell's watcher answers
    pub overlap: bool,
}

impl Scripted {
    /// The same world for a chatqd that starts again: nothing called yet, the
    /// job file, the alerts sent and the saved W still as they were.
    pub fn again(&self) -> Scripted {
        Scripted {
            paths: self.paths.clone(),
            now: self.now,
            culture: self.culture.clone(),
            fl: self.fl,
            input: self.input.clone(),
            calls: Vec::new(),
            writes: Vec::new(),
            ended: None,
            store: self.store.clone(),
            sent: self.sent.clone(),
            disk_w: self.disk_w.clone(),
            overlap: self.overlap,
        }
    }
    fn call(&mut self, call: Value) {
        self.calls.push(call);
    }
    fn ans(&self) -> &Value {
        &self.input["ans"]
    }
    pub fn fail_path(&self) -> PathBuf {
        self.paths.permit_dir().join("bridge-failed.json")
    }
    /// The registry's entries as the case gives them, `None` where the read
    /// throws; the call is Get-ChatqLiveSessions's, which the late window and
    /// the relisting both make.
    fn live(&mut self, job: &Value) -> Option<Vec<Value>> {
        self.call(json!({
            "call": "Get-ChatqLiveSessions",
            "home": text(job, "home"),
            "registryOnly": true,
        }));
        match &self.ans()["live"] {
            Value::String(s) if s == "throws" => None,
            Value::Array(a) => Some(a.clone()),
            _ => Some(Vec::new()),
        }
    }
}

impl LaneIo for Scripted {
    fn now(&mut self) -> Instant {
        self.now
    }
    fn culture(&self) -> &Culture {
        &self.culture
    }
    fn zone(&self) -> Zone {
        zone()
    }
    fn flavour(&self) -> Flavour {
        self.fl
    }
    fn probe(&mut self, _job: &Value) -> Result<Probe, String> {
        panic!("the post-run never probes the lane");
    }
    /// Get-ChatqClaudeBlock and Get-ChatqCodexBlock, which the forced
    /// Update-ChatqBlock reads.
    fn block(&mut self, job: &Value) -> Result<Option<Instant>, String> {
        // Copilot CLI records no limit to read, so no stub is called for it
        if eq_str(get(Some(job), "provider"), "copilotcli") {
            return Ok(None);
        }
        let name = if eq_str(get(Some(job), "provider"), "codex") {
            "Get-ChatqCodexBlock"
        } else {
            "Get-ChatqClaudeBlock"
        };
        self.call(json!({"call": name, "home": text(job, "home")}));
        match &self.ans()["block"] {
            Value::String(s) if s == "throws" => Err("the files cannot be read".into()),
            Value::Null => Ok(None),
            b => Ok(Some(utc(b["until"].as_str().expect("a block's until")))),
        }
    }
    fn status(&mut self) -> Page {
        self.call(json!({"call": "Get-ChatqClaudeStatus"}));
        match self.ans()["page"].as_str() {
            Some(s) => Page::Status(s.to_string()),
            None => Page::NoAnswer,
        }
    }
    fn log(&mut self, line: &str) {
        self.call(json!({"call": "Write-ChatqWatchLog", "text": line}));
    }
    fn runs_overlap(&self) -> bool {
        self.overlap
    }
}

impl Scripted {
    fn complete_as(
        &mut self,
        job: &mut Value,
        state: &str,
        result: &Value,
        why: &str,
        existing: bool,
    ) {
        self.call(json!({
            "call": "Complete-ChatqJob",
            "state": state,
            "result": result,
            "why": why,
            "existing": existing,
            "every": truthy(get(Some(job), "every")),
        }));
        set_prop(job, "result", result.clone());
        set_prop(job, "endedAt", json!(stamp_utc(self.now)));
        set_prop(job, "endLen", Value::Null);
        set_prop(job, "runnerPid", Value::Null);
        move_state(job, state, why, self.now);
    }
    fn state_as(&mut self, job: &mut Value, state: &str, why: &str, existing: bool) {
        self.call(json!({
            "call": "Set-ChatqJobState",
            "state": state,
            "why": why,
            "existing": existing,
        }));
        move_state(job, state, why, self.now);
    }
}

impl PostIo for Scripted {
    fn prompt_landed(&mut self, job: &Value, prompt: &str) -> bool {
        self.call(json!({
            "call": "Test-ChatqPromptLanded",
            "path": text(job, "path"),
            "prompt": prompt,
            "since": text(job, "startedAt"),
            "provider": text(job, "provider"),
        }));
        truthy(self.ans().get("landed"))
    }
    fn last_turn(&mut self, path: &str) -> Result<Option<Last>, String> {
        self.call(json!({"call": "Get-ChatqLastTurn", "path": path}));
        match &self.ans()["lastTurn"] {
            Value::String(s) if s == "throws" => Err("the transcript cannot be read".into()),
            Value::Null => Ok(None),
            t => Ok(Some(Last {
                uuid: String::new(),
                limit: false,
                overloaded: false,
                resets_at: t["resetsAt"].as_str().map(utc),
                at: None,
                cwd: None,
                kind: String::new(),
                text: String::new(),
                stop_reason: String::new(),
            })),
        }
    }
    fn config(&mut self) -> Value {
        self.call(json!({"call": "Get-ChatqConfig"}));
        self.ans()["config"].clone()
    }
    fn complete_job(&mut self, job: &mut Value, state: &str, result: &Value, why: &str) {
        self.complete_as(job, state, result, why, false);
    }
    fn complete_job_existing(&mut self, job: &mut Value, state: &str, result: &Value, why: &str) {
        self.complete_as(job, state, result, why, true);
    }
    fn set_job_state(&mut self, job: &mut Value, state: &str, why: &str) {
        self.state_as(job, state, why, false);
    }
    fn set_job_state_existing(&mut self, job: &mut Value, state: &str, why: &str) {
        self.state_as(job, state, why, true);
    }
    fn auto_streak(&mut self, job: &Value) -> Stepped {
        self.call(json!({
            "call": "Step-ChatqAutoStreak",
            "jobId": text(job, "id"),
            "state": text(job, "state"),
        }));
        let step = &self.ans()["step"];
        let stopped = truthy(step.get("stopped"));
        let line = stopped.then(|| text(step, "line"));
        Stepped { stopped, line }
    }
    fn save_state(&mut self, w: &WatchState) {
        self.call(json!({"call": "Save-ChatqWatchState"}));
        *self.disk_w.borrow_mut() = Some(w.to_w());
    }
    fn board(&mut self) {
        self.call(json!({"call": "Write-ChatqBoard"}));
    }

    fn run_outcome(&mut self, plan: &Plan) -> Result<Value, String> {
        self.call(json!({"call": "Get-ChatqRunOutcome", "jobId": text(&plan.job, "id")}));
        if self.input["launch"] == "throws" {
            return Err("the run's end cannot be read".into());
        }
        Ok(self.input["out"].clone())
    }
    fn remove_cancel(&mut self, path: &Path) {
        let _ = fs::remove_file(path);
    }
    fn close_permit_run(&mut self, job: &mut Value, permit: &PermitPlan) {
        self.call(json!({
            "call": "Close-ChatqPermitRun",
            "jobId": text(job, "id"),
            "runId": permit.run_id,
        }));
        if truthy(get(Some(job), "permitWaiting")) {
            set_prop(job, "permitWaiting", Value::Null);
        }
    }
    fn clear_permit_failure(&mut self) {
        let _ = fs::remove_file(self.fail_path());
    }
    fn new_chat_path(&mut self, job: &mut Value) {
        self.call(json!({"call": "Update-ChatqNewChatPath", "jobId": text(job, "id")}));
        let found = self.ans()["chatPath"].clone();
        if !found.is_null() {
            set_prop(job, "path", found["path"].clone());
            set_prop(job, "group", found["group"].clone());
        }
    }
    fn held_title(&mut self, job: &mut Value) {
        self.call(json!({"call": "Update-ChatqHeldTitle", "jobId": text(job, "id")}));
        let held = self.ans()["heldTitle"].clone();
        if !held.is_null() {
            set_prop(job, "title", held["title"].clone());
            set_prop(job, "titleHeld", json!(false));
        }
    }
    fn permit_log(&mut self, line: &str) {
        self.call(json!({"call": "Write-ChatqPermitLog", "text": line}));
    }
    fn save_permit_failure(&mut self, seq: &Value, why: &str) {
        let p = self.fail_path();
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        let body = json!({"at": stamp_utc(self.now), "seq": seq, "why": why});
        fs::write(p, body.to_string()).unwrap();
    }
    fn late_window(&mut self, job: &Value, run_start: Instant) -> Result<bool, String> {
        let Some(live) = self.live(job) else {
            return Err("the registry cannot be read".into());
        };
        // each entry's start by its pid, which the case numbers apart
        let starts: Vec<Instant> = live
            .iter()
            .map(|e| utc(e["Start"].as_str().expect("an entry's Start")))
            .collect();
        let entries: Vec<Entry> = live
            .iter()
            .map(|e| Entry {
                pid: e["Pid"].as_i64().unwrap_or(0) as i32,
                session_id: to_ps_string(e.get("SessionId")),
                kind: to_ps_string(e.get("Kind")),
                entrypoint: to_ps_string(e.get("Entrypoint")),
                ..Entry::default()
            })
            .collect();
        let z = zone();
        Ok(runlive::late_window(
            &entries,
            &text(job, "sessionId"),
            z.wall(run_start),
            &mut |e: &Entry| {
                let at = starts[entries.iter().position(|x| std::ptr::eq(x, e)).unwrap()];
                z.wall(at)
            },
        ))
    }
    fn run_took(&mut self, path: &str, from: i64) -> Option<Took> {
        self.call(json!({"call": "Get-ChatqRunTook", "path": path, "from": from}));
        let t = &self.ans()["took"];
        if t.is_null() {
            return None;
        }
        Some(Took {
            ultracode: t["ultracode"].as_bool(),
            effort: t["effort"].as_str().map(str::to_string),
        })
    }
    fn relist(&mut self, job: &Value) -> Result<Listed, String> {
        let Some(live) = self.live(job) else {
            return Err("the registry cannot be read".into());
        };
        let ids: Vec<String> = live
            .iter()
            .map(|e| to_ps_string(e.get("SessionId")))
            .collect();
        self.call(json!({
            "call": "Repair-ChatListed",
            "path": text(job, "path"),
            "sessionId": text(job, "sessionId"),
            "live": ids,
        }));
        match self.ans()["listed"].as_str().unwrap_or_default() {
            "throws" => Err("the chat cannot be listed".into()),
            w if w.eq_ignore_ascii_case("listed") => Ok(Listed::Listed),
            w if w.eq_ignore_ascii_case("relisted") => Ok(Listed::Relisted),
            w if w.eq_ignore_ascii_case("unlistable") => Ok(Listed::Unlistable),
            w if w.eq_ignore_ascii_case("held") => Ok(Listed::Held),
            _ => Ok(Listed::Unknown),
        }
    }
    fn idle_seconds(&mut self) -> Option<f64> {
        self.call(json!({"call": "Get-ChatqIdleSeconds"}));
        self.ans()["idle"].as_f64()
    }
    fn show_fresh(&mut self, job: &Value, args: &ShowArgs) -> Result<Option<String>, String> {
        self.call(json!({
            "call": "Show-ChatFresh",
            "via": "run",
            "sessionId": text(job, "sessionId"),
            "cwd": text(job, "cwd"),
            "title": text(job, "title"),
            "configDir": text(job, "home"),
            "transcript": text(job, "path"),
            "seconds": args.seconds,
            "away": args.away,
            "auto": args.auto,
            "handoverPids": args.handover_pids,
            "jobId": args.job_id,
        }));
        match &self.ans()["show"] {
            Value::String(s) if s == "throws" => Err("the window cannot be asked".into()),
            Value::Null => Ok(None),
            s => Ok(Some(to_ps_string(s.get("OldProcess")))),
        }
    }
    fn reload_request(&mut self, title: &str, cwd: &str, kind: &str) {
        self.call(json!({
            "call": "Write-ChatReloadRequest",
            "title": title,
            "cwd": cwd,
            "kind": kind,
        }));
    }
    fn worktree_status(&mut self, entry: &Value) -> Status {
        self.call(json!({
            "call": "Get-ChatqWorktreeStatus",
            "path": text(entry, "path"),
            "branch": text(entry, "branch"),
        }));
        let w = &self.ans()["worktree"];
        Status {
            exists: true,
            changes: w["changes"].as_u64().unwrap_or(0) as usize,
            ignored: 0,
            commits: w["commits"].as_i64().unwrap_or(0),
            tip: None,
            error: w["error"].as_str().map(str::to_string),
        }
    }
    fn job_log(&mut self, line: &str) {
        self.call(json!({"call": "Write-ChatqJobLog", "text": line}));
    }
    fn write_job(&mut self, job: &Value, took: &str) {
        self.writes.push((job.clone(), took.to_string()));
        *self.store.borrow_mut() = job.clone();
    }
    fn write_ended(&mut self, job: &Value, run: &Run) {
        self.call(json!({
            "call": "Write-ChatqRunEnded",
            "jobId": text(job, "id"),
            "state": text(job, "state"),
            "run": run_view(run),
        }));
        self.ended = Some(job.clone());
    }
    fn send_alerts(&mut self, alerts: &[Alert], tag: &str) -> bool {
        let sent: Vec<Value> = alerts.iter().map(alert_view).collect();
        self.sent
            .borrow_mut()
            .push(json!({"tag": tag, "alerts": sent}));
        true
    }
}

/// W as a case seeds it: the lists of pairs, in the encoding a step's `w`
/// carries (lane_vectors.rs), with `scannedAt` too.
pub fn seeded(seed: Option<&Value>) -> WatchState {
    let mut w = WatchState::default().to_w();
    if let Some(s) = seed {
        for (name, tag) in [
            ("blocked", Some("psobject")),
            ("outage", Some("hashtable")),
            ("lastAllowed", None),
            ("probeFails", None),
            ("scannedAt", None),
            ("authAlerted", None),
        ] {
            let pairs: Vec<Value> = s[name]
                .as_array()
                .unwrap_or_else(|| panic!("W {name}"))
                .iter()
                .map(|p| {
                    let mut v = p["v"].clone();
                    if let (Some(tag), Value::Object(m)) = (tag, &mut v) {
                        let mut tagged = Map::new();
                        tagged.insert("_type".into(), tag.into());
                        tagged.extend(std::mem::take(m));
                        v = Value::Object(tagged);
                    }
                    json!({"k": p["k"], "v": v})
                })
                .collect();
            w[name] = Value::Array(pairs);
        }
    }
    WatchState::from_w(&w).expect("a seed that reads back")
}

/// W as the answer gives it: each map's pairs, sorted by key, an entry as
/// PowerShell's own fields.
pub fn view(w: &WatchState) -> Value {
    let out = w.to_w();
    let mut v = Map::new();
    for name in [
        "blocked",
        "outage",
        "lastAllowed",
        "probeFails",
        "scannedAt",
        "authAlerted",
    ] {
        let mut pairs: Vec<Value> = out[name]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let mut e = p["v"].clone();
                if let Value::Object(m) = &mut e {
                    m.remove("_type");
                }
                json!({"k": p["k"], "v": e})
            })
            .collect();
        pairs.sort_by(|a, b| a["k"].as_str().cmp(&b["k"].as_str()));
        v.insert(name.into(), Value::Array(pairs));
    }
    Value::Object(v)
}

pub fn alert_view(a: &Alert) -> Value {
    json!({"event": a.event, "text": a.text, "priority": a.priority, "loud": false})
}

/// The journal's files in memory: what [Files] keeps for a test that kills a
/// walk at every call, and the restart that follows reads. Cloned, it is the
/// same folder.
#[derive(Clone, Default)]
pub struct MemFiles(pub Rc<RefCell<BTreeMap<PathBuf, String>>>);

impl Files for MemFiles {
    fn save(&self, path: &Path, text: &str) -> io::Result<()> {
        self.0
            .borrow_mut()
            .insert(path.to_path_buf(), text.to_string());
        Ok(())
    }
    fn read(&self, path: &Path) -> io::Result<String> {
        self.0
            .borrow()
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }
    fn remove(&self, path: &Path) {
        self.0.borrow_mut().remove(path);
    }
    fn set_aside(&self, path: &Path) {
        let mut m = self.0.borrow_mut();
        if let Some(t) = m.remove(path) {
            let mut bad = path.as_os_str().to_owned();
            bad.push(".bad");
            m.insert(PathBuf::from(bad), t);
        }
    }
    fn list(&self, dir: &Path) -> Vec<String> {
        self.0
            .borrow()
            .keys()
            .filter(|p| p.parent() == Some(dir))
            .filter_map(|p| Some(p.file_name()?.to_str()?.to_string()))
            .collect()
    }
}

/// A run's end made ready: the sandbox written, the plan, `ran`, W as the case
/// seeds it, and the Io.
pub struct World {
    pub io: Scripted,
    pub plan: Plan,
    pub ran: Ran,
    pub w: WatchState,
    pub cancel: PathBuf,
    /// the data folder, which the answer hides as `%D%`
    pub data: String,
}

/// The pid the journal's chatqd has, and the job's `runnerPid` while it runs.
pub const PID: u32 = 4242;

/// The sandbox of a case under `dir`, rebuilt from nothing.
pub fn world(dir: &Path, fl: Flavour, input: &Value, time_sep: &str) -> World {
    let _ = fs::remove_dir_all(dir);
    fs::create_dir_all(dir).unwrap();
    let root = dir.to_str().unwrap().replace('/', "\\");
    assert!(
        !root.contains(['\'', '\u{2018}', '\u{2019}', '\u{201a}', '\u{201b}']),
        "the test folder holds a single quote: {root}"
    );
    let paths = Paths::new(&root);
    fs::create_dir_all(&paths.data).unwrap();
    fs::create_dir_all(&paths.queue).unwrap();
    let data = paths.data.clone();
    let input = expand(input, &data);
    for f in input["files"].as_array().unwrap() {
        let p = PathBuf::from(f["path"].as_str().unwrap());
        if f["dir"] == true {
            fs::create_dir_all(&p).unwrap();
        } else {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, f["text"].as_str().unwrap_or_default()).unwrap();
        }
    }
    let job = input["job"].clone();
    let id = text(&job, "id");
    let cancel = Path::new(&paths.queue).join(format!("{id}.cancel"));
    if input["cancelled"] == "file" {
        fs::write(&cancel, "").unwrap();
    }
    let by_stop = input["cancelled"] == "stop";
    let ran = Ran {
        cancelled: cancel.exists() || by_stop,
        by_stop,
    };
    let run = &input["run"];
    let plan = Plan {
        id: id.clone(),
        seq: text(&job, "seq"),
        title: text(&job, "title"),
        // the plan's lane is made before the run's end changes anything
        lane: gates::lane(&job),
        provider: if eq_str(get(Some(&job), "provider"), "codex") {
            Cli::Codex
        } else {
            Cli::Claude
        },
        job: job.clone(),
        launch: Launch {
            out: (input["launch"] == "out").then(|| input["out"].clone()),
            ..Launch::default()
        },
        permit: input
            .get("permit")
            .filter(|p| !p.is_null())
            .map(|p| PermitPlan {
                run_id: text(p, "runId"),
                dir: PathBuf::from(text(p, "dir")),
                mcp_path: PathBuf::new(),
                settings_path: PathBuf::new(),
                wait_minutes: 0,
                timeout_ms: 0,
            }),
        cancel: cancel.clone(),
        started: Started::default(),
        kept: Kept {
            sends_continue: truthy(input.get("sendsContinue")),
            fresh: truthy(input.get("fresh")),
            act: KeptAct {
                action: Act::Run,
                beside: None,
            },
            was_live: truthy(input.get("wasLive")),
            stale: truthy(input.get("stale")),
            into: false,
            run: Run {
                host_pids: run["hostPids"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p.as_i64().unwrap() as i32)
                    .collect(),
                old_process: text(run, "oldProcess"),
                away: run["away"].as_bool(),
                beside: run["beside"].as_str().map(str::to_string),
                handover_id: run["handoverId"].as_str().map(str::to_string),
                tab_closed: truthy(run.get("tabClosed")),
            },
            run_start: utc(input["runStart"].as_str().unwrap()),
            run_len: input["runLen"].as_i64(),
            prompt: text(&input, "prompt"),
            carry: RunCarry::default(),
            // the job as the start found it, only in a case that has one
            was: match input.get("was") {
                Some(w) => Was {
                    started_at: w["startedAt"].clone(),
                    attempts: w["attempts"].as_i64().unwrap() as i32,
                    deferred_since: w["deferredSince"].clone(),
                    defer_why: w["deferWhy"].clone(),
                    defer_since: w["deferSince"].clone(),
                    defer_note: w["deferNote"].clone(),
                    defer_tries: w["deferTries"].clone(),
                },
                None => Was::of(&job, fl),
            },
        },
    };
    // the job file as the pre-run left it, for a restart to find
    let job_file = {
        let mut j = job.clone();
        set_prop(&mut j, "state", json!("running"));
        set_prop(&mut j, "runnerPid", json!(PID));
        j
    };
    let io = Scripted {
        paths,
        now: utc(NOW),
        culture: Culture {
            name: input["culture"].as_str().unwrap().to_string(),
            time_sep: time_sep.to_string(),
            group_sep: ",".into(),
            group_sizes: vec![3],
        },
        fl,
        input: input.clone(),
        calls: Vec::new(),
        writes: Vec::new(),
        ended: None,
        store: Rc::new(RefCell::new(job_file)),
        sent: Rc::new(RefCell::new(Vec::new())),
        disk_w: Rc::new(RefCell::new(None)),
        overlap: false,
    };
    let w = seeded(input.get("w"));
    World {
        io,
        plan,
        ran,
        w,
        cancel,
        data,
    }
}
