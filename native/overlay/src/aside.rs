// The skin's line beside the panel (the setting Show lines in Panel view and
// folded): the panel's frame and the words, every turn at once, one under the
// other - never paged, so an earlier turn stays readable. Drawn in units; App
// places it (aside::corner) and fades it (aside::Up).

use crate::fade;
use crate::look::Look;
use crate::model::{self, Rect};
use crate::panel;
use crate::scene::{self, Draw, Font, Measure, Prim};
use crate::speech;

/// The card's width; its height follows the words.
pub const WIDTH: f64 = 300.0;
/// The card's gap from the panel.
pub const GAP: f64 = 8.0;
/// The words' inset from the frame, all round.
const PAD: f64 = 16.0;
const FONT: Font = Font::new(13.0);
/// A wrapped line's height.
const LINE: f64 = 20.0;
/// The most lines a turn takes; the rest of its words end the last.
const LINES_MAX: usize = 8;
/// The gap between one turn and the next.
const TURN_GAP: f64 = 10.0;
/// The fades, ms: the card in, out, and one line's words to another's.
const IN_MS: i64 = 180;
const OUT_MS: i64 = 360;
const TURN_MS: i64 = 200;

/// What the card draws: the line's turns, all of them.
pub struct In<'a> {
    pub turns: &'a [String],
    pub warn: bool,
    pub look: &'static Look,
    pub opacity: f64,
}

/// The card drawn: its frame and its words apart, so a new line fades only
/// the words (aside::Up).
#[derive(Clone)]
pub struct Face {
    /// the border alone
    pub frame: Vec<Prim>,
    /// the turns' lines
    pub words: Vec<Prim>,
    pub hit: Prim,
    pub w: f64,
    pub h: f64,
}

/// The card for `i`: every turn, one under the other, TURN_GAP apart, the
/// card as tall as they all take.
pub fn build(i: &In, m: &dyn Measure) -> Face {
    let look = i.look;
    let inner = WIDTH - 2.0 * PAD;
    let turns: Vec<Vec<String>> = i
        .turns
        .iter()
        .map(|t| {
            let mut lines = speech::wrap(t, inner, FONT, m);
            if lines.len() > LINES_MAX {
                let rest = lines.split_off(LINES_MAX - 1).join(" ");
                lines.push(rest);
            }
            lines
        })
        .filter(|l| !l.is_empty())
        .collect();
    let rows: usize = turns.iter().map(Vec::len).sum::<usize>().max(1);
    let gaps = turns.len().saturating_sub(1);
    let h = 2.0 * PAD + rows as f64 * LINE + gaps as f64 * TURN_GAP;
    let line = look.argb(if i.warn { "warn" } else { "trim" });
    let mut f = Draw::new(i.opacity);
    panel::frame(&mut f, look, WIDTH, h, line);
    let mut d = Draw::new(i.opacity);
    // Slint sets a text at the top of its box: the line's own height
    // centred in LINE
    let lh = m.size("Ag", FONT, None, 0).1;
    let dy = ((LINE - lh) / 2.0).max(0.0);
    let mut y = PAD;
    for lines in &turns {
        for l in lines {
            d.add(scene::text(
                PAD,
                y + dy,
                inner,
                lh,
                l,
                look.argb("text"),
                FONT,
                false,
                1,
                0,
            ));
            y += LINE;
        }
        y += TURN_GAP;
    }
    Face {
        frame: f.prims,
        words: d.prims,
        hit: scene::hit(
            "aside",
            0.0,
            0.0,
            WIDTH,
            h,
            panel::RADIUS + 0.5,
            scene::HAND,
            0,
        ),
        w: WIDTH,
        h,
    }
}

/// The card's corner, screen pixels: beside the panel on its roomier side
/// (model::room_left) - the side toward the screen's middle, and one that
/// fits wherever the other does - its bottom level with the panel's, kept in
/// the work area `work`. Where neither side fits, it is clamped and
/// overlaps the panel.
/// Deferred: DEFERRED.md "The side card's bottom near the screen's top"
pub fn corner(panel: Rect, size: (i32, i32), work: Rect, gap: i32) -> (i32, i32) {
    let x = if model::room_left(panel, work) {
        panel.x - gap - size.0
    } else {
        panel.right() + gap
    };
    let x = work.x.max(x.min(work.right() - size.0));
    let y = work
        .y
        .max((panel.bottom() - size.1).min(work.bottom() - size.1));
    (x, y)
}

