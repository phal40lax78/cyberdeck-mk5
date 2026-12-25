// The controls window and the edges window, as the WPF overlay draws them:
// the bar of buttons along the panel's top strip (New-ChatOverlayControls,
// New-ChatOverlayChips), and the two strips to size the panel by, with the
// accent line along the side one sizes (New-ChatOverlayEdgesWindow,
// Show-ChatOverlayEdgeHint). Pure: what each window draws and where it
// takes the pointer, in its own logical pixels; app.rs places the windows
// (model::controls_placement) and acts on the hits. The gear opens the menu
// (trayicon::menu_spec), whose Settings... opens the window of them.

use crate::art::{self, Shape, Xf};
use crate::look::Look;
use crate::scene::{self, Draw, Prim};

/// The bar's height, how far under the panel's top edge it sits and how
/// far in from its sides ($script:ChatOverlayBarInset, BarIndent).
pub const BAR_H: f64 = 20.0;
pub const BAR_INSET: f64 = 4.0;
pub const BAR_INDENT: f64 = 8.0;
/// How far the edges' window reaches outside the panel, and how deep each
/// strip is: 4 out and 3 in ($script:ChatOverlayEdgeOut, EdgeIn).
pub const EDGE_OUT: f64 = 4.0;
pub const EDGE_DEEP: f64 = 7.0;
const BUTTON_W: f64 = 22.0;
/// The grip's 10 x 10 box, from the bar's left edge.
const GRIP_X: f64 = 4.0;

/// The queue's column, for its button: whether it is up, and whether it is,
/// or would open, left of the panel.
#[derive(Clone, Copy)]
pub struct Queue {
    pub open: bool,
    pub left: bool,
}

pub struct In {
    pub look: &'static Look,
    /// the panel's: the buttons take it, the bar never
    pub opacity: f64,
    pub panel_w: f64,
    pub collapsed: bool,
    pub queue: Queue,
}

pub struct Controls {
    pub prims: Vec<Prim>,
    /// the window's size
    pub w: f64,
    pub h: f64,
    /// what takes the pointer, bottom first
    pub hits: Vec<(&'static str, [f64; 4])>,
    /// what the window keeps of itself (win32::set_region)
    pub region: Vec<[f64; 4]>,
}

/// The close's tooltip with no tray icon (CHATQ_NOTRAY, or Windows gave it
/// none): nothing could bring a hidden panel back, so the × closes.
pub const CLOSE_TIP_NO_TRAY: &str =
    "Close the overlay - it stays closed until you next sign in, or until chatoverlay starts it";

/// The tooltip a hit has, if any (the WPF ToolTips): the bar's and each
/// button's.
pub fn tip(id: &str, collapsed: bool, queue_open: bool) -> Option<&'static str> {
    Some(match id {
        "bar" => "Grab to drag",
        "fold" if collapsed => "Expand",
        "fold" => "Collapse to one line",
        // the menu's own order (trayicon::menu_of): Settings... opens the
        // window that holds the rest, and Exit is last
        "gear" if crate::app::PANEL_ONLY => "Menu - settings and Exit",
        "gear" => "Menu - the views, the skin, settings and Exit",
        "max" if queue_open => "Close the queue",
        "max" => "Open the queue beside the panel",
        "close" => {
            "Minimize to the tray - click the tray icon to show it; Exit, in the gear menu or the tray icon's menu, closes the overlay"
        }
        _ => return None,
    })
}

