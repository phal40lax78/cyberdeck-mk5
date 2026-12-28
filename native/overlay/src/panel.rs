// The panel's face, as Update-ChatOverlayView draws it
// (of the WPF overlay): its frame, then a stack of items placed as
// WPF's StackPanel places them, margins and all - the usage gauges, a
// rule, a tile a chat, the "+N more" line, Recent and its lines - cut to
// fit the height cap: the chats by hud::keep_order, Recent from its end as
// Add-ChatOverlayRecent and Test-ChatOverlayFits cut it. Folded: the
// compact line and its gauges. Out: the prims, the size, and the items the
// chip and the card go by (Get-ChatOverlayRowRects), in
// logical pixels from the panel's corner. Pure but for the measure, which
// asks Slint how big a text is. The character is the HUD's alone (hud.rs):
// this panel, Panel view or folded, draws none. The notes - the header's
// markers, the reloads asked, what a chip said, a skin's line said - are
// not its: they stand in a strip above it (notes.rs), so none of them
// changes the panel's height.
//
// An item's top is put on a whole pixel, which WPF's layout does not do;
// the sizes it adds up, which decide what fits, are WPF's own.

use serde_json::{Value, json};

use crate::art::{self, Xf};
use crate::card::daemons;
use crate::hud;
use crate::look::Look;
use crate::model::{self, eq, s};
use crate::scene::{self, Draw, Font, Measure, Prim};

// the frame (New-ChatOverlayWindow): its edge and its padding - the top's
// the bar of buttons' inset, its 20 units and 2 clear under them, less
// the edge
const EDGE: f64 = 1.0;
const PAD_X: f64 = 11.0;
const PAD_TOP: f64 = 4.0 + 20.0 + 2.0 - EDGE;
const PAD_BOTTOM: f64 = 9.0;
pub(crate) const RADIUS: f64 = 8.0;
/// What the frame adds to the stack's height (Test-ChatOverlayFits).
pub const CHROME: f64 = PAD_TOP + PAD_BOTTOM + 2.0 * EDGE;
/// The stack's left edge and top.
pub const X0: f64 = EDGE + PAD_X;
pub const TOP: f64 = EDGE + PAD_TOP;
/// The bar of buttons: four 22-unit buttons and its indent each side.
const BAR: f64 = 4.0 * 22.0 + 2.0 * 8.0;
// a tile (New-ChatOverlayTile): 36 tall, its mark and clock in a row - the
// WPF tile's bin at their right is gone: a row is deleted by swiping it
pub const TILE_H: f64 = 36.0;
const TILE_IN: f64 = 8.5;
const MARK_BOX: (f64, f64) = (16.0, 14.0);
const CLOCK_GAP: f64 = 7.0;
const FAINT: Font = Font::new(11.0);
const LETTER: Font = Font::new(9.0).bold();

/// The least the height cap may be (App::cap): the frame and one row -
/// the drawn row's height, 42 for none.
pub fn cap_floor(row_h: f64) -> f64 {
    let row = if row_h > 0.0 { row_h } else { 42.0 };
    row + CHROME
}

/// A tile's width: inset 8.5, its mark and its clock, and the card's gap
/// at its right end.
pub fn tile_width() -> f64 {
    TILE_IN + MARK_BOX.0 + CLOCK_GAP + art::seg_dims().width + f64::from(model::CARD_GAP)
}

/// How far a row is pulled aside to be deleted, of the stack's width: past
/// the middle, so a slip of the hand never kills, and well short of the
/// whole width, so the row is still mostly there when it does. A quest row
/// of Character view is killed by the same pull.
const SWIPE_KILL: f64 = 0.45;
/// How far the unread dot on a tile's corner reaches over its top.
const OVERHANG: f64 = 4.5;

/// The pull, units, that kills a swiped row.
pub fn swipe_kill() -> f64 {
    SWIPE_KILL * content_width()
}

/// How far a row slides for a pointer pulled `pull` units, + to the right:
/// the pull, never past the stack's width - a row in use slides as freely
/// (its bin is locked, not the row).
pub fn swipe_slide(pull: f64) -> f64 {
    pull.clamp(-content_width(), content_width())
}

/// How far a divider is pulled to hold its "+" open: one tile's height, which
/// is also as far as the slot opens - a pull past it slides no further.
pub fn pull_kill() -> f64 {
    TILE_H
}

/// How far the slot of a divider pulled `pull` units has opened.
pub fn pull_slide(pull: f64) -> f64 {
    pull.abs().min(pull_kill())
}

/// The width of each of the two blocks a row let go open uncovers: half the
/// open distance, the red bin outermost and the grey dots beside the row.
pub fn more_w() -> f64 {
    0.5 * swipe_kill()
}

/// Get-ChatOverlayPanelWidth: the bar of buttons or a tile in the frame,
/// whichever is wider.
pub fn width() -> f64 {
    f64::max(BAR, (tile_width() + 2.0 * (PAD_X + EDGE)).ceil())
}

/// The stack's width.
pub fn content_width() -> f64 {
    width() - 2.0 * (PAD_X + EDGE)
}

/// The chip's open, delete or reload, said in the notes (notes.rs,
/// $H.OpenSay).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub kind: String,
    pub tone: String,
    pub text: String,
    pub about: String,
    /// the word on its line, where not the kind's (model::say_word): a
    /// skin line's voice
    pub word: String,
}

/// What the panel is drawn from.
pub struct Input<'a> {
    pub snap: &'a Value,
    pub look: &'static Look,
    pub collapsed: bool,
    /// config.maxRows and config.recent
    pub max_rows: i64,
    pub recent: i64,
    /// the window's MaxHeight, units (Update-ChatOverlayMaxHeight); None,
    /// or not over 0, for none
    pub cap: Option<f64>,
    pub now_ms: i64,
    /// config.opacity, the window's
    pub opacity: f64,
    /// the gauges' fills at this strength: App::pulse, 1 but while a usage
    /// ask is out
    pub pulse: f64,
    /// animations off: no running agent's dot breathes
    pub still: bool,
    /// a row swiped aside, or on its way out or back; None at rest
    pub swipe: Option<Swipe>,
    /// the row a click is opening (App's `opening`) and its wheel's turn,
    /// 0 to 1: its mark, or a Recent line's dot, is a spinning wheel
    /// until the open ends
    pub opening: Option<(&'a str, f64)>,
    /// a divider pulled to reveal the "+" of its folder, or let go and on its
    /// way back or held open; None at rest
    pub pull: Option<Pull>,
    /// the folder whose divider the pointer is on (its `hud::new_key`): its
    /// "+" shows. None for a folder with no `cwd`, which can start no chat
    pub over: Option<&'a str>,
}

/// A folder's divider pulled up or down (App's Drag::Pull), or let go and on
/// its way back or held open. It opens a slot, one tile tall at most, just
/// under the divider: down, the divider's group and all that is below it slide
/// down; up, the divider and all that is above it in the list slide up. The
/// slot shows the "+" (hud::pull_ground), and held open takes a click,
/// `new:<group>`.
#[derive(Clone, Debug, PartialEq)]
pub struct Pull {
    /// the divider's folder: its `hud::new_key`, which is also the "+"'s hit
    pub group: String,
    /// the pull is upward
    pub up: bool,
    /// how far the pointer has pulled it, units, either way
    pub pull: f64,
    /// how far the slot has opened (pull_slide)
    pub slid: f64,
    /// let go past pull_kill, and held open: its "+" takes a click
    pub open: bool,
    /// the folder has no `cwd`, so no chat can be opened in it: the "+" is
    /// locked
    pub refused: bool,
}

/// A row of the panel swiped aside to be deleted (App's Drag::Swipe), or
/// let go and on its way out, back or open. Its slot shows the blocks the
/// row uncovers (hud::swipe_ground): a grey and a red one from the first
/// move, pulled or let go open, and one red block on its way out.
#[derive(Clone, Debug, PartialEq)]
pub struct Swipe {
    /// the row's key: a chat's tile or a Recent line
    pub key: String,
    /// how far the pointer has pulled it, units, + to the right
    pub pull: f64,
    /// how far it has slid (swipe_slide)
    pub slid: f64,
    /// the row cannot be deleted now (model::row_deletable): its bin is
    /// locked
    pub refused: bool,
    /// the row has gone out and its slot is closing up, 0 to 1
    pub shut: f64,
    /// the row is let go held open at the kill distance (or on its way
    /// there): its red block takes a click, `bin:<key>`, and its grey one,
    /// `more:<key>`
    pub open: bool,
    /// the row is on its way out, deleted, snoozed or archived: one block,
    /// not the red and the grey
    pub out: bool,
    /// the row goes out to be snoozed or archived, not deleted: it slides
    /// over the grey block's ground, not delete red
    pub kept: bool,
}

/// The red block a row slid `slid` units uncovers in its `slot`: the outer
/// part of the space it left, on the side it left it, `more_w` short of the
/// row (hud::swipe_ground draws the bin on it, swipe_row's `bin:<key>` hit
/// takes its click).
pub fn bin_rect(slot: [f64; 4], slid: f64) -> [f64; 4] {
    let [x, y, w, h] = slot;
    let span = slid.abs().min(w);
    let red = (span - more_w()).max(0.0);
    [if slid >= 0.0 { x } else { x + w - red }, y, red, h]
}

/// The grey block beside the row, the inner part of the space it left (the
/// dots on it, swipe_row's `more:<key>` hit takes its click).
pub fn more_rect(slot: [f64; 4], slid: f64) -> [f64; 4] {
    let [x, y, w, h] = slot;
    let span = slid.abs().min(w);
    let grey = more_w().min(span);
    [
        if slid >= 0.0 {
            x + span - grey
        } else {
            x + w - span
        },
        y,
        grey,
        h,
    ]
}

/// A drawn row, as Get-ChatOverlayRowRects has it: its row - a chat, a
/// Recent line, a gauge, a note (notes.rs) - its rect, the tile the chip
/// rings (a chat's and a Recent line's), and the note's tooltip.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub key: String,
    pub row: Value,
    pub rect: [f64; 4],
    pub tile: Option<[f64; 4]>,
    pub tip: String,
}

/// The panel drawn.
pub struct Built {
    pub prims: Vec<Prim>,
    pub width: f64,
    /// the window's height: the stack and the frame, whole, no more than
    /// the cap
    pub height: f64,
    pub items: Vec<Item>,
    /// how many chats' tiles and Recent lines are drawn
    pub rows: usize,
    pub recent: usize,
    /// Get-ChatOverlayRowHeight (0 for no row), -RecentHeight, -LineHeight
    pub row_h: f64,
    pub recent_h: f64,
    pub line: f64,
    /// the HUD's character (App::redraw_hud): its image prim, its index
    /// in `prims`, for its frame to be stepped in place (scene::set_clip);
    /// None here, the tile panel drawing no character
    pub mascot: Option<usize>,
    /// the HUD's character's rect, for the pointer resting on it; None
    /// here
    pub mascot_at: Option<[f64; 4]>,
}

enum What {
    Gauge {
        usage: Value,
        letter: String,
        lh: f64,
        /// the share of the 5h gone, to the reset the line counts to
        /// (card::exp_line); None with none to count to, and no bar
        gone: Option<f64>,
    },
    Rule,
    Tile(Value),
    Recent {
        row: Value,
        tw: f64,
        th: f64,
    },
    Line {
        text: String,
        wrap: bool,
        tw: f64,
    },
    Dot {
        dot: &'static str,
        text: String,
        th: f64,
    },
    /// A folder's header over its chats: the name in faint capitals and a
    /// hairline running on to the right.
    Divider {
        name: String,
        tw: f64,
        /// the folder's `hud::new_key`: what a pull of the divider is named by
        group: String,
        /// a folder with no chat: its "+" always shows
        bare: bool,
        /// a chat of the folder needs the user: a hand on the title, whose
        /// click is the next of them
        needs: bool,
    },
    /// The folded panel's counts: a mark and a figure each, SUMMARY_COLS to
    /// a line (model::compact_marks).
    Marks(Vec<(&'static str, &'static str, i64)>),
}

/// The folded panel's marks: how many to a line, a line's height, and a
/// mark's size.
const SUMMARY_COLS: usize = 3;
const SUMMARY_LINE: f64 = 16.0;
const SUMMARY_MARK: f64 = 11.0;

struct Block {
    what: What,
    top: f64,
    h: f64,
    bottom: f64,
}

impl Block {
    fn tall(&self) -> f64 {
        self.top + self.h + self.bottom
    }
}

struct Stack {
    blocks: Vec<Block>,
    cap: Option<f64>,
}

impl Stack {
    fn height(&self) -> f64 {
        self.blocks.iter().map(Block::tall).sum()
    }

    /// Test-ChatOverlayFits: the stack and `extra` under it fit the cap.
    fn fits(&self, extra: f64) -> bool {
        self.cap
            .is_none_or(|cap| self.height() + CHROME + extra <= cap)
    }

    fn push(&mut self, b: Block) {
        self.blocks.push(b);
    }

    fn pop(&mut self) {
        self.blocks.pop();
    }
}

/// Get-ChatOverlayLineHeight: a faint line's height, 18 for none.
fn line_height(m: &dyn Measure) -> f64 {
    let h = m.size("+0 more", FAINT, None, 0).1;
    if h > 0.0 { h } else { 18.0 }
}

/// Add-ChatOverlayGauge: a bar a window, 4 tall and 2 apart, the letters
/// at the left when `letter`.
/// A provider's usage as a row the chip and the card take: its key, the
/// usage kind, and the usage itself.
pub fn usage_row(u: &Value) -> Value {
    let who = s(u, "provider");
    json!({ "key": format!("usage:{}", who.to_lowercase()), "kind": "usage", "provider": who, "usage": u })
}

/// The time bar's height (draw_gauge): a thin flat line over the 4-unit
/// bars, as Character view's EXP line is over its health bar.
const TIME_H: f64 = 2.0;

/// A gauge's bars' height: `n` windows' 4-unit bars and the time bar
/// when `time`, 2 apart.
fn bars_h(n: usize, time: bool) -> f64 {
    let h = 6.0 * n as f64 + if time { TIME_H + 2.0 } else { 0.0 };
    (h - 2.0).max(0.0)
}

/// The one gauge the panel shows: of the provider nearest its limit
/// (`all`, in model::usage_order), as the desk device shows one. The others
/// are on its card alone, which its row takes them to (`others`). It is as
/// tall as the tallest of them, so another provider's coming first moves no
/// tile. None with no usage.
fn one_gauge(all: &[&Value], now: i64, m: &dyn Measure) -> Option<Block> {
    let letter = all.len() > 1;
    let (first, rest) = all.split_first()?;
    let mut b = gauge(first, letter, now, m);
    if let What::Gauge { usage, .. } = &mut b.what
        && !rest.is_empty()
    {
        usage["others"] = json!(rest);
    }
    b.h = rest
        .iter()
        .map(|u| gauge(u, letter, now, m).h)
        .fold(b.h, f64::max);
    Some(b)
}

fn gauge(u: &Value, letter: bool, now: i64, m: &dyn Measure) -> Block {
    let who = s(u, "provider");
    let letter = if letter && !who.is_empty() {
        model::gauge_letter(&who)
    } else {
        String::new()
    };
    let lh = if letter.is_empty() {
        0.0
    } else {
        m.size(&letter, LETTER, None, 0).1
    };
    let gone = crate::card::exp_line(u, now).map(|(_, g)| g);
    let bars = bars_h(model::list(u, "windows").len(), gone.is_some());
    let usage = usage_row(u);
    Block {
        what: What::Gauge {
            usage,
            letter,
            lh,
            gone,
        },
        top: 2.0,
        h: bars.max(lh),
        bottom: 2.0,
    }
}

/// Add-ChatOverlayTileRow: a chat's tile, or a Recent line.
fn row(r: &Value, m: &dyn Measure) -> Block {
    if !eq(&s(r, "kind"), "recent") {
        return Block {
            what: What::Tile(r.clone()),
            top: 3.0,
            h: TILE_H,
            bottom: 3.0,
        };
    }
    let (tw, th) = m.size(&s(r, "stateText"), FAINT, None, 0);
    // the dot and its margin and the text: the tallest, and the box's
    // padding over and under
    let inner = th.max(9.0);
    Block {
        what: What::Recent {
            row: r.clone(),
            tw,
            th,
        },
        top: 1.0,
        h: inner + 4.0,
        bottom: 1.0,
    }
}

/// A faint line, 11 units, wrapped to the stack's width when `wrap`.
fn faint(text: &str, wrap: bool, m: &dyn Measure) -> Block {
    let (tw, th) = m.size(text, FAINT, wrap.then(content_width), 0);
    Block {
        what: What::Line {
            text: text.into(),
            wrap,
            tw,
        },
        top: 0.0,
        h: th,
        bottom: 0.0,
    }
}

/// A folder's divider: the name in the faint 11 units, 6 clear over it and 1
/// under, as the "Recent" header has it. The name is cut to the stack's width
/// less a stub of hairline. `bare`: the folder has no chat, and its "+" shows
/// with no pointer on it.
fn divider(name: &str, group: &str, bare: bool, needs: bool, m: &dyn Measure) -> Block {
    let (tw, th) = m.size(name, FAINT, None, 0);
    Block {
        what: What::Divider {
            name: name.into(),
            tw: tw.min(content_width() - DIVIDER_STUB - DIVIDER_GAP),
            group: group.into(),
            bare,
            needs,
        },
        top: 6.0,
        h: th,
        bottom: 1.0,
    }
}

