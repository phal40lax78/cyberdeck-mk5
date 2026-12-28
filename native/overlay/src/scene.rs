// What every window of the panel draws: one Slint component, Scene, drawing
// a list of prims - rectangles, text, paths, the places that take the
// pointer and a cell of an image (the mascot's frame of its atlas, anim.rs)
// - each where Rust laid it out, in logical pixels. One list keeps
// the WPF overlay's order, later on top. Its texts are measured by Slint
// itself (Measure), wrapped and cut with an ellipsis by Slint too.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use slint::{ComponentHandle, Model, SharedString, VecModel};

use crate::art::{self, Shape};

slint::slint! {
    export struct Prim {
        // 0 a rectangle, 1 text, 2 a path, 3 a place that takes the
        // pointer, 4 an image's cell
        kind: int,
        x: length,
        y: length,
        w: length,
        h: length,
        radius: length,
        fill: color,
        stroke: color,
        sw: length,
        text: string,
        size: length,
        weight: int,
        // 0 left, 1 centre, 2 right
        align: int,
        wrap: bool,
        // at most this many lines, the last cut with an ellipsis; 0 any
        lines: int,
        // in Segoe UI Symbol: WPF's face for a mark Segoe UI has not, where
        // Slint's own fallback would draw an emoji
        symbol: bool,
        // a face of its own ('' the scene's Segoe UI), and the space put
        // between its letters (the HUD's caps, hud.rs)
        family: string,
        spacing: length,
        // what of it falls outside its box not drawn: a wipe's edge
        clip: bool,
        cmds: string,
        id: string,
        // 0 the arrow, 1 the hand, 2 move, 3 up and down, 4 the text's bar
        cursor: int,
        hover: color,
        opacity: float,
        // 0 butt, 1 round
        cap: int,
        // 0 miter, 1 round
        join: int,
        // the image, and the cell of it drawn to the box, its pixels
        img: image,
        clip-x: int,
        clip-y: int,
        clip-w: int,
        clip-h: int,
        // cut to this box, units: what lies outside it is not drawn (cut)
        boxed: bool,
        bx: length,
        by: length,
        bw: length,
        bh: length,
        // the views' switch (fade.rs): 0 none, 1 the old look, 2 the new
        layer: int,
        // a mark that breathes: its fill's alpha at full strength, 0 for
        // one that does not (`breathe`)
        breath: int,
        // a mark that hops, and how far above its place it is drawn (`hop`):
        // its x and y stay its place's
        hops: bool,
        lift: length,
    }

    export component Scene inherits Window {
        in property <[Prim]> prims;
        // the views' switch, timed here off Slint's frame clock, not a
        // Rust timer: Windows' 15.6 ms ticks made a 16 ms one judder.
        // Old out over the first 75 ms, new in over the next (fade.rs).
        in-out property <bool> fx-on;
        property <duration> fx-from;
        property <float> fx-t: root.fx-on ? clamp((animation-tick() - root.fx-from) / 150ms, 0, 1) : 1;
        property <float> fx-old: max(0, 1 - 2 * root.fx-t);
        property <float> fx-new: max(0, 2 * root.fx-t - 1);
        public function fx-begin() {
            root.fx-from = animation-tick();
            root.fx-on = true;
        }
        // the measure: a text set here, its size read back
        in property <string> m-text;
        in property <length> m-size: 12px;
        in property <int> m-weight: 400;
        in property <bool> m-symbol;
        in property <string> m-family;
        in property <length> m-spacing;
        in property <bool> m-wrap;
        in property <length> m-width;
        in property <int> m-lines;
        out property <length> m-w: measure.preferred-width;
        out property <length> m-h: measure.preferred-height;
        // a place's id, and down, up, cancel, enter or leave
        callback hit(string, string);
        // a place's id, and the wheel's turn, up the more: logical pixels
        callback wheel(string, length);
        // the one box that is typed in, over the prims: the card's message
        // box (show_input). Its key callback says whether it took the key
        in property <bool> ed-on;
        in property <length> ed-x;
        in property <length> ed-y;
        in property <length> ed-w;
        in property <length> ed-h;
        in property <float> ed-opacity: 1;
        in property <length> ed-size: 12px;
        in property <color> ed-ink;
        in property <color> ed-select;
        in-out property <string> ed-text <=> ed.text;
        callback ed-changed();
        callback ed-key(string) -> bool;
        callback ed-focus(bool);
        public function ed-take() {
            ed.focus();
        }
        public function ed-leave() {
            ed.clear-focus();
        }
        no-frame: true;
        always-on-top: true;
        background: transparent;
        default-font-family: "Segoe UI";
        default-font-size: 12px;

        // a symbol run's face: a Mac has no Segoe UI Symbol, and left to
        // the fallback a mark like the play one may come from the emoji
        // face, whose colour bitmaps the software renderer draws as nothing
        property <string> symbol-face: Platform.os == OperatingSystemType.macos ? "Apple Symbols" : "Segoe UI Symbol";

        measure := Text {
            visible: false;
            text: root.m-text;
            font-size: root.m-size;
            font-weight: root.m-weight;
            font-family: root.m-symbol ? root.symbol-face : root.m-family;
            letter-spacing: root.m-spacing;
            wrap: root.m-wrap ? TextWrap.word-wrap : TextWrap.no-wrap;
            width: root.m-width;
            max-lines: root.m-lines;
            overflow: elide;
        }

        // a prim cut to a box sits in a Rectangle of that box which clips it;
        // any other in one of its own size, which clips nothing. Not as big
        // as the window: Slint paints a changed item's whole frame anew, so
        // a dot that breathes would have all of the window painted
        // (vendor/README.md, i-slint-renderer-software)
        for p in root.prims: Rectangle {
          x: p.boxed ? p.bx : p.x;
          y: p.boxed ? p.by : p.y - p.lift;
          width: p.boxed ? p.bw : p.w;
          height: p.boxed ? p.bh : p.h;
          clip: p.boxed;
          Rectangle {
            x: p.boxed ? p.x - p.bx : 0px;
            y: p.boxed ? p.y - p.lift - p.by : 0px;
            width: p.w;
            height: p.h;
            background: p.kind == 0 ? p.fill : transparent;
            border-color: p.kind == 0 ? p.stroke : transparent;
            border-width: p.kind == 0 ? p.sw : 0px;
            border-radius: p.radius;
            opacity: p.opacity * (p.layer == 1 ? root.fx-old : p.layer == 2 ? root.fx-new : 1);
            clip: p.clip;
            if p.kind == 1: Text {
                x: 0;
                y: 0;
                width: parent.width;
                height: parent.height;
                text: p.text;
                color: p.fill;
                font-size: p.size;
                font-weight: p.weight;
                font-family: p.symbol ? root.symbol-face : p.family;
                letter-spacing: p.spacing;
                horizontal-alignment: p.align == 1 ? TextHorizontalAlignment.center : p.align == 2 ? TextHorizontalAlignment.right : TextHorizontalAlignment.left;
                vertical-alignment: TextVerticalAlignment.top;
                wrap: p.wrap ? TextWrap.word-wrap : TextWrap.no-wrap;
                max-lines: p.lines;
                overflow: p.clip ? TextOverflow.clip : TextOverflow.elide;
            }
            if p.kind == 2: Path {
                x: 0;
                y: 0;
                width: parent.width;
                height: parent.height;
                commands: p.cmds;
                fill: p.fill;
                stroke: p.stroke;
                stroke-width: p.sw;
                fit: preserve;
                stroke-line-cap: p.cap == 1 ? LineCap.round : LineCap.butt;
                stroke-line-join: p.join == 1 ? LineJoin.round : LineJoin.miter;
            }
            if p.kind == 4: Image {
                x: 0;
                y: 0;
                width: parent.width;
                height: parent.height;
                source: p.img;
                source-clip-x: p.clip-x;
                source-clip-y: p.clip-y;
                source-clip-width: p.clip-w;
                source-clip-height: p.clip-h;
                image-fit: fill;
                // fill is the tint for kind 4; a transparent one leaves the image as it is.
                colorize: p.fill;
            }
            if p.kind == 3: ta := TouchArea {
                x: 0;
                y: 0;
                width: parent.width;
                height: parent.height;
                mouse-cursor: p.cursor == 1 ? MouseCursor.pointer : p.cursor == 2 ? MouseCursor.move : p.cursor == 3 ? MouseCursor.ns-resize : p.cursor == 4 ? MouseCursor.text : MouseCursor.default;
                Rectangle {
                    background: ta.has-hover ? p.hover : p.fill;
                    border-radius: p.radius;
                }
                pointer-event(e) => {
                    if e.kind == PointerEventKind.cancel {
                        root.hit(p.id, "cancel");
                    } else if e.button == PointerEventButton.right && e.kind == PointerEventKind.up {
                        root.hit(p.id, "right");
                    } else if e.button == PointerEventButton.left && e.kind != PointerEventKind.move {
                        root.hit(p.id, e.kind == PointerEventKind.down ? "down" : "up");
                    }
                }
                changed has-hover => {
                    root.hit(p.id, self.has-hover ? "enter" : "leave");
                }
                scroll-event(e) => {
                    root.wheel(p.id, e.delta-y);
                    accept
                }
            }
          }
        }

        ed-scope := FocusScope {
            visible: root.ed-on;
            x: root.ed-x;
            y: root.ed-y;
            width: root.ed-w;
            height: root.ed-h;
            opacity: root.ed-opacity;
            capture-key-pressed(e) => {
                if (e.text == Key.Return && !e.modifiers.shift && root.ed-key("send")) {
                    return accept;
                }
                if (e.text == Key.Escape && root.ed-key("escape")) {
                    return accept;
                }
                if (e.text == Key.Tab || e.text == Key.Backtab) {
                    return accept;
                }
                // files and a picture are the card's, text the box's own
                if ((e.text == "v" || e.text == "V") && e.modifiers.control && !e.modifiers.shift && root.ed-key("paste")) {
                    return accept;
                }
                return reject;
            }
            ed-flick := Flickable {
                width: parent.width;
                height: parent.height;
                content-width: self.width;
                content-height: max(self.height, ed.preferred-height);
                ed := TextInput {
                    x: 0px;
                    y: 0px;
                    width: ed-flick.content-width;
                    height: ed-flick.content-height;
                    color: root.ed-ink;
                    selection-background-color: root.ed-select;
                    font-size: root.ed-size;
                    wrap: word-wrap;
                    single-line: false;
                    edited => { root.ed-changed(); }
                    changed has-focus => { root.ed-focus(self.has-focus); }
                    // the line the cursor is on kept in view
                    cursor-position-changed(p) => {
                        if (p.y + ed-flick.content-y < 0px) {
                            ed-flick.content-y = -p.y;
                        } else if (p.y + 17px + ed-flick.content-y > ed-flick.height) {
                            ed-flick.content-y = min(0px, ed-flick.height - p.y - 17px);
                        }
                    }
                }
            }
        }
    }
}

