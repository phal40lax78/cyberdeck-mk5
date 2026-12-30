//! [PreIo] for chatqd: the pre-run's leaves
//! over [RunLive] and the core functions, and its job writes
//! ([jobs::update_job], [jobs::finish_job]).

use super::handover::RunHandover;
use super::world::RunWorld;
use crate::watch::looping::complete;
use crate::watch::probe::{self, parent_env};
use crate::{copilotbox, hooklivecli, livecli};
use chatq_core::argline::arg_line_for;
use chatq_core::attach;
use chatq_core::attachsync;
use chatq_core::board::read_prompt;
use chatq_core::checkpoint;
use chatq_core::fsx;
use chatq_core::handover::Handed;
use chatq_core::hooklive::{self, At, Tool};
use chatq_core::jobs::{self, Updated};
use chatq_core::jobstore::new_guid;
use chatq_core::json::{get, to_ps_string};
use chatq_core::launch;
use chatq_core::live::procs;
use chatq_core::live::registry::registry_dir;
use chatq_core::live::signals::noise;
use chatq_core::live::stop::{Judged, StopAsk};
use chatq_core::live::tail::Chunk;
use chatq_core::live::types::{Entry, Proc};
use chatq_core::livesend::{self, Way};
use chatq_core::log::add_log_line;
use chatq_core::paths::{self, Paths, join};
use chatq_core::permitrun::{self, BridgeEnv, PermitIo, PermitRun};
use chatq_core::prelive::LiveAction;
use chatq_core::run::Launch;
use chatq_core::runcarry::{self, CarryCx, RunCarry};
use chatq_core::runlaunch::{self, ExeFound, LaunchIo, PermitArgs};
use chatq_core::runpre::{
    AgyHub, ContinuePrompt, PreIo, Presence, agy_hub, agy_lock_path, agy_server, agy_store,
    app_data_dir, copilot_dir, copilot_holder, copilot_pid, move_state,
};
use chatq_core::runstate::{self, Phase, Run, Stamp};
use chatq_core::state::WatchState;
use chatq_core::time::{Flavour, Instant, Zone};
use chatq_core::transcript::Last;
use chatq_core::worktree::{self, Init, SysGit};
use chrono::Utc;
use serde_json::{Value, json};
use std::path::Path;

fn text(job: &Value, name: &str) -> String {
    to_ps_string(get(Some(job), name))
}

