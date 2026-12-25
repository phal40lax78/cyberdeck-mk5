// The gauge's bars in motion, Character view's (card::ram): what each bar
// stood at and since when, so a fall plays the drop: the bar snaps to where
// it lands, and a cyan fill rises from that edge to the top, holds, and
// sinks back onto it (the RAM's pips lit cyan as it passes) - and an empty
// health bar plays the game's flatline
// ("Flatlined.mp4": the glitch, CRITICAL SYSTEM FAILURE, then FLATLINED
// typed beside a skull, here in the bar's place). Also the red drawings
// round the bars: the HEALTH INDICATOR caption, the micro text, the
// diamond mark and the stamina's bolt.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::art::{Shape, Xf, chamfer};
use crate::hud::{self, alpha};
use crate::look::Look;
use crate::model::{self, s};
use crate::scene::{self, Draw, Font};

/// A stamp long ago: a bar that has stood so since before the first frame.
pub const LONG_AGO: i64 = i64::MIN / 4;
/// A bar's drop, ms from the change: the bar snaps to where it lands, and a
/// cyan fill stands from that edge to the top at once, holds there until
/// DROP_FALL, then sinks back onto the edge by DROP_END. Only a fall plays
/// it; a rise snaps.
pub const DROP_FALL: i64 = 300;
pub const DROP_END: i64 = 1100;
/// The RAM's drop plays this many times slower, so each pip's going out,
/// top down, can be seen.
pub const RAM_SLOW: i64 = 4;

/// Whether a bar's key is a RAM's (the week window).
pub fn is_ram(key: &str) -> bool {
    key.ends_with(":week")
}
/// A usage ask: the bars gone this long, then back as the dialog's picker
/// enters (card::Appear's body).
pub const VANISH_MS: i64 = 200;
/// The flatline, ms from the health bar's emptying: the empty bar glitching
/// until FLAT_GLITCH, the failure tag until FLAT_TAG, then FLATLINED typed a
/// letter each FLAT_TYPE.
pub const FLAT_GLITCH: i64 = 300;
pub const FLAT_TAG: i64 = 700;
pub const FLAT_TYPE: i64 = 40;
pub const FLATLINED: &str = "FLATLINED";
const FAILURE: &str = "CRITICAL SYSTEM FAILURE";
/// When the flatline rests: its last letter typed.
pub const FLAT_END: i64 = FLAT_TAG + FLATLINED.len() as i64 * FLAT_TYPE;
/// The flatline's block, game px: its height (the bar's place grows to it),
/// FLATLINED's size and the skull's.
pub const FLAT_H: f64 = 30.0;
const FLAT_FONT: f64 = 21.0;
const TAG_FONT: f64 = 9.0;
const SKULL: f64 = 26.0;
/// The peripheral drawings, game px: the column they stand in left of the
/// badge, the caption's and the micro text's size.
pub const DECOR_W: f64 = 30.0;
const CAPTION_FONT: f64 = 6.5;
const MICRO_FONT: f64 = 4.6;
const MICRO: [&str; 4] = ["NRL.MON 7F", "BIO-SIG 0x3A", "LNK 99.2", "ICE STBL"];

/// A bar's share left and when it last changed, epoch ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub left: f64,
    pub at: i64,
}

/// The bars' motion, App's: each window's bar by `key`, when the last
/// usage ask went out (the bars vanish and come back), and each provider's
/// level and health bar's yellow by its name, lower case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fx {
    pub bars: BTreeMap<String, Bar>,
    pub asked: Option<i64>,
    pub levels: BTreeMap<String, Level>,
    pub rush: BTreeMap<String, Rush>,
}

/// A provider's level: the reset its EXP line counts to (card::exp_reset),
/// epoch ms, and when it last levelled up - that reset reached.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub to: Option<i64>,
    pub at: i64,
}

/// How much of a provider's health bar is yellow (card::rush), 0 to 1 of
/// the whole bar and 0 for none, where it changed from, and since when,
/// epoch ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rush {
    pub share: f64,
    pub from: f64,
    pub at: i64,
}

/// The health bar's yellow, the game's adrenaline over the health, ms from
/// the change, as a clip of the perk moves (youtu.be/qQo76Fheexo, 0:31 to
/// 0:43): a gain stands half lit at once and fills from the left by
/// RUSH_IN; a loss leaves an orange block, held until LOST_HOLD, then
/// closing by LOST_END. One that ends is gone at once.
pub const RUSH_IN: i64 = 500;
pub const LOST_HOLD: i64 = 200;
pub const LOST_END: i64 = 1500;

