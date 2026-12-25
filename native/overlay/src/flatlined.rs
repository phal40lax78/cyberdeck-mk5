// Character view's flatline over the whole screen, as the game's death
// screen plays it ("Flatlined.mp4", measured at 20 frames a second from
// its 3.8 s): a 5 h window running out tears the screen red and blacks it
// out, the failure screen builds at its middle (ATTENTION, CRITICAL SYSTEM
// FAILURE, the memory log and its bar, the FATAL ERROR and BRAIN DAMAGE
// panels), clears, and FLATLINED types into its box beside a skull and
// slides to the left, where the menu comes up under it. The capture's own
// first two seconds are gameplay torn red; here they are the user's screen,
// the window clear but for the tears until the blackout.
//
// The menu is the cut-off chats' setting (the settings box's Cut off row):
// REBOOT AT RESET auto-continues them, ASK PER CHAT asks at the reset, JACK
// OUT only dismisses. The setting in force is bracketed, as the game's
// LOAD LAST CHECKPOINT is; the pointer moves the bracket. Left alone it goes
// after HOLD_MS, the setting kept (app/stage.rs, App::flat_hit).
//
// Units are 1080p game pixels: the failure screen stands at the window's
// middle, the menu at its left edge and the telemetry in its corners, as
// on a 1920 x 1080 screen.

use crate::art::{Shape, chamfer};
use crate::bars;
use crate::hud::{self, alpha};
use crate::scene::{self, Draw, Font, Measure, Prim};

/// The tears over the screen until GLITCH_END, the blackout until
/// BLACK_END, ms; the capture's frames FRAME apart from there.
pub const GLITCH_END: i64 = 1200;
pub const BLACK_END: i64 = 1800;
const FRAME: i64 = 50;

/// When the capture's frame `i` shows (frame 2, its blank navy, at
/// BLACK_END).
const fn at(i: i64) -> i64 {
    BLACK_END + (i - 2) * FRAME
}

/// The capture's frame showing `t` ms in: 2 at BLACK_END.
fn frame(t: i64) -> i64 {
    2 + (t - BLACK_END).div_euclid(FRAME)
}

/// When the menu takes the pointer, when the screen rests, and how long it
/// waits there for a pick.
const MENU_FRAME: i64 = 44;
#[cfg(test)]
const MENU_AT: i64 = at(MENU_FRAME);
pub const SETTLE: i64 = at(51);
pub const HOLD_MS: i64 = 60_000;
pub const END: i64 = SETTLE + HOLD_MS;

/// The menu: each item's id and words. The first two are the Cut off row's
/// `continue` and `ask`; the last only dismisses.
pub const MENU: [(&str, &str); 3] = [
    ("flat:continue", "REBOOT AT RESET"),
    ("flat:ask", "ASK PER CHAT"),
    ("flat:out", "JACK OUT"),
];
/// A click off the menu once it is up: as JACK OUT.
pub const OFF_MENU: &str = "flat:off";

/// The capture's inks.
const RED: u32 = 0xFFEF_4F5A;
const RED_TEXT: u32 = 0xFFE8_505E;
const RED_DARK: u32 = 0xFFA3_202C;
const RED_DIM: u32 = 0xFF7A_1A24;
const FLAT_RED: u32 = 0xFFED_5463;
const PICKED: u32 = 0xFFF2_E79A;
const CYAN: u32 = 0xFF5F_E8F0;
const PALE: u32 = 0xFFE6_F6F8;
const NAVY: u32 = 0xFF0A_0D1A;
const TOP: u32 = 0xFF1D_0009;
const MID: u32 = 0xFF0C_030E;
const FOOT: u32 = 0xFF04_0614;

/// FLATLINED's size and the menu's, their left, the menu's first middle
/// and its pitch, and the bracket's box round an item.
const FLAT_FONT: f64 = 66.0;
const MENU_FONT: f64 = 22.0;
const TEXT_X: f64 = 198.0;
const MENU_X: f64 = 189.0;
const MENU_Y: f64 = 568.0;
const MENU_PITCH: f64 = 59.0;
const ITEM: (f64, f64, f64) = (173.0, 364.0, 66.0);
/// The skull's box: its drawing's left at SKULL_X, its top at SKULL_Y.
const SKULL: f64 = 120.0;
const SKULL_Y: f64 = 365.0;
const SKULL_X: f64 = 90.0;

/// What a frame needs: `t` ms since the 5 h window ran out (animations off
/// with `still`: the screen at rest from the start), the line under
/// FLATLINED ("CLAUDE · 5H LIMIT · RESETS AT 10:53"), and the item the
/// bracket stands on.
pub struct Screen<'a> {
    pub t: i64,
    pub still: bool,
    pub info: &'a str,
    pub lit: usize,
}

