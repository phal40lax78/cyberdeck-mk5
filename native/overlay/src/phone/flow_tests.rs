// The window's behaviour over time (spec 5 to 7), driven the way the shell
// will: messages in, effects out, no view, no process. The pure rules the
// vector pins are in model.rs's own tests.

use chatq_core::time::Instant;
use chrono::Duration;
use serde_json::{Value, json};

use super::model::*;

fn clock() -> Instant {
    parse_instant("2026-10-15T09:00:00Z").unwrap()
}

fn at(s: i64) -> Instant {
    clock() + Duration::seconds(s)
}

fn iso(s: i64) -> String {
    at(s).to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

fn form_json() -> Value {
    json!({
        "hasKey": true, "device": "aaaa1111", "deviceName": "Pixel 8", "devices": [],
        "allEvents": ["done", "failed", "question"], "events": ["done", "failed", "question"],
        "quiet": "5", "present": false, "live": true, "toast": true,
        "replyOn": false, "replyFresh": false, "trustJoin": false,
        "permit": false, "permitWait": 10, "ask": true,
        "full": true, "compose": true, "listen": false, "tunnel": "", "relay": "",
        "hasTopic": false, "hasToken": false, "server": "", "command": "",
        "commandLinks": false, "usage": true, "usageAt": "90", "reset": true,
        "tasks": true, "taskMin": "30",
        "quietHours": false, "from": "00:00", "to": "07:00",
        "urgent": ["failed"], "say": [], "sayEvents": ["done", "failed", "question", "test"]
    })
}

fn reply_json() -> Value {
    json!({"linkChannel": true, "phoneChannel": true, "paired": false, "pairId": null,
           "until": null, "trusted": false, "qr": false, "status": "not paired", "candidates": []})
}

fn with(mut v: Value, k: &str, x: Value) -> Value {
    v[k] = x;
    v
}

fn read_ok(form: Value, reply: Value) -> Answer {
    Answer::good(json!({"form": form, "reply": reply}))
}

fn ready_with(form: Value, reply: Value) -> State {
    let mut s = State::new();
    s.focused = true;
    update(&mut s, Msg::Open, clock());
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 1,
            answer: read_ok(form, reply),
        },
        clock(),
    );
    assert!(!s.reading_first);
    s
}

fn ready() -> State {
    ready_with(form_json(), reply_json())
}

fn ops_of(fx: &[Effect]) -> Vec<(Op, Value)> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::RunOp { op, input, .. } => Some((*op, input.0.clone())),
            _ => None,
        })
        .collect()
}

fn logs(fx: &[Effect]) -> Vec<String> {
    fx.iter()
        .filter_map(|e| match e {
            Effect::Log(l) => Some(l.clone()),
            _ => None,
        })
        .collect()
}

fn save_answer(form: Value, reply: Value, next: Value) -> Answer {
    Answer::good(json!({"nothing": false, "warn": null,
        "read": {"form": form, "reply": reply}, "next": next}))
}

/// A window with replies on and a pairing waiting until `until` seconds.
fn waiting(until: i64, cands: Value) -> State {
    let f = with(form_json(), "replyOn", json!(true));
    let f = with(f, "replyFresh", json!(false));
    let r = with(
        with(reply_json(), "pairId", json!("pairidabcd")),
        "until",
        json!(iso(until)),
    );
    let r = with(r, "candidates", cands);
    ready_with(f, r)
}

fn cand(id: &str, label: &str, code: &str) -> Value {
    json!({"id": id, "label": label, "code": code, "at": iso(-60)})
}

#[test]
fn esc_hides_bar_then_closes() {
    let mut s = ready();
    // clean: Esc closes at once
    let fx = update(&mut s, Msg::Key(Key::Esc), at(1));
    assert!(fx.contains(&Effect::Close));
    // dirty: the bar asks, Esc hides it, Esc asks again
    let mut s = ready();
    update(&mut s, Msg::AtPc(None), clock());
    let fx = update(&mut s, Msg::Key(Key::Esc), at(1));
    assert!(fx.contains(&Effect::ShowBar) && s.bar && !s.closing);
    update(&mut s, Msg::Key(Key::Esc), at(2));
    assert!(!s.bar && !s.closing);
    update(&mut s, Msg::CloseAsked, at(3));
    assert!(s.bar);
    let fx = update(&mut s, Msg::Click(Button::BarDiscard), at(4));
    assert!(fx.contains(&Effect::Close));
}

#[test]
fn the_bar_goes_when_the_form_is_clean_again() {
    let mut s = ready();
    update(&mut s, Msg::AtPc(None), clock());
    update(&mut s, Msg::CloseAsked, at(1));
    assert!(s.bar);
    update(&mut s, Msg::AtPc(Some("5".into())), at(2));
    assert!(!s.bar);
}

#[test]
fn ask_dirty_is_its_own() {
    let mut s = ready();
    let before = s.snapshot();
    update(&mut s, Msg::Flag(Flag::Ask, false), clock());
    assert_eq!(s.snapshot(), before);
    assert!(s.ask_dirty() && s.dirty() && s.save_enabled());
}

#[test]
fn reply_dirty_follows_the_box_and_the_file() {
    let mut s = ready();
    assert!(!s.reply_dirty());
    update(&mut s, Msg::Flag(Flag::Reply, true), clock());
    assert!(s.reply_dirty());
    // a first setup with a link channel: the ticked box is unsaved, so is an unticked one
    let mut f = ready_with(with(form_json(), "replyFresh", json!(true)), reply_json());
    assert!(f.form.reply && f.reply_dirty());
    update(&mut f, Msg::Flag(Flag::Reply, false), clock());
    assert!(f.reply_dirty());
}

#[test]
fn reply_status_overrides() {
    let mut s = ready_with(
        with(
            with(form_json(), "replyOn", json!(true)),
            "replyFresh",
            json!(false),
        ),
        with(reply_json(), "paired", json!(true)),
    );
    assert_eq!(s.reply_note(clock()).tone, Tone::Ok);
    // a pair job says so, whatever the file says
    update(&mut s, Msg::Click(Button::Pair), clock());
    let ans = save_answer(
        with(form_json(), "replyOn", json!(true)),
        with(reply_json(), "paired", json!(true)),
        json!({"pair": true, "ask": null, "askHeld": false}),
    );
    update(&mut s, Msg::OpDone(Op::Save, ans), at(1));
    assert_eq!(s.job.as_ref().map(|j| j.op), Some(Op::Pair));
    assert_eq!(s.reply_note(at(1)).text, "sending the pairing alert...");
}

#[test]
fn permit_ask_follow_reply_box() {
    let mut s = ready();
    assert!(!s.permit_enabled() && !s.ask_enabled());
    update(&mut s, Msg::Flag(Flag::Reply, true), clock());
    assert!(s.permit_enabled() && s.ask_enabled());
    update(&mut s, Msg::Flag(Flag::Reply, false), clock());
    assert!(!s.permit_enabled() && !s.ask_enabled());
}

#[test]
fn the_window_opens_on_connections() {
    let s = ready();
    assert_eq!(s.tab, Tab::Connections);
    // a fresh setup too
    let f = ready_with(fresh_form(), reply_json());
    assert_eq!(f.tab, Tab::Connections);
    assert_eq!(Tab::default(), Tab::Connections);
}

#[test]
fn a_tab_click_shows_it_and_the_steps_wrap() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Tab(Tab::Replies)), clock());
    assert_eq!(s.tab, Tab::Replies);
    update(&mut s, Msg::Click(Button::TabStep(1)), clock());
    assert_eq!(s.tab, Tab::Alerts);
    update(&mut s, Msg::Click(Button::TabStep(1)), clock());
    assert_eq!(s.tab, Tab::Connections, "past the last wraps to the first");
    update(&mut s, Msg::Click(Button::TabStep(-1)), clock());
    assert_eq!(s.tab, Tab::Alerts, "before the first wraps to the last");
    assert_eq!(
        Tab::ALL.map(|t| t.name()),
        ["Connections", "Replies", "Alerts"]
    );
}

#[test]
fn a_tab_stays_put_through_a_read_and_a_save() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Tab(Tab::Alerts)), clock());
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 2,
            answer: read_ok(form_json(), reply_json()),
        },
        at(1),
    );
    assert_eq!(s.tab, Tab::Alerts);
}

/// Each field is dirty on its own tab and no other (the strip's dots), and
/// the groups together say what the whole form says.
#[test]
fn a_change_dots_its_own_tab_only() {
    let t = |s: &State| Tab::ALL.map(|t| s.tab_dot(t));
    let mut s = ready();
    assert_eq!(t(&s), [Dot::None; 3]);

    update(&mut s, Msg::AtPc(None), clock());
    assert_eq!(t(&s), [Dot::None, Dot::None, Dot::Changed]);
    update(&mut s, Msg::AtPc(Some("5".into())), clock());
    assert_eq!(t(&s), [Dot::None; 3], "undone is clean again");

    update(&mut s, Msg::Flag(Flag::Full, false), clock());
    assert_eq!(t(&s), [Dot::None, Dot::Changed, Dot::None]);
    update(&mut s, Msg::Flag(Flag::Full, true), clock());
    update(&mut s, Msg::Flag(Flag::Listen, true), clock());
    assert_eq!(t(&s), [Dot::None, Dot::Changed, Dot::None]);
    update(&mut s, Msg::Flag(Flag::Listen, false), clock());

    update(
        &mut s,
        Msg::Text(Field::Topic, Typed("my-topic".into())),
        clock(),
    );
    assert_eq!(t(&s), [Dot::Changed, Dot::None, Dot::None]);
    update(&mut s, Msg::Text(Field::Key, Typed("k".into())), clock());
    assert_eq!(t(&s)[0], Dot::Changed);
    assert!(s.dirty());
}