/// The rushes after the snapshot `snap`, at `now`: one that changed
/// stamped `now`, one new stamped long ago (a gauge coming in plays none).
/// Kept for a provider the snapshot does not have, as `after` keeps a bar.
pub fn rushes(prev: &BTreeMap<String, Rush>, snap: &Value, now: i64) -> BTreeMap<String, Rush> {
    let mut out = prev.clone();
    for u in model::active_usage(snap) {
        let p = s(u, "provider").trim().to_lowercase();
        let share = crate::card::rush(u, now);
        let r = match prev.get(&p) {
            Some(r) if r.share == share => *r,
            Some(r) => {
                // from what is on the screen, a change still playing too
                let (solid, past) = r.ends(now);
                let from = if share > solid { solid } else { past };
                Rush {
                    share,
                    from,
                    at: now,
                }
            }
            None => Rush::still(share),
        };
        out.insert(p, r);
    }
    out
}

impl Rush {
    /// One that has stood at `share` since before the first frame.
    pub fn still(share: f64) -> Rush {
        Rush {
            share,
            from: share,
            at: LONG_AGO,
        }
    }

    /// How long its change plays, ms.
    fn span(&self) -> i64 {
        match self.share {
            0.0 => 0,
            to if to > self.from => RUSH_IN,
            _ => LOST_END,
        }
    }

    /// Where the solid yellow, and what stands past it (the half-lit gain
    /// or the orange loss), end at `now`: shares of the bar.
    pub fn ends(&self, now: i64) -> (f64, f64) {
        let t = now.saturating_sub(self.at);
        let (to, from) = (self.share, self.from);
        if t >= self.span() {
            (to, to)
        } else if to > from {
            (from + (to - from) * t.max(0) as f64 / RUSH_IN as f64, to)
        } else {
            let p = (t - LOST_HOLD) as f64 / (LOST_END - LOST_HOLD) as f64;
            (to, to + (from - to) * (1.0 - p.clamp(0.0, 1.0)))
        }
    }
}

/// How far off its reset a level-up is still played, ms: one seen later
/// (the gauge gone meanwhile, the PC asleep) was not watched, and one
/// whose window the data rolls on a little early (the clocks apart) is.
pub const LEVEL_NEAR: i64 = 120_000;

/// The levels after the snapshot `snap`, at `now`: a provider whose EXP
/// line's reset has come, or whose window has moved on to a later one
/// with it near, stamped `now`, then counting to its next; one new
/// stamped long ago (a gauge coming in is no level-up), as is one whose
/// reset passed more than LEVEL_NEAR before it was seen. Kept for a
/// provider the snapshot does not have, as `after` keeps a bar.
pub fn levels(prev: &BTreeMap<String, Level>, snap: &Value, now: i64) -> BTreeMap<String, Level> {
    let mut out = prev.clone();
    for u in model::active_usage(snap) {
        let p = s(u, "provider").trim().to_lowercase();
        let to = crate::card::exp_reset(u, now);
        let at = match prev.get(&p) {
            Some(Level { to: Some(o), at }) if (*o <= now || to.is_none_or(|n| n > *o)) => {
                if (now - o).abs() <= LEVEL_NEAR {
                    now
                } else {
                    *at
                }
            }
            Some(l) => l.at,
            None => LONG_AGO,
        };
        out.insert(p, Level { to, at });
    }
    out
}

/// The level-up, ms from the reset, off the game's ("Lv up-lv19.mp4", its
/// 0.9 s the start): the badge punches; its letters give way to a white
/// chevron rising in three times; the letters back, the box floods cyan
/// with them dark on it; a second punch; a dark chevron once on the
/// cyan; the letters back. The clip ends on the flood: here it holds to
/// LEVEL_HOLD, then fades by LEVEL_END.
pub const LEVEL_HOLD: i64 = 7000;
pub const LEVEL_END: i64 = 7600;

/// The badge `t` ms into its level-up: its scale about its middle, its
/// letters' strength, the chevron's strength and rise (0 below, 1 in
/// place), and the cyan flood's, each 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lv {
    pub scale: f64,
    pub letters: f64,
    pub up: f64,
    pub rise: f64,
    pub flood: f64,
}

