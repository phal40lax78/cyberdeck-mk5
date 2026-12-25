// The menu (menu.rs) on windows of its own, one a level (app.rs's MENU
// on): opened at the pointer by the gear's click, a right click on the
// panel, its bar or the HUD, and the tray icon's right click, the panel
// shown or not. Its items are taken as it opens (App::menu) and kept: a
// pick's verb answers for what the menu showed. Not modal: the panel's
// timers, the mascot's included, run on while it is open.
//
// The pointer lights the row it is on (each row a hit of its level's
// window); resting on a submenu's head opens the submenu beside it, and
// resting on another row of that level shuts it. A click on an item picks
// it (App::menu_pick) and shuts the menu; one on a head opens its submenu;
// a greyed item or a separator takes none. The keys - the arrows, Home,
// End, Enter, Esc - go to the deepest level open. An item's tip shows once
// the pointer rests on it, as the bar's buttons' do (App::want_tip).
//
// To take the keys, and to hear a click elsewhere as its focus going, the
// top level's window takes the foreground as the menu opens - the user's
// own click asked for the menu - not under CHATQ_NOFRONT, the tests'. Every
// level keeps WS_EX_NOACTIVATE, so a click on a submenu leaves the top
// level the focus. A press that starts outside every level, polled with
// the pointer (App::hover), shuts it too, the keyless way; so do the panel
// hiding, the view switching and a screen change.
//
// The same windows carry a row's menu (trayicon::row_menu), opened under the
// grey block of a row swiped open (App::open_row_menu). It lives with its
// row: shut by whatever shuts a menu, it springs the row back; the row shut
// or gone (the poll sees it), it shuts; a press on the row's own rect is not
// a press outside - the bin, the dots and the tile answer it themselves.

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use slint::TimerMode;
use slint::winit_030::{EventResult, winit};

use super::{App, COUNT, MENU, NAMES, rect_of, with_app};
use crate::look::{self, Look};
use crate::menu::{self, Key};
use crate::model::{Rect, eq, row_task};
use crate::trayicon::{self, Item};
use crate::{scene, selflog, tooltip, win32};

/// A row rested on this long: a head's submenu opens, another's shuts.
const OPEN_REST: Duration = Duration::from_millis(300);
/// The menu shut by a press outside this long ago: an open from the same
/// click - its release on the gear, a right click's - is not taken, so a
/// click on the gear shuts the menu as a second click on it would.
const SHUT_SWALLOW: Duration = Duration::from_millis(500);

/// The menu open: its look, fixed as it opened, the pointer it opened at,
/// its levels, the top first.
pub(super) struct Popup {
    look: &'static Look,
    at: Rect,
    /// the key of the open row it is the menu of (a row's, not the tray's)
    row: Option<String>,
    levels: Vec<Level>,
    /// a button held at the last look: only a press that starts outside
    /// shuts it, not the one that opened it, still held
    held: bool,
    /// the row the pointer rests on: its level and its index
    rest: Option<(usize, usize)>,
}

struct Level {
    items: Vec<Item>,
    lit: Option<usize>,
    /// the row of the level above that it opened from
    head: Option<usize>,
    /// its rows in its units, and its scale as it was placed
    rows: Vec<[f64; 4]>,
    scale: f64,
}

impl Level {
    fn new(items: Vec<Item>, lit: Option<usize>, head: Option<usize>) -> Level {
        Level {
            items,
            lit,
            head,
            rows: Vec::new(),
            scale: 1.0,
        }
    }
}

/// A menu window's own event: the focus going shuts the menu, unless to
/// another of its levels; the keys go to the menu.
pub(super) fn window_event(event: &winit::event::WindowEvent) -> EventResult {
    match event {
        winit::event::WindowEvent::Focused(false) => {
            // once the activation is over, so the foreground says where
            // it went
            slint::Timer::single_shot(Duration::ZERO, || with_app(|a| a.menu_focus_lost()));
        }
        winit::event::WindowEvent::KeyboardInput { event, .. } => {
            if let Some(k) = menu::key(event) {
                with_app(move |a| a.menu_key(k));
                return EventResult::PreventDefault;
            }
        }
        _ => {}
    }
    EventResult::Propagate
}

/// Whether a button went down since the last look: held now and not
/// before, or pressed and let go between two looks (`since`, the low bit
/// of the key state). The old held-only look missed a real click, which is
/// often up again within the 120 ms poll, and left the menu open.
fn press_began(held: bool, down: bool, since: bool) -> bool {
    since || down && !held
}

