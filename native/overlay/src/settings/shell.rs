// The Settings window's process after its root is found (docs/settings-window-spec.md
// 3.2): the backend, the lock, the Slint window with its page states - General
// and Skin's [Prefs] (prefs.rs), the Maintenance [State] (maint/pages.rs) and
// the phone's [Phone] (phone/page.rs) - the worker thread's [Worker] and the
// 500 ms look at `window-ask` and at what General and Skin show. Everything
// that decides is in the page states; this file only
// carries: a press goes to the state, the state answers with jobs and
// dialogs, a job's lines come back through `slint::invoke_from_event_loop` to
// the state, and the rows are shown again. One event loop and one Shell hold
// both: a group starts on its first visit (D14), and the phone's own timers
// and helper threads reach the window as a [Host].
//
// The window is on one thread, so its parts are `Rc`s in a thread-local, as
// the console's are, and a callback or a line from the worker reaches them
// through [with_shell] (kit::shell).

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
use slint::{CloseRequestResponse, ComponentHandle, ModelRc, Timer, TimerMode, VecModel};
use windows::Win32::Foundation::HWND;

use super::device::{self, Device};
use super::pages::{self, Move, PageId};
use super::prefs::{self, Prefs};
use super::view::{self, FocusAsk, Line, PhoneUi, SettingsWindow};
use super::{Args, Ask, Asks, Claim, Close};
use crate::kit::Palette;
use crate::kit::shell::{self as kit, Opts, claim_lock, with_shell};
use crate::kit::sys;
use crate::maint::dialogs;
use crate::maint::env::{Env, Procs, SystemProcs};
use crate::maint::pages::{Dialog, Effect, IMPORT_PART, Kind, Page, Row, State};
use crate::maint::run::{Runner, System};
use crate::maint::setup::elevate::SystemElevator;
use crate::maint::setup::privacy::{System as SystemMachine, SystemWriter};
use crate::maint::work::{Deliver, Event, Machinery, Tools, Worker};
use crate::packcli::{Overlay, overlay_state};
use crate::packs::{self, Op};
use crate::phone::drive::Until;
use crate::phone::model::{Button, Msg, Tab};
use crate::phone::page::{Host, Phone, Then};
use crate::{cmdline, open, vstheme, win32};

mod drive;

/// How long `window.up` is tried for and how often (3.3): a looker may open
/// it ten times a second, and a look that lands on the instant the window takes
/// it must not read as another window.
const UP_TRIES: u32 = 20;
const UP_EVERY: Duration = Duration::from_millis(50);

with_shell!(Shell);

/// What General and Skin read, told apart without reading it: config.json,
/// overlay-state.json, data/skins/ and vscode-theme.json by time and length,
/// and the overlay.
type Stamp = ([Option<(SystemTime, u64)>; 4], Overlay);

fn stamp(data: &Path) -> Stamp {
    let of = |name: &str| {
        let m = std::fs::metadata(data.join(name)).ok()?;
        Some((m.modified().ok()?, m.len()))
    };
    let files = [
        "config.json",
        "overlay-state.json",
        "skins",
        "vscode-theme.json",
    ];
    (files.map(of), overlay_state(data))
}

struct Shell {
    ui: SettingsWindow,
    state: RefCell<State>,
    lines: Rc<VecModel<Line>>,
    shown: RefCell<Vec<Row>>,
    /// the page's main buttons, in the footer, and the rows they show
    mains: Rc<VecModel<Line>>,
    shown_mains: RefCell<Vec<Row>>,
    /// the id of the button or icon pressed last: should it go, the window
    /// takes the keys it had
    pressed: RefCell<String>,
    worker: Worker,
    asks: RefCell<Asks>,
    hwnd: Cell<Option<HWND>>,
    timers: RefCell<Vec<Timer>>,
    data: PathBuf,
    setup: PathBuf,
    /// the palette on the window now, so a change of the theme is seen
    palette: Cell<&'static Palette>,
    /// `window.up`, held from the first show to the end
    up: RefCell<Option<File>>,
    /// a close was asked while a write ran: the window closes when it ends
    close_after: Cell<bool>,
    /// the phone's `Effect::Close` came while a write ran: it takes nothing
    /// more, and the window goes when the write ends
    phone_closed: Cell<bool>,
    /// the phone's pages (phone/page.rs), started on their first visit
    phone: Phone,
    /// a phone page is the page shown
    in_phone: Cell<bool>,
    /// General and Skin's model (prefs.rs)
    prefs: RefCell<Prefs>,
    /// Desk device's model (device.rs), and the skins it offers, read on a visit
    device: RefCell<Device>,
    device_packs: RefCell<Vec<(String, String)>>,
    device_ships: RefCell<[String; 2]>,
    /// General, Skin or Desk device, while it is the page shown
    in_prefs: Cell<Option<PageId>>,
    /// what [Prefs] last read, as stamped then
    stamp: Cell<Option<Stamp>>,
    /// this exe, for the pack child
    exe: PathBuf,
    /// the Maintenance pages have had their first visit (`State::start`)
    maint_started: Cell<bool>,
    /// the page the command line named: the first visit
    first: Option<PageId>,
    /// the sidebar as the window has it, so only a change is set again
    sidebar: RefCell<Vec<pages::Item>>,
    /// the same of the tabs
    tabs: RefCell<Vec<pages::Item>>,
    /// CHATQ_SETTINGS_DRIVE (drive.rs)
    drive: drive::Driver,
}

/// `dir` in Explorer; the error in words for the status line.
fn explore(dir: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW: explorer makes its own window, no console beside it
    std::process::Command::new("explorer.exe")
        .arg(dir)
        .creation_flags(0x0800_0000)
        .spawn()
        .map(drop)
        .map_err(|e| format!("Explorer did not start ({e})."))
}

/// How the phone's threads and timers get back to the shell: on the event
/// loop, if the window still has one.
fn back(f: Then) {
    let _ = slint::invoke_from_event_loop(move || with_shell(|s| f(&**s)));
}

