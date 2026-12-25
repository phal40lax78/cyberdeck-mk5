// The game's visor, bent onto the Character view's HUD. The game draws its
// HUD on a curved visor: a point's height is stretched about the monitor's
// middle row by a factor that grows with the square of its horizontal
// distance from the monitor's centre; x is unchanged. Measured from the
// game's frames, the fit is 0.37 px rms. The warp takes a window's prims
// as the layout drew them and gives the prims that draw the bent picture:
// the Slint scene has no transforms, so what bends turns into paths, a text
// into runs of letters each lifted whole pixels. Pure; App bends the windows
// with it (app/bend.rs).

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use crate::art::{self, P, Shape, Xf};
use crate::glyphs;
use crate::hud;
use crate::scene::{Font, Measure, Prim};

/// How much the stretch grows at the visor's edge: factor 1 + A u^2, `u` the
/// distance from the centre in halves of the monitor's 16:9 width.
pub const A: f64 = 0.093;

/// The longest line the warp leaves straight, in units: shorter than this
/// the bend within it is under a quarter pixel.
const PIECE: f64 = 4.0;

/// A warp that moves a prim by less than this many device pixels across its
/// box is only moved: rects and texts near the centre keep their crisp edges.
const NEAR: f64 = 0.25;

/// The least size, units, of a bent text drawn as its letters' outlines
/// sheared (glyphs.rs); smaller ones are outlined too, but turned whole.
const OUTLINE_MIN: f64 = 14.0;

/// The monitor's visor, for a window at `ox`, `oy` on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visor {
    /// the monitor's centre and half its 16:9 width, screen px
    pub cx: f64,
    pub cy: f64,
    pub half: f64,
    /// the window's top-left, screen px
    pub ox: f64,
    pub oy: f64,
    /// physical px a unit of the window is
    pub px: f64,
}

impl Visor {
    /// The visor of the monitor `monitor` (left, top, right, bottom, the
    /// whole of it, not its work area) for a window at `origin`, `px` device
    /// pixels a unit. A monitor wider than 16:9 is taken as 16:9 about its
    /// centre: the game's own HUD there is unmeasured, and this is a choice,
    /// not a fit.
    pub fn new(monitor: [f64; 4], origin: (f64, f64), px: f64) -> Visor {
        let [l, t, r, b] = monitor;
        let (w, h) = (r - l, b - t);
        Visor {
            cx: (l + r) / 2.0,
            cy: (t + b) / 2.0,
            half: w.min(h * 16.0 / 9.0) / 2.0,
            ox: origin.0,
            oy: origin.1,
            px,
        }
    }

    /// A visor that changes nothing: for the tests.
    #[cfg(test)]
    pub fn flat() -> Visor {
        Visor {
            cx: 0.0,
            cy: 0.0,
            half: f64::INFINITY,
            ox: 0.0,
            oy: 0.0,
            px: 1.0,
        }
    }

    /// The stretch at the window's `x`.
    pub fn k(&self, x: f64) -> f64 {
        let u = (self.ox + x * self.px - self.cx) / self.half;
        1.0 + A * u * u
    }

    /// (x, y) of the window where the visor puts the point drawn at (x, y).
    pub fn map(&self, x: f64, y: f64) -> (f64, f64) {
        let sy = self.oy + y * self.px;
        (
            x,
            (self.cy + (sy - self.cy) * self.k(x) - self.oy) / self.px,
        )
    }

    /// How far down the visor moves the point at (x, y), units.
    pub fn dy(&self, x: f64, y: f64) -> f64 {
        self.map(x, y).1 - y
    }

    /// Where a box's edges are sampled: its sides and the monitor's centre
    /// column if it lies between them - the stretch only has its least there,
    /// so a top or bottom edge is monotone either side of it.
    fn columns(&self, x: f64, w: f64) -> Vec<f64> {
        let mut xs = vec![x, x + w];
        let c = (self.cx - self.ox) / self.px;
        if c > x && c < x + w {
            xs.push(c);
        }
        xs
    }

    /// The bounding box of the rectangle once bent.
    pub fn warp_box(&self, x: f64, y: f64, w: f64, h: f64) -> (f64, f64, f64, f64) {
        let (mut top, mut bottom) = (f64::MAX, f64::MIN);
        for c in self.columns(x, w) {
            for edge in [y, y + h] {
                let at = self.map(c, edge).1;
                (top, bottom) = (top.min(at), bottom.max(at));
            }
        }
        (x, top, w, bottom - top)
    }

    /// How many device pixels the bend differs by across the box: the move
    /// of its corners against each other, which holds its height change.
    fn spread(&self, x: f64, y: f64, w: f64, h: f64) -> f64 {
        let (mut least, mut most) = (f64::MAX, f64::MIN);
        for c in self.columns(x, w) {
            for edge in [y, y + h] {
                let d = self.dy(c, edge);
                (least, most) = (least.min(d), most.max(d));
            }
        }
        (most - least) * self.px
    }
}