impl App {
    /// The menu at the pointer, built from the state now, `tray` for the tray
    /// icon's; shut instead
    /// while it is open, and not opened by the click whose press shut it.
    pub(super) fn open_menu(&mut self, tray: bool) {
        if !self.started {
            return;
        }
        let at = self.cursor().unwrap_or((0, 0));
        let items = self.menu(tray);
        self.open_menu_at(Rect::new(at.0, at.1, 0, 0), items, None);
    }

    /// `items` as the menu under `at`, screen pixels - the pointer, a rect
    /// of no size, or the grey block of the open row of `row`; shut instead
    /// while it is open, and not opened by the click whose press shut it.
    /// The windows are put up only once they exist (`started`: a row's menu
    /// needs a panel shown, so it always has them; the tests' have none).
    pub(super) fn open_menu_at(&mut self, at: Rect, items: Vec<Item>, row: Option<String>) {
        if self.popup.is_some() {
            self.close_menu("opened again");
            return;
        }
        if self
            .menu_shut
            .take()
            .is_some_and(|t| t.elapsed() < SHUT_SWALLOW)
        {
            return;
        }
        self.hide_tip();
        self.hide_chip();
        // Character view's in the HUD's own look, whatever the theme (a
        // row's menu is Panel view's: the theme's look)
        let look = if self.hud_on() {
            look::hud_card()
        } else {
            self.look()
        };
        let by_row = row.is_some();
        // the opening click is not a press outside: its low bit is spent
        win32::buttons();
        self.popup = Some(Popup {
            look,
            at,
            row,
            levels: vec![Level::new(items, None, None)],
            held: true,
            rest: None,
        });
        if self.started {
            self.place_level(0);
            self.stack();
        }
        selflog::line(if by_row {
            "ui: row menu open"
        } else {
            "ui: menu open"
        });
        if self.started && std::env::var_os("CHATQ_NOFRONT").is_none() {
            // the user's own click on the gear, the panel, the tray icon or a
            // row's dots opened the menu; without the front Windows sends it no
            // keys and no focus loss
            crate::kit::sys::to_front(self.h(MENU));
        }
    }

    /// The menu of the open row of `key`, under its grey block `at` (screen
    /// pixels), the row staying open under it. Shut, however it shuts, it
    /// springs the row back (App::close_menu).
    pub(super) fn open_row_menu(&mut self, key: &str, at: Rect) {
        if let Some(row) = self.row_of(key).cloned() {
            let mut items = trayicon::row_menu(&row);
            // a chat's: after Open, where its folder has a window to ask
            if !row_task(&row) && self.window_on(&row).is_some() {
                let at = items.iter().position(|i| i.name == "row-open");
                items.insert(at.map_or(items.len(), |i| i + 1), trayicon::queue_item(key));
            }
            self.open_menu_at(at, items, Some(key.to_string()));
        }
    }

    /// The menu shut, every level, and why in the log. A row's menu springs
    /// its row back with it, whatever shut it - Esc, a press elsewhere, the
    /// focus going, the dots again, a pick - unless another row opened
    /// meanwhile.
    pub(super) fn close_menu(&mut self, why: &str) {
        let row = self.popup.as_ref().and_then(|p| p.row.clone());
        if self.popup.is_some() {
            selflog::line(&format!("ui: menu shut: {why}"));
        }
        self.close_from(0);
        if let Some(key) = row
            && self.swipe_open.as_ref().is_some_and(|o| eq(&o.key, &key))
        {
            self.close_open();
        }
    }

    /// A row's menu is up (not the tray's).
    pub(super) fn row_menu_up(&self) -> bool {
        self.popup.as_ref().is_some_and(|p| p.row.is_some())
    }

    /// The top level's items as it shows them, for the drive; None with the
    /// menu shut.
    pub(super) fn menu_shown(&self) -> Option<Vec<Item>> {
        self.popup
            .as_ref()
            .and_then(|p| p.levels.first())
            .map(|l| l.items.clone())
    }

    /// The levels from `k` down shut; from the top, the menu.
    fn close_from(&mut self, k: usize) {
        let Some(n) = self.popup.as_ref().map(|p| p.levels.len()) else {
            return;
        };
        for j in k..n {
            self.set_visible(MENU + j, false);
        }
        if k == 0 {
            self.popup = None;
            self.menu_timer.stop();
            self.hide_tip();
        } else if let Some(p) = self.popup.as_mut() {
            p.levels.truncate(k);
        }
    }

