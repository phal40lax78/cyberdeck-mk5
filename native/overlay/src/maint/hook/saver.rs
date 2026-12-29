// The token saver's switch (docs/maintenance-spec.md 8.4): `hook saver
// <mode>`, from the Setup view's radio, the palette's quick pick, Import's
// last step and Check's Apply. It writes `tokenSaver` into choices.json
// first, then puts the Claude Code plugin chatq-ask as that choice says: the
// plugin's files by [askplugin], installed or removed by Claude Code's own
// CLI, and data/ask/hook.json keeping the version.
//
// warn to deny and deny to warn touch nothing while the plugin holds the
// hook: it reads the mode on each call, so every chat that has it takes the
// change at once. Every other call puts the plugin, a call with the mode
// already chosen too (Check's Apply, when its row found the plugin out of step
// with the choice) - except off again with no plugin written. A `claude` that
// failed, or a plugin a policy blocks, leaves the choice saved and says why
// as a refusal; Check's row then shows the difference.
//
// The plugin is a seam ([Plugin]): the tests' is a fake that records what
// choices.json held when it ran, so no test starts `claude`.

use std::time::Duration;

use serde_json::{Value, json};

use crate::maint::env::Env;
use crate::maint::hook::wait::Mode;
use crate::maint::out::{self, Sink};
use crate::maint::run::{Cmd, Runner, System};
use crate::maint::setup::check;
use chatq_core::askplugin::{self, Setup, Site};
use chatq_core::launch::hooks_exe;
use chatq_core::paths::Paths;
use chatq_core::time::{Flavour, Instant, stamp_utc};
use chatq_core::{clifind, fsx, setupchoices};

/// The longest one `claude plugin` command may take.
const CLI_TIMEOUT: Duration = Duration::from_secs(120);

/// What putting the plugin came to: `done` it is as chosen, `plugin` what was
/// done to it (`installed`, `updated`, `removed`; `blocked` or `failed` with
/// `done` false), `say` the words.
#[derive(Clone, Debug, PartialEq)]
pub struct Put {
    pub done: bool,
    pub plugin: String,
    pub say: String,
}

/// What puts the plugin as choices.json says. Err is why nothing was tried or
/// finished (the config will not read, a file would not be written).
pub trait Plugin {
    fn put(&self, env: &Env) -> Result<Put, String>;
}

/// The real one: Claude Code's CLI, found as chatq finds it.
pub struct Claude;

impl Plugin for Claude {
    fn put(&self, env: &Env) -> Result<Put, String> {
        let find = clifind::Env::process(&env.home, &env.claude);
        let exe = clifind::exe_pick("claude", &find).map(|p| p.path);
        let runner = System::from_process();
        put_with(env, &mut |args| claude(&runner, env, exe.as_deref(), args))
    }
}

/// One `claude` command's exit code and both streams, trimmed; -1 and why
/// where it did not run.
/// `CLAUDE_CONFIG_DIR` is set only off the default folder: at `~/.claude` it
/// would move `~/.claude.json`.
fn claude(runner: &dyn Runner, env: &Env, exe: Option<&str>, args: &[&str]) -> (i32, String) {
    let Some(exe) = exe else {
        return (-1, "claude is not on PATH".into());
    };
    let mut cmd = Cmd::new(exe, args).timeout(CLI_TIMEOUT);
    cmd.cwd = Some(env.home.clone());
    if env.claude != env.home.join(".claude") {
        cmd = cmd.env("CLAUDE_CONFIG_DIR", &env.claude.to_string_lossy());
    }
    match runner.run(&cmd) {
        Ok(r) => {
            let out = format!("{}\n{}", r.stdout, r.stderr);
            (r.code.unwrap_or(-1), out.trim().to_string())
        }
        Err(e) => (-1, e.to_string()),
    }
}

/// The put over `cli`. A config.json that will not read changes nothing: what
/// else the plugin holds cannot be told from it.
fn put_with(env: &Env, cli: askplugin::Cli) -> Result<Put, String> {
    put_at(env, hooks_exe, cli)
}