/// The level-up `t` ms after the reset; None before and after.
pub fn level_at(t: i64) -> Option<Lv> {
    if !(0..LEVEL_END).contains(&t) {
        return None;
    }
    // 0 to 1 over a..b
    let p = |a: i64, b: i64| ((t - a) as f64 / (b - a) as f64).clamp(0.0, 1.0);
    let ease = |x: f64| x * x * (3.0 - 2.0 * x);
    // each punch: up to 1.3 at once, held, eased back
    let punch = |at: i64| match t - at {
        d if !(0..300).contains(&d) => 1.0,
        d if d < 50 => 1.0 + 0.3 * p(at, at + 50),
        d if d < 200 => 1.3,
        _ => 1.3 - 0.3 * ease(p(at + 200, at + 300)),
    };
    // (letters, chevron, rise) by the clip's frames
    let (letters, up, rise) = match t {
        t if t < 300 => (1.0, 0.0, 0.0),
        t if t < 450 => (1.0 - p(300, 450), p(300, 450), ease(p(300, 450))),
        t if t < 600 => (0.0, 1.0, 1.0),
        t if t < 650 => (0.0, 1.0 - p(600, 650), 1.0),
        t if t < 750 => (0.0, 0.0, 0.0),
        t if t < 950 => (0.0, p(750, 950), ease(p(750, 950))),
        t if t < 1000 => (0.0, 1.0 - p(950, 1000), 1.0),
        t if t < 1300 => (0.0, 0.0, 0.0),
        t if t < 1450 => (0.0, p(1300, 1450), ease(p(1300, 1450))),
        t if t < 1550 => (p(1450, 1550), 1.0 - p(1450, 1550), 1.0),
        // the flood comes up with the letters gone
        t if t < 2250 => (1.0, 0.0, 0.0),
        t if t < 2300 => (1.0 - p(2250, 2300), 0.0, 0.0),
        t if t < 2550 => (0.0, 0.0, 0.0),
        t if t < 2600 => (p(2550, 2600), 0.0, 0.0),
        t if t < 4000 => (1.0, 0.0, 0.0),
        // the dark chevron on the cyan
        t if t < 4150 => (1.0 - p(4000, 4150), 0.0, 0.0),
        t if t < 4350 => (0.0, 1.0, ease(p(4150, 4250))),
        t if t < 4450 => (0.0, 1.0 - p(4350, 4450), 1.0),
        t if t < 4550 => (0.0, 0.0, 0.0),
        _ => (p(4550, 4650), 0.0, 0.0),
    };
    let flood = if t < 2250 {
        0.0
    } else if t < LEVEL_HOLD {
        // dim at first, then solid (the clip's 66-70th frames)
        p(2250, 2400)
    } else {
        1.0 - ease(p(LEVEL_HOLD, LEVEL_END))
    };
    Some(Lv {
        scale: punch(0) * punch(3600),
        letters,
        up,
        rise,
        flood,
    })
}

/// A window's bar's key: its provider's and its label, lower case.
pub fn key(provider: &str, label: &str) -> String {
    format!(
        "{}:{}",
        provider.trim().to_lowercase(),
        label.trim().to_lowercase()
    )
}

/// The share of a window left, 0 to 1.
pub fn left(w: &Value) -> f64 {
    (100.0 - model::f(w, "percent")).clamp(0.0, 100.0) / 100.0
}

/// The bars after the snapshot `snap`, at `now`: a window whose share fell
/// stamped `now`, one that rose stamped long ago (a rise snaps), one that
/// held its stamp kept, one new stamped long ago (a bar coming in is no
/// change). A bar the snapshot does not have is kept, so one that comes
/// back after a gap still plays its change.
pub fn after(prev: &BTreeMap<String, Bar>, snap: &Value, now: i64) -> BTreeMap<String, Bar> {
    let mut out = prev.clone();
    for u in model::active_usage(snap) {
        for w in model::list(u, "windows") {
            let k = key(&s(u, "provider"), &s(w, "label"));
            let l = left(w);
            let at = match prev.get(&k) {
                Some(b) if b.left == l => b.at,
                Some(b) if l < b.left => now,
                Some(_) => LONG_AGO,
                None => LONG_AGO,
            };
            out.insert(k, Bar { left: l, at });
        }
    }
    out
}

/// When the bars next move after `now`: a 30th of a second on while a
/// drop, a flatline or a health bar's yellow plays or the bars come back
/// from an ask; None at rest.
pub fn wake(fx: &Fx, now: i64) -> Option<i64> {
    let back = VANISH_MS + hud::step_at(hud::HUB_REST);
    let asking = fx.asked.is_some_and(|at| now - at < back);
    let playing = fx.bars.iter().any(|(k, b)| {
        let span = if is_ram(k) {
            DROP_END * RAM_SLOW
        } else if b.left <= 0.0 {
            FLAT_END
        } else {
            DROP_END
        };
        (0..span).contains(&(now - b.at))
    });
    let levelling = fx
        .levels
        .values()
        .any(|l| (0..LEVEL_END).contains(&(now - l.at)));
    let rushing = fx
        .rush
        .values()
        .any(|r| (0..r.span()).contains(&(now - r.at)));
    (asking || playing || levelling || rushing).then(|| now + hud::step_at(1))
}

/// A bar's drop `t` ms after its change: how far its fill stands from the
/// new edge to the top, 0 to 1 - whole at once, held, eased back down;
/// None before and after.
pub fn drop_at(t: i64) -> Option<f64> {
    let ease = |p: f64| p * p * (3.0 - 2.0 * p);
    match t {
        t if !(0..DROP_END).contains(&t) => None,
        t if t < DROP_FALL => Some(1.0),
        t => Some(1.0 - ease((t - DROP_FALL) as f64 / (DROP_END - DROP_FALL) as f64)),
    }
}

