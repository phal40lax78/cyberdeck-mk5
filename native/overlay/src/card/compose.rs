// The message box at a chat card's foot, as a messenger's: "+" at the left,
// the box between, Send at the right. "+" unfolds the tray over it - when it
// is sent, the mode, the model, files - and what is picked there stands as
// chips over the box while the tray is shut. What is queued for the chat is one
// line right over the box, a click on it opening the queue. Drawn after the
// talk's prims, so it never scrolls. Only the box is drawn here: its words are
// the scene's one TextInput, laid over the hit [BOX] by App::compose_place, so
// a caret, a selection and an IME are Slint's own.

use super::{INNER, KEY_CYAN, KEY_INK, MSG_EDGE, MSG_FILL, MSG_INK, QUEST_RED, fold_mark, width};
use crate::art::{self, Shape};
use crate::brief;
use crate::hud::alpha;
use crate::look::Look;
use crate::scene::{self, Draw, Font, Measure};

/// The hit under the box's words: where App::compose_place lays the input.
pub const BOX: &str = "compose:box";
/// The line over the box that counts what is queued for the chat.
pub const QUEUED: &str = "compose:queued";
// between the queued line's two marked parts
const QUEUED_APART: f64 = 8.0;

/// The queued line that marks can say: "N queued · next sends 14:05" (or
/// "1 queued · sends Sat 08:53"), its count and its time. None for every
/// other line app::compose makes - "after #13", "next", a time with its why,
/// "auto-continues ...", a hold's words - which keeps them.
pub fn queued_time(line: &str) -> Option<(&str, &str)> {
    let (n, says) = line.split_once(" queued \u{B7} ")?;
    let time = says.strip_prefix("next ").unwrap_or(says);
    let time = time.strip_prefix("sends ")?;
    let (day, clock) = time.split_once(' ').unwrap_or(("", time));
    let digits = |s: &str| s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit());
    let named = day.is_empty() || day.len() == 3 && day.bytes().all(|b| b.is_ascii_alphabetic());
    let clock = clock
        .split_once(':')
        .is_some_and(|(h, m)| digits(h) && digits(m));
    (named && clock).then_some((n, time))
}
/// The words' font, the input's own too.
pub const TEXT: Font = Font::new(12.0);
/// The words' inset in the box.
pub const PAD_X: f64 = 8.0;
pub const PAD_Y: f64 = 4.0;

const GAP: f64 = 8.0;
const DISC: f64 = 24.0;
const DISC_GAP: f64 = 6.0;
const BOX_W: f64 = INNER - 2.0 * (DISC + DISC_GAP);
/// The width the words wrap at.
pub const WORDS_W: f64 = BOX_W - 2.0 * PAD_X;
/// The box grows with its words up to so many lines, then scrolls.
const LINES: f64 = 5.0;
const CUT: f64 = 5.0;
const CHIP_H: f64 = 18.0;
const CHIP_PAD: f64 = 7.0;
const CHIP_GAP: f64 = 4.0;
// Character view's buttons are the pause menu's (design/cp-ui/ref/skip-time):
// a dark plate with a red edge, a bar down its left, its top a step lower past
// the first stretch and its foot cut at the right; the one picked is lit red.
// The round ones are the game's key badges, a dark mark on a cyan disc.
const PLATE: u32 = 0xD80C0A12;
const PLATE_ON: u32 = 0xF0621621;
const BAR: f64 = 3.0;
const STEP: f64 = 2.0;
const STEP_AT: f64 = 0.3;
const TRAY_PAD: f64 = 7.0;
/// Between the tray's rows, and under an open list.
const ROW_GAP: f64 = 5.0;
const LIST_GAP: f64 = 3.0;
const LIST_R: f64 = 4.0;
const CARET_W: f64 = 16.0;
const TRAY_GAP: f64 = 6.0;

/// One row of the tray: its name and its choices.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: &'static str,
    /// `compose:open:<id>` is its field's hit, `compose:pick:<id>:<value>` a
    /// choice's
    pub id: &'static str,
    /// its list is unfolded
    pub open: bool,
    pub picks: Vec<Pick>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub value: &'static str,
    pub label: &'static str,
    pub on: bool,
}

/// What the box shows (App::compose_view).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Compose {
    /// said in the empty box: "Message Claude"
    pub to: String,
    pub text: String,
    pub focused: bool,
    /// the tray unfolded, and its rows
    pub tray: bool,
    pub rows: Vec<Row>,
    /// what is picked other than the default, by its label
    pub picked: Vec<&'static str>,
    /// what the mode picked means for a run nobody watches; "" for none
    pub hint: String,
    /// the files that go with it, by name
    pub files: Vec<String>,
    /// a send is under way
    pub sending: bool,
    /// what the last send said, and whether it is a warning
    pub said: Option<(String, bool)>,
    /// how many messages are queued for the chat, and when the first of
    /// them goes; "" with none
    pub queued: String,
}

