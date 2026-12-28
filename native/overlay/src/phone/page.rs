// The phone's pages inside the Settings window (docs/settings-window-spec.md
// 5.2): what carries a press, a tick or a typed text on the phone body to the
// model (model.rs decides everything, wording.rs says it) and the model's
// answers (effects) out. The window and its one shell are settings/; the
// shell owns a [Phone] and calls it, and a [Host] is how the phone asks the
// shell for what only the window can do: a page picked, the sidebar shown
// again, the window closed.
//
// The phone's state lives as long as the process: a change of page never
// discards an edit (2.5). Its first read waits for the first visit of a phone
// page (D14, [Phone::start]).

use std::cell::{Cell, Ref, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use slint::{ComponentHandle, Timer, TimerMode};

use super::drive::Until;
use super::model::{self, Answer, Button, Effect, Field, Flag, Key, Msg, Op, State, Tab, Typed};
use super::view::{self, Models};
use super::{log, ops};
use crate::kit::sys;
use crate::settings::pages::PageId;
use crate::settings::view::{PhoneUi, SettingsWindow};

/// What the phone asks of the window it is in.
pub trait Host {
    fn phone(&self) -> &Phone;
    fn ui(&self) -> &SettingsWindow;
    /// The phone's state moved: the page shown follows its tab and the
    /// sidebar its dots.
    fn moved(&self);
    /// A sidebar entry picked, as a click on it would.
    fn pick(&self, page: PageId);
    /// The close rule (settings::close), as Esc or the Close button ask it.
    fn close(&self);
    /// The model's `Effect::Close`: the window goes, once no write holds it.
    fn closed(&self);
    /// An answer came: one more for a drive `wait` of its kind to take.
    fn arrive(&self, until: Until);
}

/// What a thread or a timer does once it is back on the event loop.
pub type Then = Box<dyn FnOnce(&dyn Host) + Send>;

/// How a thread, a timer or the drive gets back to the host: on the event
/// loop, with the shell's own handle.
pub type Back = fn(Then);

/// The field of a box's id in view.rs, and the longest its text may be
/// (the XAML's MaxLength).
fn field_of(id: &str) -> Option<(Field, usize)> {
    Some(match id {
        "KeyBox" => (Field::Key, usize::MAX),
        "NtfyTopicBox" => (Field::Topic, usize::MAX),
        "NtfyServerBox" => (Field::Server, usize::MAX),
        "NtfyTokenBox" => (Field::Token, usize::MAX),
        "CommandBox" => (Field::Command, usize::MAX),
        "TunnelBox" => (Field::Tunnel, 60),
        "RelayBox" => (Field::Relay, usize::MAX),
        // a whole percent: two digits
        "UsageAtBox" => (Field::UsageAt(0), 2),
        "UsageAt2Box" => (Field::UsageAt(1), 2),
        "UsageAt3Box" => (Field::UsageAt(2), 2),
        "TaskMinBox" => (Field::TaskMin, 5),
        "QuietFromBox" => (Field::From, 5),
        "QuietToBox" => (Field::To, 5),
        _ => return None,
    })
}

fn flag_of(id: &str) -> Option<Flag> {
    Some(match id {
        "Live" => Flag::Live,
        "Toast" => Flag::Toast,
        "CommandLinks" => Flag::CommandLinks,
        "TrustJoin" => Flag::TrustJoin,
        "Permit" => Flag::Permit,
        "PermitChats" => Flag::PermitChats,
        "Ask" => Flag::Ask,
        "Full" => Flag::Full,
        "Compose" => Flag::Compose,
        "Listen" => Flag::Listen,
        "Usage" => Flag::Usage,
        "Reset" => Flag::Reset,
        "Tasks" => Flag::Tasks,
        "QuietHours" => Flag::QuietHours,
        "Reply" => Flag::Reply,
        _ => return None,
    })
}

fn button_of(id: &str) -> Option<Button> {
    if let Some(c) = id.strip_prefix("Confirm:") {
        return Some(Button::Confirm(c.to_string()));
    }
    Some(match id {
        "Find" => Button::Find,
        "Test" => Button::Test,
        "Pair" => Button::Pair,
        "Qr" => Button::Qr,
        "Forget" => Button::Forget,
        "ForgetYes" => Button::ForgetYes,
        "ForgetKeep" => Button::ForgetKeep,
        "Cancel" => Button::Cancel,
        "Save" => Button::Save,
        "Close" => Button::Close,
        "BarSave" => Button::BarSave,
        "BarDiscard" => Button::BarDiscard,
        "BarKeep" => Button::BarKeep,
        "Link" => Button::Link,
        "TabConnections" => Button::Tab(Tab::Connections),
        "TabReplies" => Button::Tab(Tab::Replies),
        "TabAlerts" => Button::Tab(Tab::Alerts),
        "TabNext" => Button::TabStep(1),
        "TabPrev" => Button::TabStep(-1),
        "Retry" => Button::Retry,
        "UsageAdd" => Button::UsageAdd,
        "UsageDrop1" => Button::UsageDrop(0),
        "UsageDrop2" => Button::UsageDrop(1),
        "UsageDrop3" => Button::UsageDrop(2),
        _ => return None,
    })
}

/// The phone: its model, the lists the window shows it through, the helpers
/// it runs and its timer.
pub struct Phone {
    state: RefCell<State>,
    models: Models,
    backend: ops::Backend,
    data: PathBuf,
    running: RefCell<HashMap<Op, ops::Handle>>,
    timer: Timer,
    back: Back,
    /// the first visit has been made: the sketch, the first read
    started: Cell<bool>,
    /// the seconds the drive's `clock` moved the model's time on
    skew: Cell<i64>,
}

impl Phone {
    /// `data` is the data folder, `root` the tool root (its parent, D2).
    pub fn new(ui: &SettingsWindow, data: PathBuf, root: &std::path::Path, back: Back) -> Phone {
        Phone {
            state: RefCell::new(State::new()),
            models: Models::new(ui),
            backend: ops::Backend::from_env(root),
            data,
            running: RefCell::new(HashMap::new()),
            timer: Timer::default(),
            back,
            started: Cell::new(false),
            skew: Cell::new(0),
        }
    }

    pub fn state(&self) -> Ref<'_, State> {
        self.state.borrow()
    }

    /// The model put to `state`, as if started, its helpers the fake of
    /// `dir`: what a test of the whole window does in place of a first read.
    #[cfg(test)]
    pub fn seed(&mut self, state: State, dir: &std::path::Path) {
        self.state = RefCell::new(state);
        self.backend = ops::Backend::Fake(ops::Fake::new(dir));
        self.started.set(true);
    }

    /// The tab shown on the phone pages.
    pub fn tab(&self) -> Tab {
        self.state.borrow().tab
    }

    pub fn started(&self) -> bool {
        self.started.get()
    }

    /// The phone's first visit (D14): the sketch of what config.json has, the
    /// first read, and the window's focus told to the model (no focus event
    /// comes to a window that is not given the front, or is already in it).
    pub fn start(&self, h: &dyn Host, focused: bool) {
        if self.started.replace(true) {
            return;
        }
        if let Some(was) = ops::native_sketch(&self.data.to_string_lossy()) {
            self.dispatch(h, Msg::Sketch(Box::new(was)));
        }
        self.dispatch(h, Msg::Open);
        if focused {
            self.dispatch(h, Msg::Focused);
        }
    }

    /// The model's time: the clock, moved on by the drive's `clock`.
    pub fn now(&self) -> chrono::DateTime<chrono::Utc> {
        chrono::Utc::now() + chrono::Duration::seconds(self.skew.get())
    }

    /// The drive's `clock +N`: the model's time goes on, and it sees it go.
    pub fn skew_by(&self, h: &dyn Host, seconds: i64) {
        self.skew.set(self.skew.get() + seconds);
        self.dispatch(h, Msg::Tick);
    }

    /// A message to the model and what it answers carried out, then the
    /// window shown as the state now is. A panic in either is the B10
    /// fault: the status says so, the log has it, the window stays.
    pub fn dispatch(&self, h: &dyn Host, msg: Msg) {
        let run = std::panic::AssertUnwindSafe(|| self.step(h, msg));
        if let Err(e) = std::panic::catch_unwind(run) {
            let what = e
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_else(|| "a handler failed".into());
            self.step(h, Msg::Fault(what));
        }
    }

    fn step(&self, h: &dyn Host, msg: Msg) {
        let now = self.now();
        let fx = model::update(&mut self.state.borrow_mut(), msg, now);
        // the window is shown as the state now is before an effect runs: a
        // focus asked for a box on another tab finds it on view
        self.show(h.ui());
        h.moved();
        for e in fx {
            self.effect(h, e);
        }
        self.show(h.ui());
        h.moved();
    }

    /// The phone's part of the window shown as the state now is.
    pub fn show(&self, ui: &SettingsWindow) {
        view::sync(ui, &self.models, &self.state.borrow(), self.now());
    }

    fn effect(&self, h: &dyn Host, e: Effect) {
        let p = h.ui().global::<PhoneUi>();
        match e {
            Effect::RunOp { op, input, gen_ } => {
                let script = self.backend.script();
                let data = self.data.clone();
                let back = self.back;
                let handle = ops::start(&self.backend, op, &input, move |answer| {
                    // a helper that never started, or said nothing, wrote
                    // no line of its own (3.4): the window says why
                    if let Some(line) = script
                        .as_deref()
                        .and_then(|s| ops::unanswered_line(op, s, &answer))
                    {
                        log(&data, &line);
                    }
                    back(Box::new(move |h| h.phone().answered(h, op, gen_, answer)));
                });
                self.running.borrow_mut().insert(op, handle);
            }
            Effect::KillOp(op) => {
                if let Some(handle) = self.running.borrow_mut().remove(&op) {
                    handle.kill();
                }
            }
            Effect::PollNow => {
                let data = self.data.to_string_lossy().into_owned();
                let now = self.now();
                let back = self.back;
                std::thread::spawn(move || {
                    let polled = ops::poll(&data, now);
                    back(Box::new(move |h| {
                        h.phone().dispatch(h, Msg::Polled(polled));
                        h.arrive(Until::Poll);
                    }));
                });
            }
            Effect::TimerOn(ms) => {
                let back = self.back;
                self.timer
                    .start(TimerMode::Repeated, Duration::from_millis(ms), move || {
                        back(Box::new(|h| h.phone().dispatch(h, Msg::Tick)));
                    });
            }
            Effect::TimerOff => self.timer.stop(),
            Effect::Focus("BarSave") => p.set_bar_focus(p.get_bar_focus() + 1),
            // with a Maintenance page shown the phone's controls are hidden:
            // keys aimed at one are lost, and the window's Esc and Ctrl+Tab
            // with them
            Effect::Focus(_) if !p.get_shown() => {}
            // a threshold box that `+` just made is not in the window
            // until it is laid out (Slint makes an `if` element then), so
            // the ask is made again once it is
            Effect::Focus(id @ ("UsageAt2Box" | "UsageAt3Box")) => {
                h.ui().invoke_focus_id(id.into());
                let ui = h.ui().as_weak();
                Timer::single_shot(Duration::from_millis(40), move || {
                    if let Some(ui) = ui.upgrade()
                        && ui.global::<PhoneUi>().get_shown()
                    {
                        ui.invoke_focus_id(id.into());
                    }
                });
            }
            Effect::Focus(id) => h.ui().invoke_focus_id(id.into()),
            Effect::OpenUrl(url) => sys::open_url(url),
            Effect::Log(text) => log(&self.data, &text),
            // the bar is the state's `bar`, which `sync` shows
            Effect::ShowBar => {}
            Effect::SetField(id, Typed(text)) => {
                if id == "KeyBox" {
                    p.set_key_text(text.into());
                }
            }
            Effect::Close => h.closed(),
        }
    }

    /// A box's text, cut to its length, goes to the model by its field.
    pub fn edited(&self, h: &dyn Host, id: &str, text: &str) {
        let Some((field, max)) = field_of(id) else {
            return;
        };
        let mut text = text.to_string();
        if text.chars().count() > max {
            text = text.chars().take(max).collect();
            self.write_back(h.ui(), id, &text);
        }
        self.dispatch(h, Msg::Text(field, Typed(text)));
    }

    fn write_back(&self, ui: &SettingsWindow, id: &str, text: &str) {
        let p = ui.global::<PhoneUi>();
        let t = text.into();
        match id {
            "TunnelBox" => p.set_tunnel_text(t),
            "RelayBox" => p.set_relay_text(t),
            "UsageAtBox" => p.set_usage_at_text(t),
            "UsageAt2Box" => p.set_usage_at_text_2(t),
            "UsageAt3Box" => p.set_usage_at_text_3(t),
            "TaskMinBox" => p.set_task_min_text(t),
            "QuietFromBox" => p.set_from_text(t),
            "QuietToBox" => p.set_to_text(t),
            _ => {}
        }
    }

    /// A tick box of the form.
    pub fn flag(&self, h: &dyn Host, id: &str, on: bool) {
        if let Some(f) = flag_of(id) {
            self.dispatch(h, Msg::Flag(f, on));
        }
    }

    /// A row of a list ticked.
    pub fn tick(&self, h: &dyn Host, list: &str, i: i32, on: bool) {
        let i = usize::try_from(i).unwrap_or(usize::MAX);
        let msg = {
            let st = self.state.borrow();
            let name = |v: &[String]| v.get(i).cloned();
            match list {
                "may" => view::MAY_FLAGS.get(i).map(|f| Msg::Flag(*f, on)),
                "also" => view::ALSO_FLAGS.get(i).map(|f| Msg::Flag(*f, on)),
                "devices" => Some(Msg::Device(i, on)),
                "events" => name(&st.was.all_events).map(|n| Msg::Event(n, on)),
                "urgent" => name(&st.was.all_events).map(|n| Msg::Urgent(n, on)),
                "say" => name(&st.was.say_events).map(|n| Msg::Say(n, on)),
                // one choice of many: ticking another off says nothing
                "atpc" => st
                    .at_pc_choices()
                    .get(i)
                    .filter(|_| on)
                    .cloned()
                    .map(Msg::AtPc),
                _ => None,
            }
        };
        if let Some(m) = msg {
            self.dispatch(h, m);
        }
    }

    /// A press by the view's id. `Close` is the window's rule; a tab is a
    /// pick of its sidebar entry; the rest are the model's buttons.
    pub fn press(&self, h: &dyn Host, id: &str) {
        match (id, button_of(id)) {
            ("Close", _) => h.close(),
            (_, Some(Button::Tab(t))) => h.pick(PageId::of_tab(t)),
            (_, Some(b)) => self.dispatch(h, Msg::Click(b)),
            _ => {}
        }
    }

    /// The Enter in the key box.
    pub fn enter_in_key_box(&self, h: &dyn Host) {
        self.dispatch(h, Msg::Key(Key::EnterInKeyBox));
    }

    /// A helper's answer, back on the event loop. A Save that failed brings
    /// the phone's tab forward before the model reads it, so that a box it
    /// names is on view to take the keys.
    pub fn answered(&self, h: &dyn Host, op: Op, gen_: u32, answer: Answer) {
        self.running.borrow_mut().remove(&op);
        if op == Op::Save && !answer.ok && answer.code.as_deref() != Some("no-way") {
            self.come_forward(h);
        }
        self.dispatch(
            h,
            if op == Op::Read {
                Msg::ReadDone { gen_, answer }
            } else {
                Msg::OpDone(op, answer)
            },
        );
        h.arrive(Until::Op(op));
    }

    /// Ctrl+S, from any page. A Save turned down brings the phone's tab
    /// forward.
    pub fn save_key(&self, h: &dyn Host) {
        if self.state.borrow().job.is_some() {
            self.come_forward(h);
        }
        self.dispatch(h, Msg::Key(Key::CtrlS));
    }

    /// The phone's tab shown when another page is: only its pages draw its
    /// status line.
    fn come_forward(&self, h: &dyn Host) {
        if !h.ui().global::<PhoneUi>().get_shown() {
            h.pick(PageId::of_tab(self.tab()));
        }
    }

    /// Esc where the phone has something of its own to put away: the Forget
    /// ask or the unsaved bar. False when it has not, and the window's close
    /// rule is the Esc's.
    pub fn esc(&self, h: &dyn Host) -> bool {
        let own = {
            let st = self.state.borrow();
            st.forget_asked || st.bar
        };
        if own {
            self.dispatch(h, Msg::Key(Key::Esc));
        }
        own
    }

    /// The unsaved bar is up.
    pub fn bar(&self) -> bool {
        self.state.borrow().bar
    }

    /// The window is asked to close, the Maintenance rule passed: the model
    /// decides (an unsaved change shows the bar, a Save under 60 s refuses, a
    /// running Test is killed) and its `Effect::Close` ends the window.
    pub fn close_asked(&self, h: &dyn Host) {
        self.dispatch(h, Msg::CloseAsked);
    }

    /// The first tab that holds something unsaved.
    pub fn first_unsaved(&self) -> Option<Tab> {
        let st = self.state.borrow();
        Tab::ALL.into_iter().find(|t| st.tab_dirty(*t))
    }
}