/// Every field of the form is in exactly one tab: changing it makes that
/// tab, and only that tab, dirty (the reply box and the questions box count
/// for Replies, held against the file).
#[test]
fn every_field_is_in_exactly_one_tab() {
    type Edit = fn(&mut Form);
    let cases: [(&str, Tab, Edit); 29] = [
        ("key", Tab::Connections, |f| f.key.push('k')),
        ("topic", Tab::Connections, |f| f.topic.push('t')),
        ("server", Tab::Connections, |f| {
            f.server = "https://n".into()
        }),
        ("token", Tab::Connections, |f| f.token.push('t')),
        ("relay", Tab::Connections, |f| {
            f.relay = "https://r.example".into()
        }),
        ("command", Tab::Connections, |f| f.command.push('c')),
        ("command_links", Tab::Connections, |f| {
            f.command_links = !f.command_links
        }),
        ("reply", Tab::Replies, |f| f.reply = !f.reply),
        ("ask", Tab::Replies, |f| f.ask = !f.ask),
        ("permit", Tab::Replies, |f| f.permit = !f.permit),
        ("permit_chats", Tab::Replies, |f| {
            f.permit_chats = !f.permit_chats
        }),
        ("full", Tab::Replies, |f| f.full = !f.full),
        ("compose", Tab::Replies, |f| f.compose = !f.compose),
        ("trust_join", Tab::Replies, |f| f.trust_join = !f.trust_join),
        ("listen", Tab::Replies, |f| f.listen = !f.listen),
        ("tunnel", Tab::Replies, |f| f.tunnel.push('p')),
        ("events", Tab::Alerts, |f| {
            f.events.pop();
        }),
        ("say", Tab::Alerts, |f| f.say.push("done".into())),
        ("quiet", Tab::Alerts, |f| f.quiet.push('1')),
        ("present", Tab::Alerts, |f| f.present = !f.present),
        ("live", Tab::Alerts, |f| f.live = !f.live),
        ("toast", Tab::Alerts, |f| f.toast = !f.toast),
        ("usage", Tab::Alerts, |f| f.usage = !f.usage),
        ("usage_at", Tab::Alerts, |f| f.usage_at.push('1')),
        ("reset", Tab::Alerts, |f| f.reset = !f.reset),
        ("tasks", Tab::Alerts, |f| f.tasks = !f.tasks),
        ("task_min", Tab::Alerts, |f| f.task_min.push('1')),
        ("quiet_hours", Tab::Alerts, |f| {
            f.quiet_hours = !f.quiet_hours
        }),
        ("urgent", Tab::Alerts, |f| f.urgent.clear()),
    ];
    for (name, tab, edit) in cases {
        let mut s = ready();
        edit(&mut s.form);
        let dirty = Tab::ALL.map(|t| s.tab_dirty(t));
        let want = Tab::ALL.map(|t| t == tab);
        assert_eq!(dirty, want, "{name}");
    }
    // from and to sit with the quiet hours
    for edit in [(|f: &mut Form| f.from.push('1')) as Edit, |f: &mut Form| {
        f.to.push('1')
    }] {
        let mut s = ready();
        edit(&mut s.form);
        assert_eq!(
            Tab::ALL.map(|t| s.tab_dirty(t)),
            [false, false, true],
            "from and to"
        );
    }
}

/// A tab the form's saved state sits on has no dot: a typed-then-cleared
/// reply box and the reply file count for the Replies tab.
#[test]
fn the_reply_box_dots_the_replies_tab() {
    let mut s = ready();
    update(&mut s, Msg::Flag(Flag::Reply, true), clock());
    assert!(s.reply_dirty());
    assert_eq!(s.tab_dot(Tab::Replies), Dot::Changed);
    assert_eq!(s.tab_dot(Tab::Connections), Dot::None);
    let mut a = ready();
    update(&mut a, Msg::Flag(Flag::Ask, false), clock());
    assert!(a.ask_dirty());
    assert_eq!(a.tab_dot(Tab::Replies), Dot::Changed);
}

/// No dot while the first read is out: the form is not the user's yet.
#[test]
fn no_dot_before_the_first_read() {
    let mut s = State::new();
    update(&mut s, Msg::Open, clock());
    assert!(s.reading_first);
    assert_eq!(Tab::ALL.map(|t| s.tab_dot(t)), [Dot::None; 3]);
}

fn refuse(s: &mut State, code: &str) -> Vec<Effect> {
    update(s, Msg::Click(Button::Save), clock());
    update(s, Msg::OpDone(Op::Save, Answer::failed(code, "no")), at(1))
}

#[test]
fn a_refused_save_shows_the_tab_of_the_field_and_focuses_it() {
    let cases = [
        ("need-device", "DevicePanel", Tab::Connections),
        ("need-event", "EventsPanel", Tab::Alerts),
        ("bad-quiet", "AtPcPanel", Tab::Alerts),
        ("bad-usage", "UsageAtBox", Tab::Alerts),
        ("bad-task-min", "TaskMinBox", Tab::Alerts),
        ("bad-quiet-hours", "QuietFromBox", Tab::Alerts),
        ("ntfy-no-topic", "NtfyTopicBox", Tab::Connections),
        ("ntfy-https", "NtfyServerBox", Tab::Connections),
    ];
    for (code, id, tab) in cases {
        let mut s = ready();
        // the refusal brings the tab even from another one
        s.tab = Tab::Replies;
        update(&mut s, Msg::AtPc(None), clock());
        let fx = refuse(&mut s, code);
        assert!(fx.contains(&Effect::Focus(id)), "{code}: focus {id}");
        assert_eq!(s.tab, tab, "{code}");
        assert_eq!(s.tab_dot(tab), Dot::Error, "{code}: the tab's dot");
    }
}

/// The "Usage at" row: a box added, typed in, a second added (so the + is
/// spent), the first removed, and the Save takes the list the row holds.
#[test]
fn usage_boxes_add_type_drop_save() {
    let mut s = ready();
    assert_eq!(s.form.usage_boxes(), ["90"]);
    let fx = update(&mut s, Msg::Click(Button::UsageAdd), clock());
    assert!(fx.contains(&Effect::Focus("UsageAt2Box")));
    update(
        &mut s,
        Msg::Text(Field::UsageAt(1), Typed("75".into())),
        clock(),
    );
    assert_eq!(s.form.usage_at, "90, 75");
    update(&mut s, Msg::Click(Button::UsageAdd), clock());
    assert_eq!(
        s.form.usage_boxes().len(),
        3,
        "the + is not offered at three"
    );
    update(
        &mut s,
        Msg::Text(Field::UsageAt(2), Typed("60".into())),
        clock(),
    );
    assert_eq!(s.tab_dot(Tab::Alerts), Dot::Changed);
    // the first goes: 75 and 60 are left, the keys go to the first box
    let fx = update(&mut s, Msg::Click(Button::UsageDrop(0)), clock());
    assert!(fx.contains(&Effect::Focus("UsageAtBox")));
    // and the second goes: 75 is left
    update(&mut s, Msg::Click(Button::UsageDrop(1)), clock());
    assert_eq!(s.form.usage_at, "75");
    // a second one back, left empty: the Save input still names it
    update(&mut s, Msg::Click(Button::UsageAdd), clock());
    let fx = update(&mut s, Msg::Click(Button::Save), clock());
    let (op, input) = &ops_of(&fx)[0];
    assert_eq!(*op, Op::Save);
    assert_eq!(input["form"]["usageAt"], "75, ");
    assert_eq!(input["was"]["usageAt"], "90");
}

/// The error dot goes when the tab's fields change, and not before.
#[test]
fn the_error_dot_stands_until_its_tab_changes() {
    let mut s = ready();
    update(&mut s, Msg::AtPc(None), clock());
    refuse(&mut s, "bad-quiet");
    assert_eq!(s.tab_dot(Tab::Alerts), Dot::Error);
    // another tab's change does not clear it
    update(&mut s, Msg::Flag(Flag::Full, false), clock());
    assert_eq!(s.tab_dot(Tab::Alerts), Dot::Error);
    assert_eq!(s.tab_dot(Tab::Replies), Dot::Changed);
    // the tab's own change does: back to a plain change dot
    update(&mut s, Msg::AtPc(Some("7".into())), clock());
    assert_eq!(s.tab_dot(Tab::Alerts), Dot::Changed);
}

