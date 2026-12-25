//! `chatqd vector <name> …`: the contract checks no static file can hold
//! (SPEC 6.1), which tests/vectors/live.ps1 runs against a real build. Each
//! prints its answer on stdout. Anything else is a person typing: USAGE.

use crate::cli::run::Events;
use crate::watch::probe::parent_env;
use crate::watch::run::{SpawnAt, spawn_live};
use chatq_core::paths::Paths;
use chatq_core::run::Launch;
use chatq_core::runcarry;
use chatq_core::runlaunch::{self, Carry, Ctx, ExeFound, LaunchIo};
use chatq_core::time::{Flavour, Instant};
use chatq_core::{secret, time};
use chrono::Utc;
use serde_json::Value;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

/// `dpapi <hex>`, as [Unprotect-ChatqSecret](src/alerts.ps1) opens
/// `{value: <hex>, protected: true}`; `local-stamps --ps <exe> <stamp>…`, as
/// [ConvertTo-ChatqDate](src/queue.ps1) reads each stamp and
/// `(Get-Date).ToString('o')` renders the instant on this PC;
/// `run-cmdline <job.json>`, a run's launch and spawn.
pub fn run(args: &[String]) -> ExitCode {
    match args {
        [name, hex] if name == "dpapi" => dpapi(hex),
        [name, flag, ps, stamps @ ..] if name == "local-stamps" && flag == "--ps" => {
            local_stamps(ps, stamps)
        }
        [name, file] if name == "run-cmdline" => run_cmdline(file),
        _ => ExitCode::from(crate::USAGE),
    }
}

/// Exit 0 with the text as UTF-8 on stdout and nothing after it, '' being
/// no bytes; exit 1 and nothing where PowerShell gives $null.
fn dpapi(hex: &str) -> ExitCode {
    let sealed = serde_json::json!({ "value": hex, "protected": true });
    match secret::unprotect(Some(&sealed)) {
        Some(text) => emit(text.as_bytes()),
        None => ExitCode::FAILURE,
    }
}

/// One line per stamp, LF-ended: the instant ConvertTo-ChatqDate makes of it
/// as JSON hands it over, under the PowerShell `--ps` names (whose ConvertFrom-Json
/// decides a stamp with no zone), in this PC's zone; an empty line where it
/// gives $null. Exit 0.
fn local_stamps(ps: &str, stamps: &[String]) -> ExitCode {
    let flavour = time::Flavour::from_exe(ps);
    let mut out = String::new();
    for s in stamps {
        if let Some(t) = time::parse_stamp(s, flavour) {
            out.push_str(&time::stamp_local(t));
        }
        out.push('\n');
    }
    emit(out.as_bytes())
}

/// A run's launch and its spawn, as `chatqd watch` does them, for one job:
/// the line the CLI gets as its `GetCommandLineW`
/// is what tests/vectors/live.ps1 compares with the one
/// [Invoke-ChatqJobProcess](src/watcher.ps1) gives the same job. The file
/// is `{root, ps, job, prompt, files, effort}`: the tool root whose `data/`
/// holds the run's files, the PowerShell's exe (as `local-stamps --ps`
/// reads it), the job as its file holds it, the prompt, the attachments'
/// full names, and the carry's effort level or null. The CLI is the one
/// `CHATQ_CLAUDE`, `CHATQ_CODEX` or `CHATQ_ANTIGRAVITY` names, and its
/// version is not asked.
/// Exit 0 when the CLI ended with 0; 1 and a line on stderr for a refused
/// launch, a CLI that did not start or one that ended otherwise.
fn run_cmdline(file: &str) -> ExitCode {
    match cmdline(Path::new(file)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("chatqd vector run-cmdline: {why}");
            ExitCode::FAILURE
        }
    }
}

/// [LaunchIo] over what the vector holds: the CLI the environment names, and
/// nothing a plain run does not ask of the world.
struct VectorLaunch {
    exe: String,
}

impl LaunchIo for VectorLaunch {
    fn agy_hub(&mut self, _: &str) -> Option<chatq_core::runpre::AgyHub> {
        None
    }

    fn hub_bridge(&mut self) -> (String, String) {
        (String::new(), String::new())
    }

    fn codex_sidebar(&mut self, _: &str) -> bool {
        false
    }

    fn codex_bridge(&mut self) -> (String, String) {
        (String::new(), String::new())
    }

    fn exe(&mut self, _: &str) -> Result<ExeFound, String> {
        Ok(ExeFound {
            exe: Some(self.exe.clone()),
            version: None,
        })
    }

    fn fresh_chat(&mut self, job: &Value) -> bool {
        runcarry::fresh_chat(job)
    }

    fn jobs_log(&mut self, text: &str) {
        eprintln!("jobs.log: {text}");
    }

    fn save_own_set(&mut self, _: &Path, _: &str) -> Result<(), String> {
        Err("this vector holds no Ultracode run".into())
    }

    fn remove_own_set(&mut self, _: &Path) {}