/// A flatline playing, App's: its line under FLATLINED, when it began
/// (epoch ms), the item under the pointer and the one pressed.
pub struct Run {
    pub info: String,
    pub at: i64,
    pub hover: Option<usize>,
    pub press: Option<String>,
}

/// The 5 h windows that ran out between the bars `prev` and `next`
/// (bars::after's): their keys ("claude:5h"). One first seen empty is
/// none: the screen is for the running out, not for a start after it.
pub fn ran_out(
    prev: &std::collections::BTreeMap<String, bars::Bar>,
    next: &std::collections::BTreeMap<String, bars::Bar>,
) -> Vec<String> {
    next.iter()
        .filter(|(k, b)| {
            k.ends_with(":5h") && b.left <= 0.0 && prev.get(*k).is_some_and(|p| p.left > 0.0)
        })
        .map(|(k, _)| k.clone())
        .collect()
}

/// The menu item of the Cut off row's value (on, ask, off).
pub fn lit_of(auto: &str) -> usize {
    match auto {
        "on" => 0,
        "ask" => 1,
        _ => 2,
    }
}

/// The screen's time as drawn: at rest from the start without motion.
pub fn shown_t(t: i64, still: bool) -> i64 {
    if still { t.max(SETTLE) } else { t }
}

/// Whether the hold is up.
pub fn over(t: i64) -> bool {
    t >= END
}

/// The next frame after `t`, ms from the start: a 30th of a second on
/// until it rests, then each second of the countdown; None once over.
pub fn wake(t: i64, still: bool) -> Option<i64> {
    let t = shown_t(t, still);
    if over(t) {
        None
    } else if t < SETTLE {
        Some(hud::step_at(hud::step(t) + 1).min(SETTLE))
    } else {
        Some((SETTLE + ((t - SETTLE) / 1000 + 1) * 1000).min(END))
    }
}

