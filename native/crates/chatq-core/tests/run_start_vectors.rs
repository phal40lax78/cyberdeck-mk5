//! native/vectors/run-start.json: [runpre::plan] against the frozen answers of
//! both PowerShells' job start.
//!
//! PowerShell ran the start with every function that has a vector of its own,
//! or that touches a file or a process of the PC, stood in for: its answer is
//! the case's and its call is recorded in order with what it was given.
//! [Scripted] stands in for the same functions through [PreIo], so what is
//! compared is the whole of what the start does: the calls, the alerts, the
//! job as it ends, the plan.
//!
//! The case's data folder is made as the case lists it (`files`), and the
//! answer has it as `%D%`. The only call the two sides do not make alike is
//! the live sessions, asked of the registry alone natively: the stand-in
//! records no switch.

#![cfg(windows)]

mod common;

use chatq_core::handover::Handed;
use chatq_core::jobs::set_prop;
use chatq_core::json::{get, to_ps_string, truthy};
use chatq_core::live::stop::{Judged, Old};
use chatq_core::live::tail::Chunk;
use chatq_core::live::types::Entry;
use chatq_core::paths::Paths;
use chatq_core::permitrun::{Bridge, PermitRun};
use chatq_core::prelive::{Act, LiveAction, Waits};
use chatq_core::run::{Launch, Plan};
use chatq_core::runcarry::RunCarry;
use chatq_core::runenv::Cli;
use chatq_core::runpre::{self, AgyHub, ContinuePrompt, Pre, PreIo, Presence};
use chatq_core::runstate::{Phase, Run};
use chatq_core::state::WatchState;
use chatq_core::time::{Flavour, Instant, Zone, stamp_utc};
use chatq_core::transcript::Last;
use chatq_core::worktree::Init;
use chrono::{DateTime, FixedOffset, Utc};
use common::{Report, load};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

const NOW: &str = "2026-10-15T03:00:00.0000000Z";

fn zone() -> Zone {
    Zone::Fixed(FixedOffset::east_opt(9 * 3600).unwrap())
}

fn utc(s: &str) -> Instant {
    DateTime::parse_from_rfc3339(s)
        .unwrap_or_else(|e| panic!("{s}: {e}"))
        .with_timezone(&Utc)
}

/// A stamp of the case as an instant, None for none.
fn when(v: &Value) -> Option<Instant> {
    v.as_str().map(utc)
}

