// win32.rs on a Mac: the same functions, over AppKit, for the panel and the
// console. As there, nothing moves the pointer, sends input or asks for a
// permission; the front is taken only by make_key, for what the user opened.
//
// An overlay window is winit's own NSWindow made an NSPanel (make_overlay):
// only a panel may take the keyboard while another app stays in front, which
// is what WS_EX_NOACTIVATE does on Windows.
//
// What differs: other programs' windows cannot be placed without the
// Accessibility permission, so the queue's column stays a window of its own
// (other_window). Screens of different scales share one (mac/calc.rs). The
// overlay does not join a full-screen app's space, so it hides nothing for
// one (full_screen).

// HWND and RECT are the names win32.rs's callers have
#![allow(clippy::upper_case_acronyms)]

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{ClassType, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationDidChangeScreenParametersNotification, NSEvent, NSEventType,
    NSPanel, NSResponder, NSRunningApplication, NSScreen, NSStatusWindowLevel, NSView, NSWindow,
    NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowLevel,
    NSWindowNumberListOptions, NSWindowStyleMask, NSWorkspace,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGEventSource, CGEventSourceStateID, CGEventType, CGMutablePath, CGPath,
};
use objc2_foundation::{
    NSKeyValueObservingOptions, NSNotification, NSNotificationCenter,
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSPoint, NSRect, NSSize,
    NSUserDefaults, ns_string,
};
use objc2_quartz_core::CAShapeLayer;
use slint::winit_030::winit;

use crate::calc::{self, Points};

/// A window of ours by its NSWindow, or another app by its process number
/// ([foreground]). Never followed before [ns_window] has found it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HWND(pub *mut core::ffi::c_void);

impl Default for HWND {
    fn default() -> Self {
        HWND(std::ptr::null_mut())
    }
}