/// A divider's hairline shows at least this long past its name, and starts
/// this far from it.
const DIVIDER_STUB: f64 = 12.0;
const DIVIDER_GAP: f64 = 6.0;
/// A divider's "+" at its right end: its size, how far the hairline stops
/// short of it, and the width that takes the click, a mark that small being
/// little to hit.
const DIVIDER_PLUS: f64 = 9.0;
const DIVIDER_PLUS_GAP: f64 = 4.0;
const DIVIDER_PLUS_HIT: f64 = 18.0;

/// The panel at `inp`: its stack laid out, cut to the cap, and drawn.
pub fn build(inp: &Input, m: &dyn Measure) -> Built {
    let snap = inp.snap;
    let mut st = Stack {
        blocks: Vec::new(),
        cap: inp.cap.filter(|c| c.is_finite() && *c > 0.0),
    };
    let gauge = one_gauge(&model::usage_order(snap), inp.now_ms, m);
    let line = line_height(m);
    if inp.collapsed {
        let marks = model::compact_marks(snap);
        // nothing to count: the words, `no chats open`, as before
        let (what, h) = if marks.is_empty() {
            let (dot, text) = model::compact(snap);
            let th = m
                .size(&text, Font::new(12.0), Some(content_width() - 15.0), 0)
                .1;
            (What::Dot { dot, text, th }, th.max(13.0))
        } else {
            let lines = marks.len().div_ceil(SUMMARY_COLS);
            (What::Marks(marks), lines as f64 * SUMMARY_LINE)
        };
        let bottom = if gauge.is_none() { 0.0 } else { 3.0 };
        st.push(Block {
            what,
            top: 0.0,
            h,
            bottom,
        });
        if let Some(g) = gauge {
            st.push(g);
        }
        return draw(inp, &st, line);
    }
    if let Some(g) = gauge {
        st.push(g);
        st.push(Block {
            what: What::Rule,
            top: 6.0,
            h: 1.0,
            bottom: 4.0,
        });
    }
    // the chats by folder, a divider over each folder; which of them are
    // drawn, and which left to the "+N more" line, goes by hud::keep_order
    let groups = hud::folder_groups(snap);
    let rows = hud::keep_order(snap, &groups);
    let mut shown = rows.len().min(usize::try_from(inp.max_rows).unwrap_or(0));
    let base = st.blocks.len();
    // cut to the cap, one row at least: a row less while they, their
    // folders' dividers and the "+N more" line do not fit
    loop {
        st.blocks.truncate(base);
        for g in &groups {
            let mut take = g
                .rows
                .iter()
                .filter(|r| hud::kept(&rows[..shown], r))
                .peekable();
            if take.peek().is_some() {
                // of all the folder's chats, those cut here too
                let needs = model::most_urgent(&g.rows).is_some();
                st.push(divider(&g.name, &hud::new_key(&g.key), false, needs, m));
            }
            for r in take {
                st.push(row(r, m));
            }
        }
        if rows.len() > shown {
            st.push(faint(&model::more_line(&rows[shown..]), true, m));
        }
        if shown <= 1 || st.fits(0.0) {
            break;
        }
        shown -= 1;
    }
    if rows.is_empty() {
        st.push(faint("no chats open", false, m));
    }
    // a folder with a window and no chat is a divider alone, a header with
    // nothing under it; it shows when it fits, so it never crowds a chat out
    for g in groups.iter().filter(|g| g.rows.is_empty()) {
        let d = divider(&g.name, &hud::new_key(&g.key), true, false, m);
        if st.fits(d.tall()) {
            st.push(d);
        }
    }
    // Recent: the snapshot's recent, then recentMore, overlay.recent of
    // them, as many as fit; none, and the header goes too
    let mut recent = model::list(snap, "recent");
    recent.extend(model::list(snap, "recentMore"));
    recent.truncate(usize::try_from(inp.recent).unwrap_or(0));
    if !recent.is_empty() {
        let mut head = faint("Recent", false, m);
        head.top = 6.0;
        head.bottom = 1.0;
        st.push(head);
        for r in &recent {
            st.push(row(r, m));
        }
        let mut k = recent.len();
        while k > 0 && !st.fits(0.0) {
            st.pop();
            k -= 1;
        }
        if k == 0 {
            st.pop();
        }
    }
    draw(inp, &st, line)
}

/// The swipe that has hold of `what`, a chat's tile or a Recent line.
fn swiped<'a>(inp: &'a Input, what: &What) -> Option<&'a Swipe> {
    let (What::Tile(row) | What::Recent { row, .. }) = what else {
        return None;
    };
    inp.swipe.as_ref().filter(|w| eq(&w.key, &s(row, "key")))
}

/// A row drawn where its swipe has slid it: the ground it uncovers
/// (hud::swipe_ground) over its slot, then the row on an opaque backing -
/// `ext` wide, `radius` round - so the ground does not show through its
/// wash, and shifted by the slide. Out of sight once the slot is closing.
/// All of it is cut to the slot, so a row slid aside never lies over the
/// frame's edge and padding or past the window; the unread dot on a tile's
/// corner reaches OVERHANG over its top, and keeps it.
fn swipe_row(
    d: &mut Draw,
    inp: &Input,
    sw: &Swipe,
    slot: [f64; 4],
    (ext, radius): (f64, f64),
    row: impl FnOnce(&mut Draw),
) {
    let look = inp.look;
    let ground = hud::Ground {
        slot,
        pull: sw.pull,
        slid: sw.slid,
        kill: swipe_kill(),
        refused: sw.refused,
        shut: sw.shut,
        split: !sw.out,
        kept: sw.kept,
        grey: look.argb("idle"),
    };
    let from = d.prims.len();
    hud::swipe_ground(d, &ground);
    if sw.shut <= 0.0 {
        let mut r = Draw::new(inp.opacity);
        let backing = 0xFF00_0000 | (look.argb("frame") & 0x00FF_FFFF);
        r.add(scene::rect(
            slot[0], slot[1], ext, slot[3], radius, backing, 0, 0.0,
        ));
        row(&mut r);
        for p in &mut r.prims {
            p.x += sw.slid as f32;
        }
        d.prims.extend(r.prims);
    }
    let [x, y, w, h] = slot;
    let open = h * (1.0 - sw.shut.clamp(0.0, 1.0));
    scene::cut(&mut d.prims[from..], (x, y - OVERHANG, w, open + OVERHANG));
}

/// A press anywhere on a row's slot: a tile or a Recent line begins its
/// swipe (App::panel_hit) with the chip up over it or not. A row held open
/// has the click on its red block over that, `bin:<key>` (the arrow while
/// its bin is locked), and on its grey one, `more:<key>`.
fn row_hit(d: &mut Draw, row: &Value, at: [f64; 4], sw: Option<&Swipe>) {
    let key = s(row, "key");
    if key.is_empty() {
        return;
    }
    let [x, y, w, h] = at;
    d.add(scene::hit(
        &format!("row:{key}"),
        x,
        y,
        w,
        h,
        0.0,
        scene::ARROW,
        0,
    ));
    if let Some(sw) = sw.filter(|w| w.open && w.shut <= 0.0) {
        let [x, y, w, h] = bin_rect(at, sw.slid);
        let cursor = if sw.refused {
            scene::ARROW
        } else {
            scene::HAND
        };
        d.add(scene::hit(
            &format!("bin:{key}"),
            x,
            y,
            w,
            h,
            0.0,
            cursor,
            0,
        ));
        let [x, y, w, h] = more_rect(at, sw.slid);
        d.add(scene::hit(
            &format!("more:{key}"),
            x,
            y,
            w,
            h,
            0.0,
            scene::HAND,
            0,
        ));
    }
}

/// The panel's frame, `w` x `h` units: the look's ground and its outer
/// `line`, and a double look's second line, 3 in from the frame's own
/// (New-ChatOverlayDecor). The side card draws it too (aside::build), its
/// line the warn colour for a warn line.
pub(crate) fn frame(d: &mut Draw, look: &Look, w: f64, h: f64, line: u32) {
    d.border(0.0, 0.0, w, h, RADIUS, look.argb("frame"), line, EDGE);
    if look.double {
        let mut p = scene::rect(3.0, 3.0, w - 6.0, h - 6.0, RADIUS - 3.0 + 0.5, 0, line, 1.0);
        p.opacity = 0.45;
        d.add(p);
    }
}

/// Every item drawn where the stack puts it, over the frame.
fn draw(inp: &Input, st: &Stack, line: f64) -> Built {
    let look = inp.look;
    let w = width();
    // a divider pulled: its slot is in the list's band, which is as tall as
    // the stack, and one slot more when the group slides down - the panel
    // grows by it, to the cap
    let pull = inp.pull.as_ref().filter(|p| p.slid > 0.0);
    let pulled = pull.and_then(|p| {
        st.blocks
            .iter()
            .position(|b| matches!(&b.what, What::Divider { group, .. } if *group == p.group))
    });
    let pull = pull.filter(|_| pulled.is_some());
    let first_div = st
        .blocks
        .iter()
        .position(|b| matches!(b.what, What::Divider { .. }));
    let grow = pull.map_or(0.0, |p| if p.up { 0.0 } else { p.slid.round() });
    let list_end = TOP + st.height() + grow;
    let (mut band_top, mut gap_y) = (TOP, 0.0);
    let mut h = (st.height() + grow + CHROME).ceil();
    if let Some(cap) = st.cap {
        h = h.min(cap.ceil());
    }
    let mut d = Draw::new(inp.opacity);
    frame(&mut d, look, w, h, look.argb("trim"));
    // a press anywhere moves it (Invoke-ChatOverlayDrag)
    d.add(scene::hit(
        "frame",
        0.0,
        0.0,
        w,
        h,
        RADIUS + 0.5,
        scene::ARROW,
        0,
    ));
    let mut items = Vec::new();
    let (mut rows, mut recent, mut recent_sum) = (0, 0, 0.0);
    let mut y = TOP;
    for (i, b) in st.blocks.iter().enumerate() {
        let top = (y + b.top).round();
        let (from, n_items) = (d.prims.len(), items.len());
        if Some(i) == first_div {
            band_top = y;
        }
        // a row swiped out closes up: what is under it comes up as it does
        let sw = swiped(inp, &b.what);
        y += b.tall() * (1.0 - sw.map_or(0.0, |w| w.shut.clamp(0.0, 1.0)));
        // a pulled divider: the slot opens just under it, the group and all
        // below it slid down, or it and all above it in the list slid up
        let off = match (pull, pulled) {
            (Some(p), Some(pi)) if i == pi => {
                gap_y = if p.up { y - p.slid.round() } else { y };
                if p.up { -p.slid.round() } else { 0.0 }
            }
            (Some(p), Some(pi)) if p.up && first_div.is_some_and(|f| (f..pi).contains(&i)) => {
                -p.slid.round()
            }
            (Some(p), Some(pi)) if !p.up && i > pi => p.slid.round(),
            _ => 0.0,
        };
        let at = [X0, top, content_width(), b.h];
        match &b.what {
            What::Gauge {
                usage,
                letter,
                lh,
                gone,
            } => {
                let (now, pulse) = (inp.now_ms, inp.pulse);
                draw_gauge(
                    &mut d, look, usage, letter, *lh, *gone, top, b.h, now, pulse,
                );
                // a click on it asks for usage now (App::panel_hit): the
                // block's margins too, a 4-unit bar being little to hit
                d.add(scene::hit(
                    &s(usage, "key"),
                    X0,
                    top - b.top,
                    content_width(),
                    b.tall(),
                    0.0,
                    scene::HAND,
                    0,
                ));
                items.push(Item {
                    key: s(usage, "key"),
                    row: usage.clone(),
                    rect: at,
                    tile: None,
                    tip: String::new(),
                });
            }
            What::Rule => d.add(scene::rect(
                X0,
                top,
                content_width(),
                1.0,
                0.0,
                look.argb("edge"),
                0,
                0.0,
            )),
            What::Tile(row) => {
                let spin = spin_of(inp, row);
                match sw {
                    Some(sw) => swipe_row(&mut d, inp, sw, at, (tile_width(), 6.75), |r| {
                        draw_tile(r, look, row, top, inp.now_ms, spin, inp.still);
                    }),
                    None => draw_tile(&mut d, look, row, top, inp.now_ms, spin, inp.still),
                }
                row_hit(&mut d, row, at, sw);
                rows += 1;
                let tile = Some([X0, top, tile_width(), TILE_H]);
                items.push(Item {
                    key: s(row, "key"),
                    row: row.clone(),
                    rect: at,
                    tile,
                    tip: String::new(),
                });
            }
            What::Recent { row, tw, th } => {
                let spin = spin_of(inp, row);
                match sw {
                    Some(sw) => swipe_row(&mut d, inp, sw, at, (content_width(), 0.0), |r| {
                        draw_recent(r, look, row, top, *tw, *th, spin);
                    }),
                    None => draw_recent(&mut d, look, row, top, *tw, *th, spin),
                }
                row_hit(&mut d, row, at, sw);
                recent += 1;
                recent_sum += b.tall();
                // the dot's inset, the dot and its gap, the text, and the
                // box's right padding
                let tile = Some([X0, top, 26.0 + tw, b.h]);
                items.push(Item {
                    key: s(row, "key"),
                    row: row.clone(),
                    rect: at,
                    tile,
                    tip: String::new(),
                });
            }
            What::Line { text, wrap, tw } => {
                let tw = if *wrap {
                    content_width()
                } else {
                    tw.min(content_width())
                };
                d.add(scene::text(
                    X0,
                    top,
                    tw,
                    b.h,
                    text,
                    look.argb("faint"),
                    FAINT,
                    *wrap,
                    0,
                    0,
                ));
            }
            What::Divider {
                name,
                tw,
                group,
                bare,
                needs,
            } => {
                // a press on it begins a pull (App::panel_hit), the margins
                // too, a hairline being little to hit; let go unmoved, a
                // title with a chat that needs the user opens the next one
                let cursor = if *needs { scene::HAND } else { scene::ARROW };
                d.add(scene::hit(
                    &format!("div:{group}"),
                    X0,
                    top - b.top,
                    content_width(),
                    b.tall(),
                    0.0,
                    cursor,
                    0,
                ));
                d.add(scene::text(
                    X0,
                    top,
                    *tw,
                    b.h,
                    name,
                    look.argb("faint"),
                    FAINT,
                    false,
                    0,
                    0,
                ));
                // the hairline runs from the name to the panel's edge, at
                // the name's middle
                let (x, mid) = (X0 + tw + DIVIDER_GAP, top + (b.h / 2.0).floor());
                let mut end = X0 + content_width();
                // its "+": with the pointer on the divider, on a folder with
                // no chat always, and the wheel in its place while the open
                // it asked for runs. None while a divider is pulled: the
                // slot has one
                let turn = inp
                    .opening
                    .filter(|(key, _)| key == group)
                    .map(|(_, turn)| turn);
                let over = inp.over == Some(group.as_str());
                if pulled.is_none() && (*bare || over || turn.is_some()) {
                    let block = [top - b.top, b.tall()];
                    draw_plus(&mut d, look, group, (end, mid), block, turn);
                    end -= DIVIDER_PLUS + DIVIDER_PLUS_GAP;
                }
                if end > x {
                    d.add(scene::rect(
                        x,
                        mid,
                        end - x,
                        1.0,
                        0.0,
                        look.argb("edge"),
                        0,
                        0.0,
                    ));
                }
            }
            What::Marks(marks) => {
                let cell = (content_width() / SUMMARY_COLS as f64).floor();
                let inset = SUMMARY_MARK + 3.0;
                for (at, (mark, color, n)) in marks.iter().enumerate() {
                    let x = X0 + (at % SUMMARY_COLS) as f64 * cell;
                    let y = top + (at / SUMMARY_COLS) as f64 * SUMMARY_LINE;
                    let c = look.argb(color);
                    let dy = ((SUMMARY_LINE - SUMMARY_MARK) / 2.0).floor();
                    d.add_opt(scene::mark(mark, x, y + dy, SUMMARY_MARK, c));
                    d.add(scene::text(
                        x + inset,
                        y,
                        cell - inset,
                        SUMMARY_LINE,
                        &n.to_string(),
                        c,
                        Font::new(12.0),
                        false,
                        0,
                        0,
                    ));
                }
                // the marks' words are its tooltip, and a still click is the
                // next chat that needs you (App::panel_hit)
                d.add(scene::hit(
                    "summary",
                    X0,
                    top,
                    content_width(),
                    b.h,
                    0.0,
                    scene::HAND,
                    0,
                ));
            }
            What::Dot { dot, text, th } => {
                d.add(scene::rect(
                    X0,
                    top + 5.0,
                    8.0,
                    8.0,
                    4.0,
                    look.argb(dot),
                    0,
                    0.0,
                ));
                let tw = content_width() - 15.0;
                d.add(scene::text(
                    X0 + 15.0,
                    top,
                    tw,
                    *th,
                    text,
                    look.argb("text"),
                    Font::new(12.0),
                    true,
                    0,
                    0,
                ));
            }
        }
        if off != 0.0 {
            shift_y(&mut d.prims[from..], off);
            scene::cut(
                &mut d.prims[from..],
                (0.0, band_top, w, list_end - band_top),
            );
            for it in &mut items[n_items..] {
                it.rect[1] += off;
                if let Some(t) = it.tile.as_mut() {
                    t[1] += off;
                }
            }
        }
    }
    if let (Some(p), Some(_)) = (pull, pulled) {
        draw_pull(&mut d, inp, p, (gap_y, band_top, list_end));
    }
    // a key or none: a row without one is drawn and never matched
    items.retain(|i| !i.key.is_empty());
    Built {
        prims: d.prims,
        width: w,
        height: h,
        items,
        rows,
        recent,
        row_h: if rows > 0 { TILE_H + 6.0 } else { 0.0 },
        recent_h: if recent > 0 {
            recent_sum / recent as f64
        } else {
            line + 6.0
        },
        line,
        mascot: None,
        mascot_at: None,
    }
}

