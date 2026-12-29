//! Send-ChatqAlert end to end (spec 4.1, 5.1): the sender over a scripted
//! transport and a fake world. Each expectation is written from the
//! PowerShell function and its step number, not from this port's output.

use super::*;
use crate::testing::{Fake, Scripted, utc};
use chatq_core::culture::Culture;
use serde_json::json;
use std::cell::RefCell;
use std::fs;
use std::time::Duration;

const KEY: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";
const JOIN: &str = "joinjoaomgcd";

/// A data folder, a config, a scripted transport, a fake world and the carry.
struct Fix {
    root: PathBuf,
    paths: Paths,
    env: Fake,
    tr: Scripted,
    culture: Culture,
    caller: Caller,
    carry: Carry,
    logged: RefCell<Vec<String>>,
}

impl Fix {
    fn new(name: &str, cfg: Value) -> Fix {
        let root =
            std::env::temp_dir().join(format!("chatq-send-alert-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("data")).unwrap();
        let paths = Paths::new(root.to_str().unwrap());
        fs::write(paths.config(), cfg.to_string()).unwrap();
        Fix {
            root,
            paths,
            env: Fake::default(),
            tr: Scripted::default(),
            culture: Culture::invariant(),
            caller: Caller {
                kind: CallerKind::Cli,
                ps: PathBuf::from("pwsh.exe"),
                job_tag: None,
            },
            carry: Carry::default(),
            logged: RefCell::default(),
        }
    }

    fn send(&mut self, a: &Alert) -> Outcome {
        let log = |s: &str| self.logged.borrow_mut().push(s.to_string());
        let s = Sender {
            paths: &self.paths,
            caller: &self.caller,
            transport: &self.tr,
            env: &self.env,
            fl: Flavour::Core,
            culture: &self.culture,
            log: &log,
        };
        s.send(&mut self.carry, a)
    }
}

impl Drop for Fix {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn join_on() -> Value {
    json!({ "apiKey": { "value": "KEY", "protected": false }, "device": "Pixel" })
}

fn ntfy_on(server: &str) -> Value {
    json!({ "topic": { "value": "my-topic", "protected": false }, "server": server })
}

fn reply_on(more: Value) -> Value {
    let mut rp = json!({
        "on": true,
        "topic": { "value": "topic-one", "protected": false },
        "key": { "value": KEY, "protected": false },
    });
    for (k, v) in more.as_object().unwrap() {
        rp[k] = v.clone();
    }
    rp
}

fn job() -> Value {
    json!({
        "seq": 7, "sessionId": "0123456789abcdefXYZ", "title": "fix the build",
        "state": "done", "provider": "claude",
    })
}

fn done(text: &str) -> Alert {
    Alert::new("done", text, 1)
}

fn lines(o: &Outcome) -> Vec<&str> {
    o.report.iter().map(String::as_str).collect()
}

// ---- the early exits of 4.1, with and without commandLinks

#[test]
fn no_phone_channel_leaves_the_toast_and_says_so() {
    let mut f = Fix::new("nophone", json!({}));
    let o = f.send(&done("all done"));
    assert!(!o.sent);
    assert_eq!(lines(&o), ["toast: shown"]);
    assert_eq!(o.last_error.as_deref(), Some(held::NO_PHONE));
    assert_eq!(f.env.toasts.borrow().len(), 1);
    assert!(f.tr.calls().is_empty());
    // alerts.log has the line whatever happens next
    let log = fs::read_to_string(f.paths.log_dir().join("alerts.log")).unwrap();
    assert!(log.ends_with("\tdone\tall done\n"), "{log}");
}

#[test]
fn the_command_runs_once_on_an_alert_that_stops_short_with_or_without_links() {
    for links in [false, true] {
        let mut f = Fix::new(
            "short",
            json!({
                "command": "x", "commandLinks": links,
                "join": join_on(), "phoneEvents": ["failed"],
            }),
        );
        let o = f.send(&done("t"));
        assert!(!o.sent);
        assert_eq!(f.env.commands.borrow().len(), 1, "links {links}");
        assert_eq!(
            lines(&o),
            [
                "toast: shown",
                // without links the command ran before the phone's checks, with
                // them it runs on the way out
                if links {
                    "phone: skipped - done is not among the phone's events"
                } else {
                    "command: ran"
                },
                if links {
                    "command: ran"
                } else {
                    "phone: skipped - done is not among the phone's events"
                },
            ],
            "links {links}"
        );
        assert_eq!(
            o.last_error.as_deref(),
            Some("the phone gets no 'done' alerts (chatnotify -Events)")
        );
    }
}

#[test]
fn a_command_that_fails_is_reported_with_its_words() {
    let mut f = Fix::new("cmdfail", json!({ "command": "x" }));
    *f.env.command_result.borrow_mut() = Ok(2);
    assert!(lines(&f.send(&done("t"))).contains(&"command: exit 2"));
    *f.env.command_result.borrow_mut() = Err("stopped after 30 s".into());
    assert!(lines(&f.send(&done("t"))).contains(&"command: stopped after 30 s"));
}

#[test]
fn present_at_the_pc_skips_the_phone_unless_loud() {
    let mut f = Fix::new("present", json!({ "join": join_on() }));
    f.env.idle.set(Some(10.0));
    let o = f.send(&done("t"));
    assert!(!o.sent);
    assert_eq!(
        lines(&o),
        ["toast: shown", "phone: skipped - you are at the PC"]
    );
    assert_eq!(o.last_error.as_deref(), Some(held::AT_THE_PC));
    assert!(f.tr.calls().is_empty());
    let o = f.send(&Alert {
        loud: true,
        ..done("t")
    });
    assert!(o.sent);
    assert_eq!(f.tr.to(JOIN).len(), 1);
}

#[test]
fn the_command_with_links_waits_for_the_phone_when_present() {
    let mut f = Fix::new(
        "presentcmd",
        json!({ "command": "x", "commandLinks": true }),
    );
    f.env.idle.set(Some(10.0));
    let o = f.send(&done("t"));
    // the command is the phone channel; present, it runs linkless on the way out
    assert_eq!(f.env.commands.borrow().len(), 1);
    assert_eq!(
        lines(&o),
        [
            "toast: shown",
            "phone: skipped - you are at the PC",
            "command: ran"
        ]
    );
}

// ---- the toast

#[test]
fn toast_off_character_view_and_a_toast_that_fails() {
    let mut f = Fix::new("toast-off", json!({ "toast": false }));
    let o = f.send(&done("t"));
    assert!(o.report.is_empty());
    assert!(f.env.toasts.borrow().is_empty());

    let mut f = Fix::new("toast-cv", json!({}));
    f.env.character_view.set(Some(true));
    let o = f.send(&done("t"));
    assert_eq!(lines(&o), ["toast: character view"]);
    assert!(f.env.toasts.borrow().is_empty());

    let mut f = Fix::new("toast-err", json!({}));
    *f.env.toast_result.borrow_mut() = Err("no answer in 5 s".into());
    assert_eq!(lines(&f.send(&done("t"))), ["toast: no answer in 5 s"]);
}

#[test]
fn the_toast_body_is_the_toast_text_when_one_is_given() {
    let mut f = Fix::new("toast-text", json!({}));
    f.send(&Alert {
        toast_text: Some("short".into()),
        ..done("a long text for the phone")
    });
    let t = f.env.toasts.borrow();
    assert_eq!(t.len(), 1);
    assert!(
        t[0].1.contains("short") && !t[0].1.contains("long text"),
        "{:?}",
        t[0]
    );
}

// ---- holds

fn quiet() -> Value {
    json!({ "from": "22:00", "to": "07:00" })
}

#[test]
fn quiet_hours_hold_the_alert_and_the_line_needs_a_report() {
    let mut f = Fix::new("held", json!({ "join": join_on(), "quietHours": quiet() }));
    let o = f.send(&done("t"));
    assert!(!o.sent);
    assert_eq!(
        lines(&o),
        ["toast: shown", "phone: held - quiet hours until 07:00"]
    );
    assert_eq!(
        o.last_error.as_deref(),
        Some("quiet hours - held until 07:00")
    );
    assert!(f.tr.calls().is_empty());
    assert_eq!(
        fs::read_to_string(f.paths.held()).unwrap().lines().count(),
        1
    );

    // toast off: the report is empty, so the held line is not added (4.1
    // step 12), though the error still is
    let mut f = Fix::new(
        "held-quiet",
        json!({ "toast": false, "join": join_on(), "quietHours": quiet() }),
    );
    let o = f.send(&done("t"));
    assert!(o.report.is_empty());
    assert_eq!(
        o.last_error.as_deref(),
        Some("quiet hours - held until 07:00")
    );
}

#[test]
fn a_loud_alert_is_not_held() {
    let mut f = Fix::new(
        "held-loud",
        json!({ "join": join_on(), "quietHours": quiet() }),
    );
    let o = f.send(&Alert {
        loud: true,
        ..done("t")
    });
    assert!(o.sent);
}

#[test]
fn a_hold_that_cannot_be_written_is_sent() {
    let mut f = Fix::new(
        "held-unwritten",
        json!({ "join": join_on(), "quietHours": quiet() }),
    );
    // a folder where held.jsonl should be
    fs::create_dir_all(f.paths.held()).unwrap();
    let o = f.send(&done("t"));
    assert!(o.sent, "{o:?}");
    assert!(lines(&o).contains(&"phone: could not hold (quiet hours) - sent"));
}

/// Step 2: what quiet hours held goes ahead of the next alert once the
/// window is over, and not ahead of a quick one.
#[test]
fn a_held_summary_goes_ahead_of_the_next_alert_but_not_a_quick_one() {
    let mut f = Fix::new(
        "summary",
        json!({ "join": join_on(), "quietHours": quiet() }),
    );
    f.send(&done("one"));
    f.send(&done("two"));
    assert!(f.tr.calls().is_empty());
    // 08:00 in Seoul
    f.env.now.set(utc("2026-10-15T23:00:00Z"));
    let quick = f.send(&Alert {
        quick: true,
        ..done("three")
    });
    assert!(quick.sent);
    assert_eq!(f.tr.to(JOIN).len(), 1);
    let o = f.send(&done("four"));
    assert!(o.sent);
    // the summary, then the alert
    let calls = f.tr.to(JOIN);
    assert_eq!(calls.len(), 3);
    assert!(
        calls[1].url.contains("2%20alerts") || calls[1].url.contains("held"),
        "{}",
        calls[1].url
    );
    assert!(calls[2].url.contains("four"));
}

// ---- the channels

#[test]
fn join_and_ntfy_both_and_join_failing() {
    let mut f = Fix::new(
        "both",
        json!({ "join": join_on(), "ntfy": ntfy_on("https://n.example") }),
    );
    f.tr.fail(Some(JOIN), "the connection was refused");
    f.tr.fail(Some(JOIN), "the connection was refused");
    f.tr.fail(Some(JOIN), "the connection was refused");
    let o = f.send(&done("t"));
    assert!(o.sent);
    assert_eq!(
        lines(&o),
        [
            "toast: shown",
            "join: the connection was refused",
            "ntfy: sent"
        ]
    );
    // PowerShell never clears it once a channel set it
    assert_eq!(
        o.last_error.as_deref(),
        Some("join: the connection was refused")
    );
    assert_eq!(f.tr.to(JOIN).len(), 3);
    assert_eq!(f.tr.to("n.example").len(), 1);
    assert_eq!(
        *f.env.sleeps.borrow(),
        [Duration::from_secs(2), Duration::from_secs(4)]
    );
}

#[test]
fn a_join_refusal_is_its_error_message() {
    let mut f = Fix::new("refused", json!({ "join": join_on() }));
    f.tr.reply(
        Some(JOIN),
        r#"{"success":false,"errorMessage":"Device not found"}"#,
    );
    let o = f.send(&done("t"));
    assert!(!o.sent);
    assert_eq!(o.last_error.as_deref(), Some("join: Device not found"));
    assert_eq!(f.tr.to(JOIN).len(), 1);
}

#[test]
fn quick_runs_no_command_and_asks_each_channel_once_in_8_seconds() {
    let mut f = Fix::new(
        "quick",
        json!({ "command": "x", "join": join_on(), "ntfy": ntfy_on("https://n.example") }),
    );
    f.tr.fail(Some(JOIN), "x");
    let o = f.send(&Alert {
        quick: true,
        ..done("t")
    });
    assert!(f.env.commands.borrow().is_empty());
    assert!(o.sent);
    let calls = f.tr.calls();
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().all(|c| c.timeout == Duration::from_secs(8)));
    assert!(f.env.sleeps.borrow().is_empty());
}

#[test]
fn the_command_as_a_channel_carries_the_link_and_says_why_it_failed() {
    let mut f = Fix::new(
        "cmdchan",
        json!({ "command": "x", "commandLinks": true, "reply": reply_on(json!({})) }),
    );
    let j = job();
    let o = f.send(&Alert {
        job: Some(j),
        ..done("t")
    });
    assert!(o.sent, "{o:?}");
    assert_eq!(lines(&o), ["toast: shown", "command: sent"]);
    let plans = f.env.commands.borrow();
    assert_eq!(plans.len(), 1);
    let link = plans[0]
        .env
        .iter()
        .find(|(k, _)| k == "CHATQ_LINK")
        .and_then(|(_, v)| v.clone())
        .unwrap();
    assert!(link.contains('#'), "{link}");
    drop(plans);

    *f.env.command_result.borrow_mut() = Ok(1);
    let o = f.send(&done("t"));
    assert!(!o.sent);
    assert_eq!(o.last_error.as_deref(), Some("command: exit 1"));
}

#[test]
fn a_job_in_a_worktree_adds_its_branch_to_the_text() {
    let mut f = Fix::new("worktree", json!({ "join": join_on() }));
    let mut j = job();
    j["worktree"] = json!({ "branch": "feature/x" });
    f.send(&Alert {
        job: Some(j),
        ..done("built")
    });
    let url = f.tr.to(JOIN)[0].url.clone();
    assert!(url.contains("branch%20feature%2Fx"), "{url}");
}

#[test]
fn hangul_over_joins_limit_still_goes_in_a_url_that_fits() {
    let mut f = Fix::new("hangul", json!({ "join": join_on() }));
    let text = "\u{D55C}\u{AE00}".repeat(600);
    let o = f.send(&done(&text));
    assert!(o.sent);
    let url = f.tr.to(JOIN)[0].url.clone();
    assert!(url.len() <= 1900, "{}", url.len());
}

// ---- links, registration, pairing

#[test]
fn an_answerable_done_registers_and_the_push_carries_the_link() {
    let mut f = Fix::new(
        "link",
        json!({ "join": join_on(), "reply": reply_on(json!({})) }),
    );
    let o = f.send(&Alert {
        job: Some(job()),
        ..done("t")
    });
    assert!(o.sent, "{o:?}");
    let aid = o.last_aid.clone().expect("an alert id");
    let url = f.tr.to(JOIN)[0].url.clone();
    assert!(url.contains("&url="), "{url}");
    assert!(url.contains(&aid), "{url}");
    assert!(url.ends_with("&dismissOnTouch=true"));
    // the registry holds it, the window is open, and the watcher is alive
    let reg = fs::read_to_string(f.paths.replies()).unwrap();
    assert!(reg.contains(&aid));
    assert_eq!(f.env.starts.get(), 0);
}

/// Step 20: nobody listening, a CLI or the host starts a watcher; a watcher
/// that sent it is the listener.
#[test]
fn a_watcher_is_started_only_by_a_caller_that_is_not_one() {
    let cfg = json!({ "join": join_on(), "reply": reply_on(json!({})) });
    let mut f = Fix::new("start", cfg.clone());
    f.env.watcher_alive.set(false);
    f.send(&Alert {
        job: Some(job()),
        ..done("t")
    });
    assert_eq!(f.env.starts.get(), 1);

    let mut f = Fix::new("start-watcher", cfg.clone());
    f.env.watcher_alive.set(false);
    f.caller.kind = CallerKind::Watcher;
    f.send(&Alert {
        job: Some(job()),
        ..done("t")
    });
    assert_eq!(f.env.starts.get(), 0);

    // an alert with no link opens no window and starts nothing
    let mut f = Fix::new("start-nolink", cfg);
    f.env.watcher_alive.set(false);
    f.send(&Alert {
        no_reply: true,
        job: Some(job()),
        ..done("t")
    });
    assert_eq!(f.env.starts.get(), 0);
}

#[test]
fn no_reply_makes_no_link_and_no_registry_entry() {
    let mut f = Fix::new(
        "noreply",
        json!({ "join": join_on(), "reply": reply_on(json!({})) }),
    );
    let o = f.send(&Alert {
        no_reply: true,
        job: Some(job()),
        ..done("t")
    });
    assert!(o.sent);
    assert!(o.last_aid.is_none());
    assert!(!f.tr.to(JOIN)[0].url.contains("&url="));
    assert!(!f.paths.replies().exists());
}

#[test]
fn whole_answers_are_not_sent_for_a_chat_with_no_answer() {
    for full in [true, false] {
        let mut f = Fix::new(
            "full",
            json!({ "join": join_on(), "reply": reply_on(json!({ "full": full })) }),
        );
        let o = f.send(&Alert {
            job: Some(job()),
            ..done("t")
        });
        assert!(o.sent);
        // no transcript, so nothing on the down topic; the link has no f=1
        assert!(f.tr.to("topic-one").is_empty(), "full {full}");
        assert!(!f.tr.to(JOIN)[0].url.contains("f%3D1"), "full {full}");
    }
}

#[test]
fn a_soon_usage_alert_carries_its_send_now_button() {
    let mut f = Fix::new(
        "soon",
        json!({
            "ntfy": ntfy_on("https://n.example"),
            "reply": reply_on(json!({ "server": "https://reply.example" })),
        }),
    );
    let o = f.send(&Alert {
        usage_kind: Some("soon".into()),
        ..Alert::new("usage", "Claude 5h resets soon", 0)
    });
    assert!(o.sent, "{o:?}");
    let body: Value = serde_json::from_str(&f.tr.to("n.example")[0].text()).unwrap();
    assert_eq!(body["actions"][0]["label"], "Send now");
    assert!(
        body["actions"][0]["url"]
            .as_str()
            .unwrap()
            .ends_with("&do=wake")
    );
    // the registry entry knows what it is for
    let reg = fs::read_to_string(f.paths.replies()).unwrap();
    assert!(reg.contains("soon"), "{reg}");
}

#[test]
fn a_pairing_link_never_goes_over_http_ntfy() {
    let pair = Alert {
        pair_link: Some("https://r.example/p.html#v=2&a=1".into()),
        ..Alert::new("pair", "scan to pair", 1)
    };
    let mut f = Fix::new(
        "pair",
        json!({ "join": join_on(), "ntfy": ntfy_on("http://n.local") }),
    );
    let o = f.send(&pair);
    assert!(o.sent);
    assert_eq!(
        lines(&o),
        [
            "toast: shown",
            "join: sent",
            "ntfy: skipped - not https, so the pairing link cannot go that way"
        ]
    );
    assert_eq!(o.last_pair_via, ["join"]);
    assert!(f.tr.to("n.local").is_empty());
    assert!(
        f.tr.to(JOIN)[0]
            .url
            .contains("&url=https%3A%2F%2Fr.example")
    );
    assert!(o.last_aid.is_none());

    let mut f = Fix::new(
        "pair-ntfy-only",
        json!({ "ntfy": ntfy_on("http://n.local") }),
    );
    let o = f.send(&pair);
    assert!(!o.sent);
    assert!(o.last_pair_via.is_empty());
    assert_eq!(
        o.last_error.as_deref(),
        Some("ntfy: not https - the pairing link cannot go that way")
    );
}

#[test]
fn a_permission_request_without_a_registry_entry_is_not_sent() {
    // replies are off, so there is no entry to answer against
    let mut f = Fix::new("permit", json!({ "join": join_on() }));
    let o = f.send(&Alert {
        permit: Some(Default::default()),
        ..Alert::new("permission", "may I", 2)
    });
    assert!(!o.sent);
    assert_eq!(
        o.last_error.as_deref(),
        Some("the permission request could not be registered")
    );
    assert!(lines(&o).contains(&"phone: skipped - the permission request could not be registered"));
    assert!(f.tr.calls().is_empty());
}

/// Step 12's empty-report rule on ntfy's buttons: with the toast off the
/// report is empty, so the line is not added, and with it on it is.
#[test]
fn buttons_over_8000_bytes_are_left_out_and_said_so_only_in_a_report() {
    let long = "x".repeat(9000);
    let mut j = job();
    j["state"] = json!("failed");
    for toast in [true, false] {
        let mut f = Fix::new(
            "buttons",
            json!({
                "toast": toast,
                "ntfy": ntfy_on("https://n.example"),
                "reply": reply_on(json!({})),
            }),
        );
        let o = f.send(&Alert {
            job: Some(j.clone()),
            ..Alert::new("failed", &long, 1)
        });
        assert!(o.sent, "{o:?}");
        let body: Value = serde_json::from_str(&f.tr.to("n.example")[0].text()).unwrap();
        assert!(body.get("actions").is_none());
        let said = lines(&o)
            .iter()
            .any(|l| l.starts_with("ntfy: buttons left out"));
        assert_eq!(said, toast);
    }
}

#[test]
fn a_footer_is_added_to_the_phones_text_and_not_to_a_reply() {
    let mut f = Fix::new("footer", json!({ "join": join_on() }));
    *f.env.footer.borrow_mut() = Some(Some("Claude 5h 40%".into()));
    f.send(&done("built"));
    assert!(f.tr.to(JOIN)[0].url.contains("built%0AClaude%205h%2040%25"));
    f.send(&Alert::new("reply", "ok", 1));
    assert!(!f.tr.to(JOIN)[1].url.contains("Claude%205h"));
}

#[test]
fn a_bad_config_never_panics() {
    let mut f = Fix::new("badcfg", json!({}));
    fs::write(f.paths.config(), "{ not json").unwrap();
    let o = f.send(&done("t"));
    assert!(!o.sent);
}

/// A chat of your own waiting on a question sends the question alone on the
/// down topic (no transcript needed), so the topic's URL shows which server
/// the alert chose.
fn down_url(name: &str, server: Option<&str>, seam: Option<&str>) -> String {
    let mut more = json!({});
    if let Some(s) = server {
        more["server"] = json!(s);
    }
    let mut f = Fix::new(name, json!({ "join": join_on(), "reply": reply_on(more) }));
    *f.env.reply_server.borrow_mut() = seam.map(str::to_string);
    *f.env.ask.borrow_mut() = Some(json!({ "q": "which one?" }));
    let mut j = job();
    j["path"] = json!("chat.jsonl");
    let o = f.send(&Alert {
        job: Some(j),
        ..Alert::new("needs input", "t", 1)
    });
    assert!(o.sent, "{o:?}");
    // the down topic's requests are the text/plain ones
    let down: Vec<_> =
        f.tr.calls()
            .into_iter()
            .filter(|c| c.content_type.as_deref() == Some("text/plain"))
            .collect();
    assert_eq!(down.len(), 1, "{:?}", f.tr.calls());
    down[0].url.clone()
}

/// $script:ChatqReplyServer, which the `ntfyBase` seam sets, is the down
/// topic's server when config names none, and only then.
#[test]
fn the_down_topic_goes_to_the_seams_server_only_when_config_names_none() {
    let plain = down_url("down-plain", None, None);
    assert!(plain.starts_with("https://ntfy.sh/"), "{plain}");
    let seam = down_url("down-seam", None, Some("http://127.0.0.1:9"));
    assert!(seam.starts_with("http://127.0.0.1:9/"), "{seam}");
    // a server in config wins over the seam
    let named = down_url(
        "down-named",
        Some("https://n.example/"),
        Some("http://127.0.0.1:9"),
    );
    assert!(named.starts_with("https://n.example/"), "{named}");
}

/// Write-ChatqAlertResult: the watcher's alerts leave a line on outbox.log,
/// sent, failed or stopped short; none from another caller or with no phone
/// channel.
#[test]
fn the_watchers_alerts_leave_their_result_on_outbox_log() {
    let read = |f: &Fix| {
        fs::read_to_string(f.paths.log_dir().join("outbox.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split_once("  ").unwrap().1.to_string())
            .collect::<Vec<_>>()
    };
    let cfg = json!({ "join": join_on(), "phoneEvents": ["done"] });
    let about = |ev: &str| Alert {
        job: Some(job()),
        ..Alert::new(ev, "t", 1)
    };
    let mut f = Fix::new("result", cfg.clone());
    f.caller.kind = CallerKind::Watcher;
    let o = f.send(&about("done"));
    f.send(&about("started"));
    let got = read(&f);
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got[0].starts_with("done \""), "{got:?}");
    let word = if o.sent { "sent" } else { "not sent" };
    assert!(
        got[0].ends_with(&format!("\" {word} - {}", o.report.join(", "))),
        "{got:?}"
    );
    assert!(
        got[1].ends_with(
            "\" not sent - toast: shown, phone: skipped - started is not among the phone's events"
        ),
        "{got:?}"
    );

    // held for quiet hours with the toast off: the report is empty, the line
    // says why all the same
    let mut f = Fix::new(
        "result-held",
        json!({ "toast": false, "join": join_on(), "quietHours": quiet() }),
    );
    f.caller.kind = CallerKind::Watcher;
    let o = f.send(&about("done"));
    assert!(o.report.is_empty(), "{o:?}");
    let got = read(&f);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].ends_with("\" not sent - phone: quiet hours - held until 07:00"),
        "{got:?}"
    );

    let mut f = Fix::new("result-cli", cfg);
    f.send(&about("done"));
    assert!(read(&f).is_empty());

    let mut f = Fix::new("result-nophone", json!({}));
    f.caller.kind = CallerKind::Watcher;
    f.send(&about("done"));
    assert!(read(&f).is_empty());
}

/// The test alert's link says `e=test` and names no job, and it takes no
/// notification's place.
#[test]
fn a_test_alert_links_to_no_job_and_replaces_nothing() {
    let mut f = Fix::new(
        "test-alert",
        json!({ "join": join_on(), "reply": reply_on(json!({})) }),
    );
    let mut a = Alert::new("test", "chatq reaches this device", 1);
    a.loud = true;
    assert!(f.send(&a).sent);
    let url = f.tr.to(JOIN)[0].url.clone();
    assert!(
        url.contains("%26e%3Dtest%26n%3D%26"),
        "no e=test link about no job"
    );
    assert!(url.contains("%26x%3D1"), "no link to answer");
    assert!(
        !url.contains("notificationId"),
        "it replaces a notification"
    );
}

fn env_of<'a>(p: &'a command::CommandPlan, name: &str) -> Option<&'a str> {
    p.env
        .iter()
        .find(|(k, _)| k == name)
        .and_then(|(_, v)| v.as_deref())
}