    /// Level `k` drawn and put on its window: the top at the pointer, a
    /// submenu beside its head, each on the screen it opens on, at that
    /// screen's scale.
    fn place_level(&mut self, k: usize) {
        let Some(p) = self.popup.as_ref() else {
            return;
        };
        let lv = &p.levels[k];
        let b = menu::build(&lv.items, p.look, lv.lit, &self.m);
        let (point, beside) = match lv.head {
            Some(r) if k > 0 => {
                let up = &p.levels[k - 1];
                let parent = self.win_rect(MENU + k - 1);
                let y = parent.y + (up.rows[r][1] * up.scale).round() as i32;
                let inset = (menu::INSET * up.scale).round() as i32;
                ((parent.right(), y), Some((parent, y, inset)))
            }
            _ => ((p.at.x, p.at.bottom()), None),
        };
        let (work, dpi) = win32::monitor_at(point.0, point.1);
        let (work, sc) = (rect_of(work), f64::from(dpi) / 96.0);
        let size = ((b.w * sc).ceil() as i32, (b.h * sc).ceil() as i32);
        let to = match beside {
            Some((parent, y, inset)) => menu::place_sub(parent, y, inset, size, work),
            None => menu::place_at(p.at, size, work),
        };
        let i = MENU + k;
        // where first, then the size: the window takes the scale of the
        // screen it lands on (App::menu_rescale)
        win32::move_window(self.h(i), to.0, to.1);
        self.pos[i] = to;
        self.size_px(i, size.0, size.1);
        scene::show(&self.scenes[i], b.prims);
        if let Some(lv) = self.popup.as_mut().and_then(|p| p.levels.get_mut(k)) {
            lv.rows = b.rows;
            lv.scale = sc;
        }
        self.set_visible(i, true);
    }

    /// Level `k` drawn again, its lit row moved.
    fn draw_level(&mut self, k: usize) {
        let Some(p) = self.popup.as_ref() else {
            return;
        };
        let Some(lv) = p.levels.get(k) else {
            return;
        };
        let b = menu::build(&lv.items, p.look, lv.lit, &self.m);
        scene::show(&self.scenes[MENU + k], b.prims);
    }

    /// The submenu of level `k`'s row `r` open beside it, any other of
    /// that level's shut; its first row lit when the keys opened it.
    fn open_sub(&mut self, k: usize, r: usize, first: bool) {
        // never so deep: menu_spec is no deeper than the windows
        // (trayicon's the_menu_is_no_deeper_than_its_windows)
        if k + 1 >= menu::LEVELS {
            return;
        }
        self.close_from(k + 1);
        let Some(p) = self.popup.as_mut() else {
            return;
        };
        let Some(items) = p
            .levels
            .get(k)
            .and_then(|l| l.items.get(r))
            .map(|it| it.sub.clone())
        else {
            return;
        };
        let lit = if first { menu::first(&items) } else { None };
        p.levels[k].lit = Some(r);
        p.levels.push(Level::new(items, lit, Some(r)));
        self.draw_level(k);
        // as open_menu_at: no windows to put it on before `started` (the
        // tests' keys walk the levels without them)
        if self.started {
            self.place_level(k + 1);
            self.stack();
        }
    }

    /// One of a level's rows: the pointer in or out of it, or a click on
    /// it - a right click picks too, as the tray's menu took one.
    pub(super) fn menu_hit(&mut self, k: usize, id: &str, kind: &str) {
        let Some(r) = id.strip_prefix("menu:").and_then(|n| n.parse().ok()) else {
            return;
        };
        let row = self
            .popup
            .as_ref()
            .and_then(|p| p.levels.get(k))
            .filter(|l| r < l.items.len())
            .and_then(|l| l.rows.get(r).copied());
        let Some(row) = row else {
            return;
        };
        match kind {
            "enter" => self.menu_enter(k, r),
            "leave" => self.menu_leave(k, r),
            "up" | "right" => {
                // let go on the row it was pressed on
                let Some(at) = self.cursor() else { return };
                let (x, y) = self.units(MENU + k, at);
                if x >= row[0] && x < row[0] + row[2] && y >= row[1] && y < row[1] + row[3] {
                    self.menu_press(k, r);
                }
            }
            _ => {}
        }
    }

    fn menu_enter(&mut self, k: usize, r: usize) {
        let Some(p) = self.popup.as_mut() else {
            return;
        };
        let it = &p.levels[k].items[r];
        let tip = Some(it.tip.clone()).filter(|t| !t.is_empty() && it.sub.is_empty());
        p.levels[k].lit = Some(r);
        p.rest = Some((k, r));
        self.draw_level(k);
        self.menu_timer.start(TimerMode::SingleShot, OPEN_REST, || {
            with_app(|a| a.menu_rest())
        });
        match tip {
            Some(t) => {
                self.want_tip(t);
                self.tip_menu = Some((k, r));
            }
            None => self.hide_tip(),
        }
    }