/// The colours of one view.
struct Ink {
    hud: bool,
    fill: u32,
    edge: u32,
    lit: u32,
    text: u32,
    dim: u32,
    head: u32,
    disc: u32,
    on_disc: u32,
    warn: u32,
    hover: u32,
}

impl Ink {
    fn of(look: &Look, hud: bool) -> Ink {
        if hud {
            Ink {
                hud,
                fill: MSG_FILL,
                edge: MSG_EDGE,
                lit: KEY_CYAN,
                text: MSG_INK,
                dim: alpha(MSG_INK, 0.6),
                head: QUEST_RED,
                disc: KEY_CYAN,
                on_disc: KEY_INK,
                warn: look.argb("warn"),
                hover: alpha(KEY_CYAN, 0.18),
            }
        } else {
            let c = |n: &str| look.argb(n);
            Ink {
                hud,
                fill: c("input"),
                edge: c("inputEdge"),
                lit: c("accent"),
                text: c("text"),
                dim: c("dim"),
                head: c("dim"),
                disc: c("accent"),
                on_disc: c("onAccent"),
                warn: c("warn"),
                hover: c("hover"),
            }
        }
    }
}

/// A box in the view's shape: cut at two corners, or rounded by `r`.
fn frame(d: &mut Draw, ink: &Ink, [x, y, w, h]: [f64; 4], r: f64, fill: u32, edge: u32) {
    if ink.hud {
        let cut = CUT.min(h / 3.0);
        let s = art::chamfer(x + 0.5, y + 0.5, w - 1.0, h - 1.0, cut, 0.0, cut, 0.0);
        d.add_opt(scene::path(&s, fill, edge, 1.0, false, false));
    } else {
        d.add(scene::rect(x, y, w, h, r, fill, edge, 1.0));
    }
}

/// The pause menu's button in Character view, `on` lit.
fn plate(d: &mut Draw, (x, y, w): (f64, f64, f64), on: bool) {
    let (l, t, r, b) = (x + 0.5, y + 0.5, x + w - 0.5, y + CHIP_H - 0.5);
    let step = l + (r - l) * STEP_AT;
    let s = Shape::poly(&[
        (l, t),
        (step, t),
        (step + STEP, t + STEP),
        (r, t + STEP),
        (r, b - CUT),
        (r - CUT, b),
        (l, b),
    ]);
    let (fill, edge, bar) = if on {
        (PLATE_ON, QUEST_RED, QUEST_RED)
    } else {
        (PLATE, alpha(QUEST_RED, 0.45), alpha(QUEST_RED, 0.6))
    };
    d.add_opt(scene::path(&s, fill, edge, 1.0, false, false));
    d.add(scene::rect(x, y, BAR, CHIP_H, 0.0, bar, 0, 0.0));
}

/// A chip at (x, y): its hit `id`, `on` filled with the accent.
fn chip(d: &mut Draw, ink: &Ink, (x, y, w): (f64, f64, f64), label: &str, id: &str, on: bool) {
    let r = CHIP_H / 2.0;
    // the plate's words sit past its bar and under its step
    let (bar, down) = if ink.hud { (BAR, 1.0) } else { (0.0, 0.0) };
    let words = if ink.hud {
        plate(d, (x, y, w), on);
        KEY_CYAN
    } else {
        let (fill, edge, words) = if on {
            (ink.disc, ink.disc, ink.on_disc)
        } else {
            (0, ink.edge, ink.text)
        };
        frame(d, ink, [x, y, w, CHIP_H], r, fill, edge);
        words
    };
    d.add(scene::text(
        x + bar + CHIP_PAD,
        y + 1.5 + down,
        w - bar - 2.0 * CHIP_PAD,
        CHIP_H - 2.0,
        label,
        words,
        Font::new(11.0),
        false,
        1,
        1,
    ));
    let r = if ink.hud { 0.0 } else { r };
    let hover = match (on, ink.hud) {
        (true, _) => 0,
        (_, true) => alpha(QUEST_RED, 0.25),
        _ => ink.hover,
    };
    d.add(scene::hit(id, x, y, w, CHIP_H, r, scene::HAND, hover));
}

/// Chips in rows from `x0` to `x1`, `(label, id, on)` each; the height they
/// take.
fn chips(
    d: &mut Draw,
    m: &dyn Measure,
    ink: &Ink,
    (x0, x1): (f64, f64),
    y: f64,
    items: &[(String, String, bool)],
) -> f64 {
    let (mut x, mut at) = (x0, y);
    let pad = 2.0 * CHIP_PAD + if ink.hud { BAR } else { 0.0 };
    for (label, id, on) in items {
        let w = (width(m, label, Font::new(11.0)).ceil() + pad).min(x1 - x0);
        if x > x0 && x + w > x1 {
            x = x0;
            at += CHIP_H + CHIP_GAP;
        }
        chip(d, ink, (x, at, w), label, id, *on);
        x += w + CHIP_GAP;
    }
    if items.is_empty() {
        0.0
    } else {
        at + CHIP_H - y
    }
}

