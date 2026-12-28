// The queue's column beside the panel: the console process, which the host
// starts and stops as the panel says. The panel owns whether it is open
// (overlay-state.json's `queue`), says so to the host as it changes, and
// keeps the column's window flush beside itself. The column is up only while
// the panel is shown, and not folded to Panel view's strip.

use super::{App, QUESTS};
use crate::controls;
use crate::model::Rect;
use crate::win32;

/// The column's least height, logical px, in Panel view and in Character
/// view.
const FLOOR: f64 = 160.0;
const FLOOR_HUD: f64 = 320.0;
/// Its width until it has a window to measure, logical px: the console's own
/// default (console-state.json's `dockW`).
const WIDTH: f64 = 400.0;

/// What the panel keeps of its column, beside `st.queue`.
#[derive(Default)]
pub(super) struct Column {
    /// the host was last told it is up: queue_sync speaks on a change only
    told: bool,
    /// a console left showing has been looked for (App::queue_stray)
    looked: bool,
    /// overlay-ui.json's `queueAt`: where the console places its first show,
    /// [edge x, y, height, 1 for left of the edge], screen px
    pub(super) at: Option<[i32; 4]>,
    /// the window it was last put at, and where: not put there twice
    put: Option<(isize, Rect)>,
    /// a test's (and a driven run's) foreground window, in the real one's
    /// place
    pub(super) front: Option<isize>,
}

/// Where the column goes: its corner and height, screen pixels, and whether
/// that is left of what it stands by.
#[derive(Debug, PartialEq)]
pub(super) struct Dock {
    pub x: i32,
    pub y: i32,
    pub h: i32,
    pub left: bool,
}

/// A column `width` wide beside `anchor`, on the side with more room in
/// `work`: flush with it, its top and height the anchor's, never under
/// `floor`. Kept inside the work area: with room on neither side it lies over
/// the anchor, and near the foot it moves up to keep its height.
pub(super) fn dock(anchor: Rect, width: i32, work: Rect, floor: i32) -> Dock {
    // where it does not fit the roomier side, it fits the other still less
    let left = anchor.x - work.x >= work.right() - anchor.right();
    let x = if left {
        anchor.x - width
    } else {
        anchor.right()
    };
    let h = anchor.h.max(floor).min(work.h);
    Dock {
        x: x.min(work.right() - width).max(work.x),
        y: anchor.y.min(work.bottom() - h).max(work.y),
        h,
        left,
    }
}

/// The work area `by` is in now: `last`, the one the panel read, while its
/// middle is still there, else that of the monitor under it (`at`). The last
/// one read lags a drag onto another monitor.
fn work_for(by: Rect, last: Rect, at: impl FnOnce(i32, i32) -> Rect) -> Rect {
    let (x, y) = (by.x + by.w / 2, by.y + by.h / 2);
    let inside = (last.x..last.right()).contains(&x) && (last.y..last.bottom()).contains(&y);
    if inside { last } else { at(x, y) }
}

impl App {
    /// Whether the column is up: open, the panel shown and not the strip.
    pub(super) fn queue_up(&self) -> bool {
        self.st.queue && self.shown && !self.strip()
    }

    /// The column's state for the bar's button.
    pub(super) fn queue_mark(&self) -> controls::Queue {
        controls::Queue {
            open: self.queue_up(),
            left: self.queue_dock(0).0.left,
        }
    }

    /// The column's place, `width` wide, and what it stands by: the panel;
    /// in Character view the quest window, or with none up the work area's
    /// top right corner.
    fn queue_dock(&self, width: i32) -> (Dock, Rect) {
        let quests = self.hud_shown && self.visible[QUESTS];
        // the corner with no quest window is that of the stage's monitor
        let by = if quests {
            self.win_rect(QUESTS)
        } else {
            self.rect
        };
        let work = work_for(by, super::rect_of(self.work), |x, y| {
            super::rect_of(win32::monitor_at(x, y).0)
        });
        let (anchor, floor) = if !self.hud_shown {
            (self.rect, FLOOR)
        } else if quests {
            (by, FLOOR_HUD)
        } else {
            (Rect::new(work.right(), work.y, 0, 0), FLOOR_HUD)
        };
        let floor = (floor * self.base_px()).round() as i32;
        (dock(anchor, width, work, floor), anchor)
    }