fn color(argb: u32) -> slint::Color {
    slint::Color::from_argb_encoded(argb)
}

fn blank() -> Prim {
    Prim {
        opacity: 1.0,
        weight: 400,
        ..Default::default()
    }
}

/// A rectangle: `fill` inside, `stroke` `sw` wide inside its edge, as a
/// WPF Border draws (0 for none, 0xAARRGGBB).
#[allow(clippy::too_many_arguments)]
pub fn rect(x: f64, y: f64, w: f64, h: f64, radius: f64, fill: u32, stroke: u32, sw: f64) -> Prim {
    Prim {
        kind: 0,
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
        radius: radius as f32,
        fill: color(fill),
        stroke: color(stroke),
        sw: if stroke >> 24 == 0 { 0.0 } else { sw as f32 },
        ..blank()
    }
}

/// How a text is set: its size, weight and face - `family` '' for the
/// scene's own, Segoe UI - and the space between its letters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Font {
    pub size: f64,
    pub weight: i32,
    pub symbol: bool,
    pub family: &'static str,
    pub tracking: f64,
}

impl Font {
    pub const fn new(size: f64) -> Font {
        Font {
            size,
            weight: 400,
            symbol: false,
            family: "",
            tracking: 0.0,
        }
    }

    pub const fn weight(self, weight: i32) -> Font {
        Font { weight, ..self }
    }