/// A warning a field already shows (plain http for the ntfy server, a bad
/// relay) is an error dot on Connections at once, before any Save is refused.
#[test]
fn a_warning_on_screen_is_an_error_dot() {
    let mut s = ready();
    update(
        &mut s,
        Msg::Text(Field::Server, Typed("http://x".into())),
        clock(),
    );
    assert_eq!(s.tab_dot(Tab::Connections), Dot::Error);
    update(
        &mut s,
        Msg::Text(Field::Server, Typed("https://x".into())),
        clock(),
    );
    assert_eq!(s.tab_dot(Tab::Connections), Dot::Changed);

    let mut r = ready();
    update(
        &mut r,
        Msg::Text(Field::Relay, Typed("ftp://x".into())),
        clock(),
    );
    assert_eq!(r.tab_dot(Tab::Connections), Dot::Error);
    assert_eq!(
        r.tab_dot(Tab::Replies),
        Dot::None,
        "the relay is not Replies'"
    );
    update(
        &mut r,
        Msg::Text(Field::Relay, Typed("https://r.example".into())),
        clock(),
    );
    assert_eq!(r.tab_dot(Tab::Connections), Dot::Changed);
}

/// A refused Save, then a Save that goes through (the file is the form's
/// again): every dot goes.
#[test]
fn a_saved_form_clears_the_error_dot() {
    let mut s = ready();
    update(&mut s, Msg::AtPc(None), clock());
    refuse(&mut s, "bad-quiet");
    assert_eq!(s.tab_dot(Tab::Alerts), Dot::Error);
    update(&mut s, Msg::Click(Button::Save), at(2));
    let saved = with(form_json(), "present", json!(true));
    update(
        &mut s,
        Msg::OpDone(
            Op::Save,
            save_answer(
                saved,
                reply_json(),
                json!({"pair": false, "ask": null, "askHeld": false}),
            ),
        ),
        at(3),
    );
    assert_eq!(Tab::ALL.map(|t| s.tab_dot(t)), [Dot::None; 3]);
}

/// A refusal that names no field (a plain "refused") leaves the tab alone.
#[test]
fn a_refusal_without_a_field_keeps_the_tab() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Tab(Tab::Replies)), clock());
    update(&mut s, Msg::AtPc(None), clock());
    let fx = refuse(&mut s, "refused");
    assert_eq!(s.tab, Tab::Replies);
    assert!(!fx.iter().any(|e| matches!(e, Effect::Focus(_))));
    assert_eq!(s.tab_dot(Tab::Alerts), Dot::Changed);
}

/// A focus effect shows the tab of the box it names.
#[test]
fn a_focus_effect_shows_the_tab() {
    for (id, tab) in [
        ("TunnelBox", Tab::Replies),
        ("ReplyBox", Tab::Replies),
        ("NtfyTokenBox", Tab::Connections),
        ("RelayBox", Tab::Connections),
        ("SayPanel", Tab::Alerts),
    ] {
        let mut fx = Vec::new();
        let mut s = ready();
        s.tab = if tab == Tab::Alerts {
            Tab::Replies
        } else {
            Tab::Alerts
        };
        s.focus(id, &mut fx);
        assert_eq!(s.tab, tab, "{id}");
        assert_eq!(fx, vec![Effect::Focus(id)]);
    }
}

#[test]
fn every_id_has_a_home() {
    for (id, tab) in [
        ("KeyBox", Tab::Connections),
        ("DevicePanel", Tab::Connections),
        ("TestBtn", Tab::Connections),
        ("NtfyTopicBox", Tab::Connections),
        ("NtfyServerNote", Tab::Connections),
        ("RelayBox", Tab::Connections),
        ("RelayNote", Tab::Connections),
        ("CommandBox", Tab::Connections),
        ("CommandLinksBox", Tab::Connections),
        ("ReplyBox", Tab::Replies),
        ("PairBtn", Tab::Replies),
        ("QrBtn", Tab::Replies),
        ("ReplyStatus", Tab::Replies),
        ("Confirm:forget", Tab::Replies),
        ("MayPanel", Tab::Replies),
        ("TrustJoinBox", Tab::Replies),
        ("ListenBox", Tab::Replies),
        ("TunnelBox", Tab::Replies),
        ("EventsPanel", Tab::Alerts),
        ("SayPanel", Tab::Alerts),
        ("SayNote", Tab::Alerts),
        ("AtPcPanel", Tab::Alerts),
        ("AlsoPanel", Tab::Alerts),
    ] {
        let h = home_of(id).unwrap_or_else(|| panic!("{id} has no home"));
        assert_eq!(h, tab, "{id}");
    }
    assert!(home_of("Nonsense").is_none());
    assert!(home_of("Advanced").is_none(), "the fold is gone");
}

#[test]
fn server_note_on_http() {
    let mut s = ready();
    assert_eq!(s.server_note(), Note::default());
    update(
        &mut s,
        Msg::Text(Field::Server, Typed("HTTP://ntfy.local".into())),
        clock(),
    );
    assert_eq!(s.server_note().tone, Tone::Warn);
}

#[test]
fn relay_typed_is_changed_and_saved() {
    let mut s = ready();
    assert!(!s.dirty());
    update(
        &mut s,
        Msg::Text(Field::Relay, Typed(" https://relay.example/ ".into())),
        clock(),
    );
    assert!(s.dirty());
    assert_eq!(s.relay_note(), Note::default());
    let fx = update(&mut s, Msg::Click(Button::Save), at(1));
    let ops = ops_of(&fx);
    assert_eq!(ops[0].1["form"]["relay"], "https://relay.example");
}

#[test]
fn relay_note_on_http_or_query() {
    let mut s = ready();
    for bad in [
        "http://relay.example",
        "https://relay.example/?k=1",
        "https://u@relay.example",
    ] {
        update(&mut s, Msg::Text(Field::Relay, Typed(bad.into())), clock());
        assert_eq!(s.relay_note().tone, Tone::Warn, "{bad}");
    }
    update(&mut s, Msg::Text(Field::Relay, Typed("".into())), clock());
    assert_eq!(s.relay_note(), Note::default());
}

#[test]
fn relay_saved_reads_back_and_a_change_says_pair_again() {
    let f = with(form_json(), "relay", json!("https://relay.example"));
    let mut s = ready_with(f, with(reply_json(), "paired", json!(true)));
    assert_eq!(s.form.relay, "https://relay.example");
    assert_eq!(s.relay_note(), Note::default());
    update(
        &mut s,
        Msg::Text(Field::Relay, Typed("https://other.example".into())),
        clock(),
    );
    assert_eq!(s.relay_note().text, "Pair the phone again to use it.");
}

#[test]
fn urgent_enable_rules() {
    let mut s = ready();
    assert!(!s.urgent_enabled("done"), "quiet hours off");
    update(&mut s, Msg::Flag(Flag::QuietHours, true), clock());
    assert!(s.urgent_enabled("done"));
    update(&mut s, Msg::Event("done".into(), false), clock());
    assert!(!s.urgent_enabled("done"), "not sent to the phone");
}

#[test]
fn say_enable_rules_and_note_words() {
    let mut s = ready_with(with(form_json(), "hasKey", json!(false)), reply_json());
    assert!(!s.say_panel_enabled());
    assert_eq!(s.say_note().text, "Needs a Join key.");
    update(&mut s, Msg::Text(Field::Key, Typed("abc".into())), clock());
    assert!(s.say_panel_enabled());
    update(&mut s, Msg::Say("done".into(), true), clock());
    update(&mut s, Msg::Event("done".into(), false), clock());
    assert!(!s.say_enabled("done"));
    assert!(s.say_enabled("test"));
    assert_eq!(
        s.say_note().text,
        "Not sent to the phone, so left out on Save: done."
    );
}

#[test]
fn devices_are_held_to_five_or_one_group() {
    let mut s = ready();
    let rows: Vec<Value> = (0..6)
        .map(|n| json!({"id": format!("dev{n}"), "name": format!("D{n}"), "model": "", "type": "phone"}))
        .collect();
    update(
        &mut s,
        Msg::Text(Field::Key, Typed("0123456789abcdef0123456789abcdef".into())),
        clock(),
    );
    update(
        &mut s,
        Msg::OpDone(Op::Devices, Answer::good(json!({"devices": rows}))),
        at(1),
    );
    for i in 0..5 {
        update(&mut s, Msg::Device(i, true), at(2));
    }
    update(&mut s, Msg::Device(5, true), at(3));
    assert!(s.devices.ticks.len() <= 5);
    assert!(s.device_note.text.starts_with("Up to 5 devices"));
}

#[test]
fn busy_disables() {
    let mut s = ready();
    update(&mut s, Msg::AtPc(None), clock());
    update(&mut s, Msg::Click(Button::Save), clock());
    assert!(s.busy());
    // a second job is refused with words
    let fx = update(&mut s, Msg::Click(Button::Test), at(1));
    assert!(ops_of(&fx).is_empty());
    let fx = update(&mut s, Msg::Key(Key::CtrlS), at(1));
    assert!(ops_of(&fx).is_empty());
    assert_eq!(s.status.tone, Tone::Warn);
}