impl RunWorld<'_> {
    /// A line of jobs.log.
    pub(super) fn jobs_log(&self, line: &str) {
        let _ = add_log_line(&self.ctx.p.log_dir(), "jobs.log", line, Utc::now());
    }

    /// `#<seq> <state>[ - <why>] · <title>`: the line of a state move.
    pub(super) fn move_line(job: &Value, state: &str, why: &str) -> String {
        let why = if why.is_empty() {
            String::new()
        } else {
            format!(" - {why}")
        };
        format!(
            "#{} {state}{why} \u{00B7} {}",
            text(job, "seq"),
            text(job, "title")
        )
    }

    /// `job` written over the file that holds it, which a job removed
    /// meanwhile is not made again.
    pub(super) fn save_existing(&mut self, job: &Value) -> bool {
        let id = text(job, "id");
        let ctx = self.ctx;
        let whole = job.clone();
        match jobs::update_job(&ctx.p, &id, ctx.fl, |f| {
            *f = whole;
            true
        }) {
            Ok(Updated::Saved(_)) => true,
            Ok(Updated::Gone | Updated::Declined(_)) => false,
            Ok(Updated::Twin(n)) => {
                self.h
                    .dlog(&format!("{id} is in {n} job files - not written"));
                false
            }
            Err(e) => {
                self.h.dlog(&format!("{id} could not be written: {e}"));
                false
            }
        }
    }

    /// The idle processes of the job's chat stopped, over `live`, with no
    /// grace and no window of its own.
    fn stop_with(&self, job: &Value, live: &[Entry], judge_only: bool) -> Result<Judged, String> {
        let sid = text(job, "sessionId");
        let transcript = Some(text(job, "path")).filter(|p| !p.is_empty());
        let registry = registry_dir(&text(job, "home"), &self.live.user_home);
        self.live.stop_idle(
            live,
            &StopAsk {
                sid: &sid,
                transcript: transcript.as_deref().map(Path::new),
                registry_dir: &registry,
                judge_only,
                grace_seconds: 0,
                host_pid: 0,
                started_before: None,
            },
            &mut || {},
        )
    }

    /// Whether the job's prompt can go into its open chat, which stands `at`.
    fn goes_in(&mut self, job: &Value, tool: Tool, at: Option<At>) -> bool {
        let prompt = if hooklive::continues(job) {
            // made as the run starts
            Some("continue".into())
        } else {
            PreIo::read_prompt(self, job)
        };
        prompt.is_some_and(|p| {
            hooklive::takes(job, tool, &p, at)
                && (tool != Tool::Copilot || at == Some(At::Work) || copilotbox::typable(&p))
        })
    }

    /// The run's `ended` state with away judged again now (the start's
    /// judgement standing where it cannot be made) and the handover's id only
    /// where a window closed the chat's tab (`tab_closed`), as the run's own
    /// record is left as it started.
    pub(super) fn write_ended_state(&mut self, job: &Value, run: &Run) {
        let mut end = run.clone();
        let cfg = self.live.config();
        end.away = runstate::away_at_end(run.away, self.live.user_away(&cfg));
        if !run.tab_closed {
            end.handover_id = None;
        }
        // the job as the file holds it now
        self.write_state(&ended_job(job), Phase::Ended, &end);
    }

    /// The run state written over the job and the run.
    pub(super) fn write_state(&mut self, job: &Value, phase: Phase, run: &Run) {
        let ctx = self.ctx;
        let at = Stamp {
            id: new_guid(),
            runner_pid: std::process::id(),
            now: Utc::now(),
            zone: Zone::Local,
            job_path: self.job_path(&text(job, "id")),
        };
        runstate::write(&ctx.p, ctx.fl, job, phase, run, &at);
    }
}

/// The job an `ended` run state is written over: a run that was thrown from
/// leaves its job `running` for the watch loop to fail, and its `ended`
/// run-state says failed already.
pub(super) fn ended_job(job: &Value) -> Value {
    let mut j = job.clone();
    if text(&j, "state") == "running" {
        j["state"] = Value::String("failed".into());
    }
    j
}

/// The agy presence check's open: the presence lock opened for read and write
/// with no sharing and let go at once. Antigravity keeps it open without
/// sharing while it has the chat, so a sharing violation (32) is held; no file
/// or folder is free; any other refusal is `Err` with its words, for the
/// caller to log and run as free. The open can keep an agy that starts in that
/// instant from the file for a moment. Off Windows a file is held where
/// another process has it open.
/// Deferred: DEFERRED.md "The Antigravity hold: one look before launch, and any holder"
pub(crate) fn presence_of(lock: &str) -> Result<Presence, String> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(lock)
        {
            Ok(_) => Ok(Presence::Free),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Presence::Free),
            Err(e) if e.raw_os_error() == Some(32) => Ok(Presence::Held),
            Err(e) => Err(e.to_string()),
        }
    }
    #[cfg(not(windows))]
    Ok(if fsx::holders(Path::new(lock)).is_empty() {
        Presence::Free
    } else {
        Presence::Held
    })
}