    /// Where row `r` of level `k`'s tip shows, screen pixels: beside its
    /// level, not at the pointer (tooltip::beside_menu). None when the
    /// level is gone.
    pub(super) fn menu_tip_spot(&self, k: usize, r: usize) -> Option<(i32, i32)> {
        let p = self.popup.as_ref()?;
        let lv = p.levels.get(k)?;
        let row = lv.rows.get(r)?;
        let level = self.win_rect(MENU + k);
        let row_y = level.y + (row[1] * lv.scale).round() as i32;
        let others: Vec<Rect> = (0..p.levels.len())
            .filter(|&j| j != k)
            .map(|j| self.win_rect(MENU + j))
            .collect();
        let work = rect_of(win32::monitor_at(level.x, level.y).0);
        let px = self.px();
        let gap = (6.0 * px).round() as i32;
        let size = (
            (tooltip::WIDTH as f64 * px).round() as i32,
            (100.0 * px).round() as i32,
        );
        Some(tooltip::beside_menu(level, row_y, &others, work, gap, size))
    }

    /// The pointer off a row: unlit, unless its submenu is open; its tip
    /// gone, unless the pointer is on another row already.
    fn menu_leave(&mut self, k: usize, r: usize) {
        let Some(p) = self.popup.as_mut() else {
            return;
        };
        let mine = p.rest == Some((k, r));
        if mine {
            p.rest = None;
        }
        let open = p.levels.get(k + 1).is_some_and(|l| l.head == Some(r));
        if p.levels[k].lit == Some(r) && !open {
            p.levels[k].lit = None;
            self.draw_level(k);
        }
        if mine {
            self.hide_tip();
        }
    }

    /// The pointer at rest on a row: a head's submenu open, any other of
    /// its level's shut.
    fn menu_rest(&mut self) {
        let Some(p) = self.popup.as_ref() else {
            return;
        };
        let Some((k, r)) = p.rest else {
            return;
        };
        if p.levels.get(k).and_then(|l| l.lit) != Some(r)
            || p.levels.get(k + 1).is_some_and(|l| l.head == Some(r))
        {
            return;
        }
        let it = &p.levels[k].items[r];
        let head = !it.sub.is_empty() && !it.grayed;
        self.close_from(k + 1);
        if head {
            self.open_sub(k, r, false);
        }
    }

    /// Level `k`'s row `r` clicked, or Enter on it: an item picked and the
    /// menu shut, a head's submenu open.
    fn menu_press(&mut self, k: usize, r: usize) {
        let Some(p) = self.popup.as_ref() else {
            return;
        };
        let it = &p.levels[k].items[r];
        if it.name.is_empty() || it.grayed {
            return;
        }
        if !it.sub.is_empty() {
            if p.levels.get(k + 1).is_none_or(|l| l.head != Some(r)) {
                self.open_sub(k, r, false);
            }
            return;
        }
        let (name, verb) = (it.name, it.verb.clone());
        self.close_menu("picked");
        self.menu_pick(name, &verb);
    }

    /// A key on the menu, to its deepest level open: Up and Down past
    /// separators and greyed items, Home and End; Right or Enter opens a
    /// head's submenu, its first row lit, and Enter picks an item; Left
    /// shuts a submenu, Esc a level - the top's, the menu.
    pub(super) fn menu_key(&mut self, key: Key) {
        let Some(p) = self.popup.as_mut() else {
            return;
        };
        let d = p.levels.len() - 1;
        let lv = &mut p.levels[d];
        match key {
            Key::Up | Key::Down | Key::Home | Key::End => {
                lv.lit = match key {
                    Key::Up => menu::step(&lv.items, lv.lit, false),
                    Key::Down => menu::step(&lv.items, lv.lit, true),
                    Key::Home => menu::first(&lv.items),
                    _ => menu::last(&lv.items),
                };
                p.rest = None;
                self.menu_timer.stop();
                self.hide_tip();
                self.draw_level(d);
            }
            Key::Right | Key::Enter => {
                let Some(r) = lv.lit else { return };
                let it = &lv.items[r];
                if !it.sub.is_empty() && !it.grayed {
                    self.open_sub(d, r, true);
                } else if key == Key::Enter {
                    self.menu_press(d, r);
                }
            }
            Key::Left if d > 0 => self.close_from(d),
            Key::Left => {}
            Key::Esc if d > 0 => self.close_from(d),
            Key::Esc => self.close_menu("esc"),
        }
    }