/// The generator's `Expand-NvRpData`: `%DJ%` is the data folder as JSON text
/// holds it inside a string, `%D%` the folder.
fn expand(v: &Value, data: &str) -> Value {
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

/// The generator's `Hide-NvRpData`: the folder as `%D%`.
fn hide(v: &Value, data: &str) -> Value {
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

fn entry(v: &Value) -> Entry {
    Entry {
        pid: v["Pid"].as_i64().unwrap_or(0) as i32,
        session_id: v["SessionId"].as_str().unwrap_or_default().to_string(),
        kind: v["Kind"].as_str().unwrap_or_default().to_string(),
        ..Entry::default()
    }
}

fn entries(v: &Value) -> Vec<Entry> {
    v.as_array()
        .map(|a| a.iter().map(entry).collect())
        .unwrap_or_default()
}

fn pids(v: &[Entry]) -> Value {
    json!(v.iter().map(|e| e.pid).collect::<Vec<_>>())
}

fn text(job: &Value, name: &str) -> String {
    to_ps_string(get(Some(job), name))
}

fn opt_str(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}

fn act_of(word: &str) -> Act {
    match word {
        "run" => Act::Run,
        "defer" => Act::Defer,
        "stop" => Act::Stop,
        "warn" => Act::Warn,
        other => panic!("an action {other}"),
    }
}

fn old_of(word: &str) -> Old {
    match word {
        "none" => Old::None,
        "held" => Old::Held,
        "other" => Old::Other,
        "live" => Old::Live,
        "ended" => Old::Ended,
        "kept" => Old::Kept,
        other => panic!("an old process {other}"),
    }
}

fn waits(v: &Value) -> Option<Waits> {
    if v.is_null() {
        return None;
    }
    Some(Waits {
        since: when(&v["since"]).expect("a background's since"),
        note: opt_str(&v["note"]),
        shell_only: v["shellOnly"] == true,
    })
}

fn judged(v: &Value) -> Judged {
    let ints = |x: &Value| -> Vec<i32> {
        x.as_array()
            .map(|a| a.iter().map(|p| p.as_i64().unwrap() as i32).collect())
            .unwrap_or_default()
    };
    Judged {
        old: old_of(v["old"].as_str().unwrap()),
        host_pids: ints(&v["hostPids"]),
        stopped: ints(&v["stopped"]),
        terminal: v["terminal"] == true,
    }
}

struct Scripted {
    paths: Paths,
    fl: Flavour,
    input: Value,
    calls: Vec<Value>,
    finds: u32,
    /// the job as the last call that held it left it
    job: Value,
    /// what the last live action resolved said to do
    action: String,
}

impl Scripted {
    fn ans(&self) -> &Value {
        &self.input["ans"]
    }

    fn call(&mut self, c: Value) {
        self.calls.push(c);
    }

    fn snap(&mut self, job: &Value) {
        self.job = job.clone();
    }

    fn cancel_if(&self, at: &str) {
        if self.input["cancelAt"] == at {
            let _ = fs::create_dir_all(&self.paths.queue);
            let id = text(&self.input, "jobId");
            fs::write(
                Path::new(&self.paths.queue).join(format!("{id}.cancel")),
                "",
            )
            .unwrap();
        }
    }

    fn set_from(job: &mut Value, set: &Value) {
        if let Some(o) = set.as_object() {
            for (k, v) in o {
                set_prop(job, k, v.clone());
            }
        }
    }
}

impl PreIo for Scripted {
    fn paths(&self) -> &Paths {
        &self.paths
    }

    fn flavour(&self) -> Flavour {
        self.fl
    }

    fn zone(&self) -> Zone {
        zone()
    }

    fn now(&mut self) -> Instant {
        utc(NOW)
    }

    fn runner_pid(&mut self) -> u32 {
        self.ans()["runnerPid"].as_u64().unwrap() as u32
    }

    fn handover_off(&self) -> bool {
        self.input["handoverOff"] == true
    }

    fn find_job(&mut self, id: &str) -> Option<Value> {
        self.call(json!({"call": "Find-ChatqJob", "ref": id, "exact": true}));
        self.finds += 1;
        let job = &self.input["job"];
        if self.finds == 1 {
            if job.is_null() {
                return None;
            }
            let j = job.clone();
            self.job = j.clone();
            return Some(j);
        }
        if job.is_null() || self.input["again"] == "gone" {
            return None;
        }
        let mut j = job.clone();
        set_prop(&mut j, "state", self.input["again"].clone());
        Some(j)
    }

    fn new_chat_path(&mut self, job: &mut Value) {
        self.call(json!({"call": "Update-ChatqNewChatPath", "jobId": text(job, "id")}));
        Scripted::set_from(job, &self.ans()["newPath"].clone());
        self.snap(job);
    }

    fn held_title(&mut self, job: &mut Value) {
        self.call(json!({"call": "Update-ChatqHeldTitle", "jobId": text(job, "id")}));
        Scripted::set_from(job, &self.ans()["heldTitle"].clone());
        self.snap(job);
    }

    fn last_turn(&mut self, path: &str) -> Result<Option<Last>, String> {
        self.call(json!({"call": "Get-ChatqLastTurn", "path": path}));
        if self.ans()["lastTurnThrows"] == true {
            return Err("the transcript cannot be read".into());
        }
        let l = &self.ans()["lastTurn"];
        if l.is_null() {
            return Ok(None);
        }
        Ok(Some(Last {
            uuid: l["uuid"].as_str().unwrap_or_default().to_string(),
            limit: l["limit"] == true,
            overloaded: l["overloaded"] == true,
            resets_at: None,
            at: None,
            cwd: None,
            kind: String::new(),
            text: String::new(),
            stop_reason: String::new(),
        }))
    }

    fn read_chunk(&mut self, path: &str, size: u64) -> Option<Chunk> {
        self.call(json!({"call": "Read-ChatChunk", "path": path, "size": size}));
        let c = &self.ans()["chunk"];
        if c.is_null() {
            return None;
        }
        Some(Chunk {
            head: c["head"].as_str().unwrap_or_default().to_string(),
            tail: c["tail"].as_str().unwrap_or_default().to_string(),
            split: c["split"] == true,
        })
    }

    fn reset_lost_worktree(&mut self, job: &mut Value) -> Result<bool, String> {
        self.call(json!({"call": "Reset-ChatqLostWorktree", "jobId": text(job, "id")}));
        let r = self.ans()["resetWt"].clone();
        if r["throws"] == true {
            return Err("the worktree cannot be reset".into());
        }
        Scripted::set_from(job, &r["set"]);
        self.snap(job);
        Ok(r["reset"] == true)
    }

    fn initialize_worktree(&mut self, job: &mut Value) -> Result<Init, String> {
        self.call(json!({"call": "Initialize-ChatqWorktree", "jobId": text(job, "id")}));
        let w = self.ans()["initWt"].clone();
        if w["throws"] == true {
            return Err("the worktree cannot be made".into());
        }
        Scripted::set_from(job, &w["set"]);
        self.snap(job);
        Ok(Init {
            error: opt_str(&w["error"]),
            made: w["made"] == true,
            reused: w["made"] != true,
            branch: opt_str(&w["branch"]),
            path: opt_str(&w["path"]),
            ..Init::default()
        })
    }

    fn show_hold(&mut self, sid: &str, _now: Instant) -> Option<Instant> {
        self.call(json!({"call": "Get-ChatShowHold", "sid": sid}));
        when(&self.ans()["showHold"])
    }

    fn live_sessions(&mut self, home: &str) -> Result<Vec<Entry>, String> {
        self.call(json!({"call": "Get-ChatqLiveSessions", "home": home}));
        if self.ans()["liveThrows"] == true {
            return Err("the registry cannot be read".into());
        }
        Ok(entries(&self.ans()["live"]))
    }

    fn auto_terminal(&mut self, job: &Value, live: &[Entry]) -> bool {
        self.call(
            json!({"call": "Test-ChatqAutoTerminal", "jobId": text(job, "id"), "live": pids(live)}),
        );
        self.snap(job);
        self.ans()["autoTerminal"] == true
    }

    fn auto_hold(&mut self, job: &Value, live: &[Entry], _now: Instant) -> Option<Instant> {
        self.call(
            json!({"call": "Get-ChatqAutoHold", "jobId": text(job, "id"), "live": pids(live)}),
        );
        self.snap(job);
        when(&self.ans()["autoHold"])
    }

    fn live_action(&mut self, job: &Value, live: &[Entry], _now: Instant) -> LiveAction {
        self.call(json!({"call": "Resolve-ChatqLiveAction", "jobId": text(job, "id"), "live": pids(live)}));
        self.snap(job);
        let a = self.ans()["action"].clone();
        let word = a["action"].as_str().unwrap();
        self.action = word.to_string();
        LiveAction {
            action: act_of(word),
            live: entries(&a["live"]),
            background: waits(&a["background"]),
            beside: a["beside"] == true,
        }
    }

    fn agy_home(&mut self) -> String {
        // Antigravity's home: the case's, else the sandbox's
        match self.input.get("agyHome").and_then(Value::as_str) {
            Some(h) => h.to_string(),
            None => format!("{}\\agyhome", self.paths.data),
        }
    }

    fn agy_presence(&mut self, lock: &str) -> Presence {
        self.call(json!({"call": "Test-ChatqAgyPresence", "lock": lock}));
        match self.ans()["agyPresence"].as_str() {
            Some("held") => Presence::Held,
            Some("unsure") => Presence::Unsure,
            _ => Presence::Free,
        }
    }

    fn copilot_home(&mut self) -> String {
        match self.input.get("copilotHome").and_then(Value::as_str) {
            Some(h) => h.to_string(),
            None => format!("{}\\copilothome", self.paths.data),
        }
    }

    fn copilot_held(&mut self, dir: &str) -> bool {
        self.call(json!({"call": "Test-ChatqCopilotHeld", "dir": dir}));
        self.ans()["copilotHeld"] == true
    }

    fn agy_hub(&mut self, home: &str) -> Option<AgyHub> {
        // a call is recorded only for a case that scripts the answer: the
        // older cases read an `antigravity` path with a leaf of their own
        let h = self.ans().get("agyHub")?.clone();
        self.call(json!({"call": "Get-ChatAgyHub", "home": home}));
        h["port"].as_u64().map(|p| AgyHub {
            port: p as u32,
            pid: 0,
        })
    }

    fn judge_idle(&mut self, job: &Value, live: &[Entry]) -> Result<Judged, String> {
        self.call(json!({
            "call": "Stop-ChatIdleProcess",
            "judgeOnly": true,
            "sid": text(job, "sessionId"),
            "transcript": text(job, "path"),
            "home": text(job, "home"),
            "live": pids(live),
        }));
        self.snap(job);
        if self.ans()["judgeThrows"] == true {
            return Err("the process table cannot be read".into());
        }
        Ok(judged(&self.ans()["judge"]))
    }

    fn stop_idle(&mut self, job: &Value, live: &[Entry]) -> Result<Judged, String> {
        self.call(json!({
            "call": "Stop-ChatIdleProcess",
            "judgeOnly": false,
            "sid": text(job, "sessionId"),
            "transcript": text(job, "path"),
            "home": text(job, "home"),
            "live": pids(live),
        }));
        self.snap(job);
        if self.ans()["stopThrows"] == true {
            return Err("the process cannot be ended".into());
        }
        self.cancel_if("stop");
        Ok(judged(&self.ans()["stop"]))
    }

    fn read_prompt(&mut self, job: &Value) -> Option<String> {
        self.call(json!({"call": "Read-ChatqPrompt", "jobId": text(job, "id")}));
        self.snap(job);
        opt_str(&self.ans()["prompt"])
    }

    fn continue_prompt(&mut self, job: &Value) -> ContinuePrompt {
        self.call(json!({"call": "Get-ChatqContinuePrompt", "jobId": text(job, "id")}));
        self.snap(job);
        let c = &self.ans()["cont"];
        ContinuePrompt {
            text: c["text"].as_str().unwrap_or_default().to_string(),
            note_at: when(&c["noteAt"])
                .map(|t| t.with_timezone(&FixedOffset::east_opt(9 * 3600).unwrap()))
                .map(|t| t.format("%H:%M").to_string()),
        }
    }

    fn sync_attachments(&mut self, job: &Value) -> Vec<String> {
        self.call(json!({"call": "Sync-ChatqAttachments", "jobId": text(job, "id")}));
        self.snap(job);
        strings(&self.ans()["syncFailed"])
    }

    fn attachments(&mut self, job: &Value) -> Vec<String> {
        self.call(json!({"call": "Get-ChatqAttachments", "jobId": text(job, "id")}));
        self.snap(job);
        strings(&self.ans()["attachments"])
    }

    fn run_carry(&mut self, job: &Value) -> RunCarry {
        self.call(json!({"call": "Get-ChatqRunCarry", "jobId": text(job, "id")}));
        self.snap(job);
        let c = &self.ans()["carry"];
        RunCarry {
            ultracode: c["ultracode"] == true,
            effort: opt_str(&c["effort"]),
            ultracode_held: opt_str(&c["held"]),
            held_by: opt_str(&c["heldBy"]),
            rule_in: opt_str(&c["ruleIn"]),
        }
    }

    fn config(&mut self) -> Value {
        self.call(json!({"call": "Get-ChatqConfig"}));
        self.ans()["config"].clone()
    }

    fn user_away(&mut self, _cfg: &Value) -> Result<bool, String> {
        self.call(json!({"call": "Test-ChatqUserAway"}));
        if self.ans()["away"] == "throws" {
            return Err("the idle clock cannot be read".into());
        }
        self.cancel_if("away");
        Ok(self.ans()["away"] == true)
    }

    fn handover(&mut self, job: &Value, live: &[Entry], run: &mut Run) -> Result<Handed, String> {
        self.call(json!({
            "call": "Invoke-ChatqHandover",
            "jobId": text(job, "id"),
            "action": self.action,
            "live": pids(live),
            "hostPids": run.host_pids,
        }));
        self.snap(job);
        let h = self.ans()["handover"].clone();
        if h["throws"] == true {
            return Err("the window cannot be asked".into());
        }
        if let Some(r) = h["run"].as_object() {
            if let Some(id) = r.get("handoverId").and_then(Value::as_str) {
                run.handover_id = Some(id.to_string());
            }
            if r.get("tabClosed") == Some(&Value::Bool(true)) {
                run.tab_closed = true;
            }
        }
        self.cancel_if("handover");
        Ok(match h["result"].as_str().unwrap() {
            "in-use" => Handed::InUse {
                closed: false,
                turn: false,
            },
            "turn" => Handed::InUse {
                closed: false,
                turn: true,
            },
            "defer" => Handed::Defer {
                act: LiveAction {
                    action: Act::Defer,
                    live: entries(&h["live"]),
                    background: waits(&h["background"]),
                    beside: false,
                },
                live: entries(&h["live"]),
                closed: false,
            },
            "left" => Handed::Left {
                live: if h["live"].is_null() {
                    None
                } else {
                    Some(entries(&h["live"]))
                },
                closed: true,
            },
            _ => Handed::Beside {
                beside: h["beside"].as_str().unwrap_or_default().to_string(),
                live: entries(&h["live"]),
                closed: false,
            },
        })
    }

    fn complete_job(
        &mut self,
        job: &mut Value,
        state: &str,
        result: &Value,
        why: &str,
        existing: bool,
    ) -> bool {
        self.call(json!({
            "call": "Complete-ChatqJob",
            "state": state,
            "result": result,
            "why": why,
            "existing": existing,
            "every": truthy(get(Some(job), "every")),
        }));
        set_prop(job, "state", json!(state));
        self.snap(job);
        self.ans()["completed"] == true
    }

    fn set_job_state(&mut self, job: &mut Value, state: &str, why: &str, existing: bool) -> bool {
        self.call(
            json!({"call": "Set-ChatqJobState", "state": state, "why": why, "existing": existing}),
        );
        runpre::move_state(job, state, why, utc(NOW));
        self.snap(job);
        existing && self.ans()["moved"] == true
    }

    fn save_job(&mut self, job: &Value, existing: bool) -> bool {
        self.call(json!({"call": "Save-ChatqJob", "existing": existing}));
        self.snap(job);
        existing && self.ans()["saved"] == true
    }

    fn watch_log(&mut self, text: &str) {
        self.call(json!({"call": "Write-ChatqWatchLog", "text": text}));
    }

    fn save_state(&mut self, _w: &WatchState) {
        self.call(json!({"call": "Save-ChatqWatchState"}));
    }

    fn board(&mut self) {
        self.call(json!({"call": "Write-ChatqBoard"}));
    }

    fn write_run_state(&mut self, job: &Value, phase: Phase, run: &Run) {
        let host_pids: Vec<i32> = run.host_pids.iter().copied().filter(|h| *h != 0).collect();
        self.call(json!({
            "call": "Write-ChatRunState",
            "phase": phase.as_str(),
            "jobId": text(job, "id"),
            "hostPids": host_pids,
            "oldProcess": run.old_process,
            "away": run.away,
            "beside": run.beside,
        }));
        self.snap(job);
    }

    fn write_ended(&mut self, job: &Value, run: &Run) {
        self.call(json!({
            "call": "Write-ChatqRunEnded",
            "jobId": text(job, "id"),
            "state": text(job, "state"),
            "run": run_view(run),
        }));
        self.snap(job);
    }

    fn permit_ready(&mut self, job: &Value) -> Result<bool, String> {
        self.call(json!({"call": "Test-ChatqPermitReady", "jobId": text(job, "id")}));
        self.snap(job);
        if self.ans()["permitReady"] == "throws" {
            return Err("the permit settings cannot be read".into());
        }
        Ok(self.ans()["permitReady"] == true)
    }

    fn new_permit_run(&mut self, job: &mut Value) -> Result<PermitRun, String> {
        self.call(json!({"call": "New-ChatqPermitRun", "jobId": text(job, "id")}));
        if self.ans()["permitNewThrows"] == true {
            return Err("the permit folder cannot be made".into());
        }
        let r = self.ans()["permitRun"].clone();
        let run_id = r["runId"].as_str().unwrap().to_string();
        set_prop(job, "permitRunId", json!(run_id));
        self.snap(job);
        let dir = PathBuf::from(&self.paths.data)
            .join("permit")
            .join(text(job, "id"));
        Ok(PermitRun {
            job_id: text(job, "id"),
            run_id,
            mcp_path: dir.join("mcp.json"),
            settings_path: dir.join("settings.json"),
            dir,
            settings: json!({}),
            wait_minutes: r["waitMinutes"].as_i64().unwrap() as i32,
            timeout_ms: r["timeoutMs"].as_u64().unwrap(),
            bridge: Bridge {
                exe: String::new(),
                args: Vec::new(),
                env: Vec::new(),
            },
        })
    }

    fn new_run_launch(
        &mut self,
        job: &Value,
        prompt: &str,
        files: &[String],
        permit: Option<&PermitRun>,
        carry: &RunCarry,
    ) -> Result<Launch, String> {
        self.call(json!({
            "call": "New-ChatqRunLaunch",
            "jobId": text(job, "id"),
            "prompt": prompt,
            "files": files,
            "permit": permit.map(|p| p.run_id.clone()),
            "ultracode": carry.ultracode,
            "effort": carry.effort,
        }));
        self.snap(job);
        if self.ans()["launchThrows"] == true {
            return Err("the launch cannot be made".into());
        }
        let l = &self.ans()["launch"];
        Ok(Launch {
            out: if l["out"] == true {
                Some(json!({"kind": "failed", "reason": "no CLI"}))
            } else {
                None
            },
            stdin: l["stdin"].as_str().unwrap_or_default().as_bytes().to_vec(),
            ..Launch::default()
        })
    }
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|s| s.as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// The generator's `Get-NvRpRunView`.
fn run_view(r: &Run) -> Value {
    json!({
        "hostPids": r.host_pids,
        "oldProcess": r.old_process,
        "away": r.away,
        "beside": r.beside,
        "handoverId": r.handover_id,
        "tabClosed": r.tab_closed,
    })
}

fn plan_view(p: &Plan) -> Value {
    let k = &p.kept;
    json!({
        "id": p.id,
        "seq": p.seq,
        "title": p.title,
        "provider": match p.provider {
            Cli::Claude => "claude",
            Cli::Codex => "codex",
            Cli::Antigravity => "antigravity",
            Cli::CopilotCli => "copilotcli",
        },
        "lane": p.lane,
        "launch": {
            "out": p.launch.out.is_some(),
            "stdin": String::from_utf8_lossy(&p.launch.stdin),
        },
        "permit": p.permit.as_ref().map(|m| json!({
            "runId": m.run_id,
            "waitMinutes": m.wait_minutes,
            "timeoutMs": m.timeout_ms,
        })),
        "cancel": p.cancel.file_name().map(|f| f.to_string_lossy().to_string()),
        "started": {"keepOut": p.started.keep_out, "what": p.started.what},
        "kept": {
            "sendsContinue": k.sends_continue,
            "fresh": k.fresh,
            "act": {"action": k.act.action.as_str(), "beside": k.act.beside},
            "wasLive": k.was_live,
            "stale": k.stale,
            "run": run_view(&k.run),
            "runStart": stamp_utc(k.run_start),
            "runLen": k.run_len,
            "prompt": k.prompt,
            "carry": {
                "ultracode": k.carry.ultracode,
                "effort": k.carry.effort,
                "held": k.carry.ultracode_held,
                "heldBy": k.carry.held_by,
                "ruleIn": k.carry.rule_in,
            },
        },
    })
}

fn start(dir: &Path, fl: Flavour, input: &Value) -> Value {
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
    let id = text(&input, "jobId");
    let cancel = Path::new(&paths.queue).join(format!("{id}.cancel"));
    if input["staleCancel"] == true {
        fs::write(&cancel, "").unwrap();
    }
    let mut io = Scripted {
        paths,
        fl,
        input,
        calls: Vec::new(),
        finds: 0,
        job: Value::Null,
        action: String::new(),
    };
    let mut w = WatchState::default();
    let got = runpre::plan(&mut io, &mut w, &id);
    let (outcome, alerts, plan) = match &got {
        Pre::NoGo { alerts } => (
            "nogo",
            alerts
                .iter()
                .map(|a| json!({"event": a.event, "text": a.text, "priority": a.priority, "loud": a.loud}))
                .collect::<Vec<_>>(),
            Value::Null,
        ),
        Pre::Go(p) => ("go", Vec::new(), plan_view(p)),
        Pre::Caught(_) => ("threw", Vec::new(), Value::Null),
    };
    // the job a throw left half-changed is nobody's: nothing reads it
    let job = match &got {
        Pre::Go(p) => p.job.clone(),
        Pre::Caught(_) => Value::Null,
        Pre::NoGo { .. } => io.job.clone(),
    };
    let answer = json!({
        "outcome": outcome,
        "calls": io.calls,
        "alerts": alerts,
        "job": job,
        "current": w.current,
        "cancelFileGone": !cancel.exists(),
        "plan": plan,
    });
    hide(&answer, &data)
}

#[test]
fn every_start_as_powershell_makes_it() {
    let cases = load("run-start");
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/run_start_vectors");
    let mut report = Report::new("run-start.json");
    for (i, case) in cases.iter().enumerate() {
        for fl in case.flavours() {
            let got = start(
                &root.join(format!("{i:03}-{}", common::edition(fl))),
                fl,
                &case.input,
            );
            report.check(case, fl, &got);
        }
    }
    report.finish();
}

/// A chat a live Copilot CLI holds is not run, and no try is counted.
#[test]
fn a_copilot_job_whose_chat_the_cli_holds_waits_with_no_try_counted() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-data/run_start_held");
    let mut input = load("run-start")[0].input.clone();
    input["job"]["provider"] = "copilotcli".into();
    input["ans"]["copilotHeld"] = true.into();
    let got = start(&root, Flavour::Desktop, &input);
    assert_eq!(got["outcome"], "nogo", "{got}");
    assert_eq!(got["job"]["state"], "queued");
    assert_eq!(got["job"]["deferWhy"], "copilotcli-held");
    assert_eq!(got["job"]["attempts"], 0);
}