impl PreIo for RunWorld<'_> {
    fn paths(&self) -> &Paths {
        &self.ctx.p
    }

    fn flavour(&self) -> Flavour {
        self.ctx.fl
    }

    fn zone(&self) -> Zone {
        Zone::Local
    }

    fn now(&mut self) -> Instant {
        Utc::now()
    }

    fn runner_pid(&mut self) -> u32 {
        std::process::id()
    }

    fn handover_off(&self) -> bool {
        self.live.seams.handover_off
    }

    fn find_job(&mut self, id: &str) -> Option<Value> {
        self.id = id.to_string();
        self.h.job(id)
    }

    fn new_chat_path(&mut self, job: &mut Value) {
        self.live.new_chat_path(job);
    }

    fn held_title(&mut self, job: &mut Value) {
        self.live.held_title(job);
    }

    fn last_turn(&mut self, path: &str) -> Result<Option<Last>, String> {
        self.live.last_turn(Path::new(path))
    }

    fn read_chunk(&mut self, path: &str, size: u64) -> Option<Chunk> {
        self.live.read_chunk(Path::new(path), size)
    }

    fn reset_lost_worktree(&mut self, job: &mut Value) -> Result<bool, String> {
        let ctx = self.ctx;
        let home = self.claude_home();
        let took = worktree::reset_lost(&mut SysGit, &ctx.p, ctx.fl, job, &home);
        if took {
            self.save_existing(job);
        }
        Ok(took)
    }

    fn initialize_worktree(&mut self, job: &mut Value) -> Result<Init, String> {
        let ctx = self.ctx;
        let home = self.claude_home();
        let init = worktree::init(&mut SysGit, &ctx.p, ctx.fl, job, Utc::now(), &home)?;
        if init.saved {
            self.save_existing(job);
            for line in init.line.iter().chain(&init.notes) {
                self.jobs_log(line);
            }
        }
        Ok(init)
    }

    fn show_hold(&mut self, sid: &str, now: Instant) -> Option<Instant> {
        self.live.show_hold(sid, now)
    }

    fn live_sessions(&mut self, home: &str) -> Result<Vec<Entry>, String> {
        self.live.live_sessions(home)
    }

    fn auto_terminal(&mut self, job: &Value, live: &[Entry]) -> bool {
        self.live.auto_terminal(job, live)
    }

    fn auto_hold(&mut self, job: &Value, live: &[Entry], now: Instant) -> Option<Instant> {
        self.live.auto_hold(job, live, now)
    }

    fn live_action(&mut self, job: &Value, live: &[Entry], now: Instant) -> LiveAction {
        self.live.live_action(job, live, now)
    }

    fn agy_home(&mut self) -> String {
        // agy itself ignores GEMINI_CLI_HOME; chatq's reads follow it
        let gemini = probe::gemini_home(
            std::env::var("GEMINI_CLI_HOME").ok(),
            &self.live.user_home.to_string_lossy(),
        );
        join(&gemini.to_string_lossy(), "antigravity-cli")
    }

    fn agy_presence(&mut self, lock: &str) -> Presence {
        let p = presence_of(lock);
        if let Err(why) = &p {
            self.h.wlog(&format!("presence lock {lock} : {why}"));
        }
        p.unwrap_or(Presence::Unsure)
    }

    fn agy_hub(&mut self, home: &str) -> Option<AgyHub> {
        live_hub(home)
    }

    fn copilot_home(&mut self) -> String {
        probe::copilot_home(
            std::env::var("COPILOT_HOME").ok(),
            &self.live.user_home.to_string_lossy(),
        )
        .to_string_lossy()
        .into_owned()
    }

    fn copilot_held(&mut self, dir: &str) -> bool {
        // a process table that cannot be read holds nothing: the CLI itself
        // still refuses a chat in use
        procs::snapshot().is_some_and(|all| copilot_holder(dir, &all))
    }

    fn judge_idle(&mut self, job: &Value, live: &[Entry]) -> Result<Judged, String> {
        self.stop_with(job, live, true)
    }

    fn stop_idle(&mut self, job: &Value, live: &[Entry]) -> Result<Judged, String> {
        self.stop_with(job, live, false)
    }

    fn read_prompt(&mut self, job: &Value) -> Option<String> {
        read_prompt(&self.ctx.p.queue, job).ok().flatten()
    }

    fn continue_prompt(&mut self, job: &Value) -> ContinuePrompt {
        checkpoint::continue_prompt(job, self.ctx.fl, Zone::Local, Utc::now())
    }

    fn sync_attachments(&mut self, job: &Value) -> Vec<String> {
        let p = paths::join(&self.ctx.p.queue, &text(job, "promptFile"));
        attachsync::sync(&self.ctx.p, &text(job, "id"), Path::new(&p))
    }

    fn attachments(&mut self, job: &Value) -> Vec<String> {
        let id = text(job, "id");
        let dir = self.ctx.p.queue_dir().join(&id);
        attach::list_for(&self.ctx.p, &id)
            .into_iter()
            .map(|a| dir.join(a.name).to_string_lossy().into_owned())
            .collect()
    }

    fn run_carry(&mut self, job: &Value) -> RunCarry {
        let effort = std::env::var("CLAUDE_CODE_EFFORT_LEVEL").is_ok_and(|v| !v.is_empty());
        runcarry::carry(
            job,
            &CarryCx {
                user_home: &self.live.user_home,
                fl: self.ctx.fl,
                effort_env_set: effort,
            },
        )
    }

    fn config(&mut self) -> Value {
        self.live.config()
    }

    fn user_away(&mut self, cfg: &Value) -> Result<bool, String> {
        self.live.user_away(cfg)
    }

    fn handover(&mut self, job: &Value, live: &[Entry], run: &mut Run) -> Result<Handed, String> {
        let path = self.job_path(&text(job, "id"));
        RunHandover::new(&self.live, &path).run(job, live, run)
    }

    fn complete_job(
        &mut self,
        job: &mut Value,
        state: &str,
        result: &Value,
        why: &str,
        _existing: bool,
    ) -> bool {
        let id = text(job, "id");
        let seq = self.seq.clone();
        let done = json!({"state": state, "why": why, "result": result});
        match complete(&mut *self.h, &id, &seq, &done) {
            Some(j) => {
                *job = j;
                true
            }
            None => false,
        }
    }

    fn set_job_state(&mut self, job: &mut Value, state: &str, why: &str, _existing: bool) -> bool {
        let id = text(job, "id");
        let ctx = self.ctx;
        let now = Utc::now();
        let mut moved = job.clone();
        move_state(&mut moved, state, why, now);
        // the move saves the object it was given, with what the
        // caller set on it before (a deferral's deferUntil), not the file's
        let edit = |f: &mut Value| {
            *f = moved;
            true
        };
        let saved = match jobs::update_job(&ctx.p, &id, ctx.fl, edit) {
            Ok(Updated::Saved(j)) => {
                *job = j;
                true
            }
            Ok(Updated::Gone | Updated::Declined(_)) => false,
            Ok(Updated::Twin(n)) => {
                self.h
                    .dlog(&format!("{id} is in {n} job files - not written"));
                false
            }
            Err(e) => {
                self.h.dlog(&format!("{id} could not be written: {e}"));
                false
            }
        };
        if saved {
            let line = Self::move_line(job, state, why);
            self.jobs_log(&line);
        }
        saved
    }

    fn save_job(&mut self, job: &Value, _existing: bool) -> bool {
        self.save_existing(job)
    }

    fn watch_log(&mut self, text: &str) {
        self.h.wlog(text);
    }

    fn save_state(&mut self, w: &WatchState) {
        self.h.save_state(w);
    }

    fn board(&mut self) {
        self.h.board();
    }

    fn write_run_state(&mut self, job: &Value, phase: Phase, run: &Run) {
        self.write_state(job, phase, run);
    }

    fn write_ended(&mut self, job: &Value, run: &Run) {
        self.write_ended_state(job, run);
    }

    fn permit_ready(&mut self, job: &Value) -> Result<bool, String> {
        let cfg = self.live.config();
        let provider = text(job, "provider");
        let ctx = self.ctx;
        permitrun::ready(
            &cfg,
            job,
            Utc::now(),
            ctx.fl,
            || Ok(self.exe_for(&provider)),
        )
        .map(|r| r.ok)
    }

    fn new_permit_run(&mut self, job: &mut Value) -> Result<PermitRun, String> {
        let ctx = self.ctx;
        let cfg = self.live.config();
        let whole = job.clone();
        // the hooks' decision (native/SPEC.md 5.5.4), made at each run's start
        // for this run: the bridge's launch is chatqd's own binary or
        // PowerShell, and not asked at all when a permitExe seam names the exe
        // (a preflight there would write verified.json)
        let native = if ctx.seams.permit_exe.is_some() {
            None
        } else {
            launch::hooks_exe(&ctx.p, crate::VERSION, Utc::now())
        };
        let mut io = PermitAdapter {
            w: self,
            job: whole.clone(),
        };
        let run = permitrun::new_run(
            &mut io,
            &ctx.p,
            ctx.fl,
            &cfg,
            &whole,
            // the harness's permitWait and permitExe
            ctx.seams.permit_wait.unwrap_or(0),
            ctx.seams.permit_exe.as_deref(),
            native.as_deref(),
            &BridgeEnv::process(),
        );
        // runId and permitWaiting, as the adapter saved them
        *job = io.job;
        run
    }

    fn new_run_launch(
        &mut self,
        job: &Value,
        prompt: &str,
        files: &[String],
        permit: Option<&PermitRun>,
        carry: &RunCarry,
    ) -> Result<Launch, String> {
        let ctx = self.ctx;
        let parent = parent_env();
        let args = permit.map(|p| PermitArgs {
            mcp_path: p.mcp_path.to_string_lossy().into_owned(),
            settings_path: p.settings_path.to_string_lossy().into_owned(),
            timeout_ms: p.timeout_ms,
        });
        let mut io = LaunchAdapter { w: self, permit };
        runlaunch::launch(
            &mut io,
            &runlaunch::Ctx {
                paths: &ctx.p,
                fl: ctx.fl,
                parent: &parent,
            },
            job,
            prompt,
            files,
            args.as_ref(),
            &carry.into(),
        )
    }

    fn live_into(&mut self, job: &Value, act: &LiveAction) -> Option<i32> {
        let e = livesend::holder(&act.live)?;
        if !livesend::takes(job, &PreIo::read_prompt(self, job)?) {
            return None;
        }
        let dir = self.live.sessions_dir(&text(job, "home"));
        livecli::name_of(&dir, e.pid, &text(job, "sessionId"))
            .ok()
            .map(|_| e.pid)
    }

    fn agy_terminal(&mut self, job: &Value) -> Option<u32> {
        let path = text(job, "path");
        let store = agy_store(&path).filter(|s| app_data_dir(s).is_none())?;
        let tool = Tool::Antigravity;
        let at = hooklive::at(tool, Path::new(&path), Utc::now());
        if !hooklive::tools_on(&self.live.config()).contains(&tool) || !self.goes_in(job, tool, at)
        {
            return None;
        }
        let list = procs::snapshot()?;
        agy_server(&store, &fsx::holders, &running_in(&list)).map(|(h, _)| h.port)
    }

    // Deferred: DEFERRED.md "An idle Codex or Copilot CLI chat"
    fn hook_live(&mut self, job: &Value, tool: Tool) -> bool {
        let path = text(job, "path");
        let chat = Path::new(&path);
        if !hooklive::tools_on(&self.live.config()).contains(&tool)
            // the other two are known to be open
            || (tool == Tool::Codex && !hooklivecli::codex_open(chat))
        {
            return false;
        }
        let at = hooklive::at(tool, chat, Utc::now());
        if !self.goes_in(job, tool, at) {
            return false;
        }
        if at == Some(At::Work) || tool != Tool::Copilot {
            return at == Some(At::Work);
        }
        // at rest no hook of it runs: its input box takes the prompt
        let dir = copilot_dir(job, &PreIo::copilot_home(self));
        procs::snapshot()
            .and_then(|all| copilot_pid(&dir, &all))
            .is_some_and(copilotbox::ready)
    }

    /// The CLI's own launch, for its prompt, environment and refusals, with
    /// chatqd put in its place.
    fn live_launch(
        &mut self,
        job: &Value,
        prompt: &str,
        files: &[String],
        way: Way,
    ) -> Result<Launch, String> {
        let mut l = self.new_run_launch(job, prompt, files, None, &RunCarry::default())?;
        if l.out.is_some() {
            return Ok(l);
        }
        let ctx = self.ctx;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe = exe.to_string_lossy().into_owned();
        let sid = text(job, "sessionId");
        // the prompt with its files named under it, whatever the CLI's own
        // launch does with them
        if !matches!(way, Way::Claude(_)) {
            let files: Vec<&str> = files.iter().map(String::as_str).collect();
            l.stdin = format!("{prompt}{}", runlaunch::footer(&files)).into_bytes();
        }
        // removed with the run, a killed one's too
        l.own_set = match way {
            Way::Claude(pid) => {
                // the same text whatever the job, so one file does for all
                let settings = ctx.p.native_file("live-relay.json");
                fsx::save_text(&settings, &livesend::relay_settings(&exe))
                    .map_err(|e| e.to_string())?;
                let msg = ctx.p.run_settings_file(&text(job, "id"));
                l.args = livecli::args(
                    &self.live.sessions_dir(&text(job, "home")),
                    &sid,
                    pid,
                    &text(job, "path"),
                    &settings,
                    &l.exe,
                );
                l.set_env.push((
                    livecli::MSG_ENV.into(),
                    Some(msg.to_string_lossy().into_owned()),
                ));
                Some(msg)
            }
            Way::Server(port) => {
                let store = agy_store(&text(job, "path")).ok_or("the chat has no folder")?;
                let port = port.to_string();
                l.args = ["hub-run", "--root", &ctx.p.root, "--home", &store.home]
                    .into_iter()
                    .chain(["--port", &port, "--id", &store.id])
                    .map(String::from)
                    .collect();
                None
            }
            Way::Hook(tool) => {
                let offer = ctx.p.live_offer(tool.word(), &sid);
                let path = text(job, "path");
                let open = match tool {
                    Tool::Antigravity => {
                        let home = PreIo::agy_home(self);
                        agy_lock_path(job, &home)
                    }
                    Tool::Codex => path.clone(),
                    Tool::Copilot => {
                        let home = PreIo::copilot_home(self);
                        copilot_dir(job, &home)
                    }
                };
                l.args = hooklivecli::args(tool, &offer, &sid, &path, &open);
                Some(offer)
            }
        };
        l.arg_line =
            arg_line_for(&l.args, &exe, ctx.fl).map_err(|no| String::from_utf16_lossy(&no))?;
        l.cmd_line = format!("\"{exe}\" {}", l.arg_line);
        l.exe = exe;
        Ok(l)
    }
}