/// The topmost hit at (x, y): the last that holds it, '' for none.
pub fn part_at(hits: &[(&'static str, [f64; 4])], x: f64, y: f64) -> &'static str {
    hits.iter()
        .rev()
        .find(|(_, r)| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])
        .map_or("", |(id, _)| id)
}

/// A button's glyph, whether all of it is filled (the gear), and a part of it
/// filled beside: the side-panel mark's side while the queue is up.
fn glyph(id: &str, collapsed: bool, queue: Queue) -> (Shape, bool, Option<Shape>) {
    if id == "max" {
        let (g, side) = art::side_glyph(queue.left);
        return (g, false, queue.open.then_some(side));
    }
    let (g, fill) = art::button_glyph(id, collapsed);
    (g, fill, None)
}

/// The controls window's content: the bar alone.
pub fn build(i: &In) -> Controls {
    let w = (i.panel_w - 2.0 * BAR_INDENT).max(0.0);
    let mut c = Controls {
        prims: Vec::new(),
        w,
        h: BAR_H,
        hits: Vec::new(),
        region: Vec::new(),
    };
    bar(&mut c, i, 0.0, 0.0, w);
    c
}

/// The bar, painted at an alpha of 1 in 255 so it takes the pointer, and
/// never under the panel's opacity, which would take that to nothing; its
/// buttons at its right end, at the panel's opacity, each lit 'hover'
/// under the pointer.
fn bar(c: &mut Controls, i: &In, x: f64, y: f64, w: f64) {
    let mut d = Draw::new(i.opacity);
    d.add_at(scene::rect(x, y, w, BAR_H, 0.0, 0x0100_0000, 0, 0.0), 1.0);
    d.add_at(scene::hit("bar", x, y, w, BAR_H, 0.0, scene::MOVE, 0), 1.0);
    c.hits.push(("bar", [x, y, w, BAR_H]));
    c.region.push([x, y, w, BAR_H]);
    let dim = i.look.argb("dim");
    // the grip: six dots at the bar's left end, so it reads as the handle it is
    let grip = art::grip_glyph().xf(Xf::at(x + GRIP_X, y + (BAR_H - 10.0) / 2.0));
    d.add_opt(scene::path(&grip, dim, 0, 0.0, false, false));
    let x0 = x + w - BUTTON_W * art::BUTTONS.len() as f64;
    for (k, &id) in art::BUTTONS.iter().enumerate() {
        let bx = x0 + BUTTON_W * k as f64;
        d.add(scene::hit(
            id,
            bx,
            y,
            BUTTON_W,
            BAR_H,
            4.0,
            scene::ARROW,
            i.look.argb("hover"),
        ));
        c.hits.push((id, [bx, y, BUTTON_W, BAR_H]));
        let (g, fill, side) = glyph(id, i.collapsed, i.queue);
        if let Some(side) = side {
            let side = side.xf(Xf::at(bx, y));
            d.add_opt(scene::path(&side, dim, 0, 0.0, false, false));
        }
        d.add_opt(scene::path(
            &g.xf(Xf::at(bx, y)),
            if fill { dim } else { 0 },
            dim,
            art::BUTTON_STROKE,
            true,
            false,
        ));
    }
    c.prims.extend(d.prims);
}

/// Character view's bar: the same buttons on one key plate in the HUD's
/// own style (hud.rs) - cut top-left and bottom-right, a tag's dark ground
/// and red line, a faint line between neighbours, each glyph cyan over a
/// dark halo - all at the panel's `opacity`, as the stage's marks are. The
/// look comes from the game-UI study's button hints and tags (design/cp-ui,
/// private), derived, not copied. No drag strip: the character is what moves.
const HUD_CUT: f64 = 4.0;

pub fn hud_bar(c: &crate::hud::Colours, collapsed: bool, opacity: f64, queue: Queue) -> Controls {
    let n = art::BUTTONS.len() as f64;
    let w = n * BUTTON_W;
    let mut d = Draw::new(opacity);
    let mut hits = Vec::new();
    let plate = art::chamfer(0.5, 0.5, w - 1.0, BAR_H - 1.0, HUD_CUT, 0.0, HUD_CUT, 0.0);
    d.add_opt(scene::path(&plate, c.tag_fill, c.line, 1.0, false, false));
    for k in 1..art::BUTTONS.len() {
        let dx = BUTTON_W * k as f64 - 0.5;
        d.add(scene::rect(
            dx,
            4.0,
            1.0,
            BAR_H - 8.0,
            0.0,
            crate::hud::alpha(c.line, 0.4),
            0,
            0.0,
        ));
    }
    for (k, &id) in art::BUTTONS.iter().enumerate() {
        let bx = BUTTON_W * k as f64;
        d.add(scene::hit(
            id,
            bx,
            0.0,
            BUTTON_W,
            BAR_H,
            0.0,
            scene::ARROW,
            (c.text & 0x00FF_FFFF) | 0x4C00_0000,
        ));
        hits.push((id, [bx, 0.0, BUTTON_W, BAR_H]));
        let (g, fill, side) = glyph(id, collapsed, queue);
        let g = g.xf(Xf::at(bx, 0.0));
        d.add_opt(scene::path(
            &g,
            0,
            c.halo,
            art::BUTTON_STROKE + 2.0,
            true,
            false,
        ));
        if let Some(side) = side {
            let side = side.xf(Xf::at(bx, 0.0));
            d.add_opt(scene::path(&side, c.text, 0, 0.0, false, false));
        }
        d.add_opt(scene::path(
            &g,
            if fill { c.text } else { 0 },
            c.text,
            art::BUTTON_STROKE,
            true,
            false,
        ));
    }
    Controls {
        prims: d.prims,
        w,
        h: BAR_H,
        hits,
        region: vec![[0.0, 0.0, w, BAR_H]],
    }
}

pub struct Edges {
    pub prims: Vec<Prim>,
    pub hits: Vec<(&'static str, [f64; 4])>,
    /// the two strips, and the accent line's band while it shows
    pub region: Vec<[f64; 4]>,
}

/// The accent line along one side of a box `w` x `h`: what WPF's Border
/// draws for a CornerRadius of 8 and an edge 2 thick on that side alone -
/// its outer corners 9 by 8 round, its inner ones 7 by 8 (Border's Radii).
fn hint_shape(side: &str, w: f64, h: f64) -> Option<Shape> {
    let n = art::num;
    let d = match side {
        "n" => format!(
            "M0,10 L0,8 A9,8 0 0 1 9,0 L{},0 A9,8 0 0 1 {},8 L{},10 A7,8 0 0 0 {},2 L7,2 A7,8 0 0 0 0,10 Z",
            n(w - 9.0),
            n(w),
            n(w),
            n(w - 7.0)
        ),
        "s" => format!(
            "M0,{} L0,{} A9,8 0 0 0 9,{} L{},{} A9,8 0 0 0 {},{} L{},{} A7,8 0 0 1 {},{} L7,{} A7,8 0 0 1 0,{} Z",
            n(h - 10.0),
            n(h - 8.0),
            n(h),
            n(w - 9.0),
            n(h),
            n(w),
            n(h - 8.0),
            n(w),
            n(h - 10.0),
            n(w - 7.0),
            n(h - 2.0),
            n(h - 2.0),
            n(h - 10.0)
        ),
        _ => return None,
    };
    Some(Shape::parse(&d))
}

/// The edges window's content at its size, `w` x `h` (the panel's rect
/// and EDGE_OUT round it): a strip across its top and one across its
/// bottom, painted at an alpha of 1 in 255 so they take the pointer, and
/// the accent line along the side `hint` names (n, s, or '' for none),
/// over the panel's own edge and under the strips. Folded, nothing: one
/// line has no rows to add or take.
pub fn edges(look: &Look, w: f64, h: f64, collapsed: bool, hint: &str) -> Edges {
    let mut e = Edges {
        prims: Vec::new(),
        hits: Vec::new(),
        region: Vec::new(),
    };
    if collapsed {
        return e;
    }
    let (hw, hh) = (w - 2.0 * EDGE_OUT, h - 2.0 * EDGE_OUT);
    if let Some(shape) = hint_shape(hint, hw, hh) {
        let p = scene::path(
            &shape.xf(Xf::at(EDGE_OUT, EDGE_OUT)),
            look.argb("accent"),
            0,
            0.0,
            false,
            false,
        );
        e.prims.extend(p);
        let y = if hint == "n" {
            EDGE_OUT
        } else {
            h - EDGE_OUT - 10.0
        };
        e.region.push([EDGE_OUT, y, hw, 10.0]);
    }
    for (id, y) in [("edge:n", 0.0), ("edge:s", h - EDGE_DEEP)] {
        e.prims
            .push(scene::rect(0.0, y, w, EDGE_DEEP, 0.0, 0x0100_0000, 0, 0.0));
        e.prims
            .push(scene::hit(id, 0.0, y, w, EDGE_DEEP, 0.0, scene::UP_DOWN, 0));
        e.hits.push((id, [0.0, y, w, EDGE_DEEP]));
        e.region.push([0.0, y, w, EDGE_DEEP]);
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::look;

    fn input(theme: &str) -> In {
        In {
            look: look(theme),
            opacity: 0.9,
            panel_w: 162.0,
            collapsed: false,
            queue: SHUT,
        }
    }

    const SHUT: Queue = Queue {
        open: false,
        left: true,
    };
    const OPEN: Queue = Queue {
        open: true,
        left: true,
    };

    fn hit<'a>(c: &'a Controls, id: &str) -> &'a [f64; 4] {
        &c.hits
            .iter()
            .find(|(h, _)| *h == id)
            .unwrap_or_else(|| panic!("no {id}"))
            .1
    }

    #[test]
    fn the_bar_is_the_panels_strip_and_its_buttons_sit_at_its_right_end() {
        let c = build(&input("dark"));
        assert_eq!((c.w, c.h), (146.0, 20.0));
        assert_eq!(c.region, vec![[0.0, 0.0, 146.0, 20.0]]);
        assert_eq!(*hit(&c, "bar"), [0.0, 0.0, 146.0, 20.0]);
        assert_eq!(*hit(&c, "fold"), [58.0, 0.0, 22.0, 20.0]);
        assert_eq!(*hit(&c, "close"), [124.0, 0.0, 22.0, 20.0]);
        assert_eq!(part_at(&c.hits, 59.0, 10.0), "fold");
        assert_eq!(part_at(&c.hits, 57.9, 10.0), "bar");
        assert_eq!(part_at(&c.hits, 5.0, 10.0), "bar");
        // four buttons: the refresh-usage one is the gauges' click now, and
        // the × minimizes to the tray, so there is no minimize
        assert!(c.hits.iter().all(|(id, _)| *id != "again" && *id != "min"));
        assert_eq!(art::BUTTONS.len(), 4);
        assert_eq!(c.hits.len(), 1 + art::BUTTONS.len());
        assert_eq!(part_at(&c.hits, 145.9, 19.9), "close");
        assert_eq!(part_at(&c.hits, 146.0, 10.0), "");
        // the buttons at the panel's opacity, the bar never under it
        assert_eq!(c.prims[0].opacity, 1.0);
        assert!(
            c.prims[2..]
                .iter()
                .all(|p| (f64::from(p.opacity) - 0.9).abs() < 1e-6)
        );
    }

    #[test]
    fn the_edges_take_their_strips_and_the_line_shows_along_one_side() {
        let l = look("dark");
        let e = edges(l, 170.0, 60.0, false, "");
        assert_eq!(
            e.region,
            vec![[0.0, 0.0, 170.0, 7.0], [0.0, 53.0, 170.0, 7.0]]
        );
        assert_eq!(part_at(&e.hits, 10.0, 6.9), "edge:n");
        assert_eq!(part_at(&e.hits, 10.0, 30.0), "");
        assert_eq!(part_at(&e.hits, 10.0, 53.0), "edge:s");
        let e = edges(l, 170.0, 60.0, false, "n");
        assert_eq!(e.region[0], [4.0, 4.0, 162.0, 10.0]);
        assert_eq!(e.prims[0].kind, 2);
        let e = edges(l, 170.0, 60.0, false, "s");
        assert_eq!(e.region[0], [4.0, 46.0, 162.0, 10.0]);
        let e = edges(l, 170.0, 60.0, true, "n");
        assert!(e.prims.is_empty() && e.hits.is_empty() && e.region.is_empty());
    }

    /// The panel's width is fixed, so it has no sides to size by and no
    /// corner of its own: the top and bottom strips run the window's whole
    /// width and a corner is their end, with their cursor and their drag
    /// (the WPF edges window is the same). Pinned so a corner is not taken
    /// for a bug: a click there starts the same drag, it does not reach
    /// what lies under the panel.
    #[test]
    fn the_panels_corners_are_the_ends_of_the_top_and_bottom_strips() {
        let e = edges(look("dark"), 170.0, 60.0, false, "");
        assert_eq!(part_at(&e.hits, 0.5, 0.5), "edge:n");
        assert_eq!(part_at(&e.hits, 169.5, 0.5), "edge:n");
        assert_eq!(part_at(&e.hits, 0.5, 59.5), "edge:s");
        assert_eq!(part_at(&e.hits, 169.5, 59.5), "edge:s");
        // the sides between the strips are not hit
        assert_eq!(part_at(&e.hits, 0.5, 30.0), "");
        assert_eq!(part_at(&e.hits, 169.5, 30.0), "");
    }

    /// Character view's bar: one strip, the four buttons edge to edge, the
    /// whole row its region, all of it at the panel's opacity, no drag
    /// strip.
    #[test]
    fn the_hud_bar_is_one_strip_its_buttons_edge_to_edge() {
        let c = crate::hud::Colours::of(look("dark"), &Default::default());
        let b = hud_bar(&c, false, 1.0, SHUT);
        assert_eq!((b.w, b.h), (4.0 * 22.0, BAR_H));
        assert_eq!(b.region, vec![[0.0, 0.0, b.w, BAR_H]]);
        let ids: Vec<&str> = b.hits.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, art::BUTTONS);
        assert_eq!(*hit(&b, "close"), [66.0, 0.0, 22.0, 20.0]);
        assert_eq!(part_at(&b.hits, 21.9, 10.0), "fold");
        assert_eq!(part_at(&b.hits, 26.0, 10.0), "gear");
        assert_eq!(part_at(&b.hits, 88.0, 10.0), "");
        assert!(b.prims.iter().all(|p| p.opacity == 1.0));
        let faded = hud_bar(&c, false, 0.6, SHUT);
        assert_eq!(faded.prims.len(), b.prims.len());
        assert!(
            faded
                .prims
                .iter()
                .all(|p| (f64::from(p.opacity) - 0.6).abs() < 1e-6)
        );
    }

    #[test]
    fn the_tips_are_the_wpf_ones() {
        assert_eq!(tip("fold", true, false), Some("Expand"));
        assert_eq!(tip("fold", false, false), Some("Collapse to one line"));
        // the gear's tip names what the menu holds: Settings, and Exit, the
        // last item
        let gear = tip("gear", false, false).unwrap();
        assert!(gear.starts_with("Menu - ") && !gear.contains("console"));
        assert!(gear.contains("settings") && gear.ends_with("and Exit"));
        assert!(!gear.contains("phone") && !gear.contains("maintenance"));
        assert_eq!(
            tip("max", false, false),
            Some("Open the queue beside the panel")
        );
        assert_eq!(tip("max", false, true), Some("Close the queue"));
        assert_eq!(tip("theme:dark", false, false), None);
    }

    /// The bar is the handle: its tip says so, and its left end has the
    /// grip's six dots, a mark of its own apart from the buttons'.
    #[test]
    fn the_bar_has_a_grip_and_says_grab_to_drag() {
        assert_eq!(tip("bar", false, false), Some("Grab to drag"));
        let c = build(&input("dark"));
        // the one path prim left of the first button (fold at 58)
        let grip: Vec<_> = c
            .prims
            .iter()
            .filter(|p| p.kind == 2 && f64::from(p.x) + f64::from(p.w) <= 58.0)
            .collect();
        assert_eq!(grip.len(), 1, "the grip, once");
        assert_eq!(grip[0].cmds.matches('M').count(), 6, "six dots");
        // it takes no click: the bar under it is the drag
        assert_eq!(part_at(&c.hits, 9.0, 10.0), "bar");
    }

    /// The × minimizes to the tray, and says so; with no tray icon it closes,
    /// and says that.
    #[test]
    fn the_close_tip_says_it_minimizes_and_names_exit() {
        let t = tip("close", false, false).unwrap();
        assert!(t.starts_with("Minimize to the tray"), "{t}");
        assert!(t.contains("Exit"), "{t}");
        assert_eq!(tip("min", false, false), None);
        assert!(CLOSE_TIP_NO_TRAY.starts_with("Close the overlay"));
    }

    /// The side-panel button fills its side only while the queue is up, on the
    /// side of the panel the column is.
    #[test]
    fn the_queues_button_fills_its_side_while_the_column_is_up() {
        let bar = |queue| {
            build(&In {
                queue,
                ..input("dark")
            })
            .prims
        };
        let (shut, open) = (bar(SHUT), bar(OPEN));
        assert_eq!(open.len(), shut.len() + 1);
        // the fill is the prim the shut bar lacks, left of the box's middle
        // or right of it with the column
        let fill = |left| {
            let prims = bar(Queue { open: true, left });
            let p = prims
                .iter()
                .find(|p| p.kind == 2 && !shut.iter().any(|q| q.cmds == p.cmds))
                .unwrap();
            f64::from(p.x) + f64::from(p.w) / 2.0
        };
        let at = hit(&build(&input("dark")), "max")[0] + BUTTON_W / 2.0;
        assert!(fill(true) < at && fill(false) > at);
        let c = crate::hud::Colours::of(look("dark"), &Default::default());
        let n = |q| hud_bar(&c, false, 1.0, q).prims.len();
        assert_eq!(n(OPEN), n(SHUT) + 1);
    }

    #[test]
    fn golden_controls_bar() {
        let (scene, win) = scene::golden::scene();
        let c = build(&input("dark"));
        let (w, h) = (c.w.ceil() as u32, c.h.ceil() as u32);
        scene::show(&scene, c.prims);
        let rgb = scene::golden::render(&scene, &win, w, h);
        scene::golden::check("controls-bar", w, h, &rgb);
    }

    #[test]
    fn golden_hud_bar() {
        let (scene, win) = scene::golden::scene();
        let c = crate::hud::Colours::of(look("dark"), &Default::default());
        // the column up, so both of the queue button's looks are pinned
        let b = hud_bar(&c, false, 1.0, OPEN);
        let (w, h) = (b.w.ceil() as u32, b.h.ceil() as u32);
        scene::show(&scene, b.prims);
        let rgb = scene::golden::render(&scene, &win, w, h);
        scene::golden::check("hud-bar", w, h, &rgb);
    }

    fn golden_edges(name: &str, theme: &str, hint: &str) {
        let (scene, win) = scene::golden::scene();
        let e = edges(look(theme), 170.0, 60.0, false, hint);
        scene::show(&scene, e.prims);
        let rgb = scene::golden::render(&scene, &win, 170, 60);
        scene::golden::check(name, 170, 60, &rgb);
    }

    #[test]
    fn golden_edges_hint_n() {
        golden_edges("edges-hint-n", "dark", "n");
    }

    #[test]
    fn golden_edges_hint_s_light() {
        golden_edges("edges-hint-s-light", "light", "s");
    }
}