fn ntfy_body(f: &Fix) -> Value {
    serde_json::from_str(&f.tr.to("n.example")[0].text()).unwrap()
}

#[test]
fn join_and_ntfy_carry_the_one_link() {
    let mut f = Fix::new(
        "onelink",
        json!({
            "join": join_on(), "ntfy": ntfy_on("https://n.example"),
            "reply": reply_on(json!({})),
        }),
    );
    assert!(
        f.send(&Alert {
            job: Some(job()),
            ..done("t")
        })
        .sent
    );
    let click = ntfy_body(&f)["click"].as_str().unwrap().to_string();
    assert!(click.contains('#'), "{click}");
    let url = f.tr.to(JOIN)[0].url.clone();
    let want = format!("&url={}", crate::join::uri_part(&click));
    assert!(url.contains(&want), "{url}");
}

#[test]
fn ntfy_has_no_buttons_without_a_link_and_none_with_buttons_off() {
    let cfg = |more: Value| {
        let mut c = json!({ "ntfy": ntfy_on("https://n.example"), "reply": reply_on(json!({})) });
        for (k, v) in more.as_object().unwrap() {
            c[k] = v.clone();
        }
        c
    };
    let failed = || {
        let mut j = job();
        j["state"] = json!("failed");
        Alert {
            job: Some(j),
            ..Alert::new("failed", "t", 1)
        }
    };
    let mut f = Fix::new("btn-noreply", cfg(json!({})));
    assert!(
        f.send(&Alert {
            no_reply: true,
            ..failed()
        })
        .sent
    );
    let body = ntfy_body(&f);
    assert!(body.get("click").is_none(), "{body}");
    assert!(body.get("actions").is_none(), "{body}");

    let mut f = Fix::new("btn-off", cfg(json!({ "phoneButtons": false })));
    assert!(f.send(&failed()).sent);
    let body = ntfy_body(&f);
    assert!(body["click"].is_string(), "{body}");
    assert!(body.get("actions").is_none(), "{body}");
}