/// A line on the card: its turns, `\n` apart. The turn the speech timer is
/// on is no part of it: the card shows them all, so a turn moving on
/// changes nothing drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub text: String,
}

/// A fade under way: the card in, one line's words to another's, the card
/// out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fade {
    In,
    Turn,
    Out,
}

impl Fade {
    fn ms(self) -> i64 {
        match self {
            Fade::In => IN_MS,
            Fade::Turn => TURN_MS,
            Fade::Out => OUT_MS,
        }
    }
}

/// The card on show and the fade under way, Rust-timed as the hover card's
/// slide is (App::aside_frame).
#[derive(Default)]
pub struct Up {
    pub key: Option<Key>,
    pub face: Option<Face>,
    /// the words a Turn fade takes out
    old: Vec<Prim>,
    /// the fade and its start, epoch ms
    pub fade: Option<(Fade, i64)>,
}

impl Up {
    /// Moves to the card `want`. A line onto none fades in, another line
    /// cross-fades its words under the frame, none fades the
    /// card out - each at once without `motion`. The same line is drawn
    /// again, no fade. True when what shows changed.
    pub fn to(&mut self, want: Option<(Key, Face)>, motion: bool, now: i64) -> bool {
        let out = matches!(self.fade, Some((Fade::Out, _)));
        match (want, self.key.is_some() && !out) {
            (Some((k, f)), false) => {
                self.old.clear();
                self.key = Some(k);
                self.face = Some(f);
                self.fade = motion.then_some((Fade::In, now));
                true
            }
            (Some((k, f)), true) => {
                let same = self.key.as_ref() == Some(&k);
                if !same {
                    self.old = self.face.take().map(|f| f.words).unwrap_or_default();
                    self.key = Some(k);
                    self.fade = motion.then_some((Fade::Turn, now));
                }
                self.face = Some(f);
                !same
            }
            (None, true) => {
                if motion {
                    self.fade = Some((Fade::Out, now));
                } else {
                    self.clear();
                }
                true
            }
            (None, false) => false,
        }
    }

    /// The card's prims at `now`, k the fade's way through it. In: all at
    /// k. Turn: the frame whole, the old words at 1 - 2k, the new at 2k - 1.
    /// Out: all at 1 - k, no hit. None with no card.
    pub fn prims(&self, now: i64) -> Vec<Prim> {
        let Some(face) = &self.face else {
            return Vec::new();
        };
        let at = |ps: &[Prim], k: f64| fade::layer(ps, k, (0.0, 0.0));
        let all = |k: f64| {
            let mut v = at(&face.frame, k);
            v.extend(at(&face.words, k));
            v
        };
        let hit = || std::iter::once(face.hit.clone());
        match self.fade {
            None => {
                let mut v = all(1.0);
                v.extend(hit());
                v
            }
            Some((f, t0)) => {
                let k = ((now - t0) as f64 / f.ms() as f64).clamp(0.0, 1.0);
                match f {
                    Fade::In if k <= 0.0 => Vec::new(),
                    Fade::In => {
                        let mut v = all(k);
                        v.extend(hit());
                        v
                    }
                    Fade::Turn => {
                        let mut v = at(&face.frame, 1.0);
                        v.extend(at(&self.old, 1.0 - 2.0 * k));
                        v.extend(at(&face.words, 2.0 * k - 1.0));
                        v.extend(hit());
                        v
                    }
                    Fade::Out => all(1.0 - k),
                }
            }
        }
    }

    /// Ends a fade that is through - an out takes the card with it. True
    /// while a fade still runs.
    pub fn step(&mut self, now: i64) -> bool {
        let Some((f, t0)) = self.fade else {
            return false;
        };
        if now - t0 < f.ms() {
            return true;
        }
        if f == Fade::Out {
            self.clear();
        }
        self.old.clear();
        self.fade = None;
        false
    }

    /// The card gone at once, no fade.
    pub fn clear(&mut self) {
        *self = Up::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::look;
    use crate::scene::Fixed;

    const T: i64 = 1_800_000_000_000;

    fn turns(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| s.to_string()).collect()
    }

    fn face_of(t: &[&str], warn: bool, theme: &str) -> Face {
        build(
            &In {
                turns: &turns(t),
                warn,
                look: look(theme),
                opacity: 1.0,
            },
            &Fixed,
        )
    }