/// [PermitIo] for the run: the run id kept on the job, and saved.
struct PermitAdapter<'x, 'a> {
    w: &'x mut RunWorld<'a>,
    job: Value,
}

impl PermitIo for PermitAdapter<'_, '_> {
    fn random_name(&mut self, len: usize) -> String {
        const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
        (0..len)
            .map(|_| char::from(LETTERS[(noise() % 32) as usize]))
            .collect()
    }

    fn save_run_id(&mut self, run_id: &str) -> Result<(), String> {
        jobs::set_prop(&mut self.job, "runId", json!(run_id));
        jobs::set_prop(&mut self.job, "permitWaiting", Value::Null);
        if self.w.save_existing(&self.job) {
            Ok(())
        } else {
            Err("the job could not be saved".into())
        }
    }

    fn watch_log(&mut self, text: &str) {
        self.w.h.wlog(text);
    }
}

/// A process's start: it runs when the snapshot lists it, as `Get-Process
/// -Id` does.
fn running_in(list: &[Proc]) -> impl Fn(u32) -> Option<u64> {
    |pid| {
        list.iter()
            .any(|p| p.pid == pid)
            .then(|| procs::start_of(pid))
            .flatten()
    }
}

/// The agy hub over the machine's processes.
fn live_hub(home: &str) -> Option<AgyHub> {
    agy_hub(home, &running_in(&procs::snapshot()?))
}