    /// Every 120 ms (App::hover): a window of ours above the menu put
    /// under it again, logged; a press that starts outside every level
    /// shuts the menu. Not under the drive, which has no buttons.
    pub(super) fn menu_poll(&mut self) {
        if self.popup.is_some() {
            let over: Vec<&str> = win32::above(self.h(MENU))
                .iter()
                .filter_map(|h| self.hwnds[..MENU].iter().position(|o| o == h))
                .map(|i| NAMES[i])
                .collect();
            if !over.is_empty() {
                selflog::line(&format!(
                    "ui: menu under {}: stacked again",
                    over.join(", ")
                ));
                self.stack();
            }
        }
        // a row's menu goes with its row, however the row left: shut, deleted
        // by its bin, sent away, gone from the snapshot, another swiped
        if let Some(key) = self.popup.as_ref().and_then(|p| p.row.clone())
            && !self.swipe_open.as_ref().is_some_and(|o| eq(&o.key, &key))
        {
            self.close_menu("its row shut");
            return;
        }
        if self.drive.is_some() {
            return;
        }
        let Some(p) = self.popup.as_mut() else {
            return;
        };
        // a click shorter than the poll (120 ms) is up again at the look: its
        // low bit says it came, as the dialog's poll reads it
        let (down, since) = win32::buttons();
        let pressed = press_began(p.held, down, since);
        p.held = down;
        let n = p.levels.len();
        let row = p.row.clone();
        if !pressed {
            return;
        }
        let Some(at) = win32::cursor_now() else {
            return;
        };
        // a press on the menu's own row is the panel's (App::hit): the bin
        // deletes, the dots toggle, the tile shuts the row - and with it
        // the menu - whichever the poll or the click is heard first
        let on_row = row.is_some_and(|k| {
            self.entries()
                .iter()
                .any(|e| eq(&e.key, &k) && e.rect.holds(at.0, at.1))
        });
        if !on_row && !(0..n).any(|k| self.win_rect(MENU + k).holds(at.0, at.1)) {
            self.close_menu(&format!("press outside at {},{}", at.0, at.1));
            self.menu_shut = Some(Instant::now());
        }
    }

    /// The top level's window lost the focus: the menu shut, unless it
    /// went to another of its levels.
    fn menu_focus_lost(&mut self) {
        let front = win32::foreground();
        if self.popup.is_none() || self.hwnds[MENU..COUNT].contains(&front) {
            return;
        }
        // where it went: one of ours by name, else the window's class
        let to = match self.hwnds.iter().position(|&h| h == front) {
            Some(i) => NAMES[i].to_string(),
            None if front.is_invalid() => "none".to_string(),
            None => format!(
                "{} ({})",
                win32::class_name(front),
                if win32::is_ours(front) {
                    "ours"
                } else {
                    "another app's"
                }
            ),
        };
        self.close_menu(&format!("focus went to {to}"));
    }

    /// A level's window took another screen's scale: every level placed
    /// again, sized at its scale.
    pub(super) fn menu_rescale(&mut self) {
        let n = self.popup.as_ref().map_or(0, |p| p.levels.len());
        for k in 0..n {
            self.sizes[MENU + k] = (0, 0);
            self.place_level(k);
        }
    }

    /// The menu as drawn, for a driven run's checks: open, a submenu
    /// open, each level's lit row's name and verb, and the key of the row
    /// it is the menu of.
    pub(super) fn menu_drawn(&self) -> Value {
        let levels = self.popup.as_ref().map_or(&[][..], |p| &p.levels[..]);
        let lit = |f: fn(&Item) -> &str| -> Vec<String> {
            levels
                .iter()
                .map(|l| l.lit.map_or("", |r| f(&l.items[r])).to_string())
                .collect()
        };
        json!({
            "open": self.popup.is_some(),
            "sub": levels.len() > 1,
            "lit": lit(|i| i.name),
            "litVerb": lit(|i| &i.verb),
            "row": self.popup.as_ref().and_then(|p| p.row.as_deref()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::press_began;

    /// A click away that is up again before the poll looks still shuts the
    /// menu; a button held since the open, or still held, is not a new press.
    #[test]
    fn a_click_shorter_than_the_poll_is_a_press() {
        // pressed and let go between two looks: the case the held-only look missed
        assert!(press_began(false, false, true));
        // held at this look, not at the last
        assert!(press_began(false, true, false));
        // the opening click still held, its low bit spent at the open
        assert!(!press_began(true, true, false));
        // nothing happened
        assert!(!press_began(false, false, false));
    }
}