/// The palette of `data/config.json`'s theme (`overlay.theme`): dark, light,
/// system (Windows' own now) or vscode (vstheme.rs). vscode where none is set
/// or the file cannot be read, dark for a word not known, as the host has it.
fn theme_of(data: &Path) -> &'static Palette {
    let config = std::fs::read_to_string(data.join("config.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();
    let theme = match &config["overlay"]["theme"] {
        Value::Null => "vscode".into(),
        v => v.as_str().unwrap_or_default().to_lowercase(),
    };
    match theme.as_str() {
        "system" => Palette::of(win32::system_dark()),
        "vscode" => vstheme::read(data).palette,
        t => Palette::of(t != "light"),
    }
}

impl Host for Shell {
    fn phone(&self) -> &Phone {
        &self.phone
    }

    fn ui(&self) -> &SettingsWindow {
        &self.ui
    }

    fn moved(&self) {
        self.head();
    }

    fn pick(&self, page: PageId) {
        self.pick_elsewhere(page.word());
    }

    fn close(&self) {
        Shell::close(self);
    }

    /// The phone's `Effect::Close`: the window goes, and with its last window
    /// the event loop. The model decides on a bar's button or a Save's answer,
    /// so a write or a pack child may have started since it was asked: then
    /// the window waits, as for any close (2.8 step 1).
    fn closed(&self) {
        if self.held() {
            self.phone_closed.set(true);
            self.wait();
        } else {
            let _ = self.ui.hide();
        }
    }

    fn arrive(&self, until: Until) {
        self.drive.arrive(until);
    }
}

impl Shell {
    /// The page shown: General or Skin, the phone tab, or the Maintenance
    /// page.
    fn shown_page(&self) -> PageId {
        if let Some(p) = self.in_prefs.get() {
            p
        } else if self.in_phone.get() {
            PageId::of_tab(self.phone.tab())
        } else {
            PageId::of(self.state.borrow().page)
        }
    }

    /// The rows on view that go by id: General's and Skin's, or the
    /// Maintenance page's once it has had its first visit.
    fn rows_on_view(&self) -> Vec<Row> {
        if let Some(p) = self.in_prefs.get() {
            self.prefs_rows(p)
        } else if self.maint_started.get() && !self.in_phone.get() {
            self.state.borrow().rows()
        } else {
            Vec::new()
        }
    }

    /// Desk device is the page shown.
    fn in_device(&self) -> bool {
        self.in_prefs.get() == Some(PageId::Device)
    }

    /// The rows of General, Skin or Desk device.
    fn prefs_rows(&self, page: PageId) -> Vec<Row> {
        if page == PageId::Device {
            self.device.borrow().rows()
        } else {
            self.prefs.borrow().rows(page)
        }
    }

    /// The status line of the one shown.
    fn prefs_status(&self) -> String {
        if self.in_device() {
            self.device.borrow().status.clone()
        } else {
            self.prefs.borrow().status.clone()
        }
    }

    /// The sidebar as it now is, for the key walk.
    fn items(&self) -> Vec<pages::Item> {
        let shown = self.shown_page();
        pages::sidebar(
            shown,
            &self.state.borrow(),
            &self.phone.state(),
            crate::app::PANEL_ONLY,
        )
    }

    /// The tabs of the page shown as they now are.
    fn tabs(&self) -> Vec<pages::Item> {
        pages::tabs(self.shown_page(), &self.phone.state())
    }

    /// What follows the page shown: the heading, whose body is on, the
    /// sidebar, the tabs. A sidebar or tabs that are the same are not set
    /// again.
    fn head(&self) {
        let page = self.shown_page();
        self.ui.set_heading(page.heading().into());
        self.ui.global::<PhoneUi>().set_shown(self.in_phone.get());
        let items = self.items();
        if *self.sidebar.borrow() != items {
            let shown = view::entries(&items);
            self.ui
                .set_pages(ModelRc::from(Rc::new(VecModel::from(shown))));
            self.ui.set_page_at(view::current(&items));
            *self.sidebar.borrow_mut() = items;
        }
        let tabs = self.tabs();
        if *self.tabs.borrow() != tabs {
            let shown = view::entries(&tabs);
            self.ui
                .set_tabs(ModelRc::from(Rc::new(VecModel::from(shown))));
            *self.tabs.borrow_mut() = tabs;
        }
    }

    /// The footer's bar: a counted step of the Maintenance page shown, while
    /// its line is still what the status says.
    fn progress(&self) {
        let maint = self.in_prefs.get().is_none() && self.maint_started.get();
        let step = maint.then(|| self.state.borrow().progress().cloned());
        let step = step.flatten();
        let at = step.as_ref().map_or(-1, |s| i32::from(s.percent));
        self.ui
            .set_progress_words(step.map_or_else(String::new, |s| s.words).into());
        self.ui.set_progress_at(at);
    }

    /// The page's rows on the window: a row that stays is kept
    /// ([view::set_rows]), so a field being typed in or an open list keeps the
    /// keys through a line from the worker. A button or icon that was pressed
    /// and has now gone (a Cancel, a section's Details) may have had them, and
    /// Slint gives them to no one: the window takes them, or Esc and Ctrl+Tab
    /// would not be heard. The Maintenance pages have no rows before their
    /// first visit.
    fn show(&self) {
        let (rows, status) = if let Some(p) = self.in_prefs.get() {
            (self.prefs_rows(p), self.prefs_status())
        } else if self.maint_started.get() {
            let st = self.state.borrow();
            (st.rows(), st.status.clone())
        } else {
            (Vec::new(), String::new())
        };
        // the page's main buttons go to the footer, which a phone page has its
        // own Save in
        let (mut mains, rows): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| r.main);
        if self.in_phone.get() {
            mains.clear();
        }
        let gone = {
            let mut shown = self.shown.borrow_mut();
            let mut shown_mains = self.shown_mains.borrow_mut();
            let id = self.pressed.borrow();
            // the row it is on: an icon that is another row's now is a new
            // one, as Pair is once the device is paired
            let on = |rows: &[Row], mains: &[Row]| {
                rows.iter()
                    .chain(mains)
                    .find(|r| {
                        (r.kind == Kind::Button && r.id == *id)
                            || r.acts.iter().any(|a| a.id == *id)
                    })
                    .map(|r| r.id.clone())
            };
            let was = on(&shown, &shown_mains);
            let gone = was.is_some() && was != on(&rows, &mains);
            view::set_rows(&self.lines, &mut shown, rows);
            view::set_rows(&self.mains, &mut shown_mains, mains);
            gone
        };
        if gone {
            self.pressed.borrow_mut().clear();
            self.ui.invoke_focus_id("".into());
        }
        self.ui.set_status(status.into());
        self.progress();
        self.head();
    }

    /// What the state asked for: the worker's jobs, a dialog's thread.
    fn run(&self, fx: Vec<Effect>) {
        for e in fx {
            match e {
                Effect::Job(j) => self.worker.send(j),
                Effect::Dialog(d) => self.dialog(d),
                Effect::Open(dir) => self.open(&dir),
                Effect::OpenFile(file) => self.open_file(&file),
            }
        }
        self.show();
    }

    /// A folder in Explorer; one that is not there yet is said so.
    fn open(&self, dir: &Path) {
        if !dir.is_dir() {
            self.state.borrow_mut().status =
                "That folder is not there yet: no pass has been made to it.".into();
        } else if let Err(why) = explore(dir) {
            self.state.borrow_mut().status = why;
        }
    }

    /// A file through the shell's own open (Explorer opens it with what
    /// Windows has for it).
    fn open_file(&self, file: &Path) {
        use std::os::windows::process::CommandExt;
        let spawned = std::process::Command::new("explorer.exe")
            .arg(file)
            .creation_flags(0x0800_0000)
            .spawn();
        let mut st = self.state.borrow_mut();
        st.status = match spawned {
            Ok(_) => "Opened with Windows' own program for it.".into(),
            Err(e) => format!("Explorer did not start ({e})."),
        };
    }

    /// A picker on a thread of its own - it runs a message loop - owned by the
    /// window, so the window is disabled while it is up; its answer comes
    /// back to the event loop.
    fn dialog(&self, d: Dialog) {
        let owner = self.hwnd.get().map(|h| h.0 as isize);
        let name = self.state.borrow().default_name().to_string();
        let spawned = std::thread::Builder::new()
            .name("settings-dialog".into())
            .spawn(move || {
                let answer = match d {
                    Dialog::SaveZip => dialogs::zip(owner, dialogs::SAVE_TITLE, &name, true),
                    Dialog::OpenZip => dialogs::zip(owner, dialogs::OPEN_TITLE, "", false),
                    Dialog::OpenFolder => sys::pick_folder(owner, dialogs::FOLDER_TITLE, ""),
                    Dialog::BackupFolder => sys::pick_folder(owner, dialogs::BACKUP_TITLE, ""),
                };
                let _ = slint::invoke_from_event_loop(move || {
                    with_shell(|s| s.dialog_done(d, answer));
                });
            });
        if spawned.is_err() {
            self.state.borrow_mut().status = "The window for choosing a file did not open.".into();
        }
    }

    fn dialog_done(&self, d: Dialog, answer: Result<Option<PathBuf>, String>) {
        match answer {
            Ok(path) => {
                let fx = self.state.borrow_mut().dialog_done(d, path);
                self.run(fx);
            }
            Err(e) => {
                self.state.borrow_mut().status =
                    format!("The window for choosing a file did not open ({e}).");
                self.show();
            }
        }
    }

    fn event(&self, ev: Event) {
        let fx = self.state.borrow_mut().on_event(&ev);
        self.run(fx);
        self.look();
        self.waited();
    }

    /// A plan or a result that came is put on view: the button that runs it is
    /// in the footer, where it could be pressed with the plan still under the
    /// fold. On another page nothing moves, and it is put on view when its own
    /// page is next shown.
    fn look(&self) {
        let Some(id) = self.state.borrow().look else {
            return;
        };
        if self.rows_on_view().iter().any(|r| r.id == id) {
            self.state.borrow_mut().look = None;
            self.ui.invoke_hold(id.into());
        }
    }

    /// Whether a close has something to wait for: a Maintenance write, or a
    /// pack child, whose answer this window has to act on.
    fn held(&self) -> bool {
        self.state.borrow().writing || self.prefs.borrow().busy
    }

    /// What a close waited for may have ended: then the window goes on with
    /// it.
    fn waited(&self) {
        if self.held() {
            return;
        }
        if self.phone_closed.get() {
            // the phone has answered: asked again, a Discard's bar would be back
            let _ = self.ui.hide();
        } else if self.close_after.replace(false) {
            // the rule is run again
            self.close();
        }
    }

    /// A press on Desk device: the op it asks for, as a child on a thread of
    /// its own. The window may close with it out: the child ends by itself,
    /// and what it saves is in config.json.
    fn press_device(&self, id: &str) {
        let ask = self.device.borrow_mut().press(id);
        self.show_device();
        let Some(ask) = ask else {
            return;
        };
        let op = ask["op"].as_str().unwrap_or_default().to_string();
        let text = zeroize::Zeroizing::new(ask.to_string());
        let exe = self.exe.clone();
        let data = std::path::absolute(&self.data).unwrap_or_else(|_| self.data.clone());
        std::thread::spawn(move || {
            let out = device::run(&exe, &data, &text);
            let _ = slint::invoke_from_event_loop(move || {
                with_shell(|s| s.device_done(&op, out));
            });
        });
    }

    fn device_done(&self, op: &str, out: Result<String, String>) {
        self.device.borrow_mut().answered(op, out);
        self.read_device();
        // the page may have been left meanwhile
        if self.in_device() {
            self.show_device();
        }
    }

    /// Desk device shown again. A button that went (Forget's ask, a pairing
    /// that came) may have had the keys, and Slint gives them to no one: the
    /// window takes them, or Esc and Ctrl+Tab would not be heard.
    fn show_device(&self) {
        let ids = || -> Vec<String> {
            let shown = self.shown.borrow();
            shown.iter().map(|r| r.id.clone()).collect()
        };
        let had = ids();
        self.show();
        let now = ids();
        if had.iter().any(|id| !now.contains(id)) {
            self.ui.invoke_focus_id("".into());
        }
    }

    /// config.json, device.json and the link's lock read again. True when the
    /// page may have changed.
    fn read_device(&self) -> bool {
        let mut d = self.device.borrow_mut();
        let seen = device::read(
            &self.data,
            self.device_packs.borrow().clone(),
            self.device_ships.borrow().clone(),
            d.seen(),
        );
        d.take(seen, chrono::Utc::now())
    }

    fn press(&self, id: &str) {
        // the user is at work on the page: it is not scrolled for them again
        self.ui.invoke_let_go();
        *self.pressed.borrow_mut() = id.to_string();
        if self.in_device() {
            self.press_device(id);
            return;
        }
        if self.in_prefs.get().is_some() {
            let fx = self.prefs.borrow_mut().press(id, Instant::now());
            self.run_prefs(fx);
            return;
        }
        let fx = self.state.borrow_mut().press(id);
        self.run(fx);
    }

    fn tick(&self, id: &str, on: bool) {
        self.ui.invoke_let_go();
        // the keys are on a box now, not on what was pressed before
        self.pressed.borrow_mut().clear();
        // on General and Skin a radio is a pick as a press is, a CLI's tick
        // the other state, and the lines' tick picks what it now says
        if self.in_prefs.get().is_some() {
            match id {
                "lines" => self.press(if on { "lines:on" } else { "lines:off" }),
                _ => self.press(id),
            }
            return;
        }
        let fx = self.state.borrow_mut().tick(id, on);
        self.run(fx);
    }

    /// config.json, the worn pack, the skins and the overlay read again.
    fn read_prefs(&self) {
        self.stamp.set(Some(stamp(&self.data)));
        let seen = prefs::read(&self.data);
        let mut p = self.prefs.borrow_mut();
        if self.in_prefs.get() == Some(PageId::Skin) {
            prefs::look(&self.data, &seen.packs, &mut p.faces);
        }
        p.take(seen, Instant::now());
    }

    /// The same with the packs' faces made again, whose files may have changed.
    fn rescan(&self) {
        self.prefs.borrow_mut().faces.clear();
        self.read_prefs();
    }

    /// data/skins/ in Explorer, made first where no pack has been.
    fn open_skins(&self) {
        let dir = std::path::absolute(&self.data)
            .unwrap_or_else(|_| self.data.clone())
            .join("skins");
        let opened = std::fs::create_dir_all(&dir)
            .map_err(|e| format!("{} could not be made ({e}).", dir.display()))
            .and_then(|()| explore(&dir));
        if let Err(why) = opened {
            self.prefs.borrow_mut().status = why;
        }
    }

    /// What General and Skin's model asked for: a line to the overlay, a
    /// write of its own, the skins read again, the pack child.
    fn run_prefs(&self, fx: Vec<prefs::Effect>) {
        for e in fx {
            match e {
                prefs::Effect::Send(verb) => cmdline::send(&self.data, &verb),
                prefs::Effect::Write(verb) => {
                    let says = prefs::write(&self.data, &verb);
                    self.prefs.borrow_mut().wrote(says);
                    self.read_prefs();
                    self.look_for_theme();
                }
                prefs::Effect::Live(tool, on) => {
                    let says = prefs::live(&self.data, tool, on);
                    self.prefs.borrow_mut().wrote(says);
                    self.read_prefs();
                }
                prefs::Effect::Rescan => self.rescan(),
                prefs::Effect::Folder => self.open_skins(),
                prefs::Effect::Pack(op) => self.pack(op),
            }
        }
        self.show();
    }

    /// The child that does a pack's zip work (packs::args), on a thread of
    /// its own.
    fn pack(&self, op: Op) {
        let exe = self.exe.clone();
        let data = std::path::absolute(&self.data).unwrap_or_else(|_| self.data.clone());
        std::thread::spawn(move || {
            use std::process::{Command, Stdio};
            let ran = Command::new(exe)
                .args(packs::args(&data, &op))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .output();
            let ran = ran.map(|o| {
                (
                    o.status.code(),
                    String::from_utf8_lossy(&o.stdout).into_owned(),
                )
            });
            let _ = slint::invoke_from_event_loop(move || {
                with_shell(|s| s.pack_done(&op, ran));
            });
        });
    }

    fn pack_done(&self, op: &Op, ran: std::io::Result<(Option<i32>, String)>) {
        let fx = match ran {
            Ok((code, out)) => {
                let now = Instant::now();
                self.prefs
                    .borrow_mut()
                    .answered(op, code, &out, &self.data, now)
            }
            Err(e) => {
                self.prefs.borrow_mut().not_started(op, &e.to_string());
                Vec::new()
            }
        };
        self.run_prefs(fx);
        // the icon pressed is gone, or another's now with the keys still on
        // it: the window takes them, as in show_device
        if matches!(op, Op::Get(_) | Op::Remove(_)) && self.in_prefs.get() == Some(PageId::Skin) {
            self.ui.invoke_focus_id("".into());
        }
        self.waited();
    }

    /// General, Skin or Desk device shown, read as it now is. A panel-only
    /// build has no Skin page: General stands in for it.
    fn visit_prefs(&self, page: PageId) {
        let page = listed(page);
        self.pressed.borrow_mut().clear();
        self.ui.invoke_to_top();
        self.in_phone.set(false);
        self.in_prefs.set(Some(page));
        self.read_shown();
        self.show();
    }

    /// What the prefs page shown needs, read on its visit.
    fn read_shown(&self) {
        if self.in_device() {
            *self.device_packs.borrow_mut() = device::packs(&self.data);
            let image = crate::device::update::folder();
            *self.device_ships.borrow_mut() = crate::device::update::all_shipped(&image);
            self.read_device();
        } else {
            self.rescan();
        }
    }

    /// General or Skin on view: read again when what they show has changed,
    /// and shown again when a pick was not taken in time.
    fn look_for_prefs(&self) {
        if self.in_prefs.get().is_none() {
            return;
        }
        // the transfer's progress moves by the second: always read
        if self.in_device() {
            if self.read_device() {
                self.show_device();
            }
            return;
        }
        let (was, now) = (self.stamp.get(), stamp(&self.data));
        if was.is_none_or(|w| w.0[2] != now.0[2]) {
            // a pack came, went or was replaced: its face may be another
            self.rescan();
        } else if was != Some(now) {
            self.read_prefs();
        } else if !self.prefs.borrow_mut().tick(Instant::now()) {
            return;
        }
        self.show();
    }

    fn edited(&self, id: &str, text: &str) {
        self.ui.invoke_let_go();
        self.pressed.borrow_mut().clear();
        if self.in_device() {
            self.device.borrow_mut().edit(id, text);
        } else {
            self.state.borrow_mut().edit(id, text);
        }
        // the field shows what was typed already; only the rows that follow
        // from it (a map's Import button) are set again
        self.show();
    }

    fn accepted(&self, id: &str, text: &str) {
        self.ui.invoke_let_go();
        // Enter in a box of Desk device does nothing: the op is a button's
        if self.in_device() {
            return;
        }
        let fx = self.state.borrow_mut().accept(id, text);
        self.run(fx);
    }

    /// A pick of the sidebar or of a tab: a page, a group's head (the tab it
    /// was left on) or a section of Setup view by its deep word.
    fn page_pick(&self, id: &str) {
        match PageId::parse(id) {
            Some(p) if p.is_phone() => {
                self.visit_phone(p.tab().unwrap_or_else(|| self.phone.tab()), true)
            }
            Some(p) if p.is_prefs() => self.visit_prefs(p),
            Some(PageId::Maintenance) => {
                // the word import is a place on Export's page, not a tab
                let left = match self.state.borrow().page {
                    Page::Import => Page::Export,
                    p => p,
                };
                self.visit_maint(PageId::of(left).word());
            }
            Some(p) => self.visit_maint(p.word()),
            None => self.visit_maint(id),
        }
    }

    /// A pick that did not come from the sidebar or a tab (the drive's): a
    /// click there takes the keys first, so this takes them after.
    fn pick_elsewhere(&self, id: &str) {
        let was = self.shown_page();
        self.page_pick(id);
        self.keep_keys(was);
    }

    /// The page is not the one it was: the box that had the keys may be gone
    /// with its page, and with no item on view that has them Esc and Ctrl+Tab
    /// are not heard. The window takes them.
    fn keep_keys(&self, was: PageId) {
        if self.shown_page() != was {
            self.ui.invoke_focus_id("".into());
        }
    }

    /// A phone tab shown. The phone starts here on its first visit (D14),
    /// `focused` being whether the window is known to have the focus.
    fn visit_phone(&self, tab: Tab, focused: bool) {
        // a phone that has closed has no page to show
        if self.phone_closed.get() {
            return;
        }
        self.pressed.borrow_mut().clear();
        self.ui.invoke_to_top();
        self.in_prefs.set(None);
        self.in_phone.set(true);
        self.phone.start(self, focused);
        self.phone.dispatch(self, Msg::Click(Button::Tab(tab)));
        self.show();
    }

    /// A Maintenance page (or a section of Setup view) shown. The pages
    /// start here on their first visit (D14): their tool list, plans and
    /// lists are asked for then.
    fn visit_maint(&self, id: &str) {
        self.pressed.borrow_mut().clear();
        self.land(PageId::parse(id));
        self.in_prefs.set(None);
        self.in_phone.set(false);
        let fx = {
            let mut st = self.state.borrow_mut();
            if self.maint_started.replace(true) {
                st.pick(id)
            } else {
                let section = id.starts_with("setup:");
                st.page = if section {
                    Page::Setup
                } else {
                    Page::parse(id).unwrap_or(st.page)
                };
                let mut fx = st.start();
                if section {
                    fx.extend(st.pick(id));
                }
                fx
            }
        };
        self.run(fx);
        self.look();
    }

    /// Where the rows stand on coming to `page`: the word `import` lands on
    /// the second half of the Export / Import page and holds it there, any
    /// other word starts at the top.
    fn land(&self, page: Option<PageId>) {
        if page == Some(PageId::Import) {
            self.ui.invoke_hold(IMPORT_PART.into());
        } else {
            self.ui.invoke_to_top();
        }
    }

    /// A key that moves over the sidebar's entries or the tabs: the page
    /// follows.
    fn walk(&self, items: &[pages::Item], by: &str) {
        let by = match by {
            "up" => Move::Prev,
            "down" => Move::Next,
            "home" => Move::First,
            _ => Move::Last,
        };
        if let Some(id) = pages::step(items, by) {
            self.page_pick(&id);
        }
    }

    /// Ctrl+Tab and its fellows: over every page, whatever tab it is behind.
    fn along(&self, by: Move) {
        if let Some(p) = pages::along(self.shown_page(), crate::app::PANEL_ONLY, by) {
            self.page_pick(p.word());
        }
    }

    /// A close, from the window's frame, Esc or Close, by the one rule (2.8).
    /// Refused while a write or a pack child runs, which says so (on the page
    /// it belongs to) and closes the window when it has ended. Otherwise the
    /// phone is asked, on whatever page: a change not saved brings its tab
    /// forward with the bar, a Save it will not leave brings it forward to say
    /// so, and the model's own `Effect::Close` ends the window.
    fn close_request(&self) -> CloseRequestResponse {
        let verdict = super::close(
            &self.state.borrow(),
            self.prefs.borrow().busy,
            self.phone.started(),
        );
        match verdict {
            Close::Refused => {
                self.close_after.set(true);
                self.wait();
                CloseRequestResponse::KeepWindowShown
            }
            Close::Phone => {
                let was = self.shown_page();
                // the tab with the change is on view before the bar is: the
                // bar's Save takes the focus as it appears
                let here = self.in_phone.get() && self.phone.state().tab_dirty(self.phone.tab());
                if !here && let Some(tab) = self.phone.first_unsaved() {
                    self.visit_phone(tab, true);
                }
                self.phone.close_asked(self);
                let closing = self.phone.state().closing;
                if !closing && !self.in_phone.get() {
                    self.visit_phone(self.phone.tab(), true);
                }
                // the bar's Save has the keys when the bar is up
                if !closing && !self.phone.bar() {
                    self.keep_keys(was);
                }
                CloseRequestResponse::KeepWindowShown
            }
            Close::Go => CloseRequestResponse::HideWindow,
        }
    }

    /// A close held: the page of what it waits for comes forward and says so,
    /// the Maintenance page for a write, Skin for a pack child.
    fn wait(&self) {
        // the keys leave a phone box before it is hidden
        if self.in_phone.replace(false) {
            self.ui.invoke_focus_id("".into());
        }
        if self.state.borrow().writing {
            self.in_prefs.set(None);
            self.state.borrow_mut().status = super::WRITING.into();
            self.show();
        } else {
            let was = self.shown_page();
            self.visit_prefs(PageId::Skin);
            self.prefs.borrow_mut().status = super::PACK_OUT.into();
            self.show();
            // the tabs that had them may be gone
            self.keep_keys(was);
        }
    }

    /// Esc and Close: a close as the frame's x asks it.
    fn close(&self) {
        if self.close_request() == CloseRequestResponse::HideWindow {
            let _ = self.ui.hide();
        }
    }

    /// The window's chords: `esc`, `ctrl-s` (the phone's Save, from any
    /// page), `next` and `prev`.
    fn key(&self, k: &str) {
        match k {
            "esc" => self.esc(),
            "ctrl-s" => {
                if self.phone.started() {
                    self.phone.save_key(self);
                }
            }
            "next" => self.along(Move::Next),
            _ => self.along(Move::Prev),
        }
    }

    /// Esc: the phone's own first (the Forget ask, the unsaved bar), then a
    /// close.
    fn esc(&self) {
        if !(self.in_phone.get() && self.phone.esc(self)) {
            self.close();
        }
    }

    /// The window was asked for again: a close held for a write or a pack
    /// child is taken back, with the words that said it would close.
    fn stay(&self) {
        if !self.close_after.replace(false) || self.phone_closed.get() {
            return;
        }
        {
            let mut st = self.state.borrow_mut();
            if st.status == super::WRITING {
                st.status.clear();
            }
            let mut prefs = self.prefs.borrow_mut();
            if prefs.status == super::PACK_OUT {
                prefs.status.clear();
            }
        }
        self.show();
    }

    /// A second `--settings`'s ask, if one came: the page switches, a source
    /// is planned, and the window comes forward.
    fn look_for_ask(&self) {
        let Some(ask) = self.asks.borrow_mut().poll() else {
            return;
        };
        self.stay();
        let was = self.shown_page();
        match ask.page {
            Some(p) if p.is_phone() || p.is_prefs() => self.page_pick(p.word()),
            // the tab it was left on, as a click on the sidebar's entry
            Some(p @ PageId::Maintenance) if ask.source.is_none() => self.page_pick(p.word()),
            Some(_) => self.ask_maint(&ask),
            None => {}
        }
        self.keep_keys(was);
        if let Some(h) = self.hwnd.get() {
            sys::bring_forward(h, open::nofront());
        }
    }

    /// An ask for a Maintenance page, with the source an Import is to plan.
    fn ask_maint(&self, ask: &Ask) {
        if self.maint_started.get() {
            self.pressed.borrow_mut().clear();
            self.land(ask.page.map(PageId::target));
            self.in_prefs.set(None);
            self.in_phone.set(false);
            let fx = self.state.borrow_mut().on_ask(ask);
            self.run(fx);
            self.look();
            return;
        }
        let page = {
            let mut st = self.state.borrow_mut();
            if let Some(page) = ask.page.map(PageId::target).and_then(PageId::maint) {
                st.page = page;
            }
            if st.page == Page::Import && ask.source.is_some() {
                st.import.src = ask.source.clone();
            }
            st.page
        };
        self.visit_maint(PageId::of(page).word());
    }

    /// The window repainted, title bar included, when the config's theme or
    /// VS Code's has changed.
    fn look_for_theme(&self) {
        let palette = theme_of(&self.data);
        if std::ptr::eq(palette, self.palette.replace(palette)) {
            return;
        }
        view::paint_with(&self.ui, palette);
        if let Some(h) = self.hwnd.get() {
            sys::dark_title(h, palette.dark());
        }
    }

    /// The window exists, hidden: its hooks, `window.up`, the first show.
    fn made(&self, hwnd: HWND) {
        self.hwnd.set(Some(hwnd));
        sys::watch(hwnd, std::env::var_os("CHATQ_CLOAK").is_some());
        sys::dark_title(hwnd, self.palette.get().dark());
        *self.up.borrow_mut() = claim_lock(&super::up_path(&self.setup), UP_TRIES, UP_EVERY);
        sys::cloak_until_painted(hwnd);
        self.ui.window().on_winit_window_event(|_, ev| {
            match ev {
                // the phone is told its window has the focus (no event comes
                // to a window that is not given the front: its first visit
                // tells it)
                winit::event::WindowEvent::Focused(true) => {
                    Timer::single_shot(Duration::ZERO, || {
                        with_shell(|s| {
                            if s.phone.started() {
                                s.phone.dispatch(&**s, Msg::Focused);
                            }
                        });
                    });
                }
                // 7.1 of the phone's spec: the code's pixels are whole
                // modules at this scale, so they are made again when it
                // changes
                winit::event::WindowEvent::ScaleFactorChanged { .. } => {
                    Timer::single_shot(Duration::ZERO, || {
                        with_shell(|s| {
                            if s.phone.started() {
                                s.phone.show(&s.ui);
                            }
                        });
                    });
                }
                _ => {}
            }
            EventResult::Propagate
        });
        // the page the command line named is the first visit, General where it
        // named none
        match self.first {
            Some(p) if p.is_phone() => {
                self.visit_phone(p.tab().unwrap_or_else(|| self.phone.tab()), open::nofront())
            }
            Some(p) if !p.is_prefs() => {
                let page = PageId::of(self.state.borrow().page);
                self.visit_maint(page.word());
            }
            p => self.visit_prefs(p.unwrap_or(PageId::General)),
        }
        self.ui.show().expect("the window of Settings");
        sys::centre(hwnd);
        // the user's own open: in front, not behind the window they clicked from
        if !open::nofront() {
            sys::to_front(hwnd);
        }
        // the keys (Ctrl+S, Esc) work from the first moment: no box has the
        // focus, so the window's own takes it
        self.ui.invoke_focus_id("".into());
    }

    fn start(self: &Rc<Self>) {
        self.ui.window().on_close_requested(|| {
            let mut answer = CloseRequestResponse::HideWindow;
            with_shell(|s| answer = s.close_request());
            answer
        });
        self.ui.on_page_pick(|id| with_shell(|s| s.page_pick(&id)));
        self.ui
            .on_step(|to| with_shell(|s| s.walk(&s.items(), &to)));
        self.ui
            .on_tab_step(|to| with_shell(|s| s.walk(&s.tabs(), &to)));
        self.ui.on_key(|k| with_shell(|s| s.key(&k)));
        self.ui.on_close_asked(|| with_shell(|s| s.close()));
        self.ui.on_press(|id| with_shell(|s| s.press(&id)));
        self.ui.on_tick(|id, on| with_shell(|s| s.tick(&id, on)));
        self.ui.on_edited(|id, t| with_shell(|s| s.edited(&id, &t)));
        self.ui
            .on_accepted(|id, t| with_shell(|s| s.accepted(&id, &t)));
        // the keys are on a box now, not on what was pressed before
        self.ui
            .global::<FocusAsk>()
            .on_boxed(|| with_shell(|s| s.pressed.borrow_mut().clear()));

        let p = self.ui.global::<PhoneUi>();
        p.on_text_edited(|id, t| with_shell(|s| s.phone.edited(&**s, &id, &t)));
        p.on_flag(|id, on| with_shell(|s| s.phone.flag(&**s, &id, on)));
        p.on_list_tick(|list, i, on| with_shell(|s| s.phone.tick(&**s, &list, i, on)));
        p.on_press(|id| with_shell(|s| s.phone.press(&**s, &id)));
        p.on_key_box_enter(|| with_shell(|s| s.phone.enter_in_key_box(&**s)));

        let t = Timer::default();
        t.start(TimerMode::Repeated, Duration::from_millis(500), || {
            with_shell(|s| {
                s.look_for_ask();
                s.look_for_theme();
                s.look_for_prefs();
            });
        });
        self.timers.borrow_mut().push(t);
        self.start_drive();
        // the page the command line named is on view from the first frame
        if self.in_prefs.get().is_some() {
            self.read_shown();
        }
        self.show();

        let ui = self.ui.clone_strong();
        slint::spawn_local(async move {
            let w = ui.window().winit_window().await.expect("winit window");
            let hwnd = win32::hwnd_of(&w);
            with_shell(|s| s.made(hwnd));
        })
        .expect("the window's handle is asked for");
    }
}