    /// The column's window put beside the panel, moved only when its place
    /// there changed, and that place said in overlay-ui.json at once. Every
    /// layout runs it, so the column follows a drag.
    pub(super) fn queue_place(&mut self) {
        let up = self.queue_up();
        let window = up
            .then(|| win32::other_window(self.host.console_win))
            .flatten();
        // none to move: a window that comes back is put anew
        if window.is_none() {
            self.column.put = None;
        }
        let at = up.then(|| {
            let width = window.map_or((WIDTH * self.base_px()).round() as i32, |(_, r)| {
                r.right - r.left
            });
            let (d, anchor) = self.queue_dock(width);
            if let Some((hwnd, _)) = window {
                let to = Rect::new(d.x, d.y, width, d.h);
                let put = Some((self.host.console_win, to));
                if self.column.put != put {
                    win32::put_other(hwnd, to.x, to.y, to.w, to.h);
                    self.column.put = put;
                }
            }
            let edge = if d.left { anchor.x } else { anchor.right() };
            [edge, d.y, d.h, i32::from(d.left)]
        });
        if at != self.column.at {
            self.column.at = at;
            self.write_ui(true);
        }
    }

    /// The host told as the column comes and goes with the panel: a hide, a
    /// fold to the strip and a full screen take it, and their end brings it back without
    /// the keyboard, as a start does with it remembered open.
    pub(super) fn queue_sync(&mut self) {
        let up = self.queue_up();
        if up == self.column.told {
            return;
        }
        self.column.told = up;
        // `queueAt` first: the console places its first show by it
        self.queue_place();
        self.cmd(if up { "queue-quiet" } else { "queue-hide" });
    }

    /// Once, after the first snapshot's show: a console showing that this
    /// panel will not have up is told back. A panel started again alone finds
    /// the last one's still there.
    pub(super) fn queue_stray(&mut self) {
        if std::mem::replace(&mut self.column.looked, true) {
            return;
        }
        if self.host.console_win != 0 && !self.queue_up() {
            self.cmd("queue-hide");
        }
    }

    /// The queue opened, or brought forward, by the user: the panel unhidden,
    /// and unfolded off the strip for it, the keyboard its own, and at the
    /// chat of `session` where one is given the first message waiting for it
    /// picked.
    pub(super) fn queue_open(&mut self, session: Option<&str>) {
        // closed while the panel comes back, so its return says nothing:
        // the `queue-show` below is the one word
        self.st.queue = false;
        if self.st.hidden || self.full_hidden {
            self.set_hidden(false);
        }
        if self.strip() {
            self.set_collapsed(false);
        }
        self.st.queue = true;
        self.save_place();
        // up now, or by the next tick (a host's command read before the
        // first show): no `queue-quiet` is owed after this
        self.column.told = self.shown || self.want_shown();
        // the button filled and `queueAt` said before the console is asked
        self.redraw();
        self.queue_place();
        // the host starts the window, which takes the keyboard only by this
        // panel's leave
        self.grant_host();
        match session {
            Some(id) => self.cmd(&format!("queue-show {id}")),
            None => self.cmd("queue-show"),
        }
    }

    /// The queue closed. The host is told even with nothing up: a console
    /// asking to close (Alt+F4) stays until it is told back.
    pub(super) fn queue_close(&mut self) {
        self.st.queue = false;
        self.save_place();
        self.column.told = false;
        self.redraw();
        self.queue_place();
        self.cmd("queue-hide");
    }

    /// The bar's button.
    pub(super) fn queue_toggle(&mut self) {
        if self.queue_up() {
            self.queue_close();
        } else {
            self.queue_open(None);
        }
    }

    /// The console's hotkey: up and in front it closes, up behind another
    /// window it comes forward, closed it opens.
    pub(super) fn queue_key(&mut self) {
        if self.queue_up() && self.queue_in_front() {
            self.queue_close();
        } else {
            self.queue_open(None);
        }
    }

    /// The column has the foreground. A driven run looks at no real window.
    fn queue_in_front(&self) -> bool {
        let front = match self.column.front {
            Some(w) => w,
            None if self.drive.is_some() => 0,
            None => win32::foreground().0 as isize,
        };
        self.host.console_win != 0 && front == self.host.console_win
    }
}

#[cfg(test)]
mod tests {
    use super::super::{App, test_app};
    use super::*;
    use crate::win32::RECT;
    use serde_json::json;