impl HWND {
    pub fn is_invalid(&self) -> bool {
        self.0.is_null()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

type OnScreen = Box<dyn Fn(HWND, Option<(u32, &'static str)>, String)>;

thread_local! {
    /// Pixels a point, for every place and size here; 0 until first asked.
    static SCALE: Cell<f64> = const { Cell::new(0.0) };
    /// Whether this process has overlay windows: the console has none.
    static OVERLAYS: Cell<bool> = const { Cell::new(false) };
    /// keys_on_click's window, whether a click gives it the keyboard now,
    /// and whether one did (win32.rs, KEYS).
    static KEYS: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static KEYS_ON: Cell<bool> = const { Cell::new(false) };
    static KEYS_CLICKED: Cell<bool> = const { Cell::new(false) };
    /// The window with the message box, and the box in its pixels.
    static BOX: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static BOX_AT: Cell<Option<RECT>> = const { Cell::new(None) };
    /// The overlay window make_key gave the keyboard: the menu.
    static GIVEN: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static SCREEN: RefCell<Option<OnScreen>> = const { RefCell::new(None) };
    /// Each button's presses counted at the last read: left, right, middle.
    static PRESSES: Cell<Option<[u32; 3]>> = const { Cell::new(None) };
    static LEFT_PRESSES: Cell<Option<u32>> = const { Cell::new(None) };
}

define_class!(
    // SAFETY: no ivars and no Drop, so an NSWindow made one (make_overlay)
    // needs nothing set up; each override calls super or has no contract
    // beyond its answer.
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "ChatqOverlayPanel"]
    struct OverlayPanel;

    impl OverlayPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            takes_keys(self)
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            false
        }

        // winit shows every window with this one: shown, and the keyboard
        // left where it is unless the window may have it now
        #[unsafe(method(makeKeyAndOrderFront:))]
        fn make_key_and_order_front(&self, _sender: Option<&AnyObject>) {
            self.orderFrontRegardless();
            if takes_keys(self) {
                self.makeKeyWindow();
            }
        }

        // winit writes the whole mask and its own level again for a changed
        // property, as it does the extended style on Windows
        #[unsafe(method(setStyleMask:))]
        fn set_style_mask(&self, mask: NSWindowStyleMask) {
            let mask = mask | NSWindowStyleMask::NonactivatingPanel;
            let _: () = unsafe { msg_send![super(self), setStyleMask: mask] };
        }

        #[unsafe(method(setLevel:))]
        fn set_level(&self, _level: NSWindowLevel) {
            let _: () = unsafe { msg_send![super(self), setLevel: NSStatusWindowLevel] };
        }

        // Slint sizes a window without placing it, and the panel counts on
        // its top left corner to stay: Cocoa's own keeps the bottom left
        #[unsafe(method(setContentSize:))]
        fn set_content_size(&self, size: NSSize) {
            let was = self.frame();
            let frame = NSRect::new(
                NSPoint::new(was.origin.x, was.origin.y + was.size.height - size.height),
                size,
            );
            self.setFrame_display(frame, true);
        }

        #[unsafe(method(becomeKeyWindow))]
        fn become_key(&self) {
            if hwnd(self) == KEYS.get() {
                let press = NSApplication::sharedApplication(self.mtm())
                    .currentEvent()
                    .is_some_and(|e| e.r#type() == NSEventType::LeftMouseDown);
                KEYS_CLICKED.set(press);
            }
            let _: () = unsafe { msg_send![super(self), becomeKeyWindow] };
        }

        #[unsafe(method(resignKeyWindow))]
        fn resign_key(&self) {
            if hwnd(self) == KEYS.get() {
                KEYS_CLICKED.set(false);
            }
            if hwnd(self) == GIVEN.get() {
                GIVEN.set(HWND::default());
            }
            let _: () = unsafe { msg_send![super(self), resignKeyWindow] };
        }
    }
);

/// Whether the window may have the keyboard now: the picker's while a
/// choice waits, the message box's for a click in the box and while it is
/// written in, and the menu's once it was given it.
fn takes_keys(w: &NSWindow) -> bool {
    let h = hwnd(w);
    h == GIVEN.get()
        || h == KEYS.get() && KEYS_ON.get()
        || h == BOX.get()
            && BOX_AT
                .get()
                .is_some_and(|b| w.isKeyWindow() || in_box(h, b))
}

fn in_box(h: HWND, b: RECT) -> bool {
    let w = window_rect(h);
    cursor_now().is_some_and(|(x, y)| {
        (b.left..b.right).contains(&(x - w.left)) && (b.top..b.bottom).contains(&(y - w.top))
    })
}

fn hwnd(w: &NSWindow) -> HWND {
    HWND(w as *const NSWindow as *mut _)
}

/// The windows are the main thread's: panics off it.
pub fn mtm() -> MainThreadMarker {
    MainThreadMarker::new().expect("the overlay's windows are the main thread's")
}

/// A test runs on a thread of its own, where AppKit may not be asked about
/// windows or screens: there the screen is the one [screen_points] falls
/// back to and there are no windows. The product's calls are the main
/// thread's, and still panic off it.
fn headless() -> bool {
    cfg!(test) && MainThreadMarker::new().is_none()
}

/// The window behind a handle, if it is one of ours and still there: looked
/// up, so a stale handle or another app's number is None, never followed.
pub fn ns_window(h: HWND) -> Option<Retained<NSWindow>> {
    if h.is_invalid() || headless() {
        return None;
    }
    let all = NSApplication::sharedApplication(mtm()).windows();
    all.iter().find(|w| hwnd(w) == h)
}

// ---- scale and screens ----------------------------------------------------

/// Pixels a point: the main screen's until a window is asked about
/// ([rescale]).
pub fn scale() -> f64 {
    if SCALE.get() == 0.0 && headless() {
        SCALE.set(1.0);
    }
    if SCALE.get() == 0.0 {
        let main = NSScreen::screens(mtm()).firstObject();
        SCALE.set(main.map_or(1.0, |s| s.backingScaleFactor()));
    }
    SCALE.get()
}

/// The one scale taken from the screen `h` is on. Asked when the panel
/// reads its screen (monitor_of, monitor_dpi), which it does at its start
/// and after a change, and reads every place again then.
fn rescale(h: HWND) {
    if let Some(s) = ns_window(h).and_then(|w| w.screen()) {
        SCALE.set(s.backingScaleFactor());
    }
}

fn frame_points(r: NSRect) -> Points {
    Points {
        x: r.origin.x,
        y: r.origin.y,
        w: r.size.width,
        h: r.size.height,
    }
}

/// Every screen, the main one first: the whole of it, and what the menu bar
/// and the Dock leave.
fn screen_points() -> Vec<(Points, Points)> {
    if !headless() {
        let all: Vec<(Points, Points)> = NSScreen::screens(mtm())
            .iter()
            .map(|s| (frame_points(s.frame()), frame_points(s.visibleFrame())))
            .collect();
        if !all.is_empty() {
            return all;
        }
    }
    // no screen at all, a lid just shut: a common one, until the change
    // that brings one back is heard
    let p = Points {
        x: 0.0,
        y: 0.0,
        w: 1440.0,
        h: 900.0,
    };
    vec![(p, p)]
}

/// The main screen's height in points: Cocoa's y starts at its foot.
fn tall() -> f64 {
    screen_points()[0].0.h
}

fn to_rect(p: Points) -> RECT {
    calc::rect(p, scale(), tall())
}

/// A place in screen pixels as Cocoa's.
pub fn to_points(x: i32, y: i32) -> NSPoint {
    let at = RECT {
        left: x,
        top: y,
        right: x,
        bottom: y,
    };
    let p = calc::points(at, scale(), tall());
    NSPoint::new(p.x, p.y)
}

fn dpi_of(scale: f64) -> u32 {
    (scale * 96.0).round() as u32
}

/// The window's own DPI; for the console, whose window is the only one, its
/// scale is the one everything is counted in.
pub fn dpi(h: HWND) -> u32 {
    if !OVERLAYS.get() {
        rescale(h);
    }
    dpi_of(ns_window(h).map_or_else(scale, |w| w.backingScaleFactor()))
}

/// The DPI of the screen the window is on.
pub fn monitor_dpi(h: HWND) -> u32 {
    rescale(h);
    dpi_of(scale())
}

/// Every screen's work area, and whether it is the main one.
pub fn screens() -> Vec<(crate::model::Rect, bool)> {
    screen_points()
        .into_iter()
        .enumerate()
        .map(|(i, (_, work))| {
            let r = to_rect(work);
            let r = crate::model::Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
            (r, i == 0)
        })
        .collect()
}

fn screen_at(x: f64, y: f64) -> (Points, Points) {
    let all = screen_points();
    let whole: Vec<Points> = all.iter().map(|s| s.0).collect();
    all[calc::nearest(&whole, x, y).unwrap_or(0)]
}

pub fn work_area() -> RECT {
    to_rect(screen_points()[0].1)
}

/// The work area and the whole of the screen the window is on, or nearest
/// to.
pub fn monitor_of(h: HWND) -> (RECT, RECT) {
    rescale(h);
    let f = ns_window(h).map(|w| w.frame()).unwrap_or_default();
    let (whole, work) = screen_at(
        f.origin.x + f.size.width / 2.0,
        f.origin.y + f.size.height / 2.0,
    );
    (to_rect(work), to_rect(whole))
}

/// The work area of the screen at (x, y), or nearest to it, and the DPI
/// places are counted in.
pub fn monitor_at(x: i32, y: i32) -> (RECT, u32) {
    let p = to_points(x, y);
    (to_rect(screen_at(p.x, p.y).1), dpi_of(scale()))
}

/// Runs `heard` when a screen comes, goes or changes its size, or the Dock
/// or menu bar its work area. A window's new scale is winit's to say
/// (ScaleFactorChanged, app.rs).
pub fn on_screen_change(heard: impl Fn(HWND, Option<(u32, &'static str)>, String) + 'static) {
    let first = SCREEN.with(|s| s.borrow_mut().replace(Box::new(heard)).is_none());
    if !first {
        return;
    }
    let block = RcBlock::new(|_: NonNull<NSNotification>| {
        SCREEN.with(|s| {
            if let Some(heard) = &*s.borrow() {
                let text = format!("screens changed: work area {}", rect_text(work_area()));
                heard(HWND::default(), None, text);
            }
        });
    });
    // SAFETY: posted on the main thread, where the block runs with no queue
    // given. The centre keeps the observer for as long as the app runs.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(NSApplicationDidChangeScreenParametersNotification),
            None,
            None,
            &block,
        );
    }
}

/// A full-screen app has a space of its own, which the overlay does not
/// join (make_overlay), so there is never one to hide from.
pub fn full_screen() -> bool {
    false
}

/// The drive's own answer (App::full_screen), read as on Windows.
pub fn full_screen_said(state: Option<i32>) -> bool {
    state.is_some_and(crate::model::full_screen_state)
}

// ---- windows ----------------------------------------------------------------

/// The backend every window process starts from. An accessory app: no Dock
/// icon, no menu bar of its own, and not in front for having started.
pub fn backend() -> slint::BackendSelector {
    use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
    let mut events = winit::event_loop::EventLoop::with_user_event();
    events
        .with_activation_policy(ActivationPolicy::Accessory)
        .with_activate_ignoring_other_apps(false);
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .with_winit_event_loop_builder(events)
}

/// Drops and the taskbar are Windows' to ask for: here winit takes drops
/// always, and an accessory app is in no Dock (backend).
pub fn window_attributes(
    attrs: winit::window::WindowAttributes,
    _drops: bool,
    _taskbar: bool,
) -> winit::window::WindowAttributes {
    attrs
}

pub fn hwnd_of(window: &winit::window::Window) -> HWND {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().expect("window handle").as_raw() {
        RawWindowHandle::AppKit(h) => {
            // SAFETY: winit's own live view, asked on its thread
            let view: &NSView = unsafe { h.ns_view.cast().as_ref() };
            view.window().map_or_else(HWND::default, |w| hwnd(&w))
        }
        _ => unreachable!("winit on a Mac hands out AppKit handles"),
    }
}

/// winit's window made a panel that never brings the app to the front,
/// above other windows, on every space, in no window cycle. Called while the
/// window is still hidden.
///
/// winit can only make a plain NSWindow, so its class is changed, as other
/// overlays on winit's kin do. Key-value observing knows an observer by the
/// class the object had as it was added, so one added before the change is
/// not found after it. winit's observer of the window's appearance is taken
/// off first and put back on the panel, so winit's own removal still finds
/// it. AppKit observes the window too and removes that only as the window is
/// freed, where it threw on a Mac (_windowLayerContext) and the app aborted:
/// so the panel is never freed. Slint drops its windows only as the event
/// loop quits (a hidden one stays), and close still takes it off the screen.
pub fn make_overlay(h: HWND) {
    let Some(w) = ns_window(h) else {
        return;
    };
    let path = ns_string!("effectiveAppearance");
    // SAFETY: the delegate is winit's, which registered itself for this path
    // with these options and no context when it made the window. The new
    // class is a subclass of NSWindow with no more storage than winit's own,
    // which is checked, and winit's class adds nothing but the two answers
    // this one gives itself.
    unsafe {
        let watcher: Option<Retained<NSObject>> = msg_send![&*w, delegate];
        if let Some(o) = &watcher {
            w.removeObserver_forKeyPath(o, path);
        }
        let object: &AnyObject = &w;
        let fits = object.class().instance_size() == OverlayPanel::class().instance_size();
        if fits {
            AnyObject::set_class(object, OverlayPanel::class());
        } else {
            crate::selflog::line("ui: this macOS will not make the overlay's window a panel");
        }
        if let Some(o) = &watcher {
            w.addObserver_forKeyPath_options_context(
                o,
                path,
                NSKeyValueObservingOptions::New | NSKeyValueObservingOptions::Old,
                std::ptr::null_mut(),
            );
        }
        if !fits {
            return;
        }
        // never freed (above): this count is not given back
        std::mem::forget(w.clone());
        // the panel's own setters from here on (OverlayPanel)
        w.setStyleMask(w.styleMask());
        // the window server hears of a non-activating panel only as the
        // window is made, not from a mask set later: told by AppKit's own
        // call for it, where this macOS has it
        if w.respondsToSelector(sel!(_setPreventsActivation:)) {
            let _: () = msg_send![&*w, _setPreventsActivation: true];
        }
    }
    w.setLevel(NSStatusWindowLevel);
    w.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    // a panel hides with its app, and this app is never the active one
    w.setHidesOnDeactivate(false);
    w.setHasShadow(false);
    w.setAnimationBehavior(NSWindowAnimationBehavior::None);
    OVERLAYS.set(true);
}

/// The keyboard to one of our windows. An overlay window takes it with the
/// app in front left there; the console, an ordinary window, comes to the
/// front with it.
pub fn make_key(h: HWND) {
    let Some(w) = ns_window(h) else {
        return;
    };
    if w.isKindOfClass(OverlayPanel::class()) {
        GIVEN.set(h);
        w.makeKeyWindow();
    } else {
        // the newer activate() asks, and may be refused for a window the
        // user opened from another app's menu bar
        #[allow(deprecated)]
        NSApplication::sharedApplication(mtm()).activateIgnoringOtherApps(true);
        w.makeKeyAndOrderFront(None);
    }
}

/// `h` may take the keyboard by a click, while keys_on says so.
pub fn keys_on_click(h: HWND) {
    KEYS.set(h);
}

/// Whether a click on keys_on_click's window gives it the keyboard from now
/// on. Turning it off forgets the click, so each choice needs its own.
pub fn keys_on(on: bool) {
    if KEYS_ON.replace(on) != on && !on {
        KEYS_CLICKED.set(false);
    }
}

/// Whether keys_on_click's window has the keyboard by the user's click.
pub fn keys_clicked() -> bool {
    KEYS_CLICKED.get()
}

/// `h` takes the keyboard by a click inside `at`, the message box in the
/// window's pixels, from now on; None for no longer.
pub fn type_in(h: HWND, at: Option<RECT>) {
    BOX.set(h);
    BOX_AT.set(at);
}

/// Another app's number, or our window with the keyboard. While an overlay
/// window has it the app in front is still another one, so ours is asked
/// first.
pub fn foreground() -> HWND {
    if headless() {
        return HWND::default();
    }
    let ours = NSApplication::sharedApplication(mtm()).windows();
    if let Some(w) = ours.iter().find(|w| w.isKeyWindow()) {
        return hwnd(&w);
    }
    let front = NSWorkspace::sharedWorkspace().frontmostApplication();
    front.map_or_else(HWND::default, |a| HWND(a.processIdentifier() as usize as _))
}

pub fn is_ours(h: HWND) -> bool {
    ns_window(h).is_some()
}

/// For the log, where the front went: the other app's name.
pub fn class_name(h: HWND) -> String {
    if let Some(w) = ns_window(h) {
        return w.title().to_string();
    }
    let app =
        NSRunningApplication::runningApplicationWithProcessIdentifier(h.0 as usize as libc::pid_t);
    app.and_then(|a| a.localizedName())
        .map_or_else(String::new, |n| n.to_string())
}

/// Another process's window: never found, as only the Accessibility
/// permission would let the panel see and move it. The queue's column then
/// is a window of its own.
// Deferred: DEFERRED.md "The Slint overlay on a Mac"
pub fn other_window(_h: isize) -> Option<(HWND, RECT)> {
    None
}

/// Nothing, as other_window finds none.
pub fn put_other(_h: HWND, _x: i32, _y: i32, _w: i32, _t: i32) {}

/// Nothing, as other_window finds none.
pub fn under(_h: HWND, _above: HWND) {}

/// Hidden by its alpha, still drawn (CHATQ_CLOAK, app.rs).
pub fn set_cloak(h: HWND, on: bool) {
    if let Some(w) = ns_window(h) {
        w.setAlphaValue(if on { 0.0 } else { 1.0 });
    }
}

/// Nothing: Slint draws a window shown again in the turn it is shown in,
/// before the window server puts it up.
pub fn cloak_until_painted(_h: HWND) {}

/// Nothing: a window that lets clicks through is drawn as any other.
pub fn layered_opaque(_h: HWND) {}

/// A click-through window taking the pointer for a while, `on`, and letting
/// it through again.
pub fn take_pointer(h: HWND, on: bool) {
    if let Some(w) = ns_window(h) {
        w.setIgnoresMouseEvents(!on);
    }
}

/// Only `keep` (window-relative) is the window, for clicks and for drawing
/// alike: a mask on its layer, and Cocoa passes a click on what is clear on
/// to the window under it. None gives the whole window back.
pub fn set_region(h: HWND, keep: Option<&[RECT]>) {
    let Some(w) = ns_window(h) else {
        return;
    };
    let Some(view) = w.contentView() else {
        return;
    };
    view.setWantsLayer(true);
    let Some(layer) = view.layer() else {
        return;
    };
    let mask = keep.map(|rects| {
        let sc = w.backingScaleFactor();
        let path = CGMutablePath::new();
        for r in rects {
            // winit's view is flipped, so its layer counts y from the top
            let one = CGRect::new(
                CGPoint::new(f64::from(r.left) / sc, f64::from(r.top) / sc),
                CGSize::new(
                    f64::from(r.right - r.left) / sc,
                    f64::from(r.bottom - r.top) / sc,
                ),
            );
            // SAFETY: no transform
            unsafe { CGMutablePath::add_rect(Some(&path), std::ptr::null(), one) };
        }
        let shape = CAShapeLayer::new();
        let path: &CGPath = &path;
        shape.setPath(Some(path));
        shape
    });
    // SAFETY: a new layer, in no other tree
    unsafe { layer.setMask(mask.as_deref().map(|m| &**m)) };
}

pub fn window_rect(h: HWND) -> RECT {
    ns_window(h).map_or_else(RECT::default, |w| to_rect(frame_points(w.frame())))
}

/// Moves our own window; never activates it, never changes the order.
pub fn move_window(h: HWND, x: i32, y: i32) {
    if let Some(w) = ns_window(h) {
        w.setFrameTopLeftPoint(to_points(x, y));
    }
}

/// Where and how big; never activates, never changes the order.
pub fn set_rect(h: HWND, r: RECT) {
    if let Some(w) = ns_window(h) {
        let p = calc::points(r, scale(), tall());
        let frame = NSRect::new(NSPoint::new(p.x, p.y), NSSize::new(p.w, p.h));
        w.setFrame_display(frame, true);
    }
}

/// Several windows moved one after another in one turn of the loop: Cocoa
/// has no batch of them.
pub fn move_together(moves: &[(HWND, i32, i32)]) {
    for &(h, x, y) in moves {
        move_window(h, x, y);
    }
}

/// The windows in this order, top first, above everything of their level.
pub fn stack_topmost(top_first: &[HWND]) {
    for &h in top_first.iter().rev() {
        reassert_topmost(h);
    }
}

/// On top again, if it shows: ordering a hidden window would show it.
pub fn reassert_topmost(h: HWND) {
    if let Some(w) = ns_window(h).filter(|w| w.isVisible()) {
        w.orderFrontRegardless();
    }
}

/// Our windows above `h`, the nearest first.
pub fn above(h: HWND) -> Vec<HWND> {
    if headless() {
        return Vec::new();
    }
    let app = NSApplication::sharedApplication(mtm());
    let order = NSWindow::windowNumbersWithOptions(NSWindowNumberListOptions(0), mtm());
    let mut over: Vec<HWND> = order
        .iter()
        .flat_map(|all| all.iter())
        .filter_map(|n| app.windowWithWindowNumber(n.integerValue()))
        .map(|w| hwnd(&w))
        .take_while(|&o| o != h)
        .collect();
    over.reverse();
    over
}

// ---- the pointer and the keys -----------------------------------------------

fn to_pixel(p: NSPoint) -> (i32, i32) {
    calc::pixel(p.x, p.y, scale(), tall())
}

/// Where the pointer is, in screen pixels. Read only.
pub fn cursor_now() -> Option<(i32, i32)> {
    Some(to_pixel(NSEvent::mouseLocation()))
}

/// Where the pointer was when the event being handled was made: a press
/// seen late, the pointer on since, is still at its own place here.
pub fn message_pos() -> (i32, i32) {
    if headless() {
        return (0, 0);
    }
    let event = NSApplication::sharedApplication(mtm()).currentEvent();
    let at = event.and_then(|e| {
        let w = e.window(mtm())?;
        Some(w.convertPointToScreen(e.locationInWindow()))
    });
    to_pixel(at.unwrap_or_else(NSEvent::mouseLocation))
}

const SESSION: CGEventSourceStateID = CGEventSourceStateID::CombinedSessionState;

/// How long ago, in ms, the user last pressed a key or moved the mouse,
/// anywhere in the session.
pub fn idle_ms() -> Option<i64> {
    // kCGAnyInputEventType
    let any = CGEventType(u32::MAX);
    let secs = CGEventSource::seconds_since_last_event_type(SESSION, any);
    (secs.is_finite() && secs >= 0.0).then_some((secs * 1000.0) as i64)
}

fn presses(of: CGEventType) -> u32 {
    CGEventSource::counter_for_event_type(SESSION, of)
}

/// The left button: held now, and pressed since the last read, from the
/// session's count of presses.
pub fn left_button() -> (bool, bool) {
    let now = presses(CGEventType::LeftMouseDown);
    let was = LEFT_PRESSES.replace(Some(now));
    (
        NSEvent::pressedMouseButtons() & 1 != 0,
        was.is_some_and(|w| w != now),
    )
}

/// Any mouse button held now. Read only.
pub fn any_button() -> bool {
    NSEvent::pressedMouseButtons() & 7 != 0
}

/// Any mouse button: held now, and pressed since the last read.
pub fn buttons() -> (bool, bool) {
    let now = [
        CGEventType::LeftMouseDown,
        CGEventType::RightMouseDown,
        CGEventType::OtherMouseDown,
    ]
    .map(presses);
    let was = PRESSES.replace(Some(now));
    (any_button(), was.is_some_and(|w| w != now))
}

/// The key `vk`, a Windows code, held now. Read only.
pub fn key_down(vk: u16) -> bool {
    calc::key_code(vk).is_some_and(|k| CGEventSource::key_state(SESSION, k))
}

/// Esc held now.
pub fn escape_down() -> bool {
    key_down(0x1B)
}

// ---- the system's looks, and the clock -----------------------------------------

/// The Mac's dark appearance. Read only.
pub fn system_dark() -> bool {
    let style =
        NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("AppleInterfaceStyle"));
    style.is_some_and(|s| s.to_string() == "Dark")
}

/// Settings' Animations as App last wore it: 0 on, 1 off, 2 the system's.
static ANIMATIONS: AtomicU8 = AtomicU8::new(0);

/// Settings' Animations worn: `on`, `off` or `windows`, which here is the
/// Mac's own; any other is on.
pub fn set_animations(word: &str) {
    let v = match word {
        "off" => 1,
        "windows" => 2,
        _ => 0,
    };
    ANIMATIONS.store(v, Relaxed);
}

/// Whether the overlay moves: Settings' Animations, or the Mac's Reduce
/// motion.
pub fn animations_on() -> bool {
    match ANIMATIONS.load(Relaxed) {
        1 => false,
        2 => !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion(),
        _ => true,
    }
}

pub fn rect_text(r: RECT) -> String {
    format!(
        "{},{} {}x{}",
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top
    )
}

fn local_time() -> libc::tm {
    // SAFETY: localtime_r fills the tm it is given; all zero is a valid one
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut t);
        t
    }
}

pub fn local_hms() -> String {
    let t = local_time();
    format!("{:02}:{:02}:{:02}", t.tm_hour, t.tm_min, t.tm_sec)
}

/// The local day and time, `2026-12-17 21:50:03` (selflog::said).
pub fn local_stamp() -> String {
    let t = local_time();
    format!(
        "{:04}-{:02}-{:02} {}",
        t.tm_year + 1900,
        t.tm_mon + 1,
        t.tm_mday,
        local_hms()
    )
}
