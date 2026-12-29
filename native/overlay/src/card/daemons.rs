// What runs in a chat's background, on its card: its agents, workflows and
// commands, as the collector lists them (the model's `Daemons`,
// chatq_overlay_collect::daemons). Character view draws them as the Breach
// Protocol screen's DAEMONS: a line of code slots while folded, a row for
// each opened out. Panel view says the same in the card's plain grid. Drawn
// before the talk's prims, so it never scrolls. A chat's running agents are
// also pips by its clock in the quest list ([pips]) and dots under its tile's
// icon (panel::draw_tile), its commands' after them ([marks], [lift],
// [breathing]).

use serde_json::Value;

use super::{INNER, WORD_W, elide, fold_mark, fold_way, grid_word, line, rule, run, width};
use crate::art::{self, Shape};
use crate::hud::{self, alpha};
use crate::look::Look;
use crate::model::{self, ClockSpec, DOT, get, s};
use crate::scene::{self, Draw, Font, Measure, Prim};

/// Its key among `In::open_runs`, so a click on `fold:daemons` opens it out
/// as one on a run of calls does. The app forgets it with the card: each
/// card comes up folded.
pub const KEY: &str = "daemons";

const LIME: u32 = 0xFFCFFF58;
const LIME_DIM: u32 = 0xFF93AD4D;
const INK: u32 = 0xFFEEF6D8;
const CYAN: u32 = 0xFF4FE3E6;
const PLATE: u32 = 0xFF100F1A;
const SLOT: u32 = 0xFF0D3338;
const PIP: u32 = 0xFF7FEDEB;

const CUT: f64 = 7.0;
const FOLDED_H: f64 = 28.0;
const HEAD_H: f64 = 22.0;
const ROW_H: f64 = 33.0;
const FOOT: f64 = 4.0;
const PAD: f64 = 10.0;
/// Under the panel, before the talk.
const GAP: f64 = 8.0;
/// A folded line's slots, and how many before "+N".
const MINI: f64 = 18.0;
const MINI_GAP: f64 = 9.0;
const MINI_PITCH: f64 = 23.0;
const MINIS: usize = 5;
const CODE: f64 = 21.0;
const NAME_X: f64 = 39.0;
/// The rows opened out before "+N more": as many as the talk has room to give.
const ROWS: usize = 5;
const MORE_H: f64 = 18.0;

/// One of them, its words ready to draw.
struct Task {
    kind: String,
    name: String,
    /// "Sonnet 5.6 \u{B7} 88k", or its kind
    under: String,
    /// its model's two letters; none for a command
    code: String,
    clock: String,
}

fn is_agent(kind: &str) -> bool {
    kind == "agent" || kind == "workflow"
}

/// A row's marks, true for an agent's: its chat's agents first, a workflow
/// as one of them, then its commands.
pub fn marks(row: &Value) -> Vec<bool> {
    let mut out: Vec<bool> = model::list(row, "daemons")
        .iter()
        .map(|d| is_agent(&s(d, "kind")))
        .collect();
    out.sort_by_key(|agent| !agent);
    out
}

/// Whether a tile's dot is hollow: with animations off (`still`) nothing moves,
/// and a command's is hollow to tell it from an agent's.
pub fn hollow(agent: bool, still: bool) -> bool {
    !agent && still
}

/// A breath of a running agent's dot in Panel view, ms: slow and with no
/// edge to it, as a blink there read as a chat asking to be looked at.
pub const BREATH_MS: i64 = 3000;
/// A dot's strength at the bottom of its breath.
const BREATH_LOW: f64 = 0.35;

/// The dots' strength at `now`: full on every third whole second, a cosine
/// down to BREATH_LOW and back.
pub fn breath(now: i64) -> f64 {
    let turn = now.rem_euclid(BREATH_MS) as f64 / BREATH_MS as f64;
    let up = (1.0 + (turn * std::f64::consts::TAU).cos()) / 2.0;
    BREATH_LOW + (1.0 - BREATH_LOW) * up
}