/// [put_with], `hooks` finding the binary the plugin's other hooks run.
fn put_at(
    env: &Env,
    hooks: fn(&Paths, &str, Instant) -> Option<String>,
    cli: askplugin::Cli,
) -> Result<Put, String> {
    let paths = env.paths();
    let fl = Flavour::Desktop;
    let file = paths.config();
    let cfg = match fsx::read_json(&file, fl) {
        Some(c) => c,
        None if !file.exists() => json!({}),
        None => return Err("config.json cannot be read - the plugin is left as it is".into()),
    };
    let now = chrono::Utc::now();
    let version = env!("CARGO_PKG_VERSION");
    let exe = hooks(&paths, version, now);
    let site = Site {
        root: &paths.root,
        data: &paths.data,
        exe: exe.as_deref(),
    };
    let want = askplugin::wanted(&cfg, askplugin::saver_on(&paths), fl).at(&site);
    let setup = Setup {
        paths: &paths,
        version,
        want,
        site,
        claude_home: &env.claude,
        now,
        fl,
    };
    let put = |done, plugin: &str, say: &str| Put {
        done,
        plugin: plugin.into(),
        say: say.into(),
    };
    if !want.any() {
        return Ok(match askplugin::uninstall(&setup, cli) {
            Ok(()) => put(
                true,
                "removed",
                "the token saver hook is removed with the Claude Code plugin chatq-ask",
            ),
            Err(why) => put(false, "failed", &why),
        });
    }
    // what holds the plugin without the saver: updated, not installed
    let others = askplugin::wanted(&cfg, false, fl).at(&site).any();
    let tried = askplugin::install(&setup, cli)
        .map_err(|e| format!("the plugin could not be written: {e}"))?;
    if let Err(why) = tried {
        let blocked = why.starts_with("your Claude Code policy");
        let plugin = if blocked { "blocked" } else { "failed" };
        return Ok(put(false, plugin, &why));
    }
    let mark = json!({
        "version": askplugin::version(version, want, &site),
        "at": stamp_utc(now),
    });
    fsx::save_text(&paths.ask_dir().join("hook.json"), &mark.to_string())
        .map_err(|e| format!("data/ask/hook.json could not be written: {e}"))?;
    Ok(if others {
        put(
            true,
            "updated",
            "the Claude Code plugin chatq-ask is updated - new chats have the token saver as chosen; reload a VS Code window for the chats open in it",
        )
    } else {
        put(
            true,
            "installed",
            "the token saver hook is installed as the Claude Code plugin chatq-ask - new chats have it; reload a VS Code window for the chats open in it",
        )
    })
}

/// The refusal that keeps the choice: `plugin` says what state the plugin is
/// in, `why` what went wrong.
fn kept(mode: &str, plugin: &str, why: &str) -> Value {
    json!({
        "outcome": "refused",
        "error": format!("{why} - your choice ({mode}) is saved, and Check shows the difference"),
        "mode": mode,
        "plugin": plugin,
    })
}

/// `hook saver <mode>`: the choice written, then the plugin put as it says.
/// The outcome is `{"outcome":"saver","mode","plugin","say"}`, `plugin` being
/// `installed`, `updated`, `removed` or `unchanged`; a refusal when the mode
/// is none of off, warn and deny, the choice could not be written (nothing
/// else is done then), or the step failed or the plugin is blocked.
pub fn set(env: &Env, mode: &str, plugin: &dyn Plugin, sink: &mut dyn Sink) -> Value {
    if !matches!(mode, "off" | "warn" | "deny") {
        return out::refused("the token saver mode is off, warn or deny");
    }
    let file = env.setup_dir().join("choices.json");
    let before = Mode::of(&setupchoices::read(&file).token_saver);
    if let Err(e) = setupchoices::update(&file, |c| c.token_saver = mode.to_string()) {
        return out::refused(&format!("the choice was not saved: {e}"));
    }
    let after = Mode::of(mode);
    // The shortcut is for a plugin that holds the hook: after a refused
    // switch the choice is saved and the plugin is not, and a pick of the
    // other mode must not report what is not there.
    if before != after
        && before != Mode::Off
        && after != Mode::Off
        && check::plugin_holds_saver(env)
    {
        return json!({
            "outcome": "saver",
            "mode": mode,
            "plugin": "unchanged",
            "say": "every chat that has the hook takes it at once",
        });
    }
    // Off again with no plugin written: nothing to rewrite or remove, and a
    // step would only fail where claude is not on the PATH.
    if before == Mode::Off && after == Mode::Off && !check::plugin_written(env) {
        return json!({
            "outcome": "saver",
            "mode": mode,
            "plugin": "unchanged",
            "say": "the token saver is off, and the plugin is not there",
        });
    }
    sink.emit(out::step("plugin", 0, 1));
    let put = match plugin.put(env) {
        Ok(p) => p,
        Err(e) => return kept(mode, "failed", &e),
    };
    sink.emit(out::step("plugin", 1, 1));
    if !put.done {
        let plugin = if put.plugin == "blocked" {
            "blocked"
        } else {
            "failed"
        };
        return kept(mode, plugin, &put.say);
    }
    json!({
        "outcome": "saver",
        "mode": mode,
        "plugin": put.plugin,
        "say": put.say,
    })
}