#[test]
fn elapsed_notes() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Test), clock());
    // nothing to save: the test goes at once
    assert_eq!(s.job.as_ref().map(|j| j.op), Some(Op::Test));
    update(&mut s, Msg::Tick, at(2));
    assert_eq!(s.test_note.text, "sending...");
    update(&mut s, Msg::Tick, at(4));
    assert_eq!(s.test_note.text, "sending... 4 s");
}

#[test]
fn test_result_words() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Test), clock());
    update(
        &mut s,
        Msg::OpDone(Op::Test, Answer::good(json!({"sent": true}))),
        at(1),
    );
    assert_eq!(
        s.test_note,
        Note {
            text: "sent - check your phone".into(),
            tone: Tone::Ok
        }
    );
    update(&mut s, Msg::Click(Button::Test), at(2));
    update(
        &mut s,
        Msg::OpDone(Op::Test, Answer::failed("ended", "x")),
        at(3),
    );
    assert_eq!(s.test_note.tone, Tone::Error);
    assert!(s.test_note.text.starts_with("not sent: "));
}

#[test]
fn test_after_save() {
    let mut s = ready();
    update(&mut s, Msg::AtPc(None), clock());
    let fx = update(&mut s, Msg::Click(Button::Test), clock());
    let o = ops_of(&fx);
    assert_eq!(o[0].0, Op::Save);
    assert_eq!(o[0].1["quiet"], true);
    let ans = save_answer(
        with(form_json(), "present", json!(true)),
        reply_json(),
        json!({"pair": false, "ask": null, "askHeld": false}),
    );
    let fx = update(&mut s, Msg::OpDone(Op::Save, ans), at(1));
    assert_eq!(ops_of(&fx)[0].0, Op::Test);
}

#[test]
fn box_follows_file_unless_touched() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Pair), clock());
    let ans = save_answer(
        form_json(),
        reply_json(),
        json!({"pair": true, "ask": null, "askHeld": false}),
    );
    let fx = update(&mut s, Msg::OpDone(Op::Save, ans), at(1));
    assert_eq!(ops_of(&fx)[0].0, Op::Pair);
    let after = with(form_json(), "replyOn", json!(true));
    let after = with(after, "replyFresh", json!(false));
    update(
        &mut s,
        Msg::OpDone(Op::Pair, Answer::good(json!({"paired": false}))),
        at(2),
    );
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 2,
            answer: read_ok(after, reply_json()),
        },
        at(3),
    );
    assert!(s.was.reply_on && s.form.reply);
    assert!(!s.reply_dirty());
}

#[test]
fn a_box_touched_during_the_pairing_stays() {
    let mut s = ready();
    update(&mut s, Msg::Flag(Flag::Reply, true), clock());
    update(&mut s, Msg::Click(Button::Pair), clock());
    let saved = with(
        with(form_json(), "replyOn", json!(true)),
        "replyFresh",
        json!(false),
    );
    update(
        &mut s,
        Msg::OpDone(
            Op::Save,
            save_answer(
                saved.clone(),
                reply_json(),
                json!({"pair": true, "ask": null, "askHeld": false}),
            ),
        ),
        at(1),
    );
    assert_eq!(s.job.as_ref().map(|j| j.op), Some(Op::Pair));
    // the user unticks it while the pairing alert is on its way
    update(&mut s, Msg::Flag(Flag::Reply, false), at(2));
    update(
        &mut s,
        Msg::OpDone(Op::Pair, Answer::failed("not-sent", "no way")),
        at(3),
    );
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 2,
            answer: read_ok(saved, reply_json()),
        },
        at(4),
    );
    assert!(s.was.reply_on, "the file's idea moves");
    assert!(!s.form.reply, "the box the user changed stays");
}

#[test]
fn confirm_label_survives_the_read_that_follows() {
    let mut s = waiting(300, json!([cand("one1", "Pixel 8", "123 456")]));
    update(&mut s, Msg::Click(Button::Confirm("one1".into())), at(1));
    update(
        &mut s,
        Msg::OpDone(
            Op::Confirm,
            Answer::good(json!({"label": "Pixel 8", "sent": false})),
        ),
        at(2),
    );
    let f = with(form_json(), "replyOn", json!(true));
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 2,
            answer: read_ok(f, with(reply_json(), "paired", json!(true))),
        },
        at(4),
    );
    assert!(s.wait.is_none() && s.reply.paired);
    assert_eq!(s.status.tone, Tone::Warn);
    assert!(
        s.status
            .text
            .starts_with("paired with Pixel 8 - the push to say so did not go out"),
        "{}",
        s.status.text
    );
}

#[test]
fn the_first_poll_after_a_read_sees_a_change_in_between() {
    let mut s = waiting(300, json!([]));
    // the pairing was answered after the read took its snapshot
    let fx = update(
        &mut s,
        Msg::Polled(Poll {
            wanted: true,
            ..Poll::default()
        }),
        at(2),
    );
    assert_eq!(ops_of(&fx)[0].0, Op::Read);
}

#[test]
fn the_listener_warning_ends_with_the_wait() {
    let mut s = waiting(30, json!([]));
    s.listen = Some(ListenCheck {
        deadline: at(20),
        said: false,
    });
    update(&mut s, Msg::Tick, at(25));
    assert!(s.listener_line().is_some());
    let fx = update(&mut s, Msg::Tick, at(31));
    assert!(s.wait.is_none() && s.expiry_line().is_some());
    assert!(s.listener_line().is_none());
    assert!(fx.contains(&Effect::TimerOff));
}

#[test]
fn a_save_drops_the_read_that_began_before_it() {
    let mut s = waiting(300, json!([]));
    // a poll that differs starts a read G
    let fx = update(
        &mut s,
        Msg::Polled(Poll {
            wanted: true,
            ..Poll::default()
        }),
        at(1),
    );
    let g = match &fx[..] {
        [
            Effect::RunOp {
                op: Op::Read, gen_, ..
            },
            ..,
        ] => *gen_,
        other => panic!("no read: {other:?}"),
    };
    update(&mut s, Msg::AtPc(None), at(2));
    update(&mut s, Msg::Click(Button::Save), at(2));
    let saved = with(form_json(), "present", json!(true));
    let post = with(reply_json(), "paired", json!(true));
    let fx = update(
        &mut s,
        Msg::OpDone(
            Op::Save,
            save_answer(
                saved,
                post,
                json!({"pair": false, "ask": null, "askHeld": false}),
            ),
        ),
        at(3),
    );
    assert!(s.reply.paired);
    assert!(fx.is_empty() || ops_of(&fx).is_empty(), "G is still out");
    // G lands with the file as it was before the save
    let fx = update(
        &mut s,
        Msg::ReadDone {
            gen_: g,
            answer: read_ok(
                with(form_json(), "replyOn", json!(true)),
                with(reply_json(), "pairId", json!("pairidabcd")),
            ),
        },
        at(4),
    );
    assert!(s.reply.paired, "the stale read is dropped");
    assert_eq!(ops_of(&fx)[0].0, Op::Read, "and the file is read again");
}

#[test]
fn job_read_keeps_the_form() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Cancel), clock());
    s.form.quiet = "42".into();
    update(
        &mut s,
        Msg::OpDone(Op::Cancel, Answer::good(json!({"was": false}))),
        at(1),
    );
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 2,
            answer: read_ok(form_json(), reply_json()),
        },
        at(2),
    );
    assert_eq!(s.form.quiet, "42");
}

#[test]
fn pair_start_note_and_result_words() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Pair), clock());
    let fx = update(
        &mut s,
        Msg::OpDone(
            Op::Save,
            save_answer(
                form_json(),
                reply_json(),
                json!({"pair": true, "ask": null, "askHeld": false}),
            ),
        ),
        at(1),
    );
    assert_eq!(ops_of(&fx)[0].0, Op::Pair);
    assert_eq!(
        s.pair_note.text,
        "sending - closing the window does not stop it"
    );
    update(&mut s, Msg::Tick, at(5));
    assert!(
        s.pair_note.text.starts_with("still sending - "),
        "{}",
        s.pair_note.text
    );
    update(
        &mut s,
        Msg::OpDone(
            Op::Pair,
            Answer::good(json!({"paired": false, "trusted": false})),
        ),
        at(6),
    );
    assert_eq!(s.pair_note.tone, Tone::Ok);
    assert!(s.pair_note.text.starts_with("sent - tap it on the phone"));
    assert!(s.listen.is_some());
}

#[test]
fn pair_failed_until_a_pairing_appears() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Pair), clock());
    update(
        &mut s,
        Msg::OpDone(
            Op::Save,
            save_answer(
                form_json(),
                reply_json(),
                json!({"pair": true, "ask": null, "askHeld": false}),
            ),
        ),
        at(1),
    );
    update(
        &mut s,
        Msg::OpDone(Op::Pair, Answer::failed("not-sent", "no")),
        at(2),
    );
    assert!(s.pair_failed);
    assert_eq!(s.pair_note.tone, Tone::Warn);
    assert!(s.pair_note.text.starts_with("pairing not sent"));
    // a pairing that appears in the file ends the failure
    let r = with(
        with(reply_json(), "pairId", json!("p1")),
        "until",
        json!(iso(600)),
    );
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 2,
            answer: read_ok(form_json(), r),
        },
        at(3),
    );
    assert!(!s.pair_failed);
}

