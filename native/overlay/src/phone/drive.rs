// CHATQ_SETTINGS_DRIVE (docs/phone-setup-slint-spec.md 10.2, 10.3,
// docs/settings-window-spec.md 3.8): a test's lines, read by the window itself
// and acted on through Slint's own `dispatch_event`, setters and callbacks,
// never through the real keyboard or mouse; and the text readback each
// `text <id>` writes. The grammar and the phone's readback are here, pure over
// the window's `PhoneUi`; the shell (settings/shell/drive.rs) runs each
// [Drive]. The console's drive file is the pattern (console/drive.rs), and
// what the two share is kit/drive.rs; tests/m9/phone-loopback.ps1 is the
// writer.
//
// Secrets never come back: a secret box and the command box read `filled` or
// `empty` (spec 4.7, 10.3), nothing of what they hold.

use slint::platform::Key;
use slint::{Model, SharedString};

use super::model::{Dot, Op, State, Tab, home_of};
use crate::kit::drive::{Line, clock, split};
use crate::settings::view::{Nt, PhoneUi, Tk};

/// A key a drive line names, as Slint is dispatched it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Esc,
    CtrlS,
    Enter,
    Tab,
    ShiftTab,
    Space,
    /// the next tab, and the one before (Ctrl+PageDown and Ctrl+PageUp say
    /// the same)
    CtrlTab,
    CtrlShiftTab,
    CtrlPageDown,
    CtrlPageUp,
}

impl Press {
    /// The key's text as Slint takes it, and the modifiers held for it:
    /// (text, control, shift).
    pub fn keys(self) -> (SharedString, bool, bool) {
        match self {
            Press::Esc => (Key::Escape.into(), false, false),
            Press::CtrlS => ("s".into(), true, false),
            Press::Enter => (Key::Return.into(), false, false),
            Press::Tab => (Key::Tab.into(), false, false),
            Press::ShiftTab => (Key::Backtab.into(), false, true),
            Press::Space => (" ".into(), false, false),
            Press::CtrlTab => (Key::Tab.into(), true, false),
            Press::CtrlShiftTab => (Key::Backtab.into(), true, true),
            Press::CtrlPageDown => (Key::PageDown.into(), true, false),
            Press::CtrlPageUp => (Key::PageUp.into(), true, false),
        }
    }
}

/// What `wait` holds the lines behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Until {
    /// that op's next answer (a `read`'s too)
    Op(Op),
    /// the next poll of the files
    Poll,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Drive {
    /// `set <id> <text>`: a text box's text, as typed whole (the rest of the
    /// line, spaces and all, may be empty)
    Set { id: String, text: String },
    /// `click <id>`: a button's press, as its `TouchArea` runs it
    Click(String),
    /// `key esc|ctrl+s|enter|tab|shift+tab|space|ctrl+tab|ctrl+shift+tab|
    /// ctrl+pagedown|ctrl+pageup`, to the item that has the keys
    Key(Press),
    /// `type <text>`: each character a key typed into the focused box (a
    /// Hangul syllable arrives whole); the line is trimmed, so a space at its
    /// ends is `key space`
    Type(String),
    /// `focus <id>`: the keys given to a box
    Focus(String),
    /// `tick <id> on|off`: a tick box's click, if it is not already so
    /// (`EventsPanel:2` is the third box of a list)
    Tick { id: String, on: bool },
    /// `wait <op>|poll`: the lines after it wait for that answer
    Wait(Until),
    /// `clock +<s>`: the model's clock moved on, for the countdown, the
    /// listener check and the save's 60 s
    Clock(i64),
    /// `text <id>`: the element's text written to data/drive-text/phone-<id>.txt
    Text(String),
    /// `close`: the title bar's X
    Close,
    /// `page <id>`: a sidebar entry picked, by its id (`phone:replies`,
    /// `export`, `setup:hooks`)
    Page(String),
    /// `row <id> [on|off|text]`: a row of a Maintenance page, by its id: a
    /// button pressed, a tick set on or off, a field given the text
    Row { id: String, set: Option<String> },
}

/// One drive line, or what is wrong with it.
pub fn parse(line: &str) -> Result<Drive, String> {
    let line = Line::of(line);
    let Line { word, rest } = line;
    let one = |what: &str| line.one(what);
    match word {
        "set" => {
            let (id, text) = split(rest);
            if id.is_empty() {
                return Err("set: the id is missing".into());
            }
            Ok(Drive::Set {
                id: id.into(),
                text: text.into(),
            })
        }
        "click" => Ok(Drive::Click(one("the id")?)),
        "key" => Ok(Drive::Key(match rest {
            "esc" => Press::Esc,
            "ctrl+s" => Press::CtrlS,
            "enter" => Press::Enter,
            "tab" => Press::Tab,
            "shift+tab" => Press::ShiftTab,
            "space" => Press::Space,
            "ctrl+tab" => Press::CtrlTab,
            "ctrl+shift+tab" => Press::CtrlShiftTab,
            "ctrl+pagedown" => Press::CtrlPageDown,
            "ctrl+pageup" => Press::CtrlPageUp,
            other => return Err(format!("key: {other:?} is not a key it knows")),
        })),
        "type" => Ok(Drive::Type(one("the text")?)),
        "focus" => Ok(Drive::Focus(one("the box")?)),
        "tick" => {
            let (id, on) = split(rest);
            if id.is_empty() {
                return Err("tick: the id is missing".into());
            }
            match on.trim() {
                "on" => Ok(Drive::Tick {
                    id: id.into(),
                    on: true,
                }),
                "off" => Ok(Drive::Tick {
                    id: id.into(),
                    on: false,
                }),
                other => Err(format!("tick: {other:?} is not on or off")),
            }
        }
        "wait" => match rest {
            "poll" => Ok(Drive::Wait(Until::Poll)),
            name => Op::from_name(name)
                .map(|o| Drive::Wait(Until::Op(o)))
                .ok_or_else(|| format!("wait: {name:?} is not an op or poll")),
        },
        "clock" => clock(rest).map(Drive::Clock),
        "text" => Ok(Drive::Text(one("the id")?)),
        "close" => Ok(Drive::Close),
        "page" => Ok(Drive::Page(one("the id")?)),
        "row" => {
            let (id, set) = split(rest);
            if id.is_empty() {
                return Err("row: the id is missing".into());
            }
            Ok(Drive::Row {
                id: id.into(),
                set: Some(set.trim().to_string()).filter(|t| !t.is_empty()),
            })
        }
        _ => Err(line.unknown()),
    }
}

