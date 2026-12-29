//! command.rs's tests: what would run per caller (a plan, no process), and the
//! spawn itself on a command that exits with a code, one that outlives its
//! limit, and one that reads what the plan set.

use super::*;
use crate::alert::CallerKind;
use base64::Engine;
use serde_json::json;

fn caller(exe: &str, job: Option<&str>) -> Caller {
    Caller {
        kind: CallerKind::Cli,
        ps: PathBuf::from(exe),
        job_tag: job.map(str::to_string),
    }
}

fn fields() -> Fields<'static> {
    Fields {
        event: "done",
        title: "Claude done",
        text: "the build passed",
        priority: 1,
        present: false,
        link: "",
        quiet: false,
        quick: false,
    }
}

/// What `-EncodedCommand` carries: base64 of UTF-16LE.
fn decoded(arg: &str) -> String {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(arg)
        .unwrap();
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16(&units).unwrap()
}

fn value<'a>(p: &'a CommandPlan, name: &str) -> Option<&'a str> {
    p.env
        .iter()
        .find(|(k, _)| k == name)
        .unwrap_or_else(|| panic!("{name} is not in the plan"))
        .1
        .as_deref()
}

#[test]
fn no_command_means_no_plan() {
    let c = caller("pwsh.exe", None);
    assert_eq!(plan(&c, &json!({}), &fields()), None);
    assert_eq!(plan(&c, &json!({ "command": "" }), &fields()), None);
    assert_eq!(plan(&c, &json!({ "command": null }), &fields()), None);
}

/// Each caller's own PowerShell runs the command, with the same arguments.
#[test]
fn the_exe_is_the_callers_own_powershell() {
    let cfg = json!({ "command": "Write-Host 'h\u{ed}'" });
    for exe in [
        "powershell.exe",
        "pwsh.exe",
        "C:/Program Files/PowerShell/7/pwsh.exe",
    ] {
        let p = plan(&caller(exe, None), &cfg, &fields()).unwrap();
        assert_eq!(p.exe, PathBuf::from(exe));
        assert_eq!(p.args.len(), 4);
        assert_eq!(
            &p.args[..3],
            ["-NoProfile", "-NonInteractive", "-EncodedCommand"]
        );
        assert_eq!(decoded(&p.args[3]), "Write-Host 'h\u{ed}'");
    }
}

#[test]
fn the_alert_goes_in_as_the_environment_in_the_functions_order() {
    let cfg = json!({ "command": "x" });
    let f = Fields {
        present: true,
        link: "https://r/#v=1",
        quiet: true,
        ..fields()
    };
    let p = plan(&caller("pwsh.exe", Some("#12")), &cfg, &f).unwrap();
    let names: Vec<&str> = p.env.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        names,
        [
            "CHATQ_EVENT",
            "CHATQ_TITLE",
            "CHATQ_TEXT",
            "CHATQ_PRIORITY",
            "CHATQ_JOB",
            "CHATQ_PRESENT",
            "CHATQ_LINK",
            "CHATQ_QUIET"
        ]
    );
    assert_eq!(value(&p, "CHATQ_EVENT"), Some("done"));
    assert_eq!(value(&p, "CHATQ_TITLE"), Some("Claude done"));
    assert_eq!(value(&p, "CHATQ_TEXT"), Some("the build passed"));
    assert_eq!(value(&p, "CHATQ_PRIORITY"), Some("1"));
    assert_eq!(value(&p, "CHATQ_JOB"), Some("#12"));
    assert_eq!(value(&p, "CHATQ_PRESENT"), Some("1"));
    assert_eq!(value(&p, "CHATQ_LINK"), Some("https://r/#v=1"));
    assert_eq!(value(&p, "CHATQ_QUIET"), Some("1"));
}

/// An empty value removes the variable rather than setting it empty, so a
/// command never sees a stale `CHATQ_LINK` from the parent's environment.
#[test]
fn an_empty_value_removes_the_variable() {
    let cfg = json!({ "command": "x" });
    let p = plan(&caller("powershell.exe", None), &cfg, &fields()).unwrap();
    assert_eq!(value(&p, "CHATQ_LINK"), None);
    assert_eq!(value(&p, "CHATQ_JOB"), None);
    assert_eq!(value(&p, "CHATQ_PRESENT"), Some("0"));
    assert_eq!(value(&p, "CHATQ_QUIET"), Some("0"));
    let blank = Fields {
        title: "",
        text: "",
        ..fields()
    };
    let p = plan(&caller("powershell.exe", None), &cfg, &blank).unwrap();
    assert_eq!(value(&p, "CHATQ_TITLE"), None);
    assert_eq!(value(&p, "CHATQ_TEXT"), None);
}