/// A line of small words, wrapped at the body's width; the height it takes.
fn note(d: &mut Draw, m: &dyn Measure, (x, y, w): (f64, f64, f64), text: &str, ink: u32) -> f64 {
    let f = Font::new(11.0);
    let h = m.size(text, f, Some(w), 3).1;
    d.add(scene::text(x, y, w, h, text, ink, f, true, 3, 0));
    h
}

/// The line after a send as marks: the hourglass while it is under way, the
/// queued mark and the job's number after, and how many files went. None for
/// every other words, and for any warning.
fn said_marks(text: &str, warn: bool, sending: bool) -> Option<Vec<(&'static str, String)>> {
    if sending {
        return Some(vec![("hold", String::new())]);
    }
    if warn {
        return None;
    }
    let brief::Brief::Queued { seq, files, .. } = brief::take_apart(text)? else {
        return None;
    };
    let mut parts = vec![("queued", format!("#{seq}"))];
    parts.extend(files.map(|n| ("page", n.to_string())));
    Some(parts)
}

/// How wide [marks_line] draws `parts`.
fn marks_w(m: &dyn Measure, parts: &[(&str, String)]) -> f64 {
    let f = Font::new(11.0);
    let one = |t: &str| {
        let words = if t.is_empty() {
            0.0
        } else {
            super::SAID_GAP + m.size(t, f, None, 0).0.ceil()
        };
        super::META_MARK + words
    };
    let apart = QUEUED_APART * parts.len().saturating_sub(1) as f64;
    parts.iter().map(|(_, t)| one(t)).sum::<f64>() + apart
}

/// [said_marks]' parts in a row from (x, y), the words they stand for as
/// Panel view's tooltip. The line's height.
fn marks_line(
    d: &mut Draw,
    m: &dyn Measure,
    ink: &Ink,
    (x, y): (f64, f64),
    parts: &[(&str, String)],
    words: &str,
) -> f64 {
    let f = Font::new(11.0);
    let h = m.size("Ag", f, None, 0).1;
    let mut px = x;
    for (mark, text) in parts {
        let top = y + (h - super::META_MARK) / 2.0;
        super::view_mark(d, ink.hud, mark, px, top, super::META_MARK, ink.dim);
        px += super::META_MARK;
        if !text.is_empty() {
            px += super::SAID_GAP;
            let w = m.size(text, f, None, 0).0.ceil();
            d.add(scene::text(px, y, w, h, text, ink.dim, f, false, 1, 0));
            px += w;
        }
        px += QUEUED_APART;
    }
    if !ink.hud {
        let id = format!("{}{words}", super::META_SAY);
        d.add(scene::hit(
            &id,
            x,
            y,
            px - QUEUED_APART - x,
            h,
            0.0,
            scene::HAND,
            0,
        ));
    }
    h
}

/// A drop-down's field at (x, y), `w` wide: what is picked, and a chevron;
/// in Character view the game's dull red triangle, up while the list is shut.
fn field(d: &mut Draw, ink: &Ink, (x, y, w): (f64, f64, f64), r: &Row) {
    let label = r.picks.iter().find(|p| p.on).map_or("", |p| p.label);
    let (bar, down, words) = if ink.hud {
        plate(d, (x, y, w), r.open);
        (BAR, 1.0, KEY_CYAN)
    } else {
        let edge = if r.open { ink.lit } else { ink.edge };
        d.add(scene::rect(x, y, w, CHIP_H, LIST_R, ink.fill, edge, 1.0));
        (0.0, 0.0, ink.text)
    };
    let left = bar + CHIP_PAD;
    d.add(scene::text(
        x + left,
        y + 1.5 + down,
        w - left - CARET_W,
        CHIP_H - 2.0,
        label,
        words,
        Font::new(11.0),
        false,
        1,
        0,
    ));
    let k = if r.open { -1.0 } else { 1.0 };
    let at = (x + w - CARET_W / 2.0 - 1.0, y + CHIP_H / 2.0 + down);
    if ink.hud {
        fold_mark(d, at, (0.0, -k), 8.0, alpha(QUEST_RED, 0.7), 0);
    } else {
        CARET.draw(d, at, k, 1.4, words);
    }
    let (round, hover) = if ink.hud {
        (0.0, alpha(QUEST_RED, 0.25))
    } else {
        (LIST_R, ink.hover)
    };
    let id = format!("compose:open:{}", r.id);
    d.add(scene::hit(&id, x, y, w, CHIP_H, round, scene::HAND, hover));
}