/// `[x, y, w, h]`, an item's or a region's rectangle, as the visor bends it.
pub fn warp_rect(v: &Visor, [x, y, w, h]: [f64; 4]) -> [f64; 4] {
    let (x, y, w, h) = v.warp_box(x, y, w, h);
    [x, y, w, h]
}

/// A window's prims once bent: `at[i]` is where old prim `i`'s first piece
/// is in `prims` (a prim may come out as several, or none).
pub struct Warped {
    pub prims: Vec<Prim>,
    pub at: Vec<usize>,
}

/// `prims` as the visor `v` bends them, in their order. `keep` says which
/// are left as they are: the character's art, which the game does not bend.
/// `m` measures the texts. With nothing kept from a last call: the app
/// bends through [warp_kept].
#[cfg(test)]
pub fn warp(
    prims: &[Prim],
    v: &Visor,
    m: &dyn Measure,
    keep: &dyn Fn(usize, &Prim) -> bool,
) -> Warped {
    warp_kept(prims, v, m, keep, &mut WarpCache::default())
}

/// A window's last warp, prim by prim: a redraw bends again only the prims
/// that changed. Bending a text cuts it into its letters' outlines, and a
/// quest list's took 170 ms a redraw - the HUD's dropped frames.
/// Held for the last two visors: App::bend bends again at a moved origin
/// when the window would leave the screen, each redraw.
#[derive(Default)]
pub struct WarpCache {
    sets: Vec<(Visor, Pieces)>,
}

type Pieces = HashMap<u64, Vec<(Prim, Vec<Prim>)>>;

/// What a prim's pieces depend on, for the cache's buckets; a bucket's
/// prims are then compared whole.
fn key(p: &Prim) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (
        p.kind,
        p.x.to_bits(),
        p.y.to_bits(),
        p.w.to_bits(),
        p.h.to_bits(),
    )
        .hash(&mut h);
    (p.text.as_str(), p.cmds.as_str(), p.size.to_bits()).hash(&mut h);
    h.finish()
}

/// [warp], with the pieces of the prims `cache` saw last time reused:
/// `cache` then holds this call's.
pub fn warp_kept(
    prims: &[Prim],
    v: &Visor,
    m: &dyn Measure,
    keep: &dyn Fn(usize, &Prim) -> bool,
    cache: &mut WarpCache,
) -> Warped {
    let last = match cache.sets.iter().position(|(w, _)| w == v) {
        Some(i) => cache.sets.remove(i).1,
        None => Pieces::new(),
    };
    let mut next = Pieces::new();
    let mut out = Vec::with_capacity(prims.len());
    let mut at = Vec::with_capacity(prims.len());
    for (i, p) in prims.iter().enumerate() {
        at.push(out.len());
        if keep(i, p) {
            out.push(p.clone());
            continue;
        }
        let first = out.len();
        let k = key(p);
        let old = last
            .get(&k)
            .and_then(|b| b.iter().find(|(q, _)| crate::scene::same(q, p)))
            .map(|(_, pieces)| pieces.clone())
            .or_else(|| recoloured(last.get(&k)?, p));
        let pieces = old.unwrap_or_else(|| {
            let mut fresh = Vec::new();
            piece(p, v, m, &mut fresh);
            fresh
        });
        out.extend(pieces.iter().cloned());
        next.entry(k).or_default().push((p.clone(), pieces));
        if p.boxed {
            let (bx, by, bw, bh) = v.warp_box(
                f64::from(p.bx),
                f64::from(p.by),
                f64::from(p.bw),
                f64::from(p.bh),
            );
            for q in &mut out[first..] {
                (q.bx, q.by, q.bw, q.bh) = (bx as f32, by as f32, bw as f32, bh as f32);
            }
        }
    }
    cache.sets.push((*v, next));
    if cache.sets.len() > 2 {
        cache.sets.remove(0);
    }
    Warped { prims: out, at }
}

/// A text in `bucket` that differs from `p` only in its inks and opacity,
/// its pieces inked as `p` is: a blinking quest row's bloom copies and a
/// banner's dimming title change those alone each frame, and their letters
/// cut into outlines again took 20-35 ms a frame. A text's pieces take
/// their inks from it alone (bend_text): its runs all three, its outline
/// path the fill (pathed gives it no stroke).
fn recoloured(bucket: &[(Prim, Vec<Prim>)], p: &Prim) -> Option<Vec<Prim>> {
    if p.kind != 1 {
        return None;
    }
    let (_, pieces) = bucket.iter().find(|(q, _)| {
        let mut q = q.clone();
        (q.fill, q.stroke, q.opacity) = (p.fill, p.stroke, p.opacity);
        crate::scene::same(&q, p)
    })?;
    Some(
        pieces
            .iter()
            .map(|r| {
                let mut r = r.clone();
                r.fill = p.fill;
                r.opacity = p.opacity;
                if r.kind == 1 {
                    r.stroke = p.stroke;
                }
                r
            })
            .collect(),
    )
}