#[test]
fn thirty_seconds_and_at_most_eight_with_quick() {
    let cfg = json!({ "command": "x" });
    let c = caller("pwsh.exe", None);
    assert_eq!(
        plan(&c, &cfg, &fields()).unwrap().timeout,
        Duration::from_secs(30)
    );
    let quick = Fields {
        quick: true,
        ..fields()
    };
    assert_eq!(
        plan(&c, &cfg, &quick).unwrap().timeout,
        Duration::from_secs(8)
    );
}

#[test]
fn a_command_that_is_not_text_is_its_string() {
    // `[string]$Cfg.command`
    let p = plan(
        &caller("pwsh.exe", None),
        &json!({ "command": 5 }),
        &fields(),
    )
    .unwrap();
    assert_eq!(decoded(&p.args[3]), "5");
}

fn spawn_plan(exe: &str, args: &[&str], env: &[(&str, Option<&str>)], secs: u64) -> CommandPlan {
    CommandPlan {
        exe: PathBuf::from(exe),
        args: args.iter().map(|s| s.to_string()).collect(),
        env: env
            .iter()
            .map(|(k, v)| (k.to_string(), v.map(str::to_string)))
            .collect(),
        timeout: Duration::from_secs(secs),
    }
}

#[cfg(windows)]
fn exit_with(code: &str) -> CommandPlan {
    spawn_plan("cmd", &["/c", &format!("exit {code}")], &[], 30)
}

#[cfg(not(windows))]
fn exit_with(code: &str) -> CommandPlan {
    spawn_plan("sh", &["-c", &format!("exit {code}")], &[], 30)
}

#[test]
fn the_exit_code_comes_back() {
    assert_eq!(run(&exit_with("3"), Flavour::Core), Ok(3));
    assert_eq!(run(&exit_with("0"), Flavour::Desktop), Ok(0));
}

#[test]
fn a_command_that_will_not_start_says_why() {
    let p = spawn_plan("chatq-send-no-such-exe", &[], &[], 30);
    let e = run(&p, Flavour::Core).unwrap_err();
    assert!(!e.is_empty());
}

/// Past its limit the process is stopped and the words are PowerShell's.
#[test]
fn a_command_past_its_limit_is_stopped() {
    #[cfg(windows)]
    let p = spawn_plan("cmd", &["/c", "ping -n 60 127.0.0.1 >nul"], &[], 1);
    #[cfg(not(windows))]
    let p = spawn_plan("sh", &["-c", "sleep 60"], &[], 1);
    let t = Instant::now();
    assert_eq!(run(&p, Flavour::Core), Err("stopped after 1 s".to_string()));
    assert!(
        t.elapsed() < Duration::from_secs(20),
        "it did not wait out the sleep"
    );
}

/// The delta reaches the child: a value the plan sets is the one it reads.
#[test]
fn the_environment_reaches_the_child() {
    #[cfg(windows)]
    let p = spawn_plan(
        "cmd",
        &["/c", "exit %CHATQ_PRIORITY%"],
        &[("CHATQ_PRIORITY", Some("5"))],
        30,
    );
    #[cfg(not(windows))]
    let p = spawn_plan(
        "sh",
        &["-c", "exit $CHATQ_PRIORITY"],
        &[("CHATQ_PRIORITY", Some("5"))],
        30,
    );
    assert_eq!(run(&p, Flavour::Core), Ok(5));
}

/// A chatty command cannot fill a pipe and hang: its output is drained.
#[test]
fn a_chatty_command_does_not_hang() {
    #[cfg(windows)]
    let p = spawn_plan(
        "cmd",
        &[
            "/c",
            "for /l %i in (1,1,20000) do @echo xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
        ],
        &[],
        30,
    );
    #[cfg(not(windows))]
    let p = spawn_plan("sh", &["-c", "yes | head -c 2000000"], &[], 30);
    assert_eq!(run(&p, Flavour::Core), Ok(0));
}

/// The text is data, never code: `&`, `%PATH%` and Hangul arrive as they are.
#[cfg(windows)]
#[test]
fn the_text_reaches_the_command_verbatim() {
    let cfg = json!({
        "command": "if ($env:CHATQ_TEXT -ceq 'a & b %PATH% \u{D55C}\u{AE00}') { exit 7 } else { exit 1 }"
    });
    let f = Fields {
        text: "a & b %PATH% \u{D55C}\u{AE00}",
        ..fields()
    };
    let p = plan(&caller("powershell.exe", None), &cfg, &f).unwrap();
    assert_eq!(value(&p, "CHATQ_TEXT"), Some(f.text));
    assert_eq!(run(&p, Flavour::Desktop), Ok(7));
}