/// The three choices as the Setup view page's radios and the palette's
/// say them: the key `hook saver` takes, the label, and the tip (spec 3.2).
pub const CHOICES: [(&str, &str, &str); 3] = [
    ("off", "Off", "Waits run as the model writes them"),
    (
        "warn",
        "Warn",
        "A wait that wakes the chat again and again (Monitor, a polling loop, tail -f, a long sleep) goes through, and the model is told to wait in the background next time. Turning it on adds a hook to Chat Manager's Claude Code plugin chatq-ask (installed, user scope, if it is not there yet)",
    ),
    (
        "deny",
        "Deny",
        "Such a wait is refused, with the way to wait in the background instead; a command that only names \"while\" and \"sleep\" as words is refused too. Turning it on adds a hook to Chat Manager's Claude Code plugin chatq-ask (installed, user scope, if it is not there yet)",
    ),
];

/// What the panel and the window say of a switch's answer (spec 3.3's
/// table): `{"outcome":"saver","mode","plugin"}` as [set] answers it. A
/// refusal is its error, as the other tasks' are.
pub fn words(o: &Value) -> String {
    let text = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("");
    if text("outcome") == "refused" {
        return format!("Not done: {}", text("error"));
    }
    let mode = match text("mode") {
        "warn" => "Warn",
        "deny" => "Deny",
        _ => {
            return "Token saver off. Chats that have it stop at once; it leaves new chats.".into();
        }
    };
    match text("plugin") {
        "installed" | "updated" => {
            format!("Token saver: {mode}. New chats have it; chats open now after Reload Window.")
        }
        _ => format!("Token saver: {mode}. Chats that have it take this at once."),
    }
}

#[cfg(test)]
pub use fake::Fake;