/// `p`, a dot's fill, as it is at `now`: an agent's breathes, a command's is
/// steady. Between redraws it is stepped in place (App::marks_step).
pub fn breathing(mut p: Prim, agent: bool, now: i64, still: bool) -> Prim {
    if !agent || still {
        return p;
    }
    p.breath = i32::from(p.fill.alpha());
    scene::breathed(p, breath(now))
}

/// A hop of a running agent's pip in Character view, ms, as the game's RAM
/// cells do that a picked quickhack takes (its `memorySelected`, looped by
/// QuickhacksListGameController.UpdateMemoryBar): up with an ease, held, then
/// down at once. Timed off a 30 fps clip of it: up by about 300 ms, down from
/// about 450.
const HOP_MS: i64 = 550;
const HOP_UP: f64 = 300.0;
const HOP_HELD: f64 = 450.0;
/// How high a pip hops, units. The game's cells rise a 22nd of their height,
/// which on a pip this small would not be seen.
pub const HOP_LIFT: f64 = 1.75;

/// How far above their place the agents' pips are at `now`, units: all of
/// them together, as the game's.
pub fn lift(now: i64) -> f64 {
    let t = now.rem_euclid(HOP_MS) as f64;
    HOP_LIFT
        * if t < HOP_UP {
            (1.0 - (t / HOP_UP * std::f64::consts::PI).cos()) / 2.0
        } else if t < HOP_HELD {
            1.0
        } else {
            1.0 - (t - HOP_HELD) / (HOP_MS as f64 - HOP_HELD)
        }
}

/// "Opus 5.6 \u{B7} 224k", as much of it as is known.
fn context(v: &Value) -> String {
    let mut out = s(v, "Model");
    if let Some(n) = get(v, "Tokens").and_then(Value::as_i64) {
        if !out.is_empty() {
            out.push_str(&format!(" {DOT} "));
        }
        out.push_str(&crate::talk::count_words(n));
    }
    out
}

fn code(kind: &str, model: &str) -> String {
    let family = model.split(' ').next().unwrap_or_default();
    match (kind, family) {
        ("workflow", _) => "WF".into(),
        ("agent", "Haiku") => "HK".into(),
        ("agent", "Sonnet") => "SN".into(),
        ("agent", "Opus") => "OP".into(),
        ("agent", "Fable") => "FB".into(),
        ("agent", _) => "AG".into(),
        _ => String::new(),
    }
}

/// The model's list, the agents before the commands.
fn tasks(md: &Value, now: i64) -> Vec<Task> {
    let Some(v) = get(md, "Daemons") else {
        return Vec::new();
    };
    let mut out: Vec<Task> = model::list(v, "List")
        .iter()
        .map(|t| {
            let kind = s(t, "Kind");
            let name = s(t, "Name");
            let ctx = context(t);
            let from = get(t, "Since").and_then(Value::as_i64);
            let clock = from.map_or_else(String::new, |_| {
                let spec = ClockSpec {
                    from,
                    to: None,
                    hold: false,
                    live: true,
                };
                model::format_row_clock(&spec, now).trim().to_string()
            });
            Task {
                name: if name.is_empty() { kind.clone() } else { name },
                under: if ctx.is_empty() { kind.clone() } else { ctx },
                code: code(&kind, &s(t, "Model")),
                clock,
                kind,
            }
        })
        .collect();
    out.sort_by_key(|t| !is_agent(&t.kind));
    out
}

/// The panel at body y `y`: how tall it is with the gap under it, 0 for a
/// chat with nothing running, and how much of that its rows opened out are,
/// which the talk gives up so the card stays as tall and its header under
/// the pointer.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    d: &mut Draw,
    m: &dyn Measure,
    look: &Look,
    hud: bool,
    md: &Value,
    now: i64,
    open: bool,
    y: f64,
) -> (f64, f64) {
    let list = tasks(md, now);
    if list.is_empty() {
        return (0.0, 0.0);
    }
    let chat = get(md, "Daemons")
        .and_then(|v| get(v, "Chat"))
        .map_or_else(String::new, context);
    if hud {
        breach(d, m, &list, &chat, open, y)
    } else {
        plain(d, m, look, &list, &chat, open, y)
    }
}

