//! `--console-spike`: the console's spike (docs/console-slint-spec.md 6),
//! built only with the console-spike feature and wired to no host. One
//! window with the hard parts of a typed-text console in Slint: a prompt
//! and a search box, 2,000 rows, a drop target, Ctrl+V and Ctrl+Enter
//! caught before the prompt, the frameless header and grip, a folder
//! dialog, the opacity slider, a tooltip and a Tab order through it all.
//!
//! `--auto` runs the checks a program may run, by itself, and ends: P3's
//! keys dispatched into Slint (its event path only), P4's order on the
//! clipboard as it is (read, never written), P6, P7, P9's figures, P10
//! pretended, P11. What needs a person's keyboard or mouse (P1's IME, P2's
//! real shortcuts, P5's drop from Explorer, the Tab order) is the user's,
//! in a run without `--auto`. Each check's line in data/spike.log starts
//! with its P number; pictures go to data/console-spike/.

mod sys;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::platform::{Key, WindowEvent};
use slint::winit_030::{EventResult, WinitWindowAccessor, winit};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use windows::Win32::Foundation::HWND;

use crate::{later, selflog, win32};
use sys::Clip;

slint::slint! {
    import { Button, LineEdit, ListView, Slider, TextEdit } from "std-widgets.slint";

    export struct Row { title: string, sub: string }

    export component ConsoleSpike inherits Window {
        in property <[Row]> rows;
        in property <string> status;
        in property <string> files;
        in property <bool> drop-hover;
        in property <string> clock;
        in property <bool> on-top;
        in-out property <string> filter;
        in-out property <string> prompt;
        in-out property <float> alpha-pct: 100;
        in-out property <length> list-y <=> list.content-y;
        out property <length> list-height: list.visible-height;
        callback filter-edited(string);
        callback send();
        callback browse();
        // true: the paste was taken as files or a picture
        callback paste() -> bool;
        callback drag();
        callback grip();
        callback alpha-moved(float);
        callback close-window();
        callback picked(int);
        public function focus-prompt() { prompt-edit.focus(); }

        title: "Chat console (spike)";
        no-frame: true;
        always-on-top: root.on-top;
        preferred-width: 820px;
        preferred-height: 600px;
        min-width: 520px;
        min-height: 360px;
        background: #1e1f24;
        default-font-size: 13px;

        FocusScope {
            // before the focused prompt sees them: Ctrl+Enter sends, never
            // a newline; Ctrl+V takes files and pictures, text goes on
            capture-key-pressed(e) => {
                if (e.modifiers.control && e.text == Key.Return) {
                    root.send();
                    return accept;
                }
                if (e.modifiers.control && (e.text == "v" || e.text == "V")) {
                    if (root.paste()) { return accept; }
                }
                return reject;
            }

            VerticalLayout {
                Rectangle {
                    height: 34px;
                    background: #2a2c33;
                    TouchArea {
                        pointer-event(ev) => {
                            if (ev.kind == PointerEventKind.down && ev.button == PointerEventButton.left) {
                                root.drag();
                            }
                        }
                    }
                    HorizontalLayout {
                        padding-left: 10px;
                        padding-right: 6px;
                        spacing: 8px;
                        Text { text: "Chat console (spike)  " + root.clock; color: #e0e0e0; vertical-alignment: center; }
                        Rectangle { horizontal-stretch: 1; }
                        Text { text: "Opacity"; color: #a0a0a0; vertical-alignment: center; }
                        Slider {
                            width: 120px;
                            minimum: 30;
                            maximum: 100;
                            value <=> root.alpha-pct;
                            changed(v) => { root.alpha-moved(v); }
                        }
                        Button { text: "×"; clicked => { root.close-window(); } }
                    }
                }
                HorizontalLayout {
                    padding: 8px;
                    spacing: 8px;
                    VerticalLayout {
                        width: 300px;
                        spacing: 6px;
                        LineEdit {
                            placeholder-text: "Search chats";
                            text <=> root.filter;
                            edited(t) => { root.filter-edited(t); }
                        }
                        list := ListView {
                            for r[i] in root.rows : Rectangle {
                                height: 40px;
                                ta := TouchArea { clicked => { root.picked(i); } }
                                background: ta.has-hover ? #30333b : transparent;
                                VerticalLayout {
                                    padding-left: 6px;
                                    padding-top: 3px;
                                    Text { text: r.title; color: #f0f0f0; overflow: elide; }
                                    Text { text: r.sub; color: #9a9a9a; font-size: 11px; overflow: elide; }
                                }
                            }
                        }
                    }
                    VerticalLayout {
                        spacing: 6px;
                        prompt-edit := TextEdit {
                            text <=> root.prompt;
                            wrap: word-wrap;
                            vertical-stretch: 1;
                        }
                        Rectangle {
                            height: 56px;
                            border-width: 1px;
                            border-radius: 4px;
                            border-color: root.drop-hover ? #6cb6ff : #3a3d45;
                            background: root.drop-hover ? #24324a : transparent;
                            Text {
                                x: 6px;
                                width: parent.width - 12px;
                                text: root.files == "" ? "Drop or paste files here" : root.files;
                                color: #b0b0b0;
                                wrap: word-wrap;
                            }
                        }
                        HorizontalLayout {
                            spacing: 6px;
                            Button { text: "Browse…"; clicked => { root.browse(); } }
                            Rectangle { horizontal-stretch: 1; }
                            Button {
                                text: "Send";
                                primary: true;
                                clicked => { root.send(); }
                                Tooltip { text: @markdown("Send the prompt: **Ctrl+Enter**"); }
                            }
                        }
                        Text { text: root.status; color: #c8c8a0; wrap: word-wrap; }
                    }
                }
            }

            // the grip: resize from the bottom-right corner
            Rectangle {
                x: root.width - 16px;
                y: root.height - 16px;
                width: 16px;
                height: 16px;
                background: #3a3d45;
                TouchArea {
                    mouse-cursor: nwse-resize;
                    pointer-event(ev) => {
                        if (ev.kind == PointerEventKind.down && ev.button == PointerEventButton.left) {
                            root.grip();
                        }
                    }
                }
            }
        }
    }
}

const ROWS: usize = 2000;

struct Spike {
    ui: ConsoleSpike,
    hwnd: Cell<Option<HWND>>,
    all: Vec<Row>,
    shown: Rc<VecModel<Row>>,
    files: RefCell<Vec<PathBuf>>,
    sends: Cell<u32>,
    pastes: Cell<u32>,
    ticks: Rc<Cell<u32>>,
    dir: PathBuf,
}

/// 2,000 rows of made-up chats, Hangul, Han and Latin mixed, as a long
/// chat list is.
fn fake_rows() -> Vec<Row> {
    let what = [
        "버그 수정: 패널이 두 번 열림",
        "Refactor the host's step runner",
        "聊天队列 测试",
        "카드 읽기 캐시",
        "Port the console to Slint",
        "릴리스 노트 정리하기",
    ];
    (0..ROWS)
        .map(|i| Row {
            title: format!("{} #{i}", what[i % what.len()]).into(),
            sub: format!("project-{} · {} min ago · claude", i % 17, i % 60).into(),
        })
        .collect()
}

fn matches(r: &Row, q: &str) -> bool {
    let q = q.to_lowercase();
    r.title.to_lowercase().contains(&q) || r.sub.to_lowercase().contains(&q)
}

impl Spike {
    fn hwnd(&self) -> HWND {
        self.hwnd.get().expect("the window is up")
    }

    fn filter(&self, q: &str) -> (usize, f64) {
        let t = Instant::now();
        let rows: Vec<Row> = self.all.iter().filter(|r| matches(r, q)).cloned().collect();
        let n = rows.len();
        self.shown.set_vec(rows);
        (n, t.elapsed().as_secs_f64() * 1000.0)
    }

    fn status(&self, s: &str) {
        self.ui.set_status(s.into());
        selflog::line(&format!("status: {s}"));
    }

    fn show_files(&self) {
        let f = self.files.borrow();
        let names: Vec<String> = f
            .iter()
            .map(|p| {
                p.file_name()
                    .map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into())
            })
            .collect();
        self.ui.set_files(names.join(", ").into());
    }

    /// Ctrl+V: files and pictures are taken (true), text is left to the
    /// prompt (false).
    fn paste(&self) -> bool {
        self.pastes.set(self.pastes.get() + 1);
        match sys::read_clipboard(self.hwnd()) {
            Ok(Clip::Files(f)) => {
                let n = f.len();
                self.files.borrow_mut().extend(f);
                self.show_files();
                self.status(&format!("pasted {n} file(s)"));
                true
            }
            Ok(Clip::Image(bytes, ext)) => {
                let n = self.files.borrow().len();
                let path = self.dir.join(format!("paste-{n}.{ext}"));
                match std::fs::write(&path, &bytes) {
                    Ok(()) => {
                        self.files.borrow_mut().push(path);
                        self.show_files();
                        self.status(&format!("pasted a picture, {} bytes, .{ext}", bytes.len()));
                    }
                    Err(e) => self.status(&format!("the pasted picture was not saved: {e}")),
                }
                true
            }
            Ok(Clip::Text) | Ok(Clip::Nothing) => false,
            Err(e) => {
                self.status(&format!("clipboard: {e}"));
                false
            }
        }
    }

    fn send(&self) {
        self.sends.set(self.sends.get() + 1);
        let p = self.ui.get_prompt();
        self.status(&format!(
            "send #{}: {} chars, {} file(s), newlines {}",
            self.sends.get(),
            p.chars().count(),
            self.files.borrow().len(),
            p.matches('\n').count()
        ));
        // P1's check: the text itself, so a lost or doubled jamo shows
        selflog::line(&format!("send text: {:?}", p.as_str()));
    }

    /// The folder dialog on a worker thread; the answer comes back on the
    /// UI thread. `owned`: owned by the console's window.
    fn browse(self: &Rc<Self>, owned: bool) {
        let owner = owned.then(|| self.hwnd().0 as isize);
        let weak = Rc::downgrade(self);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("folder-dialog".into())
            .spawn(move || {
                let _ = tx.send(sys::pick_folder(owner));
                let _ = slint::invoke_from_event_loop(|| {});
            })
            .expect("the dialog's thread");
        // polled: the receiver stays on this thread. The timer holds
        // itself (keep) until it stops: a spike's leak of one timer.
        let rx = Rc::new(rx);
        let poll = Rc::new(slint::Timer::default());
        let keep = poll.clone();
        poll.start(
            slint::TimerMode::Repeated,
            Duration::from_millis(50),
            move || {
                let Ok(r) = rx.try_recv() else { return };
                keep.stop();
                if let Some(s) = weak.upgrade() {
                    match r {
                        Ok(Some(p)) => {
                            s.status(&format!("folder: {}", p.display()));
                        }
                        Ok(None) => s.status("folder dialog: cancelled"),
                        Err(e) => s.status(&format!("folder dialog: {e}")),
                    }
                }
            },
        );
    }
}

pub fn run(auto: bool, seconds: u64) {
    crate::han_fallbacks();
    let ui = ConsoleSpike::new().expect("the console spike's window");
    let dir = selflog::data_dir().join("console-spike");
    std::fs::create_dir_all(&dir).expect("data/console-spike");
    let all = fake_rows();
    let shown = Rc::new(VecModel::from(all.clone()));
    ui.set_rows(ModelRc::from(shown.clone()));
    ui.set_on_top(auto);
    let s = Rc::new(Spike {
        ui: ui.clone_strong(),
        hwnd: Cell::new(None),
        all,
        shown,
        files: RefCell::new(Vec::new()),
        sends: Cell::new(0),
        pastes: Cell::new(0),
        ticks: Rc::new(Cell::new(0)),
        dir,
    });

    let w = Rc::downgrade(&s);
    ui.on_filter_edited(move |q| {
        if let Some(s) = w.upgrade() {
            let (n, ms) = s.filter(&q);
            selflog::line(&format!("filter {:?}: {n} rows in {ms:.1} ms", q.as_str()));
        }
    });
    let w = Rc::downgrade(&s);
    ui.on_send(move || {
        if let Some(s) = w.upgrade() {
            s.send()
        }
    });
    let w = Rc::downgrade(&s);
    ui.on_paste(move || w.upgrade().is_some_and(|s| s.paste()));
    let w = Rc::downgrade(&s);
    ui.on_browse(move || {
        if let Some(s) = w.upgrade() {
            s.browse(true)
        }
    });
    let w = Rc::downgrade(&s);
    ui.on_picked(move |i| {
        if let Some(s) = w.upgrade() {
            let t = s.shown.row_data(i as usize).map(|r| r.title);
            s.status(&format!("picked row {i}: {}", t.unwrap_or_default()));
        }
    });
    let w = Rc::downgrade(&s);
    ui.on_alpha_moved(move |v| {
        if let Some(s) = w.upgrade() {
            sys::set_alpha(s.hwnd(), (v.clamp(30.0, 100.0) * 2.55).round() as u8);
        }
    });
    let wui = ui.as_weak();
    ui.on_drag(move || {
        if let Some(ui) = wui.upgrade() {
            ui.window().with_winit_window(|w| {
                let _ = w.drag_window();
            });
        }
    });
    let wui = ui.as_weak();
    ui.on_grip(move || {
        if let Some(ui) = wui.upgrade() {
            ui.window().with_winit_window(|w| {
                let _ = w.drag_resize_window(winit::window::ResizeDirection::SouthEast);
            });
        }
    });
    ui.on_close_window(|| {
        let _ = slint::quit_event_loop();
    });

    // the drop target: winit's own IDropTarget (with_drag_and_drop, main)
    let w = Rc::downgrade(&s);
    ui.window().on_winit_window_event(move |_, ev| {
        let Some(s) = w.upgrade() else {
            return EventResult::Propagate;
        };
        match ev {
            winit::event::WindowEvent::HoveredFile(_) => s.ui.set_drop_hover(true),
            winit::event::WindowEvent::HoveredFileCancelled => s.ui.set_drop_hover(false),
            winit::event::WindowEvent::DroppedFile(p) => {
                s.ui.set_drop_hover(false);
                let kind = if p.is_dir() { "folder" } else { "file" };
                selflog::line(&format!("P5 dropped {kind}: {}", p.display()));
                s.files.borrow_mut().push(p.clone());
                s.show_files();
                s.status(&format!("dropped, {} in all", s.files.borrow().len()));
            }
            _ => {}
        }
        EventResult::Propagate
    });

    // a clock at 10 Hz: a timer that must not stop while a dialog is up,
    // and a repaint each tick
    let ticks = s.ticks.clone();
    let wui = ui.as_weak();
    let _clock = crate::repeat(Duration::from_millis(100), move || {
        ticks.set(ticks.get() + 1);
        if let Some(ui) = wui.upgrade() {
            ui.set_clock(win32::local_hms().into());
        }
    });

    let s2 = s.clone();
    slint::spawn_local(async move {
        let ww = s2.ui.window().winit_window().await.expect("winit window");
        let hwnd = win32::hwnd_of(&ww);
        s2.hwnd.set(Some(hwnd));
        sys::watch(hwnd);
        // placed while hidden, once its DPI is known: bottom-right for
        // --auto, out of the way, the middle of the work area otherwise
        let work = win32::work_area();
        let scale = win32::dpi(hwnd) as f32 / 96.0;
        let (pw, ph) = ((820.0 * scale) as i32, (600.0 * scale) as i32);
        let (x, y) = if auto {
            (work.right - pw - 24, work.bottom - ph - 24)
        } else {
            (
                (work.left + work.right - pw) / 2,
                (work.top + work.bottom - ph) / 2,
            )
        };
        s2.ui.window().set_position(slint::PhysicalPosition::new(x, y));
        let before = win32::foreground();
        s2.ui.show().unwrap();
        let after = win32::foreground();
        selflog::line(&format!(
            "P8 shown: foreground ours before {} after {} (a spawn from a background process is not granted it; the host's grant is C2's)",
            win32::is_ours(before),
            win32::is_ours(after)
        ));
        if auto {
            later(300, move || first_frame(s2));
        } else {
            later(1500, move || {
                let (mb, _, _) = selflog::counts();
                selflog::line(&format!(
                    "P9 first frame {:.0} ms after spawn, {mb:.1} MB private",
                    sys::first_paint_ms().unwrap_or(f64::NAN)
                ));
                s2.ui.invoke_focus_prompt();
            });
        }
    })
    .unwrap();

    crate::run(seconds);
    drop(s);
}

fn stats(v: &[f64]) -> String {
    if v.is_empty() {
        return "no paints".into();
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let p = |q: f64| s[((s.len() - 1) as f64 * q).round() as usize];
    let avg = s.iter().sum::<f64>() / s.len() as f64;
    format!(
        "{} paints, avg {avg:.1} ms, p50 {:.1}, p95 {:.1}, max {:.1}",
        s.len(),
        p(0.5),
        p(0.95),
        s[s.len() - 1]
    )
}

fn mem(label: &str) {
    let (mb, gdi, user) = selflog::counts();
    selflog::line(&format!(
        "mem {label}: {mb:.1} MB private, {gdi} GDI, {user} USER"
    ));
}

/// --auto, step 1: the first frame and the memory with 2,000 rows up.
fn first_frame(s: Rc<Spike>) {
    selflog::line(&format!(
        "P9 first frame {:.0} ms after spawn; first paint's own {}",
        sys::first_paint_ms().unwrap_or(f64::NAN),
        stats(&sys::take_paints())
    ));
    mem("P9 open, 2000 rows");
    later(500, move || filter_check(s));
}

fn filter_check(s: Rc<Spike>) {
    for q in ["카드", "#1999", "slint", ""] {
        let (n, ms) = s.filter(q);
        selflog::line(&format!("P6 filter {q:?}: {n} rows in {ms:.2} ms"));
    }
    let _ = sys::take_paints();
    scroll_check(s, 0);
}

/// P6: 60 scroll steps, one every 16 ms, through the whole list; each
/// paint's time inside Slint.
fn scroll_check(s: Rc<Spike>, step: u32) {
    const STEPS: u32 = 60;
    if step > STEPS {
        selflog::line(&format!(
            "P6 scroll 2000 rows: {}",
            stats(&sys::take_paints())
        ));
        mem("P6 after scroll");
        later(300, move || keys_check(s));
        return;
    }
    let total = (ROWS as f32 * 40.0 - s.ui.get_list_height()).max(0.0);
    s.ui.set_list_y(-(total * step as f32 / STEPS as f32));
    later(16, move || scroll_check(s, step + 1));
}

/// P3 at Tier 0: keys dispatched into Slint's own event path.
fn keys_check(s: Rc<Spike>) {
    let win = s.ui.window();
    let press = |t: SharedString| win.dispatch_event(WindowEvent::KeyPressed { text: t });
    let release = |t: SharedString| win.dispatch_event(WindowEvent::KeyReleased { text: t });
    let tap = |t: SharedString| {
        press(t.clone());
        release(t);
    };
    s.ui.set_prompt("".into());
    s.ui.invoke_focus_prompt();
    for c in ["h", "i", " ", "한", "글"] {
        tap(c.into());
    }
    tap(Key::Return.into());
    tap("x".into());
    let typed = s.ui.get_prompt();
    let sends = s.sends.get();
    press(Key::Control.into());
    tap(Key::Return.into());
    release(Key::Control.into());
    let after = s.ui.get_prompt();
    selflog::line(&format!(
        "P3 typed {:?}; plain Enter newline {}; Ctrl+Enter sent {} and added no newline {}",
        typed.as_str(),
        typed.contains('\n'),
        s.sends.get() == sends + 1,
        after == typed
    ));
    let pastes = s.pastes.get();
    press(Key::Control.into());
    tap("v".into());
    release(Key::Control.into());
    selflog::line(&format!(
        "P3 Ctrl+V reached the paste handler first {}; prompt {} -> {} chars (text on the clipboard is pasted by the prompt itself)",
        s.pastes.get() == pastes + 1,
        after.chars().count(),
        s.ui.get_prompt().chars().count()
    ));
    clipboard_check(&s);
    let long: String = "가나다라 마바사 abc def ".repeat(250);
    let t = Instant::now();
    s.ui.set_prompt(long.as_str().into());
    let set_ms = t.elapsed().as_secs_f64() * 1000.0;
    let _ = sys::take_paints();
    later(500, move || {
        selflog::line(&format!(
            "P2 {} chars set in {set_ms:.1} ms; its paints: {}",
            long.chars().count(),
            stats(&sys::take_paints())
        ));
        s.ui.set_prompt("".into());
        alpha_check(s, 0);
    });
}

/// P4 on the clipboard as it is: read, nothing put on it.
fn clipboard_check(s: &Spike) {
    let what = match sys::read_clipboard(s.hwnd()) {
        Ok(Clip::Files(f)) => format!("files ({})", f.len()),
        Ok(Clip::Image(b, ext)) => format!("a picture ({} bytes, .{ext})", b.len()),
        Ok(Clip::Text) => "text (the prompt pastes it)".into(),
        Ok(Clip::Nothing) => "nothing a paste takes".into(),
        Err(e) => format!("unread: {e}"),
    };
    selflog::line(&format!("P4 the clipboard now reads as {what}"));
}

/// P11: 30% and 100%, each captured from the screen.
fn alpha_check(s: Rc<Spike>, i: usize) {
    const STEPS: [u8; 3] = [77, 255, 128];
    let Some(&alpha) = STEPS.get(i) else {
        selflog::line(&format!(
            "P11 layered kept through winit's style rewrites: {} fix(es)",
            sys::layered_fixes()
        ));
        later(300, move || dpi_check(s, 0));
        return;
    };
    s.ui.set_alpha_pct(alpha as f32 / 2.55);
    sys::set_alpha(s.hwnd(), alpha);
    later(700, move || {
        let r = sys::window_rect(s.hwnd());
        let px = win32::capture(r);
        let path = s.dir.join(format!("opacity-{alpha}.bmp"));
        win32::save_capture_bmp(r, &px, &path);
        selflog::line(&format!(
            "P11 alpha {alpha}: layered {}, captured {}",
            sys::is_layered(s.hwnd()),
            path.display()
        ));
        alpha_check(s, i + 1);
    });
}

/// P10 pretended: WM_DPICHANGED to 150% and back, the logical size read.
fn dpi_check(s: Rc<Spike>, i: usize) {
    let dpi = win32::dpi(s.hwnd());
    let logical = |s: &Spike| {
        let w = s.ui.window();
        let p = w.size();
        let f = w.scale_factor();
        (p.width as f32 / f, p.height as f32 / f, f)
    };
    match i {
        0 => {
            let (w, h, f) = logical(&s);
            selflog::line(&format!("P10 before: {w:.0}x{h:.0} logical at {f}"));
            sys::pretend_dpi(s.hwnd(), dpi, dpi * 3 / 2);
            later(800, move || dpi_check(s, 1));
        }
        1 => {
            let (w, h, f) = logical(&s);
            let r = sys::window_rect(s.hwnd());
            let px = win32::capture(r);
            let path = s.dir.join("dpi-150.bmp");
            win32::save_capture_bmp(r, &px, &path);
            selflog::line(&format!(
                "P10 pretended x1.5: {w:.0}x{h:.0} logical at {f}, captured {}",
                path.display()
            ));
            sys::pretend_dpi(s.hwnd(), dpi * 3 / 2, dpi);
            later(800, move || dpi_check(s, 2));
        }
        _ => {
            let (w, h, f) = logical(&s);
            selflog::line(&format!("P10 back: {w:.0}x{h:.0} logical at {f}"));
            later(300, move || dialog_check(s, true));
        }
    }
}

/// P7: the folder dialog on a worker thread, owned and then not; the
/// 10 Hz clock's ticks and the paints counted while it is up, then it is
/// closed by WM_CLOSE (its Cancel).
fn dialog_check(s: Rc<Spike>, owned: bool) {
    mem(if owned {
        "before the dialog"
    } else {
        "before the unowned dialog"
    });
    let ticks = s.ticks.get();
    let _ = sys::take_paints();
    s.browse(owned);
    let t = Instant::now();
    later(2000, move || {
        let dialogs = sys::our_dialogs();
        let ticked = s.ticks.get() - ticks;
        let paints = sys::take_paints().len();
        if let Some(&d) = dialogs.first() {
            let r = sys::window_rect(d);
            let px = win32::capture(r);
            let name = if owned {
                "dialog-owned.bmp"
            } else {
                "dialog-unowned.bmp"
            };
            win32::save_capture_bmp(r, &px, &s.dir.join(name));
        }
        selflog::line(&format!(
            "P7 dialog {} up {}: {} found, {ticked} ticks of ~{} in {:.1} s, {paints} paints",
            if owned { "owned" } else { "unowned" },
            !dialogs.is_empty(),
            dialogs.len(),
            (t.elapsed().as_millis() / 100),
            t.elapsed().as_secs_f64()
        ));
        for d in dialogs {
            sys::post_close(d);
        }
        later(1500, move || {
            selflog::line(&format!(
                "P7 after close: {} dialog(s) left",
                sys::our_dialogs().len()
            ));
            if owned {
                dialog_check(s, false);
            } else {
                mem("end");
                selflog::line("console spike --auto: done");
                let _ = slint::quit_event_loop();
            }
        });
    });
}