#[test]
fn pair_paired_at_once() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Pair), clock());
    update(
        &mut s,
        Msg::OpDone(
            Op::Save,
            save_answer(
                form_json(),
                reply_json(),
                json!({"pair": true, "ask": null, "askHeld": false}),
            ),
        ),
        at(1),
    );
    update(
        &mut s,
        Msg::OpDone(Op::Pair, Answer::good(json!({"paired": true}))),
        at(2),
    );
    assert_eq!(s.status.text, "the phone is paired");
    assert!(s.listen.is_none());
}

#[test]
fn qr_error_words_and_the_old_pairing_suffix() {
    let mut s = ready_with(form_json(), with(reply_json(), "paired", json!(true)));
    update(&mut s, Msg::Click(Button::Qr), clock());
    update(
        &mut s,
        Msg::OpDone(
            Op::Save,
            save_answer(
                form_json(),
                with(reply_json(), "paired", json!(true)),
                json!({"pair": true, "ask": null, "askHeld": false}),
            ),
        ),
        at(1),
    );
    assert_eq!(s.job.as_ref().map(|j| j.op), Some(Op::Pairqr));
    update(
        &mut s,
        Msg::OpDone(Op::Pairqr, Answer::failed("qr", "cannot")),
        at(2),
    );
    assert!(s.pair_note.text.starts_with("pairing not shown: "));
    assert!(
        s.pair_note
            .text
            .ends_with(" (the old pairing no longer works)")
    );
    assert_eq!(s.pair_note.tone, Tone::Error);
}

#[test]
fn candidates_show_while_waiting_and_confirm_runs() {
    let mut s = waiting(300, json!([cand("one1", "Pixel 8", "123 456")]));
    assert!(s.waiting(clock()));
    assert_eq!(s.cands.len(), 1);
    assert!(s.cancel_visible(clock()) && !s.forget_visible(clock()));
    let tip = s.cand_tip(&s.cands[0].clone());
    assert!(tip.contains("Pixel 8") && tip.contains("123 456"));
    let fx = update(&mut s, Msg::Click(Button::Confirm("one1".into())), at(1));
    let o = ops_of(&fx);
    assert_eq!(o[0].0, Op::Confirm);
    assert_eq!(o[0].1["id"], "one1");
    assert_eq!(s.pair_note.text, "pairing with Pixel 8 - code 123 456...");
}

#[test]
fn candidates_keep_their_revision_on_the_same_signature() {
    let mut s = waiting(300, json!([cand("one1", "Pixel 8", "123 456")]));
    let rev = s.cand_rev;
    let p = Poll {
        wanted: true,
        pair_id: Some("pairidabcd".into()),
        pair_until: Some(at(300)),
        candidates: vec![Cand {
            id: "one1".into(),
            label: "Pixel 8".into(),
            code: "123 456".into(),
            at: Some(at(-60)),
        }],
        ..Poll::default()
    };
    update(&mut s, Msg::Polled(p.clone()), at(1));
    update(&mut s, Msg::Polled(p.clone()), at(2));
    assert_eq!(s.cand_rev, rev);
    let mut q = p;
    q.candidates.push(Cand {
        id: "two2".into(),
        label: "Tablet".into(),
        code: "654 321".into(),
        at: None,
    });
    update(&mut s, Msg::Polled(q), at(3));
    assert_eq!(s.cand_rev, rev + 1);
    assert_eq!(s.cands.len(), 2);
    assert_eq!(s.cand_time(&s.cands[1].clone()), "");
    assert_eq!(
        s.cand_tip(&s.cands[1].clone()),
        "Tablet answered - code 654 321"
    );
}

#[test]
fn trusted_pairing_shows_no_candidates() {
    let f = with(
        with(form_json(), "replyOn", json!(true)),
        "replyFresh",
        json!(false),
    );
    let r = with(
        with(
            with(reply_json(), "pairId", json!("p")),
            "until",
            json!(iso(300)),
        ),
        "trusted",
        json!(true),
    );
    let r = with(r, "candidates", json!([cand("one1", "Pixel 8", "123 456")]));
    let s = ready_with(f, r);
    assert!(s.cands.is_empty());
}

#[test]
fn confirm_words() {
    let mut s = waiting(300, json!([cand("one1", "Pixel 8", "123 456")]));
    update(&mut s, Msg::Click(Button::Confirm("one1".into())), at(1));
    update(
        &mut s,
        Msg::OpDone(
            Op::Confirm,
            Answer::good(json!({"label": "Pixel 8", "sent": true})),
        ),
        at(2),
    );
    assert_eq!(s.status.text, "paired with Pixel 8");
    assert_eq!(s.status.tone, Tone::Ok);
    update(&mut s, Msg::Click(Button::Confirm("one1".into())), at(3));
    update(
        &mut s,
        Msg::OpDone(
            Op::Confirm,
            Answer::good(json!({"label": "Pixel 8", "sent": false})),
        ),
        at(4),
    );
    assert_eq!(s.status.tone, Tone::Warn);
    assert!(
        s.status
            .text
            .starts_with("paired with Pixel 8 - the push to say so did not go out")
    );
}

/// A confirm that ended with no answer may have saved the key: the note does
/// not say the phone is not paired.
#[test]
fn a_confirm_with_no_answer_is_not_called_not_paired() {
    let mut s = waiting(300, json!([cand("one1", "Pixel 8", "123 456")]));
    update(&mut s, Msg::Click(Button::Confirm("one1".into())), at(1));
    let ended = Answer::failed("ended", "exit 101");
    update(&mut s, Msg::OpDone(Op::Confirm, ended), at(2));
    assert_eq!(
        s.pair_note.text,
        "it ended without saying how it went - the phone may be paired"
    );
    assert_eq!(s.pair_note.tone, Tone::Error);
}

#[test]
fn countdown_text() {
    let s = waiting(125, json!([]));
    assert_eq!(s.countdown(clock()).as_deref(), Some("2:05 left to answer"));
    assert_eq!(s.countdown(at(124)).as_deref(), Some("0:01 left to answer"));
    let s = waiting(900, json!([]));
    assert_eq!(
        s.countdown(clock()).as_deref(),
        Some("15:00 left to answer")
    );
    // spec 7.3's own cases, and the switch to MM:SS at ten minutes
    for (left, want) in [
        (59, "0:59 left to answer"),
        (545, "9:05 left to answer"),
        (899, "14:59 left to answer"),
        (599, "9:59 left to answer"),
        (600, "10:00 left to answer"),
    ] {
        let s = waiting(left, json!([]));
        assert_eq!(s.countdown(clock()).as_deref(), Some(want));
    }
    // a part of a second counts as the whole one (ceiling)
    let s = waiting(60, json!([]));
    let now = clock() + Duration::milliseconds(500);
    assert_eq!(s.countdown(now).as_deref(), Some("1:00 left to answer"));
    let now = clock() + Duration::milliseconds(1500);
    assert_eq!(s.countdown(now).as_deref(), Some("0:59 left to answer"));
}

#[test]
fn qr_hidden_when_another_pairing_replaces_it() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Qr), clock());
    update(
        &mut s,
        Msg::OpDone(
            Op::Save,
            save_answer(
                form_json(),
                reply_json(),
                json!({"pair": true, "ask": null, "askHeld": false}),
            ),
        ),
        at(1),
    );
    let a = Answer::good(json!({"paired": false, "until": iso(600),
        "qr": {"version": 3, "size": 29, "rows": ["0101"]}}));
    update(&mut s, Msg::OpDone(Op::Pairqr, a), at(2));
    let f = with(
        with(form_json(), "replyOn", json!(true)),
        "replyFresh",
        json!(false),
    );
    let pairing = |id: &str, until: i64| {
        with(
            with(
                with(reply_json(), "pairId", json!(id)),
                "until",
                json!(iso(until)),
            ),
            "qr",
            json!(true),
        )
    };
    // the read after the job binds the code to its pairing
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 2,
            answer: read_ok(f.clone(), pairing("A", 600)),
        },
        at(3),
    );
    assert!(s.qr.is_some() && s.wait.is_some());
    // a poll-driven read of the same pairing keeps it
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 2,
            answer: read_ok(f.clone(), pairing("A", 600)),
        },
        at(4),
    );
    assert!(s.qr.is_some());
    // a pairing started elsewhere: its id and until, the code is not its
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 2,
            answer: read_ok(f, pairing("B", 900)),
        },
        at(5),
    );
    assert!(s.qr.is_none() && s.qr_lines().is_none());
    assert!(s.wait.is_some());
    assert_eq!(s.wait.as_ref().unwrap().pair_id.as_deref(), Some("B"));
}

#[test]
fn expiry_line_after_until() {
    let mut s = waiting(30, json!([]));
    assert!(s.wait.is_some());
    assert!(s.expiry_line().is_none());
    update(&mut s, Msg::Tick, at(31));
    assert!(s.wait.is_none());
    let line = s.expiry_line().expect("said");
    assert!(line.starts_with("the pairing ran out at "));
    assert!(s.countdown(at(31)).is_none());
}