    fn face(t: &[&str]) -> Face {
        face_of(t, false, "dark")
    }

    /// The text prims' (y, text), top down.
    fn lines(f: &Face) -> Vec<(f32, String)> {
        f.words
            .iter()
            .filter(|p| p.kind == 1)
            .map(|p| (p.y, p.text.to_string()))
            .collect()
    }

    /// Fixed: 6.5 units a character at 13, a line 18 high - set at the
    /// top of its 20, 1 under it.
    const DY: f32 = 1.0;

    #[test]
    fn one_line_is_one_line_high() {
        let f = face(&["Hi there."]);
        assert_eq!((f.w, f.h), (300.0, 52.0));
        assert_eq!(lines(&f), [(16.0 + DY, "Hi there.".to_string())]);
        assert!(f.words.iter().all(|p| p.kind == 1), "words alone");
    }

    #[test]
    fn words_wrap_to_the_width() {
        // 8 words of 6 characters: 6 to the line at 6.5 a character
        let t = ["abcdef"; 8].join(" ");
        let f = face(&[&t]);
        assert_eq!(f.h, 72.0);
        let l = lines(&f);
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].0, l[1].0), (16.0 + DY, 36.0 + DY));
        assert_eq!(
            l.iter().map(|x| x.1.as_str()).collect::<Vec<_>>().join(" "),
            t
        );
    }

    #[test]
    fn a_long_turn_stops_at_eight_lines() {
        // words of 21 characters: one to the 268 units of width
        let t = vec!["x".repeat(21); 12].join(" ");
        let f = face(&[&t]);
        assert_eq!(f.h, 2.0 * PAD + 8.0 * LINE);
        let l = lines(&f);
        assert_eq!(l.len(), 8);
        // the 8th line holds the 8th word and the four after it
        assert_eq!(l[7].1.split(' ').count(), 5);
    }

    /// Every turn shows at once, in order, one under the other a gap
    /// apart: the card grows to hold them, never pages.
    #[test]
    fn every_turn_shows_at_once_one_under_the_other() {
        let t = ["abcdef"; 8].join(" ");
        let f = face(&["Hi.", &t, "Bye."]);
        assert_eq!(f.h, 2.0 * PAD + 4.0 * LINE + 2.0 * TURN_GAP);
        let l = lines(&f);
        let ys: Vec<f32> = l.iter().map(|x| x.0).collect();
        assert_eq!(ys, [16.0 + DY, 46.0 + DY, 66.0 + DY, 96.0 + DY]);
        assert_eq!(l[0].1, "Hi.");
        assert_eq!(format!("{} {}", l[1].1, l[2].1), t);
        assert_eq!(l[3].1, "Bye.");
        assert!(f.words.iter().all(|p| p.kind == 1), "no dots");
    }

    /// The border prims' strokes, as `argb` colours' alpha and rgb.
    fn strokes(f: &Face) -> Vec<slint::Color> {
        f.frame
            .iter()
            .filter(|p| p.sw > 0.0)
            .map(|p| p.stroke)
            .collect()
    }

    fn argb(c: u32) -> slint::Color {
        slint::Color::from_argb_encoded(c)
    }

    #[test]
    fn a_warn_line_draws_its_lines_warn() {
        let dark = look("dark");
        let w = face_of(&["Hi."], true, "dark");
        assert_eq!(strokes(&w), [argb(dark.argb("warn")); 2]);
        let t = face(&["Hi."]);
        assert_eq!(strokes(&t), [argb(dark.argb("trim")); 2]);
        let light = look("light");
        let w = face_of(&["Hi."], true, "light");
        assert_eq!(strokes(&w), [argb(light.argb("warn"))]);
    }

    #[test]
    fn the_light_look_has_no_inner_line() {
        assert_eq!(face_of(&["Hi."], false, "light").frame.len(), 2);
        assert_eq!(face(&["Hi."]).frame.len(), 3);
    }

    fn work() -> Rect {
        Rect::new(0, 0, 1920, 1040)
    }

    #[test]
    fn corner_goes_toward_the_middle() {
        let size = (300, 52);
        let right = Rect::new(1700, 200, 136, 600);
        assert_eq!(corner(right, size, work(), 8).0, 1700 - 8 - 300);
        let left = Rect::new(40, 200, 136, 600);
        assert_eq!(corner(left, size, work(), 8).0, 40 + 136 + 8);
    }

    #[test]
    fn corner_ties_go_left() {
        let mid = Rect::new(892, 200, 136, 600);
        assert_eq!(corner(mid, (300, 52), work(), 8).0, 892 - 8 - 300);
    }

    /// The roomier side fits wherever either does: the card never needs
    /// the other side, and never overlaps the panel where it could not.
    #[test]
    fn corner_takes_the_side_that_fits_where_one_does() {
        let w = Rect::new(100, 0, 700, 1040);
        for x in (100..=700).step_by(10) {
            let p = Rect::new(x, 200, 100, 600);
            let (cx, _) = corner(p, (300, 52), w, 8);
            let fits = x - 100 >= 308 || w.right() - p.right() >= 308;
            if fits {
                assert!(cx + 300 + 8 <= p.x || cx >= p.right() + 8, "{x}: {cx}");
            }
        }
    }

    #[test]
    fn corner_clamps_when_neither_side_fits() {
        let w = Rect::new(0, 0, 640, 1040);
        for x in [0, 100, 250, 400, 540] {
            let p = Rect::new(x, 200, 100, 600);
            let (cx, _) = corner(p, (300, 52), w, 8);
            assert!((w.x..=w.right() - 300).contains(&cx), "{x}: {cx}");
        }
    }

    #[test]
    fn corner_bottoms_level_with_the_panel() {
        let p = Rect::new(1700, 200, 136, 600);
        let (_, y) = corner(p, (300, 72), work(), 8);
        assert_eq!(y + 72, p.bottom());
    }

    #[test]
    fn corner_clamps_at_the_top_and_bottom() {
        let top = Rect::new(1700, 0, 136, 30);
        assert_eq!(corner(top, (300, 72), work(), 8).1, 0);
        let low = Rect::new(1700, 600, 136, 700);
        let (_, y) = corner(low, (300, 72), work(), 8);
        assert_eq!(y + 72, work().bottom());
    }

    fn up_with(t: &[&str]) -> (Up, Key, Face) {
        let f = face(t);
        (Up::default(), Key { text: t.join("\n") }, f)
    }

    fn opacities(ps: &[Prim]) -> Vec<f32> {
        ps.iter().map(|p| p.opacity).collect()
    }

    #[test]
    fn a_line_fades_in() {
        let (mut up, k, f) = up_with(&["Hi."]);
        assert!(up.to(Some((k, f)), true, T));
        assert_eq!(up.fade, Some((Fade::In, T)));
        assert!(up.prims(T).is_empty());
        assert!(up.step(T + 10));
        let own = own_opacities(&up);
        let half = up.prims(T + IN_MS / 2);
        let drawn: Vec<f32> = half
            .iter()
            .filter(|p| p.kind != 3)
            .map(|p| p.opacity)
            .collect();
        assert_eq!(drawn, own.iter().map(|o| o * 0.5).collect::<Vec<_>>());
        let full = up.prims(T + IN_MS);
        assert!(full.iter().any(|p| p.kind == 3), "the hit");
        assert_eq!(opacities(&full[..own.len()]), own);
        assert!(!up.step(T + IN_MS));
        assert_eq!(up.fade, None);
    }

    /// The opacities the card's own prims were drawn with.
    fn own_opacities(up: &Up) -> Vec<f32> {
        let f = up.face.as_ref().unwrap();
        opacities(&f.frame.iter().chain(&f.words).cloned().collect::<Vec<_>>())
    }

    #[test]
    fn another_line_cross_fades_the_words() {
        let (mut up, k, f) = up_with(&["a", "b"]);
        up.to(Some((k, f)), true, T);
        up.step(T + IN_MS);
        let k1 = Key { text: "c".into() };
        let f1 = face(&["c"]);
        assert!(up.to(Some((k1, f1)), true, T + 1000));
        assert_eq!(up.fade, Some((Fade::Turn, T + 1000)));
        let mid = up.prims(T + 1000 + TURN_MS / 2);
        let face = up.face.as_ref().unwrap();
        let frame = face.frame.len();
        assert_eq!(opacities(&mid[..frame]), opacities(&face.frame));
        // old and new words both gone at the middle
        assert_eq!(mid.len(), frame + 1, "the frame and the hit");
        // a quarter in: the old words at half
        let q = up.prims(T + 1000 + TURN_MS / 4);
        assert!(q[frame..].iter().any(|p| p.kind == 1 && p.opacity == 0.5));
        // through: the new words whole, the old gone
        let end = up.prims(T + 1000 + TURN_MS);
        assert_eq!(end.iter().filter(|p| p.kind == 1).count(), 1);
        assert!(!up.step(T + 1000 + TURN_MS));
    }

    #[test]
    fn no_line_fades_out_and_leaves_nothing() {
        let (mut up, k, f) = up_with(&["Hi."]);
        up.to(Some((k, f)), true, T);
        up.step(T + IN_MS);
        assert!(up.to(None, true, T + 1000));
        assert_eq!(up.fade, Some((Fade::Out, T + 1000)));
        let mid = up.prims(T + 1000 + OUT_MS / 2);
        assert!(!mid.is_empty() && mid.iter().all(|p| p.kind != 3));
        assert!(up.step(T + 1000 + OUT_MS - 1));
        assert!(!up.step(T + 1000 + OUT_MS));
        assert!(up.key.is_none() && up.face.is_none());
        assert!(up.prims(T + 1000 + OUT_MS).is_empty());
        assert!(!up.to(None, true, T + 5000), "nothing to take away");
    }

    #[test]
    fn with_animations_off_it_comes_and_goes_at_once() {
        let (mut up, k, f) = up_with(&["Hi."]);
        up.to(Some((k, f)), false, T);
        assert_eq!(up.fade, None);
        let ps = up.prims(T);
        let own = own_opacities(&up);
        assert_eq!(opacities(&ps[..own.len()]), own);
        assert!(ps.iter().any(|p| p.kind == 3));
        assert!(!up.step(T));
        assert!(up.to(None, false, T + 1));
        assert!(up.key.is_none() && up.fade.is_none());
        assert!(up.prims(T + 1).is_empty());
    }

    #[test]
    fn the_same_line_redraws_without_a_fade() {
        let (mut up, k, f) = up_with(&["Hi."]);
        up.to(Some((k.clone(), f)), false, T);
        assert!(!up.to(Some((k, face_of(&["Hi."], false, "light"))), true, T + 5));
        assert_eq!(up.fade, None);
        assert_eq!(up.face.as_ref().unwrap().frame.len(), 2, "the new look's");
    }

    /// The card for `t` as the real measure sets it, over a dark ground, as
    /// `name`.
    fn golden(name: &str, t: &[&str], warn: bool, theme: &str) {
        let (sc, win) = scene::golden::scene();
        let m = scene::Measurer::new(&sc);
        let f = build(
            &In {
                turns: &turns(t),
                warn,
                look: look(theme),
                opacity: 1.0,
            },
            &m,
        );
        let (gw, gh) = (f.w.ceil() as u32 + 16, f.h.ceil() as u32 + 16);
        let mut ps = vec![scene::rect(
            0.0,
            0.0,
            f64::from(gw),
            f64::from(gh),
            0.0,
            0xFF3A_4250,
            0,
            0.0,
        )];
        let card: Vec<Prim> = f.frame.iter().chain(&f.words).cloned().collect();
        ps.extend(fade::layer(&card, 1.0, (8.0, 8.0)));
        scene::show(&sc, ps);
        let rgb = scene::golden::render(&sc, &win, gw, gh);
        scene::golden::check(name, gw, gh, &rgb);
    }

    const BUILD: &str =
        "Build errors: 3. Clean builds in this repo: Legendary. Increasing volume by 300%.";

    /// One turn of two lines, the dark look.
    #[test]
    fn golden_aside_dark() {
        golden("aside-dark", &[BUILD], false, "dark");
    }

    /// A warning line on the light look: its frame's line the warn colour.
    #[test]
    fn golden_aside_light_warn() {
        golden(
            "aside-light-warn",
            &["proj-site crashed. Reason for firing: Unknown. Suspect: You."],
            true,
            "light",
        );
    }

    /// Three turns, all on show, one under the other.
    #[test]
    fn golden_aside_turns_dark() {
        golden(
            "aside-turns-dark",
            &["Three chats are waiting on you.", BUILD, "Take a break."],
            false,
            "dark",
        );
    }

    #[test]
    fn a_line_back_while_fading_out_fades_in_again() {
        let (mut up, k, f) = up_with(&["Hi."]);
        up.to(Some((k.clone(), f.clone())), true, T);
        up.step(T + IN_MS);
        up.to(None, true, T + 1000);
        assert!(up.to(Some((k, f)), true, T + 1100));
        assert_eq!(up.fade, Some((Fade::In, T + 1100)));
    }
}