// ---------------------------------------------------------------------------
// the ids: the spec's C rows (5.1) to the view's own names

/// The boxes: (id, secret). A secret box and the command give `filled` or
/// `empty`, never their text.
const BOXES: [(&str, bool); 13] = [
    ("KeyBox", true),
    ("NtfyTopicBox", true),
    ("NtfyServerBox", false),
    ("NtfyTokenBox", true),
    ("CommandBox", true),
    ("TunnelBox", false),
    ("RelayBox", false),
    ("UsageAtBox", false),
    ("UsageAt2Box", false),
    ("UsageAt3Box", false),
    ("TaskMinBox", false),
    ("QuietFromBox", false),
    ("QuietToBox", false),
];

/// The tick boxes: (id, the view's flag id).
///
/// The seven that are left of the fourteen (and VS Code tasks'): the rows of "Phone may" (Permit,
/// Ask, PermitChats, Full, Compose) and of "Also alert on" (Live, Reset, Toast) are rows of
/// `MayPanel` and `AlsoPanel` now, driven as the events list's are.
pub const FLAGS: [(&str, &str); 7] = [
    ("CommandLinksBox", "CommandLinks"),
    ("TrustJoinBox", "TrustJoin"),
    ("ListenBox", "Listen"),
    ("UsageBox", "Usage"),
    ("TasksBox", "Tasks"),
    ("QuietHoursBox", "QuietHours"),
    ("ReplyBox", "Reply"),
];

/// The lists: (id, the view's list id).
pub const LISTS: [(&str, &str); 7] = [
    ("DevicePanel", "devices"),
    ("SayPanel", "say"),
    ("MayPanel", "may"),
    ("EventsPanel", "events"),
    ("UrgentPanel", "urgent"),
    ("AlsoPanel", "also"),
    // "At this PC": a list too, of which one row is on
    ("AtPcPanel", "atpc"),
];

/// The tab buttons: (id, the tab it shows).
pub const TABS: [(&str, Tab); 3] = [
    ("TabConnections", Tab::Connections),
    ("TabReplies", Tab::Replies),
    ("TabAlerts", Tab::Alerts),
];

/// Whether the control `id` is on view: the phone pages are the page shown
/// and it is on the shown tab. What is on no tab (the footer, the bar) is
/// always on view. A control that is not on view is not drawn and takes no
/// click or key, as one the state hides is not.
pub fn on_view(ui: &PhoneUi<'_>, id: &str) -> bool {
    // a row of a list is its list's (`EventsPanel:2`); a Confirm is its own
    let id = if id.starts_with("Confirm:") {
        "Confirm:"
    } else {
        id.split(':').next().unwrap_or(id)
    };
    match home_of(id) {
        None => true,
        Some(tab) => ui.get_shown() && ui.get_tab() == tab.index() as i32,
    }
}

/// The view's press id of a button's id, `None` for one that is none.
pub fn press_id(id: &str) -> Option<String> {
    if id.strip_prefix("Confirm:").is_some_and(|c| !c.is_empty()) {
        return Some(id.to_string());
    }
    Some(
        match id {
            "FindBtn" => "Find",
            "TestBtn" => "Test",
            "PairBtn" => "Pair",
            "QrBtn" => "Qr",
            "ForgetBtn" => "Forget",
            "ForgetYes" => "ForgetYes",
            "ForgetKeep" => "ForgetKeep",
            "CancelBtn" => "Cancel",
            "SaveBtn" => "Save",
            "CloseBtn" => "Close",
            "BarSave" => "BarSave",
            "BarDiscard" => "BarDiscard",
            "BarKeep" => "BarKeep",
            "KeyLink" => "Link",
            "TabConnections" => "TabConnections",
            "TabReplies" => "TabReplies",
            "TabAlerts" => "TabAlerts",
            "RetryBtn" => "Retry",
            "UsageAddBtn" => "UsageAdd",
            "UsageDrop1Btn" => "UsageDrop1",
            "UsageDrop2Btn" => "UsageDrop2",
            "UsageDrop3Btn" => "UsageDrop3",
            _ => return None,
        }
        .to_string(),
    )
}

/// `<list>:<index>` of a list tick's id.
pub fn list_of(id: &str) -> Option<(&'static str, usize)> {
    let (name, i) = id.split_once(':')?;
    let list = LISTS.iter().find(|(n, _)| *n == name)?.1;
    Some((list, i.parse().ok()?))
}

/// Whether a button can be pressed, by the enable rule the view gives it
/// (view.rs): a click on a disabled one does nothing.
pub fn button_enabled(ui: &PhoneUi<'_>, id: &str) -> Option<bool> {
    let idle = ui.get_idle();
    // a button on a tab not shown is not drawn: a click
    // on it does nothing, but the id is still a button's
    let hidden = !on_view(ui, id);
    Some(
        !hidden
            && match id {
                "FindBtn" => idle && ui.get_find_on(),
                "TestBtn" | "PairBtn" | "QrBtn" => idle && ui.get_job_free(),
                // 7.2: shown by the state, and off while a job runs
                "ForgetBtn" => idle && ui.get_job_free() && ui.get_forget_on(),
                "CancelBtn" => idle && ui.get_job_free() && ui.get_cancel_on(),
                "ForgetYes" | "ForgetKeep" => ui.get_forget_ask(),
                // the bar takes the place of both while it shows: a click on a
                // button that is not drawn does nothing
                "SaveBtn" => ui.get_save_on() && !ui.get_bar_shown(),
                "CloseBtn" => !ui.get_bar_shown(),
                "BarSave" => ui.get_job_free(),
                "BarDiscard" | "BarKeep" => true,
                "KeyLink" => true,
                // the tabs work while the first read runs
                "TabConnections" | "TabReplies" | "TabAlerts" => true,
                // shown by the state, and off while a read is on its way
                "RetryBtn" => ui.get_retry_on() && ui.get_retry_enabled(),
                // the row's + and x: shown by how many boxes there are
                "UsageAddBtn" => idle && ui.get_usage_at_on() && ui.get_usage_at_n() < 3,
                "UsageDrop1Btn" | "UsageDrop2Btn" | "UsageDrop3Btn" => {
                    let k = usage_drop_index(id);
                    let n = ui.get_usage_at_n();
                    idle && ui.get_usage_at_on() && n >= 2 && k <= n
                }
                _ if id.starts_with("Confirm:") => {
                    let cid = &id["Confirm:".len()..];
                    ui.get_cands().iter().any(|c| c.id == cid) && idle && ui.get_job_free()
                }
                _ => return None,
            },
    )
}