    const WORK: Rect = Rect::new(0, 0, 1920, 1040);

    fn at(x: i32, y: i32, h: i32, left: bool) -> Dock {
        Dock { x, y, h, left }
    }

    /// The usual top-right panel has the column on its left, flush and as
    /// tall; a panel at the left has it on its right.
    #[test]
    fn the_column_takes_the_side_with_more_room() {
        let right = Rect::new(1540, 20, 360, 600);
        assert_eq!(dock(right, 400, WORK, 160), at(1140, 20, 600, true));
        let left = Rect::new(20, 100, 360, 600);
        assert_eq!(dock(left, 400, WORK, 160), at(380, 100, 600, false));
        // no room at all on one side
        let edge = Rect::new(1560, 0, 360, 600);
        assert_eq!(dock(edge, 400, WORK, 160), at(1160, 0, 600, true));
        let edge = Rect::new(0, 0, 360, 600);
        assert_eq!(dock(edge, 400, WORK, 160), at(360, 0, 600, false));
        // a second screen left of the main one
        let other = Rect::new(-1920, 0, 1920, 1040);
        let p = Rect::new(-380, 20, 360, 600);
        assert_eq!(dock(p, 400, other, 160), at(-780, 20, 600, true));
    }

    #[test]
    fn a_column_with_room_on_neither_side_is_held_inside_the_work_area() {
        let narrow = Rect::new(0, 0, 600, 800);
        let p = Rect::new(200, 0, 360, 300);
        assert_eq!(dock(p, 400, narrow, 160), at(0, 0, 300, true));
        let p = Rect::new(20, 0, 360, 300);
        assert_eq!(dock(p, 400, narrow, 160), at(200, 0, 300, false));
    }

    /// A short panel leaves the column its floor; near the screen's foot it
    /// moves up to keep it, and it is never taller than the work area.
    #[test]
    fn the_column_keeps_its_floor_inside_the_work_area() {
        let short = Rect::new(1540, 20, 360, 40);
        assert_eq!(dock(short, 400, WORK, 160), at(1140, 20, 160, true));
        let low = Rect::new(1540, 960, 360, 40);
        assert_eq!(dock(low, 400, WORK, 160), at(1140, 880, 160, true));
        let tall = Rect::new(1540, 100, 360, 2000);
        assert_eq!(dock(tall, 400, WORK, 160), at(1140, 0, 1040, true));
        // Character view with no quest window: the top right corner
        let corner = Rect::new(1920, 0, 0, 0);
        assert_eq!(dock(corner, 400, WORK, 320), at(1520, 0, 320, true));
    }