/// How tall the folded panel is with the gap under it: the room the talk of a
/// chat with nothing running has instead, so every chat's card is as tall.
pub fn folded_h(m: &dyn Measure, look: &Look, hud: bool) -> f64 {
    let md = serde_json::json!({ "Daemons": { "List": [{ "Kind": "shell" }] } });
    draw(&mut Draw::new(1.0), m, look, hud, &md, 0, false, 0.0).0
}

/// `text` on one line about `cy`, from `x`, or up to it when `right`.
#[allow(clippy::too_many_arguments)]
fn put(
    d: &mut Draw,
    m: &dyn Measure,
    text: &str,
    x: f64,
    cy: f64,
    color: u32,
    font: Font,
    right: bool,
) -> f64 {
    let h = m.size(text, font, None, 0).1;
    let w = width(m, text, font);
    let x = if right { x - w } else { x };
    d.add(scene::text(
        x,
        cy - h / 2.0,
        w + 1.0,
        h,
        text,
        color,
        font,
        false,
        0,
        0,
    ));
    w
}

/// `text`, cut with an ellipsis only where it is wider than `w`.
fn fitted(m: &dyn Measure, text: &str, font: Font, w: f64) -> String {
    if width(m, text, font) <= w {
        text.into()
    } else {
        elide(m, text, font, w)
    }
}

fn chevron(d: &mut Draw, cx: f64, cy: f64, up: bool, color: u32) {
    let k = if up { -2.0 } else { 2.0 };
    let v = Shape::parse(&format!(
        "M {} {} L {} {} L {} {}",
        cx - 4.0,
        cy - k,
        cx,
        cy + k,
        cx + 4.0,
        cy - k
    ));
    d.add_opt(scene::path(&v, 0, color, 1.5, false, false));
}

/// A slot of the breach screen, `side` square: its model's letters over a
/// lime line, or empty and dashed for a command.
fn slot(d: &mut Draw, m: &dyn Measure, t: &Task, x: f64, y: f64, side: f64, face: &'static str) {
    if t.code.is_empty() {
        let edge = art::dashed_rrect(x + 0.5, y + 0.5, side - 1.0, side - 1.0, 0.0, 3.0, 2.25);
        d.add_opt(scene::path(&edge, 0, LIME_DIM, 1.0, false, false));
        return;
    }
    d.add(scene::rect(x, y, side, side, 0.0, SLOT, CYAN, 1.2));
    let f = Font::new(side * 0.55).weight(600).face(face);
    let w = width(m, &t.code, f);
    put(
        d,
        m,
        &t.code,
        x + (side - w) / 2.0,
        y + side * 0.46,
        CYAN,
        f,
        false,
    );
    d.add(scene::rect(
        x + 2.4,
        y + (side * 0.86).floor(),
        side - 4.8,
        1.2,
        0.0,
        LIME,
        0,
        0.0,
    ));
}