/// The choices of an open drop-down from `y`; the height they take. Character
/// view's are the game's dialog rows: plain words by a thin line, the one
/// picked a cyan plate cut at its foot's right.
fn list(d: &mut Draw, ink: &Ink, (x, y, w): (f64, f64, f64), r: &Row) -> f64 {
    let h = CHIP_H * r.picks.len() as f64;
    if !ink.hud {
        d.add(scene::rect(x, y, w, h, LIST_R, ink.fill, ink.edge, 1.0));
    }
    for (i, p) in r.picks.iter().enumerate() {
        let at = y + CHIP_H * i as f64;
        let words = match (p.on, ink.hud) {
            (true, _) => ink.on_disc,
            (_, true) => KEY_CYAN,
            _ => ink.text,
        };
        if ink.hud {
            if p.on {
                let s = art::chamfer(x, at, w, CHIP_H, 0.0, 0.0, CUT, 0.0);
                d.add_opt(scene::path(&s, ink.disc, 0, 0.0, false, false));
            } else {
                let line = alpha(KEY_CYAN, 0.5);
                d.add(scene::rect(x, at, 1.0, CHIP_H, 0.0, line, 0, 0.0));
            }
        } else if p.on {
            d.add(scene::rect(x, at, w, CHIP_H, LIST_R, ink.disc, 0, 0.0));
        }
        let left = if ink.hud { BAR + CHIP_PAD } else { CHIP_PAD };
        d.add(scene::text(
            x + left,
            at + 1.5,
            w - left - CHIP_PAD,
            CHIP_H - 2.0,
            p.label,
            words,
            Font::new(11.0),
            false,
            1,
            0,
        ));
        let id = format!("compose:pick:{}:{}", r.id, p.value);
        let hover = if p.on { 0 } else { ink.hover };
        let round = if ink.hud { 0.0 } else { LIST_R };
        d.add(scene::hit(&id, x, at, w, CHIP_H, round, scene::HAND, hover));
    }
    h
}

/// The tray over the box: a drop-down for each choice, the files' button
/// last, and what the mode picked means. The height it takes. The tray grows
/// upward, its foot on the box, so a list unfolds over its field: the field
/// stays under the pointer that opened it.
fn tray(d: &mut Draw, m: &dyn Measure, ink: &Ink, c: &Compose, y: f64) -> f64 {
    // the frame goes under what it holds, its height known only after
    let from = d.prims.len();
    let (x0, x1) = (TRAY_PAD, INNER - TRAY_PAD);
    let mut at = y + TRAY_PAD;
    let head = Font::new(10.0).bold();
    let said = |name: &str| {
        if ink.hud {
            name.to_uppercase()
        } else {
            name.to_string()
        }
    };
    let names = c.rows.iter().map(|r| r.name).chain(["Files"]);
    let col = names
        .map(|n| width(m, &said(n), head).ceil())
        .fold(0.0, f64::max);
    let fx = x0 + col + 8.0;
    let heading = |d: &mut Draw, at: f64, name: &str| {
        let hh = m.size("X", head, None, 0).1;
        d.add(scene::text(
            x0,
            at + (CHIP_H - hh) / 2.0,
            col,
            hh,
            &said(name),
            ink.head,
            head,
            false,
            1,
            0,
        ));
    };
    for r in &c.rows {
        if r.open {
            at += list(d, ink, (fx, at, x1 - fx), r) + LIST_GAP;
        }
        heading(d, at, r.name);
        field(d, ink, (fx, at, x1 - fx), r);
        at += CHIP_H + ROW_GAP;
    }
    heading(d, at, "Files");
    let add = [(
        "Add files\u{2026}".to_string(),
        "compose:files".to_string(),
        false,
    )];
    at += chips(d, m, ink, (fx, x1), at, &add);
    if !c.hint.is_empty() {
        at += TRAY_GAP;
        at += note(d, m, (x0, at, x1 - x0), &c.hint, ink.dim);
    }
    at += TRAY_PAD;
    let mut under = Draw::new(f64::from(d.opacity));
    let edge = if ink.hud {
        alpha(QUEST_RED, 0.6)
    } else {
        ink.edge
    };
    let fill = if ink.hud { ink.fill } else { 0 };
    frame(&mut under, ink, [0.0, y, INNER, at - y], 6.0, fill, edge);
    d.prims.splice(from..from, under.prims);
    at - y
}

/// What the tray takes from the talk over it, 0 while it is shut.
pub(super) fn tray_h(m: &dyn Measure, look: &Look, hud: bool, c: &Compose) -> f64 {
    if !c.tray {
        return 0.0;
    }
    tray(&mut Draw::new(1.0), m, &Ink::of(look, hud), c, 0.0) + TRAY_GAP
}