#[test]
fn at_the_pc_a_linked_command_gets_no_link_and_nothing_is_registered() {
    let mut f = Fix::new(
        "atpc-link",
        json!({ "command": "x", "commandLinks": true, "reply": reply_on(json!({})) }),
    );
    f.env.idle.set(Some(10.0));
    f.send(&Alert {
        job: Some(job()),
        ..done("t")
    });
    let plans = f.env.commands.borrow();
    assert_eq!(plans.len(), 1);
    assert_eq!(env_of(&plans[0], "CHATQ_LINK"), None);
    assert!(!f.paths.replies().exists());
}

#[test]
fn a_push_alone_that_fails_is_one_line_and_not_sent() {
    let mut f = Fix::new(
        "push-fails",
        json!({ "toast": false, "push": {
            "on": true,
            "key": { "value": "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw", "protected": false },
            "subs": [{
                "endpoint": "https://fcm.googleapis.com/fcm/send/one",
                "p256dh": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
                "auth": { "value": "BTBZMqHH6r4Tts7J_aSIgg", "protected": false },
                "name": "phone"
            }]
        } }),
    );
    for _ in 0..3 {
        f.tr.fail(Some("fcm"), "the request timed out");
    }
    let o = f.send(&done("t"));
    assert!(!o.sent);
    assert_eq!(
        lines(&o),
        ["push: fcm.googleapis.com: the request timed out"]
    );
}