#[cfg(test)]
mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::fs;

    /// A fake step: records what choices.json said when it ran, and answers
    /// what it was given.
    pub struct Fake {
        pub answer: Result<Put, String>,
        pub saw: RefCell<Vec<String>>,
    }

    impl Fake {
        pub fn new(answer: Result<Put, String>) -> Fake {
            Fake {
                answer,
                saw: RefCell::new(Vec::new()),
            }
        }
        pub fn ok(plugin: &str) -> Fake {
            Fake::new(Ok(Put {
                done: true,
                plugin: plugin.into(),
                say: format!("the plugin is {plugin}"),
            }))
        }
        pub fn calls(&self) -> usize {
            self.saw.borrow().len()
        }
    }

    impl Plugin for Fake {
        fn put(&self, env: &Env) -> Result<Put, String> {
            let text = fs::read_to_string(env.setup_dir().join("choices.json")).unwrap_or_default();
            self.saw.borrow_mut().push(text);
            self.answer.clone()
        }
    }

    impl Plugin for std::rc::Rc<Fake> {
        fn put(&self, env: &Env) -> Result<Put, String> {
            (**self).put(env)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::out::Collect;
    use crate::maint::scratch;
    use std::fs;
    use std::path::PathBuf;

    fn env(name: &str) -> Env {
        let dir = scratch("hook-saver", name);
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        Env::under(&dir.join("home"), &root)
    }

    fn file(env: &Env) -> PathBuf {
        env.setup_dir().join("choices.json")
    }

    fn saver_of(env: &Env) -> String {
        setupchoices::read(&file(env)).token_saver
    }

    fn choose(env: &Env, mode: &str) {
        setupchoices::update(&file(env), |c| c.token_saver = mode.into()).unwrap();
    }

    /// The plugin as the step leaves it with the saver on: its hooks.json
    /// holds the saver's entry.
    fn hold(env: &Env) {
        let hooks = env
            .data()
            .join("claude-plugin")
            .join("chatq-ask")
            .join("hooks");
        fs::create_dir_all(&hooks).unwrap();
        fs::write(
            hooks.join("hooks.json"),
            r#"{"hooks":{"PreToolUse":[{"matcher":"Bash|Monitor","hooks":[{"type":"command","command":"\"C:/t/chatq-overlay.exe\" hook wait"}]}]}}"#,
        )
        .unwrap();
    }

    fn go(env: &Env, mode: &str, p: &Fake) -> (Value, Vec<Value>) {
        let mut said = Collect::default();
        let o = set(env, mode, p, &mut said);
        (o, said.0)
    }

    #[test]
    fn saver_writes_the_choice_before_the_step() {
        let e = env("writes-first");
        let p = Fake::ok("installed");
        let (o, said) = go(&e, "deny", &p);
        assert_eq!(p.calls(), 1);
        // the file the step found already held the choice
        let seen: Value = serde_json::from_str(&p.saw.borrow()[0]).unwrap();
        assert_eq!(seen["tokenSaver"], "deny");
        assert_eq!(o["outcome"], "saver");
        assert_eq!(said.first().unwrap()["step"], "plugin");
        assert!(said.iter().all(|l| l.get("outcome").is_none()));
    }

    #[test]
    fn saver_off_to_on_runs_the_plugin_step() {
        for (to, plugin) in [("warn", "installed"), ("deny", "updated")] {
            let e = env(&format!("off-to-{to}"));
            let p = Fake::ok(plugin);
            let (o, said) = go(&e, to, &p);
            assert_eq!(p.calls(), 1, "{to}");
            assert_eq!(
                o,
                json!({"outcome":"saver","mode":to,"plugin":plugin,"say":format!("the plugin is {plugin}")})
            );
            assert_eq!(saver_of(&e), to);
            // the step is said before and after, then the outcome is the caller's
            assert_eq!(said.len(), 2);
            assert_eq!(
                (said[0]["done"].clone(), said[1]["done"].clone()),
                (json!(0), json!(1))
            );
            assert_eq!(out::exit_code(&o), 0);
        }
    }

    #[test]
    fn saver_on_to_off_runs_the_plugin_step() {
        for from in ["warn", "deny"] {
            let e = env(&format!("{from}-to-off"));
            choose(&e, from);
            let p = Fake::ok("removed");
            let (o, _) = go(&e, "off", &p);
            assert_eq!(p.calls(), 1, "{from}");
            assert_eq!(o["plugin"], "removed");
            assert_eq!(o["mode"], "off");
            assert_eq!(saver_of(&e), "off");
            // the choice was off when the step took the entry out
            let seen: Value = serde_json::from_str(&p.saw.borrow()[0]).unwrap();
            assert_eq!(seen["tokenSaver"], "off");
        }
    }

    #[test]
    fn saver_warn_to_deny_runs_no_step() {
        for (from, to) in [("warn", "deny"), ("deny", "warn")] {
            let e = env(&format!("{from}-to-{to}"));
            choose(&e, from);
            hold(&e);
            let p = Fake::ok("never asked");
            let (o, said) = go(&e, to, &p);
            assert_eq!(p.calls(), 0, "{from} to {to}");
            assert_eq!(o["outcome"], "saver");
            assert_eq!(o["plugin"], "unchanged");
            assert_eq!(o["mode"], to);
            assert_eq!(saver_of(&e), to);
            assert!(said.is_empty());
        }
    }

    /// After a refused switch the choice is saved and the plugin is not in
    /// step: the other on-mode must run the step, not report a hook that is
    /// not there.
    #[test]
    fn saver_warn_to_deny_with_no_hook_in_the_plugin_runs_the_step() {
        for (from, to) in [("warn", "deny"), ("deny", "warn")] {
            let e = env(&format!("no-hook-{from}-to-{to}"));
            choose(&e, from);
            let p = Fake::ok("installed");
            let (o, _) = go(&e, to, &p);
            assert_eq!(p.calls(), 1, "{from} to {to}");
            assert_eq!(o["outcome"], "saver");
            assert_eq!(o["plugin"], "installed");
            assert_eq!(saver_of(&e), to);
        }
    }

    /// Off again with no plugin written has nothing to put or remove: no
    /// step, so no "claude is not on PATH" for a no-op.
    #[test]
    fn saver_off_again_with_no_plugin_runs_no_step() {
        let e = env("off-again");
        let p = Fake::new(Err("claude is not on PATH".to_string()));
        let (o, said) = go(&e, "off", &p);
        assert_eq!(p.calls(), 0);
        assert_eq!(o["outcome"], "saver");
        assert_eq!(o["plugin"], "unchanged");
        assert_eq!(o["mode"], "off");
        assert!(said.is_empty());
        assert_eq!(saver_of(&e), "off");
        // the plugin written (for the questions, say): the step still runs
        hold(&e);
        let (o, _) = go(&e, "off", &p);
        assert_eq!(p.calls(), 1);
        assert_eq!(o["outcome"], "refused");
    }

    #[test]
    fn saver_step_failure_keeps_the_choice_and_is_refused() {
        // the step ran and said no, and the step gave no answer
        for answer in [
            Ok(Put {
                done: false,
                plugin: "failed".into(),
                say: "claude plugin install failed: no network".into(),
            }),
            Err("the PowerShell step ran past 300000 ms".to_string()),
        ] {
            let e = env("failure");
            let p = Fake::new(answer);
            let (o, _) = go(&e, "deny", &p);
            assert_eq!(p.calls(), 1);
            assert_eq!(o["outcome"], "refused");
            assert_eq!(o["plugin"], "failed");
            assert_eq!(o["mode"], "deny");
            assert!(
                o["error"]
                    .as_str()
                    .unwrap()
                    .contains("your choice (deny) is saved")
            );
            assert_eq!(out::exit_code(&o), 1);
            assert_eq!(saver_of(&e), "deny");
        }
    }

    #[test]
    fn saver_blocked_by_managed_only_keeps_the_choice() {
        let e = env("blocked");
        let p = Fake::new(Ok(Put {
            done: false,
            plugin: "blocked".into(),
            say: "your Claude Code policy allows only managed hooks - a hook of chatq's would not run".into(),
        }));
        let (o, _) = go(&e, "warn", &p);
        assert_eq!(o["outcome"], "refused");
        assert_eq!(o["plugin"], "blocked");
        assert!(
            o["error"]
                .as_str()
                .unwrap()
                .starts_with("your Claude Code policy allows only managed hooks")
        );
        assert_eq!(saver_of(&e), "warn");
    }

    /// Check's Apply with the mode already chosen: the step runs, for a plugin
    /// that is out of step with a choice that is not.
    #[test]
    fn saver_apply_runs_the_step_when_check_found_it_out_of_step() {
        for mode in ["off", "warn", "deny"] {
            let e = env(&format!("apply-{mode}"));
            choose(&e, mode);
            // off, found with the plugin still holding the hook
            hold(&e);
            let p = Fake::ok("updated");
            let (o, _) = go(&e, mode, &p);
            assert_eq!(p.calls(), 1, "{mode}");
            assert_eq!(o["outcome"], "saver");
            assert_eq!(o["plugin"], "updated");
            assert_eq!(saver_of(&e), mode);
        }
    }

    #[test]
    fn a_mode_that_is_none_of_the_three_changes_nothing() {
        let e = env("bad-mode");
        choose(&e, "warn");
        let p = Fake::ok("installed");
        for mode in ["", "Deny", "on", "maybe"] {
            let (o, said) = go(&e, mode, &p);
            assert_eq!(o["outcome"], "refused", "{mode:?}");
            assert!(said.is_empty());
        }
        assert_eq!(p.calls(), 0);
        assert_eq!(saver_of(&e), "warn");
    }

    #[test]
    fn a_newer_choices_file_is_left_alone_and_no_step_runs() {
        let e = env("newer");
        fs::create_dir_all(e.setup_dir()).unwrap();
        fs::write(file(&e), r#"{"format":99,"tokenSaver":"warn"}"#).unwrap();
        let p = Fake::ok("installed");
        let (o, _) = go(&e, "deny", &p);
        assert_eq!(o["outcome"], "refused");
        assert!(o["error"].as_str().unwrap().contains("not saved"));
        assert_eq!(p.calls(), 0);
        assert!(
            fs::read_to_string(file(&e))
                .unwrap()
                .contains(r#""format":99"#)
        );
    }

    /// The words of spec 3.3's table, for each answer of the switch.
    /// The palette keeps its own copy of the radios' words (extension/
    /// maintenance.js SAVER_CHOICES): each tip and the three notifications
    /// are there to the letter.
    #[test]
    fn the_palette_says_the_menus_words() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../extension/maintenance.js"
        );
        let js = fs::read_to_string(path).unwrap();
        for (key, label, tip) in CHOICES {
            assert!(js.contains(tip), "the palette's tip for {key}");
            assert!(
                js.contains(&format!("label: '{label}'")),
                "its label for {key}"
            );
        }
        assert!(js.contains("New chats have it; chats open now after Reload Window."));
        assert!(js.contains("Chats that have it take this at once."));
        assert!(
            js.contains("Token saver off. Chats that have it stop at once; it leaves new chats.")
        );
    }

    #[test]
    fn the_switch_is_said_in_the_specs_words() {
        let saver = |mode: &str, plugin: &str| {
            words(&json!({"outcome":"saver","mode":mode,"plugin":plugin}))
        };
        for plugin in ["installed", "updated"] {
            assert_eq!(
                saver("warn", plugin),
                "Token saver: Warn. New chats have it; chats open now after Reload Window."
            );
        }
        assert_eq!(
            saver("deny", "installed"),
            "Token saver: Deny. New chats have it; chats open now after Reload Window."
        );
        assert_eq!(
            saver("deny", "unchanged"),
            "Token saver: Deny. Chats that have it take this at once."
        );
        // off, whatever the plugin step did
        for plugin in ["removed", "unchanged"] {
            assert_eq!(
                saver("off", plugin),
                "Token saver off. Chats that have it stop at once; it leaves new chats."
            );
        }
        assert_eq!(
            words(&json!({"outcome":"refused","error":"no network - your choice (warn) is saved"})),
            "Not done: no network - your choice (warn) is saved"
        );
    }

    /// A `claude` that records what it is asked and lists nothing installed.
    fn cli<'a>(
        asked: &'a mut Vec<String>,
        fail: &'a str,
    ) -> impl FnMut(&[&str]) -> (i32, String) + 'a {
        move |args| {
            let line = args.join(" ");
            asked.push(line.clone());
            if !fail.is_empty() && line.starts_with(fail) {
                return (1, "no network".into());
            }
            (0, "[]".into())
        }
    }

    /// Windows alone has the saver's hook.
    #[cfg(windows)]
    #[test]
    fn the_saver_installs_the_plugin_and_off_removes_it() {
        let e = env("put");
        // nothing else wants the plugin: the question hook off
        fs::create_dir_all(e.data()).unwrap();
        fs::write(e.paths().config(), r#"{"ask": {"on": false}}"#).unwrap();
        choose(&e, "warn");
        let mut asked = Vec::new();
        let p = put_with(&e, &mut cli(&mut asked, "")).unwrap();
        assert_eq!(
            (p.done, p.plugin.as_str()),
            (true, "installed"),
            "{}",
            p.say
        );
        assert!(
            asked.iter().any(|a| a.starts_with("plugin install ")),
            "{asked:?}"
        );
        assert!(check::plugin_holds_saver(&e));
        // nothing else is wanted, so that one hook alone
        let hooks = fs::read_to_string(hooks_of(&e)).unwrap();
        assert!(!hooks.contains("AskUserQuestion"), "{hooks}");
        let mark = e.data().join("ask").join("hook.json");
        assert!(fs::read_to_string(&mark).unwrap().contains("version"));
        choose(&e, "off");
        asked.clear();
        let p = put_with(&e, &mut cli(&mut asked, "")).unwrap();
        assert_eq!((p.done, p.plugin.as_str()), (true, "removed"), "{}", p.say);
        assert!(
            asked.iter().any(|a| a.starts_with("plugin uninstall ")),
            "{asked:?}"
        );
        assert!(
            asked
                .iter()
                .any(|a| a.starts_with("plugin marketplace remove ")),
            "{asked:?}"
        );
        assert!(!check::plugin_written(&e) && !mark.exists());
        assert!(!e.data().join("claude-plugin").exists());
    }

    fn hooks_of(env: &Env) -> PathBuf {
        env.data()
            .join("claude-plugin")
            .join("chatq-ask")
            .join("hooks")
            .join("hooks.json")
    }

    /// With the questions on the plugin holds both hooks, and the saver only
    /// ever updates it.
    #[cfg(windows)]
    #[test]
    fn with_the_questions_on_the_saver_updates_the_plugin_and_never_uninstalls_it() {
        let e = env("put-ask");
        fs::create_dir_all(e.data()).unwrap();
        fs::write(e.paths().config(), r#"{"ask": {"on": true}}"#).unwrap();
        // the questions' hook needs a binary to run; none is started here
        let found = |_: &Paths, _: &str, _: Instant| Some("C:/t/chatq-overlay.exe".to_string());
        for (mode, saver) in [("warn", true), ("off", false)] {
            choose(&e, mode);
            let mut asked = Vec::new();
            let p = put_at(&e, found, &mut cli(&mut asked, "")).unwrap();
            assert_eq!(
                (p.done, p.plugin.as_str()),
                (true, "updated"),
                "{mode}: {}",
                p.say
            );
            assert_eq!(check::plugin_holds_saver(&e), saver, "{mode}");
            let hooks = fs::read_to_string(hooks_of(&e)).unwrap();
            assert!(hooks.contains("AskUserQuestion"), "{mode}: {hooks}");
            assert!(
                !asked.iter().any(|a| a.starts_with("plugin uninstall")),
                "{mode}: {asked:?}"
            );
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_claude_that_fails_to_remove_says_why() {
        let e = env("put-remove-fails");
        fs::create_dir_all(e.data()).unwrap();
        fs::write(e.paths().config(), r#"{"ask": {"on": false}}"#).unwrap();
        let mut asked = Vec::new();
        choose(&e, "warn");
        put_with(&e, &mut cli(&mut asked, "")).unwrap();
        choose(&e, "off");
        let p = put_with(&e, &mut cli(&mut asked, "plugin uninstall")).unwrap();
        assert_eq!((p.done, p.plugin.as_str()), (false, "failed"));
        assert!(p.say.contains("no network"), "{}", p.say);
        assert!(check::plugin_written(&e));
    }

    #[cfg(windows)]
    #[test]
    fn a_claude_that_fails_or_a_policy_keeps_no_mark() {
        let e = env("put-fails");
        choose(&e, "deny");
        let mut asked = Vec::new();
        let p = put_with(&e, &mut cli(&mut asked, "plugin install")).unwrap();
        assert_eq!((p.done, p.plugin.as_str()), (false, "failed"), "{}", p.say);
        assert!(p.say.contains("no network"), "{}", p.say);
        assert!(!e.data().join("ask").join("hook.json").exists());
        fs::create_dir_all(&e.claude).unwrap();
        fs::write(
            e.claude.join("settings.json"),
            r#"{"allowManagedHooksOnly": true}"#,
        )
        .unwrap();
        asked.clear();
        let p = put_with(&e, &mut cli(&mut asked, "")).unwrap();
        assert_eq!((p.done, p.plugin.as_str()), (false, "blocked"), "{}", p.say);
        assert!(
            !asked.iter().any(|a| a.starts_with("plugin install")),
            "{asked:?}"
        );
    }

    #[test]
    fn a_config_that_will_not_read_leaves_the_plugin_alone() {
        let e = env("put-config");
        fs::create_dir_all(e.data()).unwrap();
        fs::write(e.paths().config(), "{ not json").unwrap();
        let mut asked = Vec::new();
        let why = put_with(&e, &mut cli(&mut asked, "")).unwrap_err();
        assert!(why.contains("config.json cannot be read"), "{why}");
        assert!(asked.is_empty() && !check::plugin_written(&e));
    }
}
