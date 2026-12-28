// What puts the phone's `State` on the Settings window (docs/phone-setup-slint-spec.md
// 5, 9): the models its lists are shown through and [sync]. Every rule is in
// model.rs (a flag, an enable, a note's words); this file only sets what the
// model says and hands nothing back: a press, a tick or a typed text goes by id
// from the window (settings/view.rs), and the body it is set on is body.slint's
// `PhoneBody`, reached only through its `PhoneUi` global
// (docs/settings-window-spec.md 5.3). The widgets are the kit's
// (kit/widgets.slint), written after the console's look (spec 9).
//
// The new features of spec 7 (M7) are here too: the QR code and its picture
// (qr.rs makes the pixels), Forget and Cancel, the countdown and expiry line and
// the listener line. Each only shows what the model's `forget_visible`,
// `cancel_visible`, `qr_lines`, `countdown`, `expiry_line` and `listener_line`
// say.

use std::rc::Rc;

use chatq_core::time::Instant;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use super::model::{self, State};
use super::qr;
use crate::settings::view::{Cd, Dd, Nt, PhoneUi, SettingsWindow, Tk};

// ---------------------------------------------------------------------------
// what the model says, on the window

/// The models the lists are shown through: rows that are the same are left
/// alone, so a hovered or focused one keeps both through a poll (B25).
pub struct Models {
    devices: Rc<VecModel<Tk>>,
    say: Rc<VecModel<Tk>>,
    may: Rc<VecModel<Tk>>,
    events: Rc<VecModel<Tk>>,
    urgent: Rc<VecModel<Tk>>,
    also: Rc<VecModel<Tk>>,
    atpc: Rc<VecModel<Tk>>,
    marks: Rc<VecModel<f32>>,
    cands: Rc<VecModel<Cd>>,
    cand_rev: std::cell::Cell<Option<u32>>,
    /// the code's rows (hashed) and the pixels a module has: the picture is
    /// made again only when either changes (7.1)
    qr_key: std::cell::Cell<Option<(u64, u32)>>,
}

impl Models {
    pub fn new(ui: &SettingsWindow) -> Models {
        let p = ui.global::<PhoneUi>();
        let m = Models {
            devices: Rc::default(),
            say: Rc::default(),
            may: Rc::default(),
            events: Rc::default(),
            urgent: Rc::default(),
            also: Rc::default(),
            atpc: Rc::default(),
            marks: Rc::default(),
            cands: Rc::default(),
            cand_rev: std::cell::Cell::new(None),
            qr_key: std::cell::Cell::new(None),
        };
        p.set_devices(ModelRc::from(m.devices.clone()));
        p.set_say(ModelRc::from(m.say.clone()));
        p.set_may(ModelRc::from(m.may.clone()));
        p.set_events(ModelRc::from(m.events.clone()));
        p.set_urgent(ModelRc::from(m.urgent.clone()));
        p.set_also(ModelRc::from(m.also.clone()));
        p.set_atpc(ModelRc::from(m.atpc.clone()));
        p.set_usage_marks(ModelRc::from(m.marks.clone()));
        p.set_cands(ModelRc::from(m.cands.clone()));
        m
    }
}

/// `new` into `model`: only the rows that differ are set, and a different
/// count makes the list again.
fn diff<T: Clone + PartialEq + 'static>(model: &VecModel<T>, new: Vec<T>) {
    if model.row_count() == new.len() {
        for (i, row) in new.into_iter().enumerate() {
            if model.row_data(i).as_ref() != Some(&row) {
                model.set_row_data(i, row);
            }
        }
    } else {
        model.set_vec(new);
    }
}

fn nt(n: &model::Note) -> Nt {
    Nt {
        text: n.text.as_str().into(),
        tone: n.tone.name().into(),
    }
}

/// A text the user may be typing in is set only when it differs, so the box
/// keeps its caret and its composition.
fn put(now: SharedString, new: &str, set: impl FnOnce(SharedString)) {
    if now.as_str() != new {
        set(new.into());
    }
}

/// What a list's closed box says (the dropdown's words): the labels chosen
/// joined by ", ", "none" for nothing, "all" when every row is and there are
/// more than two.
fn dd(rows: &[Tk]) -> Dd {
    let on: Vec<&str> = rows
        .iter()
        .filter(|r| r.on)
        .map(|r| r.text.as_str())
        .collect();
    let summary = if on.is_empty() {
        "none".to_string()
    } else if on.len() == rows.len() && rows.len() > 2 {
        "all".to_string()
    } else {
        on.join(", ")
    };
    Dd {
        summary: summary.into(),
        // a box with no row to choose opens nothing
        enabled: rows.iter().any(|r| r.enabled),
    }
}

/// The tooltip of the "Phone may" box and of the "Also alert on" box.
pub const TIP_MAY: &str = "What the phone may do once paired";
pub const TIP_ALSO: &str = "More alerts besides the jobs' own";

/// What the closed "Phone may" and "Also alert on" boxes say: the ticked
/// rows by their short words, joined by ", ", `nothing` when none is.
fn picked(rows: &[Tk], short: &[&str]) -> Dd {
    let on: Vec<&str> = rows
        .iter()
        .zip(short)
        .filter(|(r, _)| r.on)
        .map(|(_, w)| *w)
        .collect();
    Dd {
        summary: if on.is_empty() {
            "nothing".into()
        } else {
            on.join(", ").into()
        },
        enabled: rows.iter().any(|r| r.enabled),
    }
}

/// The short words of the "Phone may" rows, in row order (Permit, Ask,
/// PermitChats, Full, Compose), and the order the flags are in.
pub const MAY_SHORT: [&str; 5] = [
    "tool calls",
    "questions",
    "my chats",
    "whole answer",
    "queue",
];
pub const MAY_FLAGS: [model::Flag; 5] = [
    model::Flag::Permit,
    model::Flag::Ask,
    model::Flag::PermitChats,
    model::Flag::Full,
    model::Flag::Compose,
];

/// The "Also alert on" rows' short words and flags (Live, Reset, Toast).
pub const ALSO_SHORT: [&str; 3] = ["my own chats", "limit reset", "desktop toast"];
pub const ALSO_FLAGS: [model::Flag; 3] =
    [model::Flag::Live, model::Flag::Reset, model::Flag::Toast];

/// The "Phone may" rows: each keeps its label, tooltip, flag and enable of
/// the tick it was (Permit, Ask and PermitChats follow the reply box, C18 and
/// C20).
fn may_rows(s: &State) -> Vec<Tk> {
    let f = &s.form;
    let idle = !s.reading_first;
    let hint = s.permit_hint();
    let row = |text: &str, tip: String, on: bool, enabled: bool| Tk {
        text: text.into(),
        tip: tip.into(),
        on,
        enabled: idle && enabled,
    };
    vec![
        row(
            "Approve tool calls from the phone",
            format!("This lets the phone make a command run on this PC. Safer with the reply page served from a site of your own - the README says how. Off: a run that needs a permission stops as needs input. {hint}"),
            f.permit,
            s.permit_enabled(),
        ),
        row(
            "Answer Claude's questions from the phone",
            "This lets the phone answer for you in a chat. Safer with the reply page served from a site of your own - the README says how. A question in a chat you run yourself shows on the phone with its choices. First answer counts, phone or PC. Adds a small Claude Code plugin.".into(),
            f.ask,
            s.ask_enabled(),
        ),
        row(
            "Approve tool calls in your own chats",
            "Allow on the phone runs a command on this PC. A permission prompt in a chat you run yourself, in VS Code or a terminal, shows on the phone too; the prompt on the PC stays and the first answer wins. Adds a small Claude Code plugin.".into(),
            f.permit_chats,
            s.permit_chats_enabled(),
        ),
        row(
            "Show Claude's whole answer on the phone",
            "With done, needs input, failed and limited: the reply page shows the whole answer, not the alert's excerpt. Sealed; ntfy.sh keeps it 12 hours (3 for a long one).".into(),
            f.full,
            true,
        ),
        row(
            "Let the phone queue to any chat, or start one",
            "The reply page opened from a bookmark shows the overlay's board: queue to any chat, act on the queue, start a chat in a folder chatq knows.".into(),
            f.compose,
            true,
        ),
    ]
}

/// The "Also alert on" rows, each as the tick it was.
fn also_rows(s: &State) -> Vec<Tk> {
    let f = &s.form;
    let idle = !s.reading_first;
    let row = |text: &str, tip: &str, on: bool| Tk {
        text: text.into(),
        tip: tip.into(),
        on,
        enabled: idle,
    };
    vec![
        row(
            "Chats I run myself, when I'm away",
            "A chat in VS Code that waits on you, or finishes, while you are away - not only the ones chatq runs. The overlay watches them.",
            f.live,
        ),
        row(
            "When a limit resets with prompts queued",
            "Ten minutes before a limit resets with prompts queued - with Send now - and when it does",
            f.reset,
        ),
        row(
            "Desktop toast",
            "A Windows notification here for every alert - nothing leaves this PC",
            f.toast,
        ),
    ]
}

/// The event's tooltip in C23.
fn event_tip(ev: &str) -> String {
    if ev == "limited" {
        "the limit came back mid-run, or ended a chat you run yourself; auto-continue continues it when one is queued".into()
    } else {
        format!(
            "Send '{ev}' alerts to the phone - unticked, only the toast and your command get them"
        )
    }
}

/// A box's time as the part of the day it is at, -1 when it is not one: read as
/// loosely as a Save takes it (7:00 as 07:00, ConvertTo-ChatqClock -Loose).
fn day_at(text: &str) -> f32 {
    let time = || {
        let (h, m) = text.trim().split_once(':')?;
        let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if !matches!(h.len(), 1 | 2) || m.len() != 2 || !digits(h) || !digits(m) {
            return None;
        }
        let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    };
    time().map_or(-1.0, |min| min as f32 / 1440.0)
}