    /// In the face `family`.
    pub const fn face(self, family: &'static str) -> Font {
        Font { family, ..self }
    }

    /// `px` between its letters.
    pub const fn tracking(self, tracking: f64) -> Font {
        Font { tracking, ..self }
    }

    pub const fn bold(self) -> Font {
        Font {
            weight: 600,
            ..self
        }
    }

    /// In Segoe UI Symbol (Prim's `symbol`).
    pub const fn symbol(self) -> Font {
        Font {
            symbol: true,
            ..self
        }
    }
}

/// A text at (x, y), `w` wide - wrapped there if `wrap` - and `h` tall.
#[allow(clippy::too_many_arguments)]
pub fn text(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    s: &str,
    argb: u32,
    font: Font,
    wrap: bool,
    lines: i32,
    align: i32,
) -> Prim {
    Prim {
        kind: 1,
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
        text: s.into(),
        fill: color(argb),
        size: font.size as f32,
        weight: font.weight,
        symbol: font.symbol,
        family: font.family.into(),
        spacing: font.tracking as f32,
        wrap,
        lines,
        align,
        ..blank()
    }
}

/// A shape drawn in its own box, which its stroke never leaves
/// (art::boxed); None for an empty shape.
pub fn path(
    shape: &Shape,
    fill: u32,
    stroke: u32,
    sw: f64,
    round: bool,
    round_join: bool,
) -> Option<Prim> {
    let miter = !round_join;
    let (x, y, w, h, cmds) = art::boxed(shape, if stroke >> 24 == 0 { 0.0 } else { sw }, miter)?;
    Some(Prim {
        kind: 2,
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
        cmds: cmds.into(),
        fill: color(fill),
        stroke: color(stroke),
        sw: sw as f32,
        cap: i32::from(round),
        join: i32::from(round_join),
        ..blank()
    })
}