/// A round button of the box's row, `mark` its strokes about its middle;
/// `solid` is Send with something to send.
fn disc(
    d: &mut Draw,
    ink: &Ink,
    (x, y): (f64, f64),
    id: &str,
    (mark, k): (&Mark, f64),
    solid: bool,
) {
    let (fill, edge, stroke) = if solid {
        (ink.disc, 0, ink.on_disc)
    } else if ink.hud {
        // a key badge with nothing to press for
        (alpha(ink.disc, 0.4), 0, ink.on_disc)
    } else {
        (0, ink.edge, ink.dim)
    };
    let r = DISC / 2.0;
    d.add(scene::rect(x, y, DISC, DISC, r, fill, edge, 1.0));
    mark.draw(d, (x + r, y + r), k, 1.8, stroke);
    let hover = if solid {
        alpha(ink.on_disc, 0.15)
    } else {
        ink.hover
    };
    d.add(scene::hit(id, x, y, DISC, DISC, r, scene::HAND, hover));
}

/// One stroke of a mark, about its middle.
type Figure = &'static [(f64, f64)];

/// A mark: its strokes, or the shape they enclose.
struct Mark {
    figures: &'static [Figure],
    solid: bool,
}

impl Mark {
    /// Drawn about (x, y) at `k` times its size, a stroke `w` wide.
    fn draw(&self, d: &mut Draw, (x, y): (f64, f64), k: f64, w: f64, ink: u32) {
        let figures: Vec<_> = self
            .figures
            .iter()
            .map(|f| {
                let pts = f.iter().map(|(a, b)| (x + k * a, y + k * b)).collect();
                (pts, self.solid)
            })
            .collect();
        let s = Shape::from_figures(&figures);
        d.add_opt(if self.solid {
            scene::path(&s, ink, 0, 0.0, false, false)
        } else {
            scene::path(&s, 0, ink, w, true, true)
        });
    }
}

const PLUS: Mark = Mark {
    figures: &[&[(-5.0, 0.0), (5.0, 0.0)], &[(0.0, -5.0), (0.0, 5.0)]],
    solid: false,
};
const CROSS: Mark = Mark {
    figures: &[&[(-3.6, -3.6), (3.6, 3.6)], &[(-3.6, 3.6), (3.6, -3.6)]],
    solid: false,
};
const CARET: Mark = Mark {
    figures: &[&[(-3.0, -1.5), (0.0, 1.5), (3.0, -1.5)]],
    solid: false,
};
/// Send: a paper plane flying right, a little right of the middle, where its
/// weight looks centred.
const PLANE: Mark = Mark {
    figures: &[&[
        (-9.0, 9.0),
        (12.0, 0.0),
        (-9.0, -9.0),
        (-9.0, -2.0),
        (6.0, 0.0),
        (-9.0, 2.0),
    ]],
    solid: true,
};

/// The box's height for `text`: its lines, one at least, [LINES] at most.
fn words_h(m: &dyn Measure, text: &str) -> f64 {
    let line = m.size("x", TEXT, None, 0).1;
    // a line just begun holds nothing yet, and counts
    let held = if text.is_empty() || text.ends_with('\n') {
        format!("{text}x")
    } else {
        text.to_string()
    };
    m.size(&held, TEXT, Some(WORDS_W), 0)
        .1
        .clamp(line, line * LINES)
}

