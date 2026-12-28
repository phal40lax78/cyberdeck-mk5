// The Mac twin of tooltip.rs: a borderless panel of our own with a label,
// since AppKit's tooltips belong to a view under the pointer and cannot be
// shown where and when app.rs says. What differs on a Mac: the panel's look
// is a plain box in the system's window and label colours (AppKit gives no
// tooltip colour), and `owner` is not needed.

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSFont, NSPanel, NSStatusWindowLevel, NSTextField,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

pub use crate::tipplace::{WIDTH, beside_menu};
use crate::win32::{self, HWND};

/// Round the text, points.
const PAD: f64 = 4.0;

pub struct Tip {
    panel: Retained<NSPanel>,
    label: Retained<NSTextField>,
    shown: Option<(String, i32, i32)>,
}

impl Tip {
    /// One hidden panel; App makes it on the main thread. None off it, as
    /// in a test.
    pub fn new(_owner: HWND) -> Option<Tip> {
        let mtm = MainThreadMarker::new()?;
        // non-activating, so showing it takes no focus from the app in front
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(10.0, 10.0)),
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            true,
        );
        // ours to free: the Retained would else be released twice
        unsafe { panel.setReleasedWhenClosed(false) };
        // a panel hides while its app is not the active one, as ours never is
        panel.setHidesOnDeactivate(false);
        panel.setIgnoresMouseEvents(true);
        // over the menu's level
        panel.setLevel(NSStatusWindowLevel + 3);
        panel.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        panel.setBackgroundColor(Some(&NSColor::windowBackgroundColor()));
        let label = NSTextField::wrappingLabelWithString(&NSString::from_str(""), mtm);
        label.setSelectable(false);
        label.setFont(Some(&NSFont::toolTipsFontOfSize(0.0)));
        panel.contentView()?.addSubview(&label);
        Some(Tip {
            panel,
            label,
            shown: None,
        })
    }

    /// `text` with its top left at (x, y), screen pixels, over every window
    /// of ours, the menu's included.
    pub fn show(&mut self, text: &str, x: i32, y: i32) {
        if self
            .shown
            .as_ref()
            .is_some_and(|(t, sx, sy)| t == text && *sx == x && *sy == y)
        {
            return;
        }
        let wrap = WIDTH as f64 / win32::scale();
        self.label.setStringValue(&NSString::from_str(text));
        self.label.setPreferredMaxLayoutWidth(wrap);
        let size = self.label.sizeThatFits(NSSize::new(wrap, 10_000.0));
        let (w, h) = (size.width.ceil(), size.height.ceil());
        self.panel
            .setContentSize(NSSize::new(w + 2.0 * PAD, h + 2.0 * PAD));
        self.label
            .setFrame(NSRect::new(NSPoint::new(PAD, PAD), NSSize::new(w, h)));
        self.panel.setFrameTopLeftPoint(win32::to_points(x, y));
        self.panel.orderFrontRegardless();
        self.shown = Some((text.to_string(), x, y));
    }

    pub fn hide(&mut self) {
        if self.shown.take().is_some() {
            self.panel.orderOut(None);
        }
    }

    /// What it shows now, if anything.
    pub fn text(&self) -> Option<&str> {
        self.shown.as_ref().map(|(t, _, _)| t.as_str())
    }
}

impl Drop for Tip {
    fn drop(&mut self) {
        self.panel.close();
    }
}