/// A rough hash, for the tears and the numbers: the same each frame drawn.
fn hash(a: i64, b: i64) -> u64 {
    let mut x =
        (a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (b as u64).wrapping_add(0x632B_E59B);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^ (x >> 32)
}

/// hud::mix, `f` kept in 0 to 1. It keeps `a`'s alpha: the grounds mixed
/// here are all opaque.
fn mix(a: u32, b: u32, f: f64) -> u32 {
    hud::mix(a, b, f.clamp(0.0, 1.0))
}

fn rect(d: &mut Draw, x: f64, y: f64, w: f64, h: f64, fill: u32) {
    d.add(scene::rect(x, y, w, h, 0.0, fill, 0, 0.0));
}

fn frame_rect(d: &mut Draw, x: f64, y: f64, w: f64, h: f64, stroke: u32, sw: f64) {
    d.add(scene::rect(x, y, w, h, 0.0, 0, stroke, sw));
}

#[allow(clippy::too_many_arguments)]
fn text(d: &mut Draw, x: f64, y: f64, w: f64, s: &str, ink: u32, f: Font, align: i32) {
    d.add(scene::text(
        x,
        y,
        w,
        f.size * 1.5,
        s,
        ink,
        f,
        false,
        1,
        align,
    ));
}

/// The warning triangle, `size` wide from `x`, its top `y`, its mark in it.
fn warn(d: &mut Draw, x: f64, y: f64, size: f64, ink: u32, sw: f64) {
    let h = size * 0.8;
    let tri = Shape::poly(&[(x + size / 2.0, y), (x + size, y + h), (x, y + h)]);
    d.add_opt(scene::path(&tri, 0, ink, sw, false, false));
    rect(
        d,
        x + size / 2.0 - sw / 2.0,
        y + h * 0.32,
        sw,
        h * 0.34,
        ink,
    );
    rect(d, x + size / 2.0 - sw / 2.0, y + h * 0.74, sw, sw, ink);
}

/// The screen's prims for a window `w` x `h` units.
pub fn prims(
    m: &dyn Measure,
    face: &'static str,
    s: &Screen,
    w: f64,
    h: f64,
    opacity: f64,
) -> Vec<Prim> {
    let mut d = Draw::new(opacity);
    let t = shown_t(s.t, s.still);
    if t < BLACK_END {
        tears(&mut d, t, w, h);
        return d.prims;
    }
    let i = frame(t);
    let f = |size: f64| Font::new(size).face(face);
    // the ground: navy, its top reddening as the failure builds
    let red = ((i - 5) as f64 / 13.0).clamp(0.0, 1.0);
    let bands = 36;
    for b in 0..bands {
        let y = b as f64 / bands as f64;
        let ink = if y < 0.5 {
            mix(mix(NAVY, TOP, red), mix(NAVY, MID, red), y * 2.0)
        } else {
            mix(mix(NAVY, MID, red), FOOT, (y - 0.5) * 2.0)
        };
        rect(&mut d, 0.0, y * h, w, h / bands as f64 + 1.0, ink);
    }
    // the capture's screen, 1920 x 1080, at the middle
    let (cx, cy) = (w / 2.0 - 960.0, h / 2.0 - 540.0);
    if i >= 18 {
        numbers(&mut d, f(11.0), cx, cy);
    }
    if i >= 44 {
        glow(&mut d, h, if i == 44 { 0.5 } else { 1.0 });
    }
    if i >= 26 {
        telemetry(&mut d, f(7.0), w, h, i >= 40, i >= 46);
    }
    if i < 32 {
        failure(&mut d, face, i, cx, cy);
    }
    if i >= 30 {
        flatlined(&mut d, m, face, s, i, cx, cy);
    }
    if i >= MENU_FRAME {
        countdown(&mut d, m, face, t, w, h);
    }
    d.prims
}

/// The capture's first two seconds over the user's own screen: a red
/// tint deepening and bands torn across it, a new set each 30th of a
/// second, then the black coming up over them.
fn tears(d: &mut Draw, t: i64, w: f64, h: f64) {
    let k = hud::step(t);
    let grow = (t as f64 / GLITCH_END as f64).min(1.0);
    rect(d, 0.0, 0.0, w, h, alpha(0xFF5A_0A14, 0.12 + 0.22 * grow));
    let n = 5 + (hash(k, 99) % 6) as i64 + (grow * 6.0) as i64;
    for j in 0..n {
        let r = hash(k, j);
        let y = (r % 1000) as f64 / 1000.0 * h;
        let th = 2.0 + ((r >> 10) % 28) as f64;
        let x = ((r >> 20) % 1000) as f64 / 1000.0 * w * 0.6 - w * 0.1;
        let tw = w * (0.3 + ((r >> 30) % 70) as f64 / 100.0);
        let ink = match (r >> 40) % 4 {
            0 => alpha(0xFFFF_C0C8, 0.22),
            1 => alpha(0xFF00_0000, 0.55),
            _ => alpha(RED, 0.35 + 0.3 * grow),
        };
        rect(d, x, y, tw, th, ink);
    }
    if t >= GLITCH_END {
        let black = (t - GLITCH_END) as f64 / (BLACK_END - GLITCH_END) as f64;
        rect(d, 0.0, 0.0, w, h, alpha(0xFF00_0000, black));
    }
}

/// The faint columns of numbers behind, two blocks of two.
fn numbers(d: &mut Draw, f: Font, cx: f64, cy: f64) {
    let ink = alpha(RED, 0.13);
    for (bx, y0, y1) in [(690.0, 470.0, 1040.0), (1440.0, 170.0, 910.0)] {
        for col in 0..2 {
            let mut y = y0;
            let mut row = 0;
            while y < y1 {
                let r = hash(bx as i64 + col, row);
                if !r.is_multiple_of(7) {
                    let s = format!("0.{:04}", r % 10_000);
                    text(d, cx + bx + col as f64 * 105.0, cy + y, 60.0, &s, ink, f, 0);
                }
                y += 15.0;
                row += 1;
            }
        }
    }
}

/// The menu's lit band at the left, its red rule at its left edge.
fn glow(d: &mut Draw, h: f64, k: f64) {
    rect(d, 135.0, 0.0, 3.0, h, alpha(RED, 0.18 * k));
    // brightest at its middle, fading up and down and out to the right
    let (rows, step) = (12, 20.0);
    for r in 0..rows {
        let y = r as f64 / rows as f64;
        let ay = 0.55 + 0.45 * (1.0 - (y + 0.5 / rows as f64 - 0.5).abs() * 2.0);
        let mut x: f64 = 138.0;
        while x < 620.0 {
            let ax = ((620.0 - x) / 220.0).min(1.0);
            let a = 0.085 * ax * ay * k;
            // whole units each, meeting edge to edge: an overlap would
            // show as a brighter seam
            let (y0, y1) = ((y * h).round(), ((r + 1) as f64 / rows as f64 * h).round());
            rect(d, x, y0, step, y1 - y0, alpha(0xFFFF_E8EE, a));
            x += step;
        }
    }
}

/// The corners' telemetry: the top right's from the panels' fading, the
/// top left's from the slide, the bottom left's at rest.
fn telemetry(d: &mut Draw, f: Font, w: f64, h: f64, left: bool, foot: bool) {
    let ink = alpha(RED, 0.8);
    let corner = |d: &mut Draw, x: f64, cw: f64, words: &str, right: bool| {
        rect(d, x, 47.0, cw, 15.0, RED_DIM);
        frame_rect(d, x, 47.0, cw, 32.0, RED_DIM, 1.0);
        let (tx, align) = if right { (x, 2) } else { (x + 4.0, 0) };
        text(d, tx, 64.0, cw - 4.0, words, alpha(RED, 0.7), f, align);
    };
    let rows = |d: &mut Draw, xs: [f64; 3], ys: [f64; 3]| {
        for y in ys {
            for (x, s) in xs.iter().zip(["00", "000 X 0000", "0 X000000"]) {
                text(d, *x, y, 80.0, s, ink, f, 0);
            }
        }
    };
    let rx = w - 1920.0;
    corner(
        d,
        rx + 1617.0,
        249.0,
        "CORE CRITICAL ERROR AT POINT 0.0 0002 9 83 XX.00",
        true,
    );
    rows(
        d,
        [rx + 1727.0, rx + 1767.0, rx + 1825.0],
        [92.0, 104.0, 127.0],
    );
    if left {
        corner(d, 46.0, 174.0, "CONNECTION LOST", false);
        rows(d, [46.0, 88.0, 146.0], [86.0, 98.0, 127.0]);
    }
    if foot {
        let by = h - 1080.0;
        for j in 0..4 {
            rect(
                d,
                46.0 + j as f64 * 36.0,
                by + 910.0,
                24.0,
                1.0,
                alpha(RED, 0.5),
            );
        }
        text(
            d,
            46.0,
            by + 950.0,
            220.0,
            "FATAL SYSTEM ERROR X00302 X 030",
            ink,
            f,
            0,
        );
        frame_rect(d, 46.0, by + 972.0, 214.0, 15.0, alpha(RED, 0.6), 1.0);
        warn(d, 48.0, by + 974.0, 11.0, ink, 1.0);
        text(
            d,
            66.0,
            by + 974.0,
            190.0,
            "NRN_ERROR IN: 0493/000291",
            ink,
            f,
            0,
        );
    }
}

/// The failure screen at the capture's frame `i`, built from its middle.
fn failure(d: &mut Draw, face: &'static str, i: i64, cx: f64, cy: f64) {
    let f = |size: f64| Font::new(size).face(face);
    // frame 28 is bare: it all goes for a frame, and only the tag and the
    // bar come back, dimming under the skull
    if i < 3 || i == 28 {
        return;
    }
    let back = i >= 29;
    let tag = if i >= 30 { 0.4 } else { 1.0 };
    let (x, y) = (cx, cy);
    if !back {
        let size = if i == 3 { 24.0 } else { 46.0 };
        warn(
            d,
            x + 960.0 - size / 2.0,
            y + 401.0 - size * 0.8,
            size,
            RED,
            2.2,
        );
        if i >= 4 {
            let af = f(8.0).bold().tracking(0.6);
            text(d, x + 900.0, y + 404.0, 120.0, "ATTENTION", RED, af, 1);
        }
    }
    if i >= 5 {
        let mut g = Draw::new(f64::from(d.opacity) * tag);
        g.add(scene::rect(
            x + 823.0,
            y + 439.0,
            273.0,
            36.0,
            0.0,
            alpha(RED, 0.25),
            0,
            0.0,
        ));
        g.add(scene::rect(
            x + 826.0,
            y + 442.0,
            267.0,
            30.0,
            0.0,
            RED,
            0,
            0.0,
        ));
        let cf = f(19.0).tracking(0.6);
        g.add(scene::text(
            x + 826.0,
            y + 444.0,
            267.0,
            28.0,
            "CRITICAL SYSTEM FAILURE",
            RED_DARK,
            cf,
            false,
            1,
            1,
        ));
        d.prims.extend(g.prims);
    }
    if !back {
        const LOG: [&str; 4] = [
            "Load address: 0xXXXXXXXXX          Status: CRITICAL",
            "|   0.00000000| CORRUPTED memory from 0xXXXXXXXX to 0xXXXXXXX  x size: 53476fqxxz?/234",
            "|   0.00000000|      mesonfb0(corrupted)        : 0x06100000 - 0x07900000 ( 24 )",
            "|   0.00000000|      mesonfb1(corrupted)        : 0x07900000 - 0x07a00000 ( 1 )",
        ];
        for (j, line) in LOG.iter().enumerate().take((i - 5).clamp(0, 4) as usize) {
            text(
                d,
                x + 732.0,
                y + 505.0 + j as f64 * 8.0,
                470.0,
                line,
                RED,
                f(6.5),
                0,
            );
        }
    }
    if i >= 10 {
        let mut g = Draw::new(f64::from(d.opacity) * tag);
        g.add(scene::rect(
            x + 732.0,
            y + 550.0,
            456.0,
            41.0,
            0.0,
            0,
            RED,
            1.2,
        ));
        g.add(scene::rect(
            x + 732.0,
            y + 557.0,
            456.0,
            1.2,
            0.0,
            RED,
            0,
            0.0,
        ));
        g.add(scene::rect(
            x + 732.0,
            y + 565.0,
            456.0,
            1.2,
            0.0,
            RED,
            0,
            0.0,
        ));
        g.add(scene::rect(
            x + 810.0,
            y + 565.0,
            1.2,
            26.0,
            0.0,
            RED,
            0,
            0.0,
        ));
        g.add(scene::rect(
            x + 1128.0,
            y + 565.0,
            1.2,
            26.0,
            0.0,
            RED,
            0,
            0.0,
        ));
        g.add(scene::rect(
            x + 832.0,
            y + 571.0,
            270.0,
            15.0,
            0.0,
            RED,
            0,
            0.0,
        ));
        g.add(scene::text(
            x + 832.0,
            y + 574.0,
            270.0,
            10.0,
            "WARNING! SYSTEM CORE CORRUPTED!",
            RED_DARK,
            f(5.5).tracking(0.8),
            false,
            1,
            1,
        ));
        d.prims.extend(g.prims);
    }
    if (11..28).contains(&i) {
        panels(d, face, i, x, y);
    }
}

/// The FATAL ERROR and BRAIN DAMAGE panels: drawn in from frame 11, whole
/// with their words from 18, the dots typing on to 25, fading at 26 and 27.
fn panels(out: &mut Draw, face: &'static str, i: i64, x: f64, y: f64) {
    let f = |size: f64| Font::new(size).face(face);
    let fade = match i {
        26 => 0.6,
        27 => 0.3,
        _ => 1.0,
    };
    let mut g = Draw::new(f64::from(out.opacity) * fade);
    let d = &mut g;
    let edge = alpha(RED, 0.9);
    let fh = if i == 11 { 93.0 * 0.25 } else { 93.0 };
    frame_rect(d, x + 735.0, y + 626.0, 70.0, fh, edge, 1.2);
    if i >= 13 {
        let ff = f(15.0).tracking(2.0);
        text(d, x + 735.0, y + 644.0, 70.0, "FATAL", RED, ff, 1);
        text(d, x + 735.0, y + 661.0, 70.0, "ERROR", RED, ff, 1);
        rect(d, x + 737.0, y + 701.0, 66.0, 16.0, alpha(RED, 0.45));
        warn(d, x + 740.0, y + 704.0, 11.0, RED_DARK, 1.0);
    }
    if i >= 14 {
        let grow = ((i - 13) as f64 / 4.0).min(1.0);
        frame_rect(d, x + 815.0, y + 626.0, 370.0 * grow, 93.0, edge, 1.2);
        rect(
            d,
            x + 815.0,
            y + 626.0,
            370.0 * grow,
            93.0,
            alpha(RED, 0.06),
        );
    }
    if i >= 18 {
        rect(d, x + 816.0, y + 627.0, 79.0, 91.0, alpha(RED, 0.1));
        warn(d, x + 838.0, y + 642.0, 34.0, RED, 1.6);
        text(
            d,
            x + 815.0,
            y + 677.0,
            80.0,
            "BRAIN DAMAGE",
            RED,
            f(6.5).bold(),
            1,
        );
        for (j, len) in [60.0, 66.0, 48.0].iter().enumerate() {
            rect(
                d,
                x + 820.0,
                y + 699.0 + j as f64 * 5.0,
                *len,
                1.5,
                alpha(RED, 0.4),
            );
        }
        let lf = f(8.5);
        text(
            d,
            x + 910.0,
            y + 634.0,
            270.0,
            "Load Address: 0xXXXXXXXXXXX  Status: CRITICAL",
            RED,
            lf,
            0,
        );
        text(d, x + 910.0, y + 649.0, 100.0, "Loading...", RED, lf, 0);
        // the dots, typed on a row and a half a frame
        let shown = ((i - 17) as f64 * 1.5 * 38.0) as usize;
        let mut n = 0;
        for row in 0..5 {
            for col in 0..38 {
                if n >= shown {
                    break;
                }
                rect(
                    d,
                    x + 910.0 + col as f64 * 7.0,
                    y + 667.0 + row as f64 * 10.0,
                    2.0,
                    2.0,
                    alpha(RED, 0.7),
                );
                n += 1;
            }
        }
        rect(d, x + 735.0, y + 738.0, 135.0, 1.0, RED);
        text(
            d,
            x + 735.0,
            y + 742.0,
            140.0,
            "WARNING: CRITICAL ERROR",
            RED,
            f(5.5).bold(),
            0,
        );
        text(
            d,
            x + 735.0,
            y + 749.0,
            140.0,
            &"#".repeat(40),
            alpha(RED, 0.8),
            f(5.0),
            0,
        );
    }
    // their opacity set already: taken as they are
    out.prims.extend(g.prims);
}

/// Where the skull's drawing and FLATLINED stand at the capture's frame
/// `i`, the box FLATLINED types into (its left and right; None once
/// gone), FLATLINED's strength and whether it is typed.
fn slide(i: i64) -> (f64, f64, Option<(f64, f64)>, f64, bool) {
    match i {
        30..=32 => (455.0, 705.0, None, 1.0, false),
        33 => (455.0, 705.0, Some((679.0, 998.0)), 1.0, false),
        34 => (455.0, 705.0, Some((684.0, 1317.0)), 1.0, false),
        36 => (455.0, 705.0, Some((684.0, 1380.0)), 1.0, false),
        35..=39 => (455.0, 705.0, Some((684.0, 1380.0)), 1.0, true),
        40 => (410.0, 590.0, Some((570.0, 1085.0)), 1.0, true),
        41 => (330.0, 493.0, None, 1.0, true),
        42 => (255.0, 383.0, None, 1.0, true),
        43 => (205.0, 307.0, None, 1.0, true),
        44 => (160.0, 255.0, None, 1.0, true),
        45 => (120.0, 215.0, None, 1.0, true),
        47 | 48 => (SKULL_X, TEXT_X, None, 0.35, true),
        _ => (SKULL_X, TEXT_X, None, 1.0, true),
    }
}

/// The skull and FLATLINED, in their box at the middle then sliding left,
/// the menu coming up under them.
#[allow(clippy::too_many_arguments)]
fn flatlined(
    d: &mut Draw,
    m: &dyn Measure,
    face: &'static str,
    s: &Screen,
    i: i64,
    cx: f64,
    cy: f64,
) {
    let f = |size: f64| Font::new(size).face(face);
    let (sx, tx, boxed, strength, typed) = slide(i);
    // the box and the slide are the capture's middle; at rest the left
    // edge's
    let mid = |x: f64| if x > 300.0 { cx + x } else { x };
    let y = cy;
    let sk = bars::skull(
        mid(sx) - SKULL * 4.0 / 24.0,
        y + SKULL_Y - SKULL * 2.0 / 24.0,
        SKULL,
    );
    d.add_opt(scene::path(
        &sk,
        alpha(FLAT_RED, 0.1),
        FLAT_RED,
        1.7,
        false,
        true,
    ));
    if i >= 41 {
        text(
            d,
            mid(sx) - 12.0,
            y + 466.0,
            120.0,
            "CODEC 0.00052",
            alpha(RED, 0.8),
            f(11.0),
            0,
        );
    }
    if i == 32 {
        rect(d, cx + 679.0, y + 362.0, 14.0, 10.0, RED);
    }
    if let Some((l, r)) = boxed {
        let (l, r) = (cx + l, cx + r);
        rect(d, l, y + 337.0, (r - l) * 0.72, 27.0, RED);
        text(
            d,
            l + 6.0,
            y + 341.0,
            300.0,
            "FATAL BRAIN DAMAGE",
            RED_DARK,
            f(17.0).bold(),
            0,
        );
        for (k, line) in ["TNC MEDICAL", "CENTER SYSTEM"].iter().enumerate() {
            text(
                d,
                l + (r - l) * 0.75,
                y + 337.0 + k as f64 * 13.0,
                200.0,
                line,
                alpha(RED, 0.8),
                f(11.0),
                0,
            );
        }
        let b = chamfer(l, y + 368.0, r - l, 96.0, 0.0, 0.0, 0.0, 0.0);
        d.add_opt(scene::path(
            &b,
            alpha(RED, 0.08),
            alpha(RED, 0.85),
            1.4,
            false,
            false,
        ));
    }
    let ff = f(FLAT_FONT).bold().tracking(1.0);
    let (_, th) = m.size(FLATLINED, ff, None, 0);
    if typed {
        let p = scene::text(
            mid(tx),
            y + 418.0 - th / 2.0,
            900.0,
            th,
            FLATLINED,
            alpha(FLAT_RED, strength),
            ff,
            false,
            1,
            0,
        );
        for c in hud::bloom_copies(&p, alpha(FLAT_RED, 0.45 * strength)) {
            d.add(c);
        }
        d.add(p);
    }
    if i >= 41 && !s.info.is_empty() {
        let inf = f(14.0).bold().tracking(1.0);
        text(
            d,
            mid(tx) + 4.0,
            y + 470.0,
            700.0,
            s.info,
            alpha(RED_TEXT, 0.75),
            inf,
            0,
        );
    }
    if i >= 43 {
        menu(d, face, s, i, y);
    }
}

const FLATLINED: &str = "FLATLINED";

/// The menu under FLATLINED: faint at frame 43, the bracket on the lit
/// item from 50, half drawn there; a place for each item and one for
/// off the menu once it takes the pointer.
fn menu(d: &mut Draw, face: &'static str, s: &Screen, i: i64, y: f64) {
    let mf = Font::new(MENU_FONT).bold().tracking(0.4).face(face);
    let faint = if i == 43 { 0.35 } else { 1.0 };
    if i >= MENU_FRAME {
        d.add(scene::hit(
            OFF_MENU,
            0.0,
            0.0,
            1e5,
            1e5,
            0.0,
            scene::ARROW,
            0,
        ));
    }
    let (ix, iw, ih) = ITEM;
    for (n, (id, words)) in MENU.iter().enumerate() {
        let mid = y + MENU_Y + n as f64 * MENU_PITCH;
        let top = mid - ih / 2.0;
        let lit = i >= 50 && n == s.lit;
        if lit {
            rect(
                d,
                ix + 2.0,
                top + 8.0,
                iw - 9.0,
                ih - 15.0,
                alpha(0xFF1A_0E16, 0.9),
            );
            frame_rect(
                d,
                ix + 2.0,
                top + 8.0,
                iw - 9.0,
                ih - 15.0,
                alpha(CYAN, 0.45),
                1.0,
            );
            bracket(d, ix, top, iw, ih, i >= 51);
        }
        let ink = if lit { PICKED } else { RED_TEXT };
        text(
            d,
            MENU_X,
            mid - MENU_FONT * 0.72,
            iw,
            words,
            alpha(ink, faint),
            mf,
            0,
        );
        if i >= MENU_FRAME {
            d.add(scene::hit(id, ix, top, iw, ih, 0.0, scene::HAND, 0));
        }
    }
}

/// The game's cyan corners round the lit item: its top left and bottom
/// right only while it comes in.
fn bracket(d: &mut Draw, x: f64, y: f64, w: f64, h: f64, whole: bool) {
    let (l, sw) = (11.0, 3.0);
    let corners = [
        (x, y, 1.0, 1.0),
        (x + w, y + h, -1.0, -1.0),
        (x + w, y, -1.0, 1.0),
        (x, y + h, 1.0, -1.0),
    ];
    let mut figs = Vec::new();
    for (cx, cy, sx, sy) in corners.iter().take(if whole { 4 } else { 2 }) {
        figs.push((
            vec![(cx + sx * l, *cy), (*cx, *cy), (*cx, cy + sy * l)],
            false,
        ));
    }
    let shape = Shape::from_figures(&figs);
    d.add_opt(scene::path(
        &shape,
        0,
        alpha(CYAN, 0.3),
        sw + 3.0,
        false,
        false,
    ));
    d.add_opt(scene::path(&shape, 0, CYAN, sw, false, false));
}

/// The bottom right, where the game names its button: the seconds left
/// before the setting is kept, in a cyan ring.
fn countdown(d: &mut Draw, m: &dyn Measure, face: &'static str, t: i64, w: f64, h: f64) {
    let left = (END - t.max(SETTLE) + 999) / 1000;
    // the words end where the game's "Select" does, the ring before them
    let lf = Font::new(22.0).face(face);
    let lw = m.size(KEEP, lf, None, 0).0;
    let (rx, ry) = (w - 54.0 - lw - 20.0, h - 38.0);
    let ring = Shape::circle(rx, ry, 11.0);
    d.add_opt(scene::path(
        &ring,
        alpha(CYAN, 0.15),
        CYAN,
        1.6,
        false,
        false,
    ));
    let nf = Font::new(10.0).bold().face(face);
    d.add(scene::text(
        rx - 11.0,
        ry - 7.5,
        22.0,
        15.0,
        &left.to_string(),
        PALE,
        nf,
        false,
        1,
        1,
    ));
    text(d, rx + 20.0, ry - 15.0, lw + 4.0, KEEP, PALE, lf, 0);
}

const KEEP: &str = "Keep setting";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::Fixed;

    fn screen(t: i64, still: bool) -> Screen<'static> {
        Screen {
            t,
            still,
            info: "CLAUDE \u{b7} 5H LIMIT \u{b7} RESETS AT 10:53",
            lit: 1,
        }
    }

    fn ids(t: i64) -> Vec<String> {
        prims(&Fixed, "", &screen(t, false), 1920.0, 1080.0, 1.0)
            .iter()
            .filter(|p| p.kind == 3)
            .map(|p| p.id.to_string())
            .collect()
    }

    #[test]
    fn the_menu_takes_the_pointer_only_once_it_is_up() {
        assert!(ids(MENU_AT - 1).is_empty());
        assert_eq!(
            ids(MENU_AT),
            [OFF_MENU, "flat:continue", "flat:ask", "flat:out"],
            "off the menu under the items"
        );
    }

    #[test]
    fn it_steps_in_thirtieths_then_counts_down_the_seconds() {
        assert_eq!(wake(0, false), Some(hud::step_at(1)));
        assert_eq!(wake(SETTLE - 1, false), Some(SETTLE));
        assert_eq!(wake(SETTLE, false), Some(SETTLE + 1000));
        assert_eq!(wake(END - 1, false), Some(END));
        assert_eq!(wake(END, false), None);
        assert!(!over(END - 1) && over(END));
        // animations off: at rest from the start
        assert_eq!(wake(0, true), Some(SETTLE + 1000));
    }

    #[test]
    fn only_a_5h_window_running_out_brings_it() {
        let bar = |left| bars::Bar { left, at: 0 };
        let prev: std::collections::BTreeMap<_, _> = [
            ("claude:5h".to_string(), bar(0.2)),
            ("codex:5h".to_string(), bar(0.0)),
            ("claude:week".to_string(), bar(0.1)),
        ]
        .into();
        let mut next = prev.clone();
        next.insert("claude:5h".into(), bar(0.0));
        next.insert("claude:week".into(), bar(0.0));
        next.insert("gemini:5h".into(), bar(0.0));
        assert_eq!(ran_out(&prev, &next), ["claude:5h"]);
        assert!(ran_out(&next, &next).is_empty(), "once, not every frame");
    }

    #[test]
    fn the_bracket_stands_on_the_setting_in_force() {
        assert_eq!(lit_of("on"), 0);
        assert_eq!(lit_of("ask"), 1);
        assert_eq!(lit_of("off"), 2);
    }

    #[test]
    fn the_tears_leave_the_screen_seen_until_the_blackout() {
        let p = prims(&Fixed, "", &screen(100, false), 1920.0, 1080.0, 1.0);
        let full = |p: &&Prim| p.w >= 1920.0 && p.h >= 1080.0;
        assert!(p.iter().filter(full).all(|p| p.fill.alpha() < 128));
        let p = prims(
            &Fixed,
            "",
            &screen(BLACK_END - 1, false),
            1920.0,
            1080.0,
            1.0,
        );
        assert!(p.iter().filter(full).any(|p| p.fill.alpha() > 240));
    }

    /// The screen at `t` ms (`still`: animations off), 1920 x 1080 over a
    /// mid grey (the user's screen, for the tears), as `name`.
    fn golden(name: &str, t: i64, still: bool) {
        let (sc, win) = scene::golden::scene();
        let m = scene::Measurer::new(&sc);
        let face = hud::face(&m);
        let mut ps = vec![scene::rect(
            0.0,
            0.0,
            1920.0,
            1080.0,
            0.0,
            0xFF3A_4250,
            0,
            0.0,
        )];
        ps.extend(prims(&m, face, &screen(t, still), 1920.0, 1080.0, 1.0));
        scene::show(&sc, ps);
        let rgb = scene::golden::render(&sc, &win, 1920, 1080);
        scene::golden::check(name, 1920, 1080, &rgb);
    }

    #[test]
    fn golden_flat_tears() {
        golden("hud-flat-tears", 900, false);
    }

    #[test]
    fn golden_flat_failure() {
        golden("hud-flat-failure", at(22), false);
    }

    #[test]
    fn golden_flat_box() {
        golden("hud-flat-box", at(37), false);
    }

    #[test]
    fn golden_flat_menu() {
        golden("hud-flat-menu", SETTLE + 12_400, false);
    }

    #[test]
    fn golden_flat_still() {
        golden("hud-flat-still", 0, true);
    }
}