#[test]
fn wait_polls_every_second_and_a_half() {
    let mut s = waiting(300, json!([]));
    let fx = update(&mut s, Msg::Tick, at(1));
    assert!(!fx.contains(&Effect::PollNow));
    let fx = update(&mut s, Msg::Tick, at(2));
    assert!(fx.contains(&Effect::PollNow));
}

#[test]
fn qr_hidden_when_paired() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Qr), clock());
    update(
        &mut s,
        Msg::OpDone(
            Op::Save,
            save_answer(
                form_json(),
                reply_json(),
                json!({"pair": true, "ask": null, "askHeld": false}),
            ),
        ),
        at(1),
    );
    let a = Answer::good(json!({"paired": false, "until": iso(600),
        "qr": {"version": 3, "size": 29, "rows": ["0101"]}}));
    update(&mut s, Msg::OpDone(Op::Pairqr, a), at(2));
    assert!(s.qr.is_some());
    let (l1, l2) = s.qr_lines().unwrap();
    assert!(l1.starts_with("scan it with the phone's camera by "));
    assert!(l2.contains("confirm only the code your own phone shows"));
    // the file shows a pairing and then a paired phone: the QR is gone
    let f = with(
        with(form_json(), "replyOn", json!(true)),
        "replyFresh",
        json!(false),
    );
    let r = with(
        with(reply_json(), "pairId", json!("p")),
        "until",
        json!(iso(600)),
    );
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 2,
            answer: read_ok(f.clone(), r),
        },
        at(3),
    );
    assert!(s.wait.is_some());
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 3,
            answer: read_ok(f, with(reply_json(), "paired", json!(true))),
        },
        at(4),
    );
    assert!(s.qr.is_none());
}

#[test]
fn forget_asks_first() {
    let mut s = ready_with(form_json(), with(reply_json(), "paired", json!(true)));
    assert!(s.forget_visible(clock()));
    let fx = update(&mut s, Msg::Click(Button::Forget), clock());
    assert!(ops_of(&fx).is_empty() && s.forget_asked);
    update(&mut s, Msg::Key(Key::Esc), at(1));
    assert!(!s.forget_asked && !s.closing);
    update(&mut s, Msg::Click(Button::Forget), at(2));
    let fx = update(&mut s, Msg::Click(Button::ForgetYes), at(3));
    assert_eq!(ops_of(&fx)[0].0, Op::Forget);
    update(
        &mut s,
        Msg::OpDone(Op::Forget, Answer::good(json!({"was": true}))),
        at(4),
    );
    assert_eq!(
        s.status.text,
        "the phone is forgotten - Pair phone pairs one again"
    );
}

#[test]
fn listener_said_after_20s_and_goes_when_alive() {
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Pair), clock());
    update(
        &mut s,
        Msg::OpDone(
            Op::Save,
            save_answer(
                form_json(),
                reply_json(),
                json!({"pair": true, "ask": null, "askHeld": false}),
            ),
        ),
        at(1),
    );
    update(
        &mut s,
        Msg::OpDone(
            Op::Pair,
            Answer::good(json!({"paired": false, "watcher": "no node"})),
        ),
        at(2),
    );
    update(&mut s, Msg::Tick, at(10));
    assert!(s.listener_line().is_none(), "not before the wait is out");
    update(&mut s, Msg::Tick, at(23));
    let line = s.listener_line().expect("said");
    assert!(line.contains("no node"), "the reason is told: {line}");
    update(
        &mut s,
        Msg::Polled(Poll {
            watcher_alive: true,
            ..Poll::default()
        }),
        at(24),
    );
    assert!(s.listener_line().is_none());
}

#[test]
fn close_rules() {
    // save: refused for 60 s, then let through
    let mut s = ready();
    update(&mut s, Msg::AtPc(None), clock());
    update(&mut s, Msg::Click(Button::Save), clock());
    let fx = update(&mut s, Msg::Click(Button::BarDiscard), at(10));
    assert!(!fx.contains(&Effect::Close) && !s.closing);
    let fx = update(&mut s, Msg::Click(Button::BarDiscard), at(61));
    assert!(fx.contains(&Effect::Close));
    assert_eq!(
        logs(&fx),
        vec!["closed while saving - it goes on".to_string()]
    );

    // test: killed, and logged
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Test), clock());
    let fx = update(&mut s, Msg::CloseAsked, at(1));
    assert!(fx.contains(&Effect::KillOp(Op::Test)) && fx.contains(&Effect::Close));
    assert_eq!(
        logs(&fx),
        vec!["closed while the test alert was on its way - stopped".to_string()]
    );

    // forget and cancel go on
    let mut s = ready_with(form_json(), with(reply_json(), "paired", json!(true)));
    update(&mut s, Msg::Click(Button::ForgetYes), clock());
    let fx = update(&mut s, Msg::CloseAsked, at(1));
    assert_eq!(
        logs(&fx),
        vec!["closed while forgetting the phone was on its way - it goes on".to_string()]
    );
    assert!(!fx.iter().any(|e| matches!(e, Effect::KillOp(_))));

    // a lookup is killed silently
    let mut s = ready();
    let fx = update(
        &mut s,
        Msg::Text(Field::Key, Typed("0123456789abcdef0123456789abcdef".into())),
        clock(),
    );
    if ops_of(&fx).is_empty() {
        let fx = update(&mut s, Msg::Click(Button::Find), at(1));
        assert_eq!(ops_of(&fx)[0].0, Op::Devices);
    }
    assert!(s.devices.lookup.is_some());
    let fx = update(&mut s, Msg::Click(Button::BarDiscard), at(2));
    assert!(fx.contains(&Effect::KillOp(Op::Devices)) && fx.contains(&Effect::Close));
    assert!(logs(&fx).is_empty());

    // a read is killed silently
    let mut s = State::new();
    update(&mut s, Msg::Open, clock());
    let fx = update(&mut s, Msg::CloseAsked, at(1));
    assert!(fx.contains(&Effect::KillOp(Op::Read)));
    assert!(logs(&fx).is_empty());
}

fn first_read_failed(s: &mut State, gen_: u32, when: Instant) -> Vec<Effect> {
    update(
        s,
        Msg::ReadDone {
            gen_,
            answer: Answer::failed("load", "the backend would not load"),
        },
        when,
    )
}

#[test]
fn retry_shows_only_after_a_failed_first_read_and_goes_with_a_good_one() {
    let mut s = State::new();
    update(&mut s, Msg::Open, clock());
    assert!(!s.retry_visible(), "the first read is still on its way");
    first_read_failed(&mut s, 1, clock());
    assert!(s.retry_visible() && s.retry_enabled());
    // the timer's retry runs a read: still shown, but not pressable
    let fx = update(&mut s, Msg::Tick, at(5));
    assert_eq!(ops_of(&fx).len(), 1);
    assert!(s.retry_visible() && !s.retry_enabled());
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 1,
            answer: read_ok(form_json(), reply_json()),
        },
        at(6),
    );
    assert!(!s.reading_first);
    assert!(!s.retry_visible() && !s.retry_enabled());
    // a read that fails later, with the form live, brings no Retry
    let mut s2 = ready();
    update(&mut s2, Msg::Polled(Poll::default()), at(1));
    let fx = update(
        &mut s2,
        Msg::Polled(Poll {
            wanted: true,
            ..Poll::default()
        }),
        at(2),
    );
    assert_eq!(ops_of(&fx).len(), 1);
    first_read_failed(&mut s2, 1, at(3));
    assert!(!s2.retry_visible());
    // a read that timed out counts as a failure too
    let mut s3 = State::new();
    update(&mut s3, Msg::Open, clock());
    update(&mut s3, Msg::Tick, at(READ_TIMEOUT_SECS));
    assert!(s3.retry_visible() && s3.retry_enabled());
}

#[test]
fn pressing_retry_starts_a_read_at_once_and_resets_nothing_else() {
    let mut s = State::new();
    update(&mut s, Msg::Open, clock());
    first_read_failed(&mut s, 1, clock());
    let warning = s.status.clone();
    assert_eq!(warning.tone, Tone::Warn);
    // well before the timer's 5 s
    let fx = update(&mut s, Msg::Click(Button::Retry), at(1));
    let ops = ops_of(&fx);
    assert_eq!(ops.len(), 1, "a read starts at once");
    assert_eq!(ops[0].0, Op::Read);
    assert_eq!(s.status, warning, "the warning is left as it was");
    assert!(s.reading_first);
    // pressed again while it runs: nothing more
    let fx = update(&mut s, Msg::Click(Button::Retry), at(1));
    assert!(ops_of(&fx).is_empty() && !s.read_again);
    // the timer's due time passes with the read still out: no second read
    assert!(ops_of(&update(&mut s, Msg::Tick, at(5))).is_empty());
    // it fails: the failures kept count (two, so 10 s, not 5 again)
    first_read_failed(&mut s, 1, at(6));
    assert!(ops_of(&update(&mut s, Msg::Tick, at(6 + 9))).is_empty());
    assert_eq!(ops_of(&update(&mut s, Msg::Tick, at(6 + 10))).len(), 1);
    // and a read that answers ends it
    update(
        &mut s,
        Msg::ReadDone {
            gen_: 1,
            answer: read_ok(form_json(), reply_json()),
        },
        at(17),
    );
    assert!(!s.reading_first);
    let fx = update(&mut s, Msg::Click(Button::Retry), at(18));
    assert!(ops_of(&fx).is_empty(), "no Retry once the form is live");
}