/// The "Usage at" boxes' thresholds as parts of a full window: each box that
/// holds a percent a Save takes, 1 to 99.
fn usage_marks(boxes: &[String]) -> Vec<f32> {
    boxes
        .iter()
        .filter_map(|b| b.trim().parse::<u8>().ok())
        .filter(|p| (1..=99).contains(p))
        .map(|p| f32::from(p) / 100.0)
        .collect()
}

/// The "At this PC" rows ([model::State::at_pc_choices]), the one in force on.
fn at_pc_rows(s: &State) -> Vec<Tk> {
    let now = s.at_pc();
    let idle = !s.reading_first;
    s.at_pc_choices()
        .into_iter()
        .map(|c| {
            let (text, tip) = match &c {
                None => (
                    "send".to_string(),
                    "Send even while I use this PC: it goes to the phone as soon as it happens. A window still reloads only once you are away.",
                ),
                Some(min) => (
                    format!("quiet for {min} min"),
                    "Keyboard or mouse used this recently means you are here: the phone stays quiet. 0 always sends.",
                ),
            };
            Tk {
                text: text.into(),
                tip: tip.into(),
                on: c == now,
                enabled: idle,
            }
        })
        .collect()
}

/// Everything the window shows, from the model's state at `now`.
pub fn sync(ui: &SettingsWindow, m: &Models, s: &State, now: Instant) {
    let p = ui.global::<PhoneUi>();
    let f = &s.form;
    let idle = !s.reading_first;
    p.set_idle(idle);
    p.set_job_free(!s.busy());
    p.set_find_on(s.find_enabled());
    p.set_find_label(
        if s.find_enabled() {
            "Find devices"
        } else {
            "Finding..."
        }
        .into(),
    );
    p.set_say_panel_on(s.say_panel_enabled());
    p.set_times_on(s.quiet_times_enabled());
    p.set_usage_at_on(s.usage_at_enabled());
    p.set_task_min_on(s.task_min_enabled());
    p.set_save_on(s.save_enabled());
    p.set_bar_shown(s.bar);
    if !s.bar {
        p.set_bar_focus(0);
    }
    p.set_tab(s.tab.index() as i32);
    p.set_retry_on(s.retry_visible());
    p.set_retry_enabled(s.retry_enabled());

    put(p.get_key_text(), &f.key, |t| p.set_key_text(t));
    put(p.get_topic_text(), &f.topic, |t| p.set_topic_text(t));
    put(p.get_server_text(), &f.server, |t| p.set_server_text(t));
    put(p.get_token_text(), &f.token, |t| p.set_token_text(t));
    put(p.get_command_text(), &f.command, |t| p.set_command_text(t));
    put(p.get_tunnel_text(), &f.tunnel, |t| p.set_tunnel_text(t));
    put(p.get_relay_text(), &f.relay, |t| p.set_relay_text(t));
    // the row's boxes are the parts of the one comma text
    let boxes = f.usage_boxes();
    p.set_usage_at_n(boxes.len() as i32);
    let box_at = |i: usize| boxes.get(i).map_or("", String::as_str);
    put(p.get_usage_at_text(), box_at(0), |t| p.set_usage_at_text(t));
    put(p.get_usage_at_text_2(), box_at(1), |t| {
        p.set_usage_at_text_2(t)
    });
    put(p.get_usage_at_text_3(), box_at(2), |t| {
        p.set_usage_at_text_3(t)
    });
    put(p.get_task_min_text(), &f.task_min, |t| {
        p.set_task_min_text(t)
    });
    put(p.get_from_text(), &f.from, |t| p.set_from_text(t));
    put(p.get_to_text(), &f.to, |t| p.set_to_text(t));
    p.set_key_ghost(s.key_ghost().0.into());
    p.set_topic_ghost(s.topic_ghost().0.into());
    p.set_token_ghost(s.token_ghost().0.into());
    p.set_server_ghost(s.server_ghost().0.into());

    p.set_command_links(f.command_links);
    p.set_reply(f.reply);
    p.set_trust_join(f.trust_join);
    p.set_listen(f.listen);
    p.set_usage(f.usage);
    p.set_tasks(f.tasks);
    p.set_quiet_hours(f.quiet_hours);
    p.set_quiet_from_at(day_at(&f.from));
    p.set_quiet_to_at(day_at(&f.to));
    diff(&m.marks, usage_marks(&boxes));
    let at_pc = at_pc_rows(s);
    p.set_atpc_dd(dd(&at_pc));
    diff(&m.atpc, at_pc);

    let rows: Vec<Tk> = s
        .devices
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| Tk {
            text: model::device_row(&r.id, &r.name, &r.model).into(),
            tip: "Up to 5 devices, or one group".into(),
            on: s.devices.ticks.contains(&i),
            enabled: idle,
        })
        .collect();
    p.set_devices_dd(dd(&rows));
    diff(&m.devices, rows);
    let ticks = |all: &[String],
                 on: &[String],
                 tip: &dyn Fn(&str) -> String,
                 usable: &dyn Fn(&str) -> bool|
     -> Vec<Tk> {
        all.iter()
            .map(|ev| Tk {
                text: ev.as_str().into(),
                tip: tip(ev).into(),
                on: on.contains(ev),
                enabled: idle && usable(ev),
            })
            .collect()
    };
    let events = ticks(&s.was.all_events, &f.events, &event_tip, &|_| true);
    p.set_events_dd(dd(&events));
    diff(&m.events, events);
    let say = ticks(
        &s.was.say_events,
        &f.say,
        &|ev| format!("Join reads '{ev}' alerts out loud on the phone"),
        &|ev| s.say_panel_enabled() && s.say_enabled(ev),
    );
    p.set_say_dd(dd(&say));
    diff(&m.say, say);
    let may = may_rows(s);
    p.set_may_dd(picked(&may, &MAY_SHORT));
    p.set_may_tip(TIP_MAY.into());
    diff(&m.may, may);
    let also = also_rows(s);
    p.set_also_dd(picked(&also, &ALSO_SHORT));
    p.set_also_tip(TIP_ALSO.into());
    diff(&m.also, also);
    let urgent = ticks(
        &s.was.all_events,
        &f.urgent,
        &|ev| format!("Send '{ev}' alerts to the phone during quiet hours all the same"),
        &|ev| s.urgent_enabled(ev),
    );
    p.set_urgent_dd(dd(&urgent));
    diff(&m.urgent, urgent);

    // the candidates: made again only when their id, code or label changed
    if m.cand_rev.get() != Some(s.cand_rev) {
        m.cand_rev.set(Some(s.cand_rev));
        let cands: Vec<Cd> = s
            .cands
            .iter()
            .map(|c| Cd {
                id: c.id.as_str().into(),
                code: c.code.as_str().into(),
                label: c.label.as_str().into(),
                time: s.cand_time(c).into(),
                tip: s.cand_tip(c).into(),
                confirm_tip: State::confirm_tip(c).into(),
            })
            .collect();
        m.cands.set_vec(cands);
    }
    p.set_cand_hint("Confirm only the code your phone shows - any other is someone else's.".into());

    p.set_device_note(nt(&s.device_note));
    p.set_test_note(nt(&s.test_note));
    p.set_say_note(nt(&s.say_note()));
    p.set_reply_status(nt(&s.reply_note(now)));
    p.set_pair_note(nt(&s.pair_note));
    p.set_server_note(nt(&s.server_note()));
    p.set_relay_note(nt(&s.relay_note()));
    p.set_status(nt(&s.status));
    p.set_permit_hint(s.permit_hint().into());

    // 7.2, 7.3, 7.4: what the new buttons and lines say is the model's
    p.set_forget_on(s.forget_visible(now));
    p.set_cancel_on(s.cancel_visible(now));
    p.set_forget_ask(s.forget_asked && s.forget_visible(now));
    p.set_count_note(match (s.countdown(now), s.expiry_line()) {
        (Some(c), _) => Nt {
            text: c.into(),
            tone: "dim".into(),
        },
        (None, Some(e)) => Nt {
            text: e.into(),
            tone: "warn".into(),
        },
        (None, None) => Nt::default(),
    });
    p.set_listener_note(match s.listener_line() {
        Some(l) => Nt {
            text: l.into(),
            tone: "warn".into(),
        },
        None => Nt::default(),
    });
    sync_qr(ui, m, s);
}