#[test]
fn a_held_alert_registers_nothing_and_makes_no_link() {
    let mut f = Fix::new(
        "held-link",
        json!({ "join": join_on(), "reply": reply_on(json!({})), "quietHours": quiet() }),
    );
    let o = f.send(&Alert {
        job: Some(job()),
        ..done("t")
    });
    assert!(!o.sent);
    assert!(o.last_aid.is_none());
    assert!(!f.paths.replies().exists());
    assert!(f.tr.calls().is_empty());
}

#[test]
fn what_never_reaches_the_phone_is_not_held() {
    let mut f = Fix::new(
        "nohold-pc",
        json!({ "join": join_on(), "quietHours": quiet() }),
    );
    f.env.idle.set(Some(10.0));
    f.send(&done("t"));
    assert!(!f.paths.held().exists());

    let mut f = Fix::new(
        "nohold-event",
        json!({ "join": join_on(), "quietHours": quiet(), "phoneEvents": ["failed"] }),
    );
    f.send(&done("t"));
    assert!(!f.paths.held().exists());
}

#[test]
fn the_command_runs_in_quiet_hours_and_is_told_so() {
    let mut f = Fix::new(
        "quiet-cmd",
        json!({ "command": "x", "join": join_on(), "quietHours": quiet() }),
    );
    f.send(&done("t"));
    // 08:00 in Seoul
    f.env.now.set(utc("2026-10-15T23:00:00Z"));
    f.send(&Alert {
        quick: false,
        ..done("t")
    });
    let plans = f.env.commands.borrow();
    let quiet: Vec<Option<&str>> = plans.iter().map(|p| env_of(p, "CHATQ_QUIET")).collect();
    assert_eq!(quiet.first(), Some(&Some("1")));
    assert_eq!(quiet.last(), Some(&Some("0")));
}