#[cfg(test)]
mod field_tests {
    use super::*;

    /// Each box's id reaches its own field, with the XAML's MaxLength.
    #[test]
    fn a_box_id_maps_to_its_field_and_length() {
        assert_eq!(field_of("KeyBox"), Some((Field::Key, usize::MAX)));
        assert_eq!(field_of("QuietFromBox"), Some((Field::From, 5)));
        assert_eq!(field_of("TunnelBox"), Some((Field::Tunnel, 60)));
        assert_eq!(field_of("UsageAtBox"), Some((Field::UsageAt(0), 2)));
        assert_eq!(field_of("UsageAt2Box"), Some((Field::UsageAt(1), 2)));
        assert_eq!(field_of("UsageAt3Box"), Some((Field::UsageAt(2), 2)));
        assert_eq!(button_of("UsageAdd"), Some(Button::UsageAdd));
        assert_eq!(button_of("UsageDrop1"), Some(Button::UsageDrop(0)));
        assert_eq!(button_of("UsageDrop2"), Some(Button::UsageDrop(1)));
        assert_eq!(button_of("UsageDrop3"), Some(Button::UsageDrop(2)));
        assert_eq!(button_of("UsageDrop4"), None);
        assert_eq!(field_of("TaskMinBox"), Some((Field::TaskMin, 5)));
        assert_eq!(flag_of("Tasks"), Some(Flag::Tasks));
        assert_eq!(field_of("QuietFromBox"), Some((Field::From, 5)));
        assert_eq!(field_of("QuietToBox"), Some((Field::To, 5)));
        assert_eq!(field_of("Nope"), None);
    }