/// The prefs page a window opened on `page` starts on: General where the
/// command line named no page, and in a panel-only build, which has no Skin.
fn first_prefs(page: Option<PageId>) -> Option<PageId> {
    let page = page.unwrap_or(PageId::General);
    page.is_prefs().then_some(listed(page))
}

/// `page`, or General for the Skin page a panel-only build has not.
fn listed(page: PageId) -> PageId {
    if crate::app::PANEL_ONLY && page == PageId::Skin {
        PageId::General
    } else {
        page
    }
}

/// The window's process after the root is found: the backend, the lock, the
/// window, the worker and the event loop. The exit code.
pub fn run(env: Env, root_by: &str, exe: PathBuf, args: Args) -> i32 {
    // the backend before the lock: a process that can make no window is not
    // taken for the first
    let selected = kit::backend(Opts {
        active: !open::nofront(),
        icon: true,
        fixed: false,
    });
    if let Err(e) = selected {
        super::say(&format!("error: no window could be made: {e}"));
        return 69;
    }

    let setup = env.setup_dir();
    // read before the lock, so an ask written the moment after is new
    let asks = Asks::new(&setup);
    let lock = match super::claim(&setup, &args) {
        Ok(Claim::Window(f)) => f,
        Ok(Claim::Asked) => {
            super::say("settings is already open");
            // the asking process holds the caller's grant, so its restore may
            // take the front (3.5); the window's own bring-forward on the ask
            // is the fallback
            use chatq_overlay_collect::sys::front::restore_titled;
            restore_titled(super::title());
            restore_titled(super::old_title());
            return 0;
        }
        Err(e) => {
            super::say(&format!("refused: no lock or ask: {e}"));
            return 1;
        }
    };

    let ui = match SettingsWindow::new() {
        Ok(u) => u,
        Err(e) => {
            super::say(&format!("error: no window could be made: {e}"));
            return 69;
        }
    };
    ui.set_window_title(super::title().into());
    let (work, scale) = sys::screen();
    ui.set_cap(sys::height_cap(&work, scale));
    let data = env.data();
    let palette = theme_of(&data);
    view::paint_with(&ui, palette);
    let phone = Phone::new(&ui, data.clone(), &env.root, back);

    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    let (home, run_exe) = (env.home.clone(), exe.clone());
    let state = State::new(&args, &setup, root_by, Some(exe.clone()), &date);

    let deliver: Deliver = Arc::new(|ev: Event| {
        let _ = slint::invoke_from_event_loop(move || with_shell(|s| s.event(ev)));
    });
    // the runner and the process table are made on the worker's own thread;
    // the registry, the services and UAC are the real ones only here
    let tools: Tools = Box::new(move || {
        (
            Box::new(System::from_process()) as Box<dyn Runner>,
            Box::new(SystemProcs) as Box<dyn Procs>,
            Machinery {
                machine: Box::new(SystemMachine { home }),
                writer: Box::new(SystemWriter),
                elevator: Box::new(SystemElevator),
                exe: run_exe,
                plugin: Box::new(crate::maint::hook::saver::Claude),
            },
        )
    });
    let shell = Rc::new(Shell {
        ui,
        state: RefCell::new(state),
        lines: Rc::new(VecModel::default()),
        shown: RefCell::new(Vec::new()),
        mains: Rc::new(VecModel::default()),
        shown_mains: RefCell::new(Vec::new()),
        pressed: RefCell::default(),
        worker: Worker::start(env, tools, deliver),
        asks: RefCell::new(asks),
        hwnd: Cell::new(None),
        timers: RefCell::new(Vec::new()),
        data,
        setup,
        palette: Cell::new(palette),
        up: RefCell::new(None),
        close_after: Cell::new(false),
        phone_closed: Cell::new(false),
        phone,
        in_phone: Cell::new(args.page.is_some_and(PageId::is_phone)),
        prefs: RefCell::new(Prefs::new(crate::app::PANEL_ONLY)),
        device: RefCell::new(Device::new(crate::app::PANEL_ONLY)),
        device_packs: RefCell::new(Vec::new()),
        device_ships: RefCell::default(),
        in_prefs: Cell::new(first_prefs(args.page)),
        stamp: Cell::new(None),
        exe,
        maint_started: Cell::new(false),
        first: args.page,
        sidebar: RefCell::new(Vec::new()),
        tabs: RefCell::new(Vec::new()),
        drive: drive::Driver::new(),
    });
    shell.ui.set_lines(ModelRc::from(shell.lines.clone()));
    shell.ui.set_mains(ModelRc::from(shell.mains.clone()));
    SHELL.with(|c| *c.borrow_mut() = Some(shell.clone()));
    shell.start();

    let ran = slint::run_event_loop();
    SHELL.with(|c| c.borrow_mut().take());
    let code = if ran.is_ok() { 0 } else { 1 };
    // before window.lock is let go: the next window reads what this writes
    shell.worker.finish();
    // window.up is let go first, then window.lock: a second window before
    // this is an ask, and after it a window
    drop(shell.up.borrow_mut().take());
    drop(shell);
    drop(lock);
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maint::work::Tag;
    use serde_json::json;
    use slint::Model;

    /// A shell off screen on `dir`'s tool root and the data folder `data`, its
    /// worker's jobs never done, `phone` set up by `seed`.
    fn shell_in(
        ui: SettingsWindow,
        dir: &Path,
        data: &Path,
        seed: impl FnOnce(&mut Phone),
    ) -> Shell {
        let env = Env::under(&dir.join("home"), dir);
        let setup = env.setup_dir();
        // no job is sent, so the worker's tools are never asked for more
        let tools: Tools = Box::new(|| {
            loop {
                std::thread::park();
            }
        });
        let mut phone = Phone::new(&ui, data.to_path_buf(), dir, |_| {});
        seed(&mut phone);
        Shell {
            state: RefCell::new(State::new(
                &Args::default(),
                &setup,
                "x",
                None,
                "2026-12-22",
            )),
            lines: Rc::new(VecModel::default()),
            shown: RefCell::new(Vec::new()),
            mains: Rc::new(VecModel::default()),
            shown_mains: RefCell::new(Vec::new()),
            pressed: RefCell::default(),
            worker: Worker::start(env, tools, Arc::new(|_| {})),
            asks: RefCell::new(Asks::new(&setup)),
            hwnd: Cell::new(None),
            timers: RefCell::new(Vec::new()),
            data: data.to_path_buf(),
            setup,
            palette: Cell::new(Palette::of(true)),
            up: RefCell::new(None),
            close_after: Cell::new(false),
            phone_closed: Cell::new(false),
            phone,
            in_phone: Cell::new(false),
            prefs: RefCell::new(Prefs::new(false)),
            device: RefCell::new(Device::new(false)),
            device_packs: RefCell::new(Vec::new()),
            device_ships: RefCell::default(),
            in_prefs: Cell::new(None),
            stamp: Cell::new(None),
            exe: PathBuf::new(),
            maint_started: Cell::new(false),
            first: None,
            sidebar: RefCell::new(Vec::new()),
            tabs: RefCell::new(Vec::new()),
            drive: drive::Driver::new(),
            ui,
        }
    }

    /// No theme, a null one or a config.json that cannot be read is VS
    /// Code's, and a word not known is dark. The pages are read again when
    /// VS Code's file comes.
    #[test]
    fn a_config_with_no_theme_follows_vs_code() {
        let data = crate::maint::scratch("settings-shell", "theme-default").join("data");
        std::fs::create_dir_all(&data).unwrap();
        let before = stamp(&data);
        let sent = r#"{"kind": "vscode-light"}"#;
        std::fs::write(data.join("vscode-theme.json"), sent).unwrap();
        assert!(before != stamp(&data));
        let (light, dark) = (Palette::of(false), Palette::of(true));
        assert!(std::ptr::eq(theme_of(&data), light), "no config.json");
        for (config, want) in [
            ("{", light),
            ("{}", light),
            (r#"{"overlay": {"theme": null}}"#, light),
            (r#"{"overlay": {"theme": "VSCode"}}"#, light),
            (r#"{"overlay": {"theme": "blue"}}"#, dark),
            (r#"{"overlay": {"theme": "Dark"}}"#, dark),
        ] {
            std::fs::write(data.join("config.json"), config).unwrap();
            assert!(std::ptr::eq(theme_of(&data), want), "{config}");
        }
    }

    /// A window opened on no page starts on General. Ctrl+S there saves the
    /// phone's unsaved change; with no overlay a pick writes config.json and
    /// repaints for the theme; the pages go from General to Maintenance and
    /// back.
    #[test]
    fn general_saves_a_dirty_phone_on_ctrl_s_and_writes_with_no_overlay() {
        use crate::phone::model::{Op, update};
        assert_eq!(first_prefs(None), Some(PageId::General));
        assert_eq!(first_prefs(Some(PageId::Export)), None);
        let (ui, _win) = crate::scene::golden::component(|| SettingsWindow::new().unwrap());
        let dir = crate::maint::scratch("settings-shell", "general");
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let shell = shell_in(ui, &dir, &data, |phone| {
            let mut form = crate::phone::testkit::read_state();
            update(&mut form, Msg::AtPc(None), chrono::Utc::now());
            phone.seed(form, &dir);
        });
        shell.page_pick("general");
        assert_eq!(shell.shown_page(), PageId::General);
        assert!(shell.lines.row_count() > 6);
        assert!(shell.phone.state().job.is_none());
        shell.key("ctrl-s");
        assert_eq!(
            shell.phone.state().job.as_ref().map(|j| j.op),
            Some(Op::Save)
        );
        assert_eq!(shell.shown_page(), PageId::General);

        shell.press("theme:light");
        let config = std::fs::read_to_string(data.join("config.json")).unwrap();
        assert!(config.contains("light"), "{config}");
        assert!(!shell.palette.get().dark());
        assert!(!data.join("overlay-cmd").exists());

        shell.page_pick("export");
        assert_eq!(shell.shown_page(), PageId::Export);
        assert!(shell.in_prefs.get().is_none());
        shell.page_pick("general");
        assert_eq!(shell.shown_page(), PageId::General);
    }

    /// The phone's status line is on its own pages: a Save turned down or
    /// failed from General brings the phone's tab forward.
    #[test]
    fn a_save_turned_down_or_failed_from_general_shows_the_phones_tab() {
        use crate::phone::model::{Answer, Op};
        let (shell, _) = shown("save-failed", true);
        shell.page_pick("general");
        shell.key("ctrl-s");
        assert_eq!(shell.shown_page(), PageId::General);
        // the first Save is still out
        shell.key("ctrl-s");
        assert!(shell.shown_page().is_phone());
        assert!(shell.phone.state().status.text.starts_with("wait - "));

        shell.page_pick("general");
        let busy = Answer::failed("config-busy", "config.json is busy");
        shell.phone.answered(&shell, Op::Save, 0, busy);
        assert!(shell.shown_page().is_phone());
        assert!(shell.phone.state().job.is_none());
        let said = shell.phone.state().status.text.clone();
        assert!(said.starts_with("config.json is busy"), "{said}");
    }

    /// A close the phone will not take while its Save is out, with nothing
    /// left to lose, shows the phone's tab: it says why the window stays.
    #[test]
    fn a_close_during_a_save_shows_the_phones_tab() {
        let (ui, _win) = crate::scene::golden::component(|| SettingsWindow::new().unwrap());
        let dir = crate::maint::scratch("settings-shell", "close-saving");
        let shell = shell_in(ui, &dir, &dir, |phone| {
            let mut form = crate::phone::testkit::read_state();
            // replies on already: the pairing's Save has nothing to lose
            form.form.reply = true;
            form.was.reply_on = true;
            phone.seed(form, &dir);
        });
        shell.ui.show().unwrap();
        shell.page_pick("general");
        shell.phone.dispatch(&shell, Msg::Click(Button::Pair));
        assert!(shell.phone.state().job.is_some());
        assert_eq!(shell.shown_page(), PageId::General);
        shell.close();
        assert!(shell.ui.window().is_visible());
        assert!(shell.shown_page().is_phone());
        assert!(!shell.phone.bar());
        assert_eq!(shell.phone.state().status.text, "wait - saving");
    }

    /// A second start's ask takes back a close that a write holds: the window
    /// is still there when the write ends.
    #[test]
    fn an_ask_takes_back_a_held_close() {
        let (shell, _) = shown("ask-held", false);
        std::fs::create_dir_all(&shell.setup).unwrap();
        shell.page_pick("general");
        shell.maint_started.set(true);
        shell.state.borrow_mut().writing = true;
        shell.close();
        assert_eq!(shell.state.borrow().status, super::super::WRITING);
        let ask = Ask {
            page: None,
            source: None,
            at: "1".to_string(),
        };
        super::super::write_ask(&shell.setup, &ask).unwrap();
        shell.look_for_ask();
        assert_eq!(shell.state.borrow().status, "");
        shell.event(Event {
            tag: Tag::ExportRun,
            line: json!({"outcome": "exported"}),
        });
        assert!(shell.ui.window().is_visible());
    }

    /// A dropdown picked from the keyboard keeps the keys through the pick, a
    /// config read again and the overlay coming up, which takes the note off
    /// the top of the page: Esc is heard after each. With the overlay up the
    /// pick is a line in overlay-cmd and config.json is left as it is.
    #[test]
    fn a_dropdown_keeps_the_keys_and_with_the_overlay_up_a_pick_is_a_line() {
        use slint::platform::{Key, WindowEvent};
        let (ui, win) = crate::scene::golden::component(|| SettingsWindow::new().unwrap());
        let dir = crate::maint::scratch("settings-shell", "drop-keys");
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let shell = shell_in(ui, &dir, &data, |_| {});
        shell.ui.set_lines(ModelRc::from(shell.lines.clone()));
        let said: Rc<RefCell<Vec<String>>> = Rc::default();
        let s = said.clone();
        shell
            .ui
            .on_press(move |id| s.borrow_mut().push(id.to_string()));
        let s = said.clone();
        shell
            .ui
            .on_key(move |k| s.borrow_mut().push(format!("key {k}")));
        shell.page_pick("general");
        let _ = crate::scene::golden::render(&shell.ui, &win, 760, 560);
        shell.ui.show().unwrap();
        shell.ui.invoke_focus_id("".into());
        let key = |text: slint::SharedString| {
            let w = shell.ui.window();
            w.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            w.dispatch_event(WindowEvent::KeyReleased { text });
        };
        // Space opens the list at its first row, Light is one down
        let pick_light = || {
            key(" ".into());
            key(Key::DownArrow.into());
            key(" ".into());
        };
        // the theme's box with the keys says Light's id, and Esc is heard
        let on_light = || {
            said.borrow_mut().clear();
            pick_light();
            key(Key::Escape.into());
            assert_eq!(said.borrow().as_slice(), ["theme:light", "key esc"]);
        };
        let reached = (0..8).any(|_| {
            key(Key::Tab.into());
            pick_light();
            said.borrow().last().is_some_and(|id| id == "theme:light")
        });
        assert!(reached, "{:?}", said.borrow());

        shell.press("theme:light");
        on_light();

        // changed elsewhere, and read by the poll
        let config = r#"{"overlay": {"theme": "light", "recent": 10, "maxRows": 9}}"#;
        std::fs::write(data.join("config.json"), config).unwrap();
        shell.look_for_prefs();
        on_light();

        // an overlay of this version comes up
        let rows = shell.lines.row_count();
        let _held = chatq_core::fsx::try_lock(&data.join("overlay.lock")).unwrap();
        let version = format!(r#"{{"version":"{}"}}"#, env!("CARGO_PKG_VERSION"));
        std::fs::write(data.join("overlay.json"), version).unwrap();
        shell.look_for_prefs();
        assert_eq!(shell.lines.row_count(), rows - 2);
        on_light();

        shell.press("theme:dark");
        shell.press("cut:off");
        let cmd = std::fs::read_to_string(data.join("overlay-cmd")).unwrap();
        let verbs: Vec<&str> = cmd
            .lines()
            .filter_map(|l| Some(l.split_once(' ')?.1))
            .collect();
        assert_eq!(verbs, ["config theme dark", "auto-off"]);
        assert_eq!(
            std::fs::read_to_string(data.join("config.json")).unwrap(),
            config
        );
    }

    /// A shell off screen on a scratch folder, drawn and on show, its window
    /// with the keys: presses and ticks are carried to it, and all that is
    /// said is kept.
    fn driven(name: &str) -> (Rc<Shell>, Rc<RefCell<Vec<String>>>) {
        let (ui, win) = crate::scene::golden::component(|| SettingsWindow::new().unwrap());
        let dir = crate::maint::scratch("settings-shell", name);
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let shell = Rc::new(shell_in(ui, &dir, &data, |_| {}));
        shell.ui.set_lines(ModelRc::from(shell.lines.clone()));
        shell.ui.set_mains(ModelRc::from(shell.mains.clone()));
        let said: Rc<RefCell<Vec<String>>> = Rc::default();
        let (s, weak) = (said.clone(), Rc::downgrade(&shell));
        shell.ui.on_press(move |id| {
            s.borrow_mut().push(id.to_string());
            // Choose .zip... and Choose folder... would open a real dialog
            if let Some(shell) = weak.upgrade().filter(|_| !id.starts_with("choose-")) {
                shell.press(&id);
            }
        });
        let s = said.clone();
        shell
            .ui
            .on_tick(move |id, on| s.borrow_mut().push(format!("tick {id} {on}")));
        let s = said.clone();
        shell
            .ui
            .on_key(move |k| s.borrow_mut().push(format!("key {k}")));
        let _ = crate::scene::golden::render(&shell.ui, &win, 760, 560);
        shell.ui.show().unwrap();
        shell.ui.invoke_focus_id("".into());
        (shell, said)
    }

    fn key(shell: &Shell, text: impl Into<slint::SharedString>) {
        use slint::platform::WindowEvent;
        let text = text.into();
        let w = shell.ui.window();
        w.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        w.dispatch_event(WindowEvent::KeyReleased { text });
    }

    fn answer(shell: &Shell, tag: Tag, line: Value) {
        shell.event(Event { tag, line });
    }

    /// Rows that arrive above and below a Maintenance page's open checklist
    /// leave it open with the keys, and a tick of it goes on where it was.
    #[test]
    fn an_open_list_on_a_maintenance_page_lives_through_rows_that_arrive() {
        use slint::platform::Key;
        let (shell, said) = driven("list-rows");
        shell.page_pick("export");
        let last = || said.borrow().last().cloned().unwrap_or_default();
        // Space opens the list at its first item, Space again ticks it
        let reached = (0..12).any(|_| {
            key(&shell, Key::Tab);
            key(&shell, " ");
            key(&shell, " ");
            last().starts_with("tick priv:")
        });
        assert!(reached, "{:?}", said.borrow());
        let first = last();
        let at = |id: &str| shell.lines.iter().position(|l| l.id == id).unwrap();
        let (before, rows) = (at("privacy"), shell.lines.row_count());
        let choices = shell.lines.row_data(before).unwrap().choices;
        // the tool list does not come, which is said above it
        answer(
            &shell,
            Tag::Tools,
            json!({"outcome": "refused", "error": "no winget"}),
        );
        // and the plan, below it
        let plan = json!({"outcome": "plan", "groups": [{"id": "claude", "files": 1, "bytes": 2}],
                          "files": 1, "bytes": 2});
        answer(&shell, Tag::ExportPlan, plan);
        slint::platform::update_timers_and_animations();
        assert_eq!(at("privacy"), before + 1);
        assert!(shell.lines.row_count() > rows + 1);
        assert!(shell.lines.row_data(before + 1).unwrap().choices == choices);
        said.borrow_mut().clear();
        key(&shell, " ");
        assert_eq!(said.borrow().as_slice(), [first]);
        key(&shell, Key::DownArrow);
        key(&shell, " ");
        assert!(last().starts_with("tick priv:"), "{:?}", said.borrow());
        // the first Esc is the list's, the next the window's
        said.borrow_mut().clear();
        key(&shell, Key::Escape);
        key(&shell, Key::Escape);
        assert_eq!(said.borrow().as_slice(), ["key esc"]);
    }

    /// Setup view's Show keeps the keys through the section it picks and the
    /// view that then comes: Esc is heard, and the list opens again.
    #[test]
    fn a_pick_of_show_leaves_esc_heard() {
        use slint::platform::Key;
        let (shell, said) = driven("show-keys");
        shell.page_pick("setup");
        let last = || said.borrow().last().cloned().unwrap_or_default();
        // one down in the list and picked
        let pick = || {
            key(&shell, " ");
            key(&shell, Key::DownArrow);
            key(&shell, " ");
        };
        let reached = (0..12).any(|_| {
            key(&shell, Key::Tab);
            pick();
            last() == "su-sec:skills"
        });
        assert!(reached, "{:?}", said.borrow());
        let view = json!({"outcome": "view", "section": "skills", "header": [], "notes": [],
                          "rows": [{"name": "s", "scope": "user", "state": "in effect"}]});
        answer(&shell, Tag::SetupView, view);
        slint::platform::update_timers_and_animations();
        said.borrow_mut().clear();
        key(&shell, Key::Escape);
        assert_eq!(said.borrow().as_slice(), ["key esc"]);
        // the list opens at its first row again: the box still has the keys
        said.borrow_mut().clear();
        pick();
        assert_eq!(said.borrow().as_slice(), ["su-sec:skills"]);
    }

    /// A Cancel goes with the plan it cancels, and with the keys it had: the
    /// window takes them, so Esc is heard.
    #[test]
    fn a_cancel_that_goes_leaves_the_keys_with_the_window() {
        use slint::platform::Key;
        let (shell, said) = driven("cancel-keys");
        shell.page_pick("check");
        let item = json!({"id": "location", "text": "Location", "state": "differs",
                          "now": "on", "wanted": "off", "apply": true});
        answer(
            &shell,
            Tag::CheckRun,
            json!({"outcome": "checked", "items": [item]}),
        );
        let last = || said.borrow().last().cloned().unwrap_or_default();
        // the table's ticks are on the way to the footer: Space ticks one,
        // which only says so here
        let pressed = |id: &str| {
            (0..40).any(|_| {
                key(&shell, Key::Tab);
                key(&shell, " ");
                last() == id
            })
        };
        assert!(shell.lines.iter().all(|l| l.id != "chk-apply"));
        assert!(pressed("chk-apply"), "{:?}", said.borrow());
        let rows = json!([{"id": "location", "text": "Location", "action": "write",
                           "now": "on", "wanted": "off"}]);
        let plan = json!({"outcome": "plan", "planId": "p1", "writes": 1, "rows": rows});
        answer(&shell, Tag::ApplyPlan, plan);
        slint::platform::update_timers_and_animations();
        assert!(pressed("chk-cancel"), "{:?}", said.borrow());
        let mains: Vec<_> = shell.mains.iter().map(|l| l.id.to_string()).collect();
        assert_eq!(mains, ["chk-apply"]);
        said.borrow_mut().clear();
        key(&shell, Key::Escape);
        assert_eq!(said.borrow().as_slice(), ["key esc"]);
    }

    /// Desk device: what is typed in its boxes stays through the poll and goes
    /// from the window, the password masked, once the device has it.
    #[test]
    fn desk_devices_boxes_keep_what_is_typed_and_empty_when_paired() {
        use slint::platform::{Key, WindowEvent};
        let (ui, win) = crate::scene::golden::component(|| SettingsWindow::new().unwrap());
        let dir = crate::maint::scratch("settings-shell", "device");
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let shell = Rc::new(shell_in(ui, &dir, &data, |_| {}));
        shell.ui.set_lines(ModelRc::from(shell.lines.clone()));
        let weak = Rc::downgrade(&shell);
        shell.ui.on_edited(move |id, t| {
            if let Some(s) = weak.upgrade() {
                s.edited(&id, &t);
            }
        });
        shell.page_pick("device");
        assert_eq!(shell.shown_page(), PageId::Device);
        let _ = crate::scene::golden::render(&shell.ui, &win, 760, 560);
        shell.ui.show().unwrap();
        shell.ui.invoke_focus_id("".into());
        let key = |text: slint::SharedString| {
            let w = shell.ui.window();
            w.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            w.dispatch_event(WindowEvent::KeyReleased { text });
        };
        let value = |id: &str| {
            let l = shell.lines.iter().find(|l| l.id == id).unwrap();
            l.value.to_string()
        };
        // the first box the Tab order reaches after the sidebar is the code's
        for _ in 0..4 {
            key(Key::Tab.into());
            key("1".into());
            if value("dev-code") == "1" {
                break;
            }
        }
        for c in "23456".chars() {
            key(c.to_string().into());
            shell.look_for_prefs();
        }
        assert_eq!(value("dev-code"), "123456");
        key(Key::Tab.into());
        key("n".into());
        key(Key::Tab.into());
        for c in "secret".chars() {
            key(c.to_string().into());
        }
        assert_eq!(
            (value("dev-ssid"), value("dev-pass")),
            ("n".into(), "secret".into())
        );
        assert!(shell.lines.iter().any(|l| {
            l.id == "dev-pass"
                && slint::Model::iter(&l.acts).any(|a| a.id == "dev-pair" && a.enabled)
        }));

        // paired: the boxes are empty, on the window too, so a key typed next
        // is all there is
        let yes = json!({"ok": true, "say": "Paired with chatq-abcde."}).to_string();
        shell.device_done("pair", Ok(yes));
        assert_eq!(
            (value("dev-code"), value("dev-pass")),
            (String::new(), String::new())
        );
        slint::platform::update_timers_and_animations();
        key("z".into());
        assert_eq!(value("dev-pass"), "z");
        assert_eq!(shell.ui.get_status(), "Paired with chatq-abcde.");
        // the drive never reads the password back
        let row = shell.window_text("dev-pass").unwrap();
        assert!(row.ends_with("(set)"), "{row}");
        shell.page_pick("general");
        assert_eq!(shell.shown_page(), PageId::General);
    }

    /// Desk device with Pair pressed by the keys, then the device paired.
    /// `meanwhile` is what the user does before it is.
    fn paired(name: &str, meanwhile: impl Fn(&dyn Fn(slint::SharedString))) -> Vec<String> {
        use slint::platform::{Key, WindowEvent};
        let (ui, win) = crate::scene::golden::component(|| SettingsWindow::new().unwrap());
        let dir = crate::maint::scratch("settings-shell", name);
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let shell = Rc::new(shell_in(ui, &dir, &data, |_| {}));
        shell.ui.set_lines(ModelRc::from(shell.lines.clone()));
        let said: Rc<RefCell<Vec<String>>> = Rc::default();
        let (s, weak) = (said.clone(), Rc::downgrade(&shell));
        // Pair itself would start a child: the press is only kept
        shell.ui.on_press(move |id| {
            s.borrow_mut().push(id.to_string());
            if let Some(s) = weak.upgrade() {
                *s.pressed.borrow_mut() = id.to_string();
            }
        });
        let (s, weak) = (said.clone(), Rc::downgrade(&shell));
        shell.ui.on_edited(move |id, t| {
            s.borrow_mut().push(format!("typed {id}"));
            if let Some(s) = weak.upgrade() {
                s.edited(&id, &t);
            }
        });
        let weak = Rc::downgrade(&shell);
        shell.ui.global::<FocusAsk>().on_boxed(move || {
            if let Some(s) = weak.upgrade() {
                s.pressed.borrow_mut().clear();
            }
        });
        let s = said.clone();
        shell
            .ui
            .on_key(move |k| s.borrow_mut().push(format!("key {k}")));
        shell.page_pick("device");
        let _ = crate::scene::golden::render(&shell.ui, &win, 760, 560);
        shell.ui.show().unwrap();
        shell.ui.invoke_focus_id("".into());
        let key = |text: slint::SharedString| {
            let w = shell.ui.window();
            w.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            w.dispatch_event(WindowEvent::KeyReleased { text });
            slint::platform::update_timers_and_animations();
        };
        // the first box the Tab order reaches after the sidebar is the code's
        let code = (0..4).any(|_| {
            key(Key::Tab.into());
            key("1".into());
            said.borrow().last().is_some_and(|l| l == "typed dev-code")
        });
        assert!(code, "{:?}", said.borrow());
        for c in ["2", "3", "4", "5", "6"] {
            key(c.into());
        }
        for next in ["n", "p", " "] {
            key(Key::Tab.into());
            key(next.into());
        }
        assert_eq!(said.borrow().last().unwrap(), "dev-pair");
        meanwhile(&key);
        let key_of = json!({"device": {"id": "abcdefghij", "name": "chatq-abcde", "key": {}}});
        std::fs::write(data.join("config.json"), key_of.to_string()).unwrap();
        let yes = json!({"ok": true, "say": "Paired with chatq-abcde."}).to_string();
        shell.device_done("pair", Ok(yes));
        slint::platform::update_timers_and_animations();
        // Pair is another row's now
        assert!(shell.lines.iter().any(|l| {
            l.id != "dev-pass" && slint::Model::iter(&l.acts).any(|a| a.id == "dev-pair")
        }));
        said.borrow_mut().clear();
        key("z".into());
        key(Key::Escape.into());
        said.take()
    }

    /// Pair goes to another row once the device is paired, and the icon that
    /// was pressed goes with the keys it had: the window takes them, so Esc
    /// is heard. A box the user went to since keeps them.
    #[test]
    fn desk_devices_pair_leaves_the_keys_with_the_window() {
        use slint::platform::Key;
        assert_eq!(paired("device-pair-keys", |_| {}), ["key esc"]);
        let back = paired("device-pair-box", |key| key(Key::Backtab.into()));
        assert_eq!(back, ["typed dev-pass", "key esc"]);
    }

    /// Keep it goes when it is pressed, with the keys it had: the window
    /// takes them, so Esc is heard.
    #[test]
    fn desk_devices_forget_leaves_the_keys_with_the_window() {
        use slint::platform::{Key, WindowEvent};
        let (ui, win) = crate::scene::golden::component(|| SettingsWindow::new().unwrap());
        let dir = crate::maint::scratch("settings-shell", "device-forget");
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let cfg = json!({"device": {"id": "abcdefghij", "name": "chatq-abcde", "key": {}}});
        std::fs::write(data.join("config.json"), cfg.to_string()).unwrap();
        let shell = Rc::new(shell_in(ui, &dir, &data, |_| {}));
        shell.ui.set_lines(ModelRc::from(shell.lines.clone()));
        let said: Rc<RefCell<Vec<String>>> = Rc::default();
        let (s, weak) = (said.clone(), Rc::downgrade(&shell));
        shell.ui.on_press(move |id| {
            s.borrow_mut().push(id.to_string());
            let taken = id == "dev-forget" || id == "dev-forget-no";
            if let Some(s) = weak.upgrade().filter(|_| taken) {
                s.press(&id);
            }
        });
        let s = said.clone();
        shell
            .ui
            .on_key(move |k| s.borrow_mut().push(format!("key {k}")));
        shell.page_pick("device");
        let _ = crate::scene::golden::render(&shell.ui, &win, 760, 560);
        shell.ui.show().unwrap();
        shell.ui.invoke_focus_id("".into());
        let key = |text: slint::SharedString| {
            let w = shell.ui.window();
            w.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            w.dispatch_event(WindowEvent::KeyReleased { text });
        };
        // the bin by the device's name is the page's first control
        let pressed = |turn: Key, id: &str| {
            (0..4).any(|_| {
                key(turn.into());
                key(" ".into());
                said.borrow().last().is_some_and(|last| last == id)
            })
        };
        assert!(pressed(Key::Tab, "dev-forget"), "{:?}", said.borrow());
        let at = |id: &str| shell.lines.iter().position(|l| l.id == id);
        assert!(at("dev-forget-yes") < at("dev-skin"));
        // the bin keeps the keys through the rows that came under it: Forget
        // is next from it, then Keep it
        assert!(pressed(Key::Tab, "dev-forget-no"), "{:?}", said.borrow());
        assert!(shell.lines.iter().all(|l| l.id != "dev-forget-yes"));
        key(Key::Escape.into());
        assert_eq!(said.borrow().last().unwrap(), "key esc");
    }

    /// A removed pack's bin goes with the keys it had, and an offered pack's
    /// becomes its download: the window takes the keys, so Esc is heard and
    /// Space presses nothing. A pack that comes from elsewhere has the faces
    /// made again.
    #[test]
    #[cfg_attr(
        feature = "panel-only",
        ignore = "the views' own: a panel-only build has no skins"
    )]
    fn a_pack_removed_leaves_the_keys_with_the_window() {
        use slint::platform::{Key, WindowEvent};
        let (ui, win) = crate::scene::golden::component(|| SettingsWindow::new().unwrap());
        let dir = crate::maint::scratch("settings-shell", "pack-removed");
        let data = dir.join("data");
        for id in ["ferris", "zed"] {
            std::fs::create_dir_all(data.join("skins").join(id)).unwrap();
        }
        let shell = shell_in(ui, &dir, &data, |_| {});
        shell.ui.set_lines(ModelRc::from(shell.lines.clone()));
        let said: Rc<RefCell<Vec<String>>> = Rc::default();
        let s = said.clone();
        shell
            .ui
            .on_press(move |id| s.borrow_mut().push(id.to_string()));
        let s = said.clone();
        shell
            .ui
            .on_key(move |k| s.borrow_mut().push(format!("key {k}")));
        shell.page_pick("skin");
        let _ = crate::scene::golden::render(&shell.ui, &win, 760, 560);
        shell.ui.show().unwrap();
        let key = |text: slint::SharedString| {
            let w = shell.ui.window();
            w.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            w.dispatch_event(WindowEvent::KeyReleased { text });
        };
        for id in ["zed", "ferris"] {
            shell.ui.invoke_focus_id("".into());
            let bin = format!("remove:{id}");
            let reached = (0..30).any(|_| {
                key(Key::Tab.into());
                key(" ".into());
                said.borrow().last() == Some(&bin)
            });
            assert!(reached, "{id}: {:?}", said.borrow());
            std::fs::remove_dir(data.join("skins").join(id)).unwrap();
            let out = json!({"ok": true, "op": "remove", "outcome": "removed", "id": id,
                "name": id, "kept": format!(".replaced/{id}-x")});
            shell.pack_done(&Op::Remove(id.into()), Ok((Some(0), out.to_string())));
            slint::platform::update_timers_and_animations();
            said.borrow_mut().clear();
            key(" ".into());
            key(Key::Escape.into());
            assert_eq!(said.borrow().as_slice(), ["key esc"], "{id}");
        }

        let none = Arc::new(crate::trayicon::Art::default());
        let mut p = shell.prefs.borrow_mut();
        p.faces.insert("default".into(), none);
        drop(p);
        std::fs::create_dir(data.join("skins/new")).unwrap();
        shell.look_for_prefs();
        assert!(shell.prefs.borrow().faces["default"].w > 0);
    }

    /// The bar's Discard or Save and close can reach `closed` with a write
    /// running (the bar stays up while Import is picked): the window stays
    /// until the write's outcome, and the phone is not asked again.
    #[test]
    fn the_phones_close_waits_for_a_running_write() {
        let (ui, _win) = crate::scene::golden::component(|| SettingsWindow::new().unwrap());
        let dir = crate::maint::scratch("settings-shell", "phone-closed");
        let shell = shell_in(ui, &dir, &dir, |_| {});
        shell.in_phone.set(true);
        shell.maint_started.set(true);
        shell.in_prefs.set(None);
        let export = |line: Value| Event {
            tag: Tag::ExportRun,
            line,
        };
        shell.ui.show().unwrap();
        shell.state.borrow_mut().writing = true;

        shell.closed();
        assert!(shell.ui.window().is_visible());
        assert!(!shell.in_phone.get());
        assert_eq!(shell.state.borrow().status, super::super::WRITING);
        // the phone's pages are gone with its close
        shell.page_pick("phone:alerts");
        assert!(!shell.in_phone.get());
        // a line on the way is not the end of the write
        shell.event(export(json!({"progress": "zip"})));
        assert!(shell.ui.window().is_visible());
        shell.event(export(json!({"outcome": "exported"})));
        assert!(!shell.ui.window().is_visible());

        // with no write running it goes at once
        shell.ui.show().unwrap();
        shell.closed();
        assert!(!shell.ui.window().is_visible());
    }

    /// A phone read and, with `dirty`, changed on its Alerts tab.
    fn read_phone(dir: &Path, dirty: bool) -> impl FnOnce(&mut Phone) {
        use crate::phone::model::update;
        move |phone| {
            let mut form = crate::phone::testkit::read_state();
            if dirty {
                let on = Msg::AtPc(None);
                update(&mut form, on, chrono::Utc::now());
            }
            phone.seed(form, dir);
        }
    }

    /// A shell off screen on a scratch folder of its own, shown.
    fn shown(name: &str, dirty: bool) -> (Shell, PathBuf) {
        let (ui, _win) = crate::scene::golden::component(|| SettingsWindow::new().unwrap());
        let dir = crate::maint::scratch("settings-shell", name);
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let shell = shell_in(ui, &dir, &data, read_phone(&dir, dirty));
        shell.ui.show().unwrap();
        (shell, data)
    }

    /// A close refused by a write says so and is made when the write ends;
    /// the write is looked at before an unsaved phone, whose bar then does
    /// not show until it has ended.
    #[test]
    fn a_refused_close_is_made_when_the_write_ends_and_comes_before_the_phones() {
        let (shell, _) = shown("write-first", true);
        shell.page_pick("general");
        shell.maint_started.set(true);
        shell.state.borrow_mut().writing = true;
        shell.close();
        assert!(shell.ui.window().is_visible());
        assert!(shell.in_prefs.get().is_none() && !shell.in_phone.get());
        assert_eq!(shell.state.borrow().status, super::super::WRITING);
        assert!(!shell.phone.bar());
        shell.event(Event {
            tag: Tag::ExportRun,
            line: json!({"outcome": "exported"}),
        });
        // the rule is run again, and now the phone has something to ask
        assert!(shell.ui.window().is_visible());
        assert_eq!(shell.shown_page(), PageId::PhoneAlerts);
        assert!(shell.phone.bar());
    }

    /// A close from General with a phone change not saved brings its tab
    /// forward with the bar; a phone with nothing unsaved lets the window go.
    #[test]
    fn a_close_shows_the_unsaved_tab_and_a_clean_phone_lets_the_window_go() {
        let (shell, _) = shown("dirty-close", true);
        shell.page_pick("general");
        shell.close();
        assert!(shell.ui.window().is_visible());
        assert_eq!(shell.shown_page(), PageId::PhoneAlerts);
        assert!(shell.phone.bar());

        let (shell, _) = shown("clean-close", false);
        shell.page_pick("general");
        shell.close();
        assert!(!shell.ui.window().is_visible());
    }

    /// The word `import` holds the window at the Import part, by a pick or a
    /// second start's ask; `export`, another page and anything done on the
    /// page let it go.
    #[test]
    fn the_word_import_lands_on_the_import_part_and_export_at_the_top() {
        let (shell, _) = shown("land", false);
        std::fs::create_dir_all(&shell.setup).unwrap();
        shell.maint_started.set(true);
        let held = || shell.ui.get_held().to_string();
        let lit = || -> Vec<String> {
            let tabs = shell.tabs();
            tabs.iter().filter(|i| i.on).map(|i| i.id.clone()).collect()
        };
        let ask = |page: PageId, at: &str| {
            let ask = Ask {
                page: Some(page),
                source: None,
                at: at.to_string(),
            };
            super::super::write_ask(&shell.setup, &ask).unwrap();
            shell.look_for_ask();
        };
        shell.page_pick("import");
        assert_eq!(held(), IMPORT_PART);
        assert_eq!(shell.shown_page(), PageId::Import);
        assert_eq!(lit(), ["export"], "one tab for the page");
        shell.press("undo-cancel");
        assert_eq!(held(), "", "a press");
        ask(PageId::Import, "1");
        assert_eq!(held(), IMPORT_PART);
        shell.edited("notes", "x");
        assert_eq!(held(), "", "typing");
        ask(PageId::Import, "2");
        ask(PageId::Export, "3");
        assert_eq!(held(), "");
        for other in ["export", "general", "maintenance", "setup:hooks", "phone"] {
            shell.page_pick("import");
            assert_eq!(held(), IMPORT_PART);
            shell.page_pick(other);
            assert_eq!(held(), "", "{other}");
        }
        // the keys walk onto the page at its top
        shell.page_pick("check");
        shell.key("prev");
        assert_eq!(
            (shell.shown_page(), held()),
            (PageId::Export, String::new())
        );
    }

    /// A tab clicked says its page's word; the arrows walk the tabs from the
    /// one that is on, and Ctrl+Tab every page, whatever tab it is behind.
    #[test]
    fn the_tabs_and_ctrl_tab_walk_the_pages() {
        let (shell, _) = shown("tabs", false);
        let tabs = || -> Vec<String> { shell.tabs().iter().map(|t| t.id.clone()).collect() };
        shell.page_pick("general");
        assert!(tabs().is_empty());
        shell.page_pick("phone");
        assert_eq!(
            tabs(),
            ["phone:connections", "phone:replies", "phone:alerts"]
        );
        assert_eq!(shell.ui.get_heading(), "Phone alerts");
        shell.walk(&shell.tabs(), "up");
        assert_eq!(shell.shown_page(), PageId::PhoneAlerts, "wraps");
        shell.key("next");
        assert_eq!(shell.shown_page(), PageId::Export);
        assert_eq!(shell.ui.get_heading(), "Maintenance");
        shell.walk(&shell.tabs(), "end");
        assert_eq!(shell.shown_page(), PageId::Setup);
        shell.key("next");
        assert_eq!(shell.shown_page(), PageId::General);
        shell.key("prev");
        assert_eq!(shell.shown_page(), PageId::Setup);
        // Maintenance is the tab it was left on, Import being Export's
        shell.page_pick("skin");
        shell.page_pick("maintenance");
        assert_eq!(shell.shown_page(), PageId::Setup);
        shell.page_pick("import");
        shell.page_pick("general");
        shell.page_pick("maintenance");
        assert_eq!(shell.shown_page(), PageId::Export);
    }

    /// The footer has the page's main buttons, and none on a page without one
    /// or on the phone's, which has its own Save there.
    #[test]
    fn the_footer_has_the_pages_main_buttons() {
        let (shell, _) = shown("mains", false);
        let mains = |page: &str| -> Vec<String> {
            shell.page_pick(page);
            assert!(shell.lines.iter().all(|l| {
                !["export-save", "chk-apply", "hist-backup"].contains(&l.id.as_str())
            }));
            shell.mains.iter().map(|l| l.id.to_string()).collect()
        };
        assert_eq!(mains("export"), ["export-save"]);
        assert_eq!(mains("check"), ["chk-apply"]);
        assert_eq!(mains("history"), ["hist-backup"]);
        for page in ["setup", "general", "device", "phone:alerts"] {
            assert!(mains(page).is_empty(), "{page}");
        }
    }

    /// A plan asked for from the footer is brought on view when it comes, and
    /// so is what was done with it; a tick lets go.
    #[test]
    fn a_plan_that_comes_is_brought_on_view() {
        let (shell, _) = shown("look", false);
        shell.page_pick("check");
        let held = || shell.ui.get_held().to_string();
        let item = json!({"id": "chatq-ask", "text": "x", "state": "differs",
                          "now": "on", "wanted": "off", "apply": true});
        let items = json!({"outcome": "checked", "items": [item]});
        answer(&shell, Tag::CheckRun, items);
        assert_eq!(held(), "", "a read moves nothing");
        shell.press("chk-apply");
        let plan = json!({"outcome": "plan", "planId": "p1", "writes": 1, "rows": []});
        answer(&shell, Tag::ApplyPlan, plan);
        assert_eq!(held(), "chk-plan");
        assert!(shell.lines.iter().any(|l| l.id == "chk-plan"));
        shell.tick("chk:location", true);
        assert_eq!(held(), "");
        // one that comes while another tab is read moves nothing there, and is
        // on view when its own is shown
        shell.page_pick("history");
        let error = json!({"outcome": "refused", "error": "no room"});
        answer(&shell, Tag::ExportRun, error);
        assert_eq!(held(), "");
        answer(
            &shell,
            Tag::CheckRun,
            json!({"outcome": "checked", "items": []}),
        );
        shell.page_pick("general");
        assert_eq!(held(), "");
        shell.page_pick("export");
        let at = held();
        assert!(
            shell.lines.iter().any(|l| l.id == at && !at.is_empty()),
            "{at}"
        );
        // once
        shell.page_pick("check");
        shell.page_pick("export");
        assert_eq!(held(), "");
    }

    /// The tabs go with the page a held close shows: if they had the keys the
    /// window takes them, and Esc is still heard.
    #[test]
    fn a_close_held_for_a_pack_child_leaves_the_keys_with_the_window() {
        use slint::platform::Key;
        let (shell, said) = driven("strip-gone");
        shell.page_pick("check");
        let s = said.clone();
        shell
            .ui
            .on_tab_step(move |to| s.borrow_mut().push(format!("tab {to}")));
        let last = || said.borrow().last().cloned().unwrap_or_default();
        let reached = (0..6).any(|_| {
            key(&shell, Key::Tab);
            key(&shell, Key::RightArrow);
            last() == "tab down"
        });
        assert!(reached, "{:?}", said.borrow());
        shell.prefs.borrow_mut().busy = true;
        shell.close();
        assert!(shell.in_prefs.get().is_some());
        key(&shell, Key::Escape);
        assert_eq!(last(), "key esc");
    }

    /// The phone's head is the tab it was left on. A second start's ask
    /// switches the page, one with no page keeps it, and a change not saved
    /// is still there afterwards.
    #[test]
    fn an_ask_switches_the_page_and_the_phone_keeps_its_tab_and_change() {
        let (shell, _) = shown("ask", true);
        std::fs::create_dir_all(&shell.setup).unwrap();
        let ask = |page: Option<PageId>, at: &str| {
            let ask = Ask {
                page,
                source: None,
                at: at.to_string(),
            };
            super::super::write_ask(&shell.setup, &ask).unwrap();
            shell.look_for_ask();
            shell.shown_page()
        };
        shell.page_pick("phone:alerts");
        assert_eq!(ask(Some(PageId::Export), "1"), PageId::Export);
        assert_eq!(ask(None, "2"), PageId::Export);
        assert_eq!(ask(Some(PageId::Phone), "3"), PageId::PhoneAlerts);
        assert_eq!(ask(Some(PageId::General), "4"), PageId::General);
        assert_eq!(ask(Some(PageId::PhoneReplies), "5"), PageId::PhoneReplies);
        shell.page_pick("check");
        shell.page_pick("general");
        assert_eq!(ask(Some(PageId::Maintenance), "6"), PageId::Check);
        shell.page_pick("phone");
        assert_eq!(shell.shown_page(), PageId::PhoneReplies);
        assert!(shell.phone.state().tab_dirty(Tab::Alerts));
    }

    /// A close with a pack child out waits on the Skin page for its answer,
    /// which is acted on - an imported pack sent to the overlay to be worn -
    /// before the window goes.
    #[test]
    fn a_close_waits_for_a_pack_child_and_wears_what_it_brought() {
        let skin = if crate::app::PANEL_ONLY {
            PageId::General
        } else {
            PageId::Skin
        };
        let (shell, data) = shown("pack-close", false);
        let _held = chatq_core::fsx::try_lock(&data.join("overlay.lock")).unwrap();
        let version = format!(r#"{{"version":"{}"}}"#, env!("CARGO_PKG_VERSION"));
        std::fs::write(data.join("overlay.json"), version).unwrap();
        shell.page_pick("export");
        shell.prefs.borrow_mut().busy = true;
        shell.close();
        assert!(shell.ui.window().is_visible());
        assert_eq!(shell.shown_page(), skin);
        assert_eq!(shell.prefs.borrow().status, super::super::PACK_OUT);
        let imported = json!({"outcome": "imported", "id": "zed", "name": "Zed"}).to_string();
        shell.pack_done(&Op::Import, Ok((Some(0), imported)));
        assert!(!shell.ui.window().is_visible());
        let cmd = std::fs::read_to_string(data.join("overlay-cmd")).unwrap();
        assert!(cmd.trim_end().ends_with(" skin zed"), "{cmd}");
    }
}
