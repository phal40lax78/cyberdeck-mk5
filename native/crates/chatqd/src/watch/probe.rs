//! The probe's I/O: the [ProbeIo] that finds a CLI, runs it and asks the
//! app-server. [chatq_core::probe]
//! decides; this starts the processes. The version cache lives in a [Memo],
//! which the host keeps for chatqd's life.

use super::Ctx;
use super::spawn::home;
use crate::VERSION;
use crate::cli::appserver::{self, Limits, Session};
use crate::cli::run::{self, Spec};
use crate::cli::version::Versions;
use chatq_core::blockscan::home_dir;
use chatq_core::clifind::{self, Pick};
use chatq_core::probe::{self, Call, Probe, ProbeIo, Ran};
use chatq_core::provider::Cli;
use chatq_core::runenv::{System, block, child_env};
use chatq_core::runlaunch::ExeFound;
use chatq_core::time::{Flavour, Instant, Zone};
use chrono::Utc;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant as Clock;

/// What a probe remembers from one to the next: the `--version` cache, and
/// the CLI each provider was last found at, so a change of CLI is said once.
pub struct Memo {
    pub versions: Versions,
    picks: HashMap<&'static str, Pick>,
    /// the app-server's waits: the spec's, but for a test's
    pub app_limits: Limits,
}

impl Memo {
    pub fn new(ctx: &Ctx) -> Memo {
        Memo {
            versions: Versions::new(home(ctx), ctx.fl, spool(ctx)),
            picks: HashMap::new(),
            app_limits: Limits::PROBE,
        }
    }
}

/// Where a CLI's stderr is spooled while it runs (SPEC 2.6).
pub(super) fn spool(ctx: &Ctx) -> PathBuf {
    ctx.p.native_file("probe.err")
}

/// chatqd's own environment, which a probe's CLI is given less
/// [chatq_core::runenv::ENV_DROP] and plus its home variable.
pub(crate) fn parent_env() -> Vec<(String, String)> {
    std::env::vars_os()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

/// What the exe pick sees of the world: the overrides, PATH, `$HOME` as [home]
/// reads it, and [claude_home], the watcher's and not the job's.
pub(super) fn find_env(ctx: &Ctx) -> clifind::Env {
    clifind::Env::process(Path::new(&home(ctx)), &claude_home(ctx))
}

/// `$script:ChatClaudeHome`: `CLAUDE_CONFIG_DIR`, else `{home}/.claude`.
pub(super) fn claude_home(ctx: &Ctx) -> PathBuf {
    crate::claudecli::claude_home(&home(ctx))
}

/// `$script:ChatGeminiHome`: `.gemini` under `var`, `GEMINI_CLI_HOME`, else
/// under `user_home`.
pub(super) fn gemini_home(var: Option<String>, user_home: &str) -> PathBuf {
    let base = var.filter(|s| !s.is_empty());
    Path::new(base.as_deref().unwrap_or(user_home)).join(".gemini")
}

/// `$script:ChatCopilotCliHome`: `var`, `COPILOT_HOME`, else
/// `{user_home}/.copilot`.
pub(super) fn copilot_home(var: Option<String>, user_home: &str) -> PathBuf {
    var.filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(user_home).join(".copilot"))
}

/// The CLI a run of `provider` starts, as the exe pick finds it, and, for
/// Claude, its version. A provider chatq cannot run is found nowhere, never as
/// claude, which is what the probe takes it for. Only Claude's version is
/// asked, the one a run and its permission check have a floor for:
/// `agy --version` would start agy.
pub(super) fn find_cli(provider: &str, env: &clifind::Env, versions: &mut Versions) -> ExeFound {
    let exe = clifind::exe_pick(provider, env).map(|p| p.path);
    let version = exe
        .as_deref()
        .filter(|_| provider.eq_ignore_ascii_case(Cli::Claude.name()))
        .and_then(|e| versions.get(e, false));
    ExeFound { exe, version }
}

/// One probe's world. `lane` is the label chatqd.log names it by.
pub struct LiveProbe<'a> {
    ctx: &'a Ctx,
    memo: &'a mut Memo,
    lane: String,
    /// how many times the CLI was looked for: a probe asked again without
    /// its model looks again
    finds: u32,
}

impl<'a> LiveProbe<'a> {
    pub fn new(ctx: &'a Ctx, memo: &'a mut Memo, lane: &str) -> LiveProbe<'a> {
        LiveProbe {
            ctx,
            memo,
            lane: lane.to_string(),
            finds: 0,
        }
    }

    /// [probe::probe] for `job`, with the lines it writes to chatqd.log: the
    /// outcome and how long it took, and that it was asked again without the
    /// model; or the error.
    pub fn probe(&mut self, job: &Value) -> Result<Probe, String> {
        self.finds = 0;
        let start = Clock::now();
        let said = probe::probe(self, job, false);
        let ms = start.elapsed().as_millis();
        let lane = &self.lane;
        match &said {
            Ok(p) => {
                let kind = if p.allowed {
                    "allowed"
                } else if p.limited {
                    "limited"
                } else if p.overloaded {
                    "overloaded"
                } else if p.auth {
                    "auth"
                } else if p.refused {
                    "refused"
                } else {
                    "failed"
                };
                let again = if self.finds > 1 {
                    " (asked again without the model)"
                } else {
                    ""
                };
                self.ctx
                    .dlog(&format!("probe {lane}: {kind} after {ms} ms{again}"));
            }
            Err(e) => self
                .ctx
                .dlog(&format!("probe {lane}: error after {ms} ms: {e}")),
        }
        said
    }
}