/// The share a drop's fill reaches `t` ms after the bar landed at `left`;
/// None while none plays.
pub fn top(left: f64, t: i64) -> Option<f64> {
    drop_at(t).map(|f| left + (1.0 - left) * f)
}

/// A drop drawn on a bar `w` wide from `x`, its top `y` and `h` tall,
/// `t` ms after it landed at `left`: the cyan fill from the new edge up to
/// where it stands.
#[allow(clippy::too_many_arguments)]
pub fn drop(d: &mut Draw, look: &Look, x: f64, y: f64, w: f64, h: f64, left: f64, t: i64) {
    let Some(top) = top(left, t) else {
        return;
    };
    let fw = w * (top - left);
    if fw > 0.0 {
        d.add(scene::rect(
            x + w * left,
            y,
            fw,
            h,
            0.0,
            look.argb("drop"),
            0,
            0.0,
        ));
    }
}

/// The flatline's phase `t` ms after the health bar emptied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flat {
    /// the empty bar torn sideways, at this 30th-of-a-second step
    Glitch(i64),
    /// CRITICAL SYSTEM FAILURE
    Tag,
    /// FLATLINED this many letters typed (all of them at rest)
    Typed(usize),
}

pub fn flat_at(t: i64) -> Flat {
    let t = t.max(0);
    if t < FLAT_GLITCH {
        Flat::Glitch(hud::step(t))
    } else if t < FLAT_TAG {
        Flat::Tag
    } else {
        let n = 1 + ((t - FLAT_TAG) / FLAT_TYPE) as usize;
        Flat::Typed(n.min(FLATLINED.len()))
    }
}

/// The flatline in the health bar's place, `w` wide from `x`, its top `y`,
/// FLAT_H tall at `k`, `t` ms after the bar emptied, in the face `face`.
#[allow(clippy::too_many_arguments)]
pub fn flatline(
    d: &mut Draw,
    look: &Look,
    x: f64,
    y: f64,
    w: f64,
    k: f64,
    t: i64,
    face: &'static str,
) {
    let h = FLAT_H * k;
    let red = look.argb("health");
    match flat_at(t) {
        Flat::Glitch(step) => {
            // the track in three bands, each thrown aside by the step
            const THROW: [[f64; 3]; 4] = [
                [-6.0, 4.0, -2.0],
                [5.0, -3.0, 7.0],
                [-3.0, 8.0, -5.0],
                [2.0, -6.0, 3.0],
            ];
            let band = h / 6.0;
            for (i, dx) in THROW[(step % 4) as usize].iter().enumerate() {
                let by = y + h / 2.0 - 1.5 * band + i as f64 * band;
                d.add(scene::rect(
                    x + dx * k,
                    by,
                    w,
                    band,
                    0.0,
                    look.argb("track"),
                    0,
                    0.0,
                ));
                d.add(scene::rect(
                    x + dx * k,
                    by,
                    w * 0.3,
                    band,
                    0.0,
                    alpha(red, 0.6),
                    0,
                    0.0,
                ));
            }
        }
        Flat::Tag => {
            // the warning triangle, then the red tag with its words dark
            let tri = h * 0.6;
            let (tx, ty) = (x, y + (h - tri) / 2.0);
            let warn = Shape::poly(&[(tx + tri / 2.0, ty), (tx + tri, ty + tri), (tx, ty + tri)]);
            d.add_opt(scene::path(&warn, 0, red, 1.4 * k, false, false));
            d.add(scene::rect(
                tx + tri / 2.0 - 0.6 * k,
                ty + tri * 0.35,
                1.2 * k,
                tri * 0.35,
                0.0,
                red,
                0,
                0.0,
            ));
            let gx = tx + tri + 5.0 * k;
            let th = h * 0.55;
            d.add(scene::rect(
                gx,
                y + (h - th) / 2.0,
                x + w - gx,
                th,
                0.0,
                red,
                0,
                0.0,
            ));
            let f = Font::new(TAG_FONT * k).bold().tracking(1.0 * k).face(face);
            d.add(scene::text(
                gx + 4.0 * k,
                y,
                x + w - gx - 4.0 * k,
                h,
                FAILURE,
                look.argb("frame") | 0xFF00_0000,
                f,
                false,
                1,
                0,
            ));
        }
        Flat::Typed(n) => {
            let sk = SKULL * k;
            d.add_opt(scene::path(
                &skull(x, y + (h - sk) / 2.0, sk),
                alpha(red, 0.12),
                red,
                1.0 * k,
                false,
                true,
            ));
            // the box FLATLINED stands in, cut at its top left
            let bx = x + sk + 6.0 * k;
            let boxed = chamfer(
                bx,
                y + 0.5,
                x + w - bx - 0.5,
                h - 1.0,
                5.0 * k,
                0.0,
                0.0,
                0.0,
            );
            d.add_opt(scene::path(
                &boxed,
                alpha(red, 0.08),
                alpha(red, 0.8),
                1.0,
                false,
                false,
            ));
            let f = Font::new(FLAT_FONT * k).bold().tracking(1.5 * k).face(face);
            let text = scene::text(
                bx + 7.0 * k,
                y,
                x + w - bx - 9.0 * k,
                h,
                &FLATLINED[..n],
                red,
                f,
                false,
                1,
                0,
            );
            for c in hud::bloom_copies(&text, alpha(red, 0.5)) {
                d.add(c);
            }
            d.add(text);
        }
    }
}