/// `art::mark(name)` in the square `size` wide at (x, y), its lines `argb`.
pub fn mark(name: &str, x: f64, y: f64, size: f64, argb: u32) -> Option<Prim> {
    let shape = art::mark(name).xf(art::Xf::scale(size / 10.0, x, y));
    path(&shape, 0, argb, art::ICON_STROKE, true, true)
}

/// `art::canon(name)`, Character view's solid mark, in the square `size` wide
/// at (x, y), filled `argb`.
pub fn canon(name: &str, x: f64, y: f64, size: f64, argb: u32) -> Option<Prim> {
    let shape = art::canon(name).xf(art::Xf::scale(size / 10.0, x, y));
    path(&shape, argb, 0, 0.0, false, false)
}

/// The cell `clip` ([x, y, w, h], the image's pixels) of `img`, drawn to
/// fill the box at (x, y), `w` x `h`.
pub fn image(x: f64, y: f64, w: f64, h: f64, img: &slint::Image, clip: [u32; 4]) -> Prim {
    let [cx, cy, cw, ch] = clip.map(|v| i32::try_from(v).unwrap_or(i32::MAX));
    Prim {
        kind: 4,
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
        img: img.clone(),
        clip_x: cx,
        clip_y: cy,
        clip_w: cw,
        clip_h: ch,
        ..blank()
    }
}

/// `p` (an image prim) tinted `argb`: its pixels take that color, keeping
/// their own alpha.
pub fn tinted(mut p: Prim, argb: u32) -> Prim {
    p.fill = color(argb);
    p
}

/// The image prim at `i` of the scene's list moved to the cell `clip`, the
/// rest of the list left alone: the mascot's frame stepped between redraws.
pub fn set_clip(scene: &Scene, i: usize, clip: [u32; 4]) {
    let model = scene.get_prims();
    let Some(mut p) = model.row_data(i).filter(|p| p.kind == 4) else {
        return;
    };
    let [cx, cy, cw, ch] = clip.map(|v| i32::try_from(v).unwrap_or(i32::MAX));
    if (p.clip_x, p.clip_y, p.clip_w, p.clip_h) == (cx, cy, cw, ch) {
        return;
    }
    (p.clip_x, p.clip_y, p.clip_w, p.clip_h) = (cx, cy, cw, ch);
    model.set_row_data(i, p);
}

/// `p`, a mark that breathes, at strength `v` of its full fill.
pub fn breathed(mut p: Prim, v: f64) -> Prim {
    let c = p.fill;
    let a = (f64::from(p.breath) * v).round() as u8;
    p.fill = slint::Color::from_argb_u8(a, c.red(), c.green(), c.blue());
    p
}

/// Whether a mark of the scene breathes.
pub fn breathes(scene: &Scene) -> bool {
    scene.get_prims().iter().any(|p| p.breath > 0)
}

/// The scene's marks that breathe at strength `v`, the rest of the list
/// left alone: as the picture drawn at that moment has them.
pub fn breathe(scene: &Scene, v: f64) {
    let model = scene.get_prims();
    for i in 0..model.row_count() {
        if let Some(p) = model.row_data(i).filter(|p| p.breath > 0) {
            let q = breathed(p.clone(), v);
            if q.fill != p.fill {
                model.set_row_data(i, q);
            }
        }
    }
}

/// Whether a mark of the scene hops.
pub fn hops(scene: &Scene) -> bool {
    scene.get_prims().iter().any(|p| p.hops)
}

/// The scene's marks that hop drawn `lift` units above their place, the
/// rest of the list left alone: as the picture drawn at that moment has them.
pub fn hop(scene: &Scene, lift: f64) {
    let (model, lift) = (scene.get_prims(), lift as f32);
    for i in 0..model.row_count() {
        if let Some(mut p) = model.row_data(i).filter(|p| p.hops && p.lift != lift) {
            p.lift = lift;
            model.set_row_data(i, p);
        }
    }
}

/// `prims` cut to the box (x, y, w, h), units: what lies outside it is not
/// drawn, nor takes the pointer. Cut twice, to what both boxes share.
pub fn cut(prims: &mut [Prim], (x, y, w, h): (f64, f64, f64, f64)) {
    let (x1, y1) = ((x + w) as f32, (y + h) as f32);
    for p in prims {
        let (mut l, mut t, mut r, mut b) = (x as f32, y as f32, x1, y1);
        if p.boxed {
            l = l.max(p.bx);
            t = t.max(p.by);
            r = r.min(p.bx + p.bw);
            b = b.min(p.by + p.bh);
        }
        p.boxed = true;
        (p.bx, p.by) = (l, t);
        (p.bw, p.bh) = ((r - l).max(0.0), (b - t).max(0.0));
    }
}

