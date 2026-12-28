// The panel's vector art, as the WPF overlay draws it, number for number:
// the seven-segment clock (Get-ChatOverlaySegGeometry), a tile's mark
// (New-ChatOverlayTileMark), the action and notice glyphs
// (Get-ChatOverlayActionGlyph, New-ChatOverlayNoticeGlyph), the bar's
// buttons (New-ChatOverlayControls) and a queued tile's dashes. A shape is
// a list of absolute path commands in f64, written out as the SVG text a
// Slint Path's `commands` reads. Pure.

pub type P = (f64, f64);

/// A WPF Matrix: (x, y) to (a x + c y + e, b x + d y + f).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xf {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Xf {
    pub fn at(x: f64, y: f64) -> Xf {
        Xf {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: x,
            f: y,
        }
    }

    pub fn scale(s: f64, x: f64, y: f64) -> Xf {
        Xf {
            a: s,
            b: 0.0,
            c: 0.0,
            d: s,
            e: x,
            f: y,
        }
    }

    /// Turned `deg` clockwise about the origin, then moved to (x, y).
    pub fn turned(deg: f64, x: f64, y: f64) -> Xf {
        let (b, a) = deg.to_radians().sin_cos();
        Xf {
            a,
            b,
            c: -b,
            d: a,
            e: x,
            f: y,
        }
    }

    pub fn apply(&self, (x, y): P) -> P {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cmd {
    M(P),
    L(P),
    Q(P, P),
    A {
        r: P,
        rot: f64,
        large: bool,
        sweep: bool,
        to: P,
    },
    Z,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape(Vec<Cmd>);

impl Shape {
    /// The mini-language's absolute commands the overlay writes: M, L, H,
    /// V, Q, A and Z; a pair after M's first is a line, as in WPF.
    pub fn parse(d: &str) -> Shape {
        let mut out = Vec::new();
        let mut nums: Vec<f64> = Vec::new();
        let mut op = ' ';
        let mut at = (0.0, 0.0);
        let mut start = (0.0, 0.0);
        let flush =
            |op: char, nums: &mut Vec<f64>, out: &mut Vec<Cmd>, at: &mut P, start: &mut P| {
                let n = nums.len();
                let mut i = 0;
                let mut first = true;
                loop {
                    match op {
                        'M' | 'L' if i + 2 <= n => {
                            let p = (nums[i], nums[i + 1]);
                            out.push(if op == 'M' && first {
                                Cmd::M(p)
                            } else {
                                Cmd::L(p)
                            });
                            if op == 'M' && first {
                                *start = p;
                            }
                            *at = p;
                            i += 2;
                        }
                        'H' if i < n => {
                            *at = (nums[i], at.1);
                            out.push(Cmd::L(*at));
                            i += 1;
                        }
                        'V' if i < n => {
                            *at = (at.0, nums[i]);
                            out.push(Cmd::L(*at));
                            i += 1;
                        }
                        'Q' if i + 4 <= n => {
                            *at = (nums[i + 2], nums[i + 3]);
                            out.push(Cmd::Q((nums[i], nums[i + 1]), *at));
                            i += 4;
                        }
                        'A' if i + 7 <= n => {
                            *at = (nums[i + 5], nums[i + 6]);
                            out.push(Cmd::A {
                                r: (nums[i], nums[i + 1]),
                                rot: nums[i + 2],
                                large: nums[i + 3] != 0.0,
                                sweep: nums[i + 4] != 0.0,
                                to: *at,
                            });
                            i += 7;
                        }
                        'Z' if first => {
                            out.push(Cmd::Z);
                            *at = *start;
                        }
                        _ => break,
                    }
                    first = false;
                }
                nums.clear();
            };
        let mut word = String::new();
        let take = |word: &mut String, nums: &mut Vec<f64>| {
            if !word.is_empty() {
                nums.push(word.parse().expect("a number in a path"));
                word.clear();
            }
        };
        for ch in d.chars() {
            if ch.is_ascii_alphabetic() && ch != 'e' && ch != 'E' {
                take(&mut word, &mut nums);
                flush(op, &mut nums, &mut out, &mut at, &mut start);
                op = ch;
            } else if ch == ',' || ch.is_whitespace() {
                take(&mut word, &mut nums);
            } else if ch == '-' && !word.is_empty() && !word.ends_with(['e', 'E']) {
                take(&mut word, &mut nums);
                word.push(ch);
            } else {
                word.push(ch);
            }
        }
        take(&mut word, &mut nums);
        flush(op, &mut nums, &mut out, &mut at, &mut start);
        Shape(out)
    }

    /// WPF's EllipseGeometry, round: two half arcs from its right.
    pub fn circle(cx: f64, cy: f64, r: f64) -> Shape {
        let arc = |to| Cmd::A {
            r: (r, r),
            rot: 0.0,
            large: false,
            sweep: true,
            to,
        };
        Shape(vec![
            Cmd::M((cx + r, cy)),
            arc((cx - r, cy)),
            arc((cx + r, cy)),
            Cmd::Z,
        ])
    }

    /// A rounded rectangle from (x + r, y), clockwise.
    pub fn rrect(x: f64, y: f64, w: f64, h: f64, r: f64) -> Shape {
        let arc = |to| Cmd::A {
            r: (r, r),
            rot: 0.0,
            large: false,
            sweep: true,
            to,
        };
        let mut c = vec![Cmd::M((x + r, y)), Cmd::L((x + w - r, y))];
        if r > 0.0 {
            c.push(arc((x + w, y + r)));
        }
        c.push(Cmd::L((x + w, y + h - r)));
        if r > 0.0 {
            c.push(arc((x + w - r, y + h)));
        }
        c.push(Cmd::L((x + r, y + h)));
        if r > 0.0 {
            c.push(arc((x, y + h - r)));
        }
        c.push(Cmd::L((x, y + r)));
        if r > 0.0 {
            c.push(arc((x + r, y)));
        }
        c.push(Cmd::Z);
        Shape(c)
    }

    /// A buffering wheel: three quarters of a circle round (cx, cy), open,
    /// its head `turn` (0 to 1) of the way round clockwise from the top.
    /// Drawn once a frame with `turn` moving, it spins.
    pub fn spinner(cx: f64, cy: f64, r: f64, turn: f64) -> Shape {
        let at = |a: f64| (cx + r * a.cos(), cy + r * a.sin());
        let head = turn * std::f64::consts::TAU - std::f64::consts::FRAC_PI_2;
        let tail = head - 1.5 * std::f64::consts::PI;
        Shape(vec![
            Cmd::M(at(tail)),
            Cmd::A {
                r: (r, r),
                rot: 0.0,
                large: true,
                sweep: true,
                to: at(head),
            },
        ])
    }

    /// A closed polygon through `points`.
    pub fn poly(points: &[P]) -> Shape {
        let mut c = vec![Cmd::M(points[0])];
        c.extend(points[1..].iter().map(|&p| Cmd::L(p)));
        c.push(Cmd::Z);
        Shape(c)
    }

    /// A shape through each figure's points: closed with a Z where it
    /// says so, a figure of no points left out.
    pub fn from_figures(figures: &[(Vec<P>, bool)]) -> Shape {
        let mut c = Vec::new();
        for (pts, closed) in figures {
            let Some((&first, rest)) = pts.split_first() else {
                continue;
            };
            c.push(Cmd::M(first));
            c.extend(rest.iter().map(|&p| Cmd::L(p)));
            if *closed {
                c.push(Cmd::Z);
            }
        }
        Shape(c)
    }

    pub fn and(mut self, other: Shape) -> Shape {
        self.0.extend(other.0);
        self
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The shape through `t`: a uniform scale, a turn and a move, as the
    /// overlay's transforms are, so an arc stays an arc.
    pub fn xf(&self, t: Xf) -> Shape {
        let s = (t.a * t.d - t.b * t.c).abs().sqrt();
        let turn = t.b.atan2(t.a).to_degrees();
        Shape(
            self.0
                .iter()
                .map(|c| match *c {
                    Cmd::M(p) => Cmd::M(t.apply(p)),
                    Cmd::L(p) => Cmd::L(t.apply(p)),
                    Cmd::Q(c, p) => Cmd::Q(t.apply(c), t.apply(p)),
                    Cmd::A {
                        r,
                        rot,
                        large,
                        sweep,
                        to,
                    } => Cmd::A {
                        r: (r.0 * s, r.1 * s),
                        rot: rot + turn,
                        large,
                        sweep,
                        to: t.apply(to),
                    },
                    Cmd::Z => Cmd::Z,
                })
                .collect(),
        )
    }

    /// As SVG path text, for a Slint Path's `commands`.
    pub fn svg(&self) -> String {
        let mut s = String::new();
        let pt = |s: &mut String, (x, y): P| {
            s.push_str(&num(x));
            s.push(' ');
            s.push_str(&num(y));
        };
        for c in &self.0 {
            if !s.is_empty() {
                s.push(' ');
            }
            match *c {
                Cmd::M(p) => {
                    s.push_str("M ");
                    pt(&mut s, p);
                }
                Cmd::L(p) => {
                    s.push_str("L ");
                    pt(&mut s, p);
                }
                Cmd::Q(c, p) => {
                    s.push_str("Q ");
                    pt(&mut s, c);
                    s.push(' ');
                    pt(&mut s, p);
                }
                Cmd::A {
                    r,
                    rot,
                    large,
                    sweep,
                    to,
                } => {
                    s.push_str("A ");
                    pt(&mut s, r);
                    s.push(' ');
                    s.push_str(&num(rot));
                    s.push_str(if large { " 1" } else { " 0" });
                    s.push_str(if sweep { " 1 " } else { " 0 " });
                    pt(&mut s, to);
                }
                Cmd::Z => s.push('Z'),
            }
        }
        s
    }

    /// Each figure as points, curves cut into short lines, and whether it
    /// closes.
    fn flat(&self) -> Vec<(Vec<P>, bool)> {
        self.figures(32, 1.0)
    }

    /// As `flat`, a curve cut coarser or finer: a Q into `q_steps` lines, an
    /// arc into lines no more than `arc_deg` degrees apart.
    pub fn figures(&self, q_steps: usize, arc_deg: f64) -> Vec<(Vec<P>, bool)> {
        let mut out: Vec<(Vec<P>, bool)> = Vec::new();
        let mut at = (0.0, 0.0);
        for c in &self.0 {
            match *c {
                Cmd::M(p) => {
                    out.push((vec![p], false));
                    at = p;
                }
                Cmd::L(p) => {
                    push(&mut out, at, p);
                    at = p;
                }
                Cmd::Q(c, p) => {
                    for i in 1..=q_steps {
                        let t = i as f64 / q_steps as f64;
                        let u = 1.0 - t;
                        let q = (
                            u * u * at.0 + 2.0 * u * t * c.0 + t * t * p.0,
                            u * u * at.1 + 2.0 * u * t * c.1 + t * t * p.1,
                        );
                        push(&mut out, at, q);
                    }
                    at = p;
                }
                Cmd::A {
                    r,
                    rot,
                    large,
                    sweep,
                    to,
                } => {
                    for q in arc_points(at, r, rot, large, sweep, to, arc_deg) {
                        push(&mut out, at, q);
                    }
                    at = to;
                }
                Cmd::Z => {
                    if let Some(last) = out.last_mut() {
                        last.1 = true;
                        at = last.0[0];
                    }
                }
            }
        }
        out
    }

    /// The geometry's bounds, (left, top, right, bottom).
    pub fn bounds(&self) -> Option<(f64, f64, f64, f64)> {
        let mut b: Option<(f64, f64, f64, f64)> = None;
        for (pts, _) in self.flat() {
            for &(x, y) in &pts {
                b = Some(match b {
                    None => (x, y, x, y),
                    Some((l, t, r, bt)) => (l.min(x), t.min(y), r.max(x), bt.max(y)),
                });
            }
        }
        b
    }

    /// The stroke's bounds: the geometry's out by half the width - round
    /// caps and joins reach exactly that - and, for miter joins, each
    /// corner's tip within WPF's limit of 10.
    pub fn reach(&self, width: f64, miter: bool) -> Option<(f64, f64, f64, f64)> {
        let half = width / 2.0;
        let (mut l, mut t, mut r, mut b) = self.bounds()?;
        (l, t, r, b) = (l - half, t - half, r + half, b + half);
        if miter {
            for (pts, closed) in self.flat() {
                let n = pts.len();
                for i in 0..n {
                    let (prev, next) = match (i, closed) {
                        (0, false) => continue,
                        (_, false) if i == n - 1 => continue,
                        (0, true) => (pts[n - 1], pts[1 % n]),
                        _ => (pts[i - 1], pts[(i + 1) % n]),
                    };
                    if let Some((x, y)) = miter_tip(prev, pts[i], next, half) {
                        (l, t, r, b) = (l.min(x), t.min(y), r.max(x), b.max(y));
                    }
                }
            }
        }
        Some((l, t, r, b))
    }

    /// WPF's natural size for a Path of this shape with Stretch none: its
    /// stroke's right and bottom, the origin taken in.
    pub fn natural(&self, width: f64, miter: bool) -> (f64, f64) {
        self.reach(width, miter)
            .map_or((0.0, 0.0), |(_, _, r, b)| (r.max(0.0), b.max(0.0)))
    }

    /// Where a Path of this shape sits centred in a box, as WPF centres it.
    pub fn centred(&self, width: f64, miter: bool, w: f64, h: f64) -> Xf {
        let (nw, nh) = self.natural(width, miter);
        Xf::at((w - nw) / 2.0, (h - nh) / 2.0)
    }
}

fn push(out: &mut Vec<(Vec<P>, bool)>, at: P, p: P) {
    if out.is_empty() {
        out.push((vec![at], false));
    }
    out.last_mut().unwrap().0.push(p);
}

/// The tip of a miter join at `at`, if within the limit of 10.
fn miter_tip(prev: P, at: P, next: P, half: f64) -> Option<P> {
    let unit = |(x, y): P| {
        let l = (x * x + y * y).sqrt();
        (l > 1e-9).then(|| (x / l, y / l))
    };
    let u = unit((prev.0 - at.0, prev.1 - at.1))?;
    let v = unit((next.0 - at.0, next.1 - at.1))?;
    let cos = (u.0 * v.0 + u.1 * v.1).clamp(-1.0, 1.0);
    let sin_half = ((1.0 - cos) / 2.0).sqrt();
    if sin_half < 0.1 || sin_half > 0.9999 {
        return None;
    }
    let out = unit((-(u.0 + v.0), -(u.1 + v.1)))?;
    let len = half / sin_half;
    Some((at.0 + out.0 * len, at.1 + out.1 * len))
}

/// An SVG arc from `from` as points, no more than `step` degrees apart; a
/// radius too short is grown as SVG grows it.
fn arc_points(from: P, r: P, rot: f64, large: bool, sweep: bool, to: P, step: f64) -> Vec<P> {
    let (mut rx, mut ry) = (r.0.abs(), r.1.abs());
    if rx < 1e-9 || ry < 1e-9 || from == to {
        return vec![to];
    }
    let (sin, cos) = rot.to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x1, y1) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let grow = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if grow > 1.0 {
        rx *= grow.sqrt();
        ry *= grow.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut k = (num / den).max(0.0).sqrt();
    if large == sweep {
        k = -k;
    }
    let (cx1, cy1) = (k * rx * y1 / ry, -k * ry * x1 / rx);
    let (cx, cy) = (
        cos * cx1 - sin * cy1 + (from.0 + to.0) / 2.0,
        sin * cx1 + cos * cy1 + (from.1 + to.1) / 2.0,
    );
    let angle = |ux: f64, uy: f64| uy.atan2(ux);
    let a0 = angle((x1 - cx1) / rx, (y1 - cy1) / ry);
    let a1 = angle((-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let mut da = a1 - a0;
    let tau = std::f64::consts::TAU;
    if sweep && da < 0.0 {
        da += tau;
    } else if !sweep && da > 0.0 {
        da -= tau;
    }
    let steps = ((da.abs().to_degrees() / step).ceil() as usize).max(1);
    (1..=steps)
        .map(|i| {
            if i == steps {
                return to;
            }
            let a = a0 + da * i as f64 / steps as f64;
            let (ex, ey) = (rx * a.cos(), ry * a.sin());
            (cos * ex - sin * ey + cx, sin * ex + cos * ey + cy)
        })
        .collect()
}

/// A number as short as it reads: four places at most, no trailing zeros.
pub fn num(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() {
        "0".into()
    } else {
        s.into()
    }
}

/// A rounded rectangle's outline from (x + r, y), clockwise, as dashes:
/// `on` drawn, `off` skipped, from its start - WPF's StrokeDashArray on a
/// Rectangle, there in multiples of the stroke. Each dash an open figure,
/// for flat caps.
pub fn dashed_rrect(x: f64, y: f64, w: f64, h: f64, r: f64, on: f64, off: f64) -> Shape {
    use std::f64::consts::FRAC_PI_2;
    enum Piece {
        Line(P, P),
        Arc(P, f64),
    }
    let (l, t, rt, b) = (x, y, x + w, y + h);
    let pieces = [
        Piece::Line((l + r, t), (rt - r, t)),
        Piece::Arc((rt - r, t + r), -FRAC_PI_2),
        Piece::Line((rt, t + r), (rt, b - r)),
        Piece::Arc((rt - r, b - r), 0.0),
        Piece::Line((rt - r, b), (l + r, b)),
        Piece::Arc((l + r, b - r), FRAC_PI_2),
        Piece::Line((l, b - r), (l, t + r)),
        Piece::Arc((l + r, t + r), 2.0 * FRAC_PI_2),
    ];
    let length = |p: &Piece| match *p {
        Piece::Line(a, b) => ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt(),
        Piece::Arc(..) => r * FRAC_PI_2,
    };
    let point = |p: &Piece, s: f64| match *p {
        Piece::Line(a, b) => {
            let k = s / length(p).max(1e-9);
            (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
        }
        Piece::Arc(c, a0) => {
            let a = a0 + s / r;
            (c.0 + r * a.cos(), c.1 + r * a.sin())
        }
    };
    let total: f64 = pieces.iter().map(length).sum();
    let mut out = Vec::new();
    let mut s0 = 0.0;
    while s0 < total {
        let s1 = (s0 + on).min(total);
        // the dash from s0 to s1, piece by piece
        let mut base = 0.0;
        let mut first = true;
        for p in &pieces {
            let len = length(p);
            let (a, b) = (s0.max(base), s1.min(base + len));
            if b > a {
                if first {
                    out.push(Cmd::M(point(p, a - base)));
                    first = false;
                }
                let to = point(p, b - base);
                out.push(match p {
                    Piece::Line(..) => Cmd::L(to),
                    Piece::Arc(..) => Cmd::A {
                        r: (r, r),
                        rot: 0.0,
                        large: false,
                        sweep: true,
                        to,
                    },
                });
            }
            base += len;
        }
        s0 += on + off;
    }
    Shape(out)
}

// ---- the seven-segment clock (Get-ChatOverlaySegPoints, -SegGeometry)

pub const SEG_TALL: f64 = 26.0;
const SEG_WD: f64 = 13.0;
const SEG_TH: f64 = 3.2;

/// A row clock's cells' left edges, and its width and height.
pub struct SegDims {
    pub xs: [f64; 5],
    pub width: f64,
    pub height: f64,
    tan: f64,
    slant: f64,
    sep_w: f64,
}

pub fn seg_dims() -> SegDims {
    let cg = f64::max(1.2, SEG_WD * 0.2);
    let sep_w = SEG_WD * 0.66;
    let tan = (7.0 * std::f64::consts::PI / 180.0).tan();
    let slant = tan * SEG_TALL;
    let mut xs = [0.0; 5];
    let mut x = 0.0;
    for (i, slot) in xs.iter_mut().enumerate() {
        *slot = x;
        x += if i == 2 { sep_w } else { SEG_WD } + cg;
    }
    SegDims {
        xs,
        width: x - cg + slant + 1.0,
        height: SEG_TALL + 1.0,
        tan,
        slant,
        sep_w,
    }
}

/// One cell's segments a to g, each a hexagon's corners, upright.
fn seg_points(x: f64, y: f64, w: f64, tall: f64, t: f64) -> [[P; 6]; 7] {
    let h = t / 2.0;
    let g = f64::max(0.4, t * 0.18);
    let m = y + tall / 2.0;
    let hz = |x0: f64, x1: f64, yy: f64| {
        [
            (x0, yy),
            (x0 + h, yy - h),
            (x1 - h, yy - h),
            (x1, yy),
            (x1 - h, yy + h),
            (x0 + h, yy + h),
        ]
    };
    let vt = |y0: f64, y1: f64, xx: f64| {
        [
            (xx, y0),
            (xx + h, y0 + h),
            (xx + h, y1 - h),
            (xx, y1),
            (xx - h, y1 - h),
            (xx - h, y0 + h),
        ]
    };
    let (l, r, tp, b) = (x + h, x + w - h, y + h, y + tall - h);
    [
        hz(l + g, r - g, tp),
        vt(tp + g, m - g, r),
        vt(m + g, b - g, r),
        hz(l + g, r - g, b),
        vt(m + g, b - g, l),
        vt(tp + g, m - g, l),
        hz(l + g, r - g, m),
    ]
}

fn seg_lit(ch: char) -> &'static str {
    match ch {
        '0' => "abcdef",
        '1' => "bc",
        '2' => "abdeg",
        '3' => "abcdg",
        '4' => "bcfg",
        '5' => "acdfg",
        '6' => "acdefg",
        '7' => "abc",
        '8' => "abcdefg",
        '9' => "abcdfg",
        '-' => "g",
        _ => "",
    }
}

impl SegDims {
    /// Polygons slanted 7 degrees, half a unit in from the top left.
    fn slanted(&self, polys: &[[P; 6]], dx: f64) -> Shape {
        let mut s = Shape::default();
        for poly in polys {
            let pts: Vec<P> = poly
                .iter()
                .map(|&(x, y)| (dx + x - self.tan * y + self.slant + 0.5, y + 0.5))
                .collect();
            s = s.and(Shape::poly(&pts));
        }
        s
    }

    fn picked(cell: &[[P; 6]; 7], on: &str) -> Vec<[P; 6]> {
        on.bytes().map(|b| cell[(b - b'a') as usize]).collect()
    }

    /// Every digit's unlit segments, cells 0, 1, 3 and 4.
    pub fn ghost(&self) -> Shape {
        let mut s = Shape::default();
        for i in [0, 1, 3, 4] {
            let cell = seg_points(self.xs[i], 0.0, SEG_WD, SEG_TALL, SEG_TH);
            s = s.and(self.slanted(&Self::picked(&cell, "abcdefg"), 0.0));
        }
        s
    }

    /// What five characters light (Format-ChatOverlayRowClock's text): a
    /// digit or minus in cells 0, 1, 3 and 4, a colon or a small h or d in
    /// the separator's.
    pub fn lit(&self, text: &str) -> Shape {
        let chars: Vec<char> = text.chars().collect();
        let mut s = Shape::default();
        for (i, &dx) in self.xs.iter().enumerate() {
            let ch = chars.get(i).copied().unwrap_or(' ');
            if i != 2 {
                let cell = seg_points(0.0, 0.0, SEG_WD, SEG_TALL, SEG_TH);
                s = s.and(self.slanted(&Self::picked(&cell, seg_lit(ch)), dx));
                continue;
            }
            let small = seg_points(
                0.0,
                SEG_TALL * 0.38,
                self.sep_w,
                SEG_TALL * 0.62,
                SEG_TH * 0.7,
            );
            match ch.to_ascii_lowercase() {
                ':' => {
                    let a = SEG_TH * 0.95 / 2.0;
                    for cy in [SEG_TALL * 0.31, SEG_TALL * 0.71] {
                        let cx = self.sep_w / 2.0;
                        let sq = [
                            (cx - a, cy - a),
                            (cx + a, cy - a),
                            (cx + a, cy + a),
                            (cx - a, cy + a),
                        ];
                        let pts: Vec<P> = sq
                            .iter()
                            .map(|&(x, y)| (dx + x - self.tan * y + self.slant + 0.5, y + 0.5))
                            .collect();
                        s = s.and(Shape::poly(&pts));
                    }
                }
                'h' => s = s.and(self.slanted(&Self::picked(&small, "cefg"), dx)),
                'd' => s = s.and(self.slanted(&Self::picked(&small, "bcdeg"), dx)),
                _ => {}
            }
        }
        s
    }
}

// ---- a tile's mark (New-ChatOverlayTileMark), on its 16 x 14 box

/// The mark's stroke: 1.3 on its 14 x 12 grid, scaled into 16 x 14.
pub const MARK_STROKE: f64 = 1.3 * 16.0 / 14.0;

/// The mark's lines, and the part both stroked and filled (a play
/// triangle), in the 16 x 14 box. `mark`: tile_mark's word.
pub fn tile_mark(mark: &str, runs: bool) -> (Shape, Option<Shape>) {
    let s = 16.0 / 14.0;
    let m = Xf::scale(s, (16.0 - 14.0 * s) / 2.0, (14.0 - 12.0 * s) / 2.0);
    let mut line = if mark == "none" {
        Shape::circle(7.0, 6.0, 4.6)
    } else {
        Shape::rrect(0.75, 0.75, 12.5, 10.5, 2.0)
    };
    match mark {
        "vscode" => line = line.and(Shape::parse("M0.9,3.7 H13.1")),
        "terminal" => line = line.and(Shape::parse("M3.3,3.9 L5.4,6 L3.3,8.1 M7.2,8.3 H10.8")),
        _ => {}
    }
    let fill = match (mark, runs) {
        ("run", _) => Some(Shape::parse("M5.2,3.3 L9.6,6 L5.2,8.7 Z")),
        ("none", true) => Some(Shape::parse("M5.9,4.1 L8.9,6 L5.9,7.9 Z")),
        _ => None,
    };
    (line.xf(m), fill.map(|f| f.xf(m)))
}

// ---- a VS Code task's mark, a spanner: no window's frame round it, as a
// task is neither a chat's window nor its terminal

/// The panel's: solid, slanted, its jaw at the top right, in the marks' 16
/// x 14 box; and the stroke that rounds its corners.
pub fn spanner() -> (Shape, f64) {
    let s = 16.0 / 14.0;
    let shape = Shape::parse(
        "M-1.2,-3.18 A3.4,3.4 0 0 0 -1.15,3.2 V8 A1.15,1.15 0 0 0 1.15,8 V3.2 A3.4,3.4 0 0 0 1.2,-3.18 V-.3 L0,.5 L-1.2,-.3 Z",
    )
    .xf(Xf::turned(45.0, 8.7, 4.3))
    .xf(Xf::scale(s, 0.0, (14.0 - 12.0 * s) / 2.0));
    (shape, 0.5 * s)
}

/// Character view's, the game's Technical Ability icon: a hexagon's outline
/// and the upright solid spanner in it, in a square of `size` at (x, y);
/// and the outline's stroke.
pub fn spanner_badge(size: f64, x: f64, y: f64) -> (Shape, Shape, f64) {
    let k = size / 12.0;
    let at = Xf::scale(k, x - k, y);
    (
        Shape::parse("M7,.7 L12.2,3.4 V8.6 L7,11.3 L1.8,8.6 V3.4 Z").xf(at),
        Shape::parse("M3.9,3.9 L5.3,3.1 V5 L7,6.2 L8.7,5 V3.1 L10.1,3.9 V6.3 L8.2,7.9 V10 L7,10.7 L5.8,10 V7.9 L3.9,6.3 Z").xf(at),
        1.1 * k,
    )
}

// ---- a notice marker's glyph (New-ChatOverlayNoticeGlyph), 12 x 12

pub const NOTICE_STROKE: f64 = 1.3;

pub fn notice_glyph(tone: &str) -> Shape {
    Shape::parse(match tone {
        "error" => "M6,1 A5,5 0 1 1 5.99,1 Z M4.2,4.2 L7.8,7.8 M7.8,4.2 L4.2,7.8",
        "dim" | "faint" => "M6,1 A5,5 0 1 1 5.99,1 Z M6,5.4 V8.6 M6,3.5 V3.6",
        _ => "M6,1.2 L11.2,10.6 H0.8 Z M6,4.6 V7.1 M6,8.8 V8.9",
    })
}

// ---- the bin (a slot swiped away in Panel view), drawn in 10 x 10

/// The bin's strokes, Gmail's delete bin: the lid, its handle, a
/// straight-sided can with rounded feet and two slats. They span x 1.5 to
/// 8.5, y 1.25 to 9.5 of the 10 x 10 box.
pub fn bin_glyph() -> Shape {
    Shape::parse(
        "M1.5,2.5 H8.5 M3.75,2.5 V1.25 H6.25 V2.5 M2.5,2.5 V8.5 Q2.5,9.5 3.5,9.5 H6.5 Q7.5,9.5 7.5,8.5 V2.5 M4.25,4.5 V7.5 M5.75,4.5 V7.5",
    )
}

// The next three, and the plus, are the `Icons` literals of kit/widgets.slint,
// which copy their svg(); only the tests that hold the copies to them build
// the link and the QR mark.

/// One chain link: a stadium (a rounded bar) outlined round the centre line
/// `a` to `b`, `r` from it each side.
#[cfg(test)]
fn link(a: P, b: P, r: f64) -> Shape {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy);
    let (nx, ny) = (-dy / len * r, dx / len * r);
    let cap = |to: P| Cmd::A {
        r: (r, r),
        rot: 0.0,
        large: false,
        sweep: false,
        to,
    };
    Shape(vec![
        Cmd::M((a.0 + nx, a.1 + ny)),
        Cmd::L((b.0 + nx, b.1 + ny)),
        cap((b.0 - nx, b.1 - ny)),
        Cmd::L((a.0 - nx, a.1 - ny)),
        cap((a.0 + nx, a.1 + ny)),
        Cmd::Z,
    ])
}

/// Pair phone's chain link, strokes only in the 10 x 10 box: two rounded
/// links on the rising diagonal, their ends through each other.
#[cfg(test)]
pub fn pair_glyph() -> Shape {
    link((2.4, 7.6), (4.6, 5.4), 1.7).and(link((5.4, 4.6), (7.6, 2.4), 1.7))
}

/// QR code's mark, strokes only in the 10 x 10 box: a finder square with a
/// dot in it at the top left, top right and bottom left, and three small
/// marks where the fourth corner's data would be.
#[cfg(test)]
pub fn qr_glyph() -> Shape {
    let finder = |x: f64, y: f64| {
        Shape::parse(&format!(
            "M{x},{y} H{x2} V{y2} H{x} Z M{cx},{cy} H{cx2}",
            x2 = x + 3.6,
            y2 = y + 3.6,
            cx = x + 1.5,
            cy = y + 1.8,
            cx2 = x + 2.1
        ))
    };
    finder(0.7, 0.7)
        .and(finder(5.7, 0.7))
        .and(finder(0.7, 5.7))
        .and(Shape::parse("M5.8,6 H6.9 M8.6,7 H9.2 M6.3,8.9 H9.2"))
}

/// The plus of the Phone alerts page's add button (a threshold box more),
/// strokes in the 10 x 10 box.
pub fn plus_glyph() -> Shape {
    Shape::parse("M5,1.5 V8.5 M1.5,5 H8.5")
}

/// The row menu's three dots, iOS's "More": filled discs side by side in
/// the 10 x 10 box.
pub fn dots_glyph() -> Shape {
    Shape::circle(2.0, 5.0, 1.1)
        .and(Shape::circle(5.0, 5.0, 1.1))
        .and(Shape::circle(8.0, 5.0, 1.1))
}

/// The bar's grip: six filled dots, two across and three down, in the
/// 10 x 10 box.
pub fn grip_glyph() -> Shape {
    let mut s = Shape::circle(3.0, 1.5, 1.0);
    for (x, y) in [(7.0, 1.5), (3.0, 5.0), (7.0, 5.0), (3.0, 8.5), (7.0, 8.5)] {
        s = s.and(Shape::circle(x, y, 1.0));
    }
    s
}

// ---- the marks that stand for words, each in a 10 x 10 box: strokes only,
// round caps, readable at 11 px. The `Icons` global of kit/widgets.slint has
// the same strings, for the windows Slint draws; a test holds them equal, so
// a mark looks the same on the panel and in a window.

/// A mark's stroke, the mark drawn 11 to 14 units big.
pub const ICON_STROKE: f64 = 1.2;

/// Every name `mark` draws, as the tests walk them.
#[cfg(test)]
pub const MARKS: [&str; 36] = [
    "branch",
    "detached",
    "context",
    "compact",
    "waiting",
    "cut",
    "unread",
    "run",
    "hold",
    "queued",
    "done",
    "failed",
    "again",
    "chip",
    "clip",
    "shield",
    "keyboard",
    "moon",
    "wifi",
    "bluetooth",
    "usb",
    "tap",
    "battery",
    "box",
    "page",
    "monitor",
    "arrow",
    "bin",
    "plus",
    "folder",
    "refresh",
    "search",
    "info",
    "open",
    "edit",
    "cross",
];

/// The mark `name`, in the 10 x 10 box; a name that is none draws the refresh
/// turn, as `Icons.named` does.
pub fn mark(name: &str) -> Shape {
    Shape::parse(match name {
        "bin" => return bin_glyph(),
        "plus" => return plus_glyph(),
        // marks:begin
        // two commits on a line, a third joining it
        "branch" => {
            "M 3.9 2.2 A 1.3 1.3 0 1 1 1.3 2.2 A 1.3 1.3 0 1 1 3.9 2.2 Z M 3.9 7.8 A 1.3 1.3 0 1 1 1.3 7.8 A 1.3 1.3 0 1 1 3.9 7.8 Z M 8.7 2.9 A 1.3 1.3 0 1 1 6.1 2.9 A 1.3 1.3 0 1 1 8.7 2.9 Z M 2.6 3.5 L 2.6 6.5 M 7.4 4.2 Q 7.4 6.3 2.9 6.4"
        }
        // one commit on no branch
        "detached" => "M 7 5 A 2 2 0 1 1 3 5 A 2 2 0 1 1 7 5 Z M 5 0.8 L 5 3 M 5 7 L 5 9.2",
        // three lines, the last short
        "context" => "M 1.2 2.2 L 8.8 2.2 M 1.2 5 L 8.8 5 M 1.2 7.8 L 5.8 7.8",
        // two arrows squeezing a line
        "compact" => {
            "M 1.4 5 L 8.6 5 M 5 0.7 L 5 3.2 M 3.2 1.6 L 5 3.3 L 6.8 1.6 M 5 9.3 L 5 6.8 M 3.2 8.4 L 5 6.7 L 6.8 8.4"
        }
        // a speech box
        "waiting" => "M 1 1.5 L 9 1.5 L 9 7 L 4.8 7 L 2.4 9.2 L 2.4 7 L 1 7 Z",
        // a ring with a slash
        "cut" => "M 8.9 5 A 3.9 3.9 0 1 1 1.1 5 A 3.9 3.9 0 1 1 8.9 5 Z M 2.25 7.75 L 7.75 2.25",
        // a filled disc, its rings close enough to leave no gap
        "unread" => {
            "M 7.4 5 A 2.4 2.4 0 1 1 2.6 5 A 2.4 2.4 0 1 1 7.4 5 Z M 6.6 5 A 1.6 1.6 0 1 1 3.4 5 A 1.6 1.6 0 1 1 6.6 5 Z M 5.8 5 A 0.8 0.8 0 1 1 4.2 5 A 0.8 0.8 0 1 1 5.8 5 Z M 5 5 L 5.1 5"
        }
        // a play triangle
        "run" => "M 2.5 1.4 L 8.6 5 L 2.5 8.6 Z",
        // an hourglass
        "hold" => {
            "M 2 1 L 8 1 M 2 9 L 8 9 M 2.8 1 Q 2.8 3.2 5 5 Q 7.2 6.8 7.2 9 M 7.2 1 Q 7.2 3.2 5 5 Q 2.8 6.8 2.8 9"
        }
        // a clock
        "queued" => "M 8.9 5 A 3.9 3.9 0 1 1 1.1 5 A 3.9 3.9 0 1 1 8.9 5 Z M 5 2.8 L 5 5 L 6.8 6.1",
        // a tick
        "done" => "M 1.4 5.4 L 3.9 7.9 L 8.6 2.4",
        // a processor and its pins: the model
        "chip" => {
            "M 2.4 2.4 L 7.6 2.4 L 7.6 7.6 L 2.4 7.6 Z M 3.8 0.7 L 3.8 2.4 M 6.2 0.7 L 6.2 2.4 M 3.8 7.6 L 3.8 9.3 M 6.2 7.6 L 6.2 9.3 M 0.7 3.8 L 2.4 3.8 M 0.7 6.2 L 2.4 6.2 M 7.6 3.8 L 9.3 3.8 M 7.6 6.2 L 9.3 6.2"
        }
        // a paperclip, leaning: files
        "clip" => {
            "M 8.12 5.57 L 5.95 7.74 A 2.61 2.61 0 0 1 2.26 4.05 L 4.55 1.75 A 1.8 1.8 0 0 1 7.1 4.3 L 4.87 6.53 A 0.9 0.9 0 0 1 3.6 5.25 L 5.57 3.28"
        }
        // a shield: the mode, its permissions
        "shield" => "M 5 0.8 L 8.6 2.1 L 8.6 4.8 Q 8.6 7.7 5 9.2 Q 1.4 7.7 1.4 4.8 L 1.4 2.1 Z",
        // a keyboard: keys and a space bar
        "keyboard" => {
            "M 0.7 2.2 L 9.3 2.2 L 9.3 7.8 L 0.7 7.8 Z M 2.6 4 L 2.7 4 M 4.2 4 L 4.3 4 M 5.8 4 L 5.9 4 M 7.4 4 L 7.5 4 M 3 6 L 7 6"
        }
        // a crescent: the folded panel's idle chats
        "moon" => "M 5.8 1 A 4.1 4.1 0 1 0 9 6.6 A 3.4 3.4 0 0 1 5.8 1 Z",
        // two arcs over a dot
        "wifi" => "M 0.9 3.8 Q 5 0.2 9.1 3.8 M 2.8 6 Q 5 4 7.2 6 M 5 8.3 L 5.1 8.3",
        // its rune
        "bluetooth" => "M 2.4 3 L 7.4 7 L 5 9.2 L 5 0.8 L 7.4 3 L 2.4 7",
        // a plug and its lead
        "usb" => {
            "M 3.3 3.4 L 3.3 0.8 L 6.7 0.8 L 6.7 3.4 M 2.2 3.4 L 7.8 3.4 L 7.8 5.6 Q 7.8 7.2 6.2 7.2 L 3.8 7.2 Q 2.2 7.2 2.2 5.6 Z M 5 7.2 L 5 9.3"
        }
        // a screen with a finger's ring
        "tap" => {
            "M 1.2 2.4 Q 1.2 1 2.6 1 L 7.4 1 Q 8.8 1 8.8 2.4 L 8.8 7.6 Q 8.8 9 7.4 9 L 2.6 9 Q 1.2 9 1.2 7.6 Z M 6.8 5 A 1.8 1.8 0 1 1 3.2 5 A 1.8 1.8 0 1 1 6.8 5 Z"
        }
        // a cell's outline; the caller fills x 1.8 to 7.2, y 3.7 to 6.3
        "battery" => "M 0.7 2.6 L 8.3 2.6 L 8.3 7.4 L 0.7 7.4 Z M 9.4 4.1 L 9.4 5.9",
        // an archive box
        "box" => {
            "M 0.9 1.4 L 9.1 1.4 L 9.1 3.6 L 0.9 3.6 Z M 1.7 3.6 L 1.7 8.8 L 8.3 8.8 L 8.3 3.6 M 3.8 5.6 L 6.2 5.6"
        }
        // a sheet, its corner cut: a count of files
        "page" => "M 2.2 1 L 6 1 L 8 3 L 8 9 L 2.2 9 Z",
        // a screen on its stand
        "monitor" => {
            "M 0.8 1.4 L 9.2 1.4 L 9.2 6.8 L 0.8 6.8 Z M 5 6.8 L 5 8.8 M 2.8 8.9 L 7.2 8.9"
        }
        // from one value to another
        "arrow" => "M 0.9 5 L 9 5 M 5.8 1.9 L 9 5 L 5.8 8.1",
        "folder" => "M 1 8.6 L 1 1.8 L 3.9 1.8 L 4.9 3.1 L 9 3.1 L 9 8.6 Z",
        "search" => "M 7.2 4.2 A 3 3 0 1 1 1.2 4.2 A 3 3 0 1 1 7.2 4.2 Z M 6.4 6.4 L 9 9",
        "info" => {
            "M 9.2 5 A 4.2 4.2 0 1 1 0.8 5 A 4.2 4.2 0 1 1 9.2 5 Z M 5 4.6 L 5 7.2 M 5 2.8 L 5 2.9"
        }
        "open" => {
            "M 4 2 L 1.5 2 L 1.5 8.5 L 8 8.5 L 8 6 M 5.8 1.2 L 8.8 1.2 L 8.8 4.2 M 8.8 1.2 L 4.6 5.4"
        }
        "edit" => "M 6.8 1.4 L 8.6 3.2 L 3.5 8.3 L 1.2 8.8 L 1.7 6.5 Z M 5.6 2.6 L 7.4 4.4",
        "cross" | "failed" => "M 2 2 L 8 8 M 8 2 L 2 8",
        // "refresh", "again" and a name that is none of these
        _ => "M 8.7 5.6 A 3.8 3.8 0 1 1 8 2.7 M 8.4 0.9 L 8.4 3.2 L 6.1 3.2",
        // marks:end
    })
}

/// Character view's marks, in the 10 x 10 box: solid, to be filled in one
/// colour with no stroke, as the game draws its own. A hole is wound against
/// its outline, so the NonZero fill leaves it open. Only the marks that view
/// draws; a name that is none draws nothing.
pub fn canon(name: &str) -> Shape {
    Shape::parse(match name {
        // a speech box with its bang knocked out
        "waiting" => {
            "M2.2 .8H9.4V5.9L7.9 7.4H3.6L.8 9.8V2.2Z M4.6 1.9V4.6H5.9V1.9Z M4.6 5.2V6.4H5.9V5.2Z"
        }
        // a stop plate with its slash knocked out
        "cut" => "M3 .5H7L9.5 3V7L7 9.5H3L.5 7V3Z M7.1 1.9L1.9 7.1L2.9 8.1L8.1 2.9Z",
        // a letter, its flap's crease knocked out
        "unread" => "M.5 1.6H9.5V8.4H.5Z M.5 2.5V3.8L5 7.1L9.5 3.8V2.5L5 5.8Z",
        // three commits, and the lines between them as bars of their own
        "branch" => {
            "M.9 .6H3.7V3.4H.9Z M.9 6.6H3.7V9.4H.9Z M6.4 1.2H9.2V4H6.4Z M1.7 3H2.9V7H1.7Z M7.2 4H8.4V5.45L5.25 8.6H3.4V7.4H4.75L7.2 4.95Z"
        }
        // one commit on no branch
        "detached" => "M3 3H7V7H3Z M4.4 .6H5.6V2.2H4.4Z M4.4 7.8H5.6V9.4H4.4Z",
        // memory cells, the last half full: a figure with no ceiling
        "context" => {
            "M.4 1.8H2.2V8.2H1.4L.4 7.2Z M2.9 1.8H4.7V8.2H3.9L2.9 7.2Z M5.4 1.8H7.2V8.2H6.4L5.4 7.2Z M7.9 5H9.7V8.2H8.9L7.9 7.2Z"
        }
        // two points pressing on a bar
        "compact" => "M.6 4.4H9.4V5.6H.6Z M1.8 .4H8.2L5 3.5Z M1.8 9.6H8.2L5 6.5Z",
        // a ring of straight sides, open at the right, and its arrow's head:
        // the mockup's 1.2 stroke as the outline it covers
        "again" => {
            "M8.47 6.97L6.89 9H3.15L.9 6.75V3.25L3.15 1H6.65L8.02 2.38L7.18 3.22L6.15 2.2H3.65L2.1 3.75V6.25L3.65 7.8H6.31L7.53 6.23Z M9.6 .6V4.4H5.8Z"
        }
        // a six-sided clock, its hands knocked out
        "queued" => "M5 .4L9 2.7V7.3L5 9.6L1 7.3V2.7Z M4.4 2.3V5.8H7.2V4.7H5.6V2.3Z",
        // a play triangle, its left corners cut
        "run" => "M1.8 .8H3L9.2 5L3 9.2H1.8Z",
        // an hourglass
        "hold" => "M1.8 .6H8.2V2.2L5.9 5L8.2 7.8V9.4H1.8V7.8L4.1 5L1.8 2.2Z",
        // an archive box: its lid, and the body with its slot knocked out
        "box" => "M1.2 4H8.8V8L7.7 9.1H1.2Z M3.6 5V6.1H6.4V5Z M.6 .9H9.4V3.3H.6Z",
        // a bin, its two slats knocked out
        "bin" => {
            "M1.7 3.4H8.3V8.3L7.2 9.5H2.8L1.7 8.3Z M3.6 4.6V8.2H4.4V4.6Z M5.6 4.6V8.2H6.4V4.6Z M3.8 .4H6.2V1.4H9V2.6H1V1.4H3.8Z"
        }
        // a sheet, its corner cut and two lines knocked out
        "page" => "M1.6 .5H6.2L8.6 2.9V9.5H1.6Z M3 5V6H7.2V5Z M3 7V8H6V7Z",
        _ => "",
    })
}

// ---- the bar's buttons (New-ChatOverlayControls), each in 22 x 20

pub const BUTTON_STROKE: f64 = 1.4;

/// The buttons left to right: fold, gear, max, close. No min: the close
/// minimizes to the tray (App::press_part).
pub const BUTTONS: [&str; 4] = ["fold", "gear", "max", "close"];

/// A button's glyph, centred in its box as WPF centres it - round caps,
/// miter joins - and whether it is filled too (the gear).
pub fn button_glyph(which: &str, collapsed: bool) -> (Shape, bool) {
    let (g, fill) = button_raw(which, collapsed);
    let at = g.centred(BUTTON_STROKE, true, 22.0, 20.0);
    (g.xf(at), fill)
}

fn button_raw(which: &str, collapsed: bool) -> (Shape, bool) {
    match which {
        "fold" if collapsed => (Shape::parse("M0.5,1 L4.5,5 L8.5,1"), false),
        "fold" => (Shape::parse("M0.5,5 L4.5,1 L8.5,5"), false),
        // eight short teeth that narrow outward on a broad ring (long, even
        // ones round a small hole read as petals), wound against the circle
        // in the middle so that the fill leaves it a hole
        "gear" => (
            Shape::parse(
                "M6,2 L5.75,0.72 L5.25,0.72 L5,2 L3.38,2.67 L2.3,1.94 L1.94,2.3 \
                 L2.67,3.38 L2,5 L0.72,5.25 L0.72,5.75 L2,6 L2.67,7.62 L1.94,8.7 \
                 L2.3,9.06 L3.38,8.33 L5,9 L5.25,10.28 L5.75,10.28 L6,9 L7.62,8.33 \
                 L8.7,9.06 L9.06,8.7 L8.33,7.62 L9,6 L10.28,5.75 L10.28,5.25 L9,5 \
                 L8.33,3.38 L9.06,2.3 L8.7,1.94 L7.62,2.67 Z",
            )
            .and(Shape::circle(5.5, 5.5, 2.7)),
            true,
        ),
        // the side-panel mark, its line on the left: side_glyph has both
        "max" => (side_raw(true).0, false),
        _ => (Shape::parse("M0.5,0.5 L8.5,8.5 M8.5,0.5 L0.5,8.5"), false),
    }
}

/// The side-panel button: a box with its corners eased and a line a third in,
/// on the side the queue's column opens - the editors' side-bar mark - and
/// that third alone, to be filled while the column is up. Both placed in the
/// button's box as the outline is centred there.
pub fn side_glyph(left: bool) -> (Shape, Shape) {
    let (outline, side) = side_raw(left);
    let at = outline.centred(BUTTON_STROKE, true, 22.0, 20.0);
    (outline.xf(at), side.xf(at))
}

fn side_raw(left: bool) -> (Shape, Shape) {
    let outline = Shape::parse(
        "M2,0.5 H9 A1.5,1.5 0 0 1 10.5,2 V8 A1.5,1.5 0 0 1 9,9.5 \
         H2 A1.5,1.5 0 0 1 0.5,8 V2 A1.5,1.5 0 0 1 2,0.5 Z",
    );
    let (line, side) = if left {
        (
            "M4,0.5 V9.5",
            "M2,0.5 H4 V9.5 H2 A1.5,1.5 0 0 1 0.5,8 V2 A1.5,1.5 0 0 1 2,0.5 Z",
        )
    } else {
        (
            "M7,0.5 V9.5",
            "M7,0.5 H9 A1.5,1.5 0 0 1 10.5,2 V8 A1.5,1.5 0 0 1 9,9.5 H7 Z",
        )
    };
    (outline.and(Shape::parse(line)), Shape::parse(side))
}

/// A button's glyph uncentred, as SVG path text: what `Icons`
/// (kit/widgets.slint) copies, for the tests to hold it to.
#[cfg(test)]
pub(crate) fn button_raw_svg(which: &str, collapsed: bool) -> String {
    button_raw(which, collapsed).0.svg()
}

/// The HUD's corner (hud.rs): a rectangle with its corners cut straight
/// across, `tl`, `tr`, `br` and `bl` each corner's cut along both of its
/// sides, 0 a square corner - never a radius. Clockwise from the top
/// left; a cut is held to half the shorter side.
#[allow(clippy::too_many_arguments)]
pub fn chamfer(x: f64, y: f64, w: f64, h: f64, tl: f64, tr: f64, br: f64, bl: f64) -> Shape {
    let most = (w.min(h) / 2.0).max(0.0);
    let [tl, tr, br, bl] = [tl, tr, br, bl].map(|c| c.clamp(0.0, most));
    let (r, b) = (x + w, y + h);
    let mut pts: Vec<P> = Vec::new();
    let mut corner = |a: P, c: f64, z: P| {
        pts.push(a);
        if c > 0.0 {
            pts.push(z);
        }
    };
    corner((x, y + tl), tl, (x + tl, y));
    corner((r - tr, y), tr, (r, y + tr));
    corner((r, b - br), br, (r - br, b));
    corner((x + bl, b), bl, (x, b - bl));
    Shape::poly(&pts)
}

/// A shape set for a Path prim: the box it is drawn in - its stroke's
/// reach and a unit more, on whole units - and its commands from that
/// box's corner. None for nothing to draw.
pub fn boxed(shape: &Shape, stroke: f64, miter: bool) -> Option<(f64, f64, f64, f64, String)> {
    let (l, t, r, b) = shape.reach(stroke, miter)?;
    let (x, y) = ((l - 1.0).floor(), (t - 1.0).floor());
    let (w, h) = ((r + 1.0).ceil() - x, (b + 1.0).ceil() - y);
    Some((x, y, w, h, shape.xf(Xf::at(-x, -y)).svg()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-3
    }

    /// The HUD's diagonal - top left and bottom right cut - its points
    /// clockwise; a square corner one point; a cut past half the side held.
    #[test]
    fn a_chamfer_cuts_its_corners_straight() {
        let s = chamfer(10.0, 20.0, 40.0, 12.0, 3.5, 0.0, 3.5, 0.0);
        assert_eq!(
            s.svg(),
            "M 10 23.5 L 13.5 20 L 50 20 L 50 28.5 L 46.5 32 L 10 32 Z"
        );
        let plate = chamfer(0.0, 0.0, 30.0, 18.0, 0.0, 0.0, 5.0, 0.0);
        assert_eq!(plate.svg(), "M 0 0 L 30 0 L 30 13 L 25 18 L 0 18 Z");
        let held = chamfer(0.0, 0.0, 10.0, 4.0, 9.0, 0.0, 0.0, 0.0);
        assert_eq!(held.svg(), "M 0 2 L 2 0 L 10 0 L 10 4 L 0 4 Z");
    }

    #[test]
    fn the_clock_has_the_mockups_numbers() {
        let d = seg_dims();
        let want = [0.0, 15.6, 31.2, 42.38, 57.98];
        assert!(
            d.xs.iter().zip(want).all(|(a, b)| near(*a, b)),
            "{:?}",
            d.xs
        );
        assert!(near(d.width, 75.1724), "{}", d.width);
        assert_eq!(d.height, 27.0);
        // an 8 lights all seven, a blank none; 12:34 lights 2 + 5 + 2 dots + 5 + 4
        assert_eq!(d.lit("8    ").svg().matches('M').count(), 7);
        assert!(d.lit("     ").is_empty());
        assert_eq!(d.lit("12:34").svg().matches('M').count(), 2 + 5 + 2 + 5 + 4);
        assert_eq!(d.lit(" 3h05").svg().matches('M').count(), 5 + 4 + 6 + 5);
        assert_eq!(d.lit("--:--").svg().matches('M').count(), 1 + 1 + 2 + 1 + 1);
        assert_eq!(d.ghost().svg().matches('M').count(), 28);
    }

    #[test]
    fn glyphs_sit_where_wpf_centres_them() {
        // the offsets WPF's layout gives each glyph, read from its natural
        // size: its stroke's right and bottom, the origin taken in. The
        // bar's: miter joins, so the folded chevron's tip reaches 0.99
        // under its corner, not the 0.7 a round join would
        let bar = [
            ("max", false, (5.4, 4.9)),
            ("close", false, (6.4, 5.4)),
            ("gear", false, (5.51, 4.51)),
            ("fold", false, (6.4, 7.15)),
            ("fold", true, (6.4, 7.005)),
        ];
        for (which, collapsed, (x, y)) in bar {
            let t = button_raw(which, collapsed)
                .0
                .centred(BUTTON_STROKE, true, 22.0, 20.0);
            assert!(near(t.e, x) && near(t.f, y), "{which}: {} {}", t.e, t.f);
        }
    }

    /// A VS Code task's marks stay inside their boxes, stroke and all.
    #[test]
    fn the_spanners_stay_in_their_boxes() {
        let inside = |s: &Shape, sw: f64, w: f64, h: f64| {
            let (l, t, r, b) = s.reach(sw, false).expect("a shape");
            assert!(l >= 0.0 && t >= 0.0 && r <= w && b <= h, "{l} {t} {r} {b}");
        };
        let (s, sw) = spanner();
        inside(&s, sw, 16.0, 14.0);
        let (hex, s, sw) = spanner_badge(24.0, 0.0, 0.0);
        inside(&hex, sw, 24.0, 24.0);
        inside(&s, 0.0, 24.0, 24.0);
        // turned clockwise, as SVG's rotate
        let (x, y) = Xf::turned(90.0, 1.0, 2.0).apply((3.0, 0.0));
        assert!(near(x, 1.0) && near(y, 5.0), "{x} {y}");
    }

    /// The bar's four buttons (no minimize: the close minimizes), the queue's
    /// mark a box with a line a third in, on either side, and the grip's six
    /// dots.
    #[test]
    fn the_bar_has_four_buttons_a_side_panel_mark_and_a_grip() {
        assert_eq!(BUTTONS, ["fold", "gear", "max", "close"]);
        for (left, line) in [(true, "M 4 0.5 L 4 9.5"), (false, "M 7 0.5 L 7 9.5")] {
            let (outline, side) = side_raw(left);
            assert!(outline.svg().ends_with(line), "{}", outline.svg());
            assert_eq!(outline.bounds(), Some((0.5, 0.5, 10.5, 9.5)));
            // the filled third is inside the box, on the line's side
            let (l, t, r, b) = side.bounds().unwrap();
            let want = if left { (0.5, 4.0) } else { (7.0, 10.5) };
            assert_eq!((l, t, r, b), (want.0, 0.5, want.1, 9.5));
        }
        // not the close's cross, which an unknown name falls to
        assert_ne!(
            button_raw("max", false).0.svg(),
            button_raw("close", false).0.svg()
        );
        let grip = grip_glyph();
        assert_eq!(grip.svg().matches('M').count(), 6);
        let (l, t, r, b) = grip.bounds().unwrap();
        assert!(
            l >= 0.0 && t >= 0.0 && r <= 10.0 && b <= 10.0,
            "{l} {t} {r} {b}"
        );
    }

    #[test]
    fn the_parser_reads_wpfs_short_forms() {
        let s = Shape::parse("M4,1.5 H1.5 V9.5");
        assert_eq!(s.svg(), "M 4 1.5 L 1.5 1.5 L 1.5 9.5");
        let a = Shape::parse("M6,1 A5,5 0 1 1 5.99,1 Z");
        assert_eq!(a.svg(), "M 6 1 A 5 5 0 1 1 5.99 1 Z");
        let (l, t, r, b) = a.bounds().unwrap();
        assert!(
            near(l, 0.995) && near(t, 1.0) && near(r, 10.995) && near(b, 11.0),
            "{l} {t} {r} {b}"
        );
        assert_eq!(num(-0.00001), "0");
        assert_eq!(num(2.25), "2.25");
    }

    /// Every mark inside its box, stroke and all, and none the picture of
    /// another; only the two that are older icons by a new name, and a name
    /// that is none, share one.
    #[test]
    fn every_mark_is_its_own_and_stays_in_its_box() {
        let mut seen: Vec<(&str, String)> = Vec::new();
        for name in MARKS {
            let s = mark(name);
            let (l, t, r, b) = s.bounds().expect("a shape");
            // half a unit inside, so a Path the box's size cuts no stroke
            assert!(
                l >= 0.5 && t >= 0.5 && r <= 9.5 && b <= 9.5,
                "{name}: {l} {t} {r} {b}"
            );
            if name == "failed" || name == "again" {
                continue;
            }
            let d = s.svg();
            let twin = seen.iter().find(|(_, x)| *x == d).map(|(n, _)| *n);
            assert_eq!(twin, None, "{name}");
            seen.push((name, d));
        }
        assert_eq!(mark("failed"), mark("cross"));
        assert_eq!(mark("again"), mark("refresh"));
        assert_eq!(mark("no such mark"), mark("refresh"));
    }

    /// Character view's marks: each inside its box, filled alone, and each
    /// hole wound against the outline it is cut from.
    #[test]
    fn the_canon_marks_stay_in_their_box_with_their_holes_open() {
        // the shoelace sum: positive one way round, negative the other
        let turn = |pts: &[(f64, f64)]| -> f64 {
            let next = pts.iter().cycle().skip(1);
            pts.iter()
                .zip(next)
                .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
                .sum()
        };
        for (name, holes) in [
            ("waiting", 2),
            ("cut", 1),
            ("unread", 1),
            ("branch", 0),
            ("detached", 0),
            ("context", 0),
            ("compact", 0),
            ("again", 0),
            ("queued", 1),
            ("run", 0),
            ("hold", 0),
            // their lid lies apart, so their holes are looked at below
            ("box", 0),
            ("bin", 0),
            ("page", 2),
        ] {
            let s = canon(name);
            let (l, t, r, b) = s.bounds().expect("a shape");
            assert!(
                l >= 0.0 && t >= 0.0 && r <= 10.0 && b <= 10.0,
                "{name}: {l} {t} {r} {b}"
            );
            let figures = s.figures(8, 15.0);
            assert!(figures.iter().all(|f| f.1), "{name}: an open figure");
            // the holes follow the outline they are in; a mark with none has
            // figures that lie apart or join, whichever way round
            if holes > 0 {
                assert_eq!(figures.len(), 1 + holes, "{name}");
                let outline = turn(&figures[0].0);
                for (hole, _) in &figures[1..] {
                    assert!(turn(hole) * outline < 0.0, "{name}: a hole filled");
                }
            }
        }
        for (name, holes) in [("box", 1), ("bin", 2)] {
            let figures = canon(name).figures(8, 15.0);
            let outline = turn(&figures[0].0);
            for (hole, _) in &figures[1..=holes] {
                assert!(turn(hole) * outline < 0.0, "{name}: a hole filled");
            }
        }
        // branch's bars lie over its squares, and again's head over its
        // ring: one way round, or they cancel
        for name in ["branch", "again"] {
            for (part, _) in canon(name).figures(8, 15.0) {
                assert!(turn(&part) > 0.0, "{name}");
            }
        }
        assert_eq!(canon("no such mark").bounds(), None);
    }

    /// Every mark at 11 and 14 px with its name, on the dark ground and on
    /// the light one: the picture they are judged by.
    #[test]
    fn golden_marks_sheet() {
        use crate::scene::{self, Draw, Font};
        const COLS: usize = 6;
        const CELL: (f64, f64) = (112.0, 22.0);
        let rows = MARKS.len().div_ceil(COLS);
        let (w, half) = (CELL.0 * COLS as f64, CELL.1 * rows as f64 + 8.0);
        let (ui, win) = scene::golden::scene();
        let mut d = Draw::new(1.0);
        for (i, theme) in ["dark", "light"].iter().enumerate() {
            let look = crate::look::look(theme);
            let top = i as f64 * half;
            let ground = look.argb("window");
            d.add(scene::rect(0.0, top, w, half, 0.0, ground, 0, 0.0));
            for (at, name) in MARKS.iter().enumerate() {
                let x = (at % COLS) as f64 * CELL.0 + 6.0;
                let y = top + 4.0 + (at / COLS) as f64 * CELL.1;
                let text = look.argb("text");
                d.add_opt(scene::mark(name, x, y + 5.0, 11.0, text));
                d.add_opt(scene::mark(name, x + 18.0, y + 4.0, 14.0, text));
                let (tx, dim) = (x + 38.0, look.argb("dim"));
                d.add(scene::text(
                    tx,
                    y + 3.0,
                    CELL.0 - 44.0,
                    16.0,
                    name,
                    dim,
                    Font::new(11.0),
                    false,
                    0,
                    0,
                ));
            }
        }
        scene::show(&ui, d.prims);
        let (w, h) = (w as u32, (2.0 * half) as u32);
        let rgb = scene::golden::render(&ui, &win, w, h);
        scene::golden::check("marks-sheet", w, h, &rgb);
    }

    #[test]
    fn a_queued_tile_dashes_from_its_top_left_round() {
        let d = dashed_rrect(0.75, 0.75, 136.5, 34.5, 6.0, 3.0, 2.25);
        let text = d.svg();
        assert!(
            text.starts_with("M 6.75 0.75 L 9.75 0.75 M 12 0.75"),
            "{text}"
        );
        // the outline's length over the pattern's
        let total = 2.0 * (124.5 + 22.5) + std::f64::consts::TAU * 6.0;
        assert_eq!(text.matches('M').count(), (total / 5.25).ceil() as usize);
    }
}