/// The least `size` the skull's fine lines are drawn at: under it they run
/// into one another.
const SKULL_FINE: f64 = 60.0;

/// The game's skull in strokes, in a `size` square at `x`, `y` (its left at
/// 4 of 24, its top at 2): the dome narrowing to the temples, the cheekbones
/// out past them, the upper jaw and no lower one, two slanted sockets, a
/// nose of two halves and the teeth. A small one has fewer teeth and none of
/// the brows, the temples, the crack and the cheeks' lines.
pub(crate) fn skull(x: f64, y: f64, size: f64) -> Shape {
    let u = size / 24.0;
    // drawn 58 wide and 75 tall
    let at = Xf::scale(u * 18.8 / 75.0, x + 4.0 * u, y + 2.0 * u);
    let mut s = Shape::parse(
        "M0.5 25 Q0.5 0.5 29 0.5 Q57.5 0.5 57.5 25 Q57.5 33 53.5 41 L54.5 47 L57 50.5 \
         L56 57.5 L50 60.5 Q43 62 42.5 68 L42 72 Q29 77 16 72 L15.5 68 Q15 62 8 60.5 \
         L2 57.5 L1 50.5 L3.5 47 L4.5 41 Q0.5 33 0.5 25 Z \
         M9 40.5 Q14 37.5 21 39 Q25 41 24.5 44 Q21 51 16 53.5 Q9 54.5 7 48 Q6.5 43 9 40.5 Z \
         M49 40.5 Q44 37.5 37 39 Q33 41 33.5 44 Q37 51 42 53.5 Q49 54.5 51 48 \
         Q51.5 43 49 40.5 Z",
    );
    if size < SKULL_FINE {
        s = s.and(Shape::parse(
            "M29 51 L33.5 62.5 H24.5 Z M22.5 68 V74 M29 68 V75 M35.5 68 V74",
        ));
        return s.xf(at);
    }
    // the nose, its bridge and the teeth
    s = s.and(Shape::parse(
        "M28 51.5 Q23.5 57 24 62 Q25.5 65.5 28 63.5 Z M30 51.5 Q34.5 57 34 62 Q32.5 65.5 30 63.5 Z \
         M29 42 V51 M24.5 44 L27 42 H31 L33.5 44 \
         M19.2 67.5 V73.4 M22.5 67 V74.2 M25.8 67.5 V74.7 M29 66.5 V75 M32.2 67.5 V74.7 \
         M35.5 67 V74.2 M38.8 67.5 V73.4",
    ));
    // the brows, the temples, the crack and the cheeks
    s.and(Shape::parse(
        "M9.5 34.8 L16 33.8 L23.5 35.2 M32 35.5 L35.5 33.2 M40.5 30.5 L43 33 L48 34.8 \
         M2.6 26.5 L4.6 38 M6.8 26.5 L8.8 34 M54 25 L51.2 29.5 L51.6 37.5 \
         M41 3.6 L46.5 9 L53.6 15 M44 4.6 L49.5 7.8 L53 12.2 \
         M12.5 54.8 L9 60.2 M45.5 54.8 L49 60.2 M17 57.6 L18.4 56.8 M41 57.6 L39.6 56.8",
    ))
    .xf(at)
}