fn piece(p: &Prim, v: &Visor, m: &dyn Measure, out: &mut Vec<Prim>) {
    let (x, y, w, h) = (
        f64::from(p.x),
        f64::from(p.y),
        f64::from(p.w),
        f64::from(p.h),
    );
    let centre = v.dy(x + w / 2.0, y + h / 2.0);
    match p.kind {
        // the pointer finds the bent picture
        3 => {
            let (bx, by, bw, bh) = v.warp_box(x, y, w, h);
            let mut q = p.clone();
            (q.x, q.y, q.w, q.h) = (bx as f32, by as f32, bw as f32, bh as f32);
            out.push(q);
        }
        // an image is not cut into pieces
        4 => out.push(lowered(p, centre)),
        _ if v.spread(x, y, w, h) < NEAR => {
            // texts to whole device pixels, that their glyphs stay sharp
            let dy = if p.kind == 1 {
                hud::dev(centre, v.px)
            } else {
                centre
            };
            out.push(lowered(p, dy));
        }
        0 => bend_rect(p, v, out),
        1 => bend_text(p, v, m, out),
        _ => out.extend(bend_path(p, v)),
    }
}

fn lowered(p: &Prim, dy: f64) -> Prim {
    let mut q = p.clone();
    q.y += dy as f32;
    q
}

/// The points of `pts` with the visor's map applied, after every line is cut
/// into pieces short enough to count as straight; `closed` for a figure that
/// returns to its first point.
fn bend(pts: &[P], closed: bool, v: &Visor) -> Vec<P> {
    let n = pts.len();
    let lines = if closed { n } else { n.saturating_sub(1) };
    let mut out = Vec::with_capacity(n);
    for (i, &(x, y)) in pts.iter().enumerate() {
        out.push(v.map(x, y));
        if i < lines {
            let (nx, ny) = pts[(i + 1) % n];
            let pieces = ((nx - x).hypot(ny - y) / PIECE).ceil() as usize;
            for j in 1..pieces {
                let t = j as f64 / pieces as f64;
                out.push(v.map(x + (nx - x) * t, y + (ny - y) * t));
            }
        }
    }
    out
}

/// A path prim of `figures`, filled `fill`, in the box `art::boxed` gives it;
/// the rest of it (opacity, the cut, the flag) from `p`. None for nothing to
/// draw.
fn pathed(p: &Prim, figures: &[(Vec<P>, bool)], fill: slint::Color) -> Option<Prim> {
    let (x, y, w, h, cmds) = art::boxed(&Shape::from_figures(figures), 0.0, false)?;
    Some(Prim {
        kind: 2,
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
        radius: 0.0,
        fill,
        stroke: slint::Color::default(),
        sw: 0.0,
        cmds: cmds.into(),
        ..p.clone()
    })
}

