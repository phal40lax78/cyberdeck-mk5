// The pointer on the panel (Update-ChatOverlayHover and the windows' mouse
// handlers of the WPF overlay this replaced): looked at every 120 ms - the edges
// shown and hidden, an opacity or rows step at rest sent, the chip put up
// over the row it rests on - and the windows' presses, releases and hovers
// as Slint hands them (App::hit). A press that drags -
// the frame or the bar's grip, an edge, the chip's ring -
// is followed every 16 ms until the button is up (App::frame): Slint gives
// no move to a TouchArea once pressed outside it.
//
// The mascot, the HUD's character (stage.rs; the tile panel draws none):
// the pointer resting on it 1.5 s pokes it, polled (Pokes); a click on it
// opens the dialog hub, and one more shuts it (app/dialog.rs); a press on
// it that moves the panel is a drag, as the frame's. A drag that moved the
// panel says the drag line.
//
// Character view's quest window is click-through: its rows are neither
// pressed nor swiped; a quest is deleted by the DELETE key under its card
// (App::key_click). The one exception is a project's title with a chat that
// needs the user: it takes the pointer while the pointer is on it
// (App::title_check).
//
// A project's title with such a chat, pressed and let go without a move past
// TILE_SLOP, opens its folder's next one (App::next_here), and a press that
// shut a swiped row or a pulled slot does only that. The folded panel's
// marks, clicked, are the key's walk over all of them (App::next_chat).
//
// A tile or a Recent line of the tile panel that moves past TILE_SLOP mostly
// sideways is a swipe, either way: the row slides with the pointer, and from
// the first move the space it uncovers is split in two blocks
// (hud::swipe_ground): the grey dots beside the row, the red bin outside
// them - an in-use row slides as freely, its bin locked. A release short of
// panel::swipe_kill
// springs back. A release past it sends nothing: the row eases to the kill
// distance and stays open (OpenRow, one at a time), the two blocks
// (panel::more_w each) waiting for a click. The bin's
// click (`bin:<key>`, panel::row_hit) sends the `delete` - no second ask, the
// same refusals - and the row slides out and the rows under it close up; an
// in-use row's bin is locked: it sends nothing and says IN USE at the foot.
// The dots' click (`more:<key>`) opens the row's menu under the block. Any
// other press, Esc, or a snapshot that lost the row closes the open row: it
// springs back, nothing sent. A press on the open row itself closes it too,
// and a drag from there swipes it afresh from rest.
// Mostly vertical is still the panel's move, and a press that does not move
// is the ring's click, an open. The press is anywhere on the row (its own
// `row:<key>` hit, panel::row_hit), the chip up or not.
//
// A folder's divider in the panel (its own `div:<group>` hit) pulled up or
// down past TILE_SLOP, mostly vertically, is a pull (Drag::Pull): it opens a
// slot under it (panel::Pull, hud::pull_ground) with a "+" for that folder,
// whichever way it is pulled. A release short of panel::pull_kill springs back;
// past it, the slot stays open, and the "+" takes a click (`new:<group>`):
// a new chat in that folder (App::new_chat). Esc, or a press elsewhere,
// closes it (App::close_open); a folder with no `cwd` has its "+" locked. A
// divider pulled mostly sideways, and a row pulled any way but sideways,
// move the panel, as before. The pointer on a divider brings a "+" to its
// right end (App::divider_check; a folder with no chat has it always), and a
// click on it (its own `plus:<group>` hit) is the same new chat with no pull
// (App::plus_click); a drag from it is the divider's.
//
// Under CHATQ_PANEL_DRIVE a test's file of lines stands in for the pointer
// and a full screen (App::drive_poll): nothing then reads the real ones or
// the pointer's buttons. Its `row-press`, `row-move` and `row-release`
// lines hold the button down on a row, a tile of the tile panel, and drag it
// at an offset from the row's middle, through the same press, frame and
// end_drag as the real ones: pressed on its own hit. `bin-click` and `more-click`
// press and let go on the open row's red or grey block, through the same
// `bin:<key>` and `more:<key>` hits. `pull-press <group>` holds the button on a
// folder's divider (its name, key or `new:` id), `pull-move <dy>` drags it dy
// units from there, `pull-release` lets go, and `new-click [<group>]` presses
// and lets go on the open slot's "+", by its own `new:` hit. `plus-click
// <group>` rests on a divider, then clicks the "+" that brings. `type
// <words>` puts words in the card's message box, and `click compose:<part>`
// clicks a part of it (app/compose.rs); no real key is sent.

use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, TimerMode};

use super::{
    ASIDE, App, BAR, CARD, CHIP, EDGES, FLAT, GAUGE, HOVER_FAST, HOVER_SLOW, Hold, LOG, MENU,
    NOTES, OLDER_GAP, PANEL, PANEL_ONLY, QUESTS, REST, SAY, SaidSlot, card_verb, older_of, rect_of,
};
use serde_json::Value;

use crate::controls;
use crate::events::Ev;
use crate::model::{self, Rect, eq};
use crate::prefs::{self, Key, Pick, Val};
use crate::{chip, clock, hud, menu, selflog, trayicon, ui, win32};

/// A divider's tooltip, with its "+" up.
const PLUS_TIP: &str = "New chat - or drag down";

/// The first line of the tooltip of a title whose folder has a chat that
/// needs the user.
const TITLE_TIP: &str = "Open the next chat that needs you here";

/// That tooltip: what a click does, the key that does the same over every
/// project where its `chord` is held, and, where the folder can start a chat
/// (`pulls`), the pull's words.
fn title_tip(chord: Option<&str>, pulls: bool) -> String {
    let mut lines = vec![TITLE_TIP.to_string()];
    if let Some(chord) = chord {
        lines.push(format!("All projects: {chord}"));
    }
    if pulls {
        lines.push(PLUS_TIP.to_string());
    }
    lines.join("\n")
}

/// The tooltip of the card's line that counts what is queued for its chat.
const QUEUED_TIP: &str = "Open in the queue";

/// A tooltip shows once the pointer rests this long, and goes after
/// SHOW_TIP (ToolTipService's own delays).
const TIP_REST: Duration = Duration::from_millis(400);
const SHOW_TIP: Duration = Duration::from_secs(5);
/// A locked bin's click says IN USE at the foot this long.
const IN_USE_SAY: Duration = Duration::from_secs(5);
/// A key under the card the row does not take, clicked: it goes out and
/// back every KEY_BLINK ms, KEY_BLINKS times, then stays at KEY_DIM.
const KEY_BLINK: i64 = 50;
const KEY_BLINKS: i64 = 3;
const KEY_DIM: f64 = 0.35;
/// How long ARCHIVE or DELETE is held, by the mouse or its key, to be
/// done: the game's hold, its spinner filling round the disc meanwhile.
pub(super) const HOLD_MS: i64 = 800;
/// The gauges pulse this long after a click on one.
const SPIN: Duration = Duration::from_secs(2);
/// A press on the ring moved this far is a drag of the panel.
const TILE_SLOP: i32 = 4;

/// A row's auto-continue state, '' for none.
fn auto_state(row: &Value) -> String {
    model::get(row, "auto").map_or_else(String::new, |a| model::s(a, "state"))
}

/// Whether `row` is a line of the notes' strip that asks: it is in no list
/// of the snapshot's rows (App::row_of).
fn strip_asks(row: &serde_json::Value) -> bool {
    model::is_in(&model::s(row, "kind"), &["ask", "reload", "permit"])
}

/// What a reply's answer changes of its row: the ask's chats, a reload's
/// id, a permission request's, a task's look, a cut-off chat's auto state.
fn reply_state(row: &Value) -> String {
    match model::s(row, "kind").to_ascii_lowercase().as_str() {
        "ask" => model::list(row, "keys")
            .into_iter()
            .map(|k| clock::text(Some(k)))
            .collect::<Vec<_>>()
            .join(","),
        "reload" => model::s(row, "id"),
        "permit" => model::s(row, "rid"),
        "task" => super::tasks::look_of(row),
        _ => auto_state(row),
    }
}

/// A drag under way.
pub(super) enum Drag {
    /// the panel by its frame or the bar's grip: the pointer and the
    /// panel's corner at the press
    Move { mx: i32, my: i32, x: i32, y: i32 },
    /// an edge, for more or fewer rows
    Size(Size),
    /// a tile or Recent line of the tile panel pulled sideways, to open its
    /// red block past panel::swipe_kill
    Swipe(Swipe),
    /// a folder's divider of the panel pulled up or down, to reveal its "+"
    Pull {
        /// the divider's folder: its `hud::new_key`
        group: String,
        /// the pointer is above where it was pressed
        up: bool,
        /// the pointer's y at the press, and now, screen pixels
        my: i32,
        at: i32,
        /// the pointer's y as last drawn, so a frame redraws only for a change
        drawn: i32,
    },
}

/// A divider let go short of panel::pull_kill, on its way back to rest.
pub(super) struct PullEnd {
    group: String,
    up: bool,
    /// how far it was pulled, units
    pull: f64,
    since: Instant,
}

impl PullEnd {
    /// How far it has come back `ms` after the release, units, and whether it
    /// is over.
    fn at(&self, ms: i64) -> (f64, bool) {
        (self.pull * (1.0 - hud::ease(ms, 0, BACK_MS)), ms >= BACK_MS)
    }
}

/// The divider held open: its folder's `hud::new_key`, the way it was pulled,
/// and whether its "+" has been clicked and the open it asked for is still
/// running (the slot stays, showing the wheel, until it ends).
pub(super) struct PullOpen {
    pub(super) group: String,
    up: bool,
    opening: bool,
}

/// A row under a swipe (panel::Swipe is how it is drawn).
pub(super) struct Swipe {
    /// the dragged row's key
    pub(super) key: String,
    /// the pointer's x at the press, and now, screen pixels
    mx: i32,
    pub(super) at: i32,
    /// the pointer's x as last drawn, so a frame redraws only for a change
    drawn: i32,
}

/// How long a row let go takes to slide out, and then for its slot to close
/// up; to spring back; and to ease to the open position.
const OUT_MS: i64 = 140;
const SHUT_MS: i64 = 160;
const BACK_MS: i64 = 150;
const OPEN_MS: i64 = 140;

/// Where a row let go is bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    /// out and shut: its delete was sent
    Kill,
    /// back to rest
    Back,
    /// to the kill distance, to stay (OpenRow)
    Open,
}

/// A swiped row let go, on its way `end`, from `pull` units.
pub(super) struct SwipeEnd {
    key: String,
    pull: f64,
    end: End,
    since: Instant,
    /// a Kill that snoozes or archives: it slides out over grey, not red
    kept: bool,
}

/// The row held open: its key, and the pull it stays at, signed, panel::swipe_kill
/// either way.
pub(super) struct OpenRow {
    pub(super) key: String,
    pub(super) pull: f64,
}

impl SwipeEnd {
    /// Where it is `ms` after the release: the pull, the share of its slot
    /// closed, and whether it is over. A kill slides out to the stack's width
    /// and then shuts; a spring back eases the pull to nothing; an open
    /// eases it to the kill distance, never short of it.
    fn at(&self, ms: i64) -> (f64, f64, bool) {
        match self.end {
            End::Back => {
                let k = hud::ease(ms, 0, BACK_MS);
                (self.pull * (1.0 - k), 0.0, ms >= BACK_MS)
            }
            End::Open => {
                let kill = crate::panel::swipe_kill();
                let over = (self.pull.abs() - kill).max(0.0);
                let k = hud::ease(ms, 0, OPEN_MS);
                (
                    self.pull.signum() * (kill + over * (1.0 - k)),
                    0.0,
                    ms >= OPEN_MS,
                )
            }
            End::Kill => {
                let out = self.pull.signum() * crate::panel::content_width();
                let k = hud::ease(ms, 0, OUT_MS);
                let shut = hud::ease(ms, OUT_MS, SHUT_MS);
                (
                    self.pull + (out - self.pull) * k,
                    shut,
                    ms >= OUT_MS + SHUT_MS,
                )
            }
        }
    }
}

/// A drag of an edge (Start-ChatOverlaySizeDrag): what it started from.
pub(super) struct Size {
    d: model::Drag,
    my: i32,
    pub(super) rows: i64,
    pub(super) recent: i64,
    /// the top edge: the foot held, the panel grown up
    pub(super) top: bool,
    pub(super) cap: f64,
    pub(super) want: Option<f64>,
    pub(super) bottom: i32,
    kept: i64,
    recent_kept: i64,
    area_y: i32,
    area_bottom: i32,
}

/// A press on the chip's ring or on a tile of the tile panel: the pointer,
/// the panel's corner, and whether it has moved into a drag - the panel's,
/// or the swipe's from a row.
pub(super) struct Tile {
    mx: i32,
    my: i32,
    x: i32,
    y: i32,
    moved: bool,
    /// the tile or Recent line the press is on: its key
    row: Option<String>,
    /// the folder's divider the press is on: its `hud::new_key`
    group: Option<String>,
    /// pressed on the panel's own row (panel_hit), not the chip's
    /// ring: no chip's to drop (App::hide_chip), the panel's release to end
    pub(super) panel: bool,
}

/// Where the pointer polls are to take it (App::hover): None while the
/// panel is hidden or Windows will not say (win32::cursor_now: the PC
/// locked, a UAC prompt) - the pointer then counted off the panel, not left
/// on it as it last was, which held the host's restarts for as long.
fn pointer_seen(shown: bool, at: Option<(i32, i32)>) -> Option<(i32, i32)> {
    at.filter(|_| shown)
}

fn ms_since(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// The pointer resting on the mascot this long pokes it.
const DWELL_MS: i64 = 1500;
/// A poke by a rest is said at most this often.
const HOVER_COOL: i64 = 15_000;

/// The mascot's pokes, by epoch ms: the last rest's poke, and the rest
/// under way (since when, and whether it has poked yet). A click on the
/// mascot is not a poke: it opens the dialog (app/dialog.rs).
#[derive(Debug)]
pub(super) struct Pokes {
    last_hover: i64,
    rest: Option<(i64, bool)>,
}

impl Default for Pokes {
    fn default() -> Pokes {
        Pokes {
            last_hover: i64::MIN / 2,
            rest: None,
        }
    }
}

impl Pokes {
    /// The pointer on the mascot or not at `now`, polled: true once for a
    /// rest of 1.5 s, 15 s apart at most - a rest always has him say
    /// something.
    pub(super) fn hover(&mut self, on: bool, now: i64) -> bool {
        if !on {
            self.rest = None;
            return false;
        }
        let (since, spent) = *self.rest.get_or_insert((now, false));
        if spent || now - since < DWELL_MS {
            return false;
        }
        self.rest = Some((since, true));
        if now - self.last_hover < HOVER_COOL {
            return false;
        }
        self.last_hover = now;
        true
    }
}

impl App {
    /// Where the pointer is: the drive's, under the drive seam. A fake
    /// pointer set (a drive line's, or a scene's `drive hover`) wins over
    /// the real cursor too, so Demo mode's `hover` holds on the live
    /// overlay; with none set, the real one.
    pub(super) fn cursor(&self) -> Option<(i32, i32)> {
        if let Some(at) = self.fake {
            return Some(at);
        }
        if self.drive.is_some() {
            return Some((super::OFF, super::OFF));
        }
        win32::cursor_now()
    }

    /// Where the press now being handled was made: the pointer's place when
    /// its message was posted, not now - the hit comes late when the loop is
    /// busy, and a drag's first steps are gone with the pointer by then.
    /// Driven, the pointer is the fake one (or `fake_press`, a test's).
    fn pressed_at(&self) -> Option<(i32, i32)> {
        let now = self.cursor()?;
        if self.fake_press.is_some() {
            return self.fake_press;
        }
        if self.fake.is_some() || self.drive.is_some() {
            return Some(now);
        }
        Some(win32::message_pos())
    }

    /// Window `i`'s corner as it stands: the panel's `pos` is the stage's,
    /// its window reaches above it by the pad (App.stage_pad).
    fn origin(&self, i: usize) -> (i32, i32) {
        let (x, y) = self.pos[i];
        (x, if i == PANEL { y - self.stage_pad.0 } else { y })
    }

    pub(super) fn win_rect(&self, i: usize) -> Rect {
        if i == PANEL {
            let ((x, y), (w, h)) = self.panel_win();
            return Rect::new(x, y, w, h);
        }
        Rect::new(
            self.pos[i].0,
            self.pos[i].1,
            self.sizes[i].0,
            self.sizes[i].1,
        )
    }

    /// The pointer on window `i` where it takes it: its region's rects,
    /// the whole window with none set.
    fn on_region(&self, i: usize, at: (i32, i32)) -> bool {
        let (x0, y0) = self.origin(i);
        match self.regions[i].as_ref() {
            Some(rs) => rs.iter().any(|r| {
                Rect::new(x0 + r.left, y0 + r.top, r.right - r.left, r.bottom - r.top)
                    .holds(at.0, at.1)
            }),
            None => self.win_rect(i).holds(at.0, at.1),
        }
    }

    /// The pointer in window `i`'s units.
    pub(super) fn units(&self, i: usize, at: (i32, i32)) -> (f64, f64) {
        let sc = f64::from(self.scenes[i].window().scale_factor());
        let (x0, y0) = self.origin(i);
        (f64::from(at.0 - x0) / sc, f64::from(at.1 - y0) / sc)
    }

    /// Update-ChatOverlayHover: the whole poll every HOVER_SLOW; between,
    /// near the HUD's lists (App::hover_pace), a quick tick that looks at
    /// the pointer only when it has moved. Its rests and grace times are
    /// the whole poll's, as before.
    pub(super) fn hover(&mut self) {
        let whole = self
            .polls_at
            .is_none_or(|t| t.elapsed() + HOVER_FAST / 2 >= HOVER_SLOW);
        if whole {
            self.polls_at = Some(Instant::now());
            // the scene's first: its box is drawn at once, so a drive's
            // `say-pick` in the same tick picks from it, not the one before
            self.cue_poll();
            self.drive_poll();
            self.screen_poll();
            self.tip_poll();
            self.menu_poll();
            self.talk_poll();
            // Esc shuts an open row; polled as a drag's is, no window has the keys
            if (self.swipe_open.is_some() || self.pull_open.is_some())
                && self.drive.is_none()
                && win32::escape_down()
            {
                self.close_open();
            }
        }
        let Some(at) = self.pointer_at(self.cursor()) else {
            self.hover_last = None;
            self.hud_bar_check(None);
            self.quest_new_check(None);
            self.gauges_check(None);
            self.divider_check(None);
            self.title_check(None);
            self.hover_pace(false);
            self.card_shortcuts(false);
            return;
        };
        let moved = self.hover_last.replace(at) != Some(at);
        self.hover_pace(self.near_lists(at));
        let on_card = self.card_letters_at(at);
        self.card_shortcuts(on_card);
        if !whole && !moved {
            return;
        }
        self.quest_new_check(Some(at));
        self.gauges_check(Some(at));
        self.divider_check(Some(at));
        self.title_check(Some(at));
        self.log_hold_check(at);
        let down = self.drive.is_none() && win32::any_button();
        self.rest_check(at);
        self.hud_bar_check(Some(at));
        let now = Instant::now();
        let px = self.px();
        let pr = self.rect;
        let on_panel = pr.holds(at.0, at.1);
        // the notes' strip is the panel's: a rest on a line brings its card
        let on_notes = self.visible[NOTES] && self.on_region(NOTES, at);
        let near_notes = self.visible[NOTES] && {
            let r = self.win_rect(NOTES);
            Rect::new(r.x - 64, r.y - 64, r.w + 128, r.h + 128).holds(at.0, at.1)
        };
        let near =
            near_notes || Rect::new(pr.x - 64, pr.y - 64, pr.w + 128, pr.h + 128).holds(at.0, at.1);
        // the HUD takes the pointer on its marks (the stage's region) and
        // its box only: there it is in, on the rest of the window it is not
        let on_hud = self.hud_shown
            && (self.on_region(PANEL, at)
                || self.visible[SAY] && self.win_rect(SAY).holds(at.0, at.1)
                || self.visible[GAUGE] && self.on_region(GAUGE, at)
                || self.visible[QUESTS] && self.on_region(QUESTS, at)
                || self.visible[LOG] && self.on_region(LOG, at));
        let busy = self.edges_shown
            || !self.chip.key().is_empty()
            || self.drag.is_some()
            || self.tile.is_some()
            || self.spinning()
            || self.pending()
            || self.popup.is_some();
        if !near && !busy && !on_hud {
            self.left(false);
            self.enter_at = None;
            let ms = self.ms();
            model::step(
                &mut self.chip.st,
                "",
                &format!("{},{}", at.0, at.1),
                false,
                ms,
            );
            return;
        }
        let rim = model::edges_rect(pr, (4.0 * px).round() as i32).holds(at.0, at.1);
        let on_ctl = self.visible[BAR] && self.win_rect(BAR).holds(at.0, at.1);
        // the HUD's stage has no rim: on its marks or its box is in
        self.left(rim || on_ctl || on_hud);
        // the HUD's bar is always up
        let shown_now = self.hud_shown || self.edges_shown;
        if !(rim || on_ctl || on_hud) || (down && !shown_now) {
            self.enter_at = None;
        } else if self.enter_at.is_none() {
            self.enter_at = Some(now);
        }
        if rim || on_ctl || on_hud {
            self.over_at = Some(now);
        }
        let sizing = matches!(self.drag, Some(Drag::Size(_) | Drag::Move { .. }));
        let rested = self.enter_at.map_or(0.0, ms_since);
        let since = self.over_at.map_or(f64::MAX, ms_since);
        let edges = !self.strip()
            && !self.hud_shown
            && model::controls_shown(self.edges_shown, rim, on_ctl, sizing, down, rested, since);
        let changed = edges != self.edges_shown;
        self.edges_shown = edges;
        if !down && self.pending_at.is_some_and(|t| t.elapsed() >= REST) {
            self.send_pending();
        }
        if changed {
            self.layout(self.pos[PANEL]);
        }
        // no chip while the menu is open
        if self.popup.is_none() {
            let on_quests = self.hud_shown
                && (self.visible[QUESTS] && self.on_region(QUESTS, at)
                    || self.visible[GAUGE] && self.on_region(GAUGE, at)
                    || self.visible[LOG] && self.on_region(LOG, at));
            self.chip_check(at, down, (on_panel && !on_ctl) || on_quests || on_notes);
        }
        // an open card still without its model reads the host's answer here,
        // not at the 1 s tick's
        if self.card.open && self.card.model.is_none() && !self.chip.key().is_empty() {
            self.card_tick();
        }
    }

    /// The pointer within 64 px of Character view's gauge or quest window,
    /// or of the card: where a rest brings a card, and a quick look shows
    /// it sooner.
    pub(super) fn near_lists(&self, at: (i32, i32)) -> bool {
        let near = |i: usize| {
            let r = self.win_rect(i);
            self.visible[i] && Rect::new(r.x - 64, r.y - 64, r.w + 128, r.h + 128).holds(at.0, at.1)
        };
        self.hud_shown && (near(GAUGE) || near(QUESTS) || near(LOG)) || near(CARD)
    }

    /// The hover timer at HOVER_FAST near the lists, else HOVER_SLOW; set
    /// only on a change, since a set starts the period anew.
    fn hover_pace(&self, fast: bool) {
        let want = if fast { HOVER_FAST } else { HOVER_SLOW };
        if self.hover_timer.interval() != want {
            self.hover_timer.set_interval(want);
        }
    }

    /// The character's screen rect: the stage's mark on the panel's corner.
    pub(super) fn mascot_rect(&self) -> Option<Rect> {
        let px = self.px();
        let (x0, y0) = self.pos[PANEL];
        let r = |v: f64| (v * px).round() as i32;
        let q = self.built.as_ref()?.mascot_at?;
        Some(Rect::new(x0 + r(q[0]), y0 + r(q[1]), r(q[2]), r(q[3])))
    }

    /// The pointer resting on the mascot: a poke once it has rested 1.5 s
    /// (Pokes::hover). Not during a drag, on the strip or under the drive, nor
    /// with the bar, the chip, the card or the menu over it there.
    fn rest_check(&mut self, at: (i32, i32)) {
        let covered = self.popup.is_some()
            || [BAR, CHIP, CARD]
                .into_iter()
                .any(|i| self.visible[i] && self.win_rect(i).holds(at.0, at.1));
        let on = self.drive.is_none()
            && self.drag.is_none()
            && !covered
            && !self.strip()
            && self.mascot_rect().is_some_and(|r| r.holds(at.0, at.1));
        if self.pokes.hover(on, ui::epoch_ms()) {
            self.poke();
        }
    }

    /// Character view's bar up while the pointer is on the character or on
    /// the bar itself (so its buttons can be reached), or the menu is open;
    /// a change lays the windows out again (App::bar_on).
    fn hud_bar_check(&mut self, at: Option<(i32, i32)>) {
        // the bar's span over the character too, so the way up to it
        // across any gap keeps it
        let on = at.is_some_and(|(x, y)| {
            self.mascot_rect().is_some_and(|m| {
                if !self.visible[BAR] {
                    return m.holds(x, y);
                }
                let b = self.win_rect(BAR);
                let (l, t) = (m.x.min(b.x), m.y.min(b.y));
                let (r, btm) = ((m.x + m.w).max(b.x + b.w), (m.y + m.h).max(b.y + b.h));
                Rect::new(l, t, r - l, btm - t).holds(x, y)
            })
        }) || self.popup.is_some();
        // the bar held on the art it came up on until the pointer leaves:
        // a face change while it is up (a poke, a said line, a chat done)
        // moved it off the pointer, which then fell outside the span above
        // and the bar hid before the click
        self.bar_art = if on {
            self.bar_art.or(Some(self.stage_marks.2))
        } else {
            None
        };
        if on != self.hud_bar_hover {
            self.hud_bar_hover = on;
            if self.hud_shown {
                self.layout(self.pos[PANEL]);
            }
        }
    }

    /// A rest's poke said, unless the lines are muted: forced past the
    /// picker's gates (never over a P1 or a host's said).
    fn poke(&mut self) {
        if self.lines.is_muted(ui::epoch_ms()) {
            return;
        }
        self.user_line(Ev {
            id: "poke",
            count: 1,
            user: true,
            force: true,
            ..Ev::default()
        });
    }

    /// Where the pointer is for hover's polls, `at` the cursor read
    /// ([pointer_seen]): None, and the pointer off the panel as on any
    /// leaving, while the panel is hidden or there is no cursor.
    fn pointer_at(&mut self, at: Option<(i32, i32)>) -> Option<(i32, i32)> {
        let seen = pointer_seen(self.shown, at);
        if seen.is_none() {
            self.left(false);
        }
        seen
    }

    /// The pointer resting on the pickup log, or on the card a line of it
    /// brought: no entry ages out meanwhile.
    pub(super) fn log_hold_check(&mut self, at: (i32, i32)) {
        let on = self.visible[LOG] && self.on_region(LOG, at)
            || self.visible[CARD]
                && self.win_rect(CARD).holds(at.0, at.1)
                && self.chip.entry.as_ref().is_some_and(|e| self.is_log(e));
        if self.log.hold(on, ui::epoch_ms()) {
            self.redraw();
        }
    }

    /// Character view's "(new chat)" row: up while the pointer is on its
    /// project's title or foot zone, or on the row itself (`quest_spots`),
    /// and on the card it brought; off them it goes. A change draws the list
    /// anew, which makes room for the row or takes it back. Nothing while a
    /// drag or the menu holds the pointer.
    pub(super) fn quest_new_check(&mut self, at: Option<(i32, i32)>) {
        let on = at.filter(|_| {
            self.hud_shown && self.visible[QUESTS] && self.drag.is_none() && self.popup.is_none()
        });
        let found = on.and_then(|at| {
            self.quest_spots
                .iter()
                .find(|(_, _, r)| self.quest_rect(*r).holds(at.0, at.1))
                .map(|(k, sp, _)| (k.clone(), *sp))
        });
        // moving from the row onto the card it brought keeps the row, or the
        // card's own click would be on a row that has gone
        let now = found.or_else(|| {
            let held = self.quest_new_at.clone()?;
            let at = on?;
            (self.visible[CARD]
                && self.win_rect(CARD).holds(at.0, at.1)
                && eq(self.chip.key(), &hud::new_key(&held.0)))
            .then_some(held)
        });
        if now != self.quest_new_at {
            self.quest_new_at = now;
            self.redraw();
        }
    }

    /// Character view's gauges: every provider's while the pointer is on one,
    /// or while the card one brought is up, the way to it across the gap
    /// included (the chip's grace); else the first alone. A status box beside
    /// them opens none. A change draws the window anew.
    pub(super) fn gauges_check(&mut self, at: Option<(i32, i32)>) {
        let usage = |key: &str| key.starts_with("usage:");
        let open = self.hud_shown
            && self.visible[GAUGE]
            && self.drag.is_none()
            && self.popup.is_none()
            && at.is_some_and(|at| {
                usage(self.chip.key())
                    || self
                        .gauge_items
                        .iter()
                        .any(|it| usage(&it.key) && self.gauge_rect(it.rect).holds(at.0, at.1))
            });
        if open != self.gauges_open {
            self.gauges_open = open;
            // Panel view draws no gauge window
            if self.hud_shown {
                self.redraw();
            }
        }
    }

    /// A drive's verb for a gauge (`key`) that is not the one at rest: they
    /// open first, as a rest on that one opens them.
    fn drive_gauges(&mut self, key: &str) {
        if self.hud_shown && key.starts_with("usage:") && !self.gauges_open {
            self.gauges_open = true;
            self.redraw();
        }
    }

    /// Character view's quest window takes the pointer only while it is on a
    /// title that opens something: everywhere else a click goes through it,
    /// as ever.
    pub(super) fn title_check(&mut self, at: Option<(i32, i32)>) {
        let on = at
            .filter(|_| {
                self.hud_shown
                    && self.visible[QUESTS]
                    && self.drag.is_none()
                    && self.popup.is_none()
            })
            .is_some_and(|at| {
                self.quest_titles
                    .iter()
                    .any(|(_, r)| self.quest_rect(*r).holds(at.0, at.1))
            });
        // asked again while on it: a redraw's show puts the click-through back
        if on || self.title_over {
            win32::take_pointer(self.h(QUESTS), on);
        }
        self.title_over = on;
    }

    /// The pointer on a folder's divider in Panel view: its "+" drawn, and
    /// what the divider does in a tooltip. By the pointer's place, not the
    /// divider's own enter and leave, which the redraw that brings the "+"
    /// sends anew. A press keeps it as it is, so the "+" is there for its
    /// release.
    fn divider_check(&mut self, at: Option<(i32, i32)>) {
        if self.tile.is_some() {
            return;
        }
        let quiet = !self.shown
            || self.hud_shown
            || self.strip()
            || self.popup.is_some()
            || self.drag.is_some()
            || self.pull_open.is_some()
            || self.pull_end.is_some();
        let over = at
            .filter(|_| !quiet)
            .filter(|at| {
                ![BAR, CHIP, CARD]
                    .into_iter()
                    .any(|i| self.visible[i] && self.win_rect(i).holds(at.0, at.1))
            })
            .and_then(|at| {
                self.panel_prims()
                    .iter()
                    .filter(|p| p.kind == 3 && self.prim_rect(p).holds(at.0, at.1))
                    .find_map(|p| p.id.strip_prefix("div:"))
                    .map(|g| (g.to_string(), at))
            });
        let opens = over.as_ref().is_some_and(|(g, _)| {
            self.pull_folder(g)
                .is_some_and(|cwd| !cwd.trim().is_empty())
        });
        let tip = over
            .as_ref()
            .filter(|_| self.opening.is_none())
            .and_then(|(g, at)| {
                // over the "+", its own words
                let plus = self
                    .hit_rect(&format!("plus:{g}"))
                    .is_some_and(|r| r.holds(at.0, at.1));
                if !plus && self.title_opens(g) {
                    let chord = self
                        .tray
                        .as_ref()
                        .is_some_and(|t| t.held(trayicon::NEXT))
                        .then_some(self.keys[2].as_str());
                    Some(title_tip(chord, opens))
                } else {
                    opens.then(|| PLUS_TIP.to_string())
                }
            });
        let ours = |t: &str| t.starts_with(TITLE_TIP) || t == PLUS_TIP;
        if let Some(tip) = tip {
            self.want_tip(tip);
        } else if self.tip_want.as_ref().is_some_and(|(t, _)| ours(t)) {
            self.hide_tip();
        }
        let now = over.filter(|_| opens).map(|(g, _)| g);
        if now != self.div_over {
            self.div_over = now;
            self.redraw();
        }
    }

    /// The folder of `group` (a `hud::new_key`) has a chat that needs the
    /// user.
    fn title_opens(&self, group: &str) -> bool {
        hud::folder_groups(&self.snap)
            .into_iter()
            .find(|g| hud::new_key(&g.key) == group)
            .is_some_and(|g| model::most_urgent(&g.rows).is_some())
    }

    /// A project's title pressed and let go: unmoved and still on it (`on`,
    /// screen pixels), its next chat that needs the user.
    fn title_click(&mut self, group: &str, on: Option<Rect>) {
        let Some((pressed, from)) = self.title_press.take() else {
            return;
        };
        if pressed != group || self.drag.is_some() {
            return;
        }
        let still = self.cursor().zip(on).is_some_and(|(at, r)| {
            (at.0 - from.0).abs() <= TILE_SLOP
                && (at.1 - from.1).abs() <= TILE_SLOP
                && r.holds(at.0, at.1)
        });
        if still {
            self.next_here(group);
        }
    }

    /// The quest window's, while it takes the pointer (App::title_check): a
    /// title clicked, and the menu on a right click, as elsewhere.
    fn quest_hit(&mut self, id: &str, kind: &str) {
        match (kind, id.strip_prefix("title:")) {
            ("right", _) => self.open_menu(false),
            ("down", Some(group)) => {
                self.title_press = self.pressed_at().map(|at| (group.to_string(), at));
            }
            ("up", Some(group)) => {
                let on = self
                    .quest_titles
                    .iter()
                    .find(|(g, _)| g == group)
                    .map(|(_, r)| self.quest_rect(*r));
                self.title_click(group, on);
            }
            ("cancel", _) => self.title_press = None,
            _ => {}
        }
    }

    /// The pointer on the panel or its controls, or off them.
    fn left(&mut self, on: bool) {
        self.pointer_in = on;
    }

    /// A rect of the quest window's units, in screen pixels.
    pub(super) fn quest_rect(&self, q: [f64; 4]) -> Rect {
        let (qx, qy) = self.pos[QUESTS];
        let sc = f64::from(self.scenes[QUESTS].window().scale_factor());
        let r = |v: f64| (v * sc).round() as i32;
        Rect::new(qx + r(q[0]), qy + r(q[1]), r(q[2]), r(q[3]))
    }

    /// A rect of the pickup log's units, in screen pixels.
    pub(super) fn log_rect(&self, q: [f64; 4]) -> Rect {
        let (lx, ly) = self.pos[LOG];
        let sc = f64::from(self.scenes[LOG].window().scale_factor());
        let r = |v: f64| (v * sc).round() as i32;
        Rect::new(lx + r(q[0]), ly + r(q[1]), r(q[2]), r(q[3]))
    }

    /// A rect of the gauge window's units, in screen pixels.
    pub(super) fn gauge_rect(&self, q: [f64; 4]) -> Rect {
        let (gx, gy) = self.pos[GAUGE];
        let sc = f64::from(self.scenes[GAUGE].window().scale_factor());
        let r = |v: f64| (v * sc).round() as i32;
        Rect::new(gx + r(q[0]), gy + r(q[1]), r(q[2]), r(q[3]))
    }

    /// A rect of the notes' window's units, in screen pixels.
    pub(super) fn notes_rect(&self, q: [f64; 4]) -> Rect {
        let (nx, ny) = self.pos[NOTES];
        let sc = f64::from(self.scenes[NOTES].window().scale_factor());
        let r = |v: f64| (v * sc).round() as i32;
        Rect::new(nx + r(q[0]), ny + r(q[1]), r(q[2]), r(q[3]))
    }

    /// The rows as the chip finds them: screen pixels.
    pub(super) fn entries(&self) -> Vec<chip::Entry> {
        self.entries_where(|_| true)
    }

    /// The rows under `at` alone, in the same order: what the chip's
    /// check looks for, without copying every row's data each poll.
    fn entries_at(&self, at: (i32, i32)) -> Vec<chip::Entry> {
        self.entries_where(|r| r.holds(at.0, at.1))
    }

    /// The rows whose rect `keep` takes, each row's data copied only then.
    fn entries_where(&self, keep: impl Fn(&Rect) -> bool) -> Vec<chip::Entry> {
        let Some(b) = self.built.as_ref() else {
            return Vec::new();
        };
        let px = self.px();
        let (x0, y0) = self.pos[PANEL];
        let r = |v: f64| (v * px).round() as i32;
        let at = |q: [f64; 4]| Rect::new(x0 + r(q[0]), y0 + r(q[1]), r(q[2]), r(q[3]));
        let quest = |q: [f64; 4]| self.quest_rect(q);
        let gauge = |q: [f64; 4]| self.gauge_rect(q);
        let line = |q: [f64; 4]| self.log_rect(q);
        let note = |q: [f64; 4]| self.notes_rect(q);
        // Character view's quest rows come first, so a row of a key is the
        // quest's, not the stage tag's of the same chat; then the gauge
        // window's cards: no chip (a usage row has no actions), only the
        // card and its ASK key; then the stage's or the panel's rows
        let quests: &[crate::panel::Item] = if self.hud_shown && self.visible[QUESTS] {
            &self.quest_items
        } else {
            &[]
        };
        let gauges: &[crate::panel::Item] = if self.hud_shown && self.visible[GAUGE] {
            &self.gauge_items
        } else {
            &[]
        };
        // the log's lines bring the card as a quest row does, with no chip
        // ring or open hit (App::is_log tells them apart)
        let log: &[crate::panel::Item] = if self.hud_shown && self.visible[LOG] {
            &self.log_items
        } else {
            &[]
        };
        let notes: &[crate::panel::Item] = if !self.hud_shown && self.visible[NOTES] {
            &self.notes_items
        } else {
            &[]
        };
        type Place<'a> = &'a dyn Fn([f64; 4]) -> Rect;
        // the log is under the stage, so a stage row over a line comes first
        let sets: [(&[crate::panel::Item], Place, bool, bool); 5] = [
            (quests, &quest, true, true),
            (gauges, &gauge, false, false),
            (&b.items, &at, true, false),
            (log, &line, false, true),
            (notes, &note, false, false),
        ];
        let keep = &keep;
        sets.into_iter()
            .flat_map(|(items, place, tiled, is_quest)| {
                items.iter().filter_map(move |it| {
                    let rect = place(it.rect);
                    keep(&rect).then(|| chip::Entry {
                        key: it.key.clone(),
                        row: it.row.clone(),
                        rect,
                        tile: it.tile.filter(|_| tiled).map(|t| (place(t), t[2], t[3])),
                        quest: is_quest,
                    })
                })
            })
            .collect()
    }

    /// After a redraw, the ring goes with its row: a chat that finished
    /// re-sorts the list under a resting pointer, and the pointer on the
    /// ring's old place would hold it there (model::chip_target), between
    /// two rows and still opening the first. Its row gone, so is the chip,
    /// unless a key's blink is to end first (App::layout). A quest has no
    /// ring, and its card finds its row itself (App::quest_now). The ask's
    /// and a reload's line has no ring either: its card has the snapshot's
    /// words and answers, and goes with the line, the pointer on it or not.
    /// A VS Code task's card says what the task does now: it ends while the
    /// pointer rests there, and its keys are others then.
    pub(super) fn chip_follow(&mut self) {
        if let Some(row) = self
            .chip
            .entry
            .as_ref()
            .and_then(|e| self.row_of(&e.key))
            .filter(|r| model::row_task(r))
            .cloned()
            && let Some(e) = self.chip.entry.as_mut()
        {
            e.row = row;
        }
        if let Some(e) = self.chip.entry.as_mut().filter(|e| strip_asks(&e.row)) {
            let now = model::head_notices(&self.snap, ui::epoch_ms(), &clock::local_wall)
                .into_iter()
                .chain(
                    model::permits(&self.snap)
                        .into_iter()
                        .map(|p| model::permit_notice(p, &clock::local_wall)),
                )
                .chain(
                    model::reloads(&self.snap)
                        .into_iter()
                        .map(model::reload_notice),
                )
                .find(|r| eq(&model::s(r, "key"), &e.key));
            match now {
                Some(row) => e.row = row,
                None => self.hide_chip(),
            }
            return;
        }
        let Some(key) = self
            .chip
            .entry
            .as_ref()
            .filter(|e| !e.quest && e.tile.is_some())
            .map(|e| e.key.clone())
        else {
            return;
        };
        let now = self
            .entries()
            .into_iter()
            .find(|e| !e.quest && eq(&e.key, &key));
        match (now, self.chip.entry.as_mut()) {
            (Some(n), Some(e)) => (e.rect, e.tile) = (n.rect, n.tile),
            _ if !self.card.going => self.hide_chip(),
            _ => {}
        }
    }

    /// Update-ChatOverlayChip: the chip up for the row the pointer rests on.
    fn chip_check(&mut self, at: (i32, i32), down: bool, on_panel: bool) {
        if self.tile.as_ref().is_some_and(|t| t.moved) {
            return;
        }
        // someone writes in the card: it stays, and no other row takes it
        let held = self.write_owed() || self.card_up && self.compose_holds();
        let entries = if held {
            Vec::new()
        } else {
            self.entries_at(at)
        };
        let on_chip = self.visible[CHIP] && self.win_rect(CHIP).holds(at.0, at.1);
        let on_card = held || self.visible[CARD] && self.win_rect(CARD).holds(at.0, at.1);
        let (ux, uy) = self.units(CHIP, at);
        let part = self
            .placed_chip
            .as_ref()
            .filter(|_| on_chip)
            .map_or("", |p| chip::part_at(p, ux, uy));
        let c = chip::Check {
            entries: &entries,
            at,
            down,
            now: self.ms(),
            on_panel: on_panel && !held,
            on_chip,
            part,
            on_card,
            blocked: self.swipe_open.is_some()
                || self.pull_open.is_some()
                || self.pull_end.is_some()
                || matches!(
                    self.drag,
                    Some(Drag::Move { .. } | Drag::Size(_) | Drag::Swipe(_) | Drag::Pull { .. })
                ),
            collapsed: self.strip(),
            delay: self.delay(),
        };
        match self.chip.update(&c) {
            chip::Up::Idle => {}
            chip::Up::Gone => self.hide_chip(),
            chip::Up::Shown => {
                self.layout(self.pos[PANEL]);
                let (ux, uy) = self.units(CHIP, at);
                let part = self
                    .placed_chip
                    .as_ref()
                    .map_or("", |p| chip::part_at(p, ux, uy));
                self.chip.st.armed =
                    chip::armed_as_it_comes(self.win_rect(CHIP).holds(at.0, at.1), part);
                self.card_tick();
                self.wake();
            }
            chip::Up::Kept => {
                // the pointer come onto the card opens it, in the same layout
                if on_card {
                    self.card_open();
                }
                self.layout(self.pos[PANEL]);
            }
        }
    }

    /// One of a window's TouchAreas: pressed, released, cancelled, or the
    /// pointer in or out of it.
    pub(super) fn hit(&mut self, i: usize, id: &str, kind: &str) {
        // the menu's, which opens from the tray with the panel hidden too
        if i >= MENU {
            self.menu_hit(i - MENU, id, kind);
            return;
        }
        if !self.shown {
            return;
        }
        if kind == "down" {
            self.hide_tip();
            self.press_shut = false;
            if i != CARD {
                self.compose_leave();
            }
        }
        if self.switching() {
            return;
        }
        // a press anywhere but the open row's red or grey block shuts it - and
        // its menu with it, as a press outside: the click that does so opens
        // no menu on its release (App::menu_poll would otherwise see the row
        // shut first and not stamp it)
        if kind == "down"
            && self.swipe_open.as_ref().is_some_and(|o| {
                i != PANEL
                    || id.strip_prefix("bin:").or_else(|| id.strip_prefix("more:")) != Some(&o.key)
            })
        {
            if self.row_menu_up() {
                self.close_menu("press outside");
                self.menu_shut = Some(Instant::now());
            }
            self.close_open();
            self.press_shut = true;
        }
        // the same for the divider held open, but its "+"
        if kind == "down"
            && self
                .pull_open
                .as_ref()
                .is_some_and(|o| i != PANEL || id != o.group)
        {
            self.close_open();
            self.press_shut = true;
        }
        match i {
            PANEL => self.panel_hit(id, kind),
            BAR => self.bar_hit(id, kind),
            EDGES => self.edge_hit(id, kind),
            CHIP => self.chip_hit(id, kind),
            SAY => self.say_hit(id, kind),
            ASIDE => self.aside_hit(id, kind),
            NOTES => self.notes_hit(id, kind),
            CARD => self.card_hit(id, kind),
            FLAT => self.flat_hit(id, kind),
            QUESTS => self.quest_hit(id, kind),
            _ => {}
        }
    }

    /// The notes' strip's (notes.rs): a line with a tip says it as the
    /// pointer comes on it.
    fn notes_hit(&mut self, id: &str, kind: &str) {
        match kind {
            "enter" => {
                let key = id.strip_prefix("tip:").unwrap_or("");
                let tip = self
                    .notes_items
                    .iter()
                    .find(|it| !key.is_empty() && it.key == key)
                    .map(|it| it.tip.clone());
                if let Some(t) = tip.filter(|t| !t.is_empty()) {
                    self.want_tip(t);
                }
            }
            "leave" => self.hide_tip(),
            _ => {}
        }
    }

    /// The side card's middle, screen pixels, while it shows: where a
    /// driven hover or click puts the pointer.
    fn aside_middle(&self) -> Option<(i32, i32)> {
        let (x, y) = self.pos[ASIDE];
        let (w, h) = self.sizes[ASIDE];
        self.visible[ASIDE].then_some((x + w / 2, y + h / 2))
    }

    /// The side card's (aside.rs): a release on it puts the line away
    /// (App::line_dismiss) - the card shows every turn at once, so there is
    /// no next turn to click to.
    fn aside_hit(&mut self, id: &str, kind: &str) {
        if kind == "up" && id == "aside" && self.speech.is_some() {
            self.line_dismiss(ui::epoch_ms());
            self.redraw();
        }
    }

    /// The flatline's menu (flatlined.rs): the item under the pointer
    /// takes the bracket; a click, pressed and let go on the same item, is
    /// its pick - REBOOT AT RESET and ASK PER CHAT set the Cut off row as
    /// its own chips do, JACK OUT changes nothing - and the screen goes. A
    /// click off the menu is JACK OUT.
    fn flat_hit(&mut self, id: &str, kind: &str) {
        let Some(f) = self.flat.as_mut() else {
            return;
        };
        let item = crate::flatlined::MENU.iter().position(|m| m.0 == id);
        let picked = match kind {
            "enter" if item.is_some() => {
                f.hover = item;
                false
            }
            "leave" if item.is_some() && f.hover == item => {
                f.hover = None;
                false
            }
            "down" => {
                f.press = Some(id.to_string());
                return;
            }
            "cancel" => {
                f.press = None;
                return;
            }
            "up" if f.press.take().as_deref() == Some(id) => true,
            _ => return,
        };
        if picked {
            if let Some(v) = id
                .strip_prefix("flat:")
                .filter(|v| ["continue", "ask"].contains(v))
            {
                self.choice(&format!("cut:{v}"), Instant::now());
            }
            self.flat = None;
        }
        self.redraw();
    }

    /// The card's: a click, pressed and let go on the same part, on the
    /// card is its OPEN key's, opening its row's chat; on a key does the
    /// key's (App::key_click)
    pub(super) fn card_hit(&mut self, id: &str, kind: &str) {
        // a question's choices are ticked and held (app/choice.rs); a right
        // click on them is the menu's, as anywhere on the card
        if id.starts_with("choice:") && kind != "right" {
            return self.choice_hit(id, kind);
        }
        match kind {
            "right" => self.open_menu(false),
            "down" => {
                self.card_press = Some(id.to_string());
                self.hold_start(id, None);
                // the box's edge, round the input that takes its own
                if id == crate::card::compose::BOX {
                    self.scenes[CARD].invoke_ed_take();
                }
            }
            "cancel" => {
                self.card_press = None;
                self.hold_stop(None);
            }
            // a held key is done by its hold (App::hold_tick); let go
            // before, it is not
            "up" if self.card.hold.is_some_and(|h| h.vk.is_none()) => {
                self.card_press = None;
                self.hold_stop(None);
            }
            // let go off it is no click
            "up" if self.card_press.take().as_deref() == Some(id)
                && self
                    .cursor()
                    .is_some_and(|at| self.win_rect(CARD).holds(at.0, at.1)) =>
            {
                // the branch and context lines are the card's too
                if id == "card" || id.starts_with("meta:") {
                    // a gauge's card has no chat to open: its ASK key asks
                    let usage = self
                        .chip
                        .entry
                        .as_ref()
                        .is_some_and(|e| eq(&model::s(&e.row, "kind"), "usage"));
                    // the card's click is its OPEN key's, and blinks it
                    if !usage {
                        self.key_click("key:open");
                    }
                } else if let Some(run) = id.strip_prefix("fold:") {
                    // a chip of calls opens out or folds again: the chat
                    // stays shut
                    self.card_fold(run);
                } else if let Some(reply) = id.strip_prefix("reply:") {
                    // a reply: sent, the card kept
                    self.reply_send(reply);
                } else if id.starts_with("compose:") {
                    self.compose_click(id);
                } else if id == "talk:newest" {
                    // the button over the talk's foot: back to the newest,
                    // the chat stays shut
                    self.card.scroll = 0.0;
                    self.card.recall = None;
                    self.card.last_moved = Some(Instant::now());
                    self.layout(self.pos[PANEL]);
                } else {
                    self.key_click(id);
                }
            }
            // a reply under the pointer is lit, and not when it leaves
            "enter" | "leave" => {
                // the queue's line says what a click on it does
                if id == crate::card::compose::QUEUED {
                    if kind == "enter" {
                        let tip = self.queued_tip();
                        self.want_tip(tip);
                    } else if self
                        .tip_want
                        .as_ref()
                        .is_some_and(|(w, _)| w.ends_with(QUEUED_TIP))
                    {
                        self.hide_tip();
                    }
                    return;
                }
                // the branch and context lines say their words
                if id.starts_with("meta:") {
                    if kind == "enter" {
                        let words = self.meta_words(id);
                        if !words.is_empty() {
                            self.card.meta_tip = Some((id.to_string(), words.clone()));
                            self.want_tip(words);
                        }
                    } else if let Some((_, words)) = self.card.meta_tip.take_if(|m| m.0 == id)
                        && self.tip_want.as_ref().is_some_and(|(w, _)| *w == words)
                    {
                        self.hide_tip();
                    }
                    return;
                }
                let Some(reply) = id.strip_prefix("reply:") else {
                    return;
                };
                let now = (kind == "enter").then(|| reply.to_string());
                let tip = now.as_ref().and_then(|id| {
                    let e = self.chip.entry.as_ref()?;
                    let rs = model::card_replies(self.row_of(&e.key).unwrap_or(&e.row));
                    rs.into_iter().find(|r| r.id == id.as_str()).map(|r| r.tip)
                });
                if now.is_some() || self.card.reply_lit.as_deref() == Some(reply) {
                    self.card.reply_lit = now;
                    match tip.filter(|t| !t.is_empty()) {
                        Some(t) => self.want_tip(t),
                        None => self.hide_tip(),
                    }
                    self.layout(self.pos[PANEL]);
                }
            }
            _ => {}
        }
    }

    /// The queued line's tooltip: what a click does, under the line's own
    /// words where marks say them.
    fn queued_tip(&self) -> String {
        let line = self
            .chip
            .entry
            .as_ref()
            .and_then(|e| self.compose_view(&e.row))
            .map(|c| c.queued)
            .filter(|l| crate::card::compose::queued_time(l).is_some());
        match line {
            Some(l) => format!("{l}\n{QUEUED_TIP}"),
            None => QUEUED_TIP.into(),
        }
    }

    /// The words a mark line of the card stands for, its tooltip: the
    /// branch as the collector wrote it, or the context's (context_words);
    /// any other mark's are in its id (card::META_SAY).
    fn meta_words(&self, id: &str) -> String {
        if let Some(words) = id.strip_prefix(crate::card::META_SAY) {
            return words.to_string();
        }
        let Some(e) = self.chip.entry.as_ref() else {
            return String::new();
        };
        let row = self.row_of(&e.key).unwrap_or(&e.row);
        if id == crate::card::META_BRANCH {
            model::s(row, "branch")
        } else {
            model::context_words(row)
        }
    }

    /// A reply of the card's foot clicked (or the drive's `click <id>`):
    /// what it asks for (chip::answer) is sent, and the card stays, the
    /// reply drawn as sending until the row's state moves on
    /// (App::reply_settle). One that is no reply of the row now, or is
    /// queued already, sends nothing.
    pub(super) fn reply_send(&mut self, id: &str) {
        self.reply_settle();
        if self.card.reply_sent.is_some() || self.card.going {
            return;
        }
        let Some(key) = self.chip.entry.as_ref().map(|e| e.key.clone()) else {
            return;
        };
        let Some(row) = self
            .row_of(&key)
            .or(self.chip.entry.as_ref().map(|e| &e.row))
        else {
            return;
        };
        let Some(r) = model::card_replies(row)
            .into_iter()
            .find(|r| r.id == id && !r.queued)
        else {
            return;
        };
        let Some(click) = chip::answer(row, r.id) else {
            return;
        };
        let state = reply_state(row);
        // See it only opens the Queue window: there is no answer to wait on,
        // and it can be pressed again
        if !matches!(click, chip::Click::Permit(_)) {
            self.card.reply_sent = Some((key, r.id, state));
        }
        self.card.reply_lit = None;
        self.hide_tip();
        self.clicked(Some(click));
    }

    /// The reply clicked is drawn as sending only while the row's state
    /// is the one it was clicked in; when that moves on (the continue queued
    /// or taken back), the row is gone, or a task's window was not asked or
    /// did not answer (App::task_late), the replies are drawn again from
    /// the row.
    pub(super) fn reply_settle(&mut self) {
        let Some((key, _, state)) = &self.card.reply_sent else {
            return;
        };
        // moving from one row straight to another does not hide the card
        // (Up::Shown), so a send for the old row must not block the new one
        let moved = self.chip.entry.as_ref().is_none_or(|e| e.key != *key);
        let strip = self.chip.entry.as_ref().map(|e| &e.row);
        let row = self.row_of(key).or(strip.filter(|r| strip_asks(r)));
        if moved
            || row.is_none_or(|row| {
                reply_state(row) != *state || model::row_task(row) && !self.task_waits(key)
            })
        {
            self.card.reply_sent = None;
            self.card.reply_lit = None;
        }
    }

    /// A run of calls' chip clicked (card::In::open_runs): the run is opened
    /// out if it was folded, folded if it was open, and the card drawn again.
    fn card_fold(&mut self, run: &str) {
        let folds = &mut self.card.folds;
        match folds.iter().position(|k| k == run) {
            Some(at) => {
                folds.remove(at);
            }
            None => folds.push(run.to_string()),
        }
        self.layout(self.pos[PANEL]);
    }

    /// The wheel turned over the card, `dy` logical pixels, up the more: its
    /// talk scrolls back toward the older, down toward the newest, as far as
    /// it goes (card::Talk). A card whose talk fits takes none. Turned up
    /// with the talk already at its top (or fitting), and not within
    /// OLDER_GAP of a turn that moved it, it asks for the messages before
    /// (card_older): one flick must not reach the top and ask as well.
    pub(super) fn card_wheel(&mut self, dy: f64) {
        if !self.shown || !self.card_up {
            return;
        }
        if dy > 0.0 && self.card.scroll >= self.card.talk_max {
            // only an open card shows its talk: a shut one has no talk to be
            // at the top of, and an ask for it would load what is not seen
            if self.card.open
                && self
                    .card
                    .last_moved
                    .is_none_or(|t| t.elapsed() >= OLDER_GAP)
            {
                self.card_older();
            }
            return;
        }
        if self.card.talk_max <= 0.0 {
            return;
        }
        let to = (self.card.scroll + dy).clamp(0.0, self.card.talk_max);
        if to != self.card.scroll {
            self.card.scroll = to;
            // a place the reader has moved from is not put back over it
            // (App::card_recall)
            self.card.recall = None;
            self.card.last_moved = Some(Instant::now());
            self.layout(self.pos[PANEL]);
        }
    }

    /// One more page of the card's earlier talk asked of the host
    /// (`card <key> <more>`), one ask out at a time; a chat whose model has
    /// no `Older` (no transcript) has none. At the start of the chat there
    /// is nothing to ask: its top line says so. The talk is scrolled to its
    /// top (the clamp at layout), so the line that says it is loading shows.
    fn card_older(&mut self) {
        let Some((_, start)) = self.card.model.as_ref().and_then(older_of) else {
            return;
        };
        if self.card.more_at.is_some() {
            return;
        }
        // the scroll goes to the top below: a kept place is not put back
        // over it (App::card_recall)
        self.card.recall = None;
        if start {
            if !self.card.past_top {
                self.card.past_top = true;
                self.card.scroll = f64::INFINITY;
                self.layout(self.pos[PANEL]);
            }
            return;
        }
        self.card.older_failed = false;
        self.card.more += 1;
        self.card.more_at = Some(Instant::now());
        self.card.asked = Some(Instant::now());
        self.card.scroll = f64::INFINITY;
        let verb = card_verb(&self.card.key, self.card.more);
        self.cmd(&verb);
        self.layout(self.pos[PANEL]);
    }

    /// Character view's keys under the card for `row` (card::keys): Panel
    /// view's row menu without its Snooze - Open, Mark read or unread,
    /// Archive - and its bin's Delete. Each with its letter, its name and
    /// whether the row takes it now. A gauge's card has one key, ASK: a
    /// usage ask now, which the gauge window's click was. The letters are
    /// the game's and the keyboard's (App::card_shortcut): F to interact,
    /// R, and Z and X held.
    pub(super) fn card_keys(
        &self,
        row: &Value,
    ) -> Vec<(&'static str, &'static str, &'static str, bool)> {
        match model::s(row, "kind").to_ascii_lowercase().as_str() {
            "usage" => return vec![("key:ask", "F", "ASK", true)],
            // a status box's card only says: a chat's keys would all be dim
            "notice" => return Vec::new(),
            // a VS Code task's own, under a chat's ids for the keyboard and
            // the hold: R answers a held queue, and reads one that ended
            "task" => {
                let mut keys = vec![("key:open", "F", "OPEN", true)];
                if model::task_held(row) {
                    keys.push(("key:read", "R", "GO ON", true));
                } else if model::task_ended(row) {
                    keys.push(("key:read", "R", "READ", true));
                }
                let word = match model::s(row, "status").as_str() {
                    "waiting" => "CLEAR",
                    _ if model::task_ended(row) => "CLEAR",
                    // one being started is past that: stopped as it runs
                    "queued" if !model::t(row, "starting") => "REMOVE",
                    _ => "STOP",
                };
                let takes = self.task_takes_delete(&model::s(row, "key"));
                keys.push(("key:delete", "X", word, takes));
                return keys;
            }
            _ => {}
        }
        // a "(new chat)" row has the one key; no Read, Archive or Delete
        // (key_click finds none of theirs), and no chat to Open
        if model::row_new(row) {
            return vec![(
                "key:open",
                "F",
                "NEW CHAT",
                !model::s(row, "cwd").is_empty(),
            )];
        }
        let menu = crate::trayicon::row_menu(row);
        let on = |name: &str| menu.iter().any(|it| it.name == name && !it.grayed);
        let unread = model::t(row, "unread");
        vec![
            ("key:open", "F", "OPEN", model::row_openable(row)),
            if unread {
                ("key:read", "R", "READ", on("row-read"))
            } else {
                ("key:read", "R", "UNREAD", on("row-read"))
            },
            ("key:archive", "Z", "ARCHIVE", on("row-archive")),
            ("key:delete", "X", "DELETE", model::row_deletable(row)),
        ]
    }

    /// A key under the card clicked: what the row menu's item or the bin
    /// does. One the row does not take now blinks KEY_BLINKS times and
    /// stays dim (App::key_lit); nothing is sent. Archive and Delete send
    /// the row away at once, the card going after its key's blink; a quest deleted leaves its banner
    /// at the screen's left (App::done_start), one archived its QUEST FAILED
    /// (App::failed_start).
    fn key_click(&mut self, id: &str) {
        // a card on its way out takes no more
        if self.card.going {
            return;
        }
        let Some(row) = self.chip.entry.as_ref().map(|e| e.row.clone()) else {
            return;
        };
        let Some(&(id, _, _, ok)) = self.card_keys(&row).iter().find(|k| k.0 == id) else {
            return;
        };
        if !ok {
            if !self.card.refused.iter().any(|r| r.0 == id) {
                self.card.refused.push((id, ui::epoch_ms()));
            }
            self.layout(self.pos[PANEL]);
            return;
        }
        // taken: it blinks too, from this click, then is lit again
        self.card.pressed.retain(|r| r.0 != id);
        self.card.pressed.push((id, ui::epoch_ms()));
        self.layout(self.pos[PANEL]);
        let key = model::s(&row, "key");
        match id {
            "key:ask" => self.refresh_usage(),
            "key:open" => self.clicked(Some(chip::Click::Open)),
            "key:read" if model::task_ended(&row) => self.task_ask(&key, "read"),
            "key:read" if model::row_task(&row) => self.task_ask(&key, "go"),
            "key:read" => {
                let verb = if model::t(&row, "unread") {
                    "read"
                } else {
                    "unread"
                };
                self.cmd(&format!("{verb} {key}"));
            }
            // done at once; the card stays for the key's blink (CardUp::going)
            "key:archive" => {
                let quest = self.chip.entry.as_ref().is_some_and(|e| e.quest);
                self.card.going = true;
                // a quest archived leaves its QUEST FAILED banner, while
                // the row is still there to title it
                if quest {
                    self.failed_start(&key);
                }
                self.send_away(&key, &format!("archive {key}"));
            }
            "key:delete" => {
                let quest = self.chip.entry.as_ref().is_some_and(|e| e.quest);
                self.card.going = true;
                self.delete_row(&key, quest);
            }
            _ => {}
        }
    }

    /// ARCHIVE and DELETE are held to be done, not clicked.
    pub(super) fn held_key(id: &str) -> bool {
        matches!(id, "key:archive" | "key:delete")
    }

    /// A press on a key under the card, by the mouse (`vk` None) or the
    /// keyboard: ARCHIVE or DELETE the row takes starts its hold. One it
    /// does not take is refused at once by its key; the mouse's is at the
    /// let go, as any key's click.
    fn hold_start(&mut self, id: &str, vk: Option<u16>) {
        if !Self::held_key(id) || self.card.hold.is_some() || self.card.going {
            return;
        }
        let Some(row) = self.chip.entry.as_ref().map(|e| e.row.clone()) else {
            return;
        };
        let Some(&(id, _, _, ok)) = self.card_keys(&row).iter().find(|k| k.0 == id) else {
            return;
        };
        if !ok {
            if vk.is_some() {
                self.key_click(id);
            }
            return;
        }
        self.card.hold = Some(Hold {
            id,
            at: ui::epoch_ms(),
            vk,
        });
        self.layout(self.pos[PANEL]);
    }

    /// The hold let go before it was done, by the mouse (`vk` None) or by
    /// its key: nothing is done, the spinner gone.
    fn hold_stop(&mut self, vk: Option<u16>) {
        if self.card.hold.is_some_and(|h| h.vk == vk) {
            self.card.hold = None;
            self.layout(self.pos[PANEL]);
        }
    }

    /// The card's frame: a key held HOLD_MS does its deed; one whose
    /// keyboard key is up already is let go.
    pub(super) fn hold_tick(&mut self) {
        let Some(h) = self.card.hold else { return };
        if let Some(vk) = h.vk
            && !win32::key_down(vk)
        {
            self.hold_stop(Some(vk));
            return;
        }
        if ui::epoch_ms() - h.at >= HOLD_MS {
            self.card.hold = None;
            self.card_press = None;
            self.key_click(h.id);
        }
    }

    /// How far `id`'s hold has come at `now`, 0 to 1; 0 for none.
    pub(super) fn hold_part(&self, id: &str, now: i64) -> f64 {
        self.card.hold.filter(|h| h.id == id).map_or(0.0, |h| {
            ((now - h.at) as f64 / HOLD_MS as f64).clamp(0.0, 1.0)
        })
    }

    /// Whether the card's letters are the keyboard's with the pointer at
    /// `at`: only while it is on Character view's card or on what brought
    /// it up - a gauge card or a quest row, as the game's F on what is
    /// looked at. Typing anywhere else keeps them.
    pub(super) fn card_letters_at(&self, at: (i32, i32)) -> bool {
        self.card_up
            && self.hud_shown
            && !self.compose_holds()
            && self.visible[CARD]
            && (self.win_rect(CARD).holds(at.0, at.1)
                || self.visible[GAUGE] && self.on_region(GAUGE, at)
                || self.visible[QUESTS] && self.on_region(QUESTS, at)
                || self.visible[LOG] && self.on_region(LOG, at))
    }

    /// The card's F, R, Z and X taken as the keyboard's while `on` (the
    /// pointer on Character view's card), given back otherwise:
    /// RegisterHotKey takes a key from every program, so no longer than
    /// that.
    pub(super) fn card_shortcuts(&mut self, on: bool) {
        if on == self.card_keys_on {
            return;
        }
        self.card_keys_on = on;
        let Some(tray) = self.tray.as_mut() else {
            return;
        };
        for (id, vk) in trayicon::CARD_KEYS {
            if !on {
                tray.unregister(id);
                continue;
            }
            let k = model::Hotkey {
                mods: 0,
                vk,
                text: String::new(),
            };
            if !tray.register(id, &k) {
                selflog::line(&format!("ui: card key {vk:#x} is another program's"));
            }
        }
    }

    /// One of the card's keys pressed on the keyboard (trayicon::CARD_KEYS):
    /// the key under the card with its letter clicked, or for Z and X held
    /// (App::hold_start).
    pub(super) fn card_shortcut(&mut self, hotkey: i32) {
        let Some(&(_, vk)) = trayicon::CARD_KEYS.iter().find(|k| k.0 == hotkey) else {
            return;
        };
        let letter = char::from_u32(vk).map(String::from).unwrap_or_default();
        let Some(row) = self.chip.entry.as_ref().map(|e| e.row.clone()) else {
            return;
        };
        let Some(&(id, ..)) = self.card_keys(&row).iter().find(|k| k.1 == letter) else {
            return;
        };
        if Self::held_key(id) {
            self.hold_start(id, Some(vk as u16));
        } else {
            self.key_click(id);
        }
    }

    /// A key's strength at `now`: 1, or while a click's blink plays (a
    /// refused one's, CardUp::refused, or a taken one's, CardUp::pressed)
    /// out and back every KEY_BLINK ms KEY_BLINKS times; after it a refused
    /// key stays at KEY_DIM, a taken one is 1 again.
    pub(super) fn key_lit(&self, id: &str, now: i64) -> f64 {
        let span = 2 * KEY_BLINK * KEY_BLINKS;
        let refused = self.card.refused.iter().find(|r| r.0 == id);
        let blink = refused
            .or_else(|| self.card.pressed.iter().find(|r| r.0 == id))
            .map(|r| now - r.1)
            .filter(|&t| t < span);
        match blink {
            Some(t) if t / KEY_BLINK % 2 == 0 => 0.1,
            Some(_) => 1.0,
            None if refused.is_some() => KEY_DIM,
            None => 1.0,
        }
    }

    /// Before the keys are drawn at `now`: a blink not drawn yet starts
    /// now, and one under way loses the time past a step since the last
    /// frame. An open's spawn and the stage redrawn after it hold the UI
    /// half a second, longer than the whole blink: timed from the click,
    /// it was over before a frame showed it.
    pub(super) fn key_catch_up(&mut self, now: i64) {
        let span = 2 * KEY_BLINK * KEY_BLINKS;
        let last = self.card.keys_at.replace(now);
        for r in self
            .card
            .refused
            .iter_mut()
            .chain(self.card.pressed.iter_mut())
        {
            match last {
                Some(l) if r.1 <= l => {
                    let lost = now - l - KEY_BLINK;
                    if l - r.1 < span && lost > 0 {
                        r.1 += lost;
                    }
                }
                _ => r.1 = r.1.max(now),
            }
        }
    }

    /// The next step of a key's blink, epoch ms; None at rest.
    pub(super) fn key_wake(&self, now: i64) -> Option<i64> {
        self.card
            .refused
            .iter()
            .chain(&self.card.pressed)
            .filter(|r| now - r.1 < 2 * KEY_BLINK * KEY_BLINKS)
            .map(|r| now + KEY_BLINK - (now - r.1) % KEY_BLINK)
            .min()
    }

    fn panel_hit(&mut self, id: &str, kind: &str) {
        match kind {
            // the panel's or the HUD's marks and character: the menu
            "right" => self.open_menu(false),
            // the open row's red or grey block: the click is its release's
            "down" if id.starts_with("bin:") || id.starts_with("more:") => {}
            "up" if id.starts_with("bin:") => self.bin_click(&id["bin:".len()..]),
            "up" if id.starts_with("more:") => self.more_click(&id["more:".len()..]),
            // the held-open divider's "+": the click is its release's
            "down" if id.starts_with("new:") => {}
            "up" if id.starts_with("new:") => self.pull_click(id),
            // a divider's own "+": a click if it is let go unmoved, else what
            // the divider's press is
            "down" if id.starts_with("plus:") && !self.hud_shown && self.cursor().is_some() => {
                if let Some(at) = self.pressed_at() {
                    let group = &id["plus:".len()..];
                    self.press_divider(at, group);
                    self.plus_press = Some(group.to_string());
                }
            }
            "up" if id.starts_with("plus:") => self.plus_click(&id["plus:".len()..]),
            // a folder's divider: a pull if it moves mostly up or down, the
            // panel's move if sideways (tile_moves); let go unmoved, its title's
            // click
            "down" if id.starts_with("div:") && !self.hud_shown && self.cursor().is_some() => {
                if let Some(at) = self.pressed_at() {
                    let group = &id["div:".len()..];
                    self.press_divider(at, group);
                    self.title_press = (!self.press_shut).then(|| (group.to_string(), at));
                }
            }
            "up" if id.starts_with("div:") => {
                if self.drag.is_none() {
                    self.tile = None;
                }
                let on = self.hit_rect(id);
                self.title_click(&id["div:".len()..], on);
            }
            "down" => {
                // a gauge pressed: a click if it is let go unmoved. No chip
                // stands over one (a usage row has no actions, so Chip::show
                // leaves it down): the press is the panel's, never chip_hit's
                self.gauge_press = id.starts_with("usage:").then(|| id.to_string());
                // the folded panel's marks, the same: the next chat that
                // needs the user
                self.summary_press = id == "summary";
                // a tile or Recent line pressed: a swipe if it moves mostly
                // sideways, else the panel's move, and the ring's click if
                // it does not - the chip up over it or not, never the frame's
                if !self.hud_shown
                    && let Some(key) = id.strip_prefix("row:")
                    && let Some(at) = self.pressed_at()
                {
                    self.press_tile(at, Some(key.to_string()), true);
                    return;
                }
                self.start_move();
                self.mascot_press = id == "character" && self.drag.is_some();
            }
            // the press is a drag, and end_drag's to say; a gauge's is a
            // click if the pointer is on it still
            "up" if self.drag.is_none() => {
                // a row pressed and let go unmoved: a click, which
                // the panel has nothing for (the chip's ring opens)
                if self.tile.as_ref().is_some_and(|t| t.panel) {
                    self.tile = None;
                }
                if let Some(key) = self.gauge_press.take()
                    && let Some(at) = self.cursor()
                    && self
                        .entries()
                        .iter()
                        .any(|e| eq(&e.key, &key) && e.rect.holds(at.0, at.1))
                {
                    self.refresh_usage();
                }
            }
            "cancel" => {
                self.gauge_press = None;
                self.summary_press = false;
                self.title_press = None;
                self.plus_press = None;
                // a row's press survives a cancel while the button is still
                // down: a row's swipe starts a rebuild, and a rebuild under
                // the press cancels its TouchArea. The frame's cleanup drops
                // it once the button is really up
                if self.tile.as_ref().is_some_and(|t| t.panel) && !self.button_down() {
                    self.tile = None;
                }
            }
            // the marks say compact's words
            "enter" if id == "summary" => {
                let words = model::compact(&self.snap).1;
                self.want_tip(words);
            }
            "leave" => self.hide_tip(),
            _ => {}
        }
    }

    fn bar_hit(&mut self, id: &str, kind: &str) {
        match kind {
            "right" => self.open_menu(false),
            "down" if id == "bar" => self.start_move(),
            "up" => {
                let Some(at) = self.cursor() else { return };
                let (ux, uy) = self.units(BAR, at);
                let on = self
                    .ctl
                    .as_ref()
                    .map_or("", |c| controls::part_at(&c.hits, ux, uy));
                if on == id {
                    self.press_part(id);
                }
            }
            "enter" => {
                let tip = if id == "close" && self.tray.is_none() {
                    Some(controls::CLOSE_TIP_NO_TRAY)
                } else {
                    controls::tip(id, self.st.collapsed, self.queue_up())
                };
                if let Some(t) = tip {
                    self.want_tip(t.into());
                }
            }
            "leave" => self.hide_tip(),
            _ => {}
        }
    }

    /// A button or a choice in the controls clicked.
    pub(super) fn press_part(&mut self, id: &str) {
        let now = Instant::now();
        match id {
            // both views: Settings... is the menu's
            "gear" => self.open_menu(false),
            "max" => self.act("queue toggle", false),
            // the × minimizes to the tray; with no tray icon nothing could
            // bring a hidden panel back, so it closes as it always did (the
            // menu's Exit closes either way)
            "close" if self.tray.is_none() => self.cmd("close"),
            "close" => {
                self.act("hide", false);
                if !self.hide_told {
                    self.hide_told = true;
                    let key = self.hotkey_words();
                    let or = if key.is_empty() {
                        String::new()
                    } else {
                        format!(" or press {key}")
                    };
                    self.local_balloon(
                        &format!("Hidden. Click the tray icon{or} to show it again."),
                        6000,
                        "None",
                    );
                }
            }
            "fold" => self.act(
                if self.st.collapsed {
                    "expand"
                } else {
                    "collapse"
                },
                false,
            ),
            _ => self.choice(id, now),
        }
    }

    /// Claude, Codex and Copilot asked for usage now, the gauges pulsing
    /// until the ask is answered, or SPIN has gone.
    fn refresh_usage(&mut self) {
        self.cmd("refresh");
        self.spin_until = Some(Instant::now() + SPIN);
        self.wake();
    }

    /// A pick of a choice (`theme:`, `recent:`, `cut:`, `hud:`, `char:`):
    /// sent at once, shown as sent until the snapshot's config has it.
    pub(super) fn choice(&mut self, id: &str, now: Instant) {
        let Some((group, v)) = id.split_once(':') else {
            return;
        };
        match group {
            "theme" => {
                self.hold_send(Key::Theme, Val::Text(v.into()), now);
                self.hide_chip();
            }
            "recent" => {
                let k: i64 = if v == "off" {
                    0
                } else {
                    v.parse().unwrap_or(5)
                };
                self.hold_send(Key::Recent, Val::Int(k), now);
            }
            "cut" => {
                let a = match v {
                    "continue" => "on",
                    "ask" => "ask",
                    _ => "off",
                };
                self.hold_send(Key::Auto, Val::Text(a.into()), now);
            }
            "hud" | "char" => {
                let Some(k) = v.parse().ok().filter(|k| crate::app::HUD_SIZES.contains(k)) else {
                    return;
                };
                let key = if group == "hud" {
                    Key::HudSize
                } else {
                    Key::CharSize
                };
                self.hold_send(key, Val::Int(k), now);
            }
            _ => return,
        }
        self.redraw();
    }

    /// A drive `menu <rest>` no item answers: a setting the menu no longer
    /// holds (prefs::drive_pick), picked as its item picked it.
    fn drive_setting(&mut self, rest: &str) {
        let Some((name, pick)) = prefs::drive_pick(rest) else {
            return;
        };
        // as their items were not there, or greyed: a panel-only build has
        // no skin to ask for, and a drive starts Demo mode in a checkout
        // alone: elsewhere it could ask to install Python
        if (PANEL_ONLY && matches!(pick, Pick::Demo | Pick::Refresh))
            || (pick == Pick::Demo && super::demorun::checkout_tool(&self.data).is_none())
        {
            return;
        }
        selflog::line(&format!("ui: menu {name}"));
        match pick {
            Pick::Choice(id) => self.choice(id, Instant::now()),
            Pick::Preset(verb) => self.preset(verb),
            Pick::Anim(word) => self.animations_pick(word),
            Pick::Act(verb) => self.act(verb, false),
            Pick::Lines => {
                let v = Val::Flag(!self.panel_lines());
                self.act(&(prefs::spec(Key::PanelLines).verb)(&v), false);
            }
            Pick::Demo => self.demo(),
            Pick::Refresh => self.skin_verb("skin-refresh"),
        }
    }

    /// Opacity (`i` 0) or rows (1) moved to `v`: shown at once, sent once
    /// it rests (Set-ChatOverlayOpacity; the rows the same way).
    fn slide(&mut self, i: usize, v: f64) {
        if i == 0 {
            let v = (v.clamp(0.3, 1.0) * 100.0).round() / 100.0;
            if self.holds.resting(Key::Opacity) == Some(&Val::Num(v)) {
                return;
            }
            self.holds.hold(Key::Opacity, Val::Num(v), None);
        } else {
            let v = (v.round() as i64).clamp(1, 30);
            if self.holds.resting(Key::MaxRows) == Some(&Val::Int(v)) {
                return;
            }
            self.holds.hold(Key::MaxRows, Val::Int(v), None);
        }
        self.pending_at = Some(Instant::now());
        self.redraw();
    }

    /// A step of Panel opacity or Panel rows (`opacity:90`, `rows:8`):
    /// moved there and let rest at once.
    pub(super) fn preset(&mut self, verb: &str) {
        let Some((v, i)) = verb.split_once(':').and_then(|(g, v)| {
            let v: f64 = v.parse().ok()?;
            Some(if g == "opacity" {
                (v / 100.0, 0)
            } else {
                (v, 1)
            })
        }) else {
            return;
        };
        self.slide(i, v);
        self.send_pending();
    }

    /// The opacity and rows at rest: the opacity sent unless config.json
    /// has it, the rows whatever they are.
    fn send_pending(&mut self) {
        self.pending_at = None;
        let now = Instant::now();
        if let Some(v) = self.holds.resting(Key::Opacity).cloned() {
            if (v.num() - model::f(self.cfg(), "opacity")).abs() < 0.005 {
                self.holds.drop_hold(Key::Opacity);
            } else {
                self.hold_send(Key::Opacity, v, now);
            }
        }
        if let Some(v) = self.holds.resting(Key::MaxRows).cloned() {
            self.hold_send(Key::MaxRows, v, now);
        }
    }

    fn edge_hit(&mut self, id: &str, kind: &str) {
        let edge = id.strip_prefix("edge:").unwrap_or("");
        match kind {
            "down" => self.start_size(edge == "n"),
            "enter" if !self.strip() => {
                if self.hint != edge {
                    self.hint = edge.into();
                    self.layout(self.pos[PANEL]);
                }
            }
            "leave" if !matches!(self.drag, Some(Drag::Size(_))) && !self.hint.is_empty() => {
                self.hint.clear();
                self.layout(self.pos[PANEL]);
            }
            _ => {}
        }
    }

    fn chip_hit(&mut self, id: &str, kind: &str) {
        match kind {
            "down" => {
                self.chip.press(id, self.ms());
                if id == "open"
                    && let Some(at) = self.pressed_at()
                {
                    // a tile's chip presses a swipe, a stage tag's the stage's
                    // move
                    let row = self
                        .chip
                        .entry
                        .as_ref()
                        .filter(|_| !self.hud_shown)
                        .map(|e| e.key.clone());
                    self.press_tile(at, row, false);
                }
                self.layout(self.pos[PANEL]);
            }
            "up" => {
                if self.tile.take().is_some_and(|t| t.moved) {
                    self.chip.unpress();
                    return;
                }
                let Some(at) = self.cursor() else { return };
                let (ux, uy) = self.units(CHIP, at);
                let on = self
                    .placed_chip
                    .as_ref()
                    .map_or("", |p| chip::part_at(p, ux, uy));
                let c = self.chip.release(on, self.ms(), self.opening.is_some());
                self.clicked(c);
            }
            "cancel" => {
                self.tile = None;
                self.chip.unpress();
            }
            "enter" => {
                let tip = self
                    .chip
                    .acts
                    .iter()
                    .find(|a| a.id == id)
                    .map(|a| a.tip.clone());
                if let Some(t) = tip.filter(|t| !t.is_empty()) {
                    self.want_tip(t);
                }
            }
            "leave" => self.hide_tip(),
            _ => {}
        }
    }

    /// What a click on the chip, or on a reply of its card
    /// (App::reply_send), comes to.
    fn clicked(&mut self, c: Option<chip::Click>) {
        let Some(c) = c else {
            // click again: its face anew
            self.layout(self.pos[PANEL]);
            return;
        };
        let row = self.chip.entry.as_ref().map(|e| e.row.clone());
        match c {
            chip::Click::Open => {
                if let Some(row) = row {
                    // a "(new chat)" row opens an empty tab in its folder
                    if model::row_new(&row) {
                        self.new_chat(&model::s(&row, "cwd"), &model::s(&row, "key"));
                    } else if model::row_task(&row) {
                        self.task_show(&row);
                    } else {
                        self.open_row(&row);
                    }
                }
            }
            chip::Click::Ask(v, keys) if keys.is_empty() => self.cmd(v),
            chip::Click::Ask(v, keys) => self.cmd(&format!("{v} {keys}")),
            chip::Click::Reload(id, a) => self.cmd(&format!("reload-answer {id} {a}")),
            // the Queue window at that job, where alone it is answered
            chip::Click::Permit(job) => self.queue_open(Some(&format!("job:{job}"))),
            chip::Click::Auto(k, a) => self.cmd(&format!("auto-chip {k} {a}")),
            chip::Click::Task(act) => {
                if let Some(row) = row {
                    self.task_ask(&model::s(&row, "key"), act);
                }
            }
        }
        self.layout(self.pos[PANEL]);
    }

    // ---- drags -------------------------------------------------------------

    /// A press on the frame or the bar's grip: the panel moves
    /// with the pointer (Start-ChatOverlayGripDrag).
    fn start_move(&mut self) {
        if self.drag.is_some() {
            return;
        }
        let Some(at) = self.pressed_at() else { return };
        self.hide_chip();
        let (x, y) = self.pos[PANEL];
        self.drag = Some(Drag::Move {
            mx: at.0,
            my: at.1,
            x,
            y,
        });
        self.wake();
    }

    /// A press on an edge (Start-ChatOverlaySizeDrag): the rows and the
    /// Recent lines a drag comes to, from what is drawn now.
    fn start_size(&mut self, top: bool) {
        if self.drag.is_some() || self.strip() {
            return;
        }
        let (Some(b), Some(at)) = (self.built.as_ref(), self.pressed_at()) else {
            return;
        };
        let px = self.px();
        let max = self.max_rows();
        let drawn = b.rows as i64;
        let from = if drawn > 0 && drawn < max { drawn } else { max };
        let pool = (model::list(&self.snap, "recent").len()
            + model::list(&self.snap, "recentMore").len())
        .min(20) as i64;
        let recent_kept = self.recent_count();
        let d = model::Drag {
            rows: from,
            dy: 0.0,
            row_height: if b.row_h > 0.0 { b.row_h } else { 42.0 } * px,
            scale: px,
            collapsed: false,
            kept: max,
            top,
            open: model::list(&self.snap, "rows").len() as i64,
            recent_drawn: b.recent as i64,
            recent_pool: pool,
            recent_kept,
            recent_height: b.recent_h * px,
            head_height: (b.line + 7.0) * px,
        };
        let area = rect_of(self.work);
        let z = Size {
            d,
            my: at.1,
            rows: max,
            recent: recent_kept,
            top,
            cap: self.cap(),
            want: None,
            bottom: self.rect.bottom(),
            kept: max,
            recent_kept,
            area_y: area.y,
            area_bottom: area.bottom(),
        };
        self.hide_chip();
        self.drag = Some(Drag::Size(z));
        self.hint = if top { "n" } else { "s" }.into();
        self.wake();
        self.layout(self.pos[PANEL]);
    }

    /// A drag of an edge moved to the pointer's `y`
    /// (Update-ChatOverlaySizeDrag).
    fn size_to(&mut self, y: i32) {
        let Some(Drag::Size(z)) = self.drag.as_mut() else {
            return;
        };
        let mut d = z.d;
        d.dy = f64::from(y - z.my);
        let r = model::resize(&d);
        if z.top {
            z.want = Some(z.cap + r.grow);
        }
        if (r.rows, r.recent) == (z.rows, z.recent) {
            return;
        }
        z.rows = r.rows;
        z.recent = r.recent;
        let (top, bottom, area_y, area_bottom) = (z.top, z.bottom, z.area_y, z.area_bottom);
        self.redraw();
        if top {
            let px = self.px();
            let tall = self.sizes[PANEL].1;
            let units = self.built.as_ref().map_or(0.0, |b| b.height);
            let y =
                area_y.max((bottom - tall).min(area_bottom - ((units + 1.0) * px).ceil() as i32));
            if y != self.pos[PANEL].1 {
                self.layout((self.pos[PANEL].0, y));
            }
        }
    }

    /// The drag let go.
    pub(super) fn end_drag(&mut self) {
        let Some(drag) = self.drag.take() else { return };
        let now = Instant::now();
        let poked = std::mem::take(&mut self.mascot_press);
        let gauge = self.gauge_press.take();
        let summary = std::mem::take(&mut self.summary_press);
        match drag {
            Drag::Move { x, y, .. } => {
                let moved = self.pos[PANEL] != (x, y);
                // let go past a screen's edge, the stage comes back onto it
                if moved && self.hud_shown {
                    self.stage_onto_screen();
                }
                self.save_at();
                if moved && self.hud_shown {
                    // the quests make way for the stage where it was let go
                    self.redraw();
                }
                if moved {
                    self.user_line(Ev {
                        id: "drag",
                        count: 1,
                        user: true,
                        ..Ev::default()
                    });
                } else if gauge.is_some() {
                    self.refresh_usage();
                } else if summary {
                    self.next_chat();
                } else if poked && self.shown {
                    // a click on the character: the dialog opens, or, open,
                    // shuts (app/dialog.rs). It opens even with the lines
                    // muted: a click is asked for.
                    if self.talk.is_some() {
                        self.talk_close();
                    } else {
                        self.talk_open();
                    }
                }
                self.redraw();
            }
            Drag::Size(z) => {
                let on_edge = self.cursor().is_some_and(|at| {
                    self.visible[EDGES] && self.win_rect(EDGES).holds(at.0, at.1)
                });
                if !on_edge {
                    self.hint.clear();
                }
                if z.rows != z.kept {
                    self.hold_send(Key::MaxRows, Val::Int(z.rows), now);
                }
                if z.recent != z.recent_kept {
                    self.hold_send(Key::Recent, Val::Int(z.recent), now);
                }
                self.save_at();
                self.redraw();
            }
            Drag::Swipe(s) => self.swipe_let_go(s),
            Drag::Pull { group, my, at, .. } => self.pull_let_go(group, my, at),
        }
    }

    /// A press at `at` that may become a drag: the panel's from the ring, or
    /// the swipe's from `row`, a tile's or Recent line's key.
    /// `panel`: on the panel's own row, not the chip's ring.
    fn press_tile(&mut self, at: (i32, i32), row: Option<String>, panel: bool) {
        let (x, y) = self.pos[PANEL];
        self.tile = Some(Tile {
            mx: at.0,
            my: at.1,
            x,
            y,
            moved: false,
            row,
            group: None,
            panel,
        });
        self.wake();
    }

    /// A press on a folder's divider (panel_hit's `div:<group>`): a pull if
    /// it moves mostly up or down, the panel's move if sideways, and nothing
    /// if it does not move.
    fn press_divider(&mut self, at: (i32, i32), group: &str) {
        self.press_tile(at, None, true);
        if let Some(t) = self.tile.as_mut() {
            t.group = Some(group.to_string());
        }
    }

    // ---- the tile panel's swipe ---------------------------------------------

    /// A row's press moved sideways: the swipe begins at `at`. The chip
    /// goes, if it was up.
    fn start_swipe(&mut self, key: String, mx: i32, at: i32) {
        self.hide_chip();
        self.tile = None;
        // a row still going out from the last one goes now
        if let Some(e) = self.swipe_end.take()
            && e.end == End::Kill
        {
            self.drop_row(&e.key);
        }
        self.swipe_open = None;
        self.drag = Some(Drag::Swipe(Swipe {
            key,
            mx,
            at,
            drawn: -1,
        }));
        self.redraw();
    }

    /// The row of `key` in the snapshot: a chat's, or a Recent line.
    pub(super) fn row_of(&self, key: &str) -> Option<&serde_json::Value> {
        ["rows", "recent", "recentMore"]
            .into_iter()
            .flat_map(|k| model::list(&self.snap, k))
            .find(|r| eq(&model::s(r, "key"), key))
    }

    /// Whether the row of `key` cannot be deleted now (model::row_deletable),
    /// or is not on the panel. A VS Code task's Delete is its own.
    pub(super) fn row_refused(&self, key: &str) -> bool {
        !self.row_of(key).is_some_and(model::row_deletable) && !self.task_takes_delete(key)
    }

    /// The row of `key` gone from the list at once, not when the host's next
    /// snapshot says so - and kept gone from the snapshots after it that
    /// still have it (App::keep_dropped).
    fn drop_row(&mut self, key: &str) {
        // a made-up row of a scene is no row of the host's: its patches
        // would put it back at the next snapshot, so a patch takes it out
        // for good (Demo mode; the host never had it)
        let made_up = match self.cue.as_mut().filter(|_| super::made_up(key)) {
            Some(q) => {
                let p = serde_json::json!({ "rows": [{ "key": key, "remove": true }] });
                q.patches.push(super::demo::stamp(p, ui::epoch_ms()));
                true
            }
            None => false,
        };
        if !self.dropped.iter().any(|(k, ..)| eq(k, key)) {
            self.dropped
                .push((key.to_string(), Instant::now(), ui::epoch_ms()));
        }
        self.strip_row(key);
        // the snapshot read anew now, as a host's that dropped the row would
        // be, not at the next host write
        if made_up {
            self.resnap(false);
        }
    }

    /// A new snapshot's rows deleted here taken off it again; one it no
    /// longer has, or held DROP_HOLD, let go - and one the host says was
    /// not taken: a warn said of a delete or an archive about its key, come
    /// since the click (a refusal, or a step that did not finish,
    /// act::unfinished_delete), so the row stands again beside the words.
    pub(super) fn keep_dropped(&mut self, now: Instant) {
        let has = |snap: &serde_json::Value, key: &str| {
            ["rows", "recent", "recentMore"]
                .into_iter()
                .flat_map(|k| model::list(snap, k))
                .any(|r| eq(&model::s(r, "key"), key))
        };
        let kept = |snap: &serde_json::Value, key: &str, since: i64| {
            model::list(snap, "events").iter().any(|e| {
                model::s(e, "kind") == "said"
                    && matches!(model::s(e, "said").as_str(), "delete" | "archive")
                    && model::s(e, "tone") == "warn"
                    && eq(&model::s(e, "about"), key)
                    && e.get("at").and_then(serde_json::Value::as_i64).unwrap_or(0) >= since
            })
        };
        let snap = Rc::clone(&self.snap);
        self.dropped.retain(|(k, t, at)| {
            now.duration_since(*t) < super::DROP_HOLD && has(&snap, k) && !kept(&snap, k, *at)
        });
        for k in self
            .dropped
            .iter()
            .map(|(k, ..)| k.clone())
            .collect::<Vec<_>>()
        {
            self.strip_row(&k);
        }
    }

    fn strip_row(&mut self, key: &str) {
        for k in ["rows", "recent", "recentMore"] {
            if let Some(rows) = Rc::make_mut(&mut self.snap)
                .get_mut(k)
                .and_then(|r| r.as_array_mut())
            {
                rows.retain(|r| !eq(&model::s(r, "key"), key));
            }
        }
    }

    /// The pointer `dx` pixels from the press, as a pull in units.
    fn pull_of(&self, dx: i32) -> f64 {
        f64::from(dx) / self.px()
    }

    /// The swipe as the panel draws it: the held row, the one let go on its
    /// way out, back or open, or the one held open; None at rest.
    pub(super) fn swipe_now(&self) -> Option<crate::panel::Swipe> {
        // `out`: the row is on its way out, deleted, snoozed or archived: it
        // is never refused then, though its snapshot may say so; `kept`: it
        // goes out over grey
        let (key, pull, shut, open, out, kept) =
            match (&self.drag, &self.swipe_end, &self.swipe_open) {
                (Some(Drag::Swipe(s)), _, _) => (
                    s.key.clone(),
                    self.pull_of(s.at - s.mx),
                    0.0,
                    false,
                    false,
                    false,
                ),
                (_, Some(e), _) => {
                    let (pull, shut, _) = e.at(e.since.elapsed().as_millis() as i64);
                    (
                        e.key.clone(),
                        pull,
                        shut,
                        e.end == End::Open,
                        e.end == End::Kill,
                        e.kept,
                    )
                }
                (_, _, Some(o)) => (o.key.clone(), o.pull, 0.0, true, false, false),
                _ => return None,
            };
        let refused = !out && self.row_refused(&key);
        Some(crate::panel::Swipe {
            slid: crate::panel::swipe_slide(pull),
            key,
            pull,
            refused,
            shut,
            open,
            out,
            kept,
        })
    }

    /// A swipe followed to the pointer's x `at`: drawn anew for a change of
    /// it.
    fn swipe_to(&mut self, at: i32) {
        let Some(Drag::Swipe(s)) = self.drag.as_mut() else {
            return;
        };
        s.at = at;
        if at != s.drawn {
            s.drawn = at;
            self.redraw();
        }
    }

    /// A swiped row let go. Past the kill distance, and still on the list: an
    /// in-use row too - nothing sent: the row eases to the kill distance and
    /// stays open (with Windows' animations on; off, it just is), its red and
    /// grey blocks waiting for a click (bin_click, more_click). Short of it:
    /// nothing sent, and it springs back. The pull is where the row was
    /// last followed (`s.at`), not where the pointer is when the release is
    /// seen: a hand moving straight on, off the row, would turn a short
    /// swipe into a long one.
    fn swipe_let_go(&mut self, s: Swipe) {
        let pull = self.pull_of(s.at - s.mx);
        let kill = crate::panel::swipe_kill();
        let opened = pull.abs() >= kill && self.row_of(&s.key).is_some();
        if opened {
            self.swipe_open = Some(OpenRow {
                key: s.key.clone(),
                pull: pull.signum() * kill,
            });
        }
        if self.motion && (opened || pull != 0.0) {
            self.swipe_end = Some(SwipeEnd {
                key: s.key,
                pull,
                end: if opened { End::Open } else { End::Back },
                since: Instant::now(),
                kept: false,
            });
            self.wake();
        }
        self.redraw();
    }

    /// The open row's red block clicked: the bin's own `delete`, no second
    /// ask - the click is the confirm - and the row slides out and its slot
    /// closes (send_away). A release off the block is no click. A row in
    /// use has its bin locked: nothing sent, the row stays open, and the
    /// foot says why for IN_USE_SAY.
    fn bin_click(&mut self, key: &str) {
        if self.open_block(key, false).is_none() {
            return;
        }
        self.delete_row(key, false);
    }

    /// The one delete of a row, both views': Panel view's bin
    /// (App::bin_click) and Character view's DELETE key under the card
    /// (App::key_click) - so a fix to one is the other's. A row in use is
    /// refused: its IN USE said, nothing sent. Else, a quest's banner first
    /// (`quest`, App::done_start, while the row is still there to title it),
    /// then `delete <key>` and the row sent away (App::send_away); what the
    /// host makes of it comes back as its said (act::apply).
    pub(super) fn delete_row(&mut self, key: &str, quest: bool) {
        if self.row_refused(key) {
            let said = self.in_use_said(key);
            self.put_said(said);
            self.redraw();
            return;
        }
        // never the host's `delete`, which is a chat's
        if self.row_of(key).is_some_and(model::row_task) {
            self.task_delete(key);
            return;
        }
        if quest {
            self.done_start(key);
        }
        // the row as it stood: send_away takes it off the list
        let gone = self.row_of(key).map(crate::events::deleted);
        self.send_away(key, &format!("delete {key}"));
        if let Some(e) = gone {
            self.user_line(e);
        }
    }

    /// The IN USE said of the row of `key`, a refused delete's: it replaces
    /// any said showing, an "opening..." under way too, on purpose - the
    /// click was refused, the newer news.
    fn in_use_said(&self, key: &str) -> SaidSlot {
        let row = self.row_of(key);
        let title = model::format_title(&row.map(|r| model::s(r, "title")).unwrap_or_default(), 40);
        // another provider's chat is refused for what it is, not for use
        // (model::row_deletable): chatrm deletes a Claude chat's files only
        let provider = row.map(|r| model::s(r, "provider")).unwrap_or_default();
        let (text, word) = if row.is_some_and(|r| model::t(r, "stopping")) {
            (format!("'{title}' is being stopped already"), "STOPPING")
        } else if row.is_some_and(model::row_task) {
            // App::task_takes_delete
            (
                format!("'{title}': its VS Code window has not answered yet"),
                "WAIT",
            )
        } else if provider.is_empty() || eq(&provider, "claude") {
            (
                format!(
                    "'{title}' is in use - not deleted while it works, waits on you or runs in a terminal"
                ),
                "IN USE",
            )
        } else if eq(&provider, "copilotcli") && row.is_some_and(model::copilot_in_vscode) {
            (
                format!("'{title}': delete it in VS Code, where it is open"),
                "IN VS CODE",
            )
        } else if eq(&provider, "copilotcli") {
            (
                format!("'{title}': delete it in Copilot CLI with /session delete"),
                "IN CLI",
            )
        } else {
            (
                format!("'{title}' is not a Claude chat - only a Claude chat is deleted here"),
                "CLAUDE ONLY",
            )
        };
        SaidSlot {
            id: String::new(),
            said: crate::panel::Said {
                kind: "inuse".into(),
                tone: "dim".into(),
                text,
                about: key.into(),
                word: word.into(),
            },
            until: Instant::now() + IN_USE_SAY,
        }
    }

    /// The open row's grey block clicked: the row's menu opens under it
    /// (App::open_row_menu), the row staying open. A release off the block
    /// is no click.
    fn more_click(&mut self, key: &str) {
        if let Some(r) = self.open_block(key, true) {
            self.open_row_menu(key, r);
        }
    }

    /// A pick of the row's menu (App::menu_pick), the menu shut and its row
    /// sprung back already; `verb` names the row by its key, its second
    /// word. Open runs the chip's open and sends no verb; Mark read and
    /// Mark unread are the host's alone, the row staying on the list;
    /// Snooze and Archive send the row away - an Archive after the in-use
    /// refusal is checked once more, as the menu's items were fixed when it
    /// opened.
    pub(super) fn row_pick(&mut self, name: &str, verb: &str) {
        let key = verb.split(' ').nth(1).unwrap_or("").to_string();
        match name {
            "row-open" => {
                if let Some(row) = self.row_of(&key).cloned() {
                    self.open_row(&row);
                }
            }
            "row-read" => self.cmd(verb),
            "task-show" => {
                if let Some(row) = self.row_of(&key).cloned() {
                    self.task_show(&row);
                }
            }
            "task-go" => self.task_ask(&key, "go"),
            "task-clear" => self.task_ask(&key, "clear"),
            "task-read" => self.task_ask(&key, "read"),
            "task-queue" => self.task_queue(&key),
            "row-archive" if self.row_refused(&key) => {
                selflog::line("ui: archive refused: in use or gone");
            }
            _ => self.send_away(&key, verb),
        }
    }

    /// `verb` sent for the row of `key` and the row gone: it slides out and
    /// its slot closes (with Windows' animations on; off, the row just goes),
    /// from where it stands - open, or springing back from it - and the rows
    /// under it close up. A delete's ground is red, a snooze's or an
    /// archive's the grey of the dots block.
    pub(super) fn send_away(&mut self, key: &str, verb: &str) {
        let pull = self
            .swipe_now()
            .filter(|s| eq(&s.key, key))
            .map_or(0.0, |s| s.pull);
        self.send_away_from(key, verb, pull);
    }

    /// The desk device's banner for a chat deleted or archived here: from
    /// either view, though only Character view plays its own (App::gone_start).
    fn tell_device(&self, key: &str, verb: &str) {
        let delete = verb.starts_with("delete ");
        if (delete || verb.starts_with("archive "))
            && let Some(row) = self.row_of(key)
        {
            let title = model::quest_title(row);
            crate::device::ev::tell(&self.data, delete, key, &title, ui::epoch_ms());
        }
    }

    /// send_away from `pull` units, the row's pull as it stands.
    fn send_away_from(&mut self, key: &str, verb: &str, pull: f64) {
        if self.swipe_open.as_ref().is_some_and(|o| eq(&o.key, key)) {
            self.swipe_open = None;
        }
        self.tell_device(key, verb);
        self.cmd(verb);
        if self.motion && pull != 0.0 {
            // a spring back under way is a hair short of the open pull: the
            // ground is not bare for the first frames
            let pull = pull.signum() * pull.abs().max(crate::panel::swipe_kill());
            self.swipe_end = Some(SwipeEnd {
                key: key.to_string(),
                pull,
                end: End::Kill,
                since: Instant::now(),
                kept: !verb.starts_with("delete "),
            });
            self.wake();
        } else {
            self.swipe_end = None;
            self.drop_row(key);
        }
        self.redraw();
    }

    /// The red block (`more` false) or the grey one of the open row of
    /// `key`, screen pixels, `side` the way the row slid (+ right): the open
    /// distance split as panel::bin_rect and more_rect do, rounded to
    /// pixels; None with the row not drawn.
    fn block_screen(&self, key: &str, side: f64, more: bool) -> Option<Rect> {
        let e = self.entries().into_iter().find(|e| eq(&e.key, key))?;
        let px = self.px();
        let slot = [0.0, 0.0, f64::from(e.rect.w) / px, 0.0];
        let slid = side * crate::panel::swipe_kill();
        let [x, _, w, _] = if more {
            crate::panel::more_rect(slot, slid)
        } else {
            crate::panel::bin_rect(slot, slid)
        };
        Some(Rect::new(
            e.rect.x + (x * px).round() as i32,
            e.rect.y,
            (w * px).round() as i32,
            e.rect.h,
        ))
    }

    /// The red or grey block of the row of `key`, if it is the open row and
    /// the pointer is on the block.
    fn open_block(&self, key: &str, more: bool) -> Option<Rect> {
        let o = self.swipe_open.as_ref().filter(|o| eq(&o.key, key))?;
        let at = self.cursor()?;
        self.block_screen(key, o.pull.signum(), more)
            .filter(|r| r.holds(at.0, at.1))
    }

    /// The open row shut: it springs back (with Windows' animations on; off,
    /// it just is), nothing sent. A press elsewhere, Esc, or its menu
    /// shutting does it.
    pub(super) fn close_open(&mut self) {
        self.close_pull();
        let Some(o) = self.swipe_open.take() else {
            return;
        };
        let pull = self
            .swipe_end
            .as_ref()
            .filter(|e| eq(&e.key, &o.key))
            .map_or(o.pull, |e| e.at(e.since.elapsed().as_millis() as i64).0);
        self.swipe_end = (self.motion && pull != 0.0).then(|| SwipeEnd {
            key: o.key,
            pull,
            end: End::Back,
            since: Instant::now(),
            kept: false,
        });
        if self.swipe_end.is_some() {
            self.wake();
        }
        self.redraw();
    }

    /// A new snapshot: an open row it no longer has is let go; one it now
    /// calls busy stays open with its bin locked.
    pub(super) fn sync_open(&mut self) {
        // a divider held open whose folder the snapshot no longer has
        if self
            .pull_open
            .as_ref()
            .is_some_and(|o| self.hud_shown || self.pull_folder(&o.group).is_none())
        {
            self.pull_open = None;
        }
        let Some(key) = self.swipe_open.as_ref().map(|o| o.key.clone()) else {
            return;
        };
        if self.row_of(&key).is_none() || self.hud_shown {
            self.swipe_open = None;
            if self.swipe_end.as_ref().is_some_and(|e| eq(&e.key, &key)) {
                self.swipe_end = None;
            }
        }
    }

    /// A row let go, followed a frame: drawn anew, and over once it has
    /// slid out and shut, sprung back or opened - a deleted row then gone
    /// from the list.
    fn swipe_tick(&mut self) {
        let Some(e) = self.swipe_end.as_ref() else {
            return;
        };
        let (_, _, done) = e.at(e.since.elapsed().as_millis() as i64);
        if done
            && let Some(e) = self.swipe_end.take()
            && e.end == End::Kill
        {
            self.drop_row(&e.key);
        }
        self.redraw();
    }

    // ---- the tile panel's pull ----------------------------------------------

    /// A folder's divider pressed and moved mostly up or down: the pull
    /// begins. The chip goes, if it was up, and so does a swipe's row or
    /// another divider still held open or on its way.
    fn start_pull(&mut self, group: String, my: i32, at: i32) {
        self.hide_chip();
        self.tile = None;
        if let Some(e) = self.swipe_end.take()
            && e.end == End::Kill
        {
            self.drop_row(&e.key);
        }
        self.swipe_open = None;
        self.pull_end = None;
        self.pull_open = None;
        self.drag = Some(Drag::Pull {
            group,
            up: at < my,
            my,
            at,
            drawn: i32::MIN,
        });
        self.redraw();
    }

    /// The folder of `group` (a `hud::new_key`) in the snapshot, as its
    /// first chat has it - case kept, empty for one that has no `cwd` - or
    /// None for a folder it does not have.
    fn pull_folder(&self, group: &str) -> Option<String> {
        hud::folder_groups(&self.snap)
            .into_iter()
            .find(|g| hud::new_key(&g.key) == group)
            .map(|g| g.cwd)
    }

    /// The pull as the panel draws it: the held divider, the one let go on
    /// its way back, or the one held open; None at rest.
    pub(super) fn pull_now(&self) -> Option<crate::panel::Pull> {
        let (group, up, pull, open) = match (&self.drag, &self.pull_end, &self.pull_open) {
            (
                Some(Drag::Pull {
                    group, up, my, at, ..
                }),
                _,
                _,
            ) => (group.clone(), *up, self.pull_of(at - my).abs(), false),
            (_, Some(e), _) => {
                let (pull, _) = e.at(e.since.elapsed().as_millis() as i64);
                (e.group.clone(), e.up, pull, false)
            }
            (_, _, Some(o)) => (o.group.clone(), o.up, crate::panel::pull_kill(), true),
            _ => return None,
        };
        let refused = self
            .pull_folder(&group)
            .is_none_or(|cwd| cwd.trim().is_empty());
        Some(crate::panel::Pull {
            slid: crate::panel::pull_slide(pull),
            group,
            up,
            pull,
            open,
            refused,
        })
    }

    /// A pull followed to the pointer's y `at`, the way it goes - up or down
    /// - being the pointer's from the press: drawn anew for a change of it.
    fn pull_to(&mut self, at: i32) {
        let Some(Drag::Pull {
            up,
            my,
            at: now,
            drawn,
            ..
        }) = self.drag.as_mut()
        else {
            return;
        };
        *now = at;
        *up = at < *my;
        if at != *drawn {
            *drawn = at;
            self.redraw();
        }
    }

    /// A pulled divider let go. Past panel::pull_kill, and the folder still on
    /// the list: the slot stays open (at once - it is open as far as it goes
    /// by then), its "+" waiting for a click (pull_click). Short of it: it
    /// springs back, with Windows' animations on; off, it just is.
    fn pull_let_go(&mut self, group: String, my: i32, at: i32) {
        let at = self.cursor().map_or(at, |c| c.1);
        let pull = self.pull_of(at - my).abs();
        let up = at < my;
        if pull >= crate::panel::pull_kill() && self.pull_folder(&group).is_some() {
            self.pull_open = Some(PullOpen {
                group,
                up,
                opening: false,
            });
        } else if self.motion && pull != 0.0 {
            self.pull_end = Some(PullEnd {
                group,
                up,
                pull,
                since: Instant::now(),
            });
            self.wake();
        }
        self.redraw();
    }

    /// The divider held open let go: it springs back (with Windows'
    /// animations on; off, it just is), nothing sent. A press elsewhere or
    /// Esc does it (close_open).
    fn close_pull(&mut self) {
        let Some(o) = self.pull_open.take() else {
            return;
        };
        self.pull_end = self.motion.then(|| PullEnd {
            group: o.group,
            up: o.up,
            pull: crate::panel::pull_kill(),
            since: Instant::now(),
        });
        if self.pull_end.is_some() {
            self.wake();
        }
        self.redraw();
    }

    /// A divider let go on its way back, followed a frame: drawn anew, and
    /// over once it is at rest.
    fn pull_tick(&mut self) {
        let Some(e) = self.pull_end.as_ref() else {
            return;
        };
        if e.at(e.since.elapsed().as_millis() as i64).1 {
            self.pull_end = None;
        }
        self.redraw();
    }

    /// A hit's rect in screen pixels, as the panel drew it (cut to its box):
    /// the "+" slot of the held-open divider, or a divider.
    fn hit_rect(&self, id: &str) -> Option<Rect> {
        self.panel_prims()
            .iter()
            .find(|p| p.kind == 3 && &*p.id == id)
            .map(|p| self.prim_rect(p))
    }

    /// The panel's prims as the window shows them; none before the first draw.
    fn panel_prims(&self) -> &[crate::scene::Prim] {
        // App::redraw hands the built prims to the window and keeps only
        // last_prims, what the window shows; a test's build keeps its own
        match self.built.as_ref() {
            Some(b) if b.prims.is_empty() => &self.last_prims,
            Some(b) => &b.prims,
            None => &[],
        }
    }

    /// A panel prim's rect in screen pixels, cut to its box.
    fn prim_rect(&self, p: &crate::scene::Prim) -> Rect {
        let (x, y, w, h) = if p.boxed {
            (p.bx, p.by, p.bw, p.bh)
        } else {
            (p.x, p.y, p.w, p.h)
        };
        let px = self.px();
        let (x0, y0) = self.pos[PANEL];
        let r = |v: f32| (f64::from(v) * px).round() as i32;
        Rect::new(x0 + r(x), y0 + r(y), r(w), r(h))
    }

    /// A drive line's folder by name: its `new:` id, its key (a path, in any
    /// case) or its divider's name, in any case; its `hud::new_key`.
    fn pull_named(&self, name: &str) -> Option<String> {
        let key = hud::folder_key(name);
        hud::folder_groups(&self.snap)
            .into_iter()
            .find(|g| {
                hud::new_key(&g.key) == name || g.key == key || g.name.eq_ignore_ascii_case(name)
            })
            .map(|g| hud::new_key(&g.key))
    }

    /// The "+" of the held-open divider `group` clicked (its release, on its
    /// own `new:` hit): a new chat in the folder, the slot staying open with
    /// the wheel until the open is over (App::frame). A release off the slot
    /// is no click; a locked "+" (no `cwd`) sends nothing.
    fn pull_click(&mut self, group: &str) {
        if !self
            .pull_open
            .as_ref()
            .is_some_and(|o| o.group == group && !o.opening)
        {
            return;
        }
        let on = self
            .cursor()
            .zip(self.hit_rect(group))
            .is_some_and(|(at, r)| r.holds(at.0, at.1));
        let Some(cwd) = self.pull_folder(group).filter(|c| !c.trim().is_empty()) else {
            return;
        };
        if !on {
            return;
        }
        self.new_chat(&cwd, group);
        if self.wheel() == Some(group) {
            if let Some(o) = self.pull_open.as_mut() {
                o.opening = true;
            }
        } else {
            // an open already running: the chip said so, and the slot shuts
            self.close_open();
        }
    }

    /// The "+" at a divider's right end let go: pressed there, unmoved and
    /// still on it, a new chat in its folder, the wheel in the "+"'s place.
    fn plus_click(&mut self, group: &str) {
        let pressed = self.plus_press.take().is_some_and(|g| g == group);
        if self.drag.is_some() {
            return;
        }
        self.tile = None;
        let on = self
            .cursor()
            .zip(self.hit_rect(&format!("plus:{group}")))
            .is_some_and(|(at, r)| r.holds(at.0, at.1));
        if !(pressed && on) {
            return;
        }
        if let Some(cwd) = self.pull_folder(group).filter(|c| !c.trim().is_empty()) {
            self.new_chat(&cwd, group);
        }
    }

    /// The panel's corner kept where a drag left it - the HUD's stage's
    /// moved back to the panel's (App::hud_dx).
    pub(super) fn save_at(&mut self) {
        let (x, y) = self.pos[PANEL];
        let x = x - if self.hud_shown { self.hud_dx() } else { 0 };
        if self.st.x != Some(x) || self.st.y != Some(y) {
            self.st.x = Some(x);
            self.st.y = Some(y);
            self.save_place();
        }
    }

    /// The 16 ms timer on, while a drag, a pulse or the ring's fade wants it.
    pub(super) fn wake(&mut self) {
        if !self.frame_timer.running() {
            self.frame_timer
                .start(TimerMode::Repeated, Duration::from_millis(16), || {
                    super::with_app(|a| a.frame())
                });
        }
    }

    /// The left button down now: under the drive it is the drive's
    /// (row-press), down only between its row-press and row-release.
    pub(super) fn button_down(&self) -> bool {
        if self.drive.is_some() {
            self.drive_down
        } else {
            win32::left_button().0
        }
    }

    /// Every 16 ms while wanted: the drag followed, the gauges pulsed, the
    /// ring faded, the opening wheel turned; off once none of them is left.
    fn frame(&mut self) {
        let up = !self.button_down();
        if let Some(at) = self.cursor() {
            self.tile_moves(at, up);
            match self.drag {
                Some(_) if up => {
                    self.end_drag();
                    self.tile = None;
                }
                Some(Drag::Swipe(_)) => self.swipe_to(at.0),
                Some(Drag::Pull { .. }) => self.pull_to(at.1),
                Some(Drag::Move { mx, my, x, y }) => self.move_to((x + at.0 - mx, y + at.1 - my)),
                Some(Drag::Size(_)) => self.size_to(at.1),
                // a press on the panel's own row or the chip's ring let go
                // unmoved, its up lost to a redraw under it
                None if up && self.tile.is_some() => self.tile = None,
                None => {}
            }
        }
        let fading = self.chip.visible && self.chip.ring.moving(self.ms());
        // a row let go on its way out or back, a frame at a time
        if self.swipe_end.is_some() {
            self.swipe_tick();
        }
        // a divider let go on its way back, the same
        if self.pull_end.is_some() {
            self.pull_tick();
        }
        // the opening wheel's step, None with no open: one that moved, or a
        // wheel left after its open ended, is drawn anew. Character view has
        // one only on a new chat's "(new chat)" row (App::quest_wheel)
        let wheel = if self.hud_on() {
            self.quest_wheel()
        } else {
            self.wheel()
        }
        .map(|_| super::spin_step(self.ms()));
        // the "+" clicked held its slot open for the wheel: the open over,
        // the slot springs back
        if wheel.is_none() && self.pull_open.as_ref().is_some_and(|o| o.opening) {
            self.close_open();
        }
        // the gauges' pulse stepped, or ended, or in Character view an ask
        // went out or came back: drawn anew (which lays out)
        if self.pulse() != self.pulse_drawn
            || (self.hud_on() && self.spinning() != self.spun)
            || wheel != self.spin_drawn
        {
            self.redraw();
        } else if fading {
            self.layout(self.pos[PANEL]);
        }
        if self.drag.is_none()
            && (self.tile.is_none() || up)
            && !self.spinning()
            && !fading
            && self.swipe_end.is_none()
            && self.pull_end.is_none()
            && wheel.is_none()
        {
            self.frame_timer.stop();
            self.layout(self.pos[PANEL]);
        }
    }

    /// A press on the ring is the release's (chip_hit), and one on a row
    /// no more than a click, unless it moves past TILE_SLOP, `up` the
    /// button being up.
    fn tile_moves(&mut self, at: (i32, i32), up: bool) {
        let tile = self.tile.as_ref().map(|t| (t.mx, t.my, t.x, t.y, t.moved));
        if let Some((mx, my, x, y, false)) = tile
            && !up
            && ((at.0 - mx).abs() > TILE_SLOP || (at.1 - my).abs() > TILE_SLOP)
        {
            // the ring or the row pressed and moved: the panel dragged, the
            // chip along with it, unlit - but a tile's or a Recent line's,
            // moved mostly sideways, is a swipe - and a folder's divider,
            // moved mostly up or down, is a pull
            let swipes = (at.0 - mx).abs() > (at.1 - my).abs();
            let pulls = (at.1 - my).abs() > (at.0 - mx).abs();
            let (row, group) = self.tile.as_mut().map_or((None, None), |t| {
                t.moved = true;
                (t.row.take(), t.group.take())
            });
            self.plus_press = None;
            self.title_press = None;
            self.chip.unpress();
            self.chip.ring.set(false, true, self.ms());
            match (row.filter(|_| swipes), group.filter(|_| pulls)) {
                (Some(key), _) => self.start_swipe(key, mx, at.0),
                (None, Some(group)) => self.start_pull(group, my, at.1),
                (None, None) => self.drag = Some(Drag::Move { mx, my, x, y }),
            }
        }
    }

    /// The panel to `to`, the chip's row with it.
    fn move_to(&mut self, to: (i32, i32)) {
        let (dx, dy) = (to.0 - self.pos[PANEL].0, to.1 - self.pos[PANEL].1);
        if (dx, dy) == (0, 0) {
            return;
        }
        if let Some(e) = self.chip.entry.as_mut() {
            e.rect = Rect::new(e.rect.x + dx, e.rect.y + dy, e.rect.w, e.rect.h);
            if let Some(t) = e.tile.as_mut() {
                t.0 = Rect::new(t.0.x + dx, t.0.y + dy, t.0.w, t.0.h);
            }
        }
        self.layout(to);
    }

    // ---- tooltips ----------------------------------------------------------

    /// Character view has no tooltips: the game's HUD shows none.
    pub(super) fn want_tip(&mut self, text: String) {
        if self.hud_shown {
            self.hide_tip();
        } else if self.tip_want.as_ref().is_none_or(|(t, _)| *t != text) {
            self.hide_tip();
            self.tip_want = Some((text, Instant::now()));
        }
    }

    pub(super) fn hide_tip(&mut self) {
        self.tip_want = None;
        self.tip_menu = None;
        self.tip_up = None;
        if let Some(t) = self.tip.as_mut() {
            t.hide();
        }
    }

    /// A tooltip up once the pointer rests, down after a while.
    fn tip_poll(&mut self) {
        if self.tip_up.is_some_and(|t| t.elapsed() >= SHOW_TIP) {
            self.tip_up = None;
            if let Some(t) = self.tip.as_mut() {
                t.hide();
            }
            return;
        }
        let Some((text, since)) = self.tip_want.clone() else {
            return;
        };
        if self.hud_shown {
            self.hide_tip();
            return;
        }
        if self.tip_up.is_some() || since.elapsed() < TIP_REST || self.drag.is_some() {
            return;
        }
        let Some(at) = self.cursor() else { return };
        let dy = (20.0 * self.px()).round() as i32;
        let (x, y) = self
            .tip_menu
            .and_then(|(k, r)| self.menu_tip_spot(k, r))
            .unwrap_or((at.0, at.1 + dy));
        if let Some(t) = self.tip.as_mut() {
            t.show(&text, x, y);
        }
        self.tip_up = Some(Instant::now());
    }

    // ---- the drive seam ----------------------------------------------------

    /// CHATQ_PANEL_DRIVE: the file's lines, each acted on once, the file
    /// then gone - a test's pointer, tray and hotkeys.
    pub(super) fn drive_poll(&mut self) {
        let Some(path) = self.drive.clone() else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let _ = std::fs::remove_file(&path);
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            selflog::line(&format!(
                "ui drive: {}",
                line.split(' ').next().unwrap_or("")
            ));
            self.drive_line(line);
        }
        self.write_ui(true);
    }

    /// A drive line's row of `key`, and a point `off` units from the middle
    /// of its tile, in screen pixels.
    fn row_point(&self, key: &str, off: (f64, f64)) -> Option<((i32, i32), chip::Entry)> {
        let e = self.entries().into_iter().find(|e| eq(&e.key, key))?;
        let t = e.tile.map_or(e.rect, |t| t.0);
        let px = self.px();
        let at = (
            t.x + t.w / 2 + (off.0 * px).round() as i32,
            t.y + t.h / 2 + (off.1 * px).round() as i32,
        );
        Some((at, e))
    }

    pub(super) fn drive_line(&mut self, line: &str) {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "hover" => {
                self.drive_gauges(rest);
                self.fake = match rest {
                    "-" => None,
                    "bar" => Some((
                        self.pos[BAR].0 + self.sizes[BAR].0 / 2,
                        self.pos[BAR].1 + (controls::BAR_H * self.px() / 2.0) as i32,
                    )),
                    // the side card's middle (aside.rs), while it shows
                    "aside" => self.aside_middle(),
                    // the HUD's first mark, where on_hud takes the pointer
                    "hud" => self.regions[PANEL]
                        .as_ref()
                        .and_then(|rs| rs.first())
                        .map(|r| {
                            let (x0, y0) = self.origin(PANEL);
                            (x0 + (r.left + r.right) / 2, y0 + (r.top + r.bottom) / 2)
                        }),
                    key => self
                        .entries()
                        .iter()
                        .find(|e| eq(&e.key, key))
                        .map(|e| (e.rect.x + e.rect.w / 2, e.rect.y + e.rect.h / 2)),
                };
            }
            "type" => self.compose_type(rest),
            // a file in data/ answers no question
            "click" if rest == "compose:send" && self.send_answers() => {
                selflog::line("ui drive: compose:send: a question's answer is the user's alone");
            }
            "click" if rest.starts_with("compose:") => self.compose_click(rest),
            "click" if rest == "open" => {
                let now = self.ms();
                self.chip.st.armed = true;
                self.chip.press(rest, now);
                let c = self.chip.release(rest, now, self.opening.is_some());
                self.clicked(c);
            }
            // the answers are replies in the row's card: the same send as a
            // click on one
            "click"
                if matches!(
                    rest,
                    "ask-go"
                        | "ask-leave"
                        | "reload-go"
                        | "reload-later"
                        | "permit-see"
                        | "task-go"
                        | "task-clear"
                        | "dont"
                        | "continue"
                ) =>
            {
                self.reply_send(rest)
            }
            "click" => self.press_part(rest),
            // a key under the hovered card clicked, as its blink-and-send
            // is (App::key_click); the hold ARCHIVE and DELETE take of a
            // real press is skipped. `click key:delete` reaches no key:
            // press_part knows only the controls
            "key" => {
                if self.chip.entry.is_none() {
                    selflog::line("ui drive: key: no card up");
                }
                match rest.strip_prefix("fold:") {
                    // a fold chip's click, as card_hit's: not the card's
                    // key, the chat stays shut
                    Some(run) => self.card_fold(run),
                    None => self.key_click(rest),
                }
            }
            // an item by its name, else by its verb: a Skin menu pack is
            // `menu skin <id>`, all its packs sharing the one name; the open
            // menu's first (a row's `menu snooze s:1 4h`), shut as a click
            // on it shuts it, else the tray's as it would open. A greyed item
            // takes no click (App::menu_press), so it is passed over here.
            // No item: a setting the menu no longer holds (drive_setting)
            "menu" => {
                let find = |items: &[trayicon::Item]| {
                    let all = trayicon::flat(items);
                    all.iter()
                        .filter(|i| !i.grayed)
                        .find(|i| !i.name.is_empty() && i.name == rest)
                        .or_else(|| {
                            all.iter()
                                .filter(|i| !i.grayed)
                                .find(|i| !i.verb.is_empty() && i.verb == rest)
                        })
                        .map(|i| (i.name, i.verb.clone()))
                };
                let shown = self.menu_shown().and_then(|items| find(&items));
                let from_open = shown.is_some();
                if let Some((name, verb)) = shown.or_else(|| find(&self.menu(true))) {
                    if from_open {
                        self.close_menu("driven");
                    }
                    self.menu_pick(name, &verb);
                } else {
                    self.drive_setting(rest);
                }
            }
            // the menu itself, as a right click opens it, a key on it, and
            // shut
            "right" | "menu-open" => self.open_menu(false),
            "menu-key" => {
                if let Some(k) = menu::Key::named(rest) {
                    self.menu_key(k);
                }
            }
            "menu-close" => self.close_menu("driven"),
            "hotkey" => self.tray(trayicon::Ev::Hotkey(match rest {
                "console" => trayicon::CONSOLE,
                "disguise" => trayicon::DISGUISE,
                "next" => trayicon::NEXT,
                _ => trayicon::MAIN,
            })),
            // the query's answer in its place, seen at the next tick: on is
            // a D3D full screen (3), off accepting notifications (5), fail a
            // query that failed, and a number that state itself
            "full-screen" => {
                self.fake_full = match rest {
                    "on" => Some(3),
                    "off" => Some(5),
                    "fail" => None,
                    n => n.parse().ok(),
                }
            }
            // the box's reply i picked, as a click on it
            "say-pick" => {
                if let Ok(i) = rest.parse() {
                    self.say_pick(i);
                }
            }
            // the character clicked: pressed at its middle by its own hit
            // and let go unmoved, so end_drag opens (or shuts) the dialog
            "character-click" => match self.mascot_rect() {
                Some(r) => {
                    self.fake = Some((r.x + r.w / 2, r.y + r.h / 2));
                    self.drive_down = true;
                    self.hit(PANEL, "character", "down");
                    self.drive_down = false;
                    self.frame();
                    self.fake = None;
                }
                None => selflog::line("ui drive: character-click: no character"),
            },
            // the side card clicked: let go at its middle on its own hit,
            // as App::aside_hit takes a release
            "aside-click" => match self.aside_middle() {
                Some(at) => {
                    self.fake = Some(at);
                    self.hit(ASIDE, "aside", "up");
                    self.frame();
                    self.fake = None;
                }
                None => selflog::line("ui drive: aside-click: no side card"),
            },
            // Esc or a click elsewhere, which the drive cannot make
            "talk-close" => self.talk_close(),
            "balloon-click" => self.tray(trayicon::Ev::BalloonClick),
            "tray-left" => self.tray(trayicon::Ev::Left),
            "edge" => {
                let (edge, dy) = rest.split_once(' ').unwrap_or((rest, "0"));
                let dy: i32 = dy.parse().unwrap_or(0);
                let start = (
                    self.rect.x + self.rect.w / 2,
                    if edge == "n" {
                        self.rect.y
                    } else {
                        self.rect.bottom()
                    },
                );
                self.fake = Some(start);
                self.start_size(edge == "n");
                self.size_to(start.1 + dy);
                self.end_drag();
                self.fake = None;
            }
            // a gauge's card up and its ASK key clicked (the gauge window
            // itself lets clicks through)
            "gauge-click" => {
                let key = format!("usage:{}", rest.to_lowercase());
                self.drive_gauges(&key);
                match self.entries().into_iter().find(|e| eq(&e.key, &key)) {
                    Some(e) => {
                        self.chip.st.key = e.key.clone();
                        self.chip.entry = Some(e);
                        self.key_click("key:ask");
                    }
                    None => selflog::line("ui drive: gauge-click: no such gauge"),
                }
            }
            // a row, a tile of the tile panel, pulled by the held button:
            // pressed on the row's own hit, with no chip up, moved to an
            // offset in units from the row's middle, let go. The press is
            // panel_hit's, the move and the release App::frame's
            "row-press" => match self.row_point(rest, (0.0, 0.0)) {
                Some((at, _)) => {
                    self.fake = Some(at);
                    self.drive_down = true;
                    self.chip.entry = None;
                    self.hit(PANEL, &format!("row:{rest}"), "down");
                }
                None => selflog::line("ui drive: row-press: no such row"),
            },
            "row-move" => {
                let mut p = rest.rsplitn(3, ' ');
                let num = |v: Option<&str>| v.and_then(|v| v.trim().parse().ok()).unwrap_or(0.0);
                let (dy, dx) = (num(p.next()), num(p.next()));
                if let Some((at, _)) = self.row_point(p.next().unwrap_or(""), (dx, dy)) {
                    self.fake = Some(at);
                    self.frame();
                }
            }
            "row-release" => {
                self.drive_down = false;
                self.frame();
                self.hit(PANEL, "row", "up");
                self.fake = None;
            }
            // the open row's red or grey block clicked: pressed and let go on
            // it, by the block's own hit; `rest` names the row, else the open one
            "bin-click" | "more-click" => {
                let more = word == "more-click";
                let open = self.swipe_open.as_ref().map(|o| (o.key.clone(), o.pull));
                let at = open
                    .as_ref()
                    .filter(|(k, _)| rest.is_empty() || eq(k, rest))
                    .and_then(|(k, pull)| {
                        Some((k.clone(), self.block_screen(k, pull.signum(), more)?))
                    });
                match at {
                    Some((key, r)) => {
                        self.fake = Some((r.x + r.w / 2, r.y + r.h / 2));
                        let id = format!("{}:{key}", if more { "more" } else { "bin" });
                        self.hit(PANEL, &id, "down");
                        self.hit(PANEL, &id, "up");
                        self.fake = None;
                    }
                    None => selflog::line(&format!("ui drive: {word}: no open row")),
                }
            }
            // a folder's divider pulled by the held button: pressed on its
            // own `div:` hit, moved `dy` units (and `dx` sideways, the first
            // move) from where it was pressed, let go. The press is
            // panel_hit's, the move and the release App::frame's
            "pull-press" => {
                let found = self.pull_named(rest).and_then(|g| {
                    let r = self.hit_rect(&format!("div:{g}"))?;
                    Some((g, r))
                });
                match found {
                    Some((g, r)) => {
                        self.fake = Some((r.x + r.w / 2, r.y + r.h / 2));
                        self.drive_down = true;
                        self.chip.entry = None;
                        self.hit(PANEL, &format!("div:{g}"), "down");
                    }
                    None => selflog::line("ui drive: pull-press: no such divider"),
                }
            }
            "pull-move" => {
                let mut p = rest
                    .split(' ')
                    .map(|v| v.trim().parse::<f64>().unwrap_or(0.0));
                let (dy, dx) = (p.next().unwrap_or(0.0), p.next().unwrap_or(0.0));
                let from = match (&self.tile, &self.drag) {
                    (Some(t), _) => Some((t.mx, t.my)),
                    (_, Some(Drag::Pull { my, .. })) => self.fake.map(|f| (f.0, *my)),
                    _ => None,
                };
                if let Some((x, y)) = from {
                    let px = self.px();
                    self.fake = Some((x + (dx * px).round() as i32, y + (dy * px).round() as i32));
                    self.frame();
                }
            }
            "pull-release" => {
                self.drive_down = false;
                self.frame();
                self.hit(PANEL, "div", "up");
                self.fake = None;
            }
            // the held-open divider's "+" clicked: pressed and let go on it,
            // by its own `new:` hit; `rest` names the folder, else the open one
            "new-click" => {
                let group = match rest {
                    "" => self.pull_open.as_ref().map(|o| o.group.clone()),
                    name => self.pull_named(name),
                };
                let found = group
                    .filter(|g| self.pull_open.as_ref().is_some_and(|o| o.group == *g))
                    .and_then(|g| {
                        let r = self.hit_rect(&g)?;
                        Some((g, r))
                    });
                match found {
                    Some((g, r)) => {
                        self.fake = Some((r.x + r.w / 2, r.y + r.h / 2));
                        self.hit(PANEL, &g, "down");
                        self.hit(PANEL, &g, "up");
                        self.fake = None;
                    }
                    None => selflog::line("ui drive: new-click: no open slot"),
                }
            }
            // the pointer on a divider, then a click on the "+" that brings
            "plus-click" => {
                let mid = |r: Rect| (r.x + r.w / 2, r.y + r.h / 2);
                let group = self.pull_named(rest);
                if let Some(r) = group
                    .as_ref()
                    .and_then(|g| self.hit_rect(&format!("div:{g}")))
                {
                    self.fake = Some(mid(r));
                    self.divider_check(self.fake);
                }
                let id = group.map(|g| format!("plus:{g}"));
                match id.and_then(|id| Some((self.hit_rect(&id)?, id))) {
                    Some((r, id)) => {
                        self.fake = Some(mid(r));
                        self.hit(PANEL, &id, "down");
                        self.hit(PANEL, &id, "up");
                    }
                    None => selflog::line("ui drive: plus-click: no such +"),
                }
                self.fake = None;
            }
            "move" => {
                let (dx, dy) = rest.split_once(' ').unwrap_or((rest, "0"));
                let (dx, dy): (i32, i32) = (dx.parse().unwrap_or(0), dy.parse().unwrap_or(0));
                let (x, y) = self.pos[PANEL];
                self.fake = Some((x, y));
                self.start_move();
                self.move_to((x + dx, y + dy));
                self.end_drag();
                self.fake = None;
            }
            _ => selflog::line(&format!("ui drive: no such line: {word}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_800_000_000_000;

    /// The PC locked (no cursor to read): the pointer is off the panel,
    /// not frozen on it where it was before the lock.
    #[test]
    fn no_cursor_counts_the_pointer_off_the_panel() {
        assert_eq!(pointer_seen(true, None), None);
        assert_eq!(pointer_seen(true, Some((5, 6))), Some((5, 6)));
    }

    /// The panel hidden (by hand, by a full screen, closing): the pointer
    /// is off it too, wherever the cursor is.
    #[test]
    fn a_hidden_panel_has_no_pointer_on_it() {
        assert_eq!(pointer_seen(false, Some((5, 6))), None);
        assert_eq!(pointer_seen(false, None), None);
    }

    /// hover's read (App::pointer_at): a pointer on the panel as it hides
    /// or the cursor goes is off it - no longer under way - and a shown
    /// panel with a cursor keeps it.
    #[test]
    fn a_pointer_on_a_panel_that_hides_or_loses_the_cursor_leaves_it() {
        let mut a = super::super::test_app("pointer-gone");
        a.shown = true;
        a.pointer_in = true;
        assert_eq!(a.pointer_at(Some((5, 6))), Some((5, 6)));
        assert!(a.pointer_in);
        assert_eq!(a.pointer_at(None), None);
        assert!(!a.pointer_in);
        assert!(!a.under_way_of().contains(&"pointer"));
        a.pointer_in = true;
        a.shown = false;
        assert_eq!(a.pointer_at(Some((5, 6))), None);
        assert!(!a.pointer_in);
    }

    /// Character view's bar, up under the pointer, stays where it came up
    /// when the face changes (each face's art its own top), so the pointer
    /// on it keeps it and the click lands; off it, the bar takes the new
    /// face's art.
    #[test]
    fn a_face_change_does_not_move_the_hud_bar_from_under_the_pointer() {
        let mut a = super::super::test_app("bar-holds-face");
        a.hud_shown = true;
        a.rect = Rect::new(1000, 300, 400, 312);
        a.built = Some(crate::panel::Built {
            prims: Vec::new(),
            width: 400.0,
            height: 312.0,
            items: Vec::new(),
            rows: 0,
            recent: 0,
            row_h: 0.0,
            recent_h: 0.0,
            line: 0.0,
            mascot: None,
            mascot_at: Some([100.0, 100.0, 200.0, 200.0]),
        });
        // idle's art, then pleased's: higher and further right
        a.stage_marks.2 = [186.0, 121.0, 286.0, 309.0];
        let m = a.mascot_rect().unwrap();
        let on = (m.x + m.w / 2, m.y + m.h / 2);
        a.hud_bar_check(Some(on));
        assert!(a.hud_bar_hover, "the pointer on the character: the bar up");
        let up = a.hud_bar_target().1;
        a.stage_marks.2 = [176.0, 78.0, 330.0, 330.0];
        assert_eq!(a.hud_bar_target().1, up, "the face changed: the bar stays");
        a.hud_bar_check(Some(on));
        assert_eq!(a.hud_bar_target().1, up, "and stays on the next poll");
        a.hud_bar_check(None);
        assert!(!a.hud_bar_hover);
        assert_ne!(a.hud_bar_target().1, up, "off it: the new face's art");
    }

    /// A click on the character - pressed on it, let go unmoved - opens
    /// the dialog and pokes nothing, the lines muted or not; a press that
    /// moved the panel is a drag and opens nothing.
    #[test]
    fn a_plain_click_on_the_character_talks_and_never_pokes() {
        let mut a = super::super::test_app("pointer-click-talks");
        a.shown = true;
        a.st.disguise = None;
        a.st.collapsed = false;
        let (x, y) = a.pos[PANEL];
        let press = |a: &mut App, moved: i32| {
            a.mascot_press = true;
            a.drag = Some(Drag::Move {
                mx: x,
                my: y,
                x: x + moved,
                y,
            });
            a.end_drag();
        };
        press(&mut a, 7);
        assert!(a.talk.is_none(), "a drag");
        press(&mut a, 0);
        assert!(a.talk.is_some(), "a click");
        assert!(a.said.is_none(), "no poke said");
        press(&mut a, 0);
        assert!(a.talk.is_none(), "the second click shuts it");
    }

    /// A rest of 1.5 s pokes once; resting on does not again, and a new
    /// rest within 15 s neither; off and on after, it does.
    #[test]
    fn a_rest_on_the_mascot_pokes_once_in_fifteen_seconds() {
        let mut p = Pokes::default();
        assert!(!p.hover(true, T));
        assert!(!p.hover(true, T + 1499));
        assert!(p.hover(true, T + 1500));
        assert!(!p.hover(true, T + 60_000), "once a rest");
        assert!(!p.hover(false, T + 61_000));
        assert!(!p.hover(true, T + 61_100));
        assert!(p.hover(true, T + 62_600));
        assert!(!p.hover(false, T + 63_000));
        assert!(!p.hover(true, T + 63_100));
        assert!(!p.hover(true, T + 64_600), "the 15 s");
        assert!(!p.hover(false, T + 62_600 + HOVER_COOL));
        assert!(!p.hover(true, T + 62_600 + HOVER_COOL));
        assert!(p.hover(true, T + 62_600 + HOVER_COOL + 1500));
    }

    const KEY: &str = "usage:claude";

    /// A panel with one gauge drawn at the top, the pointer the drive's
    /// (a test's own).
    fn gauge_app(name: &str) -> App {
        let mut a = super::super::test_app(name);
        a.shown = true;
        // Panel view: disguised, not folded
        a.st.disguise = Some(0);
        a.st.collapsed = false;
        a.drive = Some(a.data.join("drive"));
        a.built = Some(crate::panel::Built {
            prims: Vec::new(),
            width: 162.0,
            height: 60.0,
            items: vec![crate::panel::Item {
                key: KEY.into(),
                row: serde_json::json!({ "key": KEY, "kind": "usage" }),
                rect: [12.0, 28.0, 138.0, 4.0],
                tile: None,
                tip: String::new(),
            }],
            rows: 0,
            recent: 0,
            row_h: 0.0,
            recent_h: 0.0,
            line: 0.0,
            mascot: None,
            mascot_at: None,
        });
        a
    }

    /// The pointer on the gauge, or well off it.
    fn point(a: &mut App, on: bool) {
        let r = a.entries()[0].rect;
        a.fake = Some(if on {
            (r.x + r.w / 2, r.y + r.h / 2)
        } else {
            (r.x - 500, r.y)
        });
    }

    fn sent(a: &App) -> Vec<String> {
        std::fs::read_to_string(a.data.join("overlay-cmd"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.split_once(' ').unwrap().1.to_string())
            .collect()
    }

    /// A press on a gauge is the panel's drag: let go where it began, a
    /// click that asks for usage and starts the pulse; let go having moved
    /// the panel, or a press the system took back, none.
    #[test]
    fn a_drag_from_a_gauge_moves_the_panel_and_asks_nothing() {
        let mut a = gauge_app("gauge-drag");
        assert!(!a.spinning());
        point(&mut a, true);
        a.hit(PANEL, KEY, "down");
        assert!(a.drag.is_some(), "a drag");
        a.pos[PANEL].0 += 30;
        a.hit(PANEL, KEY, "up");
        a.end_drag();
        assert!(sent(&a).is_empty(), "moved: no click");
        a.hit(PANEL, KEY, "down");
        a.hit(PANEL, KEY, "cancel");
        a.hit(PANEL, KEY, "up");
        a.end_drag();
        assert!(sent(&a).is_empty(), "a press the system took back");
        a.hit(PANEL, KEY, "down");
        a.hit(PANEL, KEY, "up");
        a.end_drag();
        assert_eq!(sent(&a), ["refresh"], "unmoved: a click, once");
        assert!(a.spinning(), "the ask is out: the gauges pulse");
    }

    /// Character view asks for no tooltip, and drops one asked before it
    /// came; Panel view still asks.
    #[test]
    fn character_view_has_no_tooltips() {
        let mut a = super::super::test_app("no-tips");
        a.want_tip("Open this chat".into());
        assert!(a.tip_want.is_some(), "panel view asks");
        a.hud_shown = true;
        a.tip_poll();
        assert!(a.tip_want.is_none() && a.tip_up.is_none(), "dropped");
        a.want_tip("Open this chat".into());
        assert!(a.tip_want.is_none(), "character view asks none");
    }

    /// Character view shows no tray balloon: none kept for a click either.
    #[test]
    fn character_view_has_no_balloons() {
        let mut a = super::super::test_app("no-balloons");
        a.hud_shown = true;
        a.local_balloon("hello", 4000, "Info");
        assert!(a.balloon.text.is_empty(), "dropped");
        a.hud_shown = false;
        a.local_balloon("hello", 4000, "Info");
        assert_eq!(a.balloon.text, "hello", "panel view keeps it");
    }

    /// The bar's ×: with a tray icon it hides the panel, and says once, in a
    /// balloon, how to bring it back, and sends the host nothing; with none
    /// (nothing could bring a hidden panel back) it closes the overlay, as
    /// it did. There is no minimize button to press.
    #[test]
    fn the_x_minimizes_to_the_tray_and_closes_with_no_tray() {
        let mut a = super::super::test_app("x-no-tray");
        assert!(a.tray.is_none());
        a.press_part("close");
        assert_eq!(sent(&a), ["close"], "no tray: the overlay closes");
        assert!(!a.st.hidden && a.balloon.text.is_empty());
        a.press_part("min");
        assert_eq!(sent(&a), ["close"], "no minimize button any more");
        assert!(!a.st.hidden);

        // a tray's window alone: no icon is added until a first `set`
        let mut a = super::super::test_app("x-tray");
        a.tray = crate::trayicon::Tray::new();
        assert!(a.tray.is_some());
        a.press_part("close");
        assert!(a.st.hidden, "hidden, not closed");
        assert!(
            sent(&a).is_empty(),
            "the host is told through the state, not `close`"
        );
        assert!(
            a.balloon.text.starts_with("Hidden. Click the tray icon"),
            "{}",
            a.balloon.text
        );
        a.balloon.text.clear();
        a.act("show", false);
        assert!(!a.st.hidden);
        a.press_part("close");
        assert!(a.st.hidden && sent(&a).is_empty());
        assert!(a.balloon.text.is_empty(), "the balloon comes once");
    }

    /// The gauge window lets clicks through: its cards are the chip's
    /// entries, standing off the gauge window, and a gauge's card has one
    /// key, ASK, which asks for usage; a click on the card itself opens
    /// nothing.
    #[test]
    fn a_gauges_card_has_an_ask_key_and_the_gauge_takes_no_click() {
        let mut a = super::super::test_app("gauge-window");
        a.shown = true;
        a.hud_shown = true;
        a.st.disguise = None;
        a.st.collapsed = false;
        a.drive = Some(a.data.join("drive"));
        a.built = Some(crate::panel::Built {
            prims: Vec::new(),
            width: hud::STAGE_W,
            height: hud::STAGE_H,
            items: Vec::new(),
            rows: 0,
            recent: 0,
            row_h: 0.0,
            recent_h: 0.0,
            line: 0.0,
            mascot: None,
            mascot_at: None,
        });
        a.pos[GAUGE] = (50, 60);
        a.sizes[GAUGE] = (220, 80);
        a.visible[GAUGE] = true;
        let row = serde_json::json!({ "key": KEY, "kind": "usage" });
        a.gauge_items = vec![crate::panel::Item {
            key: KEY.into(),
            row: row.clone(),
            rect: [0.0, 0.0, 200.0, 60.0],
            tile: None,
            tip: String::new(),
        }];
        let ids: Vec<_> = a.card_keys(&row).iter().map(|k| k.0).collect();
        assert_eq!(ids, ["key:ask"]);
        // a status box's card (a notice) has no keys at all
        let note = serde_json::json!({ "key": "notice:memory", "kind": "notice" });
        assert!(a.card_keys(&note).is_empty());
        let e = a.entries().into_iter().find(|e| e.key == KEY).unwrap();
        assert!(!e.quest && a.in_gauges(&e));
        assert_eq!(a.entry_frame(&e), a.win_rect(GAUGE));
        a.visible[GAUGE] = false;
        assert!(a.entries().is_empty(), "hidden: no entries");
        a.visible[GAUGE] = true;
        card_on(&mut a, KEY);
        click_key(&mut a, "card");
        assert!(sent(&a).is_empty(), "the card opens nothing");
        click_key(&mut a, "key:ask");
        assert_eq!(sent(&a), ["refresh"], "ASK: once");
        assert!(a.spinning(), "the ask is out");
        // F is ASK too, the pointer on the card or on the gauge under it;
        // off both the letters stay the keyboard's
        a.card_up = true;
        a.visible[CARD] = true;
        assert!(a.card_letters_at((150, 120)), "on the card");
        assert!(a.card_letters_at((100, 90)), "on the gauge");
        assert!(!a.card_letters_at((900, 900)), "elsewhere");
        a.card_shortcut(trayicon::CARD_KEYS[0].0);
        assert_eq!(sent(&a), ["refresh", "refresh"], "F: ASK");
    }

    /// The notes' strip's lines are the chip's entries in Panel view, the
    /// strip's window the frame its chip and card stand off, and a line's
    /// tip is said as the pointer comes on it; in Character view the strip
    /// has no entry.
    #[test]
    fn a_notes_line_is_an_entry_standing_off_the_strip() {
        let mut a = super::super::test_app("notes-window");
        a.shown = true;
        a.hud_shown = false;
        a.st.collapsed = false;
        a.snap = serde_json::json!({ "rows": [] }).into();
        let inp = crate::panel::Input {
            snap: &a.snap,
            look: crate::look::look("dark"),
            collapsed: false,
            max_rows: 8,
            recent: 5,
            cap: None,
            now_ms: T,
            opacity: 1.0,
            pulse: 1.0,
            still: true,
            swipe: None,
            opening: None,
            pull: None,
            over: None,
        };
        a.built = Some(crate::panel::build(&inp, &crate::scene::Fixed));
        a.pos[NOTES] = (400, 250);
        a.sizes[NOTES] = (136, 40);
        a.visible[NOTES] = true;
        let row = serde_json::json!({ "key": "reload:7", "kind": "reload", "tone": "dim" });
        a.notes_items = vec![crate::panel::Item {
            key: "reload:7".into(),
            row,
            rect: [12.0, 18.0, 90.0, 16.0],
            tile: None,
            tip: "why".into(),
        }];
        let e = a
            .entries()
            .into_iter()
            .find(|e| e.key == "reload:7")
            .unwrap();
        assert_eq!(e.rect, Rect::new(412, 268, 90, 16));
        assert!(!e.quest && e.tile.is_none() && a.in_notes(&e));
        assert_eq!(a.entry_frame(&e), a.win_rect(NOTES));
        a.notes_hit("tip:reload:7", "enter");
        assert_eq!(a.tip_want.as_ref().map(|t| t.0.as_str()), Some("why"));
        a.visible[NOTES] = false;
        assert!(a.entries().is_empty(), "hidden: no entries");
        a.visible[NOTES] = true;
        a.hud_shown = true;
        assert!(a.entries().is_empty(), "Character view: none");
    }

    // ---- the tile panel's swipe ----------------------------------------------

    const ROWS: [&str; 2] = ["s:1", "s:2"];
    const LINE: &str = "r:1";

    fn row(key: &str, status: &str, whence: &str) -> serde_json::Value {
        serde_json::json!({ "key": key, "kind": "session", "provider": "claude", "status": status,
            "where": whence, "sessionId": "0b5c1a52-7a07-4a51-9b55-1c2a3f4e5d6c", "cwd": "C:/w" })
    }

    /// Panel view with an idle chat s:1, a busy one s:2 and a Recent line
    /// r:1 drawn, the pointer the drive's, the panel's corner at (400, 300);
    /// its rows take a press themselves (`row:<key>`).
    fn swipe_app(name: &str) -> App {
        let mut a = super::super::test_app(name);
        a.shown = true;
        a.hud_shown = false;
        a.st.disguise = Some(0);
        a.st.collapsed = false;
        a.drive = Some(a.data.join("drive"));
        a.snap = serde_json::json!({
            "rows": [row(ROWS[0], "idle", "vscode"), row(ROWS[1], "busy", "vscode")],
            "recent": [{ "key": LINE, "kind": "recent", "provider": "claude", "status": "recent",
                "stateText": "2h ago" }],
        })
        .into();
        a.pos[PANEL] = (400, 300);
        let inp = crate::panel::Input {
            snap: &a.snap,
            look: crate::look::look("dark"),
            collapsed: false,
            max_rows: 8,
            recent: 5,
            cap: None,
            now_ms: T,
            opacity: 1.0,
            pulse: 1.0,
            still: true,
            swipe: None,
            opening: None,
            pull: None,
            over: None,
        };
        let b = crate::panel::build(&inp, &crate::scene::Fixed);
        a.built = Some(b);
        a
    }

    fn has_row(a: &App, key: &str) -> bool {
        ["rows", "recent", "recentMore"]
            .into_iter()
            .flat_map(|k| model::list(&a.snap, k))
            .any(|r| eq(&model::s(r, "key"), key))
    }

    /// A row of the panel's tile pressed and moved to `(dx, dy)` units from
    /// the tile's middle, by the drive's lines.
    fn pull_row(a: &mut App, key: &str, dx: f64, dy: f64) {
        a.drive_line(&format!("row-press {key}"));
        a.drive_line(&format!("row-move {key} {dx} {dy}"));
    }

    /// A row pulled `dx` units and let go, and, with animations on, let
    /// settle: its open position held.
    fn open_row(a: &mut App, key: &str, dx: f64) {
        pull_row(a, key, dx, 0.0);
        a.drive_line("row-release");
        settle(a);
    }

    /// Whatever a row let go is doing, done: its time run out, a frame taken.
    fn settle(a: &mut App) {
        if let Some(e) = a.swipe_end.as_mut() {
            e.since -= Duration::from_millis((OUT_MS + SHUT_MS + BACK_MS + OPEN_MS) as u64);
        }
        a.frame();
    }

    /// A tile pressed and moved mostly sideways, either way, is a swipe,
    /// never the panel's; within the slop, none.
    #[test]
    fn a_row_moved_sideways_starts_a_swipe_either_way() {
        for (key, dx) in [
            (ROWS[0], 30.0),
            (ROWS[0], -30.0),
            (LINE, 30.0),
            (LINE, -30.0),
        ] {
            let mut a = swipe_app("swipe-start");
            a.drive_line(&format!("row-press {key}"));
            assert!(a.tile.is_some() && a.drag.is_none(), "{key}: held");
            a.drive_line(&format!("row-move {key} {} 0", f64::from(TILE_SLOP)));
            assert!(a.drag.is_none(), "{key}: within the slop, a click yet");
            a.drive_line(&format!("row-move {key} {dx} 3"));
            assert!(
                matches!(&a.drag, Some(Drag::Swipe(s)) if s.key == key),
                "{key} {dx}: a swipe"
            );
            assert!(
                a.tile.is_none() && a.chip.entry.is_none(),
                "the chip is gone"
            );
            // the panel stays where it was
            assert_eq!(a.pos[PANEL], (400, 300));
        }
    }

    /// The panel with a VS Code task's row of `key` in s:1's place.
    fn task_app(name: &str, key: &str, status: &str) -> App {
        let mut a = swipe_app(name);
        a.motion = false;
        set_task(&mut a, key, status, status);
        let row = a.snap["rows"][0].clone();
        a.built.as_mut().expect("built").items[0].key = key.into();
        a.built.as_mut().expect("built").items[0].row = row;
        a
    }

    fn set_task(a: &mut App, key: &str, status: &str, words: &str) {
        Rc::make_mut(&mut a.snap)["rows"][0] = serde_json::json!({ "key": key, "kind": "task",
            "status": status, "stateWords": words, "stopping": words == "stopping",
            "title": "Package", "cwd": "C:/no/such/folder-task" });
    }

    /// The panel's request, (act, window, task), taken; None with none.
    fn task_req(a: &App) -> Option<(String, i64, i64)> {
        let f = a.data.join("task-request");
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).ok()?).ok()?;
        std::fs::remove_file(&f).unwrap();
        Some((
            model::s(&v, "act"),
            model::n(&v, "pid"),
            model::n(&v, "task"),
        ))
    }

    fn req(act: &str, task: i64) -> Option<(String, i64, i64)> {
        Some((act.to_string(), 7, task))
    }

    /// The bin of a VS Code task's row asks its window, never the host: a
    /// running one is stopped, a queued one taken out, a held queue cleared.
    /// The row stays, with a wheel, until the window has done it.
    #[test]
    fn a_task_rows_bin_asks_its_window_and_deletes_no_chat() {
        let far = crate::panel::swipe_kill() + 10.0;
        for (key, status, want) in [
            ("t:7:1", "running", req("stop", 1)),
            ("t:7:2", "queued", req("stop", 2)),
            ("t:7:held-5", "waiting", req("clear", 5)),
        ] {
            let mut a = task_app("task-bin", key, status);
            open_row(&mut a, key, far);
            a.drive_line("bin-click");
            assert_eq!(task_req(&a), want, "{status}");
            assert!(sent(&a).is_empty(), "{status}: no verb of the host's");
            assert!(has_row(&a, key) && a.swipe_open.is_none(), "{status}");
            assert_eq!(a.wheel(), Some(key), "{status}");
            // a second one, while it waits: refused
            a.delete_row(key, false);
            assert_eq!(task_req(&a), None, "{status}");
            assert!(a.said.as_ref().is_some_and(|x| x.said.word == "WAIT"));
            // the same row is no answer, a changed one is
            a.task_answered();
            assert!(a.wheel().is_some(), "{status}");
            set_task(&mut a, key, status, "stopping");
            a.task_answered();
            assert!(a.wheel().is_none(), "{status}");
            assert!(a.row_refused(key), "{status}: stopping already");
            a.delete_row(key, false);
            assert!(a.said.as_ref().is_some_and(|x| x.said.word == "STOPPING"));
        }
    }

    /// With no answer the wheel stops and the foot says so; an answer that
    /// came leaves nothing to say.
    #[test]
    fn a_task_not_answered_for_is_said() {
        let mut a = task_app("task-late", "t:7:1", "running");
        a.task_ask("t:7:1", "stop");
        a.task_late(Instant::now());
        assert!(a.wheel().is_some() && a.said.is_none(), "not late yet");
        // one asked of another task after it takes nothing from it
        let mut two = a.snap["rows"][0].clone();
        two["key"] = "t:8:1".into();
        Rc::make_mut(&mut a.snap)["rows"][1] = two;
        a.task_ask("t:8:1", "stop");
        Rc::make_mut(&mut a.snap)["rows"][1]["stateWords"] = "stopping".into();
        a.task_answered();
        assert_eq!(a.wheel(), Some("t:7:1"));
        a.task_late(Instant::now() + Duration::from_secs(6));
        assert!(a.wheel().is_none());
        assert_eq!(
            a.said.as_ref().map(|x| x.said.text.as_str()),
            Some("'Package': its VS Code window did not answer")
        );
        let mut a = task_app("task-in-time", "t:7:1", "running");
        a.task_ask("t:7:1", "stop");
        Rc::make_mut(&mut a.snap)["rows"] = serde_json::json!([]);
        a.task_answered();
        a.task_late(Instant::now() + Duration::from_secs(6));
        assert!(a.said.is_none() && a.wheel().is_none());
    }

    /// Its menu, its chip and its card's keys: what each asks for, and
    /// nothing of a chat's among them.
    #[test]
    fn a_task_rows_menu_chip_and_keys() {
        let names = |k: &str, st: &str| {
            let a = task_app("task-menu", k, st);
            let row = a.snap["rows"][0].clone();
            let menu: Vec<String> = crate::trayicon::row_menu(&row)
                .iter()
                .map(|i| i.name.to_string())
                .collect();
            let keys: Vec<&str> = a.card_keys(&row).iter().map(|k| k.2).collect();
            (menu.join(" "), chip_acts(&row).join(" "), keys.join(" "))
        };
        let own = |m: &str, c: &str, k: &str| (m.to_string(), c.to_string(), k.to_string());
        assert_eq!(
            names("t:7:1", "running"),
            own("task-show task-queue", "open", "OPEN STOP")
        );
        assert_eq!(
            names("t:7:2", "queued"),
            own("task-show task-queue", "open", "OPEN REMOVE")
        );
        assert_eq!(
            names("t:7:held-5", "waiting"),
            own(
                "task-show task-go task-clear task-queue",
                "open",
                "OPEN GO ON CLEAR"
            )
        );
        // one that ended, well or not: its bin, its menu and its keys read it
        for (status, code) in [("idle", 0), ("cutoff", 3)] {
            let made = || {
                let mut a = task_app("task-ended", "t:7:1", status);
                Rc::make_mut(&mut a.snap)["rows"][0]["exitCode"] = code.into();
                let row = a.snap["rows"][0].clone();
                a.built.as_mut().expect("built").items[0].row = row.clone();
                (a, row)
            };
            let (mut a, row) = made();
            let menu: Vec<&str> = crate::trayicon::row_menu(&row)
                .iter()
                .map(|i| i.name)
                .collect();
            assert_eq!(menu, ["task-show", "task-read", "task-queue"]);
            let keys: Vec<&str> = a.card_keys(&row).iter().map(|k| k.2).collect();
            assert_eq!(keys, ["OPEN", "READ", "CLEAR"]);
            a.delete_row("t:7:1", false);
            assert_eq!(task_req(&a), req("read", 1), "{status}");
            assert!(sent(&a).is_empty() && a.wheel().is_some());
            let (mut a, _) = made();
            open_row(&mut a, "t:7:1", crate::panel::swipe_kill() + 8.0);
            a.drive_line("more-click");
            a.drive_line("menu read t:7:1");
            assert_eq!(task_req(&a), req("read", 1), "{status}");
            assert!(sent(&a).is_empty(), "{status}: no chat's read");
            // it ended with its card up: READ there now
            let mut a = task_app("task-ended-card", "t:7:1", "running");
            a.chip.entry = a.row_point("t:7:1", (0.0, 0.0)).map(|(_, e)| e);
            let row = &mut Rc::make_mut(&mut a.snap)["rows"][0];
            row["exitCode"] = code.into();
            row["status"] = status.into();
            a.chip_follow();
            a.key_click("key:read");
            assert_eq!(task_req(&a), req("read", 1), "{status}: the open card");
        }
        // each as the menu hands it on (App::menu_pick)
        for act in ["go", "clear", "show", "queue"] {
            let mut a = task_app("task-picks", "t:7:held-5", "waiting");
            open_row(&mut a, "t:7:held-5", crate::panel::swipe_kill() + 8.0);
            a.drive_line("more-click");
            a.drive_line(&format!("menu {act} t:7:held-5"));
            assert_eq!(task_req(&a), req(act, 5));
            assert!(sent(&a).is_empty() && a.opening.is_none(), "{act}");
            assert_eq!(a.wheel().is_some(), act == "go" || act == "clear", "{act}");
            assert!(a.popup.is_none(), "{act}");
        }
    }

    /// Queue a task... in a chat's menu, after Open: only while its folder
    /// has a VS Code window open, which it names.
    #[test]
    fn a_chats_menu_queues_a_task_where_its_folder_has_a_window() {
        for (cwd, there) in [("c:/proj/", true), ("C:/Proj/sub", false), ("", false)] {
            let mut a = swipe_app("queue-chat");
            a.motion = false;
            let snap = Rc::make_mut(&mut a.snap);
            snap["rows"][0]["cwd"] = cwd.into();
            snap["ui"] = serde_json::json!({ "windows": [
                { "window": "Other", "cwd": "C:\\Else" }, { "window": "Dev", "cwd": "C:\\Proj" },
                { "window": "Later", "cwd": "C:\\Proj" }] });
            open_row(&mut a, ROWS[0], crate::panel::swipe_kill() + 8.0);
            a.drive_line("more-click");
            let names: Vec<&str> = a.menu_shown().unwrap().iter().map(|i| i.name).collect();
            let at = names.iter().position(|n| *n == "task-queue");
            assert_eq!(at.is_some(), there, "{cwd}");
            let Some(at) = at else { continue };
            assert_eq!(names[at - 1], "row-open");
            a.drive_line("menu queue s:1");
            let f = a.data.join("task-request");
            let v: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
            assert_eq!(
                (
                    model::s(&v, "act"),
                    model::s(&v, "window"),
                    model::s(&v, "cwd")
                ),
                ("queue".into(), "Dev".into(), "C:\\Proj".into())
            );
            assert!(sent(&a).is_empty() && has_row(&a, ROWS[0]) && a.wheel().is_none());
            assert!(a.raise.is_some());
            // the window gone since the menu opened
            std::fs::remove_file(&f).unwrap();
            Rc::make_mut(&mut a.snap)["ui"] = serde_json::json!({ "windows": [] });
            a.row_pick("task-queue", "queue s:1");
            assert!(!f.exists());
            assert!(a.said.as_ref().is_some_and(|x| x.said.word == "NO WINDOW"));
        }
    }

    /// Mostly vertical, or on the diagonal, is still the panel's move.
    #[test]
    fn a_row_moved_mostly_up_or_down_still_moves_the_panel() {
        for (dx, dy) in [(0.0, 30.0), (6.0, -20.0), (-7.0, 7.0), (30.0, 30.0)] {
            let mut a = swipe_app("swipe-vertical");
            pull_row(&mut a, ROWS[0], dx, dy);
            assert!(
                matches!(a.drag, Some(Drag::Move { .. })),
                "{dx},{dy}: the panel's move"
            );
            assert!(a.swipe_now().is_none());
        }
    }

    /// A row is pressed on its own hit, anywhere on it, the chip not up or
    /// up for another row, and moved mostly sideways starts the swipe all
    /// the same - never the panel's move, and with no wait for a chip.
    #[test]
    fn a_row_swipes_from_a_press_anywhere_on_it_chip_or_not() {
        for (key, dx) in [
            (ROWS[0], 30.0),
            (ROWS[0], -30.0),
            (ROWS[1], 30.0),
            (LINE, 30.0),
            (LINE, -30.0),
        ] {
            for off in [(0.0, 0.0), (-30.0, 0.0), (30.0, 0.0), (0.0, 10.0)] {
                for other in [None, Some(if key == ROWS[0] { ROWS[1] } else { ROWS[0] })] {
                    let what = format!("{key} {dx} at {off:?}, chip {other:?}");
                    let mut a = swipe_app("swipe-direct");
                    let (at, _) = a.row_point(key, off).unwrap();
                    a.fake = Some(at);
                    a.drive_down = true;
                    a.chip.entry = other
                        .and_then(|k| a.row_point(k, (0.0, 0.0)))
                        .map(|(_, e)| e);
                    a.hit(PANEL, &format!("row:{key}"), "down");
                    assert!(
                        a.tile.as_ref().is_some_and(|t| t.panel) && a.drag.is_none(),
                        "{what}: held, not the frame's move"
                    );
                    a.drive_line(&format!("row-move {key} {} {}", off.0 + dx, off.1));
                    assert!(
                        matches!(&a.drag, Some(Drag::Swipe(s)) if s.key == key),
                        "{what}: a swipe"
                    );
                    assert!(a.tile.is_none() && a.chip.entry.is_none(), "{what}");
                    assert_eq!(a.pos[PANEL], (400, 300), "{what}");
                }
            }
        }
    }

    /// A press on a row let go unmoved, or within the slop, is no
    /// drag and sends nothing; a cancel under a held press (the rebuild a
    /// swipe starts) does not drop it, one with the button up does, and so
    /// does an up the redraw lost.
    #[test]
    fn a_plain_press_on_a_row_does_nothing_and_a_held_cancel_is_kept() {
        let down = |a: &mut App| {
            let (at, _) = a.row_point(ROWS[0], (0.0, 0.0)).unwrap();
            a.fake = Some(at);
            a.drive_down = true;
            a.hit(PANEL, &format!("row:{}", ROWS[0]), "down");
            at
        };
        let id = format!("row:{}", ROWS[0]);
        let mut a = swipe_app("swipe-direct-click");
        let at = down(&mut a);
        a.hit(PANEL, &id, "cancel");
        assert!(a.tile.is_some(), "the button is down: held");
        a.fake = Some((at.0 + TILE_SLOP, at.1));
        a.frame();
        assert!(a.drag.is_none(), "within the slop, a click yet");
        a.drive_down = false;
        a.hit(PANEL, &id, "up");
        a.frame();
        assert!(a.tile.is_none() && a.drag.is_none() && a.swipe_end.is_none());
        assert!(sent(&a).is_empty() && has_row(&a, ROWS[0]));
        // a cancel with the button up, and an up that never came
        down(&mut a);
        a.drive_down = false;
        a.hit(PANEL, &id, "cancel");
        assert!(a.tile.is_none());
        down(&mut a);
        a.drive_down = false;
        a.frame();
        assert!(a.tile.is_none(), "the button up: no press left over");
        // a held cancel does not lose the swipe either
        let at = down(&mut a);
        a.hit(PANEL, &id, "cancel");
        a.fake = Some((at.0 + 40, at.1));
        a.frame();
        assert!(matches!(&a.drag, Some(Drag::Swipe(_))));
    }

    /// A release short of the kill distance sends nothing and opens
    /// nothing.
    #[test]
    fn a_rows_release_short_of_the_kill_distance_opens_nothing() {
        let short = crate::panel::swipe_kill() - 6.0;
        for (key, dx) in [(ROWS[0], short), (LINE, -short), (ROWS[1], short)] {
            let what = format!("{key} {dx}");
            let mut a = swipe_app("swipe-direct-short");
            a.motion = false;
            pull_row(&mut a, key, dx, 0.0);
            assert!(sent(&a).is_empty(), "{what}: nothing before the release");
            a.drive_line("row-release");
            assert!(sent(&a).is_empty(), "{what}");
            assert!(has_row(&a, key) && a.swipe_open.is_none(), "{what}");
            assert!(a.drag.is_none() && a.tile.is_none(), "{what}");
        }
    }

    /// A short swipe whose release is seen with the pointer already far off
    /// the row (a hand moving straight on) is judged where the row was
    /// followed: it springs back, not open (quest-banners.5).
    #[test]
    fn a_short_swipe_with_the_pointer_gone_on_springs_back() {
        let short = crate::panel::swipe_kill() - 6.0;
        for motion in [false, true] {
            let what = format!("animations {motion}");
            let mut a = swipe_app("swipe-short-gone-on");
            a.motion = motion;
            pull_row(&mut a, ROWS[0], short, 0.0);
            assert!(matches!(&a.drag, Some(Drag::Swipe(_))), "{what}");
            let at = a.fake.unwrap();
            a.fake = Some((at.0 - 1500, at.1 + 400));
            a.drive_down = false;
            a.frame();
            assert!(
                a.drag.is_none() && a.swipe_open.is_none(),
                "{what}: not open"
            );
            assert!(sent(&a).is_empty() && has_row(&a, ROWS[0]), "{what}");
            if motion {
                assert!(
                    a.swipe_end.as_ref().is_some_and(|e| e.end == End::Back),
                    "{what}: springing back"
                );
            }
        }
    }

    /// The chip's release or cancel, arriving after the swipe has begun
    /// (the chip hidden under it), opens nothing and does not end the drag:
    /// only the button's release does.
    #[test]
    fn the_chips_up_and_cancel_during_a_swipe_open_nothing_and_keep_the_drag() {
        for kind in ["up", "cancel"] {
            let mut a = swipe_app("swipe-chip-late");
            // the ring pressed, as chip_hit presses it
            let (at, e) = a.row_point(ROWS[0], (0.0, 0.0)).unwrap();
            a.fake = Some(at);
            a.drive_down = true;
            a.chip.entry = Some(e);
            a.chip_hit("open", "down");
            a.drive_line(&format!("row-move {} 30 0", ROWS[0]));
            assert!(matches!(&a.drag, Some(Drag::Swipe(s)) if s.key == ROWS[0]));
            a.chip_hit("open", kind);
            assert!(sent(&a).is_empty() && a.opening.is_none(), "{kind}");
            assert!(
                matches!(&a.drag, Some(Drag::Swipe(s)) if s.key == ROWS[0]),
                "{kind}: the drag survives"
            );
            a.drive_line("row-release");
            assert!(a.drag.is_none() && sent(&a).is_empty(), "{kind}");
            assert!(a.opening.is_none() && has_row(&a, ROWS[0]), "{kind}");
        }
    }

    /// A press on the chip's ring whose release is lost (the chip's own
    /// up never comes) leaves no press behind once a frame sees the button
    /// up: App::under_way would hold the panel's restart on it.
    #[test]
    fn a_chip_press_whose_release_is_lost_is_dropped_by_the_frame() {
        let mut a = swipe_app("swipe-chip-lost");
        let (at, e) = a.row_point(ROWS[0], (0.0, 0.0)).unwrap();
        a.fake = Some(at);
        a.drive_down = true;
        a.chip.entry = Some(e);
        a.chip_hit("open", "down");
        assert!(
            a.tile.as_ref().is_some_and(|t| !t.panel),
            "the ring's press"
        );
        a.frame();
        assert!(a.tile.is_some(), "the button is down: held");
        a.drive_down = false;
        a.frame();
        assert!(a.tile.is_none(), "the button up: no press left over");
    }

    /// A press seen late - the pointer already on from its point - starts
    /// the drag at the point it was made: the panel or the stage then
    /// follows by the full distance, not the distance less what was lost.
    #[test]
    fn a_drag_starts_at_the_press_point_not_where_the_pointer_was_when_it_was_seen() {
        let mut a = swipe_app("drag-press-point");
        let (x, y) = a.pos[PANEL];
        a.fake_press = Some((1000, 500));
        a.fake = Some((1014, 506));
        a.drive_down = true;
        a.start_move();
        // App::frame moves the panel by the pointer less mx,my, so a
        // 1100,540 comes to 100,40, not the 86,34 of a start at 1014,506
        assert!(
            matches!(a.drag, Some(Drag::Move { mx: 1000, my: 500, x: dx, y: dy }) if (dx, dy) == (x, y)),
            "the drag starts at the press point"
        );
    }

    /// The row's press, the divider's, the chip ring's and an edge's, seen
    /// late with the pointer on, begin at the point they were made, as the
    /// panel's move does (a_drag_starts_at_the_press_point...): the swipe,
    /// the pull and the resize then count from there.
    #[test]
    fn a_row_a_divider_a_ring_and_an_edge_start_at_the_press_point_too() {
        let press = (1000, 500);
        let on = (1030, 540);
        let held = |a: &mut App| {
            a.fake_press = Some(press);
            a.fake = Some(on);
            a.drive_down = true;
        };
        let tile = |a: &App| a.tile.as_ref().map(|t| (t.mx, t.my));

        let mut a = swipe_app("press-point-row");
        held(&mut a);
        a.hit(PANEL, &format!("row:{}", ROWS[0]), "down");
        assert_eq!(tile(&a), Some(press), "a row");

        let mut a = swipe_app("press-point-ring");
        let (_, e) = a.row_point(ROWS[0], (0.0, 0.0)).unwrap();
        a.chip.entry = Some(e);
        held(&mut a);
        a.chip_hit("open", "down");
        assert_eq!(tile(&a), Some(press), "the chip's ring");

        let mut a = pull_app("press-point-divider");
        held(&mut a);
        a.hit(PANEL, &format!("div:{}", group(FB)), "down");
        assert_eq!(tile(&a), Some(press), "a divider");

        let mut a = swipe_app("press-point-edge");
        held(&mut a);
        a.start_size(false);
        assert!(
            matches!(&a.drag, Some(Drag::Size(z)) if z.my == press.1),
            "an edge"
        );
    }

    /// A press that does not move is a click: no drag, no swipe,
    /// nothing sent, no press left over.
    #[test]
    fn a_plain_click_on_a_row_swipes_nothing() {
        let mut a = swipe_app("swipe-click");
        a.drive_line(&format!("row-press {}", ROWS[0]));
        a.drive_line(&format!("row-move {} 2 -2", ROWS[0]));
        a.drive_line("row-release");
        assert!(a.drag.is_none() && a.tile.is_none() && a.swipe_end.is_none());
        assert!(a.swipe_now().is_none());
        assert!(sent(&a).is_empty());
        assert!(has_row(&a, ROWS[0]));
    }

    /// Let go past the kill distance, a tile or Recent line sends nothing - a
    /// busy one too, with its bin locked: with Windows' animations on it
    /// eases to the kill distance, off it is just there, and it holds open,
    /// either way, the red and the grey block showing, no frame loop running.
    #[test]
    fn a_release_past_the_kill_distance_opens_the_row_and_sends_nothing() {
        let far = crate::panel::swipe_kill() + 8.0;
        let kill = crate::panel::swipe_kill();
        for (key, dx, motion) in [
            (ROWS[0], far, true),
            (ROWS[0], -far, true),
            (LINE, far, true),
            (LINE, -far, false),
            (ROWS[0], far, false),
            (ROWS[0], 3.0 * kill, true),
            (ROWS[1], far, true),
            (ROWS[1], -far, false),
        ] {
            let what = format!("{key} {dx} animations {motion}");
            let mut a = swipe_app("swipe-open");
            a.motion = motion;
            pull_row(&mut a, key, dx, 0.0);
            assert!(sent(&a).is_empty(), "{what}: nothing before the release");
            a.drive_line("row-release");
            assert!(sent(&a).is_empty(), "{what}: nothing sent");
            assert!(a.drag.is_none() && a.tile.is_none(), "{what}");
            let held = a.swipe_open.as_ref().expect("open");
            assert_eq!((held.key.as_str(), held.pull), (key, dx.signum() * kill));
            if motion {
                let sw = a.swipe_now().expect("easing open");
                assert!(sw.open && sw.shut == 0.0 && !sw.kept, "{what}");
                assert_eq!(sw.refused, key == ROWS[1], "{what}: the busy one is locked");
                assert!(sw.pull.abs() >= kill, "{what}: never short of it");
                assert!(a.frame_timer.running(), "{what}: the frames go on");
                a.swipe_end.as_mut().unwrap().since -= Duration::from_millis(OPEN_MS as u64 + 10);
                a.frame();
                assert!(a.swipe_end.is_none(), "{what}: there");
                assert!(!a.frame_timer.running(), "{what}: no frame loop while open");
            } else {
                assert!(a.swipe_end.is_none(), "{what}: it just is");
                assert!(!a.frame_timer.running(), "{what}");
            }
            let sw = a.swipe_now().unwrap();
            assert_eq!(
                (sw.pull, sw.slid, sw.open, sw.shut),
                (dx.signum() * kill, dx.signum() * kill, true, 0.0),
                "{what}: held at the kill distance"
            );
            assert_eq!(sw.refused, key == ROWS[1], "{what}");
            assert!(has_row(&a, key) && sent(&a).is_empty(), "{what}");
            // time passes, frames come: it stays
            a.frame();
            assert!(a.swipe_open.is_some() && sent(&a).is_empty(), "{what}");
        }
    }

    /// A click on the open row's red block sends the bin's own `delete
    /// <key>` once - no second ask - and with Windows' animations on the row
    /// slides out and shuts before it is gone from the list; off, it just
    /// goes.
    #[test]
    fn a_click_on_the_red_block_deletes_and_the_row_goes() {
        let far = crate::panel::swipe_kill() + 8.0;
        for (key, dx, motion) in [
            (ROWS[0], far, true),
            (ROWS[0], -far, true),
            (LINE, far, true),
            (LINE, -far, false),
            (ROWS[0], far, false),
        ] {
            let what = format!("{key} {dx} animations {motion}");
            let mut a = swipe_app("swipe-bin");
            a.motion = motion;
            open_row(&mut a, key, dx);
            assert!(sent(&a).is_empty(), "{what}: open, nothing sent");
            a.drive_line("bin-click");
            assert_eq!(sent(&a), [format!("delete {key}")], "{what}");
            assert!(a.drag.is_none() && a.swipe_open.is_none(), "{what}");
            if motion {
                assert!(has_row(&a, key), "{what}: sliding out");
                let sw = a.swipe_now().expect("on its way out");
                assert!(
                    !sw.refused && !sw.open && sw.pull.abs() >= crate::panel::swipe_kill(),
                    "{what}"
                );
                assert!(!sw.kept, "{what}: a delete goes out over red");
                assert!(a.frame_timer.running(), "{what}: the frames go on");
                // halfway through its shutting, counted from now: the time
                // the steps above took on a loaded PC is not in it
                a.swipe_end.as_mut().unwrap().since =
                    Instant::now() - Duration::from_millis((OUT_MS + SHUT_MS / 2) as u64);
                let sw = a.swipe_now().unwrap();
                assert!(
                    sw.shut > 0.0 && sw.shut < 1.0,
                    "{what}: shutting {}",
                    sw.shut
                );
                assert_eq!(sw.slid.abs(), crate::panel::content_width(), "{what}");
                a.swipe_end.as_mut().unwrap().since -= Duration::from_millis(SHUT_MS as u64);
                a.frame();
                assert!(a.swipe_end.is_none(), "{what}: over");
                assert!(!a.frame_timer.running(), "{what}: no frame loop at rest");
            }
            assert!(!has_row(&a, key), "{what}: gone from the list");
            assert!(has_row(&a, ROWS[1]), "{what}: the others stay");
            assert!(a.swipe_now().is_none(), "{what}");
            // the block is gone: another click sends nothing more
            a.drive_line("bin-click");
            assert_eq!(sent(&a).len(), 1, "{what}: once");
        }
    }

    /// Only a release on the block is a click: one let go off it, on the grey
    /// block with the red one's hit, or on a row that is not the open one,
    /// sends nothing and keeps the row open.
    #[test]
    fn a_release_off_the_red_block_is_no_click() {
        let mut a = swipe_app("swipe-bin-off");
        a.motion = false;
        open_row(&mut a, ROWS[0], crate::panel::swipe_kill() + 8.0);
        let id = format!("bin:{}", ROWS[0]);
        // the tile's own end, the block on the other side
        let e = a.entries().into_iter().find(|e| e.key == ROWS[0]).unwrap();
        a.fake = Some((e.rect.x + e.rect.w - 2, e.rect.y + e.rect.h / 2));
        a.hit(PANEL, &id, "down");
        a.hit(PANEL, &id, "up");
        assert!(
            sent(&a).is_empty() && a.swipe_open.is_some(),
            "off the block"
        );
        // on the grey block, inside the open distance
        let grey = a.block_screen(ROWS[0], 1.0, true).unwrap();
        a.fake = Some((grey.x + grey.w / 2, grey.y + grey.h / 2));
        a.hit(PANEL, &id, "up");
        assert!(
            sent(&a).is_empty() && a.swipe_open.is_some(),
            "on the grey block"
        );
        a.hit(PANEL, &format!("bin:{}", ROWS[1]), "up");
        assert!(
            sent(&a).is_empty() && a.swipe_open.is_some(),
            "not its block"
        );
        // on it
        a.fake = Some((e.rect.x + 4, e.rect.y + e.rect.h / 2));
        a.hit(PANEL, &id, "up");
        assert_eq!(sent(&a), [format!("delete {}", ROWS[0])]);
    }

    /// A press anywhere else - another row, the open row's own tile, the
    /// frame - shuts the open row: nothing sent, it springs back (animations
    /// on) or is just shut (off).
    #[test]
    fn a_press_elsewhere_shuts_the_open_row_and_sends_nothing() {
        let far = crate::panel::swipe_kill() + 8.0;
        for id in [
            format!("row:{}", ROWS[1]),
            format!("row:{}", ROWS[0]),
            format!("row:{LINE}"),
            "frame".to_string(),
        ] {
            for (dx, motion) in [(far, true), (-far, true), (far, false)] {
                let what = format!("{id} {dx} animations {motion}");
                let mut a = swipe_app("swipe-shut");
                a.motion = motion;
                open_row(&mut a, ROWS[0], dx);
                assert!(a.swipe_open.is_some(), "{what}");
                let (at, _) = a.row_point(ROWS[1], (0.0, 0.0)).unwrap();
                a.fake = Some(at);
                a.drive_down = true;
                a.hit(PANEL, &id, "down");
                assert!(a.swipe_open.is_none(), "{what}: shut");
                assert!(sent(&a).is_empty() && has_row(&a, ROWS[0]), "{what}");
                if motion {
                    let sw = a.swipe_now().expect("springing back");
                    assert!(
                        matches!(&a.swipe_end, Some(e) if e.end == End::Back),
                        "{what}"
                    );
                    assert!(
                        !sw.open && sw.pull.abs() <= crate::panel::swipe_kill(),
                        "{what}"
                    );
                    a.drive_down = false;
                    a.drag = None;
                    a.tile = None;
                    settle(&mut a);
                    assert!(a.swipe_end.is_none(), "{what}: back");
                    assert!(!a.frame_timer.running(), "{what}: no frame loop at rest");
                } else {
                    assert!(a.swipe_end.is_none(), "{what}: just shut");
                }
                assert!(a.swipe_now().is_none(), "{what}");
                assert!(sent(&a).is_empty(), "{what}");
            }
        }
        // a press on the open row's own red or grey block keeps it open;
        // another row's block shuts it
        let mut a = swipe_app("swipe-shut-blocks");
        a.motion = false;
        open_row(&mut a, ROWS[0], far);
        for id in [format!("more:{}", ROWS[0]), format!("bin:{}", ROWS[0])] {
            a.hit(PANEL, &id, "down");
            assert!(a.swipe_open.is_some(), "{id}: kept");
        }
        a.hit(PANEL, &format!("more:{}", ROWS[1]), "down");
        assert!(a.swipe_open.is_none(), "another row's: shut");
        assert!(sent(&a).is_empty());
    }

    /// Esc shuts the open row as a press elsewhere does; none open, it does
    /// nothing. A snapshot that no longer has the open row lets the open
    /// state go; one that makes it busy locks its bin and leaves it open.
    #[test]
    fn esc_and_a_lost_row_shut_the_open_row_and_a_busy_one_locks_it() {
        let far = crate::panel::swipe_kill() + 8.0;
        let mut a = swipe_app("swipe-esc");
        a.close_open();
        assert!(a.swipe_now().is_none() && a.swipe_end.is_none());
        open_row(&mut a, ROWS[0], far);
        a.close_open();
        assert!(a.swipe_open.is_none() && sent(&a).is_empty());
        assert!(matches!(&a.swipe_end, Some(e) if e.end == End::Back));
        settle(&mut a);
        assert!(a.swipe_now().is_none() && has_row(&a, ROWS[0]));
        // the host drops the row
        open_row(&mut a, ROWS[0], far);
        Rc::make_mut(&mut a.snap)["rows"] = serde_json::json!([row(ROWS[1], "busy", "vscode")]);
        a.sync_open();
        assert!(a.swipe_open.is_none() && a.swipe_end.is_none());
        assert!(a.swipe_now().is_none() && sent(&a).is_empty());
        // the host calls it busy
        let mut a = swipe_app("swipe-busy");
        open_row(&mut a, ROWS[0], far);
        Rc::make_mut(&mut a.snap)["rows"][0] = row(ROWS[0], "busy", "vscode");
        a.sync_open();
        assert!(a.swipe_open.is_some() && a.swipe_end.is_none() && sent(&a).is_empty());
        let sw = a.swipe_now().unwrap();
        assert!(sw.open && sw.refused, "open, its bin locked");
        // and one that still has it deletable leaves it be
        let mut a = swipe_app("swipe-same");
        open_row(&mut a, ROWS[0], far);
        a.sync_open();
        assert!(a.swipe_open.is_some() && a.swipe_end.is_none());
    }

    /// A swipe begun on another row, or on the open row itself, shuts the
    /// open one: one open at a time. A drag from the open row's own tile
    /// swipes it afresh from rest.
    #[test]
    fn a_new_swipe_shuts_the_open_row_and_only_one_is_open() {
        let far = crate::panel::swipe_kill() + 8.0;
        let mut a = swipe_app("swipe-two");
        a.motion = false;
        open_row(&mut a, ROWS[0], far);
        pull_row(&mut a, LINE, 30.0, 0.0);
        assert!(a.swipe_open.is_none(), "the first is shut");
        assert!(matches!(&a.drag, Some(Drag::Swipe(s)) if s.key == LINE));
        assert_eq!(a.swipe_now().unwrap().key, LINE);
        a.drive_line(&format!("row-move {LINE} 0 0"));
        a.drive_line("row-release");
        // the second opened, the first is no longer
        open_row(&mut a, LINE, -far);
        open_row(&mut a, ROWS[0], far);
        assert_eq!(a.swipe_open.as_ref().map(|o| o.key.as_str()), Some(ROWS[0]));
        // the open row dragged again starts from rest
        pull_row(&mut a, ROWS[0], 30.0, 0.0);
        assert!(a.swipe_open.is_none());
        let sw = a.swipe_now().unwrap();
        assert!(
            sw.key == ROWS[0] && sw.pull.abs() < 40.0 && !sw.open,
            "{}",
            sw.pull
        );
        a.drive_line("row-release");
        assert!(sent(&a).is_empty());
        assert!(has_row(&a, ROWS[0]) && has_row(&a, LINE));
    }

    /// A row deleted here stays off the list while the host's snapshots
    /// still have it - its delete waits for a PowerShell step - and is let
    /// go once one drops it, or after DROP_HOLD (a delete the host kept).
    #[test]
    fn a_deleted_row_stays_gone_until_the_host_drops_it() {
        let mut a = swipe_app("swipe-held");
        a.motion = false;
        open_row(&mut a, ROWS[0], crate::panel::swipe_kill() + 8.0);
        a.drive_line("bin-click");
        assert!(!has_row(&a, ROWS[0]));
        let both = serde_json::json!({
            "rows": [row(ROWS[0], "idle", "vscode"), row(ROWS[1], "busy", "vscode")],
        });
        let now = Instant::now();
        a.snap = both.clone().into();
        a.keep_dropped(now);
        assert!(!has_row(&a, ROWS[0]), "the host has not deleted it yet");
        assert!(has_row(&a, ROWS[1]));
        a.snap = serde_json::json!({ "rows": [row(ROWS[1], "busy", "vscode")] }).into();
        a.keep_dropped(now);
        assert!(a.dropped.is_empty(), "the host dropped it: let go");
        // one the host kept comes back after the hold
        a.snap = both.clone().into();
        a.drop_row(ROWS[1]);
        a.snap = both.into();
        a.keep_dropped(Instant::now() + super::super::DROP_HOLD);
        assert!(has_row(&a, ROWS[1]) && a.dropped.is_empty());
    }

    /// A row deleted here comes back at once when the host says the delete
    /// was not taken - a warn said of a delete or an archive about its key,
    /// newer than the click - and not for an older one, a dim one, or one
    /// about another row.
    #[test]
    fn a_deleted_row_comes_back_when_the_host_says_it_was_not_taken() {
        use serde_json::json;
        let mut a = swipe_app("swipe-kept");
        a.motion = false;
        let rows = json!([
            row(ROWS[0], "idle", "vscode"),
            row(ROWS[1], "busy", "vscode")
        ]);
        let with = |events: serde_json::Value| json!({ "rows": rows.clone(), "events": events });
        let said = |said: &str, tone: &str, about: &str, at: i64| json!({ "id": format!("1-{at}"), "at": at, "kind": "said", "said": said, "tone": tone, "about": about, "text": "x", "ms": 20000 });
        a.snap = with(json!([])).into();
        a.drop_row(ROWS[0]);
        let at = a.dropped[0].2;
        for (what, ev) in [
            ("an older warn", said("delete", "warn", ROWS[0], at - 1)),
            ("a dim one", said("delete", "dim", ROWS[0], at + 1)),
            ("another row's", said("delete", "warn", ROWS[1], at + 1)),
            ("not a delete's", said("open", "warn", ROWS[0], at + 1)),
        ] {
            a.snap = with(json!([ev])).into();
            a.keep_dropped(Instant::now());
            assert!(!has_row(&a, ROWS[0]), "{what}: still gone");
        }
        for word in ["delete", "archive"] {
            a.snap = with(json!([])).into();
            a.dropped.clear();
            a.drop_row(ROWS[0]);
            let at = a.dropped[0].2;
            a.snap = with(json!([said(word, "warn", ROWS[0], at)])).into();
            a.keep_dropped(Instant::now());
            assert!(has_row(&a, ROWS[0]) && a.dropped.is_empty(), "{word}: back");
        }
    }

    /// Let go short of the kill distance nothing is sent: the row springs
    /// back (or just stays, animations off).
    #[test]
    fn a_release_short_of_the_kill_distance_springs_back_and_sends_nothing() {
        let short = crate::panel::swipe_kill() - 6.0;
        for (key, dx, motion) in [
            (ROWS[0], short, true),
            (LINE, -short, true),
            (ROWS[0], short, false),
        ] {
            let what = format!("{key} {dx} animations {motion}");
            let mut a = swipe_app("swipe-short");
            a.motion = motion;
            pull_row(&mut a, key, dx, 0.0);
            let held = a.swipe_now().unwrap();
            assert!(held.pull.abs() > 10.0 && !held.refused, "{what}");
            a.drive_line("row-release");
            assert!(sent(&a).is_empty(), "{what}");
            assert!(has_row(&a, key), "{what}");
            assert!(a.drag.is_none(), "{what}");
            if motion {
                let back = a.swipe_now().expect("springing back");
                assert!(
                    back.pull.abs() <= held.pull.abs() && back.shut == 0.0,
                    "{what}"
                );
                a.swipe_end.as_mut().unwrap().since -= Duration::from_millis(BACK_MS as u64);
                a.frame();
                assert!(a.swipe_end.is_none(), "{what}: back");
                assert!(!a.frame_timer.running(), "{what}: no frame loop at rest");
            } else {
                assert!(a.swipe_end.is_none(), "{what}: it just stays");
            }
            assert!(a.swipe_now().is_none(), "{what}");
            assert!(sent(&a).is_empty() && has_row(&a, key), "{what}");
        }
    }

    /// A row that cannot be deleted now - at work, waiting, in a terminal or
    /// a run - slides with the pointer as any, however far it is pulled (to
    /// the stack's width), and a release past the kill opens it, its bin
    /// locked, sending nothing.
    #[test]
    fn a_refused_row_slides_and_opens_and_sends_nothing() {
        for (status, whence) in [
            ("busy", "vscode"),
            ("waiting", "vscode"),
            ("idle", "terminal"),
            ("idle", "run"),
        ] {
            let mut a = swipe_app("swipe-refused");
            Rc::make_mut(&mut a.snap)["rows"][1] = row(ROWS[1], status, whence);
            let far = crate::panel::swipe_kill() * 3.0;
            for dx in [far, -far] {
                pull_row(&mut a, ROWS[1], dx, 0.0);
                let sw = a.swipe_now().unwrap();
                let what = format!("{status} {whence} {dx}");
                assert!(sw.refused, "{what}");
                assert!(
                    sw.pull.abs() > crate::panel::swipe_kill(),
                    "{what}: pulled past it"
                );
                assert_eq!(
                    sw.slid,
                    sw.pull.clamp(
                        -crate::panel::content_width(),
                        crate::panel::content_width()
                    ),
                    "{what}: slid with the pull"
                );
                a.drive_line("row-release");
                assert!(sent(&a).is_empty(), "{what}");
                assert!(has_row(&a, ROWS[1]), "{what}");
                assert!(
                    matches!(&a.swipe_end, Some(e) if e.end == End::Open),
                    "{what}: it eases open"
                );
                let held = a.swipe_open.as_ref().expect("open");
                assert_eq!(
                    held.pull,
                    dx.signum() * crate::panel::swipe_kill(),
                    "{what}"
                );
                assert!(a.swipe_now().unwrap().refused, "{what}: its bin is locked");
                a.swipe_open = None;
                a.swipe_end = None;
            }
        }
    }

    /// A row that goes while it is dragged opens nothing.
    #[test]
    fn a_row_gone_mid_swipe_opens_nothing() {
        let mut a = swipe_app("swipe-gone");
        pull_row(&mut a, ROWS[0], crate::panel::swipe_kill() + 8.0, 0.0);
        Rc::make_mut(&mut a.snap)["rows"] = serde_json::json!([]);
        assert!(a.swipe_now().unwrap().refused);
        a.drive_line("row-release");
        assert!(sent(&a).is_empty());
        assert!(a.swipe_open.is_none());
        assert!(matches!(&a.swipe_end, Some(e) if e.end == End::Back));
    }

    /// The pull follows the pointer in units, either way; a swipe at rest
    /// draws nothing.
    #[test]
    fn the_swipe_is_drawn_from_the_pointers_pull() {
        let mut a = swipe_app("swipe-pull");
        assert!(a.swipe_now().is_none());
        pull_row(&mut a, ROWS[0], -40.0, 0.0);
        let sw = a.swipe_now().unwrap();
        assert_eq!(sw.key, ROWS[0]);
        assert!((sw.pull + 40.0).abs() <= 1.0 / a.px(), "{}", sw.pull);
        assert_eq!(sw.slid, sw.pull, "a deletable row follows it");
        assert_eq!((sw.shut, sw.open), (0.0, false));
    }

    /// A swiped row let go goes out as a kill, back as a spring and open as
    /// a hold: the pull to the stack's width, then its slot shut; or the
    /// pull eased to nothing; or to the kill distance, from either side.
    #[test]
    fn a_row_let_go_goes_out_or_back_or_open_in_time() {
        let w = crate::panel::content_width();
        let out = SwipeEnd {
            key: "k".into(),
            pull: -60.0,
            end: End::Kill,
            since: Instant::now(),
            kept: false,
        };
        assert_eq!(out.at(0), (-60.0, 0.0, false));
        assert_eq!(out.at(OUT_MS), (-w, 0.0, false));
        let (p, shut, done) = out.at(OUT_MS + SHUT_MS / 2);
        assert_eq!((p, done), (-w, false));
        assert!(shut > 0.5 && shut < 1.0, "{shut}");
        assert_eq!(out.at(OUT_MS + SHUT_MS), (-w, 1.0, true));
        let back = SwipeEnd {
            key: "k".into(),
            pull: 30.0,
            end: End::Back,
            since: Instant::now(),
            kept: false,
        };
        assert_eq!(back.at(0), (30.0, 0.0, false));
        let (p, shut, done) = back.at(BACK_MS / 2);
        assert!(p > 0.0 && p < 30.0 && shut == 0.0 && !done, "{p}");
        assert_eq!(back.at(BACK_MS), (0.0, 0.0, true));
        let kill = crate::panel::swipe_kill();
        for pull in [kill + 30.0, -(kill + 30.0), kill] {
            let open = SwipeEnd {
                key: "k".into(),
                pull,
                end: End::Open,
                since: Instant::now(),
                kept: false,
            };
            assert_eq!(open.at(0), (pull, 0.0, false));
            for ms in [1, OPEN_MS / 2, OPEN_MS - 1] {
                let (p, shut, done) = open.at(ms);
                assert!(p.abs() >= kill && p.abs() <= pull.abs(), "{p}");
                assert_eq!((p.signum(), shut, done), (pull.signum(), 0.0, false));
            }
            assert_eq!(open.at(OPEN_MS), (pull.signum() * kill, 0.0, true));
        }
    }

    /// A new swipe while a deleted row is still going out lets that one go
    /// at once.
    #[test]
    fn a_new_swipe_ends_the_last_ones_exit() {
        let mut a = swipe_app("swipe-again");
        open_row(&mut a, ROWS[0], crate::panel::swipe_kill() + 8.0);
        a.drive_line("bin-click");
        assert!(has_row(&a, ROWS[0]));
        pull_row(&mut a, LINE, 30.0, 0.0);
        assert!(!has_row(&a, ROWS[0]), "gone as the next begins");
        assert!(matches!(&a.drag, Some(Drag::Swipe(s)) if s.key == LINE));
    }

    /// A row in use swipes open, its bin locked: a click on the bin sends
    /// nothing, keeps the row open and says IN USE at the foot for
    /// IN_USE_SAY; so does one on a row that turned busy while open.
    #[test]
    fn a_click_on_a_locked_bin_sends_nothing_and_says_in_use() {
        let far = crate::panel::swipe_kill() + 8.0;
        for (status, whence) in [
            ("busy", "vscode"),
            ("waiting", "vscode"),
            ("idle", "terminal"),
            ("idle", "run"),
        ] {
            let what = format!("{status} {whence}");
            let mut a = swipe_app("swipe-locked");
            Rc::make_mut(&mut a.snap)["rows"][1] = row(ROWS[1], status, whence);
            Rc::make_mut(&mut a.snap)["rows"][1]["title"] = serde_json::json!("Fix the build");
            open_row(&mut a, ROWS[1], far);
            assert!(a.swipe_open.is_some() && a.said.is_none(), "{what}");
            a.drive_line("bin-click");
            assert!(sent(&a).is_empty(), "{what}");
            assert!(a.swipe_open.is_some() && a.swipe_end.is_none(), "{what}");
            assert!(has_row(&a, ROWS[1]), "{what}");
            let x = a.said.as_ref().expect("IN USE said");
            let said = &x.said;
            assert_eq!(
                (said.kind.as_str(), said.tone.as_str(), said.word.as_str()),
                ("inuse", "dim", "IN USE"),
                "{what}"
            );
            assert_eq!(
                (said.about.as_str(), x.id.as_str()),
                (ROWS[1], ""),
                "{what}"
            );
            assert_eq!(
                said.text,
                "'Fix the build' is in use - not deleted while it works, waits on you or runs in a terminal",
                "{what}"
            );
            let left = x.until.saturating_duration_since(Instant::now());
            assert!(
                left > IN_USE_SAY - Duration::from_secs(1) && left <= IN_USE_SAY,
                "{what}: {left:?}"
            );
        }
        // turned busy after it was opened
        let mut a = swipe_app("swipe-locked-late");
        open_row(&mut a, ROWS[0], far);
        Rc::make_mut(&mut a.snap)["rows"][0] = row(ROWS[0], "busy", "vscode");
        a.sync_open();
        a.drive_line("bin-click");
        assert!(sent(&a).is_empty() && a.swipe_open.is_some());
        assert!(a.said.as_ref().is_some_and(|x| x.said.kind == "inuse"));
        // an idle Codex chat's: refused for what it is, not as in use
        let mut a = swipe_app("swipe-locked-codex");
        Rc::make_mut(&mut a.snap)["rows"][1] = row(ROWS[1], "idle", "vscode");
        Rc::make_mut(&mut a.snap)["rows"][1]["provider"] = serde_json::json!("codex");
        Rc::make_mut(&mut a.snap)["rows"][1]["title"] = serde_json::json!("Codex job");
        open_row(&mut a, ROWS[1], far);
        a.drive_line("bin-click");
        assert!(sent(&a).is_empty() && has_row(&a, ROWS[1]));
        let said = &a.said.as_ref().expect("CLAUDE ONLY said").said;
        assert_eq!(
            (said.word.as_str(), said.text.as_str()),
            (
                "CLAUDE ONLY",
                "'Codex job' is not a Claude chat - only a Claude chat is deleted here"
            )
        );
        // a VS Code Copilot chat's says where it is deleted
        let mut a = swipe_app("swipe-locked-copilot");
        Rc::make_mut(&mut a.snap)["rows"][1] = row(ROWS[1], "idle", "vscode");
        Rc::make_mut(&mut a.snap)["rows"][1]["provider"] = serde_json::json!("copilotcli");
        Rc::make_mut(&mut a.snap)["rows"][1]["title"] = serde_json::json!("Copilot job");
        open_row(&mut a, ROWS[1], far);
        a.drive_line("bin-click");
        assert!(sent(&a).is_empty() && has_row(&a, ROWS[1]));
        let said = &a.said.as_ref().expect("IN VS CODE said").said;
        assert_eq!(
            (said.word.as_str(), said.text.as_str()),
            (
                "IN VS CODE",
                "'Copilot job': delete it in VS Code, where it is open"
            )
        );
        // a deletable one says nothing of the kind
        let mut a = swipe_app("swipe-unlocked");
        a.motion = false;
        open_row(&mut a, ROWS[0], far);
        a.drive_line("bin-click");
        assert_eq!(sent(&a), [format!("delete {}", ROWS[0])]);
        assert!(a.said.is_none());
    }

    /// The grey block is the inner half of the open distance, the red the
    /// outer, either way the row went; a click on the grey one sends nothing
    /// and leaves the row open (its menu is the popup's).
    #[test]
    fn the_grey_block_is_the_inner_half_and_its_click_sends_nothing() {
        let far = crate::panel::swipe_kill() + 8.0;
        let mut a = swipe_app("swipe-grey");
        a.motion = false;
        let half = crate::panel::more_w() * a.px();
        for (side, dx) in [(1.0, far), (-1.0, -far)] {
            open_row(&mut a, ROWS[0], dx);
            let e = a.entries().into_iter().find(|e| e.key == ROWS[0]).unwrap();
            let red = a.block_screen(ROWS[0], side, false).unwrap();
            let grey = a.block_screen(ROWS[0], side, true).unwrap();
            for r in [red, grey] {
                assert!((f64::from(r.w) - half).abs() <= 1.0, "{side}: {r:?}");
                assert_eq!((r.y, r.h), (e.rect.y, e.rect.h), "{side}");
            }
            if side > 0.0 {
                assert_eq!(red.x, e.rect.x, "red outermost");
                assert!((grey.x - (red.x + red.w)).abs() <= 1, "grey beside the row");
            } else {
                assert_eq!(red.x + red.w, e.rect.x + e.rect.w, "red outermost");
                assert!((grey.x + grey.w - red.x).abs() <= 1, "grey beside the row");
            }
            // only the open row has blocks to click, and only under the pointer
            assert!(a.open_block(ROWS[1], true).is_none());
            a.fake = Some((grey.x + grey.w / 2, grey.y + grey.h / 2));
            assert_eq!(a.open_block(ROWS[0], true), Some(grey));
            assert!(a.open_block(ROWS[0], false).is_none());
            a.fake = Some((red.x + red.w / 2, red.y + red.h / 2));
            assert_eq!(a.open_block(ROWS[0], false), Some(red));
            assert!(a.open_block(ROWS[0], true).is_none());
            a.fake = None;
            // its click opens the row's menu: nothing sent, the row open
            a.drive_line("more-click");
            assert!(sent(&a).is_empty() && a.swipe_open.is_some(), "{side}");
            assert!(a.popup.is_some(), "{side}: the menu is up");
            // another row's has no open block to click; the same one's
            // again shuts the menu and the row
            a.drive_line(&format!("more-click {}", ROWS[1]));
            assert!(a.popup.is_some() && a.swipe_open.is_some(), "{side}");
            a.drive_line(&format!("more-click {}", ROWS[0]));
            assert!(a.popup.is_none() && a.swipe_open.is_none(), "{side}");
            assert!(sent(&a).is_empty() && a.said.is_none(), "{side}");
        }
    }

    /// A row sent away - deleted, snoozed or archived - sends its verb once
    /// and slides out and shuts, a delete over red and the others over grey
    /// (animations on), or just goes (off), however it stood: open, or
    /// springing back from it as its menu shut; and a row in use is not
    /// refused while it goes. It stays off the list while the snapshots
    /// still have it.
    #[test]
    fn a_row_sent_away_slides_out_and_stays_off_the_list() {
        let far = crate::panel::swipe_kill() + 8.0;
        let kill = crate::panel::swipe_kill();
        // the Recent line of a chat: one with a session, so a verb on it can
        // reach the host
        let line = serde_json::json!({ "key": LINE, "kind": "recent", "provider": "claude",
            "status": "recent", "stateText": "2h ago", "sessionId": "9d3e0b7c" });
        for (key, motion, verb, kept) in [
            (ROWS[0], true, "delete s:1", false),
            (ROWS[0], true, "snooze s:1 1h", true),
            (ROWS[0], true, "archive s:1", true),
            (ROWS[1], true, "archive s:2", true),
            (LINE, true, "archive r:1", true),
            (LINE, true, "delete r:1", false),
            (ROWS[0], false, "archive s:1", true),
            (ROWS[1], false, "snooze s:2 1h", true),
            (LINE, false, "archive r:1", true),
        ] {
            let what = format!("{key} {verb} animations {motion}");
            let mut a = swipe_app("swipe-away");
            Rc::make_mut(&mut a.snap)["recent"] = serde_json::json!([line.clone()]);
            a.motion = motion;
            let _ = std::fs::remove_file(a.data.join(crate::device::ev::FILE));
            std::fs::write(a.data.join("device.json"), "{}").unwrap();
            open_row(&mut a, key, -far);
            a.send_away(key, verb);
            assert_eq!(sent(&a), [verb.to_string()], "{what}");
            // the desk device hears of a delete and an archive, whatever the view
            let told = std::fs::read_to_string(a.data.join(crate::device::ev::FILE));
            let named = told.is_ok_and(|t| t.contains(&format!("\"key\":\"{key}\"")));
            assert_eq!(named, !verb.starts_with("snooze"), "{what}");
            assert!(a.swipe_open.is_none(), "{what}");
            if motion {
                assert!(has_row(&a, key), "{what}: sliding out");
                let sw = a.swipe_now().expect("on its way out");
                assert!(
                    !sw.refused && !sw.open && sw.pull <= -kill && sw.kept == kept,
                    "{what}"
                );
                assert!(a.frame_timer.running(), "{what}: the frames go on");
                a.swipe_end.as_mut().unwrap().since -=
                    Duration::from_millis((OUT_MS + SHUT_MS) as u64);
                a.frame();
                assert!(a.swipe_end.is_none(), "{what}: over");
            } else {
                assert!(a.swipe_end.is_none(), "{what}: just goes");
            }
            assert!(!has_row(&a, key), "{what}: gone from the list");
            // the host's next snapshot still has it, the line included
            let both = serde_json::json!({
                "rows": [row(ROWS[0], "idle", "vscode"), row(ROWS[1], "busy", "vscode")],
                "recent": [line.clone()],
            });
            a.snap = both.into();
            a.keep_dropped(Instant::now());
            assert!(!has_row(&a, key), "{what}: kept off");
        }
        // as the menu shut: springing back, then sent away from there
        let mut a = swipe_app("swipe-away-back");
        open_row(&mut a, ROWS[0], far);
        a.close_open();
        assert!(matches!(&a.swipe_end, Some(e) if e.end == End::Back));
        a.send_away(ROWS[0], "archive s:1");
        assert!(matches!(&a.swipe_end, Some(e) if e.end == End::Kill));
        let sw = a.swipe_now().unwrap();
        assert!(sw.pull >= kill && sw.kept && !sw.open, "{}", sw.pull);
        // a row not open is just gone
        let mut a = swipe_app("swipe-away-closed");
        a.send_away(ROWS[0], "snooze s:1 1h");
        assert!(a.swipe_end.is_none() && !has_row(&a, ROWS[0]));
        assert_eq!(sent(&a), ["snooze s:1 1h"]);
    }

    /// Panel view with the row `key` swiped open and its menu up (the
    /// grey block's click), animations on or off.
    fn menu_app(name: &str, key: &str, motion: bool) -> App {
        let mut a = swipe_app(name);
        a.motion = motion;
        open_row(&mut a, key, crate::panel::swipe_kill() + 8.0);
        a.drive_line("more-click");
        assert!(a.popup.is_some() && a.swipe_open.is_some(), "{name}");
        a
    }

    /// The names of the row menu's items as it shows them.
    fn shown(a: &App) -> Vec<&'static str> {
        a.menu_shown().unwrap().iter().map(|i| i.name).collect()
    }

    /// The grey block's click opens the row's menu - for a chat in use as
    /// well - and the row stays open under it; the block's click again shuts
    /// the menu and the row.
    #[test]
    fn the_dots_open_the_row_menu_and_the_row_stays_open() {
        for key in ROWS {
            let mut a = menu_app("rowmenu-open", key, false);
            let want = ["row-read", "row-snooze", "row-open", "", "row-archive"];
            assert_eq!(shown(&a), want, "{key}");
            assert_eq!(a.menu_drawn()["row"], key, "{key}");
            assert!(sent(&a).is_empty(), "{key}");
            // the busy chat's items are greyed, the menu is up all the same
            let grey = a.menu_shown().unwrap().iter().filter(|i| i.grayed).count();
            assert_eq!(grey, if key == ROWS[1] { 2 } else { 0 }, "{key}");
            // a click on a greyed item does nothing, and so does the drive's
            if key == ROWS[1] {
                for item in ["row-archive", "row-read"] {
                    a.drive_line(&format!("menu {item}"));
                    assert!(
                        a.popup.is_some() && a.swipe_open.is_some() && sent(&a).is_empty(),
                        "{key}: {item}"
                    );
                }
            }
            a.drive_line("more-click");
            assert!(
                a.popup.is_none() && a.swipe_open.is_none(),
                "{key}: both shut"
            );
            assert!(sent(&a).is_empty(), "{key}");
        }
    }

    /// Esc and a driven close shut the row's menu and spring its row back;
    /// the tray's menu over an open row shuts alone.
    #[test]
    fn shutting_the_row_menu_shuts_its_row_and_the_tray_menu_leaves_it() {
        for how in ["menu-key esc", "menu-close"] {
            let mut a = menu_app("rowmenu-shut", ROWS[0], true);
            a.drive_line(how);
            assert!(a.popup.is_none() && a.swipe_open.is_none(), "{how}");
            assert!(
                matches!(&a.swipe_end, Some(e) if e.end == End::Back),
                "{how}: the row springs back"
            );
            assert!(sent(&a).is_empty(), "{how}");
        }
        let mut a = swipe_app("rowmenu-tray");
        open_row(&mut a, ROWS[0], crate::panel::swipe_kill() + 8.0);
        // the pointer's menu, as open_menu makes it (it needs started windows)
        let items = a.menu(true);
        a.open_menu_at(Rect::new(0, 0, 0, 0), items, None);
        assert!(a.popup.is_some() && a.menu_drawn()["row"].is_null());
        a.drive_line("menu-close");
        assert!(
            a.popup.is_none() && a.swipe_open.is_some(),
            "the row stays open"
        );
    }

    /// The keys take the tray's menu into Skin, the head's first row lit as
    /// it opens; Right on an item goes no deeper, and Left shuts one level a
    /// press.
    #[test]
    fn the_keys_walk_the_menu_into_skin_and_back() {
        // a panel-only menu has no Skin (trayicon::menu_of)
        if PANEL_ONLY {
            return;
        }
        let mut a = swipe_app("menu-levels");
        let items = a.menu(true);
        a.open_menu_at(Rect::new(0, 0, 0, 0), items, None);
        let lit = |a: &App| -> Vec<String> {
            serde_json::from_value(a.menu_drawn()["lit"].clone()).unwrap()
        };
        for _ in 0..30 {
            if lit(&a).first().is_some_and(|n| n == "skin") {
                break;
            }
            a.drive_line("menu-key down");
        }
        a.drive_line("menu-key right");
        assert_eq!(lit(&a), ["skin", "skin-pack"]);
        // an item at the second level takes Right and goes no deeper
        a.drive_line("menu-key right");
        assert_eq!(lit(&a).len(), crate::menu::LEVELS);
        assert!(a.popup.is_some());
        a.drive_line("menu-key left");
        assert_eq!(lit(&a), ["skin"]);
        a.drive_line("menu-key esc");
        assert!(a.popup.is_none());
    }

    /// The drive's `menu <setting>` lines reach the picks the menu's items
    /// made (prefs::drive_pick), each sending its verb; Demo mode outside a
    /// checkout and a word no item had send nothing.
    #[test]
    fn a_drive_menu_line_picks_a_setting_the_menu_no_longer_holds() {
        let mut a = swipe_app("menu-drive-settings");
        for line in [
            "theme:light",
            "recent:off",
            "cut:continue",
            "hud:100",
            "char:200",
            "opacity:50",
            "rows:12",
            "anim:on",
            "crash-on",
            "crash-off",
            "phone",
            "lines",
            "demo",
            "lock",
        ] {
            a.drive_line(&format!("menu {line}"));
        }
        assert_eq!(
            sent(&a),
            [
                "config theme light",
                "config recent 0",
                "auto-on",
                "config hudSize 100",
                "config characterSize 200",
                "config opacity 0.50",
                "config maxRows 12",
                "config animations on",
                "crash-on",
                "crash-off",
                "phone",
                "config panelLines on",
            ]
        );
        // shown at once, as a pick of the item was
        assert_eq!(a.theme_name(), "light");
        assert_eq!((a.opacity(), a.max_rows()), (0.5, 12));
        // the lines' verb is the other setting, as its tick's was
        a.snap = serde_json::json!({ "config": { "panelLines": "on" } }).into();
        a.drive_line("menu lines");
        assert_eq!(sent(&a).last().unwrap(), "config panelLines off");
    }

    /// Settings..., in the menu or by the drive, starts the window with no
    /// page (the seam takes the line): it keeps the page it has.
    #[cfg(windows)]
    #[test]
    fn the_settings_item_opens_the_window() {
        let mut a = swipe_app("menu-settings-window");
        let root = a.data.parent().unwrap().display().to_string();
        let lines = crate::settings::launch::seamed("app-settings", || {
            a.drive_line("menu settings");
        });
        assert_eq!(lines, [format!("--settings --root {root}")]);
        assert!(sent(&a).is_empty(), "no verb to the host");
    }

    /// Mark read sends its verb and the row springs back with the menu;
    /// Snooze and Archive send theirs and the row slides out over grey and
    /// goes (animations on) or just goes (off); Open runs the chip's open.
    #[test]
    fn a_row_menu_pick_sends_its_verb_and_shuts_or_sends_the_row_away() {
        for motion in [true, false] {
            let what = format!("animations {motion}");
            let mut a = menu_app("rowmenu-read", ROWS[0], motion);
            Rc::make_mut(&mut a.snap)["rows"][0]["unread"] = serde_json::json!(true);
            // the menu was built before the dot: Mark unread it is
            a.drive_line("menu unread s:1");
            assert_eq!(sent(&a), ["unread s:1"], "{what}");
            assert!(a.popup.is_none() && a.swipe_open.is_none(), "{what}");
            assert!(has_row(&a, ROWS[0]), "{what}: the row stays");
            assert_eq!(
                a.swipe_end.as_ref().map(|e| e.end),
                motion.then_some(End::Back),
                "{what}"
            );

            for (verb, word) in [
                ("snooze s:1 4h", "snooze-pick"),
                ("archive s:1", "row-archive"),
            ] {
                let mut a = menu_app("rowmenu-away", ROWS[0], motion);
                a.drive_line(&format!("menu {verb}"));
                assert_eq!(sent(&a), [verb.to_string()], "{what} {word}");
                assert!(a.popup.is_none() && a.swipe_open.is_none(), "{what} {word}");
                if motion {
                    assert!(has_row(&a, ROWS[0]), "{what} {word}: sliding out");
                    let sw = a.swipe_now().expect("on its way out");
                    assert!(
                        sw.kept && !sw.open && sw.pull >= crate::panel::swipe_kill(),
                        "{word}"
                    );
                    assert!(matches!(&a.swipe_end, Some(e) if e.end == End::Kill));
                    settle(&mut a);
                }
                assert!(
                    !has_row(&a, ROWS[0]) && a.swipe_end.is_none(),
                    "{what} {word}"
                );
            }
        }
        let mut a = menu_app("rowmenu-open-pick", ROWS[0], true);
        a.drive_line("menu open s:1");
        a.native_poll();
        assert_eq!(
            sent(&a),
            ["opened s:1 nostart"],
            "a test's open falls back at once"
        );
        assert!(a.popup.is_none() && a.swipe_open.is_none());
        assert!(has_row(&a, ROWS[0]));
    }

    /// An Archive picked after the row turned busy is refused at the pick:
    /// nothing sent, the row stays.
    #[test]
    fn an_archive_the_row_now_refuses_is_not_sent() {
        let mut a = menu_app("rowmenu-refused", ROWS[0], false);
        Rc::make_mut(&mut a.snap)["rows"][0] = row(ROWS[0], "busy", "vscode");
        a.drive_line("menu archive s:1");
        assert!(sent(&a).is_empty());
        assert!(has_row(&a, ROWS[0]) && a.popup.is_none() && a.swipe_open.is_none());
    }

    /// The menu goes with its row, the poll seeing it: the row gone from the
    /// snapshot, deleted by its bin with the menu up, or another row pressed.
    #[test]
    fn the_row_menu_shuts_when_its_row_goes() {
        let mut a = menu_app("rowmenu-gone", ROWS[0], false);
        Rc::make_mut(&mut a.snap)["rows"] = serde_json::json!([]);
        a.sync_open();
        a.menu_poll();
        assert!(
            a.popup.is_none() && a.swipe_open.is_none(),
            "gone from the snapshot"
        );

        let mut a = menu_app("rowmenu-bin", ROWS[0], false);
        a.drive_line("bin-click");
        assert_eq!(sent(&a), ["delete s:1"]);
        assert!(a.banner.is_none(), "the panel's delete leaves no banner");
        a.menu_poll();
        assert!(
            a.popup.is_none() && !has_row(&a, ROWS[0]),
            "deleted with the menu up"
        );

        let mut a = menu_app("rowmenu-other", ROWS[0], true);
        a.drive_line(&format!("row-press {}", ROWS[1]));
        a.menu_poll();
        assert!(
            a.popup.is_none() && a.swipe_open.is_none(),
            "another row pressed"
        );
        assert!(sent(&a).is_empty());
    }

    /// A press on the bar's gear with a row's menu up shuts the menu and the
    /// row, the poll seeing the row shut before the release or not, and the
    /// release opens no tray menu: the press's stamp (menu_shut) is set.
    #[test]
    fn one_click_on_the_gear_shuts_the_row_menu_and_opens_no_other() {
        for polled in [false, true] {
            let mut a = menu_app("rowmenu-gear", ROWS[0], false);
            a.hit(BAR, "gear", "down");
            assert!(a.popup.is_none() && a.swipe_open.is_none(), "{polled}");
            if polled {
                a.menu_poll();
            }
            assert!(
                a.menu_shut.is_some(),
                "{polled}: the release's menu is swallowed"
            );
            a.hit(BAR, "gear", "up");
            assert!(a.popup.is_none(), "{polled}");
        }
    }

    /// A pick in the tray's Snoozed submenu wakes the chat: `unsnooze` with
    /// the row's key, through the menu's own pick.
    #[test]
    fn a_snoozed_chat_picked_in_the_tray_is_woken() {
        let mut a = swipe_app("rowmenu-unsnooze");
        assert!(sent(&a).is_empty());
        Rc::make_mut(&mut a.snap)["header"] =
            serde_json::json!({ "snoozed": [{ "sessionId": "abc", "title": "T", "until": 1 }] });
        a.drive_line("menu unsnooze s:abc");
        assert_eq!(sent(&a), ["unsnooze s:abc"]);
    }

    /// The bin is gone from Panel view: the old drive line deletes nothing,
    /// and a chip offers no delete for a deletable row or a refused one.
    #[test]
    fn there_is_no_bin_to_click_in_panel_view() {
        let mut a = swipe_app("swipe-nobin");
        a.drive_line("hover s:1");
        a.drive_line("click delete");
        assert!(sent(&a).is_empty());
        for r in model::list(&a.snap, "rows") {
            assert_eq!(chip_acts(r), ["open"], "{r}");
        }
    }

    /// The chip up for the first row, as a rest has left it.
    fn card_app(name: &str) -> App {
        let mut a = swipe_app(name);
        let e = a.entries().remove(0);
        a.chip.st.key = e.key.clone();
        a.chip.entry = Some(e);
        a
    }

    /// The chip up for the first row, its window on the ring, and the two
    /// rows then swapped, as a chat that finishes re-sorts them. Also the
    /// middle of the ring's old place.
    fn resorted_app(name: &str) -> (App, (i32, i32)) {
        let mut a = card_app(name);
        a.chip.visible = true;
        a.visible[CHIP] = true;
        let old = a.chip.entry.as_ref().unwrap().rect;
        a.pos[CHIP] = (old.x, old.y);
        a.sizes[CHIP] = (old.w, old.h);
        let items = &mut a.built.as_mut().unwrap().items;
        let i = items.iter().position(|it| it.key == ROWS[0]).unwrap();
        let j = items.iter().position(|it| it.key == ROWS[1]).unwrap();
        let (ri, rj) = (items[i].rect, items[j].rect);
        let (ti, tj) = (items[i].tile, items[j].tile);
        (items[i].rect, items[j].rect) = (rj, ri);
        (items[i].tile, items[j].tile) = (tj, ti);
        (a, (old.x + old.w / 2, old.y + old.h / 2))
    }

    /// The ring goes with its row when the list re-sorts under it, and the
    /// pointer left on another row then takes the chip down.
    #[test]
    fn the_ring_follows_its_row_when_the_list_re_sorts() {
        let (mut a, at) = resorted_app("ring-follows");
        a.chip_check(at, false, true);
        assert_eq!(a.chip.key(), ROWS[0], "the old place would hold it");
        a.chip_follow();
        let e = a.entries().into_iter().find(|e| e.key == ROWS[0]).unwrap();
        let c = a.chip.entry.as_ref().unwrap();
        assert_eq!((c.rect, c.tile), (e.rect, e.tile), "where its row is now");
        assert!(!e.rect.holds(at.0, at.1), "the pointer is off it");
        // the window placed there, as App::layout does
        a.pos[CHIP] = (e.rect.x, e.rect.y);
        a.chip_check(at, false, true);
        assert!(a.chip.key().is_empty(), "gone: no click opens the old chat");
    }

    /// The pointer on the card keeps the chip as its row moves.
    #[test]
    fn a_card_under_the_pointer_stays_as_its_row_moves() {
        let (mut a, _) = resorted_app("ring-follows-card");
        a.chip_follow();
        let r = a.chip.entry.as_ref().unwrap().rect;
        a.pos[CHIP] = (r.x, r.y);
        a.visible[CARD] = true;
        a.pos[CARD] = (2000, 100);
        a.sizes[CARD] = (200, 80);
        a.chip_check((2050, 120), false, false);
        assert_eq!(a.chip.key(), ROWS[0]);
        assert_eq!(a.chip.entry.as_ref().unwrap().rect, r);
    }

    /// Its row gone, the ring goes too; a card on its way out keeps it for
    /// its key's blink.
    #[test]
    fn the_ring_goes_when_its_row_does() {
        for going in [false, true] {
            let (mut a, _) = resorted_app("ring-row-gone");
            a.built
                .as_mut()
                .unwrap()
                .items
                .retain(|it| it.key != ROWS[0]);
            a.card.going = going;
            a.chip_follow();
            assert_eq!(a.chip.key().is_empty(), !going, "going {going}");
        }
    }

    /// The first chat cut off with its auto in `state`, as the snapshot and
    /// the chip's entry both have it.
    fn set_auto(a: &mut App, state: &str) {
        let r = &mut Rc::make_mut(&mut a.snap)["rows"][0];
        r["status"] = "cutoff".into();
        r["auto"] = serde_json::json!({ "state": state });
        let r = r.clone();
        a.chip.entry.as_mut().unwrap().row = r;
    }

    /// Panel view with the chip up for a cut-off chat whose auto is in
    /// `state`, the pointer on its card.
    fn reply_app(name: &str, state: &str) -> App {
        let mut a = card_app(name);
        set_auto(&mut a, state);
        card_on(&mut a, "s:1");
        a
    }

    fn reply_click(a: &mut App, id: &str) {
        a.hit(CARD, id, "down");
        a.hit(CARD, id, "up");
    }

    /// A click on a reply sends its command once, and the card stays up
    /// with the reply sending: another click on it, or on the other one,
    /// sends nothing more while the state is as it was.
    #[test]
    fn a_reply_click_sends_once_and_keeps_the_card() {
        let mut a = reply_app("reply-click", "off");
        reply_click(&mut a, "reply:continue");
        assert_eq!(sent(&a), ["auto-chip s:1 continue"]);
        assert!(a.chip.entry.is_some(), "the card stays");
        assert_eq!(
            a.card.reply_sent,
            Some(("s:1".into(), "continue", "off".into()))
        );
        reply_click(&mut a, "reply:continue");
        reply_click(&mut a, "reply:dont");
        assert_eq!(sent(&a).len(), 1, "no click again, no second send");
    }

    /// The queued prompt takes no click; the other answer sends its own.
    #[test]
    fn a_queued_reply_sends_nothing_and_dont_sends_dont() {
        let mut a = reply_app("reply-queued", "armed");
        reply_click(&mut a, "reply:continue");
        assert!(sent(&a).is_empty() && a.card.reply_sent.is_none());
        reply_click(&mut a, "reply:dont");
        assert_eq!(sent(&a), ["auto-chip s:1 dont"]);
    }

    /// A reply is no click on the card: the chat is not opened, and a
    /// press let go off it sends nothing.
    #[test]
    fn a_reply_press_let_go_elsewhere_sends_nothing() {
        let mut a = reply_app("reply-off", "off");
        a.hit(CARD, "reply:continue", "down");
        a.fake = Some((900, 900));
        a.hit(CARD, "reply:continue", "up");
        assert!(sent(&a).is_empty() && a.card.reply_sent.is_none());
        // a right-click is the row's menu, not a send
        a.fake = Some((150, 120));
        a.hit(CARD, "reply:continue", "right");
        assert!(sent(&a).is_empty() && a.card.reply_sent.is_none());
    }

    /// The pointer on a reply lights it; leaving it, or another's leave,
    /// is not a light for the other.
    #[test]
    fn the_pointer_on_a_reply_lights_it_until_it_leaves() {
        let mut a = reply_app("reply-lit", "armed");
        a.hit(CARD, "reply:dont", "enter");
        assert_eq!(a.card.reply_lit.as_deref(), Some("dont"));
        a.hit(CARD, "reply:continue", "leave");
        assert_eq!(a.card.reply_lit.as_deref(), Some("dont"));
        a.hit(CARD, "reply:dont", "leave");
        assert!(a.card.reply_lit.is_none());
        a.hit(CARD, "reply:dont", "enter");
        reply_click(&mut a, "reply:dont");
        assert!(a.card.reply_lit.is_none(), "sent: not lit any more");
    }

    /// Sending lasts while the row's auto state is the one it was clicked
    /// in: its change (the continue queued) draws the replies anew, and so
    /// does the chip going.
    #[test]
    fn the_sending_state_clears_on_a_state_change_and_with_the_chip() {
        let mut a = reply_app("reply-settle", "off");
        reply_click(&mut a, "reply:continue");
        a.reply_settle();
        assert!(a.card.reply_sent.is_some(), "the state is as it was");
        set_auto(&mut a, "armed");
        a.reply_settle();
        assert!(a.card.reply_sent.is_none(), "the state moved on");
        reply_click(&mut a, "reply:dont");
        assert!(a.card.reply_sent.is_some());
        a.hide_chip();
        assert!(a.card.reply_sent.is_none() && a.card.reply_lit.is_none());
    }

    /// The snapshot with an ask of `keys` and a reload, Panel view, the chip
    /// up for the line of `key` and the pointer on its card.
    fn strip_app(name: &str, key: &str) -> App {
        let mut a = swipe_app(name);
        set_ask(&mut a, &["k1", "k2"]);
        let row = if key == "ask" {
            model::ask_notice(&a.snap["header"]["ask"], T, &clock::local_wall)
        } else {
            model::reload_notice(&a.snap["header"]["reload"][0])
        };
        a.chip.st.key = key.into();
        a.chip.entry = Some(chip::Entry {
            key: key.into(),
            row,
            rect: Rect::new(412, 268, 90, 16),
            tile: None,
            quest: false,
        });
        a.pos[CARD] = (100, 100);
        a.sizes[CARD] = (200, 80);
        a.fake = Some((150, 120));
        a
    }

    fn set_ask(a: &mut App, keys: &[&str]) {
        Rc::make_mut(&mut a.snap)["header"] = serde_json::json!({
            "ask": { "count": keys.len(), "keys": keys, "titles": keys, "at": T },
            "reload": [{ "pid": 7, "id": "x9", "window": "web", "text": "why" }] });
    }

    /// The ask's and a reload's answers go at the first click on their
    /// card's reply, once, the card staying up as it sends; the drive's
    /// `click <id>` is the same send.
    #[test]
    fn the_strips_replies_send_at_the_first_click_and_keep_the_card() {
        for (key, id, want) in [
            ("ask", "ask-go", "ask-go k1,k2"),
            ("ask", "ask-leave", "ask-leave k1,k2"),
            ("reload:7", "reload-go", "reload-answer 7:x9 reload"),
            ("reload:7", "reload-later", "reload-answer 7:x9 later"),
        ] {
            let mut a = strip_app("strip-reply", key);
            let hit = format!("reply:{id}");
            reply_click(&mut a, &hit);
            reply_click(&mut a, &hit);
            a.reply_settle();
            assert_eq!(sent(&a), [want], "once");
            assert_eq!(a.chip.key(), key, "the card stays");
            assert_eq!(a.card.reply_sent.as_ref().map(|r| r.1), Some(id));
            let mut a = strip_app("strip-drive", key);
            a.drive_line(&format!("click {id}"));
            assert_eq!(sent(&a), [want], "the drive's");
        }
    }

    /// See it on a permission request's card asks for the Queue window at its
    /// job and answers nothing: each press the same, none left sending.
    #[test]
    fn a_permits_see_it_opens_the_queue_at_its_job() {
        let strip = |name| {
            let mut a = strip_app(name, "ask");
            let p = serde_json::json!({ "job": "j1", "rid": "r1", "seq": 12,
                "title": "Fix the login", "tool": "Bash", "until": T });
            let row = model::permit_notice(&p, &clock::local_wall);
            Rc::make_mut(&mut a.snap)["header"] = serde_json::json!({ "permit": [p] });
            let e = a.chip.entry.as_mut().unwrap();
            e.key = "permit:j1:r1".into();
            e.row = row;
            a.chip.st.key = e.key.clone();
            a
        };
        let want = "queue-show job:j1";
        let mut a = strip("permit-reply");
        a.chip_follow();
        assert_eq!(a.chip.key(), "permit:j1:r1", "the card stays with its line");
        reply_click(&mut a, "reply:permit-see");
        reply_click(&mut a, "reply:permit-see");
        assert_eq!(sent(&a), [want, want]);
        assert!(a.card.reply_sent.is_none());
        let mut a = strip("permit-drive");
        a.drive_line("click permit-see");
        assert_eq!(sent(&a), [want], "the drive's");
        // answered or over, its line's card goes
        Rc::make_mut(&mut a.snap)["header"] = serde_json::json!({});
        a.chip_follow();
        assert!(a.chip.key().is_empty());
    }

    /// The line's card goes with its line, and has its new chats when they
    /// change, the pointer on the card all along; a send for the old ones is
    /// over then.
    #[test]
    fn the_strips_card_follows_its_line() {
        let mut a = strip_app("strip-follow", "ask");
        reply_click(&mut a, "reply:ask-go");
        a.chip_follow();
        a.reply_settle();
        assert!(a.card.reply_sent.is_some(), "the ask is as it was");
        set_ask(&mut a, &["k1", "k2", "k3"]);
        a.chip_follow();
        a.reply_settle();
        assert!(a.card.reply_sent.is_none(), "another ask");
        reply_click(&mut a, "reply:ask-leave");
        assert_eq!(sent(&a), ["ask-go k1,k2", "ask-leave k1,k2,k3"]);
        Rc::make_mut(&mut a.snap)["header"] = serde_json::json!({});
        a.chip_follow();
        assert!(a.chip.key().is_empty() && a.card.reply_sent.is_none());
    }

    /// A rest on one says what it does, as the chip's word did.
    #[test]
    fn a_strips_reply_says_its_tip() {
        let mut a = strip_app("strip-tip", "ask");
        a.hit(CARD, "reply:ask-leave", "enter");
        let tip = a.tip_want.as_ref().map(|t| t.0.clone());
        assert_eq!(
            tip.as_deref(),
            Some(model::ask_leave_tip(&serde_json::json!({ "count": 2 })))
        );
        a.hit(CARD, "reply:ask-leave", "leave");
        assert!(a.tip_want.is_none());
        // and it goes with the line, and at the click, no leave coming
        a.hit(CARD, "reply:ask-leave", "enter");
        Rc::make_mut(&mut a.snap)["header"] = serde_json::json!({});
        a.chip_follow();
        assert!(a.tip_want.is_none(), "its line gone");
        let mut a = strip_app("strip-tip-click", "ask");
        a.hit(CARD, "reply:ask-leave", "enter");
        a.reply_send("ask-leave");
        assert!(a.tip_want.is_none(), "clicked");
    }

    /// A held task queue's answers ask its window, the reply sending until
    /// the row changes or the window is late.
    #[test]
    fn a_held_tasks_replies_ask_its_window() {
        for (id, act) in [("reply:task-go", "go"), ("reply:task-clear", "clear")] {
            let key = "t:7:held-5";
            let mut a = task_app("task-reply", key, "waiting");
            card_on(&mut a, key);
            reply_click(&mut a, id);
            reply_click(&mut a, id);
            assert_eq!(task_req(&a), req(act, 5));
            assert_eq!(task_req(&a), None, "once");
            assert!(sent(&a).is_empty() && a.card.reply_sent.is_some());
            a.task_late(Instant::now() + Duration::from_secs(6));
            a.reply_settle();
            assert!(a.card.reply_sent.is_none(), "late: to be asked again");
            reply_click(&mut a, id);
            set_task(&mut a, key, "running", "running");
            a.reply_settle();
            assert!(a.card.reply_sent.is_none(), "it went on");
        }
    }

    /// Moving straight from a row sent for to another row does not leave
    /// the other's replies dead.
    #[test]
    fn a_reply_for_another_row_is_not_blocked_by_the_last_send() {
        let mut a = reply_app("reply-other-row", "off");
        reply_click(&mut a, "reply:continue");
        let e = a.chip.entry.as_mut().unwrap();
        e.key = "c:other".into();
        e.row = serde_json::json!({ "key": "c:other", "kind": "cutoff", "status": "cutoff",
            "auto": { "state": "off" } });
        reply_click(&mut a, "reply:continue");
        assert_eq!(
            sent(&a),
            ["auto-chip s:1 continue", "auto-chip c:other continue"]
        );
    }

    /// The test drive's `click dont` and `click continue` send as the
    /// replies do.
    #[test]
    fn the_drive_seam_still_sends_dont_and_continue() {
        let mut a = reply_app("reply-drive", "armed");
        a.drive_line("click dont");
        assert_eq!(sent(&a), ["auto-chip s:1 dont"]);
        let mut a = reply_app("reply-drive-go", "stopped");
        a.drive_line("click continue");
        assert_eq!(sent(&a), ["auto-chip s:1 continue"]);
    }

    /// The debug snapshot's acts, which the live scripts wait on, still
    /// name a cut-off's answers: the replies that take a click follow the
    /// chip's parts (none here: the chip was not shown), and the queued
    /// prompt is not one.
    #[test]
    fn the_drawn_acts_name_the_replies_that_take_a_click() {
        let a = reply_app("reply-acts", "armed");
        assert_eq!(a.drawn()["acts"], serde_json::json!(["dont"]));
        let a = reply_app("reply-acts-go", "late");
        assert_eq!(a.drawn()["acts"], serde_json::json!(["continue"]));
    }

    /// Character view's card for a row waiting to go: its one clickable
    /// reply is hit over the card's own, and the keys stay under it.
    #[test]
    fn a_cards_replies_are_hit_over_it_and_above_its_keys() {
        let mut a = reply_app("reply-card", "armed");
        a.hud_shown = true;
        let c = card_at(&mut a, 10_000, Some(10_000));
        let hit = |id: &str| c.prims.iter().find(|p| p.kind == 3 && p.id.as_str() == id);
        let at = |id: &str| {
            c.prims
                .iter()
                .position(|p| p.kind == 3 && p.id.as_str() == id)
        };
        assert!(at("card") < at("reply:dont"), "over the card's hit");
        assert!(hit("reply:continue").is_none(), "the queued one has none");
        let (r, k) = (hit("reply:dont").unwrap(), hit("key:open").unwrap());
        assert!(k.y >= r.y + r.h, "the keys are under the replies");
    }

    /// The card is asked for once as the compact card shows (the prefetch),
    /// and again every CARD_AGAIN only while it is open; a pointer onto the
    /// card opens it, once, and the chip going (hide_chip) shuts it.
    /// Character view's: Panel view's card is open as it comes.
    #[test]
    fn the_card_is_asked_once_shut_and_again_only_while_open() {
        let old = std::time::Instant::now() - Duration::from_secs(5);
        let mut a = card_app("card-ask");
        a.hud_shown = true;
        // no card for the row yet: nothing to open
        a.card_open();
        assert!(!a.card.open);
        a.card_tick();
        assert_eq!(sent(&a), ["card s:1"], "asked as the compact card shows");
        a.card.asked = Some(old);
        a.card_tick();
        assert_eq!(sent(&a).len(), 1, "shut: not asked again");
        a.card_open();
        assert!(a.card.open);
        assert_eq!(sent(&a).len(), 2, "opened: asked again at once, it is late");
        a.card_tick();
        a.card_open();
        assert_eq!(sent(&a).len(), 2, "not twice in a row");
        a.card.asked = Some(old);
        a.card_tick();
        assert_eq!(sent(&a).len(), 3, "open: asked again every CARD_AGAIN");
        // the chip gone: shut, and the card for the same row, should the chip
        // come back at once, is the head again
        a.hide_chip();
        assert!(!a.card.open);
        assert_eq!(a.card.key, "s:1", "the card is kept for the same row");
    }

    /// Panel view skips the compact card: the details show at once.
    #[test]
    fn a_panel_views_card_opens_at_once() {
        let mut a = card_app("card-panel-open");
        a.card_tick();
        assert!(a.card.open, "open as it comes");
        assert_eq!(sent(&a), ["card s:1"]);
    }

    /// Panel view's open card waits for the host's details, but a gauge's
    /// card is drawn from its row alone and none ever come: it shows at
    /// once and stays, and a chat's still waits.
    #[test]
    fn a_panel_views_gauge_card_shows_with_no_details_to_wait_for() {
        let mut a = card_app("card-panel-gauge");
        a.card_tick();
        assert!(a.card_target().is_none(), "a chat's waits for its details");
        let mut e = a.chip.entry.clone().unwrap();
        e.key = "usage:claude".into();
        e.row = serde_json::json!({ "key": "usage:claude", "kind": "usage", "provider": "Claude",
            "usage": { "provider": "Claude", "status": "2m ago", "windows": [
                { "label": "5h", "percent": 40, "severity": "normal" }] } });
        a.chip.st.key = e.key.clone();
        a.chip.entry = Some(e);
        a.card_tick();
        assert!(a.card.open && a.card.model.is_none());
        assert!(a.card_target().is_some(), "the gauge's card shows");
    }

    /// In Character view a model that comes while the card is shut is held:
    /// the tracker's fade starts when the card opens, not unseen before.
    #[test]
    fn a_shut_cards_model_is_held_and_the_tracker_starts_when_it_opens() {
        let mut a = card_app("card-held-model");
        a.hud_shown = true;
        a.motion = true;
        a.card_tick();
        a.card.since = Some(std::time::SystemTime::now() - Duration::from_secs(60));
        let md = serde_json::json!({ "key": "s:1", "at": 0, "model": {
            "Todos": [{ "Text": "Reach the relay tower.", "State": "doing" }] } });
        std::fs::write(a.data.join("card.json"), md.to_string()).unwrap();
        a.card_tick();
        assert!(a.card.model.is_some(), "the model is in");
        assert!(a.card.quest.is_empty(), "held while shut");
        a.card_open();
        assert!(!a.card.quest.is_empty(), "started as it opened");
    }

    /// Character view's chat card as `card_target` draws it, `shown` ms after
    /// it came up and `body` ms after its body's model came (None: shut).
    fn card_at(a: &mut App, shown: i64, body: Option<i64>) -> crate::app::CardAt {
        let now = crate::ui::epoch_ms();
        a.card.key = "s:1".into();
        a.card.shown_at = Some(now - shown);
        a.card.open = body.is_some();
        a.card.body_at = body.map(|b| now - b);
        a.card.model = body.map(|_| serde_json::json!({ "Label": "NOW", "Tone": "busy" }));
        a.card_target().expect("a card")
    }

    /// The card plays the dialog's appear whatever Windows' animations say
    /// (the box does too: App::motion is the rest of the overlay's): the
    /// same with them off as on, at rest by the dialog's last step.
    #[test]
    fn the_cards_appear_plays_with_windows_animations_off_as_the_dialogs_does() {
        let sig = |c: &crate::app::CardAt| -> Vec<(i32, i32)> {
            c.prims
                .iter()
                .map(|p| ((p.x * 100.0) as i32, (p.opacity * 100.0) as i32))
                .collect()
        };
        let mut rest = Vec::new();
        for motion in [true, false] {
            let mut a = card_app(&format!("card-appear-{motion}"));
            a.hud_shown = true;
            a.motion = motion;
            let what = format!("animations {motion}");
            // just up: the titles mid-appear, a frame asked for
            let early = card_at(&mut a, 0, None);
            assert!(early.wake.is_some(), "{what}: a frame while it runs");
            // long up: at rest, nothing asked for
            let long = card_at(&mut a, 10_000, None);
            assert_eq!(long.wake, None, "{what}: no frame at rest");
            assert_ne!(sig(&early), sig(&long), "{what}: it plays");
            rest.push(sig(&long));
        }
        assert_eq!(rest[0], rest[1], "the rest is the same");
    }

    /// Frames are asked for only while the appear runs: the titles' steps,
    /// then the body's once the card is open and has its model, then none.
    #[test]
    fn the_card_asks_for_frames_only_while_its_appear_runs() {
        let mut a = card_app("card-wake");
        a.hud_shown = true;
        let step = crate::hud::step_at(1);
        let now = crate::ui::epoch_ms();
        // the titles' step: the next 30th, never a 16 ms tick
        let w = card_at(&mut a, 0, None).wake.expect("titles run");
        assert!((now..=now + step + 40).contains(&w), "{w} from {now}");
        // titles done, the card shut: nothing
        assert_eq!(card_at(&mut a, 1_000, None).wake, None);
        // opened a moment ago: the body runs
        let w = card_at(&mut a, 1_000, Some(0)).wake.expect("the body runs");
        assert!(w <= crate::ui::epoch_ms() + step + 40);
        // opened long ago: at rest
        assert_eq!(card_at(&mut a, 10_000, Some(5_000)).wake, None);
    }

    /// A card already up gains and loses the same-file warning with its
    /// chat's row, not the row it was hovered with.
    #[test]
    fn a_card_up_follows_its_rows_same_file() {
        let mut a = card_app("card-same-file");
        a.hud_shown = true;
        let key = a.chip.entry.as_ref().unwrap().key.clone();
        let warns = |a: &mut App| {
            card_at(a, 10_000, Some(5_000))
                .prims
                .iter()
                .any(|p| p.text == "total.rs is also edited by")
        };
        let set = |a: &mut App, v: serde_json::Value| {
            let snap = std::rc::Rc::make_mut(&mut a.snap);
            let rows = snap["rows"].as_array_mut().unwrap();
            let row = rows.iter_mut().find(|r| r["key"] == key.as_str()).unwrap();
            row["sameFile"] = v;
        };
        assert!(!warns(&mut a));
        set(
            &mut a,
            serde_json::json!({ "file": "total.rs", "key": "s:9", "title": "Other" }),
        );
        assert!(warns(&mut a), "it came");
        set(&mut a, serde_json::Value::Null);
        assert!(!warns(&mut a), "and went");
    }

    /// The ids a chip offers for `row` once it has come up.
    fn chip_acts(row: &serde_json::Value) -> Vec<&'static str> {
        let es = [chip::Entry {
            key: model::s(row, "key"),
            row: row.clone(),
            rect: Rect::new(0, 0, 10, 10),
            tile: None,
            quest: false,
        }];
        let mut c = chip::Chip::default();
        let mut ck = chip::Check {
            entries: &es,
            at: (5, 5),
            down: false,
            now: 0,
            on_panel: true,
            on_chip: false,
            part: "",
            on_card: false,
            blocked: false,
            collapsed: false,
            delay: 400.0,
        };
        c.update(&ck);
        ck.at = (6, 5);
        ck.now = 10;
        c.update(&ck);
        ck.now = 500;
        c.update(&ck);
        c.acts.iter().map(|a| a.id).collect()
    }
    // ---- Character view's quest rows -----------------------------------------

    /// Character view with the quest window drawn at (1200, 200): an idle chat
    /// s:1 in a folder, a busy one s:2 in another, the pointer the drive's.
    /// The stage's corner at (400, 300).
    fn quest_app(name: &str) -> App {
        let mut a = super::super::test_app(name);
        a.shown = true;
        a.hud_shown = true;
        a.st.disguise = None;
        a.st.collapsed = false;
        a.drive = Some(a.data.join("drive"));
        let mut one = row(ROWS[0], "idle", "vscode");
        one["cwd"] = serde_json::json!("C:/w/atlas");
        let mut two = row(ROWS[1], "busy", "vscode");
        two["cwd"] = serde_json::json!("C:/w/forge");
        a.snap = serde_json::json!({ "rows": [one, two] }).into();
        a.pos[PANEL] = (400, 300);
        a.built = Some(crate::panel::Built {
            prims: Vec::new(),
            width: hud::STAGE_W,
            height: hud::STAGE_H,
            items: Vec::new(),
            rows: 0,
            recent: 0,
            row_h: 0.0,
            recent_h: 0.0,
            line: 0.0,
            mascot: None,
            mascot_at: None,
        });
        quests_drawn(&mut a);
        a
    }

    /// The quest window drawn from the snapshot as it stands, at (1200, 200).
    fn quests_drawn(a: &mut App) {
        let list = if a.st.collapsed {
            crate::card::quest_folded
        } else {
            crate::card::quest_list
        };
        let q = list(
            &crate::card::QuestsIn {
                snap: &a.snap,
                now_ms: T,
                opacity: 1.0,
                scale: 1.0,
                cap_h: 800.0,
                signs: &Default::default(),
                still: true,
                new_at: a.quest_new_at.as_ref().map(|(k, sp)| (k.as_str(), *sp)),
                opening: None,
            },
            &crate::scene::Fixed,
        );
        a.pos[QUESTS] = (1200, 200);
        a.sizes[QUESTS] = (q.w as i32, q.h as i32);
        a.quest_spots = q.spots;
        a.quest_items = q.items;
        a.quest_titles = q.titles;
        a.visible[QUESTS] = true;
    }

    /// The chip's check gets only the rows under the pointer, in the
    /// order the whole list has them.
    #[test]
    fn the_chip_check_copies_only_the_rows_under_the_pointer() {
        let a = quest_app("entries-at");
        let all = a.entries();
        for e in &all {
            let at = (e.rect.x + 1, e.rect.y + 1);
            let want: Vec<_> = all
                .iter()
                .filter(|x| x.rect.holds(at.0, at.1))
                .cloned()
                .collect();
            assert_eq!(a.entries_at(at), want, "{}", e.key);
        }
        assert!(a.entries_at((-5000, -5000)).is_empty());
    }

    /// The quick look is near the lists only: within 64 px of a shown
    /// quest or gauge window in Character view, or of the card.
    #[test]
    fn the_hover_looks_quickly_only_near_the_lists() {
        let mut a = quest_app("near-lists");
        let q = a.win_rect(QUESTS);
        assert!(a.near_lists((q.x + 1, q.y + 1)));
        assert!(a.near_lists((q.x - 60, q.y)), "within 64 px");
        assert!(!a.near_lists((q.x - 70, q.y)), "past it");
        a.hud_shown = false;
        assert!(!a.near_lists((q.x + 1, q.y + 1)), "Panel view");
        a.hud_shown = true;
        a.visible[QUESTS] = false;
        assert!(!a.near_lists((q.x + 1, q.y + 1)), "hidden");
    }

    /// A quick tick with the pointer where it was does nothing; moved, it
    /// looks at the row under it as the whole poll does.
    #[test]
    fn a_quick_tick_with_the_pointer_still_does_nothing() {
        let mut a = quest_app("quick-tick");
        let e = a.entries().remove(0);
        let at = (e.rect.x + e.rect.w / 2, e.rect.y + e.rect.h / 2);
        a.fake = Some(at);
        a.polls_at = Some(Instant::now());
        a.hover_last = Some(at);
        a.hover();
        assert!(a.chip.st.under.is_empty(), "still: not looked at");
        a.hover_last = None;
        a.hover();
        assert_eq!(a.chip.st.under, e.key, "moved: the row under it");
        assert_eq!(a.hover_last, Some(at));
    }

    /// A quest row's card is open from the start: it is its box alone
    /// (card::In::bare), and shut it would draw nothing to come onto.
    #[test]
    fn a_quest_rows_card_opens_at_once() {
        let mut a = quest_app("quest-card-open");
        let e = a.entries().remove(0);
        assert!(a.in_quests(&e));
        a.chip.st.key = e.key.clone();
        a.chip.entry = Some(e);
        a.card_tick();
        assert!(a.card.open, "open as it comes");
        assert_eq!(sent(&a).len(), 1, "asked for its model");
    }

    /// A click on a quest row's card is its OPEN key's: the key blinks,
    /// the row does not; pressed on it and let go off it, nothing. The row
    /// itself has no chip to click: the quest window lets clicks through.
    #[test]
    fn a_click_on_a_quest_rows_card_blinks_its_open_key_not_the_row() {
        let stamp = |a: &App| a.quest_signs[ROWS[0]].1;
        let mut a = quest_app("quest-card-click");
        a.quest_signs = crate::card::signs_after(&Default::default(), &a.snap, T, false);
        let was = stamp(&a);
        let open = |a: &App| a.card.pressed.iter().any(|r| r.0 == "key:open");
        let e = a.entries().into_iter().find(|e| e.key == ROWS[0]).unwrap();
        a.chip.st.key = e.key.clone();
        a.chip.entry = Some(e);
        assert!(a.placed_chip.is_none(), "no chip over the row");
        a.pos[CARD] = (100, 100);
        a.sizes[CARD] = (200, 80);
        a.fake = Some((150, 120));
        a.hit(CARD, "card", "down");
        a.fake = Some((150, 300));
        a.hit(CARD, "card", "up");
        assert!(!open(&a), "let go off the card");
        a.fake = Some((150, 120));
        a.hit(CARD, "card", "up");
        assert!(!open(&a), "no press, no click");
        a.hit(CARD, "card", "down");
        a.hit(CARD, "card", "up");
        assert!(open(&a), "clicked: OPEN blinks");
        assert_eq!(stamp(&a), was, "the row does not");
    }

    /// The card's branch and context lines are the card's to a click, and
    /// say their words as a tooltip while the pointer is on them.
    #[test]
    fn the_cards_mark_lines_open_the_chat_and_tell_their_words() {
        use crate::card::{META_BRANCH, META_CTX};
        let mut a = card_app("card-mark-lines");
        // the entry's own row, as the list no longer has its key
        let e = a.chip.entry.as_mut().unwrap();
        e.key = "s:gone".into();
        e.row["branch"] = "branch main".into();
        e.row["ctx"] = serde_json::json!({ "used": 155_000, "ceiling": 250_000, "compacts": true });
        let tip = |a: &App| a.tip_want.as_ref().map(|(t, _)| t.clone());
        for (id, words) in [
            (META_BRANCH, "branch main"),
            (META_CTX, "38% left before compact (155k of 250k)"),
            // any other mark's words are in its id
            ("meta:say:resets 10:53", "resets 10:53"),
        ] {
            a.card_hit(id, "enter");
            assert_eq!(tip(&a).as_deref(), Some(words), "{id}");
            a.card_hit(id, "leave");
            assert_eq!(tip(&a), None, "{id}");
        }
        // the figures move under a resting pointer: the leave still hides
        // what the enter asked for, and so does the card going with no leave
        a.card_hit(META_CTX, "enter");
        a.chip.entry.as_mut().unwrap().row["ctx"]["used"] = serde_json::json!(160_000);
        a.card_hit(META_CTX, "leave");
        assert_eq!(tip(&a), None, "moved figures");
        a.card_hit(META_CTX, "enter");
        a.hide_chip();
        assert_eq!(tip(&a), None, "the card gone");

        let mut a = card_app("card-mark-lines-click");
        a.pos[CARD] = (100, 100);
        a.sizes[CARD] = (200, 80);
        a.fake = Some((150, 120));
        let open = |a: &App| a.card.pressed.iter().any(|r| r.0 == "key:open");
        a.hit(CARD, META_CTX, "down");
        assert!(!open(&a), "a press alone is no click");
        a.hit(CARD, META_CTX, "up");
        assert!(open(&a), "clicked: the card's OPEN");
    }

    /// The pointer at `at` for one hover look, as the quick tick has it.
    fn hover_at(a: &mut App, at: (i32, i32)) {
        a.fake = Some(at);
        a.polls_at = Some(Instant::now());
        a.hover_last = None;
        a.hover();
    }

    /// The pointer on the quest window's spot `(key, which)`.
    fn hover_spot(a: &mut App, key: &str, which: crate::card::Spot) {
        let at = spot_at(a, key, which);
        hover_at(a, at);
    }

    /// The middle of the quest window's spot `(key, which)`, screen pixels.
    fn spot_at(a: &App, key: &str, which: crate::card::Spot) -> (i32, i32) {
        let (_, _, r) = a
            .quest_spots
            .iter()
            .find(|(k, sp, _)| k == key && *sp == which)
            .unwrap_or_else(|| panic!("no {key} {which:?}"));
        let r = a.quest_rect(*r);
        (r.x + r.w / 2, r.y + r.h / 2)
    }

    /// The pointer on a project's title or on the thin zone under its last
    /// chat brings its "(new chat)" row, on the row itself keeps it, and
    /// off all three takes it back; the list is drawn anew each time. The
    /// row's rect is a spot, so a pointer moving down onto it from the title
    /// or the zone keeps it.
    #[test]
    fn the_pointer_on_a_title_or_a_foot_zone_brings_the_new_chat_row() {
        use crate::card::Spot;
        let mut a = quest_app("new-hover");
        let atlas = "c:/w/atlas";
        assert_eq!(a.quest_new_at, None);
        // a title
        hover_spot(&mut a, atlas, Spot::Top);
        assert_eq!(a.quest_new_at, Some((atlas.to_string(), Spot::Top)));
        quests_drawn(&mut a);
        let key = hud::new_key(atlas);
        assert!(
            a.quest_items.iter().any(|i| i.key == key),
            "the row is drawn"
        );
        // moved down onto the row: kept
        let on_row = a
            .quest_items
            .iter()
            .find(|i| i.key == key)
            .map(|i| a.quest_rect(i.rect))
            .unwrap();
        hover_at(&mut a, (on_row.x + on_row.w / 2, on_row.y + on_row.h / 2));
        assert_eq!(a.quest_new_at, Some((atlas.to_string(), Spot::Top)));
        // another project's foot zone: its row instead
        let forge = "c:/w/forge";
        hover_spot(&mut a, forge, Spot::Foot);
        assert_eq!(a.quest_new_at, Some((forge.to_string(), Spot::Foot)));
        quests_drawn(&mut a);
        assert!(a.quest_items.iter().any(|i| i.key == hud::new_key(forge)));
        assert!(
            a.quest_items.iter().all(|i| i.key != key),
            "one row at a time"
        );
        // off every spot: gone
        hover_at(&mut a, (-5000, -5000));
        assert_eq!(a.quest_new_at, None);
        quests_drawn(&mut a);
        assert!(a.quest_items.iter().all(|i| !i.key.starts_with("new:")));
        // the pointer gone from the screen takes it back too
        hover_spot(&mut a, atlas, Spot::Top);
        assert!(a.quest_new_at.is_some());
        a.quest_new_check(None);
        assert_eq!(a.quest_new_at, None);
        // not in Panel view, nor while the menu or a drag holds the pointer
        a.hud_shown = false;
        hover_spot(&mut a, atlas, Spot::Top);
        assert_eq!(a.quest_new_at, None);
        a.hud_shown = true;
        a.drag = Some(Drag::Move {
            mx: 0,
            my: 0,
            x: 0,
            y: 0,
        });
        let at = spot_at(&a, atlas, Spot::Top);
        a.quest_new_check(Some(at));
        assert_eq!(a.quest_new_at, None);
    }

    /// The pointer gone from the row onto the card it brought keeps the
    /// row, or the card's own click would be on a row that has gone; onto the
    /// card of any other row, it does not.
    #[test]
    fn the_new_chat_row_stays_while_the_pointer_is_on_its_card() {
        use crate::card::Spot;
        let mut a = quest_app("new-hover-card");
        let atlas = "c:/w/atlas";
        hover_spot(&mut a, atlas, Spot::Top);
        quests_drawn(&mut a);
        card_on(&mut a, &hud::new_key(atlas));
        a.visible[CARD] = true;
        a.quest_new_check(Some((150, 120)));
        assert_eq!(a.quest_new_at, Some((atlas.to_string(), Spot::Top)));
        // the chip is on another row: the card is not its card
        a.chip.st.key = ROWS[0].to_string();
        a.quest_new_check(Some((150, 120)));
        assert_eq!(a.quest_new_at, None);
    }

    /// The same by the real route, nothing set by hand: the chip, resting on
    /// the row, takes its key itself (the row is an entry the chip shows a
    /// card for, though it has no words), and the pointer gone down onto the
    /// card the row brought keeps the row, where the pointer on any other
    /// place off its spots takes it back.
    #[test]
    fn the_row_the_chip_rests_on_stays_when_the_pointer_goes_onto_its_card() {
        use crate::card::Spot;
        let mut a = quest_app("new-hover-real");
        let atlas = "c:/w/atlas";
        hover_spot(&mut a, atlas, Spot::Top);
        quests_drawn(&mut a);
        let key = hud::new_key(atlas);
        let r = a
            .quest_items
            .iter()
            .find(|i| i.key == key)
            .map(|i| a.quest_rect(i.rect))
            .unwrap();
        let on_row = (r.x + r.w / 2, r.y + r.h / 2);
        // the pointer rests on the row: the chip's own check takes its key
        let es = a.entries_at(on_row);
        let mut ck = chip::Check {
            entries: &es,
            at: on_row,
            down: false,
            now: 0,
            on_panel: true,
            on_chip: false,
            part: "",
            on_card: false,
            blocked: false,
            collapsed: false,
            delay: 400.0,
        };
        a.chip.update(&ck);
        ck.at = (on_row.0 + 1, on_row.1);
        ck.now = 10;
        a.chip.update(&ck);
        ck.now = 500;
        a.chip.update(&ck);
        assert_eq!(a.chip.key(), key, "the chip is on the row");
        // the pointer goes onto the card: kept
        a.pos[CARD] = (100, 100);
        a.sizes[CARD] = (200, 80);
        a.visible[CARD] = true;
        a.quest_new_check(Some((150, 120)));
        assert_eq!(a.quest_new_at, Some((atlas.to_string(), Spot::Top)));
        // and off the card and every spot: gone
        a.quest_new_check(Some((-5000, -5000)));
        assert_eq!(a.quest_new_at, None);
    }

    /// A "(new chat)" row's card is the NEW CHAT key and no other: no
    /// Read, Archive or Delete, and no host card asked for it; the key's
    /// click opens a new chat in the row's folder, the card's the same, and
    /// the other keys' clicks do nothing at all.
    #[test]
    fn the_new_chat_rows_card_is_its_one_key_and_asks_no_host_card() {
        use crate::card::Spot;
        stand_still();
        let mut a = quest_app("new-card");
        // the folder is not there, so the open ends at once (code 50)
        let cwd = r"C:\no\such\folder-new-card";
        a.snap = serde_json::json!({ "rows": [{ "key": ROWS[0], "kind": "session",
            "provider": "claude", "status": "idle", "cwd": cwd, "project": "Gone" }] })
        .into();
        quests_drawn(&mut a);
        let folder = hud::folder_key(cwd);
        hover_spot(&mut a, &folder, Spot::Top);
        quests_drawn(&mut a);
        let key = hud::new_key(&folder);
        let e = a
            .entries()
            .into_iter()
            .find(|e| e.key == key)
            .expect("its entry");
        assert!(e.quest && e.tile.is_none(), "a quest row with no tile");
        assert_eq!(model::s(&e.row, "cwd"), cwd);
        assert_eq!(
            a.card_keys(&e.row),
            vec![("key:open", "F", "NEW CHAT", true)]
        );
        // no chip words and no model asked of the host
        assert!(chip_acts(&e.row).is_empty());
        assert!(!model::row_openable(&e.row) && model::chip_actions(&e.row).is_empty());
        a.chip.st.key = e.key.clone();
        a.chip.entry = Some(e);
        a.card_tick();
        assert!(sent(&a).is_empty(), "no `card` ask: {:?}", sent(&a));
        assert!(a.card.key.is_empty());
        // its card is the key alone, drawn
        let c = a.card_target().expect("the card");
        assert!(c.size.0 > 0 && c.size.1 > 0);
        // the other keys are not its keys: nothing happens
        card_on(&mut a, &key);
        for id in ["key:read", "key:archive", "key:delete"] {
            click_key(&mut a, id);
        }
        assert!(a.card.pressed.is_empty() && a.card.refused.is_empty());
        assert!(sent(&a).is_empty(), "{:?}", sent(&a));
        // the key opens the new chat in the row's folder: the wheel is the row's
        assert_eq!((a.wheel(), a.quest_wheel()), (None, None));
        click_key(&mut a, "key:open");
        assert!(a.card.pressed.iter().any(|r| r.0 == "key:open"));
        assert_eq!(a.wheel(), Some(key.as_str()));
        // Character view turns it on the row, the frame loop kept for it
        assert_eq!(a.quest_wheel(), Some(key.as_str()));
    }

    /// A quest's card in the chip's place, its window at (100, 100), the
    /// pointer on it.
    fn card_on(a: &mut App, key: &str) {
        let e = a.entries().into_iter().find(|e| e.key == key).unwrap();
        a.chip.st.key = e.key.clone();
        a.chip.entry = Some(e);
        a.pos[CARD] = (100, 100);
        a.sizes[CARD] = (200, 80);
        a.fake = Some((150, 120));
    }

    fn click_key(a: &mut App, id: &str) {
        a.hit(CARD, id, "down");
        a.hit(CARD, id, "up");
    }

    /// A key under the card pressed and held its HOLD_MS.
    fn hold_key(a: &mut App, id: &str) {
        a.hit(CARD, id, "down");
        let h = a.card.hold.as_mut().expect("its hold begun");
        h.at -= HOLD_MS;
        a.hold_tick();
        a.hit(CARD, id, "up");
    }

    /// A READ or UNREAD re-sorts the quests under the card: the chip's
    /// quest is still a quest, its card bare, standing off where the row is
    /// now; the same chat's stage tag is none.
    #[test]
    fn a_quest_moved_under_its_card_is_still_its_quest() {
        let mut a = quest_app("quest-moved");
        let e = a.entries().into_iter().find(|e| e.key == ROWS[0]).unwrap();
        assert!(a.in_quests(&e));
        // the list re-sorted: the two rows swap places
        let (r0, r1) = (a.quest_items[0].rect, a.quest_items[1].rect);
        (a.quest_items[0].rect, a.quest_items[1].rect) = (r1, r0);
        let at = a
            .quest_items
            .iter()
            .find(|it| it.key == ROWS[0])
            .map(|it| a.quest_rect(it.rect));
        assert!(a.in_quests(&e), "still a quest");
        assert_eq!(a.quest_now(&e), at);
        assert_ne!(at, Some(e.rect), "where the row is now");
        let tag = chip::Entry {
            quest: false,
            ..e.clone()
        };
        assert!(!a.in_quests(&tag), "a stage tag is no quest");
    }

    /// The wheel over the card scrolls its talk back, up to the most the
    /// card last drew, and down to the newest; a card whose talk fits, or
    /// none up, takes none; the chip gone, the same chat's card comes back
    /// where it was (another chat's opens on the newest: card_keep's).
    #[test]
    fn the_wheel_scrolls_the_cards_talk_within_its_ends() {
        let mut a = quest_app("card-wheel");
        card_on(&mut a, ROWS[0]);
        a.card.talk_max = 100.0;
        a.card_wheel(60.0);
        assert_eq!(a.card.scroll, 0.0, "no card up");
        a.card_up = true;
        a.card_wheel(60.0);
        assert_eq!(a.card.scroll, 60.0);
        a.card_wheel(60.0);
        assert_eq!(a.card.scroll, 100.0, "no further back than the oldest");
        a.card_wheel(-500.0);
        assert_eq!(a.card.scroll, 0.0, "no further on than the newest");
        a.card.talk_max = 0.0;
        a.card_wheel(60.0);
        assert_eq!(a.card.scroll, 0.0, "a talk that fits");
        a.card.talk_max = 100.0;
        a.card_wheel(30.0);
        a.hide_chip();
        assert_eq!(a.card.scroll, 30.0, "kept for the same chat's card");
    }

    /// A card up for the first chat, as the host answered it, whose talk
    /// the model says is `asked` pages deep and `start` at the chat's start.
    fn older_app(name: &str) -> App {
        let mut a = card_app(name);
        a.shown = true;
        a.card_up = true;
        a.card_tick();
        assert_eq!(sent(&a), ["card s:1"]);
        a.card.open = true;
        a
    }

    fn older_model(asked: usize, start: bool) -> serde_json::Value {
        serde_json::json!({ "Turns": [], "Older": { "Asked": asked, "Start": start } })
    }

    /// The wheel turned up with the talk at its top (or fitting) asks for
    /// one more page of earlier talk (`card <key> <more>`), one at a time,
    /// and not within OLDER_GAP of a turn that moved the talk; at the
    /// chat's start it asks nothing and says so; a model with no `Older`
    /// takes no ask; the chip gone keeps the pages asked for, as the same
    /// chat's card coming back has them, and starts the rest over.
    #[test]
    fn the_wheel_past_the_top_asks_for_older_talk_one_page_at_a_time() {
        let mut a = older_app("card-older");
        // no model, or one with no Older (a Codex job's): nothing to ask
        a.card_wheel(60.0);
        a.card.model = Some(serde_json::json!({ "Turns": [] }));
        a.card_wheel(60.0);
        assert_eq!(sent(&a).len(), 1, "no Older: no ask");
        a.card_took(older_model(0, false));
        assert_eq!(a.card.more, 0);
        // a shut card shows no talk: the wheel over it asks for none
        a.card.open = false;
        a.card_wheel(60.0);
        assert_eq!(sent(&a).len(), 1, "shut card: no ask");
        assert_eq!(a.card.more, 0);
        a.card.open = true;
        // a turn that moved the talk a moment ago: this one is its flick
        a.card.last_moved = Some(Instant::now());
        a.card_wheel(60.0);
        assert_eq!(sent(&a).len(), 1, "within OLDER_GAP of a moving event");
        a.card.last_moved = Instant::now().checked_sub(Duration::from_millis(200));
        a.card_wheel(60.0);
        assert_eq!(sent(&a), ["card s:1", "card s:1 1"]);
        assert_eq!(a.card.more, 1);
        assert!(a.card.more_at.is_some());
        assert!(
            a.card.scroll >= a.card.talk_max,
            "kept at the top, for the line"
        );
        assert_eq!(
            a.card_older_line(a.card.model.as_ref()),
            crate::card::Older::Loading
        );
        // down is the talk's own, and one ask is out at a time
        a.card_wheel(60.0);
        a.card_wheel(60.0);
        assert_eq!(sent(&a).len(), 2, "loading: none");
        // the 2 s re-ask carries the depth
        a.card.open = true;
        a.card.asked = Instant::now().checked_sub(Duration::from_secs(3));
        a.card_tick();
        assert_eq!(sent(&a).last().map(String::as_str), Some("card s:1 1"));
        // an answer of an older ask is not this one's
        a.card_took(older_model(0, false));
        assert!(a.card.more_at.is_some(), "still loading");
        a.card_took(older_model(1, false));
        assert!(a.card.more_at.is_none());
        assert_eq!(
            a.card_older_line(a.card.model.as_ref()),
            crate::card::Older::More
        );
        let n = sent(&a).len();
        a.card_wheel(60.0);
        assert_eq!(sent(&a).len(), n + 1);
        assert_eq!(sent(&a).last().map(String::as_str), Some("card s:1 2"));
        assert_eq!(a.card.more, 2);
        a.card.asked = Instant::now().checked_sub(Duration::from_secs(3));
        a.card_tick();
        assert_eq!(sent(&a).last().map(String::as_str), Some("card s:1 2"));
        // the start: the wheel says so and sends nothing more
        a.card_took(older_model(2, true));
        let n = sent(&a).len();
        assert_eq!(
            a.card_older_line(a.card.model.as_ref()),
            crate::card::Older::More
        );
        a.card_wheel(60.0);
        assert!(a.card.past_top);
        assert_eq!(
            a.card_older_line(a.card.model.as_ref()),
            crate::card::Older::Start
        );
        a.card_wheel(60.0);
        assert_eq!(sent(&a).len(), n, "nothing before the first message");
        assert_eq!(a.card.more, 2);
        // the chip gone: the pages stay, the rest starts over
        a.hide_chip();
        assert_eq!(a.card.more, 2);
        assert!(a.card.more_at.is_none() && !a.card.past_top && !a.card.older_failed);
        assert!(a.card.last_moved.is_none());
    }

    /// An ask with no answer in OLDER_WAIT has failed: the depth is the
    /// model's again, the line says so, and the next wheel at the top
    /// clears it and asks again.
    #[test]
    fn an_older_ask_left_unanswered_fails_and_the_next_wheel_asks_again() {
        let mut a = older_app("card-older-fail");
        a.card_took(older_model(0, false));
        a.card_wheel(60.0);
        assert_eq!(sent(&a).last().map(String::as_str), Some("card s:1 1"));
        a.card.more_at = Instant::now().checked_sub(Duration::from_secs(10));
        a.card_tick();
        assert!(!a.card.older_failed, "not yet: OLDER_WAIT is longer");
        a.card.more_at =
            Instant::now().checked_sub(crate::app::OLDER_WAIT + Duration::from_secs(1));
        a.card_tick();
        assert!(a.card.older_failed);
        assert_eq!(a.card.more, 0, "back to what the model has");
        assert!(a.card.more_at.is_none());
        assert_eq!(
            a.card_older_line(a.card.model.as_ref()),
            crate::card::Older::Failed
        );
        // the 2 s re-ask goes on with the depth the model has
        a.card.open = true;
        a.card.asked = Instant::now().checked_sub(Duration::from_secs(3));
        a.card_tick();
        assert_eq!(sent(&a).last().map(String::as_str), Some("card s:1"));
        // the wheel at the top: cleared, asked again
        a.card_wheel(60.0);
        assert!(!a.card.older_failed);
        assert_eq!(a.card.more, 1);
        assert_eq!(sent(&a).last().map(String::as_str), Some("card s:1 1"));
        assert_eq!(
            a.card_older_line(a.card.model.as_ref()),
            crate::card::Older::Loading
        );
    }

    /// A page the host could not read (`Older.Failed`) fails the ask at
    /// once and drops the depth to 0, so the 2 s re-ask does not repeat the
    /// deep page; an answer of an older ask (`Asked` 0, no `Failed`) is not
    /// that, and the wheel after it asks from the top again.
    #[test]
    fn a_page_the_host_could_not_read_drops_the_depth_to_zero() {
        let mut a = older_app("card-older-unread");
        a.card_took(older_model(0, false));
        a.card_wheel(60.0);
        a.card.last_moved = None;
        a.card.more_at = None;
        a.card_wheel(60.0);
        assert_eq!(a.card.more, 2);
        let unread = serde_json::json!(
            { "Turns": [], "Older": { "Asked": 0, "Start": false, "Failed": true } }
        );
        a.card_took(unread.clone());
        assert!(a.card.older_failed);
        assert_eq!(a.card.more, 0, "not asked again at the same depth");
        assert!(a.card.more_at.is_none());
        assert_eq!(
            a.card_older_line(a.card.model.as_ref()),
            crate::card::Older::Failed
        );
        a.card.open = true;
        a.card.asked = Instant::now().checked_sub(Duration::from_secs(3));
        a.card_tick();
        assert_eq!(sent(&a).last().map(String::as_str), Some("card s:1"));
        // a card that came up at a kept depth with no ask out drops it too
        a.card.more = 3;
        a.card.older_failed = false;
        a.card_took(unread);
        assert!(a.card.older_failed && a.card.more == 0);
        // a flag with no depth to drop changes nothing
        a.card.older_failed = false;
        a.card_took(serde_json::json!(
            { "Turns": [], "Older": { "Asked": 0, "Start": false, "Failed": true } }
        ));
        assert!(!a.card.older_failed);
        // the wheel at the top clears it and asks again
        a.card_wheel(60.0);
        assert_eq!(a.card.more, 1);
        assert_eq!(sent(&a).last().map(String::as_str), Some("card s:1 1"));
    }

    /// The button over the talk's foot, pressed and let go on the card, goes
    /// back to the newest and drops a scroll waiting to be put back; it does
    /// not open the chat. Let go off the card, it does nothing.
    #[test]
    fn the_button_to_the_newest_scrolls_to_it_and_does_not_open_the_chat() {
        let mut a = quest_app("card-newest");
        card_on(&mut a, ROWS[0]);
        a.card.talk_max = 100.0;
        a.card.scroll = 60.0;
        a.card.recall = Some(50.0);
        a.hit(CARD, "talk:newest", "down");
        a.fake = Some((150, 300));
        a.hit(CARD, "talk:newest", "up");
        assert_eq!(a.card.scroll, 60.0, "let go off the card");
        a.fake = Some((150, 120));
        click_key(&mut a, "talk:newest");
        assert_eq!(a.card.scroll, 0.0);
        assert_eq!(a.card.recall, None);
        assert!(a.card.last_moved.is_some());
        assert!(
            a.card.pressed.is_empty() && a.card.refused.is_empty(),
            "the chat is not opened"
        );
        assert!(sent(&a).is_empty());
    }

    /// A chat with a talk of ten turns and `asked` pages of earlier ones.
    fn long_model(asked: usize) -> serde_json::Value {
        let turns: Vec<_> = (1..=10)
            .map(|i| {
                serde_json::json!({ "Who": if i % 2 == 1 { "YOU" } else { "CLAUDE" },
                    "At": format!("13:{i:02}"),
                    "Text": format!("Turn {i}: the card should hold more of the talk than the newest prompt and its reply.") })
            })
            .collect();
        serde_json::json!({ "Turns": turns, "Older": { "Asked": asked, "Start": false } })
    }

    /// The chip on chat `key`, its card ticked.
    fn to_chat(a: &mut App, key: &str) {
        let e = a.entries().into_iter().find(|e| e.key == key).unwrap();
        a.chip.st.key = e.key.clone();
        a.chip.entry = Some(e);
        a.card_tick();
    }

    /// The same chat's card coming back after the chip went keeps its
    /// scroll, pages and open runs.
    #[test]
    fn the_same_chats_card_back_after_the_chip_went_keeps_its_place() {
        let mut a = older_app("card-keep-same");
        a.card.scroll = 40.0;
        a.card.more = 1;
        a.card.folds.push("toolu_a1".into());
        a.hide_chip();
        assert_eq!(a.card.scroll, 40.0);
        assert_eq!(a.card.more, 1);
        assert_eq!(a.card.folds, ["toolu_a1"]);
        to_chat(&mut a, "s:1");
        assert_eq!(a.card.scroll, 40.0);
        assert_eq!(a.card.recall, None, "the same card: nothing to put back");
    }

    /// What runs in the background comes up folded on every card: hidden and
    /// back, or back from another chat's, the runs of calls kept as they were.
    #[test]
    fn a_card_comes_up_with_its_daemons_folded() {
        let mut a = older_app("card-daemons-folded");
        let open = [crate::card::daemons::KEY.to_string(), "toolu_a1".into()];
        a.card.folds = open.to_vec();
        a.hide_chip();
        assert_eq!(a.card.folds, ["toolu_a1"]);
        to_chat(&mut a, "s:1");
        a.card.folds = open.to_vec();
        to_chat(&mut a, "s:2");
        to_chat(&mut a, "s:1");
        assert_eq!(a.card.folds, ["toolu_a1"]);
    }

    /// Another chat's card opens on the newest; back to the first chat, its
    /// pages and runs are at once and its scroll when a model has the pages
    /// - not when an older model, or one with no talk, is drawn first.
    #[test]
    fn a_chats_place_is_kept_across_other_chats_and_put_back_with_its_pages() {
        let mut a = older_app("card-keep-chats");
        a.card.scroll = 40.0;
        a.card.more = 1;
        a.card.folds.push("toolu_a1".into());
        to_chat(&mut a, "s:2");
        assert_eq!(a.card.key, "s:2");
        assert_eq!((a.card.scroll, a.card.more), (0.0, 0));
        assert!(a.card.folds.is_empty() && a.card.recall.is_none());
        to_chat(&mut a, "s:1");
        assert_eq!(a.card.more, 1, "the pages are asked for at once");
        assert_eq!(a.card.folds, ["toolu_a1"]);
        assert_eq!(sent(&a).last().map(String::as_str), Some("card s:1 1"));
        assert_eq!(a.card.scroll, 0.0);
        assert_eq!(a.card.recall, Some(40.0), "waits for a model");
        // no model yet, a shut card, or a model without the pages (an older
        // card.json): not yet; the talk_max of 0 such a card draws does not
        // take it (App::layout clamps the scroll, not the recall)
        a.card_recall();
        assert_eq!(a.card.recall, Some(40.0), "no model");
        a.card.model = Some(older_model(0, false));
        a.card.talk_max = 0.0;
        a.card_recall();
        assert_eq!(
            (a.card.recall, a.card.scroll),
            (Some(40.0), 0.0),
            "older model"
        );
        a.card.model = Some(long_model(1));
        a.card.open = false;
        a.card_recall();
        assert_eq!(a.card.recall, Some(40.0), "shut card");
        // with the pages, open: put back
        a.card.open = true;
        a.card_recall();
        assert_eq!(a.card.scroll, 40.0);
        // spent once the talk drawn holds it (App::card_clamp)
        a.card_clamp(100.0);
        assert_eq!((a.card.recall, a.card.scroll), (None, 40.0));
    }

    /// A kept place waiting for its model is dropped by the reader moving
    /// the talk (the wheel, or the ask for earlier messages), so the model
    /// arriving later does not jump the view back.
    #[test]
    fn a_waiting_place_is_dropped_when_the_reader_moves() {
        let mut a = older_app("card-recall-moved");
        a.card.talk_max = 100.0;
        a.card.recall = Some(50.0);
        a.card_wheel(20.0);
        assert!(a.card.scroll > 0.0);
        assert_eq!(a.card.recall, None, "the wheel");
        a.card.recall = Some(50.0);
        a.card.model = Some(older_model(0, false));
        a.card.scroll = a.card.talk_max;
        a.card_older();
        assert_eq!(a.card.recall, None, "the ask for earlier messages");
    }

    /// A model whose talk is shorter than the place kept clamps it and does
    /// not spend it: the fuller model after it still has it to put back.
    #[test]
    fn a_place_clamped_by_a_short_talk_waits_for_a_longer_one() {
        let mut a = older_app("card-recall-short");
        a.card.model = Some(long_model(0));
        a.card.recall = Some(120.0);
        a.card_recall();
        a.card_clamp(30.0);
        assert_eq!(a.card.scroll, 30.0);
        assert_eq!(a.card.recall, Some(120.0), "clamped: not spent");
        // the fuller talk after it: put back, and spent
        a.card_recall();
        a.card_clamp(300.0);
        assert_eq!((a.card.recall, a.card.scroll), (None, 120.0));
    }

    /// A card at the newest, with no pages or runs, leaves no entry.
    #[test]
    fn a_card_at_the_newest_keeps_nothing() {
        let mut a = older_app("card-keep-none");
        a.card.scroll = 40.0;
        a.card_keep();
        assert!(a.card_kept.contains_key("s:1"));
        a.card.scroll = 0.0;
        a.card_keep();
        assert!(a.card_kept.is_empty());
        a.card.more = 1;
        a.card_keep();
        assert_eq!(a.card_kept["s:1"].more, 1);
    }

    /// A click on a run of calls' chip opens the run out, another folds it;
    /// pressed on it and let go off it, nothing. It is not the card's click:
    /// the chat stays shut, no key blinks. The chip gone, the same chat's
    /// card has its runs as they were.
    #[test]
    fn a_click_on_a_fold_chip_toggles_its_run_and_does_not_open_the_chat() {
        let mut a = quest_app("card-fold");
        card_on(&mut a, ROWS[0]);
        let blinked = |a: &App| !a.card.pressed.is_empty() || !a.card.refused.is_empty();
        a.hit(CARD, "fold:toolu_a1", "down");
        a.fake = Some((150, 300));
        a.hit(CARD, "fold:toolu_a1", "up");
        assert!(a.card.folds.is_empty(), "let go off the card");
        a.fake = Some((150, 120));
        click_key(&mut a, "fold:toolu_a1");
        assert_eq!(a.card.folds, ["toolu_a1"], "opened out");
        click_key(&mut a, "fold:toolu_b1");
        assert_eq!(a.card.folds, ["toolu_a1", "toolu_b1"], "each run its own");
        click_key(&mut a, "fold:toolu_a1");
        assert_eq!(a.card.folds, ["toolu_b1"], "folded again");
        assert!(!blinked(&a), "the chat is not opened");
        // the drive's `key fold:<run>` is the same click, reported in drawn
        a.drive_line("key fold:toolu_c1");
        assert_eq!(a.card.folds, ["toolu_b1", "toolu_c1"], "driven open");
        assert_eq!(
            a.drawn()["open_runs"],
            serde_json::json!(["toolu_b1", "toolu_c1"])
        );
        a.drive_line("key fold:toolu_c1");
        assert_eq!(a.card.folds, ["toolu_b1"], "driven shut");
        assert!(
            !blinked(&a),
            "the driven chip does not open the chat either"
        );
        a.hide_chip();
        assert_eq!(a.card.folds, ["toolu_b1"]);
    }

    /// The card's keys are the row menu's but Snooze, and the bin's Delete:
    /// a Delete sends the row's own `delete` and leaves the quest's banner,
    /// a Read its `read` or `unread`.
    #[test]
    fn the_cards_keys_do_the_row_menus_and_the_bins() {
        stand_still();
        let mut a = quest_app("card-keys");
        let row = a.row_of(ROWS[0]).cloned().unwrap();
        let ids: Vec<_> = a.card_keys(&row).iter().map(|k| k.0).collect();
        assert_eq!(ids, ["key:open", "key:read", "key:archive", "key:delete"]);
        card_on(&mut a, ROWS[0]);
        click_key(&mut a, "key:read");
        let unread = model::t(&row, "unread");
        let want = format!("{} {}", if unread { "read" } else { "unread" }, ROWS[0]);
        let read_ok = a.card_keys(&row)[1].3;
        assert_eq!(sent(&a), if read_ok { vec![want] } else { vec![] });
        hold_key(&mut a, "key:delete");
        assert!(sent(&a).contains(&format!("delete {}", ROWS[0])));
        assert!(
            a.banner
                .as_ref()
                .is_some_and(|b| b.0 == crate::banner::Kind::Done),
            "a quest deleted: its banner"
        );
        card_goes_after_blink(&mut a, "key:delete");
    }

    /// The card's Archive sends the row's `archive` and leaves the quest's
    /// QUEST FAILED banner in the done banner's place.
    #[test]
    fn a_quest_archived_by_its_key_brings_quest_failed() {
        stand_still();
        let mut a = quest_app("card-archive");
        let row = a.row_of(ROWS[0]).cloned().unwrap();
        assert!(a.card_keys(&row)[2].3, "the row takes Archive");
        card_on(&mut a, ROWS[0]);
        hold_key(&mut a, "key:archive");
        assert!(sent(&a).contains(&format!("archive {}", ROWS[0])));
        assert!(
            a.banner
                .as_ref()
                .is_some_and(|b| b.0 == crate::banner::Kind::Failed),
            "a quest archived: QUEST FAILED"
        );
        card_goes_after_blink(&mut a, "key:archive");
    }

    /// The test's clock stops where it is (ui::freeze_clock): a key's
    /// blink is 300 ms of the wall clock, which a busy PC runs past between
    /// a click's stamp and the next frame. Call it before the click.
    fn stand_still() {
        ui::freeze_clock(Some(ui::epoch_ms()));
    }

    /// A row sent away by its key: sent at once, the card up for the
    /// key's blink and taking no more clicks, gone once it is over (the
    /// stopped clock, stand_still's, run on past the blink). The test
    /// called stand_still first.
    fn card_goes_after_blink(a: &mut App, id: &str) {
        assert!(
            !a.chip.key().is_empty() && a.card.going,
            "{id}: up for the blink"
        );
        assert!(a.card.pressed.iter().any(|r| r.0 == id), "{id}: blinks");
        let was = sent(a).len();
        click_key(a, "key:read");
        assert_eq!(sent(a).len(), was, "no more clicks");
        a.layout(a.pos[PANEL]);
        assert!(!a.chip.key().is_empty(), "{id}: still blinking");
        ui::freeze_clock(Some(ui::epoch_ms() + 1000));
        a.layout(a.pos[PANEL]);
        assert!(a.chip.key().is_empty() && !a.card.going, "{id}: gone after");
    }

    /// ARCHIVE and DELETE are held, not clicked: a press starts the hold,
    /// its spinner filling; let go before HOLD_MS, nothing is sent and the
    /// spinner goes. Held to the end, the deed is done at once, the button
    /// still down.
    #[test]
    fn archive_and_delete_are_done_by_a_hold() {
        stand_still();
        let mut a = quest_app("card-hold-keys");
        card_on(&mut a, ROWS[0]);
        for id in ["key:archive", "key:delete"] {
            a.hit(CARD, id, "down");
            // the hold starts an hour from now, whatever the wall clock
            // does on a busy PC: hold_tick can't find it done early
            a.card.hold.as_mut().expect("held").at = ui::epoch_ms() + 3_600_000;
            let at = a.card.hold.expect("held").at;
            assert_eq!(a.hold_part(id, at), 0.0);
            assert_eq!(a.hold_part(id, at + HOLD_MS / 2), 0.5, "{id}: half way");
            assert_eq!(a.hold_part(id, at + 2 * HOLD_MS), 1.0);
            assert_eq!(a.hold_part("key:open", at + HOLD_MS / 2), 0.0, "no other");
            a.hold_tick();
            assert!(a.card.hold.is_some(), "{id}: not yet");
            a.hit(CARD, id, "up");
            assert!(
                a.card.hold.is_none() && sent(&a).is_empty(),
                "{id}: let go early"
            );
            a.hit(CARD, id, "down");
            a.hit(CARD, id, "cancel");
            assert!(
                a.card.hold.is_none() && sent(&a).is_empty(),
                "{id}: cancelled"
            );
        }
        a.hit(CARD, "key:delete", "down");
        a.card.hold.as_mut().unwrap().at -= HOLD_MS;
        a.hold_tick();
        assert!(
            sent(&a).contains(&format!("delete {}", ROWS[0])),
            "done held"
        );
        assert!(a.card.hold.is_none());
        card_goes_after_blink(&mut a, "key:delete");
    }

    /// The keyboard's F, R, Z and X are the keys with those letters: R
    /// reads; Z and X start a hold of the key's own, which a key
    /// not down is let go of at the next frame.
    #[test]
    fn the_card_keys_letters_are_the_keyboards() {
        let mut a = quest_app("card-shortcut");
        let row = a.row_of(ROWS[0]).cloned().unwrap();
        let letters: Vec<_> = a.card_keys(&row).iter().map(|k| k.1).collect();
        assert_eq!(letters, ["F", "R", "Z", "X"]);
        card_on(&mut a, ROWS[0]);
        let read_ok = a.card_keys(&row)[1].3;
        a.card_shortcut(5);
        assert_eq!(sent(&a).len(), usize::from(read_ok), "R: read or unread");
        for (hotkey, id) in [(6, "key:archive"), (7, "key:delete")] {
            a.card_shortcut(hotkey);
            let h = a.card.hold.expect("held by its key");
            assert_eq!(h.id, id);
            assert_eq!(
                h.vk.map(u32::from),
                trayicon::CARD_KEYS
                    .iter()
                    .find(|k| k.0 == hotkey)
                    .map(|k| k.1)
            );
            a.hit(CARD, id, "up");
            assert!(a.card.hold.is_some(), "the mouse's let go is not the key's");
            // the test's keyboard has nothing down
            a.hold_tick();
            assert!(a.card.hold.is_none(), "its key up: let go");
        }
    }

    /// Character view with one made-up quest `demo:q` (a scene's row: a
    /// Claude chat with a session id, idle), a scene on when `scene`.
    fn made_up_app(name: &str, scene: bool) -> App {
        let mut a = quest_app(name);
        let mut r = row("demo:q", "idle", "vscode");
        r["cwd"] = serde_json::json!("C:/w/house");
        a.snap = serde_json::json!({ "rows": [r] }).into();
        quests_drawn(&mut a);
        if scene {
            a.cue = Some(super::super::cue::Cues::new(a.data.join("scene-in")));
        }
        a
    }

    /// A scene's `drive hover` holds the card of a made-up quest on, and
    /// `drive key key:delete` sends it away with QUEST COMPLETE: nothing
    /// for the host, and a remove patch so the row stays gone; `drive key
    /// key:archive` does the same with QUEST FAILED. The pointer it faked
    /// wins over the real cursor (no drive seam here) until `hover -`.
    #[test]
    fn a_scene_drives_a_made_up_quest_off_the_list_and_off_the_host() {
        for (id, kind, verb) in [
            ("key:delete", crate::banner::Kind::Done, "delete"),
            ("key:archive", crate::banner::Kind::Failed, "archive"),
        ] {
            let mut a = made_up_app("scene-drive-away", true);
            a.drive = None;
            let now = ui::epoch_ms();
            assert!(a.cue_line("drive hover demo:q", now));
            let e = a.entries().remove(0);
            assert_eq!(e.key, "demo:q");
            let mid = (e.rect.x + e.rect.w / 2, e.rect.y + e.rect.h / 2);
            assert_eq!(a.fake, Some(mid));
            assert_eq!(a.cursor(), Some(mid), "{id}: the fake pointer wins");
            a.chip.st.key = e.key.clone();
            a.chip.entry = Some(e);
            assert!(a.cue_line(&format!("drive key {id}"), now));
            assert!(sent(&a).is_empty(), "{id}: nothing for the host");
            assert!(a.banner.as_ref().is_some_and(|b| b.0 == kind), "{id}");
            assert!(!has_row(&a, "demo:q"), "{id}: off the list");
            let patches = &a.cue.as_ref().unwrap().patches;
            assert_eq!(patches.len(), 1, "{id}");
            let base = serde_json::json!({ "rows": [row("demo:q", "idle", "vscode")] });
            let kept = super::super::demo::apply(&base, patches);
            assert!(model::list(&kept, "rows").is_empty(), "{id}: not back");
            assert!(a.cue_line("drive hover -", now));
            assert_eq!(a.fake, None, "{verb}: the pointer let go");
        }
    }

    /// A made-up quest's card is the row's own `card`, not data/card.json:
    /// its tracker shows from it, and a row with a new `card` (a later
    /// patch) moves it; outside a scene the row's `card` is not read.
    #[test]
    fn a_made_up_quests_card_is_its_rows_own() {
        let todos = |s: &str| {
            serde_json::json!({ "Todos": [
                { "Text": "Find the spare key.", "State": "done" },
                { "Text": "Move in.", "State": s } ] })
        };
        let with_card = |a: &mut App, card: serde_json::Value| {
            let mut r = model::list(&a.snap, "rows")[0].clone();
            r["card"] = card;
            a.snap = serde_json::json!({ "rows": [r] }).into();
        };
        for scene in [true, false] {
            let mut a = made_up_app("scene-card", scene);
            with_card(&mut a, todos("doing"));
            let e = a.entries().remove(0);
            a.chip.st.key = e.key.clone();
            a.chip.entry = Some(e);
            a.card_tick();
            if !scene {
                assert!(a.card.model.is_none(), "no scene: the host's to answer");
                continue;
            }
            assert_eq!(a.card.model, Some(todos("doing")));
            assert!(a.card.open, "a quest's card is its box alone");
            assert!(!a.card.quest.is_empty(), "the tracker shows");
            with_card(&mut a, todos("done"));
            a.card_tick();
            assert_eq!(a.card.model, Some(todos("done")), "the patch's new card");
        }
    }

    /// A scene's `end` gives the real pointer back.
    #[test]
    fn a_scenes_end_lets_go_of_its_fake_pointer() {
        let mut a = made_up_app("scene-end-pointer", true);
        assert!(a.cue_line("drive hover demo:q", ui::epoch_ms()));
        assert!(a.fake.is_some());
        assert!(a.cue_line("end", ui::epoch_ms()));
        assert!(a.cue.is_none() && a.fake.is_none());
    }

    /// Outside a scene the same keys act as ever: the verb goes to the host
    /// and no patch is made. In a scene a verb naming a made-up row is kept
    /// off the host, one naming a real row is not.
    #[test]
    fn a_made_up_rows_verbs_go_to_the_host_only_outside_a_scene() {
        let mut a = made_up_app("scene-off", false);
        let e = a.entries().remove(0);
        a.chip.st.key = e.key.clone();
        a.chip.entry = Some(e);
        a.drive_line("key key:delete");
        assert_eq!(sent(&a), ["delete demo:q"]);
        assert!(a.cue.is_none());
        let b = made_up_app("scene-on", true);
        b.cmd("read demo:q");
        b.cmd("card DEMO:q");
        assert!(sent(&b).is_empty());
        b.cmd("read s:1");
        assert_eq!(sent(&b), ["read s:1"]);
    }

    /// A key the row does not take sends nothing: it blinks three times,
    /// 50 ms out and 50 back, then stays dim, and the card asks for frames
    /// only while it blinks.
    #[test]
    fn a_refused_key_blinks_three_times_and_goes_dim() {
        let mut a = quest_app("card-key-refused");
        assert!(a.row_refused(ROWS[1]), "in use");
        card_on(&mut a, ROWS[1]);
        click_key(&mut a, "key:delete");
        assert!(sent(&a).is_empty() && has_row(&a, ROWS[1]));
        let at = a.card.refused[0].1;
        let lit = |a: &App, t: i64| a.key_lit("key:delete", at + t);
        assert_eq!(
            [0, 60, 110, 160, 210, 260].map(|t| lit(&a, t)),
            [0.1, 1.0, 0.1, 1.0, 0.1, 1.0]
        );
        assert_eq!(lit(&a, 300), KEY_DIM);
        assert_eq!(a.key_lit("key:open", at), 1.0, "the others lit");
        assert_eq!(a.key_wake(at + 20), Some(at + 50));
        assert_eq!(a.key_wake(at + 300), None, "at rest");
        // a second click does not start it again
        click_key(&mut a, "key:delete");
        assert_eq!(a.card.refused.len(), 1);
        assert_eq!(a.card.refused[0].1, at);
    }

    /// A key the row takes blinks as a refused one does, then is lit
    /// again; a second click blinks it anew.
    #[test]
    fn a_taken_key_blinks_three_times_and_stays_lit() {
        let mut a = quest_app("card-key-taken");
        card_on(&mut a, ROWS[0]);
        let row = a.chip.entry.as_ref().unwrap().row.clone();
        assert!(a.card_keys(&row).iter().any(|k| k.0 == "key:read" && k.3));
        click_key(&mut a, "key:read");
        assert!(!sent(&a).is_empty(), "sent");
        assert!(a.card.refused.is_empty());
        let at = a.card.pressed[0].1;
        let lit = |a: &App, t: i64| a.key_lit("key:read", at + t);
        assert_eq!(
            [0, 60, 110, 160, 210, 260].map(|t| lit(&a, t)),
            [0.1, 1.0, 0.1, 1.0, 0.1, 1.0]
        );
        assert_eq!(lit(&a, 300), 1.0, "lit again, not dim");
        assert_eq!(a.key_wake(at + 20), Some(at + 50));
        assert_eq!(a.key_wake(at + 300), None, "at rest");
        a.card.pressed[0].1 -= 1000;
        click_key(&mut a, "key:read");
        assert_eq!(a.card.pressed.len(), 1);
        assert!(a.card.pressed[0].1 >= at, "blinks anew");
    }

    /// A stalled UI takes none of a key's blink: one clicked before a
    /// half-second stall (an open's spawn) starts at its first frame, and
    /// one under way moves at most a step a frame, so every step shows.
    #[test]
    fn a_stall_does_not_eat_a_keys_blink() {
        let mut a = quest_app("card-key-stall");
        a.card.keys_at = Some(1000);
        a.card.pressed = vec![("key:open", 1010)];
        a.key_catch_up(1500);
        assert_eq!(a.card.pressed[0].1, 1500, "starts when first drawn");
        assert_eq!(a.key_lit("key:open", 1500), 0.1);
        // drawn at its 60 ms, then held 400: the next frame is its next step
        a.key_catch_up(1560);
        a.key_catch_up(1960);
        assert_eq!(a.key_lit("key:open", 1960), 0.1, "the second out");
        // frames on time take nothing off
        a.key_catch_up(2010);
        assert_eq!(a.key_lit("key:open", 2010), 1.0);
        for now in [2060, 2110, 2160] {
            a.key_catch_up(now);
        }
        assert_eq!(a.card.pressed[0].1, 1860, "no time taken off");
        // a blink over is not started again
        a.key_catch_up(5000);
        assert_eq!(a.key_lit("key:open", 5000), 1.0);
        assert_eq!(a.key_wake(5000), None);
    }

    /// The quest rows are the chip's entries in Character view, found in the
    /// quest window's place, and a rest on one puts the chip up for it,
    /// standing off the quest window, not the stage.
    #[test]
    fn a_quest_row_is_an_entry_for_the_chip() {
        let mut a = quest_app("quest-chip");
        let es = a.entries();
        assert_eq!(es.len(), 2);
        let win = a.win_rect(QUESTS);
        for e in &es {
            assert!(win.holds(e.rect.x + e.rect.w / 2, e.rect.y + e.rect.h / 2));
            assert_eq!(a.entry_frame(e), win, "{}: the quest window's", e.key);
        }
        // hidden, or in Panel view: not the chip's entries
        a.visible[QUESTS] = false;
        assert!(a.entries().is_empty());
        a.visible[QUESTS] = true;
        // a rest on the first row, stepped as the pointer's polls step it
        let e = a.entries().into_iter().next().unwrap();
        let at = (e.rect.x + e.rect.w / 2, e.rect.y + e.rect.h / 2);
        let es = a.entries();
        let mut c = chip::Chip::default();
        let mut ck = chip::Check {
            entries: &es,
            at,
            down: false,
            now: 0,
            on_panel: true,
            on_chip: false,
            part: "",
            on_card: false,
            blocked: false,
            collapsed: false,
            delay: 400.0,
        };
        c.update(&ck);
        ck.at = (at.0 + 1, at.1);
        ck.now = 10;
        c.update(&ck);
        ck.now = 500;
        c.update(&ck);
        let up = c.entry.as_ref().expect("the chip is up for the row");
        assert_eq!(up.key, e.key);
        assert_eq!(a.entry_frame(up), win);
        // and a tag of the same chat on the stage is not a quest
        let tag = chip::Entry {
            key: e.key.clone(),
            row: e.row.clone(),
            rect: Rect::new(410, 340, 60, 12),
            tile: None,
            quest: false,
        };
        assert_eq!(a.entry_frame(&tag), a.rect);
    }

    // ---- the tile panel's pull from a folder's divider ----------------------

    /// A chat in the folder `cwd` (none for a chat of a project alone).
    fn row_in(key: &str, status: &str, cwd: &str) -> serde_json::Value {
        let mut r = row(key, status, "vscode");
        r["cwd"] = serde_json::json!(cwd);
        if cwd.is_empty() {
            r["project"] = serde_json::json!("loose");
        }
        r
    }

    /// The panel drawn anew from the app's pull and swipe, as `redraw` does
    /// but for the host's - the tests' scenes are not started.
    fn rebuild(a: &mut App) {
        let inp = crate::panel::Input {
            snap: &a.snap,
            look: crate::look::look("dark"),
            collapsed: false,
            max_rows: 8,
            recent: 5,
            cap: None,
            now_ms: T,
            opacity: 1.0,
            pulse: 1.0,
            still: true,
            swipe: a.swipe_now(),
            opening: a.wheel().map(|k| (k, 0.0)),
            pull: a.pull_now(),
            over: a.div_over.as_deref(),
        };
        a.built = Some(crate::panel::build(&inp, &crate::scene::Fixed));
    }

    // folders no VS Code window has open and that are not there at all: a
    // new chat in one ends at once, code 50, with `code` never run
    const FA: &str = "C:/No/Such/Pull-A";
    const FB: &str = "C:/No/Such/Pull-B";

    /// Panel view with three folders: B (a chat waits, first), A (two chats)
    /// and LOOSE, a chat of a project with no folder. The dividers take a
    /// press themselves (`div:<group>`, rebuilt as the app draws it).
    fn pull_app(name: &str) -> App {
        let mut a = swipe_app(name);
        a.snap = serde_json::json!({
            "rows": [
                row_in("s:1", "idle", FA),
                row_in("s:2", "busy", FA),
                row_in("s:3", "waiting", FB),
                row_in("s:4", "idle", ""),
            ],
            "recent": [{ "key": LINE, "kind": "recent", "provider": "claude", "status": "recent",
                "stateText": "2h ago" }],
        })
        .into();
        rebuild(&mut a);
        a
    }

    fn group(folder: &str) -> String {
        hud::new_key(&hud::folder_key(folder))
    }

    /// A divider pressed and moved `(dx, dy)` units, by the drive's lines.
    fn pull_divider(a: &mut App, name: &str, dx: f64, dy: f64) {
        a.drive_line(&format!("pull-press {name}"));
        a.drive_line(&format!("pull-move {dy} {dx}"));
    }

    /// As App::redraw leaves it: the prims handed to the window, kept only
    /// as last_prims, the built panel holding none.
    fn as_redrawn(a: &mut App) {
        rebuild(a);
        let prims = std::mem::take(&mut a.built.as_mut().unwrap().prims);
        a.last_prims = prims;
    }

    /// A divider pulled `dy` units and let go, and the animations over.
    fn open_divider(a: &mut App, name: &str, dy: f64) {
        pull_divider(a, name, 0.0, dy);
        a.drive_line("pull-release");
        if let Some(e) = a.pull_end.as_mut() {
            e.since -= Duration::from_millis(BACK_MS as u64 + 10);
        }
        a.frame();
        rebuild(a);
    }

    /// Only a press that starts on a divider and moves mostly up or down is a
    /// pull, either way and from any divider, the first too; moved mostly
    /// sideways, or on the diagonal, it is the panel's move, and within the
    /// slop it is none. A tile or a Recent line moved up or down still moves
    /// the panel.
    #[test]
    fn a_divider_moved_up_or_down_is_a_pull_and_a_row_still_moves_the_panel() {
        for name in ["pull-a", "pull-b", "loose"] {
            for (dx, dy) in [(0.0, 30.0), (0.0, -30.0), (6.0, -20.0), (-7.0, 20.0)] {
                let what = format!("{name} {dx},{dy}");
                let mut a = pull_app("pull-start");
                pull_divider(&mut a, name, dx, dy);
                let want = a.pull_named(name).unwrap();
                assert!(
                    matches!(&a.drag, Some(Drag::Pull { group, up, .. }) if *group == want && *up == (dy < 0.0)),
                    "{what}: a pull of its own folder's"
                );
                assert!(a.tile.is_none() && a.chip.entry.is_none(), "{what}");
                assert_eq!(a.pos[PANEL], (400, 300), "{what}: the panel stays");
            }
        }
        for (dx, dy) in [(30.0, 3.0), (-30.0, 0.0), (30.0, 30.0), (-9.0, -9.0)] {
            let mut a = pull_app("pull-sideways");
            pull_divider(&mut a, "pull-a", dx, dy);
            assert!(
                matches!(a.drag, Some(Drag::Move { .. })),
                "{dx},{dy}: the panel's"
            );
        }
        // within the slop: none, and let go unmoved nothing happens
        let mut a = pull_app("pull-slop");
        pull_divider(&mut a, "pull-a", 0.0, f64::from(TILE_SLOP));
        assert!(a.drag.is_none() && a.tile.is_some(), "a click yet");
        a.drive_line("pull-release");
        assert!(a.drag.is_none() && a.tile.is_none() && a.pull_now().is_none());
        assert!(sent(&a).is_empty() && a.opening.is_none());
        // a tile and a Recent line, moved up or down: the panel's move
        for key in [ROWS[0], LINE] {
            for dy in [30.0, -30.0] {
                let mut a = pull_app("pull-row-moves");
                pull_row(&mut a, key, 0.0, dy);
                assert!(matches!(a.drag, Some(Drag::Move { .. })), "{key} {dy}");
                assert!(a.pull_now().is_none());
            }
        }
    }

    /// A pull is drawn from the pointer: the way it goes is the pointer's from
    /// the press, so it can change; the slot's opening is as far as the pull
    /// and no further than a tile.
    #[test]
    fn a_pull_follows_the_pointer_and_changes_its_way() {
        let mut a = pull_app("pull-follow");
        pull_divider(&mut a, "pull-a", 0.0, -20.0);
        let p = a.pull_now().expect("held");
        assert!(p.up && !p.open && !p.refused);
        assert_eq!((p.group.as_str(), p.pull), (group(FA).as_str(), 20.0));
        assert_eq!(p.slid, 20.0);
        a.drive_line("pull-move 12");
        let p = a.pull_now().unwrap();
        assert!(!p.up, "down of where it was pressed");
        assert_eq!((p.pull, p.slid), (12.0, 12.0));
        a.drive_line("pull-move 90");
        let p = a.pull_now().unwrap();
        assert_eq!((p.pull, p.slid), (90.0, crate::panel::pull_kill()));
        // the folder with no `cwd` is drawn locked
        let mut a = pull_app("pull-follow-loose");
        pull_divider(&mut a, "loose", 0.0, 20.0);
        assert!(a.pull_now().unwrap().refused);
    }

    /// A release short of the kill sends nothing and opens nothing: the slot
    /// springs back with animations on, and with them off it just is gone. A
    /// release past it holds the slot open, for its own folder, whichever
    /// divider it is and whichever way - the first one pulled up too.
    #[test]
    fn a_release_past_a_tiles_height_holds_the_slot_open_and_short_springs_back() {
        let kill = crate::panel::pull_kill();
        for motion in [true, false] {
            for name in ["pull-a", "pull-b", "loose"] {
                for sign in [1.0, -1.0] {
                    let what = format!("{name} {sign} animations {motion}");
                    let mut a = pull_app("pull-release");
                    a.motion = motion;
                    pull_divider(&mut a, name, 0.0, sign * (kill - 6.0));
                    a.drive_line("pull-release");
                    assert!(a.drag.is_none() && a.tile.is_none(), "{what}");
                    assert!(
                        a.pull_open.is_none() && sent(&a).is_empty(),
                        "{what}: short"
                    );
                    assert_eq!(a.pull_end.is_some(), motion, "{what}: back or just gone");
                    if motion {
                        let p = a.pull_now().expect("on its way back");
                        assert!(!p.open && p.pull > 0.0 && p.up == (sign < 0.0), "{what}");
                        a.pull_end.as_mut().unwrap().since -=
                            Duration::from_millis(BACK_MS as u64 + 10);
                        a.frame();
                        assert!(
                            a.pull_end.is_none() && a.pull_now().is_none(),
                            "{what}: rest"
                        );
                    }
                    let mut a = pull_app("pull-release-long");
                    a.motion = motion;
                    pull_divider(&mut a, name, 0.0, sign * (kill + 9.0));
                    a.drive_line("pull-release");
                    let held = a.pull_open.as_ref().expect("held open");
                    assert_eq!(held.group, a.pull_named(name).unwrap(), "{what}: its own");
                    assert_eq!(held.up, sign < 0.0, "{what}");
                    assert!(a.pull_end.is_none() && sent(&a).is_empty(), "{what}");
                    let p = a.pull_now().unwrap();
                    assert!(p.open && p.slid == kill && p.pull == kill, "{what}");
                    assert_eq!(p.refused, name == "loose", "{what}");
                }
            }
        }
    }

    /// Esc, and a press anywhere else, shut the open slot: it springs back,
    /// nothing sent. A press on another divider shuts it and begins a pull
    /// of that one; a press on the "+" itself does not shut it.
    #[test]
    fn a_press_elsewhere_or_esc_shuts_the_open_slot() {
        let mut a = pull_app("pull-shut");
        a.motion = true;
        open_divider(&mut a, "pull-a", 40.0);
        assert!(a.pull_open.is_some());
        a.close_open();
        assert!(a.pull_open.is_none() && sent(&a).is_empty());
        assert!(
            matches!(&a.pull_end, Some(e) if !e.up),
            "back, with animations on"
        );
        a.motion = false;
        open_divider(&mut a, "pull-a", 40.0);
        a.close_open();
        assert!(
            a.pull_open.is_none() && a.pull_end.is_none(),
            "off: it just is"
        );
        // a press on the frame, anywhere else
        a.motion = true;
        open_divider(&mut a, "pull-a", 40.0);
        a.hit(PANEL, "frame", "down");
        assert!(a.pull_open.is_none(), "a press elsewhere");
        // (the frame's press began the panel's own move: let go)
        a.drag = None;
        // on its own "+": it stays (the click is the release's)
        open_divider(&mut a, "pull-a", 40.0);
        let id = a.pull_open.as_ref().unwrap().group.clone();
        a.hit(PANEL, &id, "down");
        assert!(a.pull_open.is_some(), "the press on the + keeps it");
        // another divider: shut, and its pull begun
        a.hit(PANEL, &format!("div:{}", group(FB)), "down");
        assert!(a.pull_open.is_none() && a.tile.is_some());
        // the slot of a folder the snapshot lost goes with it
        a.tile = None;
        open_divider(&mut a, "pull-a", 40.0);
        a.snap = serde_json::json!({ "rows": [row_in("s:3", "waiting", FB)] }).into();
        a.sync_open();
        assert!(a.pull_open.is_none());
    }

    /// The running app's redraw hands its prims to the window and leaves the
    /// built panel none: a pull and its "+" still find their rects, in what
    /// the window last showed (the first 1.4.3 build found none, so the
    /// drive file pulled nothing and no click on the "+" opened a chat).
    #[test]
    fn a_pull_and_its_plus_work_on_the_panel_the_window_shows() {
        let mut a = pull_app("pull-redrawn");
        as_redrawn(&mut a);
        a.drive_line("pull-press pull-a");
        assert!(
            matches!(a.drag, Some(Drag::Pull { .. })) || a.tile.is_some(),
            "pressed"
        );
        a.drive_line("pull-move -40");
        assert!(matches!(a.drag, Some(Drag::Pull { .. })), "a pull");
        a.drive_line("pull-release");
        if let Some(e) = a.pull_end.as_mut() {
            e.since -= Duration::from_millis(BACK_MS as u64 + 10);
        }
        a.frame();
        as_redrawn(&mut a);
        let id = a.pull_open.as_ref().expect("held open").group.clone();
        assert_eq!(id, group(FA));
        a.drive_line("new-click");
        assert!(
            a.opening.as_ref().is_some_and(|o| o.cwd == FA),
            "a new chat opens"
        );
        for _ in 0..200 {
            if a.opening.is_none() {
                break;
            }
            a.native_poll();
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The "+" of the open slot, clicked, is a new chat in that folder - its
    /// own, as its first chat has it, case and all - the slot staying open
    /// with the wheel until the open is over, then springing back. A locked
    /// "+" sends nothing; a release off the slot is no click.
    #[test]
    fn the_plus_clicked_opens_a_new_chat_in_its_folder() {
        let mut a = pull_app("pull-new-click");
        open_divider(&mut a, "pull-a", -40.0);
        let id = a.pull_open.as_ref().unwrap().group.clone();
        assert_eq!(id, group(FA));
        // let go off the slot: no click
        let at = a.hit_rect(&id).expect("the slot is hit");
        a.fake = Some((at.x + at.w / 2, at.y + at.h + 40));
        a.hit(PANEL, &id, "down");
        a.hit(PANEL, &id, "up");
        assert!(a.opening.is_none() && a.pull_open.is_some(), "off the slot");
        // the click
        a.drive_line("new-click");
        let o = a.opening.as_ref().expect("a new chat is opening");
        assert_eq!((o.key.as_str(), o.cwd.as_str()), (id.as_str(), FA));
        assert!(
            a.pull_open.as_ref().is_some_and(|o| o.opening),
            "held for the wheel"
        );
        assert_eq!(a.wheel(), Some(id.as_str()));
        rebuild(&mut a);
        assert!(a.pull_now().unwrap().open);
        // the folder is not there: it ends at once, code 50, and the slot goes
        for _ in 0..200 {
            if a.opening.is_none() {
                break;
            }
            a.native_poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(a.opening.is_none(), "the open ended");
        a.frame();
        assert!(a.pull_open.is_none(), "the slot springs back");
        let said = std::fs::read_to_string(a.data.join("overlay-cmd")).unwrap_or_default();
        assert!(said.contains(&format!("opened {id} 50 none")), "{said}");
        // a folder with no cwd: the "+" is locked and sends nothing
        let mut a = pull_app("pull-new-locked");
        open_divider(&mut a, "loose", 40.0);
        let id = a.pull_open.as_ref().unwrap().group.clone();
        a.drive_line("new-click");
        assert!(a.opening.is_none() && a.pull_open.is_some(), "locked");
        assert!(sent(&a).is_empty());
        // the click by name, and one for a folder that is not open: none
        a.drive_line(&format!("new-click {}", group(FA)));
        assert!(a.opening.is_none());
        assert_eq!(a.pull_named("LOOSE").as_deref(), Some(id.as_str()));
    }

    /// The pointer on a divider brings its "+" and the tooltip, and off it
    /// takes both; a folder with no `cwd` has neither. A click on the "+" is a
    /// new chat in that folder with no pull; let go off it, or moved up or
    /// down (the divider's pull), it is none.
    #[test]
    fn a_dividers_plus_is_a_new_chat_with_no_pull() {
        let mut a = pull_app("plus-click");
        a.shown = true;
        let mid = |r: Rect| (r.x + r.w / 2, r.y + r.h / 2);
        let tip = |a: &App| a.tip_want.as_ref().map(|(t, _)| t.clone());
        let on = |a: &mut App, folder: &str| {
            let g = a.pull_named(folder).unwrap();
            let r = a.hit_rect(&format!("div:{g}")).unwrap();
            a.divider_check(Some(mid(r)));
            rebuild(a);
        };
        on(&mut a, "loose");
        assert!(a.div_over.is_none() && tip(&a).is_none(), "no folder");
        on(&mut a, "pull-a");
        let id = format!("plus:{}", group(FA));
        assert_eq!(a.div_over, Some(group(FA)));
        assert_eq!(tip(&a).as_deref(), Some(PLUS_TIP));
        let plus = a.hit_rect(&id).expect("its +");
        a.divider_check(None);
        rebuild(&mut a);
        assert!(a.div_over.is_none() && tip(&a).is_none(), "off it");
        assert!(a.hit_rect(&id).is_none());

        // pressed on it and let go off it: none
        on(&mut a, "pull-a");
        a.fake = Some(mid(plus));
        a.hit(PANEL, &id, "down");
        a.fake = Some((plus.x - 30, plus.y + plus.h / 2));
        a.hit(PANEL, &id, "up");
        assert!(a.opening.is_none() && a.tile.is_none(), "off the +");
        // pressed on it and pulled down: the divider's pull
        a.fake = Some(mid(plus));
        a.drive_down = true;
        a.hit(PANEL, &id, "down");
        a.drive_line("pull-move 20");
        assert!(matches!(&a.drag, Some(Drag::Pull { group: g, .. }) if *g == group(FA)));
        a.drive_down = false;
        a.motion = false;
        a.frame();
        a.hit(PANEL, &id, "up");
        assert!(a.drag.is_none() && a.opening.is_none(), "no click");

        // the click
        on(&mut a, "pull-a");
        a.drive_line("plus-click pull-a");
        let o = a.opening.as_ref().expect("a new chat is opening");
        assert_eq!((o.key.as_str(), o.cwd.as_str()), (group(FA).as_str(), FA));
        assert!(a.pull_open.is_none() && a.tile.is_none());
        for _ in 0..200 {
            if a.opening.is_none() {
                break;
            }
            a.native_poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(a.opening.is_none(), "the open ended");
    }

    /// The pull panel with the chat that waits one that cannot be opened:
    /// a title's walk then only says so, and nothing is started.
    fn title_app(name: &str) -> App {
        let mut a = pull_app(name);
        a.snap = serde_json::json!({
            "rows": [
                row_in("s:1", "idle", FA),
                row_in("s:2", "busy", FA),
                { "key": "j:1", "kind": "job", "status": "needs-input", "title": "j", "cwd": FB },
            ],
        })
        .into();
        rebuild(&mut a);
        a
    }

    fn said_text(a: &App) -> String {
        a.said
            .as_ref()
            .map_or_else(String::new, |x| x.said.text.clone())
    }

    const BLOCKED: &str =
        "'j' needs you, but it cannot be opened from here - it has no chat to open.";

    /// A press on a title let go where it was made walks that folder; moved
    /// past the slop, or on a folder with nothing waiting, it does nothing,
    /// and one that shut a swiped row does only that.
    #[test]
    fn a_titles_click_walks_its_folder() {
        let click = |a: &mut App, folder: &str, moved: i32| {
            let id = format!("div:{}", group(folder));
            let r = a.hit_rect(&id).unwrap();
            let at = (r.x + r.w / 2, r.y + r.h / 2);
            a.fake = Some(at);
            a.hit(PANEL, &id, "down");
            a.fake = Some((at.0 + moved, at.1));
            a.hit(PANEL, &id, "up");
        };
        let mut a = title_app("title-click");
        click(&mut a, FA, 0);
        assert_eq!(said_text(&a), "", "nothing waits there");
        click(&mut a, FB, TILE_SLOP + 1);
        assert_eq!(said_text(&a), "", "moved");
        click(&mut a, FB, 0);
        assert_eq!(said_text(&a), BLOCKED);

        let mut a = title_app("title-shuts");
        open_row(&mut a, "s:1", crate::panel::swipe_kill() + 8.0);
        rebuild(&mut a);
        assert!(a.swipe_open.is_some());
        click(&mut a, FB, 0);
        assert!(a.swipe_open.is_none(), "shut");
        assert_eq!(said_text(&a), "", "and nothing more");
        click(&mut a, FB, 0);
        assert_eq!(said_text(&a), BLOCKED, "the next click is the title's");
        assert!(a.opening.is_none());
    }

    /// The title of a folder that needs the user says what a click does,
    /// with the pull's words after; over the "+" and on the other titles the
    /// tooltip is the pull's alone.
    #[test]
    fn a_titles_tooltip_says_what_its_click_does() {
        assert_eq!(title_tip(None, false), TITLE_TIP);
        assert_eq!(
            title_tip(Some("Ctrl+Alt+Shift+U"), true),
            format!("{TITLE_TIP}\nAll projects: Ctrl+Alt+Shift+U\n{PLUS_TIP}")
        );
        let mut a = title_app("title-tip");
        a.shown = true;
        let tip = |a: &App| a.tip_want.as_ref().map(|(t, _)| t.clone());
        let on = |a: &mut App, id: String| {
            let r = a.hit_rect(&id).unwrap();
            a.divider_check(Some((r.x + r.w / 2, r.y + r.h / 2)));
            rebuild(a);
        };
        on(&mut a, format!("div:{}", group(FB)));
        assert_eq!(tip(&a), Some(title_tip(None, true)));
        on(&mut a, format!("plus:{}", group(FB)));
        assert_eq!(tip(&a).as_deref(), Some(PLUS_TIP));
        on(&mut a, format!("div:{}", group(FA)));
        assert_eq!(tip(&a).as_deref(), Some(PLUS_TIP));
        a.divider_check(None);
        assert_eq!(tip(&a), None);
    }

    /// A still click on the folded panel's marks is the next chat of all
    /// projects; a drag from them moves the panel and no more.
    #[test]
    fn the_folded_marks_click_is_the_next_chat() {
        let mut a = title_app("summary-click");
        a.st.disguise = Some(0);
        a.st.collapsed = true;
        a.fake = Some((450, 340));
        a.hit(PANEL, "summary", "down");
        a.pos[PANEL].0 += 30;
        a.hit(PANEL, "summary", "up");
        a.end_drag();
        assert_eq!(said_text(&a), "", "moved: no click");
        a.hit(PANEL, "summary", "down");
        a.hit(PANEL, "summary", "up");
        a.end_drag();
        assert_eq!(said_text(&a), BLOCKED);
    }

    /// Character view's title: the pointer on it takes the click-through
    /// off, and a click walks its project, the list open or folded.
    #[test]
    fn a_quest_title_takes_the_pointer_and_the_click() {
        for (name, folded) in [("quest-title", false), ("quest-title-folded", true)] {
            let mut a = quest_app(name);
            a.st.collapsed = folded;
            a.snap = serde_json::json!({ "rows": [
                { "key": "j:1", "kind": "job", "status": "needs-input", "title": "j", "cwd": "C:/w/atlas" },
            ] })
            .into();
            quests_drawn(&mut a);
            let (g, r) = a.quest_titles[0].clone();
            let r = a.quest_rect(r);
            a.fake = Some((r.x + r.w / 2, r.y + r.h / 2));
            a.title_check(a.fake);
            assert!(a.title_over, "folded {folded}");
            let id = format!("title:{g}");
            a.hit(QUESTS, &id, "down");
            a.hit(QUESTS, &id, "up");
            assert_eq!(said_text(&a), BLOCKED, "folded {folded}");
            a.title_check(None);
            assert!(!a.title_over);
        }
    }
}