pub const ARROW: i32 = 0;
pub const HAND: i32 = 1;
pub const MOVE: i32 = 2;
pub const UP_DOWN: i32 = 3;
pub const TEXT: i32 = 4;

/// A place that takes the pointer, `id` its name to Rust: lit `hover` under
/// the pointer (0 for never).
#[allow(clippy::too_many_arguments)]
pub fn hit(id: &str, x: f64, y: f64, w: f64, h: f64, radius: f64, cursor: i32, hover: u32) -> Prim {
    Prim {
        kind: 3,
        x: x as f32,
        y: y as f32,
        w: w as f32,
        h: h as f32,
        radius: radius as f32,
        id: id.into(),
        cursor,
        hover: color(hover),
        ..blank()
    }
}

/// Prims as one list, each at `opacity` (the panel's, on what it fades).
#[derive(Default)]
pub struct Draw {
    pub prims: Vec<Prim>,
    pub opacity: f32,
}

impl Draw {
    pub fn new(opacity: f64) -> Draw {
        Draw {
            prims: Vec::new(),
            opacity: opacity as f32,
        }
    }

    pub fn add(&mut self, mut p: Prim) {
        p.opacity *= self.opacity;
        self.prims.push(p);
    }

    pub fn add_opt(&mut self, p: Option<Prim>) {
        if let Some(p) = p {
            self.add(p);
        }
    }

    /// As `add`, at `opacity` of its own instead.
    pub fn add_at(&mut self, mut p: Prim, opacity: f64) {
        p.opacity = opacity as f32;
        self.prims.push(p);
    }

    /// A WPF Border: `fill` inside its edge, the edge `t` wide in
    /// `stroke`, `r` its CornerRadius - which WPF takes as the edge's
    /// middle: the outer corners r + t/2 round, the inner ones r - t/2
    /// (Border's Radii). Two prims where both show, so a see-through edge
    /// is not drawn over the fill, as WPF draws neither under the other.
    #[allow(clippy::too_many_arguments)]
    pub fn border(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        r: f64,
        fill: u32,
        stroke: u32,
        t: f64,
    ) {
        let edge = stroke >> 24 != 0 && t > 0.0;
        if !edge {
            self.add(rect(x, y, w, h, r, fill, 0, 0.0));
            return;
        }
        if fill >> 24 != 0 {
            let inner = if r > 0.0 { (r - t / 2.0).max(0.0) } else { 0.0 };
            self.add(rect(
                x + t,
                y + t,
                w - 2.0 * t,
                h - 2.0 * t,
                inner,
                fill,
                0,
                0.0,
            ));
        }
        let outer = if r > 0.0 { r + t / 2.0 } else { 0.0 };
        self.add(rect(x, y, w, h, outer, 0, stroke, t));
    }
}

/// The scene's one input at `at` ([x, y, w, h], units), its words in `ink`
/// and what is selected in `select`; None hides it, its words kept.
pub fn show_input(scene: &Scene, at: Option<([f64; 4], f32)>, ink: u32, select: u32) {
    scene.set_ed_on(at.is_some());
    let Some(([x, y, w, h], opacity)) = at else {
        return;
    };
    scene.set_ed_x(x as f32);
    scene.set_ed_y(y as f32);
    scene.set_ed_w(w as f32);
    scene.set_ed_h(h as f32);
    scene.set_ed_opacity(opacity);
    scene.set_ed_ink(color(ink));
    scene.set_ed_select(color(select));
}

/// The scene's prims to `new`: rows that differ set in place, the list
/// itself only when its length changes.
/// The two prims draw the same. Not `==`: slint::Image's never holds, not
/// even for two empty images, so every prim was unequal to itself and each
/// redraw set every row - the whole window painted again. An image's cell
/// is never the same here, for there is no telling its picture apart.
pub fn same(a: &Prim, b: &Prim) -> bool {
    a.kind != 4
        && b.kind != 4
        && (a.kind, a.x, a.y, a.w, a.h, a.radius, a.fill, a.stroke, a.sw)
            == (b.kind, b.x, b.y, b.w, b.h, b.radius, b.fill, b.stroke, b.sw)
        && (
            &a.text, a.size, a.weight, a.align, a.wrap, a.lines, a.symbol,
        ) == (
            &b.text, b.size, b.weight, b.align, b.wrap, b.lines, b.symbol,
        )
        && (
            &a.family, a.spacing, a.clip, &a.cmds, &a.id, a.cursor, a.hover,
        ) == (
            &b.family, b.spacing, b.clip, &b.cmds, &b.id, b.cursor, b.hover,
        )
        && (
            a.opacity, a.cap, a.join, a.clip_x, a.clip_y, a.clip_w, a.clip_h,
        ) == (
            b.opacity, b.cap, b.join, b.clip_x, b.clip_y, b.clip_w, b.clip_h,
        )
        && (a.boxed, a.bx, a.by, a.bw, a.bh) == (b.boxed, b.bx, b.by, b.bw, b.bh)
        && (a.layer, a.breath, a.hops, a.lift) == (b.layer, b.breath, b.hops, b.lift)
}

