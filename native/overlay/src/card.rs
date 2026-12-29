// The hover card: what a row says when the pointer rests on its tile, as
// the WPF overlay's New-ChatOverlayCardContent words it - a usage
// gauge's provider line (Add-ChatOverlayUsage), a marker's words, or a
// chat's whose and what - in the outline Set-ChatOverlayCardShape draws
// (model::card_shape). A chat's card is from its model, which the host
// writes to data/card.json on the panel's `card <key>`
// (Get-ChatOverlayCardModel); a gauge's and a marker's are from their rows.
// Each line goes where WPF's StackPanel and Grid put it; a TextBlock of runs
// in more than one colour is set run by run (line, flow), its runs on one
// baseline.

pub mod ask;
pub mod compose;
pub mod daemons;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use chatq_core::pace::{FIVE_MS, Level, Pace, WEEK_MS};
use serde_json::Value;

use crate::art::{self, Shape};
use crate::bars;
use crate::clock::{self, Wall};
use crate::hud::{self, alpha};
use crate::look::Look;
use crate::model::{self, ClockSpec, DOT, eq, get, is_in, s, t};
use crate::panel::{Item, Said};
use crate::scene::{self, Draw, Font, Measure, Prim};

/// The card window's width: the body's and its tail's.
pub const WIDTH: f64 = model::CARD_WIDTH + model::CARD_TAIL;
const TAIL: f64 = model::CARD_TAIL;
// the body's padding (12, 9, 12, 10), and what it leaves for the words
const PAD_X: f64 = 12.0;
const PAD_TOP: f64 = 9.0;
const PAD_BOTTOM: f64 = 10.0;
pub const INNER: f64 = model::CARD_WIDTH - 2.0 * PAD_X;
// the grid's word column
const WORD_W: f64 = 64.0;
// a gauge's card: the room between its provider and the status
const END_GAP: f64 = 8.0;
// Character view's gauge card, the cyberdeck's RAM, in the game's 1080p
// px (the gauge window draws them 1:1, the hover card at `Gauge::CARD.k`):
// a row a window, its pips (count, height, gap, the bottom-left cut - the
// health bar's RAM row in design/cp-ui/ref/hud/s0_tl.png, 36 across the
// bar), the share of the bar they span, and the gap before its share
const RAM_ROW: f64 = 19.0;
const PIPS: usize = 36;
const PIP_H: f64 = 15.0;
const PIP_GAP: f64 = 2.65;
const PIP_SPAN: f64 = 0.965;
const PIP_CUT: f64 = 1.5;
// the gauge's icon is the level badge beside that bar: square, a third of
// it cut off at the bottom left, its stroke and its gap to the bar
const BADGE: f64 = 33.0;
const BADGE_GAP: f64 = 2.5;
const BADGE_CUT: f64 = 10.0;
const BADGE_SW: f64 = 1.8;
// and its bar is the health bar over the RAM, across the card: the grey
// line, the gap under it, the red (its bottom-right cut at 45 degrees), the
// gap down to the pips
const HP_LINE: f64 = 4.0;
const HP_GAP: f64 = 3.6;
const HP_H: f64 = 12.3;
const HP_CUT: f64 = 4.3;
const HP_UNDER: f64 = 3.0;
// a model's week's stamina line under the RAM, the game's gold one: its
// row, the line's height in it, the gap over the first
const STAM_ROW: f64 = 11.0;
const STAM_H: f64 = 3.4;
const STAM_GAP: f64 = 2.0;
// with the red drawings, the game's line starts under the badge, this far
// left of it, the bolt just left of that ("bars-stamina,health,ram.mp4":
// the badge at 70, the line at 53, the bolt's middle at 40)
const STAM_LEAD: f64 = 17.0;
const BOLT_DX: f64 = 13.0;
// the gauge's words, one at each bar's right in a column of their own as
// the game's health number stands: the column, its gap to the bars; the
// fonts, in the hud face, and the badge's letters
const WORDS_COL: f64 = 96.0;
const WORDS_GAP: f64 = 8.0;
const LABEL_FONT: f64 = 11.0;
const NOTE_FONT: f64 = 11.0;
const SHARE_FONT: f64 = 12.5;
const LETTER_FONT: f64 = 18.0;
/// The width of the gauge window's bar: the game's red bar, x 105.3-373.8.
const GAUGE_BAR: f64 = 268.5;
// Character view's card: the icon column left of the body, the icon in it
// and its cut, the label over the body, the outline's cut, and the bar
// under the body (its gap, its height)
const ICON_COL: f64 = 30.0;
const ICON: f64 = 22.0;
const ICON_CUT: f64 = 4.0;
const LABEL_H: f64 = 12.0;
const CUT: f64 = 8.0;
const BAR_GAP: f64 = 6.0;
const BAR_H: f64 = hud::TIMER_H;
// what comes down under a tracker's floating titles, its box's top a third
// of the way
const SPLIT_GAP: f64 = 12.0;
// a letters glyph's line, LETTER_FONT in the hud face
const GLYPH_H: f64 = 22.0;
// how far the tracker's titles stand from the character's edge
const TEXT_GAP: f64 = 8.0;
/// The head of Character view's card: its colour, glyph and label, and
/// the share left, 1 to 0, of what it counts down (hud::card_head).
pub struct Head {
    pub tone: u32,
    pub glyph: Glyph,
    pub label: String,
    pub bar: Option<f64>,
}

/// How a gauge card is drawn: the scale its game-1080p geometry is drawn
/// at, its body's width (the bars and their words' column), whether the
/// red drawings stand round its bars (bars::decor), and whether it is the
/// hover card's text line (card::usage, boxed, as before the bars) instead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gauge {
    pub k: f64,
    pub bar: f64,
    pub decor: bool,
    pub text_line: bool,
}

impl Gauge {
    /// the hover card: its size kept
    pub const CARD: Gauge = Gauge {
        k: 0.82,
        bar: INNER,
        decor: false,
        text_line: true,
    };
    /// the gauge window: the game's 1080p, its bars the game's width
    pub const WINDOW: Gauge = Gauge {
        k: 1.0,
        bar: GAUGE_BAR + WORDS_GAP + WORDS_COL,
        decor: true,
        text_line: false,
    };
}

/// What the icon box holds.
pub enum Glyph {
    /// a gauge's letters
    Letters(String),
    /// a chat's: no box, its state as the tracker's badge on the
    /// objective's first line, which the body draws (quest)
    Quest(Sign),
    /// a reload's or a note's that only tells: the game's boxed arrow, as
    /// beside its job's update. The ask's too, whose dialog has its own
    /// picture in its place
    Arrow,
    /// a note that warns: the game's ATTENTION triangle, no box
    Warn,
}

/// A chat's state as Character view's card shows it, in place of the word:
/// the tracker's badge in the colour of the todo it is most like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    /// at work: yellow, lit, an empty box
    Working,
    /// needs you: yellow, lit, a filled badge with its '!'
    Needs,
    /// finished and not read: red, unlit, a filled badge with its '!'
    Unread,
    /// finished and read: red, unlit, an empty box
    Done,
    /// cut off: green, half lit, a filled badge with its '!'
    Cut,
    /// queued: green, unlit, no badge
    Queued,
}

/// How far back a chat's talk is read: what its top line says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Older {
    /// nothing asked, or the answer is in: no line
    #[default]
    More,
    /// an ask for earlier messages is out
    Loading,
    /// the ask went unanswered: the wheel asks again
    Failed,
    /// the wheel went up past the first message
    Start,
}

/// What a card is for, and when.
pub struct In<'a> {
    pub row: &'a Value,
    /// a chat's model as data/card.json has it (Get-ChatOverlayCardModel)
    pub model: Option<&'a Value>,
    /// a chat's card opened out: its body from the model, under the head the
    /// row gives it. Shut, or open with no model yet, it is the head alone
    pub open: bool,
    /// the chip's last open or delete, said on the card of the chat it is
    /// about
    pub said: Option<&'a Said>,
    pub look: &'static Look,
    pub opacity: f64,
    pub now_ms: i64,
    pub wall: Wall<'a>,
    /// Character view's: a label over the body, an icon left of it, a bar
    /// under it, and no tail; None is the panel's card
    pub head: Option<Head>,
    /// the quest tracker's motion; None is every row at rest
    pub motion: Option<Motion>,
    /// device pixels a unit: the window's scale factor, 1.0 in the tests.
    /// The tracker's line tops and the offsets they are drawn under sit on
    /// whole device pixels (`hud::dev`)
    pub scale: f64,
    /// a gauge's bars in motion (bars.rs): when each last changed, so it
    /// plays its drop; None is every bar at rest
    pub fx: Option<&'a bars::Fx>,
    /// how a gauge's head is drawn (ram)
    pub gauge: Gauge,
    /// a quest row's card: its row shows the tracker's titles already, so
    /// the card is the box under them alone, and nothing until it has one
    pub bare: bool,
    /// how far the talk is scrolled back from its newest, units (Talk): 0
    /// the newest at the foot, as a phone opens its messages
    pub scroll: f64,
    /// the runs of calls in its stream drawn opened out, by their keys
    /// (run_key); the rest of the runs are folded to a chip
    pub open_runs: &'a [String],
    /// the row's answers, drawn as unsent replies at the foot of its card
    /// (model::card_replies): a cut-off chat's open one in either view, the
    /// ask's, a reload's and a task's in Panel view alone - Character view
    /// has the speech box and the keys for those
    pub replies: &'a [model::Reply],
    /// the reply under the pointer, by id: lit
    pub reply_lit: Option<&'a str>,
    /// the reply clicked, by id: drawn as sent, saying it is sending, and
    /// the others that take a click gone, until the row's state moves on
    pub reply_sent: Option<&'a str>,
    /// what the talk's top line says of earlier messages (Older)
    pub older: Older,
    /// the message box at an open chat's foot; None for a card with none
    pub compose: Option<&'a compose::Compose>,
    /// the question the chat waits on, its choices at the card's foot
    pub ask: Option<&'a ask::AskView>,
    /// the last one answered from here: your turn holding it keeps its ticks
    pub answered: Option<&'a ask::AskView>,
}

/// A chat card's talk (its stream of messages and calls) of more than the
/// view: the prims `from..to` of the card's, cut to the view `top` (the
/// body's units) `view` tall - TALK_VIEW, up to the foot; the card's before
/// it scrolled - when the card is drawn (face, face_hud); `max` how far back
/// it scrolls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Talk {
    from: usize,
    to: usize,
    top: f64,
    view: f64,
    pub max: f64,
    /// the scroll that shows a tall choice's top, 0 with none
    opens: f64,
}
// the scroll bar right of the talk, in the body's padding
const TALK_BAR_X: f64 = 4.0;
const TALK_BAR_W: f64 = 2.0;
const TALK_BAR_MIN: f64 = 16.0;
// the button over the talk's foot that goes back to the newest: its size,
// and its gap to the view's right edge and foot
const JUMP_D: f64 = 22.0;
const JUMP_R: f64 = 5.0;
const JUMP_GAP_X: f64 = 2.0;
const JUMP_GAP_Y: f64 = 8.0;

impl Talk {
    /// The card's prim `i`, drawn `dy` below the body's units, cut to the
    /// view if it is the talk's: what is scrolled out neither shows nor
    /// takes the pointer. Only up and down: a slide's x leaves it whole.
    fn cut(&self, i: usize, p: &mut Prim, dy: f64) {
        if (self.from..self.to).contains(&i) {
            scene::cut(
                std::slice::from_mut(p),
                (-1.0e5, self.top + dy, 2.0e5, self.view),
            );
        }
    }
}

/// `p` moved `dx` right and `dy` down: a card's prim set where the body's
/// corner is.
fn shifted(p: &Prim, dx: f32, dy: f32) -> Prim {
    let mut p = p.clone();
    p.x += dx;
    p.y += dy;
    p
}

/// A card laid out: its words from the corner of its body's padding, and
/// its window's height.
pub struct Card {
    prims: Vec<Prim>,
    /// which prims play which part of the dialog's appear (`Appear`); None
    /// for a card that does not (a marker's)
    roles: Option<Roles>,
    pub height: f64,
    /// a gauge's
    pub usage: bool,
    /// Character view's: where its box's top is, None for no box (a
    /// tracker's titles alone float, as the game's do)
    pub boxed: Option<f64>,
    /// Character view's: the icon column left of the body. A chat's card
    /// draws no icon (its state is the tracker's badge), so it has no
    /// column: its titles and its box's words stand at the window's padding
    icon_col: f64,
    /// the `In`'s scale: the offsets the body is drawn under (`face_hud`)
    /// are rounded to whole device pixels at it
    scale: f64,
    /// a gauge's: how it is drawn (face_hud's badge), and its bar's width
    gauge: Gauge,
    inner: f64,
    /// a gauge's text face (hud::face), "" for any other card
    face: &'static str,
    /// a chat's talk that scrolls; None for one that fits
    pub talk: Option<Talk>,
    /// a gauge window's red drawings round its bars (bars::decor), in the
    /// body's units: they stay while the bars vanish and come back; and
    /// the column they take left of the badge
    deco: Vec<Prim>,
    lead: f64,
    /// a gauge's badge's level-up as it plays (bars::level_at); None at
    /// rest
    level: Option<bars::Lv>,
    /// Character view's ask: drawn as the game's confirm dialog (face_hud)
    dialog: Option<Dialog>,
}

/// Character view's ask card as the game's confirm dialog (design/cp-ui
/// hud-spec 3.8, measured off `CDPR/UI Elements/File Save.png`): the red
/// frame `frame_h` tall, its dim strip down the left, and under it the
/// timer and the two answers as key hints, display only - the speech box's
/// replies answer, keys 1 and 2 - each `(key, label, width)`.
#[derive(Clone, Debug, PartialEq)]
struct Dialog {
    frame_h: f64,
    buttons: Vec<(String, String, f64)>,
}

// the dialog's parts, card units (the File Save capture at about 0.36,
// the card's text size against the game's)
const DLG_STRIP: f64 = 8.0;
const DLG_LEAD: f64 = DLG_STRIP + 1.0;
const DLG_CUT: f64 = 6.0;
const DLG_STRIP_CUT: f64 = 3.0;
const DLG_GAP: f64 = 4.0;
const BTN_H: f64 = 20.0;
const BTN_GAP: f64 = 3.0;
const BTN_CUT: f64 = 5.0;
const BTN_MIN: f64 = 78.0;
const KEY_D: f64 = 12.0;
const KEY_PAD: f64 = 5.0;
const BTN_PAD_R: f64 = 8.0;
// the timer inside the frame's foot, the timed dialog's bar at the card's
// text size (its 10 by the game's 21 px rows)
const DLG_BAR_U: f64 = 0.6;
// the picture box left of the words (the capture's 223 by 127 by its
// 880 wide frame), its cut, the gap to the words, its least height; the
// words' width, the card as wide as with its icon column
const PIC_W: f64 = 80.0;
const PIC_GAP: f64 = 10.0;
const PIC_CUT: f64 = 6.0;
const PIC_MIN: f64 = 44.0;
const DLG_INNER: f64 = INNER + ICON_COL - PIC_W - PIC_GAP;
const DLG_FONT: f64 = 12.0;

/// The dialog's words (Dialog), in the game's one size and red: its word
/// as a question, then each line, every one in sentence case as the
/// game's, wrapped to the words' width. Their height.
fn dialog_text(d: &mut Draw, m: &dyn Measure, look: &Look, word: &str, text: &str) -> f64 {
    let red = look.hud("hudDialogText");
    let f = Font::new(DLG_FONT);
    let sentence = |l: &str| {
        let mut c = l.chars();
        c.next().map_or_else(String::new, |h| {
            h.to_uppercase().collect::<String>() + c.as_str()
        })
    };
    let ask = word.to_lowercase();
    let mut y: f64 = 0.0;
    for ln in std::iter::once(ask.as_str())
        .chain(text.split('\n'))
        .filter(|l| !l.is_empty())
        .map(sentence)
    {
        if y > 0.0 {
            y += 2.0;
        }
        let h = m.size(&ln, f, Some(DLG_INNER), 0).1;
        d.add(scene::text(0.0, y, DLG_INNER, h, &ln, red, f, true, 0, 0));
        y += h;
    }
    y
}

fn btn_font() -> Font {
    Font::new(10.0).bold().tracking(1.0)
}

/// How far down a text's box its capitals' middle lies, by the font's size:
/// Segoe UI's, or Bahnschrift's in Character view's own face.
fn cap_mid(f: Font) -> f64 {
    f.size * if f.family.is_empty() { 0.73 } else { 0.62 }
}

/// A key or its label, `s` in capitals with their middle at `mid`: a text's
/// box is filled from its top, so one as tall as the plate or the disc sets
/// its words too high in it.
#[allow(clippy::too_many_arguments)]
fn key_text(d: &mut Draw, x: f64, mid: f64, w: f64, s: &str, ink: u32, f: Font, align: i32) {
    let y = mid - cap_mid(f);
    d.add(scene::text(
        x,
        y,
        w,
        1.5 * f.size,
        s,
        ink,
        f,
        false,
        1,
        align,
    ));
}

/// The prims of a card that play a part each of the dialog's appear: the
/// name's (the caps line, with its crosshair - the badge and letters of a
/// gauge, which `face_hud` draws, are the name too), the text's (the
/// objective and its badge, a gauge's label), and the body's, the rest
/// from `body` on: the picker's.
#[derive(Clone, Copy)]
struct Roles {
    name: (usize, usize),
    text: (usize, usize),
    body: usize,
    /// the caps' ink, which blooms as the dialog's name does
    ink: Option<usize>,
}

/// The typing of a card's titles (`hud::typed_at`) over their prims in
/// order. A line is a run of prims of one text, the copies of its haze and
/// its ink, each cut to the same letters.
struct Typing {
    line: slint::SharedString,
    /// letters typed of `line`, and of the lines after it
    now: usize,
    left: usize,
}

impl Typing {
    fn new(prims: &[Prim], step: i64) -> Typing {
        let mut was = "";
        let mut total = 0;
        for p in prims.iter().filter(|p| p.kind == 1) {
            if p.text != was {
                was = &p.text;
                total += was.chars().count();
            }
        }
        Typing {
            line: Default::default(),
            now: 0,
            left: hud::typed_at(step, total),
        }
    }

    fn cut(&mut self, p: &mut Prim) {
        if p.kind != 1 {
            return;
        }
        if p.text != self.line {
            self.line = p.text.clone();
            self.now = self.left.min(p.text.chars().count());
            self.left -= self.now;
        }
        p.text = hud::typed_part(&self.line, self.now).into();
    }
}

/// How far a card's own appear has come, in steps (`hud::step`): the line's
/// (`hud::TYPE_REST` its rest), which the card's titles - a tracker's caps
/// and objective, a gauge's badge and label - play as the dialog's line, the
/// objective and the label typed;
/// and the body's, the picker's entrance (`hud::HUB_REST`), which the open
/// card's box and what is in it, or a gauge's bars, play - None before it
/// starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appear {
    pub line: i64,
    pub body: Option<i64>,
}

impl Appear {
    /// Both at rest.
    pub const REST: Appear = Appear {
        line: hud::TYPE_REST,
        body: Some(hud::HUB_REST),
    };
}

/// The card's appear at `now` (epoch ms), its titles' begun at `shown` and
/// its body's at `body` (None: not yet). The card's own, as the dialog's,
/// whatever Windows' animations setting says.
pub fn appear(shown: i64, body: Option<i64>, now: i64) -> Appear {
    Appear {
        line: hud::step(now - shown).min(hud::TYPE_REST),
        body: body
            .filter(|&at| now >= at)
            .map(|at| hud::step(now - at).min(hud::HUB_REST)),
    }
}

/// When the appear next changes after `now`, epoch ms: the next step of the
/// titles', the body's start or its next step; none at rest.
pub fn appear_wake(shown: i64, body: Option<i64>, now: i64) -> Option<i64> {
    let titles = hud::next_step(shown, hud::TYPE_REST, now);
    let body = body.and_then(|at| {
        if now < at {
            Some(at)
        } else {
            hud::next_step(at, hud::HUB_REST, now)
        }
    });
    [titles, body].into_iter().flatten().min()
}

impl Card {
    /// The body's prims with their index, each moved to the body's corner
    /// (`dx`, `dy`) and cut to the talk's view, `cut_dy` below the body's
    /// units (Talk::cut). The two faces differ only in these three.
    fn placed(&self, dx: f32, dy: f32, cut_dy: f64) -> impl Iterator<Item = (usize, Prim)> + '_ {
        self.prims.iter().enumerate().map(move |(i, p)| {
            let mut p = shifted(p, dx, dy);
            if let Some(t) = &self.talk {
                t.cut(i, &mut p, cut_dy);
            }
            (i, p)
        })
    }

    /// The scroll to open the talk at: a choice taller than the view shows
    /// its top; 0, the newest, for any other.
    pub fn talk_opens(&self) -> f64 {
        self.talk.map_or(0.0, |t| t.opens)
    }

    /// Whether the card plays the dialog's appear (`face_hud`'s `Appear`):
    /// a chat's and a gauge's do.
    pub fn animates(&self) -> bool {
        self.roles.is_some()
    }

    /// Character view's window width: the body, and the icon column if
    /// there is one.
    pub fn hud_width(&self) -> f64 {
        self.inner + 2.0 * PAD_X + self.icon_col + self.lead
    }

    /// How far, in units, Character view's window on the stage's right may
    /// reach back over the room right of the character, `marks_right` the
    /// stage's units from its left to the character's right end
    /// (hud::Stage), so that the tracker's titles stand TEXT_GAP from the
    /// character (PAD_X in from the window, past the card's own gap). The
    /// same pull short or boxed, so the titles do not move when the card
    /// opens: the box's outline, PAD_X before them, reaches a few units over
    /// the character's edge.
    pub fn hud_pull(&self, marks_right: f64) -> f64 {
        (hud::STAGE_W - marks_right).max(0.0) + f64::from(model::CARD_GAP) + PAD_X - TEXT_GAP
    }

    /// How far, in units, Character view's window on the stage's left may
    /// reach back over the room left of the character, `art` the stage's
    /// units from its left to where the character's art begins
    /// (anim::art_left; None where it is not known, and no pull): the
    /// crosshair, which stands PAD_X in from the window's right edge, ends
    /// TEXT_GAP short of the art, as the titles stand off the character on
    /// the right. The same pull short or boxed, so the titles do not move
    /// when the card opens; the box's outline, PAD_X past the crosshair,
    /// reaches a few units over the art's edge.
    pub fn hud_pull_left(&self, art: Option<f64>) -> f64 {
        art.map_or(0.0, |edge| {
            (edge + f64::from(model::CARD_GAP) + PAD_X - TEXT_GAP).max(0.0)
        })
    }
}

/// Whether a row's card is drawn from the row alone - a gauge's, a
/// notice's, a VS Code task's - and never from the host's model, as build
/// has it.
pub fn from_row(row: &Value) -> bool {
    eq(&s(row, "kind"), "usage") || model::notice_model(row).is_some() || model::row_task(row)
}

/// The card for a row: None for a row no card is for (model::card_row). A
/// chat's is its row's head until it is open and its model has come.
pub fn build(inp: &In, m: &dyn Measure) -> Option<Card> {
    let row = inp.row;
    // a "(new chat)" row's card is its one key (App::card_target): nothing
    // of its own is drawn
    if model::row_new(row) {
        return Some(Card {
            prims: Vec::new(),
            roles: None,
            height: 0.0,
            usage: false,
            boxed: None,
            icon_col: 0.0,
            scale: inp.scale,
            gauge: inp.gauge,
            inner: INNER,
            face: "",
            talk: None,
            deco: Vec::new(),
            lead: 0.0,
            level: None,
            dialog: None,
        });
    }
    if !model::card_row(row) {
        return None;
    }
    let mut d = Draw::new(inp.opacity);
    let k = inp.scale;
    // Character view's ask is the game's confirm dialog (Dialog): no label,
    // as the game's has none
    let dialog = inp.head.is_some() && eq(&s(row, "kind"), "ask");
    // the label first, if there is one; the body below it, shifted when it
    // is laid out
    let label = inp
        .head
        .as_ref()
        .filter(|head| !head.label.is_empty() && !dialog);
    // a memory card's share in use stands as cells on its word's line, and a
    // hover card's "2m ago" on its label's: both Character view's label, drawn
    // here, or the body's own first line (notice, usage)
    let used = model::notice_model(row).and_then(|(word, _, text)| used_share(&word, &text));
    let labelled = label.is_some() && inp.gauge.text_line && eq(&s(row, "kind"), "usage");
    let from = label.map_or(0, |head| {
        let font = Font::new(10.0).bold().tracking(1.0);
        let lh = m.size(&head.label, font, None, 0).1;
        d.add(scene::text(
            0.0,
            0.0,
            INNER,
            lh,
            &head.label.to_uppercase(),
            head.tone,
            font,
            false,
            0,
            0,
        ));
        let lw = m.size(&head.label.to_uppercase(), font, None, 0).0;
        if let Some(pct) = used {
            used_cells(&mut d, m, inp, lw + USED_APART, lh, pct, head.tone);
        }
        if labelled && let Some(u) = get(row, "usage") {
            let ef = Font::new(11.0);
            let status = s(u, "status");
            let room = INNER - lw - USED_APART;
            let status = if width(m, &status, ef) > room {
                elide(m, &status, ef, room)
            } else {
                status
            };
            let (sw, sh) = m.size(&status, ef, None, 0);
            d.add(scene::text(
                INNER - sw,
                (lh - sh) / 2.0,
                sw,
                sh,
                &status,
                inp.look.argb("faint"),
                ef,
                false,
                0,
                0,
            ));
        }
        d.prims.len()
    });
    let mut split = None;
    let mut talk = None;
    let mut fit = None;
    let ram_head = inp.head.is_some() && eq(&s(row, "kind"), "usage");
    let face = if ram_head { hud::face(m) } else { "" };
    let mut deco = Draw::new(inp.opacity);
    let (h, is_usage) = if eq(&s(row, "kind"), "usage") {
        let u = get(row, "usage").filter(|u| u.is_object())?;
        // the hover card's is the text line under its USAGE label, as
        // before the gauges took bars (0.12.6); the gauge window's the bars
        let h = if inp.head.is_some() && !inp.gauge.text_line {
            ram(&mut d, &mut deco, m, inp, u, inp.gauge, face)
        } else {
            let mut h = usage(&mut d, m, inp, u, labelled);
            // Panel view's one gauge has the others here (panel::one_gauge)
            for o in model::list(row, "others") {
                let from = d.prims.len();
                h += USAGE_APART;
                let more = usage(&mut d, m, inp, o, false);
                for p in &mut d.prims[from..] {
                    p.y += h as f32;
                }
                h += more;
            }
            h
        };
        (h, true)
    } else if let Some((word, tone, text)) = model::notice_model(row) {
        // the head's label already says the word (Character view's): not
        // twice
        let word = if label.is_some_and(|hd| eq(&hd.label, &word)) {
            String::new()
        } else {
            word
        };
        // the memory card's figures: the share in use off its own line, and
        // each leak's growth in figures, the words replaced kept for a tooltip
        let (text, said) = figures_of(&s(row, "word"), &text, used);
        // Character view's is as wide as its words, up to the card's width:
        // a status box's few words in a whole card's box looked too big
        if inp.head.is_some() && eq(&s(row, "kind"), "notice") {
            let label_w = label.map_or(0.0, |hd| {
                m.size(
                    &hd.label.to_uppercase(),
                    Font::new(10.0).bold().tracking(1.0),
                    None,
                    0,
                )
                .0
            });
            let cells = used.map_or(0.0, |p| label_w + USED_APART + used_width(m, p));
            let words = notice_width(m, &word, &text, used.is_some());
            fit = Some(words.max(label_w).max(cells).min(INNER).ceil());
        }
        if dialog {
            // its words beside the picture box, at least its height, and
            // the timer inside the frame's foot under both
            let body = dialog_text(&mut d, m, inp.look, &word, &text).max(PIC_MIN);
            let bar = inp
                .head
                .as_ref()
                .and_then(|hd| hd.bar)
                .map_or(0.0, |_| DLG_GAP + hud::dev(hud::TIMER_H * DLG_BAR_U, k));
            (body + bar, false)
        } else {
            let from_words = d.prims.len();
            let h = notice(&mut d, m, inp.look, &word, &tone, &text, used.is_some());
            // no label drew the word: its line takes the cells, as
            // Character view's label does
            if let Some(pct) = used.filter(|_| label.is_none() && !word.is_empty()) {
                let wf = Font::new(10.0).bold();
                let (ww, wh) = m.size(&word, wf, None, 0);
                let argb = inp.look.argb(&tone);
                used_cells(&mut d, m, inp, ww + USED_APART, wh, pct, argb);
            }
            // a line in figures says its words as a tooltip
            for (shown, words) in &said {
                let at = d.prims[from_words..]
                    .iter()
                    .find(|p| p.kind == 1 && p.text.as_str() == shown)
                    .map(|p| [p.x, p.y, p.w, p.h].map(f64::from));
                if let Some([x, y, w, h]) = at {
                    say_hit(&mut d, inp, words, x, y, w, h);
                }
            }
            (h + panel_replies(&mut d, m, inp, h), false)
        }
    } else if model::row_task(row) {
        let (h, s) = chat_head(&mut d, m, inp, sign_of(inp), &[]);
        split = s;
        let h = task_lines(&mut d, m, inp, h);
        (h + panel_replies(&mut d, m, inp, h), false)
    } else {
        let md = inp.model.filter(|v| v.is_object());
        let (h, s, t) = match md {
            Some(md) if inp.open => chat(&mut d, m, inp, md),
            _ if is_in(&s(row, "kind"), &["session", "cutoff", "recent", "job"]) => {
                let (mut h, s) = chat_head(&mut d, m, inp, sign_of(inp), &[]);
                // Panel view's shut card alone: in Character view it would
                // give a bare quest card a box it has not now
                if inp.head.is_none() {
                    h += meta_line(&mut d, m, inp, h);
                }
                (h, s, None)
            }
            _ => return None,
        };
        split = s;
        talk = t;
        (h, false)
    };
    // the warning's lines end the body: nothing of a stream or a list after
    let warned_last = split.is_some_and(|s| s.warned == Some(h));
    // the tracker's titles float; what is under them comes down out of
    // their way into a box of its own (face_hud)
    let mut h = h;
    let float = split.map(|s| {
        if s.from < d.prims.len() {
            for p in &mut d.prims[s.from..] {
                p.y += hud::dev(SPLIT_GAP, k) as f32;
            }
            h += SPLIT_GAP;
            // the talk's view moves with its prims, here and below
            if let Some(t) = &mut talk {
                t.top += hud::dev(SPLIT_GAP, k);
            }
        }
        (s.y, s.from < d.prims.len())
    });
    // a bare card's titles go, and the box comes up into their place
    let bare = inp.bare && split.is_some();
    if let Some(s) = split.filter(|_| inp.bare) {
        if s.from >= d.prims.len() {
            return None;
        }
        let up = hud::dev(s.y + SPLIT_GAP, k);
        d.prims.drain(from..s.from);
        for p in &mut d.prims[from..] {
            p.y -= up as f32;
        }
        h -= up;
        if let Some(t) = &mut talk {
            let gone = s.from - from;
            (t.from, t.to, t.top) = (t.from - gone, t.to - gone, t.top - up);
        }
    }
    // a head has no tail, a gauge's too; the body is under its label, and
    // a bar goes under the body
    let (tail, top, foot) = match &inp.head {
        Some(head) => (
            0.0,
            if label.is_some() {
                hud::dev(LABEL_H + 2.0, k)
            } else {
                0.0
            },
            // a gauge's bar is the health bar, at the top of its body (ram)
            if dialog {
                // under the frame: the answers (its timer is inside it)
                DLG_GAP + BTN_H
            } else if head.bar.is_some() && !health(head) {
                BAR_GAP + BAR_H
            } else {
                0.0
            },
        ),
        None => (0.0, 0.0, 0.0),
    };
    // more room under them, unless the timed bar goes there
    let foot = if warned_last && foot == 0.0 {
        SAME_FOOT
    } else {
        foot
    };
    for p in d.prims[from..].iter_mut().chain(deco.prims.iter_mut()) {
        p.y += top as f32;
    }
    if let Some(t) = &mut talk {
        t.top += top;
    }
    if let Some(head) = &inp.head
        && let Some(left) = head.bar
        && !health(head)
        && !dialog
    {
        hud_bar(&mut d, inp.look, head, left, top + h + BAR_GAP, k);
    }
    // a gauge's RAM floats as the tracker's titles do
    let ram = is_usage && inp.head.is_some();
    let boxed = match float {
        _ if bare => Some(0.0),
        None if ram && !inp.gauge.text_line => None,
        None => Some(0.0),
        Some((_, false)) => None,
        Some((y, true)) => Some(PAD_TOP + top + y + SPLIT_GAP / 3.0),
    };
    let icon_col = match &inp.head {
        // the dialog's picture box
        _ if dialog => PIC_W + PIC_GAP,
        Some(Head {
            glyph: Glyph::Quest(_),
            ..
        }) => 0.0,
        Some(Head {
            glyph: Glyph::Letters(_),
            ..
        }) => (BADGE + BADGE_GAP) * inp.gauge.k,
        _ => ICON_COL,
    };
    // the parts of the card's appear: a tracker's titles and what is under
    // them, a gauge's label and its body
    let roles = match (&inp.head, split) {
        (_, Some(_)) if bare => Some(Roles {
            name: (from, from),
            text: (from, from),
            body: from,
            ink: None,
        }),
        (_, Some(s)) => Some(Roles {
            name: s.name,
            text: (s.name.1, s.from),
            body: s.from,
            ink: s.ink,
        }),
        (
            Some(Head {
                glyph: Glyph::Letters(_),
                ..
            }),
            _,
        ) if ram => Some(Roles {
            name: (0, 0),
            text: (0, from),
            body: from,
            ink: None,
        }),
        _ => None,
    };
    // the dialog's answers as the speech box words them (Stage's ask
    // replies), each as wide as its words, the game's width at least
    let dialog = dialog.then(|| {
        let go = format!("continue {}", model::n(row, "count")).to_uppercase();
        let buttons = [("1", go), ("2", "LEAVE THEM".to_string())]
            .into_iter()
            .map(|(key, label)| {
                let lw = m.size(&label, btn_font(), None, 0).0;
                let w = (KEY_PAD + KEY_D + KEY_PAD + lw + BTN_PAD_R)
                    .ceil()
                    .max(BTN_MIN);
                (key.to_string(), label, w)
            })
            .collect();
        Dialog {
            frame_h: tail + PAD_TOP + top + h + PAD_BOTTOM,
            buttons,
        }
    });
    Some(Card {
        prims: d.prims,
        roles,
        height: tail + PAD_TOP + top + h + foot + PAD_BOTTOM,
        usage: is_usage,
        boxed,
        icon_col,
        scale: k,
        gauge: inp.gauge,
        inner: if ram_head {
            inp.gauge.bar
        } else if dialog.is_some() {
            DLG_INNER
        } else {
            fit.unwrap_or(INNER)
        },
        face,
        talk,
        lead: if ram_head && inp.gauge.decor {
            bars::DECOR_W * inp.gauge.k
        } else if dialog.is_some() {
            // the dialog's strip down its left
            DLG_LEAD
        } else {
            0.0
        },
        deco: deco.prims,
        level: inp
            .fx
            .filter(|_| ram_head && !inp.gauge.text_line)
            .and_then(|fx| {
                let p = get(row, "usage").map(|u| s(u, "provider"))?;
                fx.levels.get(p.trim().to_lowercase().as_str())
            })
            .and_then(|l| bars::level_at(inp.now_ms.saturating_sub(l.at))),
        dialog,
    })
}

/// The bar under a Character view card's body, the reply timer's
/// (hud::timer_bar) across it: the ask's (the one arrow with a bar) in
/// the timer's reds, a chat's countdown in its `tone`, the outline and ring
/// that tone dimmed; on whole device pixels at `scale`.
fn hud_bar(d: &mut Draw, look: &Look, head: &Head, left: f64, y: f64, scale: f64) {
    let tones = if matches!(head.glyph, Glyph::Arrow) {
        (
            look.hud("hudTimer"),
            look.hud("hudTimerEdge"),
            look.hud("hudTimerRing"),
        )
    } else {
        let t = head.tone;
        (t, alpha(t, 0.85), alpha(t, 0.45))
    };
    hud::timer_bar(d, 0.0, y, INNER, left, 1.0, scale, tones);
}

/// Whether a head's bar is the health bar: a gauge's, over its RAM.
fn health(head: &Head) -> bool {
    matches!(head.glyph, Glyph::Letters(_))
}

/// A gauge card's health bar, the game's, `w` wide from `x` at `y`: the
/// dark track, and over it the `left` share in `lit`, its bottom-right
/// corner cut. Its height.
#[allow(clippy::too_many_arguments)]
fn health_bar(
    d: &mut Draw,
    look: &Look,
    y: f64,
    left: f64,
    lit: u32,
    x: f64,
    w: f64,
    g: f64,
) -> f64 {
    let red = |w: f64| art::chamfer(x, y, w, HP_H * g, 0.0, 0.0, HP_CUT * g, 0.0);
    d.add_opt(scene::path(
        &red(w),
        look.argb("track"),
        0,
        0.0,
        false,
        false,
    ));
    let on = w * left.clamp(0.0, 1.0);
    if on >= 1.0 {
        d.add_opt(scene::path(&red(on), lit, 0, 0.0, false, false));
    }
    HP_H * g
}

/// The dialog's picture, the game's save disk laid as its capture lays it:
/// the quest banners' shard at rest (banner::red_shard), all red, lying
/// flat seen from above at an angle - its length down to the right, its
/// width up to the right - over a red glow; fitted `w` by `h` about
/// `(cx, cy)`.
fn save_disk(d: &mut Draw, cx: f64, cy: f64, w: f64, h: f64, red: u32) {
    // the capture's slab: its near corner, its width and its length
    // (405 by 230 in all)
    const O: (f64, f64) = (0.0, 85.0);
    const S: (f64, f64) = (140.0, -85.0);
    const L: (f64, f64) = (265.0, 145.0);
    let s = (w / 405.0).min(h / 230.0);
    let (ox, oy) = (cx - 202.5 * s, cy - 115.0 * s);
    let at = |a: f64, b: f64| {
        (
            ox + s * (O.0 + a * S.0 + b * L.0),
            oy + s * (O.1 + a * S.1 + b * L.1),
        )
    };
    let corners = [at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)];
    if let Some(glow) = scene::path(&Shape::poly(&corners), red, 0, 0.0, false, false) {
        for c in hud::bloom_copies(&glow, alpha(red, 0.3)) {
            d.add(c);
        }
    }
    crate::banner::red_shard(d, corners);
}

/// The game's fold mark about (cx, cy), its tip toward `(dx, dy)`, `s` from
/// base to tip: a triangle's thin line, the base a little up its two sides,
/// which end past it, its inside `fill`.
pub(crate) fn fold_mark(
    d: &mut Draw,
    (cx, cy): (f64, f64),
    (dx, dy): (f64, f64),
    s: f64,
    tone: u32,
    fill: u32,
) {
    const HALF: f64 = 0.57;
    const FOOT: f64 = 0.11;
    let at = |a: f64, b: f64| (cx + s * (a * dx - b * dy), cy + s * (a * dy + b * dx));
    let tip = at(0.5, 0.0);
    let base = |b: f64| at(FOOT - 0.5, b * HALF * (1.0 - FOOT));
    if fill != 0 {
        let inside = Shape::poly(&[tip, base(1.0), base(-1.0)]);
        d.add_opt(scene::path(&inside, fill, 0, 0.0, false, false));
    }
    let lines = Shape::from_figures(&[
        (vec![at(-0.5, -HALF), tip, at(-0.5, HALF)], false),
        (vec![base(-1.0), base(1.0)], false),
    ]);
    d.add_opt(scene::path(&lines, 0, tone, 1.2, false, true));
}

/// The way a fold's mark points: down when open, right when shut.
fn fold_way(open: bool) -> (f64, f64) {
    if open { (0.0, 1.0) } else { (1.0, 0.0) }
}

/// The game's ATTENTION mark in the `side` square at (x, y), all in `tone`:
/// a triangle's thin line, heavier at its three corners, round a `!`.
pub(crate) fn attention(d: &mut Draw, x: f64, y: f64, side: f64, tone: u32) {
    const LINE: f64 = 1.4;
    const HEAVY: f64 = 2.6;
    // how far the heavy line runs down each side from its corner
    const RUN: f64 = 0.26;
    let i = HEAVY / 2.0;
    let (cx, top, foot) = (x + side / 2.0, y + 0.06 * side + i, y + 0.92 * side - i);
    let tri = [(cx, top), (x + side - i, foot), (x + i, foot)];
    d.add_opt(scene::path(&Shape::poly(&tri), 0, tone, LINE, false, true));
    let along = |a: (f64, f64), b: (f64, f64)| (a.0 + RUN * (b.0 - a.0), a.1 + RUN * (b.1 - a.1));
    let corners: Vec<_> = (0..3)
        .map(|k| {
            let (a, p, b) = (tri[(k + 2) % 3], tri[k], tri[(k + 1) % 3]);
            (vec![along(p, a), p, along(p, b)], false)
        })
        .collect();
    let corners = Shape::from_figures(&corners);
    d.add_opt(scene::path(&corners, 0, tone, HEAVY, false, true));
    let bang = |at: f64, h: f64| scene::rect(cx - 1.0, y + at * side, 2.0, h, 0.0, tone, 0, 0.0);
    d.add(bang(0.38, 0.24 * side));
    d.add(bang(0.68, 2.0));
}

/// Another chat that edits a file this one does, as a row's "sameFile"
/// says.
struct SameFile {
    file: String,
    title: String,
}

fn same_file(row: &Value) -> Option<SameFile> {
    let v = get(row, "sameFile")?;
    let file = s(v, "file");
    (!file.is_empty()).then(|| SameFile {
        file,
        title: s(v, "title"),
    })
}

/// `row` with the "sameFile" its chat's row has now, `live`: a card up
/// keeps the row it was hovered with, and the warning comes and goes after.
pub(crate) fn with_same_file<'a>(row: &'a Value, live: Option<&Value>) -> Cow<'a, Value> {
    let Some(live) = live else {
        return Cow::Borrowed(row);
    };
    let now = get(live, "sameFile");
    if get(row, "sameFile") == now {
        return Cow::Borrowed(row);
    }
    let mut out = row.clone();
    if let Some(o) = out.as_object_mut() {
        match now {
            Some(v) => o.insert("sameFile".into(), v.clone()),
            None => o.remove("sameFile"),
        };
    }
    Cow::Owned(out)
}

/// The same-file warning's mark, its side; what it takes of a quest row's
/// title, the gaps with it; and the dark edge under it, for a bright
/// wallpaper.
const WARN: f64 = 14.0;
const WARN_W: f64 = 20.0;
const WARN_SHADE: u32 = 0x9900_0000;

/// The same-file warning's mark, `WARN` wide from `x` about `cy`: a
/// triangle's line round a `!`. Its own, not `attention`, whose fixed
/// strokes run together this small. The bang's edges are on whole device
/// pixels at `scale`.
fn warn_mark(d: &mut Draw, x: f64, cy: f64, scale: f64) {
    let dev = |v: f64| hud::dev(v, scale);
    let (x, y) = (dev(x), dev(cy - WARN / 2.0));
    let tri = Shape::poly(&[
        (x + WARN / 2.0, y + 0.9),
        (x + WARN - 0.8, y + 12.5),
        (x + 0.8, y + 12.5),
    ]);
    d.add_opt(scene::path(&tri, 0, WARN_SHADE, 3.3, false, true));
    d.add_opt(scene::path(&tri, 0, QUEST_YELLOW, 1.3, false, true));
    let w = dev(1.7);
    let left = dev(x + (WARN - w) / 2.0);
    for (top, foot) in [(5.0, 8.0), (9.0, 10.7)] {
        let (top, foot) = (dev(y + top), dev(y + foot));
        d.add(scene::rect(
            left,
            top,
            w,
            foot - top,
            0.0,
            QUEST_YELLOW,
            0,
            0.0,
        ));
    }
}

/// Between the objective and the warning's lines under it.
const SAME_TOP: f64 = 2.0;
/// The room added under the warning's lines when they end the box: with the
/// card's own foot, as much as stands between them and the objective above.
const SAME_FOOT: f64 = SAME_TOP + SPLIT_GAP - PAD_BOTTOM;

/// The warning's two lines on Character view's card from `y`: the mark in
/// the badges' column, then the file and the other chat's title in `cyan`,
/// hung where the objective is, one line each. Where they end.
#[allow(clippy::too_many_arguments)]
fn same_file_lines(
    d: &mut Draw,
    m: &dyn Measure,
    face: &'static str,
    w: &SameFile,
    cyan: u32,
    y: f64,
    scale: f64,
) -> f64 {
    let q = &CARD_Q;
    let dev = |v: f64| hud::dev(v, scale);
    let f = Font::new(12.0).weight(400).face(face);
    let h = m.size("Ag", f, None, 0).1;
    let room = INNER - q.text_x;
    let mut end = y + SAME_TOP;
    warn_mark(d, q.badge_x, dev(end) + h / 2.0, scale);
    let file = elide_mid(m, "", &w.file, " is also edited by", f, room);
    let mut title = w.title.clone();
    if width(m, &title, f) > room {
        // no space left before the ellipsis
        let cut = elide(m, &title, f, room);
        title = format!("{}\u{2026}", cut.trim_end_matches('\u{2026}').trim_end());
    }
    for (text, ink) in [(file, QUEST_YELLOW), (title, cyan)] {
        if text.trim().is_empty() {
            continue;
        }
        d.add(scene::text(
            dev(q.text_x),
            dev(end),
            room,
            h,
            &text,
            ink,
            f,
            false,
            0,
            0,
        ));
        end += h;
    }
    end
}

/// The ask's confirm dialog round its words (Dialog): the dim strip down
/// its left, cut at its foot's left; the frame, dark and edged red, cut at
/// its bottom right only; in it the picture box left of the words, edged
/// red and cut at its bottom right, the save disk in it (save_disk), and, if
/// timed, the timer's `left` share across the frame's foot under both;
/// under the frame the answers, right-aligned to it as the game's: each a
/// dark plate edged in dull cyan, cut at its bottom right, its key in a
/// cyan disc and its label in the dialog's red.
fn dialog_frame(d: &mut Draw, look: &Look, card: &Card, dg: &Dialog, left: Option<f64>) {
    let k = card.scale;
    let (edge, red) = (look.hud("hudDialogEdge"), look.hud("hudDialogText"));
    let right = card.hud_width();
    let fh = dg.frame_h;
    let strip = art::chamfer(
        0.5,
        0.5,
        DLG_STRIP - 1.0,
        fh - 1.0,
        0.0,
        0.0,
        0.0,
        DLG_STRIP_CUT,
    );
    d.add_opt(scene::path(
        &strip,
        look.hud("hudDialogStrip"),
        edge,
        1.0,
        false,
        false,
    ));
    let frame = art::chamfer(
        DLG_LEAD + 0.5,
        0.5,
        right - DLG_LEAD - 1.0,
        fh - 1.0,
        0.0,
        0.0,
        DLG_CUT,
        0.0,
    );
    d.add_opt(scene::path(
        &frame,
        look.hud("hudDialogFill"),
        edge,
        1.0,
        false,
        false,
    ));
    // the timer's room at the frame's foot
    let bar_h = hud::dev(hud::TIMER_H * DLG_BAR_U, k);
    let bar_room = left.map_or(0.0, |_| DLG_GAP + bar_h);
    let (px, py) = (hud::dev(DLG_LEAD + PAD_X, k), hud::dev(PAD_TOP, k));
    let ph = hud::dev(fh - PAD_BOTTOM - bar_room, k) - py;
    let pic = art::chamfer(
        px + 0.5,
        py + 0.5,
        PIC_W - 1.0,
        ph - 1.0,
        0.0,
        0.0,
        PIC_CUT,
        0.0,
    );
    d.add_opt(scene::path(&pic, alpha(red, 0.06), edge, 1.0, false, false));
    save_disk(
        d,
        px + PIC_W / 2.0,
        py + ph / 2.0,
        PIC_W - 8.0,
        ph - 8.0,
        red,
    );
    if let Some(left) = left {
        let tones = (
            look.hud("hudTimer"),
            look.hud("hudTimerEdge"),
            look.hud("hudTimerRing"),
        );
        let y = hud::dev(fh - PAD_BOTTOM, k) - bar_h;
        let w = hud::dev(right - PAD_X, k) - px;
        hud::timer_bar(d, px, y, w, left, DLG_BAR_U, k, tones);
    }
    let row_w: f64 = dg.buttons.iter().map(|b| b.2).sum::<f64>()
        + BTN_GAP * dg.buttons.len().saturating_sub(1) as f64;
    let y = hud::dev(fh + DLG_GAP, k);
    let mut x = hud::dev(right - row_w, k);
    for (key, label, w) in &dg.buttons {
        let plate = art::chamfer(
            x + 0.5,
            y + 0.5,
            w - 1.0,
            BTN_H - 1.0,
            0.0,
            0.0,
            BTN_CUT,
            0.0,
        );
        d.add_opt(scene::path(
            &plate,
            look.hud("hudDialogFill"),
            look.hud("hudKeyEdge"),
            1.0,
            false,
            false,
        ));
        let (kx, ky) = (x + KEY_PAD, y + (BTN_H - KEY_D) / 2.0);
        d.add(scene::rect(
            kx,
            ky,
            KEY_D,
            KEY_D,
            KEY_D / 2.0,
            look.hud("hudKey"),
            0,
            0.0,
        ));
        let mid = y + BTN_H / 2.0;
        let ink = look.hud("hudDialogFill") | 0xFF00_0000;
        key_text(d, kx, mid, KEY_D, key, ink, Font::new(8.0).bold(), 1);
        let lx = kx + KEY_D + KEY_PAD;
        let lw = w - (lx - x) - BTN_PAD_R;
        key_text(d, lx, mid, lw, label, red, btn_font(), 1);
        x += w + BTN_GAP;
    }
}

/// Character view's card drawn: its outline, the game's inbox window - cut
/// at the top left only, the other corners square, never rounded - filled
/// 'frame' and edged 'trim', the top edge twice as thick as the sides', from
/// its `boxed` top (none under a tracker's titles); the icon box at its
/// corner, with its glyph, in the head's tone (a warning's mark with no box,
/// a chat's badge the body has drawn); and the body past the icon column. There is no tail: the card
/// sits by its row.
///
/// `appear` is how far the card's own appear has come (None, or a card that
/// plays none: at rest): as the dialog's, the titles play its line (the
/// name's x offset, strength and bloom, the text typed; every
/// offset on a whole device pixel at the card's scale), and the body its
/// picker's entrance - the box wiped in from the left, everything in it
/// faded in and slid in from the left - nothing before it starts.
pub fn face_hud(
    card: &Card,
    look: &Look,
    head: &Head,
    opacity: f64,
    appear: Option<Appear>,
) -> Vec<Prim> {
    let mut d = Draw::new(opacity);
    let k = card.scale;
    let ap = appear
        .filter(|_| card.roles.is_some())
        .unwrap_or(Appear::REST);
    let (nx, na, bloom) = hud::line_at(ap.line);
    // the dialog's name keeps a faint bloom at rest; the card's caps keep
    // their haze alone, the static drawing, so the bloom goes with the
    // line's last step
    let bloom = if ap.line < hud::LINE_REST { bloom } else { 0.0 };
    let name_dx = hud::dev(nx, k) as f32;
    let (wipe, fade, slide) = ap.body.map_or((1.0, 1.0, 0.0), hud::hub_at);
    let (fade, slide_dx) = (fade as f32, hud::dev(slide, k) as f32);
    if let Some(dg) = &card.dialog {
        dialog_frame(&mut d, look, card, dg, head.bar);
    } else if let Some(top) = card.boxed.filter(|_| ap.body.is_some()) {
        let from = d.prims.len();
        let w = if wipe < 1.0 {
            hud::dev(card.hud_width() * wipe, k)
        } else {
            card.hud_width()
        };
        let outline = art::chamfer(
            0.5,
            top + 0.5,
            w - 1.0,
            card.height - top - 1.0,
            CUT,
            0.0,
            0.0,
            0.0,
        );
        d.add_opt(scene::path(
            &outline,
            look.argb("frame"),
            look.argb("trim"),
            1.0,
            false,
            false,
        ));
        // the second unit of the top edge, from the cut's end to the side's
        // inner edge
        d.add(scene::rect(
            CUT,
            top + 1.0,
            w - CUT - 1.0,
            1.0,
            0.0,
            look.argb("trim"),
            0,
            0.0,
        ));
        for p in &mut d.prims[from..] {
            p.opacity *= fade;
            p.x += slide_dx;
        }
    }
    let name_from = d.prims.len();
    // a gauge's badge: its scale, stroke and side
    let (gk, sw, b) = (card.gauge.k, BADGE_SW * card.gauge.k, BADGE * card.gauge.k);
    // its level-up (bars::level_at): the badge scaled about its middle,
    // the cyan flood, the letters' and the chevron's strength, its rise
    let lv = card.level.unwrap_or(bars::Lv {
        scale: 1.0,
        letters: 1.0,
        up: 0.0,
        rise: 0.0,
        flood: 0.0,
    });
    let (cx, cy, bs) = (PAD_X + card.lead + b / 2.0, PAD_TOP + b / 2.0, b * lv.scale);
    let cyan = look.argb("text");
    // on the flood the marks go dark
    let dark = look.argb("frame") | 0xFF00_0000;
    match head.glyph {
        Glyph::Quest(_) => {}
        // a gauge's is the level badge, in the RAM's teal
        Glyph::Letters(_) => {
            let badge = art::chamfer(
                cx - bs / 2.0 + sw / 2.0,
                cy - bs / 2.0 + sw / 2.0,
                bs - sw,
                bs - sw,
                0.0,
                0.0,
                0.0,
                BADGE_CUT * gk * lv.scale,
            );
            d.add_opt(scene::path(
                &badge,
                look.argb("frame"),
                look.argb("ram"),
                sw,
                false,
                false,
            ));
            if lv.flood > 0.0
                && let Some(f) = scene::path(
                    &badge,
                    alpha(cyan, lv.flood),
                    alpha(cyan, lv.flood),
                    sw,
                    false,
                    false,
                )
            {
                // the glow from the fill alone: a copy keeps its source's
                // stroke, which would stand as a hard rim
                if let Some(haze) = scene::path(&badge, cyan, 0, 0.0, false, false) {
                    for c in hud::bloom_copies(&haze, alpha(cyan, 0.5 * lv.flood)) {
                        d.add(c);
                    }
                }
                d.add(f);
            }
            if lv.up > 0.0 {
                // the chevron, white on the box and dark on the flood,
                // rising from under the middle into it
                let (w, h, th) = (0.42 * bs, 0.26 * bs, 0.15 * bs);
                let my = cy + (1.0 - lv.rise) * 0.3 * bs;
                let up = Shape::poly(&[
                    (cx, my - h / 2.0),
                    (cx + w / 2.0, my + h / 2.0 - th),
                    (cx + w / 2.0, my + h / 2.0),
                    (cx, my - h / 2.0 + th),
                    (cx - w / 2.0, my + h / 2.0),
                    (cx - w / 2.0, my + h / 2.0 - th),
                ]);
                let ink = hud::mix(look.argb("drop-edge"), dark, lv.flood);
                d.add_opt(scene::path(&up, alpha(ink, lv.up), 0, 0.0, false, false));
            }
        }
        // the dialog's is in its picture box (dialog_frame)
        Glyph::Arrow if card.dialog.is_some() => {}
        Glyph::Arrow => {
            let x = PAD_X + card.lead;
            let cut = ICON / 3.0;
            let icon = art::chamfer(x, PAD_TOP, ICON, ICON, 0.0, 0.0, 0.0, cut);
            d.add_opt(scene::path(&icon, 0, head.tone, 1.4, false, false));
        }
        Glyph::Warn => attention(&mut d, PAD_X + card.lead, PAD_TOP, ICON, head.tone),
    }
    match &head.glyph {
        Glyph::Letters(t) => d.add(scene::text(
            cx - bs / 2.0,
            cy - GLYPH_H * gk * lv.scale / 2.0,
            bs,
            GLYPH_H * gk * lv.scale,
            t,
            alpha(hud::mix(look.argb("ram"), dark, lv.flood), lv.letters),
            Font::new(LETTER_FONT * gk * lv.scale)
                .weight(600)
                .face(card.face),
            false,
            1,
            1,
        )),
        Glyph::Quest(_) | Glyph::Warn => {}
        Glyph::Arrow if card.dialog.is_some() => {}
        Glyph::Arrow => {
            let (cx, cy) = (PAD_X + card.lead + ICON / 2.0, PAD_TOP + ICON / 2.0);
            // a heavy chevron, a little right of the middle
            let at = |x: f64, y: f64| (cx + x * ICON, cy + y * ICON);
            let g = Shape::poly(&[
                at(-0.13, -0.29),
                at(0.05, -0.29),
                at(0.25, 0.0),
                at(0.05, 0.29),
                at(-0.13, 0.29),
                at(0.05, 0.0),
            ]);
            d.add_opt(scene::path(&g, head.tone, 0, 0.0, false, false));
        }
    }
    // the gauge's badge and letters are its name: the line's offset and
    // strength, the letters' bloom behind them
    let bloomed = (bloom > 0.0 && matches!(head.glyph, Glyph::Letters(_))).then(|| {
        hud::bloom_copies(
            &d.prims[d.prims.len() - 1],
            alpha(look.argb("ram"), 0.75 * bloom),
        )
    });
    for p in &mut d.prims[name_from..] {
        p.opacity *= na as f32;
        p.x += name_dx;
    }
    if let Some(copies) = bloomed {
        let at = d.prims.len() - 1;
        d.prims.splice(
            at..at,
            copies.into_iter().map(|mut c| {
                c.x += name_dx;
                c
            }),
        );
    }
    let mut typed = card.roles.map(|r| {
        let texts = &card.prims[r.text.0..r.text.1.max(r.text.0)];
        Typing::new(texts, ap.line)
    });
    // the body's corner on a whole device pixel, so its lines keep theirs
    let (px, py) = (
        hud::dev(PAD_X + card.icon_col + card.lead, k) as f32,
        hud::dev(PAD_TOP, k) as f32,
    );
    // a gauge's red drawings hold still while its bars come and go
    for p in &card.deco {
        d.prims.push(shifted(p, px, py));
    }
    for (i, mut p) in card.placed(px, py, f64::from(py)) {
        if let Some(r) = card.roles {
            if i >= r.body {
                if ap.body.is_none() {
                    continue;
                }
                p.opacity *= fade;
                p.x += slide_dx;
            } else if (r.name.0..r.name.1).contains(&i) {
                if i == r.name.0
                    && bloom > 0.0
                    && let Some(ink) = r.ink
                {
                    let at = shifted(&card.prims[ink], px, py);
                    for mut c in hud::bloom_copies(&at, alpha(QUEST_YELLOW, 0.75 * bloom)) {
                        c.x += name_dx;
                        d.prims.push(c);
                    }
                }
                p.opacity *= na as f32;
                p.x += name_dx;
            } else if (r.text.0..r.text.1).contains(&i)
                && let Some(t) = &mut typed
            {
                t.cut(&mut p);
            }
        }
        d.prims.push(p);
    }
    d.prims
}

/// The card drawn where it was put (model::card_placement): its outline,
/// filled 'frame' and edged 'trim', its tail toward the row - `tip` units
/// down the side that faces it - and its words in the body. The tip as drawn comes back too:
/// the outline keeps it off the body's corners.
pub fn face(card: &Card, look: &Look, opacity: f64, left: bool, tip: f64) -> (Vec<Prim>, f64) {
    let mut d = Draw::new(opacity);
    let mut drawn = tip;
    if let Some((cmds, at)) = model::card_shape(left, tip, card.height) {
        drawn = at;
        d.add_opt(scene::path(
            &Shape::parse(&cmds),
            look.argb("frame"),
            look.argb("trim"),
            1.0,
            false,
            false,
        ));
    }
    // the body at the window's left, but past the tail on the panel's right
    // of it
    let bx = if left { 0.0 } else { TAIL };
    d.prims.extend(
        card.placed((bx + PAD_X) as f32, PAD_TOP as f32, PAD_TOP)
            .map(|(_, p)| p),
    );
    (d.prims, drawn)
}

/// data/card.json's model, when it is for `key`: what the host wrote for
/// the panel's last `card <key>`.
pub fn model_of(json: &str, key: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    if v.get("key").and_then(Value::as_str) != Some(key) {
        return None;
    }
    v.get("model").filter(|m| m.is_object()).cloned()
}

/// A run of a TextBlock's: its text, colour and font.
struct Run {
    text: String,
    color: u32,
    font: Font,
}

fn run(text: impl Into<String>, color: u32, font: Font) -> Run {
    Run {
        text: text.into(),
        color,
        font,
    }
}

/// Where a run's top goes on a line `line` tall when it is `h`: its
/// baseline on the line's, Segoe UI's ascent 0.811 of its line.
fn sink(line: f64, h: f64) -> f64 {
    0.811 * (line - h).max(0.0)
}

/// A space's width in `font`.
fn space(m: &dyn Measure, font: Font) -> f64 {
    let (a, _) = m.size("x        x", font, None, 0);
    let (b, _) = m.size("xx", font, None, 0);
    ((a - b) / 8.0).max(0.0)
}

/// A text's width with its trailing spaces, which a line keeps before what
/// follows - counted here, as a measure may leave them out.
fn width(m: &dyn Measure, text: &str, font: Font) -> f64 {
    let body = text.trim_end_matches(' ');
    let n = (text.len() - body.len()) as f64;
    let w = if body.is_empty() {
        0.0
    } else {
        m.size(body, font, None, 0).0
    };
    w + n * space(m, font)
}

/// One trimmed TextBlock of runs at (x, y), `w` wide: each run after the
/// last on their baseline, the one that runs past `w` cut there with an
/// ellipsis, any after it gone. Its height: its tallest run's, or a line of
/// its own font, `base`, when it has none.
fn line(d: &mut Draw, m: &dyn Measure, runs: &[Run], base: Font, x: f64, y: f64, w: f64) -> f64 {
    let runs: Vec<&Run> = runs.iter().filter(|r| !r.text.is_empty()).collect();
    let h = if runs.is_empty() {
        m.size("", base, None, 0).1
    } else {
        runs.iter()
            .map(|r| m.size(&r.text, r.font, None, 0).1)
            .fold(0.0, f64::max)
    };
    let mut cx = 0.0;
    for r in runs {
        let room = w - cx;
        if room <= 0.0 {
            break;
        }
        let rh = m.size(&r.text, r.font, None, 0).1;
        d.add(scene::text(
            x + cx,
            y + sink(h, rh),
            room,
            rh,
            &r.text,
            r.color,
            r.font,
            false,
            0,
            0,
        ));
        cx += width(m, &r.text, r.font);
    }
    h
}

/// A text cut into words, each with the spaces after it; spaces that
/// start it a piece of their own.
fn pieces(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut gap = false;
    for (i, c) in text.char_indices() {
        if c == ' ' {
            gap = true;
        } else if gap {
            out.push(&text[start..i]);
            start = i;
            gap = false;
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// A wrapping TextBlock of runs at (x, y), `w` wide: broken after a space,
/// as WPF breaks a line, each line's runs on their baseline. Its height.
fn flow(d: &mut Draw, m: &dyn Measure, runs: &[Run], base: Font, x: f64, y: f64, w: f64) -> f64 {
    // each line's pieces, those of one run together: (run, text)
    let mut lines: Vec<Vec<(usize, String)>> = vec![Vec::new()];
    let mut cx = 0.0;
    for (i, r) in runs.iter().enumerate() {
        for p in pieces(&r.text) {
            let body = p.trim_end_matches(' ');
            let need = if body.is_empty() {
                0.0
            } else {
                m.size(body, r.font, None, 0).0
            };
            if cx > 0.0 && cx + need > w {
                lines.push(Vec::new());
                cx = 0.0;
            }
            let at = lines.last_mut().expect("a line");
            match at.last_mut() {
                Some((j, t)) if *j == i => t.push_str(p),
                _ => at.push((i, p.to_string())),
            }
            cx += width(m, p, r.font);
        }
    }
    let mut y0 = y;
    for segs in lines {
        let h = if segs.is_empty() {
            m.size("", base, None, 0).1
        } else {
            segs.iter()
                .map(|(i, t)| m.size(t, runs[*i].font, None, 0).1)
                .fold(0.0, f64::max)
        };
        let mut cx = 0.0;
        for (i, t) in &segs {
            let r = &runs[*i];
            let rh = m.size(t, r.font, None, 0).1;
            d.add(scene::text(
                x + cx,
                y0 + sink(h, rh),
                (w - cx).max(1.0),
                rh,
                t,
                r.color,
                r.font,
                false,
                0,
                0,
            ));
            cx += width(m, t, r.font);
        }
        y0 += h;
    }
    y0 - y
}

/// A rule across the body: 1 high in 'edge', 7 under what is over it and
/// 6 over what comes next. Where that starts.
fn rule(d: &mut Draw, look: &Look, y: f64) -> f64 {
    d.add(scene::rect(
        0.0,
        y + 7.0,
        INNER,
        1.0,
        0.0,
        look.argb("edge"),
        0,
        0.0,
    ));
    y + 14.0
}

/// A window's line of a gauge's hover card.
struct UsageRow {
    name: String,
    pct: String,
    /// the share used, 0 to 1, and the colour of its cells and percent
    used: f64,
    ink: u32,
    /// "out ~10:06"; "" for one that will last
    out: String,
    /// the reset's time and its colour, on the one window that says it
    reset: Option<(String, u32)>,
}

/// Add-ChatOverlayUsage: a gauge's windows, a row each - its name, the share
/// used as memory cells (Panel view's round bar), the percent, when it will
/// be out, and the next reset by the "again" mark. Over them the provider's
/// name (Panel view's: Character view's badge names it) and when the figures
/// are from, which Character view has on its label's line instead
/// (`labelled`: build draws it). Its height.
fn usage(d: &mut Draw, m: &dyn Measure, inp: &In, u: &Value, labelled: bool) -> f64 {
    let look = inp.look;
    let (f12, f11) = (Font::new(12.0), Font::new(11.0));
    let bold = f12.bold();
    let hud = inp.head.is_some();
    let stale = t(u, "stale");
    let line_h = m.size("", f12, None, 0).1;
    let mut y = 1.0;
    let text = |d: &mut Draw, s: &str, x: f64, y: f64, argb: u32, f: Font| {
        let (w, h) = m.size(s, f, None, 0);
        let y = y + (line_h - h) / 2.0;
        d.add(scene::text(x, y, w, h, s, argb, f, false, 0, 0));
    };
    if !labelled {
        let status = s(u, "status");
        let sw = width(m, &status, f11);
        if !hud {
            let room = INNER - sw - END_GAP;
            let name = s(u, "provider");
            let name = if width(m, &name, bold) > room {
                elide(m, &name, bold, room)
            } else {
                name
            };
            let c = look.argb(if stale { "faint" } else { "text" });
            text(d, &name, 0.0, y, c, bold);
        }
        text(d, &status, INNER - sw, y, look.argb("faint"), f11);
        y += line_h + USAGE_LINES;
    }
    let all: &[Value] = match get(u, "windows") {
        Some(Value::Array(a)) => a,
        Some(v) if clock::truthy(Some(v)) => std::slice::from_ref(v),
        _ => &[],
    };
    let resets = clock::reset_window(all, inp.now_ms);
    let rows: Vec<UsageRow> = model::list(u, "windows")
        .into_iter()
        .map(|w| {
            // a model's week by the model's name, as the gauge's own line
            let mut name = s(w, "label");
            if is_part(w, Part::Stamina) {
                let n = name.trim();
                name = n[..n.len() - " week".len()].to_string();
            }
            let name = if width(m, &name, f12) > USAGE_NAME_MAX {
                elide(m, &name, f12, USAGE_NAME_MAX)
            } else {
                name
            };
            // normal reads as plain text; only warning and worse take a colour
            let pace = window_pace(u, w, inp.now_ms);
            let pc = paced(model::window_tone(stale, w), pace);
            let out = clock::reset_at(pace.and_then(|p| p.out), inp.now_ms, inp.wall);
            let reset = (resets.as_deref().is_some_and(|r| eq(&s(w, "label"), r))
                && t(w, "resetsAt"))
            .then(|| clock::reset_at(clock::ms_of(get(w, "resetsAt")), inp.now_ms, inp.wall))
            .filter(|at| !at.is_empty())
            .map(|at| {
                let c = if t(w, "limited") { "critical" } else { "dim" };
                (at, look.argb(c))
            });
            UsageRow {
                name,
                pct: format!("{}%", s(w, "percent")),
                used: (s(w, "percent").parse().unwrap_or(0.0) / 100.0_f64).clamp(0.0, 1.0),
                ink: look.argb(pc),
                out: if out.is_empty() {
                    out
                } else {
                    format!("out ~{out}")
                },
                reset,
            }
        })
        .collect();
    let widest = |of: &dyn Fn(&UsageRow) -> f64| rows.iter().map(of).fold(0.0, f64::max).ceil();
    let name_w = widest(&|r| width(m, &r.name, f12));
    let pct_w = widest(&|r| width(m, &r.pct, bold));
    let taken = name_w + pct_w + 2.0 * USAGE_GAP;
    let out_w = |r: &UsageRow| width(m, &r.out, f11).ceil();
    let reset_w = |r: &UsageRow| {
        let at = r.reset.as_ref();
        at.map_or(0.0, |(at, _)| {
            META_MARK + SAID_GAP + width(m, at, f11).ceil()
        })
    };
    // a row with both takes a second line for its reset where the two would
    // leave the cells no room
    let room = INNER - taken - USAGE_APART - USAGE_CELLS_MIN;
    let under = |r: &UsageRow| {
        let (o, a) = (out_w(r), reset_w(r));
        o > 0.0 && a > 0.0 && o + USAGE_APART + a > room
    };
    let trail = widest(&|r| {
        let (o, a) = (out_w(r), reset_w(r));
        if under(r) {
            o.max(a)
        } else if o > 0.0 && a > 0.0 {
            o + USAGE_APART + a
        } else {
            o + a
        }
    });
    let apart = if trail > 0.0 { USAGE_APART } else { 0.0 };
    let cells_w = (INNER - taken - apart - trail).clamp(USAGE_CELLS_MIN, META_BAR_W);
    let cells_x = name_w + USAGE_GAP;
    let pct_end = cells_x + cells_w + USAGE_GAP + pct_w;
    for (i, r) in rows.iter().enumerate() {
        if i > 0 {
            y += USAGE_LINES;
        }
        text(d, &r.name, 0.0, y, look.argb("dim"), f12);
        if hud {
            let top = y + (line_h - META_CELL_H) / 2.0;
            context_cells(d, inp, cells_x, top, cells_w, r.used, r.ink);
        } else {
            let top = y + (line_h - META_BAR_H) / 2.0;
            context_bar(d, inp, cells_x, top, cells_w, r.used, r.ink);
        }
        let pw = width(m, &r.pct, bold);
        text(d, &r.pct, pct_end - pw, y, r.ink, bold);
        if !r.out.is_empty() {
            let c = look.argb("critical");
            text(d, &r.out, pct_end + USAGE_APART, y, c, f11);
        }
        if let Some((at, argb)) = &r.reset {
            if under(r) {
                y += line_h;
            }
            let x = INNER - reset_w(r);
            let top = y + (line_h - META_MARK) / 2.0;
            view_mark(d, hud, "again", x, top, META_MARK, *argb);
            text(d, at, x + META_MARK + SAID_GAP, y, *argb, f11);
            say_hit(d, inp, &format!("resets {at}"), x, y, INNER - x, line_h);
        }
        y += line_h;
    }
    y + 1.0
}

/// A window of a usage row, by its label: "5h" is the health, "week" the
/// RAM, "<model> week" a stamina line; any other (Codex's month) is no part.
fn is_part(w: &Value, part: Part) -> bool {
    let l = s(w, "label").trim().to_lowercase();
    match part {
        Part::Health => l == "5h",
        Part::Ram => l == "week",
        Part::Stamina => l != "week" && l.ends_with(" week"),
    }
}

/// The first window of a part (the health's and the RAM's).
fn window_part<'a>(wins: &[&'a Value], part: Part) -> Option<&'a Value> {
    wins.iter().copied().find(|w| is_part(w, part))
}

/// Every window of the stamina part: a provider may report a week for more
/// than one model, a line each.
fn model_weeks<'a>(wins: &[&'a Value]) -> Vec<&'a Value> {
    wins.iter()
        .copied()
        .filter(|w| is_part(w, Part::Stamina))
        .collect()
}

/// The windows of a gauge with neither a 5h nor a week one (Copilot's
/// premium, chat and code quotas), a bar each; none with either of the two.
fn other_windows<'a>(wins: &[&'a Value]) -> Vec<&'a Value> {
    let parts = [Part::Health, Part::Ram];
    if parts.iter().any(|&p| window_part(wins, p).is_some()) {
        return Vec::new();
    }
    wins.iter()
        .copied()
        .filter(|w| !is_part(w, Part::Stamina))
        .collect()
}

#[derive(Clone, Copy)]
enum Part {
    Health,
    Ram,
    Stamina,
}

/// The share of a window left, 0 to 1; none is 0.
fn share_left(w: Option<&Value>) -> f64 {
    w.map_or(0.0, bars::left)
}

/// The pace of the window `w` of the gauge `u` at `now` (chatq_core::pace);
/// None for a stale figure, or one with no time or no reset.
pub fn window_pace(u: &Value, w: &Value, now: i64) -> Option<Pace> {
    if t(u, "stale") {
        return None;
    }
    chatq_core::pace::pace(
        &s(w, "label"),
        model::f(w, "percent"),
        t(w, "limited"),
        clock::ms_of(get(w, "resetsAt"))?,
        clock::ms_of(get(u, "at"))?,
        now,
    )
}

/// The worse of a window's severity and its pace's level: pace never lowers
/// a colour.
pub fn paced(sev: &str, pace: Option<Pace>) -> &str {
    match pace.and_then(|p| p.level) {
        Some(Level::Critical) => "critical",
        Some(Level::Warning) if !eq(sev, "critical") => "warning",
        _ => sev,
    }
}

/// The least of the health bar yellow, so a 5h barely over is seen.
const RUSH_MIN: f64 = 0.05;

/// How much of Character view's health bar is yellow for the gauge `u`
/// (bars::rushes), a share of the whole bar: by how far past the 5h's limit
/// the pace so far lands, as the game's adrenaline is by its points over
/// the health's; no more than the health left, and 0 for one that lasts.
/// To a hundredth, so a reading that moves it less plays nothing.
pub fn rush(u: &Value, now: i64) -> f64 {
    window_part(&model::list(u, "windows"), Part::Health)
        .and_then(|w| Some((bars::left(w), window_pace(u, w, now)?.over)))
        .filter(|&(_, over)| over > 0.0)
        .map_or(0.0, |(left, over)| {
            ((over.max(RUSH_MIN) * 100.0).round() / 100.0).min(left)
        })
}

/// Whether a gauge `u` has a 5h window to count on, `five` its 5h window
/// if its figure carries one. Claude's and Codex's always do: a 5h window
/// not begun yet (right after a reset, with no use) may come as no window
/// at all, or one with no reset (the readers keep a 5h window with a
/// percent whatever its reset - Claude's limits[], Codex's rate limits -
/// but leave out one with no percent: Claude's null five_hour, Codex's
/// without used_percent; which the idle endpoint gives is not known), and
/// the line must not take that for a provider with none. So it is the
/// provider's, not the figure's, that decides for these two; any other has
/// one only where its figure shows it (Antigravity and Copilot have the
/// week or the month alone).
fn has_five(u: &Value, five: Option<&Value>) -> bool {
    five.is_some() || is_in(&s(u, "provider").to_lowercase(), &["claude", "codex"])
}

/// The reset the grey line counts to - its time, epoch ms, and the share
/// of the 5h window gone at `now`, 0 to 1 - or None with the 5h fully
/// available. A gauge with a 5h window (`has_five`): the 5h reset when it
/// is ahead; else the week's, only when it is within 5 h of `now` (the week
/// only in its last 5 h); the share gone always on the 5h scale,
/// 1 - (at - now) / 5 h. Right after a 5h reset with no use, the week's
/// reset days off is no line, not the week's share gone passing as the 5h's.
/// A gauge with none (Antigravity, Copilot): the week's reset on the week's
/// scale, as before.
fn next_reset(
    five: Option<&Value>,
    week: Option<&Value>,
    has_five: bool,
    now: i64,
) -> Option<(i64, f64)> {
    let ahead = |w: Option<&Value>| clock::ms_of(get(w?, "resetsAt")).filter(|&at| at > now);
    let gone = |at: i64, span: i64| (1.0 - (at - now) as f64 / span as f64).clamp(0.0, 1.0);
    if !has_five {
        return ahead(week).map(|at| (at, gone(at, WEEK_MS)));
    }
    ahead(five)
        .or_else(|| ahead(week).filter(|&at| at - now <= FIVE_MS))
        .map(|at| (at, gone(at, FIVE_MS)))
}

/// The reset a gauge `u`'s EXP line counts to at `now` (next_reset's),
/// epoch ms; None with none to count to. Reaching it is the badge's
/// level-up (bars::levels), which a None never reaches.
pub fn exp_reset(u: &Value, now: i64) -> Option<i64> {
    exp_line(u, now).map(|(at, _)| at)
}

/// A gauge `u`'s EXP line at `now` (next_reset's): the reset's time,
/// epoch ms, and the share of its window gone; None, no line, with the 5h
/// fully available. Panel view's top bar draws it too (panel::draw_gauge).
pub fn exp_line(u: &Value, now: i64) -> Option<(i64, f64)> {
    let wins = model::list(u, "windows");
    let five = window_part(&wins, Part::Health);
    next_reset(five, window_part(&wins, Part::Ram), has_five(u, five), now)
}

/// Whether a gauge `u` has a 5h window: with none, its EXP line's reset is
/// the week's, or whatever longer one it has.
pub fn counts_five(u: &Value) -> bool {
    has_five(u, window_part(&model::list(u, "windows"), Part::Health))
}

/// The same line as the reset's time and the length of its window, both ms:
/// the desk device works out the share itself (docs/desk-device-spec.md 8.1).
pub fn exp_span(u: &Value, now: i64) -> Option<(i64, i64)> {
    let five = has_five(u, window_part(&model::list(u, "windows"), Part::Health));
    exp_line(u, now).map(|(at, _)| (at, if five { FIVE_MS } else { WEEK_MS }))
}

/// Character view's gauge card, the cyberdeck's bars, each with its words
/// at its right, in a column of their own:
///
/// - the grey line on top, lit by the share of the 5h gone, to the reset it
///   counts to: the 5h's when one is ahead, else the week's only in its last
///   5 h ("resets at 10:53"), no line - the 5h fully available - otherwise;
///   a gauge with no 5h (Antigravity, Copilot) counts to the week's, on the
///   week's scale (next_reset);
/// - the 5h window the health bar ("5H 70%"), yellow from its left and its
///   percent too while it will not last to its reset (rush), the flatline
///   in its place once it is empty;
/// - the week window the RAM pips ("WEEK 20%"), the used ones red;
/// - each model's week a gold stamina line ("FABLE 60%"), none without;
/// - a gauge with neither a 5h nor a week window (Copilot): a bar for each
///   window it has ("CHAT 70%"), in the health bar's place.
///
/// Each by the share left, its share's tone faint when stale, critical
/// when limited, else by severity. A fall plays each bar's drop, a cyan
/// fill up to the top and back (bars.rs). The red drawings round them go to `deco`, when the gauge has
/// them. Its height.
fn ram(
    d: &mut Draw,
    deco: &mut Draw,
    m: &dyn Measure,
    inp: &In,
    u: &Value,
    g: Gauge,
    face: &'static str,
) -> f64 {
    let look = inp.look;
    let k = g.k;
    let stale = t(u, "stale");
    let lf = Font::new(LABEL_FONT * k)
        .bold()
        .tracking(1.2 * k)
        .face(face);
    let nf = Font::new(NOTE_FONT * k).face(face);
    let pf = Font::new(SHARE_FONT * k).bold().face(face);
    let wins = model::list(u, "windows");
    let (five, week, model_weeks) = (
        window_part(&wins, Part::Health),
        window_part(&wins, Part::Ram),
        model_weeks(&wins),
    );
    // the bars' width: the body less the words' column
    let bw = g.bar - (WORDS_COL + WORDS_GAP) * k;
    let provider = s(u, "provider");
    // how long ago a window's bar changed, ms; long ago for one at rest
    let since = |w: &Value| {
        inp.fx
            .and_then(|fx| fx.bars.get(&bars::key(&provider, &s(w, "label"))))
            .map_or(i64::MAX / 4, |b| inp.now_ms.saturating_sub(b.at))
    };
    let rushed = rush(u, inp.now_ms);
    let tone = |w: &Value| {
        let sev = model::window_tone(stale, w);
        // the health's percent goes yellow with its bar, but never from red
        let health = five.is_some_and(|f| std::ptr::eq(f, w));
        if health && rushed > 0.0 && sev != "critical" {
            return look.argb("rush");
        }
        look.argb(paced(sev, window_pace(u, w, inp.now_ms)))
    };
    // a bar's words: its label dim, its share in its tone, at the column's
    // right, their middle at `mid`
    let words = |d: &mut Draw, label: &str, w: &Value, mid: f64| {
        let pct = format!("{}%", (share_left(Some(w)) * 100.0).round());
        let (pw, ph) = m.size(&pct, pf, None, 0);
        d.add(scene::text(
            g.bar - pw,
            mid - ph / 2.0,
            pw,
            ph,
            &pct,
            tone(w),
            pf,
            false,
            0,
            0,
        ));
        let room = WORDS_COL * k - pw - 4.0 * k;
        let label = if width(m, label, lf) > room {
            elide(m, label, lf, room)
        } else {
            label.to_string()
        };
        let (lw, lh) = m.size(&label, lf, None, 0);
        d.add(scene::text(
            g.bar - pw - 4.0 * k - lw,
            mid - lh / 2.0,
            lw,
            lh,
            &label,
            look.argb("dim"),
            lf,
            false,
            0,
            0,
        ));
    };
    // the grey line: unlit across, the next reset's window gone lit over it
    d.add(scene::rect(
        0.0,
        0.0,
        bw,
        HP_LINE * k,
        0.0,
        look.argb("health-max"),
        0,
        0.0,
    ));
    if let Some((at, gone)) = next_reset(five, week, has_five(u, five), inp.now_ms) {
        if bw * gone > 0.0 {
            d.add(scene::rect(
                0.0,
                0.0,
                bw * gone,
                HP_LINE * k,
                0.0,
                look.argb("exp"),
                0,
                0.0,
            ));
        }
        let reset = clock::reset_at(Some(at), inp.now_ms, inp.wall);
        let out = five
            .and_then(|w| window_pace(u, w, inp.now_ms))
            .and_then(|p| p.out);
        let out = clock::reset_at(out, inp.now_ms, inp.wall);
        let room = WORDS_COL * k;
        // words that end at `right`, in the line's middle
        let say = |d: &mut Draw, text: &str, right: f64, color: &str| {
            let text = if width(m, text, nf) > room {
                elide(m, text, nf, room)
            } else {
                text.to_string()
            };
            let (w, h) = m.size(&text, nf, None, 0);
            d.add(scene::text(
                right - w,
                HP_LINE * k / 2.0 - h / 2.0,
                w,
                h,
                &text,
                look.argb(color),
                nf,
                false,
                0,
                0,
            ));
        };
        // a 5h running out says when, the reset after it where both fit
        if out.is_empty() {
            say(d, &format!("resets at {reset}"), g.bar, "dim");
        } else {
            let out = format!("out ~{out}");
            let tail = format!("{DOT} resets {reset}");
            let gap = space(m, nf);
            let tw = width(m, &tail, nf);
            if width(m, &out, nf) + gap + tw <= room {
                say(d, &tail, g.bar, "dim");
                say(d, &out, g.bar - tw - gap, "critical");
            } else {
                say(d, &out, g.bar, "critical");
            }
        }
    }
    let mut hy = (HP_LINE + HP_GAP) * k;
    // with no 5h and no week, a bar a window; the last takes the health
    // bar's place in what follows
    let others = other_windows(&wins);
    for (i, &w) in others.iter().enumerate() {
        if i > 0 {
            hy += (HP_H + HP_UNDER) * k;
        }
        let left = share_left(Some(w));
        health_bar(d, look, hy, left, look.argb("health"), 0.0, bw, k);
        bars::drop(d, look, 0.0, hy, bw, HP_H * k, left, since(w));
        let label = s(w, "label").trim().to_uppercase();
        words(d, &label, w, hy + HP_H * k / 2.0);
    }
    // the health bar: the 5h share left, or the flatline once it is empty
    let left = share_left(five);
    let hh = match five {
        Some(w) if left <= 0.0 => {
            bars::flatline(d, look, 0.0, hy, bw, k, since(w), face);
            bars::FLAT_H * k
        }
        _ if !others.is_empty() => HP_H * k,
        _ => {
            let r = inp
                .fx
                .and_then(|fx| fx.rush.get(&provider.trim().to_lowercase()))
                .filter(|r| r.share == rushed)
                .copied()
                .unwrap_or(bars::Rush::still(rushed));
            let (solid, past) = r.ends(inp.now_ms);
            let gold = look.argb("rush");
            // all of it yellow is drawn so, with no red at its edges
            let whole = solid > 0.0 && solid >= left;
            let lit = if whole { gold } else { look.argb("health") };
            health_bar(d, look, hy, left, lit, 0.0, bw, k);
            // the bar's first `to` over the red, its own cut where it
            // reaches it
            let mut over = |to: f64, c: u32| {
                let w = bw * to.min(left);
                if w >= 1.0 {
                    let cut = (HP_CUT * k - (bw * left - w)).max(0.0);
                    let at = art::chamfer(0.0, hy, w, HP_H * k, 0.0, 0.0, cut, 0.0);
                    d.add_opt(scene::path(&at, c, 0, 0.0, false, false));
                }
            };
            if !whole {
                // the gain or the loss under the solid, from the left too,
                // so a thin rest of it keeps the cut
                if past > solid {
                    let gain = r.share > r.from;
                    let c = if gain {
                        alpha(gold, 0.5)
                    } else {
                        look.argb("rush-lost")
                    };
                    over(past, c);
                }
                over(solid, gold);
            }
            if let Some(w) = five {
                bars::drop(d, look, 0.0, hy, bw, HP_H * k, left, since(w));
            }
            HP_H * k
        }
    };
    if let Some(w) = five {
        words(d, "5H", w, hy + hh / 2.0);
    }
    let mut y = hy + hh + HP_UNDER * k;
    // the RAM: what is left of the week lit, whole pips as the game's, the
    // last lit while any of it is left; the used ones red, those under a
    // drop's fill cyan (bars.rs), played RAM_SLOW times slower so the pip
    // it is leaving empties from its top down
    if let Some(w) = week {
        let mid = |h: f64| y + (RAM_ROW * k - h) / 2.0;
        let left = share_left(Some(w));
        let lit = (left * PIPS as f64).ceil() as usize;
        let fill = bars::top(left, since(w) / bars::RAM_SLOW).map_or(0.0, |top| top * PIPS as f64);
        let (ram, red, cyan) = (look.argb("ram"), look.argb("health"), look.argb("drop"));
        let gap = PIP_GAP * k;
        let pitch = (bw * PIP_SPAN + gap) / PIPS as f64;
        let (pw, ph) = (pitch - gap, PIP_H * k);
        for i in 0..PIPS {
            let x = i as f64 * pitch;
            // the bottom-left cut: tl, tr, br, bl
            let pip = art::chamfer(x, mid(ph), pw, ph, 0.0, 0.0, 0.0, PIP_CUT * k);
            // how much of a used pip the fill still holds, 0 to 1
            let held = (fill - i as f64).clamp(0.0, 1.0);
            let c = if i < lit {
                ram
            } else if held >= 1.0 {
                cyan
            } else {
                red
            };
            d.add_opt(scene::path(&pip, c, 0, 0.0, false, false));
            if i >= lit && held > 0.0 && held < 1.0 {
                // the cyan left at the pip's bottom, its cut kept
                let hh = ph * held;
                let low = art::chamfer(
                    x,
                    mid(ph) + ph - hh,
                    pw,
                    hh,
                    0.0,
                    0.0,
                    0.0,
                    (PIP_CUT * k).min(hh),
                );
                d.add_opt(scene::path(&low, cyan, 0, 0.0, false, false));
            }
        }
        words(d, "WEEK", w, y + RAM_ROW * k / 2.0);
        y += RAM_ROW * k;
    }
    // the stamina: a gold line a model's week, its share left lit
    let mut bolt = None;
    if !model_weeks.is_empty() {
        y += STAM_GAP * k;
    }
    let x0 = if g.decor {
        -(BADGE + BADGE_GAP + STAM_LEAD) * k
    } else {
        0.0
    };
    let sw = bw - x0;
    for &w in &model_weeks {
        let mid = y + STAM_ROW * k / 2.0;
        let ly = mid - STAM_H * k / 2.0;
        let gold = look.argb("stamina");
        d.add(scene::rect(
            x0,
            ly,
            sw,
            STAM_H * k,
            0.0,
            alpha(gold, 0.2),
            0,
            0.0,
        ));
        let left = share_left(Some(w));
        if sw * left > 0.0 {
            d.add(scene::rect(
                x0,
                ly,
                sw * left,
                STAM_H * k,
                0.0,
                gold,
                0,
                0.0,
            ));
        }
        bars::drop(d, look, x0, ly, sw, STAM_H * k, left, since(w));
        let label = s(w, "label").trim().to_uppercase();
        let name = label.strip_suffix(" WEEK").unwrap_or(&label).to_string();
        words(d, &name, w, mid);
        bolt.get_or_insert((x0 - BOLT_DX * k, mid));
        y += STAM_ROW * k;
    }
    if g.decor {
        bars::decor(deco, look, k, (BADGE + BADGE_GAP) * k, PAD_TOP, bolt, face);
    }
    y
}

/// The widest line of a marker's card (notice), unwrapped.
fn notice_width(m: &dyn Measure, word: &str, text: &str, lifted: bool) -> f64 {
    let word_w = if word.is_empty() {
        0.0
    } else {
        m.size(word, Font::new(10.0).bold(), None, 0).0
    };
    text.split('\n')
        .filter(|l| !l.is_empty())
        .enumerate()
        .map(|(i, ln)| {
            let first = i == 0 && !lifted;
            m.size(ln, Font::new(if first { 12.0 } else { 11.0 }), None, 0)
                .0
        })
        .fold(word_w, f64::max)
}

/// A marker's card: its word in its tone's colour, then its words in full,
/// a line each, wrapped - the first in the text's colour, the rest dim. An
/// empty word (the head says it) leaves its line out. `lifted`: the first
/// line went up to the word's (a memory card's share), so none is the first.
#[allow(clippy::too_many_arguments)]
fn notice(
    d: &mut Draw,
    m: &dyn Measure,
    look: &Look,
    word: &str,
    tone: &str,
    text: &str,
    lifted: bool,
) -> f64 {
    let mut y = 0.0;
    if !word.is_empty() {
        let wf = Font::new(10.0).bold();
        let wh = m.size(word, wf, None, 0).1;
        d.add(scene::text(
            0.0,
            0.0,
            INNER,
            wh,
            word,
            look.argb(tone),
            wf,
            false,
            0,
            0,
        ));
        y = wh;
    }
    for (i, ln) in text.split('\n').filter(|l| !l.is_empty()).enumerate() {
        let first = i == 0 && !lifted;
        let f = Font::new(if first { 12.0 } else { 11.0 });
        y += match (i == 0, word.is_empty()) {
            (true, true) => 0.0,
            (true, false) => 2.0,
            _ => 3.0,
        };
        let h = m.size(ln, f, Some(INNER), 0).1;
        d.add(scene::text(
            0.0,
            y,
            INNER,
            h,
            ln,
            look.argb(if first { "text" } else { "dim" }),
            f,
            true,
            0,
            0,
        ));
        y += h;
    }
    y
}

/// A VS Code task's card under its head, from `y`: its state in the tile's
/// colour (the quest list's badge and clock say it there), then what it
/// waits for or what waits for it. Where it ends.
fn task_lines(d: &mut Draw, m: &dyn Measure, inp: &In, mut y: f64) -> f64 {
    let (words, detail) = (s(inp.row, "stateWords"), s(inp.row, "detail"));
    let state = s(inp.row, "status");
    // a held one's state is its question and a failed one's its exit code,
    // the detail itself
    let words = if inp.head.is_some() || words == detail {
        String::new()
    } else {
        words
    };
    let detail_c = if is_in(&state, &["waiting", "cutoff"]) {
        &state
    } else {
        "dim"
    };
    let f = Font::new(11.0);
    for (text, color) in [(&words, state.as_str()), (&detail, detail_c)] {
        if text.is_empty() {
            continue;
        }
        y += 2.0;
        let h = m.size(text, f, Some(INNER), 0).1;
        let c = inp.look.argb(color);
        d.add(scene::text(0.0, y, INNER, h, text, c, f, true, 0, 0));
        y += h;
    }
    y
}

/// A line of the chat card's grid: `word` in the word column, in its
/// colour, centred on the line, the value `top` down and `h` tall. The
/// line's height.
#[allow(clippy::too_many_arguments)]
fn grid_word(
    d: &mut Draw,
    m: &dyn Measure,
    look: &Look,
    word: &str,
    color: &str,
    y: f64,
    top: f64,
    h: f64,
) -> f64 {
    let wf = Font::new(10.0).bold();
    let wh = m.size(word, wf, None, 0).1;
    let tall = h.max(if word.is_empty() { 0.0 } else { wh });
    if !word.is_empty() {
        d.add(scene::text(
            0.0,
            y + top + (tall - wh) / 2.0,
            WORD_W,
            wh,
            word,
            look.argb(color),
            wf,
            false,
            0,
            0,
        ));
    }
    top + tall
}

// ---- the quest tracker
//
// Character view's todo list, set as the game's quest tracker (design/cp-ui/
// ref/quest/tracker-spec.md): its 1080p measures at K = 0.55, so the game's
// 23 px body is 12.5 units here. The rows keep their list order: a doing
// todo is the tracked objective, a todo the untracked one, a done todo plain
// green. Nothing here reads a clock: a row is drawn at the Fx it is given.

// the game's colours (the spec's section 8)
const QUEST_YELLOW: u32 = 0xFFFFF850;
const QUEST_RED: u32 = 0xFFFF5D54;
const QUEST_BOX: u32 = 0xFFFC5951;
const QUEST_GREEN: u32 = 0xFF64FFB9;
// the badge's edge and its '!'
const QUEST_DARK: u32 = 0xFF800000;
// the empty box's edge, and the glow: faint copies of the ink
const QUEST_BLACK: u32 = 0xFF0A0408;
const QUEST_GLOW: u32 = 0xFFFF2810;
// the small print and the crosshair: HUD red at half
const QUEST_DIM: u32 = 0xFF862B25;
// the completed row's bar, and its badge's dark
const QUEST_BAR: u32 = 0xFF19FFBE;
// the bar's strength where whole, the width its edges fall off over (units at
// 1080p), the rects stacked for that, and the text's haze while it is lit
const BAR_ALPHA: f64 = 0.2;
const BAR_FEATHER: f64 = 6.0;
const BAR_LAYERS: usize = 8;
const BAR_LIT_GLOW: f64 = 4.0;
const QUEST_GREEN_DARK: u32 = 0xFF0B4A33;
// what a row fading in starts as: a pale beige
const QUEST_PALE: (f64, f64, f64) = (150.0, 140.0, 110.0);
/// The most rows the tracker shows.
const QUEST_ROWS: usize = 7;
// the phone's messages (design/cp-ui/ref/message): a received one's dark
// fill, teal-grey edge and pale ink; a sent one's green edge and ink on a
// faint green; the share of the width a message takes, and its padding. The
// bubble's outline (msg_bubble): a small cut at each top corner, a big one
// at the foot corner on the speaker's far side, and at the near foot corner
// a tail, the side running on below the foot and slanting back to it
const MSG_FILL: u32 = 0xB8081416;
const MSG_EDGE: u32 = 0xFF6E9C98;
const MSG_INK: u32 = 0xFFC4E6E2;
const MSG_SENT_FILL: u32 = 0x2E3FD99A;
const MSG_SENT_EDGE: u32 = 0xFF3FD99A;
const MSG_SENT_INK: u32 = 0xFF7DF2BE;
// a reply under the pointer: the sent fill, stronger
const MSG_LIT_FILL: u32 = 0x993FD99A;
const MSG_W: f64 = 0.86;
const MSG_PAD_X: f64 = 7.0;
const MSG_PAD_Y: f64 = 4.0;
const MSG_NICK: f64 = 2.0;
const MSG_BEVEL: f64 = 6.0;
const MSG_TAIL_H: f64 = 4.0;
const MSG_TAIL_W: f64 = 5.0;
// the badge: its size, where it sits from the body's left, its cut's legs,
// and the text's left, 4 past it
// (named QBADGE: BADGE is the gauge badge's)
const QBADGE: f64 = 13.0;
const BADGE_X: f64 = 11.0;
const BADGE_LEG: f64 = 5.0;
const TEXT_X: f64 = BADGE_X + QBADGE + 4.0;
// a wrapped line's pitch, and a row's pitch to the next one's first line (the
// caps title's to the objective's too): whole units, so that no line is set
// on a fraction of a pixel
const QUEST_LINE: f64 = 17.0;
const QUEST_PITCH: f64 = 19.0;
// the crosshair glyph's box, and how far the glyph at the right keeps the
// title off
const CROSS_W: f64 = 11.0;
const CROSS_H: f64 = 12.0;
// the haze behind a title (hud::haze_text) is the glow's colour turned
// toward orange, where a red one reads as a dark fringe round the thin
// strokes; and the shade under every text of the tracker, at this much of
// the ink's strength: the game's dark outline, as a ring on whole units,
// that keeps a yellow ink off a white scene
const HAZE_C: u32 = 0xFFFF5A14;
// the text outline of the tracker: the game's near-black blue
const QUEST_OUTLINE: u32 = 0xFF00000C;

/// The tracker's metrics: the hover card's head keeps the old sizes
/// (`CARD_Q`), the quest window draws the game's 1080p ones (`LIST_Q`).
struct Qm {
    font: f64,
    badge: f64,
    badge_x: f64,
    badge_leg: f64,
    /// the badge's rim, gap and fill insets
    badge_in: [f64; 3],
    text_x: f64,
    line: f64,
    pitch: f64,
    cross_w: f64,
    cross_h: f64,
    cross_t: f64,
    cross_leg: f64,
    cross_dot: f64,
    /// the empty box's stroke
    box_sw: f64,
    /// the haze's (radius, alpha) rings
    haze: &'static [(f64, f64)],
    /// the outline's strength
    shade: f64,
}

const CARD_Q: Qm = Qm {
    font: 13.0,
    badge: QBADGE,
    badge_x: BADGE_X,
    badge_leg: BADGE_LEG,
    badge_in: [0.55, 1.65, 2.2],
    text_x: TEXT_X,
    line: QUEST_LINE,
    pitch: QUEST_PITCH,
    cross_w: CROSS_W,
    cross_h: CROSS_H,
    cross_t: 1.0,
    cross_leg: 2.5,
    cross_dot: 1.2,
    box_sw: 1.1,
    haze: &CARD_HAZE,
    shade: 0.55,
};
// the game at 1080p: cap 15 (Bahnschrift's cap is 0.715 em), a 24 badge, the
// text 53 in, a wrapped line 29 and a row 34 apart
const LIST_Q: Qm = Qm {
    font: 21.0,
    badge: 24.0,
    badge_x: 21.0,
    badge_leg: 9.5,
    badge_in: [0.75, 2.25, 3.3],
    text_x: 53.0,
    line: 29.0,
    pitch: 34.0,
    cross_w: 20.0,
    cross_h: 23.0,
    cross_t: 1.5,
    cross_leg: 3.0,
    cross_dot: 1.5,
    box_sw: 1.5,
    haze: &LIST_HAZE,
    shade: 0.8,
};
const CARD_HAZE: [(f64, f64); 4] = [(2.0, 0.04), (4.0, 0.03), (6.5, 0.018), (9.0, 0.008)];
const LIST_HAZE: [(f64, f64); 4] = [(3.0, 0.04), (6.0, 0.03), (10.0, 0.018), (13.5, 0.008)];
// a row fading in comes from this far right
const SLIDE_IN: f64 = 10.5;

/// What a todo is: the Todos' "State".
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    /// "done": plain green text
    Done,
    /// "doing", in progress: the tracked objective, yellow with a filled badge
    Doing,
    /// "todo", pending: the untracked objective, red with an empty box
    Todo,
}

impl Mark {
    fn of(state: &str) -> Mark {
        match state {
            "done" => Mark::Done,
            "doing" => Mark::Doing,
            _ => Mark::Todo,
        }
    }
}

/// How far along a row's motion is. `Rest` draws it as it stands. The
/// others are what Quest works out from the todo list's changes and hands
/// to card::In as a Motion.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Fx {
    #[default]
    Rest,
    /// A row arriving (spec section 4), `k` 0 to 1 over its 0.25 s: it
    /// comes in from the right with an ease-out, from 25 % to full opacity
    /// and from pale beige to its colour; the badge is blank until k 0.4,
    /// when its '!' pops in, and the glow comes last, from k 0.7.
    FadeIn(f64),
    /// A done row's completion (spec section 3), the ms since it turned
    /// green: 0 to 960 its bar and filled badge blink at a 160 ms period
    /// (110 on, the badge an empty outline in the off 50); to 1000 the
    /// outline fades out; then plain green, flickering to half at a few
    /// moments, to 1250 where Quest::motion lets it go to Rest. The spec's
    /// exit after that (a slide right, then gone) is not drawn: a done row
    /// stays. A row that is not done ignores it.
    Complete(i64),
}

/// The tracker's motion: a row's own by its index in the model's "Todos"
/// (not its place among those shown); a row past the end of `rows` is at
/// rest. The card's own appear is not here (`Appear`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Motion {
    pub rows: Vec<Fx>,
}

struct Todo {
    text: String,
    mark: Mark,
}

/// A row's arrival, and a completed row's blink, hold and flicker (the end
/// of Fx::Complete's flicker; its exit is not used - a done row stays), ms.
const ARRIVE_MS: i64 = 250;
const COMPLETE_MS: i64 = 2900;

/// What a row is in the middle of, from when it began, epoch ms.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Going {
    Arrive(i64),
    Complete(i64),
}

#[derive(Debug, PartialEq)]
struct Seen {
    text: String,
    mark: Mark,
    run: Option<Going>,
}

/// The tracker's motion over a card's life: the todo list last seen, and
/// what each row has been doing since. `update` takes each new model in and
/// starts a row's motion where its todo changed; `motion` says where every
/// motion is at a moment. Kept per card key, so a new key starts afresh.
#[derive(Debug, Default, PartialEq)]
pub struct Quest {
    /// None until a model with todos is seen
    seen: Option<Vec<Seen>>,
}

impl Quest {
    /// Take in `md`, the card's new model, at `now` (epoch ms). The first
    /// list moves nothing (the card's `Appear` shows it); after that a todo that
    /// turned done blinks green, one that turned doing or is new arrives.
    /// A todo is the same one by its text, at the same place first. A list
    /// gone (no todos) is forgotten, so the next one is a first again. With
    /// `animate` off nothing moves.
    pub fn update(&mut self, md: &Value, now: i64, animate: bool) {
        let list = todos_of(md);
        if list.is_empty() {
            *self = Quest::default();
            return;
        }
        let old = self.seen.take();
        let first = old.is_none();
        let old = old.unwrap_or_default();
        let mut used = vec![false; old.len()];
        let mut seen = Vec::with_capacity(list.len());
        for (i, t) in list.into_iter().enumerate() {
            let at = if old.get(i).is_some_and(|o| o.text == t.text) && !used[i] {
                Some(i)
            } else {
                (0..old.len()).find(|&j| !used[j] && old[j].text == t.text)
            };
            let run = match at {
                _ if !animate || first => None,
                Some(j) => match (old[j].mark == t.mark, t.mark) {
                    (true, _) => old[j].run,
                    (false, Mark::Done) => Some(Going::Complete(now)),
                    (false, Mark::Doing) => Some(Going::Arrive(now)),
                    (false, Mark::Todo) => None,
                },
                None => Some(Going::Arrive(now)),
            };
            if let Some(j) = at {
                used[j] = true;
            }
            seen.push(Seen {
                text: t.text,
                mark: t.mark,
                run,
            });
        }
        self.seen = Some(seen);
    }

    /// Whether no todo list has been taken in (or the last one was empty).
    pub fn is_empty(&self) -> bool {
        self.seen.is_none()
    }

    /// The tracker's motion at `now`, None when everything is at rest (or
    /// `animate` is off): the Motion to draw, and a reason to draw again.
    pub fn motion(&self, now: i64, animate: bool) -> Option<Motion> {
        let seen = self.seen.as_ref().filter(|_| animate)?;
        let k = |from: i64, span: i64| (now - from).max(0) as f64 / span as f64;
        let rows: Vec<Fx> = seen
            .iter()
            .map(|s| match s.run {
                Some(Going::Arrive(t)) if now - t < ARRIVE_MS => Fx::FadeIn(k(t, ARRIVE_MS)),
                Some(Going::Complete(t)) if now - t < COMPLETE_MS => Fx::Complete((now - t).max(0)),
                _ => Fx::Rest,
            })
            .collect();
        let moving = rows.iter().any(|&f| f != Fx::Rest);
        moving.then_some(Motion { rows })
    }
}

/// The model's "Todos", in the list's order.
fn todos_of(md: &Value) -> Vec<Todo> {
    model::list(md, "Todos")
        .into_iter()
        .filter_map(|v| {
            let text = s(v, "Text");
            (!text.trim().is_empty()).then(|| Todo {
                text,
                mark: Mark::of(&s(v, "State")),
            })
        })
        .collect()
}

/// Which todos the tracker shows and how many it leaves out: at most
/// QUEST_ROWS - the done ones go first, oldest first, then the trailing
/// todos, then whatever trails.
fn quest_shown(todos: &[Todo]) -> (Vec<usize>, usize) {
    let mut keep: Vec<usize> = (0..todos.len()).collect();
    while keep.len() > QUEST_ROWS {
        if let Some(p) = keep.iter().position(|&i| todos[i].mark == Mark::Done) {
            keep.remove(p);
        } else if let Some(p) = keep.iter().rposition(|&i| todos[i].mark == Mark::Todo) {
            keep.remove(p);
        } else {
            keep.pop();
        }
    }
    let left = todos.len() - keep.len();
    (keep, left)
}

/// What a row looks like at one moment of its motion.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    /// of everything in it
    alpha: f64,
    /// 0 to 1 of the way to pale beige
    pale: f64,
    /// how far right of its place
    dx: f64,
    /// the badge's '!' and the crosshair shown
    bang: bool,
    /// a '?' in the badge: the chat at work has gone quiet
    query: bool,
    /// of the glow, 0 to 1
    glow: f64,
    badge: Badge,
    /// of the badge alone
    badge_a: f64,
    /// of the completion bar, 0 none
    bar: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Badge {
    None,
    Filled,
    Outline,
}

/// Moments of a done row's plain green hold, in ms from turning green, where
/// its ink dips to half, 2-4 frames each (tracker-spec phase D: tc2, tcp).
const DIPS: [(i64, i64); 4] = [(2100, 2130), (2340, 2370), (2450, 2480), (2700, 2730)];

fn pose(mark: Mark, fx: Fx) -> Pose {
    let rest = Pose {
        alpha: 1.0,
        pale: 0.0,
        dx: 0.0,
        bang: true,
        query: false,
        glow: 1.0,
        badge: match mark {
            Mark::Done => Badge::None,
            Mark::Doing => Badge::Filled,
            Mark::Todo => Badge::Outline,
        },
        badge_a: 1.0,
        bar: 0.0,
    };
    match (fx, mark) {
        (Fx::FadeIn(k), _) => {
            let k = k.clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - k) * (1.0 - k);
            Pose {
                alpha: 0.25 + 0.75 * e,
                pale: 1.0 - e,
                dx: SLIDE_IN * (1.0 - e),
                bang: k >= 0.4,
                glow: ((k - 0.7) / 0.3).clamp(0.0, 1.0),
                ..rest
            }
        }
        (Fx::Complete(t), Mark::Done) => blink(Pose { glow: 0.0, ..rest }, t),
        _ => rest,
    }
}

/// The done blink on a `rest` pose, `t` ms in, at the game's pace
/// (tracker-spec phases B-D): the badge filled and the bar in the on phase,
/// an empty box in the off, for 1.95 s; a rest with no badge has the box
/// fade out over 4 frames (64 ms); then the dips of the ink, and `rest` from
/// COMPLETE_MS.
fn blink(rest: Pose, t: i64) -> Pose {
    let t = t.max(0);
    let mut p = rest;
    if t < 1950 {
        // on 270 of each 400 ms, 50 ms (3 frames) to fade in and out
        let ph = (t % 400) as f64;
        p.badge = if ph < 270.0 {
            Badge::Filled
        } else {
            Badge::Outline
        };
        p.bar = if ph < 270.0 {
            (ph / 50.0).min((270.0 - ph) / 50.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
    } else if t < 2014 {
        if rest.badge == Badge::None {
            p.badge = Badge::Outline;
            p.badge_a = (2014 - t) as f64 / 64.0;
        }
    } else if DIPS.iter().any(|&(a, b)| t >= a && t < b) {
        p.alpha = 0.5;
    }
    p
}

/// A chat row's pose when its sign came `since` ms ago (None: at rest): the
/// badge its sign rests with, blinking for the first COMPLETE_MS.
fn sign_pose(sign: Sign, since: Option<i64>) -> Pose {
    let rest = Pose {
        badge: match sign {
            Sign::Working | Sign::Done => Badge::Outline,
            Sign::Needs | Sign::Unread | Sign::Cut => Badge::Filled,
            Sign::Queued => Badge::None,
        },
        ..pose(Mark::Doing, Fx::Rest)
    };
    match since {
        Some(t) if (0..COMPLETE_MS).contains(&t) => blink(rest, t),
        _ => rest,
    }
}

/// A sign's ink and the strength of its glow against the pose's: yellow lit
/// when it works or needs you, green half lit when cut off, red unlit when
/// finished and green unlit when queued.
fn sign_ink(sign: Sign, glow: f64) -> (u32, f64) {
    match sign {
        Sign::Working | Sign::Needs => (QUEST_YELLOW, glow),
        Sign::Unread | Sign::Done => (QUEST_RED, 0.0),
        Sign::Cut => (QUEST_GREEN, glow * 0.6),
        Sign::Queued => (QUEST_GREEN, 0.0),
    }
}

/// `argb` `pale` of the way to pale beige, at `a` of its alpha.
fn tone(argb: u32, pale: f64, a: f64) -> u32 {
    let mix = |c: u32, to: f64| (f64::from(c) + (to - f64::from(c)) * pale).round() as u32;
    let (r, g, b) = (
        mix((argb >> 16) & 255, QUEST_PALE.0),
        mix((argb >> 8) & 255, QUEST_PALE.1),
        mix(argb & 255, QUEST_PALE.2),
    );
    alpha((argb & 0xFF00_0000) | (r << 16) | (g << 8) | b, a)
}

/// `text` cut into lines no wider than `w`, broken after a space as a flow
/// breaks one; a word wider than a line is broken by its letters.
fn wrap_text(m: &dyn Measure, text: &str, font: Font, w: f64) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut cx = 0.0;
    for p in pieces(text.trim()) {
        let body = p.trim_end_matches(' ');
        let need = m.size(body, font, None, 0).0;
        if cx > 0.0 && cx + need > w {
            lines.push(String::new());
            cx = 0.0;
        }
        let at = lines.last_mut().expect("a line");
        if need > w {
            for ch in p.chars() {
                let cw = m.size(&ch.to_string(), font, None, 0).0;
                if cx > 0.0 && cx + cw > w {
                    lines.push(String::new());
                    cx = 0.0;
                }
                let at = lines.last_mut().expect("a line");
                at.push(ch);
                cx += cw;
            }
        } else {
            at.push_str(p);
            cx += width(m, p, font);
        }
    }
    for l in &mut lines {
        l.truncate(l.trim_end().len());
    }
    lines.retain(|l| !l.is_empty());
    lines
}

/// `text` with an ellipsis, cut to `w`.
pub(crate) fn elide(m: &dyn Measure, text: &str, font: Font, w: f64) -> String {
    let mut t = text.trim_end().to_string();
    t.push('\u{2026}');
    while t.chars().count() > 1 && width(m, &t, font) > w {
        t.pop();
        t.pop();
        t.push('\u{2026}');
    }
    t
}

/// `before`, `name` and `after` as one line within `w`: the name alone is
/// cut, in its middle, so that its ending still tells what file it is.
pub(crate) fn elide_mid(
    m: &dyn Measure,
    before: &str,
    name: &str,
    after: &str,
    font: Font,
    w: f64,
) -> String {
    let whole = format!("{before}{name}{after}");
    if width(m, &whole, font) <= w {
        return whole;
    }
    let c: Vec<char> = name.chars().collect();
    // the ending: from the last dot, if it is a short one
    let ext = c
        .iter()
        .rposition(|&x| x == '.')
        .filter(|&i| i > 0 && c.len() - i <= 12)
        .map_or(0, |i| c.len() - i);
    (1..c.len())
        .rev()
        .map(|keep| {
            let tail = (keep - keep / 2).max(ext).min(keep);
            let head: String = c[..keep - tail].iter().collect();
            let tail: String = c[c.len() - tail..].iter().collect();
            format!("{before}{}\u{2026}{tail}{after}", head.trim_end())
        })
        .find(|s| width(m, s, font) <= w)
        .unwrap_or_else(|| format!("{before}\u{2026}{after}"))
}

/// `lines` two at most: with more, the second ends in an ellipsis within `w`.
pub(crate) fn two_lines(
    m: &dyn Measure,
    mut lines: Vec<String>,
    font: Font,
    w: f64,
) -> Vec<String> {
    if lines.len() > 2 {
        lines.truncate(2);
        let last = lines.pop().unwrap_or_default();
        lines.push(elide(m, &last, font, w));
    }
    lines
}

/// The tracker's body font, and its caps title's: Bahnschrift at the game's
/// wght 350-400 (spec section 7): 350, whose strokes stay thin where 400
/// drew them thicker. The renderer draws it at wdth 100 (see `hud::face`),
/// not the SemiCondensed the name asks for.
fn quest_font(face: &'static str, q: &Qm) -> Font {
    Font::new(q.font).weight(350).face(face)
}

fn caps_font(face: &'static str, q: &Qm) -> Font {
    Font::new(q.font).weight(350).face(face)
}

/// A text of the tracker's: a haze of faint copies of it in the glow's
/// colour behind, a dark ring on whole units under the ink, then the ink
/// itself, its strokes as thin as the face draws them (hud::haze_text).
/// The shade follows the ink's alpha, so it fades in and out with it.
/// Under a working row's ink that is 28 copies, under a done one's 4.
#[allow(clippy::too_many_arguments)]
fn quest_text(
    d: &mut Draw,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    text: &str,
    ink: u32,
    glow: f64,
    font: Font,
    q: &Qm,
) {
    quest_text_in(d, x, y, w, h, text, ink, glow, HAZE_C, font, q);
}

/// `quest_text` with its haze in `tint`.
#[allow(clippy::too_many_arguments)]
fn quest_text_in(
    d: &mut Draw,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    text: &str,
    ink: u32,
    glow: f64,
    tint: u32,
    font: Font,
    q: &Qm,
) {
    let haze = hud::Haze {
        tint,
        glow,
        shade: alpha(QUEST_OUTLINE, q.shade * f64::from(ink >> 24) / 255.0),
        under: &hud::RING,
        reach: q.haze,
    };
    hud::haze_text(d, x, y, w, h, text, ink, &haze, font, 0);
}

/// The badge's chamfer: its box `inset` in from (x, y) and `q.badge` across,
/// the bottom left cut at 45 degrees. A cut's legs shorten by 0.586 an
/// inset unit, and lengthen as much outward.
fn badge_shape(q: &Qm, x: f64, y: f64, inset: f64) -> Shape {
    let size = q.badge - 2.0 * inset;
    art::chamfer(
        x + inset,
        y + inset,
        size,
        size,
        0.0,
        0.0,
        0.0,
        q.badge_leg - 0.586 * inset,
    )
}

/// A badge at (x, y), `q.badge` across, in `tone_c`: filled - a dark edge, a
/// rim, a darker gap, the fill and its '!' in `dark` - or an empty box, a
/// stroke between two near-black lines; the glow a few faint expansions
/// behind.
#[allow(clippy::too_many_arguments)]
fn quest_badge(
    d: &mut Draw,
    q: &Qm,
    x: f64,
    y: f64,
    tone_c: u32,
    dark: u32,
    filled: bool,
    bang: bool,
    glow: f64,
    pale: f64,
    a: f64,
) {
    let t = |c: u32| tone(c, pale, a);
    let s = q.badge / 13.0;
    if filled {
        for (grow, g) in [(3.2 * s, 0.04), (2.0 * s, 0.08), (1.0 * s, 0.13)] {
            if glow > 0.0 {
                d.add_opt(scene::path(
                    &badge_shape(q, x, y, -grow),
                    tone(QUEST_GLOW, 0.0, a * g * glow),
                    0,
                    0.0,
                    false,
                    false,
                ));
            }
        }
        // the gap is the tone at 60 %
        let dim = |shift: u32| (((tone_c >> shift) & 255) * 3 / 5) << shift;
        let gap = 0xFF00_0000 | dim(16) | dim(8) | dim(0);
        for (inset, fill) in [
            (0.0, dark),
            (q.badge_in[0], tone_c),
            (q.badge_in[1], gap),
            (q.badge_in[2], tone_c),
        ] {
            d.add_opt(scene::path(
                &badge_shape(q, x, y, inset),
                t(fill),
                0,
                0.0,
                false,
                false,
            ));
        }
        if bang {
            // the bar and the dot of the '!', a little right of centre
            let b = q.badge;
            let (bx, by, bw, bh, dy, dw) = if s == 1.0 {
                (x + 5.9, y + 2.7, 1.7, 5.0, y + 8.8, 1.7)
            } else {
                (
                    x + 0.45 * b,
                    y + 0.22 * b,
                    2.6,
                    7.5,
                    y + 0.22 * b + 9.7,
                    2.6,
                )
            };
            d.add(scene::rect(bx, by, bw, bh, 0.0, t(dark), 0, 0.0));
            d.add(scene::rect(bx, dy, dw, dw, 0.0, t(dark), 0, 0.0));
        }
    } else {
        if glow > 0.0 {
            for (sw, g) in [(5.0 * s, 0.04), (2.6 * s, 0.08)] {
                d.add_opt(scene::path(
                    &badge_shape(q, x, y, q.box_sw),
                    0,
                    tone(QUEST_GLOW, 0.0, a * g * glow),
                    sw,
                    false,
                    false,
                ));
            }
        }
        let sw = q.box_sw;
        // the box between a black line each side, the game's
        for (inset, w, c) in [
            (sw / 2.0, sw / 2.0, QUEST_BLACK),
            (sw, sw, tone_c),
            (1.5 * sw + sw / 4.0, sw / 2.0, QUEST_BLACK),
        ] {
            d.add_opt(scene::path(
                &badge_shape(q, x, y, inset),
                0,
                t(c),
                w,
                false,
                false,
            ));
        }
    }
}

/// A colour moved `k` of the way to the bar's teal, alpha kept: a lit row's
/// ink and filled badge read teal-lit like the game's.
fn lit_toward_bar(argb: u32, k: f64) -> u32 {
    hud::mix(argb, QUEST_BAR, k.clamp(0.0, 1.0))
}

/// How far a lit row's ink and badge go to the bar's teal at full bar.
const LIT_TEAL: f64 = 0.5;

/// The completion bar in `tint` behind a row's badge (top `by`) and its
/// `lines`, as strong as `p.bar` says; none at 0. The game's span, in its
/// 1080p units scaled to `q`: from 4 left of the badge to 14 past the
/// widest line, 10 over the badge to 2 under the last baseline. Its edges
/// fall off over BAR_FEATHER units: BAR_LAYERS rects, each grown or shrunk a
/// step, rounded as much as they are grown, stacking to a ramp from nothing
/// to BAR_ALPHA (the spec's ~20 %).
#[allow(clippy::too_many_arguments)]
fn completion_bar(
    d: &mut Draw,
    m: &dyn Measure,
    q: &Qm,
    font: Font,
    lines: &[String],
    by: f64,
    p: &Pose,
    tint: u32,
) {
    if p.bar <= 0.0 {
        return;
    }
    let s = q.badge / 24.0;
    let right = lines.iter().map(|l| width(m, l, font)).fold(0.0, f64::max) + q.text_x + 14.0 * s;
    let (x0, y0) = (q.badge_x - 4.0 * s + p.dx, by - 10.0 * s);
    let h = 33.0 * s + (lines.len().max(1) - 1) as f64 * q.line;
    let w = right - (q.badge_x - 4.0 * s);
    let f = BAR_FEATHER * s;
    // the stack's alpha after layer i follows a smoothstep to the whole, so
    // the outer layers start near nothing and no edge shows
    let whole = (BAR_ALPHA * p.bar * p.alpha).clamp(0.0, 0.99);
    let cover = |i: usize| {
        let u = (i + 1) as f64 / BAR_LAYERS as f64;
        whole * u * u * (3.0 - 2.0 * u)
    };
    for i in 0..BAR_LAYERS {
        let before = if i == 0 { 0.0 } else { cover(i - 1) };
        let each = 1.0 - (1.0 - cover(i)) / (1.0 - before);
        let grow = f / 2.0 - (i as f64 + 0.5) * f / BAR_LAYERS as f64;
        d.add(scene::rect(
            x0 - grow,
            y0 - grow,
            w + 2.0 * grow,
            h + 2.0 * grow,
            (f / 2.0 + grow).max(0.0),
            tone(tint, 0.0, each),
            0,
            0.0,
        ));
    }
}

/// The glow of a lit badge, in the bar's `tint`: a few faint expansions of
/// its shape behind it, as strong as `lit` (the pose's bar) at `a`.
fn badge_bloom(d: &mut Draw, q: &Qm, x: f64, y: f64, tint: u32, lit: f64, a: f64) {
    if lit <= 0.0 {
        return;
    }
    let s = q.badge / 13.0;
    for (grow, g) in [
        (4.5 * s, 0.05),
        (3.0 * s, 0.08),
        (1.8 * s, 0.12),
        (0.9 * s, 0.18),
    ] {
        d.add_opt(scene::path(
            &badge_shape(q, x, y, -grow),
            tone(tint, 0.0, a * g * lit),
            0,
            0.0,
            false,
            false,
        ));
    }
}

/// One row of the tracker, its `lines` already wrapped, its first line's
/// top at `y`, at `fx`: its badge on the first
/// line, vertically on the middle of the capitals, and each line at TEXT_X,
/// hung there. The lines' tops, and the badge's, on whole device pixels at
/// `scale` (`hud::dev`). How far the next row's top is below this one's.
#[allow(clippy::too_many_arguments)]
pub fn quest_row(
    d: &mut Draw,
    m: &dyn Measure,
    face: &'static str,
    lines: &[String],
    mark: Mark,
    fx: Fx,
    y: f64,
    scale: f64,
) -> f64 {
    let q = &CARD_Q;
    let advance = (lines.len().max(1) - 1) as f64 * q.line + q.pitch;
    let p = pose(mark, fx);
    if lines.is_empty() {
        return advance;
    }
    let font = quest_font(face, q);
    let lh = m.size("Ag", font, None, 0).1;
    // a completing row is green, the badge too; else the mark's colour
    let green = mark == Mark::Done;
    let ink = match mark {
        Mark::Done => QUEST_GREEN,
        Mark::Doing => QUEST_YELLOW,
        Mark::Todo => QUEST_RED,
    };
    // the glow: the red row's is weaker, a done row has none
    let glow = match mark {
        Mark::Done => 0.0,
        Mark::Doing => p.glow,
        Mark::Todo => p.glow * 0.6,
    };
    let (bx, by) = (
        hud::fine(q.badge_x + p.dx, scale),
        hud::fine(y + lh / 2.0 - q.badge / 2.0, scale),
    );
    let dev = |v: f64| hud::dev(v, scale);
    completion_bar(d, m, q, font, lines, by, &p, QUEST_BAR);
    match p.badge {
        Badge::None => {}
        b => {
            if b == Badge::Filled {
                badge_bloom(d, q, bx, by, QUEST_BAR, p.bar, p.alpha);
            }
            let (tc, dark) = if green {
                (QUEST_GREEN, QUEST_GREEN_DARK)
            } else if mark == Mark::Doing {
                (QUEST_YELLOW, QUEST_DARK)
            } else {
                (QUEST_BOX, QUEST_DARK)
            };
            let tc = if b == Badge::Filled {
                lit_toward_bar(tc, LIT_TEAL * p.bar)
            } else {
                tc
            };
            quest_badge(
                d,
                q,
                bx,
                by,
                tc,
                dark,
                b == Badge::Filled,
                p.bang,
                if green { 0.0 } else { glow },
                p.pale,
                p.alpha * p.badge_a,
            );
        }
    }
    // lit, the text glows in the bar's teal
    let (haze_c, glow) = if p.bar > 0.0 {
        (QUEST_BAR, glow.max(BAR_LIT_GLOW * p.bar))
    } else {
        (HAZE_C, glow)
    };
    for (i, l) in lines.iter().enumerate() {
        quest_text_in(
            d,
            hud::fine(q.text_x + p.dx, scale),
            dev(y + i as f64 * q.line),
            INNER - q.text_x,
            lh,
            l,
            tone(lit_toward_bar(ink, LIT_TEAL * p.bar), p.pale, p.alpha),
            glow * p.alpha,
            haze_c,
            font,
            q,
        );
    }
    advance
}

/// The crosshair glyph, `q.cross_w` by `q.cross_h` at (x, y), as the game's:
/// an L bracket at each corner, a diamond outline inside them, and a lattice
/// of dots in it (2-3-2 in the list, 2-1-2 in the card).
fn crosshair(d: &mut Draw, q: &Qm, x: f64, y: f64, a: f64, pale: f64) {
    let c = tone(QUEST_DIM, pale, a);
    let (w, h, t, leg) = (q.cross_w, q.cross_h, q.cross_t, q.cross_leg);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    for (bx, hx) in [(x, x), (x + w - leg, x + w - t)] {
        for (by, vy) in [(y, y), (y + h - t, y + h - leg)] {
            d.add(scene::rect(bx, by, leg, t, 0.0, c, 0, 0.0));
            d.add(scene::rect(hx, vy, t, leg, 0.0, c, 0, 0.0));
        }
    }
    let (rx, ry) = (w / 2.0 - t - 1.0, h / 2.0 - t - 1.0);
    let diamond = Shape::poly(&[(cx, cy - ry), (cx + rx, cy), (cx, cy + ry), (cx - rx, cy)]);
    d.add_opt(scene::path(&diamond, 0, c, t, false, false));
    let dots: &[(f64, f64)] = if q.cross_w > CROSS_W {
        &[
            (-1.75, -3.5),
            (1.75, -3.5),
            (-3.5, 0.0),
            (0.0, 0.0),
            (3.5, 0.0),
            (-1.75, 3.5),
            (1.75, 3.5),
        ]
    } else {
        &[
            (-1.5, -1.8),
            (1.5, -1.8),
            (0.0, 0.0),
            (-1.5, 1.8),
            (1.5, 1.8),
        ]
    };
    let k = q.cross_dot;
    for &(dx, dy) in dots {
        d.add(scene::rect(
            cx + dx - k / 2.0,
            cy + dy - k / 2.0,
            k,
            k,
            0.0,
            c,
            0,
            0.0,
        ));
    }
}

/// A chat's Sign as the tracker's badge at (x, y), in the pose `p`: the
/// sign's colours, the pose's badge (filled with its '!', an empty box, or
/// none).
fn sign_badge(d: &mut Draw, q: &Qm, sign: Sign, x: f64, y: f64, p: Pose) {
    let (tc, dark, glow) = match sign {
        Sign::Working | Sign::Needs => (QUEST_YELLOW, QUEST_DARK, p.glow),
        Sign::Unread | Sign::Done => (QUEST_BOX, QUEST_DARK, 0.0),
        Sign::Cut => (QUEST_GREEN, QUEST_GREEN_DARK, p.glow * 0.6),
        Sign::Queued => (QUEST_GREEN, QUEST_GREEN_DARK, 0.0),
    };
    let filled = match p.badge {
        Badge::None => return,
        b => b == Badge::Filled,
    };
    let a = p.alpha * p.badge_a;
    if filled {
        badge_bloom(d, q, x, y, QUEST_BAR, p.bar, a);
    }
    let tc = if filled {
        lit_toward_bar(tc, LIT_TEAL * p.bar)
    } else {
        tc
    };
    quest_badge(
        d,
        q,
        x,
        y,
        tc,
        dark,
        filled,
        p.bang && filled,
        glow,
        p.pale,
        a,
    );
    if p.query {
        // the box's own colour, dark on the filled box of a new sign's blink
        query_mark(d, q, x, y, tone(if filled { dark } else { tc }, p.pale, a));
    }
}

/// A '?' inside the badge at (x, y), drawn as the '!' is, no asset.
fn query_mark(d: &mut Draw, q: &Qm, x: f64, y: f64, ink: u32) {
    let b = q.badge;
    let (ax, ay) = (|k: f64| x + k * b, |k: f64| y + k * b);
    let hook = Shape::parse(&format!(
        "M{},{} Q{},{} {},{} Q{},{} {},{} Q{},{} {},{} V{}",
        ax(0.34),
        ay(0.37),
        ax(0.34),
        ay(0.24),
        ax(0.5),
        ay(0.24),
        ax(0.67),
        ay(0.24),
        ax(0.67),
        ay(0.37),
        ax(0.67),
        ay(0.47),
        ax(0.5),
        ay(0.54),
        ay(0.62),
    ));
    let sw = 0.13 * b;
    d.add_opt(scene::path(&hook, 0, ink, sw, false, false));
    d.add(scene::rect(
        ax(0.5) - sw / 2.0,
        ay(0.70),
        sw,
        sw,
        0.0,
        ink,
        0,
        0.0,
    ));
}

/// Character view's head of a chat's card from `y`, as the game's tracker
/// sets a quest (the spec's section 1): the crosshair, the project in
/// capitals on a line of its own, no badge, held to one (every line's top on
/// a whole device pixel at `scale`); under it the title
/// as the objective, its `sign` the badge on the first line and the text
/// hung at TEXT_X, two lines at most, in the sign's ink (a queued chat's is
/// QUEST_RED with no glow, as the game sets an objective that is not
/// active, and no badge); then the todo list's shown rows and a count
/// of those left out. A chat with no title has its project for the
/// objective and a blank caps line. `same`, the same-file warning and its
/// cyan, goes under the objective, above the todos. Where it ends, and the
/// titles' Split.
#[allow(clippy::too_many_arguments)]
fn quest(
    d: &mut Draw,
    m: &dyn Measure,
    sign: Sign,
    project: &str,
    title: &str,
    todos: &[Todo],
    motion: Option<&Motion>,
    same: Option<(SameFile, u32)>,
    quiet: bool,
    y: f64,
    scale: f64,
) -> (f64, Split) {
    let q = &CARD_Q;
    let dev = |v: f64| hud::dev(v, scale);
    let face = hud::face(m);
    let rows = motion.map_or(&[][..], |mo| &mo.rows[..]);
    let wp = pose(Mark::Doing, Fx::Rest);
    let first = d.prims.len();
    if wp.bang {
        crosshair(d, q, INNER - q.cross_w, y - 1.0, wp.alpha, wp.pale);
    }
    let (caps, name) = if title.trim().is_empty() {
        ("", project)
    } else {
        (project, title)
    };
    let (cf, bf) = (caps_font(face, q), quest_font(face, q));
    let caps_shown = !caps.trim().is_empty();
    if caps_shown {
        let cw = INNER - q.cross_w - 4.0;
        let th = m.size("AG", cf, None, 0).1;
        let mut up = caps.trim().to_uppercase();
        if width(m, &up, cf) > cw {
            up = elide(m, &up, cf, cw);
        }
        quest_text(
            d,
            0.0,
            dev(y),
            cw,
            th,
            &up,
            tone(QUEST_YELLOW, wp.pale, wp.alpha),
            wp.glow * wp.alpha,
            cf,
            q,
        );
    }
    let name_at = (first, d.prims.len());
    let caps_ink = caps_shown.then(|| d.prims.len() - 1);
    // the objective: the badge on the first line, centred on the capitals
    let (ow, oy) = (INNER - q.text_x, dev(y + q.pitch));
    let lh = m.size("Ag", bf, None, 0).1;
    let lines = two_lines(m, wrap_text(m, name, bf, ow), bf, ow);
    // a finished chat's ink has no glow, like a done row's
    let (ink, glow) = sign_ink(sign, wp.glow);
    sign_badge(
        d,
        q,
        sign,
        q.badge_x,
        hud::fine(oy + lh / 2.0 - q.badge / 2.0, scale),
        Pose {
            query: quiet,
            ..sign_pose(sign, None)
        },
    );
    for (i, l) in lines.iter().enumerate() {
        quest_text(
            d,
            dev(q.text_x),
            dev(oy + i as f64 * q.line),
            ow,
            lh,
            l,
            tone(ink, wp.pale, wp.alpha),
            glow * wp.alpha,
            bf,
            q,
        );
    }
    let spill = (lines.len().max(1) - 1) as f64 * q.line;
    let mut ry = oy + spill + q.pitch;
    let mut end = oy + spill + lh;
    let mut split = Split {
        y: end,
        from: d.prims.len(),
        name: name_at,
        ink: caps_ink,
        warned: None,
    };
    // past the split: in the box, not floating with the titles
    if let Some((w, cyan)) = same {
        end = same_file_lines(d, m, face, &w, cyan, end, scale);
        ry = end + q.pitch - lh;
        split.warned = todos.is_empty().then_some(end);
    }
    if todos.is_empty() {
        return (end, split);
    }
    let (shown, left) = quest_shown(todos);
    for i in shown {
        let t = &todos[i];
        let wrapped = wrap_text(m, &t.text, bf, INNER - q.text_x);
        let fx = rows.get(i).copied().unwrap_or_default();
        end = ry + (wrapped.len().max(1) - 1) as f64 * q.line + lh;
        ry += quest_row(d, m, face, &wrapped, t.mark, fx, ry, scale);
    }
    if left > 0 {
        let f = Font::new(11.0).weight(500).face(face);
        let h = m.size("Ag", f, None, 0).1;
        d.add(scene::text(
            dev(q.text_x),
            dev(ry),
            INNER - q.text_x,
            h,
            &format!("+{left} more"),
            tone(QUEST_RED, wp.pale, wp.alpha * 0.75),
            f,
            false,
            0,
            0,
        ));
        end = ry + h;
    }
    (end, split)
}

// Character view's quest list: the chats as the game's quests, a project a
// caps header and a chat an objective under it, each with its clock.
// The room a row's clock keeps at its right (its widest, "12h59", and a gap),
// the gap before a group, and the height of the "+N more" line
const TIMER_W: f64 = 52.0;
const GROUP_GAP: f64 = 13.0;
const MORE_LINE: f64 = 27.0;
// the quest window's width, its padding (it holds the haze's reach), and the
// body between: the objective's column is 398 - 53 - 52 = 293, the game's wrap
const QUEST_W: f64 = 426.0;
const LIST_PAD_X: f64 = 14.0;
const LIST_PAD_TOP: f64 = 14.0;
const LIST_PAD_BOTTOM: f64 = 14.0;
const LIST_INNER: f64 = QUEST_W - 2.0 * LIST_PAD_X;

/// What the quest list is drawn from.
pub struct QuestsIn<'a> {
    pub snap: &'a Value,
    pub now_ms: i64,
    pub opacity: f64,
    /// device pixels a unit: the window's scale factor
    pub scale: f64,
    /// the height the list may take, units: past it the rows are left to a
    /// "+N more"
    pub cap_h: f64,
    /// each chat row's sign and since when it was this (`signs_after`):
    /// a row blinks for COMPLETE_MS from it
    pub signs: &'a Signs,
    /// Windows' animations off: nothing blinks
    pub still: bool,
    /// the project's "(new chat)" row to show, as `App::hover` found the
    /// pointer on its spot: the group's `folder_key` and which spot. None
    /// for none: the list is then as it was before the row existed
    pub new_at: Option<(&'a str, Spot)>,
    /// the row a new chat is opening from (`hud::new_key`) and its wheel's
    /// turn, 0 to 1: that row's empty box is the wheel until the open is
    /// raised. A chat's own row draws none here, as before
    pub opening: Option<(&'a str, f64)>,
}

/// Where on a project the pointer brings its "(new chat)" row: on its title
/// (the row stands under it, at the top of the project's chats) or on the
/// narrow zone under its last chat (the row stands there, at the foot).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Top,
    Foot,
}

/// Each chat row's key to its Sign and the epoch ms it became that.
pub type Signs = BTreeMap<String, (Sign, i64)>;

/// A stamp long ago: a sign that has been so, or came with the first frame.
const SIGN_OLD: i64 = i64::MIN / 2;

/// The chat rows' signs after the snapshot `snap` at `now`: a row whose sign
/// changed from `prev`'s, or that is new once `primed`, is stamped `now`;
/// one unchanged keeps its stamp; a key gone from the snapshot drops. Not
/// `primed` (the first frame from a snapshot), every row is taken as it
/// stands, none blinking.
pub fn signs_after(prev: &Signs, snap: &Value, now: i64, primed: bool) -> Signs {
    model::list(snap, "rows")
        .into_iter()
        .filter(|r| !eq(&s(r, "kind"), "recent"))
        .map(|r| {
            let (key, sign) = (s(r, "key"), hud::row_sign(r));
            let at = match prev.get(&key) {
                Some(&(was, at)) if was == sign => at,
                _ if primed => now,
                _ => SIGN_OLD,
            };
            (key, (sign, at))
        })
        .collect()
}

/// The chat rows' keys in `snap`: the quests, the Recent lines left out.
pub fn quest_keys(snap: &Value) -> Vec<String> {
    model::list(snap, "rows")
        .into_iter()
        .filter(|r| !eq(&s(r, "kind"), "recent"))
        .map(|r| s(r, "key"))
        .collect()
}

/// The keys of the chat rows in `snap` not in `known`, every key the list
/// has shown: the quests new to the list, each for its NEW QUEST banner. A
/// row that left and came back (a delete the host refused) is known, so
/// it is no new quest, nor is a tab no process holds (the host's `tab`):
/// a window's start lists its restored tabs in data/open-tabs seconds
/// after the first snapshot, old chats all. Nor is a VS Code task, which is
/// no chat.
pub fn arrivals(known: &BTreeSet<String>, snap: &Value) -> Vec<String> {
    model::list(snap, "rows")
        .into_iter()
        .filter(|r| !eq(&s(r, "kind"), "recent"))
        .filter(|r| model::get(r, "tab").and_then(|v| v.as_bool()) != Some(true))
        .filter(|r| !model::row_task(r))
        .map(|r| s(r, "key"))
        .filter(|k| !known.contains(k))
        .collect()
}

/// The last of [arrivals], for the desk device, which plays one. None for
/// none.
pub fn arrived(known: &BTreeSet<String>, snap: &Value) -> Option<String> {
    arrivals(known, snap).pop()
}

/// How long a new quest's banner waits for its AI title, ms: past it, the
/// first prompt the row shows is its title.
pub const TITLE_WAIT: i64 = 10_000;

/// Whether the row `key` has its title: false only while a Claude chat's
/// row shows its first prompt (the host's `titled`), before the AI names
/// it. A row without the field (Codex, a job) has it.
pub fn titled(snap: &Value, key: &str) -> bool {
    model::list(snap, "rows")
        .into_iter()
        .find(|r| s(r, "key") == key)
        .is_none_or(|r| model::get(r, "titled").and_then(|v| v.as_bool()) != Some(false))
}

/// The quest list drawn, in its window's units.
pub struct Quests {
    /// when next a row's blink moves, epoch ms; None while all stand
    pub wake: Option<i64>,
    pub prims: Vec<Prim>,
    pub w: f64,
    pub h: f64,
    /// each chat row drawn, its rect in the window's units
    pub items: Vec<Item>,
    /// what of the window takes the pointer: the rows, the headers and the
    /// "+N more"
    pub region: Vec<[f64; 4]>,
    /// where the pointer brings a project's "(new chat)" row, as `(folder
    /// key, spot, rect)`: each title and each foot zone of a project with a
    /// folder to open, and the row's own rect while it is shown (the pointer
    /// moving from the title or zone onto it keeps it). The foot zones are
    /// not in `region`: the window takes the pointer there too, which
    /// stage.rs adds
    pub spots: Vec<(String, Spot, [f64; 4])>,
    /// the titles a click opens something from, as `(hud::new_key, rect)`:
    /// each project with a chat that needs the user (model::most_urgent). The
    /// window takes the pointer there (App::title_check)
    pub titles: Vec<(String, [f64; 4])>,
}

/// A chat's row of the quest list at body y `y`: its state's badge and its
/// objective's `lines` as `quest` sets them, and on the first line the clock
/// at the right, smaller than the objective and on its baseline. `since` is
/// the ms its sign has been this one, None for a sign at rest: the done
/// blink plays for the first COMPLETE_MS of it. `still`: animations are off.
#[allow(clippy::too_many_arguments)]
fn quest_chat(
    d: &mut Draw,
    m: &dyn Measure,
    face: &'static str,
    row: &Value,
    lines: &[String],
    y: f64,
    now_ms: i64,
    scale: f64,
    since: Option<i64>,
    still: bool,
) {
    let dev = |v: f64| hud::dev(v, scale);
    let q = &LIST_Q;
    let bf = quest_font(face, q);
    let lh = m.size("Ag", bf, None, 0).1;
    let sign = hud::row_sign(row);
    let wp = sign_pose(sign, since);
    let (ink, glow) = sign_ink(sign, wp.glow);
    let by = hud::fine(y + lh / 2.0 - q.badge / 2.0, scale);
    let tint = QUEST_BAR;
    completion_bar(d, m, q, bf, lines, by, &wp, tint);
    if model::row_task(row) {
        let (hex, spanner, sw) = art::spanner_badge(q.badge, q.badge_x, by);
        let c = tone(ink, wp.pale, wp.alpha);
        d.add_opt(scene::path(&hex, 0, c, sw, false, false));
        d.add_opt(scene::path(&spanner, c, 0, 0.0, false, false));
    } else {
        let query = model::quiet(row).is_some();
        sign_badge(d, q, sign, q.badge_x, by, Pose { query, ..wp });
    }
    // lit, the text glows in the bar's colour
    let (haze_c, glow) = if wp.bar > 0.0 {
        (tint, glow.max(BAR_LIT_GLOW * wp.bar))
    } else {
        (HAZE_C, glow)
    };
    for (i, l) in lines.iter().enumerate() {
        quest_text_in(
            d,
            dev(q.text_x),
            dev(y + i as f64 * q.line),
            LIST_INNER - q.text_x - TIMER_W,
            lh,
            l,
            tone(lit_toward_bar(ink, LIT_TEAL * wp.bar), wp.pale, wp.alpha),
            glow * wp.alpha,
            haze_c,
            bf,
            q,
        );
    }
    let clock = model::format_row_clock(&model::row_clock(row), now_ms);
    let clock = clock.trim();
    let cf = clock_font(face);
    let (tw, th) = m.size(clock, cf, None, 0);
    // the running agents and commands left of the clock's column, so they line up
    let right = LIST_INNER - TIMER_W.max(tw + 8.0);
    let marks = daemons::marks(row);
    daemons::pips(d, right, dev(y + lh / 2.0), &marks, now_ms, still);
    if same_file(row).is_some() {
        // left of the pips, which keep their place from row to row
        let end = match marks.len() {
            0 => right,
            n => right - daemons::pips_w(n) + 4.0,
        };
        warn_mark(d, end - WARN, dev(y) + lh / 2.0, scale);
    }
    // the baseline sits 0.8 of a line's box down, in either size
    quest_text(
        d,
        LIST_INNER - tw,
        dev(y + (lh - th) * 0.8),
        tw,
        th,
        clock,
        QUEST_RED,
        0.6,
        cf,
        q,
    );
}

/// A quest row's clock: smaller than the objective (21), so its column
/// keeps the window near the game's tracker, which has no clocks.
fn clock_font(face: &'static str) -> Font {
    Font::new(17.0).weight(600).face(face)
}

// a folded title's mark and count: the mark's size, and how far after the name
// it starts and the count after it
const TITLE_MARK: f64 = 17.0;
const TITLE_GAP: f64 = 8.0;
const TITLE_FIGURE_GAP: f64 = 3.0;

/// A project's caps header at body y `y`: the crosshair at the right, the
/// `name` in capitals, and after it, the list folded, the mark and count of
/// what its chats `need` of the user, pushed on `d` in the window's pad. The
/// name is elided to fit, the count never.
#[allow(clippy::too_many_arguments)]
fn quest_head(
    d: &mut Draw,
    m: &dyn Measure,
    face: &'static str,
    name: &str,
    need: Option<(model::Need, usize)>,
    y: f64,
    opacity: f64,
    scale: f64,
) {
    let q = &LIST_Q;
    let cf = caps_font(face, q);
    let wp = pose(Mark::Doing, Fx::Rest);
    let dev = |v: f64| hud::dev(v, scale);
    let (px, py) = (dev(LIST_PAD_X) as f32, dev(LIST_PAD_TOP) as f32);
    let mut h = Draw::new(opacity);
    crosshair(
        &mut h,
        q,
        LIST_INNER - q.cross_w,
        y - 1.0,
        wp.alpha,
        wp.pale,
    );
    let badge = need.map(|(kind, n)| {
        let count = n.to_string();
        let w = width(m, &count, cf);
        (kind, count, w)
    });
    let taken = badge.as_ref().map_or(0.0, |(_, _, w)| {
        TITLE_GAP + TITLE_MARK + TITLE_FIGURE_GAP + w
    });
    let cwid = LIST_INNER - q.cross_w - 6.0 - taken;
    let mut up = name.to_string();
    if width(m, &up, cf) > cwid {
        up = elide(m, &up, cf, cwid);
    }
    let th = m.size("AG", cf, None, 0).1;
    quest_text(
        &mut h,
        0.0,
        dev(y),
        cwid,
        th,
        &up,
        tone(QUEST_YELLOW, wp.pale, wp.alpha),
        wp.glow * wp.alpha,
        cf,
        q,
    );
    if let Some((kind, count, w)) = badge {
        // in this view's colours, those of the rows it counts: Panel view's
        // red for cut off is here the colour of the finished rows
        let sign = match kind {
            model::Need::Waiting => Sign::Needs,
            model::Need::Cut => Sign::Cut,
            model::Need::Unread => Sign::Unread,
        };
        let (ink, glow) = sign_ink(sign, wp.glow);
        let ink = tone(ink, wp.pale, wp.alpha);
        let x = width(m, &up, cf).min(cwid) + TITLE_GAP;
        let top = dev(y + (th - TITLE_MARK) / 2.0);
        h.add_opt(scene::canon(kind.mark(), x, top, TITLE_MARK, ink));
        quest_text(
            &mut h,
            x + TITLE_MARK + TITLE_FIGURE_GAP,
            dev(y),
            w,
            th,
            &count,
            ink,
            glow * wp.alpha,
            cf,
            q,
        );
    }
    for mut p in h.prims {
        p.x += px;
        p.y += py;
        d.prims.push(p);
    }
}

// the "(new chat)" row: its ink's strength (it is a faint checkbox, no
// state), and how tall the hover zone under a project's last chat is, units
const NEW_ALPHA: f64 = 0.55;
const FOOT_H: f64 = 6.0;

/// The "(new chat)" row at body y `y`, as a chat's row is set but faint: an
/// empty `quest_badge` box and the words in `quest_text`'s metrics, no clock.
/// While its open runs (`turn` set) the box is the opening wheel, as a
/// panel tile's mark is, and stronger: it is at work.
fn quest_new(
    d: &mut Draw,
    m: &dyn Measure,
    face: &'static str,
    y: f64,
    opacity: f64,
    scale: f64,
    turn: Option<f64>,
) {
    let q = &LIST_Q;
    let dev = |v: f64| hud::dev(v, scale);
    let bf = quest_font(face, q);
    let lh = m.size("Ag", bf, None, 0).1;
    let by = hud::fine(y + lh / 2.0 - q.badge / 2.0, scale);
    let mut r = Draw::new(opacity);
    match turn {
        Some(turn) => r.add_opt(scene::path(
            &Shape::spinner(
                q.badge_x + q.badge / 2.0,
                by + q.badge / 2.0,
                q.badge / 2.0 - art::MARK_STROKE / 2.0,
                turn,
            ),
            0,
            tone(QUEST_BOX, 0.0, 0.9),
            art::MARK_STROKE,
            true,
            true,
        )),
        None => quest_badge(
            &mut r, q, q.badge_x, by, QUEST_BOX, QUEST_DARK, false, false, 0.0, 0.0, NEW_ALPHA,
        ),
    }
    quest_text(
        &mut r,
        dev(q.text_x),
        dev(y),
        LIST_INNER - q.text_x,
        lh,
        "(new chat)",
        tone(QUEST_RED, 0.0, NEW_ALPHA),
        0.0,
        bf,
        q,
    );
    let (px, py) = (dev(LIST_PAD_X) as f32, dev(LIST_PAD_TOP) as f32);
    for mut p in r.prims {
        p.x += px;
        p.y += py;
        d.prims.push(p);
    }
}

/// `group`'s "(new chat)" row at body y `*y` of the list, standing at `spot`:
/// drawn, a region and an item of its own (a synthetic `newchat` row, its key
/// `hud::new_key`; no tile, it is no chat to swipe), its rect a spot, and
/// `*y` moved past it.
#[allow(clippy::too_many_arguments)]
fn quest_new_row(
    d: &mut Draw,
    out: &mut Quests,
    m: &dyn Measure,
    face: &'static str,
    group: &hud::FolderGroup,
    spot: Spot,
    y: &mut f64,
    inp: &QuestsIn,
) {
    let q = &LIST_Q;
    let key = hud::new_key(&group.key);
    let turn = inp.opening.filter(|(k, _)| *k == key).map(|(_, t)| t);
    quest_new(d, m, face, *y, inp.opacity, inp.scale, turn);
    let rect = [0.0, LIST_PAD_TOP + *y - 5.0, QUEST_W, q.pitch];
    out.region.push(rect);
    out.spots.push((group.key.clone(), spot, rect));
    out.items.push(Item {
        row: serde_json::json!({
            "key": key, "kind": "newchat", "cwd": group.cwd, "project": group.name,
        }),
        key,
        rect,
        tile: None,
        tip: String::new(),
    });
    *y += q.pitch;
}

/// A header's click, where its chats need the user: the next of them
/// (App::quest_titles).
fn title_hit(d: &mut Draw, out: &mut Quests, group: &hud::FolderGroup, head: [f64; 4]) {
    let key = hud::new_key(&group.key);
    let [x, top, w, h] = head;
    let id = format!("title:{key}");
    d.add(scene::hit(&id, x, top, w, h, 0.0, scene::HAND, 0));
    out.titles.push((key, head));
}

/// The list's last line at body y `y`, `x` in: `left` chats, or folded
/// projects, that did not fit.
#[allow(clippy::too_many_arguments)]
fn quest_more(
    d: &mut Draw,
    out: &mut Quests,
    m: &dyn Measure,
    face: &'static str,
    left: usize,
    x: f64,
    y: f64,
    scale: f64,
) {
    let dev = |v: f64| hud::dev(v, scale);
    let f = Font::new(18.0).weight(500).face(face);
    let h = m.size("Ag", f, None, 0).1;
    d.add(scene::text(
        dev(LIST_PAD_X + x),
        dev(LIST_PAD_TOP + y),
        LIST_INNER - x,
        h,
        &format!("+{left} more"),
        tone(QUEST_RED, 0.0, 0.75),
        f,
        false,
        0,
        0,
    ));
    out.region.push([0.0, LIST_PAD_TOP + y, QUEST_W, MORE_LINE]);
}

/// The quest list folded (the bar's fold button): a header alone for each
/// project with chats, in the open list's order, after its name the mark and
/// count of what its chats need of the user. No chat's row, so no item to
/// hover or swipe and no spot for a "(new chat)" one. Past `cap_h` the
/// projects left are "+N more".
pub fn quest_folded(inp: &QuestsIn, m: &dyn Measure) -> Quests {
    let q = &LIST_Q;
    let mut out = Quests {
        wake: None,
        prims: Vec::new(),
        w: 0.0,
        h: 0.0,
        items: Vec::new(),
        region: Vec::new(),
        spots: Vec::new(),
        titles: Vec::new(),
    };
    let groups: Vec<hud::FolderGroup> = hud::folder_groups(inp.snap)
        .into_iter()
        .filter(|g| !g.rows.is_empty())
        .collect();
    if groups.is_empty() {
        return out;
    }
    let total = groups.len();
    let tall = |n: usize| n as f64 * q.pitch + n.saturating_sub(1) as f64 * GROUP_GAP;
    let fits = |n: usize| {
        let more = if n < total { MORE_LINE } else { 0.0 };
        LIST_PAD_TOP + tall(n) + more + LIST_PAD_BOTTOM <= inp.cap_h
    };
    let n = (0..=total).rev().find(|&n| fits(n)).unwrap_or(0);
    let face = hud::face(m);
    let mut d = Draw::new(inp.opacity);
    for (i, group) in groups.iter().take(n).enumerate() {
        let y = tall(i) + if i > 0 { GROUP_GAP } else { 0.0 };
        let need = model::most_urgent(&group.rows);
        quest_head(
            &mut d,
            m,
            face,
            &group.name,
            need,
            y,
            inp.opacity,
            inp.scale,
        );
        let head = [0.0, LIST_PAD_TOP + y - 5.0, QUEST_W, q.pitch];
        out.region.push(head);
        if need.is_some() {
            title_hit(&mut d, &mut out, group, head);
        }
    }
    let mut y = tall(n);
    if n < total {
        // under the names: a folded list has no chats' column
        quest_more(&mut d, &mut out, m, face, total - n, 0.0, y, inp.scale);
        y += MORE_LINE;
    }
    out.prims = d.prims;
    out.w = QUEST_W;
    out.h = LIST_PAD_TOP + y + LIST_PAD_BOTTOM;
    out
}

/// Character view's quest list: every chat but the Recent lines in the
/// order of `hud::tier`, a project's together under a caps header, the
/// projects in the order of their most urgent chat; each chat a row with its
/// state's badge, its title (two lines at most) and its clock, always. Past
/// `cap_h` the rest is "+N more". After the chats, a header alone for each
/// VS Code window's folder (`ui.windows`) with no chat, while they fit and
/// no chat was cut. With `new_at` set, that project's "(new chat)" row
/// stands under its title or under its last chat, the rows below moved down
/// by it, if it fits `cap_h`; the list as drawn with none is the same as
/// before the row existed.
pub fn quest_list(inp: &QuestsIn, m: &dyn Measure) -> Quests {
    let q = &LIST_Q;
    let w = QUEST_W;
    let mut out = Quests {
        wake: None,
        prims: Vec::new(),
        w: 0.0,
        h: 0.0,
        items: Vec::new(),
        region: Vec::new(),
        spots: Vec::new(),
        titles: Vec::new(),
    };
    let mut groups = hud::folder_groups(inp.snap);
    if groups.is_empty() {
        return out;
    }
    // of all a folder's chats, those cut below too
    let needs: BTreeSet<String> = groups
        .iter()
        .filter(|g| model::most_urgent(&g.rows).is_some())
        .map(|g| g.key.clone())
        .collect();
    // a group keeps the snapshot's order of its chats; here they stand by
    // place, the order of equals kept
    for g in &mut groups {
        g.rows.sort_by_key(|r| hud::place(r));
    }
    let total: usize = groups.iter().map(|g| g.rows.len()).sum();
    let face = hud::face(m);
    let bf = quest_font(face, q);
    // the title as its lines: it keeps off the clock, however wide the clock
    let titled = |row: &Value| {
        let name = model::quest_title(row);
        let clock = model::format_row_clock(&model::row_clock(row), inp.now_ms);
        let cw = m.size(clock.trim(), clock_font(face), None, 0).0;
        let pips = daemons::pips_w(daemons::marks(row).len());
        let warn = same_file(row).map_or(0.0, |_| WARN_W);
        let ow = LIST_INNER - q.text_x - TIMER_W.max(cw + 8.0) - pips - warn;
        let lines = two_lines(m, wrap_text(m, &name, bf, ow), bf, ow);
        let advance = (lines.len().max(1) - 1) as f64 * q.line + q.pitch;
        (lines, advance)
    };
    // the chats that fit `cap_h`, cut by hud::keep_order
    let order = hud::keep_order(inp.snap, &groups);
    let tall: Vec<f64> = order.iter().map(|r| titled(r).1).collect();
    let fits = |n: usize| {
        let heads = groups
            .iter()
            .filter(|g| g.rows.iter().any(|r| hud::kept(&order[..n], r)))
            .count() as f64;
        let more = if n < total { MORE_LINE } else { 0.0 };
        let h =
            heads * q.pitch + (heads - 1.0).max(0.0) * GROUP_GAP + tall[..n].iter().sum::<f64>();
        LIST_PAD_TOP + h + more + LIST_PAD_BOTTOM <= inp.cap_h
    };
    let n = (0..=total).rev().find(|&n| fits(n)).unwrap_or(0);
    for g in &mut groups {
        g.rows.retain(|r| hud::kept(&order[..n], r));
    }
    let dev = |v: f64| hud::dev(v, inp.scale);
    let (px, py) = (dev(LIST_PAD_X) as f32, dev(LIST_PAD_TOP) as f32);
    // the headers and the rows in window units
    let mut d = Draw::new(inp.opacity);
    let (mut y, mut drawn) = (0.0, 0);
    'groups: for (gi, group) in groups.iter().filter(|g| !g.rows.is_empty()).enumerate() {
        for (ri, row) in group.rows.iter().enumerate() {
            let key = s(row, "key");
            let (lines, advance) = titled(row);
            let first = ri == 0;
            let gap = if first && gi > 0 { GROUP_GAP } else { 0.0 };
            let need = gap + if first { q.pitch } else { 0.0 } + advance;
            // the "+N more" line is kept room for only while rows remain
            let more = if drawn + 1 < total { MORE_LINE } else { 0.0 };
            if LIST_PAD_TOP + y + need + more + LIST_PAD_BOTTOM > inp.cap_h {
                break 'groups;
            }
            y += gap;
            // a project with no folder has nowhere to open a chat
            let opens = !group.cwd.is_empty();
            if first {
                // the project: the crosshair at the right, the name in caps.
                // Its chats are under it, so it says nothing of them
                quest_head(
                    &mut d,
                    m,
                    face,
                    &group.name,
                    None,
                    y,
                    inp.opacity,
                    inp.scale,
                );
                let head = [0.0, LIST_PAD_TOP + y - 5.0, w, q.pitch];
                out.region.push(head);
                if needs.contains(&group.key) {
                    title_hit(&mut d, &mut out, group, head);
                }
                if opens {
                    out.spots.push((group.key.clone(), Spot::Top, head));
                }
                y += q.pitch;
                // the pointer on the title: the row under it, if this chat
                // still fits under it
                if opens
                    && inp.new_at == Some((group.key.as_str(), Spot::Top))
                    && LIST_PAD_TOP + y + q.pitch + advance + more + LIST_PAD_BOTTOM <= inp.cap_h
                {
                    quest_new_row(&mut d, &mut out, m, face, group, Spot::Top, &mut y, inp);
                }
            }
            let rect = [0.0, LIST_PAD_TOP + y - 5.0, w, advance];
            // a sign changed within the blink's span plays it; held
            // still it shows at once, and no frame is asked for
            let since = inp
                .signs
                .get(&key)
                .filter(|&&(sign, _)| !inp.still && sign == hud::row_sign(row))
                .map(|&(_, at)| inp.now_ms - at)
                .filter(|t| (0..COMPLETE_MS).contains(t));
            if let Some(t) = since {
                let next = inp.now_ms + (COMPLETE_MS - t).min(16);
                out.wake = out.wake.map_or(Some(next), |w| Some(w.min(next)));
            }
            let mut r = Draw::new(inp.opacity);
            quest_chat(
                &mut r, m, face, row, &lines, y, inp.now_ms, inp.scale, since, inp.still,
            );
            for p in &mut r.prims {
                p.x += px;
                p.y += py;
            }
            d.prims.extend(r.prims);
            if rect[3] > 0.5 {
                out.region.push(rect);
            }
            out.items.push(Item {
                key,
                row: (*row).clone(),
                rect,
                tile: Some(rect),
                tip: String::new(),
            });
            y += rect[3];
            drawn += 1;
            // the foot: a thin zone under the project's last chat, no height
            // of its own (the next group's gap or the "+N more" line is
            // there); the pointer on it brings the row, if it fits
            if opens && ri + 1 == group.rows.len() {
                out.spots.push((
                    group.key.clone(),
                    Spot::Foot,
                    [0.0, LIST_PAD_TOP + y - 5.0, w, FOOT_H],
                ));
                let more = if drawn < total { MORE_LINE } else { 0.0 };
                if inp.new_at == Some((group.key.as_str(), Spot::Foot))
                    && LIST_PAD_TOP + y + q.pitch + more + LIST_PAD_BOTTOM <= inp.cap_h
                {
                    quest_new_row(&mut d, &mut out, m, face, group, Spot::Foot, &mut y, inp);
                }
            }
        }
    }
    // a project with no chat, a header alone: none once a chat was cut
    if drawn == total {
        for win in groups.iter().filter(|g| g.rows.is_empty()) {
            let gap = if y > 0.0 { GROUP_GAP } else { 0.0 };
            if LIST_PAD_TOP + y + gap + q.pitch + LIST_PAD_BOTTOM > inp.cap_h {
                break;
            }
            y += gap;
            // no chat, so nothing needs the user
            quest_head(&mut d, m, face, &win.name, None, y, inp.opacity, inp.scale);
            let head = [0.0, LIST_PAD_TOP + y - 5.0, w, q.pitch];
            out.region.push(head);
            let opens = !win.cwd.is_empty();
            if opens {
                out.spots.push((win.key.clone(), Spot::Top, head));
            }
            y += q.pitch;
            if opens
                && inp.new_at == Some((win.key.as_str(), Spot::Top))
                && LIST_PAD_TOP + y + q.pitch + LIST_PAD_BOTTOM <= inp.cap_h
            {
                quest_new_row(&mut d, &mut out, m, face, win, Spot::Top, &mut y, inp);
            }
        }
    }
    if drawn < total {
        quest_more(
            &mut d,
            &mut out,
            m,
            face,
            total - drawn,
            q.text_x,
            y,
            inp.scale,
        );
        y += MORE_LINE;
    }
    out.prims = d.prims;
    out.w = w;
    out.h = LIST_PAD_TOP + y + LIST_PAD_BOTTOM;
    out
}

/// Where a quest tracker's titles end, as the game's float with no box
/// under them (face_hud): their last line's foot, and the first prim past
/// them.
#[derive(Clone, Copy)]
struct Split {
    y: f64,
    from: usize,
    /// the prims of the caps line (the crosshair with it): the dialog
    /// name's part in the appear, and its ink, the one that blooms
    name: (usize, usize),
    ink: Option<usize>,
    /// the foot of the same-file warning, when no todo row follows it
    warned: Option<f64>,
}

/// A chat's head, from its row alone: Character view's quest tracker (quest,
/// its `todos` the tracker's rows) or the panel's project and title, held
/// to two lines. Where it ends, and the tracker's Split.
fn chat_head(
    d: &mut Draw,
    m: &dyn Measure,
    inp: &In,
    sign: Option<Sign>,
    todos: &[Todo],
) -> (f64, Option<Split>) {
    let c = |n: &str| inp.look.argb(n);
    let f12 = Font::new(12.0);
    let mut y = 0.0;
    let (project, title) = (s(inp.row, "project"), s(inp.row, "title"));
    if let Some(sign) = sign {
        let (end, split) = quest(
            d,
            m,
            sign,
            &project,
            &title,
            todos,
            inp.motion.as_ref(),
            same_file(inp.row).map(|w| (w, c("text"))),
            model::quiet(inp.row).is_some(),
            y,
            inp.scale,
        );
        return (end, Some(split));
    }
    if !project.is_empty() {
        y += line(
            d,
            m,
            &[run(project, c("project"), f12.bold())],
            f12,
            0.0,
            y,
            INNER,
        );
    }
    if !title.is_empty() {
        let h = m.size(&title, f12, Some(INNER), 2).1;
        d.add(scene::text(
            0.0,
            y,
            INNER,
            h,
            &title,
            c("text"),
            f12,
            true,
            2,
            0,
        ));
        y += h;
    }
    (y, None)
}

/// The hits over the branch and the context under a chat's head, for the
/// panel's tooltips; a click on one is the card's (App::card_hit).
pub const META_BRANCH: &str = "meta:branch";
pub const META_CTX: &str = "meta:ctx";
/// A mark or figures elsewhere on a card: the words they stand for follow
/// this in the id, and are the tooltip.
pub const META_SAY: &str = "meta:say:";

// that line's marks and the gap after one; its context bar, and the bar's
// cut corner in Character view; the gap before the context on one line with
// the branch, and between the two lines
const META_MARK: f64 = 11.0;
const META_GAP: f64 = 4.0;
const META_BAR_W: f64 = 118.0;
const META_BAR_H: f64 = 6.0;
const META_APART: f64 = 12.0;
const META_LINES: f64 = 2.0;
// Character view's memory cells across the bar's width, the gauge card's cut
// at their foot (ram)
const META_CELLS: usize = 20;
const META_CELL_H: f64 = 8.0;
const META_CELL_GAP: f64 = 1.5;

// the gauge hover card's rows: between a row's parts, before its "out" and
// reset, between rows, a model's name at most, and the cells at least
const USAGE_GAP: f64 = 6.0;
const USAGE_APART: f64 = 8.0;
const USAGE_LINES: f64 = 2.0;
const USAGE_NAME_MAX: f64 = 72.0;
const USAGE_CELLS_MIN: f64 = 60.0;
// a mark's figure stands this far after it
const SAID_GAP: f64 = 3.0;
// the memory card's cells after its word
const USED_APART: f64 = 8.0;
// the tasks line's cells, and the most a list has of them
const TASK_CELL_W: f64 = 5.0;
const TASK_CELL_H: f64 = 9.0;
const TASK_CELL_GAP: f64 = 2.0;
const TASK_NAME_GAP: f64 = 8.0;
const TASK_CELLS: usize = 12;

/// The lines under a chat's head: the branch its folder is on behind a branch
/// mark, the mode the chat is in, in red where nothing is asked, and how full
/// its context is - a bar of the share used, the compact mark where its
/// ceiling is the compacting one, and the figures, all in the share's tone.
/// Each goes on beside the last where it fits, else on a line of its own: a
/// branch cut to what the rest leaves would say nothing. Only a branch wider
/// than the card is cut. In the panel the branch's and the context's words are
/// their tooltip. Its height with the gap over it; 0 for a row that says none.
///
/// Character view draws its solid marks, the context always on its own line,
/// and its bar as memory cells; those say "context" themselves, so the mark
/// for that stands only before a figure with no ceiling, which would be bare.
fn meta_line(d: &mut Draw, m: &dyn Measure, inp: &In, y: f64) -> f64 {
    let branch = model::branch_parts(inp.row);
    let ctx = model::context_figures(inp.row);
    let (mode, loose) = match inp.row.get("modeSaid") {
        Some(v) => (s(v, "word"), v["loose"] == true),
        None => (String::new(), false),
    };
    if branch.is_none() && ctx.is_none() && mode.is_empty() {
        return 0.0;
    }
    let f11 = Font::new(11.0);
    let c = |n: &str| inp.look.argb(n);
    let tone = c(model::context_left(inp.row)
        .and_then(|(_, tone)| tone)
        .unwrap_or("dim"));
    let lead = META_MARK + META_GAP;
    let h = m.size("", f11, None, 0).1;
    // the branch's words, and the width the mark and they take
    let branch = branch.map(|(name, detached)| {
        let word = if detached { " detached" } else { "" };
        let room = INNER - lead - width(m, word, f11);
        let name = if width(m, &name, f11) > room {
            elide(m, &name, f11, room)
        } else {
            name
        };
        let w = lead + width(m, &name, f11) + width(m, word, f11);
        let mark = if detached { "detached" } else { "branch" };
        (
            mark,
            [run(name, c("dim"), f11), run(word, c("faint"), f11)],
            w,
        )
    });
    let ctx = ctx.map(|x| {
        let bar = x.used.map_or(0.0, |_| META_BAR_W + 2.0 * META_GAP);
        let squeeze = if x.compacts { lead } else { 0.0 };
        let w = lead + bar + squeeze + width(m, &x.figures, f11);
        (x, w)
    });
    let hud = inp.head.is_some();
    let mode_w = width(m, &mode, f11);
    let top = y + 1.0;
    let mut at = (0.0, top);
    // moves on for a part `w` wide: beside the last, or under it
    let mut first = true;
    let mut place = |at: &mut (f64, f64), w: f64, alone: bool| {
        if std::mem::take(&mut first) {
        } else if !alone && at.0 + META_APART + w <= INNER {
            at.0 += META_APART;
        } else {
            *at = (0.0, at.1 + h + META_LINES);
        }
    };
    // a mark's top on a line of `h`
    let down = ((h - META_MARK) / 2.0).max(0.0);
    let mark = |d: &mut Draw, name: &str, x: f64, y: f64, argb: u32| {
        let draw = if hud { scene::canon } else { scene::mark };
        d.add_opt(draw(name, x, y, META_MARK, argb));
    };
    let hit = |d: &mut Draw, id: &str, x: f64, y: f64, w: f64| {
        if !hud {
            d.add(scene::hit(id, x, y, w, h, 0.0, scene::HAND, 0));
        }
    };
    if let Some((name, runs, w)) = &branch {
        place(&mut at, *w, false);
        mark(d, name, 0.0, at.1 + down, c("dim"));
        line(d, m, runs, f11, lead, at.1, INNER - lead);
        // to the card's edge where nothing stands beside it
        let next = match (&ctx, mode.is_empty()) {
            (_, false) => mode_w,
            (Some(x), true) => x.1,
            (None, true) => INNER,
        };
        let beside = w + META_APART + next <= INNER;
        hit(d, META_BRANCH, 0.0, at.1, if beside { *w } else { INNER });
        at.0 = *w;
    }
    if !mode.is_empty() {
        place(&mut at, mode_w, false);
        let ink = c(if loose { "critical" } else { "dim" });
        line(d, m, &[run(mode, ink, f11)], f11, at.0, at.1, INNER - at.0);
        at.0 += mode_w;
    }
    if let Some((x, w)) = &ctx {
        place(&mut at, *w, hud);
        let (left, ly) = at;
        hit(d, META_CTX, left, ly, INNER - left);
        let cells = hud && x.used.is_some();
        if !cells {
            mark(d, "context", left, ly + down, tone);
        }
        let mut cx = if cells { left } else { left + lead };
        if let Some(used) = x.used {
            if cells {
                let top = ly + (h - META_CELL_H) / 2.0;
                context_cells(d, inp, cx, top, META_BAR_W, used, tone);
                cx += META_BAR_W + 2.0 * META_GAP;
            } else {
                cx += META_GAP;
                let top = ly + (h - META_BAR_H) / 2.0;
                context_bar(d, inp, cx, top, META_BAR_W, used, tone);
                cx += META_BAR_W + META_GAP;
            }
        }
        if x.compacts {
            mark(d, "compact", cx, ly + down, tone);
            cx += lead;
        }
        let figures = [run(x.figures.clone(), tone, f11)];
        line(d, m, &figures, f11, cx, ly, INNER - cx);
    }
    1.0 + at.1 - top + h
}

/// The panel's context bar at (x, y), `wide`: its track, and over it the
/// `used` share in `tone`, round-ended.
fn context_bar(d: &mut Draw, inp: &In, x: f64, y: f64, wide: f64, used: f64, tone: u32) {
    let shape = |w: f64| Shape::rrect(x, y, w, META_BAR_H, (META_BAR_H / 2.0).min(w / 2.0));
    let track = inp.look.argb("track");
    d.add_opt(scene::path(&shape(wide), track, 0, 0.0, false, false));
    let on = wide * used;
    if on >= 1.0 {
        d.add_opt(scene::path(&shape(on), tone, 0, 0.0, false, false));
    }
}

/// Character view's share at (x, y): the gauge card's memory cells across
/// `wide`, the `used` share of them in `tone`, to the nearest cell.
fn context_cells(d: &mut Draw, inp: &In, x: f64, y: f64, wide: f64, used: f64, tone: u32) {
    let pitch = (wide + META_CELL_GAP) / META_CELLS as f64;
    let lit = (used * META_CELLS as f64).round() as usize;
    let size = (pitch - META_CELL_GAP, META_CELL_H, META_CELL_GAP);
    cells(d, inp, (x, y), size, META_CELLS, lit, tone);
}

/// `n` cells from `at`, each `size`'s width and height and its gap apart, cut
/// as the gauge card's memory cells, the first `lit` in `tone`, the rest in
/// the track's colour.
fn cells(
    d: &mut Draw,
    inp: &In,
    at: (f64, f64),
    size: (f64, f64, f64),
    n: usize,
    lit: usize,
    tone: u32,
) {
    let (w, h, gap) = size;
    let track = inp.look.argb("track");
    for i in 0..n {
        let x = at.0 + i as f64 * (w + gap);
        let cell = art::chamfer(x, at.1, w, h, 0.0, 0.0, 0.0, PIP_CUT);
        let ink = if i < lit { tone } else { track };
        d.add_opt(scene::path(&cell, ink, 0, 0.0, false, false));
    }
}

/// A mark standing for words, `size` square at (x, y): Character view's solid
/// one (`hud`), Panel view's line one.
fn view_mark(d: &mut Draw, hud: bool, name: &str, x: f64, y: f64, size: f64, argb: u32) {
    let draw = if hud { scene::canon } else { scene::mark };
    d.add_opt(draw(name, x, y, size, argb));
}

/// The words a mark or figures at this box stand for, as Panel view's
/// tooltip; Character view shows none.
fn say_hit(d: &mut Draw, inp: &In, words: &str, x: f64, y: f64, w: f64, h: f64) {
    if inp.head.is_none() {
        let id = format!("{META_SAY}{words}");
        d.add(scene::hit(&id, x, y, w, h, 0.0, scene::HAND, 0));
    }
}

/// "2 of 5 · Write the card" apart: done, count and the task's name ("" for
/// none). None for any other words.
fn task_figures(tasks: &str) -> Option<(usize, usize, &str)> {
    let sep = format!(" {DOT} ");
    let (figures, name) = tasks.split_once(&sep).unwrap_or((tasks, ""));
    let (done, count) = figures.split_once(" of ")?;
    Some((done.parse().ok()?, count.parse().ok()?, name))
}

/// The share of memory in use a memory card's first line says ("92% used",
/// hud::status_boxes); None for any other card or words.
fn used_share(word: &str, text: &str) -> Option<u32> {
    if !is_in(word, &["LEAK", "MEMORY"]) {
        return None;
    }
    let first = text.split('\n').next()?.strip_suffix("% used")?;
    first.parse().ok().filter(|&p| p <= 100)
}

/// A leak's "node grew 3 GB in 12 min" as "node +3 GB in 12m", the rest of
/// the line kept; None for a line that says no such growth.
fn grown(line: &str) -> Option<String> {
    let (name, rest) = line.split_once(" grew ")?;
    let mut parts = rest.splitn(4, ' ');
    let (n, unit, word, tail) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let digits = tail.len() - tail.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let (mins, tail) = tail.split_at(digits);
    let after = tail.strip_prefix(" min")?;
    let fits = n.replace(',', ".").parse::<f64>().is_ok()
        && is_in(unit, &["KB", "MB", "GB", "TB"])
        && word == "in"
        && !mins.is_empty()
        && !after.starts_with(char::is_alphanumeric);
    fits.then(|| format!("{name} +{n} {unit} in {mins}m{after}"))
}

/// A marker's words as its card shows them: the share in use taken off (the
/// cells say it), and a leak's growth in figures - each of those lines with
/// the words it stands for.
fn figures_of(word: &str, text: &str, used: Option<u32>) -> (String, Vec<(String, String)>) {
    let mut said = Vec::new();
    let lines = text
        .split('\n')
        .skip(usize::from(used.is_some()))
        .map(|l| match grown(l).filter(|_| eq(word, "LEAK")) {
            Some(short) => {
                said.push((short.clone(), l.to_string()));
                short
            }
            None => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    (lines, said)
}

/// How wide the memory card's cells and percent are.
fn used_width(m: &dyn Measure, pct: u32) -> f64 {
    let f = Font::new(10.0).bold();
    META_BAR_W + USAGE_GAP + width(m, &format!("{pct}%"), f)
}

/// A memory card's share in use at x on a line `h` high from the top: cells
/// (Panel view's round bar) and the percent, in `tone`.
fn used_cells(d: &mut Draw, m: &dyn Measure, inp: &In, x: f64, h: f64, pct: u32, tone: u32) {
    let used = f64::from(pct) / 100.0;
    if inp.head.is_some() {
        context_cells(d, inp, x, (h - META_CELL_H) / 2.0, META_BAR_W, used, tone);
    } else {
        context_bar(d, inp, x, (h - META_BAR_H) / 2.0, META_BAR_W, used, tone);
    }
    let f = Font::new(10.0).bold();
    let words = format!("{pct}%");
    let (w, th) = m.size(&words, f, None, 0);
    let at = x + META_BAR_W + USAGE_GAP;
    d.add(scene::text(
        at,
        (h - th) / 2.0,
        w,
        th,
        &words,
        tone,
        f,
        false,
        0,
        0,
    ));
    say_hit(d, inp, &format!("{pct}% used"), x, 0.0, at + w - x, h);
}

/// A chat's state as Character view's card shows it; None on the panel's.
fn sign_of(inp: &In) -> Option<Sign> {
    match inp.head.as_ref().map(|h| &h.glyph) {
        Some(Glyph::Quest(sign)) => Some(*sign),
        _ => None,
    }
}

/// A message's outline, its box `w` by `h` at (x, y) and its tail under
/// that: a nick at each top corner, a bevel at the foot corner away from the
/// speaker, and at the one beside them the side running on `MSG_TAIL_H` past
/// the foot, then slanting `MSG_TAIL_W` in to meet it - the received one's at
/// the left, the `sent` one's mirrored. Inset half a unit for its edge.
fn msg_bubble(x: f64, y: f64, w: f64, h: f64, sent: bool) -> Shape {
    let (l, t, r, b) = (x + 0.5, y + 0.5, x + w - 0.5, y + h - 0.5);
    let (n, v) = (MSG_NICK, MSG_BEVEL);
    let (tw, th) = (MSG_TAIL_W, MSG_TAIL_H);
    let (near, far) = if sent {
        ([(r, b + th), (r - tw, b)], [(l + v, b), (l, b - v)])
    } else {
        ([(l + tw, b), (l, b + th)], [(r, b - v), (r - v, b)])
    };
    let mut pts = vec![(l, t + n), (l + n, t), (r - n, t), (r, t + n)];
    if sent {
        pts.extend(near);
        pts.extend(far);
    } else {
        pts.extend(far);
        pts.extend(near);
    }
    Shape::poly(&pts)
}

// the chat card's stream: Claude's messages at the left, yours at the right
// (MSG_W of the body wide), the time of each in the room that leaves; a tool
// call a small bubble at the left
const MSG_GAP: f64 = 4.0;
const MSG_TIME_GAP: f64 = 3.0;
const CALL_PAD_X: f64 = 6.0;
const CALL_PAD_Y: f64 = 2.0;
const CALL_GAP: f64 = 3.0;
const CALL_SIDE_GAP: f64 = 6.0;
/// The stream's view, whatever it holds: a shorter stream stands at its
/// top, the room under it empty; a taller one shows its newest and scrolls
/// back (In::scroll). A chat with nothing running has the DAEMONS panel's
/// room as well (daemons::folded_h).
const TALK_VIEW: f64 = 300.0;
/// What the message box's tray leaves of it at least.
const TALK_VIEW_MIN: f64 = 80.0;

/// The colours a chat's stream is drawn in: Character view's are the
/// phone's (MSG_*), the panel's the look's own names, a subtle fill and its
/// edge for Claude's, the accent's for yours.
struct Bubbles {
    fill: u32,
    edge: u32,
    ink: u32,
    dim: u32,
    sent_fill: u32,
    sent_edge: u32,
    sent_ink: u32,
    /// a reply under the pointer: the sent look, its fill stronger
    lit_fill: u32,
    /// Character view's (the phone's), not the panel's
    hud: bool,
    /// a compaction's rule each side of its words
    rule: u32,
    /// the talk's scroll bar: its track, its thumb, and the corner radius of
    /// both
    track: u32,
    thumb: u32,
    bar_r: f64,
    /// the button back to the newest: its fill, its edge, its chevron, and
    /// whether its corners are cut as the head's icon box (else rounded)
    jump_fill: u32,
    jump_edge: u32,
    jump_ink: u32,
    jump_cut: bool,
}

impl Bubbles {
    fn of(look: &Look, hud: bool) -> Bubbles {
        if hud {
            Bubbles {
                fill: MSG_FILL,
                edge: MSG_EDGE,
                ink: MSG_INK,
                dim: alpha(MSG_INK, 0.6),
                sent_fill: MSG_SENT_FILL,
                sent_edge: MSG_SENT_EDGE,
                sent_ink: MSG_SENT_INK,
                lit_fill: MSG_LIT_FILL,
                hud: true,
                rule: alpha(QUEST_DIM, 0.6),
                track: alpha(QUEST_DIM, 0.6),
                thumb: QUEST_RED,
                bar_r: 0.0,
                jump_fill: look.argb("frame"),
                jump_edge: QUEST_RED,
                jump_ink: look.argb("text"),
                jump_cut: true,
            }
        } else {
            let c = |n: &str| look.argb(n);
            Bubbles {
                fill: c("ghost"),
                edge: c("edge"),
                ink: c("text"),
                dim: c("dim"),
                sent_fill: c("select"),
                sent_edge: alpha(c("accent"), 0.7),
                sent_ink: c("text"),
                lit_fill: alpha(c("accent"), 0.3),
                hud: false,
                rule: alpha(c("faint"), 0.4),
                track: alpha(c("faint"), 0.3),
                thumb: c("faint"),
                bar_r: TALK_BAR_W / 2.0,
                jump_fill: c("frame"),
                jump_edge: c("trim"),
                jump_ink: c("text"),
                jump_cut: false,
            }
        }
    }
}

/// A tool call's small bubble at the left, its top at `y`: `runs` on one
/// line, the bubble as wide as they are, at most `max` (what runs past it
/// is cut with an ellipsis, but for `tail`, a clock after them, which stays
/// whole); its edge `edge` for the call at work, else the stream's. Its
/// width and height.
fn call_bubble(
    d: &mut Draw,
    m: &dyn Measure,
    bub: &Bubbles,
    y: f64,
    max: f64,
    (runs, tail): (&[Run], Option<&Run>),
    edge: Option<u32>,
) -> (f64, f64) {
    let want: f64 = runs.iter().map(|r| width(m, &r.text, r.font)).sum();
    let tail_w = tail.map_or(0.0, |r| width(m, &r.text, r.font));
    let tw = (want + tail_w).min(max - 2.0 * CALL_PAD_X).max(0.0);
    let th = runs
        .iter()
        .map(|r| m.size(&r.text, r.font, None, 0).1)
        .fold(0.0, f64::max);
    let (w, h) = (tw + 2.0 * CALL_PAD_X, th + 2.0 * CALL_PAD_Y);
    let (l, t, r, b) = (0.5, y + 0.5, w - 0.5, y + h - 0.5);
    let n = MSG_NICK;
    let shape = Shape::poly(&[
        (l, t + n),
        (l + n, t),
        (r - n, t),
        (r, t + n),
        (r, b - n),
        (r - n, b),
        (l + n, b),
        (l, b - n),
    ]);
    d.add_opt(scene::path(
        &shape,
        bub.fill,
        edge.unwrap_or(bub.edge),
        1.0,
        false,
        false,
    ));
    let f11 = Font::new(11.0);
    line(d, m, runs, f11, CALL_PAD_X, y + CALL_PAD_Y, tw - tail_w);
    if let Some(r) = tail {
        let rh = m.size(&r.text, r.font, None, 0).1;
        d.add(scene::text(
            CALL_PAD_X + tw - tail_w,
            y + CALL_PAD_Y + sink(th, rh),
            tail_w,
            rh,
            &r.text,
            r.color,
            r.font,
            false,
            0,
            0,
        ));
    }
    (w, h)
}

/// What a call's bubble says after its tool: its label, else (a model
/// with none) what it works on.
fn call_words(u: &Value) -> String {
    let l = s(u, "Label");
    if l.is_empty() { s(u, "What") } else { l }
}

/// The key of the run of calls whose first call is turn `at`: its id, else
/// its time and place. It names the run's chip to a click ("fold:<key>") and
/// in `In::open_runs`.
fn run_key(first: &Value, at: usize) -> String {
    let id = s(first, "Id");
    if id.is_empty() {
        format!("{}{at}", s(first, "At"))
    } else {
        id
    }
}

/// A run's chip: "N calls" with a mark for fold or open, and, folded, the
/// tools it holds, in the order first seen, each with how many (when more
/// than one). Character view's mark is drawn (fold_mark): here is its room.
fn fold_runs(bub: &Bubbles, calls: &[&Value], open: bool) -> Vec<Run> {
    let f11 = Font::new(11.0);
    let mark = if open { "\u{25BE} " } else { "\u{25B8} " };
    let mut runs = vec![
        if bub.hud {
            run("    ", bub.dim, f11)
        } else {
            run(mark, bub.dim, Font::new(9.0).symbol())
        },
        run(format!("{} calls", calls.len()), bub.dim, f11),
    ];
    if open {
        return runs;
    }
    let mut tools: Vec<(String, usize)> = Vec::new();
    for u in calls {
        let t = s(u, "Tool");
        match tools.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1 += 1,
            None => tools.push((t, 1)),
        }
    }
    for (t, n) in tools {
        runs.push(run(" \u{B7} ", bub.dim, f11));
        runs.push(run(t, bub.ink, f11.bold()));
        if n > 1 {
            runs.push(run(format!(" \u{D7}{n}"), bub.dim, f11));
        }
    }
    runs
}

/// A message's box: its left and top, its width and height.
#[derive(Clone, Copy)]
struct MsgBox {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// A message's outline, `sent` or received, round `b`, in `fill` and `edge`.
fn bubble_frame(d: &mut Draw, b: MsgBox, sent: bool, fill: u32, edge: u32) {
    d.add_opt(scene::path(
        &msg_bubble(b.x, b.y, b.w, b.h, sent),
        fill,
        edge,
        1.0,
        false,
        false,
    ));
}

/// A message's words in its box `b`, `lead` in from its padding, `tw` by
/// `th`, held to `max_lines` (0 for all).
fn bubble_words(
    d: &mut Draw,
    b: MsgBox,
    lead: f64,
    (tw, th): (f64, f64),
    text: &str,
    ink: u32,
    max_lines: i32,
) {
    d.add(scene::text(
        b.x + MSG_PAD_X + lead,
        b.y + MSG_PAD_Y,
        tw,
        th,
        text,
        ink,
        Font::new(12.0),
        true,
        max_lines,
        0,
    ));
}

/// A message's side note (its time, or a reply's state) in the room its box
/// `b` leaves, on its foot's line: at the left of a `sent` one's, right of a
/// received one's. `wt` is the note's own width.
fn bubble_note(
    d: &mut Draw,
    m: &dyn Measure,
    b: MsgBox,
    wt: f64,
    note: &str,
    color: u32,
    sent: bool,
) {
    let f10 = Font::new(10.0);
    let hh = m.size(note, f10, None, 0).1;
    let room = (INNER - b.w - MSG_TIME_GAP).max(wt);
    let x = if sent { 0.0 } else { b.w + MSG_TIME_GAP };
    d.add(scene::text(
        x,
        b.y + b.h - hh,
        room,
        hh,
        note,
        color,
        f10,
        false,
        0,
        if sent { 2 } else { 0 },
    ));
}

// the replies at the card's foot: the gap over the first, the
// one between two, the check before a queued one's words, and the key disc
// left of a lit one (Character view's)
const REPLY_GAP: f64 = 6.0;
const REPLY_STACK: f64 = 5.0;
const CHECK_W: f64 = 9.0;
const CHECK_GAP: f64 = 4.0;
const REPLY_KEY_D: f64 = 14.0;
const REPLY_KEY_GAP: f64 = 4.0;

/// A row's replies (`In::replies`) under what its card says, from `y`, as the
/// phone's unsent ones: the sent bubble's outline, right-aligned, each as
/// wide as its words, one over the next. At rest each is dressed as Claude's
/// (received) with its words dimmed; the one under the pointer (`In::reply_lit`)
/// is lit, as sent but with a stronger fill, and in Character view has a key
/// disc left of it with its place's number. Colour is by selection alone:
/// "continue" and "don't continue" look alike. A queued one is the choice
/// made - a check before its words, "queued" and its send time beside it
/// (`Reply::at`) - and never lights or
/// takes a click. A sent one (`In::reply_sent`) is a sent bubble saying
/// "sending…"; the others stay in their places, faint, and take no click, so
/// the card does not shrink from under the pointer that clicked. Its hit is
/// "reply:<id>". The height it takes, the gap over it included.
fn replies(d: &mut Draw, m: &dyn Measure, inp: &In, bub: &Bubbles, y: f64) -> f64 {
    let (f12, f10) = (Font::new(12.0), Font::new(10.0));
    let faint = inp.look.argb("faint");
    let mut at = y + REPLY_GAP;
    let mut first = true;
    for (i, r) in inp.replies.iter().enumerate() {
        let sent = !r.queued && inp.reply_sent == Some(r.id);
        let off = !r.queued && !sent && inp.reply_sent.is_some();
        let lit = !r.queued && !sent && !off && inp.reply_lit == Some(r.id);
        if !first {
            at += REPLY_STACK;
        }
        first = false;
        // a queued one says when it goes, as the row's auto has it
        let note = if r.queued && !r.at.is_empty() {
            format!("queued \u{b7} {}", r.at)
        } else if r.queued {
            "queued".to_string()
        } else {
            String::new()
        };
        let note = note.as_str();
        // a sent one's "sending…" is the hourglass
        let wt = if sent {
            META_MARK
        } else if note.is_empty() {
            0.0
        } else {
            width(m, note, f10).ceil()
        };
        let lead = if r.queued { CHECK_W + CHECK_GAP } else { 0.0 };
        let room = (INNER * MSG_W).min(INNER - wt - MSG_TIME_GAP);
        let bw = (width(m, &r.text, f12).ceil() + 2.0 * MSG_PAD_X + lead).min(room);
        let tw = bw - 2.0 * MSG_PAD_X - lead;
        let th = m.size(&r.text, f12, Some(tw), 2).1;
        let bh = th + 2.0 * MSG_PAD_Y;
        let bx = INNER - bw;
        let (fill, edge, ink) = if lit {
            (bub.lit_fill, bub.sent_edge, bub.sent_ink)
        } else if sent {
            (bub.sent_fill, bub.sent_edge, bub.sent_ink)
        } else {
            (bub.fill, bub.edge, if off { faint } else { bub.dim })
        };
        let mb = MsgBox {
            x: bx,
            y: at,
            w: bw,
            h: bh,
        };
        bubble_frame(d, mb, true, fill, edge);
        if r.queued {
            let (cx, cy) = (bx + MSG_PAD_X, at + bh / 2.0);
            d.add_opt(scene::path(
                &Shape::from_figures(&[(
                    vec![(cx, cy), (cx + 3.0, cy + 3.0), (cx + CHECK_W, cy - 3.5)],
                    false,
                )]),
                0,
                ink,
                1.5,
                false,
                true,
            ));
        }
        bubble_words(d, mb, lead, (tw, th), &r.text, ink, 2);
        if !note.is_empty() {
            bubble_note(d, m, mb, wt, note, faint, true);
        }
        if sent {
            let line = m.size("Ag", f10, None, 0).1;
            let x = bx - MSG_TIME_GAP - META_MARK;
            let y = at + bh - (line + META_MARK) / 2.0;
            view_mark(d, bub.hud, "hold", x, y, META_MARK, faint);
            say_hit(d, inp, "sending\u{2026}", x, y, META_MARK, META_MARK);
        }
        if lit && bub.hud {
            let (kx, ky) = (
                bx - REPLY_KEY_GAP - REPLY_KEY_D,
                at + (bh - REPLY_KEY_D) / 2.0,
            );
            d.add(scene::rect(
                kx,
                ky,
                REPLY_KEY_D,
                REPLY_KEY_D,
                REPLY_KEY_D / 2.0,
                inp.look.hud("hudKey"),
                inp.look.hud("hudKeyEdge"),
                1.0,
            ));
            key_text(
                d,
                kx,
                ky + REPLY_KEY_D / 2.0,
                REPLY_KEY_D,
                &(i + 1).to_string(),
                inp.look.hud("hudOnPlate"),
                Font::new(9.0).bold(),
                1,
            );
        }
        if !r.queued && !sent && !off {
            d.add(scene::hit(
                &format!("reply:{}", r.id),
                bx,
                at,
                bw,
                bh,
                0.0,
                scene::HAND,
                0,
            ));
        }
        at += bh + MSG_TAIL_H;
    }
    if first { 0.0 } else { at - y }
}

/// The replies of a card with no talk, the ask's, a reload's or a task's:
/// Panel view's alone (`In::replies`).
fn panel_replies(d: &mut Draw, m: &dyn Measure, inp: &In, y: f64) -> f64 {
    if inp.head.is_some() {
        return 0.0;
    }
    replies(d, m, inp, &Bubbles::of(inp.look, false), y)
}

/// `prims` with the folds', replies', message box's, back-to-newest button's
/// choices' and branch and context lines' hits moved to the end, over the card's own
/// hit, which the click on the chat's chip would otherwise reach first.
pub fn folds_last(prims: &mut Vec<Prim>) {
    let (folds, mut rest): (Vec<_>, Vec<_>) = std::mem::take(prims).into_iter().partition(|p| {
        p.kind == 3
            && (["fold:", "reply:", "compose:", "meta:", "choice:"]
                .iter()
                .any(|k| p.id.starts_with(k))
                || p.id == "talk:newest")
    });
    rest.extend(folds);
    *prims = rest;
}

/// A compaction's note in the talk: its words and time (`Text \u{b7} At`)
/// centred in the faint small type, a rule each side of them 6 units clear
/// that is cut where the words take the width. The height it takes.
fn note_line(
    d: &mut Draw,
    m: &dyn Measure,
    inp: &In,
    bub: &Bubbles,
    y: f64,
    text: &str,
    at: &str,
) -> f64 {
    const CLEAR: f64 = 6.0;
    let f10 = Font::new(10.0);
    let faint = inp.look.argb("faint");
    let words = if at.is_empty() {
        text.to_string()
    } else {
        format!("{text} \u{b7} {at}")
    };
    let w = width(m, &words, f10).ceil().min(INNER);
    let h = m.size(&words, f10, Some(INNER), 0).1;
    d.add(scene::text(
        0.0, y, INNER, h, &words, faint, f10, true, 0, 1,
    ));
    let rule = bub.rule;
    let side = (INNER - w) / 2.0 - CLEAR;
    if side > 0.0 && h <= f10.size * 1.6 {
        let ry = y + (h / 2.0).floor();
        d.add(scene::rect(0.0, ry, side, 1.0, 0.0, rule, 0, 0.0));
        d.add(scene::rect(INNER - side, ry, side, 1.0, 0.0, rule, 0, 0.0));
    }
    h
}

/// A chat's card: whose it is (chat_head), what its state says that the
/// state line does not, the chip's last word about it, the panel's todo
/// list's count - then its stream in time order: your prompts and Claude's
/// replies, each whole in a bubble, and the calls it made in
/// small ones between, the state it is in last, under the newest.
fn chat(d: &mut Draw, m: &dyn Measure, inp: &In, md: &Value) -> (f64, Option<Split>, Option<Talk>) {
    let look = inp.look;
    let c = |n: &str| look.argb(n);
    let (f12, f11) = (Font::new(12.0), Font::new(11.0));
    let mut y = 0.0;
    // Character view's card heads a chat's with its state's badge and its
    // title as a quest tracker's, its todo list the tracker's rows, which
    // take the grid's TASKS line
    let sign = sign_of(inp);
    let hud = sign.is_some();
    let todos = if hud { todos_of(md) } else { Vec::new() };
    let tracker = !todos.is_empty();
    let mut split = None;
    if hud || !s(inp.row, "project").is_empty() || !s(inp.row, "title").is_empty() {
        (y, split) = chat_head(d, m, inp, sign, &todos);
        if hud {
            y += 2.0;
        }
        // the quest card's badge and its NOW line say the state already:
        // the words under its head only said them again
        let words = if hud {
            String::new()
        } else {
            model::card_words(inp.row, &s(md, "What"))
        };
        if !words.is_empty() {
            y += 1.0;
            y += line(d, m, &[run(words, c("dim"), f11)], f11, 0.0, y, INNER);
        }
        let key = s(inp.row, "key");
        if let Some(said) = inp
            .said
            .filter(|x| !x.about.is_empty() && eq(&x.about, &key))
        {
            y += 2.0;
            let h = m.size(&said.text, f11, Some(INNER), 0).1;
            d.add(scene::text(
                0.0,
                y,
                INNER,
                h,
                &said.text,
                c(&said.tone),
                f11,
                true,
                0,
                0,
            ));
            y += h;
        }
        y += meta_line(d, m, inp, y);
        y = rule(d, look, y);
    }
    // a question answered or waiting: its words as Claude's messages
    let mut ticked = None;
    let mut stream = Cow::Borrowed(md);
    let answered = |v| ask::with_answered(md, v, &ask::when(v, inp));
    if let Some((with, at)) = inp.answered.and_then(answered) {
        stream = Cow::Owned(with);
        ticked = inp.answered.map(|v| (at, v));
    }
    if let Some(v) = inp.ask {
        stream = Cow::Owned(ask::with_questions(&stream, v, &ask::when(v, inp)));
    }
    let md: &Value = &stream;
    // the panel's tasks stay up under the head
    let tasks = s(md, "Tasks");
    if !tasks.is_empty() && !tracker {
        // a cell a task, the done ones lit, then the task's name; more than
        // TASK_CELLS of them stay figures
        let figures = task_figures(&tasks)
            .filter(|&(done, count, _)| (1..=TASK_CELLS).contains(&count) && done <= count);
        if let Some((done, count, name)) = figures {
            let cells_w = count as f64 * (TASK_CELL_W + TASK_CELL_GAP) - TASK_CELL_GAP;
            let x = cells_w + TASK_NAME_GAP;
            let runs = [run(name, c("text"), f12)];
            let h = line(d, m, &runs, f12, x, y + 2.0, INNER - x);
            let top = y + 2.0 + (h - TASK_CELL_H) / 2.0;
            let size = (TASK_CELL_W, TASK_CELL_H, TASK_CELL_GAP);
            if inp.head.is_some() {
                cells(d, inp, (0.0, top), size, count, done, c("text"));
            } else {
                for i in 0..count {
                    let x = i as f64 * (TASK_CELL_W + TASK_CELL_GAP);
                    let pill = Shape::rrect(x, top, TASK_CELL_W, TASK_CELL_H, TASK_CELL_W / 2.0);
                    let ink = c(if i < done { "text" } else { "track" });
                    d.add_opt(scene::path(&pill, ink, 0, 0.0, false, false));
                }
            }
            let words = format!("TASKS {done} of {count}");
            say_hit(d, inp, &words, 0.0, y + 2.0, cells_w, h);
            y += 2.0 + h;
        } else {
            let h = line(
                d,
                m,
                &[run(tasks, c("text"), f12)],
                f12,
                WORD_W,
                y + 2.0,
                INNER - WORD_W,
            );
            y += grid_word(d, m, look, "TASKS", "faint", y, 2.0, h);
        }
        y = rule(d, look, y);
    }
    let open = inp.open_runs.iter().any(|k| k == daemons::KEY);
    let (panel_h, rows_h) = daemons::draw(d, m, look, hud, md, inp.now_ms, open, y);
    y += panel_h;
    // with nothing running the talk has the panel's room
    let spare = if panel_h > 0.0 {
        0.0
    } else {
        daemons::folded_h(m, look, hud)
    };
    // the stream: yours and Claude's messages and the calls between them,
    // oldest first, then what the chat is doing now at its foot
    let bub = Bubbles::of(look, hud);
    let (talk_from, talk_top) = (d.prims.len(), y);
    let f10 = Font::new(10.0);
    let mut gap = 0.0;
    // the talk's top line, where earlier messages are being asked for, were
    // not read, or are none: it scrolls with the talk
    let status = match inp.older {
        Older::More => None,
        Older::Loading => Some("Loading earlier messages\u{2026}"),
        Older::Failed => Some("Could not read earlier messages - turn the wheel up to try again"),
        Older::Start => Some("Start of chat"),
    };
    if let Some(t) = status {
        let h = m.size(t, f10, Some(INNER), 0).1;
        d.add(scene::text(
            0.0,
            y,
            INNER,
            h,
            t,
            c("faint"),
            f10,
            true,
            0,
            1,
        ));
        y += h;
        gap = MSG_GAP;
    }
    let turns = model::list(md, "Turns");
    let mut i = 0;
    while i < turns.len() {
        let u = turns[i];
        y += gap;
        let who = s(u, "Who");
        if eq(&who, "CALL") {
            // a run of calls in a row: one alone is a small bubble, more are
            // one chip, folded unless its key was clicked open
            let n = turns[i..]
                .iter()
                .take_while(|t| eq(&s(t, "Who"), "CALL"))
                .count();
            let calls = &turns[i..i + n];
            let mut shown = calls;
            if n > 1 {
                let key = run_key(u, i);
                let open = inp.open_runs.contains(&key);
                let runs = fold_runs(&bub, calls, open);
                let (w, h) = call_bubble(d, m, &bub, y, INNER, (&runs, None), None);
                if bub.hud {
                    let at = (CALL_PAD_X + 4.0, y + h / 2.0);
                    let inside = alpha(bub.dim, 0.3);
                    fold_mark(d, at, fold_way(open), 7.5, bub.dim, inside);
                }
                d.add(scene::hit(
                    &format!("fold:{key}"),
                    0.0,
                    y,
                    w,
                    h,
                    0.0,
                    scene::HAND,
                    0,
                ));
                y += h;
                shown = if open { calls } else { &[] };
                if open {
                    y += CALL_GAP;
                }
            }
            for (j, u) in shown.iter().enumerate() {
                if j > 0 {
                    y += CALL_GAP;
                }
                let mut runs = vec![run(s(u, "Tool"), bub.ink, f11.bold())];
                let w = call_words(u);
                if !w.is_empty() {
                    runs.push(run(format!("  {w}"), bub.dim, f11));
                }
                y += call_bubble(d, m, &bub, y, INNER * MSG_W, (&runs, None), None).1;
            }
            gap = CALL_GAP;
            i += n;
            continue;
        }
        i += 1;
        if eq(&who, "NOTE") {
            y += note_line(d, m, inp, &bub, y, &s(u, "Text"), &s(u, "At"));
            gap = MSG_GAP;
            continue;
        }
        let you = eq(&who, "YOU");
        let text = s(u, "Text");
        // the phone's messages: Claude's received at the left, yours sent
        // at the right
        // its time's words: "13:03" fits the room MSG_W leaves, "Tue 13:03"
        // does not, and then the bubble gives up the width it needs
        let when = s(u, "At");
        let wt = if when.is_empty() {
            0.0
        } else {
            width(m, &when, f10).ceil()
        };
        let bw = (INNER * MSG_W).min(INNER - wt - MSG_TIME_GAP);
        let bx = if you { INNER - bw } else { 0.0 };
        if let Some((_, v)) = ticked.filter(|&(at, _)| at + 1 == i) {
            let bh = ask::choices(d, m, &bub, v, (bx, y, bw), false);
            if !when.is_empty() {
                let mb = MsgBox {
                    x: bx,
                    y,
                    w: bw,
                    h: bh,
                };
                bubble_note(d, m, mb, wt, &when, c("faint"), true);
            }
            y += bh + MSG_TAIL_H;
            gap = MSG_GAP;
            continue;
        }
        let tw = bw - 2.0 * MSG_PAD_X;
        // the whole message, however many lines: the talk's fixed height and
        // its scroll take any length (the model keeps its blank lines)
        let th = m.size(&text, f12, Some(tw), 0).1;
        let bh = th + 2.0 * MSG_PAD_Y;
        let (fill, edge, ink) = if you {
            (bub.sent_fill, bub.sent_edge, bub.sent_ink)
        } else {
            (bub.fill, bub.edge, bub.ink)
        };
        let mb = MsgBox {
            x: bx,
            y,
            w: bw,
            h: bh,
        };
        bubble_frame(d, mb, you, fill, edge);
        bubble_words(d, mb, 0.0, (tw, th), &text, ink, 0);
        // its time in the room its width leaves, on its foot's line
        if !when.is_empty() {
            bubble_note(d, m, mb, wt, &when, c("faint"), you);
        }
        y += bh + MSG_TAIL_H;
        gap = MSG_GAP;
    }
    // what it does now, the stream's newest. At work: a bubble as the calls'
    // are, a mark in its state's colour, the call going and how long it has -
    // or "Working" between two, and how long the chat has been at it. A call
    // it asks to make: its bubble, the state's word and clock beside it. Any
    // other state: its word and what it says, or when, in one line
    let (tone, tool, what, at) = (s(md, "Tone"), s(md, "Tool"), s(md, "What"), s(md, "At"));
    let label = s(md, "Label");
    let work = is_in(&tone, &["busy", "running"]);
    if let Some(q) = model::quiet(inp.row).filter(|_| work) {
        // gone quiet: that and how long where the mark and the running clock
        // stand, the call, and when it began - all from the row's one key
        y += gap;
        let warn = c("warn");
        let mut runs = vec![run(model::quiet_words(&q, inp.now_ms), warn, f11.bold())];
        if !q.call.is_empty() {
            runs.push(run(format!("  {}", q.call), c("text"), f11));
        }
        let tail = q.at.filter(|_| !q.call.is_empty()).map(|at| {
            let began = clock::clock_time((inp.wall)(at), (inp.wall)(inp.now_ms));
            run(format!(" \u{B7} started {began}"), c("dim"), f11)
        });
        let edge = Some(alpha(warn, 0.7));
        y += call_bubble(d, m, &bub, y, INNER, (&runs, tail.as_ref()), edge).1;
    } else if work || !tool.is_empty() {
        y += gap;
        // between calls, since the row's state began
        let from = clock::ms_of(get(md, "From")).or_else(|| {
            (work && tool.is_empty())
                .then(|| model::row_clock(inp.row).from)
                .flatten()
        });
        let clock_text = from.map(|from| {
            let spec = ClockSpec {
                from: Some(from),
                to: None,
                hold: false,
                live: true,
            };
            model::format_row_clock(&spec, inp.now_ms)
                .trim()
                .to_string()
        });
        let clock_text = clock_text.filter(|t| !t.is_empty());
        let mut side = Vec::new();
        let mut tail = None;
        if work {
            tail = clock_text.map(|t| run(format!(" \u{B7} {t}"), c("dim"), f11));
        } else {
            if !label.is_empty() {
                side.push(run(format!("{label}  "), c(&tone), f10.bold()));
            }
            side.extend(clock_text.map(|t| run(t, c("dim"), f11)));
        }
        let side_w: f64 = side.iter().map(|r| width(m, &r.text, r.font)).sum();
        let room = if side.is_empty() {
            INNER
        } else {
            INNER - side_w - CALL_SIDE_GAP
        };
        let mut runs = Vec::new();
        if work {
            runs.push(run("\u{25B6} ", c(&tone), Font::new(9.0).symbol()));
        }
        // the row's own words between calls, but for the one that only says
        // it is at work
        let idle_call = tool.is_empty();
        let what = if idle_call && eq(&what, "working") {
            String::new()
        } else {
            what
        };
        runs.push(run(
            if idle_call { "Working".into() } else { tool },
            c(if eq(&tone, "waiting") {
                "waiting"
            } else {
                "text"
            }),
            f11.bold(),
        ));
        // a call at work by its label, as the stream's calls are; a wait
        // to allow one, and a model with no Call (the PowerShell host's),
        // by its words
        let call = s(md, "Call");
        let said = if call.is_empty() { &what } else { &call };
        if !said.is_empty() {
            runs.push(run(format!("  {said}"), c("text"), f11));
        }
        let (bw, bh) = call_bubble(
            d,
            m,
            &bub,
            y,
            room,
            (&runs, tail.as_ref()),
            Some(alpha(c(&tone), 0.7)),
        );
        if !side.is_empty() {
            let sh = side
                .iter()
                .map(|r| m.size(&r.text, r.font, None, 0).1)
                .fold(0.0, f64::max);
            line(
                d,
                m,
                &side,
                f11,
                bw + CALL_SIDE_GAP,
                y + (bh - sh) / 2.0,
                INNER - bw - CALL_SIDE_GAP,
            );
        }
        y += bh;
    } else if eq(&label, "CUT OFF") {
        // the cut mark for the words, the reason whole after it, wrapped
        let words = if what.is_empty() { at } else { what };
        let lead = META_MARK + SAID_GAP + 2.0;
        y += gap;
        let h = m.size("", f11, None, 0).1;
        let top = y + ((h - META_MARK) / 2.0).max(0.0);
        view_mark(d, inp.head.is_some(), "cut", 0.0, top, META_MARK, c(&tone));
        say_hit(d, inp, &label, 0.0, y, META_MARK, h);
        let runs = [run(words, c("faint"), f11)];
        y += flow(d, m, &runs, f11, lead, y, INNER - lead);
    } else {
        let words = if what.is_empty() { at } else { what };
        let mut runs = Vec::new();
        if !label.is_empty() {
            runs.push(run(format!("{label}  "), c(&tone), f10.bold()));
        }
        runs.push(run(words, c("faint"), f11));
        if runs.iter().any(|r| !r.text.is_empty()) {
            y += gap;
            y += line(d, m, &runs, f11, 0.0, y, INNER);
        }
    }
    // the tray unfolds in the talk's room, so the "+" that opened it stays
    // under the pointer, and so do the daemons' rows
    let tray = inp
        .compose
        .map_or(0.0, |c| compose::tray_h(m, inp.look, bub.hud, c));
    let room = (TALK_VIEW + spare - tray - rows_h).max(TALK_VIEW_MIN);
    // a waiting question's choices: under the talk where both fit its room,
    // else the talk's last, and scrolled with it: under a full talk they
    // made the card taller than the screen
    let choosing = inp.ask.filter(|v| ask::has_bubble(v));
    let ask_h = choosing.map_or(0.0, |v| {
        ask::block(&mut Draw::new(1.0), m, inp, &bub, v, 0.0).0
    });
    let mut tall = None;
    if let Some(v) = choosing.filter(|_| y - talk_top + ask_h > room) {
        if y > talk_top {
            y += MSG_GAP;
        }
        let (h, hint) = ask::block(d, m, inp, &bub, v, y);
        tall = Some((y, hint));
        y += h;
    }
    // a stream taller than TALK_VIEW: the card stays that tall, however
    // many messages and calls, opens at the foot, and scrolls back, as the
    // phone's messages do; a bar right of it says where it is
    let full = y - talk_top;
    let view = full.min(room);
    let mut talk = None;
    if full - view > 0.5 {
        let max = full - view;
        let back = inp.scroll.clamp(0.0, max);
        let off = max - back;
        let mut cut_to = None;
        for p in &mut d.prims[talk_from..] {
            p.y -= off as f32;
        }
        // a tall choice opens at its top; scrolled further into it, its hint
        // stays at the view's top and the talk is cut under it
        let (mut opens, mut pinned) = (0.0, 0.0);
        if let Some((at, hint)) = tall.clone() {
            opens = (max - (at - talk_top)).clamp(0.0, max);
            let lift = talk_top - (at - off);
            if !hint.is_empty() && lift > 1e-6 {
                let mut held: Vec<Prim> = d.prims.drain(hint).collect();
                for p in &mut held {
                    p.y += lift as f32;
                }
                pinned = ask::HINT_H;
                let to = d.prims.len();
                d.prims.extend(held);
                cut_to = Some(to);
            }
        }
        let to = cut_to.unwrap_or(d.prims.len());
        let x = INNER + TALK_BAR_X;
        let th = (view * view / full).max(TALK_BAR_MIN);
        let ty = talk_top + (view - th) * off / max;
        // the game's: a dim red line the list's height, the thumb a
        // brighter red bar on it, square at both ends (the save list's); the
        // panel's a round-ended track and thumb as wide as each other
        let (tx, tw) = if bub.hud {
            (0.5, 1.0)
        } else {
            (0.0, TALK_BAR_W)
        };
        d.add(scene::rect(
            x + tx,
            talk_top,
            tw,
            view,
            bub.bar_r,
            bub.track,
            0,
            0.0,
        ));
        d.add(scene::rect(
            x, ty, TALK_BAR_W, th, bub.bar_r, bub.thumb, 0, 0.0,
        ));
        // scrolled back, a button floats over the view's foot to go back to
        // the newest: after the talk's prims (`to`), so it neither scrolls
        // nor is cut with them. Not over a waiting question's choices, as on
        // the desk device: it would take their presses
        let choices_seen = tall
            .as_ref()
            .is_some_and(|(at, _)| at - off < talk_top + view);
        if back > 0.5 && !choices_seen {
            let (bx, by) = (
                INNER - JUMP_D - JUMP_GAP_X,
                talk_top + view - JUMP_GAP_Y - JUMP_D,
            );
            // Character view's cut at two corners as the head's icon box,
            // the panel's a rounded square
            let r = if bub.jump_cut { 0.0 } else { JUMP_R };
            if bub.jump_cut {
                let edge = art::chamfer(
                    bx + 0.5,
                    by + 0.5,
                    JUMP_D - 1.0,
                    JUMP_D - 1.0,
                    ICON_CUT,
                    0.0,
                    ICON_CUT,
                    0.0,
                );
                d.add_opt(scene::path(
                    &edge,
                    bub.jump_fill,
                    bub.jump_edge,
                    1.0,
                    false,
                    false,
                ));
            } else {
                d.add(scene::rect(
                    bx,
                    by,
                    JUMP_D,
                    JUMP_D,
                    r,
                    bub.jump_fill,
                    bub.jump_edge,
                    1.0,
                ));
            }
            let (cx, cy) = (bx + JUMP_D / 2.0, by + JUMP_D / 2.0);
            let chevron = Shape::parse(&format!(
                "M {} {} L {} {} L {} {}",
                cx - 5.0,
                cy - 2.5,
                cx,
                cy + 2.5,
                cx + 5.0,
                cy - 2.5
            ));
            d.add_opt(scene::path(&chevron, 0, bub.jump_ink, 2.0, true, true));
            d.add(scene::hit(
                "talk:newest",
                bx,
                by,
                JUMP_D,
                JUMP_D,
                r,
                scene::HAND,
                alpha(bub.jump_ink, 0.15),
            ));
        }
        y = talk_top + view;
        talk = Some(Talk {
            from: talk_from,
            to,
            top: talk_top + pinned,
            view: view - pinned,
            max,
            opens,
        });
    } else if full > 0.5 && full < room {
        // a shorter one keeps the view's height: the card is the same
        // height for any chat, its stream at the top, the room under it
        // empty
        // the talk gives up its empty room to the choices under it
        let under = if tall.is_some() { 0.0 } else { ask_h };
        y = talk_top + (room - under).max(full);
    }
    if let Some(v) = choosing.filter(|_| tall.is_none()) {
        y += ask::block(d, m, inp, &bub, v, y).0;
    }
    // a cut-off chat's answers, pinned under the view and its state line
    // (outside the talk's prims, so they never scroll)
    y += replies(d, m, inp, &bub, y);
    if let Some(c) = inp.compose {
        y += compose::draw(d, m, inp.look, bub.hud, c, y);
    }
    (y, split, talk)
}

/// One of the keys under Character view's card, as the game's phone puts
/// CALL and CLOSE under its messages (the "Message received & opened"
/// clip): a cyan disc with the key's letter, its name in red capitals
/// beside it. `lit` its strength: 1 at rest, less while a refused one
/// blinks and after (App::key_lit). `hold` for a key that is held, not
/// pressed: the game's dim ring round its disc with a notch at the top, and
/// how far the hold has come, 0 to 1 (App::hold_part), the ring lit that
/// far from its top, clockwise.
pub struct Key<'a> {
    pub id: &'a str,
    pub letter: &'a str,
    pub name: &'a str,
    pub lit: f64,
    pub hold: Option<f64>,
}

/// The keys' row under the card, the gap over it included.
pub const KEYS_H: f64 = 34.0;
const KEY_TOP: f64 = 11.0;
// the game's proportions (`CDPR/UI Elements/File Save.png`): the disc 1.7
// times its name's capitals, its letter 0.45 of the disc, the name 0.43 off
const KEY_DISC: f64 = 18.0;
// the disc to its name, and a name to the next disc
const KEY_GAP: f64 = 8.0;
const KEY_PITCH: f64 = 18.0;
const KEY_CYAN: u32 = 0xFF5E_F2F8;
const KEY_INK: u32 = 0xFF0A_1418;
// the hold's ring, as `CDPR/UI Elements/Peripheral dialog.png` has it round
// Crouch's key: its gap off the disc, its width, its strength where the
// hold has not come (the game's 0.65 is too near the lit part's to tell
// how far a hold is at this size)
const KEY_RING_GAP: f64 = 1.5;
const KEY_RING_W: f64 = 1.5;
const KEY_RING_DIM: f64 = 0.35;
// the notch at the ring's top, pointing down into the disc: its width, how
// far it stands over the disc's top and into it, the dark line round it
const KEY_NOTCH_W: f64 = 7.0;
const KEY_NOTCH_UP: f64 = 4.0;
const KEY_NOTCH_IN: f64 = 2.0;
const KEY_NOTCH_LINE: f64 = 1.2;

/// The hold's ring and notch round the disc `r` in radius about (cx, cy),
/// the ring lit for `part` of its way; `s` as in `keys`, `lit` the key's.
fn hold_ring(d: &mut Draw, (cx, cy): (f64, f64), r: f64, part: f64, s: f64, lit: f64) {
    let out = r + (KEY_RING_GAP + KEY_RING_W) * s;
    let dim = alpha(KEY_CYAN, KEY_RING_DIM * lit);
    let side = 2.0 * out;
    let w = KEY_RING_W * s;
    d.add(scene::rect(cx - out, cy - out, side, side, out, 0, dim, w));
    if part > 0.0 {
        let mid = out - w / 2.0;
        let steps = (48.0 * part).ceil().max(1.0) as usize;
        let arc: Vec<_> = (0..=steps)
            .map(|j| {
                let a = std::f64::consts::TAU * part * j as f64 / steps as f64;
                (cx + mid * a.sin(), cy - mid * a.cos())
            })
            .collect();
        d.add_opt(scene::path(
            &Shape::from_figures(&[(arc, false)]),
            0,
            alpha(KEY_CYAN, lit),
            w,
            false,
            true,
        ));
    }
    let (half, top) = (KEY_NOTCH_W / 2.0 * s, cy - r - KEY_NOTCH_UP * s);
    let notch = Shape::poly(&[
        (cx - half, top),
        (cx + half, top),
        (cx, cy - r + KEY_NOTCH_IN * s),
    ]);
    let line = 2.0 * KEY_NOTCH_LINE * s;
    d.add_opt(scene::path(
        &notch,
        0,
        alpha(KEY_INK, lit),
        line,
        false,
        false,
    ));
    d.add_opt(scene::path(
        &notch,
        alpha(KEY_CYAN, lit),
        0,
        0.0,
        false,
        false,
    ));
}

/// The keys in a row under a card `top` units tall, from its text's left:
/// their prims, each with its hit, and the row's right end. Drawn `s`
/// times their size, past the card's PAD_X: the card's window zooms the
/// card (App::want_scale), and the keys are undone to their own size.
pub fn keys(
    keys: &[Key],
    top: f64,
    m: &dyn Measure,
    face: &'static str,
    opacity: f64,
    s: f64,
) -> (Vec<Prim>, f64) {
    let mut d = Draw::new(opacity);
    let nf = Font::new(15.0 * s).weight(600).face(face).tracking(0.5 * s);
    let lf = Font::new(12.0 * s).weight(700).face(face);
    let disc = KEY_DISC * s;
    let y = top + KEY_TOP * s;
    let mid = y + disc / 2.0;
    let mut x = PAD_X;
    for (i, k) in keys.iter().enumerate() {
        if i > 0 {
            x += KEY_PITCH * s;
        }
        let nw = m.size(k.name, nf, None, 0).0;
        d.add(scene::rect(
            x,
            y,
            disc,
            disc,
            disc / 2.0,
            alpha(KEY_CYAN, k.lit),
            0,
            0.0,
        ));
        let ink = alpha(KEY_INK, k.lit);
        key_text(&mut d, x, mid, disc, k.letter, ink, lf, 1);
        if let Some(part) = k.hold {
            hold_ring(&mut d, (x + disc / 2.0, mid), disc / 2.0, part, s, k.lit);
        }
        let tx = x + disc + KEY_GAP * s;
        let red = alpha(QUEST_RED, k.lit);
        key_text(&mut d, tx, mid, nw + 2.0 * s, k.name, red, nf, 0);
        let w = tx + nw - x;
        d.add(scene::hit(
            k.id,
            x - 2.0 * s,
            y - 3.0 * s,
            w + 4.0 * s,
            disc + 6.0 * s,
            0.0,
            scene::HAND,
            0,
        ));
        x += w;
    }
    (d.prims, x + PAD_X)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::look;
    use crate::scene::Fixed;
    use chrono::{DateTime, NaiveDateTime, Utc};
    use serde_json::json;

    const NOW: i64 = 1_760_000_000_000;

    fn utc(ms: i64) -> NaiveDateTime {
        DateTime::<Utc>::from_timestamp_millis(ms)
            .unwrap()
            .naive_utc()
    }

    fn input<'a>(row: &'a Value, model: Option<&'a Value>, wall: Wall<'a>) -> In<'a> {
        In {
            row,
            model,
            open: true,
            said: None,
            look: look("dark"),
            opacity: 1.0,
            now_ms: NOW,
            wall,
            head: None,
            motion: None,
            scale: 1.0,
            fx: None,
            gauge: Gauge::CARD,
            bare: false,
            scroll: 0.0,
            open_runs: &[],
            replies: &[],
            reply_lit: None,
            reply_sent: None,
            older: Older::More,
            compose: None,
            ask: None,
            answered: None,
        }
    }

    fn head(label: &str, glyph: Glyph, bar: Option<f64>) -> Head {
        Head {
            tone: look("dark").hud("hudPrimary"),
            glyph,
            label: label.into(),
            bar,
        }
    }

    fn texts(c: &Card) -> Vec<String> {
        c.prims
            .iter()
            .filter(|p| p.kind == 1)
            .map(|p| p.text.to_string())
            .collect()
    }

    /// A cut-off chat with its talk, whose card carries the replies.
    fn cut_row() -> Value {
        json!({ "key": "s:1", "kind": "session", "provider": "claude", "status": "cutoff",
            "project": "chatoverlay", "title": "Fix the build", "since": NOW - 3_600_000,
            "resetsAt": NOW + 25 * 60_000 })
    }

    fn cut_model() -> Value {
        json!({ "Project": "chatoverlay", "Title": "Fix the build on the release branch, then ship it to everyone who asked",
            "Label": "CUT OFF", "Tone": "cutoff", "Tool": "", "What": "the limit was reached, back at 09:18", "From": null, "At": "",
            "Steps": [{ "Tool": "Edit", "What": "src/card.rs" }],
            "Tasks": "2 of 5 \u{00B7} Write the card",
            "Turns": [{ "Who": "CLAUDE", "At": "13:03", "Text": "The card is in card.rs: the usage line, the marker's words and a chat's state." },
                { "Who": "CALL", "At": "13:03", "Tool": "Edit", "What": "src/card.rs" }] })
    }

    fn reply(id: &'static str, text: &str, queued: bool) -> model::Reply {
        model::Reply {
            id,
            text: text.into(),
            queued,
            at: if queued {
                "09:19".into()
            } else {
                String::new()
            },
            tip: String::new(),
        }
    }

    /// The two answers of a row waiting to go: the prompt queued, then the way out.
    fn queued_pair() -> Vec<model::Reply> {
        vec![
            reply("continue", chatq_core::jobstore::CONTINUE_TEXT, true),
            reply("dont", "Don't continue", false),
        ]
    }

    /// A sent reply's hourglass, in the view's own mark, in place of the
    /// word; in Panel view the word is its tooltip.
    fn says_sending(c: &Card, hud: bool) -> bool {
        let draw = if hud { scene::canon } else { scene::mark };
        // the path's commands alone: its figures are cut to where it stands
        let letters =
            |p: &Prim| -> String { p.cmds.chars().filter(char::is_ascii_alphabetic).collect() };
        let want = letters(&draw("hold", 0.0, 0.0, META_MARK, 0xFF00_0000).unwrap());
        let tip = c
            .prims
            .iter()
            .any(|p| p.id == format!("{META_SAY}sending\u{2026}").as_str());
        !texts(c).iter().any(|t| t == "sending\u{2026}")
            && c.prims.iter().any(|p| p.kind == 2 && letters(p) == want)
            && tip != hud
    }

    /// The cut-off chat's card in either view with `rs` at its foot.
    fn reply_card(
        rs: &[model::Reply],
        lit: Option<&str>,
        sent: Option<&str>,
        open: bool,
        hud: bool,
    ) -> Option<Card> {
        let (row, md) = (cut_row(), cut_model());
        let wall = |ms| utc(ms);
        let mut inp = input(&row, Some(&md), &wall);
        inp.replies = rs;
        inp.reply_lit = lit;
        inp.reply_sent = sent;
        inp.open = open;
        if hud {
            inp.look = crate::look::hud_card();
            inp.head = Some(head("CUT OFF", Glyph::Quest(Sign::Cut), None));
        }
        build(&inp, &Fixed)
    }

    fn reply_hits(c: &Card) -> Vec<String> {
        c.prims
            .iter()
            .filter(|p| p.kind == 3 && p.id.starts_with("reply:"))
            .map(|p| p.id.to_string())
            .collect()
    }

    fn word<'a>(c: &'a Card, text: &str) -> &'a Prim {
        c.prims
            .iter()
            .find(|p| p.kind == 1 && p.text == text)
            .unwrap_or_else(|| panic!("no word {text:?}"))
    }

    /// The bubble drawn behind the reply whose words are `text`: the filled
    /// path that starts at the words' top less the bubble's padding.
    fn bubble_of<'a>(c: &'a Card, text: &str) -> &'a Prim {
        let w = word(c, text);
        c.prims
            .iter()
            .find(|p| {
                p.kind == 2
                    && p.fill.alpha() > 0
                    && (f64::from(p.y) - (f64::from(w.y) - MSG_PAD_Y)).abs() < 2.0
                    && p.x <= w.x
            })
            .unwrap_or_else(|| panic!("no bubble behind {text:?}"))
    }

    fn picture_of(c: &Card, text: &str) -> (slint::Color, slint::Color, slint::Color) {
        let b = bubble_of(c, text);
        (b.fill, b.stroke, word(c, text).fill)
    }

    /// Replies stand under the talk in Panel and Character view, and only
    /// in an open card: the card grows by them and by nothing else.
    #[test]
    fn both_views_draw_the_replies_at_the_foot_and_only_when_open() {
        for hud in [false, true] {
            let none = reply_card(&[], None, None, true, hud).unwrap();
            let two = reply_card(&queued_pair(), None, None, true, hud).unwrap();
            assert!(two.height > none.height + 2.0 * MSG_PAD_Y, "hud {hud}");
            assert!(reply_hits(&none).is_empty());
            let said = texts(&two);
            for t in ["Don't continue", "queued \u{b7} 09:19"] {
                assert!(said.iter().any(|x| x == t), "{t:?} hud {hud}");
            }
            // the prompt may wrap beside its note, so its lines are read whole
            assert!(
                said.join(" ").contains(chatq_core::jobstore::CONTINUE_TEXT),
                "hud {hud}"
            );
            // under every other word of the card
            let foot = word(&two, "Don't continue").y;
            let talk_words = two
                .prims
                .iter()
                .filter(|p| {
                    p.kind == 1
                        && !["Don't continue", "queued \u{b7} 09:19", "\u{2713}"]
                            .contains(&p.text.as_str())
                })
                .filter(|p| p.text != chatq_core::jobstore::CONTINUE_TEXT)
                .map(|p| p.y)
                .fold(0.0, f32::max);
            assert!(foot > talk_words, "hud {hud}");
            // a shut card has the talk's place for nothing
            if let Some(shut) = reply_card(&queued_pair(), None, None, false, hud) {
                assert!(
                    !texts(&shut).iter().any(|x| x == "Don't continue"),
                    "hud {hud}"
                );
                assert!(reply_hits(&shut).is_empty());
            }
        }
    }

    /// The ask's, a reload's and a held task queue's answers are at the
    /// right of their cards' foot, one over the other, in Panel view; in
    /// Character view the card has none.
    #[test]
    fn the_ask_a_reload_and_a_held_task_answer_in_their_cards() {
        for (row, want) in [
            (ask_row(), ["reply:ask-go", "reply:ask-leave"]),
            (reload_row(), ["reply:reload-go", "reply:reload-later"]),
            (held_row(), ["reply:task-go", "reply:task-clear"]),
        ] {
            let wall = |ms| utc(ms);
            let rs = model::card_replies(&row);
            let mut inp = input(&row, None, &wall);
            let none = build(&inp, &Fixed).unwrap();
            inp.replies = &rs;
            let c = build(&inp, &Fixed).unwrap();
            assert_eq!(reply_hits(&c), want);
            assert!(c.height > none.height + 4.0 * MSG_PAD_Y);
            let hits: Vec<&Prim> = c.prims.iter().filter(|p| p.kind == 3).collect();
            for p in &hits {
                assert!((f64::from(p.x + p.w) - INNER).abs() < 0.1, "{}", p.id);
            }
            assert!(hits[1].y >= hits[0].y + hits[0].h, "one over the other");
            let said = none.prims.iter().map(|p| p.y + p.h).fold(0.0_f32, f32::max);
            assert!(hits[0].y >= said, "under the card's words");
            // the one clicked says sending, and the card is as tall as it was,
            // the pointer still on it
            for r in &rs {
                inp.reply_sent = Some(r.id);
                let sent = build(&inp, &Fixed).unwrap();
                assert!(reply_hits(&sent).is_empty());
                assert!(says_sending(&sent, false), "{}", r.id);
                assert_eq!(sent.height, c.height, "{}", r.id);
            }
            inp.reply_sent = None;
            inp.look = crate::look::hud_card();
            inp.head = Some(head("ASK", Glyph::Arrow, None));
            assert!(reply_hits(&build(&inp, &Fixed).unwrap()).is_empty());
        }
    }

    fn ask_row() -> Value {
        json!({ "key": "ask", "kind": "ask", "word": "CONTINUE?", "tone": "cutoff", "count": 2,
            "restart": 0, "keys": ["k1", "k2"], "titles": ["Fix the build", "Port the card"],
            "text": "the limit was over at 13:00 \u{00B7} 2 can continue\nFix the build\nPort the card" })
    }

    fn reload_row() -> Value {
        json!({ "key": "reload:7", "kind": "reload", "word": "RELOAD?", "tone": "dim", "pid": 7,
            "id": "x9", "window": "web", "text": "web needs a reload\nthe extension changed" })
    }

    fn held_row() -> Value {
        json!({ "key": "t:7:held-5", "kind": "task", "status": "waiting", "project": "web",
            "stateWords": "Package failed - go on?", "title": "Package",
            "detail": "Package failed - go on?", "cwd": "C:/w/web", "since": NOW - 95_000 })
    }

    /// The talk scrolls, the replies do not: they are outside its prims.
    #[test]
    fn the_replies_are_not_in_the_scrolled_talk() {
        let (row, mut md) = (cut_row(), cut_model());
        md["Turns"] = talk_model()["Turns"].clone();
        let wall = |ms| utc(ms);
        let rs = queued_pair();
        let mut inp = input(&row, Some(&md), &wall);
        inp.replies = &rs;
        let c = build(&inp, &Fixed).unwrap();
        let t = c.talk.as_ref().expect("ten turns scroll");
        let mid = reply_hits(&c);
        assert_eq!(mid, ["reply:dont"]);
        let at = c
            .prims
            .iter()
            .position(|p| p.kind == 3 && p.id.starts_with("reply:"))
            .unwrap();
        assert!(at >= t.to, "its hit is past the talk's prims");
        assert!(word(&c, "Don't continue").y >= c.height as f32 - 60.0);
    }

    /// Colour is by selection: at rest both commands wear the received
    /// colours with dim ink; the hovered one is lit as sent, stronger.
    #[test]
    fn hover_lights_only_the_hovered_option_and_both_commands_look_alike_at_rest() {
        for hud in [false, true] {
            let lk = if hud {
                crate::look::hud_card()
            } else {
                look("dark")
            };
            let bub = Bubbles::of(lk, hud);
            let col = slint::Color::from_argb_encoded;
            let go = reply_card(
                &[reply("continue", "Continue", false)],
                None,
                None,
                true,
                hud,
            )
            .unwrap();
            let skip =
                reply_card(&[reply("dont", "Continue", false)], None, None, true, hud).unwrap();
            // same words, other command: the same picture
            assert_eq!(
                picture_of(&go, "Continue"),
                picture_of(&skip, "Continue"),
                "hud {hud}"
            );
            let rest = picture_of(&go, "Continue");
            assert_eq!(
                rest,
                (col(bub.fill), col(bub.edge), col(bub.dim)),
                "hud {hud}"
            );

            let pair = queued_pair();
            let at_rest = reply_card(&pair, None, None, true, hud).unwrap();
            let lit = reply_card(&pair, Some("dont"), None, true, hud).unwrap();
            assert_eq!(
                picture_of(&lit, "Don't continue"),
                (col(bub.lit_fill), col(bub.sent_edge), col(bub.sent_ink)),
                "hud {hud}"
            );
            assert_ne!(bub.lit_fill, bub.sent_fill);
            // the queued one never lights, lit or not
            let prompt = chatq_core::jobstore::CONTINUE_TEXT;
            assert_eq!(picture_of(&lit, prompt), picture_of(&at_rest, prompt));
            let wrong = reply_card(&pair, Some("continue"), None, true, hud).unwrap();
            assert_eq!(picture_of(&wrong, prompt), picture_of(&at_rest, prompt));
            assert_eq!(
                picture_of(&wrong, "Don't continue"),
                picture_of(&at_rest, "Don't continue")
            );
            // the key disc belongs to Character view's lit one alone
            let discs = |c: &Card| {
                c.prims
                    .iter()
                    .filter(|p| p.kind == 0 && p.fill == col(lk.hud("hudKey")))
                    .count()
            };
            let more = discs(&lit) - discs(&at_rest);
            assert_eq!(more, usize::from(hud), "hud {hud}");
            assert_eq!(
                texts(&lit).iter().any(|t| t == "2"),
                hud,
                "the disc's glyph, hud {hud}"
            );
        }
    }

    #[test]
    fn the_queued_option_has_no_hit() {
        for hud in [false, true] {
            let two = reply_card(&queued_pair(), None, None, true, hud).unwrap();
            assert_eq!(reply_hits(&two), ["reply:dont"], "hud {hud}");
            let one = reply_card(
                &[reply("continue", "Continue", false)],
                None,
                None,
                true,
                hud,
            )
            .unwrap();
            assert_eq!(reply_hits(&one), ["reply:continue"], "hud {hud}");
            let hit = one
                .prims
                .iter()
                .find(|p| p.id.as_str() == "reply:continue")
                .unwrap();
            assert_eq!(hit.cursor, scene::HAND);
        }
    }

    /// A reply sent reads "sending…" in the sent colours and stands alone:
    /// no other that can be clicked is drawn, and nothing lights.
    #[test]
    fn a_sent_reply_says_sending_and_no_other_takes_a_click() {
        for hud in [false, true] {
            let lk = if hud {
                crate::look::hud_card()
            } else {
                look("dark")
            };
            let bub = Bubbles::of(lk, hud);
            let col = slint::Color::from_argb_encoded;
            let pair = queued_pair();
            let c = reply_card(&pair, Some("dont"), Some("dont"), true, hud).unwrap();
            assert!(reply_hits(&c).is_empty(), "hud {hud}");
            assert!(says_sending(&c, hud), "hud {hud}");
            assert_eq!(
                picture_of(&c, "Don't continue"),
                (col(bub.sent_fill), col(bub.sent_edge), col(bub.sent_ink)),
                "hud {hud}"
            );
            // from a state with a continue to click, the other stays, faint
            let c = reply_card(
                &[
                    reply("continue", "Continue", false),
                    reply("dont", "Don't continue", false),
                ],
                None,
                Some("dont"),
                true,
                hud,
            )
            .unwrap();
            assert_eq!(
                picture_of(&c, "Continue").2,
                col(lk.argb("faint")),
                "hud {hud}"
            );
            assert!(reply_hits(&c).is_empty(), "hud {hud}");
            assert!(texts(&c).iter().any(|t| t == "Don't continue"));
        }
    }

    fn gauge(stale: bool) -> Value {
        json!({ "key": "usage:claude", "kind": "usage", "provider": "Claude", "usage": {
            "provider": "Claude", "status": "2m ago", "stale": stale, "windows": [
                { "label": "5h", "percent": 42, "severity": "normal", "resetsAt": NOW + 3_600_000 },
                { "label": "week", "percent": 100, "severity": "critical", "limited": true, "resetsAt": NOW + 7_200_000 },
                { "label": "opus", "percent": 81, "severity": "warning", "resetsAt": NOW + 600_000 }] } })
    }

    /// A gauge row the HUD draws: 5h 30% used, week 80%, and the model's
    /// week ("Fable week") 40%, each with its reset.
    fn hud_gauge() -> Value {
        json!({ "key": "usage:claude", "kind": "usage", "provider": "Claude", "usage": {
            "provider": "Claude", "status": "2m ago", "stale": false, "windows": [
                { "label": "5h", "percent": 30, "severity": "normal", "resetsAt": NOW + 3_600_000 },
                { "label": "week", "percent": 80, "severity": "warning", "resetsAt": NOW + 90_000_000 },
                { "label": "Fable week", "percent": 40, "severity": "normal", "resetsAt": NOW + 95_000_000 }] } })
    }

    /// hud_gauge read just now, its 5h 60% used after 2 h: running out at
    /// 10:13, the week a little fast, the model's week not.
    fn pace_gauge() -> Value {
        let mut row = hud_gauge();
        row["usage"]["at"] = json!(NOW);
        row["usage"]["windows"][0]["percent"] = json!(60);
        row["usage"]["windows"][0]["resetsAt"] = json!(NOW + 3 * 3_600_000);
        row
    }

    #[test]
    fn a_window_takes_the_worse_of_its_severity_and_its_pace() {
        let pace = |level| {
            Some(Pace {
                level,
                over: 0.0,
                out: None,
            })
        };
        assert_eq!(paced("normal", None), "normal");
        assert_eq!(paced("warning", pace(None)), "warning");
        assert_eq!(paced("normal", pace(Some(Level::Warning))), "warning");
        assert_eq!(paced("normal", pace(Some(Level::Critical))), "critical");
        assert_eq!(paced("critical", pace(Some(Level::Warning))), "critical");
        // a stale figure, or one with no time, has no pace
        let mut u = pace_gauge()["usage"].clone();
        let w = u["windows"][0].clone();
        assert!(window_pace(&u, &w, NOW).is_some());
        u["stale"] = json!(true);
        assert_eq!(window_pace(&u, &w, NOW), None);
        assert_eq!(window_pace(&json!({}), &w, NOW), None);
    }

    #[test]
    fn a_5h_that_will_not_last_is_yellow_and_the_top_line_says_when() {
        let lk = crate::look::hud_card();
        // how wide the health bar's piece in `c` is, as a share of the bar; a
        // path's box is a pixel wider each side. Lower than a pip (pips):
        // the RAM's used ones are the same red
        let pip = PIP_H * Gauge::CARD.k + 2.0;
        let wide = |c: &Card, fill: u32| -> Option<f64> {
            c.prims
                .iter()
                .filter(|p| f64::from(p.h) < pip)
                .find(|p| p.kind == 2 && p.fill == col(fill))
                .map(|p| (f64::from(p.w) - 2.0) / bars_w())
        };
        let near = |got: Option<f64>, want: f64| {
            let got = got.unwrap();
            assert!((got - want).abs() * bars_w() <= 1.0, "{got} for {want}");
        };
        let (gold, lost) = (lk.argb("rush"), lk.argb("rush-lost"));
        let yellow = |c: &Card| wide(c, gold);
        // lands at 150%, more than the 40% left: all of it
        let c = hud_gauge_card(&pace_gauge());
        near(yellow(&c), 0.4);
        assert_eq!(wide(&c, lk.argb("health")), None);
        // its percent with it
        let pct = |c: &Card, text: &str| {
            let p = c.prims.iter().find(|p| p.text.as_str() == text);
            p.unwrap().fill
        };
        assert_eq!(pct(&c, "40%"), col(gold));
        // at 125%: a quarter of the bar, over the red half left
        let mut part = pace_gauge();
        part["usage"]["windows"][0]["percent"] = json!(50);
        let c = hud_gauge_card(&part);
        near(yellow(&c), 0.25);
        near(wide(&c, lk.argb("health")), 0.5);
        // half in: the rest of it half lit
        let mut fx = bars::Fx::default();
        let mut moved = |from: f64, t: i64| {
            let (share, at) = (0.25, NOW - t);
            fx.rush
                .insert("claude".into(), bars::Rush { share, from, at });
            hud_gauge_fx(&part, &fx)
        };
        let c = moved(0.0, bars::RUSH_IN / 2);
        near(yellow(&c), 0.125);
        near(wide(&c, alpha(gold, 0.5)), 0.25);
        // come down from 45%: the loss in orange past it
        let c = moved(0.45, bars::LOST_HOLD);
        near(yellow(&c), 0.25);
        near(wide(&c, lost), 0.45);
        // barely over is still seen; a red percent stays red
        let mut row = pace_gauge();
        row["usage"]["windows"][0]["percent"] = json!(41);
        row["usage"]["windows"][0]["severity"] = json!("critical");
        let c = hud_gauge_card(&row);
        near(yellow(&c), RUSH_MIN);
        assert_eq!(pct(&c, "59%"), col(lk.argb("critical")));
        let c = hud_gauge_card(&pace_gauge());
        let said = texts(&c);
        assert!(said.contains(&"out ~10:13".to_string()), "{said:?}");
        assert!(!said.iter().any(|t| t.starts_with("resets")), "{said:?}");
        // lasting: the reset as before
        let mut row = pace_gauge();
        row["usage"]["windows"][0]["percent"] = json!(20);
        let said = texts(&hud_gauge_card(&row));
        assert!(said.contains(&"resets at 11:53".to_string()), "{said:?}");
        assert_eq!(yellow(&hud_gauge_card(&row)), None);
        // stale: red, as no pace is known
        let mut row = pace_gauge();
        row["usage"]["stale"] = json!(true);
        let c = hud_gauge_card(&row);
        assert_eq!(yellow(&c), None);
        assert!(!texts(&c).iter().any(|t| t.starts_with("out")));
    }

    #[test]
    fn the_gauge_hover_card_says_when_a_window_runs_out() {
        let said = texts(&hover_gauge_card(&pace_gauge())).concat();
        assert!(said.contains("out ~10:13"), "{said}");
        // another day says which
        let mut row = pace_gauge();
        row["usage"]["windows"][1]["percent"] = json!(60);
        row["usage"]["windows"][1]["resetsAt"] = json!(NOW + 4 * 86_400_000);
        let said = texts(&hover_gauge_card(&row)).concat();
        assert!(said.contains("Sat 08:53"), "{said}");
        let said = texts(&hover_gauge_card(&hud_gauge())).concat();
        assert!(!said.contains("out ~"), "{said}");
    }

    /// The gauge window's bars at the hover card's size and width, the
    /// bar checks' card.
    const BARS_CARD: Gauge = Gauge {
        text_line: false,
        ..Gauge::CARD
    };

    /// `row`'s gauge card with a labelled HUD head, in the fixed measure:
    /// the gauge window's bars (BARS_CARD).
    fn hud_gauge_card(row: &Value) -> Card {
        let wall = |ms| utc(ms);
        let mut inp = input(row, None, &wall);
        inp.head = Some(head("usage", Glyph::Letters("CL".into()), None));
        inp.look = crate::look::hud_card();
        inp.gauge = BARS_CARD;
        build(&inp, &Fixed).unwrap()
    }

    /// `row`'s gauge hover card (Gauge::CARD): the bars with their rows.
    fn hover_gauge_card(row: &Value) -> Card {
        let wall = |ms| utc(ms);
        let mut inp = input(row, None, &wall);
        inp.head = Some(head("usage", Glyph::Letters("CL".into()), None));
        inp.look = crate::look::hud_card();
        assert_eq!(inp.gauge, Gauge::CARD);
        build(&inp, &Fixed).unwrap()
    }

    fn chat_row() -> Value {
        json!({ "key": "s:1", "kind": "session", "provider": "claude", "status": "busy", "project": "chatoverlay",
            "title": "Fix the build on the release branch, then ship it to everyone who asked", "stateWords": "edits card.rs \u{00B7} working", "since": NOW - 65_000 })
    }

    fn chat_model() -> Value {
        json!({ "Project": "chatoverlay", "Title": "Fix the build on the release branch, then ship it to everyone who asked",
            "Label": "NOW", "Tone": "busy", "Tool": "Bash", "What": "cargo test -j 2", "From": NOW - 65_000, "At": "",
            "Steps": [{ "Tool": "Read", "What": "src/main.rs" }, { "Tool": "Edit", "What": "src/card.rs" }],
            "Tasks": "2 of 5 \u{00B7} Write the card",
            "Turns": [
                { "Who": "YOU", "At": "13:02", "Text": "Port the hover card, every kind of it, and test each against a golden picture of its own." },
                { "Who": "CALL", "At": "13:02", "Tool": "Read", "What": "src/main.rs" },
                { "Who": "CALL", "At": "13:03", "Tool": "Edit", "What": "src/card.rs" },
                { "Who": "CLAUDE", "At": "13:03", "Text": "The card is in card.rs: the usage line, the marker's words and a chat's state, steps and turns, each in WPF's places." }] })
    }

    #[test]
    fn a_gauges_card_has_one_reset_time() {
        let row = gauge(false);
        let wall = |ms| utc(ms);
        let c = build(&input(&row, None, &wall), &Fixed).unwrap();
        assert!(c.usage);
        // the provider and when it was read, then a row a window. One
        // reset, on the row of the latest of those at their limit, NOW
        // being 08:53 UTC, and no word for it
        assert_eq!(
            texts(&c),
            [
                "Claude", "2m ago", "5h", "42%", "week", "100%", "10:53", "opus", "81%"
            ]
        );
        let at = |t: &str| c.prims.iter().find(|p| p.text == t).unwrap();
        assert_eq!([at("5h").y, at("week").y, at("opus").y], [19.0, 37.0, 55.0]);
        assert!((at("10:53").y - at("week").y).abs() <= 1.0);
        // the padding's 19, the provider's line, three rows of 16 and their
        // margins; the tail is at its side
        assert_eq!(c.height, 19.0 + 1.0 + 18.0 + 52.0 + 1.0);
        apart(&c);
        // the percent of a window at its limit in critical's colour
        let crit = look("dark").argb("critical");
        assert!(
            c.prims
                .iter()
                .any(|p| p.text == "100%" && p.fill == slint::Color::from_argb_encoded(crit))
        );
    }

    /// Panel view's one gauge has the other providers on its card, each
    /// under its own name, in the order they come.
    #[test]
    fn a_gauges_card_has_the_other_providers_under_it() {
        let mut row = gauge(false);
        let wall = |ms| utc(ms);
        let one = build(&input(&row, None, &wall), &Fixed).unwrap();
        row["others"] = json!([
            { "provider": "Codex", "status": "1m ago", "windows": [{ "label": "5h", "percent": 33, "severity": "normal" }] },
            { "provider": "Copilot", "status": "3m ago", "windows": [{ "label": "premium", "percent": 7, "severity": "normal" }] }]);
        let c = build(&input(&row, None, &wall), &Fixed).unwrap();
        let t = texts(&c);
        assert_eq!(t[..9], texts(&one)[..]);
        assert_eq!(
            t[9..],
            [
                "Codex", "1m ago", "5h", "33%", "Copilot", "3m ago", "premium", "7%"
            ]
        );
        let y = |t: &str| c.prims.iter().find(|p| p.text == t).unwrap().y;
        assert!(y("81%") < y("Codex") && y("33%") < y("Copilot"));
        assert!(c.height > one.height);
        apart(&c);
    }

    #[test]
    fn a_stale_gauges_card_greys_its_name_and_percents() {
        let row = gauge(true);
        let wall = |ms| utc(ms);
        let c = build(&input(&row, None, &wall), &Fixed).unwrap();
        let faint = slint::Color::from_argb_encoded(look("dark").argb("faint"));
        assert!(
            c.prims
                .iter()
                .filter(|p| p.text.ends_with('%'))
                .all(|p| p.fill == faint)
        );
        assert_eq!(c.prims[0].fill, faint);
    }

    /// No two different texts of a card run into each other, in the fixed
    /// measure; a run's box goes on to its line's end, so its words' width.
    fn apart(c: &Card) {
        let t: Vec<&Prim> = c.prims.iter().filter(|p| p.kind == 1).collect();
        let end = |p: &Prim| {
            let n = p.text.encode_utf16().count() as f32;
            p.x + p.w.min((n * p.size / 2.0).ceil())
        };
        for (i, a) in t.iter().enumerate() {
            for b in t[i + 1..].iter().filter(|b| b.text != a.text) {
                let line = a.y < b.y + b.h && b.y < a.y + a.h;
                let clear = end(a) <= b.x + 0.01 || end(b) <= a.x + 0.01;
                assert!(!line || clear, "{} and {}", a.text, b.text);
            }
        }
    }

    /// The usage card's rows in both views: the model's week by its name, the
    /// reset behind its mark, the running out as it was said. A window with
    /// no reset or pace has neither, and the card's states keep their words.
    #[test]
    fn the_usage_card_has_a_row_a_window_and_a_mark_for_the_reset() {
        let wall = |ms| utc(ms);
        let panel = |row: &Value| build(&input(row, None, &wall), &Fixed).unwrap();
        let says = |c: &Card| -> Vec<String> {
            c.prims
                .iter()
                .filter_map(|p| p.id.strip_prefix(META_SAY))
                .map(String::from)
                .collect()
        };
        let row = pace_gauge();
        for (c, hud) in [(panel(&row), false), (hover_gauge_card(&row), true)] {
            let t = texts(&c);
            for want in [
                "5h",
                "week",
                "Fable",
                "60%",
                "out ~10:13",
                "11:53",
                "2m ago",
            ] {
                assert!(t.iter().any(|x| x == want), "hud {hud}: {want} in {t:?}");
            }
            assert!(t.iter().all(|x| !x.contains("resets") && x != "Fable week"));
            apart(&c);
            // the word the mark stands for is Panel view's tooltip
            let want: &[&str] = if hud { &[] } else { &["resets 11:53"] };
            assert_eq!(says(&c), want, "hud {hud}");
        }
        // no resets, no time read: rows and figures alone
        let mut row = hud_gauge();
        for w in row["usage"]["windows"].as_array_mut().unwrap() {
            w.as_object_mut().unwrap().remove("resetsAt");
        }
        for c in [panel(&row), hover_gauge_card(&row)] {
            let t = texts(&c);
            assert!(
                t.iter().all(|x| !x.starts_with("out") && !x.contains(':')),
                "{t:?}"
            );
            assert!(t.iter().any(|x| x == "30%") && says(&c).is_empty());
            apart(&c);
        }
        // stale, "as of" and an error are the status's words still
        for status in ["as of 08:00", "stale - as of 08:00", "sign in again"] {
            let mut row = pace_gauge();
            row["usage"]["status"] = json!(status);
            row["usage"]["stale"] = json!(true);
            for c in [panel(&row), hover_gauge_card(&row)] {
                let t = texts(&c);
                assert!(t.iter().any(|x| x == status), "{t:?}");
                assert!(t.iter().all(|x| !x.starts_with("out")), "{t:?}");
                apart(&c);
            }
        }
        // out and reset on one window, both on another day, too wide for the
        // row: the reset under it, nothing run together
        let night = |ms| utc(ms + 15 * 3_600_000);
        for hud in [false, true] {
            let row = pace_gauge();
            let mut inp = input(&row, None, &night);
            if hud {
                inp.look = crate::look::hud_card();
                inp.head = Some(head("usage", Glyph::Letters("CL".into()), None));
            }
            let c = build(&inp, &Fixed).unwrap();
            let out = text_of(&c, "out ~");
            let reset = c
                .prims
                .iter()
                .find(|p| p.text.ends_with(":53") && p.y > out.y);
            assert!(reset.is_some(), "hud {hud}: {:?}", texts(&c));
            apart(&c);
        }
    }

    /// The cut-off line is the cut mark and the whole reason, wrapped where
    /// it is long, and no "CUT OFF".
    #[test]
    fn the_cut_off_line_is_its_mark_and_the_whole_reason() {
        let row = cut_row();
        let wall = |ms| utc(ms);
        let short = "the limit was reached, back at 09:18";
        for why in [short.to_string(), [short; 4].join(", ")] {
            for hud in [false, true] {
                let mut md = cut_model();
                md["What"] = json!(why);
                let mut inp = input(&row, Some(&md), &wall);
                if hud {
                    inp.look = crate::look::hud_card();
                    inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
                }
                let c = build(&inp, &Fixed).unwrap();
                assert!(texts(&c).iter().all(|x| !x.contains("CUT OFF")));
                let lead = (META_MARK + SAID_GAP + 2.0) as f32;
                let lines: Vec<&Prim> = c
                    .prims
                    .iter()
                    .filter(|p| p.kind == 1 && p.x == lead && p.size == 11.0)
                    .filter(|p| why.contains(p.text.as_str()))
                    .collect();
                let said: String = lines.iter().map(|p| p.text.as_str()).collect();
                assert_eq!(said, why, "hud {hud}");
                assert_eq!(lines.len() > 1, why.len() > short.len(), "hud {hud}");
                // the mark beside the first line, solid in Character view
                let tone = col(inp.look.argb("cutoff"));
                let mark = c.prims.iter().find(|p| {
                    p.kind == 2
                        && f64::from(p.x) < META_MARK
                        && (p.y - lines[0].y).abs() < 6.0
                        && (p.fill == tone || p.stroke == tone)
                });
                let mark = mark.unwrap_or_else(|| panic!("no mark, hud {hud}"));
                assert_eq!(mark.stroke.alpha() == 0, hud);
                let tip = c.prims.iter().any(|p| p.id.as_str() == "meta:say:CUT OFF");
                assert_eq!(tip, !hud);
            }
        }
    }

    /// The tasks line is a cell a task, the done ones lit, then the task's
    /// name; past TASK_CELLS, or figures that make no sense, it stays words.
    #[test]
    fn the_tasks_line_is_a_cell_a_task() {
        let row = chat_row();
        let wall = |ms| utc(ms);
        for hud in [false, true] {
            let card = |tasks: &str| {
                let mut md = chat_model();
                md["Tasks"] = json!(tasks);
                let mut inp = input(&row, Some(&md), &wall);
                if hud {
                    inp.look = crate::look::hud_card();
                    inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
                }
                let lit = col(inp.look.argb("text"));
                let off = col(inp.look.argb("track"));
                (build(&inp, &Fixed).unwrap(), lit, off)
            };
            // a path's box is its shape's and a little over
            let cell = |p: &Prim, fill: slint::Color| {
                p.kind == 2
                    && p.fill == fill
                    && (TASK_CELL_W..TASK_CELL_W + 4.0).contains(&f64::from(p.w))
                    && (TASK_CELL_H..TASK_CELL_H + 4.0).contains(&f64::from(p.h))
            };
            for (done, count) in [(0, 1), (1, 1), (0, 5), (2, 5), (5, 5), (11, 12), (0, 12)] {
                let (c, lit, off) = card(&format!("{done} of {count} \u{00B7} Write the card"));
                let of = |fill| c.prims.iter().filter(|p| cell(p, fill)).count();
                assert_eq!((of(lit), of(off)), (done, count - done), "hud {hud}");
                let t = texts(&c);
                assert!(t.iter().any(|x| x == "Write the card") && t.iter().all(|x| x != "TASKS"));
                let tip = format!("meta:say:TASKS {done} of {count}");
                assert_eq!(c.prims.iter().any(|p| p.id.as_str() == tip), !hud);
                // the name after the last cell
                let name = text_of(&c, "Write the card");
                let cells = c.prims.iter().filter(|p| cell(p, lit) || cell(p, off));
                assert!(cells.map(|p| p.x + p.w).fold(0.0, f32::max) <= name.x);
            }
            for words in [
                "0 of 13 \u{00B7} Write the card",
                "12 of 13 \u{00B7} Write the card",
                "6 of 5 \u{00B7} Write the card",
                "0 of 0",
                "soon",
            ] {
                let (c, _, off) = card(words);
                let t = texts(&c);
                assert!(
                    t.iter().any(|x| x == "TASKS") && t.iter().any(|x| x == words),
                    "{t:?}"
                );
                assert!(c.prims.iter().all(|p| !cell(p, off)), "{words}");
            }
        }
    }

    /// The memory card: the share in use as cells and a percent, a leak's
    /// growth in figures, and every other warning in its words.
    #[test]
    fn the_memory_card_says_its_share_and_growth_in_figures() {
        for unit in ["KB", "MB", "GB", "TB"] {
            assert_eq!(
                grown(&format!("node grew 3 {unit} in 12 min")),
                Some(format!("node +3 {unit} in 12m"))
            );
        }
        assert_eq!(
            grown("node grew 1.5 GB in 5 min, now 9 GB (pid 3) - it may be leaking").unwrap(),
            "node +1.5 GB in 5m, now 9 GB (pid 3) - it may be leaking"
        );
        for words in [
            "memory low: 92% of commit used",
            "node grew large",
            "node grew 3 GB in 12 hours",
            "node grew 3 GB in 12 minutes",
            "node grew 3 apples in 12 min",
            "node grew some GB in 12 min",
        ] {
            assert_eq!(grown(words), None, "{words}");
        }
        assert_eq!(used_share("LEAK", "92% used\nnode"), Some(92));
        assert_eq!(used_share("MEMORY", "92% used"), Some(92));
        for (word, text) in [
            ("RELOAD", "92% used"),
            ("LEAK", "node"),
            ("MEMORY", "101% used"),
        ] {
            assert_eq!(used_share(word, text), None, "{word} {text}");
        }

        let grew = "node grew 3 GB in 12 min";
        let row = json!({ "key": "notice:leak:0", "kind": "notice", "word": "LEAK", "tone": "warn",
            "text": format!("92% used\n{grew}") });
        let wall = |ms| utc(ms);
        for hud in [false, true] {
            let mut inp = input(&row, None, &wall);
            if hud {
                inp.look = crate::look::hud_card();
                inp.head = Some(head("LEAK", Glyph::Warn, None));
            }
            let c = build(&inp, &Fixed).unwrap();
            let t = texts(&c);
            assert!(t.iter().any(|x| x == "92%"), "hud {hud}: {t:?}");
            assert!(
                t.iter().any(|x| x == "node +3 GB in 12m"),
                "hud {hud}: {t:?}"
            );
            assert!(t.iter().all(|x| !x.contains("used") && !x.contains("grew")));
            let says: Vec<&str> = c
                .prims
                .iter()
                .filter_map(|p| p.id.strip_prefix(META_SAY))
                .collect();
            if hud {
                // memory cells, to the nearest one
                let tone = col(inp.look.argb("warn"));
                let cell = |p: &&Prim, fill| {
                    p.kind == 2 && p.fill == fill && f64::from(p.h) < META_CELL_H + 4.0
                };
                let off = col(inp.look.argb("track"));
                assert_eq!(c.prims.iter().filter(|p| cell(p, tone)).count(), 18);
                assert_eq!(c.prims.iter().filter(|p| cell(p, off)).count(), 2);
                assert!(says.is_empty());
            } else {
                assert_eq!(says, ["92% used", grew]);
            }
            apart(&c);
        }
    }

    #[test]
    fn a_markers_card_says_its_word_then_each_line() {
        let row = json!({ "key": "notice:memory", "kind": "notice", "word": "MEMORY", "tone": "warn",
            "text": "memory is short\n\nclose a window" });
        let wall = |ms| utc(ms);
        let c = build(&input(&row, None, &wall), &Fixed).unwrap();
        assert!(!c.usage);
        assert_eq!(texts(&c), ["MEMORY", "memory is short", "close a window"]);
        // 14 the word, 2 + 16 the first line, 3 + 15 the next
        assert_eq!(c.height, 19.0 + 14.0 + 2.0 + 16.0 + 3.0 + 15.0);
        assert_eq!(c.prims[2].size, 11.0);
    }

    #[test]
    fn a_chats_card_without_its_model_is_its_head() {
        let row = chat_row();
        let wall = |ms| utc(ms);
        // open, the model not come: the head alone, no grid, no turns
        let c = build(&input(&row, None, &wall), &Fixed).unwrap();
        assert!(!texts(&c).contains(&"NOW".to_string()));
        let tile = json!({ "key": "x", "kind": "nothing" });
        let md = chat_model();
        assert!(build(&input(&tile, Some(&md), &wall), &Fixed).is_none());
    }

    #[test]
    fn a_compact_chat_card_is_its_row_alone() {
        let row = chat_row();
        let md = chat_model();
        let wall = |ms| utc(ms);
        let at = |c: &Card| -> Vec<(i32, String, f32, f32)> {
            c.prims
                .iter()
                .map(|p| (p.kind, p.text.to_string(), p.x, p.y))
                .collect()
        };
        for hud in [false, true] {
            let make = |open: bool, model: Option<&Value>| {
                let mut inp = input(&row, model, &wall);
                inp.open = open;
                if hud {
                    inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
                }
                build(&inp, &Fixed).unwrap()
            };
            // shut, the model there or not: the same card
            let (bare, shut, open) = (
                make(false, None),
                make(false, Some(&md)),
                make(true, Some(&md)),
            );
            assert_eq!(at(&bare), at(&shut), "hud {hud}");
            assert_eq!(bare.height, shut.height);
            assert!(
                !texts(&bare)
                    .iter()
                    .any(|t| t.starts_with("NOW") || t.starts_with("Port"))
            );
            // open, it goes on from the head it had: nothing of it moves
            let n = bare.prims.len();
            assert_eq!(at(&bare), at(&open)[..n], "hud {hud}");
            assert!(open.height > bare.height);
        }
        // the panel's is the project and the title and no more
        let panel = build(
            &{
                let mut i = input(&row, None, &wall);
                i.open = false;
                i
            },
            &Fixed,
        )
        .unwrap();
        assert_eq!(
            texts(&panel),
            [
                "chatoverlay",
                "Fix the build on the release branch, then ship it to everyone who asked"
            ]
        );
    }

    #[test]
    fn a_chats_card_says_whose_what_and_the_turns() {
        let row = chat_row();
        let md = chat_model();
        let wall = |ms| utc(ms);
        let said = Said {
            kind: "done".into(),
            tone: "dim".into(),
            text: "opened 'Fix the build'".into(),
            about: "s:1".into(),
            word: String::new(),
        };
        let mut inp = input(&row, Some(&md), &wall);
        inp.said = Some(&said);
        let c = build(&inp, &Fixed).unwrap();
        let t = texts(&c);
        assert_eq!(t[0], "chatoverlay");
        assert!(t.contains(&"edits card.rs".to_string()));
        assert!(t.contains(&"opened 'Fix the build'".to_string()));
        // the mark, the call and its words, then the clock: no state's word
        let at = t.iter().position(|x| x == "\u{25B6} ").unwrap();
        assert_eq!(
            &t[at..],
            ["\u{25B6} ", "Bash", "  cargo test -j 2", " \u{B7} 1:05"]
        );
        // no grid of what it does now, no word over the turns
        assert!(!t.contains(&"EARLIER".to_string()));
        assert!(
            t.iter()
                .all(|x| !x.starts_with("YOU") && !x.starts_with("CLAUDE"))
        );
        // the tasks as cells and the task's name, no word over them
        assert!(!t.contains(&"TASKS".to_string()));
        assert!(t.contains(&"Write the card".to_string()));
        let you = c.prims.iter().find(|p| p.text.starts_with("Port")).unwrap();
        assert_eq!(you.lines, 0, "a message is never cut to a few lines");
        let claude = c
            .prims
            .iter()
            .find(|p| p.text.starts_with("The card"))
            .unwrap();
        assert_eq!(claude.lines, 0);
        // a said line about another chat stays off this card
        let other = Said {
            about: "s:2".into(),
            ..said.clone()
        };
        inp.said = Some(&other);
        assert!(
            !texts(&build(&inp, &Fixed).unwrap()).contains(&"opened 'Fix the build'".to_string())
        );
    }

    /// chat_row on a branch, `used` of a 250k auto-compact ceiling.
    fn context_row(branch: &str, used: i64) -> Value {
        let mut row = chat_row();
        row["branch"] = json!(branch);
        row["ctx"] = json!({ "used": used, "ceiling": 250_000, "compacts": true });
        row
    }

    fn viewed(row: &Value, hud: bool, open: bool) -> Card {
        let md = chat_model();
        let wall = |ms| utc(ms);
        let mut inp = input(row, Some(&md), &wall);
        inp.open = open;
        if hud {
            inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
        }
        build(&inp, &Fixed).unwrap()
    }

    #[test]
    fn a_chats_card_says_its_branch_and_context_under_its_head() {
        const FIGURES: &str = "155k / 250k";
        let row = context_row("branch main", 155_000);
        for (hud, open) in [(false, false), (false, true), (true, true)] {
            let t = texts(&viewed(&row, hud, open));
            // the branch's name behind its mark, the context's figures
            // behind its bar: the words are the tooltips'
            assert!(t.iter().any(|x| x == "main"), "{hud} {open}");
            assert!(t.iter().any(|x| x == FIGURES), "{hud} {open}");
            assert!(
                t.iter()
                    .all(|x| !x.starts_with("branch ") && !x.contains("compact")),
                "{hud} {open}"
            );
        }
        let none = |c: &Card| texts(c).iter().all(|x| x != "main" && x != FIGURES);
        assert!(none(&viewed(&row, true, false)));
        assert!(none(&viewed(&chat_row(), false, true)));
        // the titles stay where they are as the card opens
        let (shut, open) = (viewed(&row, false, false), viewed(&row, false, true));
        assert_eq!(text_of(&shut, "Fix").y, text_of(&open, "Fix").y);
        // the two are too wide for one line: the context under the branch
        assert!(text_of(&open, FIGURES).y > text_of(&open, "main").y);
        // a long branch is cut, the context's figures never
        let long = context_row(&format!("branch {}", "x".repeat(200)), 155_000);
        let c = viewed(&long, false, true);
        assert!(text_of(&c, "xx").text.ends_with('\u{2026}'));
        assert_eq!(text_of(&c, "155k").text.as_str(), FIGURES);
        assert!(f64::from(text_of(&c, "xx").x) >= META_MARK);
        // a detached HEAD says so in a word after its digits
        let at = context_row("detached at 1a2b3c4", 155_000);
        let c = viewed(&at, false, true);
        let (hex, word) = (text_of(&c, "1a2b3c4"), text_of(&c, " detached"));
        assert!(word.x > hex.x && word.y == hex.y);
        assert!(word.fill == col(look("dark").argb("faint")));
    }

    #[test]
    fn a_context_with_no_ceiling_has_no_bar_and_shares_the_branchs_line() {
        let mut row = context_row("branch main", 155_000);
        row["ctx"] = json!({ "used": 155_000, "ceiling": null, "compacts": false });
        let c = viewed(&row, false, false);
        assert_eq!(text_of(&c, "155k").text.as_str(), "155k");
        assert_eq!(text_of(&c, "155k").y, text_of(&c, "main").y);
        // the branch's mark and the context's, and no bar or compact mark
        let paths = |c: &Card| c.prims.iter().filter(|p| p.kind == 2).count();
        assert_eq!(paths(&c), 2);
        // with a ceiling: the bar's track and fill too, and the compact mark
        let full = viewed(&context_row("branch main", 155_000), false, false);
        assert_eq!(paths(&full), 5);
        // the context alone
        row["branch"] = Value::Null;
        assert_eq!(paths(&viewed(&row, false, false)), 1);
    }

    #[test]
    fn the_context_bar_fills_with_the_share_used_in_its_tone() {
        for (used, share, tone) in [
            (100_000, 0.4, "dim"),
            (190_000, 0.76, "warning"),
            (240_000, 0.96, "critical"),
            // past the ceiling: full, not over
            (300_000, 1.0, "critical"),
        ] {
            let c = viewed(&context_row("branch main", used), false, false);
            let tone = col(look("dark").argb(tone));
            let fill = c
                .prims
                .iter()
                .find(|p| p.kind == 2 && p.fill == tone)
                .unwrap_or_else(|| panic!("no bar at {used}"));
            // its box is the shape's and a unit of margin each side
            let wide = f64::from(fill.w) - META_BAR_W * share;
            assert!((0.0..=4.0).contains(&wide), "{used}: {}", fill.w);
            assert_eq!(text_of(&c, &format!("{}k /", used / 1000)).fill, tone);
        }
    }

    /// Character view says the context in memory cells under the branch, the
    /// used ones in the share's tone to the nearest cell, and no mark for
    /// "context": only a figure with no ceiling has one. Its marks are the
    /// solid ones, filled with no stroke.
    #[test]
    fn character_views_context_is_memory_cells_under_the_branch() {
        let paths =
            |c: &Card| -> Vec<Prim> { c.prims.iter().filter(|p| p.kind == 2).cloned().collect() };
        // a mark is filled with no stroke, and wider than a cell
        let marks = |c: &Card| {
            paths(c)
                .iter()
                .filter(|p| p.stroke.alpha() == 0 && f64::from(p.w) > 9.0)
                .count()
        };
        let (dim, track) = (
            col(look("dark").argb("dim")),
            col(look("dark").argb("track")),
        );
        // a cell is the small path: every mark is wider than it. Over the
        // tasks line, which has cells of its own
        let cells = |c: &Card, ink: slint::Color| {
            let tasks = text_of(c, "Write the card").y;
            paths(c)
                .iter()
                .filter(|p| p.fill == ink && f64::from(p.w) <= 9.0 && p.y < tasks)
                .count()
        };
        for (used, lit, tone) in [
            (110_000, 9, "dim"),
            (190_000, 15, "warning"),
            (240_000, 19, "critical"),
            (300_000, 20, "critical"),
        ] {
            let c = viewed(&context_row("branch main", used), true, true);
            let tone = col(look("dark").argb(tone));
            assert_eq!(cells(&c, tone), lit, "{used}");
            assert_eq!(cells(&c, track), META_CELLS - lit, "{used}");
            // the branch's and compact marks, and none for the context
            assert_eq!(marks(&c), 2, "{used}");
        }
        let mut row = context_row("branch main", 110_000);
        let c = viewed(&row, true, true);
        let figures = text_of(&c, "110k /");
        assert!(figures.y > text_of(&c, "main").y, "under the branch");
        assert_eq!(figures.fill, dim);
        // no ceiling: no cells, and the context's mark before the figure
        row["ctx"] = json!({ "used": 110_000, "ceiling": null, "compacts": false });
        let c = viewed(&row, true, true);
        assert_eq!(marks(&c), 2, "the branch's mark and the context's");
        assert_eq!(cells(&c, track), 0, "no cells");
        assert!(text_of(&c, "110k").y > text_of(&c, "main").y);
    }

    #[test]
    fn the_marks_lines_take_the_click_and_the_tooltip_in_the_panel_alone() {
        let row = context_row("branch main", 155_000);
        let hits = |c: &Card| -> Vec<String> {
            c.prims
                .iter()
                .filter(|p| p.kind == 3 && p.id.starts_with("meta:"))
                .map(|p| p.id.to_string())
                .collect()
        };
        assert_eq!(hits(&viewed(&row, false, false)), [META_BRANCH, META_CTX]);
        // open, the tasks cells say theirs too
        assert_eq!(
            hits(&viewed(&row, false, true)),
            [META_BRANCH, META_CTX, "meta:say:TASKS 2 of 5"]
        );
        assert!(hits(&viewed(&row, true, true)).is_empty());
        // over the card's own hit, which would take the pointer from them
        let c = viewed(&row, false, false);
        let mut prims = c.prims.clone();
        prims.push(scene::hit("card", 0.0, 0.0, 1.0, 1.0, 0.0, scene::HAND, 0));
        folds_last(&mut prims);
        let at = |id: &str| prims.iter().position(|p| p.id.as_str() == id).unwrap();
        assert!(at(META_BRANCH) > at("card") && at(META_CTX) > at("card"));
    }

    #[test]
    fn a_chats_card_says_its_mode_by_its_branch_and_red_where_nothing_is_asked() {
        const FIGURES: &str = "155k / 250k";
        let moded = |mut row: Value, word: &str, loose: bool| {
            row["modeSaid"] = json!({ "word": word, "loose": loose });
            row
        };
        for name in ["dark", "light"] {
            let lk = look(name);
            let wall = |ms| utc(ms);
            let md = chat_model();
            let drawn = |row: &Value| {
                let mut inp = input(row, Some(&md), &wall);
                inp.look = lk;
                inp.open = true;
                build(&inp, &Fixed).unwrap()
            };
            // alone, with neither branch nor context
            let c = drawn(&moded(chat_row(), "Plan", false));
            assert_eq!(text_of(&c, "Plan").fill, col(lk.argb("dim")), "{name}");
            assert_eq!(text_of(&c, "Plan").x, text_of(&c, "Fix").x);
            // beside the branch, the context under both
            let c = drawn(&moded(context_row("branch main", 155_000), "Bypass", true));
            let (b, m) = (text_of(&c, "main"), text_of(&c, "Bypass"));
            assert_eq!(b.y, m.y);
            let gap = f64::from(m.x - b.x) - width(&Fixed, "main", Font::new(11.0));
            assert!((gap - META_APART).abs() < 0.5, "{gap}");
            assert_eq!(m.fill, col(lk.argb("critical")), "{name}");
            assert!(text_of(&c, "155k").y > m.y);
            // beside a branch as wide as the card there is no room: only the
            // branch is cut, and each has a line
            let long = context_row(&format!("branch {}", "x".repeat(200)), 155_000);
            let c = drawn(&moded(long, "Accept edits", false));
            assert!(text_of(&c, "xx").text.ends_with('\u{2026}'));
            let m = text_of(&c, "Accept edits");
            assert_eq!(m.text.as_str(), "Accept edits");
            assert!(m.y > text_of(&c, "xx").y);
            assert_eq!(text_of(&c, "155k").text.as_str(), FIGURES);
            assert!(text_of(&c, "155k").y >= m.y);
        }
        // Panel view's shut card has the line too
        let row = moded(chat_row(), "Auto", false);
        for (hud, open) in [(false, false), (true, true)] {
            assert!(texts(&viewed(&row, hud, open)).iter().any(|x| x == "Auto"));
        }
    }

    /// `c`'s text prim that starts with `starts`.
    fn text_of<'a>(c: &'a Card, starts: &str) -> &'a Prim {
        c.prims
            .iter()
            .find(|p| p.kind == 1 && p.text.starts_with(starts))
            .unwrap_or_else(|| panic!("no text {starts}"))
    }

    #[test]
    fn both_views_draw_the_turns_as_bubbles_and_no_who_word() {
        let (row, md) = (chat_row(), chat_model());
        let wall = |ms| utc(ms);
        let lk = look("dark");
        let panel = build(&input(&row, Some(&md), &wall), &Fixed).unwrap();
        let mut inp = input(&row, Some(&md), &wall);
        inp.head = Some(quest_head());
        inp.look = crate::look::hud_card();
        let hud = build(&inp, &Fixed).unwrap();
        for (c, hud_view) in [(&panel, false), (&hud, true)] {
            // two messages, the two calls in a row as one chip and the call
            // at work, a bubble each: Claude's three (the call at work as
            // wide as its words and clock), yours one
            let (claude, yours) = if hud_view {
                (MSG_FILL, MSG_SENT_FILL)
            } else {
                (lk.argb("ghost"), lk.argb("select"))
            };
            let of = |fill: u32| {
                c.prims
                    .iter()
                    .filter(|p| p.kind == 2 && p.fill == col(fill))
                    .count()
            };
            assert_eq!((of(claude), of(yours)), (3, 1), "hud {hud_view}");
            // no word over the turns, no time before them
            for p in c.prims.iter().filter(|p| p.kind == 1) {
                assert!(
                    !p.text.starts_with("YOU") && !p.text.starts_with("CLAUDE"),
                    "{}",
                    p.text
                );
                // the chip's separators, the tasks' count and the clock of the
                // call at work are the only dots
                assert!(
                    !p.text.contains('\u{00B7}')
                        || p.text.starts_with("2 of")
                        || p.text.starts_with(" \u{00B7}")
                );
            }
        }
    }

    #[test]
    fn a_turns_time_stands_beside_its_bubble_on_its_foot() {
        let (row, md) = (chat_row(), chat_model());
        let wall = |ms| utc(ms);
        let c = build(&input(&row, Some(&md), &wall), &Fixed).unwrap();
        let bw = (INNER * MSG_W) as f32;
        let bubble = |sent: bool| {
            c.prims
                .iter()
                .find(|p| p.kind == 2 && f64::from(p.w) > 150.0 && (p.x > 10.0) == sent)
                .unwrap()
        };
        // a bubble's body foot: its text's and the padding under it
        let foot = |starts: &str| {
            let t = text_of(&c, starts);
            t.y + t.h + MSG_PAD_Y as f32
        };
        // Claude's, received at the left: its time right of it, on the
        // body's foot (not its tail's)
        let (claude, at) = (bubble(false), text_of(&c, "13:03"));
        assert_eq!(at.align, 0);
        assert!(at.x >= claude.x + bw - 1.0, "{} {}", at.x, claude.x);
        assert!(f64::from(at.x + at.w) <= INNER + 0.5);
        assert!((at.y + at.h - foot("The card")).abs() < 0.01);
        assert!(at.size < 12.0 && at.fill == col(look("dark").argb("faint")));
        // yours, sent at the right: its time left of it, right-aligned
        let (mine, at) = (bubble(true), text_of(&c, "13:02"));
        assert_eq!(at.align, 2);
        assert!(at.x + at.w <= mine.x + 0.5, "{} {}", at.x + at.w, mine.x);
        assert!((at.y + at.h - foot("Port")).abs() < 0.01);
        // a turn with no time gets none
        let mut none = chat_model();
        for u in none["Turns"].as_array_mut().unwrap() {
            u["At"] = json!("");
        }
        let c = build(&input(&row, Some(&none), &wall), &Fixed).unwrap();
        assert!(!texts(&c).iter().any(|t| t.starts_with("13:")));
    }

    #[test]
    fn a_time_too_wide_for_the_room_narrows_its_bubble() {
        let (row, wall) = (chat_row(), |ms| utc(ms));
        let mut md = chat_model();
        // a weekday and a time, wider than the room MSG_W leaves
        for u in md["Turns"].as_array_mut().unwrap() {
            if u["Who"] != "CALL" {
                u["At"] = json!("Tue 14:05");
            }
        }
        let c = build(&input(&row, Some(&md), &wall), &Fixed).unwrap();
        let wt = f64::from(text_of(&c, "Tue 14:05").w);
        assert!(wt > INNER * (1.0 - MSG_W) - MSG_TIME_GAP);
        for (starts, sent) in [("The card", false), ("Port", true)] {
            let at = c
                .prims
                .iter()
                .find(|p| p.kind == 1 && p.text == "Tue 14:05" && (p.x > 10.0) != sent)
                .unwrap();
            let bubble = c
                .prims
                .iter()
                .find(|p| p.kind == 2 && f64::from(p.w) > 150.0 && (p.x > 10.0) == sent)
                .unwrap();
            // the whole time inside the card, clear of its bubble
            assert!(at.x >= 0.0 && f64::from(at.x + at.w) <= INNER + 0.5);
            if sent {
                assert!(at.x + at.w <= bubble.x + 0.5, "{starts}");
            } else {
                assert!(at.x >= bubble.x + bubble.w - 1.0, "{starts}");
            }
            // and its width was enough for the words
            assert!(f64::from(at.w) >= 45.0, "{starts}");
        }
    }

    #[test]
    fn the_calls_stand_in_the_stream_in_time_order_and_the_state_at_its_foot() {
        let row = chat_row();
        let wall = |ms| utc(ms);
        let mut md = chat_model();
        // a call between the prompt and the reply, one after it
        md["Turns"] = json!([
            { "Who": "YOU", "At": "13:02", "Text": "Port the hover card." },
            { "Who": "CALL", "At": "13:02", "Tool": "Read", "What": "src/main.rs" },
            { "Who": "CLAUDE", "At": "13:03", "Text": "The card is in card.rs." },
            { "Who": "CALL", "At": "13:04", "Tool": "Edit", "What": "src/card.rs" }]);
        for hud in [false, true] {
            let mut inp = input(&row, Some(&md), &wall);
            if hud {
                inp.head = Some(quest_head());
                inp.look = crate::look::hud_card();
            }
            let c = build(&inp, &Fixed).unwrap();
            let y = |starts: &str| text_of(&c, starts).y;
            assert!(y("Port") < y("Read"), "hud {hud}");
            assert!(y("Read") < y("The card"), "hud {hud}");
            assert!(y("The card") < y("Edit"), "hud {hud}");
            // the call at work last, its clock on its line
            assert!(y("Edit") < y("Bash"), "hud {hud}");
            let (bash, clock) = (text_of(&c, "Bash"), text_of(&c, " \u{B7} 1:05"));
            assert!(clock.x > bash.x);
            assert!((bash.y + bash.h - clock.y - clock.h).abs() < 4.0);
            // a call is small: its font 11, its tool bold
            let (read, arg) = (text_of(&c, "Read"), text_of(&c, "  src/main.rs"));
            assert_eq!((read.size, arg.size), (11.0, 11.0));
            assert!(read.weight > arg.weight);
            // the call's bubble is no wider than its words
            let fill = col(if hud {
                MSG_FILL
            } else {
                look("dark").argb("ghost")
            });
            let call = c
                .prims
                .iter()
                .find(|p| p.kind == 2 && p.fill == fill && f64::from(p.w) < 150.0)
                .unwrap();
            assert!(call.x < 1.0);
        }
        // a state with no call is one small faint line at the foot, under the
        // last turn, its word and what it says
        let mut done = md.clone();
        done["Label"] = json!("FINISHED");
        done["Tone"] = json!("idle");
        done["Tool"] = json!("");
        done["What"] = json!("");
        done["At"] = json!("13:05");
        let c = build(&input(&row, Some(&done), &wall), &Fixed).unwrap();
        let (word, when) = (text_of(&c, "FINISHED"), text_of(&c, "13:05"));
        assert!(word.y >= text_of(&c, "Edit").y + text_of(&c, "Edit").h);
        assert_eq!(when.fill, col(look("dark").argb("faint")));
        assert_eq!((word.size, when.size), (10.0, 11.0));
        assert!(!texts(&c).contains(&"\u{25B6} ".to_string()));
        // and a card with no state to say ends on its last turn, the same
        // TALK_VIEW tall
        done["Label"] = json!("");
        done["At"] = json!("");
        let bare = build(&input(&row, Some(&done), &wall), &Fixed).unwrap();
        assert!(!texts(&bare).iter().any(|t| t.starts_with("FINISHED")));
        assert_eq!(bare.height, c.height);
        // a stream shorter than the view stands at its top, the empty room
        // under it: the first turn is where it is with one turn or four
        let mut one = done.clone();
        one["Turns"] = json!([{ "Who": "YOU", "At": "13:02", "Text": "Port the hover card." }]);
        let lone = build(&input(&row, Some(&one), &wall), &Fixed).unwrap();
        assert_eq!(text_of(&lone, "Port").y, text_of(&bare, "Port").y);
        assert_eq!(lone.height, bare.height);
        let foot = text_of(&bare, "Edit");
        assert!(f64::from(foot.y + foot.h) < bare.height - TALK_VIEW / 2.0);
    }

    /// At work with no call going, the same bubble says so, with the time the
    /// chat has been at it and the row's own words if it has any; a call's
    /// long words are cut, never its clock. A wait keeps its word.
    #[test]
    fn a_chat_at_work_says_so_in_a_bubble_between_calls_too() {
        let row = chat_row();
        let wall = |ms| utc(ms);
        let mut md = chat_model();
        md["Tool"] = json!("");
        md["What"] = json!("working");
        md["From"] = Value::Null;
        let foot = |md: &Value| {
            let c = build(&input(&row, Some(md), &wall), &Fixed).unwrap();
            let t = texts(&c);
            let at = t.iter().position(|x| x == "\u{25B6} ").expect("the mark");
            t[at..].to_vec()
        };
        assert_eq!(foot(&md), ["\u{25B6} ", "Working", " \u{B7} 1:05"]);
        md["What"] = json!("compacting");
        assert_eq!(
            foot(&md),
            ["\u{25B6} ", "Working", "  compacting", " \u{B7} 1:05"]
        );
        let mut long = chat_model();
        long["What"] = json!("w".repeat(200));
        let c = build(&input(&row, Some(&long), &wall), &Fixed).unwrap();
        let (words, clock) = (text_of(&c, "  www"), text_of(&c, " \u{B7} 1:05"));
        assert!(
            words.x + words.w <= clock.x + 0.01,
            "cut short of the clock"
        );
        assert!(f64::from(clock.x + clock.w) <= INNER);
        let mut waits = chat_model();
        waits["Tone"] = json!("waiting");
        waits["Label"] = json!("WAITS");
        waits["Tool"] = json!("Allow Bash");
        let t = texts(&build(&input(&row, Some(&waits), &wall), &Fixed).unwrap());
        assert!(t.contains(&"WAITS  ".to_string()) && t.contains(&"1:05".to_string()));
        assert!(!t.contains(&"\u{25B6} ".to_string()));
    }

    #[test]
    fn many_calls_keep_the_view_at_its_height_and_never_hide_the_foot() {
        let row = chat_row();
        let wall = |ms| utc(ms);
        let mut md = chat_model();
        let mut turns = vec![
            json!({ "Who": "YOU", "At": "13:00", "Text": "old" }),
            json!({ "Who": "CLAUDE", "At": "13:01", "Text": "older still" }),
            json!({ "Who": "YOU", "At": "13:02", "Text": "Port the hover card." }),
        ];
        for i in 0..30 {
            turns.push(
                json!({ "Who": "CALL", "At": "13:03", "Tool": format!("Call{i}"), "What": "x", "Id": format!("c{i}") }),
            );
        }
        turns.push(json!({ "Who": "CLAUDE", "At": "13:04", "Text": "Done." }));
        md["Turns"] = Value::Array(turns);
        // the run of 30 opened out, by its first call's id
        let open = vec!["c0".to_string()];
        let mut inp = input(&row, Some(&md), &wall);
        inp.open_runs = &open;
        let c = build(&inp, &Fixed).unwrap();
        let t = c.talk.expect("30 calls and 4 turns scroll");
        // the turns with their 30 calls are more than the view
        let (first, last) = (text_of(&c, "Call0"), text_of(&c, "Bash"));
        assert!(f64::from(last.y + last.h - first.y) > TALK_VIEW);
        assert_eq!(t.view, idle_view());
        // opened at the foot: the call at work is in view, the oldest is not
        let seen = |p: &Prim| !p.boxed || (p.bh > 0.0 && p.y < p.by + p.bh && p.y + p.h > p.by);
        let at_foot = face(&c, inp.look, 1.0, false, 30.0).0;
        let find = |s: &str| {
            at_foot
                .iter()
                .find(|p| p.kind == 1 && p.text.starts_with(s))
                .unwrap()
        };
        assert!(seen(find("Bash")) && seen(find("Done.")));
        assert!(!seen(find("old")) && !seen(find("Call0")));
        // scrolled back all the way, the oldest shows and the foot not
        inp.scroll = t.max;
        let back = build(&inp, &Fixed).unwrap();
        let at_top = face(&back, inp.look, 1.0, false, 30.0).0;
        let find = |s: &str| {
            at_top
                .iter()
                .find(|p| p.kind == 1 && p.text.starts_with(s))
                .unwrap()
        };
        assert!(seen(find("old")) && !seen(find("Bash")));
        assert_eq!(back.height, c.height);
        // two messages and a few calls fit and take no scroll
        let fits = build(&input(&row, Some(&chat_model()), &wall), &Fixed).unwrap();
        assert_eq!(fits.talk, None);
    }

    fn call_turn(id: &str, tool: &str, what: &str, label: &str) -> Value {
        json!({ "Who": "CALL", "At": "13:03", "Tool": tool, "What": what, "Label": label, "Id": id })
    }

    /// chat_model with a prompt, `calls` and a reply as its stream, and no
    /// call at work.
    fn calls_model(calls: Vec<Value>) -> Value {
        let mut md = chat_model();
        md["Tool"] = json!("");
        md["What"] = json!("");
        let mut turns = vec![json!({ "Who": "YOU", "At": "13:02", "Text": "Go." })];
        turns.extend(calls);
        turns.push(json!({ "Who": "CLAUDE", "At": "13:05", "Text": "Done." }));
        md["Turns"] = Value::Array(turns);
        md
    }

    fn folds(c: &Card) -> Vec<&Prim> {
        c.prims
            .iter()
            .filter(|p| p.kind == 3 && p.id.starts_with("fold:"))
            .collect()
    }

    fn four_calls() -> Vec<Value> {
        vec![
            call_turn(
                "b1",
                "Bash",
                "cargo test -j 2 --manifest-path x",
                "Run the tests",
            ),
            call_turn("e1", "Edit", "src/card.rs", "card.rs"),
            call_turn("b2", "Bash", "git status", "git status"),
            call_turn("r1", "Read", "src/main.rs", "main.rs"),
        ]
    }

    #[test]
    fn a_run_of_calls_folds_to_one_chip_with_the_count_of_each_tool() {
        let (row, wall) = (chat_row(), |ms| utc(ms));
        let md = calls_model(four_calls());
        for hud in [false, true] {
            let mut inp = input(&row, Some(&md), &wall);
            if hud {
                inp.head = Some(quest_head());
                inp.look = crate::look::hud_card();
            }
            let c = build(&inp, &Fixed).unwrap();
            let words = texts(&c);
            // "▸ 4 calls · Bash ×2 · Edit · Read": the tools in the order
            // first seen, a count only past one
            let has = |w: &str| words.iter().any(|t| t == w);
            // (Character view's mark is drawn, not a letter)
            assert!(
                has("\u{25B8} ") != hud && has("4 calls"),
                "hud {hud}: {words:?}"
            );
            assert!(has("Bash") && has(" \u{D7}2") && has("Edit") && has("Read"));
            assert!(!has(" \u{D7}1"), "a count only past one");
            let tool = |w: &str| text_of(&c, w);
            assert!(tool("Bash").x < tool("Edit").x && tool("Edit").x < tool("Read").x);
            assert!(tool("Bash").weight > tool("4 calls").weight, "tools bold");
            // none of the calls' own words: it is folded
            assert!(!words.iter().any(|t| t.contains("Run the tests")));
            let label = |t: &String| t.starts_with("  ") && !t.trim().is_empty();
            assert!(!words.iter().any(label), "{words:?}");
            // one chip, one hit on it named by the run's first call
            let hits = folds(&c);
            assert_eq!(hits.len(), 1, "hud {hud}");
            assert_eq!(hits[0].id.as_str(), "fold:b1");
            assert_eq!(hits[0].x, 0.0);
            assert!(hits[0].w > 20.0 && f64::from(hits[0].h) > 10.0);
            let chip = tool("4 calls");
            assert!(hits[0].y <= chip.y && hits[0].y + hits[0].h >= chip.y + chip.h);
        }
    }

    #[test]
    fn a_run_whose_key_is_open_shows_its_calls_under_a_chip_that_says_so() {
        let (row, wall) = (chat_row(), |ms| utc(ms));
        let md = calls_model(four_calls());
        let folded = build(&input(&row, Some(&md), &wall), &Fixed).unwrap();
        let open = vec!["b1".to_string()];
        let mut inp = input(&row, Some(&md), &wall);
        inp.open_runs = &open;
        let c = build(&inp, &Fixed).unwrap();
        let words = texts(&c);
        assert!(words.contains(&"\u{25BE} ".to_string()) && words.contains(&"4 calls".to_string()));
        assert!(!words.contains(&"\u{25B8} ".to_string()));
        // each call its tool and its label, in order, under the chip
        let ys: Vec<f32> = ["  Run the tests", "  card.rs", "  git status", "  main.rs"]
            .iter()
            .map(|w| text_of(&c, w).y)
            .collect();
        assert!(ys.windows(2).all(|w| w[0] < w[1]), "{ys:?}");
        assert!(text_of(&c, "4 calls").y < ys[0]);
        // the chip is still the one hit, so a click folds it again
        let hits = folds(&c);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id.as_str(), "fold:b1");
        // another run's key opens nothing
        let other = vec!["zz".to_string()];
        inp.open_runs = &other;
        assert_eq!(texts(&build(&inp, &Fixed).unwrap()), texts(&folded));
    }

    #[test]
    fn a_call_alone_is_a_small_bubble_with_its_label_and_no_chip() {
        let (row, wall) = (chat_row(), |ms| utc(ms));
        for hud in [false, true] {
            let mut md = calls_model(vec![call_turn(
                "e1",
                "Edit",
                "src/card.rs",
                "Make the chip",
            )]);
            let draw = |md: &Value| {
                let mut inp = input(&row, Some(md), &wall);
                if hud {
                    inp.head = Some(quest_head());
                    inp.look = crate::look::hud_card();
                }
                texts(&build(&inp, &Fixed).unwrap())
            };
            let words = draw(&md);
            assert!(words.contains(&"  Make the chip".to_string()), "{words:?}");
            assert!(!words.iter().any(|t| t.contains("src/card.rs")));
            assert!(!words.iter().any(|t| t.contains("calls")));
            // no label: what it works on, as before
            md["Turns"][1]["Label"] = json!("");
            assert!(draw(&md).contains(&"  src/card.rs".to_string()));
            // a model with no Label at all (the PowerShell host's) the same
            md["Turns"][1].as_object_mut().unwrap().remove("Label");
            assert!(draw(&md).contains(&"  src/card.rs".to_string()));
        }
    }

    /// The call at work at the foot says its label too; a model with no
    /// Call (a wait to allow one, the PowerShell host's) its words.
    #[test]
    fn the_call_at_work_at_the_foot_says_its_label() {
        let (row, wall) = (chat_row(), |ms| utc(ms));
        for hud in [false, true] {
            let mut md = chat_model();
            md["Call"] = json!("Run the tests");
            let draw = |md: &Value| {
                let mut inp = input(&row, Some(md), &wall);
                if hud {
                    inp.head = Some(quest_head());
                    inp.look = crate::look::hud_card();
                }
                texts(&build(&inp, &Fixed).unwrap())
            };
            let words = draw(&md);
            assert!(words.contains(&"  Run the tests".to_string()), "{words:?}");
            assert!(!words.iter().any(|t| t.contains("cargo test -j 2")));
            md.as_object_mut().unwrap().remove("Call");
            assert!(draw(&md).contains(&"  cargo test -j 2".to_string()));
        }
    }

    #[test]
    fn a_run_with_no_id_is_keyed_by_its_time_and_place_and_two_runs_are_two_chips() {
        let (row, wall) = (chat_row(), |ms| utc(ms));
        let mut md = calls_model(vec![
            call_turn("", "Read", "a", ""),
            call_turn("", "Read", "b", ""),
        ]);
        let c = build(&input(&row, Some(&md), &wall), &Fixed).unwrap();
        // the run starts at turn 1, at 13:03
        assert_eq!(folds(&c)[0].id.as_str(), "fold:13:031");
        // a reply between two runs of two
        let t = md["Turns"].as_array_mut().unwrap();
        t.insert(
            3,
            json!({ "Who": "CLAUDE", "At": "13:04", "Text": "Between." }),
        );
        t.insert(4, call_turn("x1", "Bash", "a", ""));
        t.insert(5, call_turn("x2", "Bash", "b", ""));
        let c = build(&input(&row, Some(&md), &wall), &Fixed).unwrap();
        let ids: Vec<&str> = folds(&c).iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["fold:13:031", "fold:x1"]);
    }

    #[test]
    fn a_fold_hit_moves_with_the_talk_and_is_cut_when_scrolled_out() {
        let (row, wall) = (chat_row(), |ms| utc(ms));
        let mut md = talk_model();
        let turns = md["Turns"].as_array_mut().unwrap();
        turns.insert(0, call_turn("f1", "Read", "a", ""));
        turns.insert(1, call_turn("f2", "Read", "b", ""));
        let mut inp = input(&row, Some(&md), &wall);
        let c = build(&inp, &Fixed).unwrap();
        let t = c.talk.expect("ten long turns scroll");
        let seen = |p: &Prim| !p.boxed || (p.bh > 0.0 && p.y < p.by + p.bh && p.y + p.h > p.by);
        let lk = inp.look;
        let hit_of = |c: &Card| {
            let ps = face(c, lk, 1.0, false, 30.0).0;
            let h = ps
                .iter()
                .find(|p| p.kind == 3 && p.id.as_str() == "fold:f1")
                .expect("its hit")
                .clone();
            (seen(&h), h.y)
        };
        let (at_foot, y_foot) = hit_of(&c);
        assert!(!at_foot, "the oldest run is scrolled out at the foot");
        inp.scroll = t.max;
        let back = build(&inp, &Fixed).unwrap();
        let (at_top, y_top) = hit_of(&back);
        assert!(at_top, "and in view when scrolled back to it");
        assert!(y_top > y_foot, "the hit moved with the talk");
    }

    /// chat_model with ten turns, five of yours and five of Claude's, each
    /// numbered.
    fn talk_model() -> Value {
        let mut md = chat_model();
        md["Turns"] = Value::Array(
            (1..=10)
                .map(|i| {
                    let you = i % 2 == 1;
                    json!({ "Who": if you { "YOU" } else { "CLAUDE" }, "At": format!("13:{i:02}"),
                        "Text": format!("Turn {i}: the card should hold more of the talk than the newest prompt and its reply.") })
                })
                .collect(),
        );
        md
    }

    /// The talk's text prims of `prims` (face's or face_hud's), each with
    /// whether any of it is in view: (turn's number, seen).
    fn talk_seen(prims: &[Prim]) -> Vec<(u32, bool)> {
        prims
            .iter()
            .filter(|p| p.kind == 1 && p.text.starts_with("Turn "))
            .map(|p| {
                let n = p.text[5..p.text.find(':').unwrap()].parse().unwrap();
                let seen = !p.boxed || (p.bh > 0.0 && p.y < p.by + p.bh && p.y + p.h > p.by);
                (n, seen)
            })
            .collect()
    }

    #[test]
    fn a_long_talk_opens_on_the_newest_and_scrolls_back() {
        let row = chat_row();
        let md = talk_model();
        let wall = |ms| utc(ms);
        let mut inp = input(&row, Some(&md), &wall);
        let c = build(&inp, &Fixed).unwrap();
        let t = c.talk.expect("ten turns scroll");
        assert!(t.max > 0.0);
        let at_foot = talk_seen(&face(&c, inp.look, 1.0, false, 30.0).0);
        assert_eq!(at_foot.len(), 10, "every turn is laid out");
        assert!(
            at_foot[9].1 && !at_foot[0].1,
            "the newest in view, the oldest not"
        );
        // scrolled all the way back, the oldest shows and the newest not;
        // past the end is the end
        inp.scroll = t.max;
        let back = build(&inp, &Fixed).unwrap();
        let seen = talk_seen(&face(&back, inp.look, 1.0, false, 30.0).0);
        assert!(seen[0].1 && !seen[9].1);
        inp.scroll = t.max + 500.0;
        let past = build(&inp, &Fixed).unwrap();
        assert_eq!(talk_seen(&face(&past, inp.look, 1.0, false, 30.0).0), seen);
        // the card is no taller for it: the view is a short talk's
        assert_eq!(c.height, back.height);
        assert_eq!(t.view, idle_view());
        inp.scroll = 0.0;
        let short = chat_model();
        let mut few = input(&row, Some(&short), &wall);
        few.scroll = 40.0;
        let fits = build(&few, &Fixed).unwrap();
        assert_eq!(fits.talk, None, "two turns fit, and take no scroll");
    }

    /// Fixed metrics that honour a line break: each line of the text its
    /// own run of Fixed's, an empty one a line's height.
    struct Lined;

    impl Measure for Lined {
        fn size(&self, s: &str, font: Font, wrap: Option<f64>, _lines: i32) -> (f64, f64) {
            s.split('\n').fold((0.0, 0.0), |(w, h), seg| {
                let (sw, sh) = Fixed.size(seg, font, wrap, 0);
                (f64::max(w, sw), h + sh)
            })
        }
    }

    #[test]
    fn a_bubble_with_blank_lines_draws_them_and_the_talks_max_grows_with_it() {
        let row = chat_row();
        let wall = |ms| utc(ms);
        let talk_of = |reply: &str| {
            let mut md = chat_model();
            md["Turns"] = json!([
                { "Who": "YOU", "At": "13:00", "Text": "Say it." },
                { "Who": "CLAUDE", "At": "13:01", "Text": reply },
                { "Who": "CLAUDE", "At": "13:02", "Text": reply },
                { "Who": "CLAUDE", "At": "13:03", "Text": reply },
                { "Who": "CLAUDE", "At": "13:04", "Text": reply }]);
            let inp = input(&row, Some(&md), &wall);
            build(&inp, &Lined).unwrap()
        };
        let flat = talk_of("first second third");
        let spaced = talk_of("first\n\nsecond\n\nthird");
        // the bubble is as tall as its five lines, none of them cut
        let (one, five) = (text_of(&flat, "first"), text_of(&spaced, "first"));
        assert_eq!(one.lines, 0);
        assert_eq!(five.lines, 0);
        assert_eq!(five.h, one.h * 5.0);
        assert!(five.text.contains("\n\n"), "the blank lines are drawn");
        // four of them are more than the view: the talk scrolls, where the
        // flat ones fit
        assert_eq!(flat.talk, None);
        let t = spaced.talk.expect("four bubbles of five lines scroll");
        assert!(t.max > 0.0 && t.view == idle_view());
    }

    /// A chat model whose talk has a compaction's note between two messages.
    fn noted_model(at: &str) -> Value {
        let mut md = chat_model();
        md["Turns"] = json!([
            { "Who": "YOU", "At": "13:00", "Text": "Before it." },
            { "Who": "NOTE", "At": at, "Text": "Conversation compacted" },
            { "Who": "CLAUDE", "At": "13:03", "Text": "After it." }]);
        md
    }

    /// The 1-high rules of `prims` that lie on `note`'s line, left to right.
    fn rules_on<'a>(prims: &'a [Prim], note: &Prim) -> Vec<&'a Prim> {
        let mut r: Vec<&Prim> = prims
            .iter()
            .filter(|p| p.kind == 0 && p.h == 1.0 && p.y >= note.y && p.y <= note.y + note.h)
            .collect();
        r.sort_by(|a, b| a.x.total_cmp(&b.x));
        r
    }

    #[test]
    fn a_compaction_note_stands_centred_in_the_talk_in_both_views() {
        let row = chat_row();
        let wall = |ms| utc(ms);
        let md = noted_model("13:02");
        let words = "Conversation compacted \u{b7} 13:02";
        let w = width(&Fixed, words, Font::new(10.0)).ceil();
        let side = (INNER - w) / 2.0 - 6.0;
        // Panel view: centred, faint, small; a faint rule each side
        let inp = input(&row, Some(&md), &wall);
        let c = build(&inp, &Fixed).unwrap();
        let note = text_of(&c, "Conversation compacted");
        assert_eq!(note.text.as_str(), words);
        assert_eq!(
            (note.align, note.size, note.x, note.w),
            (1, 10.0, 0.0, INNER as f32)
        );
        assert_eq!(
            note.fill,
            slint::Color::from_argb_encoded(inp.look.argb("faint"))
        );
        let rules = rules_on(&c.prims, note);
        assert_eq!(rules.len(), 2, "a rule each side");
        assert_eq!(rules[0].x, 0.0);
        assert_eq!(f64::from(rules[0].w), side);
        assert_eq!(f64::from(rules[1].x + rules[1].w), INNER);
        assert_eq!(f64::from(rules[1].w), side);
        assert_eq!(
            rules[0].fill,
            slint::Color::from_argb_encoded(alpha(inp.look.argb("faint"), 0.4))
        );
        // between its neighbours, in the order said, and no bubble of its own
        let order: Vec<_> = texts(&c)
            .into_iter()
            .filter(|t| {
                ["Before", "Conversation", "After"]
                    .iter()
                    .any(|k| t.starts_with(k))
            })
            .collect();
        assert_eq!(order, ["Before it.", words, "After it."]);
        // no time: the words alone
        let md = noted_model("");
        let c = build(&input(&row, Some(&md), &wall), &Fixed).unwrap();
        assert_eq!(
            text_of(&c, "Conversation").text.as_str(),
            "Conversation compacted"
        );
        // Character view: a red-dim rule, the card's faint words
        let md = noted_model("13:02");
        let mut inp = input(&row, Some(&md), &wall);
        inp.head = Some(quest_head());
        inp.look = crate::look::hud_card();
        let c = build(&inp, &Fixed).unwrap();
        let note = text_of(&c, "Conversation compacted");
        assert_eq!((note.align, note.size), (1, 10.0));
        assert_eq!(
            note.fill,
            slint::Color::from_argb_encoded(inp.look.argb("faint"))
        );
        let rules = rules_on(&c.prims, note);
        assert_eq!(rules.len(), 2);
        assert_eq!(
            rules[0].fill,
            slint::Color::from_argb_encoded(alpha(QUEST_DIM, 0.6))
        );
        // words wider than the room leave no rule
        let mut long = noted_model("13:02");
        long["Turns"][1]["Text"] = json!("Conversation compacted ".repeat(12));
        let c = build(&input(&row, Some(&long), &wall), &Fixed).unwrap();
        let note = text_of(&c, "Conversation compacted Conversation");
        assert!(rules_on(&c.prims, note).is_empty());
    }

    #[test]
    fn the_talks_top_line_says_loading_failed_or_the_start() {
        let row = chat_row();
        let wall = |ms| utc(ms);
        let md = chat_model();
        let more = build(&input(&row, Some(&md), &wall), &Fixed).unwrap();
        let top = |older: Older, view: bool| {
            let mut inp = input(&row, Some(&md), &wall);
            inp.older = older;
            if view {
                inp.head = Some(quest_head());
                inp.look = crate::look::hud_card();
            }
            build(&inp, &Fixed).unwrap()
        };
        // More: no line, and the prims as before it was
        assert!(
            !texts(&more)
                .iter()
                .any(|t| t.contains("earlier") || t.contains("Start of"))
        );
        for chara in [false, true] {
            let base = top(Older::More, chara);
            for (older, words) in [
                (Older::Loading, "Loading earlier messages\u{2026}"),
                (
                    Older::Failed,
                    "Could not read earlier messages - turn the wheel up to try again",
                ),
                (Older::Start, "Start of chat"),
            ] {
                let c = top(older, chara);
                let line = text_of(&c, words);
                assert_eq!(line.text.as_str(), words);
                assert_eq!((line.align, line.size, line.x), (1, 10.0, 0.0));
                assert_eq!(
                    line.fill,
                    slint::Color::from_argb_encoded(look_of(chara).argb("faint"))
                );
                // the talk's first line: over the first bubble's words
                let first = text_of(&c, "Port the hover card");
                assert!(line.y + line.h <= first.y, "{words} is over the talk");
                assert_eq!(
                    c.prims.len(),
                    base.prims.len() + 1,
                    "{words}: one prim more"
                );
            }
        }
    }

    fn look_of(chara: bool) -> &'static Look {
        if chara {
            crate::look::hud_card()
        } else {
            look("dark")
        }
    }

    #[test]
    fn character_views_talk_scrolls_too() {
        let row = chat_row();
        let md = talk_model();
        let wall = |ms| utc(ms);
        let mut inp = input(&row, Some(&md), &wall);
        inp.head = Some(quest_head());
        inp.look = crate::look::hud_card();
        let c = build(&inp, &Fixed).unwrap();
        assert!(c.talk.is_some());
        let seen = talk_seen(&at_rest(&c, &quest_head()));
        assert!(seen[9].1 && !seen[0].1);
        // a quest row's bare card drops its titles: the view comes up with
        // the talk
        inp.bare = true;
        let bare = build(&inp, &Fixed).unwrap();
        let seen = talk_seen(&at_rest(&bare, &quest_head()));
        assert!(seen[9].1 && !seen[0].1);
    }

    /// The button back to the newest of `prims`: its hit, and the path of
    /// its chevron (a 2-unit stroke in `ink`).
    fn jump_of(prims: &[Prim], ink: u32) -> (Vec<&Prim>, Vec<&Prim>) {
        let hits = prims
            .iter()
            .filter(|p| p.kind == 3 && p.id.as_str() == "talk:newest")
            .collect();
        let chevrons = prims
            .iter()
            .filter(|p| p.kind == 2 && (p.sw - 2.0).abs() < 1e-4 && p.stroke == col(ink))
            .collect();
        (hits, chevrons)
    }

    /// A talk scrolled back floats a button over its view's foot that goes
    /// back to the newest, in either view: not at the newest (or a hair
    /// off it), not for a talk that fits; it neither scrolls nor is cut,
    /// and its hit is after the card's own.
    #[test]
    fn a_talk_scrolled_back_floats_a_button_to_the_newest_in_either_view() {
        let row = chat_row();
        let wall = |ms| utc(ms);
        for hud in [false, true] {
            let md = talk_model();
            let mut inp = input(&row, Some(&md), &wall);
            if hud {
                inp.head = Some(quest_head());
                inp.look = crate::look::hud_card();
            }
            // cyan in Character view, the look's text in Panel view
            let ink = inp.look.argb("text");
            let draw = |inp: &In| {
                let c = build(inp, &Fixed).unwrap();
                let mut prims = if hud {
                    at_rest(&c, &quest_head())
                } else {
                    face(&c, inp.look, 1.0, false, 30.0).0
                };
                // the card's own hit under all, as App::card_target has it
                prims.insert(0, scene::hit("card", 0.0, 0.0, 300.0, 400.0, 0.0, 0, 0));
                folds_last(&mut prims);
                (c, prims)
            };
            let (c, prims) = draw(&inp);
            let t = c.talk.expect("ten turns scroll");
            let what = format!("hud {hud}");
            let (hits, chevrons) = jump_of(&prims, ink);
            assert!(
                hits.is_empty() && chevrons.is_empty(),
                "{what}: at the newest"
            );
            inp.scroll = 0.4;
            let (_, near) = draw(&inp);
            assert!(jump_of(&near, ink).0.is_empty(), "{what}: a hair back");
            // scrolled back: the button, drawn over the view's foot, left
            // of the bar
            inp.scroll = 40.0;
            let (_, prims) = draw(&inp);
            let (hits, chevrons) = jump_of(&prims, ink);
            assert_eq!(
                (hits.len(), chevrons.len()),
                (1, 1),
                "{what}: scrolled back"
            );
            let hit = hits[0].clone();
            assert!(
                (hit.w - 22.0).abs() < 1e-4 && (hit.h - 22.0).abs() < 1e-4,
                "{what}: 22 units across"
            );
            assert_eq!(
                hit.radius,
                if hud { 0.0 } else { 5.0 },
                "{what}: corner-cut or rounded square"
            );
            if hud {
                // its box a path, cut at two corners, edged red
                let x0 = hit.x;
                // (a path's box takes in its stroke: a unit out from the hit)
                assert!(
                    prims.iter().any(|p| p.kind == 2
                        && p.stroke == col(QUEST_RED)
                        && (p.sw - 1.0).abs() < 1e-4
                        && (p.x - x0).abs() <= 1.5),
                    "{what}: the cut box"
                );
            }
            assert!(
                (chevrons[0].cap, chevrons[0].join) == (1, 1),
                "{what}: round"
            );
            // the same place at any scroll, and whole (not cut) at the
            // furthest back: it is outside the talk's prims
            inp.scroll = t.max;
            let (_, far) = draw(&inp);
            let (far_hits, _) = jump_of(&far, ink);
            assert_eq!(far_hits.len(), 1, "{what}: at the oldest");
            assert_eq!(
                (far_hits[0].x, far_hits[0].y),
                (hit.x, hit.y),
                "{what}: held"
            );
            assert_eq!(
                (far_hits[0].w, far_hits[0].h),
                (hit.w, hit.h),
                "{what}: uncut"
            );
            // after the card's own hit, so it wins the pointer
            let at = |id: &str| {
                prims
                    .iter()
                    .position(|p| p.kind == 3 && p.id.as_str() == id)
            };
            assert!(
                at("talk:newest") > at("card"),
                "{what}: over the card's hit"
            );
            // a talk that fits has none to go back in
            let short = chat_model();
            let mut few = input(&row, Some(&short), &wall);
            few.scroll = 40.0;
            if hud {
                few.head = Some(quest_head());
                few.look = crate::look::hud_card();
            }
            let fits = build(&few, &Fixed).unwrap();
            assert_eq!(fits.talk, None);
            assert!(
                !fits.prims.iter().any(|p| p.id.as_str() == "talk:newest"),
                "{what}: a talk that fits"
            );
        }
    }

    #[test]
    fn a_trimmed_line_cuts_the_run_that_runs_past_it() {
        let mut d = Draw::new(1.0);
        let f = Font::new(12.0);
        let runs = [run("abcd ", 0, f), run("efghijkl", 0, f), run("mn", 0, f)];
        // 30 + 6 for the first, the second at 36 given the 24 left
        let h = line(&mut d, &Fixed, &runs, f, 0.0, 0.0, 60.0);
        assert_eq!(h, 16.0);
        assert_eq!(d.prims.len(), 2);
        assert_eq!((d.prims[1].x, d.prims[1].w), (30.0, 30.0));
    }

    #[test]
    fn a_flow_breaks_after_a_space() {
        let mut d = Draw::new(1.0);
        let f = Font::new(12.0);
        let runs = [run("aa bb ", 0, f), run("cc", 0, f)];
        let h = flow(&mut d, &Fixed, &runs, f, 0.0, 0.0, 40.0);
        // "aa bb " is 36 with its spaces, "cc" goes to the next line
        assert_eq!(h, 32.0);
        let at: Vec<(String, f32, f32)> = d
            .prims
            .iter()
            .map(|p| (p.text.to_string(), p.x, p.y))
            .collect();
        assert_eq!(
            at,
            [
                ("aa bb ".to_string(), 0.0, 0.0),
                ("cc".to_string(), 0.0, 16.0)
            ]
        );
        assert_eq!(pieces(" \u{00B7} x  y"), [" ", "\u{00B7} ", "x  ", "y"]);
    }

    #[test]
    fn the_face_puts_the_body_by_its_tail() {
        let row = json!({ "key": "notice:m", "kind": "notice", "word": "W", "tone": "warn", "text": "t" });
        let wall = |ms| utc(ms);
        let c = build(&input(&row, None, &wall), &Fixed).unwrap();
        let lk = look("dark");
        let (left, _) = face(&c, lk, 1.0, true, 20.0);
        let (right, tip) = face(&c, lk, 1.0, false, 1.0);
        assert_eq!(left[0].kind, 2);
        assert_eq!(left[1].x, 12.0);
        assert_eq!(right[1].x, 19.0);
        // held off the corner: the radius and the tail's half
        assert_eq!(tip, 14.0);
        // a gauge's as any other
        let g = gauge(false);
        let u = build(&input(&g, None, &wall), &Fixed).unwrap();
        let (right, _) = face(&u, lk, 1.0, false, 20.0);
        assert_eq!((right[1].x, right[1].y), (19.0, 9.0 + 1.0));
    }

    #[test]
    fn a_hud_card_adds_its_label_icon_and_bar() {
        let wall = |ms| utc(ms);
        let row = json!({ "key": "notice:m", "kind": "notice", "word": "W", "tone": "warn", "text": "t" });
        let plain = build(&input(&row, None, &wall), &Fixed).unwrap();
        let mut inp = input(&row, None, &wall);
        inp.head = Some(head("ask", Glyph::Arrow, Some(0.5)));
        let c = build(&inp, &Fixed).unwrap();
        // the label over the body, the bar under it
        assert_eq!(c.height, plain.height + LABEL_H + 2.0 + BAR_GAP + BAR_H);
        assert_eq!(texts(&c), ["ASK", "W", "t"]);
        let face = face_hud(&c, look("dark"), inp.head.as_ref().unwrap(), 1.0, None);
        // the outline, the icon box, the arrow (the bar is rects); then
        // the body past the icon
        assert_eq!(face.iter().filter(|p| p.kind == 2).count(), 3);
        let word = face.iter().find(|p| p.text == "W").unwrap();
        assert_eq!(word.x, (PAD_X + ICON_COL) as f32);
        // a gauge's card has no tail either
        let g = gauge(false);
        let mut inp = input(&g, None, &wall);
        inp.gauge = BARS_CARD;
        inp.head = Some(head("usage", Glyph::Letters("CL".into()), None));
        let u = build(&inp, &Fixed).unwrap();
        assert!(u.usage);
        // with no title, the gauges alone: the grey line, the health bar,
        // the RAM
        inp.head = Some(head("", Glyph::Letters("CL".into()), None));
        let bare = build(&inp, &Fixed).unwrap();
        let gauges = (HP_LINE + HP_GAP + HP_H + HP_UNDER) * Gauge::CARD.k;
        assert!(bare.height >= PAD_TOP + gauges + RAM_ROW * Gauge::CARD.k + PAD_BOTTOM);
        // the title is the label and its gap over them
        assert_eq!(u.height, bare.height + LABEL_H + 2.0);
    }

    #[test]
    fn a_hud_card_without_timing_has_no_bar() {
        let wall = |ms| utc(ms);
        let row = json!({ "key": "notice:m", "kind": "notice", "word": "W", "tone": "warn", "text": "t" });
        let mut inp = input(&row, None, &wall);
        inp.head = Some(head("note", Glyph::Arrow, None));
        let c = build(&inp, &Fixed).unwrap();
        assert!(c.prims.iter().all(|p| p.kind != 2));
        let plain = build(&input(&row, None, &wall), &Fixed).unwrap();
        assert_eq!(c.height, plain.height + LABEL_H + 2.0);
    }

    #[test]
    fn the_ask_card_is_a_confirm_dialog_with_its_answers_under_it() {
        let wall = |ms| utc(ms);
        let row = json!({ "key": "ask", "kind": "ask", "word": "CONTINUE?", "tone": "cutoff", "count": 3,
            "text": "the limit was over\nOne" });
        let mut inp = input(&row, None, &wall);
        inp.head = Some(head("ASK", Glyph::Arrow, Some(0.5)));
        let c = build(&inp, &Fixed).unwrap();
        let dg = c.dialog.clone().unwrap();
        // the answers as the speech box words them, keys 1 and 2
        let keys: Vec<_> = dg
            .buttons
            .iter()
            .map(|b| (b.0.as_str(), b.1.as_str()))
            .collect();
        assert_eq!(keys, [("1", "CONTINUE 3"), ("2", "LEAVE THEM")]);
        assert!(dg.buttons.iter().all(|b| b.2 >= BTN_MIN));
        // under the frame: the gap and the answers
        assert_eq!(c.height, dg.frame_h + DLG_GAP + BTN_H);
        assert_eq!(c.lead, DLG_LEAD);
        // no label, as the game's; the words in its one red, the word a
        // question, every line in sentence case
        let lk = look("dark");
        let red = slint::Color::from_argb_encoded(lk.hud("hudDialogText"));
        assert_eq!(texts(&c), ["Continue?", "The limit was over", "One"]);
        assert!(c.prims.iter().all(|p| p.fill == red));
        let face = face_hud(&c, lk, inp.head.as_ref().unwrap(), 1.0, None);
        // the timer inside the frame's foot, under the picture box
        let timer = slint::Color::from_argb_encoded(lk.hud("hudTimer"));
        let fill = face.iter().find(|p| p.fill == timer).unwrap();
        assert!(f64::from(fill.y + fill.h) < dg.frame_h - PAD_BOTTOM + 0.5);
        assert!(f64::from(fill.y) > PAD_TOP + PIC_MIN);
        // the answers right-aligned to the frame, the last to its edge
        let plates: Vec<_> = face
            .iter()
            .filter(|p| p.kind == 2 && f64::from(p.y) > dg.frame_h)
            .collect();
        assert_eq!(plates.len(), 2);
        let last = plates[1];
        assert!((f64::from(last.x + last.w) - c.hud_width()).abs() <= 1.0);
        // untimed: no bar, the frame the shorter by its room
        inp.head = Some(head("ASK", Glyph::Arrow, None));
        let u = build(&inp, &Fixed).unwrap();
        let room = DLG_GAP + hud::TIMER_H * DLG_BAR_U;
        assert_eq!(u.dialog.unwrap().frame_h, dg.frame_h - room);
        // the panel's card (no head) stays the plain marker
        assert!(
            build(&input(&row, None, &wall), &Fixed)
                .unwrap()
                .dialog
                .is_none()
        );
    }

    /// The bars' width in the hover card: the body less the words' column.
    fn bars_w() -> f64 {
        INNER - (WORDS_COL + WORDS_GAP) * Gauge::CARD.k
    }

    /// The RAM's pips of a card: the paths a pip tall.
    fn pips(c: &Card) -> Vec<&Prim> {
        c.prims
            .iter()
            .filter(|p| {
                p.kind == 2
                    && (PIP_H * Gauge::CARD.k + 2.0..PIP_H * Gauge::CARD.k + 4.0)
                        .contains(&f64::from(p.h))
            })
            .collect()
    }

    /// `row`'s gauge card at NOW with `fx` on its bars.
    fn hud_gauge_fx(row: &Value, fx: &bars::Fx) -> Card {
        let wall = |ms| utc(ms);
        let mut inp = input(row, None, &wall);
        inp.head = Some(head("usage", Glyph::Letters("CL".into()), None));
        inp.look = crate::look::hud_card();
        inp.fx = Some(fx);
        inp.gauge = BARS_CARD;
        build(&inp, &Fixed).unwrap()
    }

    #[test]
    fn the_gauge_card_maps_health_ram_and_stamina_by_share_left() {
        let c = hud_gauge_card(&hud_gauge());
        let lk = crate::look::hud_card();
        let bw = bars_w();
        let rects: Vec<&Prim> = c.prims.iter().filter(|p| p.kind == 0).collect();
        // the grey line unlit across, then lit by the 5h window gone (its
        // reset an hour off, the week's a day: the 5h's comes first)
        assert!((f64::from(rects[0].w) - bw).abs() < 0.01);
        assert!((f64::from(rects[1].w) - bw * 0.8).abs() < 0.01);
        assert_eq!(rects[1].fill, col(lk.argb("exp")));
        // the health bar: the 5h share left (30% used)
        let health = lk.argb("health");
        let lit = c
            .prims
            .iter()
            .find(|p| p.kind == 2 && p.fill == col(health))
            .unwrap();
        // (a path's box is a pixel wider each side)
        assert!((f64::from(lit.w) - 2.0 - bw * 0.7).abs() <= 1.0);
        // the RAM: 80% of the week used, 8 of 36 pips lit, the rest red
        let pips = pips(&c);
        assert_eq!(pips.len(), PIPS);
        assert_eq!(
            pips.iter()
                .filter(|p| p.fill == col(lk.argb("ram")))
                .count(),
            8
        );
        assert_eq!(pips.iter().filter(|p| p.fill == col(health)).count(), 28);
        // the stamina: Fable's week, 60% left, a gold line over its track
        let gold = lk.argb("stamina");
        let stam = rects.iter().find(|p| p.fill == col(gold)).unwrap();
        assert!((f64::from(stam.w) - bw * 0.6).abs() < 0.01);
        assert!(rects.iter().any(|p| p.fill == col(alpha(gold, 0.2))));
        // a bar's words at its right, its share at the body's edge, the
        // words' middle at the bar's; and nothing else said
        let said = texts(&c);
        assert_eq!(
            said,
            [
                "USAGE",
                "resets at 09:53",
                "70%",
                "5H",
                "20%",
                "WEEK",
                "60%",
                "FABLE"
            ]
        );
        let row_of = |t: &str| {
            c.prims
                .iter()
                .find(|p| p.kind == 1 && p.text == t)
                .unwrap_or_else(|| panic!("no {t}"))
        };
        let right = |t: &str| f64::from(row_of(t).x + row_of(t).w);
        for t in ["resets at 09:53", "70%", "20%", "60%"] {
            assert!((right(t) - INNER).abs() < 0.01, "{t}");
        }
        for (label, pct) in [("5H", "70%"), ("WEEK", "20%"), ("FABLE", "60%")] {
            let (l, p) = (row_of(label), row_of(pct));
            assert!((l.y + l.h / 2.0 - p.y - p.h / 2.0).abs() < 0.01, "{label}");
            assert!(l.x + l.w < p.x, "{label} stands left of its share");
            assert!(f64::from(l.x) > bw, "{label} right of the bars");
        }
        let mid = |t: &str| row_of(t).y + row_of(t).h / 2.0;
        assert!(mid("5H") < mid("WEEK") && mid("WEEK") < mid("FABLE"));
        let top = LABEL_H + 2.0;
        let hy = top + (HP_LINE + HP_GAP) * Gauge::CARD.k;
        assert!((f64::from(mid("5H")) - hy - HP_H * Gauge::CARD.k / 2.0).abs() < 0.01);
    }

    #[test]
    fn a_level_up_floods_the_badge_and_darkens_its_letters() {
        let lk = crate::look::hud_card();
        let at = |t: i64| {
            let mut fx = bars::Fx::default();
            fx.levels.insert(
                "claude".into(),
                bars::Level {
                    to: None,
                    at: NOW - t,
                },
            );
            let c = hud_gauge_fx(&hud_gauge(), &fx);
            let head = head("usage", Glyph::Letters("CL".into()), None);
            face_hud(&c, lk, &head, 1.0, None)
        };
        let cyan = col(lk.argb("text"));
        let letters = |p: &[Prim]| {
            p.iter()
                .find(|p| p.kind == 1 && p.text == "CL")
                .unwrap()
                .clone()
        };
        // at rest, and gone by LEVEL_END: no flood, the letters teal
        for rest in [at(-1), at(bars::LEVEL_END)] {
            assert!(!rest.iter().any(|p| p.kind == 2 && p.fill == cyan));
            assert_eq!(letters(&rest).fill, col(lk.argb("ram")));
        }
        // the punch: the letters bigger
        assert!(letters(&at(100)).size > letters(&at(-1)).size);
        // the chevron: the letters out
        assert_eq!(letters(&at(500)).fill.alpha(), 0);
        // the flood: cyan, the letters dark on it
        let flood = at(3000);
        assert!(flood.iter().any(|p| p.kind == 2 && p.fill == cyan));
        assert_eq!(letters(&flood).fill, col(lk.argb("frame") | 0xFF00_0000));
    }

    #[test]
    fn the_grey_line_counts_to_the_5h_reset_while_one_is_ahead() {
        // the week resetting first changes nothing: the 5h's, on its scale
        let mut row = hud_gauge();
        row["usage"]["windows"][0]["resetsAt"] = json!(NOW + 4 * 3_600_000);
        row["usage"]["windows"][1]["resetsAt"] = json!(NOW + 1_800_000);
        let c = hud_gauge_card(&row);
        assert!(texts(&c).contains(&"resets at 12:53".to_string()));
        let lit = c.prims.iter().filter(|p| p.kind == 0).nth(1).unwrap();
        assert!((f64::from(lit.w) - bars_w() * 0.2).abs() < 0.01);
        // no reset to come: the line unlit, no words
        let mut row = hud_gauge();
        for w in row["usage"]["windows"].as_array_mut().unwrap() {
            w["resetsAt"] = json!(NOW - 1);
        }
        let c = hud_gauge_card(&row);
        assert!(!texts(&c).iter().any(|t| t.starts_with("resets")));
        let lk = crate::look::hud_card();
        assert!(c.prims.iter().all(|p| p.fill != col(lk.argb("exp"))));
    }

    #[test]
    fn an_idle_5h_has_no_grey_line_until_the_week_is_in_its_last_5h() {
        // the 5h begun by no use (no reset): the week days off is no line
        let mut row = hud_gauge();
        row["usage"]["windows"][0]["resetsAt"] = Value::Null;
        row["usage"]["windows"][1]["resetsAt"] = json!(NOW + 3 * 86_400_000);
        let c = hud_gauge_card(&row);
        assert!(!texts(&c).iter().any(|t| t.starts_with("resets")));
        let lk = crate::look::hud_card();
        assert!(c.prims.iter().all(|p| p.fill != col(lk.argb("exp"))));
        // the 5h window not there at all: the same, Claude having one
        row["usage"]["windows"].as_array_mut().unwrap().remove(0);
        assert!(
            !texts(&hud_gauge_card(&row))
                .iter()
                .any(|t| t.starts_with("resets"))
        );
        // the week 2 h off: its reset, 3/5 of the 5h scale gone
        row["usage"]["windows"][0]["resetsAt"] = json!(NOW + 2 * 3_600_000);
        let c = hud_gauge_card(&row);
        assert!(texts(&c).contains(&"resets at 10:53".to_string()));
        let lit = c.prims.iter().filter(|p| p.kind == 0).nth(1).unwrap();
        assert!((f64::from(lit.w) - bars_w() * 0.6).abs() < 0.01);
    }

    #[test]
    fn exp_line_counts_the_5h_scale_but_the_week_only_for_a_gauge_with_no_5h() {
        let line = |provider: &str, windows: Value| {
            exp_line(&json!({ "provider": provider, "windows": windows }), NOW)
        };
        let h = 3_600_000;
        let five = |at: Value| json!({ "label": "5h", "percent": 0, "resetsAt": at });
        let week = |at: i64| json!({ "label": "week", "percent": 30, "resetsAt": at });
        // 5h running: its reset, however soon the week's
        let (at, gone) =
            line("Claude", json!([five(json!(NOW + h)), week(NOW + 600_000)])).unwrap();
        assert_eq!((at, (gone * 1e6).round()), (NOW + h, 800_000.0));
        // 5h idle (no reset, or no window), the week 3 days off: no line
        assert_eq!(
            line("Claude", json!([five(Value::Null), week(NOW + 72 * h)])),
            None
        );
        assert_eq!(line("Codex", json!([week(NOW + 72 * h)])), None);
        // ... the week 2 h off: its reset, 1 - 2/5 gone; exactly 5 h counts
        let (at, gone) = line("Claude", json!([five(Value::Null), week(NOW + 2 * h)])).unwrap();
        assert_eq!((at, (gone * 1e6).round()), (NOW + 2 * h, 600_000.0));
        assert!(line("Codex", json!([week(NOW + 5 * h)])).is_some());
        assert_eq!(line("Codex", json!([week(NOW + 5 * h + 1)])), None);
        // the week passed: none
        assert_eq!(
            line("Claude", json!([five(Value::Null), week(NOW - 1)])),
            None
        );
        // no 5h window in the provider's figure (Antigravity, Copilot): the
        // week, 2 days off, on the week's scale
        let (at, gone) = line("Antigravity", json!([week(NOW + 48 * h)])).unwrap();
        assert_eq!(at, NOW + 48 * h);
        assert!((gone - (1.0 - 2.0 / 7.0)).abs() < 1e-9);
        assert_eq!(
            exp_reset(
                &json!({ "provider": "Copilot", "windows": [week(NOW + 48 * h)] }),
                NOW
            ),
            Some(NOW + 48 * h)
        );
    }

    #[test]
    fn a_gauge_has_a_stamina_line_a_model_week_and_none_without() {
        let gold = col(crate::look::hud_card().argb("stamina"));
        let lines = |c: &Card| {
            c.prims
                .iter()
                .filter(|p| p.kind == 0 && p.fill == gold)
                .count()
        };
        let mut row = hud_gauge();
        row["usage"]["windows"].as_array_mut().unwrap().pop();
        let none = hud_gauge_card(&row);
        assert_eq!(lines(&none), 0);
        let one = hud_gauge_card(&hud_gauge());
        assert_eq!(lines(&one), 1);
        assert!(none.height < one.height);
        let mut row = hud_gauge();
        row["usage"]["windows"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "label": "Sonnet week", "percent": 25, "severity": "normal" }));
        let two = hud_gauge_card(&row);
        assert_eq!(lines(&two), 2);
        assert!(texts(&two).contains(&"SONNET".to_string()));
        assert!(
            (two.height - one.height - STAM_ROW * Gauge::CARD.k).abs() < 0.01,
            "a row more"
        );
    }

    #[test]
    fn an_empty_health_bar_flatlines() {
        let mut row = hud_gauge();
        row["usage"]["windows"][0]["percent"] = json!(100);
        // at rest (empty since before the first frame): FLATLINED whole
        let c = hud_gauge_card(&row);
        let said = texts(&c);
        assert!(said.contains(&"FLATLINED".to_string()), "{said:?}");
        assert!(said.contains(&"0%".to_string()));
        let plain = hud_gauge_card(&hud_gauge());
        assert!(
            (c.height - plain.height - (bars::FLAT_H - HP_H) * Gauge::CARD.k).abs() < 0.01,
            "the flatline takes the bar's place, taller"
        );
        // just emptied: the glitch, then the tag, then the letters typed
        let at = |t: i64| {
            let mut fx = bars::Fx::default();
            fx.bars.insert(
                "claude:5h".into(),
                bars::Bar {
                    left: 0.0,
                    at: NOW - t,
                },
            );
            texts(&hud_gauge_fx(&row, &fx))
        };
        assert!(
            !at(50)
                .iter()
                .any(|t| t.contains("FLAT") || t.contains("CRITICAL"))
        );
        assert!(at(bars::FLAT_GLITCH).contains(&"CRITICAL SYSTEM FAILURE".to_string()));
        assert!(at(bars::FLAT_TAG + 2 * bars::FLAT_TYPE).contains(&"FLA".to_string()));
    }

    #[test]
    fn a_fall_fills_each_bar_cyan_to_the_top_and_back() {
        let lk = crate::look::hud_card();
        let bw = bars_w();
        let fx_at = |t: i64| {
            let mut fx = bars::Fx::default();
            for key in ["claude:5h", "claude:week", "claude:fable week"] {
                fx.bars.insert(
                    key.into(),
                    bars::Bar {
                        left: 0.5,
                        at: NOW - t,
                    },
                );
            }
            fx
        };
        // at the top: the health's and the stamina's cyan fill from the new
        // edge to the bar's end
        let fx = fx_at(0);
        let c = hud_gauge_fx(&hud_gauge(), &fx);
        let fills: Vec<&Prim> = c
            .prims
            .iter()
            .filter(|p| p.kind == 0 && p.fill == col(lk.argb("drop")))
            .collect();
        assert_eq!(fills.len(), 2);
        for f in &fills {
            assert!(
                (f64::from(f.x) - bw * 0.7).abs() < 0.01
                    || (f64::from(f.x) - bw * 0.6).abs() < 0.01
            );
            assert!((f64::from(f.x + f.w) - bw).abs() < 0.01);
        }
        // the RAM, 20% left: 8 pips lit, every used one cyan, none red
        let ps = pips(&c);
        let n = |tone: &str| ps.iter().filter(|p| p.fill == col(lk.argb(tone))).count();
        assert_eq!((n("ram"), n("drop"), n("health")), (8, PIPS - 8, 0));
        // half way down, the RAM RAM_SLOW times slower: its fill at 60%,
        // 21 pips whole and the 22nd emptied from its top, 60% left cyan
        let t = bars::RAM_SLOW * (bars::DROP_FALL + bars::DROP_END) / 2;
        let c = hud_gauge_fx(&hud_gauge(), &fx_at(t));
        let ps = pips(&c);
        let n = |tone: &str| ps.iter().filter(|p| p.fill == col(lk.argb(tone))).count();
        assert_eq!((n("ram"), n("drop"), n("health")), (8, 13, PIPS - 21));
        let ph = PIP_H * Gauge::CARD.k;
        let part: Vec<f64> = c
            .prims
            .iter()
            .filter(|p| p.kind == 2 && p.fill == col(lk.argb("drop")) && f64::from(p.h) < ph)
            .map(|p| f64::from(p.h) - 2.0)
            .collect();
        assert_eq!(part.len(), 1, "{part:?}");
        // (a path's box snaps out to whole pixels)
        assert!((part[0] - ph * 0.6).abs() <= 1.0, "{part:?}");
        // and at rest nothing of it
        let fx = fx_at(bars::DROP_END * bars::RAM_SLOW);
        let c = hud_gauge_fx(&hud_gauge(), &fx);
        assert!(c.prims.iter().all(|p| p.fill != col(lk.argb("drop"))));
        assert_eq!(
            pips(&c)
                .iter()
                .filter(|p| p.fill == col(lk.argb("ram")))
                .count(),
            8
        );
    }

    /// The hover card is the text line it was before the gauges took bars
    /// (0.12.6): the usage's words, boxed, no bars, no pips, no drawings.
    #[test]
    fn the_gauge_hover_card_is_its_text_line() {
        let c = hover_gauge_card(&hud_gauge());
        let said = texts(&c).join(" ");
        // (Panel view's words: the share used)
        assert!(said.contains("5h") && said.contains("30%"), "{said}");
        assert!(said.contains("week") && said.contains("80%"), "{said}");
        assert!(pips(&c).is_empty());
        assert!(!said.contains("HEALTH INDICATOR") && !said.contains("FLATLINED"));
        assert!(c.boxed.is_some(), "boxed");
        assert!(!said.contains("Claude"), "the badge names it: {said}");
        let lk = crate::look::hud_card();
        assert!(c.prims.iter().all(|p| p.fill != col(lk.argb("health"))));
    }

    #[test]
    fn a_gauges_text_never_overflows_or_overlaps() {
        let mut row = hud_gauge();
        row["usage"]["windows"] = json!([
            { "label": "5h", "percent": 100, "severity": "critical", "limited": true, "resetsAt": NOW + 3_600_000 },
            { "label": "week", "percent": 88, "severity": "warning", "resetsAt": NOW + 90_000_000 },
            { "label": "Fable Unicorn Extra Long Model week", "percent": 63, "severity": "normal", "resetsAt": NOW + 95_000_000 }]);
        for r in [row, hud_gauge(), pace_gauge()] {
            let c = hud_gauge_card(&r);
            let words: Vec<&Prim> = c.prims.iter().filter(|p| p.kind == 1).collect();
            assert!(words.len() > 5);
            for (i, p) in words.iter().enumerate() {
                assert!(p.x >= 0.0, "{} starts left of the card", p.text);
                assert!(
                    f64::from(p.x + p.w) <= INNER + 0.01,
                    "{} ends at {}",
                    p.text,
                    p.x + p.w
                );
                // rows a bar apart: their line boxes may touch, their
                // middles stand at least most of a line apart
                // (FLATLINED's bloom is copies of it)
                for q in words[i + 1..].iter().filter(|q| q.text != p.text) {
                    let side = p.x + p.w <= q.x || q.x + q.w <= p.x;
                    let rows = ((p.y + p.h / 2.0) - (q.y + q.h / 2.0)).abs() >= 0.6 * p.h.min(q.h);
                    assert!(
                        side || rows,
                        "{} meets {}: {},{},{},{} vs {},{},{},{}",
                        p.text,
                        q.text,
                        p.x,
                        p.y,
                        p.w,
                        p.h,
                        q.x,
                        q.y,
                        q.w,
                        q.h
                    );
                }
            }
        }
    }

    // ---- the quest tracker

    fn col(argb: u32) -> slint::Color {
        slint::Color::from_argb_encoded(argb)
    }

    /// Character view's card for `md`, `motion` on it, in the fixed measure.
    fn tracked(md: &Value, motion: Option<Motion>) -> Card {
        let row = chat_row();
        let wall = |ms| utc(ms);
        let mut inp = input(&row, Some(md), &wall);
        inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
        inp.motion = motion;
        build(&inp, &Fixed).unwrap()
    }

    /// A quest row's card (bare) leaves out the titles its row shows: the
    /// box alone from the top, the tracker's caps and objective gone, as
    /// tall as the boxed card less what was over its box; shut, no card.
    #[test]
    fn a_quest_rows_card_is_its_box_alone() {
        let row = chat_row();
        let wall = |ms| utc(ms);
        let md = chat_model();
        let mut inp = input(&row, Some(&md), &wall);
        inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
        let full = build(&inp, &Fixed).unwrap();
        inp.bare = true;
        let bare = build(&inp, &Fixed).unwrap();
        assert!(texts(&full).iter().any(|t| t == "CHATOVERLAY"));
        assert!(!texts(&bare).iter().any(|t| t == "CHATOVERLAY"));
        assert_eq!(bare.boxed, Some(0.0));
        assert!(bare.animates());
        assert!(full.boxed.is_some_and(|top| top > 0.0));
        assert!(bare.height < full.height);
        assert!(
            bare.prims.iter().all(|p| p.y >= -0.5),
            "nothing above the box"
        );
        inp.open = false;
        assert!(build(&inp, &Fixed).is_none(), "shut: titles alone, so none");
    }

    #[test]
    fn a_chats_state_is_its_badge_not_a_word() {
        let colours = crate::hud::Colours::of(look("dark"), &Default::default());
        let sign = |status: &str| {
            let mut row = chat_row();
            row["status"] = json!(status);
            let h = crate::hud::card_head(&colours, &row, &Value::Null, NOW, None);
            assert!(h.label.is_empty());
            match h.glyph {
                Glyph::Quest(s) => s,
                _ => panic!("{status}: not a badge"),
            }
        };
        assert_eq!(sign("busy"), Sign::Working);
        assert_eq!(sign("idle"), Sign::Done);
        assert_eq!(sign("needs-input"), Sign::Needs);
        assert_eq!(sign("cutoff"), Sign::Cut);
        assert_eq!(sign("queued"), Sign::Queued);
        // no label: the body starts at the top with the project's caps, no
        // badge on it; the badge is on the title's first line, at the text's
        // left in the body, and no icon box
        let c = tracked(&chat_model(), None);
        assert!(!texts(&c).iter().any(|t| t == "WORKING"));
        let caps = ink(&c, "CHATOVERLAY");
        assert_eq!((caps.x, caps.y, caps.fill), (0.0, 0.0, col(QUEST_YELLOW)));
        let objective = c
            .prims
            .iter()
            .rfind(|p| p.kind == 1 && p.text.starts_with("Fix the build"))
            .unwrap();
        assert_eq!(objective.x, TEXT_X as f32);
        assert!(objective.y > caps.y);
        let badge = c
            .prims
            .iter()
            .find(|p| p.kind == 2 && p.stroke == col(QUEST_YELLOW))
            .unwrap();
        assert!(badge.x >= BADGE_X as f32 - 3.0 && badge.x < TEXT_X as f32);
        // the badge centred on the objective's first line, the caps line
        // above it carrying none
        assert!(badge.y > caps.y + caps.h);
        assert!(badge.y < objective.y + objective.h);
        let h = head("", Glyph::Quest(Sign::Working), None);
        let face = face_hud(&c, look("dark"), &h, 1.0, None);
        // the body's prims under the box, and its second unit of top edge
        assert_eq!(face.len(), 2 + c.prims.len());
        // each sign's badge and ink: working the yellow empty box, needs the
        // yellow filled '!', unread the red filled '!' (QUEST_BOX), done the
        // red empty box, queued no badge, cut the green filled '!'; the ink
        // yellow, red or green, lit only for the yellow and, half, the green
        let signed = |sign: Sign| {
            let row = chat_row();
            // no calls: a call's text could stand at the tracker's x
            let mut md = chat_model();
            md["Turns"]
                .as_array_mut()
                .unwrap()
                .retain(|u| u["Who"] != "CALL");
            let wall = |ms| utc(ms);
            let mut inp = input(&row, Some(&md), &wall);
            inp.head = Some(head("", Glyph::Quest(sign), None));
            build(&inp, &Fixed).unwrap()
        };
        let first = |c: &Card| {
            c.prims
                .iter()
                .rfind(|p| p.kind == 1 && p.x == TEXT_X as f32)
                .unwrap()
                .clone()
        };
        let (w, n, u, d, c, q) = (
            signed(Sign::Working),
            signed(Sign::Needs),
            signed(Sign::Unread),
            signed(Sign::Done),
            signed(Sign::Cut),
            signed(Sign::Queued),
        );
        assert_eq!(first(&w).fill, col(QUEST_YELLOW));
        assert_eq!(first(&n).fill, col(QUEST_YELLOW));
        assert_eq!(first(&u).fill, col(QUEST_RED));
        assert_eq!(first(&d).fill, col(QUEST_RED));
        assert_eq!(first(&c).fill, col(QUEST_GREEN));
        assert_eq!(first(&q).fill, col(QUEST_GREEN));
        let boxes = |c: &Card, ink: u32| count(c, |p| p.kind == 2 && p.stroke == col(ink));
        let filled = |c: &Card, ink: u32| count(c, |p| p.kind == 2 && p.fill == col(ink));
        let bang = |c: &Card, dark: u32| count(c, |p| p.kind == 0 && p.fill == col(dark));
        assert_eq!((boxes(&w, QUEST_YELLOW), filled(&w, QUEST_YELLOW)), (1, 0));
        assert_eq!(bang(&w, QUEST_DARK), 0);
        assert_eq!((boxes(&n, QUEST_YELLOW), filled(&n, QUEST_YELLOW)), (0, 2));
        assert_eq!(bang(&n, QUEST_DARK), 2);
        assert_eq!((boxes(&u, QUEST_BOX), filled(&u, QUEST_BOX)), (0, 2));
        assert_eq!(bang(&u, QUEST_DARK), 2);
        assert_eq!(filled(&c, QUEST_GREEN), 2);
        assert_eq!(bang(&c, QUEST_GREEN_DARK), 2);
        assert_eq!((boxes(&d, QUEST_BOX), filled(&d, QUEST_BOX)), (1, 0));
        assert_eq!(bang(&d, QUEST_DARK), 0);
        for ink in [QUEST_BOX, QUEST_GREEN, QUEST_YELLOW] {
            assert_eq!(boxes(&q, ink) + filled(&q, ink), 0, "no badge");
        }
        assert_eq!(count(&q, |p| p.kind == 0 && p.fill == col(QUEST_DARK)), 0);
        // the copies of the objective's first line: the shade's four, and
        // the haze's four rings behind a lit one, none behind an unlit one
        let copies = |c: &Card| {
            let line = first(c).text;
            count(c, |p| p.kind == 1 && p.text == line) - 1
        };
        assert_eq!((copies(&w), copies(&n)), (36, 36));
        assert_eq!((copies(&u), copies(&d), copies(&q)), (4, 4, 4));
        assert_eq!(copies(&c), 36, "lit, at 0.6 of the strength");
        // the shade is the outline's near-black, on whole units from the ink
        let line = first(&d);
        let shade: Vec<_> = d
            .prims
            .iter()
            .filter(|p| p.kind == 1 && p.text == line.text && p.fill != line.fill)
            .collect();
        assert_eq!(shade.len(), 4);
        for p in shade {
            let dark = col(QUEST_OUTLINE);
            assert_eq!(
                (p.fill.red(), p.fill.green(), p.fill.blue()),
                (dark.red(), dark.green(), dark.blue())
            );
            let (dx, dy) = ((p.x - line.x).abs(), (p.y - line.y).abs());
            assert_eq!((dx.max(dy), dx.min(dy)), (1.0, 0.0), "a unit step");
        }
    }

    fn todos(items: &[(&str, &str)]) -> Value {
        let mut md = chat_model();
        md["Todos"] = items
            .iter()
            .map(|(t, s)| json!({ "Text": t, "State": s }))
            .collect();
        md
    }

    /// The ink of the text `t`: the last prim of its copies.
    fn ink<'a>(c: &'a Card, t: &str) -> &'a Prim {
        c.prims
            .iter()
            .rfind(|p| p.kind == 1 && p.text == t)
            .unwrap_or_else(|| panic!("no text {t}"))
    }

    fn count(c: &Card, f: impl Fn(&Prim) -> bool) -> usize {
        c.prims.iter().filter(|p| f(p)).count()
    }

    /// The stage's marks_right (hud::Stage) the card tests stand in for: the
    /// character's right edge, a hair out.
    const MARKS: f64 = 577.0;

    #[test]
    fn titles_alone_have_no_icon_column_and_sit_nearer_the_character() {
        let mut row = titled("Meet Hanako at Embers.");
        row["project"] = json!("Nocturne OP55N1");
        let wall = |ms| utc(ms);
        let mut inp = input(&row, None, &wall);
        let h = head("", Glyph::Quest(Sign::Working), None);
        inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
        let alone = build(&inp, &Fixed).unwrap();
        assert!(alone.boxed.is_none());
        let boxed = tracked(&todos(&[("Ship it", "todo")]), None);
        assert!(boxed.boxed.is_some());
        // a chat's card draws no icon: no column, boxed or not
        assert_eq!(alone.hud_width(), model::CARD_WIDTH);
        assert_eq!(boxed.hud_width(), model::CARD_WIDTH);
        // a marker's does: the column stays
        let mut inp = input(&row, None, &wall);
        inp.head = Some(head("note", Glyph::Arrow, None));
        assert_eq!(
            build(&inp, &Fixed).unwrap().hud_width(),
            model::CARD_WIDTH + ICON_COL
        );
        // where it all lands, through the placement the overlay uses: the
        // stage's window at x 1000, a row of its tags, the card's gap and
        // pull. The titles stand TEXT_GAP from the character's right edge
        let panel = model::Rect::new(1000, 50, hud::STAGE_W as i32, 244);
        let row_at = model::Rect::new(1000, 60, 244, 36);
        let brackets = f64::from(panel.x) + MARKS;
        let stand = |c: &Card, text: &str, head: &Head| {
            let at = model::card_placement_pulled(
                panel,
                row_at,
                (c.hud_width() as i32, c.height as i32),
                model::Rect::new(0, 0, 1920, 1040),
                model::CARD_GAP,
                (0, 0),
                (0, c.hud_pull(MARKS).round() as i32),
            );
            assert!(!at.left);
            let prims = face_hud(c, look("dark"), head, 1.0, None);
            let t = prims
                .iter()
                .rfind(|p| p.kind == 1 && p.text == text)
                .unwrap();
            (f64::from(at.x), f64::from(at.x) + f64::from(t.x))
        };
        // titles alone: they stand 8 from the character
        let (_, titles) = stand(&alone, "NOCTURNE OP55N1", &h);
        assert_eq!(titles - brackets, TEXT_GAP);
        // boxed: the titles stand there too, the outline the window's
        // padding before them (not a column more), a few units over the
        // character's line
        let (outline, titles) = stand(&boxed, "CHATOVERLAY", &h);
        assert_eq!(titles - brackets, TEXT_GAP);
        assert_eq!(titles - outline, PAD_X);
        assert!(outline < brackets);
    }

    /// A busy chat's card, short (shut: titles alone) or open with a todo
    /// (boxed), and where its first title and the window land, on the
    /// stage at `panel` with the chat's row at `row_at`, as the overlay
    /// places them: (window left?, title x, title y) on the screen.
    fn titles_on(
        open: bool,
        panel: model::Rect,
        row_at: model::Rect,
        screen: model::Rect,
    ) -> (bool, f64, f64) {
        titles_by(open, panel, row_at, screen, None)
    }

    /// The same, the character's art beginning `art` units from the stage's
    /// left (None: not known, no pull on the left).
    fn titles_by(
        open: bool,
        panel: model::Rect,
        row_at: model::Rect,
        screen: model::Rect,
        art: Option<f64>,
    ) -> (bool, f64, f64) {
        let (at, prims) = placed(open, panel, row_at, screen, art);
        let t = prims
            .iter()
            .rfind(|p| p.kind == 1 && p.text == "CHATOVERLAY")
            .unwrap();
        (
            at.left,
            f64::from(at.x) + f64::from(t.x),
            f64::from(at.y) + f64::from(t.y),
        )
    }

    /// A busy chat's card, short or open, put where the overlay puts it, and
    /// its face: the window's place, and the prims from its corner.
    fn placed(
        open: bool,
        panel: model::Rect,
        row_at: model::Rect,
        screen: model::Rect,
        art: Option<f64>,
    ) -> (model::CardAt, Vec<Prim>) {
        let (row, md) = (chat_row(), todos(&[("Ship it", "todo")]));
        let wall = |ms| utc(ms);
        let mut inp = input(&row, Some(&md), &wall);
        inp.open = open;
        let h = head("", Glyph::Quest(Sign::Working), None);
        inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
        let c = build(&inp, &Fixed).unwrap();
        assert_eq!(c.boxed.is_some(), open);
        let at = model::card_placement_pulled(
            panel,
            row_at,
            (c.hud_width().ceil() as i32, c.height.ceil() as i32),
            screen,
            model::CARD_GAP,
            (0, 0),
            (
                c.hud_pull_left(art).round() as i32,
                c.hud_pull(MARKS).round() as i32,
            ),
        );
        (at, face_hud(&c, look("dark"), &h, 1.0, None))
    }

    #[test]
    fn the_titles_stay_put_when_the_card_opens() {
        let screen = model::Rect::new(0, 0, 1920, 1040);
        let row_at = |panel: model::Rect| model::Rect::new(panel.x, 60, 244, 36);
        // on the stage's right, then on its left (the panel too near the
        // screen's right edge): same row, same screen, short or open
        for x in [1000, 1700] {
            let panel = model::Rect::new(x, 50, hud::STAGE_W as i32, 244);
            let short = titles_on(false, panel, row_at(panel), screen);
            let open = titles_on(true, panel, row_at(panel), screen);
            assert_eq!(short.0, x == 1700, "side at {x}");
            assert_eq!(short, open, "titles at {x}");
        }
    }

    /// On the stage's left the card is pulled toward the character's art, and
    /// short or open its titles stand in the same place whatever the pull.
    #[test]
    fn the_titles_stay_put_on_the_left_whatever_the_pull() {
        let screen = model::Rect::new(0, 0, 1920, 1040);
        let panel = model::Rect::new(1700, 50, hud::STAGE_W as i32, 244);
        let row_at = model::Rect::new(panel.x, 60, 244, 36);
        let mut seen = Vec::new();
        for art in [None, Some(25.0), Some(90.0)] {
            let short = titles_by(false, panel, row_at, screen, art);
            let open = titles_by(true, panel, row_at, screen, art);
            assert!(short.0, "on the left with art {art:?}");
            assert_eq!(short, open, "titles with art {art:?}");
            seen.push(short.1);
        }
        // the nearer the art, the nearer the stage the titles stand, by
        // exactly the pull taken
        assert_eq!(seen[1] - seen[0], 25.0 + 5.0 + PAD_X - TEXT_GAP);
        assert_eq!(seen[2] - seen[1], 65.0);
    }

    /// The crosshair, the card's rightmost mark, ends TEXT_GAP short of the
    /// art's edge on the left, short or open; with no art known the card
    /// stands where it did, the gap and its padding off the stage.
    #[test]
    fn the_crosshair_stands_off_the_art_on_the_left() {
        let screen = model::Rect::new(0, 0, 1920, 1040);
        let panel = model::Rect::new(1700, 50, hud::STAGE_W as i32, 244);
        let row_at = model::Rect::new(panel.x, 60, 244, 36);
        let cross_right = |open: bool, art: Option<f64>| {
            let (at, prims) = placed(open, panel, row_at, screen, art);
            assert!(at.left);
            prims
                .iter()
                .filter(|p| p.kind == 0 && p.fill == col(QUEST_DIM))
                .map(|p| f64::from(at.x) + f64::from(p.x) + f64::from(p.w))
                .fold(f64::MIN, f64::max)
        };
        for open in [false, true] {
            let edge = f64::from(panel.x) + 90.0;
            let right = cross_right(open, Some(90.0));
            assert!((edge - right - TEXT_GAP).abs() < 1e-3, "{edge} {right}");
            let right = cross_right(open, None);
            let off = f64::from(panel.x) - right;
            assert!((off - f64::from(model::CARD_GAP) - PAD_X).abs() < 1e-3);
        }
        // the pull itself: none without art, and never negative
        let c = tracked(&todos(&[("Ship it", "todo")]), None);
        assert_eq!(c.hud_pull_left(None), 0.0);
        assert_eq!(c.hud_pull_left(Some(90.0)), 90.0 + 5.0 + PAD_X - TEXT_GAP);
        assert_eq!(c.hud_pull_left(Some(-50.0)), 0.0);
    }

    /// Asked with the left's pull taken: a card that has no room on either
    /// side as it was fits on the left once it takes the art's room back.
    #[test]
    fn the_left_is_asked_with_the_pull_taken() {
        // a stage whose left has 200 of the screen and whose right has 256:
        // the 280 wide card fits on neither, even with the right's pull, and
        // the right is the roomier, so plain it overhangs there
        let screen = model::Rect::new(0, 0, 200 + hud::STAGE_W as i32 + 256, 1040);
        let panel = model::Rect::new(200, 50, hud::STAGE_W as i32, 244);
        let row_at = model::Rect::new(panel.x, 60, 244, 36);
        let (plain, _) = placed(false, panel, row_at, screen, None);
        assert!(!plain.left);
        // 90 of room before the art takes 99 back: the window starts at 14
        let (pulled, _) = placed(false, panel, row_at, screen, Some(90.0));
        assert_eq!((pulled.left, pulled.x), (true, 14));
        // 20 does not take back enough (it would start at -56): as plain
        let (short, _) = placed(false, panel, row_at, screen, Some(20.0));
        assert_eq!(short, plain);
    }

    #[test]
    fn the_panels_titles_stay_put_when_the_card_opens() {
        let (row, md) = (chat_row(), chat_model());
        let screen = model::Rect::new(0, 0, 1920, 1040);
        let wall = |ms| utc(ms);
        for x in [1000, 1700] {
            let panel = model::Rect::new(x, 50, 300, 244);
            let row_at = model::Rect::new(x, 60, 300, 36);
            let stand = |open: bool| {
                let mut inp = input(&row, Some(&md), &wall);
                inp.open = open;
                let c = build(&inp, &Fixed).unwrap();
                let at = model::card_placement(
                    panel,
                    row_at,
                    (WIDTH as i32, c.height as i32),
                    screen,
                    model::CARD_GAP,
                    (0, 0),
                );
                let (prims, _) = face(&c, look("dark"), 1.0, at.left, 0.0);
                let t = prims
                    .iter()
                    .rfind(|p| p.kind == 1 && p.text == "chatoverlay")
                    .unwrap();
                (
                    at.left,
                    f64::from(at.x) + f64::from(t.x),
                    f64::from(at.y) + f64::from(t.y),
                )
            };
            assert_eq!(stand(false), stand(true), "titles at {x}");
            assert_eq!(stand(false).0, x == 1700);
        }
    }

    #[test]
    fn near_the_screens_foot_only_a_card_that_no_longer_fits_moves_up() {
        let (row, md) = (chat_row(), todos(&[("Ship it", "todo")]));
        let wall = |ms| utc(ms);
        let mut inp = input(&row, Some(&md), &wall);
        inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
        let open_h = build(&inp, &Fixed).unwrap().height.ceil() as i32;
        inp.open = false;
        let short_h = build(&inp, &Fixed).unwrap().height.ceil() as i32;
        assert!(short_h < open_h);
        let screen = model::Rect::new(0, 0, 1920, 1040);
        let panel = model::Rect::new(1000, 50, hud::STAGE_W as i32, 244);
        let at = |y: i32| {
            let r = model::Rect::new(1000, y, 244, 36);
            (
                titles_on(false, panel, r, screen).2,
                titles_on(true, panel, r, screen).2,
            )
        };
        // the open card fits below its row's top: the titles do not move
        let y = 1040 - open_h;
        let (short, open) = at(y);
        assert_eq!(short, open);
        // it does not, though the short one does: the open card is held
        // up to the screen's foot, its titles up by what it overhangs
        let y = 1040 - short_h;
        let (short, open) = at(y);
        assert_eq!(short - open, f64::from(open_h - short_h));
    }

    #[test]
    fn a_todos_state_is_its_colour_and_its_badge() {
        let md = todos(&[
            ("Write the card", "done"),
            ("Port the tracker", "doing"),
            ("Ship it", "todo"),
        ]);
        let c = tracked(&md, None);
        assert_eq!(ink(&c, "Write the card").fill, col(QUEST_GREEN));
        assert_eq!(ink(&c, "Port the tracker").fill, col(QUEST_YELLOW));
        assert_eq!(ink(&c, "Ship it").fill, col(QUEST_RED));
        // yellow and red are the ink, the haze behind it (four rings of
        // eight) and the shade's four; green is the ink and its shade
        let copies = |t: &str| count(&c, |p| p.kind == 1 && p.text == t);
        assert_eq!(copies("Port the tracker"), 37);
        assert_eq!(copies("Ship it"), 37);
        assert_eq!(copies("Write the card"), 5);
        // the tracked row's filled badge: its '!' is a bar and a dot; the
        // untracked one's an empty box in the box colour; done has neither.
        // The busy chat's own sign is a yellow empty box, with no '!'
        assert_eq!(count(&c, |p| p.kind == 0 && p.fill == col(QUEST_DARK)), 2);
        assert_eq!(count(&c, |p| p.kind == 2 && p.stroke == col(QUEST_BOX)), 1);
        assert_eq!(
            count(&c, |p| p.kind == 2 && p.stroke == col(QUEST_YELLOW)),
            1
        );
        assert_eq!(count(&c, |p| p.kind == 2 && p.fill == col(QUEST_YELLOW)), 2);
        assert_eq!(count(&c, |p| p.kind == 2 && p.fill == col(QUEST_GREEN)), 0);
        // the rows in the list's order, one pitch apart
        let (a, b, d) = (
            ink(&c, "Write the card").y,
            ink(&c, "Port the tracker").y,
            ink(&c, "Ship it").y,
        );
        assert!((b - a - QUEST_PITCH as f32).abs() < 1e-3);
        assert!((d - b - QUEST_PITCH as f32).abs() < 1e-3);
    }

    /// At 125 % and 150 % every title line's top and text left, as the card
    /// window draws them (`face_hud`), is a whole device pixel - the caps
    /// line, the objective's lines and each todo's - so each is rasterised
    /// the same way (the badge is a path, drawn at the same snapped top, its
    /// prim only a bounding box: not asserted). At 1.0 they are the whole
    /// units they always were.
    #[test]
    fn title_lines_sit_on_whole_device_pixels() {
        let md = todos(&[
            ("Write the card", "done"),
            ("Port the tracker", "doing"),
            (
                "Leave before the patrol arrives and the whole district goes dark",
                "todo",
            ),
        ]);
        let row = chat_row();
        let wall = |ms| utc(ms);
        let whole = |v: f32, k: f64| (f64::from(v) * k - (f64::from(v) * k).round()).abs() < 1e-3;
        for k in [1.0, 1.25, 1.5] {
            let mut inp = input(&row, Some(&md), &wall);
            let h = head("", Glyph::Quest(Sign::Working), None);
            inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
            inp.scale = k;
            let c = build(&inp, &Fixed).unwrap();
            let prims = face_hud(&c, look("dark"), &h, 1.0, None);
            let mut seen = 0;
            for t in [
                "CHATOVERLAY",
                "Write the card",
                "Port the tracker",
                "Leave before the patrol arrives and the",
            ] {
                let Some(p) = prims.iter().rfind(|p| p.kind == 1 && p.text.starts_with(t)) else {
                    continue;
                };
                seen += 1;
                assert!(whole(p.y, k), "{t} top {} at {k}", p.y);
                assert!(whole(p.x, k), "{t} left {} at {k}", p.x);
            }
            assert!(seen >= 3, "the lines were found, at {k}");
        }
    }

    #[test]
    fn a_wrapped_row_hangs_its_lines_at_the_text() {
        let long = "Leave before the patrol arrives and the whole district goes dark";
        let c = tracked(&todos(&[(long, "todo")]), None);
        let lines: Vec<&Prim> = c
            .prims
            .iter()
            .filter(|p| p.kind == 1 && p.fill == col(QUEST_RED) && p.text != "+1 more")
            .collect();
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|p| p.x == TEXT_X as f32));
        assert!((lines[1].y - lines[0].y - QUEST_LINE as f32).abs() < 1e-3);
        // the words of the row, whole between the lines
        assert_eq!(
            format!("{} {}", lines[0].text, lines[1].text),
            long.to_string()
        );
        // the box on the first line only
        assert_eq!(count(&c, |p| p.kind == 2 && p.stroke == col(QUEST_BOX)), 1);
        // the badge's left is the title's x + 11
        let b = c
            .prims
            .iter()
            .find(|p| p.kind == 2 && p.stroke == col(QUEST_BOX))
            .unwrap();
        assert!(b.x >= BADGE_X as f32 - 3.0 && b.x <= BADGE_X as f32 + 3.0);
    }

    #[test]
    fn a_long_list_shows_seven_rows_and_how_many_it_left_out() {
        let items: Vec<(String, &str)> = (1..=12)
            .map(|i| {
                (
                    format!("step {i}"),
                    match i {
                        1..=3 => "done",
                        4 => "doing",
                        _ => "todo",
                    },
                )
            })
            .collect();
        let items: Vec<(&str, &str)> = items.iter().map(|(t, s)| (t.as_str(), *s)).collect();
        let list = todos_of(&todos(&items));
        // the done ones go first, then the todos at the end
        let (keep, left) = quest_shown(&list);
        assert_eq!(keep, [3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(left, 5);
        let c = tracked(&todos(&items), None);
        let t = texts(&c);
        assert!(t.contains(&"+5 more".to_string()));
        assert!(t.contains(&"step 4".to_string()));
        assert!(t.contains(&"step 10".to_string()));
        assert!(!t.contains(&"step 2".to_string()));
        assert!(!t.contains(&"step 11".to_string()));
        // seven rows fit all: no more line
        let few = tracked(&todos(&items[..7]), None);
        assert!(!texts(&few).iter().any(|x| x.ends_with(" more")));
        // all done but one: the done ones leave oldest first
        let all: Vec<Todo> = (0..9)
            .map(|i| Todo {
                text: String::new(),
                mark: if i == 8 { Mark::Todo } else { Mark::Done },
            })
            .collect();
        assert_eq!(quest_shown(&all).0, [2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn the_tracker_takes_the_titles_place_and_the_tasks_line() {
        let md = todos(&[("Port the tracker", "doing")]);
        let c = tracked(&md, None);
        let t = texts(&c);
        // the project in capitals, yellow, over the title as the objective;
        // the project's plain one not drawn
        let caps = ink(&c, "CHATOVERLAY");
        assert_eq!(caps.fill, col(QUEST_YELLOW));
        assert!(!t.iter().any(|x| x == "chatoverlay"));
        assert!(!t.iter().any(|x| x.starts_with("FIX THE BUILD")));
        let title = c
            .prims
            .iter()
            .rfind(|p| p.kind == 1 && p.text.starts_with("Fix the build"))
            .unwrap();
        assert_eq!((title.fill, title.x), (col(QUEST_YELLOW), TEXT_X as f32));
        // two lines at most, and the todo under them
        let objective: Vec<&Prim> = c
            .prims
            .iter()
            .filter(|p| p.kind == 1 && p.fill == col(QUEST_YELLOW) && p.x == TEXT_X as f32)
            .collect();
        assert_eq!(objective.len(), 3);
        // the title is more than two lines of the 280-wide card's, so the
        // second is cut with an ellipsis
        assert_eq!(
            format!("{} {}", objective[0].text, objective[1].text),
            "Fix the build on the release branch, then ship it to everyone\u{2026}"
        );
        assert_eq!(objective[2].text, "Port the tracker");
        assert!(objective[2].y > objective[1].y);
        assert!(!t.contains(&"Write the card".to_string()));
        // the stream goes on under it, the state at its foot
        assert!(t.contains(&"\u{25B6} ".to_string()));
        assert!(t.iter().any(|x| x.starts_with("Port")));
        // Panel view keeps its title and its tasks line, whatever the model
        let row = chat_row();
        let wall = |ms| utc(ms);
        let panel = build(&input(&row, Some(&md), &wall), &Fixed).unwrap();
        let pt = texts(&panel);
        assert!(pt.contains(&"Write the card".to_string()));
        assert!(!pt.contains(&"CHATOVERLAY".to_string()));
        assert!(panel.prims.iter().all(|p| p.fill != col(QUEST_YELLOW)));
        // no Todos in Character view: the tracker's head still, and the
        // tasks line
        let plain = tracked(&chat_model(), None);
        assert!(texts(&plain).contains(&"Write the card".to_string()));
        assert!(texts(&plain).contains(&"CHATOVERLAY".to_string()));
        // a long project keeps its one line, cut short
        let mut long = chat_row();
        long["project"] = json!("a project name that runs on and on past the width of the card");
        let mut inp = input(&long, None, &wall);
        inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
        let lc = build(&inp, &Fixed).unwrap();
        let cut: Vec<&Prim> = lc
            .prims
            .iter()
            .filter(|p| p.kind == 1 && p.fill == col(QUEST_YELLOW) && p.x == 0.0)
            .collect();
        assert_eq!(cut.len(), 1);
        assert!(cut[0].text.ends_with('\u{2026}') && cut[0].text.starts_with("A PROJECT"));
        // and a title past two lines is cut at the second
        long["title"] = json!("word ".repeat(60).trim());
        let mut inp = input(&long, None, &wall);
        inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
        let tc = build(&inp, &Fixed).unwrap();
        let said: Vec<&Prim> = tc
            .prims
            .iter()
            .filter(|p| p.kind == 1 && p.fill == col(QUEST_YELLOW) && p.x == TEXT_X as f32)
            .collect();
        assert_eq!(said.len(), 2);
        assert!(said[1].text.ends_with('\u{2026}'));
        // no title: the project is the objective and the caps line is blank
        let mut bare = chat_row();
        bare["title"] = json!("");
        let mut inp = input(&bare, None, &wall);
        inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
        let bc = build(&inp, &Fixed).unwrap();
        assert!(!texts(&bc).contains(&"CHATOVERLAY".to_string()));
        assert_eq!(ink(&bc, "chatoverlay").x, TEXT_X as f32);
        assert!(ink(&bc, "chatoverlay").y > QUEST_PITCH as f32 - 1.0);
    }

    #[test]
    fn a_row_arriving_comes_in_pale_from_the_right() {
        let start = pose(Mark::Doing, Fx::FadeIn(0.0));
        assert_eq!(
            (start.alpha, start.pale, start.bang, start.glow),
            (0.25, 1.0, false, 0.0)
        );
        assert_eq!(start.dx, SLIDE_IN);
        let mid = pose(Mark::Doing, Fx::FadeIn(0.5));
        assert!(mid.bang && mid.glow == 0.0 && mid.alpha > 0.25 && mid.dx < SLIDE_IN);
        assert_eq!(
            pose(Mark::Doing, Fx::FadeIn(1.0)),
            pose(Mark::Doing, Fx::Rest)
        );
        // drawn: at k 0 the row's ink is clear, at 1 it is the rest
        let md = todos(&[("Port the tracker", "doing")]);
        let at = |fx| {
            let c = tracked(&md, Some(Motion { rows: vec![fx] }));
            ink(&c, "Port the tracker").clone()
        };
        let (rest, k1, k0) = (at(Fx::Rest), at(Fx::FadeIn(1.0)), at(Fx::FadeIn(0.0)));
        assert_eq!((rest.fill, rest.x), (k1.fill, k1.x));
        assert_eq!(k0.fill.alpha(), 64);
        assert_eq!(k0.x, TEXT_X as f32 + SLIDE_IN as f32);
    }

    #[test]
    fn a_done_row_blinks_then_holds() {
        let on = pose(Mark::Done, Fx::Complete(50));
        assert_eq!((on.badge, on.bar), (Badge::Filled, 1.0));
        // the blink's off 130 ms: the empty box, no bar
        let off = pose(Mark::Done, Fx::Complete(330));
        assert_eq!((off.badge, off.bar), (Badge::Outline, 0.0));
        assert_eq!(pose(Mark::Done, Fx::Complete(450)).badge, Badge::Filled);
        // the box out, then plain green, with its dips
        assert_eq!(pose(Mark::Done, Fx::Complete(1982)).badge_a, 0.5);
        let hold = pose(Mark::Done, Fx::Complete(2110));
        assert_eq!((hold.badge, hold.bar, hold.alpha), (Badge::None, 0.0, 0.5));
        assert_eq!(pose(Mark::Done, Fx::Complete(2900)).alpha, 1.0);
        // a row that is not done has no completion
        assert_eq!(
            pose(Mark::Doing, Fx::Complete(50)),
            pose(Mark::Doing, Fx::Rest)
        );
        // drawn: the bar is there at 50 ms
        let md = todos(&[("Write the card", "done")]);
        let bar = |ms| {
            let c = tracked(
                &md,
                Some(Motion {
                    rows: vec![Fx::Complete(ms)],
                }),
            );
            count(&c, |p| {
                p.kind == 0 && p.fill.red() == 25 && p.fill.green() == 255
            })
        };
        // BAR_LAYERS rects of the bar's teal
        assert_eq!(bar(50), BAR_LAYERS);
        assert_eq!(bar(330), 0);
    }

    // ---- the card's appear, the dialog's (Appear)

    /// A busy chat's Character view card at `scale`, open (boxed, with a
    /// todo and its body) or short (titles alone).
    fn chat_card(open: bool, scale: f64) -> Card {
        let (row, md) = (chat_row(), todos(&[("Ship it", "todo")]));
        let wall = |ms| utc(ms);
        let mut inp = input(&row, Some(&md), &wall);
        inp.open = open;
        inp.scale = scale;
        inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
        build(&inp, &Fixed).unwrap()
    }

    /// A gauge's Character view card at `scale`.
    fn gauge_card(scale: f64) -> (Card, Head) {
        let row = hud_gauge();
        let wall = |ms| utc(ms);
        let mut inp = input(&row, None, &wall);
        inp.scale = scale;
        inp.gauge = BARS_CARD;
        inp.head = Some(head("", Glyph::Letters("CL".into()), Some(0.5)));
        let c = build(&inp, &Fixed).unwrap();
        (c, head("", Glyph::Letters("CL".into()), Some(0.5)))
    }

    fn quest_head() -> Head {
        head("", Glyph::Quest(Sign::Working), None)
    }

    fn at_rest(c: &Card, h: &Head) -> Vec<Prim> {
        face_hud(c, look("dark"), h, 1.0, None)
    }

    fn ink_of<'a>(prims: &'a [Prim], starts: &str) -> &'a Prim {
        prims
            .iter()
            .rfind(|p| p.kind == 1 && p.text.starts_with(starts))
            .unwrap_or_else(|| panic!("no text {starts}"))
    }

    /// The objective's letters in `prims`: the text of each line's ink, the
    /// last of its run, at `ink`'s left.
    fn objective(prims: &[Prim], ink: &Prim) -> String {
        prims
            .iter()
            .filter(|p| p.kind == 1 && p.x == ink.x && p.fill == ink.fill)
            .map(|p| p.text.as_str())
            .collect()
    }

    fn whole_px(v: f32, k: f64) -> bool {
        (f64::from(v) * k - (f64::from(v) * k).round()).abs() < 1e-3
    }

    /// The short card's titles play the dialog's line, a step each 30th of a
    /// second: the caps (the name) its offset, strength and bloom, the
    /// objective (the text) typed, its haze with it; at the last step they
    /// are the static drawing; every origin on a whole device pixel.
    #[test]
    fn the_short_cards_titles_play_the_dialogs_line() {
        for k in [1.0, 1.25, 1.5] {
            let (c, h) = (chat_card(false, k), quest_head());
            let rest = at_rest(&c, &h);
            let (caps0, obj0) = (ink_of(&rest, "CHATOVERLAY"), ink_of(&rest, "Fix the"));
            let whole = objective(&rest, obj0);
            for step in 0..=hud::TYPE_REST {
                let out = face_hud(
                    &c,
                    look("dark"),
                    &h,
                    1.0,
                    Some(Appear {
                        line: step,
                        body: None,
                    }),
                );
                let (nx, na, bloom) = hud::line_at(step);
                let what = format!("step {step} at {k}");
                let (caps, obj) = (ink_of(&out, "CHATOVERLAY"), ink_of(&out, "Fi"));
                assert!(
                    (f64::from(caps.x - caps0.x) - hud::dev(nx, k)).abs() < 1e-5,
                    "{what}"
                );
                assert_eq!(caps.y, caps0.y, "{what}: no vertical motion");
                assert!((f64::from(caps.opacity) - na).abs() < 1e-6, "{what}");
                assert_eq!(obj.x, obj0.x, "{what}: the text stays");
                assert_eq!(obj.opacity, obj0.opacity, "{what}");
                assert_eq!(
                    objective(&out, obj0),
                    hud::typed_part(&whole, hud::typed_at(step, whole.chars().count())),
                    "{what}"
                );
                assert!(whole_px(caps.x, k) && whole_px(obj.x, k), "{what}: x");
                assert!(whole_px(caps.y, k) && whole_px(obj.y, k), "{what}: y");
                // the bloom: the dialog's 16 copies behind the name, until rest
                let blooms = out.len() - rest.len();
                assert_eq!(
                    blooms,
                    if step < hud::LINE_REST && bloom > 0.0 {
                        16
                    } else {
                        0
                    }
                );
                if step == hud::TYPE_REST {
                    assert_eq!(out.len(), rest.len());
                    for (a, b) in out.iter().zip(&rest) {
                        assert_eq!((a.x, a.y, a.opacity), (b.x, b.y, b.opacity), "{what}");
                        assert_eq!(a.text, b.text, "{what}");
                    }
                }
            }
            // the dialog's own steps: the name in from 11 CARD_K
            let at = |s: i64| {
                face_hud(
                    &c,
                    look("dark"),
                    &h,
                    1.0,
                    Some(Appear {
                        line: s,
                        body: None,
                    }),
                )
            };
            assert!((f64::from(ink_of(&at(0), "CHATOVERLAY").opacity) - 0.35).abs() < 1e-6);
            assert_eq!(hud::line_at(0).0, -11.0 * hud::CARD_K);
        }
    }

    /// The card opening plays the picker's entrance on its body alone: the
    /// box wiped in from the left over `HUB_WIPE` steps, what is in it
    /// faded in and slid in from the left over `HUB_REST`; the titles do not
    /// move or change a step of it; the body is not there before it starts.
    #[test]
    fn the_open_cards_body_enters_as_the_picker_does() {
        for k in [1.0, 1.25, 1.5] {
            let (c, h) = (chat_card(true, k), quest_head());
            assert!(c.boxed.is_some());
            let rest = at_rest(&c, &h);
            let edge = |p: &[Prim]| {
                p.iter()
                    .find(|q| q.kind == 0 && q.h == 1.0 && q.w > 2.5)
                    .cloned()
            };
            let (caps0, obj0, row0) = (
                ink_of(&rest, "CHATOVERLAY"),
                ink_of(&rest, "Fix the"),
                ink_of(&rest, "Ship it"),
            );
            let edge0 = edge(&rest).unwrap();
            let still = |body| {
                face_hud(
                    &c,
                    look("dark"),
                    &h,
                    1.0,
                    Some(Appear {
                        line: hud::TYPE_REST,
                        body,
                    }),
                )
            };
            // before it starts: the titles alone
            let none = still(None);
            assert!(edge(&none).is_none());
            assert!(!none.iter().any(|p| p.kind == 1 && p.text == "Ship it"));
            assert_eq!(ink_of(&none, "CHATOVERLAY").x, caps0.x);
            for step in 0..=hud::HUB_REST {
                let out = still(Some(step));
                let (wipe, fade, slide) = hud::hub_at(step);
                let what = format!("step {step} at {k}");
                // the titles: the same every step
                let (caps, obj) = (ink_of(&out, "CHATOVERLAY"), ink_of(&out, "Fix the"));
                assert_eq!(
                    (caps.x, caps.y, caps.opacity),
                    (caps0.x, caps0.y, caps0.opacity)
                );
                assert_eq!((obj.x, obj.y, obj.opacity), (obj0.x, obj0.y, obj0.opacity));
                // the box: wiped, to the whole at step 4, slid and faded
                let e = edge(&out).unwrap();
                let w = if step < hud::HUB_WIPE {
                    hud::dev(c.hud_width() * wipe, k) - CUT - 1.0
                } else {
                    f64::from(edge0.w)
                };
                assert!((f64::from(e.w) - w).abs() < 1e-3, "{what}: wipe");
                assert!((f64::from(e.opacity) - fade).abs() < 1e-6, "{what}");
                assert!(
                    (f64::from(e.x - edge0.x) - hud::dev(slide, k)).abs() < 1e-5,
                    "{what}"
                );
                // what is in it: faded and slid, on whole device pixels
                let row = ink_of(&out, "Ship it");
                assert!(
                    (f64::from(row.x - row0.x) - hud::dev(slide, k)).abs() < 1e-5,
                    "{what}"
                );
                assert_eq!(row.y, row0.y, "{what}: no vertical motion");
                assert!((f64::from(row.opacity) - fade).abs() < 1e-6, "{what}");
                assert!(whole_px(row.x, k) && whole_px(row.y, k), "{what}");
            }
            // at its rest it is the static drawing
            let end = still(Some(hud::HUB_REST));
            assert_eq!(end.len(), rest.len());
            for (a, b) in end.iter().zip(&rest) {
                assert_eq!((a.x, a.y, a.w, a.opacity), (b.x, b.y, b.w, b.opacity));
            }
            // the dialog's tables: wiped 2/9 a step, faded 1, 0.55, 0.72, 0.9
            assert_eq!(hud::hub_at(0), (2.0 / 9.0, 1.0, 0.0));
            assert_eq!(hud::hub_at(1), (4.0 / 9.0, 0.55, -12.0 * hud::CARD_K));
            assert_eq!(hud::hub_at(4), (1.0, 1.0, -5.0 * hud::CARD_K));
        }
    }

    /// The gauge's card: its badge and letters (the name) play the line, its
    /// bars and rows (the body) the picker's entrance, not before it starts.
    #[test]
    fn the_gauges_card_plays_the_line_then_the_entrance() {
        for k in [1.0, 1.25, 1.5] {
            let (c, h) = gauge_card(k);
            let rest = at_rest(&c, &h);
            let (cl0, label0) = (ink_of(&rest, "CL"), ink_of(&rest, "5H"));
            for step in 0..=hud::LINE_REST {
                let out = face_hud(
                    &c,
                    look("dark"),
                    &h,
                    1.0,
                    Some(Appear {
                        line: step,
                        body: Some(hud::HUB_REST),
                    }),
                );
                let (nx, na, bloom) = hud::line_at(step);
                let what = format!("step {step} at {k}");
                let cl = ink_of(&out, "CL");
                assert!(
                    (f64::from(cl.x - cl0.x) - hud::dev(nx, k)).abs() < 1e-5,
                    "{what}"
                );
                assert!((f64::from(cl.opacity) - na).abs() < 1e-6, "{what}");
                assert!(whole_px(cl.x, k), "{what}");
                let blooms = out.len() - rest.len();
                assert_eq!(
                    blooms,
                    if step < hud::LINE_REST && bloom > 0.0 {
                        16
                    } else {
                        0
                    }
                );
                // the body does not move with the line
                assert_eq!(ink_of(&out, "5H").x, label0.x, "{what}");
            }
            for step in 0..=hud::HUB_REST {
                let out = face_hud(
                    &c,
                    look("dark"),
                    &h,
                    1.0,
                    Some(Appear {
                        line: hud::TYPE_REST,
                        body: Some(step),
                    }),
                );
                let (_, fade, slide) = hud::hub_at(step);
                let what = format!("step {step} at {k}");
                let l = ink_of(&out, "5H");
                // (the label stands at the bars' right now, where an f32 is
                // good to 1e-4)
                assert!(
                    (f64::from(l.x - label0.x) - hud::dev(slide, k)).abs() < 1e-4,
                    "{what}"
                );
                assert!((f64::from(l.opacity) - fade).abs() < 1e-6, "{what}");
                // (the rows' own places are the static drawing's, not whole: the shift is)
                assert!(whole_px(l.x - label0.x, k), "{what}");
                assert_eq!(l.y, label0.y, "{what}: no vertical motion");
                assert_eq!(ink_of(&out, "CL").x, cl0.x, "{what}: the titles stay");
            }
            // before the body starts: the badge's letters alone
            let out = face_hud(
                &c,
                look("dark"),
                &h,
                1.0,
                Some(Appear {
                    line: hud::TYPE_REST,
                    body: None,
                }),
            );
            assert!(!out.iter().any(|p| p.kind == 1 && p.text == "5H"));
            assert!(out.iter().any(|p| p.kind == 1 && p.text == "CL"));
        }
    }

    /// The titles from the moment shown, the body from the moment given.
    #[test]
    fn the_appear_is_the_dialogs_clock() {
        let wait = 800;
        let (shown, body) = (10_000, Some(10_000 + wait));
        // the line from the start; the body not before its time
        assert_eq!(appear(shown, body, shown).line, 0);
        assert_eq!(appear(shown, body, shown + hud::step_at(3)).line, 3);
        assert_eq!(appear(shown, body, shown + 5_000).line, hud::TYPE_REST);
        assert_eq!(appear(shown, body, shown + wait - 1).body, None);
        assert_eq!(appear(shown, body, shown + wait).body, Some(0));
        assert_eq!(
            appear(shown, body, shown + wait + hud::step_at(2)).body,
            Some(2)
        );
        assert_eq!(appear(shown, body, shown + 60_000), Appear::REST);
        // no body time yet: none
        assert_eq!(appear(shown, None, shown + 60_000).body, None);
        // a clock behind the start is the first step
        assert_eq!(appear(shown, body, shown - 50).line, 0);
    }

    /// A frame is asked for only while something runs: the titles' next
    /// step, the body's start and its next step; none at rest.
    #[test]
    fn frames_are_asked_for_only_while_the_appear_runs() {
        let shown = 10_000;
        // the titles: the next step, one 30th later, until their last
        assert_eq!(
            appear_wake(shown, None, shown),
            hud::next_step(shown, hud::TYPE_REST, shown)
        );
        assert_eq!(
            appear_wake(shown, None, shown),
            Some(shown + hud::step_at(1))
        );
        let last = shown + hud::step_at(hud::TYPE_REST);
        assert_eq!(appear_wake(shown, None, last - 1), Some(last));
        assert_eq!(appear_wake(shown, None, last), None);
        // a body to come: awake for its start, then its steps, then at rest
        let body = Some(shown + 800);
        assert_eq!(appear_wake(shown, body, last), Some(shown + 800));
        assert_eq!(
            appear_wake(shown, body, shown + 800),
            Some(shown + 800 + hud::step_at(1))
        );
        let end = shown + 800 + hud::step_at(hud::HUB_REST);
        assert_eq!(appear_wake(shown, body, end - 1), Some(end));
        assert_eq!(appear_wake(shown, body, end), None);
    }

    // ---- the tracker's motion over a card's life (Quest)

    fn quest_of(items: &[(&str, &str)], at: i64) -> Quest {
        let mut q = Quest::default();
        q.update(&todos(items), at, true);
        q
    }

    fn rows(q: &Quest, now: i64) -> Vec<Fx> {
        q.motion(now, true).map(|m| m.rows).unwrap_or_default()
    }

    #[test]
    fn a_done_rows_phases_by_the_clock() {
        let at = |ms| pose(Mark::Done, Fx::Complete(ms));
        // blinking: on at 50 ms, the empty box in the off at 330 ms, on again
        assert_eq!((at(50).badge, at(50).bar), (Badge::Filled, 1.0));
        assert_eq!((at(330).badge, at(330).bar), (Badge::Outline, 0.0));
        assert_eq!(at(450).badge, Badge::Filled);
        // the icon out by 2.0 s, plain green after, flickering a little
        assert_eq!(at(1982).badge, Badge::Outline);
        assert_eq!((at(2014).badge, at(2014).bar), (Badge::None, 0.0));
        assert_eq!(at(2110).alpha, 0.5);
        assert_eq!(at(2200).alpha, 1.0);
        // at rest by 2.9 s, and it stays: the exit is never driven
        let mut q = quest_of(&[("a", "doing")], 0);
        q.update(&todos(&[("a", "done")]), 1000, true);
        assert_eq!(rows(&q, 1100), [Fx::Complete(100)]);
        assert_eq!(rows(&q, 2200), [Fx::Complete(1200)]);
        assert!(q.motion(4000, true).is_none());
    }

    #[test]
    fn a_row_arrives_over_a_quarter_second() {
        let mut q = quest_of(&[("a", "todo")], 0);
        // the list's first sight has no motion of its own
        assert!(q.motion(100, true).is_none());
        q.update(&todos(&[("a", "todo"), ("b", "doing")]), 1000, true);
        let p = |ms: i64| match rows(&q, 1000 + ms)[1] {
            Fx::FadeIn(k) => pose(Mark::Doing, Fx::FadeIn(k)),
            f => panic!("{f:?}"),
        };
        let (s, mid) = (p(0), p(125));
        assert_eq!((s.dx, s.alpha, s.bang), (SLIDE_IN, 0.25, false));
        // half the time, three quarters of the way by the ease-out
        assert!((mid.dx - SLIDE_IN * 0.25).abs() < 1e-9);
        assert!((mid.alpha - (0.25 + 0.75 * 0.75)).abs() < 1e-9);
        assert!(mid.bang && mid.glow == 0.0);
        // at 0.25 s it is at rest, and the row before it never moved
        assert!(q.motion(1250, true).is_none());
        assert_eq!(rows(&q, 1100)[0], Fx::Rest);
    }

    /// The tracker's first list has no fade of its own now: the card's
    /// appear (`Appear`) is what shows it, so the Quest has no motion until
    /// a row changes.
    #[test]
    fn the_first_list_has_no_motion_of_its_own() {
        let q = quest_of(&[("a", "doing")], 5000);
        assert!(q.motion(5000, true).is_none());
        assert!(q.motion(5250, true).is_none());
    }

    #[test]
    fn the_diff_finds_what_changed() {
        let mut q = quest_of(&[("a", "doing"), ("b", "todo"), ("c", "todo")], 0);
        // a done, b doing, c unchanged
        q.update(
            &todos(&[("a", "done"), ("b", "doing"), ("c", "todo")]),
            1000,
            true,
        );
        let r = rows(&q, 1010);
        assert!(matches!(r[0], Fx::Complete(10)) && matches!(r[1], Fx::FadeIn(_)));
        assert_eq!(r[2], Fx::Rest);
        // a later model without a change keeps the motion it began
        q.update(
            &todos(&[("a", "done"), ("b", "doing"), ("c", "todo")]),
            1500,
            true,
        );
        assert!(matches!(rows(&q, 1700)[0], Fx::Complete(700)));
        assert_eq!(rows(&q, 1700)[1], Fx::Rest);
        // a new row arrives; one that went back to todo does not move
        q.update(
            &todos(&[("a", "done"), ("b", "todo"), ("c", "todo"), ("d", "todo")]),
            4000,
            true,
        );
        let r = rows(&q, 4010);
        assert_eq!((r[1], r[2]), (Fx::Rest, Fx::Rest));
        assert!(matches!(r[3], Fx::FadeIn(_)));
        // the same text twice is told apart by place
        let mut q = quest_of(&[("x", "doing"), ("x", "todo")], 0);
        q.update(&todos(&[("x", "doing"), ("x", "done")]), 500, true);
        let r = rows(&q, 600);
        assert_eq!(r[0], Fx::Rest);
        assert!(matches!(r[1], Fx::Complete(100)));
        // a row moved up the list is still the same row
        let mut q = quest_of(&[("a", "todo"), ("b", "doing")], 0);
        q.update(&todos(&[("b", "doing"), ("a", "todo")]), 500, true);
        assert!(q.motion(510, true).is_none());
    }

    #[test]
    fn a_new_key_starts_afresh_and_no_list_forgets_it() {
        // the app drops the Quest with the key: a default one has no motion
        assert!(Quest::default().motion(0, true).is_none());
        let mut q = quest_of(&[("a", "doing")], 0);
        q.update(&todos(&[("a", "done")]), 5, true);
        assert!(q.motion(10, true).is_some());
        // a model with no todos: forgotten, so the next list is a first one
        q.update(&chat_model(), 1000, true);
        assert_eq!(q, Quest::default());
        q.update(&todos(&[("a", "done")]), 2000, true);
        assert!(q.motion(2100, true).is_none());
    }

    #[test]
    fn reduced_motion_is_the_last_frame_at_once() {
        let mut q = Quest::default();
        q.update(&todos(&[("a", "doing"), ("b", "todo")]), 0, false);
        assert!(q.motion(10, false).is_none());
        q.update(
            &todos(&[("a", "done"), ("b", "doing"), ("c", "todo")]),
            100,
            false,
        );
        assert!(q.motion(110, false).is_none());
        // and even a Quest that did start shows no motion when it is off
        let mut live = quest_of(&[("a", "doing")], 0);
        live.update(&todos(&[("a", "done")]), 5, true);
        assert!(live.motion(10, true).is_some() && live.motion(10, false).is_none());
    }

    #[test]
    fn the_cards_model_is_the_one_for_its_key() {
        let j = r#"{"key":"s:1","at":1,"model":{"Label":"NOW"}}"#;
        assert_eq!(model_of(j, "s:1").unwrap()["Label"], "NOW");
        assert!(model_of(j, "s:2").is_none());
        assert!(model_of(r#"{"key":"s:1","at":1,"model":null}"#, "s:1").is_none());
        assert!(model_of("not json", "s:1").is_none());
    }

    // ---- the real measure, and golden pictures

    #[test]
    fn slints_measure_counts_a_texts_leading_spaces() {
        // line() and flow() count trailing spaces themselves, and rely on
        // the measure for the leading ones
        let (scene_, _win) = scene::golden::scene();
        let m = scene::Measurer::new(&scene_);
        let f = Font::new(12.0);
        let (a, _) = m.size("x", f, None, 0);
        let (b, _) = m.size("  x", f, None, 0);
        assert!(b > a + 4.0, "{a} {b}");
        assert!(space(&m, f) > 2.0);
    }

    fn golden(name: &str, row: &Value, model: Option<&Value>, theme: &str, left: bool, tip: f64) {
        golden_in(name, row, model, theme, left, tip, true);
    }

    /// golden, the card `open` or shut.
    #[allow(clippy::too_many_arguments)]
    fn golden_in(
        name: &str,
        row: &Value,
        model: Option<&Value>,
        theme: &str,
        left: bool,
        tip: f64,
        open: bool,
    ) {
        let (scene_, win) = scene::golden::scene();
        let m = scene::Measurer::new(&scene_);
        let wall = |ms| utc(ms);
        let said = Said {
            kind: "done".into(),
            tone: "dim".into(),
            text: "opened 'Fix the build'".into(),
            about: "s:1".into(),
            word: String::new(),
        };
        let mut inp = input(row, model, &wall);
        inp.look = look(theme);
        inp.open = open;
        inp.said = Some(&said);
        let c = build(&inp, &m).unwrap();
        let (prims, _) = face(&c, inp.look, 1.0, left, tip);
        let (w, h) = (WIDTH as u32, c.height.ceil() as u32);
        scene::show(&scene_, prims);
        let rgb = scene::golden::render(&scene_, &win, w, h);
        scene::golden::check(name, w, h, &rgb);
    }

    #[test]
    fn golden_card_usage_right() {
        golden("card-usage-right", &gauge(false), None, "dark", false, 60.0);
    }

    #[test]
    fn golden_card_usage_others_light() {
        let mut row = gauge(true);
        row["others"] = json!([hud_gauge()["usage"], pace_gauge()["usage"]]);
        row["others"][0]["provider"] = json!("Codex");
        row["others"][1]["provider"] = json!("Copilot");
        golden("card-usage-others-light", &row, None, "light", true, 30.0);
    }

    #[test]
    fn golden_card_notice_left() {
        let row = json!({ "key": "ask", "kind": "ask", "word": "CONTINUE?", "tone": "cutoff",
            "text": "the limit was over at 13:00 \u{00B7} 2 can continue\nFix the build\nPort the card" });
        golden("card-notice-left", &row, None, "dark", true, 20.0);
    }

    /// Panel view's three cards that ask, their answers at the foot.
    #[test]
    fn golden_card_answers() {
        for (name, row, theme, lit, sent) in [
            ("card-ask-replies", ask_row(), "dark", Some("ask-go"), None),
            (
                "card-reload-replies-light",
                reload_row(),
                "light",
                None,
                None,
            ),
            (
                "card-task-replies",
                held_row(),
                "dark",
                None,
                Some("task-clear"),
            ),
        ] {
            let (scene_, win) = scene::golden::scene();
            let m = scene::Measurer::new(&scene_);
            let wall = |ms| utc(ms);
            let rs = model::card_replies(&row);
            let mut inp = input(&row, None, &wall);
            inp.look = look(theme);
            inp.replies = &rs;
            inp.reply_lit = lit;
            inp.reply_sent = sent;
            let c = build(&inp, &m).unwrap();
            let (prims, _) = face(&c, inp.look, 1.0, true, 20.0);
            let (w, h) = (WIDTH as u32, c.height.ceil() as u32);
            scene::show(&scene_, prims);
            let rgb = scene::golden::render(&scene_, &win, w, h);
            scene::golden::check(name, w, h, &rgb);
        }
    }

    #[test]
    fn golden_card_chat_right() {
        golden(
            "card-chat-right",
            &chat_row(),
            Some(&chat_model()),
            "dark",
            false,
            30.0,
        );
    }

    /// Ten turns: the newest at the foot of the view, the bar right of it.
    #[test]
    fn golden_card_chat_talk() {
        golden(
            "card-chat-talk",
            &chat_row(),
            Some(&talk_model()),
            "dark",
            false,
            30.0,
        );
    }

    /// A VS Code task's card: its name, the state, what comes after it.
    #[test]
    fn golden_card_task() {
        let row = json!({ "key": "t:7:1", "kind": "task", "status": "running", "project": "web",
            "stateWords": "running", "title": "Package", "detail": "then Install, Reload window", "cwd": "C:/w/web",
            "since": NOW - 95_000 });
        golden("card-task", &row, None, "dark", false, 30.0);
    }

    /// One that failed: its exit code, in red.
    #[test]
    fn golden_card_task_failed() {
        let row = json!({ "key": "t:7:1", "kind": "task", "status": "cutoff", "project": "web",
            "stateWords": "failed, exit 3", "title": "Package", "detail": "failed, exit 3",
            "exitCode": 3, "cwd": "C:/w/web", "since": NOW - 95_000 });
        golden("card-task-failed", &row, None, "dark", false, 30.0);
    }

    /// The line under the head: the branch, and the percent in amber.
    #[test]
    fn golden_card_chat_context() {
        golden(
            "card-chat-context",
            &context_row("branch feature/context-on-the-card", 190_000),
            Some(&chat_model()),
            "dark",
            false,
            30.0,
        );
    }

    /// A detached HEAD and a context with no ceiling, short enough to share
    /// a line: no bar, on the shut card.
    #[test]
    fn golden_card_chat_detached() {
        let mut row = context_row("detached at 1a2b3c4", 155_000);
        row["ctx"] = json!({ "used": 155_000, "ceiling": null, "compacts": false });
        golden_in(
            "card-chat-detached",
            &row,
            Some(&chat_model()),
            "light",
            false,
            30.0,
            false,
        );
    }

    /// The same on Character view's card, in red.
    #[test]
    fn golden_card_hud_context() {
        hud_golden(
            "card-hud-context",
            &context_row("branch main", 240_000),
            Some(&chat_model()),
            &Value::Null,
            None,
        );
    }

    /// The line's three parts, the mode in red.
    #[test]
    fn golden_card_chat_mode() {
        let mut row = context_row("branch main", 190_000);
        row["modeSaid"] = json!({ "word": "Bypass", "loose": true });
        golden(
            "card-chat-mode",
            &row,
            Some(&chat_model()),
            "dark",
            false,
            30.0,
        );
    }

    #[test]
    fn golden_card_chat_mode_light() {
        let mut row = context_row("branch main", 190_000);
        row["modeSaid"] = json!({ "word": "Bypass", "loose": true });
        golden(
            "card-chat-mode-light",
            &row,
            Some(&chat_model()),
            "light",
            false,
            30.0,
        );
    }

    /// The same on Character view's card, the mode not loose.
    #[test]
    fn golden_card_hud_mode() {
        let mut row = context_row("branch main", 155_000);
        row["modeSaid"] = json!({ "word": "Accept edits", "loose": false });
        hud_golden(
            "card-hud-mode",
            &row,
            Some(&chat_model()),
            &Value::Null,
            None,
        );
    }

    #[test]
    fn golden_card_chat_compact_right() {
        golden_in(
            "card-chat-compact-right",
            &chat_row(),
            None,
            "dark",
            false,
            30.0,
            false,
        );
    }

    /// Character view's card for `row`, its head from `hud::card_head`, drawn
    /// whole at its own width (Card::hud_width).
    fn hud_golden(
        name: &str,
        row: &Value,
        model: Option<&Value>,
        snap: &Value,
        timed: Option<(i64, i64)>,
    ) {
        hud_golden_moving(name, row, model, snap, timed, None);
    }

    /// hud_golden with the tracker caught in `motion`.
    fn hud_golden_moving(
        name: &str,
        row: &Value,
        model: Option<&Value>,
        snap: &Value,
        timed: Option<(i64, i64)>,
        motion: Option<Motion>,
    ) {
        hud_golden_in(name, row, model, snap, timed, motion, true);
    }

    /// hud_golden_moving, the card `open` or shut.
    fn hud_golden_in(
        name: &str,
        row: &Value,
        model: Option<&Value>,
        snap: &Value,
        timed: Option<(i64, i64)>,
        motion: Option<Motion>,
        open: bool,
    ) {
        hud_golden_on(name, row, model, snap, timed, motion, open, None);
    }

    /// hud_golden_in over `ground`, an opaque colour, where the scene is
    /// not the black the others are drawn on: a bright wallpaper, which a
    /// yellow ink needs its shade to be read on.
    #[allow(clippy::too_many_arguments)]
    fn hud_golden_on(
        name: &str,
        row: &Value,
        model: Option<&Value>,
        snap: &Value,
        timed: Option<(i64, i64)>,
        motion: Option<Motion>,
        open: bool,
        ground: Option<u32>,
    ) {
        let (scene_, win) = scene::golden::scene();
        let m = scene::Measurer::new(&scene_);
        let wall = |ms| utc(ms);
        let colours = crate::hud::Colours::of(look("dark"), &Default::default());
        let mut inp = input(row, model, &wall);
        inp.look = crate::look::hud_card();
        inp.head = Some(crate::hud::hover_head(&colours, row, snap, NOW, timed));
        inp.motion = motion;
        inp.open = open;
        let c = build(&inp, &m).unwrap();
        let mut prims = face_hud(&c, inp.look, inp.head.as_ref().unwrap(), 1.0, None);
        let (w, h) = (c.hud_width() as u32, c.height.ceil() as u32);
        if let Some(g) = ground {
            let back = scene::rect(0.0, 0.0, f64::from(w), f64::from(h), 0.0, g, 0, 0.0);
            prims.insert(0, back);
        }
        scene::show(&scene_, prims);
        let rgb = scene::golden::render(&scene_, &win, w, h);
        scene::golden::check(name, w, h, &rgb);
    }

    /// The keys under Character view's card, ARCHIVE held more than half
    /// way, DELETE refused and dim, on the game's dark: cyan discs, red
    /// capitals, a ring and a notch round the two that are held.
    #[test]
    fn golden_card_keys() {
        let (scene_, win) = scene::golden::scene();
        let m = scene::Measurer::new(&scene_);
        let key = |id, letter, name, lit, hold| Key {
            id,
            letter,
            name,
            lit,
            hold,
        };
        let ks = [
            key("key:open", "F", "OPEN", 1.0, None),
            key("key:read", "R", "UNREAD", 1.0, None),
            key("key:archive", "Z", "ARCHIVE", 1.0, Some(0.6)),
            key("key:delete", "X", "DELETE", 0.35, Some(0.0)),
        ];
        let (mut prims, right) = keys(&ks, 0.0, &m, crate::hud::face(&m), 1.0, 1.0);
        let (w, h) = (right.ceil() as u32, KEYS_H as u32);
        let back = scene::rect(
            0.0,
            0.0,
            f64::from(w),
            f64::from(h),
            0.0,
            0xFF0A_0408,
            0,
            0.0,
        );
        prims.insert(0, back);
        let hits: Vec<_> = prims
            .iter()
            .filter(|p| p.kind == 3)
            .map(|p| p.id.to_string())
            .collect();
        assert_eq!(hits, ["key:open", "key:read", "key:archive", "key:delete"]);
        scene::show(&scene_, prims);
        let rgb = scene::golden::render(&scene_, &win, w, h);
        scene::golden::check("card-keys", w, h, &rgb);
    }

    #[test]
    fn golden_card_hud_ask() {
        let row = json!({ "key": "ask", "kind": "ask", "word": "CONTINUE?", "tone": "cutoff", "count": 2,
            "text": "the limit was over at 13:00 \u{00B7} 2 can continue\nFix the build\nPort the card" });
        // 15 s of a 30 s timer left: half the bar
        let snap = json!({ "header": { "ask": { "count": 2, "deadline": NOW + 15_000 } } });
        hud_golden(
            "card-hud-ask",
            &row,
            None,
            &snap,
            Some((NOW + 15_000, NOW - 15_000)),
        );
    }

    /// Only a note that warns has the triangle; one that only tells has the arrow.
    #[test]
    fn a_warning_notes_card_has_the_attention_mark() {
        let colours = crate::hud::Colours::of(look("dark"), &Default::default());
        for (tone, warns) in [
            ("warn", true),
            ("error", true),
            ("idle", false),
            ("", false),
        ] {
            let row = json!({ "key": "notice:m", "kind": "notice", "word": "W", "tone": tone, "text": "t" });
            let h = crate::hud::card_head(&colours, &row, &Value::Null, NOW, None);
            assert_eq!(matches!(h.glyph, Glyph::Warn), warns, "{tone}");
        }
    }

    /// A status box's card: the memory tile's while a program leaks, a few
    /// words as narrow as they are.
    #[test]
    fn golden_card_hud_status() {
        let row = json!({ "key": "notice:leak:0", "kind": "notice", "word": "LEAK", "tone": "warn",
            "text": "92% used\nnode grew 3 GB in 12 min" });
        hud_golden("card-hud-status", &row, None, &Value::Null, None);
    }

    /// The memory tile's with nothing leaking: the figure is all it has.
    #[test]
    fn golden_card_hud_memory() {
        let row = json!({ "key": "notice:memory", "kind": "notice", "word": "MEMORY", "tone": "warn",
            "text": "92% used" });
        hud_golden("card-hud-memory", &row, None, &Value::Null, None);
    }

    /// The reload tile's: which window, by the boxed arrow.
    #[test]
    fn golden_card_hud_reload() {
        let row = json!({ "key": "notice:reload:1", "kind": "notice", "word": "RELOAD", "tone": "dim",
            "text": "Chat-Session-Agent-Mk5" });
        hud_golden("card-hud-reload", &row, None, &Value::Null, None);
    }

    #[test]
    fn golden_card_hud_usage() {
        let u = json!({ "provider": "Claude", "status": "2m ago", "stale": false, "windows": [
            { "label": "5h", "percent": 82, "severity": "warning", "resetsAt": NOW + 2 * 3_600_000 },
            { "label": "week", "percent": 41, "severity": "normal", "resetsAt": NOW + 3 * 86_400_000 },
            { "label": "Fable week", "percent": 55, "severity": "normal", "resetsAt": NOW + 4 * 86_400_000 }] });
        // the hover card: USAGE //, then the usage's text line, boxed
        hud_golden(
            "card-hud-usage",
            &crate::panel::usage_row(&u),
            None,
            &Value::Null,
            None,
        );
    }

    /// The same card with a 5h and a week running out: their percents in
    /// red, each with when.
    #[test]
    fn golden_card_hud_usage_pace() {
        let u = json!({ "provider": "Claude", "status": "2m ago", "stale": false, "at": NOW, "windows": [
            { "label": "5h", "percent": 62, "severity": "normal", "resetsAt": NOW + 3 * 3_600_000 },
            { "label": "week", "percent": 60, "severity": "normal", "resetsAt": NOW + 4 * 86_400_000 },
            { "label": "Fable week", "percent": 40, "severity": "normal", "resetsAt": NOW + 4 * 86_400_000 }] });
        hud_golden(
            "card-hud-usage-pace",
            &crate::panel::usage_row(&u),
            None,
            &Value::Null,
            None,
        );
    }

    #[test]
    fn golden_card_hud_compact() {
        // the tracker's own sample: a quest's name over its objective
        let mut row = titled("Meet Hanako at Embers.");
        row["project"] = json!("Nocturne OP55N1");
        hud_golden_in(
            "card-hud-compact",
            &row,
            None,
            &Value::Null,
            None,
            None,
            false,
        );
    }

    #[test]
    fn golden_card_hud_compact_light() {
        // the same card over a near-white scene (the game's brightest): the
        // yellow reads by its shade, not by the black behind it
        let mut row = titled("Meet Hanako at Embers.");
        row["project"] = json!("Nocturne OP55N1");
        hud_golden_on(
            "card-hud-compact-light",
            &row,
            None,
            &Value::Null,
            None,
            None,
            false,
            Some(0xFFF8F8F8),
        );
    }

    #[test]
    fn golden_card_hud_cutoff() {
        let row = json!({ "key": "s:1", "kind": "session", "provider": "claude", "status": "cutoff",
            "project": "chatoverlay", "title": "Fix the build", "since": NOW - 3_600_000,
            "resetsAt": NOW + 25 * 60_000 });
        let md = json!({ "Project": "chatoverlay", "Title": "Fix the build on the release branch, then ship it to everyone who asked",
            "Label": "CUT OFF", "Tone": "cutoff", "Tool": "", "What": "the limit was reached, back at 09:18", "From": null, "At": "",
            "Steps": [{ "Tool": "Edit", "What": "src/card.rs" }],
            "Tasks": "2 of 5 \u{00B7} Write the card",
            "Turns": [{ "Who": "CLAUDE", "At": "13:03", "Text": "The card is in card.rs: the usage line, the marker's words and a chat's state." },
                { "Who": "CALL", "At": "13:03", "Tool": "Edit", "What": "src/card.rs" }] });
        // 25 of the hour's minutes to the reset
        hud_golden("card-hud-cutoff", &row, Some(&md), &Value::Null, None);
    }

    /// A cut-off chat's card in Panel view, its one answer (continue)
    /// hovered: lit green and stronger, the way a game phone lights the
    /// reply under the pointer.
    #[test]
    fn golden_card_chat_cutoff_reply() {
        let (scene_, win) = scene::golden::scene();
        let m = scene::Measurer::new(&scene_);
        let (row, md) = (cut_row(), cut_model());
        let wall = |ms| utc(ms);
        let rs = [reply(
            "continue",
            chatq_core::jobstore::CONTINUE_TEXT,
            false,
        )];
        let mut inp = input(&row, Some(&md), &wall);
        inp.replies = &rs;
        inp.reply_lit = Some("continue");
        let c = build(&inp, &m).unwrap();
        let (prims, _) = face(&c, inp.look, 1.0, false, 30.0);
        let (w, h) = (WIDTH as u32, c.height.ceil() as u32);
        scene::show(&scene_, prims);
        let rgb = scene::golden::render(&scene_, &win, w, h);
        scene::golden::check("card-chat-cutoff-reply", w, h, &rgb);
    }

    /// A reply just clicked, in both views: the hourglass where "sending…"
    /// was.
    #[test]
    fn golden_card_cutoff_sent() {
        for hud in [false, true] {
            let (scene_, win) = scene::golden::scene();
            let m = scene::Measurer::new(&scene_);
            let (row, md) = (cut_row(), cut_model());
            let wall = |ms| utc(ms);
            let rs = queued_pair();
            let mut inp = input(&row, Some(&md), &wall);
            inp.replies = &rs;
            inp.reply_sent = Some("dont");
            let (prims, w, h) = if hud {
                let colours = crate::hud::Colours::of(look("dark"), &Default::default());
                inp.look = crate::look::hud_card();
                inp.head = Some(crate::hud::hover_head(
                    &colours,
                    &row,
                    &Value::Null,
                    NOW,
                    None,
                ));
                let c = build(&inp, &m).unwrap();
                let p = face_hud(&c, inp.look, inp.head.as_ref().unwrap(), 1.0, None);
                (p, c.hud_width() as u32, c.height.ceil() as u32)
            } else {
                let c = build(&inp, &m).unwrap();
                let p = face(&c, inp.look, 1.0, false, 30.0).0;
                (p, WIDTH as u32, c.height.ceil() as u32)
            };
            scene::show(&scene_, prims);
            let rgb = scene::golden::render(&scene_, &win, w, h);
            let view = if hud { "card-hud-" } else { "card-chat-" };
            scene::golden::check(&format!("{view}cutoff-sent"), w, h, &rgb);
        }
    }

    /// Character view's card of a row waiting to go: the queued prompt
    /// with its check and Don't continue lit, with its key disc.
    #[test]
    fn golden_card_hud_cutoff_replies() {
        let (scene_, win) = scene::golden::scene();
        let m = scene::Measurer::new(&scene_);
        let (row, md) = (cut_row(), cut_model());
        let wall = |ms| utc(ms);
        let colours = crate::hud::Colours::of(look("dark"), &Default::default());
        let rs = queued_pair();
        let mut inp = input(&row, Some(&md), &wall);
        inp.look = crate::look::hud_card();
        inp.head = Some(crate::hud::hover_head(
            &colours,
            &row,
            &Value::Null,
            NOW,
            None,
        ));
        inp.replies = &rs;
        inp.reply_lit = Some("dont");
        let c = build(&inp, &m).unwrap();
        let prims = face_hud(&c, inp.look, inp.head.as_ref().unwrap(), 1.0, None);
        let (w, h) = (c.hud_width() as u32, c.height.ceil() as u32);
        scene::show(&scene_, prims);
        let rgb = scene::golden::render(&scene_, &win, w, h);
        scene::golden::check("card-hud-cutoff-replies", w, h, &rgb);
    }

    /// The message box as it is in the golden pictures: empty with a message
    /// queued, words and picks and a file with several queued, the tray
    /// unfolded, and a list of it open.
    fn boxes() -> [(&'static str, compose::Compose); 6] {
        use compose::{Compose, Pick, Row};
        let row = |name, id, labels: &[&'static str], on: usize| Row {
            name,
            id,
            open: false,
            picks: labels
                .iter()
                .enumerate()
                .map(|(i, &label)| Pick {
                    value: label,
                    label,
                    on: i == on,
                })
                .collect(),
        };
        let empty = Compose {
            to: "Message Claude".into(),
            queued: "1 queued \u{B7} sends 14:05".into(),
            ..Default::default()
        };
        let words = Compose {
            to: "Message Claude".into(),
            text: "Port the card too, and keep the tests as they are".into(),
            focused: true,
            picked: vec!["In 1 h", "Plan", "Opus"],
            files: vec!["layout.png".into()],
            queued: "3 queued \u{B7} next sends 14:05".into(),
            ..Default::default()
        };
        let tray = Compose {
            tray: true,
            rows: vec![
                row(
                    "When",
                    "when",
                    &["Next in line", "In turn", "In 30 min", "In 1 h", "In 2 h"],
                    0,
                ),
                row(
                    "Mode",
                    "mode",
                    &["Same as chat", "Default", "Accept edits", "Auto", "Plan"],
                    4,
                ),
                row(
                    "Model",
                    "model",
                    &["Same as chat", "Opus", "Sonnet", "Haiku"],
                    0,
                ),
                row("Auto-continue", "auto", &["Default", "Always", "Never"], 0),
            ],
            hint: "plan mode only reads and answers with a plan".into(),
            ..words.clone()
        };
        let mut list = tray.clone();
        list.rows[1].open = true;
        let sending = Compose {
            sending: true,
            ..words.clone()
        };
        let queued = Compose {
            text: String::new(),
            focused: false,
            said: Some((
                "queued #12 for 'Fix the build' with 2 files (1 KB): a.png, b.png".into(),
                false,
            )),
            ..words.clone()
        };
        [
            ("box", empty),
            ("box-words", words),
            ("box-tray", tray),
            ("box-list", list),
            ("box-sending", sending),
            ("box-queued", queued),
        ]
    }

    /// The message box's words are the scene's input, laid as the app lays
    /// it (App::compose_place).
    fn box_words(sc: &scene::Scene, prims: &[Prim], c: &compose::Compose, l: &Look) {
        let b = prims.iter().find(|p| p.id == compose::BOX).unwrap();
        let (px, py) = (compose::PAD_X as f32, compose::PAD_Y as f32);
        let at = [b.x + px, b.y + py, b.w - 2.0 * px, b.h - 2.0 * py].map(f64::from);
        sc.set_ed_text(c.text.as_str().into());
        scene::show_input(sc, Some((at, b.opacity)), l.argb("text"), 0);
    }

    /// The chat's card with the message box, in both views: the queue's line
    /// over the box, the picks as chips, the tray.
    #[test]
    fn golden_card_box() {
        for (name, b) in boxes() {
            for hud in [false, true] {
                let (scene_, win) = scene::golden::scene();
                let m = scene::Measurer::new(&scene_);
                let (row, md) = (chat_row(), chat_model());
                let wall = |ms| utc(ms);
                let mut inp = input(&row, Some(&md), &wall);
                inp.compose = Some(&b);
                let (prims, w, h) = if hud {
                    let colours = crate::hud::Colours::of(look("dark"), &Default::default());
                    inp.look = crate::look::hud_card();
                    inp.head = Some(crate::hud::hover_head(
                        &colours,
                        &row,
                        &Value::Null,
                        NOW,
                        None,
                    ));
                    let c = build(&inp, &m).unwrap();
                    let p = face_hud(&c, inp.look, inp.head.as_ref().unwrap(), 1.0, None);
                    (p, c.hud_width() as u32, c.height.ceil() as u32)
                } else {
                    let c = build(&inp, &m).unwrap();
                    let p = face(&c, inp.look, 1.0, false, 30.0).0;
                    (p, WIDTH as u32, c.height.ceil() as u32)
                };
                box_words(&scene_, &prims, &b, inp.look);
                scene::show(&scene_, prims);
                let rgb = scene::golden::render(&scene_, &win, w, h);
                let view = if hud { "card-hud-" } else { "card-" };
                scene::golden::check(&format!("{view}{name}"), w, h, &rgb);
            }
        }
    }

    fn choice_q(head: &str, text: &str, multi: bool, options: &[(&str, &str)]) -> ask::AskQ {
        ask::AskQ {
            head: head.into(),
            text: text.into(),
            multi,
            options: options
                .iter()
                .map(|&(l, a)| (l.to_string(), a.to_string()))
                .collect(),
        }
    }

    fn branch_q() -> ask::AskQ {
        choice_q(
            "Branch",
            "Which branch should the fix go to?",
            false,
            &[
                ("main", "Goes out with the next release"),
                (
                    "release",
                    "Goes out today, and is merged back to main after",
                ),
                ("A new branch", "You merge it yourself"),
            ],
        )
    }

    fn checks_q() -> ask::AskQ {
        choice_q(
            "Checks",
            "Which checks should run first?",
            true,
            &[
                ("Unit tests", "40 seconds"),
                ("Lint", "10 seconds"),
                ("The browser tests", "6 minutes"),
            ],
        )
    }

    fn choice(questions: Vec<ask::AskQ>, picks: Vec<Vec<usize>>) -> ask::AskView {
        ask::AskView {
            rid: "r1".into(),
            questions,
            picks,
            ..Default::default()
        }
    }

    /// Enough options that the bubble alone is taller than the talk's view.
    fn tall_choice() -> ask::AskView {
        let labels: Vec<String> = (1..=14).map(|i| format!("Option {i}")).collect();
        let options: Vec<(&str, &str)> = labels.iter().map(|l| (l.as_str(), "About it")).collect();
        let q = choice_q("Files", "Which files should go?", true, &options);
        choice(vec![q], vec![vec![0]])
    }

    fn asking_row() -> Value {
        json!({ "key": "s:1", "kind": "session", "provider": "claude", "status": "waiting",
            "project": "webshop", "title": "Fix the login redirect", "since": NOW - 95_000 })
    }

    fn asking_model(answer: Option<&str>) -> Value {
        let mut turns = vec![
            json!({ "Who": "YOU", "At": "14:02", "Text": "The login page sends people back to the wrong place. Fix it." }),
            json!({ "Who": "CALL", "At": "14:03", "Tool": "Read", "What": "src/login.ts" }),
            json!({ "Who": "CLAUDE", "At": "14:09", "Text": "Found it: the return address is dropped on a second try." }),
        ];
        if let Some(a) = answer {
            turns.push(json!({ "Who": "YOU", "At": "14:10", "Text": a }));
        }
        let tool = if answer.is_some() { "" } else { "Asks" };
        json!({ "Project": "webshop", "Title": "Fix the login redirect",
            "Label": "WAITS", "Tone": "waiting", "Tool": tool,
            "What": if answer.is_some() { "" } else { "Which branch should the fix go to?" },
            "From": null, "At": "", "Tasks": "2 of 5 \u{00B7} Write the fix", "Turns": turns })
    }

    fn choice_card(v: &ask::AskView, scroll: f64) -> Card {
        let (row, md) = (asking_row(), asking_model(None));
        let wall = |ms| utc(ms);
        let mut inp = input(&row, Some(&md), &wall);
        inp.ask = Some(v);
        inp.scroll = scroll;
        build(&inp, &Fixed).unwrap()
    }

    fn choice_hits(c: &Card) -> Vec<String> {
        c.prims
            .iter()
            .filter(|p| p.kind == 3 && p.id.starts_with("choice:"))
            .map(|p| p.id.to_string())
            .collect()
    }

    fn said(c: &Card, text: &str) -> usize {
        texts(c).iter().filter(|t| *t == text).count()
    }

    #[test]
    fn a_question_is_said_once_and_its_choices_take_hits_while_answerable() {
        let v = choice(vec![branch_q()], vec![vec![]]);
        let c = choice_card(&v, 0.0);
        assert_eq!(said(&c, "Which branch should the fix go to?"), 1);
        assert_eq!(said(&c, "Asks"), 0);
        assert_eq!(said(&c, "Hmm, maybe"), 1);
        assert_eq!(said(&c, "Hold to send"), 0);
        assert_eq!(said(&c, "Go ahead with that."), 0);
        // the bubble first, the rows over it
        assert_eq!(
            choice_hits(&c),
            [
                "choice:r1:send",
                "choice:r1:0:0",
                "choice:r1:0:1",
                "choice:r1:0:2"
            ]
        );
        let picked = choice(vec![branch_q()], vec![vec![1]]);
        let p = choice_card(&picked, 0.0);
        for t in ["I'd go with", "Hold to send", "Go ahead with that."] {
            assert_eq!(said(&p, t), 1, "{t}");
        }
        assert_eq!(p.height, c.height, "the hint's and the end's room is kept");
        for v in [
            ask::AskView {
                sent: ask::Sent::Sending,
                ..picked.clone()
            },
            ask::AskView {
                rid: String::new(),
                why: "Answer it in the terminal.".into(),
                ..picked.clone()
            },
        ] {
            let c = choice_card(&v, 0.0);
            assert!(choice_hits(&c).is_empty());
            assert_eq!(said(&c, "Hold to send"), 0);
        }
    }

    #[test]
    fn several_questions_lead_with_their_headers() {
        let v = choice(vec![branch_q(), checks_q()], vec![vec![1], vec![0, 2]]);
        let c = choice_card(&v, 0.0);
        assert_eq!(said(&c, "For Branch, I'd go with"), 1);
        assert_eq!(said(&c, "And for Checks,"), 1);
        assert_eq!(said(&c, "Which checks should run first?"), 1);
    }

    /// A choice's words are drawn whole, however many lines they take.
    #[test]
    fn a_long_choice_is_not_cut() {
        let height = |n: usize| {
            let about = "and a second reviewer signs it off ".repeat(n);
            let mut q = branch_q();
            q.options[0].1 = about.clone();
            let c = choice_card(&choice(vec![q], vec![vec![]]), 0.0);
            let p = c.prims.iter().find(|p| p.text.as_str() == about);
            f64::from(p.expect("the description is drawn").h)
        };
        assert!(height(6) > 2.5 * height(1), "{} {}", height(6), height(1));
    }

    #[test]
    fn the_answer_is_drawn_ticked_only_where_its_lines_match() {
        let v = ask::AskView {
            sent: ask::Sent::Done,
            turn: Some("14:10".into()),
            ..choice(vec![branch_q(), checks_q()], vec![vec![1], vec![2, 0]])
        };
        let row = asking_row();
        let wall = |ms| utc(ms);
        for (text, ticked) in [
            ("release\nUnit tests, The browser tests", true),
            ("release\nsomething typed", false),
        ] {
            let md = asking_model(Some(text));
            let mut inp = input(&row, Some(&md), &wall);
            inp.answered = Some(&v);
            let c = build(&inp, &Fixed).unwrap();
            assert_eq!(said(&c, text), usize::from(!ticked), "{text:?}");
            assert_eq!(said(&c, "And for Checks,"), usize::from(ticked));
            assert_eq!(
                said(&c, "Which checks should run first?"),
                usize::from(ticked)
            );
            assert!(choice_hits(&c).is_empty());
            assert_eq!(said(&c, "Hold to send"), 0);
        }
        // the same words said again later are a message, not the answer
        let text = "release\nUnit tests, The browser tests";
        let mut md = asking_model(Some(text));
        let later = json!({ "Who": "YOU", "At": "14:30", "Text": text });
        md["Turns"].as_array_mut().unwrap().push(later);
        let mut inp = input(&row, Some(&md), &wall);
        inp.answered = Some(&v);
        let c = build(&inp, &Fixed).unwrap();
        assert_eq!(said(&c, text), 1);
        let at = |t: &str| f64::from(word(&c, t).y);
        assert!(at("And for Checks,") < at(text), "the older turn is ticked");
    }

    #[test]
    fn copilots_question_is_not_also_a_call_to_allow() {
        let v = ask::AskView {
            rid: String::new(),
            why: "Answer it in the terminal.".into(),
            at: Some(NOW),
            ..choice(vec![branch_q()], vec![vec![]])
        };
        let row = asking_row();
        let wall = |ms| utc(ms);
        let mut md = asking_model(None);
        md["Tool"] = json!("Allow ask_user");
        let mut inp = input(&row, Some(&md), &wall);
        inp.ask = Some(&v);
        let c = build(&inp, &Fixed).unwrap();
        assert_eq!(said(&c, "Allow ask_user"), 0);
        assert_eq!(said(&c, "Which branch should the fix go to?"), 1);
        // and its bubble has the time it was asked
        let now = utc(NOW).format("%H:%M").to_string();
        assert_eq!(said(&c, &now), 1);
    }

    #[test]
    fn a_tall_choice_scrolls_with_the_talk_and_keeps_its_hint_in_view() {
        let v = tall_choice();
        let foot = choice_card(&v, 0.0);
        let opens = foot.talk_opens();
        assert!(opens > 0.0);
        let top_of = |c: &Card| f64::from(word(c, "Hold to send").y);
        let pinned = foot.talk.as_ref().unwrap();
        // scrolled to the foot, the hint is over the view, which starts under it
        assert!(top_of(&foot) < pinned.top);
        let open = choice_card(&v, opens);
        let t = open.talk.as_ref().unwrap();
        assert!((t.top + ask::HINT_H - pinned.top).abs() < 1e-6);
        assert!((top_of(&open) - top_of(&foot)).abs() < 1.0);
        assert_eq!(open.height, foot.height);
    }

    /// Choices of any height leave the card as tall as a long talk does.
    #[test]
    fn choices_never_make_the_card_taller() {
        let row = asking_row();
        let wall = |ms| utc(ms);
        let mut md = asking_model(None);
        for i in 0..20 {
            let said =
                json!({ "Who": "CLAUDE", "At": "14:09", "Text": format!("Step {i} is done.") });
            md["Turns"].as_array_mut().unwrap().push(said);
        }
        let card = |v: Option<&ask::AskView>, scroll: f64| {
            let mut inp = input(&row, Some(&md), &wall);
            inp.ask = v;
            inp.scroll = scroll;
            build(&inp, &Fixed).unwrap()
        };
        let newest = |c: &Card| c.prims.iter().any(|p| p.id.as_str() == "talk:newest");
        let bare = card(None, 0.0).height;
        let one = choice(vec![branch_q()], vec![vec![1]]);
        let two = choice(vec![branch_q(), checks_q()], vec![vec![1], vec![0, 2]]);
        for v in [one, two, tall_choice()] {
            let c = card(Some(&v), 0.0);
            assert!(c.height <= bare + 0.5, "{} over {bare}", c.height);
            let max = c.talk.as_ref().expect("the talk scrolls to them").max;
            // the button to the newest is not over the choices, only where
            // they are scrolled out of view
            assert!(!newest(&card(Some(&v), 5.0)));
            assert!(newest(&card(Some(&v), max)));
        }
    }

    /// The choices in both views, in each of their states.
    #[test]
    fn golden_card_choice() {
        let two = choice(vec![branch_q(), checks_q()], vec![vec![1], vec![0, 2]]);
        let states = [
            ("rest", choice(vec![branch_q()], vec![vec![]])),
            ("picked", choice(vec![branch_q()], vec![vec![1]])),
            (
                "hold",
                ask::AskView {
                    held: 0.6,
                    ..two.clone()
                },
            ),
            (
                "sent",
                ask::AskView {
                    sent: ask::Sent::Sending,
                    ..two.clone()
                },
            ),
            ("several", two),
            (
                "show",
                ask::AskView {
                    rid: String::new(),
                    why: "Answer it in the terminal.".into(),
                    ..choice(vec![branch_q()], vec![vec![]])
                },
            ),
            ("tall", tall_choice()),
        ];
        let asked = utc(NOW).date().and_hms_opt(14, 9, 0).unwrap();
        for (name, v) in &states {
            let v = &ask::AskView {
                at: Some(asked.and_utc().timestamp_millis()),
                ..v.clone()
            };
            // as App::compose_view words it: only one that can be answered
            // asks for another answer
            let open = !v.rid.is_empty() && v.sent == ask::Sent::No;
            let b = compose::Compose {
                to: if open {
                    "Or type another answer".into()
                } else {
                    "Message Claude".into()
                },
                queued: String::new(),
                ..boxes()[0].1.clone()
            };
            for hud in [false, true] {
                let (scene_, win) = scene::golden::scene();
                let m = scene::Measurer::new(&scene_);
                let (row, md) = (asking_row(), asking_model(None));
                let wall = |ms| utc(ms);
                let mut inp = input(&row, Some(&md), &wall);
                inp.ask = Some(v);
                inp.compose = Some(&b);
                let (prims, w, h) = if hud {
                    let colours = crate::hud::Colours::of(look("dark"), &Default::default());
                    inp.look = crate::look::hud_card();
                    inp.head = Some(crate::hud::hover_head(
                        &colours,
                        &row,
                        &Value::Null,
                        NOW,
                        None,
                    ));
                    // a tall one is pictured as it opens, at its top
                    inp.scroll = build(&inp, &m).unwrap().talk_opens();
                    let c = build(&inp, &m).unwrap();
                    let p = face_hud(&c, inp.look, inp.head.as_ref().unwrap(), 1.0, None);
                    (p, c.hud_width() as u32, c.height.ceil() as u32)
                } else {
                    inp.scroll = build(&inp, &m).unwrap().talk_opens();
                    let c = build(&inp, &m).unwrap();
                    let p = face(&c, inp.look, 1.0, false, 30.0).0;
                    (p, WIDTH as u32, c.height.ceil() as u32)
                };
                box_words(&scene_, &prims, &b, inp.look);
                scene::show(&scene_, prims);
                let rgb = scene::golden::render(&scene_, &win, w, h);
                let view = if hud { "card-hud-" } else { "card-" };
                scene::golden::check(&format!("{view}choice-{name}"), w, h, &rgb);
            }
        }
    }

    /// The talk's view in Panel view's card of a chat with nothing running.
    fn idle_view() -> f64 {
        TALK_VIEW + daemons::folded_h(&Fixed, look("dark"), false)
    }

    /// `md` with `n` of a chat's agents and commands running.
    fn daemons_model(mut md: Value, n: usize) -> Value {
        let list = [
            json!({ "Id": "s1", "Kind": "shell", "Name": "Run the overlay's tests", "Model": null, "Tokens": null, "Since": NOW - 137_000 }),
            json!({ "Id": "a1", "Kind": "agent", "Name": "Review the collector", "Model": "Sonnet 5.6", "Tokens": 88_000, "Since": NOW - 65_000 }),
            json!({ "Id": "a2", "Kind": "agent", "Name": "Check every golden picture against the mockup and say which differ", "Model": "Haiku 5.5", "Tokens": 35_921, "Since": NOW - 4_000_000 }),
            json!({ "Id": "w1", "Kind": "workflow", "Name": "review-changes", "Model": null, "Tokens": null, "Since": NOW - 9_000 }),
            json!({ "Id": "a3", "Kind": "agent", "Name": null, "Model": "Opus 5.6", "Tokens": 120_000, "Since": null }),
            json!({ "Id": "t1", "Kind": "task", "Name": "Watch the log", "Model": null, "Tokens": null, "Since": NOW - 30_000 }),
            json!({ "Id": "s2", "Kind": "shell", "Name": "Serve the page", "Model": null, "Tokens": null, "Since": NOW - 30_000 }),
        ];
        md["Daemons"] =
            json!({ "Chat": { "Model": "Opus 5.6", "Tokens": 224_000 }, "List": list[..n] });
        md
    }

    /// What runs in the background is one line until clicked: its hit is the
    /// whole line folded, the header alone opened out, and it stays out of
    /// the talk that scrolls.
    #[test]
    fn a_chats_daemons_are_a_line_that_opens_to_a_row_each() {
        let (row, wall) = (chat_row(), |ms| utc(ms));
        let none = daemons_model(talk_model(), 0);
        let md = daemons_model(talk_model(), 7);
        let open = [daemons::KEY.to_string()];
        for hud in [false, true] {
            let made = |md, open: bool, runs| {
                let mut inp = input(&row, Some(md), &wall);
                if hud {
                    inp.head = Some(quest_head());
                }
                if open {
                    inp.open_runs = runs;
                }
                build(&inp, &Fixed).unwrap()
            };
            let idle = made(&none, false, &open);
            assert!(folds(&idle).is_empty(), "none out");
            let (shut, out) = (made(&md, false, &open), made(&md, true, &open));
            assert!(
                (idle.height - shut.height).abs() < 0.01,
                "as tall with none"
            );
            let hit = |c: &Card| {
                let f = folds(c);
                assert_eq!(f.len(), 1);
                assert_eq!(f[0].id.as_str(), "fold:daemons");
                f[0].h
            };
            assert!(hit(&out) <= hit(&shut));
            assert!((out.height - shut.height).abs() < 0.01, "as tall");
            let said = |c: &Card, t: &str| texts(c).iter().any(|x| x.contains(t));
            assert!(!said(&shut, "Review the collector"));
            for t in [
                "Review the collector",
                "Sonnet 5.6 \u{B7} 88k",
                "1:05",
                "1h06",
                "+2 more",
            ] {
                assert!(said(&out, t), "{t}");
            }
            assert!(said(&out, "Opus 5.6 \u{B7} 224k"));
            let talk = out.talk.unwrap();
            let at = out
                .prims
                .iter()
                .position(|p| p.id.as_str() == "fold:daemons")
                .unwrap();
            assert!(at < talk.from, "it never scrolls");
            let was = shut.talk.unwrap().view;
            assert!(
                talk.view < was && talk.view >= TALK_VIEW_MIN,
                "from the talk"
            );
        }
    }

    /// A model id of another shape is said as it is, which can be long: it is
    /// cut inside the card, clear of the header's word.
    #[test]
    fn a_long_model_id_stays_in_the_daemons_panel() {
        let (row, wall) = (chat_row(), |ms| utc(ms));
        let id = "us.anthropic.claude-sonnet-4-5-20250929-v1:0-and-a-longer-name-yet";
        let mut md = daemons_model(chat_model(), 2);
        md["Daemons"]["Chat"]["Model"] = json!(id);
        md["Daemons"]["List"][1]["Model"] = json!(id);
        let open = [daemons::KEY.to_string()];
        for hud in [false, true] {
            let mut inp = input(&row, Some(&md), &wall);
            inp.open_runs = &open;
            if hud {
                inp.head = Some(quest_head());
            }
            let c = build(&inp, &Fixed).unwrap();
            let long: Vec<_> = c
                .prims
                .iter()
                .filter(|p| p.kind == 1 && p.text.contains("us.anth"))
                .collect();
            assert_eq!(long.len(), 2);
            for p in long {
                let right = f64::from(p.x) + Fixed.size(&p.text, Font::new(11.0), None, 0).0;
                assert!(
                    p.x > 30.0 && right <= INNER + PAD_X + TAIL + 1.0,
                    "{}",
                    p.text
                );
            }
        }
    }

    /// The pips end at one place whatever their number and the title's
    /// length; a row with none keeps its title's room.
    #[test]
    fn a_quest_rows_agents_are_pips_left_of_its_clock() {
        let snap = |n: usize| {
            let mut s = quest_snap();
            s["rows"][1]["daemons"] = (0..n)
                .map(|_| json!({ "id": "x", "kind": "agent", "since": NOW }))
                .collect();
            s
        };
        let base = quests_in(&snap(0), 10_000.0).prims.len();
        // a lit pip is its cell and three shapes of glow
        for (n, more) in [(1, 4), (4, 16), (5, 18), (9, 18)] {
            assert_eq!(
                quests_in(&snap(n), 10_000.0).prims.len(),
                base + more,
                "{n}"
            );
        }
        assert_eq!(daemons::pips_w(0), 0.0);
        assert!(daemons::pips_w(5) > daemons::pips_w(4));
        assert_eq!(daemons::pips_w(5), daemons::pips_w(9));
    }

    /// An agent's pip hops as the game's RAM cell in use: up slowly, held,
    /// down at once. A command's is a plain cell and stays put, and with
    /// animations off both do.
    #[test]
    fn a_running_agents_pip_hops_and_a_commands_stays() {
        let at = |ms: i64| daemons::lift(NOW - NOW.rem_euclid(550) + ms);
        assert_eq!((at(0), at(550)), (0.0, 0.0));
        assert!(at(100) > 0.0 && at(100) < at(200) && at(200) < at(300));
        assert_eq!((at(300), at(449)), (daemons::HOP_LIFT, daemons::HOP_LIFT));
        assert!((at(500) - daemons::HOP_LIFT / 2.0).abs() < 1e-9);
        let drawn = |agent: bool, still: bool| {
            let mut d = Draw::new(1.0);
            let top = NOW - NOW.rem_euclid(550) + 400;
            daemons::pips(&mut d, 100.0, 20.0, &[agent], top, still);
            d.prims
        };
        let lifts = |ps: &[Prim]| ps.iter().map(|p| (p.hops, p.lift)).collect::<Vec<_>>();
        assert_eq!(lifts(&drawn(true, false)), [(true, 1.75); 4]);
        assert_eq!(lifts(&drawn(true, true)), [(false, 0.0); 4]);
        for still in [false, true] {
            assert_eq!(lifts(&drawn(false, still)), [(false, 0.0)]);
        }
        // told apart with nothing moving
        assert_ne!(drawn(true, true)[3].fill, drawn(false, true)[0].fill);
    }

    fn warned(mut row: Value, title: &str) -> Value {
        row["sameFile"] = json!({ "file": "total.rs", "key": "s:2", "title": title });
        row
    }

    /// The card says which file and which chat, under the objective and in
    /// the box, before the model comes; without the field it is as it was.
    #[test]
    fn a_quest_cards_same_file_warning_is_two_lines_in_its_box() {
        let row = chat_row();
        let other = "Add retry to the billing API and log every failed attempt with its cause";
        let marked = warned(row.clone(), other);
        let wall = |ms| utc(ms);
        let card = |row: &Value, bare: bool, sign: bool| {
            let mut inp = input(row, None, &wall);
            if sign {
                inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
                inp.look = crate::look::hud_card();
            }
            inp.bare = bare;
            build(&inp, &Fixed)
        };
        let plain = card(&row, false, true).unwrap();
        let full = card(&marked, false, true).unwrap();
        let line = |c: &Card, start: &str| {
            let p = c.prims.iter().find(|p| p.text.starts_with(start));
            p.cloned().unwrap_or_else(|| panic!("no {start}"))
        };
        let file = line(&full, "total.rs");
        let title = line(&full, "Add retry");
        assert_eq!(file.text, "total.rs is also edited by");
        assert_eq!(file.fill, col(QUEST_YELLOW));
        assert_eq!(title.fill, col(crate::look::hud_card().argb("text")));
        assert!(title.text.ends_with('\u{2026}'), "{}", title.text);
        let f = Font::new(12.0).weight(400).face(hud::face(&Fixed));
        assert!(width(&Fixed, &title.text, f) <= INNER - TEXT_X);
        assert!(title.y > file.y && full.height > plain.height);
        assert!(full.boxed.is_some_and(|top| f64::from(file.y) > top));
        // a list row's card is the box alone, and there is one with no model
        assert!(card(&row, true, true).is_none());
        let bare = card(&marked, true, true).unwrap();
        assert_eq!(bare.boxed, Some(0.0));
        assert!(line(&bare, "total.rs").y >= 0.0);
        // no file, no warning
        let mut empty = marked.clone();
        empty["sameFile"]["file"] = json!("");
        let empty = card(&empty, false, true).unwrap();
        assert_eq!(empty.height, plain.height);
        assert_eq!(texts(&empty), texts(&plain));
        // the panel's card says nothing of it
        assert_eq!(
            texts(&card(&marked, false, false).unwrap()),
            texts(&card(&row, false, false).unwrap())
        );
    }

    /// Character view's card for `row` with `model`, open or shut.
    fn warn_card(row: &Value, model: Option<&Value>, timed: Option<(i64, i64)>) -> Card {
        let wall = |ms| utc(ms);
        let colours = crate::hud::Colours::of(look("dark"), &Default::default());
        let mut inp = input(row, model, &wall);
        inp.look = crate::look::hud_card();
        inp.head = Some(crate::hud::hover_head(
            &colours,
            row,
            &Value::Null,
            NOW,
            timed,
        ));
        inp.open = model.is_some();
        build(&inp, &Fixed).unwrap()
    }

    /// The warning's lines ending the box have as much room under them as
    /// above; with anything after them the card grows by their own height.
    #[test]
    fn a_same_file_warning_at_the_boxs_foot_has_more_room_under_it() {
        let row = chat_row();
        let marked = warned(row.clone(), "Other");
        let full = warn_card(&marked, None, None);
        let title = full.prims.iter().find(|p| p.text == "Other").unwrap();
        let foot = full.height - PAD_TOP - f64::from(title.y + title.h);
        assert!((foot - (SAME_TOP + SPLIT_GAP)).abs() < 0.1, "{foot}");
        let lines = SAME_TOP + 2.0 * f64::from(title.h);
        let todos = json!({ "Todos": [{ "Text": "Reach the tower.", "State": "doing" }] });
        let grown =
            |model| warn_card(&marked, model, None).height - warn_card(&row, model, None).height;
        assert!((grown(Some(&todos)) - lines).abs() < 0.1);
        // a timed bar goes under them: no more room
        let mut cut = marked.clone();
        cut["status"] = json!("cutoff");
        cut["resetsAt"] = json!(NOW + 60_000);
        let bar = warn_card(&cut, None, None);
        let title = bar.prims.iter().find(|p| p.text == "Other").unwrap();
        let under = bar.height - PAD_TOP - f64::from(title.y + title.h);
        assert!(
            (under - (BAR_GAP + BAR_H + PAD_BOTTOM)).abs() < 0.1,
            "{under}"
        );
    }

    /// A long file name is cut in its middle, its ending and the words after
    /// it whole; a cut title has no space before its ellipsis.
    #[test]
    fn a_same_file_line_cuts_the_name_and_keeps_its_words() {
        let f = Font::new(12.0).weight(400).face(hud::face(&Fixed));
        let room = INNER - TEXT_X;
        let mut row = warned(chat_row(), "Other");
        row["sameFile"]["file"] = json!("use_authentication_session_refresh.test.tsx");
        let c = warn_card(&row, None, None);
        let line = c
            .prims
            .iter()
            .find(|p| p.text.ends_with(" is also edited by"))
            .expect("the words whole");
        assert!(line.text.starts_with("use_"), "{}", line.text);
        assert!(line.text.contains('\u{2026}'), "{}", line.text);
        assert!(line.text.contains(".tsx is also"), "{}", line.text);
        assert!(width(&Fixed, &line.text, f) <= room);
        // a title whose cut falls after a space, whatever the room
        for n in 1..8 {
            let t = format!("{} {}", "a".repeat(n), "every ".repeat(20));
            let c = warn_card(&warned(chat_row(), &t), None, None);
            let title = c.prims.iter().find(|p| p.text.starts_with('a')).unwrap();
            assert!(title.text.ends_with('\u{2026}'), "{}", title.text);
            assert!(!title.text.ends_with(" \u{2026}"), "{}", title.text);
        }
        assert_eq!(
            elide_mid(&Fixed, "", "short.rs", " x", f, room),
            "short.rs x"
        );
    }

    /// The card up takes the field from the chat's row as it is now.
    #[test]
    fn a_cards_row_takes_the_live_same_file() {
        let plain = chat_row();
        let marked = warned(plain.clone(), "Other");
        assert_eq!(*with_same_file(&plain, Some(&marked)), marked);
        assert_eq!(*with_same_file(&marked, Some(&plain)), plain);
        assert!(matches!(with_same_file(&marked, None), Cow::Borrowed(_)));
        assert!(matches!(
            with_same_file(&marked, Some(&marked)),
            Cow::Borrowed(_)
        ));
    }

    /// The mark stands left of the pips, or of the clock's column, and the
    /// title keeps off it.
    #[test]
    fn a_quest_rows_same_file_mark_takes_its_room_from_the_title() {
        let long = "Sharpen the long blade until it is fit for the king and then \
            polish the hilt, the guard and the pommel for the feast of the new moon";
        for agents in [0, 1, 5] {
            let mut row = quest_row("a", "busy", "C:/w/atlas", "Atlas", long);
            row["daemons"] = (0..agents)
                .map(|_| json!({ "id": "x", "kind": "agent", "since": NOW }))
                .collect();
            let plain = quests_in(&json!({ "rows": [row.clone()] }), 10_000.0);
            let q = quests_in(&json!({ "rows": [warned(row, "Other")] }), 10_000.0);
            // the shade, the triangle and the two parts of the bang
            assert_eq!(q.prims.len(), plain.prims.len() + 4, "{agents}");
            let mark = q
                .prims
                .iter()
                .find(|p| p.kind == 2 && p.stroke == col(QUEST_YELLOW) && (p.sw - 1.3).abs() < 1e-4)
                .expect("a triangle");
            let right = LIST_PAD_X + LIST_INNER - TIMER_W;
            let end = match agents {
                0 => right,
                n => right - daemons::pips_w(n) + 4.0,
            };
            assert!(f64::from(mark.x + mark.w) <= end + 2.0, "{agents}");
            assert!(f64::from(mark.x) >= end - WARN - 2.0, "{agents}");
            let font = quest_font(hud::face(&Fixed), &LIST_Q);
            for p in q.prims.iter().filter(|p| {
                p.kind == 1 && f64::from(p.x) == LIST_PAD_X + LIST_Q.text_x && p.text != "ATLAS"
            }) {
                let ink = f64::from(p.x) + Fixed.size(&p.text, font, None, 0).0;
                assert!(ink <= f64::from(mark.x), "{:?} runs under it", p.text);
            }
        }
    }

    /// Two rows marked, one with agents and one whose title wraps, and one
    /// plain.
    #[test]
    fn golden_hud_quests_same_file() {
        let row = |key, status, title| quest_row(key, status, "C:/w/shop", "Webshop", title);
        let mut first = warned(row("a", "busy", "Fix the checkout rounding bug"), "Other");
        first["daemons"] = (0..3)
            .map(|_| json!({ "id": "x", "kind": "agent", "since": NOW }))
            .collect();
        let long = warned(
            row(
                "b",
                "waiting",
                "Add retry to the billing API and log every failure",
            ),
            "Other",
        );
        let plain = row("c", "idle", "Move the docs to the new theme");
        golden_quests(
            "hud-quests-same-file",
            &json!({ "rows": [first, long, plain] }),
            10_000.0,
        );
    }

    /// The mark is the row's `sameFile`, whoever's chat it is.
    #[test]
    fn a_codex_and_a_copilot_quest_row_take_the_warning_triangle() {
        let row = |key: &str, provider: &str, title: &str| {
            let mut r = quest_row(key, "busy", "C:/w/shop", "Webshop", title);
            r["provider"] = json!(provider);
            warned(r, "Other")
        };
        let q = quests_in(
            &json!({ "rows": [row("a", "codex", "One"), row("b", "copilotcli", "Two")] }),
            10_000.0,
        );
        let marks = q
            .prims
            .iter()
            .filter(|p| p.kind == 2 && p.stroke == col(QUEST_YELLOW) && (p.sw - 1.3).abs() < 1e-4)
            .count();
        assert_eq!(marks, 2);
    }

    #[test]
    fn golden_card_same_file() {
        let mut row = chat_row();
        row["project"] = json!("Webshop");
        row["title"] = json!("Fix the checkout rounding bug");
        let row = warned(
            row,
            "Add retry to the billing API and log every failed attempt",
        );
        hud_golden("card-hud-same-file", &row, None, &Value::Null, None);
    }

    #[test]
    fn golden_card_daemons() {
        let row = chat_row();
        let open = [daemons::KEY.to_string()];
        for (name, n, runs) in [
            ("daemons", 3, &[][..]),
            ("daemons-many", 7, &[][..]),
            ("daemons-open", 4, &open[..]),
            ("daemons-open-many", 7, &open[..]),
        ] {
            let md = daemons_model(chat_model(), n);
            for (view, theme) in [
                ("card-hud-", "dark"),
                ("card-", "dark"),
                ("card-light-", "light"),
            ] {
                let hud = view == "card-hud-";
                let (scene_, win) = scene::golden::scene();
                let m = scene::Measurer::new(&scene_);
                let wall = |ms| utc(ms);
                let mut inp = input(&row, Some(&md), &wall);
                inp.open_runs = runs;
                inp.look = look(theme);
                let (prims, w, h) = if hud {
                    let colours = crate::hud::Colours::of(look("dark"), &Default::default());
                    inp.look = crate::look::hud_card();
                    inp.head = Some(crate::hud::hover_head(
                        &colours,
                        &row,
                        &Value::Null,
                        NOW,
                        None,
                    ));
                    let c = build(&inp, &m).unwrap();
                    let p = face_hud(&c, inp.look, inp.head.as_ref().unwrap(), 1.0, None);
                    (p, c.hud_width() as u32, c.height.ceil() as u32)
                } else {
                    let c = build(&inp, &m).unwrap();
                    let p = face(&c, inp.look, 1.0, false, 30.0).0;
                    (p, WIDTH as u32, c.height.ceil() as u32)
                };
                scene::show(&scene_, prims);
                let rgb = scene::golden::render(&scene_, &win, w, h);
                scene::golden::check(&format!("{view}{name}"), w, h, &rgb);
            }
        }
    }

    #[test]
    fn golden_hud_quests_agents() {
        let mut s = golden_quest_snap();
        for (i, agents, commands) in [(0, 0, 1), (1, 2, 1), (2, 3, 3), (3, 1, 0)] {
            s["rows"][i]["daemons"] = (0..agents + commands)
                .map(|k| json!({ "id": "x", "kind": if k < agents { "agent" } else { "shell" }, "since": NOW }))
                .collect();
        }
        golden_quests("hud-quests-agents", &s, 10_000.0);
        // the top of a hop, animations on
        let up = NOW - NOW.rem_euclid(550) + 400;
        golden_quests_at(
            quest_list,
            "hud-quests-agents-hop",
            &s,
            10_000.0,
            &Signs::new(),
            (up, false),
        );
    }

    /// Ten turns as the phone's messages: the newest at the foot of the
    /// view, the bar right of it.
    #[test]
    fn golden_card_hud_talk() {
        hud_golden(
            "card-hud-talk",
            &chat_row(),
            Some(&talk_model()),
            &Value::Null,
            None,
        );
    }

    /// The busy chat's row, its title `title`.
    fn titled(title: &str) -> Value {
        let mut row = chat_row();
        row["title"] = json!(title);
        row
    }

    /// A busy chat's model with `todos` as (text, state) pairs.
    fn todo_model(todos: &[(&str, &str)]) -> Value {
        let mut md = chat_model();
        md["Title"] = json!("Signal in the static");
        md["Todos"] = todos
            .iter()
            .map(|(t, s)| json!({ "Text": t, "State": s }))
            .collect();
        md
    }

    #[test]
    fn golden_card_hud_tasks() {
        let md = todo_model(&[
            ("Map the relay tower's approach", "done"),
            ("Read the patrol logs", "done"),
            ("Reach the relay tower", "doing"),
            ("Talk to the fixer", "todo"),
            (
                "Leave before the patrol arrives and the whole district goes dark [Optional]",
                "todo",
            ),
        ]);
        hud_golden(
            "card-hud-tasks",
            &titled("Signal in the static"),
            Some(&md),
            &Value::Null,
            None,
        );
    }

    #[test]
    fn golden_card_hud_tasks_done() {
        let md = todo_model(&[
            ("Map the relay tower's approach", "done"),
            ("Read the patrol logs", "done"),
            ("Reach the relay tower", "doing"),
            ("Talk to the fixer", "todo"),
        ]);
        // mid-blink: the first done row in its off 130 ms (an empty green
        // box), the second just turned green, with its bar and filled badge
        let motion = Motion {
            rows: vec![Fx::Complete(330), Fx::Complete(100)],
        };
        hud_golden_moving(
            "card-hud-tasks-done",
            &titled("Signal in the static"),
            Some(&md),
            &Value::Null,
            None,
            Some(motion),
        );
    }

    #[test]
    fn golden_card_hud_tasks_capped() {
        let items: Vec<(String, &str)> = (1..=12)
            .map(|i| {
                (
                    format!("Step {i} of the long job"),
                    if i == 3 { "doing" } else { "todo" },
                )
            })
            .collect();
        let items: Vec<(&str, &str)> = items.iter().map(|(t, s)| (t.as_str(), *s)).collect();
        hud_golden(
            "card-hud-tasks-capped",
            &titled("Signal in the static"),
            Some(&todo_model(&items)),
            &Value::Null,
            None,
        );
    }

    #[test]
    fn golden_card_chat_left_light() {
        golden(
            "card-chat-left-light",
            &chat_row(),
            Some(&chat_model()),
            "light",
            true,
            200.0,
        );
    }
    // ---- the quest window

    /// A quest row of the snapshot: `status` since a time of its own (the
    /// key's first letter, in minutes), in folder `cwd` ("" for none), named
    /// `project`, its title `title`.
    fn quest_row(key: &str, status: &str, cwd: &str, project: &str, title: &str) -> Value {
        let since = NOW - 61_000 * i64::from(key.as_bytes()[0]);
        json!({ "key": key, "kind": "session", "provider": "claude", "status": status,
            "cwd": cwd, "project": project, "title": title, "since": since })
    }

    /// The snapshot of the quest tests: two folders, and a chat with neither.
    fn quest_snap() -> Value {
        json!({ "rows": [
            quest_row("a", "idle", "C:/w/atlas", "Atlas", "Draw the map"),
            quest_row("b", "busy", "C:/w/forge", "Forge", "Cast the blade"),
            quest_row("c", "waiting", "C:/w/forge", "Forge", "Answer the smith"),
            quest_row("d", "idle", "", "", "Stray chat"),
            { "key": "r", "kind": "recent", "provider": "claude", "status": "recent",
                "title": "Old recent line", "stateText": "2h ago" },
        ] })
    }

    fn quests_in(snap: &Value, cap_h: f64) -> Quests {
        listed(quest_list, snap, cap_h)
    }

    /// `quests_in` with the list folded.
    fn folded_in(snap: &Value, cap_h: f64) -> Quests {
        listed(quest_folded, snap, cap_h)
    }

    type List = fn(&QuestsIn, &dyn Measure) -> Quests;

    fn listed(list: List, snap: &Value, cap_h: f64) -> Quests {
        list(
            &QuestsIn {
                snap,
                now_ms: NOW,
                opacity: 1.0,
                scale: 1.0,
                cap_h,
                signs: &Default::default(),
                still: true,
                new_at: None,
                opening: None,
            },
            &Fixed,
        )
    }

    /// A list too short cuts the older idle chats of the first project
    /// before the next one's newest, and is never taller than its cap.
    #[test]
    fn a_short_quest_list_keeps_each_projects_newest() {
        let snap = json!({ "rows": [
            quest_row("a", "idle", "C:/w/forge", "Forge", "One"),
            quest_row("b", "idle", "C:/w/forge", "Forge", "Two"),
            quest_row("c", "idle", "C:/w/forge", "Forge", "Three"),
            quest_row("d", "idle", "C:/w/atlas", "Atlas", "Four"),
            quest_row("e", "idle", "C:/w/atlas", "Atlas", "Five"),
        ] });
        let mut seen = std::collections::BTreeSet::new();
        let mut cap = quests_in(&snap, 10_000.0).h;
        while cap > 0.0 {
            let q = quests_in(&snap, cap);
            let mut got: Vec<&str> = q.items.iter().map(|i| i.key.as_str()).collect();
            let mut want = ["a", "d", "b", "c", "e"][..got.len()].to_vec();
            got.sort_unstable();
            want.sort_unstable();
            assert_eq!(got, want, "at {cap}");
            assert!(got.is_empty() || q.h <= cap, "{} at {cap}", q.h);
            seen.insert(got.len());
            cap -= 5.0;
        }
        assert!(seen.contains(&2) && seen.contains(&5), "{seen:?}");
    }

    /// Only a project with a chat that needs the user has a title to click.
    /// Open, it says no more, its chats under it; folded, its mark and count
    /// stand after the name, which gives way to them when long.
    #[test]
    fn a_folded_quest_title_says_what_needs_the_user() {
        let long = "w".repeat(80);
        let snap = json!({ "rows": [
            quest_row("a", "idle", "C:/w/atlas", "Atlas", "Draw the map"),
            quest_row("c", "waiting", "C:/w/forge", &long, "Answer the smith"),
            quest_row("d", "waiting", "C:/w/forge", &long, "Cast the blade"),
        ] });
        let forge = hud::new_key("c:/w/forge");
        let open = quests_in(&snap, 10_000.0);
        assert_eq!(open.titles.len(), 1);
        assert_eq!(open.titles[0].0, forge);
        assert!(open.prims.iter().all(|p| p.text != "2"), "no count");
        let q = folded_in(&snap, 10_000.0);
        let keys: Vec<&str> = q.titles.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, [forge.as_str()]);
        let hits: Vec<_> = q
            .prims
            .iter()
            .filter(|p| p.id.starts_with("title:"))
            .collect();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, format!("title:{forge}").as_str());
        assert_eq!(hits[0].cursor, scene::HAND);
        let [x, _, w, _] = q.titles[0].1;
        let count = quest_ink(&q, "2");
        assert!(f64::from(count.x + count.w) <= x + w + 0.5);
        let name = q
            .prims
            .iter()
            .rfind(|p| p.kind == 1 && p.text.starts_with("WW"));
        let name = name.unwrap();
        assert!(name.text.len() < long.len() && name.x + name.w < count.x);
        // the count in the colour of the rows it counts, and its solid mark
        for (status, ink) in [
            ("waiting", QUEST_YELLOW),
            ("cutoff", QUEST_GREEN),
            ("idle", QUEST_RED),
        ] {
            let mut row = quest_row("c", status, "C:/w/forge", "Forge", "Answer the smith");
            row["unread"] = json!(status == "idle");
            let q = folded_in(&json!({ "rows": [row] }), 10_000.0);
            assert_eq!(quest_ink(&q, "1").fill, col(ink), "{status}");
            let marked = |p: &Prim| p.kind == 2 && p.fill == col(ink) && p.stroke.alpha() == 0;
            assert!(q.prims.iter().any(marked), "{status}");
        }
    }

    /// Folded, the list is a title a project with chats, in the open list's
    /// order: no chat's row, none to hover or swipe, no spot for a new one,
    /// and no project without chats. One that needs nothing is a plain name.
    #[test]
    fn a_folded_quest_list_is_a_title_a_project() {
        let snap = with_windows(quest_snap(), &[("hall", "C:/w/empty hall")]);
        let (open, q) = (quests_in(&snap, 10_000.0), folded_in(&snap, 10_000.0));
        let (forge, atlas, other) = (
            quest_ink(&q, "FORGE").y,
            quest_ink(&q, "ATLAS").y,
            quest_ink(&q, "OTHER").y,
        );
        assert!(forge < atlas && atlas < other, "{forge} {atlas} {other}");
        let texts: std::collections::BTreeSet<&str> = q
            .prims
            .iter()
            .filter(|p| p.kind == 1)
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(texts, ["1", "ATLAS", "FORGE", "OTHER"].into());
        assert!(open.prims.iter().any(|p| p.text == "EMPTY HALL"));
        assert!(q.items.is_empty() && q.spots.is_empty());
        assert_eq!(q.region.len(), 3);
        assert_eq!(q.titles.len(), 1);
        assert_eq!((q.titles[0].1, q.region[0]), (q.region[0], q.titles[0].1));
        assert_eq!(q.w, QUEST_W);
        assert!(q.h < open.h);
        // no project with a chat: no list
        let none = with_windows(json!({ "rows": [] }), &[("hall", "C:/w/empty hall")]);
        let q = folded_in(&none, 10_000.0);
        assert!(q.prims.is_empty() && q.region.is_empty());
    }

    /// Past its cap the folded list says how many projects are left, and is
    /// never taller than the cap while a title and that line fit.
    #[test]
    fn a_short_folded_list_says_how_many_projects_are_left() {
        let full = folded_in(&quest_snap(), 10_000.0);
        assert!(full.prims.iter().all(|p| !p.text.ends_with(" more")));
        // all three fit at exactly their height, the "+N more" line not kept
        assert_eq!(folded_in(&quest_snap(), full.h).titles.len(), 1);
        assert_eq!(folded_in(&quest_snap(), full.h).region, full.region);
        // a unit short: the last title gives way to the line
        let cut = folded_in(&quest_snap(), full.h - 1.0);
        assert!(cut.h <= full.h - 1.0, "{}", cut.h);
        assert!(cut.prims.iter().any(|p| p.text == "+1 more"));
        assert_eq!(cut.region.len(), 3, "two titles and the line");
        // shorter still, another title goes
        let less = folded_in(&quest_snap(), cut.h - 1.0);
        assert!(less.h <= cut.h - 1.0, "{}", less.h);
        assert!(less.prims.iter().any(|p| p.text == "+2 more"));
        assert_eq!(less.region.len(), 2, "a title and the line");
        assert!(less.prims.iter().all(|p| p.text != "ATLAS"));
    }

    /// The ink of the text `t` in the quest list: the last prim of its copies.
    fn quest_ink<'a>(q: &'a Quests, t: &str) -> &'a Prim {
        q.prims
            .iter()
            .rfind(|p| p.kind == 1 && p.text == t)
            .unwrap_or_else(|| panic!("no {t}"))
    }

    /// Two folders and a chat with none: the group with the waiting row
    /// first, whatever the snapshot's order, then the others as their most
    /// urgent chats come; a header in capitals, OTHER for no folder and no
    /// project.
    #[test]
    fn quests_group_by_folder_and_order_by_the_most_urgent_row() {
        let q = quests_in(&quest_snap(), 10_000.0);
        let keys: Vec<&str> = q.items.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, ["c", "b", "a", "d"], "the waiting row's group first");
        let (forge, atlas, other) = (
            quest_ink(&q, "FORGE").y,
            quest_ink(&q, "ATLAS").y,
            quest_ink(&q, "OTHER").y,
        );
        assert!(forge < atlas && atlas < other, "{forge} {atlas} {other}");
        // a folder's name stands for a group with no project
        let mut snap = quest_snap();
        snap["rows"][0]["project"] = json!("");
        assert!(
            quests_in(&snap, 10_000.0)
                .prims
                .iter()
                .any(|p| p.text == "ATLAS")
        );
        // each row's rect lies in the window, one under the next
        let mut at = 0.0;
        for it in &q.items {
            assert!(it.rect[1] >= at && it.rect[1] + it.rect[3] <= q.h);
            assert_eq!(it.tile, Some(it.rect));
            at = it.rect[1] + it.rect[3];
        }
        assert_eq!(q.w, QUEST_W);
    }

    /// Every row has its clock at the right, whatever the state, and no
    /// stopwatch before it.
    #[test]
    fn every_quest_row_has_its_clock() {
        let q = quests_in(&quest_snap(), 10_000.0);
        let snap = quest_snap();
        assert!(
            !q.prims
                .iter()
                .any(|p| p.kind == 2 && (p.sw - 1.8).abs() < 1e-4 && p.stroke == col(QUEST_RED)),
            "no stopwatch"
        );
        let mut seen = 0;
        for it in &q.items {
            let row = model::list(&snap, "rows")
                .into_iter()
                .find(|r| s(r, "key") == it.key)
                .unwrap();
            let clock = model::format_row_clock(&model::row_clock(row), NOW);
            let t = quest_ink(&q, clock.trim());
            // right-aligned at the window's text edge
            let right = f64::from(t.x) + f64::from(t.w);
            assert!(
                (right - (LIST_PAD_X + LIST_INNER)).abs() < 1e-3,
                "{}",
                it.key
            );
            seen += 1;
        }
        assert_eq!(seen, 4);
    }

    /// Past the height it is given the list stops, and the rows left are
    /// "+N more" under the last one, which a region holds too.
    #[test]
    fn the_quest_list_caps_to_its_height_with_more() {
        let rows: Vec<Value> = (0..12)
            .map(|i| quest_row(&format!("k{i}"), "idle", "C:/w/atlas", "Atlas", "Chat"))
            .collect();
        let snap = json!({ "rows": rows });
        let all = quests_in(&snap, 10_000.0);
        assert_eq!(all.items.len(), 12);
        assert!(!all.prims.iter().any(|p| p.text.ends_with(" more")));
        let cap = 180.0;
        let q = quests_in(&snap, cap);
        assert!(q.items.len() > 1 && q.items.len() < 12, "{}", q.items.len());
        assert!(q.h <= cap, "{} within {cap}", q.h);
        let more = quest_ink(&q, &format!("+{} more", 12 - q.items.len()));
        assert_eq!(f64::from(more.x), LIST_PAD_X + LIST_Q.text_x);
        let last = q.items.last().unwrap();
        assert!(f64::from(more.y) >= last.rect[1] + last.rect[3] - 3.0);
        assert!(
            q.region
                .iter()
                .any(|r| r[1] <= f64::from(more.y) && f64::from(more.y) < r[1] + r[3]),
            "the line takes the pointer"
        );
        // a list that fits has no line
        assert!(
            !quests_in(&json!({ "rows": [rows[0].clone()] }), cap)
                .prims
                .iter()
                .any(|p| p.text.ends_with(" more"))
        );
    }

    /// A long title wraps to two lines at most, the second elided, and none
    /// of it reaches the clock.
    #[test]
    fn a_quest_title_wraps_to_two_lines_and_never_reaches_the_clock() {
        let long = "Sharpen the long blade until it is fit for the king and then \
            polish the hilt, the guard and the pommel for the feast of the new moon";
        let snap = json!({ "rows": [quest_row("a", "busy", "C:/w/atlas", "Atlas", long)] });
        let q = quests_in(&snap, 10_000.0);
        let clock = model::format_row_clock(&model::row_clock(&snap["rows"][0]), NOW);
        let cx = quest_ink(&q, clock.trim()).x;
        // each line's ink: the last of its copies
        let mut lines: Vec<&Prim> = Vec::new();
        for p in q.prims.iter().filter(|p| {
            p.kind == 1 && f64::from(p.x) == LIST_PAD_X + LIST_Q.text_x && p.text != "ATLAS"
        }) {
            lines.retain(|l| l.text != p.text);
            lines.push(p);
        }
        assert_eq!(lines.len(), 2, "two lines");
        assert!(lines.iter().any(|p| p.text.ends_with('\u{2026}')), "elided");
        for p in &lines {
            assert!(p.x + p.w <= cx, "{:?} reaches the clock", p.text);
        }
        // a short one is a single line
        let one = quests_in(
            &json!({ "rows": [quest_row("a", "busy", "C:/w/atlas", "Atlas", "Short")] }),
            10_000.0,
        );
        assert_eq!(one.items[0].rect[3], LIST_Q.pitch);
        assert_eq!(q.items[0].rect[3], LIST_Q.pitch + LIST_Q.line);
    }

    /// A Recent line is not a chat: no row, no header, no item.
    #[test]
    fn a_recent_row_is_not_a_quest() {
        let q = quests_in(&quest_snap(), 10_000.0);
        assert!(q.items.iter().all(|i| i.key != "r"));
        assert!(!q.prims.iter().any(|p| p.text.contains("Old recent")));
        let only = json!({ "rows": [{ "key": "r", "kind": "recent", "status": "recent",
            "title": "Old recent line" }] });
        let none = quests_in(&only, 10_000.0);
        assert!(none.items.is_empty() && none.prims.is_empty() && none.h == 0.0);
    }

    /// `snap` with the VS Code windows' folders `(window, cwd)` as
    /// `ui.windows`.
    fn with_windows(mut snap: Value, windows: &[(&str, &str)]) -> Value {
        let list: Vec<Value> = windows
            .iter()
            .map(|(w, c)| json!({ "window": w, "cwd": c }))
            .collect();
        snap["ui"] = json!({ "windows": list });
        snap
    }

    /// A folder with no chat is a header alone after the chats' groups,
    /// the cwd's leaf in capitals: a region, no item, a gap before it.
    #[test]
    fn a_window_with_no_chat_is_a_header_after_the_chat_groups() {
        let base = quests_in(&quest_snap(), 10_000.0);
        let snap = with_windows(
            quest_snap(),
            &[("one", "C:/w/atlas"), ("two", "C:/w/Empty Hall/")],
        );
        let q = quests_in(&snap, 10_000.0);
        assert_eq!(q.items.len(), base.items.len(), "no item for a header");
        let (other, empty) = (quest_ink(&q, "OTHER").y, quest_ink(&q, "EMPTY HALL"));
        assert!(empty.y > other, "after every chat group");
        assert_eq!(f64::from(empty.x), LIST_PAD_X, "a header's place");
        assert_eq!(q.region.len(), base.region.len() + 1);
        assert_eq!(q.h, base.h + GROUP_GAP + LIST_Q.pitch);
        let last = q.region.last().unwrap();
        assert_eq!(last[3], LIST_Q.pitch);
        assert!(last[1] + last[3] <= q.h);
        // atlas has a chat: its header is not drawn a second time
        let atlas = |q: &Quests| q.prims.iter().filter(|p| p.text == "ATLAS").count();
        assert_eq!(atlas(&q), atlas(&base));
    }

    /// A chat row's folder written with other slashes, case or a trailing
    /// slash is the same folder: no header twice.
    #[test]
    fn a_window_folder_is_matched_by_its_key_not_its_spelling() {
        let base = quests_in(&quest_snap(), 10_000.0);
        for cwd in ["c:\\W\\Atlas\\", "C:/W/ATLAS/", "c:/w/atlas"] {
            let snap = with_windows(quest_snap(), &[("w", cwd)]);
            let q = quests_in(&snap, 10_000.0);
            assert_eq!(q.region.len(), base.region.len(), "{cwd}");
            assert_eq!(q.h, base.h, "{cwd}");
        }
        // and a chat's own spelling groups with its sibling's
        let mut snap = quest_snap();
        snap["rows"][2]["cwd"] = json!("c:\\w\\Forge\\");
        let q = quests_in(&snap, 10_000.0);
        assert_eq!(q.region.len(), base.region.len(), "one Forge header");
        assert_eq!(q.h, base.h);
    }

    /// Windows alone, no chat row: the headers are drawn and the list has a
    /// height. The window's name stands for a folder with no name; OTHER
    /// for neither.
    #[test]
    fn windows_alone_draw_headers() {
        let snap = with_windows(
            json!({ "rows": [] }),
            &[("Fox", "C:/w/fox"), ("Named", "/")],
        );
        let q = quests_in(&snap, 10_000.0);
        assert!(q.items.is_empty());
        assert_eq!(q.region.len(), 2);
        assert_eq!(
            q.h,
            LIST_PAD_TOP + 2.0 * LIST_Q.pitch + GROUP_GAP + LIST_PAD_BOTTOM
        );
        assert!(quest_ink(&q, "FOX").y < quest_ink(&q, "NAMED").y);
        let blank = quests_in(&with_windows(json!({}), &[("", "")]), 10_000.0);
        assert!(blank.prims.iter().any(|p| p.text == "OTHER"));
        // the same with a Recent line alone in the rows
        let recent = with_windows(
            json!({ "rows": [{ "key": "r", "kind": "recent", "status": "recent",
                "title": "Old recent line" }] }),
            &[("Fox", "C:/w/fox")],
        );
        assert_eq!(quests_in(&recent, 10_000.0).region.len(), 1);
        // no windows, no rows: nothing
        let none = quests_in(&with_windows(json!({ "rows": [] }), &[]), 10_000.0);
        assert!(none.prims.is_empty() && none.h == 0.0);
    }

    /// A list cut to "+N more" draws no header alone; one that fits the
    /// chats but not a header draws none either.
    #[test]
    fn a_capped_list_draws_no_header_alone() {
        let rows: Vec<Value> = (0..12)
            .map(|i| quest_row(&format!("k{i}"), "idle", "C:/w/atlas", "Atlas", "Chat"))
            .collect();
        let snap = with_windows(json!({ "rows": rows }), &[("w", "C:/w/empty")]);
        let q = quests_in(&snap, 180.0);
        assert!(q.items.len() < 12);
        assert!(!q.prims.iter().any(|p| p.text == "EMPTY"));
        assert!(q.prims.iter().any(|p| p.text.ends_with(" more")));
        // the chats fit, the header does not
        let one = with_windows(
            json!({ "rows": [quest_row("a", "idle", "C:/w/atlas", "Atlas", "Chat")] }),
            &[("w", "C:/w/empty")],
        );
        let fits = quests_in(&one, 10_000.0);
        assert!(fits.prims.iter().any(|p| p.text == "EMPTY"));
        let cap = fits.h - 1.0;
        let tight = quests_in(&one, cap);
        assert!(!tight.prims.iter().any(|p| p.text == "EMPTY"));
        assert_eq!(tight.items.len(), 1);
        assert!(tight.h <= cap);
    }

    /// `snap` as the quest window, over a dark ground.
    fn golden_quests(name: &str, snap: &Value, cap_h: f64) {
        golden_quests_with(name, snap, cap_h, &Default::default());
    }

    /// `golden_quests` with the chats' `signs` stamped.
    fn golden_quests_with(name: &str, snap: &Value, cap_h: f64, signs: &Signs) {
        let at = (NOW, signs.is_empty());
        golden_quests_at(quest_list, name, snap, cap_h, signs, at);
    }

    /// `golden_quests_with` at a time of its own, animations off or on.
    fn golden_quests_at(
        list: List,
        name: &str,
        snap: &Value,
        cap_h: f64,
        signs: &Signs,
        (now_ms, still): (i64, bool),
    ) {
        let (sc, win) = scene::golden::scene();
        let q = list(
            &QuestsIn {
                snap,
                now_ms,
                opacity: 1.0,
                scale: 1.0,
                cap_h,
                signs,
                still,
                new_at: None,
                opening: None,
            },
            &scene::Measurer::new(&sc),
        );
        let (gw, gh) = (q.w.ceil() as u32 + 16, q.h.ceil() as u32 + 16);
        let mut prims = vec![scene::rect(
            0.0,
            0.0,
            f64::from(gw),
            f64::from(gh),
            0.0,
            0xFF3A_4250,
            0,
            0.0,
        )];
        prims.extend(crate::fade::layer(&q.prims, 1.0, (8.0, 8.0)));
        scene::show(&sc, prims);
        let rgb = scene::golden::render(&sc, &win, gw, gh);
        scene::golden::check(name, gw, gh, &rgb);
    }

    /// Five chats in three folders: the waiting one's group first, the
    /// busy, cut-off and idle under their headers, each with its clock; one
    /// title long enough for two lines.
    fn golden_quest_snap() -> Value {
        json!({ "rows": [
            quest_row("a", "idle", "C:/w/atlas", "Atlas", "Draw the map of the old harbour"),
            quest_row("b", "busy", "C:/w/forge", "Forge", "Cast the blade"),
            quest_row("c", "waiting", "C:/w/forge", "Forge", "Answer the smith about the temper of the steel and the price of the coal"),
            quest_row("d", "idle", "", "", "Stray chat"),
            { "key": "e", "kind": "cutoff", "provider": "claude", "status": "cutoff",
                "cwd": "C:/w/ledger", "project": "Ledger", "title": "Balance the books",
                "since": NOW - 4_000_000, "resetsAt": NOW + 1_260_000 },
        ] })
    }

    fn gone_quiet(mut row: Value, call: &str) -> Value {
        row["quiet"] = json!({ "since": NOW - 14 * 60_000, "call": call,
            "at": if call.is_empty() { Value::Null } else { json!(NOW - 16 * 60_000) } });
        row
    }

    /// Both views' foot says it from the row's one key: how long, the call
    /// and when it began, the first in the warn tone.
    #[test]
    fn a_quiet_chats_card_says_how_long_the_call_and_when() {
        let md = chat_model();
        let wall = |ms| utc(ms);
        for lk in [look("dark"), look("light"), crate::look::hud_card()] {
            for (call, hud) in [
                ("Bash cargo test", false),
                ("", false),
                ("Bash cargo test", true),
            ] {
                let row = gone_quiet(chat_row(), call);
                let mut inp = input(&row, Some(&md), &wall);
                inp.look = lk;
                if hud {
                    inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
                }
                let c = build(&inp, &Fixed).unwrap();
                let said = text_of(&c, "QUIET");
                assert_eq!(said.text, "QUIET 14m", "{}", lk.name);
                assert_eq!(said.fill, col(lk.argb("warn")), "{}", lk.name);
                let all = texts(&c).join("|");
                assert_eq!(all.contains("Bash cargo test"), !call.is_empty(), "{all}");
                assert_eq!(all.contains("started 08:37"), !call.is_empty(), "{all}");
            }
        }
        // a row waiting on you says nothing of it, whatever it carries
        let row = gone_quiet(chat_row(), "");
        let mut asked = chat_model();
        asked["Tone"] = json!("waiting");
        let c = build(&input(&row, Some(&asked), &wall), &Fixed).unwrap();
        assert!(!texts(&c).iter().any(|t| t.starts_with("QUIET")));
    }

    /// The quest badge's '?': its hook and its dot, on the quest list's row
    /// and the card's head, nowhere without the key.
    #[test]
    fn a_quiet_quests_badge_has_a_question_mark() {
        let dots = |prims: &[Prim]| {
            prims
                .iter()
                .filter(|p| p.kind == 0 && p.w == p.h && p.w > 1.5 && p.w < 4.0 && p.radius == 0.0)
                .filter(|p| p.fill == col(QUEST_YELLOW))
                .count()
        };
        let list = |row: Value| {
            let q = quests_in(&json!({ "rows": [row] }), 10_000.0);
            (dots(&q.prims), q.prims.len())
        };
        let row = quest_row("b", "busy", "C:/w/forge", "Forge", "Cast the blade");
        let (plain, n) = list(row.clone());
        let (marked, m) = list(gone_quiet(row, ""));
        assert_eq!((plain, marked, m - n), (0, 1, 2));
        let md = chat_model();
        let wall = |ms| utc(ms);
        for (row, want) in [(chat_row(), 0), (gone_quiet(chat_row(), ""), 1)] {
            let mut inp = input(&row, Some(&md), &wall);
            inp.head = Some(head("", Glyph::Quest(Sign::Working), None));
            let c = build(&inp, &Fixed).unwrap();
            assert_eq!(dots(&c.prims), want);
        }
    }

    #[test]
    fn golden_hud_quests_quiet() {
        let mut snap = golden_quest_snap();
        snap["rows"][1] = gone_quiet(snap["rows"][1].clone(), "");
        golden_quests("hud-quests-quiet", &snap, 10_000.0);
    }

    #[test]
    fn golden_card_quiet() {
        let md = chat_model();
        let row = gone_quiet(chat_row(), "Bash cargo test");
        golden("card-chat-quiet", &row, Some(&md), "dark", false, 60.0);
        golden(
            "card-chat-quiet-light",
            &row,
            Some(&md),
            "light",
            false,
            60.0,
        );
        hud_golden("card-hud-quiet", &row, Some(&md), &Value::Null, None);
    }

    #[test]
    fn golden_hud_quests() {
        golden_quests("hud-quests", &golden_quest_snap(), 10_000.0);
    }

    /// The list folded: a title a project, the waiting, the cut off and the
    /// unread ones with their mark and count, one that needs nothing a plain
    /// name, cut to its width, and the rest past the cap in "+1 more".
    #[test]
    fn golden_hud_quests_folded() {
        let mut snap = golden_quest_snap();
        snap["rows"][0]["unread"] = json!(true);
        let rows = snap["rows"].as_array_mut().unwrap();
        let long = "Signal in the static, the long way round the old harbour";
        rows.insert(
            3,
            quest_row("f", "idle", "C:/w/signal", long, "Trace the call"),
        );
        let (at, signs) = ((NOW, true), Signs::new());
        golden_quests_at(quest_folded, "hud-quests-folded", &snap, 230.0, &signs, at);
    }

    /// A VS Code window's tasks among its folder's chats: the running one
    /// and its queue, the spanner in a hexagon for their sign.
    #[test]
    fn golden_hud_quests_tasks() {
        let task = |key: &str, status: &str, title: &str, detail: &str| {
            let mut t = quest_row(key, status, "C:/w/forge", "Forge", title);
            t["kind"] = json!("task");
            t["provider"] = Value::Null;
            t["detail"] = json!(detail);
            if status == "queued" {
                t["since"] = Value::Null;
            }
            t
        };
        let snap = json!({ "rows": [
            quest_row("b", "busy", "C:/w/forge", "Forge", "Cast the blade"),
            task("t:7:1", "running", "Package", "then Install"),
            task("t:7:2", "queued", "Install", "after Package"),
        ] });
        golden_quests("hud-quests-tasks", &snap, 10_000.0);
    }

    /// The same list in a window too short for it: the rows that fit, and
    /// the rest as "+N more".
    #[test]
    fn golden_hud_quests_capped() {
        golden_quests("hud-quests-capped", &golden_quest_snap(), 330.0);
    }

    /// The chats' list with two VS Code windows' folders under it: one a
    /// chat's own (no header twice, whatever its spelling), one with none.
    #[test]
    fn golden_hud_quests_windows() {
        let snap = with_windows(
            golden_quest_snap(),
            &[("atlas", "c:\\w\\Atlas\\"), ("hall", "C:/w/empty hall")],
        );
        golden_quests("hud-quests-windows", &snap, 10_000.0);
    }

    // ---- the "(new chat)" row on a project's title or foot

    /// `quests_in` with the "(new chat)" row of the folder `key` shown at `spot`.
    fn quests_new(snap: &Value, cap_h: f64, key: &str, spot: Spot) -> Quests {
        quest_list(
            &QuestsIn {
                snap,
                now_ms: NOW,
                opacity: 1.0,
                scale: 1.0,
                cap_h,
                signs: &Default::default(),
                still: true,
                new_at: Some((key, spot)),
                opening: None,
            },
            &Fixed,
        )
    }

    /// The row that is new in `q` against `base`: the one item that is no chat.
    fn new_item(q: &Quests) -> &Item {
        let mut it = q.items.iter().filter(|i| i.key.starts_with("new:"));
        let one = it.next().expect("the new chat row");
        assert!(it.next().is_none(), "one row");
        one
    }

    /// Hovering nothing draws what it drew before the row existed; the spots
    /// add no height and no prim: each project with a folder has a title
    /// spot and a foot zone, a few units thin, right under its last chat; a
    /// chat with no folder has none.
    #[test]
    fn the_spots_add_no_height_and_one_zone_is_thin() {
        let snap = quest_snap();
        let q = quests_in(&snap, 10_000.0);
        assert!(q.items.iter().all(|i| !i.key.starts_with("new:")));
        // a key no project has changes nothing
        let none = quests_new(&snap, 10_000.0, "c:/w/nowhere", Spot::Top);
        assert_eq!(format!("{:?}", none.prims), format!("{:?}", q.prims));
        assert_eq!((none.h, none.items.len()), (q.h, q.items.len()));
        // atlas and forge: a title and a foot each; the stray chat has none
        let keys: Vec<(&str, Spot)> = q.spots.iter().map(|(k, sp, _)| (k.as_str(), *sp)).collect();
        assert_eq!(
            keys,
            [
                ("c:/w/forge", Spot::Top),
                ("c:/w/forge", Spot::Foot),
                ("c:/w/atlas", Spot::Top),
                ("c:/w/atlas", Spot::Foot),
            ]
        );
        let forge_last = q.items.iter().find(|i| i.key == "b").unwrap();
        let (_, _, foot) = q
            .spots
            .iter()
            .find(|(k, sp, _)| k == "c:/w/forge" && *sp == Spot::Foot)
            .unwrap();
        assert_eq!(
            foot[1],
            forge_last.rect[1] + forge_last.rect[3],
            "right under the last chat"
        );
        assert_eq!(foot[3], FOOT_H);
        assert!(
            foot[3] < GROUP_GAP,
            "inside the gap before the next project"
        );
        // a title's spot is its header's region
        let (_, _, title) = q
            .spots
            .iter()
            .find(|(k, sp, _)| k == "c:/w/atlas" && *sp == Spot::Top)
            .unwrap();
        assert!(q.region.contains(title));
        // the foot zone is in no region: stage.rs adds it
        assert!(!q.region.contains(foot));
    }

    /// The pointer on a title: the row stands under it, at the top of the
    /// project's chats, which and all below move down one pitch; the row is
    /// a synthetic `newchat` item with no tile, its key `hud::new_key`.
    #[test]
    fn a_hovered_title_has_the_new_chat_row_under_it() {
        let snap = quest_snap();
        let base = quests_in(&snap, 10_000.0);
        let q = quests_new(&snap, 10_000.0, "c:/w/atlas", Spot::Top);
        let it = new_item(&q);
        assert_eq!(it.key, hud::new_key("c:/w/atlas"));
        assert_eq!(s(&it.row, "kind"), "newchat");
        assert_eq!(s(&it.row, "cwd"), "C:/w/atlas");
        assert_eq!(s(&it.row, "project"), "ATLAS");
        assert_eq!(it.tile, None, "no chat to swipe");
        assert_eq!(it.rect[3], LIST_Q.pitch);
        assert_eq!(q.h, base.h + LIST_Q.pitch);
        // under the title, over the first chat, which moved a pitch
        let head = q
            .spots
            .iter()
            .find(|(k, sp, _)| k == "c:/w/atlas" && *sp == Spot::Top)
            .unwrap()
            .2;
        assert_eq!(it.rect[1], head[1] + head[3]);
        let (was, now) = (
            base.items.iter().find(|i| i.key == "a").unwrap(),
            q.items.iter().find(|i| i.key == "a").unwrap(),
        );
        assert_eq!(now.rect[1], it.rect[1] + it.rect[3]);
        assert_eq!(now.rect[1], was.rect[1] + LIST_Q.pitch);
        // the groups above it did not move
        let (was, now) = (
            base.items.iter().find(|i| i.key == "c").unwrap(),
            q.items.iter().find(|i| i.key == "c").unwrap(),
        );
        assert_eq!(was.rect, now.rect);
        // the words, faint, with no clock; its rect takes the pointer and is a spot
        let words = quest_ink(&q, "(new chat)");
        assert!(words.fill.alpha() < 0xA0, "faint");
        assert!(q.region.contains(&it.rect));
        assert!(
            q.spots
                .iter()
                .any(|(k, sp, r)| k == "c:/w/atlas" && *sp == Spot::Top && *r == it.rect)
        );
        // no host card is asked of a row like it
        assert!(model::row_new(&it.row) && !model::row_openable(&it.row));
        assert!(model::chip_actions(&it.row).is_empty());
    }

    /// The pointer on a foot zone: the row stands right under the project's
    /// last chat; only what is below it moves.
    #[test]
    fn a_hovered_foot_has_the_new_chat_row_under_the_last_chat() {
        let snap = quest_snap();
        let base = quests_in(&snap, 10_000.0);
        let q = quests_new(&snap, 10_000.0, "c:/w/forge", Spot::Foot);
        let it = new_item(&q);
        let last = q.items.iter().find(|i| i.key == "b").unwrap();
        assert_eq!(it.rect[1], last.rect[1] + last.rect[3]);
        assert_eq!(q.h, base.h + LIST_Q.pitch);
        // forge's chats stay where they were, atlas moved down one pitch
        for k in ["c", "b"] {
            let (was, now) = (
                base.items.iter().find(|i| i.key == k).unwrap(),
                q.items.iter().find(|i| i.key == k).unwrap(),
            );
            assert_eq!(was.rect, now.rect, "{k}");
        }
        let (was, now) = (
            base.items.iter().find(|i| i.key == "a").unwrap(),
            q.items.iter().find(|i| i.key == "a").unwrap(),
        );
        assert_eq!(now.rect[1], was.rect[1] + LIST_Q.pitch);
    }

    /// A project with a window and no chat has only its title's row, and a
    /// chat with no folder has nowhere to open one.
    #[test]
    fn a_title_alone_has_the_row_and_a_project_with_no_folder_has_none() {
        let snap = with_windows(quest_snap(), &[("hall", "C:/w/Empty Hall/")]);
        let base = quests_in(&snap, 10_000.0);
        assert_eq!(
            base.spots
                .iter()
                .filter(|(k, _, _)| k == "c:/w/empty hall")
                .count(),
            1,
            "a title and no foot"
        );
        let q = quests_new(&snap, 10_000.0, "c:/w/empty hall", Spot::Top);
        let it = new_item(&q);
        assert_eq!(s(&it.row, "cwd"), "C:/w/Empty Hall/");
        let head = q
            .spots
            .iter()
            .find(|(k, sp, r)| k == "c:/w/empty hall" && *sp == Spot::Top && *r != it.rect)
            .unwrap()
            .2;
        assert_eq!(it.rect[1], head[1] + head[3]);
        assert_eq!(q.h, base.h + LIST_Q.pitch);
        // the stray chat's group has no cwd: no spot, and no row to show
        assert!(base.spots.iter().all(|(k, _, _)| !k.is_empty()));
        for spot in [Spot::Top, Spot::Foot] {
            let none = quests_new(&snap, 10_000.0, "", spot);
            assert!(none.items.iter().all(|i| !i.key.starts_with("new:")));
            assert_eq!(none.h, base.h);
        }
    }

    /// The row shows only if it fits under `cap_h`: one pitch short and the
    /// list stays as it was, the chat it stands by kept.
    #[test]
    fn the_new_chat_row_shows_only_if_it_fits() {
        let key = "c:/w/atlas";
        let one = json!({ "rows": [quest_row("a", "idle", "C:/w/atlas", "Atlas", "Chat")] });
        let base = quests_in(&one, 10_000.0);
        for spot in [Spot::Top, Spot::Foot] {
            let fits = quests_new(&one, base.h + LIST_Q.pitch, key, spot);
            assert!(
                fits.items.iter().any(|i| i.key.starts_with("new:")),
                "{spot:?}"
            );
            assert_eq!(fits.items.len(), 2);
            assert!(fits.h <= base.h + LIST_Q.pitch);
            let tight = quests_new(&one, base.h + LIST_Q.pitch - 1.0, key, spot);
            assert!(
                tight.items.iter().all(|i| !i.key.starts_with("new:")),
                "{spot:?}"
            );
            assert_eq!(tight.items.len(), 1, "the chat is kept");
            assert!(tight.h <= base.h + LIST_Q.pitch - 1.0);
        }
        // with chats of other projects after it, the room it takes is the
        // list's own: the list as tall as before and a pitch shows it
        let snap = quest_snap();
        let base = quests_in(&snap, 10_000.0);
        for spot in [Spot::Top, Spot::Foot] {
            let roomy = quests_new(&snap, base.h + LIST_Q.pitch, key, spot);
            assert!(
                roomy.items.iter().any(|i| i.key.starts_with("new:")),
                "{spot:?}"
            );
            assert_eq!(roomy.items.len(), base.items.len() + 1);
            assert!(roomy.h <= base.h + LIST_Q.pitch);
        }
        // a header alone, too
        let snap = with_windows(quest_snap(), &[("hall", "C:/w/Empty Hall/")]);
        let base = quests_in(&snap, 10_000.0);
        let tight = quests_new(
            &snap,
            base.h + LIST_Q.pitch - 1.0,
            "c:/w/empty hall",
            Spot::Top,
        );
        assert!(tight.items.iter().all(|i| !i.key.starts_with("new:")));
    }

    /// The foot row of a project in a list cut short stands before the
    /// "+N more" and makes room for it: it shows only where the row and the
    /// line both fit, one unit less and the list is as it was.
    #[test]
    fn the_foot_row_stands_before_the_more_line_and_makes_room_for_it() {
        let mut rows = vec![quest_row(
            "f",
            "idle",
            "C:/w/forge",
            "Forge",
            "Cast the blade",
        )];
        rows.extend(
            (0..6).map(|i| quest_row(&format!("k{i}"), "idle", "C:/w/atlas", "Atlas", "Chat")),
        );
        let snap = json!({ "rows": rows });
        let forge = "c:/w/forge";
        let shows = |q: &Quests| q.items.iter().any(|i| i.key.starts_with("new:"));
        // the least height at which the row shows
        let cap = (1..2000)
            .map(f64::from)
            .find(|&cap| shows(&quests_new(&snap, cap, forge, Spot::Foot)))
            .expect("it shows at some height");
        let q = quests_new(&snap, cap, forge, Spot::Foot);
        // a list cut short: forge's chat and the row, none of atlas's
        assert!(
            q.items.iter().all(|i| !i.key.starts_with('k')),
            "atlas is cut"
        );
        let it = new_item(&q);
        let last = q.items.iter().find(|i| i.key == "f").unwrap();
        assert_eq!(
            it.rect[1],
            last.rect[1] + last.rect[3],
            "right under the chat"
        );
        // the "+N more" line stands under the row, and the whole list fits
        let more = quest_ink(&q, "+6 more");
        assert!(
            f64::from(more.y) >= it.rect[1] + it.rect[3],
            "after the row"
        );
        assert_eq!(q.region.last().unwrap()[3], MORE_LINE);
        assert!(q.h <= cap, "{} fits {cap}", q.h);
        // it made room for the line: a cap short of row, line and padding by
        // a unit does not show the row, though the row alone would fit
        assert!(q.h > cap - 1.0, "the least cap: {} {cap}", q.h);
        let tight = quests_new(&snap, cap - 1.0, forge, Spot::Foot);
        assert!(!shows(&tight));
        assert_eq!(tight.items.len(), 1, "the chat is kept");
        quest_ink(&tight, "+6 more");
    }

    /// The row under a hovered title and under a hovered foot, and a window's
    /// title alone.
    #[test]
    fn golden_hud_quests_new_top() {
        golden_quests_new(
            "hud-quests-new-top",
            &golden_quest_snap(),
            "c:/w/atlas",
            Spot::Top,
            None,
        );
    }

    #[test]
    fn golden_hud_quests_new_foot() {
        golden_quests_new(
            "hud-quests-new-foot",
            &golden_quest_snap(),
            "c:/w/forge",
            Spot::Foot,
            None,
        );
    }

    #[test]
    fn golden_hud_quests_new_window() {
        let snap = with_windows(golden_quest_snap(), &[("hall", "C:/w/empty hall")]);
        golden_quests_new(
            "hud-quests-new-window",
            &snap,
            "c:/w/empty hall",
            Spot::Top,
            None,
        );
    }

    /// The row of a new chat that is opening: its box is the wheel, a
    /// quarter turned.
    #[test]
    fn golden_hud_quests_new_opening() {
        let key = hud::new_key("c:/w/atlas");
        golden_quests_new(
            "hud-quests-new-opening",
            &golden_quest_snap(),
            "c:/w/atlas",
            Spot::Top,
            Some((&key, 0.25)),
        );
    }

    /// A new chat that is opening turns its row's box into the wheel, step by
    /// step, and only that row's: another row's key, or none, changes nothing
    /// in the list, and the row keeps its place, words and rect.
    #[test]
    fn an_opening_new_chat_row_turns_its_box_into_the_wheel() {
        let snap = quest_snap();
        let key = hud::new_key("c:/w/atlas");
        let with = |opening: Option<(&str, f64)>| {
            quest_list(
                &QuestsIn {
                    snap: &snap,
                    now_ms: NOW,
                    opacity: 1.0,
                    scale: 1.0,
                    cap_h: 10_000.0,
                    signs: &Default::default(),
                    still: true,
                    new_at: Some(("c:/w/atlas", Spot::Top)),
                    opening,
                },
                &Fixed,
            )
        };
        let plain = with(None);
        let (a, b) = (with(Some((&key, 0.25))), with(Some((&key, 0.5))));
        let prims = |q: &Quests| format!("{:?}", q.prims);
        assert_ne!(prims(&plain), prims(&a), "the box is a wheel");
        assert_ne!(prims(&a), prims(&b), "and it turns");
        assert_eq!(
            prims(&plain),
            prims(&with(Some(("new:000000000000", 0.25))))
        );
        for q in [&a, &b] {
            assert_eq!((q.h, q.items.len()), (plain.h, plain.items.len()));
            assert_eq!(new_item(q).rect, new_item(&plain).rect);
            assert!(
                quest_ink(q, "(new chat)").fill.alpha() < 0xA0,
                "the words stay faint"
            );
        }
        // no row of its own up: no wheel to draw
        let none = quest_list(
            &QuestsIn {
                snap: &snap,
                now_ms: NOW,
                opacity: 1.0,
                scale: 1.0,
                cap_h: 10_000.0,
                signs: &Default::default(),
                still: true,
                new_at: None,
                opening: Some((&key, 0.25)),
            },
            &Fixed,
        );
        assert_eq!(prims(&none), prims(&quests_in(&snap, 10_000.0)));
    }

    /// `golden_quests` with the "(new chat)" row of `key` shown at `spot`.
    fn golden_quests_new(
        name: &str,
        snap: &Value,
        key: &str,
        spot: Spot,
        opening: Option<(&str, f64)>,
    ) {
        let (sc, win) = scene::golden::scene();
        let q = quest_list(
            &QuestsIn {
                snap,
                now_ms: NOW,
                opacity: 1.0,
                scale: 1.0,
                cap_h: 10_000.0,
                signs: &Default::default(),
                still: true,
                new_at: Some((key, spot)),
                opening,
            },
            &scene::Measurer::new(&sc),
        );
        let (gw, gh) = (q.w.ceil() as u32 + 16, q.h.ceil() as u32 + 16);
        let mut prims = vec![scene::rect(
            0.0,
            0.0,
            f64::from(gw),
            f64::from(gh),
            0.0,
            0xFF3A_4250,
            0,
            0.0,
        )];
        prims.extend(crate::fade::layer(&q.prims, 1.0, (8.0, 8.0)));
        scene::show(&sc, prims);
        let rgb = scene::golden::render(&sc, &win, gw, gh);
        scene::golden::check(name, gw, gh, &rgb);
    }

    // ---- the chat rows' signs and their blink

    /// One row of each state: busy, waiting, finished unread, finished and
    /// read, cut off, queued - keys w n u d c q.
    fn sign_snap() -> Value {
        let mut unread = quest_row("u", "idle", "C:/w/atlas", "Atlas", "Read the report");
        unread["unread"] = json!(true);
        json!({ "rows": [
            quest_row("w", "busy", "C:/w/atlas", "Atlas", "Cast the blade"),
            quest_row("n", "waiting", "C:/w/atlas", "Atlas", "Answer the smith"),
            unread,
            quest_row("d", "idle", "C:/w/atlas", "Atlas", "Draw the map"),
            quest_row("c", "cutoff", "C:/w/atlas", "Atlas", "Balance the books"),
            quest_row("q", "queued", "C:/w/atlas", "Atlas", "Send the letter"),
        ] })
    }

    #[test]
    fn every_status_has_its_sign() {
        let snap = sign_snap();
        let sign = |k: &str| {
            let rows = model::list(&snap, "rows");
            hud::row_sign(rows.into_iter().find(|r| s(r, "key") == k).unwrap())
        };
        assert_eq!(
            ["w", "n", "u", "d", "c", "q"].map(sign),
            [
                Sign::Working,
                Sign::Needs,
                Sign::Unread,
                Sign::Done,
                Sign::Cut,
                Sign::Queued
            ]
        );
        // a status beats unread; unread shows once the status clears
        let with = |status: &str| {
            let mut r = quest_row("x", status, "", "", "t");
            r["unread"] = json!(true);
            hud::row_sign(&r)
        };
        assert_eq!(with("cutoff"), Sign::Cut);
        assert_eq!(with("waiting"), Sign::Needs);
        assert_eq!(with("needs-input"), Sign::Needs);
        assert_eq!(with("running"), Sign::Working);
        assert_eq!(with("idle"), Sign::Unread);
        // the order is unchanged: needs, cut, work, unread, queued, rest
        let q = quests_in(&snap, 10_000.0);
        let keys: Vec<&str> = q.items.iter().map(|i| i.key.as_str()).collect();
        assert_eq!(keys, ["n", "c", "w", "u", "q", "d"]);
    }

    #[test]
    fn a_sign_blinks_the_done_blink_then_rests() {
        let on = sign_pose(Sign::Working, Some(50));
        assert_eq!((on.badge, on.bar), (Badge::Filled, 1.0));
        let off = sign_pose(Sign::Working, Some(330));
        assert_eq!((off.badge, off.bar), (Badge::Outline, 0.0));
        assert_eq!(sign_pose(Sign::Working, Some(2900)).badge, Badge::Outline);
        assert_eq!(sign_pose(Sign::Working, None).badge, Badge::Outline);
        assert_eq!(sign_pose(Sign::Done, None).badge, Badge::Outline);
        // a sign that rests with a badge keeps it after the blink
        assert_eq!(sign_pose(Sign::Needs, Some(1982)).badge, Badge::Filled);
        assert_eq!(sign_pose(Sign::Cut, Some(3000)).badge, Badge::Filled);
        // one that rests with none fades the box out, then dips, then rests
        {
            let sign = Sign::Queued;
            assert_eq!(sign_pose(sign, Some(50)).badge, Badge::Filled);
            let out = sign_pose(sign, Some(1982));
            assert_eq!((out.badge, out.badge_a), (Badge::Outline, 0.5));
            let dip = sign_pose(sign, Some(2110));
            assert_eq!((dip.badge, dip.alpha), (Badge::None, 0.5));
            assert_eq!(sign_pose(sign, Some(2900)), sign_pose(sign, None));
        }
        // the todo row's blink is the same one
        assert_eq!(
            pose(Mark::Done, Fx::Complete(1982)),
            blink(
                Pose {
                    glow: 0.0,
                    ..pose(Mark::Done, Fx::Rest)
                },
                1982
            )
        );
    }

    #[test]
    fn the_signs_follow_the_snapshot() {
        let snap = sign_snap();
        let stamp = |m: &Signs, k: &str| m[k].1;
        // the first frame primes: nothing blinks
        let first = signs_after(&Signs::new(), &snap, 1000, false);
        assert_eq!(first.len(), 6);
        assert!(first.values().all(|&(_, at)| at < 0), "all old");
        // unchanged keeps its stamp
        let again = signs_after(&first, &snap, 2000, true);
        assert_eq!(again, first);
        // a changed sign stamps now, the others keep theirs
        let mut next = snap.clone();
        next["rows"][0]["status"] = json!("idle");
        let changed = signs_after(&again, &next, 3000, true);
        assert_eq!(changed["w"].0, Sign::Done);
        assert_eq!(stamp(&changed, "w"), 3000);
        assert_eq!(stamp(&changed, "n"), stamp(&first, "n"));
        // a new key after the prime stamps; a key gone drops; recent is no row
        let mut more = next.clone();
        more["rows"]
            .as_array_mut()
            .unwrap()
            .push(quest_row("z", "busy", "", "", "New"));
        more["rows"].as_array_mut().unwrap().remove(1);
        more["rows"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "key": "r", "kind": "recent", "status": "recent", "title": "Old" }));
        let grown = signs_after(&changed, &more, 4000, true);
        assert_eq!(stamp(&grown, "z"), 4000);
        assert!(!grown.contains_key("n") && !grown.contains_key("r"));
        assert_eq!(grown.len(), 6);
        // a key new before the prime does not blink
        let mut other = more.clone();
        other["rows"]
            .as_array_mut()
            .unwrap()
            .push(quest_row("y", "busy", "", "", "Newer"));
        assert!(stamp(&signs_after(&grown, &other, 5000, false), "y") < 0);
    }

    #[test]
    fn a_changed_row_blinks_in_the_list_and_asks_for_frames() {
        let snap = sign_snap();
        let at = |ago: i64| {
            let mut m = signs_after(&Signs::new(), &snap, NOW, false);
            m.get_mut("w").unwrap().1 = NOW - ago;
            m
        };
        let list = |m: &Signs, still: bool| {
            quest_list(
                &QuestsIn {
                    snap: &snap,
                    now_ms: NOW,
                    opacity: 1.0,
                    scale: 1.0,
                    cap_h: 10_000.0,
                    signs: m,
                    still,
                    new_at: None,
                    opening: None,
                },
                &Fixed,
            )
        };
        let bangs = |q: &Quests| {
            q.prims
                .iter()
                .filter(|p| p.kind == 0 && p.fill == col(QUEST_DARK))
                .count()
        };
        // Prim has no equality of its own
        let same = |q: &Quests| format!("{:?}", q.prims);
        let rest = list(&Signs::new(), false);
        assert_eq!((rest.wake, bangs(&rest)), (None, 4), "needs and cut");
        // on at 50 ms, off at 330, a frame asked for while it plays
        let on = list(&at(50), false);
        assert_eq!((on.wake, bangs(&on)), (Some(NOW + 16), 6));
        let off = list(&at(330), false);
        assert_eq!((off.wake, bangs(&off)), (Some(NOW + 16), 4));
        assert_eq!(same(&off), same(&rest), "the working box is the empty one");
        assert_ne!(same(&on), same(&rest));
        // the last frame is asked for to the ms, then it rests
        assert_eq!(list(&at(2899), false).wake, Some(NOW + 1));
        let over = list(&at(2900), false);
        assert_eq!(over.wake, None);
        assert_eq!(same(&over), same(&rest));
        // with animations off nothing blinks and no frame is asked for
        let still = list(&at(50), true);
        assert_eq!(still.wake, None);
        assert_eq!(same(&still), same(&rest));
    }

    /// Six chats, one of each state: working, needs you, finished unread,
    /// finished and read, cut off, queued.
    #[test]
    fn golden_hud_quests_signs() {
        golden_quests("hud-quests-signs", &sign_snap(), 10_000.0);
    }

    /// Two chats of one sign colour, both 50 ms into their blink (the on
    /// phase): the bar, the glow of the text and of the badge, frozen.
    fn blink_golden(name: &str, rows: &[(&str, &str, bool, &str)]) {
        let rows: Vec<Value> = rows
            .iter()
            .map(|&(k, status, unread, title)| {
                let mut r = quest_row(k, status, "C:/w/atlas", "Atlas", title);
                r["unread"] = json!(unread);
                r
            })
            .collect();
        let snap = json!({ "rows": rows });
        let mut signs = signs_after(&Signs::new(), &snap, NOW, false);
        for v in signs.values_mut() {
            v.1 = NOW - 50;
        }
        golden_quests_with(name, &snap, 10_000.0, &signs);
    }

    #[test]
    fn golden_hud_quests_blink_green() {
        blink_golden(
            "hud-quests-blink-green",
            &[
                (
                    "c",
                    "cutoff",
                    false,
                    "Balance the books and close the ledger for the year",
                ),
                ("q", "queued", false, "Send the letter"),
            ],
        );
    }

    #[test]
    fn golden_hud_quests_blink_yellow() {
        blink_golden(
            "hud-quests-blink-yellow",
            &[
                (
                    "w",
                    "busy",
                    false,
                    "Cast the blade and temper it twice in the black oil",
                ),
                ("n", "waiting", false, "Answer the smith"),
            ],
        );
    }

    #[test]
    fn golden_hud_quests_blink_red() {
        blink_golden(
            "hud-quests-blink-red",
            &[
                (
                    "u",
                    "idle",
                    true,
                    "Read the report on the harbour fire and the missing ships",
                ),
                ("d", "idle", false, "Draw the map"),
            ],
        );
    }

    /// The bar is a feather of stacked rects, whole in the middle and
    /// nothing at its edge; the badge and text bloom only while it is lit.
    #[test]
    fn the_blink_bar_feathers_and_blooms() {
        let m = Fixed;
        let q = &LIST_Q;
        let font = quest_font("", q);
        let lines = vec!["Go to the dam".to_string()];
        let lit = Pose {
            bar: 1.0,
            ..pose(Mark::Done, Fx::Rest)
        };
        let mut d = Draw::new(1.0);
        completion_bar(&mut d, &m, q, font, &lines, 40.0, &lit, QUEST_BAR);
        let rects: Vec<_> = d.prims.iter().collect();
        assert_eq!(rects.len(), BAR_LAYERS);
        // all the layers at the bar's tint, each fainter than the whole
        assert!(
            rects
                .iter()
                .all(|p| f64::from(p.fill.alpha()) / 255.0 < BAR_ALPHA)
        );
        // the outermost reaches the span's edge and the innermost stays in
        let (first, last) = (rects[0], rects[BAR_LAYERS - 1]);
        // the outermost layer is nearly clear: no hard edge
        assert!(f64::from(first.fill.alpha()) / 255.0 < 0.02);
        assert!(f64::from(first.x) < f64::from(last.x));
        assert!(f64::from(first.w) > f64::from(last.w));
        // the span: 4 left of the badge, 10 over it, 33 tall for a line
        let mid = (first.y + last.y) / 2.0;
        assert!((f64::from(mid) - 30.0).abs() < 0.5, "{mid}");
        // dark: no bar, no bloom
        let mut none = Draw::new(1.0);
        completion_bar(
            &mut none,
            &m,
            q,
            font,
            &lines,
            40.0,
            &Pose { bar: 0.0, ..lit },
            QUEST_BAR,
        );
        badge_bloom(&mut none, q, 21.0, 40.0, QUEST_BAR, 0.0, 1.0);
        assert!(none.prims.is_empty());
        let mut bloom = Draw::new(1.0);
        badge_bloom(&mut bloom, q, 21.0, 40.0, QUEST_BAR, 1.0, 1.0);
        assert_eq!(bloom.prims.len(), 4);
    }
}