    /// The drive's tab ids are the sidebar's entries.
    #[test]
    fn a_tab_button_is_a_phone_page() {
        for (id, tab) in [
            ("TabConnections", Tab::Connections),
            ("TabReplies", Tab::Replies),
            ("TabAlerts", Tab::Alerts),
        ] {
            assert_eq!(button_of(id), Some(Button::Tab(tab)));
            assert_eq!(PageId::of_tab(tab).tab(), Some(tab));
        }
    }
}

#[cfg(test)]
mod focus_tests {
    use super::*;
    use crate::scene;
    use slint::platform::WindowEvent;

    struct Window {
        ui: SettingsWindow,
        phone: Phone,
    }

    impl Host for Window {
        fn phone(&self) -> &Phone {
            &self.phone
        }
        fn ui(&self) -> &SettingsWindow {
            &self.ui
        }
        fn moved(&self) {}
        fn pick(&self, _: PageId) {}
        fn close(&self) {}
        fn closed(&self) {}
        fn arrive(&self, _: Until) {}
    }

    /// The model asks for a box's keys while a Maintenance page is shown (the
    /// first read's answer does): the window keeps them, so Esc is still heard.
    #[test]
    fn a_focus_ask_for_a_hidden_box_leaves_the_windows_keys() {
        let (ui, win) = scene::golden::component(|| SettingsWindow::new().unwrap());
        let dir = crate::maint::scratch("phone-page", "focus");
        let h = Window {
            phone: Phone::new(&ui, dir.clone(), &dir, |_| {}),
            ui,
        };
        let said = std::rc::Rc::new(RefCell::new(Vec::<String>::new()));
        let n = said.clone();
        h.ui.on_key(move |k| n.borrow_mut().push(k.into()));
        let _ = scene::golden::render(&h.ui, &win, 760, 560);
        win.dispatch_event(WindowEvent::WindowActiveChanged(true));
        h.ui.invoke_focus_id("".into());
        h.phone.effect(&h, Effect::Focus("KeyBox"));
        slint::platform::update_timers_and_animations();
        let esc: slint::SharedString = slint::platform::Key::Escape.into();
        win.dispatch_event(WindowEvent::KeyPressed { text: esc.clone() });
        win.dispatch_event(WindowEvent::KeyReleased { text: esc });
        assert_eq!(*said.borrow(), ["esc"]);
    }
}