    fn permit_ultracode(&mut self) -> Result<(), String> {
        Err("this vector holds no permit run".into())
    }

    fn close_permit(&mut self) {}

    fn now(&mut self) -> Instant {
        Utc::now()
    }
}

/// What [launch_of] makes of the job file.
struct Made {
    paths: Paths,
    fl: Flavour,
    id: String,
    launch: Launch,
}

/// The job file's launch, for the CLI at `exe`; Err for a file that is not
/// one, or a launch that refused.
fn launch_of(fixture: &Value, exe: String) -> Result<Made, String> {
    let text_of = |k: &str| fixture.get(k).and_then(Value::as_str).map(str::to_string);
    let root = text_of("root").ok_or("no root")?;
    let fl = Flavour::from_exe(&text_of("ps").ok_or("no ps")?);
    let job = fixture.get("job").ok_or("no job")?;
    let prompt = text_of("prompt").ok_or("no prompt")?;
    let files: Vec<String> = fixture
        .get("files")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let carry = Carry {
        ultracode: false,
        effort: text_of("effort"),
    };
    let id = job
        .get("id")
        .and_then(Value::as_str)
        .ok_or("the job has no id")?
        .to_string();

    let paths = Paths::new(&root);
    let parent = parent_env();
    let cx = Ctx {
        paths: &paths,
        fl,
        parent: &parent,
    };
    let launch = runlaunch::launch(
        &mut VectorLaunch { exe },
        &cx,
        job,
        &prompt,
        &files,
        None,
        &carry,
    )?;
    if let Some(out) = &launch.out {
        return Err(format!("the launch refused: {out}"));
    }
    Ok(Made {
        paths,
        fl,
        id,
        launch,
    })
}

fn cmdline(file: &Path) -> Result<(), String> {
    let text = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let fixture: Value = serde_json::from_slice(&text).map_err(|e| format!("not JSON: {e}"))?;
    let provider = fixture
        .pointer("/job/provider")
        .and_then(Value::as_str)
        .ok_or("the job has no provider")?;
    let var = format!("CHATQ_{}", provider.to_uppercase());
    let exe = std::env::var(&var).map_err(|_| format!("{var} is not set"))?;
    let Made {
        paths,
        fl,
        id,
        launch,
    } = launch_of(&fixture, exe)?;
    let stdin = paths.native_file(&format!("run-{id}.stdin"));
    let spool = paths.native_file(&format!("run-{id}.err"));
    for dir in [&paths.logs, &paths.native] {
        std::fs::create_dir_all(dir).map_err(|e| format!("{dir}: {e}"))?;
    }
    std::fs::write(&stdin, &launch.stdin).map_err(|e| format!("{}: {e}", stdin.display()))?;
    let events = Events::new();
    let mut proc = spawn_live(&SpawnAt {
        launch: &launch,
        events: &events,
        stdin: &stdin,
        spool: &spool,
        fl,
    })
    .map_err(|e| format!("did not start: {e}"))?;
    let waited = proc.wait();
    let _ = std::fs::remove_file(&spool);
    if waited.exit_code == 0 {
        Ok(())
    } else {
        Err(format!("the CLI ended with {}", waited.exit_code))
    }
}

/// The answer, whole; exit 1 if stdout will not take it.
fn emit(bytes: &[u8]) -> ExitCode {
    let mut out = std::io::stdout().lock();
    match out.write_all(bytes).and_then(|()| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Value {
        json!({
            "root": "R", "ps": "pwsh.exe", "prompt": "Fix.", "files": [], "effort": "high",
            "job": {
                "provider": "claude", "kind": "new", "id": "j1", "seq": 7, "title": "A chat",
                "sessionId": "11111111-1111-4111-8111-111111111111", "mode": "default",
                "home": "H", "cwd": "W", "path": "no/such/chat.jsonl"
            }
        })
    }

    #[test]
    fn the_job_file_makes_the_launch_a_run_gets() {
        let m = launch_of(&fixture(), r"C:\x\claude.exe".into()).unwrap();
        assert_eq!(m.id, "j1");
        assert_eq!(m.fl, Flavour::Core);
        assert_eq!(
            m.launch.cmd_line,
            r#""C:\x\claude.exe" -p --session-id 11111111-1111-4111-8111-111111111111 --name "A chat" --output-format stream-json --verbose --permission-mode default --permission-prompts none --effort high"#
        );
        assert_eq!(m.launch.stdin, b"Fix.");
        assert_eq!(m.launch.cwd, "W");
    }

    #[test]
    fn a_file_that_is_not_a_job_says_what_it_lacks() {
        let mut f = fixture();
        f.as_object_mut().unwrap().remove("root");
        assert_eq!(launch_of(&f, "x".into()).err().as_deref(), Some("no root"));
        let mut f = fixture();
        f["job"].as_object_mut().unwrap().remove("id");
        assert_eq!(
            launch_of(&f, "x".into()).err().as_deref(),
            Some("the job has no id")
        );
    }
}