/// The message box from `y`, in the body's units; the height it takes, the
/// gap over it included.
pub(super) fn draw(
    d: &mut Draw,
    m: &dyn Measure,
    look: &Look,
    hud: bool,
    c: &Compose,
    y: f64,
) -> f64 {
    let ink = Ink::of(look, hud);
    let mut at = y + GAP;
    if c.tray {
        at += tray(d, m, &ink, c, at) + TRAY_GAP;
    }
    // what goes with it: the picks while the tray that shows them is shut,
    // then the files, each let go by a click
    let mut with: Vec<(String, String, bool)> = Vec::new();
    if !c.tray {
        with.extend(
            c.picked
                .iter()
                .map(|p| (p.to_string(), "compose:plus".to_string(), false)),
        );
    }
    with.extend(c.files.iter().enumerate().map(|(i, f)| {
        (
            format!("{f}  \u{00D7}"),
            format!("compose:unfile:{i}"),
            false,
        )
    }));
    let h = chips(d, m, &ink, (0.0, INNER), at, &with);
    if h > 0.0 {
        at += h + TRAY_GAP;
    }
    let bx = DISC + DISC_GAP;
    let said = if c.sending {
        Some(("sending\u{2026}", false))
    } else {
        c.said.as_ref().map(|(t, w)| (t.as_str(), *w))
    };
    // the line after a send, where it is marks: over the box, at its right;
    // at its left where the line of what is queued stands there
    let sent = said.and_then(|(t, warn)| Some((said_marks(t, warn, c.sending)?, t)));
    let mut queued_w = BOX_W;
    if let Some((parts, words)) = &sent {
        let w = marks_w(m, parts);
        if c.queued.is_empty() {
            at += marks_line(d, m, &ink, (bx + BOX_W - w, at), parts, words) + 2.0;
        } else {
            marks_line(d, m, &ink, (bx, at), parts, words);
            queued_w -= w + QUEUED_APART;
        }
    }
    // ending where the box ends, and no wider than its words: the hand
    // cursor is over nothing else
    if !c.queued.is_empty() {
        let f = Font::new(11.0);
        // "3 queued - next sends 14:05" is the queued mark and the count, the
        // run mark and the time; every other line keeps its words
        let marked = queued_time(&c.queued).map(|(n, time)| {
            let lead = super::META_MARK + super::SAID_GAP;
            let part = |mark, text: &str| {
                let (w, h) = m.size(text, f, None, 0);
                (mark, text.to_string(), lead + w.ceil(), h)
            };
            [part("queued", n), part("run", time)]
        });
        let (tw, th) = match &marked {
            Some([a, b]) => (a.2 + QUEUED_APART + b.2, a.3),
            None => m.size(&c.queued, f, None, 0),
        };
        let w = tw.ceil().min(queued_w);
        let x = bx + BOX_W - w;
        if let Some(parts) = marked {
            let mut px = x;
            for (mark, text, pw, _) in parts {
                let top = at + (th - super::META_MARK) / 2.0;
                super::view_mark(d, ink.hud, mark, px, top, super::META_MARK, ink.dim);
                let tx = px + super::META_MARK + super::SAID_GAP;
                let tw = pw - (tx - px);
                d.add(scene::text(tx, at, tw, th, &text, ink.dim, f, false, 1, 0));
                px += pw + QUEUED_APART;
            }
        } else {
            d.add(scene::text(
                x, at, w, th, &c.queued, ink.dim, f, false, 1, 2,
            ));
        }
        d.add(scene::hit(
            QUEUED,
            x,
            at,
            w,
            th,
            4.0,
            scene::HAND,
            ink.hover,
        ));
        at += th + 2.0;
    }
    let bh = (words_h(m, &c.text) + 2.0 * PAD_Y).max(DISC).ceil();
    // the buttons stay by the last line as the box grows
    let by = at + bh - DISC;
    let mark = if c.tray { &CROSS } else { &PLUS };
    // a key badge is lit while it can be pressed, and this one always can
    disc(d, &ink, (0.0, by), "compose:plus", (mark, 1.0), ink.hud);
    let edge = if c.focused { ink.lit } else { ink.edge };
    frame(d, &ink, [bx, at, BOX_W, bh], 11.0, ink.fill, edge);
    if c.text.is_empty() {
        let th = m.size(&c.to, TEXT, None, 0).1;
        d.add(scene::text(
            bx + PAD_X,
            at + PAD_Y,
            WORDS_W,
            th,
            &c.to,
            ink.dim,
            TEXT,
            false,
            1,
            0,
        ));
    }
    d.add(scene::hit(BOX, bx, at, BOX_W, bh, 0.0, scene::TEXT, 0));
    let full = !c.text.trim().is_empty() && !c.sending;
    disc(
        d,
        &ink,
        (INNER - DISC, by),
        "compose:send",
        (&PLANE, 0.55),
        full,
    );
    at += bh;
    if let Some((text, warn)) = said.filter(|_| sent.is_none()) {
        at += 4.0;
        let color = if warn { ink.warn } else { ink.dim };
        at += note(d, m, (bx, at, INNER - bx), text, color);
    }
    at - y
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{hud_card, look};
    use crate::scene::{Fixed, Prim};

    fn drawn(c: &Compose, hud: bool) -> (Vec<Prim>, f64) {
        let mut d = Draw::new(1.0);
        let l = if hud { hud_card() } else { look("dark") };
        let h = draw(&mut d, &Fixed, l, hud, c, 0.0);
        (d.prims, h)
    }

    fn hits(prims: &[Prim]) -> Vec<String> {
        prims
            .iter()
            .filter(|p| p.kind == 3)
            .map(|p| p.id.to_string())
            .collect()
    }

    fn said(prims: &[Prim], t: &str) -> bool {
        prims.iter().any(|p| p.kind == 1 && p.text.contains(t))
    }

    fn mode_row() -> Vec<Row> {
        vec![Row {
            name: "Mode",
            id: "mode",
            open: false,
            picks: vec![
                Pick {
                    value: "",
                    label: "Same as chat",
                    on: false,
                },
                Pick {
                    value: "plan",
                    label: "Plan",
                    on: true,
                },
            ],
        }]
    }

    #[test]
    fn plus_at_the_left_the_box_between_send_at_the_right_in_both_views() {
        let c = Compose {
            to: "Message Claude".into(),
            ..Default::default()
        };
        for hud in [false, true] {
            let (p, _) = drawn(&c, hud);
            assert_eq!(hits(&p), ["compose:plus", BOX, "compose:send"]);
            let x = |id: &str| p.iter().find(|q| q.id == id).unwrap().x;
            assert!(x("compose:plus") < x(BOX) && x(BOX) < x("compose:send"));
            assert!(said(&p, "Message Claude"), "the empty box says whose it is");
        }
        let typed = Compose {
            text: "hi".into(),
            ..c
        };
        let (p, _) = drawn(&typed, false);
        assert!(!said(&p, "Message Claude"));
        assert!(!said(&p, "hi"), "the words are the input's, not a prim");
    }

    /// The queue's line stands between what goes with the message and the
    /// box, ending where the box ends; with nothing queued there is none.
    #[test]
    fn what_is_queued_is_one_line_right_over_the_box_in_both_views() {
        let none = Compose {
            files: vec!["a.png".into()],
            ..Default::default()
        };
        let c = Compose {
            queued: "3 queued \u{B7} next sends 14:05".into(),
            ..none.clone()
        };
        for hud in [false, true] {
            let (p, bare) = drawn(&none, hud);
            assert!(!hits(&p).iter().any(|h| h == QUEUED), "hud {hud}");
            let (p, h) = drawn(&c, hud);
            assert_eq!(
                hits(&p),
                [
                    "compose:unfile:0",
                    QUEUED,
                    "compose:plus",
                    BOX,
                    "compose:send"
                ]
            );
            let of = |id: &str| p.iter().find(|q| q.id == id).unwrap();
            let (line, over, chip) = (of(QUEUED), of(BOX), of("compose:unfile:0"));
            assert!(
                (line.x + line.w - over.x - over.w).abs() < 0.01,
                "hud {hud}"
            );
            assert!(chip.y + chip.h <= line.y && line.y + line.h <= over.y);
            // the count and the time behind their marks, all inside the hit
            let of_text = |t: &str| p.iter().find(|q| q.kind == 1 && q.text == t);
            let (n, time) = (of_text("3").unwrap(), of_text("14:05").unwrap());
            assert!(n.x > line.x && n.x + n.w <= time.x);
            assert!(
                (time.x + time.w - line.x - line.w).abs() <= 1.0,
                "hud {hud}"
            );
            assert!(p.iter().all(|q| !q.text.contains("queued")), "hud {hud}");
            // two marks on the line, solid in Character view
            let marks: Vec<&Prim> = p
                .iter()
                .filter(|q| q.kind == 2 && q.y >= line.y && q.y + q.h <= line.y + line.h + 1.0)
                .collect();
            assert_eq!(marks.len(), 2, "hud {hud}");
            assert!(marks.iter().all(|q| (q.stroke.alpha() == 0) == hud));
            assert!(h > bare);
            // a line that says more than a time keeps its words
            let held = Compose {
                queued: "3 queued \u{B7} next after #12".into(),
                ..none.clone()
            };
            let (p, _) = drawn(&held, hud);
            let words = p.iter().find(|q| q.kind == 1 && q.text == held.queued);
            let line = p.iter().find(|q| q.id == QUEUED).unwrap();
            let words = words.unwrap();
            assert_eq!((words.x, words.w), (line.x, line.w), "the whole line is it");
        }
    }

    #[test]
    fn only_a_queued_line_with_a_time_is_drawn_as_marks() {
        for (line, marked) in [
            ("3 queued \u{B7} next sends 14:05", ("3", "14:05")),
            ("1 queued \u{B7} sends 14:05", ("1", "14:05")),
            ("12 queued \u{B7} next sends Sat 08:53", ("12", "Sat 08:53")),
        ] {
            assert_eq!(queued_time(line), Some(marked), "{line}");
        }
        for says in [
            "queued",
            "sends 14:05 (retry)",
            "sends Sat 08:53 (chat busy)",
            "after #12",
            "after #12 (chat busy)",
            "next",
            "when Claude is back",
            "auto-continues after the reset",
            "auto-continues 14:05",
            "held by VS Code's Codex extension - reload its window",
        ] {
            for head in ["1 queued \u{B7} ", "3 queued \u{B7} next "] {
                assert_eq!(queued_time(&format!("{head}{says}")), None, "{head}{says}");
            }
        }
        assert_eq!(queued_time(""), None);
    }

    #[test]
    fn the_box_grows_to_five_lines_and_no_more() {
        let h = |t: &str| {
            drawn(
                &Compose {
                    text: t.into(),
                    ..Default::default()
                },
                false,
            )
            .1
        };
        let long = "x".repeat(4000);
        assert_eq!(h(""), h("one"));
        assert!(h(&"x".repeat(80)) > h("one"));
        assert!(h(&long) > h(&"x".repeat(80)));
        assert_eq!(h(&long), h(&"x".repeat(8000)));
    }

    /// Nothing picked says nothing; a pick is a chip while the tray that
    /// shows it is shut.
    #[test]
    fn a_pick_stands_as_a_chip_only_when_made_and_only_with_the_tray_shut() {
        let mut c = Compose {
            rows: mode_row(),
            ..Default::default()
        };
        assert!(!said(&drawn(&c, false).0, "Plan"));
        c.picked = vec!["Plan"];
        assert!(said(&drawn(&c, false).0, "Plan"));
        c.tray = true;
        let (p, _) = drawn(&c, false);
        assert_eq!(p.iter().filter(|q| q.text == "Plan").count(), 1);
        assert!(!said(&p, "Same as chat"), "a shut list says its pick alone");
        assert_eq!(hits(&p)[..2], ["compose:open:mode", "compose:files"]);
        assert!(
            said(&drawn(&c, true).0, "MODE"),
            "red capitals in Character view"
        );
    }

    /// An open list stands over its field and moves nothing under it: the
    /// field stays where it was clicked, up from the box.
    #[test]
    fn a_list_unfolds_over_its_field() {
        let mut c = Compose {
            rows: mode_row(),
            tray: true,
            ..Default::default()
        };
        for hud in [false, true] {
            c.rows[0].open = false;
            let (p, shut) = drawn(&c, hud);
            let up = |p: &[Prim], h: f64, id: &str| {
                h - f64::from(p.iter().find(|q| q.id == id).unwrap().y)
            };
            let was = up(&p, shut, "compose:open:mode");
            c.rows[0].open = true;
            let (p, h) = drawn(&c, hud);
            assert_eq!(
                hits(&p)[..4],
                [
                    "compose:pick:mode:",
                    "compose:pick:mode:plan",
                    "compose:open:mode",
                    "compose:files"
                ]
            );
            assert!((up(&p, h, "compose:open:mode") - was).abs() < 0.01);
            assert!(h > shut);
        }
    }

    #[test]
    fn a_file_is_a_chip_that_lets_it_go_and_the_last_send_says_how_it_went() {
        let c = Compose {
            files: vec!["a.png".into(), "b.txt".into()],
            said: Some(("queued #4".into(), false)),
            ..Default::default()
        };
        let (p, _) = drawn(&c, false);
        assert_eq!(hits(&p)[..2], ["compose:unfile:0", "compose:unfile:1"]);
        assert!(said(&p, "queued #4"));
        let c = Compose { sending: true, ..c };
        // a send under way is the hourglass, its word Panel view's tooltip
        for hud in [false, true] {
            let (p, _) = drawn(&c, hud);
            assert!(!said(&p, "sending") && !said(&p, "queued #4"));
            assert_eq!(tips(&p).len(), usize::from(!hud), "hud {hud}");
        }
    }

    fn tips(p: &[Prim]) -> Vec<String> {
        p.iter()
            .filter_map(|q| q.id.strip_prefix(super::super::META_SAY))
            .map(str::to_string)
            .collect()
    }

    /// Those marks stand over the box and end where it ends; with a line of
    /// what is queued they share it, at its other end.
    #[test]
    fn the_marks_after_a_send_stand_over_the_box() {
        for (queued, hud) in [
            ("", false),
            ("", true),
            ("4 queued", false),
            ("4 queued", true),
        ] {
            let c = Compose {
                said: Some(("queued #12 for 'Fix it'".into(), false)),
                queued: queued.into(),
                ..Default::default()
            };
            let (p, _) = drawn(&c, hud);
            let at = |id: &str| p.iter().find(|q| q.id == id).unwrap();
            let num = p.iter().find(|q| q.text == "#12").unwrap();
            let edit = at(BOX);
            assert!(num.y + num.h <= edit.y, "{queued} {hud}");
            if queued.is_empty() {
                let (end, right) = (num.x + num.w, edit.x + edit.w);
                assert!((end - right).abs() < 0.5, "{hud}: {end} {right}");
            } else {
                let line = at(QUEUED);
                assert!(num.y == line.y && num.x + num.w < line.x, "{hud}");
            }
        }
    }

    /// The line after a send: marks and figures for a queued job, the whole
    /// words Panel view's tooltip; every other line keeps its words.
    #[test]
    fn the_line_after_a_send_is_marks_only_for_a_job_queued_whole() {
        let line = |t: &str, warn: bool, hud: bool| {
            let c = Compose {
                said: Some((t.into(), warn)),
                ..Default::default()
            };
            drawn(&c, hud).0
        };
        let whole = "queued #12 for 'Fix it' with 2 files (1 KB): a.png, b.png";
        for hud in [false, true] {
            let p = line(whole, false, hud);
            assert!(said(&p, "#12") && said(&p, "2"), "hud {hud}");
            assert!(!said(&p, "queued"), "hud {hud}");
            let want = if hud { vec![] } else { vec![whole.to_string()] };
            assert_eq!(tips(&p), want);
            for (t, warn) in [
                (
                    "queued #12 for 'Fix it' - could not take in 1 file(s)",
                    true,
                ),
                (whole, true),
                ("another message is still being sent - a moment", false),
            ] {
                let p = line(t, warn, hud);
                assert!(said(&p, t) && tips(&p).is_empty(), "{t}");
            }
        }
    }
}