/// A rounded rectangle's outline clockwise from its top left, a corner in
/// 8 lines.
fn outline(x: f64, y: f64, w: f64, h: f64, radius: f64) -> Vec<P> {
    let r = radius.clamp(0.0, w.min(h) / 2.0);
    if r == 0.0 {
        return vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    }
    let mut pts = Vec::with_capacity(36);
    // each corner's centre, and where its quarter turn starts, in degrees
    for (cx, cy, from) in [
        (x + r, y + r, 180.0_f64),
        (x + w - r, y + r, 270.0),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, 90.0),
    ] {
        for i in 0..=8 {
            let a = (from + 90.0 * f64::from(i) / 8.0).to_radians();
            pts.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    pts
}

/// A rectangle as paths: its fill, and its stroke, which WPF and Slint draw
/// inside the edge, as a ring - the outline one way round and the same inset
/// by the stroke the other, which the NonZero fill leaves a hole in.
fn bend_rect(p: &Prim, v: &Visor, out: &mut Vec<Prim>) {
    let (x, y, w, h, r) = (
        f64::from(p.x),
        f64::from(p.y),
        f64::from(p.w),
        f64::from(p.h),
        f64::from(p.radius),
    );
    let sw = f64::from(p.sw);
    if p.fill.alpha() > 0 {
        let fill = [(bend(&outline(x, y, w, h, r), true, v), true)];
        out.extend(pathed(p, &fill, p.fill));
    }
    if sw > 0.0 && p.stroke.alpha() > 0 {
        let mut ring = vec![(bend(&outline(x, y, w, h, r), true, v), true)];
        // a stroke as thick as the rectangle covers it, with no hole
        if w > 2.0 * sw && h > 2.0 * sw {
            let mut inner = outline(x + sw, y + sw, w - 2.0 * sw, h - 2.0 * sw, r - sw);
            inner.reverse();
            ring.push((bend(&inner, true, v), true));
        }
        out.extend(pathed(p, &ring, p.stroke));
    }
}

/// A path with every point bent. The stroke keeps its width.
fn bend_path(p: &Prim, v: &Visor) -> Option<Prim> {
    let at = Xf::at(f64::from(p.x), f64::from(p.y));
    let figures: Vec<_> = Shape::parse(&p.cmds)
        .xf(at)
        .figures(8, 15.0)
        .into_iter()
        .map(|(pts, closed)| (bend(&pts, closed, v), closed))
        .collect();
    let seen = p.sw > 0.0 && p.stroke.alpha() > 0;
    let (x, y, w, h, cmds) = art::boxed(
        &Shape::from_figures(&figures),
        if seen { f64::from(p.sw) } else { 0.0 },
        p.join == 0,
    )?;
    Some(Prim {
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
        cmds: cmds.into(),
        ..p.clone()
    })
}

/// `p`'s font as the measure takes it. The faces are few and live as long as
/// the process, so each is leaked once.
fn font_of(p: &Prim) -> Font {
    thread_local! {
        static FACES: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }
    let family = FACES.with(|f| {
        let mut f = f.borrow_mut();
        if let Some(&known) = f.iter().find(|s| **s == p.family.as_str()) {
            return known;
        }
        let new: &'static str = Box::leak(p.family.to_string().into_boxed_str());
        f.push(new);
        new
    });
    Font {
        size: f64::from(p.size),
        weight: p.weight,
        symbol: p.symbol,
        family,
        tracking: f64::from(p.spacing),
    }
}

/// A text on one line, not cut short, in runs of its letters: each run is
/// lifted by the whole device pixels the visor lifts its letters, so the
/// line steps toward the monitor's middle row as it bends. A letter is not
/// stretched - the renderer has no transform, and at the very edge the
/// stretch is 7% - and the kerning across a run's end is lost. A text that
/// wraps or is cut is moved whole, by the bend at its centre.
fn bend_text(p: &Prim, v: &Visor, m: &dyn Measure, out: &mut Vec<Prim>) {
    let (x, y, w, h) = (
        f64::from(p.x),
        f64::from(p.y),
        f64::from(p.w),
        f64::from(p.h),
    );
    let font = font_of(p);
    let text = p.text.as_str();
    let one_line = (!p.wrap || p.lines == 1) && !text.contains('\n');
    let total = if one_line && !text.is_empty() {
        m.size(text, font, None, 0).0
    } else {
        0.0
    };
    if !one_line || text.is_empty() || total > w + 0.5 {
        out.push(lowered(p, hud::dev(v.dy(x + w / 2.0, y + h / 2.0), v.px)));
        return;
    }
    let x0 = match p.align {
        1 => x + (w - total) / 2.0,
        2 => x + w - total,
        _ => x,
    };
    // a letter lifts as the line it stands on, about its baseline
    let base = y + 0.8 * font.size;
    let lift = |at: f64| hud::dev(v.dy(at, base), v.px);
    // the lift only runs one way each side of the middle column, so a line
    // whose ends and middle lift the same lifts the same throughout
    let ends: Vec<f64> = v.columns(x0, total).into_iter().map(&lift).collect();
    if ends.iter().all(|&d| d == ends[0]) {
        out.push(lowered(p, ends[0]));
        return;
    }
    let cuts: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain([text.len()])
        .collect();
    let n = cuts.len() - 1;
    // where each letter starts, from the width of what comes before it
    let before: Vec<f64> = cuts
        .iter()
        .map(|&c| {
            if c == 0 {
                0.0
            } else {
                m.size(&text[..c], font, None, 0).0
            }
        })
        .collect();
    // the letters as paths: sheared by the visor's map at OUTLINE_MIN and
    // up; smaller, turned whole by the bend's slope at the line's middle
    // and lifted as it is - a shear across so few pixels reads as steps
    if m.outlines()
        && !p.symbol
        && let Some((ascent, letters)) = glyphs::letters(font.family, font.weight, font.size, text)
    {
        let base = y + ascent;
        let shear = font.size >= OUTLINE_MIN;
        let mid = x0 + total / 2.0;
        let turn = ((v.map(mid + 1.0, base).1 - v.map(mid - 1.0, base).1) / 2.0).atan();
        let (sin, cos, lifted) = (turn.sin(), turn.cos(), v.dy(mid, base));
        let figures: Vec<_> = letters
            .iter()
            .zip(&before)
            .flat_map(|(l, &dx)| {
                l.iter().map(move |(pts, closed)| {
                    let at: Vec<P> = pts
                        .iter()
                        .map(|&(px, py)| (x0 + dx + px, base + py))
                        .collect();
                    if shear {
                        return (bend(&at, *closed, v), *closed);
                    }
                    let turned = at
                        .iter()
                        .map(|&(px, py)| {
                            let (rx, ry) = (px - mid, py - base);
                            (
                                mid + rx * cos - ry * sin,
                                base + lifted + rx * sin + ry * cos,
                            )
                        })
                        .collect();
                    (turned, *closed)
                })
            })
            .collect();
        out.extend(pathed(p, &figures, p.fill));
        return;
    }
    let lifts: Vec<f64> = (0..n)
        .map(|i| lift(x0 + (before[i] + before[i + 1]) / 2.0))
        .collect();
    let mut from = 0;
    for i in 1..=n {
        if i < n && lifts[i] == lifts[from] {
            continue;
        }
        let mut q = lowered(p, lifts[from]);
        q.text = text[cuts[from]..cuts[i]].into();
        q.x = (x0 + before[from]) as f32;
        q.w = (before[i] - before[from] + 1.0) as f32;
        (q.align, q.wrap, q.lines) = (0, false, 1);
        out.push(q);
        from = i;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{self, Fixed};

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3
    }

    /// The monitor of the measurement: 1920 x 1080, a window at its corner.
    fn fhd() -> Visor {
        Visor::new([0.0, 0.0, 1920.0, 1080.0], (0.0, 0.0), 1.0)
    }

    fn warped(p: Prim, v: &Visor) -> Vec<Prim> {
        warp(&[p], v, &Fixed, &|_, _| false).prims
    }

    /// A prim's path, as points in the window, one list a figure.
    fn points(p: &Prim) -> Vec<Vec<P>> {
        Shape::parse(&p.cmds)
            .xf(Xf::at(f64::from(p.x), f64::from(p.y)))
            .figures(8, 15.0)
            .into_iter()
            .map(|f| f.0)
            .collect()
    }

    #[test]
    fn the_centre_column_and_a_flat_visor_change_nothing() {
        let v = fhd();
        for y in [0.0, 80.0, 540.0, 1000.0] {
            assert_eq!(v.map(960.0, y), (960.0, y));
            assert_eq!(Visor::flat().map(123.0, y), (123.0, y));
        }
        assert_eq!(Visor::flat().k(5000.0), 1.0);
        let r = scene::rect(10.0, 20.0, 400.0, 30.0, 0.0, 0xFF112233, 0, 0.0);
        let out = warped(r.clone(), &Visor::flat());
        // (an empty image is never equal to itself, so the Debug text is compared)
        assert_eq!(format!("{out:?}"), format!("{:?}", vec![r]));
    }

    #[test]
    fn the_stretch_has_the_measured_numbers() {
        let v = fhd();
        assert!(near(v.k(960.0), 1.0));
        assert!((v.k(480.0) - 1.023).abs() < 1e-3, "{}", v.k(480.0));
        assert!((v.k(0.0) - 1.093).abs() < 1e-9);
        assert!((v.k(1920.0) - 1.093).abs() < 1e-9);
        // designed at y = 80, it lands at 47 at x = 112
        let (x, y) = v.map(112.0, 80.0);
        assert_eq!(x, 112.0);
        assert_eq!(y.round(), 47.0, "{y}");
        assert!(near(v.dy(112.0, 80.0), y - 80.0));
        // a window elsewhere, at 2 px a unit, reads the same screen point
        let w = Visor::new([0.0, 0.0, 1920.0, 1080.0], (100.0, 50.0), 2.0);
        let (wx, wy) = w.map(6.0, 15.0);
        assert_eq!(wx, 6.0);
        let (sx, sy) = v.map(100.0 + 12.0, 50.0 + 30.0);
        assert!(near(wy * 2.0 + 50.0, sy), "{wy} {sx}");
    }

    #[test]
    fn an_ultrawide_monitor_is_taken_as_16_9() {
        let v = Visor::new([0.0, 0.0, 3440.0, 1440.0], (0.0, 0.0), 1.0);
        assert_eq!(v.half, 1280.0);
        assert!(near(v.k(1720.0 + 1280.0), 1.093));
        assert!(near(v.k(1720.0), 1.0));
        // narrower than 16:9 it is the width that counts
        let tall = Visor::new([0.0, 0.0, 1080.0, 1920.0], (0.0, 0.0), 1.0);
        assert_eq!(tall.half, 540.0);
        // a monitor not at the screen's origin: the stretch is about its own centre
        let second = Visor::new([1920.0, 0.0, 3840.0, 1080.0], (1920.0, 0.0), 1.0);
        assert!(near(second.k(0.0 + 960.0), 1.0));
        assert_eq!(second.map(960.0, 540.0), (960.0, 540.0));
    }

    #[test]
    fn a_rect_near_the_centre_stays_a_rect() {
        let v = fhd();
        let r = scene::rect(900.0, 500.0, 100.0, 40.0, 3.0, 0xFF112233, 0xFFFFFFFF, 1.0);
        let out = warped(r.clone(), &v);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, 0);
        assert_eq!(out[0].h, r.h);
        let dy = v.dy(950.0, 520.0);
        assert!((f64::from(out[0].y - r.y) - dy).abs() < 1e-4);
    }

    #[test]
    fn a_wide_rect_at_the_left_edge_becomes_a_path_sloping_to_the_middle() {
        let v = fhd();
        let r = scene::rect(0.0, 100.0, 300.0, 40.0, 0.0, 0xFF112233, 0, 0.0);
        let out = warped(r, &v);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, 2);
        let figs = points(&out[0]);
        assert_eq!(figs.len(), 1);
        // clockwise from the top left: along the top edge, x grows and y
        // sinks toward the monitor's middle row
        let top: Vec<P> = figs[0]
            .iter()
            .copied()
            .take_while(|p| p.0 < 300.0)
            .collect();
        assert!(top.len() >= 75, "{}", top.len());
        assert!(top.windows(2).all(|w| w[1].1 >= w[0].1 - 1e-3));
        assert!((top[0].1 - v.map(0.0, 100.0).1).abs() < 1e-2);
        assert!(top[0].1 < 60.0 && top.last().unwrap().1 > 75.0);
        // the bottom right is where the map puts it
        let want = v.map(300.0, 140.0);
        assert!(
            figs[0]
                .iter()
                .any(|p| near(p.0, want.0) && (p.1 - want.1).abs() < 1e-2)
        );
    }

    #[test]
    fn a_stroke_is_a_ring_with_a_hole_and_comes_after_the_fill() {
        let v = fhd();
        let r = scene::rect(0.0, 100.0, 300.0, 40.0, 6.0, 0xFF112233, 0xFFFFFFFF, 2.0);
        let out = warped(r, &v);
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|p| p.kind == 2));
        assert_eq!(points(&out[0]).len(), 1);
        assert_eq!(points(&out[1]).len(), 2);
        assert_eq!(out[0].fill.to_argb_u8().red, 0x11);
        assert_eq!(out[1].fill.to_argb_u8().red, 0xFF);
        // the inner figure runs the other way round
        let area = |f: &[P]| {
            f.iter()
                .zip(f.iter().cycle().skip(1))
                .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
                .sum::<f64>()
        };
        let ring = points(&out[1]);
        assert!(area(&ring[0]) * area(&ring[1]) < 0.0);
    }

    #[test]
    fn a_text_at_the_edge_splits_into_runs_that_step_toward_the_middle() {
        for px in [1.0, 2.0] {
            let v = Visor::new([0.0, 0.0, 1920.0, 1080.0], (0.0, 0.0), px);
            let s = "ABCDEFGHIJKLMNOPQRST";
            let t = scene::text(
                20.0,
                100.0,
                120.0,
                16.0,
                s,
                0xFFFFFFFF,
                Font::new(12.0),
                false,
                1,
                0,
            );
            let out = warped(t.clone(), &v);
            assert!(out.len() > 4, "{}", out.len());
            let joined: String = out.iter().map(|p| p.text.as_str()).collect();
            assert_eq!(joined, s);
            let mut at = 0;
            for (i, p) in out.iter().enumerate() {
                assert_eq!(p.kind, 1);
                assert_eq!((p.align, p.wrap, p.lines), (0, false, 1));
                assert!((f64::from(p.x) - (20.0 + 6.0 * at as f64)).abs() < 1e-4);
                assert!(
                    (f64::from(p.w) - (6.0 * p.text.chars().count() as f64 + 1.0)).abs() < 1e-4
                );
                at += p.text.chars().count();
                // whole device pixels, each run lower than the one before
                let lift = f64::from(p.y - t.y);
                assert!((lift * px - (lift * px).round()).abs() < 1e-3, "{lift}");
                if i > 0 {
                    assert!(p.y > out[i - 1].y);
                }
            }
            assert!(out[0].y < t.y - 10.0);
        }
    }

    /// The cache gives what a fresh warp gives, and reuses a prim's pieces
    /// on the next call, under either of the last two visors: none bent
    /// again, which `piece` would be.
    #[test]
    fn the_warp_cache_reuses_unchanged_prims() {
        let v = fhd();
        let moved = Visor::new([0.0, 0.0, 1920.0, 1080.0], (0.0, 40.0), 1.0);
        let t = scene::text(
            40.0,
            40.0,
            200.0,
            20.0,
            "edge",
            0xFFFFFFFF,
            Font::new(16.0),
            false,
            0,
            1,
        );
        let r = scene::rect(40.0, 80.0, 200.0, 20.0, 4.0, 0xFF112233, 0, 0.0);
        let prims = vec![t, r];
        let fresh = warp(&prims, &v, &Fixed, &|_, _| false).prims;
        let mut cache = WarpCache::default();
        let first = warp_kept(&prims, &v, &Fixed, &|_, _| false, &mut cache).prims;
        let _ = warp_kept(&prims, &moved, &Fixed, &|_, _| false, &mut cache);
        let again = warp_kept(&prims, &v, &Fixed, &|_, _| false, &mut cache).prims;
        for out in [&first, &again] {
            assert_eq!(out.len(), fresh.len());
            assert!(out.iter().zip(&fresh).all(|(a, b)| scene::same(a, b)));
        }
        let kept = &cache.sets.iter().find(|(w, _)| *w == v).unwrap().1;
        assert_eq!(kept.values().map(Vec::len).sum::<usize>(), 2);
    }

    /// A text whose ink and opacity alone changed reuses its pieces, inked
    /// anew: what a fresh warp gives. A moved one is bent again.
    #[test]
    fn the_warp_cache_recolours_a_text() {
        let v = fhd();
        let t = |fill: u32, x: f64| {
            let mut p = scene::text(
                x,
                40.0,
                200.0,
                20.0,
                "edge",
                fill,
                Font::new(16.0),
                false,
                0,
                1,
            );
            p.opacity = if fill == 0xFFFFFFFF { 1.0 } else { 0.4 };
            p
        };
        let mut cache = WarpCache::default();
        let _ = warp_kept(
            &[t(0xFFFFFFFF, 40.0)],
            &v,
            &Fixed,
            &|_, _| false,
            &mut cache,
        );
        let dim = t(0x80FF0000, 40.0);
        let fresh = warp(std::slice::from_ref(&dim), &v, &Fixed, &|_, _| false).prims;
        let kept = warp_kept(&[dim], &v, &Fixed, &|_, _| false, &mut cache).prims;
        assert!(fresh.len() > 1, "bent into runs");
        assert_eq!(kept.len(), fresh.len());
        assert!(kept.iter().zip(&fresh).all(|(a, b)| scene::same(a, b)));
        let bucket = [(t(0xFFFFFFFF, 40.0), Vec::new())];
        assert!(recoloured(&bucket, &t(0x80FF0000, 41.0)).is_none());
    }

    /// `==` never holds for a prim, not even an empty one (slint::Image);
    /// scene::same does, and still tells a change.
    #[test]
    fn same_holds_where_eq_does_not() {
        let p = Prim::default();
        assert!(
            p != p.clone(),
            "if Slint's Image compares again, same can go"
        );
        assert!(scene::same(&p, &p.clone()));
        let mut q = p.clone();
        q.opacity = 0.5;
        assert!(!scene::same(&p, &q));
        q = p.clone();
        q.kind = 4;
        assert!(
            !scene::same(&q, &q.clone()),
            "an image's cell is never the same"
        );
    }

    #[test]
    fn a_text_at_the_centre_stays_one_prim() {
        let v = fhd();
        let t = scene::text(
            900.0,
            530.0,
            60.0,
            16.0,
            "centre",
            0xFFFFFFFF,
            Font::new(12.0),
            false,
            1,
            1,
        );
        let out = warped(t.clone(), &v);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].text, t.text);
        assert_eq!(out[0].align, 1);
        assert_eq!(out[0].w, t.w);
        // across the middle column, where it lifts alike either side
        let wide = scene::text(
            950.0,
            530.0,
            40.0,
            16.0,
            "midway",
            0xFFFFFFFF,
            Font::new(12.0),
            false,
            1,
            0,
        );
        assert_eq!(warped(wide, &v).len(), 1);
    }

    #[test]
    fn a_wrapped_or_cut_text_is_moved_whole() {
        let v = fhd();
        let wrapped = scene::text(
            20.0,
            100.0,
            60.0,
            48.0,
            "ABCDEFGHIJKLMNOPQRST",
            0xFFFFFFFF,
            Font::new(12.0),
            true,
            0,
            0,
        );
        let out = warped(wrapped.clone(), &v);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].text, wrapped.text);
        assert!(out[0].y < wrapped.y);
        // 20 letters are 120 wide, past this box
        let cut = scene::text(
            20.0,
            100.0,
            60.0,
            16.0,
            "ABCDEFGHIJKLMNOPQRST",
            0xFFFFFFFF,
            Font::new(12.0),
            false,
            1,
            0,
        );
        let out = warped(cut.clone(), &v);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].w, cut.w);
        assert!(out[0].y < cut.y);
    }

    #[test]
    fn a_path_has_its_points_mapped() {
        let v = fhd();
        let mut p = scene::path(
            &Shape::parse("M 0 0 L 100 0 L 100 50"),
            0,
            0xFFFFFFFF,
            2.0,
            false,
            false,
        )
        .unwrap();
        p.x += 10.0;
        p.y += 100.0;
        let out = warped(p.clone(), &v);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, 2);
        assert_eq!(
            (out[0].sw, out[0].join, out[0].stroke),
            (p.sw, p.join, p.stroke)
        );
        let was = points(&p);
        let now = points(&out[0]);
        assert_eq!(now.len(), 1);
        // the corners are among the mapped points
        for (x, y) in [was[0][0], was[0][1], was[0][2]] {
            let want = v.map(x, y);
            assert!(
                now[0]
                    .iter()
                    .any(|q| near(q.0, want.0) && (q.1 - want.1).abs() < 1e-2),
                "{want:?}"
            );
        }
        // an open figure stays open
        assert!(!out[0].cmds.contains('Z'));
        // the box holds the stroke
        assert!(f64::from(out[0].x) <= 10.0 - 1.0 && f64::from(out[0].w) >= 100.0);
    }

    #[test]
    fn a_hits_box_covers_the_warped_rect() {
        let v = fhd();
        let h = scene::hit("row", 0.0, 100.0, 300.0, 40.0, 4.0, scene::HAND, 0x20FFFFFF);
        let out = warped(h.clone(), &v);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, 3);
        assert_eq!((out[0].x, out[0].w), (h.x, h.w));
        assert_eq!(out[0].id, h.id);
        let (top, bottom) = (f64::from(out[0].y), f64::from(out[0].y + out[0].h));
        for (x, y) in [
            (0.0, 100.0),
            (300.0, 100.0),
            (0.0, 140.0),
            (300.0, 140.0),
            (150.0, 120.0),
        ] {
            let at = v.map(x, y).1;
            assert!(at >= top - 1e-4 && at <= bottom + 1e-4, "{at}");
        }
        assert!(bottom - top > 40.0);
        // across the middle column the box holds the bottom edge's far end
        let across = warp_rect(&v, [900.0, 400.0, 120.0, 300.0]);
        assert_eq!(across[0], 900.0);
        assert!(across[1] < 400.0 && across[1] + across[3] > 700.0);
    }

    #[test]
    fn what_is_kept_is_untouched_and_at_maps_the_indices() {
        let v = fhd();
        let img = scene::image(
            0.0,
            100.0,
            64.0,
            64.0,
            &slint::Image::default(),
            [0, 0, 8, 8],
        );
        let ring = scene::rect(0.0, 100.0, 300.0, 40.0, 0.0, 0xFF112233, 0xFFFFFFFF, 2.0);
        let t = scene::text(
            20.0,
            100.0,
            120.0,
            16.0,
            "ABCDEFGHIJKLMNOPQRST",
            0xFFFFFFFF,
            Font::new(12.0),
            false,
            1,
            0,
        );
        let prims = [ring, img.clone(), t];
        let out = warp(&prims, &v, &Fixed, &|_, p| p.kind == 4);
        assert_eq!(out.at[0], 0);
        assert_eq!(out.at[1], 2);
        assert_eq!(out.at[2], 3);
        assert_eq!(format!("{:?}", out.prims[out.at[1]]), format!("{img:?}"));
        assert!(out.prims.len() > 4);
        // not kept, an image is moved by the bend at its centre
        let moved = warp(&prims, &v, &Fixed, &|_, _| false);
        let at = moved.at[1];
        assert_eq!(moved.prims[at].kind, 4);
        assert!((f64::from(moved.prims[at].y) - (100.0 + v.dy(32.0, 132.0))).abs() < 1e-3);
        assert_eq!(moved.prims[at].h, img.h);
    }

    #[test]
    fn a_cut_follows_the_bend() {
        let v = fhd();
        let mut r = scene::rect(0.0, 100.0, 300.0, 40.0, 0.0, 0xFF112233, 0, 0.0);
        scene::cut(std::slice::from_mut(&mut r), (0.0, 90.0, 200.0, 60.0));
        let out = warped(r, &v);
        let (_, top, _, h) = v.warp_box(0.0, 90.0, 200.0, 60.0);
        assert!(out[0].boxed);
        assert!((f64::from(out[0].by) - top).abs() < 1e-3);
        assert!((f64::from(out[0].bh) - h).abs() < 1e-3);
        assert_eq!(out[0].bw, 200.0);
    }
}