impl ProbeIo for LiveProbe<'_> {
    fn now(&mut self) -> Instant {
        Utc::now()
    }

    fn zone(&self) -> Zone {
        Zone::Local
    }

    fn flavour(&self) -> Flavour {
        self.ctx.fl
    }

    fn find_exe(&mut self, provider: &str) -> Option<Pick> {
        self.finds += 1;
        // any provider but codex and antigravity is looked for as claude
        let name = Cli::of(provider).name();
        let pick = clifind::exe_pick(name, &find_env(self.ctx))?;
        if self.memo.picks.get(name) != Some(&pick) {
            self.ctx.dlog(&format!(
                "probe {}: {} ({})",
                self.lane, pick.path, pick.from
            ));
            self.memo.picks.insert(name, pick.clone());
        }
        Some(pick)
    }

    fn exists(&mut self, path: &str) -> bool {
        Path::new(path).exists()
    }

    fn data_dir(&self) -> String {
        self.ctx.p.data.clone()
    }

    fn codex_home(&self, over: &str) -> String {
        home_dir("codex", over, Path::new(&home(self.ctx)))
    }

    fn rate_limits(&mut self, codex_home: &str) -> Option<Value> {
        let ctx = self.ctx;
        let env = find_env(ctx);
        let parent = parent_env();
        let cwd = home(ctx);
        let answer = appserver::read(
            &Session {
                codex_home,
                cwd: &cwd,
                fl: ctx.fl,
                parent: &parent,
                client_version: VERSION,
                limits: self.memo.app_limits,
            },
            &mut || clifind::exe_pick("codex", &env).map(|p| p.path),
            &mut self.memo.versions,
        );
        ctx.dlog(&format!(
            "codex app-server for {}: {} after {} ms",
            self.lane,
            answer.said(),
            answer.ms
        ));
        answer.result
    }

    fn run(&mut self, call: &Call) -> Result<Ran, String> {
        let env = block(
            &child_env(&parent_env(), &call.set_env, self.ctx.fl, System::HERE),
            self.ctx.fl,
            System::HERE,
        );
        run::run(&mut Spec {
            exe: &call.exe,
            args: &call.args,
            work_dir: &call.work_dir,
            env: Some(&env),
            stdin: call.stdin,
            timeout: call.timeout,
            fl: self.ctx.fl,
            spool: &spool(self.ctx),
            log: None,
            stdin_file: None,
            on_line: None,
            tick: None,
        })
    }

    fn log(&mut self, line: &str) {
        self.ctx.dlog(line);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::seams::Seams;
    use crate::watch::Args;
    use chatq_core::culture::Culture;
    use chatq_core::paths::Paths;
    use serde_json::json;
    use std::fs;

    fn ctx(name: &str) -> Ctx {
        let r = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-data/chatqd-probe")
            .join(name);
        let _ = fs::remove_dir_all(&r);
        fs::create_dir_all(&r).unwrap();
        let root = std::path::absolute(r)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        Ctx {
            p: Paths::new(&root),
            pid: 4242,
            fl: Flavour::Core,
            culture: Culture::invariant(),
            seams: Seams::default(),
            args: Args {
                root,
                script: "x.ps1".into(),
                ps: "pwsh".into(),
                culture: None,
            },
        }
    }

    fn fake() -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/fake-claude.cmd")
            .canonicalize()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_string()
    }

    /// Each CLI is one that says 9.8.7 and notes that it was asked, so a
    /// version read of the wrong one shows in both.
    #[test]
    fn a_runs_cli_has_a_version_for_claude_alone_and_an_unknown_one_none() {
        let c = ctx("find-cli");
        let r = PathBuf::from(&c.p.root);
        let tool = |name: &str| {
            let f = r.join(format!("{name}.cmd"));
            let text = format!("@echo off\r\necho x>>\"%~dp0{name}.asked\"\r\necho 9.8.7\r\n");
            fs::write(&f, text).unwrap();
            f.to_string_lossy().into_owned()
        };
        let mut env = clifind::Env::process(&r, &r.join(".claude"));
        env.chatq_claude = tool("claude");
        env.chatq_codex = tool("codex");
        env.chatq_antigravity = tool("agy");
        let asked = |name: &str| {
            fs::read_to_string(r.join(format!("{name}.asked"))).map_or(0, |t| t.lines().count())
        };
        let mut memo = Memo::new(&c);
        let mut find = |p: &str| {
            let f = find_cli(p, &env, &mut memo.versions);
            (f.exe, f.version)
        };
        let said = Some("9.8.7".to_string());
        assert_eq!(
            find("claude"),
            (Some(env.chatq_claude.clone()), said.clone())
        );
        assert_eq!(find("Claude"), (Some(env.chatq_claude.clone()), said));
        assert_eq!(asked("claude"), 1, "one read for one memo");
        assert_eq!(find("codex"), (Some(env.chatq_codex.clone()), None));
        assert_eq!(
            find("antigravity"),
            (Some(env.chatq_antigravity.clone()), None)
        );
        assert_eq!((asked("codex"), asked("agy")), (0, 0));
        for p in ["", "gemini"] {
            assert_eq!(find(p), (None, None), "{p}");
        }
        // an override that names no file is still the CLI, with no version
        env.chatq_claude = r.join("gone.exe").to_string_lossy().into_owned();
        let f = find_cli("claude", &env, &mut memo.versions);
        assert_eq!((f.exe, f.version), (Some(env.chatq_claude), None));
    }

    fn chatqd_log(c: &Ctx) -> String {
        fs::read_to_string(c.p.log_dir().join("chatqd.log")).unwrap_or_default()
    }

    /// One test, since it sets the process's environment, which the fake
    /// reads: CHATQ_CLAUDE and CHATQ_CODEX at the fake, and what it records.
    #[test]
    fn a_claude_and_a_codex_probe_through_the_fake() {
        let c = ctx("through-the-fake");
        let r = PathBuf::from(&c.p.root);
        let (rec, server) = (r.join("rec"), r.join("server"));
        let (claude_home, codex_home) = (r.join("claude-home"), r.join("codex-home"));
        for d in [&server, &claude_home, &codex_home] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(
            server.join("account_rateLimits_read.json"),
            r#"{"result":{"rateLimits":{"primary":{"usedPercent":100,"windowDurationMins":300,"resetsAt":4102444800}}}}"#,
        )
        .unwrap();
        let exe = fake();
        let set = |n: &str, v: Option<&Path>| {
            // SAFETY: the only test in this crate that starts a process with
            // the process's own environment and reads these names; the
            // others pass their environment themselves.
            unsafe {
                match v {
                    Some(v) => std::env::set_var(n, v),
                    None => std::env::remove_var(n),
                }
            }
        };
        set("CHATQ_CLAUDE", Some(Path::new(&exe)));
        set("CHATQ_CODEX", Some(Path::new(&exe)));
        set("FAKE_APPSERVER", Some(&server));
        let mut memo = Memo::new(&c);
        // PowerShell's own start-up is seconds on a loaded PC
        memo.app_limits.deadline = std::time::Duration::from_secs(120);

        set("FAKE_RECORD", Some(&rec.join("claude")));
        let mut lane = LiveProbe::new(&c, &mut memo, "claude:test");
        let job = json!({"provider": "claude", "home": claude_home.to_str().unwrap(),
            "cwd": r.to_str().unwrap()});
        let claude = lane.probe(&job);
        let again = lane.probe(&job);

        set("FAKE_RECORD", Some(&rec.join("codex")));
        let mut lane = LiveProbe::new(&c, &mut memo, "codex:test");
        let codex = lane.probe(&json!({"provider": "codex",
            "home": codex_home.to_str().unwrap()}));
        for n in [
            "CHATQ_CLAUDE",
            "CHATQ_CODEX",
            "FAKE_RECORD",
            "FAKE_APPSERVER",
        ] {
            set(n, None);
        }

        let p = claude.unwrap();
        assert!(p.allowed, "{p:?}");
        assert!(again.unwrap().allowed);
        // the CLI got the probe's stdin and the job's home, nothing of a run's
        let got = |name: &str| fs::read_to_string(rec.join("claude").join(name)).unwrap();
        assert_eq!(got("stdin.bin"), "Reply with one word: ok");
        assert!(got("argv.txt").contains("--safe-mode"));
        let env = got("env.txt");
        assert!(
            env.contains(&format!("CLAUDE_CONFIG_DIR={}", claude_home.display())),
            "{env}"
        );
        // the codex lane asked the app-server and ran no exec: the only
        // stdin the fake saw was the version read's, which is none
        let asked = fs::read_to_string(rec.join("codex").join("appserver.jsonl")).unwrap();
        assert!(asked.contains("account/rateLimits/read"), "{asked}");
        assert_eq!(fs::read(rec.join("codex").join("stdin.bin")).unwrap(), b"");
        let c_probe = codex.unwrap();
        assert!(c_probe.limited && c_probe.no_turn, "{c_probe:?}");
        assert_eq!(
            c_probe.until.unwrap().to_rfc3339(),
            "2100-01-01T00:00:00+00:00"
        );
        let log = chatqd_log(&c);
        // a CLI is named once, when first found
        assert_eq!(
            log.matches(&format!("probe claude:test: {exe} (CHATQ_CLAUDE)"))
                .count(),
            1,
            "{log}"
        );
        assert!(log.contains("probe claude:test: allowed after "), "{log}");
        assert!(
            log.contains("codex app-server for codex:test: answered after "),
            "{log}"
        );
        assert!(log.contains("probe codex:test: limited after "), "{log}");
        assert!(!log.contains("asked again"), "{log}");
    }
}