/// `prims` moved `dy` units down, their boxes (scene::cut) with them.
fn shift_y(prims: &mut [Prim], dy: f64) {
    for p in prims {
        p.y += dy as f32;
        if p.boxed {
            p.by += dy as f32;
        }
    }
}

/// A divider's "+", its right end at `end` and its middle on the hairline at
/// `mid`, and the hit `plus:<group>` over it (App::plus_click), as tall as
/// the divider's block (its top and height); or the open wheel at `turn`.
fn draw_plus(
    d: &mut Draw,
    look: &Look,
    group: &str,
    (end, mid): (f64, f64),
    [top, h]: [f64; 2],
    turn: Option<f64>,
) {
    let (ink, half) = (look.argb("faint"), (DIVIDER_PLUS / 2.0).floor());
    if let Some(turn) = turn {
        wheel(d, end - half - 0.5, mid + 0.5, half, turn, ink);
        return;
    }
    for [x, y, w, h] in [
        [end - DIVIDER_PLUS, mid, DIVIDER_PLUS, 1.0],
        [end - half - 1.0, mid - half, 1.0, DIVIDER_PLUS],
    ] {
        d.add(scene::rect(x, y, w, h, 0.0, ink, 0, 0.0));
    }
    d.add(scene::hit(
        &format!("plus:{group}"),
        end - DIVIDER_PLUS_HIT,
        top,
        DIVIDER_PLUS_HIT,
        h,
        0.0,
        scene::HAND,
        0,
    ));
}

/// The slot a pulled divider has opened, from `gap_y` down `slid` units, in
/// the list's band (`band_top` to `band_end`): the grey (hud::pull_ground)
/// with the "+" - or the open wheel, while the open it asked for runs - and,
/// held open, the hit `new:<group>` that takes the click (App::panel_hit; the
/// arrow while locked). What the band cuts, a first divider pulled up past the
/// top of it, is not drawn nor hit.
fn draw_pull(d: &mut Draw, inp: &Input, p: &Pull, (gap_y, band_top, band_end): (f64, f64, f64)) {
    let (top, bottom) = (gap_y.max(band_top), (gap_y + p.slid.round()).min(band_end));
    if bottom <= top {
        return;
    }
    let rect = [X0, top, content_width(), bottom - top];
    let turn = inp
        .opening
        .filter(|(key, _)| *key == p.group)
        .map(|(_, turn)| turn);
    hud::pull_ground(d, rect, inp.look.argb("idle"), p.refused, turn.is_none());
    if let Some(turn) = turn {
        let (cx, cy) = (X0 + content_width() / 2.0, top + (bottom - top) / 2.0);
        let from = d.prims.len();
        wheel(d, cx, cy, 6.0, turn, 0xFF00_0000);
        scene::cut(&mut d.prims[from..], (rect[0], rect[1], rect[2], rect[3]));
    }
    if p.open {
        let cursor = if p.refused { scene::ARROW } else { scene::HAND };
        d.add(scene::hit(
            &p.group, rect[0], rect[1], rect[2], rect[3], 0.0, cursor, 0,
        ));
    }
}

/// The wheel's turn for `row` when it is the row being opened.
fn spin_of(inp: &Input, row: &Value) -> Option<f64> {
    inp.opening
        .filter(|(key, _)| !key.is_empty() && *key == s(row, "key"))
        .map(|(_, turn)| turn)
}

/// The opening wheel round (cx, cy), in the row's colour.
fn wheel(d: &mut Draw, cx: f64, cy: f64, r: f64, turn: f64, c: u32) {
    d.add_opt(scene::path(
        &art::Shape::spinner(cx, cy, r, turn),
        0,
        c,
        art::MARK_STROKE,
        true,
        true,
    ));
}

/// A shape at (x, y), stroked round, as the panel's glyphs are.
fn glyph(d: &mut Draw, shape: &art::Shape, x: f64, y: f64, fill: u32, stroke: u32, sw: f64) {
    d.add_opt(scene::path(
        &shape.xf(Xf::at(x, y)),
        fill,
        stroke,
        sw,
        true,
        true,
    ));
}

/// A chat's running agents under its tile's icon, centred on `cx`: a dot
/// each, then one for each command, past three a "+" after them. An
/// agent's is daemons::breathing, a command's may be daemons::hollow.
fn agent_dots(
    d: &mut Draw,
    (cx, cy): (f64, f64),
    list: &[bool],
    color: u32,
    now_ms: i64,
    still: bool,
) {
    const R: f64 = 1.5;
    // a hollow one a little larger, so its middle shows
    const RING: f64 = 2.0;
    const PITCH: f64 = 5.0;
    let n = list.len();
    let dots = n.min(3);
    let marks = if n > dots { dots + 1 } else { dots };
    let at = |i: usize| cx + (i as f64 - (marks as f64 - 1.0) / 2.0) * PITCH;
    for (i, &agent) in list[..dots].iter().enumerate() {
        // shapes, as a rectangle this small is put on whole pixels and no two
        // come out the same size
        let (r, fill, edge) = if daemons::hollow(agent, still) {
            (RING - 0.5, 0, color)
        } else {
            (R, color, 0)
        };
        let dot = scene::path(
            &art::Shape::circle(at(i), cy, r),
            fill,
            edge,
            1.0,
            false,
            true,
        );
        d.add_opt(dot.map(|p| daemons::breathing(p, agent, now_ms, still)));
    }
    if n > dots {
        // both strokes on whole pixels, or it blurs into one more dot
        let (x, y) = (at(dots).floor() + 0.5, cy.floor() + 0.5);
        let (l, r, t, b) = (x - 1.5, x + 1.5, y - 1.5, y + 1.5);
        let plus = art::Shape::parse(&format!("M{l},{y} H{r} M{x},{t} V{b}"));
        d.add_opt(scene::path(&plus, 0, color, 1.0, false, true));
    }
}

/// New-ChatOverlayTile: the box in the state's colour - washed in, dashed
/// for a queued job - the mark, the clock over its ghosts, and the unread
/// dot on the top right corner. `spin`: the row is being opened, its mark
/// a wheel at that turn. `still`: animations are off.
fn draw_tile(
    d: &mut Draw,
    look: &Look,
    row: &Value,
    top: f64,
    now_ms: i64,
    spin: Option<f64>,
    still: bool,
) {
    let x = X0;
    let w = tile_width();
    let st = s(row, "status");
    let c = look.argb(&st);
    // a WPF Rectangle strokes its edge's middle, half the stroke in
    if eq(&st, "queued") {
        let wash = look.tile_wash(&st);
        if wash >> 24 != 0 {
            d.add(scene::rect(
                x + 0.75,
                top + 0.75,
                w - 1.5,
                TILE_H - 1.5,
                6.0,
                wash,
                0,
                0.0,
            ));
        }
        let dash = art::dashed_rrect(x + 0.75, top + 0.75, w - 1.5, TILE_H - 1.5, 6.0, 3.0, 2.25);
        d.add_opt(scene::path(&dash, 0, c, 1.5, false, false));
    } else {
        d.add(scene::rect(
            x,
            top,
            w,
            TILE_H,
            6.75,
            look.tile_wash(&st),
            c,
            1.5,
        ));
    }
    let (mx, my) = (x + TILE_IN, top + (TILE_H - MARK_BOX.1) / 2.0);
    if let Some(turn) = spin {
        let r = MARK_BOX.1 / 2.0 - art::MARK_STROKE / 2.0;
        wheel(d, mx + MARK_BOX.0 / 2.0, my + MARK_BOX.1 / 2.0, r, turn, c);
    } else if model::row_task(row) {
        let (spanner, sw) = art::spanner();
        glyph(d, &spanner, mx, my, c, c, sw);
    } else {
        let (mark, fill) = art::tile_mark(model::tile_mark(row), eq(&st, "running"));
        glyph(d, &mark, mx, my, 0, c, art::MARK_STROKE);
        if let Some(f) = fill {
            glyph(d, &f, mx, my, c, c, art::MARK_STROKE);
        }
    }
    agent_dots(
        d,
        (mx + MARK_BOX.0 / 2.0, top + TILE_H - 7.5),
        &daemons::marks(row),
        c,
        now_ms,
        still,
    );
    let seg = art::seg_dims();
    let (cx, cy) = (
        mx + MARK_BOX.0 + CLOCK_GAP,
        top + (TILE_H - seg.height) / 2.0,
    );
    let text = model::format_row_clock(&model::row_clock(row), now_ms);
    let at = Xf::at(cx, cy);
    d.add_opt(scene::path(
        &seg.ghost().xf(at),
        look.argb("ghost"),
        0,
        0.0,
        false,
        true,
    ));
    d.add_opt(scene::path(&seg.lit(&text).xf(at), c, 0, 0.0, false, true));
    // the corner's one place: a chat gone quiet takes a hollow ring in it,
    // and the unread dot waits
    let corner = if model::quiet(row).is_some() {
        Some((look.argb("frame"), look.argb("warn"), 2.5))
    } else {
        model::t(row, "unread").then(|| (look.argb("accent"), look.argb("frame"), 2.0))
    };
    if let Some((fill, stroke, sw)) = corner {
        let (ux, uy) = (x + w - 13.0 + 4.5, top - 4.5);
        d.add(scene::rect(ux, uy, 13.0, 13.0, 6.5, fill, stroke, sw));
    }
}

/// A Recent line: a dot in its state's colour, and how long ago, in a box
/// padded 6, 2, 5, 2. `spin`: the line is being opened, its dot a wheel.
fn draw_recent(
    d: &mut Draw,
    look: &Look,
    row: &Value,
    top: f64,
    tw: f64,
    th: f64,
    spin: Option<f64>,
) {
    let inner = th.max(9.0);
    let y = top + 2.0;
    let (dx, dy) = (X0 + 6.0, y + 1.0 + (inner - 9.0) / 2.0);
    let c = look.argb(&s(row, "status"));
    match spin {
        Some(turn) => wheel(d, dx + 4.0, dy + 4.0, 4.0, turn, c),
        None => d.add(scene::rect(dx, dy, 8.0, 8.0, 4.0, c, 0, 0.0)),
    }
    let ago = s(row, "stateText");
    d.add(scene::text(
        X0 + 21.0,
        y + (inner - th) / 2.0,
        tw,
        th,
        &ago,
        look.argb("faint"),
        FAINT,
        false,
        0,
        0,
    ));
}