fn breach(
    d: &mut Draw,
    m: &dyn Measure,
    list: &[Task],
    chat: &str,
    open: bool,
    y: f64,
) -> (f64, f64) {
    let face = hud::face(m);
    let f = |size: f64| Font::new(size).face(face);
    let caps = f(12.5).weight(600);
    let shown = list.len().min(ROWS);
    let more = list.len() - shown;
    let h = if open {
        HEAD_H + shown as f64 * ROW_H + if more > 0 { MORE_H } else { 0.0 } + FOOT
    } else {
        FOLDED_H
    };
    let head = if open { HEAD_H } else { FOLDED_H };
    let frame = art::chamfer(0.5, y + 0.5, INNER - 1.0, h - 1.0, CUT, 0.0, 0.0, 0.0);
    d.add_opt(scene::path(&frame, PLATE, LIME, 1.0, false, false));
    let cy = y + head / 2.0;
    let slots = PAD + put(d, m, "DAEMONS", PAD, cy, LIME, caps, false) + MINI_GAP;
    let mark = (INNER - 13.0, cy);
    fold_mark(d, mark, fold_way(open), 9.0, LIME, alpha(LIME, 0.3));
    // the header alone folds it again, the whole line opens it
    d.add(scene::hit(
        &format!("fold:{KEY}"),
        0.0,
        y,
        INNER,
        head,
        0.0,
        scene::HAND,
        0,
    ));
    if !open {
        for (i, t) in list.iter().take(MINIS).enumerate() {
            let x = slots + i as f64 * MINI_PITCH;
            slot(d, m, t, x, y + (FOLDED_H - MINI) / 2.0, MINI, face);
        }
        if list.len() > MINIS {
            let x = slots + MINIS as f64 * MINI_PITCH;
            let n = format!("+{}", list.len() - MINIS);
            put(d, m, &n, x, cy, LIME, caps, false);
        }
        return (h + GAP, 0.0);
    }
    d.add(scene::rect(
        1.0,
        y + HEAD_H - 1.0,
        INNER - 2.0,
        1.0,
        0.0,
        hud::alpha(LIME, 0.35),
        0,
        0.0,
    ));
    if !chat.is_empty() {
        let chat = format!("Chat: {chat}");
        let chat = fitted(m, &chat, f(11.0), INNER - 26.0 - slots);
        put(d, m, &chat, INNER - 26.0, cy, LIME_DIM, f(11.0), true);
    }
    let mut ry = y + HEAD_H + 3.0;
    for t in &list[..shown] {
        slot(d, m, t, 9.0, ry + (ROW_H - CODE) / 2.0 - 1.0, CODE, face);
        let (top, foot) = (ry + 9.0, ry + 22.5);
        let cw = put(d, m, &t.clock, INNER - 8.0, top, LIME, f(11.5), true);
        let room = INNER - 8.0 - cw - 8.0 - NAME_X;
        let nf = f(13.0).weight(500);
        put(
            d,
            m,
            &fitted(m, &t.name, nf, room),
            NAME_X,
            top,
            INK,
            nf,
            false,
        );
        let under = fitted(m, &t.under, f(11.0), INNER - 8.0 - NAME_X);
        put(d, m, &under, NAME_X, foot, LIME_DIM, f(11.0), false);
        ry += ROW_H;
    }
    if more > 0 {
        let words = format!("+{more} more");
        put(
            d,
            m,
            &words,
            NAME_X,
            ry + MORE_H / 2.0 - 1.0,
            LIME,
            f(11.5),
            false,
        );
    }
    (h + GAP, h - FOLDED_H)
}

