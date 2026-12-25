// The token saver's switch (docs/maintenance-spec.md 8.4): `hook saver
// <mode>`, from the Setup view's radio, the palette's quick pick, Import's
// last step and Check's Apply. It writes `tokenSaver` into choices.json
// first, then puts the Claude Code plugin chatq-ask as that choice says - by
// the one PowerShell step `saver-plugin` (Q12): the writer of the plugin stays
// PowerShell until M8, and this runs it through the collector's Stepper, as
// the console's acts run theirs.
//
// warn to deny and deny to warn run no step while the plugin holds the hook:
// it reads the mode on each call, so every chat that has it takes the change
// at once. Every other call runs the step, a call with the mode already
// chosen too (Check's Apply, when its row found the plugin out of step with
// the choice) - except off again with no plugin written. A step that
// failed, or a plugin a policy blocks, leaves the choice saved and says why
// as a refusal; Check's row then shows the difference.
//
// The step is a seam ([Plugin]): the tests' is a fake that records what
// choices.json held when it ran, so no test starts PowerShell or `claude`.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::maint::env::Env;
use crate::maint::hook::wait::Mode;
use crate::maint::out::{self, Sink};
use crate::maint::setup::check;
use chatq_core::setupchoices;
use chatq_core::step::Answer;
use chatq_core::time::Flavour;
use chatq_overlay_collect::host::act::{self, Acted, AnySpawn, acted_of};
use chatq_overlay_collect::ostep::{Done, Stepper};
use chatq_overlay_collect::paths::OverlayPaths;

/// How long the step is waited on: each `claude` call in it may take two
/// minutes (Invoke-ChatqAskCli), and an install runs a few.
pub const STEP_LIMIT: Duration = Duration::from_secs(5 * 60);

/// What the step answered: `done` the plugin is as chosen, `plugin` what was
/// done to it (`installed`, `updated`, `removed`; `blocked` or `failed` with
/// `done` false), `say` the words.
#[derive(Clone, Debug, PartialEq)]
pub struct Put {
    pub done: bool,
    pub plugin: String,
    pub say: String,
}

/// What puts the plugin as choices.json says. Err is why the step gave no
/// answer at all (it did not start, ran too long, did not load).
pub trait Plugin {
    fn put(&self, env: &Env) -> Result<Put, String>;
}

/// The real one: the op `saver-plugin` in a PowerShell of the collector's
/// choosing, this process its parent.
pub struct PowerShell;

impl Plugin for PowerShell {
    fn put(&self, env: &Env) -> Result<Put, String> {
        let paths = OverlayPaths { core: env.paths() };
        let ps = act::step_ps(&paths.core.config(), Flavour::Desktop);
        let mut step = Stepper::with(
            AnySpawn::os(),
            &ps,
            env!("CARGO_PKG_VERSION"),
            std::process::id(),
            STEP_LIMIT,
            acted_of,
        );
        step.start(&paths, "saver-plugin", json!({}), Instant::now())?;
        loop {
            if let Some(done) = step.poll(Flavour::Desktop) {
                return put_of(done);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// The step's end as a [Put], or why it has none.
fn put_of(done: Done<Acted>) -> Result<Put, String> {
    if let Some(why) = done.killed {
        return Err(format!("the PowerShell step was stopped: {why}"));
    }
    match done.answer {
        Answer::Ok(a) => {
            let word = |k: &str| a.request[k].as_str().unwrap_or("").to_string();
            let plugin = match (word("plugin"), a.done) {
                (p, _) if !p.is_empty() => p,
                (_, true) => "installed".to_string(),
                (_, false) => "failed".to_string(),
            };
            Ok(Put {
                done: a.done,
                plugin,
                say: word("say"),
            })
        }
        other => Err(format!(
            "the PowerShell step {}",
            other.reason().unwrap_or_default()
        )),
    }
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

    #[test]
    fn the_steps_end_as_a_put() {
        fn done(answer: Answer<Acted>, killed: Option<&str>) -> Done<Acted> {
            Done {
                n: 1,
                op: "saver-plugin".into(),
                code: 0,
                ms: 1,
                peak: None,
                cpu: None,
                answer,
                killed: killed.map(str::to_string),
            }
        }
        let acted = |done, request| Acted {
            done,
            say: Vec::new(),
            request,
        };
        let p = put_of(done(
            Answer::Ok(acted(true, json!({"plugin":"updated","say":"x"}))),
            None,
        ))
        .unwrap();
        assert_eq!(
            p,
            Put {
                done: true,
                plugin: "updated".into(),
                say: "x".into()
            }
        );
        // a request that names no plugin: installed when done, failed when not
        let p = put_of(done(Answer::Ok(acted(true, json!(null))), None)).unwrap();
        assert_eq!(p.plugin, "installed");
        let p = put_of(done(Answer::Ok(acted(false, json!({}))), None)).unwrap();
        assert_eq!(p.plugin, "failed");
        for bad in [
            done(Answer::Failed("no".into()), None),
            done(Answer::DidNotLoad, None),
            done(Answer::NoAnswer(1), None),
            done(
                Answer::Ok(acted(true, json!({}))),
                Some("ran past 300000 ms"),
            ),
        ] {
            assert!(put_of(bad).unwrap_err().starts_with("the PowerShell step "));
        }
    }
}