/// Whether the Codex sidebar has the thread: the thread's rollout is
/// held open for writing and an extension's app-server runs (the seam
/// `codexSidebarProcs`, true or false, stands in for the second).
/// Windows only.
/// Deferred: DEFERRED.md "Codex sidebar delivery is Windows-only"
fn live_codex_sidebar(rollout: &str, procs_seam: Option<bool>) -> bool {
    cfg!(windows)
        && !rollout.is_empty()
        && fsx::write_held(Path::new(rollout))
        && procs_seam
            .unwrap_or_else(|| procs::snapshot().is_some_and(|l| procs::codex_sidebar_of(&l)))
}

/// The permit's settings.json saved whole from the rules in memory, with
/// Ultracode on: never read back, so a file lost or spoilt since costs no
/// deny rule.
fn save_ultracode(p: &PermitRun) -> Result<(), String> {
    fsx::save_text(&p.settings_path, &p.settings_with_ultracode()).map_err(|e| e.to_string())
}

/// [LaunchIo] for the run: the CLI chatqd finds, jobs.log and the run's own
/// files.
struct LaunchAdapter<'x, 'a> {
    w: &'x mut RunWorld<'a>,
    permit: Option<&'x PermitRun>,
}

impl LaunchIo for LaunchAdapter<'_, '_> {
    fn agy_hub(&mut self, home: &str) -> Option<AgyHub> {
        live_hub(home)
    }