    /// The verbs the panel has sent so far.
    fn sent(a: &App) -> Vec<String> {
        std::fs::read_to_string(a.data.join("overlay-cmd"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split_once(' ').unwrap().1.to_string())
            .collect()
    }

    /// The verbs sent since the last call.
    fn took(a: &App) -> Vec<String> {
        let got = sent(a);
        let _ = std::fs::remove_file(a.data.join("overlay-cmd"));
        got
    }

    /// A panel shown at the top right of a 1920 x 1040 work area.
    fn shown(name: &str) -> App {
        let mut a = test_app(name);
        a.shown = true;
        a.work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        a.rect = Rect::new(1540, 20, 360, 600);
        a
    }

    fn saved(a: &App) -> bool {
        super::super::read_json(&a.data.join("overlay-state.json"))["queue"] == json!(true)
    }

    fn queue_at(a: &App) -> serde_json::Value {
        super::super::read_json(&a.data.join("overlay-ui.json"))["queueAt"].clone()
    }

    #[test]
    fn a_hide_a_fold_and_a_full_screen_take_the_column_and_bring_it_back() {
        let mut a = shown("queue-edges");
        a.queue_sync();
        assert!(took(&a).is_empty(), "closed: nothing to say");
        a.st.queue = true;
        a.queue_sync();
        a.queue_sync();
        assert_eq!(took(&a), ["queue-quiet"], "once an edge");
        // hidden by hand
        a.set_hidden(true);
        assert_eq!(took(&a), ["queue-hide"]);
        assert!(a.st.queue, "still open: it comes back with the panel");
        a.shown = true;
        a.queue_sync();
        assert_eq!(took(&a), ["queue-quiet"]);
        // folded to Panel view's strip
        a.st.disguise = Some(0);
        a.set_collapsed(true);
        assert_eq!(took(&a), ["queue-hide"]);
        a.set_collapsed(false);
        assert_eq!(took(&a), ["queue-quiet"]);
        // folded in Character view: only its quest list, so the column stays
        a.st.disguise = None;
        a.set_collapsed(true);
        assert!(took(&a).is_empty());
        // folded, a switch of the view takes it and brings it back
        a.disguise("on");
        assert_eq!(took(&a), ["queue-hide"]);
        a.disguise("off");
        assert_eq!(took(&a), ["queue-quiet"]);
        a.set_collapsed(false);
        assert!(took(&a).is_empty());
        // a full screen
        a.drive = Some(a.data.join("drive"));
        a.fake_full = Some(2);
        a.full_screen();
        a.sync_shown();
        assert_eq!(took(&a), ["queue-hide"]);
        a.fake_full = Some(5);
        a.full_screen();
        a.shown = true;
        a.queue_sync();
        assert_eq!(took(&a), ["queue-quiet"]);
    }

    /// Open is remembered: a panel started again brings the column up with
    /// its first show, without the keyboard.
    #[test]
    fn a_restart_brings_a_remembered_column_back_quietly() {
        let mut a = shown("queue-restart");
        a.queue_open(None);
        assert!(saved(&a));
        took(&a);
        let scenes = (0..super::super::COUNT)
            .map(|_| crate::scene::golden::scene().0)
            .collect();
        let mut b = App::new(a.data.clone(), 0, scenes);
        assert!(b.st.queue);
        assert!(took(&b).is_empty(), "not before the panel shows");
        b.shown = true;
        b.queue_sync();
        assert_eq!(took(&b), ["queue-quiet"]);
    }

    #[test]
    fn the_bars_button_opens_the_column_and_closes_it() {
        let mut a = shown("queue-toggle");
        assert!(!a.queue_mark().open);
        a.press_part("max");
        assert_eq!(took(&a), ["queue-show"]);
        assert!(a.st.queue && saved(&a) && a.queue_mark().open);
        a.queue_sync();
        assert!(took(&a).is_empty(), "the show was the edge");
        a.press_part("max");
        assert_eq!(took(&a), ["queue-hide"]);
        assert!(!a.st.queue && !saved(&a) && !a.queue_mark().open);
    }

    /// The hotkey opens a closed column, brings forward one behind another
    /// window and closes the one in front.
    #[test]
    fn the_hotkey_closes_only_a_column_in_front() {
        let mut a = shown("queue-key");
        a.host.console_win = 77;
        a.column.front = Some(77);
        a.act("queue key", false);
        assert_eq!(took(&a), ["queue-show"], "closed: opened, front or not");
        a.column.front = Some(5);
        a.act("queue key", false);
        assert_eq!(took(&a), ["queue-show"], "behind: brought forward");
        assert!(a.st.queue);
        a.column.front = Some(77);
        a.act("queue key", true);
        assert_eq!(took(&a), ["queue-hide"]);
        assert!(!a.st.queue);
        // a driven run with no stand-in sees no front at all
        a.st.queue = true;
        a.column.front = None;
        a.drive = Some(a.data.join("drive"));
        a.act("queue key", false);
        assert_eq!(took(&a), ["queue-show"]);
    }

    /// `queue on` unhides and unfolds the panel for the column and says one
    /// word; `queue off` closes it, and is answered even with nothing up.
    #[test]
    fn the_hosts_queue_commands_open_and_close_the_column() {
        let mut a = shown("queue-host");
        a.shown = false;
        a.st.hidden = true;
        a.st.disguise = Some(0);
        a.st.collapsed = true;
        a.act("queue on", true);
        assert!(!a.st.hidden && !a.st.collapsed && a.st.queue);
        assert_eq!(took(&a), ["queue-show"]);
        a.act("queue off", true);
        assert!(!a.st.queue);
        assert_eq!(took(&a), ["queue-hide"]);
        a.act("queue off", true);
        assert_eq!(took(&a), ["queue-hide"]);
        // Character view folded has the panel up: the fold stays
        a.st.disguise = None;
        a.st.collapsed = true;
        a.act("queue on", true);
        assert!(a.st.collapsed && a.st.queue);
        assert_eq!(took(&a), ["queue-show"]);
    }

    /// While the panel is closing by hand the host takes the close back: the
    /// panel's own asks go to it as the console's verbs. A column gone then
    /// is still closed.
    #[test]
    fn a_closing_panel_asks_the_host_to_take_the_close_back() {
        let mut a = shown("queue-closing");
        a.host.closing = true;
        a.act("queue on", false);
        a.act("queue toggle", false);
        a.act("queue key", false);
        assert_eq!(took(&a), ["console", "console", "console-key"]);
        assert!(!a.st.queue, "the host's `queue on` opens it");
        a.act("queue on", true);
        assert!(took(&a).is_empty());
        a.st.queue = true;
        a.act("queue off", true);
        assert!(!a.st.queue);
    }

    /// Dragged onto another monitor, the column is kept in that one's work
    /// area though the panel has not read it yet.
    #[test]
    fn the_column_is_kept_in_the_work_area_the_anchor_is_in_now() {
        let right = Rect::new(1920, 0, 2560, 1400);
        let here = Rect::new(1540, 20, 360, 600);
        let asked = work_for(here, WORK, |_, _| unreachable!("still on it"));
        assert_eq!(asked, WORK);
        // its middle over the edge: the monitor there, asked at that point
        let there = Rect::new(1800, 700, 360, 600);
        let got = work_for(there, WORK, |x, y| {
            assert_eq!((x, y), (1980, 1000));
            right
        });
        assert_eq!(got, right);
        // beside the panel there, not held back on the first monitor
        assert_eq!(dock(there, 400, got, 160), at(2160, 700, 600, false));
    }

    /// A panel started again alone: the last one's console still shows. Told
    /// back once, unless the column is wanted here.
    #[test]
    fn a_console_left_showing_is_told_back_once() {
        let mut a = shown("queue-stray");
        a.host.console_win = 77;
        a.queue_stray();
        a.queue_stray();
        assert_eq!(took(&a), ["queue-hide"]);
        // open but folded to the strip: not wanted now, and the unfold brings
        // it back
        let mut a = shown("queue-stray-folded");
        a.st.disguise = Some(0);
        a.st.queue = true;
        a.st.collapsed = true;
        a.host.console_win = 77;
        a.queue_stray();
        assert_eq!(took(&a), ["queue-hide"]);
        // wanted, or none showing: nothing
        let mut a = shown("queue-stray-wanted");
        a.st.queue = true;
        a.host.console_win = 77;
        a.queue_stray();
        a.column.looked = false;
        a.st.queue = false;
        a.host.console_win = 0;
        a.queue_stray();
        assert!(took(&a).is_empty());
    }

    /// The host reports nothing for the end a fold asked for, so what the
    /// panel then takes leaves the column open: a snapshot with the console
    /// gone and no `queue off`.
    #[test]
    fn a_fold_keeps_the_column_open_while_the_console_goes() {
        let mut a = shown("queue-fold-gone");
        a.st.disguise = Some(0);
        a.st.queue = true;
        a.queue_sync();
        a.set_collapsed(true);
        took(&a);
        let snap = json!({ "schema": 1, "at": crate::ui::epoch_ms(),
            "ui": { "console": false, "consoleWin": 0 }, "commands": [] });
        let bytes = serde_json::to_vec(&snap).unwrap();
        assert!(a.hold.take(Some(&bytes), std::time::Instant::now()));
        a.taken(std::time::Instant::now());
        assert!(a.st.queue && saved(&a));
        assert!(took(&a).is_empty());
    }

    #[test]
    fn the_queues_place_is_said_beside_the_panel_or_the_quests() {
        let mut a = shown("queue-at");
        a.queue_open(None);
        assert_eq!(queue_at(&a), json!([1540, 20, 600, 1]));
        // a drag to the left of the screen: the other side
        a.rect = Rect::new(20, 900, 360, 40);
        a.queue_place();
        assert_eq!(queue_at(&a), json!([380, 880, 160, 0]));
        assert!(!a.queue_mark().left, "the button's line is on that side");
        a.hud_shown = true;
        a.queue_place();
        assert_eq!(queue_at(&a), json!([1920, 0, 320, 1]), "no quest window");
        a.visible[QUESTS] = true;
        a.pos[QUESTS] = (1600, 0);
        a.sizes[QUESTS] = (320, 500);
        a.queue_place();
        assert_eq!(queue_at(&a), json!([1600, 0, 500, 1]));
        a.queue_close();
        assert_eq!(queue_at(&a), json!(null));
    }
}