/// "3 agents \u{B7} 1 command", what Panel view's folded line says.
fn count_line(list: &[Task]) -> String {
    let agents = list.iter().filter(|t| is_agent(&t.kind)).count();
    let words = |n: usize, one: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{n} {one}s")),
    };
    [
        words(agents, "agent"),
        words(list.len() - agents, "command"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(&format!(" {DOT} "))
}

fn plain(
    d: &mut Draw,
    m: &dyn Measure,
    look: &Look,
    list: &[Task],
    chat: &str,
    open: bool,
    y: f64,
) -> (f64, f64) {
    let c = |n: &str| look.argb(n);
    let (f12, f11) = (Font::new(12.0), Font::new(11.0));
    let runs = [run(count_line(list), c("text"), f12)];
    let room = INNER - WORD_W;
    let h = line(d, m, &runs, f12, WORD_W, y + 2.0, room - 16.0);
    let step = grid_word(d, m, look, "RUNNING", "faint", y, 2.0, h);
    chevron(d, INNER - 6.0, y + 2.0 + h / 2.0, open, c("dim"));
    d.add(scene::hit(
        &format!("fold:{KEY}"),
        0.0,
        y,
        INNER,
        step,
        0.0,
        scene::HAND,
        0,
    ));
    let mut ry = y + step;
    if open {
        let shown = list.len().min(ROWS);
        let (lh, sh) = (m.size("Ag", f12, None, 0).1, m.size("Ag", f11, None, 0).1);
        if !chat.is_empty() {
            let words = fitted(m, &format!("Chat: {chat}"), f11, room);
            put(
                d,
                m,
                &words,
                WORD_W,
                ry - 1.0 + sh / 2.0,
                c("faint"),
                f11,
                false,
            );
            ry += sh - 1.0;
        }
        for t in &list[..shown] {
            ry += 4.0;
            let cy = ry + lh / 2.0;
            let cw = put(d, m, &t.clock, INNER, cy, c("dim"), f11, true);
            let name = fitted(m, &t.name, f12, room - cw - 8.0);
            put(d, m, &name, WORD_W, cy, c("text"), f12, false);
            ry += lh;
            put(
                d,
                m,
                &fitted(m, &t.under, f11, room),
                WORD_W,
                ry + sh / 2.0,
                c("faint"),
                f11,
                false,
            );
            ry += sh;
        }
        if list.len() > shown {
            ry += 4.0;
            let words = format!("+{} more", list.len() - shown);
            put(d, m, &words, WORD_W, ry + sh / 2.0, c("faint"), f11, false);
            ry += sh;
        }
    }
    (rule(d, look, ry) - y, ry - y - step)
}

const PIP_W: f64 = 4.0;
const PIP_H: f64 = 12.0;
const PIP_PITCH: f64 = 6.2;
const PIPS: usize = 4;
/// A pip's colours, the game's RAM cell's in use and a plain one's, off the
/// same clip.
const PIP_USED: u32 = 0xFF72_F1F9;
const PIP_PLAIN: u32 = 0xFF31_878F;
/// The glow round one in use, as ever wider shapes of it: by how much, units,
/// and how strong each is.
const PIP_GLOW: [(f64, f64); 3] = [(2.4, 0.08), (1.6, 0.12), (0.8, 0.2)];
const PLUS: f64 = 6.0;
/// Between the title and the pips.
const PIPS_GAP: f64 = 8.0;

/// What `n` pips take of a quest row's title, the gap before them
/// too.
pub fn pips_w(n: usize) -> f64 {
    let k = n.min(PIPS) as f64;
    match n {
        0 => 0.0,
        _ if n > PIPS => k * PIP_PITCH + PLUS + PIPS_GAP,
        _ => k * PIP_PITCH + PIPS_GAP,
    }
}

/// A chat's `marks` by its clock in the quest list, as the game's RAM cells:
/// up to `right`, about `cy`; past four a "+" on their left. An agent's is a
/// cell in use, lit, with a glow, and hopping ([lift]); a command's a plain
/// one, dimmer and still. With animations off (`still`) none hops.
pub fn pips(d: &mut Draw, right: f64, cy: f64, marks: &[bool], now: i64, still: bool) {
    let k = marks.len().min(PIPS);
    let left = |i: usize| right - PIP_W - i as f64 * PIP_PITCH;
    // `grow` units larger all round
    let cell = |i: usize, grow: f64, fill: u32| {
        let p = art::chamfer(
            left(i) - grow,
            cy - PIP_H / 2.0 - grow,
            PIP_W + 2.0 * grow,
            PIP_H + 2.0 * grow,
            0.0,
            0.0,
            0.0,
            PIP_W * 0.45 + grow * 0.6,
        );
        scene::path(&p, fill, 0, 0.0, false, false)
    };
    let hopping = |p: Option<Prim>| {
        p.map(|mut p| {
            if !still {
                (p.hops, p.lift) = (true, lift(now) as f32);
            }
            p
        })
    };
    let shown = || marks[..k].iter().rev().enumerate();
    // every glow under every cell, as they reach the next one
    for (i, _) in shown().filter(|(_, agent)| **agent) {
        for (grow, a) in PIP_GLOW {
            d.add_opt(hopping(cell(i, grow, alpha(PIP_USED, a))));
        }
    }
    for (i, &agent) in shown() {
        d.add_opt(if agent {
            hopping(cell(i, 0.0, PIP_USED))
        } else {
            cell(i, 0.0, PIP_PLAIN)
        });
    }
    if marks.len() > PIPS {
        plus(d, left(k - 1) - 2.0 - PLUS / 2.0, cy, PLUS, PIP);
    }
}

/// A "+" `side` wide about (cx, cy).
fn plus(d: &mut Draw, cx: f64, cy: f64, side: f64, color: u32) {
    let (r, t) = (side / 2.0, 1.3);
    d.add(scene::rect(
        cx - r,
        cy - t / 2.0,
        side,
        t,
        0.0,
        color,
        0,
        0.0,
    ));
    d.add(scene::rect(
        cx - t / 2.0,
        cy - r,
        t,
        side,
        0.0,
        color,
        0,
        0.0,
    ));
}