/// The 1-based box a threshold x (`UsageDrop2Btn`) removes.
fn usage_drop_index(id: &str) -> i32 {
    id.strip_prefix("UsageDrop")
        .and_then(|k| k.strip_suffix("Btn"))
        .and_then(|k| k.parse().ok())
        .unwrap_or(0)
}

fn flag_on(ui: &PhoneUi<'_>, flag: &str) -> Option<bool> {
    Some(match flag {
        "CommandLinks" => ui.get_command_links(),
        "TrustJoin" => ui.get_trust_join(),
        "Listen" => ui.get_listen(),
        "Usage" => ui.get_usage(),
        "Tasks" => ui.get_tasks(),
        "QuietHours" => ui.get_quiet_hours(),
        "Reply" => ui.get_reply(),
        _ => return None,
    })
}

/// A tick box's state: (on, enabled), by the view's own enable rule.
pub fn tick_state(ui: &PhoneUi<'_>, id: &str) -> Option<(bool, bool)> {
    let flag = FLAGS.iter().find(|(n, _)| *n == id)?.1;
    let on = flag_on(ui, flag)?;
    let idle = ui.get_idle();
    Some((on, idle && on_view(ui, id)))
}

/// The view's flag id of a tick box's id.
pub fn flag_id(id: &str) -> Option<&'static str> {
    FLAGS.iter().find(|(n, _)| *n == id).map(|(_, f)| *f)
}

/// A list tick's (on, enabled), from its row.
pub fn row_state(ui: &PhoneUi<'_>, list: &str, i: usize) -> Option<(bool, bool)> {
    let row = match list {
        "devices" => ui.get_devices().row_data(i),
        "say" => ui.get_say().row_data(i),
        "may" => ui.get_may().row_data(i),
        "events" => ui.get_events().row_data(i),
        "urgent" => ui.get_urgent().row_data(i),
        "also" => ui.get_also().row_data(i),
        "atpc" => ui.get_atpc().row_data(i),
        _ => None,
    }?;
    // a list on a tab not shown cannot be reached: its rows read as off
    let home = LISTS
        .iter()
        .find(|(_, l)| *l == list)
        .map_or("", |(id, _)| *id);
    Some((row.on, row.enabled && on_view(ui, home)))
}

/// A box's text set on the window (not through `edited`: the caller follows
/// with the box's own edit, as a typed key would).
pub fn set_box(ui: &PhoneUi<'_>, id: &str, text: &str) -> bool {
    let t: SharedString = text.into();
    match id {
        "KeyBox" => ui.set_key_text(t),
        "NtfyTopicBox" => ui.set_topic_text(t),
        "NtfyServerBox" => ui.set_server_text(t),
        "NtfyTokenBox" => ui.set_token_text(t),
        "CommandBox" => ui.set_command_text(t),
        "TunnelBox" => ui.set_tunnel_text(t),
        "RelayBox" => ui.set_relay_text(t),
        "UsageAtBox" => ui.set_usage_at_text(t),
        "UsageAt2Box" => ui.set_usage_at_text_2(t),
        "UsageAt3Box" => ui.set_usage_at_text_3(t),
        "TaskMinBox" => ui.set_task_min_text(t),
        "QuietFromBox" => ui.set_from_text(t),
        "QuietToBox" => ui.set_to_text(t),
        _ => return false,
    }
    true
}

// ---------------------------------------------------------------------------
// the readback (10.3)

fn on_off(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

fn enabled(b: bool) -> &'static str {
    if b { "enabled" } else { "disabled" }
}

fn note(n: Nt) -> String {
    format!("{}\n{}", n.tone, n.text)
}

fn box_text(ui: &PhoneUi<'_>, id: &str) -> Option<String> {
    Some(
        match id {
            "KeyBox" => ui.get_key_text(),
            "NtfyTopicBox" => ui.get_topic_text(),
            "NtfyServerBox" => ui.get_server_text(),
            "NtfyTokenBox" => ui.get_token_text(),
            "CommandBox" => ui.get_command_text(),
            "TunnelBox" => ui.get_tunnel_text(),
            "RelayBox" => ui.get_relay_text(),
            "UsageAtBox" => ui.get_usage_at_text(),
            // a box that is not shown has no text
            "UsageAt2Box" if ui.get_usage_at_n() < 2 => Default::default(),
            "UsageAt2Box" => ui.get_usage_at_text_2(),
            "UsageAt3Box" if ui.get_usage_at_n() < 3 => Default::default(),
            "UsageAt3Box" => ui.get_usage_at_text_3(),
            "TaskMinBox" => ui.get_task_min_text(),
            "QuietFromBox" => ui.get_from_text(),
            "QuietToBox" => ui.get_to_text(),
            _ => return None,
        }
        .to_string(),
    )
}

/// A known box the view does not let a key reach: a `set` of it is refused in
/// the shell, as no user could type there.
pub fn box_disabled(ui: &PhoneUi<'_>, id: &str) -> bool {
    BOXES.iter().any(|(n, _)| *n == id) && !box_enabled(ui, id)
}

fn box_enabled(ui: &PhoneUi<'_>, id: &str) -> bool {
    let idle = ui.get_idle() && on_view(ui, id);
    match id {
        "QuietFromBox" | "QuietToBox" => idle && ui.get_times_on(),
        "UsageAtBox" => idle && ui.get_usage_at_on(),
        "UsageAt2Box" => idle && ui.get_usage_at_on() && ui.get_usage_at_n() >= 2,
        "UsageAt3Box" => idle && ui.get_usage_at_on() && ui.get_usage_at_n() >= 3,
        "TaskMinBox" => idle && ui.get_task_min_on(),
        _ => idle,
    }
}