pub fn show(scene: &Scene, new: Vec<Prim>) {
    let model = scene.get_prims();
    if let Some(vec) = model.as_any().downcast_ref::<VecModel<Prim>>()
        && vec.row_count() == new.len()
    {
        for (i, p) in new.into_iter().enumerate() {
            if !vec.row_data(i).is_some_and(|q| same(&q, &p)) {
                vec.set_row_data(i, p);
            }
        }
        return;
    }
    scene.set_prims(Rc::new(VecModel::from(new)).into());
}

/// What measures a text: Slint's own layout of it, through the scene's
/// hidden Text, kept per text and setting.
pub trait Measure {
    /// (width, height) of `s` in `font`, wrapped at `wrap` if given, at
    /// most `lines` lines (0 any).
    fn size(&self, s: &str, font: Font, wrap: Option<f64>, lines: i32) -> (f64, f64);

    /// Whether Slint's faces are there to read letters' outlines from
    /// (glyphs.rs): not for the tests' fixed metrics.
    fn outlines(&self) -> bool {
        false
    }

    /// How far a text's box in `font` stands above its capitals' top,
    /// units. The HUD's face on Windows is Bahnschrift, whose ascent less
    /// its capitals is 0.27 of the size; elsewhere the drawn face says
    /// (Measurer).
    fn cap_drop(&self, font: Font) -> f64 {
        0.27 * font.size
    }
}