#[test]
fn retry_is_no_use_before_a_failure_or_after_the_close() {
    let mut s = State::new();
    update(&mut s, Msg::Open, clock());
    assert!(ops_of(&update(&mut s, Msg::Click(Button::Retry), at(1))).is_empty());
    first_read_failed(&mut s, 1, clock());
    update(&mut s, Msg::CloseAsked, at(1));
    assert!(s.closing);
    assert!(ops_of(&update(&mut s, Msg::Click(Button::Retry), at(2))).is_empty());
}

/// The helpers in the kill-on-close job (`Op::in_kill_job`) are exactly
/// the ones a close sends `KillOp` for: a helper the close means to stop is
/// in the job, and one that goes on after it is not.
#[test]
fn the_ops_a_close_kills_are_the_ones_in_the_kill_job() {
    let killed = |fx: &[Effect], op: Op| fx.contains(&Effect::KillOp(op));
    // test
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Test), clock());
    let fx = update(&mut s, Msg::CloseAsked, at(1));
    // a close kills the test helper, but it is not in the job: the alert
    // may start the watcher, which must outlive the window
    assert!(killed(&fx, Op::Test) && !Op::Test.in_kill_job());
    // read
    let mut s = State::new();
    update(&mut s, Msg::Open, clock());
    let fx = update(&mut s, Msg::CloseAsked, at(1));
    assert_eq!(killed(&fx, Op::Read), Op::Read.in_kill_job());
    // devices
    let mut s = ready();
    let fx = update(
        &mut s,
        Msg::Text(Field::Key, Typed("0123456789abcdef0123456789abcdef".into())),
        clock(),
    );
    if ops_of(&fx).is_empty() {
        update(&mut s, Msg::Click(Button::Find), at(1));
    }
    assert!(s.devices.lookup.is_some());
    let fx = update(&mut s, Msg::Click(Button::BarDiscard), at(2));
    assert_eq!(killed(&fx, Op::Devices), Op::Devices.in_kill_job());
    // forget goes on, and a save past its 60 s
    let mut s = ready_with(form_json(), with(reply_json(), "paired", json!(true)));
    update(&mut s, Msg::Click(Button::ForgetYes), clock());
    let fx = update(&mut s, Msg::CloseAsked, at(1));
    assert!(!killed(&fx, Op::Forget) && !Op::Forget.in_kill_job());
    let mut s = ready();
    update(&mut s, Msg::AtPc(None), clock());
    update(&mut s, Msg::Click(Button::Save), clock());
    let fx = update(&mut s, Msg::Click(Button::BarDiscard), at(61));
    assert!(!killed(&fx, Op::Save) && !Op::Save.in_kill_job());
    // the rest of the ops that go on
    for op in [Op::Pair, Op::Pairqr, Op::Confirm, Op::Ask, Op::Cancel] {
        assert!(!op.in_kill_job(), "{op:?} goes on after a close");
    }
    let stopped: Vec<Op> = Op::ALL.into_iter().filter(|o| o.in_kill_job()).collect();
    assert_eq!(stopped, [Op::Read, Op::Devices]);
}

#[test]
fn save_close_refused_then_let_through_at_60s() {
    let mut s = ready();
    update(&mut s, Msg::AtPc(None), clock());
    update(&mut s, Msg::Click(Button::Save), clock());
    update(&mut s, Msg::Click(Button::BarDiscard), at(59));
    assert!(!s.closing);
    assert_eq!(s.status.text, "wait - saving");
    update(&mut s, Msg::Click(Button::BarDiscard), at(60));
    assert!(s.closing);
}

#[test]
fn nothing_answers_after_the_close() {
    let mut s = ready();
    update(&mut s, Msg::CloseAsked, clock());
    assert!(s.closing);
    assert!(update(&mut s, Msg::Tick, at(1)).is_empty());
}

#[test]
fn save_next_steps() {
    // the question hook after a save, and the held one
    let mut s = ready();
    update(&mut s, Msg::Flag(Flag::Ask, false), clock());
    update(&mut s, Msg::Click(Button::Save), clock());
    let ans = save_answer(
        with(form_json(), "ask", json!(true)),
        reply_json(),
        json!({"pair": false, "ask": "off", "askHeld": false}),
    );
    let fx = update(&mut s, Msg::OpDone(Op::Save, ans), at(1));
    let o = ops_of(&fx);
    assert_eq!(o[0].0, Op::Ask);
    assert_eq!(o[0].1["on"], false);
    assert!(
        !s.form.ask,
        "the box stays as ticked until the install ends"
    );
    update(
        &mut s,
        Msg::OpDone(Op::Ask, Answer::good(json!({"on": false, "messages": []}))),
        at(2),
    );
    assert!(!s.ask_dirty());
}

#[test]
fn ask_result_words() {
    let mut s = ready();
    update(&mut s, Msg::Flag(Flag::Ask, false), clock());
    update(&mut s, Msg::Click(Button::Save), clock());
    update(
        &mut s,
        Msg::OpDone(
            Op::Save,
            save_answer(
                form_json(),
                reply_json(),
                json!({"pair": false, "ask": "off", "askHeld": false}),
            ),
        ),
        at(1),
    );
    update(
        &mut s,
        Msg::OpDone(Op::Ask, Answer::failed("fault", "boom")),
        at(2),
    );
    assert_eq!(s.status.tone, Tone::Error);
    assert!(s.status.text.starts_with("the question hook: "));
}

#[test]
fn save_refusals_keep_the_form() {
    let mut s = ready();
    update(&mut s, Msg::AtPc(None), clock());
    update(&mut s, Msg::Click(Button::Save), clock());
    update(
        &mut s,
        Msg::OpDone(Op::Save, Answer::failed("refused", "the server is http")),
        at(1),
    );
    assert_eq!(s.status.tone, Tone::Error);
    assert!(s.status.text.starts_with("not saved: "));
    assert!(s.dirty());
    assert!(!s.busy());
}

#[test]
fn a_fault_says_so_and_logs() {
    let mut s = ready();
    let fx = update(&mut s, Msg::Fault("bad".into()), clock());
    assert_eq!(s.status.tone, Tone::Error);
    assert_eq!(logs(&fx).len(), 1);
}

#[test]
fn the_timer_runs_only_while_something_does() {
    let mut s = ready();
    let fx = update(&mut s, Msg::Click(Button::Test), clock());
    assert!(fx.contains(&Effect::TimerOn(TICK_MS)));
    let fx = update(
        &mut s,
        Msg::OpDone(Op::Test, Answer::good(json!({"sent": true}))),
        at(1),
    );
    // the read after the job still runs
    assert!(!fx.contains(&Effect::TimerOff));
    let fx = update(
        &mut s,
        Msg::ReadDone {
            gen_: 2,
            answer: read_ok(form_json(), reply_json()),
        },
        at(2),
    );
    assert!(fx.contains(&Effect::TimerOff));
}

// ---- the two defaults of a fresh setup: `present` and `trust_join` open
// ticked while `was` keeps the file's truth (an absent key is off)

/// What `read` gives when nothing is set up: no key, no topic, no command,
/// replies never chosen, and both keys absent from the file.
fn fresh_form() -> Value {
    with(
        with(form_json(), "hasKey", json!(false)),
        "replyFresh",
        json!(true),
    )
}

/// No link channel either: nothing is set up, so ticked replies are no change.
fn fresh_reply() -> Value {
    with(reply_json(), "linkChannel", json!(false))
}

fn fresh() -> State {
    ready_with(fresh_form(), fresh_reply())
}

#[test]
fn a_fresh_setup_opens_with_both_ticked_and_no_bar() {
    let mut s = fresh();
    assert!(s.form.present && s.form.trust_join);
    assert!(!s.was.present && !s.was.trust_join, "was is the file's");
    assert!(!s.dirty() && !s.save_enabled());
    // the close finds nothing to ask about
    let fx = update(&mut s, Msg::CloseAsked, at(1));
    assert!(!s.bar);
    assert!(fx.contains(&Effect::Close));
}

#[test]
fn a_fresh_save_sends_both_on_against_a_was_that_has_them_off() {
    let mut s = fresh();
    update(&mut s, Msg::Text(Field::Topic, Typed("tp".into())), clock());
    let fx = update(&mut s, Msg::Click(Button::Save), at(1));
    let (op, input) = &ops_of(&fx)[0];
    assert_eq!(*op, Op::Save);
    // Get-ChatqPhoneSetupChangeSet writes only what differs from `was`
    assert_eq!(input["form"]["present"], true);
    assert_eq!(input["was"]["present"], false);
    assert_eq!(input["form"]["trustJoin"], true);
    assert_eq!(input["was"]["trustJoin"], false);
}