#[test]
fn an_urgent_alert_in_quiet_hours_is_not_read_aloud() {
    let mut j = job();
    j["state"] = json!("failed");
    let mut join = join_on();
    join["say"] = json!(["failed"]);
    let mut f = Fix::new("quiet-say", json!({ "join": join, "quietHours": quiet() }));
    let failed = Alert {
        job: Some(j),
        ..Alert::new("failed", "t", 1)
    };
    assert!(f.send(&failed).sent);
    let url = f.tr.to(JOIN)[0].url.clone();
    assert!(!url.contains("&say="), "{url}");
    // and it is read aloud once they are over
    f.env.now.set(utc("2026-10-15T23:00:00Z"));
    f.send(&failed);
    let url = f.tr.to(JOIN).last().unwrap().url.clone();
    assert!(url.contains("&say="), "{url}");
}

#[test]
fn the_whole_answer_goes_down_first_and_the_link_says_so() {
    for down_fails in [false, true] {
        let mut f = Fix::new(
            "full-first",
            json!({
                "join": join_on(),
                "reply": reply_on(json!({ "server": "https://down.example" })),
            }),
        );
        let chat = f.root.join("chat.jsonl");
        fs::write(
            &chat,
            concat!(
                r#"{"type":"user","message":{"role":"user","content":"do it"}}"#,
                "\n",
                r#"{"type":"assistant","message":{"model":"m","content":[{"type":"text","text":"All done."}]}}"#,
                "\n",
            ),
        )
        .unwrap();
        if down_fails {
            for _ in 0..6 {
                f.tr.fail(Some("https://down.example/"), "the request timed out");
            }
        }
        let mut j = job();
        j["path"] = json!(chat.to_str().unwrap());
        let o = f.send(&Alert {
            job: Some(j),
            ..done("t")
        });
        assert!(o.sent, "{o:?}");
        let calls = f.tr.calls();
        assert!(
            calls[0].url.starts_with("https://down.example/"),
            "{calls:?}"
        );
        let push = calls.last().unwrap();
        assert!(push.url.contains(JOIN), "{calls:?}");
        assert_eq!(push.url.contains("%26f%3D1"), !down_fails, "{}", push.url);
        assert_eq!(push.url.contains("%26o%3D"), !down_fails, "{}", push.url);
    }
}