type Key = (SharedString, i32, i32, bool, &'static str, i32, i32, i32);

pub struct Measurer {
    scene: slint::Weak<Scene>,
    kept: RefCell<HashMap<Key, (f64, f64)>>,
}

impl Measurer {
    pub fn new(scene: &Scene) -> Measurer {
        Measurer {
            scene: scene.as_weak(),
            kept: RefCell::new(HashMap::new()),
        }
    }
}

impl Measure for Measurer {
    // a Mac has no Bahnschrift, and its face's capitals stand elsewhere in
    // the box: by Bahnschrift's number the banner's texts sat too high
    #[cfg(not(windows))]
    fn cap_drop(&self, font: Font) -> f64 {
        crate::glyphs::cap_drop(font.family, font.weight).unwrap_or(0.27) * font.size
    }

    fn size(&self, s: &str, font: Font, wrap: Option<f64>, lines: i32) -> (f64, f64) {
        let key: Key = (
            s.into(),
            (font.size * 100.0) as i32,
            font.weight,
            font.symbol,
            font.family,
            (font.tracking * 100.0) as i32,
            wrap.map_or(-1, |w| (w * 100.0) as i32),
            lines,
        );
        if let Some(&v) = self.kept.borrow().get(&key) {
            return v;
        }
        let Some(scene) = self.scene.upgrade() else {
            return (0.0, 0.0);
        };
        scene.set_m_text(s.into());
        scene.set_m_size(font.size as f32);
        scene.set_m_weight(font.weight);
        scene.set_m_symbol(font.symbol);
        scene.set_m_family(font.family.into());
        scene.set_m_spacing(font.tracking as f32);
        scene.set_m_wrap(wrap.is_some());
        scene.set_m_width(wrap.unwrap_or(0.0) as f32);
        scene.set_m_lines(lines);
        let v = (f64::from(scene.get_m_w()), f64::from(scene.get_m_h()));
        let mut kept = self.kept.borrow_mut();
        if kept.len() > 4000 {
            // a fresh map: clear() would keep the grown table's memory
            *kept = Default::default();
        }
        kept.insert(key, v);
        v
    }

    fn outlines(&self) -> bool {
        true
    }
}

/// A measure of fixed metrics, for the tests that want no fonts: 6 units a
/// character at 12, a line 4/3 of the size, wrapped by whole widths.
#[cfg(test)]
pub struct Fixed;

#[cfg(test)]
impl Measure for Fixed {
    fn size(&self, s: &str, font: Font, wrap: Option<f64>, lines: i32) -> (f64, f64) {
        let n = s.encode_utf16().count() as f64;
        let w = (n * (font.size / 2.0 + font.tracking)).ceil();
        let lh = (font.size * 4.0 / 3.0).ceil();
        match wrap {
            Some(at) if at > 0.0 && w > at => {
                let n = (w / at).ceil();
                let n = if lines > 0 {
                    n.min(f64::from(lines))
                } else {
                    n
                };
                (at, lh * n)
            }
            _ => (w, lh),
        }
    }
}

/// Renders scenes off the screen, as the tests' golden pictures: Slint's
/// software renderer on a window of its own per scene, as RGB - the
/// renderer clears to the window's see-through ground first, so what the
/// scene leaves bare comes out black.
#[cfg(test)]
pub mod golden {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
    use slint::platform::{Platform, WindowAdapter};
    use slint::{ComponentHandle, PhysicalSize, Rgb8Pixel};

    use super::Scene;

    thread_local! {
        static LAST: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) };
    }

    struct Offscreen;

    impl Platform for Offscreen {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
            LAST.with(|l| *l.borrow_mut() = Some(w.clone()));
            Ok(w)
        }
    }

    thread_local! {
        static FACES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// A scene on a window of its own, this thread's platform the
    /// off-screen one, the bundled faces in its text stack - once a
    /// thread, as each thread's platform has a text stack of its own.
    pub fn scene() -> (Scene, Rc<MinimalSoftwareWindow>) {
        component(|| Scene::new().unwrap())
    }

    /// Any Slint component on a window of its own, as [scene] makes the
    /// panel's (the console's window is one).
    pub fn component<C: ComponentHandle>(
        make: impl FnOnce() -> C,
    ) -> (C, Rc<MinimalSoftwareWindow>) {
        let _ = slint::platform::set_platform(Box::new(Offscreen));
        if !FACES.with(|f| f.replace(true)) {
            crate::bundled_faces();
        }
        let s = make();
        let w = LAST
            .with(|l| l.borrow_mut().take())
            .expect("the component's window");
        (s, w)
    }

    /// The scene drawn at `w` x `h` logical pixels, scale 1, as RGB.
    pub fn render<C: ComponentHandle>(
        scene: &C,
        win: &MinimalSoftwareWindow,
        w: u32,
        h: u32,
    ) -> Vec<u8> {
        win.set_size(PhysicalSize::new(w, h));
        scene.show().unwrap();
        let mut px = vec![Rgb8Pixel { r: 0, g: 0, b: 0 }; (w * h) as usize];
        win.request_redraw();
        win.draw_if_needed(|r| {
            r.render(&mut px, w as usize);
        });
        scene.hide().unwrap();
        px.iter().flat_map(|p| [p.r, p.g, p.b]).collect()
    }

    /// `change` made to the scene on show, painted as a window that keeps its
    /// last picture is: the picture is then as one painted whole. The size
    /// of the part painted anew.
    pub fn kept(
        scene: &Scene,
        win: &MinimalSoftwareWindow,
        w: u32,
        h: u32,
        change: impl FnOnce(),
    ) -> (u32, u32) {
        win.set_size(PhysicalSize::new(w, h));
        scene.show().unwrap();
        let mut px = vec![Rgb8Pixel { r: 0, g: 0, b: 0 }; (w * h) as usize];
        let mut anew = PhysicalSize::default();
        let mut draw = || {
            win.draw_if_needed(|r| {
                r.set_repaint_buffer_type(RepaintBufferType::ReusedBuffer);
                anew = r.render(&mut px, w as usize).bounding_box_size();
            })
        };
        win.request_redraw();
        assert!(draw());
        change();
        assert!(draw(), "the change is painted");
        scene.hide().unwrap();
        win.request_redraw();
        win.draw_if_needed(|r| r.set_repaint_buffer_type(RepaintBufferType::NewBuffer));
        let kept: Vec<u8> = px.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
        assert!(render(scene, win, w, h) == kept, "as one painted whole");
        (anew.width, anew.height)
    }

    fn dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("goldens")
    }

    /// The goldens that draw no text, or in the bundled Rajdhani alone: the
    /// same pixels on every system, so each has the one picture, which
    /// Windows writes. Every other has a system face in it.
    const SHARED: &[&str] = &[
        "chip-open-ring",
        "controls-bar",
        "edges-hint-n",
        "edges-hint-s-light",
        "hud-bar",
        "hud-boot-mid",
        "hud-builtin",
        "hud-flat-tears",
        "hud-glitch",
        "hud-loading-mid",
        "hud-say-appear",
        "hud-say-right",
        "hud-say-talk-report",
        "hud-say-visor",
        "hud-stage-busy",
    ];

    /// Where `name`'s golden is for `os` (std::env::consts::OS), under
    /// goldens/: Windows's stand in it, another system's own, its faces
    /// being other ones, in a folder of its name.
    fn kept_at(os: &str, name: &str) -> PathBuf {
        let file = format!("{name}.png");
        if os == "windows" || SHARED.contains(&name) {
            file.into()
        } else {
            PathBuf::from(os).join(file)
        }
    }

    fn write(path: &PathBuf, w: u32, h: u32, rgb: &[u8]) {
        let f = std::fs::File::create(path).unwrap();
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header().unwrap().write_image_data(rgb).unwrap();
    }

    /// `c`, `w` x `h` units, drawn at twice the size into docs/<name>.png:
    /// a frame for the README and the Marketplace page, not a golden
    /// (readme_frames.rs).
    pub fn frame<C: ComponentHandle>(
        name: &str,
        c: &C,
        win: &MinimalSoftwareWindow,
        w: u32,
        h: u32,
    ) {
        use slint::platform::WindowEvent;
        let scale_factor = 2.0;
        win.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor });
        let rgb = render(c, win, w * 2, h * 2);
        let docs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs");
        write(&docs.join(format!("{name}.png")), w * 2, h * 2, &rgb);
    }

    fn read(path: &PathBuf) -> Option<(u32, u32, Vec<u8>)> {
        let d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
        let mut r = d.read_info().ok()?;
        let mut buf = vec![0; r.output_buffer_size()?];
        let info = r.next_frame(&mut buf).ok()?;
        buf.truncate(info.buffer_size());
        Some((info.width, info.height, buf))
    }

    /// The picture against this system's golden of `name` ([kept_at]): the
    /// same pixels, or a panic with <name>.actual.png beside where the golden
    /// is or would be, to look at. CHATQ_GOLDENS set to write writes the
    /// golden instead (TESTING.md says when), but not a shared one off
    /// Windows, which is there to show the two draw alike.
    pub fn check(name: &str, w: u32, h: u32, rgb: &[u8]) {
        let os = std::env::consts::OS;
        let want = dir().join(kept_at(os, name));
        let actual = want.with_extension("actual.png");
        std::fs::create_dir_all(want.parent().unwrap()).unwrap();
        if std::env::var("CHATQ_GOLDENS").as_deref() == Ok("write")
            && (os == "windows" || !SHARED.contains(&name))
        {
            write(&want, w, h, rgb);
            let _ = std::fs::remove_file(&actual);
            return;
        }
        match read(&want) {
            Some((gw, gh, g)) if gw == w && gh == h && g == rgb => {
                let _ = std::fs::remove_file(&actual);
            }
            got => {
                write(&actual, w, h, rgb);
                let why = match &got {
                    None => format!("no golden for {os}"),
                    Some((gw, gh, g)) if *gw == w && *gh == h => {
                        let differ = g
                            .chunks(3)
                            .zip(rgb.chunks(3))
                            .filter(|(a, b)| a != b)
                            .count();
                        format!("differs; {differ} pixels differ")
                    }
                    // rows of unequal pictures do not line up to count
                    Some((gw, gh, _)) => format!("differs; {w}x{h} against {gw}x{gh}"),
                };
                panic!(
                    "{name}: the picture is not its golden ({why}) - see {}",
                    actual.display()
                );
            }
        }
    }

    #[test]
    fn a_golden_with_a_systems_faces_is_that_systems_own() {
        let at = |os, name| kept_at(os, name);
        assert_eq!(at("windows", "panel-dark"), PathBuf::from("panel-dark.png"));
        assert_eq!(
            at("macos", "panel-dark"),
            PathBuf::from("macos").join("panel-dark.png")
        );
        assert_eq!(at("macos", "hud-bar"), PathBuf::from("hud-bar.png"));
        assert_eq!(
            at("macos", "panel-dark").with_extension("actual.png"),
            PathBuf::from("macos").join("panel-dark.actual.png")
        );
        // a shared name misspelt would be asked of each system's folder
        for name in SHARED {
            assert!(dir().join(kept_at("windows", name)).is_file(), "{name}");
        }
    }

    /// The marks a card writes as text, and a text in each Han face's script,
    /// paint something: a face that is missing, or one whose glyphs the
    /// software renderer cannot draw, leaves the run blank with no box.
    /// Simplified 队 was once drawn as nothing on Windows. Not emoji: their
    /// colour faces are not drawn off Windows (FUTURE_WORK.md).
    #[test]
    fn the_symbol_marks_and_the_han_scripts_paint() {
        use crate::scene::{self, Font};
        let (ui, win) = self::scene();
        crate::han_fallbacks();
        let plain = Font::new(16.0);
        let runs = [
            ("\u{25B6}", plain.symbol()),
            ("\u{25B8}", plain.symbol()),
            ("\u{25BE}", plain.symbol()),
            ("\u{961F}", plain),
            ("\u{968A}", plain),
            ("\u{304B}", plain),
            ("\u{D55C}", plain),
        ];
        let paint = |s: &str, font| {
            let run = scene::text(4.0, 4.0, 32.0, 28.0, s, 0xFFFF_FFFF, font, false, 0, 0);
            scene::show(&ui, vec![run]);
            render(&ui, &win, 40, 36)
        };
        let blank = paint("", plain);
        for (s, font) in runs {
            assert!(
                paint(s, font) != blank,
                "{:04X}",
                s.chars().next().unwrap() as u32
            );
        }
    }
}