#[test]
fn a_fresh_save_with_one_unticked_sends_only_the_other() {
    let mut s = fresh();
    update(&mut s, Msg::AtPc(Some("5".into())), clock());
    update(&mut s, Msg::Text(Field::Topic, Typed("tp".into())), clock());
    let fx = update(&mut s, Msg::Click(Button::Save), at(1));
    let (_, input) = &ops_of(&fx)[0];
    assert_eq!(input["form"]["present"], input["was"]["present"]);
    assert_eq!(input["form"]["trustJoin"], true);
    assert_eq!(input["was"]["trustJoin"], false);

    let mut s = fresh();
    update(&mut s, Msg::Flag(Flag::TrustJoin, false), clock());
    update(&mut s, Msg::Text(Field::Topic, Typed("tp".into())), clock());
    let fx = update(&mut s, Msg::Click(Button::Save), at(1));
    let (_, input) = &ops_of(&fx)[0];
    assert_eq!(input["form"]["present"], true);
    assert_eq!(input["was"]["present"], false);
    assert_eq!(input["form"]["trustJoin"], input["was"]["trustJoin"]);
}

#[test]
fn unticking_a_fresh_default_is_a_change_and_ticking_it_back_is_not() {
    let mut s = fresh();
    update(&mut s, Msg::AtPc(Some("5".into())), clock());
    assert!(s.dirty());
    update(&mut s, Msg::AtPc(None), clock());
    assert!(!s.dirty());
}

#[test]
fn the_save_that_wrote_them_reads_back_ticked_and_clean() {
    let mut s = fresh();
    update(&mut s, Msg::Text(Field::Topic, Typed("tp".into())), clock());
    update(&mut s, Msg::Click(Button::Save), at(1));
    let saved = with(
        with(
            with(fresh_form(), "hasTopic", json!(true)),
            "present",
            json!(true),
        ),
        "trustJoin",
        json!(true),
    );
    update(
        &mut s,
        Msg::OpDone(
            Op::Save,
            save_answer(
                saved,
                fresh_reply(),
                json!({"pair": false, "ask": null, "askHeld": false}),
            ),
        ),
        at(2),
    );
    assert!(s.form.present && s.form.trust_join && s.was.present && s.was.trust_join);
    assert!(!s.dirty());
}

#[test]
fn an_existing_config_with_the_keys_absent_opens_with_both_off() {
    // each channel alone makes a setup that is not fresh: a Join key, an
    // ntfy topic, a command
    for set in [
        json!({"hasKey": true}),
        json!({"hasTopic": true}),
        json!({"command": "notify.cmd"}),
    ] {
        let mut f = fresh_form();
        for (k, v) in set.as_object().unwrap() {
            f[k] = v.clone();
        }
        let mut s = ready_with(f, fresh_reply());
        assert!(!s.form.present && !s.form.trust_join, "{set}");
        assert!(!s.dirty());
        // a save of something else writes nothing new for them
        update(&mut s, Msg::AtPc(Some("9".into())), clock());
        let fx = update(&mut s, Msg::Click(Button::Save), at(1));
        let (_, input) = &ops_of(&fx)[0];
        assert_eq!(input["form"]["present"], input["was"]["present"], "{set}");
        assert_eq!(
            input["form"]["trustJoin"], input["was"]["trustJoin"],
            "{set}"
        );
    }
}

#[test]
fn trust_join_is_not_a_fresh_default_once_replies_were_chosen() {
    // no channel, but reply.on was set (here to false): that choice stands
    let f = with(fresh_form(), "replyFresh", json!(false));
    let s = ready_with(f, fresh_reply());
    assert!(s.form.present, "no channel: still fresh for Present");
    assert!(!s.form.trust_join);
    assert!(!s.dirty());
}

#[test]
fn a_file_that_has_the_keys_on_is_read_as_on_either_way() {
    let f = with(
        with(form_json(), "present", json!(true)),
        "trustJoin",
        json!(true),
    );
    let s = ready_with(f, fresh_reply());
    assert!(s.form.present && s.form.trust_join && !s.dirty());
}

/// A `pair` that ended with no answer may have acted: the notes say the
/// doubt's own words, never "not sent".
#[test]
fn a_doubt_is_never_called_not_sent() {
    let words = "it ended without saying how it went - the test may have been sent";
    let doubt = || Answer::failed("doubt", words);
    let said = |w: &str| Note {
        text: w.into(),
        tone: Tone::Error,
    };
    let mut s = ready();
    update(&mut s, Msg::Click(Button::Test), clock());
    update(&mut s, Msg::OpDone(Op::Test, doubt()), at(1));
    assert_eq!(s.test_note, said(words));

    for (button, op) in [(Button::Pair, Op::Pair), (Button::Qr, Op::Pairqr)] {
        let mut s = ready();
        update(&mut s, Msg::Click(button), clock());
        let saved = save_answer(
            form_json(),
            reply_json(),
            json!({"pair": true, "ask": null, "askHeld": false}),
        );
        update(&mut s, Msg::OpDone(Op::Save, saved), at(1));
        update(&mut s, Msg::OpDone(op, doubt()), at(2));
        assert_eq!(s.pair_note, said(words), "{op:?}");
    }
}

/// A window with all three secret boxes typed and Save pressed.
fn saving_typed_boxes() -> (State, Value) {
    let mut s = ready();
    for (f, v) in [
        (Field::Key, "typed-key"),
        (Field::Topic, "typed-topic"),
        (Field::Token, "typed-token"),
    ] {
        update(&mut s, Msg::Text(f, v.into()), at(1));
    }
    let fx = update(&mut s, Msg::Key(Key::CtrlS), at(1));
    let (op, input) = ops_of(&fx).remove(0);
    assert_eq!(op, Op::Save);
    (s, input)
}

fn land_read(s: &mut State, fx: &[Effect], answer: Answer) {
    assert_eq!(
        ops_of(fx).iter().map(|o| o.0).collect::<Vec<_>>(),
        [Op::Read]
    );
    let gen_ = s.read_gen;
    update(s, Msg::ReadDone { gen_, answer }, at(3));
}

/// The settings as the file has them once the typed boxes are saved.
fn saved_form() -> Value {
    let f = with(form_json(), "hasTopic", json!(true));
    with(f, "hasToken", json!(true))
}

#[test]
fn a_doubt_on_save_reads_again_and_keeps_the_typed_boxes() {
    let (mut s, sent) = saving_typed_boxes();
    let words =
        "it ended without saying how it went - the settings may be saved; look, then Save again";
    let fx = update(
        &mut s,
        Msg::OpDone(Op::Save, Answer::failed("doubt", words)),
        at(2),
    );
    assert_eq!(
        (s.status.text.as_str(), s.status.tone),
        (words, Tone::Error)
    );
    // the read alone: no second save and no helper's op by itself
    land_read(&mut s, &fx, read_ok(saved_form(), reply_json()));
    assert_eq!(s.form.key, "typed-key");
    assert_eq!(s.form.topic, "typed-topic");
    assert_eq!(s.form.token, "typed-token");
    assert!(s.dirty());
    assert_eq!(s.status.text, words);
    // `was` is stale, so Save sends the same changes
    let fx = update(&mut s, Msg::Key(Key::CtrlS), at(4));
    assert_eq!(ops_of(&fx), [(Op::Save, sent)]);
}

#[test]
fn a_save_with_no_read_takes_the_whole_form_from_the_next_read() {
    let answer = |code: Option<&str>, next: Value| {
        let mut a = json!({"ok": true, "nothing": false, "warn": null, "read": null,
            "next": next});
        if let Some(c) = code {
            a["ok"] = json!(false);
            a["code"] = json!(c);
        }
        Answer::from_json(a)
    };
    let none = json!({"pair": false, "ask": null, "askHeld": false});
    let (mut s, _) = saving_typed_boxes();
    let fx = update(
        &mut s,
        Msg::OpDone(Op::Save, answer(None, none.clone())),
        at(2),
    );
    assert!(s.status.text.starts_with("saved "));
    land_read(&mut s, &fx, read_ok(saved_form(), reply_json()));
    assert_eq!(s.form.key, "");
    assert_eq!(s.form.topic, "");
    assert!(s.was.has_topic && !s.dirty());
    // the read after that one is a plain one again
    assert!(s.full_read.is_none());

    // a held questions box stays as ticked, and no-way's replies box ticked
    let held = json!({"pair": false, "ask": "off", "askHeld": true});
    let (mut s, _) = saving_typed_boxes();
    let fx = update(
        &mut s,
        Msg::OpDone(Op::Save, answer(Some("no-way"), held)),
        at(2),
    );
    land_read(&mut s, &fx, read_ok(saved_form(), reply_json()));
    assert!(!s.form.ask && s.was.ask);
    assert!(s.form.reply && !s.was.reply_on);

    // a read that fails leaves the next one plain
    let (mut s, _) = saving_typed_boxes();
    let fx = update(&mut s, Msg::OpDone(Op::Save, answer(None, none)), at(2));
    land_read(&mut s, &fx, Answer::failed("ended", "exit 1"));
    assert!(s.full_read.is_none());
}