/// Add-ChatOverlayGauge: a track a window and its fill to its percent -
/// faint gone stale, critical at the limit, else the server's colour -
/// the letters at the left. The fill at `pulse` of its alpha, 1 at rest.
/// Over them, with a reset to count to, the thin time bar: `gone`, the share
/// of the 5h gone (the week's, with no 5h), lit in Character view's EXP colour
/// (card::exp_line), faint gone stale. A window running ahead of its time
/// takes its pace's colour (card::paced).
#[allow(clippy::too_many_arguments)]
fn draw_gauge(
    d: &mut Draw,
    look: &Look,
    row: &Value,
    letter: &str,
    lh: f64,
    gone: Option<f64>,
    top: f64,
    h: f64,
    now: i64,
    pulse: f64,
) {
    let u = model::get(row, "usage").unwrap_or(&Value::Null);
    let stale = model::t(u, "stale");
    let mut x = X0;
    if !letter.is_empty() {
        let c = look.argb(if stale { "faint" } else { "dim" });
        d.add(scene::text(
            X0,
            top + (h - lh) / 2.0,
            15.0,
            lh,
            letter,
            c,
            LETTER,
            false,
            0,
            0,
        ));
        x += 15.0;
    }
    let w = X0 + content_width() - x;
    let ws = model::list(u, "windows");
    let bars = bars_h(ws.len(), gone.is_some());
    let mut y = top + (h - bars) / 2.0;
    if let Some(gone) = gone {
        d.add(scene::rect(
            x,
            y,
            w,
            TIME_H,
            0.0,
            look.argb("track"),
            0,
            0.0,
        ));
        let fw = w * gone.clamp(0.0, 1.0);
        if fw > 0.0 {
            let c = if stale {
                look.argb("faint")
            } else {
                look.hud("hudExp")
            };
            d.add(scene::rect(x, y, fw, TIME_H, 0.0, c, 0, 0.0));
        }
        y += TIME_H + 2.0;
    }
    for win in ws {
        let pct = model::f(win, "percent").clamp(0.0, 100.0);
        d.add(scene::rect(x, y, w, 4.0, 2.0, look.argb("track"), 0, 0.0));
        // Panel view's plain is not "text": the severity's own word, so that
        // normal keeps its colour here
        let pace = crate::card::window_pace(u, win, now);
        let sev = s(win, "severity");
        let name = match crate::card::paced(model::window_tone(stale, win), pace) {
            "text" => sev.as_str(),
            tone => tone,
        };
        let fw = w * pct / 100.0;
        if fw > 0.0 {
            let fill = crate::hud::alpha(look.argb(name), pulse);
            d.add(scene::rect(x, y, fw, 4.0, 2.0, fill, 0, 0.0));
        }
        y += 6.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::look;
    use crate::scene::Fixed;

    const NOW: i64 = 1_760_000_000_000;

    /// A folder's divider under the fixed measure: 6 over, the faint line's
    /// 15, 1 under.
    const DIV: f64 = 22.0;

    fn chat(key: &str, status: &str, at: &str) -> Value {
        json!({ "key": key, "kind": "session", "provider": "claude", "status": status, "where": at,
            "since": NOW - 65_000, "sessionId": "0b5c1a52-7a07-4a51-9b55-1c2a3f4e5d6c", "cwd": "C:/w" })
    }

    fn snap(rows: Vec<Value>) -> Value {
        json!({ "schema": 1, "at": NOW, "header": {}, "counts": { "idle": rows.len() }, "rows": rows })
    }

    fn input<'a>(snap: &'a Value) -> Input<'a> {
        Input {
            snap,
            look: look("dark"),
            collapsed: false,
            max_rows: 8,
            recent: 5,
            cap: None,
            now_ms: NOW,
            opacity: 1.0,
            pulse: 1.0,
            still: true,
            swipe: None,
            opening: None,
            pull: None,
            over: None,
        }
    }

    fn keys(b: &Built) -> Vec<String> {
        b.items.iter().map(|i| i.key.clone()).collect()
    }

    fn texts(b: &Built) -> Vec<String> {
        b.prims
            .iter()
            .filter(|p| p.kind == 1)
            .map(|p| p.text.to_string())
            .collect()
    }

    #[test]
    fn the_panel_is_as_wide_as_a_tile_in_its_frame() {
        assert!((tile_width() - 111.6724).abs() < 1e-3, "{}", tile_width());
        assert_eq!(width(), 136.0);
        assert_eq!(content_width(), 112.0);
        assert_eq!((CHROME, X0, TOP), (36.0, 12.0, 26.0));
    }

    /// The bin's column - its 6 gap and its 20 box - is gone from the tile,
    /// and the panel is as much narrower: 137.6724 and 162 before.
    #[test]
    fn the_panel_is_narrower_by_the_bins_column() {
        assert!((tile_width() + 6.0 + 20.0 - 137.6724).abs() < 1e-3);
        assert_eq!(162.0 - width(), 26.0);
        assert_eq!(162.0 - 138.0, 24.0, "the frame's own is as it was");
    }

    /// A note - the header's, a reload, the said one - is not the panel's:
    /// it is as tall, folded and open, and draws and says the same, with
    /// every one of them there (notes.rs has them).
    #[test]
    fn no_note_changes_the_panels_height() {
        let bare_snap = snap(vec![chat("a", "idle", "window")]);
        // the folded line counts a reload and an ask in its own words
        // (model::compact), so the folded case has the notes alone
        let mut noted = bare_snap.clone();
        noted["header"] = json!({
            "notes": [{ "kind": "memory", "tone": "warn", "text": "memory" }],
            "ask": { "count": 2, "keys": ["k"], "titles": ["One"], "at": NOW - 60_000 },
            "reload": [{ "pid": 7, "id": "x", "window": "w", "text": "why" }]
        });
        let mut noted_folded = bare_snap.clone();
        noted_folded["header"] =
            json!({ "notes": [{ "kind": "memory", "tone": "warn", "text": "memory" }] });
        for collapsed in [false, true] {
            let mut inp = input(&bare_snap);
            inp.collapsed = collapsed;
            let bare = build(&inp, &Fixed);
            inp.snap = if collapsed { &noted_folded } else { &noted };
            let with = build(&inp, &Fixed);
            assert_eq!(with.height, bare.height, "folded {collapsed}");
            assert_eq!(keys(&with), keys(&bare), "folded {collapsed}");
            assert!(
                texts(&with).iter().all(|t| !t.contains("memory")),
                "folded {collapsed}"
            );
            assert!(
                with.prims.iter().all(|p| !p.id.starts_with("tip:")),
                "folded {collapsed}"
            );
        }
    }

    /// No row draws a bin: a tile and a Recent line end where their own
    /// parts do, and nothing of a chat's row lies past the tile's right edge
    /// but the unread dot on its corner.
    #[test]
    fn no_row_draws_a_bin() {
        let mut s = snap(vec![chat("a", "idle", "window")]);
        s["recent"] = json!([{ "key": "r:1", "kind": "recent", "provider": "claude", "status": "recent", "stateText": "2h ago" }]);
        let b = build(&input(&s), &Fixed);
        let (tile, line) = (b.items[0].tile.unwrap(), b.items[1].tile.unwrap());
        assert_eq!(tile[2], tile_width());
        assert!(
            line[2] > 26.0 && line[2] <= content_width(),
            "the dot, its gap, the text and the pad"
        );
        for (rect, name) in [(tile, "tile"), (line, "recent line")] {
            for p in b.prims.iter().filter(|p| {
                p.kind != 3
                    && f64::from(p.y) >= rect[1]
                    && f64::from(p.y + p.h) <= rect[1] + rect[3]
            }) {
                let (right, edge) = (f64::from(p.x + p.w), rect[0] + rect[2]);
                // the frame's own border and the row's box reach to the edge
                assert!(
                    right <= edge + 1e-3 || p.w >= 100.0,
                    "{name}: a prim ends at {right}, past {edge}: {}",
                    p.text
                );
            }
        }
        for i in &b.items {
            assert!(i.rect[2] <= content_width());
        }
    }

    /// The bin of a killed slot's mark: the round-capped path in black.
    fn bins(b: &Built) -> Vec<&Prim> {
        b.prims
            .iter()
            .filter(|p| {
                p.kind == 2
                    && p.boxed
                    && p.cap == 1
                    && p.stroke.red() == 0
                    && p.stroke.green() == 0
                    && p.stroke.blue() == 0
                    && p.stroke.alpha() == 255
            })
            .collect()
    }

    /// The red blocks a killed slot's space is: rects in Gmail's delete red
    /// (hud::BIN_RED).
    fn blocks(b: &Built) -> Vec<&Prim> {
        b.prims
            .iter()
            .filter(|p| {
                p.kind == 0
                    && p.fill.alpha() == 255
                    && (p.fill.red(), p.fill.green(), p.fill.blue()) == (0xE0, 0x6C, 0x60)
            })
            .collect()
    }

    /// The grey blocks a row held open has beside it: square rects in the
    /// look's idle colour.
    fn greys(b: &Built) -> Vec<&Prim> {
        let grey = look("dark").argb("idle");
        b.prims
            .iter()
            .filter(|p| {
                p.kind == 0
                    && p.radius == 0.0
                    && (p.fill.alpha(), p.fill.red(), p.fill.green(), p.fill.blue())
                        == (
                            (grey >> 24) as u8,
                            (grey >> 16) as u8,
                            (grey >> 8) as u8,
                            grey as u8,
                        )
            })
            .collect()
    }

    /// The row menu's dots: a boxed path filled black, with no stroke.
    fn dots(b: &Built) -> Vec<&Prim> {
        b.prims
            .iter()
            .filter(|p| {
                p.kind == 2
                    && p.boxed
                    && p.sw == 0.0
                    && p.stroke.alpha() == 0
                    && (p.fill.red(), p.fill.green(), p.fill.blue(), p.fill.alpha())
                        == (0, 0, 0, 255)
            })
            .collect()
    }

    /// A tile's box, as the swipe slides it: the wash rect of the row's
    /// state, `radius` 6.75, at the tile's left.
    fn tile_box(b: &Built, top: f64) -> Option<f32> {
        b.prims
            .iter()
            .find(|p| p.kind == 0 && p.radius == 6.75 && p.y == top as f32 && p.sw > 0.0)
            .map(|p| p.x)
    }

    fn swipe(key: &str, pull: f64, refused: bool) -> Swipe {
        Swipe {
            key: key.into(),
            pull,
            slid: swipe_slide(pull),
            refused,
            shut: 0.0,
            open: false,
            out: false,
            kept: false,
        }
    }

    /// A row on its way out, deleted unless `kept`.
    fn going_out(key: &str, pull: f64, kept: bool) -> Swipe {
        Swipe {
            out: true,
            kept,
            ..swipe(key, pull, false)
        }
    }

    /// A row held open on the side of `dir`.
    fn held_open(key: &str, dir: f64) -> Swipe {
        Swipe {
            open: true,
            ..swipe(key, dir * swipe_kill(), false)
        }
    }

    /// A tile swiped slides with the pointer and the space it leaves is
    /// split from the first move as a row held open is: the grey block with
    /// the dots beside the row, the red one with the bin outside it once the
    /// grey is full, either way it goes. Only a row on its way out goes over
    /// one red block.
    #[test]
    fn a_swiped_tile_slides_and_its_two_blocks_show_from_the_first_move() {
        let s = snap(vec![
            chat("a", "idle", "window"),
            chat("b", "idle", "window"),
        ]);
        let kill = swipe_kill();
        assert!((kill - 0.45 * 112.0).abs() < 1e-9);
        let slot = [12.0, 29.0 + DIV, 112.0, 36.0];
        let rest = build(&input(&s), &Fixed);
        assert_eq!(tile_box(&rest, 29.0 + DIV), Some(12.0));
        for dir in [1.0, -1.0] {
            for f in [0.1, 0.5, 0.9, 0.999] {
                let mut inp = input(&s);
                inp.swipe = Some(swipe("a", dir * f * kill, false));
                let b = build(&inp, &Fixed);
                assert_eq!(
                    tile_box(&b, 29.0 + DIV),
                    Some(12.0 + (dir * f * kill) as f32),
                    "the tile goes with the pointer, dir {dir}"
                );
                // the grey first, the red outside it once the grey is full
                assert!(greys(&b).len() == 1 && dots(&b).len() == 1, "{dir} {f}");
                let red = usize::from(f * kill > more_w() + 1e-9);
                assert_eq!(blocks(&b).len(), red, "{dir} {f}");
                assert_eq!(bins(&b).len(), red, "{dir} {f}");
                // the other row stays, and the rows' places do not move
                assert_eq!(tile_box(&b, 71.0 + DIV), Some(12.0));
                assert_eq!(b.items[1].rect[1], 71.0 + DIV);
            }
            // at the kill and past it: the red block of one held open
            let mut dead = input(&s);
            let pulled = swipe("a", dir * (kill + 1.0), false);
            dead.swipe = Some(pulled.clone());
            let b = build(&dead, &Fixed);
            let red = blocks(&b);
            assert_eq!(red.len(), 1, "dir {dir}");
            let want = bin_rect(slot, pulled.slid);
            assert_eq!(
                [red[0].x, red[0].y, red[0].w, red[0].h],
                want.map(|v| v as f32),
                "the outer part"
            );
            assert_eq!(bins(&b).len(), 1, "dir {dir}");
            assert_eq!(greys(&b).len(), 1, "dir {dir}");
            assert_eq!(dots(&b).len(), 1, "dir {dir}");
            // on its way out: Gmail's red over the space the row left
            dead.swipe = Some(going_out("a", dir * (kill + 1.0), false));
            let b = build(&dead, &Fixed);
            let red = blocks(&b);
            assert_eq!(red.len(), 1, "dir {dir}");
            // the whole space, not the red block of one held open
            let span = kill + 1.0;
            let want = [
                if dir > 0.0 {
                    slot[0]
                } else {
                    slot[0] + slot[2] - span
                },
                slot[1],
                span,
                slot[3],
            ];
            assert_eq!(
                [red[0].x, red[0].y, red[0].w, red[0].h],
                want.map(|v| v as f32),
                "the space the row left"
            );
            assert_eq!(red[0].radius, 0.0, "square-cornered");
            assert_eq!(bins(&b).len(), 1, "dir {dir}");
            assert!(
                greys(&b).is_empty() && dots(&b).is_empty(),
                "dir {dir}: whole red"
            );
            // back at rest, nothing
            let mut back = input(&s);
            back.swipe = Some(swipe("a", 0.0, false));
            let b = build(&back, &Fixed);
            assert_eq!(b.prims.len(), rest.prims.len() + 1, "only the backing");
        }
    }

    /// A refused tile slides as freely as any, to the pull, and shows the
    /// two blocks from the first move with its red one and bin locked - no
    /// IN USE on the ground.
    #[test]
    fn a_refused_tile_slides_and_shows_its_bin_locked() {
        let s = snap(vec![chat("a", "busy", "vscode")]);
        let kill = swipe_kill();
        assert_eq!(swipe_slide(30.0), 30.0);
        assert_eq!(swipe_slide(-30.0), -30.0);
        assert_eq!(swipe_slide(1e6), content_width());
        assert_eq!(swipe_slide(-1e6), -content_width());
        let mut inp = input(&s);
        inp.swipe = Some(swipe("a", 0.4 * kill, true));
        let b = build(&inp, &Fixed);
        assert!(!texts(&b).iter().any(|t| t == "IN USE") && bins(&b).is_empty());
        assert!(
            greys(&b).len() == 1 && dots(&b).len() == 1,
            "the grey first"
        );
        for dir in [1.0, -1.0] {
            for pull in [kill, 1.4 * kill, 3.0 * kill] {
                inp.swipe = Some(swipe("a", dir * pull, true));
                let b = build(&inp, &Fixed);
                let t = texts(&b);
                assert!(!t.contains(&"IN USE".to_string()), "{t:?}");
                // no red or bin at full strength: the red block dimmed
                assert!(blocks(&b).is_empty() && bins(&b).is_empty(), "{dir} {pull}");
                let dim = b
                    .prims
                    .iter()
                    .filter(|p| {
                        p.kind == 0
                            && p.fill.alpha() < 255
                            && (p.fill.red(), p.fill.green(), p.fill.blue()) == (0xE0, 0x6C, 0x60)
                    })
                    .count();
                assert_eq!(dim, 1, "{dir} {pull}");
                assert!(greys(&b).len() == 1 && dots(&b).len() == 1);
                let x = tile_box(&b, 29.0 + DIV).unwrap();
                assert!(
                    (f64::from(x - 12.0) - dir * pull.min(content_width())).abs() < 1e-3,
                    "the slide is the pull: {x}"
                );
            }
        }
    }

    /// A Recent line swipes as a tile does.
    #[test]
    fn a_swiped_recent_line_slides_and_shows_the_block() {
        let mut s = snap(vec![chat("a", "idle", "window")]);
        s["recent"] = json!([{ "key": "r:1", "kind": "recent", "provider": "claude", "status": "recent", "stateText": "2h ago" }]);
        let rest = build(&input(&s), &Fixed);
        let line = rest.items[1].rect;
        let dot = |b: &Built| {
            b.prims
                .iter()
                .find(|p| p.kind == 0 && p.radius == 4.0 && p.y >= line[1] as f32)
                .map(|p| p.x)
        };
        let at = dot(&rest).unwrap();
        let mut inp = input(&s);
        inp.swipe = Some(swipe("r:1", 30.0, false));
        let b = build(&inp, &Fixed);
        assert_eq!(dot(&b), Some(at + 30.0), "the line slides");
        assert!(
            greys(&b).len() == 1 && dots(&b).len() == 1,
            "from the first move"
        );
        assert!(
            tile_box(&b, 29.0 + DIV) == Some(12.0),
            "the tile above stays"
        );
        inp.swipe = Some(swipe("r:1", -swipe_kill() - 1.0, false));
        let b = build(&inp, &Fixed);
        assert_eq!(bins(&b).len(), 1);
        assert_eq!(blocks(&b).len(), 1);
        assert!(dot(&b).unwrap() < at, "to the left");
    }

    /// A row that went out closes its slot: gone from sight, the rows under
    /// it come up by the share closed, and the window keeps its height.
    #[test]
    fn a_row_swiped_out_closes_up() {
        let s = snap(vec![
            chat("a", "idle", "window"),
            chat("b", "idle", "window"),
        ]);
        let rest = build(&input(&s), &Fixed);
        let mut inp = input(&s);
        let mut sw = going_out("a", content_width(), false);
        sw.shut = 0.5;
        inp.swipe = Some(sw);
        let b = build(&inp, &Fixed);
        assert_eq!(b.items[1].rect[1], 29.0 + DIV + 21.0, "half of 42 closed");
        assert_eq!(b.height, rest.height);
        assert!(
            tile_box(&b, 29.0 + DIV).is_none(),
            "the row is out of sight"
        );
        let red = blocks(&b);
        assert_eq!(red.len(), 1);
        assert_eq!(
            [red[0].x, red[0].y, red[0].w, red[0].h],
            [12.0, (29.0 + DIV) as f32, 112.0, 18.0],
            "the block half shut"
        );
        assert!(bins(&b).is_empty(), "no mark in a closing slot");
        let mut sw = going_out("a", content_width(), false);
        sw.shut = 1.0;
        inp.swipe = Some(sw);
        let b = build(&inp, &Fixed);
        assert_eq!(b.items[1].rect[1], 29.0 + DIV);
    }

    /// A swipe of a key the panel does not show touches nothing.
    #[test]
    fn a_swipe_of_a_row_not_shown_changes_nothing() {
        let s = snap(vec![chat("a", "idle", "window")]);
        let rest = build(&input(&s), &Fixed);
        let mut inp = input(&s);
        inp.swipe = Some(swipe("zz", 99.0, false));
        let b = build(&inp, &Fixed);
        assert_eq!(b.prims.len(), rest.prims.len());
        for (i, (x, y)) in b.prims.iter().zip(&rest.prims).enumerate() {
            // by their words: a Prim's image never equals itself
            assert_eq!(format!("{x:?}"), format!("{y:?}"), "prim {i}");
        }
    }

    const LINE: &str = "r:1";

    /// Two chats and a Recent line.
    fn with_line() -> Value {
        let mut s = snap(vec![
            chat("a", "idle", "window"),
            chat("b", "busy", "vscode"),
        ]);
        s["recent"] = json!([{ "key": LINE, "kind": "recent", "provider": "claude", "status": "recent", "stateText": "2h ago" }]);
        s
    }

    fn item<'a>(b: &'a Built, key: &str) -> &'a Item {
        b.items.iter().find(|i| i.key == key).unwrap()
    }

    /// A tile and a Recent line each take a press anywhere on their slot as
    /// `row:<key>` (App::panel_hit), swiped or not.
    #[test]
    fn the_panel_gives_each_row_a_hit() {
        let s = with_line();
        let hits = |b: &Built| -> Vec<(String, [f32; 4])> {
            b.prims
                .iter()
                .filter(|p| p.kind == 3 && p.id.starts_with("row:"))
                .map(|p| (p.id.to_string(), [p.x, p.y, p.w, p.h]))
                .collect()
        };
        let mut inp = input(&s);
        let b = build(&inp, &Fixed);
        let h = hits(&b);
        let ids: Vec<_> = h.iter().map(|h| h.0.as_str()).collect();
        assert_eq!(ids, ["row:a", "row:b", "row:r:1"]);
        for (id, rect) in &h {
            let key = id.strip_prefix("row:").unwrap();
            assert_eq!(
                *rect,
                item(&b, key).rect.map(|v| v as f32),
                "{id}: its slot"
            );
        }
        // over the frame's own hit, which moves the panel
        let at = |id: &str| b.prims.iter().position(|p| &*p.id == id).unwrap();
        assert!(at("row:a") > at("frame"));
        inp.swipe = Some(swipe("a", 30.0, false));
        assert_eq!(hits(&build(&inp, &Fixed)).len(), 3, "swiped, still there");
    }

    /// A row held open takes the click on its red block as `bin:<key>` and on
    /// its grey one as `more:<key>`, over its own `row:<key>`; one still
    /// pulled by the pointer, closing, at rest or going out does not. A
    /// locked bin has the arrow, not the hand.
    #[test]
    fn an_open_row_has_hits_on_its_red_and_grey_blocks() {
        let s = with_line();
        let rest = build(&input(&s), &Fixed);
        let hits = |b: &Built, what: &str| -> Vec<(String, [f32; 4], i32)> {
            b.prims
                .iter()
                .filter(|p| p.kind == 3 && p.id.starts_with(what))
                .map(|p| (p.id.to_string(), [p.x, p.y, p.w, p.h], p.cursor))
                .collect()
        };
        assert!(hits(&rest, "bin:").is_empty() && hits(&rest, "more:").is_empty());
        for key in ["a", "b", LINE] {
            let slot = item(&rest, key).rect;
            let refused = key == "b";
            for dir in [1.0, -1.0] {
                let mut inp = input(&s);
                inp.swipe = Some(Swipe {
                    refused,
                    ..held_open(key, dir)
                });
                let b = build(&inp, &Fixed);
                let (bin, more) = (hits(&b, "bin:"), hits(&b, "more:"));
                assert_eq!((bin.len(), more.len()), (1, 1), "{key} {dir}");
                assert_eq!(bin[0].0, format!("bin:{key}"));
                assert_eq!(more[0].0, format!("more:{key}"));
                let (red, grey) = (
                    bin_rect(slot, dir * swipe_kill()),
                    more_rect(slot, dir * swipe_kill()),
                );
                assert_eq!(bin[0].1, red.map(|v| v as f32), "{key} {dir}: the red");
                assert_eq!(more[0].1, grey.map(|v| v as f32), "{key} {dir}: the grey");
                assert!((red[2] - more_w()).abs() < 1e-9 && (grey[2] - more_w()).abs() < 1e-9);
                assert_eq!(
                    bin[0].2,
                    if refused { scene::ARROW } else { scene::HAND },
                    "{key} {dir}"
                );
                assert_eq!(more[0].2, scene::HAND, "{key} {dir}");
                let at = |id: &str| b.prims.iter().position(|p| &*p.id == id).unwrap();
                assert!(at(&format!("bin:{key}")) > at(&format!("row:{key}")));
                assert!(at(&format!("more:{key}")) > at(&format!("row:{key}")));
                // not while pulled, nor once going out
                inp.swipe = Some(swipe(key, dir * (swipe_kill() + 5.0), false));
                let b = build(&inp, &Fixed);
                assert!(hits(&b, "bin:").is_empty() && hits(&b, "more:").is_empty());
                let mut out = held_open(key, dir);
                out.shut = 0.3;
                inp.swipe = Some(out);
                let b = build(&inp, &Fixed);
                assert!(hits(&b, "bin:").is_empty() && hits(&b, "more:").is_empty());
            }
        }
        // the red block is the outer half of the space the row left, the grey
        // the inner
        let slot = [12.0, 29.0, 112.0, 36.0];
        let kill = swipe_kill();
        assert!((more_w() - 25.2).abs() < 1e-9);
        let near = |a: [f64; 4], b: [f64; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
        assert!(near(bin_rect(slot, kill), [12.0, 29.0, 25.2, 36.0]));
        assert!(near(bin_rect(slot, -kill), [98.8, 29.0, 25.2, 36.0]));
        assert!(near(more_rect(slot, kill), [37.2, 29.0, 25.2, 36.0]));
        assert!(near(more_rect(slot, -kill), [73.6, 29.0, 25.2, 36.0]));
        assert!((bin_rect(slot, 1e3)[2] - 86.8).abs() < 1e-9);
        assert_eq!(more_rect(slot, 1e3)[2], more_w());
        assert_eq!(bin_rect(slot, 10.0)[2], 0.0, "short of the grey, no red");
        assert_eq!(more_rect(slot, 10.0)[2], 10.0);
    }

    /// A row let go open shows two blocks side by side: the red outermost
    /// with the bin centred in it, the grey beside the row with the dots
    /// centred in it. A refused row's red and bin are dimmed (hud::LOCKED);
    /// no IN USE; the dots are at full ink. Tile and Recent line, both ways.
    #[test]
    fn an_open_row_shows_a_red_and_a_grey_block() {
        let s = with_line();
        let rest = build(&input(&s), &Fixed);
        // the glyph's own box (art::boxed: its stroke's reach and a unit more,
        // on whole units), not the cut one, which is the block itself
        let mid = |p: &Prim| {
            (
                f64::from(p.x) + f64::from(p.w) / 2.0,
                f64::from(p.y) + f64::from(p.h) / 2.0,
            )
        };
        let dim = (255.0 * 0.4_f64).round() as u8;
        for key in ["a", "b", LINE] {
            let slot = item(&rest, key).rect;
            let refused = key == "b";
            let strength = if refused { dim } else { 255 };
            for dir in [1.0, -1.0] {
                let mut inp = input(&s);
                inp.swipe = Some(Swipe {
                    refused,
                    ..held_open(key, dir)
                });
                let b = build(&inp, &Fixed);
                let what = format!("{key} {dir}");
                let (red, grey) = (
                    bin_rect(slot, dir * swipe_kill()),
                    more_rect(slot, dir * swipe_kill()),
                );
                // the red block, outermost: dimmed while locked
                let reds: Vec<_> = b
                    .prims
                    .iter()
                    .filter(|p| {
                        p.kind == 0
                            && p.radius == 0.0
                            && (p.fill.red(), p.fill.green(), p.fill.blue()) == (0xE0, 0x6C, 0x60)
                    })
                    .collect();
                assert_eq!(reds.len(), 1, "{what}");
                assert_eq!(
                    [reds[0].x, reds[0].y, reds[0].w, reds[0].h],
                    red.map(|v| v as f32),
                    "{what}"
                );
                assert_eq!(reds[0].fill.alpha(), strength, "{what}");
                // the grey block beside the row, the inner half
                let g = greys(&b);
                assert_eq!(g.len(), 1, "{what}");
                assert_eq!(
                    [g[0].x, g[0].y, g[0].w, g[0].h],
                    grey.map(|v| v as f32),
                    "{what}"
                );
                assert_eq!(g[0].fill.alpha(), 255, "{what}: opaque");
                if dir > 0.0 {
                    assert!(reds[0].x < g[0].x, "{what}: red outermost");
                } else {
                    assert!(reds[0].x > g[0].x, "{what}: red outermost");
                }
                // the bin in the red block, the dots in the grey one: centred
                let bin = b
                    .prims
                    .iter()
                    .filter(|p| {
                        p.kind == 2
                            && p.boxed
                            && p.cap == 1
                            && (p.stroke.red(), p.stroke.green(), p.stroke.blue()) == (0, 0, 0)
                            && p.stroke.alpha() > 0
                    })
                    .collect::<Vec<_>>();
                assert_eq!(bin.len(), 1, "{what}");
                let (cx, cy) = mid(bin[0]);
                assert!(
                    (cx - (red[0] + red[2] / 2.0)).abs() <= 1.0
                        && (cy - (red[1] + red[3] / 2.0)).abs() <= 1.0,
                    "{what}: the bin ({cx}, {cy}) in {red:?}"
                );
                assert_eq!(bin[0].stroke.alpha(), strength, "{what}");
                let dot = dots(&b);
                assert_eq!(dot.len(), 1, "{what}");
                let (cx, cy) = mid(dot[0]);
                assert!(
                    (cx - (grey[0] + grey[2] / 2.0)).abs() <= 1.0
                        && (cy - (grey[1] + grey[3] / 2.0)).abs() <= 1.0,
                    "{what}: the dots ({cx}, {cy}) in {grey:?}"
                );
                assert!(!texts(&b).iter().any(|t| t == "IN USE"), "{what}");
            }
        }
    }

    /// A row that goes out to be snoozed or archived slides over the grey
    /// ground, a delete's over red.
    #[test]
    fn a_kept_row_goes_out_over_grey_not_red() {
        let s = with_line();
        for dir in [1.0, -1.0] {
            let mut inp = input(&s);
            let pull = dir * (swipe_kill() + 20.0);
            inp.swipe = Some(going_out("a", pull, true));
            let b = build(&inp, &Fixed);
            assert!(blocks(&b).is_empty() && bins(&b).is_empty(), "{dir}");
            assert_eq!(greys(&b).len(), 1, "{dir}");
            assert!(dots(&b).is_empty(), "{dir}");
            inp.swipe = Some(going_out("a", pull, false));
            let b = build(&inp, &Fixed);
            assert_eq!(blocks(&b).len(), 1, "{dir}");
            assert!(greys(&b).is_empty(), "{dir}");
        }
    }

    /// A row pulled to the kill, or springing back from held open (its first
    /// frame still there), shows the red and grey blocks (a refused row no
    /// IN USE, a deletable one no full red span) and takes no click; one on
    /// its way out shows one block.
    #[test]
    fn a_row_not_held_open_keeps_its_split_look_at_the_kill_and_takes_no_click() {
        let s = with_line();
        for (key, refused) in [("a", false), ("b", true)] {
            for dir in [1.0, -1.0] {
                let what = format!("{key} {dir}");
                let mut inp = input(&s);
                let back = swipe(key, dir * swipe_kill(), refused);
                inp.swipe = Some(back.clone());
                let b = build(&inp, &Fixed);
                assert_eq!(greys(&b).len(), 1, "{what}: the grey block");
                assert_eq!(dots(&b).len(), 1, "{what}: the dots");
                assert!(!texts(&b).iter().any(|t| t == "IN USE"), "{what}");
                let hits = b
                    .prims
                    .iter()
                    .filter(|p| {
                        p.kind == 3 && (p.id.starts_with("bin:") || p.id.starts_with("more:"))
                    })
                    .count();
                assert_eq!(hits, 0, "{what}: no click while it springs");
                if !refused {
                    let red = blocks(&b);
                    assert_eq!(red.len(), 1, "{what}");
                    let want = bin_rect(item(&b, key).rect, back.slid)[2];
                    assert!((f64::from(red[0].w) - want).abs() < 1e-3, "{what}");
                }
                if !refused {
                    // on its way out: one red block
                    inp.swipe = Some(going_out(key, back.pull, false));
                    let b = build(&inp, &Fixed);
                    assert!(greys(&b).is_empty(), "{what}");
                }
            }
        }
    }

    /// What a swiped row draws - the ground it uncovers and the row itself -
    /// is cut to its slot, however far it is pulled either way, and stays
    /// whole inside it; nothing else of the panel is cut.
    #[test]
    fn a_swiped_row_is_cut_to_its_slot() {
        let s = with_line();
        let rest = build(&input(&s), &Fixed);
        assert!(rest.prims.iter().all(|p| !p.boxed));
        let kill = swipe_kill();
        for key in ["a", LINE] {
            let slot = item(&rest, key).rect;
            for pull in [-1e3, -(kill + 5.0), -20.0, 20.0, kill + 5.0, 1e3] {
                let mut inp = input(&s);
                inp.swipe = Some(swipe(key, pull, false));
                let b = build(&inp, &Fixed);
                let cut: Vec<_> = b.prims.iter().filter(|p| p.boxed).collect();
                assert!(cut.len() >= 2, "{key} {pull}: the row and its backing");
                for p in &cut {
                    let (l, t) = (f64::from(p.bx), f64::from(p.by));
                    let (r, bt) = (l + f64::from(p.bw), t + f64::from(p.bh));
                    let what = format!("{key} {pull}: {l} {t} {r} {bt}");
                    assert!(
                        l >= slot[0] - 1e-3 && r <= slot[0] + slot[2] + 1e-3,
                        "{what}"
                    );
                    assert!(
                        t >= slot[1] - OVERHANG - 1e-3 && bt <= slot[1] + slot[3] + 1e-3,
                        "{what}"
                    );
                }
                // the frame's own prims are not
                assert!(!b.prims[0].boxed && !b.prims[1].boxed);
            }
            // the slot closing: the box shrinks with it
            let mut sw = swipe(key, kill + 40.0, false);
            sw.shut = 0.5;
            let mut inp = input(&s);
            inp.swipe = Some(sw);
            let b = build(&inp, &Fixed);
            let g = b.prims.iter().find(|p| p.boxed).unwrap();
            assert_eq!(f64::from(g.bh), slot[3] / 2.0 + OVERHANG, "{key}");
        }
    }

    /// The bin is the size it is whichever way the
    /// row went and however far, standing at the slot's edge the row left
    /// open and cut by what is uncovered - not shrunk to fit it.
    #[test]
    fn the_killed_mark_is_one_size_cut_not_shrunk() {
        let s = with_line();
        let rest = build(&input(&s), &Fixed);
        let kill = swipe_kill();
        for key in ["a", LINE] {
            let slot = item(&rest, key).rect;
            let mut sizes = Vec::new();
            for dir in [1.0, -1.0] {
                for over in [1.0, 12.0, 40.0, 1e3] {
                    let mut inp = input(&s);
                    inp.swipe = Some(going_out(key, dir * (kill + over), false));
                    let b = build(&inp, &Fixed);
                    let bin = bins(&b);
                    assert_eq!(bin.len(), 1, "{key} {dir} {over}");
                    let word = bin[0];
                    // no triangle beside it, and no glow: its black is the
                    // only stroke of that colour
                    assert!(
                        !b.prims.iter().any(|p| p.kind == 2
                            && p.boxed
                            && p.stroke.alpha() > 0
                            && p.stroke.red() == 0
                            && p.stroke.green() == 0
                            && p.stroke.blue() == 0
                            && !std::ptr::eq(p, word)),
                        "{key} {dir} {over}"
                    );
                    // and one block of red, no stripes
                    assert_eq!(blocks(&b).len(), 1, "{key} {dir} {over}: one block");
                    sizes.push((word.w, word.h));
                    // the box is what the row has uncovered, on its side
                    let span = (kill + over).min(content_width());
                    let (bx, bw) = (f64::from(word.bx), f64::from(word.bw));
                    assert!((bw - span).abs() < 1e-3, "{key} {dir} {over}: {bw} {span}");
                    if dir > 0.0 {
                        assert_eq!(bx, slot[0], "{key} {over}");
                        assert!(f64::from(word.x) >= slot[0], "{key} {over}");
                    } else {
                        assert!((bx + bw - (slot[0] + slot[2])).abs() < 1e-3, "{key} {over}");
                        assert!(
                            f64::from(word.x + word.w) <= slot[0] + slot[2],
                            "{key} {over}"
                        );
                    }
                }
            }
            assert!(sizes.windows(2).all(|w| w[0] == w[1]), "{key}: {sizes:?}");
            // just past the kill the whole bin is already uncovered, standing at the slot's own edge
            let mut inp = input(&s);
            inp.swipe = Some(swipe(key, kill + 1.0, false));
            let b = build(&inp, &Fixed);
            let bin = bins(&b)[0];
            assert!(
                bin.x + bin.w <= bin.bx + bin.bw,
                "{key}: whole at the right"
            );
            inp.swipe = Some(swipe(key, -(kill + 1.0), false));
            let b = build(&inp, &Fixed);
            let bin = bins(&b)[0];
            assert!(bin.x >= bin.bx, "{key}: whole at the left");
            assert!(
                f64::from(bin.x + bin.w) <= slot[0] + slot[2],
                "{key}: inside its slot"
            );
        }
    }

    #[test]
    fn rows_stack_under_the_frame_with_their_margins() {
        let s = snap(vec![
            chat("a", "busy", "vscode"),
            chat("b", "idle", "window"),
        ]);
        let b = build(&input(&s), &Fixed);
        assert_eq!(keys(&b), ["a", "b"]);
        assert_eq!(b.items[0].rect, [12.0, 29.0 + DIV, 112.0, 36.0]);
        assert_eq!(b.items[1].rect[1], 29.0 + DIV + 42.0);
        assert_eq!(b.items[0].tile.unwrap()[2], tile_width());
        assert_eq!(b.height, 36.0 + DIV + 2.0 * 42.0);
        assert_eq!((b.rows, b.row_h), (2, 42.0));
        // no Recent drawn: a faint line (11 * 4/3, up) and its box's 6
        assert_eq!((b.line, b.recent_h), (15.0, 15.0 + 6.0));
    }

    #[test]
    fn rows_past_the_cap_go_and_the_more_line_says_so() {
        let rows: Vec<Value> = (0..10)
            .map(|i| chat(&format!("r{i}"), "idle", "window"))
            .collect();
        let s = snap(rows);
        let mut inp = input(&s);
        // four rows and the more line (15)
        inp.cap = Some(36.0 + DIV + 4.0 * 42.0 + 15.0);
        let b = build(&inp, &Fixed);
        assert_eq!(b.rows, 4);
        assert!(
            texts(&b).contains(&format!("+6 more {} 6 idle", model::DOT)),
            "{:?}",
            texts(&b)
        );
        assert_eq!(b.height, 36.0 + DIV + 4.0 * 42.0 + 15.0);
        // a unit less, and a row more goes
        inp.cap = Some(36.0 + DIV + 4.0 * 42.0 + 15.0 - 1.0);
        assert_eq!(build(&inp, &Fixed).rows, 3);
        // no cap: maxRows of them, the rest counted
        inp.cap = None;
        let b = build(&inp, &Fixed);
        assert_eq!(b.rows, 8);
        assert!(texts(&b).contains(&format!("+2 more {} 2 idle", model::DOT)));
    }

    #[test]
    fn recent_lines_go_first_and_their_header_with_the_last() {
        let mut s = snap(vec![chat("a", "busy", "vscode")]);
        s["recent"] = json!([{ "key": "r:1", "kind": "recent", "provider": "claude", "status": "recent", "stateText": "2h ago" }]);
        s["recentMore"] = json!([{ "key": "r:2", "kind": "recent", "provider": "claude", "status": "recent", "stateText": "1d ago" }]);
        let mut inp = input(&s);
        let b = build(&inp, &Fixed);
        assert_eq!(keys(&b), ["a", "r:1", "r:2"]);
        assert!(texts(&b).contains(&"Recent".to_string()));
        // a line is 15 + 4 and 2 of margin
        assert_eq!((b.recent, b.recent_h), (2, 21.0));
        // the cap holds the row, the header (15 + 7) and one line
        inp.cap = Some(36.0 + DIV + 42.0 + 22.0 + 21.0);
        let b = build(&inp, &Fixed);
        assert_eq!(keys(&b), ["a", "r:1"]);
        inp.cap = Some(36.0 + DIV + 42.0 + 10.0);
        let b = build(&inp, &Fixed);
        assert_eq!(keys(&b), ["a"]);
        assert!(!texts(&b).contains(&"Recent".to_string()));
        inp.recent = 0;
        inp.cap = None;
        assert_eq!(keys(&build(&inp, &Fixed)), ["a"]);
    }

    #[test]
    fn gauges_and_the_rule() {
        let mut s = snap(vec![chat("a", "waiting", "terminal")]);
        s["header"] = json!({
            "usage": [{ "provider": "Claude", "windows": [{ "label": "5h", "percent": 40, "severity": "normal" }, { "label": "week", "percent": 140, "severity": "warning" }] }],
            "notes": [{ "kind": "memory", "tone": "warn", "text": "memory" }, { "kind": "ask", "text": "skipped" }]
        });
        let b = build(&input(&s), &Fixed);
        assert_eq!(keys(&b), ["usage:claude", "a"]);
        // one provider: no letters, two bars 4 tall and 2 apart
        assert_eq!(b.items[0].rect, [12.0, 28.0, 112.0, 10.0]);
        // the rule after the gauges: 6 over, 1, 4 under
        let tile_top = 26.0 + 14.0 + 11.0 + DIV + 3.0;
        assert_eq!(b.items[1].rect[1], tile_top);
        // the frame takes a press, the gauge a click, the folder's divider
        // its pull, the tile its swipe
        let hits: Vec<String> = b
            .prims
            .iter()
            .filter(|p| p.kind == 3)
            .map(|p| p.id.to_string())
            .collect();
        assert_eq!(
            hits,
            [
                "frame".to_string(),
                "usage:claude".into(),
                format!("div:{}", hud::new_key("c:/w")),
                "row:a".into()
            ]
        );
        // no gauge, no rule: the first tile's top is the stack's
        s["header"] = json!({ "notes": [{ "kind": "memory", "tone": "warn", "text": "memory" }] });
        let b = build(&input(&s), &Fixed);
        assert_eq!(b.items[0].rect[1], 26.0 + DIV + 3.0);
    }

    /// A gauge's hit is its key, over the block with its margins; its fill
    /// takes the pulse as alpha - the track and the rest are not touched.
    #[test]
    fn a_gauge_takes_a_click_and_its_fill_pulses() {
        // a gauge shows for a provider with a chat open
        let mut s = snap(vec![chat("a", "busy", "vscode")]);
        s["header"] = json!({ "usage": [{ "provider": "Claude", "windows": [{ "label": "5h", "percent": 40, "severity": "normal" }] }] });
        let mut inp = input(&s);
        let fills = |b: &Built| -> Vec<u8> {
            // the 40 % fill: 4 tall, 112 * 0.4 wide
            b.prims
                .iter()
                .filter(|p| p.kind == 0 && p.h == 4.0 && (p.w - 44.8).abs() < 0.01)
                .map(|p| p.fill.alpha())
                .collect()
        };
        let b = build(&inp, &Fixed);
        assert_eq!(fills(&b), [255]);
        let hit = b
            .prims
            .iter()
            .find(|p| p.kind == 3 && &*p.id == "usage:claude");
        // the key, 2 over and 2 under the 4-unit bar
        let hit = hit.expect("the gauge takes the pointer");
        assert_eq!((hit.x, hit.y, hit.w, hit.h), (12.0, 26.0, 112.0, 8.0));
        inp.pulse = 0.5;
        assert_eq!(fills(&build(&inp, &Fixed)), [128]);
    }

    /// With a reset ahead a gauge has a bar more on top: the share gone of
    /// the window whose reset comes first, in Character view's EXP colour.
    #[test]
    fn a_gauge_tops_its_bars_with_the_time_to_the_reset() {
        let mut s = snap(vec![chat("a", "busy", "vscode")]);
        // the 5h resets in 1h (4/5 gone), the week in 3 days
        s["header"] = json!({ "usage": [{ "provider": "Claude", "windows": [
            { "label": "5h", "percent": 40, "severity": "normal", "resetsAt": NOW + 3_600_000 },
            { "label": "week", "percent": 20, "severity": "normal", "resetsAt": NOW + 3 * 86_400_000 },
            { "label": "Fable week", "percent": 10, "severity": "normal", "resetsAt": NOW + 3 * 86_400_000 }] }] });
        let inp = input(&s);
        let b = build(&inp, &Fixed);
        // three 4-unit bars under the 2-unit time bar, 2 apart
        assert_eq!(b.items[0].rect[3], 20.0);
        let exp = slint::Color::from_argb_encoded(inp.look.hud("hudExp"));
        let bar = b
            .prims
            .iter()
            .find(|p| p.kind == 0 && p.h == 2.0 && p.fill == exp)
            .expect("the time bar");
        assert!((f64::from(bar.w) - 112.0 * 0.8).abs() < 0.01, "{}", bar.w);
        // on top: the first bar of the block
        assert_eq!(f64::from(bar.y), b.items[0].rect[1]);
        // no reset ahead: three bars, no time bar
        for w in s["header"]["usage"][0]["windows"].as_array_mut().unwrap() {
            w["resetsAt"] = json!(NOW - 1);
        }
        let b = build(&input(&s), &Fixed);
        assert_eq!(b.items[0].rect[3], 16.0);
        assert!(!b.prims.iter().any(|p| p.fill == exp));
    }

    #[test]
    fn folded_keeps_its_marks_and_its_gauges() {
        let mut s = snap(vec![chat("a", "busy", "vscode")]);
        s["counts"] = json!({ "busy": 1 });
        s["header"] = json!({ "notes": [{ "kind": "x", "tone": "error", "text": "e1" }] });
        let mut inp = input(&s);
        inp.collapsed = true;
        let b = build(&inp, &Fixed);
        assert_eq!(texts(&b), ["1"]);
        assert!(keys(&b).is_empty());
        assert_eq!(b.height, 36.0 + 16.0);
        inp.cap = Some(10.0);
        let b = build(&inp, &Fixed);
        assert_eq!(b.height, 10.0, "the window is cut at its cap");
    }

    /// Folded, the counts are three to a line and the whole block takes the
    /// click for the next chat; with no chat open it is words and takes none.
    #[test]
    fn folded_marks_go_three_to_a_line_and_take_the_click() {
        let mut s = snap(vec![chat("a", "busy", "vscode")]);
        s["counts"] = json!({ "waiting": 3, "unread": 4, "busy": 2, "idle": 5 });
        let mut inp = input(&s);
        inp.collapsed = true;
        let b = build(&inp, &Fixed);
        assert_eq!(texts(&b), ["3", "4", "2", "5"]);
        assert_eq!(b.height, 36.0 + 32.0);
        let figures: Vec<_> = b.prims.iter().filter(|p| p.kind == 1).collect();
        assert!(figures[0].y == figures[2].y && figures[3].y > figures[0].y);
        assert_eq!(figures[3].x, figures[0].x);
        let hit = b.prims.iter().find(|p| p.id == "summary").unwrap();
        assert_eq!((hit.h, hit.cursor), (32.0, scene::HAND));

        s["counts"] = json!({});
        let mut inp = input(&s);
        inp.collapsed = true;
        let b = build(&inp, &Fixed);
        assert_eq!(texts(&b), ["no chats open"]);
        assert!(!b.prims.iter().any(|p| p.id == "summary"));
    }

    /// A title whose folder has a chat that needs the user: a hand on it, and
    /// nothing else to tell it from the others - no mark, no count, the name
    /// as faint.
    #[test]
    fn a_title_that_needs_the_user_only_takes_the_hand() {
        let s = snap(vec![
            chat_in("a", "waiting", "C:/w/forge"),
            chat_in("b", "waiting", "C:/w/forge"),
            chat_in("c", "idle", "C:/w/web"),
        ]);
        let inp = input(&s);
        let b = build(&inp, &Fixed);
        let faint = slint::Color::from_argb_encoded(inp.look.argb("faint"));
        for name in ["FORGE", "WEB"] {
            let found = b.prims.iter().find(|p| p.kind == 1 && p.text == name);
            assert_eq!(found.expect(name).fill, faint, "{name}");
        }
        assert!(!texts(&b).iter().any(|t| t == "2"), "{:?}", texts(&b));
        let cursor = |key: &str| {
            let id = format!("div:{}", hud::new_key(key));
            b.prims.iter().find(|p| p.id == id.as_str()).unwrap().cursor
        };
        assert_eq!(cursor("c:/w/forge"), scene::HAND);
        assert_eq!(cursor("c:/w/web"), scene::ARROW);
    }

    /// The panel draws no character, opened out or folded: no image prim,
    /// nor its place for the pointer. The cap keeps a row and the frame
    /// (cap_floor), and the rows are cut to it.
    #[test]
    fn the_panel_draws_no_character_and_the_cap_keeps_a_row() {
        let s = snap(vec![
            chat("a", "busy", "vscode"),
            chat("b", "idle", "window"),
        ]);
        let mut inp = input(&s);
        assert_eq!(cap_floor(42.0), 42.0 + 36.0);
        assert_eq!(cap_floor(0.0), 42.0 + 36.0);
        inp.cap = Some(cap_floor(42.0) + 24.0);
        let b = build(&inp, &Fixed);
        assert_eq!((b.rows, keys(&b)), (1, vec!["a".to_string()]));
        for collapsed in [false, true] {
            inp.cap = None;
            inp.collapsed = collapsed;
            let b = build(&inp, &Fixed);
            assert!(b.mascot.is_none() && b.mascot_at.is_none());
            assert!(b.prims.iter().all(|p| p.kind != 4));
        }
    }

    #[test]
    fn no_rows_says_so() {
        let none = snap(vec![]);
        let b = build(&input(&none), &Fixed);
        assert_eq!(texts(&b), ["no chats open"]);
        assert!(keys(&b).is_empty());
    }

    /// A chat in the folder `cwd`.
    fn chat_in(key: &str, status: &str, cwd: &str) -> Value {
        let mut c = chat(key, status, "vscode");
        c["cwd"] = json!(cwd);
        c
    }

    /// The faint folder names over the groups, in the order drawn: every
    /// text but a tile's own, which are not in capitals.
    fn dividers(b: &Built) -> Vec<String> {
        texts(b)
            .into_iter()
            .filter(|t| t.chars().any(char::is_alphabetic) && *t == t.to_uppercase())
            .filter(|t| t != "IN USE")
            .collect()
    }

    /// One folder still has its divider, so a pull is one drag away.
    #[test]
    fn one_folder_has_one_divider_over_its_chats() {
        let s = snap(vec![
            chat("a", "idle", "window"),
            chat("b", "idle", "window"),
        ]);
        let b = build(&input(&s), &Fixed);
        assert_eq!(dividers(&b), ["W"]);
        assert_eq!(keys(&b), ["a", "b"]);
        assert_eq!(b.items[0].rect[1], 26.0 + DIV + 3.0, "the divider is above");
        assert_eq!(b.items[1].rect[1], 26.0 + DIV + 3.0 + 42.0, "and only once");
    }

    /// The groups stand as Character view's projects do: the most urgent
    /// chat's folder first; rows keep the snapshot's order inside one.
    #[test]
    fn folders_group_their_chats_by_urgency() {
        let s = snap(vec![
            chat_in("a", "idle", "C:/w/web"),
            chat_in("b", "idle", "C:/w/api"),
            chat_in("c", "waiting", "C:/w/api"),
            chat_in("d", "busy", "c:\\w\\WEB\\"),
        ]);
        let b = build(&input(&s), &Fixed);
        assert_eq!(dividers(&b), ["API", "WEB"], "the one that waits first");
        assert_eq!(keys(&b), ["b", "c", "a", "d"], "snapshot order inside");
        // a divider's 22 over each group, and the tiles' 42 apart
        let at: Vec<f64> = b.items.iter().map(|i| i.rect[1]).collect();
        assert_eq!(
            at,
            [
                26.0 + DIV + 3.0,
                26.0 + DIV + 3.0 + 42.0,
                26.0 + DIV + 3.0 + 84.0 + DIV,
                26.0 + DIV + 3.0 + 126.0 + DIV
            ]
        );
    }

    /// A folder with a window and no chat is a divider alone, after the
    /// chats; with no chat at all, after the line that says so.
    #[test]
    fn a_window_with_no_chat_is_a_divider_alone() {
        let mut s = snap(vec![chat_in("a", "idle", "C:/w/web")]);
        s["ui"] = json!({ "windows": [
            { "cwd": "C:/w/web", "window": "web" },
            { "cwd": "C:/w/docs", "window": "docs" }
        ] });
        let b = build(&input(&s), &Fixed);
        assert_eq!(dividers(&b), ["WEB", "DOCS"]);
        assert_eq!(keys(&b), ["a"]);
        let mut none = snap(vec![]);
        none["ui"] = s["ui"].clone();
        let b = build(&input(&none), &Fixed);
        assert_eq!(texts(&b)[0], "no chats open");
        assert_eq!(dividers(&b), ["WEB", "DOCS"]);
    }

    /// A cut tile takes its divider with it when it was its folder's last;
    /// a window's divider shows only if it fits, so it never costs a chat.
    #[test]
    fn the_cap_cuts_a_folder_with_its_last_tile_and_spares_chats_for_dividers() {
        let mut s = snap(vec![
            chat_in("a", "waiting", "C:/w/api"),
            chat_in("b", "idle", "C:/w/web"),
            chat_in("c", "idle", "C:/w/web"),
        ]);
        s["ui"] = json!({ "windows": [{ "cwd": "C:/w/docs", "window": "docs" }] });
        let mut inp = input(&s);
        inp.cap = None;
        let b = build(&inp, &Fixed);
        assert_eq!(dividers(&b), ["API", "WEB", "DOCS"]);
        // room for the first folder and the more line only
        inp.cap = Some(36.0 + DIV + 42.0 + 15.0);
        let b = build(&inp, &Fixed);
        assert_eq!(keys(&b), ["a"]);
        assert_eq!(
            dividers(&b),
            ["API"],
            "no divider over nothing, no window's"
        );
        assert!(texts(&b).iter().any(|t| t.starts_with("+2 more")));
        // room for all three chats and their dividers, and no more
        inp.cap = Some(36.0 + 2.0 * DIV + 3.0 * 42.0);
        let b = build(&inp, &Fixed);
        assert_eq!(keys(&b), ["a", "b", "c"]);
        assert_eq!(dividers(&b), ["API", "WEB"], "the window's does not fit");
        inp.cap = Some(36.0 + 3.0 * DIV + 3.0 * 42.0);
        assert_eq!(dividers(&build(&inp, &Fixed)), ["API", "WEB", "DOCS"]);
    }

    /// A panel too short cuts the older idle chats of the first folder
    /// before the next folder's newest, by its height and by maxRows; a
    /// chat that waits outlasts both.
    #[test]
    fn a_folders_newest_chat_outlasts_anothers_older_ones() {
        let s = snap(vec![
            chat_in("a", "waiting", "C:/w/api"),
            chat_in("b", "idle", "C:/w/api"),
            chat_in("c", "idle", "C:/w/api"),
            chat_in("d", "idle", "C:/w/web"),
            chat_in("e", "idle", "C:/w/web"),
        ]);
        let mut inp = input(&s);
        for (n, want) in [
            (4, vec!["a", "b", "c", "d"]),
            (3, vec!["a", "b", "d"]),
            (2, vec!["a", "d"]),
            (1, vec!["a"]),
        ] {
            let folders = if n > 1 { 2.0 } else { 1.0 };
            inp.max_rows = 8;
            inp.cap = Some(36.0 + folders * DIV + n as f64 * 42.0 + 15.0);
            let b = build(&inp, &Fixed);
            assert_eq!(keys(&b), want, "{n} by height");
            let more = format!("+{} more", 5 - n);
            assert!(texts(&b).iter().any(|t| t.starts_with(&more)), "{n}");
            inp.max_rows = n;
            inp.cap = None;
            assert_eq!(keys(&build(&inp, &Fixed)), want, "{n} by maxRows");
        }
    }

    /// The row being opened, tile or Recent line, has a wheel for its mark
    /// that turns with `opening`'s turn; another key's open draws nothing.
    #[test]
    fn the_row_being_opened_has_a_turning_wheel() {
        let s = rich();
        let at = |opening: Option<(&'static str, f64)>| {
            let mut inp = input(&s);
            inp.opening = opening;
            // as text: two builds alike can be != as Prims, never as text
            format!("{:?}", build(&inp, &Fixed).prims)
        };
        let still = at(None);
        assert_eq!(at(Some(("zz", 0.3))), still, "no row of that key");
        for key in ["g", "r:1"] {
            let a = at(Some((key, 0.0)));
            let b = at(Some((key, 0.25)));
            assert_ne!(a, still, "{key}: the wheel drawn");
            assert_ne!(a, b, "{key}: it turns");
        }
    }

    // ---- golden pictures: the real measure, Slint's software renderer

    fn rich() -> Value {
        let mut rows = vec![
            json!({ "key": "a", "kind": "session", "provider": "claude", "status": "waiting", "where": "vscode",
                "since": NOW - 65_000, "unread": true, "sessionId": "0b5c1a52-7a07-4a51-9b55-1c2a3f4e5d6c", "cwd": "C:/w" }),
            json!({ "key": "b", "kind": "session", "provider": "claude", "status": "busy", "where": "terminal", "since": NOW - 3_700_000, "cwd": "C:/w" }),
            json!({ "key": "c", "kind": "session", "provider": "codex", "status": "running", "where": "run", "since": NOW - 610_000, "cwd": "C:/w" }),
            json!({ "key": "d", "kind": "job", "provider": "claude", "status": "queued", "sendAt": NOW + 1_800_000, "cwd": "C:/w" }),
            json!({ "key": "e", "kind": "cutoff", "provider": "claude", "status": "cutoff", "resetsAt": NOW + 7_260_000, "cwd": "C:/w" }),
            json!({ "key": "f", "kind": "job", "provider": "claude", "status": "running", "since": NOW - 30_000, "cwd": "C:/w" }),
        ];
        rows.push(json!({ "key": "g", "kind": "session", "provider": "claude", "status": "idle", "where": "window",
            "since": NOW - 90_000_000, "sessionId": "0b5c1a52-7a07-4a51-9b55-1c2a3f4e5d6c", "cwd": "C:/w" }));
        json!({
            "schema": 1, "at": NOW,
            "header": {
                "usage": [
                    { "provider": "claude", "windows": [
                        { "label": "5h", "percent": 42, "severity": "normal" },
                        { "label": "week", "percent": 81, "severity": "warning" }] },
                    { "provider": "codex", "stale": true, "windows": [{ "label": "5h", "percent": 64 }] }
                ],
                "notes": [{ "kind": "memory", "tone": "warn", "text": "memory" }, { "kind": "x", "tone": "error", "text": "e" }],
                "ask": { "count": 2, "keys": ["e"], "titles": ["Fix the build"], "at": NOW - 600_000 },
                "reload": [{ "pid": 4321, "id": "r1", "window": "proj", "text": "Extensions changed" }]
            },
            "counts": { "waiting": 1, "busy": 1, "running": 2, "idle": 1, "queued": 1, "unread": 1, "cutOff": 1 },
            "rows": rows,
            "recent": [{ "key": "r:1", "kind": "recent", "provider": "claude", "status": "recent", "stateText": "2h ago",
                "sessionId": "1b5c1a52-7a07-4a51-9b55-1c2a3f4e5d6c", "cwd": "C:/w" }],
            "recentMore": [{ "key": "r:2", "kind": "recent", "provider": "claude", "status": "recent", "stateText": "yesterday",
                "sessionId": "2b5c1a52-7a07-4a51-9b55-1c2a3f4e5d6c", "cwd": "C:/w" }]
        })
    }

    fn golden(name: &str, set: impl Fn(&mut Input)) {
        golden_of(name, &rich(), set);
    }

    fn golden_of(name: &str, s: &Value, set: impl Fn(&mut Input)) {
        let (scene_, win) = scene::golden::scene();
        let m = scene::Measurer::new(&scene_);
        let mut inp = input(s);
        set(&mut inp);
        let b = build(&inp, &m);
        let (w, h) = (b.width as u32, b.height as u32);
        scene::show(&scene_, b.prims);
        let rgb = scene::golden::render(&scene_, &win, w, h);
        scene::golden::check(name, w, h, &rgb);
    }

    /// A tile's running agents are dots under its icon and its commands
    /// rings after them with animations off, past three in all a "+".
    #[test]
    fn a_tiles_agents_are_dots_under_its_icon() {
        let dots = |list: &[&str]| {
            let mut c = chat("a", "busy", "window");
            c["daemons"] = list
                .iter()
                .map(|k| json!({ "id": "x", "kind": k, "since": NOW }))
                .collect();
            let s = snap(vec![c]);
            let b = build(&input(&s), &Fixed);
            let count = |hollow: bool| {
                b.prims
                    .iter()
                    .filter(|p| p.kind == 2 && p.sw == 1.0 && p.cmds.contains("A "))
                    .filter(|p| (p.fill.alpha() == 0) == hollow)
                    .count()
            };
            (count(false), count(true))
        };
        for (list, agents, commands) in [
            (&["shell", "task"][..], 0, 2),
            (&["agent", "shell", "workflow"], 2, 1),
            (&["shell", "shell", "shell", "agent"], 1, 2),
            (&["agent"; 5], 3, 0),
        ] {
            assert_eq!(dots(list), (agents, commands), "{list:?}");
        }
    }

    /// With animations on an agent's dot breathes, and a command's is a
    /// steady one, so neither is a ring. No step App::marks_step takes of it
    /// is large enough to read as a blink.
    #[test]
    fn a_running_agents_dot_breathes_and_a_commands_is_steady() {
        let mut c = chat("a", "busy", "window");
        c["daemons"] = json!([
            { "id": "x", "kind": "agent", "since": NOW },
            { "id": "y", "kind": "shell", "since": NOW }
        ]);
        let s = snap(vec![c]);
        let t = NOW - NOW.rem_euclid(daemons::BREATH_MS);
        let alphas = |ms: i64| -> Vec<u8> {
            let mut inp = input(&s);
            (inp.now_ms, inp.still) = (t + ms, false);
            build(&inp, &Fixed)
                .prims
                .iter()
                .filter(|p| p.kind == 2 && p.sw == 1.0 && p.cmds.contains("A "))
                .map(|p| p.fill.alpha())
                .collect()
        };
        assert_eq!(alphas(0), [255, 255]);
        assert_eq!(alphas(1500), [89, 255]);
        assert_eq!(alphas(3000), [255, 255]);
        for ms in (0..3000).step_by(50) {
            let (a, b) = (alphas(ms), alphas(ms + 50));
            assert!(a[0].abs_diff(b[0]) <= 9, "{ms}: {a:?} {b:?}");
            assert_eq!(a[1], 255);
        }
    }

    /// The dots breathe in place, down and up again: the picture is then as
    /// one drawn at that moment, and nothing of the last one is left in it.
    #[test]
    fn a_running_agents_dot_breathes_in_place() {
        use slint::Model;
        let mut s = rich();
        s["rows"][1]["daemons"] = json!([
            { "id": "x", "kind": "agent", "since": NOW },
            { "id": "y", "kind": "shell", "since": NOW }
        ]);
        let (sc, win) = scene::golden::scene();
        let m = scene::Measurer::new(&sc);
        let t = NOW - NOW.rem_euclid(daemons::BREATH_MS);
        let at = |ms: i64, still: bool| {
            let mut inp = input(&s);
            (inp.now_ms, inp.still) = (t + ms, still);
            build(&inp, &m)
        };
        let b = at(0, false);
        let (w, h) = (b.width as u32, b.height as u32);
        scene::show(&sc, b.prims);
        assert!(scene::breathes(&sc));
        for ms in [700, 1500, 2300] {
            let anew = scene::golden::kept(&sc, &win, w, h, || {
                scene::breathe(&sc, daemons::breath(t + ms));
            });
            assert!(anew.0 <= 8 && anew.1 <= 8, "the dot alone: {anew:?}");
            let (now, want) = (sc.get_prims(), at(ms, false).prims);
            assert_eq!(now.row_count(), want.len());
            // the dots alone: the clocks wait for the tick
            let dots: Vec<_> = now
                .iter()
                .zip(&want)
                .filter(|(p, q)| p.breath > 0 || q.breath > 0)
                .collect();
            assert_eq!(dots.len(), 1);
            assert!(dots.iter().all(|(p, q)| scene::same(p, q)), "{ms}");
        }
        scene::show(&sc, at(0, true).prims);
        assert!(!scene::breathes(&sc), "animations off");
    }

    /// Whatever changes, a window that keeps its last picture shows what one
    /// painted whole does (vendor/README.md, i-slint-renderer-software).
    #[test]
    fn a_change_leaves_nothing_of_the_last_picture() {
        let (sc, win) = scene::golden::scene();
        let m = scene::Measurer::new(&sc);
        let first = rich();
        let mut states = rich();
        states["rows"][0]["status"] = json!("idle");
        states["rows"][1]["status"] = json!("waiting");
        let mut fewer = rich();
        fewer["rows"].as_array_mut().unwrap().truncate(3);
        let at = |s: &Value, ms: i64, name: &str| {
            let mut inp = input(s);
            (inp.now_ms, inp.look) = (NOW + ms, look(name));
            build(&inp, &m)
        };
        // a Windows display scale each: an edge may fall inside a pixel
        for scale_factor in [1.0, 1.25, 1.5] {
            win.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor });
            let b = at(&first, 0, "dark");
            let px = |v: f64| (v * f64::from(scale_factor)).ceil() as u32;
            let (w, h) = (px(b.width), px(b.height));
            scene::show(&sc, b.prims);
            for (s, ms, name) in [
                (&first, 61_000, "dark"),
                (&states, 61_000, "dark"),
                (&fewer, 62_000, "dark"),
                (&first, 63_000, "dark"),
                (&first, 64_000, "light"),
                (&first, 65_000, "dark"),
            ] {
                let next = at(s, ms, name).prims;
                scene::golden::kept(&sc, &win, w, h, || scene::show(&sc, next));
            }
        }
    }

    #[test]
    fn golden_panel_agents() {
        let mut s = rich();
        for (i, n) in [(0, 1), (1, 3), (2, 5), (6, 2)] {
            s["rows"][i]["daemons"] = (0..n)
                .map(|k| json!({ "id": k.to_string(), "kind": if k < 2 { "agent" } else { "shell" }, "since": NOW }))
                .collect();
        }
        // a command alone
        s["rows"][6]["daemons"] = json!([{ "id": "s", "kind": "shell", "since": NOW }]);
        golden_of("panel-agents-dark", &s, |_| {});
        golden_of("panel-agents-light", &s, |i| i.look = look("light"));
        // the bottom of a breath, the next one's: no clock has moved by then
        golden_of("panel-agents-breath", &s, |i| {
            let t = NOW - NOW.rem_euclid(daemons::BREATH_MS);
            (i.now_ms, i.still) = (t + daemons::BREATH_MS * 3 / 2, false);
        });
    }

    fn quiet_chat(key: &str, unread: bool) -> Value {
        let mut c = chat(key, "busy", "window");
        c["quiet"] = json!({ "since": NOW - 14 * 60_000, "call": "", "at": null });
        c["unread"] = json!(unread);
        c
    }

    /// The corner's one place: a quiet chat's hollow ring, in the unread
    /// dot's own box, and the dot waits.
    #[test]
    fn a_quiet_tile_has_a_ring_where_the_unread_dot_goes() {
        let col = |c: u32| slint::Color::from_argb_encoded(c);
        let corner = |c: Value| {
            let s = snap(vec![c]);
            let b = build(&input(&s), &Fixed);
            let found: Vec<_> = b
                .prims
                .iter()
                .filter(|p| p.kind == 0 && p.w == 13.0 && p.h == 13.0)
                .map(|p| ((p.x, p.y, p.radius), p.fill, p.stroke, p.sw))
                .collect();
            let tile = b.items[0].tile.unwrap();
            (found, tile_box(&b, tile[1]))
        };
        let lk = look("dark");
        let mut read = chat("a", "busy", "window");
        assert!(corner(read.clone()).0.is_empty());
        read["unread"] = json!(true);
        let (dot, plain) = corner(read);
        for unread in [false, true] {
            let (ring, tile) = corner(quiet_chat("a", unread));
            assert_eq!(ring.len(), 1, "unread {unread}");
            assert_eq!(ring[0].0, dot[0].0, "the dot's own box");
            assert_eq!(ring[0].1, col(lk.argb("frame")));
            assert_eq!(ring[0].2, col(lk.argb("warn")));
            assert_eq!(ring[0].3, 2.5);
            assert_eq!(tile, plain, "the tile is as it was");
        }
    }

    /// The ring is read by its colour against the frame it is filled with.
    #[test]
    fn the_quiet_ring_stands_out_of_the_frame() {
        use crate::vstheme::tests::{HC, MONOKAI, SOLARIZED_LIGHT, look_of};
        for (name, lk) in [
            ("dark", look("dark")),
            ("light", look("light")),
            ("hc", look_of(&HC)),
            ("monokai", look_of(&MONOKAI)),
            ("solarized", look_of(&SOLARIZED_LIGHT)),
        ] {
            let (warn, frame) = (lk.argb("warn"), lk.argb("frame"));
            let c = crate::vstheme::contrast(warn, frame);
            assert!(c >= 3.0, "{name}: {c:.2} ({warn:08X} on {frame:08X})");
        }
    }

    #[test]
    fn golden_panel_quiet() {
        use crate::vstheme::tests::{SOLARIZED_LIGHT, look_of};
        let s = snap(vec![quiet_chat("a", true), chat("b", "busy", "window")]);
        golden_of("panel-quiet", &s, |_| {});
        golden_of("panel-quiet-light", &s, |i| i.look = look("light"));
        golden_of("panel-quiet-vscode-solarized", &s, |i| {
            i.look = look_of(&SOLARIZED_LIGHT)
        });
    }

    #[test]
    fn golden_panel_dark() {
        golden("panel-dark", |_| {});
    }

    /// Resets ahead: each gauge topped by its thin time line, Claude's in
    /// the EXP colour 4/5 lit (its 5h resets in an hour), Codex's faint,
    /// stale, 3/5 lit (its 5h in two).
    #[test]
    fn golden_panel_reset_line() {
        let mut s = rich();
        let u = &mut s["header"]["usage"];
        u[0]["windows"][0]["resetsAt"] = json!(NOW + 3_600_000);
        u[0]["windows"][1]["resetsAt"] = json!(NOW + 3 * 86_400_000);
        u[1]["windows"][0]["resetsAt"] = json!(NOW + 7_200_000);
        golden_of("panel-reset-line", &s, |_| {});
        golden_of("panel-reset-line-light", &s, |i| i.look = look("light"));
    }

    /// Claude read just now: its 5h 62% after 2 h, running out (red), its
    /// week 66% 5 days in, a little fast (amber).
    fn pacing() -> Value {
        let mut s = rich();
        let u = &mut s["header"]["usage"][0];
        u["at"] = json!(NOW);
        u["windows"] = json!([
            { "label": "5h", "percent": 62, "severity": "normal", "resetsAt": NOW + 3 * 3_600_000 },
            { "label": "week", "percent": 66, "severity": "normal", "resetsAt": NOW + 2 * 86_400_000 }]);
        s
    }

    /// One gauge, of the provider nearest its limit, with the others in its
    /// row for its card; the tiles stay where they are when another comes
    /// first, though it has fewer windows. Folded too.
    #[test]
    fn one_gauge_shows_and_no_tile_moves_when_another_comes_first() {
        let mut far = rich();
        far["header"]["usage"][1]["windows"][0]["percent"] = json!(95);
        for collapsed in [false, true] {
            let of = |s: &Value| {
                let mut i = input(s);
                i.collapsed = collapsed;
                build(&i, &Fixed)
            };
            let (a, b) = (of(&rich()), of(&far));
            let usage = |b: &Built| -> Vec<(String, usize)> {
                b.items
                    .iter()
                    .filter(|i| i.key.starts_with("usage:"))
                    .map(|i| (i.key.clone(), model::list(&i.row, "others").len()))
                    .collect()
            };
            assert_eq!(usage(&a), [("usage:claude".to_string(), 1)]);
            assert_eq!(usage(&b), [("usage:codex".to_string(), 1)]);
            let rest = |b: &Built| -> Vec<(String, [f64; 4])> {
                b.items
                    .iter()
                    .filter(|i| !i.key.starts_with("usage:"))
                    .map(|i| (i.key.clone(), i.rect))
                    .collect()
            };
            assert_eq!(rest(&a), rest(&b));
            assert_eq!(a.height, b.height);
        }
    }

    #[test]
    fn a_gauge_takes_the_paces_colour() {
        let lk = look("dark");
        let col = |name| slint::Color::from_argb_encoded(lk.argb(name));
        let bars = |s: &Value| {
            let b = build(&input(s), &Fixed);
            // each usage bar's track, then its fill
            let fills: Vec<_> = b
                .prims
                .iter()
                .filter(|p| p.kind == 0 && p.h == 4.0)
                .map(|p| p.fill)
                .collect();
            (fills, b.height)
        };
        let (fills, h) = bars(&pacing());
        assert_eq!(fills[1], col("critical"));
        assert_eq!(fills[3], col("warning"));
        // stale: faint, as tall
        let mut s = pacing();
        s["header"]["usage"][0]["stale"] = json!(true);
        let (fills, stale_h) = bars(&s);
        assert_eq!(fills[1], col("faint"));
        assert_eq!(h, stale_h);
    }

    #[test]
    fn golden_panel_pace() {
        golden_of("panel-pace", &pacing(), |_| {});
        golden_of("panel-pace-light", &pacing(), |i| i.look = look("light"));
    }

    #[test]
    fn golden_panel_pace_vscode() {
        use crate::vstheme::tests::{MONOKAI, look_of};
        golden_of("panel-pace-vscode", &pacing(), |i| {
            i.look = look_of(&MONOKAI)
        });
    }

    /// VS Code's theme (vstheme.rs): high contrast with its two lines, a dark
    /// theme of hues, a light one.
    #[test]
    fn golden_panel_vscode_hc() {
        use crate::vstheme::tests::{HC, look_of};
        golden("panel-vscode-hc", |i| i.look = look_of(&HC));
    }

    #[test]
    fn golden_panel_vscode_monokai() {
        use crate::vstheme::tests::{MONOKAI, look_of};
        golden("panel-vscode-monokai", |i| i.look = look_of(&MONOKAI));
    }

    #[test]
    fn golden_panel_vscode_solarized() {
        use crate::vstheme::tests::{SOLARIZED_LIGHT, look_of};
        golden("panel-vscode-solarized", |i| {
            i.look = look_of(&SOLARIZED_LIGHT)
        });
    }

    #[test]
    fn golden_panel_light_said() {
        golden("panel-light-said", |i| i.look = look("light"));
    }

    #[test]
    fn golden_panel_folded() {
        golden("panel-folded", |i| i.collapsed = true);
    }

    #[test]
    fn golden_panel_capped() {
        golden("panel-capped", |i| i.cap = Some(300.0));
    }

    /// A chat being opened: its tile's mark is a wheel, a quarter turned.
    #[test]
    fn golden_panel_opening_wheel() {
        golden("panel-opening-wheel", |i| i.opening = Some(("g", 0.25)));
    }

    /// Panel view: the tile panel, no character on it, and the
    /// skin's line not on it: it is said in the notes (notes.rs).
    #[test]
    fn golden_panel_disguise_no_mascot() {
        golden("panel-disguise-no-mascot", |_| {});
    }

    /// Tiles swiped aside: from the first move, dragged or held open, the
    /// space they leave shows the grey block with the dots and, once that is
    /// full, the red one with the bin; and a refused tile has its bin locked.
    #[test]
    fn golden_panel_swipe_damage() {
        golden("panel-swipe-damage", |i| {
            i.swipe = Some(swipe("g", 0.6 * swipe_kill(), false));
        });
    }

    #[test]
    fn golden_panel_swipe_kill() {
        golden("panel-swipe-kill", |i| {
            i.swipe = Some(swipe("g", -(swipe_kill() + 6.0), false));
        });
    }

    #[test]
    fn golden_panel_swipe_open() {
        golden("panel-swipe-open", |i| {
            i.swipe = Some(held_open("g", 1.0));
        });
    }

    #[test]
    fn golden_panel_swipe_refused() {
        golden("panel-swipe-refused", |i| {
            i.swipe = Some(swipe("a", 1.4 * swipe_kill(), true));
        });
    }

    /// An in-use row let go open: its bin dimmed, the dots beside the row.
    #[test]
    fn golden_panel_swipe_open_in_use() {
        golden("panel-swipe-open-in-use", |i| {
            i.swipe = Some(Swipe {
                refused: true,
                ..held_open("a", -1.0)
            });
        });
    }

    /// A VS Code window's tasks after its chat: the running one, the queue
    /// behind it, and one held for an answer, each with the spanner.
    #[test]
    fn golden_panel_tasks() {
        let task = |key: &str, status: &str| {
            let mut t = chat_in(key, status, "C:/w/web");
            t["kind"] = json!("task");
            t["provider"] = Value::Null;
            t["where"] = Value::Null;
            t["sessionId"] = Value::Null;
            t["since"] = if status == "running" {
                json!(NOW - 95_000)
            } else {
                Value::Null
            };
            t
        };
        let s = snap(vec![
            chat_in("a", "busy", "C:/w/web"),
            task("t:7:1", "running"),
            task("t:7:2", "queued"),
            task("t:7:held", "waiting"),
        ]);
        golden_of("panel-tasks-dark", &s, |_| {});
        golden_of("panel-tasks-light", &s, |i| i.look = look("light"));
    }

    /// Two folders and a window with no chat: a divider over each group,
    /// the one with the chat that waits first, the empty one last.
    #[test]
    fn golden_panel_two_folders() {
        let mut s = snap(vec![
            chat_in("a", "idle", "C:/w/web"),
            chat_in("b", "busy", "C:/w/web"),
            chat_in("c", "waiting", "C:/w/api"),
            chat_in("d", "idle", "C:/w/api"),
        ]);
        s["ui"] = json!({ "windows": [{ "cwd": "C:/w/docs", "window": "docs" }] });
        golden_of("panel-two-folders", &s, |_| {});
    }

    // ---- a divider pulled for its folder's "+"

    /// The two-folder panel's chats and a window with no chat, as
    /// `golden_panel_two_folders` has them: API (the chat that waits) over
    /// WEB over DOCS.
    fn two_folders() -> Value {
        let mut s = snap(vec![
            chat_in("a", "idle", "C:/w/web"),
            chat_in("b", "busy", "C:/w/web"),
            chat_in("c", "waiting", "C:/w/api"),
            chat_in("d", "idle", "C:/w/api"),
        ]);
        s["ui"] = json!({ "windows": [{ "cwd": "C:/w/docs", "window": "docs" }] });
        s
    }

    /// A pull of the divider of `folder` (its key), `pull` units either way.
    fn pull_of(folder: &str, up: bool, pull: f64) -> Pull {
        Pull {
            group: hud::new_key(folder),
            up,
            pull,
            slid: pull_slide(pull),
            open: false,
            refused: false,
        }
    }

    /// A pull let go past the kill, held open.
    fn pulled_open(folder: &str, up: bool) -> Pull {
        Pull {
            open: true,
            ..pull_of(folder, up, pull_kill())
        }
    }

    fn tops(b: &Built) -> Vec<f64> {
        b.items.iter().map(|i| i.rect[1]).collect()
    }

    /// The hit of `id`.
    fn hit_of<'a>(b: &'a Built, id: &str) -> Option<&'a Prim> {
        b.prims.iter().find(|p| p.kind == 3 && &*p.id == id)
    }

    /// A prim's box as it is drawn: the one it is cut to, else its own.
    fn shown_box(p: &Prim) -> [f32; 4] {
        if p.boxed {
            [p.bx, p.by, p.bw, p.bh]
        } else {
            [p.x, p.y, p.w, p.h]
        }
    }

    /// The grey slot's prim: a square rect of `h` units in the stack's width.
    fn slot_of(b: &Built, h: f32) -> Option<&Prim> {
        b.prims
            .iter()
            .find(|p| p.kind == 0 && p.x == 12.0 && p.w == 112.0 && p.h == h && p.radius == 0.0)
    }

    /// Every divider, a window's with no chat too, takes a press of its own
    /// (`div:<its folder's key>`, the margins included); a tile keeps its
    /// own `row:` and nothing else takes one.
    #[test]
    fn every_divider_has_a_hit_of_its_folder() {
        let s = two_folders();
        let b = build(&input(&s), &Fixed);
        let ids: Vec<String> = b
            .prims
            .iter()
            .filter(|p| p.kind == 3)
            .map(|p| p.id.to_string())
            .collect();
        let div = |k: &str| format!("div:{}", hud::new_key(k));
        assert_eq!(
            ids,
            [
                "frame".to_string(),
                div("c:/w/api"),
                "row:c".into(),
                "row:d".into(),
                div("c:/w/web"),
                "row:a".into(),
                "row:b".into(),
                div("c:/w/docs"),
                // a folder with no chat has its "+" always
                format!("plus:{}", hud::new_key("c:/w/docs")),
            ]
        );
        // over its block: 6 over, the name, 1 under
        let at = hit_of(&b, &div("c:/w/api")).unwrap();
        assert_eq!((at.x, at.y, at.w, at.h), (12.0, 26.0, 112.0, DIV as f32));
    }

    /// A divider's "+" is at its right end, over its own hit: with the pointer
    /// on that divider, always on a folder with no chat, and nowhere while a
    /// divider is pulled. Nothing else moves for it, and the open it asked
    /// for turns a wheel in its place, which takes no click.
    #[test]
    fn a_divider_shows_its_plus_under_the_pointer_and_with_no_chat() {
        let s = two_folders();
        let (api, docs) = (hud::new_key("c:/w/api"), hud::new_key("c:/w/docs"));
        let plus = |b: &Built| -> Vec<String> {
            b.prims
                .iter()
                .filter(|p| p.kind == 3 && p.id.starts_with("plus:"))
                .map(|p| p.id["plus:".len()..].to_string())
                .collect()
        };
        let rest = build(&input(&s), &Fixed);
        assert_eq!(
            plus(&rest),
            std::slice::from_ref(&docs),
            "the folder with no chat"
        );
        let mut inp = input(&s);
        inp.over = Some(&api);
        let b = build(&inp, &Fixed);
        assert_eq!(plus(&b), [api.clone(), docs.clone()]);
        assert_eq!((tops(&b), b.height), (tops(&rest), rest.height));
        let id = format!("plus:{api}");
        let hit = hit_of(&b, &id).unwrap();
        assert_eq!(hit.cursor, scene::HAND);
        assert_eq!(
            (hit.x + hit.w, hit.y, hit.h),
            (124.0, 26.0, DIV as f32),
            "the divider's right end, its margins too"
        );
        let order = |id: &str| b.prims.iter().position(|p| p.kind == 3 && &*p.id == id);
        assert!(order(&id) > order(&format!("div:{api}")), "over it");
        inp.pull = Some(pull_of("c:/w/web", false, 20.0));
        assert!(plus(&build(&inp, &Fixed)).is_empty(), "the slot has one");
        inp.pull = None;
        inp.opening = Some((&api, 0.25));
        assert_eq!(plus(&build(&inp, &Fixed)), [docs], "the wheel");
    }

    /// The pointer on API's divider: its "+", and DOCS's, which has no chat.
    #[test]
    fn golden_panel_divider_plus() {
        let api: &str = hud::new_key("c:/w/api").leak();
        golden_of("panel-divider-plus", &two_folders(), |i| {
            i.over = Some(api);
        });
    }

    /// Down: the divider stays, its group and all below it slide down and
    /// the panel grows by it, the grey slot opening just under the divider
    /// in the space between. The chats' rects are where they are drawn.
    #[test]
    fn a_divider_pulled_down_opens_a_slot_under_it_and_slides_what_is_below() {
        let s = two_folders();
        let rest = build(&input(&s), &Fixed);
        let mut inp = input(&s);
        inp.pull = Some(pull_of("c:/w/api", false, 20.0));
        let b = build(&inp, &Fixed);
        assert_eq!(
            tops(&b),
            tops(&rest).iter().map(|y| y + 20.0).collect::<Vec<_>>(),
            "all four chats are in API's group or below it"
        );
        assert_eq!(b.height, rest.height + 20.0);
        // the slot: 20 units of the grey, from the divider's foot
        let slot = slot_of(&b, 20.0).expect("the slot");
        assert_eq!(f64::from(slot.y), 26.0 + DIV);
        assert_eq!(
            slot.fill,
            slint::Color::from_argb_encoded(look("dark").argb("idle"))
        );
        // a divider's own text does not move
        let name = b
            .prims
            .iter()
            .find(|p| p.kind == 1 && &*p.text == "API")
            .unwrap();
        assert_eq!(name.y, 26.0 + 6.0);
        // not open yet: no click of the "+"
        assert!(b.prims.iter().all(|p| !p.id.starts_with("new:")));
        // the second folder's divider went with its group
        let web = hit_of(&b, &format!("div:{}", hud::new_key("c:/w/web"))).unwrap();
        assert_eq!(f64::from(web.y), 26.0 + DIV + 84.0 + 20.0);
    }

    /// Up: the divider and all above it in the list slide up, the slot
    /// opening just under the divider - the same place, reached the other way
    /// - and the panel is as tall as it was. What the list's top cuts is not
    ///   drawn nor hit.
    #[test]
    fn a_divider_pulled_up_opens_the_slot_under_it_and_slides_what_is_above() {
        let s = two_folders();
        let rest = build(&input(&s), &Fixed);
        let mut inp = input(&s);
        inp.pull = Some(pull_of("c:/w/web", true, 20.0));
        let b = build(&inp, &Fixed);
        assert_eq!(b.height, rest.height);
        // API's chats and WEB's divider up 20; WEB's chats where they were
        let was = tops(&rest);
        assert_eq!(tops(&b), [was[0] - 20.0, was[1] - 20.0, was[2], was[3]]);
        // the slot: WEB's divider's foot, 20 up from where it was, over WEB's
        // chats
        let foot = 26.0 + DIV + 84.0 + DIV;
        let slot = slot_of(&b, 20.0).expect("the slot");
        assert_eq!(f64::from(slot.y), foot - 20.0);
        // the first divider, with nothing above it, is cut at the top of the
        // list: its name, 20 up, has a unit of its 15 left in the list
        let name = b
            .prims
            .iter()
            .find(|p| p.kind == 1 && &*p.text == "API")
            .unwrap();
        let [_, by, _, _] = shown_box(name);
        assert!(name.boxed && f64::from(by) == 26.0, "cut at the list's top");
        assert_eq!(f64::from(name.y), 26.0 + 6.0 - 20.0);
        assert!(
            f64::from(name.y + name.h) <= 26.0 + 1.0,
            "a unit of it in the list"
        );
        // an unknown folder's pull changes nothing
        inp.pull = Some(pull_of("c:/w/none", true, 20.0));
        assert_eq!(
            format!("{:?}", build(&inp, &Fixed).prims),
            format!("{:?}", rest.prims)
        );
    }

    /// The first divider pulled up has no rows above it: only it moves, up
    /// and out of the list, and the slot is under it, as the others'.
    #[test]
    fn the_first_divider_pulled_up_moves_alone() {
        let s = two_folders();
        let rest = build(&input(&s), &Fixed);
        let mut inp = input(&s);
        inp.pull = Some(pull_of("c:/w/api", true, 20.0));
        let b = build(&inp, &Fixed);
        assert_eq!(tops(&b), tops(&rest), "no chat moves");
        assert_eq!(b.height, rest.height);
        let slot = slot_of(&b, 20.0).expect("the slot");
        assert_eq!(f64::from(slot.y), 26.0 + DIV - 20.0);
    }

    /// A pull is as far as one tile's height and no further; short of it
    /// the slot has what was pulled.
    #[test]
    fn a_slot_opens_as_far_as_the_pull_to_a_tile_high() {
        assert_eq!(pull_kill(), TILE_H);
        assert_eq!(pull_slide(10.0), 10.0);
        assert_eq!(pull_slide(-10.0), 10.0, "the pull's size either way");
        assert_eq!(pull_slide(500.0), TILE_H);
        // a pull of nothing is no slot
        let s = two_folders();
        let mut inp = input(&s);
        inp.pull = Some(pull_of("c:/w/api", false, 0.0));
        assert_eq!(
            format!("{:?}", build(&inp, &Fixed).prims),
            format!("{:?}", build(&input(&s), &Fixed).prims)
        );
    }

    /// Held open, a divider's slot takes the click of its "+" (`new:<group>`,
    /// the hand); locked - no folder - it is the arrow; a pull that is not
    /// held open has none. A window with no chat, last, has a slot too: the
    /// panel grows to hold it.
    #[test]
    fn a_slot_held_open_takes_the_click_of_its_plus() {
        let s = two_folders();
        let mut inp = input(&s);
        let rest = build(&inp, &Fixed);
        for (folder, up) in [
            ("c:/w/api", false),
            ("c:/w/web", true),
            ("c:/w/docs", false),
        ] {
            let what = format!("{folder} up {up}");
            inp.pull = Some(pulled_open(folder, up));
            let b = build(&inp, &Fixed);
            let id = hud::new_key(folder);
            let plus = hit_of(&b, &id).unwrap_or_else(|| panic!("{what}: no hit"));
            assert_eq!(plus.cursor, scene::HAND, "{what}");
            let [x, _, w, h] = shown_box(plus);
            assert_eq!((x, w, h), (12.0, 112.0, TILE_H as f32), "{what}");
            // the hit is above the frame's and the divider's, which are under it
            let order = |id: &str| b.prims.iter().position(|p| p.kind == 3 && &*p.id == id);
            assert!(order(&id) > order("frame"), "{what}");
            assert!(order(&id) > order(&format!("div:{id}")), "{what}");
            if !up {
                assert_eq!(b.height, rest.height + TILE_H, "{what}: room for it");
            }
        }
        let mut refused = pulled_open("c:/w/api", false);
        refused.refused = true;
        inp.pull = Some(refused);
        let b = build(&inp, &Fixed);
        let plus = hit_of(&b, &hud::new_key("c:/w/api")).unwrap();
        assert_eq!(plus.cursor, scene::ARROW);
        inp.pull = Some(pull_of("c:/w/api", false, 30.0));
        assert!(hit_of(&build(&inp, &Fixed), &hud::new_key("c:/w/api")).is_none());
    }

    /// The "+" is two black bars at the slot's middle, dimmed while locked;
    /// the slot being opened with the wheel has no "+" but the wheel.
    #[test]
    fn the_slot_has_a_plus_or_the_opening_wheel() {
        let s = two_folders();
        let id = hud::new_key("c:/w/api");
        let bars = |b: &Built| -> Vec<(f32, f32, u8)> {
            b.prims
                .iter()
                .filter(|p| p.kind == 0 && p.fill.red() == 0 && p.fill.green() == 0)
                .filter(|p| p.fill.blue() == 0 && p.fill.alpha() > 0)
                .filter(|p| p.w <= 12.0 && p.h <= 12.0 && (p.w == 1.6 || p.h == 1.6))
                .map(|p| (p.x + p.w / 2.0, p.y + p.h / 2.0, p.fill.alpha()))
                .collect()
        };
        let mut inp = input(&s);
        inp.pull = Some(pulled_open("c:/w/api", false));
        let plus = bars(&build(&inp, &Fixed));
        // both bars cross at the slot's middle: its width's, 48 + 18 down
        assert_eq!(plus.len(), 2, "{plus:?}");
        assert!(
            plus.iter()
                .all(|b| b.0 == 12.0 + 56.0 && b.1 == 26.0 + DIV as f32 + 18.0)
        );
        assert!(plus.iter().all(|b| b.2 == 255));
        let mut locked = pulled_open("c:/w/api", false);
        locked.refused = true;
        inp.pull = Some(locked);
        let dim = bars(&build(&inp, &Fixed));
        assert_eq!(dim.len(), 2);
        assert!(dim.iter().all(|b| b.2 < 255), "dim");
        // the wheel in its place, turning
        let at = |turn: f64| {
            let mut inp = input(&s);
            inp.pull = Some(pulled_open("c:/w/api", false));
            inp.opening = Some((id.as_str(), turn));
            build(&inp, &Fixed)
        };
        assert!(bars(&at(0.0)).is_empty(), "no plus under the wheel");
        assert_ne!(
            format!("{:?}", at(0.0).prims),
            format!("{:?}", at(0.25).prims)
        );
    }

    /// A chat's tile moved by a pull keeps its rect and its ring in step.
    #[test]
    fn a_slid_chat_is_rung_where_it_is_drawn() {
        let s = two_folders();
        let rest = build(&input(&s), &Fixed);
        let mut inp = input(&s);
        inp.pull = Some(pull_of("c:/w/api", false, 20.0));
        let b = build(&inp, &Fixed);
        assert_eq!(b.items.len(), rest.items.len());
        for (a, r) in b.items.iter().zip(&rest.items) {
            assert_eq!(a.rect[1], r.rect[1] + 20.0);
            assert_eq!(a.tile.unwrap()[1], r.tile.unwrap()[1] + 20.0);
        }
    }

    /// A divider pulled down: the slot opening under it, partly (the "+" cut
    /// to what is open).
    #[test]
    fn golden_panel_pull_down() {
        golden_of("panel-pull-down", &two_folders(), |i| {
            i.pull = Some(pull_of("c:/w/api", false, 24.0));
        });
    }

    /// WEB's divider pulled up and let go open: API's group and the divider
    /// slid up, the "+" in the slot under WEB's divider.
    #[test]
    fn golden_panel_pull_up_open() {
        golden_of("panel-pull-up-open", &two_folders(), |i| {
            i.pull = Some(pulled_open("c:/w/web", true));
        });
    }

    /// A folder with no `cwd`: its slot held open, the "+" locked.
    #[test]
    fn golden_panel_pull_refused() {
        golden_of("panel-pull-refused", &two_folders(), |i| {
            i.pull = Some(Pull {
                refused: true,
                ..pulled_open("c:/w/api", false)
            });
        });
    }
}