/// 7.1: the code as a picture of whole modules at this window's scale, or none.
fn sync_qr(ui: &SettingsWindow, m: &Models, s: &State) {
    let p = ui.global::<PhoneUi>();
    use std::hash::{Hash, Hasher};
    let shown = s.qr.as_ref().zip(s.qr_lines()).and_then(|(q, lines)| {
        let scale = ui.window().scale_factor();
        let mp = qr::module_px(scale);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        q.rows.hash(&mut h);
        let key = (h.finish(), mp);
        let (side, rgba) = qr::pixels(&q.rows, mp)?;
        if m.qr_key.get() != Some(key) {
            m.qr_key.set(Some(key));
            let buf =
                slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(&rgba, side, side);
            p.set_qr_img(slint::Image::from_rgba8(buf));
        }
        p.set_qr_side(side as f32 / scale);
        p.set_qr_info(format!("version {} size {}", q.version, q.size).into());
        p.set_qr_line1(lines.0.into());
        p.set_qr_line2(lines.1.into());
        Some(())
    });
    if shown.is_none() {
        m.qr_key.set(None);
        p.set_qr_img(slint::Image::default());
        p.set_qr_info(SharedString::new());
    }
    p.set_qr_shown(shown.is_some());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phone::model::{Answer, Msg, update};
    use crate::scene;
    use crate::settings::pages::{PageId, sidebar, tabs};
    use crate::settings::view::{Icons, entries, paint};
    use serde_json::json;

    /// How wide the pictures are: the window at the width it opens at.
    const W: u32 = 760;

    /// A window with the phone pages shown, as the shell shows them.
    fn window() -> (SettingsWindow, Rc<MinimalSoftwareWindow>) {
        let (ui, win) = scene::golden::component(|| SettingsWindow::new().unwrap());
        ui.global::<PhoneUi>().set_shown(true);
        (ui, win)
    }

    /// The window's sidebar and heading for the tab `s` shows, as the shell
    /// sets them.
    fn frame(ui: &SettingsWindow, s: &State) {
        let dir = crate::maint::scratch("phone-view", "frame");
        let maint = crate::maint::pages::State::new(
            &crate::settings::Args::default(),
            &dir.join("setup"),
            "test",
            None,
            "2026-12-22",
        );
        let page = PageId::of_tab(s.tab);
        let items = entries(&sidebar(page, &maint, s, false));
        ui.set_pages(ModelRc::from(Rc::new(VecModel::from(items))));
        let tabs = entries(&tabs(page, s));
        ui.set_tabs(ModelRc::from(Rc::new(VecModel::from(tabs))));
        ui.set_heading(page.heading().into());
    }

    /// The height a picture of the whole body is: the heading and tabs, the body, the
    /// footer (with the unsaved bar, and the row under it only for a note or
    /// Retry).
    fn whole(ui: &SettingsWindow, s: &State) -> u32 {
        let foot = match s.bar {
            false => 44.0,
            true if s.status.text.is_empty() && !s.retry_visible() => 52.0,
            true => 90.0,
        };
        (ui.get_phone_body_h() + 80.0 + foot).ceil() as u32
    }

    /// The bin the Forget button draws is the bin the HUD draws: the literal
    /// in `Icons` is copied from art.rs, and this is what stops it drifting.
    #[test]
    fn the_bin_icon_is_the_art_bin() {
        let (ui, _win) = window();
        let icons = ui.global::<Icons>();
        assert_eq!(icons.get_bin().as_str(), crate::art::bin_glyph().svg());
        let raw = |d: slint::SharedString| crate::art::Shape::parse(d.as_str()).svg();
        assert_eq!(
            raw(icons.get_close()),
            crate::art::button_raw_svg("close", false),
            "the close x"
        );
        assert_eq!(
            icons.get_pair().as_str(),
            crate::art::pair_glyph().svg(),
            "the chain link"
        );
        assert_eq!(
            icons.get_qr().as_str(),
            crate::art::qr_glyph().svg(),
            "the QR mark"
        );
        assert_eq!(
            icons.get_plus().as_str(),
            crate::art::plus_glyph().svg(),
            "the add plus"
        );
    }

    /// The new glyphs are strokes inside the 10 x 10 box the buttons draw
    /// them in, with room for the stroke.
    #[test]
    fn the_pair_and_qr_glyphs_stay_in_their_box() {
        for (name, g) in [
            ("pair", crate::art::pair_glyph()),
            ("qr", crate::art::qr_glyph()),
            ("plus", crate::art::plus_glyph()),
        ] {
            let (l, t, r, b) = g.bounds().unwrap();
            assert!(
                l >= 0.5 && t >= 0.5 && r <= 9.5 && b <= 9.5,
                "{name}: {l} {t} {r} {b}"
            );
        }
    }

    fn form() -> serde_json::Value {
        json!({
            "hasKey": false, "device": "", "deviceName": "", "devices": [],
            "allEvents": ["done", "failed", "question", "limited"],
            "events": ["done", "failed", "question"],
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

    fn reply() -> serde_json::Value {
        json!({"linkChannel": false, "phoneChannel": false, "paired": false, "pairId": null,
               "until": null, "trusted": false, "qr": false, "status": "not paired", "candidates": []})
    }

    fn opened(dark: bool, read: bool) -> (State, chrono::DateTime<chrono::Utc>) {
        let now = chrono::Utc::now();
        let mut s = State::new();
        update(&mut s, Msg::Open, now);
        if read {
            let answer = Answer::good(json!({"form": form(), "reply": reply()}));
            update(&mut s, Msg::ReadDone { gen_: 1, answer }, now);
            assert!(!s.reading_first);
        }
        let _ = dark;
        (s, now)
    }

    /// The window is drawn off screen (no real window): the first look and a
    /// read one, in both palettes, each a picture with more than its ground.
    #[test]
    fn the_window_draws_reading_and_read_in_both_looks() {
        for dark in [true, false] {
            let (ui, win) = window();
            paint(&ui, dark);
            let models = Models::new(&ui);
            for read in [false, true] {
                let (s, now) = opened(dark, read);
                sync(&ui, &models, &s, now);
                let rgb = scene::golden::render(&ui, &win, W, 900);
                let ground = &rgb[..3];
                assert!(
                    rgb.chunks(3).any(|p| p != ground),
                    "dark={dark} read={read}: nothing but the ground was drawn"
                );
            }
        }
    }

    #[test]
    fn a_read_fills_the_lists_and_rules_the_enables() {
        let (ui, win) = window();
        paint(&ui, true);
        let models = Models::new(&ui);
        let (mut s, now) = opened(true, true);
        sync(&ui, &models, &s, now);
        let _ = scene::golden::render(&ui, &win, W, 900);
        assert_eq!(ui.global::<PhoneUi>().get_events().row_count(), 4);
        assert!(ui.global::<PhoneUi>().get_events().row_data(0).unwrap().on);
        assert!(
            !ui.global::<PhoneUi>().get_events().row_data(3).unwrap().on,
            "limited was not ticked"
        );
        // Say: no key, so no box is live; Urgent: quiet hours off, none is
        assert!(
            !ui.global::<PhoneUi>()
                .get_say()
                .row_data(0)
                .unwrap()
                .enabled
        );
        assert!(
            !ui.global::<PhoneUi>()
                .get_urgent()
                .row_data(0)
                .unwrap()
                .enabled
        );
        assert!(!ui.global::<PhoneUi>().get_save_on());
        // Permit, Ask and PermitChats follow the reply box (C18, C20)
        let enabled = |i: usize| {
            ui.global::<PhoneUi>()
                .get_may()
                .row_data(i)
                .unwrap()
                .enabled
        };
        assert!(
            !enabled(0) && !enabled(1) && !enabled(2),
            "Permit, Ask and PermitChats need the reply box"
        );
        assert!(enabled(3) && enabled(4), "Full and Compose do not");
        update(&mut s, Msg::Flag(model::Flag::Reply, true), now);
        update(&mut s, Msg::Flag(model::Flag::QuietHours, true), now);
        sync(&ui, &models, &s, now);
        assert!(enabled(0) && enabled(1) && enabled(2));
        assert!(ui.global::<PhoneUi>().get_times_on());
        assert!(
            ui.global::<PhoneUi>()
                .get_urgent()
                .row_data(0)
                .unwrap()
                .enabled
        );
        assert!(ui.global::<PhoneUi>().get_save_on());
        // a job disables the buttons that need none (B8): Send test saves
        // first, so it is one
        update(&mut s, Msg::Click(model::Button::Test), now);
        sync(&ui, &models, &s, now);
        assert!(!ui.global::<PhoneUi>().get_job_free());
        assert!(!ui.global::<PhoneUi>().get_save_on());
    }

    /// The first look says it is reading and has every control off (6.1).
    #[test]
    fn while_reading_every_control_is_off_and_status_says_so() {
        let (ui, win) = window();
        paint(&ui, false);
        let models = Models::new(&ui);
        let (s, now) = opened(false, false);
        sync(&ui, &models, &s, now);
        let _ = scene::golden::render(&ui, &win, W, 900);
        assert!(!ui.global::<PhoneUi>().get_idle());
        assert_eq!(
            ui.global::<PhoneUi>().get_status().text,
            "reading the settings..."
        );
    }

    /// Retry is in the footer beside the warning only after a first read has
    /// failed, and presses as `Retry`; it is off while the retry runs.
    #[test]
    fn retry_shows_beside_the_warning_of_a_failed_first_read() {
        let (ui, win) = window();
        paint(&ui, true);
        let models = Models::new(&ui);
        let (mut s, now) = opened(true, false);
        sync(&ui, &models, &s, now);
        let _ = scene::golden::render(&ui, &win, W, 900);
        assert!(!ui.global::<PhoneUi>().get_retry_on());
        let answer = Answer::failed("load", "the backend would not load");
        update(&mut s, Msg::ReadDone { gen_: 1, answer }, now);
        sync(&ui, &models, &s, now);
        let _ = scene::golden::render(&ui, &win, W, 900);
        assert!(
            ui.global::<PhoneUi>().get_retry_on() && ui.global::<PhoneUi>().get_retry_enabled()
        );
        assert_eq!(ui.global::<PhoneUi>().get_status().tone, "warn");
        update(&mut s, Msg::Click(model::Button::Retry), now);
        sync(&ui, &models, &s, now);
        assert!(
            ui.global::<PhoneUi>().get_retry_on() && !ui.global::<PhoneUi>().get_retry_enabled()
        );
        let answer = Answer::good(json!({"form": form(), "reply": reply()}));
        update(&mut s, Msg::ReadDone { gen_: 1, answer }, now);
        sync(&ui, &models, &s, now);
        assert!(
            !ui.global::<PhoneUi>().get_retry_on() && !ui.global::<PhoneUi>().get_retry_enabled()
        );
    }

    /// `put` leaves a box alone when the text is equal (the caret and the
    /// composition stay), and sets it when it differs.
    #[test]
    fn put_does_not_set_a_box_whose_text_is_equal() {
        let mut calls = 0;
        put("abc".into(), "abc", |_| calls += 1);
        assert_eq!(calls, 0);
        put("abc".into(), "abd", |t| {
            calls += 1;
            assert_eq!(t, "abd");
        });
        assert_eq!(calls, 1);
    }

    // ---- the goldens (spec 10.1 G): the window at the width it opens at, as
    // tall as it asks to be up to a work area's height of 900

    /// A first setup: no key saved, the reply box ticked for the first time
    /// (B16) and the read is the one a fresh config gives.
    fn first_setup() -> State {
        let mut f = form();
        f["hasKey"] = json!(false);
        f["replyFresh"] = json!(true);
        f["replyOn"] = json!(false);
        let now = chrono::Utc::now();
        let mut s = State::new();
        update(&mut s, Msg::Open, now);
        let answer = Answer::good(json!({"form": f, "reply": reply()}));
        update(&mut s, Msg::ReadDone { gen_: 1, answer }, now);
        s
    }

    /// A phone paired: the key saved, replies on, a pairing that is done.
    fn paired() -> State {
        let mut f = form();
        f["hasKey"] = json!(true);
        f["device"] = json!("aaaa1111");
        f["deviceName"] = json!("Pixel 8");
        f["replyOn"] = json!(true);
        let mut r = reply();
        r["linkChannel"] = json!(true);
        r["phoneChannel"] = json!(true);
        r["paired"] = json!(true);
        r["status"] = json!("paired with Pixel 8");
        let now = chrono::Utc::now();
        let mut s = State::new();
        update(&mut s, Msg::Open, now);
        let answer = Answer::good(json!({"form": f, "reply": r}));
        update(&mut s, Msg::ReadDone { gen_: 1, answer }, now);
        s
    }

    fn golden(name: &str, dark: bool, s: &State) {
        golden_at(name, dark, s, chrono::Utc::now());
    }

    /// The window with the phone page of `s`'s tab in it, drawn whole (the
    /// window would scroll the body), at a clock of its own: a picture with a
    /// countdown in it cannot follow the real one.
    fn golden_at(name: &str, dark: bool, s: &State, now: chrono::DateTime<chrono::Utc>) {
        let (ui, win) = window();
        paint(&ui, dark);
        let models = Models::new(&ui);
        frame(&ui, s);
        sync(&ui, &models, s, now);
        // the first picture lays the content out; its height is then known
        let _ = scene::golden::render(&ui, &win, W, 900);
        let h = whole(&ui, s);
        let rgb = scene::golden::render(&ui, &win, W, h);
        scene::golden::check(name, W, h, &rgb);
    }

    #[test]
    fn golden_phone_reading() {
        let (s, _) = opened(true, false);
        golden("golden_phone_reading", true, &s);
    }

    /// A first read that failed: the warning, and Retry beside it.
    #[test]
    fn golden_phone_read_failed() {
        let (mut s, now) = opened(true, false);
        let answer = Answer::failed("load", "the backend would not load");
        update(&mut s, Msg::ReadDone { gen_: 1, answer }, now);
        assert!(s.retry_visible());
        golden_at("golden_phone_read_failed", true, &s, now);
    }

    #[test]
    fn golden_phone_first_setup_dark() {
        golden("golden_phone_first_setup_dark", true, &first_setup());
    }

    #[test]
    fn golden_phone_first_setup_light() {
        golden("golden_phone_first_setup_light", false, &first_setup());
    }

    /// The unsaved-changes bar over the footer (C43 to C46).
    #[test]
    fn golden_phone_bar() {
        let mut s = paired();
        let now = chrono::Utc::now();
        update(&mut s, Msg::AtPc(None), now);
        update(&mut s, Msg::CloseAsked, now);
        assert!(s.bar);
        golden("golden_phone_bar", true, &s);
    }

    /// The state shown on a tab.
    fn on(mut s: State, t: model::Tab) -> State {
        s.tab = t;
        s
    }

    /// At the smallest size the window can be dragged to, no phone page runs
    /// into its right margin, and the footer's last button is there to press:
    /// Close, and Keep editing on the unsaved bar.
    #[test]
    fn the_smallest_window_clips_no_phone_page_and_no_button() {
        const W: u32 = 640;
        const H: u32 = 420;
        for tab in model::Tab::ALL {
            for bar in [false, true] {
                let mut s = on(paired(), tab);
                let now = chrono::Utc::now();
                if bar {
                    update(&mut s, Msg::AtPc(None), now);
                    update(&mut s, Msg::CloseAsked, now);
                    s.tab = tab;
                }
                assert_eq!(s.bar, bar);
                let (ui, win) = window();
                paint(&ui, true);
                let models = Models::new(&ui);
                frame(&ui, &s);
                sync(&ui, &models, &s, now);
                let heard: Rc<std::cell::RefCell<Vec<String>>> = Rc::default();
                let h = heard.clone();
                ui.global::<PhoneUi>()
                    .on_press(move |id| h.borrow_mut().push(id.to_string()));
                let h = heard.clone();
                ui.on_close_asked(move || h.borrow_mut().push("close".into()));
                // the first picture lays the page out
                let _ = scene::golden::render(&ui, &win, W, H);
                let rgb = scene::golden::render(&ui, &win, W, H);
                let at = |x: u32, y: u32| {
                    let i = ((y * W + x) * 3) as usize;
                    &rgb[i..i + 3]
                };
                let foot = ui.get_foot_h();
                for y in 0..H - foot.ceil() as u32 {
                    for x in W - 17..W - 7 {
                        assert_eq!(at(x, y), at(W - 8, 0), "{tab:?} {bar}: drawn at {x}, {y}");
                    }
                }
                let (right, y) = match bar {
                    false => (14.0, foot / 2.0),
                    true => (24.0, foot - 26.0),
                };
                click(&win, W as f32 - right - 12.0, H as f32 - y);
                let want = if bar { "BarKeep" } else { "close" };
                assert_eq!(*heard.borrow(), [want], "{tab:?} {bar}");
            }
        }
    }

    /// At the smallest size each tab scrolls by its own length: Replies fits
    /// and has no bar at the right edge, though Connections has one, and a tab
    /// come to from one that was scrolled is shown from its top.
    #[test]
    fn a_phone_tab_scrolls_by_its_own_length() {
        const W: u32 = 640;
        const H: u32 = 420;
        let now = chrono::Utc::now();
        let (ui, win) = window();
        paint(&ui, true);
        let models = Models::new(&ui);
        let show = |tab| {
            let s = on(paired(), tab);
            frame(&ui, &s);
            sync(&ui, &models, &s, now);
            slint::platform::update_timers_and_animations();
            let _ = scene::golden::render(&ui, &win, W, H);
            slint::platform::update_timers_and_animations();
            scene::golden::render(&ui, &win, W, H)
        };
        // the bar is drawn in the last six pixels of the page
        let bar = |rgb: &[u8]| {
            let foot = ui.get_foot_h().ceil() as u32;
            let at = |x: u32, y: u32| {
                let i = ((y * W + x) * 3) as usize;
                rgb[i..i + 3].to_vec()
            };
            (0..H - foot).any(|y| at(W - 4, y) != at(W - 8, 0))
        };
        let replies = show(model::Tab::Replies);
        assert!(!bar(&replies), "Replies fits");
        assert!(bar(&show(model::Tab::Connections)), "Connections does not");
        win.dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(400.0, 200.0),
            delta_x: 0.0,
            delta_y: -300.0,
        });
        let again = show(model::Tab::Replies);
        assert!(again == replies, "Replies is shown from its top");
    }

    /// Each tab in both looks (G): the window is as tall on every one, the
    /// tallest tab's body.
    fn golden_tab(tab: model::Tab, dark: bool) {
        let name = format!(
            "golden_phone_tab_{}_{}",
            tab.name().to_lowercase(),
            if dark { "dark" } else { "light" }
        );
        golden(&name, dark, &on(paired(), tab));
    }

    #[test]
    fn golden_phone_tab_connections_dark() {
        golden_tab(model::Tab::Connections, true);
    }

    #[test]
    fn golden_phone_tab_connections_light() {
        golden_tab(model::Tab::Connections, false);
    }

    #[test]
    fn golden_phone_tab_replies_dark() {
        golden_tab(model::Tab::Replies, true);
    }

    #[test]
    fn golden_phone_tab_replies_light() {
        golden_tab(model::Tab::Replies, false);
    }

    #[test]
    fn golden_phone_tab_alerts_dark() {
        golden_tab(model::Tab::Alerts, true);
    }

    #[test]
    fn golden_phone_tab_alerts_light() {
        golden_tab(model::Tab::Alerts, false);
    }

    /// The "Usage at" row full: 75, 90 and 95, an x on each box, no +, and the
    /// VS Code tasks row under it.
    #[test]
    fn golden_phone_usage_three_dark() {
        let mut s = on(paired(), model::Tab::Alerts);
        s.form.usage_at = "75, 90, 95".into();
        golden("golden_phone_usage_three_dark", true, &s);
    }

    fn note(text: &str) -> model::Note {
        model::Note {
            text: text.into(),
            tone: model::Tone::Ok,
        }
    }

    /// A save that went through, with quiet hours over midnight, three usage
    /// thresholds and a quiet time that is none of the set ones: `saved 14:05` in
    /// words alone, both bars and the box's own choice.
    #[test]
    fn golden_phone_saved_dark() {
        let mut s = on(paired(), model::Tab::Alerts);
        s.form.quiet_hours = true;
        (s.form.from, s.form.to) = ("22:00".into(), "07:00".into());
        s.form.usage = true;
        s.form.usage_at = "75, 90, 95".into();
        (s.form.present, s.form.quiet) = (false, "7".into());
        s.status = note("saved 14:05");
        golden("golden_phone_saved_dark", true, &s);
    }

    /// The "At this PC" box open: `send`, the set times, the saved one ticked.
    #[test]
    fn golden_phone_at_pc_open_dark() {
        golden_open(
            "golden_phone_at_pc_open_dark",
            true,
            &on(paired(), model::Tab::Alerts),
            "atpc",
        );
    }

    /// The bars' parts: a time as its part of the day, read as a Save takes
    /// it, and each threshold that is a percent.
    #[test]
    fn the_bars_read_the_boxes() {
        assert_eq!(day_at("00:00"), 0.0);
        assert_eq!(day_at(" 06:00 "), 0.25);
        assert_eq!(day_at("7:00"), day_at("07:00"));
        assert_eq!(day_at("18:00"), 0.75);
        for bad in ["", "24:00", "12:60", "12", "12:5", "+1:00", "ab:cd"] {
            assert_eq!(day_at(bad), -1.0, "{bad:?}");
        }
        let boxes = ["75", "", "100", "0", "9x", "90"].map(String::from);
        assert_eq!(usage_marks(&boxes), [0.75, 0.9]);
    }

    /// The dots of the strip: an unsaved change on Replies, a field in error
    /// on Alerts (a refused Save), the Connections tab shown.
    #[test]
    fn golden_phone_tab_dots() {
        let mut s = paired();
        let now = chrono::Utc::now();
        update(&mut s, Msg::Flag(model::Flag::Full, false), now);
        update(&mut s, Msg::AtPc(Some("1".into())), now);
        update(&mut s, Msg::Click(model::Button::Save), now);
        update(
            &mut s,
            Msg::OpDone(
                model::Op::Save,
                Answer::failed("bad-quiet", "Quiet minutes: a whole number"),
            ),
            now,
        );
        assert_eq!(s.tab, model::Tab::Alerts, "the refusal showed its tab");
        s.tab = model::Tab::Connections;
        assert_eq!(s.tab_dot(model::Tab::Replies), model::Dot::Changed);
        assert_eq!(s.tab_dot(model::Tab::Alerts), model::Dot::Error);
        golden("golden_phone_tab_dots", true, &s);
    }

    // ---- the new features (spec 7): a fixed clock, a fixed zone

    fn fixed_now() -> chrono::DateTime<chrono::Utc> {
        model::parse_instant("2026-10-15T09:00:00Z").unwrap()
    }

    fn iso_after(secs: i64) -> String {
        (fixed_now() + chrono::Duration::seconds(secs))
            .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
    }

    /// Replies on and a pairing that waits `until` seconds from the fixed
    /// clock, with the candidates given, the times shown in UTC.
    fn waiting_state(until: i64, cands: serde_json::Value) -> State {
        let mut f = form();
        f["hasKey"] = json!(true);
        f["device"] = json!("aaaa1111");
        f["deviceName"] = json!("Pixel 8");
        f["replyOn"] = json!(true);
        let mut r = reply();
        r["linkChannel"] = json!(true);
        r["phoneChannel"] = json!(true);
        r["pairId"] = json!("pairidabcd");
        r["until"] = json!(iso_after(until));
        r["status"] = json!("waiting for the phone");
        r["candidates"] = cands;
        let mut s = State::new();
        s.zone = chatq_core::time::Zone::Fixed(chrono::FixedOffset::east_opt(0).unwrap());
        update(&mut s, Msg::Open, fixed_now());
        let answer = Answer::good(json!({"form": f, "reply": r}));
        update(&mut s, Msg::ReadDone { gen_: 1, answer }, fixed_now());
        s
    }

    fn cands() -> serde_json::Value {
        json!([
            {"id": "c1", "label": "a phone", "code": "123 456", "at": iso_after(-60)},
            {"id": "c2", "label": "someone else's", "code": "654 321", "at": iso_after(-20)}
        ])
    }

    /// 7.3: the countdown under the Pair row, Cancel pairing beside the
    /// buttons, the candidates below (a fixed clock: 2:05 left).
    #[test]
    fn golden_phone_waiting_candidates() {
        let s = on(waiting_state(125, cands()), model::Tab::Replies);
        golden_at("golden_phone_waiting_candidates", true, &s, fixed_now());
    }

    /// 7.1: a QR code from a fixed 25 x 25 matrix, under a waiting pairing.
    #[test]
    fn golden_phone_qr() {
        let mut s = on(waiting_state(600, json!([])), model::Tab::Replies);
        s.qr = Some(model::Qr {
            version: 2,
            size: 25,
            rows: qr::matrix25(),
            until: Some(fixed_now() + chrono::Duration::seconds(600)),
        });
        golden_at("golden_phone_qr", true, &s, fixed_now());
    }

    fn drawn(
        s: &State,
        now: chrono::DateTime<chrono::Utc>,
    ) -> (
        SettingsWindow,
        Models,
        std::rc::Rc<slint::platform::software_renderer::MinimalSoftwareWindow>,
    ) {
        let (ui, win) = window();
        let models = Models::new(&ui);
        sync(&ui, &models, s, now);
        let _ = scene::golden::render(&ui, &win, W, 900);
        (ui, models, win)
    }

    /// The paired state with its device list (the phone and three groups) and
    /// the first group ticked, which unticks the phone: a group is alone.
    fn with_devices() -> State {
        let mut s = paired();
        update(&mut s, Msg::Device(1, true), chrono::Utc::now());
        s
    }

    /// The window drawn as it is, its popups kept (the harness's render
    /// hides the window after).
    fn shot(
        ui: &SettingsWindow,
        win: &slint::platform::software_renderer::MinimalSoftwareWindow,
        h: u32,
    ) -> Vec<u8> {
        win.set_size(slint::PhysicalSize::new(W, h));
        ui.show().unwrap();
        let mut px = vec![slint::Rgb8Pixel { r: 0, g: 0, b: 0 }; (W * h) as usize];
        win.request_redraw();
        win.draw_if_needed(|r| {
            r.render(&mut px, W as usize);
        });
        px.iter().flat_map(|p| [p.r, p.g, p.b]).collect()
    }

    /// A picture of a window with a list open: `list` opened by its name.
    fn golden_open(name: &str, dark: bool, s: &State, list: &str) {
        let (ui, win) = window();
        paint(&ui, dark);
        let models = Models::new(&ui);
        frame(&ui, s);
        sync(&ui, &models, s, chrono::Utc::now());
        let _ = scene::golden::render(&ui, &win, W, 2400);
        let h = whole(&ui, s);
        let _ = shot(&ui, &win, h);
        ui.invoke_open_drop(list.into());
        let rgb = shot(&ui, &win, h);
        scene::golden::check(name, W, h, &rgb);
        ui.hide().unwrap();
    }

    /// A list open over the form: Devices (a chosen row has its check, the
    /// cursor row its wash), in both looks.
    #[test]
    fn golden_phone_devices_open_dark() {
        golden_open(
            "golden_phone_devices_open_dark",
            true,
            &with_devices(),
            "devices",
        );
    }

    #[test]
    fn golden_phone_devices_open_light() {
        golden_open(
            "golden_phone_devices_open_light",
            false,
            &with_devices(),
            "devices",
        );
    }

    /// Still send with quiet hours on: the events that do not reach the phone
    /// are rows that stay disabled in the list.
    #[test]
    fn golden_phone_urgent_open_dark() {
        let mut s = on(with_devices(), model::Tab::Alerts);
        update(
            &mut s,
            Msg::Flag(model::Flag::QuietHours, true),
            chrono::Utc::now(),
        );
        golden_open("golden_phone_urgent_open_dark", true, &s, "urgent");
    }

    /// "Phone may" with its five rows, the third unticked (Replies on, so
    /// Permit, Ask and PermitChats are live), and "Also alert on".
    #[test]
    fn golden_phone_may_open_dark() {
        golden_open(
            "golden_phone_may_open_dark",
            true,
            &on(paired(), model::Tab::Replies),
            "may",
        );
    }

    #[test]
    fn golden_phone_also_open_dark() {
        golden_open(
            "golden_phone_also_open_dark",
            true,
            &on(paired(), model::Tab::Alerts),
            "also",
        );
    }

    #[test]
    fn golden_phone_events_open_light() {
        golden_open(
            "golden_phone_events_open_light",
            false,
            &on(with_devices(), model::Tab::Alerts),
            "events",
        );
    }

    /// 7.2: Forget phone shows paired and not waiting, Cancel pairing while a
    /// pairing waits; the ask line shows only after a click on Forget phone.
    #[test]
    fn forget_and_cancel_are_shown_by_the_state() {
        let (ui, _m, _w) = drawn(&paired(), fixed_now());
        assert!(
            ui.global::<PhoneUi>().get_forget_on()
                && !ui.global::<PhoneUi>().get_cancel_on()
                && !ui.global::<PhoneUi>().get_forget_ask()
        );
        let mut s = paired();
        update(&mut s, Msg::Click(model::Button::Forget), fixed_now());
        let (ui, _m, _w) = drawn(&s, fixed_now());
        assert!(ui.global::<PhoneUi>().get_forget_ask());
        update(&mut s, Msg::Key(model::Key::Esc), fixed_now());
        let (ui, _m, _w) = drawn(&s, fixed_now());
        assert!(!ui.global::<PhoneUi>().get_forget_ask() && ui.global::<PhoneUi>().get_forget_on());
        let (ui, _m, _w) = drawn(&waiting_state(300, json!([])), fixed_now());
        assert!(ui.global::<PhoneUi>().get_cancel_on() && !ui.global::<PhoneUi>().get_forget_on());
    }

    /// 7.3: the countdown, its words at three moments, and the warn line in
    /// its place once `until` has passed.
    #[test]
    fn the_countdown_then_the_expiry_line() {
        let mut s = waiting_state(125, json!([]));
        let (ui, _m, _w) = drawn(&s, fixed_now());
        assert_eq!(
            ui.global::<PhoneUi>().get_count_note().text,
            "2:05 left to answer"
        );
        assert_eq!(ui.global::<PhoneUi>().get_count_note().tone, "dim");
        let later = fixed_now() + chrono::Duration::seconds(126);
        update(&mut s, Msg::Tick, later);
        let (ui, _m, _w) = drawn(&s, later);
        assert_eq!(ui.global::<PhoneUi>().get_count_note().tone, "warn");
        assert!(
            ui.global::<PhoneUi>()
                .get_count_note()
                .text
                .starts_with("the pairing ran out at 09:02 - nobody confirmed")
        );
        assert!(!ui.global::<PhoneUi>().get_cancel_on());
    }

    /// 7.1: a code in the state is a picture of whole modules with its two
    /// lines; the readback says version and size and nothing of the rows.
    #[test]
    fn qr_is_drawn_from_the_state_and_gone_with_it() {
        let mut s = waiting_state(600, json!([]));
        let (ui, m, _w) = drawn(&s, fixed_now());
        assert!(!ui.global::<PhoneUi>().get_qr_shown());
        s.qr = Some(model::Qr {
            version: 2,
            size: 25,
            rows: qr::matrix25(),
            until: Some(fixed_now() + chrono::Duration::seconds(600)),
        });
        sync(&ui, &m, &s, fixed_now());
        assert!(ui.global::<PhoneUi>().get_qr_shown());
        assert_eq!(ui.global::<PhoneUi>().get_qr_info(), "version 2 size 25");
        // scale 1 here: a module is 4 px, the side 33 modules
        assert_eq!(ui.global::<PhoneUi>().get_qr_side(), (25.0 + 8.0) * 4.0);
        assert_eq!(
            ui.global::<PhoneUi>().get_qr_img().size().width,
            (25 + 8) * 4
        );
        assert!(
            ui.global::<PhoneUi>()
                .get_qr_line1()
                .starts_with("scan it with the phone's camera by 09:10")
        );
        // a broken matrix is no picture
        s.qr.as_mut().unwrap().rows = vec!["01".into()];
        sync(&ui, &m, &s, fixed_now());
        assert!(
            !ui.global::<PhoneUi>().get_qr_shown()
                && ui.global::<PhoneUi>().get_qr_info().is_empty()
        );
        // and none is none
        s.qr = None;
        sync(&ui, &m, &s, fixed_now());
        assert!(!ui.global::<PhoneUi>().get_qr_shown());
    }

    /// 7.4: the listener's line is a warn note of its own after PairNote's.
    #[test]
    fn the_listener_line_is_a_warn_note() {
        let mut s = waiting_state(600, json!([]));
        s.listen = Some(model::ListenCheck {
            deadline: fixed_now(),
            said: true,
        });
        s.watcher = Some("no node".into());
        let (ui, _m, _w) = drawn(&s, fixed_now());
        assert_eq!(ui.global::<PhoneUi>().get_listener_note().tone, "warn");
        assert!(
            ui.global::<PhoneUi>()
                .get_listener_note()
                .text
                .contains("did not start: no node")
        );
        s.watcher_alive = true;
        let (ui, _m, _w) = drawn(&s, fixed_now());
        assert_eq!(ui.global::<PhoneUi>().get_listener_note().text, "");
    }

    /// The model's text reaches the box, and its clearing too.
    #[test]
    fn sync_sets_the_key_box_from_the_form() {
        let (ui, _win) = window();
        let models = Models::new(&ui);
        let (mut s, now) = opened(true, true);
        s.form.key = "abc".into();
        sync(&ui, &models, &s, now);
        assert_eq!(ui.global::<PhoneUi>().get_key_text(), "abc");
        s.form.key = String::new();
        sync(&ui, &models, &s, now);
        assert_eq!(ui.global::<PhoneUi>().get_key_text(), "");
    }

    // ---- the dropdowns (the shared kit/dropdown.slint, in this window)

    use slint::platform::{WindowEvent, software_renderer::MinimalSoftwareWindow};

    type Said = Rc<std::cell::RefCell<Vec<String>>>;

    /// A window drawn and shown, its callbacks noted into one list: a tick as
    /// `tick list i on`, a press as `press id`, a key as `key k`.
    fn heard(s: &State) -> (SettingsWindow, Rc<MinimalSoftwareWindow>, Said, Models) {
        let (ui, win) = window();
        let models = Models::new(&ui);
        sync(&ui, &models, s, chrono::Utc::now());
        let _ = scene::golden::render(&ui, &win, W, 2400);
        let said: Said = Rc::default();
        let n = said.clone();
        ui.global::<PhoneUi>()
            .on_list_tick(move |l, i, on| n.borrow_mut().push(format!("tick {l} {i} {on}")));
        let n = said.clone();
        ui.global::<PhoneUi>()
            .on_press(move |id| n.borrow_mut().push(format!("press {id}")));
        let n = said.clone();
        ui.global::<PhoneUi>()
            .on_flag(move |id, on| n.borrow_mut().push(format!("flag {id} {on}")));
        let n = said.clone();
        ui.on_key(move |k| n.borrow_mut().push(format!("key {k}")));
        let h = whole(&ui, s);
        let _ = shot(&ui, &win, h);
        win.dispatch_event(WindowEvent::WindowActiveChanged(true));
        (ui, win, said, models)
    }

    fn type_key(win: &MinimalSoftwareWindow, key: impl Into<SharedString>) {
        let text: SharedString = key.into();
        // the loop's turn: a `changed` handler (the list taking the keys)
        // runs on it
        slint::platform::update_timers_and_animations();
        win.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        win.dispatch_event(WindowEvent::KeyReleased { text });
    }

    fn said(said: &Said) -> Vec<String> {
        std::mem::take(&mut *said.borrow_mut())
    }

    /// A list opens, moves, toggles and closes by keys, and its Esc is its
    /// own: the window hears no `esc` until the list is shut.
    #[test]
    fn a_list_takes_its_keys_and_its_esc() {
        use slint::platform::Key;
        let (ui, win, heard, _m) = heard(&on(with_devices(), model::Tab::Alerts));
        assert!(!ui.get_list_open());
        ui.invoke_open_drop("events".into());
        assert!(ui.get_list_open());
        // the cursor starts on the first row: Down is the second, Space
        // toggles it (failed is ticked, so the ask is off) and the list stays
        type_key(&win, Key::DownArrow);
        type_key(&win, " ");
        assert_eq!(said(&heard), ["tick events 1 false"]);
        assert!(ui.get_list_open(), "a checklist stays open");
        type_key(&win, Key::UpArrow);
        type_key(&win, " ");
        assert_eq!(said(&heard), ["tick events 0 false"]);
        // Esc shuts the list and goes no further
        type_key(&win, Key::Escape);
        assert!(!ui.get_list_open());
        assert!(said(&heard).is_empty(), "the window heard Esc");
        // shut, the box answers Esc not at all: the window gets it
        type_key(&win, Key::Escape);
        assert_eq!(said(&heard), ["key esc"]);
        // Space, Enter and Down open a shut list; Enter shuts a checklist
        // without a tick
        type_key(&win, Key::DownArrow);
        assert!(ui.get_list_open());
        type_key(&win, Key::Return);
        assert!(!ui.get_list_open() && said(&heard).is_empty());
        type_key(&win, " ");
        assert!(ui.get_list_open());
        // a click outside shuts it, and is not a press of what is there
        let pos = slint::LogicalPosition::new(30.0, 20.0);
        win.dispatch_event(WindowEvent::PointerPressed {
            position: pos,
            button: slint::platform::PointerEventButton::Left,
        });
        win.dispatch_event(WindowEvent::PointerReleased {
            position: pos,
            button: slint::platform::PointerEventButton::Left,
        });
        assert!(!ui.get_list_open());
        assert!(said(&heard).is_empty());
    }

    /// A box with nothing to choose (no Join key: Read aloud is off) does not
    /// open, by its verb or by a key.
    #[test]
    fn a_disabled_list_does_not_open() {
        use slint::platform::Key;
        let (ui, win, heard, _m) = heard(&first_setup());
        assert!(!ui.global::<PhoneUi>().get_say_dd().enabled);
        ui.invoke_open_drop("say".into());
        assert!(!ui.get_list_open());
        type_key(&win, Key::DownArrow);
        assert!(!ui.get_list_open());
        assert!(said(&heard).is_empty());
    }

    /// The summary: the chosen labels joined, "none", and "all" past two.
    #[test]
    fn a_list_says_what_is_chosen() {
        let row = |text: &str, on: bool| Tk {
            text: text.into(),
            tip: SharedString::new(),
            on,
            enabled: true,
        };
        assert_eq!(dd(&[row("a", false), row("b", false)]).summary, "none");
        assert_eq!(dd(&[row("a", true), row("b", false)]).summary, "a");
        assert_eq!(dd(&[row("a", true), row("b", true)]).summary, "a, b");
        assert_eq!(
            dd(&[row("a", true), row("b", true), row("c", true)]).summary,
            "all"
        );
        assert_eq!(
            dd(&[row("a", true), row("b", true), row("c", false)]).summary,
            "a, b"
        );
        assert_eq!(dd(&[]).summary, "none");
        assert!(!dd(&[]).enabled, "no row, no list");
        let mut off = row("a", true);
        off.enabled = false;
        assert!(!dd(&[off]).enabled);
    }

    /// Every list's box in the form reads what the model holds: the devices
    /// ticked, the events, and a box that is dimmed while nothing in it can
    /// be chosen (Still send, without quiet hours).
    #[test]
    fn the_boxes_follow_the_model() {
        let (ui, _w, _s, _m) = heard(&with_devices());
        assert_eq!(
            ui.global::<PhoneUi>().get_events_dd().summary,
            "done, failed, question"
        );
        assert!(ui.global::<PhoneUi>().get_events_dd().enabled);
        assert_eq!(ui.global::<PhoneUi>().get_urgent_dd().summary, "failed");
        assert!(
            !ui.global::<PhoneUi>().get_urgent_dd().enabled,
            "quiet hours are off"
        );
        assert!(ui.global::<PhoneUi>().get_devices_dd().enabled);
        assert_eq!(ui.global::<PhoneUi>().get_say_dd().summary, "none");
        assert_eq!(
            ui.global::<PhoneUi>().get_may_dd().summary,
            "questions, my chats, whole answer, queue",
            "permit is off in the form"
        );
        assert_eq!(
            ui.global::<PhoneUi>().get_also_dd().summary,
            "my own chats, limit reset, desktop toast"
        );
    }

    /// The two new boxes' tips and every row's, word for word (the rows were
    /// ticks, and keep what they said).
    #[test]
    fn the_may_and_also_boxes_keep_their_words() {
        assert_eq!(TIP_MAY, "What the phone may do once paired");
        assert_eq!(TIP_ALSO, "More alerts besides the jobs' own");
        let (ui, _w, _s, _m) = heard(&paired());
        assert_eq!(ui.global::<PhoneUi>().get_may_tip(), TIP_MAY);
        assert_eq!(ui.global::<PhoneUi>().get_also_tip(), TIP_ALSO);
        let rows = |m: slint::ModelRc<Tk>| -> Vec<(String, String)> {
            (0..m.row_count())
                .map(|i| {
                    let r = m.row_data(i).unwrap();
                    (r.text.into(), r.tip.into())
                })
                .collect()
        };
        assert_eq!(
            rows(ui.global::<PhoneUi>().get_may()),
            [
                ("Approve tool calls from the phone", "This lets the phone make a command run on this PC. Safer with the reply page served from a site of your own - the README says how. Off: a run that needs a permission stops as needs input. Allow once or Deny on the phone; a run waits 10 min."),
                ("Answer Claude's questions from the phone", "This lets the phone answer for you in a chat. Safer with the reply page served from a site of your own - the README says how. A question in a chat you run yourself shows on the phone with its choices. First answer counts, phone or PC. Adds a small Claude Code plugin."),
                ("Approve tool calls in your own chats", "Allow on the phone runs a command on this PC. A permission prompt in a chat you run yourself, in VS Code or a terminal, shows on the phone too; the prompt on the PC stays and the first answer wins. Adds a small Claude Code plugin."),
                ("Show Claude's whole answer on the phone", "With done, needs input, failed and limited: the reply page shows the whole answer, not the alert's excerpt. Sealed; ntfy.sh keeps it 12 hours (3 for a long one)."),
                ("Let the phone queue to any chat, or start one", "The reply page opened from a bookmark shows the overlay's board: queue to any chat, act on the queue, start a chat in a folder chatq knows."),
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
        );
        assert_eq!(
            rows(ui.global::<PhoneUi>().get_also()),
            [
                ("Chats I run myself, when I'm away", "A chat in VS Code that waits on you, or finishes, while you are away - not only the ones chatq runs. The overlay watches them."),
                ("When a limit resets with prompts queued", "Ten minutes before a limit resets with prompts queued - with Send now - and when it does"),
                ("Desktop toast", "A Windows notification here for every alert - nothing leaves this PC"),
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
        );
    }

    /// The Permit row's tip ends with the permit hint, which follows the wait
    /// the file holds.
    #[test]
    fn the_permit_tip_carries_the_hint() {
        let s = paired();
        let hint = s.permit_hint();
        assert_eq!(hint, "Allow once or Deny on the phone; a run waits 10 min.");
        let tip = may_rows(&s)[0].tip.to_string();
        assert!(
            tip.ends_with(&format!("stops as needs input. {hint}")),
            "{tip}"
        );
    }

    /// "Phone may" and "Also alert on" say `nothing` with nothing ticked, and
    /// the five (three) short words when all are.
    #[test]
    fn the_may_and_also_summaries() {
        let mut s = paired();
        s.form.permit = true;
        s.form.ask = true;
        s.form.permit_chats = true;
        s.form.full = true;
        s.form.compose = true;
        s.form.live = true;
        s.form.reset = true;
        s.form.toast = true;
        assert_eq!(
            picked(&may_rows(&s), &MAY_SHORT).summary,
            "tool calls, questions, my chats, whole answer, queue"
        );
        assert_eq!(
            picked(&also_rows(&s), &ALSO_SHORT).summary,
            "my own chats, limit reset, desktop toast"
        );
        s.form.permit = false;
        s.form.ask = false;
        s.form.permit_chats = false;
        s.form.compose = false;
        assert_eq!(picked(&may_rows(&s), &MAY_SHORT).summary, "whole answer");
        s.form.full = false;
        assert_eq!(picked(&may_rows(&s), &MAY_SHORT).summary, "nothing");
        s.form.live = false;
        s.form.reset = false;
        s.form.toast = false;
        assert_eq!(picked(&also_rows(&s), &ALSO_SHORT).summary, "nothing");
        // the rows' enables: Permit, Ask and PermitChats follow the reply box
        s.form.reply = false;
        let rows = may_rows(&s);
        assert!(!rows[0].enabled && !rows[1].enabled && !rows[2].enabled);
        assert!(rows[3].enabled && rows[4].enabled);
        assert!(picked(&rows, &MAY_SHORT).enabled, "two rows are live");
        // the flags are in row order
        assert_eq!(MAY_FLAGS.len(), may_rows(&s).len());
        assert_eq!(ALSO_FLAGS.len(), also_rows(&s).len());
    }

    /// The page does not jump when a tab is chosen: the body is the tallest
    /// tab's on every one.
    #[test]
    fn the_body_is_as_tall_on_every_tab() {
        let now = chrono::Utc::now();
        let mut hs = Vec::new();
        for t in model::Tab::ALL {
            let (ui, _m, _w) = drawn(&on(paired(), t), now);
            hs.push(ui.get_phone_body_h());
        }
        assert!(hs.iter().all(|h| (*h - hs[0]).abs() < 0.5), "{hs:?}");
    }

    /// The code beside its two lines costs the Replies tab its side and no
    /// more: with it shown the body is as tall as the others'.
    #[test]
    fn the_code_keeps_the_body_as_tall_on_every_tab() {
        let now = fixed_now();
        let mut s = on(waiting_state(600, json!([])), model::Tab::Replies);
        s.qr = Some(model::Qr {
            version: 2,
            size: 25,
            rows: qr::matrix25(),
            until: Some(now + chrono::Duration::seconds(600)),
        });
        let mut hs = Vec::new();
        for t in model::Tab::ALL {
            s.tab = t;
            let (ui, _m, _w) = drawn(&s, now);
            assert!(ui.global::<PhoneUi>().get_qr_shown());
            hs.push(ui.get_phone_body_h());
        }
        assert!(hs.iter().all(|h| (*h - hs[0]).abs() < 0.5), "{hs:?}");
    }

    /// Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+PageDown and Ctrl+PageUp are the
    /// window's keys for the next and the previous page, whatever has the keys.
    #[test]
    fn ctrl_tab_and_ctrl_page_are_the_windows_page_keys() {
        use slint::platform::Key;
        let (ui, win, heard, _m) = heard(&paired());
        // the key box has the keys: a chord is still the window's
        ui.invoke_focus_id("KeyBox".into());
        let chord = |mods: &[Key], key: Key| {
            slint::platform::update_timers_and_animations();
            for m in mods {
                win.dispatch_event(WindowEvent::KeyPressed { text: (*m).into() });
            }
            win.dispatch_event(WindowEvent::KeyPressed { text: key.into() });
            win.dispatch_event(WindowEvent::KeyReleased { text: key.into() });
            for m in mods.iter().rev() {
                win.dispatch_event(WindowEvent::KeyReleased { text: (*m).into() });
            }
        };
        chord(&[Key::Control], Key::Tab);
        assert_eq!(said(&heard), ["key next"]);
        chord(&[Key::Control, Key::Shift], Key::Tab);
        assert_eq!(said(&heard), ["key prev"]);
        chord(&[Key::Control], Key::PageDown);
        assert_eq!(said(&heard), ["key next"]);
        chord(&[Key::Control], Key::PageUp);
        assert_eq!(said(&heard), ["key prev"]);
        // Ctrl+S is the window's too
        slint::platform::update_timers_and_animations();
        win.dispatch_event(WindowEvent::KeyPressed {
            text: Key::Control.into(),
        });
        win.dispatch_event(WindowEvent::KeyPressed { text: "s".into() });
        win.dispatch_event(WindowEvent::KeyReleased { text: "s".into() });
        win.dispatch_event(WindowEvent::KeyReleased {
            text: Key::Control.into(),
        });
        assert_eq!(said(&heard), ["key ctrl-s"]);
        // a bare Tab is the window's own focus walk, not a page switch
        chord(&[], Key::Tab);
        assert!(said(&heard).iter().all(|x| !x.starts_with("key")));
    }

    /// The page a chord leaves hides the box that had the keys: the window has
    /// taken them first, so the next chord is heard too (Slint drops the keys
    /// of an item that is not on view).
    #[test]
    fn a_page_key_from_a_box_keeps_the_windows_keys() {
        use slint::platform::Key;
        let (ui, win, heard, _m) = heard(&paired());
        let chord = |key: Key| {
            slint::platform::update_timers_and_animations();
            win.dispatch_event(WindowEvent::KeyPressed {
                text: Key::Control.into(),
            });
            win.dispatch_event(WindowEvent::KeyPressed { text: key.into() });
            win.dispatch_event(WindowEvent::KeyReleased { text: key.into() });
            win.dispatch_event(WindowEvent::KeyReleased {
                text: Key::Control.into(),
            });
        };
        for key in [Key::Tab, Key::PageDown] {
            ui.global::<PhoneUi>().set_shown(true);
            ui.invoke_focus_id("KeyBox".into());
            chord(key);
            assert_eq!(said(&heard), ["key next"]);
            // as the shell does for the key: another page
            ui.global::<PhoneUi>().set_shown(false);
            chord(key);
            assert_eq!(said(&heard), ["key next"]);
        }
    }

    /// Tab from the window's own focus goes to the first control of the tab
    /// shown (a box on a tab not shown is no stop).
    #[test]
    fn tab_walks_the_shown_tab_from_the_window() {
        use slint::platform::Key;
        let (ui, win, heard, _m) = heard(&on(paired(), model::Tab::Alerts));
        ui.invoke_focus_id("".into());
        // the sidebar is the window's first stop; Tab goes on from it to the
        // Alerts tab's first box, the events list: Down opens it. A box on the
        // Connections tab, hidden, is no stop
        type_key(&win, Key::Tab);
        type_key(&win, Key::Tab);
        type_key(&win, Key::DownArrow);
        assert!(ui.get_list_open(), "the events list took the keys");
        assert_eq!(said(&heard), Vec::<String>::new());
    }

    /// The Replies tab, from the window by Tab: the reply tick, the pairing
    /// row's three buttons, the "Phone may" box, the two ticks and the
    /// tunnel box, in the order the tab is drawn in. A box of another tab is
    /// no stop.
    #[test]
    fn tab_walks_the_replies_tab_in_the_order_it_is_drawn() {
        use slint::platform::Key;
        let (ui, win, heard, _m) = heard(&on(paired(), model::Tab::Replies));
        let texts: Said = Rc::default();
        let n = texts.clone();
        ui.global::<PhoneUi>()
            .on_text_edited(move |id, t| n.borrow_mut().push(format!("{id}={t}")));
        ui.invoke_focus_id("".into());
        // past the sidebar, the window's first stop
        type_key(&win, Key::Tab);
        type_key(&win, Key::Tab);
        type_key(&win, " ");
        assert_eq!(said(&heard), ["flag Reply false"]);
        // Pair, QR code and Forget phone: Enter on each is its press
        for press in ["Pair", "Qr", "Forget"] {
            type_key(&win, Key::Tab);
            type_key(&win, Key::Return);
            assert_eq!(said(&heard), [format!("press {press}")]);
        }
        type_key(&win, Key::Tab);
        type_key(&win, Key::DownArrow);
        assert!(ui.get_list_open(), "the Phone may box is next");
        type_key(&win, Key::Escape);
        said(&heard);
        type_key(&win, Key::Tab);
        type_key(&win, " ");
        type_key(&win, Key::Tab);
        type_key(&win, " ");
        assert_eq!(said(&heard), ["flag TrustJoin true", "flag Listen true"]);
        type_key(&win, Key::Tab);
        type_key(&win, "x");
        let got = said(&texts);
        assert!(
            got.len() == 1 && got[0].starts_with("TunnelBox=") && got[0].ends_with('x'),
            "{got:?}"
        );
    }

    /// The "Usage at" row, by Tab in the order it is drawn: box, its x, the
    /// next box, its x, the + (none at three boxes), then the tasks row.
    #[test]
    fn tab_walks_the_usage_row_box_x_box_x_plus() {
        use slint::platform::Key;
        let mut s = on(paired(), model::Tab::Alerts);
        s.form.usage_at = "75, 90".into();
        let (ui, win, heard, _m) = heard(&s);
        let texts: Said = Rc::default();
        let n = texts.clone();
        ui.global::<PhoneUi>()
            .on_text_edited(move |id, t| n.borrow_mut().push(format!("{id}={t}")));
        ui.invoke_focus_id("UsageAtBox".into());
        type_key(&win, "5");
        assert_eq!(said(&texts), ["UsageAtBox=575"]);
        type_key(&win, Key::Tab);
        type_key(&win, Key::Return);
        assert_eq!(said(&heard), ["press UsageDrop1"]);
        type_key(&win, Key::Tab);
        type_key(&win, "1");
        assert_eq!(said(&texts), ["UsageAt2Box=1"]);
        for press in ["UsageDrop2", "UsageAdd"] {
            type_key(&win, Key::Tab);
            type_key(&win, Key::Return);
            assert_eq!(said(&heard), [format!("press {press}")]);
        }
        // the tasks row comes next
        type_key(&win, Key::Tab);
        type_key(&win, " ");
        assert_eq!(said(&heard), ["flag Tasks false"]);
    }

    /// At three boxes the + is not drawn: Tab goes from the third x to the
    /// tasks row.
    #[test]
    fn no_plus_at_three_boxes() {
        use slint::platform::Key;
        let mut s = on(paired(), model::Tab::Alerts);
        s.form.usage_at = "60, 75, 90".into();
        let (ui, win, heard, _m) = heard(&s);
        assert_eq!(ui.global::<PhoneUi>().get_usage_at_n(), 3);
        ui.invoke_focus_id("UsageAt3Box".into());
        type_key(&win, Key::Tab);
        type_key(&win, Key::Return);
        assert_eq!(said(&heard), ["press UsageDrop3"]);
        type_key(&win, Key::Tab);
        type_key(&win, " ");
        assert_eq!(said(&heard), ["flag Tasks false"]);
    }

    /// A focus the window is asked for on a box of the shown tab: the box
    /// takes the typing.
    #[test]
    fn a_focus_into_the_tunnel_box_types_into_the_box() {
        let (ui, win, heard, _m) = heard(&on(paired(), model::Tab::Replies));
        let texts: Said = Rc::default();
        let n = texts.clone();
        ui.global::<PhoneUi>()
            .on_text_edited(move |id, t| n.borrow_mut().push(format!("{id}={t}")));
        ui.invoke_focus_id("TunnelBox".into());
        type_key(&win, "x");
        let got = said(&texts);
        assert!(
            got.len() == 1 && got[0].starts_with("TunnelBox=") && got[0].ends_with('x'),
            "{got:?}"
        );
        let _ = said(&heard);
    }

    // The shared dropdown on its own, as the console uses it: both kinds, by
    // the mouse and the keys.
    slint::slint! {
        import { Dropdown, DdRow } from "../kit/dropdown.slint";
        export { DdRow }
        export component DdHarness inherits Window {
            in property <[DdRow]> rows;
            in property <bool> multi;
            in property <bool> on: true;
            out property <bool> open: dd.is-open;
            callback chosen(int, bool);
            width: 300px;
            height: 200px;
            background: #202020;
            dd := Dropdown {
                x: 10px;
                y: 10px;
                width: 200px;
                rows: root.rows;
                multi: root.multi;
                enabled: root.on;
                summary: "summary";
                text-c: white;
                dim-c: gray;
                edge-c: #6688aa;
                hover-c: #335577;
                accent-c: cyan;
                panel-c: #101010;
                chosen(i, on) => { root.chosen(i, on); }
            }
        }
    }

    fn harness(multi: bool) -> (DdHarness, Rc<MinimalSoftwareWindow>, Said) {
        let (ui, win) = scene::golden::component(|| DdHarness::new().unwrap());
        let row = |text: &str, on: bool, enabled: bool| DdRow {
            text: text.into(),
            tip: SharedString::new(),
            on,
            enabled,
        };
        ui.set_rows(ModelRc::new(VecModel::from(vec![
            row("a", false, true),
            row("b", true, true),
            row("c", false, false),
        ])));
        ui.set_multi(multi);
        let said: Said = Rc::default();
        let n = said.clone();
        ui.on_chosen(move |i, on| n.borrow_mut().push(format!("chosen {i} {on}")));

        win.set_size(slint::PhysicalSize::new(300, 200));
        ui.show().unwrap();
        win.dispatch_event(WindowEvent::WindowActiveChanged(true));
        let mut px = vec![slint::Rgb8Pixel { r: 0, g: 0, b: 0 }; 300 * 200];
        win.request_redraw();
        win.draw_if_needed(|r| {
            r.render(&mut px, 300);
        });
        (ui, win, said)
    }

    fn click(win: &MinimalSoftwareWindow, x: f32, y: f32) {
        let position = slint::LogicalPosition::new(x, y);
        let button = slint::platform::PointerEventButton::Left;
        win.dispatch_event(WindowEvent::PointerMoved { position });
        win.dispatch_event(WindowEvent::PointerPressed { position, button });
        win.dispatch_event(WindowEvent::PointerReleased { position, button });
    }

    /// The box at (10, 10) is 26 high and its list starts 2 under it, a 1 px
    /// edge in: the rows are 22 high from y 39.
    const ROW_Y: [f32; 3] = [50.0, 72.0, 94.0];

    #[test]
    fn a_checklist_toggles_on_a_click_and_stays_open() {
        let (ui, win, heard) = harness(true);
        click(&win, 50.0, 20.0);
        assert!(ui.get_open(), "a click on the box opens the list");
        click(&win, 50.0, ROW_Y[0]);
        click(&win, 50.0, ROW_Y[1]);
        assert_eq!(said(&heard), ["chosen 0 true", "chosen 1 false"]);
        assert!(ui.get_open());
        // a disabled row says nothing
        click(&win, 50.0, ROW_Y[2]);
        assert!(said(&heard).is_empty() && ui.get_open());
        // a click outside shuts it; the click on the box while it is open is
        // outside the list, so it shuts and does not open again
        click(&win, 50.0, 20.0);
        assert!(!ui.get_open());
    }

    #[test]
    fn a_single_pick_closes_the_list() {
        let (ui, win, heard) = harness(false);
        click(&win, 50.0, 20.0);
        click(&win, 50.0, ROW_Y[0]);
        assert_eq!(said(&heard), ["chosen 0 true"]);
        assert!(!ui.get_open());
        // by the keys: Down opens, Down moves, Enter picks and closes
        use slint::platform::Key;
        type_key(&win, Key::DownArrow);
        assert!(ui.get_open());
        type_key(&win, Key::DownArrow);
        type_key(&win, Key::Return);
        assert_eq!(said(&heard), ["chosen 1 true"]);
        assert!(!ui.get_open());
        // Space picks too
        click(&win, 50.0, 20.0);
        type_key(&win, " ");
        assert_eq!(said(&heard), ["chosen 0 true"]);
        assert!(!ui.get_open());
    }

    #[test]
    fn a_disabled_box_does_not_open() {
        let (ui, win, heard) = harness(true);
        ui.set_on(false);
        click(&win, 50.0, 20.0);
        assert!(!ui.get_open() && said(&heard).is_empty());
    }
}