/// The red drawings round a gauge's bars, in its body's units (the badge
/// stands `badge` left of the body, the column DECOR_W left of that): the
/// HEALTH INDICATOR caption over the bars, the micro text and the
/// diamond mark in the column, the bolt at the first stamina line's left,
/// its middle at `bolt`.
#[allow(clippy::too_many_arguments)]
pub fn decor(
    d: &mut Draw,
    look: &Look,
    k: f64,
    badge: f64,
    top: f64,
    bolt: Option<(f64, f64)>,
    face: &'static str,
) {
    let red = alpha(look.argb("health"), 0.7);
    let cf = Font::new(CAPTION_FONT * k)
        .bold()
        .tracking(1.2 * k)
        .face(face);
    d.add(scene::text(
        0.0,
        -top,
        120.0 * k,
        top,
        "HEALTH INDICATOR",
        red,
        cf,
        false,
        1,
        0,
    ));
    let col = -badge - DECOR_W * k;
    let mf = Font::new(MICRO_FONT * k).face(face);
    for (i, line) in MICRO.iter().enumerate() {
        d.add(scene::text(
            col + 2.0 * k,
            -top + 1.0 * k + i as f64 * 5.2 * k,
            DECOR_W * k - 2.0 * k,
            5.2 * k,
            line,
            alpha(red, 0.75),
            mf,
            false,
            1,
            0,
        ));
    }
    // the mark under it, as the game's: a diamond's thin line round four dots,
    // a dot off the middle of each of its sides, a small L at each corner
    let (cx, cy) = (col + 12.0 * k, 26.0 * k);
    let at = |x: f64, y: f64| (cx + x * k, cy + y * k);
    let mut figs = vec![(
        vec![at(0.0, -8.5), at(8.0, 0.0), at(0.0, 8.5), at(-8.0, 0.0)],
        true,
    )];
    let mut dots = Shape::default();
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let (ex, ey) = (sx * 9.7, sy * 11.7);
        figs.push((
            vec![at(ex - sx * 2.4, ey), at(ex, ey), at(ex, ey - sy * 2.4)],
            false,
        ));
        for (x, y) in [(1.9, 2.1), (5.4, 5.9)] {
            let (x, y) = at(sx * x, sy * y);
            dots = dots.and(Shape::circle(x, y, 1.15 * k));
        }
    }
    let lines = Shape::from_figures(&figs);
    d.add_opt(scene::path(&lines, 0, red, 1.1 * k, false, false));
    d.add_opt(scene::path(&dots, red, 0, 0.0, false, false));
    // the game's bolt, 12 by 15
    if let Some((bx, by)) = bolt {
        let bolt = Shape::poly(&[
            (bx + 3.0 * k, by - 7.5 * k),
            (bx - 6.0 * k, by + 1.2 * k),
            (bx - 0.4 * k, by + 1.2 * k),
            (bx - 3.0 * k, by + 7.5 * k),
            (bx + 6.0 * k, by - 1.2 * k),
            (bx + 0.4 * k, by - 1.2 * k),
        ]);
        d.add_opt(scene::path(
            &bolt,
            look.argb("stamina"),
            0,
            0.0,
            false,
            false,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn snap(five: f64, week: f64) -> Value {
        json!({ "rows": [{ "provider": "claude" }], "header": { "usage": [{
            "provider": "Claude", "windows": [
                { "label": "5h", "percent": five },
                { "label": "week", "percent": week },
                { "label": "Fable week", "percent": 10 }] }] } })
    }

    /// The first snapshot's bars stand long ago; a share that moves is
    /// stamped then, one that holds keeps its stamp, one gone is kept.
    #[test]
    fn a_bar_is_stamped_when_its_share_moves() {
        let b = after(&BTreeMap::new(), &snap(30.0, 80.0), 1000);
        assert_eq!(
            b["claude:5h"],
            Bar {
                left: 0.7,
                at: LONG_AGO
            }
        );
        assert_eq!(b["claude:fable week"].at, LONG_AGO);
        let b = after(&b, &snap(31.0, 80.0), 2000);
        assert_eq!(
            b["claude:5h"],
            Bar {
                left: 0.69,
                at: 2000
            }
        );
        assert_eq!(b["claude:week"].at, LONG_AGO);
        let b = after(&b, &snap(31.0, 80.0), 3000);
        assert_eq!(b["claude:5h"].at, 2000);
        // a rise snaps
        let up = after(&b, &snap(10.0, 80.0), 3500);
        assert_eq!(up["claude:5h"].at, LONG_AGO);
        let kept = after(&b, &json!({}), 4000);
        assert_eq!(kept, b);
    }

    /// The fill stands at the top at once, holds, sinks back; nothing
    /// before or after.
    #[test]
    fn a_drop_jumps_to_the_top_holds_and_sinks() {
        assert_eq!(drop_at(-1), None);
        assert_eq!(drop_at(0), Some(1.0));
        assert_eq!(drop_at(DROP_FALL), Some(1.0));
        assert_eq!(drop_at((DROP_FALL + DROP_END) / 2), Some(0.5));
        assert_eq!(drop_at(DROP_END), None);
        assert_eq!(top(0.4, 0), Some(1.0));
    }

    /// The fill spans the new edge to where it stands, inside the bar.
    #[test]
    fn a_drop_fills_from_the_edge_to_the_top() {
        let look = crate::look::hud_card();
        let mut d = Draw::new(1.0);
        drop(&mut d, look, 10.0, 0.0, 100.0, 5.0, 0.4, 0);
        let r = &d.prims[0];
        assert!((f64::from(r.x) - 50.0).abs() < 1e-4);
        assert!((f64::from(r.x + r.w) - 110.0).abs() < 1e-4);
        let mut d = Draw::new(1.0);
        drop(&mut d, look, 10.0, 0.0, 100.0, 5.0, 1.0, 0);
        assert!(d.prims.is_empty(), "a full bar has nothing to fill");
    }

    /// The flatline glitches, tags, then types FLATLINED and rests whole.
    #[test]
    fn the_flatline_glitches_tags_then_types() {
        assert_eq!(flat_at(0), Flat::Glitch(0));
        assert_eq!(flat_at(100), Flat::Glitch(3));
        assert_eq!(flat_at(FLAT_GLITCH), Flat::Tag);
        assert_eq!(flat_at(FLAT_TAG), Flat::Typed(1));
        assert_eq!(flat_at(FLAT_TAG + 3 * FLAT_TYPE), Flat::Typed(4));
        assert_eq!(flat_at(FLAT_END), Flat::Typed(FLATLINED.len()));
        // a bar empty since before the first frame (stamped LONG_AGO) rests
        assert_eq!(
            flat_at(1_800_000_000_000 - LONG_AGO),
            Flat::Typed(FLATLINED.len())
        );
    }

    /// The level-up by the clip: the punch, the chevron, the flood with the
    /// letters back, the fade; nothing before or after.
    #[test]
    fn the_level_up_punches_flips_and_floods() {
        assert_eq!(level_at(-1), None);
        assert_eq!(level_at(LEVEL_END), None);
        let at = |t| level_at(t).unwrap();
        assert_eq!((at(0).scale, at(0).letters, at(0).flood), (1.0, 1.0, 0.0));
        assert_eq!(at(100).scale, 1.3);
        assert_eq!(at(300).scale, 1.0);
        assert_eq!((at(500).letters, at(500).up, at(500).rise), (0.0, 1.0, 1.0));
        assert_eq!((at(700).letters, at(700).up), (0.0, 0.0));
        assert_eq!((at(2000).letters, at(2000).flood), (1.0, 0.0));
        assert_eq!((at(3000).letters, at(3000).flood), (1.0, 1.0));
        assert_eq!(at(3700).scale, 1.3);
        assert_eq!(
            (at(4300).letters, at(4300).up, at(4300).flood),
            (0.0, 1.0, 1.0)
        );
        assert_eq!(at(5000).letters, 1.0);
        assert!(at(LEVEL_HOLD + 300).flood < 1.0 && at(LEVEL_HOLD + 300).flood > 0.0);
    }

    /// A provider levels up once its EXP line's reset is reached, then
    /// counts to the next; one first seen does not.
    #[test]
    fn a_provider_levels_up_when_its_reset_comes() {
        let snap = |at: i64| {
            json!({ "header": { "usage": [{ "provider": "Claude", "windows": [
                { "label": "5h", "percent": 10, "resetsAt": at }] }] },
                "rows": [{ "key": "r", "kind": "session", "provider": "claude", "status": "idle" }] })
        };
        let first = levels(&BTreeMap::new(), &snap(1000), 0);
        assert_eq!(
            first["claude"],
            Level {
                to: Some(1000),
                at: LONG_AGO
            }
        );
        // not yet: the stamp kept
        let early = levels(&first, &snap(1000), 999);
        assert_eq!(early["claude"].at, LONG_AGO);
        // reached, the data not yet moved on: stamped, counting to none
        let up = levels(&early, &snap(1000), 1000);
        assert_eq!(up["claude"], Level { to: None, at: 1000 });
        // the next window come in: no second level-up
        let next = levels(&up, &snap(1000 + 18_000_000), 5000);
        assert_eq!(
            next["claude"],
            Level {
                to: Some(1000 + 18_000_000),
                at: 1000
            }
        );
        // the data rolled a few seconds early (the clocks apart): played
        let early_roll = levels(&early, &snap(1000 + 18_000_000), 990);
        assert_eq!(early_roll["claude"].at, 990);
        // seen first long after the reset (gauge gone, PC asleep): not
        let late = levels(&early, &snap(1000), 1000 + LEVEL_NEAR + 1);
        assert_eq!(
            late["claude"],
            Level {
                to: None,
                at: LONG_AGO
            }
        );
        // the window lost far ahead of its reset (a fetch gap): not
        let far = levels(&BTreeMap::new(), &snap(10_000_000), 0);
        let lost = levels(
            &far,
            &json!({ "header": { "usage": [{ "provider": "Claude", "windows": [] }] },
            "rows": [{ "key": "r", "kind": "session", "provider": "claude" }] }),
            1,
        );
        assert_eq!(
            lost["claude"],
            Level {
                to: None,
                at: LONG_AGO
            }
        );
    }

    /// A 5h that will not last turns yellow from the change on, by how far
    /// over it lands, and back; one seen first already so plays nothing.
    #[test]
    fn a_rush_is_stamped_when_it_changes() {
        const H: i64 = 3_600_000;
        let now = 1_760_000_000_000;
        // 2 h into its 5h, `used` of it gone
        let snap = |used: i64| {
            json!({ "header": { "usage": [{ "provider": "Claude", "at": now, "windows": [
                { "label": "5h", "percent": used, "severity": "normal", "resetsAt": now + 3 * H }] }] },
                "rows": [{ "key": "r", "kind": "session", "provider": "claude" }] })
        };
        let rush = |share, from, at| Rush { share, from, at };
        let calm = rushes(&BTreeMap::new(), &snap(30), now);
        assert_eq!(calm["claude"], Rush::still(0.0));
        // 38% after 2 h lands at 95%: amber, not yet a rush
        assert_eq!(rushes(&calm, &snap(38), now), calm);
        // 50% lands at 125%
        let on = rushes(&calm, &snap(50), now);
        assert_eq!(on["claude"], rush(0.25, 0.0, now));
        assert_eq!(rushes(&on, &snap(50), now + 9), on, "its stamp kept");
        // 44% at 110%
        let then = now + RUSH_IN;
        let less = rushes(&on, &snap(44), then);
        assert_eq!(less["claude"], rush(0.10, 0.25, then));
        let off = rushes(&on, &snap(30), then);
        assert_eq!(off["claude"], rush(0.0, 0.25, then));
        // one more while it fills goes on from where it stands
        let half = now + RUSH_IN / 2;
        let more = rushes(&on, &snap(52), half);
        assert_eq!(more["claude"], rush(0.30, 0.125, half));
        let first = rushes(&BTreeMap::new(), &snap(50), now);
        assert_eq!(first["claude"], Rush::still(0.25));
        // frames are asked for while it plays, none for one gone at once
        let wakes = |rush: &BTreeMap<String, Rush>, t: i64| {
            let fx = Fx {
                rush: rush.clone(),
                ..Fx::default()
            };
            wake(&fx, t).is_some()
        };
        assert!(wakes(&on, now + RUSH_IN - 1) && !wakes(&on, now + RUSH_IN));
        let end = then + LOST_END;
        assert!(wakes(&less, end - 1) && !wakes(&less, end));
        assert!(!wakes(&off, then));
    }

    #[test]
    fn a_rush_fills_from_the_left_and_its_loss_closes_after_a_hold() {
        let ends = |share, from, t| Rush { share, from, at: 0 }.ends(t);
        assert_eq!(ends(0.4, 0.2, 0), (0.2, 0.4));
        let (solid, to) = ends(0.4, 0.2, RUSH_IN / 2);
        assert!((solid - 0.3).abs() < 1e-9 && to == 0.4);
        assert_eq!(ends(0.4, 0.2, RUSH_IN), (0.4, 0.4));
        assert_eq!(ends(0.25, 0.75, LOST_HOLD), (0.25, 0.75));
        assert_eq!(ends(0.25, 0.75, (LOST_HOLD + LOST_END) / 2), (0.25, 0.5));
        assert_eq!(ends(0.25, 0.75, LOST_END), (0.25, 0.25));
        // ended: gone at once
        assert_eq!(ends(0.0, 0.75, 0), (0.0, 0.0));
    }

    /// Frames are asked for only while something plays.
    #[test]
    fn the_bars_wake_only_while_they_move() {
        let mut fx = Fx::default();
        assert_eq!(wake(&fx, 5000), None);
        fx.bars.insert(
            "a".into(),
            Bar {
                left: 0.5,
                at: 5000,
            },
        );
        assert_eq!(wake(&fx, 5100), Some(5100 + hud::step_at(1)));
        assert_eq!(wake(&fx, 5000 + DROP_END), None);
        fx.bars.insert(
            "b".into(),
            Bar {
                left: 0.0,
                at: 5000,
            },
        );
        assert!(
            wake(&fx, 5000 + FLAT_END - 1).is_some(),
            "the flatline plays"
        );
        assert_eq!(wake(&fx, 5000 + FLAT_END.max(DROP_END)), None);
        // the RAM's plays RAM_SLOW times as long
        fx.bars.insert(
            "c:week".into(),
            Bar {
                left: 0.5,
                at: 5000,
            },
        );
        assert!(wake(&fx, 5000 + DROP_END).is_some());
        // a level-up plays for LEVEL_END, then rests
        let mut lv = Fx::default();
        lv.levels.insert("c".into(), Level { to: None, at: 0 });
        assert!(wake(&lv, LEVEL_END - 1).is_some());
        assert_eq!(wake(&lv, LEVEL_END), None);
        assert_eq!(wake(&fx, 5000 + DROP_END * RAM_SLOW), None);
        fx.asked = Some(9000);
        assert!(wake(&fx, 9000 + VANISH_MS).is_some());
    }
}
