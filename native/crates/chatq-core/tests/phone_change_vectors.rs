//! What the setup window's Save changes, against the PowerShell that wrote
//! the answers: native/vectors/phone-setup.json, kind changeSet.
//! An input marked `declines` is one this
//! side hands back to PowerShell.

mod common;

use chatq_core::phonechange::{self, Changes, Stop};
use chatq_core::time::Flavour;
use common::Report;
use serde_json::{Map, Value, json};

/// The changes under Set-ChatqNotifyConfig's names, as the vector has them.
fn keys(c: &Changes) -> Value {
    let mut m = Map::new();
    let mut put = |k: &str, v: Option<Value>| {
        if let Some(v) = v {
            m.insert(k.to_string(), v);
        }
    };
    let text = |v: &Option<phonechange::Hidden>| v.as_ref().map(|h| json!(h.get()));
    let switch = |v: Option<bool>| v.map(|b| json!(if b { "on" } else { "off" }));
    put("ApiKey", text(&c.api_key));
    put("Device", c.device.as_ref().map(|v| json!(v)));
    put("DeviceName", c.device_name.as_ref().map(|v| json!(v)));
    put("Reply", switch(c.reply));
    put("Events", c.events.as_ref().map(|v| json!(v)));
    put("QuietMinutes", c.quiet_minutes.map(|v| json!(v)));
    put("WhilePresent", c.while_present.map(|v| json!(v)));
    put("LiveAlerts", c.live_alerts.map(|v| json!(v)));
    put("TrustJoin", c.trust_join.map(|v| json!(v)));
    put("Permit", switch(c.permit));
    put("PermitChats", switch(c.permit_chats));
    put("Ask", switch(c.ask));
    put("Toast", switch(c.toast));
    put("Ntfy", text(&c.ntfy_topic));
    put("NtfyServer", text(&c.ntfy_server));
    put("NtfyToken", text(&c.ntfy_token));
    put("Command", text(&c.command));
    put("CommandLinks", switch(c.command_links));
    put("FullText", c.full.map(|v| json!(v)));
    put("Compose", c.compose.map(|v| json!(v)));
    put(
        "Listen",
        c.listen.map(|b| json!(if b { "always" } else { "alerts" })),
    );
    put("Tunnel", text(&c.tunnel));
    put("Relay", text(&c.relay));
    put("UsageAlerts", c.usage_alerts.map(|v| json!(v)));
    put(
        "UsageAt",
        c.usage_at
            .as_ref()
            .map(|v| json!(v.iter().map(u32::to_string).collect::<Vec<_>>().join(","))),
    );
    put("UsageReset", c.usage_reset.map(|v| json!(v)));
    put("TaskAlerts", c.tasks.map(|v| json!(v)));
    put("TaskMinSeconds", c.task_min.map(|v| json!(v)));
    put("QuietHours", c.quiet_hours.as_ref().map(|v| json!(v)));
    put("Urgent", c.urgent.as_ref().map(|v| json!(v)));
    put("Say", c.say.as_ref().map(|v| json!(v)));
    Value::Object(m)
}

#[test]
fn change_set_vectors() {
    let mut report = Report::new("phone-setup.json changeSet");
    for case in common::load("phone-setup") {
        let i = &case.input;
        if i["kind"] != "changeSet" {
            continue;
        }
        for fl in case.flavours() {
            let theirs = match i["declines"].as_str() {
                Some("both") => true,
                Some("core") => fl == Flavour::Core,
                _ => false,
            };
            let paired = i["paired"].as_bool().expect("paired");
            let got = phonechange::change_set(&i["form"], &i["was"], paired, fl);
            let got = match got {
                // a number in other digits is refused in the form's own words
                Err(Stop::Theirs(_) | Stop::Refused { .. }) if theirs => {
                    report.pass();
                    continue;
                }
                got if theirs => {
                    report.fail(&case, fl, format!("to be declined, got {got:?}"));
                    continue;
                }
                Err(Stop::Theirs(why)) => {
                    report.fail(&case, fl, format!("declined: {why}"));
                    continue;
                }
                Err(Stop::Refused { code, error }) => json!({
                    "changes": {}, "code": code, "error": error,
                    "pair": false, "pairDefault": false,
                }),
                Ok(s) => json!({
                    "changes": keys(&s.changes), "code": null, "error": null,
                    "pair": s.pair, "pairDefault": s.pair_default,
                }),
            };
            report.check(&case, fl, &got);
        }
    }
    report.finish();
}

/// A save's secrets and addresses are in no `Debug`.
#[test]
fn debug_holds_no_secret() {
    let words = [
        "KEY-one",
        "topic-two",
        "token-three",
        "cmd-four",
        "relay-five",
    ];
    let form = json!({
        "key": words[0], "topic": words[1], "token": words[2], "command": words[3],
        "relay": "https://relay-five.example", "full": true, "quiet": "5",
        "replyOn": false,
    });
    let was = json!({"quiet": "5", "full": true});
    let s = phonechange::change_set(&form, &was, false, Flavour::Desktop).expect("a set");
    let p = phonechange::plan(&form, &was, false, false, Flavour::Desktop).expect("a plan");
    let text = format!("{s:?} {p:?}");
    assert!(text.contains("<redacted>"), "{text}");
    for w in words {
        assert!(!text.contains(w), "a secret in Debug");
    }
}