fn list_rows(ui: &PhoneUi<'_>, list: &str) -> Option<String> {
    let rows: Vec<Tk> = match list {
        "devices" => ui.get_devices().iter().collect(),
        "say" => ui.get_say().iter().collect(),
        "may" => ui.get_may().iter().collect(),
        "events" => ui.get_events().iter().collect(),
        "urgent" => ui.get_urgent().iter().collect(),
        "also" => ui.get_also().iter().collect(),
        "atpc" => ui.get_atpc().iter().collect(),
        _ => return None,
    };
    Some(
        rows.iter()
            .map(|r| format!("{} {}\t{}", on_off(r.on), enabled(r.enabled), r.text))
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

/// The element `id`'s text, as `text <id>` writes it: a note its tone then its
/// words; a box its text (`filled` or `empty` for a secret one and the
/// command) then whether it is enabled; a tick `on` or `off` then enabled; a
/// list a line a row; a button whether it is enabled then its label.
pub fn text_of(ui: &PhoneUi<'_>, id: &str) -> Option<String> {
    let text = text_shown(ui, id)?;
    // what is on a tab not shown reads `hidden`
    Some(if on_view(ui, id) {
        text
    } else {
        "hidden".to_string()
    })
}

/// The dot word of a tab: `none`, `changed` or `error`.
fn dot_word(d: Dot) -> &'static str {
    match d {
        Dot::Changed => "changed",
        Dot::Error => "error",
        Dot::None => "none",
    }
}

/// A tab's own readback (`text TabReplies`): `shown` or `not shown`, its dot
/// and its name. The dot is the model's: the sidebar draws one mark for both.
pub fn tab_text(ui: &PhoneUi<'_>, state: &State, id: &str) -> Option<String> {
    let (_, t) = TABS.iter().find(|(n, _)| *n == id)?;
    let shown = ui.get_shown() && ui.get_tab() == t.index() as i32;
    Some(format!(
        "{}\n{}\n{}",
        if shown { "shown" } else { "not shown" },
        dot_word(state.tab_dot(*t)),
        t.name()
    ))
}

fn text_shown(ui: &PhoneUi<'_>, id: &str) -> Option<String> {
    if let Some((_, secret)) = BOXES.iter().find(|(n, _)| *n == id) {
        let text = box_text(ui, id)?;
        let shown = if *secret {
            if text.is_empty() {
                "empty".into()
            } else {
                "filled".into()
            }
        } else {
            text
        };
        return Some(format!("{shown}\n{}", enabled(box_enabled(ui, id))));
    }
    if let Some((on, en)) = tick_state(ui, id) {
        return Some(format!("{}\n{}", on_off(on), enabled(en)));
    }
    if let Some((_, list)) = LISTS.iter().find(|(n, _)| *n == id) {
        return list_rows(ui, list);
    }
    if let Some((list, i)) = list_of(id) {
        let (on, en) = row_state(ui, list, i)?;
        return Some(format!("{}\n{}", on_off(on), enabled(en)));
    }
    if id.starts_with("Confirm:") {
        let en = button_enabled(ui, id)?;
        return Some(format!("{}\nConfirm", enabled(en)));
    }
    Some(match id {
        "Status" => note(ui.get_status()),
        "DeviceNote" => note(ui.get_device_note()),
        "TestNote" => note(ui.get_test_note()),
        "SayNote" => note(ui.get_say_note()),
        "ReplyStatus" => note(ui.get_reply_status()),
        "PairNote" => note(ui.get_pair_note()),
        // 7.4: the warn line after PairNote's words
        "ListenerNote" => note(ui.get_listener_note()),
        // 7.3: the countdown (dim) or, after `until`, the expiry line (warn)
        "Countdown" => note(ui.get_count_note()),
        // 7.1, 10.3: the image gives its version and size and nothing else
        "QrImage" => {
            if ui.get_qr_shown() {
                ui.get_qr_info().to_string()
            } else {
                "none".to_string()
            }
        }
        "QrHint" => format!("{}\n{}", ui.get_qr_line1(), ui.get_qr_line2()),
        "ForgetAsk" => if ui.get_forget_ask() {
            "shown"
        } else {
            "hidden"
        }
        .to_string(),
        "NtfyServerNote" => note(ui.get_server_note()),
        "RelayNote" => note(ui.get_relay_note()),
        "PermitHint" => ui.get_permit_hint().to_string(),
        "CandHint" => ui.get_cand_hint().to_string(),
        "KeyGhost" => ui.get_key_ghost().to_string(),
        "NtfyTopicGhost" => ui.get_topic_ghost().to_string(),
        "NtfyServerGhost" => ui.get_server_ghost().to_string(),
        "NtfyTokenGhost" => ui.get_token_ghost().to_string(),
        "CandPanel" => ui
            .get_cands()
            .iter()
            .map(|c| format!("{}\t{}\t{}", c.code, c.label, c.time))
            .collect::<Vec<_>>()
            .join("\n"),
        "Bar" => if ui.get_bar_shown() {
            "shown"
        } else {
            "hidden"
        }
        .to_string(),
        // the tab shown, by its words
        "Tab" => Tab::ALL
            .get(usize::try_from(ui.get_tab()).unwrap_or(0))
            .map_or("", |t| t.name())
            .to_string(),
        "FindBtn" => format!(
            "{}\n{}",
            enabled(button_enabled(ui, id)?),
            ui.get_find_label()
        ),
        "TestBtn" => format!("{}\nSend test", enabled(button_enabled(ui, id)?)),
        "PairBtn" => format!("{}\nPair phone", enabled(button_enabled(ui, id)?)),
        "QrBtn" => format!("{}\nQR code", enabled(button_enabled(ui, id)?)),
        // a button the state does not show reads `hidden`
        "ForgetBtn" if !ui.get_forget_on() => "hidden".to_string(),
        "ForgetBtn" => format!("{}\nForget phone", enabled(button_enabled(ui, id)?)),
        "CancelBtn" if !ui.get_cancel_on() => "hidden".to_string(),
        "CancelBtn" => format!("{}\nCancel pairing", enabled(button_enabled(ui, id)?)),
        "ForgetYes" if !ui.get_forget_ask() => "hidden".to_string(),
        "ForgetYes" => format!("{}\nForget", enabled(button_enabled(ui, id)?)),
        "ForgetKeep" if !ui.get_forget_ask() => "hidden".to_string(),
        "ForgetKeep" => format!("{}\nKeep", enabled(button_enabled(ui, id)?)),
        // the + and the x are drawn by the number of boxes
        "UsageAddBtn" if ui.get_usage_at_n() >= 3 => "hidden".to_string(),
        "UsageAddBtn" => format!("{}\nAdd", enabled(button_enabled(ui, id)?)),
        "UsageDrop1Btn" | "UsageDrop2Btn" | "UsageDrop3Btn"
            if ui.get_usage_at_n() < 2 || usage_drop_index(id) > ui.get_usage_at_n() =>
        {
            "hidden".to_string()
        }
        "UsageDrop1Btn" | "UsageDrop2Btn" | "UsageDrop3Btn" => {
            format!("{}\nRemove", enabled(button_enabled(ui, id)?))
        }
        "RetryBtn" if !ui.get_retry_on() => "hidden".to_string(),
        "RetryBtn" => format!("{}\nRetry", enabled(button_enabled(ui, id)?)),
        "SaveBtn" | "CloseBtn" if ui.get_bar_shown() => "hidden".to_string(),
        "SaveBtn" => format!("{}\nSave", enabled(button_enabled(ui, id)?)),
        "CloseBtn" => format!("{}\nClose", enabled(button_enabled(ui, id)?)),
        "BarSave" => format!("{}\nSave and close", enabled(button_enabled(ui, id)?)),
        "BarDiscard" => format!("{}\nDiscard", enabled(button_enabled(ui, id)?)),
        "BarKeep" => format!("{}\nKeep editing", enabled(button_enabled(ui, id)?)),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phone::model::{Answer, Button, Msg, update};
    use crate::phone::testkit::read_state;
    use crate::phone::view::{Models, sync};
    use crate::scene;
    use crate::settings::view::SettingsWindow;
    use slint::ComponentHandle;
    use slint::platform::software_renderer::MinimalSoftwareWindow;
    use std::rc::Rc;

    /// A window with the phone pages shown, as the shell shows them.
    fn window() -> (SettingsWindow, Rc<MinimalSoftwareWindow>) {
        let (ui, win) = scene::golden::component(|| SettingsWindow::new().unwrap());
        ui.global::<PhoneUi>().set_shown(true);
        (ui, win)
    }

    #[test]
    fn every_word_of_the_grammar_parses() {
        assert_eq!(
            parse("set TunnelBox my  pc "),
            Ok(Drive::Set {
                id: "TunnelBox".into(),
                text: "my  pc".into()
            })
        );
        assert_eq!(
            parse("set KeyBox"),
            Ok(Drive::Set {
                id: "KeyBox".into(),
                text: String::new()
            })
        );
        assert_eq!(parse("click SaveBtn"), Ok(Drive::Click("SaveBtn".into())));
        assert_eq!(parse("key esc"), Ok(Drive::Key(Press::Esc)));
        assert_eq!(parse("key ctrl+s"), Ok(Drive::Key(Press::CtrlS)));
        assert_eq!(parse("key shift+tab"), Ok(Drive::Key(Press::ShiftTab)));
        assert_eq!(parse("key ctrl+tab"), Ok(Drive::Key(Press::CtrlTab)));
        assert_eq!(
            parse("key ctrl+shift+tab"),
            Ok(Drive::Key(Press::CtrlShiftTab))
        );
        assert_eq!(
            parse("key ctrl+pagedown"),
            Ok(Drive::Key(Press::CtrlPageDown))
        );
        assert_eq!(parse("key ctrl+pageup"), Ok(Drive::Key(Press::CtrlPageUp)));
        assert_eq!(
            parse("click TabAlerts"),
            Ok(Drive::Click("TabAlerts".into()))
        );
        assert_eq!(
            parse("type 안녕하세요 abc"),
            Ok(Drive::Type("안녕하세요 abc".into()))
        );
        assert_eq!(parse("focus KeyBox"), Ok(Drive::Focus("KeyBox".into())));
        assert_eq!(
            parse("tick EventsPanel:2 off"),
            Ok(Drive::Tick {
                id: "EventsPanel:2".into(),
                on: false
            })
        );
        assert_eq!(parse("wait save"), Ok(Drive::Wait(Until::Op(Op::Save))));
        assert_eq!(parse("wait poll"), Ok(Drive::Wait(Until::Poll)));
        assert_eq!(parse("clock +61"), Ok(Drive::Clock(61)));
        assert_eq!(parse("text Status"), Ok(Drive::Text("Status".into())));
        assert_eq!(parse("close"), Ok(Drive::Close));
        assert_eq!(
            parse("page phone:replies"),
            Ok(Drive::Page("phone:replies".into()))
        );
        assert_eq!(
            parse("row pick:claude/skills off"),
            Ok(Drive::Row {
                id: "pick:claude/skills".into(),
                set: Some("off".into())
            })
        );
        assert_eq!(
            parse("row bk-folder  D:\\backups "),
            Ok(Drive::Row {
                id: "bk-folder".into(),
                set: Some("D:\\backups".into())
            })
        );
        assert_eq!(
            parse("row export-go"),
            Ok(Drive::Row {
                id: "export-go".into(),
                set: None
            })
        );
    }

    #[test]
    fn a_line_that_is_not_the_grammar_says_what_is_wrong() {
        for bad in [
            "",
            "   ",
            "click",
            "set",
            "type",
            "focus",
            "text",
            "tick",
            "tick ReplyBox",
            "tick ReplyBox maybe",
            "wait",
            "wait nothing",
            "clock",
            "clock 61",
            "clock -3",
            "clock +x",
            "key f5",
            "hover x",
            "page",
            "row",
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn each_key_holds_its_modifiers() {
        let (t, ctrl, shift) = Press::CtrlS.keys();
        assert!(ctrl && !shift && t == "s");
        let (_, ctrl, shift) = Press::ShiftTab.keys();
        assert!(!ctrl && shift);
        let (t, ctrl, shift) = Press::Space.keys();
        assert!(!ctrl && !shift && t == " ");
        let (t, ctrl, shift) = Press::CtrlTab.keys();
        assert!(ctrl && !shift && t == SharedString::from(Key::Tab));
        let (_, ctrl, shift) = Press::CtrlShiftTab.keys();
        assert!(ctrl && shift);
        let (t, ctrl, _) = Press::CtrlPageDown.keys();
        assert!(ctrl && t == SharedString::from(Key::PageDown));
        let (t, ctrl, _) = Press::CtrlPageUp.keys();
        assert!(ctrl && t == SharedString::from(Key::PageUp));
    }

    #[test]
    fn a_button_and_a_list_tick_have_their_view_ids() {
        assert_eq!(press_id("SaveBtn").as_deref(), Some("Save"));
        assert_eq!(press_id("KeyLink").as_deref(), Some("Link"));
        assert_eq!(press_id("Confirm:abc").as_deref(), Some("Confirm:abc"));
        assert_eq!(press_id("Confirm:"), None);
        assert_eq!(press_id("Nope"), None);
        for (id, press) in [
            ("TabConnections", "TabConnections"),
            ("TabReplies", "TabReplies"),
            ("TabAlerts", "TabAlerts"),
        ] {
            assert_eq!(press_id(id).as_deref(), Some(press));
        }
        for gone in ["Advanced", "TabPhone", "TabOther"] {
            assert_eq!(press_id(gone), None, "{gone} is gone");
        }
        assert_eq!(list_of("MayPanel:3"), Some(("may", 3)));
        assert_eq!(list_of("AlsoPanel:2"), Some(("also", 2)));
        assert_eq!(list_of("EventsPanel:3"), Some(("events", 3)));
        assert_eq!(list_of("EventsPanel"), None);
        assert_eq!(list_of("Nope:1"), None);
        assert_eq!(flag_id("ReplyBox"), Some("Reply"));
    }

    /// The VS Code tasks row is driven by its ids: the tick, and the seconds
    /// box that is in use only while the tick is on; both on the Alerts tab.
    #[test]
    fn the_tasks_row_is_driven_and_its_box_follows_its_tick() {
        let (ui, _win) = window();
        let models = Models::new(&ui);
        let now = chrono::Utc::now();
        let mut s = read_state();
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TasksBox").unwrap(),
            "hidden"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TaskMinBox").unwrap(),
            "hidden"
        );
        update(&mut s, Msg::Click(Button::Tab(Tab::Alerts)), now);
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TasksBox").unwrap(),
            "on\nenabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TaskMinBox").unwrap(),
            "30\nenabled"
        );
        assert_eq!(flag_id("TasksBox"), Some("Tasks"));
        assert!(!box_disabled(&ui.global::<PhoneUi>(), "TaskMinBox"));
        update(
            &mut s,
            Msg::Flag(crate::phone::model::Flag::Tasks, false),
            now,
        );
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TasksBox").unwrap(),
            "off\nenabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TaskMinBox").unwrap(),
            "30\ndisabled"
        );
        assert!(
            box_disabled(&ui.global::<PhoneUi>(), "TaskMinBox"),
            "no key reaches it"
        );
    }

    /// The "Usage at" row follows its boxes: the 2nd and 3rd box and the x's
    /// are there by how many thresholds there are, the + goes at three, a
    /// click on the + or an x is the model's, and a box not shown reads
    /// empty and takes no text.
    #[test]
    fn the_usage_boxes_and_their_buttons_follow_the_count() {
        let (ui, _win) = window();
        let models = Models::new(&ui);
        let now = chrono::Utc::now();
        let mut s = read_state();
        update(&mut s, Msg::Click(Button::Tab(Tab::Alerts)), now);
        sync(&ui, &models, &s, now);
        assert_eq!(BOXES.len(), 13);
        assert_eq!(FLAGS.len(), 7);
        // one box: no x, no second or third box, the + is there
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageAtBox").unwrap(),
            "90\nenabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageAt2Box").unwrap(),
            "\ndisabled"
        );
        assert!(
            box_disabled(&ui.global::<PhoneUi>(), "UsageAt2Box"),
            "no key reaches it"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageAddBtn").unwrap(),
            "enabled\nAdd"
        );
        for id in ["UsageDrop1Btn", "UsageDrop2Btn", "UsageDrop3Btn"] {
            assert_eq!(
                text_of(&ui.global::<PhoneUi>(), id).unwrap(),
                "hidden",
                "{id}"
            );
            assert_eq!(
                button_enabled(&ui.global::<PhoneUi>(), id),
                Some(false),
                "{id}"
            );
        }
        assert_eq!(press_id("UsageAddBtn").as_deref(), Some("UsageAdd"));
        assert_eq!(press_id("UsageDrop2Btn").as_deref(), Some("UsageDrop2"));
        // two boxes
        s.form.usage_at = "75, 90".into();
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageAt2Box").unwrap(),
            "90\nenabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageAt3Box").unwrap(),
            "\ndisabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageDrop1Btn").unwrap(),
            "enabled\nRemove"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageDrop2Btn").unwrap(),
            "enabled\nRemove"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageDrop3Btn").unwrap(),
            "hidden"
        );
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "UsageAddBtn"),
            Some(true)
        );
        // three: the + is gone
        s.form.usage_at = "60, 75, 90".into();
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageAt3Box").unwrap(),
            "90\nenabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageDrop3Btn").unwrap(),
            "enabled\nRemove"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageAddBtn").unwrap(),
            "hidden"
        );
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "UsageAddBtn"),
            Some(false)
        );
        // a set reaches the box it names
        assert!(set_box(&ui.global::<PhoneUi>(), "UsageAt3Box", "95"));
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageAt3Box").unwrap(),
            "95\nenabled"
        );
        // unticked: the row's boxes and buttons are in the view but off
        update(
            &mut s,
            Msg::Flag(crate::phone::model::Flag::Usage, false),
            now,
        );
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageAt2Box").unwrap(),
            "75\ndisabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageDrop1Btn").unwrap(),
            "disabled\nRemove"
        );
        // on another tab they read hidden
        ui.global::<PhoneUi>().set_tab(0);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageAt2Box").unwrap(),
            "hidden"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "UsageDrop1Btn").unwrap(),
            "hidden"
        );
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "UsageAddBtn"),
            Some(false)
        );
    }

    /// 10.3: a secret box and the command give `filled` or `empty` and
    /// nothing of their text; the other boxes, ticks, lists and notes read.
    #[test]
    fn the_readback_gives_no_secret() {
        let (ui, _win) = window();
        let models = Models::new(&ui);
        let mut s = read_state();
        s.form.key = "0123456789abcdef0123456789abcdef".into();
        s.form.topic = "a-topic-nobody-may-read".into();
        s.form.token = "tk_secret".into();
        s.form.command = "curl https://x/?token=hunter2".into();
        sync(&ui, &models, &s, chrono::Utc::now());
        // each box is read on the tab that holds it
        for (tab, id) in [
            (0, "KeyBox"),
            (0, "NtfyTopicBox"),
            (0, "NtfyTokenBox"),
            (0, "CommandBox"),
        ] {
            ui.global::<PhoneUi>().set_tab(tab);
            let t = text_of(&ui.global::<PhoneUi>(), id).unwrap();
            assert!(t.starts_with("filled\n"), "{id}: {t}");
            for secret in ["0123456789abcdef", "nobody", "tk_secret", "hunter2", "curl"] {
                assert!(!t.contains(secret), "{id}: {t}");
            }
        }
        s.form.key.clear();
        sync(&ui, &models, &s, chrono::Utc::now());
        ui.global::<PhoneUi>().set_tab(0);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "KeyBox").unwrap(),
            "empty\nenabled"
        );
        // what is not secret reads as it is, on its own tab
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TunnelBox").unwrap(),
            "hidden",
            "the tunnel box is on Replies"
        );
        ui.global::<PhoneUi>().set_tab(1);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TunnelBox").unwrap(),
            "pc\nenabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "ReplyBox").unwrap(),
            "off\nenabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "MayPanel:0").unwrap(),
            "off\ndisabled"
        );
        ui.global::<PhoneUi>().set_tab(2);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "EventsPanel").unwrap(),
            "on enabled\tdone\noff enabled\tfailed"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "EventsPanel:0").unwrap(),
            "on\nenabled"
        );
        // the form was edited above, so it is dirty: Save is on
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "SaveBtn").unwrap(),
            "enabled\nSave"
        );
        assert_eq!(text_of(&ui.global::<PhoneUi>(), "Bar").unwrap(), "hidden");
        assert!(
            text_of(&ui.global::<PhoneUi>(), "Status")
                .unwrap()
                .contains("\n")
        );
        assert_eq!(text_of(&ui.global::<PhoneUi>(), "Nope"), None);
    }

    /// The tabs by id: which is shown, its dot and name, and a control off
    /// the shown tab reads `hidden` and is neither enabled nor pressed.
    #[test]
    fn a_control_off_the_shown_tab_reads_hidden() {
        let (ui, _win) = window();
        let models = Models::new(&ui);
        let now = chrono::Utc::now();
        let mut s = read_state();
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "Tab").unwrap(),
            "Connections"
        );
        assert_eq!(
            tab_text(&ui.global::<PhoneUi>(), &s, "TabConnections").unwrap(),
            "shown\nnone\nConnections"
        );
        assert_eq!(
            tab_text(&ui.global::<PhoneUi>(), &s, "TabAlerts").unwrap(),
            "not shown\nnone\nAlerts"
        );
        // the Connections tab's own, and what is on the others
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TestBtn").unwrap(),
            "enabled\nSend test"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "RelayBox").unwrap(),
            "\nenabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "CommandLinksBox").unwrap(),
            "off\nenabled"
        );
        for id in [
            "ReplyBox",
            "PairBtn",
            "MayPanel",
            "MayPanel:2",
            "AtPcPanel",
            "AtPcPanel:0",
            "EventsPanel",
            "EventsPanel:0",
            "AlsoPanel:1",
            "SayPanel",
            "TrustJoinBox",
            "TunnelBox",
        ] {
            assert_eq!(
                text_of(&ui.global::<PhoneUi>(), id).unwrap(),
                "hidden",
                "{id}"
            );
        }
        assert_eq!(
            row_state(&ui.global::<PhoneUi>(), "atpc", 0),
            Some((false, false))
        );
        assert_eq!(
            row_state(&ui.global::<PhoneUi>(), "events", 0).map(|r| r.1),
            Some(false)
        );
        assert!(
            box_disabled(&ui.global::<PhoneUi>(), "TunnelBox"),
            "no key reaches it"
        );
        // the strip and the footer are always on view
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "TabAlerts"),
            Some(true)
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "CloseBtn").unwrap(),
            "enabled\nClose"
        );

        // a tab click shows its tab; Replies has its tick and its list
        update(&mut s, Msg::Click(Button::Tab(Tab::Replies)), now);
        sync(&ui, &models, &s, now);
        assert_eq!(text_of(&ui.global::<PhoneUi>(), "Tab").unwrap(), "Replies");
        assert_eq!(
            tab_text(&ui.global::<PhoneUi>(), &s, "TabReplies").unwrap(),
            "shown\nnone\nReplies"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "ReplyBox").unwrap(),
            "off\nenabled"
        );
        assert!(
            text_of(&ui.global::<PhoneUi>(), "MayPanel:3")
                .unwrap()
                .starts_with("on")
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TestBtn").unwrap(),
            "hidden"
        );
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "TestBtn"),
            Some(false)
        );
        // the tunnel, the two ticks and the pairing row are Replies', the
        // relay and the command are not
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TunnelBox").unwrap(),
            "pc\nenabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "ListenBox").unwrap(),
            "off\nenabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TrustJoinBox").unwrap(),
            "off\nenabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "PairBtn").unwrap(),
            "enabled\nPair phone"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "RelayBox").unwrap(),
            "hidden"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "TestBtn").unwrap(),
            "hidden"
        );
        update(&mut s, Msg::Click(Button::Tab(Tab::Alerts)), now);
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "ListenBox").unwrap(),
            "hidden"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "PairBtn").unwrap(),
            "hidden"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "AtPcPanel:0").unwrap(),
            "off\nenabled"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "AtPcPanel").unwrap(),
            "off enabled\tsend\noff enabled\tquiet for 1 min\non enabled\tquiet for 5 min\noff enabled\tquiet for 10 min\noff enabled\tquiet for 15 min\noff enabled\tquiet for 30 min"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "AlsoPanel").unwrap(),
            "on enabled\tChats I run myself, when I'm away\non enabled\tWhen a limit resets with prompts queued\non enabled\tDesktop toast"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "AlsoPanel:2").unwrap(),
            "on\nenabled"
        );
        // Read aloud is on the Alerts tab
        assert!(text_of(&ui.global::<PhoneUi>(), "SayPanel").unwrap() != "hidden");
        update(&mut s, Msg::Click(Button::Tab(Tab::Connections)), now);
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "SayPanel").unwrap(),
            "hidden"
        );
    }

    /// Every id the drive reads or sets is on a tab, so none reads `hidden`
    /// for good.
    #[test]
    fn every_drive_id_has_a_home() {
        let ids = BOXES
            .iter()
            .map(|(n, _)| *n)
            .chain(FLAGS.iter().map(|(n, _)| *n))
            .chain(LISTS.iter().map(|(n, _)| *n));
        for id in ids {
            assert!(crate::phone::model::home_of(id).is_some(), "{id}");
        }
    }

    /// The dot a tab carries reads in the drive.
    #[test]
    fn the_dots_read_in_the_drive() {
        let (ui, _win) = window();
        let models = Models::new(&ui);
        let now = chrono::Utc::now();
        let mut s = read_state();
        update(
            &mut s,
            Msg::Flag(crate::phone::model::Flag::Full, false),
            now,
        );
        update(
            &mut s,
            Msg::Flag(crate::phone::model::Flag::Listen, true),
            now,
        );
        update(&mut s, Msg::Click(Button::Tab(Tab::Replies)), now);
        sync(&ui, &models, &s, now);
        assert_eq!(
            tab_text(&ui.global::<PhoneUi>(), &s, "TabReplies").unwrap(),
            "shown\nchanged\nReplies"
        );
        assert_eq!(
            tab_text(&ui.global::<PhoneUi>(), &s, "TabConnections").unwrap(),
            "not shown\nnone\nConnections"
        );
        update(&mut s, Msg::Click(Button::Save), now);
        update(
            &mut s,
            Msg::OpDone(Op::Save, Answer::failed("need-event", "no")),
            now,
        );
        sync(&ui, &models, &s, now);
        assert_eq!(text_of(&ui.global::<PhoneUi>(), "Tab").unwrap(), "Alerts");
        assert_eq!(
            tab_text(&ui.global::<PhoneUi>(), &s, "TabAlerts").unwrap(),
            "shown\nerror\nAlerts"
        );
    }

    /// A click on a button the view disables does nothing (the drive must not
    /// press what a TouchArea would not): the first look has all of them off.
    #[test]
    fn a_button_is_disabled_while_the_first_read_runs() {
        let (ui, _win) = window();
        let models = Models::new(&ui);
        let mut s = State::new();
        update(&mut s, Msg::Open, chrono::Utc::now());
        sync(&ui, &models, &s, chrono::Utc::now());
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "TestBtn"),
            Some(false)
        );
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "CloseBtn"),
            Some(true)
        );
        assert_eq!(button_enabled(&ui.global::<PhoneUi>(), "Nope"), None);
        let s = read_state();
        sync(&ui, &models, &s, chrono::Utc::now());
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "TestBtn"),
            Some(true)
        );
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "Confirm:x"),
            Some(false)
        );
    }

    /// The unsaved bar takes the place of Save and Close in the footer, so
    /// the drive reads them `hidden` and presses neither while it shows; the
    /// bar's own three work.
    #[test]
    fn the_bar_hides_save_and_close_from_the_drive() {
        let (ui, _win) = window();
        let models = Models::new(&ui);
        let now = chrono::Utc::now();
        let mut s = read_state();
        update(&mut s, Msg::AtPc(None), now);
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "SaveBtn").unwrap(),
            "enabled\nSave"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "CloseBtn").unwrap(),
            "enabled\nClose"
        );
        update(&mut s, Msg::CloseAsked, now);
        sync(&ui, &models, &s, now);
        assert_eq!(text_of(&ui.global::<PhoneUi>(), "Bar").unwrap(), "shown");
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "SaveBtn").unwrap(),
            "hidden"
        );
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "CloseBtn").unwrap(),
            "hidden"
        );
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "SaveBtn"),
            Some(false)
        );
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "CloseBtn"),
            Some(false)
        );
        for id in ["BarSave", "BarDiscard", "BarKeep"] {
            assert_eq!(
                button_enabled(&ui.global::<PhoneUi>(), id),
                Some(true),
                "{id}"
            );
        }
    }

    /// `RetryBtn` reads `hidden` until a first read has failed, `enabled`
    /// while none runs, `disabled` while a retry runs, and `hidden` again
    /// once a read has answered; the drive presses it as `Retry`.
    #[test]
    fn the_retry_button_follows_a_failed_first_read() {
        assert_eq!(press_id("RetryBtn").as_deref(), Some("Retry"));
        let (ui, _win) = window();
        let models = Models::new(&ui);
        let now = chrono::Utc::now();
        let mut s = State::new();
        update(&mut s, Msg::Open, now);
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "RetryBtn").unwrap(),
            "hidden"
        );
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "RetryBtn"),
            Some(false)
        );
        let failed = Answer::failed("load", "the backend would not load");
        update(
            &mut s,
            Msg::ReadDone {
                gen_: 1,
                answer: failed,
            },
            now,
        );
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "RetryBtn").unwrap(),
            "enabled\nRetry"
        );
        assert_eq!(
            button_enabled(&ui.global::<PhoneUi>(), "RetryBtn"),
            Some(true)
        );
        update(&mut s, Msg::Click(Button::Retry), now);
        sync(&ui, &models, &s, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "RetryBtn").unwrap(),
            "disabled\nRetry"
        );
        let ok = read_state();
        sync(&ui, &models, &ok, now);
        assert_eq!(
            text_of(&ui.global::<PhoneUi>(), "RetryBtn").unwrap(),
            "hidden"
        );
    }
}