    fn own_exe(&mut self) -> String {
        std::env::current_exe()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn codex_sidebar(&mut self, rollout: &str) -> bool {
        live_codex_sidebar(rollout, self.w.ctx.seams.codex_sidebar_procs)
    }

    fn exe(&mut self, provider: &str) -> Result<ExeFound, String> {
        Ok(self.w.exe_for(provider))
    }

    fn fresh_chat(&mut self, job: &Value) -> bool {
        runcarry::fresh_chat(job)
    }

    fn jobs_log(&mut self, text: &str) {
        self.w.jobs_log(text);
    }

    fn save_own_set(&mut self, path: &Path, text: &str) -> Result<(), String> {
        fsx::save_text(path, text).map_err(|e| e.to_string())
    }

    fn remove_own_set(&mut self, path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    fn permit_ultracode(&mut self) -> Result<(), String> {
        let Some(p) = self.permit else {
            return Ok(());
        };
        save_ultracode(p)
    }

    fn close_permit(&mut self) {
        if let Some(p) = self.permit {
            self.w.close_permit_files(&p.run_id, &p.dir);
        }
    }

    fn now(&mut self) -> Instant {
        Utc::now()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    /// The presence check's three answers over a real lock: no file is free, a
    /// file nobody holds is free, one a session holds open with no sharing is
    /// held, and free again once it lets go.
    #[test]
    fn a_presence_lock_is_free_unless_a_session_holds_it_open() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join("chatqd-presence");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let lock = dir.join("c1.lock");
        let name = lock.to_string_lossy().into_owned();
        assert_eq!(presence_of(&name), Ok(Presence::Free));
        assert_eq!(
            presence_of(&dir.join("no-such-folder").join("c2.lock").to_string_lossy()),
            Ok(Presence::Free)
        );
        std::fs::write(&lock, "").unwrap();
        assert_eq!(presence_of(&name), Ok(Presence::Free));
        let session = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(&lock)
            .unwrap();
        assert_eq!(presence_of(&name), Ok(Presence::Held));
        drop(session);
        assert_eq!(presence_of(&name), Ok(Presence::Free));
    }

    /// A refusal that is no sharing violation is "cannot tell": a folder
    /// cannot be opened for writing.
    #[test]
    fn a_lock_refused_for_another_reason_is_neither_free_nor_held() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join("chatqd-presence-folder");
        std::fs::create_dir_all(&d).expect("scratch");
        let got = presence_of(&d.to_string_lossy());
        let _ = std::fs::remove_dir(&d);
        assert!(got.is_err(), "{got:?}");
    }

    /// [save_ultracode] over a permit settings file deleted or spoilt since
    /// its making: the four deny rules and Ultracode all the same.
    #[test]
    fn a_lost_or_spoilt_permit_settings_file_is_saved_whole_again() {
        let d = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data")
            .join("chatqd-permit-settings");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let deny = json!(["AskUserQuestion", "Edit(x)", "Write(x)", "NotebookEdit(x)"]);
        let p = PermitRun {
            job_id: "j1".into(),
            run_id: "r1".into(),
            dir: d.clone(),
            mcp_path: d.join("mcp.json"),
            settings_path: d.join("settings.json"),
            settings: json!({"permissions": {"deny": deny}}),
            wait_minutes: 1,
            timeout_ms: 240_000,
            bridge: permitrun::Bridge {
                exe: String::new(),
                args: Vec::new(),
                env: Vec::new(),
            },
        };
        for spoilt in [None, Some(r#"{"permissions":{"deny":["#)] {
            match spoilt {
                None => {
                    let _ = std::fs::remove_file(&p.settings_path);
                }
                Some(text) => std::fs::write(&p.settings_path, text).unwrap(),
            }
            save_ultracode(&p).unwrap();
            let text = std::fs::read_to_string(&p.settings_path).unwrap();
            let got: serde_json::Value =
                serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
            assert_eq!(got["permissions"]["deny"], deny, "{text}");
            assert_eq!(got["ultracode"], true, "{text}");
        }
    }
}