#[test]
fn a_full_hangul_card_goes_whole_in_a_join_url_that_fits() {
    let mut f = Fix::new(
        "bigcard",
        json!({ "join": join_on(), "reply": reply_on(json!({})) }),
    );
    // a card at its 600 bytes of UTF-8, Hangul all through
    let room = 600 - r#"{"v":1,"w":""}"#.len();
    let card = format!(
        r#"{{"v":1,"w":"{}{}"}}"#,
        "\u{D55C}".repeat(room / 3),
        "x".repeat(room % 3)
    );
    assert_eq!(card.len(), 600);
    let mut j = job();
    j["state"] = json!("running");
    let o = f.send(&Alert {
        permit: Some(Default::default()),
        card: Some(card.clone()),
        job: Some(j),
        ..Alert::new("permission", &"\u{D55C}\u{AE00} ".repeat(300), 2)
    });
    assert!(o.sent, "{o:?}");
    let url = f.tr.to(JOIN)[0].url.clone();
    assert!(url.len() <= 1900, "{}", url.len());
    let rest = url.split_once("%26r%3D").expect("no card in the link").1;
    let sealed = rest.split(['%', '&']).next().unwrap();
    assert!(sealed.len() <= 950, "{}", sealed.len());
    let master: Vec<u8> = (0..32).collect();
    assert_eq!(crate::seal::open_card(sealed, &master), Some(card));
}
