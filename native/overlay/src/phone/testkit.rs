// What every kind's vector test shares: native/vectors/phone-setup.json read
// once, and kit/testkit.rs's runner on it; and a model that has read a form,
// for the window's tests.

use super::model::{Answer, Msg, State, update};
use crate::kit::testkit;
use serde_json::{Value, json};
use std::sync::OnceLock;

fn file() -> &'static Value {
    static FILE: OnceLock<Value> = OnceLock::new();
    FILE.get_or_init(|| testkit::load("phone-setup"))
}

/// Runs `port` on each case of `kind`; returns how many ran.
pub fn check(kind: &str, port: impl Fn(&Value) -> Value) -> usize {
    testkit::check(file(), kind, port)
}

/// A model opened and past its first read: the form of a phone with a key and
/// two events, nothing unsaved, on the Connections tab.
pub fn read_state() -> State {
    let now = chrono::Utc::now();
    let mut s = State::new();
    update(&mut s, Msg::Open, now);
    let form = json!({
        "hasKey": true, "device": "", "deviceName": "", "devices": [],
        "allEvents": ["done", "failed"], "events": ["done"],
        "quiet": "5", "present": false, "live": true, "toast": true,
        "replyOn": false, "replyFresh": false, "trustJoin": false,
        "permit": false, "permitWait": 10, "ask": true,
        "full": true, "compose": true, "listen": false, "tunnel": "pc",
        "hasTopic": false, "hasToken": false, "server": "", "command": "",
        "commandLinks": false, "usage": true, "usageAt": "90", "reset": true,
        "tasks": true, "taskMin": "30",
        "quietHours": false, "from": "00:00", "to": "07:00",
        "urgent": ["failed"], "say": [], "sayEvents": ["done", "test"]
    });
    let reply = json!({"linkChannel": false, "phoneChannel": false, "paired": false,
        "pairId": null, "until": null, "trusted": false, "qr": false,
        "status": "not paired", "candidates": []});
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 1,
            answer: Answer::good(json!({"form": form, "reply": reply})),
        },
        now,
    );
    s
}
